use super::*;

#[test]
fn constructor_preserves_mode_arguments_and_unwritten_bytes() {
    let before = std::array::from_fn(|i| (i as u8).wrapping_mul(13).wrapping_add(71));
    let mut state = PoliceManagerRawState::from_bytes(before);
    state.apply_constructor_fields(0x42);
    assert_eq!(state.raw_mode(), before[0]);
    assert!(state.mode_is_nonzero());
    assert_eq!(
        state.script_argument_0_bits(),
        u32::from_le_bytes(before[0x34..0x38].try_into().unwrap())
    );
    assert_eq!(state.script_argument_1_raw(), before[0x39]);
    for i in 0..7 {
        assert_eq!(
            state.pool(i),
            Some(RawManagerPool {
                begin_word: 0,
                end_word: 0,
                allocation_end_word: 0
            })
        );
        assert_eq!(state.as_bytes()[0x3c + i * 16], 0x42);
    }
    assert_eq!(state.pool(7), None);
    for offset in [
        1, 2, 3, 0x0c, 0x10, 0x2c, 0x30, 0x38, 0x3a, 0x3b, 0x3d, 0x4d, 0x9f,
    ] {
        assert_eq!(state.as_bytes()[offset], before[offset]);
    }
    for offset in [0x08, 0x18, 0x20, 0x28] {
        assert_eq!(state.word(offset), 200);
    }
}

#[test]
fn reset_retains_all_storage_and_truncates_only_four_pools() {
    let mut bytes = [0xa5; 0xac];
    for index in 0..7 {
        let offset = 0x40 + index * 16;
        for (at, word) in [
            (offset, 0x1000 + index as u32 * 0x100),
            (offset + 4, 0x1080 + index as u32 * 0x100),
            (offset + 8, 0x1100 + index as u32 * 0x100),
        ] {
            bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    let mut state = PoliceManagerRawState::from_bytes(bytes);
    let before = state.clone();
    state.reset_retaining_pools();
    assert!(!state.mode_is_nonzero());
    for i in 0..7 {
        let pool = state.pool(i).unwrap();
        let old = before.pool(i).unwrap();
        assert_eq!(pool.begin_word, old.begin_word);
        assert_eq!(pool.allocation_end_word, old.allocation_end_word);
        assert_eq!(
            pool.end_word,
            if [0, 1, 2, 4].contains(&i) {
                old.begin_word
            } else {
                old.end_word
            }
        );
        assert_eq!(state.as_bytes()[0x3c + i * 16], 0xa5);
    }
    assert_eq!(
        state.script_argument_0_bits(),
        before.script_argument_0_bits()
    );
    assert_eq!(
        state.script_argument_1_raw(),
        before.script_argument_1_raw()
    );
    assert_eq!(state.word(0x0c), 17f32.to_bits());
    assert_eq!(state.word(0x10), 28f32.to_bits());
    let once = state.clone();
    state.reset_retaining_pools();
    assert_eq!(state, once);
}

#[test]
fn angry_list_removal_uses_swap_with_back() {
    let mut list = vec![10u32, 20, 30, 40];
    assert!(remove_angry_actor_from_record(&mut list, 20));
    assert_eq!(list, vec![10, 40, 30]);
    assert!(!remove_angry_actor_from_record(&mut list, 99));
    assert_eq!(list, vec![10, 40, 30]);
    assert!(remove_angry_actor_from_record(&mut list, 10));
    assert_eq!(list, vec![30, 40]);
}

#[test]
fn angry_removal_everywhere_clears_all_records() {
    let mut records = vec![vec![1u32, 2], vec![2u32, 3], vec![4u32]];
    remove_angry_actor_everywhere(&mut records, 2);
    assert_eq!(records, vec![vec![1], vec![3], vec![4]]);
    remove_angry_actor_everywhere(&mut records, 9);
    assert_eq!(records, vec![vec![1], vec![3], vec![4]]);
}

fn pursuit_record(human: u32, offenses: u32) -> PolicePursuitRecord {
    let mut record = PolicePursuitRecord::new(human);
    record.flags = 5;
    record.flags2 = 6;
    record.fire_time = 100;
    record.state = 3;
    record.new_state = 4;
    record.wanted_time = 20000;
    record.hits_time = 10;
    record.hits = 2;
    record.alerted = true;
    record.nevi = true;
    record.support_level = 2;
    record.rammed_car = 0x1234;
    record.offenses = offenses;
    record
}

#[test]
fn release_clears_record_and_counts_offense_for_non_player() {
    let mut records = vec![pursuit_record(7, 1), pursuit_record(9, 0)];
    assert!(release_wanted_human(&mut records, 9, 7, false, true));
    let cleared = &records[1];
    assert_eq!(cleared.flags, 0);
    assert_eq!(cleared.state, SHVSTATE_NONE);
    assert_eq!(cleared.wanted_time, -1);
    assert_eq!(cleared.hits_time, -1);
    assert!(!cleared.alerted);
    assert_eq!(cleared.offenses, 1);
    assert_eq!(records[0].offenses, 1);
}

#[test]
fn release_skips_offense_for_player_without_unknown_38() {
    let mut records = vec![pursuit_record(7, 1)];
    assert!(release_wanted_human(&mut records, 7, 7, false, true));
    assert_eq!(records[0].offenses, 1);
    let mut records = vec![pursuit_record(7, 1)];
    assert!(release_wanted_human(&mut records, 7, 7, true, true));
    assert_eq!(records[0].offenses, 2);
    let mut records = vec![pursuit_record(7, 1)];
    assert!(release_wanted_human(&mut records, 7, 7, false, false));
    assert_eq!(records[0].offenses, 1);
    assert!(!release_wanted_human(&mut records, 99, 7, false, true));
}

fn make_test_roads() -> RoadNetwork {
    use crate::road_network::{
        RoadLink, RoadNode, ROAD_LANE_FLAG_OFFSET, ROAD_LANE_NEIGHBOR_OFFSET, ROAD_LANE_STRIDE,
        ROAD_LANE_WEIGHT_OFFSET, ROAD_LINK_BACKREF_OFFSET, ROAD_LINK_ENDPOINT_OFFSET,
        ROAD_LINK_SIZE, ROAD_LINK_SNAP_OFFSET, ROAD_NODE_SEMAPHORE_OFFSET, ROAD_NODE_SIZE,
        ROAD_NODE_SNAP_OFFSET, ROAD_POSITION_OFFSET, ROAD_SUBLANE_STRIDE,
    };
    let make_crossing = |pos: [f32; 3], sem: bool| {
        let mut bytes = [0u8; ROAD_NODE_SIZE];
        bytes[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4]
            .copy_from_slice(&pos[0].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 4..ROAD_POSITION_OFFSET + 8]
            .copy_from_slice(&pos[1].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 8..ROAD_POSITION_OFFSET + 12]
            .copy_from_slice(&pos[2].to_le_bytes());
        bytes[ROAD_NODE_SEMAPHORE_OFFSET] = u8::from(sem);
        bytes[ROAD_NODE_SNAP_OFFSET..ROAD_NODE_SNAP_OFFSET + 4]
            .copy_from_slice(&13.3f32.to_le_bytes());
        for lane in 0..4 {
            let fo = ROAD_LANE_FLAG_OFFSET + lane * 2;
            bytes[fo..fo + 2].copy_from_slice(&ROAD_INVALID_NODE.to_le_bytes());
            let no = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            bytes[no..no + 2].copy_from_slice(&ROAD_INVALID_NODE.to_le_bytes());
        }
        RoadNode { bytes }
    };
    let set_conn = |node: &mut RoadNode,
                    conn_idx: usize,
                    conn_target: u16,
                    nbr: u16,
                    weight: f32,
                    priority: bool,
                    sublanes: &[(u8, f32)]| {
        let fo = ROAD_LANE_FLAG_OFFSET + conn_idx * 2;
        node.bytes[fo..fo + 2].copy_from_slice(&conn_target.to_le_bytes());
        let no = ROAD_LANE_NEIGHBOR_OFFSET + conn_idx * ROAD_LANE_STRIDE;
        node.bytes[no..no + 2].copy_from_slice(&nbr.to_le_bytes());
        let wo = ROAD_LANE_WEIGHT_OFFSET + conn_idx * ROAD_LANE_STRIDE;
        node.bytes[wo..wo + 4].copy_from_slice(&weight.to_le_bytes());
        let base = 0x1C + conn_idx * ROAD_LANE_STRIDE;
        node.bytes[base + 0x0C] = u8::from(priority);
        for (sub, &(ty, w)) in sublanes.iter().enumerate() {
            let so = base + 0x14 + sub * ROAD_SUBLANE_STRIDE;
            node.bytes[so + 2] = ty;
            node.bytes[so + 4..so + 8].copy_from_slice(&w.to_le_bytes());
        }
    };
    let make_link = |pos: [f32; 3], c0: u16, c1: u16, b0: u16, b1: u16| {
        let mut bytes = [0u8; ROAD_LINK_SIZE];
        bytes[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4]
            .copy_from_slice(&pos[0].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 4..ROAD_POSITION_OFFSET + 8]
            .copy_from_slice(&pos[1].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 8..ROAD_POSITION_OFFSET + 12]
            .copy_from_slice(&pos[2].to_le_bytes());
        bytes[ROAD_LINK_SNAP_OFFSET..ROAD_LINK_SNAP_OFFSET + 4]
            .copy_from_slice(&13.3f32.to_le_bytes());
        bytes[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
            .copy_from_slice(&c0.to_le_bytes());
        bytes[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
            .copy_from_slice(&c1.to_le_bytes());
        bytes[ROAD_LINK_BACKREF_OFFSET..ROAD_LINK_BACKREF_OFFSET + 2]
            .copy_from_slice(&b0.to_le_bytes());
        bytes[ROAD_LINK_BACKREF_OFFSET + 2..ROAD_LINK_BACKREF_OFFSET + 4]
            .copy_from_slice(&b1.to_le_bytes());
        RoadLink { bytes }
    };
    let mut c0 = make_crossing([0.0, 0.0, 0.0], false);
    let mut c1 = make_crossing([200.0, 0.0, 0.0], true);
    set_conn(
        &mut c0,
        0,
        ROAD_ZONE_BIT,
        1,
        200.0,
        true,
        &[(ROAD_LANE_TYPE_TRAFFIC, 4.0), (ROAD_LANE_TYPE_TRAFFIC, 4.0)],
    );
    set_conn(
        &mut c1,
        0,
        ROAD_ZONE_BIT | 1,
        0,
        200.0,
        false,
        &[(ROAD_LANE_TYPE_TRAFFIC, 4.0), (ROAD_LANE_TYPE_TRAFFIC, 4.0)],
    );
    let l0 = make_link([40.0, 0.0, 0.0], 0, ROAD_ZONE_BIT | 1, 0, 1);
    let l1 = make_link([160.0, 0.0, 0.0], ROAD_ZONE_BIT, 1, 0, 1);
    RoadNetwork {
        nodes: vec![c0, c1],
        links: vec![l0, l1],
    }
}

struct MockBackupHost {
    next_car: PoliceActorId,
    rnd_angle_unit: f32,
    policemen: Vec<(
        PoliceActorId,
        PoliceActorId,
        u32,
        Vec<PoliceWeaponLoadout>,
        u32,
    )>,
    activated_cars: Vec<(PoliceActorId, u32, u32, u32)>,
    dispatched: Vec<(PoliceHumanId, u32, Vec<PoliceActorId>, bool, f32)>,
}

impl PoliceBackupHost for MockBackupHost {
    fn rnd_int(&mut self, _max: u32) -> u32 {
        0
    }
    fn rnd_unit(&mut self) -> f32 {
        self.rnd_angle_unit
    }
    fn create_car(
        &mut self,
        _state: &mut PoliceGameInitState,
        _pos: [f32; 3],
        _dir: [f32; 3],
        _big: bool,
    ) -> Option<PoliceActorId> {
        let car = self.next_car;
        self.next_car += 1;
        Some(car)
    }
    fn setup_policeman(
        &mut self,
        actor: PoliceActorId,
        car: PoliceActorId,
        seat: u32,
        items: &[PoliceWeaponLoadout],
        selected_item_id: u32,
    ) {
        self.policemen
            .push((actor, car, seat, items.to_vec(), selected_item_id));
    }
    fn activate_police_car(
        &mut self,
        car: PoliceActorId,
        set_lights: u32,
        clear_lights: u32,
        radar_color: u32,
    ) {
        self.activated_cars
            .push((car, set_lights, clear_lights, radar_color));
    }
    fn dispatch_police_action(
        &mut self,
        human: PoliceHumanId,
        mode: u32,
        actors: &[PoliceActorId],
        force_arrest: bool,
        range: f32,
    ) {
        self.dispatched
            .push((human, mode, actors.to_vec(), force_arrest, range));
    }
}

struct MockSendToHumanHost {
    alerted: Vec<PoliceHumanId>,
    peds_to_return: Vec<PoliceActorId>,
    cars_to_return: Vec<PoliceActorId>,
    console: Vec<(u32, u32)>,
    dispatched: Vec<(PoliceHumanId, u32, Vec<PoliceActorId>, bool, f32)>,
    last_in_front: Option<bool>,
    last_rammed_car: Option<PoliceActorId>,
}

impl SendPoliceToHumanHost for MockSendToHumanHost {
    fn rnd_int(&mut self, _max: u32) -> u32 {
        0
    }
    fn alert_nearby_police(&mut self, human: PoliceHumanId) {
        self.alerted.push(human);
    }
    fn recruit_pedestrian_police(
        &mut self,
        _human: PoliceHumanId,
        _mode: u32,
        _known: bool,
        _reach: f32,
        in_front: bool,
    ) -> Vec<PoliceActorId> {
        self.last_in_front = Some(in_front);
        self.peds_to_return.clone()
    }
    fn recruit_traffic_police_cars(
        &mut self,
        _human: PoliceHumanId,
        _max_cars: u32,
        _in_front: bool,
        rammed_car: Option<PoliceActorId>,
        _reach_sq: f32,
    ) -> Vec<PoliceActorId> {
        self.last_rammed_car = rammed_car;
        self.cars_to_return.clone()
    }
    fn setup_policeman(
        &mut self,
        _actor: PoliceActorId,
        _car: PoliceActorId,
        _seat: u32,
        _items: &[PoliceWeaponLoadout],
        _selected_item_id: u32,
    ) {
    }
    fn activate_police_car(
        &mut self,
        _car: PoliceActorId,
        _set_lights: u32,
        _clear_lights: u32,
        _radar_color: u32,
    ) {
    }
    fn dispatch_police_action(
        &mut self,
        human: PoliceHumanId,
        mode: u32,
        actors: &[PoliceActorId],
        known: bool,
        radius: f32,
    ) {
        self.dispatched
            .push((human, mode, actors.to_vec(), known, radius));
    }
    fn console_add_text(&mut self, text_id: u32, color: u32) {
        self.console.push((text_id, color));
    }
}

#[test]
fn rva_9eee0_and_9f980_send_police_backup_and_to_human() {
    assert_eq!(SEND_POLICE_BACKUP_ENTRY, 0x49eee0);
    assert_eq!(SEND_POLICE_TO_HUMAN_ENTRY, 0x49f980);
    let roads = make_test_roads();

    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, false));
    assert!(state.add_person(1, None));
    state.records[0].flags |= SHVF_FORCE_ARREST;
    state.records[0].state = SHVSTATE_ARREST;
    state.records[0].alerted = true;
    state.records[0].reason = 3;
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 501,
        free: true,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 502,
        free: true,
    });
    let mut angry = vec![Vec::new()];

    // Too-close direction (only hits link at x=40 <= 0.66*150) fails cleanly after 10 tries.
    let mut close_host = MockBackupHost {
        next_car: 700,
        rnd_angle_unit: 0.25,
        policemen: Vec::new(),
        activated_cars: Vec::new(),
        dispatched: Vec::new(),
    };
    assert!(!send_police_backup(
        &mut state,
        &mut angry,
        &roads,
        1,
        [0.0, 0.0, 0.0],
        POLICEACT_ARREST_CAR,
        150.0,
        &mut close_host
    ));

    // +X direction (rnd_unit = 0.75 -> 3*PI/2 -> +X) snaps to link at x=160 > 0.66*150.
    let mut backup_host = MockBackupHost {
        next_car: 700,
        rnd_angle_unit: 0.75,
        policemen: Vec::new(),
        activated_cars: Vec::new(),
        dispatched: Vec::new(),
    };
    assert!(send_police_backup(
        &mut state,
        &mut angry,
        &roads,
        1,
        [0.0, 0.0, 0.0],
        POLICEACT_ARREST_CAR,
        150.0,
        &mut backup_host
    ));
    assert_eq!(backup_host.policemen.len(), 2);
    assert_eq!(backup_host.policemen[0].4, GAMEITEM_SHOTGUN);
    assert_eq!(backup_host.policemen[0].3[0].item_id, GAMEITEM_SHOTGUN);
    assert_eq!(backup_host.policemen[0].3[1].item_id, GAMEITEM_SW_MP);
    assert_eq!(
        backup_host.activated_cars,
        vec![(700, VLIGHT_LIGHT, VLIGHT_INDICATOR_AUTO, POLICE_RADAR_COLOR)]
    );
    assert_eq!(backup_host.dispatched.len(), 1);
    assert!(backup_host.dispatched[0].3); // force_arrest
    assert_eq!(backup_host.dispatched[0].4, 170.0); // range + 20.0
    assert!(state.is_do_rici_listed(700));
    assert_eq!(angry[0].len(), 2);

    // Now test send_police_to_human (0x49f980) with two more free enemies and a rammed car.
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 503,
        free: true,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 504,
        free: true,
    });
    state.records[0].flags |= SHVF_RAM_POLICE_CAR;
    state.records[0].rammed_car = 888;
    let mut send_host = MockSendToHumanHost {
        alerted: Vec::new(),
        peds_to_return: vec![601],
        cars_to_return: vec![701],
        console: Vec::new(),
        dispatched: Vec::new(),
        last_in_front: None,
        last_rammed_car: None,
    };
    assert!(send_police_to_human(
        &mut state,
        &mut angry,
        1,
        Some(1),
        [0.0; 3],
        150.0,
        false,
        false,
        &mut send_host
    ));
    assert_eq!(send_host.alerted, vec![1]);
    assert_eq!(send_host.last_in_front, Some(false)); // cleared by SHVF_RAM_POLICE_CAR
    assert_eq!(send_host.last_rammed_car, Some(888));
    assert_eq!(state.records[0].flags & SHVF_RAM_POLICE_CAR, 0);
    assert_eq!(state.records[0].rammed_car, 0);
    assert_eq!(state.records[0].reason, u32::MAX);
    assert_eq!(
        send_host.console,
        vec![
            (SHVTEXT_COP_REASON + 3, POLICE_RADAR_COLOR),
            (SHVTEXT_CAR_REASON + 3, POLICE_RADAR_COLOR),
        ]
    );
    assert_eq!(send_host.dispatched.len(), 1);
    assert_eq!(send_host.dispatched[0].1, POLICEACT_ARREST_CAR);
    assert_eq!(send_host.dispatched[0].4, 300.0);
}

#[test]
fn rva_9e530_count_free_road_block_enemies_counts_back_to_front() {
    // GAME VA 0x49e530 (RVA 0x9e530): counts nonzero `free` marks.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.count_free_road_block_enemies(), 0);
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 1,
        free: true,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 2,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 3,
        free: true,
    });
    assert_eq!(state.count_free_road_block_enemies(), 2);
}

#[test]
fn rva_9e560_take_free_road_block_iris_takes_last_free() {
    // GAME VA 0x49e560 (RVA 0x9e560): backward scan, marks used.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.take_free_road_block_iris(), None);
    for (actor, free) in [(1, false), (2, true), (3, true)] {
        state
            .road_block_irises
            .push(PoliceRoadBlockIris { actor, free });
    }
    assert_eq!(state.take_free_road_block_iris(), Some(3));
    assert!(!state.road_block_irises[2].free);
    assert_eq!(state.take_free_road_block_iris(), Some(2));
    assert_eq!(state.take_free_road_block_iris(), None);
}

