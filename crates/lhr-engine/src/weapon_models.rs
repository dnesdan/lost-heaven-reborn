#![forbid(unsafe_code)]

//! Authentic `tables/predmety.def` item table parser and equipped weapon visual state.
//!
//! Record layout matches `S_item_def` (`0xbc = 188` bytes/record) from
//! `mafia-re/game/g_material.h:221-251`, and Colt 1911 `"zaver1"` slide kickback
//! matches `mafia-re/game/actors/C_human.cpp:9949`.

use crate::frame_transform::FrameKey;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// Exact byte length of one `S_item_def` entry in `tables/predmety.def`.
pub const ITEM_DEF_RECORD_BYTES: usize = 0xbc;

/// Authentic `GAMEITEM_*` table indices from Mafia's `tables/predmety.def`.
pub const GAMEITEM_BASEBALL_BAT: usize = 4;
pub const GAMEITEM_MOLOTOV: usize = 5;
pub const GAMEITEM_COLT_1911: usize = 9;
pub const GAMEITEM_THOMPSON: usize = 10;
pub const GAMEITEM_SHOTGUN: usize = 11;
pub const GAMEITEM_GRENADE: usize = 15;

/// Child frame name for the Colt 1911 reciprocating slide.
pub const COLT_1911_SLIDE_FRAME_NAME: &str = "zaver1";

const NAME_OFFSET: usize = 0x00;
const NAME_LEN: usize = 0x20;
const FLAGS_OFFSET: usize = 0x20;
const MODEL_OFFSET: usize = 0x24;
const MODEL_LEN: usize = 0x28;
const KIND_OFFSET: usize = 0x5c;
const AMMO_MAX_OFFSET: usize = 0x60;
const SPARE_MAX_OFFSET: usize = 0x64;
const RANGE_OFFSET: usize = 0x74;
const POWER_OFFSET: usize = 0x78;

/// Parsed summary of a single `S_item_def` record from `tables/predmety.def`.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemDefSummary {
    pub id: usize,
    pub name: String,
    pub flags: u32,
    pub model_name: String,
    pub kind: i32,
    pub ammo_max: u32,
    pub spare_max: u32,
    pub range: f32,
    pub power: f32,
}

/// Non-owning observation of one load of a model. Close/Open keeps the root
/// key but replaces its children, including the muzzle and slide.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WeaponModelFrame {
    pub root: FrameReferenceId,
    pub epoch: u64,
    pub parent: Option<FrameReferenceId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WeaponBinding {
    pub actor: Option<ActorReferenceId>,
    pub carrier: FrameReferenceId,
    pub carrier_epoch: Option<u64>,
    pub primary: WeaponModelFrame,
    pub secondary: Option<WeaponModelFrame>,
    pub item: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EquippedModel {
    /// Only C_human::GameDone can release these model roots.
    Human(WeaponBinding),
    /// Standalone quick slots and hosts without a GameInit rig.
    Host(WeaponBinding),
}

/// Visual attachment and recoil-slide state for the currently equipped weapon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EquippedWeaponVisualState {
    pub items_loaded: bool,
    pub items: Vec<ItemDefSummary>,
    pub attached_slot: Option<usize>,
    /// Exact item, including weapons with no legacy hotkey.
    pub attached_item: Option<u16>,
    pub muzzle_frame: Option<FrameKey>,
    pub(crate) inventory_owner: Option<ActorReferenceId>,
    pub(crate) attachment: Option<EquippedModel>,
    pub weapon_model_frame: Option<FrameKey>,
    /// `"zaver1"` child frame on Colt 1911, kicks back `-0.04 m` on fire.
    pub slide_frame: Option<FrameKey>,
    pub slide_kick_ms: u32,
}

impl EquippedWeaponVisualState {
    /// Local Z translation offset (in meters) for the Colt 1911 `"zaver1"` slide
    /// kickback animation, matching `mafia-re/game/actors/C_human.cpp:9949`.
    pub fn slide_offset_z(&self) -> f32 {
        -0.04 * (self.slide_kick_ms as f32 / 120.0).clamp(0.0, 1.0)
    }
}

