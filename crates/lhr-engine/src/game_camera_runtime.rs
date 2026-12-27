//! Live `G_Camera` runtime over the embedded 0xa0-byte `C_game+0x4c` state and `ModelArena`.
//!
//! Game.exe SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`,
//! base `0x400000`, `mafia-re` `game/camera/g_camera.{h,cpp}`:
//! - `G_Camera::Reset` (`0x5ed040`) via [`crate::game_camera_reset::reset`]
//! - `G_Camera::SetCamera` (`0x5ed150`), `SetPlayer` (`0x5ed170`), `SetCar` (`0x5ed190`),
//!   `SetMode` (`0x5ed400`), `Begin` (`0x5f2ea0`), `End` (`0x5f3450`), `SetModeChanged`
//!   (`0x5b4550`) composing [`crate::game_camera_begin`] with live `ModelArena` link/update
//! - `G_Camera::Tick` (`0x5ed4c0`) via [`crate::game_camera_tick_prologue::tick_prologue`]
//!   plus live on-foot (`CAMERA_P_BEHIND`, `CAMERA_P_IN`, `CAMERA_C_RAILWAY_IN`,
//!   `CAMERA_P_BEHIND_23`) and behind-car (`CAMERA_C_BEHIND_HELLBOY`,
//!   `CAMERA_C_BEHIND_EMETH`, `CAMERA_C_BEHIND3`, `CAMERA_C_BEHIND_HELLBOY_11`,
//!   `CAMERA_C_CHASE`, `CAMERA_C_OVER`, `CAMERA_C_ABOVE`) chase positioning over `ModelArena`
//!   (`WantPos` `0x5f2580`, `WantPosCar` `0x5f2100`).
#![forbid(unsafe_code)]

use std::f32::consts::PI;

use crate::{
    frame_camera::CameraKey,
    frame_lookup::{get_child_frame_in_arena, MAX_LOOKUP_VISITS},
    frame_transform::FrameKey,
    game_camera_begin::{
        self, BeginLink, BeginOutcome, CameraBeginError, CameraSettings, EndOutcome, ProfileKeep,
        RebindOutcome, SetCarOutcome, SetModeOutcome, CAMERA_C_BEHIND3, CAMERA_C_BEHIND_EMETH,
        CAMERA_C_BEHIND_HELLBOY, CAMERA_C_BEHIND_HELLBOY_11, CAMERA_C_CHASE, CAMERA_C_IN,
        CAMERA_C_LOCK, CAMERA_C_OVER, CAMERA_C_RAILWAY_IN, CAMERA_NEXT, CAMERA_P_BEHIND,
        CAMERA_P_BEHIND_23, CAMERA_P_IN, CAMPF_EYES,
    },
    game_camera_reset::{self, CameraProfile, CameraResetError, CAMERA_BYTES},
    game_camera_tick_prologue::{
        self, CameraTickPrologueError, TickPrologueOutcome, MAX_TICK_TIME,
    },
    model_loading::{ModelArena, ModelError},
    scene_ownership::SceneKey,
};

/// `I3DLINK_UPDMATRIX` (`I3d_common.h:315`).
pub const I3DLINK_UPDMATRIX: u32 = 0x1;
/// `ENUMF_ALL` (`I3d_common.h:229`).
pub const ENUMF_ALL: u32 = 0xffff;
/// `CAMERA_C_ABOVE` (`g_camera.h:53`): 50 m above the car looking down.
pub const CAMERA_C_ABOVE: u32 = 15;
/// Player eye height above root (`g_camera.cpp:44`).
pub const EYE_HEIGHT: f32 = 1.65;

// Camera parameter indices (`g_camera.h:90-105`).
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

// Native `cameraParams` table base/stride (`GAME 0x638700`, `g_camera.cpp:56-91`).
const CAMERA_PARAMS_BASE: u32 = 0x638700;
const CAMERA_ENTRY_BYTES: u32 = 0x44;
const CAMERA_VALUES_OFFSET: u32 = 0x8;
const NUM_CAMERAS: usize = 17;

// Raw `G_Camera` slice offsets (`g_camera.h:128-173`).
const OFF_LINK: usize = 0x0;
const OFF_CAMERA: usize = 0x4;
const OFF_PLAYER: usize = 0x8;
const OFF_CAR: usize = 0xc;
const OFF_MODE: usize = 0x10;
const OFF_NEXT_MODE: usize = 0x14;
const OFF_FLAGS: usize = 0x18;
const OFF_FROZEN: usize = 0x20;
const OFF_INSIDE_VIEW: usize = 0x22;
const OFF_TILT: usize = 0x28;
const OFF_LOOK_AROUND_WANT: usize = 0x2c;
const OFF_LOOK_AROUND: usize = 0x30;
const OFF_UP: usize = 0x4c;
const OFF_MODE_CHANGED: usize = 0x64;
const OFF_FREE_LOOK: usize = 0x94;

/// Exact 17-entry `cameraParams[i].values` verified against `Game.exe` VA `0x638700`.
pub const CAMERA_PARAMS_VALUES: [(u32, [f32; 10]); NUM_CAMERAS] = [
    (
        CAMERA_P_BEHIND,
        [0.5, 0.31, 0.09, 0.09, 0.3, 0.5, 0.2, 0.1, 0.27, 0.27],
    ),
    (CAMERA_P_IN, [0.1; 10]),
    (6, [0.5, 0.29, 0.09, 0.09, 0.3, 0.5, 0.2, 0.1, 0.27, 0.27]),
    (
        CAMERA_C_BEHIND_HELLBOY_11,
        [0.08, 0.14, 0.27, 0.35, 0.86, 0.4, 0.2, 0.6, 0.14, 0.54],
    ),
    (
        CAMERA_C_BEHIND_HELLBOY,
        [0.08, 0.14, 0.27, 0.35, 0.86, 0.4, 0.2, 0.6, 0.14, 0.54],
    ),
    (
        CAMERA_C_BEHIND_EMETH,
        [0.15, 0.05, 0.6, 0.2, 0.33, 0.33, 0.08, 0.65, 0.11, 0.28],
    ),
    (
        CAMERA_C_BEHIND3,
        [0.12, 0.02, 0.06, 0.5, 0.8, 0.36, 0.2, 1.0, 0.48, 0.2],
    ),
    (CAMERA_C_CHASE, [0.1; 10]),
    (CAMERA_C_IN, [0.1; 10]),
    (CAMERA_C_OVER, [0.1; 10]),
    (CAMERA_C_RAILWAY_IN, [0.1; 10]),
    (
        CAMERA_P_BEHIND_23,
        [0.5, 0.21, 0.09, 0.09, 0.3, 0.5, 0.2, 0.1, 0.27, 0.27],
    ),
    (5, [0.1; 10]),
    (21, [0.1; 10]),
    (CAMERA_C_LOCK, [0.1; 10]),
    (19, [0.1; 10]),
    (20, [0.1; 10]),
];

/// Look up the 10-float `S_camera_params::values` entry for a `CAMERA_*` mode.
pub fn camera_params_for_mode(mode: u32) -> Option<[f32; 10]> {
    CAMERA_PARAMS_VALUES
        .iter()
        .find(|(id, _)| *id == mode)
        .map(|(_, values)| *values)
}

