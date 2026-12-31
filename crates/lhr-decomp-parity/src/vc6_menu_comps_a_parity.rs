#![forbid(unsafe_code)]
//! Day 5 VC6 Parity Port — Menu Components Part A (`game/ui/g_m_comps.h`, `Game.exe`).
//!
//! Faithful pure-std behavioral ports of the first 52 missing VC6-matched functions
//! (indices `0..52` of `game\ui\g_m_comps.h` in `true_missing_vc6.json`):
//!
//! - `GM_Component`:
//!   - `GM_Component::AfterMove` (`0x5d9220`, RVA `0x1d9220`)
//!   - `GM_Component::IsOverActive` (`0x5d9260`, RVA `0x1d9260`)
//!   - `GM_Component::SetText` (`0x5d92c0`, RVA `0x1d92c0`)
//!   - `GM_Component::GetFloat` (`0x5d92e0`, RVA `0x1d92e0`)
//!   - `GM_Component::GetType` (`0x5d9330`, RVA `0x1d9330`)
//!   - `GM_Component::GetClientOrigin` (`0x5d9340`, RVA `0x1d9340`)
//!   - `GM_Component::GetBool` (`0x5d9360`, RVA `0x1d9360`)
//! - `GM_Nahrada`:
//!   - `GM_Nahrada::GetType` (`0x5d92f0`, RVA `0x1d92f0`)
//!   - `GM_Nahrada::GetClientOrigin` (`0x5d9300`, RVA `0x1d9300`)
//! - `GM_UpUp`:
//!   - `GM_UpUp::GetType` (`0x5d9430`, RVA `0x1d9430`)
//!   - `GM_UpUp::Draw` (`0x5d9440`, RVA `0x1d9440`)
//! - `GM_Window`:
//!   - `GM_Window::GetType` (`0x5d9530`, RVA `0x1d9530`)
//!   - `GM_Window::GetClientOrigin` (`0x5d9540`, RVA `0x1d9540`)
//!   - `GM_Window::Draw` (`0x5d9570`, RVA `0x1d9570`)
//! - `GM_WindowClean` / folded `GM_Grid::CanBeParent`:
//!   - `GM_WindowClean::GetType` (`0x5d9900`, RVA `0x1d9900`)
//!   - `GM_Grid::CanBeParent` (`0x5d9910`, RVA `0x1d9910`, folded copy of `GM_WindowClean::CanBeParent`)
//! - `GM_WindowScroll`:
//!   - `GM_WindowScroll::GetType` (`0x5d9a20`, RVA `0x1d9a20`)
//!   - `GM_WindowScroll::GetClientOrigin` (`0x5d9a30`, RVA `0x1d9a30`)
//!   - `GM_WindowScroll::IsOverActive` (`0x5d9a50`, RVA `0x1d9a50`)
//!   - `GM_WindowScroll::SetFloat` (`0x5d9ab0`, RVA `0x1d9ab0`)
//!   - `GM_WindowScroll::SetRangeFloat` (`0x5d9af0`, RVA `0x1d9af0`)
//!   - `GM_WindowScroll::GetFloat` (`0x5d9b50`, RVA `0x1d9b50`)
//!   - `GM_WindowScroll::GetRangeFloat` (`0x5d9b60`, RVA `0x1d9b60`)
//!   - `GM_WindowScroll::Draw` (`0x5d9b80`, RVA `0x1d9b80`)
//!   - `GM_WindowScroll::Mouse` (`0x5d9e10`, RVA `0x1d9e10`)
//!   - `GM_WindowScroll::Key` (`0x5d9f00`, RVA `0x1d9f00`)
//! - `GM_StaticText`:
//!   - `GM_StaticText::GetType` (`0x5da080`, RVA `0x1da080`)
//!   - `GM_StaticText::Draw` (`0x5da090`, RVA `0x1da090`)
//! - `GM_StaticTextMem`:
//!   - `GM_StaticTextMem::GetType` (`0x5da1e0`, RVA `0x1da1e0`)
//!   - `GM_StaticTextMem::SetText` (`0x5da1f0`, RVA `0x1da1f0`)
//!   - `GM_StaticTextMem::Draw` (`0x5da220`, RVA `0x1da220`)
//! - `GM_StaticTextNum` & `GM_StaticTextTime`:
//!   - `GM_StaticTextNum::GetType` (`0x5da3a0`, RVA `0x1da3a0`)
//!   - `GM_StaticTextNum::SetDword` (`0x5da3b0`, RVA `0x1da3b0`)
//!   - `GM_StaticTextTime::Draw` (`0x5da3f0`, RVA `0x1da3f0`, folded with `GM_StaticTextNum::Draw`)
//!   - `GM_StaticTextTime::GetType` (`0x5da560`, RVA `0x1da560`)
//! - `GM_Line`:
//!   - `GM_Line::GetType` (`0x5da6c0`, RVA `0x1da6c0`)
//!   - `GM_Line::Draw` (`0x5da6d0`, RVA `0x1da6d0`)
//! - `GM_Rectangle`:
//!   - `GM_Rectangle::GetType` (`0x5da7e0`, RVA `0x1da7e0`)
//!   - `GM_Rectangle::Draw` (`0x5da7f0`, RVA `0x1da7f0`)
//! - `GM_Orezavac`:
//!   - `GM_Orezavac::GetType` (`0x5da930`, RVA `0x1da930`)
//! - `GM_RectangleTexture`:
//!   - `GM_RectangleTexture::GetType` (`0x5daa60`, RVA `0x1daa60`)
//!   - `GM_RectangleTexture::SetString` (`0x5daa70`, RVA `0x1daa70`)
//!   - `GM_RectangleTexture::Draw` (`0x5daaa0`, RVA `0x1daaa0`)
//! - `GM_ProgressBar`:
//!   - `GM_ProgressBar::GetType` (`0x5dac60`, RVA `0x1dac60`)
//! - `GM_MenuItem`, `GM_MenuItemMem`, folded `GM_Button::Key`:
//!   - `GM_MenuItem::GetType` (`0x5dadb0`, RVA `0x1dadb0`)
//!   - `GM_MenuItem::Draw` (`0x5dadc0`, RVA `0x1dadc0`)
//!   - `GM_MenuItem::Mouse` (`0x5dae60`, RVA `0x1dae60`)
//!   - `GM_MenuItemMem::GetType` (`0x5daf50`, RVA `0x1daf50`)
//!   - `GM_Button::Key` (`0x5daf60`, RVA `0x1daf60`, folded with `GM_MenuItem::Key` / `GM_MenuItemMem::Key`)
//! - `GM_MenuItemNum` (first 3 entries):
//!   - `GM_MenuItemNum::GetType` (`0x5db0a0`, RVA `0x1db0a0`)
//!   - `GM_MenuItemNum::SetRangeDword` (`0x5db0b0`, RVA `0x1db0b0`)
//!   - `GM_MenuItemNum::SetDword` (`0x5db0f0`, RVA `0x1db0f0`)

// ============================================================================
// Exact VC6 Constants (`game/ui/g_m_comps.h`, `g_menu.h`, `g_indicators.h`, `IGraph.h`)
// ============================================================================

/// `GM_Component::flags` bits (`game/ui/g_m_comps.h:18-32`).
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

/// `GM_Menu::Draw` flags (`game/ui/g_menu.h:20-25`).
pub const MENUDRAW_ALL: u32 = 0xffff_ffff;
pub const MENUDRAW_PASSED: u32 = 0xff00_0000;
pub const MENUDRAW_CURSOR: u32 = 0x1000_0000;
pub const MENUDRAW_ACTIVE_MENU: u32 = 0x4000_0000;

/// Mouse button state bits passed to `GM_Component::Mouse` (`game/ui/g_menu.h:29-31`).
pub const MENUMOUSE_LEFT: u32 = 0x001;
pub const MENUMOUSE_LEFT_PRESSED: u32 = 0x010;
pub const MENUMOUSE_LEFT_RELEASED: u32 = 0x100;

/// `OutText` / `OutTextMultiLine` formatting flags (`game/ui/g_indicators.h:95-100`).
pub const OUTTEXT_UNDERLINE: u32 = 0x01;
pub const OUTTEXT_CENTER: u32 = 0x02;
pub const OUTTEXT_RIGHT: u32 = 0x04;
pub const OUTTEXT_INDENT: u32 = 0x08;
pub const OUTTEXT_FIT: u32 = 0x10;

/// `Triangle` directions (`game/ui/g_menu.h:62-65`).
pub const TRIANGLE_UP: u32 = 0;
pub const TRIANGLE_DOWN: u32 = 1;
pub const TRIANGLE_RIGHT: u32 = 2;
pub const TRIANGLE_LEFT: u32 = 3;

/// `ITexture::Create` / `IGraph::CreateITexture` alpha flag (`ls3df/IGraph/IGraph.h:616`).
pub const ITC_ALPHA: u32 = 0x2;

/// Window title bar height on an 800x600 screen (`game/ui/g_m_comps.h:38`).
pub const WINDOW_TITLE_HEIGHT: f32 = 40.0;

/// Scroll bar width on an 800x600 screen (`game/ui/g_m_comps.h:308`).
pub const SCROLL_BAR_WIDTH: f32 = 20.0;

/// Fixed text buffer capacities (`game/ui/g_m_comps.h:499, 533, 886`).
pub const STATICTEXTMEM_SIZE: usize = 0x100;
pub const STATICTEXTNUM_SIZE: usize = 0x20;
pub const MENUITEMNUM_SIZE: usize = 0x40;

/// DirectInput key scancodes used in Part A (`dinput.h`).
pub const DIK_RETURN: u32 = 0x1c;
pub const DIK_SPACE: u32 = 0x39;
pub const DIK_NUMPADENTER: u32 = 0x9c;
pub const DIK_UP: u32 = 0xc8;
pub const DIK_DOWN: u32 = 0xd0;

/// VC6 FourCC component type IDs (`u32::from_be_bytes`).
pub const TYPE_COMPONENT: u32 = u32::from_be_bytes(*b"comp");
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

// ============================================================================
// Graphics / Text / Texture Recording Context
// ============================================================================

/// Opaque texture handle modeling `ITexture *`.
pub type TextureHandle = u32;

/// 2D rectangle geometry (`x, y, sx, sy`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
}

/// Recorded draw command emitted by menu component `Draw` methods.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuDrawCmd {
    SetViewport {
        x: i32,
        y: i32,
        sx: i32,
        sy: i32,
    },
    Line {
        rect: UiRect,
        color: u32,
    },
    Rectangle {
        rect: UiRect,
        color: u32,
    },
    RectangleFilled {
        rect: UiRect,
        color: u32,
        texture: Option<TextureHandle>,
    },
    RectangleProgress {
        rect: UiRect,
        color: u32,
        part: f32,
        texture: Option<TextureHandle>,
    },
    Triangle {
        rect: UiRect,
        direction: u32,
        color: u32,
    },
    OutText {
        text: Option<String>,
        rect: UiRect,
        color: u32,
        flags: u32,
        font: u32,
    },
    OutTextMultiLine {
        text: Option<String>,
        rect: UiRect,
        color: u32,
        flags: u32,
        font: u32,
    },
}

/// Recorded `IGraph::CreateITexture` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedTextureRecord {
    pub handle: TextureHandle,
    pub name: String,
    pub alpha_name: Option<String>,
    pub flags: u32,
}

