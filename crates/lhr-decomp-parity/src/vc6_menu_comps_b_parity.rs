#![forbid(unsafe_code)]
//! Day 5 VC6 Parity Port — Menu Components Part B (`game/ui/g_m_comps.h`, `Game.exe`).
//!
//! Faithful pure-std behavioral ports of the remaining 51 missing VC6-matched
//! functions (indices `52..103` of `game/ui/g_m_comps.h`):
//! - `GM_MenuItemNum`: `Key` (`0x5db370`)
//! - `GM_RaceRoundItem`: `GetType` (`0x5db510`), `SetBool` (`0x5db520`)
//! - `GM_Button`: `GetType` (`0x5db7a0`), `Draw` (`0x5db7b0`)
//! - `GM_ButtonClean`: `GetType` (`0x5db960`), `Mouse` (`0x5dc700`, folded with `GM_NetPlayer::Mouse`)
//! - `GM_Slider`: `GetType` (`0x5dba40`), `SetFloat` (`0x5dba50`), `GetFloat` (`0x5dba60`),
//!   `Draw` (`0x5dba70`), `Mouse` (`0x5dbc90`), `Key` (`0x5dbda0`)
//! - `GM_SliderInteger`: `GetType` (`0x5dbf10`), `SetDword` (`0x5dbf20`), `Draw` (`0x5dbf30`),
//!   `Mouse` (`0x5dc170`), `Key` (`0x5dc290`), `SetRangeDword` (`0x5dce30`, folded with `GM_ButtonSelect::SetRangeDword`)
//! - `GM_NetPlayer`: `GetType` (`0x5dc450`), `SetPointer` (`0x5dc460`), `GetPointer` (`0x5dc470`),
//!   `Draw` (`0x5dc480`)
//! - `GM_TextEdit`: `GetType` (`0x5dc850`), `GetText` (`0x5dc8a0`), `SetDword` (`0x5dc8b0`),
//!   `Key` (`0x5dc8f0`), `Draw` (`0x5dc950`)
//! - `GM_CheckBox`: `GetType` (`0x5dcae0`), `Draw` (`0x5dcaf0`), `SetBool` (`0x5dccc0`),
//!   `GetBool` (`0x5dccd0`), `Key` (`0x5dcce0`), `Mouse` (`0x5dcd10`)
//! - `GM_ButtonSelect`: `GetType` (`0x5dce20`), `Mouse` (`0x5dce50`), `Key` (`0x5dce90`)
//! - `GM_ButtonSelectBool`: `GetType` (`0x5dcfc0`), `SetRangeDword` (`0x5dcfd0`), `SetBool` (`0x5dd000`),
//!   `GetBool` (`0x5dd030`), `Draw` (`0x5dd040`, folded with `GM_ButtonSelect::Draw`),
//!   `Mouse` (`0x5dd0d0`), `Key` (`0x5dd120`)
//! - `GM_EditNum`: `GetType` (`0x5dd290`), `SetRangeDword` (`0x5dd2a0`), `SetDword` (`0x5dd2e0`),
//!   `Draw` (`0x5dd320`), `Key` (`0x5dd4d0`)
//! - `GM_ListCars`: `SetPointer` (`0x5df350`, folded with `GM_ProgressBar::SetFloat`),
//!   `GetDword` (`0x5df370`, folded with `GM_MenuItemNum`/`GM_SliderInteger`/`GM_EditNum::GetDword`)

use std::collections::{BTreeMap, VecDeque};

// ============================================================================
// Constants (exact Game.exe / mafia-re VC6 values)
// ============================================================================

/// `GM_Component::flags` bit masks (`g_m_comps.h`).
pub const COMPF_FONT: u32 = 0x0000_000f;
pub const COMPF_VISIBLE: u32 = 0x0000_0010;
pub const COMPF_ENABLED: u32 = 0x0000_0020;
pub const COMPF_TEXT_RIGHT: u32 = 0x0000_0040;
pub const COMPF_TEXT_CENTER: u32 = 0x0000_0080;
pub const COMPF_ALTERNATE_COLOR: u32 = 0x0000_0100;
pub const COMPF_ALTERNATE_STYLE: u32 = 0x0000_0200;
pub const COMPF_TEXT_RED: u32 = 0x0000_0400;
pub const COMPF_X_BOX: u32 = 0x0000_0800;
pub const COMPF_AI: u32 = 0x0000_1000;
pub const COMPF_MOUSE_CAPTURE: u32 = 0x0000_4000;
pub const COMPF_ACTIVATABLE: u32 = 0x0000_8000;
pub const COMPF_PRESSED: u32 = 0x1000_0000;
pub const COMPF_ACTIVE: u32 = 0x8000_0000;

/// `GM_Menu::Draw` flags (`g_menu.h`).
pub const MENUDRAW_PASSED: u32 = 0xff00_0000;
pub const MENUDRAW_CURSOR: u32 = 0x1000_0000;
pub const MENUDRAW_ACTIVE_MENU: u32 = 0x4000_0000;

/// Mouse button state flags passed to `GM_Component::Mouse` (`g_menu.h`).
pub const MENUMOUSE_LEFT: u32 = 0x0001;
pub const MENUMOUSE_LEFT_PRESSED: u32 = 0x0010;
pub const MENUMOUSE_LEFT_RELEASED: u32 = 0x0100;

/// `G_IndicatorsClass::OutText` flags (`g_indicators.h`).
pub const OUTTEXT_UNDERLINE: u32 = 0x01;
pub const OUTTEXT_CENTER: u32 = 0x02;
pub const OUTTEXT_RIGHT: u32 = 0x04;
pub const OUTTEXT_INDENT: u32 = 0x08;
pub const OUTTEXT_FIT: u32 = 0x10;

/// `Triangle` directions (`g_menu.h`).
pub const TRIANGLE_UP: u32 = 0;
pub const TRIANGLE_DOWN: u32 = 1;
pub const TRIANGLE_RIGHT: u32 = 2;
pub const TRIANGLE_LEFT: u32 = 3;

/// `RectangleBB` bevel styles (`g_menu.h`).
pub const BEVEL_RAISED: u32 = 0x0;
pub const BEVEL_OUTER_SUNK: u32 = 0x1;
pub const BEVEL_INNER_SUNK: u32 = 0x2;

/// DirectInput keyboard scan codes (`dinput.h` via `ijoy.h`).
pub const DIK_MINUS: u32 = 0x0c;
pub const DIK_EQUALS: u32 = 0x0d;
pub const DIK_BACK: u32 = 0x0e;
pub const DIK_RETURN: u32 = 0x1c;
pub const DIK_SPACE: u32 = 0x39;
pub const DIK_SUBTRACT: u32 = 0x4a;
pub const DIK_ADD: u32 = 0x4e;
pub const DIK_NUMPADENTER: u32 = 0x9c;
pub const DIK_LEFT: u32 = 0xcb;
pub const DIK_RIGHT: u32 = 0xcd;

/// Component buffer sizes (`g_m_comps.h`).
pub const MENUITEMNUM_SIZE: usize = 0x40;
pub const TEXTEDIT_SIZE: usize = 0x40;
pub const NETPLAYER_NAME_SIZE: usize = 0x50;

/// `GM_ListCars` row height at 800x600 (`g_m_comps2.h`).
pub const LISTCARS_ROW_HEIGHT: f32 = 20.0;

/// Race round text database IDs (`g_m_comps.h`).
pub const TEXT_ROUND_LOCKED: u32 = 0x1a7;
pub const TEXT_ROUND_UNLOCKED: u32 = 0x1a8;
pub const TEXT_ROUND_COMPLETED: u32 = 0x1a9;

/// Player lobby row text database IDs (`g_m_comps.h`).
pub const TEXT_PLAYER_NAME: u32 = 0x2c0;
pub const TEXT_CAR_NAME: u32 = 0x2c1;
pub const TEXT_READY_MARK: u32 = 0x2c2;
pub const TEXT_AI_MARK: u32 = 0x2c3;

/// Component FourCC type tags (`g_m_comps.h`, `g_m_comps2.h`).
pub const TYPE_MENU_ITEM_NUM: u32 = u32::from_be_bytes(*b"iten");
pub const TYPE_RACE_ROUND_ITEM: u32 = u32::from_be_bytes(*b"rari");
pub const TYPE_BUTTON: u32 = u32::from_be_bytes(*b"butt");
pub const TYPE_BUTTON_CLEAN: u32 = u32::from_be_bytes(*b"butc");
pub const TYPE_SLIDER: u32 = u32::from_be_bytes(*b"slid");
pub const TYPE_SLIDER_INTEGER: u32 = u32::from_be_bytes(*b"sldi");
pub const TYPE_NET_PLAYER: u32 = u32::from_be_bytes(*b"netp");
pub const TYPE_TEXT_EDIT: u32 = u32::from_be_bytes(*b"edit");
pub const TYPE_CHECK_BOX: u32 = u32::from_be_bytes(*b"chck");
pub const TYPE_BUTTON_SELECT: u32 = u32::from_be_bytes(*b"bsel");
pub const TYPE_BUTTON_SELECT_BOOL: u32 = u32::from_be_bytes(*b"bslb");
pub const TYPE_EDIT_NUM: u32 = u32::from_be_bytes(*b"edin");
pub const TYPE_LIST_CARS: u32 = u32::from_be_bytes(*b"lstc");

/// Exact ARGB color constants used by component `Draw` methods (`g_m_comps.h`).
pub const COLOR_BLACK: u32 = 0xff00_0000;
pub const COLOR_WHITE: u32 = 0xffff_ffff;
pub const COLOR_RED: u32 = 0xffff_0000;
pub const COLOR_DARK_RED: u32 = 0xff7f_3f3f;
pub const COLOR_GREY: u32 = 0xff7f_7f7f;
pub const COLOR_GREY_HALF: u32 = 0x7f7f_7f7f;
pub const COLOR_SLIDER_RED: u32 = 0xffbe_002c;
pub const COLOR_SLIDER_DISABLED: u32 = 0xff70_7070;
pub const COLOR_SLIDER_DISABLED_BAR: u32 = 0x7f70_7070;
pub const COLOR_READY_GREEN: u32 = 0xff00_ff00;
pub const COLOR_AI_BLUE: u32 = 0xff1f_1fff;

// ============================================================================
// Supporting Menu Infrastructure (Pure-Std Models of Engine Interfaces)
// ============================================================================

/// Menu item design descriptor (`GM_DesignStruct`, `g_menu.h`).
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
            comp_type: 0,
            x: 0.0,
            y: 0.0,
            sx: 0.0,
            sy: 0.0,
            text_id: 0,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
        }
    }
}

/// Mouse event bundle passed to `GM_Component::Mouse(x, y, z, buttons, time)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseInput {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub buttons: u32,
    pub time: u32,
}

/// Pure-std model of `G_TextDatabase` (`g_textdb.h`).
///
/// Missing IDs return `" "`, matching `G_TextDatabase::GetText`.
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

    pub fn get_text(&self, id: u32) -> &str {
        self.entries.get(&id).map_or(" ", String::as_str)
    }

    pub fn get_text_or_none(&self, id: u32) -> Option<&str> {
        self.entries.get(&id).map(String::as_str)
    }
}

