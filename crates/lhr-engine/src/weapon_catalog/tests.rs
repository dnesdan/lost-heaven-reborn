use super::*;
use crate::game_definition_tables::{InstalledDefinitionSource, ITEM_DEFINITION_STRIDE};
use crate::inventory_system::{
    GameItem, ITEMF_BIG, ITEMF_CLOSE_RANGE, ITEMF_MAGAZINE, ITEMF_MELEE, ITEMF_NOT_IN_HAND,
    ITEMF_NO_MERGE, ITEMF_SCOPE, ITEMF_WEAPON,
};

type Record = [u8; ITEM_DEFINITION_STRIDE];
const EMPTY: Record = [0; ITEM_DEFINITION_STRIDE];

fn word(row: &mut Record, at: usize, value: u32) {
    row[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn item(flags: u32, kind: u32, model: &[u8]) -> Record {
    let mut row = EMPTY;
    row[..5].copy_from_slice(b"Tool\x9a");
    word(&mut row, 0x20, flags);
    row[0x24..0x24 + model.len()].copy_from_slice(model);
    word(&mut row, 0x5c, kind);
    word(&mut row, 0x88, 1.0f32.to_bits());
    row
}

fn firearm(flags: u32) -> Record {
    let mut row = item(
        ITEMF_WEAPON | flags,
        human::WEAPON_KIND_SMG,
        b"Models\\Sample.I3D",
    );
    for (offset, value) in [
        (0x4c, 3),
        (0x50, 7),
        (0x54, 72),
        (0x58, 103),
        (0x60, 6),
        (0x64, 15),
        (0x6c, 2.5f32.to_bits()),
        (0x70, 9.0f32.to_bits()),
        (0x74, 65.0f32.to_bits()),
        (0x78, 4.5f32.to_bits()),
        (0x84, 0.125f32.to_bits()),
        (0x88, 0.75f32.to_bits()),
    ] {
        word(&mut row, offset, value);
    }
    // Include nonzero padding in the time dword and junk after the end.
    for (step, (action, time)) in [(0, 0), (2, 245), (4, 33), (1, 1150), (3, 0), (99, 500)]
        .into_iter()
        .enumerate()
    {
        word(&mut row, 0x8c + 8 * step, action);
        word(&mut row, 0x90 + 8 * step, 0xabcd_0000 | time);
    }
    row
}

fn catalog(rows: &[Record]) -> Result<WeaponCatalog, WeaponCatalogError> {
    WeaponCatalog::from_tables(&GameDefinitionTables::with_item_table_for_test(
        rows.concat(),
        rows.len(),
    ))
}

#[test]
fn original_indices_survive_props_sentinels_and_shared_models() {
    let mut rows = [EMPTY; 42];
    rows[1] = firearm(0);
    rows[2] = item(ITEMF_BIG | ITEMF_MAGAZINE, 0, b"prop.i3d");
    rows[4] = firearm(ITEMF_SCOPE | ITEMF_MAGAZINE);
    rows[41] = firearm(0);
    word(&mut rows[41], 0x54, 0);
    let catalog = catalog(&rows).unwrap();
    assert_eq!(catalog.inventory_defs().len(), rows.len());
    assert_eq!(
        catalog.inventory_defs()[2].flags,
        ITEMF_BIG | ITEMF_MAGAZINE
    );
    assert_eq!(
        catalog.weapons().map(|w| w.item_id).collect::<Vec<_>>(),
        [4, 41]
    );
    for id in [1, 2, 3, 42, u16::MAX] {
        assert!(catalog.get(id).is_none());
    }
    let hands = catalog.get(0).unwrap();
    assert_eq!(hands.kind, WeaponKind::Fists);
    assert!(hands.model_path.is_none() && hands.is_melee());
    let scoped = catalog.get(4).unwrap();
    let other = catalog.get(41).unwrap();
    assert_eq!(scoped.model_path.as_deref(), Some("Models/Sample.4ds"));
    assert_eq!(scoped.model_path, other.model_path);
    assert_eq!(scoped.model_spec().model, "Models\\Sample.I3D");
    assert_eq!(
        (scoped.sound, other.sound, other.reload_sound),
        (72, 0, 103)
    );
    assert_eq!(scoped.scope_fov(), Some(0.12));
    assert_eq!(other.scope_fov(), None);
    assert_eq!(scoped.name, "Tool\u{161}");
    let db = lhr_assets::TextDb {
        unknown: 0,
        entries: vec![lhr_assets::TextDbEntry {
            id: 0xce4 + 4,
            text: "Scoped tool".into(),
        }],
    };
    assert_eq!(scoped.inventory_text_id(), 0xdac + 4);
    assert_eq!(scoped.localized_name(Some(&db)), "Scoped tool");
    assert_eq!(other.localized_name(Some(&db)), other.name);
    assert_eq!(scoped.localized_name(None), scoped.name);
}

#[test]
fn firearm_preserves_order_width_and_existing_gameplay_projections() {
    let catalog = catalog(&[EMPTY, EMPTY, firearm(ITEMF_MAGAZINE)]).unwrap();
    let gun = catalog.get(2).unwrap();
    assert!(gun.is_firearm() && !gun.is_melee());
    assert_eq!((gun.ammo_max, gun.spare_max), (6, 15));
    assert_eq!((gun.gun_anim, gun.fire_anim), (3, 7));
    assert_eq!((gun.min_range, gun.best_range, gun.range), (2.5, 9.0, 65.0));
    assert_eq!((gun.power, gun.recoil, gun.accuracy), (4.5, 0.125, 0.75));
    assert_eq!((gun.cycle_ms, gun.reload_ms), (278, Some(1150)));
    assert_eq!(
        gun.fire_steps
            .iter()
            .map(|s| (s.action, s.time_ms))
            .collect::<Vec<_>>(),
        [(0, 0), (2, 245), (4, 33), (1, 1150), (3, 0)]
    );
    let shot = gun.shooting_def().unwrap();
    assert_eq!(
        (shot.flags, shot.fire_anim, shot.accuracy),
        (gun.flags, 7, 0.75)
    );
    assert_eq!(gun.reload_mode(), Some(ReloadMode::Replace));
    let mut inv = InventorySystem::new();
    assert!(inv.insert(&mut GameItem::new(2, 2, 9), false, catalog.inventory_defs()));
    assert_eq!(
        catalog.reload_plan(&inv, false, false, true),
        Some(ReloadFirePlan {
            step: 2,
            time: 33,
            shell_by_shell: false
        })
    );
    assert!(catalog.reload_plan(&inv, true, false, true).is_none());
    assert!(catalog.reload_plan(&inv, false, true, true).is_none());
    assert!(catalog.reload_plan(&inv, false, false, false).is_none());
    assert_eq!(*inv.right_hand(), GameItem::new(2, 2, 9));
    assert!(inv.nabij(catalog.inventory_defs()));
    assert_eq!(*inv.right_hand(), GameItem::new(2, 6, 3));
    inv.right_hand_mut().ammo_spare = 0;
    assert!(catalog.reload_plan(&inv, false, false, true).is_none());
}

#[test]
fn all_six_steps_accept_unsigned_word_times_without_cycle_truncation() {
    let mut row = firearm(0);
    for (index, action) in [0, 2, 4, 0, 1, 3].into_iter().enumerate() {
        word(&mut row, 0x8c + 8 * index, action);
        word(&mut row, 0x90 + 8 * index, u32::MAX);
    }
    let catalog = catalog(&[EMPTY, EMPTY, row]).unwrap();
    let gun = catalog.get(2).unwrap();
    assert_eq!(gun.fire_steps.len(), FIRE_STEP_COUNT);
    assert_eq!(gun.cycle_ms, 4 * 65_535);
    assert_eq!(gun.reload_ms, Some(65_535));
    let mut inv = InventorySystem::new();
    *inv.right_hand_mut() = GameItem::new(2, 0, 1);
    assert_eq!(
        catalog.reload_plan(&inv, false, false, true).unwrap().time,
        65_535
    );
}

#[test]
fn single_round_gate_uses_current_item_identity_and_room() {
    let mut rows = [EMPTY; 35];
    rows[11] = firearm(ITEMF_CLOSE_RANGE);
    rows[34] = rows[11];
    let catalog = catalog(&rows).unwrap();
    assert_eq!(
        catalog.get(11).unwrap().reload_mode(),
        Some(ReloadMode::SingleRound)
    );
    assert_eq!(
        catalog.get(34).unwrap().reload_mode(),
        Some(ReloadMode::TopUp)
    );
    let mut inv = InventorySystem::new();
    *inv.right_hand_mut() = GameItem::new(11, 5, 8);
    assert!(
        catalog
            .reload_plan(&inv, false, false, true)
            .unwrap()
            .shell_by_shell
    );
    assert!(inv.nabij_jeden(catalog.inventory_defs()));
    assert_eq!(*inv.right_hand(), GameItem::new(11, 6, 7));
    assert!(
        !catalog
            .reload_plan(&inv, false, false, true)
            .unwrap()
            .shell_by_shell
    );
    *inv.right_hand_mut() = GameItem::new(34, 3, 8);
    assert!(
        !catalog
            .reload_plan(&inv, false, false, true)
            .unwrap()
            .shell_by_shell
    );
    assert!(inv.nabij(catalog.inventory_defs()));
    assert_eq!(*inv.right_hand(), GameItem::new(34, 6, 5));
}

#[test]
fn melee_styles_and_distinct_throwables_need_no_firearm_steps() {
    let mut rows = [EMPTY; 16];
    rows[2] = item(ITEMF_MELEE, human::WEAPON_KIND_KNUCKLEDUSTER, b"test.4ds");
    rows[3] = item(ITEMF_MELEE, human::WEAPON_KIND_KNIFE, b"blade.4ds");
    rows[4] = item(ITEMF_MELEE, human::WEAPON_KIND_BAT, b"stick.4ds");
    rows[5] = item(
        ITEMF_WEAPON | ITEMF_NO_MERGE,
        human::WEAPON_KIND_THROWN,
        b"test.4ds",
    );
    rows[15] = rows[5];
    let catalog = catalog(&rows).unwrap();
    for weapon in catalog.weapons() {
        assert_eq!(weapon.reload_mode(), None);
        assert!(!weapon.shows_inventory_ammo());
        assert!(weapon.fire_steps.is_empty() && weapon.shooting_def().is_none());
        assert_eq!((weapon.cycle_ms, weapon.reload_ms), (0, None));
    }
    let boxing = catalog.get(2).unwrap().melee_style().unwrap();
    let blade = catalog.get(3).unwrap().melee_style().unwrap();
    let bat = catalog.get(4).unwrap().melee_style().unwrap();
    assert_eq!(catalog.get(0).unwrap().melee_style(), Some(boxing));
    assert!(boxing.continues_series(500, 3, human::HUMAN_ACTION_WALK));
    assert!(!boxing.continues_series(500, 3, human::HUMAN_ACTION_STAND));
    assert!(!blade.continues_series(500, 3, human::HUMAN_ACTION_WALK));
    assert!(!blade.starts_backswing(false, 201));
    assert!(!bat.starts_backswing(false, 200));
    assert!(bat.starts_backswing(false, 201));
    assert!(!bat.starts_backswing(true, 201));
    assert!(bat.continues_series(500, 1, human::HUMAN_ACTION_STAND));
    assert!(!bat.continues_series(501, 1, human::HUMAN_ACTION_STAND));
    assert_eq!(
        catalog.get(5).unwrap().throwable_kind(),
        Some(ThrowableKind::Molotov)
    );
    assert_eq!(
        catalog.get(15).unwrap().throwable_kind(),
        Some(ThrowableKind::FragGrenade)
    );
}

#[test]
fn malformed_tables_and_inconsistent_item_records_fail_explicitly() {
    assert!(WeaponCatalog::from_tables(&GameDefinitionTables::default()).is_err());
    assert!(catalog(&[]).is_err());
    for (bytes, count) in [
        (EMPTY.to_vec(), 2),
        (vec![0; ITEM_DEFINITION_STRIDE + 1], 1),
    ] {
        let tables = GameDefinitionTables::with_item_table_for_test(bytes, count);
        assert!(matches!(
            WeaponCatalog::from_tables(&tables),
            Err(WeaponCatalogError::Table(_))
        ));
    }
    assert!(matches!(
        catalog(&[firearm(0)]),
        Err(WeaponCatalogError::Item { item_id: 0, .. })
    ));
    let assert_invalid = |row| {
        let bad = catalog(&[EMPTY, EMPTY, row]);
        assert!(
            matches!(bad, Err(WeaponCatalogError::Item { item_id: 2, .. })),
            "{bad:?}"
        );
    };
    for model in [
        b"".as_slice(),
        b"../oops.I3D",
        b"C:\\oops.i3d",
        b"/root.4ds",
        b"bad.wav",
        b"a\\..\\b.4ds",
        b"\x81.4ds",
    ] {
        assert_invalid(item(ITEMF_MELEE, human::WEAPON_KIND_KNIFE, model));
    }
    for (offset, value) in [
        (0x20, ITEMF_MELEE | ITEMF_WEAPON),
        (0x20, ITEMF_NOT_IN_HAND | ITEMF_WEAPON),
        (0x5c, human::WEAPON_KIND_THROWN),
        (0x5c, human::WEAPON_KIND_KNIFE),
        (0x5c, u32::MAX),
        (0x60, 0),
        (0x60, u32::MAX),
        (0x64, u32::MAX),
        (0x6c, f32::NAN.to_bits()),
        (0x70, 100.0f32.to_bits()),
        (0x74, f32::INFINITY.to_bits()),
        (0x78, 0),
        (0x84, (-1.0f32).to_bits()),
        (0x88, f32::NAN.to_bits()),
        (0x88, 1.01f32.to_bits()),
        (0x8c, 99), // unsupported action before END
        (0x94, 1),  // two reloads
        (0xa4, 0),  // no reload
        (0xa8, 0),  // no reload time
    ] {
        let mut row = firearm(0);
        word(&mut row, offset, value);
        assert_invalid(row);
    }
    let mut unterminated = firearm(0);
    word(&mut unterminated, 0xac, 0);
    word(&mut unterminated, 0xb4, 0);
    assert_invalid(unterminated);
}

fn exercise_inventory(catalog: &WeaponCatalog, weapon: &WeaponDefinition) {
    let defs = catalog.inventory_defs();
    let mut inventory = InventorySystem::new();
    let capacity = i32::try_from(weapon.ammo_max).unwrap();
    let reserve = i32::try_from(weapon.spare_max).unwrap();
    let mut item = GameItem::new(weapon.item_id, capacity, reserve);
    assert!(inventory.insert(&mut item, false, defs));
    assert_eq!(catalog.get(inventory.right_hand().id), Some(weapon));
    assert_eq!(inventory.vystrel(), weapon.is_firearm());
    let plan = catalog.reload_plan(&inventory, false, false, true);
    if !weapon.is_firearm() {
        assert!(plan.is_none());
        assert_eq!(*inventory.right_hand(), GameItem::new(weapon.item_id, 0, 0));
        return;
    }
    assert_eq!(inventory.right_hand().ammo_loaded, capacity - 1);
    assert_eq!(plan.unwrap().shell_by_shell, weapon.item_id == 11);
    let spent = match weapon.reload_mode().unwrap() {
        ReloadMode::SingleRound => {
            assert!(inventory.nabij_jeden(defs));
            1
        }
        mode => {
            assert!(inventory.nabij(defs));
            if mode == ReloadMode::Replace {
                capacity
            } else {
                1
            }
        }
    };
    assert_eq!(
        *inventory.right_hand(),
        GameItem::new(weapon.item_id, capacity, reserve - spent)
    );
}

#[test]
#[ignore = "requires LHR_GAME_ROOT pointing to an original PC installation"]
fn installed_pc_weapons_and_models() {
    let root = std::env::var_os("LHR_GAME_ROOT").expect("set LHR_GAME_ROOT");
    let assets = lhr_assets::Installation::open(root).unwrap();
    let mut tables = GameDefinitionTables::default();
    assert!(InstalledDefinitionSource::default()
        .load(&assets, &mut tables)
        .unwrap());
    let catalog = WeaponCatalog::from_tables(&tables).unwrap();
    assert_eq!(catalog.inventory_defs().len(), 35);
    assert_eq!(catalog.get(0).unwrap().kind, WeaponKind::Fists);
    assert_eq!(
        catalog.weapons().map(|w| w.item_id).collect::<Vec<_>>(),
        [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20, 25, 28, 29, 31, 33, 34]
    );
    assert_eq!(catalog.weapons().filter(|w| w.is_melee()).count(), 8);
    assert_eq!(catalog.weapons().filter(|w| w.is_firearm()).count(), 11);
    assert_eq!(
        catalog
            .weapons()
            .filter(|w| w.throwable_kind().is_some())
            .count(),
        2
    );
    for weapon in catalog.weapons() {
        exercise_inventory(&catalog, weapon);
        assert_eq!(weapon.has_scope(), weapon.item_id == 14);
        assert_eq!(weapon.shell_by_shell(), weapon.item_id == 11);
        assert_eq!(
            weapon.is_close_range(),
            matches!(weapon.item_id, 11 | 12 | 34)
        );
        assert_eq!(weapon.shows_inventory_ammo(), weapon.is_firearm());
        if weapon.is_firearm() {
            assert!(weapon.cycle_ms > 0 && weapon.reload_ms.is_some());
            assert!(weapon.ammo_max > 0 && weapon.spare_max > 0);
            assert_eq!(
                weapon.fire_steps.last().unwrap().action,
                human::FIRE_ACTION_END
            );
        } else {
            assert_eq!((weapon.ammo_max, weapon.spare_max), (0, 0));
            assert_eq!(weapon.reload_ms, None);
        }
    }
    for (base, silent) in [(10, 33), (11, 34)] {
        let (base, silent) = (catalog.get(base).unwrap(), catalog.get(silent).unwrap());
        assert_eq!(base.model_path, silent.model_path);
        assert_ne!(base.sound, 0);
        assert_eq!((silent.sound, silent.reload_sound), (0, 0));
    }
    let pistol = catalog.get(9).unwrap();
    assert_eq!((pistol.ammo_max, pistol.spare_max), (7, 35));
    assert_eq!((pistol.cycle_ms, pistol.reload_ms), (350, Some(3000)));
    assert_eq!(catalog.get(11).unwrap().reload_ms, Some(400));
    assert_eq!(catalog.get(14).unwrap().scope_fov(), Some(0.12));
    let texts = crate::session_hud_overlay::load_localized_text_db(&assets).unwrap();
    let sword = catalog.get(31).unwrap();
    assert_ne!(sword.localized_name(Some(&texts)), sword.name);
    catalog.validate_models(&assets).unwrap();

    // An existing 4DS with geometry can still have the wrong strike anchors.
    let wrong = item(
        ITEMF_MELEE,
        human::WEAPON_KIND_KNIFE,
        pistol.model.as_bytes(),
    );
    let mismatched = self::catalog(&[EMPTY, EMPTY, wrong]).unwrap();
    assert!(matches!(
        mismatched.validate_models(&assets),
        Err(WeaponCatalogError::Model { item_id: 2, reason, .. }) if reason == "missing strike dummy"
    ));
}