/// Pure-std menu rendering and texture host modeling `igraph`, `GM_Menu` statics,
/// and `mafiaIndicators`.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuGraphicsContext {
    pub scrn_sx: i32,
    pub scrn_sy: i32,
    pub menu_screen_scale_x: f32,
    pub menu_screen_scale_y: f32,
    pub texture_menu_top: Option<TextureHandle>,
    pub texture_menu_bottom: Option<TextureHandle>,
    pub texture_progress: Option<TextureHandle>,
    pub cmds: Vec<MenuDrawCmd>,
    pub created_textures: Vec<CreatedTextureRecord>,
    pub released_textures: Vec<TextureHandle>,
    pub fail_texture_creation: bool,
    next_texture_handle: TextureHandle,
}

impl Default for MenuGraphicsContext {
    fn default() -> Self {
        Self::new(800, 600)
    }
}

impl MenuGraphicsContext {
    pub fn new(scrn_sx: i32, scrn_sy: i32) -> Self {
        Self {
            scrn_sx,
            scrn_sy,
            menu_screen_scale_x: (scrn_sx as f32) / 800.0,
            menu_screen_scale_y: (scrn_sy as f32) / 600.0,
            texture_menu_top: Some(1),
            texture_menu_bottom: Some(2),
            texture_progress: Some(3),
            cmds: Vec::new(),
            created_textures: Vec::new(),
            released_textures: Vec::new(),
            fail_texture_creation: false,
            next_texture_handle: 100,
        }
    }

    pub fn set_viewport(&mut self, x: i32, y: i32, sx: i32, sy: i32) {
        self.cmds.push(MenuDrawCmd::SetViewport { x, y, sx, sy });
    }

    pub fn line(&mut self, rect: UiRect, color: u32) {
        self.cmds.push(MenuDrawCmd::Line { rect, color });
    }

    pub fn rectangle(&mut self, rect: UiRect, color: u32) {
        self.cmds.push(MenuDrawCmd::Rectangle { rect, color });
    }

    pub fn rectangle_filled(&mut self, rect: UiRect, color: u32, texture: Option<TextureHandle>) {
        self.cmds.push(MenuDrawCmd::RectangleFilled {
            rect,
            color,
            texture,
        });
    }

    pub fn rectangle_progress(
        &mut self,
        rect: UiRect,
        color: u32,
        part: f32,
        texture: Option<TextureHandle>,
    ) {
        self.cmds.push(MenuDrawCmd::RectangleProgress {
            rect,
            color,
            part,
            texture,
        });
    }

    pub fn triangle(&mut self, rect: UiRect, direction: u32, color: u32) {
        self.cmds.push(MenuDrawCmd::Triangle {
            rect,
            direction,
            color,
        });
    }

    pub fn out_text(
        &mut self,
        text: Option<&str>,
        rect: UiRect,
        color: u32,
        flags: u32,
        font: u32,
    ) {
        self.cmds.push(MenuDrawCmd::OutText {
            text: text.map(str::to_owned),
            rect,
            color,
            flags,
            font,
        });
    }

    pub fn out_text_multi_line(
        &mut self,
        text: Option<&str>,
        rect: UiRect,
        color: u32,
        flags: u32,
        font: u32,
    ) {
        self.cmds.push(MenuDrawCmd::OutTextMultiLine {
            text: text.map(str::to_owned),
            rect,
            color,
            flags,
            font,
        });
    }

    /// Models `igraph->CreateITexture(name, alpha_name, flags, &texture)`.
    pub fn create_texture(
        &mut self,
        name: &str,
        alpha_name: Option<&str>,
        flags: u32,
    ) -> Option<TextureHandle> {
        if self.fail_texture_creation {
            return None;
        }
        let handle = self.next_texture_handle;
        self.next_texture_handle = self.next_texture_handle.wrapping_add(1);
        self.created_textures.push(CreatedTextureRecord {
            handle,
            name: name.to_owned(),
            alpha_name: alpha_name.map(str::to_owned),
            flags,
        });
        Some(handle)
    }

    /// Models `texture->Release()`.
    pub fn release_texture(&mut self, handle: TextureHandle) {
        self.released_textures.push(handle);
    }
}

// ============================================================================
// Pure-std C String & VC6 `_snprintf` Helpers
// ============================================================================

/// Exact C `strncpy(dst, src, dst.len())` semantics: copies up to the first NUL or
/// `dst.len()` bytes and pads the remainder of `dst` with NUL bytes.
fn strncpy_into(dst: &mut [u8], src: &str) {
    let bytes = src.as_bytes();
    let src_len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let copy_len = src_len.min(dst.len());
    dst[..copy_len].copy_from_slice(&bytes[..copy_len]);
    dst[copy_len..].fill(0);
}

/// Extracts the NUL-terminated string prefix from a fixed C byte buffer.
pub fn cstr_from_buf(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

fn push_formatted_int(
    out: &mut Vec<u8>,
    digits: &str,
    prefix: &str,
    width: usize,
    left_align: bool,
    zero_pad: bool,
) {
    let total_len = prefix.len().saturating_add(digits.len());
    if total_len >= width {
        out.extend_from_slice(prefix.as_bytes());
        out.extend_from_slice(digits.as_bytes());
    } else {
        let pad = width - total_len;
        if left_align {
            out.extend_from_slice(prefix.as_bytes());
            out.extend_from_slice(digits.as_bytes());
            out.resize(out.len() + pad, b' ');
        } else if zero_pad {
            out.extend_from_slice(prefix.as_bytes());
            out.resize(out.len() + pad, b'0');
            out.extend_from_slice(digits.as_bytes());
        } else {
            out.resize(out.len() + pad, b' ');
            out.extend_from_slice(prefix.as_bytes());
            out.extend_from_slice(digits.as_bytes());
        }
    }
}

/// Pure-std VC6 `_snprintf(buf, buf.len(), fmt, args...)` for integer format strings.
///
/// Mirrors MSVC `_snprintf` truncation behavior: writes up to `buf.len()` bytes and
/// appends a NUL terminator only when the formatted output fits strictly inside `buf`.
pub fn vc6_snprintf_u32(buf: &mut [u8], fmt: Option<&str>, args: &[u32]) {
    if buf.is_empty() {
        return;
    }
    let Some(fmt_str) = fmt else {
        buf[0] = 0;
        return;
    };

    let bytes = fmt_str.as_bytes();
    let mut out = Vec::with_capacity(bytes.len().saturating_add(16));
    let mut i = 0usize;
    let mut arg_idx = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            out.push(b'%');
            break;
        }
        if bytes[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }

        let mut left_align = false;
        let mut force_sign = false;
        let mut space_sign = false;
        let mut zero_pad = false;
        let mut alt_form = false;
        while i < bytes.len() {
            match bytes[i] {
                b'-' => left_align = true,
                b'+' => force_sign = true,
                b' ' => space_sign = true,
                b'0' => zero_pad = true,
                b'#' => alt_form = true,
                _ => break,
            }
            i += 1;
        }

        let mut width = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            width = width
                .saturating_mul(10)
                .saturating_add(usize::from(bytes[i] - b'0'));
            i += 1;
        }

        let mut precision: Option<usize> = None;
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let mut prec = 0usize;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                prec = prec
                    .saturating_mul(10)
                    .saturating_add(usize::from(bytes[i] - b'0'));
                i += 1;
            }
            precision = Some(prec);
        }

        while i < bytes.len() && matches!(bytes[i], b'l' | b'h') {
            i += 1;
        }

        if i >= bytes.len() {
            break;
        }
        let spec = bytes[i];
        i += 1;

        let raw = args.get(arg_idx).copied().unwrap_or(0);
        arg_idx = arg_idx.saturating_add(1);
        let eff_zero = zero_pad && !left_align && precision.is_none();

        match spec {
            b'd' | b'i' => {
                let signed = raw as i32;
                let prefix = if signed < 0 {
                    "-"
                } else if force_sign {
                    "+"
                } else if space_sign {
                    " "
                } else {
                    ""
                };
                let mut digits = format!("{}", signed.unsigned_abs());
                if let Some(prec) = precision {
                    if prec == 0 && signed == 0 {
                        digits.clear();
                    } else if digits.len() < prec {
                        let pad = prec - digits.len();
                        digits = format!("{}{}", "0".repeat(pad), digits);
                    }
                }
                push_formatted_int(&mut out, &digits, prefix, width, left_align, eff_zero);
            }
            b'u' => {
                let mut digits = format!("{raw}");
                if let Some(prec) = precision {
                    if prec == 0 && raw == 0 {
                        digits.clear();
                    } else if digits.len() < prec {
                        let pad = prec - digits.len();
                        digits = format!("{}{}", "0".repeat(pad), digits);
                    }
                }
                push_formatted_int(&mut out, &digits, "", width, left_align, eff_zero);
            }
            b'x' => {
                let prefix = if alt_form && raw != 0 { "0x" } else { "" };
                let mut digits = format!("{raw:x}");
                if let Some(prec) = precision {
                    if prec == 0 && raw == 0 {
                        digits.clear();
                    } else if digits.len() < prec {
                        let pad = prec - digits.len();
                        digits = format!("{}{}", "0".repeat(pad), digits);
                    }
                }
                push_formatted_int(&mut out, &digits, prefix, width, left_align, eff_zero);
            }
            b'X' => {
                let prefix = if alt_form && raw != 0 { "0X" } else { "" };
                let mut digits = format!("{raw:X}");
                if let Some(prec) = precision {
                    if prec == 0 && raw == 0 {
                        digits.clear();
                    } else if digits.len() < prec {
                        let pad = prec - digits.len();
                        digits = format!("{}{}", "0".repeat(pad), digits);
                    }
                }
                push_formatted_int(&mut out, &digits, prefix, width, left_align, eff_zero);
            }
            b'o' => {
                let prefix = if alt_form && raw != 0 { "0" } else { "" };
                let digits = format!("{raw:o}");
                push_formatted_int(&mut out, &digits, prefix, width, left_align, eff_zero);
            }
            b'c' => {
                out.push((raw & 0xff) as u8);
            }
            other => {
                out.push(b'%');
                out.push(other);
            }
        }
    }

    let copy_len = out.len().min(buf.len());
    buf[..copy_len].copy_from_slice(&out[..copy_len]);
    if copy_len < buf.len() {
        buf[copy_len] = 0;
    }
}

// ============================================================================
// Parent Client Origin Trait & Design Struct
// ============================================================================

/// Mirrors `GM_DesignStruct` (`game/ui/g_menu.h:84-91`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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

/// Safe trait modeling virtual `GM_Component::GetClientOrigin(float &x, float &y)`
/// across parent hierarchies (`GM_Component`, `GM_Nahrada`, `GM_Window`, `GM_WindowScroll`).
pub trait ClientOrigin {
    fn client_origin(&self, menu_screen_scale_y: f32) -> (f32, f32);
}

// ============================================================================
// GM_Component (`game/ui/g_m_comps.h:50-165`)
// ============================================================================

/// Base menu component (`GM_Component`, vtable `0x625ff8`).
#[derive(Debug, Clone, PartialEq, Default)]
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
}

impl GmComponent {
    /// Constructs a component from a `GM_DesignStruct` scaled by `menuScreenScale`.
    pub fn from_design(
        design: &GmDesignStruct,
        scale_x: f32,
        scale_y: f32,
        text: Option<String>,
    ) -> Self {
        let rel_x = design.x * scale_x;
        let rel_y = design.y * scale_y;
        Self {
            id: design.id,
            flags: design.flags,
            text_id: design.text_id,
            text,
            x: rel_x,
            y: rel_y,
            sx: design.sx * scale_x,
            sy: design.sy * scale_y,
            rel_x,
            rel_y,
        }
    }

