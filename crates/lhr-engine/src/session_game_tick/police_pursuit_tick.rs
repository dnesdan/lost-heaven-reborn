//! Police roadblock spawning, police officer/roadblock teardown, and live VC6
//! `lhr_decomp_parity` police pursuit, fight-party, and car-chase synchronization.
#![forbid(unsafe_code)]

use super::*;
use crate::game_collision::GameCollision;
use crate::mission_load_session::city_tick::road_point_position;
use crate::police_pursuit::PoliceTier;
use crate::road_network::{RoadNetwork, ROAD_ZONE_BIT};
use lhr_decomp_parity::ai_logs_fight_police::{
    AiLogEventInput, AiLogs, AiLogsHost, AttitudeParams, PoliceCollisionHeader, PoliceGameItem,
    PoliceManager, PoliceRecord, PoliceWorldHost, RoadBlockCar, RoadBlockEnemy, RoadBlockIris,
    TrackedCharacterState, Vec2 as LogsVec2, Vec3 as LogsVec3, ACTOR_CAR as LOGS_ACTOR_CAR,
    ACTOR_PLAYER as LOGS_ACTOR_PLAYER, COLLHF_DYNAMIC, ENTITY_EVENT_ATTACKED,
    ENTITY_EVENT_LOST_SIGHT, ENTITY_EVENT_SEE, ENTITY_EVENT_SPAWN_POLICE, ENTITY_FACTION_FRIEND,
    ENTITY_FACTION_POLICE, SHVSTATE_ARREST, SHVSTATE_FINE, SHVSTATE_KILL, SHVSTATE_NONE,
};
use lhr_decomp_parity::game_actors_misc::{
    RoadCrossing as SledRoadCrossing, RoadNode as SledRoadNode, SledActorSnapshot, SledCarNode,
    SledCarState, SledDriver, SledElement, SledWorld, Sledovacka, Vec3 as SledVec3,
    ACTOR_PLAYER as SLED_ACTOR_PLAYER, ACTSTATE_ACTIVE as SLED_ACTSTATE_ACTIVE, DRIVER_MODE_CHASE,
    NEARNODE_NONE, SLEDF_BOKOVKA as SLED_FLAG_BOKOVKA, SLEDF_ROADS as SLED_FLAG_ROADS,
    SLEDF_ROBERTEK as SLED_FLAG_ROBERTEK, SLEDF_ZPET_NI_KROK as SLED_FLAG_ZPET_NI_KROK,
    SLED_STATUS_RUNNING, VOLE_TARGET,
};
use lhr_decomp_parity::game_ai_fight_police::{
    AiFightManager, AiPoliceAction, FightActorState, FightCarState, FightWorld, PoliceActorState,
    PoliceCarState, PoliceEventData, PoliceWorld, SuspectCar, Vec3 as PoliceVec3,
    ACTOR_CAR as POLICE_ACTOR_CAR, ACTOR_ENTITY as POLICE_ACTOR_ENTITY,
    ACTOR_PLAYER as POLICE_ACTOR_PLAYER, CARUSABLE_ORDER, CARUSABLE_WHEELS,
    ENTITY_EVENT_POLICE_ARREST, ENTITY_EVENT_POLICE_KILL,
    ENTITY_FACTION_POLICE as FIGHT_FACTION_POLICE, ENTITY_SUB_POLICE_ACTION,
    ENTITY_SUB_POLICE_RIDE, POLICEACT_ARREST_CAR, POLICEACT_ARREST_FOOT, POLICEACT_BARRICADE,
    POLICEACT_ENDED, POLICEACT_FINE_CAR, POLICEACT_FINE_FOOT, POLICEACT_F_RESTART,
    POLICEACT_KILL_CAR, POLICEACT_KILL_FOOT, POLICEACT_SUB_CAR, POLICEACT_SUB_FOOT,
    POLICE_NOT_MEMBER,
};

const SYNTHETIC_SUSPECT_ID: u32 = 1;
const ROADBLOCK_IRIS_ACTOR_ID: u32 = 0x5000_0001;
const ROADBLOCK_CAR_ACTOR_BASE: u32 = 0x5000_0100;
const POLICE_PARITY_PRNG_SEED: u32 = 0x1930_9110;

/// Persistent VC6 decomp-parity police pursuit, fight-party, police-record,
/// and car-chase (`C_sledovacka`) runtime state owned by `PolicePatrols`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PoliceParityDirector {
    pub(super) police_action: AiPoliceAction,
    pub(super) fight_manager: AiFightManager,
    pub(super) shvestky: PoliceManager,
    pub(super) officer_logs: AiLogs,
    pub(super) sledovacka: Sledovacka,
    pub(super) active_roadblock_cars: Vec<u32>,
    pub(super) active_roadblock_enemies: Vec<u32>,
    pub(super) active_roadblock_iris: Option<u32>,
    pub(super) last_roadblock_requested: bool,
    pub(super) last_district_wanted: bool,
    pub(super) last_action_ended: bool,
    pub(super) last_chase_status: i32,
    pub(super) last_vole_mode: i32,
    pub(super) last_devaaateee_timer: u32,
    pub(super) last_threat_score: f32,
    pub(super) last_lead_officer_slot: u32,
    pub(super) prng_state: u32,
}

struct SessionPoliceWorldHost<'a> {
    collision: &'a GameCollision,
    player_id: u32,
    game_done: bool,
    camera_pos: LogsVec3,
    actor_positions: BTreeMap<u32, LogsVec3>,
    prng: &'a mut u32,
}

impl PoliceWorldHost for SessionPoliceWorldHost<'_> {
    fn init_frames(&self) -> u32 {
        10
    }

    fn player_id(&self) -> u32 {
        self.player_id
    }

    fn is_game_done(&self) -> bool {
        self.game_done
    }

    fn all_pedestrians_visible(&self) -> bool {
        true
    }

    fn active_camera_pos(&self) -> LogsVec3 {
        self.camera_pos
    }

    fn actor_world_pos(&self, actor: u32) -> LogsVec3 {
        self.actor_positions
            .get(&actor)
            .copied()
            .unwrap_or_default()
    }

    fn rnd(&mut self, bound: u32) -> u32 {
        if bound == 0 {
            return 0;
        }
        if *self.prng == 0 {
            *self.prng = POLICE_PARITY_PRNG_SEED;
        }
        *self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (*self.prng >> 16) % bound
    }

    fn test_line_ground(
        &self,
        origin: LogsVec3,
        _dir: LogsVec3,
        _col_flags: u32,
        _col_flags2: u32,
    ) -> Option<LogsVec3> {
        if !origin.x.is_finite() || !origin.y.is_finite() || !origin.z.is_finite() {
            return None;
        }
        let y = query_ground_height_in_collision(self.collision, [origin.x, origin.y, origin.z]);
        Some(LogsVec3::new(origin.x, y, origin.z))
    }

    fn frame_set_on(&mut self, _actor: u32, _on: bool) {}
    fn frame_set_pos(&mut self, actor: u32, pos: LogsVec3) {
        self.actor_positions.insert(actor, pos);
    }
    fn frame_set_dir(&mut self, _actor: u32, _dir: LogsVec3, _roll: f32) {}
    fn frame_update(&mut self, _actor: u32) {}
    fn scene_set_frame_sector(&mut self, _actor: u32) {}
    fn car_reset(&mut self, _car: u32, _param: f32, _full: bool) {}
    fn car_rebirth(&mut self, _car: u32) {}
    fn car_deactivate(&mut self, _car: u32, _mode: u32) {}
    fn car_set_light(&mut self, _car: u32, _on: bool) {}
    fn car_set_indicator_auto(&mut self, _car: u32, _on: bool) {}
    fn car_set_indicator_l(&mut self, _car: u32, _on: bool) {}
    fn car_set_indicator_r(&mut self, _car: u32, _on: bool) {}
    fn actor_set_not_saved(&mut self, _actor: u32, _not_saved: bool) {}
    fn iris_activate(&mut self, _iris: u32) {}
    fn iris_rebirth(&mut self, _iris: u32) {}
    fn enemy_activate(&mut self, _enemy: u32) {}
    fn enemy_deactivate(&mut self, _enemy: u32) {}
    fn enemy_reset(&mut self, _enemy: u32) {}
    fn enemy_reset_state(&mut self, _enemy: u32) {}
    fn enemy_rebirth(&mut self, _enemy: u32) {}
    fn enemy_inventory_insert(&mut self, _enemy: u32, _item: PoliceGameItem, _select: bool) {}
    fn enemy_inventory_select_by_id(&mut self, _enemy: u32, _item_id: u32) {}
    fn enemy_change_weapon_model(&mut self, _enemy: u32) {}
    fn intern_temp_act_add(&mut self, _actor: u32) {}
    fn intern_temp_act_del(&mut self, _actor: u32) {}
    fn clear_frame_from_fire_hole(&mut self, _actor: u32) {}
    fn scratch_delete_from_car(&mut self, _car: u32) {}
    fn radar_add_car(&mut self, _car: u32, _color: u32) {}
    fn console_add_text_by_id(&mut self, _text_id: u32, _color: u32) {}
    fn police_invalidate_actor(&mut self, _actor: u32) {}
    fn spawn_free_police_pedestrian_from_enemy(&mut self, _enemy: u32, _police_kind: u8) {}
}

