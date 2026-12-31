#![forbid(unsafe_code)]
//! Day 6 VC6 Parity Port — `LS3DF.dll` `IGraph.cpp` Part B (21 functions) + `IShow.cpp` (7 functions) + `IShowAC3.cpp` (1 function).
//!
//! Faithful pure-std behavioral ports of all 29 VC6-matched `LS3DF.dll` functions:
//! - `ls3df/IGraph/IGraph.cpp` (21 functions, indices `22..43`):
//!   - `IGraph::SaveShot` (`0x10070890`, RVA `0x70890`, line 2449)
//!   - `IGraph::IsKeyboardInit` (`0x100717b0`, RVA `0x717b0`, line 2790)
//!   - `IGraph::KeyboardClose` (`0x100717c0`, RVA `0x717c0`, line 2797)
//!   - `IGraph::UpdateKeyboardData` (`0x100717f0`, RVA `0x717f0`, line 2811)
//!   - `IGraph::GetKeyName` (`0x10071c40`, RVA `0x71c40`, line 2991)
//!   - `IGraph::IsMouseInit` (`0x10071dc0`, RVA `0x71dc0`, line 3046)
//!   - `IGraph::MouseClose` (`0x10071dd0`, RVA `0x71dd0`, line 3053)
//!   - `IGraph::UpdateMouseData` (`0x10071e20`, RVA `0x71e20`, line 3069)
//!   - `IGraph::Mouse_rx` (`0x10071f90`, RVA `0x71f90`, line 3112)
//!   - `IGraph::Mouse_ry` (`0x10071fa0`, RVA `0x71fa0`, line 3119)
//!   - `IGraph::Mouse_rz` (`0x10071fb0`, RVA `0x71fb0`, line 3126)
//!   - `IGraph::SetMousePos` (`0x10071fc0`, RVA `0x71fc0`, line 3134)
//!   - `IGraph::Mouse_x` (`0x100720a0`, RVA `0x720a0`, line 3160)
//!   - `IGraph::Mouse_y` (`0x100720b0`, RVA `0x720b0`, line 3167)
//!   - `IGraph::GetMouseButtons` (`0x100720c0`, RVA `0x720c0`, line 3175)
//!   - `IGraph::GetCachedTextures` (`0x100726d0`, RVA `0x726d0`, line 3364)
//!   - `IGraph::GetCachedTextureCnt` (`0x100726e0`, RVA `0x726e0`, line 3371)
//!   - `IGraph::GetUncachedTextures` (`0x100726f0`, RVA `0x726f0`, line 3378)
//!   - `IGraph::GetUncachedTextureCnt` (`0x10072700`, RVA `0x72700`, line 3385)
//!   - `IGraph::SetGammaRamp` (`0x10072710`, RVA `0x72710`, line 3392)
//!   - `IGraph::GetGammaRamp` (`0x10072750`, RVA `0x72750`, line 3403)
//! - `ls3df/IGraph/IShow.cpp` (7 functions):
//!   - `IShow::Open` (`0x10073ba0`, RVA `0x73ba0`, line 488)
//!   - `OggThreadProc` (`0x10073fe0`, RVA `0x73fe0`, line 596)
//!   - `IShow::GetEvent` (`0x10074700`, RVA `0x74700`, line 886)
//!   - `IShow::SetCurrentPos` (`0x10074800`, RVA `0x74800`, line 921)
//!   - `IShow::GetCurrentPos` (`0x10074960`, RVA `0x74960`, line 953)
//!   - `CTextureRenderer::CheckMediaType` (`0x10075480`, RVA `0x75480`, line 1332)
//!   - `CTextureRenderer::SetMediaType` (`0x10075530`, RVA `0x75530`, line 1357)
//! - `ls3df/IGraph/IShowAC3.cpp` (1 function):
//!   - `AC3CallbackFn` (`0x100758e0`, RVA `0x758e0`, line 15)

// ============================================================================
// Engine, Direct3D8, DirectInput8, DirectShow, Bink, Ogg & AC3 Constants
// ============================================================================

/// Engine result codes (`LS3D_RESULT` in `ls3df/ls3df.h:20-43`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Ls3dResult {
    Ok = 0,
    ErrNoFile = 0x8000_0001,
    ErrOutOfMem = 0x8000_0002,
    ErrBadTextureFormat = 0x8000_0003,
    ErrBadTexture = 0x8000_0004,
    ErrGeneric = 0x8000_0005,
    ErrObjectNotFound = 0x8000_0006,
    ErrInvalidParams = 0x8000_0007,
    ErrNotLoaded = 0x8000_0008,
    ErrNotInitialized = 0x8000_0009,
    ErrFileCorrupted = 0x8000_000a,
    ErrUnsupported = 0x8000_000e,
}

/// Win32 / COM `HRESULT` constants.
pub const S_OK: i32 = 0;
pub const E_FAIL: i32 = -2_147_467_259; // 0x80004005
pub const E_INVALIDARG: i32 = -2_147_024_809; // 0x80070057
pub const DIERR_INPUTLOST: i32 = -2_147_024_866; // 0x8007001E
pub const WAIT_OBJECT_0: u32 = 0;

/// Marginal zero threshold (`MRG_ZERO`, `ls3df/ls3df.h:49`).
pub const MRG_ZERO: f32 = 1e-8;

/// `IGRAPH_INIT_DESC::flags` constants (`ls3df/IGraph/IGraph.h:162-179`).
pub const IGRAPH_FULLSCREEN: u32 = 0x0000_0002;
pub const IGRAPH_MENU: u32 = 0x0000_0008;
pub const IGRAPH_CHILD_WINDOW: u32 = 0x0000_0080;
pub const IGRAPH_NO_DEBUG_KEYS: u32 = 0x0001_0000;

/// `m_HardwareCaps` flags (`HWCAPS_*`, `ls3df/ls3df.h:350-358`).
pub const HWCAPS_GAMMA: u32 = 0x20;
pub const HWCAPS_GAMMA8: u32 = 0x40;

/// `IGraph::SaveShot` flags (`ls3df/IGraph/IGraph.h:270-272`).
pub const SAVESHOT_MEMORY: u32 = 0x0000_0001;
pub const SAVESHOT_24BIT: u32 = 0x0002_0000;
pub const SAVESHOT_DEPTH: u32 = 0x0010_0000;

/// Direct3D8 lock flags (`d3d8types.h`).
pub const D3DLOCK_READONLY: u32 = 0x0000_0010;
pub const D3DLOCK_NOSYSLOCK: u32 = 0x0000_0800;

/// Direct3D8 gamma ramp flags (`d3d8types.h`).
pub const D3DSGR_NO_CALIBRATION: u32 = 0;
pub const D3DSGR_CALIBRATE: u32 = 1;

/// TGA / RLA format constants (`ls3df/IGraph/IGraph.h:261`, `IGraph.cpp:2360`).
pub const TGA_TYPE_TRUECOLOR: u8 = 2;
pub const TGA_HEADER_SIZE: usize = 18;
pub const RLA_HEADER_SIZE: usize = 740;
pub const RLA_REVISION: i16 = -2;

/// DirectInput keyboard constants (`IGraph.cpp:36`, `dinput.h`).
pub const IGRAPH_NUM_KEYS: usize = 256;
pub const DIK_LCONTROL: usize = 0x1d;
pub const DIK_LSHIFT: usize = 0x2a;
pub const DIK_LMENU: usize = 0x38;
pub const DIK_F11: usize = 0x57;
pub const DIK_F12: usize = 0x58;
pub const DIPROP_KEYNAME: u32 = 20;
pub const DIPH_BYOFFSET: u32 = 1;
pub const DIPROPHEADER_SIZE: u32 = 16;
pub const DIPROPSTRING_SIZE: u32 = 536;
pub const MAX_PATH_WCHAR: usize = 260;

/// Mouse modes (`ls3df/IGraph/IGraph.h:156-159`).
pub const MOUSEMODE_NONE: i32 = -1;
pub const MOUSEMODE_CURSOR: i32 = 0;
pub const MOUSEMODE_EXCLUSIVE: i32 = 1;

/// Mouse button bitmask (`ls3df/IGraph/IGraph.h:144-146`).
pub const MBUT_LEFT: u32 = 1;
pub const MBUT_RIGHT: u32 = 2;
pub const MBUT_MIDDLE: u32 = 4;

/// Win32 `GetSystemMetrics` indices used by `IGraph::UpdateMouseData` / `SetMousePos`.
pub const SM_CYCAPTION: i32 = 4;
pub const SM_CXFIXEDFRAME: i32 = 7;
pub const SM_CYFIXEDFRAME: i32 = 8;
pub const SM_CYMENU: i32 = 15;

/// `IShow` flags (`ls3df/IGraph/IGraph.h:358-365`).
pub const ISHOW_TRUECOLOR: u32 = 0x0000_0400;
pub const ISHOW_FILLED: u32 = 0x0800_0000;
pub const ISHOW_PAUSED: u32 = 0x1000_0000;
pub const ISHOW_PLAYING: u32 = 0x2000_0000;
pub const ISHOW_EOF: u32 = 0x4000_0000;
pub const ISHOW_OGG: u32 = 0x8000_0000;

/// `IShow::GetEvent` return codes (`ls3df/IGraph/IGraph.h:368-371`).
pub const ISHOW_EVENT_NONE: u32 = 0xffff_ffff; // -1 as uint
pub const ISHOW_EVENT_PLAYING: u32 = 0;
pub const ISHOW_EVENT_STOPPED: u32 = 1;
pub const ISHOW_EVENT_PAUSED: u32 = 2;

/// DirectShow event codes (`evcode.h`).
pub const EC_COMPLETE: i32 = 0x01;
pub const EC_USERABORT: i32 = 0x02;
pub const EC_PAUSED: i32 = 0x0e;

/// DirectShow `IMediaSeeking::SetPositions` flags (`strmif.h`).
pub const AM_SEEKING_NO_POSITIONING: u32 = 0x00;
pub const AM_SEEKING_ABSOLUTE_POSITIONING: u32 = 0x01;

/// Ogg Vorbis streaming constants (`ls3df/IGraph/IShow.cpp:74-86`, patch 1.2).
pub const OGG_NOTIFY_COUNT: usize = 11;
pub const OGG_NOTIFY_SIZE: usize = 0xc000;
pub const OGG_BUFFER_SIZE: usize = OGG_NOTIFY_COUNT * OGG_NOTIFY_SIZE;
pub const OGG_BITDEPTH: u16 = 16;
pub const OGG_READ_SIZE: usize = 0x1000;
pub const DTA_INVALID_HANDLE: i32 = -1;

/// DirectSound / PCM constants used by `IShow::Open`, `OggThreadProc`, `SetCurrentPos`, `SetVolume`.
pub const WAVE_FORMAT_PCM: u16 = 1;
pub const DSBCAPS_CTRLVOLUME: u32 = 0x0000_0080;
pub const DSBCAPS_CTRLPOSITIONNOTIFY: u32 = 0x0000_0100;
pub const DSBCAPS_GETCURRENTPOSITION2: u32 = 0x0001_0000;
pub const DSBLOCK_ENTIREBUFFER: u32 = 0x0000_0002;
pub const DSBPLAY_LOOPING: u32 = 0x0000_0001;
pub const DSBVOLUME_MIN: i32 = -10_000;

/// `ITexture::Create` empty texture flag (`ls3df/IGraph/IGraph.h:543`).
pub const ITC_EMPTY: u32 = 0x8000;

/// AC3 stream callback event (`ISND_STREAM_END`, `ls3df/ISound/ISound.h:321`).
pub const ISND_STREAM_END: i32 = 1;

/// Defensive spin-loop caps so mocked hosts never hang.
const MAX_KB_ACQUIRE_RETRIES: usize = 4096;
const MAX_FILL_WAIT_SPINS: usize = 4096;
const MAX_DSHOW_EVENTS_PER_POLL: usize = 1024;

// ============================================================================
// Direct3D8 Pixel Formats & DirectShow GUIDs
// ============================================================================

/// Direct3D8 pixel format (`D3DFORMAT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum D3DFormat {
    #[default]
    Unknown = 0,
    R8G8B8 = 20,
    A8R8G8B8 = 21,
    X8R8G8B8 = 22,
    R5G6B5 = 23,
    X1R5G5B5 = 24,
    A1R5G5B5 = 25,
    A4R4G4B4 = 26,
    D24S8 = 75,
    D16 = 80,
}

/// 128-bit COM/DirectShow `GUID`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

/// `FORMAT_VideoInfo` (`{05589f80-c356-11ce-bf01-00aa0055595a}`).
pub const FORMAT_VIDEO_INFO: Guid = Guid {
    data1: 0x0558_9f80,
    data2: 0xc356,
    data3: 0x11ce,
    data4: [0xbf, 0x01, 0x00, 0xaa, 0x00, 0x55, 0x59, 0x5a],
};

/// `MEDIATYPE_Video` (`{73646976-0000-0010-8000-00aa00389b71}`).
pub const MEDIATYPE_VIDEO: Guid = Guid {
    data1: 0x7364_6976,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71],
};

/// `MEDIASUBTYPE_RGB32` (`{e436eb7e-524f-11ce-9f53-0020af0ba770}`).
pub const MEDIASUBTYPE_RGB32: Guid = Guid {
    data1: 0xe436_eb7e,
    data2: 0x524f,
    data3: 0x11ce,
    data4: [0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70],
};

/// `MEDIASUBTYPE_RGB565` (`{e436eb7b-524f-11ce-9f53-0020af0ba770}`).
pub const MEDIASUBTYPE_RGB565: Guid = Guid {
    data1: 0xe436_eb7b,
    data2: 0x524f,
    data3: 0x11ce,
    data4: [0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70],
};

/// `MEDIASUBTYPE_RGB555` (`{e436eb7c-524f-11ce-9f53-0020af0ba770}`).
pub const MEDIASUBTYPE_RGB555: Guid = Guid {
    data1: 0xe436_eb7c,
    data2: 0x524f,
    data3: 0x11ce,
    data4: [0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70],
};

// ============================================================================
// Geometry, Input, Surface, Gamma & Image Serialization Types
// ============================================================================

/// Win32 `RECT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Win32 `POINT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Opaque handle representing a cached or uncached `ITexture *`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextureHandle(pub u32);

/// Opaque handle representing a Direct3D8 surface (`IDirect3DSurface8 *`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurfaceHandle(pub u32);

/// Opaque Win32 `HWND` identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowHandle(pub u32);

/// `LS3DGAMMARAMP` / `D3DGAMMARAMP` (`ls3df/IGraph/IGraph.h:228-232`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ls3dGammaRamp {
    pub red: [u16; 256],
    pub green: [u16; 256],
    pub blue: [u16; 256],
}

impl Default for Ls3dGammaRamp {
    fn default() -> Self {
        Self {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
        }
    }
}

/// `DIMOUSESTATE` (`dinput.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiMouseState {
    pub l_x: i32,
    pub l_y: i32,
    pub l_z: i32,
    pub rgb_buttons: [u8; 4],
}

/// `DIDEVCAPS` subset read by `IGraph::UpdateMouseData` (`IGraph.cpp:3084`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiDevCaps {
    pub dw_axes: u32,
    pub dw_buttons: u32,
}

/// `DIPROPHEADER` (`dinput.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiPropHeader {
    pub dw_size: u32,
    pub dw_header_size: u32,
    pub dw_obj: u32,
    pub dw_how: u32,
}

/// `DIPROPSTRING` (`dinput.h`, `m_KeyNameDesc` in `IGraph.cpp:200`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiPropString {
    pub diph: DiPropHeader,
    pub wsz: [u16; MAX_PATH_WCHAR],
}

impl Default for DiPropString {
    fn default() -> Self {
        Self {
            diph: DiPropHeader::default(),
            wsz: [0; MAX_PATH_WCHAR],
        }
    }
}

/// `IGRAPH_INIT_DESC` fields read by `IGraph` Part B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IGraphInitDesc {
    pub width: i32,
    pub height: i32,
    pub bpp: u8,
    pub flags: u32,
}

/// `D3DSURFACE_DESC` subset read by `IGraph::SaveShot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurfaceDesc {
    pub width: u32,
    pub height: u32,
    pub format: D3DFormat,
    pub size: u32,
}

/// Locked surface data returned by `IGraphHost::lock_surface`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LockedSurface {
    pub pitch: usize,
    pub bytes: Vec<u8>,
}

