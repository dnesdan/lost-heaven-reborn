#![forbid(unsafe_code)]
//! Remaining Game.exe Racing Championship & UI Part A (`game/ui/g_m_comps.h`) - ported from mafia-re.
//!
//! Covers menu component factories (`G_Factory<T>::Make` / `MakeDup`) and component methods
//! (`GM_WindowScroll::Tick`, `GM_EditNum::~GM_EditNum`, `GM_StaticTextTime::SetDword`,
//! `GM_Orezavac::Draw`, `GM_RectangleTexture` destructors, `GM_ProgressBar::Draw`, and
//! `GM_MenuItemNum::Draw` / `Mouse`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Component, draw, input, and layout constants (g_m_comps.h, g_menu.h, g_indicators.h)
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

pub const DIK_RETURN: u32 = 0x1c;
pub const DIK_MINUS: u32 = 0x0c;
pub const DIK_EQUALS: u32 = 0x0d;
pub const DIK_SPACE: u32 = 0x39;
pub const DIK_SUBTRACT: u32 = 0x4a;
pub const DIK_ADD: u32 = 0x4e;
pub const DIK_NUMPADENTER: u32 = 0x9c;
pub const DIK_UP: u32 = 0xc8;
pub const DIK_DOWN: u32 = 0xd0;

pub const WHEEL_DELTA: i32 = 120;
pub const WINDOW_TITLE_HEIGHT: f32 = 40.0;
pub const SCROLL_BAR_WIDTH: f32 = 20.0;

pub const STATICTEXTMEM_SIZE: usize = 0x100;
pub const STATICTEXTNUM_SIZE: usize = 0x20;
pub const MENUITEMNUM_SIZE: usize = 0x40;

pub const DESIGN_STRUCT_SIZE: usize = 0x20;
pub const MAX_DESIGN_ITEMS: usize = 4096;
pub const MAX_CHILDREN: usize = 4096;
pub const MAX_FORMAT_LEN: usize = 1024;
pub const MAX_DRAW_COMMANDS: usize = 4096;

pub const TYPE_COMP: u32 = u32::from_be_bytes(*b"comp");
pub const TYPE_NAHRADA: u32 = u32::from_be_bytes(*b"xxxx");
pub const TYPE_UPUP: u32 = u32::from_be_bytes(*b"upup");
pub const TYPE_WINDOW: u32 = u32::from_be_bytes(*b"wind");
pub const TYPE_WINDOW_CLEAN: u32 = u32::from_be_bytes(*b"winc");
pub const TYPE_WINDOW_SCROLL: u32 = u32::from_be_bytes(*b"wins");
pub const TYPE_STATIC_TEXT: u32 = u32::from_be_bytes(*b"stxt");
pub const TYPE_STATIC_TEXT_MEM: u32 = u32::from_be_bytes(*b"mtxt");
pub const TYPE_STATIC_TEXT_NUM: u32 = u32::from_be_bytes(*b"ntxt");
pub const TYPE_STATIC_TEXT_TIME: u32 = u32::from_be_bytes(*b"htxt");
pub const TYPE_LINE: u32 = u32::from_be_bytes(*b"line");
pub const TYPE_RECTANGLE: u32 = u32::from_be_bytes(*b"rect");
pub const TYPE_OREZAVAC: u32 = u32::from_be_bytes(*b"orez");
pub const TYPE_RECTANGLE_TEXTURE: u32 = u32::from_be_bytes(*b"rctt");
pub const TYPE_PROGRESS_BAR: u32 = u32::from_be_bytes(*b"pbar");
pub const TYPE_MENU_ITEM: u32 = u32::from_be_bytes(*b"item");
pub const TYPE_MENU_ITEM_MEM: u32 = u32::from_be_bytes(*b"itmm");
pub const TYPE_MENU_ITEM_NUM: u32 = u32::from_be_bytes(*b"iten");
pub const TYPE_EDIT_NUM: u32 = u32::from_be_bytes(*b"edin");

const ACTIVE_CHILD_MASK: u32 = COMPF_ACTIVE | COMPF_ACTIVATABLE | COMPF_VISIBLE | COMPF_ENABLED;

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
fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

/// Safe bounded C `_snprintf`-style formatter for integer arguments (`%d`, `%i`, `%u`, `%x`, `%X`,
/// optional width/zero-pad/left-align, and `%%`). Caps output to
/// `(max_buffer_size - 1).min(MAX_FORMAT_LEN)` bytes (matching NUL-terminated fixed C buffers such
/// as `STATICTEXTNUM_SIZE` and `MENUITEMNUM_SIZE`).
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
            i += 1;
            while i < bytes.len() && bytes[i] != b'%' {
                i += 1;
            }
            if let Ok(chunk) = std::str::from_utf8(&bytes[start..i]) {
                push_truncated(&mut out, chunk, max_out);
            }
            continue;
        }

        i += 1; // skip '%'
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'%' {
            push_truncated(&mut out, "%", max_out);
            i += 1;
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
            i += 1;
        }

        let remaining = max_out.saturating_sub(out.len());
        let mut width: usize = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            let digit = (bytes[i] - b'0') as usize;
            width = width
                .saturating_mul(10)
                .saturating_add(digit)
                .min(remaining);
            i += 1;
        }

        // Skip optional precision (e.g., %.2d) and length modifiers ('l', 'h')
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        while i < bytes.len() && matches!(bytes[i], b'l' | b'h') {
            i += 1;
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
                let mut s = String::with_capacity(2);
                s.push('%');
                s.push(other as char);
                s
            }
        };
        push_truncated(&mut out, &formatted, max_out);
    }

    out
}

fn pad_number(sign: &str, digits: &str, width: usize, left_align: bool, zero_pad: bool) -> String {
    let width = width.min(MAX_FORMAT_LEN);
    let total = sign.len().saturating_add(digits.len());
    if width <= total {
        let mut s = String::with_capacity(total);
        s.push_str(sign);
        s.push_str(digits);
        return s;
    }
    let pad_len = width - total;
    let mut s = String::with_capacity(width);
    if left_align {
        s.push_str(sign);
        s.push_str(digits);
        for _ in 0..pad_len {
            s.push(' ');
        }
    } else if zero_pad {
        s.push_str(sign);
        for _ in 0..pad_len {
            s.push('0');
        }
        s.push_str(digits);
    } else {
        for _ in 0..pad_len {
            s.push(' ');
        }
        s.push_str(sign);
        s.push_str(digits);
    }
    s
}

fn push_truncated(dst: &mut String, src: &str, max_bytes: usize) {
    let remaining = max_bytes.saturating_sub(dst.len());
    if remaining == 0 {
        return;
    }
    if src.len() <= remaining {
        dst.push_str(src);
    } else {
        let mut end = remaining;
        while end > 0 && !src.is_char_boundary(end) {
            end -= 1;
        }
        dst.push_str(&src[..end]);
    }
}

// ---------------------------------------------------------------------------
// Core menu definitions, text database, texture handles, and draw context
// ---------------------------------------------------------------------------

/// Screen scale factor (`GM_Menu::menuScreenScale`, relative to 800x600).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenScale {
    pub x: f32,
    pub y: f32,
}

impl Default for ScreenScale {
    fn default() -> Self {
        Self { x: 1.0, y: 1.0 }
    }
}

impl ScreenScale {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }.sanitize()
    }

    pub fn sanitize(self) -> Self {
        Self {
            x: if self.x.is_finite() { self.x } else { 1.0 },
            y: if self.y.is_finite() { self.y } else { 1.0 },
        }
    }
}

/// Binary menu component definition (`GM_DesignStruct`, 0x20 bytes in `tables\menu\*.mnu`).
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
    /// Parses a single 32-byte little-endian `GM_DesignStruct`, rejecting non-finite floats.
    pub fn from_le_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < DESIGN_STRUCT_SIZE {
            return None;
        }
        let id = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let comp_type = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        let x = f32::from_le_bytes([data[8], data[9], data[10], data[11]]);
        let y = f32::from_le_bytes([data[12], data[13], data[14], data[15]]);
        let sx = f32::from_le_bytes([data[16], data[17], data[18], data[19]]);
        let sy = f32::from_le_bytes([data[20], data[21], data[22], data[23]]);
        let text_id = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
        let flags = u32::from_le_bytes([data[28], data[29], data[30], data[31]]);
        if !x.is_finite() || !y.is_finite() || !sx.is_finite() || !sy.is_finite() {
            return None;
        }
        Some(Self {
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

    /// Parses `count` contiguous design items with pre-checked byte bounds, cap, and atomic staging.
    pub fn parse_batch(data: &[u8], count: usize) -> Option<Vec<Self>> {
        if count > MAX_DESIGN_ITEMS {
            return None;
        }
        let needed = count.checked_mul(DESIGN_STRUCT_SIZE)?;
        if data.len() < needed {
            return None;
        }
        let mut staged = Vec::new();
        staged.try_reserve_exact(count).ok()?;
        for idx in 0..count {
            let offset = idx * DESIGN_STRUCT_SIZE;
            staged.push(Self::from_le_bytes(
                &data[offset..offset + DESIGN_STRUCT_SIZE],
            )?);
        }
        Some(staged)
    }
}

/// Text database lookup (`textDatabase.GetText(id)`).
#[derive(Debug, Clone, Default)]
pub struct TextDatabase {
    entries: BTreeMap<u32, String>,
}

impl TextDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, id: u32, text: impl Into<String>) {
        if id != 0 {
            self.entries.insert(id, text.into());
        }
    }

    pub fn get_text(&self, id: u32) -> Option<&str> {
        if id == 0 {
            return None;
        }
        self.entries.get(&id).map(String::as_str)
    }
}

/// Context passed into component factories (`GM_Menu::menuScreenScale` and `textDatabase`).
#[derive(Debug, Clone, Copy)]
pub struct GmFactoryContext<'a> {
    pub scale: ScreenScale,
    pub text_db: &'a TextDatabase,
}

impl<'a> GmFactoryContext<'a> {
    pub fn new(scale: ScreenScale, text_db: &'a TextDatabase) -> Self {
        Self {
            scale: scale.sanitize(),
            text_db,
        }
    }
}

/// Reference-counted texture resource backing `GM_RectangleTexture` (`ITexture`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureResource {
    pub id: u32,
    pub name: String,
    pub ref_count: u32,
    pub release_calls: u32,
}

/// Safe handle to an `ITexture` whose `release()` mirrors `texture->Release()`.
#[derive(Debug, Clone)]
pub struct TextureHandle {
    inner: Rc<RefCell<TextureResource>>,
}

