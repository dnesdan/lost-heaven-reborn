#![forbid(unsafe_code)]

//! Persistent save-game profile serialization and slot management.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub use crate::binary_savegame::SaveGameError;

/// Current on-disk format version for legacy `.lhrsave` files (`LHR_SAVE_V1`).
pub const SAVE_PROFILE_VERSION: u32 = 1;
/// Extended format version supporting `garage_cars` and `unlocked_weapons_mask` (`LHR_SAVE_V2`).
pub const SAVE_PROFILE_VERSION_V2: u32 = 2;
pub const ACTIVE_PROFILE_FILE: &str = "active_profile.txt";
/// Binary save slot index reserved for automatic checkpoint saves (`mafiaNNN.000`).
pub const AUTOSAVE_SLOT_INDEX: u32 = 0;
/// Number of manual binary save slots per profile (`Slots 1..=5`, stored as `mafiaNNN.001..005`).
pub const MANUAL_SAVE_SLOT_COUNT: u32 = 5;

/// Returns `true` for empty, menu-only (`00menu*`), or FMV-only (`fmv*`) scenes
/// that cannot host a mid-mission gameplay save/restore.
pub fn is_non_playable_scene(mission_name: &str) -> bool {
    let trimmed = mission_name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower == "00menu"
        || lower.starts_with("00menu")
        || lower == "menu"
        || lower == "fmv"
        || lower.starts_with("fmv ")
        || lower.starts_with("fmv_")
        || lower.starts_with("fmv-")
}

const SAVE_HEADER_V1: &str = "LHR_SAVE_V1";
const SAVE_HEADER_V2: &str = "LHR_SAVE_V2";
const MIN_SLOT: u8 = 1;
const MAX_SLOT: u8 = 3;
const MAX_PROFILE_GARAGE_CARS: usize = crate::city_services::MAX_GARAGE_CARS;

/// Serializable player and mission progression snapshot for a save slot.
#[derive(Clone, Debug, PartialEq)]
pub struct GameSaveProfile {
    pub version: u32,
    pub slot: u8,
    pub mission_name: String,
    pub player_pos: [f32; 3],
    pub player_yaw: f32,
    pub player_health: i32,
    pub car_health: f32,
    pub cash_usd: i32,
    pub fares_completed: u32,
    pub completed_missions: Vec<String>,
    pub garage_cars: Vec<String>,
    pub unlocked_weapons_mask: u32,
}

impl GameSaveProfile {
    /// Typed variant of [`Self::validate_gameplay_restore`] returning structured [`SaveGameError`]
    /// diagnostics.
    pub fn validate_gameplay_restore_typed(&self) -> Result<(), SaveGameError> {
        let name = self.mission_name.trim();
        if is_non_playable_scene(name) {
            return Err(SaveGameError::Validation(format!(
                "cannot restore non-playable scene '{name}'"
            )));
        }
        if crate::campaign_missions::script_owns_chapter(name)
            || name.eq_ignore_ascii_case("championship")
        {
            return Err(SaveGameError::Validation(format!(
                "cannot restore '{name}' from a pose-only save"
            )));
        }
        Ok(())
    }

    /// A legacy position has neither a suspended VM nor a race owner.
    pub fn validate_gameplay_restore(&self) -> Result<(), String> {
        self.validate_gameplay_restore_typed().map_err(String::from)
    }

