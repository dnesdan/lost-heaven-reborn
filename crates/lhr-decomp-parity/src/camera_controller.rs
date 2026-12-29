#![forbid(unsafe_code)]
//! `G_Camera` controller — ported from `mafia-re` (`game/camera/g_camera.h`,
//! `game/camera/g_camera.cpp`, `game/tools.h`).
//!
//! Covers all 20 assigned `G_Camera` functions from `Game.exe`:
//! - Construction / lifecycle: `G_Camera::G_Camera` (`new`), `G_Camera::~G_Camera`
//!   (`destroy`), `G_Camera::GameDone` (`game_done`)
//! - Accessors / flags: `G_Camera::GetCar` (`get_car`), `G_Camera::GetMode`
//!   (`get_mode`), `G_Camera::SetModeChanged` (`set_mode_changed`)
//! - Positioning & filtering: `G_Camera::WantPosCar` (`want_pos_car`),
//!   `G_Camera::WantPos` (`want_pos`)
//! - Free-look orientation: `G_Camera::FreeLook` (`free_look`),
//!   `G_Camera::FreeLookBase` (`free_look_base`)
//! - Mode stack & scripted locks: `G_Camera::PushMode` (`push_mode`),
//!   `G_Camera::PopMode` (`pop_mode`), `G_Camera::LockAt` (`lock_at`),
//!   `G_Camera::CumNaNe` (`cum_na_ne`)
//! - Dialog framing: `G_Camera::DialogStart` (`dialog_start`),
//!   `G_Camera::DialogLook` (`dialog_look`), `G_Camera::DialogStop` (`dialog_stop`)
//! - Race cameras: `G_Camera::AddRaceCamera` (`add_race_camera`),
//!   `G_Camera::RemoveRaceCamera` (`remove_race_camera`),
//!   `G_Camera::InitRaceCameras` (`init_race_cameras`)

use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign};

/// Engine PI constant (`I3d_math.h`: `3.1415927f`, bit-identical to `std::f32::consts::PI`).
pub const PI: f32 = std::f32::consts::PI;
/// Engine zero-margin epsilon for vector normalization (`MRG_ZERO`).
pub const MRG_ZERO: f32 = 1e-8_f32;
/// `I3DLINK_UPDMATRIX` link flag used when attaching/detaching camera frames.
pub const I3DLINK_UPDMATRIX: u32 = 1;

// Camera mode identifiers (`g_camera.h`).
pub const CAMERA_P_BEHIND: u32 = 1;
pub const CAMERA_P_MOUSE: u32 = 2;
pub const CAMERA_P_IN: u32 = 3;
pub const CAMERA_CP_SNIPER: u32 = 5;
pub const CAMERA_DEATH: u32 = 6;
pub const CAMERA_C_BEHIND_HELLBOY: u32 = 7;
pub const CAMERA_C_BEHIND_EMETH: u32 = 8;
pub const CAMERA_C_BEHIND3: u32 = 9;
pub const CAMERA_C_AROUND: u32 = 10;
pub const CAMERA_C_BEHIND_HELLBOY_VELOCITY: u32 = 11;
pub const CAMERA_C_CHASE: u32 = 12;
pub const CAMERA_C_IN: u32 = 13;
pub const CAMERA_C_OVER: u32 = 14;
pub const CAMERA_C_ABOVE: u32 = 15;
pub const CAMERA_C_RAILWAY_IN: u32 = 17;
pub const CAMERA_ROUND: u32 = 18;
pub const CAMERA_C_DIALOG: u32 = 19;
pub const CAMERA_C_RACING: u32 = 20;
pub const CAMERA_C_LOOK_TO: u32 = 21;
pub const CAMERA_C_LOCK: u32 = 22;
pub const CAMERA_P_BEHIND_TRUCK: u32 = 23;
pub const CAMERA_MENU: u32 = 24;
pub const CAMERA_NEXT: u32 = u32::MAX;

// Profile-persisted camera ranges (`g_camera.h`).
pub const CAMERA_P_FIRST: u32 = CAMERA_P_BEHIND;
pub const CAMERA_P_END: u32 = 4;
pub const CAMERA_C_FIRST: u32 = CAMERA_C_BEHIND_HELLBOY;
pub const CAMERA_C_END: u32 = 16;

// LookAround directions (`g_camera.h`).
pub const LOOK_LEFT: i32 = -1;
pub const LOOK_AHEAD: i32 = 0;
pub const LOOK_RIGHT: i32 = 1;
pub const LOOK_BEHIND: i32 = 2;

// `S_camera_params::flags` (`g_camera.h`).
pub const CAMPF_INSIDE_VIEW: u32 = 1;
pub const CAMPF_HIDE_CAR: u32 = 2;
pub const CAMPF_EYES: u32 = 4;
pub const CAMPF_SCRIPTED: u32 = 8;

// `S_camera_params::values` indices (`g_camera.h`).
pub const CAMV_C_HEIGHT: usize = 0;
pub const CAMV_C_DOWN: usize = 1;
pub const CAMV_C_ALONG: usize = 2;
pub const CAMV_C_HEADING: usize = 3;
pub const CAMV_C_VELOCITY: usize = 4;
pub const CAMV_C_SIDE: usize = 6;
pub const CAMV_C_DISTANCE: usize = 7;

pub const CAMV_P_AHEAD: usize = 0;
pub const CAMV_P_HEIGHT: usize = 1;
pub const CAMV_P_BEHIND: usize = 2;
pub const CAMV_P_ABOVE: usize = 3;
pub const CAMV_P_ALONG: usize = 4;

pub const CAMV_POS_FILTER: usize = 8;
pub const CAMV_DIR_FILTER: usize = 9;

// Collision masks (`g_colls.h`).
pub const COLF_ALL: u32 = 0xffff_ffff;
pub const COLF2_SEE_THROUGH: u32 = 0x0010_0000;
pub const DYNCOLLF_UPPER: u32 = 0x0000_0002;
pub const DYNCOLLF_HUMAN: u32 = 0x0000_0100;

// Indicator flags (`g_indicators.h`).
pub const INDF_MENU: u32 = 0x0000_0001;
pub const INDF_CROSSHAIR: u32 = 0x0000_0020;
pub const INDF_SNIPER: u32 = 0x0002_0000;

// Matrox Parhelia multi-head modes (`g_indicators.h`).
pub const PARHELIA_NONE: u32 = 0;
pub const PARHELIA_DUAL: u32 = 1;
pub const PARHELIA_TRIPLE: u32 = 2;

/// Number of static camera parameter table entries (`g_camera.h`).
pub const NUM_CAMERAS: usize = 17;

/// Safety cap for stacked camera modes.
pub const MAX_PUSH_POP_DEPTH: usize = 1024;
/// Safety cap for registered race cameras.
pub const MAX_RACE_CAMERAS: usize = 4096;
/// Safety cap for participants in a dialog camera sequence.
pub const MAX_DIALOG_HUMANS: usize = 4096;

/// Ten-element camera parameter array alias (avoids raw `[T; N]` return types).
pub type CameraValues = [f32; 10];

/// Sanitize a floating-point scalar, mapping `NaN` / `Inf` to `fallback`.
#[inline]
fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// 3D vector mirroring `S_vector` (`I3d_math.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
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

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn zero() -> Self {
        Self::ZERO
    }

    #[inline]
    pub fn sanitized(self) -> Self {
        Self {
            x: sanitize_f32(self.x, 0.0),
            y: sanitize_f32(self.y, 0.0),
            z: sanitize_f32(self.z, 0.0),
        }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn square(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    /// Faithfully mirrors `S_vector::Normalize` (`I3d_math.h:239-257`), with
    /// non-finite guards.
    pub fn normalize_in_place(&mut self) {
        *self = self.sanitized();
        let sq = self.square();
        if !sq.is_finite() {
            *self = Self::new(0.0, 1.0, 0.0);
            return;
        }
        if (sq - 1.0).abs() < MRG_ZERO {
            return;
        }
        if sq < MRG_ZERO {
            if self.x != 0.0 {
                self.x = if self.x < 0.0 { -1.0 } else { 1.0 };
            } else if self.z != 0.0 {
                self.z = if self.z < 0.0 { -1.0 } else { 1.0 };
            } else {
                self.y = if self.y < 0.0 { -1.0 } else { 1.0 };
            }
            return;
        }
        let len = sq.sqrt();
        if len > 0.0 && len.is_finite() {
            let inv = 1.0 / len;
            self.x *= inv;
            self.y *= inv;
            self.z *= inv;
        }
    }

    #[inline]
    pub fn normalized(mut self) -> Self {
        self.normalize_in_place();
        self
    }
}

impl Default for Vec3 {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl AddAssign for Vec3 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl SubAssign for Vec3 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
        self.z -= rhs.z;
    }
}

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl MulAssign<f32> for Vec3 {
    #[inline]
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
        self.z *= rhs;
    }
}

/// Static camera preset descriptor (`S_camera_params`, `g_camera.h:112-119`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraParams {
    pub id: u32,
    pub next: u32,
    pub values: CameraValues,
    pub name: &'static str,
    pub flags: u32,
}

