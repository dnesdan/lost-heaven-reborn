#![forbid(unsafe_code)]
//! Remaining Game.exe UI/Menu/Controls Helpers Part B (`game/ui/g_m_comps.h` and
//! `game/ui/g_m_comps2.h`) - ported from mafia-re.
//!
//! Covers menu component factories (`G_Factory<T>::Make` / `MakeDup`), component
//! draw/input/text methods (`GM_RaceRoundItem::Draw`, `GM_TextEdit::SetText`,
//! `GM_EditNum::Mouse`, `GM_Nahrada::Draw`, `GM_Vidc::Draw`, `GM_ComboWindow::Draw`,
//! `GM_ListBox::Mouse`, `GM_ListCars::Mouse`), and control-rebinding menus
//! (`GM_WaitForVid::OnCreate` / `OnTick`, `GM_SetControlToVid::OnCreate`).

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Component, draw, mouse, keyboard, and layout constants
// (g_m_comps.h, g_m_comps2.h, g_menu.h, g_indicators.h, g_loadsave.h, controls.h)
// ---------------------------------------------------------------------------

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

pub const MENUDRAW_PASSED: u32 = 0xff00_0000;
pub const MENUDRAW_CURSOR: u32 = 0x1000_0000;
pub const MENUDRAW_ACTIVE_MENU: u32 = 0x4000_0000;

pub const MENUMOUSE_LEFT: u32 = 0x0001;
pub const MENUMOUSE_LEFT_PRESSED: u32 = 0x0010;
pub const MENUMOUSE_LEFT_RELEASED: u32 = 0x0100;

pub const OUTTEXT_UNDERLINE: u32 = 0x01;
pub const OUTTEXT_CENTER: u32 = 0x02;
pub const OUTTEXT_RIGHT: u32 = 0x04;
pub const OUTTEXT_INDENT: u32 = 0x08;
pub const OUTTEXT_FIT: u32 = 0x10;

pub const TRIANGLE_UP: u32 = 0;
pub const TRIANGLE_DOWN: u32 = 1;
pub const TRIANGLE_RIGHT: u32 = 2;
pub const TRIANGLE_LEFT: u32 = 3;

pub const BEVEL_RAISED: u32 = 0x0;
pub const BEVEL_OUTER_SUNK: u32 = 0x1;
pub const BEVEL_INNER_SUNK: u32 = 0x2;

pub const DIK_ESCAPE: u16 = 0x01;
pub const DIK_BACK: u16 = 0x0e;
pub const DIK_RETURN: u16 = 0x1c;
pub const DIK_SPACE: u16 = 0x39;
pub const DIK_NUMPADENTER: u16 = 0x9c;

pub const WHEEL_DELTA: i32 = 120;
pub const SCROLL_BAR_WIDTH: f32 = 20.0;
pub const LISTBOX_ROW_HEIGHT: i32 = 15;
pub const LISTCARS_ROW_HEIGHT: f32 = 20.0;

pub const MENUITEMNUM_SIZE: usize = 0x40;
pub const TEXTEDIT_SIZE: usize = 0x40;
pub const VIDC_BUFFER_SIZE: usize = 0x80;
pub const NETPLAYER_NAME_SIZE: usize = 0x50;

pub const TEXT_MAFIA: u32 = 0x64;
pub const TEXT_ROUND_LOCKED: u32 = 0x1a7;
pub const TEXT_ROUND_UNLOCKED: u32 = 0x1a8;
pub const TEXT_ROUND_COMPLETED: u32 = 0x1a9;
pub const TEXT_PLAYER_NAME: u32 = 0x2c0;
pub const TEXT_CAR_NAME: u32 = 0x2c1;
pub const TEXT_READY_MARK: u32 = 0x2c2;
pub const TEXT_AI_MARK: u32 = 0x2c3;

pub const WAITFORVID_CONTROL: u32 = 0x0c;
pub const SETCONTROLTOVID_CONTROL: u32 = 0x0c;
pub const SETCONTROLTOVID_YES: u32 = 0x64;
pub const SETCONTROLTOVID_NO: u32 = 0x65;

// Control binding device and axis constants (input/controls.h)
pub const CONTROL_NONE: u16 = 0;
pub const CONTROL_KEY: u16 = 1;
pub const CONTROL_MOUSE: u16 = 2;
pub const CONTROL_JOY: u16 = 3;

pub const CONTROL_AXIS_FULL: i32 = 0;
pub const CONTROL_AXIS_POSITIVE: i32 = 1;
pub const CONTROL_AXIS_NEGATIVE: i32 = 2;
pub const CONTROL_AXIS_PEDAL: i32 = 3;

pub const LASTINPUT_NO_MOUSE_AXES: u32 = 0x01;
pub const LASTINPUT_NO_JOY_AXES: u32 = 0x02;
pub const LASTINPUT_NO_MOUSE_BUTTONS: u32 = 0x04;
pub const LASTINPUT_NO_JOY_BUTTONS: u32 = 0x08;
pub const LASTINPUT_NO_POVS: u32 = 0x10;
pub const LASTINPUT_NO_KEYS: u32 = 0x20;
pub const LASTINPUT_NO_RAW_AXES: u32 = 0x80;

// Control indices (ui/g_loadsave.h)
pub const NUM_CONTROLS: usize = 60;
pub const CTRL_SECONDARY: i32 = 1;
pub const CTRL_FORWARD: i32 = 0x00;
pub const CTRL_BACKWARD: i32 = 0x02;
pub const CTRL_LEFT: i32 = 0x04;
pub const CTRL_RIGHT: i32 = 0x06;
pub const CTRL_AIM: i32 = 0x12;
pub const CTRL_INVENTORY: i32 = 0x18;
pub const CTRL_HIDE_WEAPON: i32 = 0x19;
pub const CTRL_DROP_WEAPON: i32 = 0x1a;
pub const CTRL_RELOAD: i32 = 0x1c;
pub const CTRL_OBJECTIVES: i32 = 0x1e;
pub const CTRL_MAP: i32 = 0x1f;
pub const CTRL_ACCELERATE: i32 = 0x21;
pub const NUM_PLAYER_CONTROLS: usize = CTRL_ACCELERATE as usize;
pub const CTRL_STEER_LEFT: i32 = 0x25;
pub const CTRL_STEER_RIGHT: i32 = 0x27;
pub const CTRL_CLUTCH: i32 = 0x37;

// Component FourCC types
pub const TYPE_NAHRADA: u32 = u32::from_be_bytes(*b"xxxx");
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
pub const TYPE_VIDC: u32 = u32::from_be_bytes(*b"vidc");
pub const TYPE_COMBO_BOX: u32 = u32::from_be_bytes(*b"comb");
pub const TYPE_COMBO_WINDOW: u32 = u32::from_be_bytes(*b"cmbw");
pub const TYPE_LIST_BOX: u32 = u32::from_be_bytes(*b"list");
pub const TYPE_LIST_CARS: u32 = u32::from_be_bytes(*b"lstc");

// Defensive resource caps
pub const DESIGN_STRUCT_SIZE: usize = 0x20;
pub const MAX_DESIGN_ITEMS: usize = 4096;
pub const MAX_CHILDREN: usize = 4096;
pub const MAX_DRAW_COMMANDS: usize = 4096;
pub const MAX_FORMAT_LEN: usize = 1024;
pub const MAX_LIST_ITEMS: usize = 4096;
pub const MAX_DEPTH: usize = 64;

/// Authentic `controlTextIDs[60]` table from `g_loadsave.cpp` (0x6394f0).
pub const CONTROL_TEXT_IDS: [u32; NUM_CONTROLS] = [
    0x12d, 0x12d, 0x12e, 0x12e, 0x12f, 0x12f, 0x130, 0x130, 0x131, 0x131, 0x133, 0x133, 0x134,
    0x134, 0x135, 0x135, 0x137, 0x137, 0x138, 0x138, 0x13d, 0x13d, 0x13d, 0x13d, 0x13f, 0x140,
    0x141, 0x142, 0x143, 0x144, 0x145, 0x157, 0x000, 0x14a, 0x14a, 0x14b, 0x14b, 0x14c, 0x14c,
    0x14d, 0x14d, 0x14e, 0x14e, 0x14f, 0x14f, 0x151, 0x151, 0x152, 0x152, 0x153, 0x153, 0x154,
    0x154, 0x155, 0x155, 0x156, 0x156, 0x150, 0x136, 0x158,
];

// ---------------------------------------------------------------------------
// Defensive numeric, string, and formatting helpers
// ---------------------------------------------------------------------------

#[inline]
fn finite_or_zero(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[inline]
fn finite_to_i32(v: f32) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let clamped = v.clamp(i32::MIN as f32, (i32::MAX - 128) as f32);
    clamped as i32
}

/// Truncates `s` to at most `max_bytes` bytes without splitting a UTF-8 code point.
pub fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

fn push_truncated(out: &mut String, s: &str, max_bytes: usize) {
    let remaining = max_bytes.saturating_sub(out.len());
    if remaining == 0 {
        return;
    }
    if s.len() <= remaining {
        out.push_str(s);
    } else {
        let mut end = remaining;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        out.push_str(&s[..end]);
    }
}

fn pad_number(sign: &str, digits: &str, width: usize, left_align: bool, zero_pad: bool) -> String {
    let width = width.min(MAX_FORMAT_LEN);
    let content_len = sign.len().saturating_add(digits.len());
    if content_len >= width {
        let mut s = String::with_capacity(content_len);
        s.push_str(sign);
        s.push_str(digits);
        return s;
    }
    let pad = width.saturating_sub(content_len);
    let mut s = String::with_capacity(width);
    if left_align {
        s.push_str(sign);
        s.push_str(digits);
        for _ in 0..pad {
            s.push(' ');
        }
    } else if zero_pad {
        s.push_str(sign);
        for _ in 0..pad {
            s.push('0');
        }
        s.push_str(digits);
    } else {
        for _ in 0..pad {
            s.push(' ');
        }
        s.push_str(sign);
        s.push_str(digits);
    }
    s
}

/// Safe bounded C `_snprintf`-style formatter for integer arguments (`%d`, `%i`, `%u`, `%x`, `%X`,
/// optional flags/width, and `%%`). Caps output to `(max_buffer_size - 1).min(MAX_FORMAT_LEN)`
/// bytes.
pub fn format_c_uints(fmt: &str, args: &[u32], max_buffer_size: usize) -> String {
    let max_out = max_buffer_size.saturating_sub(1).min(MAX_FORMAT_LEN);
    if max_out == 0 {
        return String::new();
    }
    let bounded_fmt = if fmt.len() > MAX_FORMAT_LEN {
        let mut end = MAX_FORMAT_LEN;
        while end > 0 && !fmt.is_char_boundary(end) {
            end -= 1;
        }
        &fmt[..end]
    } else {
        fmt
    };

    let bytes = bounded_fmt.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    let mut arg_idx = 0usize;

    while i < bytes.len() && out.len() < max_out {
        if bytes[i] != b'%' {
            let start = i;
            i = i.saturating_add(1);
            while i < bytes.len() && bytes[i] != b'%' {
                i = i.saturating_add(1);
            }
            if let Ok(chunk) = std::str::from_utf8(&bytes[start..i]) {
                push_truncated(&mut out, chunk, max_out);
            }
            continue;
        }

        i = i.saturating_add(1);
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'%' {
            push_truncated(&mut out, "%", max_out);
            i = i.saturating_add(1);
            continue;
        }

        let mut left_align = false;
        let mut zero_pad = false;
        let mut plus_sign = false;
        let mut space_sign = false;
        while i < bytes.len() {
            match bytes[i] {
                b'-' => left_align = true,
                b'0' => zero_pad = true,
                b'+' => plus_sign = true,
                b' ' => space_sign = true,
                _ => break,
            }
            i = i.saturating_add(1);
        }

        let remaining = max_out.saturating_sub(out.len());
        let mut width: usize = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            let digit = (bytes[i] - b'0') as usize;
            width = width
                .saturating_mul(10)
                .saturating_add(digit)
                .min(remaining);
            i = i.saturating_add(1);
        }

        if i < bytes.len() && bytes[i] == b'.' {
            i = i.saturating_add(1);
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i = i.saturating_add(1);
            }
        }
        while i < bytes.len() && matches!(bytes[i], b'l' | b'h') {
            i = i.saturating_add(1);
        }

        if i >= bytes.len() {
            break;
        }
        let spec_pos = i;
        let spec = bytes[spec_pos];
        if !spec.is_ascii() {
            if let Some(ch) = bounded_fmt[spec_pos..].chars().next() {
                i = spec_pos.saturating_add(ch.len_utf8());
                let mut literal = String::with_capacity(1 + ch.len_utf8());
                literal.push('%');
                literal.push(ch);
                push_truncated(&mut out, &literal, max_out);
            } else {
                break;
            }
            continue;
        }
        i = spec_pos.saturating_add(1);

        let val = args.get(arg_idx).copied().unwrap_or(0);
        let formatted = match spec {
            b'd' | b'i' => {
                arg_idx = arg_idx.saturating_add(1);
                let signed = val as i32;
                let (sign, digits) = if signed < 0 {
                    ("-", (signed as i64).unsigned_abs().to_string())
                } else if plus_sign {
                    ("+", signed.to_string())
                } else if space_sign {
                    (" ", signed.to_string())
                } else {
                    ("", signed.to_string())
                };
                pad_number(sign, &digits, width, left_align, zero_pad)
            }
            b'u' => {
                arg_idx = arg_idx.saturating_add(1);
                let digits = val.to_string();
                pad_number("", &digits, width, left_align, zero_pad)
            }
            b'x' => {
                arg_idx = arg_idx.saturating_add(1);
                let digits = format!("{val:x}");
                pad_number("", &digits, width, left_align, zero_pad)
            }
            b'X' => {
                arg_idx = arg_idx.saturating_add(1);
                let digits = format!("{val:X}");
                pad_number("", &digits, width, left_align, zero_pad)
            }
            other => {
                let mut literal = String::with_capacity(2);
                literal.push('%');
                literal.push(other as char);
                literal
            }
        };
        push_truncated(&mut out, &formatted, max_out);
    }

    out
}

