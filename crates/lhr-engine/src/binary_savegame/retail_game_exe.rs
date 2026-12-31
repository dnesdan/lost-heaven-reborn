//! Retail PC `Game.exe` binary `.sav` profile (`mafiaNNN.sav`, `GAME 0x6057f0` / `0x6059f0`)
//! and `.000`..`.599` savegame slot (`GAME 0x606150` / `0x606ea0`) interoperability codec.
//!
//! Pure `#![forbid(unsafe_code)]` serializer/deserializer reusing native Mafia 1 headers
//! and [`GStream`] from [`crate::load_save_ui`]. Uses exact record-by-record `GStream`
//! encryption so non-4-byte-aligned retail PC packed records (`S_game_savegame`,
//! `S_actor_savegame`, `S_human_savegame`, `S_player_savegame`, `S_VEHICLE_STATE`,
//! `S_car_savegame`) match retail `Game.exe` byte-for-byte.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use super::{
    check_finite, check_finite_vec3, copy_c_str, decode_gstream, encode_gstream, validate_snapshot,
    BinaryCarState, BinaryEntityActorState, BinaryPlayerState, BinarySaveExtensions,
    BinarySaveSnapshot, BinaryWorldActorState, SaveGameError, BINARY_WEAPON_SLOTS, LHRG_MAGIC,
    MAX_GARAGE_CARS, MAX_MISSION_NAME_BYTES, MAX_WORLD_ENTITIES,
};
use crate::combat_gameplay::{default_item_id_for_slot, mafia_weapon_spec, weapon_unlock_bit};
use crate::load_save_ui::{
    ControlBinding, GStream, ProfileFileHead, ProfileSettings, SaveGameActorHead, SaveGameFileHead,
    SaveGameGameHead, SaveGameInfo, ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER, ACTOR_RAILWAY,
    CAR_LEVEL_MASK, CONTROL_AXIS_FULL, CONTROL_AXIS_NEGATIVE, CONTROL_AXIS_POSITIVE,
    CONTROL_BINDING_BYTES, CONTROL_JOY, CONTROL_JOY_POV, CONTROL_KEY, CONTROL_MOUSE,
    CONTROL_MOUSE_X, CONTROL_MOUSE_Y, CONTROL_MOUSE_Z, CONTROL_NONE, CONTROL_POV_LEFT,
    CONTROL_POV_RIGHT, CTRL_ACCELERATE, CTRL_ACTION, CTRL_BACKWARD, CTRL_BRAKE, CTRL_CAMERA,
    CTRL_CLUTCH, CTRL_CROUCH, CTRL_CYCLE_DOWN, CTRL_CYCLE_UP, CTRL_DROP_WEAPON, CTRL_FIRE,
    CTRL_FORWARD, CTRL_GEARING, CTRL_GEAR_DOWN, CTRL_GEAR_UP, CTRL_HANDBRAKE, CTRL_HIDE_WEAPON,
    CTRL_HORN, CTRL_INVENTORY, CTRL_JUMP, CTRL_LEFT, CTRL_LOOK_LEFT, CTRL_LOOK_RIGHT, CTRL_MAP,
    CTRL_OBJECTIVES, CTRL_RELOAD, CTRL_REPLACE_CAR, CTRL_RIGHT, CTRL_SECONDARY, CTRL_SNIPER,
    CTRL_SPEED_LIMITER, CTRL_STEER_LEFT, CTRL_STEER_RIGHT, CTRL_TOGGLE_RUN, CTRL_WALK,
    CURSOR_CROSSHAIR, DIK_A, DIK_BACK, DIK_C, DIK_CAPITAL, DIK_COMMA, DIK_D, DIK_DOWN, DIK_E,
    DIK_F, DIK_F1, DIK_F5, DIK_H, DIK_I, DIK_K, DIK_L, DIK_LEFT, DIK_LSHIFT, DIK_M, DIK_NEXT,
    DIK_NUMPAD0, DIK_PERIOD, DIK_PRIOR, DIK_Q, DIK_R, DIK_RCONTROL, DIK_RIGHT, DIK_RSHIFT, DIK_S,
    DIK_SPACE, DIK_TAB, DIK_U, DIK_UP, DIK_W, DIK_X, DIK_Z, FREERIDE_SMALL_CITY, JOY_X, JOY_Y,
    MAX_SAVE_ACTORS, MAX_STREAM_RECORD_BYTES, MBUT_LEFT, MBUT_RIGHT, NUM_CONTROLS,
    NUM_PLAYER_CONTROLS, PROFILE_HEAD_BYTES, PROFILE_MAGIC, PROFILE_NAME_LENGTH,
    PROFILE_SETTINGS_BYTES, PROFILE_VERSION, SAVEGAME_ACTOR_HEAD_BYTES, SAVEGAME_GAME_HEAD_BYTES,
    SAVEGAME_HEAD_BYTES, SAVEGAME_HEAD_MAGIC, SAVEGAME_INFO_BYTES, SAVEGAME_MAGIC,
    SAVEGAME_VERSION, STREAM_HEAD_BYTES, TEXT_SAVEGAME_NAMES, UNKNOWN_520_BYTES,
};

/// `CTRL_AIM` (`game/ui/g_loadsave.h:20`, mouse X/Y aiming control index).
const CTRL_AIM: usize = 0x12;

/// Retail PC `S_control` binding (12 bytes: `half: i32`, `device: u16`, `code: u16`, `joy: i32`).
pub type RetailControlBinding = ControlBinding;

/// Retail PC `S_profile_settings` (`0x5c` = 92 bytes).
pub type RetailProfileSettings = ProfileSettings;

/// Total decrypted payload length of a retail PC `mafiaNNN.sav` profile:
/// `84 (head) + 720 (60 controls) + 92 (settings) + 156 (unknown_520) = 1,052` bytes.
pub const RETAIL_PROFILE_PAYLOAD_BYTES: usize = PROFILE_HEAD_BYTES
    + NUM_CONTROLS * CONTROL_BINDING_BYTES
    + PROFILE_SETTINGS_BYTES
    + UNKNOWN_520_BYTES;

/// `GAME_SAVEGAME_VERSION` (`game/mission/game.h`).
pub const RETAIL_GAME_SAVEGAME_VERSION: u8 = 10;
/// Packed `sizeof(S_game_savegame)` (`0x43` = 67 bytes).
pub const RETAIL_GAME_SAVEGAME_BYTES: usize = 0x43;
/// `SLEDOVACKA_SAVEGAME_VERSION` (`game/ai/C_sledovacka.h`).
pub const RETAIL_SLEDOVACKA_SAVEGAME_VERSION: u16 = 6;

/// `ACTOR_SAVEGAME_VERSION` (`game/actors/C_actor.h`).
pub const RETAIL_ACTOR_SAVEGAME_VERSION: u8 = 3;
/// Packed `sizeof(S_actor_savegame)` (`0x0d` = 13 bytes).
pub const RETAIL_ACTOR_SAVEGAME_BYTES: usize = 0x0d;

/// `HUMAN_SAVEGAME_VERSION` (`game/actors/C_human.h`).
pub const RETAIL_HUMAN_SAVEGAME_VERSION: u8 = 6;
/// Packed `sizeof(S_human_savegame)` (`0x17e` = 382 bytes).
pub const RETAIL_HUMAN_SAVEGAME_BYTES: usize = 0x17e;
/// `G_Inventory::SaveGameGetSize()` (`4 + sizeof(S_inventory_save)` = 196 bytes).
pub const RETAIL_INVENTORY_SAVE_BYTES: usize = 4 + 12 * 16;

/// `PLAYER_SAVEGAME_VERSION` (`game/actors/C_player.h`).
pub const RETAIL_PLAYER_SAVEGAME_VERSION: u8 = 1;
/// Packed `sizeof(S_player_savegame)` (`0x22` = 34 bytes).
pub const RETAIL_PLAYER_SAVEGAME_BYTES: usize = 0x22;

/// `VEHICLE_STATE_VERSION` (`game/vehicles/C_Vehicle.h`).
pub const RETAIL_VEHICLE_STATE_VERSION: i32 = 9;
/// Packed `sizeof(S_VEHICLE_STATE)` (`0x171` = 369 bytes).
pub const RETAIL_VEHICLE_STATE_HEAD_BYTES: usize = 0x171;

/// `CAR_SAVEGAME_VERSION` (`game/vehicles/C_car.h`).
pub const RETAIL_CAR_SAVEGAME_VERSION: u16 = 3;
/// Packed `sizeof(S_car_savegame)` (`0x7b` = 123 bytes).
pub const RETAIL_CAR_SAVEGAME_BYTES: usize = 0x7b;

const HUMAN_ACTION_STAND: u16 = 1;
const HUMAN_ACTION_CAR: u16 = 9;
const SAVE_INVENTORY_IN_CAR: u32 = 0x80;
const VLIGHT_MAIN: u32 = 0x1_0000;
const MAX_ACTOR_MODELS: usize = 256;

/// Complete retail PC `mafiaNNN.sav` profile (1,052-byte decrypted payload).
#[derive(Clone, Debug, PartialEq)]
pub struct RetailProfileFile {
    pub head: ProfileFileHead,
    pub bindings: [RetailControlBinding; NUM_CONTROLS],
    pub settings: RetailProfileSettings,
    pub unknown_520: [u8; UNKNOWN_520_BYTES],
}

impl Default for RetailProfileFile {
    fn default() -> Self {
        Self::default_for(0, "")
    }
}

impl RetailProfileFile {
    /// Constructs a new retail profile matching `G_LoadSaveClass::AllDefault`
    /// (`GAME 0x6051e0`: `camera = 1`, `car_camera = 7`, `race_cars = 1`,
    /// `freeride_enabled = 0`, authentic `DefaultControls` and `DefaultSettings`).
    pub fn default_for(number: u32, name: &str) -> Self {
        let mut head = ProfileFileHead {
            magic: PROFILE_MAGIC,
            version: PROFILE_VERSION,
            number,
            unknown_c: 0,
            name: [0u8; 0x34],
            freeride_enabled: FREERIDE_SMALL_CITY,
            freeride_cars: 0,
            unknown_4c: 0,
            race_cars: 1,
        };
        let clamped = &name[..name.floor_char_boundary(PROFILE_NAME_LENGTH.min(name.len()))];
        head.name[..clamped.len()].copy_from_slice(clamped.as_bytes());
        Self {
            head,
            bindings: retail_default_controls(),
            settings: retail_default_settings(),
            unknown_520: [0u8; UNKNOWN_520_BYTES],
        }
    }

    /// Serializes the 1,052-byte plaintext profile payload (`head + bindings + settings + unknown_520`).
    pub fn to_payload_bytes(&self) -> Vec<u8> {
        let mut head = self.head;
        head.magic = PROFILE_MAGIC;
        head.version = PROFILE_VERSION;

        let mut out = Vec::with_capacity(RETAIL_PROFILE_PAYLOAD_BYTES);
        out.extend_from_slice(&head.to_bytes());
        for binding in &self.bindings {
            out.extend_from_slice(&binding.to_bytes());
        }
        out.extend_from_slice(&self.settings.to_bytes());
        out.extend_from_slice(&self.unknown_520);
        out
    }
}