/// Shipped 17-entry `cameraParams` table (`g_camera.cpp:56-91`, `0x638700`).
pub const CAMERA_PARAMS: [CameraParams; NUM_CAMERAS] = [
    CameraParams {
        id: CAMERA_P_BEHIND,
        next: 0,
        values: [0.5, 0.31, 0.09, 0.09, 0.3, 0.5, 0.2, 0.1, 0.27, 0.27],
        name: "P Behind",
        flags: CAMPF_EYES,
    },
    CameraParams {
        id: CAMERA_P_IN,
        next: CAMERA_P_BEHIND,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "P In",
        flags: CAMPF_EYES,
    },
    CameraParams {
        id: CAMERA_DEATH,
        next: 0,
        values: [0.5, 0.29, 0.09, 0.09, 0.3, 0.5, 0.2, 0.1, 0.27, 0.27],
        name: "P Behind",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_BEHIND_HELLBOY_VELOCITY,
        next: CAMERA_C_OVER,
        values: [0.08, 0.14, 0.27, 0.35, 0.86, 0.4, 0.2, 0.6, 0.14, 0.54],
        name: "C Beh. Hellboy",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_BEHIND_HELLBOY,
        next: CAMERA_C_BEHIND_EMETH,
        values: [0.08, 0.14, 0.27, 0.35, 0.86, 0.4, 0.2, 0.6, 0.14, 0.54],
        name: "C Beh. Hellboy",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_BEHIND_EMETH,
        next: CAMERA_C_BEHIND3,
        values: [0.15, 0.05, 0.6, 0.2, 0.33, 0.33, 0.08, 0.65, 0.11, 0.28],
        name: "C Behind Emeth",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_BEHIND3,
        next: CAMERA_C_CHASE,
        values: [0.12, 0.02, 0.06, 0.5, 0.8, 0.36, 0.2, 1.0, 0.48, 0.2],
        name: "C Behind3",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_CHASE,
        next: CAMERA_C_IN,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C Chase",
        flags: CAMPF_HIDE_CAR,
    },
    CameraParams {
        id: CAMERA_C_IN,
        next: CAMERA_C_OVER,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C In",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_OVER,
        next: CAMERA_C_BEHIND_HELLBOY,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C Over",
        flags: 0,
    },
    CameraParams {
        id: CAMERA_C_RAILWAY_IN,
        next: 0,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C RailwayIn",
        flags: CAMPF_INSIDE_VIEW,
    },
    CameraParams {
        id: CAMERA_P_BEHIND_TRUCK,
        next: 0,
        values: [0.5, 0.21, 0.09, 0.09, 0.3, 0.5, 0.2, 0.1, 0.27, 0.27],
        name: "P Behind",
        flags: CAMPF_INSIDE_VIEW,
    },
    CameraParams {
        id: CAMERA_CP_SNIPER,
        next: 0,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "CP Sniper",
        flags: CAMPF_INSIDE_VIEW,
    },
    CameraParams {
        id: CAMERA_C_LOOK_TO,
        next: 0,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C LookTo",
        flags: CAMPF_SCRIPTED,
    },
    CameraParams {
        id: CAMERA_C_LOCK,
        next: 0,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C Lock",
        flags: CAMPF_SCRIPTED,
    },
    CameraParams {
        id: CAMERA_C_DIALOG,
        next: 0,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C Dialog",
        flags: CAMPF_SCRIPTED,
    },
    CameraParams {
        id: CAMERA_C_RACING,
        next: CAMERA_C_BEHIND_HELLBOY,
        values: [0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1],
        name: "C Racing",
        flags: 0,
    },
];

/// Saved camera state for `PushMode` / `PopMode` (`G_CameraPushPop`, `g_camera.h:16-21`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPushPop {
    pub mode: u32,
    pub fov: f32,
    pub ncp: f32,
    pub fcp: f32,
}

/// Race camera entry (`G_RaceCamera`, `g_camera.h:25-35`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaceCamera {
    pub id: u64,
    pub frame_pos: Vec3,
    pub unknown_4: f32,
    pub unknown_8: f32,
    pub unknown_c: f32,
    pub gate_from: i32,
    pub gate_to: i32,
}

impl RaceCamera {
    pub fn new(id: u64, frame_pos: Vec3) -> Self {
        Self {
            id,
            frame_pos,
            unknown_4: 70.0,
            unknown_8: 70.0,
            unknown_c: 1.0,
            gate_from: 0,
            gate_to: 0,
        }
    }
}

/// Circuit race camera node (`S_circuit_race_cam`, `racing.h:142-155`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircuitRaceCam {
    pub node_pos: Vec3,
    pub gate_from: u32,
    pub gate_to: u32,
}

/// Participant entry for dialog camera framing (`G_CameraDialog`, `g_camera.cpp:122-127`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraDialog {
    pub human_id: Option<u64>,
    pub unknown_4: Vec3,
    pub side: u32,
}

/// Relevant profile settings (`S_profile_settings`, `g_loadsave.h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraProfileSettings {
    pub camera: u32,
    pub car_camera: u32,
    pub aiming_sensitivity_x: f32,
    pub aiming_sensitivity_y: f32,
    pub mouse_inverted: bool,
}

impl Default for CameraProfileSettings {
    fn default() -> Self {
        Self {
            camera: CAMERA_P_BEHIND,
            car_camera: CAMERA_C_BEHIND_HELLBOY,
            aiming_sensitivity_x: 1.0,
            aiming_sensitivity_y: 1.0,
            mouse_inverted: false,
        }
    }
}

/// Orientation state of a swing-controlled frame (`swing_frame` / `backdrop_sector`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwingFrameState {
    pub dir: Vec3,
    pub up: Vec3,
    pub update_count: u64,
}

impl Default for SwingFrameState {
    fn default() -> Self {
        Self {
            dir: Vec3::new(0.0, 0.0, 1.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            update_count: 0,
        }
    }
}

impl SwingFrameState {
    pub fn set_dir1(&mut self, dir: Vec3, up: Vec3) {
        self.dir = dir.sanitized();
        self.up = up.sanitized();
    }

    pub fn update(&mut self) {
        self.update_count = self.update_count.saturating_add(1);
    }
}

/// Engine `I3D_camera` state tracked by `GCamera`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I3DCameraState {
    pub pos: Vec3,
    pub dir: Vec3,
    pub up: Vec3,
    pub world_pos: Vec3,
    pub world_dir: Vec3,
    pub fov: f32,
    pub ncp: f32,
    pub fcp: f32,
    pub aspect_ratio: f32,
    pub linked_frame: Option<u64>,
    pub link_flags: u32,
    pub update_count: u64,
}

impl Default for I3DCameraState {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            dir: Vec3::new(0.0, 0.0, 1.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            world_pos: Vec3::ZERO,
            world_dir: Vec3::new(0.0, 0.0, 1.0),
            fov: PI / 3.0,
            ncp: 0.25,
            fcp: 500.0,
            aspect_ratio: 4.0 / 3.0,
            linked_frame: None,
            link_flags: 0,
            update_count: 0,
        }
    }
}

impl I3DCameraState {
    pub fn set_pos(&mut self, pos: Vec3) {
        let p = pos.sanitized();
        self.pos = p;
        self.world_pos = p;
    }

    pub fn get_pos(&self) -> Vec3 {
        self.pos
    }

    pub fn get_world_pos(&self) -> Vec3 {
        self.world_pos
    }

    pub fn get_dir(&self) -> Vec3 {
        self.dir
    }

    pub fn get_world_dir(&self) -> Vec3 {
        self.world_dir
    }

    pub fn set_dir(&mut self, dir: Vec3, roll: f32) {
        let d = dir.normalized();
        let roll_s = sanitize_f32(roll, 0.0);
        self.dir = d;
        self.world_dir = d;
        if roll_s == 0.0 {
            self.up = Vec3::new(0.0, 1.0, 0.0);
        } else {
            self.up = Vec3::new(-roll_s.sin(), roll_s.cos(), 0.0);
        }
    }

    pub fn set_dir1(&mut self, dir: Vec3, up: Vec3) {
        let d = dir.normalized();
        self.dir = d;
        self.world_dir = d;
        self.up = up.sanitized();
    }

    pub fn set_fov(&mut self, fov: f32) {
        self.fov = sanitize_f32(fov, PI / 3.0);
    }

    pub fn get_fov(&self) -> f32 {
        self.fov
    }

    pub fn set_range(&mut self, ncp: f32, fcp: f32) {
        self.ncp = sanitize_f32(ncp, 0.25);
        self.fcp = sanitize_f32(fcp, 500.0);
    }

    pub fn get_range(&self) -> (f32, f32) {
        (self.ncp, self.fcp)
    }

    pub fn set_aspect_ratio(&mut self, aspect: f32) {
        let safe = sanitize_f32(aspect, 4.0 / 3.0);
        if safe > 0.0 {
            self.aspect_ratio = safe;
        }
    }

    pub fn link_to(&mut self, frame: Option<u64>, flags: u32) {
        self.linked_frame = frame;
        self.link_flags = flags;
    }

    pub fn update(&mut self) {
        self.update_count = self.update_count.saturating_add(1);
    }
}

/// Minimal `C_car` state read/updated by `G_Camera`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarState {
    pub id: u64,
    pub frame_id: Option<u64>,
    pub frame_on: bool,
    pub hidden_by_camera: bool,
    pub model_up: Vec3,
    pub head_pos: Vec3,
    pub wheel_cam_pos_over: Vec3,
    pub wheel_cam_pos_0: Vec3,
    pub wheel_cam_pos_1: Vec3,
}

impl CarState {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            frame_id: Some(id),
            frame_on: true,
            hidden_by_camera: false,
            model_up: Vec3::new(0.0, 1.0, 0.0),
            head_pos: Vec3::new(0.0, 1.1, 0.0),
            wheel_cam_pos_over: Vec3::new(0.5, 0.5, -1.0),
            wheel_cam_pos_0: Vec3::new(-0.8, 0.3, 1.2),
            wheel_cam_pos_1: Vec3::new(0.8, 0.3, 1.2),
        }
    }
}

/// Minimal `C_human` state read/updated by `G_Camera`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HumanState {
    pub id: u64,
    pub is_player: bool,
    pub world_pos: Vec3,
    pub dir: Vec3,
    pub fade_reset_count: u64,
}