    pub fn rect(&self) -> UiRect {
        UiRect {
            x: self.x,
            y: self.y,
            sx: self.sx,
            sy: self.sy,
        }
    }

    /// `GM_Component::GetType` (`0x5d9330`, RVA `0x1d9330`, `g_m_comps.h:59`).
    pub fn get_type(&self) -> u32 {
        TYPE_COMPONENT
    }

    /// `GM_Component::GetClientOrigin` (`0x5d9340`, RVA `0x1d9340`, `g_m_comps.h:61-65`).
    pub fn get_client_origin(&self) -> (f32, f32) {
        (self.x, self.y)
    }

    /// `GM_Component::AfterMove` (`0x5d9220`, RVA `0x1d9220`, `g_m_comps.h:69-82`).
    pub fn after_move(
        &mut self,
        _flags: u32,
        parent: Option<&dyn ClientOrigin>,
        menu_screen_scale_y: f32,
    ) {
        if let Some(p) = parent {
            let (px, py) = p.client_origin(menu_screen_scale_y);
            self.x = px + self.rel_x;
            self.y = py + self.rel_y;
        } else {
            self.x = self.rel_x;
            self.y = self.rel_y;
        }
    }

    /// `GM_Component::IsOverActive` (`0x5d9260`, RVA `0x1d9260`, `g_m_comps.h:92-99`).
    pub fn is_over_active(&self, x: f32, y: f32) -> bool {
        let dx = x - self.x;
        let dy = y - self.y;
        !(dx < 0.0 || dx > self.sx || dy < 0.0 || dy > self.sy)
    }

    /// `GM_Component::IsOverClientArea` (`g_m_comps.h:85-91`, identical bounds check).
    pub fn is_over_client_area(&self, x: f32, y: f32) -> bool {
        self.is_over_active(x, y)
    }

    /// `GM_Component::SetText` (`0x5d92c0`, RVA `0x1d92c0`, `g_m_comps.h:109`).
    pub fn set_text(&mut self, text: Option<&str>) {
        self.text = text.map(str::to_owned);
    }

    /// `GM_Component::GetFloat` (`0x5d92e0`, RVA `0x1d92e0`, `g_m_comps.h:113`).
    pub fn get_float(&self) -> f32 {
        0.0
    }

    /// `GM_Component::GetBool` (`0x5d9360`, RVA `0x1d9360`, `g_m_comps.h:117`).
    /// Also shares identical VC6 code with `GM_Component::CanBeParent`.
    pub fn get_bool(&self) -> bool {
        false
    }
}

impl ClientOrigin for GmComponent {
    fn client_origin(&self, _menu_screen_scale_y: f32) -> (f32, f32) {
        self.get_client_origin()
    }
}

// ============================================================================
// GM_Nahrada (`game/ui/g_m_comps.h:198-219`)
// ============================================================================

/// Substitute container component (`GM_Nahrada`, `'xxxx'`, vtable `0x625f78`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmNahrada {
    pub base: GmComponent,
}

impl GmNahrada {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_Nahrada::GetType` (`0x5d92f0`, RVA `0x1d92f0`, `g_m_comps.h:204`).
    pub fn get_type(&self) -> u32 {
        TYPE_NAHRADA
    }

    /// `GM_Nahrada::GetClientOrigin` (`0x5d9300`, RVA `0x1d9300`, `g_m_comps.h:205-211`).
    ///
    /// Starts at `(self.x, self.y)` and delegates to `parent->GetClientOrigin` when a
    /// parent is present.
    pub fn get_client_origin(
        &self,
        parent: Option<&dyn ClientOrigin>,
        menu_screen_scale_y: f32,
    ) -> (f32, f32) {
        let mut x = self.base.x;
        let mut y = self.base.y;
        if let Some(p) = parent {
            let (px, py) = p.client_origin(menu_screen_scale_y);
            x = px;
            y = py;
        }
        (x, y)
    }
}

/// Parented adapter allowing a `GmNahrada` to act as a `ClientOrigin` for nested children.
pub struct ParentedNahrada<'a> {
    pub nahrada: &'a GmNahrada,
    pub parent: Option<&'a dyn ClientOrigin>,
}

impl ClientOrigin for ParentedNahrada<'_> {
    fn client_origin(&self, menu_screen_scale_y: f32) -> (f32, f32) {
        self.nahrada
            .get_client_origin(self.parent, menu_screen_scale_y)
    }
}

// ============================================================================
// GM_UpUp (`game/ui/g_m_comps.h:224-236`)
// ============================================================================

/// Whole-screen root component (`GM_UpUp`, `'upup'`, vtable `0x626078`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmUpUp {
    pub base: GmComponent,
}

impl GmUpUp {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_UpUp::GetType` (`0x5d9430`, RVA `0x1d9430`, `g_m_comps.h:230`).
    pub fn get_type(&self) -> u32 {
        TYPE_UPUP
    }

    /// `GM_UpUp::Draw` (`0x5d9440`, RVA `0x1d9440`, `g_m_comps.h:231-234`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        ctx.set_viewport(0, 0, ctx.scrn_sx, ctx.scrn_sy);
    }
}

// ============================================================================
// GM_Window (`game/ui/g_m_comps.h:241-297`)
// ============================================================================

/// Textured paper window with title bar (`GM_Window`, `'wind'`, vtable `0x6260f8`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmWindow {
    pub base: GmComponent,
}

impl GmWindow {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_Window::GetType` (`0x5d9530`, RVA `0x1d9530`, `g_m_comps.h:247`).
    pub fn get_type(&self) -> u32 {
        TYPE_WINDOW
    }

    /// `GM_Window::GetClientOrigin` (`0x5d9540`, RVA `0x1d9540`, `g_m_comps.h:248-252`).
    pub fn get_client_origin(&self, menu_screen_scale_y: f32) -> (f32, f32) {
        (
            self.base.x,
            menu_screen_scale_y * WINDOW_TITLE_HEIGHT + self.base.y,
        )
    }

    /// `GM_Window::Draw` (`0x5d9570`, RVA `0x1d9570`, `g_m_comps.h:256-296`).
    pub fn draw(&self, draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        ctx.set_viewport(0, 0, ctx.scrn_sx, ctx.scrn_sy);
        let title_sy = ctx.menu_screen_scale_y * WINDOW_TITLE_HEIGHT;
        let text_sy = (f64::from(title_sy) * 0.8) as f32;
        let text_dy = (f64::from(title_sy) * 0.1) as f32;
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        let active_enabled =
            (draw_flags & COMPF_ENABLED) != 0 && (draw_flags & MENUDRAW_ACTIVE_MENU) != 0;
        let text_flags = if (self.base.flags & COMPF_TEXT_CENTER) != 0 {
            OUTTEXT_CENTER
        } else {
            OUTTEXT_INDENT
        };

        let (bottom_color, top_color, text_color) = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0
        {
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

        let bottom_tex = ctx.texture_menu_bottom;
        let top_tex = ctx.texture_menu_top;
        ctx.rectangle_filled(
            UiRect {
                x,
                y: y + title_sy - 1.0,
                sx,
                sy: sy - title_sy,
            },
            bottom_color,
            bottom_tex,
        );
        ctx.rectangle_filled(
            UiRect {
                x,
                y,
                sx,
                sy: title_sy,
            },
            top_color,
            top_tex,
        );
        ctx.out_text(
            self.base.text.as_deref(),
            UiRect {
                x,
                y: y + text_dy,
                sx,
                sy: text_sy,
            },
            text_color,
            text_flags,
            2,
        );
    }
}

impl ClientOrigin for GmWindow {
    fn client_origin(&self, menu_screen_scale_y: f32) -> (f32, f32) {
        self.get_client_origin(menu_screen_scale_y)
    }
}

// ============================================================================
// GM_WindowClean (`game/ui/g_m_comps.h:301-312`) & folded GM_Grid::CanBeParent
// ============================================================================

/// Undrawn container window (`GM_WindowClean`, `'winc'`, vtable `0x626180`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmWindowClean {
    pub base: GmComponent,
}

impl GmWindowClean {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_WindowClean::GetType` (`0x5d9900`, RVA `0x1d9900`, `g_m_comps.h:307`).
    pub fn get_type(&self) -> u32 {
        TYPE_WINDOW_CLEAN
    }

    /// `GM_Grid::CanBeParent` (`0x5d9910`, RVA `0x1d9910`, `g_m_comps.h:2065`),
    /// folded VC6 copy of `GM_WindowClean::CanBeParent` / `GM_Window::CanBeParent` /
    /// `GM_WindowScroll::CanBeParent` / `GM_Nahrada::CanBeParent`.
    pub fn can_be_parent(&self) -> bool {
        true
    }
}

impl ClientOrigin for GmWindowClean {
    fn client_origin(&self, _menu_screen_scale_y: f32) -> (f32, f32) {
        self.base.get_client_origin()
    }
}

// ============================================================================
// GM_WindowScroll (`game/ui/g_m_comps.h:320-476`)
// ============================================================================

/// Scrolled container window with right-edge scrollbar (`GM_WindowScroll`, `'wins'`, vtable `0x626200`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmWindowScroll {
    pub base: GmComponent,
    pub scroll_max: f32,
    pub scroll: f32,
    pub scroll_shown: f32,
    pub bar_width: f32,
}

impl GmWindowScroll {
    /// Mirrors `GM_WindowScroll(GM_DesignStruct *, GM_Component *)`.
    pub fn new(mut base: GmComponent, menu_screen_scale_x: f32) -> Self {
        base.flags |= COMPF_ACTIVATABLE | COMPF_MOUSE_CAPTURE;
        Self {
            base,
            scroll_max: 100.0,
            scroll: 0.0,
            scroll_shown: 0.0,
            bar_width: menu_screen_scale_x * SCROLL_BAR_WIDTH,
        }
    }

    /// Mirrors `GM_WindowScroll(GM_Component *)` (copy constructor keeps source flags).
    pub fn duplicate_from(base: GmComponent, menu_screen_scale_x: f32) -> Self {
        Self {
            base,
            scroll_max: 100.0,
            scroll: 0.0,
            scroll_shown: 0.0,
            bar_width: menu_screen_scale_x * SCROLL_BAR_WIDTH,
        }
    }

    /// `GM_WindowScroll::GetType` (`0x5d9a20`, RVA `0x1d9a20`, `g_m_comps.h:341`).
    pub fn get_type(&self) -> u32 {
        TYPE_WINDOW_SCROLL
    }

    /// `GM_WindowScroll::GetClientOrigin` (`0x5d9a30`, RVA `0x1d9a30`, `g_m_comps.h:344-348`).
    pub fn get_client_origin(&self) -> (f32, f32) {
        (self.base.x, self.base.y - self.scroll_shown)
    }

    /// `GM_WindowScroll::IsOverActive` (`0x5d9a50`, RVA `0x1d9a50`, `g_m_comps.h:350-357`).
    /// Hit-tests the right-edge scroll bar rectangle.
    pub fn is_over_active(&self, x: f32, y: f32) -> bool {
        let dx = x - (self.base.x + self.base.sx - self.bar_width);
        let dy = y - self.base.y;
        !(dx < 0.0 || dx > self.bar_width || dy < 0.0 || dy > self.base.sy)
    }

