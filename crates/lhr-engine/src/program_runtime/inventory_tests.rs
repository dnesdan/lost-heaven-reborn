//! Exercise the real compiler, register banks and C_program::Process.
use super::*;
use crate::inventory_system::{
    GameItem, ItemDef, ITEMF_MELEE, ITEMF_NOT_IN_HAND, ITEMF_NO_MERGE, ITEMF_WEAPON,
    TEXT_WEAPON_NO_SPACE,
};
use RuntimeReferenceSlot::{Empty, Reference, Uninitialized};

fn compile(
    memory: &mut Memory,
    source: &[u8],
    actors: &[RuntimeReferenceSlot<ActorReferenceId>],
    floats: &[f32],
) -> CProgram {
    let mut p = program(source, memory);
    if let Some(Reference(owner)) = actors.first() {
        p.set_owner(Some(*owner)).unwrap();
    }
    let progress = p.init_fresh_runtime(memory).unwrap();
    assert_eq!(progress.errors, 0, "{}", String::from_utf8_lossy(source));
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = actors.len() as u32;
    fields.actors = Some(actors.to_vec().into_boxed_slice());
    fields.float_count = floats.len() as u32;
    fields.floats = Some(floats.to_vec().into_boxed_slice());
    p
}

fn step(p: &mut CProgram, memory: &mut Memory) -> Result<(), RuntimeError> {
    p.call_owned_process(16, &mut DispatchBudget::new(64).unwrap(), memory)
}

fn domain_error(detail: &'static str) -> RuntimeError {
    RuntimeError::Scheduler(format!("Backend({:?})", RuntimeError::Domain(detail)))
}

#[test]
fn inventory_opcodes_reject_partial_or_extra_arguments() {
    for source in [
        "human_addweapon 0,7,5",
        "human_canaddweapon 0,7",
        "human_isweapon 0,1",
        "human_isweapon 0,1,7,0",
        "human_delweapon 0",
        "human_activateweapon 0,1,2",
        "human_anyweaponinhand 0",
        "human_anyweaponininventory 0",
        "human_getiteminrhand 0",
        "human_set8slot 0",
        "human_holster 0,1",
        "inventory_clear 0,1",
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (0, 1), "{source}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn inventory_only_narrows_item_records_and_projects_weapon_flags() {
    let mut memory = Memory::default();
    let actor = ActorReferenceId::from_existing(13);
    memory.entity_world.add_inventory(actor, 9);
    memory.entity_world.item_defs[5].flags = ITEMF_MELEE;
    memory.entity_world.item_defs[6].flags = ITEMF_NOT_IN_HAND;
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_addweapon 0,5,0,0\nhuman_addweapon 0,6,0,0\n\
          human_anyweaponininventory 0,0\nhuman_isweapon 0,1,6\n\
          human_addweapon 0,65545,-2,100\nhuman_anyweaponinhand 0,2\n\
          human_anyweaponininventory 0,3\nhuman_isweapon 0,4,65545\n\
          human_canaddweapon 0,65545,5\nhuman_activateweapon 0,65545\n\
          human_getiteminrhand 0,6\nhuman_activateweapon 0,9\n\
          human_getiteminrhand 0,7\nhuman_isweapon 0,8,0\ncommandblock 0\n\
          commandblock 1\nhuman_delweapon 0,65545\nhuman_isweapon 0,1,9\n\
          human_getiteminrhand 0,7\ncommandblock 0",
        &[Reference(actor)],
        &[42.0; 9],
    );
    step(&mut p, &mut memory).unwrap();
    let r = p.runtime().unwrap();
    assert_eq!(
        r.fields.floats.as_deref().unwrap(),
        &[0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 5.0, 9.0, 1.0]
    );
    let inventory = &memory.entity_world.inventories[&actor];
    assert_eq!(inventory.right_hand(), &GameItem::new(9, -2, 100));
    assert_eq!(inventory.pockets()[0].id, 5);
    assert_eq!(inventory.items(), &[GameItem::new(6, 0, 0)]);
    step(&mut p, &mut memory).unwrap();
    let floats = p.runtime().unwrap().fields.floats.as_deref().unwrap();
    assert_eq!((floats[1], floats[7]), (0.0, 0.0));
    assert_eq!(memory.entity_world.inventories[&actor].get_ammo(), (0, 0));
    p.discard_runtime_host().unwrap();
}

