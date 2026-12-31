//! Encrypted binary mid-mission actor-state save/load codec (`savegame/mafiaNNN.SSS`).
//!
//! Pure `#![forbid(unsafe_code)]` serializer/deserializer built on the retail
//! [`crate::load_save_ui::GStream`] stream cipher and native Mafia 1 headers
//! (`ProfileFileHead`, `SaveGameFileHead`, `SaveGameInfo`, `SaveGameGameHead`,
//! `SaveGameActorHead`).
//!
//! Uses the authentic `SAVEGAME_HEAD_MAGIC` (`"GvaS"`) inside `SaveGameFileHead`
//! (fixing the historical `SAVEGAME_MAGIC` mismatch) and 4-byte-aligns all payload
//! records so stream cipher blocks stay synchronized whether decrypted whole or
//! record-by-record via `GStream::read_adr`.

#![forbid(unsafe_code)]

pub mod gameplay;
pub mod profile;
mod race;
pub mod retail_game_exe;
pub use crate::save_profile::{
    delete_profile_save_slot, is_non_playable_scene, list_profile_save_slots, SaveSlotMetadata,
    AUTOSAVE_SLOT_INDEX, MANUAL_SAVE_SLOT_COUNT,
};
pub use gameplay::RestoreMissionCheck;
pub(crate) use race::SavedRace;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Structured error type for binary and text Mafia savegame codecs, validation, and slot I/O.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveGameError {
    /// Profile index outside `0..MAX_PROFILES`.
    InvalidProfileNumber {
        profile_num: u32,
        max_profiles: usize,
    },
    /// Save slot index outside the permitted slot range.
    InvalidSlotNumber { slot: u32, detail: String },
    /// Semantic or schema validation failure (bounds, non-finite floats, duplicate entries, etc.).
    Validation(String),
    /// GStream stream-cipher framing, payload size limit, or 4-byte alignment failure.
    StreamCipher(String),
    /// Unexpected end of buffer or truncated header/record.
    Truncated(String),
    /// Mismatched binary magic bytes or unrecognized text save header.
    InvalidMagic(String),
    /// Unsupported binary savegame, profile, LHRG, actor blob, or text save format version.
    UnsupportedVersion(String),
    /// Invalid UTF-8 bytes in a UTF-8 string field or text mirror.
    InvalidUtf8(String),
    /// Unexpected extra trailing bytes after the end of a parsed payload or extension section.
    TrailingData(String),
    /// Filesystem I/O failure while reading, writing, inspecting, or deleting save files.
    Io { context: String, detail: String },
}

impl SaveGameError {
    pub(crate) fn with_prefix(self, prefix: &str) -> Self {
        match self {
            Self::Validation(msg) => Self::Validation(format!("{prefix}: {msg}")),
            Self::StreamCipher(msg) => Self::StreamCipher(format!("{prefix}: {msg}")),
            Self::Truncated(msg) => Self::Truncated(format!("{prefix}: {msg}")),
            Self::InvalidMagic(msg) => Self::InvalidMagic(format!("{prefix}: {msg}")),
            Self::UnsupportedVersion(msg) => Self::UnsupportedVersion(format!("{prefix}: {msg}")),
            Self::InvalidUtf8(msg) => Self::InvalidUtf8(format!("{prefix}: {msg}")),
            Self::TrailingData(msg) => Self::TrailingData(format!("{prefix}: {msg}")),
            other => other,
        }
    }
}

impl fmt::Display for SaveGameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProfileNumber {
                profile_num,
                max_profiles,
            } => write!(
                f,
                "profile number {profile_num} out of bounds (expected 0..{max_profiles})"
            ),
            Self::InvalidSlotNumber { detail, .. } => f.write_str(detail),
            Self::Validation(msg)
            | Self::StreamCipher(msg)
            | Self::Truncated(msg)
            | Self::InvalidMagic(msg)
            | Self::UnsupportedVersion(msg)
            | Self::InvalidUtf8(msg)
            | Self::TrailingData(msg) => f.write_str(msg),
            Self::Io { context, detail } => {
                if detail.is_empty() {
                    f.write_str(context)
                } else {
                    write!(f, "{context}: {detail}")
                }
            }
        }
    }
}

impl std::error::Error for SaveGameError {}

impl From<SaveGameError> for String {
    fn from(err: SaveGameError) -> Self {
        err.to_string()
    }
}

use crate::load_save_ui::{
    GStream, SaveGameActorHead, SaveGameFileHead, SaveGameGameHead, SaveGameInfo, ACTOR_CAR,
    ACTOR_ENTITY, ACTOR_PLAYER, MAX_PROFILES, MAX_SAVE_ACTORS, MAX_STREAM_RECORD_BYTES,
    PROFILE_SAVE_FILES, SAVEGAME_ACTOR_HEAD_BYTES, SAVEGAME_GAME_HEAD_BYTES, SAVEGAME_HEAD_BYTES,
    SAVEGAME_HEAD_MAGIC, SAVEGAME_INFO_BYTES, SAVEGAME_MAGIC, SAVEGAME_VERSION, STREAM_HEAD_BYTES,
};
#[cfg(test)]
use crate::load_save_ui::{ProfileFileHead, PROFILE_MAGIC, PROFILE_VERSION};

/// Number of player weapon slots serialized per binary snapshot.
pub const BINARY_WEAPON_SLOTS: usize = 6;
/// Magic tag for the extended Lost Heaven Reborn game-state blob (`"LHRG"`).
pub const LHRG_MAGIC: [u8; 4] = *b"LHRG";
/// Legacy v1 format version of the `"LHRG"` game-state blob (still supported on decode).
pub const LHRG_VERSION_V1: u32 = 1;
/// v2 adds `championship_active`. v3 appends tagged, size-delimited extensions.
pub const LHRG_VERSION_V2: u32 = 2;
pub const LHRG_VERSION: u32 = 3;

const ACTOR_PLAYER_MAGIC: [u8; 4] = *b"LHRP";
const ACTOR_CAR_MAGIC: [u8; 4] = *b"LHRC";
const ACTOR_ENEMY_MAGIC: [u8; 4] = *b"LHRE";
const ACTOR_HOSTILE_MAGIC: [u8; 4] = *b"LHRH";
const ACTOR_BLOB_VERSION: u32 = 1;

const MAX_MISSION_NAME_BYTES: usize = 256;
const MAX_COMPLETED_MISSIONS: usize = 256;
const MAX_BINARY_ENEMIES: usize = 256;
const MAX_BINARY_HOSTILES: usize = 256;
const MAX_BINARY_VEHICLES: usize = 256;
const MAX_VEHICLE_NAME: usize = 512;
const MAX_VEHICLE_PARTS: usize = 32;
pub(crate) const MAX_SAVED_DENTS: usize = 16;
const MAX_EXTENSIONS: usize = 32;
const MAX_GARAGE_CARS: usize = crate::city_services::MAX_GARAGE_CARS;
const EXT_TAG_VM_STATE: [u8; 4] = *b"VMS1";
pub const EXT_TAG_VM_FULL: [u8; 4] = *b"VMS2";
pub const EXT_TAG_WORLD_STATE: [u8; 4] = *b"WRL1";
const MAX_VM_PROGRAMS: usize = 512;
const MAX_VM_FLOATS: usize = 1024;
pub const MAX_GOSUB_DEPTH: usize = 64;
pub const MAX_VM_REG_REFS: usize = 64;
pub const MAX_WORLD_DOORS: usize = 512;
pub const MAX_WORLD_ENTITIES: usize = 256;
pub const MAX_WORLD_DETECTORS: usize = 512;
pub const MAX_BROKEN_WORLD_GLASS: usize = 512;
pub const MAX_MISSION_OBJECTIVES: usize = 64;
pub const MAX_UNBREAKABLE_CARS: usize = 128;
const MAX_ENTITY_NAME_BYTES: usize = 256;

/// Serialized player actor state (`ACTOR_PLAYER` record).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BinaryPlayerState {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub health: i32,
    pub max_health: i32,
    pub active_slot: u8,
    pub holstered: bool,
    pub in_car: bool,
    /// Six weapon slots storing `(loaded_ammo, reserve_ammo)`.
    pub weapon_slots: [(u32, u32); BINARY_WEAPON_SLOTS],
}

/// Serialized player vehicle actor state (`ACTOR_CAR` record).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BinaryCarState {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub car_health: f32,
    pub car_fuel: f32,
    pub speed_mps: f32,
    pub headlights_on: bool,
    pub speed_limiter_on: bool,
}

/// Index into a mission's actor lists or traffic pool. Live arena keys and
/// actor incarnations must never cross the save boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryVehicleSlot {
    Primary(u32),
    Static(u32),
    Active(u32),
    Traffic(u32),
}

/// Host deformation inputs only. The mesh remains installation-owned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BinaryVehicleDent {
    pub local_point: [f32; 3],
    pub local_inward: [f32; 3],
    pub intensity: f32,
    pub seed: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BinaryVehicleDamage {
    pub slot: BinaryVehicleSlot,
    /// Opaque source names can be in a non-UTF8 code page.
    pub frame_name: Vec<u8>,
    /// Model identity is independent of the shared traffic_element root label.
    pub model_name: Vec<u8>,
    pub tracked: bool,
    pub unlocked: bool,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub health: f32,
    pub fuel: f32,
    pub condition: crate::combat_gameplay::VehicleCondition,
    pub punctured: [bool; 4],
    pub missing_parts: Vec<Vec<u8>>,
    pub dents: Vec<BinaryVehicleDent>,
}

/// Serialized live `C_program` VM execution state (`VMS1` extension).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinaryVmProgramState {
    /// 0 = Entity, 1 = Detector, 2 = Global
    pub kind: u8,
    /// Actor identity (for Entity/Detector) or program index (for Global).
    pub owner_id: u32,
    pub program_counter: u32,
    pub elapsed: u32,
    pub command_time: u32,
    pub continuation: u8,
    pub floats: Vec<f32>,
}

/// Full serialized live `C_program` VM execution state (`VMS2` extension), stably
/// keyed by `(kind, owner_name)` so saves survive scene reloads across volatile IDs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinaryVmProgramFullState {
    /// 0 = Entity, 1 = Detector, 2 = Global
    pub kind: u8,
    /// Stable owner actor/frame/program name.
    pub owner_name: String,
    /// Optional legacy numeric owner identity / global program index.
    pub owner_id: u32,
    pub pc: u32,
    pub elapsed: u32,
    pub command_time: u32,
    pub event_time: u32,
    pub event_command_time: u32,
    pub continuation: bool,
    pub in_block: bool,
    pub block_mode: u8,
    pub ai_priority: u8,
    pub gosub_stack: Vec<u32>,
    pub floats: Vec<f32>,
    pub actor_reg_names: Vec<Option<String>>,
    pub frame_reg_names: Vec<Option<String>>,
}

impl BinaryVmProgramFullState {
    pub fn from_snapshot(
        kind: u8,
        owner_name: String,
        owner_id: u32,
        snap: crate::original_program::FullVmProgramSnapshot,
    ) -> Self {
        Self {
            kind,
            owner_name,
            owner_id,
            pc: snap.pc,
            elapsed: snap.elapsed,
            command_time: snap.command_time,
            event_time: snap.event_time,
            event_command_time: snap.event_command_time,
            continuation: snap.continuation,
            in_block: snap.in_block,
            block_mode: snap.block_mode,
            ai_priority: snap.ai_priority,
            gosub_stack: snap.gosub_stack,
            floats: snap.floats,
            actor_reg_names: snap.actor_reg_names,
            frame_reg_names: snap.frame_reg_names,
        }
    }

    pub fn to_snapshot(&self) -> crate::original_program::FullVmProgramSnapshot {
        crate::original_program::FullVmProgramSnapshot {
            pc: self.pc,
            elapsed: self.elapsed,
            command_time: self.command_time,
            event_time: self.event_time,
            event_command_time: self.event_command_time,
            continuation: self.continuation,
            in_block: self.in_block,
            block_mode: self.block_mode,
            ai_priority: self.ai_priority,
            gosub_stack: self.gosub_stack.clone(),
            floats: self.floats.clone(),
            actor_reg_names: self.actor_reg_names.clone(),
            frame_reg_names: self.frame_reg_names.clone(),
        }
    }
}

/// Serialized world door state (`WRL1`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinaryDoorState {
    pub frame_name: String,
    pub open: bool,
    pub locked: bool,
    pub usable: bool,
    pub angle: f32,
}

/// Serialized world entity/NPC actor state (`WRL1`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinaryEntityActorState {
    pub frame_name: String,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub health: f32,
    pub ai_state: u32,
    pub ai_substate: u32,
    pub active_weapon_id: u32,
    pub dead: bool,
    pub in_car_name: Option<String>,
}

/// Serialized detector actor state (`WRL1`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinaryDetectorState {
    pub frame_name: String,
    pub signal: i32,
    pub wait_for_use: bool,
    pub wait_for_hit: bool,
}

/// Serialized live world actor & mission state (`WRL1` extension).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinaryWorldActorState {
    pub doors: Vec<BinaryDoorState>,
    pub entities: Vec<BinaryEntityActorState>,
    pub detectors: Vec<BinaryDetectorState>,
    pub broken_world_glass: Vec<String>,
    pub mission_objectives: Vec<i32>,
    pub active_timer_ms: Option<u32>,
    pub unbreakable_cars: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinarySaveExtensions {
    pub vehicles: Vec<BinaryVehicleDamage>,
    pub(crate) race: Option<SavedRace>,
    /// Player-parked vehicles stored in Salieri's Garage (`GAR1`, max 25).
    pub garage_cars: Vec<String>,
    /// Bitmask of unlocked `tables/predmety.def` weapon item IDs (`ARS1`).
    pub unlocked_weapons_mask: u32,
    /// Retail `item_id` assigned to each of the 6 quick weapon slots (`ARS1`).
    pub slot_weapon_ids: [u16; BINARY_WEAPON_SLOTS],
    /// Per-weapon-item `(loaded, reserve)` ammo for all 15 `MAFIA_WEAPON_SPECS` entries (`AMO1`).
    pub item_ammo: [Option<(u16, u16)>; 15],
    /// Whether the active chapter's wall medkit has been consumed (`AMO1`).
    pub medkit_used: bool,
    /// Active `mise14-parnik` chapter phase (`0..=3`) (`AMO1`).
    pub parnik_phase: u8,
    /// Live `C_program` VM execution states (`VMS1`).
    pub vm_programs: Vec<BinaryVmProgramState>,
    /// Full live `C_program` VM execution states (`VMS2`).
    pub vm_programs_full: Vec<BinaryVmProgramFullState>,
    /// Live world door/entity/detector/glass/objective/timer state (`WRL1`).
    pub world_state: Option<BinaryWorldActorState>,
}

/// Serialized campaign chapter enemy actor state (`ACTOR_ENTITY` record).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BinaryEnemyState {
    pub index: u32,
    pub anchor_xz: [f32; 2],
    pub pos_xz: [f32; 2],
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
}

/// Serialized standalone hostile actor state (e.g. armed police / freeride gangsters).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BinaryStandaloneHostileState {
    pub hostile_id: u32,
    pub pos: [f32; 3],
    pub health: f32,
}

/// Complete mid-mission game + actor snapshot persisted to `savegame/mafiaNNN.SSS`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BinarySaveSnapshot {
    pub mission_name: String,
    pub elapsed_ms: u32,
    pub chapter_phase: u8,
    pub cash_usd: i32,
    pub fares_completed: u32,
    pub fines_paid: u32,
    pub extreme_current_index: u32,
    pub extreme_completed_mask: u32,
    pub extreme_challenge_accepted: bool,
    pub police_tier: u8,
    pub police_progress: f32,
    pub championship_active: bool,
    pub championship_round: u32,
    pub championship_points: [u32; 4],
    pub completed_missions: Vec<String>,
    pub player: BinaryPlayerState,
    pub car: Option<BinaryCarState>,
    pub enemies: Vec<BinaryEnemyState>,
    pub standalone_hostiles: Vec<BinaryStandaloneHostileState>,
    pub extensions: BinarySaveExtensions,
}

/// Typed variant of [`binary_profile_path`] validating profile number (`0..MAX_PROFILES`) and
/// returning `savegame/mafiaNNN.sav`.
pub fn binary_profile_path_typed(
    save_dir: &Path,
    profile_num: u32,
) -> Result<PathBuf, SaveGameError> {
    if (profile_num as usize) >= MAX_PROFILES {
        return Err(SaveGameError::InvalidProfileNumber {
            profile_num,
            max_profiles: MAX_PROFILES,
        });
    }
    Ok(save_dir
        .join("savegame")
        .join(format!("mafia{profile_num:03}.sav")))
}

/// Validate profile number (`0..MAX_PROFILES`) and return `savegame/mafiaNNN.sav`.
pub fn binary_profile_path(save_dir: &Path, profile_num: u32) -> Result<PathBuf, String> {
    binary_profile_path_typed(save_dir, profile_num).map_err(String::from)
}

/// Typed variant of [`binary_slot_path`] validating profile (`0..MAX_PROFILES`) and slot
/// (`0..PROFILE_SAVE_FILES`) and returning `savegame/mafiaNNN.SSS`.
pub fn binary_slot_path_typed(
    save_dir: &Path,
    profile_num: u32,
    slot: u32,
) -> Result<PathBuf, SaveGameError> {
    if (profile_num as usize) >= MAX_PROFILES {
        return Err(SaveGameError::InvalidProfileNumber {
            profile_num,
            max_profiles: MAX_PROFILES,
        });
    }
    if (slot as usize) >= PROFILE_SAVE_FILES {
        return Err(SaveGameError::InvalidSlotNumber {
            slot,
            detail: format!("save slot {slot} out of bounds (expected 0..{PROFILE_SAVE_FILES})"),
        });
    }
    Ok(save_dir
        .join("savegame")
        .join(format!("mafia{profile_num:03}.{slot:03}")))
}

/// Validate profile (`0..MAX_PROFILES`) and slot (`0..PROFILE_SAVE_FILES`) and return
/// `savegame/mafiaNNN.SSS`.
pub fn binary_slot_path(save_dir: &Path, profile_num: u32, slot: u32) -> Result<PathBuf, String> {
    binary_slot_path_typed(save_dir, profile_num, slot).map_err(String::from)
}

fn check_finite(val: f32, field: &str) -> Result<f32, SaveGameError> {
    if val.is_finite() {
        Ok(val)
    } else {
        Err(SaveGameError::Validation(format!(
            "non-finite float in '{field}'"
        )))
    }
}

fn check_finite_vec2(v: [f32; 2], field: &str) -> Result<(), SaveGameError> {
    check_finite(v[0], field)?;
    check_finite(v[1], field)?;
    Ok(())
}

fn check_finite_vec3(v: [f32; 3], field: &str) -> Result<(), SaveGameError> {
    check_finite(v[0], field)?;
    check_finite(v[1], field)?;
    check_finite(v[2], field)?;
    Ok(())
}