/// Resolve a native `params` pointer (`0x638700 + i * 0x44 + 8`) to its float array.
pub fn camera_params_for_address(params_addr: u32) -> [f32; 10] {
    let first = CAMERA_PARAMS_BASE + CAMERA_VALUES_OFFSET;
    if params_addr >= first {
        let delta = params_addr - first;
        if delta.is_multiple_of(CAMERA_ENTRY_BYTES) {
            let index = (delta / CAMERA_ENTRY_BYTES) as usize;
            if let Some((_, values)) = CAMERA_PARAMS_VALUES.get(index) {
                return *values;
            }
        }
    }
    CAMERA_PARAMS_VALUES[0].1
}

/// Errors returned by live `GameCameraRuntime` operations over `ModelArena`.
#[derive(Debug)]
pub enum CameraRuntimeError {
    Begin(CameraBeginError),
    Prologue(CameraTickPrologueError),
    Model(ModelError),
}

impl From<CameraBeginError> for CameraRuntimeError {
    fn from(error: CameraBeginError) -> Self {
        Self::Begin(error)
    }
}

impl From<CameraTickPrologueError> for CameraRuntimeError {
    fn from(error: CameraTickPrologueError) -> Self {
        Self::Prologue(error)
    }
}

impl From<ModelError> for CameraRuntimeError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

/// Errors returned by settings-dependent camera setters (`set_car`, `link`).
#[derive(Debug)]
pub enum CameraRuntimeSettingsError<E> {
    Runtime(CameraRuntimeError),
    Settings(E),
}

impl<E> From<CameraRuntimeError> for CameraRuntimeSettingsError<E> {
    fn from(error: CameraRuntimeError) -> Self {
        Self::Runtime(error)
    }
}

/// Per-frame car kinematics read by `G_Camera::Tick` when `car` is active.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraCarKinematics {
    pub speed: f32,
    pub velocity: [f32; 3],
    /// Angle between car forward direction and velocity vector in radians.
    pub velocity_angle: f32,
    /// Bounding box dimensions (`car->GetVehicleSize(false)`).
    pub vehicle_size: [f32; 3],
    /// True while vehicle physics flags instability (`car->IsVehicleUnstable()`).
    pub unstable: bool,
}

impl Default for CameraCarKinematics {
    fn default() -> Self {
        Self {
            speed: 0.0,
            velocity: [0.0; 3],
            velocity_angle: 0.0,
            vehicle_size: [1.8, 1.5, 4.2],
            unstable: false,
        }
    }
}

/// Per-frame actor inputs read by `GameCameraRuntime::tick`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraTickInput {
    pub player_crouching: bool,
    pub car: CameraCarKinematics,
}

/// Result of a single `GameCameraRuntime::tick` call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraTickOutcome {
    /// Early-out in `G_Camera::Tick` prologue (`NoCamera`, `MenuIdle`, `Suspended`, `NoPlayer`).
    PrologueStopped(TickPrologueOutcome),
    /// Camera is locked (`CAMERA_C_LOCK`); frame untouched and `mode_changed` preserved.
    Locked { dt: f32 },
    /// Camera frame was updated in `ModelArena`.
    Updated {
        mode: u32,
        dt: f32,
        position: [f32; 3],
        direction: [f32; 3],
    },
    /// Mode advanced through `Tick` tail (`mode_changed` cleared) without a live placement path.
    UnhandledMode { mode: u32, dt: f32 },
}

struct FixedProfile(u32);
impl CameraProfile for FixedProfile {
    type Error = std::convert::Infallible;
    fn camera_setting(&mut self) -> Result<u32, Self::Error> {
        Ok(self.0)
    }
}

struct WantPosRequest {
    player_world_pos: [f32; 3],
    target: [f32; 3],
    pos: [f32; 3],
    look: [f32; 3],
    dt: f32,
}

mod lock;

/// Live `G_Camera` runtime combining the exact 0xa0-byte `C_game+0x4c` state,
/// native camera globals (`g_camera.cpp:48-179`), and `ModelArena` camera placement.
#[derive(Clone, Debug)]
pub struct GameCameraRuntime {
    raw: [u8; CAMERA_BYTES],
    saved_modes: Vec<lock::SavedMode>,
    camera_key: Option<CameraKey>,
    scene_key: Option<SceneKey>,
    player_frame: Option<FrameKey>,
    car_frame: Option<FrameKey>,
    link_frame: Option<FrameKey>,
    // Native `g_camera.cpp` globals.
    need_look_from_eyes: u32,
    naklon: f32,
    pokles_v_drepu: f32,
    rot_in_act: f32,
    faktor_v_ocich: f32,
    faktor_stability: f32,
    old_pos: [f32; 3],
    old_dir: [f32; 3],
    old_dist: f32,
    cam_in_pos: [f32; 3],
    cam_in_dir: [f32; 3],
    cam_behind_pos: [f32; 3],
    old_dir_y_behind: f32,
    old_dir_y_velocity: f32,
    free_look_x: f32,
    free_look_z: f32,
}

impl Default for GameCameraRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl GameCameraRuntime {
    /// Construct a new `GameCameraRuntime` initialized as `Reset()` with `CAMERA_P_BEHIND`.
    pub fn new() -> Self {
        let mut runtime = Self {
            raw: [0u8; CAMERA_BYTES],
            saved_modes: Vec::new(),
            camera_key: None,
            scene_key: None,
            player_frame: None,
            car_frame: None,
            link_frame: None,
            need_look_from_eyes: 0,
            naklon: 0.0,
            pokles_v_drepu: 0.0,
            rot_in_act: 0.0,
            faktor_v_ocich: 0.0,
            faktor_stability: 1.0,
            old_pos: [0.0; 3],
            old_dir: [0.0, 0.0, 1.0],
            old_dist: 1.0,
            cam_in_pos: [0.0; 3],
            cam_in_dir: [0.0, 0.0, 1.0],
            cam_behind_pos: [0.0; 3],
            old_dir_y_behind: 0.0,
            old_dir_y_velocity: 0.0,
            free_look_x: 0.0,
            free_look_z: 0.0,
        };
        runtime.reset_with_mode(CAMERA_P_BEHIND);
        runtime
    }

    pub fn raw(&self) -> &[u8; CAMERA_BYTES] {
        &self.raw
    }

    pub fn raw_mut(&mut self) -> &mut [u8; CAMERA_BYTES] {
        &mut self.raw
    }

    pub fn camera_key(&self) -> Option<CameraKey> {
        self.camera_key
    }

    pub fn scene_key(&self) -> Option<SceneKey> {
        self.scene_key
    }

    pub fn set_scene(&mut self, scene: Option<SceneKey>) {
        self.scene_key = scene;
    }

    pub fn player_frame(&self) -> Option<FrameKey> {
        self.player_frame
    }

    pub fn car_frame(&self) -> Option<FrameKey> {
        self.car_frame
    }

    pub fn link_frame(&self) -> Option<FrameKey> {
        self.link_frame
    }

    pub fn mode(&self) -> u32 {
        read_word(&self.raw, OFF_MODE)
    }

    pub fn next_mode(&self) -> u32 {
        read_word(&self.raw, OFF_NEXT_MODE)
    }

