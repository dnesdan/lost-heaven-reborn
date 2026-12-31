#![forbid(unsafe_code)]
//! Day 6 VC6 Parity Port — `LS3DF.dll` `IGraph.cpp` Part A (first 22 entries).
//!
//! Faithful pure-std behavioral ports of indices `0..22` of `ls3df/IGraph/IGraph.cpp`
//! from VC6-matched `mafia-re`:
//! 0.  `IGraph::CreateITexture(name, alpha_name, flags, out)` (`0x1006c2c0`, RVA `0x6c2c0`)
//! 1.  `IGraph::SetAppNameDebug` (`0x1006c8b0`, RVA `0x6c8b0`)
//! 2.  `IGraph::ProcessWinMessages` (`0x1006ca40`, RVA `0x6ca40`)
//! 3.  `IGraph::Clear` (`0x1006cc50`, RVA `0x6cc50`)
//! 4.  `IGraph::ResetRenderProps` (`0x1006cca0`, RVA `0x6cca0`)
//! 5.  `IGraph::SetState` (`0x1006cd40`, RVA `0x6cd40`)
//! 6.  `IGraph::GetState` (`0x1006d350`, RVA `0x6d350`)
//! 7.  `IGraph::SetWorldMatrix` (`0x1006d450`, RVA `0x6d450`)
//! 8.  `IGraph::BeginScene` (`0x1006d470`, RVA `0x6d470`)
//! 9.  `IGraph::EndScene` (`0x1006d4a0`, RVA `0x6d4a0`)
//! 10. `IGraph::Present` (`0x1006d4c0`, RVA `0x6d4c0`)
//! 11. `IGraph::DrawPrimitiveList` (`0x1006d640`, RVA `0x6d640`)
//! 12. `IGraph::SetViewPort` (`0x1006e740`, RVA `0x6e740`)
//! 13. `IGraph::GetViewPort` (`0x1006e780`, RVA `0x6e780`)
//! 14. `IGraph::Init` (`0x1006e790`, RVA `0x6e790`)
//! 15. `IGraph::IsInit` (`0x10070180`, RVA `0x70180`)
//! 16. `IGraph::GetResInitDesc` (`0x10070190`, RVA `0x70190`)
//! 17. `IGraph::Close` (`0x100701a0`, RVA `0x701a0`)
//! 18. `IGraph::Scrn_sx` (`0x100704e0`, RVA `0x704e0`)
//! 19. `IGraph::Scrn_sy` (`0x10070500`, RVA `0x70500`)
//! 20. `IGraph::BPP` (`0x10070520`, RVA `0x70520`)
//! 21. `IGraph::GetD3DFormat` (`0x10070530`, RVA `0x70530`)

use std::cmp::Ordering;
use std::fmt;

// ============================================================================
// LS3D Result Codes (`ls3df/ls3df.h`)
// ============================================================================

pub const I3D_OK: i32 = 0;
pub const I3DERR_NOFILE: i32 = 0x8000_0001_u32 as i32;
pub const I3DERR_OUTOFMEM: i32 = 0x8000_0002_u32 as i32;
pub const I3DERR_BADTEXTUREFORMAT: i32 = 0x8000_0003_u32 as i32;
pub const I3DERR_BADTEXTURE: i32 = 0x8000_0004_u32 as i32;
pub const I3DERR_GENERIC: i32 = 0x8000_0005_u32 as i32;
pub const I3DERR_INVALIDPARAMS: i32 = 0x8000_0007_u32 as i32;
pub const I3DERR_NOTINITIALIZED: i32 = 0x8000_0009_u32 as i32;
pub const I3DERR_UNSUPPORTED: i32 = 0x8000_000e_u32 as i32;

// ============================================================================
// IGraph Init / Hardware / Problem / Texture / Keyboard / Mouse Constants
// ============================================================================

/// `IGRAPH_INIT_DESC::flags` (`IGraph.h`).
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

/// `m_HardwareCaps` (`ls3df.h`).
pub const HWCAPS_HWTL: u32 = 0x01;
pub const HWCAPS_TABLEFOG: u32 = 0x04;
pub const HWCAPS_DXT: u32 = 0x08;
pub const HWCAPS_STENCIL: u32 = 0x10;
pub const HWCAPS_GAMMA: u32 = 0x20;
pub const HWCAPS_GAMMA8: u32 = 0x40;
pub const HWCAPS_SINGLEPASS: u32 = 0x80;

/// `m_ProblemFlags` (`I3D/render/render_state.h`).
pub const PROBLEM_CLIP_ALWAYS: u32 = 0x0002;
pub const PROBLEM_NO_MODULATE2X: u32 = 0x0004;
pub const PROBLEM_NO_DXT: u32 = 0x0008;
pub const PROBLEM_NO_BLENDFACTORALPHA: u32 = 0x0010;
pub const PROBLEM_NO_BLENDCURRENTALPHA: u32 = 0x0020;
pub const PROBLEM_NO_ADD: u32 = 0x0040;
pub const PROBLEM_NO_FOG: u32 = 0x0080;
pub const PROBLEM_ZBIAS_SCALE: u32 = 0x0100;

/// `ITexture::Create` flags (`IGraph.h`).
pub const ITC_FROM_MEMORY: u32 = 0x0000_0001;
pub const ITC_ALPHA: u32 = 0x0000_0002;
pub const ITC_USE_ALPHA: u32 = 0x0000_0004;
pub const ITC_COLORKEY: u32 = 0x0000_0008;
pub const ITC_MANAGED: u32 = 0x0000_0040;
pub const ITC_DITHER: u32 = 0x0000_0080;
pub const ITC_MIPMAP: u32 = 0x0000_0100;
pub const ITC_DXT: u32 = 0x0000_0200;
pub const ITC_TRUECOLOR: u32 = 0x0000_0400;
pub const ITC_UNCACHED: u32 = 0x0020_0000;

/// Alpha state modes (`ls3df.h`).
pub const ALPHASTATE_NONE: u32 = 0;
pub const ALPHASTATE_BLEND: u32 = 1;
pub const ALPHASTATE_BLEND_ALL: u32 = 2;
pub const ALPHASTATE_TEST: u32 = 3;

/// Blend state modes (`ls3df.h`).
pub const BLENDSTATE_ALPHA: u32 = 0;
pub const BLENDSTATE_ADD_ALPHA: u32 = 1;
pub const BLENDSTATE_ADD: u32 = 2;
pub const BLENDSTATE_MODULATE: u32 = 3;
pub const BLENDSTATE_MODULATE2X: u32 = 4;

/// Z compare modes (`render_state.h`).
pub const ZFUNC_ALWAYS: u32 = 0;
pub const ZFUNC_LESSEQUAL: u32 = 1;

/// Vertex format ids (`ls3df.h`).
pub const VF_LVERTEX: u32 = 0;
pub const VF_LVERTEX2: u32 = 1;
pub const VF_TLVERTEX: u32 = 4;
pub const VF_TLVERTEX2: u32 = 5;
pub const VF_VERTEX: u32 = 6;

/// Keyboard/mouse and buffer sizes (`IGraph.cpp`, `IGraph.h`).
pub const KBINIT_EXCLUSIVE: u32 = 0x1;
pub const KBINIT_WINMESSAGES: u32 = 0x2;
pub const MOUSEMODE_NONE: i32 = -1;
pub const IGRAPH_KEY_BUFFER_SIZE: usize = 32;
pub const IGRAPH_VB_SIZE: u32 = 15_000;
pub const IGRAPH_IB_SIZE: u32 = 45_000;
pub const RS_LAST: usize = 63;
pub const LVERTEX_STRIDE: u32 = 24;
pub const TLVERTEX_STRIDE: u32 = 32;
pub const APP_NAME_DEBUG_BUF_LEN: usize = 252;
pub const TEXTURE_UID_WRAP: u16 = 0x7fff;

/// PCI vendor IDs recognized by `IGraph::Init` (`IGraph.cpp:1626-1630`).
pub const VENDOR_ATI: u32 = 0x1002;
pub const VENDOR_MATROX: u32 = 0x102b;
pub const VENDOR_3DFX: u32 = 0x121a;
pub const VENDOR_S3: u32 = 0x5333;

/// Resource menu id (`res/resource.h`).
pub const IDR_MENU: u32 = 123;

// ============================================================================
// Win32 / DirectInput / Direct3D8 Constants
// ============================================================================

pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_CHAR: u32 = 0x0102;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;

pub const DIK_ESCAPE: u32 = 0x01;
pub const DIK_BACK: u32 = 0x0E;
pub const DIK_TAB: u32 = 0x0F;
pub const DIK_UP: u32 = 0xC8;
pub const DIK_LEFT: u32 = 0xCB;
pub const DIK_RIGHT: u32 = 0xCD;
pub const DIK_DOWN: u32 = 0xD0;

pub const CS_CLASSDC: u32 = 0x0020;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_WINDOWED_STYLE: u32 = WS_POPUP | WS_VISIBLE | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

pub const SM_CYCAPTION: i32 = 4;
pub const SM_CXFIXEDFRAME: i32 = 7;
pub const SM_CYFIXEDFRAME: i32 = 8;
pub const SM_CYMENU: i32 = 15;
pub const SM_SWAPBUTTON: i32 = 23;
pub const THREAD_PRIORITY_NORMAL: i32 = 0;

pub const D3D_SDK_VERSION: u32 = 220;
pub const DIRECTINPUT_VERSION: u32 = 0x0800;
pub const D3DENUM_NO_WHQL_LEVEL: u32 = 0x0000_0002;

pub const D3DERR_DEVICELOST: i32 = 0x8876_0868_u32 as i32;
pub const D3DERR_DEVICENOTRESET: i32 = 0x8876_0869_u32 as i32;

pub const D3DCLEAR_TARGET: u32 = 0x0000_0001;
pub const D3DCLEAR_ZBUFFER: u32 = 0x0000_0002;
pub const D3DCLEAR_STENCIL: u32 = 0x0000_0004;

pub const D3DDEVTYPE_HAL: u32 = 1;
pub const D3DDEVTYPE_REF: u32 = 2;

pub const D3DCREATE_MULTITHREADED: u32 = 0x0000_0004;
pub const D3DCREATE_SOFTWARE_VERTEXPROCESSING: u32 = 0x0000_0020;
pub const D3DCREATE_MIXED_VERTEXPROCESSING: u32 = 0x0000_0080;

pub const D3DDEVCAPS_HWTRANSFORMANDLIGHT: u32 = 0x0001_0000;
pub const D3DCAPS2_FULLSCREENGAMMA: u32 = 0x0002_0000;

pub const D3DTEXOPCAPS_MODULATE2X: u32 = 0x0000_0010;
pub const D3DTEXOPCAPS_ADD: u32 = 0x0000_0040;
pub const D3DTEXOPCAPS_BLENDFACTORALPHA: u32 = 0x0000_2000;
pub const D3DTEXOPCAPS_BLENDCURRENTALPHA: u32 = 0x0000_8000;

pub const D3DUSAGE_DEPTHSTENCIL: u32 = 0x0000_0002;
pub const D3DUSAGE_WRITEONLY: u32 = 0x0000_0008;
pub const D3DUSAGE_SOFTWAREPROCESSING: u32 = 0x0000_0010;
pub const D3DUSAGE_DYNAMIC: u32 = 0x0000_0200;

pub const D3DRTYPE_SURFACE: u32 = 1;
pub const D3DRTYPE_TEXTURE: u32 = 3;

pub const D3DSWAPEFFECT_DISCARD: u32 = 1;
pub const D3DSWAPEFFECT_FLIP: u32 = 2;

pub const D3DMULTISAMPLE_NONE: u32 = 0;
pub const D3DMULTISAMPLE_2_SAMPLES: u32 = 2;
pub const D3DMULTISAMPLE_4_SAMPLES: u32 = 4;

pub const D3DPRESENT_INTERVAL_ONE: u32 = 0x0000_0001;
pub const D3DPRESENT_INTERVAL_IMMEDIATE: u32 = 0x8000_0000;

pub const D3DTS_WORLD: u32 = 256;

/// D3D8 FVF constants.
pub const D3DFVF_XYZ: u32 = 0x0002;
pub const D3DFVF_XYZRHW: u32 = 0x0004;
pub const D3DFVF_DIFFUSE: u32 = 0x0040;
pub const D3DFVF_SPECULAR: u32 = 0x0080;
pub const D3DFVF_TEX1: u32 = 0x0100;
pub const D3DFVF_LVERTEX: u32 = D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_TEX1;
pub const D3DFVF_TLVERTEX: u32 = D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_SPECULAR | D3DFVF_TEX1;

/// D3D8 Vertex Shader Declaration tokens (`D3DVSD_*`).
pub const D3DVSD_STREAM_0: u32 = 0x2000_0000;
pub const D3DVSD_REG_POS_FLOAT3: u32 = 0x4002_0000;
pub const D3DVSD_REG_DIFFUSE_D3DCOLOR: u32 = 0x4004_0005;
pub const D3DVSD_REG_TEXCOORD0_FLOAT2: u32 = 0x4001_0007;
pub const D3DVSD_REG_TEXCOORD1_FLOAT2: u32 = 0x4001_0008;
pub const D3DVSD_END: u32 = 0xFFFF_FFFF;

/// D3D8 RenderState IDs (`D3DRENDERSTATETYPE`).
pub const D3DRS_ZENABLE: u32 = 7;
pub const D3DRS_SHADEMODE: u32 = 9;
pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_ALPHATESTENABLE: u32 = 15;
pub const D3DRS_SRCBLEND: u32 = 19;
pub const D3DRS_DESTBLEND: u32 = 20;
pub const D3DRS_CULLMODE: u32 = 22;
pub const D3DRS_ZFUNC: u32 = 23;
pub const D3DRS_ALPHAREF: u32 = 24;
pub const D3DRS_ALPHAFUNC: u32 = 25;
pub const D3DRS_DITHERENABLE: u32 = 26;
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
pub const D3DRS_SOFTWAREVERTEXPROCESSING: u32 = 153;
pub const D3DRS_MULTISAMPLEANTIALIAS: u32 = 161;

/// D3D8 TextureStageState IDs (`D3DTEXTURESTAGESTATETYPE`).
pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTSS_COLORARG1: u32 = 2;
pub const D3DTSS_COLORARG2: u32 = 3;
pub const D3DTSS_ALPHAOP: u32 = 4;
pub const D3DTSS_ALPHAARG1: u32 = 5;
pub const D3DTSS_ALPHAARG2: u32 = 6;
pub const D3DTSS_TEXCOORDINDEX: u32 = 11;
pub const D3DTSS_ADDRESSU: u32 = 13;
pub const D3DTSS_ADDRESSV: u32 = 14;
pub const D3DTSS_MAGFILTER: u32 = 16;
pub const D3DTSS_MINFILTER: u32 = 17;
pub const D3DTSS_MIPFILTER: u32 = 18;
pub const D3DTSS_MIPMAPLODBIAS: u32 = 19;

/// D3D8 Render/Texture enums.
pub const D3DBLEND_ZERO: u32 = 1;
pub const D3DBLEND_ONE: u32 = 2;
pub const D3DBLEND_SRCCOLOR: u32 = 3;
pub const D3DBLEND_SRCALPHA: u32 = 5;
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
pub const D3DBLEND_DESTCOLOR: u32 = 9;

pub const D3DCULL_NONE: u32 = 1;
pub const D3DCULL_CW: u32 = 2;
pub const D3DCULL_CCW: u32 = 3;

pub const D3DCMP_LESSEQUAL: u32 = 4;
pub const D3DCMP_GREATEREQUAL: u32 = 7;
pub const D3DCMP_ALWAYS: u32 = 8;

pub const D3DZB_FALSE: u32 = 0;
pub const D3DZB_TRUE: u32 = 1;
pub const D3DZB_USEW: u32 = 2;

pub const D3DTADDRESS_WRAP: u32 = 1;
pub const D3DTADDRESS_CLAMP: u32 = 3;

pub const D3DTOP_DISABLE: u32 = 1;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTOP_MODULATE2X: u32 = 5;

pub const D3DTEXF_POINT: u32 = 1;
pub const D3DTEXF_LINEAR: u32 = 2;
pub const D3DSHADE_GOURAUD: u32 = 2;
pub const D3DFOG_LINEAR: u32 = 3;

pub const D3DTA_DIFFUSE: u32 = 0;
pub const D3DTA_CURRENT: u32 = 1;
pub const D3DTA_TEXTURE: u32 = 2;

pub const D3DPT_POINTLIST: u32 = 1;
pub const D3DPT_LINELIST: u32 = 2;
pub const D3DPT_LINESTRIP: u32 = 3;
pub const D3DPT_TRIANGLELIST: u32 = 4;
pub const D3DPT_TRIANGLESTRIP: u32 = 5;
pub const D3DPT_TRIANGLEFAN: u32 = 6;

/// D3D8 surface/texture formats (`D3DFORMAT`).
pub const D3DFMT_UNKNOWN: u32 = 0;
pub const D3DFMT_R8G8B8: u32 = 20;
pub const D3DFMT_A8R8G8B8: u32 = 21;
pub const D3DFMT_X8R8G8B8: u32 = 22;
pub const D3DFMT_R5G6B5: u32 = 23;
pub const D3DFMT_X1R5G5B5: u32 = 24;
pub const D3DFMT_A1R5G5B5: u32 = 25;
pub const D3DFMT_A4R4G4B4: u32 = 26;
pub const D3DFMT_R3G3B2: u32 = 27;
pub const D3DFMT_A8: u32 = 28;
pub const D3DFMT_A8R3G3B2: u32 = 29;
pub const D3DFMT_X4R4G4B4: u32 = 30;
pub const D3DFMT_A8P8: u32 = 40;
pub const D3DFMT_P8: u32 = 41;
pub const D3DFMT_L8: u32 = 50;
pub const D3DFMT_A8L8: u32 = 51;
pub const D3DFMT_A4L4: u32 = 52;
pub const D3DFMT_V8U8: u32 = 60;
pub const D3DFMT_L6V5U5: u32 = 61;
pub const D3DFMT_X8L8V8U8: u32 = 62;
pub const D3DFMT_Q8W8V8U8: u32 = 63;
pub const D3DFMT_V16U16: u32 = 64;
pub const D3DFMT_W11V11U10: u32 = 65;
pub const D3DFMT_UYVY: u32 = 0x5956_5955;
pub const D3DFMT_YUY2: u32 = 0x3259_5559;
pub const D3DFMT_DXT1: u32 = 0x3154_5844;
pub const D3DFMT_DXT2: u32 = 0x3254_5844;
pub const D3DFMT_DXT3: u32 = 0x3354_5844;
pub const D3DFMT_DXT4: u32 = 0x3454_5844;
pub const D3DFMT_DXT5: u32 = 0x3554_5844;
pub const D3DFMT_D16_LOCKABLE: u32 = 70;
pub const D3DFMT_D32: u32 = 71;
pub const D3DFMT_D15S1: u32 = 73;
pub const D3DFMT_D24S8: u32 = 75;
pub const D3DFMT_D24X8: u32 = 77;
pub const D3DFMT_D24X4S4: u32 = 79;
pub const D3DFMT_D16: u32 = 80;
pub const D3DFMT_VERTEXDATA: u32 = 100;
pub const D3DFMT_INDEX16: u32 = 101;
pub const D3DFMT_INDEX32: u32 = 102;
pub const D3DFMT_FORCE_DWORD: u32 = 0x7fff_ffff;

/// Original VC6 source path emitted by `DX_ERROR` (`IGraph.cpp:1475`).
pub const IGRAPH_ORIG_SOURCE_FILE: &str = "C:\\MyProjects\\engine8\\IGraph\\IGraph.cpp";

// ============================================================================
// Portable Value Types
// ============================================================================

/// Render state key for `IGraph::SetState` / `IGraph::GetState` (`DX_STATE` in `IGraph.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum DxState {
    Alpha = 0,
    Blend = 1,
    Clipping = 2,
    Cull = 3,
    ColorOp = 4,
    ColorOp1 = 5,
    ColorOp2 = 6,
    AlphaOp = 7,
    ZBias = 8,
    AddressU = 9,
    AddressV = 10,
    AlphaRef = 11,
    ZFunc = 12,
    ZWrite = 13,
    ZEnable = 14,
    Clamp = 15,
    Fog = 16,
}

/// Primitive topology for `IGraph::DrawPrimitiveList` (`PRIMITIVE_TYPE` in `IGraph.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum PrimitiveType {
    PointList = 0,
    LineList = 1,
    LineStrip = 2,
    TriangleList = 3,
    TriangleFan = 4,
    TriangleStrip = 5,
    PointSprite = 6,
}

/// Vertex stream type for `IGraph::DrawPrimitiveList` (`LS3D_STREAM_TYPE` in `IGraph.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Ls3dStreamType {
    LVertex = 0,
    TlVertex = 1,
}

