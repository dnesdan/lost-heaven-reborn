//! Ported `C_web_path` pedestrian/AI navigation web graph (`Game.exe`) from `mafia-re`.
//!
//! Reference: `mafia-re` `game/ai/pathweb.h` and `game/ai/pathweb.cpp`
//! (`Game.exe` SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`):
//! - `0x14a1e0` (VA `0x54a1e0`) `C_web_path::~C_web_path` -> [`WebPathGraph::destroy`]
//! - `0x14a220` (VA `0x54a220`) `C_web_path::Resize` -> [`WebPathGraph::resize`]
//! - `0x14a3b0` (VA `0x54a3b0`) `C_web_path::AddNode` -> [`WebPathGraph::add_node`]
//! - `0x14a550` (VA `0x54a550`) `C_web_path::CreateConnect` -> [`WebPathGraph::create_connect`]
//! - `0x14a6d0` (VA `0x54a6d0`) `C_web_path::LegalConnect` -> [`WebPathGraph::legal_connect`]
//! - `0x14a790` (VA `0x54a790`) `C_web_path::ControlNodeConn` -> [`WebPathGraph::control_node_conn`]
//! - `0x14a8c0` (VA `0x54a8c0`) `C_web_path::LoadNodes` -> [`WebPathGraph::load_nodes`]
//! - `0x14af60` (VA `0x54af60`) `C_web_path::FindNodeID` -> [`WebPathGraph::find_node_id`]
//! - `0x14afa0` (VA `0x54afa0`) `C_web_path::FindPath_FastByRoads` -> [`WebPathGraph::find_path_fast_by_roads`]
//! - `0x14b540` (VA `0x54b540`) `C_web_path::FindPath` -> [`WebPathGraph::find_path`]
//! - `0x14bb00` (VA `0x54bb00`) `C_web_path::FindPathCompFunc` (target node) -> [`WebPathGraph::find_path_comp_func`]
//! - `0x14c050` (VA `0x54c050`) `C_web_path::FindPathCompFunc` (predicate) -> [`WebPathGraph::find_path_comp_func_pred`]
//! - `0x14c9a0` (VA `0x54c9a0`) `C_web_path::GetNearNode` -> [`WebPathGraph::get_near_node`]
//! - `0x14ccf0` (VA `0x54ccf0`) `C_web_path::IsSorted` -> [`WebPathGraph::is_sorted`]
//! - `0x14d240` (VA `0x54d240`) `C_web_path::FindPathCompFuncJIPO` -> [`WebPathGraph::find_path_comp_func_jipo`]
#![forbid(unsafe_code)]

use crate::road_network::{dijkstra_zones, resolve_zone, RoadNetwork, ROAD_ZONE_BIT};

/// File magic of `check.bin` (`WEB_NODES_MAGIC`, `pathweb.h:19`).
pub const WEB_NODES_MAGIC: u32 = 0x01ab_cedf;

/// Sentinel for no node or connection (`WEB_NONE`, `pathweb.h:22`).
pub const WEB_NONE: u16 = 0xffff;

/// Narrow sidewalk network node/connection flag (`WEBF_PEDESTRIAN`, `pathweb.h:49`).
pub const WEBF_PEDESTRIAN: u16 = 0x0001;
/// Wide open walking-area network flag (`WEBF_WALK_AREA`, `pathweb.h:52`).
pub const WEBF_WALK_AREA: u16 = 0x0002;
/// Rail / tram network flag (`WEBF_RAIL`, `pathweb.h:54`).
pub const WEBF_RAIL: u16 = 0x0004;
/// Tram stop / camera gate node flag (`WEBF_STOP`, `pathweb.h:45`).
pub const WEBF_STOP: u16 = 0x0008;
/// Passage linking walking networks (`WEBF_PASSAGE`, `pathweb.h:57`).
pub const WEBF_PASSAGE: u16 = 0x0010;
/// Editor-selected connection flag (`WEBF_SELECTED`, `pathweb.h:26`).
pub const WEBF_SELECTED: u16 = 0x0040;
/// Closed direction of a one-way connection pair (`WEBF_ONEWAY`, `pathweb.h:29`).
pub const WEBF_ONEWAY: u16 = 0x0080;
/// Pedestrian crossing node flag (`WEBF_CROSSING`, `pathweb.h:63`).
pub const WEBF_CROSSING: u16 = 0x0200;
/// Rail node adjacent to a semaphore crossing (`WEBF_SEMAPHORE`, `pathweb.h:61`).
pub const WEBF_SEMAPHORE: u16 = 0x0800;
/// Rail node already scanned for semaphores (`WEBF_SEMA_SEARCHED`, `pathweb.h:34`).
pub const WEBF_SEMA_SEARCHED: u16 = 0x1000;
/// Closed node or connection (`WEBF_BLOCKED`, `pathweb.h:37`).
pub const WEBF_BLOCKED: u16 = 0x4000;
/// Flag mask matching any node kind (`WEB_NODES_ANY`, `pathweb.h:65`).
pub const WEB_NODES_ANY: u16 = 0xffff;

/// Packed on-disk byte size of one `C_web_node` (`pathweb.h:12`, `0x1e` bytes).
pub const WEB_NODE_DISK_SIZE: usize = 0x1e;
/// Packed on-disk byte size of one `C_web_connection` (`pathweb.h:12`, `8` bytes).
pub const WEB_CONNECTION_DISK_SIZE: usize = 0x08;

/// Default mission `grow_size` passed to `C_web_path(50)` (`pathweb.h:252`).
pub const WEB_DEFAULT_GROW_SIZE: u32 = 50;
/// Default `C_web_node::width` in centimetres (`pathweb.h:140`).
pub const WEB_DEFAULT_NODE_WIDTH: u32 = 50;

/// Initial unreached distance for `S_pathfind` (`pathweb.h:244`).
pub const WEB_PATHFIND_UNREACHED_DIST: f32 = 1e10;
/// Maximum BFS/relaxation rounds in `FindPath` / `FindPathCompFunc` (`pathweb.cpp:466`).
pub const WEB_PATHFIND_MAX_ROUNDS: u32 = 100;
/// Squared straight-line distance threshold (`500 m`) triggering `FindPath_FastByRoads`
/// (`pathweb.cpp:413`).
pub const WEB_FAST_BY_ROADS_DIST_SQ: f32 = 500.0 * 500.0;
/// Initial best squared distance in `GetNearNode` (`3.4e38f`, `pathweb.cpp:754`).
pub const WEB_NEAR_NODE_INIT_DIST: f32 = 3.4e38;
/// Initial best cost in `FindPathCompFuncJIPO` (`666666.0f`, `pathweb.cpp:942`).
pub const WEB_JIPO_INIT_DIST: f32 = 666_666.0;

/// End-predicate return code: continue expanding past this node (`pathweb.cpp:886`).
pub const WEB_END_CONTINUE: i32 = 0;
/// End-predicate return code: accept node as path end and include it (`pathweb.cpp:633,901`).
pub const WEB_END_INCLUDE: i32 = 1;
/// End-predicate return code: accept node as path end without including it (`pathweb.cpp:631,916`).
pub const WEB_END_EXCLUDE: i32 = 2;
/// End-predicate return code: skip node and do not follow its connections (`pathweb.cpp:637,930`).
pub const WEB_END_SKIP: i32 = 3;

/// Maximum addressable node count before indices collide with `WEB_NONE` (`0xffff`).
pub const MAX_WEB_NODES: usize = WEB_NONE as usize;
/// Anti-OOM upper bound on logical capacity after `grow_size` rounding.
pub const MAX_WEB_CAPACITY: u32 = 0x2_0000;
/// Maximum connections per node (stored as `u8` in `C_web_node::num_conns`).
pub const MAX_NODE_CONNS: usize = u8::MAX as usize;
/// Upper bound on road-crossing hops stitched by `FindPath_FastByRoads`.
pub const MAX_ROAD_CROSSING_STEPS: usize = 65_536;
/// Recursion depth cap for `FindPathCompFuncJIPO`'s `nodeproc` DFS.
pub const MAX_JIPO_DEPTH: usize = 128;
/// Total node-visit cap for `FindPathCompFuncJIPO`'s `nodeproc` DFS.
pub const MAX_JIPO_VISITS: usize = 100_000;

/// Errors returned by bounded `C_web_path` mutation and binary parsing methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebPathError {
    /// `grow_size` was zero when capacity growth was needed.
    ZeroGrowSize,
    /// Requested node count exceeds [`MAX_WEB_NODES`].
    NodeCountExceeded { requested: u32, max: usize },
    /// Rounded logical capacity overflows or exceeds [`MAX_WEB_CAPACITY`].
    CapacityExceeded { requested: u32, max: u32 },
    /// Host memory reservation (`try_reserve`) failed.
    AllocationFailed,
    /// Referenced node index is outside `0..num_nodes`.
    NodeOutOfRange { index: usize, count: usize },
    /// Adding a connection would exceed [`MAX_NODE_CONNS`].
    ConnectionLimitExceeded { node: usize, max: usize },
    /// `check.bin` header magic did not equal [`WEB_NODES_MAGIC`].
    InvalidMagic { expected: u32, found: u32 },
    /// `check.bin` buffer ended before the declared node or connection payload.
    TruncatedBuffer { expected: usize, observed: usize },
    /// Byte-size arithmetic overflowed `usize`.
    SizeOverflow,
}

/// One outgoing connection on a [`WebNode`] (`C_web_connection`, `pathweb.h:69-111`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WebConnection {
    /// Target node index (`0x0`).
    pub node: u16,
    /// Connection `WEBF_*` flags (`0x2`).
    pub flags: u16,
    /// Euclidean distance between endpoints (`0x4`).
    pub distance: f32,
}

impl WebConnection {
    pub const fn new(node: u16, flags: u16, distance: f32) -> Self {
        Self {
            node,
            flags,
            distance,
        }
    }
}

/// One node in the walking/rail web (`C_web_node`, `pathweb.h:113-223`).
#[derive(Clone, Debug, PartialEq)]
pub struct WebNode {
    /// World-space coordinates `(x, y, z)` (`0x0`).
    pub pos: [f32; 3],
    /// Node `WEBF_*` flags (`0xc`).
    pub flags: u16,
    /// Script/mission node ID searched by `FindNodeID` (`0xe`).
    pub id: u16,
    /// Packed width dword; low 16 bits hold width in centimetres (`0x10`, default `50`).
    pub width: u32,
    /// Packed AI check-segment description (`0x14`).
    pub packed_desc: u32,
    /// Outgoing connections (`0x18..0x1d`).
    pub conns: Vec<WebConnection>,
}