/// Pure-std model of `IGraph::ReadChar()` character input queue for `GM_TextEdit::Key`.
#[derive(Debug, Clone, Default)]
pub struct CharInputQueue {
    chars: VecDeque<u8>,
    reads: usize,
}

impl CharInputQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, byte: u8) {
        self.chars.push_back(byte);
    }

    pub fn push_str(&mut self, s: &str) {
        for b in s.bytes() {
            self.chars.push_back(b);
        }
    }

    pub fn read_char(&mut self) -> u8 {
        self.reads += 1;
        self.chars.pop_front().unwrap_or(0)
    }

    pub fn read_count(&self) -> usize {
        self.reads
    }
}

/// Recorded draw primitive emitted by `GM_Component::Draw` methods.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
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
    RectangleBb {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        style: u32,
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
}

/// Pure-std draw recorder modeling `g_menu.cpp` primitives and `mafiaIndicators.OutText`.
#[derive(Debug, Clone)]
pub struct DrawCanvas {
    commands: Vec<DrawCommand>,
    char_advance: f32,
}

impl Default for DrawCanvas {
    fn default() -> Self {
        Self {
            commands: Vec::new(),
            char_advance: 8.0,
        }
    }
}

impl DrawCanvas {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_char_advance(char_advance: f32) -> Self {
        Self {
            commands: Vec::new(),
            char_advance,
        }
    }

    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    pub fn clear(&mut self) {
        self.commands.clear();
    }

    pub fn rectangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, color: u32) {
        self.commands.push(DrawCommand::Rectangle {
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
        self.commands.push(DrawCommand::RectangleFilled {
            x,
            y,
            sx,
            sy,
            color,
            texture,
        });
    }

    pub fn rectangle_bb(&mut self, x: f32, y: f32, sx: f32, sy: f32, style: u32) {
        self.commands.push(DrawCommand::RectangleBb {
            x,
            y,
            sx,
            sy,
            style,
        });
    }

    pub fn triangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, direction: u32, color: u32) {
        self.commands.push(DrawCommand::Triangle {
            x,
            y,
            sx,
            sy,
            direction,
            color,
        });
    }

    pub fn out_text(&mut self, cmd: OutTextCall<'_>) -> f32 {
        let text_len = cmd.text.chars().count() as f32;
        let end_x = cmd.x + text_len * self.char_advance;
        self.commands.push(DrawCommand::OutText {
            text: cmd.text.to_owned(),
            x: cmd.x,
            y: cmd.y,
            sx: cmd.sx,
            sy: cmd.sy,
            color: cmd.color,
            flags: cmd.flags,
            font: cmd.font,
        });
        end_x
    }
}

/// Parameters for a single `mafiaIndicators.OutText` invocation.
#[derive(Debug, Clone, Copy)]
pub struct OutTextCall<'a> {
    pub text: &'a str,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub color: u32,
    pub flags: u32,
    pub font: u32,
}

/// Shared base fields of `GM_Component` (`g_m_comps.h` / `g_menu.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmComponentBase {
    pub id: u32,
    pub flags: u32,
    pub text_id: u32,
    pub text: Option<String>,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub rel_x: f32,
    pub rel_y: f32,
}

impl GmComponentBase {
    /// Mirrors `GM_Component::GM_Component(GM_DesignStruct *design, GM_Component *parent)` (`0x5e9be0`).
    pub fn from_design(
        design: &GmDesignStruct,
        screen_scale: (f32, f32),
        text_db: &TextDatabase,
    ) -> Self {
        let x = design.x * screen_scale.0;
        let y = design.y * screen_scale.1;
        let sx = design.sx * screen_scale.0;
        let sy = design.sy * screen_scale.1;
        let text = if design.text_id != 0 {
            Some(text_db.get_text(design.text_id).to_owned())
        } else {
            None
        };
        Self {
            id: design.id,
            flags: design.flags,
            text_id: design.text_id,
            text,
            x,
            y,
            sx,
            sy,
            rel_x: x,
            rel_y: y,
        }
    }

    /// Mirrors `GM_Component::GM_Component(GM_Component *component)` (`0x5e9cb0`).
    pub fn duplicate_from(&self) -> Self {
        Self {
            id: self.id.wrapping_add(1),
            flags: self.flags & !COMPF_ACTIVE,
            text_id: self.text_id,
            text: self.text.clone(),
            x: self.x,
            y: self.y,
            sx: self.sx,
            sy: self.sy,
            rel_x: self.rel_x,
            rel_y: self.rel_y,
        }
    }

    /// Mirrors `GM_Component::IsOverActive(float x, float y)` (`0x5d9260`).
    pub fn is_over_active(&self, x: f32, y: f32) -> bool {
        let dx = x - self.x;
        let dy = y - self.y;
        !(dx < 0.0 || dx > self.sx || dy < 0.0 || dy > self.sy)
    }

    /// Mirrors `GM_Component::SetTextID(uint id)` (`0x5ea1c0`).
    pub fn set_text_id(&mut self, id: u32, text_db: &TextDatabase) {
        self.text_id = id;
        if id != 0 {
            self.text = Some(text_db.get_text(id).to_owned());
        } else {
            self.text = None;
        }
    }

    pub fn text_str(&self) -> &str {
        self.text.as_deref().unwrap_or("")
    }
}

/// Truncates a string to at most `max_bytes` UTF-8 bytes without splitting a scalar value.
fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

/// Pure-std formatter mirroring VC6 `_snprintf(buf, buf_size, fmt, value)` for a single `u32`.
fn snprintf_single_u32(fmt: &str, value: u32, buf_size: usize) -> String {
    let max_bytes = buf_size.saturating_sub(1);
    let mut out = String::new();
    let bytes = fmt.as_bytes();
    let mut i = 0;
    let mut formatted_arg = false;

    while i < bytes.len() && out.len() < max_bytes {
        if bytes[i] == b'%' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'%' {
                out.push('%');
                i += 2;
                continue;
            }
            if !formatted_arg {
                let start = i;
                i += 1;
                let mut zero_pad = false;
                let mut left_align = false;
                let mut plus_sign = false;
                while i < bytes.len() {
                    match bytes[i] {
                        b'0' => zero_pad = true,
                        b'-' => left_align = true,
                        b'+' => plus_sign = true,
                        b' ' => {}
                        _ => break,
                    }
                    i += 1;
                }
                let mut width: usize = 0;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    width = width
                        .saturating_mul(10)
                        .saturating_add((bytes[i] - b'0') as usize);
                    i += 1;
                }
                if i < bytes.len() {
                    let raw = match bytes[i] {
                        b'd' | b'i' => {
                            let signed = value as i32;
                            if plus_sign && signed >= 0 {
                                format!("+{signed}")
                            } else {
                                format!("{signed}")
                            }
                        }
                        b'u' => format!("{value}"),
                        b'x' => format!("{value:x}"),
                        b'X' => format!("{value:X}"),
                        _ => {
                            i = start + 1;
                            out.push('%');
                            continue;
                        }
                    };
                    i += 1;
                    formatted_arg = true;
                    let padded = if width > raw.len() {
                        let pad_len = width - raw.len();
                        if left_align {
                            format!("{raw}{}", " ".repeat(pad_len))
                        } else if zero_pad {
                            if let Some(rest) = raw.strip_prefix('-') {
                                format!("-{}{rest}", "0".repeat(pad_len))
                            } else if let Some(rest) = raw.strip_prefix('+') {
                                format!("+{}{rest}", "0".repeat(pad_len))
                            } else {
                                format!("{}{raw}", "0".repeat(pad_len))
                            }
                        } else {
                            format!("{}{raw}", " ".repeat(pad_len))
                        }
                    } else {
                        raw
                    };
                    out.push_str(&padded);
                    continue;
                }
                i = start;
            }
        }
        if let Some(ch) = fmt[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    truncate_utf8(&out, max_bytes)
}

/// Computes `OutText` alignment/underline flags from `GM_Component::flags`.
fn standard_text_flags(comp_flags: u32) -> u32 {
    let mut text_flags = 0;
    if (comp_flags & COMPF_ACTIVE) != 0 {
        text_flags |= OUTTEXT_UNDERLINE;
    }
    if (comp_flags & COMPF_TEXT_CENTER) != 0 {
        text_flags |= OUTTEXT_CENTER;
    }
    if (comp_flags & COMPF_TEXT_RIGHT) != 0 {
        text_flags |= OUTTEXT_RIGHT;
    }
    text_flags
}

/// Shared slider bar + outline + arrow drawing (`GM_Slider::Draw`, `GM_SliderInteger::Draw`).
fn draw_slider_common(base: &GmComponentBase, bar: f32, canvas: &mut DrawCanvas) {
    let arrow_offset = base.sy / 4.0;
    let arrow_size = base.sy / 2.0;
    if (base.flags & COMPF_ENABLED) != 0 {
        canvas.rectangle_filled(
            base.x + base.sy,
            base.y,
            bar,
            base.sy,
            COLOR_SLIDER_RED,
            None,
        );
        canvas.rectangle(base.x, base.y, base.sx, base.sy, COLOR_BLACK);
        canvas.rectangle(
            base.x + base.sy,
            base.y,
            base.sx - 2.0 * base.sy,
            base.sy,
            COLOR_BLACK,
        );
        let arrow_color = if (base.flags & COMPF_ACTIVE) != 0 {
            COLOR_SLIDER_RED
        } else {
            COLOR_BLACK
        };
        canvas.triangle(
            base.x + arrow_offset,
            base.y + arrow_offset,
            arrow_size,
            arrow_size,
            TRIANGLE_LEFT,
            arrow_color,
        );
        canvas.triangle(
            base.x + base.sx - base.sy + arrow_offset,
            base.y + arrow_offset,
            arrow_size,
            arrow_size,
            TRIANGLE_RIGHT,
            arrow_color,
        );
    } else {
        canvas.triangle(
            base.x + arrow_offset,
            base.y + arrow_offset,
            arrow_size,
            arrow_size,
            TRIANGLE_LEFT,
            COLOR_SLIDER_DISABLED,
        );
        canvas.triangle(
            base.x + base.sx - base.sy + arrow_offset,
            base.y + arrow_offset,
            arrow_size,
            arrow_size,
            TRIANGLE_RIGHT,
            COLOR_SLIDER_DISABLED,
        );
        canvas.rectangle_filled(
            base.x + base.sy,
            base.y,
            bar,
            base.sy,
            COLOR_SLIDER_DISABLED_BAR,
            None,
        );
        canvas.rectangle(base.x, base.y, base.sx, base.sy, COLOR_SLIDER_DISABLED);
        canvas.rectangle(
            base.x + base.sy,
            base.y,
            base.sx - 2.0 * base.sy,
            base.sy,
            COLOR_SLIDER_DISABLED,
        );
    }
}

// ============================================================================
// 1. GM_MenuItemNum ('iten') — Key (0x5db370)
// ============================================================================

