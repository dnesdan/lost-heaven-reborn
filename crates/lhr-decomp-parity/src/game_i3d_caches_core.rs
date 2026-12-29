#![forbid(unsafe_code)]
//! Remaining `Game.exe` `C_I3D_cache`, `C_str`/`C_fstr`, `C_chunk_allocator`,
//! `C_racecam`, and `C_controls` core wrappers -- ported from `mafia-re`.
//!
//! Self-contained safe Rust port of all 43 `Game.exe` functions in Wave 13
//! slice 100 (`common/C_str.h`, `game/C_chunk.h`, `game/C_fstr.h`,
//! `game/I3D_cache.h`, `game/camera/c_racecam.cpp`, `game/input/controls.cpp`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Defensive Caps & Engine Constants
// ---------------------------------------------------------------------------

/// Maximum byte length allowed for a `CStr` buffer (1 MiB).
const MAX_CSTR_BYTES: usize = 1024 * 1024;
/// Maximum formatted length of `CFstr` (`sizeof(buf) - 1 = 1023`, `game/C_fstr.h`).
pub const MAX_FSTR_LEN: usize = 1023;
/// Maximum format specifier iterations in `CFstr::format`.
const MAX_FMT_STEPS: usize = 4096;
/// Maximum mask comparison steps in `CStr::match_mask`.
const MAX_MATCH_STEPS: usize = MAX_CSTR_BYTES + 1;
/// Maximum elements per single `ChunkIntAllocator::allocate` call.
const MAX_CHUNK_ALLOC_ELEMENTS: usize = 1024 * 1024;
/// Maximum live allocations tracked in `ChunkIntAllocator`.
const MAX_CHUNK_ALLOC_SLOTS: usize = 65_536;
/// Default cache capacity (`0x100`, `game/I3D_cache.h`).
pub const DEFAULT_CACHE_SIZE: usize = 0x100;
/// Maximum cache capacity cap to guard against unbounded allocation.
const MAX_CACHE_CAPACITY: usize = 65_536;
/// Maximum search directories stored in a cache.
const MAX_CACHE_DIRS: usize = 1024;
/// Maximum race cameras registered in `GameCameraState`.
const MAX_RACE_CAMERAS: usize = 4096;
/// Maximum controls stored in `Controls`.
const MAX_CONTROLS: usize = 4096;
/// Maximum joysticks tracked in `Controls`.
const MAX_JOYS: usize = 64;

/// `LS3D_RESULT` codes (`ls3df/ls3df.h`).
pub const I3D_OK: u32 = 0;
pub const I3DERR_NOFILE: u32 = 0x8000_0001;
pub const I3DERR_OUTOFMEM: u32 = 0x8000_0002;
pub const I3DERR_GENERIC: u32 = 0x8000_0005;
pub const I3DERR_INVALIDPARAMS: u32 = 0x8000_0007;
pub const I3DERR_FILECORRUPTED: u32 = 0x8000_000a;

/// Loader flags (`game/I3D_cache.h`).
pub const I3DLOAD_ERRORS: u32 = 0x4;
pub const I3DLOAD_BUILD_SECTORS: u32 = 0x10;
/// Error callback message id (`game/I3D_cache.h`).
pub const CBM_ERROR: u32 = 0x10;

/// Actor types and states (`game/actors/C_actor.h`).
pub const ACTOR_ACTOR: u32 = 1;
pub const ACTOR_CAR: u32 = 4;
pub const ACTOR_RACECAM: u32 = 0x1c;
pub const ACTOR_ACTOR_SHOT: u32 = 0x21;

pub const ACTSTATE_ACTIVE: u32 = 0;
pub const ACTSTATE_INACTIVE: u32 = 1;
pub const ACTSTATE_NONE: u32 = 2;

/// Controls constants (`game/input/controls.h`, `ls3df/IGraph/IGraph.h`, `ijoy/ijoy.h`).
pub const MAX_CONTROL_KEYS: usize = 64;
pub const MAX_CONTROL_NAME_LEN: usize = 31;

pub const CONTROL_AXIS_FULL: i32 = 0;
pub const CONTROL_AXIS_POSITIVE: i32 = 1;
pub const CONTROL_AXIS_NEGATIVE: i32 = 2;
pub const CONTROL_AXIS_PEDAL: i32 = 3;

pub const CONTROL_NONE: u16 = 0;
pub const CONTROL_KEY: u16 = 1;
pub const CONTROL_MOUSE: u16 = 2;
pub const CONTROL_JOY: u16 = 3;

pub const MOUSE_AXIS_X: usize = 0;
pub const MOUSE_AXIS_Y: usize = 1;
pub const MOUSE_AXIS_Z: usize = 2;
pub const NUM_MOUSE_AXES: usize = 3;

pub const MBUT_LEFT: u16 = 1;
pub const MBUT_RIGHT: u16 = 2;
pub const MBUT_MIDDLE: u16 = 4;

pub const CONTROL_MOUSE_X: u16 = 0x100;
pub const CONTROL_MOUSE_Y: u16 = 0x200;
pub const CONTROL_MOUSE_Z: u16 = 0x300;

pub const CONTROL_JOY_BUTTON: u16 = 0x100;
pub const CONTROL_JOY_POV: u16 = 0x200;

pub const CONTROL_POV_UP: i32 = 1;
pub const CONTROL_POV_RIGHT: i32 = 2;
pub const CONTROL_POV_DOWN: i32 = 4;
pub const CONTROL_POV_LEFT: i32 = 8;

pub const LASTINPUT_NO_MOUSE_AXES: u32 = 0x1;
pub const LASTINPUT_NO_JOY_AXES: u32 = 0x2;
pub const LASTINPUT_NO_MOUSE_BUTTONS: u32 = 0x4;
pub const LASTINPUT_NO_JOY_BUTTONS: u32 = 0x8;
pub const LASTINPUT_NO_POVS: u32 = 0x10;
pub const LASTINPUT_NO_KEYS: u32 = 0x20;
pub const LASTINPUT_NO_RAW_AXES: u32 = 0x80;

pub const CONTROLS_PRESSED: u32 = 1;
pub const MOUSE_MOVE_MIN: i32 = 10;

/// Shift key bits returned by `IGraph::GetShiftKeys`.
pub const SKEY_LSHIFT: u32 = 0x20;
pub const SKEY_RSHIFT: u32 = 0x40;
pub const SKEY_LCTRL: u32 = 0x80;
pub const SKEY_RCTRL: u32 = 0x100;
pub const SKEY_LALT: u32 = 0x200;
pub const SKEY_RALT: u32 = 0x400;

/// DirectInput scancodes (`dinput.h`).
pub const DIK_LCONTROL: u16 = 0x1d;
pub const DIK_LSHIFT: u16 = 0x2a;
pub const DIK_RSHIFT: u16 = 0x36;
pub const DIK_LMENU: u16 = 0x38;
pub const DIK_RCONTROL: u16 = 0x9d;
pub const DIK_RMENU: u16 = 0xb8;

/// Joystick axis indices & flags (`ijoy/ijoy.h`).
pub const JOY_X: usize = 0;
pub const JOY_Y: usize = 1;
pub const JOY_Z: usize = 2;
pub const JOY_RX: usize = 3;
pub const JOY_RY: usize = 4;
pub const JOY_RZ: usize = 5;
pub const JOY_SLIDER0: usize = 6;
pub const JOY_SLIDER1: usize = 7;
pub const JOY_NUM_AXES: usize = 8;
pub const JOY_NUM_POVS: usize = 4;

pub const JOY_AXIS_RELATIVE: u32 = 1;
pub const JOY_AXIS_INVERT: u32 = 2;
pub const JOY_AXIS_POSITIVE: u32 = 4;
pub const JOY_AXIS_RAW: u32 = 8;
pub const JOY_UPDATE_RESET: u32 = 1;

/// Text database IDs for mouse and joystick names (`game/input/controls.cpp`).
pub const TEXT_MOUSE_LEFT: u32 = 0x1ceb;
pub const TEXT_MOUSE_RIGHT: u32 = 0x1cec;
pub const TEXT_MOUSE_MIDDLE: u32 = 0x1ced;
pub const TEXT_MOUSE_X: u32 = 0x1cee;
pub const TEXT_MOUSE_Y: u32 = 0x1cef;
pub const TEXT_MOUSE_Z: u32 = 0x1cf0;
pub const TEXT_JOY_NOT_CONNECTED: u32 = 0x1cf1;

/// Packed `C_rep` header size in original x86 binary (`ref: 4 + size: 4 + data[1]: 1 = 9`).
const CREP_PACKED_HEADER_BYTES: usize = 9;

// ---------------------------------------------------------------------------
// Utility: UTF-8 Safe Truncation
// ---------------------------------------------------------------------------

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn is_ls3d_error(res: u32) -> bool {
    (res as i32) < (I3D_OK as i32)
}

// ---------------------------------------------------------------------------
// Group 1: C_str::C_rep, C_str, and C_fstr (common/C_str.h, game/C_fstr.h)
// ---------------------------------------------------------------------------

/// Reference-counted string representation (`C_str::C_rep`, `common/C_str.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CStrRep {
    /// Declared size of the string payload (excluding trailing NUL).
    pub size: usize,
    /// NUL-terminated byte payload (`data.len() == size + 1`, `data[size] == 0`).
    pub data: Vec<u8>,
}

impl CStrRep {
    /// Constructs a `CStrRep` from a byte slice (`C_rep(const char *s, int len)`).
    pub fn from_bytes(s: &[u8], len: usize) -> Self {
        let clamped_len = len.min(s.len()).min(MAX_CSTR_BYTES);
        let mut data = Vec::new();
        if let Some(alloc_len) = clamped_len.checked_add(1) {
            if data.try_reserve_exact(alloc_len).is_ok() {
                data.extend_from_slice(&s[..clamped_len]);
                data.push(0);
                return Self {
                    size: clamped_len,
                    data,
                };
            }
        }
        Self {
            size: 0,
            data: vec![0],
        }
    }

    /// Concatenating constructor (`C_str::C_rep::C_rep(const char *, const char *, int, int)`,
    /// `Game.exe` RVA `0x166780`).
    pub fn from_concat(s1: &[u8], s2: &[u8], len1: usize, len2: usize) -> Self {
        let l1 = len1.min(s1.len()).min(MAX_CSTR_BYTES);
        let max_l2 = MAX_CSTR_BYTES.saturating_sub(l1);
        let l2 = len2.min(s2.len()).min(max_l2);
        let total = match l1.checked_add(l2) {
            Some(v) => v,
            None => {
                return Self {
                    size: 0,
                    data: vec![0],
                };
            }
        };
        let mut data = Vec::new();
        if let Some(alloc_len) = total.checked_add(1) {
            if data.try_reserve_exact(alloc_len).is_ok() {
                data.extend_from_slice(&s1[..l1]);
                data.extend_from_slice(&s2[..l2]);
                data.push(0);
                return Self { size: total, data };
            }
        }
        Self {
            size: 0,
            data: vec![0],
        }
    }

    /// Returns the string payload length without the trailing NUL.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Releases a heap-allocated `CStrRep` buffer (`C_str::C_rep::operator delete`,
    /// `Game.exe` RVA `0x8c90`). Returns the number of packed bytes reclaimed.
    pub fn delete_rep(mut rep: Box<CStrRep>, _size_hint: usize) -> usize {
        let freed_bytes = CREP_PACKED_HEADER_BYTES.saturating_add(rep.size);
        rep.data.clear();
        rep.size = 0;
        drop(rep);
        freed_bytes
    }
}

/// Reference-counted, copy-on-write string (`C_str`, `common/C_str.h`).
///
/// An empty/null `C_str` holds `rep: None` and reads as `""`.
#[derive(Debug, Default)]
pub struct CStr {
    rep: Option<Rc<CStrRep>>,
}

impl Clone for CStr {
    fn clone(&self) -> Self {
        Self {
            rep: self.rep.clone(),
        }
    }
}

impl PartialEq for CStr {
    fn eq(&self, other: &Self) -> bool {
        match (&self.rep, &other.rep) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                a.size == b.size && a.data[..a.size] == b.data[..b.size]
            }
            _ => self.size() == other.size() && self.as_bytes() == other.as_bytes(),
        }
    }
}

impl Eq for CStr {}

impl CStr {
    /// Constructs an empty (`rep = None`) string.
    pub fn new() -> Self {
        Self { rep: None }
    }

    /// Constructs a `C_str` from an optional C-string (`C_str::C_str(const char *)`,
    /// `Game.exe` RVA `0x3320`).
    ///
    /// `None` produces a null representation (`rep = None`), while `Some(s)` allocates
    /// a `CStrRep` holding the bytes up to the first NUL terminator (or end of slice).
    pub fn from_cstr(cp: Option<&str>) -> Self {
        match cp {
            None => Self { rep: None },
            Some(s) => {
                let raw = s.as_bytes();
                let nul_len = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                let rep = CStrRep::from_bytes(raw, nul_len);
                Self {
                    rep: Some(Rc::new(rep)),
                }
            }
        }
    }

    /// Assigns from an optional C-string (`C_str::operator=(const char *)`).
    pub fn assign_cstr(&mut self, cp: Option<&str>) -> &mut Self {
        let next = Self::from_cstr(cp);
        self.rep = next.rep;
        self
    }

    /// Copy-assignment (`C_str::operator=(const C_str &)`, `Game.exe` RVA `0x1c08b0`).
    ///
    /// Increments the source's reference count before releasing the current buffer,
    /// making self-assignment safe.
    pub fn assign_copy(&mut self, other: &Self) -> &mut Self {
        let retained = other.rep.clone();
        self.release_rep();
        self.rep = retained;
        self
    }

    /// Appends a C-string (`C_str::operator+=(const char *)`, `Game.exe` RVA `0x1454d0`).
    pub fn append_str(&mut self, cp: Option<&str>) -> &mut Self {
        if self.rep.is_none() {
            return self.assign_cstr(cp);
        }
        let suffix_raw = cp.unwrap_or("").as_bytes();
        let len2 = suffix_raw
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(suffix_raw.len());
        let new_rep = if let Some(cur) = &self.rep {
            CStrRep::from_concat(&cur.data, suffix_raw, cur.size, len2)
        } else {
            CStrRep::from_bytes(suffix_raw, len2)
        };
        self.release_rep();
        self.rep = Some(Rc::new(new_rep));
        self
    }

    /// Returns a new concatenated `CStr` (`C_str::operator+(const char *) const`).
    pub fn concat_str(&self, cp: Option<&str>) -> Self {
        let mut out = self.clone();
        out.append_str(cp);
        out
    }

    /// Copy-on-write mutable character indexing (`C_str::operator[](int pos)`,
    /// `Game.exe` RVA `0x4b170`).
    ///
    /// Detaches the shared `CStrRep` if `ref_count != 1`, then returns mutable access
    /// to the byte at `pos` when `0 <= pos < size`.
    pub fn index_mut(&mut self, pos: isize) -> Option<&mut u8> {
        if pos < 0 {
            return None;
        }
        let idx = pos as usize;
        let rep_rc = self.rep.as_mut()?;
        if idx >= rep_rc.size {
            return None;
        }
        if Rc::strong_count(rep_rc) != 1 {
            let cloned = CStrRep::from_bytes(&rep_rc.data, rep_rc.size);
            *rep_rc = Rc::new(cloned);
        }
        let rep_mut = Rc::get_mut(rep_rc)?;
        rep_mut.data.get_mut(idx)
    }

    /// ASCII lowercase-to-uppercase conversion (`C_str::ToUpper(int c) const`,
    /// `Game.exe` RVA `0x8ca0`).
    pub fn to_upper(&self, c: i32) -> i32 {
        if (b'a' as i32..=b'z' as i32).contains(&c) {
            c + (b'A' as i32 - b'a' as i32)
        } else {
            c
        }
    }

    /// Returns the string length (`C_str::Size() const`).
    pub fn size(&self) -> usize {
        self.rep.as_ref().map_or(0, |r| r.size())
    }

    /// Returns true if the string has no buffer or zero length.
    pub fn is_empty(&self) -> bool {
        self.size() == 0
    }

    /// Returns the current strong reference count of the underlying `CStrRep` (0 if null).
    pub fn ref_count(&self) -> usize {
        self.rep.as_ref().map_or(0, Rc::strong_count)
    }