impl Default for WebNode {
    fn default() -> Self {
        Self {
            pos: [0.0, 0.0, 0.0],
            flags: 0,
            id: 0,
            width: WEB_DEFAULT_NODE_WIDTH,
            packed_desc: 0,
            conns: Vec::new(),
        }
    }
}

impl WebNode {
    /// Construct a node with native `C_web_node` defaults at `pos` with `flags`.
    pub fn new(pos: [f32; 3], flags: u16) -> Self {
        Self {
            pos,
            flags,
            ..Self::default()
        }
    }

    /// Low 16-bit width in centimetres (`C_web_node::GetWidth`, `pathweb.h:169-172`).
    pub fn width_cm(&self) -> u32 {
        self.width & 0xffff
    }

    /// Index of the connection targeting `node`, or `None` (`C_web_node::FindConnIdx`,
    /// `pathweb.cpp:56-62`).
    pub fn find_conn_idx(&self, node: u16) -> Option<usize> {
        self.conns.iter().position(|c| c.node == node)
    }

    /// Append a connection with Euclidean distance `(to - from).magnitude()`
    /// (`C_web_node::AddConn`, `pathweb.cpp:34-43`).
    pub fn add_conn(
        &mut self,
        node: u16,
        from: [f32; 3],
        to: [f32; 3],
        flags: u16,
    ) -> Result<(), WebPathError> {
        if self.conns.len() >= MAX_NODE_CONNS {
            return Err(WebPathError::ConnectionLimitExceeded {
                node: usize::from(node),
                max: MAX_NODE_CONNS,
            });
        }
        self.conns
            .try_reserve(1)
            .map_err(|_| WebPathError::AllocationFailed)?;
        let dx = to[0] - from[0];
        let dy = to[1] - from[1];
        let dz = to[2] - from[2];
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        self.conns.push(WebConnection::new(node, flags, distance));
        Ok(())
    }

    /// Remove connection `index` by moving the last element into its slot
    /// (`C_web_node::DeleteConn`, `pathweb.cpp:47-53`).
    pub fn delete_conn(&mut self, index: usize) {
        if index < self.conns.len() {
            self.conns.swap_remove(index);
        }
    }
}

/// Per-node scratch cell used by `FindPath` / `FindPathCompFunc` (`C_web_path::S_pathfind`,
/// `pathweb.h:236-246`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathfindEntry {
    pub from: u16,
    pub distance: f32,
}

impl Default for PathfindEntry {
    fn default() -> Self {
        Self {
            from: WEB_NONE,
            distance: WEB_PATHFIND_UNREACHED_DIST,
        }
    }
}

/// Minimal road-network query surface required by `C_web_path::FindPath` and
/// `C_web_path::FindPath_FastByRoads` (`act_mission->GetRoads()`).
pub trait RoadPathBridge {
    /// Whether the road network has at least one crossing (`GetCrossings().size() != 0`).
    fn has_crossings(&self) -> bool;
    /// Nearest road node index without `NEARNODE_FLAG` (`C_roads::GetNearNode`).
    fn get_near_node(&self, pos: [f32; 3]) -> Option<u16>;
    /// Nearest crossing reachable from a zoned road node (`C_roads::FindNearCrossingFromNode`).
    fn find_near_crossing_from_node(&self, zoned_node: u16, back: bool) -> Option<u16>;
    /// Crossing chain from `from` to `to` (`C_roads::FindPathBeweenCross`).
    fn find_path_between_cross(&self, from: u16, to: u16) -> Option<Vec<u16>>;
    /// World position of a crossing or zoned road node (`C_roads::GetPos`).
    fn get_pos(&self, index: u16) -> Option<[f32; 3]>;
}

impl RoadPathBridge for RoadNetwork {
    fn has_crossings(&self) -> bool {
        !self.nodes.is_empty()
    }

    fn get_near_node(&self, pos: [f32; 3]) -> Option<u16> {
        let idx = RoadNetwork::get_near_node(self, pos)?;
        let raw = u16::try_from(idx).ok()?;
        if raw >= ROAD_ZONE_BIT {
            return None;
        }
        Some(raw)
    }

    fn find_near_crossing_from_node(&self, zoned_node: u16, back: bool) -> Option<u16> {
        resolve_zone(self, zoned_node, back)
            .ok()
            .map(|(cross, _dir)| cross)
    }

    fn find_path_between_cross(&self, from: u16, to: u16) -> Option<Vec<u16>> {
        dijkstra_zones(self, usize::from(from), usize::from(to)).ok()
    }

    fn get_pos(&self, index: u16) -> Option<[f32; 3]> {
        if index & ROAD_ZONE_BIT != 0 {
            self.links
                .get(usize::from(index & !ROAD_ZONE_BIT))
                .map(crate::road_network::RoadLink::position)
        } else {
            self.nodes
                .get(usize::from(index))
                .map(crate::road_network::RoadNode::position)
        }
    }
}

/// Safe Rust port of `C_web_path` (`pathweb.h:231-337`, `pathweb.cpp:64-950`).
#[derive(Clone, Debug, PartialEq)]
pub struct WebPathGraph {
    nodes: Vec<WebNode>,
    max_nodes: u32,
    grow_size: u32,
    pathfind: Vec<PathfindEntry>,
    finding_by_roads: bool,
}

impl Default for WebPathGraph {
    fn default() -> Self {
        Self::new(WEB_DEFAULT_GROW_SIZE)
    }
}

impl Drop for WebPathGraph {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl WebPathGraph {
    /// Inline constructor `C_web_path(uint grow)` (`pathweb.h:259-268`).
    pub fn new(grow_size: u32) -> Self {
        Self {
            nodes: Vec::new(),
            max_nodes: 0,
            grow_size,
            pathfind: Vec::new(),
            finding_by_roads: false,
        }
    }

    /// Inline `C_web_path::ClearNode` (`pathweb.h:274-281`): resets active count and frees
    /// pathfinding scratch without dropping logical `max_nodes`.
    pub fn clear_node(&mut self) {
        self.nodes.clear();
        self.pathfind.clear();
        self.finding_by_roads = false;
    }

    /// Active nodes slice.
    pub fn nodes(&self) -> &[WebNode] {
        &self.nodes
    }

    /// Mutable active nodes slice.
    pub fn nodes_mut(&mut self) -> &mut [WebNode] {
        &mut self.nodes
    }

    /// Borrow one node by index (`C_web_path::GetNode`, bounds-checked).
    pub fn node(&self, index: usize) -> Option<&WebNode> {
        self.nodes.get(index)
    }

    /// Mutably borrow one node by index.
    pub fn node_mut(&mut self, index: usize) -> Option<&mut WebNode> {
        self.nodes.get_mut(index)
    }

    /// Active node count (`C_web_path::NumNodes`).
    pub fn num_nodes(&self) -> usize {
        self.nodes.len()
    }

    /// Current logical array capacity (`C_web_path::max_nodes`).
    pub fn max_nodes(&self) -> u32 {
        self.max_nodes
    }

    /// Configured growth increment (`C_web_path::grow_size`).
    pub fn grow_size(&self) -> u32 {
        self.grow_size
    }

    /// Whether a road-assisted long-distance search is currently active.
    pub fn is_finding_by_roads(&self) -> bool {
        self.finding_by_roads
    }

    /// Port of `C_web_path::~C_web_path` (`Game.exe` RVA `0x14a1e0` / VA `0x54a1e0`,
    /// `pathweb.cpp:66-70`).
    ///
    /// Releases both the node array (and each node's connection array) and the pathfinding
    /// work array, resetting capacity and active counts to zero.
    pub fn destroy(&mut self) {
        for node in &mut self.nodes {
            node.conns.clear();
            node.conns.shrink_to_fit();
        }
        self.nodes.clear();
        self.nodes.shrink_to_fit();
        self.max_nodes = 0;
        self.pathfind.clear();
        self.pathfind.shrink_to_fit();
        self.finding_by_roads = false;
    }

    /// Port of `C_web_path::Resize` (`Game.exe` RVA `0x14a220` / VA `0x54a220`,
    /// `pathweb.cpp:74-97`).
    ///
    /// Grows `max_nodes` in multiples of `grow_size` until `max_nodes >= num`, preserving
    /// every active node and its connections. Rejects zero `grow_size`, oversized counts,
    /// arithmetic overflow, and failed reservations without panicking.
    pub fn resize(&mut self, num: u32) -> Result<(), WebPathError> {
        if (num as usize) > MAX_WEB_NODES {
            return Err(WebPathError::NodeCountExceeded {
                requested: num,
                max: MAX_WEB_NODES,
            });
        }
        if self.max_nodes >= num {
            return Ok(());
        }
        if self.grow_size == 0 {
            return Err(WebPathError::ZeroGrowSize);
        }
        let deficit = num - self.max_nodes;
        let steps = deficit.div_ceil(self.grow_size);
        let growth = steps
            .checked_mul(self.grow_size)
            .ok_or(WebPathError::SizeOverflow)?;
        let new_max = self
            .max_nodes
            .checked_add(growth)
            .ok_or(WebPathError::SizeOverflow)?;
        if new_max > MAX_WEB_CAPACITY {
            return Err(WebPathError::CapacityExceeded {
                requested: new_max,
                max: MAX_WEB_CAPACITY,
            });
        }
        let additional = (new_max as usize).saturating_sub(self.nodes.len());
        self.nodes
            .try_reserve(additional)
            .map_err(|_| WebPathError::AllocationFailed)?;
        self.max_nodes = new_max;
        Ok(())
    }

    /// Port of `C_web_path::AddNode` (`Game.exe` RVA `0x14a3b0` / VA `0x54a3b0`,
    /// `pathweb.cpp:100-111`).
    ///
    /// Grows the node array if needed, appends a new node at `(x, y, z)` with `flags`,
    /// `id = 0`, `width = 50`, `packed_desc = 0`, and no connections, and returns its index.
    pub fn add_node(&mut self, x: f32, y: f32, z: f32, flags: u16) -> Result<usize, WebPathError> {
        let current_u32 =
            u32::try_from(self.nodes.len()).map_err(|_| WebPathError::SizeOverflow)?;
        let next_count = current_u32
            .checked_add(1)
            .ok_or(WebPathError::SizeOverflow)?;
        self.resize(next_count)?;
        let index = self.nodes.len();
        let mut node = WebNode::new([x, y, z], flags);
        node.id = 0;
        node.conns.clear();
        self.nodes.push(node);
        Ok(index)
    }