// ---------------------------------------------------------------------------
// Error type, design struct, screen scale, text database, and draw log
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuMiscError {
    TruncatedDesignRecord,
    UnalignedDesignTable,
    NonFiniteDesignCoordinate,
    TooManyDesignItems { count: usize, max: usize },
    AllocationFailed,
}

/// Screen scale relative to 800x600 (`GM_Menu::menuScreenScale`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuScreenScale {
    pub x: f32,
    pub y: f32,
}

impl Default for MenuScreenScale {
    fn default() -> Self {
        Self { x: 1.0, y: 1.0 }
    }
}

impl MenuScreenScale {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
        }
    }
}

/// On-disk menu component definition record (`GM_DesignStruct`, 0x20 bytes).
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

impl GmDesignStruct {
    pub fn from_le_bytes(bytes: &[u8]) -> Result<Self, MenuMiscError> {
        if bytes.len() < DESIGN_STRUCT_SIZE {
            return Err(MenuMiscError::TruncatedDesignRecord);
        }
        let id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let comp_type = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let x = f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let y = f32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let sx = f32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let sy = f32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        let text_id = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        let flags = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);

        if !x.is_finite() || !y.is_finite() || !sx.is_finite() || !sy.is_finite() {
            return Err(MenuMiscError::NonFiniteDesignCoordinate);
        }
        Ok(Self {
            id,
            comp_type,
            x,
            y,
            sx,
            sy,
            text_id,
            flags,
        })
    }

    pub fn parse_table(bytes: &[u8]) -> Result<Vec<Self>, MenuMiscError> {
        if !bytes.len().is_multiple_of(DESIGN_STRUCT_SIZE) {
            return Err(MenuMiscError::UnalignedDesignTable);
        }
        let count = bytes.len() / DESIGN_STRUCT_SIZE;
        if count > MAX_DESIGN_ITEMS {
            return Err(MenuMiscError::TooManyDesignItems {
                count,
                max: MAX_DESIGN_ITEMS,
            });
        }
        let mut staged = Vec::new();
        staged
            .try_reserve_exact(count)
            .map_err(|_| MenuMiscError::AllocationFailed)?;
        for idx in 0..count {
            let offset = idx
                .checked_mul(DESIGN_STRUCT_SIZE)
                .ok_or(MenuMiscError::TruncatedDesignRecord)?;
            let end = offset
                .checked_add(DESIGN_STRUCT_SIZE)
                .ok_or(MenuMiscError::TruncatedDesignRecord)?;
            if end > bytes.len() {
                return Err(MenuMiscError::TruncatedDesignRecord);
            }
            staged.push(Self::from_le_bytes(&bytes[offset..end])?);
        }
        Ok(staged)
    }
}

/// Text database lookup table (`textDatabase`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextDatabase {
    entries: BTreeMap<u32, String>,
}

impl TextDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a database seeded with the standard menu strings from `tables\textdb_en.def`.
    pub fn with_standard_menu_texts() -> Self {
        let mut db = Self::new();
        db.insert(TEXT_MAFIA, "Mafia");
        db.insert(TEXT_ROUND_LOCKED, "Locked");
        db.insert(TEXT_ROUND_UNLOCKED, "Unlocked");
        db.insert(TEXT_ROUND_COMPLETED, "Completed");
        db.insert(TEXT_PLAYER_NAME, "Player Name");
        db.insert(TEXT_CAR_NAME, "Car Name");
        db.insert(TEXT_READY_MARK, "R");
        db.insert(TEXT_AI_MARK, "AI");
        db
    }

    pub fn insert(&mut self, id: u32, text: impl Into<String>) {
        self.entries.insert(id, text.into());
    }

    pub fn get_text(&self, id: u32) -> String {
        self.entries.get(&id).cloned().unwrap_or_default()
    }

    pub fn get_text_or_none(&self, id: u32) -> Option<String> {
        self.entries.get(&id).cloned()
    }
}

/// Shared menu texture identifiers (`GM_Menu::texture*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTexture {
    MenuTop,
    MenuBottom,
    Progress,
    Sponka,
}

/// Recorded 2D menu draw primitive (`g_menu.cpp` / `g_indicators.cpp`).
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
        texture: Option<MenuTexture>,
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
    SetViewport {
        x: i32,
        y: i32,
        sx: i32,
        sy: i32,
    },
    RectangleBb {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        style: u32,
    },
}

/// Bounded command log capturing `Draw` calls for rendering and deterministic verification.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuDrawLog {
    commands: Vec<DrawCommand>,
    dropped: usize,
}

impl MenuDrawLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    pub fn dropped(&self) -> usize {
        self.dropped
    }

    fn push(&mut self, cmd: DrawCommand) {
        if self.commands.len() < MAX_DRAW_COMMANDS {
            self.commands.push(cmd);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    pub fn rectangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, color: u32) {
        self.push(DrawCommand::Rectangle {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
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
        texture: Option<MenuTexture>,
    ) {
        self.push(DrawCommand::RectangleFilled {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
            color,
            texture,
        });
    }

    pub fn triangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, direction: u32, color: u32) {
        self.push(DrawCommand::Triangle {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
            direction,
            color,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn out_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        flags: u32,
        font: u32,
    ) {
        self.push(DrawCommand::OutText {
            text: text.to_owned(),
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
            color,
            flags,
            font,
        });
    }

    pub fn set_viewport(&mut self, x: i32, y: i32, sx: i32, sy: i32) {
        self.push(DrawCommand::SetViewport { x, y, sx, sy });
    }
}

// ---------------------------------------------------------------------------
// Base GM_Component state (g_m_comps.h / g_menu.cpp)
// ---------------------------------------------------------------------------

/// Base state shared by all `GM_Component` subclasses (`0x5e9be0` / `0x5e9cb0`).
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
    pub parent_id: Option<u32>,
    pub children: Vec<u32>,
}

impl GmComponentBase {
    /// Mirrors `GM_Component::GM_Component(GM_DesignStruct *design, GM_Component *parent)`.
    pub fn from_design(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> Self {
        let sx_scale = finite_or_zero(scale.x);
        let sy_scale = finite_or_zero(scale.y);
        let x = finite_or_zero(finite_or_zero(design.x) * sx_scale);
        let y = finite_or_zero(finite_or_zero(design.y) * sy_scale);
        let sx = finite_or_zero(finite_or_zero(design.sx) * sx_scale);
        let sy = finite_or_zero(finite_or_zero(design.sy) * sy_scale);
        let text = if design.text_id != 0 {
            Some(text_db.get_text(design.text_id))
        } else {
            None
        };
        let parent_id = if let Some(p) = parent {
            p.insert_component(design.id);
            Some(p.id)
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
            parent_id,
            children: Vec::new(),
        }
    }

    /// Mirrors `GM_Component::GM_Component(GM_Component *component)` (copy constructor).
    /// Assigns `id = component.id + 1`, clears `COMPF_ACTIVE`, copies layout/text, and
    /// inserts into `parent` right after `component.id`.
    pub fn from_duplicate(source: &GmComponentBase, parent: Option<&mut GmComponentBase>) -> Self {
        let new_id = source.id.wrapping_add(1);
        let parent_id = if let Some(p) = parent {
            p.insert_component_after(new_id, source.id);
            Some(p.id)
        } else {
            source.parent_id
        };

        Self {
            id: new_id,
            flags: source.flags & !COMPF_ACTIVE,
            text_id: source.text_id,
            text: source.text.clone(),
            x: finite_or_zero(source.x),
            y: finite_or_zero(source.y),
            sx: finite_or_zero(source.sx),
            sy: finite_or_zero(source.sy),
            rel_x: finite_or_zero(source.rel_x),
            rel_y: finite_or_zero(source.rel_y),
            parent_id,
            children: Vec::new(),
        }
    }

    /// Mirrors `GM_Component::InsertComponent`.
    pub fn insert_component(&mut self, child_id: u32) {
        if self.children.len() < MAX_CHILDREN {
            self.children.push(child_id);
        }
    }

    /// Mirrors `GM_Component::InsertComponentAfter`.
    pub fn insert_component_after(&mut self, child_id: u32, after_id: u32) {
        if self.children.len() >= MAX_CHILDREN {
            return;
        }
        if let Some(pos) = self.children.iter().position(|&id| id == after_id) {
            let insert_at = pos.saturating_add(1).min(self.children.len());
            self.children.insert(insert_at, child_id);
        } else {
            self.children.push(child_id);
        }
    }

    /// Mirrors `GM_Component::SetTextID`.
    pub fn set_text_id(&mut self, id: u32, text_db: &TextDatabase) {
        self.text_id = id;
        if id != 0 {
            self.text = Some(text_db.get_text(id));
        } else {
            self.text = None;
        }
    }

    pub fn text_or_empty(&self) -> &str {
        self.text.as_deref().unwrap_or("")
    }
}

// ---------------------------------------------------------------------------
// 1. GM_MenuItemNum (`iten`) - G_Factory<GM_MenuItemNum>::MakeDup (0x1db3e0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItemNum {
    pub base: GmComponentBase,
    pub min_value: u32,
    pub max_value: u32,
    pub value: u32,
    pub buffer: String,
}

impl GmMenuItemNum {
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM_NUM
    }

    pub fn from_design(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> Self {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        let buffer = match base.text.as_deref() {
            Some(fmt) => format_c_uints(fmt, &[0], MENUITEMNUM_SIZE),
            None => String::new(),
        };
        Self {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer,
        }
    }

    pub fn set_dword(&mut self, value: u32) {
        let clamped = value.max(self.min_value).min(self.max_value);
        self.value = clamped;
        self.buffer = match self.base.text.as_deref() {
            Some(fmt) => format_c_uints(fmt, &[self.value], MENUITEMNUM_SIZE),
            None => String::new(),
        };
    }
}

/// Factory for `GM_MenuItemNum` (`g_m_comps.h:913-919`).
pub struct GmMenuItemNumFactory;

impl GmMenuItemNumFactory {
    /// Port of `G_Factory<GM_MenuItemNum>::MakeDup` (Game.exe RVA `0x1db3e0`).
    ///
    /// Duplicates the base component (`id + 1`, clears `COMPF_ACTIVE`, inserts after
    /// source in parent), resets `min_value = 0`, `max_value = 99`, `value = 0`, and
    /// formats `buffer` using `base.text` as the `_snprintf` format string.
    pub fn make_dup(source: &GmMenuItemNum, parent: Option<&mut GmComponentBase>) -> GmMenuItemNum {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        let buffer = match base.text.as_deref() {
            Some(fmt) => format_c_uints(fmt, &[0], MENUITEMNUM_SIZE),
            None => String::new(),
        };
        GmMenuItemNum {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer,
        }
    }
}

// ---------------------------------------------------------------------------
// 2-4. GM_RaceRoundItem (`rari`) - Make (0x1db480), Draw (0x1db560), MakeDup (0x1db6b0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmRaceRoundItem {
    pub base: GmComponentBase,
    pub state_text: String,
    pub locked_text: String,
}

impl GmRaceRoundItem {
    pub fn get_type(&self) -> u32 {
        TYPE_RACE_ROUND_ITEM
    }

    /// Mirrors `GM_RaceRoundItem::SetBool` (`g_m_comps.h:1064-1070`).
    pub fn set_bool(&mut self, completed: bool, text_db: &TextDatabase) {
        if completed {
            self.state_text = text_db.get_text(TEXT_ROUND_COMPLETED);
        } else {
            self.state_text = text_db.get_text(TEXT_ROUND_UNLOCKED);
        }
    }

    /// Port of `GM_RaceRoundItem::Draw` (Game.exe RVA `0x1db560`, `g_m_comps.h:1071-1100`).
    pub fn draw(&self, draw_flags: u32, log: &mut MenuDrawLog) {
        let mut text_flags = 0u32;
        if self.base.flags & COMPF_ACTIVE != 0 {
            text_flags |= OUTTEXT_UNDERLINE;
        }
        let font = self.base.flags & COMPF_FONT;
        let label = self.base.text_or_empty();
        if draw_flags & COMPF_ENABLED != 0 {
            let color = if self.base.flags & COMPF_ALTERNATE_COLOR != 0 {
                0xffff_0000
            } else {
                0xff00_0000
            };
            log.out_text(
                label,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                color,
                text_flags,
                font,
            );
            text_flags |= OUTTEXT_RIGHT;
            log.out_text(
                &self.state_text,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                color,
                text_flags,
                font,
            );
        } else {
            log.out_text(
                label,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                0xff7f_7f7f,
                text_flags,
                font,
            );
            text_flags |= OUTTEXT_RIGHT;
            log.out_text(
                &self.locked_text,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                0xff7f_7f7f,
                text_flags,
                font,
            );
        }
    }
}

/// Factory for `GM_RaceRoundItem` (`g_m_comps.h:1050-1060`).
pub struct GmRaceRoundItemFactory;

impl GmRaceRoundItemFactory {
    /// Port of `G_Factory<GM_RaceRoundItem>::Make` (Game.exe RVA `0x1db480`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmRaceRoundItem {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmRaceRoundItem {
            base,
            state_text: text_db.get_text(TEXT_ROUND_UNLOCKED),
            locked_text: text_db.get_text(TEXT_ROUND_LOCKED),
        }
    }

    /// Port of `G_Factory<GM_RaceRoundItem>::MakeDup` (Game.exe RVA `0x1db6b0`).
    /// Always resets `state_text` to `TEXT_ROUND_UNLOCKED` and `locked_text` to `TEXT_ROUND_LOCKED`.
    pub fn make_dup(
        source: &GmRaceRoundItem,
        parent: Option<&mut GmComponentBase>,
        text_db: &TextDatabase,
    ) -> GmRaceRoundItem {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmRaceRoundItem {
            base,
            state_text: text_db.get_text(TEXT_ROUND_UNLOCKED),
            locked_text: text_db.get_text(TEXT_ROUND_LOCKED),
        }
    }
}

