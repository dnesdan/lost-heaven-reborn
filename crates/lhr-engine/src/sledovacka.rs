//! Car chase / flee / follow manager (`C_sledovacka`, `InitStep::CameraAndChase`).
//!
//! Reference: mafia-re `c894500`, `game/ai/C_sledovacka.h`,
//! `game/ai/C_sledovacka.cpp:29-182, 302-934, 2018-2358`, and
//! `game/ai/road_web.cpp:357-416` (`C_roads::GetNearNode`).
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `C_sledovacka::C_sledovacka`: VA `0x4a0320`
//! - `C_sledovacka::EnableChangeTables`: VA `0x4a0350` (global `change_tables` VA `0x634a18` = `true`)
//! - `C_sledovacka::Init`: VA `0x4a0360`
//! - `C_sledovacka::Done`: VA `0x4a0660`
//! - `C_sledovacka::HoniMiHoNekdoZKanclu`: VA `0x4a0700`
//! - `C_sledovacka::AddCarHunt`: VA `0x4a0760`
//! - `C_sledovacka::AddCarMoveTo`: VA `0x4a1220`
//! - `C_sledovacka::RemoveCar`: VA `0x4a1c30`
//! - `C_sledovacka::RecompilePath`: VA `0x4a1da0`
//! - `C_sledovacka::PreparePath`: VA `0x4a28c0`
//! - `C_sledovacka::TickDriver`: VA `0x4a2a80`
//! - `C_sledovacka::ActionStatus`: VA `0x4a8670`
//! - `C_sledovacka::SetActionStatus`: VA `0x4a86d0`
//! - `C_sledovacka::GetVoleMode`: VA `0x4a8730`
//! - `C_sledovacka::VypicujMiToyotu`: VA `0x4a8790`
//! - `C_sledovacka::DevaaateeeZasNeznaCas`: VA `0x4a88c0`
//! - `C_sledovacka::SaveGameGetSize`: VA `0x4a8940`
//! - `C_sledovacka::SaveGameSave`: VA `0x4a8a50`
//! - `C_sledovacka::SaveGameLoad`: VA `0x4a8fa0`
//! - `C_roads::GetNearNode`: VA `0x55b370`
#![forbid(unsafe_code)]

use crate::native_transform::{
    vector_add, vector_dot, vector_scale, vector_square, vector_sub, SMatrix,
};
use crate::road_network::{
    find_path, FindPathError, RoadNetwork, ROAD_INVALID_NODE, ROAD_LANE_STRIDE,
    ROAD_LINK_SNAP_OFFSET, ROAD_NODE_SNAP_OFFSET, ROAD_SUBLANES, ROAD_SUBLANE_STRIDE,
    ROAD_ZONE_BIT,
};
use crate::script_scheduler::ActorReferenceId;

// `C_sledovacka::S_ELEMENT::flags` (`C_sledovacka.h:16-43`).
pub const SLEDF_ROADS: u32 = 0x1;
pub const SLEDF_STRAIGHT: u32 = 0x2;
pub const SLEDF_BESIDE: u32 = 0x4;
pub const SLEDF_ESCAPE: u32 = 0x10;
pub const SLEDF_MOVE_BACKWARDS: u32 = 0x20;
pub const SLEDF_MOVE_ROADS: u32 = 0x40;
pub const SLEDF_SLEDOVANI: u32 = 0x100;
pub const SLEDF_ROBERTEK: u32 = 0x200;
pub const SLEDF_BOKOVKA: u32 = 0x400;
pub const SLEDF_ZPET_NI_KROK: u32 = 0x800;
pub const SLEDF_UNKNOWN_1000: u32 = 0x1000;
pub const SLEDF_PUSH_THROUGH: u32 = 0x10_0000;
pub const SLEDF_NATVRDO: u32 = 0x20_0000;
pub const SLEDF_LEFT_SIDE: u32 = 0x100_0000;
pub const SLEDF_ROBERTEK_ONCE: u32 = 0x200_0000;
pub const SLEDF_UNKNOWN_4000000: u32 = 0x400_0000;
pub const SLEDF_UNKNOWN_8000000: u32 = 0x800_0000;
pub const SLEDF_IN_FRONT: u32 = 0x2000_0000;
pub const SLEDF_AT_SIDE: u32 = 0x4000_0000;
pub const SLEDF_TO_SIDE: u32 = 0x8000_0000;

/// Flags carried over from `AddCarHunt` (`C_sledovacka.cpp:136-137`).
const HUNT_CARRIED_FLAGS: u32 = SLEDF_SLEDOVANI
    | SLEDF_ROBERTEK
    | SLEDF_BOKOVKA
    | SLEDF_ZPET_NI_KROK
    | SLEDF_UNKNOWN_1000
    | SLEDF_NATVRDO;

// `S_ELEMENT::vole_mode` (`C_sledovacka.h:47-50`).
pub const VOLE_TARGET: i32 = 1;
pub const VOLE_PLACE: i32 = 2;
pub const VOLE_ESCAPE: i32 = 3;
pub const VOLE_MOVE_TO: i32 = 4;

/// Savegame header version (`C_sledovacka.h:212`).
pub const SLEDOVACKA_SAVEGAME_VERSION: u16 = 6;
/// Packed header size (`S_sledovacka_savegame_head`, 4 bytes).
pub const SLEDOVACKA_SAVEGAME_HEAD_SIZE: usize = 4;
/// Packed record size (`S_sledovacka_savegame`, `0xb8` = 184 bytes).
pub const SLEDOVACKA_SAVEGAME_RECORD_SIZE: usize = 0xb8;
/// Native `S_car_node` byte size (`C_driver.h:90-123`, `0x70` = 112 bytes).
pub const SLEDOVACKA_CAR_NODE_SIZE: usize = 0x70;

/// Native `DRIVER_STATE_REVERSE_TO_NODE` (`C_driver.h:27`).
pub const DRIVER_STATE_REVERSE_TO_NODE: u32 = 0x10;
/// Native `DRIVER_STATE_BLOCKED` (`C_driver.h:40`).
pub const DRIVER_STATE_BLOCKED: u32 = 0x4000_0000;

/// Native `C_driver::mode` values (`C_driver.h:55-56`).
pub const DRIVER_MODE_TRAFFIC: i32 = 0;
pub const DRIVER_MODE_CHASE: i32 = 1;

/// Vehicle detail bits set by `AddCarHunt` / `AddCarMoveTo` (`C_Vehicle.h:348-349`).
pub const VEHDETAIL_BODY_COLLS_EACH_STEP: u32 = 0x400;
pub const VEHDETAIL_WHEEL_RAYS: u32 = 0x800;
/// Radar color passed to `mafiaIndicators.RadarAddCar` (`C_sledovacka.cpp:144`).
pub const SLEDOVACKA_RADAR_COLOR: u32 = 0xffff_0000;

/// `S_road_lanes::S_lane::type` values (`road_web.h:24-32`).
pub const ROAD_LANE_TYPE_NONE: u8 = 0;
pub const ROAD_LANE_TYPE_INNER: u8 = 1;
pub const ROAD_LANE_TYPE_TRAFFIC: u8 = 2;
pub const ROAD_LANE_TYPE_SIDE: u8 = 3;

/// `ACTSTATE_NONE` sentinel skipped by `SaveGameGetSize`/`SaveGameSave`.
pub const ACTSTATE_NONE: u32 = 0;

/// Native `MRG_ZERO` (`ls3df.h:48-49`).
const MRG_ZERO: f32 = f32::from_bits(0x322b_cc77);
/// Byte offset of `S_road_crossing::lanes[0]` (`road_web.h:74`).
const ROAD_CROSSING_LANES_BASE: usize = 0x1C;
/// Byte offset of `S_road_lanes::priority` within a `0x34`-byte lane entry (`road_web.h:45`).
const ROAD_LANES_PRIORITY_OFFSET: usize = 0x0C;
/// Byte offset of `S_road_lanes::lane[0]` within a `0x34`-byte lane entry (`road_web.h:50`).
const ROAD_LANES_SUBLANE_BASE: usize = 0x14;

/// Native `C_sledovacka::E_STATUS` (`C_sledovacka.h:61-67`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum SledovackaStatus {
    Done = 1,
    Failed = 2,
    DriverDead = 3,
    NoEnergy = 4,
}

/// Target actor kind checked by `AddCarHunt` (`C_sledovacka.cpp:113`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SledovackaTargetKind {
    Player,
    Entity,
    Other,
}

/// Semaphore source bound to a path node by `RecompilePath` (`C_sledovacka.cpp:649-672`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SledovackaSemaphoreRef {
    AxisX,
    AxisZ,
    Bridge(ActorReferenceId),
}

/// Bridge actor paired with its nearest crossing index (`C_sledovacka::S_BRIDGE`,
/// `C_sledovacka.h:71-75`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SledovackaBridge {
    pub actor: ActorReferenceId,
    /// Index into `RoadNetwork::nodes` (native `C_roads::crossings`).
    pub crossing: u16,
}

/// Parsed lane geometry for one crossing road (`S_road_lanes`, `road_web.h:36-58`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoadLaneSpec {
    pub priority: bool,
    pub lane_types: [u8; ROAD_SUBLANES],
    pub lane_widths: [f32; ROAD_SUBLANES],
}

/// Reads `S_road_lanes` fields from `RoadNetwork::nodes[crossing].bytes` at `conn_idx`.
pub fn read_road_lane_spec(
    roads: &RoadNetwork,
    crossing: u16,
    conn_idx: usize,
) -> Option<RoadLaneSpec> {
    if conn_idx >= ROAD_SUBLANES {
        return None;
    }
    let node = roads.nodes.get(usize::from(crossing))?;
    let base = ROAD_CROSSING_LANES_BASE + conn_idx * ROAD_LANE_STRIDE;
    let priority = node.bytes[base + ROAD_LANES_PRIORITY_OFFSET] != 0;
    let mut lane_types = [0u8; ROAD_SUBLANES];
    let mut lane_widths = [0.0f32; ROAD_SUBLANES];
    for sub in 0..ROAD_SUBLANES {
        let sub_off = base + ROAD_LANES_SUBLANE_BASE + sub * ROAD_SUBLANE_STRIDE;
        lane_types[sub] = node.bytes[sub_off + 2];
        lane_widths[sub] =
            f32::from_le_bytes(node.bytes[sub_off + 4..sub_off + 8].try_into().unwrap());
    }
    Some(RoadLaneSpec {
        priority,
        lane_types,
        lane_widths,
    })
}

/// `C_roads::GetPos` (`road_web.h:170-175`): crossing position, or road node
/// position when `ROAD_ZONE_BIT` is set.
pub fn road_get_pos(roads: &RoadNetwork, index: u16) -> Option<[f32; 3]> {
    if index & ROAD_ZONE_BIT != 0 {
        roads
            .links
            .get(usize::from(index & 0x7fff))
            .map(|link| link.position())
    } else {
        roads
            .nodes
            .get(usize::from(index))
            .map(|node| node.position())
    }
}

/// Reads `speed` (`f32`) for a road node (`+0x0C`) or crossing (`+0x10`).
fn road_node_speed(roads: &RoadNetwork, index: u16) -> f32 {
    if index & ROAD_ZONE_BIT != 0 {
        roads
            .links
            .get(usize::from(index & 0x7fff))
            .map(|link| {
                f32::from_le_bytes(
                    link.bytes[ROAD_LINK_SNAP_OFFSET..ROAD_LINK_SNAP_OFFSET + 4]
                        .try_into()
                        .unwrap(),
                )
            })
            .unwrap_or(0.0)
    } else {
        roads
            .nodes
            .get(usize::from(index))
            .map(|node| {
                f32::from_le_bytes(
                    node.bytes[ROAD_NODE_SNAP_OFFSET..ROAD_NODE_SNAP_OFFSET + 4]
                        .try_into()
                        .unwrap(),
                )
            })
            .unwrap_or(0.0)
    }
}

/// Path node owned by a chase driver (`S_car_node`, `C_driver.h:94-123`, `0x70` bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SledovackaCarNode {
    pub pos: [[f32; 3]; 4],
    pub distance: [f32; 4],
    pub lane: [u8; 4],
    pub cur_lane: u8,
    pub num_lanes: u8,
    pub num_type2: u8,
    pub speed: f32,
    pub reach_radius: f32,
    pub turn_radius: f32,
    pub priority: bool,
    pub straight_count_word: u32,
    pub turn_count_word: u32,
    pub road_node: u16,
    pub lanes_word: u32,
    pub semaphore_word: u32,
    pub fixed: bool,
    /// Resolved `(crossing_idx, conn_idx)` set by `PreparePath` / `SaveGameLoad`.
    pub lanes_ref: Option<(u16, usize)>,
    /// Resolved semaphore source set by `RecompilePath`.
    pub semaphore: Option<SledovackaSemaphoreRef>,
}

impl SledovackaCarNode {
    /// Serializes the exact 112-byte (`0x70`) native `S_car_node` layout.
    pub fn to_bytes(&self) -> [u8; SLEDOVACKA_CAR_NODE_SIZE] {
        let mut out = [0u8; SLEDOVACKA_CAR_NODE_SIZE];
        for i in 0..4 {
            let base = i * 12;
            out[base..base + 4].copy_from_slice(&self.pos[i][0].to_le_bytes());
            out[base + 4..base + 8].copy_from_slice(&self.pos[i][1].to_le_bytes());
            out[base + 8..base + 12].copy_from_slice(&self.pos[i][2].to_le_bytes());
        }
        for i in 0..4 {
            let base = 0x30 + i * 4;
            out[base..base + 4].copy_from_slice(&self.distance[i].to_le_bytes());
        }
        out[0x40..0x44].copy_from_slice(&self.lane);
        out[0x44] = self.cur_lane;
        out[0x45] = self.num_lanes;
        out[0x46] = self.num_type2;
        out[0x48..0x4c].copy_from_slice(&self.speed.to_le_bytes());
        out[0x4c..0x50].copy_from_slice(&self.reach_radius.to_le_bytes());
        out[0x50..0x54].copy_from_slice(&self.turn_radius.to_le_bytes());
        out[0x54] = u8::from(self.priority);
        out[0x58..0x5c].copy_from_slice(&self.straight_count_word.to_le_bytes());
        out[0x5c..0x60].copy_from_slice(&self.turn_count_word.to_le_bytes());
        out[0x60..0x62].copy_from_slice(&self.road_node.to_le_bytes());
        out[0x64..0x68].copy_from_slice(&self.lanes_word.to_le_bytes());
        out[0x68..0x6c].copy_from_slice(&self.semaphore_word.to_le_bytes());
        out[0x6c] = u8::from(self.fixed);
        out
    }