    pub fn flags(&self) -> u32 {
        read_word(&self.raw, OFF_FLAGS)
    }

    pub fn mode_changed(&self) -> bool {
        self.raw[OFF_MODE_CHANGED] != 0
    }

    pub fn is_inside_view(&self) -> bool {
        self.raw[OFF_INSIDE_VIEW] != 0
    }

    pub fn is_frozen(&self) -> bool {
        self.raw[OFF_FROZEN] != 0
    }

    pub fn set_frozen(&mut self, frozen: bool) {
        self.raw[OFF_FROZEN] = u8::from(frozen);
    }

    pub fn tilt(&self) -> f32 {
        read_f32(&self.raw, OFF_TILT)
    }

    pub fn set_tilt(&mut self, value: f32) {
        write_f32(&mut self.raw, OFF_TILT, value);
    }

    pub fn look_around_value(&self) -> f32 {
        read_f32(&self.raw, OFF_LOOK_AROUND)
    }

    pub fn look_around_want(&self) -> f32 {
        read_f32(&self.raw, OFF_LOOK_AROUND_WANT)
    }

    pub fn look_around(&mut self, dir: i32) {
        let _ = game_camera_begin::look_around(&mut self.raw, dir);
    }

    pub fn look_from_eyes(&self) -> bool {
        game_camera_begin::look_from_eyes(self.need_look_from_eyes)
    }

    pub fn naklon(&self) -> f32 {
        self.naklon
    }

    pub fn crouch_drop(&self) -> f32 {
        self.pokles_v_drepu
    }

    pub fn stability_factor(&self) -> f32 {
        self.faktor_stability
    }

    /// `G_Camera::SetModeChanged` (`GAME 0x5b4550`, `g_camera.h:256-259`).
    pub fn set_mode_changed(&mut self) {
        self.raw[OFF_MODE_CHANGED] = 1;
    }

    /// `G_Camera::Reset` (`GAME 0x5ed040`, `g_camera.cpp:195-219`) through
    /// [`crate::game_camera_reset::reset`].
    pub fn reset<P: CameraProfile>(
        &mut self,
        profile: &mut P,
    ) -> Result<(), CameraResetError<P::Error>> {
        self.camera_key = None;
        self.player_frame = None;
        self.car_frame = None;
        self.link_frame = None;
        self.saved_modes.clear();
        game_camera_reset::reset(&mut self.raw, profile, &mut self.need_look_from_eyes)
    }

    /// Convenience `G_Camera::Reset` with a caller-resolved profile camera mode.
    pub fn reset_with_mode(&mut self, mode: u32) {
        let mut profile = FixedProfile(mode);
        let _ = self.reset(&mut profile);
    }

    /// `G_Camera::End` (`GAME 0x5f3450`, `g_camera.cpp:1236-1259`) over the embedded slice
    /// and live `ModelArena` camera frame.
    pub fn end(&mut self, arena: &mut ModelArena) -> Result<EndOutcome, CameraRuntimeError> {
        let outcome = game_camera_begin::end(&self.raw)?;
        if let (EndOutcome::Classified(applied), Some(cam)) = (outcome, self.camera_key) {
            if applied.relink_primary {
                if let Some(primary) = self
                    .scene_key
                    .and_then(|scene| arena.primary_sector_frame(scene))
                {
                    arena.link_frame(cam.frame(), Some(primary), I3DLINK_UPDMATRIX)?;
                }
            }
            arena.camera_update(cam)?;
        }
        Ok(outcome)
    }

    /// `G_Camera::Begin` (`GAME 0x5f2ea0`, `g_camera.cpp:1149-1232`) over the embedded slice
    /// and live `ModelArena` camera frame.
    pub fn begin(&mut self, arena: &mut ModelArena) -> Result<BeginOutcome, CameraRuntimeError> {
        let outcome = game_camera_begin::begin(&mut self.raw, &mut self.need_look_from_eyes)?;
        if let (BeginOutcome::Applied(applied), Some(cam)) = (outcome, self.camera_key) {
            let mode = self.mode();
            if mode == CAMERA_C_IN {
                self.rot_in_act = 0.0;
            }
            match applied.link {
                BeginLink::CarFrame => {
                    if let Some(car) = self.car_frame {
                        arena.link_frame(cam.frame(), Some(car), 0)?;
                        arena.camera_set_direction(cam, [0.0, 0.0, 1.0], 0.0)?;
                    }
                }
                BeginLink::Link => {
                    arena.link_frame(cam.frame(), self.link_frame, I3DLINK_UPDMATRIX)?;
                }
                BeginLink::Primary | BeginLink::Death => {
                    if let Some(primary) = self
                        .scene_key
                        .and_then(|scene| arena.primary_sector_frame(scene))
                    {
                        arena.link_frame(cam.frame(), Some(primary), I3DLINK_UPDMATRIX)?;
                    }
                }
                BeginLink::Sniper => {}
            }
            arena.camera_update(cam)?;
        }
        Ok(outcome)
    }

    /// `G_Camera::SetCamera` (`GAME 0x5ed150`, `g_camera.cpp:229-234`):
    /// `End()`, store camera handle, `Begin()`.
    pub fn set_camera(
        &mut self,
        arena: &mut ModelArena,
        camera: Option<CameraKey>,
    ) -> Result<RebindOutcome, CameraRuntimeError> {
        let end_outcome = self.end(arena)?;
        self.camera_key = camera;
        write_word(
            &mut self.raw,
            OFF_CAMERA,
            frame_token(camera.map(CameraKey::frame)),
        );
        let begin_outcome = self.begin(arena)?;
        Ok(RebindOutcome {
            end: end_outcome,
            begin: begin_outcome,
        })
    }

    /// `G_Camera::SetPlayer` (`GAME 0x5ed170`, `g_camera.cpp:237-242`):
    /// `End()`, store player frame, `Begin()`.
    pub fn set_player(
        &mut self,
        arena: &mut ModelArena,
        player: Option<FrameKey>,
    ) -> Result<RebindOutcome, CameraRuntimeError> {
        let end_outcome = self.end(arena)?;
        self.player_frame = player;
        write_word(&mut self.raw, OFF_PLAYER, frame_token(player));
        let begin_outcome = self.begin(arena)?;
        Ok(RebindOutcome {
            end: end_outcome,
            begin: begin_outcome,
        })
    }

    /// `G_Camera::SetCar` (`GAME 0x5ed190`, `g_camera.cpp:246-259`):
    /// `End()`, store car frame, select profile car/foot camera (clearing `free_look` on foot),
    /// `Begin()`, `mode_changed = true`.
    pub fn set_car<S: CameraSettings>(
        &mut self,
        arena: &mut ModelArena,
        car: Option<FrameKey>,
        settings: &mut S,
    ) -> Result<SetCarOutcome, CameraRuntimeSettingsError<S::Error>> {
        let end_outcome = self.end(arena)?;
        self.car_frame = car;
        write_word(&mut self.raw, OFF_CAR, frame_token(car));
        if car.is_some() {
            let kept = settings
                .car_camera()
                .map_err(CameraRuntimeSettingsError::Settings)?;
            write_word(&mut self.raw, OFF_MODE, kept);
        } else {
            let kept = settings
                .foot_camera()
                .map_err(CameraRuntimeSettingsError::Settings)?;
            write_word(&mut self.raw, OFF_MODE, kept);
            self.raw[OFF_FREE_LOOK] = 0;
        }
        let begin_outcome = self.begin(arena)?;
        self.set_mode_changed();
        Ok(SetCarOutcome {
            end: end_outcome,
            begin: begin_outcome,
        })
    }