/// Numeric menu item (`GM_MenuItemNum`, `'iten'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItemNum {
    pub base: GmComponentBase,
    min_value: u32,
    max_value: u32,
    value: u32,
    buffer: String,
}

impl GmMenuItemNum {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        let buffer = Self::format_value(base.text.as_deref(), 0);
        Self {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer,
        }
    }

    fn format_value(fmt: Option<&str>, value: u32) -> String {
        match fmt {
            Some(f) => snprintf_single_u32(f, value, MENUITEMNUM_SIZE),
            None => String::new(),
        }
    }

    pub fn set_range_dword(&mut self, min: u32, max: u32) {
        self.min_value = min;
        self.max_value = max;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        self.buffer = Self::format_value(self.base.text.as_deref(), self.value);
    }

    pub fn set_dword(&mut self, value: u32) {
        self.value = value;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        self.buffer = Self::format_value(self.base.text.as_deref(), self.value);
    }

    pub fn get_dword(&self) -> u32 {
        self.value
    }

    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    /// `GM_MenuItemNum::Key` (`0x5db370`, RVA `0x1db370`, `g_m_comps.h:2204`).
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        match key {
            DIK_SPACE | DIK_RETURN | DIK_NUMPADENTER | DIK_EQUALS | DIK_ADD => {
                if self.value < self.max_value {
                    self.value += 1;
                }
                self.buffer = Self::format_value(self.base.text.as_deref(), self.value);
                self.base.id
            }
            DIK_MINUS | DIK_SUBTRACT => {
                if self.value > self.min_value {
                    self.value -= 1;
                }
                self.buffer = Self::format_value(self.base.text.as_deref(), self.value);
                self.base.id
            }
            _ => 0,
        }
    }
}

// ============================================================================
// 2. GM_RaceRoundItem ('rari') — GetType (0x5db510), SetBool (0x5db520)
// ============================================================================

/// Race round menu item (`GM_RaceRoundItem`, `'rari'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmRaceRoundItem {
    pub base: GmComponentBase,
    state_text: String,
    locked_text: String,
}

impl GmRaceRoundItem {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            state_text: text_db.get_text(TEXT_ROUND_UNLOCKED).to_owned(),
            locked_text: text_db.get_text(TEXT_ROUND_LOCKED).to_owned(),
        }
    }

    pub fn state_text(&self) -> &str {
        &self.state_text
    }

    pub fn locked_text(&self) -> &str {
        &self.locked_text
    }

    /// `GM_RaceRoundItem::GetType` (`0x5db510`, RVA `0x1db510`, `g_m_comps.h:2207`).
    pub fn get_type(&self) -> u32 {
        TYPE_RACE_ROUND_ITEM
    }

    /// `GM_RaceRoundItem::SetBool` (`0x5db520`, RVA `0x1db520`, `g_m_comps.h:2210`).
    pub fn set_bool(&mut self, value: bool, text_db: &TextDatabase) {
        let id = if value {
            TEXT_ROUND_COMPLETED
        } else {
            TEXT_ROUND_UNLOCKED
        };
        self.state_text = text_db.get_text(id).to_owned();
    }
}

// ============================================================================
// 3. GM_Button ('butt') — GetType (0x5db7a0), Draw (0x5db7b0)
// ============================================================================

/// Menu button (`GM_Button`, `'butt'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmButton {
    pub base: GmComponentBase,
}

impl GmButton {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self { base }
    }

    /// `GM_Button::GetType` (`0x5db7a0`, RVA `0x1db7a0`, `g_m_comps.h:2216`).
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON
    }

    /// `GM_Button::Draw` (`0x5db7b0`, RVA `0x1db7b0`, `g_m_comps.h:2219`).
    pub fn draw(&self, draw_flags: u32, canvas: &mut DrawCanvas) {
        let text_flags = standard_text_flags(self.base.flags);
        let enabled = (draw_flags & COMPF_ENABLED) != 0;
        let color = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            if enabled {
                COLOR_RED
            } else {
                COLOR_DARK_RED
            }
        } else if enabled {
            if (self.base.flags & COMPF_ALTERNATE_STYLE) != 0 {
                COLOR_WHITE
            } else {
                COLOR_BLACK
            }
        } else {
            COLOR_GREY
        };
        canvas.out_text(OutTextCall {
            text: self.base.text_str(),
            x: self.base.x,
            y: self.base.y,
            sx: self.base.sx,
            sy: self.base.sy,
            color,
            flags: text_flags,
            font: self.base.flags & COMPF_FONT,
        });
    }
}

// ============================================================================
// 4. GM_ButtonClean ('butc') — GetType (0x5db960), Mouse (0x5dc700)
// ============================================================================

/// Undrawn container button (`GM_ButtonClean`, `'butc'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmButtonClean {
    pub base: GmComponentBase,
}

impl GmButtonClean {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self { base }
    }

    /// `GM_ButtonClean::GetType` (`0x5db960`, RVA `0x1db960`, `g_m_comps.h:2222`).
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON_CLEAN
    }

    /// `GM_ButtonClean::Mouse` (`0x5dc700`, RVA `0x1dc700`, `g_m_comps.h:2270`).
    ///
    /// Also COMDAT-folded with `GM_NetPlayer::Mouse`.
    pub fn mouse(&mut self, input: MouseInput) -> u32 {
        if (input.buttons & MENUMOUSE_LEFT_RELEASED) != 0
            && self.base.is_over_active(input.x as f32, input.y as f32)
        {
            return self.base.id;
        }
        0
    }
}

// ============================================================================
// 5. GM_Slider ('slid') — GetType, SetFloat, GetFloat, Draw, Mouse, Key
// ============================================================================

/// Floating-point slider in `[0.0, 1.0]` (`GM_Slider`, `'slid'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmSlider {
    pub base: GmComponentBase,
    value: f32,
    force_updates: u32,
}

impl GmSlider {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            value: 0.5,
            force_updates: 0,
        }
    }

    pub fn duplicate_from(&self) -> Self {
        Self {
            base: self.base.duplicate_from(),
            value: self.value,
            force_updates: 0,
        }
    }

    fn force_update(&mut self) {
        self.force_updates = self.force_updates.wrapping_add(1);
    }

    pub fn force_update_count(&self) -> u32 {
        self.force_updates
    }

    /// `GM_Slider::GetType` (`0x5dba40`, RVA `0x1dba40`, `g_m_comps.h:2225`).
    pub fn get_type(&self) -> u32 {
        TYPE_SLIDER
    }

    /// `GM_Slider::SetFloat` (`0x5dba50`, RVA `0x1dba50`, `g_m_comps.h:2228`).
    pub fn set_float(&mut self, value: f32) {
        self.value = value;
        self.force_update();
    }

    /// `GM_Slider::GetFloat` (`0x5dba60`, RVA `0x1dba60`, `g_m_comps.h:2231`).
    pub fn get_float(&self) -> f32 {
        self.value
    }

    /// `GM_Slider::Draw` (`0x5dba70`, RVA `0x1dba70`, `g_m_comps.h:2234`).
    pub fn draw(&self, _draw_flags: u32, canvas: &mut DrawCanvas) {
        let bar = self.value * (self.base.sx - 2.0 * self.base.sy);
        draw_slider_common(&self.base, bar, canvas);
    }

    /// `GM_Slider::Mouse` (`0x5dbc90`, RVA `0x1dbc90`, `g_m_comps.h:2237`).
    pub fn mouse(&mut self, input: MouseInput) -> u32 {
        let mouse_x = input.x as f32;
        if self.base.is_over_active(mouse_x, input.y as f32) {
            let width = self.base.sx - 2.0 * self.base.sy;
            if (input.buttons & MENUMOUSE_LEFT) != 0 {
                let pos = (mouse_x - (self.base.x + self.base.sy)) as i32;
                if pos < 0 {
                    self.value = (self.value - input.time as f32 * 0.002).max(0.0);
                } else if (pos as f32) > width {
                    self.value = (self.value + input.time as f32 * 0.002).min(1.0);
                } else {
                    self.value = if width != 0.0 {
                        (pos as f32) / width
                    } else {
                        0.0
                    };
                }
                self.force_update();
                return self.base.id;
            }
        }
        0
    }

    /// `GM_Slider::Key` (`0x5dbda0`, RVA `0x1dbda0`, `g_m_comps.h:2240`).
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        match key {
            DIK_RIGHT => {
                self.value = (self.value + 0.1).min(1.0);
                self.force_update();
                self.base.id
            }
            DIK_LEFT => {
                self.value = (self.value - 0.1).max(0.0);
                self.force_update();
                self.base.id
            }
            _ => 0,
        }
    }
}

// ============================================================================
// 6. GM_SliderInteger ('sldi') — GetType, SetDword, SetRangeDword, Draw, Mouse, Key
// ============================================================================

/// Integer slider (`GM_SliderInteger`, `'sldi'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmSliderInteger {
    pub base: GmComponentBase,
    min_value: i32,
    max_value: i32,
    value: i32,
    force_updates: u32,
}

impl GmSliderInteger {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            min_value: 0,
            max_value: 10,
            value: 0,
            force_updates: 0,
        }
    }

    fn force_update(&mut self) {
        self.force_updates = self.force_updates.wrapping_add(1);
    }

    pub fn force_update_count(&self) -> u32 {
        self.force_updates
    }

    pub fn get_dword(&self) -> u32 {
        self.value as u32
    }

    pub fn min_value(&self) -> i32 {
        self.min_value
    }

    pub fn max_value(&self) -> i32 {
        self.max_value
    }

    /// `GM_SliderInteger::GetType` (`0x5dbf10`, RVA `0x1dbf10`, `g_m_comps.h:2243`).
    pub fn get_type(&self) -> u32 {
        TYPE_SLIDER_INTEGER
    }

    /// `GM_SliderInteger::SetDword` (`0x5dbf20`, RVA `0x1dbf20`, `g_m_comps.h:2246`).
    pub fn set_dword(&mut self, value: u32) {
        self.value = value as i32;
        self.force_update();
    }

    /// `GM_SliderInteger::SetRangeDword` (`0x5dce30`, RVA `0x1dce30`, `g_m_comps.h:2312`).
    ///
    /// Also COMDAT-folded with `GM_ButtonSelect::SetRangeDword`.
    pub fn set_range_dword(&mut self, min: u32, max: u32) {
        self.min_value = min as i32;
        self.max_value = max as i32;
    }

    /// `GM_SliderInteger::Draw` (`0x5dbf30`, RVA `0x1dbf30`, `g_m_comps.h:2249`).
    pub fn draw(&self, _draw_flags: u32, canvas: &mut DrawCanvas) {
        let offset = (self.value.wrapping_sub(self.min_value)) as f32;
        let span = (self.max_value.wrapping_sub(self.min_value)) as f32;
        let bar = if span != 0.0 {
            offset * (self.base.sx - 2.0 * self.base.sy) / span
        } else {
            0.0
        };
        draw_slider_common(&self.base, bar, canvas);
    }

    /// `GM_SliderInteger::Mouse` (`0x5dc170`, RVA `0x1dc170`, `g_m_comps.h:2252`).
    pub fn mouse(&mut self, input: MouseInput) -> u32 {
        let mouse_x = input.x as f32;
        if self.base.is_over_active(mouse_x, input.y as f32) {
            let width = self.base.sx - 2.0 * self.base.sy;
            if (input.buttons & MENUMOUSE_LEFT) != 0 {
                let pos = (mouse_x - (self.base.x + self.base.sy)) as i32;
                if pos < 0 {
                    if (input.buttons & MENUMOUSE_LEFT_PRESSED) != 0 {
                        self.value = self.value.wrapping_sub(1);
                        if self.value < self.min_value {
                            self.value = self.min_value;
                        }
                        self.force_update();
                    } else {
                        return 0;
                    }
                } else if (pos as f32) > width {
                    if (input.buttons & MENUMOUSE_LEFT_PRESSED) != 0 {
                        self.value = self.value.wrapping_add(1);
                        if self.value > self.max_value {
                            self.value = self.max_value;
                        }
                        self.force_update();
                    } else {
                        return 0;
                    }
                } else {
                    let f = if width != 0.0 {
                        (pos as f32) / width * ((self.max_value.wrapping_sub(self.min_value)) as f32)
                            + (self.min_value as f32)
                    } else {
                        self.min_value as f32
                    };
                    self.value = if f >= 0.0 {
                        (f + 0.5) as i32
                    } else {
                        (f - 0.5) as i32
                    };
                    self.force_update();
                }
                return self.base.id;
            }
        }
        0
    }

    /// `GM_SliderInteger::Key` (`0x5dc290`, RVA `0x1dc290`, `g_m_comps.h:2255`).
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        match key {
            DIK_RIGHT => {
                self.value = self.value.wrapping_add(1);
                if self.value > self.max_value {
                    self.value = self.min_value;
                }
                self.force_update();
                self.base.id
            }
            DIK_LEFT => {
                self.value = self.value.wrapping_sub(1);
                if self.value < self.min_value {
                    self.value = self.max_value;
                }
                self.force_update();
                self.base.id
            }
            _ => 0,
        }
    }
}