/// Retail PC `G_LoadSaveClass::DefaultControls(DEFAULTS_ALL)` (`GAME 0x607600`).
pub fn retail_default_controls() -> [RetailControlBinding; NUM_CONTROLS] {
    let mut b = [RetailControlBinding::default(); NUM_CONTROLS];
    let mut set = |idx: usize, device: u16, code: u16, joy: i32, half: i32| {
        if let Some(slot) = b.get_mut(idx) {
            slot.device = device;
            slot.code = code;
            slot.joy = joy;
            slot.half = half;
        }
    };

    // Player controls (DEFAULTS_PLAYER)
    set(CTRL_FORWARD, CONTROL_KEY, DIK_UP, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_FORWARD + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_W,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_BACKWARD, CONTROL_KEY, DIK_DOWN, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_BACKWARD + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_S,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_LEFT, CONTROL_KEY, DIK_LEFT, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_LEFT + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_A,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_RIGHT, CONTROL_KEY, DIK_RIGHT, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_RIGHT + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_D,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_WALK, CONTROL_KEY, DIK_RSHIFT, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_WALK + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_LSHIFT,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_ACTION,
        CONTROL_MOUSE,
        MBUT_RIGHT,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_ACTION + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_U,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_CROUCH, CONTROL_KEY, DIK_RCONTROL, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_CROUCH + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_Q,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_FIRE, CONTROL_MOUSE, MBUT_LEFT, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_FIRE + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_F,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_JUMP, CONTROL_KEY, DIK_NUMPAD0, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_JUMP + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_E,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_AIM,
        CONTROL_MOUSE,
        CONTROL_MOUSE_X,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_AIM + CTRL_SECONDARY,
        CONTROL_MOUSE,
        CONTROL_MOUSE_Y,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_CYCLE_UP,
        CONTROL_MOUSE,
        CONTROL_MOUSE_Z,
        0,
        CONTROL_AXIS_POSITIVE,
    );
    set(
        CTRL_CYCLE_UP + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_PRIOR,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_CYCLE_DOWN,
        CONTROL_MOUSE,
        CONTROL_MOUSE_Z,
        0,
        CONTROL_AXIS_NEGATIVE,
    );
    set(
        CTRL_CYCLE_DOWN + CTRL_SECONDARY,
        CONTROL_KEY,
        DIK_NEXT,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_INVENTORY, CONTROL_KEY, DIK_I, 0, CONTROL_AXIS_FULL);
    set(CTRL_HIDE_WEAPON, CONTROL_KEY, DIK_H, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_DROP_WEAPON,
        CONTROL_KEY,
        DIK_BACK,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_MAP, CONTROL_KEY, DIK_TAB, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_TOGGLE_RUN,
        CONTROL_KEY,
        DIK_CAPITAL,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_RELOAD, CONTROL_KEY, DIK_L, 0, CONTROL_AXIS_FULL);
    set(CTRL_SNIPER, CONTROL_KEY, DIK_R, 0, CONTROL_AXIS_FULL);
    set(CTRL_OBJECTIVES, CONTROL_KEY, DIK_F1, 0, CONTROL_AXIS_FULL);

    // Car controls (DEFAULTS_CAR)
    set(CTRL_ACCELERATE, CONTROL_KEY, DIK_UP, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_ACCELERATE + CTRL_SECONDARY,
        CONTROL_JOY,
        JOY_Y,
        0,
        CONTROL_AXIS_NEGATIVE,
    );
    set(CTRL_BRAKE, CONTROL_KEY, DIK_DOWN, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_BRAKE + CTRL_SECONDARY,
        CONTROL_JOY,
        JOY_Y,
        0,
        CONTROL_AXIS_POSITIVE,
    );
    set(CTRL_STEER_LEFT, CONTROL_KEY, DIK_LEFT, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_STEER_LEFT + CTRL_SECONDARY,
        CONTROL_JOY,
        JOY_X,
        0,
        CONTROL_AXIS_NEGATIVE,
    );
    set(
        CTRL_STEER_RIGHT,
        CONTROL_KEY,
        DIK_RIGHT,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_STEER_RIGHT + CTRL_SECONDARY,
        CONTROL_JOY,
        JOY_X,
        0,
        CONTROL_AXIS_POSITIVE,
    );
    set(CTRL_HANDBRAKE, CONTROL_KEY, DIK_SPACE, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_HANDBRAKE + CTRL_SECONDARY,
        CONTROL_NONE,
        0,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_SPEED_LIMITER,
        CONTROL_KEY,
        DIK_F5,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_SPEED_LIMITER + CTRL_SECONDARY,
        CONTROL_NONE,
        0,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_GEAR_UP, CONTROL_KEY, DIK_A, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_GEAR_UP + CTRL_SECONDARY,
        CONTROL_NONE,
        0,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_GEAR_DOWN, CONTROL_KEY, DIK_Z, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_GEAR_DOWN + CTRL_SECONDARY,
        CONTROL_NONE,
        0,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_HORN, CONTROL_KEY, DIK_K, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_HORN + CTRL_SECONDARY,
        CONTROL_NONE,
        0,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_LOOK_LEFT, CONTROL_KEY, DIK_COMMA, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_LOOK_LEFT + CTRL_SECONDARY,
        CONTROL_JOY,
        CONTROL_JOY_POV + 0x10 + CONTROL_POV_LEFT,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_LOOK_RIGHT,
        CONTROL_KEY,
        DIK_PERIOD,
        0,
        CONTROL_AXIS_FULL,
    );
    set(
        CTRL_LOOK_RIGHT + CTRL_SECONDARY,
        CONTROL_JOY,
        CONTROL_JOY_POV + 0x10 + CONTROL_POV_RIGHT,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_CLUTCH, CONTROL_KEY, DIK_X, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_CLUTCH + CTRL_SECONDARY,
        CONTROL_NONE,
        0,
        0,
        CONTROL_AXIS_FULL,
    );
    set(CTRL_GEARING, CONTROL_KEY, DIK_M, 0, CONTROL_AXIS_FULL);
    set(CTRL_CAMERA, CONTROL_KEY, DIK_C, 0, CONTROL_AXIS_FULL);
    set(
        CTRL_REPLACE_CAR,
        CONTROL_KEY,
        DIK_NUMPAD0,
        0,
        CONTROL_AXIS_FULL,
    );
    b
}

/// Retail PC `G_LoadSaveClass::DefaultSettings(DEFAULTS_ALL)` plus `AllDefault`'s
/// camera defaults (`camera = 1`, `car_camera = 7`).
pub fn retail_default_settings() -> RetailProfileSettings {
    RetailProfileSettings {
        steering_linearity: 0.2,
        blood_level: 0.0,
        mouse_filter_rate: 0.0,
        mouse_filter_base: 0.0,
        unknown_10: [0u8; 4],
        aiming_sensitivity_x: 0.5,
        aiming_sensitivity_y: 0.5,
        aiming_speed_x: 0.5,
        sound_volume: 1.0,
        music_volume: 1.0,
        car_volume: 1.0,
        speech_volume: 1.0,
        camera: 1,
        car_camera: 7,
        gamma: 0.0,
        ff_volume: 1.0,
        ff_suspension: 0.703,
        ff_collisions: 1.0,
        ff_revs: 0.117,
        ff_tire_grip: 1.0,
        ff_player_movement: 1.0,
        cursor: CURSOR_CROSSHAIR,
        speedometer_mph: true,
        side_roll: true,
        mouse_inverted: false,
        subtitles: false,
    }
}

fn find_retail_binding(
    bindings: &[RetailControlBinding; NUM_CONTROLS],
    index: i32,
    control: &RetailControlBinding,
    any_half: bool,
    other: i32,
) -> Option<usize> {
    if control.device == CONTROL_NONE && control.code == 0 {
        return None;
    }
    if index < NUM_PLAYER_CONTROLS as i32 {
        for (i, b) in bindings.iter().enumerate().take(NUM_PLAYER_CONTROLS) {
            let ii = i as i32;
            if ii != index
                && ii != other
                && b.device == control.device
                && b.code == control.code
                && b.joy == control.joy
                && (any_half || b.half == control.half)
            {
                return Some(i);
            }
        }
    }
    if index >= NUM_PLAYER_CONTROLS as i32 || other >= NUM_PLAYER_CONTROLS as i32 {
        for (i, b) in bindings
            .iter()
            .enumerate()
            .skip(NUM_PLAYER_CONTROLS)
            .take(NUM_CONTROLS - NUM_PLAYER_CONTROLS)
        {
            let ii = i as i32;
            if ii != index
                && ii != other
                && b.device == control.device
                && b.code == control.code
                && b.joy == control.joy
                && (any_half || b.half == control.half)
            {
                return Some(i);
            }
        }
    }
    None
}

/// Applies `G_LoadSaveClass::ProfileLoad`'s `CTRL_SNIPER` `DIK_R` conflict fixup
/// (`GAME 0x6057f0`, `g_loadsave.cpp:334-346`).
pub fn apply_sniper_conflict_fixup(bindings: &mut [RetailControlBinding; NUM_CONTROLS]) {
    let sniper = bindings[CTRL_SNIPER];
    if find_retail_binding(
        bindings,
        CTRL_SNIPER as i32,
        &sniper,
        false,
        NUM_CONTROLS as i32,
    )
    .is_some()
    {
        let key_r = RetailControlBinding {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_KEY,
            code: DIK_R,
            joy: 0,
        };
        if find_retail_binding(bindings, CTRL_SNIPER as i32, &key_r, false, -1).is_some() {
            bindings[CTRL_SNIPER] = RetailControlBinding {
                half: CONTROL_AXIS_FULL,
                device: CONTROL_NONE,
                code: 0,
                joy: 0,
            };
        } else {
            bindings[CTRL_SNIPER] = key_r;
        }
    }
}

fn validate_retail_settings(settings: &RetailProfileSettings) -> Result<(), SaveGameError> {
    for (value, label) in [
        (settings.steering_linearity, "settings.steering_linearity"),
        (settings.blood_level, "settings.blood_level"),
        (settings.mouse_filter_rate, "settings.mouse_filter_rate"),
        (settings.mouse_filter_base, "settings.mouse_filter_base"),
        (
            settings.aiming_sensitivity_x,
            "settings.aiming_sensitivity_x",
        ),
        (
            settings.aiming_sensitivity_y,
            "settings.aiming_sensitivity_y",
        ),
        (settings.aiming_speed_x, "settings.aiming_speed_x"),
        (settings.sound_volume, "settings.sound_volume"),
        (settings.music_volume, "settings.music_volume"),
        (settings.car_volume, "settings.car_volume"),
        (settings.speech_volume, "settings.speech_volume"),
        (settings.gamma, "settings.gamma"),
        (settings.ff_volume, "settings.ff_volume"),
        (settings.ff_suspension, "settings.ff_suspension"),
        (settings.ff_collisions, "settings.ff_collisions"),
        (settings.ff_revs, "settings.ff_revs"),
        (settings.ff_tire_grip, "settings.ff_tire_grip"),
        (settings.ff_player_movement, "settings.ff_player_movement"),
    ] {
        check_finite(value, label)?;
    }
    Ok(())
}

/// Encodes a [`RetailProfileFile`] into the exact retail PC `mafiaNNN.sav` binary
/// container (`24`-byte `GStream(PROFILE_MAGIC)` header + `1,052`-byte encrypted payload).
pub fn encode_retail_profile_bytes(profile: &RetailProfileFile) -> Vec<u8> {
    let payload = profile.to_payload_bytes();
    encode_gstream(PROFILE_MAGIC, &payload)
}