    /// `GM_WindowScroll::SetFloat` (`0x5d9ab0`, RVA `0x1d9ab0`, `g_m_comps.h:359-366`).
    pub fn set_float(&mut self, value: f32) {
        self.scroll = value;
        if self.scroll < 0.0 {
            self.scroll = 0.0;
        }
        if self.scroll > self.scroll_max {
            self.scroll = self.scroll_max;
        }
    }

    /// `GM_WindowScroll::SetRangeFloat` (`0x5d9af0`, RVA `0x1d9af0`, `g_m_comps.h:368-378`).
    pub fn set_range_float(&mut self, _min: f32, max: f32) {
        self.scroll_max = max;
        if self.scroll_max < 0.0 {
            self.scroll_max = 0.0;
        }
        if self.scroll < 0.0 {
            self.scroll = 0.0;
        }
        if self.scroll > self.scroll_max {
            self.scroll = self.scroll_max;
        }
        self.scroll_shown = self.scroll;
    }

    /// `GM_WindowScroll::GetFloat` (`0x5d9b50`, RVA `0x1d9b50`, `g_m_comps.h:379`).
    pub fn get_float(&self) -> f32 {
        self.scroll
    }

    /// `GM_WindowScroll::GetRangeFloat` (`0x5d9b60`, RVA `0x1d9b60`, `g_m_comps.h:380-384`).
    pub fn get_range_float(&self) -> (f32, f32) {
        (0.0, self.scroll_max)
    }

    /// `GM_WindowScroll::Draw` (`0x5d9b80`, RVA `0x1d9b80`, `g_m_comps.h:387-402`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let thumb_y = if self.scroll_max > 5.0 {
            self.scroll_shown / self.scroll_max * (self.base.sy - self.bar_width * 3.0)
        } else {
            0.0
        };
        let color = if (self.base.flags & COMPF_ACTIVE) != 0 {
            0xffff_0000
        } else {
            0xff7f_7f7f
        };
        let x = self.base.x;
        let y = self.base.y;
        let sx = self.base.sx;
        let sy = self.base.sy;
        let bw = self.bar_width;

        ctx.rectangle_filled(
            UiRect {
                x: x + sx - bw,
                y: y + thumb_y + bw,
                sx: bw,
                sy: bw,
            },
            0xff7f_7f7f,
            None,
        );
        ctx.rectangle(
            UiRect {
                x: x + sx - bw,
                y,
                sx: bw,
                sy,
            },
            0xff00_0000,
        );
        ctx.rectangle(
            UiRect {
                x: x + sx - bw,
                y: y + bw,
                sx: bw,
                sy: sy - 2.0 * bw,
            },
            0xff00_0000,
        );
        ctx.triangle(
            UiRect {
                x: x + sx - bw * 0.75,
                y: y + bw * 0.25,
                sx: bw * 0.5,
                sy: bw * 0.5,
            },
            TRIANGLE_UP,
            color,
        );
        ctx.triangle(
            UiRect {
                x: x + sx - bw * 0.75,
                y: y + sy - bw * 0.75,
                sx: bw * 0.5,
                sy: bw * 0.5,
            },
            TRIANGLE_DOWN,
            color,
        );
        ctx.set_viewport(
            (x + 1.0) as i32,
            (y + 1.0) as i32,
            (sx - bw - 2.0) as i32,
            (sy - 2.0) as i32,
        );
    }

    /// `GM_WindowScroll::Mouse` (`0x5d9e10`, RVA `0x1d9e10`, `g_m_comps.h:434-465`).
    pub fn mouse(&mut self, _x: i32, y: i32, _z: i32, buttons: u32, time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT) != 0 {
            let mouse_y = (y as f32) - self.base.y;
            if mouse_y < self.bar_width {
                self.scroll -= time as f32;
                if self.scroll < 0.0 {
                    self.scroll = 0.0;
                }
                self.scroll_shown = self.scroll;
            } else if mouse_y > self.base.sy - self.bar_width {
                self.scroll += time as f32;
                if self.scroll > self.scroll_max {
                    self.scroll = self.scroll_max;
                }
                self.scroll_shown = self.scroll;
            } else {
                self.scroll = (mouse_y - self.bar_width * 1.5)
                    / (self.base.sy - self.bar_width * 3.0)
                    * self.scroll_max;
                if self.scroll < 0.0 {
                    self.scroll = 0.0;
                }
                if self.scroll > self.scroll_max {
                    self.scroll = self.scroll_max;
                }
                self.scroll_shown = self.scroll;
            }
        }
        0
    }

    /// `GM_WindowScroll::Key` (`0x5d9f00`, RVA `0x1d9f00`, `g_m_comps.h:467-478`).
    pub fn key(&mut self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_UP {
            self.scroll -= self.bar_width;
        }
        if key == DIK_DOWN {
            self.scroll += self.bar_width;
        }
        if self.scroll < 0.0 {
            self.scroll = 0.0;
        }
        if self.scroll > self.scroll_max {
            self.scroll = self.scroll_max;
        }
        self.scroll_shown = self.scroll;
        0
    }
}

impl ClientOrigin for GmWindowScroll {
    fn client_origin(&self, _menu_screen_scale_y: f32) -> (f32, f32) {
        self.get_client_origin()
    }
}

// ============================================================================
// Shared Static-Text Color & Alignment Resolver
// ============================================================================

fn static_text_color_and_align(flags: u32) -> (u32, u32) {
    let color = if (flags & COMPF_ALTERNATE_STYLE) != 0 {
        if (flags & COMPF_ALTERNATE_COLOR) != 0 {
            0xff00_0000
        } else {
            0xffff_ff00
        }
    } else if (flags & COMPF_ALTERNATE_COLOR) != 0 {
        0xffff_ffff
    } else {
        0xff7f_7f7f
    };

    let align = if (flags & COMPF_TEXT_CENTER) != 0 {
        OUTTEXT_CENTER
    } else if (flags & COMPF_TEXT_RIGHT) != 0 {
        OUTTEXT_RIGHT
    } else {
        0
    };

    (color, align)
}

// ============================================================================
// GM_StaticText (`game/ui/g_m_comps.h:481-497`)
// ============================================================================

/// Multi-line static text component (`GM_StaticText`, `'stxt'`, vtable `0x626280`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmStaticText {
    pub base: GmComponent,
}

impl GmStaticText {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_StaticText::GetType` (`0x5da080`, RVA `0x1da080`, `g_m_comps.h:487`).
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT
    }

    /// `GM_StaticText::Draw` (`0x5da090`, RVA `0x1da090`, `g_m_comps.h:488-501`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let (color, align) = static_text_color_and_align(self.base.flags);
        ctx.out_text_multi_line(
            self.base.text.as_deref(),
            self.base.rect(),
            color,
            align,
            self.base.flags & COMPF_FONT,
        );
    }
}

// ============================================================================
// GM_StaticTextMem (`game/ui/g_m_comps.h:505-531`)
// ============================================================================

/// Single-line static text with internal 256-byte buffer (`GM_StaticTextMem`, `'mtxt'`, vtable `0x626300`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextMem {
    pub base: GmComponent,
    pub buffer: [u8; STATICTEXTMEM_SIZE],
}

impl Default for GmStaticTextMem {
    fn default() -> Self {
        Self {
            base: GmComponent::default(),
            buffer: [0u8; STATICTEXTMEM_SIZE],
        }
    }
}

impl GmStaticTextMem {
    pub fn new(base: GmComponent) -> Self {
        Self {
            base,
            buffer: [0u8; STATICTEXTMEM_SIZE],
        }
    }

    /// `GM_StaticTextMem::GetType` (`0x5da1e0`, RVA `0x1da1e0`, `g_m_comps.h:511`).
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_MEM
    }

    /// `GM_StaticTextMem::SetText` (`0x5da1f0`, RVA `0x1da1f0`, `g_m_comps.h:513-517`).
    pub fn set_text(&mut self, text: &str) {
        strncpy_into(&mut self.buffer, text);
        self.base.text = Some(cstr_from_buf(&self.buffer));
    }

    /// `GM_StaticTextMem::Draw` (`0x5da220`, RVA `0x1da220`, `g_m_comps.h:518-531`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let (color, align) = static_text_color_and_align(self.base.flags);
        ctx.out_text(
            self.base.text.as_deref(),
            self.base.rect(),
            color,
            align,
            self.base.flags & COMPF_FONT,
        );
    }
}

// ============================================================================
// GM_StaticTextNum (`game/ui/g_m_comps.h:540-585`) & GM_StaticTextTime (`590-635`)
// ============================================================================

/// Numeric formatted static text (`GM_StaticTextNum`, `'ntxt'`, vtable `0x626380`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextNum {
    pub base: GmComponent,
    pub buffer: [u8; STATICTEXTNUM_SIZE],
}

impl Default for GmStaticTextNum {
    fn default() -> Self {
        Self {
            base: GmComponent::default(),
            buffer: [0u8; STATICTEXTNUM_SIZE],
        }
    }
}

impl GmStaticTextNum {
    pub fn new(base: GmComponent) -> Self {
        Self {
            base,
            buffer: [0u8; STATICTEXTNUM_SIZE],
        }
    }

    pub fn formatted_text(&self) -> String {
        cstr_from_buf(&self.buffer)
    }

    /// `GM_StaticTextNum::GetType` (`0x5da3a0`, RVA `0x1da3a0`, `g_m_comps.h:554`).
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_NUM
    }

    /// `GM_StaticTextNum::SetDword` (`0x5da3b0`, RVA `0x1da3b0`, `g_m_comps.h:555-562`).
    pub fn set_dword(&mut self, value: u32) {
        let fmt = self.base.text.as_deref().unwrap_or("%d.");
        vc6_snprintf_u32(&mut self.buffer, Some(fmt), &[value]);
    }

    /// Draws `buffer` identically to `GM_StaticTextTime::Draw` (`0x5da3f0`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let (color, align) = static_text_color_and_align(self.base.flags);
        let text = cstr_from_buf(&self.buffer);
        ctx.out_text(
            Some(&text),
            self.base.rect(),
            color,
            align,
            self.base.flags & COMPF_FONT,
        );
    }
}

/// Millisecond time formatted static text (`GM_StaticTextTime`, `'htxt'`, vtable `0x626400`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmStaticTextTime {
    pub base: GmComponent,
    pub buffer: [u8; STATICTEXTNUM_SIZE],
}

impl Default for GmStaticTextTime {
    fn default() -> Self {
        Self {
            base: GmComponent::default(),
            buffer: [0u8; STATICTEXTNUM_SIZE],
        }
    }
}

impl GmStaticTextTime {
    pub fn new(base: GmComponent) -> Self {
        Self {
            base,
            buffer: [0u8; STATICTEXTNUM_SIZE],
        }
    }

    pub fn formatted_text(&self) -> String {
        cstr_from_buf(&self.buffer)
    }

    /// `GM_StaticTextTime::GetType` (`0x5da560`, RVA `0x1da560`, `g_m_comps.h:602`).
    pub fn get_type(&self) -> u32 {
        TYPE_STATIC_TEXT_TIME
    }

    /// Formats `value` (ms) as `(minutes, seconds, millis)` via `text` or `"%d:%02d:%03d"`.
    pub fn set_dword(&mut self, value: u32) {
        let fmt = self.base.text.as_deref().unwrap_or("%d:%02d:%03d");
        let mins = value / 60_000;
        let secs = (value / 1_000) % 60;
        let ms = value % 1_000;
        vc6_snprintf_u32(&mut self.buffer, Some(fmt), &[mins, secs, ms]);
    }

    /// `GM_StaticTextTime::Draw` (`0x5da3f0`, RVA `0x1da3f0`, `g_m_comps.h:612-625`),
    /// folded with `GM_StaticTextNum::Draw`.
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let (color, align) = static_text_color_and_align(self.base.flags);
        let text = cstr_from_buf(&self.buffer);
        ctx.out_text(
            Some(&text),
            self.base.rect(),
            color,
            align,
            self.base.flags & COMPF_FONT,
        );
    }
}

// ============================================================================
// GM_Line (`game/ui/g_m_comps.h:635-652`)
// ============================================================================

/// Straight line component (`GM_Line`, `'line'`, vtable `0x626480`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmLine {
    pub base: GmComponent,
}

impl GmLine {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_Line::GetType` (`0x5da6c0`, RVA `0x1da6c0`, `g_m_comps.h:642`).
    pub fn get_type(&self) -> u32 {
        TYPE_LINE
    }