// ============================================================================
// 7. GM_NetPlayer ('netp') — GetType, SetPointer, GetPointer, Draw
// ============================================================================

/// Multiplayer lobby player row (`GM_NetPlayer`, `'netp'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmNetPlayer {
    pub base: GmComponentBase,
    name: [u8; NETPLAYER_NAME_SIZE],
    car_name: [u8; NETPLAYER_NAME_SIZE],
    player: usize,
    name_text: String,
    car_text: String,
    ready_text: String,
    ai_text: String,
}

impl GmNetPlayer {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let base = GmComponentBase::from_design(design, screen_scale, text_db);
        Self {
            base,
            name: [0; NETPLAYER_NAME_SIZE],
            car_name: [0; NETPLAYER_NAME_SIZE],
            player: 0,
            name_text: text_db.get_text(TEXT_PLAYER_NAME).to_owned(),
            car_text: text_db.get_text(TEXT_CAR_NAME).to_owned(),
            ready_text: text_db.get_text(TEXT_READY_MARK).to_owned(),
            ai_text: text_db.get_text(TEXT_AI_MARK).to_owned(),
        }
    }

    pub fn name_buf(&self) -> &[u8; NETPLAYER_NAME_SIZE] {
        &self.name
    }

    pub fn car_name_buf(&self) -> &[u8; NETPLAYER_NAME_SIZE] {
        &self.car_name
    }

    /// `GM_NetPlayer::GetType` (`0x5dc450`, RVA `0x1dc450`, `g_m_comps.h:2258`).
    pub fn get_type(&self) -> u32 {
        TYPE_NET_PLAYER
    }

    /// `GM_NetPlayer::SetPointer` (`0x5dc460`, RVA `0x1dc460`, `g_m_comps.h:2261`).
    pub fn set_pointer(&mut self, value: usize) {
        self.player = value;
    }

    /// `GM_NetPlayer::GetPointer` (`0x5dc470`, RVA `0x1dc470`, `g_m_comps.h:2264`).
    pub fn get_pointer(&self) -> usize {
        self.player
    }

    /// `GM_NetPlayer::Draw` (`0x5dc480`, RVA `0x1dc480`, `g_m_comps.h:2267`).
    pub fn draw(&self, _draw_flags: u32, canvas: &mut DrawCanvas) {
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        if (self.base.flags & COMPF_ALTERNATE_STYLE) != 0 {
            canvas.rectangle_filled(x, y, sx, sy, COLOR_GREY, None);
            canvas.out_text(OutTextCall {
                text: &self.name_text,
                x: x + sy,
                y,
                sx,
                sy,
                color: COLOR_BLACK,
                flags: 0,
                font: 0,
            });
            canvas.out_text(OutTextCall {
                text: &self.car_text,
                x: x + sx / 2.0,
                y,
                sx,
                sy,
                color: COLOR_BLACK,
                flags: 0,
                font: 0,
            });
        } else {
            if (self.base.id & 1) != 0 {
                canvas.rectangle_filled(x, y, sx, sy, COLOR_GREY_HALF, None);
            }
            canvas.rectangle(x, y, sx, sy, COLOR_SLIDER_DISABLED);
            canvas.rectangle(x + sy, y, sx / 2.0 - sy, sy, COLOR_SLIDER_DISABLED);
            if (self.base.flags & COMPF_TEXT_RED) != 0 {
                canvas.out_text(OutTextCall {
                    text: &self.ready_text,
                    x,
                    y,
                    sx: sy,
                    sy,
                    color: COLOR_READY_GREEN,
                    flags: OUTTEXT_CENTER,
                    font: 0,
                });
            } else if (self.base.flags & COMPF_AI) != 0 {
                canvas.out_text(OutTextCall {
                    text: &self.ai_text,
                    x,
                    y,
                    sx: sy,
                    sy,
                    color: COLOR_AI_BLUE,
                    flags: OUTTEXT_CENTER,
                    font: 0,
                });
            }
            canvas.out_text(OutTextCall {
                text: &self.name_text,
                x: x + sy,
                y,
                sx,
                sy: sy * 0.8,
                color: COLOR_BLACK,
                flags: 0,
                font: 0,
            });
            canvas.out_text(OutTextCall {
                text: &self.car_text,
                x: x + sx / 2.0,
                y,
                sx,
                sy: sy * 0.8,
                color: COLOR_BLACK,
                flags: 0,
                font: 0,
            });
            if (self.base.flags & COMPF_X_BOX) != 0 {
                canvas.out_text(OutTextCall {
                    text: "X",
                    x: x + sx - sy,
                    y,
                    sx: sy,
                    sy,
                    color: COLOR_BLACK,
                    flags: OUTTEXT_CENTER,
                    font: 1,
                });
                let bevel = if (self.base.flags & COMPF_ACTIVE) != 0 {
                    if (self.base.flags & COMPF_PRESSED) != 0 {
                        BEVEL_OUTER_SUNK | BEVEL_INNER_SUNK
                    } else {
                        BEVEL_RAISED
                    }
                } else {
                    BEVEL_OUTER_SUNK
                };
                canvas.rectangle_bb(x + sx - sy, y, sy, sy, bevel);
            }
        }
    }
}

// ============================================================================
// 8. GM_TextEdit ('edit') — GetType, GetText, SetDword, Key, Draw
// ============================================================================

/// Editable single-line text field (`GM_TextEdit`, `'edit'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmTextEdit {
    pub base: GmComponentBase,
    buffer: String,
    max_length: u32,
}

impl GmTextEdit {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        let max_length = (TEXTEDIT_SIZE - 1) as u32;
        let buffer = match base.text.as_deref() {
            Some(t) => truncate_utf8(t, max_length as usize),
            None => String::new(),
        };
        Self {
            base,
            buffer,
            max_length,
        }
    }

    pub fn max_length(&self) -> u32 {
        self.max_length
    }

    /// `GM_TextEdit::GetType` (`0x5dc850`, RVA `0x1dc850`, `g_m_comps.h:2273`).
    pub fn get_type(&self) -> u32 {
        TYPE_TEXT_EDIT
    }

    /// `GM_TextEdit::GetText` (`0x5dc8a0`, RVA `0x1dc8a0`, `g_m_comps.h:2279`).
    pub fn get_text(&self) -> &str {
        &self.buffer
    }

    /// `GM_TextEdit::SetDword` (`0x5dc8b0`, RVA `0x1dc8b0`, `g_m_comps.h:2282`).
    pub fn set_dword(&mut self, value: u32) {
        self.max_length = value.min((TEXTEDIT_SIZE - 1) as u32);
        let limit = self.max_length as usize;
        if self.buffer.chars().count() > limit {
            self.buffer = self.buffer.chars().take(limit).collect();
        }
    }

    /// `GM_TextEdit::Key` (`0x5dc8f0`, RVA `0x1dc8f0`, `g_m_comps.h:2285`).
    pub fn key(&mut self, _shift_keys: u32, key: u32, char_input: &mut CharInputQueue) -> u32 {
        if key != DIK_BACK {
            if self.buffer.chars().count() < self.max_length as usize {
                let c = char_input.read_char();
                if c >= b' ' {
                    self.buffer.push(c as char);
                }
            }
        } else {
            self.buffer.pop();
        }
        0
    }

    /// `GM_TextEdit::Draw` (`0x5dc950`, RVA `0x1dc950`, `g_m_comps.h:2288`).
    pub fn draw(&self, draw_flags: u32, canvas: &mut DrawCanvas) {
        let end = canvas.out_text(OutTextCall {
            text: &self.buffer,
            x: self.base.x,
            y: self.base.y,
            sx: self.base.sx,
            sy: self.base.sy,
            color: COLOR_BLACK,
            flags: OUTTEXT_CENTER | OUTTEXT_FIT,
            font: 0,
        });
        if (self.base.flags & COMPF_ACTIVE) != 0 && (draw_flags & MENUDRAW_CURSOR) != 0 {
            canvas.out_text(OutTextCall {
                text: "_",
                x: end,
                y: self.base.y,
                sx: self.base.sx,
                sy: self.base.sy,
                color: COLOR_BLACK,
                flags: 0,
                font: 0,
            });
        }
    }
}

// ============================================================================
// 9. GM_CheckBox ('chck') — GetType, Draw, SetBool, GetBool, Key, Mouse
// ============================================================================

/// Toggleable checkbox (`GM_CheckBox`, `'chck'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmCheckBox {
    pub base: GmComponentBase,
    checked: bool,
}

