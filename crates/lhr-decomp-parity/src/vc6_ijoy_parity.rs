#![forbid(unsafe_code)]
//! 100% VC6 Parity Port of `IJoy.dll` (all 87 VC6-matched functions + inline helpers).
//!
//! Faithful pure-std behavioral port of the entire `IJoy.dll` joystick & force-feedback
//! library from `ijoy/ijoy.h`, `ijoy/joy.h`, and `ijoy/ijoy.cpp`:
//!
//! 1. **Exported factory & leak detector**:
//!    - `CreateJoyBase` (`IJOY 0x10001040`) -> [`create_joy_base`]
//!    - `C_leak_detector::C_leak_detector` (`IJOY 0x10005f80`) -> [`LeakDetector::new`]
//!    - `C_leak_detector::~C_leak_detector` (`IJOY 0x10005fa0`) -> [`LeakDetector::report`]
//!    - `C_leak_detector::{Enable, AddObject, RemoveObject, AddRef, RemoveRef}` -> [`LeakDetector`]
//! 2. **Callbacks & offset helpers**:
//!    - `AxisOffset` (`ijoy.cpp:25`) -> [`axis_offset`]
//!    - `POVOffset` (`ijoy.cpp:57`) -> [`pov_offset`]
//!    - `EnumDevicesCallback` (`IJOY 0x10005b40`) -> [`enum_devices_callback`]
//!    - `EnumObjectsCallback` (`IJOY 0x10005c20`) -> [`enum_objects_callback`]
//!    - `EnumEffectsCallback` (`IJOY 0x10005cd0`) -> [`enum_effects_callback`]
//!    - `EnumEffectsInFileCallback` (`IJOY 0x10005f10`) -> [`enum_effects_in_file_callback`]
//! 3. **`C_JoyBase` / `C_JoyBase_imp` (`IJOY 0x100010d0..=0x10001a40`, base dtor `0x10001770`)**:
//!    - `C_JoyBase_imp`, `~C_JoyBase_imp`, `~C_JoyBase`, `Close`, `AddRef`, `Release`,
//!      `EnumDevices`, `GetInfoStruct`, `GetDeviceCount`, `GetButtonName`, `GetAxisName`,
//!      `GetAxisInfo`, `GetPOVName`, `GetDirectInput`, `RunControlPanel`, `CreateJoy`,
//!      `RemoveJoy` -> [`JoyBase`]
//! 4. **`C_Joy` / `C_Joy_imp` (`IJOY 0x10001a90..=0x10004430`, base dtor `0x100023a0`)**:
//!    - `C_Joy_imp`, `~C_Joy_imp`, `~C_Joy`, `AddRef`, `Release`, `Acquire`, `GetDeadZone`,
//!      `SetDeadZone`, `GetDIDeadZone`, `SetDIDeadZone`, `GetSaturation`, `SetSaturation`,
//!      `GetDISaturation`, `SetDISaturation`, `GetAxisMode`, `SetAxisMode`, `GetAxisState`,
//!      `IsButtonDown`, `IsButtonPressed`, `GetButtonsState`, `GetButtonsPressed`,
//!      `GetPOVState`, `GetPOVChanged`, `GetState`, `GetStateChanges`, `Update`,
//!      `GetAxisName`, `GetAxisInfo`, `GetButtonName`, `GetInfoStruct`, `GetPOVName`,
//!      `RunControlPanel`, `SetAutoCenter`, `GetGain`, `SetGain`, `GetFFState`,
//!      `SendFFCommand`, `CreateEffect` -> [`JoyDevice`]
//! 5. **`C_FF_effect` / `C_FF_effect_imp` (`IJOY 0x100044e0..=0x10005b30`, base dtor `0x100045a0`)**:
//!    - `C_FF_effect_imp`, `~C_FF_effect_imp`, `~C_FF_effect`, `AddRef`, `Release`, `Play`,
//!      `Stop`, `SetEffect`, `SetAxes`, `SetGain`, `UpdateGain`, `SetDirection`,
//!      `UpdateDirection`, `SetDuration`, `UpdateDuration`, `SetEnvelope`, `UpdateEnvelope`,
//!      `SetConstantForce`, `SetRampForce`, `SetPeriodic`, `SetCondition`, `UpdateEffect`,
//!      `GetEffectCaps`, `GetType`, `GetStatus`, plus inline `IsSupported` -> [`FfEffect`]
//! 6. **Pure-Rust DirectInput 7 backend abstraction**:
//!    - [`DirectInputBackend`], [`MockDirectInputBackend`], and [`SoftwareJoystickBackend`]
//!      (so host XInput adapters can feed raw gamepad snapshots through `IJoy` and extract
//!      synthesized force-feedback rumble).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard};

// ============================================================================
// Constants & DirectInput 7 Definitions (`ijoy.h`, `joy.h`, `ijoy.cpp`)
// ============================================================================

/// Exact VC6 `PI` constant (`#define PI 3.1415927f`, `ijoy.cpp:11`, bit-identical to `std::f32::consts::PI`).
pub const IJOY_PI: f32 = std::f32::consts::PI;
/// Axis range every axis is configured to (`-AXIS_RANGE..=AXIS_RANGE`, `ijoy.cpp:14`).
pub const AXIS_RANGE: i32 = 10_000;
/// Bits of `axis_mode` preserved by `SetAxisMode` (`ijoy.cpp:16`).
pub const AXIS_MODE_KEPT: u32 = 0xf0;
/// DirectInput 7 version passed to `DirectInputCreateEx` (`ijoy.h:5`).
pub const DIRECTINPUT_VERSION: u32 = 0x0700;
/// DirectInput degrees scaling (`100` hundredths of a degree per degree).
pub const DI_DEGREES: u32 = 100;
/// DirectInput nominal maximum force-feedback gain/magnitude (`DI_FFNOMINALMAX`).
pub const DI_FFNOMINALMAX: u32 = 10_000;
/// Infinite duration sentinel (`INFINITE`).
pub const DI_INFINITE: u32 = u32::MAX;
/// No trigger button (`DIEB_NOTRIGGER`).
pub const DIEB_NOTRIGGER: u32 = u32::MAX;
/// Centered POV low-word sentinel (`0xFFFF`).
pub const DI_POV_CENTERED: u32 = 0xFFFF;

/// `CreateJoyBase` flags (`ijoy.h:279-281`).
pub const JOY_BASE_LEAK_REPORT: u32 = 1;
/// `C_JoyBase::CreateJoy` flags (`ijoy.h:183-185`).
pub const JOY_BACKGROUND: u32 = 1;
/// `C_Joy::Update` flags (`ijoy.h:97-99`).
pub const JOY_UPDATE_RESET: u32 = 1;

/// `S_joy_info::type` (`JOY_TYPE_*`, matching `DIDEVTYPEJOYSTICK_*`, `ijoy.h:34-43`).
pub const JOY_TYPE_NONE: i32 = 0;
pub const JOY_TYPE_UNKNOWN: i32 = 1;
pub const JOY_TYPE_TRADITIONAL: i32 = 2;
pub const JOY_TYPE_FLIGHTSTICK: i32 = 3;
pub const JOY_TYPE_GAMEPAD: i32 = 4;
pub const JOY_TYPE_RUDDER: i32 = 5;
pub const JOY_TYPE_WHEEL: i32 = 6;
pub const JOY_TYPE_HEADTRACKER: i32 = 7;

/// `DIDEVTYPEJOYSTICK_*` device subtype values.
pub const DIDEVTYPE_JOYSTICK: u32 = 4;
pub const DIDEVTYPEJOYSTICK_UNKNOWN: u32 = 1;
pub const DIDEVTYPEJOYSTICK_TRADITIONAL: u32 = 2;
pub const DIDEVTYPEJOYSTICK_FLIGHTSTICK: u32 = 3;
pub const DIDEVTYPEJOYSTICK_GAMEPAD: u32 = 4;
pub const DIDEVTYPEJOYSTICK_RUDDER: u32 = 5;
pub const DIDEVTYPEJOYSTICK_WHEEL: u32 = 6;
pub const DIDEVTYPEJOYSTICK_HEADTRACKER: u32 = 7;

/// `DIEDFL_*`, `DIDFT_*`, `DIEFT_*` enumeration filters.
pub const DIEDFL_ATTACHEDONLY: u32 = 0x0000_0001;
pub const DIDFT_ALL: u32 = 0x0000_0000;
pub const DIEFT_ALL: u32 = 0x0000_0000;

/// `DIDC_*` device capability flags.
pub const DIDC_FORCEFEEDBACK: u32 = 0x0000_0100;

/// `DIDOI_*` device object instance flags.
pub const DIDOI_FFACTUATOR: u32 = 0x0000_0001;
pub const DIDOI_ASPECTPOSITION: u32 = 0x0000_0100;
pub const DIDOI_ASPECTVELOCITY: u32 = 0x0000_0200;
pub const DIDOI_ASPECTACCEL: u32 = 0x0000_0300;
pub const DIDOI_ASPECTFORCE: u32 = 0x0000_0400;
pub const DIDOI_ASPECTMASK: u32 = 0x0000_0F00;

/// `S_joy_axis_info::aspect` values (`ijoy.h:54-59`).
pub const JOY_ASPECT_ACCELERATION: u32 = 1;
pub const JOY_ASPECT_FORCE: u32 = 2;
pub const JOY_ASPECT_POSITION: u32 = 3;
pub const JOY_ASPECT_VELOCITY: u32 = 4;

/// Axis indices in `DIJOYSTATE2` order (`ijoy.h:62-72`).
pub const JOY_X: i32 = 0;
pub const JOY_Y: i32 = 1;
pub const JOY_Z: i32 = 2;
pub const JOY_RX: i32 = 3;
pub const JOY_RY: i32 = 4;
pub const JOY_RZ: i32 = 5;
pub const JOY_SLIDER0: i32 = 6;
pub const JOY_SLIDER1: i32 = 7;
pub const JOY_NUM_AXES: usize = 8;

/// POV & button array sizes (`ijoy.h:74-77`).
pub const JOY_NUM_POVS: usize = 4;
pub const JOY_NUM_BUTTONS: usize = 128;
pub const JOY_NUM_BUTTON_GROUPS: usize = JOY_NUM_BUTTONS / 32;

/// `DIJOYSTATE2` field byte offsets (`DIJOFS_*`).
pub const DIJOFS_X: u32 = 0;
pub const DIJOFS_Y: u32 = 4;
pub const DIJOFS_Z: u32 = 8;
pub const DIJOFS_RX: u32 = 12;
pub const DIJOFS_RY: u32 = 16;
pub const DIJOFS_RZ: u32 = 20;

/// `DIJOFS_SLIDER(n)` byte offset in `DIJOYSTATE2`.
pub const fn di_jofs_slider(n: u32) -> u32 {
    24 + 4 * n
}

/// `DIJOFS_POV(n)` byte offset in `DIJOYSTATE2`.
pub const fn di_jofs_pov(n: u32) -> u32 {
    32 + 4 * n
}

/// `DIJOFS_BUTTON(n)` byte offset in `DIJOYSTATE2`.
pub const fn di_jofs_button(n: u32) -> u32 {
    48 + n
}

/// Extract DirectInput device subtype (`GET_DIDEVICE_SUBTYPE`).
pub const fn get_di_device_subtype(dw_dev_type: u32) -> u32 {
    (dw_dev_type >> 8) & 0xff
}

/// Build `dwDevType` from primary type and subtype.
pub const fn make_di_device_type(primary_type: u32, subtype: u32) -> u32 {
    (primary_type & 0xff) | ((subtype & 0xff) << 8)
}

/// `C_Joy::SetAxisMode` flags (`ijoy.h:89-95`).
pub const JOY_AXIS_RELATIVE: u32 = 1;
pub const JOY_AXIS_INVERT: u32 = 2;
pub const JOY_AXIS_POSITIVE: u32 = 4;
pub const JOY_AXIS_RAW: u32 = 8;
pub const JOY_AXIS_MODES: u32 = 0xf;

/// `C_Joy::GetFFState` flags (`ijoy.h:102-115`).
pub const JOY_FF_ACTUATORS_OFF: u32 = 0x1;
pub const JOY_FF_ACTUATORS_ON: u32 = 0x2;
pub const JOY_FF_DEVICE_LOST: u32 = 0x4;
pub const JOY_FF_EMPTY: u32 = 0x8;
pub const JOY_FF_PAUSED: u32 = 0x10;
pub const JOY_FF_POWER_OFF: u32 = 0x20;
pub const JOY_FF_POWER_ON: u32 = 0x40;
pub const JOY_FF_SAFETY_SWITCH_OFF: u32 = 0x80;
pub const JOY_FF_SAFETY_SWITCH_ON: u32 = 0x100;
pub const JOY_FF_STOPPED: u32 = 0x200;
pub const JOY_FF_USER_SWITCH_OFF: u32 = 0x400;
pub const JOY_FF_USER_SWITCH_ON: u32 = 0x800;

/// DirectInput `DIGFFS_*` force-feedback state flags.
pub const DIGFFS_EMPTY: u32 = 0x0000_0001;
pub const DIGFFS_STOPPED: u32 = 0x0000_0002;
pub const DIGFFS_PAUSED: u32 = 0x0000_0004;
pub const DIGFFS_ACTUATORSON: u32 = 0x0000_0010;
pub const DIGFFS_ACTUATORSOFF: u32 = 0x0000_0020;
pub const DIGFFS_POWERON: u32 = 0x0000_0040;
pub const DIGFFS_POWEROFF: u32 = 0x0000_0080;
pub const DIGFFS_SAFETYSWITCHON: u32 = 0x0000_0100;
pub const DIGFFS_SAFETYSWITCHOFF: u32 = 0x0000_0200;
pub const DIGFFS_USERFFSWITCHON: u32 = 0x0000_0400;
pub const DIGFFS_USERFFSWITCHOFF: u32 = 0x0000_0800;
pub const DIGFFS_DEVICELOST: u32 = 0x8000_0000;

/// `C_Joy::SendFFCommand` commands (`ijoy.h:118-125`).
pub const JOY_FF_CONTINUE: i32 = 1;
pub const JOY_FF_PAUSE: i32 = 2;
pub const JOY_FF_RESET: i32 = 3;
pub const JOY_FF_SET_ACTUATORS_OFF: i32 = 4;
pub const JOY_FF_SET_ACTUATORS_ON: i32 = 5;
pub const JOY_FF_STOP_ALL: i32 = 6;

/// DirectInput `DISFFC_*` force-feedback command flags.
pub const DISFFC_RESET: u32 = 0x0000_0001;
pub const DISFFC_STOPALL: u32 = 0x0000_0002;
pub const DISFFC_PAUSE: u32 = 0x0000_0004;
pub const DISFFC_CONTINUE: u32 = 0x0000_0008;
pub const DISFFC_SETACTUATORSON: u32 = 0x0000_0010;
pub const DISFFC_SETACTUATORSOFF: u32 = 0x0000_0020;

/// Force-feedback effect types (`FF_*`, `ijoy.h:128-143`).
pub const FF_CONSTANT_FORCE: i32 = 0;
pub const FF_RAMP_FORCE: i32 = 1;
pub const FF_SQUARE: i32 = 2;
pub const FF_SINE: i32 = 3;
pub const FF_TRIANGLE: i32 = 4;
pub const FF_SAWTOOTH_UP: i32 = 5;
pub const FF_SAWTOOTH_DOWN: i32 = 6;
pub const FF_SPRING: i32 = 7;
pub const FF_DAMPER: i32 = 8;
pub const FF_INERTIA: i32 = 9;
pub const FF_FRICTION: i32 = 10;
pub const FF_FILE: i32 = 11;
pub const FF_NONE: i32 = 12;
pub const FF_NUM_TYPES: usize = FF_FILE as usize;

/// DirectInput `DIEFT_*` effect type capability flags.
pub const DIEFT_POSNEGCOEFFICIENTS: u32 = 0x0000_0200;
pub const DIEFT_SATURATION: u32 = 0x0000_0400;
pub const DIEFT_POSNEGSATURATION: u32 = 0x0000_0800;
pub const DIEFT_DEADBAND: u32 = 0x0000_4000;

/// DirectInput `DIEP_*` effect parameter flags.
pub const DIEP_DURATION: u32 = 0x0000_0001;
pub const DIEP_GAIN: u32 = 0x0000_0004;
pub const DIEP_DIRECTION: u32 = 0x0000_0040;
pub const DIEP_ENVELOPE: u32 = 0x0000_0080;
pub const DIEP_TYPESPECIFICPARAMS: u32 = 0x0000_0100;
pub const DIEP_NORESTART: u32 = 0x4000_0000;
pub const DIEP_NODOWNLOAD: u32 = 0x8000_0000;
pub const DIEP_ALL_PARAMS: u32 =
    DIEP_DURATION | DIEP_GAIN | DIEP_DIRECTION | DIEP_ENVELOPE | DIEP_TYPESPECIFICPARAMS;

/// DirectInput `DIEFF_*`, `DIES_*`, `DIEGES_*`, `DIFEF_*`, `DISCL_*`, `DIPROP*` constants.
pub const DIEFF_OBJECTOFFSETS: u32 = 0x0000_0002;
pub const DIEFF_POLAR: u32 = 0x0000_0020;
pub const DIES_SOLO: u32 = 0x0000_0001;
pub const DIEGES_PLAYING: u32 = 0x0000_0001;
pub const DIEGES_EMULATED: u32 = 0x0000_0002;
pub const DIFEF_MODIFYIFNEEDED: u32 = 0x0000_0010;
pub const DISCL_EXCLUSIVE: u32 = 0x0000_0001;
pub const DISCL_FOREGROUND: u32 = 0x0000_0004;
pub const DISCL_BACKGROUND: u32 = 0x0000_0008;
pub const DIPROPAXISMODE_ABS: u32 = 0;
pub const DIPROPCALIBRATIONMODE_COOKED: u32 = 0;
pub const DIPROPCALIBRATIONMODE_RAW: u32 = 1;
pub const DIPROPAUTOCENTER_OFF: u32 = 0;
pub const DIPROPAUTOCENTER_ON: u32 = 1;

/// `C_FF_effect::GetStatus` flags (`ijoy.h:177-180`).
pub const FF_STATUS_PLAYING: u32 = 1;
pub const FF_STATUS_EMULATED: u32 = 2;

/// Leak detector class indices (`joy.h:290-296`).
pub const LEAK_JOY_BASE: usize = 0;
pub const LEAK_JOY: usize = 1;
pub const LEAK_EFFECT: usize = 2;
/// Alias matching the task specification name for `LEAK_EFFECT`.
pub const LEAK_FF_EFFECT: usize = LEAK_EFFECT;
pub const LEAK_NUM_CLASSES: usize = 3;

// ============================================================================
// DirectInput 7 GUIDs (`joy.h:10-53`)
// ============================================================================

/// 128-bit DirectInput GUID (`GUID`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DiGuid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl DiGuid {
    pub const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self {
            data1,
            data2,
            data3,
            data4,
        }
    }
}

pub const GUID_X_AXIS: DiGuid = DiGuid::new(
    0xA36D_02E0,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_Y_AXIS: DiGuid = DiGuid::new(
    0xA36D_02E1,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_Z_AXIS: DiGuid = DiGuid::new(
    0xA36D_02E2,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_RX_AXIS: DiGuid = DiGuid::new(
    0xA36D_02F4,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_RY_AXIS: DiGuid = DiGuid::new(
    0xA36D_02F5,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_RZ_AXIS: DiGuid = DiGuid::new(
    0xA36D_02E3,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_SLIDER: DiGuid = DiGuid::new(
    0xA36D_02E4,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_BUTTON: DiGuid = DiGuid::new(
    0xA36D_02F0,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);
pub const GUID_POV: DiGuid = DiGuid::new(
    0xA36D_02F2,
    0xC9F3,
    0x11CF,
    [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
);

pub const GUID_CONSTANT_FORCE: DiGuid = DiGuid::new(
    0x1354_1C20,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_RAMP_FORCE: DiGuid = DiGuid::new(
    0x1354_1C21,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_SQUARE: DiGuid = DiGuid::new(
    0x1354_1C22,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_SINE: DiGuid = DiGuid::new(
    0x1354_1C23,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_TRIANGLE: DiGuid = DiGuid::new(
    0x1354_1C24,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_SAWTOOTH_UP: DiGuid = DiGuid::new(
    0x1354_1C25,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_SAWTOOTH_DOWN: DiGuid = DiGuid::new(
    0x1354_1C26,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_SPRING: DiGuid = DiGuid::new(
    0x1354_1C27,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_DAMPER: DiGuid = DiGuid::new(
    0x1354_1C28,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_INERTIA: DiGuid = DiGuid::new(
    0x1354_1C29,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);
pub const GUID_FRICTION: DiGuid = DiGuid::new(
    0x1354_1C2A,
    0x8E33,
    0x11D0,
    [0x9A, 0xD0, 0x00, 0xA0, 0xC9, 0xA0, 0x6E, 0x35],
);

// ============================================================================
// Public IJoy Data Structures (`ijoy.h`)
// ============================================================================

/// Device summary returned by `GetInfoStruct` (`S_joy_info`, `ijoy.h:22-30`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JoyInfo {
    pub name: String,
    pub product: String,
    pub axis_count: i32,
    pub buttons_count: i32,
    pub povs_count: i32,
    pub force_feedback: bool,
    pub joy_type: i32,
}

/// Axis capabilities returned by `GetAxisInfo` (`S_joy_axis_info`, `ijoy.h:46-52`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JoyAxisInfo {
    pub name: String,
    pub ff_actuator: bool,
    pub ff_force_resolution: u32,
    pub ff_max_force: u32,
    pub aspect: u32,
}

/// Joystick state snapshot (`S_joy_state`, `ijoy.h:81-87`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct JoyState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rx: f32,
    pub ry: f32,
    pub rz: f32,
    pub slider: [f32; 2],
    pub pov: [f32; JOY_NUM_POVS],
    pub pov_centered: [bool; JOY_NUM_POVS],
    pub buttons: [u32; JOY_NUM_BUTTON_GROUPS],
}

/// Effect capabilities returned by `GetEffectCaps` (`S_joy_effect_caps`, `ijoy.h:146-163`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JoyEffectCaps {
    pub supported: bool,
    pub dead_band: bool,
    pub saturation: bool,
    pub pos_neg_saturation: bool,
    pub pos_neg_coefficients: bool,
    pub static_direction: bool,
    pub static_duration: bool,
    pub static_envelope: bool,
    pub static_gain: bool,
    pub static_type_specific: bool,
    pub dynamic_direction: bool,
    pub dynamic_duration: bool,
    pub dynamic_envelope: bool,
    pub dynamic_gain: bool,
    pub dynamic_type_specific: bool,
}

/// Normalized condition parameters for `SetCondition` (`S_condition`, `ijoy.h:166-174`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct JoyCondition {
    pub offset: f32,
    pub pos_coeff: f32,
    pub neg_coeff: f32,
    pub pos_sat: f32,
    pub neg_sat: f32,
    pub dead_band: f32,
}

// ============================================================================
// DirectInput 7 Backend Data Types
// ============================================================================

/// Opaque `IDirectInput7A` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiHandle(pub u64);

/// Opaque `IDirectInputDevice7A` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiDeviceHandle(pub u64);

/// Opaque `IDirectInputEffect` handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DiEffectHandle(pub u64);

/// DirectInput backend error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiError {
    Failed,
    NotFound,
    Unsupported,
    InvalidArg,
}

/// `DIDEVICEINSTANCEA` equivalent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiDeviceInstance {
    pub guid_instance: DiGuid,
    pub guid_product: DiGuid,
    pub dev_type: u32,
    pub instance_name: String,
    pub product_name: String,
}

/// `DIDEVICEOBJECTINSTANCEA` equivalent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiDeviceObjectInstance {
    pub guid_type: DiGuid,
    pub ofs: u32,
    pub obj_type: u32,
    pub flags: u32,
    pub name: String,
    pub ff_max_force: u32,
    pub ff_force_resolution: u32,
}

/// `DIDEVCAPS` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiDevCaps {
    pub flags: u32,
    pub dev_type: u32,
    pub axes: u32,
    pub buttons: u32,
    pub povs: u32,
}

/// `DIJOYSTATE2` equivalent (fields read by `IJoy.dll`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiJoyState2 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub rx: i32,
    pub ry: i32,
    pub rz: i32,
    pub slider: [i32; 2],
    pub pov: [u32; JOY_NUM_POVS],
    pub buttons: [u8; JOY_NUM_BUTTONS],
}

impl Default for DiJoyState2 {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            z: 0,
            rx: 0,
            ry: 0,
            rz: 0,
            slider: [0; 2],
            pov: [DI_POV_CENTERED; JOY_NUM_POVS],
            buttons: [0; JOY_NUM_BUTTONS],
        }
    }
}

/// `DIEFFECTINFOA` equivalent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiEffectInfo {
    pub guid: DiGuid,
    pub eff_type: u32,
    pub static_params: u32,
    pub dynamic_params: u32,
    pub name: String,
}

/// `DIENVELOPE` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiEnvelope {
    pub attack_level: u32,
    pub attack_time: u32,
    pub fade_level: u32,
    pub fade_time: u32,
}

/// `DICONSTANTFORCE` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiConstantForce {
    pub magnitude: i32,
}

/// `DIRAMPFORCE` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiRampForce {
    pub start: i32,
    pub end: i32,
}

/// `DIPERIODIC` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiPeriodic {
    pub magnitude: u32,
    pub offset: i32,
    pub phase: u32,
    pub period: u32,
}