// ---------------------------------------------------------------------------
// 5-6. GM_Button (`butt`) - Make (0x1db730), MakeDup (0x1db890)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmButton {
    pub base: GmComponentBase,
}

impl GmButton {
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON
    }
}

/// Factory for `GM_Button` (`g_m_comps.h:1131-1135`).
pub struct GmButtonFactory;

impl GmButtonFactory {
    /// Port of `G_Factory<GM_Button>::Make` (Game.exe RVA `0x1db730`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmButton {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmButton { base }
    }

    /// Port of `G_Factory<GM_Button>::MakeDup` (Game.exe RVA `0x1db890`).
    pub fn make_dup(source: &GmButton, parent: Option<&mut GmComponentBase>) -> GmButton {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmButton { base }
    }
}

// ---------------------------------------------------------------------------
// 7-8. GM_ButtonClean (`butc`) - Make (0x1db8f0), MakeDup (0x1db970)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmButtonClean {
    pub base: GmComponentBase,
}

impl GmButtonClean {
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON_CLEAN
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }
}

/// Factory for `GM_ButtonClean` (`g_m_comps.h:1215-1219`).
pub struct GmButtonCleanFactory;

impl GmButtonCleanFactory {
    /// Port of `G_Factory<GM_ButtonClean>::Make` (Game.exe RVA `0x1db8f0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmButtonClean {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmButtonClean { base }
    }

    /// Port of `G_Factory<GM_ButtonClean>::MakeDup` (Game.exe RVA `0x1db970`).
    pub fn make_dup(source: &GmButtonClean, parent: Option<&mut GmComponentBase>) -> GmButtonClean {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmButtonClean { base }
    }
}

// ---------------------------------------------------------------------------
// 9-10. GM_Slider (`slid`) - Make (0x1db9d0), MakeDup (0x1dbe20)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmSlider {
    pub base: GmComponentBase,
    pub value: f32,
}

impl GmSlider {
    pub fn get_type(&self) -> u32 {
        TYPE_SLIDER
    }

    pub fn set_float(&mut self, value: f32) {
        self.value = finite_or_zero(value);
    }

    pub fn get_float(&self) -> f32 {
        self.value
    }
}

/// Factory for `GM_Slider` (`g_m_comps.h:1245-1253`).
pub struct GmSliderFactory;

impl GmSliderFactory {
    /// Port of `G_Factory<GM_Slider>::Make` (Game.exe RVA `0x1db9d0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmSlider {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmSlider { base, value: 0.5 }
    }

    /// Port of `G_Factory<GM_Slider>::MakeDup` (Game.exe RVA `0x1dbe20`).
    pub fn make_dup(source: &GmSlider, parent: Option<&mut GmComponentBase>) -> GmSlider {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmSlider {
            base,
            value: finite_or_zero(source.value),
        }
    }
}

// ---------------------------------------------------------------------------
// 11-12. GM_SliderInteger (`sldi`) - Make (0x1dbe80), MakeDup (0x1dc300)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmSliderInteger {
    pub base: GmComponentBase,
    pub min_value: i32,
    pub max_value: i32,
    pub value: i32,
}

impl GmSliderInteger {
    pub fn get_type(&self) -> u32 {
        TYPE_SLIDER_INTEGER
    }

    pub fn set_range_dword(&mut self, min: i32, max: i32) {
        self.min_value = min;
        self.max_value = max;
    }

    pub fn set_dword(&mut self, value: i32) {
        self.value = value;
    }
}

/// Factory for `GM_SliderInteger` (`g_m_comps.h:1364-1376`).
pub struct GmSliderIntegerFactory;

impl GmSliderIntegerFactory {
    /// Port of `G_Factory<GM_SliderInteger>::Make` (Game.exe RVA `0x1dbe80`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmSliderInteger {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmSliderInteger {
            base,
            min_value: 0,
            max_value: 10,
            value: 0,
        }
    }

    /// Port of `G_Factory<GM_SliderInteger>::MakeDup` (Game.exe RVA `0x1dc300`).
    ///
    /// Faithfully reproduces the original copy constructor (`g_m_comps.h:1371-1376`) where
    /// all three assignments target `value` (`value = src->value; value = src->min_value;
    /// value = src->max_value;`), leaving `value` equal to `source.max_value` while
    /// initializing `min_value` and `max_value` safely to 0 in Rust instead of uninit memory.
    pub fn make_dup(
        source: &GmSliderInteger,
        parent: Option<&mut GmComponentBase>,
    ) -> GmSliderInteger {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        let value = source.max_value;
        GmSliderInteger {
            base,
            min_value: 0,
            max_value: 0,
            value,
        }
    }
}

// ---------------------------------------------------------------------------
// 13-14. GM_NetPlayer (`netp`) - Make (0x1dc370), MakeDup (0x1dc740)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmNetPlayer {
    pub base: GmComponentBase,
    pub name: String,
    pub car_name: String,
    pub player_handle: Option<u64>,
    pub name_text: String,
    pub car_text: String,
    pub ready_text: String,
    pub ai_text: String,
}

impl GmNetPlayer {
    pub fn get_type(&self) -> u32 {
        TYPE_NET_PLAYER
    }

    pub fn set_pointer(&mut self, handle: Option<u64>) {
        self.player_handle = handle;
    }

    pub fn get_pointer(&self) -> Option<u64> {
        self.player_handle
    }
}

/// Factory for `GM_NetPlayer` (`g_m_comps.h:1511-1521`).
pub struct GmNetPlayerFactory;

impl GmNetPlayerFactory {
    /// Port of `G_Factory<GM_NetPlayer>::Make` (Game.exe RVA `0x1dc370`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmNetPlayer {
        let base = GmComponentBase::from_design(design, parent, scale, text_db);
        GmNetPlayer {
            base,
            name: String::new(),
            car_name: String::new(),
            player_handle: None,
            name_text: text_db.get_text(TEXT_PLAYER_NAME),
            car_text: text_db.get_text(TEXT_CAR_NAME),
            ready_text: text_db.get_text(TEXT_READY_MARK),
            ai_text: text_db.get_text(TEXT_AI_MARK),
        }
    }

    /// Port of `G_Factory<GM_NetPlayer>::MakeDup` (Game.exe RVA `0x1dc740`).
    /// Original C++ copies only the `GM_Component` base and takes none of `GM_NetPlayer`'s
    /// own members; Rust initializes them cleanly to empty/None defaults.
    pub fn make_dup(source: &GmNetPlayer, parent: Option<&mut GmComponentBase>) -> GmNetPlayer {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmNetPlayer {
            base,
            name: String::new(),
            car_name: String::new(),
            player_handle: None,
            name_text: String::new(),
            car_text: String::new(),
            ready_text: String::new(),
            ai_text: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// 15-17. GM_TextEdit (`edit`) - Make (0x1dc7a0), SetText (0x1dc860), MakeDup (0x1dc9d0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmTextEdit {
    pub base: GmComponentBase,
    pub buffer: String,
    pub max_length: u32,
}

impl GmTextEdit {
    pub fn get_type(&self) -> u32 {
        TYPE_TEXT_EDIT
    }

    /// Port of `GM_TextEdit::SetText` (Game.exe RVA `0x1dc860`, `g_m_comps.h:1647-1653`).
    ///
    /// Clears `buffer`, copies `text` if present, and truncates to `max_length` bytes
    /// (capped to `TEXTEDIT_SIZE - 1` and UTF-8 char boundaries).
    pub fn set_text(&mut self, text: Option<&str>) {
        self.buffer.clear();
        let cap = (self.max_length as usize).min(TEXTEDIT_SIZE.saturating_sub(1));
        if let Some(src) = text {
            self.buffer = truncate_utf8_bytes(src, cap);
        }
    }

    pub fn get_text(&self) -> &str {
        &self.buffer
    }

    /// Mirrors `GM_TextEdit::SetDword` (`g_m_comps.h:1656-1662`).
    pub fn set_dword(&mut self, value: u32) {
        let limit = (TEXTEDIT_SIZE.saturating_sub(1)) as u32;
        self.max_length = value.min(limit);
        if self.buffer.len() > self.max_length as usize {
            self.buffer = truncate_utf8_bytes(&self.buffer, self.max_length as usize);
        }
    }
}

/// Factory for `GM_TextEdit` (`g_m_comps.h:1596-1610`).
pub struct GmTextEditFactory;

impl GmTextEditFactory {
    /// Port of `G_Factory<GM_TextEdit>::Make` (Game.exe RVA `0x1dc7a0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmTextEdit {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        let max_len = TEXTEDIT_SIZE.saturating_sub(1);
        let buffer = match base.text.as_deref() {
            Some(s) => truncate_utf8_bytes(s, max_len),
            None => String::new(),
        };
        GmTextEdit {
            base,
            buffer,
            max_length: max_len as u32,
        }
    }

    /// Port of `G_Factory<GM_TextEdit>::MakeDup` (Game.exe RVA `0x1dc9d0`).
    /// Copies initial buffer contents from `base.text` (not `source.buffer`) and
    /// resets `max_length` to `TEXTEDIT_SIZE - 1`.
    pub fn make_dup(source: &GmTextEdit, parent: Option<&mut GmComponentBase>) -> GmTextEdit {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        let max_len = TEXTEDIT_SIZE.saturating_sub(1);
        let buffer = match base.text.as_deref() {
            Some(s) => truncate_utf8_bytes(s, max_len),
            None => String::new(),
        };
        GmTextEdit {
            base,
            buffer,
            max_length: max_len as u32,
        }
    }
}

// ---------------------------------------------------------------------------
// 18-19. GM_CheckBox (`chck`) - Make (0x1dca60), MakeDup (0x1dcd50)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmCheckBox {
    pub base: GmComponentBase,
    pub checked: bool,
}

impl GmCheckBox {
    pub fn get_type(&self) -> u32 {
        TYPE_CHECK_BOX
    }

    pub fn set_bool(&mut self, value: bool) {
        self.checked = value;
    }

    pub fn get_bool(&self) -> bool {
        self.checked
    }
}

/// Factory for `GM_CheckBox` (`g_m_comps.h:1677-1685`).
pub struct GmCheckBoxFactory;

impl GmCheckBoxFactory {
    /// Port of `G_Factory<GM_CheckBox>::Make` (Game.exe RVA `0x1dca60`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmCheckBox {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmCheckBox {
            base,
            checked: false,
        }
    }

    /// Port of `G_Factory<GM_CheckBox>::MakeDup` (Game.exe RVA `0x1dcd50`).
    pub fn make_dup(source: &GmCheckBox, parent: Option<&mut GmComponentBase>) -> GmCheckBox {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmCheckBox {
            base,
            checked: source.checked,
        }
    }
}

// ---------------------------------------------------------------------------
// 20-21. GM_ButtonSelect (`bsel`) - Make (0x1dcdb0), MakeDup (0x1dcee0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmButtonSelect {
    pub base: GmComponentBase,
    pub first_text: u32,
    pub last_text: u32,
}

impl GmButtonSelect {
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON_SELECT
    }

    pub fn set_range_dword(&mut self, min: u32, max: u32) {
        self.first_text = min;
        self.last_text = max;
    }
}

/// Factory for `GM_ButtonSelect` (`g_m_comps.h:1753-1757`).
pub struct GmButtonSelectFactory;

impl GmButtonSelectFactory {
    /// Port of `G_Factory<GM_ButtonSelect>::Make` (Game.exe RVA `0x1dcdb0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmButtonSelect {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmButtonSelect {
            base,
            first_text: 0,
            last_text: 0,
        }
    }

    /// Port of `G_Factory<GM_ButtonSelect>::MakeDup` (Game.exe RVA `0x1dcee0`).
    pub fn make_dup(
        source: &GmButtonSelect,
        parent: Option<&mut GmComponentBase>,
    ) -> GmButtonSelect {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmButtonSelect {
            base,
            first_text: 0,
            last_text: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// 22-23. GM_ButtonSelectBool (`bslb`) - Make (0x1dcf40), MakeDup (0x1dd180)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmButtonSelectBool {
    pub base: GmComponentBase,
    pub false_text: u32,
    pub true_text: u32,
    pub value: bool,
}

impl GmButtonSelectBool {
    pub fn get_type(&self) -> u32 {
        TYPE_BUTTON_SELECT_BOOL
    }

    pub fn set_range_dword(&mut self, min: u32, max: u32, text_db: &TextDatabase) {
        self.false_text = min;
        self.true_text = max;
        let id = if self.value {
            self.true_text
        } else {
            self.false_text
        };
        self.base.set_text_id(id, text_db);
    }

    pub fn set_bool(&mut self, value: bool, text_db: &TextDatabase) {
        self.value = value;
        let id = if self.value {
            self.true_text
        } else {
            self.false_text
        };
        self.base.set_text_id(id, text_db);
    }
}

/// Factory for `GM_ButtonSelectBool` (`g_m_comps.h:1814-1819`).
pub struct GmButtonSelectBoolFactory;

impl GmButtonSelectBoolFactory {
    /// Port of `G_Factory<GM_ButtonSelectBool>::Make` (Game.exe RVA `0x1dcf40`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmButtonSelectBool {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmButtonSelectBool {
            base,
            false_text: 0,
            true_text: 0,
            value: false,
        }
    }

    /// Port of `G_Factory<GM_ButtonSelectBool>::MakeDup` (Game.exe RVA `0x1dd180`).
    pub fn make_dup(
        source: &GmButtonSelectBool,
        parent: Option<&mut GmComponentBase>,
    ) -> GmButtonSelectBool {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmButtonSelectBool {
            base,
            false_text: 0,
            true_text: 0,
            value: false,
        }
    }
}