impl GmCheckBox {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            checked: false,
        }
    }

    /// `GM_CheckBox::GetType` (`0x5dcae0`, RVA `0x1dcae0`, `g_m_comps.h:2291`).
    pub fn get_type(&self) -> u32 {
        TYPE_CHECK_BOX
    }

    /// `GM_CheckBox::Draw` (`0x5dcaf0`, RVA `0x1dcaf0`, `g_m_comps.h:2294`).
    ///
    /// Note: VC6 branches on `COMPF_ACTIVE` when `COMPF_ENABLED` is set, but both
    /// branches emit identical black geometry and text.
    pub fn draw(&self, _draw_flags: u32, canvas: &mut DrawCanvas) {
        let color = if (self.base.flags & COMPF_ENABLED) != 0 {
            COLOR_BLACK
        } else {
            COLOR_SLIDER_DISABLED
        };
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        canvas.rectangle(x + sy * 0.1, y, sy * 0.8, sy * 0.8, color);
        if self.checked {
            canvas.out_text(OutTextCall {
                text: "X",
                x,
                y,
                sx: sy,
                sy: sy * 0.8,
                color,
                flags: OUTTEXT_CENTER,
                font: 0,
            });
        }
        canvas.out_text(OutTextCall {
            text: self.base.text_str(),
            x: x + sy,
            y,
            sx,
            sy,
            color,
            flags: 0,
            font: 1,
        });
    }

    /// `GM_CheckBox::SetBool` (`0x5dccc0`, RVA `0x1dccc0`, `g_m_comps.h:2297`).
    pub fn set_bool(&mut self, value: bool) {
        self.checked = value;
    }

    /// `GM_CheckBox::GetBool` (`0x5dccd0`, RVA `0x1dccd0`, `g_m_comps.h:2300`).
    pub fn get_bool(&self) -> bool {
        self.checked
    }

    /// `GM_CheckBox::Key` (`0x5dcce0`, RVA `0x1dcce0`, `g_m_comps.h:2303`).
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            self.checked = !self.checked;
            return self.base.id;
        }
        0
    }

    /// `GM_CheckBox::Mouse` (`0x5dcd10`, RVA `0x1dcd10`, `g_m_comps.h:2306`).
    pub fn mouse(&mut self, input: MouseInput) -> u32 {
        if (input.buttons & MENUMOUSE_LEFT_RELEASED) != 0
            && self.base.is_over_active(input.x as f32, input.y as f32)
        {
            self.checked = !self.checked;
            return self.base.id;
        }
        0
    }
}

// ============================================================================
// 10. GM_ButtonSelect ('bsel') — GetType, Mouse, Key
// ============================================================================

/// Cyclic text-database selection button (`GM_ButtonSelect`, `'bsel'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmButtonSelect {
    pub base: GmComponentBase,
    first_text: u32,
    last_text: u32,
}

impl GmButtonSelect {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            first_text: 0,
            last_text: 0,
        }
    }

    /// Mirrors `GM_ButtonSelect::SetRangeDword` (COMDAT-folded with `GM_SliderInteger::SetRangeDword` at `0x5dce30`).
    pub fn set_range_dword(&mut self, min: u32, max: u32) {
        self.first_text = min;
        self.last_text = max;
    }

    fn advance_text(&mut self, text_db: &TextDatabase) {
        let next = self.base.text_id.wrapping_add(1);
        self.base.text_id = if next > self.last_text {
            self.first_text
        } else {
            next
        };
        self.base.text = Some(text_db.get_text(self.base.text_id).to_owned());
    }

    /// `GM_ButtonSelect::GetType` (`0x5dce20`, RVA `0x1dce20`, `g_m_comps.h:2309`).
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON_SELECT
    }

    /// `GM_ButtonSelect::Mouse` (`0x5dce50`, RVA `0x1dce50`, `g_m_comps.h:2315`).
    pub fn mouse(&mut self, input: MouseInput, text_db: &TextDatabase) -> u32 {
        if (input.buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            self.advance_text(text_db);
            return self.base.id;
        }
        0
    }

    /// `GM_ButtonSelect::Key` (`0x5dce90`, RVA `0x1dce90`, `g_m_comps.h:2318`).
    pub fn key(&mut self, _shift_keys: u32, key: u32, text_db: &TextDatabase) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            self.advance_text(text_db);
            return self.base.id;
        }
        0
    }
}

// ============================================================================
// 11. GM_ButtonSelectBool ('bslb') — GetType, SetRangeDword, SetBool, GetBool, Draw, Mouse, Key
// ============================================================================

/// Boolean two-label selection button (`GM_ButtonSelectBool`, `'bslb'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmButtonSelectBool {
    pub base: GmComponentBase,
    false_text: u32,
    true_text: u32,
    value: bool,
}

impl GmButtonSelectBool {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            false_text: 0,
            true_text: 0,
            value: false,
        }
    }

    fn sync_text(&mut self, text_db: &TextDatabase) {
        let id = if self.value {
            self.true_text
        } else {
            self.false_text
        };
        self.base.set_text_id(id, text_db);
    }

    /// `GM_ButtonSelectBool::GetType` (`0x5dcfc0`, RVA `0x1dcfc0`, `g_m_comps.h:2321`).
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON_SELECT_BOOL
    }

    /// `GM_ButtonSelectBool::SetRangeDword` (`0x5dcfd0`, RVA `0x1dcfd0`, `g_m_comps.h:2324`).
    pub fn set_range_dword(&mut self, min: u32, max: u32, text_db: &TextDatabase) {
        self.false_text = min;
        self.true_text = max;
        self.sync_text(text_db);
    }

    /// `GM_ButtonSelectBool::SetBool` (`0x5dd000`, RVA `0x1dd000`, `g_m_comps.h:2327`).
    pub fn set_bool(&mut self, value: bool, text_db: &TextDatabase) {
        self.value = value;
        self.sync_text(text_db);
    }

    /// `GM_ButtonSelectBool::GetBool` (`0x5dd030`, RVA `0x1dd030`, `g_m_comps.h:2330`).
    pub fn get_bool(&self) -> bool {
        self.value
    }

    /// `GM_ButtonSelectBool::Draw` (`0x5dd040`, RVA `0x1dd040`, `g_m_comps.h:2334`).
    ///
    /// Also COMDAT-folded with `GM_ButtonSelect::Draw`.
    pub fn draw(&self, draw_flags: u32, canvas: &mut DrawCanvas) {
        let text_flags = standard_text_flags(self.base.flags);
        let color = if (draw_flags & COMPF_ENABLED) != 0 {
            COLOR_BLACK
        } else {
            COLOR_GREY
        };
        canvas.out_text(OutTextCall {
            text: self.base.text_str(),
            x: self.base.x,
            y: self.base.y,
            sx: self.base.sx,
            sy: self.base.sy,
            color,
            flags: text_flags,
            font: self.base.flags & COMPF_FONT,
        });
    }

    /// `GM_ButtonSelectBool::Mouse` (`0x5dd0d0`, RVA `0x1dd0d0`, `g_m_comps.h:2337`).
    pub fn mouse(&mut self, input: MouseInput, text_db: &TextDatabase) -> u32 {
        if (input.buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            self.value = !self.value;
            self.sync_text(text_db);
            return self.base.id;
        }
        0
    }

    /// `GM_ButtonSelectBool::Key` (`0x5dd120`, RVA `0x1dd120`, `g_m_comps.h:2340`).
    pub fn key(&mut self, _shift_keys: u32, key: u32, text_db: &TextDatabase) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            self.value = !self.value;
            self.sync_text(text_db);
            return self.base.id;
        }
        0
    }
}

// ============================================================================
// 12. GM_EditNum ('edin') — GetType, SetRangeDword, SetDword, Draw, Key
// ============================================================================

/// Outlined numeric spinner box (`GM_EditNum`, `'edin'`, `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmEditNum {
    pub base: GmComponentBase,
    min_value: u32,
    max_value: u32,
    value: u32,
    buffer: String,
}

impl GmEditNum {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer: Self::format_decimal(0),
        }
    }

    fn format_decimal(value: u32) -> String {
        snprintf_single_u32("%d", value, MENUITEMNUM_SIZE)
    }

    pub fn get_dword(&self) -> u32 {
        self.value
    }

    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    /// `GM_EditNum::GetType` (`0x5dd290`, RVA `0x1dd290`, `g_m_comps.h:2343`).
    pub fn get_type(&self) -> u32 {
        TYPE_EDIT_NUM
    }

    /// `GM_EditNum::SetRangeDword` (`0x5dd2a0`, RVA `0x1dd2a0`, `g_m_comps.h:2346`).
    pub fn set_range_dword(&mut self, min: u32, max: u32) {
        self.min_value = min;
        self.max_value = max;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        self.buffer = Self::format_decimal(self.value);
    }

    /// `GM_EditNum::SetDword` (`0x5dd2e0`, RVA `0x1dd2e0`, `g_m_comps.h:2349`).
    pub fn set_dword(&mut self, value: u32) {
        self.value = value;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        self.buffer = Self::format_decimal(self.value);
    }

    /// `GM_EditNum::Draw` (`0x5dd320`, RVA `0x1dd320`, `g_m_comps.h:2352`).
    pub fn draw(&self, draw_flags: u32, canvas: &mut DrawCanvas) {
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        canvas.rectangle(x, y, sx, sy, COLOR_BLACK);
        canvas.rectangle_filled(x + sx - 10.0, y, 10.0, sy, COLOR_BLACK, None);
        let text_flags = standard_text_flags(self.base.flags);
        let color = if (draw_flags & COMPF_ENABLED) != 0 {
            if (self.base.flags & COMPF_TEXT_RED) != 0 {
                COLOR_RED
            } else {
                COLOR_BLACK
            }
        } else {
            COLOR_GREY
        };
        canvas.out_text(OutTextCall {
            text: &self.buffer,
            x,
            y,
            sx,
            sy,
            color,
            flags: text_flags,
            font: self.base.flags & COMPF_FONT,
        });
    }

    /// `GM_EditNum::Key` (`0x5dd4d0`, RVA `0x1dd4d0`, `g_m_comps.h:2358`).
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        match key {
            DIK_SPACE | DIK_RETURN | DIK_NUMPADENTER | DIK_EQUALS | DIK_ADD => {
                if self.value < self.max_value {
                    self.value += 1;
                }
                self.buffer = Self::format_decimal(self.value);
                self.base.id
            }
            DIK_MINUS | DIK_SUBTRACT => {
                if self.value > self.min_value {
                    self.value -= 1;
                }
                self.buffer = Self::format_decimal(self.value);
                self.base.id
            }
            _ => 0,
        }
    }
}

// ============================================================================
// 13. GM_ListCars ('lstc') — SetPointer (0x5df350), GetDword (0x5df370)
// ============================================================================

/// Car list component (`GM_ListCars`, `'lstc'`, `g_m_comps2.h`; folded copies referenced in `g_m_comps.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmListCars {
    pub base: GmComponentBase,
    items_ptr: usize,
    target: u32,
    selected: u32,
    scroll: f32,
    row_height: f32,
}

impl GmListCars {
    pub fn new(design: &GmDesignStruct, screen_scale: (f32, f32), text_db: &TextDatabase) -> Self {
        let mut base = GmComponentBase::from_design(design, screen_scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            items_ptr: 0,
            target: 0,
            selected: 0,
            scroll: 0.0,
            row_height: screen_scale.1 * LISTCARS_ROW_HEIGHT,
        }
    }

    pub fn items_ptr(&self) -> usize {
        self.items_ptr
    }

    pub fn target(&self) -> u32 {
        self.target
    }

    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    pub fn row_height(&self) -> f32 {
        self.row_height
    }

