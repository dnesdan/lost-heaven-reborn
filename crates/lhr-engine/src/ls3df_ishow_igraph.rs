#![forbid(unsafe_code)]
//! LS3DF IShow + IGraph + CTextureRenderer + Free helpers (LS3DF.dll) -- ported from mafia-re.
//!
//! Self-contained safe Rust behavioral port of the 33 assigned LS3DF.dll functions covering:
//! - Timing and CPU identification (`GetMSCount`, `IsCPUID`, `_cpuid`, `GetCPUSpeed`)
//! - Debug logging and error dispatch (`dbgPrintf`, `dbgPrintf1`, `dbgPrintGuid`, `ErrorHandler`)
//! - Graphics/input interface (`IGraph::IGraph`, `IGraph::~IGraph`, `IGraph::CreateIShow`,
//!   `IGraph::CreateITexture(void)`, `IGraph::DrawIndexedPrimitiveList`, `WindowProc`,
//!   `ResetDevice`, `IGraph::KeyboardInit`, `IGraph::MouseInit`)
//! - Video/audio playback and texture renderer (`IShow::IShow`, `IShow::~IShow`, `IShow::Release`,
//!   `IShow::m_FillBuffer`, `CopyFrameToAllTextures`, `CreateRegions`, `IShow::Close`,
//!   `IShow::Play`, `IShow::Stop`, `IShow::Pause`, `IShow::ProcessBinkFrame`,
//!   `IShow::RenderCurrentFrame`, `IShow::RenderVideoUntilKeyPressOrEnd`,
//!   `IShow::m_CreateCTextureRenderer`, `CTextureRenderer::scalar deleting destructor`,
//!   `CTextureRenderer::DoRenderSample`).

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Instant;

// ---------------------------------------------------------------------------
// Core engine result codes and constants (ls3df.h / IGraph.h / bink.h)
// ---------------------------------------------------------------------------

/// Engine result code (`LS3D_RESULT` in `ls3df.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Ls3dResult {
    Ok = 0,
    ErrNoFile = -2147483647,           // 0x80000001
    ErrOutOfMem = -2147483646,         // 0x80000002
    ErrBadTextureFormat = -2147483645, // 0x80000003
    ErrBadTexture = -2147483644,       // 0x80000004
    ErrGeneric = -2147483643,          // 0x80000005
    ErrObjectNotFound = -2147483642,   // 0x80000006
    ErrInvalidParams = -2147483641,    // 0x80000007
    ErrNotLoaded = -2147483640,        // 0x80000008
    ErrNotInitialized = -2147483639,   // 0x80000009
    ErrFileCorrupted = -2147483638,    // 0x8000000a
    ErrUnsupported = -2147483634,      // 0x8000000e
}

/// HRESULT constants used by DirectShow / Direct3D8 paths.
pub const S_OK: i32 = 0;
pub const E_FAIL: i32 = -2147467259; // 0x80004005
pub const E_INVALIDARG: i32 = -2147024809; // 0x80070057

/// CPU feature flags returned by `_cpuid` (`cpuid.c`).
pub const CPU_FEATURE_MMX: i32 = 0x0001;
pub const CPU_FEATURE_SSE: i32 = 0x0002;
pub const CPU_FEATURE_SSE2: i32 = 0x0004;
pub const CPU_FEATURE_3DNOW: i32 = 0x0008;
pub const CPU_FEATURE_ALL_CHECKS: i32 =
    CPU_FEATURE_MMX | CPU_FEATURE_SSE | CPU_FEATURE_SSE2 | CPU_FEATURE_3DNOW;

/// CPUID hardware feature bits (`cpuid.c`).
pub const MMX_FEATURE_BIT: u32 = 0x0080_0000;
pub const SSE_FEATURE_BIT: u32 = 0x0200_0000;
pub const SSE2_FEATURE_BIT: u32 = 0x0400_0000;
pub const THREEDNOW_FEATURE_BIT: u32 = 0x8000_0000;

/// Error severity (`E_SEVERITY` in `IGraph.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ErrorSeverity {
    Info = 0,
    Warning = 1,
    Error = 2,
    Fatal = 3,
}

/// Action returned by [`error_handler`] instead of terminating the host process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorAction {
    Continue,
    FatalExit(i32),
}

/// `IGRAPH_INIT_DESC::flags` constants (`IGraph.h`).
pub const IGRAPH_FULLSCREEN: u32 = 0x0000_0002;
pub const IGRAPH_TRIPLE_BUFFER: u32 = 0x0000_0004;
pub const IGRAPH_MENU: u32 = 0x0000_0008;
pub const IGRAPH_HWTL: u32 = 0x0000_0010;
pub const IGRAPH_SLEEP: u32 = 0x0000_0020;
pub const IGRAPH_LOG: u32 = 0x0000_0040;
pub const IGRAPH_CHILD_WINDOW: u32 = 0x0000_0080;
pub const IGRAPH_VSYNC: u32 = 0x0000_0100;
pub const IGRAPH_LOCKABLE_ZBUFFER: u32 = 0x0000_0400;
pub const IGRAPH_REFERENCE: u32 = 0x0000_0800;
pub const IGRAPH_FSAA2: u32 = 0x0000_1000;
pub const IGRAPH_FSAA4: u32 = 0x0000_2000;
pub const IGRAPH_MULTIPASS: u32 = 0x0000_4000;
pub const IGRAPH_CLIP_ALWAYS: u32 = 0x0000_8000;
pub const IGRAPH_NO_DEBUG_KEYS: u32 = 0x0001_0000;
pub const IGRAPH_RENDER_THREAD: u32 = 0x0010_0000;

/// Hardware capability flags (`HWCAPS_*` in `ls3df.h`).
pub const HWCAPS_HWTL: u32 = 0x01;
pub const HWCAPS_TABLEFOG: u32 = 0x04;
pub const HWCAPS_DXT: u32 = 0x08;
pub const HWCAPS_STENCIL: u32 = 0x10;
pub const HWCAPS_GAMMA: u32 = 0x20;
pub const HWCAPS_GAMMA8: u32 = 0x40;
pub const HWCAPS_SINGLEPASS: u32 = 0x80;

/// Alpha state values (`ls3df.h`).
pub const ALPHASTATE_NONE: u32 = 0;
pub const ALPHASTATE_BLEND: u32 = 1;
pub const ALPHASTATE_BLEND_ALL: u32 = 2;
pub const ALPHASTATE_TEST: u32 = 3;

/// Vertex format identifiers (`VERTEX_FORMAT` in `ls3df.h`).
pub const VF_LVERTEX: u32 = 0;
pub const VF_TLVERTEX: u32 = 4;

/// Keyboard initialization flags (`IGraph.h`).
pub const KBINIT_EXCLUSIVE: u32 = 0x1;
pub const KBINIT_WINMESSAGES: u32 = 0x2;

/// DirectInput cooperative level flags.
pub const DISCL_EXCLUSIVE: u32 = 0x1;
pub const DISCL_NONEXCLUSIVE: u32 = 0x2;
pub const DISCL_FOREGROUND: u32 = 0x4;

/// Mouse modes (`IGraph.h`).
pub const MOUSEMODE_NONE: i32 = -1;
pub const MOUSEMODE_CURSOR: i32 = 0;
pub const MOUSEMODE_EXCLUSIVE: i32 = 1;

/// Keyboard / buffer array sizes (`IGraph.cpp`).
pub const IGRAPH_NUM_KEYS: usize = 256;
pub const IGRAPH_KEY_BUFFER_SIZE: usize = 32;
pub const IGRAPH_READ_KEYS_MAX: usize = 64;
pub const IGRAPH_VB_SIZE: usize = 15_000;
pub const IGRAPH_IB_SIZE: usize = 45_000;
pub const RS_LAST: usize = 63;

/// Texture creation flags (`IGraph.h`).
pub const ITC_TRUECOLOR: u32 = 0x0400;
pub const ITC_EMPTY: u32 = 0x8000;

/// `IShow` flags (`IGraph.h`).
pub const ISHOW_TRUECOLOR: u32 = 0x0000_0400;
pub const ISHOW_FILLED: u32 = 0x0800_0000;
pub const ISHOW_PAUSED: u32 = 0x1000_0000;
pub const ISHOW_PLAYING: u32 = 0x2000_0000;
pub const ISHOW_EOF: u32 = 0x4000_0000;
pub const ISHOW_OGG: u32 = 0x8000_0000;

/// `IShow::GetEvent` values (`IGraph.h`).
pub const ISHOW_EVENT_NONE: i32 = -1;
pub const ISHOW_EVENT_PLAYING: i32 = 0;
pub const ISHOW_EVENT_STOPPED: i32 = 1;
pub const ISHOW_EVENT_PAUSED: i32 = 2;

/// Ogg Vorbis streaming constants for patch 1.2 (`IShow.cpp`).
pub const OGG_NOTIFY_COUNT: usize = 11;
pub const OGG_NOTIFY_SIZE: usize = 0xc000;
pub const OGG_BUFFER_SIZE: usize = OGG_NOTIFY_COUNT * OGG_NOTIFY_SIZE;
pub const OGG_READ_SIZE: usize = 0x1000;
pub const DTA_INVALID_HANDLE: i32 = -1;

/// Bink surface copy flags (`bink.h`).
pub const BINKSURFACE32: u32 = 3;
pub const BINKSURFACE555: u32 = 9;
pub const BINKSURFACE565: u32 = 10;
pub const BINKCOPYALL: u32 = 0x8000_0000;

/// Direct3D8 render state and texture stage state identifiers.
pub const D3DRS_ZENABLE: u32 = 7;
pub const D3DRS_SHADEMODE: u32 = 9;
pub const D3DRS_SRCBLEND: u32 = 19;
pub const D3DRS_DESTBLEND: u32 = 20;
pub const D3DRS_CULLMODE: u32 = 22;
pub const D3DRS_ZFUNC: u32 = 23;
pub const D3DRS_ALPHAREF: u32 = 24;
pub const D3DRS_ALPHAFUNC: u32 = 25;
pub const D3DRS_ALPHABLENDENABLE: u32 = 27;
pub const D3DRS_FOGENABLE: u32 = 28;
pub const D3DRS_SPECULARENABLE: u32 = 29;
pub const D3DRS_FOGCOLOR: u32 = 34;
pub const D3DRS_FOGTABLEMODE: u32 = 35;
pub const D3DRS_FOGSTART: u32 = 36;
pub const D3DRS_FOGEND: u32 = 37;
pub const D3DRS_ZBIAS: u32 = 47;
pub const D3DRS_STENCILENABLE: u32 = 52;
pub const D3DRS_TEXTUREFACTOR: u32 = 60;
pub const D3DRS_CLIPPING: u32 = 136;
pub const D3DRS_LIGHTING: u32 = 137;
pub const D3DRS_FOGVERTEXMODE: u32 = 140;
pub const D3DRS_COLORVERTEX: u32 = 141;
pub const D3DRS_NORMALIZENORMALS: u32 = 143;
pub const D3DRS_ALPHATESTENABLE: u32 = 15;

pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTSS_COLORARG1: u32 = 2;
pub const D3DTSS_COLORARG2: u32 = 3;
pub const D3DTSS_ALPHAOP: u32 = 4;
pub const D3DTSS_ALPHAARG1: u32 = 5;
pub const D3DTSS_ALPHAARG2: u32 = 6;
pub const D3DTSS_TEXCOORDINDEX: u32 = 11;
pub const D3DTSS_ADDRESSU: u32 = 13;
pub const D3DTSS_ADDRESSV: u32 = 14;

pub const D3DTOP_DISABLE: u32 = 1;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTA_DIFFUSE: u32 = 0;
pub const D3DTA_CURRENT: u32 = 1;
pub const D3DTA_TEXTURE: u32 = 2;
pub const D3DTADDRESS_WRAP: u32 = 1;
pub const D3DTADDRESS_CLAMP: u32 = 3;
pub const D3DZB_FALSE: u32 = 0;
pub const D3DZB_TRUE: u32 = 1;
pub const D3DCMP_LESSEQUAL: u32 = 4;
pub const D3DCMP_GREATEREQUAL: u32 = 7;
pub const D3DFOG_LINEAR: u32 = 3;
pub const D3DCULL_CCW: u32 = 3;
pub const D3DBLEND_SRCALPHA: u32 = 5;
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
pub const D3DSHADE_GOURAUD: u32 = 2;
pub const D3DUSAGE_SOFTWAREPROCESSING: u32 = 0x10;
pub const D3DFVF_TLVERTEX: u32 = 0x1c4; // XYZRHW | DIFFUSE | SPECULAR | TEX1
pub const D3DCLEAR_TARGET: u32 = 0x1;
pub const D3DCLEAR_ZBUFFER: u32 = 0x2;

/// Win32 window message constants handled by `WindowProc`.
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const VK_F10: usize = 0x79;
pub const SC_SCREENSAVE: usize = 0xF140;
pub const SC_MONITORPOWER: usize = 0xF170;

/// Defensive upper bounds to prevent unbounded allocations or hangs on malformed inputs.
const MAX_CPU_SPEED_SPIN_STEPS: usize = 10_000_000;
const MAX_MOUSE_RELEASE_SPIN_STEPS: usize = 100_000;
const MAX_SHOW_REGIONS: usize = 4096;
const MAX_TEXTURE_DIM: u16 = 4096;
const MAX_BINK_FRAME_BYTES: usize = (MAX_TEXTURE_DIM as usize) * (MAX_TEXTURE_DIM as usize) * 4;
const MAX_DSOUND_BUFFER_BYTES: usize = 16 * 1024 * 1024;
const MAX_SPLITTER_ENUM_ITEMS: usize = 20;

// ---------------------------------------------------------------------------
// Basic geometry & identifier structs
// ---------------------------------------------------------------------------

/// 128-bit Windows GUID (`GUID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

/// 2D rectangle (`RECT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// 2D integer point (`POINT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Viewport (`LS3D_VIEWPORT` / `D3DVIEWPORT8`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ls3dViewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_z: f32,
    pub max_z: f32,
}

/// Direct3D8 pixel format (`D3DFORMAT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum D3DFormat {
    #[default]
    Unknown,
    R8G8B8,
    A8R8G8B8,
    X8R8G8B8,
    R5G6B5,
    X1R5G5B5,
    A1R5G5B5,
    A4R4G4B4,
    D16,
    D24S8,
    D24X8,
    D32,
    Dxt1,
    Dxt3,
    Dxt5,
    Unsupported(u32),
}

impl D3DFormat {
    /// Returns the format name matching `IGraph::GetFormatName`.
    pub fn format_name(self) -> &'static str {
        match self {
            Self::Unknown => "D3DFMT_UNKNOWN",
            Self::R8G8B8 => "D3DFMT_R8G8B8",
            Self::A8R8G8B8 => "D3DFMT_A8R8G8B8",
            Self::X8R8G8B8 => "D3DFMT_X8R8G8B8",
            Self::R5G6B5 => "D3DFMT_R5G6B5",
            Self::X1R5G5B5 => "D3DFMT_X1R5G5B5",
            Self::A1R5G5B5 => "D3DFMT_A1R5G5B5",
            Self::A4R4G4B4 => "D3DFMT_A4R4G4B4",
            Self::D16 => "D3DFMT_D16",
            Self::D24S8 => "D3DFMT_D24S8",
            Self::D24X8 => "D3DFMT_D24X8",
            Self::D32 => "D3DFMT_D32",
            Self::Dxt1 => "D3DFMT_DXT1",
            Self::Dxt3 => "D3DFMT_DXT3",
            Self::Dxt5 => "D3DFMT_DXT5",
            Self::Unsupported(_) => "UNSUPPORTED_FORMAT",
        }
    }

    /// Bytes per pixel for uncompressed color surface formats.
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Self::A8R8G8B8 | Self::X8R8G8B8 => 4,
            Self::R8G8B8 => 3,
            Self::R5G6B5 | Self::X1R5G5B5 | Self::A1R5G5B5 | Self::A4R4G4B4 => 2,
            _ => 0,
        }
    }
}

/// Primitive topology (`PRIMITIVE_TYPE` in `IGraph.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveType {
    PointList = 0,
    LineList = 1,
    LineStrip = 2,
    TriangleList = 3,
    TriangleFan = 4,
    TriangleStrip = 5,
    PointSprite = 6,
    Invalid = 255,
}

/// Direct3D8 primitive topology (`D3DPRIMITIVETYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum D3dPrimitiveType {
    PointList = 1,
    LineList = 2,
    LineStrip = 3,
    TriangleList = 4,
    TriangleStrip = 5,
    TriangleFan = 6,
}

/// Vertex stream type (`LS3D_STREAM_TYPE` in `IGraph.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamType {
    LVertex = 0,
    TlVertex = 1,
    Invalid = 255,
}

/// Untransformed lit vertex (`LVERTEX`, 24 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

/// Transformed and lit vertex (`LS3D_TLVERTEX`, 32 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub diffuse: u32,
    pub specular: u32,
    pub u: f32,
    pub v: f32,
}

/// Vertex payload passed to [`IGraph::draw_indexed_primitive_list`].
#[derive(Debug, Clone, Copy)]
pub enum DrawVertexSlice<'a> {
    LVertices(&'a [LVertex]),
    TlVertices(&'a [TlVertex]),
}

// ---------------------------------------------------------------------------
// 1. Timer & CPUID free helpers (`I3d_lit_object.cpp`, `cpuid.c`)
// ---------------------------------------------------------------------------

static MS_COUNT_EPOCH: OnceLock<Instant> = OnceLock::new();

/// Port of `GetMSCount` (`LS3DF.dll` `0x10026920`, `ls3df/I3D/visuals/I3d_lit_object.cpp`).
///
/// Returns monotonic elapsed milliseconds modulo `2^32`, matching Win32 `timeGetTime()`.
pub fn get_ms_count() -> u32 {
    let epoch = MS_COUNT_EPOCH.get_or_init(Instant::now);
    let millis = Instant::now().saturating_duration_since(*epoch).as_millis();
    (millis & u128::from(u32::MAX)) as u32
}

/// Processor identification structure (`_p_info` in `cpuid.c` / `IGraph.h`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CpuInfo {
    pub v_name: String,
    pub model_name: String,
    pub family: i32,
    pub model: i32,
    pub stepping: i32,
    pub feature: i32,
    pub checks: i32,
}

/// Raw CPUID leaf outputs for deterministic decoding of `_cpuid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuidLeaves {
    pub cpuid_supported: bool,
    pub leaf0_max: u32,
    pub leaf0_ebx: u32,
    pub leaf0_edx: u32,
    pub leaf0_ecx: u32,
    pub leaf1_eax: u32,
    pub leaf1_edx: u32,
    pub ext0_eax: u32,
    pub ext1_edx: u32,
}

impl CpuidLeaves {
    /// Builds `CpuidLeaves` from a 12-character ASCII vendor string and standard/ext registers.
    pub fn from_vendor(
        vendor: &str,
        leaf1_eax: u32,
        leaf1_edx: u32,
        ext0_eax: u32,
        ext1_edx: u32,
    ) -> Self {
        let mut buf = [0u8; 12];
        for (dst, src) in buf.iter_mut().zip(vendor.bytes()) {
            *dst = src;
        }
        Self {
            cpuid_supported: true,
            leaf0_max: 1,
            leaf0_ebx: u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]),
            leaf0_edx: u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
            leaf0_ecx: u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]),
            leaf1_eax,
            leaf1_edx,
            ext0_eax,
            ext1_edx,
        }
    }
}

/// Port of `IsCPUID` (`LS3DF.dll` `0x1006ad40`, `ls3df/IGraph/cpuid.c`).
///
/// Returns `1` when the target CPU architecture supports the x86 `cpuid` instruction,
/// and `0` otherwise.
pub fn is_cpuid() -> i32 {
    if cfg!(any(target_arch = "x86", target_arch = "x86_64")) {
        1
    } else {
        0
    }
}

/// Faithful port of `map_mname` (`cpuid.c`, `0x1006adc0`) used by [`cpuid`].
pub fn map_mname(family: i32, model: i32, v_name: &str, m_name: &mut String) {
    let vendor_prefix: String = v_name.chars().take(12).collect();
    if vendor_prefix == "AuthenticAMD" {
        match family {
            4 => {
                m_name.clear();
                m_name.push_str("AMD Am486");
            }
            5 => match model {
                0..=3 => {
                    m_name.clear();
                    m_name.push_str("AMD K5");
                }
                4 | 5 => {
                    // Original leaves m_name untouched ("not really used").
                }
                6 | 7 => {
                    m_name.clear();
                    m_name.push_str("AMD K6");
                }
                8 => {
                    m_name.clear();
                    m_name.push_str("AMD K6-2");
                }
                9..=15 => {
                    m_name.clear();
                    m_name.push_str("AMD K6-3");
                }
                _ => {
                    m_name.clear();
                    m_name.push_str("Unknown");
                }
            },
            6 => {
                m_name.clear();
                m_name.push_str("AMD ATHLON");
            }
            _ => {
                // Original leaves m_name untouched for unlisted AMD families.
            }
        }
    } else if vendor_prefix == "GenuineIntel" {
        match family {
            4 => {
                let label = match model {
                    0 | 1 => "INTEL 486DX",
                    2 => "INTEL 486SX",
                    3 => "INTEL 486DX2",
                    4 => "INTEL 486SL",
                    5 => "INTEL 486SX2",
                    7 => "INTEL 486DX2E",
                    8 => "INTEL 486DX4",
                    _ => "Unknown",
                };
                m_name.clear();
                m_name.push_str(label);
            }
            5 => {
                let label = match model {
                    1..=3 => "INTEL Pentium",
                    4 => "INTEL Pentium-MMX",
                    _ => "Unknown",
                };
                m_name.clear();
                m_name.push_str(label);
            }
            6 => {
                let label = match model {
                    1 => "INTEL Pentium-Pro",
                    3 | 5 => "INTEL Pentium-II",
                    6 => "INTEL Celeron",
                    7 => "INTEL Pentium-III",
                    _ => "Unknown",
                };
                m_name.clear();
                m_name.push_str(label);
            }
            _ => {
                // Original leaves m_name untouched for unlisted Intel families.
            }
        }
    } else {
        // CyrixInstead, CentaurHauls, and all other vendors map to "Unknown".
        m_name.clear();
        m_name.push_str("Unknown");
    }
}