// ---------------------------------------------------------------------------
// 24-26. GM_EditNum (`edin`) - Make (0x1dd1e0), Mouse (0x1dd420), MakeDup (0x1dd590)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmEditNum {
    pub base: GmComponentBase,
    pub min_value: u32,
    pub max_value: u32,
    pub value: u32,
    pub buffer: String,
}

impl GmEditNum {
    pub fn get_type(&self) -> u32 {
        TYPE_EDIT_NUM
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
        self.buffer = format_c_uints("%d", &[self.value], MENUITEMNUM_SIZE);
    }

    pub fn set_dword(&mut self, value: u32) {
        self.value = value;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        self.buffer = format_c_uints("%d", &[self.value], MENUITEMNUM_SIZE);
    }

    pub fn get_dword(&self) -> u32 {
        self.value
    }

    /// Port of `GM_EditNum::Mouse` (Game.exe RVA `0x1dd420`, `g_m_comps.h:1954-1983`).
    ///
    /// Wheel delta (`z != 0`) adjusts `value` by `z / WHEEL_DELTA`, clamps to
    /// `[min_value, max_value]`, reformats `buffer` as `"%d"`, and returns `id`.
    /// Left button release increments on the right half (`x > this->x + sx * 0.5`)
    /// or decrements on the left half within `[min_value, max_value]`, reformats,
    /// and returns `id`.
    pub fn mouse(&mut self, x: i32, _y: i32, z: i32, buttons: u32, _time: u32) -> u32 {
        if z != 0 {
            let delta = i64::from(z / WHEEL_DELTA);
            let min_v = i64::from(self.min_value);
            let max_v = i64::from(self.max_value);
            let mut v = i64::from(self.value).saturating_add(delta);
            if v < min_v {
                v = min_v;
            }
            if v > max_v {
                v = max_v;
            }
            self.value = v.max(0) as u32;
            self.buffer = format_c_uints("%d", &[self.value], MENUITEMNUM_SIZE);
            return self.base.id;
        }
        if buttons & MENUMOUSE_LEFT_RELEASED != 0 {
            let mid =
                finite_or_zero(finite_or_zero(self.base.x) + finite_or_zero(self.base.sx) * 0.5);
            if (x as f32) > mid {
                if self.value < self.max_value {
                    self.value = self.value.saturating_add(1);
                }
            } else if self.value > self.min_value {
                self.value = self.value.saturating_sub(1);
            }
            self.buffer = format_c_uints("%d", &[self.value], MENUITEMNUM_SIZE);
            return self.base.id;
        }
        0
    }
}

/// Factory for `GM_EditNum` (`g_m_comps.h:1895-1909`).
pub struct GmEditNumFactory;

impl GmEditNumFactory {
    /// Port of `G_Factory<GM_EditNum>::Make` (Game.exe RVA `0x1dd1e0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmEditNum {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmEditNum {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer: format_c_uints("%d", &[0], MENUITEMNUM_SIZE),
        }
    }

    /// Port of `G_Factory<GM_EditNum>::MakeDup` (Game.exe RVA `0x1dd590`).
    pub fn make_dup(source: &GmEditNum, parent: Option<&mut GmComponentBase>) -> GmEditNum {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmEditNum {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer: format_c_uints("%d", &[0], MENUITEMNUM_SIZE),
        }
    }
}

// ---------------------------------------------------------------------------
// 27. GM_Nahrada (`xxxx`) - Draw (0x1df8f0, folded with GM_TextInput::Draw)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmNahrada {
    pub base: GmComponentBase,
}

impl GmNahrada {
    pub fn new(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> Self {
        Self {
            base: GmComponentBase::from_design(design, parent, scale, text_db),
        }
    }

    pub fn get_type(&self) -> u32 {
        TYPE_NAHRADA
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }

    /// Port of `GM_Nahrada::Draw` (Game.exe RVA `0x1df8f0`, `g_m_comps.h:212-216`,
    /// folded with `GM_TextInput::Draw` in the PC binary).
    pub fn draw(&self, _draw_flags: u32, log: &mut MenuDrawLog) {
        log.rectangle(
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            0x7f00_ff7f,
        );
        log.out_text(
            self.base.text_or_empty(),
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            0xff00_ff7f,
            0,
            0,
        );
    }
}

// ---------------------------------------------------------------------------
// Control bindings & input harness (for GM_Vidc, GM_WaitForVid, GM_SetControlToVid)
// ---------------------------------------------------------------------------

/// Control binding descriptor (`S_control`, `input/controls.h:64-70`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SControl {
    pub half: i32,
    pub device: u16,
    pub code: u16,
    pub joy: i32,
}

impl SControl {
    pub const fn none() -> Self {
        Self {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_NONE,
            code: 0,
            joy: 0,
        }
    }

    pub const fn key(code: u16) -> Self {
        Self {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_KEY,
            code,
            joy: 0,
        }
    }

    pub const fn joy_axis(joy: i32, code: u16, half: i32) -> Self {
        Self {
            half,
            device: CONTROL_JOY,
            code,
            joy,
        }
    }
}

/// Name resolver modeling `C_controls::GetControlName`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ControlNameTable {
    names: BTreeMap<(u16, u16), String>,
}

impl ControlNameTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, device: u16, code: u16, name: impl Into<String>) {
        self.names.insert((device, code), name.into());
    }

    pub fn get_control_name(&self, control: &SControl) -> Option<&str> {
        if control.device == CONTROL_NONE {
            return None;
        }
        self.names
            .get(&(control.device, control.code))
            .map(String::as_str)
    }
}

/// Profile control-binding table modeling `G_LoadSaveClass` binding methods (`g_loadsave.cpp`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlBindings {
    bindings: Vec<SControl>,
}

impl Default for ControlBindings {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlBindings {
    pub fn new() -> Self {
        Self {
            bindings: vec![SControl::none(); NUM_CONTROLS],
        }
    }

    /// Mirrors `G_LoadSaveClass::GetControlTextID` (`g_loadsave.cpp:3768-3773`).
    pub fn get_control_text_id(&self, index: i32) -> u32 {
        if index >= 0 && (index as usize) < NUM_CONTROLS {
            CONTROL_TEXT_IDS[index as usize]
        } else {
            TEXT_MAFIA
        }
    }

    pub fn get_binding(&self, index: i32) -> SControl {
        if index >= 0 && (index as usize) < self.bindings.len() {
            self.bindings[index as usize]
        } else {
            SControl::none()
        }
    }

    pub fn set_binding_struct(&mut self, index: i32, binding: SControl) {
        if index >= 0 && (index as usize) < self.bindings.len() {
            self.bindings[index as usize] = binding;
        }
    }

    pub fn set_binding(&mut self, index: i32, device: u16, code: u16, joy: i32, half: i32) {
        self.set_binding_struct(
            index,
            SControl {
                half,
                device,
                code,
                joy,
            },
        );
    }

    /// Mirrors `G_LoadSaveClass::SetOppositeBinding` (`g_loadsave.cpp:943-956`).
    pub fn set_opposite_binding(&mut self, index: i32, control: &SControl) {
        if control.device == CONTROL_JOY && index >= 0 && (index as usize) < self.bindings.len() {
            let mut opp_half = CONTROL_AXIS_FULL;
            if control.half == CONTROL_AXIS_POSITIVE {
                opp_half = CONTROL_AXIS_NEGATIVE;
            }
            if control.half == CONTROL_AXIS_NEGATIVE {
                opp_half = CONTROL_AXIS_POSITIVE;
            }
            self.bindings[index as usize] = SControl {
                half: opp_half,
                device: CONTROL_JOY,
                code: control.code,
                joy: control.joy,
            };
        }
    }

    /// Mirrors `G_LoadSaveClass::FindBinding` (`g_loadsave.cpp:959-982`).
    pub fn find_binding(&self, index: i32, control: &SControl, any_half: bool, other: i32) -> i32 {
        if control.device == CONTROL_NONE && control.code == 0 {
            return -1;
        }
        let player_limit = NUM_PLAYER_CONTROLS as i32;
        let total = self.bindings.len() as i32;
        if index < player_limit {
            for i in 0..player_limit.min(total) {
                let b = &self.bindings[i as usize];
                if i != index
                    && i != other
                    && b.device == control.device
                    && b.code == control.code
                    && b.joy == control.joy
                    && (any_half || b.half == control.half)
                {
                    return i;
                }
            }
        }
        if index >= player_limit || other >= player_limit {
            for i in player_limit..total {
                let b = &self.bindings[i as usize];
                if i != index
                    && i != other
                    && b.device == control.device
                    && b.code == control.code
                    && b.joy == control.joy
                    && (any_half || b.half == control.half)
                {
                    return i;
                }
            }
        }
        -1
    }

    /// Mirrors `G_LoadSaveClass::RemoveBinding` (`g_loadsave.cpp:987-1043`), including
    /// the original car-loop switch fallthrough where `CONTROL_AXIS_POSITIVE` preserves
    /// both negative and positive halves.
    pub fn remove_binding(&mut self, index: i32, control: &SControl, any_half: bool) {
        let player_limit = NUM_PLAYER_CONTROLS.min(self.bindings.len());
        if index < player_limit as i32 {
            for i in 0..player_limit {
                let b = self.bindings[i];
                if b.device == control.device && b.code == control.code && b.joy == control.joy {
                    if any_half {
                        self.bindings[i] = SControl::none();
                        continue;
                    }
                    if (control.half == CONTROL_AXIS_POSITIVE && b.half == CONTROL_AXIS_NEGATIVE)
                        || (control.half == CONTROL_AXIS_NEGATIVE
                            && b.half == CONTROL_AXIS_POSITIVE)
                    {
                        continue;
                    }
                    self.bindings[i] = SControl::none();
                }
            }
        } else {
            for i in player_limit..self.bindings.len() {
                let b = self.bindings[i];
                if b.device == control.device && b.code == control.code && b.joy == control.joy {
                    if any_half {
                        self.bindings[i] = SControl::none();
                        continue;
                    }
                    // Car loop fallthrough: CONTROL_AXIS_POSITIVE skips both NEGATIVE and POSITIVE;
                    // CONTROL_AXIS_NEGATIVE skips POSITIVE.
                    if control.half == CONTROL_AXIS_POSITIVE
                        && (b.half == CONTROL_AXIS_NEGATIVE || b.half == CONTROL_AXIS_POSITIVE)
                    {
                        continue;
                    }
                    if control.half == CONTROL_AXIS_NEGATIVE && b.half == CONTROL_AXIS_POSITIVE {
                        continue;
                    }
                    self.bindings[i] = SControl::none();
                }
            }
        }
    }
}

/// Host environment for `GM_WaitForVid` and `GM_SetControlToVid` menus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VidMenuHost {
    pub control_text_ids: BTreeMap<u32, u32>,
    pub joy_states_saved: u32,
    pub pending_input: Option<SControl>,
    pub last_input_query: Option<(u32, bool)>,
    pub opened_confirm_menu: Option<(GmSetControlToVid, u32)>,
    pub closed_code: Option<i32>,
    pub win_messages_processed: u32,
    pub keyboard_data_updated: u32,
}

impl VidMenuHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_text_id(&mut self, comp_id: u32, text_id: u32) {
        self.control_text_ids.insert(comp_id, text_id);
    }

    pub fn save_joy_states(&mut self) {
        self.joy_states_saved = self.joy_states_saved.saturating_add(1);
    }

    pub fn get_last_input(&mut self, flags: u32, update: bool) -> Option<SControl> {
        self.last_input_query = Some((flags, update));
        self.pending_input
    }

    pub fn menu_open(&mut self, menu: GmSetControlToVid, open_id: u32) {
        self.opened_confirm_menu = Some((menu, open_id));
    }

    pub fn menu_close(&mut self, code: i32) {
        self.closed_code = Some(code);
    }

    pub fn process_win_messages(&mut self) {
        self.win_messages_processed = self.win_messages_processed.saturating_add(1);
    }

    pub fn update_keyboard_data(&mut self) {
        self.keyboard_data_updated = self.keyboard_data_updated.saturating_add(1);
    }
}

// ---------------------------------------------------------------------------
// 28, 29, 33. GM_Vidc (`vidc`) - Make (0x1dd8e0), Draw (0x1ddbd0), MakeDup (0x1de3a0)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmVidc {
    pub base: GmComponentBase,
    pub buffer: String,
}

impl GmVidc {
    pub fn get_type(&self) -> u32 {
        TYPE_VIDC
    }

    /// Mirrors `GM_Vidc::ForceUpdate` (`g_m_comps2.h:266-301`).
    pub fn force_update(&mut self, bindings: &ControlBindings, names: &ControlNameTable) {
        self.buffer.clear();
        let max_bytes = VIDC_BUFFER_SIZE.saturating_sub(1);
        let control_idx = self.base.text_id as i32;
        let binding = bindings.get_binding(control_idx);
        if binding.device == CONTROL_JOY {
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
            self.buffer = truncate_utf8_bytes(&s, max_bytes);
            self.base.text = Some(self.buffer.clone());
        } else {
            let name = names.get_control_name(&binding).unwrap_or("");
            self.buffer = truncate_utf8_bytes(name, max_bytes);
            self.base.text = Some(self.buffer.clone());
        }
    }