#[test]
fn rva_9e610_take_random_free_road_block_enemy_skips_pick() {
    // GAME VA 0x49e610 (RVA 0x9e610): `C_actor::rnd` 0x408450 pick over
    // the free count, second backward scan skips that many free entries.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.take_random_free_road_block_enemy(|_| 0), None);
    for (actor, free) in [(1, true), (2, false), (3, true), (4, true)] {
        state
            .road_block_enemies
            .push(PoliceRoadBlockEnemy { actor, free });
    }
    assert_eq!(state.take_random_free_road_block_enemy(|_| 0), Some(4));
    assert_eq!(state.take_random_free_road_block_enemy(|_| 1), Some(1));
    assert!(!state.road_block_enemies[0].free);
    // A pick past the free end takes nothing (native falls through).
    assert_eq!(state.take_random_free_road_block_enemy(|count| count), None);
}

#[test]
fn rva_a0700_sledovacka_has_car_matches_chase_list() {
    // GAME VA 0x4a0700 (RVA 0xa0700): element search over the chase list.
    let mut chases = SledovackaState::new();
    assert!(!chases.sledovacka_has_car(7));
    chases.chase_cars.push(7);
    chases.chase_cars.push(9);
    assert!(chases.sledovacka_has_car(9));
    assert!(chases.sledovacka_has_car(7));
    assert!(!chases.sledovacka_has_car(8));
}

#[test]
fn rva_9d5b0_human_record_alerted_reads_matched_record() {
    // GAME VA 0x49d5b0 (RVA 0x9d5b0): backward scan, `alerted` or false.
    let mut state = PoliceGameInitState::default();
    assert!(!state.human_record_alerted(7));
    let mut first = PolicePursuitRecord::new(7);
    first.alerted = false;
    let mut second = PolicePursuitRecord::new(9);
    second.alerted = true;
    state.records.push(first);
    state.records.push(second);
    assert!(!state.human_record_alerted(7));
    assert!(state.human_record_alerted(9));
    state.records[1].alerted = false;
    assert!(!state.human_record_alerted(9));
}

#[test]
fn rva_9d2e0_block_way_arms_only_alerted_kill_records() {
    // GAME VA 0x49d2e0 (RVA 0x9d2e0): `SerSeMuDoCesty` outline.
    let mut state = PoliceGameInitState::default();
    let mut record = PolicePursuitRecord::new(7);
    record.alerted = true;
    record.state = SHVSTATE_KILL;
    state.records.push(record);
    // Inactive manager stores nothing (native active guard).
    state.apply_block_way_for_alerted_kill(7);
    assert!(!state.records[0].block_way);
    state.active = true;
    state.apply_block_way_for_alerted_kill(99);
    assert!(!state.records[0].block_way);
    state.apply_block_way_for_alerted_kill(7);
    assert!(state.records[0].block_way);
    // Arrest state (2) does not arm (`JBE` over the state word).
    let mut low = PolicePursuitRecord::new(8);
    low.alerted = true;
    low.state = SHVSTATE_ARREST;
    state.records.push(low);
    state.apply_block_way_for_alerted_kill(8);
    assert!(!state.records[1].block_way);
}

#[test]
fn rva_9cfd0_car_illegal_path_sets_flag_and_clears_timer() {
    // GAME VA 0x49cfd0 (RVA 0x9cfd0): `CarIllegalPath` outline.
    let mut state = PoliceGameInitState {
        active: true,
        ..PoliceGameInitState::default()
    };
    let mut record = PolicePursuitRecord::new(7);
    record.car = Some(11);
    record.illegal_path_time = 1200;
    state.records.push(record);
    state.apply_car_illegal_path(None);
    assert_eq!(state.records[0].flags & SHVF_ILLEGAL_PATH, 0);
    state.apply_car_illegal_path(Some(12));
    assert_eq!(state.records[0].flags & SHVF_ILLEGAL_PATH, 0);
    state.apply_car_illegal_path(Some(11));
    assert_ne!(state.records[0].flags & SHVF_ILLEGAL_PATH, 0);
    assert_eq!(state.records[0].illegal_path_time, 0);
    // A set bit keeps the running timer (no clear arm).
    state.records[0].illegal_path_time = 800;
    state.apply_car_illegal_path(Some(11));
    assert_eq!(state.records[0].illegal_path_time, 800);
}

#[test]
fn rva_9d1a0_destroy_signal_mark_latches_time_and_reason() {
    // GAME VA 0x49d1a0 (RVA 0x9d1a0): `DestroySignalMark` outline.
    let mut state = PoliceGameInitState::default();
    let mut record = PolicePursuitRecord::new(7);
    record.signal_time = 15000;
    state.records.push(record);
    state.apply_destroy_signal_mark(7);
    assert_eq!(state.records[0].signal_time, 15000);
    state.active = true;
    state.apply_destroy_signal_mark(99);
    assert_eq!(state.records[0].signal_time, 15000);
    state.apply_destroy_signal_mark(7);
    assert_eq!(state.records[0].new_state, 1);
    assert_eq!(state.records[0].reason, 8);
    assert_eq!(state.records[0].signal_time, 19000);
    assert_ne!(state.records[0].flags & SHVF_SIGNAL_MARK, 0);
    // The 4000 ms raise clamps at 20000 and keeps a raised state.
    state.records[0].signal_time = 19000;
    state.records[0].new_state = 2;
    state.apply_destroy_signal_mark(7);
    assert_eq!(state.records[0].signal_time, 20000);
    assert_eq!(state.records[0].new_state, 2);
}

#[test]
fn rva_a0040_hit_policeman_sets_flag_and_expires_timer() {
    // GAME VA 0x4a0040 (RVA 0xa0040): `DalJsemPochuzkariDoDrzky` outline.
    let mut state = PoliceGameInitState::default();
    state.records.push(PolicePursuitRecord::new(7));
    state.apply_hit_policeman(99);
    assert_eq!(state.records[0].flags & SHVF_HIT_POLICEMAN, 0);
    state.apply_hit_policeman(7);
    assert_ne!(state.records[0].flags & SHVF_HIT_POLICEMAN, 0);
    // `records_timer.time` climbs to `period` only where lower.
    assert_eq!(
        (
            state.records_timer.time_ms(),
            state.records_timer.period_ms()
        ),
        (200, 200)
    );
    state.records_timer.reset(500);
    state.records_timer.tick(100);
    state.apply_hit_policeman(7);
    assert_eq!(state.records_timer.time_ms(), 500);
    // A non-positive signed difference leaves the timer alone.
    state.records_timer.time_ms = 600;
    state.apply_hit_policeman(7);
    assert_eq!(state.records_timer.time_ms(), 600);
}

#[test]
fn rva_a0150_refresh_record_known_car_updates_matching_file() {
    // GAME VA 0x4a0150 (RVA 0xa0150): `ZalozSpisATahniDoRiti_Haleluja`
    // refresh; the caller reads `C_human::car` (+0x98).
    let mut state = PoliceGameInitState::default();
    let mut record = PolicePursuitRecord::new(7);
    record.known_car = Some(11);
    state.records.push(record);
    state.refresh_record_known_car(7, Some(11), true);
    assert_eq!(state.records[0].known_car, Some(11));
    state.active = true;
    state.refresh_record_known_car(7, Some(12), true);
    assert_eq!(state.records[0].known_car, Some(11));
    assert!(!state.records[0].known_on_foot);
    state.refresh_record_known_car(7, Some(11), true);
    assert_eq!(state.records[0].known_car, Some(11));
    assert!(state.records[0].known_on_foot);
    state.refresh_record_known_car(99, Some(11), false);
    assert!(state.records[0].known_on_foot);
}

#[test]
fn rva_9f7e0_raise_record_state_needs_angry_room() {
    // GAME VA 0x49f7e0 (RVA 0x9f7e0): raises `state` to 2/3 where lower
    // with a non-empty angry list that still has a free slot.
    let mut records = vec![PolicePursuitRecord::new(7)];
    let mut angry = vec![Vec::<PoliceActorId>::with_capacity(4)];
    raise_record_state_for_human(&mut records, &angry, 99, false);
    assert_eq!(records[0].state, SHVSTATE_NONE);
    raise_record_state_for_human(&mut records, &angry, 7, false);
    assert_eq!(records[0].state, SHVSTATE_NONE);
    angry[0].push(3);
    raise_record_state_for_human(&mut records, &angry, 7, false);
    assert_eq!(records[0].state, SHVSTATE_ARREST);
    raise_record_state_for_human(&mut records, &angry, 7, true);
    assert_eq!(records[0].state, SHVSTATE_KILL);
    raise_record_state_for_human(&mut records, &angry, 7, false);
    assert_eq!(records[0].state, SHVSTATE_KILL);
}

#[test]
fn rva_9e5a0_free_road_block_iris_marks_free_and_notifies_host_in_order() {
    // GAME VA 0x49e5a0 (RVA 0x9e5a0) C_shvestky::FreeTempIris: scans
    // back-to-front; frees non-free match calling InternTempActDel then
    // Deactivate; already-free match returns true without calling host;
    // missing actor returns false.
    assert_eq!(FREE_ROAD_BLOCK_IRIS_ENTRY, 0x49e5a0);
    #[derive(Default)]
    struct LogHost {
        events: Vec<(&'static str, PoliceActorId)>,
    }
    impl FreeRoadBlockIrisHost for LogHost {
        fn intern_temp_act_del(&mut self, actor: PoliceActorId) {
            self.events.push(("del", actor));
        }
        fn deactivate_iris(&mut self, actor: PoliceActorId) {
            self.events.push(("deactivate", actor));
        }
    }

    let mut state = PoliceGameInitState::default();
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 10,
        free: true,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 20,
        free: false,
    });
    let mut host = LogHost::default();

    assert!(!state.free_road_block_iris(99, &mut host));
    assert!(host.events.is_empty());

    // Already free: returns true without calling host.
    assert!(state.free_road_block_iris(10, &mut host));
    assert!(host.events.is_empty());

    // In-use iris: marks free, then InternTempActDel, then Deactivate.
    assert!(state.free_road_block_iris(20, &mut host));
    assert!(state.road_block_irises[1].free);
    assert_eq!(host.events, vec![("del", 20), ("deactivate", 20)]);

    // Calling again now sees it already free and does not re-notify host.
    host.events.clear();
    assert!(state.free_road_block_iris(20, &mut host));
    assert!(host.events.is_empty());
}

#[test]
fn rva_a01c0_player_pursuit_active_checks_alive_angry_then_record_flags() {
    // GAME VA 0x4a01c0 (RVA 0xa01c0) C_shvestky::IdePoliciePoPlayeroviBoPumper:
    // false without player; true if any living angry policeman exists;
    // otherwise true iff a player record has (state != 0 || alerted) && !nevi.
    assert_eq!(PLAYER_PURSUIT_ACTIVE_ENTRY, 0x4a01c0);
    let mut state = PoliceGameInitState::default();
    let mut angry: Vec<Vec<PoliceActorId>> = Vec::new();

    // No player -> false.
    assert!(!state.player_pursuit_active(None, &angry, |_| false));
    // Player with no record -> false.
    assert!(!state.player_pursuit_active(Some(1), &angry, |_| false));

    // Add record for player (state=0, alerted=false, nevi=false) and one dead angry actor.
    state.records.push(PolicePursuitRecord::new(1));
    angry.push(vec![50]);
    assert!(!state.player_pursuit_active(Some(1), &angry, |a| a == 50));

    // Living angry actor -> true even when state==0 && !alerted && nevi==true.
    state.records[0].nevi = true;
    assert!(state.player_pursuit_active(Some(1), &angry, |_| false));

    // With angry actor dead and nevi==true -> false even if state != 0 and alerted.
    state.records[0].state = SHVSTATE_ARREST;
    state.records[0].alerted = true;
    assert!(!state.player_pursuit_active(Some(1), &angry, |a| a == 50));

    // Clearing nevi with state != 0 -> true.
    state.records[0].nevi = false;
    assert!(state.player_pursuit_active(Some(1), &angry, |a| a == 50));

    // state == 0, alerted == true, nevi == false -> true.
    state.records[0].state = 0;
    state.records[0].alerted = true;
    assert!(state.player_pursuit_active(Some(1), &angry, |a| a == 50));

    // state == 0, alerted == false, nevi == false -> false.
    state.records[0].alerted = false;
    assert!(!state.player_pursuit_active(Some(1), &angry, |a| a == 50));

    // Another human's active record does not trigger pursuit for player 1.
    let mut other = PolicePursuitRecord::new(2);
    other.state = SHVSTATE_KILL;
    other.alerted = true;
    other.nevi = false;
    state.records.push(other);
    angry.push(Vec::new());
    assert!(!state.player_pursuit_active(Some(1), &angry, |a| a == 50));
    assert!(state.player_pursuit_active(Some(2), &angry, |a| a == 50));
}

#[test]
fn timer_resets_and_ticks_with_exact_u32_arithmetic() {
    let mut timer = PoliceTimer::new();
    assert_eq!((timer.time_ms(), timer.period_ms()), (0, 200));
    assert!(!timer.tick(200));
    assert!(timer.tick(1));
    assert_eq!(timer.time_ms(), 1);
    timer.reset(330);
    assert_eq!((timer.time_ms(), timer.period_ms()), (0, 330));
    assert!(!timer.tick(330));
    assert!(timer.tick(1));
    // Wrapping arithmetic never panics at the u32 boundary.
    timer.reset(u32::MAX);
    assert!(!timer.tick(u32::MAX));
}

#[test]
fn game_init_stores_exact_scalars_and_clears_lists() {
    let mut state = PoliceGameInitState::default();
    state.records.push(PolicePursuitRecord::new(3));
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 11,
        free: true,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 13,
        free: false,
    });
    state.do_rici_actors.push(17);
    state.apply_game_init();
    assert!(!state.active());
    assert_eq!(state.records_timer().period_ms(), 330);
    assert_eq!(state.speed_limit(), 17.0);
    assert_eq!(state.speed_limit_bits(), 17.0f32.to_bits());
    assert_eq!(state.speed_limit_arrest(), 28.0);
    assert_eq!(state.record_count(), 0);
    assert_eq!(state.road_block_car_count(), 0);
    assert_eq!(state.road_block_iris_count(), 0);
    assert_eq!(state.do_rici_actor_count(), 0);
    // Second application is idempotent over cleared lists.
    state.apply_game_init();
    assert_eq!(state.record_count(), 0);
}

#[test]
fn game_init_leaves_set_active_scalars_alone() {
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, true));
    state.records.push(PolicePursuitRecord::new(3));
    state.apply_game_init();
    assert!(!state.active());
    assert_eq!(state.record_count(), 0);
    // Native GameInit never stores these; only SetActive does.
    assert_eq!(state.arrest_text(), 980000);
    assert!(!state.unknown_38());
    assert!(state.unknown_39());
}

#[test]
fn set_active_same_state_stores_nothing() {
    let mut state = PoliceGameInitState::default();
    assert!(!state.apply_set_active(false, 980000, true));
    assert!(!state.active());
    assert_eq!(state.arrest_text(), 0);
    assert!(!state.unknown_39());
    assert!(state.apply_set_active(true, 111, false));
    assert!(!state.apply_set_active(true, 222, true));
    assert_eq!(state.arrest_text(), 111);
    assert!(!state.unknown_39());
}

#[test]
fn set_active_flip_stores_flag_text_and_clears_unknown_38() {
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, true));
    assert!(state.active());
    assert_eq!(state.arrest_text(), 980000);
    assert!(!state.unknown_38());
    assert!(state.unknown_39());
    assert!(state.apply_set_active(false, 42, false));
    assert!(!state.active());
    assert_eq!(state.arrest_text(), 42);
    assert!(!state.unknown_39());
}

#[test]
fn add_person_guards_null_inactive_and_duplicates() {
    let mut state = PoliceGameInitState::default();
    assert!(!state.add_person(7, None));
    assert_eq!(state.record_count(), 0);
    assert!(state.apply_set_active(true, 980000, false));
    assert!(!state.add_person(0, None));
    assert_eq!(state.record_count(), 0);
    assert!(state.add_person(7, None));
    assert!(state.add_person(9, Some(51)));
    assert_eq!(state.record_count(), 2);
    assert!(!state.add_person(7, None));
    assert!(!state.add_person(9, None));
    assert_eq!(state.record_count(), 2);
    let cleared = &state.records[0];
    assert_eq!(cleared.human, 7);
    assert_eq!(cleared.car, None);
    assert_eq!(cleared.state, SHVSTATE_NONE);
    assert_eq!(cleared.new_state, SHVSTATE_NONE);
    assert_eq!(cleared.wanted_time, -1);
    assert_eq!(cleared.hits_time, -1);
    assert_eq!(state.records[1].car, Some(51));
}

#[test]
fn del_person_guards_null_inactive_and_missing() {
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.del_person(7), None);
    assert!(state.apply_set_active(true, 980000, false));
    assert_eq!(state.del_person(0), None);
    assert_eq!(state.del_person(7), None);
    assert!(state.add_person(7, None));
    assert!(state.apply_set_active(false, 0, false));
    assert_eq!(state.del_person(7), None);
    assert_eq!(state.record_count(), 1);
}

#[test]
fn del_person_removes_backmost_with_swap_with_back() {
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, false));
    for human in [7, 9, 11, 13] {
        assert!(state.add_person(human, None));
    }
    // Middle removal moves the tail into the hole (not a shifting remove).
    let removed = state.del_person(9).expect("staged record");
    assert_eq!(removed.human, 9);
    assert_eq!(
        state
            .records
            .iter()
            .map(|record| record.human)
            .collect::<Vec<_>>(),
        vec![7, 13, 11]
    );
    // Manually staged duplicate with a car marker: the back-to-front
    // search removes the trailing copy, not the earlier one.
    let mut duplicate = PolicePursuitRecord::new(13);
    duplicate.car = Some(99);
    state.records.push(duplicate);
    let removed = state.del_person(13).expect("duplicate record");
    assert_eq!(removed.car, Some(99));
    assert_eq!(
        state
            .records
            .iter()
            .map(|record| record.human)
            .collect::<Vec<_>>(),
        vec![7, 13, 11]
    );
    assert_eq!(state.del_person(99), None);
    assert_eq!(state.record_count(), 3);
}

#[test]
fn add_del_round_trip_restores_registry() {
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, false));
    assert!(state.add_person(7, Some(60)));
    let removed = state.del_person(7).expect("added record");
    assert_eq!(removed.car, Some(60));
    assert_eq!(state.record_count(), 0);
    assert!(state.add_person(7, None));
    assert_eq!(state.records[0].car, None);
}