    /// `G_Camera::Link` (`GAME 0x5ed1e0`, `g_camera.cpp:263-270`).
    pub fn link<S: CameraSettings>(
        &mut self,
        arena: &mut ModelArena,
        frame: Option<FrameKey>,
        settings: &mut S,
    ) -> Result<SetModeOutcome, CameraRuntimeSettingsError<S::Error>> {
        self.link_frame = frame;
        write_word(&mut self.raw, OFF_LINK, frame_token(frame));
        let target_mode = if frame.is_some() {
            CAMERA_C_RAILWAY_IN
        } else {
            settings
                .foot_camera()
                .map_err(CameraRuntimeSettingsError::Settings)?
        };
        Ok(self.set_mode(arena, target_mode, true)?)
    }

    /// `G_Camera::SetMode` (`GAME 0x5ed400`, `g_camera.cpp:326-341`) with live `ModelArena`
    /// `End()`/`Begin()` execution when `begin_flag` is true.
    pub fn set_mode(
        &mut self,
        arena: &mut ModelArena,
        requested: u32,
        begin_flag: bool,
    ) -> Result<SetModeOutcome, CameraRuntimeError> {
        if requested == CAMERA_NEXT && self.next_mode() == 0 {
            return Ok(SetModeOutcome {
                applied: false,
                keep: ProfileKeep::None,
                end: None,
                begin: None,
            });
        }
        let end_outcome = if begin_flag {
            Some(self.end(arena)?)
        } else {
            None
        };
        let resolved = if requested == CAMERA_NEXT {
            self.next_mode()
        } else {
            requested
        };
        let keep = if (game_camera_begin::CAMERA_C_FIRST..game_camera_begin::CAMERA_C_END)
            .contains(&resolved)
        {
            ProfileKeep::CarCamera(resolved)
        } else if (game_camera_begin::CAMERA_P_FIRST..game_camera_begin::CAMERA_P_END)
            .contains(&resolved)
        {
            ProfileKeep::FootCamera(resolved)
        } else {
            ProfileKeep::None
        };
        write_word(&mut self.raw, OFF_MODE, resolved);
        let begin_outcome = if begin_flag {
            Some(self.begin(arena)?)
        } else {
            None
        };
        Ok(SetModeOutcome {
            applied: true,
            keep,
            end: end_outcome,
            begin: begin_outcome,
        })
    }

    /// `G_Camera::EnableFreeLook` (`GAME 0x5f34c0`, `g_camera.cpp:1264-1274`).
    pub fn enable_free_look(
        &mut self,
        arena: &mut ModelArena,
        on: bool,
        behind: bool,
    ) -> Result<Option<SetModeOutcome>, CameraRuntimeError> {
        if self.raw[OFF_FREE_LOOK] == 0 {
            self.free_look_x = 0.0;
            self.free_look_z = 0.0;
        }
        self.raw[OFF_FREE_LOOK] = u8::from(on);
        let mode = self.mode();
        if behind
            && mode > CAMERA_C_BEHIND_HELLBOY
            && (CAMERA_C_CHASE..game_camera_begin::CAMERA_C_END).contains(&mode)
        {
            Ok(Some(self.set_mode(arena, CAMERA_C_BEHIND_HELLBOY, true)?))
        } else {
            Ok(None)
        }
    }

    /// `G_Camera::Tick` (`GAME 0x5ed4c0`, `g_camera.cpp:371-1022`) without external world
    /// collision push-out.
    pub fn tick(
        &mut self,
        arena: &mut ModelArena,
        time_ms: u32,
        input: &CameraTickInput,
    ) -> Result<CameraTickOutcome, CameraRuntimeError> {
        self.tick_with_collision(arena, time_ms, input, |_, _, _| None)
    }