/// Decodes raw CPUID leaves using the exact `_cpuid` logic from `cpuid.c`.
pub fn cpuid_from_leaves(leaves: &CpuidLeaves, pinfo: Option<&mut CpuInfo>) -> i32 {
    if !leaves.cpuid_supported {
        return 0;
    }

    let dw_standard = leaves.leaf1_eax;
    let dw_feature = leaves.leaf1_edx;
    let dw_ext = if leaves.ext0_eax >= 0x8000_0000 {
        leaves.ext1_edx
    } else {
        0
    };

    let mut feature = 0i32;
    if (dw_feature & MMX_FEATURE_BIT) != 0 {
        feature |= CPU_FEATURE_MMX;
    }
    if (dw_ext & THREEDNOW_FEATURE_BIT) != 0 {
        feature |= CPU_FEATURE_3DNOW;
    }
    if (dw_feature & SSE_FEATURE_BIT) != 0 {
        feature |= CPU_FEATURE_SSE;
    }
    if (dw_feature & SSE2_FEATURE_BIT) != 0 {
        feature |= CPU_FEATURE_SSE2;
    }

    if let Some(info) = pinfo {
        *info = CpuInfo::default();
        info.feature = feature;
        info.family = ((dw_standard >> 8) & 0xf) as i32;
        info.model = ((dw_standard >> 4) & 0xf) as i32;
        info.stepping = (dw_standard & 0xf) as i32;

        let mut vendor_bytes = [0u8; 12];
        vendor_bytes[0..4].copy_from_slice(&leaves.leaf0_ebx.to_le_bytes());
        vendor_bytes[4..8].copy_from_slice(&leaves.leaf0_edx.to_le_bytes());
        vendor_bytes[8..12].copy_from_slice(&leaves.leaf0_ecx.to_le_bytes());
        let nul_pos = vendor_bytes.iter().position(|&b| b == 0).unwrap_or(12);
        info.v_name = String::from_utf8_lossy(&vendor_bytes[..nul_pos]).into_owned();
        map_mname(info.family, info.model, &info.v_name, &mut info.model_name);
        info.checks = CPU_FEATURE_ALL_CHECKS;
    }

    feature
}

/// Port of `_cpuid` (`LS3DF.dll` `0x1006b2a0`, `ls3df/IGraph/cpuid.c`).
///
/// Probes host x86/x86_64 features safely (without inline assembly) and fills `pinfo` if provided.
/// Use [`cpuid_from_leaves`] to decode arbitrary synthetic CPUID register snapshots.
pub fn cpuid(pinfo: Option<&mut CpuInfo>) -> i32 {
    if is_cpuid() == 0 {
        return 0;
    }

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let mut dw_feature = 0u32;
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let dw_feature = 0u32;

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("mmx") {
            dw_feature |= MMX_FEATURE_BIT;
        }
        if std::arch::is_x86_feature_detected!("sse") {
            dw_feature |= SSE_FEATURE_BIT;
        }
        if std::arch::is_x86_feature_detected!("sse2") {
            dw_feature |= SSE2_FEATURE_BIT;
        }
    }

    // Standard Intel Pentium III signature (family 6, model 7, stepping 0) as safe host fallback.
    let leaves = CpuidLeaves::from_vendor("GenuineIntel", 0x0000_0670, dw_feature, 0, 0);
    cpuid_from_leaves(&leaves, pinfo)
}

/// Clock source abstraction for [`get_cpu_speed`].
pub trait CpuSpeedClock {
    /// Returns millisecond tick count (`timeGetTime`).
    fn time_get_time(&mut self) -> u32;
    /// Returns low 32 bits of the timestamp counter (`rdtsc`).
    fn rdtsc(&mut self) -> u32;
}

/// Port of `GetCPUSpeed` (`LS3DF.dll` `0x1006b3b0`, `ls3df/IGraph/cpuid.c`).
///
/// Waits for a millisecond tick boundary (`t1 - t0 > 1`), snapshots `start = rdtsc()`, waits
/// until `timeGetTime() - t1 > 1000`, snapshots `end = rdtsc()`, and returns `(end - start) / 1_000_000`.
pub fn get_cpu_speed(clock: &mut impl CpuSpeedClock) -> i32 {
    let t0 = clock.time_get_time();
    let mut t1 = t0;
    for _ in 0..MAX_CPU_SPEED_SPIN_STEPS {
        t1 = clock.time_get_time();
        if (t1.wrapping_sub(t0) as i32) > 1 {
            break;
        }
    }
    let start = clock.rdtsc();
    for _ in 0..MAX_CPU_SPEED_SPIN_STEPS {
        let now = clock.time_get_time();
        if (now.wrapping_sub(t1) as i32) > 1000 {
            break;
        }
    }
    let end = clock.rdtsc();
    (end.wrapping_sub(start) / 1_000_000) as i32
}

// ---------------------------------------------------------------------------
// 2. Debug logging & error handling (`Globals.cpp`)
// ---------------------------------------------------------------------------

/// Safe in-memory state corresponding to `Globals.cpp`'s `disableLog` and `log_name`.
#[derive(Debug, Clone, Default)]
pub struct DebugLog {
    pub disable_log: bool,
    pub command_line: String,
    pub log_name: String,
    pub buffer: String,
    pub entries: Vec<String>,
    pub simulate_io_error: bool,
}

impl DebugLog {
    /// Creates a new enabled logger with the given command line for `InitLogName`.
    pub fn new(command_line: &str) -> Self {
        Self {
            disable_log: false,
            command_line: command_line.to_string(),
            log_name: String::new(),
            buffer: String::new(),
            entries: Vec::new(),
            simulate_io_error: false,
        }
    }

    /// Port of `InitLogName` (`Globals.cpp`): extracts drive + directory from the command line,
    /// strips a leading `"` from the directory part if present, and appends `"log.txt"`.
    pub fn init_log_name(&mut self) {
        if !self.log_name.is_empty() {
            return;
        }
        let cmd = self.command_line.as_str();
        // Split drive (if `<ascii-letter>:` at index 0 or right after a leading `"`) and directory.
        let mut chars = cmd.chars();
        let (drive, rest) = match (chars.next(), chars.next()) {
            (Some(c0), Some(':')) if c0.is_ascii_alphabetic() => {
                let mut d = String::with_capacity(2);
                d.push(c0);
                d.push(':');
                (d, chars.as_str())
            }
            _ => (String::new(), cmd),
        };

        let last_sep = rest.rfind(['\\', '/']);
        let dir = match last_sep {
            Some(idx) => {
                // `idx` is the byte offset of an ASCII separator (`\` or `/`), always a char boundary.
                let end = idx + 1;
                if rest.is_char_boundary(end) {
                    &rest[..end]
                } else {
                    ""
                }
            }
            None => "",
        };

        let dir_clean = dir.strip_prefix('"').unwrap_or(dir);
        self.log_name.push_str(&drive);
        self.log_name.push_str(dir_clean);
        self.log_name.push_str("log.txt");
    }
}

/// Port of `dbgPrintf` (`LS3DF.dll` `0x1006b890`, `ls3df/IGraph/Globals.cpp`).
///
/// Writes `message` followed by a newline when logging is enabled.
/// Returns `0` when disabled, `-1` on I/O failure, or the byte count of `message`.
pub fn dbg_printf(log: &mut DebugLog, message: &str) -> i32 {
    if log.disable_log {
        return 0;
    }
    log.init_log_name();
    if log.simulate_io_error {
        return -1;
    }
    log.buffer.push_str(message);
    log.buffer.push('\n');
    log.entries.push(message.to_string());
    i32::try_from(message.len()).unwrap_or(i32::MAX)
}

/// Port of `dbgPrintf1` (`LS3DF.dll` `0x1006b980`, `ls3df/IGraph/Globals.cpp`).
///
/// Same as [`dbg_printf`] without appending a trailing newline.
pub fn dbg_printf1(log: &mut DebugLog, message: &str) -> i32 {
    if log.disable_log {
        return 0;
    }
    log.init_log_name();
    if log.simulate_io_error {
        return -1;
    }
    log.buffer.push_str(message);
    log.entries.push(message.to_string());
    i32::try_from(message.len()).unwrap_or(i32::MAX)
}

/// Port of `dbgPrintGuid` (`LS3DF.dll` `0x1006ba70`, `ls3df/IGraph/Globals.cpp`).
///
/// Formats a GUID with 16 leading spaces in uppercase hex and appends it to the debug log.
pub fn dbg_print_guid(log: &mut DebugLog, guid: Option<&Guid>) {
    if log.disable_log {
        return;
    }
    let Some(g) = guid else {
        return;
    };
    log.init_log_name();
    if log.simulate_io_error {
        return;
    }
    let line = format!(
        "                GUID: {:08X}-{:04X}-{:04X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    );
    log.buffer.push_str(&line);
    log.buffer.push('\n');
    log.entries.push(line);
}

/// Callback type matching `t_error_handler` (`IGraph.h`).
pub type ErrorCallback = fn(Ls3dResult, ErrorSeverity, &str);

/// Initialization descriptor (`IGRAPH_INIT_DESC` in `IGraph.h`).
#[derive(Clone, Copy, Default)]
pub struct IGraphInitDesc {
    pub hinstance: usize,
    pub adapter: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub child_rect: Rect,
    pub bpp: u8,
    pub refresh_rate: u8,
    pub flags: u32,
    pub menu: usize,
    pub error_handler: Option<ErrorCallback>,
}

impl std::fmt::Debug for IGraphInitDesc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IGraphInitDesc")
            .field("adapter", &self.adapter)
            .field("x", &self.x)
            .field("y", &self.y)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("flags", &self.flags)
            .field("has_error_handler", &self.error_handler.is_some())
            .finish()
    }
}

/// Port of `ErrorHandler` (`LS3DF.dll` `0x1006bce0`, `ls3df/IGraph/Globals.cpp`).
///
/// Dispatches to the registered error callback (passing `""` when `message` is `None`)
/// and returns [`ErrorAction::FatalExit`] with `-1` when `severity >= ErrorSeverity::Fatal`.
pub fn error_handler(
    init_desc: &IGraphInitDesc,
    result: Ls3dResult,
    severity: ErrorSeverity,
    message: Option<&str>,
) -> ErrorAction {
    if let Some(cb) = init_desc.error_handler {
        cb(result, severity, message.unwrap_or(""));
    }
    if severity >= ErrorSeverity::Fatal {
        ErrorAction::FatalExit(-1)
    } else {
        ErrorAction::Continue
    }
}

// ---------------------------------------------------------------------------
// 3. Graphics, texture, input, and Direct3D8 device state (`IGraph.cpp`)
// ---------------------------------------------------------------------------

/// Simulated Direct3D8 present parameters (`D3DPRESENT_PARAMETERS`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct D3dPresentParams {
    pub back_buffer_width: u32,
    pub back_buffer_height: u32,
    pub back_buffer_format: D3DFormat,
    pub back_buffer_count: u32,
    pub windowed: bool,
    pub enable_auto_depth_stencil: bool,
    pub auto_depth_stencil_format: D3DFormat,
    pub refresh_rate_hz: u32,
}

/// Dynamic vertex buffer block (`COMPLETE_VB_STRUCT`).
#[derive(Debug, Clone, Default)]
pub struct DynamicVertexBuffer {
    pub allocated: bool,
    pub id: u32,
    pub base: usize,
    pub vertices: Vec<LVertex>,
    pub discard_locks: u32,
    pub nooverwrite_locks: u32,
}

/// Dynamic index buffer block (`COMPLETE_IB_STRUCT`).
#[derive(Debug, Clone, Default)]
pub struct DynamicIndexBuffer {
    pub allocated: bool,
    pub id: u32,
    pub base: usize,
    pub indices: Vec<u16>,
    pub discard_locks: u32,
    pub nooverwrite_locks: u32,
}

/// Recorded draw call for verification of `DrawIndexedPrimitiveList` and `RenderCurrentFrame`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawCallRecord {
    pub indexed: bool,
    pub user_pointer: bool,
    pub primitive_type: D3dPrimitiveType,
    pub num_verts: u32,
    pub start_index: usize,
    pub base_vertex_index: usize,
    pub num_prims: u32,
    pub stride: usize,
    pub texture_uid: Option<u16>,
}

/// Recorded state-block contents: `(render_states, texture_stage_states, vertex_shader)`.
pub type StateBlockData = (Vec<(u32, u32)>, Vec<(u32, u32, u32)>, u32);

/// Safe model of `IDirect3DDevice8` state manipulated by `IGraph`, `ResetDevice`, and `IShow`.
#[derive(Debug, Clone)]
pub struct D3dDeviceState {
    pub active: bool,
    pub render_states: BTreeMap<u32, u32>,
    pub texture_stage_states: BTreeMap<(u32, u32), u32>,
    pub vertex_shader: u32,
    pub next_shader_id: u32,
    pub next_state_block_id: u32,
    pub recording_state_block: bool,
    pub state_blocks: BTreeMap<u32, StateBlockData>,
    pub active_block_rs: Vec<(u32, u32)>,
    pub active_block_tss: Vec<(u32, u32, u32)>,
    pub active_block_vs: u32,
    pub deleted_state_blocks: Vec<u32>,
    pub current_texture: Option<u16>,
    pub stream_source: Option<(u32, usize)>,
    pub index_source: Option<(u32, usize)>,
    pub draw_calls: Vec<DrawCallRecord>,
    pub reset_count: u32,
    pub clear_count: u32,
    pub present_count: u32,
    pub in_scene: bool,
    pub z_buffer_enable: u32,
    pub fail_reset: bool,
    pub fail_shader_index: Option<u32>,
    pub fail_draw_up: bool,
    pub shader_creations: Vec<(u32, u32)>, // (id, usage_flags)
}

impl Default for D3dDeviceState {
    fn default() -> Self {
        Self {
            active: false,
            render_states: BTreeMap::new(),
            texture_stage_states: BTreeMap::new(),
            vertex_shader: 0,
            next_shader_id: 1,
            next_state_block_id: 1,
            recording_state_block: false,
            state_blocks: BTreeMap::new(),
            active_block_rs: Vec::new(),
            active_block_tss: Vec::new(),
            active_block_vs: 0,
            deleted_state_blocks: Vec::new(),
            current_texture: None,
            stream_source: None,
            index_source: None,
            draw_calls: Vec::new(),
            reset_count: 0,
            clear_count: 0,
            present_count: 0,
            in_scene: false,
            z_buffer_enable: D3DZB_TRUE,
            fail_reset: false,
            fail_shader_index: None,
            fail_draw_up: false,
            shader_creations: Vec::new(),
        }
    }
}

impl D3dDeviceState {
    pub fn set_render_state(&mut self, state: u32, value: u32) {
        if self.recording_state_block {
            self.active_block_rs.push((state, value));
        } else {
            self.render_states.insert(state, value);
        }
    }

    pub fn set_texture_stage_state(&mut self, stage: u32, state: u32, value: u32) {
        if self.recording_state_block {
            self.active_block_tss.push((stage, state, value));
        } else {
            self.texture_stage_states.insert((stage, state), value);
        }
    }

    pub fn set_vertex_shader(&mut self, handle: u32) {
        if self.recording_state_block {
            self.active_block_vs = handle;
        } else {
            self.vertex_shader = handle;
        }
    }

    pub fn create_vertex_shader(&mut self, call_index: u32, usage: u32) -> Result<u32, i32> {
        if self.fail_shader_index == Some(call_index) {
            return Err(E_FAIL);
        }
        let id = self.next_shader_id;
        self.next_shader_id = self.next_shader_id.saturating_add(1);
        self.shader_creations.push((id, usage));
        Ok(id)
    }

    pub fn begin_state_block(&mut self) {
        self.recording_state_block = true;
        self.active_block_rs.clear();
        self.active_block_tss.clear();
        self.active_block_vs = 0;
    }

    pub fn end_state_block(&mut self) -> u32 {
        self.recording_state_block = false;
        let id = self.next_state_block_id;
        self.next_state_block_id = self.next_state_block_id.saturating_add(1);
        let rs = std::mem::take(&mut self.active_block_rs);
        let tss = std::mem::take(&mut self.active_block_tss);
        let vs = self.active_block_vs;
        self.state_blocks.insert(id, (rs, tss, vs));
        id
    }

    pub fn delete_state_block(&mut self, id: u32) {
        self.state_blocks.remove(&id);
        self.deleted_state_blocks.push(id);
    }
}

/// Mouse device state (`DIMOUSESTATE`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseState {
    pub lx: i32,
    pub ly: i32,
    pub lz: i32,
    pub buttons: [u8; 4],
}

/// Mouse capabilities (`DIDEVCAPS`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseCaps {
    pub axes: u32,
    pub buttons: u32,
}

/// DirectInput8 failure injection and device state for `KeyboardInit` / `MouseInit`.
#[derive(Debug, Clone, Default)]
pub struct DirectInputState {
    pub initialized: bool,
    pub keyboard_device: bool,
    pub keyboard_acquired: bool,
    pub keyboard_coop_level: u32,
    pub keyboard_data_format_set: bool,
    pub keyboard_snapshot: Vec<u8>,
    pub fail_keyboard_create: bool,
    pub fail_keyboard_format: bool,
    pub fail_keyboard_coop: bool,

    pub mouse_device: bool,
    pub mouse_acquired: bool,
    pub mouse_coop_level: u32,
    pub mouse_data_format_set: bool,
    pub mouse_caps: MouseCaps,
    pub mouse_poll_queue: Vec<MouseState>,
    pub mouse_poll_cursor: usize,
    pub fail_mouse_create: bool,
    pub fail_mouse_format: bool,
    pub fail_mouse_coop: bool,
}

/// Texture object (`ITexture` in `IGraph.h`).
#[derive(Debug, Clone, Default)]
pub struct ITexture {
    pub uid: u16,
    pub init: bool,
    pub ref_count: i32,
    pub width: u16,
    pub height: u16,
    pub format: D3DFormat,
    pub flags: u32,
    pub create_flags: u32,
    pub levels: u16,
    pub pitch: usize,
    pub pixels: Vec<u8>,
    pub locked: bool,
    pub dirty_rect_count: u32,
    pub released: bool,
}

impl ITexture {
    /// Creates an uninitialized texture matching `ITexture::ITexture`.
    pub fn new() -> Self {
        Self {
            ref_count: 1,
            ..Self::default()
        }
    }

    /// Creates an empty texture surface (used by `CreateRegions`).
    pub fn create_empty(
        &mut self,
        flags: u32,
        sx: u16,
        sy: u16,
        levels: u16,
        truecolor_fmt: D3DFormat,
        default_16bit_fmt: D3DFormat,
    ) -> Ls3dResult {
        if sx == 0 || sy == 0 || sx > MAX_TEXTURE_DIM || sy > MAX_TEXTURE_DIM {
            return Ls3dResult::ErrInvalidParams;
        }
        let format = if (flags & ITC_TRUECOLOR) != 0 && truecolor_fmt != D3DFormat::Unknown {
            truecolor_fmt
        } else if default_16bit_fmt != D3DFormat::Unknown {
            default_16bit_fmt
        } else {
            D3DFormat::R5G6B5
        };
        let bpp = format.bytes_per_pixel();
        if bpp == 0 {
            return Ls3dResult::ErrBadTextureFormat;
        }
        let Some(pitch) = usize::from(sx).checked_mul(bpp) else {
            return Ls3dResult::ErrOutOfMem;
        };
        let Some(total_bytes) = pitch.checked_mul(usize::from(sy)) else {
            return Ls3dResult::ErrOutOfMem;
        };
        let mut buf = Vec::new();
        if buf.try_reserve_exact(total_bytes).is_err() {
            return Ls3dResult::ErrOutOfMem;
        }
        buf.resize(total_bytes, 0);

        self.width = sx;
        self.height = sy;
        self.format = format;
        self.flags = flags;
        self.create_flags = flags;
        self.levels = levels;
        self.pitch = pitch;
        self.pixels = buf;
        self.init = true;
        Ls3dResult::Ok
    }