#[test]
fn set_speed_stores_exact_limit_bits() {
    let mut state = PoliceGameInitState::default();
    state.apply_game_init();
    state.apply_set_speed(17.0 / 3.6, 28.0 / 3.6);
    assert_eq!(state.speed_limit(), 17.0 / 3.6);
    assert_eq!(state.speed_limit_arrest(), 28.0 / 3.6);
    assert_eq!(state.speed_limit_bits(), (17.0f32 / 3.6).to_bits());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostCall {
    GlobalDelNasrany(PoliceActorId),
    RadarRemove(PoliceActorId),
    SledovackaRemove(PoliceActorId),
    TrafficRelease,
    Invalidate(PoliceActorId),
    RemoveTemporary(PoliceActorId),
    EmptySeat { car: PoliceActorId, seat: u32 },
}

struct FakeHost {
    marks: Vec<(PoliceActorId, DoRiciMark)>,
    calls: Vec<HostCall>,
}

impl FakeHost {
    fn with_marks(marks: Vec<(PoliceActorId, DoRiciMark)>) -> Self {
        Self {
            marks,
            calls: Vec::new(),
        }
    }
}

impl DoRiciHost for FakeHost {
    fn probe(&self, actor: PoliceActorId) -> Option<DoRiciMark> {
        self.marks
            .iter()
            .find(|(listed, _)| *listed == actor)
            .map(|(_, mark)| *mark)
    }

    fn global_del_nasrany(&mut self, actor: PoliceActorId) {
        self.calls.push(HostCall::GlobalDelNasrany(actor));
    }

    fn radar_remove_car(&mut self, car: PoliceActorId) {
        self.calls.push(HostCall::RadarRemove(car));
    }

    fn sledovacka_remove_car(&mut self, car: PoliceActorId) {
        self.calls.push(HostCall::SledovackaRemove(car));
    }

    fn traffic_car_release(&mut self) {
        self.calls.push(HostCall::TrafficRelease);
    }

    fn invalidate_actor(&mut self, actor: PoliceActorId) {
        self.calls.push(HostCall::Invalidate(actor));
    }

    fn remove_temporary_actor(&mut self, actor: PoliceActorId) {
        self.calls.push(HostCall::RemoveTemporary(actor));
    }

    fn empty_car_seat(&mut self, car: PoliceActorId, seat: u32) {
        self.calls.push(HostCall::EmptySeat { car, seat });
    }
}

fn base_mark(kind: DoRiciActorKind, pos: [f32; 3]) -> DoRiciMark {
    DoRiciMark {
        kind,
        pos,
        dead: false,
        human_type_is_4: false,
        dismissed: false,
        car: None,
        seat: 0,
        seats_occupied: false,
        referenced: false,
        frame_on: true,
        police_car: false,
    }
}

const CAMERA: [f32; 3] = [0.0, 0.0, 0.0];

#[test]
fn do_rici_admit_guards_duplicates() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(11));
    assert!(state.admit_do_rici(13));
    assert!(!state.admit_do_rici(11));
    assert_eq!(state.do_rici_actor_count(), 2);
}

#[test]
fn do_rici_evict_swap_removes() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(11));
    assert!(state.admit_do_rici(13));
    assert!(state.admit_do_rici(17));
    assert!(state.evict_do_rici(13));
    assert_eq!(state.do_rici_actors, vec![11, 17]);
    assert!(!state.evict_do_rici(99));
    assert_eq!(state.do_rici_actor_count(), 2);
}

#[test]
fn free_my_temp_actor_marks_road_block_entries() {
    let mut state = PoliceGameInitState::default();
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 5,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 6,
        free: false,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 7,
        free: false,
    });
    assert!(state.free_my_temp_actor(5));
    assert!(state.road_block_cars[0].free);
    assert!(state.free_my_temp_actor(6));
    assert!(state.road_block_enemies[0].free);
    assert!(state.free_my_temp_actor(7));
    assert!(state.road_block_irises[0].free);
    assert!(!state.free_my_temp_actor(99));
}

#[test]
fn free_my_temp_actor_releases_temp_car_tracking() {
    let mut state = PoliceGameInitState::default();
    state.temp_cars.extend([40, 41, 42]);
    assert!(state.free_my_temp_actor(41));
    assert_eq!(state.temp_cars(), &[40, 42]);
    assert!(!state.free_my_temp_actor(41));
}

#[test]
fn tick_evicts_far_entity_without_car() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(11));
    // `y` is forced to zero: height must not save a far actor.
    let mut host = FakeHost::with_marks(vec![(
        11,
        base_mark(DoRiciActorKind::Entity, [200.0, 500.0, 0.0]),
    )]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    assert_eq!(
        host.calls,
        vec![
            HostCall::GlobalDelNasrany(11),
            HostCall::Invalidate(11),
            HostCall::Invalidate(11),
            HostCall::RemoveTemporary(11),
        ]
    );
}

#[test]
fn tick_keeps_near_entity_and_boundary() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(11));
    assert!(state.admit_do_rici(12));
    let mut host = FakeHost::with_marks(vec![
        (11, base_mark(DoRiciActorKind::Entity, [10.0, 0.0, 0.0])),
        // Exactly 150 m is not past 22500, so it stays.
        (12, base_mark(DoRiciActorKind::Entity, [150.0, 0.0, 0.0])),
    ]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actors, vec![11, 12]);
    assert!(host.calls.is_empty());
}

#[test]
fn tick_evicted_entity_in_far_car_empties_it_and_reruns() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(21));
    assert!(state.admit_do_rici(22));
    let mut entity = base_mark(DoRiciActorKind::Entity, [200.0, 0.0, 0.0]);
    entity.human_type_is_4 = true;
    entity.dismissed = true;
    entity.car = Some(22);
    entity.seat = 3;
    let mut car = base_mark(DoRiciActorKind::Car, [200.0, 0.0, 0.0]);
    car.police_car = true;
    let mut host = FakeHost::with_marks(vec![(21, entity), (22, car)]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    assert_eq!(
        host.calls,
        vec![
            HostCall::EmptySeat { car: 22, seat: 3 },
            HostCall::GlobalDelNasrany(21),
            HostCall::Invalidate(21),
            HostCall::Invalidate(21),
            HostCall::RemoveTemporary(21),
            HostCall::GlobalDelNasrany(22),
            HostCall::RadarRemove(22),
            HostCall::SledovackaRemove(22),
            HostCall::TrafficRelease,
            HostCall::Invalidate(22),
            HostCall::Invalidate(22),
            HostCall::RemoveTemporary(22),
        ]
    );
}

#[test]
fn tick_dismissed_entity_in_near_car_is_only_forgotten() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(21));
    let mut entity = base_mark(DoRiciActorKind::Entity, [10.0, 0.0, 0.0]);
    entity.human_type_is_4 = true;
    entity.dismissed = true;
    entity.car = Some(22);
    let mut host = FakeHost::with_marks(vec![(21, entity)]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actors, vec![21]);
    assert_eq!(host.calls, vec![HostCall::GlobalDelNasrany(21)]);
}

#[test]
fn tick_keeps_far_car_with_owner_or_reference() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(31));
    assert!(state.admit_do_rici(32));
    let mut seated = base_mark(DoRiciActorKind::Car, [200.0, 0.0, 0.0]);
    seated.seats_occupied = true;
    let mut held = base_mark(DoRiciActorKind::Car, [200.0, 0.0, 0.0]);
    held.referenced = true;
    let mut host = FakeHost::with_marks(vec![(31, seated), (32, held)]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actors, vec![31, 32]);
    assert!(host.calls.is_empty());
}

#[test]
fn tick_other_kind_goes_at_once_without_car_effects() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(61));
    let mut host = FakeHost::with_marks(vec![(
        61,
        base_mark(DoRiciActorKind::Other, [10.0, 0.0, 0.0]),
    )]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    assert_eq!(
        host.calls,
        vec![
            HostCall::GlobalDelNasrany(61),
            HostCall::Invalidate(61),
            HostCall::Invalidate(61),
            HostCall::RemoveTemporary(61),
        ]
    );
}

#[test]
fn tick_evicts_frame_off_car_near_camera() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(33));
    let mut car = base_mark(DoRiciActorKind::Car, [10.0, 0.0, 0.0]);
    car.frame_on = false;
    let mut host = FakeHost::with_marks(vec![(33, car)]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    assert_eq!(
        host.calls,
        vec![
            HostCall::GlobalDelNasrany(33),
            HostCall::RadarRemove(33),
            HostCall::SledovackaRemove(33),
            HostCall::Invalidate(33),
            HostCall::Invalidate(33),
            HostCall::RemoveTemporary(33),
        ]
    );
}

#[test]
fn tick_skips_game_removal_for_owned_temp_actor() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(41));
    state.temp_cars.push(41);
    let mut host = FakeHost::with_marks(vec![(
        41,
        base_mark(DoRiciActorKind::Entity, [200.0, 0.0, 0.0]),
    )]);
    state.tick_do_rici_actors(CAMERA, false, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    assert!(state.temp_cars().is_empty());
    assert_eq!(
        host.calls,
        vec![HostCall::GlobalDelNasrany(41), HostCall::Invalidate(41),]
    );
}

#[test]
fn tick_all_evicts_everything_and_wipes_remainder() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(11));
    assert!(state.admit_do_rici(12));
    let mut host = FakeHost::with_marks(vec![(
        11,
        base_mark(DoRiciActorKind::Entity, [10.0, 0.0, 0.0]),
    )]);
    state.tick_do_rici_actors(CAMERA, true, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    // Actor 11 is near but `all` still evicts it; actor 12 has no mark
    // and goes at once without car effects.
    assert_eq!(
        host.calls,
        vec![
            HostCall::GlobalDelNasrany(11),
            HostCall::Invalidate(11),
            HostCall::Invalidate(11),
            HostCall::RemoveTemporary(11),
            HostCall::GlobalDelNasrany(12),
            HostCall::Invalidate(12),
            HostCall::Invalidate(12),
            HostCall::RemoveTemporary(12),
        ]
    );
}

#[test]
fn tick_prefix_fires_do_rici_on_timer_and_trims_temp_cars_from_front() {
    let mut state = PoliceGameInitState::default();
    assert!(state.admit_do_rici(11));
    state.temp_cars.extend([50, 51, 52, 53, 54, 55, 56]);
    let mut host = FakeHost::with_marks(vec![(
        11,
        base_mark(DoRiciActorKind::Entity, [200.0, 0.0, 0.0]),
    )]);
    // Default 200 ms period: no do_rici pass yet, but the trim runs.
    state.police_tick_prefix(CAMERA, 0, &mut host);
    assert_eq!(state.do_rici_actors, vec![11]);
    assert_eq!(state.temp_cars(), &[52, 53, 54, 55, 56]);
    assert_eq!(
        host.calls,
        vec![
            HostCall::Invalidate(50),
            HostCall::RadarRemove(50),
            HostCall::RemoveTemporary(50),
            HostCall::Invalidate(51),
            HostCall::RadarRemove(51),
            HostCall::RemoveTemporary(51),
        ]
    );
    host.calls.clear();
    // Past the period the do_rici pass runs too.
    state.police_tick_prefix(CAMERA, 201, &mut host);
    assert_eq!(state.do_rici_actor_count(), 0);
    assert_eq!(
        host.calls,
        vec![
            HostCall::GlobalDelNasrany(11),
            HostCall::Invalidate(11),
            HostCall::Invalidate(11),
            HostCall::RemoveTemporary(11),
        ]
    );
}

#[test]
fn record_firing_sets_flag_and_time() {
    let mut record = PolicePursuitRecord::new(7);
    record.record_firing(4000);
    assert_eq!(record.flags & SHVF_FIRE, SHVF_FIRE);
    assert_eq!(record.fire_time, 4000);
    record.record_firing(1500);
    assert_eq!(record.fire_time, 1500);
}

#[test]
fn record_boxing_sets_flag_and_adds_time() {
    let mut record = PolicePursuitRecord::new(7);
    record.record_boxing();
    assert_eq!(record.flags & SHVF_BOXING, SHVF_BOXING);
    assert_eq!(record.boxing_time, 5000);
    record.record_boxing();
    assert_eq!(record.boxing_time, 10000);
}

#[test]
fn record_force_arrest_leaves_state_to_tick_and_preserves_a_prior_alert() {
    let mut record = PolicePursuitRecord::new(7);
    record.flags = SHVF_FIRE;
    record.record_force_arrest(false, true);
    assert!(!record.alerted);
    record.record_force_arrest(true, false);
    assert_eq!(record.flags, SHVF_FIRE | SHVF_FORCE_ARREST);
    assert!(!record.alerted);
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.raise_pending_for_force_arrest();
    assert_eq!(record.new_state, SHVSTATE_ARREST);
    assert_eq!(record.state, SHVSTATE_NONE);
    record.new_state = SHVSTATE_KILL;
    record.record_force_arrest(true, true);
    record.record_force_arrest(true, false);
    assert!(record.alerted);
    record.raise_pending_for_force_arrest();
    record.record_force_arrest(false, false);
    assert_eq!(record.flags, SHVF_FIRE);
    assert_eq!(record.new_state, SHVSTATE_KILL);
    assert!(record.alerted);
}

#[test]
fn record_run_over_counts_and_raises_kill_at_six() {
    let mut record = PolicePursuitRecord::new(7);
    record.record_run_over();
    assert_eq!(record.run_over, 1);
    assert_eq!(record.state, SHVSTATE_NONE);
    assert_eq!(record.status_word(), SHVSTATE_NONE);
    record.run_over = 5;
    record.record_run_over();
    assert_eq!(record.run_over, 6);
    assert_eq!(record.state, SHVSTATE_KILL);
    assert_eq!(record.new_state, SHVSTATE_KILL);
    assert_eq!(record.status_word(), SHVSTATE_KILL);
}

#[test]
fn record_status_crash_fire_offenses_nevi_read_fields() {
    let mut record = PolicePursuitRecord::new(7);
    record.state = SHVSTATE_ARREST;
    assert_eq!(record.status_word(), SHVSTATE_ARREST);
    record.crash_time = 1234;
    assert_eq!(record.crash_time(), 1234);
    record.record_firing(4000);
    assert_eq!(record.fire_time(), 4000);
    record.offenses = 2;
    assert_eq!(record.offenses(), 2);
    assert!(!record.is_nevi());
    record.nevi = true;
    assert!(record.is_nevi());
}

#[test]
fn angry_counts_length_and_live_filter() {
    assert_eq!(angry_count(&[]), 0);
    assert_eq!(angry_count(&[11]), 1);
    assert_eq!(angry_count(&[11, 13, 17]), 3);
    let angry = vec![11u32, 13, 17];
    assert_eq!(angry_alive_count(&angry, |actor| actor == 13), 2);
    assert_eq!(angry_alive_count(&[], |_| true), 0);
    assert_eq!(angry_alive_count(&angry, |_| false), 3);
}

#[test]
fn game_init_leaves_enemies_and_temp_cars_alone() {
    let mut state = PoliceGameInitState::default();
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 6,
        free: true,
    });
    state.temp_cars.push(40);
    state.apply_game_init();
    assert_eq!(state.road_block_enemy_count(), 1);
    assert_eq!(state.temp_car_count(), 1);
    assert_eq!(state.do_rici_actor_count(), 0);
}

#[test]
fn rva_7b4e0_get_active_reads_registry_flag() {
    // C_shvestky::GetActive GAME VA 0x47b4e0 (RVA 0x7b4e0).
    let mut state = PoliceGameInitState::default();
    assert!(!state.active());
    assert!(state.apply_set_active(true, 980000, false));
    assert!(state.active());
    assert!(state.apply_set_active(false, 0, true));
    assert!(!state.active());
}

#[test]
fn rva_a8670_action_status_no_chase_is_done() {
    // C_sledovacka::ActionStatus GAME VA 0x4a8670 (RVA 0xa8670).
    assert_eq!(SLEDOVACKA_ACTION_STATUS_ENTRY, 0x4a8670);
    assert_eq!(
        sledovacka_action_status_no_chase(),
        PursuitChaseStatus::Done
    );
    assert_eq!(PursuitChaseStatus::Done.word(), 1);
    assert_eq!(PursuitChaseStatus::Failed.word(), 2);
    assert_eq!(PursuitChaseStatus::DriverDead.word(), 3);
    assert_eq!(PursuitChaseStatus::NoEnergy.word(), 4);
}

struct MockChaseHarness {
    levels: std::collections::BTreeMap<u32, i32>,
    ticks: u32,
    brake: Option<f32>,
}

impl MockChaseHarness {
    fn new() -> Self {
        Self {
            levels: std::collections::BTreeMap::new(),
            ticks: 0,
            brake: None,
        }
    }
}

impl SledovackaHuntHost for MockChaseHarness {
    fn set_axis(&mut self, _car: ActorReferenceId, _axis: u32) {}
    fn set_engine_on(&mut self, _car: ActorReferenceId, _on: bool, _instant: bool) {}
    fn set_handbrake_lock(&mut self, _car: ActorReferenceId, _locked: bool) {}
    fn radar_remove_car(&mut self, _car: ActorReferenceId) {}
    fn radar_add_car(&mut self, _car: ActorReferenceId, _color: u32) {}
    fn levels_count(&self, _car: ActorReferenceId) -> i32 {
        3
    }
    fn set_actual_level(&mut self, car: ActorReferenceId, level: i32) {
        self.levels.insert(car.identity(), level);
    }
    fn car_vehicle_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
        [0.0, 0.0, 0.0]
    }
    fn test_line_static(&self, _origin: [f32; 3], _delta: [f32; 3]) -> bool {
        false
    }
}

impl SledovackaMoveToHost for MockChaseHarness {
    fn set_axis(&mut self, _car: ActorReferenceId, _axis: u32) {}
    fn set_engine_on(&mut self, _car: ActorReferenceId, _on: bool, _instant: bool) {}
    fn car_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
        [10.0, 0.0, 0.0]
    }
    fn car_world_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
        [10.0, 0.0, 0.0]
    }
}

impl SledovackaCarBackend for MockChaseHarness {
    fn set_handbrake_lock(&mut self, _car: ActorReferenceId, _locked: bool) {}
    fn set_horn(&mut self, _car: ActorReferenceId, _on: bool) {}
    fn set_invisible(&mut self, _car: ActorReferenceId, _invisible: bool) {}
    fn set_dynamic_colls_off(&mut self, _car: ActorReferenceId, _off: bool) {}
    fn set_power(&mut self, _car: ActorReferenceId, _power: f32, _force: bool) {}
    fn set_brake(&mut self, _car: ActorReferenceId, brake: f32) {
        self.brake = Some(brake);
    }
    fn actual_level(&self, car: ActorReferenceId) -> i32 {
        *self.levels.get(&car.identity()).unwrap_or(&0)
    }
    fn set_actual_level(&mut self, car: ActorReferenceId, level: i32) {
        self.levels.insert(car.identity(), level);
    }
    fn set_axis(&mut self, _car: ActorReferenceId, _axis: u32) {}
    fn set_max_cut_time(&mut self, _car: ActorReferenceId, _seconds: f32) {}
}

impl SledovackaTickDriverHost for MockChaseHarness {
    fn car_geometry(&self, _car: ActorReferenceId) -> crate::sledovacka::SledovackaCarGeometry {
        crate::sledovacka::SledovackaCarGeometry {
            ai_pos: [0.0, 0.0, 0.0],
            velocity: [35.0, 0.0, 0.0],
            vehicle_size_x: 2.0,
            speed: 35.0,
        }
    }
    fn blocker_geometry(
        &self,
        _blocker: ActorReferenceId,
        _margin: f32,
    ) -> crate::sledovacka::SledovackaBlockerGeometry {
        crate::sledovacka::SledovackaBlockerGeometry {
            nav_points: [
                [-2.0, 0.0, 3.0],
                [2.0, 0.0, 3.0],
                [-2.0, 0.0, -3.0],
                [2.0, 0.0, -3.0],
            ],
            dir: [1.0, 0.0, 0.0],
            model_right: [0.0, 0.0, 1.0],
            inv_model_matrix: crate::native_transform::SMatrix::identity(),
            world_matrix: crate::native_transform::SMatrix::identity(),
        }
    }
    fn tick_driver(
        &mut self,
        _driver: &mut crate::sledovacka::SledovackaDriverRefs,
        _car: ActorReferenceId,
        _time_ms: u32,
    ) {
        self.ticks += 1;
    }
    fn test_line_v(&self, _origin: [f32; 3], _delta: [f32; 3]) -> bool {
        false
    }
    fn set_brake(&mut self, _car: ActorReferenceId, brake: f32) {
        self.brake = Some(brake);
    }
}

impl SledovackaSaveHost for MockChaseHarness {
    fn is_not_saved(&self, _actor: ActorReferenceId) -> bool {
        false
    }
    fn act_state(&self, _actor: ActorReferenceId) -> u32 {
        1
    }
    fn actor_guid(&self, actor: ActorReferenceId) -> i32 {
        actor.identity() as i32
    }
}

impl SledovackaLoadHost for MockChaseHarness {
    fn actor_from_guid(&self, guid: i32) -> Option<ActorReferenceId> {
        if guid > 0 {
            Some(ActorReferenceId::from_existing(guid as u32))
        } else {
            None
        }
    }
    fn set_detail_flags(&mut self, _car: ActorReferenceId, _flags: i32) {}
    fn radar_remove_car(&mut self, _car: ActorReferenceId) {}
    fn radar_add_car(&mut self, _car: ActorReferenceId, _color: u32) {}
}