/// Decrypts, validates, and decodes a retail PC `mafiaNNN.sav` profile file
/// (`GAME 0x6057f0`), enforcing `PROFILE_MAGIC`, `PROFILE_VERSION`, exact EOF
/// (1,052-byte payload with no trailing bytes), finite option floats, and
/// `ProfileLoad`'s `CTRL_SNIPER` `DIK_R` conflict fixup.
pub fn decode_retail_profile_bytes(raw: &[u8]) -> Result<RetailProfileFile, SaveGameError> {
    let payload = decode_gstream(PROFILE_MAGIC, raw)?;
    let head = ProfileFileHead::from_bytes(&payload).ok_or_else(|| {
        SaveGameError::Truncated(format!(
            "truncated retail profile header ({} bytes < {PROFILE_HEAD_BYTES})",
            payload.len()
        ))
    })?;
    if head.magic != PROFILE_MAGIC {
        return Err(SaveGameError::InvalidMagic(format!(
            "invalid ProfileFileHead magic 0x{:08x} (expected 0x{PROFILE_MAGIC:08x})",
            head.magic
        )));
    }
    if head.version != PROFILE_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported ProfileFileHead version {} (expected {PROFILE_VERSION})",
            head.version
        )));
    }
    if payload.len() < RETAIL_PROFILE_PAYLOAD_BYTES {
        return Err(SaveGameError::Truncated(format!(
            "truncated retail profile payload ({} bytes < {RETAIL_PROFILE_PAYLOAD_BYTES})",
            payload.len()
        )));
    }
    if payload.len() > RETAIL_PROFILE_PAYLOAD_BYTES {
        return Err(SaveGameError::TrailingData(format!(
            "unexpected trailing bytes in retail profile ({} extra bytes)",
            payload.len() - RETAIL_PROFILE_PAYLOAD_BYTES
        )));
    }

    let bindings_start = PROFILE_HEAD_BYTES;
    let settings_start = bindings_start + NUM_CONTROLS * CONTROL_BINDING_BYTES;
    let unknown_start = settings_start + PROFILE_SETTINGS_BYTES;

    let mut bindings = [RetailControlBinding::default(); NUM_CONTROLS];
    for (i, slot) in bindings.iter_mut().enumerate() {
        let off = bindings_start + i * CONTROL_BINDING_BYTES;
        *slot = RetailControlBinding::from_bytes(&payload[off..off + CONTROL_BINDING_BYTES])
            .ok_or_else(|| SaveGameError::Truncated("truncated retail control binding".into()))?;
    }

    let settings = RetailProfileSettings::from_bytes(
        &payload[settings_start..settings_start + PROFILE_SETTINGS_BYTES],
    )
    .ok_or_else(|| SaveGameError::Truncated("truncated retail profile settings".into()))?;
    validate_retail_settings(&settings)?;

    let mut unknown_520 = [0u8; UNKNOWN_520_BYTES];
    unknown_520.copy_from_slice(&payload[unknown_start..unknown_start + UNKNOWN_520_BYTES]);

    apply_sniper_conflict_fixup(&mut bindings);

    Ok(RetailProfileFile {
        head,
        bindings,
        settings,
        unknown_520,
    })
}

// ============================================================================
// Retail PC Savegame Slot Codec (mafiaNNN.000..599, GAME 0x606150 / 0x606ea0)
// ============================================================================

/// A single actor entry inside a retail `Game.exe` savegame (`G_SaveGame_ActorHead` + payload).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetailSaveActorRecord {
    pub head: SaveGameActorHead,
    pub payload: Vec<u8>,
}

/// Complete retail PC `mafiaNNN.000`..`.599` savegame container.
#[derive(Clone, Debug, PartialEq)]
pub struct RetailSaveGameRecord {
    pub file_head: SaveGameFileHead,
    pub info: SaveGameInfo,
    pub game_head: SaveGameGameHead,
    pub game_blob: Vec<u8>,
    pub groups_blob: Vec<u8>,
    pub follow_blob: Vec<u8>,
    pub actors: Vec<RetailSaveActorRecord>,
}

/// Returns `true` when `blob` begins with the Lost Heaven Reborn [`LHRG_MAGIC`] (`"LHRG"`).
pub fn is_lhrg_game_blob(blob: &[u8]) -> bool {
    blob.len() >= LHRG_MAGIC.len() && blob[..LHRG_MAGIC.len()] == LHRG_MAGIC
}

fn write_stream_record(out: &mut Vec<u8>, stream: &mut GStream, plain: &[u8]) {
    if plain.is_empty() {
        return;
    }
    let start = out.len();
    out.extend_from_slice(plain);
    stream.crypt_in_place(&mut out[start..]);
}

fn read_stream_record(
    raw: &[u8],
    offset: &mut usize,
    stream: &mut GStream,
    len: usize,
    label: &str,
) -> Result<Vec<u8>, SaveGameError> {
    if len == 0 {
        return Ok(Vec::new());
    }
    if len > MAX_STREAM_RECORD_BYTES {
        return Err(SaveGameError::Validation(format!(
            "retail savegame record '{label}' size {len} exceeds {MAX_STREAM_RECORD_BYTES}"
        )));
    }
    let end = offset
        .checked_add(len)
        .ok_or_else(|| SaveGameError::Validation(format!("offset overflow reading '{label}'")))?;
    let slice = raw.get(*offset..end).ok_or_else(|| {
        SaveGameError::Truncated(format!("truncated retail savegame while reading '{label}'"))
    })?;
    let mut buf = slice.to_vec();
    stream.decrypt_in_place(&mut buf);
    *offset = end;
    Ok(buf)
}

/// Encodes a [`RetailSaveGameRecord`] into the exact retail PC `mafiaNNN.SSS`
/// encrypted `GStream(SAVEGAME_MAGIC)` byte stream, encrypting each record with
/// `GStream::crypt_in_place` in `G_LoadSaveClass::SaveGameSave` (`GAME 0x606ea0`) order.
pub fn encode_retail_savegame_bytes(record: &RetailSaveGameRecord) -> Result<Vec<u8>, SaveGameError> {
    if record.game_blob.len() > MAX_STREAM_RECORD_BYTES
        || record.groups_blob.len() > MAX_STREAM_RECORD_BYTES
        || record.follow_blob.len() > MAX_STREAM_RECORD_BYTES
    {
        return Err(SaveGameError::Validation(
            "retail savegame game/AI blob exceeds MAX_STREAM_RECORD_BYTES".into(),
        ));
    }
    if record.actors.len() > MAX_SAVE_ACTORS {
        return Err(SaveGameError::Validation(format!(
            "retail savegame actor count {} exceeds {MAX_SAVE_ACTORS}",
            record.actors.len()
        )));
    }

    let mut total_bytes: usize = STREAM_HEAD_BYTES
        + SAVEGAME_HEAD_BYTES
        + SAVEGAME_INFO_BYTES
        + SAVEGAME_GAME_HEAD_BYTES;
    for len in [
        record.game_blob.len(),
        record.groups_blob.len(),
        record.follow_blob.len(),
    ] {
        total_bytes = total_bytes.checked_add(len).ok_or_else(|| {
            SaveGameError::StreamCipher("retail savegame size overflow".into())
        })?;
    }
    for actor in &record.actors {
        if actor.payload.len() > MAX_STREAM_RECORD_BYTES {
            return Err(SaveGameError::Validation(
                "retail savegame actor payload exceeds MAX_STREAM_RECORD_BYTES".into(),
            ));
        }
        total_bytes = total_bytes
            .checked_add(SAVEGAME_ACTOR_HEAD_BYTES)
            .and_then(|n| n.checked_add(actor.payload.len()))
            .ok_or_else(|| SaveGameError::StreamCipher("retail savegame size overflow".into()))?;
    }
    if total_bytes > MAX_STREAM_RECORD_BYTES {
        return Err(SaveGameError::StreamCipher(format!(
            "serialized retail savegame ({total_bytes} bytes) exceeds MAX_STREAM_RECORD_BYTES"
        )));
    }

    let mut file_head = record.file_head;
    file_head.magic = SAVEGAME_HEAD_MAGIC;
    file_head.version = SAVEGAME_VERSION;

    let mut game_head = record.game_head;
    game_head.size = record.game_blob.len() as u32;
    game_head.groups_size = record.groups_blob.len() as u32;
    game_head.follow_size = record.follow_blob.len() as u32;

    let mut stream = GStream::new();
    stream.set_params(SAVEGAME_MAGIC, true, false);
    let _ = stream.open_write();

    let mut out = Vec::with_capacity(total_bytes);
    for word in [SAVEGAME_MAGIC, 0u32, 1u32, 0u32, 0u32, 0u32] {
        out.extend_from_slice(&word.to_le_bytes());
    }

    write_stream_record(&mut out, &mut stream, &file_head.to_bytes());
    write_stream_record(&mut out, &mut stream, &record.info.to_bytes());
    write_stream_record(&mut out, &mut stream, &game_head.to_bytes());
    write_stream_record(&mut out, &mut stream, &record.game_blob);
    write_stream_record(&mut out, &mut stream, &record.groups_blob);
    write_stream_record(&mut out, &mut stream, &record.follow_blob);

    for actor in &record.actors {
        let mut head = actor.head;
        head.size = actor.payload.len() as u32;
        write_stream_record(&mut out, &mut stream, &head.to_bytes());
        write_stream_record(&mut out, &mut stream, &actor.payload);
    }

    Ok(out)
}

/// Decrypts and parses a retail PC `mafiaNNN.SSS` savegame file (`GAME 0x606150`)
/// record-by-record, validating `SAVEGAME_MAGIC`, `SAVEGAME_HEAD_MAGIC`,
/// `SAVEGAME_VERSION`, bounded section sizes, and every actor head + payload.
pub fn decode_retail_savegame_bytes(raw: &[u8]) -> Result<RetailSaveGameRecord, SaveGameError> {
    if raw.len() < STREAM_HEAD_BYTES {
        return Err(SaveGameError::Truncated(format!(
            "retail savegame truncated: {} bytes < {STREAM_HEAD_BYTES}-byte GStream header",
            raw.len()
        )));
    }
    if raw.len() > MAX_STREAM_RECORD_BYTES {
        return Err(SaveGameError::StreamCipher(format!(
            "retail savegame too large: {} bytes > {MAX_STREAM_RECORD_BYTES}",
            raw.len()
        )));
    }
    let stream_magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    if stream_magic != SAVEGAME_MAGIC {
        return Err(SaveGameError::InvalidMagic(format!(
            "wrong GStream magic 0x{stream_magic:08x} (expected 0x{SAVEGAME_MAGIC:08x})"
        )));
    }

    let mut stream = GStream::new();
    stream.set_params(SAVEGAME_MAGIC, true, false);
    let mut offset = STREAM_HEAD_BYTES;

    let head_bytes = read_stream_record(
        raw,
        &mut offset,
        &mut stream,
        SAVEGAME_HEAD_BYTES,
        "SaveGameFileHead",
    )?;
    let file_head = SaveGameFileHead::from_bytes(&head_bytes)
        .ok_or_else(|| SaveGameError::Validation("malformed SaveGameFileHead".into()))?;
    if file_head.magic != SAVEGAME_HEAD_MAGIC {
        return Err(SaveGameError::InvalidMagic(format!(
            "invalid SaveGameFileHead magic 0x{:08x} (expected 0x{SAVEGAME_HEAD_MAGIC:08x})",
            file_head.magic
        )));
    }
    if file_head.version != SAVEGAME_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported SaveGameFileHead version 0x{:x} (expected 0x{SAVEGAME_VERSION:x})",
            file_head.version
        )));
    }

    let info_bytes = read_stream_record(
        raw,
        &mut offset,
        &mut stream,
        SAVEGAME_INFO_BYTES,
        "SaveGameInfo",
    )?;
    let info = SaveGameInfo::from_bytes(&info_bytes)
        .ok_or_else(|| SaveGameError::Validation("malformed SaveGameInfo".into()))?;

    let game_head_bytes = read_stream_record(
        raw,
        &mut offset,
        &mut stream,
        SAVEGAME_GAME_HEAD_BYTES,
        "SaveGameGameHead",
    )?;
    let game_head = SaveGameGameHead::from_bytes(&game_head_bytes)
        .ok_or_else(|| SaveGameError::Validation("malformed SaveGameGameHead".into()))?;

    let game_blob = read_stream_record(
        raw,
        &mut offset,
        &mut stream,
        game_head.size as usize,
        "C_game::SaveGameSave",
    )?;
    let groups_blob = read_stream_record(
        raw,
        &mut offset,
        &mut stream,
        game_head.groups_size as usize,
        "ai_groups",
    )?;
    let follow_blob = read_stream_record(
        raw,
        &mut offset,
        &mut stream,
        game_head.follow_size as usize,
        "ai_follow_manager",
    )?;

    let mut actors = Vec::new();
    while offset < raw.len() {
        if actors.len() >= MAX_SAVE_ACTORS {
            return Err(SaveGameError::Validation(format!(
                "retail savegame actor count exceeds {MAX_SAVE_ACTORS}"
            )));
        }
        let actor_head_bytes = read_stream_record(
            raw,
            &mut offset,
            &mut stream,
            SAVEGAME_ACTOR_HEAD_BYTES,
            "SaveGameActorHead",
        )?;
        let head = SaveGameActorHead::from_bytes(&actor_head_bytes)
            .ok_or_else(|| SaveGameError::Validation("malformed SaveGameActorHead".into()))?;
        let payload = read_stream_record(
            raw,
            &mut offset,
            &mut stream,
            head.size as usize,
            "retail actor payload",
        )?;
        actors.push(RetailSaveActorRecord { head, payload });
    }

    Ok(RetailSaveGameRecord {
        file_head,
        info,
        game_head,
        game_blob,
        groups_blob,
        follow_blob,
        actors,
    })
}