    /// Returns the raw byte slice excluding the NUL terminator.
    pub fn as_bytes(&self) -> &[u8] {
        match &self.rep {
            Some(r) => &r.data[..r.size],
            None => &[],
        }
    }

    /// Returns a lossy UTF-8 string view of the bytes.
    pub fn to_string_lossy(&self) -> String {
        String::from_utf8_lossy(self.as_bytes()).into_owned()
    }

    /// Returns a UTF-8 `&str` if valid UTF-8.
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(self.as_bytes()).ok()
    }

    /// Returns a substring starting at byte offset `start`, safely clamped to bounds.
    pub fn slice_from(&self, start: usize) -> Self {
        let bytes = self.as_bytes();
        if start >= bytes.len() {
            return Self::from_cstr(Some(""));
        }
        let tail = &bytes[start..];
        Self {
            rep: Some(Rc::new(CStrRep::from_bytes(tail, tail.len()))),
        }
    }

    /// Wildcard mask comparison (`C_str::Match(const C_str &s) const`, `common/C_str.h`):
    /// `*` matches the remainder, `?` matches any single byte, other bytes compare
    /// ASCII case-insensitively via `to_upper`. An empty string matches only an empty mask.
    pub fn match_mask(&self, mask: &CStr) -> bool {
        let l1 = self.size();
        let l2 = mask.size();
        if l1 == 0 || l2 == 0 {
            return l1 == l2;
        }
        let b1 = self.as_bytes();
        let b2 = mask.as_bytes();
        let mut i = 0usize;
        let mut steps = 0usize;
        while steps < MAX_MATCH_STEPS {
            steps += 1;
            let c1 = b1.get(i).copied().unwrap_or(0);
            let c2 = b2.get(i).copied().unwrap_or(0);
            match c2 {
                0 => return c1 == 0,
                b'*' => return true,
                b'?' => {
                    if c1 == 0 {
                        return false;
                    }
                }
                _ => {
                    if self.to_upper(i32::from(c1)) != self.to_upper(i32::from(c2)) {
                        return false;
                    }
                }
            }
            i = match i.checked_add(1) {
                Some(next) => next,
                None => return false,
            };
        }
        false
    }

    fn release_rep(&mut self) {
        if let Some(rc) = self.rep.take() {
            if let Ok(inner) = Rc::try_unwrap(rc) {
                let _ = CStrRep::delete_rep(Box::new(inner), CREP_PACKED_HEADER_BYTES);
            }
        }
    }

    /// MSVC scalar deleting destructor (`C_str::scalar deleting destructor`,
    /// `Game.exe` RVA `0x1c24f0`). Releases the owned `CStrRep` and returns whether
    /// the caller requested heap deallocation (`(flags & 1) != 0`).
    pub fn scalar_deleting_drop(mut self, flags: u32) -> bool {
        self.release_rep();
        (flags & 1) != 0
    }
}

/// Argument type for `CFstr::format` (`C_fstr::C_fstr(const char *format, ...)`).
#[derive(Debug, Clone)]
pub enum FmtArg<'a> {
    Str(&'a str),
    Int(i64),
    Uint(u64),
    Float(f64),
    Char(char),
}

/// Formatted `C_str` subclass (`C_fstr`, `game/C_fstr.h`), truncated to 1023 bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CFstr {
    pub inner: CStr,
}

impl CFstr {
    /// Printf-style formatting constructor (`C_fstr::C_fstr(const char *format, ...)`,
    /// `Game.exe` RVA `0x8cc0`), writing at most `MAX_FSTR_LEN` (1023) bytes.
    pub fn format(fmt: &str, args: &[FmtArg<'_>]) -> Self {
        let mut out = String::new();
        let bytes = fmt.as_bytes();
        let mut pos = 0usize;
        let mut arg_idx = 0usize;
        let mut steps = 0usize;

        while pos < bytes.len() && out.len() < MAX_FSTR_LEN && steps < MAX_FMT_STEPS {
            steps += 1;
            if bytes[pos] != b'%' {
                if let Some(ch) = fmt[pos..].chars().next() {
                    let ch_len = ch.len_utf8();
                    if out.len().saturating_add(ch_len) > MAX_FSTR_LEN {
                        break;
                    }
                    out.push(ch);
                    pos += ch_len;
                } else {
                    break;
                }
                continue;
            }
            pos += 1;
            if pos >= bytes.len() {
                break;
            }
            if bytes[pos] == b'%' {
                out.push('%');
                pos += 1;
                continue;
            }

            // Parse optional flags: '-', '+', ' ', '0'
            let mut left_align = false;
            let mut zero_pad = false;
            while pos < bytes.len() {
                match bytes[pos] {
                    b'-' => left_align = true,
                    b'0' => zero_pad = true,
                    b'+' | b' ' | b'#' => {}
                    _ => break,
                }
                pos += 1;
            }

            // Parse optional width
            let mut width: usize = 0;
            while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                width = width
                    .saturating_mul(10)
                    .saturating_add(usize::from(bytes[pos] - b'0'))
                    .min(MAX_FSTR_LEN);
                pos += 1;
            }

            // Parse optional precision
            let mut precision: Option<usize> = None;
            if pos < bytes.len() && bytes[pos] == b'.' {
                pos += 1;
                let mut prec: usize = 0;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    prec = prec
                        .saturating_mul(10)
                        .saturating_add(usize::from(bytes[pos] - b'0'))
                        .min(MAX_FSTR_LEN);
                    pos += 1;
                }
                precision = Some(prec);
            }

            // Skip optional length modifiers ('l', 'h')
            while pos < bytes.len() && (bytes[pos] == b'l' || bytes[pos] == b'h') {
                pos += 1;
            }

            if pos >= bytes.len() {
                break;
            }
            let Some(spec_ch) = fmt[pos..].chars().next() else {
                break;
            };
            pos += spec_ch.len_utf8();

            let piece = match spec_ch {
                's' => {
                    let s = match args.get(arg_idx) {
                        Some(FmtArg::Str(v)) => *v,
                        _ => "",
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    match precision {
                        Some(p) => truncate_utf8(s, p).to_string(),
                        None => s.to_string(),
                    }
                }
                'd' | 'i' => {
                    let v = match args.get(arg_idx) {
                        Some(FmtArg::Int(n)) => *n,
                        Some(FmtArg::Uint(n)) => *n as i64,
                        _ => 0,
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    v.to_string()
                }
                'u' => {
                    let v = match args.get(arg_idx) {
                        Some(FmtArg::Uint(n)) => *n,
                        Some(FmtArg::Int(n)) => *n as u64,
                        _ => 0,
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    v.to_string()
                }
                'x' => {
                    let v = match args.get(arg_idx) {
                        Some(FmtArg::Uint(n)) => *n,
                        Some(FmtArg::Int(n)) => *n as u64,
                        _ => 0,
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    format!("{:x}", v)
                }
                'X' => {
                    let v = match args.get(arg_idx) {
                        Some(FmtArg::Uint(n)) => *n,
                        Some(FmtArg::Int(n)) => *n as u64,
                        _ => 0,
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    format!("{:X}", v)
                }
                'f' | 'g' => {
                    let v = match args.get(arg_idx) {
                        Some(FmtArg::Float(f)) if f.is_finite() => *f,
                        _ => 0.0,
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    let prec = precision.unwrap_or(6).min(16);
                    format!("{:.*}", prec, v)
                }
                'c' => {
                    let ch = match args.get(arg_idx) {
                        Some(FmtArg::Char(c)) => *c,
                        Some(FmtArg::Int(n)) => char::from_u32(*n as u32).unwrap_or('?'),
                        _ => '\0',
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    if ch == '\0' {
                        String::new()
                    } else {
                        ch.to_string()
                    }
                }
                other => {
                    let mut fallback = String::from("%");
                    fallback.push(other);
                    fallback
                }
            };

            let formatted = if width > piece.len() {
                let pad_len = width - piece.len();
                let pad_ch = if zero_pad && !left_align { '0' } else { ' ' };
                let pad: String = std::iter::repeat_n(pad_ch, pad_len).collect();
                if left_align {
                    format!("{}{}", piece, pad)
                } else {
                    format!("{}{}", pad, piece)
                }
            } else {
                piece
            };

            let remaining = MAX_FSTR_LEN.saturating_sub(out.len());
            out.push_str(truncate_utf8(&formatted, remaining));
        }

        Self {
            inner: CStr::from_cstr(Some(&out)),
        }
    }

    /// Consumes the `CFstr` and returns the underlying `CStr`.
    pub fn into_cstr(self) -> CStr {
        self.inner
    }

    /// Borrows the underlying `CStr`.
    pub fn as_cstr(&self) -> &CStr {
        &self.inner
    }
}

// ---------------------------------------------------------------------------
// Group 2: C_chunk_allocator<int> (game/C_chunk.h)
// ---------------------------------------------------------------------------

/// Safe handle-based allocator modeling `C_chunk_allocator<int>` (`game/C_chunk.h`).
#[derive(Debug, Clone)]
pub struct ChunkIntAllocator {
    next_handle: usize,
    blocks: BTreeMap<usize, Vec<i32>>,
    total_allocated_elements: usize,
    total_deallocated_blocks: usize,
}

impl Default for ChunkIntAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkIntAllocator {
    /// Constructs a new `C_chunk_allocator<int>` (`Game.exe` RVA `0x4b240`).
    pub fn new() -> Self {
        Self {
            next_handle: 1,
            blocks: BTreeMap::new(),
            total_allocated_elements: 0,
            total_deallocated_blocks: 0,
        }
    }

    /// Allocates a zero-initialized buffer of `count` `i32` elements and returns its handle.
    pub fn allocate(&mut self, count: usize) -> Option<usize> {
        if count > MAX_CHUNK_ALLOC_ELEMENTS || self.blocks.len() >= MAX_CHUNK_ALLOC_SLOTS {
            return None;
        }
        if self.next_handle == 0 {
            self.next_handle = 1;
        }
        let mut buf = Vec::new();
        buf.try_reserve_exact(count).ok()?;
        buf.resize(count, 0);
        let handle = self.next_handle;
        self.next_handle = self.next_handle.checked_add(1)?;
        self.blocks.insert(handle, buf);
        self.total_allocated_elements = self.total_allocated_elements.saturating_add(count);
        Some(handle)
    }

    /// Deallocates a previously allocated buffer (`C_chunk_allocator<int>::deallocate`,
    /// `Game.exe` RVA `0x10c20`).
    ///
    /// Returns `false` if `handle` is 0 (null) or not currently live (matching
    /// `operator delete(NULL)` no-op semantics).
    pub fn deallocate(&mut self, handle: usize, _count: usize) -> bool {
        if handle == 0 {
            return false;
        }
        if let Some(mut buf) = self.blocks.remove(&handle) {
            buf.clear();
            self.total_deallocated_blocks = self.total_deallocated_blocks.saturating_add(1);
            true
        } else {
            false
        }
    }

    /// Mutable access to an allocated `i32` block.
    pub fn get_mut(&mut self, handle: usize) -> Option<&mut [i32]> {
        self.blocks.get_mut(&handle).map(Vec::as_mut_slice)
    }

    /// Number of currently live allocations.
    pub fn live_blocks(&self) -> usize {
        self.blocks.len()
    }

    /// Total number of blocks freed via `deallocate`.
    pub fn deallocated_blocks(&self) -> usize {
        self.total_deallocated_blocks
    }
}

// ---------------------------------------------------------------------------
// Group 3: ISND_source, C_I3D_cache_base, C_I3D_cache, and Derived Caches
// (game/I3D_cache.h, ls3df/ISound/ISound.h)
// ---------------------------------------------------------------------------

/// Sound source metadata (`ISND_source`, `ls3df/ISound/ISound.h`).
#[derive(Debug, Clone)]
pub struct SoundSource {
    pub ref_count: u32,
    pub open_flags: u32,
    pub filename: CStr,
}

impl Default for SoundSource {
    fn default() -> Self {
        Self::new(None, 0)
    }
}

impl SoundSource {
    /// Creates a new `SoundSource` with `ref_count = 1`.
    pub fn new(filename: Option<&str>, open_flags: u32) -> Self {
        Self {
            ref_count: 1,
            open_flags,
            filename: CStr::from_cstr(filename),
        }
    }

    /// Returns the source's file name, or `""` if none is set
    /// (`ISND_source::GetFileName`, `Game.exe` RVA `0xef480`).
    pub fn get_file_name(&self) -> &str {
        if self.filename.is_empty() {
            ""
        } else {
            self.filename.as_str().unwrap_or("")
        }
    }
}

/// Simulated file-load outcome returned by a `CacheLoader`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOutcome {
    pub result: u32,
    pub payload_tag: String,
    pub error_message: Option<String>,
}

impl LoadOutcome {
    pub fn ok(payload_tag: impl Into<String>) -> Self {
        Self {
            result: I3D_OK,
            payload_tag: payload_tag.into(),
            error_message: None,
        }
    }

    pub fn err(result: u32, error_message: Option<String>) -> Self {
        Self {
            result,
            payload_tag: String::new(),
            error_message,
        }
    }
}

/// Loader backend used by `C_I3D_cache::Open` and `C_I3D_cache::Create`.
pub trait CacheLoader {
    fn open_asset(&mut self, full_path: &str, flags: u32) -> LoadOutcome;
}

/// Simple in-memory map-backed `CacheLoader` for tests and deterministic execution.
#[derive(Debug, Default, Clone)]
pub struct MemoryCacheLoader {
    pub files: BTreeMap<String, LoadOutcome>,
    pub opened_paths: Vec<(String, u32)>,
}

impl MemoryCacheLoader {
    pub fn insert_ok(&mut self, full_path: impl Into<String>, tag: impl Into<String>) {
        self.files.insert(full_path.into(), LoadOutcome::ok(tag));
    }

    pub fn insert_err(
        &mut self,
        full_path: impl Into<String>,
        result: u32,
        error_msg: Option<&str>,
    ) {
        self.files.insert(
            full_path.into(),
            LoadOutcome::err(result, error_msg.map(str::to_string)),
        );
    }
}

impl CacheLoader for MemoryCacheLoader {
    fn open_asset(&mut self, full_path: &str, flags: u32) -> LoadOutcome {
        self.opened_paths.push((full_path.to_string(), flags));
        self.files
            .get(full_path)
            .cloned()
            .unwrap_or_else(|| LoadOutcome::err(I3DERR_NOFILE, None))
    }
}

/// Cached `I3D_model` object (`I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct CachedModel {
    pub id: u64,
    pub ref_count: u32,
    pub user_data: u32,
    pub hierarchy_tag: String,
    pub released: bool,
}

impl CachedModel {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            ref_count: 1,
            user_data: 0,
            hierarchy_tag: String::new(),
            released: false,
        }
    }

    pub fn add_ref(&mut self) {
        self.ref_count = self.ref_count.saturating_add(1);
    }

    pub fn release(&mut self) -> u32 {
        self.ref_count = self.ref_count.saturating_sub(1);
        if self.ref_count == 0 {
            self.released = true;
        }
        self.ref_count
    }
}

/// Cached `I3D_sound` object (`I3D_cache.h` / `I3d_sound.h`).
#[derive(Debug, Clone)]
pub struct CachedSound {
    pub id: u64,
    pub ref_count: u32,
    pub open_flags: u32,
    pub sound_source: Option<SoundSource>,
    pub last_open_path: String,
    pub released: bool,
}

impl CachedSound {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            ref_count: 1,
            open_flags: 0,
            sound_source: None,
            last_open_path: String::new(),
            released: false,
        }
    }

    pub fn add_ref(&mut self) {
        self.ref_count = self.ref_count.saturating_add(1);
    }

    pub fn release(&mut self) -> u32 {
        self.ref_count = self.ref_count.saturating_sub(1);
        if self.ref_count == 0 {
            self.released = true;
        }
        self.ref_count
    }

    pub fn get_sound_source(&self) -> Option<&SoundSource> {
        self.sound_source.as_ref()
    }

    pub fn get_open_flags(&self) -> u32 {
        self.open_flags
    }