#[test]
fn rva_a0760_add_car_hunt_enrolls_chase_car() {
    // C_sledovacka::AddCarHunt GAME VA 0x4a0760 (RVA 0xa0760).
    assert_eq!(SLEDOVACKA_ADD_CAR_HUNT_ENTRY, 0x4a0760);
    let mut state = ChaseSledovackaState::new();
    let mut host = MockChaseHarness::new();
    let target = SledovackaHuntTarget {
        actor: ActorReferenceId::from_existing(7),
        kind: crate::sledovacka::SledovackaTargetKind::Player,
        world_pos: [50.0, 0.0, 0.0],
        car: None,
        car_is_actor_car: false,
        car_power_applied: false,
    };
    assert!(sledovacka_add_car_hunt(
        &mut state,
        3,
        Some(target),
        crate::sledovacka::SLEDF_ROBERTEK,
        10,
        [0.0; 3],
        1.0,
        &mut host
    ));
    assert!(state.has_car(ActorReferenceId::from_existing(3)));
    assert_eq!(state.elements()[0].limit, 10_000.0);
}

#[test]
fn rva_a1220_add_car_move_to_enrolls_road_and_reverse_moves() {
    // C_sledovacka::AddCarMoveTo GAME VA 0x4a1220 (RVA 0xa1220).
    assert_eq!(SLEDOVACKA_ADD_CAR_MOVE_TO_ENTRY, 0x4a1220);
    let roads = make_test_roads();
    let mut state = ChaseSledovackaState::new();
    let mut host = MockChaseHarness::new();
    assert!(sledovacka_add_car_move_to(
        &mut state,
        3,
        [180.0, 0.0, 0.0],
        false,
        true,
        0,
        &roads,
        &mut host
    ));
    assert!(state.has_car(ActorReferenceId::from_existing(3)));
    assert!(state.elements()[0].driver.path.len() >= 2);
}

#[test]
fn rva_a1c30_remove_car_tears_down_chase_entry() {
    // C_sledovacka::RemoveCar GAME VA 0x4a1c30 (RVA 0xa1c30).
    assert_eq!(SLEDOVACKA_REMOVE_CAR_ENTRY, 0x4a1c30);
    let mut state = ChaseSledovackaState::new();
    let mut host = MockChaseHarness::new();
    assert!(sledovacka_add_car_hunt(
        &mut state,
        3,
        None,
        0,
        5,
        [100.0, 0.0, 0.0],
        1.0,
        &mut host
    ));
    assert!(sledovacka_remove_car(&mut state, 3, &mut host));
    assert!(!state.has_car(ActorReferenceId::from_existing(3)));
    assert!(!sledovacka_remove_car(&mut state, 3, &mut host));
}

#[test]
fn rva_a1da0_and_a28c0_prepare_and_recompile_path_compile_lanes() {
    // C_sledovacka::RecompilePath (0x4a1da0) & PreparePath (0x4a28c0).
    assert_eq!(SLEDOVACKA_RECOMPILE_PATH_ENTRY, 0x4a1da0);
    assert_eq!(SLEDOVACKA_PREPARE_PATH_ENTRY, 0x4a28c0);
    let roads = make_test_roads();
    let mut state = ChaseSledovackaState::new();
    let mut elem = crate::sledovacka::SledovackaElement::new(
        ActorReferenceId::from_existing(9),
        crate::sledovacka::VOLE_MOVE_TO,
        crate::sledovacka::SLEDF_MOVE_ROADS,
    );
    for rn in [ROAD_ZONE_BIT, ROAD_ZONE_BIT | 1, 1] {
        elem.driver.path.push(crate::sledovacka::SledovackaCarNode {
            road_node: rn,
            ..crate::sledovacka::SledovackaCarNode::default()
        });
    }
    state.add_element(elem);
    assert!(sledovacka_prepare_path(&mut state, 0, &roads));
    assert!(sledovacka_recompile_path(&mut state, 0, &roads));
    assert_eq!(state.elements()[0].driver.path[0].num_lanes, 2);
    assert_eq!(
        state.elements()[0].driver.path[1].semaphore,
        Some(crate::sledovacka::SledovackaSemaphoreRef::AxisX)
    );
}

#[test]
fn rva_a2a80_tick_driver_handles_blocked_detour_and_brakes() {
    // C_sledovacka::TickDriver GAME VA 0x4a2a80 (RVA 0xa2a80).
    assert_eq!(SLEDOVACKA_TICK_DRIVER_ENTRY, 0x4a2a80);
    let mut state = ChaseSledovackaState::new();
    let mut elem = crate::sledovacka::SledovackaElement::new(
        ActorReferenceId::from_existing(9),
        crate::sledovacka::VOLE_TARGET,
        crate::sledovacka::SLEDF_ROADS,
    );
    elem.driver.state = crate::sledovacka::DRIVER_STATE_BLOCKED;
    elem.driver.blocking_car = Some(ActorReferenceId::from_existing(10));
    for x in [0.0f32, 20.0] {
        let mut node = crate::sledovacka::SledovackaCarNode {
            num_lanes: 1,
            num_type2: 1,
            ..crate::sledovacka::SledovackaCarNode::default()
        };
        node.pos[0] = [x, 0.0, 0.0];
        elem.driver.path.push(node);
    }
    state.add_element(elem);
    let mut host = MockChaseHarness::new();
    sledovacka_tick_driver(&mut state, 0, 16, &mut host);
    assert_eq!(host.ticks, 1);
    assert_eq!(host.brake, Some(0.3));
    assert_eq!(state.elements()[0].driver.path.len(), 2);
}

#[test]
fn rva_a86d0_set_action_status_updates_element_status() {
    // C_sledovacka::SetActionStatus GAME VA 0x4a86d0 (RVA 0xa86d0).
    assert_eq!(SLEDOVACKA_SET_ACTION_STATUS_ENTRY, 0x4a86d0);
    let mut state = ChaseSledovackaState::new();
    let mut host = MockChaseHarness::new();
    assert!(!sledovacka_set_action_status(
        &mut state,
        3,
        PursuitChaseStatus::Failed
    ));
    assert!(sledovacka_add_car_hunt(
        &mut state,
        3,
        None,
        0,
        5,
        [100.0, 0.0, 0.0],
        1.0,
        &mut host
    ));
    assert!(sledovacka_set_action_status(
        &mut state,
        3,
        PursuitChaseStatus::Failed
    ));
    assert_eq!(
        state.action_status(ActorReferenceId::from_existing(3)),
        PursuitChaseStatus::Failed.word()
    );
}

#[test]
fn rva_99c00_dtor_empty_stores_nothing() {
    // C_shvestky::~C_shvestky GAME VA 0x499c00 (RVA 0x99c00): empty body.
    assert_eq!(SHVESTKY_DTOR_ENTRY, 0x499c00);
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, true));
    let before = state.clone();
    state.apply_dtor_empty();
    assert_eq!(state, before);
}

#[test]
fn rva_9a120_record_dtor_clears_angry_list() {
    // C_shvestky::S_shvestky::~S_shvestky GAME VA 0x49a120 (RVA 0x9a120).
    assert_eq!(RECORD_DTOR_ENTRY, 0x49a120);
    let mut list = vec![11u32, 13, 17];
    drop_record_angry_list(&mut list);
    assert!(list.is_empty());
    drop_record_angry_list(&mut list);
    assert!(list.is_empty());
}

#[test]
fn rva_9cbb0_drive_car_sets_and_clears_car() {
    // C_shvestky::DriveCar GAME VA 0x49cbb0 (RVA 0x9cbb0).
    assert_eq!(DRIVE_CAR_ENTRY, 0x49cbb0);
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.car, None);
    record.apply_drive_car(Some(60));
    assert_eq!(record.car, Some(60));
    record.apply_drive_car(None);
    assert_eq!(record.car, None);
}

#[test]
fn rva_9d340_human_status_reports_flags() {
    // C_shvestky::GetHumanStatus GAME VA 0x49d340 (RVA 0x9d340).
    assert_eq!(HUMAN_STATUS_ENTRY, 0x49d340);
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.human_status(), 0);
    record.record_firing(4000);
    assert_eq!(record.human_status(), SHVF_FIRE);
    assert_eq!(record.human_status() & SHVF_FIRE, SHVF_FIRE);
    assert_eq!(record.human_status() & SHVF_CAR_STEAL, 0);
}

#[test]
fn rva_9d0b0_car_steal_sets_flag_and_time() {
    // C_shvestky::CarSteal GAME VA 0x49d0b0 (RVA 0x9d0b0).
    assert_eq!(CAR_STEAL_ENTRY, 0x49d0b0);
    let mut record = PolicePursuitRecord::new(7);
    record.record_car_steal();
    assert_eq!(record.flags & SHVF_CAR_STEAL, SHVF_CAR_STEAL);
    assert_eq!(record.car_steal_time(), 5000);
    assert_eq!(record.human_status() & SHVF_CAR_STEAL, SHVF_CAR_STEAL);
}

struct MockRoadBlockHost {
    next_car: PoliceActorId,
    next_iris: PoliceActorId,
    next_enemy: PoliceActorId,
    dispatched: Vec<(PoliceHumanId, u32, Vec<PoliceActorId>, bool, f32)>,
}

impl PoliceRoadBlockHost for MockRoadBlockHost {
    fn rnd_int(&mut self, max: u32) -> u32 {
        // Always returns 2 on rnd_int(3) so the first two lanes force kind=1 (cars)
        // and subsequent lanes spawn irises!
        if max == 3 {
            2
        } else {
            0
        }
    }
    fn rnd_unit(&mut self) -> f32 {
        0.5
    }
    fn create_car(
        &mut self,
        _state: &mut PoliceGameInitState,
        _pos: [f32; 3],
        _dir: [f32; 3],
        _big: bool,
    ) -> Option<PoliceActorId> {
        let id = self.next_car;
        self.next_car += 1;
        Some(id)
    }
    fn create_iris(
        &mut self,
        _state: &mut PoliceGameInitState,
        _pos: [f32; 3],
        _dir: [f32; 3],
    ) -> Option<PoliceActorId> {
        let id = self.next_iris;
        self.next_iris += 1;
        Some(id)
    }
    fn create_enemy(
        &mut self,
        _state: &mut PoliceGameInitState,
        _pos: [f32; 3],
        _dir: [f32; 3],
    ) -> Option<PoliceActorId> {
        let id = self.next_enemy;
        self.next_enemy += 1;
        Some(id)
    }
    fn dispatch_police_action(
        &mut self,
        human: PoliceHumanId,
        mode: u32,
        actors: &[PoliceActorId],
        known: bool,
        reach: f32,
    ) {
        self.dispatched
            .push((human, mode, actors.to_vec(), known, reach));
    }
}

#[test]
fn rva_9d980_create_road_block_populates_lanes_and_dispatches_barricade() {
    // C_shvestky::CreateRoadBlock GAME VA 0x49d980 (RVA 0x9d980).
    assert_eq!(CREATE_ROAD_BLOCK_ENTRY, 0x49d980);
    let roads = make_test_roads();
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, false));
    assert!(state.add_person(7, None));
    let mut angry = vec![Vec::new()];
    let mut blocks = vec![PoliceRoadBlockSlot {
        node: 0,
        actors: Vec::new(),
    }];
    let mut host = MockRoadBlockHost {
        next_car: 100,
        next_iris: 200,
        next_enemy: 300,
        dispatched: Vec::new(),
    };
    assert!(create_road_block(
        &mut state,
        &mut angry,
        &roads,
        &mut blocks,
        0,
        7,
        &mut host
    ));
    // 2 sides * 2 traffic lanes = 4 lanes: first 2 forced to cars (100, 101), next 2 irises (200, 201), plus 4 enemies (300..303).
    assert_eq!(
        blocks[0].actors,
        vec![100, 300, 101, 301, 200, 302, 201, 303]
    );
    assert_eq!(angry[0], vec![300, 301, 302, 303]);
    assert_eq!(
        host.dispatched,
        vec![(
            7,
            POLICEACT_BARRICADE,
            vec![300, 301, 302, 303],
            false,
            50.0
        )]
    );
}

#[test]
fn rva_9a140_take_tyres_radio_tracks_unique_nonzero_cars() {
    // C_shvestky::DezoSebralGumyIRadio GAME VA 0x49a140 (RVA 0x9a140).
    assert_eq!(TAKE_TYRES_RADIO_ENTRY, 0x49a140);
    let mut state = PoliceGameInitState::default();
    assert!(!take_car_tyres_and_radio(&mut state, 0));
    assert!(take_car_tyres_and_radio(&mut state, 9));
    assert!(!take_car_tyres_and_radio(&mut state, 9));
    assert!(take_car_tyres_and_radio(&mut state, 12));
    assert_eq!(state.temp_cars(), &[9, 12]);
}

#[test]
fn rva_a0230_rename_police_car_formats_and_increments_counter() {
    // C_shvestky::RenamePoliceCar GAME VA 0x4a0230 (RVA 0xa0230).
    assert_eq!(RENAME_POLICE_CAR_ENTRY, 0x4a0230);
    let mut state = PoliceGameInitState::default();
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 9,
        free: false,
    });
    let mut counter = 0u32;
    assert_eq!(rename_police_car(&state, 99, &mut counter), None);
    assert_eq!(counter, 0);
    assert_eq!(
        rename_police_car(&state, 9, &mut counter).as_deref(),
        Some("corepoli_0000")
    );
    assert_eq!(
        rename_police_car(&state, 9, &mut counter).as_deref(),
        Some("corepoli_0001")
    );
    assert_eq!(counter, 2);
}

struct MockGameDoneHost {
    events: Vec<String>,
    stored_in_buff: Vec<PoliceActorId>,
}

impl DoRiciHost for MockGameDoneHost {
    fn probe(&self, _actor: PoliceActorId) -> Option<DoRiciMark> {
        None
    }
    fn global_del_nasrany(&mut self, actor: PoliceActorId) {
        self.events.push(format!("del_nasrany:{actor}"));
    }
    fn radar_remove_car(&mut self, car: PoliceActorId) {
        self.events.push(format!("radar_remove:{car}"));
    }
    fn sledovacka_remove_car(&mut self, car: PoliceActorId) {
        self.events.push(format!("sled_remove:{car}"));
    }
    fn traffic_car_release(&mut self) {}
    fn invalidate_actor(&mut self, actor: PoliceActorId) {
        self.events.push(format!("invalidate:{actor}"));
    }
    fn remove_temporary_actor(&mut self, actor: PoliceActorId) {
        self.events.push(format!("remove_temp:{actor}"));
    }
    fn empty_car_seat(&mut self, _car: PoliceActorId, _seat: u32) {}
}

impl PoliceGameDoneHost for MockGameDoneHost {
    fn intern_temp_act_del(&mut self, actor: PoliceActorId) {
        self.events.push(format!("intern_del:{actor}"));
    }
    fn traffic_car_evict_road_block_car(&mut self, car: PoliceActorId) {
        self.events.push(format!("traffic_evict:{car}"));
    }
    fn set_frame_name(&mut self, actor: PoliceActorId, name: &str) {
        self.events.push(format!("rename:{actor}:{name}"));
    }
    fn frm_act_buff_store_actor(&mut self, actor: PoliceActorId, _flag: bool) -> bool {
        self.stored_in_buff.contains(&actor)
    }
    fn actor_game_done_and_release(&mut self, actor: PoliceActorId) {
        self.events.push(format!("done_release:{actor}"));
    }
}

#[test]
fn rva_99dc0_game_done_tears_down_lists_protecting_new_mission_actors() {
    // C_shvestky::GameDone GAME VA 0x499dc0 (RVA 0x99dc0).
    assert_eq!(GAME_DONE_ENTRY, 0x499dc0);
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, false));
    assert!(state.add_person(1, None));
    state.admit_do_rici(10); // protected by new_mission_actors[0]
    state.admit_do_rici(11); // flushed by TickDoRiciActors(true)
    state.admit_temp_car(10); // matches new_mission_actors[0] -> intern_del only
    state.admit_temp_car(20); // normal temp car -> invalidate + radar + remove_temp
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 30,
        free: false,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 40,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 50,
        free: true,
    });
    let mut angry = vec![vec![99]];
    let mut host = MockGameDoneHost {
        events: Vec::new(),
        stored_in_buff: Vec::new(),
    };
    police_game_done(&mut state, &mut angry, [Some(10), None], &mut host);
    assert_eq!(state.record_count(), 0);
    assert!(angry.is_empty());
    assert_eq!(state.do_rici_actor_count(), 0);
    assert_eq!(state.temp_car_count(), 0);
    assert_eq!(state.road_block_car_count(), 0);
    assert_eq!(state.road_block_iris_count(), 0);
    assert_eq!(state.road_block_enemy_count(), 0);
    assert!(host.events.contains(&"intern_del:10".to_string()));
    assert!(host.events.contains(&"radar_remove:20".to_string()));
    assert!(host.events.contains(&"rename:30:road_bl_C_0".to_string()));
    assert!(host.events.contains(&"done_release:30".to_string()));
    assert!(host.events.contains(&"done_release:40".to_string()));
    assert!(host.events.contains(&"done_release:50".to_string()));
    // Actor 10 was removed from do_rici before TickDoRiciActors(true), so never invalidated.
    assert!(!host.events.contains(&"invalidate:10".to_string()));
}

#[test]
fn rva_a0320_sledovacka_new_has_no_road_net() {
    // C_sledovacka::C_sledovacka GAME VA 0x4a0320 (RVA 0xa0320).
    assert_eq!(SLEDOVACKA_CTOR_ENTRY, 0x4a0320);
    let state = SledovackaState::new();
    assert!(!state.road_net_set());
    assert_eq!(state.bridge_count(), 0);
    assert_eq!(state.chase_car_count(), 0);
    assert_eq!(state, SledovackaState::default());
}

#[test]
fn rva_a0360_sledovacka_init_binds_bridges_to_nearest_crossings() {
    // C_sledovacka::Init GAME VA 0x4a0360 (RVA 0xa0360).
    assert_eq!(SLEDOVACKA_INIT_ENTRY, 0x4a0360);
    let roads = make_test_roads();
    let mut state = ChaseSledovackaState::new();
    let count = sledovacka_init_bridges(
        &mut state,
        &roads,
        &[(100, [35.0, 0.0, 0.0]), (200, [170.0, 0.0, 0.0])],
    );
    assert_eq!(count, 2);
    assert_eq!(
        state.bridge_for_crossing(0),
        Some(ActorReferenceId::from_existing(100))
    );
    assert_eq!(
        state.bridge_for_crossing(1),
        Some(ActorReferenceId::from_existing(200))
    );
}

#[test]
fn rva_a0660_sledovacka_done_forgets_lists() {
    // C_sledovacka::Done GAME VA 0x4a0660 (RVA 0xa0660).
    assert_eq!(SLEDOVACKA_DONE_ENTRY, 0x4a0660);
    let mut state = SledovackaState {
        road_net_set: true,
        bridges: vec![11, 13],
        chase_cars: vec![21],
    };
    state.apply_done();
    assert!(!state.road_net_set());
    assert_eq!(state.bridge_count(), 0);
    assert_eq!(state.chase_car_count(), 0);
    assert_eq!(state, SledovackaState::new());
}

#[test]
fn wanted_time_reports_latched_value() {
    // Working name: no separate native entry (inline in Tick 0x49a300).
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.wanted_time(), -1);
    record.wanted_time = 20000;
    assert_eq!(record.wanted_time(), 20000);
}

#[test]
fn signal_time_reports_latched_value() {
    // Working name: no separate native entry (inline in Tick 0x49a300).
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.signal_time(), 0);
    record.signal_time = 4000;
    assert_eq!(record.signal_time(), 4000);
}

#[test]
fn car_steal_time_pairs_with_car_steal_flag() {
    // Working name: no separate native entry (inline expiry in Tick).
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.car_steal_time(), 0);
    record.record_car_steal();
    assert_eq!(record.car_steal_time(), 5000);
}