/// Parameters for `IGraphHost::copy_rects`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyRectsParams {
    pub src: SurfaceHandle,
    pub src_rect: Option<Rect>,
    pub dst: SurfaceHandle,
    pub dst_point: Option<Point>,
}

/// Output target for `IGraph::SaveShot`.
#[derive(Debug, Default)]
pub struct SaveShotTarget {
    /// Destination color buffer when `SAVESHOT_MEMORY` is set.
    pub color_memory: Vec<u8>,
    /// Optional destination depth buffer when `SAVESHOT_MEMORY | SAVESHOT_DEPTH` is set.
    pub depth_memory: Option<Vec<u8>>,
}

/// Big-endian 16-bit swap (`ShortL2BEndian`, `ls3df/IGraph/IGraph.cpp:2347`).
pub fn short_l2b_endian(x: i16) -> i16 {
    let u = x as u16;
    (((u & 0xff) << 8) | ((u >> 8) & 0xff)) as i16
}

/// Big-endian 32-bit swap (`IntL2BEndian`, `ls3df/IGraph/IGraph.cpp:2352`).
pub fn int_l2b_endian(x: i32) -> i32 {
    let u = x as u32;
    ((u >> 24) | ((u >> 8) & 0xff00) | ((u & 0xff00) << 8) | (u << 24)) as i32
}

/// Wavefront RLA 8-bit channel encoder (`RLE8Encode`, `ls3df/IGraph/IGraph.cpp:2404`).
///
/// Encodes `(pixel & mask) >> shift` for each pixel in `src` as RLA run-length records:
/// - A run of `n` (3..=127) equal bytes emits `(n - 1) as u8` followed by the byte.
/// - A literal run of `n` (1..=127) bytes emits `(-n) as u8` followed by the `n` bytes.
pub fn rle8_encode(src: &[u32], mask: u32, shift: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len().saturating_mul(2));
    let mut idx = 0usize;
    let total = src.len();
    let sample = |v: u32| -> u8 { ((v & mask) >> shift) as u8 };

    while idx < total {
        let left = total - idx;
        if left > 2
            && sample(src[idx]) == sample(src[idx + 1])
            && sample(src[idx + 1]) == sample(src[idx + 2])
        {
            let mut n = 2usize;
            while n < left {
                if sample(src[idx + n]) != sample(src[idx + n - 1]) {
                    break;
                }
                if n >= 127 {
                    break;
                }
                n += 1;
            }
            out.push((n - 1) as u8);
            out.push(sample(src[idx]));
            idx += n;
        } else {
            let mut n = 1usize;
            while n < left {
                if left - n > 2
                    && sample(src[idx + n]) == sample(src[idx + n + 1])
                    && sample(src[idx + n + 1]) == sample(src[idx + n + 2])
                {
                    break;
                }
                if n >= 127 {
                    break;
                }
                n += 1;
            }
            out.push((n as u8).wrapping_neg());
            for &px in &src[idx..idx + n] {
                out.push(sample(px));
            }
            idx += n;
        }
    }
    out
}

fn copy_cstr_bytes(dst: &mut [u8], s: &str, max_bytes: usize) {
    let limit = dst.len().min(max_bytes);
    let src = s.as_bytes();
    let n = src.len().min(limit);
    dst[..n].copy_from_slice(&src[..n]);
}

/// Builds the 18-byte `S_tga_header` matching `IGraph::SaveShot` (`IGraph.cpp:2610-2629`).
pub fn build_tga_header(width: i16, height: i16, format: D3DFormat) -> [u8; TGA_HEADER_SIZE] {
    let bpp: u8 = match format {
        D3DFormat::R5G6B5 | D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => 16,
        D3DFormat::R8G8B8 => 24,
        D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => 32,
        _ => 0,
    };
    let mut header = [0u8; TGA_HEADER_SIZE];
    header[2] = TGA_TYPE_TRUECOLOR;
    header[12..14].copy_from_slice(&width.to_le_bytes());
    header[14..16].copy_from_slice(&height.to_le_bytes());
    header[16] = bpp;
    header
}

/// Builds the 740-byte `S_rla_header` matching `IGraph::SaveShot` (`IGraph.cpp:2513-2539`).
pub fn build_rla_header(
    sx: i32,
    sy: i32,
    file_name: &str,
    date_str: &str,
    time_str: &str,
) -> [u8; RLA_HEADER_SIZE] {
    let mut h = [0u8; RLA_HEADER_SIZE];
    let right_be = short_l2b_endian((sx - 1) as i16).to_le_bytes();
    let top_be = short_l2b_endian((sy - 1) as i16).to_le_bytes();

    // window (0..8) & active_window (8..16)
    h[2..4].copy_from_slice(&right_be);
    h[6..8].copy_from_slice(&top_be);
    h[10..12].copy_from_slice(&right_be);
    h[14..16].copy_from_slice(&top_be);

    // frame=1 (16..18), storage_type=0 (18..20), num_chan=3 (20..22), revision=-2 (26..28)
    h[16..18].copy_from_slice(&short_l2b_endian(1).to_le_bytes());
    h[20..22].copy_from_slice(&short_l2b_endian(3).to_le_bytes());
    h[26..28].copy_from_slice(&short_l2b_endian(RLA_REVISION).to_le_bytes());

    // Chromaticity / gamma strings
    copy_cstr_bytes(&mut h[28..44], "2.2", 16);
    copy_cstr_bytes(&mut h[44..68], "0.670 0.330", 24);
    copy_cstr_bytes(&mut h[68..92], "0.210 0.710", 24);
    copy_cstr_bytes(&mut h[92..116], "0.140 0.080", 24);
    copy_cstr_bytes(&mut h[116..140], "0.310 0.316", 24);

    // name[128] (144..272), desc[128] (272..400), program[64] (400..464)
    copy_cstr_bytes(&mut h[144..272], file_name, 127);
    copy_cstr_bytes(&mut h[272..400], "24bit RGB + 16bit Z-channel", 128);
    copy_cstr_bytes(&mut h[400..464], "LS3D engine ( Z )", 64);

    // machine[32] (464..496), user[32] (496..528)
    copy_cstr_bytes(&mut h[464..496], "unknown", 32);
    copy_cstr_bytes(&mut h[496..528], "unknown", 32);

    // date[20] (528..548), aspect[24] (548..572), chan[32] (580..612)
    let combined_date = format!("{date_str}  {time_str}");
    copy_cstr_bytes(&mut h[528..548], &combined_date, 19);
    let aspect = if sy != 0 {
        format!("{:.3}", (sx as f32) / (sy as f32))
    } else {
        "0.000".to_string()
    };
    copy_cstr_bytes(&mut h[548..572], &aspect, 23);
    copy_cstr_bytes(&mut h[580..612], "rgb", 32);

    // chan_bits = 8 (658..660)
    h[658..660].copy_from_slice(&short_l2b_endian(8).to_le_bytes());
    h
}

/// Replaces the extension after the last `.` with `rla` (`IGraph::SaveShot`, `IGraph.cpp:2492-2501`).
fn replace_ext_with_rla(name: &str) -> String {
    if let Some(dot) = name.rfind('.') {
        let mut out = String::with_capacity(dot + 4);
        out.push_str(&name[..=dot]);
        out.push_str("rla");
        out
    } else {
        String::new()
    }
}

// ============================================================================
// IGraph Host Abstraction & Part B Runtime (21 functions)
// ============================================================================

/// Portable host abstraction for `IGraph` Part B (`LS3DF.dll` `IGraph.cpp:2449-3416`).
pub trait IGraphHost {
    // --- Direct3D8 surface & gamma operations ---
    fn get_render_target(&mut self) -> Option<SurfaceHandle>;
    fn get_surface_desc(&self, surface: SurfaceHandle) -> Option<SurfaceDesc>;
    fn create_image_surface(
        &mut self,
        width: u32,
        height: u32,
        format: D3DFormat,
    ) -> Option<SurfaceHandle>;
    fn copy_rects(&mut self, params: CopyRectsParams) -> bool;
    fn lock_surface(
        &mut self,
        surface: SurfaceHandle,
        rect: Option<Rect>,
        flags: u32,
    ) -> Option<LockedSurface>;
    fn unlock_surface(&mut self, surface: SurfaceHandle);
    fn release_surface(&mut self, surface: SurfaceHandle);
    fn get_depth_stencil_surface(&mut self) -> Option<SurfaceHandle>;
    fn set_gamma_ramp(&mut self, flags: u32, ramp: &Ls3dGammaRamp);
    fn get_gamma_ramp(&mut self, ramp: &mut Ls3dGammaRamp);

    // --- File I/O, date/time & logging ---
    fn write_file(&mut self, path: &str, data: &[u8]) -> bool;
    fn current_date_time(&self) -> (String, String);
    fn log_message(&mut self, msg: &str);

    // --- DirectInput8 keyboard ---
    fn kb_get_device_state(&mut self, out: &mut [u8; IGRAPH_NUM_KEYS]) -> i32;
    fn kb_acquire(&mut self) -> i32;
    fn kb_unacquire(&mut self);
    fn kb_release(&mut self);
    fn kb_get_property_key_name(&mut self, prop: &mut DiPropString) -> i32;
    fn process_win_messages(&mut self);

    // --- DirectInput8 mouse ---
    fn mouse_get_device_state(&mut self, out: &mut DiMouseState) -> i32;
    fn mouse_acquire(&mut self) -> i32;
    fn mouse_unacquire(&mut self);
    fn mouse_release(&mut self);

    // --- Win32 window & cursor ---
    fn get_cursor_pos(&mut self) -> Point;
    fn set_cursor_pos(&mut self, x: i32, y: i32);
    fn get_window_rect(&mut self, hwnd: WindowHandle) -> Rect;
    fn get_system_metrics(&mut self, index: i32) -> i32;
}

/// Pure-std runtime holding `IGraph` global state for `IGraph.cpp` Part B (`indices 22..43`).
#[derive(Debug, Clone)]
pub struct IGraphPartB {
    pub init_desc: IGraphInitDesc,
    pub main_hwnd: WindowHandle,
    pub child_hwnd: WindowHandle,
    pub hardware_caps: u32,
    pub wbuffer_enabled: bool,

    // Keyboard globals
    pub has_di_keyboard: bool,
    pub keyboard_init_ok: bool,
    pub keyboard_data: [u8; IGRAPH_NUM_KEYS],
    pub old_keyboard_data: [u8; IGRAPH_NUM_KEYS],
    pub key_name_desc: DiPropString,
    pub show_fps: bool,
    pub f11_toggle: bool,

    // Mouse globals
    pub has_di_mouse: bool,
    pub mouse_init_ok: bool,
    pub mouse_mode: i32,
    pub mouse_caps: DiDevCaps,
    pub mouse_data: DiMouseState,
    pub mouse_pos: Point,
    pub left_handed_mouse: bool,

    // Texture lists
    pub cached_textures: Vec<TextureHandle>,
    pub uncached_textures: Vec<TextureHandle>,
}

impl Default for IGraphPartB {
    fn default() -> Self {
        Self::new()
    }
}

impl IGraphPartB {
    pub fn new() -> Self {
        Self {
            init_desc: IGraphInitDesc::default(),
            main_hwnd: WindowHandle(0),
            child_hwnd: WindowHandle(0),
            hardware_caps: 0,
            wbuffer_enabled: false,
            has_di_keyboard: false,
            keyboard_init_ok: false,
            keyboard_data: [0; IGRAPH_NUM_KEYS],
            old_keyboard_data: [0; IGRAPH_NUM_KEYS],
            key_name_desc: DiPropString::default(),
            show_fps: false,
            f11_toggle: false,
            has_di_mouse: false,
            mouse_init_ok: false,
            mouse_mode: MOUSEMODE_NONE,
            mouse_caps: DiDevCaps::default(),
            mouse_data: DiMouseState::default(),
            mouse_pos: Point::default(),
            left_handed_mouse: false,
            cached_textures: Vec::new(),
            uncached_textures: Vec::new(),
        }
    }

    /// Screen width helper (`Scrn_sx`).
    pub fn scrn_sx(&self) -> i32 {
        self.init_desc.width
    }

    /// Screen height helper (`Scrn_sy`).
    pub fn scrn_sy(&self) -> i32 {
        self.init_desc.height
    }