struct SessionPoliceLogsHost {
    game_time: u32,
    owner_pos: LogsVec3,
    suspect_id: u32,
    suspect_state: TrackedCharacterState,
    suspect_visible: bool,
    suspect_hearable: bool,
    suspect_smellable: bool,
    owner_health: f32,
}

impl AiLogsHost for SessionPoliceLogsHost {
    fn game_time(&self) -> u32 {
        self.game_time
    }

    fn owner_faction(&self) -> u32 {
        ENTITY_FACTION_POLICE
    }

    fn owner_world_pos(&self) -> LogsVec3 {
        self.owner_pos
    }

    fn attitude_params(&self) -> AttitudeParams {
        AttitudeParams {
            moralka: 0.75,
            agresivita: 0.75,
            ohrozeni_scale: 1.0,
            anger_scale: 1.0,
            fear_scale: 0.5,
            energy: self.owner_health.max(1.0),
            max_energy: 85.0,
            game_time: self.game_time,
        }
    }

    fn character_state(&self, actor: u32) -> TrackedCharacterState {
        if actor == self.suspect_id {
            self.suspect_state
        } else {
            TrackedCharacterState::default()
        }
    }

    fn is_visible(&self, actor: u32) -> bool {
        actor == self.suspect_id && self.suspect_visible
    }

    fn is_hearable(&self, actor: u32, _sound_id: u32, _any_id: bool) -> bool {
        actor == self.suspect_id && self.suspect_hearable
    }

    fn is_smellable(&self, actor: u32, _time: u32) -> bool {
        actor == self.suspect_id && self.suspect_smellable
    }

    fn sniff_time(&self, actor: u32) -> Option<u32> {
        (actor == self.suspect_id && self.suspect_smellable).then_some(self.game_time)
    }

    fn on_fight_modes_hit(&mut self, _damage: f32, _decrease: bool) {}
}

struct PoliceSledWorld<'a> {
    cars: BTreeMap<u32, SledCarState>,
    actors: BTreeMap<u32, SledActorSnapshot>,
    traffic_positions: Vec<SledVec3>,
    collision: &'a GameCollision,
    roads: Option<&'a RoadNetwork>,
    prng: &'a mut u32,
}

impl SledWorld for PoliceSledWorld<'_> {
    fn car_mut(&mut self, car_id: u32) -> Option<&mut SledCarState> {
        self.cars.get_mut(&car_id)
    }

    fn car(&self, car_id: u32) -> Option<&SledCarState> {
        self.cars.get(&car_id)
    }

    fn actor(&self, actor_id: u32) -> Option<SledActorSnapshot> {
        self.actors.get(&actor_id).copied()
    }

    fn get_near_node(&self, pos: SledVec3) -> u16 {
        let Some(net) = self.roads else {
            return NEARNODE_NONE;
        };
        if !pos.is_finite() || net.links.is_empty() {
            return NEARNODE_NONE;
        }
        let max_links = net
            .links
            .len()
            .min((ROAD_ZONE_BIT as usize).saturating_sub(1));
        let mut best_idx = NEARNODE_NONE;
        let mut best_sq = f32::INFINITY;
        for idx in 0..max_links {
            if let Some(p) = road_point_position(net, ROAD_ZONE_BIT | idx as u16) {
                let dx = p[0] - pos.x;
                let dy = p[1] - pos.y;
                let dz = p[2] - pos.z;
                let sq = dx * dx + dy * dy + dz * dz;
                if sq.is_finite() && sq < best_sq {
                    best_sq = sq;
                    best_idx = idx as u16;
                }
            }
        }
        best_idx
    }

    fn find_road_path(&self, _from: u16, _to: u16) -> Option<Vec<u16>> {
        None
    }

    fn road_node(&self, index: usize) -> Option<SledRoadNode> {
        let net = self.roads?;
        if index >= net.links.len() || index >= ROAD_ZONE_BIT as usize {
            return None;
        }
        let p = road_point_position(net, ROAD_ZONE_BIT | index as u16)?;
        Some(SledRoadNode {
            pos: SledVec3::new(p[0], p[1], p[2]),
            conns: [NEARNODE_NONE, NEARNODE_NONE],
        })
    }

    fn road_crossing(&self, index: usize) -> Option<SledRoadCrossing> {
        let net = self.roads?;
        if index >= net.nodes.len() || index >= ROAD_ZONE_BIT as usize {
            return None;
        }
        let p = road_point_position(net, index as u16)?;
        Some(SledRoadCrossing {
            pos: SledVec3::new(p[0], p[1], p[2]),
        })
    }

    fn prepare_and_recompile_path(&mut self, _driver: &mut SledDriver) -> bool {
        true
    }

    fn test_line_static(&self, from: SledVec3, dir: SledVec3) -> bool {
        if !from.is_finite() || !dir.is_finite() {
            return false;
        }
        let start = [from.x, from.y + 0.8, from.z];
        let end = [from.x + dir.x, from.y + 0.8 + dir.y, from.z + dir.z];
        raycast_static_fraction_in_collision(
            self.collision,
            start,
            end,
            crate::collision_queries::COLF2_SEE_THROUGH,
        )
        .is_some_and(|f| f < 0.99)
    }

    fn test_line_chase(&self, from: SledVec3, dir: SledVec3) -> Option<SledVec3> {
        if !from.is_finite() || !dir.is_finite() {
            return None;
        }
        let start = [from.x, from.y + 0.8, from.z];
        let end = [from.x + dir.x, from.y + 0.8 + dir.y, from.z + dir.z];
        let frac = raycast_static_fraction_in_collision(
            self.collision,
            start,
            end,
            crate::collision_queries::COLF2_SEE_THROUGH,
        )?;
        if frac < 0.99 {
            Some(SledVec3::new(
                from.x + dir.x * frac,
                from.y + dir.y * frac,
                from.z + dir.z * frac,
            ))
        } else {
            None
        }
    }

    fn traffic_car_positions(&self) -> Vec<SledVec3> {
        self.traffic_positions.clone()
    }

    fn next_rand(&mut self) -> u32 {
        if *self.prng == 0 {
            *self.prng = POLICE_PARITY_PRNG_SEED;
        }
        *self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (*self.prng >> 16) & 0x7fff
    }
}