    /// Fills the texture surface with a format-specific color word (`ITexture::Fill`).
    pub fn fill(&mut self, color: u32) -> bool {
        if !self.init {
            return false;
        }
        match self.format {
            D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
                let bytes = color.to_le_bytes();
                for chunk in self.pixels.as_chunks_mut::<4>().0 {
                    *chunk = bytes;
                }
                true
            }
            D3DFormat::R5G6B5 | D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
                let bytes = (color as u16).to_le_bytes();
                for chunk in self.pixels.as_chunks_mut::<2>().0 {
                    *chunk = bytes;
                }
                true
            }
            _ => false,
        }
    }

    /// Locks the texture for CPU writes, returning mutable pixel slice and row pitch.
    pub fn lock(&mut self) -> (&mut [u8], usize) {
        self.locked = true;
        (&mut self.pixels, self.pitch)
    }

    /// Unlocks the texture surface.
    pub fn unlock(&mut self) {
        self.locked = false;
    }

    /// Marks the texture as dirty (`ITexture::AddDirtyRect`).
    pub fn add_dirty_rect(&mut self) {
        self.dirty_rect_count = self.dirty_rect_count.saturating_add(1);
    }

    /// Releases a reference (`ITexture::Release`).
    pub fn release(&mut self) -> i32 {
        self.ref_count = self.ref_count.saturating_sub(1);
        if self.ref_count <= 0 {
            self.released = true;
            self.init = false;
            self.pixels.clear();
            0
        } else {
            self.ref_count
        }
    }
}

/// Core graphics and input interface (`IGraph` in `IGraph.h` / `IGraph.cpp`).
#[derive(Debug, Clone)]
pub struct IGraph {
    pub init_is_ok: bool,
    pub init_desc: IGraphInitDesc,
    pub d3d_viewport: Ls3dViewport,
    pub main_hwnd: usize,
    pub child_hwnd: usize,
    pub d3d8_active: bool,
    pub device: D3dDeviceState,
    pub max_texture_width: u32,
    pub max_texture_height: u32,
    pub vertex_vs: u32,
    pub lvertex_vs: u32,
    pub lvertex2_vs: u32,
    pub state_block: u32,
    pub app_name: String,
    pub sleep_app_name: String,
    pub present_params: D3dPresentParams,
    pub keyboard_data: Vec<u8>,
    pub old_keyboard_data: Vec<u8>,
    pub read_keys_buffer: Vec<u8>,
    pub key_buffer: Vec<u32>,
    pub kb_init_flags: u32,
    pub kb_last_key: u32,
    pub kb_last_char: u32,
    pub kb_last_char1: u32,
    pub keyboard_init_is_ok: bool,
    pub mouse_data: MouseState,
    pub mouse_caps: MouseCaps,
    pub mouse_init_is_ok: bool,
    pub mouse_pos: Point,
    pub mouse_mode: i32,
    pub left_handed_mouse: bool,
    pub vb: DynamicVertexBuffer,
    pub ib: DynamicIndexBuffer,
    pub vb_pos: usize,
    pub ib_pos: usize,
    pub alpha_ref_value: u32,
    pub texture_uid: u16,
    pub cached_texture_capacity: usize,
    pub uncached_texture_capacity: usize,
    pub com_initialized: bool,
    pub frame_section_initialized: bool,
    pub cursor_clipped: bool,
    pub hardware_caps: u32,
    pub curr_vertex_format: u32,
    pub curr_alpha_op: u32,
    pub curr_color_op: u32,
    pub curr_color_op1: u32,
    pub curr_alpha_state: u32,
    pub curr_fog_state: u32,
    pub curr_clip_state: u32,
    pub scene_begun: bool,
    pub sleeping: bool,
    pub disable_sleeping: bool,
    pub truecolor_texture_format: D3DFormat,
    pub texture_pixel_format: D3DFormat,
    pub di: DirectInputState,
    pub queued_keys: Vec<u32>,
    pub queued_key_cursor: usize,
    pub window_messages_processed: u32,
}

impl Default for IGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl IGraph {
    /// Port of `IGraph::IGraph` (`LS3DF.dll` `0x1006bf80`, `ls3df/IGraph/IGraph.cpp`).
    pub fn new() -> Self {
        Self {
            init_is_ok: false,
            init_desc: IGraphInitDesc::default(),
            d3d_viewport: Ls3dViewport::default(),
            main_hwnd: 0,
            child_hwnd: 0,
            d3d8_active: false,
            device: D3dDeviceState::default(),
            max_texture_width: 0,
            max_texture_height: 0,
            vertex_vs: 0,
            lvertex_vs: 0,
            lvertex2_vs: 0,
            state_block: 0,
            app_name: String::from("LS3D"),
            sleep_app_name: String::new(),
            present_params: D3dPresentParams::default(),
            keyboard_data: vec![0u8; IGRAPH_NUM_KEYS],
            old_keyboard_data: vec![0u8; IGRAPH_NUM_KEYS],
            read_keys_buffer: vec![0u8; IGRAPH_READ_KEYS_MAX],
            key_buffer: vec![0u32; IGRAPH_KEY_BUFFER_SIZE],
            kb_init_flags: 0,
            kb_last_key: 0,
            kb_last_char: 0,
            kb_last_char1: 0,
            keyboard_init_is_ok: false,
            mouse_data: MouseState::default(),
            mouse_caps: MouseCaps::default(),
            mouse_init_is_ok: false,
            mouse_pos: Point { x: 0, y: 0 },
            mouse_mode: MOUSEMODE_NONE,
            left_handed_mouse: false,
            vb: DynamicVertexBuffer::default(),
            ib: DynamicIndexBuffer::default(),
            vb_pos: 0,
            ib_pos: 0,
            alpha_ref_value: 0x20,
            texture_uid: 0,
            cached_texture_capacity: 0x1000,
            uncached_texture_capacity: 0x1000,
            com_initialized: true,
            frame_section_initialized: true,
            cursor_clipped: false,
            hardware_caps: 0,
            curr_vertex_format: VF_LVERTEX,
            curr_alpha_op: D3DTOP_MODULATE,
            curr_color_op: D3DTOP_MODULATE,
            curr_color_op1: D3DTOP_DISABLE,
            curr_alpha_state: ALPHASTATE_NONE,
            curr_fog_state: 0,
            curr_clip_state: 1,
            scene_begun: false,
            sleeping: false,
            disable_sleeping: false,
            truecolor_texture_format: D3DFormat::A8R8G8B8,
            texture_pixel_format: D3DFormat::R5G6B5,
            di: DirectInputState::default(),
            queued_keys: Vec::new(),
            queued_key_cursor: 0,
            window_messages_processed: 0,
        }
    }

    /// Port of `IGraph::~IGraph` (`LS3DF.dll` `0x1006c1a0`, `ls3df/IGraph/IGraph.cpp`).
    pub fn destroy(&mut self, log: &mut DebugLog) {
        if self.init_is_ok {
            dbg_printf(log, "!! WARNING  IGraph was initialised, but not closed");
        }
        self.cursor_clipped = false;
        self.frame_section_initialized = false;
    }

    /// Port of `IGraph::CreateIShow` (`LS3DF.dll` `0x1006c1d0`, `ls3df/IGraph/IGraph.cpp`).
    pub fn create_ishow(&self) -> IShow {
        let client = self.client_rect();
        IShow::new(&self.init_desc, client)
    }

    /// Port of `IGraph::CreateITexture(void)` (`LS3DF.dll` `0x1006c230`, `ls3df/IGraph/IGraph.cpp`).
    pub fn create_itexture(&mut self) -> ITexture {
        let mut texture = ITexture::new();
        self.texture_uid = self.texture_uid.wrapping_add(1);
        texture.uid = self.texture_uid;
        if self.texture_uid >= 0x7fff {
            self.texture_uid = 0;
        }
        texture
    }

    /// Helper returning the client rectangle matching `IShow::SetRect(NULL)`.
    pub fn client_rect(&self) -> Rect {
        let (w, h) = if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
            (
                self.init_desc.child_rect.right,
                self.init_desc.child_rect.bottom,
            )
        } else if self.init_desc.width > 0 && self.init_desc.height > 0 {
            (self.init_desc.width, self.init_desc.height)
        } else {
            (640, 480)
        };
        Rect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        }
    }

    /// Helper matching `IGraph::SetAppName`.
    pub fn set_app_name(&mut self, name: &str) {
        if self.app_name != name {
            self.app_name.clear();
            self.app_name.push_str(name);
        }
    }

    /// Helper matching `IGraph::Close` (lightweight state teardown used by `WindowProc` `WM_CLOSE`).
    pub fn close(&mut self) {
        self.cursor_clipped = false;
        self.left_handed_mouse = false;
        self.keyboard_close();
        self.mouse_close();
        self.vb = DynamicVertexBuffer::default();
        self.ib = DynamicIndexBuffer::default();
        self.hardware_caps = 0;
        self.max_texture_width = 0;
        self.max_texture_height = 0;
        self.di.initialized = false;
        if self.device.active {
            if self.state_block != 0 {
                self.device.delete_state_block(self.state_block);
                self.state_block = 0;
            }
            self.device.active = false;
        }
        if self.d3d8_active {
            self.d3d8_active = false;
            self.com_initialized = false;
        }
        self.init_is_ok = false;
    }

    /// Helper matching `IGraph::KeyboardClose`.
    pub fn keyboard_close(&mut self) {
        if self.di.keyboard_device {
            self.di.keyboard_acquired = false;
            self.di.keyboard_device = false;
        }
        self.keyboard_init_is_ok = false;
    }

    /// Helper matching `IGraph::MouseClose`.
    pub fn mouse_close(&mut self) {
        if self.di.mouse_device {
            self.di.mouse_acquired = false;
            self.di.mouse_device = false;
        }
        self.mouse_mode = MOUSEMODE_NONE;
        self.mouse_data = MouseState::default();
        self.mouse_init_is_ok = false;
    }

    /// Helper matching `IGraph::ClearCharBuffer`.
    pub fn clear_char_buffer(&mut self) {
        self.key_buffer.fill(0);
    }

    /// Helper matching `IGraph::UpdateKeyboardData`.
    pub fn update_keyboard_data(&mut self) -> Ls3dResult {
        if !self.di.keyboard_device {
            return Ls3dResult::ErrNotInitialized;
        }
        let prev_len = self.old_keyboard_data.len().min(self.keyboard_data.len());
        self.old_keyboard_data[..prev_len].copy_from_slice(&self.keyboard_data[..prev_len]);
        self.old_keyboard_data[prev_len..].fill(0);
        self.keyboard_data.fill(0);
        let copy_len = self
            .di
            .keyboard_snapshot
            .len()
            .min(self.keyboard_data.len());
        self.keyboard_data[..copy_len].copy_from_slice(&self.di.keyboard_snapshot[..copy_len]);
        Ls3dResult::Ok
    }

    /// Helper matching `IGraph::ReadKey` for video playback key-press checks.
    pub fn read_key(&mut self) -> u32 {
        if let Some(&k) = self.queued_keys.get(self.queued_key_cursor) {
            self.queued_key_cursor += 1;
            return k;
        }
        if (self.kb_init_flags & KBINIT_WINMESSAGES) != 0 {
            let key = self.kb_last_key;
            self.kb_last_key = 0;
            self.kb_last_char = self.kb_last_char1;
            self.kb_last_char1 = 0;
            return key;
        }
        for i in 0..self.keyboard_data.len().min(self.old_keyboard_data.len()) {
            if (self.keyboard_data[i] & 0x80) == 0 || self.old_keyboard_data[i] != 0 {
                continue;
            }
            // Skip Ctrl / Shift / Alt DIK scancodes (0x1D, 0x9D, 0x2A, 0x36, 0x38, 0xB8).
            if matches!(i, 0x1D | 0x9D | 0x2A | 0x36 | 0x38 | 0xB8) {
                continue;
            }
            return i as u32;
        }
        0
    }

    /// Helper matching `IGraph::ProcessWinMessages` for polling loops.
    pub fn process_win_messages(&mut self) {
        self.window_messages_processed = self.window_messages_processed.saturating_add(1);
    }

    /// Helper matching `IGraph::UpdateMouseData` for `MouseInit` button release loop.
    pub fn update_mouse_data(&mut self) -> Ls3dResult {
        if !self.di.mouse_device {
            return Ls3dResult::ErrNotInitialized;
        }
        if let Some(&sample) = self.di.mouse_poll_queue.get(self.di.mouse_poll_cursor) {
            self.di.mouse_poll_cursor += 1;
            self.mouse_data = sample;
        } else {
            self.mouse_data = MouseState::default();
        }
        if self.mouse_caps.axes < 3 {
            self.mouse_data.lz = 0;
        }
        if self.mouse_mode != MOUSEMODE_CURSOR {
            self.mouse_pos.x = self.mouse_pos.x.saturating_add(self.mouse_data.lx);
            self.mouse_pos.y = self.mouse_pos.y.saturating_add(self.mouse_data.ly);
        }
        if self.left_handed_mouse {
            self.mouse_data.buttons.swap(0, 1);
        }
        Ls3dResult::Ok
    }

    /// Helper matching `IGraph::SetTexture`.
    pub fn set_texture(&mut self, texture: Option<&ITexture>) -> bool {
        self.device.current_texture = texture.map(|t| t.uid);
        true
    }

    /// Helper matching `IGraph::Clear`, `BeginScene`, `EndScene`, `Present`.
    pub fn clear(&mut self, _color: u32, _z: f32, _flags: u32) {
        self.device.clear_count = self.device.clear_count.saturating_add(1);
    }

    pub fn begin_scene(&mut self) {
        if !self.scene_begun {
            self.scene_begun = true;
            self.device.in_scene = true;
        }
    }

    pub fn end_scene(&mut self) {
        self.scene_begun = false;
        self.device.in_scene = false;
    }

    pub fn present(&mut self) {
        self.device.present_count = self.device.present_count.saturating_add(1);
    }

    /// Helper matching `IGraph::DrawPrimitiveList` used by `IShow::RenderCurrentFrame`.
    pub fn draw_primitive_list(
        &mut self,
        prim_type: PrimitiveType,
        num_prims: u32,
        verts: DrawVertexSlice<'_>,
        stream: StreamType,
    ) -> Ls3dResult {
        if num_prims == 0 {
            return Ls3dResult::Ok;
        }
        let Some(d3d_type) = map_primitive_type(prim_type) else {
            return Ls3dResult::ErrInvalidParams;
        };
        let stride = match stream {
            StreamType::LVertex => {
                if self.curr_vertex_format != VF_LVERTEX {
                    self.curr_vertex_format = VF_LVERTEX;
                    self.device.set_vertex_shader(self.lvertex_vs);
                }
                24
            }
            StreamType::TlVertex => {
                if self.curr_vertex_format != VF_TLVERTEX {
                    self.curr_vertex_format = VF_TLVERTEX;
                    self.device.set_vertex_shader(D3DFVF_TLVERTEX);
                }
                32
            }
            StreamType::Invalid => return Ls3dResult::ErrInvalidParams,
        };
        let num_verts = match verts {
            DrawVertexSlice::LVertices(v) => v.len() as u32,
            DrawVertexSlice::TlVertices(v) => v.len() as u32,
        };
        if self.device.fail_draw_up {
            return Ls3dResult::ErrGeneric;
        }
        self.device.draw_calls.push(DrawCallRecord {
            indexed: false,
            user_pointer: true,
            primitive_type: d3d_type,
            num_verts,
            start_index: 0,
            base_vertex_index: 0,
            num_prims,
            stride,
            texture_uid: self.device.current_texture,
        });
        Ls3dResult::Ok
    }

    /// Port of `IGraph::DrawIndexedPrimitiveList` (`LS3DF.dll` `0x1006d750`,
    /// `ls3df/IGraph/IGraph.cpp`).
    ///
    /// Draws indexed primitives either through the dynamic vertex/index ring buffers (for
    /// `LS3D_STREAM_LVERTEX` when `HWCAPS_HWTL` is enabled) or via user-pointer draw calls.
    pub fn draw_indexed_primitive_list(
        &mut self,
        prim_type: PrimitiveType,
        num_verts: u32,
        indices: &[u16],
        num_prims: u32,
        verts: DrawVertexSlice<'_>,
        stream: StreamType,
    ) -> Ls3dResult {
        if num_prims == 0 {
            return Ls3dResult::Ok;
        }
        let Some(d3d_type) = map_primitive_type(prim_type) else {
            return Ls3dResult::ErrInvalidParams;
        };

        let num_verts_usize = num_verts as usize;
        let Some(num_indices_usize) = (num_prims as usize).checked_mul(3) else {
            return Ls3dResult::ErrInvalidParams;
        };

        let stride = match stream {
            StreamType::LVertex => {
                let DrawVertexSlice::LVertices(lverts) = verts else {
                    return Ls3dResult::ErrInvalidParams;
                };
                if (self.hardware_caps & HWCAPS_HWTL) != 0 {
                    if !self.vb.allocated || !self.ib.allocated {
                        return Ls3dResult::ErrNotInitialized;
                    }
                    if num_verts_usize > lverts.len()
                        || num_indices_usize > indices.len()
                        || num_verts_usize > IGRAPH_VB_SIZE
                        || num_indices_usize > IGRAPH_IB_SIZE
                    {
                        return Ls3dResult::ErrInvalidParams;
                    }

                    // Validate BOTH VB and IB ring-buffer ranges before mutating any state.
                    let vb_fits = self
                        .vb_pos
                        .checked_add(num_verts_usize)
                        .is_some_and(|end| end < IGRAPH_VB_SIZE);
                    let next_vb_pos = if vb_fits { self.vb_pos } else { 0 };
                    let Some(vb_dst_start) = self.vb.base.checked_add(next_vb_pos) else {
                        return Ls3dResult::ErrInvalidParams;
                    };
                    let Some(vb_dst_end) = vb_dst_start.checked_add(num_verts_usize) else {
                        return Ls3dResult::ErrInvalidParams;
                    };
                    if vb_dst_end > self.vb.vertices.len() {
                        return Ls3dResult::ErrInvalidParams;
                    }

                    let ib_fits = self
                        .ib_pos
                        .checked_add(num_indices_usize)
                        .is_some_and(|end| end < IGRAPH_IB_SIZE);
                    let next_ib_pos = if ib_fits { self.ib_pos } else { 0 };
                    let Some(ib_dst_start) = self.ib.base.checked_add(next_ib_pos) else {
                        return Ls3dResult::ErrInvalidParams;
                    };
                    let Some(ib_dst_end) = ib_dst_start.checked_add(num_indices_usize) else {
                        return Ls3dResult::ErrInvalidParams;
                    };
                    if ib_dst_end > self.ib.indices.len() {
                        return Ls3dResult::ErrInvalidParams;
                    }

                    // Dynamic VB ring-buffer lock: NOOVERWRITE while fitting, else DISCARD & reset.
                    if vb_fits {
                        self.vb.nooverwrite_locks = self.vb.nooverwrite_locks.saturating_add(1);
                    } else {
                        self.vb.discard_locks = self.vb.discard_locks.saturating_add(1);
                        self.vb_pos = 0;
                    }
                    self.vb.vertices[vb_dst_start..vb_dst_end]
                        .copy_from_slice(&lverts[..num_verts_usize]);

                    // Dynamic IB ring-buffer lock: NOOVERWRITE while fitting, else DISCARD & reset.
                    if ib_fits {
                        self.ib.nooverwrite_locks = self.ib.nooverwrite_locks.saturating_add(1);
                    } else {
                        self.ib.discard_locks = self.ib.discard_locks.saturating_add(1);
                        self.ib_pos = 0;
                    }
                    self.ib.indices[ib_dst_start..ib_dst_end]
                        .copy_from_slice(&indices[..num_indices_usize]);

                    if self.curr_vertex_format != VF_LVERTEX {
                        self.curr_vertex_format = VF_LVERTEX;
                        self.device.set_vertex_shader(self.lvertex_vs);
                    }
                    self.device.stream_source = Some((self.vb.id, 24));
                    self.device.index_source = Some((self.ib.id, vb_dst_start));
                    self.device.draw_calls.push(DrawCallRecord {
                        indexed: true,
                        user_pointer: false,
                        primitive_type: d3d_type,
                        num_verts,
                        start_index: ib_dst_start,
                        base_vertex_index: vb_dst_start,
                        num_prims,
                        stride: 24,
                        texture_uid: self.device.current_texture,
                    });

                    if self
                        .vb_pos
                        .checked_add(num_verts_usize)
                        .is_some_and(|end| end < IGRAPH_VB_SIZE)
                    {
                        self.vb_pos += num_verts_usize;
                    }
                    if self
                        .ib_pos
                        .checked_add(num_indices_usize)
                        .is_some_and(|end| end < IGRAPH_IB_SIZE)
                    {
                        self.ib_pos += num_indices_usize;
                    }
                    return Ls3dResult::Ok;
                }

                if self.curr_vertex_format != VF_LVERTEX {
                    self.curr_vertex_format = VF_LVERTEX;
                    self.device.set_vertex_shader(self.lvertex_vs);
                }
                24usize
            }
            StreamType::TlVertex => {
                if !matches!(verts, DrawVertexSlice::TlVertices(_)) {
                    return Ls3dResult::ErrInvalidParams;
                }
                if self.curr_vertex_format != VF_TLVERTEX {
                    self.curr_vertex_format = VF_TLVERTEX;
                    self.device.set_vertex_shader(D3DFVF_TLVERTEX);
                }
                32usize
            }
            StreamType::Invalid => return Ls3dResult::ErrInvalidParams,
        };

        if self.device.fail_draw_up {
            return Ls3dResult::ErrGeneric;
        }
        self.device.draw_calls.push(DrawCallRecord {
            indexed: true,
            user_pointer: true,
            primitive_type: d3d_type,
            num_verts,
            start_index: 0,
            base_vertex_index: 0,
            num_prims,
            stride,
            texture_uid: self.device.current_texture,
        });
        Ls3dResult::Ok
    }

    /// Port of `IGraph::KeyboardInit` (`LS3DF.dll` `0x100716a0`, `ls3df/IGraph/IGraph.cpp`).
    pub fn keyboard_init(&mut self, flags: u32, log: &mut DebugLog) -> Ls3dResult {
        self.keyboard_close();
        self.kb_init_flags = flags;

        if !self.di.initialized || self.di.fail_keyboard_create {
            dx_error(log, E_FAIL, 3786);
            return Ls3dResult::ErrGeneric;
        }
        self.di.keyboard_device = true;

        if self.di.fail_keyboard_format {
            dx_error(log, E_FAIL, 3789);
            return Ls3dResult::ErrGeneric;
        }
        self.di.keyboard_data_format_set = true;

        if self.di.fail_keyboard_coop {
            dx_error(log, E_FAIL, 3799);
            return Ls3dResult::ErrGeneric;
        }
        self.di.keyboard_coop_level = if (self.kb_init_flags & KBINIT_EXCLUSIVE) != 0 {
            DISCL_EXCLUSIVE | DISCL_FOREGROUND
        } else {
            DISCL_NONEXCLUSIVE | DISCL_FOREGROUND
        };

        self.di.keyboard_acquired = true;
        self.keyboard_init_is_ok = true;
        let _ = self.update_keyboard_data();
        let prev_len = self.old_keyboard_data.len().min(self.keyboard_data.len());
        self.old_keyboard_data[..prev_len].copy_from_slice(&self.keyboard_data[..prev_len]);
        self.old_keyboard_data[prev_len..].fill(0);
        self.kb_last_key = 0;
        self.kb_last_char1 = 0;
        self.kb_last_char = 0;
        self.clear_char_buffer();
        Ls3dResult::Ok
    }

    /// Port of `IGraph::MouseInit` (`LS3DF.dll` `0x10071ca0`, `ls3df/IGraph/IGraph.cpp`).
    ///
    /// When `mode == MOUSEMODE_NONE (-1)`, returns the current `mouse_mode` without reinitializing.
    /// When switching from `MOUSEMODE_CURSOR` to `MOUSEMODE_EXCLUSIVE`, drains messages/mouse state
    /// until mouse buttons 0, 1, and 2 are released.
    pub fn mouse_init(&mut self, mode: i32, log: &mut DebugLog) -> i32 {
        if mode == MOUSEMODE_NONE {
            return self.mouse_mode;
        }
        if self.di.mouse_device
            && self.mouse_mode == MOUSEMODE_CURSOR
            && mode == MOUSEMODE_EXCLUSIVE
        {
            for _ in 0..MAX_MOUSE_RELEASE_SPIN_STEPS {
                self.process_win_messages();
                let _ = self.update_mouse_data();
                if (self.mouse_data.buttons[0] & 0x80) == 0
                    && (self.mouse_data.buttons[1] & 0x80) == 0
                    && (self.mouse_data.buttons[2] & 0x80) == 0
                {
                    break;
                }
            }
        }
        self.mouse_close();

        if !self.di.initialized || self.di.fail_mouse_create {
            dx_error(log, E_FAIL, 4451);
            return Ls3dResult::ErrGeneric as i32;
        }
        self.di.mouse_device = true;
        self.mouse_caps = self.di.mouse_caps;

        if self.di.fail_mouse_format {
            dx_error(log, E_FAIL, 4460);
            return Ls3dResult::ErrGeneric as i32;
        }
        self.di.mouse_data_format_set = true;

        if self.di.fail_mouse_coop {
            dx_error(log, E_FAIL, 4470);
            return Ls3dResult::ErrGeneric as i32;
        }
        self.di.mouse_coop_level = if mode == MOUSEMODE_CURSOR {
            DISCL_NONEXCLUSIVE | DISCL_FOREGROUND
        } else {
            DISCL_EXCLUSIVE | DISCL_FOREGROUND
        };

        self.di.mouse_acquired = true;
        self.mouse_mode = mode;
        self.mouse_init_is_ok = true;
        Ls3dResult::Ok as i32
    }
}