    /// `IGraph::SaveShot` (`LS3DF.dll` `0x10070890`, RVA `0x70890`, `IGraph.cpp:2449`).
    pub fn save_shot(
        &mut self,
        name: &str,
        rect: Option<Rect>,
        flags: u32,
        target: Option<&mut SaveShotTarget>,
        host: &mut dyn IGraphHost,
    ) -> bool {
        if (flags & SAVESHOT_MEMORY) == 0 && !name.contains(".TGA") && !name.contains(".tga") {
            host.log_message(&format!(
                "!!IGraph::SaveShot() - WARNING! File extension isn't .TGA !! {name}"
            ));
        }

        let render_target = match host.get_render_target() {
            Some(rt) => rt,
            None => return false,
        };
        let mut desc = match host.get_surface_desc(render_target) {
            Some(d) => d,
            None => {
                host.release_surface(render_target);
                return false;
            }
        };

        let surface = if let Some(r) = rect {
            desc.width = r.right.max(0) as u32;
            desc.height = r.bottom.max(0) as u32;
            desc.size = 0;
            let Some(surf) = host.create_image_surface(desc.width, desc.height, desc.format) else {
                host.release_surface(render_target);
                return false;
            };
            let ok = host.copy_rects(CopyRectsParams {
                src: render_target,
                src_rect: Some(r),
                dst: surf,
                dst_point: Some(Point { x: 0, y: 0 }),
            });
            if !ok {
                host.release_surface(render_target);
                return false;
            }
            surf
        } else {
            let Some(surf) = host.create_image_surface(desc.width, desc.height, desc.format) else {
                host.release_surface(render_target);
                return false;
            };
            let ok = host.copy_rects(CopyRectsParams {
                src: render_target,
                src_rect: None,
                dst: surf,
                dst_point: None,
            });
            if !ok {
                host.release_surface(render_target);
                return false;
            }
            surf
        };

        let Some(mut locked) =
            host.lock_surface(surface, None, D3DLOCK_READONLY | D3DLOCK_NOSYSLOCK)
        else {
            host.release_surface(render_target);
            host.release_surface(surface);
            return false;
        };

        if (flags & SAVESHOT_DEPTH) != 0 && (flags & SAVESHOT_MEMORY) == 0 {
            if !self.save_shot_rla(name, rect, &desc, &locked, host) {
                return false;
            }
        } else {
            let header = build_tga_header(desc.width as i16, desc.height as i16, desc.format);
            let bpp_bytes = (header[16] as usize) / 8;
            let w = desc.width as usize;
            let h = desc.height as usize;

            if (flags & SAVESHOT_MEMORY) != 0 {
                let Some(out_target) = target else {
                    host.unlock_surface(surface);
                    host.release_surface(surface);
                    host.release_surface(render_target);
                    return false;
                };
                if let (true, Some(z_out)) = (
                    (flags & SAVESHOT_DEPTH) != 0,
                    out_target.depth_memory.as_mut(),
                ) {
                    let Some(depth) = host.get_depth_stencil_surface() else {
                        host.log_message(
                            "!!IGraph::SaveShot() - ERROR! Z-buffer pixel format isn't LOCKABLE !!",
                        );
                        return false;
                    };
                    let Some(depth_locked) = host.lock_surface(
                        depth,
                        rect,
                        D3DLOCK_READONLY | D3DLOCK_NOSYSLOCK,
                    ) else {
                        host.log_message(
                            "!!IGraph::SaveShot() - ERROR! Z-buffer pixel format isn't LOCKABLE !!",
                        );
                        return false;
                    };
                    z_out.clear();
                    let row_bytes = w.saturating_mul(2);
                    for row_idx in (0..h).rev() {
                        let start = row_idx.saturating_mul(depth_locked.pitch);
                        let end = start.saturating_add(row_bytes);
                        if let Some(slice) = depth_locked.bytes.get(start..end) {
                            z_out.extend_from_slice(slice);
                        }
                    }
                    host.unlock_surface(depth);
                    host.release_surface(depth);
                }

                out_target.color_memory.clear();
                if (flags & SAVESHOT_24BIT) != 0 && desc.format != D3DFormat::R8G8B8 {
                    for row_idx in (0..h).rev() {
                        let row_off = row_idx.saturating_mul(locked.pitch);
                        match desc.format {
                            D3DFormat::R5G6B5 => {
                                for x in 0..w {
                                    let p = read_u16_le(&locked.bytes, row_off + x * 2);
                                    out_target.color_memory.push((p << 3) as u8);
                                    out_target.color_memory.push(((p >> 3) & 0xfc) as u8);
                                    out_target.color_memory.push(((p >> 8) & 0xf8) as u8);
                                }
                            }
                            D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
                                for x in 0..w {
                                    let p = read_u16_le(&locked.bytes, row_off + x * 2);
                                    out_target.color_memory.push((p << 3) as u8);
                                    out_target.color_memory.push(((p >> 2) & 0xf8) as u8);
                                    out_target.color_memory.push(((p >> 7) & 0xf8) as u8);
                                }
                            }
                            D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
                                for x in 0..w {
                                    let base = row_off + x * 4;
                                    let b = locked.bytes.get(base).copied().unwrap_or(0);
                                    let g = locked.bytes.get(base + 1).copied().unwrap_or(0);
                                    let r = locked.bytes.get(base + 2).copied().unwrap_or(0);
                                    out_target.color_memory.push(b);
                                    out_target.color_memory.push(g);
                                    out_target.color_memory.push(r);
                                }
                            }
                            _ => {}
                        }
                    }
                } else {
                    let row_bytes = bpp_bytes.saturating_mul(w);
                    for row_idx in (0..h).rev() {
                        let start = row_idx.saturating_mul(locked.pitch);
                        let end = start.saturating_add(row_bytes);
                        if let Some(slice) = locked.bytes.get(start..end) {
                            out_target.color_memory.extend_from_slice(slice);
                        }
                    }
                }
            } else {
                let row_bytes = bpp_bytes.saturating_mul(w);
                let mut file_bytes = Vec::with_capacity(TGA_HEADER_SIZE + row_bytes * h);
                file_bytes.extend_from_slice(&header);

                if desc.format == D3DFormat::R5G6B5 {
                    for row_idx in (0..h).rev() {
                        let row_off = row_idx.saturating_mul(locked.pitch);
                        for x in (0..w).rev() {
                            let off = row_off + x * 2;
                            let p = read_u16_le(&locked.bytes, off);
                            let converted = ((p >> 1) & 0x7fe0) | (p & 0x1f);
                            let bytes = converted.to_le_bytes();
                            if let Some(slot) = locked.bytes.get_mut(off..off + 2) {
                                slot.copy_from_slice(&bytes);
                            }
                        }
                        if let Some(slice) = locked.bytes.get(row_off..row_off + row_bytes) {
                            file_bytes.extend_from_slice(slice);
                        }
                    }
                } else {
                    for row_idx in (0..h).rev() {
                        let row_off = row_idx.saturating_mul(locked.pitch);
                        if let Some(slice) = locked.bytes.get(row_off..row_off + row_bytes) {
                            file_bytes.extend_from_slice(slice);
                        }
                    }
                }

                if !host.write_file(name, &file_bytes) {
                    host.release_surface(render_target);
                    host.release_surface(surface);
                    host.log_message(&format!(
                        "IGraph::SaveShot() - Cannot create file {name} !!!"
                    ));
                    return false;
                }
            }
        }

        host.unlock_surface(surface);
        host.release_surface(surface);
        host.release_surface(render_target);
        true
    }

    fn save_shot_rla(
        &self,
        name: &str,
        rect: Option<Rect>,
        desc: &SurfaceDesc,
        locked: &LockedSurface,
        host: &mut dyn IGraphHost,
    ) -> bool {
        let Some(depth) = host.get_depth_stencil_surface() else {
            host.log_message(
                "!!IGraph::SaveShot() - ERROR! Z-buffer pixel format isn't LOCKABLE !!",
            );
            return false;
        };
        let Some(depth_locked) =
            host.lock_surface(depth, rect, D3DLOCK_READONLY | D3DLOCK_NOSYSLOCK)
        else {
            host.log_message(
                "!!IGraph::SaveShot() - ERROR! Z-buffer pixel format isn't LOCKABLE !!",
            );
            return false;
        };

        let file_name = replace_ext_with_rla(name);
        let (sx, sy) = match rect {
            None => (self.scrn_sx(), self.scrn_sy()),
            Some(r) => (r.right, r.bottom),
        };
        if sx <= 0 || sy <= 0 {
            host.unlock_surface(depth);
            host.release_surface(depth);
            return false;
        }
        let sx_u = sx as usize;
        let sy_u = sy as usize;

        let (date_str, time_str) = host.current_date_time();
        let header = build_rla_header(sx, sy, &file_name, &date_str, &time_str);

        let mut out = Vec::with_capacity(RLA_HEADER_SIZE + sy_u * 4 + sx_u * sy_u * 4);
        out.extend_from_slice(&header);
        out.resize(RLA_HEADER_SIZE + sy_u * 4, 0);

        if desc.format != D3DFormat::A8R8G8B8 && desc.format != D3DFormat::X8R8G8B8 {
            host.log_message(
                "!!IGraph::SaveShot() - WARNING! Converting poor quality 16bit frame buffer to 32bit RLA !",
            );
        }

        let mut offsets = vec![0i32; sy_u];
        let mut colors = vec![0u32; sx_u];
        let mut z_bits = vec![0u32; sx_u];

        for (y, offset_slot) in offsets.iter_mut().enumerate() {
            let src_row = sy_u - 1 - y;
            let color_off = src_row.saturating_mul(locked.pitch);
            let depth_off = src_row.saturating_mul(depth_locked.pitch);

            *offset_slot = int_l2b_endian(out.len() as i32);

            match desc.format {
                D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
                    for (x, pixel_out) in colors.iter_mut().enumerate() {
                        let p = read_u16_le(&locked.bytes, color_off + x * 2);
                        let b = (p << 3) as u8;
                        let g = ((p >> 2) & 0xf8) as u8;
                        let r = ((p >> 7) & 0xf8) as u8;
                        *pixel_out = u32::from_le_bytes([b, g, r, 0]);
                    }
                }
                D3DFormat::R5G6B5 => {
                    for (x, pixel_out) in colors.iter_mut().enumerate() {
                        let p = read_u16_le(&locked.bytes, color_off + x * 2);
                        let b = (p << 3) as u8;
                        let g = ((p >> 3) & 0xfc) as u8;
                        let r = ((p >> 8) & 0xf8) as u8;
                        *pixel_out = u32::from_le_bytes([b, g, r, 0]);
                    }
                }
                _ => {
                    for (x, pixel_out) in colors.iter_mut().enumerate() {
                        *pixel_out = read_u32_le(&locked.bytes, color_off + x * 4);
                    }
                }
            }

            for &(mask, shift) in &[(0x00ff_0000u32, 16u32), (0x0000_ff00, 8), (0x0000_00ff, 0)] {
                let encoded = rle8_encode(&colors, mask, shift);
                let len_be = short_l2b_endian(encoded.len() as i16);
                out.extend_from_slice(&len_be.to_le_bytes());
                out.extend_from_slice(&encoded);
            }

            for (x, z_out) in z_bits.iter_mut().enumerate() {
                let raw = read_u16_le(&depth_locked.bytes, depth_off + x * 2);
                let mut d = 1.0f32 - (raw as f32) / 65535.0f32;
                if self.wbuffer_enabled {
                    d = 1.0f32 / d;
                }
                *z_out = (d * 10_000.0f32).to_bits();
            }

            for &(mask, shift) in &[
                (0xff00_0000u32, 24u32),
                (0x00ff_0000, 16),
                (0x0000_ff00, 8),
                (0x0000_00ff, 0),
            ] {
                let encoded = rle8_encode(&z_bits, mask, shift);
                let len_be = short_l2b_endian(encoded.len() as i16);
                out.extend_from_slice(&len_be.to_le_bytes());
                out.extend_from_slice(&encoded);
            }
        }

        for (y, &off_be) in offsets.iter().enumerate() {
            let pos = RLA_HEADER_SIZE + y * 4;
            if let Some(slot) = out.get_mut(pos..pos + 4) {
                slot.copy_from_slice(&off_be.to_le_bytes());
            }
        }

        let ok = host.write_file(&file_name, &out);
        host.unlock_surface(depth);
        host.release_surface(depth);
        if !ok {
            host.log_message(&format!(
                "IGraph::SaveShot() - Cannot create file {file_name} !!!"
            ));
            return false;
        }
        true
    }

    /// `IGraph::IsKeyboardInit` (`LS3DF.dll` `0x100717b0`, RVA `0x717b0`, `IGraph.cpp:2790`).
    pub fn is_keyboard_init(&self) -> bool {
        self.keyboard_init_ok
    }

    /// `IGraph::KeyboardClose` (`LS3DF.dll` `0x100717c0`, RVA `0x717c0`, `IGraph.cpp:2797`).
    pub fn keyboard_close(&mut self, host: &mut dyn IGraphHost) {
        if self.has_di_keyboard {
            host.kb_unacquire();
            host.kb_release();
            self.has_di_keyboard = false;
        }
        self.keyboard_init_ok = false;
    }

    /// `IGraph::UpdateKeyboardData` (`LS3DF.dll` `0x100717f0`, RVA `0x717f0`, `IGraph.cpp:2811`).
    pub fn update_keyboard_data(&mut self, host: &mut dyn IGraphHost) -> Ls3dResult {
        if !self.has_di_keyboard {
            return Ls3dResult::ErrNotInitialized;
        }
        self.old_keyboard_data = self.keyboard_data;
        self.keyboard_data = [0; IGRAPH_NUM_KEYS];

        if host.kb_get_device_state(&mut self.keyboard_data) < 0 {
            let mut retries = 0usize;
            while host.kb_acquire() == DIERR_INPUTLOST && retries < MAX_KB_ACQUIRE_RETRIES {
                host.process_win_messages();
                retries += 1;
            }
            if host.kb_get_device_state(&mut self.keyboard_data) < 0 {
                self.keyboard_data = [0; IGRAPH_NUM_KEYS];
                return Ls3dResult::Ok;
            }
        } else if (self.init_desc.flags & IGRAPH_NO_DEBUG_KEYS) == 0
            && (self.keyboard_data[DIK_LSHIFT] & 0x80) != 0
            && (self.keyboard_data[DIK_LMENU] & 0x80) != 0
            && (self.keyboard_data[DIK_LCONTROL] & 0x80) != 0
        {
            if (self.keyboard_data[DIK_F12] & 0x80) != 0
                && (self.old_keyboard_data[DIK_F12] & 0x80) == 0
            {
                self.show_fps = !self.show_fps;
            }
            if (self.keyboard_data[DIK_F11] & 0x80) != 0
                && (self.old_keyboard_data[DIK_F11] & 0x80) == 0
            {
                self.f11_toggle = !self.f11_toggle;
            }
        }
        Ls3dResult::Ok
    }

    /// `IGraph::GetKeyName` (`LS3DF.dll` `0x10071c40`, RVA `0x71c40`, `IGraph.cpp:2991`).
    pub fn get_key_name(&mut self, key: i32, host: &mut dyn IGraphHost) -> Option<&[u16]> {
        if !self.has_di_keyboard {
            return None;
        }
        self.key_name_desc = DiPropString::default();
        self.key_name_desc.diph.dw_size = DIPROPSTRING_SIZE;
        self.key_name_desc.diph.dw_header_size = DIPROPHEADER_SIZE;
        self.key_name_desc.diph.dw_obj = key as u32;
        self.key_name_desc.diph.dw_how = DIPH_BYOFFSET;
        if host.kb_get_property_key_name(&mut self.key_name_desc) != 0 {
            None
        } else {
            let nul = self
                .key_name_desc
                .wsz
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(MAX_PATH_WCHAR);
            Some(&self.key_name_desc.wsz[..nul])
        }
    }

    /// `IGraph::IsMouseInit` (`LS3DF.dll` `0x10071dc0`, RVA `0x71dc0`, `IGraph.cpp:3046`).
    pub fn is_mouse_init(&self) -> bool {
        self.mouse_init_ok
    }

    /// `IGraph::MouseClose` (`LS3DF.dll` `0x10071dd0`, RVA `0x71dd0`, `IGraph.cpp:3053`).
    pub fn mouse_close(&mut self, host: &mut dyn IGraphHost) {
        if self.has_di_mouse {
            host.mouse_unacquire();
            host.mouse_release();
            self.has_di_mouse = false;
        }
        self.mouse_mode = MOUSEMODE_NONE;
        self.mouse_data = DiMouseState::default();
        self.mouse_init_ok = false;
    }

    /// `IGraph::UpdateMouseData` (`LS3DF.dll` `0x10071e20`, RVA `0x71e20`, `IGraph.cpp:3069`).
    pub fn update_mouse_data(&mut self, host: &mut dyn IGraphHost) -> Ls3dResult {
        if !self.has_di_mouse {
            return Ls3dResult::ErrNotInitialized;
        }
        if host.mouse_get_device_state(&mut self.mouse_data) < 0 {
            let _ = host.mouse_acquire();
            if host.mouse_get_device_state(&mut self.mouse_data) < 0 {
                self.mouse_data = DiMouseState::default();
                return Ls3dResult::ErrGeneric;
            }
        }
        if self.mouse_caps.dw_axes < 3 {
            self.mouse_data.l_z = 0;
        }
        if self.mouse_mode == MOUSEMODE_CURSOR {
            let _pt = host.get_cursor_pos();
            if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
                let _rc = host.get_window_rect(self.child_hwnd);
            } else if (self.init_desc.flags & IGRAPH_FULLSCREEN) != 0 {
                let _rc = Rect {
                    left: 0,
                    top: 0,
                    right: self.scrn_sx(),
                    bottom: self.scrn_sy(),
                };
            } else {
                let _rc = host.get_window_rect(self.main_hwnd);
                let _frame_x = host.get_system_metrics(SM_CXFIXEDFRAME);
                let _frame_y = host.get_system_metrics(SM_CYFIXEDFRAME);
                let _caption = host.get_system_metrics(SM_CYCAPTION);
                let _menu = if (self.init_desc.flags & IGRAPH_MENU) != 0 {
                    host.get_system_metrics(SM_CYMENU)
                } else {
                    0
                };
            }
        } else {
            self.mouse_pos.x = self.mouse_pos.x.wrapping_add(self.mouse_data.l_x);
            self.mouse_pos.y = self.mouse_pos.y.wrapping_add(self.mouse_data.l_y);
        }
        if self.left_handed_mouse {
            self.mouse_data.rgb_buttons.swap(0, 1);
        }
        Ls3dResult::Ok
    }

    /// `IGraph::Mouse_rx` (`LS3DF.dll` `0x10071f90`, RVA `0x71f90`, `IGraph.cpp:3112`).
    pub fn mouse_rx(&self) -> i32 {
        self.mouse_data.l_x
    }

    /// `IGraph::Mouse_ry` (`LS3DF.dll` `0x10071fa0`, RVA `0x71fa0`, `IGraph.cpp:3119`).
    pub fn mouse_ry(&self) -> i32 {
        self.mouse_data.l_y
    }

    /// `IGraph::Mouse_rz` (`LS3DF.dll` `0x10071fb0`, RVA `0x71fb0`, `IGraph.cpp:3126`).
    pub fn mouse_rz(&self) -> i32 {
        self.mouse_data.l_z
    }

    /// `IGraph::SetMousePos` (`LS3DF.dll` `0x10071fc0`, RVA `0x71fc0`, `IGraph.cpp:3134`).
    pub fn set_mouse_pos(&mut self, x: i32, y: i32, host: &mut dyn IGraphHost) {
        self.mouse_pos.x = x;
        self.mouse_pos.y = y;
        if (self.init_desc.flags & IGRAPH_FULLSCREEN) == 0 {
            let rc = if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
                host.get_window_rect(self.child_hwnd)
            } else {
                let mut r = host.get_window_rect(self.main_hwnd);
                let frame_x = host.get_system_metrics(SM_CXFIXEDFRAME);
                let frame_y = host.get_system_metrics(SM_CYFIXEDFRAME);
                let caption = host.get_system_metrics(SM_CYCAPTION);
                let menu = if (self.init_desc.flags & IGRAPH_MENU) != 0 {
                    host.get_system_metrics(SM_CYMENU)
                } else {
                    0
                };
                r.left = r.left.wrapping_add(frame_x);
                r.top = r.top.wrapping_add(menu + caption + frame_y);
                r
            };
            self.mouse_pos.x = self.mouse_pos.x.wrapping_add(rc.left);
            self.mouse_pos.y = self.mouse_pos.y.wrapping_add(rc.top);
        }
        if self.mouse_mode == MOUSEMODE_CURSOR {
            host.set_cursor_pos(self.mouse_pos.x, self.mouse_pos.y);
        }
    }

    /// `IGraph::Mouse_x` (`LS3DF.dll` `0x100720a0`, RVA `0x720a0`, `IGraph.cpp:3160`).
    pub fn mouse_x(&self) -> i32 {
        self.mouse_pos.x
    }

    /// `IGraph::Mouse_y` (`LS3DF.dll` `0x100720b0`, RVA `0x720b0`, `IGraph.cpp:3167`).
    pub fn mouse_y(&self) -> i32 {
        self.mouse_pos.y
    }

    /// `IGraph::GetMouseButtons` (`LS3DF.dll` `0x100720c0`, RVA `0x720c0`, `IGraph.cpp:3175`).
    pub fn get_mouse_buttons(&self) -> u32 {
        let mut buttons = 0u32;
        if (self.mouse_data.rgb_buttons[0] & 0x80) != 0 {
            buttons = MBUT_LEFT;
        }
        if (self.mouse_data.rgb_buttons[2] & 0x80) != 0 {
            buttons |= MBUT_MIDDLE;
        }
        if (self.mouse_data.rgb_buttons[1] & 0x80) != 0 {
            buttons |= MBUT_RIGHT;
        }
        buttons
    }

    /// `IGraph::GetCachedTextures` (`LS3DF.dll` `0x100726d0`, RVA `0x726d0`, `IGraph.cpp:3364`).
    pub fn get_cached_textures(&self) -> &[TextureHandle] {
        &self.cached_textures
    }

    /// `IGraph::GetCachedTextureCnt` (`LS3DF.dll` `0x100726e0`, RVA `0x726e0`, `IGraph.cpp:3371`).
    pub fn get_cached_texture_cnt(&self) -> u32 {
        self.cached_textures.len() as u32
    }

    /// `IGraph::GetUncachedTextures` (`LS3DF.dll` `0x100726f0`, RVA `0x726f0`, `IGraph.cpp:3378`).
    pub fn get_uncached_textures(&self) -> &[TextureHandle] {
        &self.uncached_textures
    }

    /// `IGraph::GetUncachedTextureCnt` (`LS3DF.dll` `0x10072700`, RVA `0x72700`, `IGraph.cpp:3385`).
    pub fn get_uncached_texture_cnt(&self) -> u32 {
        self.uncached_textures.len() as u32
    }

    /// `IGraph::SetGammaRamp` (`LS3DF.dll` `0x10072710`, RVA `0x72710`, `IGraph.cpp:3392`).
    pub fn set_gamma_ramp(
        &self,
        ramp: &Ls3dGammaRamp,
        flags: u32,
        host: &mut dyn IGraphHost,
    ) -> bool {
        if (self.hardware_caps & HWCAPS_GAMMA) == 0 {
            return false;
        }
        let d3d_flags = if flags != 0 {
            D3DSGR_CALIBRATE
        } else {
            D3DSGR_NO_CALIBRATION
        };
        host.set_gamma_ramp(d3d_flags, ramp);
        true
    }

    /// `IGraph::GetGammaRamp` (`LS3DF.dll` `0x10072750`, RVA `0x72750`, `IGraph.cpp:3403`).
    pub fn get_gamma_ramp(&self, ramp: &mut Ls3dGammaRamp, host: &mut dyn IGraphHost) -> bool {
        if (self.hardware_caps & HWCAPS_GAMMA) == 0 {
            return false;
        }
        host.get_gamma_ramp(ramp);
        if (self.hardware_caps & HWCAPS_GAMMA8) != 0 {
            for r in &mut ramp.red {
                *r |= *r << 8;
            }
            for g in &mut ramp.green {
                *g |= *g << 8;
            }
            for b in &mut ramp.blue {
                *b |= *b << 8;
            }
        }
        true
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    let b0 = bytes.get(offset).copied().unwrap_or(0);
    let b1 = bytes.get(offset + 1).copied().unwrap_or(0);
    u16::from_le_bytes([b0, b1])
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    let b0 = bytes.get(offset).copied().unwrap_or(0);
    let b1 = bytes.get(offset + 1).copied().unwrap_or(0);
    let b2 = bytes.get(offset + 2).copied().unwrap_or(0);
    let b3 = bytes.get(offset + 3).copied().unwrap_or(0);
    u32::from_le_bytes([b0, b1, b2, b3])
}