fn validate_snapshot(snapshot: &BinarySaveSnapshot) -> Result<(), SaveGameError> {
    let trimmed = snapshot.mission_name.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_MISSION_NAME_BYTES {
        return Err(SaveGameError::Validation(format!(
            "invalid mission_name length ({}): expected 1..={MAX_MISSION_NAME_BYTES}",
            trimmed.len()
        )));
    }
    if snapshot.police_tier > 3 {
        return Err(SaveGameError::Validation(format!(
            "invalid police_tier {} (expected 0..=3)",
            snapshot.police_tier
        )));
    }
    check_finite(snapshot.police_progress, "police_progress")?;
    if !(0.0..=1.0).contains(&snapshot.police_progress) {
        return Err(SaveGameError::Validation(format!(
            "police_progress {} out of range 0.0..=1.0",
            snapshot.police_progress
        )));
    }
    if snapshot.completed_missions.len() > MAX_COMPLETED_MISSIONS {
        return Err(SaveGameError::Validation(format!(
            "completed_missions count {} exceeds {MAX_COMPLETED_MISSIONS}",
            snapshot.completed_missions.len()
        )));
    }
    for mission in &snapshot.completed_missions {
        if mission.len() > MAX_MISSION_NAME_BYTES {
            return Err(SaveGameError::Validation(
                "completed mission entry exceeds maximum length".into(),
            ));
        }
    }

    // Player validation
    check_finite_vec3(snapshot.player.pos, "player.pos")?;
    check_finite(snapshot.player.yaw, "player.yaw")?;
    if snapshot.player.active_slot as usize >= BINARY_WEAPON_SLOTS {
        return Err(SaveGameError::Validation(format!(
            "player.active_slot {} out of bounds (expected 0..{BINARY_WEAPON_SLOTS})",
            snapshot.player.active_slot
        )));
    }

    // Car validation
    if let Some(car) = snapshot.car {
        check_finite_vec3(car.pos, "car.pos")?;
        check_finite(car.yaw, "car.yaw")?;
        check_finite(car.car_health, "car.car_health")?;
        check_finite(car.car_fuel, "car.car_fuel")?;
        check_finite(car.speed_mps, "car.speed_mps")?;
    }

    validate_vehicle_damage(&snapshot.extensions.vehicles)?;
    if snapshot.extensions.garage_cars.len() > MAX_GARAGE_CARS {
        return Err(SaveGameError::Validation(format!(
            "garage_cars count {} exceeds {MAX_GARAGE_CARS}",
            snapshot.extensions.garage_cars.len()
        )));
    }
    let mut seen_cars =
        std::collections::HashSet::with_capacity(snapshot.extensions.garage_cars.len());
    for car_id in &snapshot.extensions.garage_cars {
        let trimmed = car_id.trim();
        if trimmed.is_empty() || car_id.len() > MAX_MISSION_NAME_BYTES {
            return Err(SaveGameError::Validation(
                "invalid garage_cars entry length".into(),
            ));
        }
        if !seen_cars.insert(trimmed.to_ascii_lowercase()) {
            return Err(SaveGameError::Validation(format!(
                "duplicate garage_cars entry '{trimmed}'"
            )));
        }
    }
    validate_slot_weapon_ids(snapshot.extensions.slot_weapon_ids)?;
    if snapshot.extensions.parnik_phase > 3 {
        return Err(SaveGameError::Validation(format!(
            "invalid parnik_phase {} (expected 0..=3)",
            snapshot.extensions.parnik_phase
        )));
    }
    validate_vm_programs(&snapshot.extensions.vm_programs)?;
    validate_vm_programs_full(&snapshot.extensions.vm_programs_full)?;
    if let Some(world_state) = &snapshot.extensions.world_state {
        validate_world_state(world_state)?;
    }
    if let Some(race) = &snapshot.extensions.race {
        race.validate_round(snapshot.championship_active, snapshot.championship_round)?;
    }

    // Enemies validation
    if snapshot.enemies.len() > MAX_BINARY_ENEMIES {
        return Err(SaveGameError::Validation(format!(
            "enemies count {} exceeds {MAX_BINARY_ENEMIES}",
            snapshot.enemies.len()
        )));
    }
    for enemy in &snapshot.enemies {
        check_finite_vec2(enemy.anchor_xz, "enemy.anchor_xz")?;
        check_finite_vec2(enemy.pos_xz, "enemy.pos_xz")?;
        check_finite(enemy.hp, "enemy.hp")?;
        check_finite(enemy.max_hp, "enemy.max_hp")?;
    }

    // Standalone hostiles validation
    if snapshot.standalone_hostiles.len() > MAX_BINARY_HOSTILES {
        return Err(SaveGameError::Validation(format!(
            "standalone_hostiles count {} exceeds {MAX_BINARY_HOSTILES}",
            snapshot.standalone_hostiles.len()
        )));
    }
    for hostile in &snapshot.standalone_hostiles {
        check_finite_vec3(hostile.pos, "hostile.pos")?;
        check_finite(hostile.health, "hostile.health")?;
    }

    Ok(())
}

fn validate_vehicle_damage(vehicles: &[BinaryVehicleDamage]) -> Result<(), SaveGameError> {
    use crate::combat_gameplay::{VehicleCondition, VEHICLE_ESCAPE_MS};

    if vehicles.len() > MAX_BINARY_VEHICLES || vehicles.iter().filter(|v| v.tracked).count() > 1 {
        return Err(SaveGameError::Validation(
            "invalid vehicle count or multiple tracked vehicles".into(),
        ));
    }
    let mut slots = std::collections::HashSet::new();
    for v in vehicles {
        if !slots.insert(v.slot)
            || v.frame_name.len() > MAX_VEHICLE_NAME
            || v.model_name.len() > MAX_VEHICLE_NAME
            || (matches!(v.slot, BinaryVehicleSlot::Traffic(_)) && v.model_name.is_empty())
            || v.missing_parts.len() > MAX_VEHICLE_PARTS
            || v.missing_parts
                .iter()
                .any(|name| name.is_empty() || name.len() > MAX_VEHICLE_NAME)
            || v.dents.len() > MAX_SAVED_DENTS
        {
            return Err(SaveGameError::Validation(
                "invalid or duplicate saved vehicle record".into(),
            ));
        }
        check_finite_vec3(v.pos, "vehicle.pos")?;
        check_finite(v.yaw, "vehicle.yaw")?;
        let valid_condition = match v.condition {
            VehicleCondition::Running => v.health > 0.0,
            VehicleCondition::Burning { remaining_ms } => {
                v.health == 0.0 && (1..=VEHICLE_ESCAPE_MS).contains(&remaining_ms)
            }
            VehicleCondition::Wreck => v.health == 0.0,
        };
        if !valid_condition || !(0.0..=100.0).contains(&v.health) || !(0.0..=1.0).contains(&v.fuel)
        {
            return Err(SaveGameError::Validation(
                "invalid saved vehicle condition".into(),
            ));
        }
        for dent in &v.dents {
            check_finite_vec3(dent.local_point, "dent.local_point")?;
            check_finite_vec3(dent.local_inward, "dent.local_inward")?;
            if !(0.0..=1.0).contains(&dent.intensity)
                || dent.local_point.iter().any(|v| v.abs() > 100.0)
                || dent.local_inward.iter().any(|v| v.abs() > 1.01)
            {
                return Err(SaveGameError::Validation("invalid vehicle dent".into()));
            }
        }
    }
    Ok(())
}

fn pad_to_4(buf: &mut Vec<u8>) {
    let rem = buf.len() % 4;
    if rem != 0 {
        buf.resize(buf.len() + (4 - rem), 0);
    }
}

fn copy_c_str<const N: usize>(dst: &mut [u8; N], src: &str) {
    dst.fill(0);
    let bytes = src.as_bytes();
    let len = bytes.len().min(N.saturating_sub(1));
    dst[..len].copy_from_slice(&bytes[..len]);
}

fn write_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn write_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_bool(buf: &mut Vec<u8>, v: bool) {
    buf.push(u8::from(v));
}

fn write_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_bits().to_le_bytes());
}

fn write_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    write_u32(buf, bytes.len() as u32);
    buf.extend_from_slice(bytes);
}

struct Cursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    fn read_bytes(&mut self, len: usize, label: &str) -> Result<&'a [u8], SaveGameError> {
        let end = self.offset.checked_add(len).ok_or_else(|| {
            SaveGameError::Validation(format!("offset overflow reading '{label}'"))
        })?;
        let slice = self.data.get(self.offset..end).ok_or_else(|| {
            SaveGameError::Truncated(format!("truncated savegame while reading '{label}'"))
        })?;
        self.offset = end;
        Ok(slice)
    }

    fn read_u8(&mut self, label: &str) -> Result<u8, SaveGameError> {
        Ok(self.read_bytes(1, label)?[0])
    }

    fn read_u16(&mut self, label: &str) -> Result<u16, SaveGameError> {
        let b = self.read_bytes(2, label)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_bool(&mut self, label: &str) -> Result<bool, SaveGameError> {
        match self.read_u8(label)? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(SaveGameError::Validation(format!(
                "invalid boolean byte {other} for '{label}'"
            ))),
        }
    }

    fn read_u32(&mut self, label: &str) -> Result<u32, SaveGameError> {
        let b = self.read_bytes(4, label)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self, label: &str) -> Result<i32, SaveGameError> {
        Ok(self.read_u32(label)? as i32)
    }

    fn read_finite_f32(&mut self, label: &str) -> Result<f32, SaveGameError> {
        let bits = self.read_u32(label)?;
        check_finite(f32::from_bits(bits), label)
    }

    fn read_str(&mut self, max_len: usize, label: &str) -> Result<String, SaveGameError> {
        let len = self.read_u32(label)? as usize;
        if len > max_len {
            return Err(SaveGameError::Validation(format!(
                "string '{label}' length {len} exceeds maximum {max_len}"
            )));
        }
        let raw = self.read_bytes(len, label)?;
        std::str::from_utf8(raw)
            .map(str::to_owned)
            .map_err(|_| SaveGameError::InvalidUtf8(format!("invalid UTF-8 in '{label}'")))
    }
}

fn encode_gstream(magic: u32, plaintext: &[u8]) -> Vec<u8> {
    let mut stream = GStream::new();
    stream.set_params(magic, true, false);
    let _ = stream.open_write();

    let head = [magic, 0u32, 1u32, 0u32, 0u32, 0u32];
    let mut encrypted = plaintext.to_vec();
    stream.crypt_in_place(&mut encrypted);

    let mut out = Vec::with_capacity(STREAM_HEAD_BYTES + encrypted.len());
    for word in head {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&encrypted);
    out
}

fn decode_gstream(expected_magic: u32, raw: &[u8]) -> Result<Vec<u8>, SaveGameError> {
    if raw.len() < STREAM_HEAD_BYTES {
        return Err(SaveGameError::Truncated(format!(
            "savegame file truncated: {} bytes < {STREAM_HEAD_BYTES}-byte GStream header",
            raw.len()
        )));
    }
    if raw.len() > MAX_STREAM_RECORD_BYTES {
        return Err(SaveGameError::StreamCipher(format!(
            "savegame file too large: {} bytes > {MAX_STREAM_RECORD_BYTES}",
            raw.len()
        )));
    }
    if !(raw.len() - STREAM_HEAD_BYTES).is_multiple_of(4) {
        return Err(SaveGameError::StreamCipher(format!(
            "unaligned GStream payload length {} (expected multiple of 4)",
            raw.len() - STREAM_HEAD_BYTES
        )));
    }
    let magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    if magic != expected_magic {
        return Err(SaveGameError::InvalidMagic(format!(
            "wrong GStream magic 0x{magic:08x} (expected 0x{expected_magic:08x})"
        )));
    }
    let mut stream = GStream::new();
    stream.set_params(expected_magic, true, false);
    let mut decrypted = raw[STREAM_HEAD_BYTES..].to_vec();
    stream.decrypt_in_place(&mut decrypted);
    Ok(decrypted)
}

fn encode_lhrg_blob(snapshot: &BinarySaveSnapshot) -> Vec<u8> {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(&LHRG_MAGIC);
    write_u32(&mut buf, LHRG_VERSION);
    write_str(&mut buf, snapshot.mission_name.trim());
    write_u32(&mut buf, snapshot.elapsed_ms);
    write_u8(&mut buf, snapshot.chapter_phase);
    write_i32(&mut buf, snapshot.cash_usd);
    write_u32(&mut buf, snapshot.fares_completed);
    write_u32(&mut buf, snapshot.fines_paid);
    write_u32(&mut buf, snapshot.extreme_current_index);
    write_u32(&mut buf, snapshot.extreme_completed_mask);
    write_bool(&mut buf, snapshot.extreme_challenge_accepted);
    write_u8(&mut buf, snapshot.police_tier);
    write_f32(&mut buf, snapshot.police_progress);
    write_u32(&mut buf, snapshot.championship_round);
    for pts in snapshot.championship_points {
        write_u32(&mut buf, pts);
    }
    write_u32(&mut buf, snapshot.completed_missions.len() as u32);
    for mission in &snapshot.completed_missions {
        write_str(&mut buf, mission);
    }
    write_bool(&mut buf, snapshot.championship_active);
    encode_extensions(&mut buf, &snapshot.extensions);
    pad_to_4(&mut buf);
    buf
}

/// Extension contents are host-owned. Keep the existing outer blob alignment.
/// A future version of a known section uses a different tag (e.g. VEH2).
fn encode_extensions(buf: &mut Vec<u8>, extensions: &BinarySaveExtensions) {
    let count_at = buf.len();
    write_u32(buf, 0);
    let mut count = 0u32;
    let mut section = |tag: &[u8; 4], payload: &[u8]| {
        buf.extend_from_slice(tag);
        write_u32(buf, payload.len() as u32);
        buf.extend_from_slice(payload);
        count += 1;
    };
    if !extensions.vehicles.is_empty() {
        section(b"VEH1", &encode_vehicles(&extensions.vehicles));
    }
    if let Some(race) = &extensions.race {
        section(race.tag(), &race.encode());
    }
    if !extensions.garage_cars.is_empty() {
        section(b"GAR1", &encode_garage_cars(&extensions.garage_cars));
    }
    if extensions.unlocked_weapons_mask != 0
        || extensions.slot_weapon_ids != [0; BINARY_WEAPON_SLOTS]
    {
        section(
            b"ARS1",
            &encode_arsenal(extensions.unlocked_weapons_mask, extensions.slot_weapon_ids),
        );
    }
    if extensions.item_ammo.iter().any(Option::is_some)
        || extensions.medkit_used
        || extensions.parnik_phase != 0
    {
        section(
            b"AMO1",
            &encode_ammo_and_chapter_state(
                extensions.item_ammo,
                extensions.medkit_used,
                extensions.parnik_phase,
            ),
        );
    }
    if !extensions.vm_programs.is_empty() {
        section(
            &EXT_TAG_VM_STATE,
            &encode_vm_programs(&extensions.vm_programs),
        );
    }
    if !extensions.vm_programs_full.is_empty() {
        section(
            &EXT_TAG_VM_FULL,
            &encode_vm_programs_full(&extensions.vm_programs_full),
        );
    }
    if let Some(world_state) = &extensions.world_state {
        section(&EXT_TAG_WORLD_STATE, &encode_world_state(world_state));
    }
    buf[count_at..count_at + 4].copy_from_slice(&count.to_le_bytes());
}

fn encode_garage_cars(cars: &[String]) -> Vec<u8> {
    let mut buf = Vec::new();
    write_u32(&mut buf, cars.len() as u32);
    for car in cars {
        write_str(&mut buf, car.trim());
    }
    buf
}

fn validate_slot_weapon_ids(
    slot_weapon_ids: [u16; BINARY_WEAPON_SLOTS],
) -> Result<(), SaveGameError> {
    for (slot_idx, &item_id) in slot_weapon_ids.iter().enumerate() {
        if item_id == 0 {
            continue;
        }
        let Some(spec) = crate::combat_gameplay::mafia_weapon_spec(item_id) else {
            return Err(SaveGameError::Validation(format!(
                "invalid slot_weapon_ids[{slot_idx}] item_id {item_id}"
            )));
        };
        if spec.slot_index != slot_idx {
            return Err(SaveGameError::Validation(format!(
                "slot_weapon_ids[{slot_idx}] item_id {item_id} belongs to slot {}",
                spec.slot_index
            )));
        }
    }
    Ok(())
}

fn decode_garage_cars(bytes: &[u8]) -> Result<Vec<String>, SaveGameError> {
    let mut c = Cursor::new(bytes);
    let count = c.read_u32("garage_cars.count")? as usize;
    if count > MAX_GARAGE_CARS {
        return Err(SaveGameError::Validation(format!(
            "garage_cars count {count} exceeds {MAX_GARAGE_CARS}"
        )));
    }
    let mut cars = Vec::with_capacity(count);
    let mut seen = std::collections::HashSet::with_capacity(count);
    for _ in 0..count {
        let entry = c.read_str(MAX_MISSION_NAME_BYTES, "garage_cars.entry")?;
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return Err(SaveGameError::Validation("empty garage_cars entry".into()));
        }
        if !seen.insert(trimmed.to_ascii_lowercase()) {
            return Err(SaveGameError::Validation(format!(
                "duplicate garage_cars entry '{trimmed}'"
            )));
        }
        cars.push(entry);
    }
    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in GAR1 section".into(),
        ));
    }
    Ok(cars)
}

fn encode_arsenal(
    unlocked_weapons_mask: u32,
    slot_weapon_ids: [u16; BINARY_WEAPON_SLOTS],
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4 + BINARY_WEAPON_SLOTS * 2);
    write_u32(&mut buf, unlocked_weapons_mask);
    for id in slot_weapon_ids {
        write_u16(&mut buf, id);
    }
    buf
}

fn decode_arsenal(bytes: &[u8]) -> Result<(u32, [u16; BINARY_WEAPON_SLOTS]), SaveGameError> {
    let mut c = Cursor::new(bytes);
    let mask = c.read_u32("arsenal.unlocked_weapons_mask")?;
    let mut slot_ids = [0u16; BINARY_WEAPON_SLOTS];
    for slot in &mut slot_ids {
        *slot = c.read_u16("arsenal.slot_weapon_id")?;
    }
    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in ARS1 section".into(),
        ));
    }
    validate_slot_weapon_ids(slot_ids)?;
    Ok((mask, slot_ids))
}

fn encode_ammo_and_chapter_state(
    item_ammo: [Option<(u16, u16)>; 15],
    medkit_used: bool,
    parnik_phase: u8,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(15 * 5 + 2);
    for entry in item_ammo {
        match entry {
            Some((loaded, reserve)) => {
                write_u8(&mut buf, 1);
                write_u16(&mut buf, loaded);
                write_u16(&mut buf, reserve);
            }
            None => write_u8(&mut buf, 0),
        }
    }
    write_bool(&mut buf, medkit_used);
    write_u8(&mut buf, parnik_phase);
    buf
}

type DecodedAmmoAndChapterState = ([Option<(u16, u16)>; 15], bool, u8);