/// Parses every complete `0xbc`-byte `S_item_def` record from `tables/predmety.def`.
///
/// Any trailing incomplete bytes shorter than `ITEM_DEF_RECORD_BYTES` are ignored,
/// and non-finite floating-point fields (`NaN`, `+/-inf`) are guarded to `0.0`.
pub fn parse_predmety_def(bytes: &[u8]) -> Vec<ItemDefSummary> {
    bytes
        .as_chunks::<ITEM_DEF_RECORD_BYTES>()
        .0
        .iter()
        .enumerate()
        .map(|(id, record)| ItemDefSummary {
            id,
            name: read_c_string(&record[NAME_OFFSET..NAME_OFFSET + NAME_LEN]),
            flags: read_u32_le(&record[FLAGS_OFFSET..FLAGS_OFFSET + 4]),
            model_name: read_c_string(&record[MODEL_OFFSET..MODEL_OFFSET + MODEL_LEN]),
            kind: read_i32_le(&record[KIND_OFFSET..KIND_OFFSET + 4]),
            ammo_max: read_u32_le(&record[AMMO_MAX_OFFSET..AMMO_MAX_OFFSET + 4]),
            spare_max: read_u32_le(&record[SPARE_MAX_OFFSET..SPARE_MAX_OFFSET + 4]),
            range: read_finite_f32_le(&record[RANGE_OFFSET..RANGE_OFFSET + 4]),
            power: read_finite_f32_le(&record[POWER_OFFSET..POWER_OFFSET + 4]),
        })
        .collect()
}

/// Maps a 0-based quick-weapon slot index (`0..=5`, corresponding to hotkeys `1..=6`)
/// to its authentic `GAMEITEM_*` table ID.
pub fn weapon_slot_to_gameitem_id(slot: usize) -> usize {
    match slot {
        0 => GAMEITEM_COLT_1911,
        1 => GAMEITEM_THOMPSON,
        2 => GAMEITEM_SHOTGUN,
        3 => GAMEITEM_BASEBALL_BAT,
        4 => GAMEITEM_MOLOTOV,
        5 => GAMEITEM_GRENADE,
        _ => GAMEITEM_COLT_1911,
    }
}

/// Maps a 1-based hotkey weapon slot (`1..=6`) to its authentic `GAMEITEM_*` table ID.
pub fn weapon_slot_1_based_to_gameitem_id(slot_1_based: u8) -> usize {
    match slot_1_based {
        1 => GAMEITEM_COLT_1911,
        2 => GAMEITEM_THOMPSON,
        3 => GAMEITEM_SHOTGUN,
        4 => GAMEITEM_BASEBALL_BAT,
        5 => GAMEITEM_MOLOTOV,
        6 => GAMEITEM_GRENADE,
        _ => GAMEITEM_COLT_1911,
    }
}

/// Normalizes a raw `predmety.def` model path into a `"models/..."` `.4ds` asset path.
///
/// Trims whitespace and leading/trailing slashes/backslashes, normalizes `\` to `/`,
/// replaces a trailing `.i3d` / `.I3D` suffix with `.4ds`, and prefixes `"models/"`
/// when not already present (case-insensitive). Returns `None` if empty.
pub fn normalize_model_asset_path(raw_model: &str) -> Option<String> {
    let trimmed = raw_model
        .trim()
        .trim_matches(|c: char| c == '\\' || c == '/')
        .trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut normalized = trimmed.replace('\\', "/");

    if normalized.len() >= 4
        && normalized.is_char_boundary(normalized.len() - 4)
        && normalized[normalized.len() - 4..].eq_ignore_ascii_case(".i3d")
    {
        normalized.truncate(normalized.len() - 4);
        normalized.push_str(".4ds");
    }

    let has_models_prefix = normalized.len() >= 7
        && normalized.is_char_boundary(7)
        && normalized[..7].eq_ignore_ascii_case("models/");

    if has_models_prefix {
        Some(normalized)
    } else {
        Some(format!("models/{normalized}"))
    }
}

/// Builds the ordered list of candidate `.4ds` asset paths for a weapon slot.
///
/// The normalized `model_name` from `items[item_id]` is placed first when present,
/// followed by authentic fallback model filenames for that slot without duplicates.
pub fn resolve_weapon_model_candidates(items: &[ItemDefSummary], slot: usize) -> Vec<String> {
    let item_id = weapon_slot_to_gameitem_id(slot);
    let mut candidates = Vec::new();

    let item = items
        .get(item_id)
        .filter(|entry| entry.id == item_id)
        .or_else(|| items.iter().find(|entry| entry.id == item_id))
        .or_else(|| items.get(item_id));

    if let Some(entry) = item {
        if let Some(path) = normalize_model_asset_path(&entry.model_name) {
            push_unique_ascii_ci(&mut candidates, path);
        }
    }

    let fallbacks: &[&str] = match item_id {
        GAMEITEM_COLT_1911 => &["models/colt1911.4ds", "models/colt.4ds"],
        GAMEITEM_THOMPSON => &["models/thompson.4ds", "models/tommygun.4ds"],
        GAMEITEM_SHOTGUN => &["models/pumpa.4ds", "models/brokovnice.4ds"],
        GAMEITEM_BASEBALL_BAT => &["models/baseball.4ds", "models/palka.4ds"],
        GAMEITEM_MOLOTOV => &["models/2mol.4ds", "models/molotov.4ds"],
        GAMEITEM_GRENADE => &["models/2grenade.4ds", "models/granat.4ds"],
        _ => &["models/colt1911.4ds", "models/colt.4ds"],
    };

    for &fallback in fallbacks {
        push_unique_ascii_ci(&mut candidates, fallback.to_string());
    }

    candidates
}