fn police_tier_to_shv_state(tier: PoliceTier) -> u16 {
    match tier {
        PoliceTier::Clear => SHVSTATE_NONE,
        PoliceTier::Ticket => SHVSTATE_FINE,
        PoliceTier::Arrest => SHVSTATE_ARREST,
        PoliceTier::Shootout => SHVSTATE_KILL,
    }
}

fn ensure_suspect_record(
    shvestky: &mut PoliceManager,
    suspect_id: u32,
    in_car_id: Option<u32>,
    player_pos: [f32; 3],
    tier: PoliceTier,
) {
    shvestky.active = true;
    let state = police_tier_to_shv_state(tier);
    if let Some(rec) = shvestky
        .records
        .iter_mut()
        .find(|rec| rec.human == suspect_id)
    {
        rec.car = in_car_id;
        rec.known_car = in_car_id;
        rec.known_on_foot = in_car_id.is_none();
        rec.pos = LogsVec2 {
            x: finite_or_zero(player_pos[0]),
            y: finite_or_zero(player_pos[2]),
        };
        rec.state = state;
        rec.new_state = state;
    } else {
        shvestky.records.push(PoliceRecord {
            human: suspect_id,
            car: in_car_id,
            known_car: in_car_id,
            known_on_foot: in_car_id.is_none(),
            pos: LogsVec2 {
                x: finite_or_zero(player_pos[0]),
                y: finite_or_zero(player_pos[2]),
            },
            state,
            new_state: state,
            ..PoliceRecord::default()
        });
    }
}

impl MissionLoadSession {
    fn police_parity_suspect_id(&self) -> u32 {
        self.game_inline
            .get_player()
            .map_or(SYNTHETIC_SUSPECT_ID, |actor| actor.identity())
    }

    // ========================================================================
    // Milestone 43: Tier 3 Police Roadblock Spawning & Zero-Leak Teardown
    // ========================================================================

    /// Host Tier 3 roadblock. Prefer a clear stretch of road 45..80 m ahead.
    /// Link each dedicated cruiser directly under the primary sector.
    pub(super) fn spawn_police_roadblock(
        &mut self,
        primary_sector: Option<FrameKey>,
        player_pos: [f32; 3],
    ) {
        // Escalation can occur with a live arrest crew. A restored save can
        // also have wounded officers on foot but no owned cruiser models.
        self.release_roadblock_models();

        let Some((mut center, yaw)) = self.roadblock_pose(player_pos) else {
            self.gameplay_tick.police.set_roadblock_active(false);
            return;
        };
        center[1] = self.query_ground_height(center);
        let (sin_y, cos_y) = yaw.sin_cos();
        let right_x = cos_y;
        let right_z = -sin_y;

        // Spawn 2 transverse police cruisers rotated ±75° across the road.
        let angle_offset = 75.0_f32.to_radians();
        let car_placements: [(f32, f32); 2] =
            [(-2.6, yaw + angle_offset), (2.6, yaw - angle_offset)];
        let mut spawned_car_poses: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for (lat_m, car_yaw) in car_placements {
            let cx = flush_pc24(center[0] + right_x * lat_m);
            let cz = flush_pc24(center[2] + right_z * lat_m);
            let cy = self.query_ground_height([cx, center[1], cz]);
            let car_pos = [cx, cy, cz];
            let car_dir = direction_from_yaw(wrap_angle(car_yaw));

            for candidate in POLICE_ROADBLOCK_CAR_CANDIDATES {
                if self
                    .installation
                    .read_optional(candidate)
                    .ok()
                    .flatten()
                    .is_none()
                {
                    continue;
                }
                let Ok(model) = self.arena.create_model() else {
                    break;
                };
                let input_name = weapon_open_input_name(candidate);
                match self
                    .arena
                    .open_original_static_model(model, &self.installation, &input_name)
                {
                    Ok(_content) => {
                        let root = model.root();
                        // CRITICAL ZERO-LEAK RULE: NEVER call `scene_add_frame`;
                        // linking under `primary_sector` keeps frame refcount = 1.
                        let _ = self.arena.link_frame(root, primary_sector, 0);
                        let _ = self.arena.set_frame_position(root, car_pos);
                        let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                        let _ = self.arena.set_frame_on(root, 1);
                        let _ = self.arena.update_frame(root);
                        self.gameplay_tick.police_roadblock_models.push(model);
                        spawned_car_poses.push((car_pos, car_dir));
                        break;
                    }
                    Err(mut failure) => {
                        let _ = self
                            .arena
                            .transfer_shared_model_content(&mut failure.partial);
                        let _ = self.arena.close(model);
                        let _ = self.arena.release(model.root());
                    }
                }
            }
        }

        if self.gameplay_tick.police_roadblock_models.is_empty() {
            self.gameplay_tick.police.set_roadblock_active(false);
            return;
        }
        self.gameplay_tick.police_roadblock_pos = Some(center);
        self.gameplay_tick.police.set_roadblock_active(true);
        // Deploy an armed `C_irenka` roadblock spike strip directly across the approach lane.
        let strip_pos = [
            flush_pc24(center[0] - sin_y * 2.0),
            center[1],
            flush_pc24(center[2] - cos_y * 2.0),
        ];
        self.gameplay_tick.police.deploy_spike_strip(strip_pos);

        // Register 2 armed police officers flanking the roadblock cruisers.
        let officer_offsets: [(f32, f32); 2] = [(-3.8, 2.0), (3.8, 2.0)];
        let mut officer_spawns: Vec<(u32, [f32; 3])> = Vec::new();
        for (i, (lat_m, fwd_m)) in officer_offsets.into_iter().enumerate() {
            let ox = flush_pc24(center[0] + right_x * lat_m + sin_y * fwd_m);
            let oz = flush_pc24(center[2] + right_z * lat_m + cos_y * fwd_m);
            let oy = self.query_ground_height([ox, center[1], oz]);
            let officer_id = crate::police_pursuit::POLICE_HOSTILE_ID_BASE + i as u32;
            officer_spawns.push((officer_id, [ox, oy, oz]));
            if self
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .any(|s| s.id == officer_id && s.health > 0)
            {
                continue;
            }
            self.gameplay_tick.hostile_ai.register_shooter(
                crate::combat_gameplay::HostileCombatant::new(officer_id, [ox, oy, oz], 85),
            );
        }

        // Live-wire VC6 `C_shvestky` roadblock pool dispatch (`create_car`, `create_iris`,
        // `create_enemy`), `AiFightManager::join_party`, and `AiPoliceAction::event_vsem`.
        let suspect_id = self.police_parity_suspect_id();
        let in_car_id = self.gameplay_tick.in_car.map(|a| a.identity());
        let game_time = self.gameplay_tick.elapsed_ms as u32;
        let game_over = self.gameplay_tick.combat.game_over;
        let tier = self.gameplay_tick.police.tier();
        let mut parity = std::mem::take(&mut self.gameplay_tick.police_patrols.parity);

        ensure_suspect_record(&mut parity.shvestky, suspect_id, in_car_id, player_pos, tier);
        parity.shvestky.road_block_cars.clear();
        parity.shvestky.road_block_irises.clear();
        parity.shvestky.road_block_enemies.clear();
        parity.active_roadblock_cars.clear();
        parity.active_roadblock_enemies.clear();
        parity.active_roadblock_iris = None;

        for (idx, _) in spawned_car_poses.iter().enumerate() {
            parity.shvestky.road_block_cars.push(RoadBlockCar {
                car: ROADBLOCK_CAR_ACTOR_BASE + idx as u32,
                model_name: "poli00".to_string(),
                free: true,
                big: false,
            });
        }
        parity.shvestky.road_block_irises.push(RoadBlockIris {
            actor: ROADBLOCK_IRIS_ACTOR_ID,
            free: true,
        });
        for &(officer_id, _) in &officer_spawns {
            parity.shvestky.road_block_enemies.push(RoadBlockEnemy {
                actor: officer_id,
                free: true,
            });
        }

        {
            let mut world_host = SessionPoliceWorldHost {
                collision: &self.collision,
                player_id: suspect_id,
                game_done: game_over,
                camera_pos: LogsVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                actor_positions: BTreeMap::new(),
                prng: &mut parity.prng_state,
            };
            for &(car_pos, car_dir) in &spawned_car_poses {
                if let Some(car_id) = parity.shvestky.create_car(
                    LogsVec3::new(car_pos[0], car_pos[1], car_pos[2]),
                    LogsVec3::new(car_dir[0], car_dir[1], car_dir[2]),
                    false,
                    &mut world_host,
                ) {
                    parity.active_roadblock_cars.push(car_id);
                }
            }
            let road_dir = LogsVec3::new(sin_y, 0.0, cos_y);
            parity.active_roadblock_iris = parity.shvestky.create_iris(
                LogsVec3::new(strip_pos[0], strip_pos[1], strip_pos[2]),
                road_dir,
                &mut world_host,
            );
            for &(_, opos) in &officer_spawns {
                if let Some(enemy_id) = parity.shvestky.create_enemy(
                    LogsVec3::new(opos[0], opos[1], opos[2]),
                    LogsVec3::new(-sin_y, 0.0, -cos_y),
                    &mut world_host,
                ) {
                    parity.active_roadblock_enemies.push(enemy_id);
                    parity.shvestky.add_nasrany(suspect_id, enemy_id);
                }
            }
            parity
                .shvestky
                .nabonzoval_jsem_ho(suspect_id, &mut world_host);
        }

        let mut fight_world = FightWorld {
            game_time,
            player: Some(suspect_id),
            ..FightWorld::default()
        };
        fight_world.actors.insert(
            suspect_id,
            FightActorState {
                actor_type: POLICE_ACTOR_PLAYER,
                pos: PoliceVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                car: in_car_id,
                ..FightActorState::default()
            },
        );
        for &(officer_id, opos) in &officer_spawns {
            fight_world.actors.insert(
                officer_id,
                FightActorState {
                    actor_type: POLICE_ACTOR_ENTITY,
                    faction: FIGHT_FACTION_POLICE,
                    group_id: 1,
                    alive: true,
                    pos: PoliceVec3::new(opos[0], opos[1], opos[2]),
                    ..FightActorState::default()
                },
            );
            parity
                .fight_manager
                .join_party(officer_id, suspect_id, &fight_world);
            if !parity.police_action.members.contains(&officer_id) {
                parity.police_action.members.push(officer_id);
            }
        }
        parity.police_action.suspect = Some(suspect_id);
        parity.police_action.state = if parity.police_action.car.is_some() {
            POLICEACT_KILL_CAR
        } else {
            POLICEACT_BARRICADE
        };
        parity.police_action.substate = POLICEACT_SUB_FOOT;
        parity.police_action.start_time = game_time;
        parity.police_action.last_seen = game_time;
        parity.last_roadblock_requested = false;
        let mut police_world = PoliceWorld {
            game_time,
            ..PoliceWorld::default()
        };
        parity.police_action.event_vsem(
            None,
            ENTITY_EVENT_POLICE_KILL,
            PoliceEventData::None,
            &mut police_world,
        );
        self.gameplay_tick.police_patrols.parity = parity;
    }