/// `DICONDITION` equivalent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiCondition {
    pub offset: i32,
    pub positive_coefficient: i32,
    pub negative_coefficient: i32,
    pub positive_saturation: u32,
    pub negative_saturation: u32,
    pub dead_band: i32,
}

/// Type-specific parameter payload attached to `DIEFFECT`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiTypeSpecificParams {
    #[default]
    None,
    ConstantForce(DiConstantForce),
    RampForce(DiRampForce),
    Periodic(DiPeriodic),
    Condition([DiCondition; 2]),
}

/// `DIEFFECT` parameter block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiEffectParams {
    pub flags: u32,
    pub duration: u32,
    pub sample_period: u32,
    pub gain: u32,
    pub trigger_button: u32,
    pub trigger_repeat_interval: u32,
    pub axes: Vec<u32>,
    pub direction: Vec<i32>,
    pub envelope: Option<DiEnvelope>,
    pub type_specific: DiTypeSpecificParams,
}

/// `DIFILEEFFECT` entry yielded by `EnumEffectsInFile`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiFileEffect {
    pub guid_effect: DiGuid,
    pub params: DiEffectParams,
    pub friendly_name: String,
}

/// DirectInput DWORD property identifiers used by `IJoy.dll`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiDwordProp {
    AxisMode,
    DeadZone,
    Saturation,
    FfGain,
    AutoCenter,
    CalibrationMode,
}

/// DirectInput property addressing mode (`DIPH_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiPropHow {
    Device,
    ByOffset,
}

// ============================================================================
// Internal Enumeration & Effect Tables (`joy.h`)
// ============================================================================

/// Enumerated device object (`S_object`, `joy.h:54-64`).
#[derive(Debug, Clone, Default)]
pub struct EnumObject {
    pub instance: DiDeviceObjectInstance,
    pub unknown_4: u32,
    pub unknown_8: u32,
}

/// Enumerated joystick device (`S_device`, `joy.h:67-74`).
#[derive(Debug, Clone, Default)]
pub struct EnumDevice {
    pub instance: DiDeviceInstance,
    pub device: Option<DiDeviceHandle>,
    pub caps: DiDevCaps,
    pub objects: Vec<EnumObject>,
    pub ok: bool,
}

/// Device enumeration context (`S_enum_context`, `joy.h:77-82`).
#[derive(Debug, Clone, Default)]
pub struct EnumContext {
    pub direct_input: Option<DiHandle>,
    pub hwnd: usize,
    pub devices: Vec<EnumDevice>,
    pub ok: bool,
}

/// Supported effect table entry (`S_effect_info`, `joy.h:126-129`).
#[derive(Debug, Clone, Default)]
pub struct EffectInfoEntry {
    pub info: DiEffectInfo,
    pub supported: bool,
}

/// File effect chain node (`S_file_effect`, `joy.h:209-212`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileEffectEntry {
    pub effect: DiEffectHandle,
}

/// File effect enumeration context (`S_file_context`, `joy.h:215-219`).
#[derive(Debug, Clone)]
pub struct FileEffectContext {
    pub effects: Vec<FileEffectEntry>,
    pub device: DiDeviceHandle,
    pub num_effects: i32,
}

// ============================================================================
// Helper: Poison-Safe Mutex Lock
// ============================================================================

fn lock_or_recover<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

// ============================================================================
// 1. Leak Detector (`C_leak_detector`, `joy.h:299-313`, `ijoy.cpp:2459-2508`)
// ============================================================================

/// Counts live objects and references of `JoyBase`, `Joy`, and `Effect`
/// (`C_leak_detector`, `IJOY 0x10005f80`, `0x10005fa0`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeakDetector {
    refs: [i32; LEAK_NUM_CLASSES],
    objects: [i32; LEAK_NUM_CLASSES],
    enabled: bool,
}

impl LeakDetector {
    /// `C_leak_detector::C_leak_detector` (`IJOY 0x10005f80`).
    pub fn new() -> Self {
        Self::default()
    }

    /// `C_leak_detector::Enable` (`joy.h:308`).
    pub fn enable(&mut self) {
        self.enabled = true;
    }

    /// Returns whether leak reporting is enabled (`JOY_BASE_LEAK_REPORT`).
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// `C_leak_detector::AddObject` (`joy.h:309`).
    pub fn add_object(&mut self, class_kind: usize) {
        if let Some(slot) = self.objects.get_mut(class_kind) {
            *slot += 1;
        }
    }

    /// `C_leak_detector::RemoveObject` (`joy.h:310`).
    pub fn remove_object(&mut self, class_kind: usize) {
        if let Some(slot) = self.objects.get_mut(class_kind) {
            *slot -= 1;
        }
    }

    /// `C_leak_detector::AddRef` (`joy.h:311`).
    pub fn add_ref(&mut self, class_kind: usize) {
        if let Some(slot) = self.refs.get_mut(class_kind) {
            *slot += 1;
        }
    }

    /// `C_leak_detector::RemoveRef` (`joy.h:312`).
    pub fn remove_ref(&mut self, class_kind: usize) {
        if let Some(slot) = self.refs.get_mut(class_kind) {
            *slot -= 1;
        }
    }

    /// Inspect live reference count for a class.
    pub fn refs(&self, class_kind: usize) -> i32 {
        self.refs.get(class_kind).copied().unwrap_or(0)
    }

    /// Inspect live object count for a class.
    pub fn objects(&self, class_kind: usize) -> i32 {
        self.objects.get(class_kind).copied().unwrap_or(0)
    }

    /// Returns `true` if any object or reference counter is non-zero.
    pub fn has_leaks(&self) -> bool {
        self.refs.iter().any(|&v| v != 0) || self.objects.iter().any(|&v| v != 0)
    }

    /// `C_leak_detector::~C_leak_detector` (`IJOY 0x10005fa0`).
    ///
    /// Formats the exact VC6 leak report string when `enabled` is `true` and
    /// at least one class has unreleased objects or references.
    pub fn report(&self) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let mut message = String::new();
        if self.refs[LEAK_JOY_BASE] != 0 {
            let count = self.refs[LEAK_JOY_BASE];
            let _ = writeln!(message, "Not released:  {count}  reference(s) of JoyBase.");
        }
        if self.objects[LEAK_JOY_BASE] != 0 {
            let count = self.objects[LEAK_JOY_BASE];
            let _ = writeln!(message, "Not released:  {count}  JoyBase(s).");
        }
        if self.refs[LEAK_JOY] != 0 {
            let count = self.refs[LEAK_JOY];
            let _ = writeln!(message, "Not released:  {count}  reference(s) of Joy.");
        }
        if self.objects[LEAK_JOY] != 0 {
            let count = self.objects[LEAK_JOY];
            let _ = writeln!(message, "Not released:  {count}  Joy(s).");
        }
        if self.refs[LEAK_EFFECT] != 0 {
            let count = self.refs[LEAK_EFFECT];
            let _ = writeln!(message, "Not released:  {count}  reference(s) of Effect.");
        }
        if self.objects[LEAK_EFFECT] != 0 {
            let count = self.objects[LEAK_EFFECT];
            let _ = writeln!(message, "Not released:  {count}  Effect(s).");
        }
        if message.is_empty() {
            None
        } else {
            Some(message)
        }
    }
}

// ============================================================================
// 2. DirectInput 7 Pure-Rust Backend Trait
// ============================================================================

/// Pure-Rust DirectInput 7 backend trait abstracting `IDirectInput7A`,
/// `IDirectInputDevice7A`, and `IDirectInputEffect`.
pub trait DirectInputBackend: Send {
    fn direct_input_create_ex(
        &mut self,
        hinstance: usize,
        version: u32,
    ) -> Result<DiHandle, DiError>;
    fn direct_input_add_ref(&mut self, di: DiHandle);
    fn direct_input_release(&mut self, di: DiHandle);
    fn enum_devices(&mut self, di: DiHandle, dev_type: u32, flags: u32) -> Vec<DiDeviceInstance>;
    fn run_control_panel(&mut self, di: DiHandle, hwnd: usize, flags: u32) -> bool;
    fn create_device_ex(
        &mut self,
        di: DiHandle,
        guid_instance: DiGuid,
    ) -> Result<DiDeviceHandle, DiError>;

    fn device_release(&mut self, device: DiDeviceHandle);
    fn device_set_data_format_joystick2(&mut self, device: DiDeviceHandle) -> bool;
    fn device_set_cooperative_level(
        &mut self,
        device: DiDeviceHandle,
        hwnd: usize,
        flags: u32,
    ) -> bool;
    fn device_enum_objects(
        &mut self,
        device: DiDeviceHandle,
        flags: u32,
    ) -> Vec<DiDeviceObjectInstance>;
    fn device_get_capabilities(&mut self, device: DiDeviceHandle) -> Option<DiDevCaps>;
    fn device_set_range(
        &mut self,
        device: DiDeviceHandle,
        obj_offset: u32,
        min: i32,
        max: i32,
    ) -> bool;
    fn device_get_range(&mut self, device: DiDeviceHandle, obj_offset: u32) -> Option<(i32, i32)>;
    fn device_set_dword_property(
        &mut self,
        device: DiDeviceHandle,
        prop: DiDwordProp,
        how: DiPropHow,
        obj_offset: u32,
        value: u32,
    ) -> bool;
    fn device_get_dword_property(
        &mut self,
        device: DiDeviceHandle,
        prop: DiDwordProp,
        how: DiPropHow,
        obj_offset: u32,
    ) -> Option<u32>;
    fn device_acquire(&mut self, device: DiDeviceHandle) -> bool;
    fn device_unacquire(&mut self, device: DiDeviceHandle) -> bool;
    fn device_poll(&mut self, device: DiDeviceHandle) -> bool;
    fn device_get_state(&mut self, device: DiDeviceHandle) -> Option<DiJoyState2>;
    fn device_run_control_panel(&mut self, device: DiDeviceHandle, hwnd: usize, flags: u32)
        -> bool;
    fn device_enum_effects(
        &mut self,
        device: DiDeviceHandle,
        effect_type_filter: u32,
    ) -> Vec<DiEffectInfo>;
    fn device_enum_effects_in_file(
        &mut self,
        device: DiDeviceHandle,
        file_name: &str,
        flags: u32,
    ) -> Result<Vec<DiFileEffect>, DiError>;
    fn device_get_ff_state(&mut self, device: DiDeviceHandle) -> Option<u32>;
    fn device_send_ff_command(&mut self, device: DiDeviceHandle, flags: u32) -> bool;
    fn device_create_effect(
        &mut self,
        device: DiDeviceHandle,
        guid: DiGuid,
        params: &DiEffectParams,
    ) -> Result<DiEffectHandle, DiError>;

    fn effect_release(&mut self, effect: DiEffectHandle);
    fn effect_download(&mut self, effect: DiEffectHandle) -> bool;
    fn effect_unload(&mut self, effect: DiEffectHandle) -> bool;
    fn effect_start(&mut self, effect: DiEffectHandle, iterations: u32, flags: u32) -> bool;
    fn effect_stop(&mut self, effect: DiEffectHandle) -> bool;
    fn effect_set_parameters(
        &mut self,
        effect: DiEffectHandle,
        params: &DiEffectParams,
        flags: u32,
    ) -> bool;
    fn effect_get_status(&mut self, effect: DiEffectHandle) -> Option<u32>;
}

// ============================================================================
// 3. Callbacks & Offset Helpers (`ijoy.cpp:25-76`, `0x10005b40..=0x10005f10`)
// ============================================================================

/// `AxisOffset` (`ijoy.cpp:25-55`). Returns the `DIJOYSTATE2` byte offset for an axis.
pub fn axis_offset(axis: i32) -> Option<u32> {
    match axis {
        JOY_X => Some(DIJOFS_X),
        JOY_Y => Some(DIJOFS_Y),
        JOY_Z => Some(DIJOFS_Z),
        JOY_RX => Some(DIJOFS_RX),
        JOY_RY => Some(DIJOFS_RY),
        JOY_RZ => Some(DIJOFS_RZ),
        JOY_SLIDER0 => Some(di_jofs_slider(0)),
        JOY_SLIDER1 => Some(di_jofs_slider(1)),
        _ => None,
    }
}

/// `POVOffset` (`ijoy.cpp:57-76`). Returns the `DIJOYSTATE2` byte offset for a POV hat.
pub fn pov_offset(pov: i32) -> Option<u32> {
    match pov {
        0 => Some(di_jofs_pov(0)),
        1 => Some(di_jofs_pov(1)),
        2 => Some(di_jofs_pov(2)),
        3 => Some(di_jofs_pov(3)),
        _ => None,
    }
}

/// `EnumDevicesCallback` (`IJOY 0x10005b40`).
///
/// Creates a temporary device handle, sets the `DIJOYSTATE2` data format, and
/// appends the device to `enum_context.devices`. Returns `true` (`DIENUM_CONTINUE`)
/// on success or `false` (`DIENUM_STOP`) on failure.
pub fn enum_devices_callback(
    backend: &mut dyn DirectInputBackend,
    instance: &DiDeviceInstance,
    enum_context: &mut EnumContext,
) -> bool {
    enum_context.ok = false;
    let Some(di) = enum_context.direct_input else {
        return false;
    };
    let Ok(device) = backend.create_device_ex(di, instance.guid_instance) else {
        return false;
    };
    backend.device_set_data_format_joystick2(device);
    enum_context.devices.push(EnumDevice {
        instance: instance.clone(),
        device: Some(device),
        caps: DiDevCaps::default(),
        objects: Vec::new(),
        ok: false,
    });
    enum_context.ok = true;
    true
}

/// `EnumObjectsCallback` (`IJOY 0x10005c20`).
///
/// Appends an enumerated object instance to `device_info.objects` and marks
/// `device_info.ok = true`. Always returns `true` (`DIENUM_CONTINUE`).
pub fn enum_objects_callback(
    instance: &DiDeviceObjectInstance,
    device_info: &mut EnumDevice,
) -> bool {
    device_info.ok = false;
    device_info.objects.push(EnumObject {
        instance: instance.clone(),
        unknown_4: 0,
        unknown_8: 0,
    });
    device_info.ok = true;
    true
}

/// `EnumEffectsCallback` (`IJOY 0x10005cd0`).
///
/// Populates the matching slot in `effects[0..FF_NUM_TYPES]` by GUID.
/// Always returns `true` (`DIENUM_CONTINUE`).
pub fn enum_effects_callback(
    info: &DiEffectInfo,
    effects: &mut [EffectInfoEntry; FF_NUM_TYPES],
) -> bool {
    let slot = if info.guid == GUID_CONSTANT_FORCE {
        Some(FF_CONSTANT_FORCE)
    } else if info.guid == GUID_RAMP_FORCE {
        Some(FF_RAMP_FORCE)
    } else if info.guid == GUID_SQUARE {
        Some(FF_SQUARE)
    } else if info.guid == GUID_SINE {
        Some(FF_SINE)
    } else if info.guid == GUID_TRIANGLE {
        Some(FF_TRIANGLE)
    } else if info.guid == GUID_SAWTOOTH_UP {
        Some(FF_SAWTOOTH_UP)
    } else if info.guid == GUID_SAWTOOTH_DOWN {
        Some(FF_SAWTOOTH_DOWN)
    } else if info.guid == GUID_SPRING {
        Some(FF_SPRING)
    } else if info.guid == GUID_DAMPER {
        Some(FF_DAMPER)
    } else if info.guid == GUID_INERTIA {
        Some(FF_INERTIA)
    } else if info.guid == GUID_FRICTION {
        Some(FF_FRICTION)
    } else {
        None
    };

    if let Some(index) = slot {
        effects[index as usize] = EffectInfoEntry {
            info: info.clone(),
            supported: true,
        };
    }
    true
}

/// `EnumEffectsInFileCallback` (`IJOY 0x10005f10`).
///
/// Creates each `.ffe` file effect on `file_context.device` and prepends it to
/// `file_context.effects` (matching VC6's LIFO linked-list insertion). Individual
/// effect creation failures are skipped with `DIENUM_CONTINUE` (`true`).
pub fn enum_effects_in_file_callback(
    backend: &mut dyn DirectInputBackend,
    file_effect: &DiFileEffect,
    file_context: &mut FileEffectContext,
) -> bool {
    if let Ok(handle) = backend.device_create_effect(
        file_context.device,
        file_effect.guid_effect,
        &file_effect.params,
    ) {
        file_context
            .effects
            .insert(0, FileEffectEntry { effect: handle });
        file_context.num_effects += 1;
    }
    true
}

// ============================================================================
// Shared Lookup Helpers (`S_joy_info`, `S_joy_axis_info`, object names)
// ============================================================================

fn map_di_subtype_to_joy_type(dev_type: u32) -> i32 {
    match get_di_device_subtype(dev_type) {
        DIDEVTYPEJOYSTICK_UNKNOWN => JOY_TYPE_UNKNOWN,
        DIDEVTYPEJOYSTICK_TRADITIONAL => JOY_TYPE_TRADITIONAL,
        DIDEVTYPEJOYSTICK_FLIGHTSTICK => JOY_TYPE_FLIGHTSTICK,
        DIDEVTYPEJOYSTICK_GAMEPAD => JOY_TYPE_GAMEPAD,
        DIDEVTYPEJOYSTICK_RUDDER => JOY_TYPE_RUDDER,
        DIDEVTYPEJOYSTICK_WHEEL => JOY_TYPE_WHEEL,
        DIDEVTYPEJOYSTICK_HEADTRACKER => JOY_TYPE_HEADTRACKER,
        _ => JOY_TYPE_NONE,
    }
}

fn build_joy_info(device_info: &EnumDevice, force_feedback: bool) -> JoyInfo {
    JoyInfo {
        name: device_info.instance.instance_name.clone(),
        product: device_info.instance.product_name.clone(),
        axis_count: device_info.caps.axes as i32,
        buttons_count: device_info.caps.buttons as i32,
        povs_count: device_info.caps.povs as i32,
        force_feedback,
        joy_type: map_di_subtype_to_joy_type(device_info.instance.dev_type),
    }
}

fn find_button_name(device_info: &EnumDevice, button: i32) -> Option<String> {
    if button < 0 || button >= device_info.caps.buttons as i32 {
        return None;
    }
    let offset = di_jofs_button(button as u32) & 0xFFFF;
    device_info
        .objects
        .iter()
        .find(|obj| obj.instance.guid_type == GUID_BUTTON && obj.instance.ofs == offset)
        .map(|obj| obj.instance.name.clone())
}

fn find_axis_name(device_info: &EnumDevice, axis: i32) -> Option<String> {
    let offset = axis_offset(axis)?;
    device_info
        .objects
        .iter()
        .find(|obj| obj.instance.ofs == offset)
        .map(|obj| obj.instance.name.clone())
}

fn find_axis_info(device_info: &EnumDevice, axis: i32) -> Option<JoyAxisInfo> {
    let offset = axis_offset(axis)?;
    let obj = device_info
        .objects
        .iter()
        .find(|obj| obj.instance.ofs == offset)?;
    let raw_aspect = obj.instance.flags & DIDOI_ASPECTMASK;
    let aspect = match raw_aspect {
        DIDOI_ASPECTACCEL => JOY_ASPECT_ACCELERATION,
        DIDOI_ASPECTFORCE => JOY_ASPECT_FORCE,
        DIDOI_ASPECTPOSITION => JOY_ASPECT_POSITION,
        DIDOI_ASPECTVELOCITY => JOY_ASPECT_VELOCITY,
        other => other,
    };
    Some(JoyAxisInfo {
        name: obj.instance.name.clone(),
        ff_actuator: (obj.instance.flags & DIDOI_FFACTUATOR) != 0,
        ff_force_resolution: obj.instance.ff_force_resolution,
        ff_max_force: obj.instance.ff_max_force,
        aspect,
    })
}

fn find_pov_name(device_info: &EnumDevice, pov: i32) -> Option<String> {
    let offset = pov_offset(pov)?;
    device_info
        .objects
        .iter()
        .find(|obj| obj.instance.guid_type == GUID_POV && obj.instance.ofs == offset)
        .map(|obj| obj.instance.name.clone())
}

// ============================================================================
// 4. `CreateJoyBase` & `JoyBase` (`C_JoyBase_imp`, `IJOY 0x10001040..=0x10001a40`)
// ============================================================================

struct JoyNode {
    device: i32,
    joy: JoyDevice,
}

struct JoyBaseInner {
    ref_count: u32,
    destroyed: bool,
    enum_context: EnumContext,
    hinstance: usize,
    direct_input: Option<DiHandle>,
    hwnd: usize,
    num_devices: i32,
    joys: Vec<JoyNode>,
    next_joy_id: u64,
}

/// Pure-Rust port of `C_JoyBase` / `C_JoyBase_imp` (`IJOY 0x1000d100`).
#[derive(Clone)]
pub struct JoyBase {
    inner: Arc<Mutex<JoyBaseInner>>,
    backend: Arc<Mutex<dyn DirectInputBackend>>,
    leak_detector: Arc<Mutex<LeakDetector>>,
}

/// Exported factory `CreateJoyBase` (`IJOY 0x10001040`).
///
/// Requires non-zero `hinstance` and `hwnd`. Enables leak reporting when
/// `flags & JOY_BASE_LEAK_REPORT != 0`.
pub fn create_joy_base(
    backend: Arc<Mutex<dyn DirectInputBackend>>,
    leak_detector: Arc<Mutex<LeakDetector>>,
    hinstance: usize,
    hwnd: usize,
    direct_input: Option<DiHandle>,
    flags: u32,
) -> Option<JoyBase> {
    if hinstance == 0 || hwnd == 0 {
        return None;
    }
    if (flags & JOY_BASE_LEAK_REPORT) != 0 {
        lock_or_recover(&leak_detector).enable();
    }
    JoyBase::new(backend, leak_detector, hinstance, hwnd, direct_input)
}