fn decode_ammo_and_chapter_state(
    bytes: &[u8],
) -> Result<DecodedAmmoAndChapterState, SaveGameError> {
    let mut c = Cursor::new(bytes);
    let mut item_ammo = [None; 15];
    for entry in &mut item_ammo {
        let present = c.read_bool("amo1.item_ammo.present")?;
        if present {
            let loaded = c.read_u16("amo1.item_ammo.loaded")?;
            let reserve = c.read_u16("amo1.item_ammo.reserve")?;
            *entry = Some((loaded, reserve));
        }
    }
    let medkit_used = c.read_bool("amo1.medkit_used")?;
    let parnik_phase = c.read_u8("amo1.parnik_phase")?;
    if parnik_phase > 3 {
        return Err(SaveGameError::Validation(format!(
            "invalid parnik_phase {parnik_phase} in AMO1 (expected 0..=3)"
        )));
    }
    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in AMO1 section".into(),
        ));
    }
    Ok((item_ammo, medkit_used, parnik_phase))
}

fn validate_vm_programs(vm_programs: &[BinaryVmProgramState]) -> Result<(), SaveGameError> {
    if vm_programs.len() > MAX_VM_PROGRAMS {
        return Err(SaveGameError::Validation(format!(
            "vm_programs count {} exceeds {MAX_VM_PROGRAMS}",
            vm_programs.len()
        )));
    }
    for entry in vm_programs {
        if entry.kind > 2 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program kind {} (expected 0..=2)",
                entry.kind
            )));
        }
        if entry.continuation > 1 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program continuation {} (expected 0..=1)",
                entry.continuation
            )));
        }
        if entry.floats.len() > MAX_VM_FLOATS {
            return Err(SaveGameError::Validation(format!(
                "vm_program float count {} exceeds {MAX_VM_FLOATS}",
                entry.floats.len()
            )));
        }
        for &val in &entry.floats {
            check_finite(val, "vm_program.float")?;
        }
    }
    Ok(())
}

fn encode_vm_programs(vm_programs: &[BinaryVmProgramState]) -> Vec<u8> {
    let mut buf = Vec::new();
    write_u32(&mut buf, vm_programs.len() as u32);
    for entry in vm_programs {
        write_u8(&mut buf, entry.kind);
        write_u32(&mut buf, entry.owner_id);
        write_u32(&mut buf, entry.program_counter);
        write_u32(&mut buf, entry.elapsed);
        write_u32(&mut buf, entry.command_time);
        write_u8(&mut buf, entry.continuation);
        write_u32(&mut buf, entry.floats.len() as u32);
        for &val in &entry.floats {
            write_f32(&mut buf, val);
        }
    }
    buf
}

fn decode_vm_programs(bytes: &[u8]) -> Result<Vec<BinaryVmProgramState>, SaveGameError> {
    let mut c = Cursor::new(bytes);
    let count = c.read_u32("vms1.count")? as usize;
    if count > MAX_VM_PROGRAMS {
        return Err(SaveGameError::Validation(format!(
            "vm_programs count {count} exceeds {MAX_VM_PROGRAMS}"
        )));
    }
    let mut programs = Vec::with_capacity(count);
    for _ in 0..count {
        let kind = c.read_u8("vms1.kind")?;
        if kind > 2 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program kind {kind} in VMS1 (expected 0..=2)"
            )));
        }
        let owner_id = c.read_u32("vms1.owner_id")?;
        let program_counter = c.read_u32("vms1.program_counter")?;
        let elapsed = c.read_u32("vms1.elapsed")?;
        let command_time = c.read_u32("vms1.command_time")?;
        let continuation = c.read_u8("vms1.continuation")?;
        if continuation > 1 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program continuation {continuation} in VMS1 (expected 0..=1)"
            )));
        }
        let float_count = c.read_u32("vms1.float_count")? as usize;
        if float_count > MAX_VM_FLOATS {
            return Err(SaveGameError::Validation(format!(
                "vm_program float count {float_count} exceeds {MAX_VM_FLOATS}"
            )));
        }
        let mut floats = Vec::with_capacity(float_count);
        for _ in 0..float_count {
            floats.push(c.read_finite_f32("vms1.float")?);
        }
        programs.push(BinaryVmProgramState {
            kind,
            owner_id,
            program_counter,
            elapsed,
            command_time,
            continuation,
            floats,
        });
    }
    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in VMS1 section".into(),
        ));
    }
    Ok(programs)
}

fn validate_vm_programs_full(entries: &[BinaryVmProgramFullState]) -> Result<(), SaveGameError> {
    if entries.len() > MAX_VM_PROGRAMS {
        return Err(SaveGameError::Validation(format!(
            "vm_programs_full count {} exceeds {MAX_VM_PROGRAMS}",
            entries.len()
        )));
    }
    for entry in entries {
        if entry.kind > 2 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program_full kind {} (expected 0..=2)",
                entry.kind
            )));
        }
        if entry.owner_name.len() > MAX_ENTITY_NAME_BYTES {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full owner_name length {} exceeds {MAX_ENTITY_NAME_BYTES}",
                entry.owner_name.len()
            )));
        }
        if entry.block_mode > 2 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program_full block_mode {} (expected 0..=2)",
                entry.block_mode
            )));
        }
        if entry.ai_priority > 100 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program_full ai_priority {} (expected 0..=100)",
                entry.ai_priority
            )));
        }
        if entry.gosub_stack.len() > MAX_GOSUB_DEPTH {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full gosub_stack depth {} exceeds {MAX_GOSUB_DEPTH}",
                entry.gosub_stack.len()
            )));
        }
        if entry.floats.len() > MAX_VM_FLOATS {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full float count {} exceeds {MAX_VM_FLOATS}",
                entry.floats.len()
            )));
        }
        for &val in &entry.floats {
            check_finite(val, "vms2.float")?;
        }
        if entry.actor_reg_names.len() > MAX_VM_REG_REFS {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full actor_reg_names count {} exceeds {MAX_VM_REG_REFS}",
                entry.actor_reg_names.len()
            )));
        }
        for name in entry.actor_reg_names.iter().flatten() {
            if name.len() > MAX_ENTITY_NAME_BYTES {
                return Err(SaveGameError::Validation(
                    "vm_program_full actor_reg_name exceeds maximum length".into(),
                ));
            }
        }
        if entry.frame_reg_names.len() > MAX_VM_REG_REFS {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full frame_reg_names count {} exceeds {MAX_VM_REG_REFS}",
                entry.frame_reg_names.len()
            )));
        }
        for name in entry.frame_reg_names.iter().flatten() {
            if name.len() > MAX_ENTITY_NAME_BYTES {
                return Err(SaveGameError::Validation(
                    "vm_program_full frame_reg_name exceeds maximum length".into(),
                ));
            }
        }
    }
    Ok(())
}

fn encode_opt_str(buf: &mut Vec<u8>, opt: Option<&str>) {
    match opt {
        Some(s) => {
            write_bool(buf, true);
            write_str(buf, s);
        }
        None => write_bool(buf, false),
    }
}

fn decode_opt_str(
    c: &mut Cursor<'_>,
    max_len: usize,
    label: &str,
) -> Result<Option<String>, SaveGameError> {
    if c.read_bool(label)? {
        Ok(Some(c.read_str(max_len, label)?))
    } else {
        Ok(None)
    }
}

fn encode_vm_programs_full(entries: &[BinaryVmProgramFullState]) -> Vec<u8> {
    let mut buf = Vec::new();
    write_u32(&mut buf, entries.len() as u32);
    for entry in entries {
        write_u8(&mut buf, entry.kind);
        write_str(&mut buf, &entry.owner_name);
        write_u32(&mut buf, entry.owner_id);
        write_u32(&mut buf, entry.pc);
        write_u32(&mut buf, entry.elapsed);
        write_u32(&mut buf, entry.command_time);
        write_u32(&mut buf, entry.event_time);
        write_u32(&mut buf, entry.event_command_time);
        write_bool(&mut buf, entry.continuation);
        write_bool(&mut buf, entry.in_block);
        write_u8(&mut buf, entry.block_mode);
        write_u8(&mut buf, entry.ai_priority);
        write_u32(&mut buf, entry.gosub_stack.len() as u32);
        for &ret_pc in &entry.gosub_stack {
            write_u32(&mut buf, ret_pc);
        }
        write_u32(&mut buf, entry.floats.len() as u32);
        for &val in &entry.floats {
            write_f32(&mut buf, val);
        }
        write_u32(&mut buf, entry.actor_reg_names.len() as u32);
        for opt in &entry.actor_reg_names {
            encode_opt_str(&mut buf, opt.as_deref());
        }
        write_u32(&mut buf, entry.frame_reg_names.len() as u32);
        for opt in &entry.frame_reg_names {
            encode_opt_str(&mut buf, opt.as_deref());
        }
    }
    buf
}

fn decode_vm_programs_full(bytes: &[u8]) -> Result<Vec<BinaryVmProgramFullState>, SaveGameError> {
    let mut c = Cursor::new(bytes);
    let count = c.read_u32("vms2.count")? as usize;
    if count > MAX_VM_PROGRAMS {
        return Err(SaveGameError::Validation(format!(
            "vm_programs_full count {count} exceeds {MAX_VM_PROGRAMS}"
        )));
    }
    let mut programs = Vec::with_capacity(count);
    for _ in 0..count {
        let kind = c.read_u8("vms2.kind")?;
        if kind > 2 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program_full kind {kind} in VMS2 (expected 0..=2)"
            )));
        }
        let owner_name = c.read_str(MAX_ENTITY_NAME_BYTES, "vms2.owner_name")?;
        let owner_id = c.read_u32("vms2.owner_id")?;
        let pc = c.read_u32("vms2.pc")?;
        let elapsed = c.read_u32("vms2.elapsed")?;
        let command_time = c.read_u32("vms2.command_time")?;
        let event_time = c.read_u32("vms2.event_time")?;
        let event_command_time = c.read_u32("vms2.event_command_time")?;
        let continuation = c.read_bool("vms2.continuation")?;
        let in_block = c.read_bool("vms2.in_block")?;
        let block_mode = c.read_u8("vms2.block_mode")?;
        if block_mode > 2 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program_full block_mode {block_mode} in VMS2 (expected 0..=2)"
            )));
        }
        let ai_priority = c.read_u8("vms2.ai_priority")?;
        if ai_priority > 100 {
            return Err(SaveGameError::Validation(format!(
                "invalid vm_program_full ai_priority {ai_priority} in VMS2 (expected 0..=100)"
            )));
        }
        let gosub_len = c.read_u32("vms2.gosub_len")? as usize;
        if gosub_len > MAX_GOSUB_DEPTH {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full gosub_stack depth {gosub_len} exceeds {MAX_GOSUB_DEPTH}"
            )));
        }
        let mut gosub_stack = Vec::with_capacity(gosub_len);
        for _ in 0..gosub_len {
            gosub_stack.push(c.read_u32("vms2.gosub_pc")?);
        }
        let float_len = c.read_u32("vms2.float_len")? as usize;
        if float_len > MAX_VM_FLOATS {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full float count {float_len} exceeds {MAX_VM_FLOATS}"
            )));
        }
        let mut floats = Vec::with_capacity(float_len);
        for _ in 0..float_len {
            floats.push(c.read_finite_f32("vms2.float")?);
        }
        let actor_len = c.read_u32("vms2.actor_reg_len")? as usize;
        if actor_len > MAX_VM_REG_REFS {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full actor_reg_names count {actor_len} exceeds {MAX_VM_REG_REFS}"
            )));
        }
        let mut actor_reg_names = Vec::with_capacity(actor_len);
        for _ in 0..actor_len {
            actor_reg_names.push(decode_opt_str(
                &mut c,
                MAX_ENTITY_NAME_BYTES,
                "vms2.actor_reg_name",
            )?);
        }
        let frame_len = c.read_u32("vms2.frame_reg_len")? as usize;
        if frame_len > MAX_VM_REG_REFS {
            return Err(SaveGameError::Validation(format!(
                "vm_program_full frame_reg_names count {frame_len} exceeds {MAX_VM_REG_REFS}"
            )));
        }
        let mut frame_reg_names = Vec::with_capacity(frame_len);
        for _ in 0..frame_len {
            frame_reg_names.push(decode_opt_str(
                &mut c,
                MAX_ENTITY_NAME_BYTES,
                "vms2.frame_reg_name",
            )?);
        }
        programs.push(BinaryVmProgramFullState {
            kind,
            owner_name,
            owner_id,
            pc,
            elapsed,
            command_time,
            event_time,
            event_command_time,
            continuation,
            in_block,
            block_mode,
            ai_priority,
            gosub_stack,
            floats,
            actor_reg_names,
            frame_reg_names,
        });
    }
    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in VMS2 section".into(),
        ));
    }
    Ok(programs)
}

fn validate_non_empty_name(name: &str, field: &str) -> Result<(), SaveGameError> {
    if name.trim().is_empty() || name.len() > MAX_ENTITY_NAME_BYTES {
        return Err(SaveGameError::Validation(format!(
            "invalid '{field}' length ({}): expected 1..={MAX_ENTITY_NAME_BYTES}",
            name.len()
        )));
    }
    Ok(())
}

fn validate_world_state(world: &BinaryWorldActorState) -> Result<(), SaveGameError> {
    if world.doors.len() > MAX_WORLD_DOORS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 doors count {} exceeds {MAX_WORLD_DOORS}",
            world.doors.len()
        )));
    }
    for door in &world.doors {
        validate_non_empty_name(&door.frame_name, "wrl1.door.frame_name")?;
        check_finite(door.angle, "wrl1.door.angle")?;
    }
    if world.entities.len() > MAX_WORLD_ENTITIES {
        return Err(SaveGameError::Validation(format!(
            "wrl1 entities count {} exceeds {MAX_WORLD_ENTITIES}",
            world.entities.len()
        )));
    }
    for entity in &world.entities {
        validate_non_empty_name(&entity.frame_name, "wrl1.entity.frame_name")?;
        check_finite_vec3(entity.pos, "wrl1.entity.pos")?;
        check_finite(entity.yaw, "wrl1.entity.yaw")?;
        check_finite(entity.health, "wrl1.entity.health")?;
        if let Some(car_name) = &entity.in_car_name {
            validate_non_empty_name(car_name, "wrl1.entity.in_car_name")?;
        }
    }
    if world.detectors.len() > MAX_WORLD_DETECTORS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 detectors count {} exceeds {MAX_WORLD_DETECTORS}",
            world.detectors.len()
        )));
    }
    for det in &world.detectors {
        validate_non_empty_name(&det.frame_name, "wrl1.detector.frame_name")?;
    }
    if world.broken_world_glass.len() > MAX_BROKEN_WORLD_GLASS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 broken_world_glass count {} exceeds {MAX_BROKEN_WORLD_GLASS}",
            world.broken_world_glass.len()
        )));
    }
    for glass in &world.broken_world_glass {
        validate_non_empty_name(glass, "wrl1.broken_world_glass")?;
    }
    if world.mission_objectives.len() > MAX_MISSION_OBJECTIVES {
        return Err(SaveGameError::Validation(format!(
            "wrl1 mission_objectives count {} exceeds {MAX_MISSION_OBJECTIVES}",
            world.mission_objectives.len()
        )));
    }
    if world.unbreakable_cars.len() > MAX_UNBREAKABLE_CARS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 unbreakable_cars count {} exceeds {MAX_UNBREAKABLE_CARS}",
            world.unbreakable_cars.len()
        )));
    }
    for car in &world.unbreakable_cars {
        validate_non_empty_name(car, "wrl1.unbreakable_cars")?;
    }
    Ok(())
}

fn encode_world_state(world: &BinaryWorldActorState) -> Vec<u8> {
    let mut buf = Vec::new();
    write_u32(&mut buf, world.doors.len() as u32);
    for door in &world.doors {
        write_str(&mut buf, &door.frame_name);
        write_bool(&mut buf, door.open);
        write_bool(&mut buf, door.locked);
        write_bool(&mut buf, door.usable);
        write_f32(&mut buf, door.angle);
    }
    write_u32(&mut buf, world.entities.len() as u32);
    for entity in &world.entities {
        write_str(&mut buf, &entity.frame_name);
        for c in entity.pos {
            write_f32(&mut buf, c);
        }
        write_f32(&mut buf, entity.yaw);
        write_f32(&mut buf, entity.health);
        write_u32(&mut buf, entity.ai_state);
        write_u32(&mut buf, entity.ai_substate);
        write_u32(&mut buf, entity.active_weapon_id);
        write_bool(&mut buf, entity.dead);
        encode_opt_str(&mut buf, entity.in_car_name.as_deref());
    }
    write_u32(&mut buf, world.detectors.len() as u32);
    for det in &world.detectors {
        write_str(&mut buf, &det.frame_name);
        write_i32(&mut buf, det.signal);
        write_bool(&mut buf, det.wait_for_use);
        write_bool(&mut buf, det.wait_for_hit);
    }
    write_u32(&mut buf, world.broken_world_glass.len() as u32);
    for glass in &world.broken_world_glass {
        write_str(&mut buf, glass);
    }
    write_u32(&mut buf, world.mission_objectives.len() as u32);
    for &obj in &world.mission_objectives {
        write_i32(&mut buf, obj);
    }
    match world.active_timer_ms {
        Some(ms) => {
            write_bool(&mut buf, true);
            write_u32(&mut buf, ms);
        }
        None => write_bool(&mut buf, false),
    }
    write_u32(&mut buf, world.unbreakable_cars.len() as u32);
    for car in &world.unbreakable_cars {
        write_str(&mut buf, car);
    }
    buf
}