fn map_primitive_type(prim_type: PrimitiveType) -> Option<D3dPrimitiveType> {
    match prim_type {
        PrimitiveType::PointList | PrimitiveType::PointSprite => Some(D3dPrimitiveType::PointList),
        PrimitiveType::LineList => Some(D3dPrimitiveType::LineList),
        PrimitiveType::LineStrip => Some(D3dPrimitiveType::LineStrip),
        PrimitiveType::TriangleList => Some(D3dPrimitiveType::TriangleList),
        PrimitiveType::TriangleStrip => Some(D3dPrimitiveType::TriangleStrip),
        PrimitiveType::TriangleFan => Some(D3dPrimitiveType::TriangleFan),
        PrimitiveType::Invalid => None,
    }
}

fn dx_error(log: &mut DebugLog, hr: i32, line: i32) {
    let msg = format!(
        "!! Error detected: 0x{:08x}, File: IGraph/IGraph.cpp, Line: {} !!",
        hr as u32, line
    );
    dbg_printf(log, &msg);
}

// ---------------------------------------------------------------------------
// 4. `WindowProc` and `ResetDevice` (`IGraph.cpp`)
// ---------------------------------------------------------------------------

/// External Win32 / driver hooks observed by [`window_proc`].
#[derive(Debug, Clone)]
pub struct WindowHost {
    pub foreground_hwnd: usize,
    pub child_hwnds: Vec<usize>,
    pub i3d_is_init: bool,
    pub render_states: Vec<i32>,
    pub replayed_render_states: Vec<(usize, i32)>,
    pub has_render_thread: bool,
    pub render_thread_suspended: bool,
    pub quit_posted: Option<i32>,
    pub def_window_proc_calls: u32,
}

impl Default for WindowHost {
    fn default() -> Self {
        Self {
            foreground_hwnd: 0,
            child_hwnds: Vec::new(),
            i3d_is_init: false,
            render_states: vec![0; RS_LAST],
            replayed_render_states: Vec::new(),
            has_render_thread: false,
            render_thread_suspended: false,
            quit_posted: None,
            def_window_proc_calls: 0,
        }
    }
}

impl WindowHost {
    fn replay_render_states(&mut self) {
        for i in 0..self.render_states.len().min(RS_LAST) {
            let value = self.render_states[i];
            self.render_states[i] = -1;
            self.replayed_render_states.push((i, value));
            self.render_states[i] = value;
        }
    }
}

/// Result returned by [`window_proc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowProcResult {
    Handled(isize),
    DefaultProc(isize),
    ClosedAndExit(i32),
}

/// Port of `WindowProc` (`LS3DF.dll` `0x1006da60`, `ls3df/IGraph/IGraph.cpp`).
///
/// Handles `WM_DESTROY`, `WM_CLOSE`, `WM_ACTIVATE` (sleep mode title suffix `" ..zzZZ"`,
/// render-thread suspend/resume, and I3D render-state replay), `WM_ERASEBKGND`,
/// `WM_SYSKEYDOWN`/`WM_SYSKEYUP` (F10 / Alt context suppression), and `WM_SYSCOMMAND`
/// (screensaver / monitor power suppression).
pub fn window_proc(
    igraph: &mut IGraph,
    host: &mut WindowHost,
    _hwnd: usize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> WindowProcResult {
    match msg {
        WM_DESTROY => {
            host.quit_posted = Some(0);
        }
        WM_CLOSE => {
            igraph.close();
            return WindowProcResult::ClosedAndExit(0);
        }
        WM_ACTIVATE => {
            if igraph.disable_sleeping {
                if igraph.sleeping {
                    let restored = igraph.sleep_app_name.clone();
                    igraph.set_app_name(&restored);
                    igraph.sleeping = false;
                    if igraph.device.active {
                        host.replay_render_states();
                    }
                    if host.has_render_thread {
                        host.render_thread_suspended = false;
                    }
                }
            } else {
                let minimized = ((wparam >> 16) & 0xffff) != 0;
                let active = (wparam & 0xffff) != 0;
                if (igraph.init_desc.flags & IGRAPH_SLEEP) != 0 {
                    if minimized {
                        if !igraph.sleeping {
                            igraph.sleep_app_name = igraph.app_name.clone();
                            let sleep_title = format!("{} ..zzZZ", igraph.app_name);
                            igraph.set_app_name(&sleep_title);
                            igraph.sleeping = true;
                            if host.has_render_thread {
                                host.render_thread_suspended = true;
                            }
                        }
                    } else if igraph.sleeping {
                        if active {
                            let restored = igraph.sleep_app_name.clone();
                            igraph.set_app_name(&restored);
                            igraph.sleeping = false;
                            if igraph.device.active {
                                host.replay_render_states();
                            }
                            if host.has_render_thread {
                                host.render_thread_suspended = false;
                            }
                        }
                    } else if !active {
                        let fg = host.foreground_hwnd;
                        let is_child = host.child_hwnds.contains(&fg);
                        if !is_child && igraph.main_hwnd != fg {
                            igraph.sleep_app_name = igraph.app_name.clone();
                            let sleep_title = format!("{} ..zzZZ", igraph.app_name);
                            igraph.set_app_name(&sleep_title);
                            igraph.sleeping = true;
                            if host.has_render_thread {
                                host.render_thread_suspended = true;
                            }
                        }
                    }
                } else if igraph.sleeping {
                    let restored = igraph.sleep_app_name.clone();
                    igraph.set_app_name(&restored);
                    igraph.sleeping = false;
                    if igraph.device.active && host.i3d_is_init {
                        host.replay_render_states();
                    }
                    if host.has_render_thread {
                        host.render_thread_suspended = false;
                    }
                } else if igraph.device.active && host.i3d_is_init {
                    host.replay_render_states();
                }
            }
        }
        WM_ERASEBKGND => return WindowProcResult::Handled(0),
        WM_SYSKEYDOWN | WM_SYSKEYUP => {
            if wparam == VK_F10 || ((lparam as usize) & 0x2000_0000) != 0 {
                return WindowProcResult::Handled(1);
            }
        }
        WM_SYSCOMMAND => {
            let cmd = wparam & 0xfff0;
            if cmd == SC_SCREENSAVE || cmd == SC_MONITORPOWER {
                return WindowProcResult::Handled(1);
            }
        }
        _ => {}
    }

    host.def_window_proc_calls = host.def_window_proc_calls.saturating_add(1);
    WindowProcResult::DefaultProc(0)
}

/// External buffer-manager and managed-texture hooks used by [`reset_device`].
#[derive(Debug, Clone)]
pub struct ResetDeviceHost {
    pub freed_vram_vbuffers: u32,
    pub freed_vram_ibuffers: u32,
    pub released_managed_textures: u32,
    pub fail_vb_alloc: bool,
    pub fail_ib_alloc: bool,
    pub render_states: Vec<i32>,
    pub replayed_render_states: Vec<(usize, i32)>,
}

impl Default for ResetDeviceHost {
    fn default() -> Self {
        Self {
            freed_vram_vbuffers: 0,
            freed_vram_ibuffers: 0,
            released_managed_textures: 0,
            fail_vb_alloc: false,
            fail_ib_alloc: false,
            render_states: vec![0; RS_LAST],
            replayed_render_states: Vec::new(),
        }
    }
}

/// Port of `ResetDevice` (`LS3DF.dll` `0x1006e1a0`, `ls3df/IGraph/IGraph.cpp`).
///
/// Releases VRAM vertex/index buffers and managed textures, optionally resets the D3D8 device
/// and reallocates global dynamic buffers, recreates the three vertex shaders (`m_VertexVS`,
/// `m_LVertexVS`, `m_LVertex2VS`), and records the default state block.
pub fn reset_device(
    igraph: &mut IGraph,
    host: &mut ResetDeviceHost,
    log: &mut DebugLog,
    reset: bool,
) -> Ls3dResult {
    if !igraph.device.active {
        return Ls3dResult::ErrNotInitialized;
    }

    if igraph.state_block != 0 {
        igraph.device.delete_state_block(igraph.state_block);
    }
    host.freed_vram_vbuffers = host.freed_vram_vbuffers.saturating_add(1);
    host.freed_vram_ibuffers = host.freed_vram_ibuffers.saturating_add(1);

    if (igraph.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 {
        host.released_managed_textures = host.released_managed_textures.saturating_add(1);
    }

    if reset {
        if igraph.device.fail_reset {
            dx_error(log, E_FAIL, 1644);
            return Ls3dResult::ErrGeneric;
        }
        igraph.device.reset_count = igraph.device.reset_count.saturating_add(1);

        if (igraph.hardware_caps & HWCAPS_HWTL) != 0 && !igraph.vb.allocated {
            if host.fail_vb_alloc {
                dbg_printf(log, "Error creating Global Vertex Buffer !");
            } else {
                igraph.vb = DynamicVertexBuffer {
                    allocated: true,
                    id: 1,
                    base: 0,
                    vertices: vec![LVertex::default(); IGRAPH_VB_SIZE],
                    discard_locks: 0,
                    nooverwrite_locks: 0,
                };
            }
            if host.fail_ib_alloc {
                dbg_printf(log, "Error creating Global Index Buffer !");
            } else {
                igraph.ib = DynamicIndexBuffer {
                    allocated: true,
                    id: 1,
                    base: 0,
                    indices: vec![0u16; IGRAPH_IB_SIZE],
                    discard_locks: 0,
                    nooverwrite_locks: 0,
                };
            }
        }

        if igraph.device.active {
            for i in 0..host.render_states.len().min(RS_LAST) {
                let value = host.render_states[i];
                host.render_states[i] = -1;
                host.replayed_render_states.push((i, value));
                host.render_states[i] = value;
            }
        }
    }

    let hw_or_sw = if (igraph.hardware_caps & HWCAPS_HWTL) != 0 {
        0
    } else {
        D3DUSAGE_SOFTWAREPROCESSING
    };

    match igraph
        .device
        .create_vertex_shader(0, D3DUSAGE_SOFTWAREPROCESSING)
    {
        Ok(id) => igraph.vertex_vs = id,
        Err(hr) => {
            dx_error(log, hr, 1688);
            return Ls3dResult::ErrGeneric;
        }
    }
    match igraph.device.create_vertex_shader(1, hw_or_sw) {
        Ok(id) => igraph.lvertex_vs = id,
        Err(hr) => {
            dx_error(log, hr, 1697);
            return Ls3dResult::ErrGeneric;
        }
    }
    match igraph.device.create_vertex_shader(2, hw_or_sw) {
        Ok(id) => igraph.lvertex2_vs = id,
        Err(hr) => {
            dx_error(log, hr, 1707);
            return Ls3dResult::ErrGeneric;
        }
    }

    igraph.device.begin_state_block();
    igraph
        .device
        .set_render_state(D3DRS_TEXTUREFACTOR, 0xff00_ffff);
    igraph
        .device
        .set_render_state(D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
    igraph.device.set_render_state(D3DRS_FOGENABLE, 0);
    igraph
        .device
        .set_render_state(D3DRS_FOGEND, 300.0f32.to_bits());
    igraph
        .device
        .set_render_state(D3DRS_FOGSTART, 0.0f32.to_bits());
    igraph.device.set_render_state(D3DRS_FOGCOLOR, 0xffff_ffff);
    let fog_mode_state = if (igraph.hardware_caps & HWCAPS_TABLEFOG) != 0 {
        D3DRS_FOGTABLEMODE
    } else {
        D3DRS_FOGVERTEXMODE
    };
    igraph
        .device
        .set_render_state(fog_mode_state, D3DFOG_LINEAR);
    igraph.device.set_render_state(D3DRS_CLIPPING, 1);
    igraph.device.set_render_state(D3DRS_CULLMODE, D3DCULL_CCW);
    igraph.device.set_render_state(D3DRS_ALPHABLENDENABLE, 0);
    igraph.device.set_render_state(D3DRS_ALPHATESTENABLE, 0);
    igraph
        .device
        .set_render_state(D3DRS_ALPHAFUNC, D3DCMP_GREATEREQUAL);
    igraph
        .device
        .set_render_state(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
    igraph
        .device
        .set_render_state(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_TEXCOORDINDEX, 0);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_COLORARG2, D3DTA_DIFFUSE);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_TEXCOORDINDEX, 1);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_COLORARG1, D3DTA_TEXTURE);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_COLORARG2, D3DTA_CURRENT);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_COLOROP, D3DTOP_DISABLE);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_ALPHAARG2, D3DTA_CURRENT);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
    igraph.device.set_render_state(D3DRS_ZBIAS, 0);
    igraph
        .device
        .set_render_state(D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP);
    igraph
        .device
        .set_texture_stage_state(0, D3DTSS_ADDRESSV, D3DTADDRESS_WRAP);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP);
    igraph
        .device
        .set_texture_stage_state(1, D3DTSS_ADDRESSV, D3DTADDRESS_WRAP);
    igraph.device.set_render_state(D3DRS_LIGHTING, 0);
    igraph.device.set_render_state(D3DRS_NORMALIZENORMALS, 0);
    igraph.device.set_render_state(D3DRS_SPECULARENABLE, 0);
    igraph.device.set_render_state(D3DRS_COLORVERTEX, 1);
    igraph
        .device
        .set_render_state(D3DRS_SHADEMODE, D3DSHADE_GOURAUD);
    igraph.device.set_render_state(D3DRS_STENCILENABLE, 0);
    igraph.device.set_vertex_shader(igraph.lvertex_vs);
    igraph.state_block = igraph.device.end_state_block();

    igraph.scene_begun = false;
    Ls3dResult::Ok
}

// ---------------------------------------------------------------------------
// 5. `IShow` and `CTextureRenderer` (`IShow.cpp`, `IGraph.h`)
// ---------------------------------------------------------------------------

/// A movie tile backed by a single texture (`S_show_region` in `IGraph.h`).
#[derive(Debug, Clone)]
pub struct ShowRegion {
    pub texture: ITexture,
    pub verts: [TlVertex; 4],
    pub x: i32,
    pub y: i32,
    pub sx: i32,
    pub sy: i32,
}

/// Recorded Bink copy invocation for verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinkCopyRecord {
    pub dest_pitch: usize,
    pub dest_height: u32,
    pub src_x: i32,
    pub src_y: i32,
    pub src_w: i32,
    pub src_h: i32,
    pub flags: u32,
}

/// Safe model of an open Bink video (`BINK` in `bink.h`).
#[derive(Debug, Clone)]
pub struct BinkVideo {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub frame_num: u32,
    pub file_frame_rate: u32,
    pub file_frame_rate_div: u32,
    pub paused: bool,
    pub wait_flag: bool,
    pub closed: bool,
    pub frame_pixels_rgba: Vec<u8>,
    pub do_frame_calls: u32,
    pub next_frame_calls: u32,
    pub goto_calls: Vec<u32>,
    pub copy_records: Vec<BinkCopyRecord>,
}

impl BinkVideo {
    pub fn new(width: u32, height: u32, frames: u32) -> Self {
        let max_dim = u32::from(MAX_TEXTURE_DIM);
        let mut frame_pixels_rgba = Vec::new();
        let (eff_w, eff_h) = if width <= max_dim && height <= max_dim {
            if let Some(len) = (width as usize)
                .checked_mul(height as usize)
                .and_then(|px| px.checked_mul(4))
                .filter(|&bytes| bytes <= MAX_BINK_FRAME_BYTES)
            {
                if frame_pixels_rgba.try_reserve_exact(len).is_ok() {
                    frame_pixels_rgba.resize(len, 0);
                    (width, height)
                } else {
                    (0, 0)
                }
            } else {
                (0, 0)
            }
        } else {
            (0, 0)
        };
        Self {
            width: eff_w,
            height: eff_h,
            frames,
            frame_num: 1,
            file_frame_rate: 30,
            file_frame_rate_div: 1,
            paused: false,
            wait_flag: false,
            closed: false,
            frame_pixels_rgba,
            do_frame_calls: 0,
            next_frame_calls: 0,
            goto_calls: Vec::new(),
            copy_records: Vec::new(),
        }
    }
}

/// Safe model of the Ogg Vorbis PCM source (`OggVorbis_File`).
#[derive(Debug, Clone, Default)]
pub struct VorbisStream {
    pub pcm_bytes: Vec<u8>,
    pub read_cursor: usize,
    pub cleared: bool,
    pub read_chunk_limit: usize,
}

impl VorbisStream {
    pub fn new(pcm_bytes: Vec<u8>) -> Self {
        Self {
            pcm_bytes,
            read_cursor: 0,
            cleared: false,
            read_chunk_limit: OGG_READ_SIZE,
        }
    }

    /// Simulates `ov_read` returning up to `max_len.min(OGG_READ_SIZE)` bytes or `0` on EOF.
    pub fn ov_read(&mut self, dst: &mut [u8]) -> usize {
        if self.read_cursor >= self.pcm_bytes.len() {
            return 0;
        }
        let chunk_cap = self.read_chunk_limit.clamp(1, OGG_READ_SIZE);
        let avail = self.pcm_bytes.len() - self.read_cursor;
        let to_read = dst.len().min(avail).min(chunk_cap);
        dst[..to_read]
            .copy_from_slice(&self.pcm_bytes[self.read_cursor..self.read_cursor + to_read]);
        self.read_cursor += to_read;
        to_read
    }
}