impl JoyBase {
    /// `C_JoyBase_imp::C_JoyBase_imp` (`IJOY 0x100011f0`).
    pub fn new(
        backend: Arc<Mutex<dyn DirectInputBackend>>,
        leak_detector: Arc<Mutex<LeakDetector>>,
        hinstance: usize,
        hwnd: usize,
        direct_input: Option<DiHandle>,
    ) -> Option<Self> {
        lock_or_recover(&leak_detector).add_object(LEAK_JOY_BASE);

        let di_handle = if let Some(shared_di) = direct_input {
            lock_or_recover(&backend).direct_input_add_ref(shared_di);
            shared_di
        } else {
            match lock_or_recover(&backend).direct_input_create_ex(hinstance, DIRECTINPUT_VERSION) {
                Ok(created) => created,
                Err(_) => {
                    // Constructor failed before AddRef; delete runs ~C_JoyBase_imp.
                    lock_or_recover(&leak_detector).remove_object(LEAK_JOY_BASE);
                    return None;
                }
            }
        };

        let base = Self {
            inner: Arc::new(Mutex::new(JoyBaseInner {
                ref_count: 0,
                destroyed: false,
                enum_context: EnumContext::default(),
                hinstance,
                direct_input: Some(di_handle),
                hwnd,
                num_devices: 0,
                joys: Vec::new(),
                next_joy_id: 1,
            })),
            backend,
            leak_detector,
        };

        if !base.enum_devices() {
            base.destroy();
            return None;
        }
        base.add_ref();
        Some(base)
    }

    /// `C_JoyBase_imp::~C_JoyBase_imp` (`IJOY 0x100010d0`) / `C_JoyBase::~C_JoyBase` (`0x10001770`).
    fn destroy(&self) {
        let should_destroy = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.destroyed {
                false
            } else {
                inner.destroyed = true;
                true
            }
        };
        if should_destroy {
            self.close();
            lock_or_recover(&self.leak_detector).remove_object(LEAK_JOY_BASE);
        }
    }

    /// `C_JoyBase_imp::Close` (`IJOY 0x10001150`).
    pub fn close(&self) {
        let (temp_devices, di_handle) = {
            let mut inner = lock_or_recover(&self.inner);
            let temp_devices: Vec<DiDeviceHandle> = inner
                .enum_context
                .devices
                .drain(..)
                .filter_map(|dev| dev.device)
                .collect();
            inner.joys.clear();
            inner.num_devices = 0;
            let di = inner.direct_input.take();
            (temp_devices, di)
        };
        let mut backend = lock_or_recover(&self.backend);
        for dev in temp_devices {
            backend.device_release(dev);
        }
        if let Some(di) = di_handle {
            backend.direct_input_release(di);
        }
    }

    /// `C_JoyBase_imp::AddRef` (`IJOY 0x100012f0`).
    pub fn add_ref(&self) -> u32 {
        lock_or_recover(&self.leak_detector).add_ref(LEAK_JOY_BASE);
        let mut inner = lock_or_recover(&self.inner);
        inner.ref_count += 1;
        inner.ref_count
    }

    /// `C_JoyBase_imp::Release` (`IJOY 0x100012c0`).
    pub fn release(&self) -> u32 {
        let (result, should_delete) = {
            let mut inner = lock_or_recover(&self.inner);
            inner.ref_count = inner.ref_count.saturating_sub(1);
            (inner.ref_count, inner.ref_count < 1)
        };
        lock_or_recover(&self.leak_detector).remove_ref(LEAK_JOY_BASE);
        if should_delete {
            self.destroy();
        }
        result
    }

    /// `C_JoyBase_imp::EnumDevices` (`IJOY 0x10001310`).
    pub fn enum_devices(&self) -> bool {
        let (di, hwnd) = {
            let inner = lock_or_recover(&self.inner);
            (inner.direct_input, inner.hwnd)
        };
        let Some(di_handle) = di else {
            return false;
        };

        let mut enum_context = EnumContext {
            direct_input: Some(di_handle),
            hwnd,
            devices: Vec::new(),
            ok: false,
        };

        let mut num_devices = 0;
        {
            let mut backend = lock_or_recover(&self.backend);
            let instances =
                backend.enum_devices(di_handle, DIDEVTYPE_JOYSTICK, DIEDFL_ATTACHEDONLY);
            for instance in &instances {
                if !enum_devices_callback(&mut *backend, instance, &mut enum_context) {
                    break;
                }
            }
            if !enum_context.ok {
                let mut inner = lock_or_recover(&self.inner);
                inner.enum_context = enum_context;
                return false;
            }
            for device in &mut enum_context.devices {
                if let Some(dev_handle) = device.device {
                    let objects = backend.device_enum_objects(dev_handle, DIDFT_ALL);
                    for obj in &objects {
                        if !enum_objects_callback(obj, device) {
                            break;
                        }
                    }
                    if !enum_context.ok {
                        let mut inner = lock_or_recover(&self.inner);
                        inner.enum_context = enum_context;
                        return false;
                    }
                    device.caps = backend
                        .device_get_capabilities(dev_handle)
                        .unwrap_or_default();
                    backend.device_release(dev_handle);
                    device.device = None;
                    num_devices += 1;
                }
            }
        }

        let mut inner = lock_or_recover(&self.inner);
        inner.enum_context = enum_context;
        inner.num_devices = num_devices;
        true
    }

    /// `C_JoyBase_imp::GetInfoStruct` (`IJOY 0x100013b0`).
    pub fn get_info_struct(&self, device: i32) -> Option<JoyInfo> {
        let inner = lock_or_recover(&self.inner);
        if device < 0 || device >= inner.num_devices {
            return None;
        }
        let dev = inner.enum_context.devices.get(device as usize)?;
        let ff = (dev.caps.flags & DIDC_FORCEFEEDBACK) != 0;
        Some(build_joy_info(dev, ff))
    }

    /// `C_JoyBase_imp::GetDeviceCount` (`IJOY 0x100014b0`).
    pub fn get_device_count(&self) -> i32 {
        lock_or_recover(&self.inner).num_devices
    }

    /// `C_JoyBase_imp::GetButtonName` (`IJOY 0x100014c0`).
    pub fn get_button_name(&self, device: i32, button: i32) -> Option<String> {
        let inner = lock_or_recover(&self.inner);
        if inner.num_devices == 0 || device < 0 || device >= inner.num_devices {
            return None;
        }
        let dev = inner.enum_context.devices.get(device as usize)?;
        find_button_name(dev, button)
    }

    /// `C_JoyBase_imp::GetAxisName` (`IJOY 0x10001540`).
    pub fn get_axis_name(&self, device: i32, axis: i32) -> Option<String> {
        let inner = lock_or_recover(&self.inner);
        if inner.num_devices == 0
            || device < 0
            || device >= inner.num_devices
            || !(0..=JOY_SLIDER1).contains(&axis)
        {
            return None;
        }
        let dev = inner.enum_context.devices.get(device as usize)?;
        find_axis_name(dev, axis)
    }

    /// `C_JoyBase_imp::GetAxisInfo` (`IJOY 0x10001600`).
    pub fn get_axis_info(&self, device: i32, axis: i32) -> Option<JoyAxisInfo> {
        let inner = lock_or_recover(&self.inner);
        if inner.num_devices == 0
            || device < 0
            || device >= inner.num_devices
            || !(0..=JOY_SLIDER1).contains(&axis)
        {
            return None;
        }
        let dev = inner.enum_context.devices.get(device as usize)?;
        find_axis_info(dev, axis)
    }

    /// `C_JoyBase_imp::GetPOVName` (`IJOY 0x100017a0`).
    pub fn get_pov_name(&self, device: i32, pov: i32) -> Option<String> {
        let inner = lock_or_recover(&self.inner);
        if inner.num_devices == 0
            || device < 0
            || device >= inner.num_devices
            || !(0..JOY_NUM_POVS as i32).contains(&pov)
        {
            return None;
        }
        let dev = inner.enum_context.devices.get(device as usize)?;
        find_pov_name(dev, pov)
    }

    /// `C_JoyBase_imp::GetDirectInput` (`IJOY 0x10001850`).
    pub fn get_direct_input(&self) -> Option<DiHandle> {
        lock_or_recover(&self.inner).direct_input
    }

    /// Returns the stored `HINSTANCE` handle from construction.
    pub fn hinstance(&self) -> usize {
        lock_or_recover(&self.inner).hinstance
    }

    /// `C_JoyBase_imp::RunControlPanel` (`IJOY 0x10001860`).
    pub fn run_control_panel(&self) -> bool {
        let (di, hwnd) = {
            let inner = lock_or_recover(&self.inner);
            (inner.direct_input, inner.enum_context.hwnd)
        };
        let Some(di_handle) = di else {
            return false;
        };
        lock_or_recover(&self.backend).run_control_panel(di_handle, hwnd, 0)
    }

    /// `C_JoyBase_imp::CreateJoy` (`IJOY 0x10001880`).
    ///
    /// Reuses an already-created [`JoyDevice`] for `device` (calling `AddRef`),
    /// or creates and caches a new one.
    pub fn create_joy(&self, device: i32, flags: u32) -> Option<JoyDevice> {
        let (existing, device_info, di_handle, hwnd, joy_id) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.num_devices == 0 || device < 0 || device >= inner.num_devices {
                return None;
            }
            if let Some(node) = inner.joys.iter().find(|n| n.device == device) {
                (Some(node.joy.clone()), None, None, 0, 0)
            } else {
                let info = inner.enum_context.devices.get(device as usize)?.clone();
                let di = inner.enum_context.direct_input?;
                let hwnd = inner.enum_context.hwnd;
                let id = inner.next_joy_id;
                inner.next_joy_id += 1;
                (None, Some(info), Some(di), hwnd, id)
            }
        };

        if let Some(joy) = existing {
            joy.add_ref();
            return Some(joy);
        }

        let joy = JoyDevice::new(
            JoyDeviceInit {
                id: joy_id,
                joy_base: self.clone(),
                device_info: device_info?,
                direct_input: di_handle?,
                hwnd,
                flags,
            },
            Arc::clone(&self.backend),
            Arc::clone(&self.leak_detector),
        )?;

        {
            let mut inner = lock_or_recover(&self.inner);
            inner.joys.insert(
                0,
                JoyNode {
                    device,
                    joy: joy.clone(),
                },
            );
        }
        Some(joy)
    }

    /// `C_JoyBase_imp::RemoveJoy` (`IJOY 0x10001a40`).
    pub fn remove_joy(&self, joy_id: u64) {
        let mut inner = lock_or_recover(&self.inner);
        if let Some(pos) = inner.joys.iter().position(|n| n.joy.id() == joy_id) {
            inner.joys.remove(pos);
        }
    }
}

// ============================================================================
// 5. `JoyDevice` (`C_Joy_imp`, `IJOY 0x10001a90..=0x10004430`)
// ============================================================================

struct JoyDeviceInner {
    id: u64,
    ref_count: u32,
    destroyed: bool,
    joy_base: JoyBase,
    device_info: EnumDevice,
    direct_input: DiHandle,
    device: Option<DiDeviceHandle>,
    hwnd: usize,
    device_state: DiJoyState2,
    state: JoyState,
    last_state: JoyState,
    acquired: bool,
    force_feedback: bool,
    effects: [EffectInfoEntry; FF_NUM_TYPES],
    num_effects: usize,
    buttons_changed: [u32; JOY_NUM_BUTTON_GROUPS],
    pov_changed: [bool; JOY_NUM_POVS],
    dead_zone: [f32; JOY_NUM_AXES],
    saturation: [f32; JOY_NUM_AXES],
    axis_mode: [u32; JOY_NUM_AXES],
    unknown_eec: [f32; JOY_NUM_AXES],
    half_range: [f32; JOY_NUM_AXES],
    range_offset: [f32; JOY_NUM_AXES],
}

/// Pure-Rust port of `C_Joy` / `C_Joy_imp` (`IJOY 0x1000d134`).
#[derive(Clone)]
pub struct JoyDevice {
    inner: Arc<Mutex<JoyDeviceInner>>,
    backend: Arc<Mutex<dyn DirectInputBackend>>,
    leak_detector: Arc<Mutex<LeakDetector>>,
}

struct JoyDeviceInit {
    id: u64,
    joy_base: JoyBase,
    device_info: EnumDevice,
    direct_input: DiHandle,
    hwnd: usize,
    flags: u32,
}

impl JoyDevice {
    /// `C_Joy_imp::C_Joy_imp` (`IJOY 0x10001a90`).
    fn new(
        init: JoyDeviceInit,
        backend: Arc<Mutex<dyn DirectInputBackend>>,
        leak_detector: Arc<Mutex<LeakDetector>>,
    ) -> Option<Self> {
        let JoyDeviceInit {
            id,
            joy_base,
            device_info,
            direct_input,
            hwnd,
            flags,
        } = init;
        lock_or_recover(&leak_detector).add_object(LEAK_JOY);

        let Some(dev_handle) = Self::init_di_device(
            &mut *lock_or_recover(&backend),
            direct_input,
            device_info.instance.guid_instance,
            hwnd,
            flags,
        ) else {
            // Failed constructor: destructor removes LEAK_JOY object (joy_base was not AddRef'd yet).
            lock_or_recover(&leak_detector).remove_object(LEAK_JOY);
            return None;
        };

        let mut half_range = [AXIS_RANGE as f32; JOY_NUM_AXES];
        let mut range_offset = [0.0_f32; JOY_NUM_AXES];
        let mut effects = std::array::from_fn(|_| EffectInfoEntry::default());
        let force_feedback = (device_info.caps.flags & DIDC_FORCEFEEDBACK) != 0;

        {
            let mut be = lock_or_recover(&backend);
            Self::configure_all_axes(&mut *be, dev_handle, &mut half_range, &mut range_offset);
            if force_feedback {
                Self::init_force_feedback(&mut *be, dev_handle, &mut effects);
            }
        }

        let joy = Self {
            inner: Arc::new(Mutex::new(JoyDeviceInner {
                id,
                ref_count: 0,
                destroyed: false,
                joy_base: joy_base.clone(),
                device_info,
                direct_input,
                device: Some(dev_handle),
                hwnd,
                device_state: DiJoyState2::default(),
                state: JoyState::default(),
                last_state: JoyState::default(),
                acquired: true,
                force_feedback,
                effects,
                num_effects: FF_NUM_TYPES,
                buttons_changed: [u32::MAX; JOY_NUM_BUTTON_GROUPS],
                pov_changed: [true; JOY_NUM_POVS],
                dead_zone: [0.0; JOY_NUM_AXES],
                saturation: [1.0; JOY_NUM_AXES],
                axis_mode: [0; JOY_NUM_AXES],
                unknown_eec: [0.0; JOY_NUM_AXES],
                half_range,
                range_offset,
            })),
            backend,
            leak_detector,
        };

        joy_base.add_ref();
        joy.acquire(true);
        joy.add_ref();
        Some(joy)
    }

    fn init_di_device(
        backend: &mut dyn DirectInputBackend,
        direct_input: DiHandle,
        guid_instance: DiGuid,
        hwnd: usize,
        flags: u32,
    ) -> Option<DiDeviceHandle> {
        let dev = backend.create_device_ex(direct_input, guid_instance).ok()?;
        let coop_flags = if (flags & JOY_BACKGROUND) != 0 {
            DISCL_EXCLUSIVE | DISCL_BACKGROUND
        } else {
            DISCL_EXCLUSIVE | DISCL_FOREGROUND
        };
        if !backend.device_set_cooperative_level(dev, hwnd, coop_flags) {
            backend.device_release(dev);
            return None;
        }
        if !backend.device_set_data_format_joystick2(dev) {
            backend.device_release(dev);
            return None;
        }
        Some(dev)
    }

    fn configure_all_axes(
        backend: &mut dyn DirectInputBackend,
        dev: DiDeviceHandle,
        half_range: &mut [f32; JOY_NUM_AXES],
        range_offset: &mut [f32; JOY_NUM_AXES],
    ) {
        let offsets = [
            DIJOFS_X,
            DIJOFS_Y,
            DIJOFS_Z,
            DIJOFS_RX,
            DIJOFS_RY,
            DIJOFS_RZ,
            di_jofs_slider(0),
            di_jofs_slider(1),
        ];
        for (i, &ofs) in offsets.iter().enumerate() {
            if !backend.device_set_range(dev, ofs, -AXIS_RANGE, AXIS_RANGE) {
                let (min, max) = backend.device_get_range(dev, ofs).unwrap_or((0, 0));
                if min >= 0 {
                    half_range[i] = (max - min) as f32 * 0.5;
                    range_offset[i] = -(max as f32 + half_range[i]);
                } else {
                    half_range[i] = max as f32;
                }
            }
        }
        backend.device_set_dword_property(
            dev,
            DiDwordProp::AxisMode,
            DiPropHow::Device,
            0,
            DIPROPAXISMODE_ABS,
        );
        backend.device_set_dword_property(dev, DiDwordProp::DeadZone, DiPropHow::Device, 0, 0);
        backend.device_set_dword_property(
            dev,
            DiDwordProp::Saturation,
            DiPropHow::Device,
            0,
            DI_FFNOMINALMAX,
        );
    }

    fn init_force_feedback(
        backend: &mut dyn DirectInputBackend,
        dev: DiDeviceHandle,
        effects: &mut [EffectInfoEntry; FF_NUM_TYPES],
    ) {
        let _ = backend.device_acquire(dev);
        let _ = backend.device_set_dword_property(
            dev,
            DiDwordProp::FfGain,
            DiPropHow::Device,
            0,
            DI_FFNOMINALMAX,
        );
        let _ = backend.device_acquire(dev);
        let enumerated = backend.device_enum_effects(dev, DIEFT_ALL);
        for info in &enumerated {
            let _ = enum_effects_callback(info, effects);
        }
        let _ = backend.device_acquire(dev);
        let _ = backend.device_set_dword_property(
            dev,
            DiDwordProp::AutoCenter,
            DiPropHow::Device,
            0,
            DIPROPAUTOCENTER_ON,
        );
    }

    /// Unique internal identifier for `JoyBase::remove_joy`.
    pub fn id(&self) -> u64 {
        lock_or_recover(&self.inner).id
    }

    /// DirectInput handle associated with this device.
    pub fn direct_input_handle(&self) -> DiHandle {
        lock_or_recover(&self.inner).direct_input
    }

    /// Unused VC6 axis scratch array (`C_Joy_imp::unknown_eec`).
    pub fn unknown_eec(&self) -> [f32; JOY_NUM_AXES] {
        lock_or_recover(&self.inner).unknown_eec
    }