// ============================================================================
// IShow & CTextureRenderer Types, Host Trait, and Runtime (7 functions)
// ============================================================================

/// `LS3D_TLVERTEX` (`ls3df/IGraph/IGraph.h:351-355`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ls3dTlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub diffuse: u32,
    pub specular: u32,
    pub u: f32,
    pub v: f32,
}

/// `REGION_STRUCT` (`ls3df/IGraph/IGraph.h:375-380`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RegionStruct {
    pub texture: TextureHandle,
    pub tex_width: u32,
    pub tex_height: u32,
    pub format: D3DFormat,
    pub verts: [Ls3dTlVertex; 4],
    pub x: i32,
    pub y: i32,
    pub sx: i32,
    pub sy: i32,
}

/// `BINK` header fields read by `IShow` (`ls3df/IGraph/bink.h:16-24`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BinkInfo {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub frame_num: u32,
    pub file_frame_rate: u32,
    pub file_frame_rate_div: u32,
}

/// `vorbis_info` fields read by `IShow::Open` (`IShow.cpp:544-549`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VorbisInfo {
    pub channels: i32,
    pub rate: i32,
}

/// `PCMWAVEFORMAT` built by `IShow::Open` for Ogg DirectSound buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PcmWaveFormat {
    pub format_tag: u16,
    pub channels: u16,
    pub samples_per_sec: u32,
    pub avg_bytes_per_sec: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
}

/// `DSBUFFERDESC` built by `IShow::Open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DsBufferDesc {
    pub flags: u32,
    pub buffer_bytes: u32,
    pub format: PcmWaveFormat,
}

/// `DSBPOSITIONNOTIFY` entry passed to `IDirectSoundNotify::SetNotificationPositions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DsbPositionNotify {
    pub offset: u32,
    pub event_handle: u32,
}

/// DirectShow event returned by `IMediaEvent::GetEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirectShowEvent {
    pub code: i32,
    pub param1: usize,
    pub param2: usize,
}

/// `BITMAPINFOHEADER` subset read by `CTextureRenderer::SetMediaType` (`IShow.cpp:1359-1369`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BitmapInfoHeader {
    pub bi_width: i32,
    pub bi_height: i32,
    pub bi_bit_count: u16,
}

/// `VIDEOINFO` subset for `CTextureRenderer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoInfo {
    pub bmi_header: BitmapInfoHeader,
}

/// `CMediaType` subset checked by `CTextureRenderer::CheckMediaType` & `SetMediaType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MediaType {
    pub major_type: Guid,
    pub sub_type: Guid,
    pub format_type: Guid,
    pub video_info: VideoInfo,
}

/// Outcome of creating a region texture via `IShowHost::create_region_texture`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreatedRegionTexture {
    pub handle: TextureHandle,
    pub width: u32,
    pub height: u32,
    pub format: D3DFormat,
}

/// Portable host abstraction for `IShow` & `CTextureRenderer` (`IShow.cpp`).
pub trait IShowHost {
    // --- Sound driver, rw_data & Vorbis ---
    fn sound_driver_is_init(&self) -> bool;
    fn dta_open(&mut self, name: &str, write: bool) -> i32;
    fn ov_open_callbacks(&mut self, dta_handle: i32) -> Option<VorbisInfo>;
    fn ov_clear(&mut self);
    fn ov_read(&mut self, out: &mut [u8]) -> i32;
    fn ov_time_seek(&mut self, seconds: f64) -> i32;
    fn ov_time_tell(&self) -> f64;

    // --- DirectSound8 & Ogg worker thread ---
    fn ds_create_buffer(&mut self, desc: &DsBufferDesc) -> bool;
    fn ds_lock_and_write(&mut self, offset: u32, bytes: u32, entire: bool, data: &[u8]) -> bool;
    fn ds_get_buffer_size(&self) -> usize;
    fn ds_get_current_position(&self) -> Option<u32>;
    fn ds_set_current_position(&mut self, pos: u32);
    fn ds_play(&mut self, flags: u32);
    fn ds_stop(&mut self);
    fn ds_set_volume(&mut self, db: i32);
    fn ds_set_notification_positions(&mut self, positions: &[DsbPositionNotify]) -> bool;
    fn create_event(&mut self) -> u32;
    fn close_event(&mut self, handle: u32);
    fn spawn_ogg_thread(&mut self) -> u32;
    fn terminate_ogg_thread(&mut self, thread_id: u32);
    fn wait_ogg_event(&mut self, event_handle: u32) -> Option<u32>;
    fn sleep_zero(&mut self);

    // --- Bink ---
    fn bink_sound_use_direct_sound(&mut self);
    fn bink_open(&mut self, name: &str, flags: u32) -> Option<BinkInfo>;
    fn bink_close(&mut self);
    fn bink_goto(&mut self, frame: u32, flags: i32);
    fn bink_set_volume(&mut self, track_id: u32, volume: i32);

    // --- DirectShow ---
    fn dshow_create_graph_builder(&mut self) -> bool;
    fn dshow_render_file(&mut self, name: &str) -> i32;
    fn dshow_create_texture_renderer(&mut self, name: &str) -> i32;
    fn dshow_media_event_get(&mut self) -> Option<DirectShowEvent>;
    fn dshow_media_event_free(&mut self, ev: DirectShowEvent);
    fn dshow_media_control_stop(&mut self);
    fn dshow_media_seeking_set_positions(
        &mut self,
        current: i64,
        current_flags: u32,
        stop_flags: u32,
    );
    fn dshow_media_seeking_get_position(&self) -> i64;
    fn dshow_basic_audio_put_volume(&mut self, db: i32);

    // --- Window, Regions & Logging ---
    fn get_client_rect(&self, use_child: bool) -> Rect;
    fn create_region_texture(&mut self, flags: u32, sx: u32, sy: u32) -> CreatedRegionTexture;
    fn fill_region_texture(&mut self, handle: TextureHandle, color: u32);
    fn release_region_texture(&mut self, handle: TextureHandle);
    fn log_message(&mut self, msg: &str);
}

/// `CTextureRenderer` state (`ls3df/IGraph/IShow.cpp:58-72`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextureRenderer {
    pub vid_width: u32,
    pub vid_height: u32,
    pub vid_pitch: u32,
    pub texture_format: D3DFormat,
}

impl TextureRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// `CTextureRenderer::CheckMediaType` (`LS3DF.dll` `0x10075480`, RVA `0x75480`, `IShow.cpp:1332`).
    pub fn check_media_type(
        &self,
        pmt: &MediaType,
        show_flags: u32,
        true_color_texture_format: D3DFormat,
        texture_pixel_format: D3DFormat,
    ) -> i32 {
        let mut hr = E_FAIL;
        if pmt.format_type != FORMAT_VIDEO_INFO {
            return E_INVALIDARG;
        }
        if (show_flags & ISHOW_TRUECOLOR) != 0 && true_color_texture_format != D3DFormat::Unknown {
            if pmt.major_type == MEDIATYPE_VIDEO && pmt.sub_type == MEDIASUBTYPE_RGB32 {
                hr = S_OK;
            }
        } else if texture_pixel_format == D3DFormat::R5G6B5 {
            if pmt.major_type == MEDIATYPE_VIDEO && pmt.sub_type == MEDIASUBTYPE_RGB565 {
                hr = S_OK;
            }
        } else if pmt.major_type == MEDIATYPE_VIDEO && pmt.sub_type == MEDIASUBTYPE_RGB555 {
            hr = S_OK;
        }
        hr
    }

    /// `CTextureRenderer::SetMediaType` (`LS3DF.dll` `0x10075530`, RVA `0x75530`, `IShow.cpp:1357`).
    pub fn set_media_type(
        &mut self,
        pmt: &MediaType,
        show: &mut IShowRuntime,
        host: &mut dyn IShowHost,
    ) -> i32 {
        let bmi = pmt.video_info.bmi_header;
        self.vid_width = bmi.bi_width as u32;
        self.vid_height = bmi.bi_height.unsigned_abs();
        if bmi.bi_bit_count == 32 {
            self.vid_pitch = self.vid_width.wrapping_mul(4);
        } else if self.vid_width.wrapping_sub(1) / 2 == self.vid_width / 2 {
            self.vid_pitch = self.vid_width.wrapping_mul(2).wrapping_add(2);
        } else {
            self.vid_pitch = self.vid_width.wrapping_mul(2);
        }
        self.texture_format = show.create_regions(self.vid_width, self.vid_height, host);
        if self.texture_format != D3DFormat::Unknown {
            S_OK
        } else {
            -1
        }
    }
}

/// Pure-std `IShow` runtime state (`ls3df/IGraph/IGraph.h:459-499`, patch 1.2).
#[derive(Debug, Clone)]
pub struct IShowRuntime {
    pub init: bool,
    pub ref_count: i32,
    pub flags: u32,
    pub rect: Rect,
    pub volume: f32,
    pub regions: Vec<RegionStruct>,
    pub bink: Option<BinkInfo>,
    pub has_graph_builder: bool,
    pub texture_renderer: Option<TextureRenderer>,
    pub decoded_frame_num: i32,

    // AC3 / stream state (`IShowAC3.cpp`)
    pub stream: i32,
    pub stream_init: bool,
    pub stream_paused: bool,
    pub stream_done: bool,

    // Ogg Vorbis streaming state
    pub thread_id: u32,
    pub event_handle: u32,
    pub has_ds_notify: bool,
    pub has_ds_buffer8: bool,
    pub notify_count: i32,
    pub write_pos: i32,
    pub buffer_size: i32,
    pub filling: bool,
    pub has_vorbis_file: bool,
    pub dta_handle: i32,

    // Global graphics caps needed by CreateRegions & SetRect
    pub max_texture_width: u32,
    pub max_texture_height: u32,
    pub use_child_window: bool,
}

impl Default for IShowRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl IShowRuntime {
    pub fn new() -> Self {
        Self {
            init: false,
            ref_count: 1,
            flags: 0,
            rect: Rect::default(),
            volume: 1.0,
            regions: Vec::new(),
            bink: None,
            has_graph_builder: false,
            texture_renderer: None,
            decoded_frame_num: 0,
            stream: -1,
            stream_init: false,
            stream_paused: false,
            stream_done: false,
            thread_id: 0,
            event_handle: 0,
            has_ds_notify: false,
            has_ds_buffer8: false,
            notify_count: 0,
            write_pos: 0,
            buffer_size: 0,
            filling: false,
            has_vorbis_file: false,
            dta_handle: DTA_INVALID_HANDLE,
            max_texture_width: 256,
            max_texture_height: 256,
            use_child_window: false,
        }
    }