    /// Live-wires VC6 `C_shvestky` ram reporting (`strcil_jsem_ho_poldum_do_vyfuku`,
    /// `car_collision`), `AiLogs::event`, and `AiPoliceAction::event_vsem` whenever
    /// the player rams a live police cruiser or roadblock vehicle.
    pub(super) fn record_police_ram_parity(
        &mut self,
        speed_loss_mps: f32,
        rammed_car_id: Option<u32>,
    ) {
        let suspect_id = self.police_parity_suspect_id();
        let in_car_id = self.gameplay_tick.in_car.map(|a| a.identity());
        let player_pos = self.game_inline.player_pos();
        let game_time = self.gameplay_tick.elapsed_ms as u32;
        let game_over = self.gameplay_tick.combat.game_over;
        let tier = self.gameplay_tick.police.tier();
        let force = finite_or_zero(speed_loss_mps).abs();

        let mut parity = std::mem::take(&mut self.gameplay_tick.police_patrols.parity);
        ensure_suspect_record(&mut parity.shvestky, suspect_id, in_car_id, player_pos, tier);
        parity
            .shvestky
            .strcil_jsem_ho_poldum_do_vyfuku(suspect_id, rammed_car_id, force);

        if let Some(player_car) = in_car_id {
            let world_host = SessionPoliceWorldHost {
                collision: &self.collision,
                player_id: suspect_id,
                game_done: game_over,
                camera_pos: LogsVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                actor_positions: BTreeMap::new(),
                prng: &mut parity.prng_state,
            };
            let coll = PoliceCollisionHeader {
                flags: COLLHF_DYNAMIC,
                owner_type: Some(LOGS_ACTOR_CAR),
            };
            parity
                .shvestky
                .car_collision(player_car, Some(&coll), force, &world_host);
        }

        let lead_officer_id = parity
            .police_action
            .members
            .first()
            .copied()
            .unwrap_or(crate::police_pursuit::POLICE_HOSTILE_ID_BASE);
        if parity.officer_logs.owner == 0 {
            parity.officer_logs.init(lead_officer_id);
        }
        let mut logs_host = SessionPoliceLogsHost {
            game_time,
            owner_pos: LogsVec3::new(
                finite_or_zero(player_pos[0]),
                finite_or_zero(player_pos[1]),
                finite_or_zero(player_pos[2]),
            ),
            suspect_id,
            suspect_state: TrackedCharacterState {
                alive: !game_over,
                in_car: in_car_id.is_some(),
                has_weapon: !self.gameplay_tick.weapons.holstered,
                is_aimed: false,
                last_fire_time: 0,
                world_pos: LogsVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
            },
            suspect_visible: true,
            suspect_hearable: true,
            suspect_smellable: true,
            owner_health: 85.0,
        };
        parity.officer_logs.event(
            AiLogEventInput {
                actor: suspect_id,
                actor_type: LOGS_ACTOR_PLAYER,
                actor_faction: ENTITY_FACTION_FRIEND,
                event_id: ENTITY_EVENT_ATTACKED,
                damage: force.clamp(1.0, 50.0),
            },
            &mut logs_host,
        );
        let mut police_world = PoliceWorld {
            game_time,
            ..PoliceWorld::default()
        };
        parity.police_action.event_vsem(
            None,
            ENTITY_EVENT_POLICE_ARREST,
            PoliceEventData::None,
            &mut police_world,
        );
        self.gameplay_tick.police_patrols.parity = parity;
    }