    /// `GM_Line::Draw` (`0x5da6d0`, RVA `0x1da6d0`, `g_m_comps.h:643-649`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let color = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            0xffff_0000
        } else {
            0xff00_0000
        };
        ctx.line(self.base.rect(), color);
    }
}

// ============================================================================
// GM_Rectangle (`game/ui/g_m_comps.h:657-684`)
// ============================================================================

/// Outlined or filled rectangle (`GM_Rectangle`, `'rect'`, vtable `0x626500`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmRectangle {
    pub base: GmComponent,
}

impl GmRectangle {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_Rectangle::GetType` (`0x5da7e0`, RVA `0x1da7e0`, `g_m_comps.h:664`).
    pub fn get_type(&self) -> u32 {
        TYPE_RECTANGLE
    }

    /// `GM_Rectangle::Draw` (`0x5da7f0`, RVA `0x1da7f0`, `g_m_comps.h:665-682`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let rect = self.base.rect();
        if (self.base.flags & COMPF_ALTERNATE_STYLE) != 0 {
            let color = if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
                0xffff_ffff
            } else {
                0xff00_0000
            };
            ctx.rectangle_filled(rect, color, None);
        } else if (self.base.flags & COMPF_ALTERNATE_COLOR) != 0 {
            ctx.rectangle_filled(rect, 0x7f00_0000, None);
        } else {
            ctx.rectangle(rect, 0xff00_0000);
        }
    }
}

// ============================================================================
// GM_Orezavac (`game/ui/g_m_comps.h:689-701`)
// ============================================================================

/// Viewport clipper component (`GM_Orezavac`, `'orez'`, vtable `0x626580`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmOrezavac {
    pub base: GmComponent,
}

impl GmOrezavac {
    pub fn new(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_Orezavac::GetType` (`0x5da930`, RVA `0x1da930`, `g_m_comps.h:696`).
    pub fn get_type(&self) -> u32 {
        TYPE_OREZAVAC
    }

    /// Sets viewport to the component bounds (`g_m_comps.h:697-700`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        ctx.set_viewport(
            self.base.x as i32,
            self.base.y as i32,
            self.base.sx as i32,
            self.base.sy as i32,
        );
    }
}

// ============================================================================
// GM_RectangleTexture (`game/ui/g_m_comps.h:706-745`)
// ============================================================================

/// Textured picture rectangle (`GM_RectangleTexture`, `'rctt'`, vtable `0x626600`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmRectangleTexture {
    pub base: GmComponent,
    pub texture: Option<TextureHandle>,
}

impl GmRectangleTexture {
    pub fn new(base: GmComponent) -> Self {
        Self {
            base,
            texture: None,
        }
    }

    /// Releases any currently owned texture (`~GM_RectangleTexture`).
    pub fn release(&mut self, ctx: &mut MenuGraphicsContext) {
        if let Some(tex) = self.texture.take() {
            ctx.release_texture(tex);
        }
    }

    /// `GM_RectangleTexture::GetType` (`0x5daa60`, RVA `0x1daa60`, `g_m_comps.h:724`).
    pub fn get_type(&self) -> u32 {
        TYPE_RECTANGLE_TEXTURE
    }

    /// `GM_RectangleTexture::Draw` (`0x5daaa0`, RVA `0x1daaa0`, `g_m_comps.h:725-729`).
    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        if self.texture.is_some() {
            ctx.rectangle_filled(self.base.rect(), 0xffff_ffff, self.texture);
        }
    }

    /// `GM_RectangleTexture::SetString` (`0x5daa70`, RVA `0x1daa70`, `g_m_comps.h:731-739`).
    pub fn set_string(&mut self, name: &str, ctx: &mut MenuGraphicsContext) {
        if let Some(tex) = self.texture.take() {
            ctx.release_texture(tex);
        }
        self.texture = ctx.create_texture(name, None, ITC_ALPHA);
    }
}

// ============================================================================
// GM_ProgressBar (`game/ui/g_m_comps.h:750-774`)
// ============================================================================

/// Progress bar component (`GM_ProgressBar`, `'pbar'`, vtable `0x626680`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmProgressBar {
    pub base: GmComponent,
    pub value: f32,
}

impl GmProgressBar {
    pub fn new(base: GmComponent) -> Self {
        Self { base, value: 0.0 }
    }

    /// `GM_ProgressBar::GetType` (`0x5dac60`, RVA `0x1dac60`, `g_m_comps.h:763`).
    pub fn get_type(&self) -> u32 {
        TYPE_PROGRESS_BAR
    }

    pub fn set_float(&mut self, value: f32) {
        self.value = value;
    }

    pub fn draw(&self, _draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let tex = ctx.texture_progress;
        ctx.rectangle_progress(self.base.rect(), 0x5f7f_7f7f, 1.0, tex);
        ctx.rectangle_progress(self.base.rect(), 0xffff_0000, self.value, tex);
    }
}

// ============================================================================
// GM_MenuItem (`game/ui/g_m_comps.h:779-831`) & GM_MenuItemMem (`836-883`)
// ============================================================================

/// Clickable menu item (`GM_MenuItem`, `'item'`, vtable `0x626700`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GmMenuItem {
    pub base: GmComponent,
}

impl GmMenuItem {
    /// Mirrors `GM_MenuItem(GM_DesignStruct *, GM_Component *)` (sets `COMPF_ACTIVATABLE`).
    pub fn new(mut base: GmComponent) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        Self { base }
    }

    /// Mirrors `GM_MenuItem(GM_Component *)`.
    pub fn duplicate_from(base: GmComponent) -> Self {
        Self { base }
    }

    /// `GM_MenuItem::GetType` (`0x5dadb0`, RVA `0x1dadb0`, `g_m_comps.h:788`).
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM
    }

    /// `GM_MenuItem::Draw` (`0x5dadc0`, RVA `0x1dadc0`, `g_m_comps.h:790-811`).
    pub fn draw(&self, draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        let mut text_flags = 0u32;
        if (self.base.flags & COMPF_ACTIVE) != 0 {
            text_flags |= OUTTEXT_UNDERLINE;
        }
        if (self.base.flags & COMPF_TEXT_CENTER) != 0 {
            text_flags |= OUTTEXT_CENTER;
        }
        if (self.base.flags & COMPF_TEXT_RIGHT) != 0 {
            text_flags |= OUTTEXT_RIGHT;
        }
        let color = if (draw_flags & COMPF_ENABLED) != 0 {
            if (self.base.flags & COMPF_TEXT_RED) != 0 {
                0xffff_0000
            } else {
                0xff00_0000
            }
        } else {
            0xff7f_7f7f
        };
        ctx.out_text(
            self.base.text.as_deref(),
            self.base.rect(),
            color,
            text_flags,
            self.base.flags & COMPF_FONT,
        );
    }

    /// `GM_Button::Key` (`0x5daf60`, RVA `0x1daf60`, `g_m_comps.h:2186`), folded copy shared by
    /// `GM_MenuItem::Key`, `GM_MenuItemMem::Key`, `GM_RaceRoundItem::Key`, and `GM_Button::Key`.
    pub fn key(&self, _shift_keys: u32, key: u32) -> u32 {
        if key == DIK_SPACE {
            return self.base.id;
        }
        if key == DIK_RETURN {
            return self.base.id;
        }
        if key == DIK_NUMPADENTER {
            return self.base.id;
        }
        0
    }

    /// `GM_MenuItem::Mouse` (`0x5dae60`, RVA `0x1dae60`, `g_m_comps.h:824-829`).
    pub fn mouse(&self, _x: i32, _y: i32, _z: i32, buttons: u32, _time: u32) -> u32 {
        if (buttons & MENUMOUSE_LEFT_RELEASED) != 0 {
            return self.base.id;
        }
        0
    }
}

/// Menu item with owned 256-byte text buffer (`GM_MenuItemMem`, `'itmm'`, vtable `0x626780`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItemMem {
    pub base: GmComponent,
    pub buffer: [u8; STATICTEXTMEM_SIZE],
}

impl Default for GmMenuItemMem {
    fn default() -> Self {
        Self {
            base: GmComponent::default(),
            buffer: [0u8; STATICTEXTMEM_SIZE],
        }
    }
}

impl GmMenuItemMem {
    pub fn new(mut base: GmComponent) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        Self {
            base,
            buffer: [0u8; STATICTEXTMEM_SIZE],
        }
    }

    /// `GM_MenuItemMem::GetType` (`0x5daf50`, RVA `0x1daf50`, `g_m_comps.h:845`).
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM_MEM
    }

    pub fn set_text(&mut self, text: &str) {
        strncpy_into(&mut self.buffer, text);
        self.base.text = Some(cstr_from_buf(&self.buffer));
    }

    pub fn draw(&self, draw_flags: u32, ctx: &mut MenuGraphicsContext) {
        GmMenuItem {
            base: self.base.clone(),
        }
        .draw(draw_flags, ctx);
    }

    pub fn key(&self, shift_keys: u32, key: u32) -> u32 {
        GmMenuItem {
            base: self.base.clone(),
        }
        .key(shift_keys, key)
    }

    pub fn mouse(&self, x: i32, y: i32, z: i32, buttons: u32, time: u32) -> u32 {
        GmMenuItem {
            base: self.base.clone(),
        }
        .mouse(x, y, z, buttons, time)
    }
}

// ============================================================================
// GM_MenuItemNum (`game/ui/g_m_comps.h:894-942` — Part A entries)
// ============================================================================

/// Numeric menu item (`GM_MenuItemNum`, `'iten'`, vtable `0x626800`).
#[derive(Debug, Clone, PartialEq)]
pub struct GmMenuItemNum {
    pub base: GmComponent,
    pub min_value: u32,
    pub max_value: u32,
    pub value: u32,
    pub buffer: [u8; MENUITEMNUM_SIZE],
}

impl Default for GmMenuItemNum {
    fn default() -> Self {
        Self::new(GmComponent::default())
    }
}

impl GmMenuItemNum {
    /// Mirrors `GM_MenuItemNum(GM_DesignStruct *, GM_Component *)`.
    pub fn new(mut base: GmComponent) -> Self {
        base.flags |= COMPF_ACTIVATABLE;
        let mut buffer = [0u8; MENUITEMNUM_SIZE];
        vc6_snprintf_u32(&mut buffer, base.text.as_deref(), &[0]);
        Self {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer,
        }
    }