#[test]
fn inventory_guards_preserve_destination_and_never_redirect_to_owner() {
    let mut memory = Memory::default();
    let actor = ActorReferenceId::from_existing(17);
    let other = ActorReferenceId::from_existing(18);
    memory.entity_world.add_inventory(actor, 7);
    memory.entity_world.non_humans.insert(other);
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_addweapon -1,7,7,14\nhuman_addweapon 1,7,7,14\n\
          human_addweapon 2,7,7,14\nhuman_addweapon 3,7,7,14\n\
          human_set8slot 3,0\nhuman_anyweaponinhand 1,0\nhuman_anyweaponininventory 2,1\n\
          human_canaddweapon 3,7,2\nhuman_getiteminrhand -1,3\nhuman_isweapon 2,4,7\n\
          human_isweapon 0,5,7\nhuman_canaddweapon 0,7,-1\ncommandblock 0",
        &[Reference(actor), Empty, Reference(other), Reference(actor)],
        &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
    );
    let fields = &mut p.runtime.as_mut().unwrap().fields;
    fields.actor_count = 3;
    fields.float_count = 5;
    step(&mut p, &mut memory).unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_deref().unwrap(),
        &[1.0, 2.0, 3.0, 4.0, 0.0, 6.0]
    );
    let inventory = &memory.entity_world.inventories[&actor];
    assert_eq!(inventory.right_hand().id, 0);
    assert!(inventory.can_have_big_weapon());
    p.discard_runtime_host().unwrap();
}

#[test]
fn inventory_stale_actor_and_incomplete_banks_preserve_error_prefix() {
    let actor = ActorReferenceId::from_existing(27);
    let stale = ActorReferenceId::from_existing(28);
    let mut memory = Memory::default();
    memory.entity_world.add_inventory(actor, 9);
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_addweapon 0,9,5,20\nhuman_isweapon 1,0,9\ninventory_clear 0\ncommandblock 0",
        &[Reference(actor), Reference(stale)],
        &[11.0],
    );
    assert_eq!(
        step(&mut p, &mut memory),
        Err(RuntimeError::Lookup(LookupError::StaleActor(stale)))
    );
    let runtime = p.runtime().unwrap();
    assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
    assert_eq!(runtime.fields.program_counter(), 2);
    assert_eq!(runtime.fields.floats.as_deref().unwrap(), &[0.0]);
    assert_eq!(
        memory.entity_world.inventories[&actor].right_hand(),
        &GameItem::new(9, 5, 20)
    );
    p.discard_runtime_host().unwrap();

    let mut p = compile(
        &mut memory,
        b"human_getiteminrhand 0,0",
        &[Reference(actor)],
        &[],
    );
    p.runtime.as_mut().unwrap().fields.float_count = 1;
    assert_eq!(
        step(&mut p, &mut memory),
        Err(domain_error("inventory float register unavailable"))
    );
    p.discard_runtime_host().unwrap();

    let mut p = compile(&mut memory, b"human_delweapon 0,9", &[Uninitialized], &[]);
    assert_eq!(
        step(&mut p, &mut memory),
        Err(domain_error("inventory actor register uninitialized"))
    );
    assert_eq!(memory.entity_world.inventories[&actor].right_hand().id, 9);
    p.discard_runtime_host().unwrap();
}

#[test]
fn inventory_holster_reaches_carry_boundary_before_stowing_the_hand() {
    let actor = ActorReferenceId::from_existing(31);
    let mut memory = Memory::default();
    memory.entity_world.add_inventory(actor, 9);
    memory.entity_world.carrying.insert(actor);
    let hand = GameItem::new(9, 3, 5);
    memory
        .entity_world
        .inventories
        .get_mut(&actor)
        .unwrap()
        .set_right_hand(hand);
    memory.entity_world.item_defs.clear();
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_holster 0\ninventory_clear 0\ncommandblock 0",
        &[Reference(actor)],
        &[],
    );
    assert_eq!(
        step(&mut p, &mut memory),
        Err(domain_error("holster carry drop owner unavailable"))
    );
    assert_eq!(p.runtime().unwrap().fields.program_counter(), 1);
    let inventory = &memory.entity_world.inventories[&actor];
    assert_eq!(inventory.right_hand(), &hand);
    assert!(inventory.pockets().iter().all(|slot| slot.id == 0));
    assert!(inventory.pending_script_drops().is_empty());
    p.discard_runtime_host().unwrap();
}