    /// Live-wires VC6 `AiPoliceAction`, `AiFightManager`, `AiLogs`, `PoliceManager`,
    /// and `Sledovacka` into every active police pursuit tick (escalation, visibility/
    /// timeout tracking, district reporting, fight-party coordination, and chaser dispatch).
    pub(super) fn sync_police_parity_tick(&mut self, player_pos: [f32; 3], dt_ms: u32) {
        let suspect_id = self.police_parity_suspect_id();
        let in_car_id = self.gameplay_tick.in_car.map(|a| a.identity());
        let game_time = self.gameplay_tick.elapsed_ms as u32;
        let game_over = self.gameplay_tick.combat.game_over;
        let tier = self.gameplay_tick.police.tier();
        let arrest_active = self.gameplay_tick.police.arrest_progress() > 0.0
            || self.gameplay_tick.police.is_busted();
        let player_speed = if in_car_id.is_some() {
            finite_or_zero(self.gameplay_tick.car_speed_mps).abs()
        } else {
            finite_or_zero(self.game_inline.player_speed()).abs()
        };
        let player_dir =
            direction_from_yaw(wrap_angle(finite_or_zero(self.gameplay_tick.player_yaw)));

        let live_officers: Vec<(u32, [f32; 3], i32, bool)> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| pursuit::is_police_officer(s.id) && s.health > 0)
            .map(|s| {
                let sees = pursuit::visible(&self.collision, s.pos, player_pos);
                (s.id, s.pos, s.health, sees)
            })
            .collect();

        let live_pursuers: Vec<(u32, [f32; 3], [f32; 3], f32)> = self
            .gameplay_tick
            .police_pursuers()
            .map(|car| {
                let cid = car
                    .car_actor
                    .map_or(car.frame.0.saturating_add(1), |a| a.identity());
                (cid, car.pos, car.dir, finite_or_zero(car.speed_mps).abs())
            })
            .collect();

        let ambient_traffic_positions: Vec<SledVec3> = self
            .gameplay_tick
            .city_tick
            .traffic_cars
            .iter()
            .filter(|car| car.pos.iter().all(|v| v.is_finite()))
            .map(|car| SledVec3::new(car.pos[0], car.pos[1], car.pos[2]))
            .collect();

        let mut parity = std::mem::take(&mut self.gameplay_tick.police_patrols.parity);

        // 1. `ai_logs_fight_police::PoliceManager` + `AiLogs` (record sync, officer threat attitude,
        //    district alert `nabonzoval_jsem_ho`, and arrest state).
        ensure_suspect_record(&mut parity.shvestky, suspect_id, in_car_id, player_pos, tier);
        parity.shvestky.set_arresting_player(arrest_active);
        for &(oid, _, _, _) in &live_officers {
            parity.shvestky.add_nasrany(suspect_id, oid);
        }

        let lead_officer = live_officers.first().copied().unwrap_or((
            crate::police_pursuit::POLICE_HOSTILE_ID_BASE,
            player_pos,
            85,
            false,
        ));
        if parity.officer_logs.owner == 0 {
            parity.officer_logs.init(lead_officer.0);
        }
        let any_officer_sees = live_officers.iter().any(|&(_, _, _, sees)| sees);
        let any_patrol_near = live_pursuers.iter().any(|&(_, p, _, _)| {
            let dx = p[0] - player_pos[0];
            let dz = p[2] - player_pos[2];
            dx * dx + dz * dz <= 45.0 * 45.0
        });
        let suspect_seen_now = any_officer_sees || any_patrol_near;

        let mut logs_host = SessionPoliceLogsHost {
            game_time,
            owner_pos: LogsVec3::new(lead_officer.1[0], lead_officer.1[1], lead_officer.1[2]),
            suspect_id,
            suspect_state: TrackedCharacterState {
                alive: !game_over,
                in_car: in_car_id.is_some(),
                has_weapon: !self.gameplay_tick.weapons.holstered,
                is_aimed: !self.gameplay_tick.weapons.holstered && in_car_id.is_none(),
                last_fire_time: if tier == PoliceTier::Shootout {
                    game_time
                } else {
                    0
                },
                world_pos: LogsVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
            },
            suspect_visible: suspect_seen_now,
            suspect_hearable: tier == PoliceTier::Shootout,
            suspect_smellable: suspect_seen_now || !live_pursuers.is_empty(),
            owner_health: lead_officer.2 as f32,
        };
        if parity.officer_logs.get_log(suspect_id).is_none() {
            parity.officer_logs.event(
                AiLogEventInput {
                    actor: suspect_id,
                    actor_type: LOGS_ACTOR_PLAYER,
                    actor_faction: ENTITY_FACTION_FRIEND,
                    event_id: ENTITY_EVENT_SPAWN_POLICE,
                    damage: 0.0,
                },
                &mut logs_host,
            );
        }
        parity.officer_logs.event(
            AiLogEventInput {
                actor: suspect_id,
                actor_type: LOGS_ACTOR_PLAYER,
                actor_faction: ENTITY_FACTION_FRIEND,
                event_id: if suspect_seen_now {
                    ENTITY_EVENT_SEE
                } else {
                    ENTITY_EVENT_LOST_SIGHT
                },
                damage: 0.0,
            },
            &mut logs_host,
        );
        parity.officer_logs.tick(&logs_host);
        if let Some(log) = parity.officer_logs.get_log_mut(suspect_id) {
            let params = logs_host.attitude_params();
            AiLogs::compute_attitude(log, &params);
        }
        parity.last_threat_score = parity.officer_logs.get_max_ohrozeni();

        if suspect_seen_now || tier == PoliceTier::Shootout {
            let mut world_host = SessionPoliceWorldHost {
                collision: &self.collision,
                player_id: suspect_id,
                game_done: game_over,
                camera_pos: LogsVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                actor_positions: BTreeMap::new(),
                prng: &mut parity.prng_state,
            };
            parity
                .shvestky
                .nabonzoval_jsem_ho(suspect_id, &mut world_host);
        }

        // 2. `game_actors_misc::Sledovacka` (live car-chase controller tick & vole/timer queries).
        parity.sledovacka.enable_change_tables(true);
        let hunt_flag = match tier {
            PoliceTier::Shootout => SLED_FLAG_BOKOVKA,
            PoliceTier::Ticket => SLED_FLAG_ZPET_NI_KROK,
            _ => SLED_FLAG_ROBERTEK,
        };
        parity
            .sledovacka
            .elements
            .retain(|elem| live_pursuers.iter().any(|&(cid, _, _, _)| cid == elem.car_id));
        for &(cid, cpos, _, _) in &live_pursuers {
            if !parity
                .sledovacka
                .elements
                .iter()
                .any(|elem| elem.car_id == cid)
            {
                parity.sledovacka.elements.push(SledElement {
                    car_id: cid,
                    driver: SledDriver {
                        car_id: cid,
                        path: vec![
                            SledCarNode {
                                pos0: SledVec3::new(cpos[0], cpos[1], cpos[2]),
                                ..SledCarNode::default()
                            },
                            SledCarNode {
                                pos0: SledVec3::new(
                                    finite_or_zero(player_pos[0]),
                                    finite_or_zero(player_pos[1]),
                                    finite_or_zero(player_pos[2]),
                                ),
                                ..SledCarNode::default()
                            },
                        ],
                        next_node: 1,
                        power_factor: 1.0,
                        end_speed: 1000.0,
                        mode: DRIVER_MODE_CHASE,
                        ..SledDriver::default()
                    },
                    chased: in_car_id.or(Some(suspect_id)),
                    target: Some(suspect_id),
                    target_pos: SledVec3::new(
                        finite_or_zero(player_pos[0]),
                        finite_or_zero(player_pos[1]),
                        finite_or_zero(player_pos[2]),
                    ),
                    flags: SLED_FLAG_ROADS | hunt_flag,
                    status: SLED_STATUS_RUNNING,
                    vole_mode: VOLE_TARGET,
                    timer: 0,
                    timer2: 0,
                    blocking_car: None,
                    limit: 30_000.0,
                    limit2: 100_000.0,
                    horn_time: 0,
                });
            }
        }