    /// Mirrors `GM_MenuItemNum(GM_Component *)`.
    pub fn duplicate_from(base: GmComponent) -> Self {
        let mut buffer = [0u8; MENUITEMNUM_SIZE];
        vc6_snprintf_u32(&mut buffer, base.text.as_deref(), &[0]);
        Self {
            base,
            min_value: 0,
            max_value: 99,
            value: 0,
            buffer,
        }
    }

    pub fn formatted_text(&self) -> String {
        cstr_from_buf(&self.buffer)
    }

    /// `GM_MenuItemNum::GetType` (`0x5db0a0`, RVA `0x1db0a0`, `g_m_comps.h:912`).
    pub fn get_type(&self) -> u32 {
        TYPE_MENU_ITEM_NUM
    }

    /// `GM_MenuItemNum::SetRangeDword` (`0x5db0b0`, RVA `0x1db0b0`, `g_m_comps.h:914-923`).
    pub fn set_range_dword(&mut self, min: u32, max: u32) {
        self.min_value = min;
        self.max_value = max;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        vc6_snprintf_u32(&mut self.buffer, self.base.text.as_deref(), &[self.value]);
    }

    /// `GM_MenuItemNum::SetDword` (`0x5db0f0`, RVA `0x1db0f0`, `g_m_comps.h:925-934`).
    pub fn set_dword(&mut self, value: u32) {
        self.value = value;
        if self.value < self.min_value {
            self.value = self.min_value;
        }
        if self.value > self.max_value {
            self.value = self.max_value;
        }
        vc6_snprintf_u32(&mut self.buffer, self.base.text.as_deref(), &[self.value]);
    }

    pub fn get_dword(&self) -> u32 {
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_f32_eq(actual: f32, expected: f32) {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "expected {expected}, got {actual}"
        );
    }

    fn assert_pair_f32_eq(actual: (f32, f32), expected: (f32, f32)) {
        assert_f32_eq(actual.0, expected.0);
        assert_f32_eq(actual.1, expected.1);
    }

    fn make_base(id: u32, x: f32, y: f32, sx: f32, sy: f32) -> GmComponent {
        GmComponent {
            id,
            flags: COMPF_VISIBLE | COMPF_ENABLED,
            text_id: 0,
            text: None,
            x,
            y,
            sx,
            sy,
            rel_x: x,
            rel_y: y,
        }
    }

    #[test]
    fn gm_component_basic_virtuals_and_hit_test() {
        let mut comp = make_base(42, 100.0, 50.0, 200.0, 30.0);
        assert_eq!(comp.get_type(), TYPE_COMPONENT);
        assert_eq!(comp.get_type(), 0x636f_6d70);
        assert_pair_f32_eq(comp.get_client_origin(), (100.0, 50.0));
        assert_f32_eq(comp.get_float(), 0.0);
        assert!(!comp.get_bool());

        // SetText
        comp.set_text(Some("Play"));
        assert_eq!(comp.text.as_deref(), Some("Play"));
        comp.set_text(None);
        assert_eq!(comp.text, None);

        // IsOverActive inclusive bounds
        assert!(comp.is_over_active(100.0, 50.0));
        assert!(comp.is_over_active(300.0, 80.0));
        assert!(comp.is_over_active(150.0, 65.0));
        assert!(!comp.is_over_active(99.9, 50.0));
        assert!(!comp.is_over_active(300.1, 50.0));
        assert!(!comp.is_over_active(100.0, 49.9));
        assert!(!comp.is_over_active(100.0, 80.1));
    }

    #[test]
    fn gm_component_after_move_and_nahrada_client_origin() {
        let mut child = GmComponent {
            rel_x: 15.0,
            rel_y: 25.0,
            ..make_base(1, 0.0, 0.0, 80.0, 20.0)
        };

        // Without parent: uses rel_x / rel_y directly
        child.after_move(0, None, 1.0);
        assert_pair_f32_eq((child.x, child.y), (15.0, 25.0));

        // With GM_Component parent
        let base_parent = make_base(2, 40.0, 60.0, 300.0, 200.0);
        child.after_move(0, Some(&base_parent), 1.0);
        assert_pair_f32_eq((child.x, child.y), (55.0, 85.0));

        // With GM_Window parent (offsets by scale_y * 40.0)
        let win = GmWindow::new(make_base(3, 100.0, 200.0, 400.0, 300.0));
        assert_eq!(win.get_type(), TYPE_WINDOW);
        assert_pair_f32_eq(win.get_client_origin(1.0), (100.0, 240.0));
        assert_pair_f32_eq(win.get_client_origin(1.5), (100.0, 260.0));
        child.after_move(0, Some(&win), 1.5);
        assert_pair_f32_eq((child.x, child.y), (115.0, 285.0));

        // GM_Nahrada without parent returns own (x, y); with parent delegates to parent
        let nahrada = GmNahrada::new(make_base(4, 12.0, 34.0, 50.0, 50.0));
        assert_eq!(nahrada.get_type(), TYPE_NAHRADA);
        assert_eq!(nahrada.get_type(), 0x7878_7878);
        assert_pair_f32_eq(nahrada.get_client_origin(None, 1.0), (12.0, 34.0));
        assert_pair_f32_eq(nahrada.get_client_origin(Some(&win), 1.0), (100.0, 240.0));

        let parented = ParentedNahrada {
            nahrada: &nahrada,
            parent: Some(&win),
        };
        child.after_move(0, Some(&parented), 1.0);
        assert_pair_f32_eq((child.x, child.y), (115.0, 265.0));
    }

    #[test]
    fn gm_upup_and_window_clean_and_grid_can_be_parent() {
        let up = GmUpUp::new(make_base(1, 0.0, 0.0, 800.0, 600.0));
        assert_eq!(up.get_type(), TYPE_UPUP);
        assert_eq!(up.get_type(), 0x7570_7570);

        let mut ctx = MenuGraphicsContext::new(1024, 768);
        up.draw(MENUDRAW_ALL, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![MenuDrawCmd::SetViewport {
                x: 0,
                y: 0,
                sx: 1024,
                sy: 768,
            }]
        );

        let winc = GmWindowClean::new(make_base(2, 10.0, 20.0, 100.0, 100.0));
        assert_eq!(winc.get_type(), TYPE_WINDOW_CLEAN);
        assert_eq!(winc.get_type(), 0x7769_6e63);
        assert!(winc.can_be_parent());
    }

