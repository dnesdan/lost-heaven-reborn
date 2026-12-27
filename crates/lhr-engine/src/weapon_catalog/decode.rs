//! Narrow adapter for S_item_def fields absent from GameItemDef. All floats
//! retain the file's binary32 values. Invalid input is reported, never clamped.

use super::{
    human, inventory, FireActionStep, ItemDef, WeaponCatalog, WeaponCatalogError, WeaponDefinition,
    WeaponKind,
};
use crate::game_definition_tables::{
    DefinitionKind, GameDefinitionTables, GameItemDef, ITEM_DEFINITION_STRIDE,
};
use crate::weapon_models::normalize_model_asset_path;

const WEAPON_FLAGS: u32 = inventory::ITEMF_WEAPON | inventory::ITEMF_MELEE;

pub(super) fn catalog(tables: &GameDefinitionTables) -> Result<WeaponCatalog, WeaponCatalogError> {
    use WeaponCatalogError::{Item, Table};
    if tables.interrupted() || tables.pending_file().is_some() {
        return Err(Table("incomplete definition table load"));
    }
    let bytes = tables
        .table(DefinitionKind::Items)
        .ok_or(Table("missing definitions"))?;
    let (records, tail) = bytes.as_chunks::<ITEM_DEFINITION_STRIDE>();
    // LoadMaterialsFromBin publishes a floor count. A host catalogue also
    // checks the tail so it cannot silently drop a partially written weapon.
    if !tail.is_empty() || records.len() != tables.item_count() {
        return Err(Table("incomplete records or mismatched count"));
    }
    if records.is_empty() {
        return Err(Table("missing empty hands"));
    }
    if records.len() > usize::from(u16::MAX) + 1 {
        return Err(Table("item IDs exceed the inventory's u16 domain"));
    }
    let mut inventory = Vec::with_capacity(records.len());
    let mut entries = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let item_id = index as u16;
        let source = tables
            .item_def(index)
            .ok_or(Table("unavailable item record"))?;
        inventory.push(ItemDef::from(&source));
        // G_Inventory::Insert (mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:1692-1700).
        // Ordinary props can have models and even magazine flags.
        if item_id == inventory::GAMEITEM_SPECIAL_ACTION
            || (item_id != inventory::GAMEITEM_NONE && source.flags & WEAPON_FLAGS == 0)
        {
            continue;
        }
        entries.push(
            definition(tables, item_id, source, record)
                .map_err(|reason| Item { item_id, reason })?,
        );
    }
    Ok(WeaponCatalog { entries, inventory })
}

fn classify(item_id: u16, item: &GameItemDef) -> Result<WeaponKind, &'static str> {
    use WeaponKind::*;
    if item.flags & inventory::ITEMF_NOT_IN_HAND != 0 {
        return Err("weapon cannot be held");
    }
    let flags = item.flags & WEAPON_FLAGS;
    if item_id == inventory::GAMEITEM_NONE {
        return if flags == 0 && item.kind == 0 {
            Ok(Fists)
        } else {
            Err("invalid empty hands")
        };
    }
    match (flags, u32::try_from(item.kind).ok()) {
        (inventory::ITEMF_WEAPON, Some(human::WEAPON_KIND_PISTOL)) => Ok(Pistol),
        (inventory::ITEMF_WEAPON, Some(human::WEAPON_KIND_RIFLE)) => Ok(Rifle),
        (inventory::ITEMF_WEAPON, Some(human::WEAPON_KIND_SMG)) => Ok(Smg),
        (inventory::ITEMF_WEAPON, Some(human::WEAPON_KIND_THROWN)) => Ok(Thrown),
        (inventory::ITEMF_MELEE, Some(human::WEAPON_KIND_KNUCKLEDUSTER)) => Ok(Knuckleduster),
        (inventory::ITEMF_MELEE, Some(human::WEAPON_KIND_KNIFE)) => Ok(Knife),
        (inventory::ITEMF_MELEE, Some(human::WEAPON_KIND_BAT)) => Ok(Bat),
        _ => Err("unknown or conflicting weapon kind and flags"),
    }
}