#[test]
fn record_latch_counters_report_staged_times() {
    // Working names: no separate native entries (inline Tick expiry).
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.illegal_path_time(), 0);
    assert_eq!(record.collision_time(), 0);
    assert_eq!(record.hits_time(), -1);
    assert_eq!(record.hits(), 0);
    record.illegal_path_time = 5800;
    record.collision_time = 4000;
    record.hits_time = 12;
    record.hits = 3;
    assert_eq!(record.illegal_path_time(), 5800);
    assert_eq!(record.collision_time(), 4000);
    assert_eq!(record.hits_time(), 12);
    assert_eq!(record.hits(), 3);
}

#[test]
fn record_action_flags_report_staged_state() {
    // Working names: no separate native entries (inline Tick reads).
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.is_block_way());
    assert!(!record.is_alerted());
    assert_eq!(record.support_level(), 0);
    assert_eq!(record.rammed_car(), 0);
    assert_eq!(record.pending_state(), SHVSTATE_NONE);
    record.block_way = true;
    record.alerted = true;
    record.support_level = 2;
    record.rammed_car = 0x1234;
    record.new_state = SHVSTATE_ARREST;
    assert!(record.is_block_way());
    assert!(record.is_alerted());
    assert_eq!(record.support_level(), 2);
    assert_eq!(record.rammed_car(), 0x1234);
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
}

#[test]
fn identity_working_name_reads_human_and_car() {
    // Working names: S_shvestky human (+0x0) and car (+0x4); no dedicated
    // native getters, reads are inline in the effects and Tick.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.human(), 7);
    assert_eq!(record.car(), None);
    record.apply_drive_car(Some(21));
    assert_eq!(record.car(), Some(21));
    record.apply_drive_car(None);
    assert_eq!(record.car(), None);
}

#[test]
fn flags2_working_name_reads_second_flag_word() {
    // Working name: S_shvestky flags2 (+0xa, SHVF2_*); inline Tick only.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.flags2(), 0);
    record.flags2 = SHVF2_CRASH;
    assert_eq!(record.flags2(), SHVF2_CRASH);
}

#[test]
fn boxing_time_working_name_pairs_with_boxing_flag() {
    // Working name: S_shvestky boxing_time (+0x20); inline Tick expiry.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.boxing_time(), 0);
    record.record_boxing();
    assert_eq!(record.boxing_time(), 5000);
    assert_eq!(record.flags & SHVF_BOXING, SHVF_BOXING);
}

#[test]
fn known_car_working_name_reads_filed_car_and_foot_flag() {
    // Working names: S_shvestky known_car (+0x54) and known_on_foot
    // (+0x58); compared inline in CreateShvestkyTest only.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.known_car(), None);
    assert!(!record.known_on_foot());
    record.known_car = Some(33);
    record.known_on_foot = true;
    assert_eq!(record.known_car(), Some(33));
    assert!(record.known_on_foot());
}

#[test]
fn reason_working_name_reads_state_reason() {
    // Working name: S_shvestky reason (+0x64, SHVREASON_*); written by the
    // CreateShvestkyTest flag arms only.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.reason(), 0);
    record.reason = 8;
    assert_eq!(record.reason(), 8);
}

#[test]
fn run_over_working_name_counts_run_overs() {
    // Working name: S_shvestky run_over (+0x68); maintained by the
    // NextNaSrackySoudruh effect only.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.run_over(), 0);
    record.record_run_over();
    assert_eq!(record.run_over(), 1);
    assert_eq!(record.status_word(), SHVSTATE_NONE);
}

#[test]
fn timers_working_name_read_period_timers() {
    // Working names: +0x14/+0x1c/+0x24 S_timer latches; no dedicated
    // native getters, reads are inline in Tick 0x49a300.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.do_rici_timer().period_ms(), 200);
    assert_eq!(state.red_light_timer().period_ms(), 200);
    assert_eq!(state.unknown_24_timer().period_ms(), 200);
    state.apply_game_init();
    assert_eq!(state.do_rici_timer().period_ms(), 913);
    assert_eq!(state.red_light_timer().period_ms(), 217);
    assert_eq!(state.unknown_24_timer().period_ms(), 4013);
    assert_eq!(state.records_timer().period_ms(), 330);
}

#[test]
fn unknown_words_working_name_read_cleared_words() {
    // Working names: +0x2c/+0x30 words; GameInit clears them, no
    // dedicated native getters and no gameplay meaning attached.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.unknown_2c(), 0);
    assert_eq!(state.unknown_30(), 0);
    state.unknown_2c = 5;
    state.unknown_30 = 9;
    assert_eq!(state.unknown_2c(), 5);
    assert_eq!(state.unknown_30(), 9);
    state.apply_game_init();
    assert_eq!(state.unknown_2c(), 0);
    assert_eq!(state.unknown_30(), 0);
}

#[test]
fn free_car_count_working_name_counts_free_marks() {
    // Working name: S_road_block_car free marks; no PC outline.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.count_free_road_block_cars(), 0);
    state
        .road_block_cars
        .push(PoliceRoadBlockCar { car: 1, free: true });
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 2,
        free: false,
    });
    state
        .road_block_cars
        .push(PoliceRoadBlockCar { car: 3, free: true });
    assert_eq!(state.count_free_road_block_cars(), 2);
}

#[test]
fn free_iris_count_working_name_counts_free_marks() {
    // Working name: S_road_block_iris free marks; no PC outline.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.count_free_road_block_irises(), 0);
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 1,
        free: false,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 2,
        free: true,
    });
    assert_eq!(state.count_free_road_block_irises(), 1);
}

#[test]
fn take_car_working_name_takes_last_free() {
    // Working name: car checkout following the iris 0x49e560 shape and
    // the PS2 GetTempCar family; no PC outline, so no RVA is claimed.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.take_free_road_block_car(), None);
    for (car, free) in [(1, false), (2, true), (3, true)] {
        state.road_block_cars.push(PoliceRoadBlockCar { car, free });
    }
    assert_eq!(state.take_free_road_block_car(), Some(3));
    assert!(!state.road_block_cars[2].free);
    assert_eq!(state.take_free_road_block_car(), Some(2));
    assert_eq!(state.take_free_road_block_car(), None);
    assert_eq!(state.count_free_road_block_cars(), 0);
}

#[test]
fn weapon_flag_working_name_reads_bit() {
    // Working name: SHVF_WEAPON 0x1; inline native use only.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_weapon());
    record.flags |= SHVF_WEAPON;
    assert!(record.has_weapon());
    record.flags &= !SHVF_WEAPON;
    assert!(!record.has_weapon());
}

#[test]
fn speeding_flag_working_name_reads_bit() {
    // Working name: SHVF_SPEEDING 0x4; inline native use only.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.is_speeding());
    record.flags |= SHVF_SPEEDING;
    assert!(record.is_speeding());
}

#[test]
fn crash_bits_working_name_read_any_bit() {
    // Working name: SHVF_CRASH 0x38; inline native use only.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_crash());
    record.flags |= 0x10;
    assert!(record.has_crash());
    record.flags &= !SHVF_CRASH;
    assert!(!record.has_crash());
    assert_eq!(SHVF_CRASH, 0x38);
}

#[test]
fn red_light_flag_working_name_reads_bit() {
    // Working name: SHVF_RED_LIGHT 0x400; inline native use only.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_red_light());
    record.flags |= SHVF_RED_LIGHT;
    assert!(record.has_red_light());
}

#[test]
fn car_steal_flag_working_name_pairs_with_effect() {
    // Working name: SHVF_CAR_STEAL 0x800; paired with record_car_steal.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_car_steal());
    record.record_car_steal();
    assert!(record.has_car_steal());
    assert_eq!(record.car_steal_time(), 5000);
}

#[test]
fn force_arrest_flag_working_name_pairs_with_effect() {
    // Working name: SHVF_FORCE_ARREST 0x4000; paired with
    // record_force_arrest.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_force_arrest());
    record.record_force_arrest(true, false);
    assert!(record.has_force_arrest());
    assert_eq!(record.pending_state(), SHVSTATE_NONE);
    record.raise_pending_for_force_arrest();
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
}

#[test]
fn ram_police_car_flag_working_name_reads_bit() {
    // Working name: SHVF_RAM_POLICE_CAR 0x8000; inline native use only.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_ram_police_car());
    record.flags |= SHVF_RAM_POLICE_CAR;
    assert!(record.has_ram_police_car());
    record.flags &= !SHVF_RAM_POLICE_CAR;
    assert!(!record.has_ram_police_car());
}

#[test]
fn flag_constants_match_reference_words() {
    // mafia-re game/ai/C_shvestky.h:16-30 at pin 113b5b6.
    assert_eq!(SHVF_WEAPON, 0x1);
    assert_eq!(SHVF_SPEEDING, 0x4);
    assert_eq!(SHVF_RED_LIGHT, 0x400);
    assert_eq!(SHVF_RAM_POLICE_CAR, 0x8000);
}

#[test]
fn combined_record_flags_report_each_bit() {
    // Working names: each SHVF_* reader selects only its own bit(s).
    let mut record = PolicePursuitRecord::new(7);
    record.flags = SHVF_WEAPON | SHVF_RED_LIGHT;
    assert!(record.has_weapon());
    assert!(record.has_red_light());
    assert!(!record.is_speeding());
    assert!(!record.has_crash());
    assert!(!record.has_car_steal());
    assert!(!record.has_force_arrest());
    assert!(!record.has_ram_police_car());
    assert_eq!(record.human_status(), SHVF_WEAPON | SHVF_RED_LIGHT);
}

#[test]
fn road_block_car_and_iris_counts_stay_independent() {
    // Working names: car/iris/enemy free counts track separate lists.
    let mut state = PoliceGameInitState::default();
    state
        .road_block_cars
        .push(PoliceRoadBlockCar { car: 1, free: true });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 2,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 3,
        free: true,
    });
    assert_eq!(state.count_free_road_block_cars(), 1);
    assert_eq!(state.count_free_road_block_irises(), 0);
    assert_eq!(state.count_free_road_block_enemies(), 1);
}

#[test]
fn status_for_human_reads_latest_match_or_none() {
    // Working name: lookup half of JakPicusNaTomJest; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.status_for_human(7), 0);
    let mut first = PolicePursuitRecord::new(7);
    first.state = SHVSTATE_ARREST;
    let mut second = PolicePursuitRecord::new(7);
    second.state = SHVSTATE_KILL;
    state.records.push(first);
    state.records.push(second);
    assert_eq!(state.status_for_human(7), SHVSTATE_KILL);
    assert_eq!(state.status_for_human(9), SHVSTATE_NONE);
}

#[test]
fn crash_time_for_human_reads_latest_match_or_zero() {
    // Working name: lookup half of GetCrashTime; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.crash_time_for_human(7), 0);
    let mut first = PolicePursuitRecord::new(7);
    first.crash_time = 400;
    let mut second = PolicePursuitRecord::new(7);
    second.crash_time = 900;
    state.records.push(first);
    state.records.push(second);
    assert_eq!(state.crash_time_for_human(7), 900);
}

#[test]
fn fire_time_for_human_reads_latest_match_or_zero() {
    // Working name: lookup half of GetFireTime; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.fire_time_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.fire_time = 1500;
    state.records.push(record);
    assert_eq!(state.fire_time_for_human(7), 1500);
    assert_eq!(state.fire_time_for_human(8), 0);
}

#[test]
fn offenses_for_human_reads_latest_match_or_zero() {
    // Working name: lookup half of PocetPrestupku; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.offenses_for_human(7), 0);
    let mut first = PolicePursuitRecord::new(7);
    first.offenses = 2;
    let mut second = PolicePursuitRecord::new(9);
    second.offenses = 5;
    state.records.push(first);
    state.records.push(second);
    assert_eq!(state.offenses_for_human(7), 2);
    assert_eq!(state.offenses_for_human(9), 5);
}

#[test]
fn human_status_for_human_reads_latest_flags_or_zero() {
    // Working name: lookup half of GetHumanStatus; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.human_status_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.flags = SHVF_WEAPON | SHVF_SPEEDING;
    state.records.push(record);
    assert_eq!(state.human_status_for_human(7), SHVF_WEAPON | SHVF_SPEEDING);
}

#[test]
fn nevi_for_human_gates_on_unknown_38_and_record() {
    // Working name: lookup half of NeviDoKterePiceVlezl.
    let mut state = PoliceGameInitState::default();
    let mut record = PolicePursuitRecord::new(7);
    record.nevi = true;
    state.records.push(record);
    assert!(state.nevi_for_human(7));
    assert!(!state.nevi_for_human(9));
    state.unknown_38 = true;
    assert!(!state.nevi_for_human(7));
}

#[test]
fn apply_firing_for_human_latches_latest_record() {
    // Working name: lookup half of Firing.
    let mut state = PoliceGameInitState::default();
    assert!(!state.apply_firing_for_human(7, 1200));
    state.records.push(PolicePursuitRecord::new(7));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(state.apply_firing_for_human(7, 1200));
    assert_eq!(state.records[0].fire_time(), 0);
    assert_eq!(state.records[1].fire_time(), 1200);
    assert_ne!(state.records[1].human_status() & SHVF_FIRE, 0);
    assert!(!state.apply_firing_for_human(9, 1200));
}

#[test]
fn apply_boxing_for_human_adds_time_to_latest_record() {
    // Working name: lookup half of HumanBoxing.
    let mut state = PoliceGameInitState::default();
    assert!(!state.apply_boxing_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.boxing_time = 1000;
    state.records.push(record);
    assert!(state.apply_boxing_for_human(7));
    assert_eq!(state.records[0].boxing_time(), 6000);
    assert_ne!(state.records[0].human_status() & SHVF_BOXING, 0);
}

#[test]
fn apply_force_arrest_for_human_only_changes_the_latest_watched_human() {
    let mut state = PoliceGameInitState::default();
    state.records.push(PolicePursuitRecord::new(7));
    assert!(!state.apply_force_arrest_for_human(7, true, true));
    assert!(state.apply_set_active(true, 0, false));
    state.records.push(PolicePursuitRecord::new(0));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(!state.apply_force_arrest_for_human(0, true, true));
    assert!(!state.apply_force_arrest_for_human(8, true, true));
    assert_eq!(state.record_count(), 3);
    assert!(state.apply_force_arrest_for_human(7, true, true));
    assert_eq!(state.records[0], PolicePursuitRecord::new(7));
    assert_eq!(state.records[1], PolicePursuitRecord::new(0));
    assert!(state.records[2].is_alerted());
    assert_ne!(state.records[2].human_status() & SHVF_FORCE_ARREST, 0);
    assert_eq!(state.records[2].pending_state(), SHVSTATE_NONE);
    state.records[2].raise_pending_for_force_arrest();
    assert_eq!(state.records[2].pending_state(), SHVSTATE_ARREST);
}

#[test]
fn apply_run_over_for_human_counts_latest_record() {
    // Working name: lookup half of NextNaSrackySoudruh.
    let mut state = PoliceGameInitState::default();
    assert!(!state.apply_run_over_for_human(7));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(state.apply_run_over_for_human(7));
    assert_eq!(state.records[0].run_over(), 1);
    assert_eq!(state.records[0].status_word(), SHVSTATE_NONE);
    for _ in 0..5 {
        assert!(state.apply_run_over_for_human(7));
    }
    assert_eq!(state.records[0].run_over(), 6);
    assert_eq!(state.records[0].status_word(), SHVSTATE_KILL);
}

#[test]
fn apply_drive_car_for_human_follows_latest_record() {
    // Working name: lookup half of DriveCar; None is the native null.
    let mut state = PoliceGameInitState::default();
    assert!(!state.apply_drive_car_for_human(7, Some(11)));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(state.apply_drive_car_for_human(7, Some(11)));
    assert_eq!(state.records[0].car(), Some(11));
    assert!(state.apply_drive_car_for_human(7, None));
    assert_eq!(state.records[0].car(), None);
    assert!(!state.apply_drive_car_for_human(9, Some(11)));
}

#[test]
fn car_steal_guards_null_and_inactive_and_updates_only_the_latest_record() {
    let mut state = PoliceGameInitState::default();
    state.records.push(PolicePursuitRecord::new(0));
    state.records.push(PolicePursuitRecord::new(7));
    state.records.push(PolicePursuitRecord::new(7));
    state.set_car_steal(7, true, true);
    assert!(!state.has_car_steal_flag_for_human(7));
    state.active = true;
    state.set_car_steal(0, true, true);
    state.set_car_steal(8, true, true);
    assert_eq!(state.records.len(), 3);
    assert!(!state.records[0].has_car_steal());
    state.set_car_steal(7, true, true);
    assert!(!state.records[1].has_car_steal());
    assert!(state.records[2].has_car_steal());
    assert_eq!(state.car_steal_time_for_human(7), 5000);
    state.set_car_steal(7, true, false);
    assert!(state.has_car_steal_flag_for_human(7));
    assert_eq!(state.car_steal_time_for_human(7), 0);
    state.set_car_steal(7, false, true);
    assert!(!state.has_car_steal_flag_for_human(7));
    assert_eq!(state.car_steal_time_for_human(7), 0);
}

#[test]
fn apply_car_steal_for_human_latches_latest_record() {
    // Working name: lookup half of CarSteal.
    let mut state = PoliceGameInitState::default();
    assert!(!state.apply_car_steal_for_human(7));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(state.apply_car_steal_for_human(7));
    assert_ne!(state.records[0].human_status() & SHVF_CAR_STEAL, 0);
    assert_eq!(state.records[0].car_steal_time(), 5000);
}

#[test]
fn block_way_for_human_reads_latest_match_or_false() {
    // Working name: inline-only block_way read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.block_way_for_human(7));
    let mut first = PolicePursuitRecord::new(7);
    first.block_way = false;
    let mut second = PolicePursuitRecord::new(7);
    second.block_way = true;
    state.records.push(first);
    state.records.push(second);
    assert!(state.block_way_for_human(7));
}

#[test]
fn has_weapon_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_WEAPON read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_weapon_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_WEAPON;
    state.records.push(flagged);
    assert!(state.has_weapon_for_human(7));
    assert!(!state.has_weapon_for_human(8));
    let mut cleared = PolicePursuitRecord::new(7);
    cleared.flags &= !SHVF_WEAPON;
    state.records.push(cleared);
    assert!(!state.has_weapon_for_human(7));
}

#[test]
fn is_speeding_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_SPEEDING read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.is_speeding_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_SPEEDING;
    state.records.push(flagged);
    assert!(state.is_speeding_for_human(7));
    assert!(!state.is_speeding_for_human(8));
}

#[test]
fn has_crash_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_CRASH read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_crash_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_CRASH;
    state.records.push(flagged);
    assert!(state.has_crash_for_human(7));
    assert!(!state.has_crash_for_human(8));
}

#[test]
fn has_red_light_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_RED_LIGHT read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_red_light_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_RED_LIGHT;
    state.records.push(flagged);
    assert!(state.has_red_light_for_human(7));
    assert!(!state.has_red_light_for_human(8));
}

#[test]
fn has_car_steal_flag_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_CAR_STEAL read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_car_steal_flag_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.record_car_steal();
    state.records.push(flagged);
    assert!(state.has_car_steal_flag_for_human(7));
    assert_eq!(state.car_steal_time_for_human(7), 5000);
    assert!(!state.has_car_steal_flag_for_human(8));
}

#[test]
fn has_signal_mark_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_SIGNAL_MARK read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_signal_mark_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_SIGNAL_MARK;
    state.records.push(flagged);
    assert!(state.has_signal_mark_for_human(7));
    assert!(!state.has_signal_mark_for_human(8));
}

#[test]
fn has_hit_policeman_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_HIT_POLICEMAN read; false without record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_hit_policeman_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_HIT_POLICEMAN;
    state.records.push(flagged);
    assert!(state.has_hit_policeman_for_human(7));
    assert!(!state.has_hit_policeman_for_human(8));
}