    /// `C_Joy_imp::~C_Joy_imp` (`IJOY 0x100023f0`) / `C_Joy::~C_Joy` (`0x100023a0`).
    fn destroy(&self) {
        let (dev_handle, joy_base, id) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.destroyed {
                return;
            }
            inner.destroyed = true;
            (inner.device.take(), inner.joy_base.clone(), inner.id)
        };
        if let Some(dev) = dev_handle {
            let mut backend = lock_or_recover(&self.backend);
            let _ = backend.device_unacquire(dev);
            backend.device_release(dev);
        }
        lock_or_recover(&self.leak_detector).remove_object(LEAK_JOY);
        joy_base.remove_joy(id);
        joy_base.release();
    }

    /// `C_Joy_imp::AddRef` (`IJOY 0x100042a0`).
    pub fn add_ref(&self) -> u32 {
        lock_or_recover(&self.leak_detector).add_ref(LEAK_JOY);
        let mut inner = lock_or_recover(&self.inner);
        inner.ref_count += 1;
        inner.ref_count
    }

    /// `C_Joy_imp::Release` (`IJOY 0x10004270`).
    pub fn release(&self) -> u32 {
        let (result, should_delete) = {
            let mut inner = lock_or_recover(&self.inner);
            inner.ref_count = inner.ref_count.saturating_sub(1);
            (inner.ref_count, inner.ref_count < 1)
        };
        lock_or_recover(&self.leak_detector).remove_ref(LEAK_JOY);
        if should_delete {
            self.destroy();
        }
        result
    }

    /// `C_Joy_imp::Acquire` (`IJOY 0x10003a60`).
    pub fn acquire(&self, acquire: bool) -> bool {
        let dev = {
            let mut inner = lock_or_recover(&self.inner);
            inner.acquired = acquire;
            inner.device
        };
        let Some(dev) = dev else {
            return false;
        };
        let mut backend = lock_or_recover(&self.backend);
        if acquire {
            backend.device_acquire(dev)
        } else {
            let _ = backend.device_unacquire(dev);
            true
        }
    }

    /// `C_Joy_imp::GetDeadZone` (`IJOY 0x100024e0`).
    pub fn get_dead_zone(&self, axis: i32) -> f32 {
        if !(0..=JOY_SLIDER1).contains(&axis) {
            return 0.0;
        }
        lock_or_recover(&self.inner).dead_zone[axis as usize]
    }

    /// `C_Joy_imp::SetDeadZone` (`IJOY 0x10002490`).
    pub fn set_dead_zone(&self, axis: i32, dead_zone: f32) -> bool {
        if !(0..=JOY_SLIDER1).contains(&axis) || !(0.0..=1.0).contains(&dead_zone) {
            return false;
        }
        lock_or_recover(&self.inner).dead_zone[axis as usize] = dead_zone;
        true
    }

    /// `C_Joy_imp::GetDIDeadZone` (`IJOY 0x10002600`).
    pub fn get_di_dead_zone(&self, axis: i32) -> f32 {
        let Some(offset) = axis_offset(axis) else {
            return 0.0;
        };
        let Some(dev) = lock_or_recover(&self.inner).device else {
            return 0.0;
        };
        match lock_or_recover(&self.backend).device_get_dword_property(
            dev,
            DiDwordProp::DeadZone,
            DiPropHow::ByOffset,
            offset,
        ) {
            Some(val) => val as f32 / 10_000.0,
            None => 0.0,
        }
    }

    /// `C_Joy_imp::SetDIDeadZone` (`IJOY 0x10002500`).
    pub fn set_di_dead_zone(&self, axis: i32, dead_zone: f32) -> bool {
        let Some(offset) = axis_offset(axis) else {
            return false;
        };
        if !(0.0..=1.0).contains(&dead_zone) {
            return false;
        }
        let Some(dev) = lock_or_recover(&self.inner).device else {
            return false;
        };
        let raw = (dead_zone * 10_000.0) as u32;
        let _ = lock_or_recover(&self.backend).device_set_dword_property(
            dev,
            DiDwordProp::DeadZone,
            DiPropHow::ByOffset,
            offset,
            raw,
        );
        true
    }

    /// `C_Joy_imp::GetSaturation` (`IJOY 0x10002730`).
    pub fn get_saturation(&self, axis: i32) -> f32 {
        if !(0..=JOY_SLIDER1).contains(&axis) {
            return 0.0;
        }
        lock_or_recover(&self.inner).saturation[axis as usize]
    }

    /// `C_Joy_imp::SetSaturation` (`IJOY 0x100026e0`).
    pub fn set_saturation(&self, axis: i32, saturation: f32) -> bool {
        if !(0..=JOY_SLIDER1).contains(&axis) || !(0.0..=1.0).contains(&saturation) {
            return false;
        }
        lock_or_recover(&self.inner).saturation[axis as usize] = saturation;
        true
    }

    /// `C_Joy_imp::GetDISaturation` (`IJOY 0x10002850`).
    pub fn get_di_saturation(&self, axis: i32) -> f32 {
        let Some(offset) = axis_offset(axis) else {
            return 0.0;
        };
        let Some(dev) = lock_or_recover(&self.inner).device else {
            return 0.0;
        };
        match lock_or_recover(&self.backend).device_get_dword_property(
            dev,
            DiDwordProp::Saturation,
            DiPropHow::ByOffset,
            offset,
        ) {
            Some(val) => val as f32 / 10_000.0,
            None => 0.0,
        }
    }

    /// `C_Joy_imp::SetDISaturation` (`IJOY 0x10002750`).
    pub fn set_di_saturation(&self, axis: i32, saturation: f32) -> bool {
        let Some(offset) = axis_offset(axis) else {
            return false;
        };
        if !(0.0..=1.0).contains(&saturation) {
            return false;
        }
        let Some(dev) = lock_or_recover(&self.inner).device else {
            return false;
        };
        let raw = (saturation * 10_000.0) as u32;
        let _ = lock_or_recover(&self.backend).device_set_dword_property(
            dev,
            DiDwordProp::Saturation,
            DiPropHow::ByOffset,
            offset,
            raw,
        );
        true
    }

    /// `C_Joy_imp::GetAxisMode` (`IJOY 0x10002c70`).
    pub fn get_axis_mode(&self, axis: i32) -> u32 {
        if !(0..=JOY_SLIDER1).contains(&axis) {
            return 0;
        }
        lock_or_recover(&self.inner).axis_mode[axis as usize] & JOY_AXIS_MODES
    }

    /// `C_Joy_imp::SetAxisMode` (`IJOY 0x10002a90`).
    pub fn set_axis_mode(&self, axis: i32, mode: u32) -> bool {
        if mode > JOY_AXIS_MODES {
            return false;
        }
        let Some(offset) = axis_offset(axis) else {
            return false;
        };
        let idx = axis as usize;
        let (dev, prev_raw) = {
            let inner = lock_or_recover(&self.inner);
            (inner.device, inner.axis_mode[idx] & JOY_AXIS_RAW)
        };
        let raw = mode & JOY_AXIS_RAW;
        if raw != prev_raw {
            let Some(dev) = dev else {
                return false;
            };
            let mut backend = lock_or_recover(&self.backend);
            let cal_mode = if raw != 0 {
                DIPROPCALIBRATIONMODE_RAW
            } else {
                DIPROPCALIBRATIONMODE_COOKED
            };
            if !backend.device_set_dword_property(
                dev,
                DiDwordProp::CalibrationMode,
                DiPropHow::ByOffset,
                offset,
                cal_mode,
            ) {
                return false;
            }
            if raw == 0 {
                let _ = backend.device_set_range(dev, offset, -AXIS_RANGE, AXIS_RANGE);
                let (min, max) = backend.device_get_range(dev, offset).unwrap_or((0, 0));
                let mut inner = lock_or_recover(&self.inner);
                if min >= 0 {
                    inner.half_range[idx] = (max - min) as f32 * 0.5;
                    inner.range_offset[idx] = -(max as f32 + inner.half_range[idx]);
                } else {
                    inner.half_range[idx] = max as f32;
                }
            }
        }
        let mut inner = lock_or_recover(&self.inner);
        inner.axis_mode[idx] = (inner.axis_mode[idx] & AXIS_MODE_KEPT) | mode;
        true
    }

    /// `C_Joy_imp::GetAxisState` (`IJOY 0x10003cb0`).
    pub fn get_axis_state(&self, axis: i32) -> f32 {
        let state = lock_or_recover(&self.inner).state;
        match axis {
            JOY_X => state.x,
            JOY_Y => state.y,
            JOY_Z => state.z,
            JOY_RX => state.rx,
            JOY_RY => state.ry,
            JOY_RZ => state.rz,
            JOY_SLIDER0 => state.slider[0],
            JOY_SLIDER1 => state.slider[1],
            _ => 0.0,
        }
    }

    /// `C_Joy_imp::IsButtonDown` (`IJOY 0x10003d40`).
    ///
    /// Note: VC6's switch omitted `break;` between groups 0..3; this safe port checks
    /// the button's exact group `(button / 32)` and bit `(button % 32)`.
    pub fn is_button_down(&self, button: i32) -> bool {
        if !(0..JOY_NUM_BUTTONS as i32).contains(&button) {
            return false;
        }
        let group = (button / 32) as usize;
        let bit = 1_u32 << (button % 32);
        (lock_or_recover(&self.inner).state.buttons[group] & bit) != 0
    }

    /// `C_Joy_imp::IsButtonPressed` (`IJOY 0x10003df0`).
    ///
    /// Returns `true` only on the rising edge when `button` transitioned from up to down.
    pub fn is_button_pressed(&self, button: i32) -> bool {
        if !(0..JOY_NUM_BUTTONS as i32).contains(&button) {
            return false;
        }
        let group = (button / 32) as usize;
        let bit = 1_u32 << (button % 32);
        let inner = lock_or_recover(&self.inner);
        (inner.state.buttons[group] & bit) != 0 && (inner.buttons_changed[group] & bit) != 0
    }

    /// `C_Joy_imp::GetButtonsState` (`IJOY 0x10003bf0`).
    pub fn get_buttons_state(&self, group: i32) -> u32 {
        if !(0..JOY_NUM_BUTTON_GROUPS as i32).contains(&group) {
            return 0;
        }
        lock_or_recover(&self.inner).state.buttons[group as usize]
    }

    /// `C_Joy_imp::GetButtonsPressed` (`IJOY 0x10003c40`).
    pub fn get_buttons_pressed(&self, group: i32) -> u32 {
        if !(0..JOY_NUM_BUTTON_GROUPS as i32).contains(&group) {
            return 0;
        }
        let inner = lock_or_recover(&self.inner);
        let idx = group as usize;
        inner.buttons_changed[idx] & inner.state.buttons[idx]
    }

    /// `C_Joy_imp::GetPOVState` (`IJOY 0x10003b70`).
    pub fn get_pov_state(&self, angle: &mut f32, pov: i32) -> bool {
        if !(0..JOY_NUM_POVS as i32).contains(&pov) {
            return false;
        }
        let inner = lock_or_recover(&self.inner);
        let idx = pov as usize;
        *angle = inner.state.pov[idx];
        !inner.state.pov_centered[idx]
    }

    /// `C_Joy_imp::GetPOVChanged` (`IJOY 0x10003bb0`).
    pub fn get_pov_changed(&self, angle: &mut f32, pov: i32) -> bool {
        if !(0..JOY_NUM_POVS as i32).contains(&pov) {
            return false;
        }
        let inner = lock_or_recover(&self.inner);
        let idx = pov as usize;
        *angle = inner.state.pov[idx];
        inner.pov_changed[idx] && !inner.state.pov_centered[idx]
    }

    /// `C_Joy_imp::GetState` (`IJOY 0x10003a90`).
    pub fn get_state(&self) -> JoyState {
        lock_or_recover(&self.inner).state
    }

    /// `C_Joy_imp::GetStateChanges` (`IJOY 0x10003ac0`).
    pub fn get_state_changes(&self) -> JoyState {
        let inner = lock_or_recover(&self.inner);
        let mut out = inner.state;
        for (dst, (&chg, &cur)) in out
            .buttons
            .iter_mut()
            .zip(inner.buttons_changed.iter().zip(inner.state.buttons.iter()))
        {
            *dst = chg & cur;
        }
        for (dst, (&chg, &centered)) in out
            .pov_centered
            .iter_mut()
            .zip(inner.pov_changed.iter().zip(inner.state.pov_centered.iter()))
        {
            *dst = !(chg && !centered);
        }
        out
    }

    /// `C_Joy_imp::Update` (`IJOY 0x10002c90`).
    pub fn update(&self, flags: u32) -> bool {
        let (dev, was_acquired) = {
            let inner = lock_or_recover(&self.inner);
            (inner.device, inner.acquired)
        };
        let Some(dev) = dev else {
            return false;
        };

        let mut ok = true;
        let poll_ok = lock_or_recover(&self.backend).device_poll(dev);
        if !poll_ok && (!was_acquired || !self.acquire(true)) {
            if (flags & JOY_UPDATE_RESET) != 0 {
                ok = false;
            } else {
                return false;
            }
        }

        let mut fetched_state = DiJoyState2::default();
        if ok {
            let state_opt = lock_or_recover(&self.backend).device_get_state(dev);
            if let Some(st) = state_opt {
                fetched_state = st;
            } else {
                let acq_now = lock_or_recover(&self.inner).acquired;
                if !acq_now || !self.acquire(true) {
                    return false;
                }
            }
        }

        let mut inner = lock_or_recover(&self.inner);
        if ok {
            inner.device_state = fetched_state;
        }
        Self::update_axes_stage(&mut inner, ok);
        Self::apply_deadzone_and_saturation(&mut inner);
        Self::apply_relative_axes(&mut inner);
        Self::update_povs_stage(&mut inner, ok);
        Self::update_buttons_stage(&mut inner, ok);
        true
    }

    fn scale_axis_value(raw: i32, mode: u32, half_range: f32, range_offset: f32) -> f32 {
        if (mode & JOY_AXIS_RAW) != 0 {
            raw as f32
        } else if half_range.abs() > 0.0 {
            let mut val = if (mode & JOY_AXIS_POSITIVE) != 0 {
                (raw as f32 + range_offset + half_range) / (half_range * 2.0)
            } else {
                (raw as f32 + range_offset) / half_range
            };
            if (mode & JOY_AXIS_INVERT) != 0 {
                val = -val;
            }
            val
        } else {
            0.0
        }
    }

    fn update_axes_stage(inner: &mut JoyDeviceInner, ok: bool) {
        let raw_axes = [
            inner.device_state.x,
            inner.device_state.y,
            inner.device_state.z,
            inner.device_state.rx,
            inner.device_state.ry,
            inner.device_state.rz,
            inner.device_state.slider[0],
            inner.device_state.slider[1],
        ];
        let mut out = [
            inner.state.x,
            inner.state.y,
            inner.state.z,
            inner.state.rx,
            inner.state.ry,
            inner.state.rz,
            inner.state.slider[0],
            inner.state.slider[1],
        ];

        for (i, dst) in out.iter_mut().enumerate() {
            if ok {
                *dst = Self::scale_axis_value(
                    raw_axes[i],
                    inner.axis_mode[i],
                    inner.half_range[i],
                    inner.range_offset[i],
                );
            } else if (inner.axis_mode[i] & JOY_AXIS_RAW) == 0 {
                *dst = 0.0;
            }
        }

        inner.state.x = out[0];
        inner.state.y = out[1];
        inner.state.z = out[2];
        inner.state.rx = out[3];
        inner.state.ry = out[4];
        inner.state.rz = out[5];
        inner.state.slider[0] = out[6];
        inner.state.slider[1] = out[7];
    }

    fn apply_deadzone_and_saturation(inner: &mut JoyDeviceInner) {
        let mut vals = [
            inner.state.x,
            inner.state.y,
            inner.state.z,
            inner.state.rx,
            inner.state.ry,
            inner.state.rz,
            inner.state.slider[0],
            inner.state.slider[1],
        ];

        // Dead zones
        for (i, val) in vals.iter_mut().enumerate() {
            if (inner.axis_mode[i] & JOY_AXIS_RAW) == 0 && val.abs() < inner.dead_zone[i] {
                *val = 0.0;
            }
        }

        // Saturation for axes 0..7
        for (i, val) in vals.iter_mut().take(7).enumerate() {
            if (inner.axis_mode[i] & JOY_AXIS_RAW) == 0 && val.abs() > inner.saturation[i] {
                *val = if *val > 0.0 {
                    inner.saturation[i]
                } else {
                    -inner.saturation[i]
                };
            }
        }
        // Exact VC6 quirk (`ijoy.cpp:1066-1071`): positive slider[1] saturation writes slider[0].
        if (inner.axis_mode[7] & JOY_AXIS_RAW) == 0 && vals[7].abs() > inner.saturation[7] {
            if vals[7] > 0.0 {
                vals[6] = inner.saturation[7];
            } else {
                vals[7] = -inner.saturation[7];
            }
        }

        inner.state.x = vals[0];
        inner.state.y = vals[1];
        inner.state.z = vals[2];
        inner.state.rx = vals[3];
        inner.state.ry = vals[4];
        inner.state.rz = vals[5];
        inner.state.slider[0] = vals[6];
        inner.state.slider[1] = vals[7];
    }

    fn apply_relative_axes(inner: &mut JoyDeviceInner) {
        let absolute = inner.state;
        let last = inner.last_state;
        if (inner.axis_mode[0] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[0] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.x -= last.x;
        }
        if (inner.axis_mode[1] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[1] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.y -= last.y;
        }
        if (inner.axis_mode[2] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[2] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.z -= last.z;
        }
        if (inner.axis_mode[3] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[3] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.rx -= last.rx;
        }
        if (inner.axis_mode[4] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[4] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.ry -= last.ry;
        }
        if (inner.axis_mode[5] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[5] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.rz -= last.rz;
        }
        if (inner.axis_mode[6] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[6] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.slider[0] -= last.slider[0];
        }
        if (inner.axis_mode[7] & JOY_AXIS_RAW) == 0 && (inner.axis_mode[7] & JOY_AXIS_RELATIVE) != 0
        {
            inner.state.slider[1] -= last.slider[1];
        }
        inner.last_state = absolute;
    }

    fn update_povs_stage(inner: &mut JoyDeviceInner, ok: bool) {
        if ok {
            for p in 0..JOY_NUM_POVS {
                if inner.pov_changed[p] && !inner.state.pov_centered[p] {
                    inner.pov_changed[p] = false;
                }
                let last = inner.state.pov[p];
                let raw_pov = inner.device_state.pov[p];
                inner.state.pov_centered[p] = (raw_pov & 0xFFFF) == DI_POV_CENTERED;
                if !inner.state.pov_centered[p] {
                    inner.state.pov[p] = (raw_pov as f32 * IJOY_PI) / 18_000.0;
                } else {
                    inner.pov_changed[p] = true;
                }
                let angle_changed = last.to_bits() != inner.state.pov[p].to_bits();
                // Exact VC6 difference (`ijoy.cpp:1100` vs `1111`): POV 0 uses `&&`, POV 1..3 use `||`.
                let triggered = if p == 0 {
                    angle_changed && !inner.state.pov_centered[0]
                } else {
                    angle_changed || !inner.state.pov_centered[p]
                };
                if triggered {
                    inner.pov_changed[p] = true;
                }
            }
        } else {
            // Safe port of `ijoy.cpp:1138-1154` (VC6 wrote indices 0..7 past the 4-element arrays).
            inner.state.pov_centered = [true; JOY_NUM_POVS];
            inner.pov_changed = [false; JOY_NUM_POVS];
        }
    }

    fn update_buttons_stage(inner: &mut JoyDeviceInner, ok: bool) {
        if !ok {
            inner.device_state.buttons = [0; JOY_NUM_BUTTONS];
        }
        for group in 0..JOY_NUM_BUTTON_GROUPS {
            inner.buttons_changed[group] &= !inner.state.buttons[group];
            let mut bits = 0_u32;
            let base = group * 32;
            for bit in 0..32 {
                if inner.device_state.buttons[base + bit] != 0 {
                    bits |= 1_u32 << bit;
                }
            }
            inner.state.buttons[group] = bits;
            inner.buttons_changed[group] =
                !(inner.state.buttons[group] & inner.buttons_changed[group]);
            inner.buttons_changed[group] ^= inner.state.buttons[group];
        }
    }

    /// `C_Joy_imp::GetAxisName` (`IJOY 0x10004000`).
    pub fn get_axis_name(&self, axis: i32) -> Option<String> {
        let inner = lock_or_recover(&self.inner);
        find_axis_name(&inner.device_info, axis)
    }

    /// `C_Joy_imp::GetAxisInfo` (`IJOY 0x10004090`).
    pub fn get_axis_info(&self, axis: i32) -> Option<JoyAxisInfo> {
        let inner = lock_or_recover(&self.inner);
        find_axis_info(&inner.device_info, axis)
    }

    /// `C_Joy_imp::GetButtonName` (`IJOY 0x10003fa0`).
    pub fn get_button_name(&self, button: i32) -> Option<String> {
        let inner = lock_or_recover(&self.inner);
        find_button_name(&inner.device_info, button)
    }

    /// `C_Joy_imp::GetInfoStruct` (`IJOY 0x10003ec0`).
    pub fn get_info_struct(&self) -> JoyInfo {
        let inner = lock_or_recover(&self.inner);
        build_joy_info(&inner.device_info, inner.force_feedback)
    }

    /// `C_Joy_imp::GetPOVName` (`IJOY 0x100041e0`).
    pub fn get_pov_name(&self, pov: i32) -> Option<String> {
        let inner = lock_or_recover(&self.inner);
        find_pov_name(&inner.device_info, pov)
    }

    /// `C_Joy_imp::RunControlPanel` (`IJOY 0x10002470`).
    pub fn run_control_panel(&self) -> bool {
        let (dev, hwnd) = {
            let inner = lock_or_recover(&self.inner);
            (inner.device, inner.hwnd)
        };
        let Some(dev) = dev else {
            return false;
        };
        lock_or_recover(&self.backend).device_run_control_panel(dev, hwnd, 0)
    }

    /// `C_Joy_imp::SetAutoCenter` (`IJOY 0x10002930`).
    pub fn set_auto_center(&self, on: bool) -> bool {
        let _ = self.acquire(true);
        let Some(dev) = lock_or_recover(&self.inner).device else {
            return false;
        };
        let val = if on {
            DIPROPAUTOCENTER_ON
        } else {
            DIPROPAUTOCENTER_OFF
        };
        lock_or_recover(&self.backend).device_set_dword_property(
            dev,
            DiDwordProp::AutoCenter,
            DiPropHow::Device,
            0,
            val,
        )
    }

    /// `C_Joy_imp::GetGain` (`IJOY 0x10002a20`).
    pub fn get_gain(&self) -> f32 {
        let (dev, has_ff) = {
            let inner = lock_or_recover(&self.inner);
            (
                inner.device,
                (inner.device_info.caps.flags & DIDC_FORCEFEEDBACK) != 0,
            )
        };
        if !has_ff {
            return 0.0;
        }
        let Some(dev) = dev else {
            return 0.0;
        };
        match lock_or_recover(&self.backend).device_get_dword_property(
            dev,
            DiDwordProp::FfGain,
            DiPropHow::Device,
            0,
        ) {
            Some(val) => val as f32 / 10_000.0,
            None => 0.0,
        }
    }

    /// `C_Joy_imp::SetGain` (`IJOY 0x10002990`).
    pub fn set_gain(&self, gain: f32) -> bool {
        if !(0.0..=1.0).contains(&gain) {
            return false;
        }
        let (dev, has_ff) = {
            let inner = lock_or_recover(&self.inner);
            (
                inner.device,
                (inner.device_info.caps.flags & DIDC_FORCEFEEDBACK) != 0,
            )
        };
        if !has_ff {
            return false;
        }
        let Some(dev) = dev else {
            return false;
        };
        let raw = (gain * 10_000.0) as u32;
        lock_or_recover(&self.backend).device_set_dword_property(
            dev,
            DiDwordProp::FfGain,
            DiPropHow::Device,
            0,
            raw,
        )
    }

    /// `C_Joy_imp::GetFFState` (`IJOY 0x100042c0`).
    pub fn get_ff_state(&self) -> Option<u32> {
        let dev = lock_or_recover(&self.inner).device?;
        let ff_state = lock_or_recover(&self.backend).device_get_ff_state(dev)?;
        let mut out = 0_u32;
        if (ff_state & DIGFFS_ACTUATORSOFF) != 0 {
            out |= JOY_FF_ACTUATORS_OFF;
        }
        if (ff_state & DIGFFS_ACTUATORSON) != 0 {
            out |= JOY_FF_ACTUATORS_ON;
        }
        if (ff_state & DIGFFS_DEVICELOST) != 0 {
            out |= JOY_FF_DEVICE_LOST;
        }
        if (ff_state & DIGFFS_EMPTY) != 0 {
            out |= JOY_FF_EMPTY;
        }
        if (ff_state & DIGFFS_PAUSED) != 0 {
            out |= JOY_FF_PAUSED;
        }
        if (ff_state & DIGFFS_POWEROFF) != 0 {
            out |= JOY_FF_POWER_OFF;
        }
        if (ff_state & DIGFFS_POWERON) != 0 {
            out |= JOY_FF_POWER_ON;
        }
        if (ff_state & DIGFFS_SAFETYSWITCHOFF) != 0 {
            out |= JOY_FF_SAFETY_SWITCH_OFF;
        }
        if (ff_state & DIGFFS_SAFETYSWITCHON) != 0 {
            out |= JOY_FF_SAFETY_SWITCH_ON;
        }
        if (ff_state & DIGFFS_STOPPED) != 0 {
            out |= JOY_FF_STOPPED;
        }
        if (ff_state & DIGFFS_USERFFSWITCHOFF) != 0 {
            out |= JOY_FF_USER_SWITCH_OFF;
        }
        if (ff_state & DIGFFS_USERFFSWITCHON) != 0 {
            out |= JOY_FF_USER_SWITCH_ON;
        }
        Some(out)
    }

    /// `C_Joy_imp::SendFFCommand` (`IJOY 0x10004370`).
    pub fn send_ff_command(&self, command: i32) -> bool {
        let flags = match command {
            JOY_FF_CONTINUE => DISFFC_CONTINUE,
            JOY_FF_PAUSE => DISFFC_PAUSE,
            JOY_FF_RESET => DISFFC_RESET,
            JOY_FF_SET_ACTUATORS_OFF => DISFFC_SETACTUATORSOFF,
            JOY_FF_SET_ACTUATORS_ON => DISFFC_SETACTUATORSON,
            JOY_FF_STOP_ALL => DISFFC_STOPALL,
            _ => return false,
        };
        let Some(dev) = lock_or_recover(&self.inner).device else {
            return false;
        };
        lock_or_recover(&self.backend).device_send_ff_command(dev, flags)
    }

    /// `C_Joy_imp::CreateEffect` (`IJOY 0x10004430`).
    pub fn create_effect(&self) -> Option<FfEffect> {
        let (dev, effects, num_effects) = {
            let inner = lock_or_recover(&self.inner);
            (inner.device?, inner.effects.clone(), inner.num_effects)
        };
        Some(FfEffect::new(
            self.clone(),
            dev,
            effects,
            num_effects,
            Arc::clone(&self.backend),
            Arc::clone(&self.leak_detector),
        ))
    }
}

// ============================================================================
// 6. `FfEffect` (`C_FF_effect_imp`, `IJOY 0x100044e0..=0x10005b30`)
// ============================================================================

struct FfEffectInner {
    ref_count: u32,
    destroyed: bool,
    joy: JoyDevice,
    effect_type: i32,
    device: DiDeviceHandle,
    effect: Option<DiEffectHandle>,
    file_effects: Vec<FileEffectEntry>,
    num_effects: i32,
    effect_info: [EffectInfoEntry; FF_NUM_TYPES],
    num_effect_info: usize,
    parameters: DiEffectParams,
    envelope: DiEnvelope,
    constant_force: DiConstantForce,
    ramp_force: DiRampForce,
    periodic: DiPeriodic,
    condition: [DiCondition; 2],
    axes: [u32; JOY_NUM_AXES],
    effect_axes: [u32; JOY_NUM_AXES],
    num_axes: usize,
    num_effect_axes: usize,
    direction: [i32; JOY_NUM_AXES],
}

impl FfEffectInner {
    /// `C_FF_effect_imp::IsSupported` (`joy.h:261`).
    fn is_supported(&self, effect_type: i32) -> bool {
        if effect_type < 0 {
            return false;
        }
        self.effect_info
            .get(effect_type as usize)
            .is_some_and(|entry| entry.supported)
    }

    fn reset_pending_axes(&mut self) {
        self.axes[0] = DIJOFS_X;
        self.axes[1] = DIJOFS_Y;
        self.num_axes = 2;
    }
}

/// Pure-Rust port of `C_FF_effect` / `C_FF_effect_imp` (`IJOY 0x1000d278`).
#[derive(Clone)]
pub struct FfEffect {
    inner: Arc<Mutex<FfEffectInner>>,
    backend: Arc<Mutex<dyn DirectInputBackend>>,
    leak_detector: Arc<Mutex<LeakDetector>>,
}