    pub fn open_with_loader(
        &mut self,
        full_path: &str,
        flags: u32,
        loader: &mut dyn CacheLoader,
        cb: Option<&mut (dyn FnMut(&str) + '_)>,
    ) -> u32 {
        let outcome = loader.open_asset(full_path, flags);
        if let (Some(msg), Some(cb_fn)) = (&outcome.error_message, cb) {
            if (flags & I3DLOAD_ERRORS) != 0 {
                // Models `C_I3D_cache::LoadCallback` forwarding `CBM_ERROR`.
                let _ = CBM_ERROR;
                cb_fn(msg);
            }
        }
        if !is_ls3d_error(outcome.result) {
            self.open_flags = flags;
            self.last_open_path = full_path.to_string();
            let src_name = if outcome.payload_tag.is_empty() {
                full_path
            } else {
                &outcome.payload_tag
            };
            self.sound_source = Some(SoundSource::new(Some(src_name), flags));
        }
        outcome.result
    }
}

/// Cached `I3D_animation_set` object (`I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct CachedAnimSet {
    pub id: u64,
    pub ref_count: u32,
    pub open_flags: u32,
    pub anim_tag: String,
    pub released: bool,
}

impl CachedAnimSet {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            ref_count: 1,
            open_flags: 0,
            anim_tag: String::new(),
            released: false,
        }
    }

    pub fn add_ref(&mut self) {
        self.ref_count = self.ref_count.saturating_add(1);
    }

    pub fn release(&mut self) -> u32 {
        self.ref_count = self.ref_count.saturating_sub(1);
        if self.ref_count == 0 {
            self.released = true;
        }
        self.ref_count
    }

    pub fn open_with_loader(
        &mut self,
        full_path: &str,
        flags: u32,
        loader: &mut dyn CacheLoader,
        cb: Option<&mut (dyn FnMut(&str) + '_)>,
    ) -> u32 {
        let outcome = loader.open_asset(full_path, flags);
        if let (Some(msg), Some(cb_fn)) = (&outcome.error_message, cb) {
            if (flags & I3DLOAD_ERRORS) != 0 {
                let _ = CBM_ERROR;
                cb_fn(msg);
            }
        }
        if !is_ls3d_error(outcome.result) {
            self.open_flags = flags;
            self.anim_tag = if outcome.payload_tag.is_empty() {
                full_path.to_string()
            } else {
                outcome.payload_tag
            };
        }
        outcome.result
    }
}

/// Abstract base state for `C_I3D_cache_base<I3D_model>`.
#[derive(Debug, Clone, Default)]
pub struct I3dModelCacheBase {
    pub base_destroyed: bool,
}

impl I3dModelCacheBase {
    /// Base destructor (`C_I3D_cache_base<I3D_model>::~C_I3D_cache_base<I3D_model>`,
    /// `Game.exe` RVA `0x1c0c30`).
    pub fn destroy_base(&mut self) {
        self.base_destroyed = true;
    }
}

/// Abstract base state for `C_I3D_cache_base<I3D_sound>`.
#[derive(Debug, Clone, Default)]
pub struct I3dSoundCacheBase {
    pub base_destroyed: bool,
}

impl I3dSoundCacheBase {
    /// Base destructor (`C_I3D_cache_base<I3D_sound>::~C_I3D_cache_base<I3D_sound>`,
    /// `Game.exe` RVA `0x1c1650`).
    pub fn destroy_base(&mut self) {
        self.base_destroyed = true;
    }
}

/// Abstract base state for `C_I3D_cache_base<I3D_animation_set>`.
#[derive(Debug, Clone, Default)]
pub struct I3dAnimCacheBase {
    pub base_destroyed: bool,
}

impl I3dAnimCacheBase {
    /// Base destructor (`C_I3D_cache_base<I3D_animation_set>::~C_I3D_cache_base<I3D_animation_set>`,
    /// `Game.exe` RVA `0x1c1fa0`).
    pub fn destroy_base(&mut self) {
        self.base_destroyed = true;
    }
}

/// Shared helper to normalize a directory string through `CFstr` and ensure trailing `'\\'`.
fn normalize_cache_dir(dir: &str) -> CStr {
    let mut d = CFstr::format("%s", &[FmtArg::Str(dir)]).into_cstr();
    let needs_backslash = !matches!(d.as_bytes().last(), Some(&b'\\'));
    if needs_backslash {
        d.append_str(Some("\\"));
    }
    d
}

/// Shared helper implementing `C_I3D_cache<T>::MakeRelative` (`game/I3D_cache.h`).
fn make_relative_in_dirs(dirs: &[CStr], name: &mut String, cwd: &str) -> bool {
    let mask = CFstr::format("%s\\*", &[FmtArg::Str(cwd)]).into_cstr();
    let mut s = CStr::from_cstr(Some(name.as_str()));
    if s.match_mask(&mask) {
        let prefix_len = mask.size().saturating_sub(1);
        s = s.slice_from(prefix_len);
    }
    for dir in dirs {
        let pattern = dir.concat_str(Some("*"));
        if s.match_mask(&pattern) {
            let rel = s.slice_from(dir.size());
            *name = rel.to_string_lossy();
            return true;
        }
    }
    false
}

/// Shared cache item (`C_I3D_cache<T>::S_itm`).
#[derive(Debug, Clone)]
pub struct CacheItem<T> {
    pub obj: Rc<RefCell<T>>,
    pub name: CStr,
}

/// Instantiation `C_I3D_cache<I3D_sound>` (`game/I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct I3dSoundCacheCore {
    pub base: I3dSoundCacheBase,
    pub items: Vec<CacheItem<CachedSound>>,
    pub dirs: Vec<CStr>,
    pub cache_size: usize,
    pub next_obj_id: u64,
    pub allow_create_new: bool,
    pub released_order: Vec<u64>,
}

impl Default for I3dSoundCacheCore {
    fn default() -> Self {
        Self::new()
    }
}

impl I3dSoundCacheCore {
    /// Initializes `C_I3D_cache<I3D_sound>` with default `cache_size = 0x100`.
    pub fn new() -> Self {
        Self {
            base: I3dSoundCacheBase::default(),
            items: Vec::new(),
            dirs: Vec::new(),
            cache_size: DEFAULT_CACHE_SIZE,
            next_obj_id: 1,
            allow_create_new: true,
            released_order: Vec::new(),
        }
    }

    pub fn set_cache_size(&mut self, size: usize) {
        self.cache_size = size.min(MAX_CACHE_CAPACITY);
    }

    pub fn num_dirs(&self) -> usize {
        self.dirs.len()
    }

    pub fn get_dir(&self, index: usize) -> Option<&CStr> {
        self.dirs.get(index)
    }

    pub fn clear_dirs(&mut self) {
        self.dirs.clear();
    }

    /// Releases every cached sound in reverse insertion order (`C_I3D_cache<I3D_sound>::Clear`).
    pub fn clear(&mut self) {
        while let Some(item) = self.items.pop() {
            let mut obj = item.obj.borrow_mut();
            obj.release();
            self.released_order.push(obj.id);
        }
    }

    fn create_new_sound(&mut self) -> Option<Rc<RefCell<CachedSound>>> {
        if !self.allow_create_new {
            return None;
        }
        let id = self.next_obj_id;
        self.next_obj_id = self.next_obj_id.saturating_add(1);
        Some(Rc::new(RefCell::new(CachedSound::new(id))))
    }

    fn evict_if_full(&mut self) {
        let cap = self.cache_size.min(MAX_CACHE_CAPACITY);
        while self.items.len() >= cap && !self.items.is_empty() {
            if let Some(pos) = self
                .items
                .iter()
                .position(|it| it.obj.try_borrow().is_ok_and(|b| b.ref_count == 1))
            {
                let evicted = self.items.remove(pos);
                let released_id = if let Ok(mut obj) = evicted.obj.try_borrow_mut() {
                    obj.release();
                    Some(obj.id)
                } else {
                    None
                };
                if let Some(id) = released_id {
                    self.released_order.push(id);
                }
            } else {
                break;
            }
        }
    }

    /// `C_I3D_cache<I3D_sound>::AddDir` (`Game.exe` RVA `0x1667e0`).
    pub fn add_dir(&mut self, dir: &str) {
        self.del_dir(dir);
        if self.dirs.len() >= MAX_CACHE_DIRS {
            return;
        }
        let d = normalize_cache_dir(dir);
        self.dirs.push(d);
    }

    /// `C_I3D_cache<I3D_sound>::DelDir` (`Game.exe` RVA `0x1c10e0`).
    pub fn del_dir(&mut self, dir: &str) {
        let d = normalize_cache_dir(dir);
        for i in (0..self.dirs.len()).rev() {
            if self.dirs[i] == d {
                self.dirs.remove(i);
                break;
            }
        }
    }

    /// `C_I3D_cache<I3D_sound>::MakeRelative` (`Game.exe` RVA `0x1c1360`).
    pub fn make_relative(&self, name: &mut String, cwd: &str) -> bool {
        make_relative_in_dirs(&self.dirs, name, cwd)
    }

    /// `C_I3D_cache<I3D_sound>::Open` (`Game.exe` RVA `0x8d90`).
    pub fn open(
        &mut self,
        obj: &mut CachedSound,
        name: &str,
        flags: u32,
        loader: &mut dyn CacheLoader,
        mut cb: Option<&mut dyn FnMut(&str)>,
    ) -> u32 {
        // Remove `obj` from cache first if it is already an item.
        if let Some(pos) = self.items.iter().rposition(|it| {
            std::ptr::eq(it.obj.as_ptr(), obj as *const CachedSound)
                || it.obj.try_borrow().is_ok_and(|b| b.id == obj.id)
        }) {
            self.items.remove(pos);
        }

        // Check existing cache items using mask match.
        let needle = CStr::from_cstr(Some(name));
        for item in &self.items {
            if item.name.match_mask(&needle) {
                let cached = item.obj.borrow();
                I3dSoundCache::duplicate(obj, &cached, loader);
                return I3D_OK;
            }
        }

        let mut ret = I3DERR_NOFILE;
        let mut fl = flags | I3DLOAD_BUILD_SECTORS;
        if cb.is_some() {
            fl |= I3DLOAD_ERRORS;
        }

        for dir in &self.dirs {
            let full_path = dir.concat_str(Some(name)).to_string_lossy();
            ret = obj.open_with_loader(&full_path, fl, loader, cb.as_deref_mut());
            match ret {
                I3DERR_NOFILE => continue,
                I3DERR_OUTOFMEM | I3DERR_FILECORRUPTED => return ret,
                _ => {}
            }
            if is_ls3d_error(ret) {
                continue;
            }
            self.evict_if_full();
            let cap = self.cache_size.min(MAX_CACHE_CAPACITY);
            if cap > 0 && self.items.len() < cap {
                if let Some(copy_rc) = self.create_new_sound() {
                    {
                        let mut copy = copy_rc.borrow_mut();
                        I3dSoundCache::duplicate(&mut copy, obj, loader);
                    }
                    self.items.push(CacheItem {
                        obj: copy_rc,
                        name: CStr::from_cstr(Some(name)),
                    });
                }
            }
            return ret;
        }

        if let Some(cb_fn) = cb {
            let msg = CFstr::format("Failed to open file: %s", &[FmtArg::Str(name)]);
            cb_fn(&msg.as_cstr().to_string_lossy());
        }
        ret
    }

    /// `C_I3D_cache<I3D_sound>::Create` (`Game.exe` RVA `0x1c0c40`).
    pub fn create(
        &mut self,
        name: &str,
        loader: &mut dyn CacheLoader,
        mut cb: Option<&mut dyn FnMut(&str)>,
    ) -> (u32, Option<Rc<RefCell<CachedSound>>>) {
        let needle = CStr::from_cstr(Some(name));
        for item in &self.items {
            if item.name.match_mask(&needle) {
                item.obj.borrow_mut().add_ref();
                return (I3D_OK, Some(Rc::clone(&item.obj)));
            }
        }

        let obj_rc = match self.create_new_sound() {
            Some(o) => o,
            None => return (I3D_OK, None),
        };

        let mut ret = I3DERR_NOFILE;
        let open_flags = if cb.is_some() { I3DLOAD_ERRORS } else { 0 };
        for dir in &self.dirs {
            let full_path = dir.concat_str(Some(name)).to_string_lossy();
            ret = obj_rc.borrow_mut().open_with_loader(
                &full_path,
                open_flags,
                loader,
                cb.as_deref_mut(),
            );
            if ret == I3DERR_NOFILE {
                continue;
            }
            if ret == I3DERR_OUTOFMEM || ret == I3DERR_FILECORRUPTED {
                obj_rc.borrow_mut().release();
                return (ret, None);
            }
            if is_ls3d_error(ret) {
                continue;
            }
            self.evict_if_full();
            let cap = self.cache_size.min(MAX_CACHE_CAPACITY);
            if cap > 0 && self.items.len() < cap {
                self.items.push(CacheItem {
                    obj: Rc::clone(&obj_rc),
                    name: CStr::from_cstr(Some(name)),
                });
                obj_rc.borrow_mut().add_ref();
            }
            return (ret, Some(obj_rc));
        }

        obj_rc.borrow_mut().release();
        if let Some(cb_fn) = cb {
            let msg = CFstr::format("Failed to load file: %s", &[FmtArg::Str(name)]);
            cb_fn(&msg.as_cstr().to_string_lossy());
        }
        (ret, None)
    }

    /// Destructor (`C_I3D_cache<I3D_sound>::~C_I3D_cache<I3D_sound>`,
    /// `Game.exe` RVA `0x1c2120`).
    pub fn destroy(&mut self) {
        self.clear();
        self.dirs.clear();
        self.base.destroy_base();
    }

    /// Scalar deleting destructor (`C_I3D_cache<I3D_sound>::scalar deleting destructor`,
    /// `Game.exe` RVA `0x1c2100`).
    pub fn scalar_deleting_destroy(mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

/// Instantiation `C_I3D_cache<I3D_animation_set>` (`game/I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct I3dAnimCacheCore {
    pub base: I3dAnimCacheBase,
    pub items: Vec<CacheItem<CachedAnimSet>>,
    pub dirs: Vec<CStr>,
    pub cache_size: usize,
    pub next_obj_id: u64,
    pub allow_create_new: bool,
    pub released_order: Vec<u64>,
}

impl Default for I3dAnimCacheCore {
    fn default() -> Self {
        Self::new()
    }
}

impl I3dAnimCacheCore {
    /// Initializes `C_I3D_cache<I3D_animation_set>` with default `cache_size = 0x100`.
    pub fn new() -> Self {
        Self {
            base: I3dAnimCacheBase::default(),
            items: Vec::new(),
            dirs: Vec::new(),
            cache_size: DEFAULT_CACHE_SIZE,
            next_obj_id: 1,
            allow_create_new: true,
            released_order: Vec::new(),
        }
    }

    pub fn set_cache_size(&mut self, size: usize) {
        self.cache_size = size.min(MAX_CACHE_CAPACITY);
    }

    pub fn num_dirs(&self) -> usize {
        self.dirs.len()
    }

    pub fn get_dir(&self, index: usize) -> Option<&CStr> {
        self.dirs.get(index)
    }

    pub fn clear_dirs(&mut self) {
        self.dirs.clear();
    }

    /// Releases every cached animation set in reverse order.
    pub fn clear(&mut self) {
        while let Some(item) = self.items.pop() {
            let mut obj = item.obj.borrow_mut();
            obj.release();
            self.released_order.push(obj.id);
        }
    }

    fn create_new_anim(&mut self) -> Option<Rc<RefCell<CachedAnimSet>>> {
        if !self.allow_create_new {
            return None;
        }
        let id = self.next_obj_id;
        self.next_obj_id = self.next_obj_id.saturating_add(1);
        Some(Rc::new(RefCell::new(CachedAnimSet::new(id))))
    }

    fn evict_if_full(&mut self) {
        let cap = self.cache_size.min(MAX_CACHE_CAPACITY);
        while self.items.len() >= cap && !self.items.is_empty() {
            if let Some(pos) = self
                .items
                .iter()
                .position(|it| it.obj.try_borrow().is_ok_and(|b| b.ref_count == 1))
            {
                let evicted = self.items.remove(pos);
                let released_id = if let Ok(mut obj) = evicted.obj.try_borrow_mut() {
                    obj.release();
                    Some(obj.id)
                } else {
                    None
                };
                if let Some(id) = released_id {
                    self.released_order.push(id);
                }
            } else {
                break;
            }
        }
    }

    /// `C_I3D_cache<I3D_animation_set>::AddDir` (`Game.exe` RVA `0x166990`).
    pub fn add_dir(&mut self, dir: &str) {
        self.del_dir(dir);
        if self.dirs.len() >= MAX_CACHE_DIRS {
            return;
        }
        let d = normalize_cache_dir(dir);
        self.dirs.push(d);
    }