impl TextureHandle {
    pub fn new(id: u32, name: impl Into<String>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(TextureResource {
                id,
                name: name.into(),
                ref_count: 1,
                release_calls: 0,
            })),
        }
    }

    pub fn id(&self) -> u32 {
        self.inner.borrow().id
    }

    pub fn name(&self) -> String {
        self.inner.borrow().name.clone()
    }

    pub fn ref_count(&self) -> u32 {
        self.inner.borrow().ref_count
    }

    pub fn release_calls(&self) -> u32 {
        self.inner.borrow().release_calls
    }

    pub fn release(&self) -> u32 {
        let mut res = self.inner.borrow_mut();
        res.release_calls = res.release_calls.saturating_add(1);
        res.ref_count = res.ref_count.saturating_sub(1);
        res.ref_count
    }
}

/// Recorded UI rendering commands matching `g_menu.cpp` and `G_IndicatorsClass::OutText*`.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
    SetViewport {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        use_zbuffer: bool,
    },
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
        texture_id: Option<u32>,
    },
    RectangleProgress {
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        part: f32,
        texture_id: Option<u32>,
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
}

/// Render target / command sink for component `Draw` calls.
#[derive(Debug, Clone)]
pub struct UiDrawContext {
    pub screen_sx: i32,
    pub screen_sy: i32,
    pub scale: ScreenScale,
    pub texture_menu_top: Option<u32>,
    pub texture_menu_bottom: Option<u32>,
    pub texture_progress: Option<u32>,
    pub commands: Vec<DrawCommand>,
}

impl Default for UiDrawContext {
    fn default() -> Self {
        Self {
            screen_sx: 800,
            screen_sy: 600,
            scale: ScreenScale::default(),
            texture_menu_top: Some(1),
            texture_menu_bottom: Some(2),
            texture_progress: Some(3),
            commands: Vec::new(),
        }
    }
}

impl UiDrawContext {
    pub fn new(screen_sx: i32, screen_sy: i32) -> Self {
        let sx = screen_sx.max(0);
        let sy = screen_sy.max(0);
        Self {
            screen_sx: sx,
            screen_sy: sy,
            scale: ScreenScale::new(sx as f32 / 800.0, sy as f32 / 600.0),
            ..Self::default()
        }
    }

    fn push_cmd(&mut self, cmd: DrawCommand) {
        if self.commands.len() < MAX_DRAW_COMMANDS {
            self.commands.push(cmd);
        }
    }

    /// Faithfully matches `SetViewport(int x, int y, int sx, int sy)` (`g_menu.cpp:504`),
    /// clamping origin to `[0, screen_*]` and dimensions to `[0, screen_* - origin]`.
    pub fn set_viewport(&mut self, x: i32, y: i32, sx: i32, sy: i32) {
        let screen_sx = self.screen_sx.max(0);
        let screen_sy = self.screen_sy.max(0);
        let vx = x.clamp(0, screen_sx);
        let vy = y.clamp(0, screen_sy);
        let max_w = screen_sx.saturating_sub(vx);
        let max_h = screen_sy.saturating_sub(vy);
        let vw = sx.clamp(0, max_w);
        let vh = sy.clamp(0, max_h);
        self.push_cmd(DrawCommand::SetViewport {
            x: vx,
            y: vy,
            width: vw,
            height: vh,
            use_zbuffer: false,
        });
    }

    pub fn line(&mut self, x: f32, y: f32, sx: f32, sy: f32, color: u32) {
        self.push_cmd(DrawCommand::Line {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
            color,
        });
    }