impl FfEffect {
    /// `C_FF_effect_imp::C_FF_effect_imp` (`IJOY 0x100044e0`).
    fn new(
        owner: JoyDevice,
        input_device: DiDeviceHandle,
        info: [EffectInfoEntry; FF_NUM_TYPES],
        num_info: usize,
        backend: Arc<Mutex<dyn DirectInputBackend>>,
        leak_detector: Arc<Mutex<LeakDetector>>,
    ) -> Self {
        lock_or_recover(&leak_detector).add_object(LEAK_EFFECT);

        let mut axes = [0_u32; JOY_NUM_AXES];
        axes[0] = DIJOFS_X;
        axes[1] = DIJOFS_Y;

        let effect = Self {
            inner: Arc::new(Mutex::new(FfEffectInner {
                ref_count: 0,
                destroyed: false,
                joy: owner.clone(),
                effect_type: FF_NONE,
                device: input_device,
                effect: None,
                file_effects: Vec::new(),
                num_effects: 0,
                effect_info: info,
                num_effect_info: num_info,
                parameters: DiEffectParams::default(),
                envelope: DiEnvelope::default(),
                constant_force: DiConstantForce::default(),
                ramp_force: DiRampForce::default(),
                periodic: DiPeriodic::default(),
                condition: [DiCondition::default(); 2],
                axes,
                effect_axes: [0; JOY_NUM_AXES],
                num_axes: 2,
                num_effect_axes: 0,
                direction: [0; JOY_NUM_AXES],
            })),
            backend,
            leak_detector,
        };

        owner.add_ref();
        effect.add_ref();
        effect
    }