#[test]
fn has_force_arrest_flag_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_FORCE_ARREST read; false without record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_force_arrest_flag_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.record_force_arrest(true, false);
    flagged.raise_pending_for_force_arrest();
    state.records.push(flagged);
    assert!(state.has_force_arrest_flag_for_human(7));
    assert!(state.is_pending_arrest_for_human(7));
    assert!(!state.has_force_arrest_flag_for_human(8));
}

#[test]
fn has_ram_police_car_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_RAM_POLICE_CAR read; false without record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_ram_police_car_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_RAM_POLICE_CAR;
    state.records.push(flagged);
    assert!(state.has_ram_police_car_for_human(7));
    assert!(!state.has_ram_police_car_for_human(8));
}

#[test]
fn has_illegal_path_for_human_reads_latest_match_or_false() {
    // Working name: inline-only SHVF_ILLEGAL_PATH read; false without record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_illegal_path_for_human(7));
    let mut flagged = PolicePursuitRecord::new(7);
    flagged.flags |= SHVF_ILLEGAL_PATH;
    state.records.push(flagged);
    assert!(state.has_illegal_path_for_human(7));
    assert!(!state.has_illegal_path_for_human(8));
}

#[test]
fn car_for_human_working_name_reads_latest_car_or_none() {
    // Working name: DriveCar/AddPerson car latch; None without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.car_for_human(7), None);
    let mut first = PolicePursuitRecord::new(7);
    first.apply_drive_car(Some(11));
    let mut second = PolicePursuitRecord::new(7);
    second.apply_drive_car(Some(13));
    state.records.push(first);
    state.records.push(second);
    assert_eq!(state.car_for_human(7), Some(13));
    assert_eq!(state.car_for_human(8), None);
}

#[test]
fn flags2_for_human_working_name_reads_latest_word_or_zero() {
    // Working name: inline-only flags2 read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.flags2_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.flags2 = SHVF2_CRASH;
    state.records.push(record);
    assert_eq!(state.flags2_for_human(7), SHVF2_CRASH);
    assert_eq!(state.flags2_for_human(8), 0);
}

#[test]
fn has_fire_for_human_working_name_reads_latest_bit_or_false() {
    // Working name: Firing SHVF_FIRE bit; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_fire_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.record_firing(1200);
    state.records.push(record);
    assert!(state.has_fire_for_human(7));
    assert!(!state.has_fire_for_human(8));
}

#[test]
fn has_boxing_for_human_working_name_reads_latest_bit_or_false() {
    // Working name: HumanBoxing SHVF_BOXING bit; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_boxing_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.record_boxing();
    state.records.push(record);
    assert!(state.has_boxing_for_human(7));
    assert!(!state.has_boxing_for_human(8));
}

#[test]
fn has_flags2_crash_for_human_working_name_reads_latest_bits_or_false() {
    // Working name: inline-only SHVF2_CRASH bits; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_flags2_crash_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.flags2 = SHVF2_CRASH;
    state.records.push(record);
    assert!(state.has_flags2_crash_for_human(7));
    assert!(!state.has_flags2_crash_for_human(8));
}

#[test]
fn pos_for_human_working_name_reads_latest_position_or_none() {
    // Working name: TestOverRed S_vector2 pos; None without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.pos_for_human(7), None);
    let mut record = PolicePursuitRecord::new(7);
    record.set_pos(1.5, -2.5);
    state.records.push(record);
    assert_eq!(state.pos_for_human(7), Some([1.5, -2.5]));
    assert_eq!(state.pos_for_human(8), None);
}

#[test]
fn hard_ram_for_human_working_name_reads_latest_latch_or_false() {
    // Working name: CarCollision hard_ram latch; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.hard_ram_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.set_hard_ram(true);
    state.records.push(record);
    assert!(state.hard_ram_for_human(7));
    assert!(!state.hard_ram_for_human(8));
}

#[test]
fn angry_count_for_human_working_name_counts_index_aligned_list() {
    // Working name: PocetNasranych lookup half; 0 without a record.
    let mut state = PoliceGameInitState::default();
    let empty: Vec<Vec<PoliceActorId>> = Vec::new();
    assert_eq!(state.angry_count_for_human(&empty, 7), 0);
    state.records.push(PolicePursuitRecord::new(7));
    state.records.push(PolicePursuitRecord::new(9));
    let angry = vec![vec![1, 2], vec![3]];
    assert_eq!(state.angry_count_for_human(&angry, 7), 2);
    assert_eq!(state.angry_count_for_human(&angry, 9), 1);
    assert_eq!(state.angry_count_for_human(&angry, 8), 0);
    // Past the shared prefix the lookup cannot reach the list.
    let short = vec![vec![1]];
    assert_eq!(state.angry_count_for_human(&short, 9), 0);
}

#[test]
fn angry_alive_count_for_human_working_name_counts_living_only() {
    // Working name: PocetNasranychZivych lookup half; 0 without a record.
    let mut state = PoliceGameInitState::default();
    let empty: Vec<Vec<PoliceActorId>> = Vec::new();
    assert_eq!(state.angry_alive_count_for_human(&empty, 7, |_| false), 0);
    state.records.push(PolicePursuitRecord::new(7));
    let angry = vec![vec![1, 2, 3]];
    assert_eq!(
        state.angry_alive_count_for_human(&angry, 7, |actor| actor == 2),
        2
    );
    assert_eq!(state.angry_alive_count_for_human(&angry, 8, |_| false), 0);
}

#[test]
fn pending_state_for_human_reads_latest_match_or_none() {
    // Working name: inline-only new_state read; NONE without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.pending_state_for_human(7), SHVSTATE_NONE);
    let mut record = PolicePursuitRecord::new(7);
    record.new_state = SHVSTATE_ARREST;
    state.records.push(record);
    assert_eq!(state.pending_state_for_human(7), SHVSTATE_ARREST);
}

#[test]
fn support_level_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only support_level read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.support_level_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.support_level = 2;
    state.records.push(record);
    assert_eq!(state.support_level_for_human(7), 2);
    assert_eq!(state.support_level_for_human(8), 0);
}

#[test]
fn wanted_time_for_human_reads_latest_match_or_cleared() {
    // Working name: inline-only wanted_time read; -1 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.wanted_time_for_human(7), -1);
    let mut first = PolicePursuitRecord::new(7);
    first.wanted_time = 20000;
    let mut second = PolicePursuitRecord::new(7);
    second.wanted_time = 40000;
    state.records.push(first);
    state.records.push(second);
    assert_eq!(state.wanted_time_for_human(7), 40000);
    assert_eq!(state.wanted_time_for_human(8), -1);
}

#[test]
fn wanted_time_start_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only wanted_time_start read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.wanted_time_start_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.wanted_time_start = 20000;
    state.records.push(record);
    assert_eq!(state.wanted_time_start_for_human(7), 20000);
    assert_eq!(state.wanted_time_start_for_human(8), 0);
}

#[test]
fn signal_time_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only signal_time read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.signal_time_for_human(7), 0);
    let mut first = PolicePursuitRecord::new(7);
    first.signal_time = 4000;
    let mut second = PolicePursuitRecord::new(7);
    second.signal_time = 8000;
    state.records.push(first);
    state.records.push(second);
    assert_eq!(state.signal_time_for_human(7), 8000);
}

#[test]
fn car_steal_time_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only car_steal_time read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.car_steal_time_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.record_car_steal();
    state.records.push(record);
    assert_eq!(state.car_steal_time_for_human(7), 5000);
    assert_eq!(state.car_steal_time_for_human(8), 0);
}

#[test]
fn illegal_path_time_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only illegal_path_time read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.illegal_path_time_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.illegal_path_time = 1200;
    state.records.push(record);
    assert_eq!(state.illegal_path_time_for_human(7), 1200);
}

#[test]
fn collision_time_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only collision_time read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.collision_time_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.collision_time = 4000;
    state.records.push(record);
    assert_eq!(state.collision_time_for_human(7), 4000);
}

#[test]
fn boxing_time_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only boxing_time read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.boxing_time_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.record_boxing();
    state.records.push(record);
    assert_eq!(state.boxing_time_for_human(7), 5000);
}

#[test]
fn hits_time_for_human_reads_latest_match_or_cleared() {
    // Working name: inline-only hits_time read; -1 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.hits_time_for_human(7), -1);
    let mut record = PolicePursuitRecord::new(7);
    record.hits_time = 5000;
    state.records.push(record);
    assert_eq!(state.hits_time_for_human(7), 5000);
}

#[test]
fn hits_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only hits read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.hits_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.hits = 3;
    state.records.push(record);
    assert_eq!(state.hits_for_human(7), 3);
    assert_eq!(state.hits_for_human(8), 0);
}

#[test]
fn reason_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only reason read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.reason_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.reason = 8;
    state.records.push(record);
    assert_eq!(state.reason_for_human(7), 8);
}

#[test]
fn run_over_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only run_over read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.run_over_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.record_run_over();
    record.record_run_over();
    state.records.push(record);
    assert_eq!(state.run_over_for_human(7), 2);
}

#[test]
fn known_car_for_human_reads_latest_match_or_none() {
    // Working name: inline-only known_car read; None without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.known_car_for_human(7), None);
    let mut record = PolicePursuitRecord::new(7);
    record.known_car = Some(11);
    state.records.push(record);
    assert_eq!(state.known_car_for_human(7), Some(11));
    assert_eq!(state.known_car_for_human(8), None);
}

#[test]
fn known_on_foot_for_human_reads_latest_match_or_false() {
    // Working name: inline-only known_on_foot read; false without a record.
    let mut state = PoliceGameInitState::default();
    assert!(!state.known_on_foot_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.known_on_foot = true;
    state.records.push(record);
    assert!(state.known_on_foot_for_human(7));
    assert!(!state.known_on_foot_for_human(8));
}

#[test]
fn rammed_car_for_human_reads_latest_match_or_zero() {
    // Working name: inline-only rammed_car read; 0 without a record.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.rammed_car_for_human(7), 0);
    let mut record = PolicePursuitRecord::new(7);
    record.rammed_car = 13;
    state.records.push(record);
    assert_eq!(state.rammed_car_for_human(7), 13);
}

#[test]
fn fire_flag_working_name_reads_bit() {
    // Working name: SHVF_FIRE 0x2; paired with record_firing.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_fire());
    record.record_firing(4000);
    assert!(record.has_fire());
    assert_eq!(record.fire_time(), 4000);
    record.flags &= !SHVF_FIRE;
    assert!(!record.has_fire());
}

#[test]
fn boxing_flag_working_name_reads_bit() {
    // Working name: SHVF_BOXING 0x200; paired with record_boxing.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_boxing());
    record.record_boxing();
    assert!(record.has_boxing());
    assert_eq!(record.boxing_time(), 5000);
}

#[test]
fn illegal_path_flag_working_name_reads_bit() {
    // Working name: SHVF_ILLEGAL_PATH 0x40; inline native use only.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_illegal_path());
    record.flags |= SHVF_ILLEGAL_PATH;
    assert!(record.has_illegal_path());
    record.flags &= !SHVF_ILLEGAL_PATH;
    assert!(!record.has_illegal_path());
}

#[test]
fn signal_mark_flag_working_name_reads_bit() {
    // Working name: SHVF_SIGNAL_MARK 0x1000; set by the signal-mark arm.
    let mut state = PoliceGameInitState {
        active: true,
        ..PoliceGameInitState::default()
    };
    state.records.push(PolicePursuitRecord::new(7));
    assert!(!state.records[0].has_signal_mark());
    state.apply_destroy_signal_mark(7);
    assert!(state.records[0].has_signal_mark());
}

#[test]
fn hit_policeman_flag_working_name_reads_bit() {
    // Working name: SHVF_HIT_POLICEMAN 0x2000; set by the hit arm.
    let mut state = PoliceGameInitState::default();
    state.records.push(PolicePursuitRecord::new(7));
    assert!(!state.records[0].has_hit_policeman());
    state.apply_hit_policeman(7);
    assert!(state.records[0].has_hit_policeman());
}

#[test]
fn flags2_crash_working_name_reads_any_bit() {
    // Working name: SHVF2_CRASH 0x38 on the second flag word.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.has_flags2_crash());
    record.flags2 |= 0x10;
    assert!(record.has_flags2_crash());
    record.flags2 &= !SHVF2_CRASH;
    assert!(!record.has_flags2_crash());
    assert_eq!(SHVF2_CRASH, 0x38);
}

#[test]
fn has_record_for_human_scans_back_to_front() {
    // Working name: existence half of the record lookups.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_record_for_human(7));
    state.records.push(PolicePursuitRecord::new(9));
    assert!(!state.has_record_for_human(7));
    assert!(state.has_record_for_human(9));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(state.has_record_for_human(7));
}

#[test]
fn is_do_rici_listed_tracks_admit_and_evict() {
    // Working name: membership half of the do_rici duplicate guard.
    let mut state = PoliceGameInitState::default();
    assert!(!state.is_do_rici_listed(11));
    assert!(state.admit_do_rici(11));
    assert!(state.is_do_rici_listed(11));
    assert!(!state.is_do_rici_listed(13));
    assert!(state.evict_do_rici(11));
    assert!(!state.is_do_rici_listed(11));
}

#[test]
fn is_temp_car_tracked_tracks_staged_cars() {
    // Working name: membership half of the temp_cars search.
    let mut state = PoliceGameInitState::default();
    assert!(!state.is_temp_car_tracked(40));
    state.temp_cars.push(40);
    state.temp_cars.push(41);
    assert!(state.is_temp_car_tracked(40));
    assert!(state.is_temp_car_tracked(41));
    assert!(!state.is_temp_car_tracked(42));
    assert!(state.free_my_temp_actor(40));
    assert!(!state.is_temp_car_tracked(40));
    assert!(state.is_temp_car_tracked(41));
}

#[test]
fn tick_decay_timers_clears_expired_latches_and_counts() {
    // Working name: Tick 0x49a300 records slice; inlined, no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.flags = SHVF_CRASH
        | SHVF_BOXING
        | SHVF_RED_LIGHT
        | SHVF_SIGNAL_MARK
        | SHVF_CAR_STEAL
        | SHVF_FIRE
        | SHVF_ILLEGAL_PATH;
    record.flags2 = SHVF2_CRASH;
    record.collision_time = 330;
    record.crash_time = 100;
    record.illegal_path_time = 4900;
    record.boxing_time = 500;
    record.signal_time = 500;
    record.car_steal_time = 500;
    record.fire_time = 500;
    record.hits_time = 400;
    record.hits = 2;
    let car = IllegalPathCarProbe {
        speed: 20.0,
        illegal_path: true,
    };
    record.tick_decay_timers(330, Some(car));
    assert_eq!(record.collision_time, 0);
    assert_eq!(record.flags & SHVF_CRASH, 0);
    assert_eq!(record.crash_time, 0);
    assert_eq!(record.flags2 & SHVF2_CRASH, 0);
    // 4900 + 330 clamps at 5000 with the bit kept.
    assert_eq!(record.illegal_path_time, 5000);
    assert_ne!(record.flags & SHVF_ILLEGAL_PATH, 0);
    assert_eq!(record.boxing_time, 170);
    assert_ne!(record.flags & SHVF_BOXING, 0);
    assert_eq!(record.signal_time, 170);
    assert_eq!(record.car_steal_time, 170);
    assert_eq!(record.fire_time, 170);
    assert_eq!(record.hits_time, 70);
    assert_eq!(record.hits, 2);
    // A lost illegal path clears the bit; over-long decays clear theirs;
    // a negative hits rest drops the count.
    record.tick_decay_timers(
        200,
        Some(IllegalPathCarProbe {
            speed: 20.0,
            illegal_path: false,
        }),
    );
    assert_eq!(record.flags & SHVF_ILLEGAL_PATH, 0);
    assert_eq!(record.boxing_time, 0);
    assert_eq!(record.flags & SHVF_BOXING, 0);
    assert_eq!(record.signal_time, 0);
    assert_eq!(record.flags & (SHVF_RED_LIGHT | SHVF_SIGNAL_MARK), 0);
    assert_eq!(record.car_steal_time, 0);
    assert_eq!(record.fire_time, 0);
    assert_eq!(record.flags & SHVF_FIRE, 0);
    assert_eq!(record.hits_time, -130);
    assert_eq!(record.hits, 0);
    // A null car clears the illegal-path pair outright.
    record.flags |= SHVF_ILLEGAL_PATH;
    record.illegal_path_time = 800;
    record.tick_decay_timers(330, None);
    assert_eq!(record.flags & SHVF_ILLEGAL_PATH, 0);
    assert_eq!(record.illegal_path_time, 0);
    // An exact-period rest keeps a zero hits count.
    record.hits_time = 330;
    record.hits = 4;
    record.tick_decay_timers(330, None);
    assert_eq!(record.hits_time, 0);
    assert_eq!(record.hits, 4);
}

#[test]
fn weapon_scan_sets_and_clears_weapon_bit() {
    // Working name: Tick 0x49a300 weapon scan; inlined, no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.apply_weapon_scan(4);
    assert_eq!(record.flags & SHVF_WEAPON, 0);
    for item in [5, 10, 15] {
        record.apply_weapon_scan(item);
        assert_ne!(record.flags & SHVF_WEAPON, 0);
    }
    record.apply_weapon_scan(16);
    assert_eq!(record.flags & SHVF_WEAPON, 0);
    // Other bits survive the clear arm.
    record.flags |= SHVF_SPEEDING;
    record.apply_weapon_scan(0);
    assert_eq!(record.flags & SHVF_SPEEDING, SHVF_SPEEDING);
    assert_eq!(record.flags & SHVF_WEAPON, 0);
}

#[test]
fn speeding_scan_sets_and_clears_speeding_bit() {
    // Working name: Tick 0x49a300 speeding scan; inlined, no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.apply_speeding_scan(None, 17.0);
    assert!(!record.is_speeding());
    record.apply_speeding_scan(Some(17.0), 17.0);
    assert!(!record.is_speeding());
    record.apply_speeding_scan(Some(17.5), 17.0);
    assert!(record.is_speeding());
    record.apply_speeding_scan(None, 17.0);
    assert!(!record.is_speeding());
}

#[test]
fn angry_admit_guards_duplicates() {
    // Working name: PS2 AddNasrany add half; no PC outline, no RVA.
    let mut list = vec![10u32, 20];
    assert!(!admit_angry_actor(&mut list, 10));
    assert_eq!(list, vec![10, 20]);
    assert!(admit_angry_actor(&mut list, 30));
    assert_eq!(list, vec![10, 20, 30]);
}

#[test]
fn angry_retain_drops_dead_with_swap_remove() {
    // Working name: Tick 0x49a300 dead-prune; inlined, no RVA claimed.
    let mut list = vec![10u32, 20, 30, 40];
    retain_living_angry(&mut list, |actor| actor == 20 || actor == 30);
    assert_eq!(list, vec![10, 40]);
    retain_living_angry(&mut list, |_| false);
    assert_eq!(list, vec![10, 40]);
    retain_living_angry(&mut list, |_| true);
    assert!(list.is_empty());
}

#[test]
fn wanted_clock_releases_clamps_and_refreshes() {
    // Working name: Tick 0x49a300 wanted slice; inlined, no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(
        record.update_wanted_clock(330, true, true),
        WantedClockAction::Steady
    );
    // A countdown past zero with nobody angry releases the human.
    let mut record = PolicePursuitRecord::new(7);
    record.state = 1;
    record.wanted_time = 200;
    assert_eq!(
        record.update_wanted_clock(330, true, false),
        WantedClockAction::Release
    );
    assert_eq!(record.wanted_time, -1);
    // An alerted countdown clamps the windows and stays steady.
    let mut record = PolicePursuitRecord::new(7);
    record.state = SHVSTATE_ARREST;
    record.alerted = true;
    record.wanted_time = 5000;
    record.fire_time = 5000;
    record.collision_time = 100;
    record.boxing_time = 3000;
    assert_eq!(
        record.update_wanted_clock(330, true, false),
        WantedClockAction::Steady
    );
    assert_eq!(record.wanted_time, 4670);
    assert_eq!(record.fire_time, 2000);
    assert_eq!(record.collision_time, 100);
    assert_eq!(record.boxing_time, 2000);
    // Alerted company refreshes the span from the state.
    let mut record = PolicePursuitRecord::new(7);
    record.state = SHVSTATE_ARREST;
    record.alerted = true;
    assert_eq!(
        record.update_wanted_clock(330, false, true),
        WantedClockAction::RefreshSchedule {
            announce_full_bar: true
        }
    );
    assert_eq!(record.wanted_time, 40000);
    assert_eq!(record.wanted_time_start, 40000);
    let mut record = PolicePursuitRecord::new(7);
    record.state = SHVSTATE_KILL;
    record.alerted = true;
    assert_eq!(
        record.update_wanted_clock(330, false, false),
        WantedClockAction::RefreshSchedule {
            announce_full_bar: false
        }
    );
    assert_eq!(record.wanted_time, 60000);
    assert_eq!(record.wanted_time_start, 60000);
    // Angry company without alert stays steady and keeps the span.
    let mut record = PolicePursuitRecord::new(7);
    record.state = 1;
    record.wanted_time = 7000;
    assert_eq!(
        record.update_wanted_clock(330, false, false),
        WantedClockAction::Steady
    );
    assert_eq!(record.wanted_time, 7000);
}