        if !parity.sledovacka.elements.is_empty() {
            let mut sled_cars = BTreeMap::new();
            for &(cid, cpos, cdir, cspeed) in &live_pursuers {
                let p = SledVec3::new(cpos[0], cpos[1], cpos[2]);
                let d = SledVec3::new(cdir[0], cdir[1], cdir[2]);
                sled_cars.insert(
                    cid,
                    SledCarState {
                        id: cid,
                        act_state: SLED_ACTSTATE_ACTIVE,
                        pos: p,
                        world_pos: p,
                        velocity: d.scale(cspeed),
                        model_dir: d,
                        ai_pos_front: p + d.scale(2.0),
                        ai_pos_rear: p - d.scale(2.0),
                        speed: cspeed,
                        siren: true,
                        ..SledCarState::default()
                    },
                );
            }
            let p_vec = SledVec3::new(
                finite_or_zero(player_pos[0]),
                finite_or_zero(player_pos[1]),
                finite_or_zero(player_pos[2]),
            );
            let p_dir = SledVec3::new(player_dir[0], player_dir[1], player_dir[2]);
            if let Some(pcar) = in_car_id {
                sled_cars.insert(
                    pcar,
                    SledCarState {
                        id: pcar,
                        act_state: SLED_ACTSTATE_ACTIVE,
                        pos: p_vec,
                        world_pos: p_vec,
                        velocity: p_dir.scale(player_speed),
                        model_dir: p_dir,
                        ai_pos_front: p_vec + p_dir.scale(2.0),
                        ai_pos_rear: p_vec - p_dir.scale(2.0),
                        speed: player_speed,
                        power_applied: player_speed > 0.5,
                        ..SledCarState::default()
                    },
                );
            }
            let mut sled_actors = BTreeMap::new();
            sled_actors.insert(
                suspect_id,
                SledActorSnapshot {
                    id: suspect_id,
                    actor_type: SLED_ACTOR_PLAYER,
                    pos: p_vec,
                    world_pos: p_vec,
                    car_id: in_car_id,
                },
            );
            let mut sled_world = PoliceSledWorld {
                cars: sled_cars,
                actors: sled_actors,
                traffic_positions: ambient_traffic_positions,
                collision: &self.collision,
                roads: self.roads.network(),
                prng: &mut parity.prng_state,
            };
            parity.sledovacka.tick(&mut sled_world, dt_ms);
        }

        let lead_car = live_pursuers.first().copied();
        if let Some((lead_cid, _, _, _)) = lead_car {
            let vole = parity.sledovacka.get_vole_mode(lead_cid);
            if vole != 0 {
                parity.last_vole_mode = vole;
            }
            parity.last_devaaateee_timer = parity.sledovacka.devaaateee_zas_nezna_cas(lead_cid);
            if let Some(elem) = parity
                .sledovacka
                .elements
                .iter()
                .find(|e| e.car_id == lead_cid)
            {
                parity.last_chase_status = elem.status;
            }
        } else {
            parity.last_vole_mode = 0;
            parity.last_devaaateee_timer = 0;
        }

        // 3. `game_ai_fight_police::AiPoliceAction` (wanted escalation, pursuit timeout,
        //    officer visibility sync, and roadblock/chaser dispatch).
        let mut police_world = PoliceWorld {
            game_time,
            speed_factor: 1.0 + (parity.last_threat_score * 0.1).clamp(0.0, 0.25),
            camera_pos: PoliceVec3::new(
                finite_or_zero(player_pos[0]),
                finite_or_zero(player_pos[1]),
                finite_or_zero(player_pos[2]),
            ),
            ..PoliceWorld::default()
        };
        if parity.last_district_wanted {
            police_world.district_wanted.push(suspect_id);
        }
        police_world.actors.insert(
            suspect_id,
            PoliceActorState {
                actor_type: POLICE_ACTOR_PLAYER,
                alive: !game_over,
                pos: PoliceVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                car: in_car_id,
                ..PoliceActorState::default()
            },
        );
        if let Some(pcar) = in_car_id {
            police_world.cars.insert(
                pcar,
                PoliceCarState {
                    actor_type: POLICE_ACTOR_CAR,
                    pos: PoliceVec3::new(
                        finite_or_zero(player_pos[0]),
                        finite_or_zero(player_pos[1]),
                        finite_or_zero(player_pos[2]),
                    ),
                    speed: player_speed,
                    velocity: PoliceVec3::new(
                        player_dir[0] * player_speed,
                        0.0,
                        player_dir[2] * player_speed,
                    ),
                    police_car: false,
                    ..PoliceCarState::default()
                },
            );
        }

        if parity.police_action.car.is_some() && lead_car.is_none() {
            parity
                .police_action
                .zbav_se_auta_smrdi(true, &mut police_world);
        }

        let target_state = match (tier, lead_car.is_some()) {
            (PoliceTier::Shootout, true) => POLICEACT_KILL_CAR,
            (PoliceTier::Shootout, false) => POLICEACT_KILL_FOOT,
            (PoliceTier::Arrest, true) => POLICEACT_ARREST_CAR,
            (PoliceTier::Arrest, false) => POLICEACT_ARREST_FOOT,
            (PoliceTier::Ticket, true) => POLICEACT_FINE_CAR,
            (PoliceTier::Ticket, false) => POLICEACT_FINE_FOOT,
            (PoliceTier::Clear, _) => POLICEACT_ENDED,
        };
        if parity.last_action_ended && target_state != POLICEACT_ENDED {
            parity.police_action.flags |= POLICEACT_F_RESTART;
            parity.last_action_ended = false;
        }
        if parity.police_action.state == POLICEACT_ENDED && target_state != POLICEACT_ENDED {
            parity.police_action.start_time = game_time;
            parity.police_action.last_seen = game_time;
            parity.police_action.seen_time = 0;
        }
        parity.police_action.state = target_state;
        parity.police_action.suspect = Some(suspect_id);
        parity.police_action.on_foot = in_car_id.is_none();
        parity.police_action.suspect_car = match in_car_id {
            Some(cid) => SuspectCar::Car(cid),
            None => SuspectCar::None,
        };
        parity.police_action.car = lead_car.map(|(cid, _, _, _)| cid);
        parity.police_action.substate = if lead_car.is_some() && live_officers.is_empty() {
            POLICEACT_SUB_CAR
        } else {
            POLICEACT_SUB_FOOT
        };
        parity.police_action.members.clear();
        for &(oid, opos, _, sees) in &live_officers {
            parity.police_action.members.push(oid);
            let mut vis = Vec::new();
            let mut hear = Vec::new();
            if sees {
                vis.push(suspect_id);
            }
            if tier == PoliceTier::Shootout {
                hear.push(suspect_id);
            }
            police_world.actors.insert(
                oid,
                PoliceActorState {
                    actor_type: POLICE_ACTOR_ENTITY,
                    alive: true,
                    pos: PoliceVec3::new(opos[0], opos[1], opos[2]),
                    car: None,
                    ai_substate: ENTITY_SUB_POLICE_ACTION,
                    visible_suspects: vis,
                    hearable_suspects: hear,
                    ..PoliceActorState::default()
                },
            );
        }
        if let Some((cid, cpos, cdir, cspeed)) = lead_car {
            let synthetic_driver = crate::police_pursuit::POLICE_HOSTILE_ID_BASE + 2;
            if parity.police_action.members.is_empty() {
                parity.police_action.members.push(synthetic_driver);
                police_world.actors.insert(
                    synthetic_driver,
                    PoliceActorState {
                        actor_type: POLICE_ACTOR_ENTITY,
                        alive: true,
                        pos: PoliceVec3::new(cpos[0], cpos[1], cpos[2]),
                        car: Some(cid),
                        ai_substate: ENTITY_SUB_POLICE_RIDE,
                        visible_suspects: if any_patrol_near {
                            vec![suspect_id]
                        } else {
                            Vec::new()
                        },
                        ..PoliceActorState::default()
                    },
                );
            }
            police_world.cars.insert(
                cid,
                PoliceCarState {
                    actor_type: POLICE_ACTOR_CAR,
                    pos: PoliceVec3::new(cpos[0], cpos[1], cpos[2]),
                    speed: cspeed,
                    velocity: PoliceVec3::new(cdir[0] * cspeed, 0.0, cdir[2] * cspeed),
                    owner0: None,
                    usable_flags: CARUSABLE_ORDER | CARUSABLE_WHEELS,
                    siren: true,
                    police_car: true,
                    sled_status: parity.last_chase_status.max(0) as u32,
                    vole_mode: parity.last_vole_mode,
                    devaaateee_timer: parity.last_devaaateee_timer,
                    ..PoliceCarState::default()
                },
            );
        }