    /// Deserializes the exact 112-byte (`0x70`) native `S_car_node` layout.
    pub fn from_bytes(bytes: &[u8; SLEDOVACKA_CAR_NODE_SIZE]) -> Self {
        let mut pos = [[0.0f32; 3]; 4];
        for (i, slot) in pos.iter_mut().enumerate() {
            let base = i * 12;
            slot[0] = f32::from_le_bytes(bytes[base..base + 4].try_into().unwrap());
            slot[1] = f32::from_le_bytes(bytes[base + 4..base + 8].try_into().unwrap());
            slot[2] = f32::from_le_bytes(bytes[base + 8..base + 12].try_into().unwrap());
        }
        let mut distance = [0.0f32; 4];
        for (i, slot) in distance.iter_mut().enumerate() {
            let base = 0x30 + i * 4;
            *slot = f32::from_le_bytes(bytes[base..base + 4].try_into().unwrap());
        }
        let mut lane = [0u8; 4];
        lane.copy_from_slice(&bytes[0x40..0x44]);
        Self {
            pos,
            distance,
            lane,
            cur_lane: bytes[0x44],
            num_lanes: bytes[0x45],
            num_type2: bytes[0x46],
            speed: f32::from_le_bytes(bytes[0x48..0x4c].try_into().unwrap()),
            reach_radius: f32::from_le_bytes(bytes[0x4c..0x50].try_into().unwrap()),
            turn_radius: f32::from_le_bytes(bytes[0x50..0x54].try_into().unwrap()),
            priority: bytes[0x54] != 0,
            straight_count_word: u32::from_le_bytes(bytes[0x58..0x5c].try_into().unwrap()),
            turn_count_word: u32::from_le_bytes(bytes[0x5c..0x60].try_into().unwrap()),
            road_node: u16::from_le_bytes(bytes[0x60..0x62].try_into().unwrap()),
            lanes_word: u32::from_le_bytes(bytes[0x64..0x68].try_into().unwrap()),
            semaphore_word: u32::from_le_bytes(bytes[0x68..0x6c].try_into().unwrap()),
            fixed: bytes[0x6c] != 0,
            lanes_ref: None,
            semaphore: None,
        }
    }
}

/// Driver-side state and actor references held by a chase element (`C_driver`
/// fields touched by `C_sledovacka`, `C_sledovacka.h:221-258`, `C_driver.h`).
#[derive(Clone, Debug, PartialEq)]
pub struct SledovackaDriverRefs {
    pub state: u32,
    pub blocking_car: Option<ActorReferenceId>,
    pub lane_blocker: Option<ActorReferenceId>,
    pub ignored_target: Option<ActorReferenceId>,
    pub ignored_chased: Option<ActorReferenceId>,
    pub path: Vec<SledovackaCarNode>,
    pub next_node: u32,
    pub prev_node: i32,
    pub prev_pos: [f32; 3],
    pub lights_flash: [u8; 0x1c],
    pub horn_flash: [u8; 0x14],
    pub speed_limit: f32,
    pub unknown_180: i32,
    pub end_lane: i32,
    pub end_conn: u16,
    pub road_conn: u16,
    pub road_crossing: u16,
    pub end_dir: [f32; 2],
    pub tolerance_node: i32,
    pub end_speed: f32,
    pub car_axis: i32,
    pub traffic_orders: i32,
    pub flags: u32,
    pub steer: f32,
    pub mode: i32,
    pub power_factor: f32,
    pub follow_path: bool,
}

impl Default for SledovackaDriverRefs {
    fn default() -> Self {
        Self {
            state: 0,
            blocking_car: None,
            lane_blocker: None,
            ignored_target: None,
            ignored_chased: None,
            path: Vec::new(),
            next_node: 0,
            prev_node: 0,
            prev_pos: [0.0; 3],
            lights_flash: [0u8; 0x1c],
            horn_flash: [0u8; 0x14],
            speed_limit: 17.0,
            unknown_180: 0,
            end_lane: 0,
            end_conn: 0,
            road_conn: 0,
            road_crossing: 0,
            end_dir: [0.0; 2],
            tolerance_node: 0,
            end_speed: 0.0,
            car_axis: 0,
            traffic_orders: 0,
            flags: 0,
            steer: 0.0,
            mode: DRIVER_MODE_TRAFFIC,
            power_factor: 1.0,
            follow_path: true,
        }
    }
}

/// Active car chase record (`C_sledovacka::S_ELEMENT`, `C_sledovacka.h:77-109`).
#[derive(Clone, Debug, PartialEq)]
pub struct SledovackaElement {
    pub car: ActorReferenceId,
    /// Session-only association for a suspended command. No native save
    /// field, and autonomous or loaded manager entries have no script owner.
    pub script_owner: Option<ActorReferenceId>,
    /// Session-only identity of the arrest that started this chase. A later
    /// script order can name the very same driver, car and target.
    pub(crate) police_action_id: Option<u32>,
    pub driver: SledovackaDriverRefs,
    pub chased: Option<ActorReferenceId>,
    pub target: Option<ActorReferenceId>,
    pub target_pos: [f32; 3],
    pub flags: u32,
    /// `0` while active, or one of [`SledovackaStatus`] once ended.
    pub status: i32,
    pub vole_mode: i32,
    pub timer: u32,
    pub timer2: u32,
    pub blocking_car: Option<ActorReferenceId>,
    pub limit: f32,
    pub limit2: f32,
    pub horn_time: i32,
}

impl SledovackaElement {
    pub fn new(car: ActorReferenceId, vole_mode: i32, flags: u32) -> Self {
        Self {
            car,
            script_owner: None,
            police_action_id: None,
            driver: SledovackaDriverRefs::default(),
            chased: None,
            target: None,
            target_pos: [0.0; 3],
            flags,
            status: 0,
            vole_mode,
            timer: 0,
            timer2: 0,
            blocking_car: None,
            limit: 0.0,
            limit2: 0.0,
            horn_time: 0,
        }
    }
}

/// Car mutation contract for `C_sledovacka::RemoveCar` (`0x4a1c30`,
/// `C_sledovacka.cpp:452-480`).
pub trait SledovackaCarBackend {
    fn set_handbrake_lock(&mut self, car: ActorReferenceId, locked: bool);
    fn set_horn(&mut self, car: ActorReferenceId, on: bool);
    fn set_invisible(&mut self, car: ActorReferenceId, invisible: bool);
    fn set_dynamic_colls_off(&mut self, car: ActorReferenceId, off: bool);
    fn set_power(&mut self, car: ActorReferenceId, power: f32, force: bool);
    fn set_brake(&mut self, car: ActorReferenceId, brake: f32);
    fn actual_level(&self, car: ActorReferenceId) -> i32;
    fn set_actual_level(&mut self, car: ActorReferenceId, level: i32);
    fn set_axis(&mut self, car: ActorReferenceId, axis: u32);
    fn set_max_cut_time(&mut self, car: ActorReferenceId, seconds: f32);
}

/// Target snapshot supplied to `C_sledovacka::AddCarHunt` (`0x4a0760`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SledovackaHuntTarget {
    pub actor: ActorReferenceId,
    pub kind: SledovackaTargetKind,
    pub world_pos: [f32; 3],
    pub car: Option<ActorReferenceId>,
    pub car_is_actor_car: bool,
    pub car_power_applied: bool,
}

/// Host contract for `C_sledovacka::AddCarHunt` (`0x4a0760`, `C_sledovacka.cpp:104-182`).
pub trait SledovackaHuntHost {
    fn set_axis(&mut self, car: ActorReferenceId, axis: u32);
    fn set_engine_on(&mut self, car: ActorReferenceId, on: bool, instant: bool);
    fn set_handbrake_lock(&mut self, car: ActorReferenceId, locked: bool);
    fn radar_remove_car(&mut self, car: ActorReferenceId);
    fn radar_add_car(&mut self, car: ActorReferenceId, color: u32);
    fn levels_count(&self, car: ActorReferenceId) -> i32;
    fn set_actual_level(&mut self, car: ActorReferenceId, level: i32);
    fn car_vehicle_pos(&self, car: ActorReferenceId) -> [f32; 3];
    fn test_line_static(&self, origin: [f32; 3], delta: [f32; 3]) -> bool;
}

/// Host contract for `C_sledovacka::AddCarMoveTo` (`0x4a1220`, `C_sledovacka.cpp:303-447`).
pub trait SledovackaMoveToHost {
    fn set_axis(&mut self, car: ActorReferenceId, axis: u32);
    fn set_engine_on(&mut self, car: ActorReferenceId, on: bool, instant: bool);
    fn car_pos(&self, car: ActorReferenceId) -> [f32; 3];
    fn car_world_pos(&self, car: ActorReferenceId) -> [f32; 3];
}

/// Driven car geometry snapshot for `C_sledovacka::TickDriver` (`0x4a2a80`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SledovackaCarGeometry {
    pub ai_pos: [f32; 3],
    pub velocity: [f32; 3],
    pub vehicle_size_x: f32,
    pub speed: f32,
}

/// Blocking car geometry snapshot for `C_sledovacka::TickDriver` (`0x4a2a80`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SledovackaBlockerGeometry {
    /// Four local-space detour points from `C_car::GetNavigationPoints(size_x + 0.5)`.
    pub nav_points: [[f32; 3]; 4],
    pub dir: [f32; 3],
    pub model_right: [f32; 3],
    pub inv_model_matrix: SMatrix,
    pub world_matrix: SMatrix,
}

/// Host contract for `C_sledovacka::TickDriver` (`0x4a2a80`, `C_sledovacka.cpp:757-934`).
pub trait SledovackaTickDriverHost {
    fn car_geometry(&self, car: ActorReferenceId) -> SledovackaCarGeometry;
    fn blocker_geometry(&self, blocker: ActorReferenceId, margin: f32)
        -> SledovackaBlockerGeometry;
    fn tick_driver(
        &mut self,
        driver: &mut SledovackaDriverRefs,
        car: ActorReferenceId,
        time_ms: u32,
    );
    fn test_line_v(&self, origin: [f32; 3], delta: [f32; 3]) -> bool;
    fn set_brake(&mut self, car: ActorReferenceId, brake: f32);
}

/// Actor metadata contract for `SaveGameGetSize` / `SaveGameSave` (`0x4a8940` / `0x4a8a50`).
pub trait SledovackaSaveHost {
    fn is_not_saved(&self, actor: ActorReferenceId) -> bool;
    fn act_state(&self, actor: ActorReferenceId) -> u32;
    fn actor_guid(&self, actor: ActorReferenceId) -> i32;
}

/// Host contract for `SaveGameLoad` (`0x4a8fa0`).
pub trait SledovackaLoadHost: SledovackaCarBackend {
    fn actor_from_guid(&self, guid: i32) -> Option<ActorReferenceId>;
    fn set_detail_flags(&mut self, car: ActorReferenceId, flags: i32);
    fn radar_remove_car(&mut self, car: ActorReferenceId);
    fn radar_add_car(&mut self, car: ActorReferenceId, color: u32);
}

/// `C_roads::GetNearNode` (VA `0x55b370`, `road_web.cpp:357-416`): binary
/// search over `RoadNetwork::links` (native `C_roads::nodes`, sorted by X),
/// returning the nearest link index (`0..links.len()`) or [`ROAD_INVALID_NODE`]
/// (`0xFFFF`) when empty.
pub fn road_get_near_node(roads: &RoadNetwork, pos: [f32; 3]) -> u16 {
    let links = &roads.links;
    if links.is_empty() {
        return ROAD_INVALID_NODE;
    }
    let last = (links.len() - 1) as u16;
    let mid_start: u16 = if pos[0] < links[0].position()[0] {
        0
    } else if pos[0] > links[last as usize].position()[0] {
        last
    } else {
        let mut lo: u16 = 0;
        let mut hi: u16 = last;
        loop {
            let mid = ((u32::from(lo) + u32::from(hi)) / 2) as u16;
            if pos[0] < links[mid as usize].position()[0] {
                hi = mid;
            } else {
                lo = mid;
            }
            if hi.saturating_sub(lo) <= 1 {
                break mid;
            }
        }
    };

    let mut best = 3.4e38_f32;
    let mut nearest = ROAD_INVALID_NODE;

    let mut down = mid_start;
    while down != ROAD_INVALID_NODE {
        let p = links[down as usize].position();
        let dy = pos[1] - p[1];
        let dx = pos[0] - p[0];
        if dx * dx > best {
            break;
        }
        let dz = pos[2] - p[2];
        let dist = dx * dx + dy * dy + dz * dz;
        if dist < best {
            best = dist;
            nearest = down;
        }
        down = down.wrapping_sub(1);
    }

    let mut up = mid_start.wrapping_add(1);
    while (up as usize) < links.len() {
        let p = links[up as usize].position();
        let dy = pos[1] - p[1];
        let dx = p[0] - pos[0];
        if dx * dx > best {
            break;
        }
        let dz = p[2] - pos[2];
        let dist = dx * dx + dy * dy + dz * dz;
        if dist < best {
            best = dist;
            nearest = up;
        }
        up = up.wrapping_add(1);
    }

    nearest
}

/// `AngleTo2` (`C_actor.cpp:1758-1768`): signed angle difference brought into `[-pi, pi]`.
fn angle_to_2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let aa = a[1].atan2(a[0]);
    let ab = b[1].atan2(b[0]);
    let mut angle = ab - aa;
    let pi = std::f32::consts::PI;
    if angle < -pi {
        angle += pi * 2.0;
    }
    if angle > pi {
        angle -= pi * 2.0;
    }
    angle
}