impl HumanState {
    pub fn new(id: u64, world_pos: Vec3, dir: Vec3, is_player: bool) -> Self {
        Self {
            id,
            is_player,
            world_pos,
            dir,
            fade_reset_count: 0,
        }
    }
}

/// HUD indicator subset (`G_IndicatorsClass`, `g_indicators.cpp:4833-4873`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndicatorsState {
    pub show_flags: u32,
    pub parhelia_index: u32,
    pub parhelia_center: bool,
    pub screen_sx: f32,
    pub screen_sy: f32,
}

impl Default for IndicatorsState {
    fn default() -> Self {
        Self {
            show_flags: INDF_CROSSHAIR,
            parhelia_index: PARHELIA_NONE,
            parhelia_center: false,
            screen_sx: 800.0,
            screen_sy: 600.0,
        }
    }
}

impl IndicatorsState {
    /// Faithfully mirrors `G_IndicatorsClass::SetCameraFOV` (`0x604890`).
    pub fn set_camera_fov(&self, cam: &mut I3DCameraState, mut fov: f32) {
        fov = sanitize_f32(fov, PI / 4.0);
        let sx = sanitize_f32(self.screen_sx, 800.0);
        let sy = sanitize_f32(self.screen_sy, 600.0);
        let base_aspect = if sy > 0.0 && sx > 0.0 {
            sx / sy
        } else {
            4.0 / 3.0
        };
        let max_fov = PI * 0.98_f32;
        match self.parhelia_index {
            PARHELIA_DUAL => {
                if self.parhelia_center {
                    cam.set_fov(fov);
                    cam.set_aspect_ratio(base_aspect * 0.5);
                } else {
                    fov *= 1.6;
                    if fov > max_fov {
                        fov = max_fov;
                    }
                    cam.set_fov(fov);
                    cam.set_aspect_ratio(base_aspect);
                }
            }
            PARHELIA_TRIPLE => {
                if self.parhelia_center {
                    cam.set_fov(fov);
                    cam.set_aspect_ratio(base_aspect / 3.0);
                } else {
                    fov *= 2.0;
                    if fov > max_fov {
                        fov = max_fov;
                    }
                    cam.set_fov(fov);
                    cam.set_aspect_ratio(base_aspect);
                }
            }
            _ => {
                cam.set_fov(fov);
                cam.set_aspect_ratio(base_aspect);
            }
        }
    }
}

/// Parameters of a `gifCollision.TestSphereB` sweep query.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SphereTestQuery {
    pub origin: Vec3,
    pub delta: Vec3,
    pub radius: f32,
    pub flags: u32,
    pub flags2: u32,
}

/// Collision backend trait mirroring `g_collision::TestSphereB`.
///
/// Returns `Some(resolved_pos)` on hit (which overwrites the output position in
/// C++), or `None` when the swept sphere is unobstructed.
pub trait SphereCollider {
    fn test_sphere_b(&mut self, query: SphereTestQuery) -> Option<Vec3>;
}

/// Trivial unobstructed collision provider.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoCollision;

impl SphereCollider for NoCollision {
    fn test_sphere_b(&mut self, _query: SphereTestQuery) -> Option<Vec3> {
        None
    }
}

/// External world state referenced by `GCamera` methods (settings, HUD,
/// backdrop sector, controls, active player/car).
#[derive(Debug, Clone, PartialEq)]
pub struct CameraWorldContext {
    pub settings: CameraProfileSettings,
    pub indicators: IndicatorsState,
    pub backdrop_sector: SwingFrameState,
    pub primary_sector_id: u64,
    pub controls_aim_x: f32,
    pub controls_aim_y: f32,
    pub player: Option<HumanState>,
    pub car: Option<CarState>,
}

impl Default for CameraWorldContext {
    fn default() -> Self {
        Self {
            settings: CameraProfileSettings::default(),
            indicators: IndicatorsState::default(),
            backdrop_sector: SwingFrameState::default(),
            primary_sector_id: 1,
            controls_aim_x: 0.0,
            controls_aim_y: 0.0,
            player: None,
            car: None,
        }
    }
}

/// Game camera controller (`G_Camera`, `g_camera.h` / `g_camera.cpp`).
#[derive(Debug, Clone)]
pub struct GCamera {
    pub link: Option<u64>,
    pub camera: Option<I3DCameraState>,
    pub player: Option<u64>,
    pub car: Option<u64>,
    pub mode: u32,
    pub next_mode: u32,
    pub flags: u32,
    pub params: CameraValues,
    pub frozen: bool,
    pub unknown_21: bool,
    pub inside_view: bool,
    pub unknown_24: f32,
    pub tilt: f32,
    pub look_around_want: f32,
    pub look_around: f32,
    pub up: Vec3,
    pub swing: bool,
    pub swing_amount: f32,
    pub swing_frame: Option<SwingFrameState>,
    pub mode_changed: bool,
    pub push_pop: Vec<CameraPushPop>,
    pub race_cameras: Vec<RaceCamera>,
    pub look_to: Option<u64>,
    pub recoil: f32,
    pub sniper_fov: f32,
    pub free_look: bool,

    // Module-level persistent state from `g_camera.cpp` (encapsulated per
    // instance for thread-safe, isolated operation).
    pub old_pos: Vec3,
    pub old_dir: Vec3,
    pub old_dist: f32,
    pub cam_in_pos: Vec3,
    pub cam_in_dir: Vec3,
    pub cam_behind_pos: Vec3,
    pub active_race_cam: Option<u64>,
    pub humans_in_dialog: Vec<CameraDialog>,
    pub camera_in_death: Vec3,
    pub dest_in_death: Vec3,
    pub interp_in_death: f32,
    pub naklon: f32,
    pub pokles_v_drepu: f32,
    pub rot_in_act: f32,
    pub need_look_from_eyes: f32,
    pub faktor_v_ocich: f32,
    pub dialog_look_from: Option<u64>,
    pub dialog_look_to: Option<u64>,
    pub dialog_side: f32,
    pub free_look_x: f32,
    pub free_look_z: f32,
    pub faktor_stability: f32,
}

impl Default for GCamera {
    fn default() -> Self {
        Self::new(&CameraProfileSettings::default())
    }
}

impl Drop for GCamera {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl GCamera {
    /// `G_Camera::G_Camera` (`Game.exe` `0x005ecf90`, RVA `0x1ecf90`).
    ///
    /// Constructs a `GCamera` and initializes all defaults via `Reset()`.
    pub fn new(settings: &CameraProfileSettings) -> Self {
        let mut cam = Self {
            link: None,
            camera: None,
            player: None,
            car: None,
            mode: settings.camera,
            next_mode: settings.camera,
            flags: 0,
            params: CAMERA_PARAMS[0].values,
            frozen: false,
            unknown_21: false,
            inside_view: false,
            unknown_24: 5.0,
            tilt: 0.5,
            look_around_want: 0.0,
            look_around: 0.0,
            up: Vec3::new(0.0, 1.0, 0.0),
            swing: false,
            swing_amount: 0.0,
            swing_frame: None,
            mode_changed: false,
            push_pop: Vec::new(),
            race_cameras: Vec::new(),
            look_to: None,
            recoil: 0.0,
            sniper_fov: 0.2,
            free_look: false,
            old_pos: Vec3::ZERO,
            old_dir: Vec3::new(0.0, 0.0, 1.0),
            old_dist: 1.0,
            cam_in_pos: Vec3::ZERO,
            cam_in_dir: Vec3::new(0.0, 0.0, 1.0),
            cam_behind_pos: Vec3::ZERO,
            active_race_cam: None,
            humans_in_dialog: Vec::new(),
            camera_in_death: Vec3::ZERO,
            dest_in_death: Vec3::ZERO,
            interp_in_death: 0.0,
            naklon: 0.0,
            pokles_v_drepu: 0.0,
            rot_in_act: 0.0,
            need_look_from_eyes: 0.0,
            faktor_v_ocich: 0.0,
            dialog_look_from: None,
            dialog_look_to: None,
            dialog_side: 1.0,
            free_look_x: 0.0,
            free_look_z: 0.0,
            faktor_stability: 1.0,
        };
        cam.reset(settings);
        cam
    }

    /// `G_Camera::~G_Camera` (`Game.exe` `0x005ed000`, RVA `0x1ed000`).
    ///
    /// Releases owned camera stacks, race camera registrations, and dialog
    /// participant references.
    pub fn destroy(&mut self) {
        self.push_pop.clear();
        self.race_cameras.clear();
        self.humans_in_dialog.clear();
        self.active_race_cam = None;
        self.dialog_look_from = None;
        self.dialog_look_to = None;
        self.camera = None;
        self.link = None;
        self.swing_frame = None;
        self.look_to = None;
    }

    /// `G_Camera::Reset` (`g_camera.cpp:195-219`), called by `new`.
    pub fn reset(&mut self, settings: &CameraProfileSettings) {
        self.camera = None;
        self.player = None;
        self.car = None;
        self.link = None;
        self.mode = settings.camera;
        self.next_mode = self.mode;
        self.frozen = false;
        self.unknown_21 = false;
        self.inside_view = false;
        self.unknown_24 = 5.0;
        self.tilt = 0.5;
        self.look_around_want = 0.0;
        self.look_around = 0.0;
        self.swing = false;
        self.swing_frame = None;
        self.push_pop.clear();
        self.recoil = 0.0;
        self.sniper_fov = 0.2;
        self.params = CAMERA_PARAMS[0].values;
        self.free_look = false;
        self.need_look_from_eyes = 0.0;
    }

    /// `G_Camera::GetCar` (`Game.exe` `0x0047b4d0`, RVA `0x7b4d0`).
    #[inline]
    pub fn get_car(&self) -> Option<u64> {
        self.car
    }