    pub fn set_dword(&mut self, value: u32) {
        self.target = value;
        self.selected = value;
    }

    /// `GM_ListCars::SetPointer` (`0x5df350`, RVA `0x1df350`, `g_m_comps.h:2362`).
    ///
    /// COMDAT-folded with `GM_ProgressBar::SetFloat` (both store a 4-byte field at `+0x40`).
    pub fn set_pointer(&mut self, value: usize) {
        self.items_ptr = value;
    }

    /// `GM_ListCars::GetDword` (`0x5df370`, RVA `0x1df370`, `g_m_comps.h:2366`).
    ///
    /// COMDAT-folded with `GM_MenuItemNum::GetDword`, `GM_SliderInteger::GetDword`,
    /// and `GM_EditNum::GetDword` (all return the 4-byte field at `+0x48`).
    pub fn get_dword(&self) -> u32 {
        self.selected
    }
}

// ============================================================================
// Unit Tests — Complete Coverage of All 51 VC6 Parity Functions (Indices 52..103)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_f32_eq(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    fn sample_design(id: u32, x: f32, y: f32, sx: f32, sy: f32, text_id: u32, flags: u32) -> GmDesignStruct {
        GmDesignStruct {
            id,
            comp_type: 0,
            x,
            y,
            sx,
            sy,
            text_id,
            flags,
        }
    }

    fn sample_text_db() -> TextDatabase {
        let mut db = TextDatabase::new();
        db.insert(1, "Laps: %d");
        db.insert(2, "Round 1");
        db.insert(3, "Start");
        db.insert(4, "PlayerOne");
        db.insert(5, "Enable Audio");
        db.insert(10, "Easy");
        db.insert(11, "Normal");
        db.insert(12, "Hard");
        db.insert(20, "Off");
        db.insert(21, "On");
        db.insert(TEXT_ROUND_LOCKED, "Locked");
        db.insert(TEXT_ROUND_UNLOCKED, "Unlocked");
        db.insert(TEXT_ROUND_COMPLETED, "Completed");
        db.insert(TEXT_PLAYER_NAME, "Player Name");
        db.insert(TEXT_CAR_NAME, "Car Name");
        db.insert(TEXT_READY_MARK, "R");
        db.insert(TEXT_AI_MARK, "AI");
        db
    }

    #[test]
    fn test_menu_item_num_key_0x5db370() {
        let db = sample_text_db();
        let design = sample_design(101, 10.0, 20.0, 200.0, 30.0, 1, COMPF_VISIBLE | COMPF_ENABLED);
        let mut item = GmMenuItemNum::new(&design, (1.0, 1.0), &db);
        item.set_range_dword(2, 5);
        assert_eq!(item.get_dword(), 2);
        assert_eq!(item.buffer(), "Laps: 2");

        // Decrement at min clamps and still returns component id
        assert_eq!(item.key(0, DIK_MINUS), 101);
        assert_eq!(item.get_dword(), 2);
        assert_eq!(item.buffer(), "Laps: 2");

        // All increment keys: SPACE, RETURN, NUMPADENTER, EQUALS, ADD
        assert_eq!(item.key(0, DIK_SPACE), 101);
        assert_eq!(item.get_dword(), 3);
        assert_eq!(item.buffer(), "Laps: 3");

        assert_eq!(item.key(0, DIK_RETURN), 101);
        assert_eq!(item.get_dword(), 4);

        assert_eq!(item.key(0, DIK_NUMPADENTER), 101);
        assert_eq!(item.get_dword(), 5);
        assert_eq!(item.buffer(), "Laps: 5");

        // Clamp at max still returns id
        assert_eq!(item.key(0, DIK_EQUALS), 101);
        assert_eq!(item.get_dword(), 5);
        assert_eq!(item.key(0, DIK_ADD), 101);
        assert_eq!(item.get_dword(), 5);

        // Decrement keys: MINUS, SUBTRACT
        assert_eq!(item.key(0, DIK_SUBTRACT), 101);
        assert_eq!(item.get_dword(), 4);
        assert_eq!(item.key(0, DIK_MINUS), 101);
        assert_eq!(item.get_dword(), 3);

        // Unrecognized key returns 0 and leaves value unchanged
        assert_eq!(item.key(0, DIK_LEFT), 0);
        assert_eq!(item.get_dword(), 3);
    }

    #[test]
    fn test_race_round_item_get_type_and_set_bool_0x5db510_0x5db520() {
        let db = sample_text_db();
        let design = sample_design(201, 0.0, 0.0, 150.0, 20.0, 2, COMPF_VISIBLE | COMPF_ENABLED);
        let mut item = GmRaceRoundItem::new(&design, (1.0, 1.0), &db);
        assert_eq!(item.get_type(), TYPE_RACE_ROUND_ITEM);
        assert_eq!(item.get_type(), 0x7261_7269);
        assert_eq!(item.state_text(), "Unlocked");
        assert_eq!(item.locked_text(), "Locked");

        item.set_bool(true, &db);
        assert_eq!(item.state_text(), "Completed");

        item.set_bool(false, &db);
        assert_eq!(item.state_text(), "Unlocked");
    }

    #[test]
    fn test_button_get_type_and_draw_all_color_modes_0x5db7a0_0x5db7b0() {
        let db = sample_text_db();
        let cases = [
            (0u32, COMPF_ENABLED, COLOR_BLACK),
            (0u32, 0u32, COLOR_GREY),
            (COMPF_ALTERNATE_STYLE, COMPF_ENABLED, COLOR_WHITE),
            (COMPF_ALTERNATE_STYLE, 0u32, COLOR_GREY),
            (COMPF_ALTERNATE_COLOR, COMPF_ENABLED, COLOR_RED),
            (COMPF_ALTERNATE_COLOR, 0u32, COLOR_DARK_RED),
            (COMPF_ALTERNATE_STYLE | COMPF_ALTERNATE_COLOR, COMPF_ENABLED, COLOR_RED),
            (COMPF_ALTERNATE_STYLE | COMPF_ALTERNATE_COLOR, 0u32, COLOR_DARK_RED),
        ];

        for (style_flags, draw_flags, expected_color) in cases {
            let design = sample_design(
                301,
                12.0,
                34.0,
                120.0,
                24.0,
                3,
                style_flags | COMPF_ACTIVE | COMPF_TEXT_CENTER | 2,
            );
            let btn = GmButton::new(&design, (1.0, 1.0), &db);
            assert_eq!(btn.get_type(), TYPE_BUTTON);

            let mut canvas = DrawCanvas::new();
            btn.draw(draw_flags, &mut canvas);
            assert_eq!(canvas.commands().len(), 1);
            assert_eq!(
                canvas.commands()[0],
                DrawCommand::OutText {
                    text: "Start".to_owned(),
                    x: 12.0,
                    y: 34.0,
                    sx: 120.0,
                    sy: 24.0,
                    color: expected_color,
                    flags: OUTTEXT_UNDERLINE | OUTTEXT_CENTER,
                    font: 2,
                }
            );
        }
    }

    #[test]
    fn test_button_clean_get_type_and_mouse_0x5db960_0x5dc700() {
        let db = sample_text_db();
        let design = sample_design(401, 50.0, 60.0, 100.0, 40.0, 0, COMPF_VISIBLE | COMPF_ENABLED);
        let mut btn = GmButtonClean::new(&design, (1.0, 1.0), &db);
        assert_eq!(btn.get_type(), TYPE_BUTTON_CLEAN);

        // Inside bounds with left released -> clicks
        assert_eq!(
            btn.mouse(MouseInput {
                x: 100,
                y: 80,
                z: 0,
                buttons: MENUMOUSE_LEFT_RELEASED,
                time: 16,
            }),
            401
        );
        // Exact inclusive boundary
        assert_eq!(
            btn.mouse(MouseInput {
                x: 150,
                y: 100,
                z: 0,
                buttons: MENUMOUSE_LEFT_RELEASED,
                time: 16,
            }),
            401
        );
        // Outside bounds
        assert_eq!(
            btn.mouse(MouseInput {
                x: 151,
                y: 80,
                z: 0,
                buttons: MENUMOUSE_LEFT_RELEASED,
                time: 16,
            }),
            0
        );
        // Pressed without released
        assert_eq!(
            btn.mouse(MouseInput {
                x: 100,
                y: 80,
                z: 0,
                buttons: MENUMOUSE_LEFT | MENUMOUSE_LEFT_PRESSED,
                time: 16,
            }),
            0
        );
    }

    #[test]
    fn test_slider_all_six_methods_0x5dba40_to_0x5dbda0() {
        let db = sample_text_db();
        let design = sample_design(
            501,
            100.0,
            40.0,
            240.0,
            20.0,
            0,
            COMPF_VISIBLE | COMPF_ENABLED,
        );
        let mut slider = GmSlider::new(&design, (1.0, 1.0), &db);
        assert_eq!(slider.get_type(), TYPE_SLIDER);
        assert_f32_eq(slider.get_float(), 0.5);

        slider.set_float(0.25);
        assert_f32_eq(slider.get_float(), 0.25);
        assert_eq!(slider.force_update_count(), 1);

        // Draw enabled inactive: bar first, then 2 rects, then 2 black arrows
        let mut canvas = DrawCanvas::new();
        slider.draw(COMPF_ENABLED, &mut canvas);
        assert_eq!(canvas.commands().len(), 5);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::RectangleFilled {
                x: 120.0,
                y: 40.0,
                sx: 50.0,
                sy: 20.0,
                color: COLOR_SLIDER_RED,
                texture: None,
            }
        );
        assert_eq!(
            canvas.commands()[3],
            DrawCommand::Triangle {
                x: 105.0,
                y: 45.0,
                sx: 10.0,
                sy: 10.0,
                direction: TRIANGLE_LEFT,
                color: COLOR_BLACK,
            }
        );

        // Draw enabled active -> red arrows
        slider.base.flags |= COMPF_ACTIVE;
        canvas.clear();
        slider.draw(COMPF_ENABLED, &mut canvas);
        assert_eq!(
            canvas.commands()[4],
            DrawCommand::Triangle {
                x: 325.0,
                y: 45.0,
                sx: 10.0,
                sy: 10.0,
                direction: TRIANGLE_RIGHT,
                color: COLOR_SLIDER_RED,
            }
        );

        // Draw disabled -> triangles first, then grey bar and rects
        slider.base.flags &= !COMPF_ENABLED;
        canvas.clear();
        slider.draw(0, &mut canvas);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::Triangle {
                x: 105.0,
                y: 45.0,
                sx: 10.0,
                sy: 10.0,
                direction: TRIANGLE_LEFT,
                color: COLOR_SLIDER_DISABLED,
            }
        );
        assert_eq!(
            canvas.commands()[2],
            DrawCommand::RectangleFilled {
                x: 120.0,
                y: 40.0,
                sx: 50.0,
                sy: 20.0,
                color: COLOR_SLIDER_DISABLED_BAR,
                texture: None,
            }
        );

        // Mouse over bar (width = 240 - 40 = 200; bar starts at x=120)
        assert_eq!(
            slider.mouse(MouseInput {
                x: 220,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 10,
            }),
            501
        );
        assert_f32_eq(slider.get_float(), 0.5);

        // Mouse on left arrow (pos = 110 - 120 = -10 < 0): time=100 -> -0.2
        assert_eq!(
            slider.mouse(MouseInput {
                x: 110,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 100,
            }),
            501
        );
        assert_f32_eq(slider.get_float(), 0.3);

        // Clamp at 0.0 on left arrow
        assert_eq!(
            slider.mouse(MouseInput {
                x: 105,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 500,
            }),
            501
        );
        assert_f32_eq(slider.get_float(), 0.0);

        // Mouse on right arrow (pos = 330 - 120 = 210 > 200): time=600 -> clamp 1.0
        assert_eq!(
            slider.mouse(MouseInput {
                x: 330,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 600,
            }),
            501
        );
        assert_f32_eq(slider.get_float(), 1.0);

        // Outside bounds returns 0
        assert_eq!(
            slider.mouse(MouseInput {
                x: 50,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 10,
            }),
            0
        );

        // Key LEFT / RIGHT steps by 0.1 and clamps to [0.0, 1.0]
        assert_eq!(slider.key(0, DIK_RIGHT), 501);
        assert_f32_eq(slider.get_float(), 1.0);
        assert_eq!(slider.key(0, DIK_LEFT), 501);
        assert_f32_eq(slider.get_float(), 0.9);
        assert_eq!(slider.key(0, DIK_SPACE), 0);
        assert_eq!(slider.force_update_count(), 7);
    }

    #[test]
    fn test_slider_integer_all_six_methods_0x5dbf10_to_0x5dc290_and_0x5dce30() {
        let db = sample_text_db();
        let design = sample_design(
            601,
            100.0,
            40.0,
            240.0,
            20.0,
            0,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVE,
        );
        let mut slider = GmSliderInteger::new(&design, (1.0, 1.0), &db);
        assert_eq!(slider.get_type(), TYPE_SLIDER_INTEGER);

        slider.set_range_dword(2, 6);
        assert_eq!(slider.min_value(), 2);
        assert_eq!(slider.max_value(), 6);

        slider.set_dword(4);
        assert_eq!(slider.get_dword(), 4);
        assert_eq!(slider.force_update_count(), 1);

        // Draw at midpoint (4 in 2..=6 -> bar = 0.5 * 200 = 100)
        let mut canvas = DrawCanvas::new();
        slider.draw(COMPF_ENABLED, &mut canvas);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::RectangleFilled {
                x: 120.0,
                y: 40.0,
                sx: 100.0,
                sy: 20.0,
                color: COLOR_SLIDER_RED,
                texture: None,
            }
        );

        // Mouse on left arrow without LEFT_PRESSED -> returns 0, unchanged
        assert_eq!(
            slider.mouse(MouseInput {
                x: 110,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 16,
            }),
            0
        );
        assert_eq!(slider.get_dword(), 4);

        // Mouse on left arrow with LEFT_PRESSED -> decrements & clamps to min
        assert_eq!(
            slider.mouse(MouseInput {
                x: 110,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT | MENUMOUSE_LEFT_PRESSED,
                time: 16,
            }),
            601
        );
        assert_eq!(slider.get_dword(), 3);

        // Mouse on right arrow with LEFT_PRESSED -> increments & clamps to max
        slider.set_dword(6);
        assert_eq!(
            slider.mouse(MouseInput {
                x: 330,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT | MENUMOUSE_LEFT_PRESSED,
                time: 16,
            }),
            601
        );
        assert_eq!(slider.get_dword(), 6);

        // Mouse over bar: pos = 170 - 120 = 50 -> 50/200 * 4 + 2 = 3.0
        assert_eq!(
            slider.mouse(MouseInput {
                x: 170,
                y: 50,
                z: 0,
                buttons: MENUMOUSE_LEFT,
                time: 16,
            }),
            601
        );
        assert_eq!(slider.get_dword(), 3);

        // Key wraps around range ends
        slider.set_dword(6);
        assert_eq!(slider.key(0, DIK_RIGHT), 601);
        assert_eq!(slider.get_dword(), 2);
        assert_eq!(slider.key(0, DIK_LEFT), 601);
        assert_eq!(slider.get_dword(), 6);
        assert_eq!(slider.key(0, DIK_SPACE), 0);
    }

    #[test]
    fn test_net_player_all_four_methods_0x5dc450_to_0x5dc480() {
        let db = sample_text_db();

        // Header style (COMPF_ALTERNATE_STYLE)
        let header_design = sample_design(700, 10.0, 20.0, 400.0, 30.0, 0, COMPF_ALTERNATE_STYLE);
        let mut header = GmNetPlayer::new(&header_design, (1.0, 1.0), &db);
        assert_eq!(header.get_type(), TYPE_NET_PLAYER);
        assert_eq!(header.get_pointer(), 0);
        header.set_pointer(0x1234_5678);
        assert_eq!(header.get_pointer(), 0x1234_5678);

        let mut canvas = DrawCanvas::new();
        header.draw(0, &mut canvas);
        assert_eq!(canvas.commands().len(), 3);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::RectangleFilled {
                x: 10.0,
                y: 20.0,
                sx: 400.0,
                sy: 30.0,
                color: COLOR_GREY,
                texture: None,
            }
        );

        // Odd-id row with READY + X_BOX + ACTIVE + PRESSED
        let row_design = sample_design(
            701,
            10.0,
            50.0,
            400.0,
            30.0,
            0,
            COMPF_TEXT_RED | COMPF_AI | COMPF_X_BOX | COMPF_ACTIVE | COMPF_PRESSED,
        );
        let mut row = GmNetPlayer::new(&row_design, (1.0, 1.0), &db);
        canvas.clear();
        row.draw(0, &mut canvas);
        // Odd background + 2 rects + ready mark ("R") + name + car + "X" + bevel = 8
        assert_eq!(canvas.commands().len(), 8);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::RectangleFilled {
                x: 10.0,
                y: 50.0,
                sx: 400.0,
                sy: 30.0,
                color: COLOR_GREY_HALF,
                texture: None,
            }
        );
        assert_eq!(
            canvas.commands()[3],
            DrawCommand::OutText {
                text: "R".to_owned(),
                x: 10.0,
                y: 50.0,
                sx: 30.0,
                sy: 30.0,
                color: COLOR_READY_GREEN,
                flags: OUTTEXT_CENTER,
                font: 0,
            }
        );
        assert_eq!(
            canvas.commands()[7],
            DrawCommand::RectangleBb {
                x: 380.0,
                y: 50.0,
                sx: 30.0,
                sy: 30.0,
                style: BEVEL_OUTER_SUNK | BEVEL_INNER_SUNK,
            }
        );

        // Active unpressed + AI mark (without READY) + even id
        row.base.id = 702;
        row.base.flags = COMPF_AI | COMPF_X_BOX | COMPF_ACTIVE;
        canvas.clear();
        row.draw(0, &mut canvas);
        // No odd fill -> 7 commands
        assert_eq!(canvas.commands().len(), 7);
        assert_eq!(
            canvas.commands()[2],
            DrawCommand::OutText {
                text: "AI".to_owned(),
                x: 10.0,
                y: 50.0,
                sx: 30.0,
                sy: 30.0,
                color: COLOR_AI_BLUE,
                flags: OUTTEXT_CENTER,
                font: 0,
            }
        );
        assert_eq!(
            canvas.commands()[6],
            DrawCommand::RectangleBb {
                x: 380.0,
                y: 50.0,
                sx: 30.0,
                sy: 30.0,
                style: BEVEL_RAISED,
            }
        );

        // Inactive X_BOX -> BEVEL_OUTER_SUNK
        row.base.flags = COMPF_X_BOX;
        canvas.clear();
        row.draw(0, &mut canvas);
        assert_eq!(
            canvas.commands()[5],
            DrawCommand::RectangleBb {
                x: 380.0,
                y: 50.0,
                sx: 30.0,
                sy: 30.0,
                style: BEVEL_OUTER_SUNK,
            }
        );
    }

    #[test]
    fn test_text_edit_all_five_methods_0x5dc850_to_0x5dc950() {
        let db = sample_text_db();
        let design = sample_design(801, 20.0, 30.0, 200.0, 24.0, 4, COMPF_VISIBLE | COMPF_ACTIVE);
        let mut edit = GmTextEdit::new(&design, (1.0, 1.0), &db);
        assert_eq!(edit.get_type(), TYPE_TEXT_EDIT);
        assert_eq!(edit.get_text(), "PlayerOne");

        // SetDword clamps above TEXTEDIT_SIZE - 1 (63)
        edit.set_dword(100);
        assert_eq!(edit.max_length(), 63);

        // SetDword truncates existing buffer
        edit.set_dword(6);
        assert_eq!(edit.get_text(), "Player");

        // Key at max_length does NOT consume from ReadChar
        let mut input = CharInputQueue::new();
        input.push_str("XYZ");
        assert_eq!(edit.key(0, 0x1e, &mut input), 0);
        assert_eq!(input.read_count(), 0);
        assert_eq!(edit.get_text(), "Player");

        // Backspace removes last char
        assert_eq!(edit.key(0, DIK_BACK, &mut input), 0);
        assert_eq!(edit.get_text(), "Playe");

        // Control character (< 0x20) is read and ignored
        let mut ctrl_input = CharInputQueue::new();
        ctrl_input.push(0x0d);
        ctrl_input.push(b'r');
        assert_eq!(edit.key(0, 0x1c, &mut ctrl_input), 0);
        assert_eq!(edit.get_text(), "Playe");
        assert_eq!(edit.key(0, 0x13, &mut ctrl_input), 0);
        assert_eq!(edit.get_text(), "Player");

        // Draw with active + MENUDRAW_CURSOR emits text and cursor "_" at exact end x
        let mut canvas = DrawCanvas::with_char_advance(10.0);
        edit.draw(MENUDRAW_CURSOR, &mut canvas);
        assert_eq!(canvas.commands().len(), 2);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::OutText {
                text: "Player".to_owned(),
                x: 20.0,
                y: 30.0,
                sx: 200.0,
                sy: 24.0,
                color: COLOR_BLACK,
                flags: OUTTEXT_CENTER | OUTTEXT_FIT,
                font: 0,
            }
        );
        assert_eq!(
            canvas.commands()[1],
            DrawCommand::OutText {
                text: "_".to_owned(),
                x: 80.0,
                y: 30.0,
                sx: 200.0,
                sy: 24.0,
                color: COLOR_BLACK,
                flags: 0,
                font: 0,
            }
        );

        // Without MENUDRAW_CURSOR -> no cursor
        canvas.clear();
        edit.draw(0, &mut canvas);
        assert_eq!(canvas.commands().len(), 1);
    }

    #[test]
    fn test_checkbox_all_six_methods_0x5dcae0_to_0x5dcd10() {
        let db = sample_text_db();
        let design = sample_design(901, 40.0, 50.0, 180.0, 20.0, 5, COMPF_VISIBLE | COMPF_ENABLED);
        let mut cb = GmCheckBox::new(&design, (1.0, 1.0), &db);
        assert_eq!(cb.get_type(), TYPE_CHECK_BOX);
        assert!(!cb.get_bool());

        cb.set_bool(true);
        assert!(cb.get_bool());

        // Draw enabled checked: box + "X" + label (font 1)
        let mut canvas = DrawCanvas::new();
        cb.draw(0, &mut canvas);
        assert_eq!(canvas.commands().len(), 3);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::Rectangle {
                x: 42.0,
                y: 50.0,
                sx: 16.0,
                sy: 16.0,
                color: COLOR_BLACK,
            }
        );
        assert_eq!(
            canvas.commands()[1],
            DrawCommand::OutText {
                text: "X".to_owned(),
                x: 40.0,
                y: 50.0,
                sx: 20.0,
                sy: 16.0,
                color: COLOR_BLACK,
                flags: OUTTEXT_CENTER,
                font: 0,
            }
        );
        assert_eq!(
            canvas.commands()[2],
            DrawCommand::OutText {
                text: "Enable Audio".to_owned(),
                x: 60.0,
                y: 50.0,
                sx: 180.0,
                sy: 20.0,
                color: COLOR_BLACK,
                flags: 0,
                font: 1,
            }
        );

        // Key toggles on SPACE, RETURN, NUMPADENTER
        assert_eq!(cb.key(0, DIK_SPACE), 901);
        assert!(!cb.get_bool());
        assert_eq!(cb.key(0, DIK_RETURN), 901);
        assert!(cb.get_bool());
        assert_eq!(cb.key(0, DIK_NUMPADENTER), 901);
        assert!(!cb.get_bool());
        assert_eq!(cb.key(0, DIK_LEFT), 0);

        // Draw disabled unchecked: box + label in 0xff707070
        cb.base.flags &= !COMPF_ENABLED;
        canvas.clear();
        cb.draw(0, &mut canvas);
        assert_eq!(canvas.commands().len(), 2);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::Rectangle {
                x: 42.0,
                y: 50.0,
                sx: 16.0,
                sy: 16.0,
                color: COLOR_SLIDER_DISABLED,
            }
        );

        // Mouse toggles only when left released inside bounds
        assert_eq!(
            cb.mouse(MouseInput {
                x: 100,
                y: 60,
                z: 0,
                buttons: MENUMOUSE_LEFT_RELEASED,
                time: 16,
            }),
            901
        );
        assert!(cb.get_bool());
        assert_eq!(
            cb.mouse(MouseInput {
                x: 300,
                y: 60,
                z: 0,
                buttons: MENUMOUSE_LEFT_RELEASED,
                time: 16,
            }),
            0
        );
        assert!(cb.get_bool());
    }

    #[test]
    fn test_button_select_all_three_methods_0x5dce20_0x5dce50_0x5dce90() {
        let db = sample_text_db();
        let design = sample_design(1001, 0.0, 0.0, 120.0, 20.0, 10, COMPF_VISIBLE | COMPF_ENABLED);
        let mut sel = GmButtonSelect::new(&design, (1.0, 1.0), &db);
        assert_eq!(sel.get_type(), TYPE_BUTTON_SELECT);
        sel.set_range_dword(10, 12);
        assert_eq!(sel.base.text_str(), "Easy");

        // Mouse cycles 10 -> 11 -> 12 -> 10
        assert_eq!(
            sel.mouse(
                MouseInput {
                    x: 0,
                    y: 0,
                    z: 0,
                    buttons: MENUMOUSE_LEFT_RELEASED,
                    time: 16,
                },
                &db
            ),
            1001
        );
        assert_eq!(sel.base.text_id, 11);
        assert_eq!(sel.base.text_str(), "Normal");

        // Mouse without LEFT_RELEASED does nothing
        assert_eq!(
            sel.mouse(
                MouseInput {
                    x: 0,
                    y: 0,
                    z: 0,
                    buttons: MENUMOUSE_LEFT,
                    time: 16,
                },
                &db
            ),
            0
        );

        // Key cycles 11 -> 12 -> 10
        assert_eq!(sel.key(0, DIK_SPACE, &db), 1001);
        assert_eq!(sel.base.text_id, 12);
        assert_eq!(sel.base.text_str(), "Hard");

        assert_eq!(sel.key(0, DIK_RETURN, &db), 1001);
        assert_eq!(sel.base.text_id, 10);
        assert_eq!(sel.base.text_str(), "Easy");

        assert_eq!(sel.key(0, DIK_NUMPADENTER, &db), 1001);
        assert_eq!(sel.base.text_id, 11);
        assert_eq!(sel.key(0, DIK_MINUS, &db), 0);
    }

    #[test]
    fn test_button_select_bool_all_seven_methods_0x5dcfc0_to_0x5dd120() {
        let db = sample_text_db();
        let design = sample_design(
            1101,
            15.0,
            25.0,
            140.0,
            22.0,
            0,
            COMPF_VISIBLE | COMPF_ACTIVE | COMPF_TEXT_RIGHT | 3,
        );
        let mut sel = GmButtonSelectBool::new(&design, (1.0, 1.0), &db);
        assert_eq!(sel.get_type(), TYPE_BUTTON_SELECT_BOOL);
        assert!(!sel.get_bool());

        sel.set_range_dword(20, 21, &db);
        assert_eq!(sel.base.text_id, 20);
        assert_eq!(sel.base.text_str(), "Off");

        sel.set_bool(true, &db);
        assert!(sel.get_bool());
        assert_eq!(sel.base.text_id, 21);
        assert_eq!(sel.base.text_str(), "On");

        // Draw enabled vs disabled
        let mut canvas = DrawCanvas::new();
        sel.draw(COMPF_ENABLED, &mut canvas);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::OutText {
                text: "On".to_owned(),
                x: 15.0,
                y: 25.0,
                sx: 140.0,
                sy: 22.0,
                color: COLOR_BLACK,
                flags: OUTTEXT_UNDERLINE | OUTTEXT_RIGHT,
                font: 3,
            }
        );

        canvas.clear();
        sel.draw(0, &mut canvas);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::OutText {
                text: "On".to_owned(),
                x: 15.0,
                y: 25.0,
                sx: 140.0,
                sy: 22.0,
                color: COLOR_GREY,
                flags: OUTTEXT_UNDERLINE | OUTTEXT_RIGHT,
                font: 3,
            }
        );

        // Mouse toggles true -> false
        assert_eq!(
            sel.mouse(
                MouseInput {
                    x: 0,
                    y: 0,
                    z: 0,
                    buttons: MENUMOUSE_LEFT_RELEASED,
                    time: 16,
                },
                &db
            ),
            1101
        );
        assert!(!sel.get_bool());
        assert_eq!(sel.base.text_str(), "Off");

        // Key toggles false -> true -> false
        assert_eq!(sel.key(0, DIK_SPACE, &db), 1101);
        assert!(sel.get_bool());
        assert_eq!(sel.base.text_str(), "On");
        assert_eq!(sel.key(0, DIK_NUMPADENTER, &db), 1101);
        assert!(!sel.get_bool());
        assert_eq!(sel.base.text_str(), "Off");
        assert_eq!(sel.key(0, DIK_BACK, &db), 0);
    }

    #[test]
    fn test_edit_num_all_five_methods_0x5dd290_to_0x5dd4d0() {
        let db = sample_text_db();
        let design = sample_design(
            1201,
            30.0,
            40.0,
            80.0,
            24.0,
            0,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_TEXT_RED | COMPF_ACTIVE | 1,
        );
        let mut edit = GmEditNum::new(&design, (1.0, 1.0), &db);
        assert_eq!(edit.get_type(), TYPE_EDIT_NUM);
        assert_eq!(edit.buffer(), "0");

        edit.set_range_dword(5, 10);
        assert_eq!(edit.get_dword(), 5);
        assert_eq!(edit.buffer(), "5");

        edit.set_dword(99);
        assert_eq!(edit.get_dword(), 10);
        assert_eq!(edit.buffer(), "10");

        edit.set_dword(7);
        assert_eq!(edit.get_dword(), 7);
        assert_eq!(edit.buffer(), "7");

        // Draw: outline + 10px right filled block + red enabled text
        let mut canvas = DrawCanvas::new();
        edit.draw(COMPF_ENABLED, &mut canvas);
        assert_eq!(canvas.commands().len(), 3);
        assert_eq!(
            canvas.commands()[0],
            DrawCommand::Rectangle {
                x: 30.0,
                y: 40.0,
                sx: 80.0,
                sy: 24.0,
                color: COLOR_BLACK,
            }
        );
        assert_eq!(
            canvas.commands()[1],
            DrawCommand::RectangleFilled {
                x: 100.0,
                y: 40.0,
                sx: 10.0,
                sy: 24.0,
                color: COLOR_BLACK,
                texture: None,
            }
        );
        assert_eq!(
            canvas.commands()[2],
            DrawCommand::OutText {
                text: "7".to_owned(),
                x: 30.0,
                y: 40.0,
                sx: 80.0,
                sy: 24.0,
                color: COLOR_RED,
                flags: OUTTEXT_UNDERLINE,
                font: 1,
            }
        );

        // Disabled draws grey text
        canvas.clear();
        edit.draw(0, &mut canvas);
        assert_eq!(
            canvas.commands()[2],
            DrawCommand::OutText {
                text: "7".to_owned(),
                x: 30.0,
                y: 40.0,
                sx: 80.0,
                sy: 24.0,
                color: COLOR_GREY,
                flags: OUTTEXT_UNDERLINE,
                font: 1,
            }
        );

        // Key increment/decrement + clamping
        assert_eq!(edit.key(0, DIK_SPACE), 1201);
        assert_eq!(edit.buffer(), "8");
        assert_eq!(edit.key(0, DIK_EQUALS), 1201);
        assert_eq!(edit.buffer(), "9");
        assert_eq!(edit.key(0, DIK_ADD), 1201);
        assert_eq!(edit.buffer(), "10");
        assert_eq!(edit.key(0, DIK_RETURN), 1201);
        assert_eq!(edit.buffer(), "10");
        assert_eq!(edit.key(0, DIK_MINUS), 1201);
        assert_eq!(edit.buffer(), "9");
        assert_eq!(edit.key(0, DIK_SUBTRACT), 1201);
        assert_eq!(edit.buffer(), "8");
        assert_eq!(edit.key(0, DIK_LEFT), 0);
    }

    #[test]
    fn test_list_cars_set_pointer_and_get_dword_0x5df350_0x5df370() {
        let db = sample_text_db();
        let design = sample_design(1301, 0.0, 0.0, 200.0, 120.0, 0, COMPF_VISIBLE | COMPF_ENABLED);
        let mut list = GmListCars::new(&design, (1.0, 1.5), &db);
        assert_eq!(list.items_ptr(), 0);
        assert_eq!(list.get_dword(), 0);
        assert_f32_eq(list.row_height(), 30.0);

        list.set_pointer(0xdead_beef);
        assert_eq!(list.items_ptr(), 0xdead_beef);

        list.set_dword(4);
        assert_eq!(list.get_dword(), 4);
        assert_eq!(list.target(), 4);
    }
}