fn model_path(model: &str) -> Result<String, &'static str> {
    let model = model.trim();
    if model.starts_with(['/', '\\']) || model.contains(':') || model.chars().any(char::is_control)
    {
        return Err("invalid model path");
    }
    let path = normalize_model_asset_path(model).ok_or("missing weapon model")?;
    if path.split('/').any(|part| matches!(part, "" | "." | ".."))
        || !path
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.ends_with('/') && ext.eq_ignore_ascii_case("4ds"))
    {
        return Err("invalid model path");
    }
    Ok(path)
}

// mafia-re 2a0d9f5 game/g_material.h:179-249, corroborated against the
// installed PC table. Do_Reload reads a word for time, not the padding
// after it (game/actors/C_human.cpp:7565-7591).
fn definition(
    tables: &GameDefinitionTables,
    item_id: u16,
    item: GameItemDef,
    record: &[u8; ITEM_DEFINITION_STRIDE],
) -> Result<WeaponDefinition, &'static str> {
    let kind = classify(item_id, &item)?;
    let name_bytes = record[..0x20].split(|&b| b == 0).next().unwrap();
    let name = lhr_assets::decode_windows1250(name_bytes).map_err(|_| "invalid item name")?;
    let model = lhr_assets::decode_windows1250(&item.model).map_err(|_| "invalid model name")?;
    let model_path = if kind == WeaponKind::Fists && model.is_empty() {
        None
    } else {
        Some(model_path(&model)?)
    };
    let bytes = |at: usize| record[at..at + 4].try_into().unwrap();
    let float = |at| f32::from_le_bytes(bytes(at));
    let min_range = float(0x6c);
    let recoil = float(0x84);
    let accuracy = float(0x88);
    if !recoil.is_finite() || recoil < 0.0 || !(0.0..=1.0).contains(&accuracy) {
        return Err("invalid recoil or accuracy");
    }
    if i32::try_from(item.spare_max).is_err() || i32::try_from(item.ammo_max).is_err() {
        return Err("ammunition limit exceeds the inventory count domain");
    }
    let mut fire_steps = Vec::new();
    let (best_range, range, power, cycle_ms, reload_ms) = match kind {
        WeaponKind::Pistol | WeaponKind::Rifle | WeaponKind::Smg => {
            // Share the script FIRE projection's action validation and timing.
            let gun = tables
                .item_ballistics(usize::from(item_id))
                .ok_or("invalid firearm ballistics or fire sequence")?;
            for step in record[0x8c..].as_chunks::<8>().0 {
                let action = i32::from_le_bytes(step[..4].try_into().unwrap());
                let time_ms = i32::from(u16::from_le_bytes([step[4], step[5]]));
                fire_steps.push(FireActionStep { action, time_ms });
                if action == human::FIRE_ACTION_END {
                    break;
                }
            }
            // The cursor scan takes the first reload. Do not silently use the
            // aggregate's last time when an ambiguous sequence is supplied.
            if !matches!(gun.reload_ms, Some(1..))
                || fire_steps
                    .iter()
                    .filter(|s| s.action == human::FIRE_ACTION_RELOAD)
                    .count()
                    != 1
            {
                return Err("expected one timed reload");
            }
            (
                gun.best_range,
                gun.range,
                gun.power,
                gun.cycle_ms,
                gun.reload_ms,
            )
        }
        _ => (float(0x70), float(0x74), float(0x78), 0, None),
    };
    // C_entity::WeaponGetInfo, mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:13974-13987.
    if !range.is_finite()
        || !(0.0..=range).contains(&best_range)
        || !(0.0..=best_range).contains(&min_range)
        || !power.is_finite()
        || power < 0.0
    {
        return Err("invalid range or power");
    }
    let weapon = WeaponDefinition {
        item_id,
        name,
        model,
        model_path,
        kind,
        flags: item.flags,
        sound: item.sound,
        reload_sound: item.reload_sound,
        gun_anim: i32::from_le_bytes(bytes(0x4c)),
        fire_anim: i32::from_le_bytes(bytes(0x50)),
        ammo_max: item.ammo_max,
        spare_max: item.spare_max,
        min_range,
        best_range,
        range,
        power,
        recoil,
        accuracy,
        cycle_ms,
        reload_ms,
        fire_steps: fire_steps.into_boxed_slice(),
    };
    if kind == WeaponKind::Thrown && weapon.throwable_kind().is_none() {
        return Err("unknown throwable item");
    }
    Ok(weapon)
}