#[test]
fn player_progress_fraction_computes_hud_bar() {
    // Working name: Tick 0x49a300 HUD bar; inlined, no RVA claimed.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.player_progress_fraction(7), None);
    let mut record = PolicePursuitRecord::new(7);
    record.alerted = true;
    record.wanted_time = 10000;
    record.wanted_time_start = 20000;
    state.records.push(record);
    // Default timer is 0/200: left = 10000 - 0 over 20000 - 200.
    assert_eq!(
        state.player_progress_fraction(7),
        Some(10000.0f32 / 19800.0f32)
    );
    // A record at its start reports full; other humans report none.
    state.records[0].wanted_time = 20000;
    assert_eq!(state.player_progress_fraction(7), Some(1.0));
    assert_eq!(state.player_progress_fraction(9), None);
    // A non-alerted player record reports none.
    state.records[0].alerted = false;
    assert_eq!(state.player_progress_fraction(7), None);
    // A negative rest clamps at zero over a span floored at one.
    state.records[0].alerted = true;
    state.records[0].wanted_time = -50;
    state.records[0].wanted_time_start = 100;
    assert_eq!(state.player_progress_fraction(7), Some(0.0));
}

#[test]
fn pending_raise_speeding_splits_arrest_and_level_one() {
    // Working name: CreateShvestkyTest speeding arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.raise_pending_for_speeding(Some(30.0), 28.0);
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.flags |= SHVF_SPEEDING;
    record.raise_pending_for_speeding(None, 28.0);
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.raise_pending_for_speeding(Some(20.0), 28.0);
    assert_eq!(record.new_state, 1);
    assert_eq!(record.reason, 2);
    record.raise_pending_for_speeding(Some(30.0), 28.0);
    assert_eq!(record.new_state, SHVSTATE_ARREST);
    assert_eq!(record.reason, 2);
    // A higher pending state never steps down.
    record.new_state = SHVSTATE_KILL;
    record.reason = 9;
    record.raise_pending_for_speeding(Some(20.0), 28.0);
    assert_eq!(record.new_state, SHVSTATE_KILL);
    assert_eq!(record.reason, 9);
}

#[test]
fn pending_raise_weapon_needs_range_aim_and_seat() {
    // Working name: CreateShvestkyTest weapon arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_WEAPON;
    record.raise_pending_for_weapon(false, false, false, 0, 0);
    assert_eq!(record.new_state, SHVSTATE_ARREST);
    assert_eq!(record.reason, 0);
    // A raised state blocks the arm.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_WEAPON;
    record.new_state = 1;
    record.raise_pending_for_weapon(false, false, false, 0, 0);
    assert_eq!(record.new_state, 1);
    // A non-ACTOR_CAR car and an unaimed hand raise nothing.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_WEAPON;
    record.raise_pending_for_weapon(true, false, true, 0, 6);
    assert_eq!(record.new_state, SHVSTATE_NONE);
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_WEAPON;
    record.raise_pending_for_weapon(true, true, false, 0, 6);
    assert_eq!(record.new_state, SHVSTATE_NONE);
    // The driver seat takes 6-9; a taken seat takes 6-14.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_WEAPON;
    record.raise_pending_for_weapon(true, true, true, 0, 9);
    assert_eq!(record.new_state, SHVSTATE_ARREST);
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_WEAPON;
    record.raise_pending_for_weapon(true, true, true, 0, 10);
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.raise_pending_for_weapon(true, true, true, 1, 10);
    assert_eq!(record.new_state, SHVSTATE_ARREST);
}

#[test]
fn pending_raise_car_steal_takes_arrest_once() {
    // Working name: CreateShvestkyTest car-steal arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.raise_pending_for_car_steal();
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.flags |= SHVF_CAR_STEAL;
    record.raise_pending_for_car_steal();
    assert_eq!((record.new_state, record.reason), (SHVSTATE_ARREST, 7));
    record.new_state = SHVSTATE_KILL;
    record.raise_pending_for_car_steal();
    assert_eq!(record.new_state, SHVSTATE_KILL);
}

#[test]
fn pending_raise_illegal_path_needs_time_past_5800() {
    // Working name: CreateShvestkyTest illegal-path arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_ILLEGAL_PATH;
    record.illegal_path_time = 5800;
    record.raise_pending_for_illegal_path();
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.illegal_path_time = 5801;
    record.raise_pending_for_illegal_path();
    assert_eq!((record.new_state, record.reason), (1, 4));
    record.new_state = SHVSTATE_ARREST;
    record.raise_pending_for_illegal_path();
    assert_eq!(record.new_state, SHVSTATE_ARREST);
}

#[test]
fn pending_raise_force_arrest_takes_arrest_without_reason() {
    // Working name: CreateShvestkyTest force-arrest arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.raise_pending_for_force_arrest();
    assert_eq!(record.new_state, SHVSTATE_NONE);
    record.flags |= SHVF_FORCE_ARREST;
    record.raise_pending_for_force_arrest();
    assert_eq!(record.new_state, SHVSTATE_ARREST);
    assert_eq!(record.reason, 0);
}

#[test]
fn pending_raise_hit_policeman_takes_kill() {
    // Working name: CreateShvestkyTest patrolman-hit arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_HIT_POLICEMAN;
    record.raise_pending_for_hit_policeman();
    assert_eq!((record.new_state, record.reason), (SHVSTATE_KILL, 9));
    record.reason = 0;
    record.raise_pending_for_hit_policeman();
    assert_eq!(record.new_state, SHVSTATE_KILL);
    assert_eq!(record.reason, 0);
}

#[test]
fn pending_raise_ram_splits_hard_and_soft() {
    // Working name: CreateShvestkyTest police-ram arm; no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_RAM_POLICE_CAR;
    record.raise_pending_for_ram_police_car(false);
    assert_eq!((record.new_state, record.reason), (1, 0xa));
    let mut record = PolicePursuitRecord::new(7);
    record.flags |= SHVF_RAM_POLICE_CAR;
    record.raise_pending_for_ram_police_car(true);
    assert_eq!((record.new_state, record.reason), (SHVSTATE_ARREST, 0xa));
    record.new_state = SHVSTATE_KILL;
    record.reason = 9;
    record.raise_pending_for_ram_police_car(true);
    assert_eq!((record.new_state, record.reason), (SHVSTATE_KILL, 9));
}

#[test]
fn registry_presence_and_indexed_reads_use_stored_order() {
    // Working names: inline emptiness/indexed reads; no RVA claimed.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_record());
    assert_eq!(state.record_human_at(0), None);
    assert_eq!(state.do_rici_actor_at(0), None);
    assert_eq!(state.temp_car_at(0), None);
    assert_eq!(state.road_block_car_free_at(0), None);
    state.records.push(PolicePursuitRecord::new(7));
    state.records.push(PolicePursuitRecord::new(9));
    state.do_rici_actors.push(11);
    state.do_rici_actors.push(13);
    state.temp_cars.push(21);
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 31,
        free: true,
    });
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 33,
        free: false,
    });
    assert!(state.has_any_record());
    assert_eq!(state.record_human_at(0), Some(7));
    assert_eq!(state.record_human_at(1), Some(9));
    assert_eq!(state.record_human_at(2), None);
    assert_eq!(state.do_rici_actor_at(0), Some(11));
    assert_eq!(state.do_rici_actor_at(1), Some(13));
    assert_eq!(state.do_rici_actor_at(2), None);
    assert_eq!(state.temp_car_at(0), Some(21));
    assert_eq!(state.temp_car_at(1), None);
    assert_eq!(state.road_block_car_free_at(0), Some(true));
    assert_eq!(state.road_block_car_free_at(1), Some(false));
    assert_eq!(state.road_block_car_free_at(2), None);
}

#[test]
fn chase_list_admit_evict_mirrors_do_rici_guards() {
    // Working names: tracked chase-list admit/evict; no RVA claimed.
    let mut chases = SledovackaState::new();
    assert!(chases.admit_chase_car(7));
    assert!(!chases.admit_chase_car(7));
    assert!(chases.admit_chase_car(9));
    assert_eq!(chases.chase_car_count(), 2);
    assert!(chases.sledovacka_has_car(7));
    assert!(chases.evict_chase_car(7));
    assert!(!chases.sledovacka_has_car(7));
    assert!(!chases.evict_chase_car(7));
    assert!(!chases.evict_chase_car(42));
    assert_eq!(chases.chase_car_count(), 1);
    chases.apply_done();
    assert_eq!(chases.chase_car_count(), 0);
}

#[test]
fn record_state_predicates_read_stored_state_word() {
    // Working names: inline SHVSTATE_* reads (C_shvestky.h:34-37); no
    // RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.is_arrest_state());
    assert!(!record.is_kill_state());
    assert!(!record.has_filed_state());
    record.state = SHVSTATE_ARREST;
    assert!(record.is_arrest_state());
    assert!(!record.is_kill_state());
    assert!(record.has_filed_state());
    record.state = SHVSTATE_KILL;
    assert!(!record.is_arrest_state());
    assert!(record.is_kill_state());
    assert!(record.has_filed_state());
    record.state = 1;
    assert!(!record.is_arrest_state());
    assert!(!record.is_kill_state());
    assert!(record.has_filed_state());
}

#[test]
fn record_pending_predicates_read_stored_latch() {
    // Working names: inline new_state latch reads (C_shvestky.h:82); no
    // RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.is_pending_arrest());
    assert!(!record.is_pending_kill());
    assert!(!record.has_pending_state());
    record.new_state = SHVSTATE_ARREST;
    assert!(record.is_pending_arrest());
    assert!(!record.is_pending_kill());
    assert!(record.has_pending_state());
    record.new_state = SHVSTATE_KILL;
    assert!(!record.is_pending_arrest());
    assert!(record.is_pending_kill());
    assert!(record.has_pending_state());
    record.new_state = 1;
    assert!(!record.is_pending_arrest());
    assert!(!record.is_pending_kill());
    assert!(record.has_pending_state());
}

#[test]
fn manager_state_predicates_scan_back_to_front() {
    // Working names: back-to-front record scan, false without a record;
    // no RVA claimed.
    let mut state = PoliceGameInitState::default();
    assert!(!state.is_arrest_state_for_human(7));
    assert!(!state.is_kill_state_for_human(7));
    assert!(!state.has_filed_state_for_human(7));
    assert!(!state.is_pending_arrest_for_human(7));
    assert!(!state.is_pending_kill_for_human(7));
    assert!(!state.has_pending_state_for_human(7));
    let mut first = PolicePursuitRecord::new(7);
    first.state = SHVSTATE_ARREST;
    first.new_state = SHVSTATE_ARREST;
    let mut second = PolicePursuitRecord::new(7);
    second.state = SHVSTATE_KILL;
    second.new_state = SHVSTATE_KILL;
    state.records.push(first);
    state.records.push(second);
    assert!(!state.is_arrest_state_for_human(7));
    assert!(state.is_kill_state_for_human(7));
    assert!(state.has_filed_state_for_human(7));
    assert!(!state.is_pending_arrest_for_human(7));
    assert!(state.is_pending_kill_for_human(7));
    assert!(state.has_pending_state_for_human(7));
    assert!(!state.is_arrest_state_for_human(9));
}

#[test]
fn manager_any_alerted_scans_all_records() {
    // Working name: inline alerted scan (C_shvestky.h:90-91); no RVA
    // claimed.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_alerted());
    let mut first = PolicePursuitRecord::new(7);
    first.alerted = false;
    state.records.push(first);
    assert!(!state.has_any_alerted());
    let mut second = PolicePursuitRecord::new(9);
    second.alerted = true;
    state.records.push(second);
    assert!(state.has_any_alerted());
}

#[test]
fn red_light_pending_sets_flag_clamps_time_and_reason() {
    // Working name: TestOverRed arm (C_shvestky.cpp:516-524); no RVA claimed.
    let mut record = PolicePursuitRecord::new(7);
    record.raise_pending_for_red_light();
    assert_ne!(record.flags & SHVF_RED_LIGHT, 0);
    assert_eq!(record.signal_time(), 4000);
    assert_eq!(record.pending_state(), 1);
    assert_eq!(record.reason(), 6);
    // Clamp at 10000 and keep a raised latch.
    record.signal_time = 9000;
    record.new_state = SHVSTATE_ARREST;
    record.reason = 0;
    record.raise_pending_for_red_light();
    assert_eq!(record.signal_time(), 10000);
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
    assert_eq!(record.reason(), 0);
}

#[test]
fn repeated_offenses_pending_takes_arrest_at_three() {
    // Working name: CreateShvestkyTest arm (C_shvestky.cpp:638-639); no RVA.
    let mut record = PolicePursuitRecord::new(7);
    record.new_state = 1;
    record.offenses = 2;
    record.raise_pending_for_repeated_offenses();
    assert_eq!(record.pending_state(), 1);
    record.offenses = 3;
    record.raise_pending_for_repeated_offenses();
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
    // Below level 1 the arm does nothing.
    let mut low = PolicePursuitRecord::new(8);
    low.offenses = 9;
    low.raise_pending_for_repeated_offenses();
    assert_eq!(low.pending_state(), SHVSTATE_NONE);
}

#[test]
fn police_car_guard_clears_level_one_latch() {
    // Working name: CreateShvestkyTest guard (C_shvestky.cpp:635-637); no RVA.
    let mut record = PolicePursuitRecord::new(7);
    record.new_state = 1;
    record.state = SHVSTATE_NONE;
    record.clear_pending_for_police_car(true, true);
    assert_eq!(record.pending_state(), SHVSTATE_NONE);
    // Arrest state, missing car, or civil car keep the latch.
    let mut kept = PolicePursuitRecord::new(8);
    kept.new_state = 1;
    kept.state = SHVSTATE_ARREST;
    kept.clear_pending_for_police_car(true, true);
    assert_eq!(kept.pending_state(), 1);
    let mut no_car = PolicePursuitRecord::new(9);
    no_car.new_state = 1;
    no_car.clear_pending_for_police_car(false, true);
    assert_eq!(no_car.pending_state(), 1);
    let mut civil = PolicePursuitRecord::new(11);
    civil.new_state = 1;
    civil.clear_pending_for_police_car(true, false);
    assert_eq!(civil.pending_state(), 1);
}

#[test]
fn clear_pending_state_drops_latch() {
    // Working name: CreateShvestkyTest tail (C_shvestky.cpp:742); no RVA.
    let mut record = PolicePursuitRecord::new(7);
    record.new_state = SHVSTATE_KILL;
    record.clear_pending_state();
    assert_eq!(record.pending_state(), SHVSTATE_NONE);
    assert_eq!(record.status_word(), SHVSTATE_NONE);
}

#[test]
fn record_pos_round_trips_exact_bits() {
    // Working name: S_shvestky pos (+0x34); inline TestOverRed only.
    let mut record = PolicePursuitRecord::new(7);
    assert_eq!(record.pos(), [0.0, 0.0]);
    record.set_pos(10.5, -3.25);
    assert_eq!(record.pos(), [10.5, -3.25]);
    assert_eq!(record.pos_x_bits, 10.5f32.to_bits());
    assert_eq!(record.pos_z_bits, (-3.25f32).to_bits());
}

#[test]
fn hard_ram_latch_stages_collision_owner_value() {
    // Working name: S_shvestky hard_ram (+0x6c); CarCollision owner.
    let mut record = PolicePursuitRecord::new(7);
    assert!(!record.is_hard_ram());
    record.set_hard_ram(true);
    assert!(record.is_hard_ram());
    record.set_hard_ram(false);
    assert!(!record.is_hard_ram());
    // The police-ram arm reads the staged latch value.
    record.flags |= SHVF_RAM_POLICE_CAR;
    record.set_hard_ram(true);
    record.raise_pending_for_ram_police_car(record.is_hard_ram());
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
}

#[test]
fn unknown_ac_flag_preserved_by_game_init() {
    // Working name: +0xac flag; C_game::Init owner, GameInit preserves.
    let mut state = PoliceGameInitState::default();
    assert!(!state.is_unknown_ac());
    state.set_unknown_ac(true);
    assert!(state.is_unknown_ac());
    state.apply_game_init();
    assert!(state.is_unknown_ac());
    state.set_unknown_ac(false);
    assert!(!state.is_unknown_ac());
}

#[test]
fn bridge_node_count_has_and_admit_use_back_to_front() {
    // Working names: bridge_nodes (+0x9c); TestOverRed scan shape.
    let mut nodes: Vec<u16> = Vec::new();
    assert_eq!(bridge_node_count(&nodes), 0);
    assert!(!has_bridge_node(&nodes, 12));
    assert!(admit_bridge_node(&mut nodes, 12));
    assert!(!admit_bridge_node(&mut nodes, 12));
    assert!(admit_bridge_node(&mut nodes, 34));
    assert_eq!(bridge_node_count(&nodes), 2);
    assert!(has_bridge_node(&nodes, 12));
    assert!(has_bridge_node(&nodes, 34));
    assert!(!has_bridge_node(&nodes, 56));
}

#[test]
fn release_preserves_pos_and_hard_ram_latches() {
    // Working names: pos/hard_ram are TestOverRed/CarCollision latches,
    // outside the ReleaseWantedHuman clear list.
    let mut records = vec![PolicePursuitRecord::new(7)];
    records[0].set_pos(1.0, 2.0);
    records[0].set_hard_ram(true);
    assert!(release_wanted_human(&mut records, 7, 9, false, false));
    assert_eq!(records[0].pos(), [1.0, 2.0]);
    assert!(records[0].is_hard_ram());
    assert_eq!(records[0].status_word(), SHVSTATE_NONE);
}

#[test]
fn new_record_clears_pos_and_hard_ram() {
    // Working name: AddPerson clears the record (pos/hard_ram start zero).
    let record = PolicePursuitRecord::new(7);
    assert_eq!(record.pos(), [0.0, 0.0]);
    assert!(!record.is_hard_ram());
    assert_eq!(record.pos_x_bits, 0);
    assert_eq!(record.pos_z_bits, 0);
}

#[test]
fn game_init_leaves_unknown_ac_alone() {
    // Working name: GameInit 0x499cd0 never stores +0xac.
    let mut state = PoliceGameInitState::default();
    state.set_unknown_ac(true);
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 6,
        free: true,
    });
    state.apply_game_init();
    assert!(state.is_unknown_ac());
    assert_eq!(state.road_block_enemy_count(), 1);
}

#[test]
fn bridge_admit_keeps_first_staged_order() {
    // Working name: duplicate guard keeps stored order.
    let mut nodes = vec![5u16, 9];
    assert!(!admit_bridge_node(&mut nodes, 5));
    assert!(admit_bridge_node(&mut nodes, 11));
    assert_eq!(nodes, vec![5, 9, 11]);
    assert_eq!(bridge_node_count(&nodes), 3);
}