    /// Port of `C_web_path::CreateConnect` (`Game.exe` RVA `0x14a550` / VA `0x54a550`,
    /// `pathweb.cpp:148-175`).
    ///
    /// Connects `node1` and `node2` bidirectionally if they are distinct, not yet connected,
    /// and permitted by [`Self::legal_connect`], returning `Ok(true)`. If already connected,
    /// removes both directions and returns `Ok(false)`. Returns `Ok(false)` on self-edges or
    /// illegal flag combinations.
    pub fn create_connect(&mut self, node1: usize, node2: usize) -> Result<bool, WebPathError> {
        let count = self.nodes.len();
        if node1 >= count {
            return Err(WebPathError::NodeOutOfRange {
                index: node1,
                count,
            });
        }
        if node2 >= count {
            return Err(WebPathError::NodeOutOfRange {
                index: node2,
                count,
            });
        }
        if node1 == node2 {
            return Ok(false);
        }
        let n1_u16 = u16::try_from(node1).map_err(|_| WebPathError::NodeOutOfRange {
            index: node1,
            count,
        })?;
        let n2_u16 = u16::try_from(node2).map_err(|_| WebPathError::NodeOutOfRange {
            index: node2,
            count,
        })?;
        if n1_u16 == WEB_NONE || n2_u16 == WEB_NONE {
            return Err(WebPathError::NodeOutOfRange {
                index: node1.max(node2),
                count,
            });
        }

        if let Some(existing_idx) = self.nodes[node1].find_conn_idx(n2_u16) {
            self.nodes[node1].delete_conn(existing_idx);
            if let Some(back_idx) = self.nodes[node2].find_conn_idx(n1_u16) {
                self.nodes[node2].delete_conn(back_idx);
            }
            return Ok(false);
        }

        let Some(conn_flags) = self.legal_connect(node1, node2) else {
            return Ok(false);
        };
        if self.nodes[node1].conns.len() >= MAX_NODE_CONNS {
            return Err(WebPathError::ConnectionLimitExceeded {
                node: node1,
                max: MAX_NODE_CONNS,
            });
        }
        if self.nodes[node2].conns.len() >= MAX_NODE_CONNS {
            return Err(WebPathError::ConnectionLimitExceeded {
                node: node2,
                max: MAX_NODE_CONNS,
            });
        }
        let p1 = self.nodes[node1].pos;
        let p2 = self.nodes[node2].pos;
        self.nodes[node1].add_conn(n2_u16, p1, p2, conn_flags)?;
        self.nodes[node2].add_conn(n1_u16, p1, p2, conn_flags)?;
        Ok(true)
    }

    /// Port of `C_web_path::LegalConnect` (`Game.exe` RVA `0x14a6d0` / VA `0x54a6d0`,
    /// `pathweb.cpp:179-203`).
    ///
    /// Returns `Some(conn_flags)` if `node1` and `node2` may be connected, or `None` if
    /// either index is out of range, both belong to disjoint network families (rail vs
    /// walking), or neither carries a network flag.
    pub fn legal_connect(&self, node1: usize, node2: usize) -> Option<u16> {
        let f1 = self.nodes.get(node1)?.flags;
        let f2 = self.nodes.get(node2)?.flags;
        let both = f1 | f2;
        let is_rail = (both & (WEBF_RAIL | WEBF_STOP)) != 0;
        let is_walk = (both & (WEBF_PEDESTRIAN | WEBF_WALK_AREA | WEBF_PASSAGE)) != 0;
        if (is_rail && is_walk) || (!is_rail && !is_walk) {
            return None;
        }
        if is_rail {
            return Some(WEBF_RAIL);
        }
        if (both & WEBF_PASSAGE) != 0 {
            return Some(WEBF_PASSAGE);
        }
        if (both & WEBF_WALK_AREA) != 0 {
            return Some(WEBF_WALK_AREA);
        }
        Some(WEBF_PEDESTRIAN)
    }

    /// Port of `C_web_path::ControlNodeConn` (`Game.exe` RVA `0x14a790` / VA `0x54a790`,
    /// `pathweb.cpp:207-227`).
    ///
    /// Re-validates every connection of `node` against [`Self::legal_connect`]: updates
    /// mismatched connection flags on both sides while preserving each side's `WEBF_ONEWAY`
    /// bit, and deletes any connection that is no longer legal (or points out of range).
    pub fn control_node_conn(&mut self, node: usize) -> Result<(), WebPathError> {
        let count = self.nodes.len();
        if node >= count {
            return Err(WebPathError::NodeOutOfRange { index: node, count });
        }
        let node_u16 =
            u16::try_from(node).map_err(|_| WebPathError::NodeOutOfRange { index: node, count })?;
        let mut j = 0usize;
        while j < self.nodes[node].conns.len() {
            let conn_entry = self.nodes[node].conns[j];
            let other = usize::from(conn_entry.node);
            if other >= count {
                self.nodes[node].delete_conn(j);
                continue;
            }
            let oneway = conn_entry.flags & WEBF_ONEWAY;
            let back_idx = self.nodes[other].find_conn_idx(node_u16);
            let back_oneway = back_idx
                .map(|idx| self.nodes[other].conns[idx].flags & WEBF_ONEWAY)
                .unwrap_or(0);
            if let Some(legal_flags) = self.legal_connect(node, other) {
                if legal_flags != conn_entry.flags {
                    self.nodes[node].conns[j].flags = oneway | legal_flags;
                    if let Some(b_idx) = self.nodes[other].find_conn_idx(node_u16) {
                        self.nodes[other].conns[b_idx].flags = back_oneway | legal_flags;
                    }
                }
                j += 1;
            } else {
                self.nodes[node].delete_conn(j);
                if let Some(b_idx) = self.nodes[other].find_conn_idx(node_u16) {
                    self.nodes[other].delete_conn(b_idx);
                }
            }
        }
        Ok(())
    }

    /// Port of `C_web_path::LoadNodes` (`Game.exe` RVA `0x14a8c0` / VA `0x54a8c0`,
    /// `pathweb.cpp:238-263`).
    ///
    /// Frees existing nodes, validates the `check.bin` magic (`0x01abcedf`), validates the
    /// node count and total node + connection byte extents against `bytes` BEFORE allocating,
    /// and parses all packed 30-byte `C_web_node` records followed by each node's 8-byte
    /// `C_web_connection` records.
    pub fn load_nodes(&mut self, bytes: &[u8]) -> Result<usize, WebPathError> {
        self.nodes.clear();
        self.max_nodes = 0;

        if bytes.len() < 4 {
            return Err(WebPathError::TruncatedBuffer {
                expected: 4,
                observed: bytes.len(),
            });
        }
        let magic = read_u32_le(bytes, 0)?;
        if magic != WEB_NODES_MAGIC {
            return Err(WebPathError::InvalidMagic {
                expected: WEB_NODES_MAGIC,
                found: magic,
            });
        }
        if bytes.len() < 8 {
            return Err(WebPathError::TruncatedBuffer {
                expected: 8,
                observed: bytes.len(),
            });
        }
        let count = read_u32_le(bytes, 4)?;
        let count_usize = usize::try_from(count).map_err(|_| WebPathError::SizeOverflow)?;
        if count_usize > MAX_WEB_NODES {
            return Err(WebPathError::NodeCountExceeded {
                requested: count,
                max: MAX_WEB_NODES,
            });
        }

        let nodes_bytes = count_usize
            .checked_mul(WEB_NODE_DISK_SIZE)
            .ok_or(WebPathError::SizeOverflow)?;
        let nodes_end = 8usize
            .checked_add(nodes_bytes)
            .ok_or(WebPathError::SizeOverflow)?;
        if nodes_end > bytes.len() {
            return Err(WebPathError::TruncatedBuffer {
                expected: nodes_end,
                observed: bytes.len(),
            });
        }

        // Pre-validate every node's trailing connection slice before allocating anything.
        let mut cursor = nodes_end;
        for i in 0..count_usize {
            let rec_off = 8 + i * WEB_NODE_DISK_SIZE;
            let num_conns = usize::from(bytes[rec_off + 0x1d]);
            let conn_bytes = num_conns
                .checked_mul(WEB_CONNECTION_DISK_SIZE)
                .ok_or(WebPathError::SizeOverflow)?;
            cursor = cursor
                .checked_add(conn_bytes)
                .ok_or(WebPathError::SizeOverflow)?;
            if cursor > bytes.len() {
                return Err(WebPathError::TruncatedBuffer {
                    expected: cursor,
                    observed: bytes.len(),
                });
            }
        }

        self.resize(count)?;

        let mut conn_cursor = nodes_end;
        for i in 0..count_usize {
            let rec_off = 8 + i * WEB_NODE_DISK_SIZE;
            let pos = [
                read_f32_le(bytes, rec_off)?,
                read_f32_le(bytes, rec_off + 4)?,
                read_f32_le(bytes, rec_off + 8)?,
            ];
            let flags = read_u16_le(bytes, rec_off + 0x0c)?;
            let id = read_u16_le(bytes, rec_off + 0x0e)?;
            let width = read_u32_le(bytes, rec_off + 0x10)?;
            let packed_desc = read_u32_le(bytes, rec_off + 0x14)?;
            let num_conns = usize::from(bytes[rec_off + 0x1d]);

            let mut conns = Vec::new();
            conns
                .try_reserve_exact(num_conns)
                .map_err(|_| WebPathError::AllocationFailed)?;
            for _ in 0..num_conns {
                let target = read_u16_le(bytes, conn_cursor)?;
                let cflags = read_u16_le(bytes, conn_cursor + 2)?;
                let distance = read_f32_le(bytes, conn_cursor + 4)?;
                conn_cursor += WEB_CONNECTION_DISK_SIZE;
                conns.push(WebConnection::new(target, cflags, distance));
            }
            self.nodes.push(WebNode {
                pos,
                flags,
                id,
                width,
                packed_desc,
                conns,
            });
        }

        Ok(count_usize)
    }