// ============================================================================
// Retail C_game / C_actor / C_human / C_player / C_car Binary Payload Codecs
// ============================================================================

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let s = buf.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let s = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_i32_le(buf: &[u8], off: usize) -> Option<i32> {
    read_u32_le(buf, off).map(|v| v as i32)
}

fn read_f32_le(buf: &[u8], off: usize) -> Option<f32> {
    read_u32_le(buf, off).map(f32::from_bits)
}

fn read_vec3_le(buf: &[u8], off: usize) -> Option<[f32; 3]> {
    Some([
        read_f32_le(buf, off)?,
        read_f32_le(buf, off.checked_add(4)?)?,
        read_f32_le(buf, off.checked_add(8)?)?,
    ])
}

fn read_quat_wxyz_le(buf: &[u8], off: usize) -> Option<[f32; 4]> {
    Some([
        read_f32_le(buf, off)?,
        read_f32_le(buf, off.checked_add(4)?)?,
        read_f32_le(buf, off.checked_add(8)?)?,
        read_f32_le(buf, off.checked_add(12)?)?,
    ])
}

fn write_u16_at(buf: &mut [u8], off: usize, val: u16) {
    if let Some(dst) = buf.get_mut(off..off + 2) {
        dst.copy_from_slice(&val.to_le_bytes());
    }
}

fn write_u32_at(buf: &mut [u8], off: usize, val: u32) {
    if let Some(dst) = buf.get_mut(off..off + 4) {
        dst.copy_from_slice(&val.to_le_bytes());
    }
}

fn write_i32_at(buf: &mut [u8], off: usize, val: i32) {
    write_u32_at(buf, off, val as u32);
}

fn write_f32_at(buf: &mut [u8], off: usize, val: f32) {
    write_u32_at(buf, off, val.to_bits());
}

fn write_vec3_at(buf: &mut [u8], off: usize, v: [f32; 3]) {
    write_f32_at(buf, off, v[0]);
    write_f32_at(buf, off + 4, v[1]);
    write_f32_at(buf, off + 8, v[2]);
}

fn write_quat_wxyz_at(buf: &mut [u8], off: usize, q: [f32; 4]) {
    write_f32_at(buf, off, q[0]);
    write_f32_at(buf, off + 4, q[1]);
    write_f32_at(buf, off + 8, q[2]);
    write_f32_at(buf, off + 12, q[3]);
}

/// Converts yaw angle (radians around `+Y`, with `0` facing `+Z`) to LS3DF `S_quat` (WXYZ order).
fn yaw_to_quat_wxyz(yaw: f32) -> [f32; 4] {
    let half = yaw * 0.5;
    [half.cos(), 0.0, -half.sin(), 0.0]
}

/// Extracts yaw angle (radians around `+Y`, with `0` facing `+Z`) from an LS3DF `S_quat` (WXYZ order).
fn quat_wxyz_to_yaw(q: [f32; 4]) -> f32 {
    let [w, x, y, z] = q;
    if !w.is_finite() || !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return 0.0;
    }
    if w.abs() >= 1.0 {
        return 0.0;
    }
    let forward_x = 2.0 * (x * z - w * y);
    let forward_z = 1.0 - 2.0 * (y * y + x * x);
    let yaw = forward_x.atan2(forward_z);
    if yaw.is_finite() {
        yaw
    } else {
        0.0
    }
}

fn dir_to_yaw(dir: [f32; 3]) -> f32 {
    if !dir[0].is_finite() || !dir[2].is_finite() {
        return 0.0;
    }
    if dir[0] == 0.0 && dir[2] == 0.0 {
        return 0.0;
    }
    let yaw = dir[0].atan2(dir[2]);
    if yaw.is_finite() {
        yaw
    } else {
        0.0
    }
}

struct ParsedActorHeader {
    alive: bool,
    dead: bool,
    next_offset: usize,
}

fn parse_retail_actor_header(
    payload: &[u8],
    actor_type: i32,
) -> Result<ParsedActorHeader, SaveGameError> {
    if payload.len() < RETAIL_ACTOR_SAVEGAME_BYTES {
        return Err(SaveGameError::Truncated(
            "truncated S_actor_savegame header".into(),
        ));
    }
    if payload[0] != RETAIL_ACTOR_SAVEGAME_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported S_actor_savegame version {} (expected {RETAIL_ACTOR_SAVEGAME_VERSION})",
            payload[0]
        )));
    }
    let alive = payload[6] != 0;
    let dead = payload[7] != 0;
    let num_models = read_i32_le(payload, 9).unwrap_or(0);
    if num_models < 0 || num_models as usize > MAX_ACTOR_MODELS {
        return Err(SaveGameError::Validation(format!(
            "invalid S_actor_savegame num_models {num_models}"
        )));
    }
    let mut off = RETAIL_ACTOR_SAVEGAME_BYTES;
    if actor_type == ACTOR_CAR && num_models > 0 {
        for _ in 0..num_models {
            let file_len = read_u16_le(payload, off).ok_or_else(|| {
                SaveGameError::Truncated("truncated car model file length".into())
            })? as usize;
            off = off.checked_add(2).ok_or_else(|| {
                SaveGameError::Validation("offset overflow in car model attachment".into())
            })?;
            if file_len == 0 {
                continue;
            }
            off = off.checked_add(file_len).ok_or_else(|| {
                SaveGameError::Validation("offset overflow in car model file name".into())
            })?;
            let name_len = read_u16_le(payload, off).ok_or_else(|| {
                SaveGameError::Truncated("truncated car model name length".into())
            })? as usize;
            off = off
                .checked_add(2)
                .and_then(|n| n.checked_add(name_len))
                .ok_or_else(|| {
                    SaveGameError::Validation("offset overflow in car model name".into())
                })?;
            let parent_len = read_u16_le(payload, off).ok_or_else(|| {
                SaveGameError::Truncated("truncated car model parent length".into())
            })? as usize;
            off = off
                .checked_add(2)
                .and_then(|n| n.checked_add(parent_len))
                .and_then(|n| n.checked_add(12 + 12 + 16))
                .ok_or_else(|| {
                    SaveGameError::Validation("offset overflow in car model transform".into())
                })?;
            if off > payload.len() {
                return Err(SaveGameError::Truncated(
                    "truncated car model attachment record".into(),
                ));
            }
        }
    }
    Ok(ParsedActorHeader {
        alive,
        dead,
        next_offset: off,
    })
}

fn parse_actor_ref_name(payload: &[u8], off: &mut usize) -> Result<Option<String>, SaveGameError> {
    let len = read_i32_le(payload, *off)
        .ok_or_else(|| SaveGameError::Truncated("truncated Actor_SaveGame ref len".into()))?;
    let _actor_type = read_i32_le(payload, *off + 4)
        .ok_or_else(|| SaveGameError::Truncated("truncated Actor_SaveGame ref type".into()))?;
    *off = off
        .checked_add(8)
        .ok_or_else(|| SaveGameError::Validation("offset overflow in Actor_SaveGame ref".into()))?;
    if len == 0 {
        return Ok(None);
    }
    if len < 0 || len as usize > MAX_MISSION_NAME_BYTES {
        return Err(SaveGameError::Validation(format!(
            "invalid Actor_SaveGame ref length {len}"
        )));
    }
    let end = off
        .checked_add(len as usize)
        .ok_or_else(|| SaveGameError::Validation("offset overflow in Actor_SaveGame name".into()))?;
    let raw = payload
        .get(*off..end)
        .ok_or_else(|| SaveGameError::Truncated("truncated Actor_SaveGame ref name".into()))?;
    *off = end;
    let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let name = String::from_utf8_lossy(&raw[..nul]).trim().to_string();
    if name.is_empty() {
        Ok(None)
    } else {
        Ok(Some(name))
    }
}

struct ParsedHumanState {
    pos: [f32; 3],
    yaw: f32,
    health: f32,
    max_health: f32,
    alive: bool,
    dead: bool,
    in_car: bool,
    car_name: Option<String>,
    active_weapon_id: u16,
    holstered: bool,
    weapon_slots: [(u32, u32); BINARY_WEAPON_SLOTS],
    slot_weapon_ids: [u16; BINARY_WEAPON_SLOTS],
    unlocked_weapons_mask: u32,
    active_slot: u8,
}