#[test]
fn inventory_id_only_operations_and_invalid_destinations_do_not_require_definitions() {
    let actor = ActorReferenceId::from_existing(32);
    let mut memory = Memory::default();
    memory.entity_world.add_inventory(actor, 9);
    memory.entity_world.item_defs.clear();
    let inventory = memory.entity_world.inventories.get_mut(&actor).unwrap();
    *inventory.pocket_mut(0).unwrap() = GameItem::new(9, 3, 5);
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_holster 0\nhuman_canaddweapon 0,1,0\nhuman_isweapon 0,1,9\n\
          human_activateweapon 0,18\nhuman_activateweapon 0,9\nhuman_getiteminrhand 0,2\n\
          human_canaddweapon 0,9,3\nhuman_anyweaponinhand 0,3\nhuman_delweapon 0,9\n\
          human_addweapon 0,65536,5,7\ninventory_clear 0\ncommandblock 0",
        &[Reference(actor)],
        &[42.0; 3],
    );
    step(&mut p, &mut memory).unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_deref().unwrap(),
        &[0.0, 1.0, 9.0]
    );
    let inventory = &memory.entity_world.inventories[&actor];
    assert_eq!(inventory.right_hand(), &GameItem::default());
    assert!(inventory.pockets().iter().all(|slot| slot.id == 0));
    p.discard_runtime_host().unwrap();
}

#[test]
fn inventory_disabling_occupied_big_slot_writes_flag_before_missing_table() {
    let actor = ActorReferenceId::from_existing(33);
    let mut memory = Memory::default();
    memory.entity_world.add_inventory(actor, 11);
    let big = GameItem::new(11, 5, 10);
    memory
        .entity_world
        .inventories
        .get_mut(&actor)
        .unwrap()
        .set_big_weapon(big);
    memory.entity_world.item_defs.clear();
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_set8slot 0,0\ninventory_clear 0\ncommandblock 0",
        &[Reference(actor)],
        &[],
    );
    assert_eq!(
        step(&mut p, &mut memory),
        Err(domain_error("inventory item definitions unavailable"))
    );
    let inventory = &memory.entity_world.inventories[&actor];
    assert!(!inventory.can_have_big_weapon());
    assert_eq!(inventory.big_weapon(), &big);
    assert!(inventory.pending_script_drops().is_empty());
    p.discard_runtime_host().unwrap();
}

#[test]
fn inventory_full_pockets_keep_player_hand_and_retain_npc_drop_on_failure() {
    let actor = ActorReferenceId::from_existing(3);
    let mut memory = Memory::default();
    memory.entity_world.add_inventory(actor, 9);
    memory.entity_world.inventory_player = Some(actor);
    memory.entity_world.item_defs[7] = ItemDef {
        flags: ITEMF_WEAPON | ITEMF_NO_MERGE,
        ..ItemDef::default()
    };
    let inventory = memory.entity_world.inventories.get_mut(&actor).unwrap();
    inventory.set_messages(true);
    let mut hand = GameItem::new(9, 7, 14);
    hand.clip_out = 1;
    inventory.set_right_hand(hand);
    let mut p = compile(
        &mut memory,
        b"commandblock 1\nhuman_addweapon 0,7,1,1\nhuman_addweapon 0,7,2,2\n\
          human_addweapon 0,7,3,3\nhuman_addweapon 0,7,4,4\nhuman_addweapon 0,7,5,5\n\
          human_addweapon 0,7,6,6\nhuman_canaddweapon 0,7,0\nhuman_canaddweapon 0,9,1\n\
          human_holster 0\nhuman_getiteminrhand 0,2\ncommandblock 0\nhuman_holster 0",
        &[Reference(actor)],
        &[99.0; 3],
    );
    step(&mut p, &mut memory).unwrap();
    assert_eq!(
        p.runtime().unwrap().fields.floats.as_deref().unwrap(),
        &[0.0, 1.0, 9.0]
    );
    let inventory = &memory.entity_world.inventories[&actor];
    assert_eq!(inventory.right_hand(), &hand);
    assert_eq!(
        inventory.pockets().map(|item| item.ammo_loaded),
        [1, 2, 3, 4, 5]
    );
    assert_eq!(
        inventory.system().console_messages()[0].text_id,
        TEXT_WEAPON_NO_SPACE
    );
    assert!(inventory.pending_script_drops().is_empty());

    memory.entity_world.inventory_player = None;
    assert_eq!(
        step(&mut p, &mut memory),
        Err(domain_error("script weapon drop owner unavailable"))
    );
    assert_eq!(p.runtime().unwrap().stage, RuntimeStage::ProcessInterrupted);
    let inventory = memory.entity_world.inventories.get_mut(&actor).unwrap();
    assert_eq!(inventory.right_hand().id, 0);
    assert_eq!(inventory.take_pending_script_drops(), vec![hand]);
    assert!(inventory.pending_script_drops().is_empty());
    p.discard_runtime_host().unwrap();
}