    pub fn rectangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, color: u32) {
        self.push_cmd(DrawCommand::Rectangle {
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
        texture_id: Option<u32>,
    ) {
        self.push_cmd(DrawCommand::RectangleFilled {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
            color,
            texture_id,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rectangle_progress(
        &mut self,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        part: f32,
        texture_id: Option<u32>,
    ) {
        self.push_cmd(DrawCommand::RectangleProgress {
            x: finite_or_zero(x),
            y: finite_or_zero(y),
            sx: finite_or_zero(sx),
            sy: finite_or_zero(sy),
            color,
            part: finite_or_zero(part),
            texture_id,
        });
    }

    pub fn triangle(&mut self, x: f32, y: f32, sx: f32, sy: f32, direction: u32, color: u32) {
        self.push_cmd(DrawCommand::Triangle {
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
        self.push_cmd(DrawCommand::OutText {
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

    #[allow(clippy::too_many_arguments)]
    pub fn out_text_multiline(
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
        self.push_cmd(DrawCommand::OutTextMultiLine {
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
}

// ---------------------------------------------------------------------------
// Base component (`GM_Component`, g_m_comps.h:50 & g_menu.cpp:606-698)
// ---------------------------------------------------------------------------

/// Child entry stored in a parent's `children` list (ordered by `InsertComponent` /
/// `InsertComponentAfter`).
#[derive(Debug, Clone, PartialEq)]
pub struct ChildEntry {
    pub id: u32,
    pub flags: u32,
    pub rel_x: f32,
    pub rel_y: f32,
    pub sx: f32,
    pub sy: f32,
}

/// Base menu component (`GM_Component`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmComponent {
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
    pub children: Vec<ChildEntry>,
}

impl GmComponent {
    /// `GM_Component(GM_DesignStruct *design, GM_Component *parent)` (`g_menu.cpp:606`).
    pub fn from_design(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> Self {
        Self::from_design_with_extra_flags(design, parent, ctx, 0)
    }

    /// Helper used by subclasses whose design constructors OR extra bits into `flags`
    /// (so the parent's registered child entry observes the final `flags` just like the
    /// C++ pointer-based child list).
    fn from_design_with_extra_flags(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
        extra_flags: u32,
    ) -> Self {
        let scale = ctx.scale.sanitize();
        let x = finite_or_zero(finite_or_zero(design.x) * scale.x);
        let y = finite_or_zero(finite_or_zero(design.y) * scale.y);
        let sx = finite_or_zero(finite_or_zero(design.sx) * scale.x);
        let sy = finite_or_zero(finite_or_zero(design.sy) * scale.y);
        let text = if design.text_id != 0 {
            ctx.text_db.get_text(design.text_id).map(str::to_owned)
        } else {
            None
        };
        let flags = design.flags | extra_flags;
        let parent_id = parent.as_ref().map(|p| p.id);
        let comp = Self {
            id: design.id,
            flags,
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
        };
        if let Some(p) = parent {
            p.insert_component(comp.to_child_entry());
        }
        comp
    }

    /// `GM_Component(GM_Component *component)` (`g_menu.cpp:626`).
    ///
    /// Copies geometry and text, increments `id` by 1, clears `COMPF_ACTIVE`, and inserts
    /// the duplicate immediately after `src` in `parent.children` when `parent` is provided.
    pub fn duplicate(src: &GmComponent, parent: Option<&mut GmComponent>) -> Self {
        let parent_id = parent.as_ref().map(|p| p.id).or(src.parent_id);
        let comp = Self {
            id: src.id.wrapping_add(1),
            flags: src.flags & !COMPF_ACTIVE,
            text_id: src.text_id,
            text: src.text.clone(),
            x: finite_or_zero(src.x),
            y: finite_or_zero(src.y),
            sx: finite_or_zero(src.sx),
            sy: finite_or_zero(src.sy),
            rel_x: finite_or_zero(src.rel_x),
            rel_y: finite_or_zero(src.rel_y),
            parent_id,
            children: Vec::new(),
        };
        if let Some(p) = parent {
            p.insert_component_after(comp.to_child_entry(), src.id);
        }
        comp
    }

    pub fn to_child_entry(&self) -> ChildEntry {
        ChildEntry {
            id: self.id,
            flags: self.flags,
            rel_x: self.rel_x,
            rel_y: self.rel_y,
            sx: self.sx,
            sy: self.sy,
        }
    }

    /// `GM_Component::InsertComponent` (`g_menu.cpp:682`).
    pub fn insert_component(&mut self, child: ChildEntry) {
        if self.children.len() < MAX_CHILDREN {
            self.children.push(child);
        }
    }

    /// `GM_Component::InsertComponentAfter` (`g_menu.cpp:688`).
    pub fn insert_component_after(&mut self, child: ChildEntry, after_id: u32) {
        if self.children.len() >= MAX_CHILDREN {
            return;
        }
        if let Some(pos) = self.children.iter().position(|c| c.id == after_id) {
            self.children.insert(pos + 1, child);
        } else {
            self.children.push(child);
        }
    }

    pub fn get_type(&self) -> u32 {
        TYPE_COMP
    }

    pub fn get_client_origin(&self) -> (f32, f32) {
        (self.x, self.y)
    }

    pub fn is_over_client_area(&self, px: f32, py: f32) -> bool {
        if !px.is_finite() || !py.is_finite() {
            return false;
        }
        let bx = finite_or_zero(self.x);
        let by = finite_or_zero(self.y);
        let sx = finite_or_zero(self.sx);
        let sy = finite_or_zero(self.sy);
        let lx = px - bx;
        let ly = py - by;
        lx >= 0.0 && lx <= sx && ly >= 0.0 && ly <= sy
    }
}

/// Factory for `GM_Component` (`G_Factory<GM_Component>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmComponentFactory;

impl GmComponentFactory {
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmComponent {
        GmComponent::from_design(design, parent, ctx)
    }

    /// `G_Factory<GM_Component>::MakeDup` (Game.exe RVA `0x1d9160`).
    pub fn make_dup(src: &GmComponent, parent: Option<&mut GmComponent>) -> GmComponent {
        GmComponent::duplicate(src, parent)
    }
}

// ---------------------------------------------------------------------------
// GM_Nahrada ('xxxx', g_m_comps.h:196)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmNahrada {
    pub base: GmComponent,
}

impl GmNahrada {
    pub fn get_type(&self) -> u32 {
        TYPE_NAHRADA
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }

    pub fn get_client_origin(&self, parent_origin: Option<(f32, f32)>) -> (f32, f32) {
        parent_origin.unwrap_or((self.base.x, self.base.y))
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        ctx.rectangle(
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            0x7f00_ff7f,
        );
        if let Some(text) = self.base.text.as_deref() {
            ctx.out_text(
                text,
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
}

/// Factory for `GM_Nahrada` (`G_Factory<GM_Nahrada>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmNahradaFactory;

impl GmNahradaFactory {
    /// `G_Factory<GM_Nahrada>::Make` (Game.exe RVA `0x1d91c0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmNahrada {
        GmNahrada {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_Nahrada>::MakeDup` (Game.exe RVA `0x1d9370`).
    pub fn make_dup(src: &GmNahrada, parent: Option<&mut GmComponent>) -> GmNahrada {
        GmNahrada {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_UpUp ('upup', g_m_comps.h:222)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmUpUp {
    pub base: GmComponent,
}

impl GmUpUp {
    pub fn get_type(&self) -> u32 {
        TYPE_UPUP
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        ctx.set_viewport(0, 0, ctx.screen_sx, ctx.screen_sy);
    }
}

/// Factory for `GM_UpUp` (`G_Factory<GM_UpUp>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmUpUpFactory;

impl GmUpUpFactory {
    /// `G_Factory<GM_UpUp>::Make` (Game.exe RVA `0x1d93d0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmUpUp {
        GmUpUp {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_UpUp>::MakeDup` (Game.exe RVA `0x1d9470`).
    pub fn make_dup(src: &GmUpUp, parent: Option<&mut GmComponent>) -> GmUpUp {
        GmUpUp {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_Window ('wind', g_m_comps.h:238)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmWindow {
    pub base: GmComponent,
}

impl GmWindow {
    pub fn get_type(&self) -> u32 {
        TYPE_WINDOW
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }

    pub fn get_client_origin(&self, scale: ScreenScale) -> (f32, f32) {
        let s = scale.sanitize();
        let title_sy = finite_or_zero(s.y * WINDOW_TITLE_HEIGHT);
        let x = finite_or_zero(self.base.x);
        let y = finite_or_zero(title_sy + finite_or_zero(self.base.y));
        (x, y)
    }

    pub fn draw(&self, draw_flags: u32, ctx: &mut UiDrawContext) {
        ctx.set_viewport(0, 0, ctx.screen_sx, ctx.screen_sy);
        let title_sy = finite_or_zero(ctx.scale.sanitize().y * WINDOW_TITLE_HEIGHT);
        let text_sy = finite_or_zero(((title_sy as f64) * 0.8) as f32);
        let text_dy = finite_or_zero(((title_sy as f64) * 0.1) as f32);
        let x = finite_or_zero(self.base.x);
        let y = finite_or_zero(self.base.y);
        let sx = finite_or_zero(self.base.sx);
        let sy = finite_or_zero(self.base.sy);
        let active_enabled =
            (draw_flags & COMPF_ENABLED) != 0 && (draw_flags & MENUDRAW_ACTIVE_MENU) != 0;
        let (bottom_col, top_col, text_col) = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            if active_enabled {
                (0x7f00_0000, 0x7fff_ffff, 0xffff_ffff)
            } else {
                (0x7f7f_7f7f, 0x7f7f_7f7f, 0xff7f_7f7f)
            }
        } else if active_enabled {
            (0xffff_ffff, 0xffff_ffff, 0xffff_ffff)
        } else {
            (0xff7f_7f7f, 0xff7f_7f7f, 0xff7f_7f7f)
        };
        let align = if (self.base.flags & COMPF_TEXT_CENTER) != 0 {
            OUTTEXT_CENTER
        } else {
            OUTTEXT_INDENT
        };
        ctx.rectangle_filled(
            x,
            y + title_sy - 1.0,
            sx,
            sy - title_sy,
            bottom_col,
            ctx.texture_menu_bottom,
        );
        ctx.rectangle_filled(x, y, sx, title_sy, top_col, ctx.texture_menu_top);
        if let Some(title) = self.base.text.as_deref() {
            ctx.out_text(title, x, y + text_dy, sx, text_sy, text_col, align, 2);
        }
    }
}

/// Factory for `GM_Window` (`G_Factory<GM_Window>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmWindowFactory;

impl GmWindowFactory {
    /// `G_Factory<GM_Window>::Make` (Game.exe RVA `0x1d94d0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmWindow {
        GmWindow {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_Window>::MakeDup` (Game.exe RVA `0x1d9840`).
    pub fn make_dup(src: &GmWindow, parent: Option<&mut GmComponent>) -> GmWindow {
        GmWindow {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_WindowClean ('winc', g_m_comps.h:300)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmWindowClean {
    pub base: GmComponent,
}

impl GmWindowClean {
    pub fn get_type(&self) -> u32 {
        TYPE_WINDOW_CLEAN
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }
}

/// Factory for `GM_WindowClean` (`G_Factory<GM_WindowClean>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmWindowCleanFactory;

impl GmWindowCleanFactory {
    /// `G_Factory<GM_WindowClean>::Make` (Game.exe RVA `0x1d98a0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmWindowClean {
        GmWindowClean {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_WindowClean>::MakeDup` (Game.exe RVA `0x1d9920`).
    pub fn make_dup(src: &GmWindowClean, parent: Option<&mut GmComponent>) -> GmWindowClean {
        GmWindowClean {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_WindowScroll ('wins', g_m_comps.h:324)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmWindowScroll {
    pub base: GmComponent,
    pub scroll_max: f32,
    pub scroll: f32,
    pub scroll_shown: f32,
    pub bar_width: f32,
}

impl GmWindowScroll {
    pub fn get_type(&self) -> u32 {
        TYPE_WINDOW_SCROLL
    }

    pub fn can_be_parent(&self) -> bool {
        true
    }

    pub fn get_client_origin(&self) -> (f32, f32) {
        let x = finite_or_zero(self.base.x);
        let y = finite_or_zero(finite_or_zero(self.base.y) - finite_or_zero(self.scroll_shown));
        (x, y)
    }

    pub fn is_over_active(&self, px: f32, py: f32) -> bool {
        if !px.is_finite() || !py.is_finite() {
            return false;
        }
        let bx = finite_or_zero(self.base.x);
        let by = finite_or_zero(self.base.y);
        let sx = finite_or_zero(self.base.sx);
        let sy = finite_or_zero(self.base.sy);
        let bar_w = finite_or_zero(self.bar_width);
        let bar_x = finite_or_zero(bx + sx - bar_w);
        let lx = px - bar_x;
        let ly = py - by;
        lx >= 0.0 && lx <= bar_w && ly >= 0.0 && ly <= sy
    }

    pub fn set_float(&mut self, value: f32) {
        let mut s = finite_or_zero(value);
        if s < 0.0 {
            s = 0.0;
        }
        let max = finite_or_zero(self.scroll_max).max(0.0);
        if s > max {
            s = max;
        }
        self.scroll = s;
    }

    pub fn set_range_float(&mut self, _min: f32, max: f32) {
        self.scroll_max = finite_or_zero(max).max(0.0);
        self.set_float(self.scroll);
        self.scroll_shown = self.scroll;
    }

    pub fn get_float(&self) -> f32 {
        self.scroll
    }

    pub fn get_range_float(&self) -> (f32, f32) {
        (0.0, self.scroll_max)
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        let bx = finite_or_zero(self.base.x);
        let by = finite_or_zero(self.base.y);
        let sx = finite_or_zero(self.base.sx);
        let sy = finite_or_zero(self.base.sy);
        let bar_w = finite_or_zero(self.bar_width);
        let scroll_shown = finite_or_zero(self.scroll_shown);
        let thumb_y = if self.scroll_max > 5.0 && self.scroll_max.is_finite() {
            finite_or_zero((scroll_shown / self.scroll_max) * (sy - bar_w * 3.0))
        } else {
            0.0
        };
        let color = if (self.base.flags & COMPF_ACTIVE) != 0 {
            0xffff_0000
        } else {
            0xff7f_7f7f
        };
        let bar_x = finite_or_zero(bx + sx - bar_w);
        ctx.rectangle_filled(bar_x, by + thumb_y + bar_w, bar_w, bar_w, 0xff7f_7f7f, None);
        ctx.rectangle(bar_x, by, bar_w, sy, 0xff00_0000);
        ctx.rectangle(bar_x, by + bar_w, bar_w, sy - 2.0 * bar_w, 0xff00_0000);
        ctx.triangle(
            bx + sx - bar_w * 0.75,
            by + bar_w * 0.25,
            bar_w * 0.5,
            bar_w * 0.5,
            TRIANGLE_UP,
            color,
        );
        ctx.triangle(
            bx + sx - bar_w * 0.75,
            by + sy - bar_w * 0.75,
            bar_w * 0.5,
            bar_w * 0.5,
            TRIANGLE_DOWN,
            color,
        );
        ctx.set_viewport(
            finite_to_i32(bx + 1.0),
            finite_to_i32(by + 1.0),
            finite_to_i32(sx - bar_w - 2.0),
            finite_to_i32(sy - 2.0),
        );
    }

    /// `GM_WindowScroll::Tick` (Game.exe RVA `0x1d9d30`, `g_m_comps.h:405`).
    ///
    /// Moves `scroll_shown` toward `scroll` at 1 pixel per millisecond, then adjusts `scroll`
    /// so the first active, activatable, visible, and enabled child stays inside the window.
    pub fn tick(&mut self, time: u32) {
        self.scroll = finite_or_zero(self.scroll);
        self.scroll_shown = finite_or_zero(self.scroll_shown);
        let step = time as f32;
        if self.scroll > self.scroll_shown {
            self.scroll_shown += step;
            if self.scroll_shown > self.scroll {
                self.scroll_shown = self.scroll;
            }
        } else {
            self.scroll_shown -= step;
            if self.scroll_shown < self.scroll {
                self.scroll_shown = self.scroll;
            }
        }

        let active = self
            .base
            .children
            .iter()
            .take(MAX_CHILDREN)
            .find(|child| (child.flags & ACTIVE_CHILD_MASK) == ACTIVE_CHILD_MASK)
            .cloned();

        if let Some(child) = active {
            if child.rel_y.is_finite() && child.rel_y < self.scroll {
                self.set_float(child.rel_y);
            }
            if child.rel_y.is_finite()
                && child.sy.is_finite()
                && self.base.sy.is_finite()
                && (child.rel_y + child.sy > self.base.sy + self.scroll)
            {
                self.set_float(child.rel_y + child.sy - self.base.sy);
            }
        }
    }

    pub fn mouse(&mut self, _x: i32, y: i32, _z: i32, buttons: u32, time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT) != 0 {
            let by = finite_or_zero(self.base.y);
            let sy = finite_or_zero(self.base.sy);
            let bar_w = finite_or_zero(self.bar_width);
            let mouse_y = finite_or_zero((y as f32) - by);
            if mouse_y < bar_w {
                self.scroll = finite_or_zero(finite_or_zero(self.scroll) - (time as f32)).max(0.0);
                self.scroll_shown = self.scroll;
            } else if mouse_y > finite_or_zero(sy - bar_w) {
                let max = finite_or_zero(self.scroll_max).max(0.0);
                self.scroll = finite_or_zero(finite_or_zero(self.scroll) + (time as f32)).min(max);
                self.scroll_shown = self.scroll;
            } else {
                let track = sy - bar_w * 3.0;
                if track.is_finite() && track.abs() > f32::EPSILON {
                    let raw = (mouse_y - bar_w * 1.5) / track * finite_or_zero(self.scroll_max);
                    self.set_float(raw);
                    self.scroll_shown = self.scroll;
                }
            }
        }
        0
    }

    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        let bar_w = finite_or_zero(self.bar_width);
        if key == DIK_UP {
            self.scroll = finite_or_zero(self.scroll) - bar_w;
        }
        if key == DIK_DOWN {
            self.scroll = finite_or_zero(self.scroll) + bar_w;
        }
        self.set_float(self.scroll);
        self.scroll_shown = self.scroll;
        0
    }
}

/// Factory for `GM_WindowScroll` (`G_Factory<GM_WindowScroll>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmWindowScrollFactory;

impl GmWindowScrollFactory {
    /// `G_Factory<GM_WindowScroll>::Make` (Game.exe RVA `0x1d9980`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmWindowScroll {
        let scale = ctx.scale.sanitize();
        GmWindowScroll {
            base: GmComponent::from_design_with_extra_flags(
                design,
                parent,
                ctx,
                COMPF_ACTIVATABLE | COMPF_MOUSE_CAPTURE,
            ),
            scroll_max: 100.0,
            scroll: 0.0,
            scroll_shown: 0.0,
            bar_width: finite_or_zero(scale.x * SCROLL_BAR_WIDTH),
        }
    }

    /// `G_Factory<GM_WindowScroll>::MakeDup` (Game.exe RVA `0x1d9f90`).
    pub fn make_dup(
        src: &GmWindowScroll,
        parent: Option<&mut GmComponent>,
        scale: ScreenScale,
    ) -> GmWindowScroll {
        let s = scale.sanitize();
        GmWindowScroll {
            base: GmComponent::duplicate(&src.base, parent),
            scroll_max: 100.0,
            scroll: 0.0,
            scroll_shown: 0.0,
            bar_width: finite_or_zero(s.x * SCROLL_BAR_WIDTH),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_EditNum ('edin', g_m_comps.h:1892)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmEditNum {
    pub base: GmComponent,
    pub min_value: u32,
    pub max_value: u32,
    pub value: u32,
    pub buffer: String,
}

impl GmEditNum {
    pub fn new(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> Self {
        let base =
            GmComponent::from_design_with_extra_flags(design, parent, ctx, COMPF_ACTIVATABLE);
        let value = 0u32;
        Self {
            base,
            min_value: 0,
            max_value: 99,
            value,
            buffer: format_c_uints("%d", &[value], MENUITEMNUM_SIZE),
        }
    }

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

    /// `GM_EditNum::~GM_EditNum` (Game.exe RVA `0x1d9f60`).
    ///
    /// Releases child links and owned state (VC6 COMDAT-folded base `GM_Component`
    /// destructor cleaning up `std::vector<GM_Component *> children`).
    pub fn destroy(&mut self) -> usize {
        let released_children = self.base.children.len();
        self.base.children.clear();
        self.base.parent_id = None;
        self.base.text = None;
        self.buffer.clear();
        released_children
    }
}

impl Drop for GmEditNum {
    fn drop(&mut self) {
        let _ = self.destroy();
    }
}

// ---------------------------------------------------------------------------
// Static text color helper shared by GM_StaticText*
// ---------------------------------------------------------------------------

#[inline]
fn static_text_color(flags: u32) -> u32 {
    if (flags & COMPF_ALTERNATE_STYLE) != 0 {
        if (flags & COMPF_ALTERNATE_COLOR) != 0 {
            0xff00_0000
        } else {
            0xffff_ff00
        }
    } else if (flags & COMPF_ALTERNATE_COLOR) != 0 {
        0xffff_ffff
    } else {
        0xff7f_7f7f
    }
}

#[inline]
fn static_text_align(flags: u32) -> u32 {
    if (flags & COMPF_TEXT_CENTER) != 0 {
        OUTTEXT_CENTER
    } else if (flags & COMPF_TEXT_RIGHT) != 0 {
        OUTTEXT_RIGHT
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// GM_StaticText ('stxt', g_m_comps.h:498)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticText {
    pub base: GmComponent,
}

impl GmStaticText {
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        if let Some(text) = self.base.text.as_deref() {
            ctx.out_text_multiline(
                text,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                static_text_color(self.base.flags),
                static_text_align(self.base.flags),
                self.base.flags & COMPF_FONT,
            );
        }
    }
}

/// Factory for `GM_StaticText` (`G_Factory<GM_StaticText>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmStaticTextFactory;

impl GmStaticTextFactory {
    /// `G_Factory<GM_StaticText>::Make` (Game.exe RVA `0x1da020`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmStaticText {
        GmStaticText {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_StaticText>::MakeDup` (Game.exe RVA `0x1da120`).
    pub fn make_dup(src: &GmStaticText, parent: Option<&mut GmComponent>) -> GmStaticText {
        GmStaticText {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_StaticTextMem ('mtxt', g_m_comps.h:526)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextMem {
    pub base: GmComponent,
    pub buffer: String,
}

impl GmStaticTextMem {
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_MEM
    }

    pub fn set_text(&mut self, text: &str) {
        self.buffer = truncate_utf8_bytes(text, STATICTEXTMEM_SIZE.saturating_sub(1));
        self.base.text = Some(self.buffer.clone());
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        if let Some(text) = self.base.text.as_deref() {
            ctx.out_text(
                text,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                static_text_color(self.base.flags),
                static_text_align(self.base.flags),
                self.base.flags & COMPF_FONT,
            );
        }
    }
}

/// Factory for `GM_StaticTextMem` (`G_Factory<GM_StaticTextMem>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmStaticTextMemFactory;

impl GmStaticTextMemFactory {
    /// `G_Factory<GM_StaticTextMem>::Make` (Game.exe RVA `0x1da180`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmStaticTextMem {
        GmStaticTextMem {
            base: GmComponent::from_design(design, parent, ctx),
            buffer: String::new(),
        }
    }

    /// `G_Factory<GM_StaticTextMem>::MakeDup` (Game.exe RVA `0x1da2c0`).
    pub fn make_dup(src: &GmStaticTextMem, parent: Option<&mut GmComponent>) -> GmStaticTextMem {
        GmStaticTextMem {
            base: GmComponent::duplicate(&src.base, parent),
            buffer: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_StaticTextNum ('ntxt', g_m_comps.h:564)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextNum {
    pub base: GmComponent,
    pub buffer: String,
}

impl GmStaticTextNum {
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_NUM
    }

    pub fn set_dword(&mut self, value: u32) {
        let fmt = self.base.text.as_deref().unwrap_or("%d.");
        self.buffer = format_c_uints(fmt, &[value], STATICTEXTNUM_SIZE);
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        ctx.out_text(
            &self.buffer,
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            static_text_color(self.base.flags),
            static_text_align(self.base.flags),
            self.base.flags & COMPF_FONT,
        );
    }
}

/// Factory for `GM_StaticTextNum` (`G_Factory<GM_StaticTextNum>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmStaticTextNumFactory;

impl GmStaticTextNumFactory {
    /// `G_Factory<GM_StaticTextNum>::Make` (Game.exe RVA `0x1da320`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmStaticTextNum {
        GmStaticTextNum {
            base: GmComponent::from_design(design, parent, ctx),
            buffer: String::new(),
        }
    }

    /// `G_Factory<GM_StaticTextNum>::MakeDup` (Game.exe RVA `0x1da470`).
    pub fn make_dup(src: &GmStaticTextNum, parent: Option<&mut GmComponent>) -> GmStaticTextNum {
        GmStaticTextNum {
            base: GmComponent::duplicate(&src.base, parent),
            buffer: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_StaticTextTime ('htxt', g_m_comps.h:608)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextTime {
    pub base: GmComponent,
    pub buffer: String,
}

impl GmStaticTextTime {
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_TIME
    }

    /// `GM_StaticTextTime::SetDword` (Game.exe RVA `0x1da570`, `g_m_comps.h:621`).
    ///
    /// Splits `value` (milliseconds) into minutes, seconds, and milliseconds and formats
    /// into `buffer` using `base.text` if present, otherwise `"%d:%02d:%03d"`.
    pub fn set_dword(&mut self, value: u32) {
        let minutes = value / 60_000;
        let seconds = (value / 1_000) % 60;
        let millis = value % 1_000;
        let fmt = self.base.text.as_deref().unwrap_or("%d:%02d:%03d");
        self.buffer = format_c_uints(fmt, &[minutes, seconds, millis], STATICTEXTNUM_SIZE);
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        ctx.out_text(
            &self.buffer,
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            static_text_color(self.base.flags),
            static_text_align(self.base.flags),
            self.base.flags & COMPF_FONT,
        );
    }
}

/// Factory for `GM_StaticTextTime` (`G_Factory<GM_StaticTextTime>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmStaticTextTimeFactory;

impl GmStaticTextTimeFactory {
    /// `G_Factory<GM_StaticTextTime>::Make` (Game.exe RVA `0x1da4e0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmStaticTextTime {
        GmStaticTextTime {
            base: GmComponent::from_design(design, parent, ctx),
            buffer: String::new(),
        }
    }

    /// `G_Factory<GM_StaticTextTime>::MakeDup` (Game.exe RVA `0x1da5f0`).
    pub fn make_dup(src: &GmStaticTextTime, parent: Option<&mut GmComponent>) -> GmStaticTextTime {
        GmStaticTextTime {
            base: GmComponent::duplicate(&src.base, parent),
            buffer: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_Line ('line', g_m_comps.h:652)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmLine {
    pub base: GmComponent,
}

impl GmLine {
    pub fn get_type(&self) -> u32 {
        TYPE_LINE
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        let color = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            0xffff_0000
        } else {
            0xff00_0000
        };
        ctx.line(self.base.x, self.base.y, self.base.sx, self.base.sy, color);
    }
}

/// Factory for `GM_Line` (`G_Factory<GM_Line>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmLineFactory;

impl GmLineFactory {
    /// `G_Factory<GM_Line>::Make` (Game.exe RVA `0x1da660`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmLine {
        GmLine {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_Line>::MakeDup` (Game.exe RVA `0x1da720`).
    pub fn make_dup(src: &GmLine, parent: Option<&mut GmComponent>) -> GmLine {
        GmLine {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_Rectangle ('rect', g_m_comps.h:671)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmRectangle {
    pub base: GmComponent,
}

impl GmRectangle {
    pub fn get_type(&self) -> u32 {
        TYPE_RECTANGLE
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        if (self.base.flags & COMPF_ALTERNATE_STYLE) != 0 {
            let color = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
                0xffff_ffff
            } else {
                0xff00_0000
            };
            ctx.rectangle_filled(
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                color,
                None,
            );
        } else if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            ctx.rectangle_filled(
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                0x7f00_0000,
                None,
            );
        } else {
            ctx.rectangle(
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                0xff00_0000,
            );
        }
    }
}

/// Factory for `GM_Rectangle` (`G_Factory<GM_Rectangle>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmRectangleFactory;

impl GmRectangleFactory {
    /// `G_Factory<GM_Rectangle>::Make` (Game.exe RVA `0x1da780`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmRectangle {
        GmRectangle {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_Rectangle>::MakeDup` (Game.exe RVA `0x1da870`).
    pub fn make_dup(src: &GmRectangle, parent: Option<&mut GmComponent>) -> GmRectangle {
        GmRectangle {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_Orezavac ('orez', g_m_comps.h:700)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmOrezavac {
    pub base: GmComponent,
}

impl GmOrezavac {
    pub fn get_type(&self) -> u32 {
        TYPE_OREZAVAC
    }

    /// `GM_Orezavac::Draw` (Game.exe RVA `0x1da940`, `g_m_comps.h:707`).
    ///
    /// Sets the active clipping viewport to `(int)x, (int)y, (int)sx, (int)sy`.
    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        ctx.set_viewport(
            finite_to_i32(self.base.x),
            finite_to_i32(self.base.y),
            finite_to_i32(self.base.sx),
            finite_to_i32(self.base.sy),
        );
    }
}

/// Factory for `GM_Orezavac` (`G_Factory<GM_Orezavac>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmOrezavacFactory;

impl GmOrezavacFactory {
    /// `G_Factory<GM_Orezavac>::Make` (Game.exe RVA `0x1da8d0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmOrezavac {
        GmOrezavac {
            base: GmComponent::from_design(design, parent, ctx),
        }
    }

    /// `G_Factory<GM_Orezavac>::MakeDup` (Game.exe RVA `0x1da980`).
    pub fn make_dup(src: &GmOrezavac, parent: Option<&mut GmComponent>) -> GmOrezavac {
        GmOrezavac {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_RectangleTexture ('rctt', g_m_comps.h:716)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct GmRectangleTexture {
    pub base: GmComponent,
    pub texture: Option<TextureHandle>,
}

impl GmRectangleTexture {
    pub fn get_type(&self) -> u32 {
        TYPE_RECTANGLE_TEXTURE
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        if let Some(ref tex) = self.texture {
            ctx.rectangle_filled(
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                0xffff_ffff,
                Some(tex.id()),
            );
        }
    }

    /// Replaces the bound texture, releasing any previously held `ITexture`.
    pub fn set_string<F>(&mut self, name: &str, mut loader: F)
    where
        F: FnMut(&str) -> Option<TextureHandle>,
    {
        if let Some(prev) = self.texture.take() {
            prev.release();
        }
        self.texture = loader(name);
    }

    /// `GM_RectangleTexture::~GM_RectangleTexture` (Game.exe RVA `0x1daaf0`, `g_m_comps.h:727`).
    ///
    /// Releases the attached `ITexture` (if any) and clears base component child links.
    /// Returns `true` if a texture was released.
    pub fn destroy(&mut self) -> bool {
        let released = if let Some(tex) = self.texture.take() {
            tex.release();
            true
        } else {
            false
        };
        self.base.children.clear();
        self.base.parent_id = None;
        released
    }

    /// `GM_RectangleTexture::scalar deleting destructor` (Game.exe RVA `0x1daad0`).
    ///
    /// Invokes `~GM_RectangleTexture()`; if bit 0 of `delete_flags` is set, frees the boxed
    /// allocation and returns `None`, otherwise returns `Some(obj)` destroyed in place.
    pub fn scalar_deleting_destructor(mut obj: Box<Self>, delete_flags: u32) -> Option<Box<Self>> {
        let _ = obj.destroy();
        if (delete_flags & 1) != 0 {
            drop(obj);
            None
        } else {
            Some(obj)
        }
    }
}

impl Drop for GmRectangleTexture {
    fn drop(&mut self) {
        let _ = self.destroy();
    }
}

/// Factory for `GM_RectangleTexture` (`G_Factory<GM_RectangleTexture>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmRectangleTextureFactory;

impl GmRectangleTextureFactory {
    /// `G_Factory<GM_RectangleTexture>::Make` (Game.exe RVA `0x1da9e0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmRectangleTexture {
        GmRectangleTexture {
            base: GmComponent::from_design(design, parent, ctx),
            texture: None,
        }
    }

    /// `G_Factory<GM_RectangleTexture>::MakeDup` (Game.exe RVA `0x1dab60`).
    pub fn make_dup(
        src: &GmRectangleTexture,
        parent: Option<&mut GmComponent>,
    ) -> GmRectangleTexture {
        GmRectangleTexture {
            base: GmComponent::duplicate(&src.base, parent),
            texture: None,
        }
    }
}

// ---------------------------------------------------------------------------
// GM_ProgressBar ('pbar', g_m_comps.h:757)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmProgressBar {
    pub base: GmComponent,
    pub value: f32,
}

impl GmProgressBar {
    pub fn get_type(&self) -> u32 {
        TYPE_PROGRESS_BAR
    }

    pub fn set_float(&mut self, value: f32) {
        self.value = finite_or_zero(value);
    }

    /// `GM_ProgressBar::Draw` (Game.exe RVA `0x1dac70`, `g_m_comps.h:770`).
    ///
    /// Draws the full grey background bead track (`0x5f7f7f7f`, part `1.0`) followed by the
    /// red filled portion (`0xffff0000`, part `self.value`) with `GM_Menu::textureProgress`.
    pub fn draw(&self, _draw_flags: u32, ctx: &mut UiDrawContext) {
        let part = finite_or_zero(self.value);
        ctx.rectangle_progress(
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            0x5f7f_7f7f,
            1.0,
            ctx.texture_progress,
        );
        ctx.rectangle_progress(
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            0xffff_0000,
            part,
            ctx.texture_progress,
        );
    }
}

/// Factory for `GM_ProgressBar` (`G_Factory<GM_ProgressBar>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmProgressBarFactory;

impl GmProgressBarFactory {
    /// `G_Factory<GM_ProgressBar>::Make` (Game.exe RVA `0x1dabe0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmProgressBar {
        GmProgressBar {
            base: GmComponent::from_design(design, parent, ctx),
            value: 0.0,
        }
    }

    /// `G_Factory<GM_ProgressBar>::MakeDup` (Game.exe RVA `0x1dacc0`).
    pub fn make_dup(src: &GmProgressBar, parent: Option<&mut GmComponent>) -> GmProgressBar {
        GmProgressBar {
            base: GmComponent::duplicate(&src.base, parent),
            value: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Menu item shared draw / input helpers
// ---------------------------------------------------------------------------

#[inline]
fn menu_item_text_flags(flags: u32) -> u32 {
    let mut text_flags = 0u32;
    if (flags & COMPF_ACTIVE) != 0 {
        text_flags |= OUTTEXT_UNDERLINE;
    }
    if (flags & COMPF_TEXT_CENTER) != 0 {
        text_flags |= OUTTEXT_CENTER;
    }
    if (flags & COMPF_TEXT_RIGHT) != 0 {
        text_flags |= OUTTEXT_RIGHT;
    }
    text_flags
}

#[inline]
fn menu_item_color(comp_flags: u32, draw_flags: u32) -> u32 {
    if (draw_flags & COMPF_ENABLED) != 0 {
        if (comp_flags & COMPF_TEXT_RED) != 0 {
            0xffff_0000
        } else {
            0xff00_0000
        }
    } else {
        0xff7f_7f7f
    }
}

// ---------------------------------------------------------------------------
// GM_MenuItem ('item', g_m_comps.h:784)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItem {
    pub base: GmComponent,
}

impl GmMenuItem {
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM
    }

    pub fn draw(&self, draw_flags: u32, ctx: &mut UiDrawContext) {
        if let Some(text) = self.base.text.as_deref() {
            ctx.out_text(
                text,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                menu_item_color(self.base.flags, draw_flags),
                menu_item_text_flags(self.base.flags),
                self.base.flags & COMPF_FONT,
            );
        }
    }

    pub fn key(&self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            self.base.id
        } else {
            0
        }
    }

    pub fn mouse(&self, _x: i32, _y: i32, _z: i32, buttons: u32, _time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            self.base.id
        } else {
            0
        }
    }
}

/// Factory for `GM_MenuItem` (`G_Factory<GM_MenuItem>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmMenuItemFactory;

impl GmMenuItemFactory {
    /// `G_Factory<GM_MenuItem>::Make` (Game.exe RVA `0x1dad40`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmMenuItem {
        GmMenuItem {
            base: GmComponent::from_design_with_extra_flags(design, parent, ctx, COMPF_ACTIVATABLE),
        }
    }

    /// `G_Factory<GM_MenuItem>::MakeDup` (Game.exe RVA `0x1dae80`).
    pub fn make_dup(src: &GmMenuItem, parent: Option<&mut GmComponent>) -> GmMenuItem {
        GmMenuItem {
            base: GmComponent::duplicate(&src.base, parent),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_MenuItemMem ('itmm', g_m_comps.h:836)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItemMem {
    pub base: GmComponent,
    pub buffer: String,
}

impl GmMenuItemMem {
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM_MEM
    }

    pub fn set_text(&mut self, text: &str) {
        self.buffer = truncate_utf8_bytes(text, STATICTEXTMEM_SIZE.saturating_sub(1));
        self.base.text = Some(self.buffer.clone());
    }

    pub fn draw(&self, draw_flags: u32, ctx: &mut UiDrawContext) {
        if let Some(text) = self.base.text.as_deref() {
            ctx.out_text(
                text,
                self.base.x,
                self.base.y,
                self.base.sx,
                self.base.sy,
                menu_item_color(self.base.flags, draw_flags),
                menu_item_text_flags(self.base.flags),
                self.base.flags & COMPF_FONT,
            );
        }
    }

    pub fn key(&self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            self.base.id
        } else {
            0
        }
    }

    pub fn mouse(&self, _x: i32, _y: i32, _z: i32, buttons: u32, _time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            self.base.id
        } else {
            0
        }
    }
}

/// Factory for `GM_MenuItemMem` (`G_Factory<GM_MenuItemMem>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmMenuItemMemFactory;

impl GmMenuItemMemFactory {
    /// `G_Factory<GM_MenuItemMem>::Make` (Game.exe RVA `0x1daee0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmMenuItemMem {
        GmMenuItemMem {
            base: GmComponent::from_design_with_extra_flags(design, parent, ctx, COMPF_ACTIVATABLE),
            buffer: String::new(),
        }
    }

    /// `G_Factory<GM_MenuItemMem>::MakeDup` (Game.exe RVA `0x1daf90`).
    pub fn make_dup(src: &GmMenuItemMem, parent: Option<&mut GmComponent>) -> GmMenuItemMem {
        GmMenuItemMem {
            base: GmComponent::duplicate(&src.base, parent),
            buffer: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// GM_MenuItemNum ('iten', g_m_comps.h:902)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItemNum {
    pub base: GmComponent,
    pub min_value: u32,
    pub max_value: u32,
    pub value: u32,
    pub buffer: String,
}

impl GmMenuItemNum {
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM_NUM
    }

    fn reformat_buffer(&mut self) {
        let fmt = self.base.text.as_deref().unwrap_or("%d");
        self.buffer = format_c_uints(fmt, &[self.value], MENUITEMNUM_SIZE);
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
        self.reformat_buffer();
    }

    pub fn set_dword(&mut self, value: u32) {
        self.value = value;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        self.reformat_buffer();
    }

    pub fn get_dword(&self) -> u32 {
        self.value
    }

    /// `GM_MenuItemNum::Draw` (Game.exe RVA `0x1db130`, `g_m_comps.h:945`).
    ///
    /// Renders the formatted value text (with active underline and alignment), `"-"` on the
    /// left edge, and `"+"` on the right edge in red/black when enabled or grey when disabled.
    pub fn draw(&self, draw_flags: u32, ctx: &mut UiDrawContext) {
        let text_flags = menu_item_text_flags(self.base.flags);
        let color = menu_item_color(self.base.flags, draw_flags);
        let font = self.base.flags & COMPF_FONT;
        ctx.out_text(
            &self.buffer,
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            color,
            text_flags,
            font,
        );
        ctx.out_text(
            "-",
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            color,
            0,
            font,
        );
        ctx.out_text(
            "+",
            self.base.x,
            self.base.y,
            self.base.sx,
            self.base.sy,
            color,
            OUTTEXT_RIGHT,
            font,
        );
    }

    /// `GM_MenuItemNum::Mouse` (Game.exe RVA `0x1db2d0`, `g_m_comps.h:977`).
    ///
    /// Mouse wheel adjusts `value` by `z / WHEEL_DELTA` clamped to `[min_value, max_value]`.
    /// Left button release increments on the right half (`x > self.x + self.sx * 0.5`) and
    /// decrements on the left half. Returns component `id` on interaction, `0` otherwise.
    pub fn mouse(&mut self, x: i32, _y: i32, z: i32, buttons: u32, _time: u32) -> u32 {
        if z != 0 {
            let delta = (z / WHEEL_DELTA) as i64;
            let mut v = (self.value as i64).saturating_add(delta);
            if v < self.min_value as i64 {
                v = self.min_value as i64;
            }
            if v > self.max_value as i64 {
                v = self.max_value as i64;
            }
            self.value = v.max(0) as u32;
            self.reformat_buffer();
            return self.base.id;
        }
        if (buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            let mid =
                finite_or_zero(finite_or_zero(self.base.x) + finite_or_zero(self.base.sx) * 0.5);
            if (x as f32) > mid {
                if self.value < self.max_value {
                    self.value += 1;
                }
            } else if self.value > self.min_value {
                self.value -= 1;
            }
            self.reformat_buffer();
            return self.base.id;
        }
        0
    }

    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_SPACE || key == DIK_RETURN || key == DIK_NUMPADENTER {
            if self.value < self.max_value {
                self.value += 1;
            }
        } else if key == DIK_MINUS || key == DIK_SUBTRACT {
            if self.value > self.min_value {
                self.value -= 1;
            }
        } else if key == DIK_EQUALS || key == DIK_ADD {
            if self.value < self.max_value {
                self.value += 1;
            }
        } else {
            return 0;
        }
        self.reformat_buffer();
        self.base.id
    }
}

/// Factory for `GM_MenuItemNum` (`G_Factory<GM_MenuItemNum>`).
#[derive(Debug, Default, Clone, Copy)]
pub struct GmMenuItemNumFactory;

impl GmMenuItemNumFactory {
    /// `G_Factory<GM_MenuItemNum>::Make` (Game.exe RVA `0x1daff0`).
    pub fn make(
        design: &GmDesignStruct,
        parent: Option<&mut GmComponent>,
        ctx: GmFactoryContext<'_>,
    ) -> GmMenuItemNum {
        let base =
            GmComponent::from_design_with_extra_flags(design, parent, ctx, COMPF_ACTIVATABLE);
        let fmt = base.text.as_deref().unwrap_or("%d");
        let buffer = format_c_uints(fmt, &[0], MENUITEMNUM_SIZE);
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

    fn sample_text_db() -> TextDatabase {
        let mut db = TextDatabase::new();
        db.insert(10, "Championship");
        db.insert(20, "Laps: %d");
        db.insert(30, "Lap %d:%02d.%03d");
        db.insert(40, "Race #%02u");
        db
    }

    #[test]
    fn design_struct_binary_parsing_and_nan_rejection() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&42u32.to_le_bytes());
        raw.extend_from_slice(&TYPE_WINDOW.to_le_bytes());
        raw.extend_from_slice(&10.0f32.to_le_bytes());
        raw.extend_from_slice(&20.0f32.to_le_bytes());
        raw.extend_from_slice(&300.0f32.to_le_bytes());
        raw.extend_from_slice(&200.0f32.to_le_bytes());
        raw.extend_from_slice(&10u32.to_le_bytes());
        raw.extend_from_slice(&(COMPF_VISIBLE | COMPF_ENABLED).to_le_bytes());

        let parsed = GmDesignStruct::parse_batch(&raw, 1).expect("valid batch");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, 42);
        assert_eq!(parsed[0].comp_type, TYPE_WINDOW);
        assert_eq!(parsed[0].sx, 300.0);

        // Non-finite float must be rejected.
        let mut bad = raw.clone();
        bad[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(GmDesignStruct::from_le_bytes(&bad).is_none());

        // Count exceeding available bytes or cap must be rejected.
        assert!(GmDesignStruct::parse_batch(&raw, 2).is_none());
        assert!(GmDesignStruct::parse_batch(&raw, MAX_DESIGN_ITEMS + 1).is_none());
    }

    #[test]
    fn component_make_dup_increments_id_clears_active_and_inserts_after() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::new(2.0, 1.5), &db);
        let mut parent =
            GmComponentFactory::make(&sample_design(1, TYPE_WINDOW, 10, COMPF_VISIBLE), None, ctx);
        let first = GmComponentFactory::make(
            &sample_design(100, TYPE_COMP, 10, COMPF_VISIBLE | COMPF_ACTIVE),
            Some(&mut parent),
            ctx,
        );
        let _second = GmComponentFactory::make(
            &sample_design(200, TYPE_COMP, 0, COMPF_VISIBLE),
            Some(&mut parent),
            ctx,
        );

        let dup = GmComponentFactory::make_dup(&first, Some(&mut parent));
        assert_eq!(dup.id, 101);
        assert_eq!(dup.flags & COMPF_ACTIVE, 0);
        assert_ne!(dup.flags & COMPF_VISIBLE, 0);
        assert_eq!(dup.x, 200.0);
        assert_eq!(dup.y, 75.0);
        assert_eq!(dup.text.as_deref(), Some("Championship"));
        assert_eq!(parent.children.len(), 3);
        assert_eq!(parent.children[0].id, 100);
        assert_eq!(parent.children[1].id, 101);
        assert_eq!(parent.children[2].id, 200);
    }

    #[test]
    fn nahrada_upup_window_windowclean_factories_and_dups() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::new(1.5, 2.0), &db);

        let nahrada = GmNahradaFactory::make(
            &sample_design(10, TYPE_NAHRADA, 10, COMPF_VISIBLE | COMPF_ACTIVE),
            None,
            ctx,
        );
        assert_eq!(nahrada.get_type(), TYPE_NAHRADA);
        assert!(nahrada.can_be_parent());
        let nahrada_dup = GmNahradaFactory::make_dup(&nahrada, None);
        assert_eq!(nahrada_dup.base.id, 11);
        assert_eq!(nahrada_dup.base.flags & COMPF_ACTIVE, 0);

        let upup = GmUpUpFactory::make(&sample_design(20, TYPE_UPUP, 0, COMPF_VISIBLE), None, ctx);
        assert_eq!(upup.get_type(), TYPE_UPUP);
        let upup_dup = GmUpUpFactory::make_dup(&upup, None);
        assert_eq!(upup_dup.base.id, 21);

        let window = GmWindowFactory::make(
            &sample_design(30, TYPE_WINDOW, 10, COMPF_VISIBLE | COMPF_ENABLED),
            None,
            ctx,
        );
        assert_eq!(window.get_type(), TYPE_WINDOW);
        assert_eq!(window.get_client_origin(ctx.scale), (150.0, 180.0));
        let window_dup = GmWindowFactory::make_dup(&window, None);
        assert_eq!(window_dup.base.id, 31);

        let clean = GmWindowCleanFactory::make(
            &sample_design(40, TYPE_WINDOW_CLEAN, 0, COMPF_VISIBLE),
            None,
            ctx,
        );
        assert_eq!(clean.get_type(), TYPE_WINDOW_CLEAN);
        assert!(clean.can_be_parent());
        let clean_dup = GmWindowCleanFactory::make_dup(&clean, None);
        assert_eq!(clean_dup.base.id, 41);
    }

    #[test]
    fn window_scroll_make_dup_and_tick_behavior() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::new(1.5, 1.0), &db);
        let design = GmDesignStruct {
            id: 50,
            comp_type: TYPE_WINDOW_SCROLL,
            x: 10.0,
            y: 20.0,
            sx: 200.0,
            sy: 100.0,
            text_id: 0,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
        };
        let mut ws = GmWindowScrollFactory::make(&design, None, ctx);
        assert_eq!(ws.get_type(), TYPE_WINDOW_SCROLL);
        assert_ne!(ws.base.flags & COMPF_ACTIVATABLE, 0);
        assert_ne!(ws.base.flags & COMPF_MOUSE_CAPTURE, 0);
        assert_eq!(ws.scroll, 0.0);
        assert_eq!(ws.scroll_max, 100.0);
        assert_eq!(ws.bar_width, 30.0);

        // Smooth interpolation of scroll_shown toward scroll at 1 px/ms.
        ws.set_float(40.0);
        ws.tick(15);
        assert_eq!(ws.scroll_shown, 15.0);
        ws.tick(50);
        assert_eq!(ws.scroll_shown, 40.0);

        // Scroll downward to reveal active child below viewport (rel_y=120, sy=30 > sy(100)+scroll(40)).
        ws.base.insert_component(ChildEntry {
            id: 501,
            flags: COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVATABLE, // inactive
            rel_x: 0.0,
            rel_y: 180.0,
            sx: 100.0,
            sy: 20.0,
        });
        ws.base.insert_component(ChildEntry {
            id: 502,
            flags: ACTIVE_CHILD_MASK,
            rel_x: 0.0,
            rel_y: 130.0,
            sx: 100.0,
            sy: 30.0,
        });
        ws.tick(10);
        assert_eq!(ws.scroll, 60.0); // 130 + 30 - 100 = 60

        // Scroll upward when active child is above current scroll.
        ws.base.children[1].rel_y = 25.0;
        ws.tick(10);
        assert_eq!(ws.scroll, 25.0);
        // scroll_shown moved from 40 toward 60 (+10 -> 50) before active child updated scroll to 25.
        assert_eq!(ws.scroll_shown, 50.0);
        ws.tick(10);
        assert_eq!(ws.scroll_shown, 40.0);
        ws.tick(20);
        assert_eq!(ws.scroll_shown, 25.0);

        // MakeDup resets scroll/scroll_max and keeps scaled bar width.
        let ws_dup = GmWindowScrollFactory::make_dup(&ws, None, ctx.scale);
        assert_eq!(ws_dup.base.id, 51);
        assert_eq!(ws_dup.scroll, 0.0);
        assert_eq!(ws_dup.scroll_max, 100.0);
        assert_eq!(ws_dup.bar_width, 30.0);
    }

    #[test]
    fn edit_num_destroy_releases_children_and_state() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);
        let mut edit = GmEditNum::new(
            &sample_design(60, TYPE_EDIT_NUM, 10, COMPF_VISIBLE),
            None,
            ctx,
        );
        edit.set_dword(42);
        assert_eq!(edit.buffer, "42");
        edit.base.insert_component(ChildEntry {
            id: 61,
            flags: COMPF_VISIBLE,
            rel_x: 0.0,
            rel_y: 0.0,
            sx: 10.0,
            sy: 10.0,
        });
        let freed = edit.destroy();
        assert_eq!(freed, 1);
        assert!(edit.base.children.is_empty());
        assert!(edit.buffer.is_empty());
        assert!(edit.base.text.is_none());
    }

    #[test]
    fn static_text_variants_and_time_set_dword() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);

        let st = GmStaticTextFactory::make(
            &sample_design(70, TYPE_STATIC_TEXT, 10, COMPF_VISIBLE),
            None,
            ctx,
        );
        let st_dup = GmStaticTextFactory::make_dup(&st, None);
        assert_eq!(st_dup.base.id, 71);

        let mut stm = GmStaticTextMemFactory::make(
            &sample_design(72, TYPE_STATIC_TEXT_MEM, 0, COMPF_VISIBLE),
            None,
            ctx,
        );
        stm.set_text("Custom Buffer Text");
        assert_eq!(stm.base.text.as_deref(), Some("Custom Buffer Text"));
        let stm_dup = GmStaticTextMemFactory::make_dup(&stm, None);
        assert_eq!(stm_dup.base.id, 73);
        assert!(stm_dup.buffer.is_empty());

        let mut stn = GmStaticTextNumFactory::make(
            &sample_design(74, TYPE_STATIC_TEXT_NUM, 0, COMPF_VISIBLE),
            None,
            ctx,
        );
        assert!(stn.buffer.is_empty());
        stn.set_dword(7);
        assert_eq!(stn.buffer, "7.");
        let stn_dup = GmStaticTextNumFactory::make_dup(&stn, None);
        assert_eq!(stn_dup.base.id, 75);
        assert!(stn_dup.buffer.is_empty());

        // Default format "%d:%02d:%03d" when text_id == 0.
        let mut stt_default = GmStaticTextTimeFactory::make(
            &sample_design(76, TYPE_STATIC_TEXT_TIME, 0, COMPF_VISIBLE),
            None,
            ctx,
        );
        assert!(stt_default.buffer.is_empty());
        stt_default.set_dword(125_043); // 2 min, 5 sec, 43 ms
        assert_eq!(stt_default.buffer, "2:05:043");

        // Custom format from textDatabase ("Lap %d:%02d.%03d").
        let mut stt_fmt = GmStaticTextTimeFactory::make(
            &sample_design(78, TYPE_STATIC_TEXT_TIME, 30, COMPF_VISIBLE),
            None,
            ctx,
        );
        stt_fmt.set_dword(61_999);
        assert_eq!(stt_fmt.buffer, "Lap 1:01.999");

        let stt_dup = GmStaticTextTimeFactory::make_dup(&stt_fmt, None);
        assert_eq!(stt_dup.base.id, 79);
        assert!(stt_dup.buffer.is_empty());
    }

    #[test]
    fn line_rectangle_and_orezavac_draw_and_factories() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);

        let line = GmLineFactory::make(
            &sample_design(80, TYPE_LINE, 0, COMPF_VISIBLE | COMPF_ALTERNATE_COLOR),
            None,
            ctx,
        );
        let line_dup = GmLineFactory::make_dup(&line, None);
        assert_eq!(line_dup.base.id, 81);

        let rect = GmRectangleFactory::make(
            &sample_design(82, TYPE_RECTANGLE, 0, COMPF_VISIBLE | COMPF_ALTERNATE_STYLE),
            None,
            ctx,
        );
        let rect_dup = GmRectangleFactory::make_dup(&rect, None);
        assert_eq!(rect_dup.base.id, 83);

        // GM_Orezavac::Draw clamps viewport to screen bounds and disables z-buffer.
        let orez_design = GmDesignStruct {
            id: 84,
            comp_type: TYPE_OREZAVAC,
            x: -10.0,
            y: 500.0,
            sx: 900.0,
            sy: 200.0,
            text_id: 0,
            flags: COMPF_VISIBLE,
        };
        let orez = GmOrezavacFactory::make(&orez_design, None, ctx);
        let orez_dup = GmOrezavacFactory::make_dup(&orez, None);
        assert_eq!(orez_dup.base.id, 85);

        let mut draw_ctx = UiDrawContext::new(800, 600);
        orez.draw(COMPF_VISIBLE, &mut draw_ctx);
        assert_eq!(
            draw_ctx.commands,
            vec![DrawCommand::SetViewport {
                x: 0,
                y: 500,
                width: 800,
                height: 100,
                use_zbuffer: false,
            }]
        );
    }

    #[test]
    fn rectangle_texture_factories_and_destructors_release_texture() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);

        let mut rt = GmRectangleTextureFactory::make(
            &sample_design(90, TYPE_RECTANGLE_TEXTURE, 0, COMPF_VISIBLE),
            None,
            ctx,
        );
        assert!(rt.texture.is_none());

        let tex = TextureHandle::new(77, "race_thumb.tga");
        rt.set_string("race_thumb.tga", |_| Some(tex.clone()));
        assert_eq!(tex.ref_count(), 1);
        assert_eq!(tex.release_calls(), 0);

        // MakeDup starts with texture = None (does not copy pointer).
        let rt_dup = GmRectangleTextureFactory::make_dup(&rt, None);
        assert_eq!(rt_dup.base.id, 91);
        assert!(rt_dup.texture.is_none());

        // Direct destructor (~GM_RectangleTexture) releases texture once.
        assert!(rt.destroy());
        assert!(rt.texture.is_none());
        assert_eq!(tex.ref_count(), 0);
        assert_eq!(tex.release_calls(), 1);
        // Second call (e.g., from Drop) is idempotent.
        assert!(!rt.destroy());
        assert_eq!(tex.release_calls(), 1);

        // Scalar deleting destructor with flags = 0 destroys in place and returns Some.
        let tex2 = TextureHandle::new(78, "flag.tga");
        let mut boxed_keep = Box::new(GmRectangleTextureFactory::make(
            &sample_design(92, TYPE_RECTANGLE_TEXTURE, 0, COMPF_VISIBLE),
            None,
            ctx,
        ));
        boxed_keep.set_string("flag.tga", |_| Some(tex2.clone()));
        let kept = GmRectangleTexture::scalar_deleting_destructor(boxed_keep, 0);
        assert!(kept.is_some());
        assert_eq!(tex2.release_calls(), 1);

        // Scalar deleting destructor with flags = 1 frees allocation and returns None.
        let tex3 = TextureHandle::new(79, "trophy.tga");
        let mut boxed_free = Box::new(GmRectangleTextureFactory::make(
            &sample_design(94, TYPE_RECTANGLE_TEXTURE, 0, COMPF_VISIBLE),
            None,
            ctx,
        ));
        boxed_free.set_string("trophy.tga", |_| Some(tex3.clone()));
        let freed = GmRectangleTexture::scalar_deleting_destructor(boxed_free, 1);
        assert!(freed.is_none());
        assert_eq!(tex3.release_calls(), 1);
    }

    #[test]
    fn progress_bar_make_dup_and_draw_commands() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);

        let mut pb = GmProgressBarFactory::make(
            &sample_design(100, TYPE_PROGRESS_BAR, 0, COMPF_VISIBLE),
            None,
            ctx,
        );
        assert_eq!(pb.value, 0.0);
        pb.set_float(0.65);

        let pb_dup = GmProgressBarFactory::make_dup(&pb, None);
        assert_eq!(pb_dup.base.id, 101);
        assert_eq!(pb_dup.value, 0.0);

        let mut draw_ctx = UiDrawContext::new(800, 600);
        pb.draw(COMPF_VISIBLE, &mut draw_ctx);
        assert_eq!(
            draw_ctx.commands,
            vec![
                DrawCommand::RectangleProgress {
                    x: 100.0,
                    y: 50.0,
                    sx: 200.0,
                    sy: 40.0,
                    color: 0x5f7f_7f7f,
                    part: 1.0,
                    texture_id: Some(3),
                },
                DrawCommand::RectangleProgress {
                    x: 100.0,
                    y: 50.0,
                    sx: 200.0,
                    sy: 40.0,
                    color: 0xffff_0000,
                    part: 0.65,
                    texture_id: Some(3),
                },
            ]
        );
    }

    #[test]
    fn menu_item_and_menu_item_mem_factories() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);

        let item = GmMenuItemFactory::make(
            &sample_design(110, TYPE_MENU_ITEM, 10, COMPF_VISIBLE | COMPF_ENABLED),
            None,
            ctx,
        );
        assert_ne!(item.base.flags & COMPF_ACTIVATABLE, 0);
        let item_dup = GmMenuItemFactory::make_dup(&item, None);
        assert_eq!(item_dup.base.id, 111);
        assert_ne!(item_dup.base.flags & COMPF_ACTIVATABLE, 0);

        let mut item_mem = GmMenuItemMemFactory::make(
            &sample_design(112, TYPE_MENU_ITEM_MEM, 0, COMPF_VISIBLE | COMPF_ENABLED),
            None,
            ctx,
        );
        assert_ne!(item_mem.base.flags & COMPF_ACTIVATABLE, 0);
        item_mem.set_text("Player 1");
        assert_eq!(item_mem.base.text.as_deref(), Some("Player 1"));
        let item_mem_dup = GmMenuItemMemFactory::make_dup(&item_mem, None);
        assert_eq!(item_mem_dup.base.id, 113);
        assert!(item_mem_dup.buffer.is_empty());
    }

    #[test]
    fn menu_item_num_make_draw_and_mouse_interactions() {
        let db = sample_text_db();
        let ctx = GmFactoryContext::new(ScreenScale::default(), &db);

        // x=100, sx=200 => midpoint is 200.0.
        let design = sample_design(
            120,
            TYPE_MENU_ITEM_NUM,
            20,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_TEXT_CENTER | COMPF_ACTIVE | 3,
        );
        let mut num = GmMenuItemNumFactory::make(&design, None, ctx);
        assert_eq!(num.get_type(), TYPE_MENU_ITEM_NUM);
        assert_ne!(num.base.flags & COMPF_ACTIVATABLE, 0);
        assert_eq!(num.min_value, 0);
        assert_eq!(num.max_value, 99);
        assert_eq!(num.value, 0);
        assert_eq!(num.buffer, "Laps: 0");

        // Mouse wheel +2 detents -> value = 2.
        assert_eq!(num.mouse(150, 60, 2 * WHEEL_DELTA, 0, 16), 120);
        assert_eq!(num.value, 2);
        assert_eq!(num.buffer, "Laps: 2");

        // Mouse wheel -5 detents -> clamped to min_value (0).
        assert_eq!(num.mouse(150, 60, -5 * WHEEL_DELTA, 0, 16), 120);
        assert_eq!(num.value, 0);
        assert_eq!(num.buffer, "Laps: 0");

        // Left release on right half (x = 250 > 200) -> increment.
        assert_eq!(num.mouse(250, 60, 0, MENUMOUSE_LEFT_RELEASED, 16), 120);
        assert_eq!(num.value, 1);
        assert_eq!(num.buffer, "Laps: 1");

        // Left release on left half (x = 150 <= 200) -> decrement.
        assert_eq!(num.mouse(150, 60, 0, MENUMOUSE_LEFT_RELEASED, 16), 120);
        assert_eq!(num.value, 0);
        assert_eq!(num.buffer, "Laps: 0");

        // Left release when already at min -> stays at min, still returns id.
        assert_eq!(num.mouse(150, 60, 0, MENUMOUSE_LEFT_RELEASED, 16), 120);
        assert_eq!(num.value, 0);

        // No wheel and no release -> returns 0.
        assert_eq!(num.mouse(250, 60, 0, MENUMOUSE_LEFT, 16), 0);

        // Wheel above max_value clamps to max_value.
        num.set_range_dword(1, 5);
        assert_eq!(num.value, 1);
        assert_eq!(num.mouse(150, 60, 100 * WHEEL_DELTA, 0, 16), 120);
        assert_eq!(num.value, 5);
        assert_eq!(num.buffer, "Laps: 5");

        // Draw when enabled + normal color + active + centered (font 3).
        let mut draw_ctx = UiDrawContext::new(800, 600);
        num.draw(COMPF_ENABLED, &mut draw_ctx);
        assert_eq!(draw_ctx.commands.len(), 3);
        assert_eq!(
            draw_ctx.commands[0],
            DrawCommand::OutText {
                text: String::from("Laps: 5"),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff00_0000,
                flags: OUTTEXT_UNDERLINE | OUTTEXT_CENTER,
                font: 3,
            }
        );
        assert_eq!(
            draw_ctx.commands[1],
            DrawCommand::OutText {
                text: String::from("-"),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff00_0000,
                flags: 0,
                font: 3,
            }
        );
        assert_eq!(
            draw_ctx.commands[2],
            DrawCommand::OutText {
                text: String::from("+"),
                x: 100.0,
                y: 50.0,
                sx: 200.0,
                sy: 40.0,
                color: 0xff00_0000,
                flags: OUTTEXT_RIGHT,
                font: 3,
            }
        );

        // Draw when enabled + red flag -> 0xffff0000; disabled -> 0xff7f7f7f.
        num.base.flags |= COMPF_TEXT_RED;
        draw_ctx.commands.clear();
        num.draw(COMPF_ENABLED, &mut draw_ctx);
        if let DrawCommand::OutText { color, .. } = &draw_ctx.commands[0] {
            assert_eq!(*color, 0xffff_0000);
        } else {
            panic!("expected OutText");
        }

        draw_ctx.commands.clear();
        num.draw(0, &mut draw_ctx);
        if let DrawCommand::OutText { color, .. } = &draw_ctx.commands[0] {
            assert_eq!(*color, 0xff7f_7f7f);
        } else {
            panic!("expected OutText");
        }
    }

    #[test]
    fn format_c_uints_handles_edge_cases_and_truncates_utf8_safely() {
        assert_eq!(format_c_uints("%d:%02d:%03d", &[0, 0, 0], 32), "0:00:000");
        assert_eq!(format_c_uints("100%% %04X", &[0x2a], 32), "100% 002A");
        // Buffer truncation never exceeds max_buffer_size - 1.
        assert_eq!(format_c_uints("abcdef%d", &[12345], 6), "abcde");
        // Missing args default to 0, never panicking.
        assert_eq!(format_c_uints("%d-%d", &[9], 32), "9-0");
    }

    #[test]
    fn regression_format_c_uints_caps_huge_buffer_and_width() {
        // Huge max_buffer_size and huge width must be capped to MAX_FORMAT_LEN without OOM/panic.
        let out = format_c_uints("%999999999999d", &[7], usize::MAX);
        assert_eq!(out.len(), MAX_FORMAT_LEN);
        assert!(out.ends_with('7'));

        // Width is clamped to remaining space (max_out - out.len()).
        let out2 = format_c_uints("prefix:%999999d", &[42], 16);
        assert_eq!(out2.len(), 15);
        assert!(out2.starts_with("prefix:"));
        assert!(out2.ends_with("42"));
    }

    #[test]
    fn regression_format_c_uints_preserves_utf8_specifier_and_trailing_text() {
        // Non-ASCII specifier must decode full char and preserve trailing UTF-8 text.
        assert_eq!(format_c_uints("%é world %d", &[5], 64), "%é world 5");
        assert_eq!(format_c_uints("A%😀B%u", &[9], 64), "A%😀B9");
        // Truncating right in the middle of a multi-byte char never panics.
        assert_eq!(format_c_uints("%é", &[], 3), "%");
    }

    #[test]
    fn regression_non_finite_scale_position_products_sanitized_to_zero() {
        let db = sample_text_db();
        let huge_scale = ScreenScale::new(f32::MAX, f32::MAX);
        let ctx = GmFactoryContext::new(huge_scale, &db);
        let design = GmDesignStruct {
            id: 200,
            comp_type: TYPE_WINDOW_SCROLL,
            x: 100.0,
            y: 100.0,
            sx: 100.0,
            sy: 100.0,
            text_id: 0,
            flags: COMPF_VISIBLE,
        };
        let ws = GmWindowScrollFactory::make(&design, None, ctx);
        assert_eq!(ws.base.x, 0.0);
        assert_eq!(ws.base.y, 0.0);
        assert_eq!(ws.base.sx, 0.0);
        assert_eq!(ws.base.sy, 0.0);
        assert_eq!(ws.bar_width, 0.0);

        let win = GmWindowFactory::make(&design, None, ctx);
        let (ox, oy) = win.get_client_origin(huge_scale);
        assert!(ox.is_finite());
        assert!(oy.is_finite());
        assert_eq!((ox, oy), (0.0, 0.0));
    }

    #[test]
    fn regression_set_viewport_clamps_origin_and_never_emits_negative_dimensions() {
        let mut draw_ctx = UiDrawContext::new(800, 600);
        // Origin past screen bounds -> clamped to screen edge, width/height = 0.
        draw_ctx.set_viewport(950, 700, 100, 100);
        // Negative width/height -> clamped to 0.
        draw_ctx.set_viewport(10, 20, -50, -80);
        // Extreme i32::MAX dimensions -> clamped cleanly without overflow.
        draw_ctx.set_viewport(100, 200, i32::MAX, i32::MAX);

        assert_eq!(
            draw_ctx.commands,
            vec![
                DrawCommand::SetViewport {
                    x: 800,
                    y: 600,
                    width: 0,
                    height: 0,
                    use_zbuffer: false,
                },
                DrawCommand::SetViewport {
                    x: 10,
                    y: 20,
                    width: 0,
                    height: 0,
                    use_zbuffer: false,
                },
                DrawCommand::SetViewport {
                    x: 100,
                    y: 200,
                    width: 700,
                    height: 400,
                    use_zbuffer: false,
                },
            ]
        );
    }
}