fn parse_retail_human_payload(
    payload: &[u8],
    actor_type: i32,
    expect_player_tail: bool,
) -> Result<ParsedHumanState, SaveGameError> {
    let actor_hdr = parse_retail_actor_header(payload, actor_type)?;
    let human_off = actor_hdr.next_offset;
    let human_end = human_off
        .checked_add(RETAIL_HUMAN_SAVEGAME_BYTES)
        .ok_or_else(|| SaveGameError::Validation("offset overflow in S_human_savegame".into()))?;
    let h = payload
        .get(human_off..human_end)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_human_savegame record".into()))?;
    if h[0] != RETAIL_HUMAN_SAVEGAME_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported S_human_savegame version {} (expected {RETAIL_HUMAN_SAVEGAME_VERSION})",
            h[0]
        )));
    }

    let pos = read_vec3_le(h, 0x01)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_human_savegame.pos".into()))?;
    check_finite_vec3(pos, "retail_human.pos")?;
    let dir = read_vec3_le(h, 0x0d)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_human_savegame.dir".into()))?;
    check_finite_vec3(dir, "retail_human.dir")?;
    let yaw = dir_to_yaw(dir);
    let action_state = read_u16_le(h, 0x6d).unwrap_or(HUMAN_ACTION_STAND);
    let energy = read_f32_le(h, 0xe5 + 4).unwrap_or(100.0);
    let max_energy = read_f32_le(h, 0x125 + 4).unwrap_or(100.0);
    check_finite(energy, "retail_human.energy")?;
    check_finite(max_energy, "retail_human.max_energy")?;

    let mut off = human_end;
    let car_name = parse_actor_ref_name(payload, &mut off)?;
    let _using_car = parse_actor_ref_name(payload, &mut off)?;

    // Parse G_Inventory (4-byte flags + 12 * 16-byte S_GameItem).
    let inv_end = off
        .checked_add(RETAIL_INVENTORY_SAVE_BYTES)
        .ok_or_else(|| SaveGameError::Validation("offset overflow in G_Inventory".into()))?;
    let inv = payload
        .get(off..inv_end)
        .ok_or_else(|| SaveGameError::Truncated("truncated G_Inventory save record".into()))?;
    off = inv_end;

    let inv_flags = read_u32_le(inv, 0).unwrap_or(0);
    let mut weapon_slots = [(0u32, 0u32); BINARY_WEAPON_SLOTS];
    let mut slot_weapon_ids = [0u16; BINARY_WEAPON_SLOTS];
    let mut unlocked_weapons_mask = 0u32;
    let mut active_slot = 0u8;
    let mut active_weapon_id = 0u16;
    let mut holstered = true;

    // Item order in S_inventory_save: right_hand (0), car_item (1), pockets[0..5] (2..7),
    // big_weapon (7), items[0..4] (8..12).
    for item_idx in 0..12usize {
        let item_off = 4 + item_idx * 16;
        let id = read_u16_le(inv, item_off).unwrap_or(0);
        if id == 0 {
            continue;
        }
        let ammo_loaded = read_i32_le(inv, item_off + 4).unwrap_or(0).max(0) as u32;
        let ammo_spare = read_i32_le(inv, item_off + 8).unwrap_or(0).max(0) as u32;
        if item_idx == 0 {
            active_weapon_id = id;
            holstered = false;
        }
        if let Some(spec) = mafia_weapon_spec(id) {
            let slot = spec.slot_index;
            if slot < BINARY_WEAPON_SLOTS {
                weapon_slots[slot] = (ammo_loaded, ammo_spare);
                slot_weapon_ids[slot] = id;
                unlocked_weapons_mask |= weapon_unlock_bit(id);
                if item_idx == 0 {
                    active_slot = slot as u8;
                }
            }
        }
    }

    if expect_player_tail {
        let player_end = off
            .checked_add(RETAIL_PLAYER_SAVEGAME_BYTES)
            .ok_or_else(|| {
                SaveGameError::Validation("offset overflow in S_player_savegame".into())
            })?;
        let p = payload
            .get(off..player_end)
            .ok_or_else(|| SaveGameError::Truncated("truncated S_player_savegame record".into()))?;
        if p[0] != RETAIL_PLAYER_SAVEGAME_VERSION {
            return Err(SaveGameError::UnsupportedVersion(format!(
                "unsupported S_player_savegame version {} (expected {RETAIL_PLAYER_SAVEGAME_VERSION})",
                p[0]
            )));
        }
    }

    let in_car = car_name.is_some()
        || action_state == HUMAN_ACTION_CAR
        || (inv_flags & SAVE_INVENTORY_IN_CAR) != 0;

    Ok(ParsedHumanState {
        pos,
        yaw,
        health: energy,
        max_health: max_energy,
        alive: actor_hdr.alive,
        dead: actor_hdr.dead,
        in_car,
        car_name,
        active_weapon_id,
        holstered,
        weapon_slots,
        slot_weapon_ids,
        unlocked_weapons_mask,
        active_slot,
    })
}

fn parse_retail_car_payload(payload: &[u8]) -> Result<BinaryCarState, SaveGameError> {
    let actor_hdr = parse_retail_actor_header(payload, ACTOR_CAR)?;
    let veh_off = actor_hdr.next_offset;
    let veh_head_end = veh_off
        .checked_add(RETAIL_VEHICLE_STATE_HEAD_BYTES)
        .ok_or_else(|| SaveGameError::Validation("offset overflow in S_VEHICLE_STATE".into()))?;
    let v = payload
        .get(veh_off..veh_head_end)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_VEHICLE_STATE record".into()))?;
    let veh_ver = read_i32_le(v, 0x00).unwrap_or(0);
    if veh_ver != RETAIL_VEHICLE_STATE_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported S_VEHICLE_STATE version {veh_ver} (expected {RETAIL_VEHICLE_STATE_VERSION})"
        )));
    }
    let veh_size = read_u32_le(v, 0x04).unwrap_or(0) as usize;
    if veh_size < RETAIL_VEHICLE_STATE_HEAD_BYTES {
        return Err(SaveGameError::Validation(format!(
            "invalid S_VEHICLE_STATE size {veh_size} (< {RETAIL_VEHICLE_STATE_HEAD_BYTES})"
        )));
    }
    let veh_end = veh_off
        .checked_add(veh_size)
        .ok_or_else(|| SaveGameError::Validation("offset overflow in S_VEHICLE_STATE size".into()))?;
    if veh_end > payload.len() {
        return Err(SaveGameError::Truncated(
            "truncated S_VEHICLE_STATE variable tables".into(),
        ));
    }

    let pos = read_vec3_le(v, 0x08)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_VEHICLE_STATE.pos".into()))?;
    check_finite_vec3(pos, "retail_car.pos")?;
    let rot = read_quat_wxyz_le(v, 0x14)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_VEHICLE_STATE.rot".into()))?;
    let yaw = quat_wxyz_to_yaw(rot);
    let vel = read_vec3_le(v, 0x24)
        .ok_or_else(|| SaveGameError::Truncated("truncated S_VEHICLE_STATE.velocity".into()))?;
    check_finite_vec3(vel, "retail_car.velocity")?;
    let speed_mps = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
    check_finite(speed_mps, "retail_car.speed_mps")?;

    let lights = read_u32_le(v, 0x45).unwrap_or(0);
    let motor_energy = read_f32_le(v, 0x8d).unwrap_or(100.0);
    let speed_limit = read_f32_le(v, 0xd7).unwrap_or(1000.0);
    let tank_fuel = read_f32_le(v, 0x130).unwrap_or(100.0);
    check_finite(motor_energy, "retail_car.motor_energy")?;
    check_finite(speed_limit, "retail_car.speed_limit")?;
    check_finite(tank_fuel, "retail_car.tank_fuel")?;

    let mut car_health = motor_energy.clamp(0.0, 100.0);
    if let Some(car_tail) = payload.get(veh_end..veh_end + RETAIL_CAR_SAVEGAME_BYTES) {
        let car_ver = read_u16_le(car_tail, 0).unwrap_or(0);
        if car_ver != RETAIL_CAR_SAVEGAME_VERSION {
            return Err(SaveGameError::UnsupportedVersion(format!(
                "unsupported S_car_savegame version {car_ver} (expected {RETAIL_CAR_SAVEGAME_VERSION})"
            )));
        }
        // car_energy_block at 0x63..0x7b: car_energy_params (x, y, z) + absorb_pct + car_energy
        let max_energy = read_f32_le(car_tail, 0x63 + 8).unwrap_or(0.0);
        let cur_energy = read_f32_le(car_tail, 0x63 + 16).unwrap_or(0.0);
        if max_energy.is_finite() && cur_energy.is_finite() && max_energy > 0.0 {
            car_health = ((cur_energy / max_energy) * 100.0).clamp(0.0, 100.0);
        }
    }

    Ok(BinaryCarState {
        pos,
        yaw,
        car_health,
        car_fuel: tank_fuel.max(0.0),
        speed_mps,
        headlights_on: (lights & VLIGHT_MAIN) != 0,
        speed_limiter_on: speed_limit > 0.0 && speed_limit <= 800.0,
    })
}

fn format_retail_garage_descriptor(desc: u32) -> String {
    let clean = desc & !CAR_LEVEL_MASK;
    let index = clean & 0xffff;
    let variant = (clean >> 24) & 0xff;
    format!("retail_car_{index:04x}_v{variant}")
}

fn parse_retail_garage_descriptor(name: &str, fallback_slot: usize) -> u32 {
    if let Some(desc) = name
        .trim()
        .strip_prefix("retail_car_")
        .and_then(|rest| rest.split_once("_v"))
        .and_then(|(idx_hex, var_str)| {
            let idx = u32::from_str_radix(idx_hex, 16).ok()?;
            let var = var_str.parse::<u32>().ok()?;
            Some((idx & 0xffff) | ((var & 0xff) << 24))
        })
    {
        return desc;
    }
    // Deterministic non-zero 16-bit car index for LHR garage car IDs.
    let mut hash: u32 = 2166136261;
    for byte in name.trim().as_bytes() {
        hash ^= u32::from(byte.to_ascii_lowercase());
        hash = hash.wrapping_mul(16777619);
    }
    let idx = hash & 0x7fff;
    if idx == 0 {
        (fallback_slot as u32) + 1
    } else {
        idx
    }
}