    /// `G_Camera::GetMode` (`Game.exe` `0x005d92d0`, RVA `0x1d92d0`).
    #[inline]
    pub fn get_mode(&self) -> u32 {
        self.mode
    }

    /// `G_Camera::SetModeChanged` (`Game.exe` `0x005b4550`, RVA `0x1b4550`).
    #[inline]
    pub fn set_mode_changed(&mut self) {
        self.mode_changed = true;
    }

    /// `G_Camera::SetMode` helper (`g_camera.cpp:326-341`).
    pub fn set_mode(&mut self, mut m: u32, begin: bool, ctx: &mut CameraWorldContext) {
        if m == CAMERA_NEXT && self.next_mode == 0 {
            return;
        }
        if begin {
            self.end(ctx);
        }
        if m == CAMERA_NEXT {
            m = self.next_mode;
        }
        if (CAMERA_C_FIRST..CAMERA_C_END).contains(&m) {
            ctx.settings.car_camera = m;
        }
        if (CAMERA_P_FIRST..CAMERA_P_END).contains(&m) {
            ctx.settings.camera = m;
        }
        self.mode = m;
        if begin {
            self.begin(ctx);
        }
    }

    /// `G_Camera::Begin` helper (`g_camera.cpp:1149-1232`).
    pub fn begin(&mut self, ctx: &mut CameraWorldContext) {
        if self.camera.is_none() {
            return;
        }
        self.next_mode = 0;
        let mut found_entry = false;
        for entry in &CAMERA_PARAMS {
            if entry.id == self.mode {
                found_entry = true;
                self.params = entry.values;
                self.flags = entry.flags;
                self.inside_view = (self.flags & CAMPF_INSIDE_VIEW) != 0;
                self.next_mode = entry.next;
                if self.car.is_some() {
                    if let Some(car) = ctx.car.as_mut() {
                        if car.frame_id.is_some() {
                            let hide = (self.flags & CAMPF_HIDE_CAR) != 0;
                            car.frame_on = !hide;
                            car.hidden_by_camera = hide;
                        }
                    }
                }
                if (self.flags & CAMPF_EYES) == 0 {
                    if self.player.is_some() {
                        if let Some(player) = ctx.player.as_mut() {
                            if player.is_player {
                                player.fade_reset_count = player.fade_reset_count.saturating_add(1);
                            }
                        }
                    }
                    self.need_look_from_eyes = 0.0;
                }
                break;
            }
        }
        if !found_entry {
            if self.player.is_some() {
                if let Some(player) = ctx.player.as_mut() {
                    if player.is_player {
                        player.fade_reset_count = player.fade_reset_count.saturating_add(1);
                    }
                }
            }
            self.need_look_from_eyes = 0.0;
        }

        if let Some(cam) = self.camera.as_mut() {
            match self.mode {
                CAMERA_C_OVER => {
                    if self.car.is_some() {
                        if let Some(car) = ctx.car.as_ref() {
                            cam.link_to(car.frame_id, 0);
                            cam.set_pos(car.wheel_cam_pos_over);
                            cam.set_dir(Vec3::new(0.0, 0.0, 1.0), 0.0);
                        }
                    }
                }
                CAMERA_C_IN => {
                    if self.car.is_some() {
                        if let Some(car) = ctx.car.as_ref() {
                            cam.link_to(car.frame_id, 0);
                            cam.set_pos(car.head_pos);
                            cam.set_dir(Vec3::new(0.0, 0.0, 1.0), 0.0);
                        }
                    }
                    self.rot_in_act = 0.0;
                }
                CAMERA_C_CHASE => {
                    if self.car.is_some() {
                        if let Some(car) = ctx.car.as_ref() {
                            cam.link_to(car.frame_id, 0);
                            let mid = (car.wheel_cam_pos_0 + car.wheel_cam_pos_1) * 0.5
                                + Vec3::new(0.0, 0.2, 0.0);
                            cam.set_pos(mid);
                            cam.set_dir(Vec3::new(0.0, 0.0, 1.0), 0.0);
                        }
                    }
                }
                CAMERA_C_RAILWAY_IN | CAMERA_P_BEHIND_TRUCK => {
                    cam.link_to(self.link, I3DLINK_UPDMATRIX);
                }
                CAMERA_CP_SNIPER => {
                    ctx.indicators.show_flags &= !INDF_CROSSHAIR;
                    ctx.indicators.show_flags |= INDF_SNIPER;
                }
                CAMERA_DEATH => {
                    self.camera_in_death = cam.get_world_pos();
                    self.interp_in_death = -1.0;
                    self.dest_in_death = self.camera_in_death + cam.get_world_dir();
                    cam.link_to(Some(ctx.primary_sector_id), I3DLINK_UPDMATRIX);
                }
                _ => {
                    cam.link_to(Some(ctx.primary_sector_id), I3DLINK_UPDMATRIX);
                }
            }
            cam.update();
        }
        self.mode_changed = true;
    }

    /// `G_Camera::End` helper (`g_camera.cpp:1236-1259`).
    pub fn end(&mut self, ctx: &mut CameraWorldContext) {
        let Some(cam) = self.camera.as_mut() else {
            return;
        };
        match self.mode {
            CAMERA_CP_SNIPER => {
                ctx.indicators.show_flags &= !INDF_SNIPER;
                ctx.indicators.show_flags |= INDF_CROSSHAIR;
            }
            CAMERA_C_RAILWAY_IN | CAMERA_P_BEHIND_TRUCK => {
                cam.link_to(Some(ctx.primary_sector_id), I3DLINK_UPDMATRIX);
            }
            _ => {}
        }
        cam.update();
        if self.car.is_some() {
            if let Some(car) = ctx.car.as_mut() {
                car.frame_on = true;
                car.hidden_by_camera = false;
            }
        }
    }

    /// `G_Camera::GameDone` (`Game.exe` `0x005ed120`, RVA `0x1ed120`).
    ///
    /// Pops every pushed camera state without clearing `mode_changed`.
    pub fn game_done(&mut self, ctx: &mut CameraWorldContext) {
        while !self.push_pop.is_empty() {
            self.pop_mode(false, ctx);
        }
    }

    /// `G_Camera::WantPosCar` (`Game.exe` `0x005f2100`, RVA `0x1f2100`).
    ///
    /// Places the car camera at `target - dir` (with vertical look clamped so
    /// `dir.y >= -5.0`), resolves a `0.35`-radius sphere collision from `target`
    /// along `-dir`, and aligns orientation via `free_look_base` when
    /// `free_look` is enabled or `SetDir(dir, 0.0)` otherwise.
    pub fn want_pos_car<C: SphereCollider>(
        &mut self,
        target: Vec3,
        look: Vec3,
        collider: &mut C,
        ctx: &CameraWorldContext,
    ) {
        let target = target.sanitized();
        let mut dir = look.sanitized();
        if dir.y < -5.0 {
            dir *= -5.0 / dir.y;
        }
        let mut pos = target - dir;
        if let Some(hit) = collider.test_sphere_b(SphereTestQuery {
            origin: target,
            delta: -dir,
            radius: 0.35,
            flags: COLF_ALL,
            flags2: 0,
        }) {
            pos = hit.sanitized();
        }

        if let Some(cam) = self.camera.as_mut() {
            cam.set_pos(pos);
        } else {
            return;
        }

        if self.free_look {
            dir.normalize_in_place();
            let model_up = ctx
                .car
                .as_ref()
                .map_or(Vec3::new(0.0, 1.0, 0.0), |c| c.model_up.sanitized());
            let mut right = dir.cross(model_up);
            right.normalize_in_place();
            let mut up = right.cross(dir);
            self.free_look_base(
                ctx.controls_aim_x,
                ctx.controls_aim_y,
                &mut dir,
                &mut up,
                &mut right,
                ctx,
            );
        } else if let Some(cam) = self.camera.as_mut() {
            cam.set_dir(dir, 0.0);
        }

        if let Some(cam) = self.camera.as_mut() {
            cam.update();
        }
    }