    /// Port of `GM_Vidc::Draw` (Game.exe RVA `0x1ddbd0`, `g_m_comps2.h:302-316`).
    pub fn draw(&self, _draw_flags: u32, log: &mut MenuDrawLog) {
        let label = self.base.text_or_empty();
        let x = finite_or_zero(self.base.x);
        let y = finite_or_zero(self.base.y);
        let sx = finite_or_zero(self.base.sx);
        let sy = finite_or_zero(self.base.sy);

        if self.base.flags & COMPF_ACTIVE != 0 {
            log.rectangle(x, y, sx, sy, 0xff00_0000);
            log.out_text(
                label,
                x,
                y,
                sx,
                sy,
                0xff00_0000,
                OUTTEXT_UNDERLINE | OUTTEXT_INDENT | OUTTEXT_FIT,
                0,
            );
            log.triangle(
                x + sy / 8.0,
                y + sy / 6.0,
                sy / 3.0,
                sy * (2.0 / 3.0),
                TRIANGLE_RIGHT,
                0xffbe_002c,
            );
        } else {
            log.rectangle(x, y, sx, sy, 0xff00_0000);
            log.out_text(
                label,
                x,
                y,
                sx,
                sy,
                0xff00_0000,
                OUTTEXT_INDENT | OUTTEXT_FIT,
                0,
            );
        }
    }
}

/// Factory for `GM_Vidc` (`g_m_comps2.h:252-260`).
pub struct GmVidcFactory;

impl GmVidcFactory {
    /// Port of `G_Factory<GM_Vidc>::Make` (Game.exe RVA `0x1dd8e0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
        bindings: &ControlBindings,
        names: &ControlNameTable,
    ) -> GmVidc {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        let mut comp = GmVidc {
            base,
            buffer: String::new(),
        };
        comp.force_update(bindings, names);
        comp
    }

    /// Port of `G_Factory<GM_Vidc>::MakeDup` (Game.exe RVA `0x1de3a0`).
    pub fn make_dup(
        source: &GmVidc,
        parent: Option<&mut GmComponentBase>,
        bindings: &ControlBindings,
        names: &ControlNameTable,
    ) -> GmVidc {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        let mut comp = GmVidc {
            base,
            buffer: String::new(),
        };
        comp.force_update(bindings, names);
        comp
    }
}

// ---------------------------------------------------------------------------
// 30-32. GM_WaitForVid & GM_SetControlToVid
//   - GM_WaitForVid::OnCreate (0x1ddd60)
//   - GM_WaitForVid::OnTick (0x1ddda0)
//   - GM_SetControlToVid::OnCreate (0x1de0a0)
// ---------------------------------------------------------------------------

/// Confirmation dialog menu `"setcontroltovid"` (`g_m_comps2.h:26-94`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmSetControlToVid {
    pub control: i32,
    pub other: i32,
    pub binding: SControl,
}

impl GmSetControlToVid {
    pub fn new(control: i32, other: i32, binding: SControl) -> Self {
        Self {
            control,
            other,
            binding,
        }
    }

    pub fn on_before_create(&self) -> &'static str {
        "setcontroltovid"
    }

    /// Port of `GM_SetControlToVid::OnCreate` (Game.exe RVA `0x1de0a0`, `g_m_comps2.h:39-44`).
    pub fn on_create(&self, bindings: &ControlBindings, host: &mut VidMenuHost) -> i32 {
        if self.other >= 0 {
            let text_id = bindings.get_control_text_id(self.other);
            host.set_text_id(SETCONTROLTOVID_CONTROL, text_id);
        }
        0
    }

    /// Mirrors `GM_SetControlToVid::OnClick` (`g_m_comps2.h:51-88`).
    pub fn on_click(
        &mut self,
        id: u32,
        bindings: &mut ControlBindings,
        host: &mut VidMenuHost,
    ) -> i32 {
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
                bindings.set_binding_struct(self.control, self.binding);
                host.menu_close(-1);
            }
            SETCONTROLTOVID_NO => {
                host.menu_close(-1);
            }
            _ => {}
        }
        0
    }
}

/// Control capture menu `"waitforvid"` (`g_m_comps2.h:100-241`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmWaitForVid {
    pub control: i32,
    pub axes_only: bool,
    pub open_id: u32,
}

impl GmWaitForVid {
    pub fn new(control: i32, open_id: u32) -> Self {
        Self {
            control,
            axes_only: false,
            open_id,
        }
    }

    pub fn on_before_create(&self) -> &'static str {
        "waitforvid"
    }

    /// Port of `GM_WaitForVid::OnCreate` (Game.exe RVA `0x1ddd60`, `g_m_comps2.h:117-122`).
    pub fn on_create(&self, bindings: &ControlBindings, host: &mut VidMenuHost) -> i32 {
        let text_id = bindings.get_control_text_id(self.control);
        host.set_text_id(WAITFORVID_CONTROL, text_id);
        host.save_joy_states();
        0
    }

    /// Port of `GM_WaitForVid::OnTick` (Game.exe RVA `0x1ddda0`, `g_m_comps2.h:135-236`).
    pub fn on_tick(
        &mut self,
        _time: u32,
        bindings: &mut ControlBindings,
        host: &mut VidMenuHost,
    ) -> i32 {
        const CTRL_AIM_SEC: i32 = CTRL_AIM + CTRL_SECONDARY;
        const CTRL_CLUTCH_SEC: i32 = CTRL_CLUTCH + CTRL_SECONDARY;
        const CTRL_LEFT_SEC: i32 = CTRL_LEFT + CTRL_SECONDARY;
        const CTRL_RIGHT_SEC: i32 = CTRL_RIGHT + CTRL_SECONDARY;
        const CTRL_STEER_LEFT_SEC: i32 = CTRL_STEER_LEFT + CTRL_SECONDARY;
        const CTRL_STEER_RIGHT_SEC: i32 = CTRL_STEER_RIGHT + CTRL_SECONDARY;

        let is_aim = self.control == CTRL_AIM || self.control == CTRL_AIM_SEC;
        let query_flags = if self.axes_only {
            let base_flags = LASTINPUT_NO_KEYS
                | LASTINPUT_NO_POVS
                | LASTINPUT_NO_JOY_BUTTONS
                | LASTINPUT_NO_MOUSE_BUTTONS;
            if is_aim {
                base_flags
            } else {
                base_flags | LASTINPUT_NO_MOUSE_AXES
            }
        } else if is_aim {
            0
        } else {
            LASTINPUT_NO_MOUSE_AXES
        };

        let Some(mut input) = host.get_last_input(query_flags, false) else {
            return 0;
        };
        if input.device == CONTROL_KEY && input.code == 0 {
            return 0;
        }

        let other = match self.control {
            CTRL_AIM | CTRL_AIM_SEC | CTRL_CLUTCH_SEC => {
                bindings.find_binding(self.control, &input, true, -1)
            }
            CTRL_LEFT_SEC => bindings.find_binding(CTRL_LEFT_SEC, &input, true, CTRL_RIGHT_SEC),
            CTRL_RIGHT_SEC => bindings.find_binding(CTRL_RIGHT_SEC, &input, true, CTRL_LEFT_SEC),
            CTRL_STEER_LEFT_SEC => {
                bindings.find_binding(CTRL_STEER_LEFT_SEC, &input, true, CTRL_STEER_RIGHT_SEC)
            }
            CTRL_STEER_RIGHT_SEC => {
                bindings.find_binding(CTRL_STEER_RIGHT_SEC, &input, true, CTRL_STEER_LEFT_SEC)
            }
            CTRL_INVENTORY | CTRL_HIDE_WEAPON | CTRL_DROP_WEAPON | CTRL_RELOAD
            | CTRL_OBJECTIVES | CTRL_MAP => {
                bindings.find_binding(self.control, &input, false, NUM_CONTROLS as i32)
            }
            _ => bindings.find_binding(self.control, &input, false, -1),
        };

        if other >= 0 {
            if input.device == CONTROL_KEY && input.code == DIK_ESCAPE {
                host.menu_close(-1);
                return 0;
            }
            host.menu_open(
                GmSetControlToVid::new(self.control, other, input),
                self.open_id,
            );
        } else {
            match self.control {
                CTRL_AIM | CTRL_AIM_SEC => {
                    input.half = CONTROL_AXIS_FULL;
                }
                CTRL_CLUTCH_SEC => {
                    bindings.remove_binding(self.control, &input, true);
                    input.half = CONTROL_AXIS_PEDAL;
                }
                CTRL_LEFT_SEC => {
                    bindings.set_opposite_binding(CTRL_RIGHT_SEC, &input);
                }
                CTRL_RIGHT_SEC => {
                    bindings.set_opposite_binding(CTRL_LEFT_SEC, &input);
                }
                CTRL_STEER_LEFT_SEC => {
                    bindings.set_opposite_binding(CTRL_STEER_RIGHT_SEC, &input);
                }
                CTRL_STEER_RIGHT_SEC => {
                    bindings.set_opposite_binding(CTRL_STEER_LEFT_SEC, &input);
                }
                _ => {}
            }
            if input.device == CONTROL_KEY && input.code == DIK_ESCAPE {
                host.menu_close(-1);
                return 0;
            }
            bindings.remove_binding(self.control, &input, false);
            bindings.set_binding_struct(self.control, input);
            host.menu_close(-1);
        }

        host.process_win_messages();
        host.update_keyboard_data();
        0
    }
}

// ---------------------------------------------------------------------------
// 34-35. GM_ComboBox (`comb`) - Make (0x1de580), MakeDup (0x1debd0)
// ---------------------------------------------------------------------------

/// Entry of a combo box (`GM_ComboBoxStruct`, `g_m_comps2.h:354-358`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmComboBoxItem {
    pub text: String,
    pub value: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GmComboBox {
    pub base: GmComponentBase,
    pub items: Option<Vec<GmComboBoxItem>>,
    pub selected: Option<usize>,
}

impl GmComboBox {
    pub fn get_type(&self) -> u32 {
        TYPE_COMBO_BOX
    }

    pub fn set_items(&mut self, items: Option<Vec<GmComboBoxItem>>) {
        self.items = items;
        if self.items.as_ref().is_some_and(|v| !v.is_empty()) {
            self.selected = Some(0);
        } else {
            self.selected = None;
        }
    }

    pub fn set_dword(&mut self, value: u32) {
        if let Some(items) = self.items.as_ref() {
            self.selected = items.iter().position(|item| item.value == value);
        } else {
            self.selected = None;
        }
    }

    pub fn get_dword(&self) -> u32 {
        match (self.items.as_ref(), self.selected) {
            (Some(items), Some(idx)) => items.get(idx).map(|i| i.value).unwrap_or(u32::MAX),
            _ => u32::MAX,
        }
    }

    pub fn get_text(&self) -> Option<&str> {
        match (self.items.as_ref(), self.selected) {
            (Some(items), Some(idx)) => items.get(idx).map(|i| i.text.as_str()),
            _ => None,
        }
    }
}

/// Factory for `GM_ComboBox` (`g_m_comps2.h:453-463`).
pub struct GmComboBoxFactory;

impl GmComboBoxFactory {
    /// Port of `G_Factory<GM_ComboBox>::Make` (Game.exe RVA `0x1de580`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmComboBox {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmComboBox {
            base,
            items: None,
            selected: None,
        }
    }

    /// Port of `G_Factory<GM_ComboBox>::MakeDup` (Game.exe RVA `0x1debd0`).
    /// Does not copy `items` or `selected`; initializes both to `None`.
    pub fn make_dup(source: &GmComboBox, parent: Option<&mut GmComponentBase>) -> GmComboBox {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmComboBox {
            base,
            items: None,
            selected: None,
        }
    }
}

// ---------------------------------------------------------------------------
// 36-38. GM_ComboWindow (`cmbw`) - Make (0x1dec50), Draw (0x1decc0), MakeDup (0x1ded20)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmComboWindow {
    pub base: GmComponentBase,
}

impl GmComboWindow {
    pub fn get_type(&self) -> u32 {
        TYPE_COMBO_WINDOW
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }

    /// Port of `GM_ComboWindow::Draw` (Game.exe RVA `0x1decc0`, `g_m_comps2.h:553-557`).
    pub fn draw(&self, _draw_flags: u32, log: &mut MenuDrawLog) {
        let x = finite_or_zero(self.base.x);
        let y = finite_or_zero(self.base.y);
        let sx = finite_or_zero(self.base.sx);
        let sy = finite_or_zero(self.base.sy);

        log.rectangle_filled(x, y, sx, sy, 0xffaf_afff, Some(MenuTexture::MenuBottom));
        log.set_viewport(
            finite_to_i32(x),
            finite_to_i32(y),
            finite_to_i32(sx),
            finite_to_i32(sy),
        );
    }
}

/// Factory for `GM_ComboWindow` (`g_m_comps2.h:547-548`).
pub struct GmComboWindowFactory;

impl GmComboWindowFactory {
    /// Port of `G_Factory<GM_ComboWindow>::Make` (Game.exe RVA `0x1dec50`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmComboWindow {
        let base = GmComponentBase::from_design(design, parent, scale, text_db);
        GmComboWindow { base }
    }

    /// Port of `G_Factory<GM_ComboWindow>::MakeDup` (Game.exe RVA `0x1ded20`).
    pub fn make_dup(source: &GmComboWindow, parent: Option<&mut GmComponentBase>) -> GmComboWindow {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmComboWindow { base }
    }
}