/// `S_vector2::Intersection` (`road_web.h:96-105`, GAME `0x4af150`).
fn line2_intersection(p1: [f32; 2], d1: [f32; 2], p2: [f32; 2], d2: [f32; 2]) -> Option<[f32; 2]> {
    let cross = d1[0] * d2[1] - d1[1] * d2[0];
    if cross.abs() < MRG_ZERO {
        return None;
    }
    let t = ((p1[1] - p2[1]) * d2[0] - (p1[0] - p2[0]) * d2[1]) / cross;
    Some([p1[0] + d1[0] * t, p1[1] + d1[1] * t])
}

/// `S_plane::Intersection` (`C_sledovacka.cpp:736-744`).
fn plane_line_intersection(
    normal: [f32; 3],
    d: f32,
    pos: [f32; 3],
    dir: [f32; 3],
) -> Option<[f32; 3]> {
    let denom = vector_dot(normal, dir);
    if denom.abs() < MRG_ZERO {
        return None;
    }
    let t = -(vector_dot(normal, pos) + d) / denom;
    Some(vector_add(pos, vector_scale(dir, t)))
}

/// Row-vector * row-major 4x4 matrix (including translation row 3).
fn transform_point(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8] + e[12],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9] + e[13],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10] + e[14],
    ]
}

/// Row-vector * upper-left 3x3 of row-major 4x4 matrix (translation zeroed).
fn rotate_vector(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10],
    ]
}

fn vec3_magnitude(v: [f32; 3]) -> f32 {
    vector_square(v).sqrt()
}

fn vec3_normalize(v: [f32; 3]) -> [f32; 3] {
    let len = vec3_magnitude(v);
    if len > MRG_ZERO {
        let inv = 1.0 / len;
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        v
    }
}

fn vec3_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = vec3_magnitude(a) * vec3_magnitude(b);
    if denom <= MRG_ZERO {
        return 0.0;
    }
    (vector_dot(a, b) / denom).clamp(-1.0, 1.0).acos()
}

/// Owned `C_sledovacka` state (`game.h:571`).
#[derive(Clone, Debug, PartialEq)]
pub struct SledovackaState {
    bridges: Vec<SledovackaBridge>,
    elements: Vec<SledovackaElement>,
    /// Native static `C_sledovacka::change_tables` (VA `0x634a18`, initialized
    /// to `true` in `.data`).
    change_tables: bool,
    /// Native `C_sledovacka::road_net != NULL` latch set by `AddCarHunt` /
    /// `AddCarMoveTo` / `SaveGameLoad`.
    road_net_bound: bool,
}

impl Default for SledovackaState {
    fn default() -> Self {
        Self::new()
    }
}

impl SledovackaState {
    /// `C_sledovacka::C_sledovacka` (VA `0x4a0320`).
    pub fn new() -> Self {
        Self {
            bridges: Vec::new(),
            elements: Vec::new(),
            change_tables: true,
            road_net_bound: false,
        }
    }

    /// `C_sledovacka::EnableChangeTables` (VA `0x4a0350`).
    pub fn enable_change_tables(&mut self, enable: bool) {
        self.change_tables = enable;
    }

    pub fn change_tables(&self) -> bool {
        self.change_tables
    }

    pub fn road_net_bound(&self) -> bool {
        self.road_net_bound
    }

    pub fn bridges(&self) -> &[SledovackaBridge] {
        &self.bridges
    }

    pub fn elements(&self) -> &[SledovackaElement] {
        &self.elements
    }

    pub fn elements_mut(&mut self) -> &mut [SledovackaElement] {
        &mut self.elements
    }

    /// `C_sledovacka::Init` (VA `0x4a0360`, `C_sledovacka.cpp:53-73`).
    ///
    /// Scans mission bridge actors in **reverse** order. For each bridge,
    /// finds the nearest road node (`GetNearNode`), reads its endpoint
    /// crossings `(cross0, cross1)` from `RoadLink::backrefs()`, and records
    /// the nearer crossing in `bridges`.
    pub fn init(&mut self, roads: &RoadNetwork, bridge_actors: &[(ActorReferenceId, [f32; 3])]) {
        for &(actor, world_pos) in bridge_actors.iter().rev() {
            let near = road_get_near_node(roads, world_pos);
            if near == ROAD_INVALID_NODE {
                continue;
            }
            let node_index = usize::from(near & 0x7fff);
            let Some(link) = roads.links.get(node_index) else {
                continue;
            };
            let (cross0, cross1) = link.backrefs();
            let (Some(c0), Some(c1)) = (
                roads.nodes.get(usize::from(cross0)),
                roads.nodes.get(usize::from(cross1)),
            ) else {
                continue;
            };
            let d0 = vector_sub(c0.position(), world_pos);
            let d1 = vector_sub(c1.position(), world_pos);
            let crossing = if vector_square(d0) < vector_square(d1) {
                cross0
            } else {
                cross1
            };
            self.bridges.push(SledovackaBridge { actor, crossing });
        }
    }

    /// `C_sledovacka::Done` (VA `0x4a0660`, `C_sledovacka.cpp:77-83`):
    /// clears all chase elements (and their drivers) and all bridge mappings.
    pub fn done(&mut self) {
        self.elements.clear();
        self.bridges.clear();
    }

    /// `C_sledovacka::HoniMiHoNekdoZKanclu` (VA `0x4a0700`): reports whether
    /// `car` is currently tracked in `elements` (reverse scan).
    pub fn has_car(&self, car: ActorReferenceId) -> bool {
        self.elements.iter().rev().any(|e| e.car == car)
    }

    /// Inserts a chase element if `element.car` is not already tracked.
    pub fn add_element(&mut self, element: SledovackaElement) -> bool {
        if self.has_car(element.car) {
            return false;
        }
        self.elements.push(element);
        true
    }

    /// `C_sledovacka::AddCarHunt` (VA `0x4a0760`, `C_sledovacka.cpp:104-182`).
    ///
    /// Enrolls `car` chasing `target` (player or entity) or heading to `pos`
    /// without a target. Configures vehicle detail flags, engine, handbrake,
    /// radar marker and AI level, then checks immediate line-of-sight proximity
    /// (< 12 m) to mark `STATUS_DONE` when the target is already stationary in
    /// front of the car.
    #[allow(clippy::too_many_arguments)]
    pub fn add_car_hunt<H: SledovackaHuntHost>(
        &mut self,
        car: ActorReferenceId,
        target: Option<SledovackaHuntTarget>,
        flags: u32,
        time_secs: u32,
        pos: [f32; 3],
        factor: f32,
        host: &mut H,
    ) -> bool {
        if self.has_car(car) {
            return false;
        }
        if let Some(t) = target {
            if t.kind != SledovackaTargetKind::Player && t.kind != SledovackaTargetKind::Entity {
                return false;
            }
        }
        host.set_axis(car, VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS);
        host.set_engine_on(car, true, true);
        self.push_hunt(
            car,
            target.map(|t| (t.actor, t.car)),
            flags,
            time_secs,
            pos,
            factor,
        );

        host.set_handbrake_lock(car, true);
        host.radar_remove_car(car);
        host.radar_add_car(car, SLEDOVACKA_RADAR_COLOR);
        self.bind_hunt_roads();
        if self.change_tables {
            let levels = host.levels_count(car);
            if levels > 1 {
                host.set_actual_level(car, levels - 1);
            }
        }

        let car_vpos = host.car_vehicle_pos(car);
        let goal = match target {
            Some(t) => [t.world_pos[0], t.world_pos[1] + 1.0, t.world_pos[2]],
            None => [pos[0], pos[1] + 1.0, pos[2]],
        };
        let dir = vector_sub(goal, car_vpos);
        if vec3_magnitude(dir) < 12.0 && !host.test_line_static(car_vpos, dir) {
            if let Some(last) = self.elements.last_mut() {
                match target {
                    Some(t) => match t.car {
                        Some(_) if t.car_is_actor_car => {
                            if !t.car_power_applied {
                                last.status = SledovackaStatus::Done as i32;
                            }
                        }
                        _ => last.status = SledovackaStatus::Done as i32,
                    },
                    None => last.status = SledovackaStatus::Done as i32,
                }
            }
        }
        true
    }

    /// State shared with the fallible session bindings. The caller has
    /// checked for duplication and has started the engine. A scoped car
    /// with identity zero is valid, only an absent handle is null.
    /// mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:117-141.
    pub(crate) fn push_hunt(
        &mut self,
        car: ActorReferenceId,
        target: Option<(ActorReferenceId, Option<ActorReferenceId>)>,
        flags: u32,
        time_secs: u32,
        pos: [f32; 3],
        factor: f32,
    ) {
        let mode = if target.is_some() {
            VOLE_TARGET
        } else {
            VOLE_PLACE
        };
        let mut element =
            SledovackaElement::new(car, mode, SLEDF_ROADS | (flags & HUNT_CARRIED_FLAGS));
        if let Some((actor, vehicle)) = target {
            element.target = Some(actor);
            element.chased = vehicle;
        } else {
            element.target_pos = pos;
        }
        element.driver = SledovackaDriverRefs {
            ignored_target: element.target,
            ignored_chased: element.chased,
            end_speed: 1000.0,
            next_node: 0,
            power_factor: factor,
            mode: DRIVER_MODE_CHASE,
            ..SledovackaDriverRefs::default()
        };
        element.limit = time_secs as f32 * 1000.0;
        self.elements.push(element);
    }

    pub(crate) fn bind_hunt_roads(&mut self) {
        self.road_net_bound = true;
    }

    /// `C_sledovacka::AddCarMoveTo` (VA `0x4a1220`, `C_sledovacka.cpp:303-447`).
    ///
    /// Enrolls `car` driving to `pos`: backwards straight in 2 nodes
    /// (`SLEDF_MOVE_BACKWARDS` + `DRIVER_STATE_REVERSE_TO_NODE`), or forward
    /// along `roads` (`SLEDF_MOVE_ROADS` + `flags & SLEDF_NATVRDO`) with first/
    /// last road-node pruning, `PreparePath`, `RecompilePath`, and start/end
    /// node framing.
    #[allow(clippy::too_many_arguments)]
    pub fn add_car_move_to<H: SledovackaMoveToHost>(
        &mut self,
        car: ActorReferenceId,
        pos: [f32; 3],
        backwards: bool,
        stop: bool,
        flags: u32,
        roads: &RoadNetwork,
        host: &mut H,
    ) -> bool {
        if self.has_car(car) {
            return false;
        }
        host.set_axis(car, VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS);
        host.set_engine_on(car, true, true);
        self.push_move_to(
            car,
            pos,
            backwards,
            stop,
            flags,
            Some(roads),
            host.car_world_pos(car),
            || host.car_pos(car),
        )
        .unwrap_or(false)
    }