#[test]
fn combined_pending_arms_respect_order() {
    // Working names: red-light then repeat-offense then police-car guard.
    let mut record = PolicePursuitRecord::new(7);
    record.raise_pending_for_red_light();
    assert_eq!(record.pending_state(), 1);
    record.offenses = 3;
    record.raise_pending_for_repeated_offenses();
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
    record.clear_pending_for_police_car(true, true);
    assert_eq!(record.pending_state(), SHVSTATE_ARREST);
    record.clear_pending_state();
    assert_eq!(record.pending_state(), SHVSTATE_NONE);
}

#[test]
fn road_block_indexed_free_marks_read_each_list() {
    // Working names: indexed free reads; no dedicated native getters.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.road_block_iris_free_at(0), None);
    assert_eq!(state.road_block_enemy_free_at(0), None);
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 1,
        free: true,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 2,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 3,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 4,
        free: true,
    });
    assert_eq!(state.road_block_iris_free_at(0), Some(true));
    assert_eq!(state.road_block_iris_free_at(1), Some(false));
    assert_eq!(state.road_block_iris_free_at(2), None);
    assert_eq!(state.road_block_enemy_free_at(0), Some(false));
    assert_eq!(state.road_block_enemy_free_at(1), Some(true));
    assert_eq!(state.road_block_enemy_free_at(2), None);
}

#[test]
fn road_block_indexed_actors_read_stored_order() {
    // Working names: indexed actor reads; no dedicated native getters.
    let mut state = PoliceGameInitState::default();
    assert_eq!(state.road_block_car_actor_at(0), None);
    assert_eq!(state.road_block_iris_actor_at(0), None);
    assert_eq!(state.road_block_enemy_actor_at(0), None);
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 11,
        free: true,
    });
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 12,
        free: false,
    });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 21,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 31,
        free: true,
    });
    assert_eq!(state.road_block_car_actor_at(0), Some(11));
    assert_eq!(state.road_block_car_actor_at(1), Some(12));
    assert_eq!(state.road_block_car_actor_at(2), None);
    assert_eq!(state.road_block_iris_actor_at(0), Some(21));
    assert_eq!(state.road_block_iris_actor_at(1), None);
    assert_eq!(state.road_block_enemy_actor_at(0), Some(31));
    assert_eq!(state.road_block_enemy_actor_at(1), None);
}

#[test]
fn has_any_do_rici_actor_reports_list_presence() {
    // Working name: do_rici_actors size tested inline natively.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_do_rici_actor());
    assert!(state.admit_do_rici(7));
    assert!(state.has_any_do_rici_actor());
    assert!(state.evict_do_rici(7));
    assert!(!state.has_any_do_rici_actor());
}

#[test]
fn has_any_temp_car_reports_tracking_presence() {
    // Working name: temp_cars size tested inline natively.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_temp_car());
    state.temp_cars.push(41);
    assert!(state.has_any_temp_car());
    assert!(state.is_temp_car_tracked(41));
    state.temp_cars.clear();
    assert!(!state.has_any_temp_car());
}

#[test]
fn has_any_free_road_block_car_reports_free_mark() {
    // Working name: free-mark scan; no dedicated nonzero getter.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_free_road_block_car());
    state.road_block_cars.push(PoliceRoadBlockCar {
        car: 1,
        free: false,
    });
    assert!(!state.has_any_free_road_block_car());
    state
        .road_block_cars
        .push(PoliceRoadBlockCar { car: 2, free: true });
    assert!(state.has_any_free_road_block_car());
}

#[test]
fn has_any_free_road_block_iris_reports_free_mark() {
    // Working name: free-mark scan; no dedicated nonzero getter.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_free_road_block_iris());
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 1,
        free: false,
    });
    assert!(!state.has_any_free_road_block_iris());
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 2,
        free: true,
    });
    assert!(state.has_any_free_road_block_iris());
}

#[test]
fn has_any_free_road_block_enemy_reports_free_mark() {
    // Working name: free-mark scan; only the count has an outline.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_free_road_block_enemy());
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 1,
        free: false,
    });
    assert!(!state.has_any_free_road_block_enemy());
    assert_eq!(state.count_free_road_block_enemies(), 0);
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 2,
        free: true,
    });
    assert!(state.has_any_free_road_block_enemy());
    assert_eq!(state.count_free_road_block_enemies(), 1);
}

#[test]
fn has_any_block_way_reports_filed_flag() {
    // Working name: block_way read inline in Tick; no dedicated getter.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_block_way());
    let mut record = PolicePursuitRecord::new(7);
    state.records.push(record.clone());
    assert!(!state.has_any_block_way());
    record.block_way = true;
    state.records[0] = record;
    assert!(state.has_any_block_way());
}

#[test]
fn has_support_level_for_human_reports_nonzero() {
    // Working name: support_level nonzero test; no dedicated getter.
    let mut state = PoliceGameInitState {
        active: true,
        ..PoliceGameInitState::default()
    };
    assert!(!state.has_support_level_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    state.records.push(record.clone());
    assert!(!state.has_support_level_for_human(7));
    record.support_level = 2;
    state.records[0] = record;
    assert!(state.has_support_level_for_human(7));
    assert_eq!(state.support_level_for_human(7), 2);
    assert!(!state.has_support_level_for_human(9));
}

#[test]
fn has_reason_for_human_reports_nonzero() {
    // Working name: reason nonzero test; flag arms write it inline.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_reason_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    state.records.push(record.clone());
    assert!(!state.has_reason_for_human(7));
    record.reason = 8;
    state.records[0] = record;
    assert!(state.has_reason_for_human(7));
    assert_eq!(state.reason_for_human(7), 8);
    assert!(!state.has_reason_for_human(9));
}

#[test]
fn has_run_over_for_human_reports_nonzero() {
    // Working name: run_over nonzero test; NextNaSrackySoudruh owns it.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_run_over_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    state.records.push(record.clone());
    assert!(!state.has_run_over_for_human(7));
    record.record_run_over();
    state.records[0] = record;
    assert!(state.has_run_over_for_human(7));
    assert_eq!(state.run_over_for_human(7), 1);
    assert!(!state.has_run_over_for_human(9));
}

#[test]
fn is_state_one_for_human_matches_level_one_only() {
    // Working name: state == 1 (SHVSTATE_1); compared inline natively.
    let mut state = PoliceGameInitState::default();
    assert!(!state.is_state_one_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    record.state = 1;
    state.records.push(record);
    assert!(state.is_state_one_for_human(7));
    assert!(!state.is_arrest_state_for_human(7));
    assert!(!state.is_kill_state_for_human(7));
    let mut arrest = PolicePursuitRecord::new(8);
    arrest.state = SHVSTATE_ARREST;
    state.records.push(arrest);
    assert!(!state.is_state_one_for_human(8));
    assert!(!state.is_state_one_for_human(9));
}

#[test]
fn road_block_indexed_reads_stay_independent_across_lists() {
    // Working names: each list keeps its own stored order and flags.
    let mut state = PoliceGameInitState::default();
    state
        .road_block_cars
        .push(PoliceRoadBlockCar { car: 1, free: true });
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 2,
        free: false,
    });
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 3,
        free: true,
    });
    assert_eq!(state.road_block_car_free_at(0), Some(true));
    assert_eq!(state.road_block_iris_free_at(0), Some(false));
    assert_eq!(state.road_block_enemy_free_at(0), Some(true));
    assert_eq!(state.road_block_car_actor_at(0), Some(1));
    assert_eq!(state.road_block_iris_actor_at(0), Some(2));
    assert_eq!(state.road_block_enemy_actor_at(0), Some(3));
    assert!(state.has_any_free_road_block_car());
    assert!(!state.has_any_free_road_block_iris());
    assert!(state.has_any_free_road_block_enemy());
}

#[test]
fn per_human_nonzero_flags_default_to_absent() {
    // Working names: 0/false without a record for support/reason/run-over.
    let state = PoliceGameInitState::default();
    assert_eq!(state.support_level_for_human(7), 0);
    assert_eq!(state.reason_for_human(7), 0);
    assert_eq!(state.run_over_for_human(7), 0);
    assert!(!state.has_support_level_for_human(7));
    assert!(!state.has_reason_for_human(7));
    assert!(!state.has_run_over_for_human(7));
    assert!(!state.is_state_one_for_human(7));
}

#[test]
fn empty_state_reports_no_presence_flags() {
    // Working names: every new presence flag starts absent.
    let state = PoliceGameInitState::default();
    assert!(!state.has_any_record());
    assert!(!state.has_any_alerted());
    assert!(!state.has_any_do_rici_actor());
    assert!(!state.has_any_temp_car());
    assert!(!state.has_any_block_way());
    assert!(!state.has_any_free_road_block_car());
    assert!(!state.has_any_free_road_block_iris());
    assert!(!state.has_any_free_road_block_enemy());
}

#[test]
fn has_road_block_cars_working_name_tracks_nonempty() {
    // Working name: road_block_cars (+0x4c) nonempty; inline size test.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_road_block_cars());
    state
        .road_block_cars
        .push(PoliceRoadBlockCar { car: 1, free: true });
    assert!(state.has_road_block_cars());
    state.road_block_cars.clear();
    assert!(!state.has_road_block_cars());
}

#[test]
fn has_road_block_irises_working_name_tracks_nonempty() {
    // Working name: road_block_irises (+0x5c) nonempty; inline size test.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_road_block_irises());
    state.road_block_irises.push(PoliceRoadBlockIris {
        actor: 2,
        free: false,
    });
    assert!(state.has_road_block_irises());
    state.road_block_irises.clear();
    assert!(!state.has_road_block_irises());
}

#[test]
fn has_road_block_enemies_working_name_tracks_nonempty() {
    // Working name: road_block_enemies (+0x6c) nonempty; inline size test.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_road_block_enemies());
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 3,
        free: true,
    });
    assert!(state.has_road_block_enemies());
    state.road_block_enemies.clear();
    assert!(!state.has_road_block_enemies());
}

#[test]
fn has_angry_for_human_working_name_tracks_index_aligned_list() {
    // Working name: nasrany nonempty for the human; Tick inline size test.
    let mut state = PoliceGameInitState::default();
    state.records.push(PolicePursuitRecord::new(7));
    state.records.push(PolicePursuitRecord::new(9));
    let angry: Vec<Vec<PoliceActorId>> = vec![vec![], vec![]];
    assert!(!state.has_angry_for_human(&angry, 7));
    assert!(!state.has_angry_for_human(&angry, 9));
    let angry: Vec<Vec<PoliceActorId>> = vec![vec![11], vec![]];
    assert!(state.has_angry_for_human(&angry, 7));
    assert!(!state.has_angry_for_human(&angry, 9));
    assert!(!state.has_angry_for_human(&angry, 99));
    assert!(!state.has_angry_for_human(&[], 7));
}

#[test]
fn has_offenses_for_human_working_name_tracks_nonzero() {
    // Working name: offenses nonzero test; repeat-offense arm reads it.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_offenses_for_human(7));
    state.records.push(PolicePursuitRecord::new(7));
    assert!(!state.has_offenses_for_human(7));
    state.records[0].offenses = 2;
    assert!(state.has_offenses_for_human(7));
    assert_eq!(state.offenses_for_human(7), 2);
    assert!(!state.has_offenses_for_human(9));
}

#[test]
fn has_car_for_human_working_name_tracks_record_car() {
    // Working name: record car Some test; Tick null test inline.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_car_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    state.records.push(record.clone());
    assert!(!state.has_car_for_human(7));
    record.car = Some(11);
    state.records[0] = record;
    assert!(state.has_car_for_human(7));
    assert_eq!(state.car_for_human(7), Some(11));
    assert!(!state.has_car_for_human(9));
}

#[test]
fn has_known_car_for_human_working_name_tracks_filed_car() {
    // Working name: known_car Some test; CreateShvestkyTest compares it.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_known_car_for_human(7));
    let mut record = PolicePursuitRecord::new(7);
    state.records.push(record.clone());
    assert!(!state.has_known_car_for_human(7));
    record.known_car = Some(13);
    state.records[0] = record;
    assert!(state.has_known_car_for_human(7));
    assert_eq!(state.known_car_for_human(7), Some(13));
    assert!(!state.has_known_car_for_human(9));
}

struct MockDiscardHost {
    temp_drivers: Vec<PoliceActorId>,
    invalidated: Vec<PoliceActorId>,
    removed_temp: Vec<PoliceActorId>,
}

impl DiscardAngryDriversHost for MockDiscardHost {
    fn is_temp_driver_entity(&self, actor: PoliceActorId) -> bool {
        self.temp_drivers.contains(&actor)
    }
    fn global_del_nasrany(&mut self, _actor: PoliceActorId) {}
    fn invalidate_actor(&mut self, actor: PoliceActorId) {
        self.invalidated.push(actor);
    }
    fn remove_temporary_actor(&mut self, actor: PoliceActorId) {
        self.removed_temp.push(actor);
    }
}

#[test]
fn rva_9ede0_discard_angry_drivers_evicts_temp_drivers_in_native_order() {
    // C_shvestky::ZlikvidujVsechnyNasraneVyhozeneCuraky GAME RVA 0x9ede0 (VA 0x49ede0).
    assert_eq!(DISCARD_ANGRY_DRIVERS_ENTRY, 0x49ede0);
    let mut state = PoliceGameInitState::default();
    state.admit_do_rici(10); // temp driver, not police-owned -> double invalidate + remove_temp
    state.admit_do_rici(20); // not a temp driver -> kept
    state.admit_do_rici(30); // temp driver, road-block enemy -> freed without remove_temp
    state.road_block_enemies.push(PoliceRoadBlockEnemy {
        actor: 30,
        free: false,
    });
    let mut angry = vec![vec![10, 20, 30]];
    let mut host = MockDiscardHost {
        temp_drivers: vec![10, 30],
        invalidated: Vec::new(),
        removed_temp: Vec::new(),
    };
    let evicted = discard_angry_drivers(&mut state, &mut angry, &mut host);
    assert_eq!(evicted, 2);
    assert_eq!(state.do_rici_actor_count(), 1);
    assert!(state.is_do_rici_listed(20));
    assert_eq!(angry[0], vec![20]);
    assert_eq!(host.invalidated, vec![10, 10, 30]);
    assert_eq!(host.removed_temp, vec![10]);
    assert!(state.road_block_enemies[0].free);
}

#[test]
fn rva_9d260_report_police_car_theft_notifies_when_occupied_and_angry() {
    // C_shvestky::CorujuPoldumMasinu GAME RVA 0x9d260 (VA 0x49d260).
    assert_eq!(POLICE_CAR_THEFT_ENTRY, 0x49d260);
    let mut state = PoliceGameInitState::default();
    assert!(state.apply_set_active(true, 980000, false));
    assert!(state.add_person(7, None));
    let angry = vec![vec![55]];
    let mut called = None;
    assert!(!report_police_car_theft(
        &state,
        &angry,
        7,
        11,
        &[None, None],
        |h, c, flag| called = Some((h, c, flag))
    ));
    assert!(called.is_none());
    assert!(report_police_car_theft(
        &state,
        &angry,
        7,
        11,
        &[Some(55), None],
        |h, c, flag| called = Some((h, c, flag))
    ));
    assert_eq!(called, Some((7, None, true)));
}

#[test]
fn rva_a8790_remove_gone_chase_car_clears_chases_and_refs() {
    // C_sledovacka::VypicujMiToyotu GAME RVA 0xa8790 (VA 0x4a8790).
    assert_eq!(SLEDOVACKA_REMOVE_GONE_CAR_ENTRY, 0x4a8790);
    let mut state = ChaseSledovackaState::new();
    let mut host = MockChaseHarness::new();
    assert!(sledovacka_add_car_hunt(
        &mut state,
        5,
        None,
        0,
        10,
        [100.0, 0.0, 0.0],
        1.0,
        &mut host
    ));
    sledovacka_remove_gone_car(&mut state, 5, &mut host);
    assert!(!state.has_car(ActorReferenceId::from_existing(5)));
}

#[test]
fn rva_a8940_a8a50_a8fa0_savegame_roundtrip_via_police_state_wrappers() {
    // C_sledovacka::SaveGameGetSize (0x4a8940), SaveGameSave (0x4a8a50), SaveGameLoad (0x4a8fa0).
    assert_eq!(SLEDOVACKA_SAVE_SIZE_ENTRY, 0x4a8940);
    assert_eq!(SLEDOVACKA_SAVE_SAVE_ENTRY, 0x4a8a50);
    assert_eq!(SLEDOVACKA_SAVE_LOAD_ENTRY, 0x4a8fa0);
    let roads = make_test_roads();
    let mut state = ChaseSledovackaState::new();
    let mut host = MockChaseHarness::new();
    assert!(sledovacka_add_car_move_to(
        &mut state,
        42,
        [180.0, 0.0, 0.0],
        true,
        true,
        0,
        &roads,
        &mut host
    ));
    let expected_size = sledovacka_savegame_get_size(&state, &host);
    assert_eq!(
        expected_size as usize,
        crate::sledovacka::SLEDOVACKA_SAVEGAME_HEAD_SIZE
            + crate::sledovacka::SLEDOVACKA_SAVEGAME_RECORD_SIZE
            + 2 * crate::sledovacka::SLEDOVACKA_CAR_NODE_SIZE
    );
    let mut buf = Vec::new();
    assert!(sledovacka_savegame_save(&state, &host, &mut buf));
    assert_eq!(buf.len(), expected_size as usize);

    let mut loaded = ChaseSledovackaState::new();
    assert_eq!(
        sledovacka_savegame_load(&mut loaded, &buf, &roads, &mut host),
        Some(expected_size as usize)
    );
    assert_eq!(loaded.elements().len(), 1);
    assert_eq!(
        loaded.elements()[0].car,
        ActorReferenceId::from_existing(42)
    );
    assert_eq!(loaded.elements()[0].driver.path.len(), 2);
}

#[test]
fn chase_bridge_working_name_admits_once_and_evicts() {
    // Working name: bridge list admit/evict; Init owns the collection.
    let mut chases = SledovackaState::new();
    assert!(!chases.has_any_chase_bridge());
    assert!(chases.admit_chase_bridge(7));
    assert!(!chases.admit_chase_bridge(7));
    assert!(chases.admit_chase_bridge(9));
    assert_eq!(chases.bridge_count(), 2);
    assert!(chases.has_chase_bridge(7));
    assert!(!chases.has_chase_bridge(8));
    assert!(chases.has_any_chase_bridge());
    assert_eq!(chases.chase_bridge_at(0), Some(7));
    assert_eq!(chases.chase_bridge_at(2), None);
    assert!(chases.evict_chase_bridge(7));
    assert!(!chases.evict_chase_bridge(7));
    assert_eq!(chases.chase_bridge_at(0), Some(9));
    assert_eq!(chases.bridge_count(), 1);
}

#[test]
fn road_net_working_name_stages_presence_flag() {
    // Working name: road-net presence bit; Init derives it from roads.
    let mut chases = SledovackaState::new();
    assert!(!chases.road_net_set());
    chases.set_road_net(true);
    assert!(chases.road_net_set());
    chases.set_road_net(false);
    assert!(!chases.road_net_set());
    chases.set_road_net(true);
    chases.apply_done();
    assert!(!chases.road_net_set());
    assert!(!chases.has_any_chase_bridge());
}

#[test]
fn temp_car_working_name_admits_once_and_evicts_in_order() {
    // Working name: temp_cars admit/evict; GameDone/Tick own lifecycle.
    let mut state = PoliceGameInitState::default();
    assert!(!state.has_any_temp_car());
    assert!(state.admit_temp_car(4));
    assert!(!state.admit_temp_car(4));
    assert!(state.admit_temp_car(6));
    assert!(state.admit_temp_car(8));
    assert_eq!(state.temp_car_count(), 3);
    assert!(state.is_temp_car_tracked(6));
    assert!(!state.is_temp_car_tracked(7));
    assert!(state.evict_temp_car(6));
    assert!(!state.evict_temp_car(6));
    assert_eq!(state.temp_cars(), &[4u32, 8]);
    assert_eq!(state.temp_car_at(0), Some(4));
    assert_eq!(state.temp_car_at(2), None);
}