// ---------------------------------------------------------------------------
// 39-41. GM_ListBox (`list`) - Make (0x1ded80), Mouse (0x1df0a0), MakeDup (0x1df220)
// ---------------------------------------------------------------------------

/// Entry of a list box (`GM_ListBoxStruct`, `g_m_comps2.h:561-566`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmListBoxItem {
    pub text: String,
    pub unknown_4: u32,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GmListBox {
    pub base: GmComponentBase,
    pub items: Option<Vec<GmListBoxItem>>,
    pub scroll_max: f32,
    pub scroll: f32,
}

impl GmListBox {
    pub fn get_type(&self) -> u32 {
        TYPE_LIST_BOX
    }

    /// Mirrors `GM_ListBox::SetPointer` (`g_m_comps2.h:597-608`).
    pub fn set_items(&mut self, items: Option<Vec<GmListBoxItem>>) {
        let sy = finite_or_zero(self.base.sy);
        self.items = items;
        self.scroll_max = match self.items.as_ref() {
            Some(list) => {
                let rows_h = list.len().min(MAX_LIST_ITEMS) as f32 * (LISTBOX_ROW_HEIGHT as f32);
                finite_or_zero(rows_h - sy).max(0.0)
            }
            None => 0.0,
        };
        if !self.scroll.is_finite() || self.scroll < 0.0 {
            self.scroll = 0.0;
        }
        if self.scroll > self.scroll_max {
            self.scroll = self.scroll_max;
        }
    }

    /// Port of `GM_ListBox::Mouse` (Game.exe RVA `0x1df0a0`, `g_m_comps2.h:643-669`).
    pub fn mouse(&mut self, x: i32, y: i32, _z: i32, buttons: u32, _time: u32) -> u32 {
        let bx = finite_or_zero(self.base.x);
        let by = finite_or_zero(self.base.y);
        let sx = finite_or_zero(self.base.sx);
        let sy = finite_or_zero(self.base.sy);
        let scroll_max = finite_or_zero(self.scroll_max).max(0.0);

        if buttons & MENUMOUSE_LEFT_PRESSED != 0 {
            let bar_x = finite_or_zero(bx + sx - SCROLL_BAR_WIDTH);
            if (x as f32) > bar_x {
                self.base.flags |= COMPF_MOUSE_CAPTURE;
            } else {
                let y1 = finite_to_i32((y as f32) - by);
                let y2 = finite_to_i32((y1 as f32) + finite_or_zero(self.scroll));
                let row = y2 / LISTBOX_ROW_HEIGHT;
                if row >= 0 {
                    if let Some(items) = self.items.as_mut() {
                        if let Some(item) = items.get_mut(row as usize) {
                            item.selected = !item.selected;
                        }
                    }
                }
            }
        }

        if buttons & MENUMOUSE_LEFT != 0 && self.base.flags & COMPF_MOUSE_CAPTURE != 0 {
            let track = finite_or_zero(sy - SCROLL_BAR_WIDTH * 3.0);
            let numer = finite_or_zero((y as f32) - by - SCROLL_BAR_WIDTH * 1.5);
            let mut next_scroll = if track.abs() > f32::EPSILON {
                numer / track * scroll_max
            } else if numer <= 0.0 {
                0.0
            } else {
                scroll_max
            };
            if !next_scroll.is_finite() || next_scroll < 0.0 {
                next_scroll = 0.0;
            }
            if next_scroll > scroll_max {
                next_scroll = scroll_max;
            }
            self.scroll = next_scroll;
        }

        if buttons & MENUMOUSE_LEFT_RELEASED != 0 {
            self.base.flags &= !COMPF_MOUSE_CAPTURE;
        }
        0
    }
}

/// Factory for `GM_ListBox` (`g_m_comps2.h:581-593`).
pub struct GmListBoxFactory;