/// Win32 `RECT` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// `IGRAPH_INIT_DESC` (`IGraph.h:168-179`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IGraphInitDesc {
    pub hinstance: u32,
    pub adapter: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub child_rect: WinRect,
    pub bpp: u8,
    pub refresh_rate: u8,
    pub flags: u32,
    pub menu: u32,
}

/// `LS3D_VIEWPORT` / `D3DVIEWPORT8` (`IGraph.h:210-214`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ls3dViewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_z: f32,
    pub max_z: f32,
}

/// `LS3DGAMMARAMP` / `D3DGAMMARAMP` (`IGraph.h:217-221`).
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

/// 4x4 row-major matrix (`S_matrix` / `D3DMATRIX`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Matrix4x4 {
    pub m: [[f32; 4]; 4],
}

/// `D3DDISPLAYMODE` (`d3d8types.h`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct D3dDisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: u32,
    pub format: u32,
}

/// `D3DPRESENT_PARAMETERS` (`d3d8types.h`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct D3dPresentParameters {
    pub back_buffer_width: u32,
    pub back_buffer_height: u32,
    pub back_buffer_format: u32,
    pub back_buffer_count: u32,
    pub multi_sample_type: u32,
    pub swap_effect: u32,
    pub h_device_window: u32,
    pub windowed: bool,
    pub enable_auto_depth_stencil: bool,
    pub auto_depth_stencil_format: u32,
    pub flags: u32,
    pub fullscreen_refresh_rate_in_hz: u32,
    pub fullscreen_presentation_interval: u32,
}

/// Subset of `D3DADAPTER_IDENTIFIER8` read by `IGraph::Init`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct D3dAdapterIdentifier {
    pub driver: String,
    pub description: String,
    pub driver_version_high: u32,
    pub driver_version_low: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub sub_sys_id: u32,
    pub revision: u32,
    pub device_identifier: [u8; 16],
}

/// Subset of `D3DCAPS8` read by `IGraph::Init`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct D3dCaps8 {
    pub caps2: u32,
    pub dev_caps: u32,
    pub max_texture_width: u32,
    pub max_texture_height: u32,
    pub max_simultaneous_textures: u32,
    pub texture_op_caps: u32,
}

/// Subset of `OSVERSIONINFOEXA` read by `IGraph::Init`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OsVersionInfo {
    pub major_version: u32,
    pub minor_version: u32,
    pub build_number: u32,
    pub csd_version: String,
}

/// Subset of `_p_info` read by `IGraph::Init`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CpuInfo {
    pub v_name: String,
    pub model_name: String,
    pub family: i32,
    pub model: i32,
    pub stepping: i32,
}

/// Win32 `MSG` subset processed by `IGraph::ProcessWinMessages`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WinMsg {
    pub hwnd: u32,
    pub message: u32,
    pub wparam: u32,
    pub lparam: u32,
}

/// Parameters for `CreateWindowExA` inside `IGraph::Init`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCreateDesc {
    pub ex_style: u32,
    pub class_name: String,
    pub window_name: String,
    pub style: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub parent_hwnd: u32,
    pub menu: u32,
    pub hinstance: u32,
}

/// Query for `IDirect3D8::CheckDeviceFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceFormatQuery {
    pub adapter: u32,
    pub device_type: u32,
    pub adapter_format: u32,
    pub usage: u32,
    pub rtype: u32,
    pub check_format: u32,
}

/// Query for `IDirect3D8::CheckDepthStencilMatch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepthStencilMatchQuery {
    pub adapter: u32,
    pub device_type: u32,
    pub adapter_format: u32,
    pub render_target_format: u32,
    pub depth_stencil_format: u32,
}

/// Query for `IDirect3D8::CheckDeviceMultiSampleType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiSampleQuery {
    pub adapter: u32,
    pub device_type: u32,
    pub surface_format: u32,
    pub windowed: bool,
    pub multi_sample_type: u32,
}

/// Parameters for `IDirect3D8::CreateDevice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceCreateDesc {
    pub adapter: u32,
    pub device_type: u32,
    pub focus_window: u32,
    pub behavior_flags: u32,
    pub present_params: D3dPresentParameters,
}

/// Parameters for `VBManager::m_Alloc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VbAllocDesc {
    pub fvf: u32,
    pub usage: u32,
    pub stride: u32,
    pub count: u32,
    pub vertex_format: u32,
    pub system_mem: bool,
}

/// `COMPLETE_VB_STRUCT` handle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompleteVbStruct {
    pub allocated: bool,
    pub vb_id: u32,
    pub base: u32,
}

/// `COMPLETE_IB_STRUCT` handle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompleteIbStruct {
    pub allocated: bool,
    pub ib_id: u32,
    pub base: u32,
}

/// Tracked `ITexture` record inside `m_CachedTextureList` / `m_UncachedTextureList`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureRecord {
    pub uid: u16,
    pub file_name: String,
    pub name: String,
    pub alpha_file_name: String,
    pub alpha_name: String,
    pub create_flags: u32,
    pub ref_count: i32,
}

/// `DIMOUSESTATE` subset reset by `MouseClose`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MouseData {
    pub lx: i32,
    pub ly: i32,
    pub lz: i32,
    pub buttons: [u8; 4],
}

// ============================================================================
// Pure Helper Functions
// ============================================================================

/// Returns the Direct3D8 format name string (`IGraph::GetFormatName`, `IGraph.cpp:1367`).
pub fn format_name(format: u32) -> &'static str {
    match format {
        D3DFMT_UNKNOWN => "D3DFMT_UNKNOWN",
        D3DFMT_R8G8B8 => "D3DFMT_R8G8B8",
        D3DFMT_R3G3B2 => "D3DFMT_R3G3B2",
        D3DFMT_A8R3G3B2 => "D3DFMT_A8R3G3B2",
        D3DFMT_X4R4G4B4 => "D3DFMT_X4R4G4B4",
        D3DFMT_A8P8 => "D3DFMT_A8P8",
        D3DFMT_A4L4 => "D3DFMT_A4L4",
        D3DFMT_X8L8V8U8 => "D3DFMT_X8L8V8U8",
        D3DFMT_A8R8G8B8 => "D3DFMT_A8R8G8B8",
        D3DFMT_X8R8G8B8 => "D3DFMT_X8R8G8B8",
        D3DFMT_R5G6B5 => "D3DFMT_R5G6B5",
        D3DFMT_X1R5G5B5 => "D3DFMT_X1R5G5B5",
        D3DFMT_A1R5G5B5 => "D3DFMT_A1R5G5B5",
        D3DFMT_A4R4G4B4 => "D3DFMT_A4R4G4B4",
        D3DFMT_A8 => "D3DFMT_A8",
        D3DFMT_P8 => "D3DFMT_P8",
        D3DFMT_L8 => "D3DFMT_L8",
        D3DFMT_A8L8 => "D3DFMT_A8L8",
        D3DFMT_V8U8 => "D3DFMT_V8U8",
        D3DFMT_L6V5U5 => "D3DFMT_L6V5U5",
        D3DFMT_Q8W8V8U8 => "D3DFMT_Q8W8V8U8",
        D3DFMT_W11V11U10 => "D3DFMT_W11V11U10",
        D3DFMT_D32 => "D3DFMT_D32",
        D3DFMT_D15S1 => "D3DFMT_D15S1",
        D3DFMT_D16_LOCKABLE => "D3DFMT_D16_LOCKABLE",
        D3DFMT_D24X8 => "D3DFMT_D24X8",
        D3DFMT_D24X4S4 => "D3DFMT_D24X4S4",
        D3DFMT_V16U16 => "D3DFMT_V16U16",
        D3DFMT_D24S8 => "D3DFMT_D24S8",
        D3DFMT_D16 => "D3DFMT_D16",
        D3DFMT_VERTEXDATA => "D3DFMT_VERTEXDATA",
        D3DFMT_INDEX16 => "D3DFMT_INDEX16",
        D3DFMT_DXT1 => "D3DFMT_DXT1",
        D3DFMT_INDEX32 => "D3DFMT_INDEX32",
        D3DFMT_DXT2 => "D3DFMT_DXT2",
        D3DFMT_YUY2 => "D3DFMT_YUY2",
        D3DFMT_DXT3 => "D3DFMT_DXT3",
        D3DFMT_DXT5 => "D3DFMT_DXT5",
        D3DFMT_DXT4 => "D3DFMT_DXT4",
        D3DFMT_UYVY => "D3DFMT_UYVY",
        D3DFMT_FORCE_DWORD => "D3DFMT_FORCE_DWORD",
        _ => "UNSUPPORTED_FORMAT",
    }
}

/// Exact `SortModesCallback` ordering (`IGraph.cpp:1458`):
/// Width ascending, then Height ascending, then `(int)Format` descending.
pub fn compare_display_modes(a: &D3dDisplayMode, b: &D3dDisplayMode) -> Ordering {
    a.width
        .cmp(&b.width)
        .then_with(|| a.height.cmp(&b.height))
        .then_with(|| (b.format as i32).cmp(&(a.format as i32)))
}