    /// Serialize this graph into the packed `check.bin` binary layout read by
    /// [`Self::load_nodes`].
    pub fn encode_nodes(&self) -> Result<Vec<u8>, WebPathError> {
        let count_u32 = u32::try_from(self.nodes.len()).map_err(|_| WebPathError::SizeOverflow)?;
        let mut total_bytes = 8usize
            .checked_add(
                self.nodes
                    .len()
                    .checked_mul(WEB_NODE_DISK_SIZE)
                    .ok_or(WebPathError::SizeOverflow)?,
            )
            .ok_or(WebPathError::SizeOverflow)?;
        for (idx, node) in self.nodes.iter().enumerate() {
            if node.conns.len() > MAX_NODE_CONNS {
                return Err(WebPathError::ConnectionLimitExceeded {
                    node: idx,
                    max: MAX_NODE_CONNS,
                });
            }
            let conn_bytes = node
                .conns
                .len()
                .checked_mul(WEB_CONNECTION_DISK_SIZE)
                .ok_or(WebPathError::SizeOverflow)?;
            total_bytes = total_bytes
                .checked_add(conn_bytes)
                .ok_or(WebPathError::SizeOverflow)?;
        }

        let mut out = Vec::new();
        out.try_reserve_exact(total_bytes)
            .map_err(|_| WebPathError::AllocationFailed)?;
        out.extend_from_slice(&WEB_NODES_MAGIC.to_le_bytes());
        out.extend_from_slice(&count_u32.to_le_bytes());

        for node in &self.nodes {
            let mut rec = [0u8; WEB_NODE_DISK_SIZE];
            rec[0..4].copy_from_slice(&node.pos[0].to_le_bytes());
            rec[4..8].copy_from_slice(&node.pos[1].to_le_bytes());
            rec[8..12].copy_from_slice(&node.pos[2].to_le_bytes());
            rec[0x0c..0x0e].copy_from_slice(&node.flags.to_le_bytes());
            rec[0x0e..0x10].copy_from_slice(&node.id.to_le_bytes());
            rec[0x10..0x14].copy_from_slice(&node.width.to_le_bytes());
            rec[0x14..0x18].copy_from_slice(&node.packed_desc.to_le_bytes());
            let count = node.conns.len() as u8;
            rec[0x1c] = count;
            rec[0x1d] = count;
            out.extend_from_slice(&rec);
        }

        for node in &self.nodes {
            for conn in &node.conns {
                out.extend_from_slice(&conn.node.to_le_bytes());
                out.extend_from_slice(&conn.flags.to_le_bytes());
                out.extend_from_slice(&conn.distance.to_le_bytes());
            }
        }
        Ok(out)
    }

    /// Port of `C_web_path::FindNodeID` (`Game.exe` RVA `0x14af60` / VA `0x54af60`,
    /// `pathweb.cpp:319-328`).
    ///
    /// Linearly scans active nodes and returns the first index whose `id` equals `id`, or
    /// `None` (native `-1`) if no node matches.
    pub fn find_node_id(&self, id: u16) -> Option<usize> {
        for (i, node) in self.nodes.iter().enumerate() {
            if node.id == id {
                return Some(i);
            }
        }
        None
    }

    /// Port of `C_web_path::FindPath_FastByRoads` (`Game.exe` RVA `0x14afa0` / VA `0x54afa0`,
    /// `pathweb.cpp:333-393`).
    ///
    /// Routes long-distance queries along the road crossing graph (`roads`), stitching local
    /// walking-web segments from `from` through each crossing's nearest web node to `to`.
    /// Guards against recursive re-entry via `finding_by_roads` and caps crossing hops at
    /// [`MAX_ROAD_CROSSING_STEPS`].
    pub fn find_path_fast_by_roads(
        &mut self,
        from: usize,
        to: usize,
        path: &mut Vec<u32>,
        flags: u16,
        roads: &dyn RoadPathBridge,
    ) -> bool {
        path.clear();
        if from >= self.nodes.len() || to >= self.nodes.len() {
            return false;
        }
        let prev_flag = self.finding_by_roads;
        self.finding_by_roads = true;
        let result = self.find_path_fast_by_roads_inner(from, to, path, flags, roads);
        self.finding_by_roads = prev_flag;
        result
    }

    fn find_path_fast_by_roads_inner(
        &mut self,
        from: usize,
        to: usize,
        path: &mut Vec<u32>,
        flags: u16,
        roads: &dyn RoadPathBridge,
    ) -> bool {
        let Some(near_from_raw) = roads.get_near_node(self.nodes[from].pos) else {
            return false;
        };
        let near_from = near_from_raw | ROAD_ZONE_BIT;
        let Some(near_to_raw) = roads.get_near_node(self.nodes[to].pos) else {
            return false;
        };
        let near_to = near_to_raw | ROAD_ZONE_BIT;

        let Some(cross_from) = roads.find_near_crossing_from_node(near_from, false) else {
            return false;
        };
        let Some(cross_to) = roads.find_near_crossing_from_node(near_to, false) else {
            return false;
        };

        let rpath = if cross_from == cross_to {
            vec![cross_from]
        } else {
            let Some(crossings) = roads.find_path_between_cross(cross_from, cross_to) else {
                return false;
            };
            crossings
        };
        if rpath.is_empty() || rpath.len() > MAX_ROAD_CROSSING_STEPS {
            return false;
        }

        let mut tmp = Vec::new();
        path.push(from as u32);
        let Some(first_pos) = roads.get_pos(rpath[0]) else {
            return false;
        };
        let Some(mut cur) = self.get_near_node(first_pos, -1.0, flags) else {
            return false;
        };
        if !self.find_path(from, cur, &mut tmp, flags, None) {
            return false;
        }
        for &node in &tmp {
            path.push(node);
        }

        if rpath.len() > 1 {
            for &cross_id in &rpath[1..] {
                let Some(cross_pos) = roads.get_pos(cross_id) else {
                    return false;
                };
                let Some(next) = self.get_near_node(cross_pos, -1.0, flags) else {
                    return false;
                };
                if !self.find_path(cur, next, &mut tmp, flags, None) {
                    return false;
                }
                for &node in tmp.iter().skip(1) {
                    if path.last().copied() != Some(node) {
                        path.push(node);
                    }
                }
                cur = next;
            }
        }

        if !self.find_path(cur, to, &mut tmp, flags, None) {
            return false;
        }
        for &node in tmp.iter().skip(1) {
            if path.last().copied() != Some(node) {
                path.push(node);
            }
        }
        true
    }

    /// Port of `C_web_path::FindPath` (`Game.exe` RVA `0x14b540` / VA `0x54b540`,
    /// `pathweb.cpp:399-488`).
    ///
    /// Frontier shortest-path search over connections matching `flags` (excluding
    /// `WEBF_ONEWAY | WEBF_BLOCKED`), capped at 100 rounds and protected against predecessor
    /// cycles during path reconstruction. Delegates pairs farther than 500 m to
    /// [`Self::find_path_fast_by_roads`] when `roads` is provided and has crossings.
    pub fn find_path(
        &mut self,
        from: usize,
        to: usize,
        path: &mut Vec<u32>,
        flags: u16,
        roads: Option<&dyn RoadPathBridge>,
    ) -> bool {
        let num_nodes = self.nodes.len();
        if num_nodes == 0 || from >= num_nodes || to >= num_nodes {
            return false;
        }
        if from == to {
            path.clear();
            path.push(from as u32);
            return true;
        }
        if !self.finding_by_roads {
            let a = self.nodes[from].pos;
            let b = self.nodes[to].pos;
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            let dz = a[2] - b[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq > WEB_FAST_BY_ROADS_DIST_SQ {
                if let Some(road_bridge) = roads {
                    if road_bridge.has_crossings() {
                        self.finding_by_roads = true;
                        let result =
                            self.find_path_fast_by_roads(from, to, path, flags, road_bridge);
                        self.finding_by_roads = false;
                        return result;
                    }
                }
            }
        }

        if self.reset_pathfind(num_nodes).is_err() {
            return false;
        }

        let mut cur = vec![from];
        let mut next = Vec::new();
        let mut best = WEB_PATHFIND_UNREACHED_DIST;
        let mut rounds = 0u32;
        self.pathfind[from].distance = 0.0;

        while !cur.is_empty() {
            for &u in &cur {
                let u_dist = self.pathfind[u].distance;
                let conn_len = self.nodes[u].conns.len();
                for j in 0..conn_len {
                    let conn = self.nodes[u].conns[j];
                    if (conn.flags & flags) == 0 {
                        continue;
                    }
                    if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                        continue;
                    }
                    let v = usize::from(conn.node);
                    if v >= num_nodes {
                        continue;
                    }
                    let distance = u_dist + conn.distance;
                    if distance.is_finite()
                        && distance < best
                        && distance < self.pathfind[v].distance
                    {
                        if !next.contains(&v) {
                            next.push(v);
                        }
                        self.pathfind[v].distance = distance;
                        self.pathfind[v].from = u as u16;
                        if v == to {
                            best = distance;
                            break;
                        }
                    }
                }
            }
            rounds += 1;
            if rounds > WEB_PATHFIND_MAX_ROUNDS {
                return false;
            }
            std::mem::swap(&mut cur, &mut next);
            next.clear();
        }

        self.reconstruct_path(from, to, true, path)
    }

    /// Port of `C_web_path::FindPathCompFunc` (target-node overload, `Game.exe` RVA
    /// `0x14bb00` / VA `0x54bb00`, `pathweb.cpp:492-573`).
    ///
    /// Frontier shortest-path search from `from` to `to` using caller-supplied edge cost
    /// `cost(from_node, to_node, conn_index)`. Capped at 100 rounds and protected against
    /// predecessor cycles.
    pub fn find_path_comp_func<F>(
        &mut self,
        from: usize,
        to: usize,
        path: &mut Vec<u32>,
        mut cost: F,
        flags: u16,
    ) -> bool
    where
        F: FnMut(u16, u16, u8) -> f32,
    {
        let num_nodes = self.nodes.len();
        if num_nodes == 0 || from >= num_nodes || to >= num_nodes {
            return false;
        }
        if from == to {
            path.clear();
            path.push(from as u32);
            return true;
        }
        if self.reset_pathfind(num_nodes).is_err() {
            return false;
        }

        let mut cur = vec![from];
        let mut next = Vec::new();
        let mut best = WEB_PATHFIND_UNREACHED_DIST;
        let mut rounds = 0u32;
        self.pathfind[from].distance = 0.0;

        while !cur.is_empty() {
            for &u in &cur {
                let u_dist = self.pathfind[u].distance;
                let conn_len = self.nodes[u].conns.len();
                for j in 0..conn_len {
                    let conn = self.nodes[u].conns[j];
                    if (conn.flags & flags) == 0 {
                        continue;
                    }
                    if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                        continue;
                    }
                    let v = usize::from(conn.node);
                    if v >= num_nodes {
                        continue;
                    }
                    let distance = cost(u as u16, conn.node, j as u8) + u_dist;
                    if distance.is_finite()
                        && distance < best
                        && distance < self.pathfind[v].distance
                    {
                        if !next.contains(&v) {
                            next.push(v);
                        }
                        self.pathfind[v].distance = distance;
                        self.pathfind[v].from = u as u16;
                        if v == to {
                            best = distance;
                        }
                    }
                }
            }
            rounds += 1;
            if rounds > WEB_PATHFIND_MAX_ROUNDS {
                return false;
            }
            std::mem::swap(&mut cur, &mut next);
            next.clear();
        }