    /// `G_Camera::Tick` (`GAME 0x5ed4c0`) with an optional sphere-sweep collision callback
    /// `(origin, delta, radius) -> Option<hit_pos>` mirroring `gifCollision.TestSphereB`.
    pub fn tick_with_collision<F>(
        &mut self,
        arena: &mut ModelArena,
        time_ms: u32,
        input: &CameraTickInput,
        mut sphere_test: F,
    ) -> Result<CameraTickOutcome, CameraRuntimeError>
    where
        F: FnMut([f32; 3], [f32; 3], f32) -> Option<[f32; 3]>,
    {
        let prologue =
            game_camera_tick_prologue::tick_prologue(&self.raw, &mut self.naklon, time_ms)?;
        let (params_addr, dt) = match prologue {
            TickPrologueOutcome::Advanced { params, dt } => (params, dt),
            other => return Ok(CameraTickOutcome::PrologueStopped(other)),
        };

        let clamped_ms = time_ms.min(MAX_TICK_TIME);
        let p = camera_params_for_address(params_addr);
        let mode = self.mode();

        if mode == CAMERA_C_LOCK {
            return Ok(CameraTickOutcome::Locked { dt });
        }

        let Some(cam) = self.camera_key else {
            return Ok(CameraTickOutcome::PrologueStopped(
                TickPrologueOutcome::NoCamera {
                    params: params_addr,
                },
            ));
        };
        let Some(player_frame) = self.player_frame else {
            return Ok(CameraTickOutcome::PrologueStopped(
                TickPrologueOutcome::NoPlayer {
                    params: params_addr,
                },
            ));
        };

        // `CAMPF_EYES` head-proximity check (`g_camera.cpp:462-487`).
        if (self.flags() & CAMPF_EYES) != 0 {
            let mut need = (f32::from_bits(self.need_look_from_eyes) - dt).max(0.0);
            let player_pos = arena.frame_world_position(player_frame)?;
            let head = [
                player_pos[0],
                player_pos[1] + (EYE_HEIGHT - self.pokles_v_drepu),
                player_pos[2],
            ];
            if vec_len_sq(vec_sub(head, self.cam_behind_pos)) < 1.0 {
                need = 0.25;
            }
            self.need_look_from_eyes = need.to_bits();
            let eye_step = clamped_ms as f32 * 0.002;
            if need > 0.0 {
                self.faktor_v_ocich = (self.faktor_v_ocich + eye_step).min(1.0);
            } else if self.faktor_v_ocich > 0.0 {
                self.faktor_v_ocich = (self.faktor_v_ocich - eye_step).max(0.0);
            }
        }

        // `LookAround` interpolation (`g_camera.cpp:489-503`).
        let want = self.look_around_want();
        let mut cur = self.look_around_value();
        if want != cur {
            let step = clamped_ms as f32 * 0.008;
            if want > cur {
                cur = (cur + step).min(want);
            } else {
                cur = (cur - step).max(want);
            }
            write_f32(&mut self.raw, OFF_LOOK_AROUND, cur);
        }

        let outcome = if let Some(car_frame) = self.car_frame {
            self.tick_car(
                arena,
                cam,
                car_frame,
                mode,
                clamped_ms,
                dt,
                &p,
                &input.car,
                &mut sphere_test,
            )?
        } else {
            self.tick_on_foot(
                arena,
                cam,
                player_frame,
                mode,
                dt,
                &p,
                input.player_crouching,
                &mut sphere_test,
            )?
        };

        // Tail clears `mode_changed` (`g_camera.cpp:1021`).
        self.raw[OFF_MODE_CHANGED] = 0;
        Ok(outcome)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_car<F>(
        &mut self,
        arena: &mut ModelArena,
        cam: CameraKey,
        car_frame: FrameKey,
        mode: u32,
        clamped_ms: u32,
        dt: f32,
        p: &[f32; 10],
        car: &CameraCarKinematics,
        sphere_test: &mut F,
    ) -> Result<CameraTickOutcome, CameraRuntimeError>
    where
        F: FnMut([f32; 3], [f32; 3], f32) -> Option<[f32; 3]>,
    {
        if car.unstable {
            if self.faktor_stability > 0.0 {
                self.faktor_stability = (self.faktor_stability - clamped_ms as f32 * 0.01).max(0.0);
            }
        } else if self.faktor_stability < 1.0 {
            self.faktor_stability = (self.faktor_stability + clamped_ms as f32 * 0.003).min(1.0);
        }
        let mode_changed = self.mode_changed();
        if mode_changed {
            self.faktor_stability = 0.0;
        }

        let car_pos = arena.frame_world_position(car_frame)?;
        let car_dir = arena.frame_world_direction(car_frame)?;
        let look_around = self.look_around_value();

        match mode {
            CAMERA_C_BEHIND_HELLBOY | CAMERA_C_BEHIND_EMETH | CAMERA_C_BEHIND3 => {
                let speed = car.speed / 15.0;
                let k = dt * 40.0;
                let mut f = (k * p[CAMV_DIR_FILTER] * speed * speed) * self.faktor_stability;
                if f > 1.0 {
                    f = 1.0;
                }
                if mode_changed {
                    f = 1.0;
                    self.old_dir_y_behind = 0.0;
                }
                let mut dir = vec_scale(car_dir, p[CAMV_C_HEADING] * 10.0);
                if !mode_changed && car.speed > 0.001 {
                    let vel_term = vec_scale(car.velocity, (p[CAMV_C_VELOCITY] * 10.0) / car.speed);
                    dir = vec_add(dir, vel_term);
                }
                dir[1] = (dir[1] * f + (1.0 - f) * self.old_dir_y_behind) * self.faktor_stability;
                self.old_dir_y_behind = dir[1];
                dir = vec_normalize(dir);

                let c = (look_around * PI).cos();
                let s = (look_around * PI).sin();
                dir = vec_scale(dir, p[CAMV_C_ALONG] * 20.0);
                dir[1] -= p[CAMV_C_DOWN] * 10.0;
                let mut pos = [-dir[0], -dir[1] + p[CAMV_C_HEIGHT] * 10.0, -dir[2]];
                let pos_k = k * p[CAMV_POS_FILTER];
                dir = vec_add(vec_scale(dir, f), vec_scale(self.old_dir, 1.0 - f));
                pos = vec_add(vec_scale(pos, pos_k), vec_scale(self.old_pos, 1.0 - pos_k));
                self.old_pos = pos;
                self.old_dir = dir;

                dir = vec_scale(vec_normalize(dir), p[CAMV_C_DISTANCE] * 10.0);
                let side = vec_normalize([car_dir[2], 0.0, -car_dir[0]]);
                let mut look = if c >= 0.0 {
                    vec_add(
                        vec_scale(dir, 1.0 - s.abs()),
                        vec_scale(side, p[CAMV_C_SIDE] * 10.0 * s),
                    )
                } else {
                    vec_add(
                        vec_scale(car_dir, p[CAMV_C_SIDE] * 10.0 * (s.abs() - 1.0)),
                        vec_scale(side, p[CAMV_C_SIDE] * 10.0 * s),
                    )
                };
                let max_y = -(car.vehicle_size[1] - p[CAMV_C_HEIGHT] * 10.0);
                if look[1] > max_y {
                    look[1] = max_y;
                }
                let target = [car_pos[0], car_pos[1] + p[CAMV_C_HEIGHT] * 10.0, car_pos[2]];
                let (cam_pos, cam_dir) =
                    self.want_pos_car(arena, cam, target, look, sphere_test)?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: cam_pos,
                    direction: cam_dir,
                })
            }
            CAMERA_C_BEHIND_HELLBOY_11 => {
                let mut s_norm = car.speed / 15.0;
                let t = dt * 40.0;
                let mut k = (t * p[CAMV_DIR_FILTER] * s_norm * s_norm) * self.faktor_stability;
                if k > 1.0 {
                    k = 1.0;
                }
                if mode_changed {
                    k = 1.0;
                    self.old_dir_y_velocity = 0.0;
                }
                let mut dir = vec_scale(car_dir, p[CAMV_C_HEADING] * 10.0);
                if !mode_changed && car.speed > 0.001 {
                    let vel_term = vec_scale(car.velocity, (p[CAMV_C_VELOCITY] * 10.0) / car.speed);
                    dir = vec_add(dir, vel_term);
                }
                dir[1] = (dir[1] * k + self.old_dir_y_velocity * (1.0 - k)) * self.faktor_stability;
                self.old_dir_y_velocity = dir[1];
                dir = vec_normalize(dir);
                if s_norm > 1.0 {
                    s_norm = 1.0;
                }
                let sign = if car.speed > 0.4 {
                    if car.velocity_angle < PI * 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                } else {
                    0.0
                };
                dir = vec_normalize(vec_add(
                    vec_scale(dir, s_norm),
                    vec_scale(car_dir, sign * (1.0 - s_norm)),
                ));

                let c = (look_around * PI).cos();
                let sn = (look_around * PI).sin();
                dir = vec_scale(dir, p[CAMV_C_ALONG] * 20.0);
                dir[1] -= p[CAMV_C_DOWN] * 10.0;
                let mut pos = [-dir[0], -dir[1] + p[CAMV_C_HEIGHT] * 10.0, -dir[2]];
                let pos_k = t * p[CAMV_POS_FILTER];
                dir = vec_add(vec_scale(dir, k), vec_scale(self.old_dir, 1.0 - k));
                pos = vec_add(vec_scale(pos, pos_k), vec_scale(self.old_pos, 1.0 - pos_k));
                self.old_pos = pos;
                self.old_dir = dir;

                dir = vec_scale(vec_normalize(dir), p[CAMV_C_DISTANCE] * 10.0);
                let right = vec_normalize([car_dir[2], 0.0, -car_dir[0]]);
                let mut look = if c >= 0.0 {
                    vec_add(
                        vec_scale(dir, 1.0 - sn.abs()),
                        vec_scale(right, p[CAMV_C_SIDE] * 10.0 * sn),
                    )
                } else {
                    vec_add(
                        vec_scale(car_dir, p[CAMV_C_SIDE] * 10.0 * (sn.abs() - 1.0)),
                        vec_scale(right, p[CAMV_C_SIDE] * 10.0 * sn),
                    )
                };
                let max_y = -(car.vehicle_size[1] - p[CAMV_C_HEIGHT] * 10.0);
                if look[1] > max_y {
                    look[1] = max_y;
                }
                let target = [car_pos[0], car_pos[1] + p[CAMV_C_HEIGHT] * 10.0, car_pos[2]];
                let (cam_pos, cam_dir) =
                    self.want_pos_car(arena, cam, target, look, sphere_test)?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: cam_pos,
                    direction: cam_dir,
                })
            }
            CAMERA_C_CHASE | CAMERA_C_OVER => {
                let dir = [(look_around * PI).sin(), 0.0, (look_around * PI).cos()];
                arena.camera_set_direction(cam, dir, 0.0)?;
                arena.camera_update(cam)?;
                let pos = arena.frame_world_position(cam.frame())?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: pos,
                    direction: dir,
                })
            }
            CAMERA_C_ABOVE => {
                let pos = [car_pos[0], car_pos[1] + 50.0, car_pos[2]];
                let dir = [0.0, -1.0, 0.0];
                arena.camera_set_position(cam, pos)?;
                arena.camera_set_direction(cam, dir, 0.0)?;
                arena.camera_update(cam)?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: pos,
                    direction: dir,
                })
            }
            _ => Ok(CameraTickOutcome::UnhandledMode { mode, dt }),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_on_foot<F>(
        &mut self,
        arena: &mut ModelArena,
        cam: CameraKey,
        player_frame: FrameKey,
        mode: u32,
        dt: f32,
        p: &[f32; 10],
        player_crouching: bool,
        sphere_test: &mut F,
    ) -> Result<CameraTickOutcome, CameraRuntimeError>
    where
        F: FnMut([f32; 3], [f32; 3], f32) -> Option<[f32; 3]>,
    {
        // Crouch drop `poklesVDrepu` (`g_camera.cpp:781-792`).
        if player_crouching {
            self.pokles_v_drepu = (self.pokles_v_drepu + dt * 2.3).min(0.7);
        } else {
            self.pokles_v_drepu = (self.pokles_v_drepu - dt * 2.8).max(0.0);
        }

        let player_pos = arena.frame_world_position(player_frame)?;
        let player_dir = arena.frame_world_direction(player_frame)?;
        let tilt = self.tilt();
        let s = (tilt * PI).sin();
        let c = (tilt * PI).cos();

        match mode {
            CAMERA_P_BEHIND => {
                write_vec3(&mut self.raw, OFF_UP, [0.0, 1.0, 0.0]);
                let target_off = vec_add(
                    vec_scale(player_dir, p[CAMV_P_AHEAD] * 10.0 - 5.0),
                    [0.0, p[CAMV_P_HEIGHT] * 5.0 - self.pokles_v_drepu, 0.0],
                );
                let behind = vec_add(
                    vec_add(
                        target_off,
                        vec_scale(player_dir, c * p[CAMV_P_BEHIND] * -5.0),
                    ),
                    [0.0, s * p[CAMV_P_ABOVE] * 5.0, 0.0],
                );
                let d = [player_dir[0] * s, c, player_dir[2] * s];
                let eye_off = vec_add(behind, vec_scale(d, p[CAMV_P_ALONG] * 10.0 - 5.0));

                let neck = find_neck_frame(arena, player_frame);
                self.cam_in_pos = match neck {
                    Some(neck_key) => {
                        let neck_pos = arena.frame_world_position(neck_key)?;
                        [neck_pos[0], neck_pos[1] + 0.2, neck_pos[2]]
                    }
                    None => [player_pos[0], player_pos[1] + EYE_HEIGHT, player_pos[2]],
                };
                self.cam_in_dir = [player_dir[0] * s, c, player_dir[2] * s];

                let req = WantPosRequest {
                    player_world_pos: player_pos,
                    target: vec_add(target_off, player_pos),
                    pos: vec_add(eye_off, player_pos),
                    look: d,
                    dt,
                };
                let (cam_pos, cam_dir) = self.want_pos(arena, cam, req, p, sphere_test)?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: cam_pos,
                    direction: cam_dir,
                })
            }
            CAMERA_P_IN => {
                let neck = find_neck_frame(arena, player_frame);
                let (base_dir, pos) = match neck {
                    Some(neck_key) => {
                        let neck_dir = arena.frame_world_direction(neck_key)?;
                        let neck_pos = arena.frame_world_position(neck_key)?;
                        (neck_dir, [neck_pos[0], neck_pos[1] + 0.2, neck_pos[2]])
                    }
                    None => (
                        player_dir,
                        [player_pos[0], player_pos[1] + 1.75, player_pos[2]],
                    ),
                };
                let look = [base_dir[0] * s, c, base_dir[2] * s];
                let safe_look = safe_direction(look);
                arena.camera_set_position(cam, pos)?;
                arena.camera_set_direction(cam, safe_look, 0.0)?;
                arena.camera_update(cam)?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: pos,
                    direction: safe_look,
                })
            }
            CAMERA_C_RAILWAY_IN | CAMERA_P_BEHIND_23 => {
                let local_pos = arena.frame_local_position(player_frame)?;
                let height = if mode == CAMERA_C_RAILWAY_IN {
                    1.85
                } else {
                    1.45
                };
                let pos = [local_pos[0], local_pos[1] + height, local_pos[2]];
                let look = safe_direction([player_dir[0] * s, c, player_dir[2] * s]);
                arena.camera_set_direction(cam, look, 0.0)?;
                arena.camera_set_position(cam, pos)?;
                arena.camera_update(cam)?;
                Ok(CameraTickOutcome::Updated {
                    mode,
                    dt,
                    position: pos,
                    direction: look,
                })
            }
            _ => Ok(CameraTickOutcome::UnhandledMode { mode, dt }),
        }
    }

    /// `G_Camera::WantPosCar` (`GAME 0x5f2100`, `g_camera.cpp:1028-1052`).
    fn want_pos_car<F>(
        &mut self,
        arena: &mut ModelArena,
        cam: CameraKey,
        target: [f32; 3],
        look: [f32; 3],
        sphere_test: &mut F,
    ) -> Result<([f32; 3], [f32; 3]), CameraRuntimeError>
    where
        F: FnMut([f32; 3], [f32; 3], f32) -> Option<[f32; 3]>,
    {
        let mut dir = look;
        if dir[1] < -5.0 {
            dir = vec_scale(dir, -5.0 / dir[1]);
        }
        let mut pos = vec_sub(target, dir);
        if let Some(hit) = sphere_test(target, vec_neg(dir), 0.35) {
            pos = hit;
        }
        let safe_dir = safe_direction(dir);
        arena.camera_set_position(cam, pos)?;
        arena.camera_set_direction(cam, safe_dir, 0.0)?;
        arena.camera_update(cam)?;
        Ok((pos, safe_dir))
    }

    /// `G_Camera::WantPos` (`GAME 0x5f2580`, `g_camera.cpp:1058-1140`).
    fn want_pos<F>(
        &mut self,
        arena: &mut ModelArena,
        cam: CameraKey,
        req: WantPosRequest,
        p: &[f32; 10],
        sphere_test: &mut F,
    ) -> Result<([f32; 3], [f32; 3]), CameraRuntimeError>
    where
        F: FnMut([f32; 3], [f32; 3], f32) -> Option<[f32; 3]>,
    {
        let mut mid = vec_add(
            vec_scale(vec_add(req.pos, vec_scale(req.look, 2.0)), 0.5),
            vec_scale(req.target, 0.5),
        );
        let mut front = vec_add(req.pos, vec_scale(req.look, 0.33));
        if req.look[1] < 0.0 {
            let head = [
                req.player_world_pos[0],
                req.player_world_pos[1] + 1.6,
                req.player_world_pos[2],
            ];
            if let Some(hit) = sphere_test(head, vec_sub(mid, head), 0.29) {
                mid = hit;
            }
        }
        if let Some(hit) = sphere_test(mid, vec_sub(front, mid), 0.29) {
            front = hit;
        }
        let mut cam_pos = [front[0], front[1] + 0.1, front[2]];
        if let Some(hit) = sphere_test(front, vec_sub(cam_pos, front), 0.29) {
            cam_pos = hit;
        }

        let mut dir = req.look;
        cam_pos = vec_sub(cam_pos, req.target);
        let mut dist = 1.0f32;

        if !self.mode_changed() {
            let t = (req.dt * 40.0).min(1.0);
            let df = p[CAMV_DIR_FILTER] * t;
            let pf = p[CAMV_POS_FILTER] * t;
            dir = vec_add(vec_scale(dir, df), vec_scale(self.old_dir, 1.0 - df));
            cam_pos = vec_add(vec_scale(cam_pos, pf), vec_scale(self.old_pos, 1.0 - pf));
            dist = dist * dist * p[CAMV_DIR_FILTER] + self.old_dist * (1.0 - p[CAMV_DIR_FILTER]);
        }

        let mut final_pos = vec_add(cam_pos, req.target);
        let safe_dir = safe_direction(dir);
        if !self.is_frozen() {
            self.cam_behind_pos = final_pos;
            final_pos = vec_add(
                vec_scale(self.cam_behind_pos, 1.0 - self.faktor_v_ocich),
                vec_scale(self.cam_in_pos, self.faktor_v_ocich),
            );
            arena.camera_set_position(cam, final_pos)?;
            arena.camera_set_direction(cam, safe_dir, 0.0)?;
            arena.camera_update(cam)?;
        }

        self.old_pos = cam_pos;
        self.old_dir = dir;
        self.old_dist = dist;
        Ok((final_pos, safe_dir))
    }
}