fn decode_world_state(bytes: &[u8]) -> Result<BinaryWorldActorState, SaveGameError> {
    let mut c = Cursor::new(bytes);

    let doors_len = c.read_u32("wrl1.doors.len")? as usize;
    if doors_len > MAX_WORLD_DOORS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 doors count {doors_len} exceeds {MAX_WORLD_DOORS}"
        )));
    }
    let mut doors = Vec::with_capacity(doors_len);
    for _ in 0..doors_len {
        let frame_name = c.read_str(MAX_ENTITY_NAME_BYTES, "wrl1.door.frame_name")?;
        validate_non_empty_name(&frame_name, "wrl1.door.frame_name")?;
        let open = c.read_bool("wrl1.door.open")?;
        let locked = c.read_bool("wrl1.door.locked")?;
        let usable = c.read_bool("wrl1.door.usable")?;
        let angle = c.read_finite_f32("wrl1.door.angle")?;
        doors.push(BinaryDoorState {
            frame_name,
            open,
            locked,
            usable,
            angle,
        });
    }

    let entities_len = c.read_u32("wrl1.entities.len")? as usize;
    if entities_len > MAX_WORLD_ENTITIES {
        return Err(SaveGameError::Validation(format!(
            "wrl1 entities count {entities_len} exceeds {MAX_WORLD_ENTITIES}"
        )));
    }
    let mut entities = Vec::with_capacity(entities_len);
    for _ in 0..entities_len {
        let frame_name = c.read_str(MAX_ENTITY_NAME_BYTES, "wrl1.entity.frame_name")?;
        validate_non_empty_name(&frame_name, "wrl1.entity.frame_name")?;
        let pos = [
            c.read_finite_f32("wrl1.entity.pos.x")?,
            c.read_finite_f32("wrl1.entity.pos.y")?,
            c.read_finite_f32("wrl1.entity.pos.z")?,
        ];
        let yaw = c.read_finite_f32("wrl1.entity.yaw")?;
        let health = c.read_finite_f32("wrl1.entity.health")?;
        let ai_state = c.read_u32("wrl1.entity.ai_state")?;
        let ai_substate = c.read_u32("wrl1.entity.ai_substate")?;
        let active_weapon_id = c.read_u32("wrl1.entity.active_weapon_id")?;
        let dead = c.read_bool("wrl1.entity.dead")?;
        let in_car_name = decode_opt_str(&mut c, MAX_ENTITY_NAME_BYTES, "wrl1.entity.in_car_name")?;
        if let Some(ref car_name) = in_car_name {
            validate_non_empty_name(car_name, "wrl1.entity.in_car_name")?;
        }
        entities.push(BinaryEntityActorState {
            frame_name,
            pos,
            yaw,
            health,
            ai_state,
            ai_substate,
            active_weapon_id,
            dead,
            in_car_name,
        });
    }

    let detectors_len = c.read_u32("wrl1.detectors.len")? as usize;
    if detectors_len > MAX_WORLD_DETECTORS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 detectors count {detectors_len} exceeds {MAX_WORLD_DETECTORS}"
        )));
    }
    let mut detectors = Vec::with_capacity(detectors_len);
    for _ in 0..detectors_len {
        let frame_name = c.read_str(MAX_ENTITY_NAME_BYTES, "wrl1.detector.frame_name")?;
        validate_non_empty_name(&frame_name, "wrl1.detector.frame_name")?;
        let signal = c.read_i32("wrl1.detector.signal")?;
        let wait_for_use = c.read_bool("wrl1.detector.wait_for_use")?;
        let wait_for_hit = c.read_bool("wrl1.detector.wait_for_hit")?;
        detectors.push(BinaryDetectorState {
            frame_name,
            signal,
            wait_for_use,
            wait_for_hit,
        });
    }

    let glass_len = c.read_u32("wrl1.broken_world_glass.len")? as usize;
    if glass_len > MAX_BROKEN_WORLD_GLASS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 broken_world_glass count {glass_len} exceeds {MAX_BROKEN_WORLD_GLASS}"
        )));
    }
    let mut broken_world_glass = Vec::with_capacity(glass_len);
    for _ in 0..glass_len {
        let glass = c.read_str(MAX_ENTITY_NAME_BYTES, "wrl1.broken_world_glass")?;
        validate_non_empty_name(&glass, "wrl1.broken_world_glass")?;
        broken_world_glass.push(glass);
    }

    let objectives_len = c.read_u32("wrl1.mission_objectives.len")? as usize;
    if objectives_len > MAX_MISSION_OBJECTIVES {
        return Err(SaveGameError::Validation(format!(
            "wrl1 mission_objectives count {objectives_len} exceeds {MAX_MISSION_OBJECTIVES}"
        )));
    }
    let mut mission_objectives = Vec::with_capacity(objectives_len);
    for _ in 0..objectives_len {
        mission_objectives.push(c.read_i32("wrl1.mission_objective")?);
    }

    let active_timer_ms = if c.read_bool("wrl1.active_timer_ms.present")? {
        Some(c.read_u32("wrl1.active_timer_ms")?)
    } else {
        None
    };

    let unbreakable_len = c.read_u32("wrl1.unbreakable_cars.len")? as usize;
    if unbreakable_len > MAX_UNBREAKABLE_CARS {
        return Err(SaveGameError::Validation(format!(
            "wrl1 unbreakable_cars count {unbreakable_len} exceeds {MAX_UNBREAKABLE_CARS}"
        )));
    }
    let mut unbreakable_cars = Vec::with_capacity(unbreakable_len);
    for _ in 0..unbreakable_len {
        let car = c.read_str(MAX_ENTITY_NAME_BYTES, "wrl1.unbreakable_cars")?;
        validate_non_empty_name(&car, "wrl1.unbreakable_cars")?;
        unbreakable_cars.push(car);
    }

    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in WRL1 section".into(),
        ));
    }
    Ok(BinaryWorldActorState {
        doors,
        entities,
        detectors,
        broken_world_glass,
        mission_objectives,
        active_timer_ms,
        unbreakable_cars,
    })
}

fn decode_extensions(g: &mut Cursor<'_>) -> Result<BinarySaveExtensions, SaveGameError> {
    let count = g.read_u32("extensions.count")? as usize;
    if count > MAX_EXTENSIONS {
        return Err(SaveGameError::Validation("too many save extensions".into()));
    }
    let mut extensions = BinarySaveExtensions::default();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..count {
        let tag = g.read_bytes(4, "extension.tag")?;
        if !seen.insert(tag) {
            return Err(SaveGameError::Validation("duplicate save extension".into()));
        }
        let len = g.read_u32("extension.len")? as usize;
        let payload = g.read_bytes(len, "extension.payload")?;
        if tag == b"VEH1" {
            extensions.vehicles = decode_vehicles(payload)?;
        } else if tag == b"RAC1" || tag == b"RAC2" {
            if extensions.race.is_some() {
                return Err(SaveGameError::Validation(
                    "conflicting race save extensions".into(),
                ));
            }
            extensions.race = Some(if tag == b"RAC2" {
                SavedRace::decode_script(payload)?
            } else {
                SavedRace::decode(payload)?
            });
        } else if tag == b"GAR1" {
            extensions.garage_cars = decode_garage_cars(payload)?;
        } else if tag == b"ARS1" {
            let (mask, slot_ids) = decode_arsenal(payload)?;
            extensions.unlocked_weapons_mask = mask;
            extensions.slot_weapon_ids = slot_ids;
        } else if tag == b"AMO1" {
            let (item_ammo, medkit_used, parnik_phase) = decode_ammo_and_chapter_state(payload)?;
            extensions.item_ammo = item_ammo;
            extensions.medkit_used = medkit_used;
            extensions.parnik_phase = parnik_phase;
        } else if tag == EXT_TAG_VM_STATE {
            extensions.vm_programs = decode_vm_programs(payload)?;
        } else if tag == EXT_TAG_VM_FULL {
            extensions.vm_programs_full = decode_vm_programs_full(payload)?;
        } else if tag == EXT_TAG_WORLD_STATE {
            extensions.world_state = Some(decode_world_state(payload)?);
        }
    }
    Ok(extensions)
}

fn encode_vehicles(vehicles: &[BinaryVehicleDamage]) -> Vec<u8> {
    use crate::combat_gameplay::VehicleCondition;
    let mut buf = Vec::new();
    write_u32(&mut buf, vehicles.len() as u32);
    for v in vehicles {
        let (source, index) = match v.slot {
            BinaryVehicleSlot::Primary(i) => (0, i),
            BinaryVehicleSlot::Static(i) => (1, i),
            BinaryVehicleSlot::Active(i) => (2, i),
            BinaryVehicleSlot::Traffic(i) => (3, i),
        };
        write_u8(&mut buf, source);
        write_u32(&mut buf, index);
        write_u32(&mut buf, v.frame_name.len() as u32);
        buf.extend_from_slice(&v.frame_name);
        write_u32(&mut buf, v.model_name.len() as u32);
        buf.extend_from_slice(&v.model_name);
        write_bool(&mut buf, v.tracked);
        write_bool(&mut buf, v.unlocked);
        for val in v.pos.into_iter().chain([v.yaw, v.health, v.fuel]) {
            write_f32(&mut buf, val);
        }
        match v.condition {
            VehicleCondition::Running => write_u8(&mut buf, 0),
            VehicleCondition::Burning { remaining_ms } => {
                write_u8(&mut buf, 1);
                write_u32(&mut buf, remaining_ms);
            }
            VehicleCondition::Wreck => write_u8(&mut buf, 2),
        }
        for punctured in v.punctured {
            write_bool(&mut buf, punctured);
        }
        write_u32(&mut buf, v.missing_parts.len() as u32);
        for name in &v.missing_parts {
            write_u32(&mut buf, name.len() as u32);
            buf.extend_from_slice(name);
        }
        write_u32(&mut buf, v.dents.len() as u32);
        for dent in &v.dents {
            for val in dent.local_point.into_iter().chain(dent.local_inward) {
                write_f32(&mut buf, val);
            }
            write_f32(&mut buf, dent.intensity);
            write_u32(&mut buf, dent.seed);
        }
    }
    buf
}

fn decode_vehicles(bytes: &[u8]) -> Result<Vec<BinaryVehicleDamage>, SaveGameError> {
    use crate::combat_gameplay::VehicleCondition;
    fn name(c: &mut Cursor<'_>) -> Result<Vec<u8>, SaveGameError> {
        let len = c.read_u32("vehicle.name.len")? as usize;
        if len > MAX_VEHICLE_NAME {
            return Err(SaveGameError::Validation(
                "saved vehicle name too long".into(),
            ));
        }
        Ok(c.read_bytes(len, "vehicle.name")?.to_vec())
    }
    fn vector(c: &mut Cursor<'_>) -> Result<[f32; 3], SaveGameError> {
        Ok([
            c.read_finite_f32("vehicle.x")?,
            c.read_finite_f32("vehicle.y")?,
            c.read_finite_f32("vehicle.z")?,
        ])
    }
    let mut c = Cursor::new(bytes);
    let count = c.read_u32("vehicles.count")? as usize;
    if count > MAX_BINARY_VEHICLES {
        return Err(SaveGameError::Validation("too many saved vehicles".into()));
    }
    let mut vehicles = Vec::with_capacity(count);
    for _ in 0..count {
        let source = c.read_u8("vehicle.source")?;
        let index = c.read_u32("vehicle.index")?;
        let slot = match source {
            0 => BinaryVehicleSlot::Primary(index),
            1 => BinaryVehicleSlot::Static(index),
            2 => BinaryVehicleSlot::Active(index),
            3 => BinaryVehicleSlot::Traffic(index),
            _ => return Err(SaveGameError::Validation("invalid vehicle source".into())),
        };
        let frame_name = name(&mut c)?;
        let model_name = name(&mut c)?;
        let tracked = c.read_bool("vehicle.tracked")?;
        let unlocked = c.read_bool("vehicle.unlocked")?;
        let pos = vector(&mut c)?;
        let yaw = c.read_finite_f32("vehicle.yaw")?;
        let health = c.read_finite_f32("vehicle.health")?;
        let fuel = c.read_finite_f32("vehicle.fuel")?;
        let condition = match c.read_u8("vehicle.condition")? {
            0 => VehicleCondition::Running,
            1 => VehicleCondition::Burning {
                remaining_ms: c.read_u32("vehicle.remaining_ms")?,
            },
            2 => VehicleCondition::Wreck,
            _ => {
                return Err(SaveGameError::Validation(
                    "invalid vehicle condition".into(),
                ))
            }
        };
        let mut punctured = [false; 4];
        for flag in &mut punctured {
            *flag = c.read_bool("vehicle.punctured")?;
        }
        let parts = c.read_u32("vehicle.parts")? as usize;
        if parts > MAX_VEHICLE_PARTS {
            return Err(SaveGameError::Validation(
                "too many missing vehicle parts".into(),
            ));
        }
        let mut missing_parts = Vec::with_capacity(parts);
        for _ in 0..parts {
            missing_parts.push(name(&mut c)?);
        }
        let impacts = c.read_u32("vehicle.dents")? as usize;
        if impacts > MAX_SAVED_DENTS {
            return Err(SaveGameError::Validation(
                "too many saved vehicle dents".into(),
            ));
        }
        let mut dents = Vec::with_capacity(impacts);
        for _ in 0..impacts {
            dents.push(BinaryVehicleDent {
                local_point: vector(&mut c)?,
                local_inward: vector(&mut c)?,
                intensity: c.read_finite_f32("vehicle.intensity")?,
                seed: c.read_u32("vehicle.seed")?,
            });
        }
        vehicles.push(BinaryVehicleDamage {
            slot,
            frame_name,
            model_name,
            tracked,
            unlocked,
            pos,
            yaw,
            health,
            fuel,
            condition,
            punctured,
            missing_parts,
            dents,
        });
    }
    if c.remaining() != 0 {
        return Err(SaveGameError::TrailingData(
            "trailing data in vehicle section".into(),
        ));
    }
    Ok(vehicles)
}

fn encode_player_blob(player: &BinaryPlayerState) -> Vec<u8> {
    let mut buf = Vec::with_capacity(96);
    buf.extend_from_slice(&ACTOR_PLAYER_MAGIC);
    write_u32(&mut buf, ACTOR_BLOB_VERSION);
    for c in player.pos {
        write_f32(&mut buf, c);
    }
    write_f32(&mut buf, player.yaw);
    write_i32(&mut buf, player.health);
    write_i32(&mut buf, player.max_health);
    write_u8(&mut buf, player.active_slot);
    write_bool(&mut buf, player.holstered);
    write_bool(&mut buf, player.in_car);
    write_u8(&mut buf, 0);
    for (loaded, reserve) in player.weapon_slots {
        write_u32(&mut buf, loaded);
        write_u32(&mut buf, reserve);
    }
    pad_to_4(&mut buf);
    buf
}

fn encode_car_blob(car: &BinaryCarState) -> Vec<u8> {
    let mut buf = Vec::with_capacity(48);
    buf.extend_from_slice(&ACTOR_CAR_MAGIC);
    write_u32(&mut buf, ACTOR_BLOB_VERSION);
    for c in car.pos {
        write_f32(&mut buf, c);
    }
    write_f32(&mut buf, car.yaw);
    write_f32(&mut buf, car.car_health);
    write_f32(&mut buf, car.car_fuel);
    write_f32(&mut buf, car.speed_mps);
    write_bool(&mut buf, car.headlights_on);
    write_bool(&mut buf, car.speed_limiter_on);
    buf.extend_from_slice(&[0u8; 2]);
    pad_to_4(&mut buf);
    buf
}

fn encode_enemy_blob(enemy: &BinaryEnemyState) -> Vec<u8> {
    let mut buf = Vec::with_capacity(44);
    buf.extend_from_slice(&ACTOR_ENEMY_MAGIC);
    write_u32(&mut buf, ACTOR_BLOB_VERSION);
    write_u32(&mut buf, enemy.index);
    write_f32(&mut buf, enemy.anchor_xz[0]);
    write_f32(&mut buf, enemy.anchor_xz[1]);
    write_f32(&mut buf, enemy.pos_xz[0]);
    write_f32(&mut buf, enemy.pos_xz[1]);
    write_f32(&mut buf, enemy.hp);
    write_f32(&mut buf, enemy.max_hp);
    write_bool(&mut buf, enemy.alive);
    buf.extend_from_slice(&[0u8; 3]);
    pad_to_4(&mut buf);
    buf
}

fn encode_hostile_blob(hostile: &BinaryStandaloneHostileState) -> Vec<u8> {
    let mut buf = Vec::with_capacity(32);
    buf.extend_from_slice(&ACTOR_HOSTILE_MAGIC);
    write_u32(&mut buf, ACTOR_BLOB_VERSION);
    write_u32(&mut buf, hostile.hostile_id);
    for c in hostile.pos {
        write_f32(&mut buf, c);
    }
    write_f32(&mut buf, hostile.health);
    pad_to_4(&mut buf);
    buf
}

fn decode_player_blob(bytes: &[u8]) -> Result<BinaryPlayerState, SaveGameError> {
    let mut c = Cursor::new(bytes);
    if c.read_bytes(4, "player.magic")? != ACTOR_PLAYER_MAGIC {
        return Err(SaveGameError::InvalidMagic(
            "invalid player actor magic".into(),
        ));
    }
    let ver = c.read_u32("player.version")?;
    if ver != ACTOR_BLOB_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported player actor version {ver}"
        )));
    }
    let pos = [
        c.read_finite_f32("player.pos.x")?,
        c.read_finite_f32("player.pos.y")?,
        c.read_finite_f32("player.pos.z")?,
    ];
    let yaw = c.read_finite_f32("player.yaw")?;
    let health = c.read_i32("player.health")?;
    let max_health = c.read_i32("player.max_health")?;
    let active_slot = c.read_u8("player.active_slot")?;
    if active_slot as usize >= BINARY_WEAPON_SLOTS {
        return Err(SaveGameError::Validation(format!(
            "player.active_slot {active_slot} out of bounds (expected 0..{BINARY_WEAPON_SLOTS})"
        )));
    }
    let holstered = c.read_bool("player.holstered")?;
    let in_car = c.read_bool("player.in_car")?;
    let _pad = c.read_u8("player.pad")?;
    let mut weapon_slots = [(0u32, 0u32); BINARY_WEAPON_SLOTS];
    for slot in &mut weapon_slots {
        let loaded = c.read_u32("player.weapon.loaded")?;
        let reserve = c.read_u32("player.weapon.reserve")?;
        *slot = (loaded, reserve);
    }
    Ok(BinaryPlayerState {
        pos,
        yaw,
        health,
        max_health,
        active_slot,
        holstered,
        in_car,
        weapon_slots,
    })
}

fn decode_car_blob(bytes: &[u8]) -> Result<BinaryCarState, SaveGameError> {
    let mut c = Cursor::new(bytes);
    if c.read_bytes(4, "car.magic")? != ACTOR_CAR_MAGIC {
        return Err(SaveGameError::InvalidMagic(
            "invalid car actor magic".into(),
        ));
    }
    let ver = c.read_u32("car.version")?;
    if ver != ACTOR_BLOB_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported car actor version {ver}"
        )));
    }
    let pos = [
        c.read_finite_f32("car.pos.x")?,
        c.read_finite_f32("car.pos.y")?,
        c.read_finite_f32("car.pos.z")?,
    ];
    let yaw = c.read_finite_f32("car.yaw")?;
    let car_health = c.read_finite_f32("car.car_health")?;
    let car_fuel = c.read_finite_f32("car.car_fuel")?;
    let speed_mps = c.read_finite_f32("car.speed_mps")?;
    let headlights_on = c.read_bool("car.headlights_on")?;
    let speed_limiter_on = c.read_bool("car.speed_limiter_on")?;
    let _ = c.read_bytes(2, "car.pad")?;
    Ok(BinaryCarState {
        pos,
        yaw,
        car_health,
        car_fuel,
        speed_mps,
        headlights_on,
        speed_limiter_on,
    })
}

fn decode_enemy_blob(bytes: &[u8]) -> Result<BinaryEnemyState, SaveGameError> {
    let mut c = Cursor::new(bytes);
    if c.read_bytes(4, "enemy.magic")? != ACTOR_ENEMY_MAGIC {
        return Err(SaveGameError::InvalidMagic(
            "invalid enemy actor magic".into(),
        ));
    }
    let ver = c.read_u32("enemy.version")?;
    if ver != ACTOR_BLOB_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported enemy actor version {ver}"
        )));
    }
    let index = c.read_u32("enemy.index")?;
    let anchor_xz = [
        c.read_finite_f32("enemy.anchor_xz.x")?,
        c.read_finite_f32("enemy.anchor_xz.z")?,
    ];
    let pos_xz = [
        c.read_finite_f32("enemy.pos_xz.x")?,
        c.read_finite_f32("enemy.pos_xz.z")?,
    ];
    let hp = c.read_finite_f32("enemy.hp")?;
    let max_hp = c.read_finite_f32("enemy.max_hp")?;
    let alive = c.read_bool("enemy.alive")?;
    let _ = c.read_bytes(3, "enemy.pad")?;
    Ok(BinaryEnemyState {
        index,
        anchor_xz,
        pos_xz,
        hp,
        max_hp,
        alive,
    })
}