        self.reconstruct_path(from, to, true, path)
    }

    /// Port of `C_web_path::FindPathCompFunc` (predicate-callback overload, `Game.exe` RVA
    /// `0x14c050` / VA `0x54c050`, `pathweb.cpp:578-668`).
    ///
    /// Frontier shortest-path search from `from` until `end(node)` accepts a goal:
    /// - `0` ([`WEB_END_CONTINUE`]): expand further.
    /// - `1` ([`WEB_END_INCLUDE`]): goal node included in the output path.
    /// - `2` ([`WEB_END_EXCLUDE`]): goal node ends the path without being included.
    /// - `3` ([`WEB_END_SKIP`]): do not expand outgoing connections from this node.
    pub fn find_path_comp_func_pred<E, C>(
        &mut self,
        from: usize,
        mut end: E,
        path: &mut Vec<u32>,
        mut cost: C,
        flags: u16,
    ) -> bool
    where
        E: FnMut(u16) -> i32,
        C: FnMut(u16, u16, u8) -> f32,
    {
        let num_nodes = self.nodes.len();
        if num_nodes == 0 || from >= num_nodes {
            return false;
        }
        if self.reset_pathfind(num_nodes).is_err() {
            return false;
        }

        let mut cur = vec![from];
        let mut next = Vec::new();
        let mut best_node = WEB_NONE;
        let mut best = WEB_PATHFIND_UNREACHED_DIST;
        let mut add_end = true;
        let mut rounds = 0u32;
        self.pathfind[from].distance = 0.0;

        while !cur.is_empty() {
            for &u in &cur {
                let u_dist = self.pathfind[u].distance;
                let conn_len = self.nodes[u].conns.len();
                for j in 0..conn_len {
                    let conn = self.nodes[u].conns[j];
                    if (conn.flags & flags) == 0 {
                        continue;
                    }
                    if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                        continue;
                    }
                    let v = usize::from(conn.node);
                    if v >= num_nodes {
                        continue;
                    }
                    let distance = cost(u as u16, conn.node, j as u8) + u_dist;
                    if distance.is_finite()
                        && distance < best
                        && distance < self.pathfind[v].distance
                    {
                        let is_new = !next.contains(&v);
                        self.pathfind[v].distance = distance;
                        self.pathfind[v].from = u as u16;
                        match end(conn.node) {
                            WEB_END_EXCLUDE => {
                                add_end = false;
                                best_node = conn.node;
                                best = distance;
                            }
                            WEB_END_INCLUDE => {
                                best_node = conn.node;
                                best = distance;
                            }
                            WEB_END_SKIP => {
                                continue;
                            }
                            _ => {}
                        }
                        if is_new {
                            next.push(v);
                        }
                    }
                }
            }
            rounds += 1;
            if rounds > WEB_PATHFIND_MAX_ROUNDS {
                return false;
            }
            std::mem::swap(&mut cur, &mut next);
            next.clear();
        }