    /// `C_FF_effect_imp::~C_FF_effect_imp` (`IJOY 0x100045f0`) / `C_FF_effect::~C_FF_effect` (`0x100045a0`).
    fn destroy(&self) {
        let (file_effects, effect_handle, joy) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.destroyed {
                return;
            }
            inner.destroyed = true;
            let fe: Vec<FileEffectEntry> = std::mem::take(&mut inner.file_effects);
            let eff = inner.effect.take();
            (fe, eff, inner.joy.clone())
        };
        {
            let mut backend = lock_or_recover(&self.backend);
            for entry in file_effects {
                backend.effect_release(entry.effect);
            }
            if let Some(eff) = effect_handle {
                backend.effect_release(eff);
            }
        }
        lock_or_recover(&self.leak_detector).remove_object(LEAK_EFFECT);
        joy.release();
    }

    /// `C_FF_effect_imp::AddRef` (`IJOY 0x100046c0`).
    pub fn add_ref(&self) -> u32 {
        lock_or_recover(&self.leak_detector).add_ref(LEAK_EFFECT);
        let mut inner = lock_or_recover(&self.inner);
        inner.ref_count += 1;
        inner.ref_count
    }

    /// `C_FF_effect_imp::Release` (`IJOY 0x10004690`).
    pub fn release(&self) -> u32 {
        let (result, should_delete) = {
            let mut inner = lock_or_recover(&self.inner);
            inner.ref_count = inner.ref_count.saturating_sub(1);
            (inner.ref_count, inner.ref_count < 1)
        };
        lock_or_recover(&self.leak_detector).remove_ref(LEAK_EFFECT);
        if should_delete {
            self.destroy();
        }
        result
    }

    /// `C_FF_effect_imp::IsSupported` (`joy.h:261`).
    pub fn is_supported(&self, effect_type: i32) -> bool {
        lock_or_recover(&self.inner).is_supported(effect_type)
    }

    /// Number of active underlying effects (`1` for standard effects, `N` for `FF_FILE`).
    pub fn num_effects(&self) -> i32 {
        lock_or_recover(&self.inner).num_effects
    }

    /// `C_FF_effect_imp::SetAxes` (`IJOY 0x100046e0`).
    pub fn set_axes(&self, axes: &[u8]) -> bool {
        let mut inner = lock_or_recover(&self.inner);
        if inner.effect_type == FF_FILE || axes.len() > JOY_NUM_AXES {
            return false;
        }
        if !axes.is_empty() {
            for (i, &axis) in axes.iter().enumerate() {
                match axis_offset(i32::from(axis)) {
                    Some(ofs) => inner.axes[i] = ofs,
                    None => {
                        inner.axes[0] = DIJOFS_X;
                        inner.axes[1] = DIJOFS_Y;
                        return false;
                    }
                }
            }
            inner.num_axes = axes.len();
        } else {
            inner.reset_pending_axes();
        }
        true
    }

    /// `C_FF_effect_imp::SetEffect` (`IJOY 0x100047f0`).
    pub fn set_effect(
        &self,
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
        file_name: Option<&str>,
        data: Option<&[u8]>,
    ) -> bool {
        self.clear_current_effect();
        if effect_type == FF_NONE {
            return true;
        }
        if effect_type == FF_FILE {
            return self.set_file_effect(file_name, data);
        }
        self.set_standard_effect(effect_type, direction, duration, gain)
    }

    fn clear_current_effect(&self) {
        let (old_effect, old_file_effects) = {
            let mut inner = lock_or_recover(&self.inner);
            inner.effect_type = FF_NONE;
            inner.num_effects = 0;
            let eff = inner.effect.take();
            let fe: Vec<FileEffectEntry> = std::mem::take(&mut inner.file_effects);
            (eff, fe)
        };
        let mut backend = lock_or_recover(&self.backend);
        if let Some(eff) = old_effect {
            backend.effect_release(eff);
        }
        for entry in old_file_effects {
            backend.effect_release(entry.effect);
        }
    }

    fn set_file_effect(&self, file_name: Option<&str>, data: Option<&[u8]>) -> bool {
        let device = lock_or_recover(&self.inner).device;
        let mut file_ctx = FileEffectContext {
            effects: Vec::new(),
            device,
            num_effects: 0,
        };

        if let Some(name) = file_name {
            let mut backend = lock_or_recover(&self.backend);
            match backend.device_enum_effects_in_file(device, name, DIFEF_MODIFYIFNEEDED) {
                Ok(file_effects) => {
                    for fe in &file_effects {
                        if !enum_effects_in_file_callback(&mut *backend, fe, &mut file_ctx) {
                            break;
                        }
                    }
                }
                Err(_) => {
                    for entry in file_ctx.effects.drain(..) {
                        backend.effect_release(entry.effect);
                    }
                    return false;
                }
            }
        } else if data.is_none() {
            return false;
        }

        let mut inner = lock_or_recover(&self.inner);
        inner.file_effects = file_ctx.effects;
        inner.num_effects = file_ctx.num_effects;
        inner.effect_type = FF_FILE;
        true
    }

    fn set_standard_effect(
        &self,
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
    ) -> bool {
        let prep = {
            let mut inner = lock_or_recover(&self.inner);
            if effect_type < 0
                || (effect_type as usize) >= inner.num_effect_info
                || !inner.is_supported(effect_type)
            {
                inner.reset_pending_axes();
                return false;
            }
            if effect_type == FF_RAMP_FORCE && duration == 0 {
                inner.reset_pending_axes();
                return false;
            }
            let params = Self::init_effect_params(&mut inner, effect_type, direction, duration, gain);
            let guid = inner.effect_info[effect_type as usize].info.guid;
            (inner.device, guid, params)
        };

        let (device, guid, params) = prep;
        let created = lock_or_recover(&self.backend).device_create_effect(device, guid, &params);
        let mut inner = lock_or_recover(&self.inner);
        match created {
            Ok(handle) => {
                inner.effect = Some(handle);
                inner.effect_type = effect_type;
                inner.num_effects = 1;
                true
            }
            Err(_) => {
                inner.effect_type = FF_NONE;
                inner.reset_pending_axes();
                false
            }
        }
    }

    fn init_effect_params(
        inner: &mut FfEffectInner,
        effect_type: i32,
        direction: f32,
        duration: u32,
        gain: f32,
    ) -> DiEffectParams {
        let num_axes = inner.num_axes;
        inner.effect_axes[..num_axes].copy_from_slice(&inner.axes[..num_axes]);
        inner.num_effect_axes = num_axes;
        inner.reset_pending_axes();

        inner.direction[0] = ((direction * 18_000.0) / IJOY_PI) as i32;
        let clamped_gain = gain.clamp(0.0, 1.0);

        let default_cond = DiCondition {
            offset: 0,
            positive_coefficient: 0,
            negative_coefficient: 0,
            positive_saturation: DI_FFNOMINALMAX,
            negative_saturation: DI_FFNOMINALMAX,
            dead_band: 0,
        };
        inner.condition = [default_cond; 2];
        inner.ramp_force = DiRampForce::default();
        inner.constant_force = DiConstantForce::default();
        inner.periodic = DiPeriodic {
            magnitude: 0,
            offset: 0,
            phase: 0,
            period: 500_000,
        };
        inner.envelope = DiEnvelope {
            attack_level: 0,
            attack_time: 500,
            fade_level: 0,
            fade_time: 500,
        };

        let type_specific = match effect_type {
            FF_CONSTANT_FORCE => DiTypeSpecificParams::ConstantForce(inner.constant_force),
            FF_RAMP_FORCE => DiTypeSpecificParams::RampForce(inner.ramp_force),
            FF_SQUARE | FF_SINE | FF_TRIANGLE | FF_SAWTOOTH_UP | FF_SAWTOOTH_DOWN => {
                DiTypeSpecificParams::Periodic(inner.periodic)
            }
            FF_SPRING | FF_DAMPER | FF_INERTIA | FF_FRICTION => {
                DiTypeSpecificParams::Condition(inner.condition)
            }
            _ => DiTypeSpecificParams::None,
        };

        inner.parameters = DiEffectParams {
            flags: DIEFF_OBJECTOFFSETS | DIEFF_POLAR,
            duration: if duration == 0 { DI_INFINITE } else { duration },
            sample_period: 0,
            gain: (clamped_gain * 10_000.0) as u32,
            trigger_button: DIEB_NOTRIGGER,
            trigger_repeat_interval: 0,
            axes: inner.effect_axes[..inner.num_effect_axes].to_vec(),
            direction: inner.direction[..inner.num_effect_axes].to_vec(),
            envelope: None,
            type_specific,
        };
        inner.parameters.clone()
    }

    /// `C_FF_effect_imp::Play` (`IJOY 0x10004b90`).
    pub fn play(&self, iterations: u32, solo: bool) -> bool {
        let (effect_type, effect, file_effects) = {
            let inner = lock_or_recover(&self.inner);
            (inner.effect_type, inner.effect, inner.file_effects.clone())
        };
        if effect_type == FF_NONE {
            return false;
        }
        let mut backend = lock_or_recover(&self.backend);
        if effect_type == FF_FILE {
            for (count, entry) in file_effects.iter().enumerate() {
                if !backend.effect_download(entry.effect) {
                    for prev in file_effects.iter().take(count) {
                        let _ = backend.effect_unload(prev.effect);
                    }
                    return false;
                }
            }
            for (count, entry) in file_effects.iter().enumerate() {
                if !backend.effect_start(entry.effect, 1, 0) {
                    for prev in file_effects.iter().take(count) {
                        let _ = backend.effect_unload(prev.effect);
                    }
                    return false;
                }
            }
            true
        } else {
            let Some(eff) = effect else {
                return false;
            };
            let iters = if iterations == 0 { 1 } else { iterations };
            let flags = if solo { DIES_SOLO } else { 0 };
            backend.effect_start(eff, iters, flags)
        }
    }

    /// `C_FF_effect_imp::Stop` (`IJOY 0x10004c70`).
    pub fn stop(&self, unload: bool) -> bool {
        let (effect_type, effect, file_effects) = {
            let inner = lock_or_recover(&self.inner);
            (inner.effect_type, inner.effect, inner.file_effects.clone())
        };
        if effect_type == FF_NONE {
            return false;
        }
        let mut backend = lock_or_recover(&self.backend);
        if effect_type == FF_FILE {
            for entry in &file_effects {
                if !backend.effect_stop(entry.effect) {
                    return false;
                }
                if unload {
                    let _ = backend.effect_unload(entry.effect);
                }
            }
            return true;
        }
        let Some(eff) = effect else {
            return false;
        };
        if !backend.effect_stop(eff) {
            return false;
        }
        if unload {
            let _ = backend.effect_unload(eff);
        }
        true
    }

    fn apply_dynamic_param_update(
        &self,
        effect: Option<DiEffectHandle>,
        effect_type: i32,
        param_flag: u32,
        params: &DiEffectParams,
    ) -> bool {
        let Some(eff) = effect else {
            return false;
        };
        let dynamic_ok = {
            let inner = lock_or_recover(&self.inner);
            inner
                .effect_info
                .get(effect_type as usize)
                .is_some_and(|e| (e.info.dynamic_params & param_flag) != 0)
        };
        if !dynamic_ok {
            return false;
        }
        lock_or_recover(&self.backend).effect_set_parameters(eff, params, param_flag | DIEP_NORESTART)
    }

    fn apply_static_param_update(&self, param_flag: u32) -> bool {
        let (effect, static_ok, params) = {
            let inner = lock_or_recover(&self.inner);
            if inner.effect_type == FF_FILE || inner.effect_type == FF_NONE {
                return false;
            }
            let ok = inner
                .effect_info
                .get(inner.effect_type as usize)
                .is_some_and(|e| (e.info.static_params & param_flag) != 0);
            (inner.effect, ok, inner.parameters.clone())
        };
        let Some(eff) = effect else {
            return false;
        };
        let mut backend = lock_or_recover(&self.backend);
        let _ = backend.effect_unload(eff);
        if static_ok {
            backend.effect_set_parameters(eff, &params, param_flag | DIEP_NODOWNLOAD)
        } else {
            false
        }
    }

    /// `C_FF_effect_imp::SetDirection` (`IJOY 0x10004cf0`).
    pub fn set_direction(&self, direction: f32, update: bool) -> bool {
        let (effect, effect_type, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.effect_type == FF_FILE || inner.effect_type == FF_NONE {
                return false;
            }
            inner.direction[0] = ((direction * 18_000.0) / IJOY_PI) as i32;
            inner.parameters.flags = DIEFF_OBJECTOFFSETS | DIEFF_POLAR;
            inner.parameters.axes = inner.effect_axes[..inner.num_effect_axes].to_vec();
            inner.parameters.direction = inner.direction[..inner.num_effect_axes].to_vec();
            (inner.effect, inner.effect_type, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(effect, effect_type, DIEP_DIRECTION, &params);
        }
        true
    }

    /// `C_FF_effect_imp::UpdateDirection` (`IJOY 0x10004d90`).
    pub fn update_direction(&self) -> bool {
        self.apply_static_param_update(DIEP_DIRECTION)
    }

    /// `C_FF_effect_imp::SetGain` (`IJOY 0x10004de0`).
    pub fn set_gain(&self, gain: f32, update: bool) -> bool {
        let (effect, effect_type, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.effect_type == FF_FILE || inner.effect_type == FF_NONE {
                return false;
            }
            let clamped = gain.clamp(0.0, 1.0);
            inner.parameters.gain = (clamped * 10_000.0) as u32;
            (inner.effect, inner.effect_type, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(effect, effect_type, DIEP_GAIN, &params);
        }
        true
    }

    /// `C_FF_effect_imp::UpdateGain` (`IJOY 0x10004e90`).
    pub fn update_gain(&self) -> bool {
        self.apply_static_param_update(DIEP_GAIN)
    }

    /// `C_FF_effect_imp::SetDuration` (`IJOY 0x10004ee0`).
    pub fn set_duration(&self, duration: u32, update: bool) -> bool {
        let (effect, effect_type, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.effect_type == FF_FILE || inner.effect_type == FF_NONE {
                return false;
            }
            if duration == 0 {
                if inner.effect_type == FF_RAMP_FORCE {
                    return false;
                }
                inner.parameters.duration = DI_INFINITE;
            } else {
                inner.parameters.duration = duration;
            }
            (inner.effect, inner.effect_type, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(effect, effect_type, DIEP_DURATION, &params);
        }
        true
    }

    /// `C_FF_effect_imp::UpdateDuration` (`IJOY 0x10004f60`).
    pub fn update_duration(&self) -> bool {
        self.apply_static_param_update(DIEP_DURATION)
    }

    /// `C_FF_effect_imp::SetEnvelope` (`IJOY 0x10004fb0`).
    pub fn set_envelope(
        &self,
        attack_level: f32,
        attack_time: u32,
        fade_level: f32,
        fade_time: u32,
        update: bool,
    ) -> bool {
        let (effect, effect_type, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.effect_type == FF_FILE || inner.effect_type == FF_NONE {
                return false;
            }
            let att = attack_level.clamp(0.0, 1.0);
            let fad = fade_level.clamp(0.0, 1.0);
            inner.envelope = DiEnvelope {
                attack_level: (att * 10_000.0) as u32,
                attack_time,
                fade_level: (fad * 10_000.0) as u32,
                fade_time,
            };
            inner.parameters.envelope = Some(inner.envelope);
            (inner.effect, inner.effect_type, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(effect, effect_type, DIEP_ENVELOPE, &params);
        }
        true
    }

    /// `C_FF_effect_imp::UpdateEnvelope` (`IJOY 0x100050c0`).
    pub fn update_envelope(&self) -> bool {
        self.apply_static_param_update(DIEP_ENVELOPE)
    }

    /// `C_FF_effect_imp::SetConstantForce` (`IJOY 0x10005110`).
    pub fn set_constant_force(&self, magnitude: f32, update: bool) -> bool {
        let (effect, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.effect_type != FF_CONSTANT_FORCE {
                return false;
            }
            let mag = magnitude.clamp(-1.0, 1.0);
            inner.constant_force.magnitude = (mag * 10_000.0) as i32;
            inner.parameters.type_specific =
                DiTypeSpecificParams::ConstantForce(inner.constant_force);
            (inner.effect, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(
                effect,
                FF_CONSTANT_FORCE,
                DIEP_TYPESPECIFICPARAMS,
                &params,
            );
        }
        true
    }

    /// `C_FF_effect_imp::SetRampForce` (`IJOY 0x10005210`).
    pub fn set_ramp_force(&self, start: f32, end: f32, update: bool) -> bool {
        let (effect, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if inner.effect_type != FF_RAMP_FORCE {
                return false;
            }
            let s = start.clamp(-1.0, 1.0);
            let e = end.clamp(-1.0, 1.0);
            inner.ramp_force = DiRampForce {
                start: (s * 10_000.0) as i32,
                end: (e * 10_000.0) as i32,
            };
            inner.parameters.type_specific = DiTypeSpecificParams::RampForce(inner.ramp_force);
            (inner.effect, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(
                effect,
                FF_RAMP_FORCE,
                DIEP_TYPESPECIFICPARAMS,
                &params,
            );
        }
        true
    }

    /// `C_FF_effect_imp::SetPeriodic` (`IJOY 0x10005310`).
    pub fn set_periodic(
        &self,
        magnitude: f32,
        offset: f32,
        invert: f32,
        period: u32,
        update: bool,
    ) -> bool {
        let (effect, effect_type, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if !matches!(
                inner.effect_type,
                FF_SQUARE | FF_SINE | FF_TRIANGLE | FF_SAWTOOTH_UP | FF_SAWTOOTH_DOWN
            ) {
                return false;
            }
            let mut phase = invert as u32;
            if phase != 0 {
                phase = if inner.effect_type == FF_SINE {
                    90 * DI_DEGREES
                } else {
                    180 * DI_DEGREES
                };
            }
            let mag = magnitude.clamp(0.0, 1.0);
            let ofs = offset.clamp(-1.0, 1.0);
            inner.periodic = DiPeriodic {
                magnitude: (mag * 10_000.0) as u32,
                offset: (ofs * 10_000.0) as i32,
                phase,
                period,
            };
            inner.parameters.type_specific = DiTypeSpecificParams::Periodic(inner.periodic);
            (inner.effect, inner.effect_type, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(
                effect,
                effect_type,
                DIEP_TYPESPECIFICPARAMS,
                &params,
            );
        }
        true
    }

    fn clamp_condition(src: &JoyCondition) -> DiCondition {
        let offset = src.offset.clamp(-1.0, 1.0);
        let pos_coeff = src.pos_coeff.clamp(-1.0, 1.0);
        let neg_coeff = src.neg_coeff.clamp(-1.0, 1.0);
        let pos_sat = src.pos_sat.clamp(0.0, 1.0);
        let neg_sat = src.neg_sat.clamp(0.0, 1.0);
        let dead_band = src.dead_band.clamp(0.0, 1.0);
        DiCondition {
            offset: (offset * 10_000.0) as i32,
            positive_coefficient: (pos_coeff * 10_000.0) as i32,
            negative_coefficient: (neg_coeff * 10_000.0) as i32,
            positive_saturation: (pos_sat * 10_000.0) as u32,
            negative_saturation: (neg_sat * 10_000.0) as u32,
            dead_band: (dead_band * 10_000.0) as i32,
        }
    }

    /// `C_FF_effect_imp::SetCondition` (`IJOY 0x10005470`).
    pub fn set_condition(
        &self,
        condition_0: &JoyCondition,
        condition_1: &JoyCondition,
        update: bool,
    ) -> bool {
        let (effect, effect_type, params) = {
            let mut inner = lock_or_recover(&self.inner);
            if !matches!(
                inner.effect_type,
                FF_SPRING | FF_DAMPER | FF_FRICTION | FF_INERTIA
            ) {
                return false;
            }
            inner.condition = [
                Self::clamp_condition(condition_0),
                Self::clamp_condition(condition_1),
            ];
            inner.parameters.type_specific = DiTypeSpecificParams::Condition(inner.condition);
            (inner.effect, inner.effect_type, inner.parameters.clone())
        };
        if update {
            return self.apply_dynamic_param_update(
                effect,
                effect_type,
                DIEP_TYPESPECIFICPARAMS,
                &params,
            );
        }
        true
    }

    /// `C_FF_effect_imp::UpdateEffect` (`IJOY 0x100051c0`).
    pub fn update_effect(&self) -> bool {
        self.apply_static_param_update(DIEP_TYPESPECIFICPARAMS)
    }

    /// `C_FF_effect_imp::GetEffectCaps` (`IJOY 0x10005920`).
    pub fn get_effect_caps(&self, effect_type: i32) -> Option<JoyEffectCaps> {
        let inner = lock_or_recover(&self.inner);
        if inner.effect_type == FF_FILE
            || effect_type < 0
            || (effect_type as usize) >= inner.num_effect_info
        {
            return None;
        }
        if !inner.is_supported(effect_type) {
            return None;
        }
        let info = &inner.effect_info[effect_type as usize].info;
        Some(JoyEffectCaps {
            supported: true,
            dead_band: (info.eff_type & DIEFT_DEADBAND) != 0,
            saturation: (info.eff_type & DIEFT_SATURATION) != 0,
            pos_neg_saturation: (info.eff_type & DIEFT_POSNEGSATURATION) != 0,
            pos_neg_coefficients: (info.eff_type & DIEFT_POSNEGCOEFFICIENTS) != 0,
            static_direction: (info.static_params & DIEP_DIRECTION) != 0,
            static_duration: (info.static_params & DIEP_DURATION) != 0,
            static_envelope: (info.static_params & DIEP_ENVELOPE) != 0,
            static_gain: (info.static_params & DIEP_GAIN) != 0,
            static_type_specific: (info.static_params & DIEP_TYPESPECIFICPARAMS) != 0,
            dynamic_direction: (info.dynamic_params & DIEP_DIRECTION) != 0,
            dynamic_duration: (info.dynamic_params & DIEP_DURATION) != 0,
            dynamic_envelope: (info.dynamic_params & DIEP_ENVELOPE) != 0,
            dynamic_gain: (info.dynamic_params & DIEP_GAIN) != 0,
            dynamic_type_specific: (info.dynamic_params & DIEP_TYPESPECIFICPARAMS) != 0,
        })
    }

    /// `C_FF_effect_imp::GetType` (`IJOY 0x10005b30`).
    pub fn get_type(&self) -> i32 {
        lock_or_recover(&self.inner).effect_type
    }

    /// `C_FF_effect_imp::GetStatus` (`IJOY 0x10005a60`).
    ///
    /// Note: VC6 mistakenly checked `!this->effect` and polled `this->effect` inside the
    /// `FF_FILE` loop (`ijoy.cpp:2310-2320`); this safe port polls each `file_effect` in
    /// the `FF_FILE` chain so `FF_FILE` status queries succeed cleanly.
    pub fn get_status(&self) -> Option<u32> {
        let (effect_type, effect, file_effects) = {
            let inner = lock_or_recover(&self.inner);
            (inner.effect_type, inner.effect, inner.file_effects.clone())
        };
        let mut backend = lock_or_recover(&self.backend);
        if effect_type == FF_FILE {
            if file_effects.is_empty() {
                return None;
            }
            let mut playing = false;
            let mut emulated = false;
            for entry in &file_effects {
                let st = backend.effect_get_status(entry.effect)?;
                if (st & DIEGES_PLAYING) != 0 {
                    playing = true;
                }
                if (st & DIEGES_EMULATED) != 0 {
                    emulated = true;
                }
            }
            let mut out = 0_u32;
            if playing {
                out |= FF_STATUS_PLAYING;
            }
            if emulated {
                out |= FF_STATUS_EMULATED;
            }
            Some(out)
        } else {
            let eff = effect?;
            let st = backend.effect_get_status(eff)?;
            let mut out = 0_u32;
            if (st & DIEGES_PLAYING) != 0 {
                out |= FF_STATUS_PLAYING;
            }
            if (st & DIEGES_EMULATED) != 0 {
                out |= FF_STATUS_EMULATED;
            }
            Some(out)
        }
    }
}

// ============================================================================
// 7. `MockDirectInputBackend` (Full Parity Test & Fault-Injection Backend)
// ============================================================================

/// Descriptor of a virtual joystick device registered in [`MockDirectInputBackend`].
#[derive(Debug, Clone)]
pub struct MockDeviceSpec {
    pub instance: DiDeviceInstance,
    pub caps: DiDevCaps,
    pub objects: Vec<DiDeviceObjectInstance>,
    pub supported_effects: Vec<DiEffectInfo>,
    pub file_effects: HashMap<String, Vec<DiFileEffect>>,
    pub state: DiJoyState2,
    pub ff_state: u32,
    pub fixed_ranges: HashMap<u32, (i32, i32)>,
}

impl MockDeviceSpec {
    /// Builds a standard 8-axis, 32-button, 4-POV force-feedback joystick spec.
    pub fn standard_ff_joystick(guid_seed: u32, name: &str, joy_subtype: u32) -> Self {
        let guid = DiGuid::new(guid_seed, 0x1000, 0x2000, [1, 2, 3, 4, 5, 6, 7, 8]);
        let dev_type = make_di_device_type(DIDEVTYPE_JOYSTICK, joy_subtype);
        let mut objects = vec![
            DiDeviceObjectInstance {
                guid_type: GUID_X_AXIS,
                ofs: DIJOFS_X,
                obj_type: 0,
                flags: DIDOI_FFACTUATOR | DIDOI_ASPECTPOSITION,
                name: "X Axis".to_string(),
                ff_max_force: 10_000,
                ff_force_resolution: 256,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_Y_AXIS,
                ofs: DIJOFS_Y,
                obj_type: 0,
                flags: DIDOI_FFACTUATOR | DIDOI_ASPECTVELOCITY,
                name: "Y Axis".to_string(),
                ff_max_force: 10_000,
                ff_force_resolution: 256,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_Z_AXIS,
                ofs: DIJOFS_Z,
                obj_type: 0,
                flags: DIDOI_ASPECTACCEL,
                name: "Z Axis".to_string(),
                ff_max_force: 0,
                ff_force_resolution: 0,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_RX_AXIS,
                ofs: DIJOFS_RX,
                obj_type: 0,
                flags: DIDOI_ASPECTFORCE,
                name: "X Rotation".to_string(),
                ff_max_force: 0,
                ff_force_resolution: 0,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_RY_AXIS,
                ofs: DIJOFS_RY,
                obj_type: 0,
                flags: 0,
                name: "Y Rotation".to_string(),
                ff_max_force: 0,
                ff_force_resolution: 0,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_RZ_AXIS,
                ofs: DIJOFS_RZ,
                obj_type: 0,
                flags: 0,
                name: "Z Rotation".to_string(),
                ff_max_force: 0,
                ff_force_resolution: 0,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_SLIDER,
                ofs: di_jofs_slider(0),
                obj_type: 0,
                flags: 0,
                name: "Slider 0".to_string(),
                ff_max_force: 0,
                ff_force_resolution: 0,
            },
            DiDeviceObjectInstance {
                guid_type: GUID_SLIDER,
                ofs: di_jofs_slider(1),
                obj_type: 0,
                flags: 0,
                name: "Slider 1".to_string(),
                ff_max_force: 0,
                ff_force_resolution: 0,
            },
        ];
        for p in 0..JOY_NUM_POVS as u32 {
            objects.push(DiDeviceObjectInstance {
                guid_type: GUID_POV,
                ofs: di_jofs_pov(p),
                obj_type: 0,
                flags: 0,
                name: format!("Hat Switch {p}"),
                ff_max_force: 0,
                ff_force_resolution: 0,
            });
        }
        for b in 0..32_u32 {
            objects.push(DiDeviceObjectInstance {
                guid_type: GUID_BUTTON,
                ofs: di_jofs_button(b),
                obj_type: 0,
                flags: 0,
                name: format!("Button {b}"),
                ff_max_force: 0,
                ff_force_resolution: 0,
            });
        }

        let supported_effects = all_standard_effect_infos();

        Self {
            instance: DiDeviceInstance {
                guid_instance: guid,
                guid_product: guid,
                dev_type,
                instance_name: name.to_string(),
                product_name: format!("{name} Product"),
            },
            caps: DiDevCaps {
                flags: DIDC_FORCEFEEDBACK,
                dev_type,
                axes: JOY_NUM_AXES as u32,
                buttons: 32,
                povs: JOY_NUM_POVS as u32,
            },
            objects,
            supported_effects,
            file_effects: HashMap::new(),
            state: DiJoyState2::default(),
            ff_state: DIGFFS_ACTUATORSON | DIGFFS_POWERON | DIGFFS_STOPPED,
            fixed_ranges: HashMap::new(),
        }
    }
}

/// Builds a full table of all 11 standard DirectInput 7 force-feedback effect infos.
pub fn all_standard_effect_infos() -> Vec<DiEffectInfo> {
    let entries = [
        (GUID_CONSTANT_FORCE, "ConstantForce", 0),
        (GUID_RAMP_FORCE, "RampForce", 0),
        (GUID_SQUARE, "Square", 0),
        (GUID_SINE, "Sine", 0),
        (GUID_TRIANGLE, "Triangle", 0),
        (GUID_SAWTOOTH_UP, "SawtoothUp", 0),
        (GUID_SAWTOOTH_DOWN, "SawtoothDown", 0),
        (
            GUID_SPRING,
            "Spring",
            DIEFT_DEADBAND
                | DIEFT_SATURATION
                | DIEFT_POSNEGSATURATION
                | DIEFT_POSNEGCOEFFICIENTS,
        ),
        (
            GUID_DAMPER,
            "Damper",
            DIEFT_DEADBAND | DIEFT_SATURATION | DIEFT_POSNEGCOEFFICIENTS,
        ),
        (GUID_INERTIA, "Inertia", DIEFT_DEADBAND),
        (GUID_FRICTION, "Friction", DIEFT_SATURATION),
    ];
    entries
        .iter()
        .map(|&(guid, name, eff_type)| DiEffectInfo {
            guid,
            eff_type,
            static_params: DIEP_ALL_PARAMS,
            dynamic_params: DIEP_ALL_PARAMS,
            name: name.to_string(),
        })
        .collect()
}

/// Runtime state of a mock DirectInput effect instance.
#[derive(Debug, Clone)]
pub struct MockEffectState {
    pub device_index: usize,
    pub guid: DiGuid,
    pub params: DiEffectParams,
    pub downloaded: bool,
    pub playing: bool,
    pub emulated: bool,
    pub iterations: u32,
    pub solo: bool,
    pub last_set_params_flags: u32,
    pub released: bool,
}

#[derive(Debug, Clone)]
struct MockDeviceInstanceState {
    spec_index: usize,
    acquired: bool,
    coop_level: u32,
    ranges: HashMap<u32, (i32, i32)>,
    dword_props: HashMap<(DiDwordProp, DiPropHow, u32), u32>,
    released: bool,
}

/// Programmable mock implementation of [`DirectInputBackend`] for deterministic testing.
#[derive(Debug, Default)]
pub struct MockDirectInputBackend {
    pub devices: Vec<MockDeviceSpec>,
    next_id: u64,
    di_refs: HashMap<u64, u32>,
    open_devices: HashMap<u64, MockDeviceInstanceState>,
    pub effects: HashMap<u64, MockEffectState>,
    pub control_panel_calls: u32,
    pub device_control_panel_calls: u32,
    pub ff_commands: Vec<u32>,

    // Fault-injection knobs
    pub fail_create_di: bool,
    pub fail_create_device: bool,
    pub fail_set_coop_level: bool,
    pub fail_set_data_format: bool,
    pub fail_poll: bool,
    pub fail_acquire: bool,
    pub fail_get_state: bool,
    pub fail_set_calibration_mode: bool,
    pub fail_create_effect: bool,
    pub fail_effect_download_at: Option<usize>,
    pub fail_effect_start_at: Option<usize>,
    download_counter: usize,
    start_counter: usize,
}

impl MockDirectInputBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_device(&mut self, spec: MockDeviceSpec) -> usize {
        let idx = self.devices.len();
        self.devices.push(spec);
        idx
    }

    pub fn di_ref_count(&self, di: DiHandle) -> u32 {
        self.di_refs.get(&di.0).copied().unwrap_or(0)
    }

    pub fn open_device_count(&self) -> usize {
        self.open_devices.values().filter(|d| !d.released).count()
    }

    pub fn acquired_device_count(&self) -> usize {
        self.open_devices
            .values()
            .filter(|d| !d.released && d.acquired)
            .count()
    }

    pub fn last_coop_level(&self) -> Option<u32> {
        self.open_devices
            .iter()
            .filter(|(_, d)| !d.released && d.coop_level != 0)
            .max_by_key(|(&id, _)| id)
            .map(|(_, d)| d.coop_level)
    }

    pub fn live_effect_count(&self) -> usize {
        self.effects.values().filter(|e| !e.released).count()
    }

    pub fn reset_effect_fault_counters(&mut self) {
        self.download_counter = 0;
        self.start_counter = 0;
    }

    fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
}

impl DirectInputBackend for MockDirectInputBackend {
    fn direct_input_create_ex(
        &mut self,
        _hinstance: usize,
        version: u32,
    ) -> Result<DiHandle, DiError> {
        if self.fail_create_di || version != DIRECTINPUT_VERSION {
            return Err(DiError::Failed);
        }
        let id = self.alloc_id();
        self.di_refs.insert(id, 1);
        Ok(DiHandle(id))
    }

    fn direct_input_add_ref(&mut self, di: DiHandle) {
        *self.di_refs.entry(di.0).or_insert(0) += 1;
    }

    fn direct_input_release(&mut self, di: DiHandle) {
        if let Some(rc) = self.di_refs.get_mut(&di.0) {
            *rc = rc.saturating_sub(1);
        }
    }

    fn enum_devices(&mut self, _di: DiHandle, _dev_type: u32, _flags: u32) -> Vec<DiDeviceInstance> {
        self.devices.iter().map(|d| d.instance.clone()).collect()
    }

    fn run_control_panel(&mut self, _di: DiHandle, _hwnd: usize, _flags: u32) -> bool {
        self.control_panel_calls += 1;
        true
    }

    fn create_device_ex(
        &mut self,
        _di: DiHandle,
        guid_instance: DiGuid,
    ) -> Result<DiDeviceHandle, DiError> {
        if self.fail_create_device {
            return Err(DiError::Failed);
        }
        let spec_index = self
            .devices
            .iter()
            .position(|d| d.instance.guid_instance == guid_instance)
            .ok_or(DiError::NotFound)?;
        let id = self.alloc_id();
        let mut ranges = HashMap::new();
        for (&ofs, &rng) in &self.devices[spec_index].fixed_ranges {
            ranges.insert(ofs, rng);
        }
        self.open_devices.insert(
            id,
            MockDeviceInstanceState {
                spec_index,
                acquired: false,
                coop_level: 0,
                ranges,
                dword_props: HashMap::new(),
                released: false,
            },
        );
        Ok(DiDeviceHandle(id))
    }

    fn device_release(&mut self, device: DiDeviceHandle) {
        if let Some(dev) = self.open_devices.get_mut(&device.0) {
            dev.released = true;
        }
    }

    fn device_set_data_format_joystick2(&mut self, device: DiDeviceHandle) -> bool {
        !self.fail_set_data_format && self.open_devices.contains_key(&device.0)
    }

    fn device_set_cooperative_level(
        &mut self,
        device: DiDeviceHandle,
        _hwnd: usize,
        flags: u32,
    ) -> bool {
        if self.fail_set_coop_level {
            return false;
        }
        let Some(dev) = self.open_devices.get_mut(&device.0) else {
            return false;
        };
        dev.coop_level = flags;
        true
    }

    fn device_enum_objects(
        &mut self,
        device: DiDeviceHandle,
        _flags: u32,
    ) -> Vec<DiDeviceObjectInstance> {
        let Some(dev) = self.open_devices.get(&device.0) else {
            return Vec::new();
        };
        self.devices
            .get(dev.spec_index)
            .map(|spec| spec.objects.clone())
            .unwrap_or_default()
    }

    fn device_get_capabilities(&mut self, device: DiDeviceHandle) -> Option<DiDevCaps> {
        let dev = self.open_devices.get(&device.0)?;
        self.devices.get(dev.spec_index).map(|spec| spec.caps)
    }

    fn device_set_range(
        &mut self,
        device: DiDeviceHandle,
        obj_offset: u32,
        min: i32,
        max: i32,
    ) -> bool {
        let Some(dev) = self.open_devices.get_mut(&device.0) else {
            return false;
        };
        if self
            .devices
            .get(dev.spec_index)
            .is_some_and(|spec| spec.fixed_ranges.contains_key(&obj_offset))
        {
            return false;
        }
        dev.ranges.insert(obj_offset, (min, max));
        true
    }

    fn device_get_range(&mut self, device: DiDeviceHandle, obj_offset: u32) -> Option<(i32, i32)> {
        let dev = self.open_devices.get(&device.0)?;
        dev.ranges
            .get(&obj_offset)
            .copied()
            .or(Some((-AXIS_RANGE, AXIS_RANGE)))
    }

    fn device_set_dword_property(
        &mut self,
        device: DiDeviceHandle,
        prop: DiDwordProp,
        how: DiPropHow,
        obj_offset: u32,
        value: u32,
    ) -> bool {
        if prop == DiDwordProp::CalibrationMode && self.fail_set_calibration_mode {
            return false;
        }
        let Some(dev) = self.open_devices.get_mut(&device.0) else {
            return false;
        };
        dev.dword_props.insert((prop, how, obj_offset), value);
        true
    }

    fn device_get_dword_property(
        &mut self,
        device: DiDeviceHandle,
        prop: DiDwordProp,
        how: DiPropHow,
        obj_offset: u32,
    ) -> Option<u32> {
        let dev = self.open_devices.get(&device.0)?;
        dev.dword_props
            .get(&(prop, how, obj_offset))
            .copied()
            .or_else(|| dev.dword_props.get(&(prop, DiPropHow::Device, 0)).copied())
    }

    fn device_acquire(&mut self, device: DiDeviceHandle) -> bool {
        if self.fail_acquire {
            return false;
        }
        let Some(dev) = self.open_devices.get_mut(&device.0) else {
            return false;
        };
        dev.acquired = true;
        true
    }

    fn device_unacquire(&mut self, device: DiDeviceHandle) -> bool {
        let Some(dev) = self.open_devices.get_mut(&device.0) else {
            return false;
        };
        dev.acquired = false;
        true
    }

    fn device_poll(&mut self, device: DiDeviceHandle) -> bool {
        !self.fail_poll && self.open_devices.contains_key(&device.0)
    }

    fn device_get_state(&mut self, device: DiDeviceHandle) -> Option<DiJoyState2> {
        if self.fail_get_state {
            return None;
        }
        let dev = self.open_devices.get(&device.0)?;
        self.devices.get(dev.spec_index).map(|spec| spec.state)
    }

    fn device_run_control_panel(
        &mut self,
        device: DiDeviceHandle,
        _hwnd: usize,
        _flags: u32,
    ) -> bool {
        if !self.open_devices.contains_key(&device.0) {
            return false;
        }
        self.device_control_panel_calls += 1;
        true
    }

    fn device_enum_effects(
        &mut self,
        device: DiDeviceHandle,
        _effect_type_filter: u32,
    ) -> Vec<DiEffectInfo> {
        let Some(dev) = self.open_devices.get(&device.0) else {
            return Vec::new();
        };
        self.devices
            .get(dev.spec_index)
            .map(|spec| spec.supported_effects.clone())
            .unwrap_or_default()
    }

    fn device_enum_effects_in_file(
        &mut self,
        device: DiDeviceHandle,
        file_name: &str,
        _flags: u32,
    ) -> Result<Vec<DiFileEffect>, DiError> {
        let dev = self.open_devices.get(&device.0).ok_or(DiError::NotFound)?;
        let spec = self.devices.get(dev.spec_index).ok_or(DiError::NotFound)?;
        spec.file_effects
            .get(file_name)
            .cloned()
            .ok_or(DiError::NotFound)
    }

    fn device_get_ff_state(&mut self, device: DiDeviceHandle) -> Option<u32> {
        let dev = self.open_devices.get(&device.0)?;
        self.devices.get(dev.spec_index).map(|spec| spec.ff_state)
    }

    fn device_send_ff_command(&mut self, device: DiDeviceHandle, flags: u32) -> bool {
        let Some(dev) = self.open_devices.get(&device.0) else {
            return false;
        };
        let spec_index = dev.spec_index;
        self.ff_commands.push(flags);
        if let Some(spec) = self.devices.get_mut(spec_index) {
            match flags {
                DISFFC_SETACTUATORSOFF => {
                    spec.ff_state &= !DIGFFS_ACTUATORSON;
                    spec.ff_state |= DIGFFS_ACTUATORSOFF;
                }
                DISFFC_SETACTUATORSON => {
                    spec.ff_state &= !DIGFFS_ACTUATORSOFF;
                    spec.ff_state |= DIGFFS_ACTUATORSON;
                }
                DISFFC_PAUSE => {
                    spec.ff_state |= DIGFFS_PAUSED;
                }
                DISFFC_CONTINUE => {
                    spec.ff_state &= !DIGFFS_PAUSED;
                }
                DISFFC_STOPALL | DISFFC_RESET => {
                    spec.ff_state |= DIGFFS_STOPPED;
                    for eff in self.effects.values_mut() {
                        if eff.device_index == spec_index {
                            eff.playing = false;
                        }
                    }
                }
                _ => {}
            }
        }
        true
    }

    fn device_create_effect(
        &mut self,
        device: DiDeviceHandle,
        guid: DiGuid,
        params: &DiEffectParams,
    ) -> Result<DiEffectHandle, DiError> {
        if self.fail_create_effect {
            return Err(DiError::Failed);
        }
        let spec_index = self
            .open_devices
            .get(&device.0)
            .ok_or(DiError::NotFound)?
            .spec_index;
        let id = self.alloc_id();
        self.effects.insert(
            id,
            MockEffectState {
                device_index: spec_index,
                guid,
                params: params.clone(),
                downloaded: false,
                playing: false,
                emulated: false,
                iterations: 0,
                solo: false,
                last_set_params_flags: 0,
                released: false,
            },
        );
        Ok(DiEffectHandle(id))
    }

    fn effect_release(&mut self, effect: DiEffectHandle) {
        if let Some(eff) = self.effects.get_mut(&effect.0) {
            eff.playing = false;
            eff.downloaded = false;
            eff.released = true;
        }
    }

    fn effect_download(&mut self, effect: DiEffectHandle) -> bool {
        let idx = self.download_counter;
        self.download_counter += 1;
        if self.fail_effect_download_at == Some(idx) {
            return false;
        }
        let Some(eff) = self.effects.get_mut(&effect.0) else {
            return false;
        };
        eff.downloaded = true;
        true
    }

    fn effect_unload(&mut self, effect: DiEffectHandle) -> bool {
        let Some(eff) = self.effects.get_mut(&effect.0) else {
            return false;
        };
        eff.downloaded = false;
        eff.playing = false;
        true
    }

    fn effect_start(&mut self, effect: DiEffectHandle, iterations: u32, flags: u32) -> bool {
        let idx = self.start_counter;
        self.start_counter += 1;
        if self.fail_effect_start_at == Some(idx) {
            return false;
        }
        let Some(eff) = self.effects.get_mut(&effect.0) else {
            return false;
        };
        eff.downloaded = true;
        eff.playing = true;
        eff.iterations = iterations;
        eff.solo = (flags & DIES_SOLO) != 0;
        true
    }

    fn effect_stop(&mut self, effect: DiEffectHandle) -> bool {
        let Some(eff) = self.effects.get_mut(&effect.0) else {
            return false;
        };
        eff.playing = false;
        true
    }

    fn effect_set_parameters(
        &mut self,
        effect: DiEffectHandle,
        params: &DiEffectParams,
        flags: u32,
    ) -> bool {
        let Some(eff) = self.effects.get_mut(&effect.0) else {
            return false;
        };
        eff.params = params.clone();
        eff.last_set_params_flags = flags;
        true
    }

    fn effect_get_status(&mut self, effect: DiEffectHandle) -> Option<u32> {
        let eff = self.effects.get(&effect.0)?;
        let mut status = 0_u32;
        if eff.playing {
            status |= DIEGES_PLAYING;
        }
        if eff.emulated {
            status |= DIEGES_EMULATED;
        }
        Some(status)
    }
}

// ============================================================================
// 8. `SoftwareJoystickBackend` (Live Host XInput -> IJoy Bridge)
// ============================================================================

/// XInput-compatible raw gamepad snapshot for [`SoftwareJoystickBackend`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SoftwareGamepadInput {
    pub connected: bool,
    pub left_stick_x: i16,
    pub left_stick_y: i16,
    pub right_stick_x: i16,
    pub right_stick_y: i16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    /// XInput button bitmask (`DPAD_UP=0x0001..=Y=0x8000`).
    pub buttons: u16,
}

/// Software DirectInput 7 backend that bridges live XInput gamepad snapshots
/// straight through [`JoyBase`] / [`JoyDevice`] / [`FfEffect`] and synthesizes
/// `(left_motor, right_motor)` rumble outputs from active force-feedback effects.
#[derive(Debug)]
pub struct SoftwareJoystickBackend {
    inner: MockDirectInputBackend,
    connected_slots: Vec<bool>,
}

impl SoftwareJoystickBackend {
    /// Creates a software backend with `slot_count` virtual XInput gamepad devices.
    pub fn new(slot_count: usize) -> Self {
        let mut inner = MockDirectInputBackend::new();
        let slots = slot_count.max(1);
        for slot in 0..slots {
            let name = format!("XInput Gamepad {}", slot + 1);
            let spec = MockDeviceSpec::standard_ff_joystick(
                0x5849_0000 + slot as u32,
                &name,
                DIDEVTYPEJOYSTICK_GAMEPAD,
            );
            inner.add_device(spec);
        }
        Self {
            inner,
            connected_slots: vec![true; slots],
        }
    }

    /// Feeds a raw XInput snapshot into virtual controller `slot`.
    pub fn feed_xinput_snapshot(&mut self, slot: usize, input: SoftwareGamepadInput) {
        if let Some(conn) = self.connected_slots.get_mut(slot) {
            *conn = input.connected;
        }
        let Some(spec) = self.inner.devices.get_mut(slot) else {
            return;
        };
        if !input.connected {
            spec.state = DiJoyState2::default();
            return;
        }

        let mut st = DiJoyState2 {
            x: Self::scale_i16_to_axis(input.left_stick_x),
            y: Self::scale_i16_to_axis(input.left_stick_y.saturating_neg()),
            z: Self::scale_triggers_to_z(input.left_trigger, input.right_trigger),
            rx: Self::scale_i16_to_axis(input.right_stick_x),
            ry: Self::scale_i16_to_axis(input.right_stick_y.saturating_neg()),
            rz: 0,
            slider: [
                Self::scale_u8_to_axis(input.left_trigger),
                Self::scale_u8_to_axis(input.right_trigger),
            ],
            pov: [DI_POV_CENTERED; JOY_NUM_POVS],
            buttons: [0; JOY_NUM_BUTTONS],
        };

        st.pov[0] = Self::dpad_bits_to_pov(input.buttons & 0x000F);

        // Map all 16 XInput button bits into DirectInput rgbButtons[0..16].
        for (bit, slot_btn) in st.buttons.iter_mut().take(16).enumerate() {
            if (input.buttons & (1_u16 << bit)) != 0 {
                *slot_btn = 0x80;
            }
        }
        spec.state = st;
    }

    /// Directly injects a `DiJoyState2` snapshot into `slot`.
    pub fn set_raw_state(&mut self, slot: usize, state: DiJoyState2) {
        if let Some(spec) = self.inner.devices.get_mut(slot) {
            spec.state = state;
        }
    }

    /// Synthesizes `(left_low_freq, right_high_freq)` rumble motor intensities in
    /// `0.0..=1.0` from all currently playing `FfEffect`s on `slot`.
    pub fn compute_rumble_motors(&self, slot: usize) -> (f32, f32) {
        let Some(spec) = self.inner.devices.get(slot) else {
            return (0.0, 0.0);
        };
        if (spec.ff_state & DIGFFS_ACTUATORSOFF) != 0 || (spec.ff_state & DIGFFS_PAUSED) != 0 {
            return (0.0, 0.0);
        }

        let dev_gain = self
            .inner
            .open_devices
            .values()
            .find(|d| !d.released && d.spec_index == slot)
            .and_then(|d| {
                d.dword_props
                    .get(&(DiDwordProp::FfGain, DiPropHow::Device, 0))
                    .copied()
            })
            .unwrap_or(DI_FFNOMINALMAX) as f32
            / 10_000.0;

        let mut left = 0.0_f32;
        let mut right = 0.0_f32;
        for eff in self.inner.effects.values() {
            if eff.released || !eff.playing || eff.device_index != slot {
                continue;
            }
            let eff_gain = (eff.params.gain as f32 / 10_000.0).clamp(0.0, 1.0);
            let scale = (eff_gain * dev_gain).clamp(0.0, 1.0);
            let (l, r) = match eff.params.type_specific {
                DiTypeSpecificParams::ConstantForce(cf) => {
                    let mag = (cf.magnitude.abs() as f32 / 10_000.0).clamp(0.0, 1.0);
                    (mag, mag * 0.5)
                }
                DiTypeSpecificParams::RampForce(rf) => {
                    let mag = (rf.start.abs().max(rf.end.abs()) as f32 / 10_000.0).clamp(0.0, 1.0);
                    (mag, mag)
                }
                DiTypeSpecificParams::Periodic(p) => {
                    let mag = (p.magnitude as f32 / 10_000.0).clamp(0.0, 1.0);
                    (mag * 0.6, mag)
                }
                DiTypeSpecificParams::Condition(c) => {
                    let mag = (c[0]
                        .positive_coefficient
                        .abs()
                        .max(c[0].negative_coefficient.abs()) as f32
                        / 10_000.0)
                        .clamp(0.0, 1.0);
                    (mag, mag * 0.4)
                }
                DiTypeSpecificParams::None => (0.0, 0.0),
            };
            left = (left + l * scale).clamp(0.0, 1.0);
            right = (right + r * scale).clamp(0.0, 1.0);
        }
        (left, right)
    }

    fn scale_i16_to_axis(raw: i16) -> i32 {
        let v = i32::from(raw);
        let scaled = (v * AXIS_RANGE) / 32_767;
        scaled.clamp(-AXIS_RANGE, AXIS_RANGE)
    }

    fn scale_u8_to_axis(raw: u8) -> i32 {
        let v = i32::from(raw);
        ((v * (AXIS_RANGE * 2)) / 255) - AXIS_RANGE
    }

    fn scale_triggers_to_z(left: u8, right: u8) -> i32 {
        let diff = i32::from(left) - i32::from(right);
        (diff * AXIS_RANGE) / 255
    }

    fn dpad_bits_to_pov(dpad: u16) -> u32 {
        let up = (dpad & 0x0001) != 0;
        let down = (dpad & 0x0002) != 0;
        let left = (dpad & 0x0004) != 0;
        let right = (dpad & 0x0008) != 0;
        match (up, down, left, right) {
            (true, false, false, false) => 0,
            (true, false, false, true) => 4_500,
            (false, false, false, true) => 9_000,
            (false, true, false, true) => 13_500,
            (false, true, false, false) => 18_000,
            (false, true, true, false) => 22_500,
            (false, false, true, false) => 27_000,
            (true, false, true, false) => 31_500,
            _ => DI_POV_CENTERED,
        }
    }
}

impl Default for SoftwareJoystickBackend {
    fn default() -> Self {
        Self::new(1)
    }
}

impl DirectInputBackend for SoftwareJoystickBackend {
    fn direct_input_create_ex(
        &mut self,
        hinstance: usize,
        version: u32,
    ) -> Result<DiHandle, DiError> {
        self.inner.direct_input_create_ex(hinstance, version)
    }

    fn direct_input_add_ref(&mut self, di: DiHandle) {
        self.inner.direct_input_add_ref(di);
    }

    fn direct_input_release(&mut self, di: DiHandle) {
        self.inner.direct_input_release(di);
    }

    fn enum_devices(&mut self, di: DiHandle, dev_type: u32, flags: u32) -> Vec<DiDeviceInstance> {
        self.inner.enum_devices(di, dev_type, flags)
    }

    fn run_control_panel(&mut self, di: DiHandle, hwnd: usize, flags: u32) -> bool {
        self.inner.run_control_panel(di, hwnd, flags)
    }

    fn create_device_ex(
        &mut self,
        di: DiHandle,
        guid_instance: DiGuid,
    ) -> Result<DiDeviceHandle, DiError> {
        self.inner.create_device_ex(di, guid_instance)
    }

    fn device_release(&mut self, device: DiDeviceHandle) {
        self.inner.device_release(device);
    }

    fn device_set_data_format_joystick2(&mut self, device: DiDeviceHandle) -> bool {
        self.inner.device_set_data_format_joystick2(device)
    }

    fn device_set_cooperative_level(
        &mut self,
        device: DiDeviceHandle,
        hwnd: usize,
        flags: u32,
    ) -> bool {
        self.inner
            .device_set_cooperative_level(device, hwnd, flags)
    }

    fn device_enum_objects(
        &mut self,
        device: DiDeviceHandle,
        flags: u32,
    ) -> Vec<DiDeviceObjectInstance> {
        self.inner.device_enum_objects(device, flags)
    }

    fn device_get_capabilities(&mut self, device: DiDeviceHandle) -> Option<DiDevCaps> {
        self.inner.device_get_capabilities(device)
    }

    fn device_set_range(
        &mut self,
        device: DiDeviceHandle,
        obj_offset: u32,
        min: i32,
        max: i32,
    ) -> bool {
        self.inner.device_set_range(device, obj_offset, min, max)
    }

    fn device_get_range(&mut self, device: DiDeviceHandle, obj_offset: u32) -> Option<(i32, i32)> {
        self.inner.device_get_range(device, obj_offset)
    }

    fn device_set_dword_property(
        &mut self,
        device: DiDeviceHandle,
        prop: DiDwordProp,
        how: DiPropHow,
        obj_offset: u32,
        value: u32,
    ) -> bool {
        self.inner
            .device_set_dword_property(device, prop, how, obj_offset, value)
    }

    fn device_get_dword_property(
        &mut self,
        device: DiDeviceHandle,
        prop: DiDwordProp,
        how: DiPropHow,
        obj_offset: u32,
    ) -> Option<u32> {
        self.inner
            .device_get_dword_property(device, prop, how, obj_offset)
    }

    fn device_acquire(&mut self, device: DiDeviceHandle) -> bool {
        self.inner.device_acquire(device)
    }

    fn device_unacquire(&mut self, device: DiDeviceHandle) -> bool {
        self.inner.device_unacquire(device)
    }

    fn device_poll(&mut self, device: DiDeviceHandle) -> bool {
        let slot_connected = self
            .inner
            .open_devices
            .get(&device.0)
            .and_then(|d| self.connected_slots.get(d.spec_index).copied())
            .unwrap_or(false);
        slot_connected && self.inner.device_poll(device)
    }

    fn device_get_state(&mut self, device: DiDeviceHandle) -> Option<DiJoyState2> {
        self.inner.device_get_state(device)
    }

    fn device_run_control_panel(
        &mut self,
        device: DiDeviceHandle,
        hwnd: usize,
        flags: u32,
    ) -> bool {
        self.inner.device_run_control_panel(device, hwnd, flags)
    }

    fn device_enum_effects(
        &mut self,
        device: DiDeviceHandle,
        effect_type_filter: u32,
    ) -> Vec<DiEffectInfo> {
        self.inner.device_enum_effects(device, effect_type_filter)
    }

    fn device_enum_effects_in_file(
        &mut self,
        device: DiDeviceHandle,
        file_name: &str,
        flags: u32,
    ) -> Result<Vec<DiFileEffect>, DiError> {
        self.inner
            .device_enum_effects_in_file(device, file_name, flags)
    }

    fn device_get_ff_state(&mut self, device: DiDeviceHandle) -> Option<u32> {
        self.inner.device_get_ff_state(device)
    }

    fn device_send_ff_command(&mut self, device: DiDeviceHandle, flags: u32) -> bool {
        self.inner.device_send_ff_command(device, flags)
    }

    fn device_create_effect(
        &mut self,
        device: DiDeviceHandle,
        guid: DiGuid,
        params: &DiEffectParams,
    ) -> Result<DiEffectHandle, DiError> {
        self.inner.device_create_effect(device, guid, params)
    }

    fn effect_release(&mut self, effect: DiEffectHandle) {
        self.inner.effect_release(effect);
    }

    fn effect_download(&mut self, effect: DiEffectHandle) -> bool {
        self.inner.effect_download(effect)
    }

    fn effect_unload(&mut self, effect: DiEffectHandle) -> bool {
        self.inner.effect_unload(effect)
    }

    fn effect_start(&mut self, effect: DiEffectHandle, iterations: u32, flags: u32) -> bool {
        self.inner.effect_start(effect, iterations, flags)
    }

    fn effect_stop(&mut self, effect: DiEffectHandle) -> bool {
        self.inner.effect_stop(effect)
    }

    fn effect_set_parameters(
        &mut self,
        effect: DiEffectHandle,
        params: &DiEffectParams,
        flags: u32,
    ) -> bool {
        self.inner.effect_set_parameters(effect, params, flags)
    }

    fn effect_get_status(&mut self, effect: DiEffectHandle) -> Option<u32> {
        self.inner.effect_get_status(effect)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    fn make_single_ff_setup() -> (
        Arc<Mutex<MockDirectInputBackend>>,
        Arc<Mutex<LeakDetector>>,
        JoyBase,
    ) {
        let mut mock = MockDirectInputBackend::new();
        mock.add_device(MockDeviceSpec::standard_ff_joystick(
            0x1111,
            "SideWinder Wheel",
            DIDEVTYPEJOYSTICK_WHEEL,
        ));
        let backend = Arc::new(Mutex::new(mock));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let base = create_joy_base(
            Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>,
            Arc::clone(&leaks),
            0x1000,
            0x2000,
            None,
            JOY_BASE_LEAK_REPORT,
        )
        .expect("CreateJoyBase should succeed with one attached device");
        (backend, leaks, base)
    }

    #[test]
    fn offset_helpers_match_dijoystate2_layout() {
        assert_eq!(axis_offset(JOY_X), Some(0));
        assert_eq!(axis_offset(JOY_Y), Some(4));
        assert_eq!(axis_offset(JOY_Z), Some(8));
        assert_eq!(axis_offset(JOY_RX), Some(12));
        assert_eq!(axis_offset(JOY_RY), Some(16));
        assert_eq!(axis_offset(JOY_RZ), Some(20));
        assert_eq!(axis_offset(JOY_SLIDER0), Some(24));
        assert_eq!(axis_offset(JOY_SLIDER1), Some(28));
        assert_eq!(axis_offset(-1), None);
        assert_eq!(axis_offset(8), None);

        assert_eq!(pov_offset(0), Some(32));
        assert_eq!(pov_offset(1), Some(36));
        assert_eq!(pov_offset(2), Some(40));
        assert_eq!(pov_offset(3), Some(44));
        assert_eq!(pov_offset(-1), None);
        assert_eq!(pov_offset(4), None);
    }

    #[test]
    fn create_joy_base_validates_handles_and_attached_devices() {
        let backend = Arc::new(Mutex::new(MockDirectInputBackend::new()));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));

        let di_backend: Arc<Mutex<dyn DirectInputBackend>> =
            Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>;

        // Null HINSTANCE or HWND rejected immediately.
        assert!(create_joy_base(Arc::clone(&di_backend), Arc::clone(&leaks), 0, 1, None, 0).is_none());
        assert!(create_joy_base(Arc::clone(&di_backend), Arc::clone(&leaks), 1, 0, None, 0).is_none());

        // Zero attached devices causes EnumDevices to return false and clean up with 0 leaks.
        assert!(create_joy_base(
            di_backend,
            Arc::clone(&leaks),
            0x100,
            0x200,
            None,
            JOY_BASE_LEAK_REPORT,
        )
        .is_none());
        assert!(!lock_or_recover(&leaks).has_leaks());
        assert!(lock_or_recover(&leaks).report().is_none());
    }

    #[test]
    fn create_joy_base_shared_direct_input_addref_and_release() {
        let mut mock = MockDirectInputBackend::new();
        mock.add_device(MockDeviceSpec::standard_ff_joystick(
            0x2222,
            "FlightStick Pro",
            DIDEVTYPEJOYSTICK_FLIGHTSTICK,
        ));
        let shared_di = mock
            .direct_input_create_ex(0x10, DIRECTINPUT_VERSION)
            .expect("create shared DI");
        assert_eq!(mock.di_ref_count(shared_di), 1);

        let backend = Arc::new(Mutex::new(mock));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let base = create_joy_base(
            Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>,
            Arc::clone(&leaks),
            0x10,
            0x20,
            Some(shared_di),
            JOY_BASE_LEAK_REPORT,
        )
        .expect("CreateJoyBase with shared DI");

        assert_eq!(base.get_direct_input(), Some(shared_di));
        assert_eq!(base.hinstance(), 0x10);
        assert_eq!(lock_or_recover(&backend).di_ref_count(shared_di), 2);
        assert!(base.run_control_panel());
        assert_eq!(lock_or_recover(&backend).control_panel_calls, 1);

        assert_eq!(base.release(), 0);
        assert_eq!(lock_or_recover(&backend).di_ref_count(shared_di), 1);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn enumeration_info_struct_axis_button_pov_names() {
        let mut mock = MockDirectInputBackend::new();
        mock.add_device(MockDeviceSpec::standard_ff_joystick(
            0x101,
            "Racing Wheel",
            DIDEVTYPEJOYSTICK_WHEEL,
        ));
        mock.add_device(MockDeviceSpec::standard_ff_joystick(
            0x102,
            "Gamepad Pad",
            DIDEVTYPEJOYSTICK_GAMEPAD,
        ));
        let backend = Arc::new(Mutex::new(mock));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let base = create_joy_base(
            Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>,
            Arc::clone(&leaks),
            1,
            2,
            None,
            JOY_BASE_LEAK_REPORT,
        )
        .expect("base");

        assert_eq!(base.get_device_count(), 2);
        let info0 = base.get_info_struct(0).expect("dev 0 info");
        assert_eq!(info0.name, "Racing Wheel");
        assert_eq!(info0.product, "Racing Wheel Product");
        assert_eq!(info0.axis_count, 8);
        assert_eq!(info0.buttons_count, 32);
        assert_eq!(info0.povs_count, 4);
        assert!(info0.force_feedback);
        assert_eq!(info0.joy_type, JOY_TYPE_WHEEL);

        let info1 = base.get_info_struct(1).expect("dev 1 info");
        assert_eq!(info1.joy_type, JOY_TYPE_GAMEPAD);
        assert!(base.get_info_struct(-1).is_none());
        assert!(base.get_info_struct(2).is_none());

        assert_eq!(base.get_axis_name(0, JOY_X).as_deref(), Some("X Axis"));
        assert_eq!(
            base.get_axis_name(0, JOY_SLIDER1).as_deref(),
            Some("Slider 1")
        );
        assert_eq!(base.get_axis_name(0, 99), None);

        let x_info = base.get_axis_info(0, JOY_X).expect("x axis info");
        assert_eq!(x_info.name, "X Axis");
        assert!(x_info.ff_actuator);
        assert_eq!(x_info.ff_max_force, 10_000);
        assert_eq!(x_info.ff_force_resolution, 256);
        assert_eq!(x_info.aspect, JOY_ASPECT_POSITION);

        let y_info = base.get_axis_info(0, JOY_Y).expect("y axis info");
        assert_eq!(y_info.aspect, JOY_ASPECT_VELOCITY);
        let z_info = base.get_axis_info(0, JOY_Z).expect("z axis info");
        assert!(!z_info.ff_actuator);
        assert_eq!(z_info.aspect, JOY_ASPECT_ACCELERATION);
        let rx_info = base.get_axis_info(0, JOY_RX).expect("rx axis info");
        assert_eq!(rx_info.aspect, JOY_ASPECT_FORCE);

        assert_eq!(base.get_button_name(0, 0).as_deref(), Some("Button 0"));
        assert_eq!(base.get_button_name(0, 31).as_deref(), Some("Button 31"));
        assert_eq!(base.get_button_name(0, 32), None);
        assert_eq!(base.get_button_name(0, -1), None);

        assert_eq!(base.get_pov_name(0, 0).as_deref(), Some("Hat Switch 0"));
        assert_eq!(base.get_pov_name(0, 3).as_deref(), Some("Hat Switch 3"));
        assert_eq!(base.get_pov_name(0, 4), None);

        // Verify matching JoyDevice metadata accessors too.
        let joy = base.create_joy(0, 0).expect("create joy 0");
        assert_eq!(joy.get_info_struct(), info0);
        assert_eq!(joy.get_axis_name(JOY_Y).as_deref(), Some("Y Axis"));
        assert_eq!(joy.get_axis_info(JOY_X), Some(x_info));
        assert_eq!(joy.get_button_name(5).as_deref(), Some("Button 5"));
        assert_eq!(joy.get_pov_name(2).as_deref(), Some("Hat Switch 2"));
        assert!(joy.run_control_panel());
        assert_eq!(lock_or_recover(&backend).device_control_panel_calls, 1);

        // Creating the same device again reuses the cached JoyDevice and AddRefs it.
        let joy_dup = base.create_joy(0, 0).expect("reuse joy 0");
        assert_eq!(joy.id(), joy_dup.id());
        assert_eq!(joy_dup.release(), 1);
        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn axis_scaling_deadzone_saturation_invert_positive_relative_raw() {
        let (backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, JOY_BACKGROUND).expect("create joy");

        // Deadzone & saturation setters validate bounds.
        assert!(!joy.set_dead_zone(-1, 0.1));
        assert!(!joy.set_dead_zone(JOY_X, -0.1));
        assert!(!joy.set_dead_zone(JOY_X, 1.1));
        assert!(joy.set_dead_zone(JOY_X, 0.2));
        assert!(approx_eq(joy.get_dead_zone(JOY_X), 0.2));

        assert!(!joy.set_saturation(JOY_X, 1.5));
        assert!(joy.set_saturation(JOY_X, 0.8));
        assert!(approx_eq(joy.get_saturation(JOY_X), 0.8));

        // DirectInput deadzone/saturation round-trip.
        assert!(joy.set_di_dead_zone(JOY_Y, 0.15));
        assert!(approx_eq(joy.get_di_dead_zone(JOY_Y), 0.15));
        assert!(joy.set_di_saturation(JOY_Y, 0.85));
        assert!(approx_eq(joy.get_di_saturation(JOY_Y), 0.85));

        // Axis modes:
        // X: normal + deadzone 0.2 + saturation 0.8
        // Y: JOY_AXIS_INVERT
        // Z: JOY_AXIS_POSITIVE (0..1)
        // RX: JOY_AXIS_RELATIVE
        // RY: JOY_AXIS_RAW
        assert!(!joy.set_axis_mode(JOY_X, 0x10)); // rejects invalid bits > 0xf
        assert!(joy.set_axis_mode(JOY_Y, JOY_AXIS_INVERT));
        assert!(joy.set_axis_mode(JOY_Z, JOY_AXIS_POSITIVE));
        assert!(joy.set_axis_mode(JOY_RX, JOY_AXIS_RELATIVE));
        assert!(joy.set_axis_mode(JOY_RY, JOY_AXIS_RAW));
        assert_eq!(joy.get_axis_mode(JOY_Y), JOY_AXIS_INVERT);
        assert_eq!(joy.get_axis_mode(JOY_RY), JOY_AXIS_RAW);

        // Tick 1: X inside deadzone (0.15 < 0.2 -> 0.0), Y = +5000 -> -0.5, Z = 0 -> 0.5,
        // RX = +2000 -> +0.2 (relative from 0.0), RY raw = 12345.
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.x = 1_500;
            be.devices[0].state.y = 5_000;
            be.devices[0].state.z = 0;
            be.devices[0].state.rx = 2_000;
            be.devices[0].state.ry = 12_345;
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_X), 0.0));
        assert!(approx_eq(joy.get_axis_state(JOY_Y), -0.5));
        assert!(approx_eq(joy.get_axis_state(JOY_Z), 0.5));
        assert!(approx_eq(joy.get_axis_state(JOY_RX), 0.2));
        assert!(approx_eq(joy.get_axis_state(JOY_RY), 12_345.0));

        // Tick 2: X = +9500 (> sat 0.8 -> clamped to 0.8), Z = -10000 -> 0.0,
        // RX = +5000 (0.5 - 0.2 = +0.3 relative delta).
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.x = 9_500;
            be.devices[0].state.z = -10_000;
            be.devices[0].state.rx = 5_000;
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_X), 0.8));
        assert!(approx_eq(joy.get_axis_state(JOY_Z), 0.0));
        assert!(approx_eq(joy.get_axis_state(JOY_RX), 0.3));

        // Tick 3: X = -9500 -> -0.8, Z = +10000 -> 1.0, RX unchanged (5000 -> delta 0.0).
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.x = -9_500;
            be.devices[0].state.z = 10_000;
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_X), -0.8));
        assert!(approx_eq(joy.get_axis_state(JOY_Z), 1.0));
        assert!(approx_eq(joy.get_axis_state(JOY_RX), 0.0));

        // Switch RY back from RAW to COOKED.
        assert!(joy.set_axis_mode(JOY_RY, 0));
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.ry = -5_000;
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_RY), -0.5));

        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn vc6_slider1_positive_saturation_quirk_and_update_reset() {
        let (backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, 0).expect("create joy");

        assert!(joy.set_saturation(JOY_SLIDER1, 0.7));
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.slider[0] = 2_000; // 0.2
            be.devices[0].state.slider[1] = 9_000; // 0.9 > 0.7 -> VC6 sets slider[0] = 0.7
            be.devices[0].state.buttons[0] = 0x80;
            be.devices[0].state.pov[0] = 9_000; // 90 deg
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_SLIDER0), 0.7));
        assert!(approx_eq(joy.get_axis_state(JOY_SLIDER1), 0.9));

        // Negative slider[1] clamps slider[1] normally.
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.slider[1] = -9_000;
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_SLIDER1), -0.7));

        // Simulate poll + acquire failure:
        // Without JOY_UPDATE_RESET, Update returns false and preserves previous state.
        {
            let mut be = lock_or_recover(&backend);
            be.fail_poll = true;
            be.fail_acquire = true;
        }
        assert!(!joy.update(0));
        assert!(joy.is_button_down(0));

        // With JOY_UPDATE_RESET, Update returns true and resets axes, POVs, and buttons.
        assert!(joy.update(JOY_UPDATE_RESET));
        assert!(!joy.is_button_down(0));
        assert!(approx_eq(joy.get_axis_state(JOY_SLIDER1), 0.0));
        let mut pov_angle = -1.0;
        assert!(!joy.get_pov_state(&mut pov_angle, 0));

        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn buttons_rising_edge_and_pov_radians_and_state_changes() {
        let (backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, 0).expect("create joy");

        // Tick 1: press buttons 0, 5, and 35 (group 1 bit 3); POV 0 = 9000 (PI/2), POV 1 = 18000 (PI).
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.buttons[0] = 0x80;
            be.devices[0].state.buttons[5] = 0x80;
            be.devices[0].state.buttons[35] = 0x80;
            be.devices[0].state.pov[0] = 9_000;
            be.devices[0].state.pov[1] = 18_000;
        }
        assert!(joy.update(0));

        assert!(joy.is_button_down(0));
        assert!(joy.is_button_pressed(0));
        assert!(joy.is_button_down(5));
        assert!(joy.is_button_pressed(5));
        assert!(joy.is_button_down(35));
        assert!(joy.is_button_pressed(35));
        assert!(!joy.is_button_down(1));
        assert!(!joy.is_button_down(-1));
        assert!(!joy.is_button_down(128));
        assert_eq!(joy.get_buttons_state(0), (1 << 0) | (1 << 5));
        assert_eq!(joy.get_buttons_pressed(0), (1 << 0) | (1 << 5));
        assert_eq!(joy.get_buttons_state(1), 1 << 3);
        assert_eq!(joy.get_buttons_pressed(1), 1 << 3);

        let mut angle = 0.0;
        assert!(joy.get_pov_state(&mut angle, 0));
        assert!(approx_eq(angle, IJOY_PI * 0.5));
        assert!(joy.get_pov_changed(&mut angle, 0));

        assert!(joy.get_pov_state(&mut angle, 1));
        assert!(approx_eq(angle, IJOY_PI));
        assert!(joy.get_pov_changed(&mut angle, 1));

        // Tick 2: hold button 0, release button 5, press button 2; hold POV 0 & POV 1 unchanged.
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.buttons[5] = 0;
            be.devices[0].state.buttons[2] = 0x80;
        }
        assert!(joy.update(0));

        assert!(joy.is_button_down(0));
        assert!(!joy.is_button_pressed(0)); // held -> not rising edge
        assert!(!joy.is_button_down(5));
        assert!(!joy.is_button_pressed(5));
        assert!(joy.is_button_down(2));
        assert!(joy.is_button_pressed(2)); // newly pressed -> rising edge
        assert_eq!(joy.get_buttons_pressed(0), 1 << 2);

        // POV 0 held at same angle -> pov_changed[0] clears (VC6 `&&` branch).
        // POV 1 held at same angle -> pov_changed[1] stays true (VC6 `||` branch).
        assert!(joy.get_pov_state(&mut angle, 0));
        assert!(!joy.get_pov_changed(&mut angle, 0));
        assert!(joy.get_pov_changed(&mut angle, 1));

        let full = joy.get_state();
        let changes = joy.get_state_changes();
        assert_eq!(full.buttons[0], (1 << 0) | (1 << 2));
        assert_eq!(changes.buttons[0], 1 << 2);
        assert!(changes.pov_centered[0]); // unchanged POV 0 reported as centered in changes
        assert!(!changes.pov_centered[1]);

        // Tick 3: center POV 0.
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.pov[0] = DI_POV_CENTERED;
        }
        assert!(joy.update(0));
        assert!(!joy.get_pov_state(&mut angle, 0));
        assert!(!joy.get_pov_changed(&mut angle, 0));

        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn ff_device_gain_autocenter_state_and_commands() {
        let (backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, 0).expect("create joy");

        assert!(approx_eq(joy.get_gain(), 1.0));
        assert!(!joy.set_gain(-0.1));
        assert!(!joy.set_gain(1.5));
        assert!(joy.set_gain(0.6));
        assert!(approx_eq(joy.get_gain(), 0.6));
        assert!(joy.set_auto_center(false));
        assert!(joy.set_auto_center(true));

        let ff_state = joy.get_ff_state().expect("ff state");
        assert_ne!(ff_state & JOY_FF_ACTUATORS_ON, 0);
        assert_ne!(ff_state & JOY_FF_POWER_ON, 0);
        assert_ne!(ff_state & JOY_FF_STOPPED, 0);

        assert!(joy.send_ff_command(JOY_FF_SET_ACTUATORS_OFF));
        assert_ne!(joy.get_ff_state().unwrap_or(0) & JOY_FF_ACTUATORS_OFF, 0);
        assert!(joy.send_ff_command(JOY_FF_SET_ACTUATORS_ON));
        assert!(joy.send_ff_command(JOY_FF_PAUSE));
        assert_ne!(joy.get_ff_state().unwrap_or(0) & JOY_FF_PAUSED, 0);
        assert!(joy.send_ff_command(JOY_FF_CONTINUE));
        assert_eq!(joy.get_ff_state().unwrap_or(0) & JOY_FF_PAUSED, 0);
        assert!(joy.send_ff_command(JOY_FF_STOP_ALL));
        assert!(joy.send_ff_command(JOY_FF_RESET));
        assert!(!joy.send_ff_command(999));

        assert_eq!(lock_or_recover(&backend).ff_commands.len(), 6);

        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn ff_effect_constant_ramp_periodic_and_condition_lifecycle() {
        let (_backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, 0).expect("create joy");
        let effect = joy.create_effect().expect("create effect");

        assert_eq!(effect.get_type(), FF_NONE);
        assert!(!effect.play(1, false));
        assert!(!effect.stop(false));
        assert!(effect.get_status().is_none());

        // Caps inspection.
        let spring_caps = effect.get_effect_caps(FF_SPRING).expect("spring caps");
        assert!(spring_caps.supported);
        assert!(spring_caps.dead_band);
        assert!(spring_caps.saturation);
        assert!(spring_caps.pos_neg_saturation);
        assert!(spring_caps.pos_neg_coefficients);
        assert!(spring_caps.static_type_specific);
        assert!(spring_caps.dynamic_gain);

        // 1. Constant Force + axes + gain + direction + duration + envelope + Play/Stop/Status.
        assert!(effect.set_axes(&[JOY_X as u8, JOY_Y as u8]));
        assert!(effect.set_effect(FF_CONSTANT_FORCE, IJOY_PI * 0.5, 500_000, 0.75, None, None));
        assert_eq!(effect.get_type(), FF_CONSTANT_FORCE);
        assert!(effect.set_constant_force(0.8, true));
        assert!(effect.set_gain(0.9, false));
        assert!(effect.update_gain());
        assert!(effect.set_direction(IJOY_PI, false));
        assert!(effect.update_direction());
        assert!(effect.set_duration(250_000, false));
        assert!(effect.update_duration());
        assert!(effect.set_envelope(0.2, 50_000, 0.1, 75_000, false));
        assert!(effect.update_envelope());
        assert!(effect.update_effect());
        assert!(effect.play(0, true));
        assert_eq!(effect.get_status(), Some(FF_STATUS_PLAYING));
        assert!(effect.stop(true));
        assert_eq!(effect.get_status(), Some(0));

        // 2. Ramp Force requires non-zero duration.
        assert!(!effect.set_effect(FF_RAMP_FORCE, 0.0, 0, 1.0, None, None));
        assert!(effect.set_effect(FF_RAMP_FORCE, 0.0, 400_000, 1.0, None, None));
        assert!(!effect.set_duration(0, false)); // ramp refuses infinite duration
        assert!(effect.set_ramp_force(-0.5, 1.0, true));
        assert!(!effect.set_constant_force(0.5, false)); // wrong type rejected

        // 3. Periodic (Sine) + phase invert (90 deg for Sine vs 180 deg for Square).
        assert!(effect.set_effect(FF_SINE, 0.0, 0, 1.0, None, None));
        assert!(effect.set_periodic(0.7, 0.1, 1.0, 200_000, true));
        assert!(effect.play(2, false));
        assert_eq!(effect.get_status(), Some(FF_STATUS_PLAYING));
        assert!(effect.stop(false));

        // 4. Conditions (Spring & Damper).
        let cond0 = JoyCondition {
            offset: 0.1,
            pos_coeff: 0.8,
            neg_coeff: -0.6,
            pos_sat: 1.5, // clamped to 1.0
            neg_sat: -0.2, // clamped to 0.0
            dead_band: 0.05,
        };
        let cond1 = JoyCondition {
            offset: 0.0,
            pos_coeff: 0.5,
            neg_coeff: 0.5,
            pos_sat: 0.9,
            neg_sat: 0.9,
            dead_band: 0.02,
        };
        assert!(effect.set_effect(FF_SPRING, 0.0, 0, 1.0, None, None));
        assert!(effect.set_condition(&cond0, &cond1, true));
        assert!(effect.update_effect());
        assert!(effect.set_effect(FF_DAMPER, 0.0, 0, 0.5, None, None));
        assert!(effect.set_condition(&cond0, &cond1, false));
        assert!(effect.update_effect());

        // Clear to FF_NONE.
        assert!(effect.set_effect(FF_NONE, 0.0, 0, 0.0, None, None));
        assert_eq!(effect.get_type(), FF_NONE);

        assert_eq!(effect.release(), 0);
        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn ff_effect_file_chain_play_stop_status_and_rollback() {
        let (backend, leaks, base) = make_single_ff_setup();
        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].file_effects.insert(
                "crash.ffe".to_string(),
                vec![
                    DiFileEffect {
                        guid_effect: GUID_CONSTANT_FORCE,
                        params: DiEffectParams {
                            gain: 10_000,
                            duration: 300_000,
                            type_specific: DiTypeSpecificParams::ConstantForce(DiConstantForce {
                                magnitude: 8_000,
                            }),
                            ..DiEffectParams::default()
                        },
                        friendly_name: "Impact".to_string(),
                    },
                    DiFileEffect {
                        guid_effect: GUID_SINE,
                        params: DiEffectParams {
                            gain: 6_000,
                            duration: 500_000,
                            type_specific: DiTypeSpecificParams::Periodic(DiPeriodic {
                                magnitude: 5_000,
                                offset: 0,
                                phase: 0,
                                period: 100_000,
                            }),
                            ..DiEffectParams::default()
                        },
                        friendly_name: "Rumble".to_string(),
                    },
                ],
            );
        }

        let joy = base.create_joy(0, 0).expect("create joy");
        let effect = joy.create_effect().expect("create effect");

        // Missing file returns false.
        assert!(!effect.set_effect(FF_FILE, 0.0, 0, 1.0, Some("missing.ffe"), None));
        // Neither file_name nor data returns false.
        assert!(!effect.set_effect(FF_FILE, 0.0, 0, 1.0, None, None));

        // Load 2-effect .ffe chain.
        assert!(effect.set_effect(FF_FILE, 0.0, 0, 1.0, Some("crash.ffe"), None));
        assert_eq!(effect.get_type(), FF_FILE);
        assert_eq!(effect.num_effects(), 2);
        // SetAxes / GetEffectCaps / SetGain reject FF_FILE.
        assert!(!effect.set_axes(&[JOY_X as u8]));
        assert!(effect.get_effect_caps(FF_CONSTANT_FORCE).is_none());
        assert!(!effect.set_gain(0.5, false));

        assert!(effect.play(1, false));
        assert_eq!(effect.get_status(), Some(FF_STATUS_PLAYING));
        assert!(effect.stop(true));
        assert_eq!(effect.get_status(), Some(0));

        // Test rollback when second effect fails download in Play.
        {
            let mut be = lock_or_recover(&backend);
            be.reset_effect_fault_counters();
            be.fail_effect_download_at = Some(1);
        }
        assert!(!effect.play(1, false));
        assert_eq!(effect.get_status(), Some(0));

        assert_eq!(effect.release(), 0);
        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert_eq!(lock_or_recover(&backend).live_effect_count(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn leak_detector_refcount_hygiene_and_exact_vc6_report() {
        let (_backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, 0).expect("create joy");
        let effect = joy.create_effect().expect("create effect");

        // While all 3 objects are live:
        // JoyBase refs = 2 (caller + JoyDevice), objects = 1
        // Joy refs = 2 (caller + FfEffect), objects = 1
        // Effect refs = 1 (caller), objects = 1
        {
            let ld = lock_or_recover(&leaks);
            assert!(ld.is_enabled());
            assert_eq!(ld.refs(LEAK_JOY_BASE), 2);
            assert_eq!(ld.objects(LEAK_JOY_BASE), 1);
            assert_eq!(ld.refs(LEAK_JOY), 2);
            assert_eq!(ld.objects(LEAK_JOY), 1);
            assert_eq!(ld.refs(LEAK_FF_EFFECT), 1);
            assert_eq!(ld.objects(LEAK_FF_EFFECT), 1);
            let report = ld.report().expect("non-empty leak report");
            assert_eq!(
                report,
                concat!(
                    "Not released:  2  reference(s) of JoyBase.\n",
                    "Not released:  1  JoyBase(s).\n",
                    "Not released:  2  reference(s) of Joy.\n",
                    "Not released:  1  Joy(s).\n",
                    "Not released:  1  reference(s) of Effect.\n",
                    "Not released:  1  Effect(s).\n",
                )
            );
        }

        // Release in reverse COM order (parent first -> children keep parent alive until final Release!).
        assert_eq!(base.release(), 1);
        assert_eq!(joy.release(), 1);
        assert_eq!(effect.release(), 0);

        let ld = lock_or_recover(&leaks);
        assert!(!ld.has_leaks());
        assert!(ld.report().is_none());
    }

    #[test]
    fn software_joystick_backend_bridges_xinput_and_rumble() {
        let sw = Arc::new(Mutex::new(SoftwareJoystickBackend::new(1)));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let base = create_joy_base(
            Arc::clone(&sw) as Arc<Mutex<dyn DirectInputBackend>>,
            Arc::clone(&leaks),
            1,
            1,
            None,
            JOY_BASE_LEAK_REPORT,
        )
        .expect("create software joy base");
        let joy = base.create_joy(0, JOY_BACKGROUND).expect("create software joy");

        // Configure triggers on sliders as 0..1 positive axes.
        assert!(joy.set_axis_mode(JOY_SLIDER0, JOY_AXIS_POSITIVE));
        assert!(joy.set_axis_mode(JOY_SLIDER1, JOY_AXIS_POSITIVE));

        // Feed live XInput snapshot: full right stick X, full up left stick Y, full right trigger,
        // D-pad Right (0x0008), and A button (0x1000 -> bit 12).
        lock_or_recover(&sw).feed_xinput_snapshot(
            0,
            SoftwareGamepadInput {
                connected: true,
                left_stick_x: 16_384,
                left_stick_y: 32_767,
                right_stick_x: -32_767,
                right_stick_y: 0,
                left_trigger: 0,
                right_trigger: 255,
                buttons: 0x0008 | 0x1000,
            },
        );

        assert!(joy.update(JOY_UPDATE_RESET));
        assert!(approx_eq(joy.get_axis_state(JOY_X), 0.5));
        assert!(approx_eq(joy.get_axis_state(JOY_Y), -1.0));
        assert!(approx_eq(joy.get_axis_state(JOY_RX), -1.0));
        assert!(approx_eq(joy.get_axis_state(JOY_SLIDER0), 0.0));
        assert!(approx_eq(joy.get_axis_state(JOY_SLIDER1), 1.0));
        assert!(joy.is_button_down(12));
        assert!(joy.is_button_pressed(12));

        let mut pov = 0.0;
        assert!(joy.get_pov_state(&mut pov, 0));
        assert!(approx_eq(pov, IJOY_PI * 0.5)); // D-pad Right = 90 deg

        // Drive an FF constant force effect through IJoy and verify synthesized rumble motors.
        let eff = joy.create_effect().expect("create ff effect");
        assert!(eff.set_effect(FF_CONSTANT_FORCE, 0.0, 200_000, 0.8, None, None));
        assert!(eff.set_constant_force(1.0, true));
        assert!(eff.play(1, false));
        let (left_motor, right_motor) = lock_or_recover(&sw).compute_rumble_motors(0);
        assert!(approx_eq(left_motor, 0.8));
        assert!(approx_eq(right_motor, 0.4));

        assert!(eff.stop(true));
        let (left_off, right_off) = lock_or_recover(&sw).compute_rumble_motors(0);
        assert!(approx_eq(left_off, 0.0));
        assert!(approx_eq(right_off, 0.0));

        assert_eq!(eff.release(), 0);
        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn fixed_positive_axis_range_fallback_matches_vc6() {
        let mut mock = MockDirectInputBackend::new();
        let mut spec =
            MockDeviceSpec::standard_ff_joystick(0x3333, "Legacy Pedals", DIDEVTYPEJOYSTICK_RUDDER);
        // Simulate hardware axis that refuses SetProperty(DIPROP_RANGE) and reports 0..=2000.
        spec.fixed_ranges.insert(DIJOFS_X, (0, 2_000));
        spec.fixed_ranges.insert(DIJOFS_Y, (-500, 500));
        mock.add_device(spec);

        let backend = Arc::new(Mutex::new(mock));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let base = create_joy_base(
            Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>,
            Arc::clone(&leaks),
            1,
            1,
            None,
            0,
        )
        .expect("create base");
        let joy = base.create_joy(0, 0).expect("create joy");

        {
            let mut be = lock_or_recover(&backend);
            be.devices[0].state.y = 250; // 250 / 500 = 0.5
        }
        assert!(joy.update(0));
        assert!(approx_eq(joy.get_axis_state(JOY_Y), 0.5));
        assert_eq!(joy.unknown_eec(), [0.0; JOY_NUM_AXES]);

        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn cooperative_level_acquire_and_all_periodic_condition_variants() {
        let (backend, leaks, base) = make_single_ff_setup();
        let joy = base.create_joy(0, JOY_BACKGROUND).expect("create joy");
        assert_eq!(
            lock_or_recover(&backend).last_coop_level(),
            Some(DISCL_EXCLUSIVE | DISCL_BACKGROUND)
        );
        assert_eq!(lock_or_recover(&backend).acquired_device_count(), 1);
        assert!(joy.acquire(false));
        assert_eq!(lock_or_recover(&backend).acquired_device_count(), 0);
        assert!(joy.acquire(true));
        assert_eq!(lock_or_recover(&backend).acquired_device_count(), 1);

        let eff = joy.create_effect().expect("create effect");
        assert!(eff.is_supported(FF_SQUARE));
        assert!(eff.is_supported(FF_TRIANGLE));
        assert!(eff.is_supported(FF_SAWTOOTH_UP));
        assert!(eff.is_supported(FF_SAWTOOTH_DOWN));
        assert!(eff.is_supported(FF_INERTIA));
        assert!(eff.is_supported(FF_FRICTION));
        assert!(!eff.is_supported(-1));
        assert!(!eff.is_supported(FF_NONE));

        // Verify SetAxes empty reset and invalid axis rejection.
        assert!(eff.set_axes(&[]));
        assert!(!eff.set_axes(&[99]));
        assert!(eff.set_axes(&[JOY_X as u8]));

        // Square invert phase = 180 * DI_DEGREES (18000), Sine invert phase = 90 * DI_DEGREES (9000).
        assert!(eff.set_effect(FF_SQUARE, 0.0, 100_000, 1.0, None, None));
        assert!(eff.set_periodic(0.5, 0.0, 1.0, 100_000, true));
        {
            let be = lock_or_recover(&backend);
            let live = be
                .effects
                .values()
                .find(|e| !e.released)
                .expect("live square effect");
            assert_eq!(
                live.params.type_specific,
                DiTypeSpecificParams::Periodic(DiPeriodic {
                    magnitude: 5_000,
                    offset: 0,
                    phase: 180 * DI_DEGREES,
                    period: 100_000,
                })
            );
        }

        assert!(eff.set_effect(FF_SINE, 0.0, 100_000, 1.0, None, None));
        assert!(eff.set_periodic(0.5, 0.0, 1.0, 100_000, true));
        {
            let be = lock_or_recover(&backend);
            let live = be
                .effects
                .values()
                .find(|e| !e.released)
                .expect("live sine effect");
            assert_eq!(
                live.params.type_specific,
                DiTypeSpecificParams::Periodic(DiPeriodic {
                    magnitude: 5_000,
                    offset: 0,
                    phase: 90 * DI_DEGREES,
                    period: 100_000,
                })
            );
        }

        // Remaining periodic & condition types.
        for ty in [FF_TRIANGLE, FF_SAWTOOTH_UP, FF_SAWTOOTH_DOWN] {
            assert!(eff.set_effect(ty, 0.0, 100_000, 0.5, None, None));
            assert!(eff.set_periodic(0.4, -0.1, 0.0, 50_000, true));
        }
        let cond = JoyCondition {
            offset: 0.0,
            pos_coeff: 0.4,
            neg_coeff: 0.4,
            pos_sat: 0.8,
            neg_sat: 0.8,
            dead_band: 0.05,
        };
        for ty in [FF_INERTIA, FF_FRICTION] {
            assert!(eff.set_effect(ty, 0.0, 0, 0.5, None, None));
            assert!(eff.set_condition(&cond, &cond, true));
        }

        assert_eq!(eff.release(), 0);
        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert_eq!(lock_or_recover(&backend).open_device_count(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }

    #[test]
    fn non_ff_device_and_fault_injection_leave_zero_leaks() {
        let mut mock = MockDirectInputBackend::new();
        let mut spec = MockDeviceSpec::standard_ff_joystick(
            0x4444,
            "Basic Stick",
            DIDEVTYPEJOYSTICK_TRADITIONAL,
        );
        spec.caps.flags = 0; // No force feedback
        mock.add_device(spec);

        let backend = Arc::new(Mutex::new(mock));
        let leaks = Arc::new(Mutex::new(LeakDetector::new()));
        let base = create_joy_base(
            Arc::clone(&backend) as Arc<Mutex<dyn DirectInputBackend>>,
            Arc::clone(&leaks),
            1,
            1,
            None,
            JOY_BASE_LEAK_REPORT,
        )
        .expect("create base");

        let info = base.get_info_struct(0).expect("info");
        assert!(!info.force_feedback);
        assert_eq!(info.joy_type, JOY_TYPE_TRADITIONAL);

        // Failing SetCooperativeLevel must fail CreateJoy cleanly with zero leaks.
        lock_or_recover(&backend).fail_set_coop_level = true;
        assert!(base.create_joy(0, 0).is_none());
        lock_or_recover(&backend).fail_set_coop_level = false;
        assert_eq!(lock_or_recover(&leaks).objects(LEAK_JOY), 0);

        let joy = base.create_joy(0, 0).expect("create non-ff joy");
        assert_eq!(
            lock_or_recover(&backend).last_coop_level(),
            Some(DISCL_EXCLUSIVE | DISCL_FOREGROUND)
        );
        assert!(!joy.set_gain(0.5));
        assert!(approx_eq(joy.get_gain(), 0.0));

        // Calibration mode failure rejects raw mode toggle cleanly.
        lock_or_recover(&backend).fail_set_calibration_mode = true;
        assert!(!joy.set_axis_mode(JOY_X, JOY_AXIS_RAW));
        assert_eq!(joy.get_axis_mode(JOY_X), 0);
        lock_or_recover(&backend).fail_set_calibration_mode = false;

        assert_eq!(joy.release(), 0);
        assert_eq!(base.release(), 0);
        assert!(!lock_or_recover(&leaks).has_leaks());
    }
}