/// Converts a decoded retail PC [`RetailSaveGameRecord`] into a validated host
/// [`BinarySaveSnapshot`], mapping mission metadata, play time, health, garage cars,
/// score/cash, player/car transforms, weapons, and NPC entities.
pub fn import_retail_savegame_to_snapshot(
    record: &RetailSaveGameRecord,
) -> Result<BinarySaveSnapshot, SaveGameError> {
    if record.file_head.magic != SAVEGAME_HEAD_MAGIC {
        return Err(SaveGameError::InvalidMagic(format!(
            "invalid SaveGameFileHead magic 0x{:08x} (expected 0x{SAVEGAME_HEAD_MAGIC:08x})",
            record.file_head.magic
        )));
    }
    if record.file_head.version != SAVEGAME_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported SaveGameFileHead version 0x{:x} (expected 0x{SAVEGAME_VERSION:x})",
            record.file_head.version
        )));
    }

    let mission_name = record.game_head.mission_str().trim().to_string();
    if mission_name.is_empty()
        || mission_name.len() > MAX_MISSION_NAME_BYTES
        || mission_name.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return Err(SaveGameError::Validation(
            "invalid or empty retail SaveGameGameHead.mission".into(),
        ));
    }

    if is_lhrg_game_blob(&record.game_blob) {
        return Err(SaveGameError::Validation(
            "record contains an LHRG game blob rather than a retail C_game blob".into(),
        ));
    }

    // Parse S_game_savegame (if present).
    let mut elapsed_ms = record.info.play_time;
    let mut cash_usd = 0i32;
    let mut active_timer_ms: Option<u32> = None;

    if !record.game_blob.is_empty() {
        if record.game_blob.len() < RETAIL_GAME_SAVEGAME_BYTES {
            return Err(SaveGameError::Truncated(format!(
                "truncated retail S_game_savegame ({} bytes < {RETAIL_GAME_SAVEGAME_BYTES})",
                record.game_blob.len()
            )));
        }
        if record.game_blob[0] != RETAIL_GAME_SAVEGAME_VERSION {
            return Err(SaveGameError::UnsupportedVersion(format!(
                "unsupported retail S_game_savegame version {} (expected {RETAIL_GAME_SAVEGAME_VERSION})",
                record.game_blob[0]
            )));
        }
        let game_time = read_i32_le(&record.game_blob, 0x01).unwrap_or(0);
        if elapsed_ms == 0 && game_time > 0 {
            elapsed_ms = game_time as u32;
        }
        if record.game_blob[0x0d] != 0 {
            let h = read_u32_le(&record.game_blob, 0x12).unwrap_or(0);
            let m = read_u32_le(&record.game_blob, 0x16).unwrap_or(0);
            let s = read_u32_le(&record.game_blob, 0x1a).unwrap_or(0);
            let secs = h
                .saturating_mul(3600)
                .saturating_add(m.saturating_mul(60))
                .saturating_add(s);
            active_timer_ms = Some(secs.saturating_mul(1000));
        }
        if record.game_blob[0x3e] != 0 {
            cash_usd = read_i32_le(&record.game_blob, 0x3f).unwrap_or(0);
        }
    }

    // Map garage cars (preserving order, deduplicated).
    let mut garage_cars = Vec::new();
    let mut seen_garage = HashSet::new();
    for &raw_desc in &record.game_head.garage_cars {
        let desc = raw_desc & !CAR_LEVEL_MASK;
        if desc == 0 || garage_cars.len() >= MAX_GARAGE_CARS {
            continue;
        }
        let id = format_retail_garage_descriptor(desc);
        if seen_garage.insert(id.clone()) {
            garage_cars.push(id);
        }
    }

    // Extract player, vehicle, and NPC entity states from retail actor payloads.
    let mut player = BinaryPlayerState {
        health: record.info.health.min(100) as i32,
        max_health: 100,
        ..BinaryPlayerState::default()
    };
    let mut player_car_name: Option<String> = None;
    let mut parsed_cars: Vec<(String, BinaryCarState)> = Vec::new();
    let mut entities: Vec<BinaryEntityActorState> = Vec::new();
    let mut unlocked_weapons_mask = 0u32;
    let mut slot_weapon_ids = [0u16; BINARY_WEAPON_SLOTS];

    for actor in &record.actors {
        match actor.head.actor_type {
            ACTOR_PLAYER => {
                let parsed = parse_retail_human_payload(&actor.payload, ACTOR_PLAYER, true)?;
                let max_hp = if parsed.max_health > 0.0 {
                    parsed.max_health.round().clamp(1.0, 1000.0) as i32
                } else {
                    100
                };
                let mut hp = if parsed.max_health > 0.0 {
                    parsed.health.round().clamp(0.0, max_hp as f32) as i32
                } else {
                    record.info.health.min(100) as i32
                };
                if parsed.alive && !parsed.dead && hp == 0 {
                    hp = 1;
                }
                player = BinaryPlayerState {
                    pos: parsed.pos,
                    yaw: parsed.yaw,
                    health: hp,
                    max_health: max_hp,
                    active_slot: parsed.active_slot,
                    holstered: parsed.holstered,
                    in_car: parsed.in_car,
                    weapon_slots: parsed.weapon_slots,
                };
                player_car_name = parsed.car_name;
                unlocked_weapons_mask = parsed.unlocked_weapons_mask;
                slot_weapon_ids = parsed.slot_weapon_ids;
            }
            ACTOR_CAR => {
                if let Ok(car_state) = parse_retail_car_payload(&actor.payload) {
                    parsed_cars.push((actor.head.name_str(), car_state));
                }
            }
            ACTOR_ENTITY => {
                if entities.len() >= MAX_WORLD_ENTITIES {
                    continue;
                }
                if let Ok(parsed) =
                    parse_retail_human_payload(&actor.payload, ACTOR_ENTITY, false)
                {
                    let frame_name = actor.head.name_str();
                    if !frame_name.trim().is_empty() {
                        entities.push(BinaryEntityActorState {
                            frame_name,
                            pos: parsed.pos,
                            yaw: parsed.yaw,
                            health: parsed.health.max(0.0),
                            ai_state: 0,
                            ai_substate: 0,
                            active_weapon_id: u32::from(parsed.active_weapon_id),
                            dead: parsed.dead || !parsed.alive,
                            in_car_name: parsed.car_name,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    let car = if let Some(ref target_name) = player_car_name {
        parsed_cars
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(target_name))
            .or_else(|| parsed_cars.first())
            .map(|(_, state)| *state)
    } else {
        parsed_cars.first().map(|(_, state)| *state)
    };

    let world_state = if !entities.is_empty() || active_timer_ms.is_some() {
        Some(BinaryWorldActorState {
            entities,
            active_timer_ms,
            ..BinaryWorldActorState::default()
        })
    } else {
        None
    };

    let snapshot = BinarySaveSnapshot {
        mission_name,
        elapsed_ms,
        cash_usd,
        player,
        car,
        extensions: BinarySaveExtensions {
            garage_cars,
            unlocked_weapons_mask,
            slot_weapon_ids,
            world_state,
            ..BinarySaveExtensions::default()
        },
        ..BinarySaveSnapshot::default()
    };

    validate_snapshot(&snapshot)?;
    Ok(snapshot)
}

fn encode_retail_actor_header(
    act_state: u8,
    number: i32,
    alive: bool,
    dead: bool,
    frame_on: bool,
) -> [u8; RETAIL_ACTOR_SAVEGAME_BYTES] {
    let mut out = [0u8; RETAIL_ACTOR_SAVEGAME_BYTES];
    out[0] = RETAIL_ACTOR_SAVEGAME_VERSION;
    out[1] = act_state;
    write_i32_at(&mut out, 2, number);
    out[6] = u8::from(alive);
    out[7] = u8::from(dead);
    out[8] = u8::from(frame_on);
    write_i32_at(&mut out, 9, 0); // num_models = 0
    out
}

fn push_actor_ref(out: &mut Vec<u8>, name: Option<&str>, actor_type: i32) {
    match name {
        Some(n) if !n.is_empty() => {
            let bytes = n.as_bytes();
            let len = (bytes.len() + 1) as i32;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&actor_type.to_le_bytes());
            out.extend_from_slice(bytes);
            out.push(0);
        }
        _ => {
            out.extend_from_slice(&0i32.to_le_bytes());
            out.extend_from_slice(&0i32.to_le_bytes());
        }
    }
}

fn encode_retail_game_blob(snapshot: &BinarySaveSnapshot) -> Vec<u8> {
    let mut buf = vec![0u8; RETAIL_GAME_SAVEGAME_BYTES + 4 + 4];
    buf[0x00] = RETAIL_GAME_SAVEGAME_VERSION;
    write_i32_at(&mut buf, 0x01, snapshot.elapsed_ms as i32);
    write_i32_at(&mut buf, 0x05, (snapshot.elapsed_ms / 16) as i32);
    write_i32_at(&mut buf, 0x09, 0); // mission_number

    if let Some(timer_ms) = snapshot
        .extensions
        .world_state
        .as_ref()
        .and_then(|w| w.active_timer_ms)
    {
        let total_secs = timer_ms / 1000;
        buf[0x0d] = 1;
        write_u32_at(&mut buf, 0x0e, 1000);
        write_u32_at(&mut buf, 0x12, total_secs / 3600);
        write_u32_at(&mut buf, 0x16, (total_secs % 3600) / 60);
        write_u32_at(&mut buf, 0x1a, total_secs % 60);
    }

    write_i32_at(&mut buf, 0x36, -1); // city_music
    write_i32_at(&mut buf, 0x3a, -1); // city_music_old
    buf[0x3e] = u8::from(snapshot.cash_usd != 0);
    write_i32_at(&mut buf, 0x3f, snapshot.cash_usd);

    // S_sledovacka_savegame_head (version = 6, num = 0)
    write_u16_at(
        &mut buf,
        RETAIL_GAME_SAVEGAME_BYTES,
        RETAIL_SLEDOVACKA_SAVEGAME_VERSION,
    );
    write_u16_at(&mut buf, RETAIL_GAME_SAVEGAME_BYTES + 2, 0);

    // C_using_object count (0)
    write_i32_at(&mut buf, RETAIL_GAME_SAVEGAME_BYTES + 4, 0);
    buf
}

fn encode_retail_car_payload(car: &BinaryCarState, actor_number: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        RETAIL_ACTOR_SAVEGAME_BYTES + RETAIL_VEHICLE_STATE_HEAD_BYTES + RETAIL_CAR_SAVEGAME_BYTES,
    );
    let alive = car.car_health > 0.0;
    out.extend_from_slice(&encode_retail_actor_header(0, actor_number, alive, !alive, true));

    let mut veh = vec![0u8; RETAIL_VEHICLE_STATE_HEAD_BYTES];
    write_i32_at(&mut veh, 0x00, RETAIL_VEHICLE_STATE_VERSION);
    write_u32_at(&mut veh, 0x04, RETAIL_VEHICLE_STATE_HEAD_BYTES as u32);
    write_vec3_at(&mut veh, 0x08, car.pos);
    write_quat_wxyz_at(&mut veh, 0x14, yaw_to_quat_wxyz(car.yaw));
    let velocity = [car.yaw.sin() * car.speed_mps, 0.0, car.yaw.cos() * car.speed_mps];
    write_vec3_at(&mut veh, 0x24, velocity);
    if car.headlights_on {
        write_u32_at(&mut veh, 0x45, VLIGHT_MAIN);
    }
    write_f32_at(&mut veh, 0x89, 1.0); // motor_power_factor
    write_f32_at(&mut veh, 0x8d, car.car_health.clamp(0.0, 100.0)); // motor_energy
    write_f32_at(&mut veh, 0x91, 100.0); // gearbox_energy
    write_f32_at(
        &mut veh,
        0xd7,
        if car.speed_limiter_on { 16.0 } else { 1000.0 },
    );
    veh[0xe3] = 1; // auto_gearing
    write_f32_at(&mut veh, 0x116, 1200.0); // mass
    veh[0x12f] = 1; // engine_on
    write_f32_at(&mut veh, 0x130, car.car_fuel.max(0.0)); // tank_fuel
    out.extend_from_slice(&veh);

    let mut car_tail = vec![0u8; RETAIL_CAR_SAVEGAME_BYTES];
    write_u16_at(&mut car_tail, 0x00, RETAIL_CAR_SAVEGAME_VERSION);
    write_f32_at(&mut car_tail, 0x35, 1.0); // driver_power_coeff
    write_f32_at(&mut car_tail, 0x39, 1.0); // slope_power_coeff
    write_f32_at(&mut car_tail, 0x55, 1000.0); // max_cut_time
    // car_energy_block at 0x63..0x7b
    write_vec3_at(&mut car_tail, 0x63, [10_000.0, 1_000.0, 100.0]);
    write_f32_at(&mut car_tail, 0x63 + 12, 0.0); // car_absorb_pct
    write_f32_at(&mut car_tail, 0x63 + 16, car.car_health.clamp(0.0, 100.0));
    out.extend_from_slice(&car_tail);
    out
}

fn write_game_item(inv: &mut [u8], slot_idx: usize, id: u16, loaded: u32, spare: u32) {
    let off = 4 + slot_idx * 16;
    if off + 16 <= inv.len() {
        write_u16_at(inv, off, id);
        write_u16_at(inv, off + 2, 0);
        write_i32_at(inv, off + 4, loaded.min(i32::MAX as u32) as i32);
        write_i32_at(inv, off + 8, spare.min(i32::MAX as u32) as i32);
        write_u32_at(inv, off + 12, 0);
    }
}

fn encode_retail_player_payload(
    snapshot: &BinarySaveSnapshot,
    actor_number: i32,
    car_frame_name: Option<&str>,
) -> Vec<u8> {
    let player = &snapshot.player;
    let alive = player.health > 0;
    let mut out = Vec::with_capacity(
        RETAIL_ACTOR_SAVEGAME_BYTES
            + RETAIL_HUMAN_SAVEGAME_BYTES
            + 32
            + RETAIL_INVENTORY_SAVE_BYTES
            + RETAIL_PLAYER_SAVEGAME_BYTES,
    );
    out.extend_from_slice(&encode_retail_actor_header(
        0,
        actor_number,
        alive,
        !alive,
        true,
    ));

    let mut human = vec![0u8; RETAIL_HUMAN_SAVEGAME_BYTES];
    human[0x00] = RETAIL_HUMAN_SAVEGAME_VERSION;
    write_vec3_at(&mut human, 0x01, player.pos);
    write_vec3_at(&mut human, 0x0d, [player.yaw.sin(), 0.0, player.yaw.cos()]);
    write_i32_at(&mut human, 0x21, if player.in_car { 0 } else { -1 }); // seat
    write_u16_at(
        &mut human,
        0x6d,
        if player.in_car {
            HUMAN_ACTION_CAR
        } else {
            HUMAN_ACTION_STAND
        },
    );
    let max_hp = player.max_health.max(1) as f32;
    let cur_hp = player.health.clamp(0, player.max_health.max(1)) as f32;
    write_f32_at(&mut human, 0xe5 + 4, cur_hp);
    write_f32_at(&mut human, 0x125 + 4, max_hp);
    out.extend_from_slice(&human);

    push_actor_ref(&mut out, if player.in_car { car_frame_name } else { None }, ACTOR_CAR);
    push_actor_ref(&mut out, None, 0);

    // G_Inventory
    let mut inv = vec![0u8; RETAIL_INVENTORY_SAVE_BYTES];
    let inv_flags = 1u32 | if player.in_car { SAVE_INVENTORY_IN_CAR } else { 0 };
    write_u32_at(&mut inv, 0, inv_flags);

    let active_slot = (player.active_slot as usize).min(BINARY_WEAPON_SLOTS - 1);
    let mut next_pocket = 2usize; // S_inventory_save slots 2..7 are pockets[0..5]
    for (slot, (&(loaded, spare), &explicit_id)) in player
        .weapon_slots
        .iter()
        .zip(&snapshot.extensions.slot_weapon_ids)
        .enumerate()
    {
        let item_id = if explicit_id != 0 {
            explicit_id
        } else if loaded > 0 || spare > 0 || (!player.holstered && slot == active_slot) {
            default_item_id_for_slot(slot)
        } else {
            0
        };
        if item_id == 0 {
            continue;
        }
        if !player.holstered && slot == active_slot {
            write_game_item(&mut inv, 0, item_id, loaded, spare);
        } else if next_pocket < 7 {
            write_game_item(&mut inv, next_pocket, item_id, loaded, spare);
            next_pocket += 1;
        } else {
            write_game_item(&mut inv, 7, item_id, loaded, spare);
        }
    }
    out.extend_from_slice(&inv);

    // S_player_savegame
    let mut tail = vec![0u8; RETAIL_PLAYER_SAVEGAME_BYTES];
    tail[0x00] = RETAIL_PLAYER_SAVEGAME_VERSION;
    write_u16_at(&mut tail, 0x01, 0xffff); // primary_controls
    write_f32_at(&mut tail, 0x0f, 1.0); // fade_alpha
    write_f32_at(&mut tail, 0x13, 1.0); // fade_target
    tail[0x20] = 1; // always_run
    out.extend_from_slice(&tail);
    out
}

fn encode_retail_entity_payload(entity: &BinaryEntityActorState, actor_number: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(
        RETAIL_ACTOR_SAVEGAME_BYTES + RETAIL_HUMAN_SAVEGAME_BYTES + 16 + RETAIL_INVENTORY_SAVE_BYTES,
    );
    out.extend_from_slice(&encode_retail_actor_header(
        0,
        actor_number,
        !entity.dead,
        entity.dead,
        true,
    ));

    let mut human = vec![0u8; RETAIL_HUMAN_SAVEGAME_BYTES];
    human[0x00] = RETAIL_HUMAN_SAVEGAME_VERSION;
    write_vec3_at(&mut human, 0x01, entity.pos);
    write_vec3_at(&mut human, 0x0d, [entity.yaw.sin(), 0.0, entity.yaw.cos()]);
    write_i32_at(
        &mut human,
        0x21,
        if entity.in_car_name.is_some() { 0 } else { -1 },
    );
    write_u16_at(
        &mut human,
        0x6d,
        if entity.in_car_name.is_some() {
            HUMAN_ACTION_CAR
        } else {
            HUMAN_ACTION_STAND
        },
    );
    write_f32_at(&mut human, 0xe5 + 4, entity.health.max(0.0));
    write_f32_at(&mut human, 0x125 + 4, entity.health.max(100.0));
    out.extend_from_slice(&human);

    push_actor_ref(&mut out, entity.in_car_name.as_deref(), ACTOR_CAR);
    push_actor_ref(&mut out, None, 0);

    let mut inv = vec![0u8; RETAIL_INVENTORY_SAVE_BYTES];
    write_u32_at(
        &mut inv,
        0,
        1u32 | if entity.in_car_name.is_some() {
            SAVE_INVENTORY_IN_CAR
        } else {
            0
        },
    );
    if entity.active_weapon_id > 0 && entity.active_weapon_id <= u32::from(u16::MAX) {
        write_game_item(&mut inv, 0, entity.active_weapon_id as u16, 0, 0);
    }
    out.extend_from_slice(&inv);
    out
}

fn make_actor_record(
    name: &str,
    model: &str,
    actor_type: i32,
    garage_slot: u32,
    payload: Vec<u8>,
) -> RetailSaveActorRecord {
    let mut head = SaveGameActorHead {
        actor_type,
        size: payload.len() as u32,
        garage_slot,
        ..SaveGameActorHead::default()
    };
    copy_c_str(&mut head.name, name);
    copy_c_str(&mut head.model, model);
    RetailSaveActorRecord { head, payload }
}

/// Converts a host [`BinarySaveSnapshot`] into a valid retail PC `Game.exe`
/// [`RetailSaveGameRecord`] (`G_SaveGame_FileHead`, `G_SaveGame_Info`,
/// `G_SaveGame_GameHead`, `C_game` payload, and `ACTOR_CAR` + `ACTOR_PLAYER` +
/// `ACTOR_ENTITY` records in authentic retail order).
pub fn export_snapshot_to_retail_savegame(
    snapshot: &BinarySaveSnapshot,
) -> Result<RetailSaveGameRecord, SaveGameError> {
    validate_snapshot(snapshot)?;

    let file_head = SaveGameFileHead {
        magic: SAVEGAME_HEAD_MAGIC,
        version: SAVEGAME_VERSION,
        number: 0,
        unknown_c: [0u8; 8],
        mission_name_id: TEXT_SAVEGAME_NAMES,
    };

    let health_pct = if snapshot.player.max_health > 0 {
        let pct =
            (snapshot.player.health.max(0) as f32 / snapshot.player.max_health as f32) * 100.0;
        let rounded = pct.round().clamp(0.0, 100.0) as u32;
        if snapshot.player.health > 0 && rounded < 1 {
            1
        } else {
            rounded
        }
    } else {
        snapshot.player.health.clamp(0, 100) as u32
    };

    let info = SaveGameInfo {
        number: 0,
        unknown_4: 0,
        time: 0,
        date: 0,
        health: health_pct,
        play_time: snapshot.elapsed_ms,
        unknown_18: 0,
        steal_cars: 0,
    };

    let game_blob = encode_retail_game_blob(snapshot);
    let trimmed_mission = snapshot.mission_name.trim();
    let freeride_active = u32::from(
        trimmed_mission.to_ascii_lowercase().starts_with("free")
            || trimmed_mission.eq_ignore_ascii_case("EXTREME"),
    );

    let mut game_head = SaveGameGameHead {
        size: game_blob.len() as u32,
        groups_size: 0,
        follow_size: 0,
        freeride_active,
        freeride_police_density: 1.0,
        freeride_traffic_density: 1.0,
        freeride_pedestrian_density: 1.0,
        ..SaveGameGameHead::default()
    };
    copy_c_str(&mut game_head.mission, trimmed_mission);
    for (slot, car_name) in snapshot
        .extensions
        .garage_cars
        .iter()
        .take(MAX_GARAGE_CARS)
        .enumerate()
    {
        let desc = parse_retail_garage_descriptor(car_name, slot) & !CAR_LEVEL_MASK;
        game_head.garage_cars[slot] = desc;
        game_head.shown_cars[slot] = desc;
    }

    // Retail order: ACTOR_CAR / ACTOR_RAILWAY first, then ACTOR_PLAYER & other actors.
    let mut actors = Vec::new();
    let mut next_number = 1i32;

    let car_name = if let Some(ref car) = snapshot.car {
        let payload = encode_retail_car_payload(car, next_number);
        next_number += 1;
        actors.push(make_actor_record(
            "player_car",
            "car.i3d",
            ACTOR_CAR,
            u32::MAX,
            payload,
        ));
        Some("player_car")
    } else {
        None
    };

    let player_payload = encode_retail_player_payload(snapshot, next_number, car_name);
    next_number += 1;
    actors.push(make_actor_record(
        "tommy",
        "tommy.i3d",
        ACTOR_PLAYER,
        u32::MAX,
        player_payload,
    ));

    if let Some(ref world) = snapshot.extensions.world_state {
        for entity in &world.entities {
            if actors.len() >= MAX_SAVE_ACTORS {
                break;
            }
            let payload = encode_retail_entity_payload(entity, next_number);
            next_number += 1;
            actors.push(make_actor_record(
                &entity.frame_name,
                "enemy.i3d",
                ACTOR_ENTITY,
                u32::MAX,
                payload,
            ));
        }
    }

    Ok(RetailSaveGameRecord {
        file_head,
        info,
        game_head,
        game_blob,
        groups_blob: Vec::new(),
        follow_blob: Vec::new(),
        actors,
    })
}

/// Returns `true` for actor types emitted first in retail `Game.exe` savegame
/// actor ordering (`ACTOR_CAR` and `ACTOR_RAILWAY`, `G_LoadSaveClass::SaveGameSave`).
pub const fn is_retail_priority_actor(actor_type: i32) -> bool {
    actor_type == ACTOR_CAR || actor_type == ACTOR_RAILWAY
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binary_savegame::{
        decode_binary_savegame_bytes_typed,
        profile::{read_retail_profile_typed, write_retail_profile_typed},
        tests::unique_test_dir,
    };
    use crate::combat_gameplay::{
        GAMEITEM_COLT_1911, GAMEITEM_PUMP_SHOTGUN, GAMEITEM_THOMPSON_1928,
    };
    use std::fs;

    #[test]
    fn retail_profile_1052_byte_round_trip_and_defaults_match_game_exe() {
        let mut profile = RetailProfileFile::default_for(0, "Tommy Angelo");
        assert_eq!(profile.head.magic, PROFILE_MAGIC);
        assert_eq!(profile.head.version, PROFILE_VERSION);
        assert_eq!(profile.head.number, 0);
        assert_eq!(profile.head.name_str(), "Tommy Angelo");
        assert_eq!(profile.head.race_cars, 1);
        assert_eq!(profile.head.freeride_enabled, 0);
        assert_eq!(profile.settings.camera, 1);
        assert_eq!(profile.settings.car_camera, 7);
        assert!((profile.settings.get_speech_volume() - (1.0 / 1.01 * 0.95 + 0.05)).abs() < 1e-5);

        // Customize head, bindings, settings, and unknown_520 bytes.
        profile.head.freeride_enabled = 3;
        profile.head.freeride_cars = 0x00ff_00aa;
        profile.head.race_cars = 0x8000_0005;
        profile.settings.sound_volume = 0.75;
        profile.settings.speech_volume = 0.5;
        profile.settings.mouse_inverted = true;
        profile.settings.subtitles = true;
        profile.settings.speedometer_mph = false;
        profile.unknown_520[0] = 0xde;
        profile.unknown_520[UNKNOWN_520_BYTES - 1] = 0xad;

        let encoded = encode_retail_profile_bytes(&profile);
        assert_eq!(encoded.len(), STREAM_HEAD_BYTES + RETAIL_PROFILE_PAYLOAD_BYTES);
        assert_eq!(RETAIL_PROFILE_PAYLOAD_BYTES, 1052);
        assert_eq!(encoded.len(), 1076);

        let decoded = decode_retail_profile_bytes(&encoded).expect("decode retail profile");
        assert_eq!(decoded, profile);

        // Also test disk read/write helpers in binary_savegame::profile.
        let dir = unique_test_dir("retail_profile_io");
        let saved_path = write_retail_profile_typed(&dir, &profile).expect("write retail profile");
        assert_eq!(saved_path, dir.join("savegame").join("mafia000.sav"));
        let disk_profile = read_retail_profile_typed(&dir, 0)
            .expect("read retail profile")
            .expect("profile should exist");
        assert_eq!(disk_profile, profile);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn retail_profile_sniper_dik_r_conflict_fixup_matches_profile_load() {
        // Case 1: CTRL_SNIPER shares CTRL_RELOAD's DIK_L binding, and DIK_R is unused ->
        // ProfileLoad reassigns CTRL_SNIPER to DIK_R.
        let mut p1 = RetailProfileFile::default_for(0, "Tommy");
        p1.bindings[CTRL_SNIPER] = RetailControlBinding {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_KEY,
            code: DIK_L,
            joy: 0,
        };
        let dec1 = decode_retail_profile_bytes(&encode_retail_profile_bytes(&p1))
            .expect("decode conflict case 1");
        assert_eq!(
            dec1.bindings[CTRL_SNIPER],
            RetailControlBinding {
                half: CONTROL_AXIS_FULL,
                device: CONTROL_KEY,
                code: DIK_R,
                joy: 0,
            }
        );

        // Case 2: CTRL_SNIPER conflicts with CTRL_RELOAD (DIK_L), AND CTRL_HIDE_WEAPON also holds DIK_R ->
        // ProfileLoad clears CTRL_SNIPER to CONTROL_NONE.
        let mut p2 = p1;
        p2.bindings[CTRL_HIDE_WEAPON] = RetailControlBinding {
            half: CONTROL_AXIS_FULL,
            device: CONTROL_KEY,
            code: DIK_R,
            joy: 0,
        };
        let dec2 = decode_retail_profile_bytes(&encode_retail_profile_bytes(&p2))
            .expect("decode conflict case 2");
        assert_eq!(
            dec2.bindings[CTRL_SNIPER],
            RetailControlBinding {
                half: CONTROL_AXIS_FULL,
                device: CONTROL_NONE,
                code: 0,
                joy: 0,
            }
        );
    }

    #[test]
    fn retail_profile_rejects_bad_magic_bad_version_truncated_and_trailing_bytes() {
        let profile = RetailProfileFile::default_for(0, "Tommy");
        let valid = encode_retail_profile_bytes(&profile);

        // 1. Bad GStream magic
        let mut bad_stream = valid.clone();
        bad_stream[0..4].copy_from_slice(&SAVEGAME_MAGIC.to_le_bytes());
        assert!(matches!(
            decode_retail_profile_bytes(&bad_stream),
            Err(SaveGameError::InvalidMagic(_))
        ));

        // 2. Bad ProfileFileHead magic
        let mut plain = decode_gstream(PROFILE_MAGIC, &valid).unwrap();
        plain[0..4].copy_from_slice(&SAVEGAME_HEAD_MAGIC.to_le_bytes());
        assert!(matches!(
            decode_retail_profile_bytes(&encode_gstream(PROFILE_MAGIC, &plain)),
            Err(SaveGameError::InvalidMagic(_))
        ));

        // 3. Bad ProfileFileHead version
        let mut bad_ver = decode_gstream(PROFILE_MAGIC, &valid).unwrap();
        bad_ver[4..8].copy_from_slice(&(PROFILE_VERSION + 1).to_le_bytes());
        assert!(matches!(
            decode_retail_profile_bytes(&encode_gstream(PROFILE_MAGIC, &bad_ver)),
            Err(SaveGameError::UnsupportedVersion(_))
        ));

        // 4. Truncated payload (missing unknown_520)
        let trunc_plain = decode_gstream(PROFILE_MAGIC, &valid).unwrap();
        assert!(matches!(
            decode_retail_profile_bytes(&encode_gstream(
                PROFILE_MAGIC,
                &trunc_plain[..RETAIL_PROFILE_PAYLOAD_BYTES - 4]
            )),
            Err(SaveGameError::Truncated(_))
        ));

        // 5. Trailing 4 bytes after unknown_520
        let mut trailing_plain = decode_gstream(PROFILE_MAGIC, &valid).unwrap();
        trailing_plain.extend_from_slice(&[0u8; 4]);
        assert!(matches!(
            decode_retail_profile_bytes(&encode_gstream(PROFILE_MAGIC, &trailing_plain)),
            Err(SaveGameError::TrailingData(_))
        ));
    }

    #[test]
    fn retail_savegame_round_trip_import_export_and_transparent_binary_decode() {
        // Build a rich snapshot and export it to a genuine retail PC Game.exe record.
        let mut snapshot = BinarySaveSnapshot {
            mission_name: "mise01-mesto".to_string(),
            elapsed_ms: 98_765,
            cash_usd: 1_250,
            player: BinaryPlayerState {
                pos: [120.5, 4.25, -310.75],
                yaw: 1.15,
                health: 78,
                max_health: 100,
                active_slot: 1,
                holstered: false,
                in_car: true,
                weapon_slots: [(7, 28), (50, 150), (8, 24), (0, 0), (0, 0), (0, 0)],
            },
            car: Some(BinaryCarState {
                pos: [120.5, 4.0, -310.75],
                yaw: 1.15,
                car_health: 86.0,
                car_fuel: 42.5,
                speed_mps: 14.25,
                headlights_on: true,
                speed_limiter_on: true,
            }),
            extensions: BinarySaveExtensions {
                garage_cars: vec![
                    "retail_car_0007_v2".to_string(),
                    "retail_car_0012_v0".to_string(),
                ],
                unlocked_weapons_mask: weapon_unlock_bit(GAMEITEM_COLT_1911)
                    | weapon_unlock_bit(GAMEITEM_THOMPSON_1928)
                    | weapon_unlock_bit(GAMEITEM_PUMP_SHOTGUN),
                slot_weapon_ids: [
                    GAMEITEM_COLT_1911,
                    GAMEITEM_THOMPSON_1928,
                    GAMEITEM_PUMP_SHOTGUN,
                    0,
                    0,
                    0,
                ],
                world_state: Some(BinaryWorldActorState {
                    entities: vec![BinaryEntityActorState {
                        frame_name: "paulie".to_string(),
                        pos: [122.0, 4.25, -309.0],
                        yaw: -0.65,
                        health: 95.0,
                        ai_state: 0,
                        ai_substate: 0,
                        active_weapon_id: u32::from(GAMEITEM_THOMPSON_1928),
                        dead: false,
                        in_car_name: Some("player_car".to_string()),
                    }],
                    active_timer_ms: Some(125_000),
                    ..BinaryWorldActorState::default()
                }),
                ..BinarySaveExtensions::default()
            },
            ..BinarySaveSnapshot::default()
        };

        let mut record =
            export_snapshot_to_retail_savegame(&snapshot).expect("export retail record");
        // Verify authentic non-4B-aligned retail payload sizes and actor ordering!
        assert_eq!(record.file_head.magic, SAVEGAME_HEAD_MAGIC);
        assert_eq!(record.file_head.version, SAVEGAME_VERSION);
        assert_eq!(record.game_head.mission_str(), "mise01-mesto");
        assert_eq!(record.game_head.garage_cars[0], 0x0200_0007);
        assert_eq!(record.game_head.garage_cars[1], 0x0000_0012);
        assert_eq!(record.game_blob.len(), 75); // 67 + 4 + 4 (non-4B aligned!)
        assert!(!is_lhrg_game_blob(&record.game_blob));
        assert_eq!(record.actors.len(), 3);
        assert_eq!(record.actors[0].head.actor_type, ACTOR_CAR);
        assert_eq!(record.actors[1].head.actor_type, ACTOR_PLAYER);
        assert_eq!(record.actors[2].head.actor_type, ACTOR_ENTITY);

        // Attach non-4B-aligned ai_groups & ai_follow blobs too, proving record-by-record GStream works!
        record.groups_blob = vec![0x11, 0x22, 0x33, 0x44, 0x55];
        record.follow_blob = vec![0xaa, 0xbb, 0xcc];
        record.game_head.groups_size = record.groups_blob.len() as u32;
        record.game_head.follow_size = record.follow_blob.len() as u32;

        let wire_bytes = encode_retail_savegame_bytes(&record).expect("encode retail savegame");
        let decoded_record =
            decode_retail_savegame_bytes(&wire_bytes).expect("decode retail savegame");
        assert_eq!(decoded_record, record);

        // Import directly AND via transparent decode_binary_savegame_bytes_typed fallback!
        let imported =
            import_retail_savegame_to_snapshot(&decoded_record).expect("import retail snapshot");
        let transparent = decode_binary_savegame_bytes_typed(&wire_bytes)
            .expect("transparent retail decode via decode_binary_savegame_bytes_typed");
        assert_eq!(transparent, imported);

        assert_eq!(imported.mission_name, "mise01-mesto");
        assert_eq!(imported.elapsed_ms, 98_765);
        assert_eq!(imported.cash_usd, 1_250);
        assert_eq!(imported.player.pos, [120.5, 4.25, -310.75]);
        assert!((imported.player.yaw - 1.15).abs() < 1e-4);
        assert_eq!(imported.player.health, 78);
        assert_eq!(imported.player.max_health, 100);
        assert!(imported.player.in_car);
        assert!(!imported.player.holstered);
        assert_eq!(imported.player.active_slot, 1);
        assert_eq!(imported.player.weapon_slots[0], (7, 28));
        assert_eq!(imported.player.weapon_slots[1], (50, 150));
        assert_eq!(imported.player.weapon_slots[2], (8, 24));

        let car = imported.car.expect("imported car");
        assert_eq!(car.pos, [120.5, 4.0, -310.75]);
        assert!((car.yaw - 1.15).abs() < 1e-4);
        assert!((car.car_health - 86.0).abs() < 1e-3);
        assert!((car.car_fuel - 42.5).abs() < 1e-3);
        assert!((car.speed_mps - 14.25).abs() < 1e-3);
        assert!(car.headlights_on);
        assert!(car.speed_limiter_on);

        assert_eq!(
            imported.extensions.garage_cars,
            vec!["retail_car_0007_v2", "retail_car_0012_v0"]
        );
        let world = imported.extensions.world_state.expect("world state");
        assert_eq!(world.active_timer_ms, Some(125_000));
        assert_eq!(world.entities.len(), 1);
        assert_eq!(world.entities[0].frame_name, "paulie");
        assert_eq!(world.entities[0].pos, [122.0, 4.25, -309.0]);
        assert!((world.entities[0].yaw - (-0.65)).abs() < 1e-4);
        assert_eq!(world.entities[0].in_car_name.as_deref(), Some("player_car"));

        // Verify on-foot export/import (no car) works cleanly too.
        snapshot.car = None;
        snapshot.player.in_car = false;
        snapshot.player.holstered = true;
        let on_foot_rec = export_snapshot_to_retail_savegame(&snapshot).expect("export on-foot");
        let on_foot_bytes = encode_retail_savegame_bytes(&on_foot_rec).expect("encode on-foot");
        let on_foot_snap =
            decode_binary_savegame_bytes_typed(&on_foot_bytes).expect("decode on-foot retail");
        assert!(on_foot_snap.car.is_none());
        assert!(!on_foot_snap.player.in_car);
        assert!(on_foot_snap.player.holstered);
    }

    #[test]
    fn retail_savegame_rejects_corrupted_truncated_and_bad_version_inputs() {
        let snap = BinarySaveSnapshot {
            mission_name: "freeride".to_string(),
            player: BinaryPlayerState {
                health: 100,
                max_health: 100,
                ..BinaryPlayerState::default()
            },
            ..BinarySaveSnapshot::default()
        };
        let mut record = export_snapshot_to_retail_savegame(&snap).expect("export");
        let valid = encode_retail_savegame_bytes(&record).expect("encode");

        // Truncated stream header & mid-actor truncation
        assert!(matches!(
            decode_retail_savegame_bytes(&valid[..12]),
            Err(SaveGameError::Truncated(_))
        ));
        assert!(matches!(
            decode_retail_savegame_bytes(&valid[..valid.len() - 5]),
            Err(SaveGameError::Truncated(_))
        ));

        // Bad GStream magic
        let mut bad_magic = valid.clone();
        bad_magic[0..4].copy_from_slice(&PROFILE_MAGIC.to_le_bytes());
        assert!(matches!(
            decode_retail_savegame_bytes(&bad_magic),
            Err(SaveGameError::InvalidMagic(_))
        ));

        // Unsupported S_game_savegame version
        record.game_blob[0] = 99;
        let bad_game_ver = encode_retail_savegame_bytes(&record).expect("encode bad game ver");
        assert!(matches!(
            decode_binary_savegame_bytes_typed(&bad_game_ver),
            Err(SaveGameError::UnsupportedVersion(_))
        ));
    }
}