    /// `C_I3D_cache<I3D_animation_set>::DelDir` (`Game.exe` RVA `0x1c1aa0`).
    pub fn del_dir(&mut self, dir: &str) {
        let d = normalize_cache_dir(dir);
        for i in (0..self.dirs.len()).rev() {
            if self.dirs[i] == d {
                self.dirs.remove(i);
                break;
            }
        }
    }

    /// `C_I3D_cache<I3D_animation_set>::MakeRelative` (`Game.exe` RVA `0x1c1cb0`).
    pub fn make_relative(&self, name: &mut String, cwd: &str) -> bool {
        make_relative_in_dirs(&self.dirs, name, cwd)
    }

    /// `C_I3D_cache<I3D_animation_set>::Open` (`Game.exe` RVA `0x1c1670`).
    pub fn open(
        &mut self,
        obj: &mut CachedAnimSet,
        name: &str,
        flags: u32,
        loader: &mut dyn CacheLoader,
        mut cb: Option<&mut dyn FnMut(&str)>,
    ) -> u32 {
        if let Some(pos) = self.items.iter().rposition(|it| {
            std::ptr::eq(it.obj.as_ptr(), obj as *const CachedAnimSet)
                || it.obj.try_borrow().is_ok_and(|b| b.id == obj.id)
        }) {
            self.items.remove(pos);
        }

        let needle = CStr::from_cstr(Some(name));
        for item in &self.items {
            if item.name.match_mask(&needle) {
                let cached = item.obj.borrow();
                I3dAnimCache::duplicate(obj, &cached);
                return I3D_OK;
            }
        }

        let mut ret = I3DERR_NOFILE;
        let mut fl = flags | I3DLOAD_BUILD_SECTORS;
        if cb.is_some() {
            fl |= I3DLOAD_ERRORS;
        }

        for dir in &self.dirs {
            let full_path = dir.concat_str(Some(name)).to_string_lossy();
            ret = obj.open_with_loader(&full_path, fl, loader, cb.as_deref_mut());
            match ret {
                I3DERR_NOFILE => continue,
                I3DERR_OUTOFMEM | I3DERR_FILECORRUPTED => return ret,
                _ => {}
            }
            if is_ls3d_error(ret) {
                continue;
            }
            self.evict_if_full();
            let cap = self.cache_size.min(MAX_CACHE_CAPACITY);
            if cap > 0 && self.items.len() < cap {
                if let Some(copy_rc) = self.create_new_anim() {
                    {
                        let mut copy = copy_rc.borrow_mut();
                        I3dAnimCache::duplicate(&mut copy, obj);
                    }
                    self.items.push(CacheItem {
                        obj: copy_rc,
                        name: CStr::from_cstr(Some(name)),
                    });
                }
            }
            return ret;
        }

        if let Some(cb_fn) = cb {
            let msg = CFstr::format("Failed to open file: %s", &[FmtArg::Str(name)]);
            cb_fn(&msg.as_cstr().to_string_lossy());
        }
        ret
    }

    /// Destructor (`C_I3D_cache<I3D_animation_set>::~C_I3D_cache<I3D_animation_set>`,
    /// `Game.exe` RVA `0x1c2270`).
    pub fn destroy(&mut self) {
        self.clear();
        self.dirs.clear();
        self.base.destroy_base();
    }

    /// Scalar deleting destructor (`C_I3D_cache<I3D_animation_set>::scalar deleting destructor`,
    /// `Game.exe` RVA `0x1c2250`).
    pub fn scalar_deleting_destroy(mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

/// Derived model cache (`C_I3D_model_cache`, `game/I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct I3dModelCache {
    pub base: I3dModelCacheBase,
    pub items: Vec<CacheItem<CachedModel>>,
    pub dirs: Vec<CStr>,
    pub cache_size: usize,
    pub released_order: Vec<u64>,
    pub destroyed: bool,
}

impl Default for I3dModelCache {
    fn default() -> Self {
        Self::new()
    }
}

impl I3dModelCache {
    /// Constructor (`C_I3D_model_cache::C_I3D_model_cache`, `Game.exe` RVA `0x1bd080`).
    pub fn new() -> Self {
        Self {
            base: I3dModelCacheBase::default(),
            items: Vec::new(),
            dirs: Vec::new(),
            cache_size: DEFAULT_CACHE_SIZE,
            released_order: Vec::new(),
            destroyed: false,
        }
    }

    /// Releases every cached model in reverse order (`C_I3D_cache<I3D_model>::Clear`).
    pub fn clear(&mut self) {
        while let Some(item) = self.items.pop() {
            let mut obj = item.obj.borrow_mut();
            obj.release();
            self.released_order.push(obj.id);
        }
    }

    /// Duplicates a model hierarchy and clears frame user data (`C_I3D_model_cache::Duplicate`).
    pub fn duplicate(dst: &mut CachedModel, src: &CachedModel) {
        dst.hierarchy_tag = src.hierarchy_tag.clone();
        dst.user_data = 0;
    }

    /// Destructor (`C_I3D_model_cache::~C_I3D_model_cache`, `Game.exe` RVA `0x1bcf60`).
    pub fn destroy(&mut self) {
        self.clear();
        self.dirs.clear();
        self.base.destroy_base();
        self.destroyed = true;
    }

    /// Scalar deleting destructor (`C_I3D_model_cache::scalar deleting destructor`,
    /// `Game.exe` RVA `0x1bd0c0`).
    pub fn scalar_deleting_destroy(mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

/// Derived sound cache (`C_I3D_sound_cache`, `game/I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct I3dSoundCache {
    pub core: I3dSoundCacheCore,
    pub destroyed: bool,
}

impl Default for I3dSoundCache {
    fn default() -> Self {
        Self::new()
    }
}

impl I3dSoundCache {
    /// Constructor (`C_I3D_sound_cache::C_I3D_sound_cache`, `Game.exe` RVA `0x1bd230`).
    pub fn new() -> Self {
        Self {
            core: I3dSoundCacheCore::new(),
            destroyed: false,
        }
    }

    /// Duplicates a sound by re-opening its source's filename with its open flags
    /// (`C_I3D_sound_cache::Duplicate`, `Game.exe` RVA `0x1c23f0`).
    pub fn duplicate(
        dst: &mut CachedSound,
        src: &CachedSound,
        loader: &mut dyn CacheLoader,
    ) -> u32 {
        let filename = match src.get_sound_source() {
            Some(source) => source.get_file_name(),
            None => "",
        };
        dst.open_with_loader(filename, src.get_open_flags(), loader, None)
    }

    /// Destructor (`C_I3D_sound_cache::~C_I3D_sound_cache`, `Game.exe` RVA `0x1bd120`).
    pub fn destroy(&mut self) {
        self.core.destroy();
        self.destroyed = true;
    }

    /// Scalar deleting destructor (`C_I3D_sound_cache::scalar deleting destructor`,
    /// `Game.exe` RVA `0x1bd270`).
    pub fn scalar_deleting_destroy(mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

/// Derived animation cache (`C_I3D_anim_cache`, `game/I3D_cache.h`).
#[derive(Debug, Clone)]
pub struct I3dAnimCache {
    pub core: I3dAnimCacheCore,
    pub destroyed: bool,
}

impl Default for I3dAnimCache {
    fn default() -> Self {
        Self::new()
    }
}

impl I3dAnimCache {
    /// Constructor (`C_I3D_anim_cache::C_I3D_anim_cache`, `Game.exe` RVA `0x1bd3e0`).
    pub fn new() -> Self {
        Self {
            core: I3dAnimCacheCore::new(),
            destroyed: false,
        }
    }

    /// `C_I3D_anim_cache::Duplicate` is intentionally a no-op (`game/I3D_cache.h:450`).
    pub fn duplicate(_dst: &mut CachedAnimSet, _src: &CachedAnimSet) {}

    /// Destructor (`C_I3D_anim_cache::~C_I3D_anim_cache`, `Game.exe` RVA `0x1bd2d0`).
    pub fn destroy(&mut self) {
        self.core.destroy();
        self.destroyed = true;
    }

    /// Scalar deleting destructor (`C_I3D_anim_cache::scalar deleting destructor`,
    /// `Game.exe` RVA `0x1bd420`).
    pub fn scalar_deleting_destroy(mut self, flags: u32) -> bool {
        self.destroy();
        (flags & 1) != 0
    }
}

// ---------------------------------------------------------------------------
// Group 4: C_racecam::GameInit & C_racecam::GameDone (game/camera/c_racecam.cpp)
// ---------------------------------------------------------------------------

/// 3D vector for actor/frame placement.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Quaternion for actor/frame rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub s: f32,
    pub v: Vec3,
}

impl Default for Quat {
    fn default() -> Self {
        Self {
            s: 1.0,
            v: Vec3::default(),
        }
    }
}

/// Minimal scene frame state touched by `C_actor::GameInit` / `C_actor::GameDone`.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorFrameState {
    pub id: u64,
    pub on: bool,
    pub parent_id: Option<u64>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub rot: Quat,
    pub owner_actor_id: Option<u64>,
    pub update_count: u32,
}

impl ActorFrameState {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            on: true,
            parent_id: None,
            pos: Vec3::default(),
            dir: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            rot: Quat::default(),
            owner_actor_id: None,
            update_count: 0,
        }
    }
}

/// Race camera entry (`G_RaceCamera`, `game/camera/g_camera.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct RaceCameraData {
    pub camera_id: u64,
    pub frame_id: Option<u64>,
    pub unknown_4: f32,
    pub unknown_8: f32,
    pub unknown_c: f32,
    pub gate_from: i32,
    pub gate_to: i32,
}

impl Default for RaceCameraData {
    fn default() -> Self {
        Self {
            camera_id: 0,
            frame_id: None,
            unknown_4: 70.0,
            unknown_8: 70.0,
            unknown_c: 1.0,
            gate_from: 0,
            gate_to: 0,
        }
    }
}

/// Subset of `G_Camera` managing registered `G_RaceCamera` entries (`g_camera.cpp`).
#[derive(Debug, Clone, Default)]
pub struct GameCameraRegistry {
    pub active_race_cam: Option<u64>,
    pub race_cameras: Vec<RaceCameraData>,
}

impl GameCameraRegistry {
    /// `G_Camera::AddRaceCamera` (`g_camera.cpp:1541`). Deduplicates by `camera_id`.
    pub fn add_race_camera(&mut self, rc: RaceCameraData) -> bool {
        if self.race_cameras.len() >= MAX_RACE_CAMERAS {
            return false;
        }
        if self
            .race_cameras
            .iter()
            .any(|existing| existing.camera_id == rc.camera_id)
        {
            return false;
        }
        self.race_cameras.push(rc);
        true
    }

    /// `G_Camera::RemoveRaceCamera` (`g_camera.cpp:1554`).
    pub fn remove_race_camera(&mut self, camera_id: u64) -> bool {
        if self.active_race_cam == Some(camera_id) {
            self.active_race_cam = None;
        }
        if let Some(pos) = self
            .race_cameras
            .iter()
            .position(|existing| existing.camera_id == camera_id)
        {
            self.race_cameras.remove(pos);
            true
        } else {
            false
        }
    }
}

/// Race camera actor (`C_racecam`, `game/camera/c_racecam.h` / `c_racecam.cpp`).
#[derive(Debug, Clone)]
pub struct RaceCamActor {
    pub actor_id: u64,
    pub actor_type: u32,
    pub act_state: u32,
    pub not_saved: bool,
    pub dead: bool,
    pub alive: bool,
    pub rendered: bool,
    pub frame_actor_set: bool,
    pub saved_on: bool,
    pub saved_pos: Vec3,
    pub saved_rot: Quat,
    pub saved_parent: Option<u64>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub race_camera: RaceCameraData,
}

impl RaceCamActor {
    /// Creates a new `C_racecam` actor with `type = ACTOR_RACECAM`.
    pub fn new(actor_id: u64) -> Self {
        Self {
            actor_id,
            actor_type: ACTOR_RACECAM,
            act_state: ACTSTATE_ACTIVE,
            not_saved: false,
            dead: false,
            alive: true,
            rendered: false,
            frame_actor_set: false,
            saved_on: true,
            saved_pos: Vec3::default(),
            saved_rot: Quat::default(),
            saved_parent: None,
            pos: Vec3::default(),
            dir: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            race_camera: RaceCameraData {
                camera_id: actor_id,
                ..RaceCameraData::default()
            },
        }
    }

    fn base_game_init(&mut self, frame: Option<&mut ActorFrameState>) {
        self.act_state = ACTSTATE_ACTIVE;
        self.not_saved = self.actor_type == ACTOR_ACTOR;
        if let Some(frm) = frame {
            if frm.owner_actor_id.is_some() {
                self.frame_actor_set = false;
            } else {
                self.frame_actor_set = true;
                frm.owner_actor_id = Some(self.actor_id);
            }
            self.saved_on = frm.on;
            self.saved_pos = frm.pos;
            self.saved_rot = frm.rot;
            self.saved_parent = frm.parent_id;
            self.pos = frm.pos;
            self.dir = frm.dir;
        } else {
            self.pos = Vec3::default();
            self.dir = Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            };
        }
        self.dead = false;
        self.alive = true;
        self.rendered = false;
    }

    fn base_game_done(&mut self, frame: Option<&mut ActorFrameState>) {
        let Some(frm) = frame else {
            return;
        };
        frm.on = true;
        frm.parent_id = self.saved_parent;
        frm.pos = self.saved_pos;
        frm.rot = self.saved_rot;
        frm.update_count = frm.update_count.saturating_add(1);
        frm.on = self.saved_on;
        if self.frame_actor_set && frm.owner_actor_id.is_some() {
            frm.owner_actor_id = None;
        }
    }

    /// `C_racecam::GameInit` (`Game.exe` RVA `0x196380`).
    ///
    /// Runs `C_actor::GameInit`, marks `not_saved = true`, resets `race_camera`'s
    /// frame & gates to `0`, registers it with `G_Camera` when a championship race
    /// (`racing_active`, i.e. `CRacing != NULL`) is active, and sets `ACTSTATE_NONE`.
    pub fn game_init(
        &mut self,
        frame: Option<&mut ActorFrameState>,
        racing_active: bool,
        camera: &mut GameCameraRegistry,
    ) {
        let frame_id = frame.as_ref().map(|f| f.id);
        self.base_game_init(frame);
        self.not_saved = true;
        self.race_camera.frame_id = frame_id;
        self.race_camera.gate_from = 0;
        self.race_camera.gate_to = 0;
        if racing_active {
            camera.add_race_camera(self.race_camera.clone());
        }
        self.act_state = ACTSTATE_NONE;
    }

    /// `C_racecam::GameDone` (`Game.exe` RVA `0x1963d0`).
    ///
    /// Runs `C_actor::GameDone` and removes this actor's `race_camera` from `G_Camera`.
    pub fn game_done(
        &mut self,
        frame: Option<&mut ActorFrameState>,
        camera: &mut GameCameraRegistry,
    ) {
        self.base_game_done(frame);
        camera.remove_race_camera(self.race_camera.camera_id);
    }
}

// ---------------------------------------------------------------------------
// Group 5: C_controls::Update, GetLastInput, GetControlName
// (game/input/controls.cpp)
// ---------------------------------------------------------------------------

/// Type aliases avoiding raw `[T; N]` in function signatures.
pub type ControlKeySlots = [u8; MAX_CONTROL_KEYS];
pub type MouseRefCounts = [u8; 4];
pub type MouseAxisScales = [f32; NUM_MOUSE_AXES];
pub type JoySliderValues = [f32; 2];
pub type JoyPovAngles = [f32; JOY_NUM_POVS];
pub type JoyPovCentered = [bool; JOY_NUM_POVS];
pub type JoyButtonGroups = [u32; 4];

/// Control binding record (`S_control`, `game/input/controls.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SControl {
    pub half: i32,
    pub device: u16,
    pub code: u16,
    pub joy: i32,
}

/// Joystick state snapshot (`S_joy_state`, `ijoy/ijoy.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JoyState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rx: f32,
    pub ry: f32,
    pub rz: f32,
    pub slider: JoySliderValues,
    pub pov: JoyPovAngles,
    pub pov_centered: JoyPovCentered,
    pub buttons: JoyButtonGroups,
}