fn decode_hostile_blob(bytes: &[u8]) -> Result<BinaryStandaloneHostileState, SaveGameError> {
    let mut c = Cursor::new(bytes);
    if c.read_bytes(4, "hostile.magic")? != ACTOR_HOSTILE_MAGIC {
        return Err(SaveGameError::InvalidMagic(
            "invalid hostile actor magic".into(),
        ));
    }
    let ver = c.read_u32("hostile.version")?;
    if ver != ACTOR_BLOB_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported hostile actor version {ver}"
        )));
    }
    let hostile_id = c.read_u32("hostile.id")?;
    let pos = [
        c.read_finite_f32("hostile.pos.x")?,
        c.read_finite_f32("hostile.pos.y")?,
        c.read_finite_f32("hostile.pos.z")?,
    ];
    let health = c.read_finite_f32("hostile.health")?;
    Ok(BinaryStandaloneHostileState {
        hostile_id,
        pos,
        health,
    })
}

fn push_actor_record(
    out: &mut Vec<u8>,
    name: &str,
    model: &str,
    actor_type: i32,
    garage_slot: u32,
    payload: &[u8],
) {
    let mut head = SaveGameActorHead {
        actor_type,
        size: payload.len() as u32,
        garage_slot,
        ..SaveGameActorHead::default()
    };
    copy_c_str(&mut head.name, name);
    copy_c_str(&mut head.model, model);
    out.extend_from_slice(&head.to_bytes());
    out.extend_from_slice(payload);
}

// A probe followed by a second open loses both the original error and the
// identity of the file. Only a missing file at open is an absent slot.
fn read_save_file(path: &Path) -> Result<Option<Vec<u8>>, SaveGameError> {
    use std::io::{ErrorKind, Read};
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(SaveGameError::Io {
                context: format!("cannot open save '{}'", path.display()),
                detail: error.to_string(),
            })
        }
    };
    let mut bytes = Vec::new();
    file.take(MAX_STREAM_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| SaveGameError::Io {
            context: format!("cannot read save '{}'", path.display()),
            detail: error.to_string(),
        })?;
    if bytes.len() > MAX_STREAM_RECORD_BYTES {
        return Err(SaveGameError::StreamCipher(format!(
            "save '{}' exceeds the size limit",
            path.display()
        )));
    }
    Ok(Some(bytes))
}

fn path_absent(path: &Path) -> Result<bool, SaveGameError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(SaveGameError::Io {
            context: format!("cannot inspect '{}'", path.display()),
            detail: error.to_string(),
        }),
    }
}

fn atomic_write_file(target_path: &Path, bytes: &[u8]) -> Result<(), SaveGameError> {
    let parent = target_path.parent().ok_or_else(|| SaveGameError::Io {
        context: format!("invalid target path '{}'", target_path.display()),
        detail: String::new(),
    })?;
    fs::create_dir_all(parent).map_err(|err| SaveGameError::Io {
        context: format!("failed to create savegame directory '{}'", parent.display()),
        detail: err.to_string(),
    })?;

    let file_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("save");
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!("{file_name}.{}.{seq}.tmp", std::process::id()));
    use std::io::Write;
    let mut tmp = fs::File::create_new(&tmp_path).map_err(|error| SaveGameError::Io {
        context: format!("cannot create '{}'", tmp_path.display()),
        detail: error.to_string(),
    })?;
    let result = tmp.write_all(bytes).and_then(|()| tmp.sync_all());
    drop(tmp);
    // Never delete a valid destination after a failed replace. In particular
    // a sharing violation on Windows can leave the old slot perfectly usable.
    if let Err(error) = result.and_then(|()| fs::rename(&tmp_path, target_path)) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveGameError::Io {
            context: format!("cannot save '{}'", target_path.display()),
            detail: error.to_string(),
        });
    }
    Ok(())
}

/// Typed variant of [`save_binary_slot`] returning structured [`SaveGameError`] diagnostics.
pub fn save_binary_slot_typed(
    save_dir: &Path,
    profile_num: u32,
    profile_name: &str,
    slot: u32,
    snapshot: &BinarySaveSnapshot,
) -> Result<PathBuf, SaveGameError> {
    validate_snapshot(snapshot)?;
    let slot_path = binary_slot_path_typed(save_dir, profile_num, slot)?;
    profile::ensure_profile_typed(save_dir, profile_num, profile_name)?;

    // 2. Assemble plaintext savegame payload with 4-byte-aligned native headers & blobs.
    let lhrg_blob = encode_lhrg_blob(snapshot);
    let player_blob = encode_player_blob(&snapshot.player);
    let car_blob = snapshot.car.as_ref().map(encode_car_blob);

    let save_head = SaveGameFileHead {
        magic: SAVEGAME_HEAD_MAGIC,
        version: SAVEGAME_VERSION,
        number: slot,
        unknown_c: [0u8; 8],
        mission_name_id: 5000 + slot,
    };
    let save_info = SaveGameInfo {
        number: slot,
        unknown_4: 0,
        time: 0,
        date: 0,
        health: snapshot.player.health.clamp(0, 100) as u32,
        play_time: snapshot.elapsed_ms,
        unknown_18: 0,
        steal_cars: 0,
    };

    let mut game_head = SaveGameGameHead {
        size: lhrg_blob.len() as u32,
        groups_size: 0,
        follow_size: 0,
        freeride_active: u32::from(
            snapshot
                .mission_name
                .trim()
                .to_ascii_lowercase()
                .starts_with("free")
                || snapshot.mission_name.trim().eq_ignore_ascii_case("EXTREME"),
        ),
        freeride_police_density: 1.0,
        freeride_traffic_density: 1.0,
        freeride_pedestrian_density: 1.0,
        ..SaveGameGameHead::default()
    };
    copy_c_str(&mut game_head.mission, snapshot.mission_name.trim());

    let mut plaintext = Vec::with_capacity(
        SAVEGAME_HEAD_BYTES
            + SAVEGAME_INFO_BYTES
            + SAVEGAME_GAME_HEAD_BYTES
            + lhrg_blob.len()
            + 512,
    );
    plaintext.extend_from_slice(&save_head.to_bytes());
    plaintext.extend_from_slice(&save_info.to_bytes());
    plaintext.extend_from_slice(&game_head.to_bytes());
    plaintext.extend_from_slice(&lhrg_blob);

    // Emit actor records matching Mafia 1 save order (cars first, then player & entities).
    if let Some(ref car_bytes) = car_blob {
        push_actor_record(
            &mut plaintext,
            "player_car",
            "car.4ds",
            ACTOR_CAR,
            0,
            car_bytes,
        );
    }
    push_actor_record(
        &mut plaintext,
        "tommy",
        "tommy.4ds",
        ACTOR_PLAYER,
        u32::MAX,
        &player_blob,
    );
    for enemy in &snapshot.enemies {
        let blob = encode_enemy_blob(enemy);
        let name = format!("chapter_enemy_{:03}", enemy.index);
        push_actor_record(
            &mut plaintext,
            &name,
            "enemy.4ds",
            ACTOR_ENTITY,
            u32::MAX,
            &blob,
        );
    }
    for hostile in &snapshot.standalone_hostiles {
        let blob = encode_hostile_blob(hostile);
        let name = format!("hostile_{}", hostile.hostile_id);
        push_actor_record(
            &mut plaintext,
            &name,
            "hostile.4ds",
            ACTOR_ENTITY,
            u32::MAX,
            &blob,
        );
    }

    if plaintext.len() + STREAM_HEAD_BYTES > MAX_STREAM_RECORD_BYTES {
        return Err(SaveGameError::StreamCipher(
            "serialized binary savegame exceeds MAX_STREAM_RECORD_BYTES".into(),
        ));
    }

    let encrypted = encode_gstream(SAVEGAME_MAGIC, &plaintext);
    atomic_write_file(&slot_path, &encrypted)?;
    Ok(slot_path)
}

/// Serialize `snapshot` into the encrypted binary Mafia 1 savegame format (`GStream`,
/// `SaveGameFileHead` with `SAVEGAME_HEAD_MAGIC` `"GvaS"`, `SaveGameInfo`, `SaveGameGameHead`,
/// `"LHRG"` blob, and `SaveGameActorHead` records) at `save_dir/savegame/mafiaNNN.SSS`
/// using an atomic temp-file + rename, and ensure the companion `mafiaNNN.sav` exists.
pub fn save_binary_slot(
    save_dir: &Path,
    profile_num: u32,
    profile_name: &str,
    slot: u32,
    snapshot: &BinarySaveSnapshot,
) -> Result<PathBuf, String> {
    save_binary_slot_typed(save_dir, profile_num, profile_name, slot, snapshot)
        .map_err(String::from)
}

/// Typed variant of [`inspect_binary_slot_header`] returning structured [`SaveGameError`]
/// diagnostics.
pub fn inspect_binary_slot_header_typed(
    save_dir: &Path,
    profile_num: u32,
    slot: u32,
) -> Result<(SaveGameFileHead, SaveGameInfo, SaveGameGameHead), SaveGameError> {
    let path = binary_slot_path_typed(save_dir, profile_num, slot)?;
    let raw = read_save_file(&path)?.ok_or_else(|| SaveGameError::Io {
        context: format!("missing save '{}'", path.display()),
        detail: String::new(),
    })?;
    let plaintext = decode_gstream(SAVEGAME_MAGIC, &raw)?;
    let mut c = Cursor::new(&plaintext);

    let sg_head =
        SaveGameFileHead::from_bytes(c.read_bytes(SAVEGAME_HEAD_BYTES, "SaveGameFileHead")?)
            .ok_or_else(|| SaveGameError::Validation("malformed SaveGameFileHead".to_string()))?;
    if sg_head.magic != SAVEGAME_HEAD_MAGIC {
        return Err(SaveGameError::InvalidMagic(format!(
            "invalid SaveGameFileHead magic 0x{:08x} (expected SAVEGAME_HEAD_MAGIC 0x{SAVEGAME_HEAD_MAGIC:08x})",
            sg_head.magic
        )));
    }
    if sg_head.version != SAVEGAME_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported SaveGameFileHead version 0x{:x} (expected 0x{SAVEGAME_VERSION:x})",
            sg_head.version
        )));
    }
    let sg_info = SaveGameInfo::from_bytes(c.read_bytes(SAVEGAME_INFO_BYTES, "SaveGameInfo")?)
        .ok_or_else(|| SaveGameError::Validation("malformed SaveGameInfo".to_string()))?;
    let game_head =
        SaveGameGameHead::from_bytes(c.read_bytes(SAVEGAME_GAME_HEAD_BYTES, "SaveGameGameHead")?)
            .ok_or_else(|| SaveGameError::Validation("malformed SaveGameGameHead".to_string()))?;
    Ok((sg_head, sg_info, game_head))
}

/// Inspect and validate the native encrypted headers of `savegame/mafiaNNN.SSS`
/// without decoding actor payloads.
pub fn inspect_binary_slot_header(
    save_dir: &Path,
    profile_num: u32,
    slot: u32,
) -> Result<(SaveGameFileHead, SaveGameInfo, SaveGameGameHead), String> {
    inspect_binary_slot_header_typed(save_dir, profile_num, slot).map_err(String::from)
}

/// Typed variant of [`load_binary_slot`] returning structured [`SaveGameError`] diagnostics.
pub fn load_binary_slot_typed(
    save_dir: &Path,
    profile_num: u32,
    slot: u32,
) -> Result<BinarySaveSnapshot, SaveGameError> {
    let path = binary_slot_path_typed(save_dir, profile_num, slot)?;
    let raw = read_save_file(&path)?.ok_or_else(|| SaveGameError::Io {
        context: format!("missing save '{}'", path.display()),
        detail: String::new(),
    })?;
    decode_binary_savegame_bytes_typed(&raw)
}

/// Decrypt, validate, and deserialize a binary mid-mission savegame from
/// `save_dir/savegame/mafiaNNN.SSS`.
pub fn load_binary_slot(
    save_dir: &Path,
    profile_num: u32,
    slot: u32,
) -> Result<BinarySaveSnapshot, String> {
    load_binary_slot_typed(save_dir, profile_num, slot).map_err(String::from)
}

fn is_retail_non_lhrg_savegame(raw: &[u8]) -> bool {
    if raw.len() < STREAM_HEAD_BYTES
        || raw.len() > MAX_STREAM_RECORD_BYTES
        || u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) != SAVEGAME_MAGIC
    {
        return false;
    }
    let headers_len = SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES + SAVEGAME_GAME_HEAD_BYTES;
    let Some(enc_headers) = raw.get(STREAM_HEAD_BYTES..STREAM_HEAD_BYTES + headers_len) else {
        return false;
    };
    let mut stream = GStream::new();
    stream.set_params(SAVEGAME_MAGIC, true, false);
    let mut head_bytes = enc_headers.to_vec();
    stream.decrypt_in_place(&mut head_bytes);

    let Some(sg_head) = SaveGameFileHead::from_bytes(&head_bytes[..SAVEGAME_HEAD_BYTES]) else {
        return false;
    };
    let Some(game_head) = SaveGameGameHead::from_bytes(
        &head_bytes[SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES..headers_len],
    ) else {
        return false;
    };
    let blob_len = game_head.size as usize;
    if sg_head.magic != SAVEGAME_HEAD_MAGIC
        || sg_head.version != SAVEGAME_VERSION
        || blob_len == 0
        || blob_len > MAX_STREAM_RECORD_BYTES
    {
        return false;
    }
    let blob_start = STREAM_HEAD_BYTES + headers_len;
    let probe_len = blob_len.min(LHRG_MAGIC.len());
    let Some(blob_prefix_enc) = raw.get(blob_start..blob_start + probe_len) else {
        return false;
    };
    let mut blob_prefix = blob_prefix_enc.to_vec();
    stream.decrypt_in_place(&mut blob_prefix);
    !retail_game_exe::is_lhrg_game_blob(&blob_prefix)
}

/// Typed variant of [`decode_binary_savegame_bytes`] returning structured [`SaveGameError`]
/// diagnostics.
pub fn decode_binary_savegame_bytes_typed(raw: &[u8]) -> Result<BinarySaveSnapshot, SaveGameError> {
    // Detect genuine retail PC Game.exe saves (whose game_blob does not start with LHRG_MAGIC
    // and whose packed structs may not be 4-byte aligned) before enforcing LHRG's strict
    // whole-stream 4-byte alignment requirement.
    if is_retail_non_lhrg_savegame(raw) {
        let record = retail_game_exe::decode_retail_savegame_bytes(raw)?;
        return retail_game_exe::import_retail_savegame_to_snapshot(&record);
    }

    let plaintext = decode_gstream(SAVEGAME_MAGIC, raw)?;
    let mut c = Cursor::new(&plaintext);

    // 1. Validate native SaveGameFileHead (`SAVEGAME_HEAD_MAGIC` = "GvaS", `SAVEGAME_VERSION`).
    let sg_head =
        SaveGameFileHead::from_bytes(c.read_bytes(SAVEGAME_HEAD_BYTES, "SaveGameFileHead")?)
            .ok_or_else(|| SaveGameError::Validation("malformed SaveGameFileHead".to_string()))?;
    if sg_head.magic != SAVEGAME_HEAD_MAGIC {
        return Err(SaveGameError::InvalidMagic(format!(
            "invalid SaveGameFileHead magic 0x{:08x} (expected 0x{SAVEGAME_HEAD_MAGIC:08x})",
            sg_head.magic
        )));
    }
    if sg_head.version != SAVEGAME_VERSION {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported SaveGameFileHead version 0x{:x} (expected 0x{SAVEGAME_VERSION:x})",
            sg_head.version
        )));
    }

    // 2. Read SaveGameInfo & SaveGameGameHead.
    let _sg_info = SaveGameInfo::from_bytes(c.read_bytes(SAVEGAME_INFO_BYTES, "SaveGameInfo")?)
        .ok_or_else(|| SaveGameError::Validation("malformed SaveGameInfo".to_string()))?;
    let game_head =
        SaveGameGameHead::from_bytes(c.read_bytes(SAVEGAME_GAME_HEAD_BYTES, "SaveGameGameHead")?)
            .ok_or_else(|| SaveGameError::Validation("malformed SaveGameGameHead".to_string()))?;

    let game_blob_len = game_head.size as usize;
    let groups_len = game_head.groups_size as usize;
    let follow_len = game_head.follow_size as usize;
    if game_blob_len == 0
        || game_blob_len > MAX_STREAM_RECORD_BYTES
        || groups_len > MAX_STREAM_RECORD_BYTES
        || follow_len > MAX_STREAM_RECORD_BYTES
    {
        return Err(SaveGameError::Validation(
            "invalid SaveGameGameHead section size".into(),
        ));
    }

    // 3. Parse the host game-state blob.
    let lhrg_bytes = c.read_bytes(game_blob_len, "LHRG game-state blob")?;
    let mut g = Cursor::new(lhrg_bytes);
    if g.read_bytes(4, "LHRG.magic")? != LHRG_MAGIC {
        return Err(SaveGameError::InvalidMagic(
            "missing LHRG game-state magic".into(),
        ));
    }
    let lhrg_ver = g.read_u32("LHRG.version")?;
    if !(LHRG_VERSION_V1..=LHRG_VERSION).contains(&lhrg_ver) {
        return Err(SaveGameError::UnsupportedVersion(format!(
            "unsupported LHRG version {lhrg_ver} (expected {LHRG_VERSION_V1}..={LHRG_VERSION})"
        )));
    }
    let mission_name = g.read_str(MAX_MISSION_NAME_BYTES, "LHRG.mission_name")?;
    if mission_name.trim().is_empty() {
        return Err(SaveGameError::Validation(
            "LHRG.mission_name must not be empty".into(),
        ));
    }
    let elapsed_ms = g.read_u32("LHRG.elapsed_ms")?;
    let chapter_phase = g.read_u8("LHRG.chapter_phase")?;
    let cash_usd = g.read_i32("LHRG.cash_usd")?;
    let fares_completed = g.read_u32("LHRG.fares_completed")?;
    let fines_paid = g.read_u32("LHRG.fines_paid")?;
    let extreme_current_index = g.read_u32("LHRG.extreme_current_index")?;
    let extreme_completed_mask = g.read_u32("LHRG.extreme_completed_mask")?;
    let extreme_challenge_accepted = g.read_bool("LHRG.extreme_challenge_accepted")?;
    let police_tier = g.read_u8("LHRG.police_tier")?;
    if police_tier > 3 {
        return Err(SaveGameError::Validation(format!(
            "LHRG.police_tier {police_tier} out of range 0..=3"
        )));
    }
    let police_progress = g.read_finite_f32("LHRG.police_progress")?;
    if !(0.0..=1.0).contains(&police_progress) {
        return Err(SaveGameError::Validation(format!(
            "LHRG.police_progress {police_progress} out of range 0.0..=1.0"
        )));
    }
    let championship_round = g.read_u32("LHRG.championship_round")?;
    let championship_points = [
        g.read_u32("LHRG.championship_points[0]")?,
        g.read_u32("LHRG.championship_points[1]")?,
        g.read_u32("LHRG.championship_points[2]")?,
        g.read_u32("LHRG.championship_points[3]")?,
    ];
    let completed_count = g.read_u32("LHRG.completed_missions.len")? as usize;
    if completed_count > MAX_COMPLETED_MISSIONS {
        return Err(SaveGameError::Validation(format!(
            "completed_missions count {completed_count} exceeds {MAX_COMPLETED_MISSIONS}"
        )));
    }
    let mut completed_missions = Vec::with_capacity(completed_count);
    for _ in 0..completed_count {
        completed_missions.push(g.read_str(MAX_MISSION_NAME_BYTES, "LHRG.completed_mission")?);
    }
    let championship_active = if lhrg_ver >= LHRG_VERSION_V2 {
        g.read_bool("LHRG.championship_active")?
    } else {
        mission_name.trim().eq_ignore_ascii_case("championship")
    };
    let extensions = if lhrg_ver >= 3 {
        decode_extensions(&mut g)?
    } else {
        BinarySaveExtensions::default()
    };
    if g.remaining() > 3 {
        return Err(SaveGameError::TrailingData(format!(
            "unexpected trailing bytes in LHRG payload ({} remaining)",
            g.remaining()
        )));
    }

    // Skip optional native AI groups / follow sections if present.
    if groups_len > 0 {
        let _ = c.read_bytes(groups_len, "ai_groups")?;
    }
    if follow_len > 0 {
        let _ = c.read_bytes(follow_len, "ai_follow")?;
    }

    // 4. Parse SaveGameActorHead records until EOF (rejecting truncated trailing bytes).
    let mut player: Option<BinaryPlayerState> = None;
    let mut car: Option<BinaryCarState> = None;
    let mut enemies: Vec<BinaryEnemyState> = Vec::new();
    let mut standalone_hostiles: Vec<BinaryStandaloneHostileState> = Vec::new();

    let mut actor_count = 0usize;
    while c.remaining() > 0 {
        actor_count += 1;
        if actor_count > MAX_SAVE_ACTORS {
            return Err(SaveGameError::Validation(format!(
                "actor record count exceeds {MAX_SAVE_ACTORS}"
            )));
        }
        let actor_head = SaveGameActorHead::from_bytes(
            c.read_bytes(SAVEGAME_ACTOR_HEAD_BYTES, "SaveGameActorHead")?,
        )
        .ok_or_else(|| SaveGameError::Validation("malformed SaveGameActorHead".to_string()))?;
        let payload_len = actor_head.size as usize;
        if payload_len == 0 || payload_len > MAX_STREAM_RECORD_BYTES {
            return Err(SaveGameError::Validation(format!(
                "invalid SaveGameActorHead payload size {payload_len}"
            )));
        }
        let payload = c.read_bytes(payload_len, "actor payload")?;

        match actor_head.actor_type {
            ACTOR_PLAYER => {
                if player.is_some() {
                    return Err(SaveGameError::Validation(
                        "duplicate ACTOR_PLAYER record in savegame".into(),
                    ));
                }
                player = Some(decode_player_blob(payload)?);
            }
            ACTOR_CAR => {
                if car.is_some() {
                    return Err(SaveGameError::Validation(
                        "duplicate ACTOR_CAR record in savegame".into(),
                    ));
                }
                car = Some(decode_car_blob(payload)?);
            }
            ACTOR_ENTITY => {
                if payload.len() < 4 {
                    return Err(SaveGameError::Truncated(
                        "truncated ACTOR_ENTITY payload".into(),
                    ));
                }
                match &payload[0..4] {
                    m if m == ACTOR_ENEMY_MAGIC => {
                        if enemies.len() >= MAX_BINARY_ENEMIES {
                            return Err(SaveGameError::Validation(format!(
                                "enemy count exceeds {MAX_BINARY_ENEMIES}"
                            )));
                        }
                        enemies.push(decode_enemy_blob(payload)?);
                    }
                    m if m == ACTOR_HOSTILE_MAGIC => {
                        if standalone_hostiles.len() >= MAX_BINARY_HOSTILES {
                            return Err(SaveGameError::Validation(format!(
                                "standalone hostile count exceeds {MAX_BINARY_HOSTILES}"
                            )));
                        }
                        standalone_hostiles.push(decode_hostile_blob(payload)?);
                    }
                    _ => {
                        return Err(SaveGameError::InvalidMagic(
                            "unknown ACTOR_ENTITY payload magic".into(),
                        ))
                    }
                }
            }
            other => {
                return Err(SaveGameError::Validation(format!(
                    "unsupported SaveGameActorHead actor_type {other}"
                )));
            }
        }
    }

    let player = player.ok_or_else(|| {
        SaveGameError::Validation("missing required ACTOR_PLAYER record".to_string())
    })?;

    let snapshot = BinarySaveSnapshot {
        mission_name,
        elapsed_ms,
        chapter_phase,
        cash_usd,
        fares_completed,
        fines_paid,
        extreme_current_index,
        extreme_completed_mask,
        extreme_challenge_accepted,
        police_tier,
        police_progress,
        championship_active,
        championship_round,
        championship_points,
        completed_missions,
        player,
        car,
        enemies,
        standalone_hostiles,
        extensions,
    };
    validate_snapshot(&snapshot)?;
    Ok(snapshot)
}