    /// `G_Camera::WantPos` (`Game.exe` `0x005f2580`, RVA `0x1f2580`).
    ///
    /// Computes the on-foot camera position from `target`, `pos`, and `look`:
    /// resolves wall collisions with up to three `0.29`-radius sphere sweeps,
    /// applies position/direction/distance temporal filtering when
    /// `!mode_changed`, blends toward `cam_in_pos` by `faktor_v_ocich`, applies
    /// either `swing` roll (with backdrop & `swing_frame` rotation) or
    /// `free_look` / direct orientation, and saves `old_pos`/`old_dir`/`old_dist`.
    pub fn want_pos<C: SphereCollider>(
        &mut self,
        target: Vec3,
        pos: Vec3,
        look: Vec3,
        time: f32,
        collider: &mut C,
        ctx: &mut CameraWorldContext,
    ) {
        let target = target.sanitized();
        let pos = pos.sanitized();
        let look = look.sanitized();
        let mut dt = sanitize_f32(time, 0.0);
        if dt < 0.0 {
            dt = 0.0;
        }

        let mut mid = pos + look * 2.0;
        let mut dist = 1.0_f32;
        mid *= 0.5;
        mid += target * 0.5;
        let mut front = pos + look * 0.33;

        if look.y < 0.0 {
            if let Some(player) = ctx.player.as_ref() {
                let head = player.world_pos.sanitized() + Vec3::new(0.0, 1.6, 0.0);
                if let Some(hit) = collider.test_sphere_b(SphereTestQuery {
                    origin: head,
                    delta: mid - head,
                    radius: 0.29,
                    flags: DYNCOLLF_UPPER | DYNCOLLF_HUMAN,
                    flags2: COLF2_SEE_THROUGH,
                }) {
                    mid = hit.sanitized();
                }
            }
        }

        if let Some(hit) = collider.test_sphere_b(SphereTestQuery {
            origin: mid,
            delta: front - mid,
            radius: 0.29,
            flags: DYNCOLLF_UPPER | DYNCOLLF_HUMAN,
            flags2: COLF2_SEE_THROUGH,
        }) {
            front = hit.sanitized();
        }

        let mut cam_pos = front + Vec3::new(0.0, 0.1, 0.0);
        if let Some(hit) = collider.test_sphere_b(SphereTestQuery {
            origin: front,
            delta: cam_pos - front,
            radius: 0.29,
            flags: COLF_ALL,
            flags2: 0,
        }) {
            cam_pos = hit.sanitized();
        }

        let mut dir = look;
        cam_pos -= target;

        let p = self.params;
        if !self.mode_changed {
            dt *= 40.0;
            if dt > 1.0 {
                dt = 1.0;
            }
            let dir_w = sanitize_f32(p[CAMV_DIR_FILTER], 0.0) * dt;
            let pos_w = sanitize_f32(p[CAMV_POS_FILTER], 0.0) * dt;
            dir = dir * dir_w + self.old_dir * (1.0 - dir_w);
            cam_pos = cam_pos * pos_w + self.old_pos * (1.0 - pos_w);
            let dist_w = sanitize_f32(p[CAMV_DIR_FILTER], 0.0);
            dist = dist * dist * dist_w + self.old_dist * (1.0 - dist_w);
        }

        if !self.frozen {
            let faktor = sanitize_f32(self.faktor_v_ocich, 0.0);
            let player_dir = ctx
                .player
                .as_ref()
                .map_or(Vec3::new(0.0, 0.0, 1.0), |pl| pl.dir.sanitized());
            if self.swing {
                let behind = cam_pos + target;
                self.cam_behind_pos = behind;
                let pp = behind * (1.0 - faktor) + self.cam_in_pos * faktor;
                let side = Vec3::new(player_dir.x, 1.0, player_dir.z);
                let recoil = sanitize_f32(self.recoil, 0.0);
                let roll = sanitize_f32(self.swing_amount, 0.0)
                    * (sanitize_f32(self.naklon, 0.0) * PI).sin();
                if let Some(cam) = self.camera.as_mut() {
                    cam.set_pos(pp + side * (recoil * 0.2));
                    cam.set_dir1(dir, Vec3::new(0.0, 1.0, roll));
                    cam.update();
                }
                if let Some(sf) = self.swing_frame.as_mut() {
                    ctx.backdrop_sector
                        .set_dir1(Vec3::new(0.0, -roll, 1.0), Vec3::new(0.0, 1.0, roll));
                    ctx.backdrop_sector.update();
                    sf.set_dir1(Vec3::new(0.0, -roll, 1.0), Vec3::new(0.0, 1.0, roll));
                    sf.update();
                }
            } else {
                self.cam_behind_pos = cam_pos + target;
                let pp = self.cam_behind_pos * (1.0 - faktor) + self.cam_in_pos * faktor;
                if let Some(cam) = self.camera.as_mut() {
                    cam.set_pos(pp);
                }
                if self.free_look {
                    self.free_look(ctx.controls_aim_x, ctx.controls_aim_y, &ctx.settings);
                } else if let Some(cam) = self.camera.as_mut() {
                    cam.set_dir(dir, 0.0);
                }
                if let Some(cam) = self.camera.as_mut() {
                    cam.update();
                }
            }
        }

        self.old_pos = cam_pos;
        self.old_dir = dir;
        self.old_dist = dist;
    }

    /// `G_Camera::FreeLook` (`Game.exe` `0x005f3520`, RVA `0x1f3520`).
    ///
    /// Turns the camera yaw/pitch by quantized mouse deltas scaled by profile
    /// aiming sensitivities and optional Y inversion, clamping pitch just short
    /// of vertical (`+/- (PI / 2 * 0.998)`).
    pub fn free_look(&mut self, x: f32, y: f32, settings: &CameraProfileSettings) {
        let Some(cam) = self.camera.as_mut() else {
            return;
        };
        let sx = sanitize_f32(settings.aiming_sensitivity_x, 0.0);
        let sy = sanitize_f32(settings.aiming_sensitivity_y, 0.0);
        let x_val = sanitize_f32(x, 0.0);
        let y_val = sanitize_f32(y, 0.0);

        let dx = sanitize_f32(sx * x_val * 800.0, 0.0) as i32;
        let dy = if settings.mouse_inverted {
            sanitize_f32(sy * y_val * -800.0, 0.0) as i32
        } else {
            sanitize_f32(sy * y_val * 800.0, 0.0) as i32
        };

        if dx != 0 || dy != 0 {
            let dir = cam.get_dir().sanitized();
            let mut new_dir = dir;
            let mut r = (dir.z * dir.z + dir.x * dir.x).sqrt();
            let mut a = (-dir.x).atan2(dir.z);
            if dx != 0 {
                a -= (dx as f32) * PI / 500.0;
            }
            if dy != 0 {
                let mut b = dir.y.atan2(r);
                b -= (dy as f32) * PI / 500.0;
                if b > PI {
                    b -= PI / 2.0;
                }
                let pitch_limit = (PI / 2.0) * 0.998_f32;
                b = b.clamp(-pitch_limit, pitch_limit);
                new_dir.y = b.sin();
                r = b.cos();
            }
            let a64 = f64::from(a);
            let r64 = f64::from(r);
            new_dir.x = (r64 * -a64.sin()) as f32;
            new_dir.z = (r64 * a64.cos()) as f32;
            cam.set_dir(new_dir, 0.0);
        }
        cam.update();
    }

    /// `G_Camera::FreeLookBase` (`Game.exe` `0x005f3810`, RVA `0x1f3810`).
    ///
    /// Updates `free_look_x` (wrapped to `[0, 2*PI]`) and `free_look_z` (clamped
    /// to `[-1.5, 1.5]`) when `INDF_MENU` is clear, then orients the camera from
    /// `dir` offset by `(-free_look_x, +free_look_z)`. (`up` and `right` are
    /// kept for parity with the original signature and are unread, matching PC
    /// and PS2.)
    pub fn free_look_base(
        &mut self,
        x: f32,
        y: f32,
        dir: &mut Vec3,
        _up: &mut Vec3,
        _right: &mut Vec3,
        ctx: &CameraWorldContext,
    ) {
        let x_val = sanitize_f32(x, 0.0);
        let y_val = sanitize_f32(y, 0.0);
        let sx = sanitize_f32(ctx.settings.aiming_sensitivity_x, 0.0);
        let sy = sanitize_f32(ctx.settings.aiming_sensitivity_y, 0.0);
        let two_pi = 2.0 * PI;

        if (ctx.indicators.show_flags & INDF_MENU) == 0 {
            if x_val < 0.0 {
                self.free_look_x -= 3.0 * x_val * sx;
                if self.free_look_x > two_pi {
                    self.free_look_x -= two_pi;
                }
            } else {
                self.free_look_x -= 3.0 * x_val * sx;
                if self.free_look_x < 0.0 {
                    self.free_look_x += two_pi;
                }
            }
            if !self.free_look_x.is_finite() {
                self.free_look_x = 0.0;
            } else if self.free_look_x < 0.0 || self.free_look_x > two_pi {
                self.free_look_x = self.free_look_x.rem_euclid(two_pi);
            }

            if ctx.settings.mouse_inverted {
                if y_val > 0.0 {
                    self.free_look_z += 2.0 * y_val * sy;
                    if self.free_look_z > 1.5 {
                        self.free_look_z = 1.5;
                    }
                } else {
                    self.free_look_z += 2.0 * y_val * sy;
                    if self.free_look_z < -1.5 {
                        self.free_look_z = -1.5;
                    }
                }
            } else if y_val < 0.0 {
                self.free_look_z -= 2.0 * y_val * sy;
                if self.free_look_z > 1.5 {
                    self.free_look_z = 1.5;
                }
            } else {
                self.free_look_z -= 2.0 * y_val * sy;
                if self.free_look_z < -1.5 {
                    self.free_look_z = -1.5;
                }
            }
            self.free_look_z = sanitize_f32(self.free_look_z, 0.0).clamp(-1.5, 1.5);
        }

        let clean_dir = dir.sanitized();
        let yaw = clean_dir.x.atan2(clean_dir.z) - self.free_look_x;
        let pitch = clean_dir.y.clamp(-1.0, 1.0).asin() + self.free_look_z;
        let sy_val = yaw.sin();
        let sp_val = pitch.sin();
        let cy_val = yaw.cos();
        let cp_val = pitch.cos();
        let d = Vec3::new(sy_val * cp_val, sp_val, cy_val * cp_val);
        let u = Vec3::new(-sy_val * sp_val, cp_val, -cy_val * sp_val);

        if let Some(cam) = self.camera.as_mut() {
            cam.set_dir1(d, u);
            cam.update();
        }
    }

    /// `G_Camera::LockAt` (`Game.exe` `0x005f39f0`, RVA `0x1f39f0`).
    ///
    /// Enters `CAMERA_C_LOCK` (pushing the previous mode if not already locked)
    /// and positions/orients the camera at `(pos, dir)`.
    pub fn lock_at(&mut self, pos: Vec3, dir: Vec3, ctx: &mut CameraWorldContext) {
        if self.mode != CAMERA_C_LOCK {
            self.push_mode();
            self.set_mode(CAMERA_C_LOCK, true, ctx);
        }
        if let Some(cam) = self.camera.as_mut() {
            cam.set_pos(pos);
            cam.set_dir(dir, 0.0);
            cam.update();
        }
    }