impl Default for JoyState {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rx: 0.0,
            ry: 0.0,
            rz: 0.0,
            slider: [0.0; 2],
            pov: [0.0; JOY_NUM_POVS],
            pov_centered: [true; JOY_NUM_POVS],
            buttons: [0; 4],
        }
    }
}

impl JoyState {
    fn axis_value(&self, axis: usize) -> f32 {
        let raw = match axis {
            JOY_X => self.x,
            JOY_Y => self.y,
            JOY_Z => self.z,
            JOY_RX => self.rx,
            JOY_RY => self.ry,
            JOY_RZ => self.rz,
            JOY_SLIDER0 => self.slider[0],
            JOY_SLIDER1 => self.slider[1],
            _ => 0.0,
        };
        if raw.is_finite() {
            raw
        } else {
            0.0
        }
    }
}

/// Abstract joystick device (`C_Joy`, `ijoy/ijoy.h`).
pub trait JoyDevice {
    fn update(&mut self, flags: u32);
    fn get_state(&self) -> JoyState;
    fn get_state_changes(&self) -> JoyState;
    fn get_axis_state(&self, axis: usize) -> f32;
    fn get_axis_mode(&self, axis: usize) -> u32;
    fn set_axis_mode(&mut self, axis: usize, mode: u32);
    fn get_axis_name(&self, axis: usize) -> Option<String>;
    fn get_button_name(&self, button: usize) -> Option<String>;
    fn get_pov_name(&self, pov: usize) -> Option<String>;
}

/// Abstract graphics/input host (`IGraph`, `ls3df/IGraph/IGraph.h`).
pub trait InputGraph {
    fn process_win_messages(&mut self);
    fn update_mouse_data(&mut self);
    fn update_keyboard_data(&mut self);
    fn define_keys(&mut self, keys: &ControlKeySlots);
    fn read_keys(&self) -> u64;
    fn read_key(&self) -> u8;
    fn get_shift_keys(&self, buffered: bool) -> u32;
    fn get_mouse_buttons(&self) -> u32;
    fn mouse_rx(&self) -> i32;
    fn mouse_ry(&self) -> i32;
    fn mouse_rz(&self) -> i32;
    fn get_key_name(&self, dik_code: u8) -> Option<String>;
}

/// Abstract localized text database (`G_TextDatabase`, `ui/g_textdb.h`).
pub trait TextDatabase {
    fn get_text(&self, id: u32) -> Option<String>;
}

/// Joystick slot owned by `Controls` (`S_joy`, `game/input/controls.h`).
pub struct JoySlot {
    pub device: Box<dyn JoyDevice>,
    pub state: JoyState,
    pub changes: JoyState,
}

/// Computes a POV hat's 4-way/diagonal direction bits from its angle in radians
/// (`GetPOVDirection`, `game/input/controls.cpp:242-271`).
pub fn get_pov_direction(angle: f32) -> i32 {
    if !angle.is_finite() {
        return 0;
    }
    if angle > 3.16 {
        if angle > 4.72 {
            CONTROL_POV_LEFT | CONTROL_POV_UP
        } else if angle < 4.69 {
            CONTROL_POV_DOWN | CONTROL_POV_LEFT
        } else {
            CONTROL_POV_LEFT
        }
    } else if angle < 3.12 {
        if angle < 1.5 {
            if angle > 0.1 {
                CONTROL_POV_UP | CONTROL_POV_RIGHT
            } else {
                CONTROL_POV_UP
            }
        } else if angle > 1.6 {
            CONTROL_POV_RIGHT | CONTROL_POV_DOWN
        } else {
            CONTROL_POV_RIGHT
        }
    } else {
        CONTROL_POV_DOWN
    }
}

fn clamp_and_scale_mouse_axis(raw: f32, scale: f32) -> f32 {
    if !raw.is_finite() || !scale.is_finite() || scale == 0.0 || raw == 0.0 {
        return 0.0;
    }
    let limit = scale.abs();
    let clamped = raw.clamp(-limit, limit);
    clamped / scale
}

/// Player input controls manager (`C_controls`, `game/input/controls.h` / `controls.cpp`).
pub struct Controls {
    pub joys: Vec<JoySlot>,
    pub last_input: SControl,
    pub keys: ControlKeySlots,
    pub key_refs: ControlKeySlots,
    pub mouse_refs: MouseRefCounts,
    pub mouse_scale: MouseAxisScales,
    pub controls: Vec<SControl>,
    pub values: Vec<f32>,
    pub pressed: Vec<f32>,
    pub key_mask: u64,
    pub mouse_mask: u32,
    pub name: String,
}

impl Default for Controls {
    fn default() -> Self {
        Self::new()
    }
}

impl Controls {
    /// Initializes `C_controls` with default `mouse_scale = [20.0, 20.0, 20.0]`.
    pub fn new() -> Self {
        Self {
            joys: Vec::new(),
            last_input: SControl::default(),
            keys: [0; MAX_CONTROL_KEYS],
            key_refs: [0; MAX_CONTROL_KEYS],
            mouse_refs: [0; 4],
            mouse_scale: [20.0, 20.0, 20.0],
            controls: Vec::new(),
            values: Vec::new(),
            pressed: Vec::new(),
            key_mask: u64::MAX,
            mouse_mask: 0,
            name: String::new(),
        }
    }

    /// Sets the mouse axis scale divisors (`C_controls::SetMouseScale`).
    pub fn set_mouse_scale(&mut self, x: i32, y: i32, z: i32) -> bool {
        self.mouse_scale[MOUSE_AXIS_X] = x as f32;
        self.mouse_scale[MOUSE_AXIS_Y] = y as f32;
        self.mouse_scale[MOUSE_AXIS_Z] = z as f32;
        true
    }

    /// Registers a joystick device (up to `MAX_JOYS`).
    pub fn add_joy(&mut self, device: Box<dyn JoyDevice>) -> bool {
        if self.joys.len() >= MAX_JOYS {
            return false;
        }
        self.joys.push(JoySlot {
            device,
            state: JoyState::default(),
            changes: JoyState::default(),
        });
        true
    }

    /// Snapshots joystick states into `changes` for `get_last_input` (`C_controls::SaveJoyStates`).
    pub fn save_joy_states(&mut self) {
        for slot in self.joys.iter_mut().rev() {
            slot.device.update(JOY_UPDATE_RESET);
            slot.changes = slot.device.get_state();
        }
    }

    /// Binds or unbinds a control slot (`C_controls::SetControl`).
    pub fn set_control(
        &mut self,
        binding: Option<SControl>,
        index: isize,
        igraph: &mut dyn InputGraph,
    ) -> bool {
        if index < 0 {
            return false;
        }
        let idx = index as usize;
        if idx >= MAX_CONTROLS {
            return false;
        }

        // Validate joystick bounds and key-slot availability before mutating any state.
        let old = self.controls.get(idx).copied().unwrap_or_default();
        if let Some(b) = binding {
            if b.device == CONTROL_JOY {
                if b.joy < 0 || (b.joy as usize) >= self.joys.len() {
                    return false;
                }
            } else if b.device == CONTROL_KEY {
                let new_code = (b.code & 0xff) as u8;
                let has_existing = self.keys.contains(&new_code);
                let has_free = self.keys.contains(&0);
                let old_frees_slot = if old.device == CONTROL_KEY {
                    let old_code = (old.code & 0xff) as u8;
                    self.keys
                        .iter()
                        .position(|&k| k == old_code)
                        .is_some_and(|pos| self.key_refs[pos] <= 1)
                } else {
                    false
                };
                if !has_existing && !has_free && !old_frees_slot {
                    return false;
                }
            }
        }

        if idx >= self.controls.len() {
            let new_len = idx + 1;
            let extra = new_len - self.controls.len();
            if self.controls.try_reserve_exact(extra).is_err()
                || self.values.try_reserve_exact(extra).is_err()
                || self.pressed.try_reserve_exact(extra).is_err()
            {
                return false;
            }
            self.controls.resize(new_len, SControl::default());
            self.values.resize(new_len, 0.0);
            self.pressed.resize(new_len, 0.0);
        }

        // Release old key / mouse button ref count.
        if old.device == CONTROL_KEY {
            let code = (old.code & 0xff) as u8;
            if let Some(pos) = self.keys.iter().position(|&k| k == code) {
                self.key_refs[pos] = self.key_refs[pos].saturating_sub(1);
                if self.key_refs[pos] == 0 {
                    self.keys[pos] = 0;
                    igraph.define_keys(&self.keys);
                }
            }
        } else if old.device == CONTROL_MOUSE {
            let m_idx = match old.code {
                MBUT_LEFT => Some(0usize),
                MBUT_RIGHT => Some(1usize),
                MBUT_MIDDLE => Some(2usize),
                _ => None,
            };
            if let Some(mi) = m_idx {
                self.mouse_refs[mi] = self.mouse_refs[mi].saturating_sub(1);
            }
        }

        match binding {
            Some(b) => {
                if b.device == CONTROL_KEY {
                    let code = (b.code & 0xff) as u8;
                    if let Some(pos) = self.keys.iter().position(|&k| k == code) {
                        self.key_refs[pos] = self.key_refs[pos].saturating_add(1);
                    } else if let Some(free_pos) = self.keys.iter().position(|&k| k == 0) {
                        self.keys[free_pos] = code;
                        igraph.define_keys(&self.keys);
                        self.key_refs[free_pos] = self.key_refs[free_pos].saturating_add(1);
                    } else {
                        return false;
                    }
                } else if b.device == CONTROL_MOUSE {
                    let m_idx = match b.code {
                        MBUT_LEFT => Some(0usize),
                        MBUT_RIGHT => Some(1usize),
                        MBUT_MIDDLE => Some(2usize),
                        _ => None,
                    };
                    if let Some(mi) = m_idx {
                        self.mouse_refs[mi] = self.mouse_refs[mi].saturating_add(1);
                    }
                } else if b.device == CONTROL_JOY {
                    if b.joy < 0 || (b.joy as usize) >= self.joys.len() {
                        return false;
                    }
                    let slot = &mut self.joys[b.joy as usize];
                    if b.half == CONTROL_AXIS_PEDAL && b.code < 0xff {
                        slot.device
                            .set_axis_mode(usize::from(b.code), JOY_AXIS_POSITIVE);
                    } else {
                        slot.device.set_axis_mode(usize::from(b.code), 0);
                    }
                }
                self.controls[idx] = b;
            }
            None => {
                self.controls[idx] = SControl::default();
            }
        }
        true
    }

    /// Reads one control's value or pressed value (`C_controls::GetValue`).
    pub fn get_value(&self, index: isize, flags: u32) -> f32 {
        if index < 0 {
            return 0.0;
        }
        let idx = index as usize;
        if (flags & CONTROLS_PRESSED) != 0 {
            self.pressed.get(idx).copied().unwrap_or(0.0)
        } else {
            self.values.get(idx).copied().unwrap_or(0.0)
        }
    }