        if !parity.police_action.members.is_empty() {
            parity.police_action.tick(dt_ms, &mut police_world);
            parity.last_lead_officer_slot = parity
                .police_action
                .kolikatej_sem_sefe(parity.police_action.members[0]);
            if !parity.last_roadblock_requested
                && parity.last_lead_officer_slot != POLICE_NOT_MEMBER
                && !police_world.roadblock_requests.is_empty()
            {
                parity.last_roadblock_requested = true;
            }
            if police_world.is_district_wanted(suspect_id) {
                parity.last_district_wanted = true;
            }
            if !police_world.finished_actions.is_empty()
                || parity.police_action.state == POLICEACT_ENDED
            {
                parity.last_action_ended = true;
            }
            if let Some(ch) = police_world.change_tables_history.last().copied() {
                parity.sledovacka.enable_change_tables(ch);
            }
            for hunt in &police_world.sled_hunts {
                if let Some(elem) = parity
                    .sledovacka
                    .elements
                    .iter_mut()
                    .find(|e| e.car_id == hunt.car)
                {
                    elem.flags = SLED_FLAG_ROADS | hunt.flags;
                }
            }
        }

        // 4. `game_ai_fight_police::AiFightManager` (party join/leave/tick/query for police squads).
        let mut fight_world = FightWorld {
            game_time,
            player: Some(suspect_id),
            ..FightWorld::default()
        };
        fight_world.actors.insert(
            suspect_id,
            FightActorState {
                actor_type: POLICE_ACTOR_PLAYER,
                alive: !game_over,
                pos: PoliceVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                dir: PoliceVec3::new(player_dir[0], player_dir[1], player_dir[2]),
                car: in_car_id,
                ..FightActorState::default()
            },
        );
        if let Some(pcar) = in_car_id {
            fight_world.cars.insert(
                pcar,
                FightCarState {
                    actor_type: POLICE_ACTOR_CAR,
                    pos: PoliceVec3::new(
                        finite_or_zero(player_pos[0]),
                        finite_or_zero(player_pos[1]),
                        finite_or_zero(player_pos[2]),
                    ),
                    speed: player_speed,
                    ..FightCarState::default()
                },
            );
        }
        if let Some((cid, cpos, _, cspeed)) = lead_car {
            fight_world.cars.insert(
                cid,
                FightCarState {
                    actor_type: POLICE_ACTOR_CAR,
                    pos: PoliceVec3::new(cpos[0], cpos[1], cpos[2]),
                    speed: cspeed,
                    sled_status: parity.last_chase_status.max(0) as u32,
                    ..FightCarState::default()
                },
            );
        }
        for &(oid, opos, _, _) in &live_officers {
            fight_world.actors.insert(
                oid,
                FightActorState {
                    actor_type: POLICE_ACTOR_ENTITY,
                    faction: FIGHT_FACTION_POLICE,
                    group_id: 1,
                    alive: true,
                    pos: PoliceVec3::new(opos[0], opos[1], opos[2]),
                    ..FightActorState::default()
                },
            );
            parity
                .fight_manager
                .join_party(oid, suspect_id, &fight_world);
        }
        let stale_members: Vec<u32> = parity
            .fight_manager
            .parties
            .iter()
            .flat_map(|p| p.members.iter().map(|m| m.entity))
            .filter(|id| !live_officers.iter().any(|&(oid, _, _, _)| oid == *id))
            .collect();
        for stale_id in stale_members {
            parity
                .fight_manager
                .leave_party(stale_id, Some(suspect_id), &mut fight_world);
        }
        parity.fight_manager.tick(&mut fight_world);
        if let Some(&(first_oid, _, _, _)) = live_officers.first() {
            if let Some((_, member_idx)) = parity
                .fight_manager
                .get_party(first_oid, Some(suspect_id))
            {
                parity.last_lead_officer_slot = member_idx as u32;
            }
        }

