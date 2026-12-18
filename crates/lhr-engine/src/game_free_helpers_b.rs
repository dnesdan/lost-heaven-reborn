#![forbid(unsafe_code)]
//! Game.exe Free Functions Part B (`Game.exe`) - 43 functions ported from `mafia-re`.
//!
//! Reference sources:
//! - `game/ui/racing.cpp` (`PrusecikUsecek`)
//! - `game/RamCompress.cpp` (`Compress`)
//! - `game/vehicles/VE_BreakageGlass.cpp` (`PrepareGlassSingleObject`)
//! - `game/Winstuff.cpp` (`MsgBox`, `LoadResString`, `SetWindowIcon`, `FindGameFile`, `WaitForCD`, `CheckCD`)
//! - `game/actors/C_player.cpp` (`cbAlpha`, `cbDelAlpha`)
//! - `game/mission/game.cpp` (`_explosion`, `NewFrameActor`)
//! - `game/Main.cpp` (`SetWBuffer`, `InitJoy`, `CloseJoy`, `InternMissionInit`, `main`, `InitSystem`, `InitErrorMessageBox`, `CloseSystem`)
//! - `game/g_lines.cpp` (`AddLine`, `DrawLines`, `ClearLines`)
//! - `game/ui/g_menu.cpp` (`Line`, `Rectangle`, `RectangleFilled`, `RectangleProgress`, `RectangleBB`, `Triangle`, `SetViewport`)
//! - `game/ui/g_dabing.cpp` (`DabingSetModel`, `DabingInvalidate`, `DabingLinkTargets`, `DabingStop`, `DabingUpdateFrames`, `DabingPauseSounds`, `DabingCutscene`, `DabingCutsceneMorph`)
//! - `game/ui/g_loadsave.cpp` (`RenderOneCredit`, `ParseCredits`)
//! - `game/g_material.cpp` (`LoadMaterialsFromBin`, `UnloadMaterials`)

use std::collections::{BTreeMap, HashMap};
use std::ops::{Add, Sub};

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

/// Engine zero threshold (`ls3df/ls3df.h`).
pub const MRG_ZERO: f32 = 1e-8;
/// Engine version checked by `TEV` (`ls3df/ls3df.h`).
pub const ENGINE_VERSION: u32 = 395;

// RamCompress constants (`game/RamCompress.cpp`)
pub const COMPRESS_MAGIC: u32 = 0x504d_4f43; // "COMP"
pub const COMPRESS_MAX_RUN: usize = 0xff;
pub const COMPRESS_HEADER_SIZE: usize = 13;
/// Defensive upper cap (64 MiB) for decompressed buffer allocation.
pub const MAX_COMPRESS_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

// Message box style/result constants (`game/Winstuff.h` + Win32)
pub const MSGBOX_OK: i32 = 0;
pub const MSGBOX_YESNO: i32 = 1;
pub const MSGBOX_YESNOCANCEL: i32 = 2;
pub const MSGBOX_RETRYCANCEL: i32 = 3;
pub const MSGBOX_OKCANCEL: i32 = 4;

pub const MSGBOX_RETURN_NO: i32 = 0;
pub const MSGBOX_RETURN_YES: i32 = 1;
pub const MSGBOX_RETURN_CANCEL: i32 = 2;

pub const MB_OK: u32 = 0x0000_0000;
pub const MB_OKCANCEL: u32 = 0x0000_0001;
pub const MB_YESNOCANCEL: u32 = 0x0000_0003;
pub const MB_YESNO: u32 = 0x0000_0004;
pub const MB_RETRYCANCEL: u32 = 0x0000_0005;
pub const MB_ICONERROR: u32 = 0x0000_0010;

pub const IDCANCEL: i32 = 2;
pub const IDRETRY: i32 = 4;
pub const IDYES: i32 = 6;
pub const IDNO: i32 = 7;

pub const IDI_MAFIA: u32 = 1;
pub const IDS_APP_TITLE: u32 = 3;
pub const GCL_HICON: i32 = -14;

// Frame and visual type codes (`ls3df/I3D/I3d_common.h`)
pub const FRAME_NULL: u32 = 0;
pub const FRAME_VISUAL: u32 = 1;
pub const FRAME_LIGHT: u32 = 2;
pub const FRAME_CAMERA: u32 = 3;
pub const FRAME_SOUND: u32 = 4;
pub const FRAME_SECTOR: u32 = 5;
pub const FRAME_DUMMY: u32 = 6;
pub const FRAME_MODEL: u32 = 9;
pub const FRAME_JOINT: u32 = 10;

pub const I3D_VISUAL_OBJECT: u32 = 0x5f4a_424f; // "OBJ_"
pub const I3D_VISUAL_MORPH: u32 = 0x4850_524d; // "MRPH"
pub const I3D_VISUAL_SINGLEMORPH: u32 = 0x524d_4d53; // "SMMR"

pub const MESHF_ENVMAP: u32 = 0x8;

// Actor types & flags (`game/actors/C_actor.h`)
pub const ACTOR_ACTOR: i32 = 1;
pub const ACTOR_PLAYER: i32 = 2;
pub const ACTOR_HUMAN: i32 = 3;
pub const ACTOR_CAR: i32 = 4;
pub const ACTOR_UNKNOWN_7: i32 = 7;
pub const ACTOR_ENTITY: i32 = 0x1b;
pub const ACTOR_NUMBER_CARRIED: u32 = 0x8000_0000;
pub const HIT_EXPLOSION: i32 = 2;
pub const HUMAN_COLLS_ALL: u32 = 0xffff_ffff;

// Render states (`ls3df/I3D/I3d_common.h`)
pub const RS_MIPMAP: u32 = 2;
pub const RS_USEZB: u32 = 3;
pub const RS_WBUFFER: u32 = 4;
pub const RS_LOADMIPMAP: u32 = 13;
pub const RS_TEXTURETRUECOLOR: u32 = 17;
pub const RS_FOG: u32 = 19;
pub const RS_TEXTURELOWDETAIL: u32 = 21;
pub const RS_TEXTURECOMPRESS: u32 = 25;
pub const RS_LMTRUECOLOR: u32 = 34;
pub const RS_USE_OCCLUSION: u32 = 39;
pub const RS_USESHADOWS: u32 = 43;
pub const RS_UNKNOWN_44: u32 = 44;
pub const RS_UNKNOWN_45: u32 = 45;
pub const RS_UNKNOWN_46: u32 = 46;
pub const RS_UNKNOWN_47: u32 = 47;
pub const RS_FAST_FIND: u32 = 49;
pub const RS_ZBIAS_PROJECTOR: u32 = 54;
pub const RS_ZBIAS_SHADOW: u32 = 55;

pub const D3DTEXF_LINEAR: i32 = 2;
pub const DXS_ALPHAREF: u32 = 11;
pub const D3DCLEAR_TARGET: u32 = 0x1;
pub const D3DCLEAR_ZBUFFER: u32 = 0x2;
pub const KBINIT_EXCLUSIVE: u32 = 0x1;
pub const MOUSEMODE_EXCLUSIVE: i32 = 1;
pub const SCN_CALLBACK_POST_SCENE: u32 = 0;
pub const SCN_CALLBACK_POST_RENDER: u32 = 1;

// IGraph init flags (`ls3df/IGraph/IGraph.h`)
pub const IGRAPH_FULLSCREEN: u32 = 0x2;
pub const IGRAPH_TRIPLE_BUFFER: u32 = 0x4;
pub const IGRAPH_HWTL: u32 = 0x10;
pub const IGRAPH_SLEEP: u32 = 0x20;
pub const IGRAPH_CHILD_WINDOW: u32 = 0x80;
pub const IGRAPH_VSYNC: u32 = 0x100;
pub const IGRAPH_FSAA2: u32 = 0x1000;
pub const IGRAPH_FSAA4: u32 = 0x2000;
pub const IGRAPH_MULTIPASS: u32 = 0x4000;
pub const IGRAPH_CLIP_ALWAYS: u32 = 0x8000;
pub const IGRAPH_NO_DEBUG_KEYS: u32 = 0x1_0000;

pub const D3DMULTISAMPLE_2_SAMPLES: i8 = 2;
pub const D3DMULTISAMPLE_4_SAMPLES: i8 = 4;

// ISound init flags & sound types (`ls3df/ISound/ISound.h`, `common/settings.h`)
pub const SOUND_TYPE_HEADPHONES: i8 = 0;
pub const SOUND_TYPE_STEREO: i8 = 1;
pub const SOUND_TYPE_QUAD: i8 = 2;
pub const SOUND_TYPE_SURROUND: i8 = 3;

pub const ISNDINIT_VERBOSE: u32 = 0x2;
pub const ISNDINIT_NOEAX: u32 = 0x10;
pub const ISNDINIT_NOHWCHANNELS: u32 = 0x20;
pub const ISNDINIT_HEADPHONES: u32 = 0x400;
pub const ISNDINIT_STEREO: u32 = 0x800;
pub const ISNDINIT_QUAD: u32 = 0x1000;
pub const ISNDINIT_SURROUND: u32 = 0x2000;

// LS3D_RESULT codes (`ls3df/ls3df.h`)
pub const I3D_OK: u32 = 0;
pub const I3DERR_NOFILE: u32 = 0x8000_0001;
pub const I3DERR_OUTOFMEM: u32 = 0x8000_0002;
pub const I3DERR_BADTEXTUREFORMAT: u32 = 0x8000_0003;
pub const I3DERR_BADTEXTURE: u32 = 0x8000_0004;
pub const I3DERR_GENERIC: u32 = 0x8000_0005;
pub const I3DERR_OBJECTNOTFOUND: u32 = 0x8000_0006;
pub const I3DERR_INVALIDPARAMS: u32 = 0x8000_0007;
pub const I3DERR_NOTLOADED: u32 = 0x8000_0008;
pub const I3DERR_NOTINITIALIZED: u32 = 0x8000_0009;
pub const I3DERR_FILECORRUPTED: u32 = 0x8000_000a;
pub const I3DERR_NOFILE1: u32 = 0x8000_000b;
pub const I3DERR_CYCLICLINK: u32 = 0x8000_000c;
pub const I3DERR_CANCELED: u32 = 0x8000_000d;
pub const I3DERR_UNSUPPORTED: u32 = 0x8000_000e;
pub const I3DERR_NO3DHARDWARE: u32 = 0x8000_000f;
pub const I3DERR_BUFFERLOST: u32 = 0x8000_0010;
pub const I3DERR_USERBREAK: u32 = 0x8000_0011;
pub const I3DERR_FILESYSTEM: u32 = 0x8000_0012;
pub const I3DERR_BADVERSION: u32 = 0x8000_0013;
pub const I3DERR_BADTIMESTAMP: u32 = 0x8000_0014;
pub const I3DERR_LIMITEXCEEDED: u32 = 0x8000_0015;

// Joystick constants (`ijoy/ijoy.h`)
pub const JOY_Y: u32 = 1;
pub const JOY_AXIS_INVERT: u32 = 2;
pub const JOY_BACKGROUND: u32 = 1;
pub const JOY_FF_RESET: u32 = 3;
pub const JOY_FF_SET_ACTUATORS_OFF: u32 = 4;
pub const JOY_FF_SET_ACTUATORS_ON: u32 = 5;
pub const JOY_FF_STOP_ALL: u32 = 6;

// Main menu result codes (`game/ui/g_m_func.h`)
pub const MAINMENU_TUTORIAL: i32 = 0x11;
pub const MAINMENU_NEW_GAME: i32 = 0x12;
pub const MAINMENU_LOAD_GAME: i32 = 0x13;
pub const MAINMENU_RACING: i32 = 0x15;
pub const MAINMENU_INTRO: i32 = 0x16;
pub const MAINMENU_CREDITS: i32 = 0x17;
pub const MAINMENU_QUIT: i32 = 0x18;
pub const MAINMENU_CARCYCLOPEDIA: i32 = 0x19;
pub const MAINMENU_PROFILE_CHANGE: i32 = 0x1a;
pub const MAINMENU_EXTREME: i32 = 0x1b;
pub const MAINMENU_FREEITALY: i32 = 0x1c;
pub const MAINMENU_FREERIDE: i32 = 0x1d;
pub const MAINMENU_FREERIDENOC: i32 = 0x1e;
pub const MAINMENU_FREEKRAJINA: i32 = 0x1f;
pub const MAINMENU_FREEKRAJINANOC: i32 = 0x20;

// Indicator flags (`game/ui/g_indicators.h`)
pub const INDF_TACHOMETR: u32 = 0x2;
pub const INDF_CROSSHAIR: u32 = 0x20;
pub const INDF_SPEED_LIMITER: u32 = 0x100;
pub const INDF_MAP: u32 = 0x2000;
pub const INDF_RADAR: u32 = 0x8_0000;

pub const OUTTEXT_CENTER: u32 = 0x2;
pub const OUTTEXT_RIGHT: u32 = 0x4;

// Archive table & keys (`game/Main.cpp`)
pub const NUM_ARCHIVES: usize = 14;
pub const ARCHIVE_B8: usize = 1;
pub const ARCHIVE_A1: usize = 5;

pub const DTA_NAMES: [&str; NUM_ARCHIVES] = [
    "a8.dta", "b8.dta", "a2.dta", "a6.dta", "a0.dta", "a1.dta", "a3.dta", "ac.dta", "a4.dta",
    "aa.dta", "a5.dta", "a7.dta", "a9.dta", "ab.dta",
];

pub const ARCHIVE_KEYS: [u64; NUM_ARCHIVES] = [
    0xec45_d8ce_6a63_fa71, // a8
    0xb60f_823f_79e2_1cdb, // b8
    0xb639_9e19_1417_d340, // a2
    0x5055_da68_728e_2db9, // a6
    0xec48_fe17_7f3d_9b74, // a0
    0x0900_210e_e737_5f59, // a1
    0x771f_3888_a94b_8d3c, // a3
    0x771f_3888_a94b_8d3c, // ac
    0x771f_3888_a94b_8d3c, // a4
    0x67da_216e_d4ad_90c6, // aa
    0xea34_0420_4f4b_b0c6, // a5
    0xe266_fe62_f4f0_3a72, // a7
    0x5b76_3446_959d_1117, // a9
    0xec48_fe17_7f3d_9b74, // ab
];

// Debug lines constants (`game/g_lines.h`)
pub const MAX_LINES: usize = 10_000;

// Primitive / stream constants (`ls3df/IGraph/IGraph.h`)
pub const PT_LINELIST: u32 = 1;
pub const PT_LINESTRIP: u32 = 2;
pub const PT_TRIANGLELIST: u32 = 3;
pub const PT_TRIANGLESTRIP: u32 = 5;
pub const LS3D_STREAM_LVERTEX: u32 = 0;
pub const LS3D_STREAM_TLVERTEX: u32 = 1;

// Menu drawing constants (`game/ui/g_menu.h`)
pub const BEVEL_RAISED: u32 = 0x0;
pub const BEVEL_OUTER_SUNK: u32 = 0x1;
pub const BEVEL_INNER_SUNK: u32 = 0x2;
pub const BEVEL_COLOR_DARK: u32 = 0xaf00_0000;
pub const BEVEL_COLOR_LIGHT: u32 = 0x3fff_ffff;

pub const TRIANGLE_UP: u32 = 0;
pub const TRIANGLE_DOWN: u32 = 1;
pub const TRIANGLE_RIGHT: u32 = 2;
pub const TRIANGLE_LEFT: u32 = 3;

// Dubbing constants (`game/ui/g_dabing.h`)
pub const NUM_DABING_CHANELS: usize = 16;
pub const DABING_STATE_FREE: i32 = 0;
pub const DABING_STATE_READY: i32 = 1;
pub const DABING_STATE_SPEAKING: i32 = 2;
pub const DABING_STATE_FADING: i32 = 3;
pub const DABING_STATE_SUBTITLE: i32 = 4;
pub const DABING_STATE_SCENE_SOUND: i32 = 5;
pub const DABING_KIND_CUTSCENE: u32 = 3;
pub const DABING_TARGET_E: u32 = 0x1;
pub const DABING_TARGET_N: u32 = 0x2;
pub const DABING_CUTSCENE_NONE: u32 = 0;
pub const DABING_CUTSCENE_SPEAKER: u32 = 1;
pub const DABING_CUTSCENE_TARGETS: u32 = 0xffff_ffff;
pub const DABING_CUTSCENE_TARGET_N: u32 = 0xffff_fffe;
pub const DABING_CUTSCENE_TARGET_E: u32 = 0xffff_fffd;

// Credits constants (`game/ui/g_loadsave.cpp`)
pub const CREDIT_HEADING: u32 = b'A' as u32;
pub const CREDIT_ROLE: u32 = b'B' as u32;
pub const CREDIT_TITLE_NAME: u32 = b'C' as u32;
pub const CREDIT_TITLE_BESIDE: u32 = b'D' as u32;
pub const CREDIT_TWO_NAMES: u32 = b'E' as u32;
pub const CREDIT_TITLE: u32 = b'F' as u32;
pub const CREDIT_NAME: u32 = b'G' as u32;
pub const CREDIT_HEADING_LINE: u32 = b'H' as u32;

// Material table record sizes (`game/g_material.h`)
pub const ITEM_DEF_SIZE: usize = 0xbc;
pub const MATERIAL_DEF_SIZE: usize = 0x170;
pub const PARTICLE_DEF_SIZE: usize = 0xa4;
pub const VOICE_DEF_SIZE: usize = 0xa4;
pub const MAX_MATERIAL_TABLE_RECORDS: usize = 65_536;