    /// `G_Camera::CumNaNe` (`Game.exe` `0x005f3a70`, RVA `0x1f3a70`).
    ///
    /// Locks the camera beside two humans (`from` and `to`), testing four
    /// candidate vantage points (`+1.55` above midpoint, `4x` pair separation
    /// on right, left, behind `from`, and fallback behind `to`) using a
    /// `0.2`-radius `DYNCOLLF_HUMAN` sphere test, looking at the midpoint with
    /// `FOV = PI / 4`.
    pub fn cum_na_ne<C: SphereCollider>(
        &mut self,
        from: &HumanState,
        to: &HumanState,
        collider: &mut C,
        ctx: &mut CameraWorldContext,
    ) {
        if self.mode != CAMERA_C_LOCK {
            self.push_mode();
            self.set_mode(CAMERA_C_LOCK, true, ctx);
        }
        if self.camera.is_none() {
            return;
        }

        let a = from.world_pos.sanitized() + Vec3::new(0.0, 0.75, 0.0);
        let b = to.world_pos.sanitized() + Vec3::new(0.0, 0.75, 0.0);
        let mid = (a + b) * 0.5;
        let lift = Vec3::new(0.0, 1.55, 0.0);
        let up = Vec3::new(0.0, 1.0, 0.0);

        let mut pos = up.cross(b - a) * 4.0 + mid + lift;
        if collider
            .test_sphere_b(SphereTestQuery {
                origin: mid,
                delta: pos - mid,
                radius: 0.2,
                flags: DYNCOLLF_HUMAN,
                flags2: 0,
            })
            .is_some()
        {
            pos = (b - a).cross(up) * 4.0 + mid + lift;
            if collider
                .test_sphere_b(SphereTestQuery {
                    origin: mid,
                    delta: pos - mid,
                    radius: 0.2,
                    flags: DYNCOLLF_HUMAN,
                    flags2: 0,
                })
                .is_some()
            {
                pos = (a - b) * 4.0 + mid + lift;
                if collider
                    .test_sphere_b(SphereTestQuery {
                        origin: mid,
                        delta: pos - mid,
                        radius: 0.2,
                        flags: DYNCOLLF_HUMAN,
                        flags2: 0,
                    })
                    .is_some()
                {
                    pos = (b - a) * 4.0 + mid + lift;
                }
            }
        }

        if let Some(cam) = self.camera.as_mut() {
            cam.set_pos(pos);
            cam.set_dir(mid - pos, 0.0);
            ctx.indicators.set_camera_fov(cam, PI / 4.0);
            cam.update();
        }
    }

    /// `G_Camera::PushMode` (`Game.exe` `0x005f3ff0`, RVA `0x1f3ff0`).
    ///
    /// Saves the current mode, FOV, and near/far clip planes onto `push_pop`
    /// when a camera is attached.
    pub fn push_mode(&mut self) {
        let Some(cam) = self.camera.as_ref() else {
            return;
        };
        if self.push_pop.len() >= MAX_PUSH_POP_DEPTH {
            return;
        }
        let (ncp, fcp) = cam.get_range();
        self.push_pop.push(CameraPushPop {
            mode: self.mode,
            fov: cam.get_fov(),
            ncp,
            fcp,
        });
    }

    /// `G_Camera::PopMode` (`Game.exe` `0x005f4220`, RVA `0x1f4220`).
    ///
    /// Restores the last pushed mode, FOV, and clipping range, optionally
    /// clearing `mode_changed`, then pops the saved entry.
    pub fn pop_mode(&mut self, clear: bool, ctx: &mut CameraWorldContext) {
        let Some(&top) = self.push_pop.last() else {
            return;
        };
        self.set_mode(top.mode, true, ctx);
        if let Some(cam) = self.camera.as_mut() {
            cam.set_fov(top.fov);
            cam.set_range(top.ncp, top.fcp);
            cam.update();
        }
        if clear {
            self.mode_changed = false;
        }
        self.push_pop.pop();
    }

    /// `G_Camera::DialogLook` (`Game.exe` `0x005f42e0`, RVA `0x1f42e0`).
    ///
    /// Sets the active dialog speaker/listener pair and chooses `dialog_side`
    /// (`+1.0` or `-1.0`) from whichever participant was listed earlier in
    /// `humans_in_dialog`. Ignored while in `CAMERA_C_RAILWAY_IN`.
    pub fn dialog_look(&mut self, from: Option<u64>, to: Option<u64>) {
        if self.mode == CAMERA_C_RAILWAY_IN {
            return;
        }
        self.dialog_look_from = from;
        self.dialog_look_to = to;

        let mut d_from: Option<usize> = None;
        let mut d_to: Option<usize> = None;
        for (idx, entry) in self.humans_in_dialog.iter().enumerate() {
            if entry.human_id == from {
                d_from = Some(idx);
            }
            if entry.human_id == to {
                d_to = Some(idx);
            }
        }

        // `Option<usize>` ordering matches C++ pointer ordering (`NULL < ptr`
        // and `ptr_i < ptr_j` iff `i < j`).
        if d_from < d_to {
            if let Some(i) = d_from {
                if self.humans_in_dialog[i].side > 1 {
                    self.dialog_side = -1.0;
                } else {
                    self.dialog_side = 1.0;
                }
            } else {
                self.dialog_side = 1.0;
            }
        } else if let Some(j) = d_to {
            if self.humans_in_dialog[j].side > 1 {
                self.dialog_side = 1.0;
            } else {
                self.dialog_side = -1.0;
            }
        } else {
            self.dialog_side = -1.0;
        }
    }

    /// `G_Camera::DialogStart` (`Game.exe` `0x005f4370`, RVA `0x1f4370`).
    ///
    /// Pushes the current camera mode, enters `CAMERA_C_DIALOG`, clears active
    /// look targets, and populates `humans_in_dialog` with alternating sides
    /// (`1, 2, 1, 2, ...`). Ignored while in `CAMERA_C_RAILWAY_IN`.
    pub fn dialog_start(&mut self, humans: &[Option<u64>], ctx: &mut CameraWorldContext) {
        if self.mode == CAMERA_C_RAILWAY_IN {
            return;
        }
        self.push_mode();
        self.set_mode(CAMERA_C_DIALOG, true, ctx);
        self.dialog_look_from = None;
        self.dialog_look_to = None;
        self.humans_in_dialog.clear();

        let count = humans.len().min(MAX_DIALOG_HUMANS);
        self.humans_in_dialog.reserve(count);
        let mut first = true;
        for &human_id in &humans[..count] {
            self.humans_in_dialog.push(CameraDialog {
                human_id,
                unknown_4: Vec3::ZERO,
                side: if first { 1 } else { 2 },
            });
            first = !first;
        }
    }

    /// `G_Camera::DialogStop` (`Game.exe` `0x005f4650`, RVA `0x1f4650`).
    ///
    /// Updates the camera, pops the pre-dialog mode, and clears dialog look
    /// targets. Ignored while in `CAMERA_C_RAILWAY_IN`.
    pub fn dialog_stop(&mut self, ctx: &mut CameraWorldContext) {
        if self.mode == CAMERA_C_RAILWAY_IN {
            return;
        }
        if let Some(cam) = self.camera.as_mut() {
            cam.update();
        }
        self.pop_mode(false, ctx);
        self.dialog_look_from = None;
        self.dialog_look_to = None;
    }

    /// `G_Camera::AddRaceCamera` (`Game.exe` `0x005f46a0`, RVA `0x1f46a0`).
    ///
    /// Registers a race camera if non-`None` and not already present (matched
    /// by `id`).
    pub fn add_race_camera(&mut self, rc: Option<RaceCamera>) {
        let Some(rc) = rc else {
            return;
        };
        if self
            .race_cameras
            .iter()
            .any(|existing| existing.id == rc.id)
        {
            return;
        }
        if self.race_cameras.len() >= MAX_RACE_CAMERAS {
            return;
        }
        self.race_cameras.push(rc);
    }

    /// `G_Camera::RemoveRaceCamera` (`Game.exe` `0x005f4870`, RVA `0x1f4870`).
    ///
    /// Clears `active_race_cam` if it matches `rc_id` and removes the first
    /// matching entry from `race_cameras` while preserving order.
    pub fn remove_race_camera(&mut self, rc_id: u64) {
        if self.active_race_cam == Some(rc_id) {
            self.active_race_cam = None;
        }
        if let Some(pos) = self.race_cameras.iter().position(|c| c.id == rc_id) {
            self.race_cameras.remove(pos);
        }
    }