    /// Splits a movie frame into hardware-sized textures (`CreateRegions`, `IShow.cpp:446`).
    pub fn create_regions(&mut self, width: u32, height: u32, host: &mut dyn IShowHost) -> D3DFormat {
        let max_w = self.max_texture_width.max(1);
        let max_h = self.max_texture_height.max(1);
        let mut y = 0u32;
        let mut rows_left = height;
        while rows_left > 0 {
            let sy = rows_left.min(max_h);
            rows_left -= sy;
            let mut x = 0u32;
            let mut w = width;
            while w > 0 {
                let sx = w.min(max_w);
                w -= sx;
                let tex_flags = (self.flags & ISHOW_TRUECOLOR) | ITC_EMPTY;
                let created = host.create_region_texture(tex_flags, sx, sy);
                match created.format {
                    D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
                        host.fill_region_texture(created.handle, 0xff00_0000);
                    }
                    D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
                        host.fill_region_texture(created.handle, 0x8000);
                    }
                    D3DFormat::R5G6B5 => {
                        host.fill_region_texture(created.handle, 0);
                    }
                    _ => {}
                }
                self.regions.push(RegionStruct {
                    texture: created.handle,
                    tex_width: created.width.max(1),
                    tex_height: created.height.max(1),
                    format: created.format,
                    verts: [Ls3dTlVertex::default(); 4],
                    x: x as i32,
                    y: y as i32,
                    sx: sx as i32,
                    sy: sy as i32,
                });
                x += sx;
            }
            y += sy;
        }
        self.regions
            .first()
            .map(|r| r.format)
            .unwrap_or(D3DFormat::Unknown)
    }

    /// Recomputes screen-space vertices for each region (`IShow::m_PrepareVerts`, `IShow.cpp:781`).
    pub fn prepare_verts(&mut self) {
        let (vid_w, vid_h) = if let Some(bink) = self.bink {
            (bink.width, bink.height)
        } else if let Some(tr) = self.texture_renderer {
            (tr.vid_width, tr.vid_height)
        } else {
            return;
        };
        if vid_w == 0 || vid_h == 0 {
            return;
        }
        let scale_x = (self.rect.right as f32) / (vid_w as f32);
        let scale_y = (self.rect.bottom as f32) / (vid_h as f32);
        for reg in self.regions.iter_mut().rev() {
            let x0 = (reg.x as f32) * scale_x + (self.rect.left as f32);
            let y0 = (reg.y as f32) * scale_y + (self.rect.top as f32);
            let x1 = ((reg.x + reg.sx) as f32) * scale_x + (self.rect.left as f32);
            let y1 = ((reg.y + reg.sy) as f32) * scale_y + (self.rect.top as f32);
            let u1 = (reg.sx as f32) / (reg.tex_width as f32);
            let v1 = (reg.sy as f32) / (reg.tex_height as f32);
            reg.verts[0] = Ls3dTlVertex {
                x: x0,
                y: y0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: 0.0,
                v: 0.0,
            };
            reg.verts[1] = Ls3dTlVertex {
                x: x1,
                y: y0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: u1,
                v: 0.0,
            };
            reg.verts[2] = Ls3dTlVertex {
                x: x0,
                y: y1,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: 0.0,
                v: v1,
            };
            reg.verts[3] = Ls3dTlVertex {
                x: x1,
                y: y1,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: u1,
                v: v1,
            };
        }
    }

    /// Sets the presentation rectangle (`IShow::SetRect`, `IShow.cpp:825`).
    pub fn set_rect(&mut self, rc: Option<Rect>, host: &dyn IShowHost) -> Ls3dResult {
        self.rect = match rc {
            None => host.get_client_rect(self.use_child_window),
            Some(r) => r,
        };
        self.prepare_verts();
        Ls3dResult::Ok
    }

    /// Sets playback volume (`IShow::SetVolume`, `IShow.cpp:971`).
    pub fn set_volume(&mut self, mut vol: f32, host: &mut dyn IShowHost) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if !host.sound_driver_is_init() {
            vol = 0.0;
        }
        self.volume = vol;
        if self.bink.is_some() {
            host.bink_set_volume(0, (vol * 32768.0) as i32);
            return Ls3dResult::Ok;
        }
        let mut db = if vol < MRG_ZERO {
            DSBVOLUME_MIN
        } else {
            ((vol as f64).ln() * 866.0) as i32
        };
        if db < DSBVOLUME_MIN {
            db = DSBVOLUME_MIN;
        }
        if (self.flags & ISHOW_OGG) != 0 {
            host.ds_set_volume(db);
        } else {
            host.dshow_basic_audio_put_volume(db);
        }
        Ls3dResult::Ok
    }

    /// Stops playback and rewinds (`IShow::Stop`, `IShow.cpp:718`, patch 1.2).
    pub fn stop(&mut self, host: &mut dyn IShowHost) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if self.bink.is_some() {
            self.flags &= !(ISHOW_PLAYING | ISHOW_PAUSED);
            let _ = self.set_current_pos(0, host);
            return Ls3dResult::Ok;
        }
        if (self.flags & ISHOW_OGG) != 0 {
            host.ds_stop();
            host.ds_set_current_position(0);
            self.flags &= !(ISHOW_EOF | ISHOW_PLAYING | ISHOW_PAUSED | ISHOW_FILLED);
            self.notify_count = 0;
            self.write_pos = 0;
            return Ls3dResult::Ok;
        }
        host.dshow_media_control_stop();
        let _ = self.set_current_pos(0, host);
        self.decoded_frame_num = 0;
        Ls3dResult::Ok
    }

    /// Releases active playback resources (`IShow::Close`, `IShow.cpp:649`).
    pub fn close(&mut self, host: &mut dyn IShowHost) {
        let _ = self.stop(host);
        for reg in self.regions.drain(..).rev() {
            host.release_region_texture(reg.texture);
        }
        if self.bink.is_some() {
            host.bink_close();
            self.bink = None;
        }
        if self.event_handle != 0 {
            host.terminate_ogg_thread(self.thread_id);
            self.thread_id = 0;
            host.close_event(self.event_handle);
            self.event_handle = 0;
        }
        if self.dta_handle >= 0 {
            host.ov_clear();
            self.dta_handle = DTA_INVALID_HANDLE;
        }
        self.has_vorbis_file = false;
        self.decoded_frame_num = 0;
        self.init = false;
    }

    /// Decodes Ogg Vorbis samples into the ring buffer (`IShow::m_FillSoundBuffer`, `IShow.cpp:200`, patch 1.2).
    pub fn fill_sound_buffer(&mut self, first: bool, host: &mut dyn IShowHost) {
        let mut spins = 0usize;
        while self.filling && spins < MAX_FILL_WAIT_SPINS {
            host.sleep_zero();
            spins += 1;
        }
        self.filling = true;

        if first {
            let total = host.ds_get_buffer_size();
            let mut buf = vec![0u8; total];
            self.decode_ogg_chunk(&mut buf, host);
            if host.ds_lock_and_write(0, 0, true, &buf) {
                self.write_pos = 0;
            }
        } else if let Some(play_u32) = host.ds_get_current_position() {
            let play = play_u32 as i32;
            if play < self.write_pos {
                let len = (self.buffer_size - self.write_pos).max(0) as usize;
                let mut buf = vec![0u8; len];
                if (self.flags & ISHOW_EOF) == 0 {
                    self.decode_ogg_chunk(&mut buf, host);
                }
                if !host.ds_lock_and_write(self.write_pos as u32, len as u32, false, &buf) {
                    self.filling = false;
                    return;
                }
                self.write_pos = 0;
            }
            if play > self.write_pos {
                let len = (play - self.write_pos).max(0) as usize;
                let mut buf = vec![0u8; len];
                if (self.flags & ISHOW_EOF) == 0 {
                    self.decode_ogg_chunk(&mut buf, host);
                }
                if !host.ds_lock_and_write(self.write_pos as u32, len as u32, false, &buf) {
                    self.filling = false;
                    return;
                }
                self.write_pos = play;
            }
        }
        self.filling = false;
    }

    fn decode_ogg_chunk(&mut self, buf: &mut [u8], host: &mut dyn IShowHost) {
        let mut pos = 0usize;
        while pos < buf.len() {
            let to_read = (buf.len() - pos).min(OGG_READ_SIZE);
            let n = host.ov_read(&mut buf[pos..pos + to_read]);
            if n <= 0 {
                buf[pos..].fill(0);
                self.flags |= ISHOW_EOF;
                break;
            }
            pos += (n as usize).min(to_read);
        }
    }

    /// `IShow::Open` (`LS3DF.dll` `0x10073ba0`, RVA `0x73ba0`, `IShow.cpp:488`).
    pub fn open(&mut self, name: &str, open_flags: u32, host: &mut dyn IShowHost) -> Ls3dResult {
        self.close(host);
        self.flags = open_flags;

        if !name.contains(".ogg") && !name.contains(".OGG") {
            if !name.contains(".bik") && !name.contains(".BIK") {
                if !self.has_graph_builder {
                    if !host.dshow_create_graph_builder() {
                        return Ls3dResult::ErrGeneric;
                    }
                    self.has_graph_builder = true;
                }
                let hr = if !name.contains(".avi") && !name.contains(".AVI") {
                    host.dshow_render_file(name)
                } else {
                    host.dshow_create_texture_renderer(name)
                };
                if hr < 0 {
                    host.log_message(&format!("ERROR! IShow::Open() - {name}"));
                    return Ls3dResult::ErrNoFile;
                }
            } else {
                if host.sound_driver_is_init() {
                    host.bink_sound_use_direct_sound();
                }
                if let Some(bink) = host.bink_open(name, 0) {
                    let (w, h) = (bink.width, bink.height);
                    self.bink = Some(bink);
                    let _ = self.create_regions(w, h, host);
                } else {
                    host.log_message(&format!("ERROR! IShow::Open() - {name}"));
                    return Ls3dResult::ErrNoFile;
                }
            }
        } else {
            if !host.sound_driver_is_init() {
                return Ls3dResult::ErrNotInitialized;
            }
            self.dta_handle = host.dta_open(name, false);
            if self.dta_handle < 0 {
                return Ls3dResult::ErrNoFile;
            }
            let Some(info) = host.ov_open_callbacks(self.dta_handle) else {
                return Ls3dResult::ErrFileCorrupted;
            };
            self.has_vorbis_file = true;

            let channels = info.channels as u16;
            let block_align = channels.wrapping_mul(OGG_BITDEPTH) / 8;
            let samples_per_sec = info.rate as u32;
            let avg_bytes_per_sec = samples_per_sec.wrapping_mul(block_align as u32);
            let format = PcmWaveFormat {
                format_tag: WAVE_FORMAT_PCM,
                channels,
                samples_per_sec,
                avg_bytes_per_sec,
                block_align,
                bits_per_sample: OGG_BITDEPTH,
            };
            self.buffer_size = OGG_BUFFER_SIZE as i32;
            let desc = DsBufferDesc {
                flags: DSBCAPS_CTRLPOSITIONNOTIFY
                    | DSBCAPS_GETCURRENTPOSITION2
                    | DSBCAPS_CTRLVOLUME,
                buffer_bytes: OGG_BUFFER_SIZE as u32,
                format,
            };
            if !host.ds_create_buffer(&desc) {
                return Ls3dResult::ErrGeneric;
            }
            self.has_ds_buffer8 = true;
            self.has_ds_notify = true;
            self.event_handle = host.create_event();

            let mut positions = [DsbPositionNotify::default(); OGG_NOTIFY_COUNT];
            for (i, pos_slot) in positions.iter_mut().enumerate() {
                pos_slot.offset = ((i + 1) * OGG_NOTIFY_SIZE - 1) as u32;
                pos_slot.event_handle = self.event_handle;
            }
            if !host.ds_set_notification_positions(&positions) {
                return Ls3dResult::ErrGeneric;
            }
            self.fill_sound_buffer(true, host);
            self.flags |= ISHOW_FILLED;
            host.ds_set_current_position(0);
            self.notify_count = 0;
            self.write_pos = 0;
            self.thread_id = host.spawn_ogg_thread();
            self.flags |= ISHOW_OGG;
        }

        self.init = true;
        let _ = self.set_rect(None, host);
        let vol = self.volume;
        let _ = self.set_volume(vol, host);
        Ls3dResult::Ok
    }

    /// `IShow::GetEvent` (`LS3DF.dll` `0x10074700`, RVA `0x74700`, `IShow.cpp:886`).
    pub fn get_event(&mut self, host: &mut dyn IShowHost) -> u32 {
        if !self.init {
            return ISHOW_EVENT_NONE;
        }
        if self.bink.is_some() {
            if (self.flags & ISHOW_PLAYING) != 0 {
                return ISHOW_EVENT_PLAYING;
            }
            return if (self.flags & ISHOW_PAUSED) != 0 {
                ISHOW_EVENT_PAUSED
            } else {
                ISHOW_EVENT_STOPPED
            };
        }
        if (self.flags & ISHOW_OGG) != 0 {
            if (self.flags & ISHOW_PLAYING) != 0 {
                return ISHOW_EVENT_PLAYING;
            }
            return if (self.flags & ISHOW_PAUSED) != 0 {
                ISHOW_EVENT_PAUSED
            } else {
                ISHOW_EVENT_STOPPED
            };
        }

        for _ in 0..MAX_DSHOW_EVENTS_PER_POLL {
            let Some(ev) = host.dshow_media_event_get() else {
                break;
            };
            host.dshow_media_event_free(ev);
            match ev.code {
                EC_COMPLETE | EC_USERABORT => {
                    let _ = self.stop(host);
                    return ISHOW_EVENT_STOPPED;
                }
                EC_PAUSED => {
                    return ISHOW_EVENT_PAUSED;
                }
                _ => {}
            }
        }
        ISHOW_EVENT_PLAYING
    }

    /// `IShow::SetCurrentPos` (`LS3DF.dll` `0x10074800`, RVA `0x74800`, `IShow.cpp:921`).
    pub fn set_current_pos(&mut self, pos: u32, host: &mut dyn IShowHost) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if let Some(bink) = self.bink {
            let numer = bink.file_frame_rate_div.wrapping_mul(pos) as f32;
            let denom = (bink.file_frame_rate as f32) * 0.001f32;
            let frame = (numer / denom) as u32;
            host.bink_goto(frame, 0);
            return Ls3dResult::Ok;
        }
        if (self.flags & ISHOW_OGG) != 0 {
            if (self.flags & ISHOW_PLAYING) != 0 {
                host.ds_stop();
            }
            if host.ov_time_seek(((pos as f32) * 0.001f32) as f64) == 0 {
                self.flags &= !ISHOW_EOF;
                self.fill_sound_buffer(true, host);
                self.flags |= ISHOW_FILLED;
                host.ds_set_current_position(0);
                if (self.flags & ISHOW_PLAYING) != 0 {
                    host.ds_play(DSBPLAY_LOOPING);
                } else {
                    self.flags |= ISHOW_PAUSED;
                }
                return Ls3dResult::Ok;
            }
            return Ls3dResult::ErrGeneric;
        }
        let time = (pos.wrapping_mul(10_000)) as i64;
        host.dshow_media_seeking_set_positions(
            time,
            AM_SEEKING_ABSOLUTE_POSITIONING,
            AM_SEEKING_NO_POSITIONING,
        );
        Ls3dResult::Ok
    }

    /// `IShow::GetCurrentPos` (`LS3DF.dll` `0x10074960`, RVA `0x74960`, `IShow.cpp:953`).
    pub fn get_current_pos(&self, host: &dyn IShowHost) -> Result<u32, Ls3dResult> {
        if !self.init {
            return Err(Ls3dResult::ErrNotInitialized);
        }
        if let Some(bink) = self.bink {
            let numer = (bink.file_frame_rate.wrapping_mul(bink.frame_num) as f32) * 0.001f32;
            let pos = (numer / (bink.file_frame_rate_div as f32)) as u32;
            return Ok(pos);
        }
        if (self.flags & ISHOW_OGG) != 0 {
            return Ok((host.ov_time_tell() * 1000.0) as u32);
        }
        let time = host.dshow_media_seeking_get_position();
        Ok((time / 10_000) as u32)
    }
}

/// Single notification iteration of `OggThreadProc` (`LS3DF.dll` `0x10073fe0`, `IShow.cpp:596`).
pub fn ogg_thread_step(show: &mut IShowRuntime, wait_result: u32, host: &mut dyn IShowHost) {
    host.sleep_zero();
    if wait_result != WAIT_OBJECT_0 {
        return;
    }
    if show.notify_count >= OGG_NOTIFY_COUNT as i32 {
        if (show.flags & ISHOW_EOF) != 0 {
            host.ds_stop();
            host.ds_set_current_position(0);
            show.flags &= !(ISHOW_EOF | ISHOW_PLAYING | ISHOW_FILLED);
        }
        show.notify_count = 0;
    }
    if (show.flags & ISHOW_PLAYING) != 0 {
        show.fill_sound_buffer(false, host);
        show.notify_count += 1;
    }
}

/// `OggThreadProc` (`LS3DF.dll` `0x10073fe0`, RVA `0x73fe0`, `IShow.cpp:596`).
///
/// Runs the Ogg notification refill loop until the host closes/signals termination (`None`).
pub fn ogg_thread_proc(show: &mut IShowRuntime, host: &mut dyn IShowHost) -> u32 {
    while let Some(wait_result) = host.wait_ogg_event(show.event_handle) {
        ogg_thread_step(show, wait_result, host);
    }
    0
}

// ============================================================================
// IShowAC3 Stream Callback (1 function)
// ============================================================================