fn push_unique_ascii_ci(list: &mut Vec<String>, candidate: String) {
    if !list
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&candidate))
    {
        list.push(candidate);
    }
}

fn read_c_string(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..len]).trim().to_string()
}

fn read_u32_le(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn read_i32_le(bytes: &[u8]) -> i32 {
    i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn read_finite_f32_le(bytes: &[u8]) -> f32 {
    let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_item_record(
        name: &[u8],
        flags: u32,
        model: &[u8],
        kind: i32,
        ammo_max: u32,
        spare_max: u32,
        range: f32,
        power: f32,
    ) -> [u8; ITEM_DEF_RECORD_BYTES] {
        let mut rec = [0u8; ITEM_DEF_RECORD_BYTES];
        let name_copy = name.len().min(NAME_LEN);
        rec[NAME_OFFSET..NAME_OFFSET + name_copy].copy_from_slice(&name[..name_copy]);
        rec[FLAGS_OFFSET..FLAGS_OFFSET + 4].copy_from_slice(&flags.to_le_bytes());
        let model_copy = model.len().min(MODEL_LEN);
        rec[MODEL_OFFSET..MODEL_OFFSET + model_copy].copy_from_slice(&model[..model_copy]);
        rec[KIND_OFFSET..KIND_OFFSET + 4].copy_from_slice(&kind.to_le_bytes());
        rec[AMMO_MAX_OFFSET..AMMO_MAX_OFFSET + 4].copy_from_slice(&ammo_max.to_le_bytes());
        rec[SPARE_MAX_OFFSET..SPARE_MAX_OFFSET + 4].copy_from_slice(&spare_max.to_le_bytes());
        rec[RANGE_OFFSET..RANGE_OFFSET + 4].copy_from_slice(&range.to_le_bytes());
        rec[POWER_OFFSET..POWER_OFFSET + 4].copy_from_slice(&power.to_le_bytes());
        rec
    }

    #[test]
    fn parse_predmety_def_reads_exact_record_offsets() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&encode_item_record(
            b"Baseball bat\0ignored",
            0x0000_0011,
            b"baseball.i3d\0garbage",
            -2,
            0,
            0,
            2.5,
            35.0,
        ));
        bytes.extend_from_slice(&encode_item_record(
            b"Colt 1911",
            0x0000_0007,
            b"colt1911.I3D",
            1,
            7,
            49,
            120.5,
            42.25,
        ));

        let items = parse_predmety_def(&bytes);
        assert_eq!(items.len(), 2);

        assert_eq!(
            items[0],
            ItemDefSummary {
                id: 0,
                name: "Baseball bat".to_string(),
                flags: 0x0000_0011,
                model_name: "baseball.i3d".to_string(),
                kind: -2,
                ammo_max: 0,
                spare_max: 0,
                range: 2.5,
                power: 35.0,
            }
        );

        assert_eq!(
            items[1],
            ItemDefSummary {
                id: 1,
                name: "Colt 1911".to_string(),
                flags: 0x0000_0007,
                model_name: "colt1911.I3D".to_string(),
                kind: 1,
                ammo_max: 7,
                spare_max: 49,
                range: 120.5,
                power: 42.25,
            }
        );
    }

    #[test]
    fn parse_predmety_def_handles_truncated_and_malformed_inputs_safely() {
        assert!(parse_predmety_def(&[]).is_empty());
        assert!(parse_predmety_def(&[0xAA; ITEM_DEF_RECORD_BYTES - 1]).is_empty());

        // Full record with non-UTF8 bytes, missing NUL terminators, NaN and +/-inf floats,
        // followed by a truncated partial record.
        let mut full_name = [b'A'; NAME_LEN];
        full_name[0] = 0xFF;
        let mut full_model = [b'm'; MODEL_LEN];
        full_model[1] = 0xFE;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&encode_item_record(
            &full_name,
            u32::MAX,
            &full_model,
            i32::MIN,
            10,
            20,
            f32::NAN,
            f32::INFINITY,
        ));
        bytes.extend_from_slice(&encode_item_record(
            b"NegInf",
            0,
            b"x.i3d",
            0,
            0,
            0,
            f32::NEG_INFINITY,
            -f32::NAN,
        ));
        bytes.extend_from_slice(&[0x55; 73]);

        let items = parse_predmety_def(&bytes);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, 0);
        assert_eq!(items[0].flags, u32::MAX);
        assert_eq!(items[0].kind, i32::MIN);
        assert_eq!(items[0].range, 0.0);
        assert_eq!(items[0].power, 0.0);
        assert!(!items[0].name.is_empty());
        assert!(!items[0].model_name.is_empty());

        assert_eq!(items[1].id, 1);
        assert_eq!(items[1].name, "NegInf");
        assert_eq!(items[1].range, 0.0);
        assert_eq!(items[1].power, 0.0);
    }

    #[test]
    fn weapon_slot_mapping_matches_authentic_gameitem_ids() {
        assert_eq!(weapon_slot_to_gameitem_id(0), GAMEITEM_COLT_1911);
        assert_eq!(weapon_slot_to_gameitem_id(1), GAMEITEM_THOMPSON);
        assert_eq!(weapon_slot_to_gameitem_id(2), GAMEITEM_SHOTGUN);
        assert_eq!(weapon_slot_to_gameitem_id(3), GAMEITEM_BASEBALL_BAT);
        assert_eq!(weapon_slot_to_gameitem_id(4), GAMEITEM_MOLOTOV);
        assert_eq!(weapon_slot_to_gameitem_id(5), GAMEITEM_GRENADE);
        assert_eq!(weapon_slot_to_gameitem_id(6), GAMEITEM_COLT_1911);
        assert_eq!(weapon_slot_to_gameitem_id(99), GAMEITEM_COLT_1911);

        assert_eq!(weapon_slot_1_based_to_gameitem_id(1), GAMEITEM_COLT_1911);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(2), GAMEITEM_THOMPSON);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(3), GAMEITEM_SHOTGUN);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(4), GAMEITEM_BASEBALL_BAT);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(5), GAMEITEM_MOLOTOV);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(6), GAMEITEM_GRENADE);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(0), GAMEITEM_COLT_1911);
        assert_eq!(weapon_slot_1_based_to_gameitem_id(7), GAMEITEM_COLT_1911);
    }

    #[test]
    fn normalize_model_asset_path_handles_suffixes_prefixes_and_empty() {
        assert_eq!(normalize_model_asset_path(""), None);
        assert_eq!(normalize_model_asset_path("   \t\r\n  "), None);
        assert_eq!(normalize_model_asset_path("\\\\\\"), None);
        assert_eq!(normalize_model_asset_path("  \\ /  "), None);

        assert_eq!(
            normalize_model_asset_path("colt1911.i3d"),
            Some("models/colt1911.4ds".to_string())
        );
        assert_eq!(
            normalize_model_asset_path("  \\colt1911.I3D\\  "),
            Some("models/colt1911.4ds".to_string())
        );
        assert_eq!(
            normalize_model_asset_path("models\\thompson.i3d"),
            Some("models/thompson.4ds".to_string())
        );
        assert_eq!(
            normalize_model_asset_path("MODELS/Pumpa.I3D"),
            Some("MODELS/Pumpa.4ds".to_string())
        );
        assert_eq!(
            normalize_model_asset_path("models/baseball.4ds"),
            Some("models/baseball.4ds".to_string())
        );
        assert_eq!(
            normalize_model_asset_path("weapons\\colt.4ds"),
            Some("models/weapons/colt.4ds".to_string())
        );
    }

    #[test]
    fn resolve_weapon_model_candidates_prioritizes_table_and_deduplicates_fallbacks() {
        let mut table = Vec::new();
        for id in 0..=GAMEITEM_SHOTGUN {
            let model = match id {
                GAMEITEM_BASEBALL_BAT => "palka_custom.i3d",
                GAMEITEM_COLT_1911 => "colt1911.I3D",
                GAMEITEM_THOMPSON => "models\\tommy_1928.i3d",
                GAMEITEM_SHOTGUN => "   ",
                _ => "",
            };
            table.push(ItemDefSummary {
                id,
                name: format!("item_{id}"),
                flags: 0,
                model_name: model.to_string(),
                kind: 0,
                ammo_max: 0,
                spare_max: 0,
                range: 0.0,
                power: 0.0,
            });
        }

        // Slot 0: table matches first fallback -> deduplicated, preserves order.
        assert_eq!(
            resolve_weapon_model_candidates(&table, 0),
            vec![
                "models/colt1911.4ds".to_string(),
                "models/colt.4ds".to_string(),
            ]
        );

        // Slot 1: custom table entry first, then authentic fallbacks.
        assert_eq!(
            resolve_weapon_model_candidates(&table, 1),
            vec![
                "models/tommy_1928.4ds".to_string(),
                "models/thompson.4ds".to_string(),
                "models/tommygun.4ds".to_string(),
            ]
        );

        // Slot 2: whitespace-only table entry ignored -> falls back cleanly.
        assert_eq!(
            resolve_weapon_model_candidates(&table, 2),
            vec![
                "models/pumpa.4ds".to_string(),
                "models/brokovnice.4ds".to_string(),
            ]
        );

        // Slot 3: custom bat model first, then bat fallbacks.
        assert_eq!(
            resolve_weapon_model_candidates(&table, 3),
            vec![
                "models/palka_custom.4ds".to_string(),
                "models/baseball.4ds".to_string(),
                "models/palka.4ds".to_string(),
            ]
        );

        // Empty table falls back cleanly for Molotov (slot 4 / key 5) and Frag Grenade (slot 5 / key 6).
        assert_eq!(
            resolve_weapon_model_candidates(&[], 4),
            vec![
                "models/2mol.4ds".to_string(),
                "models/molotov.4ds".to_string(),
            ]
        );
        assert_eq!(
            resolve_weapon_model_candidates(&[], 5),
            vec![
                "models/2grenade.4ds".to_string(),
                "models/granat.4ds".to_string(),
            ]
        );

        // Table entries for GAMEITEM_MOLOTOV (5) and GAMEITEM_GRENADE (15) resolve with deduplication.
        let mut throwable_table = Vec::new();
        for id in 0..=GAMEITEM_GRENADE {
            let model = match id {
                GAMEITEM_MOLOTOV => "2mol.i3d",
                GAMEITEM_GRENADE => "models\\2grenade.I3D",
                _ => "",
            };
            throwable_table.push(ItemDefSummary {
                id,
                name: format!("item_{id}"),
                flags: 0,
                model_name: model.to_string(),
                kind: 4,
                ammo_max: 1,
                spare_max: 4,
                range: 15.0,
                power: 50.0,
            });
        }
        assert_eq!(
            resolve_weapon_model_candidates(&throwable_table, 4),
            vec![
                "models/2mol.4ds".to_string(),
                "models/molotov.4ds".to_string(),
            ]
        );
        assert_eq!(
            resolve_weapon_model_candidates(&throwable_table, 5),
            vec![
                "models/2grenade.4ds".to_string(),
                "models/granat.4ds".to_string(),
            ]
        );

        // Empty table falls back cleanly for every slot including out-of-range.
        assert_eq!(
            resolve_weapon_model_candidates(&[], 0),
            vec![
                "models/colt1911.4ds".to_string(),
                "models/colt.4ds".to_string(),
            ]
        );
        assert_eq!(
            resolve_weapon_model_candidates(&[], 7),
            vec![
                "models/colt1911.4ds".to_string(),
                "models/colt.4ds".to_string(),
            ]
        );
    }

    #[test]
    fn equipped_weapon_visual_state_default_and_slide_offset_z() {
        let mut state = EquippedWeaponVisualState::default();
        assert!(!state.items_loaded);
        assert!(state.items.is_empty());
        assert_eq!(state.attached_slot, None);
        assert_eq!(state.weapon_model_frame, None);
        assert_eq!(state.slide_frame, None);
        assert_eq!(state.slide_kick_ms, 0);
        assert_eq!(state.slide_offset_z(), 0.0);

        state.attached_slot = Some(0);
        state.weapon_model_frame = Some(FrameKey(10));
        state.slide_frame = Some(FrameKey(11));

        state.slide_kick_ms = 60;
        assert!((state.slide_offset_z() - (-0.02)).abs() < 1e-6);

        state.slide_kick_ms = 120;
        assert!((state.slide_offset_z() - (-0.04)).abs() < 1e-6);

        // Values above 120 ms clamp cleanly at -0.04 m.
        state.slide_kick_ms = 500;
        assert!((state.slide_offset_z() - (-0.04)).abs() < 1e-6);
    }
}