// ============================================================================
// Core Math Types
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    pub fn magnitude(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    pub fn normalize(self) -> Self {
        let len = self.magnitude();
        if !len.is_finite() || len < MRG_ZERO {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// Row-vector multiply by 4x4 matrix (includes translation row 3).
    pub fn transform_by(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.rows[0][0] + self.y * m.rows[1][0] + self.z * m.rows[2][0] + m.rows[3][0],
            self.x * m.rows[0][1] + self.y * m.rows[1][1] + self.z * m.rows[2][1] + m.rows[3][1],
            self.x * m.rows[0][2] + self.y * m.rows[1][2] + self.z * m.rows[2][2] + m.rows[3][2],
        )
    }

    /// Row-vector multiply by upper-left 3x3 rotation/scale submatrix.
    pub fn rotate_by_matrix(self, m: &Mat4) -> Self {
        Self::new(
            self.x * m.rows[0][0] + self.y * m.rows[1][0] + self.z * m.rows[2][0],
            self.x * m.rows[0][1] + self.y * m.rows[1][1] + self.z * m.rows[2][1],
            self.x * m.rows[0][2] + self.y * m.rows[1][2] + self.z * m.rows[2][2],
        )
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub rows: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        rows: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    /// Builds an affine transform matrix from `pos` and forward `dir` (with `roll` radians).
    pub fn from_pos_dir(pos: Vec3, dir: Vec3, roll: f32) -> Self {
        let z = dir.normalize();
        let z = if z.magnitude() < MRG_ZERO {
            Vec3::new(0.0, 0.0, 1.0)
        } else {
            z
        };
        let world_up = if z.x.abs() < 1e-4 && z.z.abs() < 1e-4 {
            Vec3::new(0.0, 0.0, -1.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let mut x = world_up.cross(z).normalize();
        let mut y = z.cross(x).normalize();
        if roll.is_finite() && roll.abs() > MRG_ZERO {
            let (s, c) = roll.sin_cos();
            let rx = x.scale(c) + y.scale(s);
            let ry = y.scale(c) - x.scale(s);
            x = rx;
            y = ry;
        }
        Self {
            rows: [
                [x.x, x.y, x.z, 0.0],
                [y.x, y.y, y.z, 0.0],
                [z.x, z.y, z.z, 0.0],
                [pos.x, pos.y, pos.z, 1.0],
            ],
        }
    }

    /// Affine 3x4 matrix inversion (row-vector convention), returning `None` if singular.
    pub fn invert_affine(&self) -> Option<Self> {
        let a = self.rows[0][0];
        let b = self.rows[0][1];
        let c = self.rows[0][2];
        let d = self.rows[1][0];
        let e = self.rows[1][1];
        let f = self.rows[1][2];
        let g = self.rows[2][0];
        let h = self.rows[2][1];
        let i = self.rows[2][2];

        let c00 = e * i - f * h;
        let c01 = -(d * i - f * g);
        let c02 = d * h - e * g;
        let det = a * c00 + b * c01 + c * c02;
        if !det.is_finite() || det.abs() < MRG_ZERO {
            return None;
        }
        let inv_det = 1.0 / det;
        let c10 = -(b * i - c * h);
        let c11 = a * i - c * g;
        let c12 = -(a * h - b * g);
        let c20 = b * f - c * e;
        let c21 = -(a * f - c * d);
        let c22 = a * e - b * d;

        let r0 = [c00 * inv_det, c10 * inv_det, c20 * inv_det, 0.0];
        let r1 = [c01 * inv_det, c11 * inv_det, c21 * inv_det, 0.0];
        let r2 = [c02 * inv_det, c12 * inv_det, c22 * inv_det, 0.0];

        let tx = self.rows[3][0];
        let ty = self.rows[3][1];
        let tz = self.rows[3][2];
        let r3 = [
            -(tx * r0[0] + ty * r1[0] + tz * r2[0]),
            -(tx * r0[1] + ty * r1[1] + tz * r2[1]),
            -(tx * r0[2] + ty * r1[2] + tz * r2[2]),
            1.0,
        ];
        Some(Self {
            rows: [r0, r1, r2, r3],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BBox3 {
    pub min: Vec3,
    pub max: Vec3,
}

// ============================================================================
// 1. Racing 2D Segment Intersection (`game/ui/racing.cpp`)
// ============================================================================

/// Parameters for 2D parametric segment intersection (`PrusecikUsecek`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment2DQuery {
    pub p: Vec2,
    pub p_dir: Vec2,
    pub q: Vec2,
    pub q_dir: Vec2,
    pub t_min: f32,
    pub t_max: f32,
    pub s_min: f32,
    pub s_max: f32,
}

/// Port of `PrusecikUsecek` (`Game.exe` RVA `0x1573d0`, `game/ui/racing.cpp`).
///
/// Computes the intersection of two 2D parametric segments `p + t * p_dir` and
/// `q + s * q_dir` strictly inside `(t_min, t_max)` and `(s_min, s_max)`.
pub fn prusecik_usecek(query: &Segment2DQuery, hit: &mut Vec2) -> bool {
    if !query.p.is_finite()
        || !query.p_dir.is_finite()
        || !query.q.is_finite()
        || !query.q_dir.is_finite()
    {
        return false;
    }
    let cross = query.q_dir.y * query.p_dir.x - query.q_dir.x * query.p_dir.y;
    if !cross.is_finite() || cross.abs() < MRG_ZERO {
        return false;
    }
    let t =
        ((query.p.y - query.q.y) * query.q_dir.x - (query.p.x - query.q.x) * query.q_dir.y) / cross;
    if !t.is_finite() {
        return false;
    }
    if t > query.t_min && t < query.t_max {
        let hx = query.p.x + query.p_dir.x * t;
        let hy = query.p.y + query.p_dir.y * t;
        if !hx.is_finite() || !hy.is_finite() {
            return false;
        }
        let s = if query.q_dir.x != 0.0 {
            (hx - query.q.x) / query.q_dir.x
        } else if query.q_dir.y != 0.0 {
            (hy - query.q.y) / query.q_dir.y
        } else {
            return false;
        };
        if s.is_finite() && s > query.s_min && s < query.s_max {
            hit.x = hx;
            hit.y = hy;
            return true;
        }
    }
    false
}

// ============================================================================
// 2. RAM RLE Compression / Decompression (`game/RamCompress.cpp`)
// ============================================================================

fn emit_rle_run(out: &mut Vec<u8>, esc: u8, last: u8, run: usize) {
    if run == 0 {
        return;
    }
    if run > 3 || last == esc {
        out.push(esc);
        out.push(last);
        out.push(run as u8);
    } else {
        for _ in 0..run {
            out.push(last);
        }
    }
}

/// Port of `Compress` (`Game.exe` RVA `0x159980`, `game/RamCompress.cpp`).
///
/// Mafia's saved-data run-length codec (`"COMP"` 13-byte header + escape-byte RLE).
/// When `decompress` is `false`, chooses the least frequent byte as the escape byte and
/// encodes runs of > 3 bytes (or any occurrence of the escape byte) as `[esc, byte, len]`.
/// When `decompress` is `true`, validates header/bounds and atomically decodes the payload.
pub fn compress(data: &[u8], decompress: bool) -> Option<Vec<u8>> {
    if !decompress {
        if data.len() > MAX_COMPRESS_OUTPUT_BYTES {
            return None;
        }
        if data.is_empty() {
            let mut buf = Vec::with_capacity(COMPRESS_HEADER_SIZE);
            buf.extend_from_slice(&COMPRESS_MAGIC.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&(COMPRESS_HEADER_SIZE as u32).to_le_bytes());
            buf.push(0u8);
            return Some(buf);
        }

        let mut counts = [0u32; 256];
        for &b in data {
            counts[usize::from(b)] = counts[usize::from(b)].saturating_add(1);
        }
        let mut least = u32::MAX;
        let mut esc = 0u8;
        for (i, &c) in counts.iter().enumerate() {
            if c < least {
                esc = i as u8;
                least = c;
            }
        }

        // Pass 1: compute packed size (exact C++ two-pass accounting).
        let mut last = data[0];
        let mut payload_size: usize = 0;
        let mut run: usize = 0;
        for &b in data {
            if b == last {
                run += 1;
                if run == COMPRESS_MAX_RUN {
                    payload_size = payload_size.checked_add(3)?;
                    run = 0;
                }
            } else {
                if run > 0 {
                    let add = if run > 3 || last == esc { 3 } else { run };
                    payload_size = payload_size.checked_add(add)?;
                }
                last = b;
                run = 1;
            }
        }
        if run > 0 {
            let tail_add = if run > 3 || last == esc { 3 } else { run };
            payload_size = payload_size.checked_add(tail_add)?;
        }
        let total_packed = payload_size.checked_add(COMPRESS_HEADER_SIZE)?;
        let total_packed_u32 = u32::try_from(total_packed).ok()?;
        let orig_size_u32 = u32::try_from(data.len()).ok()?;

        // Pass 2: write 13-byte packed header + RLE payload.
        let mut buf = Vec::with_capacity(total_packed);
        buf.extend_from_slice(&COMPRESS_MAGIC.to_le_bytes());
        buf.extend_from_slice(&orig_size_u32.to_le_bytes());
        buf.extend_from_slice(&total_packed_u32.to_le_bytes());
        buf.push(esc);

        last = data[0];
        run = 0;
        for &b in data {
            if b == last {
                run += 1;
                if run == COMPRESS_MAX_RUN {
                    buf.push(esc);
                    buf.push(last);
                    buf.push(COMPRESS_MAX_RUN as u8);
                    run = 0;
                }
            } else {
                if run > 0 {
                    emit_rle_run(&mut buf, esc, last, run);
                }
                last = b;
                run = 1;
            }
        }
        if run > 0 {
            emit_rle_run(&mut buf, esc, last, run);
        }
        debug_assert_eq!(buf.len(), total_packed);
        Some(buf)
    } else {
        if data.len() < COMPRESS_HEADER_SIZE {
            return None;
        }
        let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if magic != COMPRESS_MAGIC {
            return None;
        }
        let out_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
        let packed_size = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
        let esc = data[12];
        if packed_size < COMPRESS_HEADER_SIZE || packed_size > data.len() {
            return None;
        }
        if out_size > MAX_COMPRESS_OUTPUT_BYTES {
            return None;
        }
        let mut staged = Vec::with_capacity(out_size.min(1024 * 1024));
        let mut pos = COMPRESS_HEADER_SIZE;
        while pos < packed_size {
            if data[pos] == esc {
                if pos + 3 > packed_size {
                    return None;
                }
                let c = data[pos + 1];
                let n = usize::from(data[pos + 2]);
                pos += 3;
                if staged.len().checked_add(n)? > out_size {
                    return None;
                }
                staged.resize(staged.len() + n, c);
            } else {
                if staged.len() >= out_size {
                    return None;
                }
                staged.push(data[pos]);
                pos += 1;
            }
        }
        if staged.len() != out_size {
            return None;
        }
        Some(staged)
    }
}

// ============================================================================
// 3. Breakable Glass Single-Object Merge (`game/vehicles/VE_BreakageGlass.cpp`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GlassVertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub u: f32,
    pub v: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriFace {
    pub vi: [u16; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlassShard {
    pub frame_id: u32,
    pub parent_id: Option<u32>,
    pub pos: Vec3,
    pub world_matrix: Mat4,
    pub material_id: u32,
    pub verts: [GlassVertex; 3],
    pub released: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MergedGlassObject {
    pub visual_id: u32,
    pub parent_id: Option<u32>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub world_matrix: Mat4,
    pub material_id: u32,
    pub faces: Vec<TriFace>,
    pub verts: Vec<GlassVertex>,
    pub mesh_flags: u32,
    pub bbox: BBox3,
    pub sector_assigned: bool,
}

#[derive(Debug, Clone, Default)]
pub struct GlassDice {
    pub frames: Vec<MergedGlassObject>,
    pub objs: Vec<GlassShard>,
    pub next_visual_id: u32,
}

fn compute_bbox(verts: &[GlassVertex]) -> BBox3 {
    let mut iter = verts.iter();
    let Some(first) = iter.next() else {
        return BBox3::default();
    };
    let mut min = first.pos;
    let mut max = first.pos;
    for v in iter {
        min.x = min.x.min(v.pos.x);
        min.y = min.y.min(v.pos.y);
        min.z = min.z.min(v.pos.z);
        max.x = max.x.max(v.pos.x);
        max.y = max.y.max(v.pos.y);
        max.z = max.z.max(v.pos.z);
    }
    BBox3 { min, max }
}

/// Port of `PrepareGlassSingleObject` (`Game.exe` RVA `0x1605c0`, `game/vehicles/VE_BreakageGlass.cpp`).
///
/// Merges all settled glass shards belonging to each unique parent frame into a single
/// visual object positioned at the centroid of those shards, with shard vertices and
/// normals transformed into the merged object's local space and reversed triangle winding.
pub fn prepare_glass_single_object(dice: &mut GlassDice) -> bool {
    if dice.objs.is_empty() {
        return false;
    }
    if dice.objs.len().saturating_mul(3) > usize::from(u16::MAX) {
        return false;
    }

    // Collect unique parent frames scanning backwards as in the original.
    let mut parents: Vec<Option<u32>> = Vec::new();
    for shard in dice.objs.iter().rev() {
        if !parents.contains(&shard.parent_id) {
            parents.push(shard.parent_id);
        }
    }

    let mat = dice.objs[0].material_id;
    let mut staged_frames = Vec::with_capacity(parents.len());
    let mut next_id = dice.next_visual_id.max(1);

    for &parent in parents.iter().rev() {
        let mut center = Vec3::ZERO;
        let mut count: usize = 0;
        for shard in dice.objs.iter().rev() {
            if shard.parent_id == parent {
                center = center + shard.pos;
                count += 1;
            }
        }
        if count == 0 {
            return false;
        }
        center = center.scale(1.0 / (count as f32));
        if !center.is_finite() {
            return false;
        }

        let dir = Vec3::new(0.0, 1.0, 0.0);
        let obj_matrix = Mat4::from_pos_dir(center, dir, 0.0);
        let inv_obj_matrix = match obj_matrix.invert_affine() {
            Some(inv) => inv,
            None => return false,
        };

        let mut faces = Vec::with_capacity(count);
        for f in 0..count {
            let base = (f * 3) as u16;
            faces.push(TriFace {
                vi: [base + 2, base + 1, base],
            });
        }

        let mut verts = Vec::with_capacity(count * 3);
        for shard in &dice.objs {
            if shard.parent_id == parent {
                for sv in &shard.verts {
                    let world_pos = sv.pos.transform_by(&shard.world_matrix);
                    let world_normal = sv.normal.rotate_by_matrix(&shard.world_matrix);
                    let local_pos = world_pos.transform_by(&inv_obj_matrix);
                    let local_normal = world_normal.rotate_by_matrix(&inv_obj_matrix);
                    verts.push(GlassVertex {
                        pos: local_pos,
                        normal: local_normal,
                        u: sv.u,
                        v: sv.v,
                    });
                }
            }
        }

        let bbox = compute_bbox(&verts);
        // Original clears MESHF_ENVMAP on the newly created glass mesh.
        let mesh_flags = 0u32;
        let visual_id = next_id;
        next_id = next_id.wrapping_add(1);
        staged_frames.push(MergedGlassObject {
            visual_id,
            parent_id: parent,
            pos: center,
            dir,
            world_matrix: obj_matrix,
            material_id: mat,
            faces,
            verts,
            mesh_flags,
            bbox,
            sector_assigned: true,
        });
    }

    dice.next_visual_id = next_id;
    dice.frames.extend(staged_frames);
    for shard in &mut dice.objs {
        shard.parent_id = None;
        shard.released = true;
    }
    true
}

// ============================================================================
// 4. Windows Startup Helpers (`game/Winstuff.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageBoxCall {
    pub hwnd: u64,
    pub text: String,
    pub caption: Option<String>,
    pub style: u32,
}

#[derive(Debug, Clone, Default)]
pub struct WinHost {
    pub main_hwnd: Option<u64>,
    pub has_igraph: bool,
    pub present_count: u32,
    pub message_box_log: Vec<MessageBoxCall>,
    /// Queue of dialog return codes consumed by `msg_box` / `wait_for_cd`.
    pub dialog_responses: Vec<i32>,
    pub default_dialog_response: i32,
    /// Resource strings keyed by `(hinstance, id)`.
    pub resource_strings: HashMap<(u64, u32), String>,
    /// Resource icons keyed by `(hinstance, icon_id) -> icon_handle`.
    pub resource_icons: HashMap<(u64, u32), u64>,
    /// Window class long slots keyed by `(hwnd, index) -> value`.
    pub window_class_longs: HashMap<(u64, i32), i64>,
    /// Available drives (`'C'..='Z'`) with valid volume information.
    pub mounted_drives: Vec<char>,
    /// Queried drive root strings recorded by `GetDriveType`.
    pub queried_drive_types: Vec<String>,
    /// Existing files (case-insensitive ASCII lookup).
    pub existing_files: Vec<String>,
    /// Optional callback/scripted CD insertion: after N failed checks, insert this path.
    pub delayed_cd_insert: Option<(u32, String)>,
    pub cd_check_attempts: u32,
}

impl WinHost {
    pub fn show_message_box(
        &mut self,
        hwnd: u64,
        text: &str,
        caption: Option<&str>,
        style: u32,
    ) -> i32 {
        self.message_box_log.push(MessageBoxCall {
            hwnd,
            text: text.to_string(),
            caption: caption.map(str::to_string),
            style,
        });
        if !self.dialog_responses.is_empty() {
            self.dialog_responses.remove(0)
        } else {
            self.default_dialog_response
        }
    }

    pub fn file_exists(&self, path: &str) -> bool {
        self.existing_files
            .iter()
            .any(|p| p.eq_ignore_ascii_case(path))
    }

    pub fn has_volume(&self, drive: char) -> bool {
        self.mounted_drives
            .iter()
            .any(|&d| d.eq_ignore_ascii_case(&drive))
    }
}

/// Port of `MsgBox` (`Game.exe` RVA `0x1661f0`, `game/Winstuff.cpp`).
pub fn msg_box(host: &mut WinHost, text: &str, caption: &str, msg_type: i32) -> i32 {
    let style = match msg_type {
        MSGBOX_YESNO => MB_YESNO,
        MSGBOX_YESNOCANCEL => MB_YESNOCANCEL,
        MSGBOX_RETRYCANCEL => MB_RETRYCANCEL,
        MSGBOX_OKCANCEL => MB_OKCANCEL,
        MSGBOX_OK => MB_OK,
        _ => MB_OK,
    };
    let hwnd = if host.has_igraph {
        host.main_hwnd.unwrap_or(0)
    } else {
        0
    };
    match host.show_message_box(hwnd, text, Some(caption), style) {
        IDRETRY | IDYES => MSGBOX_RETURN_YES,
        IDNO => MSGBOX_RETURN_NO,
        IDCANCEL => MSGBOX_RETURN_CANCEL,
        _ => -1,
    }
}

/// Port of `LoadResString` (`Game.exe` RVA `0x1662a0`, `game/Winstuff.cpp`).
///
/// Copies at most `max_size - 1` UTF-8-safe bytes into `buffer` and returns the
/// byte count copied (matching Win32 `LoadString` truncation semantics).
pub fn load_res_string(
    host: &WinHost,
    hinstance: u64,
    id: u32,
    buffer: &mut String,
    max_size: usize,
) -> usize {
    buffer.clear();
    if max_size <= 1 {
        return 0;
    }
    let Some(src) = host.resource_strings.get(&(hinstance, id)) else {
        return 0;
    };
    let limit = max_size - 1;
    let mut end = src.len().min(limit);
    while end > 0 && !src.is_char_boundary(end) {
        end -= 1;
    }
    buffer.push_str(&src[..end]);
    buffer.len()
}

/// Port of `SetWindowIcon` (`Game.exe` RVA `0x1662c0`, `game/Winstuff.cpp`).
pub fn set_window_icon(host: &mut WinHost, hinstance: u64, hwnd: u64) -> bool {
    if let Some(&icon) = host.resource_icons.get(&(hinstance, IDI_MAFIA)) {
        if icon != 0 {
            host.window_class_longs
                .insert((hwnd, GCL_HICON), icon as i64);
            return true;
        }
    }
    false
}

/// Port of `FindGameFile` (`Game.exe` RVA `0x1662e0`, `game/Winstuff.cpp`).
pub fn find_game_file(host: &mut WinHost, name: &str) -> Option<String> {
    if host.file_exists(name) {
        return Some(name.to_string());
    }
    for drive in 'C'..='Z' {
        let root = format!("{drive}:\\");
        host.queried_drive_types.push(root);
        if host.has_volume(drive) {
            let candidate = format!("{drive}:\\MafiaGame\\{name}");
            if host.file_exists(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Port of `CheckCD` (`Game.exe` RVA `0x166440`, `game/Winstuff.cpp`).
///
/// Tests all 6 localized Mafia CD paths on every mounted drive `C:`..=`Z:` without
/// short-circuiting within a drive (matching `found |= FileExists(path)`).
pub fn check_cd(host: &mut WinHost) -> bool {
    host.cd_check_attempts = host.cd_check_attempts.saturating_add(1);
    if let Some((trigger_attempt, ref path)) = host.delayed_cd_insert {
        if host.cd_check_attempts >= trigger_attempt && !host.file_exists(path) {
            let inserted = path.clone();
            host.existing_files.push(inserted);
        }
    }
    const CD_SUBPATHS: [&str; 6] = [
        "MafiaDE\\MafiaGame\\a1.dta",
        "MafiaEN\\MafiaGame\\a1.dta",
        "MafiaSP\\MafiaGame\\a1.dta",
        "MafiaFR\\MafiaGame\\a1.dta",
        "MafiaIT\\MafiaGame\\a1.dta",
        "MafiaGame\\a1.dta",
    ];
    for drive in 'C'..='Z' {
        let root = format!("{drive}:\\");
        host.queried_drive_types.push(root);
        if host.has_volume(drive) {
            let mut found = false;
            for sub in &CD_SUBPATHS {
                let candidate = format!("{drive}:\\{sub}");
                found |= host.file_exists(&candidate);
            }
            if found {
                return true;
            }
        }
    }
    false
}

/// Port of `WaitForCD` (`Game.exe` RVA `0x1663d0`, `game/Winstuff.cpp`).
pub fn wait_for_cd(host: &mut WinHost) -> bool {
    const MAX_CD_PROMPT_ITERS: u32 = 1024;
    for _ in 0..MAX_CD_PROMPT_ITERS {
        if check_cd(host) {
            return true;
        }
        if host.has_igraph {
            host.present_count = host.present_count.saturating_add(1);
        }
        let resp = host.show_message_box(
            0,
            "Please insert MAFIA CD 1",
            None,
            MB_RETRYCANCEL | MB_ICONERROR,
        );
        if resp == IDCANCEL {
            return false;
        }
    }
    false
}

// ============================================================================
// 5. Player Alpha Frame Callbacks (`game/actors/C_player.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct SceneFrame {
    pub id: u32,
    pub name: String,
    pub frame_type: u32,
    pub visual_type: u32,
    pub pos: Vec3,
    pub world_pos: Vec3,
    pub dir: Vec3,
    pub world_matrix: Mat4,
    pub on: bool,
    pub parent: Option<u32>,
    pub children: Vec<u32>,
    pub user_data_actor_slot: Option<usize>,
    pub morph_weights: [[f32; 5]; 3],
    pub update_count: u32,
}

impl Default for SceneFrame {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            frame_type: FRAME_NULL,
            visual_type: 0,
            pos: Vec3::ZERO,
            world_pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            world_matrix: Mat4::IDENTITY,
            on: true,
            parent: None,
            children: Vec::new(),
            user_data_actor_slot: None,
            morph_weights: [[0.0; 5]; 3],
            update_count: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SceneFrameGraph {
    pub frames: BTreeMap<u32, SceneFrame>,
    pub actor_slots: Vec<Option<u32>>,
}

impl SceneFrameGraph {
    pub fn insert_frame(&mut self, frame: SceneFrame) {
        self.frames.insert(frame.id, frame);
    }

    pub fn find_child_by_name(&self, root_id: u32, target: &str) -> Option<u32> {
        let mut stack = vec![root_id];
        let mut visited = Vec::new();
        while let Some(id) = stack.pop() {
            if visited.contains(&id) {
                continue;
            }
            visited.push(id);
            if let Some(frm) = self.frames.get(&id) {
                if id != root_id && frm.name == target {
                    return Some(id);
                }
                for &child in frm.children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        None
    }

    pub fn find_frame_by_name(&self, name: &str, type_filter: Option<u32>) -> Option<u32> {
        self.frames
            .values()
            .find(|f| f.name == name && type_filter.is_none_or(|ft| f.frame_type == ft))
            .map(|f| f.id)
    }
}

fn cb_alpha_inner(graph: &SceneFrameGraph, frame_id: u32, objects: &mut Vec<u32>, depth: usize) {
    if depth > 256 {
        return;
    }
    let Some(frm) = graph.frames.get(&frame_id) else {
        return;
    };
    if frm.frame_type == FRAME_VISUAL && frm.visual_type == I3D_VISUAL_OBJECT {
        let mut found = false;
        for &existing in objects.iter().rev() {
            if existing == frame_id {
                found = true;
                break;
            }
        }
        if !found {
            objects.push(frame_id);
        }
    }
    for &child_id in frm.children.iter().rev() {
        cb_alpha_inner(graph, child_id, objects, depth + 1);
    }
}

/// Port of `cbAlpha` (`Game.exe` RVA `0x195cf0`, `game/actors/C_player.cpp`).
///
/// Recursively adds every `FRAME_VISUAL` / `I3D_VISUAL_OBJECT` frame in the subtree
/// to `objects` without duplicates, traversing children in reverse order.
pub fn cb_alpha(graph: &SceneFrameGraph, frame_id: u32, objects: &mut Vec<u32>) {
    cb_alpha_inner(graph, frame_id, objects, 0);
}

fn cb_del_alpha_inner(
    graph: &SceneFrameGraph,
    frame_id: u32,
    objects: &mut Vec<u32>,
    depth: usize,
) {
    if depth > 256 {
        return;
    }
    for j in (0..objects.len()).rev() {
        if objects[j] == frame_id {
            objects.swap_remove(j);
            break;
        }
    }
    let Some(frm) = graph.frames.get(&frame_id) else {
        return;
    };
    for &child_id in frm.children.iter().rev() {
        cb_del_alpha_inner(graph, child_id, objects, depth + 1);
    }
}

/// Port of `cbDelAlpha` (`Game.exe` RVA `0x195d90`, `game/actors/C_player.cpp`).
///
/// Recursively swap-removes `frame_id` and all descendants from `objects`.
pub fn cb_del_alpha(graph: &SceneFrameGraph, frame_id: u32, objects: &mut Vec<u32>) {
    cb_del_alpha_inner(graph, frame_id, objects, 0);
}

// ============================================================================
// 6. Mission Game Helpers (`game/mission/game.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct ExplosionHitRecord {
    pub hit_type: i32,
    pub dir: Vec3,
    pub pos: Vec3,
    pub damage: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ExplosionActor {
    pub frame_id: u32,
    pub hits: Vec<ExplosionHitRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosionParams {
    pub dist2: f32,
    pub pos: Vec3,
    pub range: f32,
    pub power: f32,
}

/// Port of `_explosion` (`Game.exe` RVA `0x1ab680`, `game/mission/game.cpp`).
///
/// Applies radial explosion damage with static line-of-sight occlusion checking
/// against the actor's root frame and, if occluded, any direct `FRAME_VISUAL` or
/// `FRAME_JOINT` child frames. Returns `true` if damage was applied.
pub fn explosion_apply<F>(
    graph: &SceneFrameGraph,
    actor: &mut ExplosionActor,
    params: &ExplosionParams,
    mut test_line_h_static: F,
) -> bool
where
    F: FnMut(Vec3, Vec3) -> bool,
{
    if !params.dist2.is_finite()
        || !params.range.is_finite()
        || !params.power.is_finite()
        || params.range <= MRG_ZERO
        || !params.pos.is_finite()
    {
        return false;
    }
    let Some(frm) = graph.frames.get(&actor.frame_id) else {
        return false;
    };
    let dir = frm.world_pos - params.pos;
    let mut occluded = test_line_h_static(params.pos, dir);
    if occluded {
        for &child_id in &frm.children {
            if let Some(child) = graph.frames.get(&child_id) {
                if child.frame_type == FRAME_VISUAL || child.frame_type == FRAME_JOINT {
                    occluded = test_line_h_static(params.pos, child.world_pos - params.pos);
                    if !occluded {
                        break;
                    }
                }
            }
        }
        if occluded {
            return false;
        }
    }
    let dist = params.dist2.max(0.0).sqrt();
    let f = (1.0 - dist / params.range).max(0.0);
    let norm_dir = dir.normalize();
    actor.hits.push(ExplosionHitRecord {
        hit_type: HIT_EXPLOSION,
        dir: norm_dir,
        pos: params.pos,
        damage: f * params.power,
    });
    true
}

/// Port of `NewFrameActor` (`Game.exe` RVA `0x1af840`, `game/mission/game.cpp`).
///
/// Returns the existing actor pointer slot attached to `frame_id`, or allocates
/// a new slot initialized to `None` and stores it in `frame.user_data_actor_slot`.
pub fn new_frame_actor(graph: &mut SceneFrameGraph, frame_id: u32) -> Option<usize> {
    let existing = graph.frames.get(&frame_id)?.user_data_actor_slot;
    if let Some(slot) = existing {
        return Some(slot);
    }
    let slot = graph.actor_slots.len();
    graph.actor_slots.push(None);
    if let Some(frm) = graph.frames.get_mut(&frame_id) {
        frm.user_data_actor_slot = Some(slot);
    }
    Some(slot)
}

// ============================================================================
// 7. System Startup, Shutdown, Main Loop & Mission Transition (`game/Main.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct GameSettings {
    pub adapter: i8,
    pub width: i32,
    pub height: i32,
    pub bit_depth: i32,
    pub refresh_rate: i32,
    pub antialiasing: i8,
    pub multipass_rendering: bool,
    pub clip_always: bool,
    pub fullscreen: bool,
    pub hardware_transform: bool,
    pub vsync: bool,
    pub texture_low_detail: bool,
    pub triple_buffering: bool,
    pub lightmap_true_color: bool,
    pub texture_compressed: bool,
    pub texture_true_color: bool,
    pub disable_sound: bool,
    pub disable_eax: bool,
    pub suspend_when_inactive: bool,
    pub software_mixing_only: bool,
    pub sound_type: i8,
    pub w_buffer: bool,
    pub level_of_detail: f32,
    pub draw_distance: f32,
    pub game_effects: i32,
    pub game_sounds: i32,
    pub shadows: i32,
    pub particles: i32,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            adapter: 0,
            width: 800,
            height: 600,
            bit_depth: 32,
            refresh_rate: 0,
            antialiasing: 0,
            multipass_rendering: false,
            clip_always: false,
            fullscreen: false,
            hardware_transform: true,
            vsync: false,
            texture_low_detail: false,
            triple_buffering: false,
            lightmap_true_color: true,
            texture_compressed: true,
            texture_true_color: false,
            disable_sound: false,
            disable_eax: true,
            suspend_when_inactive: true,
            software_mixing_only: false,
            sound_type: SOUND_TYPE_STEREO,
            w_buffer: true,
            level_of_detail: 1.0,
            draw_distance: 1.0,
            game_effects: 2,
            game_sounds: 2,
            shadows: 3,
            particles: 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IGraphInitDesc {
    pub hinstance: u64,
    pub adapter: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub child_x: i32,
    pub child_y: i32,
    pub child_width: i32,
    pub child_height: i32,
    pub bpp: u8,
    pub refresh_rate: u8,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoyDevice {
    pub index: usize,
    pub flags: u32,
    pub axis_modes: Vec<(u32, u32)>,
    pub ff_commands: Vec<u32>,
    pub released: bool,
}

#[derive(Debug, Clone, Default)]
pub struct JoySubsystem {
    pub joy_base_active: bool,
    pub joy_base_available: bool,
    pub device_count: usize,
    /// Optional per-device `CreateJoy` success overrides (`true` = success).
    pub create_joy_ok: Vec<bool>,
    pub devices: Vec<JoyDevice>,
    pub released_device_count: usize,
    pub base_release_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DriverRenderStates {
    pub i3d_states: BTreeMap<u32, i32>,
    pub dx_states: BTreeMap<u32, u32>,
}

/// Port of `SetWBuffer` (`Game.exe` RVA `0x1bd5c0`, `game/Main.cpp`).
pub fn set_w_buffer(states: &mut DriverRenderStates, setting: &GameSettings, on: bool) {
    let val = if on && setting.w_buffer { 1 } else { 0 };
    states.i3d_states.insert(RS_WBUFFER, val);
}

/// Port of `InitJoy` (`Game.exe` RVA `0x1bd5f0`, `game/Main.cpp`).
pub fn init_joy(subsystem: &mut JoySubsystem, _hinstance: u64, _hwnd: u64) {
    if !subsystem.joy_base_available {
        return;
    }
    subsystem.joy_base_active = true;
    for i in 0..subsystem.device_count {
        let ok = subsystem.create_joy_ok.get(i).copied().unwrap_or(true);
        let mut dev = JoyDevice {
            index: i,
            flags: JOY_BACKGROUND,
            axis_modes: Vec::new(),
            ff_commands: Vec::new(),
            released: false,
        };
        if !ok {
            dev.axis_modes.push((JOY_Y, JOY_AXIS_INVERT));
        }
        dev.ff_commands.push(JOY_FF_RESET);
        dev.ff_commands.push(JOY_FF_STOP_ALL);
        dev.ff_commands.push(JOY_FF_SET_ACTUATORS_OFF);
        dev.ff_commands.push(JOY_FF_SET_ACTUATORS_ON);
        subsystem.devices.push(dev);
    }
}

/// Port of `CloseJoy` (`Game.exe` RVA `0x1bd870`, `game/Main.cpp`).
pub fn close_joy(subsystem: &mut JoySubsystem) {
    for dev in &mut subsystem.devices {
        dev.released = true;
        subsystem.released_device_count += 1;
    }
    subsystem.devices.clear();
    if subsystem.joy_base_active {
        subsystem.joy_base_active = false;
        subsystem.base_release_count += 1;
    }
}

/// Port of `InitErrorMessageBox` (`Game.exe` RVA `0x1bfec0`, `game/Main.cpp`).
///
/// Formats the exact error message string for `result` and `base`, posts it to the
/// host message box with caption `"Init error"` and `MB_ICONERROR`, and returns the text.
pub fn init_error_message_box(host: &mut WinHost, result: u32, base: i32) -> String {
    let code = i32::from((result & 0xffff) as u16).saturating_add(base);
    let text = match result {
        I3DERR_NOFILE => format!("error: #{code}\r\nNo file..."),
        I3DERR_OUTOFMEM => format!("error: #{code}\r\nOut of memory..."),
        I3DERR_BADTEXTUREFORMAT => format!("error: #{code}\r\nBad texture format..."),
        I3DERR_BADTEXTURE => format!("error: #{code}\r\nBad texture..."),
        I3DERR_GENERIC => format!("error: #{code}\r\nGeneric..."),
        I3DERR_OBJECTNOTFOUND => format!("error: #{code}\r\nObject not found..."),
        I3DERR_INVALIDPARAMS => format!("error: #{code}\r\nInvalid param..."),
        I3DERR_NOTLOADED => format!("error: #{code}\r\nNot loaded..."),
        I3DERR_NOTINITIALIZED => format!("error: #{code}\r\nNot initialized..."),
        I3DERR_FILECORRUPTED => format!("error: #{code}\r\nFile corupted..."),
        I3DERR_NOFILE1 => format!("error: #{code}\r\nNo file 1..."),
        I3DERR_CYCLICLINK => format!("error: #{code}\r\nCyclic link..."),
        I3DERR_CANCELED => format!("error: #{code}\r\nCanceled..."),
        I3DERR_UNSUPPORTED => format!("error: #{code}\r\nUnsupported..."),
        I3DERR_NO3DHARDWARE => format!("error: #{code}\r\nNo 3D hardware..."),
        I3DERR_BUFFERLOST => format!("error: #{code}\r\nBuffer lost..."),
        I3DERR_USERBREAK => format!("error: #{code}\r\nUser break..."),
        I3DERR_FILESYSTEM => format!("error: #{code}\r\nFile system error..."),
        I3DERR_BADVERSION => format!("error: #{code}\r\nBad file version..."),
        I3DERR_BADTIMESTAMP => format!("error: #{code}\r\nBad file time..."),
        I3DERR_LIMITEXCEEDED => format!("error: #{code}\r\nOut of limit..."),
        _ => "error: 0x08X\r\nUnknown graph init error...".to_string(),
    };
    host.show_message_box(0, &text, Some("Init error"), MB_ICONERROR);
    text
}

/// Runtime state used by `init_system`, `close_system`, and `game_main`.
#[derive(Debug, Clone)]
pub struct SystemRuntime {
    pub win_host: WinHost,
    pub setting: GameSettings,
    pub states: DriverRenderStates,
    pub joy: JoySubsystem,
    pub mutex_already_exists: bool,
    pub tev_ok: bool,
    pub settings_loaded: bool,
    pub igraph_available: bool,
    pub igraph_init_result: u32,
    pub isound_init_result: u32,
    pub driver_init_result: u32,
    pub load_save_init_ok: bool,
    pub archives_present: [bool; NUM_ARCHIVES],
    pub archives_open: [bool; NUM_ARCHIVES],
    pub unlocked_keys: [Option<u64>; NUM_ARCHIVES],
    pub virtual_files: HashMap<String, Vec<u8>>,
    pub igraph_desc: Option<IGraphInitDesc>,
    pub app_name: String,
    pub isound_active: bool,
    pub isound_flags: u32,
    pub driver_active: bool,
    pub igraph_active: bool,
    pub selected_language: u32,
    pub played_logos: Vec<(String, f32, f32)>,
    pub search_dirs: Vec<String>,
    pub loaded_patches: Vec<String>,
    pub scene_callback_mask: u32,
    pub spawned_processes: Vec<String>,
    pub menu_choices: Vec<i32>,
    pub profile_change_responses: Vec<bool>,
    pub open_fail_missions: Vec<String>,
    pub is_intro: bool,
    pub mission_options: MissionOptions,
    pub lifecycle_log: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MissionOptions {
    pub level_of_detail: f32,
    pub draw_distance: f32,
    pub game_effects: i32,
    pub game_sounds: i32,
    pub shadows: i32,
    pub particles: i32,
}

impl Default for MissionOptions {
    fn default() -> Self {
        Self {
            level_of_detail: 1.0,
            draw_distance: 1.0,
            game_effects: 2,
            game_sounds: 2,
            shadows: 3,
            particles: 2,
        }
    }
}

impl Default for SystemRuntime {
    fn default() -> Self {
        Self {
            win_host: WinHost::default(),
            setting: GameSettings::default(),
            states: DriverRenderStates::default(),
            joy: JoySubsystem::default(),
            mutex_already_exists: false,
            tev_ok: true,
            settings_loaded: true,
            igraph_available: true,
            igraph_init_result: I3D_OK,
            isound_init_result: I3D_OK,
            driver_init_result: I3D_OK,
            load_save_init_ok: true,
            archives_present: [true; NUM_ARCHIVES],
            archives_open: [false; NUM_ARCHIVES],
            unlocked_keys: [None; NUM_ARCHIVES],
            virtual_files: HashMap::new(),
            igraph_desc: None,
            app_name: String::new(),
            isound_active: false,
            isound_flags: 0,
            driver_active: false,
            igraph_active: false,
            selected_language: 0,
            played_logos: Vec::new(),
            search_dirs: Vec::new(),
            loaded_patches: Vec::new(),
            scene_callback_mask: 0,
            spawned_processes: Vec::new(),
            menu_choices: Vec::new(),
            profile_change_responses: Vec::new(),
            open_fail_missions: Vec::new(),
            is_intro: false,
            mission_options: MissionOptions::default(),
            lifecycle_log: Vec::new(),
        }
    }
}

impl SystemRuntime {
    fn read_virtual_file(&self, path: &str) -> Option<&[u8]> {
        self.virtual_files
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(path))
            .map(|(_, v)| v.as_slice())
    }

    fn release_all_archives(&mut self) {
        self.archives_open = [false; NUM_ARCHIVES];
    }
}

/// Port of `InitSystem` (`Game.exe` RVA `0x1bf5a0`, `game/Main.cpp`).
pub fn init_system(rt: &mut SystemRuntime, hinstance: u64, fatal: &mut bool) -> bool {
    rt.lifecycle_log.push("dtaSetDtaFirstForce".to_string());
    rt.archives_open = rt.archives_present;
    if !rt.archives_open[ARCHIVE_A1] && find_game_file(&mut rt.win_host, "a1.dta").is_some() {
        rt.archives_open[ARCHIVE_A1] = true;
    }

    // Every archive except b8.dta is required.
    for i in (0..NUM_ARCHIVES).rev() {
        if !rt.archives_open[i] && i != ARCHIVE_B8 {
            let msg = format!("error: #3075\r\nFile  \"{}\"  not found...", DTA_NAMES[i]);
            rt.win_host
                .show_message_box(0, &msg, Some("Init error"), MB_ICONERROR);
            return false;
        }
    }

    for (i, &key) in ARCHIVE_KEYS.iter().enumerate() {
        if rt.archives_open[i] {
            rt.unlocked_keys[i] = Some(key);
        }
    }

    // Master vs patch 2-byte version check.
    let mut version = *b"??";
    if let Some(bytes) = rt.read_virtual_file("tables\\version.txt") {
        if bytes.len() >= 2 {
            version[0] = bytes[0];
            version[1] = bytes[1];
        }
    }
    let mut patch_version = *b"??";
    if let Some(bytes) = rt.read_virtual_file("patch\\version.txt") {
        if bytes.len() >= 2 {
            patch_version[0] = bytes[0];
            patch_version[1] = bytes[1];
        }
    }
    if patch_version != version {
        rt.release_all_archives();
        let msg = format!(
            "error: #7453\r\nMaster data:\t'{}{}'\n\rPatch data:\t'{}{}'",
            char::from(version[0]),
            char::from(version[1]),
            char::from(patch_version[0]),
            char::from(patch_version[1]),
        );
        rt.win_host
            .show_message_box(0, &msg, Some("Init error"), MB_ICONERROR);
        return false;
    }

    let s = &rt.setting;
    let flags = (if s.multipass_rendering {
        IGRAPH_MULTIPASS
    } else {
        0
    }) | (if s.antialiasing == D3DMULTISAMPLE_4_SAMPLES {
        IGRAPH_FSAA4
    } else {
        0
    }) | (if s.antialiasing == D3DMULTISAMPLE_2_SAMPLES {
        IGRAPH_FSAA2
    } else {
        0
    }) | (if s.vsync { IGRAPH_VSYNC } else { 0 })
        | (if s.suspend_when_inactive {
            IGRAPH_SLEEP
        } else {
            0
        })
        | (if s.triple_buffering {
            IGRAPH_TRIPLE_BUFFER
        } else {
            0
        })
        | (if s.fullscreen { IGRAPH_FULLSCREEN } else { 0 })
        | (if s.hardware_transform { IGRAPH_HWTL } else { 0 })
        | (if s.clip_always { IGRAPH_CLIP_ALWAYS } else { 0 })
        | IGRAPH_NO_DEBUG_KEYS
        | IGRAPH_CHILD_WINDOW
        | IGRAPH_HWTL;

    let desc = IGraphInitDesc {
        hinstance,
        adapter: s.adapter as u8 as u32,
        x: 50,
        y: 50,
        width: s.width,
        height: s.height,
        child_x: 0,
        child_y: 0,
        child_width: s.width,
        child_height: s.height,
        bpp: s.bit_depth as u8,
        refresh_rate: s.refresh_rate as u8,
        flags,
    };

    if !rt.igraph_available {
        rt.win_host.show_message_box(
            0,
            "error: #4103\r\nIGraph not found...",
            Some("Init error"),
            MB_ICONERROR,
        );
        return false;
    }
    rt.igraph_desc = Some(desc);
    if rt.igraph_init_result != I3D_OK {
        init_error_message_box(&mut rt.win_host, rt.igraph_init_result, 4200);
        return false;
    }
    rt.igraph_active = true;
    rt.win_host.has_igraph = true;

    let mut title = String::new();
    load_res_string(&rt.win_host, hinstance, IDS_APP_TITLE, &mut title, 127);
    rt.app_name = title;
    rt.win_host.present_count = rt.win_host.present_count.saturating_add(3);
    let main_hwnd = rt.win_host.main_hwnd.unwrap_or(0);
    set_window_icon(&mut rt.win_host, hinstance, main_hwnd);

    // Sound failure is non-fatal: leaves the game without sound.
    if !rt.setting.disable_sound {
        let speakers = match rt.setting.sound_type {
            SOUND_TYPE_HEADPHONES => ISNDINIT_HEADPHONES,
            SOUND_TYPE_STEREO => ISNDINIT_STEREO,
            SOUND_TYPE_QUAD => ISNDINIT_QUAD,
            SOUND_TYPE_SURROUND => ISNDINIT_SURROUND,
            _ => 0,
        };
        let snd_flags = (if rt.setting.disable_eax {
            ISNDINIT_NOEAX
        } else {
            0
        }) | (if rt.setting.software_mixing_only {
            ISNDINIT_NOHWCHANNELS
        } else {
            0
        }) | speakers
            | ISNDINIT_VERBOSE;
        rt.isound_flags = snd_flags;
        if (rt.isound_init_result as i32) < 0 {
            init_error_message_box(&mut rt.win_host, rt.isound_init_result, 8810);
            rt.isound_active = false;
        } else {
            rt.isound_active = true;
        }
    }

    if (rt.driver_init_result as i32) < 0 {
        init_error_message_box(&mut rt.win_host, rt.driver_init_result, 5630);
        return false;
    }
    rt.driver_active = true;

    rt.states.i3d_states.insert(RS_FAST_FIND, 1);
    rt.states.i3d_states.insert(RS_LOADMIPMAP, 1);
    rt.states.i3d_states.insert(RS_FOG, 1);
    rt.states.i3d_states.insert(RS_ZBIAS_PROJECTOR, 8);
    rt.states.i3d_states.insert(RS_ZBIAS_SHADOW, 8);
    rt.states.i3d_states.insert(RS_USESHADOWS, 1);
    rt.states.i3d_states.insert(RS_UNKNOWN_44, 0);
    rt.states.i3d_states.insert(RS_UNKNOWN_45, 0);
    rt.states.i3d_states.insert(RS_UNKNOWN_46, 0);
    rt.states.i3d_states.insert(RS_UNKNOWN_47, 0);
    rt.states.i3d_states.insert(RS_USE_OCCLUSION, 1);
    rt.states.i3d_states.insert(
        RS_TEXTURETRUECOLOR,
        i32::from(rt.setting.texture_true_color),
    );
    rt.states.i3d_states.insert(
        RS_TEXTURELOWDETAIL,
        i32::from(rt.setting.texture_low_detail),
    );
    rt.states
        .i3d_states
        .insert(RS_TEXTURECOMPRESS, i32::from(rt.setting.texture_compressed));
    rt.states
        .i3d_states
        .insert(RS_LMTRUECOLOR, i32::from(rt.setting.lightmap_true_color));
    rt.states.i3d_states.insert(RS_MIPMAP, D3DTEXF_LINEAR);
    rt.states.dx_states.insert(DXS_ALPHAREF, 200);
    rt.states.i3d_states.insert(
        RS_TEXTURELOWDETAIL,
        i32::from(rt.setting.texture_low_detail),
    );

    rt.scene_callback_mask = (1 << SCN_CALLBACK_POST_SCENE) | (1 << SCN_CALLBACK_POST_RENDER);
    init_joy(&mut rt.joy, hinstance, main_hwnd);

    rt.search_dirs.push("Maps".to_string());
    rt.search_dirs.push("Models".to_string());
    rt.search_dirs.push("Sounds".to_string());
    rt.search_dirs.push("Anims".to_string());

    for patch in [
        "patch\\a1.bin",
        "patch\\a2.bin",
        "patch\\a3.bin",
        "patch\\a4.bin",
    ] {
        rt.loaded_patches.push(patch.to_string());
    }
    rt.lifecycle_log
        .push("LoadTables(tables\\sounds.dat)".to_string());

    // Language selection from 2-byte `tables\version.txt` (faithful byte swap + uppercase quirk).
    let lang = if let Some(bytes) = rt.read_virtual_file("tables\\version.txt") {
        if bytes.len() >= 2 {
            let mut b0 = bytes[0];
            let mut b1 = bytes[1];
            if b0.is_ascii_uppercase() {
                b0 = b0.wrapping_sub(0x20);
            }
            if b1.is_ascii_uppercase() {
                b1 = b1.wrapping_sub(0x20);
            }
            u32::from_le_bytes([b1, b0, 0, 0])
        } else {
            u32::from_le_bytes([b'n', b'e', 0, 0])
        }
    } else {
        u32::from_le_bytes([b'n', b'e', 0, 0])
    };
    rt.selected_language = lang;

    rt.played_logos.push(("logo1".to_string(), 800.0, 600.0));
    rt.played_logos.push(("logo3".to_string(), 800.0, 600.0));
    rt.played_logos.push(("logo2".to_string(), 704.0, 400.0));

    *fatal = !rt.load_save_init_ok;
    true
}

/// Port of `CloseSystem` (`Game.exe` RVA `0x1c0080`, `game/Main.cpp`).
pub fn close_system(rt: &mut SystemRuntime) {
    rt.lifecycle_log.push("mafiaLoadSave.Close".to_string());
    rt.lifecycle_log.push("DoneAnimIndex".to_string());
    rt.lifecycle_log.push("C_Vehicle::CloseTyres".to_string());
    rt.lifecycle_log
        .push("C_Vehicle::CloseVehicleMaterials".to_string());
    rt.lifecycle_log
        .push("C_Vehicle::CloseParticles".to_string());
    rt.lifecycle_log.push("ConsolesDone".to_string());
    rt.lifecycle_log.push("act_mission->UnInit".to_string());
    rt.lifecycle_log.push("caches.Clear".to_string());
    rt.lifecycle_log.push("ClearTracks".to_string());
    rt.loaded_patches.clear();
    rt.lifecycle_log.push("UnloadPatchFiles".to_string());

    if rt.driver_active {
        rt.driver_active = false;
        rt.lifecycle_log.push("driver->Close".to_string());
    }
    rt.lifecycle_log.push("ff_manager.Close".to_string());
    close_joy(&mut rt.joy);
    if rt.isound_active {
        rt.isound_active = false;
        rt.lifecycle_log.push("isound->Close".to_string());
    }
    if rt.igraph_active {
        rt.igraph_active = false;
        rt.win_host.has_igraph = false;
        rt.lifecycle_log.push("igraph->Close".to_string());
    }
    rt.release_all_archives();
    rt.lifecycle_log.push("sound_table.FreeTables".to_string());
}

fn try_open_mission(rt: &mut SystemRuntime, mission: &str) -> bool {
    rt.lifecycle_log.push(format!("mission.Open({mission})"));
    !rt.open_fail_missions
        .iter()
        .any(|m| m.eq_ignore_ascii_case(mission))
}

fn run_standard_mission(
    rt: &mut SystemRuntime,
    mission: &str,
    freeride: bool,
    intro: bool,
) -> bool {
    rt.lifecycle_log.push("mission.Close".to_string());
    if !try_open_mission(rt, mission) {
        close_system(rt);
        return false;
    }
    rt.lifecycle_log
        .push(format!("LoadCollision(missions\\{mission}\\tree.klz)"));
    rt.lifecycle_log.push("ResetMissionNumbers".to_string());
    if !intro {
        rt.lifecycle_log.push("SaveGameNewGame".to_string());
    }
    if freeride {
        rt.lifecycle_log.push("FreerideSetup".to_string());
    }
    rt.lifecycle_log.push("game.Init".to_string());
    if freeride {
        rt.lifecycle_log.push("FreerideSetupAfter".to_string());
    }
    if intro {
        rt.is_intro = true;
    }
    rt.lifecycle_log.push(format!("GameLoopSingle({mission})"));
    if intro {
        rt.is_intro = false;
    }
    rt.lifecycle_log.push("mission.Close".to_string());
    true
}

/// Port of `main` (`Game.exe` RVA `0x1bebe0`, `game/Main.cpp`).
pub fn game_main(rt: &mut SystemRuntime, hinstance: u64) -> i32 {
    if rt.mutex_already_exists {
        return 0;
    }
    if !rt.tev_ok {
        return 0;
    }
    if !wait_for_cd(&mut rt.win_host) {
        return 0;
    }
    if !rt.settings_loaded {
        rt.spawned_processes.push("setup.exe".to_string());
        return 0;
    }

    let mut fatal = false;
    let ok = init_system(rt, hinstance, &mut fatal);
    if fatal {
        close_system(rt);
        return 0;
    }
    if !ok {
        return 0;
    }

    rt.mission_options.level_of_detail = rt.setting.level_of_detail;
    rt.mission_options.draw_distance = rt.setting.draw_distance;
    rt.mission_options.game_effects = rt.setting.game_effects;
    rt.mission_options.game_sounds = rt.setting.game_sounds;
    rt.mission_options.shadows = rt.setting.shadows;
    rt.mission_options.particles = rt.setting.particles;
    rt.is_intro = false;
    rt.lifecycle_log.push("game.Init".to_string());

    let mut choice_idx = 0usize;
    let mut profile_idx = 0usize;
    loop {
        let mut choice = 0i32;
        let mut reload = false;
        while choice != MAINMENU_QUIT && choice != MAINMENU_PROFILE_CHANGE {
            if reload {
                if !try_open_mission(rt, "00menu") {
                    close_system(rt);
                    return 0;
                }
                rt.lifecycle_log.push("game.Init".to_string());
            }
            reload = true;
            choice = if choice_idx < rt.menu_choices.len() {
                let c = rt.menu_choices[choice_idx];
                choice_idx += 1;
                c
            } else {
                MAINMENU_QUIT
            };

            match choice {
                MAINMENU_LOAD_GAME => {
                    rt.lifecycle_log.push("mission.Close".to_string());
                    rt.lifecycle_log.push("ResetMissionNumbers".to_string());
                    rt.lifecycle_log.push("SaveGameLoad".to_string());
                    rt.lifecycle_log.push("GameLoopSingle(load)".to_string());
                    rt.lifecycle_log.push("mission.Close".to_string());
                }
                MAINMENU_TUTORIAL => {
                    if !run_standard_mission(rt, "tutorial", false, false) {
                        return 0;
                    }
                }
                MAINMENU_NEW_GAME => {
                    if !run_standard_mission(rt, "intro", false, true) {
                        return 0;
                    }
                    if !run_standard_mission(rt, "mise01", false, false) {
                        return 0;
                    }
                }
                MAINMENU_FREEITALY => {
                    if !run_standard_mission(rt, "freeitaly", true, false) {
                        return 0;
                    }
                }
                MAINMENU_FREERIDE => {
                    if !run_standard_mission(rt, "freeride", true, false) {
                        return 0;
                    }
                }
                MAINMENU_FREERIDENOC => {
                    if !run_standard_mission(rt, "freeridenoc", true, false) {
                        return 0;
                    }
                }
                MAINMENU_FREEKRAJINA => {
                    if !run_standard_mission(rt, "freekrajina", true, false) {
                        return 0;
                    }
                }
                MAINMENU_FREEKRAJINANOC => {
                    if !run_standard_mission(rt, "freekrajinanoc", true, false) {
                        return 0;
                    }
                }
                MAINMENU_EXTREME => {
                    if !run_standard_mission(rt, "extreme", false, false) {
                        return 0;
                    }
                }
                MAINMENU_RACING => {
                    rt.lifecycle_log.push("ExecuteRacingMenu".to_string());
                    reload = false;
                }
                MAINMENU_CARCYCLOPEDIA => {
                    rt.lifecycle_log.push("mission.Close".to_string());
                    if !try_open_mission(rt, "autosalon") {
                        close_system(rt);
                        return 0;
                    }
                    rt.lifecycle_log
                        .push("LoadCollision(missions\\autosalon\\tree.klz)".to_string());
                    rt.lifecycle_log.push("ResetMissionNumbers".to_string());
                    rt.lifecycle_log.push("game.Init".to_string());
                    rt.lifecycle_log.push("ParheliaSetCenter(true)".to_string());
                    rt.lifecycle_log
                        .push("ExecuteMenu(Carcyclopedia)".to_string());
                    rt.lifecycle_log
                        .push("ParheliaSetCenter(false)".to_string());
                    rt.lifecycle_log.push("mission.Close".to_string());
                }
                MAINMENU_INTRO => {
                    if !run_standard_mission(rt, "intro", false, true) {
                        return 0;
                    }
                }
                MAINMENU_CREDITS => {
                    rt.lifecycle_log.push("ExecuteCredits".to_string());
                    reload = false;
                }
                _ => {}
            }
        }
        let restart = if choice == MAINMENU_PROFILE_CHANGE {
            if profile_idx < rt.profile_change_responses.len() {
                let r = rt.profile_change_responses[profile_idx];
                profile_idx += 1;
                r
            } else {
                false
            }
        } else {
            false
        };
        if !restart {
            break;
        }
    }

    rt.lifecycle_log.push("mission.Close".to_string());
    rt.setting.level_of_detail = rt.mission_options.level_of_detail;
    rt.setting.draw_distance = rt.mission_options.draw_distance;
    rt.setting.game_effects = rt.mission_options.game_effects;
    rt.setting.game_sounds = rt.mission_options.game_sounds;
    rt.setting.shadows = rt.mission_options.shadows;
    rt.setting.particles = rt.mission_options.particles;
    rt.lifecycle_log.push("SaveSettings".to_string());
    close_system(rt);
    0
}

// ============================================================================
// InternMissionInit (`game/Main.cpp` RVA `0x1bd910`)
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct CarriedActor {
    pub id: u32,
    pub actor_type: i32,
    pub number: u32,
    pub frame_id: Option<u32>,
    pub frame_name: String,
    pub own_frame: bool,
    pub saved_parent: Option<u32>,
    pub pos: Vec3,
    pub dir: Vec3,
    pub rot_up: Vec3,
    pub alive: bool,
    pub energy: f32,
    pub max_energy: f32,
    pub ammo: u32,
    pub spare_ammo: i32,
    pub inventory_items: Vec<u32>,
    pub weapon_model_id: Option<u32>,
    pub alpha_objects: Vec<u32>,
    pub seat: i32,
    pub seats: Vec<Option<u32>>,
    pub speed_limit: f32,
    pub reset_speed_mps: Option<f32>,
    pub calmed_steps: u32,
    pub sounds_enabled: bool,
    pub colls_active: bool,
    pub controls_locked_seq: Vec<bool>,
}

impl Default for CarriedActor {
    fn default() -> Self {
        Self {
            id: 0,
            actor_type: ACTOR_ACTOR,
            number: 0,
            frame_id: None,
            frame_name: String::new(),
            own_frame: false,
            saved_parent: None,
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            rot_up: Vec3::new(0.0, 1.0, 0.0),
            alive: true,
            energy: 200.0,
            max_energy: 200.0,
            ammo: 0,
            spare_ammo: 0,
            inventory_items: Vec::new(),
            weapon_model_id: None,
            alpha_objects: Vec::new(),
            seat: 0,
            seats: Vec::new(),
            speed_limit: 1000.0,
            reset_speed_mps: None,
            calmed_steps: 0,
            sounds_enabled: false,
            colls_active: false,
            controls_locked_seq: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MissionTransitionState {
    pub new_mission: String,
    pub new_mission_entry: String,
    pub new_mission_pos: Vec3,
    pub new_mission_rot: [Vec3; 2],
    pub new_mission_speed_kmh: f32,
    pub new_mission_actors: [Option<CarriedActor>; 2],
    pub new_mission_existing_actors: Vec<CarriedActor>,
    pub entry_matrix: Option<Mat4>,
    pub indicator_show_flags: u32,
    pub hud_ammo: (u32, i32),
    pub hud_lives: u32,
    pub radar_cars: Vec<u32>,
    pub stolen_car: Option<u32>,
    pub carried_actors: Vec<u32>,
    pub active_actors: Vec<u32>,
    pub game_player: Option<u32>,
    pub camera_player: Option<u32>,
    pub camera_car: Option<u32>,
    pub camera_mode_changed: bool,
    pub loaded_collision: Option<String>,
    pub opened_mission: Option<String>,
    pub log: Vec<String>,
}

/// Port of `InternMissionInit` (`Game.exe` RVA `0x1bd910`, `game/Main.cpp`).
///
/// Executes a `CHANGE_MISSION` transition: reloads the target mission & collision tree,
/// strips existing mission players when carrying actors through an entry point, resolves
/// car name conflicts with `"_"`, transforms carried placement by the entry frame matrix,
/// updates indicators, seat ownership, vehicle initial speed, and camera binding.
pub fn intern_mission_init(state: &mut MissionTransitionState) {
    state.log.push("igraph.Clear+Present".to_string());
    let klz_path = format!("missions\\{}\\tree.klz", state.new_mission);

    if state.new_mission_entry.is_empty() {
        state.log.push("game.Done".to_string());
        state.log.push("mission.Close".to_string());
        state.opened_mission = Some(state.new_mission.clone());
        state.loaded_collision = Some(klz_path);
        state.log.push("game.Init".to_string());
        return;
    }

    // Detach primary carried actor from old mission.
    if let Some(ref mut primary) = state.new_mission_actors[0] {
        match primary.actor_type {
            ACTOR_PLAYER => primary.colls_active = false,
            ACTOR_CAR => {
                primary.sounds_enabled = false;
                state.log.push("car.DeactivateForTransition".to_string());
            }
            _ => {}
        }
    }

    // Preserve player inventory across mission reload.
    let mut saved_inventory: Option<Vec<u32>> = None;
    for act in state.new_mission_actors.iter_mut().flatten() {
        if act.actor_type == ACTOR_PLAYER {
            saved_inventory = Some(std::mem::take(&mut act.inventory_items));
            break;
        }
    }

    state.log.push("game.Done".to_string());
    state.log.push("mission.Close".to_string());
    state.opened_mission = Some(state.new_mission.clone());
    state.loaded_collision = Some(klz_path);

    // Delete the new mission's own player actors.
    state
        .new_mission_existing_actors
        .retain(|a| a.actor_type != ACTOR_PLAYER);

    // Append '_' to carried car frame name if the new mission already has a frame of that name.
    if let Some(ref mut primary) = state.new_mission_actors[0] {
        if primary.actor_type == ACTOR_CAR && primary.frame_id.is_some() {
            let collides = state
                .new_mission_existing_actors
                .iter()
                .any(|a| a.frame_id.is_some() && a.frame_name == primary.frame_name);
            if collides {
                primary.frame_name.push('_');
            }
        }
    }

    state.log.push("game.Init".to_string());
    state.carried_actors.clear();
    state.active_actors.clear();

    for act in state.new_mission_actors.iter_mut().flatten() {
        state.carried_actors.push(act.id);
        if act.actor_type != ACTOR_CAR {
            act.own_frame = true;
        }
        act.saved_parent = None;
    }

    // Restore player inventory.
    if let Some(inv) = saved_inventory {
        for act in state.new_mission_actors.iter_mut().flatten() {
            if act.actor_type == ACTOR_PLAYER {
                act.inventory_items = inv;
                if state.game_player.is_none() {
                    if let Some(w) = act.weapon_model_id {
                        if !act.alpha_objects.contains(&w) {
                            act.alpha_objects.push(w);
                        }
                    }
                }
                break;
            }
        }
    }

    // Place primary carried actor at entry frame transform.
    let secondary_id = state.new_mission_actors[1].as_ref().map(|a| a.id);
    let secondary_seat = state.new_mission_actors[1].as_ref().map_or(0, |a| a.seat);
    let secondary_ammo = state.new_mission_actors[1]
        .as_ref()
        .map(|a| (a.ammo, a.spare_ammo));

    if let Some(ref mut primary) = state.new_mission_actors[0] {
        if primary.frame_id.is_some() {
            if let Some(mut m) = state.entry_matrix {
                let world_pos = state.new_mission_pos.transform_by(&m);
                state.new_mission_pos = world_pos;
                primary.pos = world_pos;
                m.rows[3][0] = 0.0;
                m.rows[3][1] = 0.0;
                m.rows[3][2] = 0.0;
                state.new_mission_rot[0] = state.new_mission_rot[0].rotate_by_matrix(&m);
                state.new_mission_rot[1] = state.new_mission_rot[1].rotate_by_matrix(&m);
                primary.dir = state.new_mission_rot[0];
                primary.rot_up = state.new_mission_rot[1];
            }
            state.indicator_show_flags &= !INDF_MAP;
            match primary.actor_type {
                ACTOR_PLAYER => {
                    state.indicator_show_flags &= !INDF_TACHOMETR;
                    primary.controls_locked_seq.push(true);
                    primary.controls_locked_seq.push(false);
                    primary.colls_active = true;
                    state.hud_ammo = (primary.ammo, primary.spare_ammo);
                }
                ACTOR_CAR => {
                    primary.sounds_enabled = true;
                    for seat_owner in &mut primary.seats {
                        if *seat_owner != secondary_id {
                            *seat_owner = None;
                        }
                    }
                    if secondary_seat == 0 {
                        state.indicator_show_flags |= INDF_RADAR | INDF_TACHOMETR;
                    }
                    state.indicator_show_flags &= !INDF_CROSSHAIR;
                    state.radar_cars.push(primary.id);
                    state.stolen_car = Some(primary.id);
                    if primary.speed_limit < 800.0 {
                        state.indicator_show_flags |= INDF_SPEED_LIMITER;
                    }
                    if let Some((ammo, spare)) = secondary_ammo {
                        state.hud_ammo = (ammo, spare);
                    }
                }
                _ => {}
            }
        }
    }

    // Activate carried actors in the new mission.
    for act in state.new_mission_actors.iter_mut().flatten() {
        state.active_actors.push(act.id);
        if act.actor_type == ACTOR_PLAYER {
            let raw = if act.max_energy.is_finite() && act.max_energy > MRG_ZERO {
                ((act.energy / act.max_energy) * 100.0).clamp(0.0, 100.0) as u32
            } else {
                0
            };
            let lives = if act.alive && raw < 1 { 1 } else { raw };
            state.hud_lives = lives;
            state.game_player = Some(act.id);
            state.camera_player = Some(act.id);
        }
        act.number |= ACTOR_NUMBER_CARRIED;
    }

    if let Some(ref mut primary) = state.new_mission_actors[0] {
        if primary.actor_type == ACTOR_CAR {
            if state.new_mission_speed_kmh.is_finite() && state.new_mission_speed_kmh > 0.0 {
                primary.reset_speed_mps = Some(state.new_mission_speed_kmh / 3.6);
            } else if state.new_mission_speed_kmh == 0.0 {
                primary.reset_speed_mps = Some(0.0);
                primary.calmed_steps = 20;
            }
            state.camera_car = Some(primary.id);
        }
    }

    state.camera_mode_changed = true;
    for slot in &mut state.new_mission_actors {
        if let Some(act) = slot.take() {
            state.new_mission_existing_actors.push(act);
        }
    }
}

// ============================================================================
// 8. World-Space Debug Lines (`game/g_lines.cpp`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Debug, Clone, Default)]
pub struct LineBuffer {
    pub verts: Vec<LVertex>,
    pub num_lines: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineDrawCall {
    pub world_matrix: Mat4,
    pub primitive_type: u32,
    pub num_prims: usize,
    pub stream_type: u32,
    pub texture_id: Option<u32>,
    pub verts: Vec<LVertex>,
}

/// Port of `AddLine` (`Game.exe` RVA `0x1d6e50`, `game/g_lines.cpp`).
pub fn add_line(buf: &mut LineBuffer, from: Vec3, to: Vec3, color: u32, color_to: u32) {
    if buf.num_lines >= MAX_LINES {
        return;
    }
    buf.num_lines += 1;
    buf.verts.push(LVertex {
        x: from.x,
        y: from.y,
        z: from.z,
        color,
        u: 0.0,
        v: 0.0,
    });
    buf.verts.push(LVertex {
        x: to.x,
        y: to.y,
        z: to.z,
        color: if color_to != 0 { color_to } else { color },
        u: 0.0,
        v: 0.0,
    });
}

/// Port of `DrawLines` (`Game.exe` RVA `0x1d6ee0`, `game/g_lines.cpp`).
pub fn draw_lines(buf: &LineBuffer, out: &mut Vec<LineDrawCall>) {
    let prims = buf.num_lines.min(buf.verts.len() / 2);
    if prims == 0 {
        return;
    }
    let count = prims * 2;
    out.push(LineDrawCall {
        world_matrix: Mat4::IDENTITY,
        primitive_type: PT_LINELIST,
        num_prims: prims,
        stream_type: LS3D_STREAM_LVERTEX,
        texture_id: None,
        verts: buf.verts[..count].to_vec(),
    });
}

/// Port of `ClearLines` (`Game.exe` RVA `0x1d6f30`, `game/g_lines.cpp`).
pub fn clear_lines(buf: &mut LineBuffer) {
    buf.num_lines = 0;
    buf.verts.clear();
}

// ============================================================================
// 9. Menu 2D Primitive Drawing & Viewport (`game/ui/g_menu.cpp`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub color: u32,
    pub specular: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuRect {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuDrawCall {
    pub texture_id: Option<u32>,
    pub primitive_type: u32,
    pub num_prims: u32,
    pub stream_type: u32,
    pub verts: Vec<TlVertex>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ls3dViewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub min_z: f32,
    pub max_z: f32,
}

#[derive(Debug, Clone)]
pub struct MenuGraphicsContext {
    pub screen_width: i32,
    pub screen_height: i32,
    pub current_viewport: Ls3dViewport,
    pub states: DriverRenderStates,
    pub draws: Vec<MenuDrawCall>,
}

impl Default for MenuGraphicsContext {
    fn default() -> Self {
        Self {
            screen_width: 800,
            screen_height: 600,
            current_viewport: Ls3dViewport::default(),
            states: DriverRenderStates::default(),
            draws: Vec::new(),
        }
    }
}

fn tlv(x: f32, y: f32, color: u32, u: f32, v: f32) -> TlVertex {
    TlVertex {
        x,
        y,
        z: 0.0,
        rhw: 1.0,
        color,
        specular: 0,
        u,
        v,
    }
}

fn tlv_bevel(x: f32, y: f32, color: u32) -> TlVertex {
    TlVertex {
        x,
        y,
        z: 0.5,
        rhw: 2.0,
        color,
        specular: 0,
        u: 0.0,
        v: 0.0,
    }
}

/// Port of `Line` (`Game.exe` RVA `0x1e8d60`, `game/ui/g_menu.cpp`).
pub fn menu_line(gfx: &mut MenuGraphicsContext, rect: MenuRect, color: u32) {
    let verts = vec![
        tlv(rect.x, rect.y, color, 0.0, 0.0),
        tlv(rect.x + rect.sx, rect.y + rect.sy, color, 0.0, 0.0),
    ];
    gfx.draws.push(MenuDrawCall {
        texture_id: None,
        primitive_type: PT_LINELIST,
        num_prims: 1,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts,
    });
}

/// Port of `Rectangle` (`Game.exe` RVA `0x1e8e00`, `game/ui/g_menu.cpp`).
pub fn menu_rectangle(gfx: &mut MenuGraphicsContext, rect: MenuRect, color: u32) {
    let verts = vec![
        tlv(rect.x, rect.y, color, 0.0, 0.0),
        tlv(rect.x + rect.sx, rect.y, color, 0.0, 0.0),
        tlv(rect.x + rect.sx, rect.y + rect.sy, color, 0.0, 0.0),
        tlv(rect.x, rect.y + rect.sy, color, 0.0, 0.0),
        tlv(rect.x, rect.y, color, 0.0, 0.0),
    ];
    gfx.draws.push(MenuDrawCall {
        texture_id: None,
        primitive_type: PT_LINESTRIP,
        num_prims: 4,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts,
    });
}

/// Port of `RectangleFilled` (`Game.exe` RVA `0x1e8f60`, `game/ui/g_menu.cpp`).
pub fn menu_rectangle_filled(
    gfx: &mut MenuGraphicsContext,
    rect: MenuRect,
    color: u32,
    texture_id: Option<u32>,
) {
    let verts = vec![
        tlv(rect.x, rect.y, color, 0.0, 0.0),
        tlv(rect.x + rect.sx, rect.y, color, 1.0, 0.0),
        tlv(rect.x, rect.y + rect.sy, color, 0.0, 1.0),
        tlv(rect.x + rect.sx, rect.y + rect.sy, color, 1.0, 1.0),
    ];
    gfx.draws.push(MenuDrawCall {
        texture_id,
        primitive_type: PT_TRIANGLESTRIP,
        num_prims: 2,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts,
    });
}

/// Port of `RectangleProgress` (`Game.exe` RVA `0x1e9080`, `game/ui/g_menu.cpp`).
pub fn menu_rectangle_progress(
    gfx: &mut MenuGraphicsContext,
    rect: MenuRect,
    color: u32,
    part: f32,
    texture_id: Option<u32>,
) {
    let p = if part.is_finite() { part } else { 0.0 };
    let verts = vec![
        tlv(rect.x, rect.y, color, 0.0, 0.0),
        tlv(rect.x + rect.sx * p, rect.y, color, p, 0.0),
        tlv(rect.x, rect.y + rect.sy, color, 0.0, 1.0),
        tlv(rect.x + rect.sx * p, rect.y + rect.sy, color, p, 1.0),
    ];
    gfx.draws.push(MenuDrawCall {
        texture_id,
        primitive_type: PT_TRIANGLESTRIP,
        num_prims: 2,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts,
    });
}

/// Port of `RectangleBB` (`Game.exe` RVA `0x1e91b0`, `game/ui/g_menu.cpp`).
///
/// Emits two 4-line beveled border lists (outer + inner) with `z = 0.5, rhw = 2.0`
/// and exact pixel corner offsets to avoid corner overlap.
pub fn menu_rectangle_bb(gfx: &mut MenuGraphicsContext, rect: MenuRect, style: u32) {
    let (outer_tl, outer_br) = if (style & BEVEL_OUTER_SUNK) != 0 {
        (BEVEL_COLOR_DARK, BEVEL_COLOR_LIGHT)
    } else {
        (BEVEL_COLOR_LIGHT, BEVEL_COLOR_DARK)
    };
    let outer_verts = vec![
        tlv_bevel(rect.x + 1.0, rect.y, outer_tl),
        tlv_bevel(rect.x + rect.sx, rect.y, outer_tl),
        tlv_bevel(rect.x, rect.y, outer_tl),
        tlv_bevel(rect.x, rect.y + rect.sy, outer_tl),
        tlv_bevel(rect.x + rect.sx, rect.y + 1.0, outer_br),
        tlv_bevel(rect.x + rect.sx, rect.y + rect.sy, outer_br),
        tlv_bevel(rect.x + 1.0, rect.y + rect.sy, outer_br),
        tlv_bevel(rect.x + rect.sx + 1.0, rect.y + rect.sy, outer_br),
    ];
    gfx.draws.push(MenuDrawCall {
        texture_id: None,
        primitive_type: PT_LINELIST,
        num_prims: 4,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts: outer_verts,
    });

    let (inner_tl, inner_br) = if (style & BEVEL_INNER_SUNK) != 0 {
        (BEVEL_COLOR_DARK, BEVEL_COLOR_LIGHT)
    } else {
        (BEVEL_COLOR_LIGHT, BEVEL_COLOR_DARK)
    };
    let inner_verts = vec![
        tlv_bevel(rect.x + 2.0, rect.y + 1.0, inner_tl),
        tlv_bevel(rect.x + rect.sx - 1.0, rect.y + 1.0, inner_tl),
        tlv_bevel(rect.x + 1.0, rect.y + 1.0, inner_tl),
        tlv_bevel(rect.x + 1.0, rect.y + rect.sy - 1.0, inner_tl),
        tlv_bevel(rect.x + rect.sx - 1.0, rect.y + 2.0, inner_br),
        tlv_bevel(rect.x + rect.sx - 1.0, rect.y + rect.sy - 1.0, inner_br),
        tlv_bevel(rect.x + 2.0, rect.y + rect.sy - 1.0, inner_br),
        tlv_bevel(rect.x + rect.sx, rect.y + rect.sy - 1.0, inner_br),
    ];
    gfx.draws.push(MenuDrawCall {
        texture_id: None,
        primitive_type: PT_LINELIST,
        num_prims: 4,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts: inner_verts,
    });
}

/// Port of `Triangle` (`Game.exe` RVA `0x1e9690`, `game/ui/g_menu.cpp`).
pub fn menu_triangle(gfx: &mut MenuGraphicsContext, rect: MenuRect, direction: u32, color: u32) {
    let verts = match direction {
        TRIANGLE_UP => vec![
            tlv(rect.x + rect.sx, rect.y + rect.sy, color, 1.0, 0.0),
            tlv(rect.x, rect.y + rect.sy, color, 0.0, 0.0),
            tlv(rect.x + rect.sx * 0.5, rect.y, color, 0.0, 1.0),
        ],
        TRIANGLE_DOWN => vec![
            tlv(rect.x, rect.y, color, 0.0, 0.0),
            tlv(rect.x + rect.sx, rect.y, color, 1.0, 0.0),
            tlv(rect.x + rect.sx * 0.5, rect.y + rect.sy, color, 0.0, 1.0),
        ],
        TRIANGLE_RIGHT => vec![
            tlv(rect.x, rect.y, color, 0.0, 0.0),
            tlv(rect.x + rect.sx, rect.y + rect.sy * 0.5, color, 1.0, 0.0),
            tlv(rect.x, rect.y + rect.sy, color, 0.0, 1.0),
        ],
        TRIANGLE_LEFT => vec![
            tlv(rect.x + rect.sx, rect.y, color, 1.0, 0.0),
            tlv(rect.x + rect.sx, rect.y + rect.sy, color, 0.0, 1.0),
            tlv(rect.x, rect.y + rect.sy * 0.5, color, 0.0, 0.0),
        ],
        _ => vec![TlVertex::default(); 3],
    };
    gfx.draws.push(MenuDrawCall {
        texture_id: None,
        primitive_type: PT_TRIANGLELIST,
        num_prims: 1,
        stream_type: LS3D_STREAM_TLVERTEX,
        verts,
    });
}

/// Port of `SetViewport` (`Game.exe` RVA `0x1e98a0`, `game/ui/g_menu.cpp`).
pub fn set_viewport(gfx: &mut MenuGraphicsContext, x: i32, y: i32, sx: i32, sy: i32) {
    let scr_x = gfx.screen_width.max(0);
    let scr_y = gfx.screen_height.max(0);
    let vx = x.max(0);
    let vy = y.max(0);
    let mut vw = sx.max(0);
    let mut vh = sy.max(0);
    if vx.saturating_add(vw) > scr_x {
        vw = scr_x.saturating_sub(vx).max(0);
    }
    if vy.saturating_add(vh) > scr_y {
        vh = scr_y.saturating_sub(vy).max(0);
    }
    gfx.current_viewport = Ls3dViewport {
        x: vx as u32,
        y: vy as u32,
        width: vw as u32,
        height: vh as u32,
        min_z: 0.0,
        max_z: 1.0,
    };
    gfx.states.i3d_states.insert(RS_USEZB, 0);
}

// ============================================================================
// 10. Dubbing / Lip-Sync & Cutscene Morphs (`game/ui/g_dabing.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DabingSound {
    pub id: u32,
    pub playing: bool,
    pub curr_time: u32,
    pub released: bool,
    pub update_count: u32,
    pub on_calls: Vec<(bool, bool)>,
}

#[derive(Debug, Clone, Default)]
pub struct DabingChannel {
    pub has_data: bool,
    pub time: u32,
    pub fade_time: u32,
    pub state: i32,
    pub sound: Option<DabingSound>,
    pub speaker_frame: Option<u32>,
    pub face_frame: Option<u32>,
    pub target_n: Option<u32>,
    pub target_e: Option<u32>,
    pub weights: [f32; 6],
    pub blend: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DabingMorphObj {
    pub visual_frame_id: u32,
    pub duration: u32,
    pub time: u32,
    pub level: [[u8; 2]; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneDabingItem {
    pub time: u32,
    pub chanel: i32,
    pub speech: u32,
    pub frame_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutsceneMorphItem {
    pub time: u32,
    pub duration: u32,
    pub frame_name: String,
    pub level: [[u8; 2]; 2],
}

#[derive(Debug, Clone)]
pub struct DabingHumanActor {
    pub actor_id: u32,
    pub actor_type: i32,
    pub frame_id: Option<u32>,
    pub base_frame_id: Option<u32>,
    pub target_e: Option<u32>,
    pub target_n: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct DabingSystem {
    pub channels: Vec<DabingChannel>,
    pub active_morphs: Vec<DabingMorphObj>,
    pub actors: BTreeMap<u32, DabingHumanActor>,
    pub spoken_cutscene_log: Vec<(i32, u32, bool, u32)>,
}

impl Default for DabingSystem {
    fn default() -> Self {
        Self {
            channels: vec![DabingChannel::default(); NUM_DABING_CHANELS],
            active_morphs: Vec::new(),
            actors: BTreeMap::new(),
            spoken_cutscene_log: Vec::new(),
        }
    }
}

fn reset_face_weights(graph: &mut SceneFrameGraph, face_id: u32) {
    if let Some(face) = graph.frames.get_mut(&face_id) {
        for region in 0..3 {
            face.morph_weights[region] = [1.0, 0.0, 0.0, 0.0, 0.0];
        }
    }
}

fn apply_closed_mouth_weights(graph: &mut SceneFrameGraph, face_id: u32, w: &mut [f32; 6]) {
    reset_face_weights(graph, face_id);
    w[1] = 0.0;
    w[0] = 0.46;
    w[2] = 0.53;
    w[4] = 0.11;
    w[3] = 1.0;
    w[5] = 0.6;
    if let Some(face) = graph.frames.get_mut(&face_id) {
        face.morph_weights[0][0] = 0.0;
        face.morph_weights[0][1] = w[1] * w[0];
        face.morph_weights[0][2] = (1.0 - w[0]) * w[1];
        face.morph_weights[0][3] = (1.0 - w[2]) * (1.0 - w[1]);
        face.morph_weights[0][4] = (1.0 - w[1]) * w[2];
        face.morph_weights[1][0] = 0.0;
        face.morph_weights[1][1] = w[4] * w[3];
        face.morph_weights[1][2] = (1.0 - w[4]) * w[3];
        face.morph_weights[1][3] = 1.0 - w[3];
        face.morph_weights[2][0] = 0.0;
        face.morph_weights[2][1] = w[5] * w[3];
        face.morph_weights[2][2] = (1.0 - w[5]) * w[3];
        face.morph_weights[2][3] = 1.0 - w[3];
    }
}

fn dabing_set_human_internal(
    sys: &mut DabingSystem,
    graph: &mut SceneFrameGraph,
    chanel: i32,
    human: &DabingHumanActor,
) {
    let Ok(idx) = usize::try_from(chanel) else {
        return;
    };
    if idx >= sys.channels.len() {
        return;
    }
    let ch = &mut sys.channels[idx];
    ch.speaker_frame = human.frame_id;
    ch.target_e = human.target_e;
    ch.target_n = human.target_n;
    if let Some(base_id) = human.base_frame_id {
        let is_singlemorph = graph.frames.get(&base_id).is_some_and(|b| {
            b.frame_type == FRAME_VISUAL && b.visual_type == I3D_VISUAL_SINGLEMORPH
        });
        if is_singlemorph {
            ch.face_frame = Some(base_id);
            apply_closed_mouth_weights(graph, base_id, &mut ch.weights);
        } else {
            ch.face_frame = None;
        }
    } else {
        ch.face_frame = None;
    }
    ch.state = DABING_STATE_READY;
}

/// Port of `DabingSetModel` (`Game.exe` RVA `0x1f5210`, `game/ui/g_dabing.cpp`).
pub fn dabing_set_model(
    sys: &mut DabingSystem,
    graph: &mut SceneFrameGraph,
    chanel: i32,
    model_frame_id: Option<u32>,
) {
    let Ok(idx) = usize::try_from(chanel) else {
        return;
    };
    if idx >= sys.channels.len() {
        return;
    }
    let Some(model_id) = model_frame_id else {
        return;
    };
    let base_id = graph.find_child_by_name(model_id, "base").filter(|&bid| {
        graph.frames.get(&bid).is_some_and(|b| {
            b.frame_type == FRAME_VISUAL && b.visual_type == I3D_VISUAL_SINGLEMORPH
        })
    });
    let ch = &mut sys.channels[idx];
    ch.speaker_frame = Some(model_id);
    if let Some(bid) = base_id {
        ch.face_frame = Some(bid);
        ch.target_e = None;
        ch.target_n = None;
        reset_face_weights(graph, bid);
    } else {
        ch.face_frame = None;
    }
    ch.state = DABING_STATE_READY;
}

/// Port of `DabingInvalidate` (`Game.exe` RVA `0x1f53d0`, `game/ui/g_dabing.cpp`).
pub fn dabing_invalidate(
    sys: &mut DabingSystem,
    graph: &mut SceneFrameGraph,
    human_frame_id: Option<u32>,
) {
    let Some(h_frame) = human_frame_id else {
        return;
    };
    for ch in &mut sys.channels {
        if ch.speaker_frame != Some(h_frame) {
            continue;
        }
        if let Some(face_id) = ch.face_frame {
            reset_face_weights(graph, face_id);
        }
        if let Some(ref mut snd) = ch.sound {
            if ch.state != DABING_STATE_SCENE_SOUND {
                snd.released = true;
            }
        }
        *ch = DabingChannel::default();
    }
}

/// Port of `DabingLinkTargets` (`Game.exe` RVA `0x1f5b20`, `game/ui/g_dabing.cpp`).
pub fn dabing_link_targets(
    sys: &mut DabingSystem,
    graph: &mut SceneFrameGraph,
    chanel: i32,
    target_frame: Option<u32>,
    which: u32,
) {
    let Ok(idx) = usize::try_from(chanel) else {
        return;
    };
    if idx >= sys.channels.len() {
        return;
    }
    let (speaker, te, tn) = {
        let ch = &sys.channels[idx];
        (ch.speaker_frame, ch.target_e, ch.target_n)
    };
    if speaker.is_none() {
        return;
    }
    if let Some(te_id) = te {
        if (which & DABING_TARGET_E) != 0 {
            if let Some(frm) = graph.frames.get_mut(&te_id) {
                if let Some(parent_id) = target_frame {
                    frm.on = true;
                    frm.parent = Some(parent_id);
                    frm.pos = Vec3::ZERO;
                } else {
                    frm.on = false;
                }
                frm.update_count = frm.update_count.saturating_add(1);
            }
        }
    }
    if let Some(tn_id) = tn {
        if (which & DABING_TARGET_N) != 0 {
            if let Some(frm) = graph.frames.get_mut(&tn_id) {
                if let Some(parent_id) = target_frame {
                    frm.on = true;
                    frm.parent = Some(parent_id);
                    frm.pos = Vec3::ZERO;
                } else {
                    frm.on = false;
                }
                frm.update_count = frm.update_count.saturating_add(1);
            }
        }
    }
}

/// Port of `DabingStop` (`Game.exe` RVA `0x1f5cc0`, `game/ui/g_dabing.cpp`).
pub fn dabing_stop(sys: &mut DabingSystem, chanel: i32) {
    let Ok(idx) = usize::try_from(chanel) else {
        return;
    };
    if idx >= sys.channels.len() {
        return;
    }
    let ch = &mut sys.channels[idx];
    if ch.state == DABING_STATE_SCENE_SOUND {
        return;
    }
    if let Some(ref mut snd) = ch.sound {
        snd.playing = false;
        snd.on_calls.push((false, true));
    }
    ch.fade_time = 1;
    ch.state = DABING_STATE_FADING;
}

/// Port of `DabingUpdateFrames` (`Game.exe` RVA `0x1f5d10`, `game/ui/g_dabing.cpp`).
pub fn dabing_update_frames(sys: &DabingSystem, graph: &mut SceneFrameGraph) {
    for ch in &sys.channels {
        if let Some(tn_id) = ch.target_n {
            if let Some(frm) = graph.frames.get_mut(&tn_id) {
                if frm.on {
                    // Original calls SetPos(GetPos()) + Update() to mark the target dirty.
                    frm.update_count = frm.update_count.saturating_add(1);
                }
            }
        }
        if let Some(te_id) = ch.target_e {
            if let Some(frm) = graph.frames.get_mut(&te_id) {
                if frm.on {
                    // Original calls SetPos(GetPos()) + Update() to mark the target dirty.
                    frm.update_count = frm.update_count.saturating_add(1);
                }
            }
        }
    }
}

/// Port of `DabingPauseSounds` (`Game.exe` RVA `0x1f65e0`, `game/ui/g_dabing.cpp`).
pub fn dabing_pause_sounds(sys: &mut DabingSystem, pause: bool, _unused: bool) {
    for ch in &mut sys.channels {
        if pause {
            if ch.state != DABING_STATE_SCENE_SOUND {
                if let Some(ref mut snd) = ch.sound {
                    if snd.playing {
                        snd.playing = false;
                        snd.on_calls.push((false, true));
                        snd.update_count = snd.update_count.saturating_add(1);
                    }
                }
            }
        } else if ch.state == DABING_STATE_SPEAKING {
            if let Some(ref mut snd) = ch.sound {
                snd.playing = true;
                snd.on_calls.push((true, false));
                snd.on_calls.push((true, true));
                snd.curr_time = ch.time;
                snd.update_count = snd.update_count.saturating_add(1);
            }
        }
    }
}

/// Port of `DabingCutscene` (`Game.exe` RVA `0x1f6670`, `game/ui/g_dabing.cpp`).
pub fn dabing_cutscene(
    sys: &mut DabingSystem,
    graph: &mut SceneFrameGraph,
    item: &CutsceneDabingItem,
) {
    match item.speech {
        DABING_CUTSCENE_NONE => {}
        DABING_CUTSCENE_SPEAKER => {
            let Some(frm_id) = graph.find_frame_by_name(&item.frame_name, Some(FRAME_MODEL)) else {
                return;
            };
            let Some(slot) = graph
                .frames
                .get(&frm_id)
                .and_then(|f| f.user_data_actor_slot)
            else {
                return;
            };
            let Some(actor_id) = graph.actor_slots.get(slot).and_then(|s| *s) else {
                return;
            };
            let Some(actor) = sys.actors.get(&actor_id).cloned() else {
                return;
            };
            match actor.actor_type {
                ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_UNKNOWN_7 | ACTOR_ENTITY => {
                    dabing_set_human_internal(sys, graph, item.chanel, &actor);
                }
                ACTOR_ACTOR => {
                    if let Some(af_id) = actor.frame_id {
                        if graph
                            .frames
                            .get(&af_id)
                            .is_some_and(|f| f.frame_type == FRAME_MODEL)
                        {
                            dabing_set_model(sys, graph, item.chanel, Some(af_id));
                        }
                    }
                }
                _ => {}
            }
        }
        DABING_CUTSCENE_TARGETS | DABING_CUTSCENE_TARGET_N | DABING_CUTSCENE_TARGET_E => {
            let target = if !item.frame_name.is_empty() {
                graph.find_frame_by_name(&item.frame_name, None)
            } else {
                None
            };
            dabing_link_targets(sys, graph, item.chanel, target, item.speech);
        }
        speech_id => {
            if let Ok(idx) = usize::try_from(item.chanel) {
                if idx < sys.channels.len() {
                    sys.channels[idx].state = DABING_STATE_SPEAKING;
                    sys.channels[idx].time = 0;
                    sys.channels[idx].blend = 0.0;
                }
            }
            sys.spoken_cutscene_log
                .push((item.chanel, speech_id, true, DABING_KIND_CUTSCENE));
        }
    }
}

/// Port of `DabingCutsceneMorph` (`Game.exe` RVA `0x1f6760`, `game/ui/g_dabing.cpp`).
pub fn dabing_cutscene_morph(
    sys: &mut DabingSystem,
    graph: &SceneFrameGraph,
    item: &CutsceneMorphItem,
    time: u32,
) {
    let Some(frm_id) = graph.find_frame_by_name(&item.frame_name, Some(FRAME_VISUAL)) else {
        return;
    };
    let is_morph = graph
        .frames
        .get(&frm_id)
        .is_some_and(|f| f.visual_type == I3D_VISUAL_MORPH);
    if !is_morph {
        return;
    }
    sys.active_morphs.push(DabingMorphObj {
        visual_frame_id: frm_id,
        duration: item.duration,
        time: time.wrapping_sub(item.time),
        level: item.level,
    });
}

// ============================================================================
// 11. Credits Layout & Rendering (`game/ui/g_loadsave.cpp`)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CreditEntry {
    pub credit_type: u32,
    pub y: f32,
    pub title_id: u32,
    pub title: Option<String>,
    pub text: String,
    pub text2: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreditTextDraw {
    pub text: Option<String>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: u32,
    pub flags: u32,
    pub font: u32,
}

/// Port of `RenderOneCredit` (`Game.exe` RVA `0x20e160`, `game/ui/g_loadsave.cpp`).
pub fn render_one_credit(credit: &CreditEntry, time: f32, out: &mut Vec<CreditTextDraw>) {
    if !credit.y.is_finite() || !time.is_finite() {
        return;
    }
    let y = credit.y - time;
    if !y.is_finite() || y < -100.0 || y > 600.0 {
        return;
    }
    let mut push =
        |text: Option<String>, x: f32, y_pos: f32, w: f32, h: f32, flags: u32, font: u32| {
            out.push(CreditTextDraw {
                text,
                x,
                y: y_pos,
                width: w,
                height: h,
                color: 0xffff_ffff,
                flags,
                font,
            });
        };
    match credit.credit_type {
        CREDIT_HEADING => {
            push(
                credit.title.clone(),
                390.0,
                y + 30.0,
                20.0,
                30.0,
                OUTTEXT_CENTER,
                1,
            );
        }
        CREDIT_TITLE_NAME => {
            push(
                credit.title.clone(),
                390.0,
                y + 30.0,
                20.0,
                25.0,
                OUTTEXT_CENTER,
                1,
            );
            push(
                Some(credit.text.clone()),
                390.0,
                y + 60.0,
                20.0,
                25.0,
                OUTTEXT_CENTER,
                0,
            );
        }
        CREDIT_TITLE_BESIDE => {
            push(credit.title.clone(), 370.0, y, 20.0, 25.0, OUTTEXT_RIGHT, 1);
            push(Some(credit.text.clone()), 410.0, y + 2.0, 20.0, 20.0, 0, 0);
        }
        CREDIT_TWO_NAMES => {
            push(
                Some(credit.text.clone()),
                0.0,
                y,
                400.0,
                20.0,
                OUTTEXT_CENTER,
                0,
            );
            push(
                Some(credit.text2.clone()),
                400.0,
                y,
                400.0,
                20.0,
                OUTTEXT_CENTER,
                0,
            );
        }
        CREDIT_TITLE => {
            push(
                credit.title.clone(),
                390.0,
                y + 30.0,
                20.0,
                20.0,
                OUTTEXT_CENTER,
                1,
            );
        }
        CREDIT_NAME => {
            push(
                Some(credit.text.clone()),
                390.0,
                y,
                20.0,
                20.0,
                OUTTEXT_CENTER,
                0,
            );
        }
        CREDIT_HEADING_LINE => {
            push(
                credit.title.clone(),
                390.0,
                y,
                20.0,
                30.0,
                OUTTEXT_CENTER,
                1,
            );
        }
        _ => {
            // CREDIT_ROLE ('B') and any unknown letter.
            push(
                Some(credit.text.clone()),
                370.0,
                y,
                20.0,
                25.0,
                OUTTEXT_RIGHT,
                0,
            );
            push(Some(credit.text2.clone()), 410.0, y, 20.0, 25.0, 0, 0);
        }
    }
}

/// Port of `ParseCredits` (`Game.exe` RVA `0x20e630`, `game/ui/g_loadsave.cpp`).
pub fn parse_credits<F>(credits: &mut [CreditEntry], mut lookup_text: F)
where
    F: FnMut(u32) -> Option<String>,
{
    let mut y = 600.0f32;
    for entry in credits.iter_mut() {
        entry.title = lookup_text(entry.title_id);
        entry.y = y;
        y += match entry.credit_type {
            CREDIT_HEADING => 60.0,
            CREDIT_ROLE => 25.0,
            CREDIT_TITLE_NAME => 80.0,
            CREDIT_TITLE_BESIDE => 25.0,
            CREDIT_TWO_NAMES => 20.0,
            CREDIT_TITLE => 20.0,
            CREDIT_NAME => 25.0,
            CREDIT_HEADING_LINE => 30.0,
            _ => 30.0,
        };
    }
}

// ============================================================================
// 12. Material / Item / Particle / Voice Table Loader (`game/g_material.cpp`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FireAction {
    pub action: i32,
    pub time: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemDef {
    pub name: String,
    pub flags: u32,
    pub model: String,
    pub gun_anim: i32,
    pub fire_anim: i32,
    pub sound: u32,
    pub reload_sound: u32,
    pub kind: i32,
    pub ammo_max: u32,
    pub spare_max: u32,
    pub min_range: f32,
    pub best_range: f32,
    pub range: f32,
    pub power: f32,
    pub recoil: f32,
    pub accuracy: f32,
    pub fire: [FireAction; 6],
}

#[derive(Debug, Clone, PartialEq)]
pub struct MaterialDef {
    pub name: String,
    pub step_sound: i32,
    pub shot_sound: i32,
    pub cartridge_sound: i32,
    pub shell_sound: i32,
    pub strike_sounds: [i32; 3],
    pub hole: i32,
    pub particle: i32,
    pub friction: f32,
    pub bounce: f32,
    pub bump_flat_max: f32,
    pub bump_flat_min: f32,
    pub bump_len_max: f32,
    pub bump_len_min: f32,
    pub bump_height_max: f32,
    pub wheel_fast_particle: i32,
    pub wheel_particle: i32,
    pub body_particle: i32,
    pub grenade_sound: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleDef {
    pub name: String,
    pub emit_time: u32,
    pub emit_time_rnd: u32,
    pub life_time: u32,
    pub life_time_rnd: u32,
    pub grow_1: f32,
    pub grow_2: f32,
    pub pos_rnd: f32,
    pub dir_rnd: f32,
    pub dir_time: u32,
    pub dir_time_rnd: u32,
    pub dir_time_stray: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub velocity: [f32; 3],
    pub velocity_end: [f32; 3],
    pub flags: u32,
    pub max_particles: i32,
    pub velocity_world: bool,
    pub velocity_end_world: bool,
    pub rot_speed_1: f32,
    pub rot_speed_2: f32,
    pub scale: f32,
    pub color: [f32; 3],
    pub color_end: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceDef {
    pub priority: u32,
    pub sounds: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct MaterialTables {
    pub game_item_table: Vec<ItemDef>,
    pub material_list: Vec<MaterialDef>,
    pub game_particle_table: Vec<ParticleDef>,
    pub game_voices: Vec<VoiceDef>,
}

fn read_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn read_u16_le(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([bytes[off], bytes[off + 1]])
}

fn read_u32_le(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn read_i32_le(bytes: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn read_f32_le(bytes: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

fn parse_item_def(rec: &[u8]) -> ItemDef {
    let mut fire = [FireAction::default(); 6];
    for (i, slot) in fire.iter_mut().enumerate() {
        let base = 0x8c + i * 8;
        slot.action = read_i32_le(rec, base);
        slot.time = read_u16_le(rec, base + 4);
    }
    ItemDef {
        name: read_cstr(&rec[0x00..0x20]),
        flags: read_u32_le(rec, 0x20),
        model: read_cstr(&rec[0x24..0x4c]),
        gun_anim: read_i32_le(rec, 0x4c),
        fire_anim: read_i32_le(rec, 0x50),
        sound: read_u32_le(rec, 0x54),
        reload_sound: read_u32_le(rec, 0x58),
        kind: read_i32_le(rec, 0x5c),
        ammo_max: read_u32_le(rec, 0x60),
        spare_max: read_u32_le(rec, 0x64),
        min_range: read_f32_le(rec, 0x6c),
        best_range: read_f32_le(rec, 0x70),
        range: read_f32_le(rec, 0x74),
        power: read_f32_le(rec, 0x78),
        recoil: read_f32_le(rec, 0x84),
        accuracy: read_f32_le(rec, 0x88),
        fire,
    }
}

fn parse_material_def(rec: &[u8]) -> MaterialDef {
    MaterialDef {
        name: read_cstr(&rec[0x00..0x20]),
        step_sound: read_i32_le(rec, 0x20),
        shot_sound: read_i32_le(rec, 0x24),
        cartridge_sound: read_i32_le(rec, 0x28),
        shell_sound: read_i32_le(rec, 0x2c),
        strike_sounds: [
            read_i32_le(rec, 0x30),
            read_i32_le(rec, 0x34),
            read_i32_le(rec, 0x38),
        ],
        hole: read_i32_le(rec, 0x3c),
        particle: read_i32_le(rec, 0x40),
        friction: read_f32_le(rec, 0x108),
        bounce: read_f32_le(rec, 0x10c),
        bump_flat_max: read_f32_le(rec, 0x110),
        bump_flat_min: read_f32_le(rec, 0x114),
        bump_len_max: read_f32_le(rec, 0x118),
        bump_len_min: read_f32_le(rec, 0x11c),
        bump_height_max: read_f32_le(rec, 0x120),
        wheel_fast_particle: read_i32_le(rec, 0x124),
        wheel_particle: read_i32_le(rec, 0x128),
        body_particle: read_i32_le(rec, 0x12c),
        grenade_sound: read_i32_le(rec, 0x130),
    }
}

fn parse_particle_def(rec: &[u8]) -> ParticleDef {
    ParticleDef {
        name: read_cstr(&rec[0x00..0x20]),
        emit_time: read_u32_le(rec, 0x20),
        emit_time_rnd: read_u32_le(rec, 0x24),
        life_time: read_u32_le(rec, 0x28),
        life_time_rnd: read_u32_le(rec, 0x2c),
        grow_1: read_f32_le(rec, 0x30),
        grow_2: read_f32_le(rec, 0x34),
        pos_rnd: read_f32_le(rec, 0x38),
        dir_rnd: read_f32_le(rec, 0x3c),
        dir_time: read_u32_le(rec, 0x40),
        dir_time_rnd: read_u32_le(rec, 0x44),
        dir_time_stray: read_f32_le(rec, 0x48),
        fade_in: read_f32_le(rec, 0x4c),
        fade_out: read_f32_le(rec, 0x50),
        velocity: [
            read_f32_le(rec, 0x54),
            read_f32_le(rec, 0x58),
            read_f32_le(rec, 0x5c),
        ],
        velocity_end: [
            read_f32_le(rec, 0x60),
            read_f32_le(rec, 0x64),
            read_f32_le(rec, 0x68),
        ],
        flags: read_u32_le(rec, 0x6c),
        max_particles: read_i32_le(rec, 0x70),
        velocity_world: rec[0x74] != 0,
        velocity_end_world: rec[0x75] != 0,
        rot_speed_1: read_f32_le(rec, 0x7c),
        rot_speed_2: read_f32_le(rec, 0x80),
        scale: read_f32_le(rec, 0x84),
        color: [
            read_f32_le(rec, 0x8c),
            read_f32_le(rec, 0x90),
            read_f32_le(rec, 0x94),
        ],
        color_end: [
            read_f32_le(rec, 0x98),
            read_f32_le(rec, 0x9c),
            read_f32_le(rec, 0xa0),
        ],
    }
}

fn parse_voice_def(rec: &[u8]) -> VoiceDef {
    let priority = read_u32_le(rec, 0x00);
    let mut sounds = Vec::with_capacity(40);
    for i in 0..40 {
        sounds.push(read_u32_le(rec, 0x04 + i * 4));
    }
    VoiceDef { priority, sounds }
}

fn parse_table<T, F>(data: &[u8], stride: usize, parse: F) -> Option<Vec<T>>
where
    F: Fn(&[u8]) -> T,
{
    let count = data.len() / stride;
    if count > MAX_MATERIAL_TABLE_RECORDS {
        return None;
    }
    let mut staged = Vec::with_capacity(count);
    for chunk in data.chunks_exact(stride) {
        staged.push(parse(chunk));
    }
    Some(staged)
}

/// Port of `LoadMaterialsFromBin` (`Game.exe` RVA `0x20f5c0`, `game/g_material.cpp`).
///
/// Loads `tables\predmety.def`, `tables\materials.def`, `tables\particles.def`, and
/// `tables\voices.def` in exact original order. Returns `false` if any file is missing
/// or exceeds defensive record caps, preserving previously loaded tables on early failure.
pub fn load_materials_from_bin<'a, F>(tables: &mut MaterialTables, mut read_file: F) -> bool
where
    F: FnMut(&str) -> Option<&'a [u8]>,
{
    let Some(items_bytes) = read_file("tables\\predmety.def") else {
        return false;
    };
    let Some(items) = parse_table(items_bytes, ITEM_DEF_SIZE, parse_item_def) else {
        return false;
    };

    let Some(mats_bytes) = read_file("tables\\materials.def") else {
        return false;
    };
    let Some(mats) = parse_table(mats_bytes, MATERIAL_DEF_SIZE, parse_material_def) else {
        return false;
    };

    let Some(parts_bytes) = read_file("tables\\particles.def") else {
        return false;
    };
    let Some(parts) = parse_table(parts_bytes, PARTICLE_DEF_SIZE, parse_particle_def) else {
        return false;
    };

    let Some(voices_bytes) = read_file("tables\\voices.def") else {
        return false;
    };
    let Some(voices) = parse_table(voices_bytes, VOICE_DEF_SIZE, parse_voice_def) else {
        return false;
    };

    tables.game_item_table = items;
    tables.material_list = mats;
    tables.game_particle_table = parts;
    tables.game_voices = voices;

    true
}

/// Port of `UnloadMaterials` (`Game.exe` RVA `0x20f780`, `game/g_material.cpp`).
pub fn unload_materials(tables: &mut MaterialTables) {
    tables.game_item_table.clear();
    tables.material_list.clear();
    tables.game_particle_table.clear();
    tables.game_voices.clear();
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prusecik_usecek_crossing_parallel_and_bounds() {
        let mut hit = Vec2::default();
        let q = Segment2DQuery {
            p: Vec2::new(0.0, 0.0),
            p_dir: Vec2::new(4.0, 4.0),
            q: Vec2::new(0.0, 4.0),
            q_dir: Vec2::new(4.0, -4.0),
            t_min: 0.0,
            t_max: 1.0,
            s_min: 0.0,
            s_max: 1.0,
        };
        assert!(prusecik_usecek(&q, &mut hit));
        assert!((hit.x - 2.0).abs() < 1e-5);
        assert!((hit.y - 2.0).abs() < 1e-5);

        // Vertical second segment (q_dir.x == 0, exercises q_dir.y branch).
        let q_vert = Segment2DQuery {
            p: Vec2::new(0.0, 1.0),
            p_dir: Vec2::new(4.0, 0.0),
            q: Vec2::new(2.0, 0.0),
            q_dir: Vec2::new(0.0, 4.0),
            t_min: 0.0,
            t_max: 1.0,
            s_min: 0.0,
            s_max: 1.0,
        };
        assert!(prusecik_usecek(&q_vert, &mut hit));
        assert!((hit.x - 2.0).abs() < 1e-5);
        assert!((hit.y - 1.0).abs() < 1e-5);

        // Parallel & NaN guards.
        let q_par = Segment2DQuery {
            q_dir: Vec2::new(4.0, 4.0),
            ..q
        };
        assert!(!prusecik_usecek(&q_par, &mut hit));
        let q_nan = Segment2DQuery {
            p: Vec2::new(f32::NAN, 0.0),
            ..q
        };
        assert!(!prusecik_usecek(&q_nan, &mut hit));
    }

    #[test]
    fn test_compress_roundtrip_runs_escape_and_corruption_guards() {
        // Long runs (> 255), short runs (1..=3), and all 256 byte values.
        let mut src = Vec::new();
        src.extend(std::iter::repeat_n(b'A', 300));
        src.extend_from_slice(&[1, 2, 2, 3, 3, 3, 4, 4, 4, 4]);
        for b in 0u8..=255 {
            src.push(b);
        }
        let packed = compress(&src, false).expect("compress");
        assert!(packed.len() >= COMPRESS_HEADER_SIZE);
        assert_eq!(
            u32::from_le_bytes([packed[0], packed[1], packed[2], packed[3]]),
            COMPRESS_MAGIC
        );
        let unpacked = compress(&packed, true).expect("decompress");
        assert_eq!(unpacked, src);

        // Empty input round-trip.
        let empty_packed = compress(&[], false).expect("compress empty");
        assert_eq!(empty_packed.len(), COMPRESS_HEADER_SIZE);
        assert_eq!(
            compress(&empty_packed, true).expect("decompress empty"),
            Vec::<u8>::new()
        );

        // Bad magic, truncated stream, and runaway declared size rejected.
        let mut bad = packed.clone();
        bad[0] ^= 0xff;
        assert!(compress(&bad, true).is_none());
        assert!(compress(&packed[..5], true).is_none());
        let mut oom = empty_packed.clone();
        oom[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(compress(&oom, true).is_none());
    }

    #[test]
    fn test_prepare_glass_single_object_groups_by_parent_and_reverses_winding() {
        let mut dice = GlassDice::default();
        let make_shard = |id: u32, parent: Option<u32>, pos: Vec3| GlassShard {
            frame_id: id,
            parent_id: parent,
            pos,
            world_matrix: Mat4::from_pos_dir(pos, Vec3::new(0.0, 0.0, 1.0), 0.0),
            material_id: 77,
            verts: [
                GlassVertex {
                    pos: Vec3::new(0.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    u: 0.0,
                    v: 0.0,
                },
                GlassVertex {
                    pos: Vec3::new(1.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    u: 1.0,
                    v: 0.0,
                },
                GlassVertex {
                    pos: Vec3::new(0.0, 1.0, 0.0),
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    u: 0.0,
                    v: 1.0,
                },
            ],
            released: false,
        };
        dice.objs
            .push(make_shard(1, Some(10), Vec3::new(0.0, 0.0, 0.0)));
        dice.objs
            .push(make_shard(2, Some(10), Vec3::new(2.0, 4.0, 6.0)));
        dice.objs
            .push(make_shard(3, Some(20), Vec3::new(5.0, 0.0, 0.0)));

        assert!(prepare_glass_single_object(&mut dice));
        assert_eq!(dice.frames.len(), 2);
        assert!(dice
            .objs
            .iter()
            .all(|o| o.released && o.parent_id.is_none()));

        let parent10 = dice
            .frames
            .iter()
            .find(|f| f.parent_id == Some(10))
            .expect("parent 10 merged");
        assert_eq!(parent10.material_id, 77);
        assert!((parent10.pos.x - 1.0).abs() < 1e-5);
        assert!((parent10.pos.y - 2.0).abs() < 1e-5);
        assert!((parent10.pos.z - 3.0).abs() < 1e-5);
        assert_eq!(parent10.faces.len(), 2);
        assert_eq!(parent10.faces[0].vi, [2, 1, 0]);
        assert_eq!(parent10.faces[1].vi, [5, 4, 3]);
        assert_eq!(parent10.verts.len(), 6);
        assert_eq!(parent10.mesh_flags & MESHF_ENVMAP, 0);
    }

    #[test]
    fn test_winstuff_helpers() {
        let mut host = WinHost {
            has_igraph: true,
            main_hwnd: Some(0x1234),
            dialog_responses: vec![IDYES, IDNO, IDCANCEL, IDRETRY, 999],
            ..WinHost::default()
        };
        assert_eq!(
            msg_box(&mut host, "t", "c", MSGBOX_YESNO),
            MSGBOX_RETURN_YES
        );
        assert_eq!(
            msg_box(&mut host, "t", "c", MSGBOX_YESNOCANCEL),
            MSGBOX_RETURN_NO
        );
        assert_eq!(
            msg_box(&mut host, "t", "c", MSGBOX_OKCANCEL),
            MSGBOX_RETURN_CANCEL
        );
        assert_eq!(
            msg_box(&mut host, "t", "c", MSGBOX_RETRYCANCEL),
            MSGBOX_RETURN_YES
        );
        assert_eq!(msg_box(&mut host, "t", "c", MSGBOX_OK), -1);
        assert_eq!(host.message_box_log[0].hwnd, 0x1234);
        assert_eq!(host.message_box_log[0].style, MB_YESNO);

        // LoadResString UTF-8 safe truncation.
        host.resource_strings
            .insert((1, IDS_APP_TITLE), "Mafia\u{00e9}Game".to_string());
        let mut out = String::new();
        let n = load_res_string(&host, 1, IDS_APP_TITLE, &mut out, 7);
        assert_eq!(n, 5);
        assert_eq!(out, "Mafia");

        // SetWindowIcon.
        host.resource_icons.insert((1, IDI_MAFIA), 0xbeef);
        assert!(set_window_icon(&mut host, 1, 0x1234));
        assert_eq!(
            host.window_class_longs.get(&(0x1234, GCL_HICON)),
            Some(&0xbeef)
        );

        // FindGameFile & CheckCD & WaitForCD.
        host.mounted_drives = vec!['D'];
        host.existing_files
            .push("D:\\MafiaGame\\a1.dta".to_string());
        assert_eq!(
            find_game_file(&mut host, "a1.dta"),
            Some("D:\\MafiaGame\\a1.dta".to_string())
        );
        assert!(check_cd(&mut host));

        // WaitForCD retry then insert.
        let mut host2 = WinHost {
            has_igraph: true,
            mounted_drives: vec!['E'],
            dialog_responses: vec![IDRETRY],
            delayed_cd_insert: Some((2, "E:\\MafiaEN\\MafiaGame\\a1.dta".to_string())),
            ..WinHost::default()
        };
        assert!(wait_for_cd(&mut host2));
        assert_eq!(host2.present_count, 1);

        // WaitForCD cancel.
        let mut host3 = WinHost {
            dialog_responses: vec![IDCANCEL],
            ..WinHost::default()
        };
        assert!(!wait_for_cd(&mut host3));
    }

    #[test]
    fn test_cb_alpha_and_cb_del_alpha() {
        let mut g = SceneFrameGraph::default();
        g.insert_frame(SceneFrame {
            id: 1,
            frame_type: FRAME_MODEL,
            children: vec![2, 3],
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 2,
            frame_type: FRAME_VISUAL,
            visual_type: I3D_VISUAL_OBJECT,
            children: vec![4],
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 3,
            frame_type: FRAME_VISUAL,
            visual_type: I3D_VISUAL_MORPH,
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 4,
            frame_type: FRAME_VISUAL,
            visual_type: I3D_VISUAL_OBJECT,
            ..SceneFrame::default()
        });

        let mut objs = Vec::new();
        cb_alpha(&g, 1, &mut objs);
        cb_alpha(&g, 1, &mut objs); // no duplicates
        assert_eq!(objs, vec![2, 4]);

        cb_del_alpha(&g, 2, &mut objs);
        assert!(objs.is_empty());
    }

    #[test]
    fn test_explosion_apply_and_new_frame_actor() {
        let mut g = SceneFrameGraph::default();
        g.insert_frame(SceneFrame {
            id: 10,
            frame_type: FRAME_MODEL,
            world_pos: Vec3::new(5.0, 0.0, 0.0),
            children: vec![11],
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 11,
            frame_type: FRAME_JOINT,
            world_pos: Vec3::new(5.0, 1.5, 0.0),
            ..SceneFrame::default()
        });

        let mut act = ExplosionActor {
            frame_id: 10,
            hits: Vec::new(),
        };
        let params = ExplosionParams {
            dist2: 25.0,
            pos: Vec3::ZERO,
            range: 10.0,
            power: 100.0,
        };
        // Root occluded (y == 0), joint child visible (y > 1).
        let applied = explosion_apply(&g, &mut act, &params, |_from, dir| dir.y < 1.0);
        assert!(applied);
        assert_eq!(act.hits.len(), 1);
        assert_eq!(act.hits[0].hit_type, HIT_EXPLOSION);
        assert!((act.hits[0].damage - 50.0).abs() < 1e-4);

        // Fully occluded -> no hit.
        let mut act2 = ExplosionActor {
            frame_id: 10,
            hits: Vec::new(),
        };
        assert!(!explosion_apply(&g, &mut act2, &params, |_, _| true));
        assert!(act2.hits.is_empty());

        // NewFrameActor allocates once and reuses slot.
        let slot1 = new_frame_actor(&mut g, 10).expect("slot");
        let slot2 = new_frame_actor(&mut g, 10).expect("slot reuse");
        assert_eq!(slot1, slot2);
        assert_eq!(g.actor_slots.len(), 1);
    }

    #[test]
    fn test_main_system_init_close_wbuffer_joy_and_errors() {
        let mut rt = SystemRuntime::default();
        rt.win_host.mounted_drives = vec!['C'];
        rt.win_host
            .existing_files
            .push("C:\\MafiaGame\\a1.dta".to_string());
        rt.win_host
            .resource_strings
            .insert((42, IDS_APP_TITLE), "Mafia".to_string());
        rt.virtual_files
            .insert("tables\\version.txt".to_string(), b"en".to_vec());
        rt.virtual_files
            .insert("patch\\version.txt".to_string(), b"en".to_vec());
        rt.joy.joy_base_available = true;
        rt.joy.device_count = 2;
        rt.joy.create_joy_ok = vec![true, false];
        rt.menu_choices = vec![MAINMENU_CREDITS, MAINMENU_TUTORIAL, MAINMENU_QUIT];

        assert_eq!(game_main(&mut rt, 42), 0);
        assert_eq!(rt.app_name, "Mafia");
        assert_eq!(rt.selected_language, u32::from_le_bytes([b'n', b'e', 0, 0]));
        assert_eq!(rt.played_logos.len(), 3);
        assert_eq!(rt.joy.released_device_count, 2);
        assert_eq!(rt.joy.base_release_count, 1);
        assert!(!rt.driver_active && !rt.igraph_active && !rt.isound_active);
        assert!(rt.lifecycle_log.iter().any(|s| s == "ExecuteCredits"));
        assert!(rt
            .lifecycle_log
            .iter()
            .any(|s| s == "GameLoopSingle(tutorial)"));

        // SetWBuffer checks both `on` and `setting.w_buffer`.
        let mut states = DriverRenderStates::default();
        let mut settings = GameSettings::default();
        set_w_buffer(&mut states, &settings, true);
        assert_eq!(states.i3d_states.get(&RS_WBUFFER), Some(&1));
        settings.w_buffer = false;
        set_w_buffer(&mut states, &settings, true);
        assert_eq!(states.i3d_states.get(&RS_WBUFFER), Some(&0));

        // InitErrorMessageBox formats specific & unknown codes.
        let mut host = WinHost::default();
        let m1 = init_error_message_box(&mut host, I3DERR_FILECORRUPTED, 4200);
        assert_eq!(m1, "error: #4210\r\nFile corupted...");
        let m2 = init_error_message_box(&mut host, 0xdead_beef, 4200);
        assert_eq!(m2, "error: 0x08X\r\nUnknown graph init error...");
    }

    #[test]
    fn test_intern_mission_init_car_and_player_transition() {
        let car = CarriedActor {
            id: 100,
            actor_type: ACTOR_CAR,
            number: 5,
            frame_id: Some(10),
            frame_name: "taxi".to_string(),
            seats: vec![Some(200), Some(999)],
            speed_limit: 16.0,
            ..CarriedActor::default()
        };
        let player = CarriedActor {
            id: 200,
            actor_type: ACTOR_PLAYER,
            number: 1,
            frame_id: Some(20),
            frame_name: "Tommy".to_string(),
            alive: true,
            energy: 0.5,
            max_energy: 200.0,
            ammo: 7,
            spare_ammo: 28,
            inventory_items: vec![9, 10],
            weapon_model_id: Some(55),
            seat: 0,
            ..CarriedActor::default()
        };
        let mut st = MissionTransitionState {
            new_mission: "mise02".to_string(),
            new_mission_entry: "entry_a".to_string(),
            new_mission_pos: Vec3::new(1.0, 2.0, 3.0),
            new_mission_rot: [Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 1.0, 0.0)],
            new_mission_speed_kmh: 36.0,
            new_mission_actors: [Some(car), Some(player)],
            new_mission_existing_actors: vec![
                CarriedActor {
                    id: 1,
                    actor_type: ACTOR_PLAYER,
                    frame_id: Some(1),
                    frame_name: "OldPlayer".to_string(),
                    ..CarriedActor::default()
                },
                CarriedActor {
                    id: 2,
                    actor_type: ACTOR_CAR,
                    frame_id: Some(2),
                    frame_name: "taxi".to_string(),
                    ..CarriedActor::default()
                },
            ],
            entry_matrix: Some(Mat4::from_pos_dir(
                Vec3::new(10.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
                0.0,
            )),
            indicator_show_flags: INDF_MAP | INDF_CROSSHAIR,
            ..MissionTransitionState::default()
        };

        intern_mission_init(&mut st);
        assert_eq!(st.opened_mission.as_deref(), Some("mise02"));
        assert_eq!(
            st.loaded_collision.as_deref(),
            Some("missions\\mise02\\tree.klz")
        );
        assert_eq!(st.hud_lives, 1); // alive human never 0
        assert_eq!(st.hud_ammo, (7, 28));
        assert_eq!(st.indicator_show_flags & INDF_MAP, 0);
        assert_eq!(st.indicator_show_flags & INDF_CROSSHAIR, 0);
        assert_ne!(st.indicator_show_flags & INDF_RADAR, 0);
        assert_ne!(st.indicator_show_flags & INDF_SPEED_LIMITER, 0);
        assert_eq!(st.camera_car, Some(100));
        assert_eq!(st.camera_player, Some(200));
        assert!(st.camera_mode_changed);

        let moved_car = st
            .new_mission_existing_actors
            .iter()
            .find(|a| a.id == 100)
            .expect("carried car");
        assert_eq!(moved_car.frame_name, "taxi_");
        assert_eq!(moved_car.seats, vec![Some(200), None]);
        assert!((moved_car.reset_speed_mps.unwrap() - 10.0).abs() < 1e-4);
        assert_ne!(moved_car.number & ACTOR_NUMBER_CARRIED, 0);
    }

    #[test]
    fn test_debug_lines_and_menu_primitives() {
        let mut lb = LineBuffer::default();
        add_line(
            &mut lb,
            Vec3::ZERO,
            Vec3::new(1.0, 2.0, 3.0),
            0xff00_ff00,
            0,
        );
        add_line(
            &mut lb,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            0xffff_0000,
            0xff00_00ff,
        );
        assert_eq!(lb.num_lines, 2);
        assert_eq!(lb.verts[1].color, 0xff00_ff00);
        assert_eq!(lb.verts[3].color, 0xff00_00ff);

        let mut line_calls = Vec::new();
        draw_lines(&lb, &mut line_calls);
        assert_eq!(line_calls.len(), 1);
        assert_eq!(line_calls[0].num_prims, 2);
        clear_lines(&mut lb);
        assert_eq!(lb.num_lines, 0);
        draw_lines(&lb, &mut line_calls);
        assert_eq!(line_calls.len(), 1);

        let mut gfx = MenuGraphicsContext::default();
        let r = MenuRect {
            x: 10.0,
            y: 20.0,
            sx: 100.0,
            sy: 40.0,
        };
        menu_line(&mut gfx, r, 0xffff_ffff);
        menu_rectangle(&mut gfx, r, 0xffff_ffff);
        menu_rectangle_filled(&mut gfx, r, 0xffff_ffff, Some(5));
        menu_rectangle_progress(&mut gfx, r, 0xffff_ffff, 0.5, Some(6));
        menu_rectangle_bb(&mut gfx, r, BEVEL_OUTER_SUNK);
        menu_triangle(&mut gfx, r, TRIANGLE_UP, 0xff11_2233);
        menu_triangle(&mut gfx, r, TRIANGLE_LEFT, 0xff11_2233);
        set_viewport(&mut gfx, -10, 50, 900, 700);
        assert_eq!(gfx.draws.len(), 8);
        assert!((gfx.draws[3].verts[1].x - 60.0).abs() < 1e-5);
        assert!((gfx.draws[3].verts[1].u - 0.5).abs() < 1e-5);
        assert_eq!(gfx.draws[4].verts[0].color, BEVEL_COLOR_DARK);
        assert_eq!(gfx.draws[5].verts[0].color, BEVEL_COLOR_LIGHT);
        assert_eq!(gfx.current_viewport.x, 0);
        assert_eq!(gfx.current_viewport.y, 50);
        assert_eq!(gfx.current_viewport.width, 800);
        assert_eq!(gfx.current_viewport.height, 550);
        assert_eq!(gfx.states.i3d_states.get(&RS_USEZB), Some(&0));
    }

    #[test]
    fn test_dabing_helpers() {
        let mut g = SceneFrameGraph::default();
        g.insert_frame(SceneFrame {
            id: 1,
            name: "Tommy".to_string(),
            frame_type: FRAME_MODEL,
            children: vec![2],
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 2,
            name: "base".to_string(),
            frame_type: FRAME_VISUAL,
            visual_type: I3D_VISUAL_SINGLEMORPH,
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 3,
            name: "targetE".to_string(),
            frame_type: FRAME_DUMMY,
            on: false,
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 4,
            name: "targetN".to_string(),
            frame_type: FRAME_DUMMY,
            on: false,
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 5,
            name: "LookAt".to_string(),
            frame_type: FRAME_DUMMY,
            ..SceneFrame::default()
        });
        g.insert_frame(SceneFrame {
            id: 6,
            name: "FaceMorph".to_string(),
            frame_type: FRAME_VISUAL,
            visual_type: I3D_VISUAL_MORPH,
            ..SceneFrame::default()
        });

        let slot = new_frame_actor(&mut g, 1).unwrap();
        g.actor_slots[slot] = Some(10);

        let mut sys = DabingSystem::default();
        sys.actors.insert(
            10,
            DabingHumanActor {
                actor_id: 10,
                actor_type: ACTOR_PLAYER,
                frame_id: Some(1),
                base_frame_id: Some(2),
                target_e: Some(3),
                target_n: Some(4),
            },
        );

        // DabingCutscene: speaker -> targets -> speak -> morph
        dabing_cutscene(
            &mut sys,
            &mut g,
            &CutsceneDabingItem {
                time: 0,
                chanel: 0,
                speech: DABING_CUTSCENE_SPEAKER,
                frame_name: "Tommy".to_string(),
            },
        );
        assert_eq!(sys.channels[0].state, DABING_STATE_READY);
        assert_eq!(sys.channels[0].face_frame, Some(2));

        dabing_cutscene(
            &mut sys,
            &mut g,
            &CutsceneDabingItem {
                time: 10,
                chanel: 0,
                speech: DABING_CUTSCENE_TARGETS,
                frame_name: "LookAt".to_string(),
            },
        );
        assert!(g.frames[&3].on && g.frames[&3].parent == Some(5));
        assert!(g.frames[&4].on && g.frames[&4].parent == Some(5));

        dabing_update_frames(&sys, &mut g);
        assert_eq!(g.frames[&3].update_count, 2);
        assert_eq!(g.frames[&4].update_count, 2);

        dabing_cutscene(
            &mut sys,
            &mut g,
            &CutsceneDabingItem {
                time: 20,
                chanel: 0,
                speech: 12345,
                frame_name: String::new(),
            },
        );
        assert_eq!(sys.channels[0].state, DABING_STATE_SPEAKING);
        sys.channels[0].time = 400;
        sys.channels[0].sound = Some(DabingSound {
            id: 99,
            playing: true,
            ..DabingSound::default()
        });

        dabing_pause_sounds(&mut sys, true, false);
        assert!(!sys.channels[0].sound.as_ref().unwrap().playing);
        dabing_pause_sounds(&mut sys, false, false);
        assert!(sys.channels[0].sound.as_ref().unwrap().playing);
        assert_eq!(sys.channels[0].sound.as_ref().unwrap().curr_time, 400);

        dabing_stop(&mut sys, 0);
        assert_eq!(sys.channels[0].state, DABING_STATE_FADING);
        assert_eq!(sys.channels[0].fade_time, 1);

        dabing_invalidate(&mut sys, &mut g, Some(1));
        assert_eq!(sys.channels[0].state, DABING_STATE_FREE);
        assert!((g.frames[&2].morph_weights[0][0] - 1.0).abs() < 1e-6);

        dabing_set_model(&mut sys, &mut g, 2, Some(1));
        assert_eq!(sys.channels[2].face_frame, Some(2));
        assert_eq!(sys.channels[2].state, DABING_STATE_READY);

        dabing_cutscene_morph(
            &mut sys,
            &g,
            &CutsceneMorphItem {
                time: 100,
                duration: 500,
                frame_name: "FaceMorph".to_string(),
                level: [[0, 1], [2, 3]],
            },
            150,
        );
        assert_eq!(sys.active_morphs.len(), 1);
        assert_eq!(sys.active_morphs[0].time, 50);
    }

    #[test]
    fn test_parse_and_render_credits() {
        let mut credits = vec![
            CreditEntry {
                credit_type: CREDIT_HEADING,
                title_id: 1,
                ..CreditEntry::default()
            },
            CreditEntry {
                credit_type: CREDIT_ROLE,
                text: "Lead".to_string(),
                text2: "Daniel".to_string(),
                ..CreditEntry::default()
            },
            CreditEntry {
                credit_type: CREDIT_TITLE_NAME,
                title_id: 2,
                text: "Tommy".to_string(),
                ..CreditEntry::default()
            },
            CreditEntry {
                credit_type: CREDIT_HEADING_LINE,
                title_id: 3,
                ..CreditEntry::default()
            },
        ];
        parse_credits(&mut credits, |id| Some(format!("T{id}")));
        assert!((credits[0].y - 600.0).abs() < 1e-5);
        assert!((credits[1].y - 660.0).abs() < 1e-5);
        assert!((credits[2].y - 685.0).abs() < 1e-5);
        assert!((credits[3].y - 765.0).abs() < 1e-5);

        let mut draws = Vec::new();
        for c in &credits {
            render_one_credit(c, 200.0, &mut draws);
        }
        // 1 (heading) + 2 (role) + 2 (title_name) + 1 (heading_line) = 6 draws
        assert_eq!(draws.len(), 6);
        assert_eq!(draws[0].text.as_deref(), Some("T1"));
        assert!((draws[0].y - 430.0).abs() < 1e-5);
        assert_eq!(draws[5].text.as_deref(), Some("T3"));
        assert!((draws[5].y - 565.0).abs() < 1e-5);
    }

    #[test]
    fn test_load_and_unload_materials_from_bin() {
        let mut item_rec = vec![0u8; ITEM_DEF_SIZE];
        item_rec[..9].copy_from_slice(b"Colt 1911");
        item_rec[0x20..0x24].copy_from_slice(&0x20u32.to_le_bytes());
        item_rec[0x60..0x64].copy_from_slice(&7u32.to_le_bytes());
        item_rec[0x78..0x7c].copy_from_slice(&35.0f32.to_le_bytes());

        let mut mat_rec = vec![0u8; MATERIAL_DEF_SIZE];
        mat_rec[..6].copy_from_slice(b"Asfalt");
        mat_rec[0x108..0x10c].copy_from_slice(&0.85f32.to_le_bytes());

        let mut part_rec = vec![0u8; PARTICLE_DEF_SIZE];
        part_rec[..5].copy_from_slice(b"smoke");
        part_rec[0x20..0x24].copy_from_slice(&50u32.to_le_bytes());
        part_rec[0x74] = 1;

        let mut voice_rec = vec![0u8; VOICE_DEF_SIZE];
        voice_rec[0..4].copy_from_slice(&50u32.to_le_bytes());
        voice_rec[4..8].copy_from_slice(&1001u32.to_le_bytes());

        let mut files: HashMap<&str, Vec<u8>> = HashMap::new();
        files.insert("tables\\predmety.def", item_rec);
        files.insert("tables\\materials.def", mat_rec);
        files.insert("tables\\particles.def", part_rec);
        files.insert("tables\\voices.def", voice_rec);

        let mut tables = MaterialTables::default();
        assert!(load_materials_from_bin(&mut tables, |p| files
            .get(p)
            .map(Vec::as_slice)));
        assert_eq!(tables.game_item_table.len(), 1);
        assert_eq!(tables.game_item_table[0].name, "Colt 1911");
        assert_eq!(tables.game_item_table[0].ammo_max, 7);
        assert_eq!(tables.material_list[0].name, "Asfalt");
        assert!((tables.material_list[0].friction - 0.85).abs() < 1e-5);
        assert_eq!(tables.game_particle_table[0].emit_time, 50);
        assert!(tables.game_particle_table[0].velocity_world);
        assert_eq!(tables.game_voices[0].priority, 50);
        assert_eq!(tables.game_voices[0].sounds[0], 1001);

        unload_materials(&mut tables);
        assert!(tables.game_item_table.is_empty());
        assert!(tables.material_list.is_empty());
        assert!(tables.game_particle_table.is_empty());
        assert!(tables.game_voices.is_empty());

        // Missing file returns false.
        assert!(!load_materials_from_bin(&mut tables, |_| None));
    }

    #[test]
    fn test_load_materials_from_bin_atomic_on_partial_failure() {
        let mut orig_item = vec![0u8; ITEM_DEF_SIZE];
        orig_item[..4].copy_from_slice(b"Orig");
        let mut orig_mat = vec![0u8; MATERIAL_DEF_SIZE];
        orig_mat[..4].copy_from_slice(b"Wood");
        let mut orig_part = vec![0u8; PARTICLE_DEF_SIZE];
        orig_part[..4].copy_from_slice(b"dust");
        let mut orig_voice = vec![0u8; VOICE_DEF_SIZE];
        orig_voice[0..4].copy_from_slice(&7u32.to_le_bytes());

        let mut initial_files: HashMap<&str, Vec<u8>> = HashMap::new();
        initial_files.insert("tables\\predmety.def", orig_item);
        initial_files.insert("tables\\materials.def", orig_mat);
        initial_files.insert("tables\\particles.def", orig_part);
        initial_files.insert("tables\\voices.def", orig_voice);

        let mut tables = MaterialTables::default();
        assert!(load_materials_from_bin(&mut tables, |p| initial_files
            .get(p)
            .map(Vec::as_slice)));

        // Replace first 3 tables with new data, omit voices.def -> must fail atomically.
        let mut new_item = vec![0u8; ITEM_DEF_SIZE];
        new_item[..3].copy_from_slice(b"New");
        let mut new_mat = vec![0u8; MATERIAL_DEF_SIZE];
        new_mat[..5].copy_from_slice(b"Steel");
        let mut new_part = vec![0u8; PARTICLE_DEF_SIZE];
        new_part[..4].copy_from_slice(b"fire");

        let mut partial_files: HashMap<&str, Vec<u8>> = HashMap::new();
        partial_files.insert("tables\\predmety.def", new_item);
        partial_files.insert("tables\\materials.def", new_mat);
        partial_files.insert("tables\\particles.def", new_part);

        assert!(!load_materials_from_bin(&mut tables, |p| partial_files
            .get(p)
            .map(Vec::as_slice)));
        assert_eq!(tables.game_item_table[0].name, "Orig");
        assert_eq!(tables.material_list[0].name, "Wood");
        assert_eq!(tables.game_particle_table[0].name, "dust");
        assert_eq!(tables.game_voices[0].priority, 7);
    }

    #[test]
    fn test_compress_255_escape_run_no_spurious_zero_packet() {
        // Every byte 0..=255 occurs >= 255 times; byte 0x00 occurs exactly 255*2 times
        // while 0x01..=0xFF occur 256*2 times, so `esc` is guaranteed to be 0x00.
        // Start with exact 255-byte run of 0x00 followed by other bytes.
        let mut src = vec![0x00u8; 255];
        for b in 1u8..=255u8 {
            src.extend(std::iter::repeat_n(b, 512));
        }
        // End with exact 255-byte run of 0x00 (tests tail flush as well).
        src.extend(std::iter::repeat_n(0x00u8, 255));

        let packed = compress(&src, false).expect("compress");
        assert_eq!(packed[12], 0x00);
        // Each 255-byte run of 0x00 encodes to 3 bytes; each 512-byte run of b encodes to
        // 255 (3B) + 255 (3B) + 2 (2B) = 8 bytes. Total payload = 3 + 255*8 + 3 = 2046 bytes.
        assert_eq!(packed.len(), COMPRESS_HEADER_SIZE + 3 + 255 * 8 + 3);
        let payload = &packed[COMPRESS_HEADER_SIZE..];
        assert!(
            !payload.windows(3).any(|w| w == [0x00, 0x00, 0x00]),
            "spurious [esc, esc, 0] packet emitted"
        );
        let unpacked = compress(&packed, true).expect("decompress");
        assert_eq!(unpacked, src);
    }

    #[test]
    fn test_draw_lines_clamps_prims_and_avoids_overflow() {
        let buf = LineBuffer {
            num_lines: usize::MAX,
            verts: vec![LVertex::default(); 3],
        };
        let mut calls = Vec::new();
        draw_lines(&buf, &mut calls);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].num_prims, 1);
        assert_eq!(calls[0].verts.len(), 2);

        let too_short = LineBuffer {
            num_lines: 4,
            verts: vec![LVertex::default(); 1],
        };
        let mut calls_short = Vec::new();
        draw_lines(&too_short, &mut calls_short);
        assert!(calls_short.is_empty());
    }
}