    /// The two-node reverse path does not access roads. The session can
    /// therefore execute it even in a scene with no road network.
    /// mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:303-447, Game.exe
    /// RVAs 0xa1220-0xa1c30. A valid but unreachable route returns false
    /// with the published element at next_node=0. Preserve malformed-data
    /// errors separately so the session can report them to the issuer.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_move_to(
        &mut self,
        car: ActorReferenceId,
        pos: [f32; 3],
        backwards: bool,
        stop: bool,
        flags: u32,
        roads: Option<&RoadNetwork>,
        world_pos: [f32; 3],
        local_pos: impl FnOnce() -> [f32; 3],
    ) -> Result<bool, FindPathError> {
        let driver = SledovackaDriverRefs {
            next_node: 0,
            power_factor: 1.0,
            mode: DRIVER_MODE_TRAFFIC,
            end_speed: if stop { 0.0 } else { 1000.0 },
            ..SledovackaDriverRefs::default()
        };
        let mut element = SledovackaElement {
            car,
            script_owner: None,
            police_action_id: None,
            driver,
            chased: None,
            target: None,
            target_pos: [0.0; 3],
            flags: 0,
            status: 0,
            vole_mode: VOLE_MOVE_TO,
            timer: 0,
            timer2: 0,
            blocking_car: None,
            limit: 0.0,
            limit2: 0.0,
            horn_time: 0,
        };

        if backwards {
            element.flags = SLEDF_MOVE_BACKWARDS;
            let mut node = SledovackaCarNode {
                cur_lane: 0,
                num_lanes: 1,
                num_type2: 1,
                speed: 2.5,
                reach_radius: 2.0,
                priority: true,
                ..SledovackaCarNode::default()
            };
            node.pos[0] = world_pos;
            element.driver.path.push(node);
            node.pos[0] = pos;
            element.driver.path.push(node);
            element.driver.next_node = 1;
            element.driver.state = DRIVER_STATE_REVERSE_TO_NODE;
            self.elements.push(element);
            return Ok(true);
        }

        element.flags = SLEDF_MOVE_ROADS | (flags & SLEDF_NATVRDO);
        self.elements.push(element);
        let elem_idx = self.elements.len() - 1;
        let Some(roads) = roads else {
            return Ok(false);
        };
        self.road_net_bound = true;

        let near_from = road_get_near_node(roads, local_pos());
        let near_to = road_get_near_node(roads, pos);
        let from = if near_from == ROAD_INVALID_NODE {
            ROAD_INVALID_NODE
        } else {
            near_from | ROAD_ZONE_BIT
        };
        let to = if near_to == ROAD_INVALID_NODE {
            ROAD_INVALID_NODE
        } else {
            near_to | ROAD_ZONE_BIT
        };

        if from != ROAD_INVALID_NODE && to != ROAD_INVALID_NODE {
            let mut start_node = SledovackaCarNode {
                cur_lane: 0,
                num_lanes: 1,
                num_type2: 1,
                speed: 5.0,
                reach_radius: 1.5,
                priority: true,
                ..SledovackaCarNode::default()
            };
            start_node.pos[0] = world_pos;

            if from != to {
                let mut raw_path = Vec::new();
                if !find_path(roads, from, to, &mut raw_path)? {
                    return Ok(false);
                }
                if raw_path.len() >= 2 {
                    if let (Some(p0), Some(p1)) = (
                        road_get_pos(roads, raw_path[0]),
                        road_get_pos(roads, raw_path[1]),
                    ) {
                        if vector_dot(vector_sub(world_pos, p0), vector_sub(world_pos, p1)) < 0.0 {
                            raw_path.remove(0);
                        }
                    }
                }
                if raw_path.len() > 1 {
                    let last = raw_path[raw_path.len() - 1];
                    let prev = raw_path[raw_path.len() - 2];
                    if let (Some(p_last), Some(p_prev)) =
                        (road_get_pos(roads, last), road_get_pos(roads, prev))
                    {
                        if vector_dot(vector_sub(pos, p_last), vector_sub(pos, p_prev)) < 0.0 {
                            raw_path.pop();
                        }
                    }
                } else if let Some(&only) = raw_path.first() {
                    if let Some(p_only) = road_get_pos(roads, only) {
                        if vector_dot(vector_sub(pos, world_pos), vector_sub(pos, p_only)) < 0.0 {
                            raw_path.pop();
                        }
                    }
                }
                for road_node in raw_path {
                    let n = SledovackaCarNode {
                        road_node,
                        ..SledovackaCarNode::default()
                    };
                    self.elements[elem_idx].driver.path.push(n);
                }
                if self.prepare_path(elem_idx, roads) {
                    if !self.recompile_path(elem_idx, roads) {
                        self.elements[elem_idx].driver.path.clear();
                        self.elements[elem_idx].driver.next_node = 0;
                    }
                } else {
                    self.elements[elem_idx].driver.path.clear();
                    self.elements[elem_idx].driver.next_node = 0;
                }
            }

            self.elements[elem_idx].driver.path.insert(0, start_node);
            let prev_pos = self.elements[elem_idx]
                .driver
                .path
                .last()
                .map(|n| n.pos[0])
                .unwrap_or(world_pos);
            let mut end_node = SledovackaCarNode {
                cur_lane: 0,
                num_lanes: 1,
                num_type2: 1,
                speed: 5.0,
                reach_radius: 1.5,
                priority: true,
                ..SledovackaCarNode::default()
            };
            end_node.pos[0] = pos;
            end_node.distance[0] = vec3_magnitude(vector_sub(pos, prev_pos));
            self.elements[elem_idx].driver.path.push(end_node);
        }

        self.elements[elem_idx].driver.next_node = 1;
        Ok(true)
    }

    /// `C_sledovacka::RemoveCar` (VA `0x4a1c30`, `C_sledovacka.cpp:452-480`).
    ///
    /// Scans `elements` from the back. When `car` is found, restores its
    /// vehicle flags/controls/level and removes the element via ordered erase.
    /// Returns `true` if the car was removed.
    pub fn remove_car<B: SledovackaCarBackend>(
        &mut self,
        car: ActorReferenceId,
        backend: &mut B,
    ) -> bool {
        self.remove_live_car(car, |brake, reset_level| {
            backend.set_handbrake_lock(car, false);
            backend.set_horn(car, false);
            backend.set_invisible(car, false);
            backend.set_dynamic_colls_off(car, false);
            if brake {
                backend.set_power(car, 0.0, true);
                backend.set_brake(car, 1.0);
            }
            if reset_level && backend.actual_level(car) > 0 {
                backend.set_actual_level(car, 0);
            }
            backend.set_axis(car, 0);
            backend.set_max_cut_time(car, 1.0);
            Ok::<_, std::convert::Infallible>(())
        })
        .unwrap_or_else(|never| match never {})
    }

    /// Remove only after all fallible live car/level/collision operations.
    /// Failed operations leave the element and the completed write prefix.
    pub(crate) fn remove_live_car<E>(
        &mut self,
        car: ActorReferenceId,
        restore: impl FnOnce(bool, bool) -> Result<(), E>,
    ) -> Result<bool, E> {
        if let Some(i) = self.elements.iter().rposition(|element| element.car == car) {
            let element = &self.elements[i];
            let brake = element.status != SledovackaStatus::DriverDead as i32;
            let reset_level =
                self.change_tables || matches!(element.vole_mode, VOLE_ESCAPE | VOLE_MOVE_TO);
            restore(brake, reset_level)?;
            self.elements.remove(i);
            return Ok(true);
        }
        Ok(false)
    }

    /// `C_sledovacka::PreparePath` (VA `0x4a28c0`, `C_sledovacka.cpp:687-732`).
    ///
    /// Resolves each path node's `lanes_ref` (`(crossing, conn_idx)`) by
    /// walking back from `path[0]` past any road nodes to the starting
    /// crossing, then advancing across each crossing connection along the path.
    pub fn prepare_path(&mut self, index: usize, roads: &RoadNetwork) -> bool {
        let Some(elem) = self.elements.get_mut(index) else {
            return false;
        };
        let path = &mut elem.driver.path;
        if path.len() < 2 {
            return false;
        }
        let mut prev = path[1].road_node;
        let mut n = path[0].road_node;
        let cap = roads.links.len() + 1;
        let mut steps = 0usize;
        while n & ROAD_ZONE_BIT != 0 {
            if steps >= cap {
                return false;
            }
            steps += 1;
            let Some(link) = roads.links.get(usize::from(n & 0x7fff)) else {
                return false;
            };
            let (c0, c1) = link.endpoints();
            let next = if c0 == prev { c1 } else { c0 };
            prev = n;
            n = next;
        }
        let Some(start_crossing) = roads.nodes.get(usize::from(n)) else {
            return false;
        };
        let Some(conn_idx) = (0..ROAD_SUBLANES).find(|&k| start_crossing.lane_flag(k) == prev)
        else {
            return false;
        };
        let mut current_lanes = (n, conn_idx);
        let path_len = path.len();
        for j in 0..path_len {
            let rn = path[j].road_node;
            path[j].lanes_ref = Some(current_lanes);
            if rn & ROAD_ZONE_BIT == 0 && j + 1 < path_len {
                let next_rn = path[j + 1].road_node;
                let Some(cross) = roads.nodes.get(usize::from(rn)) else {
                    return false;
                };
                let Some(k) = (0..ROAD_SUBLANES).find(|&c| cross.lane_flag(c) == next_rn) else {
                    return false;
                };
                current_lanes = (rn, k);
            }
        }
        true
    }

    /// `C_sledovacka::RecompilePath` (VA `0x4a1da0`, `C_sledovacka.cpp:498-680`).
    ///
    /// Computes per-lane node positions, speeds, reach radii, crossing-turn
    /// line intersections, semaphore bindings (bridge or X/Z axis), and segment
    /// distances for `elements[index].driver.path`.
    pub fn recompile_path(&mut self, index: usize, roads: &RoadNetwork) -> bool {
        if index >= self.elements.len() {
            return false;
        }
        let path_len = self.elements[index].driver.path.len();
        if path_len == 0 {
            return true;
        }
        // Pass 1: speed, reach_radius, base position.
        {
            let path = &mut self.elements[index].driver.path;
            for node in path.iter_mut() {
                node.speed = road_node_speed(roads, node.road_node);
                node.reach_radius = if node.road_node & ROAD_ZONE_BIT != 0 {
                    2.5
                } else {
                    4.1
                };
                let p = road_get_pos(roads, node.road_node).unwrap_or([0.0; 3]);
                node.pos = [p; 4];
            }
        }
        // Pass 2: lateral lane offsets from road direction normal.
        for i in 0..path_len {
            let rn = self.elements[index].driver.path[i].road_node;
            let lanes_ref = self.elements[index].driver.path[i].lanes_ref;
            let spec = lanes_ref
                .and_then(|(c, conn)| read_road_lane_spec(roads, c, conn))
                .unwrap_or_default();
            let (e0, e1) = if path_len == 1 {
                (0, 0)
            } else if i == 0 {
                (0, 1)
            } else if i == path_len - 1 {
                (i - 1, i)
            } else {
                (i - 1, i + 1)
            };
            let p0 = road_get_pos(roads, self.elements[index].driver.path[e0].road_node)
                .unwrap_or([0.0; 3]);
            let p1 = road_get_pos(roads, self.elements[index].driver.path[e1].road_node)
                .unwrap_or([0.0; 3]);
            let dir = [p1[0] - p0[0], p1[2] - p0[2]];
            let mut normal = [dir[1], -dir[0]];
            let len = (normal[0] * normal[0] + normal[1] * normal[1]).sqrt();
            if len > MRG_ZERO {
                let r = 1.0 / len;
                normal[0] *= r;
                normal[1] *= r;
            }
            let mut no_23 = true;
            let mut no_lanes = true;
            for k in 0..ROAD_SUBLANES {
                let lt = spec.lane_types[k];
                if lt == ROAD_LANE_TYPE_TRAFFIC || lt == ROAD_LANE_TYPE_SIDE {
                    no_23 = false;
                    no_lanes = false;
                    break;
                }
                if lt == ROAD_LANE_TYPE_INNER {
                    no_lanes = false;
                }
            }
            let node = &mut self.elements[index].driver.path[i];
            node.priority = spec.priority;
            node.fixed = rn & ROAD_ZONE_BIT != 0;
            let mut num = 0u8;
            let mut num2 = 0u8;
            if no_lanes {
                let half_w = spec.lane_widths[0] * 0.5;
                node.pos[0][0] += normal[0] * half_w;
                node.pos[0][2] += normal[1] * half_w;
                node.lane[0] = 0;
                num = 1;
                num2 = 1;
            } else {
                let mut offset = 0.0f32;
                for k in 0..ROAD_SUBLANES {
                    let lt = spec.lane_types[k];
                    let w = spec.lane_widths[k];
                    if lt == ROAD_LANE_TYPE_TRAFFIC
                        || lt == ROAD_LANE_TYPE_SIDE
                        || (no_23 && lt == ROAD_LANE_TYPE_INNER)
                    {
                        offset += w * 0.5;
                        let slot = usize::from(num);
                        if slot < 4 {
                            node.pos[slot][0] += normal[0] * offset;
                            node.pos[slot][2] += normal[1] * offset;
                            node.lane[slot] = k as u8;
                        }
                        num += 1;
                        offset += w * 0.5;
                        if lt == ROAD_LANE_TYPE_TRAFFIC {
                            num2 += 1;
                        }
                    } else {
                        offset += w;
                    }
                }
            }
            node.cur_lane = 0;
            node.num_lanes = num;
            node.num_type2 = num2;
        }
        // Pass 3: crossing turn intersections.
        if path_len >= 5 {
            let path = &mut self.elements[index].driver.path;
            for i in 2..path_len - 2 {
                if !path[i].fixed {
                    let prev1_lane = usize::from(path[i - 1].cur_lane).min(3);
                    let prev2_lane = usize::from(path[i - 2].cur_lane).min(3);
                    let p_prev1 = path[i - 1].pos[prev1_lane];
                    let p_prev2 = path[i - 2].pos[prev2_lane];
                    let a = [p_prev1[0], p_prev1[2]];
                    let b = [p_prev1[0] - p_prev2[0], p_prev1[2] - p_prev2[2]];
                    let next_lanes = usize::from(path[i + 1].num_lanes).min(4);
                    for k in 0..next_lanes {
                        let p_next1 = path[i + 1].pos[k];
                        let p_next2 = path[i + 2].pos[k];
                        let c = [p_next1[0], p_next1[2]];
                        let d = [p_next1[0] - p_next2[0], p_next1[2] - p_next2[2]];
                        let angle = angle_to_2(d, b).abs();
                        if angle < 2.65 && angle > 0.35 {
                            if let Some(mut r) = line2_intersection(a, b, c, d) {
                                if angle < 1.35 {
                                    let dc = [(c[0] - r[0]) * 0.55, (c[1] - r[1]) * 0.55];
                                    let da = [(a[0] - r[0]) * 0.1, (a[1] - r[1]) * 0.1];
                                    r[0] += da[0] + dc[0];
                                    r[1] += da[1] + dc[1];
                                }
                                path[i].pos[k][0] = r[0];
                                path[i].pos[k][2] = r[1];
                            }
                        }
                    }
                    path[i].fixed = true;
                }
            }
        }
        // Pass 4: semaphore phase bindings on nodes preceding semaphore crossings.
        for i in (1..path_len).rev() {
            let rn = self.elements[index].driver.path[i].road_node;
            if rn & ROAD_ZONE_BIT == 0 {
                let has_sem = roads
                    .nodes
                    .get(usize::from(rn))
                    .map(|n| n.semaphore())
                    .unwrap_or(false);
                if has_sem {
                    let sem_ref = if let Some(bridge_actor) = self.bridge_for_crossing(rn) {
                        SledovackaSemaphoreRef::Bridge(bridge_actor)
                    } else {
                        let p_prev = self.elements[index].driver.path[i - 1].pos[0];
                        let p_cur = self.elements[index].driver.path[i].pos[0];
                        if (p_prev[0] - p_cur[0]).abs() > (p_prev[2] - p_cur[2]).abs() {
                            SledovackaSemaphoreRef::AxisX
                        } else {
                            SledovackaSemaphoreRef::AxisZ
                        }
                    };
                    self.elements[index].driver.path[i - 1].semaphore = Some(sem_ref);
                }
            }
        }
        // Pass 5: lane-to-lane distances from previous node.
        {
            let path = &mut self.elements[index].driver.path;
            for i in 0..path_len.saturating_sub(1) {
                let count = usize::from(path[i + 1].num_lanes).min(4);
                for k in (0..count).rev() {
                    let d = vector_sub(path[i].pos[k], path[i + 1].pos[k]);
                    path[i + 1].distance[k] = vec3_magnitude(d);
                }
            }
        }
        true
    }

    /// `C_sledovacka::TickDriver` (VA `0x4a2a80`, `C_sledovacka.cpp:757-934`).
    ///
    /// When unblocked, ticks the driver directly. When blocked by another car,
    /// computes two local-space detour points via plane intersection, projects
    /// them to world space plus 200 m / 400 m continuations, splices all 4
    /// temporary nodes into the path for the driver tick, removes them,
    /// re-selects the nearest visible target node, and applies gentle braking
    /// (`0.3`) above `30.0` m/s.
    pub fn tick_driver<H: SledovackaTickDriverHost>(
        &mut self,
        index: usize,
        time_ms: u32,
        host: &mut H,
    ) {
        if index >= self.elements.len() {
            return;
        }
        let blocked_flag = (self.elements[index].driver.state & DRIVER_STATE_BLOCKED) != 0;
        if !blocked_flag && self.elements[index].blocking_car.is_none() {
            let car = self.elements[index].car;
            host.tick_driver(&mut self.elements[index].driver, car, time_ms);
            return;
        }
        if blocked_flag
            && self.elements[index].driver.blocking_car != self.elements[index].blocking_car
        {
            self.elements[index].blocking_car = self.elements[index].driver.blocking_car;
        }
        let Some(blocker) = self.elements[index].blocking_car else {
            let car = self.elements[index].car;
            host.tick_driver(&mut self.elements[index].driver, car, time_ms);
            return;
        };

        let car = self.elements[index].car;
        let car_geom = host.car_geometry(car);
        let blocker_geom = host.blocker_geometry(blocker, car_geom.vehicle_size_x + 0.5);

        let [mut p1, mut p2, p3_orig, p4_orig] = blocker_geom.nav_points;
        let angle = vec3_angle_to(car_geom.velocity, blocker_geom.dir);
        let from = transform_point(car_geom.ai_pos, &blocker_geom.inv_model_matrix);
        let dir = rotate_vector(car_geom.velocity, &blocker_geom.inv_model_matrix);

        if angle > 1.05 && angle < 2.1 {
            // Across the blocking car.
            if vector_dot(car_geom.velocity, blocker_geom.model_right) > 0.0 {
                let pt = plane_line_intersection([-1.0, 0.0, 0.0], 0.0, from, dir)
                    .unwrap_or([0.0, 0.0, 1.0]);
                if pt[2] < 0.0 {
                    p1 = p3_orig;
                    p2 = p4_orig;
                }
            } else {
                let pt = plane_line_intersection([1.0, 0.0, 0.0], 0.0, from, dir)
                    .unwrap_or([0.0, 0.0, 1.0]);
                if pt[2] > 0.0 {
                    std::mem::swap(&mut p1, &mut p2);
                } else {
                    p1 = p4_orig;
                    p2 = p3_orig;
                }
            }
        } else {
            // Along the blocking car.
            if vector_dot(blocker_geom.dir, car_geom.velocity) > 0.0 {
                let pt = plane_line_intersection([0.0, 0.0, -1.0], 0.0, from, dir)
                    .unwrap_or([1.0, 0.0, 0.0]);
                if pt[0] < 0.0 {
                    p2 = p1;
                    p1 = p3_orig;
                } else {
                    p1 = p4_orig;
                }
            } else {
                let pt = plane_line_intersection([0.0, 0.0, 1.0], 0.0, from, dir)
                    .unwrap_or([1.0, 0.0, 0.0]);
                if pt[0] > 0.0 {
                    p1 = p2;
                    p2 = p4_orig;
                } else {
                    p2 = p3_orig;
                }
            }
        }

        // World-space detour points plus 200 m and 400 m extensions.
        let p1_w = transform_point(p1, &blocker_geom.world_matrix);
        let p2_w = transform_point(p2, &blocker_geom.world_matrix);
        let ext = vector_scale(vec3_normalize(vector_sub(p2_w, p1_w)), 200.0);
        let p3_w = vector_add(p2_w, ext);
        let p4_w = vector_add(p2_w, vector_scale(ext, 2.0));

        let n = (self.elements[index].driver.next_node as usize)
            .min(self.elements[index].driver.path.len());
        let make_detour = |pt: [f32; 3]| {
            let mut node = SledovackaCarNode {
                cur_lane: 0,
                num_lanes: 1,
                num_type2: 1,
                speed: 1000.0,
                reach_radius: 0.5,
                priority: true,
                ..SledovackaCarNode::default()
            };
            node.pos[0] = pt;
            node
        };
        {
            let path = &mut self.elements[index].driver.path;
            path.insert(n, make_detour(p4_w));
            path.insert(n, make_detour(p3_w));
            path.insert(n, make_detour(p2_w));
            path.insert(n, make_detour(p1_w));
            path[n].distance[0] = if n > 0 {
                vec3_magnitude(vector_sub(path[n].pos[0], path[n - 1].pos[0]))
            } else {
                0.0
            };
            path[n + 1].distance[0] =
                vec3_magnitude(vector_sub(path[n + 1].pos[0], path[n].pos[0]));
            path[n + 2].distance[0] =
                vec3_magnitude(vector_sub(path[n + 2].pos[0], path[n + 1].pos[0]));
            path[n + 3].distance[0] =
                vec3_magnitude(vector_sub(path[n + 3].pos[0], path[n + 2].pos[0]));
        }

        let rel_p1 = vector_sub(car_geom.ai_pos, p1_w);
        if vec3_magnitude(rel_p1) < 0.6 || vector_dot(rel_p1, car_geom.velocity) > 0.0 {
            self.elements[index].driver.next_node =
                self.elements[index].driver.next_node.wrapping_add(1);
        } else {
            self.elements[index].driver.follow_path = false;
        }
        host.tick_driver(&mut self.elements[index].driver, car, time_ms);
        self.elements[index].driver.follow_path = true;

        if (self.elements[index].driver.next_node as usize) > n + 1 {
            self.elements[index].blocking_car = None;
        }
        let path = &mut self.elements[index].driver.path;
        let end = n.saturating_add(4).min(path.len());
        if n < end {
            path.drain(n..end);
        }

        let path_len = self.elements[index].driver.path.len();
        if path_len >= 2 {
            let mut k = if n == 0 { 0 } else { (n - 1).min(path_len - 2) };
            let mut a = [0.0f32; 3];
            let mut b = [0.0f32; 3];
            while k + 1 < path_len {
                let path = &self.elements[index].driver.path;
                let la = usize::from(path[k].cur_lane).min(3);
                let lb = usize::from(path[k + 1].cur_lane).min(3);
                a = path[k].pos[la];
                b = path[k + 1].pos[lb];
                if vector_square(vector_sub(a, car_geom.ai_pos))
                    > vector_square(vector_sub(b, car_geom.ai_pos))
                    && k + 1 < path_len - 1
                {
                    k += 1;
                } else {
                    break;
                }
            }
            if vector_dot(
                vector_sub(car_geom.ai_pos, a),
                vector_sub(car_geom.ai_pos, b),
            ) < 0.0
            {
                k = (k + 1).min(path_len - 1);
            }
            let eye = [
                car_geom.ai_pos[0],
                car_geom.ai_pos[1] + 1.0,
                car_geom.ai_pos[2],
            ];
            while k > n {
                let node = &self.elements[index].driver.path[k];
                let lane = usize::from(node.cur_lane).min(3);
                let delta = vector_sub(node.pos[lane], eye);
                if !host.test_line_v(eye, delta) {
                    break;
                }
                k -= 1;
            }
            let target_node = &self.elements[index].driver.path[k];
            let target_lane = usize::from(target_node.cur_lane).min(3);
            if vector_dot(
                vector_sub(target_node.pos[target_lane], car_geom.ai_pos),
                car_geom.velocity,
            ) < 0.0
            {
                self.elements[index].blocking_car = None;
            }
            self.elements[index].driver.next_node = k as u32;
        } else if path_len == 1 {
            self.elements[index].driver.next_node = 0;
        }

        if car_geom.speed > 30.0 {
            host.set_brake(car, 0.3);
        }
    }

    /// `C_sledovacka::ActionStatus` (VA `0x4a8670`, `C_sledovacka.cpp:2018-2026`):
    /// returns the car's status, or `SledovackaStatus::Done as u32` if absent.
    pub fn action_status(&self, car: ActorReferenceId) -> u32 {
        for elem in self.elements.iter().rev() {
            if elem.car == car {
                return elem.status as u32;
            }
        }
        SledovackaStatus::Done as u32
    }

    /// `C_sledovacka::SetActionStatus` (VA `0x4a86d0`, `C_sledovacka.cpp:2029-2040`).
    pub fn set_action_status(&mut self, car: ActorReferenceId, status: SledovackaStatus) -> bool {
        for elem in self.elements.iter_mut().rev() {
            if elem.car == car {
                elem.status = status as i32;
                return true;
            }
        }
        false
    }

    /// `C_sledovacka::GetVoleMode` (VA `0x4a8730`, `C_sledovacka.cpp:2043-2051`):
    /// returns `0` when `car` has no active chase.
    pub fn get_vole_mode(&self, car: ActorReferenceId) -> i32 {
        for elem in self.elements.iter().rev() {
            if elem.car == car {
                return elem.vole_mode;
            }
        }
        0
    }

    /// `C_sledovacka::DevaaateeeZasNeznaCas` (VA `0x4a88c0`,
    /// `C_sledovacka.cpp:2091-2103`): returns `timer` for a `VOLE_TARGET` chase
    /// with a `chased` actor and without `SLEDF_BESIDE`, else `0`.
    pub fn devaaateee_zas_nezna_cas(&self, car: ActorReferenceId) -> u32 {
        for elem in self.elements.iter().rev() {
            if elem.car == car {
                if elem.vole_mode == VOLE_TARGET
                    && (elem.flags & SLEDF_BESIDE) == 0
                    && elem.chased.is_some()
                {
                    return elem.timer;
                }
                return 0;
            }
        }
        0
    }

    /// `C_sledovacka::VypicujMiToyotu` (VA `0x4a8790`,
    /// `C_sledovacka.cpp:2055-2088`): actor invalidation cleanup across all
    /// chases and driver references.
    pub fn invalidate_actor<B: SledovackaCarBackend>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut B,
    ) {
        while self.remove_car(actor, backend) {}
        self.invalidate_chase_links(actor);
    }

    // mafia-re 2a0d9f5 game/ai/C_sledovacka.cpp:2056-2088. The live
    // caller releases its own controller through the fallible session path.
    pub(crate) fn invalidate_chase_links(&mut self, actor: ActorReferenceId) {
        for elem in self.elements.iter_mut().rev() {
            if elem.chased == Some(actor) {
                elem.status = SledovackaStatus::Done as i32;
            }
            if elem.target == Some(actor) {
                elem.status = SledovackaStatus::Done as i32;
            }
            if elem.driver.blocking_car == Some(actor) {
                elem.driver.blocking_car = None;
                elem.driver.state &= !DRIVER_STATE_BLOCKED;
            }
            if elem.blocking_car == Some(actor) {
                elem.blocking_car = None;
                elem.driver.state &= !DRIVER_STATE_BLOCKED;
            }
            if elem.driver.lane_blocker == Some(actor) {
                elem.driver.lane_blocker = None;
                elem.driver.state &= !DRIVER_STATE_BLOCKED;
            }
            if elem.driver.ignored_target == Some(actor) {
                elem.driver.ignored_target = None;
            }
            if elem.driver.ignored_chased == Some(actor) {
                elem.driver.ignored_chased = None;
            }
        }
    }

    /// Finds the bridge mapped to `crossing` (reverse scan, matching
    /// `RecompilePath` `C_sledovacka.cpp:654-658`).
    pub fn bridge_for_crossing(&self, crossing: u16) -> Option<ActorReferenceId> {
        self.bridges
            .iter()
            .rev()
            .find(|b| b.crossing == crossing)
            .map(|b| b.actor)
    }

    /// Eligibility filter shared by `SaveGameGetSize` and `SaveGameSave`
    /// (`C_sledovacka.cpp:2115-2128, 2150-2163`).
    fn element_saveable<H: SledovackaSaveHost>(elem: &SledovackaElement, host: &H) -> bool {
        if host.is_not_saved(elem.car) || host.act_state(elem.car) == ACTSTATE_NONE {
            return false;
        }
        if let Some(chased) = elem.chased {
            if host.is_not_saved(chased) {
                return false;
            }
        }
        if let Some(target) = elem.target {
            if host.is_not_saved(target) {
                return false;
            }
        }
        if let Some(bc) = elem.driver.blocking_car {
            if host.is_not_saved(bc) {
                return false;
            }
        }
        if let Some(lb) = elem.driver.lane_blocker {
            if host.is_not_saved(lb) {
                return false;
            }
        }
        if let Some(it) = elem.driver.ignored_target {
            if it.identity() > 1 && host.is_not_saved(it) {
                return false;
            }
        }
        if let Some(ic) = elem.driver.ignored_chased {
            if ic.identity() > 1 && host.is_not_saved(ic) {
                return false;
            }
        }
        true
    }

    /// `C_sledovacka::SaveGameGetSize` (VA `0x4a8940`, `C_sledovacka.cpp:2108-2133`).
    ///
    /// Returns `4 + num * 0xb8 + sum(path.len() * 0x70)` over all saveable
    /// chase elements.
    pub fn savegame_get_size<H: SledovackaSaveHost>(&self, host: &H) -> u32 {
        let mut num = 0usize;
        let mut nodes_bytes = 0usize;
        for elem in self.elements.iter().rev() {
            if !Self::element_saveable(elem, host) {
                continue;
            }
            num = num.saturating_add(1);
            nodes_bytes = nodes_bytes.saturating_add(
                elem.driver
                    .path
                    .len()
                    .saturating_mul(SLEDOVACKA_CAR_NODE_SIZE),
            );
        }
        let total = SLEDOVACKA_SAVEGAME_HEAD_SIZE
            .saturating_add(num.saturating_mul(SLEDOVACKA_SAVEGAME_RECORD_SIZE))
            .saturating_add(nodes_bytes);
        u32::try_from(total).unwrap_or(u32::MAX)
    }

    /// `C_sledovacka::SaveGameSave` (VA `0x4a8a50`, `C_sledovacka.cpp:2140-2231`).
    ///
    /// Writes the 4-byte `S_sledovacka_savegame_head` (`version = 6`, `num`),
    /// then `num` packed `0xb8`-byte `S_sledovacka_savegame` records (elements
    /// scanned from back), then each saved record's `0x70`-byte `S_car_node`
    /// path array.
    pub fn savegame_save<H: SledovackaSaveHost>(&self, host: &H, out: &mut Vec<u8>) -> bool {
        let start_len = out.len();
        out.extend_from_slice(&SLEDOVACKA_SAVEGAME_VERSION.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // placeholder for `num`

        let mut saved_indices = Vec::new();
        for i in (0..self.elements.len()).rev() {
            let elem = &self.elements[i];
            if !Self::element_saveable(elem, host) {
                continue;
            }
            saved_indices.push(i);
            let mut rec = [0u8; SLEDOVACKA_SAVEGAME_RECORD_SIZE];
            write_i32(&mut rec, 0x00, host.actor_guid(elem.car));
            if let Some(chased) = elem.chased {
                write_i32(&mut rec, 0x04, host.actor_guid(chased));
            }
            if let Some(target) = elem.target {
                write_i32(&mut rec, 0x08, host.actor_guid(target));
            }
            write_u32(&mut rec, 0x0c, elem.flags);
            write_i32(&mut rec, 0x10, elem.status);
            write_i32(&mut rec, 0x14, elem.vole_mode);
            write_u32(&mut rec, 0x18, elem.timer);
            write_u32(&mut rec, 0x1c, elem.timer2);
            write_f32(&mut rec, 0x20, elem.driver.prev_pos[0]);
            write_f32(&mut rec, 0x24, elem.driver.prev_pos[1]);
            write_f32(&mut rec, 0x28, elem.driver.prev_pos[2]);
            rec[0x2c..0x48].copy_from_slice(&elem.driver.lights_flash);
            rec[0x48..0x5c].copy_from_slice(&elem.driver.horn_flash);
            write_u32(&mut rec, 0x5c, elem.driver.next_node);
            write_i32(&mut rec, 0x60, elem.driver.prev_node);
            write_f32(&mut rec, 0x64, elem.driver.speed_limit);
            write_i32(&mut rec, 0x68, elem.driver.unknown_180);
            write_i32(&mut rec, 0x6c, elem.driver.end_lane);
            write_u16(&mut rec, 0x70, elem.driver.end_conn);
            write_u16(&mut rec, 0x72, elem.driver.road_conn);
            write_u16(&mut rec, 0x74, elem.driver.road_crossing);
            write_f32(&mut rec, 0x76, elem.driver.end_dir[0]);
            write_f32(&mut rec, 0x7a, elem.driver.end_dir[1]);
            write_u32(&mut rec, 0x7e, elem.driver.state);
            if let Some(bc) = elem.driver.blocking_car {
                write_i32(&mut rec, 0x82, host.actor_guid(bc));
            }
            if let Some(lb) = elem.driver.lane_blocker {
                write_i32(&mut rec, 0x86, host.actor_guid(lb));
            }
            write_i32(&mut rec, 0x8a, elem.driver.tolerance_node);
            write_f32(&mut rec, 0x8e, elem.driver.end_speed);
            write_i32(&mut rec, 0x92, elem.driver.car_axis);
            write_i32(&mut rec, 0x96, elem.driver.traffic_orders);
            write_u32(&mut rec, 0x9a, elem.driver.flags);
            write_f32(&mut rec, 0x9e, elem.driver.steer);
            if let Some(it) = elem.driver.ignored_target {
                if it.identity() > 1 {
                    write_i32(&mut rec, 0xa2, host.actor_guid(it));
                }
            }
            if let Some(ic) = elem.driver.ignored_chased {
                if ic.identity() > 1 {
                    write_i32(&mut rec, 0xa6, host.actor_guid(ic));
                }
            }
            let Ok(path_len_u16) = u16::try_from(elem.driver.path.len()) else {
                out.truncate(start_len);
                return false;
            };
            write_i32(&mut rec, 0xaa, elem.driver.mode);
            write_u16(&mut rec, 0xae, path_len_u16);
            write_f32(&mut rec, 0xb0, elem.limit);
            write_f32(&mut rec, 0xb4, elem.limit2);
            out.extend_from_slice(&rec);
        }

        let Ok(num) = u16::try_from(saved_indices.len()) else {
            out.truncate(start_len);
            return false;
        };
        out[start_len + 2..start_len + 4].copy_from_slice(&num.to_le_bytes());

        // Emit each saved element's `S_car_node` path array in matching order.
        for idx in saved_indices {
            for node in &self.elements[idx].driver.path {
                out.extend_from_slice(&node.to_bytes());
            }
        }
        true
    }

    /// `C_sledovacka::SaveGameLoad` (VA `0x4a8fa0`, `C_sledovacka.cpp:2237-2358`).
    ///
    /// Validates `version == 6`, tears down all existing chases via `RemoveCar`,
    /// restores all records and their `0x70`-byte `S_car_node` path arrays,
    /// re-registers cars on the radar, and re-resolves `lanes_ref` from `roads`
    /// for road-following chases. Returns `Some(bytes_consumed)` on success or
    /// `None` on version mismatch / truncation.
    pub fn savegame_load<H: SledovackaLoadHost>(
        &mut self,
        data: &[u8],
        roads: &RoadNetwork,
        host: &mut H,
    ) -> Option<usize> {
        if data.len() < SLEDOVACKA_SAVEGAME_HEAD_SIZE {
            return None;
        }
        let version = read_u16(data, 0);
        if version != SLEDOVACKA_SAVEGAME_VERSION {
            return None;
        }
        let num = usize::from(read_u16(data, 2));
        let mut cursor = SLEDOVACKA_SAVEGAME_HEAD_SIZE;
        let records_end = cursor.checked_add(num.checked_mul(SLEDOVACKA_SAVEGAME_RECORD_SIZE)?)?;
        if records_end > data.len() {
            return None;
        }

        // Validate path-node payload length before mutating existing chases.
        let mut node_counts = Vec::with_capacity(num);
        let mut total_node_bytes = 0usize;
        for i in 0..num {
            let rec_off = cursor + i * SLEDOVACKA_SAVEGAME_RECORD_SIZE;
            let count = usize::from(read_u16(data, rec_off + 0xae));
            total_node_bytes =
                total_node_bytes.checked_add(count.checked_mul(SLEDOVACKA_CAR_NODE_SIZE)?)?;
            node_counts.push(count);
        }
        let total_end = records_end.checked_add(total_node_bytes)?;
        if total_end > data.len() {
            return None;
        }

        for i in (0..self.elements.len()).rev() {
            let car = self.elements[i].car;
            self.remove_car(car, host);
        }

        for i in 0..num {
            let rec = &data[cursor + i * SLEDOVACKA_SAVEGAME_RECORD_SIZE
                ..cursor + (i + 1) * SLEDOVACKA_SAVEGAME_RECORD_SIZE];
            let car_guid = read_i32(rec, 0x00);
            let car = host
                .actor_from_guid(car_guid)
                .unwrap_or_else(|| ActorReferenceId::from_existing(car_guid as u32));
            let chased_guid = read_i32(rec, 0x04);
            let chased = if car_guid != 0 && chased_guid != 0 {
                host.actor_from_guid(chased_guid)
            } else {
                None
            };
            let target_guid = read_i32(rec, 0x08);
            let target = if target_guid != 0 {
                host.actor_from_guid(target_guid)
            } else {
                None
            };

            host.set_detail_flags(car, -1);
            host.set_handbrake_lock(car, true);

            let mut lights_flash = [0u8; 0x1c];
            lights_flash.copy_from_slice(&rec[0x2c..0x48]);
            let mut horn_flash = [0u8; 0x14];
            horn_flash.copy_from_slice(&rec[0x48..0x5c]);

            let blocking_car_guid = read_i32(rec, 0x82);
            let lane_blocker_guid = read_i32(rec, 0x86);
            let ignored_target_guid = read_i32(rec, 0xa2);
            let ignored_chased_guid = read_i32(rec, 0xa6);

            let driver = SledovackaDriverRefs {
                state: read_u32(rec, 0x7e),
                blocking_car: if blocking_car_guid != 0 {
                    host.actor_from_guid(blocking_car_guid)
                } else {
                    None
                },
                lane_blocker: if lane_blocker_guid != 0 {
                    host.actor_from_guid(lane_blocker_guid)
                } else {
                    None
                },
                ignored_target: if ignored_target_guid != 0 {
                    host.actor_from_guid(ignored_target_guid)
                } else {
                    None
                },
                ignored_chased: if ignored_chased_guid != 0 {
                    host.actor_from_guid(ignored_chased_guid)
                } else {
                    None
                },
                path: Vec::with_capacity(node_counts[i]),
                next_node: read_u32(rec, 0x5c),
                prev_node: read_i32(rec, 0x60),
                prev_pos: [
                    read_f32(rec, 0x20),
                    read_f32(rec, 0x24),
                    read_f32(rec, 0x28),
                ],
                lights_flash,
                horn_flash,
                speed_limit: read_f32(rec, 0x64),
                unknown_180: read_i32(rec, 0x68),
                end_lane: read_i32(rec, 0x6c),
                end_conn: read_u16(rec, 0x70),
                road_conn: read_u16(rec, 0x72),
                road_crossing: read_u16(rec, 0x74),
                end_dir: [read_f32(rec, 0x76), read_f32(rec, 0x7a)],
                tolerance_node: read_i32(rec, 0x8a),
                end_speed: read_f32(rec, 0x8e),
                car_axis: read_i32(rec, 0x92),
                traffic_orders: read_i32(rec, 0x96),
                flags: read_u32(rec, 0x9a),
                steer: read_f32(rec, 0x9e),
                mode: read_i32(rec, 0xaa),
                power_factor: 1.0,
                follow_path: true,
            };

            let element = SledovackaElement {
                car,
                script_owner: None,
                police_action_id: None,
                driver,
                chased,
                target,
                target_pos: [0.0; 3],
                flags: read_u32(rec, 0x0c),
                status: read_i32(rec, 0x10),
                vole_mode: read_i32(rec, 0x14),
                timer: read_u32(rec, 0x18),
                timer2: read_u32(rec, 0x1c),
                blocking_car: None,
                limit: read_f32(rec, 0xb0),
                limit2: read_f32(rec, 0xb4),
                horn_time: 0,
            };
            self.elements.push(element);
            host.radar_remove_car(car);
            host.radar_add_car(car, SLEDOVACKA_RADAR_COLOR);
        }
        cursor = records_end;

        // Read path nodes in record order (matching `savegame_save`) so
        // multi-car saves with differing path lengths round-trip losslessly.
        for (i, &count) in node_counts.iter().enumerate() {
            for _ in 0..count {
                let slice: &[u8; SLEDOVACKA_CAR_NODE_SIZE] = data
                    [cursor..cursor + SLEDOVACKA_CAR_NODE_SIZE]
                    .try_into()
                    .unwrap();
                self.elements[i]
                    .driver
                    .path
                    .push(SledovackaCarNode::from_bytes(slice));
                cursor += SLEDOVACKA_CAR_NODE_SIZE;
            }
        }

        self.road_net_bound = true;

        // Re-resolve `lanes_ref` on road-following chases (`C_sledovacka.cpp:2311-2356`).
        for i in (0..num).rev() {
            if (self.elements[i].flags & (SLEDF_STRAIGHT | SLEDF_BESIDE | SLEDF_MOVE_BACKWARDS))
                != 0
            {
                continue;
            }
            if self.elements[i].driver.path.len() < 2 {
                continue;
            }
            let _ = self.prepare_path(i, roads);
        }

        Some(cursor)
    }
}