/// `AC3CallbackFn` (`LS3DF.dll` `0x100758e0`, RVA `0x758e0`, `IShowAC3.cpp:15`).
///
/// Marks every active `IShow` in `m_IShowList` whose stream handle matches `stream` as done
/// when `event == ISND_STREAM_END`.
pub fn ac3_callback_fn(show_list: &mut [IShowRuntime], stream: u32, event: i32) {
    if event == ISND_STREAM_END {
        for show in show_list.iter_mut().rev() {
            if stream as i32 == show.stream {
                show.stream_done = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, VecDeque};

    // ------------------------------------------------------------------------
    // Mock IGraphHost
    // ------------------------------------------------------------------------

    struct MockGraphHost {
        surfaces: BTreeMap<u32, (SurfaceDesc, LockedSurface)>,
        next_surface_id: u32,
        render_target: Option<SurfaceHandle>,
        depth_surface: Option<SurfaceHandle>,
        depth_lockable: bool,
        copy_rects_ok: bool,
        write_file_ok: bool,
        written_files: BTreeMap<String, Vec<u8>>,
        logs: Vec<String>,
        released_surfaces: Vec<u32>,

        // Keyboard
        kb_state_results: VecDeque<(i32, [u8; IGRAPH_NUM_KEYS])>,
        kb_acquire_results: VecDeque<i32>,
        kb_unacquired: usize,
        kb_released: usize,
        win_messages_processed: usize,
        key_name_result: i32,
        key_name_utf16: Vec<u16>,
        last_key_prop_header: Option<DiPropHeader>,

        // Mouse
        mouse_state_results: VecDeque<(i32, DiMouseState)>,
        mouse_acquired: usize,
        mouse_unacquired: usize,
        mouse_released: usize,

        // Window / cursor / gamma
        cursor_pos: Point,
        set_cursor_calls: Vec<Point>,
        window_rects: BTreeMap<u32, Rect>,
        metrics: BTreeMap<i32, i32>,
        last_gamma_flags: Option<u32>,
        gamma_ramp: Ls3dGammaRamp,
    }

    impl MockGraphHost {
        fn new() -> Self {
            let mut metrics = BTreeMap::new();
            metrics.insert(SM_CXFIXEDFRAME, 3);
            metrics.insert(SM_CYFIXEDFRAME, 3);
            metrics.insert(SM_CYCAPTION, 19);
            metrics.insert(SM_CYMENU, 18);
            Self {
                surfaces: BTreeMap::new(),
                next_surface_id: 10,
                render_target: None,
                depth_surface: None,
                depth_lockable: true,
                copy_rects_ok: true,
                write_file_ok: true,
                written_files: BTreeMap::new(),
                logs: Vec::new(),
                released_surfaces: Vec::new(),
                kb_state_results: VecDeque::new(),
                kb_acquire_results: VecDeque::new(),
                kb_unacquired: 0,
                kb_released: 0,
                win_messages_processed: 0,
                key_name_result: 0,
                key_name_utf16: Vec::new(),
                last_key_prop_header: None,
                mouse_state_results: VecDeque::new(),
                mouse_acquired: 0,
                mouse_unacquired: 0,
                mouse_released: 0,
                cursor_pos: Point::default(),
                set_cursor_calls: Vec::new(),
                window_rects: BTreeMap::new(),
                metrics,
                last_gamma_flags: None,
                gamma_ramp: Ls3dGammaRamp::default(),
            }
        }

        fn insert_surface(&mut self, id: u32, desc: SurfaceDesc, locked: LockedSurface) {
            self.surfaces.insert(id, (desc, locked));
        }
    }

    impl IGraphHost for MockGraphHost {
        fn get_render_target(&mut self) -> Option<SurfaceHandle> {
            self.render_target
        }

        fn get_surface_desc(&self, surface: SurfaceHandle) -> Option<SurfaceDesc> {
            self.surfaces.get(&surface.0).map(|(d, _)| *d)
        }

        fn create_image_surface(
            &mut self,
            width: u32,
            height: u32,
            format: D3DFormat,
        ) -> Option<SurfaceHandle> {
            let id = self.next_surface_id;
            self.next_surface_id += 1;
            let desc = SurfaceDesc {
                width,
                height,
                format,
                size: 0,
            };
            self.surfaces
                .insert(id, (desc, LockedSurface::default()));
            Some(SurfaceHandle(id))
        }

        fn copy_rects(&mut self, params: CopyRectsParams) -> bool {
            if !self.copy_rects_ok {
                return false;
            }
            let src_data = self.surfaces.get(&params.src.0).cloned();
            let Some((_, src_locked)) = src_data else {
                return false;
            };
            if let Some((_, dst_locked)) = self.surfaces.get_mut(&params.dst.0) {
                *dst_locked = src_locked;
            }
            true
        }

        fn lock_surface(
            &mut self,
            surface: SurfaceHandle,
            _rect: Option<Rect>,
            _flags: u32,
        ) -> Option<LockedSurface> {
            if self.depth_surface == Some(surface) && !self.depth_lockable {
                return None;
            }
            self.surfaces.get(&surface.0).map(|(_, l)| l.clone())
        }

        fn unlock_surface(&mut self, _surface: SurfaceHandle) {}

        fn release_surface(&mut self, surface: SurfaceHandle) {
            self.released_surfaces.push(surface.0);
        }

        fn get_depth_stencil_surface(&mut self) -> Option<SurfaceHandle> {
            self.depth_surface
        }

        fn set_gamma_ramp(&mut self, flags: u32, ramp: &Ls3dGammaRamp) {
            self.last_gamma_flags = Some(flags);
            self.gamma_ramp = ramp.clone();
        }

        fn get_gamma_ramp(&mut self, ramp: &mut Ls3dGammaRamp) {
            *ramp = self.gamma_ramp.clone();
        }

        fn write_file(&mut self, path: &str, data: &[u8]) -> bool {
            if !self.write_file_ok {
                return false;
            }
            self.written_files.insert(path.to_string(), data.to_vec());
            true
        }

        fn current_date_time(&self) -> (String, String) {
            ("08/28/02".to_string(), "12:34:56".to_string())
        }

        fn log_message(&mut self, msg: &str) {
            self.logs.push(msg.to_string());
        }

        fn kb_get_device_state(&mut self, out: &mut [u8; IGRAPH_NUM_KEYS]) -> i32 {
            if let Some((hr, state)) = self.kb_state_results.pop_front() {
                if hr >= 0 {
                    *out = state;
                }
                hr
            } else {
                0
            }
        }

        fn kb_acquire(&mut self) -> i32 {
            self.kb_acquire_results.pop_front().unwrap_or(0)
        }

        fn kb_unacquire(&mut self) {
            self.kb_unacquired += 1;
        }

        fn kb_release(&mut self) {
            self.kb_released += 1;
        }

        fn kb_get_property_key_name(&mut self, prop: &mut DiPropString) -> i32 {
            self.last_key_prop_header = Some(prop.diph);
            if self.key_name_result == 0 {
                for (dst, &src) in prop.wsz.iter_mut().zip(self.key_name_utf16.iter()) {
                    *dst = src;
                }
            }
            self.key_name_result
        }

        fn process_win_messages(&mut self) {
            self.win_messages_processed += 1;
        }

        fn mouse_get_device_state(&mut self, out: &mut DiMouseState) -> i32 {
            if let Some((hr, state)) = self.mouse_state_results.pop_front() {
                if hr >= 0 {
                    *out = state;
                }
                hr
            } else {
                0
            }
        }

        fn mouse_acquire(&mut self) -> i32 {
            self.mouse_acquired += 1;
            0
        }

        fn mouse_unacquire(&mut self) {
            self.mouse_unacquired += 1;
        }

        fn mouse_release(&mut self) {
            self.mouse_released += 1;
        }

        fn get_cursor_pos(&mut self) -> Point {
            self.cursor_pos
        }

        fn set_cursor_pos(&mut self, x: i32, y: i32) {
            self.cursor_pos = Point { x, y };
            self.set_cursor_calls.push(Point { x, y });
        }

        fn get_window_rect(&mut self, hwnd: WindowHandle) -> Rect {
            self.window_rects.get(&hwnd.0).copied().unwrap_or_default()
        }

        fn get_system_metrics(&mut self, index: i32) -> i32 {
            self.metrics.get(&index).copied().unwrap_or(0)
        }
    }

    // ------------------------------------------------------------------------
    // Mock IShowHost
    // ------------------------------------------------------------------------

    struct MockShowHost {
        sound_init: bool,
        dta_open_handle: i32,
        vorbis_info: Option<VorbisInfo>,
        ogg_pcm: Vec<u8>,
        ogg_cursor: usize,
        ov_seek_result: i32,
        ov_seek_seconds: Vec<f64>,
        ov_tell_seconds: f64,
        ov_cleared: usize,

        ds_create_ok: bool,
        ds_notify_ok: bool,
        ds_buffer: Vec<u8>,
        ds_play_pos: u32,
        ds_desc: Option<DsBufferDesc>,
        ds_notify_positions: Vec<DsbPositionNotify>,
        ds_play_calls: Vec<u32>,
        ds_stop_calls: usize,
        ds_set_pos_calls: Vec<u32>,
        ds_volume: Option<i32>,
        ogg_wait_queue: VecDeque<u32>,
        sleep_calls: usize,
        thread_terminated: usize,
        event_closed: usize,

        bink_open_result: Option<BinkInfo>,
        bink_use_ds_calls: usize,
        bink_goto_calls: Vec<(u32, i32)>,
        bink_volume: Option<(u32, i32)>,
        bink_closed: usize,

        dshow_create_ok: bool,
        dshow_render_hr: i32,
        dshow_tr_hr: i32,
        dshow_render_files: Vec<String>,
        dshow_tr_files: Vec<String>,
        dshow_events: VecDeque<DirectShowEvent>,
        dshow_freed_events: Vec<i32>,
        dshow_stop_calls: usize,
        dshow_seek_pos: i64,
        dshow_seek_calls: Vec<(i64, u32, u32)>,
        dshow_audio_volume: Option<i32>,

        client_rect: Rect,
        region_format: D3DFormat,
        next_tex_id: u32,
        filled_textures: Vec<(TextureHandle, u32)>,
        released_textures: Vec<TextureHandle>,
        logs: Vec<String>,
    }

    impl MockShowHost {
        fn new() -> Self {
            Self {
                sound_init: true,
                dta_open_handle: 7,
                vorbis_info: Some(VorbisInfo {
                    channels: 2,
                    rate: 44_100,
                }),
                ogg_pcm: vec![0x5a; 32],
                ogg_cursor: 0,
                ov_seek_result: 0,
                ov_seek_seconds: Vec::new(),
                ov_tell_seconds: 0.0,
                ov_cleared: 0,
                ds_create_ok: true,
                ds_notify_ok: true,
                ds_buffer: vec![0u8; 64],
                ds_play_pos: 0,
                ds_desc: None,
                ds_notify_positions: Vec::new(),
                ds_play_calls: Vec::new(),
                ds_stop_calls: 0,
                ds_set_pos_calls: Vec::new(),
                ds_volume: None,
                ogg_wait_queue: VecDeque::new(),
                sleep_calls: 0,
                thread_terminated: 0,
                event_closed: 0,
                bink_open_result: None,
                bink_use_ds_calls: 0,
                bink_goto_calls: Vec::new(),
                bink_volume: None,
                bink_closed: 0,
                dshow_create_ok: true,
                dshow_render_hr: S_OK,
                dshow_tr_hr: S_OK,
                dshow_render_files: Vec::new(),
                dshow_tr_files: Vec::new(),
                dshow_events: VecDeque::new(),
                dshow_freed_events: Vec::new(),
                dshow_stop_calls: 0,
                dshow_seek_pos: 0,
                dshow_seek_calls: Vec::new(),
                dshow_audio_volume: None,
                client_rect: Rect {
                    left: 0,
                    top: 0,
                    right: 640,
                    bottom: 480,
                },
                region_format: D3DFormat::A8R8G8B8,
                next_tex_id: 1,
                filled_textures: Vec::new(),
                released_textures: Vec::new(),
                logs: Vec::new(),
            }
        }
    }

    impl IShowHost for MockShowHost {
        fn sound_driver_is_init(&self) -> bool {
            self.sound_init
        }

        fn dta_open(&mut self, _name: &str, _write: bool) -> i32 {
            self.dta_open_handle
        }

        fn ov_open_callbacks(&mut self, _dta_handle: i32) -> Option<VorbisInfo> {
            self.vorbis_info
        }

        fn ov_clear(&mut self) {
            self.ov_cleared += 1;
        }

        fn ov_read(&mut self, out: &mut [u8]) -> i32 {
            if self.ogg_cursor >= self.ogg_pcm.len() {
                return 0;
            }
            let avail = self.ogg_pcm.len() - self.ogg_cursor;
            let n = out.len().min(avail);
            out[..n].copy_from_slice(&self.ogg_pcm[self.ogg_cursor..self.ogg_cursor + n]);
            self.ogg_cursor += n;
            n as i32
        }

        fn ov_time_seek(&mut self, seconds: f64) -> i32 {
            self.ov_seek_seconds.push(seconds);
            if self.ov_seek_result == 0 {
                self.ogg_cursor = 0;
            }
            self.ov_seek_result
        }

        fn ov_time_tell(&self) -> f64 {
            self.ov_tell_seconds
        }

        fn ds_create_buffer(&mut self, desc: &DsBufferDesc) -> bool {
            if !self.ds_create_ok {
                return false;
            }
            self.ds_desc = Some(*desc);
            true
        }

        fn ds_lock_and_write(&mut self, offset: u32, _bytes: u32, entire: bool, data: &[u8]) -> bool {
            let start = if entire { 0 } else { offset as usize };
            let end = start.saturating_add(data.len()).min(self.ds_buffer.len());
            if start <= end {
                let copy_len = end - start;
                self.ds_buffer[start..end].copy_from_slice(&data[..copy_len]);
            }
            true
        }

        fn ds_get_buffer_size(&self) -> usize {
            self.ds_buffer.len()
        }

        fn ds_get_current_position(&self) -> Option<u32> {
            Some(self.ds_play_pos)
        }

        fn ds_set_current_position(&mut self, pos: u32) {
            self.ds_play_pos = pos;
            self.ds_set_pos_calls.push(pos);
        }

        fn ds_play(&mut self, flags: u32) {
            self.ds_play_calls.push(flags);
        }

        fn ds_stop(&mut self) {
            self.ds_stop_calls += 1;
        }

        fn ds_set_volume(&mut self, db: i32) {
            self.ds_volume = Some(db);
        }

        fn ds_set_notification_positions(&mut self, positions: &[DsbPositionNotify]) -> bool {
            if !self.ds_notify_ok {
                return false;
            }
            self.ds_notify_positions = positions.to_vec();
            true
        }

        fn create_event(&mut self) -> u32 {
            101
        }

        fn close_event(&mut self, _handle: u32) {
            self.event_closed += 1;
        }

        fn spawn_ogg_thread(&mut self) -> u32 {
            202
        }

        fn terminate_ogg_thread(&mut self, _thread_id: u32) {
            self.thread_terminated += 1;
        }

        fn wait_ogg_event(&mut self, _event_handle: u32) -> Option<u32> {
            self.ogg_wait_queue.pop_front()
        }

        fn sleep_zero(&mut self) {
            self.sleep_calls += 1;
        }

        fn bink_sound_use_direct_sound(&mut self) {
            self.bink_use_ds_calls += 1;
        }

        fn bink_open(&mut self, _name: &str, _flags: u32) -> Option<BinkInfo> {
            self.bink_open_result
        }

        fn bink_close(&mut self) {
            self.bink_closed += 1;
        }

        fn bink_goto(&mut self, frame: u32, flags: i32) {
            self.bink_goto_calls.push((frame, flags));
        }

        fn bink_set_volume(&mut self, track_id: u32, volume: i32) {
            self.bink_volume = Some((track_id, volume));
        }

        fn dshow_create_graph_builder(&mut self) -> bool {
            self.dshow_create_ok
        }

        fn dshow_render_file(&mut self, name: &str) -> i32 {
            self.dshow_render_files.push(name.to_string());
            self.dshow_render_hr
        }

        fn dshow_create_texture_renderer(&mut self, name: &str) -> i32 {
            self.dshow_tr_files.push(name.to_string());
            self.dshow_tr_hr
        }

        fn dshow_media_event_get(&mut self) -> Option<DirectShowEvent> {
            self.dshow_events.pop_front()
        }

        fn dshow_media_event_free(&mut self, ev: DirectShowEvent) {
            self.dshow_freed_events.push(ev.code);
        }

        fn dshow_media_control_stop(&mut self) {
            self.dshow_stop_calls += 1;
        }

        fn dshow_media_seeking_set_positions(
            &mut self,
            current: i64,
            current_flags: u32,
            stop_flags: u32,
        ) {
            self.dshow_seek_pos = current;
            self.dshow_seek_calls.push((current, current_flags, stop_flags));
        }

        fn dshow_media_seeking_get_position(&self) -> i64 {
            self.dshow_seek_pos
        }

        fn dshow_basic_audio_put_volume(&mut self, db: i32) {
            self.dshow_audio_volume = Some(db);
        }

        fn get_client_rect(&self, _use_child: bool) -> Rect {
            self.client_rect
        }

        fn create_region_texture(&mut self, _flags: u32, sx: u32, sy: u32) -> CreatedRegionTexture {
            let id = self.next_tex_id;
            self.next_tex_id += 1;
            CreatedRegionTexture {
                handle: TextureHandle(id),
                width: sx.next_power_of_two(),
                height: sy.next_power_of_two(),
                format: self.region_format,
            }
        }

        fn fill_region_texture(&mut self, handle: TextureHandle, color: u32) {
            self.filled_textures.push((handle, color));
        }

        fn release_region_texture(&mut self, handle: TextureHandle) {
            self.released_textures.push(handle);
        }

        fn log_message(&mut self, msg: &str) {
            self.logs.push(msg.to_string());
        }
    }

    // ------------------------------------------------------------------------
    // Tests for IGraph.cpp Part B (21 functions)
    // ------------------------------------------------------------------------

    #[test]
    fn test_save_shot_tga_32bit_and_r5g6b5_conversion() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();

        // 2x2 R5G6B5 image: row 0 = [0xF800 (red), 0x07E0 (green)], row 1 = [0x001F (blue), 0xFFFF (white)]
        let mut bytes = Vec::new();
        for p in [0xf800u16, 0x07e0, 0x001f, 0xffff] {
            bytes.extend_from_slice(&p.to_le_bytes());
        }
        host.render_target = Some(SurfaceHandle(1));
        host.insert_surface(
            1,
            SurfaceDesc {
                width: 2,
                height: 2,
                format: D3DFormat::R5G6B5,
                size: 8,
            },
            LockedSurface { pitch: 4, bytes },
        );

        assert!(graph.save_shot("shot.bmp", None, 0, None, &mut host));
        // Warning logged because extension is not .tga/.TGA
        assert_eq!(host.logs.len(), 1);
        assert!(host.logs[0].contains("File extension isn't .TGA"));

        let data = host.written_files.get("shot.bmp").cloned().unwrap_or_default();
        assert_eq!(data.len(), TGA_HEADER_SIZE + 8);
        assert_eq!(data[2], TGA_TYPE_TRUECOLOR);
        assert_eq!(data[16], 16);
        // Bottom row first (row 1): 0x001F -> 0x001F, 0xFFFF -> 0x7FFF
        assert_eq!(read_u16_le(&data, TGA_HEADER_SIZE), 0x001f);
        assert_eq!(read_u16_le(&data, TGA_HEADER_SIZE + 2), 0x7fff);
        // Top row second (row 0): 0xF800 -> 0x7C00, 0x07E0 -> 0x03E0
        assert_eq!(read_u16_le(&data, TGA_HEADER_SIZE + 4), 0x7c00);
        assert_eq!(read_u16_le(&data, TGA_HEADER_SIZE + 6), 0x03e0);
        assert!(host.released_surfaces.contains(&1));
    }

    #[test]
    fn test_save_shot_memory_24bit_and_depth() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();

        // 2x2 A8R8G8B8 color (BGRA bytes) + 16-bit depth
        let color_bytes = vec![
            1, 2, 3, 255, 4, 5, 6, 255, // row 0
            7, 8, 9, 255, 10, 11, 12, 255, // row 1
        ];
        let mut depth_bytes = Vec::new();
        for d in [100u16, 200, 300, 400] {
            depth_bytes.extend_from_slice(&d.to_le_bytes());
        }
        host.render_target = Some(SurfaceHandle(1));
        host.depth_surface = Some(SurfaceHandle(2));
        host.insert_surface(
            1,
            SurfaceDesc {
                width: 2,
                height: 2,
                format: D3DFormat::A8R8G8B8,
                size: 16,
            },
            LockedSurface {
                pitch: 8,
                bytes: color_bytes,
            },
        );
        host.insert_surface(
            2,
            SurfaceDesc {
                width: 2,
                height: 2,
                format: D3DFormat::D16,
                size: 8,
            },
            LockedSurface {
                pitch: 4,
                bytes: depth_bytes,
            },
        );

        let mut target = SaveShotTarget {
            color_memory: Vec::new(),
            depth_memory: Some(Vec::new()),
        };
        assert!(graph.save_shot(
            "",
            None,
            SAVESHOT_MEMORY | SAVESHOT_24BIT | SAVESHOT_DEPTH,
            Some(&mut target),
            &mut host
        ));
        // Bottom-up 24-bit BGR
        assert_eq!(
            target.color_memory,
            vec![7, 8, 9, 10, 11, 12, 1, 2, 3, 4, 5, 6]
        );
        let z = target.depth_memory.unwrap_or_default();
        assert_eq!(read_u16_le(&z, 0), 300);
        assert_eq!(read_u16_le(&z, 2), 400);
        assert_eq!(read_u16_le(&z, 4), 100);
        assert_eq!(read_u16_le(&z, 6), 200);

        // Unlockable z-buffer fails
        host.depth_lockable = false;
        let mut target2 = SaveShotTarget {
            color_memory: Vec::new(),
            depth_memory: Some(Vec::new()),
        };
        assert!(!graph.save_shot(
            "",
            None,
            SAVESHOT_MEMORY | SAVESHOT_DEPTH,
            Some(&mut target2),
            &mut host
        ));
    }

    #[test]
    fn test_save_shot_rla_depth_and_wbuffer() {
        let mut graph = IGraphPartB::new();
        graph.init_desc.width = 4;
        graph.init_desc.height = 1;
        graph.wbuffer_enabled = true;
        let mut host = MockGraphHost::new();

        let color_bytes = vec![
            0x10, 0x20, 0x30, 0xff, // px 0
            0x10, 0x20, 0x30, 0xff, // px 1
            0x10, 0x20, 0x30, 0xff, // px 2 (run of 3 identical pixels!)
            0x40, 0x50, 0x60, 0xff, // px 3
        ];
        let mut depth_bytes = Vec::new();
        for d in [0u16, 32767, 32767, 32767] {
            depth_bytes.extend_from_slice(&d.to_le_bytes());
        }
        host.render_target = Some(SurfaceHandle(1));
        host.depth_surface = Some(SurfaceHandle(2));
        host.insert_surface(
            1,
            SurfaceDesc {
                width: 4,
                height: 1,
                format: D3DFormat::A8R8G8B8,
                size: 16,
            },
            LockedSurface {
                pitch: 16,
                bytes: color_bytes,
            },
        );
        host.insert_surface(
            2,
            SurfaceDesc {
                width: 4,
                height: 1,
                format: D3DFormat::D16,
                size: 8,
            },
            LockedSurface {
                pitch: 8,
                bytes: depth_bytes,
            },
        );

        assert!(graph.save_shot("frame01.tga", None, SAVESHOT_DEPTH, None, &mut host));
        let rla = host
            .written_files
            .get("frame01.rla")
            .cloned()
            .unwrap_or_default();
        assert!(rla.len() > RLA_HEADER_SIZE + 4);
        // Header revision = -2 (0xfffe big-endian => 0xff, 0xfe)
        assert_eq!(&rla[26..28], &[0xff, 0xfe]);
        // First scanline offset points right after header + 1 offset entry (744)
        let first_off = int_l2b_endian(read_u32_le(&rla, RLA_HEADER_SIZE) as i32);
        assert_eq!(first_off, (RLA_HEADER_SIZE + 4) as i32);
    }

    #[test]
    fn test_keyboard_init_close_update_reacquire_and_debug_keys() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();

        assert!(!graph.is_keyboard_init());
        assert_eq!(
            graph.update_keyboard_data(&mut host),
            Ls3dResult::ErrNotInitialized
        );

        graph.has_di_keyboard = true;
        graph.keyboard_init_ok = true;
        assert!(graph.is_keyboard_init());

        // First call loses input twice, processes win messages, then succeeds on retry
        host.kb_state_results
            .push_back((DIERR_INPUTLOST, [0; IGRAPH_NUM_KEYS]));
        host.kb_acquire_results.push_back(DIERR_INPUTLOST);
        host.kb_acquire_results.push_back(DIERR_INPUTLOST);
        host.kb_acquire_results.push_back(S_OK);
        let mut recovered = [0u8; IGRAPH_NUM_KEYS];
        recovered[0x1e] = 0x80; // DIK_A
        host.kb_state_results.push_back((S_OK, recovered));

        assert_eq!(graph.update_keyboard_data(&mut host), Ls3dResult::Ok);
        assert_eq!(host.win_messages_processed, 2);
        assert_eq!(graph.keyboard_data[0x1e], 0x80);

        // Ctrl+Alt+Shift+F12 & F11 toggle show_fps / f11_toggle on rising edge only
        let mut combo = [0u8; IGRAPH_NUM_KEYS];
        combo[DIK_LCONTROL] = 0x80;
        combo[DIK_LSHIFT] = 0x80;
        combo[DIK_LMENU] = 0x80;
        combo[DIK_F12] = 0x80;
        combo[DIK_F11] = 0x80;
        host.kb_state_results.push_back((S_OK, combo));
        host.kb_state_results.push_back((S_OK, combo)); // held down -> no second toggle

        assert_eq!(graph.update_keyboard_data(&mut host), Ls3dResult::Ok);
        assert!(graph.show_fps);
        assert!(graph.f11_toggle);

        assert_eq!(graph.update_keyboard_data(&mut host), Ls3dResult::Ok);
        assert!(graph.show_fps);
        assert!(graph.f11_toggle);

        // IGRAPH_NO_DEBUG_KEYS blocks toggles
        graph.init_desc.flags |= IGRAPH_NO_DEBUG_KEYS;
        graph.keyboard_data[DIK_F12] = 0;
        host.kb_state_results.push_back((S_OK, combo));
        assert_eq!(graph.update_keyboard_data(&mut host), Ls3dResult::Ok);
        assert!(graph.show_fps);

        graph.keyboard_close(&mut host);
        assert!(!graph.is_keyboard_init());
        assert!(!graph.has_di_keyboard);
        assert_eq!(host.kb_unacquired, 1);
        assert_eq!(host.kb_released, 1);
    }

    #[test]
    fn test_get_key_name() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();

        assert_eq!(graph.get_key_name(0x1e, &mut host), None);

        graph.has_di_keyboard = true;
        host.key_name_utf16 = vec![b'E' as u16, b's' as u16, b'c' as u16, 0];
        let name = graph.get_key_name(0x01, &mut host);
        assert_eq!(name, Some([b'E' as u16, b's' as u16, b'c' as u16].as_slice()));
        assert_eq!(
            host.last_key_prop_header,
            Some(DiPropHeader {
                dw_size: DIPROPSTRING_SIZE,
                dw_header_size: DIPROPHEADER_SIZE,
                dw_obj: 0x01,
                dw_how: DIPH_BYOFFSET,
            })
        );

        host.key_name_result = E_FAIL;
        assert_eq!(graph.get_key_name(0x01, &mut host), None);
    }

    #[test]
    fn test_mouse_lifecycle_update_axes_and_buttons() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();

        assert!(!graph.is_mouse_init());
        assert_eq!(
            graph.update_mouse_data(&mut host),
            Ls3dResult::ErrNotInitialized
        );

        graph.has_di_mouse = true;
        graph.mouse_init_ok = true;
        graph.mouse_mode = MOUSEMODE_EXCLUSIVE;
        graph.mouse_caps.dw_axes = 2; // no wheel -> l_z clamped to 0
        graph.left_handed_mouse = true;
        assert!(graph.is_mouse_init());

        host.mouse_state_results.push_back((
            S_OK,
            DiMouseState {
                l_x: 12,
                l_y: -7,
                l_z: 120,
                rgb_buttons: [0x80, 0x00, 0x80, 0x00],
            },
        ));
        assert_eq!(graph.update_mouse_data(&mut host), Ls3dResult::Ok);
        assert_eq!(graph.mouse_rx(), 12);
        assert_eq!(graph.mouse_ry(), -7);
        assert_eq!(graph.mouse_rz(), 0);
        assert_eq!(graph.mouse_x(), 12);
        assert_eq!(graph.mouse_y(), -7);
        // Left-handed swapped button 0 and button 1 -> RIGHT + MIDDLE
        assert_eq!(graph.get_mouse_buttons(), MBUT_RIGHT | MBUT_MIDDLE);

        // 3-axis mouse preserves wheel and fails gracefully when acquire retry fails
        graph.mouse_caps.dw_axes = 3;
        graph.left_handed_mouse = false;
        host.mouse_state_results.push_back((
            S_OK,
            DiMouseState {
                l_x: 3,
                l_y: 4,
                l_z: -120,
                rgb_buttons: [0x80, 0x80, 0x00, 0x00],
            },
        ));
        assert_eq!(graph.update_mouse_data(&mut host), Ls3dResult::Ok);
        assert_eq!(graph.mouse_rz(), -120);
        assert_eq!(graph.get_mouse_buttons(), MBUT_LEFT | MBUT_RIGHT);

        host.mouse_state_results
            .push_back((E_FAIL, DiMouseState::default()));
        host.mouse_state_results
            .push_back((E_FAIL, DiMouseState::default()));
        assert_eq!(graph.update_mouse_data(&mut host), Ls3dResult::ErrGeneric);
        assert_eq!(host.mouse_acquired, 1);
        assert_eq!(graph.mouse_rx(), 0);

        graph.mouse_close(&mut host);
        assert!(!graph.is_mouse_init());
        assert_eq!(graph.mouse_mode, MOUSEMODE_NONE);
        assert_eq!(host.mouse_unacquired, 1);
        assert_eq!(host.mouse_released, 1);
    }

    #[test]
    fn test_set_mouse_pos_windowed_child_and_fullscreen() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();
        graph.main_hwnd = WindowHandle(1);
        graph.child_hwnd = WindowHandle(2);
        host.window_rects.insert(
            1,
            Rect {
                left: 100,
                top: 200,
                right: 740,
                bottom: 680,
            },
        );
        host.window_rects.insert(
            2,
            Rect {
                left: 50,
                top: 60,
                right: 370,
                bottom: 300,
            },
        );

        // Windowed with menu in cursor mode
        graph.init_desc.flags = IGRAPH_MENU;
        graph.mouse_mode = MOUSEMODE_CURSOR;
        graph.set_mouse_pos(10, 20, &mut host);
        // x = 10 + 100 + 3 (frame_x) = 113
        // y = 20 + 200 + 18 (menu) + 19 (caption) + 3 (frame_y) = 260
        assert_eq!(graph.mouse_x(), 113);
        assert_eq!(graph.mouse_y(), 260);
        assert_eq!(host.set_cursor_calls, vec![Point { x: 113, y: 260 }]);

        // Child window mode
        graph.init_desc.flags = IGRAPH_CHILD_WINDOW;
        graph.set_mouse_pos(5, 6, &mut host);
        assert_eq!(graph.mouse_x(), 55);
        assert_eq!(graph.mouse_y(), 66);

        // Fullscreen mode (no offset, exclusive does not call SetCursorPos)
        graph.init_desc.flags = IGRAPH_FULLSCREEN;
        graph.mouse_mode = MOUSEMODE_EXCLUSIVE;
        let prev_calls = host.set_cursor_calls.len();
        graph.set_mouse_pos(320, 240, &mut host);
        assert_eq!(graph.mouse_x(), 320);
        assert_eq!(graph.mouse_y(), 240);
        assert_eq!(host.set_cursor_calls.len(), prev_calls);
    }

    #[test]
    fn test_cached_and_uncached_texture_accessors() {
        let mut graph = IGraphPartB::new();
        graph.cached_textures = vec![TextureHandle(1), TextureHandle(2)];
        graph.uncached_textures = vec![TextureHandle(99)];

        assert_eq!(graph.get_cached_texture_cnt(), 2);
        assert_eq!(
            graph.get_cached_textures(),
            &[TextureHandle(1), TextureHandle(2)]
        );
        assert_eq!(graph.get_uncached_texture_cnt(), 1);
        assert_eq!(graph.get_uncached_textures(), &[TextureHandle(99)]);
    }

    #[test]
    fn test_gamma_ramp_set_get_and_gamma8_widening() {
        let mut graph = IGraphPartB::new();
        let mut host = MockGraphHost::new();
        let mut ramp = Ls3dGammaRamp::default();
        ramp.red[1] = 0x00ab;
        ramp.green[1] = 0x00cd;
        ramp.blue[1] = 0x00ef;

        // Without HWCAPS_GAMMA both fail
        assert!(!graph.set_gamma_ramp(&ramp, 1, &mut host));
        assert!(!graph.get_gamma_ramp(&mut ramp, &mut host));

        graph.hardware_caps = HWCAPS_GAMMA;
        assert!(graph.set_gamma_ramp(&ramp, 42, &mut host));
        assert_eq!(host.last_gamma_flags, Some(D3DSGR_CALIBRATE));
        assert!(graph.set_gamma_ramp(&ramp, 0, &mut host));
        assert_eq!(host.last_gamma_flags, Some(D3DSGR_NO_CALIBRATION));

        // With HWCAPS_GAMMA8 each entry is widened by `v |= v << 8`
        graph.hardware_caps = HWCAPS_GAMMA | HWCAPS_GAMMA8;
        let mut read_back = Ls3dGammaRamp::default();
        assert!(graph.get_gamma_ramp(&mut read_back, &mut host));
        assert_eq!(read_back.red[1], 0xabab);
        assert_eq!(read_back.green[1], 0xcdcd);
        assert_eq!(read_back.blue[1], 0xefef);
    }

    // ------------------------------------------------------------------------
    // Tests for IShow.cpp (7 functions) & IShowAC3.cpp (1 function)
    // ------------------------------------------------------------------------

    #[test]
    fn test_ishow_open_ogg_bik_avi_dshow_and_errors() {
        let mut show = IShowRuntime::new();
        let mut host = MockShowHost::new();

        // 1. Ogg fails when sound driver not initialized
        host.sound_init = false;
        assert_eq!(
            show.open("music/theme.ogg", 0, &mut host),
            Ls3dResult::ErrNotInitialized
        );

        // 2. Ogg succeeds with 11 notification offsets and PCM format
        host.sound_init = true;
        assert_eq!(show.open("music/theme.OGG", 0, &mut host), Ls3dResult::Ok);
        assert!(show.init);
        assert_ne!(show.flags & ISHOW_OGG, 0);
        assert_ne!(show.flags & ISHOW_FILLED, 0);
        assert_eq!(host.ds_notify_positions.len(), OGG_NOTIFY_COUNT);
        assert_eq!(host.ds_notify_positions[0].offset, (OGG_NOTIFY_SIZE - 1) as u32);
        assert_eq!(
            host.ds_notify_positions[OGG_NOTIFY_COUNT - 1].offset,
            (OGG_BUFFER_SIZE - 1) as u32
        );
        let desc = host.ds_desc.unwrap_or_default();
        assert_eq!(desc.format.format_tag, WAVE_FORMAT_PCM);
        assert_eq!(desc.format.channels, 2);
        assert_eq!(desc.format.samples_per_sec, 44_100);
        assert_eq!(desc.format.block_align, 4);
        assert_eq!(desc.format.avg_bytes_per_sec, 176_400);
        assert_eq!(host.ds_set_pos_calls, vec![0]);
        assert_eq!(host.ds_volume, Some(0));

        // 3. Bink video open creates tiled regions and hooks DirectSound
        host.bink_open_result = Some(BinkInfo {
            width: 320,
            height: 240,
            frames: 100,
            frame_num: 1,
            file_frame_rate: 25_000,
            file_frame_rate_div: 1_000,
        });
        assert_eq!(
            show.open("intro.bik", ISHOW_TRUECOLOR, &mut host),
            Ls3dResult::Ok
        );
        assert_eq!(host.thread_terminated, 1);
        assert_eq!(host.event_closed, 1);
        assert_eq!(host.ov_cleared, 1);
        assert_eq!(host.bink_use_ds_calls, 1);
        assert_eq!(show.regions.len(), 2); // 320x240 with max_texture 256x256 -> 256x240 + 64x240
        assert_eq!(host.filled_textures.len(), 2);
        assert_eq!(host.bink_volume, Some((0, 32768)));

        // 4. AVI goes through m_CreateCTextureRenderer, MPG goes through RenderFile
        assert_eq!(show.open("cutscene.avi", 0, &mut host), Ls3dResult::Ok);
        assert_eq!(host.bink_closed, 1);
        assert_eq!(host.released_textures.len(), 2);
        assert_eq!(host.dshow_tr_files, vec!["cutscene.avi".to_string()]);
        assert_eq!(host.dshow_audio_volume, Some(0));
        assert_eq!(show.open("credits.mpg", 0, &mut host), Ls3dResult::Ok);
        assert_eq!(host.dshow_render_files, vec!["credits.mpg".to_string()]);

        // 5. Missing Bink returns ErrNoFile and logs error
        host.bink_open_result = None;
        assert_eq!(show.open("missing.bik", 0, &mut host), Ls3dResult::ErrNoFile);
        assert!(host.logs.iter().any(|l| l.contains("missing.bik")));
    }

    #[test]
    fn test_ogg_thread_proc_wrap_and_eof_autostop() {
        let mut show = IShowRuntime::new();
        let mut host = MockShowHost::new();
        host.ds_buffer = vec![0u8; 64];
        host.ogg_pcm = vec![0x77; 16];
        show.init = true;
        show.flags = ISHOW_OGG | ISHOW_PLAYING | ISHOW_FILLED;
        show.buffer_size = 64;
        show.write_pos = 48;
        show.event_handle = 101;
        host.ds_play_pos = 16; // play < write_pos -> wrap refill [48..64] then [0..16]

        // Non-WAIT_OBJECT_0 is ignored, WAIT_OBJECT_0 refills and increments notify_count
        host.ogg_wait_queue.push_back(1);
        host.ogg_wait_queue.push_back(WAIT_OBJECT_0);
        assert_eq!(ogg_thread_proc(&mut show, &mut host), 0);
        assert_eq!(show.notify_count, 1);
        assert_eq!(show.write_pos, 16);
        assert_ne!(show.flags & ISHOW_EOF, 0);
        assert_eq!(host.ds_buffer[48], 0x77);
        assert_eq!(host.ds_buffer[0], 0x00); // silence after EOF

        // Once notify_count reaches OGG_NOTIFY_COUNT with ISHOW_EOF, stream stops automatically
        show.notify_count = OGG_NOTIFY_COUNT as i32;
        host.ogg_wait_queue.push_back(WAIT_OBJECT_0);
        assert_eq!(ogg_thread_proc(&mut show, &mut host), 0);
        assert_eq!(host.ds_stop_calls, 1);
        assert_eq!(show.notify_count, 0);
        assert_eq!(show.flags & (ISHOW_EOF | ISHOW_PLAYING | ISHOW_FILLED), 0);
        assert_eq!(host.sleep_calls, 3);
    }

    #[test]
    fn test_ishow_get_event_bink_ogg_and_directshow() {
        let mut show = IShowRuntime::new();
        let mut host = MockShowHost::new();

        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_NONE);

        // Bink states
        show.init = true;
        show.bink = Some(BinkInfo::default());
        show.flags = ISHOW_PLAYING;
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_PLAYING);
        show.flags = ISHOW_PAUSED;
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_PAUSED);
        show.flags = 0;
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_STOPPED);

        // Ogg states
        show.bink = None;
        show.flags = ISHOW_OGG | ISHOW_PLAYING;
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_PLAYING);
        show.flags = ISHOW_OGG | ISHOW_PAUSED;
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_PAUSED);
        show.flags = ISHOW_OGG;
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_STOPPED);

        // DirectShow event polling
        show.flags = 0;
        host.dshow_events.push_back(DirectShowEvent {
            code: EC_PAUSED,
            param1: 0,
            param2: 0,
        });
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_PAUSED);
        assert_eq!(host.dshow_freed_events, vec![EC_PAUSED]);

        host.dshow_events.push_back(DirectShowEvent {
            code: EC_COMPLETE,
            param1: 0,
            param2: 0,
        });
        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_STOPPED);
        assert_eq!(host.dshow_stop_calls, 1);

        assert_eq!(show.get_event(&mut host), ISHOW_EVENT_PLAYING);
    }

    #[test]
    fn test_ishow_set_and_get_current_pos() {
        let mut show = IShowRuntime::new();
        let mut host = MockShowHost::new();

        assert_eq!(
            show.set_current_pos(500, &mut host),
            Ls3dResult::ErrNotInitialized
        );
        assert_eq!(
            show.get_current_pos(&host),
            Err(Ls3dResult::ErrNotInitialized)
        );

        // Bink (exact VC6 rate formula: 1000.0f32 * 0.001f32 == 1.0f32 exactly)
        show.init = true;
        show.bink = Some(BinkInfo {
            width: 320,
            height: 240,
            frames: 500,
            frame_num: 11,
            file_frame_rate: 1_000,
            file_frame_rate_div: 2,
        });
        assert_eq!(show.set_current_pos(250, &mut host), Ls3dResult::Ok);
        // (2 * 250) / (1000 * 0.001) = 500 / 1.0 = 500
        assert_eq!(host.bink_goto_calls, vec![(500, 0)]);
        // (1000 * 11 * 0.001) / 2 = 5.5 -> 5
        assert_eq!(show.get_current_pos(&host), Ok(5));

        // Ogg seek while playing resumes looping; seek while stopped sets ISHOW_PAUSED
        show.bink = None;
        show.flags = ISHOW_OGG | ISHOW_PLAYING | ISHOW_EOF;
        host.ogg_pcm = vec![0x11; 8192];
        assert_eq!(show.set_current_pos(1500, &mut host), Ls3dResult::Ok);
        assert_eq!(host.ds_stop_calls, 1);
        assert_eq!(host.ds_play_calls, vec![DSBPLAY_LOOPING]);
        assert_eq!(host.ov_seek_seconds.len(), 1);
        assert!((host.ov_seek_seconds[0] - 1.5).abs() < 1e-5);
        assert_eq!(show.flags & ISHOW_EOF, 0);
        assert_ne!(show.flags & ISHOW_FILLED, 0);
        host.ov_tell_seconds = 2.345;
        assert_eq!(show.get_current_pos(&host), Ok(2345));

        show.flags = ISHOW_OGG;
        assert_eq!(show.set_current_pos(0, &mut host), Ls3dResult::Ok);
        assert_ne!(show.flags & ISHOW_PAUSED, 0);

        host.ov_seek_result = -1;
        assert_eq!(show.set_current_pos(0, &mut host), Ls3dResult::ErrGeneric);

        // DirectShow 100ns units
        show.flags = 0;
        assert_eq!(show.set_current_pos(1234, &mut host), Ls3dResult::Ok);
        assert_eq!(host.dshow_seek_pos, 12_340_000);
        assert_eq!(
            host.dshow_seek_calls,
            vec![(
                12_340_000,
                AM_SEEKING_ABSOLUTE_POSITIONING,
                AM_SEEKING_NO_POSITIONING
            )]
        );
        assert_eq!(show.get_current_pos(&host), Ok(1234));
    }

    #[test]
    fn test_texture_renderer_check_media_type() {
        let tr = TextureRenderer::new();

        let bad_fmt = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB32,
            format_type: Guid::default(),
            video_info: VideoInfo::default(),
        };
        assert_eq!(
            tr.check_media_type(
                &bad_fmt,
                ISHOW_TRUECOLOR,
                D3DFormat::A8R8G8B8,
                D3DFormat::R5G6B5
            ),
            E_INVALIDARG
        );

        let rgb32 = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB32,
            format_type: FORMAT_VIDEO_INFO,
            video_info: VideoInfo::default(),
        };
        assert_eq!(
            tr.check_media_type(
                &rgb32,
                ISHOW_TRUECOLOR,
                D3DFormat::A8R8G8B8,
                D3DFormat::R5G6B5
            ),
            S_OK
        );
        // Without truecolor format, falls back to 16-bit R5G6B5
        assert_eq!(
            tr.check_media_type(&rgb32, ISHOW_TRUECOLOR, D3DFormat::Unknown, D3DFormat::R5G6B5),
            E_FAIL
        );

        let rgb565 = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB565,
            format_type: FORMAT_VIDEO_INFO,
            video_info: VideoInfo::default(),
        };
        assert_eq!(
            tr.check_media_type(&rgb565, 0, D3DFormat::A8R8G8B8, D3DFormat::R5G6B5),
            S_OK
        );

        let rgb555 = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB555,
            format_type: FORMAT_VIDEO_INFO,
            video_info: VideoInfo::default(),
        };
        assert_eq!(
            tr.check_media_type(&rgb555, 0, D3DFormat::A8R8G8B8, D3DFormat::X1R5G5B5),
            S_OK
        );
    }

    #[test]
    fn test_texture_renderer_set_media_type() {
        let mut tr = TextureRenderer::new();
        let mut show = IShowRuntime::new();
        let mut host = MockShowHost::new();

        // 32-bit with negative height (top-down DIB)
        let mt32 = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB32,
            format_type: FORMAT_VIDEO_INFO,
            video_info: VideoInfo {
                bmi_header: BitmapInfoHeader {
                    bi_width: 320,
                    bi_height: -240,
                    bi_bit_count: 32,
                },
            },
        };
        assert_eq!(tr.set_media_type(&mt32, &mut show, &mut host), S_OK);
        assert_eq!(tr.vid_width, 320);
        assert_eq!(tr.vid_height, 240);
        assert_eq!(tr.vid_pitch, 1280);
        assert_eq!(tr.texture_format, D3DFormat::A8R8G8B8);
        assert_eq!(show.regions.len(), 2);

        // Odd 16-bit width pads pitch to 4-byte boundary: 301 * 2 + 2 = 604
        show.regions.clear();
        host.region_format = D3DFormat::R5G6B5;
        let mt16_odd = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB565,
            format_type: FORMAT_VIDEO_INFO,
            video_info: VideoInfo {
                bmi_header: BitmapInfoHeader {
                    bi_width: 301,
                    bi_height: 100,
                    bi_bit_count: 16,
                },
            },
        };
        assert_eq!(tr.set_media_type(&mt16_odd, &mut show, &mut host), S_OK);
        assert_eq!(tr.vid_pitch, 604);

        // Even 16-bit width: 300 * 2 = 600
        show.regions.clear();
        let mt16_even = MediaType {
            major_type: MEDIATYPE_VIDEO,
            sub_type: MEDIASUBTYPE_RGB565,
            format_type: FORMAT_VIDEO_INFO,
            video_info: VideoInfo {
                bmi_header: BitmapInfoHeader {
                    bi_width: 300,
                    bi_height: 100,
                    bi_bit_count: 16,
                },
            },
        };
        assert_eq!(tr.set_media_type(&mt16_even, &mut show, &mut host), S_OK);
        assert_eq!(tr.vid_pitch, 600);

        // Unknown texture format returns -1
        show.regions.clear();
        host.region_format = D3DFormat::Unknown;
        assert_eq!(tr.set_media_type(&mt16_even, &mut show, &mut host), -1);
    }

    #[test]
    fn test_ac3_callback_fn() {
        let mut s0 = IShowRuntime::new();
        s0.stream = 5;
        let mut s1 = IShowRuntime::new();
        s1.stream = 9;
        let mut s2 = IShowRuntime::new();
        s2.stream = 5;
        let mut shows = [s0, s1, s2];

        // Non-ISND_STREAM_END event is ignored
        ac3_callback_fn(&mut shows, 5, 0);
        assert!(!shows[0].stream_done);
        assert!(!shows[1].stream_done);
        assert!(!shows[2].stream_done);

        // ISND_STREAM_END marks only matching stream IDs done
        ac3_callback_fn(&mut shows, 5, ISND_STREAM_END);
        assert!(shows[0].stream_done);
        assert!(!shows[1].stream_done);
        assert!(shows[2].stream_done);
    }
}