    #[test]
    fn gm_window_draw_all_four_color_and_alignment_variants() {
        let base = GmComponent {
            flags: COMPF_VISIBLE | COMPF_ENABLED,
            text: Some("Options".to_owned()),
            ..make_base(10, 50.0, 60.0, 400.0, 300.0)
        };
        let win = GmWindow::new(base);
        let mut ctx = MenuGraphicsContext::new(800, 600);

        // 1. Normal color, enabled & active menu, indented title
        win.draw(COMPF_ENABLED | MENUDRAW_ACTIVE_MENU, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![
                MenuDrawCmd::SetViewport {
                    x: 0,
                    y: 0,
                    sx: 800,
                    sy: 600,
                },
                MenuDrawCmd::RectangleFilled {
                    rect: UiRect {
                        x: 50.0,
                        y: 99.0,
                        sx: 400.0,
                        sy: 260.0,
                    },
                    color: 0xffff_ffff,
                    texture: Some(2),
                },
                MenuDrawCmd::RectangleFilled {
                    rect: UiRect {
                        x: 50.0,
                        y: 60.0,
                        sx: 400.0,
                        sy: 40.0,
                    },
                    color: 0xffff_ffff,
                    texture: Some(1),
                },
                MenuDrawCmd::OutText {
                    text: Some("Options".to_owned()),
                    rect: UiRect {
                        x: 50.0,
                        y: 64.0,
                        sx: 400.0,
                        sy: 32.0,
                    },
                    color: 0xffff_ffff,
                    flags: OUTTEXT_INDENT,
                    font: 2,
                },
            ]
        );

        // 2. Normal color, inactive menu (missing MENUDRAW_ACTIVE_MENU)
        ctx.cmds.clear();
        win.draw(COMPF_ENABLED, &mut ctx);
        assert_eq!(
            ctx.cmds[1],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 50.0,
                    y: 99.0,
                    sx: 400.0,
                    sy: 260.0,
                },
                color: 0xff7f_7f7f,
                texture: Some(2),
            }
        );
        assert_eq!(
            ctx.cmds[2],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 50.0,
                    y: 60.0,
                    sx: 400.0,
                    sy: 40.0,
                },
                color: 0xff7f_7f7f,
                texture: Some(1),
            }
        );
        assert_eq!(
            ctx.cmds[3],
            MenuDrawCmd::OutText {
                text: Some("Options".to_owned()),
                rect: UiRect {
                    x: 50.0,
                    y: 64.0,
                    sx: 400.0,
                    sy: 32.0,
                },
                color: 0xff7f_7f7f,
                flags: OUTTEXT_INDENT,
                font: 2,
            }
        );

        // 3. Alternate color, enabled & active menu, centered title
        let mut alt_win = win;
        alt_win.base.flags |= COMPF_ALTERNATE_COLOR | COMPF_TEXT_CENTER;
        ctx.cmds.clear();
        alt_win.draw(COMPF_ENABLED | MENUDRAW_ACTIVE_MENU, &mut ctx);
        assert_eq!(
            ctx.cmds[1],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 50.0,
                    y: 99.0,
                    sx: 400.0,
                    sy: 260.0,
                },
                color: 0x7f00_0000,
                texture: Some(2),
            }
        );
        assert_eq!(
            ctx.cmds[2],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 50.0,
                    y: 60.0,
                    sx: 400.0,
                    sy: 40.0,
                },
                color: 0x7fff_ffff,
                texture: Some(1),
            }
        );
        assert_eq!(
            ctx.cmds[3],
            MenuDrawCmd::OutText {
                text: Some("Options".to_owned()),
                rect: UiRect {
                    x: 50.0,
                    y: 64.0,
                    sx: 400.0,
                    sy: 32.0,
                },
                color: 0xffff_ffff,
                flags: OUTTEXT_CENTER,
                font: 2,
            }
        );

        // 4. Alternate color, disabled
        ctx.cmds.clear();
        alt_win.draw(MENUDRAW_ACTIVE_MENU, &mut ctx);
        assert_eq!(
            ctx.cmds[1],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 50.0,
                    y: 99.0,
                    sx: 400.0,
                    sy: 260.0,
                },
                color: 0x7f7f_7f7f,
                texture: Some(2),
            }
        );
        assert_eq!(
            ctx.cmds[2],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 50.0,
                    y: 60.0,
                    sx: 400.0,
                    sy: 40.0,
                },
                color: 0x7f7f_7f7f,
                texture: Some(1),
            }
        );
        assert_eq!(
            ctx.cmds[3],
            MenuDrawCmd::OutText {
                text: Some("Options".to_owned()),
                rect: UiRect {
                    x: 50.0,
                    y: 64.0,
                    sx: 400.0,
                    sy: 32.0,
                },
                color: 0xff7f_7f7f,
                flags: OUTTEXT_CENTER,
                font: 2,
            }
        );
    }

    #[test]
    fn gm_window_scroll_all_ten_methods() {
        let mut ws = GmWindowScroll::new(make_base(20, 100.0, 50.0, 200.0, 160.0), 1.0);
        assert_eq!(ws.get_type(), TYPE_WINDOW_SCROLL);
        assert_eq!(ws.get_type(), 0x7769_6e73);
        assert_ne!(ws.base.flags & COMPF_ACTIVATABLE, 0);
        assert_ne!(ws.base.flags & COMPF_MOUSE_CAPTURE, 0);
        assert_f32_eq(ws.bar_width, 20.0);
        assert_pair_f32_eq(ws.get_range_float(), (0.0, 100.0));
        assert_f32_eq(ws.get_float(), 0.0);
        assert_pair_f32_eq(ws.get_client_origin(), (100.0, 50.0));

        // IsOverActive hits only the right-edge bar [280, 300] x [50, 210]
        assert!(ws.is_over_active(280.0, 50.0));
        assert!(ws.is_over_active(300.0, 210.0));
        assert!(!ws.is_over_active(279.9, 100.0));
        assert!(!ws.is_over_active(300.1, 100.0));
        assert!(!ws.is_over_active(290.0, 49.9));
        assert!(!ws.is_over_active(290.0, 210.1));

        // SetFloat clamps to [0, scroll_max] without changing scroll_shown
        ws.set_float(45.0);
        assert_f32_eq(ws.get_float(), 45.0);
        assert_f32_eq(ws.scroll_shown, 0.0);
        ws.set_float(-10.0);
        assert_f32_eq(ws.get_float(), 0.0);
        ws.set_float(999.0);
        assert_f32_eq(ws.get_float(), 100.0);

        // SetRangeFloat ignores min, clamps max >= 0, clamps scroll, syncs scroll_shown
        ws.set_range_float(50.0, 80.0);
        assert_pair_f32_eq(ws.get_range_float(), (0.0, 80.0));
        assert_f32_eq(ws.get_float(), 80.0);
        assert_f32_eq(ws.scroll_shown, 80.0);
        assert_pair_f32_eq(ws.get_client_origin(), (100.0, -30.0));

        ws.set_range_float(0.0, -5.0);
        assert_pair_f32_eq(ws.get_range_float(), (0.0, 0.0));
        assert_f32_eq(ws.get_float(), 0.0);
        assert_f32_eq(ws.scroll_shown, 0.0);

        // Draw when scroll_max <= 5.0 keeps thumb_y == 0.0 and inactive arrows grey
        ws.set_range_float(0.0, 5.0);
        ws.set_float(5.0);
        ws.scroll_shown = 5.0;
        let mut ctx = MenuGraphicsContext::new(800, 600);
        ws.draw(MENUDRAW_ALL, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![
                MenuDrawCmd::RectangleFilled {
                    rect: UiRect {
                        x: 280.0,
                        y: 70.0,
                        sx: 20.0,
                        sy: 20.0,
                    },
                    color: 0xff7f_7f7f,
                    texture: None,
                },
                MenuDrawCmd::Rectangle {
                    rect: UiRect {
                        x: 280.0,
                        y: 50.0,
                        sx: 20.0,
                        sy: 160.0,
                    },
                    color: 0xff00_0000,
                },
                MenuDrawCmd::Rectangle {
                    rect: UiRect {
                        x: 280.0,
                        y: 70.0,
                        sx: 20.0,
                        sy: 120.0,
                    },
                    color: 0xff00_0000,
                },
                MenuDrawCmd::Triangle {
                    rect: UiRect {
                        x: 285.0,
                        y: 55.0,
                        sx: 10.0,
                        sy: 10.0,
                    },
                    direction: TRIANGLE_UP,
                    color: 0xff7f_7f7f,
                },
                MenuDrawCmd::Triangle {
                    rect: UiRect {
                        x: 285.0,
                        y: 195.0,
                        sx: 10.0,
                        sy: 10.0,
                    },
                    direction: TRIANGLE_DOWN,
                    color: 0xff7f_7f7f,
                },
                MenuDrawCmd::SetViewport {
                    x: 101,
                    y: 51,
                    sx: 178,
                    sy: 158,
                },
            ]
        );

        // Draw when scroll_max > 5.0 and active uses red arrows and proportional thumb_y
        ws.base.flags |= COMPF_ACTIVE;
        ws.set_range_float(0.0, 200.0);
        ws.set_float(100.0);
        ws.scroll_shown = 100.0;
        ctx.cmds.clear();
        ws.draw(MENUDRAW_ALL, &mut ctx);
        // thumb_y = 100 / 200 * (160 - 60) = 50 -> y + thumb_y + bar_width = 120
        assert_eq!(
            ctx.cmds[0],
            MenuDrawCmd::RectangleFilled {
                rect: UiRect {
                    x: 280.0,
                    y: 120.0,
                    sx: 20.0,
                    sy: 20.0,
                },
                color: 0xff7f_7f7f,
                texture: None,
            }
        );
        assert_eq!(
            ctx.cmds[3],
            MenuDrawCmd::Triangle {
                rect: UiRect {
                    x: 285.0,
                    y: 55.0,
                    sx: 10.0,
                    sy: 10.0,
                },
                direction: TRIANGLE_UP,
                color: 0xffff_0000,
            }
        );
        assert_eq!(
            ctx.cmds[4],
            MenuDrawCmd::Triangle {
                rect: UiRect {
                    x: 285.0,
                    y: 195.0,
                    sx: 10.0,
                    sy: 10.0,
                },
                direction: TRIANGLE_DOWN,
                color: 0xffff_0000,
            }
        );

        // Key: DIK_UP / DIK_DOWN move by bar_width and sync scroll_shown
        assert_eq!(ws.key(0, DIK_UP), 0);
        assert_f32_eq(ws.get_float(), 80.0);
        assert_f32_eq(ws.scroll_shown, 80.0);
        assert_eq!(ws.key(0, DIK_DOWN), 0);
        assert_f32_eq(ws.get_float(), 100.0);
        assert_f32_eq(ws.scroll_shown, 100.0);

        // Key clamps at bounds even for unrelated key
        ws.scroll = 250.0;
        assert_eq!(ws.key(0, 0), 0);
        assert_f32_eq(ws.get_float(), 200.0);
        assert_f32_eq(ws.scroll_shown, 200.0);

        // Mouse: without MENUMOUSE_LEFT does nothing
        assert_eq!(ws.mouse(0, 55, 0, 0, 30), 0);
        assert_f32_eq(ws.get_float(), 200.0);

        // Mouse: upper arrow (mouse_y < 20) scrolls up by time
        assert_eq!(ws.mouse(0, 60, 0, MENUMOUSE_LEFT, 50), 0);
        assert_f32_eq(ws.get_float(), 150.0);
        assert_f32_eq(ws.scroll_shown, 150.0);

        // Mouse: lower arrow (mouse_y > 140) scrolls down by time, clamped to scroll_max
        assert_eq!(ws.mouse(0, 200, 0, MENUMOUSE_LEFT, 80), 0);
        assert_f32_eq(ws.get_float(), 200.0);
        assert_f32_eq(ws.scroll_shown, 200.0);

        // Mouse: middle track (mouse_y = 80 => (80 - 30) / (160 - 60) * 200 = 100)
        assert_eq!(ws.mouse(0, 130, 0, MENUMOUSE_LEFT, 16), 0);
        assert_f32_eq(ws.get_float(), 100.0);
        assert_f32_eq(ws.scroll_shown, 100.0);

        // Mouse: top edge of track clamps to 0.0
        assert_eq!(ws.mouse(0, 72, 0, MENUMOUSE_LEFT, 16), 0);
        assert_f32_eq(ws.get_float(), 0.0);
        assert_f32_eq(ws.scroll_shown, 0.0);
    }

    #[test]
    fn gm_static_text_and_mem_draw_and_set_text() {
        let mut ctx = MenuGraphicsContext::new(800, 600);

        // GM_StaticText
        let mut st = GmStaticText::new(GmComponent {
            flags: 3, // font 3, normal style/color => grey 0xff7f7f7f
            text: Some("Line 1\nLine 2".to_owned()),
            ..make_base(30, 10.0, 20.0, 300.0, 100.0)
        });
        assert_eq!(st.get_type(), TYPE_STATIC_TEXT);
        assert_eq!(st.get_type(), 0x7374_7874);

        st.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds[0],
            MenuDrawCmd::OutTextMultiLine {
                text: Some("Line 1\nLine 2".to_owned()),
                rect: UiRect {
                    x: 10.0,
                    y: 20.0,
                    sx: 300.0,
                    sy: 100.0,
                },
                color: 0xff7f_7f7f,
                flags: 0,
                font: 3,
            }
        );

        // Normal style + alternate color => white, right-aligned
        st.base.flags = COMPF_ALTERNATE_COLOR | COMPF_TEXT_RIGHT | 1;
        ctx.cmds.clear();
        st.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds[0],
            MenuDrawCmd::OutTextMultiLine {
                text: Some("Line 1\nLine 2".to_owned()),
                rect: st.base.rect(),
                color: 0xffff_ffff,
                flags: OUTTEXT_RIGHT,
                font: 1,
            }
        );

        // Alternate style + normal color => yellow, center takes priority over right
        st.base.flags = COMPF_ALTERNATE_STYLE | COMPF_TEXT_CENTER | COMPF_TEXT_RIGHT | 2;
        ctx.cmds.clear();
        st.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds[0],
            MenuDrawCmd::OutTextMultiLine {
                text: Some("Line 1\nLine 2".to_owned()),
                rect: st.base.rect(),
                color: 0xffff_ff00,
                flags: OUTTEXT_CENTER,
                font: 2,
            }
        );

        // Alternate style + alternate color => black
        st.base.flags = COMPF_ALTERNATE_STYLE | COMPF_ALTERNATE_COLOR;
        ctx.cmds.clear();
        st.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds[0],
            MenuDrawCmd::OutTextMultiLine {
                text: Some("Line 1\nLine 2".to_owned()),
                rect: st.base.rect(),
                color: 0xff00_0000,
                flags: 0,
                font: 0,
            }
        );

        // GM_StaticTextMem
        let mut stm = GmStaticTextMem::new(GmComponent {
            flags: COMPF_ALTERNATE_COLOR | COMPF_TEXT_CENTER | 1,
            ..make_base(31, 5.0, 6.0, 120.0, 20.0)
        });
        assert_eq!(stm.get_type(), TYPE_STATIC_TEXT_MEM);
        assert_eq!(stm.get_type(), 0x6d74_7874);

        stm.set_text("Tommy Angelo");
        assert_eq!(stm.base.text.as_deref(), Some("Tommy Angelo"));
        assert_eq!(&stm.buffer[..12], b"Tommy Angelo");
        assert_eq!(stm.buffer[12], 0);
        assert_eq!(stm.buffer[STATICTEXTMEM_SIZE - 1], 0);

        ctx.cmds.clear();
        stm.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds[0],
            MenuDrawCmd::OutText {
                text: Some("Tommy Angelo".to_owned()),
                rect: stm.base.rect(),
                color: 0xffff_ffff,
                flags: OUTTEXT_CENTER,
                font: 1,
            }
        );

        // Oversized input is safely truncated to STATICTEXTMEM_SIZE (256) bytes
        let long = "A".repeat(300);
        stm.set_text(&long);
        assert!(stm.buffer.iter().all(|&b| b == b'A'));
        assert_eq!(stm.base.text.as_deref().map(str::len), Some(256));
    }

    #[test]
    fn gm_static_text_num_and_time_formatting_and_draw() {
        let mut num = GmStaticTextNum::new(GmComponent {
            flags: COMPF_ALTERNATE_STYLE | COMPF_ALTERNATE_COLOR | COMPF_TEXT_RIGHT | 2,
            ..make_base(32, 0.0, 0.0, 100.0, 20.0)
        });
        assert_eq!(num.get_type(), TYPE_STATIC_TEXT_NUM);
        assert_eq!(num.get_type(), 0x6e74_7874);
        assert_eq!(num.formatted_text(), "");

        // Default format "%d." when text is None
        num.set_dword(7);
        assert_eq!(num.formatted_text(), "7.");
        num.set_dword(u32::MAX);
        assert_eq!(num.formatted_text(), "-1.");

        // Custom format string
        num.base.set_text(Some("Rank #%02d"));
        num.set_dword(3);
        assert_eq!(num.formatted_text(), "Rank #03");

        // Truncation at STATICTEXTNUM_SIZE (32 bytes)
        num.base.set_text(Some("012345678901234567890123456789_%d"));
        num.set_dword(999);
        assert_eq!(num.formatted_text().len(), STATICTEXTNUM_SIZE);

        // GM_StaticTextTime
        let mut tm = GmStaticTextTime::new(GmComponent {
            flags: COMPF_ALTERNATE_STYLE | COMPF_TEXT_CENTER | 1,
            ..make_base(33, 20.0, 30.0, 150.0, 24.0)
        });
        assert_eq!(tm.get_type(), TYPE_STATIC_TEXT_TIME);
        assert_eq!(tm.get_type(), 0x6874_7874);

        tm.set_dword(125_042); // 2m 5s 42ms
        assert_eq!(tm.formatted_text(), "2:05:042");

        let mut ctx = MenuGraphicsContext::new(800, 600);
        tm.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![MenuDrawCmd::OutText {
                text: Some("2:05:042".to_owned()),
                rect: tm.base.rect(),
                color: 0xffff_ff00,
                flags: OUTTEXT_CENTER,
                font: 1,
            }]
        );
    }

    #[test]
    fn gm_line_rectangle_orezavac_texture_and_progressbar() {
        let mut ctx = MenuGraphicsContext::new(800, 600);

        // GM_Line
        let mut line = GmLine::new(make_base(40, 10.0, 20.0, 100.0, 0.0));
        assert_eq!(line.get_type(), TYPE_LINE);
        assert_eq!(line.get_type(), 0x6c69_6e65);
        line.draw(0, &mut ctx);
        line.base.flags |= COMPF_ALTERNATE_COLOR;
        line.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![
                MenuDrawCmd::Line {
                    rect: line.base.rect(),
                    color: 0xff00_0000,
                },
                MenuDrawCmd::Line {
                    rect: line.base.rect(),
                    color: 0xffff_0000,
                },
            ]
        );

        // GM_Rectangle: all 4 flag combinations
        let mut rect = GmRectangle::new(GmComponent {
            flags: 0,
            ..make_base(41, 1.0, 2.0, 30.0, 40.0)
        });
        assert_eq!(rect.get_type(), TYPE_RECTANGLE);
        assert_eq!(rect.get_type(), 0x7265_6374);
        ctx.cmds.clear();
        rect.draw(0, &mut ctx);
        rect.base.flags = COMPF_ALTERNATE_COLOR;
        rect.draw(0, &mut ctx);
        rect.base.flags = COMPF_ALTERNATE_STYLE;
        rect.draw(0, &mut ctx);
        rect.base.flags = COMPF_ALTERNATE_STYLE | COMPF_ALTERNATE_COLOR;
        rect.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![
                MenuDrawCmd::Rectangle {
                    rect: rect.base.rect(),
                    color: 0xff00_0000,
                },
                MenuDrawCmd::RectangleFilled {
                    rect: rect.base.rect(),
                    color: 0x7f00_0000,
                    texture: None,
                },
                MenuDrawCmd::RectangleFilled {
                    rect: rect.base.rect(),
                    color: 0xff00_0000,
                    texture: None,
                },
                MenuDrawCmd::RectangleFilled {
                    rect: rect.base.rect(),
                    color: 0xffff_ffff,
                    texture: None,
                },
            ]
        );

        // GM_Orezavac
        let orez = GmOrezavac::new(make_base(42, 12.5, 24.9, 300.0, 200.0));
        assert_eq!(orez.get_type(), TYPE_OREZAVAC);
        assert_eq!(orez.get_type(), 0x6f72_657a);

        // GM_RectangleTexture
        let mut rctt = GmRectangleTexture::new(make_base(43, 50.0, 60.0, 128.0, 128.0));
        assert_eq!(rctt.get_type(), TYPE_RECTANGLE_TEXTURE);
        assert_eq!(rctt.get_type(), 0x7263_7474);

        // No draw when texture is None
        ctx.cmds.clear();
        rctt.draw(0, &mut ctx);
        assert!(ctx.cmds.is_empty());

        // SetString creates with ITC_ALPHA and draws white textured rect
        rctt.set_string("maps\\car01.bmp", &mut ctx);
        assert_eq!(rctt.texture, Some(100));
        assert_eq!(
            ctx.created_textures,
            vec![CreatedTextureRecord {
                handle: 100,
                name: "maps\\car01.bmp".to_owned(),
                alpha_name: None,
                flags: ITC_ALPHA,
            }]
        );
        rctt.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![MenuDrawCmd::RectangleFilled {
                rect: rctt.base.rect(),
                color: 0xffff_ffff,
                texture: Some(100),
            }]
        );

        // Replacing texture releases previous handle first
        rctt.set_string("maps\\car02.bmp", &mut ctx);
        assert_eq!(rctt.texture, Some(101));
        assert_eq!(ctx.released_textures, vec![100]);

        // Creation failure releases previous handle and leaves texture None
        ctx.fail_texture_creation = true;
        rctt.set_string("maps\\missing.bmp", &mut ctx);
        assert_eq!(rctt.texture, None);
        assert_eq!(ctx.released_textures, vec![100, 101]);

        // GM_ProgressBar
        let pbar = GmProgressBar::new(make_base(44, 0.0, 0.0, 200.0, 16.0));
        assert_eq!(pbar.get_type(), TYPE_PROGRESS_BAR);
        assert_eq!(pbar.get_type(), 0x7062_6172);
    }

    #[test]
    fn gm_menu_item_mem_key_and_num_setters() {
        let mut ctx = MenuGraphicsContext::new(800, 600);

        // GM_MenuItem
        let mut item = GmMenuItem::new(GmComponent {
            flags: COMPF_ACTIVE | COMPF_TEXT_CENTER | COMPF_TEXT_RIGHT | 2,
            text: Some("Start Game".to_owned()),
            ..make_base(990_103, 100.0, 200.0, 250.0, 30.0)
        });
        assert_eq!(item.get_type(), TYPE_MENU_ITEM);
        assert_eq!(item.get_type(), 0x6974_656d);
        assert_ne!(item.base.flags & COMPF_ACTIVATABLE, 0);

        // Draw enabled normal (black), enabled red, disabled (grey even if red flag set)
        item.draw(COMPF_ENABLED, &mut ctx);
        item.base.flags |= COMPF_TEXT_RED;
        item.draw(COMPF_ENABLED, &mut ctx);
        item.draw(0, &mut ctx);
        assert_eq!(
            ctx.cmds,
            vec![
                MenuDrawCmd::OutText {
                    text: Some("Start Game".to_owned()),
                    rect: item.base.rect(),
                    color: 0xff00_0000,
                    flags: OUTTEXT_UNDERLINE | OUTTEXT_CENTER | OUTTEXT_RIGHT,
                    font: 2,
                },
                MenuDrawCmd::OutText {
                    text: Some("Start Game".to_owned()),
                    rect: item.base.rect(),
                    color: 0xffff_0000,
                    flags: OUTTEXT_UNDERLINE | OUTTEXT_CENTER | OUTTEXT_RIGHT,
                    font: 2,
                },
                MenuDrawCmd::OutText {
                    text: Some("Start Game".to_owned()),
                    rect: item.base.rect(),
                    color: 0xff7f_7f7f,
                    flags: OUTTEXT_UNDERLINE | OUTTEXT_CENTER | OUTTEXT_RIGHT,
                    font: 2,
                },
            ]
        );

        // Mouse clicks only on MENUMOUSE_LEFT_RELEASED
        assert_eq!(item.mouse(0, 0, 0, 0, 0), 0);
        assert_eq!(item.mouse(0, 0, 0, MENUMOUSE_LEFT, 0), 0);
        assert_eq!(item.mouse(0, 0, 0, MENUMOUSE_LEFT_PRESSED, 0), 0);
        assert_eq!(item.mouse(0, 0, 0, MENUMOUSE_LEFT_RELEASED, 0), 990_103);

        // Folded GM_Button::Key / GM_MenuItem::Key
        assert_eq!(item.key(0, DIK_SPACE), 990_103);
        assert_eq!(item.key(0, DIK_RETURN), 990_103);
        assert_eq!(item.key(0, DIK_NUMPADENTER), 990_103);
        assert_eq!(item.key(0, DIK_UP), 0);
        assert_eq!(item.key(0, DIK_DOWN), 0);
        assert_eq!(item.key(0, 0), 0);

        // GM_MenuItemMem
        let mut mem = GmMenuItemMem::new(make_base(500, 0.0, 0.0, 100.0, 20.0));
        assert_eq!(mem.get_type(), TYPE_MENU_ITEM_MEM);
        assert_eq!(mem.get_type(), 0x6974_6d6d);
        mem.set_text("Custom Item");
        assert_eq!(mem.base.text.as_deref(), Some("Custom Item"));

        // GM_MenuItemNum: GetType, SetRangeDword, SetDword
        let mut item_num = GmMenuItemNum::new(GmComponent {
            text: Some("Laps: %d".to_owned()),
            ..make_base(600, 10.0, 10.0, 200.0, 24.0)
        });
        assert_eq!(item_num.get_type(), TYPE_MENU_ITEM_NUM);
        assert_eq!(item_num.get_type(), 0x6974_656e);
        assert_eq!(item_num.min_value, 0);
        assert_eq!(item_num.max_value, 99);
        assert_eq!(item_num.get_dword(), 0);
        assert_eq!(item_num.formatted_text(), "Laps: 0");

        // SetRangeDword raises value to new min and reformats
        item_num.set_range_dword(3, 10);
        assert_eq!(item_num.min_value, 3);
        assert_eq!(item_num.max_value, 10);
        assert_eq!(item_num.get_dword(), 3);
        assert_eq!(item_num.formatted_text(), "Laps: 3");

        // SetDword clamps below min, inside range, and above max
        item_num.set_dword(1);
        assert_eq!(item_num.get_dword(), 3);
        assert_eq!(item_num.formatted_text(), "Laps: 3");
        item_num.set_dword(7);
        assert_eq!(item_num.get_dword(), 7);
        assert_eq!(item_num.formatted_text(), "Laps: 7");
        item_num.set_dword(42);
        assert_eq!(item_num.get_dword(), 10);
        assert_eq!(item_num.formatted_text(), "Laps: 10");

        // SetRangeDword lowers value to new max and reformats
        item_num.set_range_dword(1, 5);
        assert_eq!(item_num.get_dword(), 5);
        assert_eq!(item_num.formatted_text(), "Laps: 5");

        // Inverted range (min > max) follows exact VC6 two-if order: max wins without panic
        item_num.set_range_dword(20, 12);
        assert_eq!(item_num.get_dword(), 12);
        assert_eq!(item_num.formatted_text(), "Laps: 12");
    }
}