impl GmListBoxFactory {
    /// Port of `G_Factory<GM_ListBox>::Make` (Game.exe RVA `0x1ded80`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmListBox {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmListBox {
            base,
            items: None,
            scroll_max: 100.0,
            scroll: 0.0,
        }
    }

    /// Port of `G_Factory<GM_ListBox>::MakeDup` (Game.exe RVA `0x1df220`).
    pub fn make_dup(source: &GmListBox, parent: Option<&mut GmComponentBase>) -> GmListBox {
        let base = GmComponentBase::from_duplicate(&source.base, parent);
        GmListBox {
            base,
            items: None,
            scroll_max: 100.0,
            scroll: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// 42-43. GM_ListCars (`lstc`) - Make (0x1df2a0), Mouse (0x1df570)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmListCars {
    pub base: GmComponentBase,
    pub items: Option<Vec<String>>,
    pub target: i32,
    pub selected: u32,
    pub scroll: f32,
    pub row_height: f32,
}

impl GmListCars {
    pub fn get_type(&self) -> u32 {
        TYPE_LIST_CARS
    }

    pub fn set_items(&mut self, items: Option<Vec<String>>) {
        self.items = items;
    }

    pub fn set_dword(&mut self, value: u32) {
        self.target = value as i32;
        self.selected = value;
    }

    pub fn get_dword(&self) -> u32 {
        self.selected
    }

    /// Port of `GM_ListCars::Mouse` (Game.exe RVA `0x1df570`, `g_m_comps2.h:773-795`).
    pub fn mouse(&mut self, _x: i32, y: i32, z: i32, buttons: u32, _time: u32) -> u32 {
        let Some(items) = self.items.as_ref() else {
            return 0;
        };
        let count = items.len().min(MAX_LIST_ITEMS);
        let max_idx = if count == 0 { 0 } else { (count - 1) as i32 };

        if buttons & MENUMOUSE_LEFT_PRESSED != 0 {
            let computed = if self.row_height.is_finite() && self.row_height.abs() > f32::EPSILON {
                let raw = ((y as f32) - finite_or_zero(self.base.y) + finite_or_zero(self.scroll))
                    / self.row_height
                    - 2.0;
                finite_to_i32(raw)
            } else {
                0
            };
            self.target = if count == 0 {
                0
            } else {
                computed.clamp(0, max_idx)
            };
        }

        if z != 0 {
            let next = self.target.saturating_sub(z / 100);
            self.target = if count == 0 {
                0
            } else {
                next.clamp(0, max_idx)
            };
            return self.base.id;
        }
        0
    }
}

/// Factory for `GM_ListCars` (`g_m_comps2.h:703-711`).
pub struct GmListCarsFactory;

impl GmListCarsFactory {
    /// Port of `G_Factory<GM_ListCars>::Make` (Game.exe RVA `0x1df2a0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponentBase>,
        scale: MenuScreenScale,
        text_db: &TextDatabase,
    ) -> GmListCars {
        let mut base = GmComponentBase::from_design(design, parent, scale, text_db);
        base.flags |= COMPF_ACTIVATABLE;
        GmListCars {
            base,
            items: None,
            target: 0,
            selected: 0,
            scroll: 0.0,
            row_height: finite_or_zero(finite_or_zero(scale.y) * LISTCARS_ROW_HEIGHT),
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_design(id: u32, comp_type: u32, text_id: u32, flags: u32) -> GmDesignStruct {
        GmDesignStruct {
            id,
            comp_type,
            x: 100.0,
            y: 50.0,
            sx: 200.0,
            sy: 40.0,
            text_id,
            flags,
        }
    }

    fn make_parent(id: u32) -> GmComponentBase {
        let db = TextDatabase::new();
        GmComponentBase::from_design(
            &sample_design(id, TYPE_BUTTON_CLEAN, 0, COMPF_VISIBLE | COMPF_ENABLED),
            None,
            MenuScreenScale::default(),
            &db,
        )
    }

    #[test]
    fn test_design_struct_parsing_and_hardening() {
        let mut raw = [0u8; DESIGN_STRUCT_SIZE];
        raw[0..4].copy_from_slice(&42u32.to_le_bytes());
        raw[4..8].copy_from_slice(&TYPE_BUTTON.to_le_bytes());
        raw[8..12].copy_from_slice(&10.0f32.to_le_bytes());
        raw[12..16].copy_from_slice(&20.0f32.to_le_bytes());
        raw[16..20].copy_from_slice(&120.0f32.to_le_bytes());
        raw[20..24].copy_from_slice(&30.0f32.to_le_bytes());
        raw[24..28].copy_from_slice(&7u32.to_le_bytes());
        raw[28..32].copy_from_slice(&(COMPF_VISIBLE | COMPF_ENABLED).to_le_bytes());

        let parsed = GmDesignStruct::parse_table(&raw).expect("valid record");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, 42);
        assert_eq!(parsed[0].comp_type, TYPE_BUTTON);
        assert_eq!(parsed[0].sx, 120.0);

        // Non-finite float rejected
        let mut bad = raw;
        bad[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(
            GmDesignStruct::from_le_bytes(&bad),
            Err(MenuMiscError::NonFiniteDesignCoordinate)
        );
        assert_eq!(
            GmDesignStruct::parse_table(&raw[..16]),
            Err(MenuMiscError::UnalignedDesignTable)
        );
    }

    #[test]
    fn test_menu_item_num_make_dup() {
        let mut db = TextDatabase::new();
        db.insert(10, "Laps: %d");
        let mut parent = make_parent(1);
        let design = sample_design(
            100,
            TYPE_MENU_ITEM_NUM,
            10,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVE,
        );
        let mut item = GmMenuItemNum::from_design(
            &design,
            Some(&mut parent),
            MenuScreenScale::new(1.5, 2.0),
            &db,
        );
        item.set_dword(7);
        assert_eq!(item.buffer, "Laps: 7");

        let dup = GmMenuItemNumFactory::make_dup(&item, Some(&mut parent));
        assert_eq!(dup.base.id, 101);
        assert_eq!(dup.base.flags & COMPF_ACTIVE, 0);
        assert_ne!(dup.base.flags & COMPF_ACTIVATABLE, 0);
        assert_eq!(dup.min_value, 0);
        assert_eq!(dup.max_value, 99);
        assert_eq!(dup.value, 0);
        assert_eq!(dup.buffer, "Laps: 0");
        assert_eq!(parent.children, vec![100, 101]);
    }

    #[test]
    fn test_race_round_item_make_draw_and_make_dup() {
        let mut db = TextDatabase::with_standard_menu_texts();
        db.insert(20, "Round 1");
        let mut parent = make_parent(1);
        let design = sample_design(
            200,
            TYPE_RACE_ROUND_ITEM,
            20,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVE | COMPF_ALTERNATE_COLOR | 2,
        );

        let mut item = GmRaceRoundItemFactory::make(
            &design,
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!(item.get_type(), TYPE_RACE_ROUND_ITEM);
        assert_ne!(item.base.flags & COMPF_ACTIVATABLE, 0);
        assert_eq!(item.state_text, "Unlocked");
        assert_eq!(item.locked_text, "Locked");

        // Enabled + alternate color + active + Completed
        item.set_bool(true, &db);
        let mut log = MenuDrawLog::new();
        item.draw(COMPF_ENABLED, &mut log);
        assert_eq!(log.commands().len(), 2);
        assert_eq!(
            log.commands()[0],
            DrawCommand::OutText {
                text: "Round 1".to_owned(),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xffff_0000,
                flags: OUTTEXT_UNDERLINE,
                font: 2,
            }
        );
        assert_eq!(
            log.commands()[1],
            DrawCommand::OutText {
                text: "Completed".to_owned(),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xffff_0000,
                flags: OUTTEXT_UNDERLINE | OUTTEXT_RIGHT,
                font: 2,
            }
        );

        // Disabled -> grey + locked_text
        let mut log_dis = MenuDrawLog::new();
        item.draw(0, &mut log_dis);
        assert_eq!(
            log_dis.commands()[1],
            DrawCommand::OutText {
                text: "Locked".to_owned(),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff7f_7f7f,
                flags: OUTTEXT_UNDERLINE | OUTTEXT_RIGHT,
                font: 2,
            }
        );

        // Enabled normal color
        item.base.flags &= !(COMPF_ALTERNATE_COLOR | COMPF_ACTIVE);
        let mut log_norm = MenuDrawLog::new();
        item.draw(COMPF_ENABLED, &mut log_norm);
        assert_eq!(
            log_norm.commands()[0],
            DrawCommand::OutText {
                text: "Round 1".to_owned(),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff00_0000,
                flags: 0,
                font: 2,
            }
        );

        // MakeDup resets state_text to Unlocked
        let dup = GmRaceRoundItemFactory::make_dup(&item, Some(&mut parent), &db);
        assert_eq!(dup.base.id, 201);
        assert_eq!(dup.state_text, "Unlocked");
        assert_eq!(dup.locked_text, "Locked");
        assert_eq!(parent.children, vec![200, 201]);
    }

    #[test]
    fn test_button_and_button_clean_factories() {
        let db = TextDatabase::new();
        let mut parent = make_parent(1);

        let b = GmButtonFactory::make(
            &sample_design(10, TYPE_BUTTON, 0, COMPF_ACTIVE),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_ne!(b.base.flags & COMPF_ACTIVATABLE, 0);
        let b2 = GmButtonFactory::make_dup(&b, Some(&mut parent));
        assert_eq!(b2.base.id, 11);
        assert_eq!(b2.base.flags & COMPF_ACTIVE, 0);

        let bc = GmButtonCleanFactory::make(
            &sample_design(20, TYPE_BUTTON_CLEAN, 0, COMPF_ACTIVE),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert!(bc.can_be_parent());
        assert_ne!(bc.base.flags & COMPF_ACTIVATABLE, 0);
        let bc2 = GmButtonCleanFactory::make_dup(&bc, Some(&mut parent));
        assert_eq!(bc2.base.id, 21);
        assert_eq!(bc2.base.flags & COMPF_ACTIVE, 0);
        assert_eq!(parent.children, vec![10, 11, 20, 21]);
    }

    #[test]
    fn test_slider_and_slider_integer_factories() {
        let db = TextDatabase::new();
        let mut parent = make_parent(1);

        let mut s = GmSliderFactory::make(
            &sample_design(30, TYPE_SLIDER, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!(s.value, 0.5);
        s.set_float(0.75);
        let s2 = GmSliderFactory::make_dup(&s, Some(&mut parent));
        assert_eq!(s2.base.id, 31);
        assert_eq!(s2.value, 0.75);

        let mut si = GmSliderIntegerFactory::make(
            &sample_design(40, TYPE_SLIDER_INTEGER, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!((si.min_value, si.max_value, si.value), (0, 10, 0));
        si.set_range_dword(2, 42);
        si.set_dword(15);
        let si2 = GmSliderIntegerFactory::make_dup(&si, Some(&mut parent));
        assert_eq!(si2.base.id, 41);
        // Original quirk: MakeDup stores max_value into value
        assert_eq!(si2.value, 42);
    }

    #[test]
    fn test_net_player_and_checkbox_and_select_factories() {
        let db = TextDatabase::with_standard_menu_texts();
        let mut parent = make_parent(1);

        let mut np = GmNetPlayerFactory::make(
            &sample_design(50, TYPE_NET_PLAYER, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!(np.base.flags & COMPF_ACTIVATABLE, 0);
        assert_eq!(np.name_text, "Player Name");
        assert_eq!(np.car_text, "Car Name");
        assert_eq!(np.ready_text, "R");
        assert_eq!(np.ai_text, "AI");
        np.set_pointer(Some(0x1234));
        let np2 = GmNetPlayerFactory::make_dup(&np, Some(&mut parent));
        assert_eq!(np2.base.id, 51);
        assert_eq!(np2.get_pointer(), None);
        assert!(np2.name_text.is_empty());

        let mut cb = GmCheckBoxFactory::make(
            &sample_design(60, TYPE_CHECK_BOX, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert!(!cb.get_bool());
        cb.set_bool(true);
        let cb2 = GmCheckBoxFactory::make_dup(&cb, Some(&mut parent));
        assert_eq!(cb2.base.id, 61);
        assert!(cb2.get_bool());

        let mut bs = GmButtonSelectFactory::make(
            &sample_design(70, TYPE_BUTTON_SELECT, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        bs.set_range_dword(100, 105);
        let bs2 = GmButtonSelectFactory::make_dup(&bs, Some(&mut parent));
        assert_eq!(bs2.base.id, 71);
        assert_eq!(bs2.first_text, 0);

        let mut bsb = GmButtonSelectBoolFactory::make(
            &sample_design(80, TYPE_BUTTON_SELECT_BOOL, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert!(!bsb.value);
        bsb.set_range_dword(TEXT_ROUND_LOCKED, TEXT_ROUND_COMPLETED, &db);
        bsb.set_bool(true, &db);
        assert_eq!(bsb.base.text.as_deref(), Some("Completed"));
        let bsb2 = GmButtonSelectBoolFactory::make_dup(&bsb, Some(&mut parent));
        assert_eq!(bsb2.base.id, 81);
        assert!(!bsb2.value);
    }

    #[test]
    fn test_text_edit_make_set_text_and_make_dup() {
        let mut db = TextDatabase::new();
        db.insert(9, "Tommy Angelo");
        let mut parent = make_parent(1);

        let mut te = GmTextEditFactory::make(
            &sample_design(90, TYPE_TEXT_EDIT, 9, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!(te.get_text(), "Tommy Angelo");
        assert_eq!(te.max_length, (TEXTEDIT_SIZE - 1) as u32);

        te.set_dword(5);
        assert_eq!(te.get_text(), "Tommy");

        te.set_text(Some("Paulie Lombardo"));
        assert_eq!(te.get_text(), "Pauli");

        te.set_text(None);
        assert_eq!(te.get_text(), "");

        // MakeDup reads base.text ("Tommy Angelo") and resets max_length to 63
        let dup = GmTextEditFactory::make_dup(&te, Some(&mut parent));
        assert_eq!(dup.base.id, 91);
        assert_eq!(dup.max_length, (TEXTEDIT_SIZE - 1) as u32);
        assert_eq!(dup.get_text(), "Tommy Angelo");
    }

    #[test]
    fn test_edit_num_make_mouse_and_make_dup() {
        let db = TextDatabase::new();
        let mut parent = make_parent(1);
        let mut ed = GmEditNumFactory::make(
            &sample_design(110, TYPE_EDIT_NUM, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!((ed.min_value, ed.max_value, ed.value), (0, 99, 0));
        assert_eq!(ed.buffer, "0");

        ed.set_range_dword(5, 10);
        assert_eq!(ed.value, 5);
        assert_eq!(ed.buffer, "5");

        // Wheel up by 3 detents
        assert_eq!(ed.mouse(150, 60, 360, 0, 16), 110);
        assert_eq!(ed.value, 8);
        assert_eq!(ed.buffer, "8");

        // Wheel up past max clamps to 10
        assert_eq!(ed.mouse(150, 60, 600, 0, 16), 110);
        assert_eq!(ed.value, 10);

        // Wheel down past min clamps to 5
        assert_eq!(ed.mouse(150, 60, -1200, 0, 16), 110);
        assert_eq!(ed.value, 5);

        // Click right half (x = 100, sx = 200 -> mid = 200): increments
        assert_eq!(ed.mouse(250, 60, 0, MENUMOUSE_LEFT_RELEASED, 16), 110);
        assert_eq!(ed.value, 6);
        assert_eq!(ed.buffer, "6");

        // Click left half: decrements
        assert_eq!(ed.mouse(150, 60, 0, MENUMOUSE_LEFT_RELEASED, 16), 110);
        assert_eq!(ed.value, 5);

        // Unhandled event returns 0
        assert_eq!(ed.mouse(150, 60, 0, MENUMOUSE_LEFT, 16), 0);

        // MakeDup resets range/value to 0..99, 0
        let dup = GmEditNumFactory::make_dup(&ed, Some(&mut parent));
        assert_eq!(dup.base.id, 111);
        assert_eq!((dup.min_value, dup.max_value, dup.value), (0, 99, 0));
        assert_eq!(dup.buffer, "0");
    }

    #[test]
    fn test_nahrada_draw() {
        let mut db = TextDatabase::new();
        db.insert(1, "Placeholder");
        let n = GmNahrada::new(
            &sample_design(120, TYPE_NAHRADA, 1, COMPF_VISIBLE),
            None,
            MenuScreenScale::default(),
            &db,
        );
        let mut log = MenuDrawLog::new();
        n.draw(0, &mut log);
        assert_eq!(
            log.commands(),
            &[
                DrawCommand::Rectangle {
                    x: 100.0,
                    y: 50.0,
                    sx: 200.0,
                    sy: 40.0,
                    color: 0x7f00_ff7f,
                },
                DrawCommand::OutText {
                    text: "Placeholder".to_owned(),
                    x: 100.0,
                    y: 50.0,
                    sx: 200.0,
                    sy: 40.0,
                    color: 0xff00_ff7f,
                    flags: 0,
                    font: 0,
                },
            ]
        );
    }

    #[test]
    fn test_vidc_make_draw_and_make_dup() {
        let db = TextDatabase::new();
        let mut bindings = ControlBindings::new();
        bindings.set_binding(
            CTRL_STEER_LEFT + CTRL_SECONDARY,
            CONTROL_JOY,
            1,
            2,
            CONTROL_AXIS_NEGATIVE,
        );
        bindings.set_binding(CTRL_FORWARD, CONTROL_KEY, 0x11, 0, CONTROL_AXIS_FULL);

        let mut names = ControlNameTable::new();
        names.insert(CONTROL_JOY, 1, "Axis X");
        names.insert(CONTROL_KEY, 0x11, "W");

        let mut parent = make_parent(1);
        let design = sample_design(
            130,
            TYPE_VIDC,
            (CTRL_STEER_LEFT + CTRL_SECONDARY) as u32,
            COMPF_ACTIVE,
        );
        let v = GmVidcFactory::make(
            &design,
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
            &bindings,
            &names,
        );
        assert_eq!(v.buffer, "Joy2 / Axis X / -");
        assert_eq!(v.base.text.as_deref(), Some("Joy2 / Axis X / -"));

        // Active draw: rectangle + underlined OutText + red arrow triangle
        let mut log = MenuDrawLog::new();
        v.draw(0, &mut log);
        assert_eq!(log.commands().len(), 3);
        assert_eq!(
            log.commands()[1],
            DrawCommand::OutText {
                text: "Joy2 / Axis X / -".to_owned(),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff00_0000,
                flags: OUTTEXT_UNDERLINE | OUTTEXT_INDENT | OUTTEXT_FIT,
                font: 0,
            }
        );
        assert_eq!(
            log.commands()[2],
            DrawCommand::Triangle {
                x: 100.0 + 40.0 / 8.0,
                y: 50.0 + 40.0 / 6.0,
                sx: 40.0 / 3.0,
                sy: 40.0 * (2.0 / 3.0),
                direction: TRIANGLE_RIGHT,
                color: 0xffbe_002c,
            }
        );

        // MakeDup clears COMPF_ACTIVE and calls ForceUpdate
        let v2 = GmVidcFactory::make_dup(&v, Some(&mut parent), &bindings, &names);
        assert_eq!(v2.base.id, 131);
        assert_eq!(v2.base.flags & COMPF_ACTIVE, 0);
        assert_eq!(v2.buffer, "Joy2 / Axis X / -");

        let mut log2 = MenuDrawLog::new();
        v2.draw(0, &mut log2);
        assert_eq!(log2.commands().len(), 2);
        assert_eq!(
            log2.commands()[1],
            DrawCommand::OutText {
                text: "Joy2 / Axis X / -".to_owned(),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff00_0000,
                flags: OUTTEXT_INDENT | OUTTEXT_FIT,
                font: 0,
            }
        );
    }

    #[test]
    fn test_wait_for_vid_and_set_control_to_vid() {
        let mut bindings = ControlBindings::new();
        bindings.set_binding(CTRL_FORWARD, CONTROL_KEY, 0x11, 0, CONTROL_AXIS_FULL);

        // 1. OnCreate sets label and saves joy states
        let mut wait = GmWaitForVid::new(CTRL_BACKWARD, 500);
        let mut host = VidMenuHost::new();
        assert_eq!(wait.on_create(&bindings, &mut host), 0);
        assert_eq!(
            host.control_text_ids.get(&WAITFORVID_CONTROL),
            Some(&CONTROL_TEXT_IDS[CTRL_BACKWARD as usize])
        );
        assert_eq!(host.joy_states_saved, 1);

        // 2. Conflicting input opens GM_SetControlToVid and runs IGraph refresh
        host.pending_input = Some(SControl::key(0x11));
        assert_eq!(wait.on_tick(16, &mut bindings, &mut host), 0);
        assert_eq!(
            host.last_input_query,
            Some((LASTINPUT_NO_MOUSE_AXES, false))
        );
        assert_eq!(host.win_messages_processed, 1);
        assert_eq!(host.keyboard_data_updated, 1);
        let (mut confirm, open_id) = host.opened_confirm_menu.clone().expect("confirm menu");
        assert_eq!(open_id, 500);
        assert_eq!(confirm.control, CTRL_BACKWARD);
        assert_eq!(confirm.other, CTRL_FORWARD);

        // 3. GM_SetControlToVid::OnCreate shows the conflicting control's text ID
        let mut confirm_host = VidMenuHost::new();
        assert_eq!(confirm.on_create(&bindings, &mut confirm_host), 0);
        assert_eq!(
            confirm_host.control_text_ids.get(&SETCONTROLTOVID_CONTROL),
            Some(&CONTROL_TEXT_IDS[CTRL_FORWARD as usize])
        );

        // Confirming Yes transfers the binding
        confirm.on_click(SETCONTROLTOVID_YES, &mut bindings, &mut confirm_host);
        assert_eq!(bindings.get_binding(CTRL_FORWARD), SControl::none());
        assert_eq!(bindings.get_binding(CTRL_BACKWARD), SControl::key(0x11));
        assert_eq!(confirm_host.closed_code, Some(-1));

        // 4. Escape closes without binding and without IGraph message refresh
        let mut esc_host = VidMenuHost::new();
        esc_host.pending_input = Some(SControl::key(DIK_ESCAPE));
        assert_eq!(wait.on_tick(16, &mut bindings, &mut esc_host), 0);
        assert_eq!(esc_host.closed_code, Some(-1));
        assert_eq!(esc_host.win_messages_processed, 0);
        assert_eq!(bindings.get_binding(CTRL_BACKWARD), SControl::key(0x11));

        // 5. Secondary steering sets opposite half on peer control
        let mut steer = GmWaitForVid::new(CTRL_STEER_LEFT + CTRL_SECONDARY, 501);
        let mut steer_host = VidMenuHost::new();
        steer_host.pending_input = Some(SControl::joy_axis(0, 3, CONTROL_AXIS_NEGATIVE));
        assert_eq!(steer.on_tick(16, &mut bindings, &mut steer_host), 0);
        assert_eq!(
            bindings.get_binding(CTRL_STEER_LEFT + CTRL_SECONDARY),
            SControl::joy_axis(0, 3, CONTROL_AXIS_NEGATIVE)
        );
        assert_eq!(
            bindings.get_binding(CTRL_STEER_RIGHT + CTRL_SECONDARY),
            SControl::joy_axis(0, 3, CONTROL_AXIS_POSITIVE)
        );

        // 6. Secondary clutch sets CONTROL_AXIS_PEDAL and axes_only + AIM omits NO_MOUSE_AXES
        let mut aim = GmWaitForVid::new(CTRL_AIM, 502);
        aim.axes_only = true;
        let mut aim_host = VidMenuHost::new();
        aim_host.pending_input = Some(SControl::joy_axis(1, 2, CONTROL_AXIS_POSITIVE));
        assert_eq!(aim.on_tick(16, &mut bindings, &mut aim_host), 0);
        assert_eq!(
            aim_host.last_input_query,
            Some((
                LASTINPUT_NO_KEYS
                    | LASTINPUT_NO_POVS
                    | LASTINPUT_NO_JOY_BUTTONS
                    | LASTINPUT_NO_MOUSE_BUTTONS,
                false
            ))
        );
        assert_eq!(
            bindings.get_binding(CTRL_AIM),
            SControl::joy_axis(1, 2, CONTROL_AXIS_FULL)
        );

        let mut clutch = GmWaitForVid::new(CTRL_CLUTCH + CTRL_SECONDARY, 503);
        let mut clutch_host = VidMenuHost::new();
        clutch_host.pending_input = Some(SControl::joy_axis(0, 5, CONTROL_AXIS_POSITIVE));
        assert_eq!(clutch.on_tick(16, &mut bindings, &mut clutch_host), 0);
        assert_eq!(
            bindings.get_binding(CTRL_CLUTCH + CTRL_SECONDARY),
            SControl::joy_axis(0, 5, CONTROL_AXIS_PEDAL)
        );
    }

    #[test]
    fn test_combo_box_and_combo_window() {
        let db = TextDatabase::new();
        let mut parent = make_parent(1);

        let mut cb = GmComboBoxFactory::make(
            &sample_design(140, TYPE_COMBO_BOX, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!(cb.get_dword(), u32::MAX);
        cb.set_items(Some(vec![
            GmComboBoxItem {
                text: "Low".to_owned(),
                value: 1,
            },
            GmComboBoxItem {
                text: "High".to_owned(),
                value: 2,
            },
        ]));
        assert_eq!(cb.get_dword(), 1);
        cb.set_dword(2);
        assert_eq!(cb.get_text(), Some("High"));
        let cb2 = GmComboBoxFactory::make_dup(&cb, Some(&mut parent));
        assert_eq!(cb2.base.id, 141);
        assert_eq!(cb2.items, None);
        assert_eq!(cb2.selected, None);

        let cw = GmComboWindowFactory::make(
            &sample_design(150, TYPE_COMBO_WINDOW, 0, 0),
            Some(&mut parent),
            MenuScreenScale::default(),
            &db,
        );
        assert!(cw.can_be_parent());
        let mut log = MenuDrawLog::new();
        cw.draw(0, &mut log);
        assert_eq!(
            log.commands(),
            &[
                DrawCommand::RectangleFilled {
                    x: 100.0,
                    y: 50.0,
                    sx: 200.0,
                    sy: 40.0,
                    color: 0xffaf_afff,
                    texture: Some(MenuTexture::MenuBottom),
                },
                DrawCommand::SetViewport {
                    x: 100,
                    y: 50,
                    sx: 200,
                    sy: 40,
                },
            ]
        );
        let cw2 = GmComboWindowFactory::make_dup(&cw, Some(&mut parent));
        assert_eq!(cw2.base.id, 151);
    }

    #[test]
    fn test_list_box_make_mouse_and_make_dup() {
        let db = TextDatabase::new();
        let mut parent = make_parent(1);
        let design = GmDesignStruct {
            id: 160,
            comp_type: TYPE_LIST_BOX,
            x: 10.0,
            y: 20.0,
            sx: 120.0,
            sy: 100.0,
            text_id: 0,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
        };
        let mut lb =
            GmListBoxFactory::make(&design, Some(&mut parent), MenuScreenScale::default(), &db);
        assert_eq!(lb.scroll, 0.0);
        assert_eq!(lb.scroll_max, 100.0);

        let items: Vec<GmListBoxItem> = (0..10)
            .map(|i| GmListBoxItem {
                text: format!("Row {i}"),
                unknown_4: 0,
                selected: false,
            })
            .collect();
        lb.set_items(Some(items));
        assert_eq!(lb.scroll_max, 50.0);

        // Click row 2 (y = 20 + 35 -> rel_y = 35 -> row = 35 / 15 = 2)
        assert_eq!(lb.mouse(50, 55, 0, MENUMOUSE_LEFT_PRESSED, 16), 0);
        assert!(lb.items.as_ref().unwrap()[2].selected);
        assert_eq!(lb.base.flags & COMPF_MOUSE_CAPTURE, 0);

        // Click scrollbar (x > 10 + 120 - 20 = 110) captures mouse and drags scroll
        // track = 100 - 60 = 40; numer = y - 20 - 30 = y - 50; at y = 70 -> 20/40 * 50 = 25.0
        assert_eq!(
            lb.mouse(115, 70, 0, MENUMOUSE_LEFT_PRESSED | MENUMOUSE_LEFT, 16),
            0
        );
        assert_ne!(lb.base.flags & COMPF_MOUSE_CAPTURE, 0);
        assert!((lb.scroll - 25.0).abs() < 1e-4);

        // Release clears capture
        assert_eq!(lb.mouse(115, 70, 0, MENUMOUSE_LEFT_RELEASED, 16), 0);
        assert_eq!(lb.base.flags & COMPF_MOUSE_CAPTURE, 0);

        // MakeDup resets scroll/scroll_max/items
        let lb2 = GmListBoxFactory::make_dup(&lb, Some(&mut parent));
        assert_eq!(lb2.base.id, 161);
        assert_eq!(lb2.scroll, 0.0);
        assert_eq!(lb2.scroll_max, 100.0);
        assert!(lb2.items.is_none());
    }

    #[test]
    fn test_list_cars_make_and_mouse() {
        let db = TextDatabase::new();
        let mut parent = make_parent(1);
        let design = GmDesignStruct {
            id: 170,
            comp_type: TYPE_LIST_CARS,
            x: 10.0,
            y: 100.0,
            sx: 200.0,
            sy: 140.0,
            text_id: 0,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
        };
        let mut lc = GmListCarsFactory::make(
            &design,
            Some(&mut parent),
            MenuScreenScale::new(1.0, 1.5),
            &db,
        );
        assert_eq!(lc.row_height, 30.0);
        // No items -> returns 0
        assert_eq!(lc.mouse(50, 190, 100, MENUMOUSE_LEFT_PRESSED, 16), 0);

        lc.set_items(Some(vec![
            "Bolt Ace".to_owned(),
            "Lassiter V16".to_owned(),
            "Schubert Six".to_owned(),
            "Thor 810".to_owned(),
        ]));

        // Scaled base.y = 100.0 * 1.5 = 150.0, row_height = 30.0.
        // Click at y = 150 + 30*4 + 5 = 275 -> (275 - 150 + 0)/30 - 2 = 4.166 - 2 = 2
        assert_eq!(lc.base.y, 150.0);
        assert_eq!(lc.mouse(50, 275, 0, MENUMOUSE_LEFT_PRESSED, 16), 0);
        assert_eq!(lc.target, 2);

        // Wheel delta z = -100 -> target -= -1 -> target = 3, returns id
        assert_eq!(lc.mouse(50, 275, -100, 0, 16), 170);
        assert_eq!(lc.target, 3);

        // Wheel delta z = 500 -> clamps to 0
        assert_eq!(lc.mouse(50, 275, 500, 0, 16), 170);
        assert_eq!(lc.target, 0);

        // Zero row_height guarded safely
        lc.row_height = 0.0;
        assert_eq!(lc.mouse(50, 275, 0, MENUMOUSE_LEFT_PRESSED, 16), 0);
        assert_eq!(lc.target, 0);
    }

    #[test]
    fn test_defensive_hardening_edge_cases() {
        // UTF-8 safe truncation in GM_TextEdit::SetText (multi-byte char boundary)
        let db = TextDatabase::new();
        let mut te = GmTextEditFactory::make(
            &sample_design(180, TYPE_TEXT_EDIT, 0, 0),
            None,
            MenuScreenScale::default(),
            &db,
        );
        te.set_dword(3);
        te.set_text(Some("ab\u{00e9}z")); // 'e' acute is 2 bytes: bytes 2..4
        assert_eq!(te.get_text(), "ab");

        // GM_ListBox::Mouse with zero scrollbar track height (sy == 60.0)
        let mut lb = GmListBoxFactory::make(
            &GmDesignStruct {
                id: 181,
                comp_type: TYPE_LIST_BOX,
                x: 0.0,
                y: 0.0,
                sx: 100.0,
                sy: SCROLL_BAR_WIDTH * 3.0,
                text_id: 0,
                flags: 0,
            },
            None,
            MenuScreenScale::default(),
            &db,
        );
        assert_eq!(
            lb.mouse(95, 100, 0, MENUMOUSE_LEFT_PRESSED | MENUMOUSE_LEFT, 16),
            0
        );
        assert!(lb.scroll.is_finite());
        assert_eq!(lb.scroll, lb.scroll_max);

        // GM_WaitForVid::OnTick ignores CONTROL_KEY with code == 0 and checks cross-group
        // conflicts for CTRL_INVENTORY (0x18) against car controls (>= 0x21).
        let mut bindings = ControlBindings::new();
        bindings.set_binding(CTRL_ACCELERATE, CONTROL_KEY, 0x1e, 0, CONTROL_AXIS_FULL);
        let mut wait = GmWaitForVid::new(CTRL_INVENTORY, 600);
        let mut host = VidMenuHost::new();
        host.pending_input = Some(SControl::key(0));
        assert_eq!(wait.on_tick(16, &mut bindings, &mut host), 0);
        assert!(host.opened_confirm_menu.is_none());
        assert_eq!(host.win_messages_processed, 0);

        host.pending_input = Some(SControl::key(0x1e));
        assert_eq!(wait.on_tick(16, &mut bindings, &mut host), 0);
        let (confirm, _) = host.opened_confirm_menu.expect("cross-group conflict");
        assert_eq!(confirm.other, CTRL_ACCELERATE);

        // GM_SetControlToVid::OnCreate with other < 0 does not touch component text ID
        let no_other = GmSetControlToVid::new(CTRL_INVENTORY, -1, SControl::key(0x1e));
        let mut h2 = VidMenuHost::new();
        assert_eq!(no_other.on_create(&bindings, &mut h2), 0);
        assert!(h2.control_text_ids.is_empty());
    }

    #[test]
    fn test_regression_format_c_uints_caps_and_utf8_specifiers() {
        // Huge max_buffer_size and huge width must cap to MAX_FORMAT_LEN without OOM/panic.
        let out = format_c_uints("%999999999999d", &[7], usize::MAX);
        assert_eq!(out.len(), MAX_FORMAT_LEN);
        assert!(out.ends_with('7'));

        // Width is clamped to remaining space (max_out - out.len()).
        let out2 = format_c_uints("prefix:%999999d", &[42], 16);
        assert_eq!(out2.len(), 15);
        assert!(out2.starts_with("prefix:"));
        assert!(out2.ends_with("42"));

        // Non-ASCII specifier decodes full UTF-8 char (no Latin-1 corruption) and preserves trailing text.
        assert_eq!(format_c_uints("%é world %u", &[5], 64), "%é world 5");
        assert_eq!(format_c_uints("A%😀B%d", &[9], 64), "A%😀B9");
        assert_eq!(format_c_uints("%é", &[], 3), "%");
    }

    #[test]
    fn test_regression_edit_num_mouse_unsigned_high_bit_values() {
        let db = TextDatabase::new();
        let mut ed = GmEditNumFactory::make(
            &sample_design(190, TYPE_EDIT_NUM, 0, 0),
            None,
            MenuScreenScale::default(),
            &db,
        );
        // Values above i32::MAX must widen as unsigned i64 without sign-extension corruption.
        let min_u = 0x8000_0000u32;
        let max_u = u32::MAX;
        ed.set_range_dword(min_u, max_u);
        ed.set_dword(min_u + 5);

        // Wheel down by 2 detents -> min_u + 3 (not clamped to 0 via negative i32 sign-extension).
        assert_eq!(ed.mouse(150, 60, -2 * WHEEL_DELTA, 0, 16), 190);
        assert_eq!(ed.value, min_u + 3);

        // Wheel down past min_u clamps cleanly to min_u.
        assert_eq!(ed.mouse(150, 60, -10 * WHEEL_DELTA, 0, 16), 190);
        assert_eq!(ed.value, min_u);

        // Wheel up past max_u (u32::MAX) clamps cleanly to u32::MAX without wrapping.
        ed.set_dword(u32::MAX - 1);
        assert_eq!(ed.mouse(150, 60, 5 * WHEEL_DELTA, 0, 16), 190);
        assert_eq!(ed.value, u32::MAX);
    }

    #[test]
    fn test_regression_non_finite_scale_position_products_sanitized() {
        let db = TextDatabase::new();
        let huge_scale = MenuScreenScale::new(f32::MAX, f32::MAX);
        let design = GmDesignStruct {
            id: 195,
            comp_type: TYPE_LIST_CARS,
            x: 100.0,
            y: 100.0,
            sx: 100.0,
            sy: 100.0,
            text_id: 0,
            flags: COMPF_VISIBLE,
        };
        let lc = GmListCarsFactory::make(&design, None, huge_scale, &db);
        assert_eq!(lc.base.x, 0.0);
        assert_eq!(lc.base.y, 0.0);
        assert_eq!(lc.base.sx, 0.0);
        assert_eq!(lc.base.sy, 0.0);
        assert_eq!(lc.row_height, 0.0);
    }
}