/// Safe model of `IDirectSoundBuffer8` for Ogg streaming playback.
#[derive(Debug, Clone, Default)]
pub struct DirectSoundBuffer {
    pub data: Vec<u8>,
    pub play_cursor: usize,
    pub playing: bool,
    pub looping: bool,
    pub lock_fail: bool,
    pub lock_count: u32,
    pub unlock_count: u32,
}

impl DirectSoundBuffer {
    pub fn new(size: usize) -> Self {
        let mut data = Vec::new();
        if size <= MAX_DSOUND_BUFFER_BYTES && data.try_reserve_exact(size).is_ok() {
            data.resize(size, 0);
        }
        Self {
            data,
            play_cursor: 0,
            playing: false,
            looping: false,
            lock_fail: false,
            lock_count: 0,
            unlock_count: 0,
        }
    }
}

/// DirectShow filter pin media major type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaMajorType {
    Video,
    Audio,
    Other,
}

/// DirectShow pin descriptor for graph construction in `m_CreateCTextureRenderer`.
#[derive(Debug, Clone)]
pub struct FilterPin {
    pub name: String,
    pub media_types: Vec<MediaMajorType>,
}

/// DirectShow filter descriptor.
#[derive(Debug, Clone)]
pub struct GraphFilter {
    pub name: String,
    pub pins: Vec<FilterPin>,
    pub ref_count: u32,
}

/// DirectShow media state / graph builder model.
#[derive(Debug, Clone, Default)]
pub struct DirectShowGraph {
    pub running: bool,
    pub paused: bool,
    pub stopped: bool,
    pub position_100ns: i64,
    pub queued_events: Vec<i32>,
    pub event_cursor: usize,
    pub filters: Vec<GraphFilter>,
    pub connections: Vec<(String, String)>,
    pub connected_video_size: Option<(u32, u32, u16)>,
    pub splitter_on_connect: Option<GraphFilter>,
    pub last_splitter: Option<GraphFilter>,
    pub fail_create_renderer: bool,
    pub fail_add_renderer: bool,
    pub fail_add_source: bool,
    pub fail_find_in_pin: bool,
    pub fail_find_out_pin: bool,
    pub fail_connect_video: bool,
    pub fail_create_sound_renderer: bool,
    pub fail_find_audio_in_pin: bool,
    pub fail_connect_audio: bool,
}

/// DirectShow event codes (`EC_COMPLETE`, `EC_USERABORT`, `EC_PAUSED`).
pub const EC_COMPLETE: i32 = 0x01;
pub const EC_USERABORT: i32 = 0x02;
pub const EC_PAUSED: i32 = 0x0E;

/// Safe model of `CTextureRenderer` (`IShow.cpp` / `IGraph.h`).
#[derive(Debug, Clone, Default)]
pub struct CTextureRenderer {
    pub vid_width: u32,
    pub vid_height: u32,
    pub vid_pitch: u32,
    pub sound_renderer: Option<GraphFilter>,
    pub texture_format: D3DFormat,
    pub destroyed: bool,
    pub sound_renderer_released: bool,
}

impl CTextureRenderer {
    /// Creates a new texture renderer matching `CTextureRenderer::CTextureRenderer`.
    pub fn new() -> Self {
        Self {
            vid_width: 0,
            vid_height: 0,
            vid_pitch: 0,
            sound_renderer: None,
            texture_format: D3DFormat::Unknown,
            destroyed: false,
            sound_renderer_released: false,
        }
    }

    /// Configures video dimensions and pitch (`CTextureRenderer::SetMediaType`), creating regions.
    pub fn set_media_type(
        &mut self,
        width: u32,
        height: i32,
        bit_count: u16,
        show: &mut IShow,
        igraph: &mut IGraph,
    ) -> i32 {
        let abs_height = height.unsigned_abs();
        self.vid_width = width;
        self.vid_height = abs_height;
        self.vid_pitch = if bit_count == 32 {
            width.saturating_mul(4)
        } else if width > 0 && ((width - 1) / 2 == width / 2) {
            width.saturating_mul(2).saturating_add(2)
        } else {
            width.saturating_mul(2)
        };
        self.texture_format = create_regions(width as i32, abs_height as i32, show, igraph);
        if self.texture_format != D3DFormat::Unknown {
            S_OK
        } else {
            -1
        }
    }

    /// Port of ``CTextureRenderer::`scalar deleting destructor'`` (`LS3DF.dll` `0x100753e0`,
    /// `ls3df/IGraph/IGraph.h`).
    ///
    /// Runs `CTextureRenderer::~CTextureRenderer` (releasing `m_pSoundRenderer` if present) and
    /// returns `true` when `flags & 1 != 0` (the scalar-deleting heap-free bit).
    pub fn scalar_deleting_destructor(&mut self, flags: u32) -> bool {
        if let Some(mut snd) = self.sound_renderer.take() {
            snd.ref_count = snd.ref_count.saturating_sub(1);
            self.sound_renderer_released = true;
        }
        self.destroyed = true;
        (flags & 1) != 0
    }

    /// Port of `CTextureRenderer::DoRenderSample` (`LS3DF.dll` `0x100755c0`,
    /// `ls3df/IGraph/IShow.cpp`).
    ///
    /// Copies bottom-up RGB32 or RGB16 (565/555) sample rows into each movie region's texture,
    /// marks dirty rects, and increments `show.decoded_frame_num`.
    pub fn do_render_sample(
        &mut self,
        show: &mut IShow,
        sample_pixels: &[u8],
        log: &mut DebugLog,
    ) -> i32 {
        let vid_height = self.vid_height as usize;
        let vid_pitch = self.vid_pitch as usize;

        for idx in (0..show.region_list.len()).rev() {
            let region = &mut show.region_list[idx];
            let (dst_pixels, dst_pitch) = region.texture.lock();
            match self.texture_format {
                D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
                    copy_bottom_up_region(
                        sample_pixels,
                        vid_height,
                        vid_pitch,
                        dst_pixels,
                        dst_pitch,
                        region.x,
                        region.y,
                        region.sx,
                        region.sy,
                        4,
                    );
                }
                D3DFormat::R5G6B5 | D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
                    copy_bottom_up_region(
                        sample_pixels,
                        vid_height,
                        vid_pitch,
                        dst_pixels,
                        dst_pitch,
                        region.x,
                        region.y,
                        region.sx,
                        region.sy,
                        2,
                    );
                }
                other => {
                    let msg = format!(
                        "IShow::DoRenderSample() - ERROR! Unsuppoted destination texture format: {} !",
                        other.format_name()
                    );
                    dbg_printf(log, &msg);
                }
            }
            region.texture.unlock();
            region.texture.add_dirty_rect();
        }
        show.decoded_frame_num = show.decoded_frame_num.saturating_add(1);
        S_OK
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_bottom_up_region(
    src: &[u8],
    vid_height: usize,
    vid_pitch: usize,
    dst: &mut [u8],
    dst_pitch: usize,
    region_x: i32,
    region_y: i32,
    region_sx: i32,
    region_sy: i32,
    bpp: usize,
) {
    if region_x < 0 || region_y < 0 || region_sx <= 0 || region_sy <= 0 || bpp == 0 {
        return;
    }
    let rx = region_x as usize;
    let ry = region_y as usize;
    let sx = region_sx as usize;
    let sy = region_sy as usize;
    let Some(row_bytes) = sx.checked_mul(bpp) else {
        return;
    };
    let Some(x_byte_off) = rx.checked_mul(bpp) else {
        return;
    };
    if row_bytes > dst_pitch {
        return;
    }

    for row in 0..sy {
        let Some(src_row) = vid_height
            .checked_sub(ry)
            .and_then(|v| v.checked_sub(1))
            .and_then(|v| v.checked_sub(row))
        else {
            break;
        };
        let Some(src_start) = src_row
            .checked_mul(vid_pitch)
            .and_then(|v| v.checked_add(x_byte_off))
        else {
            break;
        };
        let Some(src_end) = src_start.checked_add(row_bytes) else {
            break;
        };
        let Some(dst_start) = row.checked_mul(dst_pitch) else {
            break;
        };
        let Some(dst_end) = dst_start.checked_add(row_bytes) else {
            break;
        };
        if let (Some(src_slice), Some(dst_slice)) =
            (src.get(src_start..src_end), dst.get_mut(dst_start..dst_end))
        {
            dst_slice.copy_from_slice(src_slice);
        }
    }
}

/// Video and Ogg Vorbis playback controller (`IShow` in `IGraph.h` / `IShow.cpp`).
#[derive(Debug, Clone)]
pub struct IShow {
    pub graph_builder: Option<DirectShowGraph>,
    pub has_media_control: bool,
    pub has_media_seeking: bool,
    pub has_basic_audio: bool,
    pub has_media_event: bool,
    pub bink: Option<BinkVideo>,
    pub init: bool,
    pub ref_count: i32,
    pub flags: u32,
    pub rect: Rect,
    pub volume: f32,
    pub region_list: Vec<ShowRegion>,
    pub texture_renderer: Option<CTextureRenderer>,
    pub decoded_frame_num: i32,
    pub stream: i32,
    pub stream_init: bool,
    pub stream_paused: bool,
    pub stream_done: bool,
    pub thread_id: u32,
    pub has_thread: bool,
    pub has_event: bool,
    pub ds_buffer: Option<DirectSoundBuffer>,
    pub has_ds_notify: bool,
    pub notify_count: i32,
    pub write_pos: usize,
    pub buffer_size: usize,
    pub filling: bool,
    pub vorbis_file: Option<VorbisStream>,
    pub dta_handle: i32,
    pub destroyed: bool,
    pub com_release_order: Vec<&'static str>,
    pub idle_sleeps: u32,
}

impl IShow {
    /// Port of `IShow::IShow` (`LS3DF.dll` `0x100733a0`, `ls3df/IGraph/IShow.cpp`).
    pub fn new(_init_desc: &IGraphInitDesc, client_rect: Rect) -> Self {
        let mut show = Self {
            graph_builder: None,
            has_media_control: false,
            has_media_seeking: false,
            has_basic_audio: false,
            has_media_event: false,
            bink: None,
            init: false,
            ref_count: 1,
            flags: 0,
            rect: Rect::default(),
            volume: 1.0,
            region_list: Vec::new(),
            texture_renderer: None,
            decoded_frame_num: 0,
            stream: -1,
            stream_init: false,
            stream_paused: false,
            stream_done: false,
            thread_id: 0,
            has_thread: false,
            has_event: false,
            ds_buffer: None,
            has_ds_notify: false,
            notify_count: 0,
            write_pos: 0,
            buffer_size: 0,
            filling: false,
            vorbis_file: None,
            dta_handle: DTA_INVALID_HANDLE,
            destroyed: false,
            com_release_order: Vec::new(),
            idle_sleeps: 0,
        };
        show.set_rect(None, client_rect);
        show.decoded_frame_num = 0;
        show
    }

    /// Port of `IShow::~IShow` (`LS3DF.dll` `0x100734c0`, `ls3df/IGraph/IShow.cpp`).
    ///
    /// Closes active media and audio stream, then releases DirectShow interfaces in exact
    /// original order: `IMediaSeeking`, `IMediaControl`, `IMediaEvent`, `IBasicAudio`, `IGraphBuilder`.
    pub fn destroy(&mut self) {
        self.close();
        self.close_stream();
        if self.has_media_seeking {
            self.has_media_seeking = false;
            self.com_release_order.push("IMediaSeeking");
        }
        if self.has_media_control {
            self.has_media_control = false;
            self.com_release_order.push("IMediaControl");
        }
        if self.has_media_event {
            self.has_media_event = false;
            self.com_release_order.push("IMediaEvent");
        }
        if self.has_basic_audio {
            self.has_basic_audio = false;
            self.com_release_order.push("IBasicAudio");
        }
        if self.graph_builder.take().is_some() {
            self.com_release_order.push("IGraphBuilder");
        }
        self.destroyed = true;
    }

    /// Port of `IShow::Release` (`LS3DF.dll` `0x10073580`, `ls3df/IGraph/IShow.cpp`).
    pub fn release(&mut self, log: &mut DebugLog) -> i32 {
        self.close();
        self.ref_count = self.ref_count.saturating_sub(1);
        if self.ref_count < 0 {
            let msg = format!(
                "!! m_RefCount  IShow this:0x{:x}",
                self as *const Self as usize
            );
            dbg_printf(log, &msg);
            return 0;
        }
        if self.ref_count == 0 {
            self.destroy();
            return 0;
        }
        self.ref_count
    }

    /// Helper matching `IShow::CloseStream`.
    pub fn close_stream(&mut self) {
        self.stream = -1;
        self.stream_init = false;
        self.stream_paused = false;
        self.stream_done = false;
    }

    /// Helper matching `IShow::SetRect`.
    pub fn set_rect(&mut self, rc: Option<Rect>, client_rect: Rect) -> Ls3dResult {
        self.rect = rc.unwrap_or(client_rect);
        self.prepare_verts();
        Ls3dResult::Ok
    }

    /// Helper matching `IShow::m_PrepareVerts` with zero-dimension guards.
    pub fn prepare_verts(&mut self) {
        let (vid_w, vid_h) = if let Some(bink) = &self.bink {
            (bink.width, bink.height)
        } else if let Some(tr) = &self.texture_renderer {
            (tr.vid_width, tr.vid_height)
        } else {
            return;
        };
        if vid_w == 0 || vid_h == 0 {
            return;
        }
        let scale_x = self.rect.right as f32 / vid_w as f32;
        let scale_y = self.rect.bottom as f32 / vid_h as f32;
        if !scale_x.is_finite() || !scale_y.is_finite() {
            return;
        }

        for region in self.region_list.iter_mut().rev() {
            let x0 = region.x as f32 * scale_x + self.rect.left as f32;
            let y0 = region.y as f32 * scale_y + self.rect.top as f32;
            let x1 = region.x.saturating_add(region.sx) as f32 * scale_x + self.rect.left as f32;
            let y1 = region.y.saturating_add(region.sy) as f32 * scale_y + self.rect.top as f32;
            let u1 = if region.texture.width > 0 {
                region.sx as f32 / f32::from(region.texture.width)
            } else {
                0.0
            };
            let v1 = if region.texture.height > 0 {
                region.sy as f32 / f32::from(region.texture.height)
            } else {
                0.0
            };

            region.verts[0] = TlVertex {
                x: x0,
                y: y0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: 0.0,
                v: 0.0,
            };
            region.verts[1] = TlVertex {
                x: x1,
                y: y0,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: u1,
                v: 0.0,
            };
            region.verts[2] = TlVertex {
                x: x0,
                y: y1,
                z: 0.0,
                rhw: 1.0,
                diffuse: 0xffff_ffff,
                specular: 0,
                u: 0.0,
                v: v1,
            };
            region.verts[3] = TlVertex {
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

    /// Helper matching `IShow::SetCurrentPos`.
    pub fn set_current_pos(&mut self, pos_ms: u32) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if let Some(bink) = &mut self.bink {
            let denom = bink.file_frame_rate as f32 * 0.001;
            let frame = if denom > 0.0 && denom.is_finite() {
                let raw = (bink.file_frame_rate_div as f64 * f64::from(pos_ms)) / f64::from(denom);
                if raw.is_finite() && raw >= 0.0 {
                    raw.min(f64::from(u32::MAX)) as u32
                } else {
                    0
                }
            } else {
                0
            };
            bink.frame_num = frame;
            bink.goto_calls.push(frame);
            return Ls3dResult::Ok;
        }
        if (self.flags & ISHOW_OGG) != 0 {
            if (self.flags & ISHOW_PLAYING) != 0 {
                if let Some(ds) = &mut self.ds_buffer {
                    ds.playing = false;
                }
            }
            if let Some(vf) = &mut self.vorbis_file {
                // Seek by position (0 resets stream to start).
                vf.read_cursor = if pos_ms == 0 {
                    0
                } else {
                    vf.read_cursor.min(vf.pcm_bytes.len())
                };
                self.flags &= !ISHOW_EOF;
                self.fill_buffer(true);
                self.flags |= ISHOW_FILLED;
                if let Some(ds) = &mut self.ds_buffer {
                    ds.play_cursor = 0;
                    if (self.flags & ISHOW_PLAYING) != 0 {
                        ds.playing = true;
                        ds.looping = true;
                    } else {
                        self.flags |= ISHOW_PAUSED;
                    }
                }
                return Ls3dResult::Ok;
            }
            return Ls3dResult::ErrGeneric;
        }
        if let Some(graph) = &mut self.graph_builder {
            graph.position_100ns = i64::from(pos_ms).saturating_mul(10_000);
        }
        Ls3dResult::Ok
    }

    /// Helper matching `IShow::GetEvent`.
    pub fn get_event(&mut self) -> i32 {
        if !self.init {
            return ISHOW_EVENT_NONE;
        }
        if self.bink.is_some() || (self.flags & ISHOW_OGG) != 0 {
            if (self.flags & ISHOW_PLAYING) != 0 {
                return ISHOW_EVENT_PLAYING;
            }
            return if (self.flags & ISHOW_PAUSED) != 0 {
                ISHOW_EVENT_PAUSED
            } else {
                ISHOW_EVENT_STOPPED
            };
        }
        let mut next_code = None;
        if let Some(graph) = &mut self.graph_builder {
            while let Some(&code) = graph.queued_events.get(graph.event_cursor) {
                graph.event_cursor += 1;
                if matches!(code, EC_COMPLETE | EC_USERABORT | EC_PAUSED) {
                    next_code = Some(code);
                    break;
                }
            }
        }
        match next_code {
            Some(EC_COMPLETE | EC_USERABORT) => {
                let _ = self.stop();
                ISHOW_EVENT_STOPPED
            }
            Some(EC_PAUSED) => ISHOW_EVENT_PAUSED,
            _ => ISHOW_EVENT_PLAYING,
        }
    }

    /// Port of `IShow::m_FillBuffer` (`LS3DF.dll` `0x100735d0`, `ls3df/IGraph/IShow.cpp`).
    ///
    /// Decodes Ogg Vorbis PCM into the circular DirectSound buffer: either the entire buffer on
    /// `first == true`, or from `write_pos` up to `play_cursor` (wrapping at `buffer_size`) on
    /// subsequent refills. Zero-fills silence once `ISHOW_EOF` is reached.
    pub fn fill_buffer(&mut self, first: bool) {
        if self.filling {
            return;
        }
        self.filling = true;

        if first {
            let can_lock = self
                .ds_buffer
                .as_ref()
                .is_some_and(|ds| !ds.lock_fail && !ds.data.is_empty());
            if can_lock {
                let buf_len = self.ds_buffer.as_ref().map_or(0, |ds| ds.data.len());
                if let Some(ds) = &mut self.ds_buffer {
                    ds.lock_count = ds.lock_count.saturating_add(1);
                }
                self.decode_range_into_ds(0, buf_len);
                if let Some(ds) = &mut self.ds_buffer {
                    ds.unlock_count = ds.unlock_count.saturating_add(1);
                }
                self.write_pos = 0;
            }
        } else if let Some(ds) = &self.ds_buffer {
            let effective_buf_size = self.buffer_size.min(ds.data.len());
            let play = ds.play_cursor.min(effective_buf_size);
            let mut cur_write_pos = self.write_pos.min(effective_buf_size);

            if play < cur_write_pos {
                if ds.lock_fail {
                    self.filling = false;
                    return;
                }
                let tail_len = effective_buf_size.saturating_sub(cur_write_pos);
                if let Some(ds_mut) = &mut self.ds_buffer {
                    ds_mut.lock_count = ds_mut.lock_count.saturating_add(1);
                }
                self.write_pos = 0;
                if (self.flags & ISHOW_EOF) != 0 {
                    if let Some(ds_mut) = &mut self.ds_buffer {
                        if let Some(slice) =
                            ds_mut.data.get_mut(cur_write_pos..cur_write_pos + tail_len)
                        {
                            slice.fill(0);
                        }
                    }
                } else {
                    self.decode_range_into_ds(cur_write_pos, tail_len);
                }
                if let Some(ds_mut) = &mut self.ds_buffer {
                    ds_mut.unlock_count = ds_mut.unlock_count.saturating_add(1);
                }
                cur_write_pos = 0;
            }

            if play > cur_write_pos {
                let lock_fail = self.ds_buffer.as_ref().is_none_or(|d| d.lock_fail);
                if lock_fail {
                    self.filling = false;
                    return;
                }
                let span_len = play.saturating_sub(cur_write_pos);
                if let Some(ds_mut) = &mut self.ds_buffer {
                    ds_mut.lock_count = ds_mut.lock_count.saturating_add(1);
                }
                self.write_pos = play;
                if (self.flags & ISHOW_EOF) != 0 {
                    if let Some(ds_mut) = &mut self.ds_buffer {
                        if let Some(slice) =
                            ds_mut.data.get_mut(cur_write_pos..cur_write_pos + span_len)
                        {
                            slice.fill(0);
                        }
                    }
                } else {
                    self.decode_range_into_ds(cur_write_pos, span_len);
                }
                if let Some(ds_mut) = &mut self.ds_buffer {
                    ds_mut.unlock_count = ds_mut.unlock_count.saturating_add(1);
                }
            }
        }

        self.filling = false;
    }

    fn decode_range_into_ds(&mut self, start: usize, len: usize) {
        let Some(ds) = &mut self.ds_buffer else {
            return;
        };
        let Some(end) = start.checked_add(len) else {
            return;
        };
        let Some(target) = ds.data.get_mut(start..end) else {
            return;
        };
        let mut offset = 0usize;
        while offset < target.len() {
            let left = target.len() - offset;
            let req = left.min(OGG_READ_SIZE);
            let n = if let Some(vf) = &mut self.vorbis_file {
                vf.ov_read(&mut target[offset..offset + req])
            } else {
                0
            };
            if n == 0 {
                target[offset..].fill(0);
                self.flags |= ISHOW_EOF;
                break;
            }
            offset = offset.saturating_add(n.min(left));
        }
    }

    /// Port of `IShow::Close` (`LS3DF.dll` `0x100740f0`, `ls3df/IGraph/IShow.cpp`).
    pub fn close(&mut self) {
        let _ = self.stop();
        for idx in (0..self.region_list.len()).rev() {
            self.region_list[idx].texture.release();
        }
        self.region_list.clear();
        if let Some(mut bink) = self.bink.take() {
            bink.closed = true;
        }
        if self.has_event {
            self.has_thread = false;
            self.thread_id = 0;
            self.has_event = false;
        }
        if self.dta_handle >= 0 {
            if let Some(vf) = &mut self.vorbis_file {
                vf.cleared = true;
            }
            self.dta_handle = DTA_INVALID_HANDLE;
        }
        self.vorbis_file = None;
        self.decoded_frame_num = 0;
        self.init = false;
    }

    /// Port of `IShow::Play` (`LS3DF.dll` `0x100741c0`, `ls3df/IGraph/IShow.cpp`).
    pub fn play(&mut self) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if let Some(bink) = &mut self.bink {
            if (self.flags & ISHOW_PAUSED) != 0 {
                bink.paused = false;
                self.flags &= !ISHOW_PAUSED;
            }
            self.flags |= ISHOW_PLAYING;
            return Ls3dResult::Ok;
        }
        if (self.flags & ISHOW_OGG) != 0 {
            if (self.flags & ISHOW_PLAYING) == 0 {
                if (self.flags & ISHOW_FILLED) == 0 {
                    if (self.flags & ISHOW_PAUSED) == 0 {
                        let _ = self.set_current_pos(0);
                    }
                    self.fill_buffer(true);
                    self.flags |= ISHOW_FILLED;
                }
                if let Some(ds) = &mut self.ds_buffer {
                    ds.playing = true;
                    ds.looping = true;
                }
                self.flags &= !(ISHOW_EOF | ISHOW_PAUSED);
                self.flags |= ISHOW_PLAYING;
                return Ls3dResult::Ok;
            }
        } else if self.has_media_control {
            if let Some(graph) = &mut self.graph_builder {
                graph.running = true;
                graph.paused = false;
                graph.stopped = false;
            }
        }
        Ls3dResult::Ok
    }

    /// Port of `IShow::Stop` (`LS3DF.dll` `0x10074270`, `ls3df/IGraph/IShow.cpp`).
    pub fn stop(&mut self) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if self.bink.is_some() {
            self.flags &= !(ISHOW_PLAYING | ISHOW_PAUSED);
            let _ = self.set_current_pos(0);
            return Ls3dResult::Ok;
        }
        if (self.flags & ISHOW_OGG) != 0 {
            if let Some(ds) = &mut self.ds_buffer {
                ds.playing = false;
                ds.play_cursor = 0;
            }
            self.flags &= !(ISHOW_EOF | ISHOW_PLAYING | ISHOW_PAUSED | ISHOW_FILLED);
            self.notify_count = 0;
            self.write_pos = 0;
            return Ls3dResult::Ok;
        }
        if self.has_media_control {
            if let Some(graph) = &mut self.graph_builder {
                graph.running = false;
                graph.paused = false;
                graph.stopped = true;
            }
        }
        let _ = self.set_current_pos(0);
        self.decoded_frame_num = 0;
        Ls3dResult::Ok
    }