        self.gameplay_tick.police_patrols.parity = parity;
    }

    /// Cleanly unlink, close, and release every host-spawned 3D police roadblock
    /// cruiser model and tear down roadblock officer visuals with zero leaks.
    pub(crate) fn release_police_roadblocks(&mut self) {
        let suspect_id = self.police_parity_suspect_id();
        let game_time = self.gameplay_tick.elapsed_ms as u32;
        let player_pos = self.game_inline.player_pos();
        let mut parity = std::mem::take(&mut self.gameplay_tick.police_patrols.parity);

        if parity.police_action.state != POLICEACT_ENDED || !parity.police_action.members.is_empty()
        {
            let mut police_world = PoliceWorld {
                game_time,
                ..PoliceWorld::default()
            };
            parity
                .police_action
                .hosi_koncime(None, false, &mut police_world);
        }
        {
            let mut world_host = SessionPoliceWorldHost {
                collision: &self.collision,
                player_id: suspect_id,
                game_done: true,
                camera_pos: LogsVec3::new(
                    finite_or_zero(player_pos[0]),
                    finite_or_zero(player_pos[1]),
                    finite_or_zero(player_pos[2]),
                ),
                actor_positions: BTreeMap::new(),
                prng: &mut parity.prng_state,
            };
            for car_id in std::mem::take(&mut parity.active_roadblock_cars) {
                parity.shvestky.free_temp_car(car_id, &mut world_host);
            }
            for enemy_id in std::mem::take(&mut parity.active_roadblock_enemies) {
                parity.shvestky.free_temp_enemy(enemy_id, &mut world_host);
            }
        }
        if let Some(iris_id) = parity.active_roadblock_iris.take() {
            for iris in &mut parity.shvestky.road_block_irises {
                if iris.actor == iris_id {
                    iris.free = true;
                }
            }
        }
        parity.fight_manager.destroy();
        parity.officer_logs.dispose();
        parity.sledovacka.elements.clear();
        self.gameplay_tick.police_patrols.parity = parity;

        self.release_police_officers(pursuit::is_police_officer);
        self.release_patrol_cars();
        self.release_roadblock_models();
        self.gameplay_tick.police.set_roadblock_active(false);
        self.gameplay_tick.police.clear_spike_strip();
        self.gameplay_tick.audio_bridge.set_siren(false);
    }

    pub(super) fn release_roadblock_models(&mut self) {
        let models = std::mem::take(&mut self.gameplay_tick.police_roadblock_models);
        for model in models {
            self.release_roadblock_damage(model);
            let root = model.root();
            if self.arena.frame(root).is_ok() {
                let _ = self.arena.link_frame(root, None, 0);
                if self
                    .arena
                    .state(root)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(model);
                }
                let _ = self.arena.release(root);
            }
        }
        self.gameplay_tick.police_roadblock_pos = None;
    }

    pub(super) fn release_police_officers(&mut self, release: impl Fn(u32) -> bool) {
        let police_ids: Vec<u32> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| release(s.id))
            .map(|s| s.id)
            .collect();
        if !police_ids.is_empty() {
            let mut fight_world = FightWorld {
                game_time: self.gameplay_tick.elapsed_ms as u32,
                ..FightWorld::default()
            };
            let parity = &mut self.gameplay_tick.police_patrols.parity;
            for &id in &police_ids {
                parity.fight_manager.invalidate(id, &mut fight_world);
                parity.officer_logs.destroy(id);
            }
        }
        for id in police_ids {
            self.gameplay_tick.hostile_ai.remove_shooter(id);
        }
        self.gameplay_tick.combat_targets.retain(|target| {
            !target
                .id
                .checked_sub(HOSTILE_AI_TARGET_ID_BASE)
                .is_some_and(&release)
        });

        // Tear down any hostile visual bindings belonging to police officers cleanly
        // (without triggering defeat weapon drops).
        let mut idx = 0usize;
        while idx < self.gameplay_tick.hostile_visuals.len() {
            if release(self.gameplay_tick.hostile_visuals[idx].hostile_id) {
                let binding = self.gameplay_tick.hostile_visuals.remove(idx);
                if self
                    .arena
                    .state(binding.frame)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                    && self.arena.model(ModelKey(binding.frame)).is_ok()
                {
                    let model = ModelKey(binding.frame);
                    // Restore any masked callback bits on Tier-A / Tier-B police human children
                    // before stopping animations or closing/restoring the model.
                    if let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) {
                        let mut cb_idx = 0usize;
                        while cb_idx < self.gameplay_tick.saved_hostile_callback_flags.len() {
                            let (child, bits) =
                                self.gameplay_tick.saved_hostile_callback_flags[cb_idx];
                            if child == binding.frame || model_frames.contains(&child) {
                                self.gameplay_tick
                                    .saved_hostile_callback_flags
                                    .remove(cb_idx);
                                if self.arena.frame(child).is_ok() {
                                    let _ = self.arena.graph.change_flags(child, 0, bits);
                                }
                            } else {
                                cb_idx += 1;
                            }
                        }
                    }
                    for slot in [0u32, 1u32] {
                        let _ = self.arena.stop_original_model_animation(model, slot);
                        let _ = self
                            .arena
                            .set_model_animation_set_host(model, None, slot, 0.0, 0);
                    }
                }
                if let Some(model) = binding.owned_model {
                    let root = model.root();
                    if self.arena.frame(root).is_ok() {
                        let _ = self.arena.link_frame(root, None, 0);
                        if self
                            .arena
                            .state(root)
                            .is_ok_and(|st| st.kind == FrameKind::Model)
                        {
                            let _ = self.arena.close(model);
                        }
                        let _ = self.arena.release(root);
                    }
                } else if self.arena.frame(binding.frame).is_ok() {
                    if let Some(saved) = binding.saved_frame {
                        let restore_parent = saved
                            .orig_parent
                            .filter(|&parent| self.arena.frame(parent).is_ok());
                        let current_parent =
                            self.arena.links(saved.frame).ok().and_then(|l| l.parent);
                        if current_parent != restore_parent {
                            let _ = self.arena.link_frame(saved.frame, restore_parent, 0);
                        }
                        let _ = self.arena.set_frame_on(saved.frame, saved.orig_on);
                    }
                    if let Some((orig_pos, orig_dir)) = binding.saved_orig_pos_dir {
                        let _ = self.arena.set_frame_position(binding.frame, orig_pos);
                        let _ = self.arena.set_frame_direction(
                            binding.frame,
                            sanitize_direction(orig_dir),
                            0.0,
                        );
                    }
                    let _ = self.arena.update_frame(binding.frame);
                }
            } else {
                idx += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session, spawn_dummy_actor,
        TestFixture,
    };
    use super::*;
    use crate::combat_gameplay::HostileCombatant;
    use crate::mission_load_session::MissionOwnedCounts;
    use lhr_decomp_parity::ai_logs_fight_police::SHVF_RAM_POLICE_CAR;

    #[test]
    fn police_parity_roadblock_and_teardown_wire_shvestky_fight_manager_and_action() {
        let fixture = TestFixture::new("police-parity-roadblock");
        let part = |name: &[u8], pos| {
            mesh_frame_bytes(
                0,
                pos,
                name,
                &[[-0.2, 0.0, 0.0], [0.2, 0.0, 0.0], [0.0, 0.2, 0.0]],
                &[[0, 1, 2]],
                None,
            )
        };
        fixture.write(
            "Models/poli00.4ds",
            &four_ds_with_material(&[part(b"body", [0.0; 3])]),
        );
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session
            .gameplay_tick
            .police
            .restore_from_save(PoliceTier::Shootout.as_u8(), 1.0);

        session.spawn_police_roadblock(Some(primary), [0.0, 0.0, 0.0]);
        {
            let parity = &session.gameplay_tick.police_patrols.parity;
            assert_eq!(parity.active_roadblock_cars.len(), 2);
            assert_eq!(parity.active_roadblock_enemies.len(), 2);
            assert_eq!(parity.active_roadblock_iris, Some(ROADBLOCK_IRIS_ACTOR_ID));
            assert!(parity.shvestky.road_block_cars.iter().all(|c| !c.free));
            assert!(parity.shvestky.road_block_enemies.iter().all(|e| !e.free));
            assert!(parity.shvestky.records.iter().any(|r| r.alerted));
            assert_eq!(parity.fight_manager.parties.len(), 1);
            assert_eq!(parity.fight_manager.parties[0].members.len(), 2);
            assert_eq!(parity.police_action.state, POLICEACT_BARRICADE);
        }

        session.release_police_roadblocks();
        {
            let parity = &session.gameplay_tick.police_patrols.parity;
            assert!(parity.active_roadblock_cars.is_empty());
            assert!(parity.active_roadblock_enemies.is_empty());
            assert!(parity.fight_manager.parties.is_empty());
            assert!(parity.officer_logs.logs.is_empty());
            assert!(parity.sledovacka.elements.is_empty());
        }

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn police_parity_tick_and_ram_wire_action_logs_fight_manager_and_sledovacka() {
        let fixture = TestFixture::new("police-parity-tick");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (player_car, _) =
            spawn_dummy_actor(&mut session, scene, 4, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        session.gameplay_tick.in_car = Some(player_car);
        session.gameplay_tick.car_speed_mps = 10.0;
        session
            .gameplay_tick
            .police
            .restore_from_save(PoliceTier::Shootout.as_u8(), 1.0);
        let officer_id = crate::police_pursuit::POLICE_HOSTILE_ID_BASE;
        session
            .gameplay_tick
            .hostile_ai
            .register_shooter(HostileCombatant::new(officer_id, [0.0, 0.0, 12.0], 85));

        session.record_police_ram_parity(12.0, Some(900));
        assert!(session
            .gameplay_tick
            .police_patrols
            .parity
            .shvestky
            .records
            .iter()
            .any(|r| (r.flags & SHVF_RAM_POLICE_CAR) != 0 && r.hard_ram));

        session.gameplay_tick.elapsed_ms = 5_000;
        session.sync_police_parity_tick([0.0, 0.0, 0.0], 50);
        {
            let parity = &session.gameplay_tick.police_patrols.parity;
            assert_eq!(parity.police_action.state, POLICEACT_KILL_FOOT);
            assert_eq!(parity.police_action.kolikatej_sem_sefe(officer_id), 0);
            assert!(parity.officer_logs.get_log(player.identity()).is_some());
            assert!(parity.last_threat_score.is_finite());
            assert!(parity
                .fight_manager
                .get_party(officer_id, Some(player.identity()))
                .is_some());
        }

        // Advance past 30 s elapsed so `AiPoliceAction::tick` reports to district on foot.
        session.gameplay_tick.elapsed_ms = 40_000;
        session.sync_police_parity_tick([0.0, 0.0, 0.0], 50);
        assert!(
            session
                .gameplay_tick
                .police_patrols
                .parity
                .last_district_wanted
        );

        session.release_police_roadblocks();
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