    /// Reads keyboard, mouse, and joystick state into `values` and `pressed`
    /// (`C_controls::Update`, `Game.exe` RVA `0xf0620`).
    pub fn update(&mut self, update_input: bool, igraph: &mut dyn InputGraph) {
        for slot in self.joys.iter_mut().rev() {
            if update_input {
                slot.device.update(JOY_UPDATE_RESET);
            }
            slot.state = slot.device.get_state();
            slot.changes = slot.device.get_state_changes();
        }

        if update_input {
            igraph.process_win_messages();
            igraph.update_mouse_data();
            igraph.update_keyboard_data();
        }

        let keys_down = igraph.read_keys();
        let buttons = igraph.get_mouse_buttons();
        let mx_raw = igraph.mouse_rx() as f32;
        let my_raw = igraph.mouse_ry() as f32;
        let mz_raw = igraph.mouse_rz() as f32;

        let mut mrefs = self.mouse_refs;
        self.mouse_mask = !(self.mouse_mask & buttons) ^ buttons;

        let mut krefs = self.key_refs;
        self.key_mask &= keys_down;
        self.key_mask = !self.key_mask;
        self.key_mask ^= keys_down;

        let mx = clamp_and_scale_mouse_axis(mx_raw, self.mouse_scale[MOUSE_AXIS_X]);
        let my = clamp_and_scale_mouse_axis(my_raw, self.mouse_scale[MOUSE_AXIS_Y]);
        let mz = clamp_and_scale_mouse_axis(mz_raw, self.mouse_scale[MOUSE_AXIS_Z]);

        let count = self
            .controls
            .len()
            .min(self.values.len())
            .min(self.pressed.len());
        for i in (0..count).rev() {
            let ctrl = self.controls[i];
            match ctrl.device {
                CONTROL_KEY => {
                    let target = (ctrl.code & 0xff) as u8;
                    let mut k = 0usize;
                    while k < MAX_CONTROL_KEYS && self.keys[k] != target {
                        k += 1;
                    }
                    if k < MAX_CONTROL_KEYS {
                        let bit = 1u64 << k;
                        self.values[i] = if (keys_down & bit) != 0 { 1.0 } else { 0.0 };
                        if (keys_down & bit) != 0 && (self.key_mask & bit) != 0 {
                            krefs[k] = krefs[k].saturating_sub(1);
                            if krefs[k] < 1 {
                                self.key_mask &= !bit;
                            }
                            self.pressed[i] = 1.0;
                        } else {
                            self.pressed[i] = 0.0;
                        }
                    } else {
                        self.values[i] = 0.0;
                        self.pressed[i] = 0.0;
                    }
                }
                CONTROL_MOUSE => {
                    self.values[i] = 0.0;
                    match ctrl.code {
                        MBUT_LEFT | MBUT_RIGHT | MBUT_MIDDLE => {
                            let button = match ctrl.code {
                                MBUT_LEFT => 0usize,
                                MBUT_RIGHT => 1usize,
                                _ => 2usize,
                            };
                            let bit = 1u32 << button;
                            self.values[i] = if (buttons & bit) != 0 { 1.0 } else { 0.0 };
                            if (buttons & bit) != 0 && (self.mouse_mask & bit) != 0 {
                                mrefs[button] = mrefs[button].saturating_sub(1);
                                if mrefs[button] < 1 {
                                    self.mouse_mask &= !bit;
                                }
                                self.pressed[i] = 1.0;
                            } else {
                                self.pressed[i] = 0.0;
                            }
                        }
                        CONTROL_MOUSE_X => {
                            match ctrl.half {
                                CONTROL_AXIS_POSITIVE => {
                                    if mx > 0.0 {
                                        self.values[i] = mx;
                                    }
                                }
                                CONTROL_AXIS_NEGATIVE => {
                                    if mx < 0.0 {
                                        self.values[i] = -mx;
                                    }
                                }
                                _ => self.values[i] = mx,
                            }
                            self.pressed[i] = self.values[i];
                        }
                        CONTROL_MOUSE_Y => {
                            match ctrl.half {
                                CONTROL_AXIS_POSITIVE => {
                                    if my > 0.0 {
                                        self.values[i] = my;
                                    }
                                }
                                CONTROL_AXIS_NEGATIVE => {
                                    if my < 0.0 {
                                        self.values[i] = -my;
                                    }
                                }
                                _ => self.values[i] = my,
                            }
                            self.pressed[i] = self.values[i];
                        }
                        CONTROL_MOUSE_Z => {
                            match ctrl.half {
                                CONTROL_AXIS_POSITIVE => {
                                    if mz > 0.0 {
                                        self.values[i] = mz;
                                    }
                                }
                                CONTROL_AXIS_NEGATIVE => {
                                    if mz < 0.0 {
                                        self.values[i] = -mz;
                                    }
                                }
                                _ => self.values[i] = mz,
                            }
                            self.pressed[i] = self.values[i];
                        }
                        _ => {}
                    }
                }
                CONTROL_JOY => {
                    self.values[i] = 0.0;
                    self.pressed[i] = 0.0;
                    if ctrl.joy >= 0 && (ctrl.joy as usize) < self.joys.len() {
                        let slot = &self.joys[ctrl.joy as usize];
                        let code = i32::from(ctrl.code);
                        if code > 0xff && code < i32::from(CONTROL_JOY_POV) {
                            let btn_idx = u32::from(ctrl.code & 0xff);
                            if let Some(bit) = 1u32.checked_shl(btn_idx) {
                                if (slot.state.buttons[0] & bit) != 0 {
                                    self.values[i] = 1.0;
                                }
                                if (slot.changes.buttons[0] & bit) != 0 {
                                    self.pressed[i] = 1.0;
                                }
                            }
                        } else if code >= i32::from(CONTROL_JOY_POV) {
                            let pov = ((code >> 4) & 0xf) as usize;
                            if pov < JOY_NUM_POVS {
                                let dir_mask = i32::from(ctrl.code) & 0xf;
                                if !slot.state.pov_centered[pov]
                                    && (get_pov_direction(slot.state.pov[pov]) & dir_mask) != 0
                                {
                                    self.values[i] = 1.0;
                                }
                                if !slot.changes.pov_centered[pov]
                                    && (get_pov_direction(slot.changes.pov[pov]) & dir_mask) != 0
                                {
                                    self.pressed[i] = 1.0;
                                }
                            }
                        } else {
                            let axis_val = slot.state.axis_value(code as usize);
                            match ctrl.half {
                                CONTROL_AXIS_POSITIVE => {
                                    if axis_val > 0.0 {
                                        self.values[i] = axis_val;
                                    }
                                }
                                CONTROL_AXIS_NEGATIVE => {
                                    if axis_val < 0.0 {
                                        self.values[i] = -axis_val;
                                    }
                                }
                                _ => {
                                    self.values[i] = axis_val;
                                }
                            }
                            self.pressed[i] = self.values[i];
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Detects the most recently activated player input across keyboard, mouse, and joysticks
    /// (`C_controls::GetLastInput`, `Game.exe` RVA `0xf11f0`).
    pub fn get_last_input(
        &mut self,
        flags: u32,
        update: bool,
        igraph: &mut dyn InputGraph,
    ) -> Option<SControl> {
        self.last_input = SControl {
            device: CONTROL_NONE,
            code: 0,
            joy: 0,
            half: CONTROL_AXIS_FULL,
        };

        for slot in self.joys.iter_mut().rev() {
            if update {
                slot.device.update(JOY_UPDATE_RESET);
            }
            slot.state = slot.device.get_state();
        }
        if update {
            igraph.process_win_messages();
            igraph.update_mouse_data();
            igraph.update_keyboard_data();
        }

        let shift_keys = igraph.get_shift_keys(false);
        let key = igraph.read_key();
        let buttons = igraph.get_mouse_buttons();
        let rx = igraph.mouse_rx();
        let ry = igraph.mouse_ry();
        let rz = igraph.mouse_rz();

        if (flags & LASTINPUT_NO_KEYS) == 0 && (shift_keys != 0 || key != 0) {
            self.last_input.device = CONTROL_KEY;
            if shift_keys != 0 {
                if (shift_keys & SKEY_LSHIFT) != 0 {
                    self.last_input.code = DIK_LSHIFT;
                } else if (shift_keys & SKEY_RSHIFT) != 0 {
                    self.last_input.code = DIK_RSHIFT;
                } else if (shift_keys & SKEY_LCTRL) != 0 {
                    self.last_input.code = DIK_LCONTROL;
                } else if (shift_keys & SKEY_RCTRL) != 0 {
                    self.last_input.code = DIK_RCONTROL;
                } else if (shift_keys & SKEY_LALT) != 0 {
                    self.last_input.code = DIK_LMENU;
                } else if (shift_keys & SKEY_RALT) != 0 {
                    self.last_input.code = DIK_RMENU;
                }
            } else {
                self.last_input.code = u16::from(key);
            }
            self.last_input.joy = 0;
            self.last_input.half = CONTROL_AXIS_FULL;
            return Some(self.last_input);
        }

        if (flags & LASTINPUT_NO_MOUSE_BUTTONS) == 0 {
            for btn in [MBUT_LEFT, MBUT_RIGHT, MBUT_MIDDLE] {
                if (buttons & u32::from(btn)) != 0 {
                    self.last_input.device = CONTROL_MOUSE;
                    self.last_input.code = btn;
                    self.last_input.joy = 0;
                    self.last_input.half = CONTROL_AXIS_FULL;
                    return Some(self.last_input);
                }
            }
        }

        if (flags & LASTINPUT_NO_MOUSE_AXES) == 0 {
            let mouse_checks = [
                (rx, CONTROL_MOUSE_X),
                (ry, CONTROL_MOUSE_Y),
                (rz, CONTROL_MOUSE_Z),
            ];
            for (delta, axis_code) in mouse_checks {
                if delta > MOUSE_MOVE_MIN {
                    self.last_input.device = CONTROL_MOUSE;
                    self.last_input.code = axis_code;
                    self.last_input.joy = 0;
                    self.last_input.half = CONTROL_AXIS_POSITIVE;
                    return Some(self.last_input);
                }
                if delta < -MOUSE_MOVE_MIN {
                    self.last_input.device = CONTROL_MOUSE;
                    self.last_input.code = axis_code;
                    self.last_input.joy = 0;
                    self.last_input.half = CONTROL_AXIS_NEGATIVE;
                    return Some(self.last_input);
                }
            }
        }

        for i in (0..self.joys.len()).rev() {
            let slot = &self.joys[i];
            if (flags & LASTINPUT_NO_JOY_BUTTONS) == 0 {
                let mut bits = slot.state.buttons[0];
                let mut n = 0u16;
                while (bits & 1) == 0 && n < 32 {
                    bits >>= 1;
                    n += 1;
                }
                if n < 32 {
                    self.last_input.device = CONTROL_JOY;
                    self.last_input.code = CONTROL_JOY_BUTTON + n;
                    self.last_input.joy = i as i32;
                    return Some(self.last_input);
                }
            }

            if (flags & LASTINPUT_NO_POVS) == 0 {
                for n in 0..JOY_NUM_POVS {
                    if !slot.state.pov_centered[n] {
                        let angle = slot.state.pov[n];
                        if !angle.is_finite() {
                            continue;
                        }
                        let direction = if angle > 4.69 {
                            CONTROL_POV_LEFT
                        } else if angle > 3.12 {
                            CONTROL_POV_DOWN
                        } else if angle > 1.5 {
                            CONTROL_POV_RIGHT
                        } else {
                            CONTROL_POV_UP
                        };
                        self.last_input.device = CONTROL_JOY;
                        self.last_input.code =
                            CONTROL_JOY_POV + (n as u16) * 16 + (direction as u16);
                        self.last_input.joy = i as i32;
                        return Some(self.last_input);
                    }
                }
            }

            if (flags & LASTINPUT_NO_JOY_AXES) == 0 {
                for axis in 0..JOY_NUM_AXES {
                    let value = slot.device.get_axis_state(axis);
                    let start = slot.changes.axis_value(axis);
                    if !value.is_finite() || !start.is_finite() {
                        continue;
                    }
                    let mode = slot.device.get_axis_mode(axis);
                    if (mode & JOY_AXIS_RAW) == 0 {
                        if (mode & JOY_AXIS_RELATIVE) != 0 {
                            let threshold = if (mode & JOY_AXIS_POSITIVE) != 0 {
                                0.3
                            } else {
                                0.5
                            };
                            if value.abs() > threshold {
                                self.last_input.device = CONTROL_JOY;
                                self.last_input.code = axis as u16;
                                self.last_input.joy = i as i32;
                                self.last_input.half = if value > 0.0 {
                                    CONTROL_AXIS_POSITIVE
                                } else {
                                    CONTROL_AXIS_NEGATIVE
                                };
                                return Some(self.last_input);
                            }
                        } else {
                            let threshold = if (mode & JOY_AXIS_POSITIVE) != 0 {
                                0.5
                            } else {
                                0.7
                            };
                            if (value - start).abs() > threshold {
                                self.last_input.device = CONTROL_JOY;
                                self.last_input.code = axis as u16;
                                self.last_input.joy = i as i32;
                                self.last_input.half = if value > start {
                                    CONTROL_AXIS_POSITIVE
                                } else {
                                    CONTROL_AXIS_NEGATIVE
                                };
                                return Some(self.last_input);
                            }
                        }
                    } else if (flags & LASTINPUT_NO_RAW_AXES) == 0 && value != start {
                        self.last_input.device = CONTROL_JOY;
                        self.last_input.code = axis as u16;
                        self.last_input.joy = i as i32;
                        self.last_input.half = if value > 0.0 {
                            CONTROL_AXIS_POSITIVE
                        } else {
                            CONTROL_AXIS_NEGATIVE
                        };
                        return Some(self.last_input);
                    }
                }
            }
        }

        None
    }

    /// Resolves the display name of a control binding
    /// (`C_controls::GetControlName`, `Game.exe` RVA `0xf1830`).
    pub fn get_control_name(
        &mut self,
        control: Option<&SControl>,
        igraph: &dyn InputGraph,
        text_db: &dyn TextDatabase,
    ) -> Option<String> {
        let ctrl = control?;
        self.name.clear();
        match ctrl.device {
            CONTROL_NONE => None,
            CONTROL_KEY => {
                let key = (ctrl.code & 0xff) as u8;
                if let Some(raw_name) = igraph.get_key_name(key) {
                    self.name = truncate_utf8(&raw_name, MAX_CONTROL_NAME_LEN).to_string();
                }
                Some(self.name.clone())
            }
            CONTROL_MOUSE => match ctrl.code {
                MBUT_LEFT => text_db.get_text(TEXT_MOUSE_LEFT),
                MBUT_RIGHT => text_db.get_text(TEXT_MOUSE_RIGHT),
                MBUT_MIDDLE => text_db.get_text(TEXT_MOUSE_MIDDLE),
                CONTROL_MOUSE_X => text_db.get_text(TEXT_MOUSE_X),
                CONTROL_MOUSE_Y => text_db.get_text(TEXT_MOUSE_Y),
                CONTROL_MOUSE_Z => text_db.get_text(TEXT_MOUSE_Z),
                _ => None,
            },
            CONTROL_JOY => {
                if ctrl.joy >= 0 && (ctrl.joy as usize) < self.joys.len() {
                    let slot = &self.joys[ctrl.joy as usize];
                    if ctrl.code < 0xff {
                        return slot.device.get_axis_name(usize::from(ctrl.code));
                    }
                    if ctrl.code > 0xff && ctrl.code < CONTROL_JOY_POV {
                        return slot.device.get_button_name(usize::from(ctrl.code & 0xff));
                    }
                    if ctrl.code >= CONTROL_JOY_POV {
                        let pov = usize::from((ctrl.code & 0xf0) >> 4);
                        return slot.device.get_pov_name(pov);
                    }
                    None
                } else {
                    text_db.get_text(TEXT_JOY_NOT_CONNECTED)
                }
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct MockInputGraph {
        win_msg_calls: usize,
        mouse_update_calls: usize,
        kb_update_calls: usize,
        defined_keys: ControlKeySlots,
        keys_down: u64,
        single_key: u8,
        shift_keys: u32,
        mouse_buttons: u32,
        rx: i32,
        ry: i32,
        rz: i32,
        key_names: BTreeMap<u8, String>,
    }

    impl Default for MockInputGraph {
        fn default() -> Self {
            Self {
                win_msg_calls: 0,
                mouse_update_calls: 0,
                kb_update_calls: 0,
                defined_keys: [0; MAX_CONTROL_KEYS],
                keys_down: 0,
                single_key: 0,
                shift_keys: 0,
                mouse_buttons: 0,
                rx: 0,
                ry: 0,
                rz: 0,
                key_names: BTreeMap::new(),
            }
        }
    }

    impl InputGraph for MockInputGraph {
        fn process_win_messages(&mut self) {
            self.win_msg_calls += 1;
        }
        fn update_mouse_data(&mut self) {
            self.mouse_update_calls += 1;
        }
        fn update_keyboard_data(&mut self) {
            self.kb_update_calls += 1;
        }
        fn define_keys(&mut self, keys: &ControlKeySlots) {
            self.defined_keys = *keys;
        }
        fn read_keys(&self) -> u64 {
            self.keys_down
        }
        fn read_key(&self) -> u8 {
            self.single_key
        }
        fn get_shift_keys(&self, _buffered: bool) -> u32 {
            self.shift_keys
        }
        fn get_mouse_buttons(&self) -> u32 {
            self.mouse_buttons
        }
        fn mouse_rx(&self) -> i32 {
            self.rx
        }
        fn mouse_ry(&self) -> i32 {
            self.ry
        }
        fn mouse_rz(&self) -> i32 {
            self.rz
        }
        fn get_key_name(&self, dik_code: u8) -> Option<String> {
            self.key_names.get(&dik_code).cloned()
        }
    }

    struct MockJoy {
        state: JoyState,
        changes: JoyState,
        axis_modes: [u32; JOY_NUM_AXES],
        update_calls: usize,
    }

    impl MockJoy {
        fn new() -> Self {
            Self {
                state: JoyState::default(),
                changes: JoyState::default(),
                axis_modes: [0; JOY_NUM_AXES],
                update_calls: 0,
            }
        }
    }

    impl JoyDevice for MockJoy {
        fn update(&mut self, _flags: u32) {
            self.update_calls += 1;
        }
        fn get_state(&self) -> JoyState {
            self.state
        }
        fn get_state_changes(&self) -> JoyState {
            self.changes
        }
        fn get_axis_state(&self, axis: usize) -> f32 {
            self.state.axis_value(axis)
        }
        fn get_axis_mode(&self, axis: usize) -> u32 {
            self.axis_modes.get(axis).copied().unwrap_or(0)
        }
        fn set_axis_mode(&mut self, axis: usize, mode: u32) {
            if let Some(slot) = self.axis_modes.get_mut(axis) {
                *slot = mode;
            }
        }
        fn get_axis_name(&self, axis: usize) -> Option<String> {
            Some(format!("JoyAxis{}", axis))
        }
        fn get_button_name(&self, button: usize) -> Option<String> {
            Some(format!("JoyBtn{}", button))
        }
        fn get_pov_name(&self, pov: usize) -> Option<String> {
            Some(format!("JoyPov{}", pov))
        }
    }

    #[derive(Default)]
    struct MockTextDb {
        entries: BTreeMap<u32, String>,
    }

    impl TextDatabase for MockTextDb {
        fn get_text(&self, id: u32) -> Option<String> {
            self.entries.get(&id).cloned()
        }
    }

    // --- Group 1: CStrRep, CStr, CFstr ---

    #[test]
    fn cstr_rep_concat_and_delete() {
        let rep = CStrRep::from_concat(b"sounds\\", b"engine.wav", 7, 10);
        assert_eq!(rep.size(), 17);
        assert_eq!(&rep.data[..17], b"sounds\\engine.wav");
        assert_eq!(rep.data[17], 0);
        let freed = CStrRep::delete_rep(Box::new(rep), 9);
        assert_eq!(freed, 9 + 17);
    }

    #[test]
    fn cstr_from_cstr_copy_cow_append_and_drop() {
        let null_str = CStr::from_cstr(None);
        assert!(null_str.is_empty());
        assert_eq!(null_str.ref_count(), 0);

        let a = CStr::from_cstr(Some("hello"));
        assert_eq!(a.size(), 5);
        assert_eq!(a.ref_count(), 1);
        assert_eq!(a.to_upper(i32::from(b'z')), i32::from(b'Z'));
        assert_eq!(a.to_upper(i32::from(b'7')), i32::from(b'7'));

        let mut b = CStr::new();
        b.assign_copy(&a);
        assert_eq!(a.ref_count(), 2);
        assert_eq!(b.ref_count(), 2);
        assert_eq!(a, b);

        // Self-assignment keeps refcount valid.
        let snapshot = b.clone();
        b.assign_copy(&snapshot);
        drop(snapshot);
        assert_eq!(a.ref_count(), 2);

        // Copy-on-write via index_mut detaches `b` without modifying `a`.
        assert!(b.index_mut(-1).is_none());
        assert!(b.index_mut(5).is_none());
        *b.index_mut(0).expect("valid index") = b'H';
        assert_eq!(a.as_str(), Some("hello"));
        assert_eq!(b.as_str(), Some("Hello"));
        assert_eq!(a.ref_count(), 1);
        assert_eq!(b.ref_count(), 1);

        // Append on null and non-null strings.
        let mut c = CStr::new();
        c.append_str(Some("abc"));
        assert_eq!(c.as_str(), Some("abc"));
        c.append_str(Some("_def"));
        assert_eq!(c.as_str(), Some("abc_def"));

        assert!(c.scalar_deleting_drop(1));
        assert!(!a.scalar_deleting_drop(0));
    }

    #[test]
    fn cstr_match_and_cfstr_formatting() {
        let s = CStr::from_cstr(Some("Sounds\\Car_01.wav"));
        assert!(s.match_mask(&CStr::from_cstr(Some("sounds\\car_??.wav"))));
        assert!(s.match_mask(&CStr::from_cstr(Some("SOUNDS\\*"))));
        assert!(!s.match_mask(&CStr::from_cstr(Some("models\\*"))));
        assert!(CStr::new().match_mask(&CStr::new()));
        assert!(!s.match_mask(&CStr::new()));

        let f = CFstr::format(
            "Failed to open file: %s (%03d, 0x%X, %.2f)%%",
            &[
                FmtArg::Str("horn.wav"),
                FmtArg::Int(7),
                FmtArg::Uint(0x2a),
                FmtArg::Float(1.5),
            ],
        );
        assert_eq!(
            f.as_cstr().as_str(),
            Some("Failed to open file: horn.wav (007, 0x2A, 1.50)%")
        );

        // Clamps cleanly at MAX_FSTR_LEN (1023).
        let huge = "A".repeat(1500);
        let clamped = CFstr::format("%s", &[FmtArg::Str(&huge)]);
        assert_eq!(clamped.as_cstr().size(), MAX_FSTR_LEN);
    }

    // --- Group 2: ChunkIntAllocator ---

    #[test]
    fn chunk_int_allocator_lifecycle() {
        let mut alloc = ChunkIntAllocator::new();
        assert_eq!(alloc.live_blocks(), 0);
        assert!(!alloc.deallocate(0, 0));

        let h1 = alloc.allocate(16).expect("allocate 16 ints");
        let h2 = alloc.allocate(4).expect("allocate 4 ints");
        assert_eq!(alloc.live_blocks(), 2);
        alloc.get_mut(h1).expect("h1 live")[0] = 0x1234;
        assert_eq!(alloc.get_mut(h1).expect("h1 live")[0], 0x1234);

        assert!(alloc.deallocate(h1, 16));
        assert!(!alloc.deallocate(h1, 16));
        assert_eq!(alloc.live_blocks(), 1);
        assert_eq!(alloc.deallocated_blocks(), 1);

        // Oversized allocation rejected safely.
        assert!(alloc.allocate(MAX_CHUNK_ALLOC_ELEMENTS + 1).is_none());
        assert!(alloc.deallocate(h2, 4));
        assert_eq!(alloc.live_blocks(), 0);
    }

    // --- Group 3: SoundSource & I3D Caches ---

    #[test]
    fn sound_source_get_file_name_and_sound_cache_duplicate() {
        let empty = SoundSource::new(None, 0);
        assert_eq!(empty.get_file_name(), "");

        let src_info = SoundSource::new(Some("sfx\\shot.wav"), 0x208);
        assert_eq!(src_info.get_file_name(), "sfx\\shot.wav");

        let mut loader = MemoryCacheLoader::default();
        loader.insert_ok("sfx\\shot.wav", "sfx\\shot.wav");

        let mut src = CachedSound::new(1);
        src.sound_source = Some(src_info);
        src.open_flags = 0x208;

        let mut dst = CachedSound::new(2);
        let res = I3dSoundCache::duplicate(&mut dst, &src, &mut loader);
        assert_eq!(res, I3D_OK);
        assert_eq!(dst.get_open_flags(), 0x208);
        assert_eq!(
            dst.get_sound_source().map(SoundSource::get_file_name),
            Some("sfx\\shot.wav")
        );
    }

    #[test]
    fn sound_cache_dirs_open_create_evict_and_make_relative() {
        let mut cache = I3dSoundCache::new();
        cache.core.add_dir("sounds");
        cache.core.add_dir("missions\\01\\");
        cache.core.add_dir("sounds"); // moves "sounds\\" to end via DelDir + push
        assert_eq!(cache.core.num_dirs(), 2);
        assert_eq!(
            cache.core.get_dir(0).and_then(CStr::as_str),
            Some("missions\\01\\")
        );
        assert_eq!(
            cache.core.get_dir(1).and_then(CStr::as_str),
            Some("sounds\\")
        );

        // MakeRelative strips CWD then matching search directory.
        let mut path = "C:\\Mafia\\sounds\\cars\\horn.wav".to_string();
        assert!(cache.core.make_relative(&mut path, "C:\\Mafia"));
        assert_eq!(path, "cars\\horn.wav");

        let mut unmatched = "D:\\Other\\foo.wav".to_string();
        assert!(!cache.core.make_relative(&mut unmatched, "C:\\Mafia"));
        assert_eq!(unmatched, "D:\\Other\\foo.wav");

        // Open loads from first directory containing the file, caches a duplicate, and hits cache next time.
        let mut loader = MemoryCacheLoader::default();
        loader.insert_ok("sounds\\horn.wav", "sounds\\horn.wav");
        loader.insert_ok("sounds\\siren.wav", "sounds\\siren.wav");
        loader.insert_err(
            "missions\\01\\bad.wav",
            I3DERR_FILECORRUPTED,
            Some("corrupt"),
        );

        cache.core.set_cache_size(1);
        let mut s1 = CachedSound::new(100);
        let mut errors = Vec::new();
        let r1 = cache.core.open(
            &mut s1,
            "horn.wav",
            0x8,
            &mut loader,
            Some(&mut |msg| errors.push(msg.to_string())),
        );
        assert_eq!(r1, I3D_OK);
        assert!(errors.is_empty());
        assert_eq!(cache.core.items.len(), 1);

        // Cache hit on Open duplicates cached sound without loading from disk again.
        let prev_opens = loader.opened_paths.len();
        let mut s2 = CachedSound::new(101);
        let r2 = cache.core.open(&mut s2, "horn.wav", 0, &mut loader, None);
        assert_eq!(r2, I3D_OK);
        // Duplicate calls loader.open_asset("sounds\\horn.wav", ...).
        assert_eq!(loader.opened_paths.len(), prev_opens + 1);

        // Create returns cached item with incremented refcount (2).
        let (r3, created_hit) = cache.core.create("horn.wav", &mut loader, None);
        assert_eq!(r3, I3D_OK);
        let hit_rc = created_hit.expect("cached sound");
        assert_eq!(hit_rc.borrow().ref_count, 2);
        // Release caller reference so it can be evicted when cache_size=1.
        hit_rc.borrow_mut().release();
        assert_eq!(hit_rc.borrow().ref_count, 1);

        // Create of a new file evicts the refcount==1 item.
        let (r4, created_new) = cache.core.create("siren.wav", &mut loader, None);
        assert_eq!(r4, I3D_OK);
        let new_rc = created_new.expect("newly loaded sound");
        assert_eq!(new_rc.borrow().ref_count, 2);
        assert_eq!(cache.core.items.len(), 1);
        assert_eq!(cache.core.released_order.len(), 1);

        // Corrupted file aborts search immediately without "Failed to open file" callback.
        let mut s_bad = CachedSound::new(102);
        let r_bad = cache.core.open(
            &mut s_bad,
            "bad.wav",
            0,
            &mut loader,
            Some(&mut |msg| errors.push(msg.to_string())),
        );
        assert_eq!(r_bad, I3DERR_FILECORRUPTED);
        assert_eq!(errors, vec!["corrupt".to_string()]);

        // Missing file triggers "Failed to load file: missing.wav".
        errors.clear();
        let (r_miss, miss_obj) = cache.core.create(
            "missing.wav",
            &mut loader,
            Some(&mut |msg| errors.push(msg.to_string())),
        );
        assert_eq!(r_miss, I3DERR_NOFILE);
        assert!(miss_obj.is_none());
        assert_eq!(errors, vec!["Failed to load file: missing.wav".to_string()]);

        // DelDir removes directory.
        cache.core.del_dir("sounds");
        assert_eq!(cache.core.num_dirs(), 1);

        // Destroy + scalar deleting destructors.
        assert!(cache.scalar_deleting_destroy(1));
        let core_only = I3dSoundCacheCore::new();
        assert!(!core_only.scalar_deleting_destroy(0));
    }

    #[test]
    fn anim_and_model_cache_lifecycle() {
        let mut anim = I3dAnimCache::new();
        anim.core.add_dir("anims");
        anim.core.add_dir("anims\\extra\\");
        assert_eq!(anim.core.num_dirs(), 2);

        let mut rel = "C:\\Game\\anims\\walk.i3d".to_string();
        assert!(anim.core.make_relative(&mut rel, "C:\\Game"));
        assert_eq!(rel, "walk.i3d");

        let mut loader = MemoryCacheLoader::default();
        loader.insert_ok("anims\\walk.i3d", "walk_clip");

        let mut a1 = CachedAnimSet::new(10);
        assert_eq!(
            anim.core.open(&mut a1, "walk.i3d", 0, &mut loader, None),
            I3D_OK
        );
        assert_eq!(a1.anim_tag, "walk_clip");
        assert_eq!(anim.core.items.len(), 1);

        // Cache hit on anim open returns I3D_OK without extra loader call.
        let calls_before = loader.opened_paths.len();
        let mut a2 = CachedAnimSet::new(11);
        assert_eq!(
            anim.core.open(&mut a2, "walk.i3d", 0, &mut loader, None),
            I3D_OK
        );
        assert_eq!(loader.opened_paths.len(), calls_before);

        anim.core.del_dir("anims");
        assert_eq!(anim.core.num_dirs(), 1);

        anim.destroy();
        assert!(anim.destroyed);
        assert!(anim.core.base.base_destroyed);

        let anim2 = I3dAnimCache::new();
        assert!(anim2.scalar_deleting_destroy(1));
        let anim_core = I3dAnimCacheCore::new();
        assert!(!anim_core.scalar_deleting_destroy(0));

        let mut model = I3dModelCache::new();
        assert_eq!(model.cache_size, DEFAULT_CACHE_SIZE);
        let m1 = Rc::new(RefCell::new(CachedModel::new(1)));
        let m2 = Rc::new(RefCell::new(CachedModel::new(2)));
        model.items.push(CacheItem {
            obj: Rc::clone(&m1),
            name: CStr::from_cstr(Some("car.4ds")),
        });
        model.items.push(CacheItem {
            obj: Rc::clone(&m2),
            name: CStr::from_cstr(Some("man.4ds")),
        });
        model.destroy();
        // Released in reverse insertion order: 2 then 1.
        assert_eq!(model.released_order, vec![2, 1]);
        assert!(model.base.base_destroyed);
        assert!(model.destroyed);

        let model2 = I3dModelCache::new();
        assert!(model2.scalar_deleting_destroy(1));
    }

    // --- Group 4: C_racecam::GameInit & GameDone ---

    #[test]
    fn racecam_game_init_and_game_done() {
        let mut frame = ActorFrameState::new(77);
        frame.pos = Vec3 {
            x: 10.0,
            y: 2.0,
            z: -5.0,
        };
        frame.on = false;

        let mut cam_reg = GameCameraRegistry::default();
        let mut rc = RaceCamActor::new(500);
        rc.race_camera.gate_from = 3;
        rc.race_camera.gate_to = 9;

        // With racing_active = true, registers in G_Camera and sets ACTSTATE_NONE.
        rc.game_init(Some(&mut frame), true, &mut cam_reg);
        assert!(rc.not_saved);
        assert_eq!(rc.act_state, ACTSTATE_NONE);
        assert_eq!(rc.race_camera.frame_id, Some(77));
        assert_eq!(rc.race_camera.gate_from, 0);
        assert_eq!(rc.race_camera.gate_to, 0);
        assert_eq!(frame.owner_actor_id, Some(500));
        assert_eq!(cam_reg.race_cameras.len(), 1);

        // Mutate frame during gameplay, then verify GameDone restores it and removes race camera.
        cam_reg.active_race_cam = Some(500);
        frame.pos = Vec3 {
            x: 99.0,
            y: 99.0,
            z: 99.0,
        };
        frame.on = true;
        rc.game_done(Some(&mut frame), &mut cam_reg);
        assert_eq!(frame.pos.x, 10.0);
        assert!(!frame.on);
        assert_eq!(frame.owner_actor_id, None);
        assert_eq!(cam_reg.active_race_cam, None);
        assert!(cam_reg.race_cameras.is_empty());

        // With racing_active = false, does not add to G_Camera.
        rc.game_init(Some(&mut frame), false, &mut cam_reg);
        assert!(cam_reg.race_cameras.is_empty());
    }

    // --- Group 5: C_controls::Update, GetLastInput, GetControlName ---

    #[test]
    fn controls_update_key_mouse_and_joy() {
        let mut igraph = MockInputGraph::default();
        let mut joy = MockJoy::new();
        joy.state.buttons[0] = 1 << 2; // button 2 down
        joy.changes.buttons[0] = 1 << 2;
        joy.state.x = -0.75;
        joy.state.pov_centered[0] = false;
        joy.state.pov[0] = 1.55; // CONTROL_POV_RIGHT
        joy.changes.pov_centered[0] = false;
        joy.changes.pov[0] = 1.55;

        let mut ctrls = Controls::new();
        assert!(ctrls.add_joy(Box::new(joy)));

        // Control 0 & 1 share the same key (DIK 0x11 = W) to verify key_refs countdown.
        let key_w = SControl {
            device: CONTROL_KEY,
            code: 0x11,
            half: CONTROL_AXIS_FULL,
            joy: 0,
        };
        assert!(ctrls.set_control(Some(key_w), 0, &mut igraph));
        assert!(ctrls.set_control(Some(key_w), 1, &mut igraph));
        // Control 2: mouse left button
        assert!(ctrls.set_control(
            Some(SControl {
                device: CONTROL_MOUSE,
                code: MBUT_LEFT,
                half: CONTROL_AXIS_FULL,
                joy: 0,
            }),
            2,
            &mut igraph
        ));
        // Control 3: mouse X positive half
        assert!(ctrls.set_control(
            Some(SControl {
                device: CONTROL_MOUSE,
                code: CONTROL_MOUSE_X,
                half: CONTROL_AXIS_POSITIVE,
                joy: 0,
            }),
            3,
            &mut igraph
        ));
        // Control 4: joy button 2
        assert!(ctrls.set_control(
            Some(SControl {
                device: CONTROL_JOY,
                code: CONTROL_JOY_BUTTON + 2,
                half: CONTROL_AXIS_FULL,
                joy: 0,
            }),
            4,
            &mut igraph
        ));
        // Control 5: joy axis X negative half
        assert!(ctrls.set_control(
            Some(SControl {
                device: CONTROL_JOY,
                code: JOY_X as u16,
                half: CONTROL_AXIS_NEGATIVE,
                joy: 0,
            }),
            5,
            &mut igraph
        ));
        // Control 6: joy POV 0 right
        assert!(ctrls.set_control(
            Some(SControl {
                device: CONTROL_JOY,
                code: CONTROL_JOY_POV + CONTROL_POV_RIGHT as u16,
                half: CONTROL_AXIS_FULL,
                joy: 0,
            }),
            6,
            &mut igraph
        ));

        // Frame 0: idle mouse state primes mouse_mask (mirrors C_controls::C_controls + Update).
        ctrls.update(false, &mut igraph);
        assert_eq!(ctrls.mouse_mask, u32::MAX);

        // Frame 1: W pressed (slot 0 -> bit 0), mouse left pressed, mouse rx = 40 (clamped to 20 -> 1.0).
        igraph.keys_down = 1;
        igraph.mouse_buttons = u32::from(MBUT_LEFT);
        igraph.rx = 40;
        ctrls.update(true, &mut igraph);
        assert_eq!(igraph.win_msg_calls, 1);
        assert_eq!(ctrls.get_value(0, 0), 1.0);
        assert_eq!(ctrls.get_value(0, CONTROLS_PRESSED), 1.0);
        assert_eq!(ctrls.get_value(1, CONTROLS_PRESSED), 1.0);
        assert_eq!(ctrls.get_value(2, 0), 1.0);
        assert_eq!(ctrls.get_value(2, CONTROLS_PRESSED), 1.0);
        assert_eq!(ctrls.get_value(3, 0), 1.0);
        assert_eq!(ctrls.get_value(4, 0), 1.0);
        assert_eq!(ctrls.get_value(4, CONTROLS_PRESSED), 1.0);
        assert!((ctrls.get_value(5, 0) - 0.75).abs() < 1e-6);
        assert_eq!(ctrls.get_value(6, 0), 1.0);

        // Frame 2: W still held -> value stays 1.0, pressed becomes 0.0!
        ctrls.update(false, &mut igraph);
        assert_eq!(ctrls.get_value(0, 0), 1.0);
        assert_eq!(ctrls.get_value(0, CONTROLS_PRESSED), 0.0);
        assert_eq!(ctrls.get_value(1, CONTROLS_PRESSED), 0.0);
        assert_eq!(ctrls.get_value(2, CONTROLS_PRESSED), 0.0);

        // Zero mouse scale must not divide by zero or produce NaN.
        ctrls.set_mouse_scale(0, 0, 0);
        ctrls.update(false, &mut igraph);
        assert_eq!(ctrls.get_value(3, 0), 0.0);
    }

    #[test]
    fn controls_get_last_input_and_names() {
        let mut igraph = MockInputGraph::default();
        igraph.key_names.insert(0x11, "W".to_string());
        igraph.key_names.insert(
            0x20,
            "VeryLongKeyNameExceedingThirtyOneCharacters".to_string(),
        );

        let mut db = MockTextDb::default();
        db.entries.insert(TEXT_MOUSE_LEFT, "Mouse Left".to_string());
        db.entries.insert(TEXT_MOUSE_X, "Mouse X".to_string());
        db.entries
            .insert(TEXT_JOY_NOT_CONNECTED, "Not Connected".to_string());

        let mut joy = MockJoy::new();
        joy.state.buttons[0] = 1 << 5;
        joy.state.y = 0.85;
        joy.changes.y = 0.0;

        let mut ctrls = Controls::new();
        ctrls.add_joy(Box::new(joy));

        // 1. Shift key takes priority over normal key.
        igraph.shift_keys = SKEY_LSHIFT;
        igraph.single_key = 0x11;
        let inp = ctrls
            .get_last_input(0, false, &mut igraph)
            .expect("shift key");
        assert_eq!(inp.device, CONTROL_KEY);
        assert_eq!(inp.code, DIK_LSHIFT);

        // 2. Skip keys -> mouse button detected.
        igraph.mouse_buttons = u32::from(MBUT_RIGHT);
        let inp = ctrls
            .get_last_input(LASTINPUT_NO_KEYS, false, &mut igraph)
            .expect("mouse right");
        assert_eq!(inp.device, CONTROL_MOUSE);
        assert_eq!(inp.code, MBUT_RIGHT);

        // 3. Skip keys + mouse buttons -> mouse axis detected (> 10).
        igraph.ry = -25;
        let inp = ctrls
            .get_last_input(
                LASTINPUT_NO_KEYS | LASTINPUT_NO_MOUSE_BUTTONS,
                false,
                &mut igraph,
            )
            .expect("mouse y neg");
        assert_eq!(inp.device, CONTROL_MOUSE);
        assert_eq!(inp.code, CONTROL_MOUSE_Y);
        assert_eq!(inp.half, CONTROL_AXIS_NEGATIVE);

        // 4. Skip keys + mouse -> joystick button detected.
        let inp = ctrls
            .get_last_input(
                LASTINPUT_NO_KEYS | LASTINPUT_NO_MOUSE_BUTTONS | LASTINPUT_NO_MOUSE_AXES,
                false,
                &mut igraph,
            )
            .expect("joy btn 5");
        assert_eq!(inp.device, CONTROL_JOY);
        assert_eq!(inp.code, CONTROL_JOY_BUTTON + 5);
        assert_eq!(inp.joy, 0);

        // 5. Skip joy buttons + POVs -> joystick axis Y (> 0.7 from start 0.0).
        let inp = ctrls
            .get_last_input(
                LASTINPUT_NO_KEYS
                    | LASTINPUT_NO_MOUSE_BUTTONS
                    | LASTINPUT_NO_MOUSE_AXES
                    | LASTINPUT_NO_JOY_BUTTONS
                    | LASTINPUT_NO_POVS,
                false,
                &mut igraph,
            )
            .expect("joy axis Y");
        assert_eq!(inp.device, CONTROL_JOY);
        assert_eq!(inp.code, JOY_Y as u16);
        assert_eq!(inp.half, CONTROL_AXIS_POSITIVE);

        // Control names across all device types + truncation + disconnected joystick.
        assert_eq!(ctrls.get_control_name(None, &igraph, &db), None);
        assert_eq!(
            ctrls.get_control_name(
                Some(&SControl {
                    device: CONTROL_KEY,
                    code: 0x11,
                    ..SControl::default()
                }),
                &igraph,
                &db
            ),
            Some("W".to_string())
        );
        let trunc = ctrls
            .get_control_name(
                Some(&SControl {
                    device: CONTROL_KEY,
                    code: 0x20,
                    ..SControl::default()
                }),
                &igraph,
                &db,
            )
            .expect("truncated key name");
        assert_eq!(trunc.len(), MAX_CONTROL_NAME_LEN);
        assert_eq!(
            ctrls.get_control_name(
                Some(&SControl {
                    device: CONTROL_MOUSE,
                    code: MBUT_LEFT,
                    ..SControl::default()
                }),
                &igraph,
                &db
            ),
            Some("Mouse Left".to_string())
        );
        assert_eq!(
            ctrls.get_control_name(
                Some(&SControl {
                    device: CONTROL_JOY,
                    code: JOY_Y as u16,
                    joy: 0,
                    ..SControl::default()
                }),
                &igraph,
                &db
            ),
            Some("JoyAxis1".to_string())
        );
        assert_eq!(
            ctrls.get_control_name(
                Some(&SControl {
                    device: CONTROL_JOY,
                    code: CONTROL_JOY_BUTTON + 3,
                    joy: 0,
                    ..SControl::default()
                }),
                &igraph,
                &db
            ),
            Some("JoyBtn3".to_string())
        );
        assert_eq!(
            ctrls.get_control_name(
                Some(&SControl {
                    device: CONTROL_JOY,
                    code: CONTROL_JOY_POV + 2 * 16 + CONTROL_POV_LEFT as u16,
                    joy: 0,
                    ..SControl::default()
                }),
                &igraph,
                &db
            ),
            Some("JoyPov2".to_string())
        );
        assert_eq!(
            ctrls.get_control_name(
                Some(&SControl {
                    device: CONTROL_JOY,
                    code: JOY_X as u16,
                    joy: 3,
                    ..SControl::default()
                }),
                &igraph,
                &db
            ),
            Some("Not Connected".to_string())
        );
    }

    #[test]
    fn edge_cases_pov_raw_nan_and_null_create_new() {
        // POV directions including diagonals and NaN guard.
        assert_eq!(get_pov_direction(f32::NAN), 0);
        assert_eq!(get_pov_direction(0.05), CONTROL_POV_UP);
        assert_eq!(get_pov_direction(0.5), CONTROL_POV_UP | CONTROL_POV_RIGHT);
        assert_eq!(get_pov_direction(1.55), CONTROL_POV_RIGHT);
        assert_eq!(get_pov_direction(2.0), CONTROL_POV_RIGHT | CONTROL_POV_DOWN);
        assert_eq!(get_pov_direction(3.15), CONTROL_POV_DOWN);
        assert_eq!(get_pov_direction(4.0), CONTROL_POV_DOWN | CONTROL_POV_LEFT);
        assert_eq!(get_pov_direction(4.70), CONTROL_POV_LEFT);
        assert_eq!(get_pov_direction(5.0), CONTROL_POV_LEFT | CONTROL_POV_UP);

        // Relative + raw joystick axes in GetLastInput, plus POV detection.
        let mut igraph = MockInputGraph::default();
        let mut joy = MockJoy::new();
        joy.state.pov_centered[1] = false;
        joy.state.pov[1] = 4.8; // LEFT
        joy.axis_modes[JOY_Z] = JOY_AXIS_RELATIVE | JOY_AXIS_POSITIVE;
        joy.state.z = 0.35; // > 0.3 threshold
        joy.axis_modes[JOY_RZ] = JOY_AXIS_RAW;
        joy.state.rz = -0.01;
        joy.changes.rz = 0.0;

        let mut ctrls = Controls::new();
        ctrls.add_joy(Box::new(joy));

        let skip_km_btn = LASTINPUT_NO_KEYS
            | LASTINPUT_NO_MOUSE_BUTTONS
            | LASTINPUT_NO_MOUSE_AXES
            | LASTINPUT_NO_JOY_BUTTONS;
        let pov_inp = ctrls
            .get_last_input(skip_km_btn, false, &mut igraph)
            .expect("pov 1 left");
        assert_eq!(pov_inp.code, CONTROL_JOY_POV + 16 + CONTROL_POV_LEFT as u16);

        let rel_inp = ctrls
            .get_last_input(skip_km_btn | LASTINPUT_NO_POVS, false, &mut igraph)
            .expect("relative z axis");
        assert_eq!(rel_inp.code, JOY_Z as u16);
        assert_eq!(rel_inp.half, CONTROL_AXIS_POSITIVE);

        // If CreateNew returns None, C_I3D_cache<I3D_sound>::Create returns (I3D_OK, None).
        let mut snd = I3dSoundCacheCore::new();
        snd.allow_create_new = false;
        let mut loader = MemoryCacheLoader::default();
        let (res, out) = snd.create("any.wav", &mut loader, None);
        assert_eq!(res, I3D_OK);
        assert!(out.is_none());

        // C_racecam with None frame still runs cleanly.
        let mut cam_reg = GameCameraRegistry::default();
        let mut rc = RaceCamActor::new(901);
        rc.game_init(None, true, &mut cam_reg);
        assert_eq!(rc.act_state, ACTSTATE_NONE);
        assert_eq!(cam_reg.race_cameras.len(), 1);
        rc.game_done(None, &mut cam_reg);
        assert!(cam_reg.race_cameras.is_empty());

        // Direct base destructors.
        let mut b1 = I3dModelCacheBase::default();
        let mut b2 = I3dSoundCacheBase::default();
        let mut b3 = I3dAnimCacheBase::default();
        b1.destroy_base();
        b2.destroy_base();
        b3.destroy_base();
        assert!(b1.base_destroyed && b2.base_destroyed && b3.base_destroyed);
    }

    #[test]
    fn regression_cfstr_multibyte_and_normalize_cache_dir_percent() {
        let f = CFstr::format("a%éb", &[]);
        assert_eq!(f.as_cstr().to_string_lossy(), "a%éb");

        let f2 = CFstr::format("%04é", &[]);
        assert_eq!(f2.as_cstr().to_string_lossy(), "0%é");

        let mut cache = I3dSoundCacheCore::new();
        cache.add_dir("C:\\100%sound%d%é");
        assert_eq!(
            cache.get_dir(0).map(|d| d.to_string_lossy()),
            Some("C:\\100%sound%d%é\\".to_string())
        );
    }

    #[test]
    fn regression_chunk_alloc_default_and_sound_source_default() {
        let mut alloc = ChunkIntAllocator::default();
        let h = alloc.allocate(4).expect("handle");
        assert_eq!(h, 1);
        assert!(alloc.deallocate(h, 4));
        assert_eq!(alloc.live_blocks(), 0);

        let src = SoundSource::default();
        assert_eq!(src.ref_count, 1);
        assert_eq!(src.open_flags, 0);
        assert!(src.filename.is_empty());
    }

    #[test]
    fn regression_cache_open_same_refcell_no_double_borrow_and_eviction_cap() {
        let mut loader = MemoryCacheLoader::default();
        loader.insert_ok("snd\\a.wav", "snd\\a.wav");
        loader.insert_ok("snd\\b.wav", "snd\\b.wav");
        loader.insert_ok("snd\\c.wav", "snd\\c.wav");

        let mut sc = I3dSoundCacheCore::new();
        sc.add_dir("snd");
        let (res, item_rc) = sc.create("a.wav", &mut loader, None);
        assert_eq!(res, I3D_OK);
        let item_rc = item_rc.expect("cached sound");
        // Re-opening the mutably borrowed Rc<RefCell<CachedSound>> already in sc.items must not panic.
        {
            let mut guard = item_rc.borrow_mut();
            let r2 = sc.open(&mut guard, "b.wav", 0, &mut loader, None);
            assert_eq!(r2, I3D_OK);
        }

        // Same check for I3dAnimCacheCore::open.
        let mut ac = I3dAnimCacheCore::new();
        ac.add_dir("snd");
        let mut a1 = CachedAnimSet::new(1);
        assert_eq!(ac.open(&mut a1, "a.wav", 0, &mut loader, None), I3D_OK);
        let cached_anim = Rc::clone(&ac.items[0].obj);
        {
            let mut guard = cached_anim.borrow_mut();
            let r2 = ac.open(&mut guard, "b.wav", 0, &mut loader, None);
            assert_eq!(r2, I3D_OK);
        }

        // Eviction drains down to cap and cache_size == 0 skips caching.
        let mut cap_cache = I3dSoundCacheCore::new();
        cap_cache.add_dir("snd");
        cap_cache.set_cache_size(3);
        let mut s = CachedSound::new(50);
        assert_eq!(
            cap_cache.open(&mut s, "a.wav", 0, &mut loader, None),
            I3D_OK
        );
        assert_eq!(
            cap_cache.open(&mut s, "b.wav", 0, &mut loader, None),
            I3D_OK
        );
        assert_eq!(cap_cache.items.len(), 2);
        cap_cache.set_cache_size(1);
        assert_eq!(
            cap_cache.open(&mut s, "c.wav", 0, &mut loader, None),
            I3D_OK
        );
        assert_eq!(cap_cache.items.len(), 1);
        assert_eq!(cap_cache.released_order.len(), 2);

        cap_cache.set_cache_size(0);
        let (r0, obj0) = cap_cache.create("a.wav", &mut loader, None);
        assert_eq!(r0, I3D_OK);
        assert_eq!(obj0.expect("created").borrow().ref_count, 1);
        assert!(cap_cache.items.is_empty());
    }

    #[test]
    fn regression_controls_atomic_set_control_and_negative_mouse_scale() {
        assert_eq!(clamp_and_scale_mouse_axis(0.0, -20.0), 0.0);
        assert_eq!(clamp_and_scale_mouse_axis(10.0, -20.0), -0.5);
        assert_eq!(clamp_and_scale_mouse_axis(40.0, -20.0), -1.0);
        assert_eq!(clamp_and_scale_mouse_axis(-40.0, -20.0), 1.0);

        let mut igraph = MockInputGraph::default();
        let mut ctrls = Controls::new();
        let mouse_left = SControl {
            device: CONTROL_MOUSE,
            code: MBUT_LEFT,
            half: CONTROL_AXIS_FULL,
            joy: 0,
        };
        assert!(ctrls.set_control(Some(mouse_left), 0, &mut igraph));
        assert_eq!(ctrls.mouse_refs[0], 1);

        // Failing joy binding on slot 0 must NOT clobber mouse_refs[0] or controls[0].
        let bad_joy = SControl {
            device: CONTROL_JOY,
            code: JOY_X as u16,
            half: CONTROL_AXIS_FULL,
            joy: 5,
        };
        assert!(!ctrls.set_control(Some(bad_joy), 0, &mut igraph));
        assert_eq!(ctrls.controls[0], mouse_left);
        assert_eq!(ctrls.mouse_refs[0], 1);
        assert_eq!(ctrls.controls.len(), 1);

        // Failing joy binding on out-of-range index must NOT resize self.controls.
        assert!(!ctrls.set_control(Some(bad_joy), 10, &mut igraph));
        assert_eq!(ctrls.controls.len(), 1);

        // Fill all 64 key slots (with slot 1 sharing key 1 so refcount=2).
        for i in 0..MAX_CONTROL_KEYS {
            let k = SControl {
                device: CONTROL_KEY,
                code: (i as u16) + 1,
                half: CONTROL_AXIS_FULL,
                joy: 0,
            };
            assert!(ctrls.set_control(Some(k), (i + 1) as isize, &mut igraph));
        }
        // Slot 0 still has mouse_left; trying to bind a 65th distinct key must fail atomically.
        let overflow_key = SControl {
            device: CONTROL_KEY,
            code: 200,
            half: CONTROL_AXIS_FULL,
            joy: 0,
        };
        assert!(!ctrls.set_control(Some(overflow_key), 0, &mut igraph));
        assert_eq!(ctrls.controls[0], mouse_left);
        assert_eq!(ctrls.mouse_refs[0], 1);

        // Replacing slot 1 (key 1, refcount 1) with key 200 MUST succeed by reusing slot 1's key slot.
        assert!(ctrls.set_control(Some(overflow_key), 1, &mut igraph));
        assert_eq!(ctrls.controls[1], overflow_key);
    }
}