    /// Human-readable one-line summary for save/load slot UIs.
    pub fn summary_label(&self) -> String {
        format!(
            "Slot {}: {} | ${} | HP {}",
            self.slot,
            self.mission_name,
            self.cash_usd.max(0),
            self.player_health.clamp(0, 100)
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SaveDirPlatform {
    Windows,
    MacOs,
    Unix,
}

fn non_empty_env_path(val: Option<std::ffi::OsString>) -> Option<PathBuf> {
    val.filter(|s| !s.is_empty()).map(PathBuf::from)
}

fn is_xdg_absolute_path(path: &Path) -> bool {
    #[cfg(unix)]
    {
        path.is_absolute()
    }
    #[cfg(not(unix))]
    {
        path.is_absolute() || path.as_os_str().as_encoded_bytes().starts_with(b"/")
    }
}

fn resolve_save_dir_for_platform(
    platform: SaveDirPlatform,
    local_app_data: Option<std::ffi::OsString>,
    xdg_data_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    temp_dir: PathBuf,
) -> PathBuf {
    let base = match platform {
        SaveDirPlatform::Windows => non_empty_env_path(local_app_data),
        SaveDirPlatform::MacOs => {
            non_empty_env_path(home).map(|h| h.join("Library").join("Application Support"))
        }
        SaveDirPlatform::Unix => non_empty_env_path(xdg_data_home)
            .filter(|p| is_xdg_absolute_path(p))
            .or_else(|| non_empty_env_path(home).map(|h| h.join(".local").join("share"))),
    };
    base.unwrap_or(temp_dir).join("LostHeavenReborn")
}

/// Returns the default user-writable save and options directory outside the repository.
pub fn default_save_dir() -> PathBuf {
    let platform = if cfg!(target_os = "windows") {
        SaveDirPlatform::Windows
    } else if cfg!(target_os = "macos") {
        SaveDirPlatform::MacOs
    } else {
        SaveDirPlatform::Unix
    };
    resolve_save_dir_for_platform(
        platform,
        std::env::var_os("LOCALAPPDATA"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
        std::env::temp_dir(),
    )
}

/// Typed variant of [`slot_path`] validating `slot` (`1..=3`) and returning the corresponding
/// `.lhrsave` file path.
pub fn slot_path_typed(dir: &Path, slot: u8) -> Result<PathBuf, SaveGameError> {
    if !(MIN_SLOT..=MAX_SLOT).contains(&slot) {
        return Err(SaveGameError::InvalidSlotNumber {
            slot: u32::from(slot),
            detail: format!("invalid save slot {slot}: expected {MIN_SLOT}..={MAX_SLOT}"),
        });
    }
    Ok(dir.join(format!("slot_{slot}.lhrsave")))
}

/// Validates `slot` (`1..=3`) and returns the corresponding `.lhrsave` file path.
pub fn slot_path(dir: &Path, slot: u8) -> Result<PathBuf, String> {
    slot_path_typed(dir, slot).map_err(String::from)
}

fn sanitize_text(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

fn sanitize_mission_list_item(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_control() && *c != ',')
        .collect::<String>()
        .trim()
        .to_string()
}

fn sanitize_finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

/// Serializes a profile into the deterministic `LHR_SAVE_V1` / `LHR_SAVE_V2` key=value format.
pub fn serialize_profile(profile: &GameSaveProfile) -> String {
    let mission_name = sanitize_text(&profile.mission_name);
    let pos = [
        sanitize_finite(profile.player_pos[0], 0.0),
        sanitize_finite(profile.player_pos[1], 0.0),
        sanitize_finite(profile.player_pos[2], 0.0),
    ];
    let yaw = sanitize_finite(profile.player_yaw, 0.0);
    let health = profile.player_health.clamp(0, 100);
    let car_health = sanitize_finite(profile.car_health, 0.0).clamp(0.0, 100.0);
    let completed = profile
        .completed_missions
        .iter()
        .map(|m| sanitize_mission_list_item(m))
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    let garage_cars: Vec<String> = profile
        .garage_cars
        .iter()
        .map(|c| sanitize_mission_list_item(c))
        .filter(|c| !c.is_empty())
        .take(MAX_PROFILE_GARAGE_CARS)
        .collect();
    let use_v2 = profile.version >= SAVE_PROFILE_VERSION_V2
        || !garage_cars.is_empty()
        || profile.unlocked_weapons_mask != 0;
    let header = if use_v2 {
        SAVE_HEADER_V2
    } else {
        SAVE_HEADER_V1
    };
    let effective_version = if use_v2 {
        SAVE_PROFILE_VERSION_V2
    } else {
        profile.version
    };

    let mut out = String::with_capacity(256);
    let _ = writeln!(out, "{header}");
    let _ = writeln!(out, "version={effective_version}");
    let _ = writeln!(out, "slot={}", profile.slot);
    let _ = writeln!(out, "mission_name={mission_name}");
    let _ = writeln!(out, "player_pos={},{},{}", pos[0], pos[1], pos[2]);
    let _ = writeln!(out, "player_yaw={yaw}");
    let _ = writeln!(out, "player_health={health}");
    let _ = writeln!(out, "car_health={car_health}");
    let _ = writeln!(out, "cash_usd={}", profile.cash_usd);
    let _ = writeln!(out, "fares_completed={}", profile.fares_completed);
    let _ = writeln!(out, "completed_missions={completed}");
    if !garage_cars.is_empty() {
        let _ = writeln!(out, "garage_cars={}", garage_cars.join(","));
    }
    if profile.unlocked_weapons_mask != 0 {
        let _ = writeln!(
            out,
            "unlocked_weapons_mask={}",
            profile.unlocked_weapons_mask
        );
    }
    out
}

fn parse_finite_f32(raw: &str, field: &str) -> Result<f32, SaveGameError> {
    let value: f32 = raw
        .trim()
        .parse()
        .map_err(|_| SaveGameError::Validation(format!("invalid float for '{field}': '{raw}'")))?;
    if !value.is_finite() {
        return Err(SaveGameError::Validation(format!(
            "non-finite float for '{field}': '{raw}'"
        )));
    }
    Ok(value)
}

/// Typed variant of [`parse_profile`] strictly parsing an `LHR_SAVE_V1` or `LHR_SAVE_V2` document
/// into a [`GameSaveProfile`].
pub fn parse_profile_typed(raw: &str) -> Result<GameSaveProfile, SaveGameError> {
    let mut lines = raw.lines();
    let header = lines
        .next()
        .map(str::trim)
        .ok_or_else(|| SaveGameError::Truncated("empty save profile".to_string()))?;
    if header != SAVE_HEADER_V1 && header != SAVE_HEADER_V2 {
        return Err(SaveGameError::InvalidMagic(format!(
            "invalid save header '{header}': expected '{SAVE_HEADER_V1}' or '{SAVE_HEADER_V2}'"
        )));
    }

    let mut version: Option<u32> = None;
    let mut slot: Option<u8> = None;
    let mut mission_name: Option<String> = None;
    let mut player_pos: Option<[f32; 3]> = None;
    let mut player_yaw: Option<f32> = None;
    let mut player_health: Option<i32> = None;
    let mut car_health: Option<f32> = None;
    let mut cash_usd: Option<i32> = None;
    let mut fares_completed: Option<u32> = None;
    let mut completed_missions: Option<Vec<String>> = None;
    let mut garage_cars: Option<Vec<String>> = None;
    let mut unlocked_weapons_mask: Option<u32> = None;

    for (idx, line) in lines.enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let line_no = idx + 2;
        let (key, value) = trimmed.split_once('=').ok_or_else(|| {
            SaveGameError::Validation(format!("malformed line {line_no}: expected 'key=value'"))
        })?;
        let key = key.trim();
        let value = value.trim();

        match key {
            "version" => {
                let parsed: u32 = value.parse().map_err(|_| {
                    SaveGameError::Validation(format!(
                        "invalid version '{value}' on line {line_no}"
                    ))
                })?;
                if parsed != SAVE_PROFILE_VERSION && parsed != SAVE_PROFILE_VERSION_V2 {
                    return Err(SaveGameError::UnsupportedVersion(format!(
                        "unsupported save version {parsed}: expected {SAVE_PROFILE_VERSION} or {SAVE_PROFILE_VERSION_V2}"
                    )));
                }
                version = Some(parsed);
            }
            "slot" => {
                let parsed: u8 = value.parse().map_err(|_| {
                    SaveGameError::Validation(format!("invalid slot '{value}' on line {line_no}"))
                })?;
                if !(MIN_SLOT..=MAX_SLOT).contains(&parsed) {
                    return Err(SaveGameError::InvalidSlotNumber {
                        slot: u32::from(parsed),
                        detail: format!(
                            "invalid slot {parsed} on line {line_no}: expected {MIN_SLOT}..={MAX_SLOT}"
                        ),
                    });
                }
                slot = Some(parsed);
            }
            "mission_name" => {
                let sanitized = sanitize_text(value);
                if sanitized.is_empty() {
                    return Err(SaveGameError::Validation(format!(
                        "mission_name must not be empty on line {line_no}"
                    )));
                }
                mission_name = Some(sanitized);
            }
            "player_pos" => {
                let parts: Vec<&str> = value.split(',').collect();
                if parts.len() != 3 {
                    return Err(SaveGameError::Validation(format!(
                        "invalid player_pos on line {line_no}: expected 3 comma-separated floats"
                    )));
                }
                let x = parse_finite_f32(parts[0], "player_pos.x")?;
                let y = parse_finite_f32(parts[1], "player_pos.y")?;
                let z = parse_finite_f32(parts[2], "player_pos.z")?;
                player_pos = Some([x, y, z]);
            }
            "player_yaw" => {
                player_yaw = Some(parse_finite_f32(value, "player_yaw")?);
            }
            "player_health" => {
                let parsed: i32 = value.parse().map_err(|_| {
                    SaveGameError::Validation(format!(
                        "invalid player_health '{value}' on line {line_no}"
                    ))
                })?;
                player_health = Some(parsed.clamp(0, 100));
            }
            "car_health" => {
                let parsed = parse_finite_f32(value, "car_health")?;
                car_health = Some(parsed.clamp(0.0, 100.0));
            }
            "cash_usd" => {
                let parsed: i32 = value.parse().map_err(|_| {
                    SaveGameError::Validation(format!(
                        "invalid cash_usd '{value}' on line {line_no}"
                    ))
                })?;
                cash_usd = Some(parsed);
            }
            "fares_completed" => {
                let parsed: u32 = value.parse().map_err(|_| {
                    SaveGameError::Validation(format!(
                        "invalid fares_completed '{value}' on line {line_no}"
                    ))
                })?;
                fares_completed = Some(parsed);
            }
            "completed_missions" => {
                let list = if value.is_empty() {
                    Vec::new()
                } else {
                    value
                        .split(',')
                        .map(sanitize_mission_list_item)
                        .filter(|s| !s.is_empty())
                        .collect()
                };
                completed_missions = Some(list);
            }
            "garage_cars" => {
                let list: Vec<String> = if value.is_empty() {
                    Vec::new()
                } else {
                    value
                        .split(',')
                        .map(sanitize_mission_list_item)
                        .filter(|s| !s.is_empty())
                        .collect()
                };
                if list.len() > MAX_PROFILE_GARAGE_CARS {
                    return Err(SaveGameError::Validation(format!(
                        "garage_cars count {} exceeds {MAX_PROFILE_GARAGE_CARS} on line {line_no}",
                        list.len()
                    )));
                }
                garage_cars = Some(list);
            }
            "unlocked_weapons_mask" => {
                let parsed: u32 = value.parse().map_err(|_| {
                    SaveGameError::Validation(format!(
                        "invalid unlocked_weapons_mask '{value}' on line {line_no}"
                    ))
                })?;
                unlocked_weapons_mask = Some(parsed);
            }
            other => {
                return Err(SaveGameError::Validation(format!(
                    "unknown key '{other}' on line {line_no}"
                )));
            }
        }
    }

    Ok(GameSaveProfile {
        version: version
            .ok_or_else(|| SaveGameError::Validation("missing required key 'version'".into()))?,
        slot: slot
            .ok_or_else(|| SaveGameError::Validation("missing required key 'slot'".into()))?,
        mission_name: mission_name.ok_or_else(|| {
            SaveGameError::Validation("missing required key 'mission_name'".into())
        })?,
        player_pos: player_pos
            .ok_or_else(|| SaveGameError::Validation("missing required key 'player_pos'".into()))?,
        player_yaw: player_yaw
            .ok_or_else(|| SaveGameError::Validation("missing required key 'player_yaw'".into()))?,
        player_health: player_health.ok_or_else(|| {
            SaveGameError::Validation("missing required key 'player_health'".into())
        })?,
        car_health: car_health
            .ok_or_else(|| SaveGameError::Validation("missing required key 'car_health'".into()))?,
        cash_usd: cash_usd
            .ok_or_else(|| SaveGameError::Validation("missing required key 'cash_usd'".into()))?,
        fares_completed: fares_completed.ok_or_else(|| {
            SaveGameError::Validation("missing required key 'fares_completed'".into())
        })?,
        completed_missions: completed_missions.unwrap_or_default(),
        garage_cars: garage_cars.unwrap_or_default(),
        unlocked_weapons_mask: unlocked_weapons_mask.unwrap_or(0),
    })
}

/// Strictly parses an `LHR_SAVE_V1` or `LHR_SAVE_V2` document into a [`GameSaveProfile`].
pub fn parse_profile(raw: &str) -> Result<GameSaveProfile, String> {
    parse_profile_typed(raw).map_err(String::from)
}

/// Typed variant of [`save_slot`] atomically writing a profile to the specified slot (`1..=3`)
/// inside `dir`.
pub fn save_slot_typed(
    dir: &Path,
    slot: u8,
    profile: &GameSaveProfile,
) -> Result<PathBuf, SaveGameError> {
    let target_path = slot_path_typed(dir, slot)?;
    let sanitized_mission = sanitize_text(&profile.mission_name);
    if sanitized_mission.is_empty() {
        return Err(SaveGameError::Validation(
            "cannot save profile with empty mission_name".to_string(),
        ));
    }

    let mut normalized = profile.clone();
    normalized.version = if normalized.version >= SAVE_PROFILE_VERSION_V2
        || !normalized.garage_cars.is_empty()
        || normalized.unlocked_weapons_mask != 0
    {
        SAVE_PROFILE_VERSION_V2
    } else {
        SAVE_PROFILE_VERSION
    };
    normalized.slot = slot;
    normalized.mission_name = sanitized_mission;

    let encoded = serialize_profile(&normalized);
    fs::create_dir_all(dir).map_err(|err| SaveGameError::Io {
        context: format!("failed to create save directory '{}'", dir.display()),
        detail: err.to_string(),
    })?;

    let tmp_path = dir.join(format!("slot_{slot}.{}.tmp", std::process::id()));
    fs::write(&tmp_path, encoded.as_bytes()).map_err(|err| SaveGameError::Io {
        context: format!("failed to write temporary save '{}'", tmp_path.display()),
        detail: err.to_string(),
    })?;

    if let Err(rename_err) = fs::rename(&tmp_path, &target_path) {
        if target_path.exists() {
            let _ = fs::remove_file(&target_path);
            if let Err(retry_err) = fs::rename(&tmp_path, &target_path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(SaveGameError::Io {
                    context: format!("failed to replace save '{}'", target_path.display()),
                    detail: retry_err.to_string(),
                });
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(SaveGameError::Io {
                context: format!("failed to move save to '{}'", target_path.display()),
                detail: rename_err.to_string(),
            });
        }
    }

    Ok(target_path)
}

/// Atomically writes a profile to the specified slot (`1..=3`) inside `dir`.
pub fn save_slot(dir: &Path, slot: u8, profile: &GameSaveProfile) -> Result<PathBuf, String> {
    save_slot_typed(dir, slot, profile).map_err(String::from)
}

/// Typed variant of [`load_slot`] loading and parsing a save slot (`1..=3`), returning `Ok(None)`
/// if absent.
pub fn load_slot_typed(dir: &Path, slot: u8) -> Result<Option<GameSaveProfile>, SaveGameError> {
    let path = slot_path_typed(dir, slot)?;
    match fs::read_to_string(&path) {
        Ok(raw) => parse_profile_typed(&raw).map(Some),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(SaveGameError::Io {
            context: format!("failed to read save '{}'", path.display()),
            detail: err.to_string(),
        }),
    }
}

/// Loads and parses a save slot (`1..=3`), returning `Ok(None)` if absent.
pub fn load_slot(dir: &Path, slot: u8) -> Result<Option<GameSaveProfile>, String> {
    load_slot_typed(dir, slot).map_err(String::from)
}

/// Inspects slots `1..=3` in `dir`, returning any valid profile found for each slot.
pub fn list_slots(dir: &Path) -> Vec<(u8, Option<GameSaveProfile>)> {
    (MIN_SLOT..=MAX_SLOT)
        .map(|slot| (slot, load_slot(dir, slot).ok().flatten()))
        .collect()
}

/// Summary metadata for one encrypted binary save slot (`mafia{profile:03}.{slot:03}`).
#[derive(Clone, Debug, PartialEq)]
pub struct SaveSlotMetadata {
    pub slot_index: u32,
    pub is_autosave: bool,
    pub occupied: bool,
    pub mission_name: String,
    pub display_label: String,
    pub cash_usd: i32,
    pub health: f32,
    pub modified_unix_secs: u64,
}

/// Lists Autosave (`slot_index = 0`) and manual binary save slots (`1..=MANUAL_SAVE_SLOT_COUNT`)
/// for `profile_idx` under `root_dir`, formatting Czech UI display labels such as
/// `"Autosave — MISE01 (100 HP)"` or `"Slot 2 — Prázdný"`.
pub fn list_profile_save_slots(root_dir: &Path, profile_idx: u32) -> Vec<SaveSlotMetadata> {
    let mut slots = Vec::with_capacity((MANUAL_SAVE_SLOT_COUNT as usize) + 1);
    for slot_index in AUTOSAVE_SLOT_INDEX..=MANUAL_SAVE_SLOT_COUNT {
        let is_autosave = slot_index == AUTOSAVE_SLOT_INDEX;
        let prefix = if is_autosave {
            "Autosave".to_string()
        } else {
            format!("Slot {slot_index}")
        };
        let empty = SaveSlotMetadata {
            slot_index,
            is_autosave,
            occupied: false,
            mission_name: String::new(),
            display_label: format!("{prefix} — Prázdný"),
            cash_usd: 0,
            health: 0.0,
            modified_unix_secs: 0,
        };
        let Ok(path) = crate::binary_savegame::binary_slot_path(root_dir, profile_idx, slot_index)
        else {
            slots.push(empty);
            continue;
        };
        let Ok(meta) = fs::metadata(&path) else {
            slots.push(empty);
            continue;
        };
        if !meta.is_file() {
            slots.push(empty);
            continue;
        }
        let modified_unix_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        match crate::binary_savegame::load_binary_slot(root_dir, profile_idx, slot_index) {
            Ok(snapshot) => {
                let mission_name = snapshot.mission_name.trim().to_string();
                let health = snapshot.player.health.max(0) as f32;
                let hp_display = health.round() as i32;
                let display_label = format!("{prefix} — {mission_name} ({hp_display} HP)");
                slots.push(SaveSlotMetadata {
                    slot_index,
                    is_autosave,
                    occupied: true,
                    mission_name,
                    display_label,
                    cash_usd: snapshot.cash_usd,
                    health,
                    modified_unix_secs,
                });
            }
            Err(_) => {
                slots.push(SaveSlotMetadata {
                    display_label: format!("{prefix} — Poškozený"),
                    modified_unix_secs,
                    ..empty
                });
            }
        }
    }
    slots
}

/// Typed variant of [`delete_profile_save_slot`] returning structured [`SaveGameError`]
/// diagnostics.
pub fn delete_profile_save_slot_typed(
    root_dir: &Path,
    profile_idx: u32,
    slot_index: u32,
) -> Result<bool, SaveGameError> {
    let path = crate::binary_savegame::binary_slot_path_typed(root_dir, profile_idx, slot_index)?;
    match fs::remove_file(&path) {
        Ok(()) => {
            let mirror = path.with_added_extension("lhrsave");
            match fs::remove_file(&mirror) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(SaveGameError::Io {
                        context: format!(
                            "deleted save slot '{}' but failed to remove mirror '{}'",
                            path.display(),
                            mirror.display()
                        ),
                        detail: err.to_string(),
                    });
                }
            }
            Ok(true)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(SaveGameError::Io {
            context: format!("failed to delete save slot '{}'", path.display()),
            detail: err.to_string(),
        }),
    }
}

/// Deletes the encrypted binary save slot (`mafia{profile:03}.{slot:03}`) and any companion
/// `.lhrsave` mirror. Returns `Ok(true)` if the slot existed and was deleted, `Ok(false)`
/// if the slot was already absent, or `Err` on out-of-bounds indices or I/O failures.
pub fn delete_profile_save_slot(
    root_dir: &Path,
    profile_idx: u32,
    slot_index: u32,
) -> Result<bool, String> {
    delete_profile_save_slot_typed(root_dir, profile_idx, slot_index).map_err(String::from)
}

/// Typed variant of [`save_binary_slot`] returning structured [`SaveGameError`] diagnostics.
pub fn save_binary_slot_typed(
    root_dir: &Path,
    profile_idx: u32,
    slot_index: u32,
    snapshot: &crate::binary_savegame::BinarySaveSnapshot,
) -> Result<PathBuf, SaveGameError> {
    let existing_name =
        crate::binary_savegame::profile::read_profile_head_typed(root_dir, profile_idx)?
            .map(|head| head.name_str().to_string())
            .filter(|name| !name.trim().is_empty());
    let profile_name = existing_name.as_deref().unwrap_or("Tommy");
    crate::binary_savegame::save_binary_slot_typed(
        root_dir,
        profile_idx,
        profile_name,
        slot_index,
        snapshot,
    )
}

/// Saves an encrypted binary snapshot to `mafia{profile_idx:03}.{slot_index:03}` under `root_dir`,
/// preserving an existing profile header or creating a default profile if absent.
pub fn save_binary_slot(
    root_dir: &Path,
    profile_idx: u32,
    slot_index: u32,
    snapshot: &crate::binary_savegame::BinarySaveSnapshot,
) -> Result<PathBuf, String> {
    save_binary_slot_typed(root_dir, profile_idx, slot_index, snapshot).map_err(String::from)
}

/// Typed variant of [`load_binary_slot`] returning structured [`SaveGameError`] diagnostics.
pub fn load_binary_slot_typed(
    root_dir: &Path,
    profile_idx: u32,
    slot_index: u32,
) -> Result<crate::binary_savegame::BinarySaveSnapshot, SaveGameError> {
    crate::binary_savegame::load_binary_slot_typed(root_dir, profile_idx, slot_index)
}

/// Loads and decrypts a binary snapshot from `mafia{profile_idx:03}.{slot_index:03}` under `root_dir`.
pub fn load_binary_slot(
    root_dir: &Path,
    profile_idx: u32,
    slot_index: u32,
) -> Result<crate::binary_savegame::BinarySaveSnapshot, String> {
    load_binary_slot_typed(root_dir, profile_idx, slot_index).map_err(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_test_dir(tag: &str) -> PathBuf {
        let seq = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lhr_save_profile_test_{tag}_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_profile(slot: u8) -> GameSaveProfile {
        GameSaveProfile {
            version: SAVE_PROFILE_VERSION,
            slot,
            mission_name: "mise01-ulice".to_string(),
            player_pos: [12.5, 1.75, -44.25],
            player_yaw: 1.25,
            player_health: 85,
            car_health: 92.5,
            cash_usd: 450,
            fares_completed: 3,
            completed_missions: vec!["intro".to_string(), "mise00-tutorial".to_string()],
            garage_cars: Vec::new(),
            unlocked_weapons_mask: 0,
        }
    }

    #[test]
    fn default_save_dir_points_to_lost_heaven_saves() {
        let dir = default_save_dir();
        let last = dir
            .file_name()
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_default();
        assert_eq!(last, "LostHeavenReborn");
    }

    #[test]
    fn resolve_save_dir_handles_windows_macos_linux_and_fallback() {
        use std::ffi::OsString;
        let temp = PathBuf::from("/tmp/fallback");

        // Windows: %LOCALAPPDATA%\LostHeavenReborn
        let win = resolve_save_dir_for_platform(
            SaveDirPlatform::Windows,
            Some(OsString::from("C:\\Users\\Tommy\\AppData\\Local")),
            Some(OsString::from("/ignored/xdg")),
            Some(OsString::from("/ignored/home")),
            temp.clone(),
        );
        assert_eq!(
            win,
            PathBuf::from("C:\\Users\\Tommy\\AppData\\Local").join("LostHeavenReborn")
        );

        // Windows fallback when LOCALAPPDATA is missing or empty.
        let win_fallback = resolve_save_dir_for_platform(
            SaveDirPlatform::Windows,
            Some(OsString::from("")),
            Some(OsString::from("/ignored/xdg")),
            Some(OsString::from("/ignored/home")),
            temp.clone(),
        );
        assert_eq!(win_fallback, temp.join("LostHeavenReborn"));

        // macOS: $HOME/Library/Application Support/LostHeavenReborn
        let mac = resolve_save_dir_for_platform(
            SaveDirPlatform::MacOs,
            None,
            Some(OsString::from("/ignored/xdg")),
            Some(OsString::from("/Users/tommy")),
            temp.clone(),
        );
        assert_eq!(
            mac,
            PathBuf::from("/Users/tommy")
                .join("Library")
                .join("Application Support")
                .join("LostHeavenReborn")
        );

        // macOS fallback when HOME is absent.
        let mac_fallback =
            resolve_save_dir_for_platform(SaveDirPlatform::MacOs, None, None, None, temp.clone());
        assert_eq!(mac_fallback, temp.join("LostHeavenReborn"));

        // Linux / other Unix: prefers $XDG_DATA_HOME/LostHeavenReborn.
        let linux_xdg = resolve_save_dir_for_platform(
            SaveDirPlatform::Unix,
            None,
            Some(OsString::from("/home/tommy/.data")),
            Some(OsString::from("/home/tommy")),
            temp.clone(),
        );
        assert_eq!(
            linux_xdg,
            PathBuf::from("/home/tommy/.data").join("LostHeavenReborn")
        );

        // Linux / other Unix: falls back to $HOME/.local/share/LostHeavenReborn when XDG is missing/empty.
        let linux_home = resolve_save_dir_for_platform(
            SaveDirPlatform::Unix,
            None,
            Some(OsString::from("")),
            Some(OsString::from("/home/tommy")),
            temp.clone(),
        );
        assert_eq!(
            linux_home,
            PathBuf::from("/home/tommy")
                .join(".local")
                .join("share")
                .join("LostHeavenReborn")
        );

        // Linux / other Unix: ignores relative XDG_DATA_HOME per XDG Base Directory Specification.
        for relative in ["relative/data", "./local_data", "../shared"] {
            let linux_rel_xdg = resolve_save_dir_for_platform(
                SaveDirPlatform::Unix,
                None,
                Some(OsString::from(relative)),
                Some(OsString::from("/home/tommy")),
                temp.clone(),
            );
            assert_eq!(
                linux_rel_xdg,
                PathBuf::from("/home/tommy")
                    .join(".local")
                    .join("share")
                    .join("LostHeavenReborn"),
                "relative XDG_DATA_HOME={relative:?} must fall back to $HOME/.local/share"
            );
        }

        // Linux / other Unix: falls back to temp_dir/LostHeavenReborn only if all env vars are missing.
        let linux_fallback =
            resolve_save_dir_for_platform(SaveDirPlatform::Unix, None, None, None, temp.clone());
        assert_eq!(linux_fallback, temp.join("LostHeavenReborn"));
    }

    #[test]
    fn slot_path_validates_bounds() {
        let dir = Path::new("saves");
        assert!(slot_path(dir, 0).is_err());
        assert!(slot_path(dir, 4).is_err());
        assert_eq!(
            slot_path(dir, 1).expect("slot 1"),
            dir.join("slot_1.lhrsave")
        );
        assert_eq!(
            slot_path(dir, 3).expect("slot 3"),
            dir.join("slot_3.lhrsave")
        );
    }

    #[test]
    fn serialize_and_parse_round_trip() {
        let profile = sample_profile(2);
        let encoded = serialize_profile(&profile);
        assert!(encoded.starts_with("LHR_SAVE_V1\n"));
        let decoded = parse_profile(&encoded).expect("round-trip parse");
        assert_eq!(decoded, profile);
    }

    #[test]
    fn serialize_sanitizes_control_chars_and_non_finite_floats() {
        let mut profile = sample_profile(1);
        profile.mission_name = "mise02\n\r\t-taxi".to_string();
        profile.player_pos = [f32::NAN, f32::INFINITY, -3.5];
        profile.player_yaw = f32::NEG_INFINITY;
        profile.car_health = f32::NAN;
        profile.completed_missions = vec!["intro\n".to_string(), "a,b".to_string()];

        let encoded = serialize_profile(&profile);
        let decoded = parse_profile(&encoded).expect("sanitized parse");
        assert_eq!(decoded.mission_name, "mise02-taxi");
        assert_eq!(decoded.player_pos, [0.0, 0.0, -3.5]);
        assert_eq!(decoded.player_yaw, 0.0);
        assert_eq!(decoded.car_health, 0.0);
        assert_eq!(
            decoded.completed_missions,
            vec!["intro".to_string(), "ab".to_string()]
        );
    }

    #[test]
    fn parse_clamps_health_and_rejects_invalid_inputs() {
        let raw = "\
LHR_SAVE_V1
version=1
slot=1
mission_name=mise01-ulice
player_pos=1,2,3
player_yaw=0.5
player_health=250
car_health=-15.0
cash_usd=100
fares_completed=1
completed_missions=
";
        let parsed = parse_profile(raw).expect("clamped parse");
        assert_eq!(parsed.player_health, 100);
        assert_eq!(parsed.car_health, 0.0);
        assert!(parsed.completed_missions.is_empty());

        assert!(parse_profile("WRONG_HEADER\nversion=1").is_err());
        assert!(parse_profile(&raw.replace("player_yaw=0.5", "player_yaw=NaN")).is_err());
        assert!(parse_profile(&raw.replace("mission_name=mise01-ulice", "mission_name=")).is_err());
        assert!(parse_profile(&raw.replace("slot=1", "slot=9")).is_err());
        assert!(parse_profile(&raw.replace("version=1", "version=99")).is_err());
    }

    #[test]
    fn save_load_overwrite_and_list_slots() {
        let dir = unique_test_dir("io");
        assert_eq!(load_slot(&dir, 1).expect("missing slot"), None);

        let p1 = sample_profile(1);
        let path1 = save_slot(&dir, 1, &p1).expect("save slot 1");
        assert!(path1.exists());
        assert_eq!(load_slot(&dir, 1).expect("load slot 1"), Some(p1));

        let mut p1_updated = sample_profile(1);
        p1_updated.cash_usd = 1250;
        p1_updated.mission_name = "mise03-molotov".to_string();
        save_slot(&dir, 1, &p1_updated).expect("overwrite slot 1");
        assert_eq!(
            load_slot(&dir, 1).expect("load overwritten slot 1"),
            Some(p1_updated.clone())
        );

        let p3 = sample_profile(3);
        save_slot(&dir, 3, &p3).expect("save slot 3");

        let listed = list_slots(&dir);
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[0], (1, Some(p1_updated)));
        assert_eq!(listed[1], (2, None));
        assert_eq!(listed[2], (3, Some(p3)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn summary_label_formats_and_clamps_values() {
        let mut p = sample_profile(2);
        p.cash_usd = -50;
        p.player_health = 140;
        assert_eq!(p.summary_label(), "Slot 2: mise01-ulice | $0 | HP 100");

        p.cash_usd = 750;
        p.player_health = -10;
        assert_eq!(p.summary_label(), "Slot 2: mise01-ulice | $750 | HP 0");
    }

    #[test]
    fn v2_garage_and_arsenal_round_trip_while_v1_stays_readable() {
        let mut p = sample_profile(1);
        p.version = SAVE_PROFILE_VERSION_V2;
        p.garage_cars = vec!["bolt_ace".to_string(), "fordhot".to_string()];
        p.unlocked_weapons_mask = 0x0000_fc7c;

        let encoded = serialize_profile(&p);
        assert!(encoded.starts_with("LHR_SAVE_V2\n"));
        assert!(encoded.contains("garage_cars=bolt_ace,fordhot\n"));
        assert!(encoded.contains("unlocked_weapons_mask=64636\n"));

        let decoded = parse_profile(&encoded).expect("parse v2");
        assert_eq!(decoded, p);

        // Legacy v1 without optional fields still parses cleanly with defaults.
        let v1_raw = "\
LHR_SAVE_V1
version=1
slot=2
mission_name=freeride
player_pos=0,0,0
player_yaw=0
player_health=100
car_health=100
cash_usd=250
fares_completed=1
completed_missions=
";
        let parsed_v1 = parse_profile(v1_raw).expect("parse v1");
        assert_eq!(parsed_v1.version, SAVE_PROFILE_VERSION);
        assert!(parsed_v1.garage_cars.is_empty());
        assert_eq!(parsed_v1.unlocked_weapons_mask, 0);
    }

    #[test]
    fn m60a_multi_slot_autosave_list_save_load_and_delete() {
        use crate::binary_savegame::{
            BinaryPlayerState, BinarySaveSnapshot, BinaryVmProgramFullState,
        };

        let dir = unique_test_dir("m60a_browser");

        // 1. Empty profile returns Autosave (0) + manual Slots 1..=5 with Czech labels.
        let initial = list_profile_save_slots(&dir, 0);
        assert_eq!(initial.len(), (MANUAL_SAVE_SLOT_COUNT as usize) + 1);
        assert_eq!(initial[0].slot_index, AUTOSAVE_SLOT_INDEX);
        assert!(initial[0].is_autosave);
        assert!(!initial[0].occupied);
        assert_eq!(initial[0].display_label, "Autosave — Prázdný");
        for slot in 1..=MANUAL_SAVE_SLOT_COUNT {
            let meta = &initial[slot as usize];
            assert_eq!(meta.slot_index, slot);
            assert!(!meta.is_autosave);
            assert!(!meta.occupied);
            assert_eq!(meta.display_label, format!("Slot {slot} — Prázdný"));
        }

        // 2. Save Autosave (slot 0) and manual slots 2 & 5 with full VM state.
        let mut auto_snap = BinarySaveSnapshot {
            mission_name: "MISE01".to_string(),
            cash_usd: 250,
            player: BinaryPlayerState {
                health: 100,
                max_health: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        auto_snap
            .extensions
            .vm_programs_full
            .push(BinaryVmProgramFullState {
                kind: 2,
                owner_name: "script_0".to_string(),
                pc: 8,
                ai_priority: 50,
                ..Default::default()
            });
        let auto_path = save_binary_slot(&dir, 0, AUTOSAVE_SLOT_INDEX, &auto_snap).unwrap();
        assert_eq!(auto_path, dir.join("savegame").join("mafia000.000"));
        assert_eq!(
            load_binary_slot(&dir, 0, AUTOSAVE_SLOT_INDEX).unwrap(),
            auto_snap
        );

        let slot2_snap = BinarySaveSnapshot {
            mission_name: "MISE04-MOTEL".to_string(),
            cash_usd: 1_200,
            player: BinaryPlayerState {
                health: 64,
                max_health: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        save_binary_slot(&dir, 0, 2, &slot2_snap).unwrap();

        let slot5_snap = BinarySaveSnapshot {
            mission_name: "freeride".to_string(),
            cash_usd: 9_500,
            player: BinaryPlayerState {
                health: 88,
                max_health: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        save_binary_slot(&dir, 0, MANUAL_SAVE_SLOT_COUNT, &slot5_snap).unwrap();

        let listed = list_profile_save_slots(&dir, 0);
        assert!(listed[0].occupied);
        assert!(listed[0].is_autosave);
        assert_eq!(listed[0].mission_name, "MISE01");
        assert_eq!(listed[0].display_label, "Autosave — MISE01 (100 HP)");
        assert_eq!(listed[0].cash_usd, 250);
        assert_eq!(listed[0].health, 100.0);
        assert!(listed[0].modified_unix_secs > 0);

        assert!(!listed[1].occupied);
        assert_eq!(listed[1].display_label, "Slot 1 — Prázdný");

        assert!(listed[2].occupied);
        assert!(!listed[2].is_autosave);
        assert_eq!(listed[2].mission_name, "MISE04-MOTEL");
        assert_eq!(listed[2].display_label, "Slot 2 — MISE04-MOTEL (64 HP)");
        assert_eq!(listed[2].cash_usd, 1_200);
        assert_eq!(listed[2].health, 64.0);

        assert!(listed[5].occupied);
        assert_eq!(listed[5].display_label, "Slot 5 — freeride (88 HP)");
        assert_eq!(load_binary_slot(&dir, 0, 5).unwrap(), slot5_snap);

        // 3. Deleting an occupied slot removes it and returns Ok(true); deleting an empty slot returns Ok(false).
        assert!(delete_profile_save_slot(&dir, 0, 2).unwrap());
        assert!(!delete_profile_save_slot(&dir, 0, 2).unwrap());
        assert!(!delete_profile_save_slot(&dir, 0, 3).unwrap());
        assert!(delete_profile_save_slot(&dir, 999, 0).is_err());

        let after_delete = list_profile_save_slots(&dir, 0);
        assert!(!after_delete[2].occupied);
        assert_eq!(after_delete[2].display_label, "Slot 2 — Prázdný");
        assert!(after_delete[0].occupied);
        assert!(after_delete[5].occupied);

        // 4. Corrupted slot file is reported gracefully without panicking and can be deleted.
        let corrupt_path = crate::binary_savegame::binary_slot_path(&dir, 0, 4).unwrap();
        fs::write(&corrupt_path, b"corrupt_bytes").unwrap();
        let with_corrupt = list_profile_save_slots(&dir, 0);
        assert!(!with_corrupt[4].occupied);
        assert_eq!(with_corrupt[4].display_label, "Slot 4 — Poškozený");
        assert!(delete_profile_save_slot(&dir, 0, 4).unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn m60a_validate_gameplay_restore_rejects_menu_and_fmv_scenes() {
        for bad in ["", "   ", "00menu", "00MENU_CZ", "menu", "fmv", "fmv konec"] {
            assert!(is_non_playable_scene(bad), "expected '{bad}' non-playable");
            let mut p = sample_profile(1);
            p.mission_name = bad.to_string();
            assert!(p.validate_gameplay_restore().is_err());
        }
        for playable in ["MISE01", "mise02a-taxi", "freeride", "EXTREME", "TUTORIAL"] {
            assert!(
                !is_non_playable_scene(playable),
                "expected '{playable}' playable"
            );
        }
        let mut free = sample_profile(1);
        free.mission_name = "freeride".to_string();
        assert!(free.validate_gameplay_restore().is_ok());
    }

    #[test]
    fn save_profile_typed_apis_report_exact_save_game_error_variants() {
        let dir = Path::new("saves");

        let slot_err = slot_path_typed(dir, 9).expect_err("out of bounds slot");
        assert!(matches!(
            slot_err,
            SaveGameError::InvalidSlotNumber { slot: 9, .. }
        ));
        assert!(slot_err.to_string().contains("invalid save slot 9"));

        let empty_err = parse_profile_typed("").expect_err("empty profile");
        assert!(matches!(empty_err, SaveGameError::Truncated(_)));
        assert!(empty_err.to_string().contains("empty save profile"));

        let magic_err = parse_profile_typed("BAD_HDR\nversion=1").expect_err("bad header");
        assert!(matches!(magic_err, SaveGameError::InvalidMagic(_)));
        assert!(magic_err.to_string().contains("invalid save header"));

        let ver_err =
            parse_profile_typed("LHR_SAVE_V1\nversion=99\n").expect_err("unsupported version");
        assert!(matches!(ver_err, SaveGameError::UnsupportedVersion(_)));
        assert!(ver_err.to_string().contains("unsupported save version 99"));

        let line_slot_err =
            parse_profile_typed("LHR_SAVE_V1\nversion=1\nslot=9\n").expect_err("bad slot line");
        assert!(matches!(
            line_slot_err,
            SaveGameError::InvalidSlotNumber { slot: 9, .. }
        ));
        assert!(line_slot_err.to_string().contains("invalid slot 9"));

        let prof_err = delete_profile_save_slot_typed(dir, 999, 0).expect_err("bad profile");
        assert!(matches!(
            prof_err,
            SaveGameError::InvalidProfileNumber {
                profile_num: 999,
                ..
            }
        ));
    }
}