/// Decode and strictly validate raw encrypted bytes of a `mafiaNNN.SSS` file.
pub fn decode_binary_savegame_bytes(raw: &[u8]) -> Result<BinarySaveSnapshot, String> {
    decode_binary_savegame_bytes_typed(raw).map_err(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    pub(super) fn unique_test_dir(tag: &str) -> PathBuf {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lhr_binary_savegame_test_{tag}_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn native_profile_unlocks_survive_slot_saves_and_reselection_without_touching_other_profiles() {
        use crate::game_loadsave_lifecycle::FreerideProfile;
        use profile::{ensure_profile, read_profile_head, ProfileProgress};
        let dir = unique_test_dir("profile_progress");
        let primary = ProfileProgress::open(&dir, 1, "Player one").unwrap();
        assert_eq!(primary.unlocks(), FreerideProfile::NEW_PROFILE);
        assert!(read_profile_head(&dir, 1).unwrap().is_none());
        let next = FreerideProfile {
            freeride_enabled: 3,
            race_cars: 0x8000_0041,
            freeride_cars: 0x0200_0002,
        };
        // A slot can be the first file saved during the live session.
        let slot = save_binary_slot(&dir, 1, "Player one", 0, &rich_snapshot()).unwrap();
        let data = fs::read(&slot).unwrap();
        primary.finish(next).unwrap();
        let path = ensure_profile(&dir, 1, "Unrelated name").unwrap();
        let before = fs::read(&path).unwrap();
        save_binary_slot(&dir, 1, "Unrelated name", 2, &rich_snapshot()).unwrap();
        assert_eq!(fs::read(slot).unwrap(), data);
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(
            read_profile_head(&dir, 1).unwrap().unwrap().name_str(),
            "Player one"
        );
        assert_eq!(
            ProfileProgress::open(&dir, 1, "one").unwrap().unlocks(),
            next
        );
        ensure_profile(&dir, 2, "Player two").unwrap();
        let other = ProfileProgress::open(&dir, 2, "two").unwrap();
        assert_eq!(other.unlocks(), FreerideProfile::NEW_PROFILE);
        let reset = FreerideProfile {
            freeride_enabled: 1,
            ..next
        };
        ProfileProgress::open(&dir, 1, "one")
            .unwrap()
            .finish(reset)
            .unwrap();
        assert_eq!(
            ProfileProgress::open(&dir, 1, "one").unwrap().unlocks(),
            reset
        );
        assert_eq!(
            ProfileProgress::open(&dir, 2, "two").unwrap().unlocks(),
            other.unlocks()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn profile_change_preserves_live_settings_and_opaque_stream_fields() {
        use crate::game_loadsave_lifecycle::FreerideProfile;
        use profile::{ensure_profile, ProfileProgress};
        let dir = unique_test_dir("profile_tail");
        let path = ensure_profile(&dir, 0, "One").unwrap();
        let session = ProfileProgress::open(&dir, 0, "One").unwrap();
        let mut head = profile::read_profile_head(&dir, 0).unwrap().unwrap();
        head.unknown_c = 0xffdd_aa22;
        head.unknown_4c = 0xa5a5_ffe1;
        head.name[49] = 0x9a;
        let mut payload = head.to_bytes().to_vec();
        let suffix = [0xff, 0x04, 0x38, 0xa3, 0x82, 0x18, 0, 3];
        payload.extend_from_slice(&suffix);
        let mut encoded = encode_gstream(PROFILE_MAGIC, &payload);
        encoded[17] = 0x47;
        fs::write(&path, encoded).unwrap();
        session
            .finish(FreerideProfile {
                freeride_cars: u32::MAX,
                ..FreerideProfile::NEW_PROFILE
            })
            .unwrap();
        let disk = fs::read(path).unwrap();
        assert_eq!(disk[17], 0x47);
        head.freeride_cars = u32::MAX;
        payload[..head.to_bytes().len()].copy_from_slice(&head.to_bytes());
        assert_eq!(decode_gstream(PROFILE_MAGIC, &disk).unwrap(), payload);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_or_changed_profiles_are_never_overwritten() {
        use crate::game_loadsave_lifecycle::FreerideProfile;
        use profile::{ensure_profile, ProfileProgress};
        let dir = unique_test_dir("profile_invalid");
        let path = ensure_profile(&dir, 0, "One").unwrap();
        let head = profile::read_profile_head(&dir, 0).unwrap().unwrap();
        let old = ProfileProgress::open(&dir, 0, "One").unwrap();
        let snapshot = rich_snapshot();
        let mut invalid = vec![
            vec![],
            vec![0; STREAM_HEAD_BYTES - 1],
            encode_gstream(PROFILE_MAGIC, &[0; 8]),
        ];
        for bad in [
            ProfileFileHead {
                magic: SAVEGAME_MAGIC,
                ..head
            },
            ProfileFileHead {
                version: PROFILE_VERSION + 1,
                ..head
            },
            ProfileFileHead { number: 1, ..head },
        ] {
            invalid.push(encode_gstream(PROFILE_MAGIC, &bad.to_bytes()));
        }
        for bytes in invalid {
            fs::write(&path, &bytes).unwrap();
            assert!(ProfileProgress::open(&dir, 0, "One").is_err());
            assert!(ensure_profile(&dir, 0, "One").is_err());
            assert!(save_binary_slot(&dir, 0, "One", 0, &snapshot).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert!(!binary_slot_path(&dir, 0, 0).unwrap().exists());
        }
        let changed = ProfileFileHead {
            race_cars: u32::MAX,
            ..head
        };
        let bytes = encode_gstream(PROFILE_MAGIC, &changed.to_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(old
            .finish(FreerideProfile {
                freeride_enabled: 2,
                ..FreerideProfile::NEW_PROFILE
            })
            .is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(ensure_profile(&dir, MAX_PROFILES as u32, "Invalid").is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_save_replacement_leaves_the_target_and_removes_only_the_new_temp_file() {
        let dir = unique_test_dir("replace_error");
        let target = dir.join("occupied");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("old"), [42]).unwrap();
        assert!(atomic_write_file(&target, b"new").is_err());
        assert_eq!(fs::read(target.join("old")).unwrap(), [42]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    fn rich_snapshot() -> BinarySaveSnapshot {
        BinarySaveSnapshot {
            extensions: BinarySaveExtensions::default(),
            mission_name: "EXTREME".to_string(),
            elapsed_ms: 123_456,
            chapter_phase: 2,
            cash_usd: 1_840,
            fares_completed: 7,
            fines_paid: 3,
            extreme_current_index: 11,
            extreme_completed_mask: 0x0_07ff,
            extreme_challenge_accepted: true,
            police_tier: 3,
            police_progress: 0.725,
            championship_active: false,
            championship_round: 2,
            championship_points: [20, 16, 14, 10],
            completed_missions: vec![
                "TUTORIAL".to_string(),
                "MISE01".to_string(),
                "mise06-autodrom".to_string(),
            ],
            player: BinaryPlayerState {
                pos: [142.25, 3.5, -288.75],
                yaw: 1.75,
                health: 84,
                max_health: 100,
                active_slot: 2,
                holstered: false,
                in_car: true,
                weapon_slots: [(7, 28), (50, 150), (8, 24), (1, 0), (3, 0), (2, 0)],
            },
            car: Some(BinaryCarState {
                pos: [142.25, 3.0, -288.75],
                yaw: 1.75,
                car_health: 88.5,
                car_fuel: 63.25,
                speed_mps: 19.5,
                headlights_on: true,
                speed_limiter_on: true,
            }),
            enemies: vec![
                BinaryEnemyState {
                    index: 0,
                    anchor_xz: [150.0, -270.0],
                    pos_xz: [151.25, -269.5],
                    hp: 45.0,
                    max_hp: 100.0,
                    alive: true,
                },
                BinaryEnemyState {
                    index: 1,
                    anchor_xz: [160.0, -265.0],
                    pos_xz: [160.0, -265.0],
                    hp: 0.0,
                    max_hp: 100.0,
                    alive: false,
                },
            ],
            standalone_hostiles: vec![BinaryStandaloneHostileState {
                hostile_id: 300_001,
                pos: [130.5, 3.0, -250.25],
                health: 75.0,
            }],
        }
    }

    #[test]
    fn milestone45_extensions_skip_unknown_sections_and_reject_invalid_vehicles() {
        use crate::combat_gameplay::{VehicleCondition, VEHICLE_ESCAPE_MS};

        let vehicle = BinaryVehicleDamage {
            slot: BinaryVehicleSlot::Traffic(7),
            frame_name: vec![0x80, b'T'],
            model_name: b"test-car.4ds".to_vec(),
            tracked: true,
            unlocked: true,
            pos: [1.0, 3.0, -2.0],
            yaw: 2.0,
            health: 0.0,
            fuel: 0.75,
            condition: VehicleCondition::Burning { remaining_ms: 123 },
            punctured: [true, false, false, false],
            missing_parts: vec![b"WHL1".to_vec()],
            dents: vec![BinaryVehicleDent {
                local_point: [0.1, 0.0, -1.0],
                local_inward: [0.0, 0.0, 1.0],
                intensity: 0.75,
                seed: 3,
            }],
        };
        let mut extensions = BinarySaveExtensions::default();
        extensions.vehicles.push(vehicle.clone());
        let mut encoded = Vec::new();
        encode_extensions(&mut encoded, &extensions);
        assert_eq!(&encoded[4..8], b"VEH1");
        let mut future = Vec::new();
        write_u32(&mut future, 2);
        future.extend_from_slice(b"NEW1");
        write_u32(&mut future, 3);
        future.extend_from_slice(&[1, 2, 3]);
        future.extend_from_slice(&encoded[4..]);
        assert_eq!(
            decode_extensions(&mut Cursor::new(&future)).unwrap(),
            extensions
        );
        // A valid first section, followed by another copy of that tag.
        future.truncate(4);
        future.extend_from_slice(&encoded[4..]);
        future.extend_from_slice(&encoded[4..]);
        assert!(decode_extensions(&mut Cursor::new(&future))
            .unwrap_err()
            .to_string()
            .contains("duplicate"));
        for n in 0..encoded.len() {
            assert!(decode_extensions(&mut Cursor::new(&encoded[..n])).is_err());
        }
        encoded[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_extensions(&mut Cursor::new(&encoded)).is_err());
        assert!(decode_extensions(&mut Cursor::new(&u32::MAX.to_le_bytes())).is_err());
        for remaining_ms in [0, VEHICLE_ESCAPE_MS + 1] {
            extensions.vehicles[0].condition = VehicleCondition::Burning { remaining_ms };
            assert!(validate_vehicle_damage(&extensions.vehicles).is_err());
        }
        extensions.vehicles[0] = vehicle.clone();
        extensions.vehicles[0].model_name.clear();
        assert!(validate_vehicle_damage(&extensions.vehicles).is_err());
        extensions.vehicles[0] = vehicle.clone();
        extensions.vehicles[0].health = 1.0;
        assert!(validate_vehicle_damage(&extensions.vehicles).is_err());
        extensions.vehicles[0] = vehicle.clone();
        extensions.vehicles[0].dents[0].intensity = f32::NAN;
        assert!(validate_vehicle_damage(&extensions.vehicles).is_err());
        assert!(validate_vehicle_damage(&[vehicle.clone(), vehicle]).is_err());
    }

    #[test]
    fn milestone45_legacy_lhrg_versions_keep_actor_alignment_and_no_extensions() {
        let dir = unique_test_dir("legacy_vehicle");
        let mut snapshot = rich_snapshot();
        let without_flag = encode_lhrg_blob(&snapshot);
        snapshot.championship_active = true;
        let with_flag = encode_lhrg_blob(&snapshot);
        let flag = with_flag
            .iter()
            .zip(&without_flag)
            .position(|(a, b)| a != b)
            .unwrap();
        let path = save_binary_slot(&dir, 0, "Tommy", 0, &snapshot).unwrap();
        let bytes = fs::read(path).unwrap();
        let _ = fs::remove_dir_all(&dir);
        let payload = decode_gstream(SAVEGAME_MAGIC, &bytes).unwrap();
        let header_at = SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES;
        let blob_at = header_at + SAVEGAME_GAME_HEAD_BYTES;
        let mut game = SaveGameGameHead::from_bytes(&payload[header_at..blob_at]).unwrap();
        let actors = &payload[blob_at + game.size as usize..];
        for version in [LHRG_VERSION_V1, LHRG_VERSION_V2] {
            let mut blob = with_flag[..flag + usize::from(version >= LHRG_VERSION_V2)].to_vec();
            blob[4..8].copy_from_slice(&version.to_le_bytes());
            pad_to_4(&mut blob);
            game.size = blob.len() as u32;
            let mut legacy = payload[..header_at].to_vec();
            legacy.extend_from_slice(&game.to_bytes());
            legacy.extend_from_slice(&blob);
            legacy.extend_from_slice(actors);
            let bytes = encode_gstream(SAVEGAME_MAGIC, &legacy);
            snapshot.championship_active = version >= LHRG_VERSION_V2;
            assert_eq!(decode_binary_savegame_bytes(&bytes).unwrap(), snapshot);
        }
    }

    #[test]
    fn full_binary_save_and_load_round_trip_is_byte_exact() {
        let dir = unique_test_dir("roundtrip");
        let original = rich_snapshot();

        let path = save_binary_slot(&dir, 0, "Tommy Angelo", 2, &original)
            .expect("binary save should succeed");
        assert!(path.exists());
        assert_eq!(path, dir.join("savegame").join("mafia000.002"));
        assert!(dir.join("savegame").join("mafia000.sav").exists());

        let loaded = load_binary_slot(&dir, 0, 2).expect("binary load should succeed");
        assert_eq!(loaded, original);

        // Overwrite with an on-foot (no car) snapshot and verify atomic replacement.
        let mut on_foot = original.clone();
        on_foot.car = None;
        on_foot.player.in_car = false;
        on_foot.cash_usd = 2_500;
        save_binary_slot(&dir, 0, "Tommy Angelo", 2, &on_foot)
            .expect("atomic overwrite should succeed");
        let reloaded = load_binary_slot(&dir, 0, 2).expect("reloaded snapshot");
        assert_eq!(reloaded, on_foot);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn native_load_save_ui_header_compatibility_uses_savegame_head_magic() {
        let dir = unique_test_dir("header_compat");
        let snap = rich_snapshot();
        let path = save_binary_slot(&dir, 1, "Salieri", 5, &snap).expect("save slot");

        // Verify inspect_binary_slot_header sees exact SAVEGAME_HEAD_MAGIC ("GvaS") & version.
        let (sg_head, sg_info, game_head) =
            inspect_binary_slot_header(&dir, 1, 5).expect("header inspection");
        assert_eq!(sg_head.magic, SAVEGAME_HEAD_MAGIC);
        assert_eq!(sg_head.version, SAVEGAME_VERSION);
        assert_eq!(sg_head.number, 5);
        assert_eq!(sg_info.health, 84);
        assert_eq!(sg_info.play_time, 123_456);
        assert_eq!(game_head.mission_str(), "EXTREME");
        assert_eq!(game_head.freeride_active, 1);

        // Verify raw file starts with SAVEGAME_MAGIC ("SavG") and decrypts cleanly via GStream.
        let raw = fs::read(&path).expect("read raw file");
        let stream_magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
        assert_eq!(stream_magic, SAVEGAME_MAGIC);

        let mut stream = GStream::new();
        stream.set_params(SAVEGAME_MAGIC, true, false);
        let mut dec = raw[STREAM_HEAD_BYTES..].to_vec();
        stream.decrypt_in_place(&mut dec);
        let parsed_head = SaveGameFileHead::from_bytes(&dec[..SAVEGAME_HEAD_BYTES])
            .expect("SaveGameFileHead::from_bytes");
        assert_eq!(parsed_head.magic, SAVEGAME_HEAD_MAGIC);
        assert_eq!(parsed_head.version, SAVEGAME_VERSION);

        // Verify companion profile file decrypts cleanly into ProfileFileHead.
        let prof_raw = fs::read(dir.join("savegame").join("mafia001.sav")).expect("read profile");
        let prof_dec = decode_gstream(PROFILE_MAGIC, &prof_raw).expect("decrypt profile");
        let prof_head = ProfileFileHead::from_bytes(&prof_dec).expect("ProfileFileHead");
        assert_eq!(prof_head.magic, PROFILE_MAGIC);
        assert_eq!(prof_head.version, PROFILE_VERSION);
        assert_eq!(prof_head.number, 1);
        assert_eq!(prof_head.name_str(), "Salieri");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_truncated_corrupted_wrong_magic_and_nan_inputs() {
        let dir = unique_test_dir("rejects");
        let snap = rich_snapshot();
        let path = save_binary_slot(&dir, 0, "Tommy", 0, &snap).expect("save valid slot");
        let valid_bytes = fs::read(&path).expect("read valid bytes");

        // 1. Truncated header / payload rejected.
        assert!(decode_binary_savegame_bytes(&valid_bytes[..10]).is_err());
        assert!(decode_binary_savegame_bytes(&valid_bytes[..STREAM_HEAD_BYTES + 12]).is_err());
        assert!(decode_binary_savegame_bytes(&valid_bytes[..valid_bytes.len() - 8]).is_err());

        // 2. Wrong GStream magic rejected.
        let mut bad_stream = valid_bytes.clone();
        bad_stream[0..4].copy_from_slice(&PROFILE_MAGIC.to_le_bytes());
        assert!(decode_binary_savegame_bytes(&bad_stream).is_err());

        // 3. Wrong SaveGameFileHead magic (reproducing old SAVEGAME_MAGIC bug!) rejected.
        let mut plain = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        plain[0..4].copy_from_slice(&SAVEGAME_MAGIC.to_le_bytes());
        let bad_head_bytes = encode_gstream(SAVEGAME_MAGIC, &plain);
        assert!(decode_binary_savegame_bytes(&bad_head_bytes).is_err());

        // 4. Corrupted ciphertext rejected.
        let mut corrupted = valid_bytes.clone();
        let mid = corrupted.len() / 2;
        corrupted[mid] ^= 0xff;
        assert!(decode_binary_savegame_bytes(&corrupted).is_err());

        // 5. Non-finite NaN/Inf rejected on both save and load!
        let mut nan_snap = rich_snapshot();
        nan_snap.player.pos[0] = f32::NAN;
        assert!(save_binary_slot(&dir, 0, "Tommy", 1, &nan_snap).is_err());

        let mut inf_snap = rich_snapshot();
        inf_snap.police_progress = f32::INFINITY;
        assert!(save_binary_slot(&dir, 0, "Tommy", 1, &inf_snap).is_err());

        // Inject NaN directly into decrypted player.yaw in a forged stream and verify load rejects it.
        let mut forged_plain = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        let lhrp_pos = forged_plain
            .windows(4)
            .position(|w| w == ACTOR_PLAYER_MAGIC)
            .expect("LHRP magic present");
        // yaw is at offset +4 (magic) +4 (ver) +12 (pos) = +20 from LHRP magic.
        forged_plain[lhrp_pos + 20..lhrp_pos + 24]
            .copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
        let forged_bytes = encode_gstream(SAVEGAME_MAGIC, &forged_plain);
        assert!(decode_binary_savegame_bytes(&forged_bytes).is_err());

        // 6. Out-of-bounds profile/slot rejected.
        assert!(save_binary_slot(&dir, MAX_PROFILES as u32, "Tommy", 0, &snap).is_err());
        assert!(save_binary_slot(&dir, 0, "Tommy", PROFILE_SAVE_FILES as u32, &snap).is_err());

        // 7. B9: active_slot >= BINARY_WEAPON_SLOTS rejected on both save and decode.
        let mut bad_slot_snap = rich_snapshot();
        bad_slot_snap.player.active_slot = BINARY_WEAPON_SLOTS as u8;
        assert!(save_binary_slot(&dir, 0, "Tommy", 1, &bad_slot_snap).is_err());

        let mut forged_slot_plain = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        let lhrp_pos2 = forged_slot_plain
            .windows(4)
            .position(|w| w == ACTOR_PLAYER_MAGIC)
            .expect("LHRP magic present");
        // active_slot is at offset +4(magic)+4(ver)+12(pos)+4(yaw)+4(hp)+4(max_hp) = +32.
        forged_slot_plain[lhrp_pos2 + 32] = BINARY_WEAPON_SLOTS as u8;
        let forged_slot_bytes = encode_gstream(SAVEGAME_MAGIC, &forged_slot_plain);
        assert!(decode_binary_savegame_bytes(&forged_slot_bytes).is_err());

        // 8. B9: Unaligned GStream payload length rejected.
        let mut unaligned = valid_bytes.clone();
        unaligned.push(0xaa);
        assert!(decode_binary_savegame_bytes(&unaligned).is_err());
        let mut unaligned2 = valid_bytes.clone();
        unaligned2.extend_from_slice(&[0xaa, 0xbb]);
        assert!(decode_binary_savegame_bytes(&unaligned2).is_err());

        // 9. B9: Excess trailing garbage inside LHRG payload (> 3 padding bytes) rejected.
        let trailing_plain = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        let lhrg_off = SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES + SAVEGAME_GAME_HEAD_BYTES;
        let old_game_head = SaveGameGameHead::from_bytes(
            &trailing_plain[SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES..lhrg_off],
        )
        .expect("game head");
        let old_lhrg_len = old_game_head.size as usize;
        let mut rebuilt = Vec::new();
        rebuilt.extend_from_slice(&trailing_plain[..SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES]);
        let mut grown_head = old_game_head;
        grown_head.size = (old_lhrg_len + 4) as u32;
        rebuilt.extend_from_slice(&grown_head.to_bytes());
        rebuilt.extend_from_slice(&trailing_plain[lhrg_off..lhrg_off + old_lhrg_len]);
        rebuilt.extend_from_slice(&[0u8; 4]); // 4 extra bytes (> 3 allowed alignment padding)
        rebuilt.extend_from_slice(&trailing_plain[lhrg_off + old_lhrg_len..]);
        let trailing_bytes = encode_gstream(SAVEGAME_MAGIC, &rebuilt);
        assert!(decode_binary_savegame_bytes(&trailing_bytes).is_err());

        // 10. B1: championship_active round-trips accurately.
        let mut champ_snap = rich_snapshot();
        champ_snap.mission_name = "mise06-autodrom".to_string();
        champ_snap.championship_active = true;
        champ_snap.championship_round = 1;
        save_binary_slot(&dir, 0, "Tommy", 3, &champ_snap).expect("save championship slot");
        let loaded_champ = load_binary_slot(&dir, 0, 3).expect("load championship slot");
        assert!(loaded_champ.championship_active);
        assert_eq!(loaded_champ.championship_round, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn milestone47_garage_and_arsenal_extensions_round_trip_and_validate_capacity() {
        let dir = unique_test_dir("m47_garage_arsenal");
        let mut snap = rich_snapshot();
        snap.extensions.garage_cars = vec![
            "bolt_ace".to_string(),
            "fordhot".to_string(),
            "lassiter_v16".to_string(),
        ];
        snap.extensions.unlocked_weapons_mask =
            crate::combat_gameplay::DEFAULT_UNLOCKED_WEAPONS_MASK | (1 << 14) | (1 << 12);
        snap.extensions.slot_weapon_ids = [7, 14, 12, 25, 5, 15];

        save_binary_slot(&dir, 0, "Tommy", 1, &snap).expect("save v3 with GAR1/ARS1");
        let loaded = load_binary_slot(&dir, 0, 1).expect("load v3 with GAR1/ARS1");
        assert_eq!(loaded, snap);
        assert_eq!(loaded.extensions.garage_cars.len(), 3);
        assert_eq!(loaded.extensions.slot_weapon_ids, [7, 14, 12, 25, 5, 15]);

        // Reject > 25 garage cars on save and decode.
        let mut too_many = snap.clone();
        too_many.extensions.garage_cars = (0..=MAX_GARAGE_CARS)
            .map(|i| format!("car_{i:02}"))
            .collect();
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &too_many).is_err());

        let mut bad_gar = Vec::new();
        write_u32(&mut bad_gar, (MAX_GARAGE_CARS + 1) as u32);
        assert!(decode_garage_cars(&bad_gar).is_err());

        // Reject case-insensitive duplicate garage_cars on save and decode.
        let mut dup_gar = snap.clone();
        dup_gar.extensions.garage_cars = vec!["Bolt_Ace".to_string(), "bolt_ace".to_string()];
        assert!(save_binary_slot(&dir, 0, "Tommy", 3, &dup_gar).is_err());
        let dup_gar_bytes = encode_garage_cars(&dup_gar.extensions.garage_cars);
        assert!(decode_garage_cars(&dup_gar_bytes).is_err());

        // Reject unknown item_id or wrong-slot item_id in ARS1 slot_weapon_ids.
        let mut bad_id = snap.clone();
        bad_id.extensions.slot_weapon_ids[0] = 999;
        assert!(save_binary_slot(&dir, 0, "Tommy", 4, &bad_id).is_err());
        let bad_id_bytes = encode_arsenal(
            bad_id.extensions.unlocked_weapons_mask,
            bad_id.extensions.slot_weapon_ids,
        );
        assert!(decode_arsenal(&bad_id_bytes).is_err());

        let mut wrong_slot = snap.clone();
        // Mosin-Nagant (14) belongs to slot 1, not slot 0.
        wrong_slot.extensions.slot_weapon_ids[0] = crate::combat_gameplay::GAMEITEM_MOSIN_NAGANT;
        assert!(save_binary_slot(&dir, 0, "Tommy", 5, &wrong_slot).is_err());
        let wrong_slot_bytes = encode_arsenal(
            wrong_slot.extensions.unlocked_weapons_mask,
            wrong_slot.extensions.slot_weapon_ids,
        );
        assert!(decode_arsenal(&wrong_slot_bytes).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m51b_amo1_extension_round_trip_omission_and_validation() {
        let dir = unique_test_dir("m51b_amo1");

        // 1. Default AMO1 fields are omitted from encoded extensions (zero overhead on legacy saves).
        let default_ext = BinarySaveExtensions::default();
        let mut default_bytes = Vec::new();
        encode_extensions(&mut default_bytes, &default_ext);
        assert_eq!(default_bytes, 0u32.to_le_bytes());
        assert!(!default_bytes.windows(4).any(|w| w == b"AMO1"));

        // 2. Non-default AMO1 round-trips byte-exact through full encrypted binary save/load.
        let mut snap = rich_snapshot();
        snap.extensions.item_ammo[0] = Some((7, 28));
        snap.extensions.item_ammo[4] = Some((50, 200));
        snap.extensions.item_ammo[14] = Some((5, 30));
        snap.extensions.medkit_used = true;
        snap.extensions.parnik_phase = 3;

        let mut ext_bytes = Vec::new();
        encode_extensions(&mut ext_bytes, &snap.extensions);
        assert!(ext_bytes.windows(4).any(|w| w == b"AMO1"));

        save_binary_slot(&dir, 0, "Tommy", 4, &snap).expect("save v3 with AMO1");
        let loaded = load_binary_slot(&dir, 0, 4).expect("load v3 with AMO1");
        assert_eq!(loaded, snap);
        assert_eq!(loaded.extensions.item_ammo[0], Some((7, 28)));
        assert_eq!(loaded.extensions.item_ammo[4], Some((50, 200)));
        assert_eq!(loaded.extensions.item_ammo[14], Some((5, 30)));
        assert_eq!(loaded.extensions.item_ammo[1], None);
        assert!(loaded.extensions.medkit_used);
        assert_eq!(loaded.extensions.parnik_phase, 3);

        // 3. parnik_phase > 3 is rejected on both save and decode.
        let mut bad_phase = snap.clone();
        bad_phase.extensions.parnik_phase = 4;
        assert!(save_binary_slot(&dir, 0, "Tommy", 5, &bad_phase).is_err());

        let bad_amo1 = encode_ammo_and_chapter_state([None; 15], false, 4);
        assert!(decode_ammo_and_chapter_state(&bad_amo1).is_err());

        // 4. Truncated and trailing AMO1 payloads are rejected cleanly.
        let valid_amo1 = encode_ammo_and_chapter_state(snap.extensions.item_ammo, true, 3);
        assert!(decode_ammo_and_chapter_state(&valid_amo1).is_ok());
        for cut in 0..valid_amo1.len() {
            assert!(decode_ammo_and_chapter_state(&valid_amo1[..cut]).is_err());
        }
        let mut trailing = valid_amo1.clone();
        trailing.push(0);
        assert!(decode_ammo_and_chapter_state(&trailing).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m53b_vms1_extension_round_trip_omission_and_validation() {
        let dir = unique_test_dir("m53b_vms1");

        // 1. Empty vm_programs is omitted from encoded extensions (zero overhead on legacy saves).
        let default_ext = BinarySaveExtensions::default();
        let mut default_bytes = Vec::new();
        encode_extensions(&mut default_bytes, &default_ext);
        assert_eq!(default_bytes, 0u32.to_le_bytes());
        assert!(!default_bytes.windows(4).any(|w| w == EXT_TAG_VM_STATE));

        // 2. Non-empty VMS1 round-trips byte-exact through full encrypted binary save/load.
        let mut snap = rich_snapshot();
        snap.extensions.vm_programs = vec![
            BinaryVmProgramState {
                kind: 0,
                owner_id: 42,
                program_counter: 17,
                elapsed: 1250,
                command_time: 300,
                continuation: 1,
                floats: vec![0.0, 1.5, -42.25, 999.0],
            },
            BinaryVmProgramState {
                kind: 1,
                owner_id: 99,
                program_counter: 5,
                elapsed: 0,
                command_time: 50,
                continuation: 0,
                floats: vec![],
            },
            BinaryVmProgramState {
                kind: 2,
                owner_id: 0,
                program_counter: 3,
                elapsed: 400,
                command_time: 100,
                continuation: 1,
                floats: vec![3.125],
            },
        ];

        let mut ext_bytes = Vec::new();
        encode_extensions(&mut ext_bytes, &snap.extensions);
        assert!(ext_bytes.windows(4).any(|w| w == EXT_TAG_VM_STATE));

        save_binary_slot(&dir, 0, "Tommy", 6, &snap).expect("save v3 with VMS1");
        let loaded = load_binary_slot(&dir, 0, 6).expect("load v3 with VMS1");
        assert_eq!(loaded, snap);
        assert_eq!(loaded.extensions.vm_programs.len(), 3);
        assert_eq!(loaded.extensions.vm_programs[0].program_counter, 17);
        assert_eq!(
            loaded.extensions.vm_programs[0].floats,
            vec![0.0, 1.5, -42.25, 999.0]
        );

        // 3. Reject > 512 vm_programs on both save and decode.
        let mut too_many = snap.clone();
        too_many.extensions.vm_programs = (0..=MAX_VM_PROGRAMS)
            .map(|i| BinaryVmProgramState {
                kind: 0,
                owner_id: i as u32,
                ..Default::default()
            })
            .collect();
        assert!(save_binary_slot(&dir, 0, "Tommy", 7, &too_many).is_err());
        let bad_count_bytes = encode_vm_programs(&too_many.extensions.vm_programs);
        assert!(decode_vm_programs(&bad_count_bytes).is_err());

        // 4. Reject kind > 2 and continuation > 1 on both save and decode.
        let mut bad_kind = snap.clone();
        bad_kind.extensions.vm_programs[0].kind = 3;
        assert!(save_binary_slot(&dir, 0, "Tommy", 7, &bad_kind).is_err());
        let bad_kind_bytes = encode_vm_programs(&bad_kind.extensions.vm_programs);
        assert!(decode_vm_programs(&bad_kind_bytes).is_err());

        let mut bad_cont = snap.clone();
        bad_cont.extensions.vm_programs[0].continuation = 2;
        assert!(save_binary_slot(&dir, 0, "Tommy", 7, &bad_cont).is_err());
        let bad_cont_bytes = encode_vm_programs(&bad_cont.extensions.vm_programs);
        assert!(decode_vm_programs(&bad_cont_bytes).is_err());

        // 5. Reject floats.len() > 1024 on both save and decode.
        let mut too_many_floats = snap.clone();
        too_many_floats.extensions.vm_programs[0].floats = vec![1.0; MAX_VM_FLOATS + 1];
        assert!(save_binary_slot(&dir, 0, "Tommy", 7, &too_many_floats).is_err());
        let bad_floats_bytes = encode_vm_programs(&too_many_floats.extensions.vm_programs);
        assert!(decode_vm_programs(&bad_floats_bytes).is_err());

        // 6. Reject non-finite floats (NaN / Inf) on both save and decode.
        let mut nan_float = snap.clone();
        nan_float.extensions.vm_programs[0].floats[1] = f32::NAN;
        assert!(save_binary_slot(&dir, 0, "Tommy", 7, &nan_float).is_err());
        let nan_bytes = encode_vm_programs(&nan_float.extensions.vm_programs);
        assert!(decode_vm_programs(&nan_bytes).is_err());

        let mut inf_float = snap.clone();
        inf_float.extensions.vm_programs[0].floats[0] = f32::INFINITY;
        assert!(save_binary_slot(&dir, 0, "Tommy", 7, &inf_float).is_err());
        let inf_bytes = encode_vm_programs(&inf_float.extensions.vm_programs);
        assert!(decode_vm_programs(&inf_bytes).is_err());

        // 7. Reject truncated and trailing VMS1 payloads.
        let valid_vms1 = encode_vm_programs(&snap.extensions.vm_programs);
        assert!(decode_vm_programs(&valid_vms1).is_ok());
        for cut in 0..valid_vms1.len() {
            assert!(decode_vm_programs(&valid_vms1[..cut]).is_err());
        }
        let mut trailing = valid_vms1.clone();
        trailing.push(0);
        assert!(decode_vm_programs(&trailing).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m60a_vms2_extension_round_trip_omission_and_malformed_rejection() {
        let dir = unique_test_dir("m60a_vms2");

        // 1. Default extensions omit VMS2 completely.
        let default_ext = BinarySaveExtensions::default();
        let mut default_bytes = Vec::new();
        encode_extensions(&mut default_bytes, &default_ext);
        assert_eq!(default_bytes, 0u32.to_le_bytes());
        assert!(!default_bytes.windows(4).any(|w| w == EXT_TAG_VM_FULL));

        // 2. Full VMS2 round-trip through encrypted binary slot save/load.
        let mut snap = rich_snapshot();
        snap.extensions.vm_programs_full = vec![
            BinaryVmProgramFullState {
                kind: 0,
                owner_name: "paulie".to_string(),
                owner_id: 42,
                pc: 27,
                elapsed: 15_400,
                command_time: 500,
                event_time: 120,
                event_command_time: 80,
                continuation: true,
                in_block: true,
                block_mode: 2,
                ai_priority: 75,
                gosub_stack: vec![4, 19],
                floats: vec![0.0, -12.5, 99.25],
                actor_reg_names: vec![Some("tommy".to_string()), None, Some("sam".to_string())],
                frame_reg_names: vec![None, Some("bar_door01".to_string())],
            },
            BinaryVmProgramFullState {
                kind: 2,
                owner_name: String::new(),
                owner_id: 0,
                pc: 3,
                elapsed: 0,
                command_time: 0,
                event_time: 0,
                event_command_time: 0,
                continuation: false,
                in_block: false,
                block_mode: 0,
                ai_priority: 50,
                gosub_stack: vec![],
                floats: vec![],
                actor_reg_names: vec![],
                frame_reg_names: vec![],
            },
        ];

        let mut ext_bytes = Vec::new();
        encode_extensions(&mut ext_bytes, &snap.extensions);
        assert!(ext_bytes.windows(4).any(|w| w == EXT_TAG_VM_FULL));

        save_binary_slot(&dir, 0, "Tommy", 1, &snap).expect("save VMS2");
        let loaded = load_binary_slot(&dir, 0, 1).expect("load VMS2");
        assert_eq!(loaded, snap);

        // Conversion helper parity with FullVmProgramSnapshot.
        let rt_snap = loaded.extensions.vm_programs_full[0].to_snapshot();
        let rebuilt = BinaryVmProgramFullState::from_snapshot(0, "paulie".into(), 42, rt_snap);
        assert_eq!(rebuilt, loaded.extensions.vm_programs_full[0]);

        // 3. Reject out-of-bounds kind, block_mode, ai_priority, gosub_stack, floats, reg counts, and NaN/Inf.
        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].kind = 3;
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].block_mode = 3;
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].ai_priority = 101;
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].gosub_stack = vec![1; MAX_GOSUB_DEPTH + 1];
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].floats = vec![0.0; MAX_VM_FLOATS + 1];
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].floats[0] = f32::NAN;
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].actor_reg_names = vec![None; MAX_VM_REG_REFS + 1];
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.vm_programs_full[0].frame_reg_names = vec![None; MAX_VM_REG_REFS + 1];
        assert!(save_binary_slot(&dir, 0, "Tommy", 2, &bad).is_err());
        assert!(decode_vm_programs_full(&encode_vm_programs_full(
            &bad.extensions.vm_programs_full
        ))
        .is_err());

        // 4. Reject truncated and trailing VMS2 payloads.
        let valid_vms2 = encode_vm_programs_full(&snap.extensions.vm_programs_full);
        assert!(decode_vm_programs_full(&valid_vms2).is_ok());
        for cut in 0..valid_vms2.len() {
            assert!(decode_vm_programs_full(&valid_vms2[..cut]).is_err());
        }
        let mut trailing = valid_vms2;
        trailing.push(0);
        assert!(decode_vm_programs_full(&trailing).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m60a_wrl1_extension_round_trip_omission_and_malformed_rejection() {
        let dir = unique_test_dir("m60a_wrl1");

        // 1. None world_state is omitted from encoded extensions.
        let default_ext = BinarySaveExtensions::default();
        let mut default_bytes = Vec::new();
        encode_extensions(&mut default_bytes, &default_ext);
        assert!(!default_bytes.windows(4).any(|w| w == EXT_TAG_WORLD_STATE));

        // 2. Populated WRL1 round-trips byte-exact through encrypted binary save/load.
        let world = BinaryWorldActorState {
            doors: vec![
                BinaryDoorState {
                    frame_name: "salieri_bar_door".to_string(),
                    open: true,
                    locked: false,
                    usable: true,
                    angle: 1.57,
                },
                BinaryDoorState {
                    frame_name: "vault_door".to_string(),
                    open: false,
                    locked: true,
                    usable: false,
                    angle: 0.0,
                },
            ],
            entities: vec![
                BinaryEntityActorState {
                    frame_name: "paulie".to_string(),
                    pos: [12.5, 0.25, -44.0],
                    yaw: 1.1,
                    health: 95.0,
                    ai_state: 3,
                    ai_substate: 1,
                    active_weapon_id: 11,
                    dead: false,
                    in_car_name: Some("bolt_v8_01".to_string()),
                },
                BinaryEntityActorState {
                    frame_name: "guard_02".to_string(),
                    pos: [20.0, 0.0, -50.0],
                    yaw: -0.5,
                    health: 0.0,
                    ai_state: 0,
                    ai_substate: 0,
                    active_weapon_id: 7,
                    dead: true,
                    in_car_name: None,
                },
            ],
            detectors: vec![BinaryDetectorState {
                frame_name: "det_motel_gate".to_string(),
                signal: -3,
                wait_for_use: true,
                wait_for_hit: false,
            }],
            broken_world_glass: vec!["win_front_01".to_string(), "win_side_02".to_string()],
            mission_objectives: vec![5001, 5002, -1],
            active_timer_ms: Some(45_000),
            unbreakable_cars: vec!["bolt_v8_01".to_string()],
        };

        let mut snap = rich_snapshot();
        snap.extensions.world_state = Some(world.clone());
        let mut ext_bytes = Vec::new();
        encode_extensions(&mut ext_bytes, &snap.extensions);
        assert!(ext_bytes.windows(4).any(|w| w == EXT_TAG_WORLD_STATE));

        save_binary_slot(&dir, 0, "Tommy", 2, &snap).expect("save WRL1");
        let loaded = load_binary_slot(&dir, 0, 2).expect("load WRL1");
        assert_eq!(loaded, snap);
        assert_eq!(loaded.extensions.world_state.as_ref(), Some(&world));

        // 3. Reject NaN/Inf floats, empty names, and oversized collections on save & decode.
        let mut bad = snap.clone();
        bad.extensions.world_state.as_mut().unwrap().doors[0].angle = f32::NAN;
        assert!(save_binary_slot(&dir, 0, "Tommy", 3, &bad).is_err());
        assert!(decode_world_state(&encode_world_state(
            bad.extensions.world_state.as_ref().unwrap()
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.world_state.as_mut().unwrap().entities[0].pos[1] = f32::INFINITY;
        assert!(save_binary_slot(&dir, 0, "Tommy", 3, &bad).is_err());
        assert!(decode_world_state(&encode_world_state(
            bad.extensions.world_state.as_ref().unwrap()
        ))
        .is_err());

        let mut bad = snap.clone();
        bad.extensions.world_state.as_mut().unwrap().doors[0].frame_name = "  ".to_string();
        assert!(save_binary_slot(&dir, 0, "Tommy", 3, &bad).is_err());
        assert!(decode_world_state(&encode_world_state(
            bad.extensions.world_state.as_ref().unwrap()
        ))
        .is_err());

        let mut bad_count = world.clone();
        bad_count.mission_objectives = vec![1; MAX_MISSION_OBJECTIVES + 1];
        assert!(validate_world_state(&bad_count).is_err());
        assert!(decode_world_state(&encode_world_state(&bad_count)).is_err());

        let mut bad_cars = world.clone();
        bad_cars.unbreakable_cars = (0..=MAX_UNBREAKABLE_CARS)
            .map(|i| format!("car_{i}"))
            .collect();
        assert!(validate_world_state(&bad_cars).is_err());
        assert!(decode_world_state(&encode_world_state(&bad_cars)).is_err());

        // 4. Reject every truncation point and trailing byte.
        let valid_wrl1 = encode_world_state(&world);
        assert!(decode_world_state(&valid_wrl1).is_ok());
        for cut in 0..valid_wrl1.len() {
            assert!(decode_world_state(&valid_wrl1[..cut]).is_err());
        }
        let mut trailing = valid_wrl1;
        trailing.push(0);
        assert!(decode_world_state(&trailing).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m60a_all_extensions_coexist_and_legacy_v3_without_vms2_wrl1_decodes_cleanly() {
        let dir = unique_test_dir("m60a_compat");
        let mut snap = rich_snapshot();
        snap.extensions.garage_cars = vec!["bolt_ace".to_string()];
        snap.extensions.unlocked_weapons_mask =
            crate::combat_gameplay::DEFAULT_UNLOCKED_WEAPONS_MASK;
        snap.extensions.slot_weapon_ids = [7, 0, 0, 0, 0, 0];
        snap.extensions.item_ammo[0] = Some((7, 28));
        snap.extensions.medkit_used = true;
        snap.extensions.parnik_phase = 2;
        snap.extensions.vm_programs = vec![BinaryVmProgramState {
            kind: 2,
            owner_id: 0,
            program_counter: 5,
            elapsed: 100,
            command_time: 10,
            continuation: 1,
            floats: vec![1.0],
        }];

        // Legacy v3 save without VMS2 / WRL1 decodes with empty vm_programs_full and None world_state.
        save_binary_slot(&dir, 0, "Tommy", 1, &snap).expect("save legacy v3");
        let loaded_legacy = load_binary_slot(&dir, 0, 1).expect("load legacy v3");
        assert!(loaded_legacy.extensions.vm_programs_full.is_empty());
        assert!(loaded_legacy.extensions.world_state.is_none());
        assert_eq!(loaded_legacy, snap);

        // Now attach VMS2 + WRL1 alongside GAR1 + ARS1 + AMO1 + VMS1 and round-trip together.
        snap.extensions.vm_programs_full = vec![BinaryVmProgramFullState {
            kind: 2,
            owner_name: "script_0".to_string(),
            owner_id: 0,
            pc: 9,
            elapsed: 200,
            ai_priority: 50,
            ..Default::default()
        }];
        snap.extensions.world_state = Some(BinaryWorldActorState {
            active_timer_ms: Some(12_000),
            ..Default::default()
        });
        save_binary_slot(&dir, 0, "Tommy", 2, &snap).expect("save full v3");
        let loaded_full = load_binary_slot(&dir, 0, 2).expect("load full v3");
        assert_eq!(loaded_full, snap);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_game_error_reports_exact_variants_and_display_strings() {
        let dir = unique_test_dir("typed_errors");
        let snap = rich_snapshot();

        // 1. InvalidProfileNumber & InvalidSlotNumber
        let err_prof = save_binary_slot_typed(&dir, MAX_PROFILES as u32, "Tommy", 0, &snap)
            .expect_err("out-of-bounds profile");
        assert_eq!(
            err_prof,
            SaveGameError::InvalidProfileNumber {
                profile_num: MAX_PROFILES as u32,
                max_profiles: MAX_PROFILES,
            }
        );
        assert!(err_prof.to_string().contains("profile number"));
        assert_eq!(String::from(err_prof.clone()), err_prof.to_string());

        let err_slot = save_binary_slot_typed(&dir, 0, "Tommy", PROFILE_SAVE_FILES as u32, &snap)
            .expect_err("out-of-bounds slot");
        assert!(matches!(
            err_slot,
            SaveGameError::InvalidSlotNumber { slot, .. } if slot == PROFILE_SAVE_FILES as u32
        ));
        assert!(err_slot.to_string().contains("save slot"));

        // 2. Validation (non-finite float)
        let mut nan_snap = rich_snapshot();
        nan_snap.player.pos[0] = f32::NAN;
        let err_val = save_binary_slot_typed(&dir, 0, "Tommy", 0, &nan_snap)
            .expect_err("NaN validation error");
        assert!(matches!(err_val, SaveGameError::Validation(_)));
        assert!(err_val.to_string().contains("non-finite float"));

        // 3. Io (missing slot file on load and header inspection)
        let err_missing = load_binary_slot_typed(&dir, 0, 9).expect_err("missing slot");
        assert!(matches!(err_missing, SaveGameError::Io { .. }));
        assert!(err_missing.to_string().contains("missing save"));

        let err_hdr_missing =
            inspect_binary_slot_header_typed(&dir, 0, 9).expect_err("missing header");
        assert!(matches!(err_hdr_missing, SaveGameError::Io { .. }));

        // Save a valid slot and derive malformed variants from it.
        let path = save_binary_slot_typed(&dir, 0, "Tommy", 0, &snap).expect("save valid");
        let valid_bytes = fs::read(&path).expect("read valid save");
        assert_eq!(
            load_binary_slot_typed(&dir, 0, 0).expect("typed load"),
            snap
        );
        let (sg_head, _, _) = inspect_binary_slot_header_typed(&dir, 0, 0).expect("typed inspect");
        assert_eq!(sg_head.magic, SAVEGAME_HEAD_MAGIC);

        // 4. Truncated (short GStream header and mid-payload cut)
        let err_trunc_hdr = decode_binary_savegame_bytes_typed(&valid_bytes[..10])
            .expect_err("truncated gstream header");
        assert!(matches!(err_trunc_hdr, SaveGameError::Truncated(_)));
        assert!(err_trunc_hdr.to_string().contains("truncated"));

        let err_trunc_body =
            decode_binary_savegame_bytes_typed(&valid_bytes[..STREAM_HEAD_BYTES + 12])
                .expect_err("truncated payload");
        assert!(matches!(err_trunc_body, SaveGameError::Truncated(_)));
        assert!(err_trunc_body.to_string().contains("truncated"));

        // 5. StreamCipher (unaligned payload length)
        let mut unaligned = valid_bytes.clone();
        unaligned.push(0xaa);
        let err_cipher =
            decode_binary_savegame_bytes_typed(&unaligned).expect_err("unaligned stream");
        assert!(matches!(err_cipher, SaveGameError::StreamCipher(_)));
        assert!(err_cipher.to_string().contains("unaligned GStream"));

        // 6. InvalidMagic (wrong GStream magic & wrong SaveGameFileHead magic)
        let mut bad_stream_magic = valid_bytes.clone();
        bad_stream_magic[0..4].copy_from_slice(&PROFILE_MAGIC.to_le_bytes());
        let err_stream_magic =
            decode_binary_savegame_bytes_typed(&bad_stream_magic).expect_err("wrong GStream magic");
        assert!(matches!(err_stream_magic, SaveGameError::InvalidMagic(_)));
        assert!(err_stream_magic.to_string().contains("wrong GStream magic"));

        let mut bad_head_plain = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        bad_head_plain[0..4].copy_from_slice(&SAVEGAME_MAGIC.to_le_bytes());
        let err_head_magic =
            decode_binary_savegame_bytes_typed(&encode_gstream(SAVEGAME_MAGIC, &bad_head_plain))
                .expect_err("bad SaveGameFileHead magic");
        assert!(matches!(err_head_magic, SaveGameError::InvalidMagic(_)));
        assert!(err_head_magic
            .to_string()
            .contains("invalid SaveGameFileHead magic"));

        // 7. UnsupportedVersion (bad SaveGameFileHead version & bad LHRG version)
        let mut bad_head_ver = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        bad_head_ver[4..8].copy_from_slice(&(SAVEGAME_VERSION + 99).to_le_bytes());
        let err_head_ver =
            decode_binary_savegame_bytes_typed(&encode_gstream(SAVEGAME_MAGIC, &bad_head_ver))
                .expect_err("bad SaveGameFileHead version");
        assert!(matches!(err_head_ver, SaveGameError::UnsupportedVersion(_)));
        assert!(err_head_ver
            .to_string()
            .contains("unsupported SaveGameFileHead version"));

        let lhrg_off = SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES + SAVEGAME_GAME_HEAD_BYTES;
        let mut bad_lhrg_ver = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        bad_lhrg_ver[lhrg_off + 4..lhrg_off + 8].copy_from_slice(&99_u32.to_le_bytes());
        let err_lhrg_ver =
            decode_binary_savegame_bytes_typed(&encode_gstream(SAVEGAME_MAGIC, &bad_lhrg_ver))
                .expect_err("bad LHRG version");
        assert!(matches!(err_lhrg_ver, SaveGameError::UnsupportedVersion(_)));
        assert!(err_lhrg_ver
            .to_string()
            .contains("unsupported LHRG version"));

        // 8. InvalidUtf8 (non-UTF-8 byte in LHRG.mission_name)
        let mut bad_utf8 = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        // LHRG layout: 4 magic + 4 ver + 4 mission_name_len + mission_name bytes
        bad_utf8[lhrg_off + 12] = 0xff;
        let err_utf8 =
            decode_binary_savegame_bytes_typed(&encode_gstream(SAVEGAME_MAGIC, &bad_utf8))
                .expect_err("invalid UTF-8");
        assert!(matches!(err_utf8, SaveGameError::InvalidUtf8(_)));
        assert!(err_utf8.to_string().contains("invalid UTF-8"));

        // 9. TrailingData (extra bytes inside LHRG payload)
        let trailing_plain = decode_gstream(SAVEGAME_MAGIC, &valid_bytes).expect("decrypt");
        let old_game_head = SaveGameGameHead::from_bytes(
            &trailing_plain[SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES..lhrg_off],
        )
        .expect("game head");
        let old_lhrg_len = old_game_head.size as usize;
        let mut rebuilt = Vec::new();
        rebuilt.extend_from_slice(&trailing_plain[..SAVEGAME_HEAD_BYTES + SAVEGAME_INFO_BYTES]);
        let mut grown_head = old_game_head;
        grown_head.size = (old_lhrg_len + 4) as u32;
        rebuilt.extend_from_slice(&grown_head.to_bytes());
        rebuilt.extend_from_slice(&trailing_plain[lhrg_off..lhrg_off + old_lhrg_len]);
        rebuilt.extend_from_slice(&[0u8; 4]);
        rebuilt.extend_from_slice(&trailing_plain[lhrg_off + old_lhrg_len..]);
        let err_trailing =
            decode_binary_savegame_bytes_typed(&encode_gstream(SAVEGAME_MAGIC, &rebuilt))
                .expect_err("trailing LHRG data");
        assert!(matches!(err_trailing, SaveGameError::TrailingData(_)));
        assert!(err_trailing.to_string().contains("trailing bytes in LHRG"));

        // Verify std::error::Error trait object works cleanly.
        let std_err: &dyn std::error::Error = &err_trailing;
        assert_eq!(std_err.to_string(), err_trailing.to_string());

        let _ = fs::remove_dir_all(&dir);
    }
}