    /// Port of `IShow::Pause` (`LS3DF.dll` `0x10074300`, `ls3df/IGraph/IShow.cpp`).
    pub fn pause(&mut self) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        if let Some(bink) = &mut self.bink {
            if (self.flags & ISHOW_PLAYING) != 0 {
                bink.paused = true;
                self.flags &= !ISHOW_PLAYING;
                self.flags |= ISHOW_PAUSED;
                return Ls3dResult::Ok;
            }
        } else if (self.flags & ISHOW_OGG) != 0 {
            if (self.flags & ISHOW_PLAYING) != 0 {
                let _ = self.stop();
                self.flags |= ISHOW_PAUSED;
                return Ls3dResult::Ok;
            }
        } else if self.has_media_control {
            if let Some(graph) = &mut self.graph_builder {
                graph.running = false;
                graph.paused = true;
            }
        }
        Ls3dResult::Ok
    }

    /// Port of `IShow::ProcessBinkFrame` (`LS3DF.dll` `0x10074b10`, `ls3df/IGraph/IShow.cpp`).
    pub fn process_bink_frame(&mut self, log: &mut DebugLog) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        let should_decode = self.bink.as_ref().is_some_and(|b| !b.wait_flag);
        if should_decode {
            if let Some(bink) = &mut self.bink {
                bink.do_frame_calls = bink.do_frame_calls.saturating_add(1);
            }
            copy_frame_to_all_textures(self, log);
            let at_end = self.bink.as_ref().is_some_and(|b| b.frame_num >= b.frames);
            if at_end {
                let _ = self.stop();
            } else if let Some(bink) = &mut self.bink {
                bink.next_frame_calls = bink.next_frame_calls.saturating_add(1);
                bink.frame_num = bink.frame_num.saturating_add(1);
            }
        }
        Ls3dResult::Ok
    }

    /// Port of `IShow::RenderCurrentFrame` (`LS3DF.dll` `0x10074b70`, `ls3df/IGraph/IShow.cpp`).
    pub fn render_current_frame(&mut self, igraph: &mut IGraph, log: &mut DebugLog) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        let should_decode = self.bink.as_ref().is_some_and(|b| !b.wait_flag);
        if should_decode {
            if let Some(bink) = &mut self.bink {
                bink.do_frame_calls = bink.do_frame_calls.saturating_add(1);
            }
            copy_frame_to_all_textures(self, log);
            let at_end = self.bink.as_ref().is_some_and(|b| b.frame_num >= b.frames);
            if at_end {
                let _ = self.stop();
            } else if let Some(bink) = &mut self.bink {
                bink.next_frame_calls = bink.next_frame_calls.saturating_add(1);
                bink.frame_num = bink.frame_num.saturating_add(1);
            }
        }

        if igraph.curr_alpha_op != D3DTOP_MODULATE {
            igraph.curr_alpha_op = D3DTOP_MODULATE;
            igraph
                .device
                .set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
        }
        if igraph.curr_color_op != D3DTOP_MODULATE {
            igraph.curr_color_op = D3DTOP_MODULATE;
            igraph
                .device
                .set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
        }
        if igraph.curr_color_op1 != D3DTOP_DISABLE {
            igraph.curr_color_op1 = D3DTOP_DISABLE;
            igraph
                .device
                .set_texture_stage_state(1, D3DTSS_COLOROP, D3DTOP_DISABLE);
        }
        if igraph.curr_alpha_state != ALPHASTATE_NONE {
            igraph.curr_alpha_state = ALPHASTATE_NONE;
            igraph.device.set_render_state(D3DRS_ALPHABLENDENABLE, 0);
            igraph.device.set_render_state(D3DRS_ALPHATESTENABLE, 0);
        }
        if igraph.curr_fog_state != 0 {
            igraph.curr_fog_state = 0;
            igraph.device.set_render_state(D3DRS_FOGENABLE, 0);
        }
        if igraph.curr_clip_state != 1 {
            igraph.curr_clip_state = 1;
            igraph.device.set_render_state(D3DRS_CLIPPING, 1);
        }

        igraph.device.set_render_state(D3DRS_ZENABLE, D3DZB_FALSE);
        igraph
            .device
            .set_texture_stage_state(0, D3DTSS_ADDRESSU, D3DTADDRESS_CLAMP);
        igraph
            .device
            .set_texture_stage_state(0, D3DTSS_ADDRESSV, D3DTADDRESS_CLAMP);

        for region in self.region_list.iter().rev() {
            igraph.set_texture(Some(&region.texture));
            let _ = igraph.draw_primitive_list(
                PrimitiveType::TriangleStrip,
                2,
                DrawVertexSlice::TlVertices(&region.verts),
                StreamType::TlVertex,
            );
        }

        igraph
            .device
            .set_texture_stage_state(0, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP);
        igraph
            .device
            .set_texture_stage_state(0, D3DTSS_ADDRESSV, D3DTADDRESS_WRAP);
        let z_restore = igraph.device.z_buffer_enable;
        igraph.device.set_render_state(D3DRS_ZENABLE, z_restore);
        Ls3dResult::Ok
    }

    /// Port of `IShow::RenderVideoUntilKeyPressOrEnd` (`LS3DF.dll` `0x10074d70`,
    /// `ls3df/IGraph/IShow.cpp`).
    ///
    /// Plays the video and pumps window/keyboard updates until stopped or a key is pressed
    /// (bounded by `max_iterations` for defensive termination in headless/simulated loops).
    pub fn render_video_until_key_press_or_end(
        &mut self,
        igraph: &mut IGraph,
        log: &mut DebugLog,
        max_iterations: usize,
    ) -> Ls3dResult {
        if !self.init {
            return Ls3dResult::ErrNotInitialized;
        }
        let _ = self.play();

        if igraph.curr_alpha_op != D3DTOP_MODULATE {
            igraph.curr_alpha_op = D3DTOP_MODULATE;
            igraph
                .device
                .set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
        }
        if igraph.curr_color_op != D3DTOP_MODULATE {
            igraph.curr_color_op = D3DTOP_MODULATE;
            igraph
                .device
                .set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
        }
        if igraph.curr_color_op1 != D3DTOP_DISABLE {
            igraph.curr_color_op1 = D3DTOP_DISABLE;
            igraph
                .device
                .set_texture_stage_state(1, D3DTSS_COLOROP, D3DTOP_DISABLE);
        }
        if igraph.curr_alpha_state != ALPHASTATE_NONE {
            igraph.curr_alpha_state = ALPHASTATE_NONE;
            igraph.device.set_render_state(D3DRS_ALPHABLENDENABLE, 0);
            igraph.device.set_render_state(D3DRS_ALPHATESTENABLE, 0);
        }
        if igraph.curr_fog_state != 0 {
            igraph.curr_fog_state = 0;
            igraph.device.set_render_state(D3DRS_FOGENABLE, 0);
        }

        let mut frame = self.decoded_frame_num.wrapping_sub(1);
        for _ in 0..max_iterations {
            if self.get_event() == ISHOW_EVENT_STOPPED {
                break;
            }
            igraph.process_win_messages();
            let _ = igraph.update_keyboard_data();
            if igraph.read_key() != 0 {
                let _ = self.stop();
                break;
            }
            if self.bink.is_some() {
                igraph.clear(0, 1.0, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER);
                igraph.begin_scene();
                let _ = self.render_current_frame(igraph, log);
                igraph.end_scene();
                igraph.present();
            } else if frame != self.decoded_frame_num {
                frame = self.decoded_frame_num;
                igraph.clear(0, 1.0, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER);
                igraph.begin_scene();
                let _ = self.render_current_frame(igraph, log);
                igraph.end_scene();
                igraph.present();
            } else {
                self.idle_sleeps = self.idle_sleeps.saturating_add(1);
            }
        }
        Ls3dResult::Ok
    }

    /// Port of `IShow::m_CreateCTextureRenderer` (`LS3DF.dll` `0x10074f40`,
    /// `ls3df/IGraph/IShow.cpp`).
    ///
    /// Constructs the DirectShow filter graph for an AVI file: adds `"TEXTURERENDERER"` and
    /// `"SOURCE"`, connects `"Output"` to `"In"`, discovers `"AVI Splitter"` and connects its
    /// first audio pin to `"SOUNDRENDERER"` (`"Audio Input pin (rendered)"`), then prepares vertices.
    pub fn create_texture_renderer(
        &mut self,
        name: &str,
        igraph: &mut IGraph,
        log: &mut DebugLog,
    ) -> i32 {
        let Some(mut graph) = self.graph_builder.take() else {
            return E_FAIL;
        };

        if graph.fail_create_renderer {
            let hr = E_FAIL;
            dbg_printf(
                log,
                &format!(
                    "IShow::m_CreateCTextureRenderer() - ERROR! Could not create texture renderer object!  hr=0x{:x}",
                    hr as u32
                ),
            );
            self.graph_builder = Some(graph);
            return E_FAIL;
        }
        let mut renderer = CTextureRenderer::new();

        if graph.fail_add_renderer {
            let hr = E_FAIL;
            dbg_printf(
                log,
                &format!(
                    "IShow::m_CreateCTextureRenderer() - ERROR! Could not add renderer filter to graph!  hr=0x{:x}",
                    hr as u32
                ),
            );
            self.texture_renderer = Some(renderer);
            self.graph_builder = Some(graph);
            return hr;
        }
        graph.filters.push(GraphFilter {
            name: String::from("TEXTURERENDERER"),
            pins: vec![FilterPin {
                name: String::from("In"),
                media_types: vec![MediaMajorType::Video],
            }],
            ref_count: 1,
        });

        if graph.fail_add_source {
            let hr = E_FAIL;
            dbg_printf(
                log,
                &format!(
                    "IShow::m_CreateCTextureRenderer() - ERROR! Could not create source filter to graph!  hr=0x{:x}",
                    hr as u32
                ),
            );
            self.texture_renderer = Some(renderer);
            self.graph_builder = Some(graph);
            return hr;
        }
        graph.filters.push(GraphFilter {
            name: format!("SOURCE:{}", name),
            pins: vec![FilterPin {
                name: String::from("Output"),
                media_types: vec![MediaMajorType::Video],
            }],
            ref_count: 1,
        });

        if graph.fail_find_in_pin {
            let hr = E_FAIL;
            dbg_printf(
                log,
                &format!(
                    "IShow::m_CreateCTextureRenderer() - ERROR! Could not find input pin!  hr=0x{:x}",
                    hr as u32
                ),
            );
            self.texture_renderer = Some(renderer);
            self.graph_builder = Some(graph);
            return hr;
        }

        if graph.fail_find_out_pin {
            let hr = E_FAIL;
            dbg_printf(
                log,
                &format!(
                    "IShow::m_CreateCTextureRenderer() - ERROR! Could not find output pin!  hr=0x{:x}",
                    hr as u32
                ),
            );
            self.texture_renderer = Some(renderer);
            self.graph_builder = Some(graph);
            return hr;
        }

        if graph.fail_connect_video {
            let hr = E_FAIL;
            dbg_printf(
                log,
                &format!(
                    "IShow::m_CreateCTextureRenderer() - ERROR! Could not connect pins!  hr=0x{:x}",
                    hr as u32
                ),
            );
            self.texture_renderer = Some(renderer);
            self.graph_builder = Some(graph);
            return hr;
        }
        graph
            .connections
            .push((String::from("Output"), String::from("In")));

        if let Some((w, h, bpp)) = graph.connected_video_size {
            let set_hr = renderer.set_media_type(w, h as i32, bpp, self, igraph);
            if set_hr < 0 {
                dbg_printf(
                    log,
                    &format!(
                        "IShow::m_CreateCTextureRenderer() - ERROR! Could not connect pins!  hr=0x{:x}",
                        set_hr as u32
                    ),
                );
                self.texture_renderer = Some(renderer);
                self.graph_builder = Some(graph);
                return set_hr;
            }
        }

        if let Some(splitter_filter) = graph.splitter_on_connect.clone() {
            graph.filters.push(splitter_filter);
        }

        // Enumerate filters looking for "AVI Splitter"; preserve static splitter semantics.
        for f in &graph.filters {
            if f.name == "AVI Splitter" {
                graph.last_splitter = Some(f.clone());
            }
        }

        if let Some(splitter) = graph.last_splitter.clone() {
            let mut audio_pin_name: Option<String> = None;
            for pin in splitter.pins.iter().take(MAX_SPLITTER_ENUM_ITEMS) {
                for mt in pin.media_types.iter().take(MAX_SPLITTER_ENUM_ITEMS) {
                    if audio_pin_name.is_none() && *mt == MediaMajorType::Audio {
                        audio_pin_name = Some(pin.name.clone());
                    }
                }
            }

            if let Some(audio_pin) = audio_pin_name {
                if !graph.fail_create_sound_renderer {
                    let sound_filter = GraphFilter {
                        name: String::from("SOUNDRENDERER"),
                        pins: vec![FilterPin {
                            name: String::from("Audio Input pin (rendered)"),
                            media_types: vec![MediaMajorType::Audio],
                        }],
                        ref_count: 1,
                    };
                    graph.filters.push(sound_filter.clone());
                    renderer.sound_renderer = Some(sound_filter);

                    if graph.fail_find_audio_in_pin {
                        let hr = E_FAIL;
                        dbg_printf(
                            log,
                            &format!(
                                "IShow::m_CreateCTextureRenderer() - ERROR! Could not find audio input pin!  hr=0x{:x}",
                                hr as u32
                            ),
                        );
                        self.texture_renderer = Some(renderer);
                        self.graph_builder = Some(graph);
                        return hr;
                    }
                    if graph.fail_connect_audio {
                        let hr = E_FAIL;
                        dbg_printf(
                            log,
                            &format!(
                                "IShow::m_CreateCTextureRenderer() - ERROR! Could not connect pins!  hr=0x{:x}",
                                hr as u32
                            ),
                        );
                        self.texture_renderer = Some(renderer);
                        self.graph_builder = Some(graph);
                        return hr;
                    }
                    graph
                        .connections
                        .push((audio_pin, String::from("Audio Input pin (rendered)")));
                }
            }
        }

        self.texture_renderer = Some(renderer);
        self.graph_builder = Some(graph);
        self.prepare_verts();
        S_OK
    }
}