    /// `G_Camera::InitRaceCameras` (`Game.exe` `0x005f48d0`, RVA `0x1f48d0`).
    ///
    /// Assigns each registered race camera the gate range of the nearest
    /// circuit race camera node (by squared Euclidean distance). A wrap-around
    /// camera spanning gate `0` and gate `num_gates - 1` receives `(-1, 0)`.
    pub fn init_race_cameras(&mut self, circuit_cams: &[CircuitRaceCam], num_gates: usize) {
        for cam in &mut self.race_cameras {
            let cam_pos = cam.frame_pos.sanitized();
            let mut best = f32::MAX;
            for rc in circuit_cams {
                let diff = cam_pos - rc.node_pos.sanitized();
                let dist = diff.square();
                if !dist.is_finite() {
                    continue;
                }
                if dist < best {
                    best = dist;
                    if num_gates > 0
                        && rc.gate_from == 0
                        && (rc.gate_to as usize) == num_gates.saturating_sub(1)
                    {
                        cam.gate_from = -1;
                        cam.gate_to = 0;
                    } else {
                        cam.gate_from = i32::try_from(rc.gate_from).unwrap_or(i32::MAX);
                        cam.gate_to = i32::try_from(rc.gate_to).unwrap_or(i32::MAX);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ScriptedCollider {
        queries: Vec<SphereTestQuery>,
        responses: Vec<Option<Vec3>>,
        cursor: usize,
    }

    impl ScriptedCollider {
        fn new(responses: Vec<Option<Vec3>>) -> Self {
            Self {
                queries: Vec::new(),
                responses,
                cursor: 0,
            }
        }
    }

    impl SphereCollider for ScriptedCollider {
        fn test_sphere_b(&mut self, query: SphereTestQuery) -> Option<Vec3> {
            self.queries.push(query);
            let resp = self.responses.get(self.cursor).copied().flatten();
            self.cursor = self.cursor.saturating_add(1);
            resp
        }
    }

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    fn approx_vec(a: Vec3, b: Vec3, eps: f32) -> bool {
        approx_eq(a.x, b.x, eps) && approx_eq(a.y, b.y, eps) && approx_eq(a.z, b.z, eps)
    }

    fn setup_camera_with_world() -> (GCamera, CameraWorldContext) {
        let ctx = CameraWorldContext {
            player: Some(HumanState::new(
                10,
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
                true,
            )),
            ..CameraWorldContext::default()
        };
        let mut cam = GCamera::new(&ctx.settings);
        cam.camera = Some(I3DCameraState::default());
        cam.player = Some(10);
        (cam, ctx)
    }

    #[test]
    fn constructor_defaults_and_accessors() {
        let settings = CameraProfileSettings {
            camera: CAMERA_P_IN,
            car_camera: CAMERA_C_BEHIND_EMETH,
            ..CameraProfileSettings::default()
        };
        let mut cam = GCamera::new(&settings);
        assert_eq!(cam.get_mode(), CAMERA_P_IN);
        assert_eq!(cam.next_mode, CAMERA_P_IN);
        assert_eq!(cam.get_car(), None);
        assert!(!cam.mode_changed);
        assert!(approx_eq(cam.unknown_24, 5.0, 1e-6));
        assert!(approx_eq(cam.tilt, 0.5, 1e-6));
        assert!(approx_eq(cam.sniper_fov, 0.2, 1e-6));
        assert_eq!(cam.params, CAMERA_PARAMS[0].values);
        assert!(!cam.free_look);

        cam.car = Some(42);
        assert_eq!(cam.get_car(), Some(42));

        cam.set_mode_changed();
        assert!(cam.mode_changed);

        cam.push_pop.push(CameraPushPop {
            mode: CAMERA_P_BEHIND,
            fov: 1.0,
            ncp: 0.2,
            fcp: 200.0,
        });
        cam.add_race_camera(Some(RaceCamera::new(1, Vec3::ZERO)));
        cam.destroy();
        assert!(cam.push_pop.is_empty());
        assert!(cam.race_cameras.is_empty());
        assert!(cam.camera.is_none());
    }

    #[test]
    fn push_pop_mode_and_game_done_unwind() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        if let Some(c) = cam.camera.as_mut() {
            c.set_fov(1.1);
            c.set_range(0.5, 600.0);
        }
        cam.push_mode();
        cam.set_mode(CAMERA_CP_SNIPER, true, &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_CP_SNIPER);
        assert_ne!(ctx.indicators.show_flags & INDF_SNIPER, 0);
        assert_eq!(ctx.indicators.show_flags & INDF_CROSSHAIR, 0);

        if let Some(c) = cam.camera.as_mut() {
            c.set_fov(0.2);
            c.set_range(0.1, 1000.0);
        }
        cam.push_mode();
        cam.set_mode(CAMERA_C_LOCK, true, &mut ctx);
        assert_eq!(cam.push_pop.len(), 2);

        // Pop with clear=true clears mode_changed.
        cam.pop_mode(true, &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_CP_SNIPER);
        assert!(!cam.mode_changed);
        assert!(approx_eq(cam.camera.unwrap().get_fov(), 0.2, 1e-6));
        assert_eq!(cam.camera.unwrap().get_range(), (0.1, 1000.0));

        // GameDone unwinds all remaining pushed states.
        cam.game_done(&mut ctx);
        assert!(cam.push_pop.is_empty());
        assert_eq!(cam.get_mode(), CAMERA_P_BEHIND);
        assert!(cam.mode_changed);
        assert!(approx_eq(cam.camera.unwrap().get_fov(), 1.1, 1e-6));
        assert_eq!(cam.camera.unwrap().get_range(), (0.5, 600.0));
        assert_eq!(ctx.indicators.show_flags & INDF_SNIPER, 0);
        assert_ne!(ctx.indicators.show_flags & INDF_CROSSHAIR, 0);

        // Popping empty stack is a safe no-op.
        cam.pop_mode(true, &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_P_BEHIND);
    }

    #[test]
    fn want_pos_car_clamps_downward_look_and_handles_collision() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        ctx.car = Some(CarState::new(7));
        cam.car = Some(7);

        let mut collider = ScriptedCollider::new(vec![None]);
        // look.y = -10.0 triggers scaling by -5.0 / -10.0 = 0.5 -> dir = (2.0, -5.0, 0.0)
        cam.want_pos_car(
            Vec3::new(10.0, 2.0, 0.0),
            Vec3::new(4.0, -10.0, 0.0),
            &mut collider,
            &ctx,
        );
        assert_eq!(collider.queries.len(), 1);
        assert!(approx_eq(collider.queries[0].radius, 0.35, 1e-6));
        assert_eq!(collider.queries[0].flags, COLF_ALL);
        assert_eq!(collider.queries[0].flags2, 0);
        assert!(approx_vec(
            cam.camera.unwrap().get_pos(),
            Vec3::new(8.0, 7.0, 0.0),
            1e-5
        ));

        // Collision hit overrides camera position.
        let mut hit_collider = ScriptedCollider::new(vec![Some(Vec3::new(9.0, 4.0, 0.0))]);
        cam.want_pos_car(
            Vec3::new(10.0, 2.0, 0.0),
            Vec3::new(0.0, 0.0, 5.0),
            &mut hit_collider,
            &ctx,
        );
        assert!(approx_vec(
            cam.camera.unwrap().get_pos(),
            Vec3::new(9.0, 4.0, 0.0),
            1e-5
        ));
    }

    #[test]
    fn want_pos_car_free_look_path_delegates_to_free_look_base() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        ctx.car = Some(CarState::new(7));
        ctx.controls_aim_x = 0.25;
        ctx.controls_aim_y = -0.1;
        cam.car = Some(7);
        cam.free_look = true;

        let mut collider = NoCollision;
        cam.want_pos_car(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 4.0),
            &mut collider,
            &ctx,
        );
        assert!(cam.free_look_x > 0.0 && cam.free_look_x < 2.0 * PI);
        assert!(approx_eq(cam.free_look_z, 0.2, 1e-5));
        // FreeLookBase updates camera once, WantPosCar updates once more.
        assert_eq!(cam.camera.unwrap().update_count, 2);
    }

    #[test]
    fn want_pos_collisions_filtering_swing_and_frozen() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        cam.mode_changed = true;

        // look.y < 0 triggers all 3 collision queries (head->mid, mid->front, front->cam_pos).
        let mut collider = ScriptedCollider::new(vec![None, None, None]);
        cam.want_pos(
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(0.0, 2.0, -3.0),
            Vec3::new(0.0, -0.2, 1.0),
            0.025,
            &mut collider,
            &mut ctx,
        );
        assert_eq!(collider.queries.len(), 3);
        assert_eq!(collider.queries[0].flags, DYNCOLLF_UPPER | DYNCOLLF_HUMAN);
        assert_eq!(collider.queries[0].flags2, COLF2_SEE_THROUGH);
        assert_eq!(collider.queries[2].flags, COLF_ALL);
        assert_eq!(collider.queries[2].flags2, 0);

        // Next frame with mode_changed=false filters position/direction/dist.
        cam.mode_changed = false;
        let prev_pos = cam.old_pos;
        let mut collider2 = ScriptedCollider::new(vec![None, None]);
        cam.want_pos(
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(2.0, 2.0, -3.0),
            Vec3::new(0.0, 0.2, 1.0),
            0.01,
            &mut collider2,
            &mut ctx,
        );
        // look.y >= 0 skips the head->mid test, issuing only 2 queries.
        assert_eq!(collider2.queries.len(), 2);
        // Filtered position stays between old_pos and raw target offset.
        assert!(cam.old_pos.x > prev_pos.x && cam.old_pos.x < 2.0);

        // Swing path updates backdrop_sector and swing_frame.
        cam.swing = true;
        cam.swing_amount = 0.5;
        cam.naklon = 0.5; // sin(0.5 * PI) = 1.0 -> roll = 0.5
        cam.recoil = 0.5;
        cam.swing_frame = Some(SwingFrameState::default());
        let mut no_col = NoCollision;
        cam.want_pos(
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(0.0, 2.0, -3.0),
            Vec3::new(0.0, 0.0, 1.0),
            0.025,
            &mut no_col,
            &mut ctx,
        );
        assert_eq!(ctx.backdrop_sector.update_count, 1);
        assert!(approx_eq(ctx.backdrop_sector.up.z, 0.5, 1e-5));
        assert_eq!(cam.swing_frame.unwrap().update_count, 1);

        // Frozen skips camera mutation but still updates old_pos/old_dir/old_dist.
        let updates_before = cam.camera.unwrap().update_count;
        cam.frozen = true;
        cam.want_pos(
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(5.0, 2.0, -3.0),
            Vec3::new(0.0, 0.0, 1.0),
            0.025,
            &mut no_col,
            &mut ctx,
        );
        assert_eq!(cam.camera.unwrap().update_count, updates_before);
    }