fn strip_directory_prefix(path: &str) -> String {
    match path.rfind(['\\', '/']) {
        Some(idx) => path[idx + 1..].to_string(),
        None => path.to_string(),
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

// ============================================================================
// Host Abstraction Trait
// ============================================================================

/// Platform / D3D8 / DirectInput8 / Engine subsystem host contract for `IGraphCore`.
pub trait IGraphHost {
    fn dbg_printf(&mut self, msg: &str);
    fn dbg_print_guid(&mut self, guid: &[u8; 16]);
    fn dx_get_error_string(&self, hr: i32) -> &'static str {
        match hr {
            D3DERR_DEVICELOST => "D3DERR_DEVICELOST",
            D3DERR_DEVICENOTRESET => "D3DERR_DEVICENOTRESET",
            _ => "D3DERR_GENERIC",
        }
    }

    // Win32 & OS
    fn load_library(&mut self, name: &str) -> Option<u32>;
    fn free_library(&mut self, handle: u32);
    fn get_module_handle(&mut self, name: &str) -> u32;
    fn load_menu(&mut self, module: u32, resource_id: u32) -> u32;
    fn get_system_metrics(&self, index: i32) -> i32;
    fn register_window_class(&mut self, class_name: &str, style: u32, hinstance: u32) -> bool;
    fn create_window_ex(&mut self, desc: &WindowCreateDesc) -> u32;
    fn update_window(&mut self, hwnd: u32);
    fn set_focus(&mut self, hwnd: u32);
    fn set_window_text(&mut self, hwnd: u32, text: &str);
    fn peek_message(&mut self) -> Option<WinMsg>;
    fn is_dialog_message(&mut self, dlg_hwnd: u32, msg: &WinMsg) -> bool;
    fn translate_message(&mut self, msg: &WinMsg);
    fn dispatch_message(&mut self, msg: &WinMsg);
    fn vk_key_scan(&self, ch: u8) -> i16;
    fn map_virtual_key(&self, code: u32, map_type: u32) -> u32;
    /// Sleeps `ms` milliseconds. Returns `true` to keep waiting in a sleep-pump loop,
    /// or `false` if the host cancels the idle wait (prevents infinite loops in headless runs).
    fn sleep(&mut self, ms: u32) -> bool;
    fn time_get_time(&mut self) -> u32;
    fn clip_cursor_none(&mut self);
    fn co_uninitialize(&mut self);
    fn get_version_ex(&self) -> OsVersionInfo;
    fn cpuid(&self) -> CpuInfo;
    fn get_cpu_speed(&self) -> i32;
    fn file_exists(&self, path: &str) -> bool;

    // Threading & synchronization
    fn enter_critical_section(&mut self);
    fn leave_critical_section(&mut self);
    fn create_render_thread(&mut self) -> u32;
    fn set_thread_priority(&mut self, thread: u32, priority: i32);
    fn wait_for_render_thread(&mut self, thread: u32);
    fn terminate_render_thread(&mut self, thread: u32, exit_code: u32);
    fn close_handle(&mut self, handle: u32);

    // Direct3D 8
    fn d3d_create8(&mut self, sdk_version: u32) -> bool;
    fn d3d8_release(&mut self);
    fn d3d_get_adapter_mode_count(&self, adapter: u32) -> u32;
    fn d3d_enum_adapter_modes(&self, adapter: u32, mode_index: u32) -> Option<D3dDisplayMode>;
    fn d3d_get_adapter_display_mode(&self, adapter: u32) -> Result<D3dDisplayMode, i32>;
    fn d3d_get_adapter_identifier(
        &self,
        adapter: u32,
        flags: u32,
    ) -> Result<D3dAdapterIdentifier, i32>;
    fn d3d_get_device_caps(&self, adapter: u32, dev_type: u32) -> Result<D3dCaps8, i32>;
    fn d3d_check_device_format(&self, query: &DeviceFormatQuery) -> i32;
    fn d3d_check_depth_stencil_match(&self, query: &DepthStencilMatchQuery) -> i32;
    fn d3d_check_device_multi_sample_type(&self, query: &MultiSampleQuery) -> i32;
    fn d3d_create_device(&mut self, desc: &DeviceCreateDesc) -> i32;
    fn d3d_device_release(&mut self);
    fn d3d_reset(&mut self, params: &D3dPresentParameters) -> i32;
    fn d3d_test_cooperative_level(&mut self) -> i32;
    fn d3d_clear(&mut self, flags: u32, color: u32, z: f32, stencil: u32);
    fn d3d_begin_scene(&mut self);
    fn d3d_end_scene(&mut self);
    fn d3d_present(&mut self) -> i32;
    fn d3d_set_render_state(&mut self, state: u32, value: u32);
    fn d3d_get_render_state(&self, state: u32) -> u32;
    fn d3d_set_texture_stage_state(&mut self, stage: u32, state: u32, value: u32);
    fn d3d_set_transform(&mut self, state: u32, matrix: &Matrix4x4);
    fn d3d_set_vertex_shader(&mut self, handle: u32);
    fn d3d_create_vertex_shader(&mut self, decl: &[u32], usage: u32) -> Result<u32, i32>;
    fn d3d_begin_state_block(&mut self);
    fn d3d_end_state_block(&mut self) -> u32;
    fn d3d_apply_state_block(&mut self, token: u32);
    fn d3d_delete_state_block(&mut self, token: u32);
    fn d3d_set_viewport(&mut self, viewport: &Ls3dViewport) -> i32;
    fn d3d_draw_primitive_up(
        &mut self,
        prim_type: u32,
        num_prims: u32,
        verts: &[u8],
        stride: u32,
    ) -> i32;
    fn d3d_get_available_texture_mem(&self) -> u32;
    fn d3d_get_gamma_ramp(&self) -> Ls3dGammaRamp;

    // DirectInput 8
    fn di8_create(&mut self, hinstance: u32, version: u32) -> i32;
    fn di8_release(&mut self);
    fn di_keyboard_unacquire_release(&mut self);
    fn di_mouse_unacquire_release(&mut self);

    // Engine buffer / texture / driver / sound subsystems
    fn vb_alloc(&mut self, desc: &VbAllocDesc) -> Option<CompleteVbStruct>;
    fn vb_free(&mut self, vb: &CompleteVbStruct);
    fn vb_free_all_unused(&mut self);
    fn vb_free_all(&mut self);
    fn vb_free_all_vram(&mut self);
    fn ib_alloc(&mut self, usage: u32, count: u32) -> Option<CompleteIbStruct>;
    fn ib_free(&mut self, ib: &CompleteIbStruct);
    fn ib_free_all_unused(&mut self);
    fn ib_free_all(&mut self);
    fn ib_free_all_vram(&mut self);
    fn alloc_texture_object(&mut self) -> bool;
    fn texture_create(
        &mut self,
        uid: u16,
        file_name: &str,
        alpha_name: Option<&str>,
        flags: u32,
    ) -> i32;
    fn texture_release(&mut self, uid: u16);
    fn release_all_managed_textures(&mut self);
    fn restore_managed_textures(&mut self, flags: u32);
    fn update_all_terminated_buffs(&mut self);
    fn i3d_draw_text_2d(&mut self, x: i32, y: i32, text: &str, color: u32, scale: f32);
    fn i3d_set_render_state(&mut self, state: u32, value: i32);
}

// ============================================================================
// IGraph Core State Machine (`ls3df/IGraph/IGraph.cpp`)
// ============================================================================

/// Pure-std behavioral state machine for `IGraph` (`LS3DF.dll` `IGraph.cpp` Part A).
#[derive(Debug, Clone)]
pub struct IGraphCore {
    // Initialization & handles
    pub init_is_ok: bool,
    pub init_desc: IGraphInitDesc,
    pub main_hwnd: u32,
    pub child_hwnd: u32,
    pub d3d8_created: bool,
    pub d3d_device_created: bool,
    pub di8_created: bool,
    pub di_keyboard_created: bool,
    pub keyboard_init_is_ok: bool,
    pub di_mouse_created: bool,
    pub mouse_init_is_ok: bool,
    pub mouse_mode: i32,
    pub mouse_data: MouseData,
    pub left_handed_mouse: bool,
    pub d3d_dev_type: u32,

    // Window title & message pump state
    pub app_name: String,
    pub dlg_hwnd_list: Vec<u32>,
    pub sleeping: bool,
    pub disable_sleeping: bool,
    pub kb_init_flags: u32,
    pub key_buffer: [u32; IGRAPH_KEY_BUFFER_SIZE],
    pub kb_last_key: u32,
    pub kb_last_char1: u32,

    // D3D presentation, viewport, shaders & state block
    pub d3d_present_params: D3dPresentParameters,
    pub d3d_viewport8: Ls3dViewport,
    pub adapter_mode_list: Vec<D3dDisplayMode>,
    pub adapter_format_list: Vec<u32>,
    pub state_block: u32,
    pub vertex_vs: u32,
    pub lvertex_vs: u32,
    pub lvertex2_vs: u32,
    pub scene_begun: bool,

    // Cached render states
    pub curr_cull_state: u32,
    pub cull_mode: u32,
    pub curr_fog_state: u32,
    pub curr_fog_type: i32,
    pub curr_fog_start: f32,
    pub curr_fog_end: f32,
    pub curr_fog_color: u32,
    pub curr_clip_state: u32,
    pub curr_alpha_state: u32,
    pub curr_blend_state: u32,
    pub curr_color_op: u32,
    pub curr_alpha_op: u32,
    pub curr_color_op1: u32,
    pub curr_color_op2: u32,
    pub curr_z_bias: u32,
    pub curr_z_compare: u32,
    pub curr_address_u: u32,
    pub curr_address_v: u32,
    pub curr_vertex_format: u32,
    pub alpha_ref_value: u32,
    pub z_buffer_enable: u32,

    // Capabilities & formats
    pub hardware_caps: u32,
    pub problem_flags: u32,
    pub modulate_2x: u32,
    pub float_128: f32,
    pub max_texture_width: u32,
    pub max_texture_height: u32,
    pub texture_pixel_format: u32,
    pub alpha1_texture_pixel_format: u32,
    pub alpha_texture_pixel_format: u32,
    pub true_color_texture_pixel_format: u32,
    pub dxt_texture_pixel_format: u32,
    pub dxt_alpha_texture_pixel_format: u32,

    // Dynamic buffers & render thread / FPS tracking
    pub global_compl_vb: CompleteVbStruct,
    pub global_compl_ib: CompleteIbStruct,
    pub show_fps: bool,
    pub fps_timer: u32,
    pub fps_counter: i32,
    pub fps_result: i32,
    pub frame_counter: i32,
    pub texture_manager_thread_can_run: bool,
    pub h_texture_manager: u32,

    // Texture lists & maps search directories
    pub texture_uid: u16,
    pub cached_textures: Vec<TextureRecord>,
    pub uncached_textures: Vec<TextureRecord>,
    pub maps_list: Vec<String>,
    pub last_map_dir: String,
    pub last_map_dir_ok: bool,

    // Driver globals mirrored by Init / ResetDevice
    pub volume_stats: [u32; 8],
    pub i3d_render_state: [i32; RS_LAST],
}

impl Default for IGraphCore {
    fn default() -> Self {
        Self::new()
    }
}

impl IGraphCore {
    /// Creates a freshly initialized `IGraphCore` matching `IGraph::IGraph()` (`IGraph.cpp:544`).
    pub fn new() -> Self {
        Self {
            init_is_ok: false,
            init_desc: IGraphInitDesc::default(),
            main_hwnd: 0,
            child_hwnd: 0,
            d3d8_created: false,
            d3d_device_created: false,
            di8_created: false,
            di_keyboard_created: false,
            keyboard_init_is_ok: false,
            di_mouse_created: false,
            mouse_init_is_ok: false,
            mouse_mode: MOUSEMODE_NONE,
            mouse_data: MouseData::default(),
            left_handed_mouse: false,
            d3d_dev_type: D3DDEVTYPE_HAL,

            app_name: "LS3D".to_string(),
            dlg_hwnd_list: Vec::new(),
            sleeping: false,
            disable_sleeping: false,
            kb_init_flags: 0,
            key_buffer: [0; IGRAPH_KEY_BUFFER_SIZE],
            kb_last_key: 0,
            kb_last_char1: 0,

            d3d_present_params: D3dPresentParameters::default(),
            d3d_viewport8: Ls3dViewport::default(),
            adapter_mode_list: Vec::new(),
            adapter_format_list: Vec::new(),
            state_block: 0,
            vertex_vs: 0,
            lvertex_vs: 0,
            lvertex2_vs: 0,
            scene_begun: false,

            curr_cull_state: D3DCULL_CCW,
            cull_mode: D3DCULL_CCW,
            curr_fog_state: 0,
            curr_fog_type: 0,
            curr_fog_start: 0.0,
            curr_fog_end: 300.0,
            curr_fog_color: 0xffff_ffff,
            curr_clip_state: 1,
            curr_alpha_state: ALPHASTATE_NONE,
            curr_blend_state: BLENDSTATE_ALPHA,
            curr_color_op: D3DTOP_MODULATE,
            curr_alpha_op: D3DTOP_MODULATE,
            curr_color_op1: D3DTOP_DISABLE,
            curr_color_op2: D3DTOP_DISABLE,
            curr_z_bias: 0,
            curr_z_compare: ZFUNC_LESSEQUAL,
            curr_address_u: D3DTADDRESS_WRAP,
            curr_address_v: D3DTADDRESS_WRAP,
            curr_vertex_format: VF_LVERTEX,
            alpha_ref_value: 0x20,
            z_buffer_enable: D3DZB_TRUE,

            hardware_caps: 0,
            problem_flags: 0,
            modulate_2x: D3DTOP_MODULATE,
            float_128: 128.0,
            max_texture_width: 0,
            max_texture_height: 0,
            texture_pixel_format: D3DFMT_UNKNOWN,
            alpha1_texture_pixel_format: D3DFMT_UNKNOWN,
            alpha_texture_pixel_format: D3DFMT_UNKNOWN,
            true_color_texture_pixel_format: D3DFMT_UNKNOWN,
            dxt_texture_pixel_format: D3DFMT_UNKNOWN,
            dxt_alpha_texture_pixel_format: D3DFMT_UNKNOWN,

            global_compl_vb: CompleteVbStruct::default(),
            global_compl_ib: CompleteIbStruct::default(),
            show_fps: false,
            fps_timer: 0,
            fps_counter: 0,
            fps_result: 0,
            frame_counter: 1,
            texture_manager_thread_can_run: false,
            h_texture_manager: 0,

            texture_uid: 0,
            cached_textures: Vec::new(),
            uncached_textures: Vec::new(),
            maps_list: Vec::new(),
            last_map_dir: String::new(),
            last_map_dir_ok: false,

            volume_stats: [0; 8],
            i3d_render_state: [0; RS_LAST],
        }
    }

    // ------------------------------------------------------------------------
    // Internal helpers matching IGraph.cpp helpers
    // ------------------------------------------------------------------------

    fn log_dx_error(host: &mut impl IGraphHost, hr: i32, line: i32) {
        let err = host.dx_get_error_string(hr);
        let msg = format!(
            "!! Error detected: {}, File: {}, Line: {} !!",
            err, IGRAPH_ORIG_SOURCE_FILE, line
        );
        host.dbg_printf(&msg);
    }

    fn set_app_name_internal(&mut self, host: &mut impl IGraphHost, name: &str) {
        if self.app_name != name {
            self.app_name.clear();
            self.app_name.push_str(name);
            host.set_window_text(self.main_hwnd, &self.app_name);
        }
    }

    fn search_full_name_in_list(&mut self, host: &impl IGraphHost, name: &str) -> String {
        if name.contains('\\') && host.file_exists(name) {
            return name.to_string();
        }
        if self.last_map_dir_ok {
            let candidate = format!("{}{}", self.last_map_dir, name);
            if host.file_exists(&candidate) {
                return candidate;
            }
        }
        for dir in self.maps_list.iter().rev() {
            let candidate = format!("{}{}", dir, name);
            if host.file_exists(&candidate) {
                self.last_map_dir.clear();
                self.last_map_dir.push_str(dir);
                self.last_map_dir_ok = true;
                return candidate;
            }
        }
        self.last_map_dir_ok = false;
        String::new()
    }

    fn is_depth_format_ok(
        &self,
        host: &impl IGraphHost,
        depth_format: u32,
        adapter_format: u32,
        back_buffer_format: u32,
    ) -> bool {
        let fmt_query = DeviceFormatQuery {
            adapter: self.init_desc.adapter,
            device_type: self.d3d_dev_type,
            adapter_format,
            usage: D3DUSAGE_DEPTHSTENCIL,
            rtype: D3DRTYPE_SURFACE,
            check_format: depth_format,
        };
        if host.d3d_check_device_format(&fmt_query) < 0 {
            return false;
        }
        let match_query = DepthStencilMatchQuery {
            adapter: self.init_desc.adapter,
            device_type: self.d3d_dev_type,
            adapter_format,
            render_target_format: back_buffer_format,
            depth_stencil_format: depth_format,
        };
        host.d3d_check_depth_stencil_match(&match_query) >= 0
    }

    fn is_texture_format_ok(
        &self,
        host: &impl IGraphHost,
        texture_format: u32,
        adapter_format: u32,
    ) -> bool {
        let fmt_query = DeviceFormatQuery {
            adapter: self.init_desc.adapter,
            device_type: self.d3d_dev_type,
            adapter_format,
            usage: 0,
            rtype: D3DRTYPE_TEXTURE,
            check_format: texture_format,
        };
        host.d3d_check_device_format(&fmt_query) >= 0
    }

    fn keyboard_close_internal(&mut self, host: &mut impl IGraphHost) {
        if self.di_keyboard_created {
            host.di_keyboard_unacquire_release();
            self.di_keyboard_created = false;
        }
        self.keyboard_init_is_ok = false;
    }

    fn mouse_close_internal(&mut self, host: &mut impl IGraphHost) {
        if self.di_mouse_created {
            host.di_mouse_unacquire_release();
            self.di_mouse_created = false;
        }
        self.mouse_mode = MOUSEMODE_NONE;
        self.mouse_data = MouseData::default();
        self.mouse_init_is_ok = false;
    }

    /// Rebuilds shaders and the default state block (`ResetDevice`, `IGraph.cpp:1503`).
    pub fn reset_device(&mut self, host: &mut impl IGraphHost, reset: bool) -> i32 {
        if self.state_block != 0 {
            host.d3d_delete_state_block(self.state_block);
        }
        host.vb_free_all_vram();
        host.ib_free_all_vram();
        if (self.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 {
            host.release_all_managed_textures();
        }
        if reset {
            let hr = host.d3d_reset(&self.d3d_present_params);
            if hr < 0 {
                Self::log_dx_error(host, hr, 1644);
                return I3DERR_GENERIC;
            }
            if (self.hardware_caps & HWCAPS_HWTL) != 0 && !self.global_compl_vb.allocated {
                let vb_desc = VbAllocDesc {
                    fvf: D3DFVF_LVERTEX,
                    usage: D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY,
                    stride: LVERTEX_STRIDE,
                    count: IGRAPH_VB_SIZE,
                    vertex_format: VF_LVERTEX,
                    system_mem: false,
                };
                if let Some(vb) = host.vb_alloc(&vb_desc) {
                    self.global_compl_vb = vb;
                } else {
                    host.dbg_printf("Error creating Global Vertex Buffer !");
                }
                if let Some(ib) = host.ib_alloc(D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, IGRAPH_IB_SIZE)
                {
                    self.global_compl_ib = ib;
                } else {
                    host.dbg_printf("Error creating Global Index Buffer !");
                }
            }
            if self.d3d_device_created {
                for (i, slot) in self.i3d_render_state.iter_mut().enumerate() {
                    let value = *slot;
                    *slot = -1;
                    host.i3d_set_render_state(i as u32, value);
                }
            }
        }

        let vs_usage = if (self.hardware_caps & HWCAPS_HWTL) != 0 {
            0
        } else {
            D3DUSAGE_SOFTWAREPROCESSING
        };
        let decl = [D3DVSD_STREAM_0, D3DVSD_REG_POS_FLOAT3, D3DVSD_END];
        match host.d3d_create_vertex_shader(&decl, D3DUSAGE_SOFTWAREPROCESSING) {
            Ok(h) => self.vertex_vs = h,
            Err(hr) => {
                Self::log_dx_error(host, hr, 1688);
                return I3DERR_GENERIC;
            }
        }
        let ldecl = [
            D3DVSD_STREAM_0,
            D3DVSD_REG_POS_FLOAT3,
            D3DVSD_REG_DIFFUSE_D3DCOLOR,
            D3DVSD_REG_TEXCOORD0_FLOAT2,
            D3DVSD_END,
        ];
        match host.d3d_create_vertex_shader(&ldecl, vs_usage) {
            Ok(h) => self.lvertex_vs = h,
            Err(hr) => {
                Self::log_dx_error(host, hr, 1697);
                return I3DERR_GENERIC;
            }
        }
        let l2decl = [
            D3DVSD_STREAM_0,
            D3DVSD_REG_POS_FLOAT3,
            D3DVSD_REG_DIFFUSE_D3DCOLOR,
            D3DVSD_REG_TEXCOORD0_FLOAT2,
            D3DVSD_REG_TEXCOORD1_FLOAT2,
            D3DVSD_END,
        ];
        match host.d3d_create_vertex_shader(&l2decl, vs_usage) {
            Ok(h) => self.lvertex2_vs = h,
            Err(hr) => {
                Self::log_dx_error(host, hr, 1707);
                return I3DERR_GENERIC;
            }
        }

        host.d3d_begin_state_block();
        host.d3d_set_render_state(D3DRS_TEXTUREFACTOR, 0xff00_ffff);
        host.d3d_set_render_state(D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
        host.d3d_set_render_state(D3DRS_FOGENABLE, 0);
        host.d3d_set_render_state(D3DRS_FOGEND, 300.0_f32.to_bits());
        host.d3d_set_render_state(D3DRS_FOGSTART, 0.0_f32.to_bits());
        host.d3d_set_render_state(D3DRS_FOGCOLOR, 0xffff_ffff);
        let fog_mode_state = if (self.hardware_caps & HWCAPS_TABLEFOG) != 0 {
            D3DRS_FOGTABLEMODE
        } else {
            D3DRS_FOGVERTEXMODE
        };
        host.d3d_set_render_state(fog_mode_state, D3DFOG_LINEAR);
        host.d3d_set_render_state(D3DRS_CLIPPING, 1);
        host.d3d_set_render_state(D3DRS_CULLMODE, D3DCULL_CCW);
        host.d3d_set_render_state(D3DRS_ALPHABLENDENABLE, 0);
        host.d3d_set_render_state(D3DRS_ALPHATESTENABLE, 0);
        host.d3d_set_render_state(D3DRS_ALPHAFUNC, D3DCMP_GREATEREQUAL);
        host.d3d_set_render_state(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
        host.d3d_set_render_state(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
        host.d3d_set_texture_stage_state(0, D3DTSS_TEXCOORDINDEX, 0);
        host.d3d_set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        host.d3d_set_texture_stage_state(0, D3DTSS_COLORARG2, D3DTA_DIFFUSE);
        host.d3d_set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
        host.d3d_set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
        host.d3d_set_texture_stage_state(0, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
        host.d3d_set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
        host.d3d_set_texture_stage_state(1, D3DTSS_TEXCOORDINDEX, 1);
        host.d3d_set_texture_stage_state(1, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        host.d3d_set_texture_stage_state(1, D3DTSS_COLORARG2, D3DTA_CURRENT);
        host.d3d_set_texture_stage_state(1, D3DTSS_COLOROP, D3DTOP_DISABLE);
        host.d3d_set_texture_stage_state(1, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
        host.d3d_set_texture_stage_state(1, D3DTSS_ALPHAARG2, D3DTA_CURRENT);
        host.d3d_set_texture_stage_state(1, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
        host.d3d_set_render_state(D3DRS_ZBIAS, 0);
        host.d3d_set_render_state(D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
        host.d3d_set_texture_stage_state(0, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP);
        host.d3d_set_texture_stage_state(0, D3DTSS_ADDRESSV, D3DTADDRESS_WRAP);
        host.d3d_set_texture_stage_state(1, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP);
        host.d3d_set_texture_stage_state(1, D3DTSS_ADDRESSV, D3DTADDRESS_WRAP);
        host.d3d_set_render_state(D3DRS_LIGHTING, 0);
        host.d3d_set_render_state(D3DRS_NORMALIZENORMALS, 0);
        host.d3d_set_render_state(D3DRS_SPECULARENABLE, 0);
        host.d3d_set_render_state(D3DRS_COLORVERTEX, 1);
        host.d3d_set_render_state(D3DRS_SHADEMODE, D3DSHADE_GOURAUD);
        host.d3d_set_render_state(D3DRS_STENCILENABLE, 0);
        host.d3d_set_vertex_shader(self.lvertex_vs);
        self.state_block = host.d3d_end_state_block();
        self.scene_begun = false;
        I3D_OK
    }

    // ========================================================================
    // Entry 0: IGraph::CreateITexture(name, alpha_name, flags, texture)
    // VA 0x1006c2c0 | RVA 0x6c2c0 | ls3df/IGraph/IGraph.cpp:604
    // ========================================================================

    /// Looks up a cached texture or allocates and loads a new `ITexture` from map paths.
    /// Returns `(LS3D_RESULT, Option<texture_uid>)`.
    pub fn create_itexture_from_name(
        &mut self,
        host: &mut impl IGraphHost,
        name: Option<&str>,
        alpha_name: Option<&str>,
        mut flags: u32,
    ) -> (i32, Option<u16>) {
        if alpha_name.filter(|a| !a.is_empty()).is_some() {
            flags |= ITC_USE_ALPHA;
        }
        if (flags & (ITC_UNCACHED | ITC_FROM_MEMORY)) == 0 {
            let Some(name_str) = name else {
                return (I3DERR_INVALIDPARAMS, None);
            };
            if name_str.is_empty() {
                return (I3DERR_INVALIDPARAMS, None);
            }
            for tex in self.cached_textures.iter_mut().rev() {
                let alpha_match = (flags & ITC_USE_ALPHA) == 0
                    || matches!(alpha_name, Some(a) if tex.alpha_name.eq_ignore_ascii_case(a));
                if tex.create_flags == flags
                    && tex.name.eq_ignore_ascii_case(name_str)
                    && alpha_match
                {
                    tex.ref_count += 1;
                    return (I3D_OK, Some(tex.uid));
                }
            }
        }

        if !host.alloc_texture_object() {
            return (I3DERR_OUTOFMEM, None);
        }
        self.texture_uid = self.texture_uid.wrapping_add(1);
        let uid = self.texture_uid;
        if self.texture_uid >= TEXTURE_UID_WRAP {
            self.texture_uid = 0;
        }

        let mut full_name = String::new();
        if let Some(n) = name.filter(|_| (flags & ITC_FROM_MEMORY) == 0) {
            full_name = self.search_full_name_in_list(host, n);
            if full_name.is_empty() {
                full_name = format!("Maps\\{}", n);
            }
        }

        let mut full_alpha_name = String::new();
        if let Some(a) = alpha_name.filter(|a| !a.is_empty()) {
            full_alpha_name = self.search_full_name_in_list(host, a);
            if full_alpha_name.is_empty() {
                full_alpha_name = format!("Maps\\{}", a);
            }
        }

        let alpha_arg = if (flags & ITC_USE_ALPHA) != 0 && !full_alpha_name.is_empty() {
            Some(full_alpha_name.as_str())
        } else {
            None
        };
        let fname_arg = if (flags & ITC_FROM_MEMORY) == 0 {
            full_name.as_str()
        } else {
            name.unwrap_or("")
        };

        let result = host.texture_create(uid, fname_arg, alpha_arg, flags);
        if result < 0 {
            host.texture_release(uid);
            return (result, None);
        }

        let record = TextureRecord {
            uid,
            file_name: fname_arg.to_string(),
            name: strip_directory_prefix(fname_arg),
            alpha_file_name: alpha_arg.unwrap_or("").to_string(),
            alpha_name: alpha_arg.map(strip_directory_prefix).unwrap_or_default(),
            create_flags: flags,
            ref_count: 1,
        };
        if (flags & (ITC_UNCACHED | ITC_FROM_MEMORY)) != 0 {
            self.uncached_textures.push(record);
        } else {
            self.cached_textures.push(record);
        }
        (I3D_OK, Some(uid))
    }

    // ========================================================================
    // Entry 1: IGraph::SetAppNameDebug(const char *format, ...)
    // VA 0x1006c8b0 | RVA 0x6c8b0 | ls3df/IGraph/IGraph.cpp:697
    // ========================================================================

    /// Formats debug window title into a 252-byte stack buffer (251 chars + NUL) and
    /// forwards to `SetAppName` (which only calls `SetWindowTextA` on change).
    pub fn set_app_name_debug(&mut self, host: &mut impl IGraphHost, args: fmt::Arguments<'_>) {
        let formatted = fmt::format(args);
        let bounded = truncate_utf8_bytes(&formatted, APP_NAME_DEBUG_BUF_LEN - 1);
        self.set_app_name_internal(host, bounded);
    }

    // ========================================================================
    // Entry 2: IGraph::ProcessWinMessages()
    // VA 0x1006ca40 | RVA 0x6ca40 | ls3df/IGraph/IGraph.cpp:732
    // ========================================================================

    /// Pumps Win32 messages, routes dialog messages, queues `WM_CHAR` into `m_KeyBuffer[1..32]`,
    /// translates `KBINIT_WINMESSAGES` keys, and sleeps while `m_Sleeping && !m_DisableSleeping`.
    pub fn process_win_messages(&mut self, host: &mut impl IGraphHost) {
        loop {
            let Some(msg) = host.peek_message() else {
                if !self.sleeping || self.disable_sleeping {
                    return;
                }
                if !host.sleep(1) {
                    return;
                }
                continue;
            };

            let mut handled_by_dialog = false;
            for &dlg_hwnd in &self.dlg_hwnd_list {
                if host.is_dialog_message(dlg_hwnd, &msg) {
                    handled_by_dialog = true;
                    break;
                }
            }

            // Transition bit 31 is 0 on key press, 1 on key release.
            if msg.message == WM_CHAR && (msg.lparam & 0x8000_0000) == 0 {
                for slot in self.key_buffer.iter_mut().skip(1) {
                    if *slot == 0 {
                        *slot = msg.wparam;
                        break;
                    }
                }
            }

            if (self.kb_init_flags & KBINIT_WINMESSAGES) != 0 {
                if msg.message == WM_KEYDOWN {
                    match msg.wparam {
                        VK_LEFT => {
                            self.kb_last_key = DIK_LEFT;
                            self.kb_last_char1 = 0;
                        }
                        VK_RIGHT => {
                            self.kb_last_key = DIK_RIGHT;
                            self.kb_last_char1 = 0;
                        }
                        VK_UP => {
                            self.kb_last_key = DIK_UP;
                            self.kb_last_char1 = 0;
                        }
                        VK_DOWN => {
                            self.kb_last_key = DIK_DOWN;
                            self.kb_last_char1 = 0;
                        }
                        _ => {}
                    }
                } else if msg.message == WM_CHAR && (msg.lparam & 0x8000_0000) == 0 {
                    match msg.wparam {
                        0x08 => {
                            self.kb_last_key = DIK_BACK;
                            self.kb_last_char1 = 0x08;
                        }
                        0x09 => {
                            self.kb_last_key = DIK_TAB;
                            self.kb_last_char1 = 0x09;
                        }
                        0x1B => {
                            self.kb_last_key = DIK_ESCAPE;
                            self.kb_last_char1 = 0x1B;
                        }
                        _ => {
                            let vk = host.vk_key_scan((msg.wparam & 0xff) as u8);
                            if (vk as u16) == 0xffff {
                                self.kb_last_key = 0;
                                self.kb_last_char1 = 0;
                            } else {
                                self.kb_last_key = host.map_virtual_key((vk as u32) & 0xff, 0);
                                self.kb_last_char1 = msg.wparam;
                            }
                        }
                    }
                }
            }

            if !handled_by_dialog {
                host.translate_message(&msg);
                host.dispatch_message(&msg);
            }
        }
    }

    // ========================================================================
    // Entry 3: IGraph::Clear(uint color, float z, uint flags)
    // VA 0x1006cc50 | RVA 0x6cc50 | ls3df/IGraph/IGraph.cpp:813
    // ========================================================================

    /// Clears target / Z-buffer, automatically adding `D3DCLEAR_STENCIL` whenever `HWCAPS_STENCIL` is set.
    pub fn clear(&self, host: &mut impl IGraphHost, color: u32, z: f32, flags: u32) {
        let mut d3d_flags = 0;
        if (flags & D3DCLEAR_TARGET) != 0 {
            d3d_flags = D3DCLEAR_TARGET;
        }
        if (flags & D3DCLEAR_ZBUFFER) != 0 {
            d3d_flags |= D3DCLEAR_ZBUFFER;
        }
        if (self.hardware_caps & HWCAPS_STENCIL) != 0 {
            d3d_flags |= D3DCLEAR_STENCIL;
        }
        host.d3d_clear(d3d_flags, color, z, 0);
    }

    // ========================================================================
    // Entry 4: IGraph::ResetRenderProps()
    // VA 0x1006cca0 | RVA 0x6cca0 | ls3df/IGraph/IGraph.cpp:827
    // ========================================================================

    /// Applies the recorded D3D8 state block and resets all cached render state mirrors.
    pub fn reset_render_props(&mut self, host: &mut impl IGraphHost) {
        host.d3d_apply_state_block(self.state_block);
        self.curr_cull_state = D3DCULL_CCW;
        self.cull_mode = D3DCULL_CCW;
        self.curr_fog_state = 0;
        self.curr_fog_type = 0;
        self.curr_fog_end = 300.0;
        self.curr_fog_start = 0.0;
        self.curr_fog_color = 0xffff_ffff;
        self.curr_clip_state = 1;
        self.curr_alpha_state = ALPHASTATE_NONE;
        self.curr_blend_state = BLENDSTATE_ALPHA;
        self.curr_color_op = D3DTOP_MODULATE;
        self.curr_alpha_op = D3DTOP_MODULATE;
        self.curr_color_op1 = D3DTOP_DISABLE;
        self.curr_color_op2 = D3DTOP_DISABLE;
        self.curr_z_bias = 0;
        self.curr_z_compare = ZFUNC_LESSEQUAL;
        self.curr_address_u = D3DTADDRESS_WRAP;
        self.curr_address_v = D3DTADDRESS_WRAP;
        self.curr_vertex_format = VF_LVERTEX;
    }

    // ========================================================================
    // Entry 5: IGraph::SetState(DX_STATE state, uint value)
    // VA 0x1006cd40 | RVA 0x6cd40 | ls3df/IGraph/IGraph.cpp:853
    // ========================================================================

    /// Updates a D3D8 render / texture stage state with VC6-exact caching and quirks
    /// (including `DXS_ADDRESSV` writing `D3DTSS_ADDRESSU` as in retail `LS3DF.dll`).
    pub fn set_state(&mut self, host: &mut impl IGraphHost, state: DxState, value: u32) {
        match state {
            DxState::Alpha => {
                if self.curr_alpha_state == value {
                    return;
                }
                self.curr_alpha_state = value;
                match value {
                    ALPHASTATE_NONE => {
                        host.d3d_set_render_state(D3DRS_ALPHABLENDENABLE, 0);
                        host.d3d_set_render_state(D3DRS_ALPHATESTENABLE, 0);
                    }
                    ALPHASTATE_BLEND => {
                        host.d3d_set_render_state(D3DRS_ALPHABLENDENABLE, 1);
                        host.d3d_set_render_state(D3DRS_ALPHATESTENABLE, 1);
                        host.d3d_set_render_state(D3DRS_ALPHAREF, 1);
                    }
                    ALPHASTATE_TEST => {
                        host.d3d_set_render_state(D3DRS_ALPHABLENDENABLE, 0);
                        host.d3d_set_render_state(D3DRS_ALPHATESTENABLE, 1);
                        host.d3d_set_render_state(D3DRS_ALPHAREF, self.alpha_ref_value);
                    }
                    ALPHASTATE_BLEND_ALL => {
                        host.d3d_set_render_state(D3DRS_ALPHABLENDENABLE, 1);
                        host.d3d_set_render_state(D3DRS_ALPHATESTENABLE, 1);
                        host.d3d_set_render_state(D3DRS_ALPHAREF, 0);
                    }
                    _ => {}
                }
            }
            DxState::Blend => {
                if self.curr_blend_state == value {
                    return;
                }
                self.curr_blend_state = value;
                match value {
                    BLENDSTATE_ALPHA => {
                        host.d3d_set_render_state(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
                        host.d3d_set_render_state(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
                    }
                    BLENDSTATE_ADD_ALPHA => {
                        host.d3d_set_render_state(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
                        host.d3d_set_render_state(D3DRS_DESTBLEND, D3DBLEND_ONE);
                    }
                    BLENDSTATE_ADD => {
                        host.d3d_set_render_state(D3DRS_SRCBLEND, D3DBLEND_ONE);
                        host.d3d_set_render_state(D3DRS_DESTBLEND, D3DBLEND_ONE);
                    }
                    BLENDSTATE_MODULATE => {
                        host.d3d_set_render_state(D3DRS_SRCBLEND, D3DBLEND_DESTCOLOR);
                        host.d3d_set_render_state(D3DRS_DESTBLEND, D3DBLEND_ZERO);
                    }
                    BLENDSTATE_MODULATE2X => {
                        host.d3d_set_render_state(D3DRS_SRCBLEND, D3DBLEND_DESTCOLOR);
                        host.d3d_set_render_state(D3DRS_DESTBLEND, D3DBLEND_SRCCOLOR);
                    }
                    _ => {}
                }
            }
            DxState::Clipping => {
                if self.curr_clip_state == value {
                    return;
                }
                self.curr_clip_state = value;
                host.d3d_set_render_state(D3DRS_CLIPPING, u32::from(value == 1));
            }
            DxState::Cull => {
                if self.curr_cull_state == value {
                    return;
                }
                self.curr_cull_state = value;
                let effective = if value == D3DCULL_CCW {
                    self.cull_mode
                } else {
                    value
                };
                host.d3d_set_render_state(D3DRS_CULLMODE, effective);
            }
            DxState::ColorOp => {
                if self.curr_color_op == value {
                    return;
                }
                self.curr_color_op = value;
                host.d3d_set_texture_stage_state(0, D3DTSS_COLOROP, value);
            }
            DxState::ColorOp1 => {
                if self.curr_color_op1 == value {
                    return;
                }
                self.curr_color_op1 = value;
                host.d3d_set_texture_stage_state(1, D3DTSS_COLOROP, value);
            }
            DxState::ColorOp2 => {
                if self.curr_color_op2 == value {
                    return;
                }
                self.curr_color_op2 = value;
                host.d3d_set_texture_stage_state(2, D3DTSS_COLOROP, value);
            }
            DxState::AlphaOp => {
                if self.curr_alpha_op == value {
                    return;
                }
                self.curr_alpha_op = value;
                host.d3d_set_texture_stage_state(0, D3DTSS_ALPHAOP, value);
            }
            DxState::ZBias => {
                if self.curr_z_bias == value {
                    return;
                }
                self.curr_z_bias = value;
                host.d3d_set_render_state(D3DRS_ZBIAS, value);
            }
            DxState::AddressU => {
                if self.curr_address_u == value {
                    return;
                }
                self.curr_address_u = value;
                host.d3d_set_texture_stage_state(0, D3DTSS_ADDRESSU, value);
            }
            // Original VC6 parity quirk: DXS_ADDRESSV sets D3DTSS_ADDRESSU on stage 0.
            DxState::AddressV => {
                if self.curr_address_v == value {
                    return;
                }
                self.curr_address_v = value;
                host.d3d_set_texture_stage_state(0, D3DTSS_ADDRESSU, value);
            }
            DxState::AlphaRef => {
                self.alpha_ref_value = value;
                host.d3d_set_render_state(D3DRS_ALPHAREF, value);
            }
            DxState::ZFunc => {
                if self.curr_z_compare == value {
                    return;
                }
                self.curr_z_compare = value;
                let cmp = if value != 0 {
                    D3DCMP_LESSEQUAL
                } else {
                    D3DCMP_ALWAYS
                };
                host.d3d_set_render_state(D3DRS_ZFUNC, cmp);
            }
            DxState::ZWrite => {
                host.d3d_set_render_state(D3DRS_ZWRITEENABLE, u32::from(value != 0));
            }
            DxState::ZEnable => {
                let z = if value != 0 {
                    self.z_buffer_enable
                } else {
                    D3DZB_FALSE
                };
                host.d3d_set_render_state(D3DRS_ZENABLE, z);
            }
            DxState::Clamp => {
                let addr = if value == 0 {
                    D3DTADDRESS_WRAP
                } else {
                    D3DTADDRESS_CLAMP
                };
                host.d3d_set_texture_stage_state(0, D3DTSS_ADDRESSU, addr);
                host.d3d_set_texture_stage_state(0, D3DTSS_ADDRESSV, addr);
            }
            DxState::Fog => {
                let enable = u32::from(value != 0);
                host.d3d_set_render_state(D3DRS_FOGENABLE, enable);
                self.curr_fog_state = enable;
            }
        }
    }

    // ========================================================================
    // Entry 6: IGraph::GetState(DX_STATE state)
    // VA 0x1006d350 | RVA 0x6d350 | ls3df/IGraph/IGraph.cpp:1009
    // ========================================================================

    /// Queries a cached or live render state (preserving the original `DXS_ADDRESSV` -> `m_CurrAddressU`
    /// quirk and returning `u32::MAX` for `DXS_CLAMP`).
    pub fn get_state(&self, host: &impl IGraphHost, state: DxState) -> u32 {
        match state {
            DxState::Alpha => self.curr_alpha_state,
            DxState::Blend => self.curr_blend_state,
            DxState::Clipping => self.curr_clip_state,
            DxState::Cull => self.curr_cull_state,
            DxState::ColorOp => self.curr_color_op,
            DxState::ColorOp1 => self.curr_color_op1,
            DxState::ColorOp2 => self.curr_color_op2,
            DxState::AlphaOp => self.curr_alpha_op,
            DxState::ZBias => self.curr_z_bias,
            DxState::AddressU => self.curr_address_u,
            // Original VC6 parity quirk: returns m_CurrAddressU instead of m_CurrAddressV.
            DxState::AddressV => self.curr_address_u,
            DxState::AlphaRef => self.alpha_ref_value,
            DxState::Fog => self.curr_fog_state,
            DxState::ZFunc => self.curr_z_compare,
            DxState::ZWrite => host.d3d_get_render_state(D3DRS_ZWRITEENABLE),
            DxState::ZEnable => host.d3d_get_render_state(D3DRS_ZENABLE),
            DxState::Clamp => u32::MAX,
        }
    }

    // ========================================================================
    // Entry 7: IGraph::SetWorldMatrix(const S_matrix &m)
    // VA 0x1006d450 | RVA 0x6d450 | ls3df/IGraph/IGraph.cpp:1053
    // ========================================================================

    /// Sets the `D3DTS_WORLD` transform matrix on the D3D8 device.
    pub fn set_world_matrix(&self, host: &mut impl IGraphHost, matrix: &Matrix4x4) {
        host.d3d_set_transform(D3DTS_WORLD, matrix);
    }

    // ========================================================================
    // Entry 8: IGraph::BeginScene()
    // VA 0x1006d470 | RVA 0x6d470 | ls3df/IGraph/IGraph.cpp:1060
    // ========================================================================

    /// Begins a D3D8 scene if not already begun (`m_SceneBegun` guard).
    pub fn begin_scene(&mut self, host: &mut impl IGraphHost) {
        if self.scene_begun {
            return;
        }
        self.scene_begun = true;
        host.d3d_begin_scene();
    }

    // ========================================================================
    // Entry 9: IGraph::EndScene()
    // VA 0x1006d4a0 | RVA 0x6d4a0 | ls3df/IGraph/IGraph.cpp:1070
    // ========================================================================

    /// Ends the D3D8 scene unconditionally and clears `m_SceneBegun`.
    pub fn end_scene(&mut self, host: &mut impl IGraphHost) {
        self.scene_begun = false;
        host.d3d_end_scene();
    }

    // ========================================================================
    // Entry 10: IGraph::Present()
    // VA 0x1006d4c0 | RVA 0x6d4c0 | ls3df/IGraph/IGraph.cpp:1079
    // ========================================================================

    /// Updates terminated sound buffers, draws optional FPS overlay, advances the render-thread
    /// frame counter, presents the frame, and handles `D3DERR_DEVICELOST` recovery.
    pub fn present(&mut self, host: &mut impl IGraphHost) {
        host.update_all_terminated_buffs();
        if self.show_fps {
            self.fps_counter += 1;
            let now = host.time_get_time();
            if (now.wrapping_sub(self.fps_timer) as i32) >= 1000 {
                self.fps_timer = host.time_get_time();
                self.fps_result = self.fps_counter;
                self.fps_counter = 0;
            }
            host.d3d_begin_scene();
            let text = self.fps_result.to_string();
            host.i3d_draw_text_2d(0, 0, &text, 0, 1.0);
            host.d3d_end_scene();
        }
        if (self.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 {
            host.enter_critical_section();
            self.frame_counter += 1;
            host.leave_critical_section();
        }
        host.sleep(0);
        let mut hr = host.d3d_present();
        while hr == D3DERR_DEVICELOST {
            host.dbg_printf("DEVICE LOST - 0");
            loop {
                host.sleep(250);
                self.process_win_messages(host);
                hr = host.d3d_test_cooperative_level();
                if hr == D3DERR_DEVICENOTRESET {
                    break;
                }
            }
            host.dbg_printf("DEVICE LOST - 1");
            if self.reset_device(host, true) < 0 {
                hr = D3DERR_DEVICELOST;
            } else if (self.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 {
                host.restore_managed_textures(self.init_desc.flags);
            }
            host.dbg_printf("DEVICE LOST - 2");
        }
    }

    // ========================================================================
    // Entry 11: IGraph::DrawPrimitiveList(type, num_prims, verts, stream)
    // VA 0x1006d640 | RVA 0x6d640 | ls3df/IGraph/IGraph.cpp:1120
    // ========================================================================

    /// Draws unindexed primitives from user memory via `DrawPrimitiveUP` after binding the
    /// appropriate vertex shader/FVF and stride.
    pub fn draw_primitive_list(
        &mut self,
        host: &mut impl IGraphHost,
        prim_type: u32,
        num_prims: u32,
        verts: &[u8],
        stream: u32,
    ) -> i32 {
        if num_prims == 0 {
            return I3D_OK;
        }
        let d3d_type = match prim_type {
            x if x == PrimitiveType::PointList as u32 || x == PrimitiveType::PointSprite as u32 => {
                D3DPT_POINTLIST
            }
            x if x == PrimitiveType::LineList as u32 => D3DPT_LINELIST,
            x if x == PrimitiveType::LineStrip as u32 => D3DPT_LINESTRIP,
            x if x == PrimitiveType::TriangleList as u32 => D3DPT_TRIANGLELIST,
            x if x == PrimitiveType::TriangleStrip as u32 => D3DPT_TRIANGLESTRIP,
            x if x == PrimitiveType::TriangleFan as u32 => D3DPT_TRIANGLEFAN,
            _ => return I3DERR_INVALIDPARAMS,
        };
        let stride = match stream {
            x if x == Ls3dStreamType::LVertex as u32 => {
                if self.curr_vertex_format != VF_LVERTEX {
                    self.curr_vertex_format = VF_LVERTEX;
                    host.d3d_set_vertex_shader(self.lvertex_vs);
                }
                LVERTEX_STRIDE
            }
            x if x == Ls3dStreamType::TlVertex as u32 => {
                if self.curr_vertex_format != VF_TLVERTEX {
                    self.curr_vertex_format = VF_TLVERTEX;
                    host.d3d_set_vertex_shader(D3DFVF_TLVERTEX);
                }
                TLVERTEX_STRIDE
            }
            _ => return I3DERR_INVALIDPARAMS,
        };
        if host.d3d_draw_primitive_up(d3d_type, num_prims, verts, stride) >= 0 {
            I3D_OK
        } else {
            I3DERR_GENERIC
        }
    }

    // ========================================================================
    // Entry 12: IGraph::SetViewPort(LS3D_VIEWPORT *viewport)
    // VA 0x1006e740 | RVA 0x6e740 | ls3df/IGraph/IGraph.cpp:1612
    // ========================================================================

    /// Stores and applies the Direct3D8 viewport.
    pub fn set_view_port(&mut self, host: &mut impl IGraphHost, viewport: &Ls3dViewport) -> i32 {
        self.d3d_viewport8 = *viewport;
        if host.d3d_set_viewport(&self.d3d_viewport8) >= 0 {
            I3D_OK
        } else {
            I3DERR_GENERIC
        }
    }

    // ========================================================================
    // Entry 13: IGraph::GetViewPort()
    // VA 0x1006e780 | RVA 0x6e780 | ls3df/IGraph/IGraph.cpp:1620
    // ========================================================================

    /// Returns the currently stored viewport (`&m_D3DViewPort8`).
    pub fn get_view_port(&self) -> &Ls3dViewport {
        &self.d3d_viewport8
    }

    // ========================================================================
    // Entry 14: IGraph::Init(IGRAPH_INIT_DESC *desc)
    // VA 0x1006e790 | RVA 0x6e790 | ls3df/IGraph/IGraph.cpp:1634
    // ========================================================================

    fn init_create_windows(&mut self, host: &mut impl IGraphHost) -> Result<(), i32> {
        if (self.init_desc.flags & IGRAPH_FULLSCREEN) != 0 {
            self.init_desc.flags &= !IGRAPH_CHILD_WINDOW;
            self.init_desc.child_rect = WinRect::default();
            self.init_desc.x = 0;
            self.init_desc.y = 0;
            self.init_desc.flags &= !IGRAPH_MENU;
            self.init_desc.menu = 0;
            let win = WindowCreateDesc {
                ex_style: WS_EX_TOPMOST,
                class_name: "LS3D".to_string(),
                window_name: "LS3D engine".to_string(),
                style: WS_VISIBLE,
                x: self.init_desc.x,
                y: self.init_desc.y,
                width: self.init_desc.width,
                height: self.init_desc.height,
                parent_hwnd: 0,
                menu: 0,
                hinstance: self.init_desc.hinstance,
            };
            self.main_hwnd = host.create_window_ex(&win);
            if self.main_hwnd == 0 {
                return Err(I3DERR_GENERIC);
            }
            host.update_window(self.main_hwnd);
        } else {
            let frame_x = host.get_system_metrics(SM_CXFIXEDFRAME);
            let frame_y = host.get_system_metrics(SM_CYFIXEDFRAME);
            let caption = host.get_system_metrics(SM_CYCAPTION);
            let mut menu_h = 0;
            if (self.init_desc.flags & IGRAPH_MENU) != 0 {
                if self.init_desc.menu == 0 {
                    let module = host.get_module_handle("LS3D.DLL");
                    self.init_desc.menu = host.load_menu(module, IDR_MENU);
                }
                menu_h = host.get_system_metrics(SM_CYMENU);
            }
            let win = WindowCreateDesc {
                ex_style: 0,
                class_name: "LS3D".to_string(),
                window_name: "LS3D engine".to_string(),
                style: WS_WINDOWED_STYLE,
                x: self.init_desc.x - frame_x,
                y: self.init_desc.y - menu_h - caption - frame_y,
                width: self.init_desc.width + frame_x * 2,
                height: self.init_desc.height + frame_y * 2 + menu_h + caption,
                parent_hwnd: 0,
                menu: self.init_desc.menu,
                hinstance: self.init_desc.hinstance,
            };
            self.main_hwnd = host.create_window_ex(&win);
            if self.main_hwnd == 0 {
                host.dbg_printf("IGraph::Init() - Error create m_MainHWnd !!");
                return Err(I3DERR_GENERIC);
            }
            host.update_window(self.main_hwnd);
            if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
                let child = WindowCreateDesc {
                    ex_style: 0,
                    class_name: "LS3D".to_string(),
                    window_name: "LS3D engine".to_string(),
                    style: WS_CHILD | WS_VISIBLE,
                    x: self.init_desc.child_rect.left,
                    y: self.init_desc.child_rect.top,
                    width: self.init_desc.child_rect.right,
                    height: self.init_desc.child_rect.bottom,
                    parent_hwnd: self.main_hwnd,
                    menu: 0,
                    hinstance: self.init_desc.hinstance,
                };
                self.child_hwnd = host.create_window_ex(&child);
                if self.child_hwnd == 0 {
                    host.dbg_printf("IGraph::Init() - Error create m_ChildHWnd !!");
                    return Err(I3DERR_GENERIC);
                }
                host.update_window(self.child_hwnd);
            }
        }
        host.set_focus(self.main_hwnd);
        Ok(())
    }

    fn init_enumerate_modes_and_log_system(&mut self, host: &mut impl IGraphHost) {
        let mut num_modes = host.d3d_get_adapter_mode_count(self.init_desc.adapter);
        while num_modes > 0 {
            num_modes -= 1;
            if let Some(mut mode) = host.d3d_enum_adapter_modes(self.init_desc.adapter, num_modes)
            {
                let mode_exists = self.adapter_mode_list.iter().rev().any(|m| {
                    m.width == mode.width && m.height == mode.height && m.format == mode.format
                });
                if !mode_exists {
                    mode.refresh_rate = 0;
                    self.adapter_mode_list.push(mode);
                }
                if !self
                    .adapter_format_list
                    .iter()
                    .rev()
                    .any(|&f| f == mode.format)
                {
                    self.adapter_format_list.push(mode.format);
                }
            }
        }
        self.adapter_mode_list.sort_by(compare_display_modes);

        let cpu = host.cpuid();
        let os = host.get_version_ex();
        let os_name = match os.major_version {
            5 => match os.minor_version {
                0 => "Windows 2000",
                1 => "Windows XP",
                _ => "Windows ??",
            },
            4 => {
                if os.minor_version != 0 {
                    "Windows 9x/ME"
                } else {
                    "Windows NT 4.0"
                }
            }
            3 => match os.minor_version {
                0 => "Windows NT 3.0",
                1 => "Windows 3.1",
                _ => "Windows ??",
            },
            _ => "Windows ??",
        };
        host.dbg_printf(&format!(
            "\nDetected OS: {} ver. {}.{}.{} {}",
            os_name,
            os.major_version,
            os.minor_version,
            os.build_number & 0xffff,
            os.csd_version
        ));
        host.dbg_printf(&format!(
            "Detected CPU: {}, {} {}MHz, family:{}, model:{}, stepping:{}",
            cpu.v_name,
            cpu.model_name,
            host.get_cpu_speed(),
            cpu.family,
            cpu.model,
            cpu.stepping
        ));
        host.dbg_printf("This DLL uses standard x87 math");
        if (self.init_desc.flags & IGRAPH_LOG) != 0 {
            host.dbg_printf("All usable display modes:");
            for m in self.adapter_mode_list.iter().rev() {
                host.dbg_printf(&format!(
                    "   Width: {:4}, Height: {:4}, Format: {}",
                    m.width,
                    m.height,
                    format_name(m.format)
                ));
            }
            host.dbg_printf("");
        }
    }

    fn init_query_adapter_and_apply_caps(
        &mut self,
        host: &mut impl IGraphHost,
    ) -> Result<(D3dDisplayMode, D3dCaps8), i32> {
        let mode = match host.d3d_get_adapter_display_mode(self.init_desc.adapter) {
            Ok(m) => m,
            Err(hr) => {
                Self::log_dx_error(host, hr, 2137);
                return Err(I3DERR_GENERIC);
            }
        };
        let id = match host.d3d_get_adapter_identifier(self.init_desc.adapter, D3DENUM_NO_WHQL_LEVEL)
        {
            Ok(ident) => ident,
            Err(hr) => {
                Self::log_dx_error(host, hr, 2141);
                return Err(I3DERR_GENERIC);
            }
        };
        host.dbg_printf(&format!(
            "Current display mode: {}x{}, {}Hz, format: {} \n",
            mode.width,
            mode.height,
            mode.refresh_rate,
            format_name(mode.format)
        ));
        host.dbg_printf(&format!("Using adapter number: {}", self.init_desc.adapter));
        host.dbg_printf(&format!("              Driver: {}", id.driver));
        host.dbg_printf(&format!("         Description: {}", id.description));
        host.dbg_printf(&format!(
            "      Driver version: {}.{:02}.{:02}.{:04}",
            (id.driver_version_high >> 16) & 0xffff,
            id.driver_version_high & 0xffff,
            (id.driver_version_low >> 16) & 0xffff,
            id.driver_version_low & 0xffff
        ));
        host.dbg_printf(&format!("           Vendor ID: {:X}", id.vendor_id));
        host.dbg_printf(&format!("           Device ID: {:X}", id.device_id));
        host.dbg_printf(&format!("           SubSys ID: {:X}", id.sub_sys_id));
        host.dbg_printf(&format!("            Revision: {:X}", id.revision));
        host.dbg_print_guid(&id.device_identifier);
        host.dbg_printf("");

        let caps = match host.d3d_get_device_caps(self.init_desc.adapter, self.d3d_dev_type) {
            Ok(c) => c,
            Err(hr) => {
                Self::log_dx_error(host, hr, 2167);
                return Err(I3DERR_GENERIC);
            }
        };

        if (self.init_desc.flags & IGRAPH_CLIP_ALWAYS) != 0 {
            self.problem_flags |= PROBLEM_CLIP_ALWAYS;
        }
        if caps.max_simultaneous_textures < 2 {
            self.problem_flags |= PROBLEM_CLIP_ALWAYS | PROBLEM_NO_MODULATE2X | PROBLEM_NO_DXT;
            self.init_desc.flags |= IGRAPH_MULTIPASS;
        }
        if caps.max_texture_width == 256 {
            self.problem_flags |= PROBLEM_NO_MODULATE2X | PROBLEM_NO_DXT;
            self.init_desc.flags |= IGRAPH_MULTIPASS;
        }
        match id.vendor_id {
            VENDOR_3DFX => {
                if id.device_id == 9 {
                    self.problem_flags |= PROBLEM_NO_DXT;
                }
            }
            VENDOR_S3 => {
                if id.device_id == 0x8a22 || id.device_id == 0x8c10 {
                    self.problem_flags |= PROBLEM_NO_MODULATE2X
                        | PROBLEM_NO_DXT
                        | PROBLEM_NO_BLENDFACTORALPHA
                        | PROBLEM_NO_BLENDCURRENTALPHA;
                    self.init_desc.flags |= IGRAPH_MULTIPASS;
                }
            }
            VENDOR_MATROX => {
                if matches!(
                    id.device_id,
                    0x521 | 0x520 | 0x1000 | 0x1001 | 0x51f | 0x51b | 0x51a | 0x519
                ) {
                    self.problem_flags |= PROBLEM_CLIP_ALWAYS
                        | PROBLEM_NO_MODULATE2X
                        | PROBLEM_NO_DXT
                        | PROBLEM_NO_FOG;
                    self.init_desc.flags |= IGRAPH_MULTIPASS;
                }
                if id.device_id == 0x2527 {
                    self.problem_flags |= PROBLEM_CLIP_ALWAYS;
                }
            }
            VENDOR_ATI => {
                self.problem_flags |= PROBLEM_CLIP_ALWAYS | PROBLEM_ZBIAS_SCALE;
            }
            _ => {}
        }

        if (self.init_desc.flags & IGRAPH_HWTL) != 0
            && (caps.dev_caps & D3DDEVCAPS_HWTRANSFORMANDLIGHT) != 0
        {
            self.hardware_caps |= HWCAPS_HWTL;
            host.dbg_printf("Using HARDWARE T&L.");
        }
        if (self.init_desc.flags & IGRAPH_MULTIPASS) != 0 {
            host.dbg_printf("Using MULTIPASS rendering.");
        } else {
            self.hardware_caps |= HWCAPS_SINGLEPASS;
            host.dbg_printf("Using SINGLEPASS rendering.");
        }
        if (self.hardware_caps & HWCAPS_SINGLEPASS) == 0 && (self.hardware_caps & HWCAPS_HWTL) != 0
        {
            host.dbg_printf(
                "\nWARNING ! HARDWARE TRANSFORMATIONS and MULTIPASS cannot be set simultaneously !!! Forcing software transformations !\n",
            );
            self.hardware_caps &= !HWCAPS_HWTL;
        }
        if (caps.texture_op_caps & D3DTEXOPCAPS_MODULATE2X) != 0
            && (self.problem_flags & PROBLEM_NO_MODULATE2X) == 0
        {
            self.modulate_2x = D3DTOP_MODULATE2X;
        } else {
            self.modulate_2x = D3DTOP_MODULATE;
            self.float_128 = 255.0;
        }
        if (caps.texture_op_caps & D3DTEXOPCAPS_BLENDCURRENTALPHA) == 0 {
            self.problem_flags |= PROBLEM_NO_BLENDCURRENTALPHA;
        }
        if (caps.texture_op_caps & D3DTEXOPCAPS_BLENDFACTORALPHA) == 0 {
            self.problem_flags |= PROBLEM_NO_BLENDFACTORALPHA;
        }
        if (caps.texture_op_caps & D3DTEXOPCAPS_ADD) == 0 {
            self.problem_flags |= PROBLEM_NO_ADD;
        }
        self.max_texture_width = caps.max_texture_width;
        self.max_texture_height = caps.max_texture_height;
        Ok((mode, caps))
    }

    fn init_configure_present_params(
        &mut self,
        host: &mut impl IGraphHost,
        mode: &D3dDisplayMode,
    ) -> Result<(), i32> {
        self.d3d_present_params = D3dPresentParameters::default();
        if (self.init_desc.flags & IGRAPH_FULLSCREEN) == 0 {
            self.d3d_present_params.windowed = true;
            self.d3d_present_params.back_buffer_format = mode.format;
            if matches!(
                mode.format,
                D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 | D3DFMT_A1R5G5B5
            ) {
                self.init_desc.bpp = 16;
            }
            if matches!(
                mode.format,
                D3DFMT_R8G8B8 | D3DFMT_X8R8G8B8 | D3DFMT_A8R8G8B8
            ) {
                self.init_desc.bpp = 32;
            }
            self.d3d_present_params.h_device_window =
                if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
                    self.child_hwnd
                } else {
                    self.main_hwnd
                };
        } else {
            self.d3d_present_params.fullscreen_refresh_rate_in_hz =
                u32::from(self.init_desc.refresh_rate);
            self.d3d_present_params.fullscreen_presentation_interval =
                if (self.init_desc.flags & IGRAPH_VSYNC) != 0 {
                    D3DPRESENT_INTERVAL_ONE
                } else {
                    D3DPRESENT_INTERVAL_IMMEDIATE
                };
            self.d3d_present_params.back_buffer_width = self.init_desc.width as u32;
            self.d3d_present_params.back_buffer_height = self.init_desc.height as u32;
            self.d3d_present_params.back_buffer_count =
                if (self.init_desc.flags & IGRAPH_TRIPLE_BUFFER) != 0 {
                    2
                } else {
                    1
                };
            let mut found_format = D3DFMT_UNKNOWN;
            for m in self.adapter_mode_list.iter().rev() {
                if m.width as i32 == self.init_desc.width
                    && m.height as i32 == self.init_desc.height
                {
                    let matched = if self.init_desc.bpp == 16 {
                        matches!(m.format, D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 | D3DFMT_A1R5G5B5)
                    } else if self.init_desc.bpp == 32 {
                        matches!(m.format, D3DFMT_R8G8B8 | D3DFMT_X8R8G8B8 | D3DFMT_A8R8G8B8)
                    } else {
                        false
                    };
                    if matched {
                        found_format = m.format;
                        break;
                    }
                }
            }
            if found_format != D3DFMT_UNKNOWN {
                self.d3d_present_params.back_buffer_format = found_format;
            }
            if self.d3d_present_params.back_buffer_format == D3DFMT_UNKNOWN {
                host.dbg_printf("IGraph::Init() - Error. Useful BackBuffer format not found !!");
                return Err(I3DERR_GENERIC);
            }
        }

        // Depth/stencil format selection (from the end of the candidate array)
        self.d3d_present_params.enable_auto_depth_stencil = true;
        let depth_candidates = if self.init_desc.bpp == 16 {
            [D3DFMT_D15S1, D3DFMT_D16, D3DFMT_D24X8, D3DFMT_D32]
        } else {
            [D3DFMT_D24X4S4, D3DFMT_D24S8, D3DFMT_D24X8, D3DFMT_D32]
        };
        for &fmt in depth_candidates.iter().rev() {
            if self.is_depth_format_ok(
                host,
                fmt,
                self.d3d_present_params.back_buffer_format,
                self.d3d_present_params.back_buffer_format,
            ) {
                self.d3d_present_params.auto_depth_stencil_format = fmt;
                break;
            }
        }
        if (self.init_desc.flags & IGRAPH_LOCKABLE_ZBUFFER) != 0 {
            self.d3d_present_params.auto_depth_stencil_format = D3DFMT_D16_LOCKABLE;
        } else {
            if self.d3d_present_params.auto_depth_stencil_format == D3DFMT_UNKNOWN {
                host.dbg_printf("IGraph::Init() - Error. Useful Z-Buffer format not found !!");
                return Err(I3DERR_GENERIC);
            }
            if matches!(
                self.d3d_present_params.auto_depth_stencil_format,
                D3DFMT_D15S1 | D3DFMT_D24X4S4 | D3DFMT_D24S8
            ) {
                self.hardware_caps |= HWCAPS_STENCIL;
            }
        }

        // Full scene antialiasing
        let mut multi_sample = D3DMULTISAMPLE_NONE;
        let mut swap_effect = D3DSWAPEFFECT_FLIP;
        if (self.init_desc.flags & (IGRAPH_FSAA2 | IGRAPH_FSAA4)) != 0 {
            if (self.init_desc.flags & IGRAPH_FSAA2) != 0 {
                if (self.init_desc.flags & IGRAPH_LOG) != 0 {
                    host.dbg_printf("Trying to use 2 samples Full Scene AntiAliasing ...");
                }
                multi_sample = D3DMULTISAMPLE_2_SAMPLES;
            } else {
                if (self.init_desc.flags & IGRAPH_LOG) != 0 {
                    host.dbg_printf("Trying to use 4 samples Full Scene AntiAliasing ...");
                }
                multi_sample = D3DMULTISAMPLE_4_SAMPLES;
            }
            let ms_query = MultiSampleQuery {
                adapter: self.init_desc.adapter,
                device_type: D3DDEVTYPE_HAL,
                surface_format: self.d3d_present_params.back_buffer_format,
                windowed: self.d3d_present_params.windowed,
                multi_sample_type: multi_sample,
            };
            if host.d3d_check_device_multi_sample_type(&ms_query) >= 0 {
                if (self.init_desc.flags & IGRAPH_LOG) != 0 {
                    host.dbg_printf("OK... FSAA enabled.\n");
                }
                swap_effect = D3DSWAPEFFECT_DISCARD;
            } else {
                if (self.init_desc.flags & IGRAPH_LOG) != 0 {
                    host.dbg_printf(
                        "ERROR... cannot use FSAA with current backbuffer format !\n",
                    );
                }
                self.init_desc.flags &= !(IGRAPH_FSAA2 | IGRAPH_FSAA4);
                multi_sample = D3DMULTISAMPLE_NONE;
            }
        }
        self.d3d_present_params.swap_effect = swap_effect;
        self.d3d_present_params.multi_sample_type = multi_sample;

        if self.d3d_present_params.windowed {
            let sx = self.scrn_sx();
            let sy = self.scrn_sy();
            host.dbg_printf(&format!(
                "Trying to create device with WINDOWED mode: {}x{}, {}Hz, BackFormat: {}, DepthFormat: {}",
                sx,
                sy,
                mode.refresh_rate,
                format_name(self.d3d_present_params.back_buffer_format),
                format_name(self.d3d_present_params.auto_depth_stencil_format)
            ));
        } else {
            host.dbg_printf(&format!(
                "Trying to create device with FULLSCREEN mode: {}x{}, {}Hz, BackFormat: {}, DepthFormat: {}",
                self.d3d_present_params.back_buffer_width,
                self.d3d_present_params.back_buffer_height,
                self.d3d_present_params.fullscreen_refresh_rate_in_hz,
                format_name(self.d3d_present_params.back_buffer_format),
                format_name(self.d3d_present_params.auto_depth_stencil_format)
            ));
        }
        Ok(())
    }

    fn init_create_device_and_state(
        &mut self,
        host: &mut impl IGraphHost,
    ) -> Result<D3dDisplayMode, i32> {
        if (self.init_desc.flags & IGRAPH_REFERENCE) != 0 {
            host.dbg_printf("\nIGraph::Init() - Warning. SLOW REFERENCE RASTERIZER used !!\n");
            self.d3d_dev_type = D3DDEVTYPE_REF;
        }
        let behavior_flags = (if (self.hardware_caps & HWCAPS_HWTL) != 0 {
            D3DCREATE_MIXED_VERTEXPROCESSING
        } else {
            D3DCREATE_SOFTWARE_VERTEXPROCESSING
        }) | D3DCREATE_MULTITHREADED;
        let create_desc = DeviceCreateDesc {
            adapter: self.init_desc.adapter,
            device_type: self.d3d_dev_type,
            focus_window: self.main_hwnd,
            behavior_flags,
            present_params: self.d3d_present_params,
        };
        let hr = host.d3d_create_device(&create_desc);
        if hr < 0 {
            Self::log_dx_error(host, hr, 2547);
            return Err(I3DERR_GENERIC);
        }
        self.d3d_device_created = true;

        host.d3d_set_texture_stage_state(0, D3DTSS_MINFILTER, D3DTEXF_LINEAR);
        host.d3d_set_texture_stage_state(0, D3DTSS_MAGFILTER, D3DTEXF_LINEAR);
        host.d3d_set_texture_stage_state(0, D3DTSS_MIPFILTER, D3DTEXF_POINT);
        host.d3d_set_texture_stage_state(1, D3DTSS_MINFILTER, D3DTEXF_LINEAR);
        host.d3d_set_texture_stage_state(1, D3DTSS_MAGFILTER, D3DTEXF_LINEAR);
        host.d3d_set_texture_stage_state(1, D3DTSS_MIPFILTER, D3DTEXF_POINT);
        host.d3d_set_render_state(D3DRS_DITHERENABLE, 1);
        host.d3d_set_render_state(D3DRS_ZENABLE, D3DZB_TRUE);
        if (self.init_desc.flags & (IGRAPH_FSAA2 | IGRAPH_FSAA4)) != 0 {
            host.d3d_set_render_state(D3DRS_MULTISAMPLEANTIALIAS, 1);
        }
        if (self.hardware_caps & HWCAPS_HWTL) == 0 {
            host.d3d_set_render_state(D3DRS_SOFTWAREVERTEXPROCESSING, 1);
        }
        host.d3d_set_texture_stage_state(0, D3DTSS_MIPMAPLODBIAS, 0.0_f32.to_bits());
        host.d3d_set_render_state(D3DRS_ALPHAREF, self.alpha_ref_value);
        let _ = self.reset_device(host, false);

        let mode = match host.d3d_get_adapter_display_mode(self.init_desc.adapter) {
            Ok(m) => m,
            Err(hr) => {
                Self::log_dx_error(host, hr, 2583);
                return Err(I3DERR_GENERIC);
            }
        };
        self.d3d_viewport8 = Ls3dViewport {
            x: 0,
            y: 0,
            width: self.scrn_sx() as u32,
            height: self.scrn_sy() as u32,
            min_z: 0.0,
            max_z: 1.0,
        };
        Ok(mode)
    }

    fn init_probe_texture_formats(
        &mut self,
        host: &mut impl IGraphHost,
        adapter_format: u32,
    ) -> Result<(), i32> {
        // Texture format probing (including the original's redundant first 16-bit pass).
        if self.is_texture_format_ok(host, D3DFMT_R5G6B5, adapter_format) {
            self.texture_pixel_format = D3DFMT_R5G6B5;
        } else if self.is_texture_format_ok(host, D3DFMT_X1R5G5B5, adapter_format) {
            self.texture_pixel_format = D3DFMT_X1R5G5B5;
        } else if self.is_texture_format_ok(host, D3DFMT_A1R5G5B5, adapter_format) {
            self.texture_pixel_format = D3DFMT_A1R5G5B5;
        } else {
            host.dbg_printf("IGraph::Init() - Error. Useful 16bit texture format not found !!");
        }
        if self.is_texture_format_ok(host, D3DFMT_R5G6B5, adapter_format) {
            self.texture_pixel_format = D3DFMT_R5G6B5;
        } else if self.is_texture_format_ok(host, D3DFMT_X1R5G5B5, adapter_format) {
            self.texture_pixel_format = D3DFMT_X1R5G5B5;
        } else if self.is_texture_format_ok(host, D3DFMT_A1R5G5B5, adapter_format) {
            self.texture_pixel_format = D3DFMT_A1R5G5B5;
        } else {
            host.dbg_printf("IGraph::Init() - Error. Useful 16bit texture format not found !!");
            return Err(I3DERR_BADTEXTUREFORMAT);
        }
        if self.is_texture_format_ok(host, D3DFMT_A1R5G5B5, adapter_format) {
            self.alpha1_texture_pixel_format = D3DFMT_A1R5G5B5;
        } else {
            host.dbg_printf(
                "IGraph::Init() - Error. Useful 1bit Alpha texture format not found !!",
            );
            return Err(I3DERR_BADTEXTUREFORMAT);
        }
        if self.is_texture_format_ok(host, D3DFMT_A4R4G4B4, adapter_format) {
            self.alpha_texture_pixel_format = D3DFMT_A4R4G4B4;
        } else if self.is_texture_format_ok(host, D3DFMT_A8R8G8B8, adapter_format) {
            self.alpha_texture_pixel_format = D3DFMT_A8R8G8B8;
        } else {
            host.dbg_printf("IGraph::Init() - Error. Useful Alpha texture format not found !!");
            return Err(I3DERR_BADTEXTUREFORMAT);
        }
        if self.is_texture_format_ok(host, D3DFMT_A8R8G8B8, adapter_format) {
            self.true_color_texture_pixel_format = D3DFMT_A8R8G8B8;
        }
        if (self.problem_flags & PROBLEM_NO_DXT) == 0 {
            if self.is_texture_format_ok(host, D3DFMT_DXT1, adapter_format) {
                self.hardware_caps |= HWCAPS_DXT;
                self.dxt_texture_pixel_format = D3DFMT_DXT1;
            }
            if self.is_texture_format_ok(host, D3DFMT_DXT3, adapter_format) {
                self.hardware_caps |= HWCAPS_DXT;
                self.dxt_alpha_texture_pixel_format = D3DFMT_DXT3;
            }
        }

        host.dbg_printf(&format!(
            "\nMaximum available texture memory ( AGP + VRAM ): {} MB",
            host.d3d_get_available_texture_mem() >> 20
        ));
        host.dbg_printf("\nUsing texture formats:");
        host.dbg_printf(&format!(
            "   16bit textures: {}",
            format_name(self.texture_pixel_format)
        ));
        host.dbg_printf(&format!(
            "   1bit Alpha textures: {}",
            format_name(self.alpha1_texture_pixel_format)
        ));
        host.dbg_printf(&format!(
            "   Alpha textures: {}",
            format_name(self.alpha_texture_pixel_format)
        ));
        let tc_fmt = if self.true_color_texture_pixel_format > 0 {
            self.true_color_texture_pixel_format
        } else {
            u32::MAX
        };
        let dxt1_fmt = if self.dxt_texture_pixel_format > 0 {
            self.dxt_texture_pixel_format
        } else {
            u32::MAX
        };
        let dxt3_fmt = if self.dxt_alpha_texture_pixel_format > 0 {
            self.dxt_alpha_texture_pixel_format
        } else {
            u32::MAX
        };
        host.dbg_printf(&format!("   TrueColor textures: {}", format_name(tc_fmt)));
        host.dbg_printf(&format!("   DXT1 textures: {}", format_name(dxt1_fmt)));
        host.dbg_printf(&format!("   DXT3 textures: {}", format_name(dxt3_fmt)));
        host.dbg_printf("\n");
        Ok(())
    }

    fn init_input_buffers_and_thread(
        &mut self,
        host: &mut impl IGraphHost,
        caps: &D3dCaps8,
    ) -> Result<(), i32> {
        let di_hr = host.di8_create(self.init_desc.hinstance, DIRECTINPUT_VERSION);
        if di_hr < 0 {
            Self::log_dx_error(host, di_hr, 2708);
            return Err(I3DERR_GENERIC);
        }
        self.di8_created = true;
        self.left_handed_mouse = host.get_system_metrics(SM_SWAPBUTTON) != 0;
        self.reset_render_props(host);

        if (self.hardware_caps & HWCAPS_HWTL) != 0 {
            let vb_desc = VbAllocDesc {
                fvf: D3DFVF_LVERTEX,
                usage: D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY,
                stride: LVERTEX_STRIDE,
                count: IGRAPH_VB_SIZE,
                vertex_format: VF_LVERTEX,
                system_mem: false,
            };
            if let Some(vb) = host.vb_alloc(&vb_desc) {
                self.global_compl_vb = vb;
            } else {
                host.dbg_printf("Error creating Global Vertex Buffer !");
            }
            if let Some(ib) = host.ib_alloc(D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, IGRAPH_IB_SIZE) {
                self.global_compl_ib = ib;
            } else {
                host.dbg_printf("Error creating Global Index Buffer !");
            }
        }

        if (caps.caps2 & D3DCAPS2_FULLSCREENGAMMA) != 0 {
            self.hardware_caps |= HWCAPS_GAMMA;
            let ramp = host.d3d_get_gamma_ramp();
            self.hardware_caps |= HWCAPS_GAMMA8;
            if ramp
                .red
                .iter()
                .chain(ramp.green.iter())
                .chain(ramp.blue.iter())
                .any(|&v| v > 0xff)
            {
                self.hardware_caps &= !HWCAPS_GAMMA8;
            }
        }

        if (self.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 {
            host.restore_managed_textures(self.init_desc.flags);
            self.texture_manager_thread_can_run = true;
            self.h_texture_manager = host.create_render_thread();
            host.set_thread_priority(self.h_texture_manager, THREAD_PRIORITY_NORMAL);
        }
        Ok(())
    }

    /// Initializes the window, Direct3D8 device, format tables, hardware workarounds,
    /// DirectInput8, dynamic buffers, gamma detection, and optional render thread.
    pub fn init(&mut self, host: &mut impl IGraphHost, desc: Option<&IGraphInitDesc>) -> i32 {
        let Some(dll) = host.load_library("dpnhpast.dll") else {
            host.dbg_printf("ERROR! DirectX version is lower 8.1 !");
            return I3DERR_UNSUPPORTED;
        };
        host.free_library(dll);

        let Some(init_desc) = desc else {
            return I3DERR_INVALIDPARAMS;
        };
        self.init_desc = *init_desc;
        self.close(host);
        self.volume_stats = [0; 8];

        if !host.register_window_class("LS3D", CS_CLASSDC, self.init_desc.hinstance) {
            host.dbg_printf("IGraph::Init() - Error register window class !!");
            return I3DERR_GENERIC;
        }
        if let Err(err) = self.init_create_windows(host) {
            return err;
        }

        if !host.d3d_create8(D3D_SDK_VERSION) {
            host.dbg_printf("IGraph::Init() - Error create D3D8 object !!");
            return I3DERR_GENERIC;
        }
        self.d3d8_created = true;

        self.init_enumerate_modes_and_log_system(host);
        let (mode, caps) = match self.init_query_adapter_and_apply_caps(host) {
            Ok(res) => res,
            Err(err) => return err,
        };
        if let Err(err) = self.init_configure_present_params(host, &mode) {
            return err;
        }
        let post_reset_mode = match self.init_create_device_and_state(host) {
            Ok(m) => m,
            Err(err) => return err,
        };
        if let Err(err) = self.init_probe_texture_formats(host, post_reset_mode.format) {
            return err;
        }
        if let Err(err) = self.init_input_buffers_and_thread(host, &caps) {
            return err;
        }

        self.clear(host, 0, 1.0, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER);
        self.present(host);
        self.clear(host, 0, 1.0, D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER);
        self.present(host);
        self.init_is_ok = true;
        I3D_OK
    }

    // ========================================================================
    // Entry 15: IGraph::IsInit()
    // VA 0x10070180 | RVA 0x70180 | ls3df/IGraph/IGraph.cpp:2156
    // ========================================================================

    /// Returns whether `IGraph::Init` completed successfully.
    pub fn is_init(&self) -> bool {
        self.init_is_ok
    }

    // ========================================================================
    // Entry 16: IGraph::GetResInitDesc()
    // VA 0x10070190 | RVA 0x70190 | ls3df/IGraph/IGraph.cpp:2163
    // ========================================================================

    /// Returns the resolved initialization descriptor (`&m_InitDesc`).
    pub fn get_res_init_desc(&self) -> &IGraphInitDesc {
        &self.init_desc
    }

    // ========================================================================
    // Entry 17: IGraph::Close()
    // VA 0x100701a0 | RVA 0x701a0 | ls3df/IGraph/IGraph.cpp:2171
    // ========================================================================

    /// Tears down threads, dynamic buffers, map directories, unreleased textures, input devices,
    /// Direct3D8 device/object, and resets state fields to defaults.
    pub fn close(&mut self, host: &mut impl IGraphHost) {
        host.clip_cursor_none();
        if (self.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 && self.texture_manager_thread_can_run
        {
            self.texture_manager_thread_can_run = false;
            host.wait_for_render_thread(self.h_texture_manager);
            host.close_handle(self.h_texture_manager);
        }
        self.left_handed_mouse = false;
        if self.global_compl_vb.allocated {
            host.vb_free(&self.global_compl_vb);
            self.global_compl_vb = CompleteVbStruct::default();
        }
        if self.global_compl_ib.allocated {
            host.ib_free(&self.global_compl_ib);
            self.global_compl_ib = CompleteIbStruct::default();
        }
        host.vb_free_all_unused();
        host.ib_free_all_unused();
        host.vb_free_all();
        host.ib_free_all();
        self.maps_list.clear();

        if !self.cached_textures.is_empty() {
            host.dbg_printf("\nWARNING! Releasing unreleased CACHED textures:");
            for tex in self.cached_textures.iter_mut().rev() {
                host.dbg_printf(&format!(
                    "   {}, {}, Refs:{}",
                    tex.file_name, tex.alpha_file_name, tex.ref_count
                ));
                while tex.ref_count > 0 {
                    tex.ref_count -= 1;
                    host.texture_release(tex.uid);
                }
            }
            self.cached_textures.clear();
        }
        if !self.uncached_textures.is_empty() {
            host.dbg_printf("\nWARNING! Releasing unreleased UNCACHED textures:");
            for tex in self.uncached_textures.iter_mut().rev() {
                host.dbg_printf(&format!(
                    "   {}, {}, Refs:{}",
                    tex.file_name, tex.alpha_file_name, tex.ref_count
                ));
                while tex.ref_count > 0 {
                    tex.ref_count -= 1;
                    host.texture_release(tex.uid);
                }
            }
            self.uncached_textures.clear();
        }

        self.dxt_texture_pixel_format = D3DFMT_UNKNOWN;
        self.dxt_alpha_texture_pixel_format = D3DFMT_UNKNOWN;
        self.texture_pixel_format = D3DFMT_UNKNOWN;
        self.alpha_texture_pixel_format = D3DFMT_UNKNOWN;
        self.alpha1_texture_pixel_format = D3DFMT_UNKNOWN;
        self.true_color_texture_pixel_format = D3DFMT_UNKNOWN;
        self.adapter_mode_list.clear();
        self.adapter_format_list.clear();
        self.keyboard_close_internal(host);
        self.mouse_close_internal(host);
        self.d3d_present_params = D3dPresentParameters::default();
        self.d3d_viewport8 = Ls3dViewport::default();
        self.hardware_caps = 0;
        self.problem_flags = 0;
        self.modulate_2x = D3DTOP_MODULATE;
        self.max_texture_width = 0;
        self.max_texture_height = 0;

        if self.di8_created {
            host.di8_release();
            self.di8_created = false;
        }
        if self.d3d_device_created {
            host.d3d_delete_state_block(self.state_block);
            self.state_block = 0;
            if (self.init_desc.flags & IGRAPH_RENDER_THREAD) != 0 {
                host.terminate_render_thread(self.h_texture_manager, 0);
                host.release_all_managed_textures();
            }
            self.h_texture_manager = 0;
            host.d3d_device_release();
            self.d3d_device_created = false;
        }
        if self.d3d8_created {
            host.d3d8_release();
            self.d3d8_created = false;
            host.co_uninitialize();
        }
        self.init_is_ok = false;
    }

    // ========================================================================
    // Entry 18: IGraph::Scrn_sx()
    // VA 0x100704e0 | RVA 0x704e0 | ls3df/IGraph/IGraph.cpp:2254
    // ========================================================================

    /// Returns render target width (`child_rect.right` when `IGRAPH_CHILD_WINDOW`, else `width`).
    pub fn scrn_sx(&self) -> i32 {
        if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
            self.init_desc.child_rect.right
        } else {
            self.init_desc.width
        }
    }

    // ========================================================================
    // Entry 19: IGraph::Scrn_sy()
    // VA 0x10070500 | RVA 0x70500 | ls3df/IGraph/IGraph.cpp:2261
    // ========================================================================

    /// Returns render target height (`child_rect.bottom` when `IGRAPH_CHILD_WINDOW`, else `height`).
    pub fn scrn_sy(&self) -> i32 {
        if (self.init_desc.flags & IGRAPH_CHILD_WINDOW) != 0 {
            self.init_desc.child_rect.bottom
        } else {
            self.init_desc.height
        }
    }

    // ========================================================================
    // Entry 20: IGraph::BPP()
    // VA 0x10070520 | RVA 0x70520 | ls3df/IGraph/IGraph.cpp:2268
    // ========================================================================

    /// Returns the resolved display bit depth (`m_InitDesc.bpp`).
    pub fn bpp(&self) -> i32 {
        i32::from(self.init_desc.bpp)
    }

    // ========================================================================
    // Entry 21: IGraph::GetD3DFormat()
    // VA 0x10070530 | RVA 0x70530 | ls3df/IGraph/IGraph.cpp:2275
    // ========================================================================

    /// Returns the active back buffer `D3DFORMAT` (`m_D3DPresentParams.BackBufferFormat`).
    pub fn get_d3d_format(&self) -> u32 {
        self.d3d_present_params.back_buffer_format
    }
}

// ============================================================================
// Unit Tests (covering all 22 ported LS3DF.dll IGraph.cpp Part A functions)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    #[derive(Debug, Clone)]
    struct MockHost {
        logs: Vec<String>,
        has_dx81: bool,
        register_class_ok: bool,
        create_window_fail_at: Option<usize>,
        created_windows: Vec<WindowCreateDesc>,
        window_texts: Vec<(u32, String)>,
        d3d8_create_ok: bool,
        create_device_hr: i32,
        di8_create_hr: i32,
        adapter_modes: Vec<D3dDisplayMode>,
        current_mode: D3dDisplayMode,
        adapter_id: D3dAdapterIdentifier,
        caps: D3dCaps8,
        supported_depth_formats: BTreeSet<u32>,
        supported_texture_formats: BTreeSet<u32>,
        supported_msaa: BTreeSet<u32>,
        avail_tex_mem: u32,
        gamma_ramp: Ls3dGammaRamp,
        os_info: OsVersionInfo,
        cpu_info: CpuInfo,
        cpu_speed: i32,
        swap_buttons: bool,
        existing_files: BTreeSet<String>,

        // Recorded D3D/Win32 calls
        render_states: BTreeMap<u32, u32>,
        render_state_log: Vec<(u32, u32)>,
        tss_log: Vec<(u32, u32, u32)>,
        world_matrices: Vec<Matrix4x4>,
        clears: Vec<(u32, u32, f32, u32)>,
        begin_scene_calls: usize,
        end_scene_calls: usize,
        state_block_applied: Vec<u32>,
        state_block_deleted: Vec<u32>,
        next_state_block: u32,
        next_shader: u32,
        bound_shaders: Vec<u32>,
        draw_up_calls: Vec<(u32, u32, usize, u32)>,
        draw_up_hr: i32,
        viewport_hr: i32,
        last_viewport: Option<Ls3dViewport>,
        present_results: VecDeque<i32>,
        coop_results: VecDeque<i32>,
        reset_results: VecDeque<i32>,
        terminated_buffs_updates: usize,
        text_2d_draws: Vec<(i32, i32, String, u32, f32)>,
        crit_enter: usize,
        crit_leave: usize,
        sleep_calls: Vec<u32>,
        max_sleep_waits: usize,
        time_ticks: VecDeque<u32>,
        managed_released: usize,
        managed_restored: Vec<u32>,
        render_thread_created: usize,
        render_thread_waited: usize,
        render_thread_terminated: usize,
        clip_cursor_clears: usize,
        co_uninit_calls: usize,
        vb_freed: usize,
        ib_freed: usize,
        vb_free_all_calls: usize,
        ib_free_all_calls: usize,
        vb_free_vram_calls: usize,
        ib_free_vram_calls: usize,
        di8_releases: usize,
        d3d_device_releases: usize,
        d3d8_releases: usize,
        kb_closed: usize,
        mouse_closed: usize,
        i3d_rs_calls: Vec<(u32, i32)>,

        // Message pump & texture mock state
        messages: VecDeque<WinMsg>,
        dialog_handles: BTreeSet<u32>,
        translated: Vec<WinMsg>,
        dispatched: Vec<WinMsg>,
        alloc_tex_ok: bool,
        tex_create_hr: i32,
        tex_created: Vec<(u16, String, Option<String>, u32)>,
        tex_released: Vec<u16>,
    }

    impl Default for MockHost {
        fn default() -> Self {
            let mut depth = BTreeSet::new();
            depth.insert(D3DFMT_D32);
            depth.insert(D3DFMT_D24S8);
            depth.insert(D3DFMT_D24X8);
            depth.insert(D3DFMT_D16);
            depth.insert(D3DFMT_D15S1);

            let mut tex = BTreeSet::new();
            tex.insert(D3DFMT_R5G6B5);
            tex.insert(D3DFMT_X1R5G5B5);
            tex.insert(D3DFMT_A1R5G5B5);
            tex.insert(D3DFMT_A4R4G4B4);
            tex.insert(D3DFMT_A8R8G8B8);
            tex.insert(D3DFMT_DXT1);
            tex.insert(D3DFMT_DXT3);

            let mut msaa = BTreeSet::new();
            msaa.insert(D3DMULTISAMPLE_2_SAMPLES);

            let ramp_vals: [u16; 256] = std::array::from_fn(|i| (i as u16) << 8);
            let gamma_ramp = Ls3dGammaRamp {
                red: ramp_vals,
                green: ramp_vals,
                blue: ramp_vals,
            };

            Self {
                logs: Vec::new(),
                has_dx81: true,
                register_class_ok: true,
                create_window_fail_at: None,
                created_windows: Vec::new(),
                window_texts: Vec::new(),
                d3d8_create_ok: true,
                create_device_hr: I3D_OK,
                di8_create_hr: I3D_OK,
                adapter_modes: vec![
                    D3dDisplayMode {
                        width: 1024,
                        height: 768,
                        refresh_rate: 75,
                        format: D3DFMT_X8R8G8B8,
                    },
                    D3dDisplayMode {
                        width: 800,
                        height: 600,
                        refresh_rate: 60,
                        format: D3DFMT_R5G6B5,
                    },
                    D3dDisplayMode {
                        width: 800,
                        height: 600,
                        refresh_rate: 85,
                        format: D3DFMT_R5G6B5,
                    },
                    D3dDisplayMode {
                        width: 800,
                        height: 600,
                        refresh_rate: 60,
                        format: D3DFMT_X8R8G8B8,
                    },
                ],
                current_mode: D3dDisplayMode {
                    width: 1024,
                    height: 768,
                    refresh_rate: 60,
                    format: D3DFMT_X8R8G8B8,
                },
                adapter_id: D3dAdapterIdentifier {
                    driver: "nv4_disp.dll".to_string(),
                    description: "GeForce3".to_string(),
                    driver_version_high: (6 << 16) | 13,
                    driver_version_low: (10 << 16) | 2942,
                    vendor_id: 0x10de,
                    device_id: 0x0200,
                    sub_sys_id: 0,
                    revision: 0xa3,
                    device_identifier: [1; 16],
                },
                caps: D3dCaps8 {
                    caps2: D3DCAPS2_FULLSCREENGAMMA,
                    dev_caps: D3DDEVCAPS_HWTRANSFORMANDLIGHT,
                    max_texture_width: 2048,
                    max_texture_height: 2048,
                    max_simultaneous_textures: 4,
                    texture_op_caps: D3DTEXOPCAPS_MODULATE2X
                        | D3DTEXOPCAPS_ADD
                        | D3DTEXOPCAPS_BLENDFACTORALPHA
                        | D3DTEXOPCAPS_BLENDCURRENTALPHA,
                },
                supported_depth_formats: depth,
                supported_texture_formats: tex,
                supported_msaa: msaa,
                avail_tex_mem: 64 << 20,
                gamma_ramp,
                os_info: OsVersionInfo {
                    major_version: 5,
                    minor_version: 1,
                    build_number: 2600,
                    csd_version: "SP1".to_string(),
                },
                cpu_info: CpuInfo {
                    v_name: "GenuineIntel".to_string(),
                    model_name: "Pentium 4".to_string(),
                    family: 15,
                    model: 2,
                    stepping: 4,
                },
                cpu_speed: 2000,
                swap_buttons: false,
                existing_files: BTreeSet::new(),

                render_states: BTreeMap::new(),
                render_state_log: Vec::new(),
                tss_log: Vec::new(),
                world_matrices: Vec::new(),
                clears: Vec::new(),
                begin_scene_calls: 0,
                end_scene_calls: 0,
                state_block_applied: Vec::new(),
                state_block_deleted: Vec::new(),
                next_state_block: 100,
                next_shader: 10,
                bound_shaders: Vec::new(),
                draw_up_calls: Vec::new(),
                draw_up_hr: I3D_OK,
                viewport_hr: I3D_OK,
                last_viewport: None,
                present_results: VecDeque::new(),
                coop_results: VecDeque::new(),
                reset_results: VecDeque::new(),
                terminated_buffs_updates: 0,
                text_2d_draws: Vec::new(),
                crit_enter: 0,
                crit_leave: 0,
                sleep_calls: Vec::new(),
                max_sleep_waits: 2,
                time_ticks: VecDeque::new(),
                managed_released: 0,
                managed_restored: Vec::new(),
                render_thread_created: 0,
                render_thread_waited: 0,
                render_thread_terminated: 0,
                clip_cursor_clears: 0,
                co_uninit_calls: 0,
                vb_freed: 0,
                ib_freed: 0,
                vb_free_all_calls: 0,
                ib_free_all_calls: 0,
                vb_free_vram_calls: 0,
                ib_free_vram_calls: 0,
                di8_releases: 0,
                d3d_device_releases: 0,
                d3d8_releases: 0,
                kb_closed: 0,
                mouse_closed: 0,
                i3d_rs_calls: Vec::new(),

                messages: VecDeque::new(),
                dialog_handles: BTreeSet::new(),
                translated: Vec::new(),
                dispatched: Vec::new(),
                alloc_tex_ok: true,
                tex_create_hr: I3D_OK,
                tex_created: Vec::new(),
                tex_released: Vec::new(),
            }
        }
    }

    impl IGraphHost for MockHost {
        fn dbg_printf(&mut self, msg: &str) {
            self.logs.push(msg.to_string());
        }

        fn dbg_print_guid(&mut self, _guid: &[u8; 16]) {}

        fn load_library(&mut self, name: &str) -> Option<u32> {
            if name == "dpnhpast.dll" && self.has_dx81 {
                Some(1)
            } else {
                None
            }
        }

        fn free_library(&mut self, _handle: u32) {}

        fn get_module_handle(&mut self, _name: &str) -> u32 {
            0
        }

        fn load_menu(&mut self, _module: u32, resource_id: u32) -> u32 {
            if resource_id == IDR_MENU { 0x5555 } else { 0 }
        }

        fn get_system_metrics(&self, index: i32) -> i32 {
            match index {
                SM_CXFIXEDFRAME => 3,
                SM_CYFIXEDFRAME => 3,
                SM_CYCAPTION => 19,
                SM_CYMENU => 18,
                SM_SWAPBUTTON => i32::from(self.swap_buttons),
                _ => 0,
            }
        }

        fn register_window_class(&mut self, _class_name: &str, _style: u32, _hinst: u32) -> bool {
            self.register_class_ok
        }

        fn create_window_ex(&mut self, desc: &WindowCreateDesc) -> u32 {
            let idx = self.created_windows.len();
            if self.create_window_fail_at == Some(idx) {
                return 0;
            }
            self.created_windows.push(desc.clone());
            (idx as u32) + 1
        }

        fn update_window(&mut self, _hwnd: u32) {}
        fn set_focus(&mut self, _hwnd: u32) {}

        fn set_window_text(&mut self, hwnd: u32, text: &str) {
            self.window_texts.push((hwnd, text.to_string()));
        }

        fn peek_message(&mut self) -> Option<WinMsg> {
            self.messages.pop_front()
        }

        fn is_dialog_message(&mut self, dlg_hwnd: u32, _msg: &WinMsg) -> bool {
            self.dialog_handles.contains(&dlg_hwnd)
        }

        fn translate_message(&mut self, msg: &WinMsg) {
            self.translated.push(*msg);
        }

        fn dispatch_message(&mut self, msg: &WinMsg) {
            self.dispatched.push(*msg);
        }

        fn vk_key_scan(&self, ch: u8) -> i16 {
            if ch == b'?' {
                -1
            } else {
                i16::from(ch.to_ascii_uppercase())
            }
        }

        fn map_virtual_key(&self, code: u32, _map_type: u32) -> u32 {
            if code == u32::from(b'A') { 0x1E } else { code }
        }

        fn sleep(&mut self, ms: u32) -> bool {
            self.sleep_calls.push(ms);
            if ms == 1 {
                if self.max_sleep_waits == 0 {
                    return false;
                }
                self.max_sleep_waits -= 1;
            }
            true
        }

        fn time_get_time(&mut self) -> u32 {
            self.time_ticks.pop_front().unwrap_or(0)
        }

        fn clip_cursor_none(&mut self) {
            self.clip_cursor_clears += 1;
        }

        fn co_uninitialize(&mut self) {
            self.co_uninit_calls += 1;
        }

        fn get_version_ex(&self) -> OsVersionInfo {
            self.os_info.clone()
        }

        fn cpuid(&self) -> CpuInfo {
            self.cpu_info.clone()
        }

        fn get_cpu_speed(&self) -> i32 {
            self.cpu_speed
        }

        fn file_exists(&self, path: &str) -> bool {
            self.existing_files.contains(path)
        }

        fn enter_critical_section(&mut self) {
            self.crit_enter += 1;
        }

        fn leave_critical_section(&mut self) {
            self.crit_leave += 1;
        }

        fn create_render_thread(&mut self) -> u32 {
            self.render_thread_created += 1;
            0x7777
        }

        fn set_thread_priority(&mut self, _thread: u32, _priority: i32) {}

        fn wait_for_render_thread(&mut self, _thread: u32) {
            self.render_thread_waited += 1;
        }

        fn terminate_render_thread(&mut self, _thread: u32, _exit_code: u32) {
            self.render_thread_terminated += 1;
        }

        fn close_handle(&mut self, _handle: u32) {}

        fn d3d_create8(&mut self, _sdk_version: u32) -> bool {
            self.d3d8_create_ok
        }

        fn d3d8_release(&mut self) {
            self.d3d8_releases += 1;
        }

        fn d3d_get_adapter_mode_count(&self, _adapter: u32) -> u32 {
            self.adapter_modes.len() as u32
        }

        fn d3d_enum_adapter_modes(&self, _adapter: u32, idx: u32) -> Option<D3dDisplayMode> {
            self.adapter_modes.get(idx as usize).copied()
        }

        fn d3d_get_adapter_display_mode(&self, _adapter: u32) -> Result<D3dDisplayMode, i32> {
            Ok(self.current_mode)
        }

        fn d3d_get_adapter_identifier(
            &self,
            _adapter: u32,
            _flags: u32,
        ) -> Result<D3dAdapterIdentifier, i32> {
            Ok(self.adapter_id.clone())
        }

        fn d3d_get_device_caps(&self, _adapter: u32, _dev_type: u32) -> Result<D3dCaps8, i32> {
            Ok(self.caps)
        }

        fn d3d_check_device_format(&self, query: &DeviceFormatQuery) -> i32 {
            let ok = if query.rtype == D3DRTYPE_SURFACE {
                self.supported_depth_formats.contains(&query.check_format)
            } else {
                self.supported_texture_formats.contains(&query.check_format)
            };
            if ok { I3D_OK } else { I3DERR_GENERIC }
        }

        fn d3d_check_depth_stencil_match(&self, query: &DepthStencilMatchQuery) -> i32 {
            if self
                .supported_depth_formats
                .contains(&query.depth_stencil_format)
            {
                I3D_OK
            } else {
                I3DERR_GENERIC
            }
        }

        fn d3d_check_device_multi_sample_type(&self, query: &MultiSampleQuery) -> i32 {
            if self.supported_msaa.contains(&query.multi_sample_type) {
                I3D_OK
            } else {
                I3DERR_GENERIC
            }
        }

        fn d3d_create_device(&mut self, _desc: &DeviceCreateDesc) -> i32 {
            self.create_device_hr
        }

        fn d3d_device_release(&mut self) {
            self.d3d_device_releases += 1;
        }

        fn d3d_reset(&mut self, _params: &D3dPresentParameters) -> i32 {
            self.reset_results.pop_front().unwrap_or(I3D_OK)
        }

        fn d3d_test_cooperative_level(&mut self) -> i32 {
            self.coop_results
                .pop_front()
                .unwrap_or(D3DERR_DEVICENOTRESET)
        }

        fn d3d_clear(&mut self, flags: u32, color: u32, z: f32, stencil: u32) {
            self.clears.push((flags, color, z, stencil));
        }

        fn d3d_begin_scene(&mut self) {
            self.begin_scene_calls += 1;
        }

        fn d3d_end_scene(&mut self) {
            self.end_scene_calls += 1;
        }

        fn d3d_present(&mut self) -> i32 {
            self.present_results.pop_front().unwrap_or(I3D_OK)
        }

        fn d3d_set_render_state(&mut self, state: u32, value: u32) {
            self.render_states.insert(state, value);
            self.render_state_log.push((state, value));
        }

        fn d3d_get_render_state(&self, state: u32) -> u32 {
            self.render_states.get(&state).copied().unwrap_or(0)
        }

        fn d3d_set_texture_stage_state(&mut self, stage: u32, state: u32, value: u32) {
            self.tss_log.push((stage, state, value));
        }

        fn d3d_set_transform(&mut self, _state: u32, matrix: &Matrix4x4) {
            self.world_matrices.push(*matrix);
        }

        fn d3d_set_vertex_shader(&mut self, handle: u32) {
            self.bound_shaders.push(handle);
        }

        fn d3d_create_vertex_shader(&mut self, _decl: &[u32], _usage: u32) -> Result<u32, i32> {
            self.next_shader += 1;
            Ok(self.next_shader)
        }

        fn d3d_begin_state_block(&mut self) {}

        fn d3d_end_state_block(&mut self) -> u32 {
            self.next_state_block += 1;
            self.next_state_block
        }

        fn d3d_apply_state_block(&mut self, token: u32) {
            self.state_block_applied.push(token);
        }

        fn d3d_delete_state_block(&mut self, token: u32) {
            self.state_block_deleted.push(token);
        }

        fn d3d_set_viewport(&mut self, viewport: &Ls3dViewport) -> i32 {
            self.last_viewport = Some(*viewport);
            self.viewport_hr
        }

        fn d3d_draw_primitive_up(
            &mut self,
            prim_type: u32,
            num_prims: u32,
            verts: &[u8],
            stride: u32,
        ) -> i32 {
            self.draw_up_calls
                .push((prim_type, num_prims, verts.len(), stride));
            self.draw_up_hr
        }

        fn d3d_get_available_texture_mem(&self) -> u32 {
            self.avail_tex_mem
        }

        fn d3d_get_gamma_ramp(&self) -> Ls3dGammaRamp {
            self.gamma_ramp.clone()
        }

        fn di8_create(&mut self, _hinstance: u32, _version: u32) -> i32 {
            self.di8_create_hr
        }

        fn di8_release(&mut self) {
            self.di8_releases += 1;
        }

        fn di_keyboard_unacquire_release(&mut self) {
            self.kb_closed += 1;
        }

        fn di_mouse_unacquire_release(&mut self) {
            self.mouse_closed += 1;
        }

        fn vb_alloc(&mut self, _desc: &VbAllocDesc) -> Option<CompleteVbStruct> {
            Some(CompleteVbStruct {
                allocated: true,
                vb_id: 1,
                base: 0,
            })
        }

        fn vb_free(&mut self, _vb: &CompleteVbStruct) {
            self.vb_freed += 1;
        }

        fn vb_free_all_unused(&mut self) {}

        fn vb_free_all(&mut self) {
            self.vb_free_all_calls += 1;
        }

        fn vb_free_all_vram(&mut self) {
            self.vb_free_vram_calls += 1;
        }

        fn ib_alloc(&mut self, _usage: u32, _count: u32) -> Option<CompleteIbStruct> {
            Some(CompleteIbStruct {
                allocated: true,
                ib_id: 2,
                base: 0,
            })
        }

        fn ib_free(&mut self, _ib: &CompleteIbStruct) {
            self.ib_freed += 1;
        }

        fn ib_free_all_unused(&mut self) {}

        fn ib_free_all(&mut self) {
            self.ib_free_all_calls += 1;
        }

        fn ib_free_all_vram(&mut self) {
            self.ib_free_vram_calls += 1;
        }

        fn alloc_texture_object(&mut self) -> bool {
            self.alloc_tex_ok
        }

        fn texture_create(
            &mut self,
            uid: u16,
            file_name: &str,
            alpha_name: Option<&str>,
            flags: u32,
        ) -> i32 {
            self.tex_created.push((
                uid,
                file_name.to_string(),
                alpha_name.map(str::to_string),
                flags,
            ));
            self.tex_create_hr
        }

        fn texture_release(&mut self, uid: u16) {
            self.tex_released.push(uid);
        }

        fn release_all_managed_textures(&mut self) {
            self.managed_released += 1;
        }

        fn restore_managed_textures(&mut self, flags: u32) {
            self.managed_restored.push(flags);
        }

        fn update_all_terminated_buffs(&mut self) {
            self.terminated_buffs_updates += 1;
        }

        fn i3d_draw_text_2d(&mut self, x: i32, y: i32, text: &str, color: u32, scale: f32) {
            self.text_2d_draws
                .push((x, y, text.to_string(), color, scale));
        }

        fn i3d_set_render_state(&mut self, state: u32, value: i32) {
            self.i3d_rs_calls.push((state, value));
        }
    }

    // ---- Entry 0: CreateITexture(name, alpha, flags, out) ----

    #[test]
    fn create_itexture_caching_map_search_and_error_paths() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();
        g.maps_list.push("CustomMaps\\".to_string());
        host.existing_files.insert("CustomMaps\\wall.bmp".to_string());

        // Cached without name -> INVALIDPARAMS
        assert_eq!(
            g.create_itexture_from_name(&mut host, None, None, 0),
            (I3DERR_INVALIDPARAMS, None)
        );
        assert_eq!(
            g.create_itexture_from_name(&mut host, Some(""), None, 0),
            (I3DERR_INVALIDPARAMS, None)
        );

        // First load resolves from maps_list, alpha falls back to Maps\
        let (res, uid1) =
            g.create_itexture_from_name(&mut host, Some("wall.bmp"), Some("wall_a.bmp"), ITC_MIPMAP);
        assert_eq!(res, I3D_OK);
        assert_eq!(uid1, Some(1));
        assert_eq!(host.tex_created.len(), 1);
        assert_eq!(host.tex_created[0].1, "CustomMaps\\wall.bmp");
        assert_eq!(
            host.tex_created[0].2.as_deref(),
            Some("Maps\\wall_a.bmp")
        );
        assert_eq!(host.tex_created[0].3, ITC_MIPMAP | ITC_USE_ALPHA);

        // Case-insensitive cache hit increments refcount without calling texture_create again
        let (res2, uid2) =
            g.create_itexture_from_name(&mut host, Some("WALL.BMP"), Some("WALL_A.BMP"), ITC_MIPMAP);
        assert_eq!(res2, I3D_OK);
        assert_eq!(uid2, Some(1));
        assert_eq!(host.tex_created.len(), 1);
        assert_eq!(g.cached_textures[0].ref_count, 2);

        // ITC_FROM_MEMORY bypasses cache and Maps\ prefix
        let (res3, uid3) =
            g.create_itexture_from_name(&mut host, Some("mem_ptr"), None, ITC_FROM_MEMORY);
        assert_eq!(res3, I3D_OK);
        assert_eq!(uid3, Some(2));
        assert_eq!(host.tex_created[1].1, "mem_ptr");
        assert_eq!(g.uncached_textures.len(), 1);

        // Allocation failure -> OUTOFMEM
        host.alloc_tex_ok = false;
        assert_eq!(
            g.create_itexture_from_name(&mut host, Some("other.bmp"), None, ITC_UNCACHED),
            (I3DERR_OUTOFMEM, None)
        );
        host.alloc_tex_ok = true;

        // tex->Create failure releases newly created texture
        host.tex_create_hr = I3DERR_NOFILE;
        assert_eq!(
            g.create_itexture_from_name(&mut host, Some("missing.bmp"), None, 0),
            (I3DERR_NOFILE, None)
        );
        assert_eq!(host.tex_released, vec![3]);
    }

    // ---- Entry 1: SetAppNameDebug ----

    #[test]
    fn set_app_name_debug_formats_deduplicates_and_caps_buffer() {
        let mut g = IGraphCore::new();
        g.main_hwnd = 42;
        let mut host = MockHost::default();

        g.set_app_name_debug(&mut host, format_args!("Mafia FPS: {}", 60));
        assert_eq!(g.app_name, "Mafia FPS: 60");
        assert_eq!(host.window_texts, vec![(42, "Mafia FPS: 60".to_string())]);

        // Identical title skips SetWindowTextA
        g.set_app_name_debug(&mut host, format_args!("Mafia FPS: {}", 60));
        assert_eq!(host.window_texts.len(), 1);

        // 300-char string capped to 251 bytes (char text[252])
        let long = "X".repeat(300);
        g.set_app_name_debug(&mut host, format_args!("{}", long));
        assert_eq!(g.app_name.len(), APP_NAME_DEBUG_BUF_LEN - 1);
    }

    // ---- Entry 2: ProcessWinMessages ----

    #[test]
    fn process_win_messages_handles_dialogs_chars_arrows_and_sleep() {
        let mut g = IGraphCore::new();
        g.kb_init_flags = KBINIT_WINMESSAGES;
        let mut host = MockHost::default();

        // Key press WM_CHAR goes into key_buffer[1], release (bit 31 set) is ignored
        host.messages.push_back(WinMsg {
            hwnd: 1,
            message: WM_CHAR,
            wparam: u32::from(b'a'),
            lparam: 0,
        });
        host.messages.push_back(WinMsg {
            hwnd: 1,
            message: WM_CHAR,
            wparam: u32::from(b'z'),
            lparam: 0x8000_0000,
        });
        host.messages.push_back(WinMsg {
            hwnd: 1,
            message: WM_KEYDOWN,
            wparam: VK_LEFT,
            lparam: 0,
        });
        g.process_win_messages(&mut host);

        assert_eq!(g.key_buffer[0], 0);
        assert_eq!(g.key_buffer[1], u32::from(b'a'));
        assert_eq!(g.key_buffer[2], 0);
        assert_eq!(g.kb_last_key, DIK_LEFT);
        assert_eq!(g.kb_last_char1, 0);
        assert_eq!(host.translated.len(), 3);
        assert_eq!(host.dispatched.len(), 3);

        // Special characters and unmapped VkKeyScan (-1)
        host.messages.push_back(WinMsg {
            hwnd: 1,
            message: WM_CHAR,
            wparam: 0x1B,
            lparam: 0,
        });
        g.process_win_messages(&mut host);
        assert_eq!(g.kb_last_key, DIK_ESCAPE);
        assert_eq!(g.kb_last_char1, 0x1B);

        host.messages.push_back(WinMsg {
            hwnd: 1,
            message: WM_CHAR,
            wparam: u32::from(b'?'),
            lparam: 0,
        });
        g.process_win_messages(&mut host);
        assert_eq!(g.kb_last_key, 0);
        assert_eq!(g.kb_last_char1, 0);

        // Dialog intercepts TranslateMessage/DispatchMessage
        g.dlg_hwnd_list.push(99);
        host.dialog_handles.insert(99);
        let prev_dispatched = host.dispatched.len();
        host.messages.push_back(WinMsg {
            hwnd: 99,
            message: WM_CHAR,
            wparam: u32::from(b'a'),
            lparam: 0,
        });
        g.process_win_messages(&mut host);
        assert_eq!(host.dispatched.len(), prev_dispatched);
        assert_eq!(g.kb_last_key, 0x1E);

        // Sleeping loops Sleep(1) until host yields
        g.sleeping = true;
        g.disable_sleeping = false;
        host.max_sleep_waits = 2;
        g.process_win_messages(&mut host);
        assert_eq!(host.sleep_calls, vec![1, 1, 1]);
    }

    // ---- Entry 3: Clear ----

    #[test]
    fn clear_filters_flags_and_adds_stencil_from_hwcaps() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();

        // Stencil bit in input flags is ignored without HWCAPS_STENCIL
        g.clear(&mut host, 0x1122_3344, 1.0, D3DCLEAR_TARGET | D3DCLEAR_STENCIL);
        assert_eq!(host.clears[0], (D3DCLEAR_TARGET, 0x1122_3344, 1.0, 0));

        // HWCAPS_STENCIL forces D3DCLEAR_STENCIL even if omitted in input flags
        g.hardware_caps |= HWCAPS_STENCIL;
        g.clear(&mut host, 0, 0.5, D3DCLEAR_ZBUFFER);
        assert_eq!(
            host.clears[1],
            (D3DCLEAR_ZBUFFER | D3DCLEAR_STENCIL, 0, 0.5, 0)
        );
    }

    // ---- Entry 4: ResetRenderProps ----

    #[test]
    fn reset_render_props_applies_state_block_and_restores_defaults() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();
        g.state_block = 55;
        g.curr_cull_state = D3DCULL_NONE;
        g.cull_mode = D3DCULL_CW;
        g.curr_fog_state = 1;
        g.curr_fog_end = 10.0;
        g.curr_alpha_state = ALPHASTATE_BLEND;
        g.curr_blend_state = BLENDSTATE_ADD;
        g.curr_vertex_format = VF_TLVERTEX;

        g.reset_render_props(&mut host);

        assert_eq!(host.state_block_applied, vec![55]);
        assert_eq!(g.curr_cull_state, D3DCULL_CCW);
        assert_eq!(g.cull_mode, D3DCULL_CCW);
        assert_eq!(g.curr_fog_state, 0);
        assert_eq!(g.curr_fog_end, 300.0);
        assert_eq!(g.curr_fog_color, 0xffff_ffff);
        assert_eq!(g.curr_clip_state, 1);
        assert_eq!(g.curr_alpha_state, ALPHASTATE_NONE);
        assert_eq!(g.curr_blend_state, BLENDSTATE_ALPHA);
        assert_eq!(g.curr_color_op, D3DTOP_MODULATE);
        assert_eq!(g.curr_alpha_op, D3DTOP_MODULATE);
        assert_eq!(g.curr_color_op1, D3DTOP_DISABLE);
        assert_eq!(g.curr_color_op2, D3DTOP_DISABLE);
        assert_eq!(g.curr_z_bias, 0);
        assert_eq!(g.curr_z_compare, ZFUNC_LESSEQUAL);
        assert_eq!(g.curr_address_u, D3DTADDRESS_WRAP);
        assert_eq!(g.curr_address_v, D3DTADDRESS_WRAP);
        assert_eq!(g.curr_vertex_format, VF_LVERTEX);
    }

    // ---- Entries 5 & 6: SetState & GetState ----

    #[test]
    fn set_state_and_get_state_cover_all_dx_states_and_vc6_quirks() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();

        // Alpha states
        g.set_state(&mut host, DxState::Alpha, ALPHASTATE_BLEND);
        assert_eq!(g.get_state(&host, DxState::Alpha), ALPHASTATE_BLEND);
        assert_eq!(host.d3d_get_render_state(D3DRS_ALPHAREF), 1);

        let before = host.render_state_log.len();
        g.set_state(&mut host, DxState::Alpha, ALPHASTATE_BLEND); // deduplicated
        assert_eq!(host.render_state_log.len(), before);

        g.set_state(&mut host, DxState::AlphaRef, 0x77);
        assert_eq!(g.get_state(&host, DxState::AlphaRef), 0x77);
        g.set_state(&mut host, DxState::Alpha, ALPHASTATE_TEST);
        assert_eq!(host.d3d_get_render_state(D3DRS_ALPHAREF), 0x77);
        g.set_state(&mut host, DxState::Alpha, ALPHASTATE_BLEND_ALL);
        assert_eq!(host.d3d_get_render_state(D3DRS_ALPHAREF), 0);

        // Blend states
        g.set_state(&mut host, DxState::Blend, BLENDSTATE_MODULATE2X);
        assert_eq!(g.get_state(&host, DxState::Blend), BLENDSTATE_MODULATE2X);
        assert_eq!(host.d3d_get_render_state(D3DRS_SRCBLEND), D3DBLEND_DESTCOLOR);
        assert_eq!(host.d3d_get_render_state(D3DRS_DESTBLEND), D3DBLEND_SRCCOLOR);

        // Clipping: exact `value == 1` check
        g.set_state(&mut host, DxState::Clipping, 2);
        assert_eq!(g.get_state(&host, DxState::Clipping), 2);
        assert_eq!(host.d3d_get_render_state(D3DRS_CLIPPING), 0);

        // Cull: D3DCULL_CCW maps through m_CullMode (mirror flip support)
        g.cull_mode = D3DCULL_CW;
        g.set_state(&mut host, DxState::Cull, D3DCULL_NONE);
        assert_eq!(host.d3d_get_render_state(D3DRS_CULLMODE), D3DCULL_NONE);
        g.set_state(&mut host, DxState::Cull, D3DCULL_CCW);
        assert_eq!(host.d3d_get_render_state(D3DRS_CULLMODE), D3DCULL_CW);

        // ColorOp / ColorOp1 / ColorOp2 / AlphaOp / ZBias
        g.set_state(&mut host, DxState::ColorOp, D3DTOP_MODULATE2X);
        g.set_state(&mut host, DxState::ColorOp1, D3DTOP_MODULATE);
        g.set_state(&mut host, DxState::ColorOp2, D3DTOP_MODULATE);
        g.set_state(&mut host, DxState::AlphaOp, D3DTOP_DISABLE);
        g.set_state(&mut host, DxState::ZBias, 4);
        assert_eq!(g.get_state(&host, DxState::ColorOp), D3DTOP_MODULATE2X);
        assert_eq!(g.get_state(&host, DxState::ColorOp1), D3DTOP_MODULATE);
        assert_eq!(g.get_state(&host, DxState::ColorOp2), D3DTOP_MODULATE);
        assert_eq!(g.get_state(&host, DxState::AlphaOp), D3DTOP_DISABLE);
        assert_eq!(g.get_state(&host, DxState::ZBias), 4);

        // AddressU / AddressV VC6 quirks
        g.set_state(&mut host, DxState::AddressU, D3DTADDRESS_CLAMP);
        host.tss_log.clear();
        g.set_state(&mut host, DxState::AddressV, D3DTADDRESS_CLAMP);
        // Retail quirk: AddressV writes D3DTSS_ADDRESSU!
        assert_eq!(host.tss_log, vec![(0, D3DTSS_ADDRESSU, D3DTADDRESS_CLAMP)]);
        g.curr_address_u = D3DTADDRESS_WRAP;
        // Retail quirk: GetState(AddressV) returns m_CurrAddressU!
        assert_eq!(g.get_state(&host, DxState::AddressV), D3DTADDRESS_WRAP);

        // ZFunc, ZWrite, ZEnable, Clamp, Fog
        g.set_state(&mut host, DxState::ZFunc, ZFUNC_ALWAYS);
        assert_eq!(host.d3d_get_render_state(D3DRS_ZFUNC), D3DCMP_ALWAYS);
        assert_eq!(g.get_state(&host, DxState::ZFunc), ZFUNC_ALWAYS);

        g.set_state(&mut host, DxState::ZWrite, 0);
        assert_eq!(g.get_state(&host, DxState::ZWrite), 0);

        g.z_buffer_enable = D3DZB_USEW;
        g.set_state(&mut host, DxState::ZEnable, 1);
        assert_eq!(g.get_state(&host, DxState::ZEnable), D3DZB_USEW);
        g.set_state(&mut host, DxState::ZEnable, 0);
        assert_eq!(g.get_state(&host, DxState::ZEnable), D3DZB_FALSE);

        host.tss_log.clear();
        g.set_state(&mut host, DxState::Clamp, 1);
        assert_eq!(
            host.tss_log,
            vec![
                (0, D3DTSS_ADDRESSU, D3DTADDRESS_CLAMP),
                (0, D3DTSS_ADDRESSV, D3DTADDRESS_CLAMP)
            ]
        );
        assert_eq!(g.get_state(&host, DxState::Clamp), u32::MAX);

        g.set_state(&mut host, DxState::Fog, 1);
        assert_eq!(g.get_state(&host, DxState::Fog), 1);
        assert_eq!(host.d3d_get_render_state(D3DRS_FOGENABLE), 1);
    }

    // ---- Entries 7, 8, 9: SetWorldMatrix, BeginScene, EndScene ----

    #[test]
    fn world_matrix_and_scene_lifecycle() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();
        let mat = Matrix4x4 {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [10.0, 20.0, 30.0, 1.0],
            ],
        };
        g.set_world_matrix(&mut host, &mat);
        assert_eq!(host.world_matrices, vec![mat]);

        // BeginScene is guarded by m_SceneBegun
        g.begin_scene(&mut host);
        g.begin_scene(&mut host);
        assert!(g.scene_begun);
        assert_eq!(host.begin_scene_calls, 1);

        // EndScene is unconditional
        g.end_scene(&mut host);
        g.end_scene(&mut host);
        assert!(!g.scene_begun);
        assert_eq!(host.end_scene_calls, 2);
    }

    // ---- Entry 10: Present ----

    #[test]
    fn present_fps_overlay_render_thread_and_device_lost_recovery() {
        let mut g = IGraphCore::new();
        g.d3d_device_created = true;
        g.init_desc.flags = IGRAPH_RENDER_THREAD;
        g.show_fps = true;
        g.fps_timer = 1000;
        g.fps_counter = 59;
        let mut host = MockHost::default();

        // First timeGetTime -> 2000 (>= 1000 elapsed), second -> 2005
        host.time_ticks.push_back(2000);
        host.time_ticks.push_back(2005);
        // Simulate DEVICELOST -> test coop returns DEVICELOST once, then DEVICENOTRESET -> Reset fails once, then succeeds
        host.present_results.push_back(D3DERR_DEVICELOST);
        host.coop_results.push_back(D3DERR_DEVICELOST);
        host.coop_results.push_back(D3DERR_DEVICENOTRESET);
        host.reset_results.push_back(I3DERR_GENERIC);
        host.coop_results.push_back(D3DERR_DEVICENOTRESET);
        host.reset_results.push_back(I3D_OK);

        g.present(&mut host);

        assert_eq!(host.terminated_buffs_updates, 1);
        assert_eq!(g.fps_result, 60);
        assert_eq!(g.fps_counter, 0);
        assert_eq!(g.fps_timer, 2005);
        assert_eq!(host.text_2d_draws.len(), 1);
        assert_eq!(host.text_2d_draws[0].2, "60");
        assert_eq!(g.frame_counter, 2);
        assert_eq!(host.crit_enter, 1);
        assert_eq!(host.crit_leave, 1);
        assert_eq!(host.managed_restored, vec![IGRAPH_RENDER_THREAD]);
        assert_eq!(host.vb_free_vram_calls, 2);
        assert_eq!(host.ib_free_vram_calls, 2);
        assert_eq!(host.i3d_rs_calls.len(), RS_LAST);
        assert!(host.logs.iter().any(|l| l == "DEVICE LOST - 0"));
        assert!(host.logs.iter().any(|l| l == "DEVICE LOST - 1"));
        assert!(host.logs.iter().any(|l| l == "DEVICE LOST - 2"));
    }

    // ---- Entry 11: DrawPrimitiveList ----

    #[test]
    fn draw_primitive_list_handles_types_streams_zero_and_errors() {
        let mut g = IGraphCore::new();
        g.lvertex_vs = 77;
        let mut host = MockHost::default();
        let data = [0u8; 96];

        // 0 prims -> immediate OK without draw call
        assert_eq!(
            g.draw_primitive_list(&mut host, PrimitiveType::TriangleList as u32, 0, &data, 0),
            I3D_OK
        );
        assert!(host.draw_up_calls.is_empty());

        // Invalid prim type / invalid stream -> INVALIDPARAMS
        assert_eq!(
            g.draw_primitive_list(&mut host, 99, 1, &data, 0),
            I3DERR_INVALIDPARAMS
        );
        assert_eq!(
            g.draw_primitive_list(&mut host, PrimitiveType::PointSprite as u32, 1, &data, 99),
            I3DERR_INVALIDPARAMS
        );

        // TLVERTEX switches shader to D3DFVF_TLVERTEX with 32-byte stride
        assert_eq!(
            g.draw_primitive_list(
                &mut host,
                PrimitiveType::TriangleFan as u32,
                2,
                &data,
                Ls3dStreamType::TlVertex as u32,
            ),
            I3D_OK
        );
        assert_eq!(host.bound_shaders, vec![D3DFVF_TLVERTEX]);
        assert_eq!(host.draw_up_calls[0], (D3DPT_TRIANGLEFAN, 2, 96, TLVERTEX_STRIDE));

        // LVERTEX switches back to m_LVertexVS with 24-byte stride; PointSprite maps to POINTLIST
        assert_eq!(
            g.draw_primitive_list(
                &mut host,
                PrimitiveType::PointSprite as u32,
                3,
                &data,
                Ls3dStreamType::LVertex as u32,
            ),
            I3D_OK
        );
        assert_eq!(host.bound_shaders, vec![D3DFVF_TLVERTEX, 77]);
        assert_eq!(host.draw_up_calls[1], (D3DPT_POINTLIST, 3, 96, LVERTEX_STRIDE));

        // D3D failure -> I3DERR_GENERIC
        host.draw_up_hr = I3DERR_GENERIC;
        assert_eq!(
            g.draw_primitive_list(
                &mut host,
                PrimitiveType::LineStrip as u32,
                1,
                &data,
                Ls3dStreamType::LVertex as u32,
            ),
            I3DERR_GENERIC
        );
    }

    // ---- Entries 12 & 13: SetViewPort & GetViewPort ----

    #[test]
    fn set_and_get_viewport() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();
        let vp = Ls3dViewport {
            x: 10,
            y: 20,
            width: 640,
            height: 480,
            min_z: 0.0,
            max_z: 1.0,
        };
        assert_eq!(g.set_view_port(&mut host, &vp), I3D_OK);
        assert_eq!(*g.get_view_port(), vp);
        assert_eq!(host.last_viewport, Some(vp));

        host.viewport_hr = -1;
        assert_eq!(g.set_view_port(&mut host, &vp), I3DERR_GENERIC);
    }

    // ---- Entries 14..21: Init, IsInit, GetResInitDesc, Close, Scrn_sx, Scrn_sy, BPP, GetD3DFormat ----

    #[test]
    fn init_fullscreen_and_accessors_and_close() {
        let mut g = IGraphCore::new();

        // Missing DX 8.1 -> UNSUPPORTED
        let mut host = MockHost {
            has_dx81: false,
            ..Default::default()
        };
        assert_eq!(g.init(&mut host, None), I3DERR_UNSUPPORTED);
        assert!(!g.is_init());
        host.has_dx81 = true;

        // Null desc -> INVALIDPARAMS
        assert_eq!(g.init(&mut host, None), I3DERR_INVALIDPARAMS);

        // Fullscreen 800x600x32 with HWTL, FSAA2, TripleBuffer, VSync, RenderThread, Log
        let desc = IGraphInitDesc {
            hinstance: 0x1000,
            adapter: 0,
            x: 50,
            y: 60,
            width: 800,
            height: 600,
            child_rect: WinRect {
                left: 1,
                top: 2,
                right: 300,
                bottom: 200,
            },
            bpp: 32,
            refresh_rate: 75,
            flags: IGRAPH_FULLSCREEN
                | IGRAPH_TRIPLE_BUFFER
                | IGRAPH_HWTL
                | IGRAPH_VSYNC
                | IGRAPH_FSAA2
                | IGRAPH_LOG
                | IGRAPH_CHILD_WINDOW
                | IGRAPH_MENU
                | IGRAPH_RENDER_THREAD,
            menu: 99,
        };

        assert_eq!(g.init(&mut host, Some(&desc)), I3D_OK);
        assert!(g.is_init());

        // Fullscreen clears CHILD_WINDOW, MENU, x, y, child_rect
        let res_desc = g.get_res_init_desc();
        assert_eq!(res_desc.x, 0);
        assert_eq!(res_desc.y, 0);
        assert_eq!(res_desc.flags & (IGRAPH_CHILD_WINDOW | IGRAPH_MENU), 0);
        assert_eq!(res_desc.menu, 0);

        assert_eq!(g.scrn_sx(), 800);
        assert_eq!(g.scrn_sy(), 600);
        assert_eq!(g.bpp(), 32);
        assert_eq!(g.get_d3d_format(), D3DFMT_X8R8G8B8);
        assert_eq!(g.d3d_present_params.back_buffer_count, 2);
        assert_eq!(
            g.d3d_present_params.fullscreen_presentation_interval,
            D3DPRESENT_INTERVAL_ONE
        );
        assert_eq!(g.d3d_present_params.swap_effect, D3DSWAPEFFECT_DISCARD);
        assert_eq!(
            g.d3d_present_params.multi_sample_type,
            D3DMULTISAMPLE_2_SAMPLES
        );
        assert_eq!(g.d3d_present_params.auto_depth_stencil_format, D3DFMT_D32);
        assert_ne!(g.hardware_caps & HWCAPS_HWTL, 0);
        assert_ne!(g.hardware_caps & HWCAPS_SINGLEPASS, 0);
        assert_ne!(g.hardware_caps & HWCAPS_DXT, 0);
        assert_ne!(g.hardware_caps & HWCAPS_GAMMA, 0);
        assert_eq!(g.hardware_caps & HWCAPS_GAMMA8, 0);
        assert_eq!(g.modulate_2x, D3DTOP_MODULATE2X);
        assert_eq!(host.render_thread_created, 1);
        // Two initial Clear+Present passes
        assert_eq!(host.clears.len(), 2);

        // Add unreleased textures to verify Close logs & releases them
        let _ = g.create_itexture_from_name(&mut host, Some("a.bmp"), None, 0);
        let _ = g.create_itexture_from_name(&mut host, Some("b.bmp"), None, ITC_UNCACHED);
        g.di_keyboard_created = true;
        g.di_mouse_created = true;

        g.close(&mut host);
        assert!(!g.is_init());
        assert!(g.cached_textures.is_empty());
        assert!(g.uncached_textures.is_empty());
        assert_eq!(g.get_d3d_format(), D3DFMT_UNKNOWN);
        assert_eq!(g.hardware_caps, 0);
        assert_eq!(g.problem_flags, 0);
        assert_eq!(host.render_thread_waited, 1);
        assert_eq!(host.render_thread_terminated, 1);
        assert_eq!(host.managed_released, 2);
        assert_eq!(host.di8_releases, 1);
        assert_eq!(host.d3d_device_releases, 1);
        assert_eq!(host.d3d8_releases, 1);
        assert_eq!(host.co_uninit_calls, 1);
        assert_eq!(host.kb_closed, 1);
        assert_eq!(host.mouse_closed, 1);
        assert_eq!(host.vb_freed, 1);
        assert_eq!(host.ib_freed, 1);
        assert_eq!(host.vb_free_all_calls, 2);
        assert_eq!(host.ib_free_all_calls, 2);
        assert_eq!(host.clip_cursor_clears, 2);
        assert!(!host.state_block_deleted.is_empty());
    }

    #[test]
    fn init_windowed_child_window_vendor_workarounds_and_gamma8() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();

        // Simulate ATI card with 8-bit gamma ramp and 16-bit desktop mode + stencil depth
        host.adapter_id.vendor_id = VENDOR_ATI;
        host.current_mode.format = D3DFMT_R5G6B5;
        host.supported_depth_formats.clear();
        host.supported_depth_formats.insert(D3DFMT_D15S1);
        host.swap_buttons = true;
        let ramp8: [u16; 256] = std::array::from_fn(|i| i as u16);
        host.gamma_ramp = Ls3dGammaRamp {
            red: ramp8,
            green: ramp8,
            blue: ramp8,
        };
        // Single-texture card forces MULTIPASS and disables HWTL conflict
        host.caps.max_simultaneous_textures = 1;

        let desc = IGraphInitDesc {
            hinstance: 1,
            adapter: 0,
            x: 100,
            y: 100,
            width: 640,
            height: 480,
            child_rect: WinRect {
                left: 10,
                top: 20,
                right: 320,
                bottom: 240,
            },
            bpp: 32, // overwritten to 16 from windowed desktop R5G6B5
            refresh_rate: 0,
            flags: IGRAPH_MENU | IGRAPH_CHILD_WINDOW | IGRAPH_HWTL | IGRAPH_FSAA4,
            menu: 0,
        };

        assert_eq!(g.init(&mut host, Some(&desc)), I3D_OK);
        assert!(g.is_init());
        assert_eq!(g.scrn_sx(), 320);
        assert_eq!(g.scrn_sy(), 240);
        assert_eq!(g.bpp(), 16);
        assert_eq!(g.get_d3d_format(), D3DFMT_R5G6B5);
        assert_eq!(g.d3d_present_params.h_device_window, g.child_hwnd);
        assert_eq!(g.get_res_init_desc().menu, 0x5555);
        assert!(g.left_handed_mouse);
        assert_ne!(g.problem_flags & PROBLEM_CLIP_ALWAYS, 0);
        assert_ne!(g.problem_flags & PROBLEM_ZBIAS_SCALE, 0);
        assert_ne!(g.problem_flags & PROBLEM_NO_DXT, 0);
        assert_eq!(g.hardware_caps & HWCAPS_HWTL, 0); // forced off due to multipass
        assert_ne!(g.hardware_caps & HWCAPS_STENCIL, 0);
        assert_ne!(g.hardware_caps & HWCAPS_GAMMA8, 0);
        assert_eq!(g.modulate_2x, D3DTOP_MODULATE);
        assert_eq!(g.float_128, 255.0);
        // FSAA4 was unsupported -> cleared from flags
        assert_eq!(g.get_res_init_desc().flags & IGRAPH_FSAA4, 0);
        assert_eq!(g.d3d_present_params.swap_effect, D3DSWAPEFFECT_FLIP);
        assert_eq!(host.created_windows.len(), 2);
    }

    #[test]
    fn init_reports_bad_texture_format_when_16bit_unavailable() {
        let mut g = IGraphCore::new();
        let mut host = MockHost::default();
        host.supported_texture_formats.remove(&D3DFMT_R5G6B5);
        host.supported_texture_formats.remove(&D3DFMT_X1R5G5B5);
        host.supported_texture_formats.remove(&D3DFMT_A1R5G5B5);

        let desc = IGraphInitDesc {
            width: 640,
            height: 480,
            bpp: 32,
            ..IGraphInitDesc::default()
        };
        assert_eq!(g.init(&mut host, Some(&desc)), I3DERR_BADTEXTUREFORMAT);
        assert!(!g.is_init());
    }
}