fn find_neck_frame(arena: &ModelArena, player_frame: FrameKey) -> Option<FrameKey> {
    get_child_frame_in_arena(
        arena,
        player_frame,
        Some(b"neck"),
        ENUMF_ALL,
        MAX_LOOKUP_VISITS,
    )
    .ok()
    .flatten()
}

fn frame_token(frame: Option<FrameKey>) -> u32 {
    match frame {
        Some(key) => key.0 | 0x8000_0000,
        None => 0,
    }
}

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_f32(bytes: &[u8], offset: usize) -> f32 {
    f32::from_bits(read_word(bytes, offset))
}

fn write_f32(bytes: &mut [u8], offset: usize, value: f32) {
    write_word(bytes, offset, value.to_bits());
}

fn write_vec3(bytes: &mut [u8], offset: usize, v: [f32; 3]) {
    write_f32(bytes, offset, v[0]);
    write_f32(bytes, offset + 4, v[1]);
    write_f32(bytes, offset + 8, v[2]);
}

fn vec_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec_neg(v: [f32; 3]) -> [f32; 3] {
    [-v[0], -v[1], -v[2]]
}

fn vec_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn vec_len_sq(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn vec_normalize(v: [f32; 3]) -> [f32; 3] {
    let len_sq = vec_len_sq(v);
    if len_sq > 1e-12 {
        let inv = 1.0 / len_sq.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn safe_direction(v: [f32; 3]) -> [f32; 3] {
    if vec_len_sq(v) > 1e-12 {
        v
    } else {
        [0.0, 0.0, 1.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        driver_scene::{
            DriverSceneContext, DriverSceneOwner, DriverSceneScreen, NativeSceneSoundDriver,
        },
        itexture::{CpuTextureStorage, TextureImageError, TextureImageSource, TextureResources},
        native_precision::Pc24PrecisionState,
        scene_resources::{SceneResources, SceneScreen},
    };

    struct TestScreen;
    impl SceneScreen for TestScreen {
        type Error = ();
        fn screen_sx(&mut self) -> Result<i32, ()> {
            Ok(800)
        }
        fn screen_sy(&mut self) -> Result<i32, ()> {
            Ok(600)
        }
    }
    impl DriverSceneScreen for TestScreen {
        fn viewport_rectangle(&mut self) -> Result<[i32; 4], ()> {
            Ok([0, 0, 800, 600])
        }
    }

    struct EmptyImages;
    impl TextureImageSource for EmptyImages {
        fn read_image(&mut self, _: &[u8]) -> Result<Vec<u8>, TextureImageError> {
            Err(TextureImageError::Missing)
        }
    }

    struct TestSettings {
        foot: u32,
        car: u32,
    }
    impl CameraSettings for TestSettings {
        type Error = &'static str;
        fn car_camera(&mut self) -> Result<u32, Self::Error> {
            Ok(self.car)
        }
        fn foot_camera(&mut self) -> Result<u32, Self::Error> {
            Ok(self.foot)
        }
    }

    #[allow(dead_code)]
    struct TestWorld {
        arena: ModelArena,
        resources: SceneResources,
        textures: TextureResources,
        storage: CpuTextureStorage,
        driver: DriverSceneOwner,
        scene: SceneKey,
        camera: CameraKey,
    }

    impl TestWorld {
        fn new() -> Self {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut TestScreen,
                    &mut EmptyImages,
                    NativeSceneSoundDriver::Absent,
                )
                .unwrap();
            let camera = driver
                .create_camera_frame(&mut arena, &resources, scene, &mut TestScreen)
                .unwrap();
            Self {
                arena,
                resources,
                textures,
                storage,
                driver,
                scene,
                camera,
            }
        }
    }

    #[test]
    fn params_table_matches_native_addresses_and_modes() {
        assert_eq!(
            camera_params_for_address(0x638708),
            camera_params_for_mode(CAMERA_P_BEHIND).unwrap()
        );
        // Entry 4 is CAMERA_C_BEHIND_HELLBOY: 0x638700 + 4*0x44 + 8 = 0x638818.
        assert_eq!(
            camera_params_for_address(0x638818),
            camera_params_for_mode(CAMERA_C_BEHIND_HELLBOY).unwrap()
        );
        // Entry 5 is CAMERA_C_BEHIND_EMETH: 0x638700 + 5*0x44 + 8 = 0x63885c.
        assert_eq!(
            camera_params_for_address(0x63885c),
            camera_params_for_mode(CAMERA_C_BEHIND_EMETH).unwrap()
        );
    }

    #[test]
    fn on_foot_p_behind_positions_camera_behind_and_above_player_and_clears_mode_changed() {
        Pc24PrecisionState::default().run(|| {
            let mut world = TestWorld::new();
            let player = world.arena.create_dummy_frame().unwrap();
            world
                .arena
                .set_frame_position(player, [10.0, 0.0, 20.0])
                .unwrap();
            world
                .arena
                .set_frame_direction(player, [0.0, 0.0, 1.0], 0.0)
                .unwrap();
            world.arena.update_frame(player).unwrap();

            let mut cam_rt = GameCameraRuntime::new();
            cam_rt.set_scene(Some(world.scene));
            cam_rt.reset_with_mode(CAMERA_P_BEHIND);
            cam_rt
                .set_camera(&mut world.arena, Some(world.camera))
                .unwrap();
            cam_rt.set_player(&mut world.arena, Some(player)).unwrap();
            cam_rt.set_mode_changed();
            assert!(cam_rt.mode_changed());

            // Camera should be linked to the scene primary sector after Begin.
            let primary = world.arena.primary_sector_frame(world.scene);
            assert_eq!(
                world.arena.links(world.camera.frame()).unwrap().parent,
                primary
            );

            let out = cam_rt
                .tick(&mut world.arena, 16, &CameraTickInput::default())
                .unwrap();
            assert!(!cam_rt.mode_changed());
            match out {
                CameraTickOutcome::Updated {
                    mode,
                    position,
                    direction,
                    ..
                } => {
                    assert_eq!(mode, CAMERA_P_BEHIND);
                    // Exact `CAMERA_P_BEHIND` geometry at tilt=0.5:
                    // behind player by 1.67m, up by 2.1m, facing +Z.
                    assert!((position[0] - 10.0).abs() < 1e-4);
                    assert!((position[1] - 2.1).abs() < 1e-4);
                    assert!((position[2] - (20.0 - 1.67)).abs() < 1e-4);
                    assert!((direction[2] - 1.0).abs() < 1e-4);
                }
                other => panic!("expected Updated, got {other:?}"),
            }

            let arena_pos = world
                .arena
                .frame_world_position(world.camera.frame())
                .unwrap();
            assert!((arena_pos[0] - 10.0).abs() < 1e-4);
            assert!((arena_pos[1] - 2.1).abs() < 1e-4);
            assert!((arena_pos[2] - 18.33).abs() < 1e-4);

            // Crouching drops the camera smoothly.
            let crouch_input = CameraTickInput {
                player_crouching: true,
                ..CameraTickInput::default()
            };
            for _ in 0..20 {
                cam_rt.tick(&mut world.arena, 50, &crouch_input).unwrap();
            }
            assert!((cam_rt.crouch_drop() - 0.7).abs() < 1e-5);
            let crouched_pos = world
                .arena
                .frame_world_position(world.camera.frame())
                .unwrap();
            assert!(crouched_pos[1] < arena_pos[1] - 0.5);
        });
    }

    #[test]
    fn behind_car_chase_cameras_follow_car_and_collision_pushes_camera_inward() {
        Pc24PrecisionState::default().run(|| {
            let mut world = TestWorld::new();
            let player = world.arena.create_dummy_frame().unwrap();
            let car = world.arena.create_dummy_frame().unwrap();
            world
                .arena
                .set_frame_position(car, [50.0, 1.0, 100.0])
                .unwrap();
            world
                .arena
                .set_frame_direction(car, [0.0, 0.0, 1.0], 0.0)
                .unwrap();
            world.arena.update_frame(car).unwrap();

            let mut settings = TestSettings {
                foot: CAMERA_P_BEHIND,
                car: CAMERA_C_BEHIND_HELLBOY,
            };

            let mut cam_rt = GameCameraRuntime::new();
            cam_rt.set_scene(Some(world.scene));
            cam_rt
                .set_camera(&mut world.arena, Some(world.camera))
                .unwrap();
            cam_rt.set_player(&mut world.arena, Some(player)).unwrap();
            cam_rt
                .set_car(&mut world.arena, Some(car), &mut settings)
                .unwrap();
            assert_eq!(cam_rt.mode(), CAMERA_C_BEHIND_HELLBOY);
            assert!(cam_rt.mode_changed());

            let input = CameraTickInput {
                player_crouching: false,
                car: CameraCarKinematics {
                    speed: 15.0,
                    velocity: [0.0, 0.0, 15.0],
                    velocity_angle: 0.0,
                    vehicle_size: [1.8, 1.5, 4.2],
                    unstable: false,
                },
            };

            // Tick in Hellboy, Emeth, Behind3, and Hellboy Velocity modes.
            for mode in [
                CAMERA_C_BEHIND_HELLBOY,
                CAMERA_C_BEHIND_EMETH,
                CAMERA_C_BEHIND3,
                CAMERA_C_BEHIND_HELLBOY_11,
            ] {
                cam_rt.set_mode(&mut world.arena, mode, true).unwrap();
                let out = cam_rt.tick(&mut world.arena, 25, &input).unwrap();
                match out {
                    CameraTickOutcome::Updated {
                        mode: got_mode,
                        position,
                        direction,
                        ..
                    } => {
                        assert_eq!(got_mode, mode);
                        // Camera sits behind the car (-Z from z=100) and above car y=1.
                        assert!(position[2] < 100.0, "mode {mode} pos {position:?}");
                        assert!(position[1] > 1.0, "mode {mode} pos {position:?}");
                        assert!(direction[2] > 0.0, "mode {mode} dir {direction:?}");
                    }
                    other => panic!("mode {mode}: expected Updated, got {other:?}"),
                }
            }

            // Collision push-out overrides the placed camera position.
            let pushed = [50.0, 2.0, 97.5];
            let out = cam_rt
                .tick_with_collision(&mut world.arena, 25, &input, |_, _, _| Some(pushed))
                .unwrap();
            match out {
                CameraTickOutcome::Updated { position, .. } => assert_eq!(position, pushed),
                other => panic!("expected Updated, got {other:?}"),
            }

            // Exiting car switches back to profile foot camera.
            cam_rt
                .set_car(&mut world.arena, None, &mut settings)
                .unwrap();
            assert_eq!(cam_rt.mode(), CAMERA_P_BEHIND);
            assert_eq!(cam_rt.car_frame(), None);
        });
    }

    #[test]
    fn prologue_guards_stop_without_camera_or_player_or_when_frozen() {
        Pc24PrecisionState::default().run(|| {
            let mut world = TestWorld::new();
            let mut cam_rt = GameCameraRuntime::new();

            // No camera bound -> NoCamera.
            let out = cam_rt
                .tick(&mut world.arena, 16, &CameraTickInput::default())
                .unwrap();
            assert!(matches!(
                out,
                CameraTickOutcome::PrologueStopped(TickPrologueOutcome::NoCamera { .. })
            ));

            // Camera bound, no player -> NoPlayer.
            cam_rt
                .set_camera(&mut world.arena, Some(world.camera))
                .unwrap();
            let out = cam_rt
                .tick(&mut world.arena, 16, &CameraTickInput::default())
                .unwrap();
            assert!(matches!(
                out,
                CameraTickOutcome::PrologueStopped(TickPrologueOutcome::NoPlayer { .. })
            ));

            // Frozen camera -> Suspended.
            let player = world.arena.create_dummy_frame().unwrap();
            cam_rt.set_player(&mut world.arena, Some(player)).unwrap();
            cam_rt.set_frozen(true);
            let out = cam_rt
                .tick(&mut world.arena, 16, &CameraTickInput::default())
                .unwrap();
            assert!(matches!(
                out,
                CameraTickOutcome::PrologueStopped(TickPrologueOutcome::Suspended { .. })
            ));
        });
    }
}