        if best_node == WEB_NONE {
            return false;
        }
        self.reconstruct_path(from, usize::from(best_node), add_end, path)
    }

    /// Port of `C_web_path::GetNearNode` (`Game.exe` RVA `0x14c9a0` / VA `0x54c9a0`,
    /// `pathweb.cpp:733-800`).
    ///
    /// Binary-searches `nodes` (assumed sorted ascending by `pos[0]`) for the nearest node
    /// matching `flags` and not marked `WEBF_BLOCKED`. When `radius > 0.0`, nodes strictly
    /// closer than `radius * radius + 0.001` are skipped (minimum-distance filter, not a max
    /// search radius).
    pub fn get_near_node(&self, pos: [f32; 3], radius: f32, flags: u16) -> Option<usize> {
        if !pos[0].is_finite()
            || !pos[1].is_finite()
            || !pos[2].is_finite()
            || radius.is_nan()
            || (radius.is_infinite() && radius > 0.0)
        {
            return None;
        }
        let num_nodes = self.nodes.len();
        if num_nodes == 0 {
            return None;
        }
        let min_dist_sq = if radius > 0.0 {
            radius * radius + 0.001
        } else {
            radius
        };

        let mut lo = 0usize;
        let mut hi = num_nodes - 1;
        let start = if pos[0] < self.nodes[0].pos[0] {
            0
        } else if pos[0] > self.nodes[hi].pos[0] {
            hi
        } else {
            let mut mid;
            loop {
                mid = lo + (hi - lo) / 2;
                if pos[0] < self.nodes[mid].pos[0] {
                    hi = mid;
                } else {
                    lo = mid;
                }
                if hi.saturating_sub(lo) <= 1 {
                    break;
                }
            }
            mid
        };

        let mut best = WEB_NEAR_NODE_INIT_DIST;
        let mut found: Option<usize> = None;

        // Downward scan: `start` down to `0` (`pathweb.cpp:757-776`).
        let mut down = Some(start);
        while let Some(idx) = down {
            let n = &self.nodes[idx];
            if (n.flags & flags) != 0 && (n.flags & WEBF_BLOCKED) == 0 {
                let dy = pos[1] - n.pos[1];
                let dx = pos[0] - n.pos[0];
                let dx_sq = dx * dx;
                if dx_sq > best {
                    break;
                }
                let dz = pos[2] - n.pos[2];
                let d = dx_sq + dy * dy + dz * dz;
                if d >= min_dist_sq && d < best {
                    best = d;
                    found = Some(idx);
                }
            }
            down = idx.checked_sub(1);
        }

        // Upward scan: `start + 1` up to `num_nodes - 1` (`pathweb.cpp:777-796`).
        for (j, n) in self.nodes.iter().enumerate().skip(start + 1) {
            if (n.flags & flags) == 0 || (n.flags & WEBF_BLOCKED) != 0 {
                continue;
            }
            let dy = pos[1] - n.pos[1];
            let dx = n.pos[0] - pos[0];
            let dx_sq = dx * dx;
            if dx_sq > best {
                break;
            }
            let dz = n.pos[2] - pos[2];
            let d = dx_sq + dy * dy + dz * dz;
            if d >= min_dist_sq && d < best {
                best = d;
                found = Some(j);
            }
        }

        found
    }

    /// Port of `C_web_path::IsSorted` (`Game.exe` RVA `0x14ccf0` / VA `0x54ccf0`,
    /// `pathweb.cpp:833-839`).
    ///
    /// Returns `true` when nodes are ordered non-decreasingly by `pos[0]` (`x`).
    pub fn is_sorted(&self) -> bool {
        if let Some(first) = self.nodes.first() {
            if !first.pos[0].is_finite() {
                return false;
            }
        }
        for i in 1..self.nodes.len() {
            if !self.nodes[i].pos[0].is_finite() || self.nodes[i].pos[0] < self.nodes[i - 1].pos[0]
            {
                return false;
            }
        }
        true
    }

    /// Port of `C_web_path::FindPathCompFuncJIPO` (`Game.exe` RVA `0x14d240` / VA `0x54d240`,
    /// `pathweb.cpp:939-950`) and its recursive helper `nodeproc` (`0x54cf30`) /
    /// `_STDVECTCOPY` (`0x54cd70`).
    ///
    /// Depth-first branch-and-bound search starting at `from` with initial bound `666666.0f`,
    /// appending the cheapest path found onto `path` (matching `_STDVECTCOPY`). As in PC/PS2,
    /// `_flags` is unused. Adds active-path cycle tracking plus depth ([`MAX_JIPO_DEPTH`]) and
    /// visit-budget ([`MAX_JIPO_VISITS`]) caps so cyclic or zero-cost graphs always terminate
    /// safely.
    pub fn find_path_comp_func_jipo<E, C>(
        &self,
        from: usize,
        mut end: E,
        path: &mut Vec<u32>,
        mut cost: C,
        _flags: u16,
    ) -> bool
    where
        E: FnMut(u16) -> i32,
        C: FnMut(u16, u16, u8) -> f32,
    {
        if from >= self.nodes.len() {
            return false;
        }
        let mut best_distance = WEB_JIPO_INIT_DIST;
        let mut in_path = vec![false; self.nodes.len()];
        in_path[from] = true;
        let mut visits = 0usize;
        let found = self.nodeproc(
            from,
            None,
            &mut end,
            &mut cost,
            &mut best_distance,
            0.0,
            0,
            &mut visits,
            &mut in_path,
        );
        if let Some(nodes) = found {
            // Native `_STDVECTCOPY(path, found)` appends without clearing `path`.
            path.extend(nodes);
            true
        } else {
            false
        }
    }

    fn nodeproc<E, C>(
        &self,
        from: usize,
        prev_node: Option<usize>,
        end: &mut E,
        cost: &mut C,
        distance: &mut f32,
        add: f32,
        depth: usize,
        visits: &mut usize,
        in_path: &mut [bool],
    ) -> Option<Vec<u32>>
    where
        E: FnMut(u16) -> i32,
        C: FnMut(u16, u16, u8) -> f32,
    {
        if depth >= MAX_JIPO_DEPTH || *visits >= MAX_JIPO_VISITS {
            return None;
        }
        *visits += 1;

        let mut result: Option<Vec<u32>> = None;
        let node = self.nodes.get(from)?;
        for (i, conn) in node.conns.iter().enumerate() {
            if *visits >= MAX_JIPO_VISITS {
                break;
            }
            if (conn.flags & (WEBF_ONEWAY | WEBF_BLOCKED)) != 0 {
                continue;
            }
            let to = usize::from(conn.node);
            if Some(to) == prev_node || to >= self.nodes.len() || in_path[to] {
                continue;
            }
            if (self.nodes[to].flags & WEBF_BLOCKED) != 0 {
                continue;
            }
            let len = cost(from as u16, conn.node, i as u8);
            if !len.is_finite() {
                continue;
            }
            match end(conn.node) {
                WEB_END_CONTINUE => {
                    let total = len + add;
                    if total.is_finite() && total <= *distance {
                        in_path[to] = true;
                        let sub = self.nodeproc(
                            to,
                            Some(from),
                            end,
                            cost,
                            distance,
                            total,
                            depth + 1,
                            visits,
                            in_path,
                        );
                        in_path[to] = false;
                        if let Some(mut sub_path) = sub {
                            sub_path.insert(0, from as u32);
                            result = Some(sub_path);
                        }
                    }
                }
                WEB_END_INCLUDE => {
                    let total = len + add;
                    if total.is_finite() && total < *distance {
                        result = Some(vec![from as u32, to as u32]);
                        *distance = total;
                    }
                }
                WEB_END_EXCLUDE => {
                    let total = len + add;
                    if total.is_finite() && total < *distance {
                        result = Some(vec![from as u32]);
                        *distance = total;
                    }
                }
                WEB_END_SKIP => {}
                _ => {}
            }
        }
        result
    }

    fn reset_pathfind(&mut self, num_nodes: usize) -> Result<(), WebPathError> {
        if self.pathfind.len() != num_nodes {
            self.pathfind.clear();
            self.pathfind
                .try_reserve_exact(num_nodes)
                .map_err(|_| WebPathError::AllocationFailed)?;
            self.pathfind.resize(num_nodes, PathfindEntry::default());
        } else {
            for entry in &mut self.pathfind {
                *entry = PathfindEntry::default();
            }
        }
        Ok(())
    }

    fn reconstruct_path(
        &self,
        from: usize,
        end_node: usize,
        include_end: bool,
        path: &mut Vec<u32>,
    ) -> bool {
        let num_nodes = self.nodes.len();
        if end_node >= num_nodes || self.pathfind[end_node].from == WEB_NONE {
            return false;
        }
        let mut rev = Vec::new();
        if include_end {
            rev.push(end_node as u32);
        }
        let mut cur = end_node;
        let mut steps = 0usize;
        while cur != from {
            steps += 1;
            if steps > num_nodes {
                // Predecessor cycle guard (e.g. negative/zero edge weights).
                return false;
            }
            let prev = self.pathfind[cur].from;
            if prev == WEB_NONE || usize::from(prev) >= num_nodes {
                return false;
            }
            rev.push(u32::from(prev));
            cur = usize::from(prev);
        }
        path.clear();
        for &node in rev.iter().rev() {
            path.push(node);
        }
        true
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, WebPathError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or(WebPathError::TruncatedBuffer {
            expected: offset + 2,
            observed: bytes.len(),
        })?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, WebPathError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(WebPathError::TruncatedBuffer {
            expected: offset + 4,
            observed: bytes.len(),
        })?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Result<f32, WebPathError> {
    Ok(f32::from_bits(read_u32_le(bytes, offset)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::road_network::{
        RoadLink, RoadNode, ROAD_INVALID_NODE, ROAD_LANES, ROAD_LANE_FLAG_OFFSET,
        ROAD_LANE_NEIGHBOR_OFFSET, ROAD_LANE_STRIDE, ROAD_LANE_WEIGHT_OFFSET,
        ROAD_LINK_ENDPOINT_OFFSET, ROAD_LINK_SIZE, ROAD_NODE_SIZE, ROAD_POSITION_OFFSET,
    };

    fn make_linear_graph(count: usize, step_x: f32, flags: u16) -> WebPathGraph {
        let mut g = WebPathGraph::new(10);
        for i in 0..count {
            g.add_node(i as f32 * step_x, 0.0, 0.0, flags).unwrap();
        }
        for i in 0..count.saturating_sub(1) {
            assert!(g.create_connect(i, i + 1).unwrap());
        }
        g
    }

    #[test]
    fn destroy_releases_nodes_capacity_and_pathfind_scratch() {
        let mut g = make_linear_graph(4, 10.0, WEBF_PEDESTRIAN);
        let mut path = Vec::new();
        assert!(g.find_path(0, 3, &mut path, WEBF_PEDESTRIAN, None));
        assert_eq!(path, vec![0, 1, 2, 3]);
        assert!(g.max_nodes() >= 4);

        g.destroy();
        assert_eq!(g.num_nodes(), 0);
        assert_eq!(g.max_nodes(), 0);
        assert!(g.nodes().is_empty());
        assert!(!g.is_finding_by_roads());
    }

    #[test]
    fn resize_grows_in_multiples_and_guards_oom_and_zero_grow() {
        let mut g = WebPathGraph::new(50);
        assert_eq!(g.max_nodes(), 0);
        g.resize(0).unwrap();
        assert_eq!(g.max_nodes(), 0);
        g.resize(1).unwrap();
        assert_eq!(g.max_nodes(), 50);
        g.resize(50).unwrap();
        assert_eq!(g.max_nodes(), 50);
        g.resize(101).unwrap();
        assert_eq!(g.max_nodes(), 150);

        let mut zero_grow = WebPathGraph::new(0);
        assert_eq!(zero_grow.resize(1), Err(WebPathError::ZeroGrowSize));

        let mut huge_count = WebPathGraph::new(50);
        assert_eq!(
            huge_count.resize((MAX_WEB_NODES as u32) + 1),
            Err(WebPathError::NodeCountExceeded {
                requested: (MAX_WEB_NODES as u32) + 1,
                max: MAX_WEB_NODES,
            })
        );

        let mut huge_grow = WebPathGraph::new(MAX_WEB_CAPACITY + 1);
        assert_eq!(
            huge_grow.resize(1),
            Err(WebPathError::CapacityExceeded {
                requested: MAX_WEB_CAPACITY + 1,
                max: MAX_WEB_CAPACITY,
            })
        );
    }

    #[test]
    fn add_node_sets_defaults_and_preserves_existing_nodes() {
        let mut g = WebPathGraph::new(2);
        let a = g.add_node(1.0, 2.0, 3.0, WEBF_PEDESTRIAN).unwrap();
        let b = g.add_node(4.0, 5.0, 6.0, WEBF_WALK_AREA).unwrap();
        let c = g.add_node(7.0, 8.0, 9.0, WEBF_RAIL).unwrap();
        assert_eq!((a, b, c), (0, 1, 2));
        assert_eq!(g.max_nodes(), 4);
        assert_eq!(g.node(0).unwrap().pos, [1.0, 2.0, 3.0]);
        assert_eq!(g.node(0).unwrap().width, WEB_DEFAULT_NODE_WIDTH);
        assert_eq!(g.node(0).unwrap().width_cm(), 50);
        assert_eq!(g.node(0).unwrap().id, 0);
        assert_eq!(g.node(2).unwrap().flags, WEBF_RAIL);
    }

    #[test]
    fn legal_connect_enforces_network_exclusivity_and_flag_precedence() {
        let mut g = WebPathGraph::new(16);
        let ped = g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        let walk = g.add_node(1.0, 0.0, 0.0, WEBF_WALK_AREA).unwrap();
        let pass = g.add_node(2.0, 0.0, 0.0, WEBF_PASSAGE).unwrap();
        let rail = g.add_node(3.0, 0.0, 0.0, WEBF_RAIL).unwrap();
        let stop = g.add_node(4.0, 0.0, 0.0, WEBF_STOP).unwrap();
        let none = g.add_node(5.0, 0.0, 0.0, 0).unwrap();

        assert_eq!(g.legal_connect(ped, ped), Some(WEBF_PEDESTRIAN));
        assert_eq!(g.legal_connect(ped, walk), Some(WEBF_WALK_AREA));
        assert_eq!(g.legal_connect(walk, pass), Some(WEBF_PASSAGE));
        assert_eq!(g.legal_connect(ped, pass), Some(WEBF_PASSAGE));
        assert_eq!(g.legal_connect(rail, stop), Some(WEBF_RAIL));
        assert_eq!(g.legal_connect(stop, stop), Some(WEBF_RAIL));
        assert_eq!(g.legal_connect(rail, ped), None);
        assert_eq!(g.legal_connect(stop, walk), None);
        assert_eq!(g.legal_connect(none, none), None);
        assert_eq!(g.legal_connect(99, ped), None);
    }

    #[test]
    fn create_connect_toggles_bidirectional_edges_with_euclidean_distance() {
        let mut g = WebPathGraph::new(8);
        let a = g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        let b = g.add_node(3.0, 4.0, 0.0, WEBF_WALK_AREA).unwrap();
        let r = g.add_node(10.0, 0.0, 0.0, WEBF_RAIL).unwrap();

        // Self-edge and illegal rail+pedestrian pair do nothing.
        assert!(!g.create_connect(a, a).unwrap());
        assert!(!g.create_connect(a, r).unwrap());
        assert!(g.node(a).unwrap().conns.is_empty());

        // First call connects both ways with distance 5.0 and WEBF_WALK_AREA.
        assert!(g.create_connect(a, b).unwrap());
        assert_eq!(g.node(a).unwrap().conns.len(), 1);
        assert_eq!(g.node(b).unwrap().conns.len(), 1);
        assert_eq!(g.node(a).unwrap().conns[0].flags, WEBF_WALK_AREA);
        assert!((g.node(a).unwrap().conns[0].distance - 5.0).abs() < 1e-5);
        assert!((g.node(b).unwrap().conns[0].distance - 5.0).abs() < 1e-5);

        // Second call disconnects both ways.
        assert!(!g.create_connect(a, b).unwrap());
        assert!(g.node(a).unwrap().conns.is_empty());
        assert!(g.node(b).unwrap().conns.is_empty());

        assert_eq!(
            g.create_connect(0, 99),
            Err(WebPathError::NodeOutOfRange {
                index: 99,
                count: 3,
            })
        );
    }

    #[test]
    fn control_node_conn_updates_flags_preserves_oneway_and_prunes_illegal() {
        let mut g = WebPathGraph::new(8);
        let a = g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        let b = g.add_node(5.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        let c = g.add_node(10.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        assert!(g.create_connect(a, b).unwrap());
        assert!(g.create_connect(a, c).unwrap());

        // Mark a->b one-way and upgrade b to WEBF_WALK_AREA; change c to WEBF_RAIL (now illegal).
        g.node_mut(a).unwrap().conns[0].flags |= WEBF_ONEWAY;
        g.node_mut(b).unwrap().flags = WEBF_WALK_AREA;
        g.node_mut(c).unwrap().flags = WEBF_RAIL;

        g.control_node_conn(a).unwrap();

        // Connection to c was deleted on both sides; connection to b updated to WALK_AREA + ONEWAY.
        assert_eq!(g.node(a).unwrap().conns.len(), 1);
        assert_eq!(g.node(a).unwrap().conns[0].node, b as u16);
        assert_eq!(
            g.node(a).unwrap().conns[0].flags,
            WEBF_WALK_AREA | WEBF_ONEWAY
        );
        assert_eq!(g.node(b).unwrap().conns.len(), 1);
        assert_eq!(g.node(b).unwrap().conns[0].flags, WEBF_WALK_AREA);
        assert!(g.node(c).unwrap().conns.is_empty());
    }

    #[test]
    fn load_nodes_roundtrips_binary_and_rejects_malformed_inputs() {
        let mut src = WebPathGraph::new(10);
        let a = src.add_node(-5.0, 1.0, 2.0, WEBF_PEDESTRIAN).unwrap();
        let b = src.add_node(15.0, 1.0, 2.0, WEBF_WALK_AREA).unwrap();
        src.node_mut(a).unwrap().id = 42;
        src.node_mut(a).unwrap().width = 180;
        src.node_mut(a).unwrap().packed_desc = 0x1234_5678;
        src.node_mut(b).unwrap().id = 99;
        src.create_connect(a, b).unwrap();

        let bytes = src.encode_nodes().unwrap();
        let mut dst = WebPathGraph::new(50);
        let loaded = dst.load_nodes(&bytes).unwrap();
        assert_eq!(loaded, 2);
        assert_eq!(dst.max_nodes(), 50);
        assert_eq!(dst.nodes(), src.nodes());
        assert_eq!(dst.find_node_id(42), Some(0));
        assert_eq!(dst.find_node_id(99), Some(1));
        assert_eq!(dst.find_node_id(777), None);

        // Wrong magic clears existing nodes and fails cleanly.
        let mut bad_magic = bytes.clone();
        bad_magic[0] ^= 0xff;
        assert!(matches!(
            dst.load_nodes(&bad_magic),
            Err(WebPathError::InvalidMagic { .. })
        ));
        assert_eq!(dst.num_nodes(), 0);

        // Oversized node count is rejected before allocation (anti-OOM).
        let mut oom = Vec::new();
        oom.extend_from_slice(&WEB_NODES_MAGIC.to_le_bytes());
        oom.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
        assert_eq!(
            dst.load_nodes(&oom),
            Err(WebPathError::NodeCountExceeded {
                requested: 0xffff_ffff,
                max: MAX_WEB_NODES,
            })
        );

        // Truncated node table rejected.
        let truncated_nodes = &bytes[..8 + WEB_NODE_DISK_SIZE];
        assert!(matches!(
            dst.load_nodes(truncated_nodes),
            Err(WebPathError::TruncatedBuffer { .. })
        ));

        // Truncated connection payload rejected before allocation.
        let truncated_conns = &bytes[..bytes.len() - 4];
        assert!(matches!(
            dst.load_nodes(truncated_conns),
            Err(WebPathError::TruncatedBuffer { .. })
        ));
        assert_eq!(dst.num_nodes(), 0);
    }

    #[test]
    fn find_path_respects_flags_oneway_blocked_round_cap_and_cycles() {
        // Diamond: 0 -> 1 -> 3 (cost 20), 0 -> 2 -> 3 (cost 10).
        let mut g = WebPathGraph::new(8);
        g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(10.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(5.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(20.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.create_connect(0, 1).unwrap();
        g.create_connect(1, 3).unwrap();
        g.create_connect(0, 2).unwrap();
        g.create_connect(2, 3).unwrap();
        // Force custom distances: path via 2 is shorter.
        g.node_mut(0).unwrap().conns[0].distance = 10.0;
        g.node_mut(1).unwrap().conns[1].distance = 10.0;
        g.node_mut(0).unwrap().conns[1].distance = 3.0;
        g.node_mut(2).unwrap().conns[1].distance = 4.0;

        let mut path = Vec::new();
        assert!(g.find_path(0, 3, &mut path, WEBF_PEDESTRIAN, None));
        assert_eq!(path, vec![0, 2, 3]);

        // Block 0->2 via WEBF_ONEWAY: must fall back to 0->1->3.
        g.node_mut(0).unwrap().conns[1].flags |= WEBF_ONEWAY;
        assert!(g.find_path(0, 3, &mut path, WEBF_PEDESTRIAN, None));
        assert_eq!(path, vec![0, 1, 3]);

        // Block 0->1 via WEBF_BLOCKED: unreachable.
        g.node_mut(0).unwrap().conns[0].flags |= WEBF_BLOCKED;
        assert!(!g.find_path(0, 3, &mut path, WEBF_PEDESTRIAN, None));

        // Same start and end returns `[from]`.
        assert!(g.find_path(2, 2, &mut path, WEBF_PEDESTRIAN, None));
        assert_eq!(path, vec![2]);

        // 100-round cap: chain of 103 nodes (102 hops) fails in native FindPath.
        let mut long_chain = make_linear_graph(103, 1.0, WEBF_PEDESTRIAN);
        assert!(!long_chain.find_path(0, 102, &mut path, WEBF_PEDESTRIAN, None));

        // Negative-weight cycle guard prevents infinite loop during reconstruction.
        let mut neg = make_linear_graph(3, 1.0, WEBF_PEDESTRIAN);
        neg.create_connect(2, 0).unwrap();
        for n in neg.nodes_mut() {
            for c in &mut n.conns {
                c.distance = -1.0;
            }
        }
        assert!(!neg.find_path(0, 2, &mut path, WEBF_PEDESTRIAN, None));
    }

    #[test]
    fn find_path_comp_func_both_overloads_work() {
        // Chain 0 - 1 - 2 - 3 plus bypass 0 - 3.
        let mut g = make_linear_graph(4, 10.0, WEBF_PEDESTRIAN);
        g.create_connect(0, 3).unwrap();

        let mut path = Vec::new();
        // Target-node overload: penalize direct 0->3 edge heavily so 0->1->2->3 wins.
        let ok = g.find_path_comp_func(
            0,
            3,
            &mut path,
            |u, v, _| if u == 0 && v == 3 { 100.0 } else { 1.0 },
            WEBF_PEDESTRIAN,
        );
        assert!(ok);
        assert_eq!(path, vec![0, 1, 2, 3]);

        // Predicate overload: node 2 returns WEB_END_EXCLUDE (2), node 3 returns WEB_END_SKIP (3).
        let ok_pred = g.find_path_comp_func_pred(
            0,
            |n| match n {
                2 => WEB_END_EXCLUDE,
                3 => WEB_END_SKIP,
                _ => WEB_END_CONTINUE,
            },
            &mut path,
            |_, _, _| 2.0,
            WEBF_PEDESTRIAN,
        );
        assert!(ok_pred);
        assert_eq!(path, vec![0, 1]);

        // Predicate overload with WEB_END_INCLUDE includes goal node.
        let ok_inc = g.find_path_comp_func_pred(
            0,
            |n| {
                if n == 2 {
                    WEB_END_INCLUDE
                } else {
                    WEB_END_CONTINUE
                }
            },
            &mut path,
            |u, v, _| if u == 0 && v == 3 { 100.0 } else { 1.0 },
            WEBF_PEDESTRIAN,
        );
        assert!(ok_inc);
        assert_eq!(path, vec![0, 1, 2]);
    }

    #[test]
    fn find_path_fast_by_roads_integrates_with_real_road_network() {
        // Build a 2-crossing RoadNetwork at x=0 and x=600 connected by a road node at x=300.
        let mut c0 = [0u8; ROAD_NODE_SIZE];
        c0[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4].copy_from_slice(&0.0f32.to_le_bytes());
        c0[ROAD_LANE_FLAG_OFFSET..ROAD_LANE_FLAG_OFFSET + 2]
            .copy_from_slice(&ROAD_ZONE_BIT.to_le_bytes());
        for lane in 0..ROAD_LANES {
            let n_off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            let w_off = ROAD_LANE_WEIGHT_OFFSET + lane * ROAD_LANE_STRIDE;
            let nbr = if lane == 0 { 1u16 } else { ROAD_INVALID_NODE };
            let wt = if lane == 0 { 600.0f32 } else { 0.0f32 };
            c0[n_off..n_off + 2].copy_from_slice(&nbr.to_le_bytes());
            c0[w_off..w_off + 4].copy_from_slice(&wt.to_le_bytes());
        }

        let mut c1 = [0u8; ROAD_NODE_SIZE];
        c1[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4].copy_from_slice(&600.0f32.to_le_bytes());
        c1[ROAD_LANE_FLAG_OFFSET..ROAD_LANE_FLAG_OFFSET + 2]
            .copy_from_slice(&(ROAD_ZONE_BIT | 1u16).to_le_bytes());
        for lane in 0..ROAD_LANES {
            let n_off = ROAD_LANE_NEIGHBOR_OFFSET + lane * ROAD_LANE_STRIDE;
            let w_off = ROAD_LANE_WEIGHT_OFFSET + lane * ROAD_LANE_STRIDE;
            let nbr = if lane == 0 { 0u16 } else { ROAD_INVALID_NODE };
            let wt = if lane == 0 { 600.0f32 } else { 0.0f32 };
            c1[n_off..n_off + 2].copy_from_slice(&nbr.to_le_bytes());
            c1[w_off..w_off + 4].copy_from_slice(&wt.to_le_bytes());
        }

        // Two sorted road links between c0 (0) and c1 (1): link 0 near x=10, link 1 near x=590.
        let mut l0 = [0u8; ROAD_LINK_SIZE];
        l0[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4].copy_from_slice(&10.0f32.to_le_bytes());
        l0[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
            .copy_from_slice(&0u16.to_le_bytes());
        l0[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
            .copy_from_slice(&(ROAD_ZONE_BIT | 1u16).to_le_bytes());

        let mut l1 = [0u8; ROAD_LINK_SIZE];
        l1[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4].copy_from_slice(&590.0f32.to_le_bytes());
        l1[ROAD_LINK_ENDPOINT_OFFSET..ROAD_LINK_ENDPOINT_OFFSET + 2]
            .copy_from_slice(&ROAD_ZONE_BIT.to_le_bytes());
        l1[ROAD_LINK_ENDPOINT_OFFSET + 2..ROAD_LINK_ENDPOINT_OFFSET + 4]
            .copy_from_slice(&1u16.to_le_bytes());

        let roads = RoadNetwork {
            nodes: vec![RoadNode { bytes: c0 }, RoadNode { bytes: c1 }],
            links: vec![RoadLink { bytes: l0 }, RoadLink { bytes: l1 }],
        };

        // Sorted walking web spanning x = 0..=600 in 60 m hops (11 nodes, distance > 500 m).
        let mut g = make_linear_graph(11, 60.0, WEBF_PEDESTRIAN);
        assert!(g.is_sorted());

        let mut path = Vec::new();
        // Calling find_path with distance 600 m > 500 m triggers FindPath_FastByRoads.
        assert!(g.find_path(0, 10, &mut path, WEBF_PEDESTRIAN, Some(&roads)));
        assert!(!g.is_finding_by_roads());
        assert_eq!(path.first().copied(), Some(0));
        assert_eq!(path.last().copied(), Some(10));

        // Direct call to find_path_fast_by_roads also succeeds without infinite recursion.
        let mut direct_path = Vec::new();
        assert!(g.find_path_fast_by_roads(0, 10, &mut direct_path, WEBF_PEDESTRIAN, &roads));
        assert_eq!(direct_path, path);
    }

    #[test]
    fn get_near_node_and_is_sorted_cover_binary_search_radius_and_blocked() {
        let mut g = WebPathGraph::new(10);
        assert!(g.is_sorted());
        assert_eq!(g.get_near_node([0.0, 0.0, 0.0], -1.0, WEB_NODES_ANY), None);

        g.add_node(-20.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN | WEBF_BLOCKED)
            .unwrap();
        g.add_node(2.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(10.0, 0.0, 0.0, WEBF_RAIL).unwrap();
        g.add_node(25.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        assert!(g.is_sorted());

        // Node 1 is at origin but WEBF_BLOCKED, so node 2 (x=2) is selected.
        assert_eq!(
            g.get_near_node([0.0, 0.0, 0.0], -1.0, WEBF_PEDESTRIAN),
            Some(2)
        );
        // Minimum radius 3.0 skips node 2 (d=2 < 3) and selects node 0 (x=-20, d=20) over node 4 (x=25).
        assert_eq!(
            g.get_near_node([0.0, 0.0, 0.0], 3.0, WEBF_PEDESTRIAN),
            Some(0)
        );
        // Rail flag picks node 3.
        assert_eq!(g.get_near_node([0.0, 0.0, 0.0], -1.0, WEBF_RAIL), Some(3));
        // Out-of-range x bounds (left and right of array).
        assert_eq!(
            g.get_near_node([-100.0, 0.0, 0.0], -1.0, WEBF_PEDESTRIAN),
            Some(0)
        );
        assert_eq!(
            g.get_near_node([100.0, 0.0, 0.0], -1.0, WEBF_PEDESTRIAN),
            Some(4)
        );
        // NaN position returns None safely.
        assert_eq!(
            g.get_near_node([f32::NAN, 0.0, 0.0], -1.0, WEB_NODES_ANY),
            None
        );

        // Adding an out-of-order x makes is_sorted return false.
        g.add_node(5.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        assert!(!g.is_sorted());
    }

    #[test]
    fn find_path_comp_func_jipo_finds_cheapest_appends_and_guards_cycles() {
        // Triangle 0-1-2-0 plus exit 1->3 (cost 10) and 2->3 (cost 1).
        let mut g = WebPathGraph::new(8);
        g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(1.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(2.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.add_node(3.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.create_connect(0, 1).unwrap();
        g.create_connect(1, 2).unwrap();
        g.create_connect(2, 0).unwrap();
        g.create_connect(1, 3).unwrap();
        g.create_connect(2, 3).unwrap();

        // Pre-populate path to verify `_STDVECTCOPY` append semantics.
        let mut path = vec![99];
        let ok = g.find_path_comp_func_jipo(
            0,
            |n| {
                if n == 3 {
                    WEB_END_INCLUDE
                } else {
                    WEB_END_CONTINUE
                }
            },
            &mut path,
            |u, v, _| match (u, v) {
                (0, 2) | (2, 3) => 1.0,
                (1, 3) => 10.0,
                _ => 2.0,
            },
            0,
        );
        assert!(ok);
        assert_eq!(path, vec![99, 0, 2, 3]);

        // Exclude-end (return 2) omits target node 3.
        let mut excl = Vec::new();
        assert!(g.find_path_comp_func_jipo(
            0,
            |n| if n == 3 {
                WEB_END_EXCLUDE
            } else {
                WEB_END_CONTINUE
            },
            &mut excl,
            |u, v, _| if (u == 0 && v == 2) || (u == 2 && v == 3) {
                1.0
            } else {
                10.0
            },
            0,
        ));
        assert_eq!(excl, vec![0, 2]);

        // Zero-cost 3-cycle with no goal terminates safely via active-path cycle guard.
        let mut no_goal = Vec::new();
        assert!(!g.find_path_comp_func_jipo(
            0,
            |_| WEB_END_CONTINUE,
            &mut no_goal,
            |_, _, _| 0.0,
            0,
        ));
        assert!(no_goal.is_empty());

        // Blocked target node is skipped by nodeproc.
        g.node_mut(3).unwrap().flags |= WEBF_BLOCKED;
        assert!(!g.find_path_comp_func_jipo(
            0,
            |n| if n == 3 {
                WEB_END_INCLUDE
            } else {
                WEB_END_CONTINUE
            },
            &mut no_goal,
            |_, _, _| 1.0,
            0,
        ));
    }

    #[test]
    fn find_node_id_returns_first_match_or_none() {
        let mut g = WebPathGraph::new(4);
        assert_eq!(g.find_node_id(0), None);
        let a = g.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        let b = g.add_node(1.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        let c = g.add_node(2.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        g.node_mut(a).unwrap().id = 10;
        g.node_mut(b).unwrap().id = 666;
        g.node_mut(c).unwrap().id = 666;
        assert_eq!(g.find_node_id(10), Some(0));
        assert_eq!(g.find_node_id(666), Some(1));
        assert_eq!(g.find_node_id(999), None);
    }

    #[test]
    fn load_nodes_handles_zero_count_trailing_bytes_and_dangling_targets_safely() {
        // Zero nodes is valid and clears graph.
        let mut empty_bin = Vec::new();
        empty_bin.extend_from_slice(&WEB_NODES_MAGIC.to_le_bytes());
        empty_bin.extend_from_slice(&0u32.to_le_bytes());
        empty_bin.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef]); // trailing bytes ignored
        let mut g = make_linear_graph(2, 5.0, WEBF_PEDESTRIAN);
        assert_eq!(g.load_nodes(&empty_bin).unwrap(), 0);
        assert_eq!(g.num_nodes(), 0);
        assert_eq!(g.max_nodes(), 0);

        // Graph with an out-of-range connection target loads without panic and is handled safely.
        let mut src = WebPathGraph::new(4);
        src.add_node(0.0, 0.0, 0.0, WEBF_PEDESTRIAN).unwrap();
        src.node_mut(0)
            .unwrap()
            .conns
            .push(WebConnection::new(999, WEBF_PEDESTRIAN, 1.0));
        let bin = src.encode_nodes().unwrap();
        g.load_nodes(&bin).unwrap();
        let mut path = Vec::new();
        assert!(!g.find_path(0, 1, &mut path, WEBF_PEDESTRIAN, None));
        g.control_node_conn(0).unwrap();
        assert!(g.node(0).unwrap().conns.is_empty());
    }

    #[test]
    fn find_path_comp_func_and_jipo_enforce_depth_and_bad_cost_guards() {
        let mut g = make_linear_graph(5, 2.0, WEBF_PEDESTRIAN);
        let mut path = Vec::new();
        // NaN cost never relaxes any edge.
        assert!(!g.find_path_comp_func(0, 4, &mut path, |_, _, _| f32::NAN, WEBF_PEDESTRIAN));
        assert!(!g.find_path_comp_func_pred(
            0,
            |n| if n == 4 {
                WEB_END_INCLUDE
            } else {
                WEB_END_CONTINUE
            },
            &mut path,
            |_, _, _| f32::NAN,
            WEBF_PEDESTRIAN,
        ));

        // WEB_END_SKIP blocks expansion past node 2 in predicate overload.
        assert!(!g.find_path_comp_func_pred(
            0,
            |n| match n {
                2 => WEB_END_SKIP,
                4 => WEB_END_INCLUDE,
                _ => WEB_END_CONTINUE,
            },
            &mut path,
            |_, _, _| 1.0,
            WEBF_PEDESTRIAN,
        ));

        // JIPO depth cap prevents stack overflow on chains deeper than MAX_JIPO_DEPTH.
        let deep = make_linear_graph(MAX_JIPO_DEPTH + 10, 1.0, WEBF_PEDESTRIAN);
        let goal = (MAX_JIPO_DEPTH + 9) as u16;
        assert!(!deep.find_path_comp_func_jipo(
            0,
            |n| if n == goal {
                WEB_END_INCLUDE
            } else {
                WEB_END_CONTINUE
            },
            &mut path,
            |_, _, _| 1.0,
            0,
        ));
    }

    #[test]
    fn find_path_fast_by_roads_handles_same_crossing_and_failures() {
        struct MockRoads {
            same_crossing: bool,
            oversized_rpath: bool,
        }
        impl RoadPathBridge for MockRoads {
            fn has_crossings(&self) -> bool {
                true
            }
            fn get_near_node(&self, pos: [f32; 3]) -> Option<u16> {
                Some(if pos[0] < 20.0 { 0 } else { 1 })
            }
            fn find_near_crossing_from_node(&self, zoned_node: u16, _back: bool) -> Option<u16> {
                if self.same_crossing {
                    Some(0)
                } else {
                    Some(zoned_node & !ROAD_ZONE_BIT)
                }
            }
            fn find_path_between_cross(&self, _from: u16, _to: u16) -> Option<Vec<u16>> {
                if self.oversized_rpath {
                    Some(vec![0; MAX_ROAD_CROSSING_STEPS + 1])
                } else {
                    None
                }
            }
            fn get_pos(&self, _index: u16) -> Option<[f32; 3]> {
                Some([20.0, 0.0, 0.0])
            }
        }

        let mut g = make_linear_graph(5, 10.0, WEBF_PEDESTRIAN);
        let mut path = Vec::new();
        let same = MockRoads {
            same_crossing: true,
            oversized_rpath: false,
        };
        assert!(g.find_path_fast_by_roads(0, 4, &mut path, WEBF_PEDESTRIAN, &same));
        assert_eq!(path.first().copied(), Some(0));
        assert_eq!(path.last().copied(), Some(4));

        // Oversized road crossing chain is rejected by MAX_ROAD_CROSSING_STEPS guard.
        let oversized = MockRoads {
            same_crossing: false,
            oversized_rpath: true,
        };
        assert!(!g.find_path_fast_by_roads(0, 4, &mut path, WEBF_PEDESTRIAN, &oversized));

        // Unreachable road crossing pair returns false.
        let unreachable = MockRoads {
            same_crossing: false,
            oversized_rpath: false,
        };
        assert!(!g.find_path_fast_by_roads(0, 4, &mut path, WEBF_PEDESTRIAN, &unreachable));

        // Out-of-range endpoints return false safely.
        assert!(!g.find_path_fast_by_roads(99, 4, &mut path, WEBF_PEDESTRIAN, &same));
    }
}