/// Port of `CopyFrameToAllTextures` (`LS3DF.dll` `0x100738a0`, `ls3df/IGraph/IShow.cpp`).
///
/// Iterates `show.region_list` in reverse order, maps each texture's `D3DFormat` to a
/// `BINKSURFACE*` flag, copies the Bink frame rectangle into the texture buffer, unlocks it,
/// and marks a dirty rect.
pub fn copy_frame_to_all_textures(show: &mut IShow, log: &mut DebugLog) {
    let Some(bink) = &mut show.bink else {
        return;
    };
    let bink_w = bink.width as usize;
    let bink_h = bink.height as usize;

    for idx in (0..show.region_list.len()).rev() {
        let region = &mut show.region_list[idx];
        let fmt = region.texture.format;
        let bink_fmt = match fmt {
            D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => BINKSURFACE32,
            D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => BINKSURFACE555,
            D3DFormat::R5G6B5 => BINKSURFACE565,
            _ => {
                let msg = format!(
                    "CopyFrameToAllTextures() - ERROR! Unsupported destination texture format: {} !",
                    fmt.format_name()
                );
                dbg_printf(log, &msg);
                0
            }
        };

        let (dst_pixels, pitch) = region.texture.lock();
        bink.copy_records.push(BinkCopyRecord {
            dest_pitch: pitch,
            dest_height: region.sy.max(0) as u32,
            src_x: region.x,
            src_y: region.y,
            src_w: region.sx,
            src_h: region.sy,
            flags: bink_fmt | BINKCOPYALL,
        });

        // Perform the actual pixel copy from Bink RGBA8888 source buffer when dimensions are valid.
        if bink_fmt != 0 && region.x >= 0 && region.y >= 0 && region.sx > 0 && region.sy > 0 {
            let rx = region.x as usize;
            let ry = region.y as usize;
            let sx = region.sx as usize;
            let sy = region.sy as usize;
            for row in 0..sy {
                let Some(src_y) = ry.checked_add(row) else {
                    break;
                };
                if src_y >= bink_h {
                    break;
                }
                for col in 0..sx {
                    let Some(src_x) = rx.checked_add(col) else {
                        break;
                    };
                    if src_x >= bink_w {
                        break;
                    }
                    let Some(src_off) = src_y
                        .checked_mul(bink_w)
                        .and_then(|v| v.checked_add(src_x))
                        .and_then(|v| v.checked_mul(4))
                    else {
                        break;
                    };
                    let Some(src_end) = src_off.checked_add(4) else {
                        break;
                    };
                    let Some(rgba) = bink.frame_pixels_rgba.get(src_off..src_end) else {
                        break;
                    };
                    let (r, g, b, a) = (rgba[0], rgba[1], rgba[2], rgba[3]);
                    match bink_fmt {
                        BINKSURFACE32 => {
                            let Some(dst_off) = row
                                .checked_mul(pitch)
                                .and_then(|v| col.checked_mul(4).and_then(|c| v.checked_add(c)))
                            else {
                                break;
                            };
                            let Some(dst_end) = dst_off.checked_add(4) else {
                                break;
                            };
                            if let Some(out) = dst_pixels.get_mut(dst_off..dst_end) {
                                // D3DFMT_A8R8G8B8 / X8R8G8B8 little-endian: B, G, R, A.
                                out[0] = b;
                                out[1] = g;
                                out[2] = r;
                                out[3] = a;
                            }
                        }
                        BINKSURFACE565 => {
                            let pixel: u16 = ((u16::from(r) >> 3) << 11)
                                | ((u16::from(g) >> 2) << 5)
                                | (u16::from(b) >> 3);
                            let Some(dst_off) = row
                                .checked_mul(pitch)
                                .and_then(|v| col.checked_mul(2).and_then(|c| v.checked_add(c)))
                            else {
                                break;
                            };
                            let Some(dst_end) = dst_off.checked_add(2) else {
                                break;
                            };
                            if let Some(out) = dst_pixels.get_mut(dst_off..dst_end) {
                                out.copy_from_slice(&pixel.to_le_bytes());
                            }
                        }
                        BINKSURFACE555 => {
                            let pixel: u16 = 0x8000
                                | ((u16::from(r) >> 3) << 10)
                                | ((u16::from(g) >> 3) << 5)
                                | (u16::from(b) >> 3);
                            let Some(dst_off) = row
                                .checked_mul(pitch)
                                .and_then(|v| col.checked_mul(2).and_then(|c| v.checked_add(c)))
                            else {
                                break;
                            };
                            let Some(dst_end) = dst_off.checked_add(2) else {
                                break;
                            };
                            if let Some(out) = dst_pixels.get_mut(dst_off..dst_end) {
                                out.copy_from_slice(&pixel.to_le_bytes());
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        region.texture.unlock();
        region.texture.add_dirty_rect();
    }
}

/// Port of `CreateRegions` (`LS3DF.dll` `0x100739b0`, `ls3df/IGraph/IShow.cpp`).
///
/// Splits a movie of `width x height` into textures no larger than `igraph.max_texture_width x
/// igraph.max_texture_height`, clears each to opaque black in its format, appends regions to
/// `show.region_list`, and returns the format of region 0 (or `D3DFormat::Unknown` on invalid size).
pub fn create_regions(width: i32, height: i32, show: &mut IShow, igraph: &mut IGraph) -> D3DFormat {
    if width <= 0 || height <= 0 {
        return D3DFormat::Unknown;
    }
    let max_w = igraph
        .max_texture_width
        .clamp(1, u32::from(MAX_TEXTURE_DIM)) as i32;
    let max_h = igraph
        .max_texture_height
        .clamp(1, u32::from(MAX_TEXTURE_DIM)) as i32;

    // Pre-check total tile count against defensive cap before allocating textures.
    let tiles_x = (i64::from(width) + i64::from(max_w) - 1) / i64::from(max_w);
    let tiles_y = (i64::from(height) + i64::from(max_h) - 1) / i64::from(max_h);
    let Some(total_tiles) = tiles_x.checked_mul(tiles_y) else {
        return D3DFormat::Unknown;
    };
    if total_tiles <= 0 || total_tiles > MAX_SHOW_REGIONS as i64 {
        return D3DFormat::Unknown;
    }

    let mut staged_regions = Vec::new();
    if staged_regions
        .try_reserve_exact(total_tiles as usize)
        .is_err()
    {
        return D3DFormat::Unknown;
    }

    let mut y = 0i32;
    let mut rows_left = height;
    let create_flags = (show.flags & ISHOW_TRUECOLOR) | ITC_EMPTY;

    while rows_left > 0 {
        let sy = rows_left.min(max_h);
        rows_left -= sy;
        let mut x = 0i32;
        let mut w = width;
        while w > 0 {
            let sx = w.min(max_w);
            w -= sx;
            let mut texture = igraph.create_itexture();
            let res = texture.create_empty(
                create_flags,
                sx as u16,
                sy as u16,
                0,
                igraph.truecolor_texture_format,
                igraph.texture_pixel_format,
            );
            if res != Ls3dResult::Ok {
                return D3DFormat::Unknown;
            }
            match texture.format {
                D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
                    texture.fill(0xff00_0000);
                }
                D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
                    texture.fill(0x8000);
                }
                D3DFormat::R5G6B5 => {
                    texture.fill(0);
                }
                _ => {}
            }
            staged_regions.push(ShowRegion {
                texture,
                verts: [TlVertex::default(); 4],
                x,
                y,
                sx,
                sy,
            });
            x = x.saturating_add(sx);
        }
        y = y.saturating_add(sy);
    }

    show.region_list.extend(staged_regions);
    show.region_list
        .first()
        .map_or(D3DFormat::Unknown, |r| r.texture.format)
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeClock {
        times: Vec<u32>,
        time_idx: usize,
        tscs: Vec<u32>,
        tsc_idx: usize,
    }

    impl CpuSpeedClock for FakeClock {
        fn time_get_time(&mut self) -> u32 {
            let val = self
                .times
                .get(self.time_idx)
                .copied()
                .unwrap_or_else(|| self.times.last().copied().unwrap_or(0));
            if self.time_idx + 1 < self.times.len() {
                self.time_idx += 1;
            }
            val
        }

        fn rdtsc(&mut self) -> u32 {
            let val = self
                .tscs
                .get(self.tsc_idx)
                .copied()
                .unwrap_or_else(|| self.tscs.last().copied().unwrap_or(0));
            if self.tsc_idx + 1 < self.tscs.len() {
                self.tsc_idx += 1;
            }
            val
        }
    }

    #[test]
    fn test_get_ms_count_monotonic() {
        let a = get_ms_count();
        let b = get_ms_count();
        assert!(b.wrapping_sub(a) < 10_000);
    }

    #[test]
    fn test_is_cpuid_and_cpuid_decoding() {
        let has = is_cpuid();
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        assert_eq!(has, 1);

        let mut host_info = CpuInfo::default();
        let host_feats = cpuid(Some(&mut host_info));
        if has == 1 {
            assert_eq!(host_info.checks, CPU_FEATURE_ALL_CHECKS);
            assert_eq!(host_info.feature, host_feats);
        }

        // Unsupported CPUID returns 0 and leaves pinfo untouched.
        let mut untouched = CpuInfo {
            v_name: String::from("keep"),
            ..CpuInfo::default()
        };
        assert_eq!(
            cpuid_from_leaves(&CpuidLeaves::default(), Some(&mut untouched)),
            0
        );
        assert_eq!(untouched.v_name, "keep");

        // AuthenticAMD Athlon with MMX + 3DNow + SSE.
        let amd = CpuidLeaves::from_vendor(
            "AuthenticAMD",
            (6 << 8) | (2 << 4) | 1,
            MMX_FEATURE_BIT | SSE_FEATURE_BIT,
            0x8000_0001,
            THREEDNOW_FEATURE_BIT,
        );
        let mut info = CpuInfo::default();
        let f = cpuid_from_leaves(&amd, Some(&mut info));
        assert_eq!(f, CPU_FEATURE_MMX | CPU_FEATURE_3DNOW | CPU_FEATURE_SSE);
        assert_eq!(info.v_name, "AuthenticAMD");
        assert_eq!(info.model_name, "AMD ATHLON");
        assert_eq!((info.family, info.model, info.stepping), (6, 2, 1));
        assert_eq!(info.checks, CPU_FEATURE_ALL_CHECKS);

        // AMD K5 / K6 / K6-2 / K6-3 / unused models 4 & 5.
        let mut name = String::from("preset");
        map_mname(5, 4, "AuthenticAMD", &mut name);
        assert_eq!(name, "preset");
        map_mname(5, 8, "AuthenticAMD", &mut name);
        assert_eq!(name, "AMD K6-2");
        map_mname(5, 11, "AuthenticAMD", &mut name);
        assert_eq!(name, "AMD K6-3");

        // GenuineIntel Pentium-III + SSE2.
        let intel = CpuidLeaves::from_vendor(
            "GenuineIntel",
            (6 << 8) | (7 << 4) | 3,
            MMX_FEATURE_BIT | SSE_FEATURE_BIT | SSE2_FEATURE_BIT,
            0,
            THREEDNOW_FEATURE_BIT, // Ignored because ext0_eax < 0x80000000
        );
        let mut iinfo = CpuInfo::default();
        let ifeat = cpuid_from_leaves(&intel, Some(&mut iinfo));
        assert_eq!(ifeat, CPU_FEATURE_MMX | CPU_FEATURE_SSE | CPU_FEATURE_SSE2);
        assert_eq!(iinfo.model_name, "INTEL Pentium-III");

        // CyrixInstead -> Unknown.
        let mut cyrix = String::new();
        map_mname(5, 2, "CyrixInstead", &mut cyrix);
        assert_eq!(cyrix, "Unknown");
    }

    #[test]
    fn test_get_cpu_speed_standard_and_wrapping() {
        let mut clock = FakeClock {
            times: vec![100, 101, 102, 500, 1102, 1103],
            time_idx: 0,
            tscs: vec![1_000_000, 2_401_000_000],
            tsc_idx: 0,
        };
        assert_eq!(get_cpu_speed(&mut clock), 2400);

        // Test 32-bit wraparound on rdtsc.
        let mut wrap_clock = FakeClock {
            times: vec![10, 12, 1013],
            time_idx: 0,
            tscs: vec![u32::MAX - 500_000_000 + 1, 1_500_000_000],
            tsc_idx: 0,
        };
        assert_eq!(get_cpu_speed(&mut wrap_clock), 2000);
    }

    #[test]
    fn test_dbg_printf_printf1_and_guid() {
        let mut log = DebugLog::new("\"game\\bin\\app.exe\" -window");
        assert_eq!(dbg_printf(&mut log, "hello"), 5);
        assert_eq!(log.log_name, "game\\bin\\log.txt");
        assert_eq!(dbg_printf1(&mut log, "part"), 4);

        let g = Guid {
            data1: 0x7177_1540,
            data2: 0x2017,
            data3: 0x11cf,
            data4: [0xae, 0x26, 0x00, 0x20, 0xaf, 0xd7, 0x97, 0x67],
        };
        dbg_print_guid(&mut log, Some(&g));
        dbg_print_guid(&mut log, None);

        assert_eq!(
            log.buffer,
            "hello\npart                GUID: 71771540-2017-11CF-AE260020AFD79767\n"
        );

        // Disabled log returns 0 and writes nothing.
        log.disable_log = true;
        assert_eq!(dbg_printf(&mut log, "ignored"), 0);
        assert_eq!(dbg_printf1(&mut log, "ignored"), 0);
        dbg_print_guid(&mut log, Some(&g));
        assert_eq!(log.entries.len(), 3);

        // Simulated I/O error returns -1.
        log.disable_log = false;
        log.simulate_io_error = true;
        assert_eq!(dbg_printf(&mut log, "fail"), -1);
        assert_eq!(dbg_printf1(&mut log, "fail"), -1);
    }

    static ERROR_RECORD: Mutex<Vec<(Ls3dResult, ErrorSeverity, String)>> = Mutex::new(Vec::new());

    fn record_error_cb(res: Ls3dResult, sev: ErrorSeverity, msg: &str) {
        if let Ok(mut guard) = ERROR_RECORD.lock() {
            guard.push((res, sev, msg.to_string()));
        }
    }

    #[test]
    fn test_error_handler_dispatch_and_fatal() {
        if let Ok(mut guard) = ERROR_RECORD.lock() {
            guard.clear();
        }
        let desc = IGraphInitDesc {
            error_handler: Some(record_error_cb),
            ..IGraphInitDesc::default()
        };
        assert_eq!(
            error_handler(&desc, Ls3dResult::ErrNoFile, ErrorSeverity::Warning, None),
            ErrorAction::Continue
        );
        assert_eq!(
            error_handler(
                &desc,
                Ls3dResult::ErrGeneric,
                ErrorSeverity::Fatal,
                Some("fatal failure")
            ),
            ErrorAction::FatalExit(-1)
        );
        let guard = ERROR_RECORD.lock().unwrap();
        assert_eq!(guard.len(), 2);
        assert_eq!(
            guard[0],
            (Ls3dResult::ErrNoFile, ErrorSeverity::Warning, String::new())
        );
        assert_eq!(
            guard[1],
            (
                Ls3dResult::ErrGeneric,
                ErrorSeverity::Fatal,
                String::from("fatal failure")
            )
        );
    }

    #[test]
    fn test_igraph_ctor_dtor_factories() {
        let mut g = IGraph::new();
        assert_eq!(g.app_name, "LS3D");
        assert_eq!(g.mouse_mode, MOUSEMODE_NONE);
        assert_eq!(g.alpha_ref_value, 0x20);
        assert!(g.com_initialized);
        assert!(g.frame_section_initialized);

        let show = g.create_ishow();
        assert_eq!(show.ref_count, 1);
        assert_eq!(show.stream, -1);
        assert_eq!(show.dta_handle, DTA_INVALID_HANDLE);
        assert_eq!(show.volume, 1.0);

        let t1 = g.create_itexture();
        let t2 = g.create_itexture();
        assert_eq!(t1.uid, 1);
        assert_eq!(t2.uid, 2);

        // Verify 0x7fff UID wraparound.
        g.texture_uid = 0x7ffe;
        let t_wrap = g.create_itexture();
        assert_eq!(t_wrap.uid, 0x7fff);
        assert_eq!(g.texture_uid, 0);
        let t_after = g.create_itexture();
        assert_eq!(t_after.uid, 1);

        // Destructor warns if init_is_ok was still true.
        g.init_is_ok = true;
        g.cursor_clipped = true;
        let mut log = DebugLog::new("app.exe");
        g.destroy(&mut log);
        assert!(!g.cursor_clipped);
        assert!(!g.frame_section_initialized);
        assert!(log
            .entries
            .iter()
            .any(|e| e.contains("IGraph was initialised, but not closed")));
    }

    #[test]
    fn test_draw_indexed_primitive_list_hwtl_and_up() {
        let mut g = IGraph::new();
        g.device.active = true;
        g.lvertex_vs = 42;
        g.hardware_caps = HWCAPS_HWTL;
        g.vb = DynamicVertexBuffer {
            allocated: true,
            id: 7,
            base: 10,
            vertices: vec![LVertex::default(); IGRAPH_VB_SIZE + 10],
            discard_locks: 0,
            nooverwrite_locks: 0,
        };
        g.ib = DynamicIndexBuffer {
            allocated: true,
            id: 8,
            base: 20,
            indices: vec![0u16; IGRAPH_IB_SIZE + 20],
            discard_locks: 0,
            nooverwrite_locks: 0,
        };

        let verts = [
            LVertex {
                x: 1.0,
                y: 2.0,
                z: 3.0,
                color: 0xff,
                u: 0.0,
                v: 0.0,
            },
            LVertex {
                x: 4.0,
                y: 5.0,
                z: 6.0,
                color: 0xff,
                u: 1.0,
                v: 0.0,
            },
            LVertex {
                x: 7.0,
                y: 8.0,
                z: 9.0,
                color: 0xff,
                u: 0.0,
                v: 1.0,
            },
        ];
        let indices = [0u16, 1, 2];

        // Zero prims returns OK immediately without drawing.
        assert_eq!(
            g.draw_indexed_primitive_list(
                PrimitiveType::TriangleList,
                3,
                &indices,
                0,
                DrawVertexSlice::LVertices(&verts),
                StreamType::LVertex
            ),
            Ls3dResult::Ok
        );
        assert!(g.device.draw_calls.is_empty());

        // First HWTL draw uses NOOVERWRITE and advances vb_pos/ib_pos.
        assert_eq!(
            g.draw_indexed_primitive_list(
                PrimitiveType::TriangleList,
                3,
                &indices,
                1,
                DrawVertexSlice::LVertices(&verts),
                StreamType::LVertex
            ),
            Ls3dResult::Ok
        );
        assert_eq!(g.vb.nooverwrite_locks, 1);
        assert_eq!(g.ib.nooverwrite_locks, 1);
        assert_eq!(g.vb_pos, 3);
        assert_eq!(g.ib_pos, 3);
        assert_eq!(g.vb.vertices[10].x, 1.0);
        assert_eq!(g.ib.indices[20..23], [0, 1, 2]);

        // Force wraparound -> DISCARD lock and reset positions.
        g.vb_pos = IGRAPH_VB_SIZE - 1;
        g.ib_pos = IGRAPH_IB_SIZE - 1;
        assert_eq!(
            g.draw_indexed_primitive_list(
                PrimitiveType::TriangleList,
                3,
                &indices,
                1,
                DrawVertexSlice::LVertices(&verts),
                StreamType::LVertex
            ),
            Ls3dResult::Ok
        );
        assert_eq!(g.vb.discard_locks, 1);
        assert_eq!(g.ib.discard_locks, 1);
        assert_eq!(g.vb_pos, 3);
        assert_eq!(g.ib_pos, 3);

        // TLVERTEX always draws via DrawIndexedPrimitiveUP and switches FVF.
        let tl = [TlVertex::default(); 3];
        assert_eq!(
            g.draw_indexed_primitive_list(
                PrimitiveType::PointSprite,
                3,
                &indices,
                1,
                DrawVertexSlice::TlVertices(&tl),
                StreamType::TlVertex
            ),
            Ls3dResult::Ok
        );
        assert_eq!(g.curr_vertex_format, VF_TLVERTEX);
        assert_eq!(g.device.vertex_shader, D3DFVF_TLVERTEX);
        let last = g.device.draw_calls.last().unwrap();
        assert!(last.user_pointer);
        assert_eq!(last.primitive_type, D3dPrimitiveType::PointList);
        assert_eq!(last.stride, 32);
    }

    #[test]
    fn test_window_proc_sleep_syskeys_and_close() {
        let mut g = IGraph::new();
        g.init_desc.flags = IGRAPH_SLEEP;
        g.main_hwnd = 100;
        g.device.active = true;
        g.set_app_name("Mafia");

        let mut host = WindowHost {
            has_render_thread: true,
            foreground_hwnd: 999,
            ..WindowHost::default()
        };
        host.render_states[0] = 7;

        // Deactivate to external window -> enter sleep, append " ..zzZZ", suspend render thread.
        assert_eq!(
            window_proc(&mut g, &mut host, 100, WM_ACTIVATE, 0, 0),
            WindowProcResult::DefaultProc(0)
        );
        assert!(g.sleeping);
        assert_eq!(g.app_name, "Mafia ..zzZZ");
        assert!(host.render_thread_suspended);

        // Reactivate -> wake up, restore title, replay all 63 render states, resume render thread.
        assert_eq!(
            window_proc(&mut g, &mut host, 100, WM_ACTIVATE, 1, 0),
            WindowProcResult::DefaultProc(0)
        );
        assert!(!g.sleeping);
        assert_eq!(g.app_name, "Mafia");
        assert!(!host.render_thread_suspended);
        assert_eq!(host.replayed_render_states.len(), RS_LAST);
        assert_eq!(host.replayed_render_states[0], (0, 7));

        // WM_ERASEBKGND, WM_SYSKEYDOWN(F10), WM_SYSCOMMAND(SC_SCREENSAVE).
        assert_eq!(
            window_proc(&mut g, &mut host, 100, WM_ERASEBKGND, 0, 0),
            WindowProcResult::Handled(0)
        );
        assert_eq!(
            window_proc(&mut g, &mut host, 100, WM_SYSKEYDOWN, VK_F10, 0),
            WindowProcResult::Handled(1)
        );
        assert_eq!(
            window_proc(
                &mut g,
                &mut host,
                100,
                WM_SYSCOMMAND,
                SC_SCREENSAVE | 0x3,
                0
            ),
            WindowProcResult::Handled(1)
        );

        // WM_DESTROY posts quit 0.
        assert_eq!(
            window_proc(&mut g, &mut host, 100, WM_DESTROY, 0, 0),
            WindowProcResult::DefaultProc(0)
        );
        assert_eq!(host.quit_posted, Some(0));

        // WM_CLOSE closes IGraph and requests exit 0.
        g.init_is_ok = true;
        assert_eq!(
            window_proc(&mut g, &mut host, 100, WM_CLOSE, 0, 0),
            WindowProcResult::ClosedAndExit(0)
        );
        assert!(!g.init_is_ok);
    }

    #[test]
    fn test_reset_device_shaders_and_state_block() {
        let mut g = IGraph::new();
        g.device.active = true;
        g.state_block = 99;
        g.hardware_caps = HWCAPS_HWTL | HWCAPS_TABLEFOG;
        g.init_desc.flags = IGRAPH_RENDER_THREAD;
        g.scene_begun = true;

        let mut host = ResetDeviceHost::default();
        host.render_states[5] = 123;
        let mut log = DebugLog::new("app.exe");

        assert_eq!(
            reset_device(&mut g, &mut host, &mut log, true),
            Ls3dResult::Ok
        );
        assert_eq!(g.device.deleted_state_blocks, vec![99]);
        assert_eq!(host.freed_vram_vbuffers, 1);
        assert_eq!(host.freed_vram_ibuffers, 1);
        assert_eq!(host.released_managed_textures, 1);
        assert_eq!(g.device.reset_count, 1);
        assert!(g.vb.allocated);
        assert!(g.ib.allocated);
        assert_eq!(host.replayed_render_states.len(), RS_LAST);
        assert_eq!(host.replayed_render_states[5], (5, 123));
        assert_eq!(g.device.shader_creations.len(), 3);
        assert_eq!(g.device.shader_creations[0].1, D3DUSAGE_SOFTWAREPROCESSING);
        assert_eq!(g.device.shader_creations[1].1, 0);
        assert_eq!(g.device.shader_creations[2].1, 0);
        assert_ne!(g.state_block, 0);
        assert!(!g.scene_begun);

        let (rs, tss, vs) = g.device.state_blocks.get(&g.state_block).unwrap();
        assert!(rs.contains(&(D3DRS_TEXTUREFACTOR, 0xff00_ffff)));
        assert!(rs.contains(&(D3DRS_FOGTABLEMODE, D3DFOG_LINEAR)));
        assert!(tss.contains(&(0, D3DTSS_COLOROP, D3DTOP_MODULATE)));
        assert!(tss.contains(&(1, D3DTSS_COLOROP, D3DTOP_DISABLE)));
        assert_eq!(*vs, g.lvertex_vs);
    }

    #[test]
    fn test_keyboard_init_and_mouse_init() {
        let mut g = IGraph::new();
        g.di.initialized = true;
        g.di.keyboard_snapshot = vec![0x80u8; 4];
        g.di.mouse_caps = MouseCaps {
            axes: 3,
            buttons: 3,
        };
        g.kb_last_key = 9;
        g.key_buffer[1] = b'A' as u32;
        let mut log = DebugLog::new("app.exe");

        assert_eq!(g.keyboard_init(KBINIT_EXCLUSIVE, &mut log), Ls3dResult::Ok);
        assert!(g.keyboard_init_is_ok);
        assert_eq!(g.di.keyboard_coop_level, DISCL_EXCLUSIVE | DISCL_FOREGROUND);
        assert_eq!(g.old_keyboard_data[0], 0x80);
        assert_eq!(g.kb_last_key, 0);
        assert_eq!(g.key_buffer[1], 0);

        // MouseInit(MOUSEMODE_NONE) returns current mode (-1).
        assert_eq!(g.mouse_init(MOUSEMODE_NONE, &mut log), MOUSEMODE_NONE);

        // Initialize cursor mode first.
        assert_eq!(
            g.mouse_init(MOUSEMODE_CURSOR, &mut log),
            Ls3dResult::Ok as i32
        );
        assert_eq!(g.mouse_init(MOUSEMODE_NONE, &mut log), MOUSEMODE_CURSOR);
        assert_eq!(g.di.mouse_coop_level, DISCL_NONEXCLUSIVE | DISCL_FOREGROUND);

        // Switching cursor -> exclusive drains until buttons released.
        g.di.mouse_poll_queue = vec![
            MouseState {
                buttons: [0x80, 0, 0, 0],
                ..MouseState::default()
            },
            MouseState {
                buttons: [0, 0, 0, 0],
                ..MouseState::default()
            },
        ];
        g.di.mouse_poll_cursor = 0;
        assert_eq!(
            g.mouse_init(MOUSEMODE_EXCLUSIVE, &mut log),
            Ls3dResult::Ok as i32
        );
        assert_eq!(g.mouse_mode, MOUSEMODE_EXCLUSIVE);
        assert_eq!(g.di.mouse_coop_level, DISCL_EXCLUSIVE | DISCL_FOREGROUND);
        assert_eq!(g.window_messages_processed, 2);
    }

    #[test]
    fn test_create_regions_copy_frame_and_bink_playback() {
        let mut g = IGraph::new();
        g.device.active = true;
        g.max_texture_width = 4;
        g.max_texture_height = 4;
        g.truecolor_texture_format = D3DFormat::A8R8G8B8;
        let mut log = DebugLog::new("app.exe");

        let mut show = g.create_ishow();
        show.flags = ISHOW_TRUECOLOR;
        let fmt = create_regions(6, 5, &mut show, &mut g);
        assert_eq!(fmt, D3DFormat::A8R8G8B8);
        assert_eq!(show.region_list.len(), 4); // 2x2 grid: (4,4), (2,4), (4,1), (2,1)
        assert_eq!(show.region_list[0].sx, 4);
        assert_eq!(show.region_list[1].sx, 2);
        assert_eq!(show.region_list[2].sy, 1);
        // Cleared to opaque black 0xff000000.
        assert_eq!(&show.region_list[0].texture.pixels[0..4], &[0, 0, 0, 0xff]);

        // Attach 2-frame Bink video with bright red pixel at (5, 4) -> region 3 (x=4,y=4,sx=2,sy=1), local (1,0).
        let mut bink = BinkVideo::new(6, 5, 2);
        let pix_idx = (4 * 6 + 5) * 4;
        bink.frame_pixels_rgba[pix_idx..pix_idx + 4].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
        show.bink = Some(bink);
        show.init = true;
        show.prepare_verts();

        assert_eq!(show.play(), Ls3dResult::Ok);
        assert_eq!(show.get_event(), ISHOW_EVENT_PLAYING);
        assert_eq!(show.pause(), Ls3dResult::Ok);
        assert_eq!(show.get_event(), ISHOW_EVENT_PAUSED);
        assert_eq!(show.play(), Ls3dResult::Ok);

        // Process frame 1 -> copies frame & advances to frame 2.
        assert_eq!(show.process_bink_frame(&mut log), Ls3dResult::Ok);
        assert_eq!(show.bink.as_ref().unwrap().frame_num, 2);
        assert_eq!(
            &show.region_list[3].texture.pixels[4..8],
            &[0xcc, 0xbb, 0xaa, 0xdd]
        );

        // Render frame 2 -> renders all 4 regions, sees frame_num == frames, stops video.
        g.curr_fog_state = 1;
        g.curr_alpha_state = ALPHASTATE_BLEND;
        assert_eq!(show.render_current_frame(&mut g, &mut log), Ls3dResult::Ok);
        assert_eq!(g.device.draw_calls.len(), 4);
        assert_eq!(show.get_event(), ISHOW_EVENT_STOPPED);
        assert_eq!(
            g.device.render_states.get(&D3DRS_ZENABLE),
            Some(&D3DZB_TRUE)
        );
        assert_eq!(
            g.device.texture_stage_states.get(&(0, D3DTSS_ADDRESSU)),
            Some(&D3DTADDRESS_WRAP)
        );

        // RenderVideoUntilKeyPressOrEnd stops on key press.
        show.bink.as_mut().unwrap().frame_num = 1;
        show.bink.as_mut().unwrap().frames = 10;
        g.queued_keys = vec![0, 0x01]; // Escape on second loop iteration
        g.queued_key_cursor = 0;
        assert_eq!(
            show.render_video_until_key_press_or_end(&mut g, &mut log, 16),
            Ls3dResult::Ok
        );
        assert_eq!(show.get_event(), ISHOW_EVENT_STOPPED);
        assert_eq!(g.device.present_count, 1);

        // Release refcount -> closes and destroys.
        assert_eq!(show.release(&mut log), 0);
        assert!(show.destroyed);
        assert!(!show.init);
        assert!(show.region_list.is_empty());
        // Extra release logs m_RefCount warning.
        assert_eq!(show.release(&mut log), 0);
        assert!(log
            .entries
            .iter()
            .any(|e| e.contains("!! m_RefCount  IShow")));
    }

    #[test]
    fn test_ogg_fill_buffer_play_pause_stop_and_close() {
        let g = IGraph::new();
        let mut show = g.create_ishow();
        show.init = true;
        show.flags = ISHOW_OGG;
        show.buffer_size = 16;
        show.ds_buffer = Some(DirectSoundBuffer::new(16));
        show.vorbis_file = Some(VorbisStream::new((1u8..=20).collect()));
        show.dta_handle = 5;
        show.has_event = true;
        show.has_thread = true;

        // Open() pre-fills the entire buffer (1..=16) and sets ISHOW_FILLED before Play().
        show.fill_buffer(true);
        show.flags |= ISHOW_FILLED;
        assert_eq!(show.play(), Ls3dResult::Ok);
        assert_eq!(
            show.ds_buffer.as_ref().unwrap().data,
            (1u8..=16).collect::<Vec<_>>()
        );
        assert_ne!(show.flags & ISHOW_PLAYING, 0);
        assert_ne!(show.flags & ISHOW_FILLED, 0);

        // Advance play cursor to 10 and refill [0..10]: gets 17..=20 then 6 zero bytes + EOF.
        show.ds_buffer.as_mut().unwrap().play_cursor = 10;
        show.fill_buffer(false);
        assert_eq!(show.write_pos, 10);
        assert_ne!(show.flags & ISHOW_EOF, 0);
        assert_eq!(
            &show.ds_buffer.as_ref().unwrap().data[0..10],
            &[17, 18, 19, 20, 0, 0, 0, 0, 0, 0]
        );

        // Wraparound refill: play_cursor = 4 (< write_pos = 10) zeroes [10..16] and [0..4].
        show.ds_buffer.as_mut().unwrap().play_cursor = 4;
        show.fill_buffer(false);
        assert_eq!(show.write_pos, 4);
        assert_eq!(&show.ds_buffer.as_ref().unwrap().data[10..16], &[0; 6]);
        assert_eq!(&show.ds_buffer.as_ref().unwrap().data[0..4], &[0; 4]);

        // Pause -> Stop + ISHOW_PAUSED.
        assert_eq!(show.pause(), Ls3dResult::Ok);
        assert_eq!(show.get_event(), ISHOW_EVENT_PAUSED);

        // Re-playing after pause when unfilled refills from current cursor without seeking to 0.
        assert_eq!(show.play(), Ls3dResult::Ok);
        assert_ne!(show.flags & ISHOW_PLAYING, 0);
        assert_ne!(show.flags & ISHOW_FILLED, 0);

        // Close cleans up Ogg resources and thread/event.
        show.close();
        assert!(!show.init);
        assert_eq!(show.dta_handle, DTA_INVALID_HANDLE);
        assert!(show.vorbis_file.is_none());
        assert!(!show.has_event);
        assert!(!show.has_thread);
    }

    #[test]
    fn test_defensive_edge_cases_and_error_paths() {
        let mut g = IGraph::new();
        let mut log = DebugLog::new("app.exe");

        // Uninitialized IShow returns ErrNotInitialized across playback methods.
        let mut show = g.create_ishow();
        assert_eq!(show.play(), Ls3dResult::ErrNotInitialized);
        assert_eq!(show.stop(), Ls3dResult::ErrNotInitialized);
        assert_eq!(show.pause(), Ls3dResult::ErrNotInitialized);
        assert_eq!(
            show.process_bink_frame(&mut log),
            Ls3dResult::ErrNotInitialized
        );
        assert_eq!(
            show.render_current_frame(&mut g, &mut log),
            Ls3dResult::ErrNotInitialized
        );
        assert_eq!(
            show.render_video_until_key_press_or_end(&mut g, &mut log, 4),
            Ls3dResult::ErrNotInitialized
        );

        // Invalid / zero / oversized dimensions in CreateRegions return Unknown safely.
        g.max_texture_width = 0;
        g.max_texture_height = 0;
        assert_eq!(create_regions(0, 10, &mut show, &mut g), D3DFormat::Unknown);
        assert_eq!(
            create_regions(-5, 10, &mut show, &mut g),
            D3DFormat::Unknown
        );
        assert_eq!(
            create_regions(100_000, 100_000, &mut show, &mut g),
            D3DFormat::Unknown
        );

        // 16-bit R5G6B5 CopyFrameToAllTextures and truncated DoRenderSample do not panic.
        g.max_texture_width = 4;
        g.max_texture_height = 4;
        g.texture_pixel_format = D3DFormat::R5G6B5;
        assert_eq!(create_regions(2, 2, &mut show, &mut g), D3DFormat::R5G6B5);
        let mut bink = BinkVideo::new(2, 2, 1);
        bink.frame_pixels_rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
        show.bink = Some(bink);
        copy_frame_to_all_textures(&mut show, &mut log);
        // Pure red in R5G6B5 is 0xF800 (little-endian [0x00, 0xF8]).
        assert_eq!(&show.region_list[0].texture.pixels[0..2], &[0x00, 0xF8]);

        let mut tr = CTextureRenderer::new();
        tr.vid_width = 2;
        tr.vid_height = 2;
        tr.vid_pitch = 4;
        tr.texture_format = D3DFormat::R5G6B5;
        // Truncated sample buffer (only 2 bytes) must not panic.
        assert_eq!(
            tr.do_render_sample(&mut show, &[0x12, 0x34], &mut log),
            S_OK
        );
        assert_eq!(show.decoded_frame_num, 1);

        // Failure injection on ResetDevice, KeyboardInit, MouseInit.
        g.device.active = true;
        g.device.fail_reset = true;
        let mut rhost = ResetDeviceHost::default();
        assert_eq!(
            reset_device(&mut g, &mut rhost, &mut log, true),
            Ls3dResult::ErrGeneric
        );
        g.device.fail_reset = false;
        g.device.fail_shader_index = Some(1);
        assert_eq!(
            reset_device(&mut g, &mut rhost, &mut log, false),
            Ls3dResult::ErrGeneric
        );

        assert_eq!(g.keyboard_init(0, &mut log), Ls3dResult::ErrGeneric);
        assert_eq!(
            g.mouse_init(MOUSEMODE_CURSOR, &mut log),
            Ls3dResult::ErrGeneric as i32
        );
    }

    #[test]
    fn test_create_texture_renderer_do_render_sample_and_dtors() {
        let mut g = IGraph::new();
        g.max_texture_width = 4;
        g.max_texture_height = 4;
        g.truecolor_texture_format = D3DFormat::A8R8G8B8;
        let mut log = DebugLog::new("app.exe");

        let mut show = g.create_ishow();
        show.flags = ISHOW_TRUECOLOR;
        show.has_media_seeking = true;
        show.has_media_control = true;
        show.has_media_event = true;
        show.has_basic_audio = true;
        show.graph_builder = Some(DirectShowGraph {
            connected_video_size: Some((4, 2, 32)),
            splitter_on_connect: Some(GraphFilter {
                name: String::from("AVI Splitter"),
                pins: vec![
                    FilterPin {
                        name: String::from("Stream 00"),
                        media_types: vec![MediaMajorType::Video],
                    },
                    FilterPin {
                        name: String::from("Stream 01"),
                        media_types: vec![MediaMajorType::Audio],
                    },
                ],
                ref_count: 1,
            }),
            ..DirectShowGraph::default()
        });

        assert_eq!(
            show.create_texture_renderer("intro.avi", &mut g, &mut log),
            S_OK
        );
        assert_eq!(show.region_list.len(), 1);
        assert!(show
            .texture_renderer
            .as_ref()
            .unwrap()
            .sound_renderer
            .is_some());
        assert_eq!(
            show.graph_builder.as_ref().unwrap().connections,
            vec![
                (String::from("Output"), String::from("In")),
                (
                    String::from("Stream 01"),
                    String::from("Audio Input pin (rendered)")
                ),
            ]
        );

        // Bottom-up 4x2 RGB32 sample: row 0 in sample is bottom (y=1), row 1 is top (y=0).
        let mut sample = vec![0u8; 4 * 2 * 4];
        sample[0..4].copy_from_slice(&[10, 20, 30, 40]); // bottom-left -> dst row 1
        sample[16..20].copy_from_slice(&[50, 60, 70, 80]); // top-left -> dst row 0

        let mut tr = show.texture_renderer.take().unwrap();
        assert_eq!(tr.do_render_sample(&mut show, &sample, &mut log), S_OK);
        assert_eq!(show.decoded_frame_num, 1);
        assert_eq!(&show.region_list[0].texture.pixels[0..4], &[50, 60, 70, 80]);
        assert_eq!(
            &show.region_list[0].texture.pixels[16..20],
            &[10, 20, 30, 40]
        );

        // Scalar deleting destructor releases sound renderer and honors flag bit 0.
        assert!(tr.scalar_deleting_destructor(1));
        assert!(tr.destroyed);
        assert!(tr.sound_renderer_released);
        assert!(tr.sound_renderer.is_none());

        // IShow destructor releases COM interfaces in exact order.
        show.destroy();
        assert_eq!(
            show.com_release_order,
            vec![
                "IMediaSeeking",
                "IMediaControl",
                "IMediaEvent",
                "IBasicAudio",
                "IGraphBuilder",
            ]
        );
    }

    #[test]
    fn test_m18_round1_fixes_regressions() {
        let mut log = DebugLog::new("app.exe");

        // #7: BinkVideo::new and DirectSoundBuffer::new cap extreme dimensions/sizes safely.
        let huge_bink = BinkVideo::new(u32::MAX, u32::MAX, 1);
        assert_eq!(huge_bink.width, 0);
        assert_eq!(huge_bink.height, 0);
        assert!(huge_bink.frame_pixels_rgba.is_empty());

        let over_dim_bink = BinkVideo::new(u32::from(MAX_TEXTURE_DIM) + 1, 16, 1);
        assert_eq!(over_dim_bink.width, 0);
        assert!(over_dim_bink.frame_pixels_rgba.is_empty());

        let huge_ds = DirectSoundBuffer::new(usize::MAX);
        assert!(huge_ds.data.is_empty());

        // #11: Mismatched keyboard_data / old_keyboard_data lengths do not panic.
        let mut g = IGraph::new();
        g.di.initialized = true;
        g.old_keyboard_data.truncate(16);
        g.di.keyboard_snapshot = vec![0u8; 16];
        g.di.keyboard_snapshot[5] = 0x80;
        assert_eq!(g.keyboard_init(0, &mut log), Ls3dResult::Ok);
        assert_eq!(g.old_keyboard_data[5], 0x80);
        g.keyboard_data.truncate(8);
        assert_eq!(g.update_keyboard_data(), Ls3dResult::Ok);

        // #12: IShow::prepare_verts saturates region.x + region.sx and region.y + region.sy.
        let mut show = g.create_ishow();
        show.rect = Rect {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };
        show.bink = Some(BinkVideo::new(4, 4, 2));
        show.region_list.push(ShowRegion {
            texture: g.create_itexture(),
            verts: [TlVertex::default(); 4],
            x: i32::MAX,
            y: i32::MAX,
            sx: 16,
            sy: 16,
        });
        show.prepare_verts();
        assert!(show.region_list[0].verts[1].x.is_finite());
        assert!(show.region_list[0].verts[2].y.is_finite());

        // #13: create_regions checks i64 cap and stages atomically on failure.
        let mut show_atomic = g.create_ishow();
        g.max_texture_width = 1;
        g.max_texture_height = 1;
        assert_eq!(
            create_regions(i32::MAX, i32::MAX, &mut show_atomic, &mut g),
            D3DFormat::Unknown
        );
        assert!(show_atomic.region_list.is_empty());

        // #23: draw_indexed_primitive_list validates IB before mutating VB state.
        let mut g_hwtl = IGraph::new();
        g_hwtl.hardware_caps = HWCAPS_HWTL;
        g_hwtl.vb.allocated = true;
        g_hwtl.ib.allocated = true;
        g_hwtl.vb.vertices = vec![LVertex::default(); 16];
        g_hwtl.ib.indices = vec![0u16; 2]; // Too small for 1 triangle (3 indices).
        g_hwtl.vb_pos = 1;
        let verts = [LVertex {
            x: 9.0,
            ..LVertex::default()
        }; 3];
        let idxs = [0u16, 1, 2];
        assert_eq!(
            g_hwtl.draw_indexed_primitive_list(
                PrimitiveType::TriangleList,
                3,
                &idxs,
                1,
                DrawVertexSlice::LVertices(&verts),
                StreamType::LVertex,
            ),
            Ls3dResult::ErrInvalidParams
        );
        assert_eq!(g_hwtl.vb.nooverwrite_locks, 0);
        assert_eq!(g_hwtl.vb.discard_locks, 0);
        assert_eq!(g_hwtl.vb_pos, 1);
        assert_eq!(g_hwtl.vb.vertices[1].x, 0.0);

        // #24: process_bink_frame / render_current_frame stop when frame_num >= frames.
        let mut show_bink = g.create_ishow();
        show_bink.init = true;
        show_bink.flags = ISHOW_PLAYING;
        let mut bink = BinkVideo::new(2, 2, 2);
        bink.frame_num = 5; // Already past b.frames.
        show_bink.bink = Some(bink);
        assert_eq!(show_bink.process_bink_frame(&mut log), Ls3dResult::Ok);
        assert_eq!(show_bink.flags & ISHOW_PLAYING, 0);
        assert_eq!(show_bink.bink.as_ref().unwrap().frame_num, 0);
        assert_eq!(show_bink.bink.as_ref().unwrap().goto_calls, vec![0]);

        show_bink.flags = ISHOW_PLAYING;
        let mut bink2 = BinkVideo::new(2, 2, 2);
        bink2.frame_num = 5;
        show_bink.bink = Some(bink2);
        assert_eq!(
            show_bink.render_current_frame(&mut g, &mut log),
            Ls3dResult::Ok
        );
        assert_eq!(show_bink.flags & ISHOW_PLAYING, 0);
        assert_eq!(show_bink.bink.as_ref().unwrap().frame_num, 0);
        assert_eq!(show_bink.bink.as_ref().unwrap().goto_calls, vec![0]);

        // #6: copy_frame_to_all_textures handles extreme pitch without overflow.
        let mut show_copy = g.create_ishow();
        g.max_texture_width = 4;
        g.max_texture_height = 4;
        g.truecolor_texture_format = D3DFormat::A8R8G8B8;
        show_copy.flags = ISHOW_TRUECOLOR;
        assert_eq!(
            create_regions(2, 2, &mut show_copy, &mut g),
            D3DFormat::A8R8G8B8
        );
        show_copy.region_list[0].texture.pitch = usize::MAX - 2;
        show_copy.bink = Some(BinkVideo::new(2, 2, 1));
        copy_frame_to_all_textures(&mut show_copy, &mut log);
    }
}