    #[test]
    fn free_look_rotates_and_clamps_pitch_and_handles_inversion() {
        let (mut cam, ctx) = setup_camera_with_world();
        let mut settings = ctx.settings;

        // Zero delta leaves direction unchanged but still updates camera.
        cam.free_look(0.0, 0.0, &settings);
        assert_eq!(cam.camera.unwrap().update_count, 1);
        assert!(approx_vec(
            cam.camera.unwrap().get_dir(),
            Vec3::new(0.0, 0.0, 1.0),
            1e-6
        ));

        // Large negative vertical delta pitches up and clamps just short of straight up.
        cam.free_look(0.0, -10.0, &settings);
        let up_dir = cam.camera.unwrap().get_dir();
        let expected_limit = ((PI / 2.0) * 0.998).sin();
        assert!(approx_eq(up_dir.y, expected_limit, 1e-5));

        // Inverted mouse reverses vertical direction.
        settings.mouse_inverted = true;
        cam.camera
            .as_mut()
            .unwrap()
            .set_dir(Vec3::new(0.0, 0.0, 1.0), 0.0);
        cam.free_look(0.0, 0.25, &settings);
        assert!(cam.camera.unwrap().get_dir().y > 0.0);

        // Non-finite inputs are safely ignored.
        cam.free_look(f32::NAN, f32::INFINITY, &settings);
        assert!(cam.camera.unwrap().get_dir().x.is_finite());
    }

    #[test]
    fn free_look_base_respects_menu_flag_wrapping_and_clamping() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        let mut dir = Vec3::new(0.0, 0.0, 1.0);
        let mut up = Vec3::new(0.0, 1.0, 0.0);
        let mut right = Vec3::new(1.0, 0.0, 0.0);

        // Menu open freezes free_look_x and free_look_z.
        ctx.indicators.show_flags |= INDF_MENU;
        cam.free_look_base(0.5, 0.5, &mut dir, &mut up, &mut right, &ctx);
        assert!(approx_eq(cam.free_look_x, 0.0, 1e-6));
        assert!(approx_eq(cam.free_look_z, 0.0, 1e-6));

        // Menu closed: positive x wraps free_look_x into [0, 2*PI], large y clamps to -1.5.
        ctx.indicators.show_flags &= !INDF_MENU;
        cam.free_look_base(0.5, 5.0, &mut dir, &mut up, &mut right, &ctx);
        assert!(approx_eq(cam.free_look_x, 2.0 * PI - 1.5, 1e-5));
        assert!(approx_eq(cam.free_look_z, -1.5, 1e-6));

        // Inverted vertical clamp to +1.5.
        ctx.settings.mouse_inverted = true;
        cam.free_look_base(-1.0, 5.0, &mut dir, &mut up, &mut right, &ctx);
        assert!(approx_eq(cam.free_look_z, 1.5, 1e-6));
        assert!(cam.camera.unwrap().get_dir().y.is_finite());
    }

    #[test]
    fn lock_at_pushes_once_and_positions_camera() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        cam.lock_at(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 0.0, 0.0), &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_C_LOCK);
        assert_eq!(cam.push_pop.len(), 1);
        assert!(approx_vec(
            cam.camera.unwrap().get_pos(),
            Vec3::new(1.0, 2.0, 3.0),
            1e-6
        ));

        // Second LockAt does NOT push a duplicate entry.
        cam.lock_at(
            Vec3::new(4.0, 5.0, 6.0),
            Vec3::new(0.0, 0.0, -1.0),
            &mut ctx,
        );
        assert_eq!(cam.push_pop.len(), 1);
        assert!(approx_vec(
            cam.camera.unwrap().get_pos(),
            Vec3::new(4.0, 5.0, 6.0),
            1e-6
        ));
    }

    #[test]
    fn cum_na_ne_tries_all_four_vantage_candidates_and_sets_fov() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        let from = HumanState::new(1, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), true);
        let to = HumanState::new(
            2,
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 0.0, -1.0),
            false,
        );
        // a=(0,0.75,0), b=(0,0.75,2), mid=(0,0.75,1), b-a=(0,0,2)
        // 1st candidate: up.cross(b-a)*4 + mid + (0,1.55,0) = (8, 2.3, 1)
        let mut c1 = ScriptedCollider::new(vec![None]);
        cam.cum_na_ne(&from, &to, &mut c1, &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_C_LOCK);
        assert_eq!(c1.queries.len(), 1);
        assert!(approx_vec(
            cam.camera.unwrap().get_pos(),
            Vec3::new(8.0, 2.3, 1.0),
            1e-5
        ));
        assert!(approx_eq(cam.camera.unwrap().get_fov(), PI / 4.0, 1e-6));

        // All 3 collision tests hit -> falls back to 4th candidate: (b-a)*4 + mid + (0,1.55,0) = (0, 2.3, 9)
        let mut c4 =
            ScriptedCollider::new(vec![Some(Vec3::ZERO), Some(Vec3::ZERO), Some(Vec3::ZERO)]);
        cam.cum_na_ne(&from, &to, &mut c4, &mut ctx);
        assert_eq!(c4.queries.len(), 3);
        assert!(approx_vec(
            cam.camera.unwrap().get_pos(),
            Vec3::new(0.0, 2.3, 9.0),
            1e-5
        ));
    }

    #[test]
    fn dialog_start_look_and_stop_side_selection_and_railway_guard() {
        let (mut cam, mut ctx) = setup_camera_with_world();
        let humans = [Some(101), Some(202), Some(303), Some(404)];

        cam.dialog_start(&humans, &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_C_DIALOG);
        assert_eq!(cam.push_pop.len(), 1);
        assert_eq!(cam.humans_in_dialog.len(), 4);
        assert_eq!(cam.humans_in_dialog[0].side, 1);
        assert_eq!(cam.humans_in_dialog[1].side, 2);
        assert_eq!(cam.humans_in_dialog[2].side, 1);
        assert_eq!(cam.humans_in_dialog[3].side, 2);

        // idx 0 (side 1) < idx 1 (side 2) -> dialog_side = +1.0
        cam.dialog_look(Some(101), Some(202));
        assert!(approx_eq(cam.dialog_side, 1.0, 1e-6));

        // idx 1 (side 2) < idx 2 (side 1) -> d_from->side > 1 -> dialog_side = -1.0
        cam.dialog_look(Some(202), Some(303));
        assert!(approx_eq(cam.dialog_side, -1.0, 1e-6));

        // idx 2 > idx 1 (side 2) -> d_to->side > 1 -> dialog_side = +1.0
        cam.dialog_look(Some(303), Some(202));
        assert!(approx_eq(cam.dialog_side, 1.0, 1e-6));

        // idx 1 > idx 0 (side 1) -> d_to->side == 1 -> dialog_side = -1.0
        cam.dialog_look(Some(202), Some(101));
        assert!(approx_eq(cam.dialog_side, -1.0, 1e-6));

        // Unlisted `from` (None) vs listed `to` (Some) -> None < Some -> +1.0
        cam.dialog_look(Some(999), Some(101));
        assert!(approx_eq(cam.dialog_side, 1.0, 1e-6));

        // Listed `from` (Some) vs unlisted `to` (None) -> Some < None is false -> -1.0
        cam.dialog_look(Some(101), Some(999));
        assert!(approx_eq(cam.dialog_side, -1.0, 1e-6));

        cam.dialog_stop(&mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_P_BEHIND);
        assert!(cam.dialog_look_from.is_none());
        assert!(cam.dialog_look_to.is_none());

        // Railway camera blocks DialogStart, DialogLook, and DialogStop.
        cam.set_mode(CAMERA_C_RAILWAY_IN, true, &mut ctx);
        cam.dialog_start(&humans, &mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_C_RAILWAY_IN);
        cam.dialog_look(Some(101), Some(202));
        assert!(cam.dialog_look_from.is_none());
        cam.dialog_stop(&mut ctx);
        assert_eq!(cam.get_mode(), CAMERA_C_RAILWAY_IN);
    }

    #[test]
    fn race_cameras_add_remove_and_init_nearest_with_wraparound() {
        let (mut cam, _ctx) = setup_camera_with_world();
        cam.add_race_camera(None);
        assert!(cam.race_cameras.is_empty());

        cam.add_race_camera(Some(RaceCamera::new(1, Vec3::new(0.0, 0.0, 0.0))));
        cam.add_race_camera(Some(RaceCamera::new(1, Vec3::new(99.0, 0.0, 0.0)))); // duplicate id ignored
        cam.add_race_camera(Some(RaceCamera::new(2, Vec3::new(100.0, 0.0, 0.0))));
        assert_eq!(cam.race_cameras.len(), 2);

        let circuit_cams = [
            CircuitRaceCam {
                node_pos: Vec3::new(1.0, 0.0, 0.0),
                gate_from: 0,
                gate_to: 9, // wrap-around for 10 gates -> (-1, 0)
            },
            CircuitRaceCam {
                node_pos: Vec3::new(98.0, 0.0, 0.0),
                gate_from: 4,
                gate_to: 5,
            },
        ];
        cam.init_race_cameras(&circuit_cams, 10);
        assert_eq!(cam.race_cameras[0].gate_from, -1);
        assert_eq!(cam.race_cameras[0].gate_to, 0);
        assert_eq!(cam.race_cameras[1].gate_from, 4);
        assert_eq!(cam.race_cameras[1].gate_to, 5);

        cam.active_race_cam = Some(1);
        cam.remove_race_camera(1);
        assert_eq!(cam.active_race_cam, None);
        assert_eq!(cam.race_cameras.len(), 1);
        assert_eq!(cam.race_cameras[0].id, 2);

        // Removing a non-existent id leaves remaining entries intact.
        cam.remove_race_camera(999);
        assert_eq!(cam.race_cameras.len(), 1);
    }
}