fn write_u16(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}
fn write_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn write_i32(buf: &mut [u8], offset: usize, value: i32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn write_f32(buf: &mut [u8], offset: usize, value: f32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn read_u16(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(buf[offset..offset + 2].try_into().unwrap())
}
fn read_u32(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}
fn read_i32(buf: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}
fn read_f32(buf: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::road_network::{
        RoadLink, RoadNode, ROAD_LANE_FLAG_OFFSET, ROAD_LANE_NEIGHBOR_OFFSET,
        ROAD_LANE_WEIGHT_OFFSET, ROAD_LINK_BACKREF_OFFSET, ROAD_LINK_ENDPOINT_OFFSET,
        ROAD_LINK_SIZE, ROAD_NODE_SEMAPHORE_OFFSET, ROAD_NODE_SIZE, ROAD_POSITION_OFFSET,
    };
    use std::collections::BTreeMap;

    fn actor(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    fn make_crossing(pos: [f32; 3]) -> RoadNode {
        let mut bytes = [0u8; ROAD_NODE_SIZE];
        bytes[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4]
            .copy_from_slice(&pos[0].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 4..ROAD_POSITION_OFFSET + 8]
            .copy_from_slice(&pos[1].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 8..ROAD_POSITION_OFFSET + 12]
            .copy_from_slice(&pos[2].to_le_bytes());
        bytes[ROAD_NODE_SNAP_OFFSET..ROAD_NODE_SNAP_OFFSET + 4]
            .copy_from_slice(&13.3f32.to_le_bytes());
        for lane in 0..ROAD_SUBLANES {
            let flag_off = ROAD_LANE_FLAG_OFFSET + lane * 2;
            bytes[flag_off..flag_off + 2].copy_from_slice(&ROAD_INVALID_NODE.to_le_bytes());
            let nbr_off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            bytes[nbr_off..nbr_off + 2].copy_from_slice(&ROAD_INVALID_NODE.to_le_bytes());
        }
        RoadNode { bytes }
    }

    fn set_crossing_conn(
        node: &mut RoadNode,
        conn_idx: usize,
        conn_target: u16,
        neighbor_crossing: u16,
        weight: f32,
        priority: bool,
        sublanes: &[(u8, f32)],
    ) {
        let flag_off = ROAD_LANE_FLAG_OFFSET + conn_idx * 2;
        node.bytes[flag_off..flag_off + 2].copy_from_slice(&conn_target.to_le_bytes());
        let nbr_off = ROAD_LANE_NEIGHBOR_OFFSET + conn_idx * ROAD_LANE_STRIDE;
        node.bytes[nbr_off..nbr_off + 2].copy_from_slice(&neighbor_crossing.to_le_bytes());
        let wt_off = ROAD_LANE_WEIGHT_OFFSET + conn_idx * ROAD_LANE_STRIDE;
        node.bytes[wt_off..wt_off + 4].copy_from_slice(&weight.to_le_bytes());
        let base = ROAD_CROSSING_LANES_BASE + conn_idx * ROAD_LANE_STRIDE;
        node.bytes[base + ROAD_LANES_PRIORITY_OFFSET] = u8::from(priority);
        for (sub, &(ty, w)) in sublanes.iter().enumerate().take(ROAD_SUBLANES) {
            let sub_off = base + ROAD_LANES_SUBLANE_BASE + sub * ROAD_SUBLANE_STRIDE;
            node.bytes[sub_off + 2] = ty;
            node.bytes[sub_off + 4..sub_off + 8].copy_from_slice(&w.to_le_bytes());
        }
    }

    fn make_link(pos: [f32; 3], cross0: u16, cross1: u16) -> RoadLink {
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
            .copy_from_slice(&cross0.to_le_bytes());
        bytes[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
            .copy_from_slice(&cross1.to_le_bytes());
        bytes[ROAD_LINK_BACKREF_OFFSET..ROAD_LINK_BACKREF_OFFSET + 2]
            .copy_from_slice(&cross0.to_le_bytes());
        bytes[ROAD_LINK_BACKREF_OFFSET + 2..ROAD_LINK_BACKREF_OFFSET + 4]
            .copy_from_slice(&cross1.to_le_bytes());
        RoadLink { bytes }
    }

    /// Builds a linear 2-crossing road network: crossing 0 at x=0, link 0 at x=20,
    /// link 1 at x=60, crossing 1 at x=100 (with semaphore).
    fn make_linear_roads() -> RoadNetwork {
        let mut c0 = make_crossing([0.0, 0.0, 0.0]);
        let mut c1 = make_crossing([100.0, 0.0, 0.0]);
        c1.bytes[ROAD_NODE_SEMAPHORE_OFFSET] = 1;
        set_crossing_conn(
            &mut c0,
            0,
            ROAD_ZONE_BIT,
            1,
            100.0,
            true,
            &[(ROAD_LANE_TYPE_TRAFFIC, 4.0), (ROAD_LANE_TYPE_SIDE, 2.0)],
        );
        set_crossing_conn(
            &mut c1,
            0,
            ROAD_ZONE_BIT | 1,
            0,
            100.0,
            false,
            &[(ROAD_LANE_TYPE_TRAFFIC, 4.0)],
        );
        let l0 = make_link([20.0, 0.0, 0.0], 0, ROAD_ZONE_BIT | 1);
        let l1 = make_link([60.0, 0.0, 0.0], ROAD_ZONE_BIT, 1);
        RoadNetwork {
            nodes: vec![c0, c1],
            links: vec![l0, l1],
        }
    }

    struct MockCarBackend {
        levels: BTreeMap<u32, i32>,
        calls: Vec<(u32, &'static str)>,
        not_saved: Vec<u32>,
        inactive: Vec<u32>,
    }

    impl MockCarBackend {
        fn new(levels: &[(u32, i32)]) -> Self {
            Self {
                levels: levels.iter().copied().collect(),
                calls: Vec::new(),
                not_saved: Vec::new(),
                inactive: Vec::new(),
            }
        }
    }

    impl SledovackaCarBackend for MockCarBackend {
        fn set_handbrake_lock(&mut self, car: ActorReferenceId, _locked: bool) {
            self.calls.push((car.identity(), "handbrake"));
        }
        fn set_horn(&mut self, car: ActorReferenceId, _on: bool) {
            self.calls.push((car.identity(), "horn"));
        }
        fn set_invisible(&mut self, car: ActorReferenceId, _invisible: bool) {
            self.calls.push((car.identity(), "invisible"));
        }
        fn set_dynamic_colls_off(&mut self, car: ActorReferenceId, _off: bool) {
            self.calls.push((car.identity(), "dyncolls"));
        }
        fn set_power(&mut self, car: ActorReferenceId, _power: f32, _force: bool) {
            self.calls.push((car.identity(), "power"));
        }
        fn set_brake(&mut self, car: ActorReferenceId, _brake: f32) {
            self.calls.push((car.identity(), "brake"));
        }
        fn actual_level(&self, car: ActorReferenceId) -> i32 {
            *self.levels.get(&car.identity()).unwrap_or(&0)
        }
        fn set_actual_level(&mut self, car: ActorReferenceId, level: i32) {
            self.levels.insert(car.identity(), level);
            self.calls.push((car.identity(), "level"));
        }
        fn set_axis(&mut self, car: ActorReferenceId, _axis: u32) {
            self.calls.push((car.identity(), "axis"));
        }
        fn set_max_cut_time(&mut self, car: ActorReferenceId, _seconds: f32) {
            self.calls.push((car.identity(), "max_cut_time"));
        }
    }

    impl SledovackaSaveHost for MockCarBackend {
        fn is_not_saved(&self, actor: ActorReferenceId) -> bool {
            self.not_saved.contains(&actor.identity())
        }
        fn act_state(&self, actor: ActorReferenceId) -> u32 {
            if self.inactive.contains(&actor.identity()) {
                ACTSTATE_NONE
            } else {
                1
            }
        }
        fn actor_guid(&self, actor: ActorReferenceId) -> i32 {
            actor.identity() as i32
        }
    }

    impl SledovackaLoadHost for MockCarBackend {
        fn actor_from_guid(&self, guid: i32) -> Option<ActorReferenceId> {
            if guid > 0 {
                Some(ActorReferenceId::from_existing(guid as u32))
            } else {
                None
            }
        }
        fn set_detail_flags(&mut self, car: ActorReferenceId, _flags: i32) {
            self.calls.push((car.identity(), "detail_flags"));
        }
        fn radar_remove_car(&mut self, car: ActorReferenceId) {
            self.calls.push((car.identity(), "radar_remove"));
        }
        fn radar_add_car(&mut self, car: ActorReferenceId, _color: u32) {
            self.calls.push((car.identity(), "radar_add"));
        }
    }

    struct MockHuntHost {
        car_pos: [f32; 3],
        blocked_los: bool,
        levels_count: i32,
        actual_level: i32,
        radar_color: Option<u32>,
        axis: u32,
    }

    impl SledovackaHuntHost for MockHuntHost {
        fn set_axis(&mut self, _car: ActorReferenceId, axis: u32) {
            self.axis = axis;
        }
        fn set_engine_on(&mut self, _car: ActorReferenceId, _on: bool, _instant: bool) {}
        fn set_handbrake_lock(&mut self, _car: ActorReferenceId, _locked: bool) {}
        fn radar_remove_car(&mut self, _car: ActorReferenceId) {}
        fn radar_add_car(&mut self, _car: ActorReferenceId, color: u32) {
            self.radar_color = Some(color);
        }
        fn levels_count(&self, _car: ActorReferenceId) -> i32 {
            self.levels_count
        }
        fn set_actual_level(&mut self, _car: ActorReferenceId, level: i32) {
            self.actual_level = level;
        }
        fn car_vehicle_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.car_pos
        }
        fn test_line_static(&self, _origin: [f32; 3], _delta: [f32; 3]) -> bool {
            self.blocked_los
        }
    }

    struct MockMoveHost {
        pos: [f32; 3],
        axis: u32,
    }

    impl SledovackaMoveToHost for MockMoveHost {
        fn set_axis(&mut self, _car: ActorReferenceId, axis: u32) {
            self.axis = axis;
        }
        fn set_engine_on(&mut self, _car: ActorReferenceId, _on: bool, _instant: bool) {}
        fn car_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.pos
        }
        fn car_world_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.pos
        }
    }

    struct MockTickHost {
        car_geom: SledovackaCarGeometry,
        blocker_geom: SledovackaBlockerGeometry,
        ticks: u32,
        last_path_len_during_tick: usize,
        last_follow_path_during_tick: bool,
        brake_applied: Option<f32>,
        ray_blocked: bool,
    }

    impl SledovackaTickDriverHost for MockTickHost {
        fn car_geometry(&self, _car: ActorReferenceId) -> SledovackaCarGeometry {
            self.car_geom
        }
        fn blocker_geometry(
            &self,
            _blocker: ActorReferenceId,
            _margin: f32,
        ) -> SledovackaBlockerGeometry {
            self.blocker_geom
        }
        fn tick_driver(
            &mut self,
            driver: &mut SledovackaDriverRefs,
            _car: ActorReferenceId,
            _time_ms: u32,
        ) {
            self.ticks += 1;
            self.last_path_len_during_tick = driver.path.len();
            self.last_follow_path_during_tick = driver.follow_path;
        }
        fn test_line_v(&self, _origin: [f32; 3], _delta: [f32; 3]) -> bool {
            self.ray_blocked
        }
        fn set_brake(&mut self, _car: ActorReferenceId, brake: f32) {
            self.brake_applied = Some(brake);
        }
    }

    #[test]
    fn init_maps_bridges_in_reverse_to_nearer_endpoint_crossing() {
        let roads = RoadNetwork {
            nodes: vec![
                make_crossing([0.0, 0.0, 0.0]),
                make_crossing([100.0, 0.0, 0.0]),
                make_crossing([200.0, 0.0, 0.0]),
            ],
            // Sorted by X as required by GetNearNode.
            links: vec![
                make_link([10.0, 0.0, 0.0], 0, 1),
                make_link([180.0, 0.0, 0.0], 1, 2),
            ],
        };

        let mut state = SledovackaState::new();
        state.init(
            &roads,
            &[
                (actor(10), [12.0, 0.0, 0.0]),  // nearer crossing 0
                (actor(20), [175.0, 0.0, 0.0]), // nearer crossing 2
            ],
        );

        assert_eq!(
            state.bridges(),
            &[
                SledovackaBridge {
                    actor: actor(20),
                    crossing: 2,
                },
                SledovackaBridge {
                    actor: actor(10),
                    crossing: 0,
                },
            ]
        );
        assert_eq!(state.bridge_for_crossing(2), Some(actor(20)));
        assert_eq!(state.bridge_for_crossing(0), Some(actor(10)));
        assert_eq!(state.bridge_for_crossing(1), None);

        state.done();
        assert!(state.bridges().is_empty());
    }

    #[test]
    fn remove_car_restores_controls_and_respects_driver_dead_and_change_tables() {
        let mut state = SledovackaState::new();
        assert!(state.change_tables());

        let elem1 = SledovackaElement::new(actor(1), VOLE_TARGET, SLEDF_ROADS);
        let mut elem2 = SledovackaElement::new(actor(2), VOLE_TARGET, SLEDF_ROADS);
        elem2.status = SledovackaStatus::DriverDead as i32;
        let elem3 = SledovackaElement::new(actor(3), VOLE_ESCAPE, SLEDF_ESCAPE);

        assert!(state.add_element(elem1.clone()));
        assert!(!state.add_element(elem1));
        assert!(state.add_element(elem2));
        assert!(state.add_element(elem3));

        let mut backend = MockCarBackend::new(&[(1, 2), (2, 2), (3, 2)]);
        assert!(state.remove_car(actor(1), &mut backend));
        assert_eq!(backend.levels[&1], 0);
        assert_eq!(
            backend.calls,
            vec![
                (1, "handbrake"),
                (1, "horn"),
                (1, "invisible"),
                (1, "dyncolls"),
                (1, "power"),
                (1, "brake"),
                (1, "level"),
                (1, "axis"),
                (1, "max_cut_time"),
            ]
        );

        state.enable_change_tables(false);
        backend.calls.clear();
        assert!(state.remove_car(actor(2), &mut backend));
        assert_eq!(backend.levels[&2], 2);
        assert_eq!(
            backend.calls,
            vec![
                (2, "handbrake"),
                (2, "horn"),
                (2, "invisible"),
                (2, "dyncolls"),
                (2, "axis"),
                (2, "max_cut_time"),
            ]
        );

        backend.calls.clear();
        assert!(state.remove_car(actor(3), &mut backend));
        assert_eq!(backend.levels[&3], 0);
        assert!(!state.has_car(actor(3)));
        assert_eq!(state.action_status(actor(3)), SledovackaStatus::Done as u32);
    }

    #[test]
    fn invalidate_actor_updates_chases_and_driver_references() {
        let mut state = SledovackaState::new();
        let mut elem = SledovackaElement::new(actor(10), VOLE_TARGET, SLEDF_ROADS);
        elem.chased = Some(actor(50));
        elem.timer = 777;
        elem.blocking_car = Some(actor(50));
        elem.driver.blocking_car = Some(actor(50));
        elem.driver.state = DRIVER_STATE_BLOCKED;
        elem.driver.ignored_chased = Some(actor(50));
        state.add_element(elem);

        assert_eq!(state.devaaateee_zas_nezna_cas(actor(10)), 777);
        assert_eq!(state.get_vole_mode(actor(10)), VOLE_TARGET);

        let mut backend = MockCarBackend::new(&[]);
        state.invalidate_actor(actor(50), &mut backend);

        assert_eq!(
            state.action_status(actor(10)),
            SledovackaStatus::Done as u32
        );
        assert_eq!(state.elements()[0].blocking_car, None);
        assert_eq!(state.elements()[0].driver.blocking_car, None);
        assert_eq!(state.elements()[0].driver.ignored_chased, None);
        assert_eq!(state.elements()[0].driver.state & DRIVER_STATE_BLOCKED, 0);

        state.invalidate_actor(actor(10), &mut backend);
        assert!(state.elements().is_empty());
    }

    #[test]
    fn add_car_hunt_sets_up_element_and_handles_immediate_proximity() {
        let mut state = SledovackaState::new();
        let mut host = MockHuntHost {
            car_pos: [0.0, 0.0, 0.0],
            blocked_los: false,
            levels_count: 3,
            actual_level: 0,
            radar_color: None,
            axis: 0,
        };
        // Reject invalid target kind.
        let bad_target = SledovackaHuntTarget {
            actor: actor(99),
            kind: SledovackaTargetKind::Other,
            world_pos: [50.0, 0.0, 0.0],
            car: None,
            car_is_actor_car: false,
            car_power_applied: false,
        };
        assert!(!state.add_car_hunt(actor(1), Some(bad_target), 0, 10, [0.0; 3], 1.0, &mut host));

        // Near target on foot with clear LOS -> immediately STATUS_DONE.
        let near_target = SledovackaHuntTarget {
            actor: actor(7),
            kind: SledovackaTargetKind::Player,
            world_pos: [5.0, 0.0, 0.0],
            car: None,
            car_is_actor_car: false,
            car_power_applied: false,
        };
        assert!(state.add_car_hunt(
            actor(1),
            Some(near_target),
            SLEDF_ROBERTEK | SLEDF_ESCAPE, // SLEDF_ESCAPE must be masked out
            15,
            [0.0; 3],
            1.25,
            &mut host
        ));
        assert_eq!(
            host.axis,
            VEHDETAIL_BODY_COLLS_EACH_STEP | VEHDETAIL_WHEEL_RAYS
        );
        assert_eq!(host.actual_level, 2);
        assert_eq!(host.radar_color, Some(SLEDOVACKA_RADAR_COLOR));
        assert_eq!(state.elements().len(), 1);
        let e = &state.elements()[0];
        assert_eq!(e.flags, SLEDF_ROADS | SLEDF_ROBERTEK);
        assert_eq!(e.vole_mode, VOLE_TARGET);
        assert_eq!(e.limit, 15_000.0);
        assert_eq!(e.driver.mode, DRIVER_MODE_CHASE);
        assert_eq!(e.driver.power_factor, 1.25);
        assert_eq!(e.status, SledovackaStatus::Done as i32);

        // Far place-only hunt stays active (status 0).
        assert!(state.add_car_hunt(
            actor(2),
            None,
            SLEDF_NATVRDO,
            8,
            [100.0, 0.0, 0.0],
            0.9,
            &mut host
        ));
        assert_eq!(state.elements()[1].vole_mode, VOLE_PLACE);
        assert_eq!(state.elements()[1].status, 0);
    }

    #[test]
    fn add_car_move_to_backwards_and_roads_compiles_path() {
        let roads = make_linear_roads();
        let mut state = SledovackaState::new();
        let mut host = MockMoveHost {
            pos: [5.0, 0.0, 0.0],
            axis: 0,
        };

        // Backwards: 2 nodes, speed 2.5, DRIVER_STATE_REVERSE_TO_NODE.
        assert!(state.add_car_move_to(
            actor(10),
            [15.0, 0.0, 0.0],
            true,
            true,
            0,
            &roads,
            &mut host
        ));
        let rev_elem = &state.elements()[0];
        assert_eq!(rev_elem.flags, SLEDF_MOVE_BACKWARDS);
        assert_eq!(rev_elem.driver.state, DRIVER_STATE_REVERSE_TO_NODE);
        assert_eq!(rev_elem.driver.path.len(), 2);
        assert_eq!(rev_elem.driver.end_speed, 0.0);

        // Forward along roads: compiles road nodes and frames with start & destination.
        assert!(state.add_car_move_to(
            actor(11),
            [95.0, 0.0, 0.0],
            false,
            false,
            SLEDF_NATVRDO,
            &roads,
            &mut host
        ));
        let fwd_elem = &state.elements()[1];
        assert_eq!(fwd_elem.flags, SLEDF_MOVE_ROADS | SLEDF_NATVRDO);
        assert_eq!(fwd_elem.driver.end_speed, 1000.0);
        assert!(fwd_elem.driver.path.len() >= 2);
        assert_eq!(fwd_elem.driver.path[0].pos[0], [5.0, 0.0, 0.0]);
        assert_eq!(
            fwd_elem.driver.path.last().unwrap().pos[0],
            [95.0, 0.0, 0.0]
        );
    }

    #[test]
    fn add_car_move_to_keeps_the_road_around_two_corners() {
        // The destination is due east, but the one-way route starts north.
        // Omitting the middle street's links makes PreparePath reject the
        // entire route and leaves only the car and destination positions.
        let z = ROAD_ZONE_BIT;
        let mut roads = RoadNetwork {
            nodes: vec![
                make_crossing([0.0, 0.0, 0.0]),
                make_crossing([0.0, 0.0, 10.0]),
                make_crossing([20.0, 0.0, 10.0]),
                make_crossing([20.0, 0.0, 0.0]),
            ],
            links: vec![
                make_link([0.0, 0.0, 2.0], 0, 1),
                make_link([6.0, 0.0, 10.0], 1, z | 2),
                make_link([14.0, 0.0, 10.0], 2, z | 1),
                make_link([20.0, 0.0, 2.0], 2, 3),
            ],
        };
        let lanes = &[(ROAD_LANE_TYPE_TRAFFIC, 2.0)];
        set_crossing_conn(&mut roads.nodes[0], 0, z, 1, 10.0, true, lanes);
        set_crossing_conn(&mut roads.nodes[1], 1, z | 1, 2, 20.0, true, lanes);
        set_crossing_conn(&mut roads.nodes[2], 2, z | 3, 3, 10.0, true, lanes);
        let mut host = MockMoveHost {
            pos: [1.0, 0.0, 1.0],
            axis: 0,
        };
        let goal = [19.0, 0.0, 1.0];
        let mut state = SledovackaState::new();
        assert!(state.add_car_move_to(actor(12), goal, false, false, 0, &roads, &mut host));
        let driver = &state.elements()[0].driver;
        let path = &driver.path;
        assert_eq!(driver.next_node, 1);
        assert_eq!(path.len(), 8);
        assert_eq!(path[0].pos[0], host.pos);
        assert_eq!(path[1].pos[0], [1.0, 0.0, 2.0]);
        assert_eq!(path[7].pos[0], goal);
        let ids: Vec<_> = path[1..7].iter().map(|n| n.road_node).collect();
        assert_eq!(ids, [z, 1, z | 1, z | 2, 2, z | 3]);
        assert_eq!(path[1].lanes_ref, Some((0, 0)));
        assert_eq!(path[3].lanes_ref, Some((1, 1)));
        assert_eq!(path[4].lanes_ref, Some((1, 1)));
        assert_eq!(path[6].lanes_ref, Some((2, 2)));
    }

    #[test]
    fn prepare_and_recompile_path_sets_lanes_and_semaphore() {
        let roads = make_linear_roads();
        let mut state = SledovackaState::new();
        let mut elem = SledovackaElement::new(actor(30), VOLE_MOVE_TO, SLEDF_MOVE_ROADS);
        for rn in [ROAD_ZONE_BIT, ROAD_ZONE_BIT | 1, 1] {
            elem.driver.path.push(SledovackaCarNode {
                road_node: rn,
                ..SledovackaCarNode::default()
            });
        }
        state.add_element(elem);

        assert!(state.prepare_path(0, &roads));
        assert!(state.recompile_path(0, &roads));
        let path = &state.elements()[0].driver.path;
        assert_eq!(path[0].num_lanes, 2);
        assert_eq!(path[0].num_type2, 1);
        assert_eq!(path[0].reach_radius, 2.5);
        assert_eq!(path[2].reach_radius, 4.1);
        assert!(path[0].priority);
        // Node before semaphore crossing 1 binds AxisX (|60 - 100| > |0 - 0|).
        assert_eq!(path[1].semaphore, Some(SledovackaSemaphoreRef::AxisX));
        assert!(path[1].distance[0] > 0.0);
    }

    #[test]
    fn tick_driver_inserts_and_removes_detour_nodes_and_brakes_over_30() {
        let mut state = SledovackaState::new();
        let mut elem = SledovackaElement::new(actor(40), VOLE_TARGET, SLEDF_ROADS);
        elem.driver.state = DRIVER_STATE_BLOCKED;
        elem.driver.blocking_car = Some(actor(41));
        for x in [0.0f32, 20.0, 40.0] {
            let mut node = SledovackaCarNode {
                num_lanes: 1,
                num_type2: 1,
                ..SledovackaCarNode::default()
            };
            node.pos[0] = [x, 0.0, 0.0];
            elem.driver.path.push(node);
        }
        elem.driver.next_node = 1;
        state.add_element(elem);

        let mut host = MockTickHost {
            car_geom: SledovackaCarGeometry {
                ai_pos: [2.0, 0.0, 0.0],
                velocity: [35.0, 0.0, 0.0],
                vehicle_size_x: 2.0,
                speed: 35.0,
            },
            blocker_geom: SledovackaBlockerGeometry {
                nav_points: [
                    [-2.0, 0.0, 3.0],
                    [2.0, 0.0, 3.0],
                    [-2.0, 0.0, -3.0],
                    [2.0, 0.0, -3.0],
                ],
                dir: [1.0, 0.0, 0.0],
                model_right: [0.0, 0.0, 1.0],
                inv_model_matrix: SMatrix::identity(),
                world_matrix: SMatrix::identity(),
            },
            ticks: 0,
            last_path_len_during_tick: 0,
            last_follow_path_during_tick: true,
            brake_applied: None,
            ray_blocked: false,
        };

        state.tick_driver(0, 16, &mut host);
        assert_eq!(host.ticks, 1);
        assert_eq!(host.last_path_len_during_tick, 7); // 3 original + 4 detour
        assert_eq!(state.elements()[0].driver.path.len(), 3); // 4 detour nodes removed
        assert!(state.elements()[0].driver.follow_path);
        assert_eq!(host.brake_applied, Some(0.3));
    }

    #[test]
    fn savegame_binary_roundtrip_matches_exact_sizes_and_fields() {
        let roads = make_linear_roads();
        let mut state = SledovackaState::new();

        // Car 1 (saveable, 2 road nodes).
        let mut e1 = SledovackaElement::new(actor(101), VOLE_TARGET, SLEDF_ROADS | SLEDF_ROBERTEK);
        e1.chased = Some(actor(201));
        e1.target = Some(actor(301));
        e1.timer = 1234;
        e1.timer2 = 567;
        e1.limit = 15000.0;
        e1.limit2 = 12.5;
        e1.driver.prev_pos = [1.0, 2.0, 3.0];
        e1.driver.next_node = 1;
        e1.driver.prev_node = 0;
        e1.driver.speed_limit = 22.0;
        e1.driver.steer = 0.25;
        e1.driver.mode = DRIVER_MODE_CHASE;
        e1.driver.blocking_car = Some(actor(401));
        e1.driver.path.push(SledovackaCarNode {
            road_node: ROAD_ZONE_BIT,
            speed: 13.3,
            reach_radius: 2.5,
            priority: true,
            ..SledovackaCarNode::default()
        });
        e1.driver.path.push(SledovackaCarNode {
            road_node: ROAD_ZONE_BIT | 1,
            speed: 13.3,
            reach_radius: 2.5,
            priority: true,
            ..SledovackaCarNode::default()
        });
        state.add_element(e1);

        // Car 2 (not_saved -> filtered out).
        let e2 = SledovackaElement::new(actor(102), VOLE_PLACE, SLEDF_STRAIGHT);
        state.add_element(e2);

        // Car 3 (saveable, 1 node, SLEDF_STRAIGHT -> skips PreparePath on load).
        let mut e3 = SledovackaElement::new(actor(103), VOLE_PLACE, SLEDF_STRAIGHT);
        e3.driver.path.push(SledovackaCarNode {
            pos: [[10.0, 0.0, 20.0], [0.0; 3], [0.0; 3], [0.0; 3]],
            num_lanes: 1,
            ..SledovackaCarNode::default()
        });
        state.add_element(e3);

        let mut backend = MockCarBackend::new(&[]);
        backend.not_saved.push(102);

        let expected_size = SLEDOVACKA_SAVEGAME_HEAD_SIZE
            + 2 * SLEDOVACKA_SAVEGAME_RECORD_SIZE
            + 3 * SLEDOVACKA_CAR_NODE_SIZE;
        assert_eq!(state.savegame_get_size(&backend) as usize, expected_size);

        let mut buf = Vec::new();
        assert!(state.savegame_save(&backend, &mut buf));
        assert_eq!(buf.len(), expected_size);
        assert_eq!(read_u16(&buf, 0), SLEDOVACKA_SAVEGAME_VERSION);
        assert_eq!(read_u16(&buf, 2), 2);

        // Reject bad version.
        let mut bad_buf = buf.clone();
        bad_buf[0] = 5;
        let mut loaded = SledovackaState::new();
        assert_eq!(loaded.savegame_load(&bad_buf, &roads, &mut backend), None);

        // Full round-trip.
        assert_eq!(
            loaded.savegame_load(&buf, &roads, &mut backend),
            Some(expected_size)
        );
        assert_eq!(loaded.elements().len(), 2);
        // Saved in reverse order: car 103 first, car 101 second.
        assert_eq!(loaded.elements()[0].car, actor(103));
        assert_eq!(loaded.elements()[0].driver.path.len(), 1);
        assert_eq!(
            loaded.elements()[0].driver.path[0].pos[0],
            [10.0, 0.0, 20.0]
        );

        let c1 = &loaded.elements()[1];
        assert_eq!(c1.car, actor(101));
        assert_eq!(c1.chased, Some(actor(201)));
        assert_eq!(c1.target, Some(actor(301)));
        assert_eq!(c1.timer, 1234);
        assert_eq!(c1.timer2, 567);
        assert_eq!(c1.limit, 15000.0);
        assert_eq!(c1.limit2, 12.5);
        assert_eq!(c1.driver.prev_pos, [1.0, 2.0, 3.0]);
        assert_eq!(c1.driver.speed_limit, 22.0);
        assert_eq!(c1.driver.steer, 0.25);
        assert_eq!(c1.driver.blocking_car, Some(actor(401)));
        assert_eq!(c1.driver.path.len(), 2);
        // PreparePath ran on road-following chase car 101.
        assert_eq!(c1.driver.path[0].lanes_ref, Some((0, 0)));
    }
}
