//! Native Mafia 1 AI Director bridging `lhr_decomp_parity::{ai_sensors_wayfind, ai_entity_combat}`
//! and `crate::ai_action_combat` into the live session gameplay tick.
//!
//! Provides:
//! - [`SessionAiNavCache`]: lazy per-mission projection of `check.bin` (`WebPathView`) and
//!   `clusters.seg` (`game_ai_segments::CheckSegClusters`, decoding `0x38`-byte `AiSegCorner`
//!   records with strict finite/`radius >= 0.0` validation) into `ai_sensors_wayfind` graphs.
//! - Zero-heap-churn borrowed world adapters: [`SessionWayfindWorld`], [`SessionSensorEnv`],
//!   and [`SessionCrossFireWorld`].
//! - [`NativeHostileBrain`] and [`NativeAiState`]: compact, leak-free per-session AI state
//!   driving sensory perception (120° vision cone, 35 m range, 4 m 360° awareness, LOS smell
//!   blobs, 45 m gunshots / 10 m footsteps with 4000 ms expiry), crossfire evasion
//!   (`beware_cross_fire` -> 800 ms `AIACTION_STRAFEBEWARE`), 6-priority tactical job
//!   selection (throttled to `repath_cooldown_ms = 500` ms & max 2 full `WebPath` searches
//!   per tick), `AiSpaceCoverage` fan-out, corner cover crouch/peek cycles, 600 ms stuck
//!   detection (`add_blocked_con` + repath), and a strict VM script-job/cutscene guard.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::PI;

use lhr_decomp_parity::ai_entity_combat::{
    self, AiCharacterLog, AiEntityCombat, CrossFireActor, CrossFireWorld, EntityFireView,
    PlayerFireView,
};
use lhr_decomp_parity::ai_sensors_wayfind::{
    self, AiBlob, AiCornerHideInfo, AiSegCorner, AiSensors, AiSoundContact, AiVisualContact,
    AiWayfind, BlockedCon, CheckSegClusters, CheckSegSpecial, CheckSegment, SensorEnv,
    WayfindOptions, WayfindWorld, WebConnection, WebNode, WebPath,
};

use super::raycast_static_fraction_in_collision;
use crate::ai_action_combat::{
    self, AiActionCombatManager, AiSpaceCoverage, HostileActorSensorSample, HostileCoverageEntity,
    DIR8_TABLE_N, STRAFE_REACTION_DURATION_MS,
};
use crate::collision_queries::COLF2_SEE_THROUGH;
use crate::combat_gameplay::{
    HostileAiTracker, HostileCombatant, HostileFireEvent, HostileFireEvents, BLOOD_SPLASH_MAX_MS,
    BLOOD_SPLASH_MIN_MS, HOSTILE_ACQUISITION_RANGE_M, HOSTILE_COVER_CYCLE_MS,
    HOSTILE_CROUCHING_AIM_HEIGHT_M, HOSTILE_FIRE_CADENCE_MAX_MS, HOSTILE_FIRE_CADENCE_MIN_MS,
    HOSTILE_RELOAD_DURATION_MS, HOSTILE_STANDING_AIM_HEIGHT_M, MAX_HOSTILE_SHOOTERS,
};
use crate::game_ai_segments;
use crate::game_collision::GameCollision;
use crate::mission_components::WebPathView;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Synthetic actor ID representing Tommy inside `AiSensors` / `AiEntityCombat` logs
/// (chosen high above all hostile shooter IDs so it can never collide).
pub(crate) const NATIVE_AI_PLAYER_ACTOR_ID: u32 = 0x7fff_ffff;

/// Standard pedestrian AI wayfinding mask (`WEBF_PEDESTRIAN | WEBF_WALK_AREA`).
pub(crate) const NATIVE_AI_WEB_MODE: u32 = ai_entity_combat::ENTITY_AI_WEBF;

/// Passage-inclusive fallback wayfinding mask (`WEBF_PEDESTRIAN | WEBF_WALK_AREA | WEBF_PASSAGE`).
const NATIVE_AI_PASSAGE_WEB_MODE: u32 =
    ai_entity_combat::ENTITY_AI_WEBF | ai_sensors_wayfind::WEBF_PASSAGE as u32;

/// Number of player position-trail `AiBlob` slots retained for LOS-loss scent search.
const PLAYER_BLOB_TRAIL_SLOTS: usize = 4;
/// Sampling interval (ms) for appending to the 4-slot player `AiBlob` trail ring buffer.
const PLAYER_BLOB_INTERVAL_MS: u32 = 250;
/// Maximum queued gunshot events retained before a tick drains them.
const MAX_PENDING_GUNSHOTS: usize = 16;

/// Visual sensor maximum range (meters).
pub(crate) const VISION_RANGE_M: f32 = 35.0;
/// Cosine of half the 120° vision cone (`cos(60°) = 0.5`).
const VISION_HALF_CONE_COS: f32 = 0.5;
/// Close-quarters 360° situational awareness radius (meters).
pub(crate) const AWARENESS_360_RANGE_M: f32 = 4.0;
/// Maximum hearing distance (meters) for `ARENA_SOUND_SHOT`.
pub(crate) const GUNSHOT_HEAR_RANGE_M: f32 = 45.0;
/// Maximum hearing distance (meters) for `ARENA_SOUND_STEP` (player sprinting).
pub(crate) const FOOTSTEP_HEAR_RANGE_M: f32 = 10.0;

/// Default hostile sight sensitivity (`1.05 - 0.85 = 0.20` visual threshold).
const DEFAULT_OWNER_SIGHT: f32 = 0.85;
/// Default hostile hearing sensitivity (`1.05 - 0.85 = 0.20` sound threshold).
const DEFAULT_OWNER_HEARING: f32 = 0.85;

/// Minimum delay (ms) between full `WebPath` searches for a single hostile brain.
pub(crate) const REPATH_COOLDOWN_MS: u32 = 500;
/// Maximum full `WebPath` searches permitted across all hostiles in a single tick.
pub(crate) const MAX_FULL_WEB_SEARCHES_PER_TICK: usize = 2;

/// Stuck-detection window (ms) before recording `add_blocked_con` and forcing repath.
pub(crate) const STUCK_DETECT_MS: u32 = 600;
/// Minimum horizontal displacement (meters) required to reset the stuck timer.
const STUCK_MIN_PROGRESS_M: f32 = 0.25;
/// Expiration window (ms) for dynamically blocked web connections/nodes.
const BLOCKED_CON_EXPIRE_MS: u32 = 5_000;

/// Horizontal arrival radius (meters) for advancing through `WebPath` waypoints.
const WAYPOINT_ARRIVAL_RADIUS_M: f32 = 0.75;
/// Target runaway separation distance (meters) passed to `find_way_runaway_v1`.
const RUNAWAY_TARGET_DIST_M: f32 = 18.0;
/// Minimum desired engagement distance (meters) for `find_way_forward_v2`.
const NORMAL_FIGHT_MIN_DIST_M: f32 = 8.0;
/// Distance band `[MIN, MAX]` (meters) eligible for `BarricadeCrouchFight` fan-out.
const BARRICADE_MIN_DIST_M: f32 = 7.0;
const BARRICADE_MAX_DIST_M: f32 = 24.0;
/// Sibling separation threshold (meters) for `AiSpaceCoverage` squad fan-out.
const SIBLING_FANOUT_DIST_M: f32 = 3.5;

/// Duration (ms) spent crouched behind corner cover before peeking out to fire.
pub(crate) const CORNER_HIDE_DURATION_MS: u32 = 1_800;
/// Duration (ms) spent peeking out from corner cover before ducking back.
pub(crate) const CORNER_PEEK_DURATION_MS: u32 = 1_400;
/// Duration (ms) spent scanning at last-known search point before returning to idle.
const SEARCH_SCAN_TIMEOUT_MS: u32 = 6_000;

/// Movement speeds (m/s) for tactical locomotion states.
const HOSTILE_WALK_SPEED_MPS: f32 = 3.2;
const HOSTILE_RUN_SPEED_MPS: f32 = 4.4;
const HOSTILE_DODGE_SPEED_MPS: f32 = 3.6;
const HOSTILE_FANOUT_SPEED_MPS: f32 = 1.8;

/// Deterministic PRNG seed for native AI combat rolls.
const NATIVE_AI_PRNG_SEED: u32 = 0x51a7_1930;

// ---------------------------------------------------------------------------
// Vector / Math Conversion Helpers
// ---------------------------------------------------------------------------

#[inline]
fn is_finite_arr3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline]
fn to_way_vec3(p: [f32; 3]) -> ai_sensors_wayfind::Vec3 {
    ai_sensors_wayfind::Vec3::new(p[0], p[1], p[2])
}

#[inline]
fn from_way_vec3(v: ai_sensors_wayfind::Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

#[inline]
fn to_combat_vec3(p: [f32; 3]) -> ai_entity_combat::Vec3 {
    ai_entity_combat::Vec3::new(p[0], p[1], p[2])
}

#[inline]
fn to_action_vec3(p: [f32; 3]) -> ai_action_combat::Vec3 {
    ai_action_combat::Vec3::new(p[0], p[1], p[2])
}

#[inline]
fn to_action_fire_area(a: ai_entity_combat::AiFireArea) -> ai_action_combat::AiFireArea {
    ai_action_combat::AiFireArea {
        pos: ai_action_combat::Vec3::new(a.pos.x, a.pos.y, a.pos.z),
        dir: ai_action_combat::Vec3::new(a.dir.x, a.dir.y, a.dir.z),
        range: a.range,
        cos_near: a.cos_near,
        cos_far: a.cos_far,
        cos_dot: a.cos_dot,
    }
}

#[inline]
fn to_way_blocked_con(c: ai_entity_combat::BlockedCon) -> BlockedCon {
    BlockedCon {
        node: c.node,
        blocked_node: c.blocked_node,
        conn: c.conn,
        time: c.time,
    }
}

#[inline]
fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    let sq = dx * dx + dy * dy + dz * dz;
    if sq.is_finite() && sq > 0.0 {
        sq.sqrt()
    } else {
        0.0
    }
}

#[inline]
fn dist_xz(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = (a[0] - b[0]).hypot(a[2] - b[2]);
    if d.is_finite() {
        d
    } else {
        0.0
    }
}

#[inline]
fn yaw_toward(from: [f32; 3], to: [f32; 3]) -> f32 {
    let dx = to[0] - from[0];
    let dz = to[2] - from[2];
    if !dx.is_finite() || !dz.is_finite() || dx * dx + dz * dz < 1e-8 {
        0.0
    } else {
        dx.atan2(dz)
    }
}

#[inline]
fn wrap_yaw(mut yaw: f32) -> f32 {
    if !yaw.is_finite() {
        return 0.0;
    }
    while yaw > PI {
        yaw -= std::f32::consts::TAU;
    }
    while yaw <= -PI {
        yaw += std::f32::consts::TAU;
    }
    yaw
}

#[inline]
fn read_le_f32(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
fn read_le_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[inline]
fn read_le_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

// ---------------------------------------------------------------------------
// 1. SessionAiNavCache
// ---------------------------------------------------------------------------

/// Lazy per-mission navigation cache projecting `SessionNavigation::web_path()`
/// (`WebPathView`) and `AiManager::segments` (`game_ai_segments::CheckSegClusters`)
/// into `lhr_decomp_parity::ai_sensors_wayfind` query structures.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SessionAiNavCache {
    web_path: Option<WebPath>,
    clusters: CheckSegClusters,
    initialized: bool,
    cached_web_nodes: u32,
    cached_segment_count: u32,
    applied_blocked_nodes: BTreeSet<u16>,
}

impl SessionAiNavCache {
    /// Creates an empty, uninitialized navigation cache.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Constructs a cache directly from pre-built `WebPath` and `CheckSegClusters`
    /// (primarily for deterministic unit tests and synthetic arenas).
    #[allow(dead_code)]
    pub(crate) fn from_parts(web_path: Option<WebPath>, clusters: CheckSegClusters) -> Self {
        let cached_web_nodes = web_path.as_ref().map_or(0, |w| w.nodes.len() as u32);
        let cached_segment_count = clusters.segments.len() as u32;
        Self {
            web_path,
            clusters,
            initialized: true,
            cached_web_nodes,
            cached_segment_count,
            applied_blocked_nodes: BTreeSet::new(),
        }
    }

    /// Lazily builds the cache once per mission (or refreshes if navigation/segment
    /// counts changed after a load). Zero-cost O(1) check on steady-state ticks.
    pub(crate) fn ensure_initialized(
        &mut self,
        web_view: Option<WebPathView<'_>>,
        segments: &game_ai_segments::CheckSegClusters,
    ) {
        let web_nodes = web_view.as_ref().map_or(0, WebPathView::node_count);
        let seg_count = segments.num_segments();
        if self.initialized
            && self.cached_web_nodes == web_nodes
            && self.cached_segment_count == seg_count
        {
            return;
        }
        self.rebuild(web_view, segments);
    }

    /// Unconditionally rebuilds the projected `WebPath` and decoded `CheckSegClusters`.
    pub(crate) fn rebuild(
        &mut self,
        web_view: Option<WebPathView<'_>>,
        segments: &game_ai_segments::CheckSegClusters,
    ) {
        self.cached_web_nodes = web_view.as_ref().map_or(0, WebPathView::node_count);
        self.cached_segment_count = segments.num_segments();
        self.web_path = web_view
            .filter(|view| view.node_count() > 0)
            .map(|view| Self::project_web_path(&view));
        self.clusters = Self::decode_check_seg_clusters(segments);
        self.applied_blocked_nodes.clear();
        self.initialized = true;
    }

    /// Synchronizes script-blocked checkpoint node IDs (`ENTITY_BLOCK_CHECKPOINT`,
    /// opcode `0x1030`) onto the cached `WebPath` by setting `WEBF_BLOCKED` on
    /// every node whose `id` appears in `blocked_web_nodes`.
    ///
    /// Steady-state ticks where the blocked set has not changed return in O(1).
    pub(crate) fn apply_blocked_web_nodes(&mut self, blocked_web_nodes: &BTreeSet<u16>) {
        if self.applied_blocked_nodes == *blocked_web_nodes {
            return;
        }
        if let Some(web) = self.web_path.as_mut() {
            for node in &mut web.nodes {
                if blocked_web_nodes.contains(&node.id) {
                    node.flags |= ai_sensors_wayfind::WEBF_BLOCKED;
                }
            }
        }
        self.applied_blocked_nodes = blocked_web_nodes.clone();
    }

    /// Projects a live `WebPathView` (`check.bin`) into an `ai_sensors_wayfind::WebPath`,
    /// preserving exact node index order (and thus `check.bin`'s X-sort order for
    /// O(log N) `get_near_node` binary search).
    pub(crate) fn project_web_path(view: &WebPathView<'_>) -> WebPath {
        let count = (view.node_count() as usize).min(usize::from(ai_sensors_wayfind::WEB_NONE));
        let mut nodes = Vec::with_capacity(count);
        let mut raw_positions = Vec::with_capacity(count);

        for idx in 0..count {
            let Some(node_view) = view.node(idx) else {
                nodes.push(WebNode {
                    flags: ai_sensors_wayfind::WEBF_BLOCKED,
                    ..WebNode::default()
                });
                raw_positions.push([0.0; 3]);
                continue;
            };
            let pos = node_view.pos();
            let valid_pos = is_finite_arr3(pos);
            let safe_pos = if valid_pos { pos } else { [0.0; 3] };
            let raw = node_view.raw_bytes();
            let width = if raw.len() >= 0x14 {
                read_le_u32(raw, 0x10)
            } else {
                50
            };
            let packed_desc = if raw.len() >= 0x18 {
                read_le_u32(raw, 0x14)
            } else {
                0
            };
            let mut flags = node_view.flags();
            if !valid_pos {
                flags |= ai_sensors_wayfind::WEBF_BLOCKED;
            }
            raw_positions.push(safe_pos);
            nodes.push(WebNode {
                pos: to_way_vec3(safe_pos),
                flags,
                id: node_view.id(),
                width,
                packed_desc,
                conns: Vec::with_capacity(usize::from(node_view.connection_count())),
            });
        }

        for idx in 0..count {
            let Some(node_view) = view.node(idx) else {
                continue;
            };
            let from_pos = raw_positions[idx];
            let conn_count = usize::from(node_view.connection_count());
            for ci in 0..conn_count {
                let Some(conn) = node_view.connection(ci) else {
                    continue;
                };
                let target_idx = usize::from(conn.node_index);
                if target_idx >= count || target_idx == idx {
                    continue;
                }
                let raw_dist = conn.distance();
                let distance = if raw_dist.is_finite() && raw_dist >= 0.0 {
                    raw_dist
                } else {
                    dist3(from_pos, raw_positions[target_idx])
                };
                nodes[idx].conns.push(WebConnection {
                    node: conn.node_index,
                    flags: conn.flags(),
                    distance,
                });
            }
        }

        WebPath { nodes }
    }

    /// Decodes a `0x38`-byte `AiSegCorner` disk record (`0x00..0x0c` `pos`,
    /// `0x0c..0x1c` `edges`, `0x1c..0x24` `across`, `0x24..0x28` `radius`,
    /// `0x28..0x2c` `angle`, `0x2c..0x30` `flags`), rejecting any record with
    /// non-finite floats or `radius < 0.0`.
    pub(crate) fn decode_corner_record(id: u32, record: &[u8; 0x38]) -> Option<AiSegCorner> {
        let px = read_le_f32(record, 0x00);
        let py = read_le_f32(record, 0x04);
        let pz = read_le_f32(record, 0x08);
        let e0x = read_le_f32(record, 0x0c);
        let e0y = read_le_f32(record, 0x10);
        let e1x = read_le_f32(record, 0x14);
        let e1y = read_le_f32(record, 0x18);
        let ax = read_le_f32(record, 0x1c);
        let ay = read_le_f32(record, 0x20);
        let radius = read_le_f32(record, 0x24);
        let angle = read_le_f32(record, 0x28);
        let flags = read_le_i32(record, 0x2c);

        let all_finite = px.is_finite()
            && py.is_finite()
            && pz.is_finite()
            && e0x.is_finite()
            && e0y.is_finite()
            && e1x.is_finite()
            && e1y.is_finite()
            && ax.is_finite()
            && ay.is_finite()
            && radius.is_finite()
            && angle.is_finite();
        if !all_finite || radius < 0.0 {
            return None;
        }

        Some(AiSegCorner {
            id,
            pos: ai_sensors_wayfind::Vec3::new(px, py, pz),
            edges: [
                ai_sensors_wayfind::Vec2::new(e0x, e0y),
                ai_sensors_wayfind::Vec2::new(e1x, e1y),
            ],
            across: ai_sensors_wayfind::Vec2::new(ax, ay),
            radius,
            angle,
            flags,
            use_time: 0,
            user: None,
        })
    }

    /// Decodes all valid `CheckSegSpecial::Corner` records from `game_ai_segments::CheckSegClusters`
    /// into `ai_sensors_wayfind::CheckSegClusters`.
    pub(crate) fn decode_check_seg_clusters(
        src: &game_ai_segments::CheckSegClusters,
    ) -> CheckSegClusters {
        let mut segments = Vec::new();
        let mut next_corner_id = 1u32;

        for cluster in src.clusters() {
            for seg in cluster.segments().iter().flatten() {
                if seg.flags() == 0 {
                    continue;
                }
                let mut specials = Vec::new();
                let mut max_radius = 0.0_f32;
                for special in seg.specials() {
                    if let game_ai_segments::CheckSegSpecial::Corner(raw_corner) = special {
                        if let Some(decoded) =
                            Self::decode_corner_record(next_corner_id, raw_corner.bytes())
                        {
                            next_corner_id = next_corner_id.saturating_add(1);
                            max_radius = max_radius.max(decoded.radius);
                            specials.push(CheckSegSpecial::Corner(decoded));
                        }
                    }
                }
                if specials.is_empty() {
                    continue;
                }
                let pos = seg
                    .position_bits()
                    .map(|bits| {
                        let p = [
                            f32::from_bits(bits[0]),
                            f32::from_bits(bits[1]),
                            f32::from_bits(bits[2]),
                        ];
                        if is_finite_arr3(p) {
                            to_way_vec3(p)
                        } else {
                            ai_sensors_wayfind::Vec3::default()
                        }
                    })
                    .unwrap_or_default();
                segments.push(CheckSegment {
                    pos,
                    indexes: seg.indices().to_vec(),
                    flags: seg.flags(),
                    radius: max_radius,
                    specials,
                });
            }
        }

        CheckSegClusters { segments }
    }

    /// Returns `true` when a non-empty walking `WebPath` is cached.
    pub(crate) fn has_web_path(&self) -> bool {
        self.web_path.as_ref().is_some_and(|w| !w.nodes.is_empty())
    }

    /// Returns a shared reference to the projected `WebPath`, if present.
    #[allow(dead_code)]
    pub(crate) fn web_path(&self) -> Option<&WebPath> {
        self.web_path.as_ref()
    }

    /// Returns a shared reference to the decoded corner `CheckSegClusters`.
    #[allow(dead_code)]
    pub(crate) fn clusters(&self) -> &CheckSegClusters {
        &self.clusters
    }

    /// Total number of validated corner cover records cached for this mission.
    pub(crate) fn corner_count(&self) -> usize {
        self.clusters
            .segments
            .iter()
            .map(|seg| {
                seg.specials
                    .iter()
                    .filter(|sp| matches!(sp, CheckSegSpecial::Corner(_)))
                    .count()
            })
            .sum()
    }

    /// Computes a shortest smoothed waypoint path from `from` to `to` over the
    /// cached `WebPath` (reusable by `pursuit.rs` dismounted patrol officers and
    /// tactical search/flank jobs).
    pub(crate) fn query_shortest_waypoints(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
        world: &dyn WayfindWorld,
    ) -> Option<Vec<[f32; 3]>> {
        if !is_finite_arr3(from) || !is_finite_arr3(to) {
            return None;
        }
        let web = self.web_path.as_mut()?;
        if web.nodes.is_empty() {
            return None;
        }
        let mut wayfind = AiWayfind::new();
        let from_v = to_way_vec3(from);
        let to_v = to_way_vec3(to);
        let found = wayfind.find_way_shortest(
            from_v,
            to_v,
            WayfindOptions {
                mode: NATIVE_AI_WEB_MODE,
                use_blocked: false,
            },
            web,
            world,
        ) || wayfind.find_way_shortest(
            from_v,
            to_v,
            WayfindOptions {
                mode: NATIVE_AI_PASSAGE_WEB_MODE,
                use_blocked: false,
            },
            web,
            world,
        );
        if !found {
            return None;
        }
        let (waypoints, _) = extract_wayfind_path(&mut wayfind, web, Some(to));
        (!waypoints.is_empty()).then_some(waypoints)
    }

    /// Releases all pure-Rust cached navigation memory (zero `MissionOwnedCounts` leaks).
    pub(crate) fn clear(&mut self) {
        self.web_path = None;
        self.clusters.segments.clear();
        self.initialized = false;
        self.cached_web_nodes = 0;
        self.cached_segment_count = 0;
        self.applied_blocked_nodes.clear();
    }
}

/// Extracts smoothed 3D waypoints (and parallel web node IDs) from a completed `AiWayfind` query.
fn extract_wayfind_path(
    wayfind: &mut AiWayfind,
    web: &WebPath,
    fallback_end: Option<[f32; 3]>,
) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut points = Vec::new();
    let mut node_ids = Vec::new();

    if let Some(ai_path) = wayfind.get_optimal_path(web) {
        for pnode in ai_path.nodes {
            let p = from_way_vec3(pnode.pos);
            if !is_finite_arr3(p) {
                continue;
            }
            if points
                .last()
                .is_some_and(|prev: &[f32; 3]| dist_xz(*prev, p) < 0.05)
            {
                continue;
            }
            points.push(p);
            node_ids.push(if pnode.web_node >= 0 {
                pnode.web_node as u32
            } else {
                ai_sensors_wayfind::WAYFIND_NODE_NONE
            });
        }
    } else {
        for &node_id in &wayfind.path_nodes {
            if let Some(node) = web.nodes.get(node_id as usize) {
                let p = from_way_vec3(node.pos);
                if is_finite_arr3(p) {
                    points.push(p);
                    node_ids.push(node_id);
                }
            }
        }
    }

    if let Some(end_pos) = fallback_end.filter(|p| is_finite_arr3(*p)) {
        if points
            .last()
            .is_none_or(|prev| dist_xz(*prev, end_pos) > 0.25)
        {
            points.push(end_pos);
            node_ids.push(ai_sensors_wayfind::WAYFIND_NODE_NONE);
        }
    }

    (points, node_ids)
}

// ---------------------------------------------------------------------------
// 2. Per-Tick Borrowed World Adapters (Zero Heap Churn)
// ---------------------------------------------------------------------------

/// Borrowed `ai_sensors_wayfind::WayfindWorld` adapter routing `test_line_v` /
/// `test_line_h` with `COLF2_SEE_THROUGH` through `GameCollision::test_line_v`
/// via `raycast_static_fraction_in_collision`.
pub(crate) struct SessionWayfindWorld<'a> {
    collision: &'a GameCollision,
    game_time_ms: u32,
    rng_state: u32,
}

impl<'a> SessionWayfindWorld<'a> {
    pub(crate) fn new(collision: &'a GameCollision, game_time_ms: u32, rng_seed: u32) -> Self {
        let seed = rng_seed ^ game_time_ms.wrapping_mul(0x9e37_79b9);
        Self {
            collision,
            game_time_ms,
            rng_state: if seed == 0 { NATIVE_AI_PRNG_SEED } else { seed },
        }
    }

    fn test_segment_blocked(
        &self,
        from: ai_sensors_wayfind::Vec3,
        dir: ai_sensors_wayfind::Vec3,
        flags2: u32,
    ) -> bool {
        if !from.is_finite() || !dir.is_finite() {
            return true;
        }
        if dir.square() < 1e-6 {
            return false;
        }
        let start = [from.x, from.y, from.z];
        let end = [from.x + dir.x, from.y + dir.y, from.z + dir.z];
        raycast_static_fraction_in_collision(self.collision, start, end, COLF2_SEE_THROUGH | flags2)
            .is_some_and(|f| f < 0.99)
    }
}

impl WayfindWorld for SessionWayfindWorld<'_> {
    fn game_time(&self) -> u32 {
        self.game_time_ms
    }

    fn test_line_v(
        &self,
        from: ai_sensors_wayfind::Vec3,
        dir: ai_sensors_wayfind::Vec3,
        _flags: u32,
        flags2: u32,
    ) -> bool {
        self.test_segment_blocked(from, dir, flags2)
    }

    fn test_line_h(
        &self,
        from: ai_sensors_wayfind::Vec3,
        dir: ai_sensors_wayfind::Vec3,
        _flags: u32,
        flags2: u32,
    ) -> bool {
        self.test_segment_blocked(from, dir, flags2)
    }

    fn next_rnd(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((self.rng_state >> 8) as f32) * (1.0 / 16_777_216.0)
    }
}

/// Captured entity sensory event emitted by `AiSensors` during a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CapturedSensorEvent {
    pub(crate) owner: Option<ai_sensors_wayfind::ActorId>,
    pub(crate) actor: Option<ai_sensors_wayfind::ActorId>,
    pub(crate) event_id: u32,
}

/// Borrowed `ai_sensors_wayfind::SensorEnv` adapter exposing Tommy's world pose,
/// the 4-slot `AiBlob` scent trail ring buffer, owner sight/hearing, and capturing
/// `ENTITY_EVENT_SEE` / `LOST_SIGHT` / `HEAR_SHOT` / `HEAR_STEP` with zero heap churn.
pub(crate) struct SessionSensorEnv<'a> {
    game_time_ms: u32,
    player_actor_id: ai_sensors_wayfind::ActorId,
    player_pos: ai_sensors_wayfind::Vec3,
    player_dir: ai_sensors_wayfind::Vec3,
    player_blob_trail: &'a [([f32; 3], u32)],
    owner_sight: f32,
    owner_hearing: f32,
    owner_script_flags: u32,
    events: [CapturedSensorEvent; 8],
    event_len: usize,
}

impl<'a> SessionSensorEnv<'a> {
    pub(crate) fn new(
        game_time_ms: u32,
        player_pos: [f32; 3],
        player_yaw: f32,
        player_blob_trail: &'a [([f32; 3], u32)],
        owner_sight: f32,
        owner_hearing: f32,
    ) -> Self {
        let (sy, cy) = if player_yaw.is_finite() {
            player_yaw.sin_cos()
        } else {
            (0.0, 1.0)
        };
        Self {
            game_time_ms,
            player_actor_id: NATIVE_AI_PLAYER_ACTOR_ID,
            player_pos: to_way_vec3(player_pos),
            player_dir: ai_sensors_wayfind::Vec3::new(sy, 0.0, cy),
            player_blob_trail,
            owner_sight,
            owner_hearing,
            owner_script_flags: 0,
            events: [CapturedSensorEvent::default(); 8],
            event_len: 0,
        }
    }

    /// Returns all sensory events captured during this hostile's sensor update.
    pub(crate) fn captured_events(&self) -> &[CapturedSensorEvent] {
        &self.events[..self.event_len]
    }

    /// Returns `true` if `event_id` (e.g. `ENTITY_EVENT_SEE`, `ENTITY_EVENT_LOST_SIGHT`,
    /// `ENTITY_EVENT_HEAR_SHOT`, `ENTITY_EVENT_HEAR_STEP`) was emitted.
    #[allow(dead_code)]
    pub(crate) fn saw_event(&self, event_id: u32) -> bool {
        self.captured_events()
            .iter()
            .any(|ev| ev.event_id == event_id)
    }
}

impl SensorEnv for SessionSensorEnv<'_> {
    fn game_time(&self) -> u32 {
        self.game_time_ms
    }

    fn owner_sight(&self, _owner: Option<ai_sensors_wayfind::ActorId>) -> f32 {
        self.owner_sight
    }

    fn owner_hearing(&self, _owner: Option<ai_sensors_wayfind::ActorId>) -> f32 {
        self.owner_hearing
    }

    fn owner_script_flags(&self, _owner: Option<ai_sensors_wayfind::ActorId>) -> u32 {
        self.owner_script_flags
    }

    fn actor_type(&self, act: ai_sensors_wayfind::ActorId) -> u32 {
        if act == self.player_actor_id {
            ai_sensors_wayfind::ACTOR_PLAYER
        } else {
            ai_sensors_wayfind::ACTOR_ENTITY
        }
    }

    fn actor_world_pos(&self, act: ai_sensors_wayfind::ActorId) -> ai_sensors_wayfind::Vec3 {
        if act == self.player_actor_id {
            self.player_pos
        } else {
            ai_sensors_wayfind::Vec3::default()
        }
    }

    fn actor_world_dir(&self, act: ai_sensors_wayfind::ActorId) -> ai_sensors_wayfind::Vec3 {
        if act == self.player_actor_id {
            self.player_dir
        } else {
            ai_sensors_wayfind::Vec3::new(0.0, 0.0, 1.0)
        }
    }

    fn actor_latest_blob(&self, act: ai_sensors_wayfind::ActorId) -> Option<AiBlob> {
        if act != self.player_actor_id {
            return None;
        }
        let (pos, time) = self
            .player_blob_trail
            .last()
            .copied()
            .unwrap_or((from_way_vec3(self.player_pos), self.game_time_ms));
        Some(AiBlob {
            pos: to_way_vec3(pos),
            dir: self.player_dir,
            time,
            flags: 0,
            actor: Some(act),
        })
    }

    fn emit_owner_event(
        &mut self,
        owner: Option<ai_sensors_wayfind::ActorId>,
        act: Option<ai_sensors_wayfind::ActorId>,
        event_id: u32,
    ) {
        if self.event_len < self.events.len() {
            self.events[self.event_len] = CapturedSensorEvent {
                owner,
                actor: act,
                event_id,
            };
            self.event_len += 1;
        }
    }
}

/// Borrowed `ai_entity_combat::CrossFireWorld` adapter exposing Tommy's
/// `PlayerFireView` and sibling hostiles' `EntityFireView`s with zero heap churn.
pub(crate) struct SessionCrossFireWorld<'a> {
    player: PlayerFireView,
    shooters: &'a [HostileCombatant],
    player_target_pos: ai_entity_combat::Vec3,
    game_time_ms: u32,
}

impl<'a> SessionCrossFireWorld<'a> {
    pub(crate) fn new(
        player: PlayerFireView,
        shooters: &'a [HostileCombatant],
        player_target_pos: [f32; 3],
        game_time_ms: u32,
    ) -> Self {
        Self {
            player,
            shooters,
            player_target_pos: to_combat_vec3(player_target_pos),
            game_time_ms,
        }
    }
}

impl CrossFireWorld for SessionCrossFireWorld<'_> {
    fn inspect_actor(&self, actor_id: ai_entity_combat::ActorId) -> Option<CrossFireActor> {
        if actor_id == self.player.actor_id {
            return Some(CrossFireActor::Player(self.player));
        }
        let shooter = self
            .shooters
            .iter()
            .find(|s| s.id == actor_id && s.health > 0)?;
        let actively_firing = shooter.alerted && shooter.shots_fired > 0;
        Some(CrossFireActor::Entity(EntityFireView {
            actor_id: shooter.id,
            world_pos: to_combat_vec3(shooter.pos),
            target_world_pos: actively_firing.then_some(self.player_target_pos),
            weapon_max_range: HOSTILE_ACQUISITION_RANGE_M,
            weapon_rozptyl: 15.0,
            strike_time: if actively_firing {
                self.game_time_ms
            } else {
                0
            },
            is_aimed: actively_firing,
        }))
    }
}

// ---------------------------------------------------------------------------
// 3. NativeHostileBrain & NativeAiState
// ---------------------------------------------------------------------------

/// Active tactical job selected by the 6-priority native AI director.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NativeTacticalJob {
    #[default]
    Idle,
    /// Priority 1: `AIACTION_RUNAWAYDIST` — low-HP / unarmed retreat via `find_way_runaway_v1`.
    RunawayDist,
    /// Priority 2: `AIACTION_STRAFEBEWARE` — 800 ms crossfire dodge.
    StrafeBeware,
    /// Priority 3: `AIACTION_CORNERFIGHT` — corner cover via `find_way_corner_near` + crouch/peek.
    CornerFight,
    /// Priority 4: `AIACTION_BARRICADEFIGHT` / `AIACTION_CROUCHFIGHT` + `AiSpaceCoverage` fan-out.
    BarricadeCrouchFight,
    /// Priority 5: `AIACTION_NORMALFIGHT` — advance/flank via `find_way_forward_v2`.
    NormalFight,
    /// Priority 6: `AIACTION_SEARCH` — investigate last-known / sniffed / heard position.
    Search,
}

/// Per-hostile native AI brain pairing `AiSensors`, `AiWayfind`, `AiEntityCombat`,
/// `AiActionCombatManager`, and `AiSpaceCoverage`.
#[derive(Clone, Debug)]
pub(crate) struct NativeHostileBrain {
    pub(crate) hostile_id: u32,
    pub(crate) sensors: AiSensors,
    pub(crate) wayfind: AiWayfind,
    pub(crate) combat: AiEntityCombat,
    pub(crate) action_combat: AiActionCombatManager,
    pub(crate) space_coverage: AiSpaceCoverage,
    pub(crate) active_job: NativeTacticalJob,
    pub(crate) facing_yaw: f32,
    pub(crate) max_health: i32,
    pub(crate) armed: bool,
    pub(crate) active_path: Vec<[f32; 3]>,
    pub(crate) active_path_nodes: Vec<u32>,
    pub(crate) path_cursor: usize,
    pub(crate) repath_cooldown_ms: u32,
    pub(crate) stuck_elapsed_ms: u32,
    pub(crate) stuck_anchor_pos: [f32; 3],
    pub(crate) strafe_dodge_remaining_ms: u32,
    pub(crate) strafe_dodge_dir_xz: [f32; 2],
    pub(crate) active_corner: Option<AiCornerHideInfo>,
    pub(crate) corner_peek_timer_ms: u32,
    pub(crate) corner_peeking: bool,
    pub(crate) last_known_target_pos: Option<[f32; 3]>,
    pub(crate) last_known_target_ms: u32,
    pub(crate) search_scan_elapsed_ms: u32,
    pub(crate) has_visual_los: bool,
    pub(crate) heard_alert_until_ms: u32,
    pub(crate) last_sensor_events: Vec<CapturedSensorEvent>,
    pub(crate) script_guarded_last_tick: bool,
}

impl PartialEq for NativeHostileBrain {
    fn eq(&self, other: &Self) -> bool {
        self.hostile_id == other.hostile_id
            && self.sensors == other.sensors
            && self.wayfind == other.wayfind
            && self.combat == other.combat
            && self.action_combat.last_uid() == other.action_combat.last_uid()
            && self.action_combat.jobs() == other.action_combat.jobs()
            && self.action_combat.idles() == other.action_combat.idles()
            && self.action_combat.modifiers() == other.action_combat.modifiers()
            && self.space_coverage == other.space_coverage
            && self.active_job == other.active_job
            && self.facing_yaw == other.facing_yaw
            && self.max_health == other.max_health
            && self.armed == other.armed
            && self.active_path == other.active_path
            && self.active_path_nodes == other.active_path_nodes
            && self.path_cursor == other.path_cursor
            && self.repath_cooldown_ms == other.repath_cooldown_ms
            && self.stuck_elapsed_ms == other.stuck_elapsed_ms
            && self.stuck_anchor_pos == other.stuck_anchor_pos
            && self.strafe_dodge_remaining_ms == other.strafe_dodge_remaining_ms
            && self.strafe_dodge_dir_xz == other.strafe_dodge_dir_xz
            && self.active_corner == other.active_corner
            && self.corner_peek_timer_ms == other.corner_peek_timer_ms
            && self.corner_peeking == other.corner_peeking
            && self.last_known_target_pos == other.last_known_target_pos
            && self.last_known_target_ms == other.last_known_target_ms
            && self.search_scan_elapsed_ms == other.search_scan_elapsed_ms
            && self.has_visual_los == other.has_visual_los
            && self.heard_alert_until_ms == other.heard_alert_until_ms
            && self.last_sensor_events == other.last_sensor_events
            && self.script_guarded_last_tick == other.script_guarded_last_tick
    }
}

impl NativeHostileBrain {
    pub(crate) fn new(shooter: &HostileCombatant, facing_yaw: f32) -> Self {
        let mut sensors = AiSensors::new();
        sensors.init(Some(shooter.id));

        let mut combat = AiEntityCombat::new(shooter.id);
        combat.world_pos = to_combat_vec3(shooter.pos);
        combat.alive = shooter.health > 0;
        combat.action_state = ai_entity_combat::HUMAN_ACTION_STAND;
        combat.base_sight = DEFAULT_OWNER_SIGHT;
        combat.weapon_max_range = HOSTILE_ACQUISITION_RANGE_M;
        combat.weapon_rozptyl = 15.0;
        combat.weapon_armed = shooter.weapon_damage > 0;

        Self {
            hostile_id: shooter.id,
            sensors,
            wayfind: AiWayfind::new(),
            combat,
            action_combat: AiActionCombatManager::new(),
            space_coverage: AiSpaceCoverage::default(),
            active_job: NativeTacticalJob::Idle,
            facing_yaw: wrap_yaw(facing_yaw),
            max_health: shooter.health.max(1),
            armed: shooter.weapon_damage > 0,
            active_path: Vec::new(),
            active_path_nodes: Vec::new(),
            path_cursor: 0,
            repath_cooldown_ms: 0,
            stuck_elapsed_ms: 0,
            stuck_anchor_pos: shooter.pos,
            strafe_dodge_remaining_ms: 0,
            strafe_dodge_dir_xz: [1.0, 0.0],
            active_corner: None,
            corner_peek_timer_ms: 0,
            corner_peeking: false,
            last_known_target_pos: None,
            last_known_target_ms: 0,
            search_scan_elapsed_ms: 0,
            has_visual_los: false,
            heard_alert_until_ms: 0,
            last_sensor_events: Vec::new(),
            script_guarded_last_tick: false,
        }
    }

    fn clear_active_path(&mut self) {
        self.active_path.clear();
        self.active_path_nodes.clear();
        self.path_cursor = 0;
        self.stuck_elapsed_ms = 0;
    }

    fn sync_blocked_cons_to_wayfind(&mut self, now_ms: u32) {
        self.combat.blocked_cons.retain(|bc| bc.time >= now_ms);
        if self.combat.blocked_cons.is_empty() {
            self.wayfind.clear_blocked_cons();
        } else {
            let cons: Vec<BlockedCon> = self
                .combat
                .blocked_cons
                .iter()
                .copied()
                .map(to_way_blocked_con)
                .collect();
            self.wayfind.set_blocked_cons(cons);
        }
    }

    fn ensure_log_entry(
        &mut self,
        actor_id: u32,
        relation: u32,
        now_ms: u32,
        armed_time: u32,
        shot_time: u32,
    ) {
        let contact_t = now_ms.max(1);
        if let Some(idx) = self.combat.logs.get_log_index(actor_id) {
            let log = &mut self.combat.logs.logs[idx];
            log.relation = relation;
            if log.contact_time == 0 {
                log.contact_time = contact_t;
            }
            if armed_time > log.armed_time {
                log.armed_time = armed_time;
            }
            if shot_time > log.shot_time {
                log.shot_time = shot_time;
            }
        } else {
            self.combat.logs.logs.push(AiCharacterLog {
                character: Some(actor_id),
                relation,
                contact_time: contact_t,
                armed_time,
                shot_time,
                ..AiCharacterLog::default()
            });
        }
    }
}

/// Per-frame player & mission context passed into [`NativeAiState::step_hostiles_native_ai`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NativeAiTickInput {
    pub(crate) dt_ms: u32,
    pub(crate) now_ms: u32,
    pub(crate) player_pos: [f32; 3],
    pub(crate) player_yaw: f32,
    pub(crate) player_crouching: bool,
    pub(crate) player_aiming: bool,
    pub(crate) player_weapon_range_m: f32,
    pub(crate) player_weapon_spread: f32,
    pub(crate) player_alive: bool,
    pub(crate) cutscene_active: bool,
}

impl Default for NativeAiTickInput {
    fn default() -> Self {
        Self {
            dt_ms: 16,
            now_ms: 0,
            player_pos: [0.0; 3],
            player_yaw: 0.0,
            player_crouching: false,
            player_aiming: false,
            player_weapon_range_m: 45.0,
            player_weapon_spread: 0.0,
            player_alive: true,
            cutscene_active: false,
        }
    }
}

/// Compact session-level native AI director state designed to live as a single field
/// on `GameplaySessionState`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NativeAiState {
    pub(crate) nav_cache: SessionAiNavCache,
    pub(crate) brains: BTreeMap<u32, NativeHostileBrain>,
    pub(crate) player_blob_trail: Vec<([f32; 3], u32)>,
    pub(crate) pending_gunshot_events: Vec<([f32; 3], u32)>,
    pub(crate) pending_footstep_pos: Option<([f32; 3], u32)>,
    pub(crate) tick_counter: u32,
    last_blob_sample_ms: u32,
    player_last_shot_ms: u32,
    prng: u32,
}

impl Default for NativeAiState {
    fn default() -> Self {
        Self {
            nav_cache: SessionAiNavCache::new(),
            brains: BTreeMap::new(),
            player_blob_trail: Vec::with_capacity(PLAYER_BLOB_TRAIL_SLOTS),
            pending_gunshot_events: Vec::new(),
            pending_footstep_pos: None,
            tick_counter: 0,
            last_blob_sample_ms: 0,
            player_last_shot_ms: 0,
            prng: NATIVE_AI_PRNG_SEED,
        }
    }
}

impl NativeAiState {
    /// Creates a fresh, empty `NativeAiState`.
    #[allow(dead_code)]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Clears all per-hostile tactical brains, sound queues, and scent trail
    /// state while preserving the static `nav_cache` (used across in-place save
    /// restores, race grid installs, and hostile re-registrations).
    pub(crate) fn reset_dynamic_state(&mut self) {
        self.brains.clear();
        self.player_blob_trail.clear();
        self.pending_gunshot_events.clear();
        self.pending_footstep_pos = None;
        self.tick_counter = 0;
        self.last_blob_sample_ms = 0;
        self.player_last_shot_ms = 0;
        self.prng = NATIVE_AI_PRNG_SEED;
    }

    /// Clears all cached navigation graphs, per-hostile brains, sound queues, and
    /// scent trail state cleanly (zero `MissionOwnedCounts` leaks).
    pub(crate) fn clear(&mut self) {
        self.nav_cache.clear();
        self.reset_dynamic_state();
    }

    /// Queues a player gunshot event (`ARENA_SOUND_SHOT`) to broadcast to hostiles
    /// within [`GUNSHOT_HEAR_RANGE_M`] (`45 m`) on the next AI tick.
    pub(crate) fn record_player_gunshot(&mut self, pos: [f32; 3], now_ms: u32) {
        if !is_finite_arr3(pos) {
            return;
        }
        if self.pending_gunshot_events.len() >= MAX_PENDING_GUNSHOTS {
            self.pending_gunshot_events.remove(0);
        }
        self.pending_gunshot_events.push((pos, now_ms));
        self.player_last_shot_ms = now_ms;
    }

    /// Queues a player sprint footstep (`ARENA_SOUND_STEP`) to broadcast to hostiles
    /// within [`FOOTSTEP_HEAR_RANGE_M`] (`10 m`) on the next AI tick.
    pub(crate) fn record_player_sprint_step(&mut self, pos: [f32; 3], now_ms: u32) {
        if !is_finite_arr3(pos) {
            return;
        }
        self.pending_footstep_pos = Some((pos, now_ms));
    }

    /// Convenience helper to pre-seed or adjust a hostile brain's initial facing yaw.
    #[allow(dead_code)]
    pub(crate) fn set_brain_facing(&mut self, shooter: &HostileCombatant, facing_yaw: f32) {
        let brain = self
            .brains
            .entry(shooter.id)
            .or_insert_with(|| NativeHostileBrain::new(shooter, facing_yaw));
        brain.facing_yaw = wrap_yaw(facing_yaw);
    }

    fn next_u32(&mut self) -> u32 {
        self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.prng
    }

    fn next_unit_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    fn next_cadence_ms(&mut self) -> u32 {
        let span = HOSTILE_FIRE_CADENCE_MAX_MS - HOSTILE_FIRE_CADENCE_MIN_MS + 1;
        HOSTILE_FIRE_CADENCE_MIN_MS + (self.next_u32() % span)
    }

    fn update_player_blob_trail(&mut self, player_pos: [f32; 3], now_ms: u32) {
        if !is_finite_arr3(player_pos) {
            return;
        }
        if self.player_blob_trail.is_empty()
            || now_ms.wrapping_sub(self.last_blob_sample_ms) >= PLAYER_BLOB_INTERVAL_MS
        {
            if self.player_blob_trail.len() >= PLAYER_BLOB_TRAIL_SLOTS {
                self.player_blob_trail.remove(0);
            }
            self.player_blob_trail.push((player_pos, now_ms));
            self.last_blob_sample_ms = now_ms;
        }
    }

    /// Convenience entrypoint wiring lazy `SessionAiNavCache` initialization and
    /// `SessionWayfindWorld` construction around [`Self::step_hostiles_native_ai_with_move_gate`].
    #[allow(dead_code, clippy::too_many_arguments)]
    pub(crate) fn step_hostiles_native_ai_with_collision<FScript, FMoveAllowed, FFire, FMove>(
        &mut self,
        input: &NativeAiTickInput,
        web_view: Option<WebPathView<'_>>,
        segments: &game_ai_segments::CheckSegClusters,
        collision: &GameCollision,
        hostile_ai: &mut HostileAiTracker,
        out_fire_events: &mut HostileFireEvents,
        is_script_controlled: FScript,
        can_move: FMoveAllowed,
        can_fire: FFire,
        resolve_npc_move: FMove,
    ) -> bool
    where
        FScript: Fn(u32) -> bool,
        FMoveAllowed: Fn(u32) -> bool,
        FFire: FnMut(u32) -> bool,
        FMove: FnMut([f32; 3], [f32; 3]) -> [f32; 3],
    {
        self.nav_cache.ensure_initialized(web_view, segments);
        let mut world = SessionWayfindWorld::new(collision, input.now_ms, self.tick_counter);
        self.step_hostiles_native_ai_with_move_gate(
            input,
            hostile_ai,
            out_fire_events,
            &mut world,
            is_script_controlled,
            can_move,
            can_fire,
            resolve_npc_move,
        )
    }

    /// Steps all active hostiles through the full native AI director.
    ///
    /// Returns `false` (without steering hostiles) when `nav_cache` has no `WebPath`
    /// so the caller can fall back cleanly to `HostileAiTracker::step_hostiles_tactical_by_id`.
    ///
    /// **CRITICAL SCRIPT-JOB GUARD**: Any hostile for which `is_script_controlled(id)`
    /// returns `true` (active VM `script_job`, `script_walking != 0`, `ESCRIPTF_JOB_RUNNING`,
    /// `ESCRIPTF_ANIM`, or blocked AI), as well as all hostiles while
    /// `input.cutscene_active == true`, is skipped completely so native AI never hijacks
    /// scripted mission NPCs.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_hostiles_native_ai<FScript, FFire, FMove>(
        &mut self,
        input: &NativeAiTickInput,
        hostile_ai: &mut HostileAiTracker,
        out_fire_events: &mut HostileFireEvents,
        world: &mut dyn WayfindWorld,
        is_script_controlled: FScript,
        can_fire: FFire,
        resolve_npc_move: FMove,
    ) -> bool
    where
        FScript: Fn(u32) -> bool,
        FFire: FnMut(u32) -> bool,
        FMove: FnMut([f32; 3], [f32; 3]) -> [f32; 3],
    {
        self.step_hostiles_native_ai_with_move_gate(
            input,
            hostile_ai,
            out_fire_events,
            world,
            is_script_controlled,
            |_| true,
            can_fire,
            resolve_npc_move,
        )
    }

    /// Steps all active hostiles while allowing callers to exclude externally
    /// steered combatants (such as police-managed dismounted patrol officers)
    /// from movement and `WebPath` searches without disabling sensory LOS or
    /// Shootout-tier return fire.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_hostiles_native_ai_with_move_gate<FScript, FMoveAllowed, FFire, FMove>(
        &mut self,
        input: &NativeAiTickInput,
        hostile_ai: &mut HostileAiTracker,
        out_fire_events: &mut HostileFireEvents,
        world: &mut dyn WayfindWorld,
        is_script_controlled: FScript,
        can_move: FMoveAllowed,
        mut can_fire: FFire,
        mut resolve_npc_move: FMove,
    ) -> bool
    where
        FScript: Fn(u32) -> bool,
        FMoveAllowed: Fn(u32) -> bool,
        FFire: FnMut(u32) -> bool,
        FMove: FnMut([f32; 3], [f32; 3]) -> [f32; 3],
    {
        self.tick_counter = self.tick_counter.wrapping_add(1);

        if !self.nav_cache.has_web_path() {
            self.pending_gunshot_events.clear();
            self.pending_footstep_pos = None;
            return false;
        }

        hostile_ai.blood_splash_ms = hostile_ai.blood_splash_ms.saturating_sub(input.dt_ms);

        // Drain queued per-tick sound events into fixed stack storage (zero heap churn).
        let mut tick_gunshots = [([0.0_f32; 3], 0u32); MAX_PENDING_GUNSHOTS];
        let gunshot_count = self.pending_gunshot_events.len().min(MAX_PENDING_GUNSHOTS);
        for (dst, src) in tick_gunshots
            .iter_mut()
            .zip(self.pending_gunshot_events.iter().take(gunshot_count))
        {
            *dst = *src;
        }
        self.pending_gunshot_events.clear();
        let tick_footstep = self.pending_footstep_pos.take();

        if input.dt_ms == 0 || !is_finite_arr3(input.player_pos) {
            return true;
        }

        // Remove dead shooters and prune brains for dead/removed hostiles.
        let mut dead_ids = [0u32; MAX_HOSTILE_SHOOTERS];
        let mut dead_len = 0usize;
        for shooter in hostile_ai.shooters() {
            if shooter.health <= 0 && dead_len < dead_ids.len() {
                dead_ids[dead_len] = shooter.id;
                dead_len += 1;
            }
        }
        for &dead_id in &dead_ids[..dead_len] {
            hostile_ai.remove_shooter(dead_id);
        }

        // Snapshot living shooters on the stack for zero-alloc CrossFire / fan-out inspection.
        let mut snapshot = [HostileCombatant::new(0, [0.0; 3], 0); MAX_HOSTILE_SHOOTERS];
        let mut snap_len = 0usize;
        for shooter in hostile_ai.shooters() {
            if shooter.health > 0 && snap_len < snapshot.len() {
                snapshot[snap_len] = *shooter;
                snap_len += 1;
            }
        }
        let alive_snap = &snapshot[..snap_len];
        self.brains
            .retain(|id, _| alive_snap.iter().any(|s| s.id == *id));

        // Maintain 4-slot player AiBlob scent trail ring buffer every 250 ms.
        self.update_player_blob_trail(input.player_pos, input.now_ms);

        // Cutscene guard: never steer or shoot during active cutscenes.
        if input.cutscene_active {
            for brain in self.brains.values_mut() {
                brain.script_guarded_last_tick = true;
            }
            return true;
        }

        // Initialize missing brains for newly registered living shooters.
        for shooter in alive_snap {
            self.brains.entry(shooter.id).or_insert_with(|| {
                let init_yaw = yaw_toward(shooter.pos, input.player_pos);
                NativeHostileBrain::new(shooter, init_yaw)
            });
        }

        // Build borrowed player fire view for `beware_cross_fire`.
        let (sin_py, cos_py) = if input.player_yaw.is_finite() {
            input.player_yaw.sin_cos()
        } else {
            (0.0, 1.0)
        };
        let player_dir = ai_entity_combat::Vec3::new(sin_py, 0.0, cos_py);
        let recent_player_shot = self.player_last_shot_ms > 0
            && input.now_ms >= self.player_last_shot_ms
            && input.now_ms.saturating_sub(self.player_last_shot_ms) < 500;
        let player_threat_active =
            input.player_alive && (input.player_aiming || recent_player_shot);
        let player_fire_view = PlayerFireView {
            actor_id: NATIVE_AI_PLAYER_ACTOR_ID,
            world_pos: to_combat_vec3(input.player_pos),
            world_dir: player_dir,
            weapon_model_dir: player_threat_active.then_some(player_dir),
            right_hand_weapon: (input.player_weapon_range_m.is_finite()
                && input.player_weapon_range_m >= 4.0)
                .then_some((input.player_weapon_range_m, input.player_weapon_spread)),
            strike_time: if recent_player_shot {
                self.player_last_shot_ms
            } else {
                0
            },
            is_aimed: input.player_alive && input.player_aiming,
        };
        let crossfire_world = SessionCrossFireWorld::new(
            player_fire_view,
            alive_snap,
            input.player_pos,
            input.now_ms,
        );

        let dt_sec = input.dt_ms as f32 * 0.001;
        let target_aim_height = if input.player_crouching {
            HOSTILE_CROUCHING_AIM_HEIGHT_M
        } else {
            HOSTILE_STANDING_AIM_HEIGHT_M
        };
        let target_aim_pos = [
            input.player_pos[0],
            input.player_pos[1] + target_aim_height,
            input.player_pos[2],
        ];

        let mut web_searches_this_tick = 0usize;
        let shooter_count = hostile_ai.shooters().len();

        for idx in 0..shooter_count {
            let shooter_id = hostile_ai.shooters()[idx].id;
            if hostile_ai.shooters()[idx].health <= 0 {
                continue;
            }

            // CRITICAL SCRIPT-JOB GUARD: never hijack scripted mission NPCs.
            if is_script_controlled(shooter_id) {
                if let Some(brain) = self.brains.get_mut(&shooter_id) {
                    brain.script_guarded_last_tick = true;
                    brain.clear_active_path();
                }
                continue;
            }

            let Some(mut brain) = self.brains.remove(&shooter_id) else {
                continue;
            };
            let movement_allowed = can_move(shooter_id);
            brain.script_guarded_last_tick = false;
            brain.repath_cooldown_ms = brain.repath_cooldown_ms.saturating_sub(input.dt_ms);
            brain.strafe_dodge_remaining_ms =
                brain.strafe_dodge_remaining_ms.saturating_sub(input.dt_ms);

            let mut shooter = hostile_ai.shooters()[idx];
            if shooter.health > brain.max_health {
                brain.max_health = shooter.health;
            }
            brain.armed = shooter.weapon_damage > 0;

            // ---------------------------------------------------------------
            // Step A: Sensory Update (`AiSensors`)
            // ---------------------------------------------------------------
            let muzzle_height = if shooter.crouching {
                HOSTILE_CROUCHING_AIM_HEIGHT_M
            } else {
                HOSTILE_STANDING_AIM_HEIGHT_M
            };
            let eye_pos = [
                shooter.pos[0],
                shooter.pos[1] + muzzle_height,
                shooter.pos[2],
            ];
            let to_player_3d = to_way_vec3(target_aim_pos) - to_way_vec3(eye_pos);
            let dist_to_player = dist3(shooter.pos, input.player_pos);
            let horiz_to_player = dist_xz(shooter.pos, input.player_pos);

            let (fwd_x, fwd_z) = brain.facing_yaw.sin_cos();
            let in_360 = dist_to_player <= AWARENESS_360_RANGE_M;
            let in_cone = if horiz_to_player > 1e-4 {
                let dx = (input.player_pos[0] - shooter.pos[0]) / horiz_to_player;
                let dz = (input.player_pos[2] - shooter.pos[2]) / horiz_to_player;
                dx * fwd_x + dz * fwd_z >= VISION_HALF_CONE_COS
            } else {
                true
            };
            let in_visual_envelope =
                input.player_alive && dist_to_player <= VISION_RANGE_M && (in_360 || in_cone);
            let los_clear = in_visual_envelope
                && !world.test_line_h(
                    to_way_vec3(eye_pos),
                    to_player_3d,
                    ai_sensors_wayfind::COLF_ALL,
                    COLF2_SEE_THROUGH,
                );

            let mut sensor_env = SessionSensorEnv::new(
                input.now_ms,
                input.player_pos,
                input.player_yaw,
                &self.player_blob_trail,
                DEFAULT_OWNER_SIGHT,
                DEFAULT_OWNER_HEARING,
            );

            if los_clear {
                let level = (1.0 - (dist_to_player / VISION_RANGE_M) * 0.65).clamp(0.35, 1.0);
                let mut vis = AiVisualContact {
                    first_time: input.now_ms,
                    time: input.now_ms,
                    state: ai_sensors_wayfind::SENSE_CON_NEW,
                    act: Some(NATIVE_AI_PLAYER_ACTOR_ID),
                    level,
                    level_change: 0.0,
                };
                brain.sensors.new_visual_con(&mut vis, &mut sensor_env);
                brain.has_visual_los = brain
                    .sensors
                    .is_visible(Some(NATIVE_AI_PLAYER_ACTOR_ID), &sensor_env);
                if brain.has_visual_los {
                    brain.last_known_target_pos = Some(input.player_pos);
                    brain.last_known_target_ms = input.now_ms;
                    brain.search_scan_elapsed_ms = 0;
                }
            } else {
                if brain
                    .sensors
                    .has_visual_con(Some(NATIVE_AI_PLAYER_ACTOR_ID))
                    >= 0
                {
                    brain
                        .sensors
                        .cancel_visual_con(Some(NATIVE_AI_PLAYER_ACTOR_ID), &mut sensor_env);
                }
                brain.has_visual_los = false;
                if let Some(sniff) = brain
                    .sensors
                    .sniff(Some(NATIVE_AI_PLAYER_ACTOR_ID), &sensor_env)
                {
                    let sniff_pos = from_way_vec3(sniff.pos);
                    if is_finite_arr3(sniff_pos)
                        && (brain.last_known_target_pos.is_none()
                            || sniff.time >= brain.last_known_target_ms)
                    {
                        brain.last_known_target_pos = Some(sniff_pos);
                        brain.last_known_target_ms = sniff.time;
                    }
                }
            }

            // Broadcast player gunshots (45 m) and sprint footsteps (10 m).
            for &(shot_pos, shot_time) in &tick_gunshots[..gunshot_count] {
                let d = dist3(shooter.pos, shot_pos);
                if d <= GUNSHOT_HEAR_RANGE_M {
                    let level = (1.0 - (d / GUNSHOT_HEAR_RANGE_M) * 0.65).clamp(0.35, 1.0);
                    let mut snd = AiSoundContact {
                        pos: to_way_vec3(shot_pos),
                        time: shot_time,
                        id: ai_sensors_wayfind::ARENA_SOUND_SHOT,
                        act: Some(NATIVE_AI_PLAYER_ACTOR_ID),
                        level,
                        level_change: 0.0,
                    };
                    brain.sensors.new_sound_con(&mut snd, &mut sensor_env);
                }
            }
            if let Some((step_pos, step_time)) = tick_footstep {
                let d = dist3(shooter.pos, step_pos);
                if d <= FOOTSTEP_HEAR_RANGE_M {
                    let level = (1.0 - (d / FOOTSTEP_HEAR_RANGE_M) * 0.65).clamp(0.35, 1.0);
                    let mut snd = AiSoundContact {
                        pos: to_way_vec3(step_pos),
                        time: step_time,
                        id: ai_sensors_wayfind::ARENA_SOUND_STEP,
                        act: Some(NATIVE_AI_PLAYER_ACTOR_ID),
                        level,
                        level_change: 0.0,
                    };
                    brain.sensors.new_sound_con(&mut snd, &mut sensor_env);
                }
            }

            let heard_shot = brain.sensors.is_hearable(
                Some(NATIVE_AI_PLAYER_ACTOR_ID),
                ai_sensors_wayfind::ARENA_SOUND_SHOT,
                false,
                &sensor_env,
            );
            let heard_step = brain.sensors.is_hearable(
                Some(NATIVE_AI_PLAYER_ACTOR_ID),
                ai_sensors_wayfind::ARENA_SOUND_STEP,
                false,
                &sensor_env,
            );
            let heard_sample = if heard_shot {
                brain.sensors.hear(
                    Some(NATIVE_AI_PLAYER_ACTOR_ID),
                    ai_sensors_wayfind::ARENA_SOUND_SHOT,
                    &sensor_env,
                )
            } else if heard_step {
                brain.sensors.hear(
                    Some(NATIVE_AI_PLAYER_ACTOR_ID),
                    ai_sensors_wayfind::ARENA_SOUND_STEP,
                    &sensor_env,
                )
            } else {
                None
            };
            if let Some(sample) = heard_sample {
                brain.heard_alert_until_ms = sample
                    .time
                    .saturating_add(ai_sensors_wayfind::SOUND_EXPIRE_MS);
                if !brain.has_visual_los {
                    let heard_pos = from_way_vec3(sample.pos);
                    if is_finite_arr3(heard_pos) {
                        brain.last_known_target_pos = Some(heard_pos);
                        brain.last_known_target_ms = sample.time;
                        brain.search_scan_elapsed_ms = 0;
                        brain.facing_yaw = yaw_toward(shooter.pos, heard_pos);
                    }
                }
            }

            brain.last_sensor_events.clear();
            brain
                .last_sensor_events
                .extend_from_slice(sensor_env.captured_events());

            // ---------------------------------------------------------------
            // Step B: Crossfire Avoidance (`AiEntityCombat::beware_cross_fire`)
            // ---------------------------------------------------------------
            brain.combat.world_pos = to_combat_vec3(shooter.pos);
            brain.combat.alive = shooter.health > 0;
            brain.combat.in_car = false;
            brain.combat.action_state = ai_entity_combat::HUMAN_ACTION_STAND;
            brain.combat.weapon_armed = brain.armed;

            // Keep character logs bounded to Tommy + live siblings.
            brain.combat.logs.logs.retain(|log| {
                log.character.is_some_and(|cid| {
                    cid == NATIVE_AI_PLAYER_ACTOR_ID || alive_snap.iter().any(|s| s.id == cid)
                })
            });
            if brain.has_visual_los || heard_shot || player_threat_active {
                brain.ensure_log_entry(
                    NATIVE_AI_PLAYER_ACTOR_ID,
                    ai_entity_combat::LOGREL_ENEMY,
                    input.now_ms,
                    if input.player_aiming { input.now_ms } else { 0 },
                    if recent_player_shot {
                        self.player_last_shot_ms
                    } else {
                        0
                    },
                );
            }
            for sibling in alive_snap {
                if sibling.id != shooter_id && sibling.alerted && sibling.shots_fired > 0 {
                    brain.ensure_log_entry(
                        sibling.id,
                        ai_entity_combat::LOGREL_FRIEND,
                        input.now_ms,
                        input.now_ms,
                        input.now_ms,
                    );
                }
            }
            if player_threat_active
                || alive_snap
                    .iter()
                    .any(|s| s.id != shooter_id && s.alerted && s.shots_fired > 0)
            {
                brain.combat.ai_state_flags |= ai_entity_combat::AISTATEF_IN_FIRE_LINE;
            }
            if brain.strafe_dodge_remaining_ms == 0 {
                brain
                    .combat
                    .action_manager
                    .jobs
                    .retain(|j| j.action_type != ai_entity_combat::AIACTION_STRAFEBEWARE);
            }

            if !movement_allowed {
                brain.strafe_dodge_remaining_ms = 0;
            } else {
                let had_beware = brain
                    .combat
                    .action_manager
                    .has_action(ai_entity_combat::AIACTION_STRAFEBEWARE, true)
                    .is_some();
                brain
                    .combat
                    .beware_cross_fire(input.now_ms, &crossfire_world);
                let now_has_beware = brain
                    .combat
                    .action_manager
                    .has_action(ai_entity_combat::AIACTION_STRAFEBEWARE, true)
                    .is_some();
                if !had_beware && now_has_beware && brain.strafe_dodge_remaining_ms == 0 {
                    let fire_area = brain.combat.fire_area;
                    let dodge_action = brain.action_combat.new_strafe_beware(
                        to_action_fire_area(fire_area),
                        0,
                        0,
                        input.now_ms,
                    );
                    brain.action_combat.derive_job(dodge_action);

                    // Compute lateral dodge tangent perpendicular to the incoming line of fire.
                    let mut perp_x = -fire_area.dir.z;
                    let mut perp_z = fire_area.dir.x;
                    let plen = perp_x.hypot(perp_z);
                    if plen > 1e-4 && plen.is_finite() {
                        perp_x /= plen;
                        perp_z /= plen;
                    } else {
                        perp_x = 1.0;
                        perp_z = 0.0;
                    }
                    let rel_x = shooter.pos[0] - fire_area.pos.x;
                    let rel_z = shooter.pos[2] - fire_area.pos.z;
                    let side_dot = rel_x * perp_x + rel_z * perp_z;
                    let sign = if side_dot.abs() > 0.05 {
                        side_dot.signum()
                    } else if shooter_id.is_multiple_of(2) {
                        1.0
                    } else {
                        -1.0
                    };
                    brain.strafe_dodge_dir_xz = [perp_x * sign, perp_z * sign];
                    brain.strafe_dodge_remaining_ms = STRAFE_REACTION_DURATION_MS;
                }
            }

            // ---------------------------------------------------------------
            // Step C: 6-Priority Tactical Job Selector
            // ---------------------------------------------------------------
            let heard_alert_active =
                brain.heard_alert_until_ms > 0 && input.now_ms < brain.heard_alert_until_ms;
            let aware_of_target =
                brain.has_visual_los || heard_alert_active || brain.last_known_target_pos.is_some();
            let low_hp =
                brain.max_health > 0 && shooter.health.saturating_mul(4) <= brain.max_health;
            let unarmed = !brain.armed;
            let opts = WayfindOptions {
                mode: NATIVE_AI_WEB_MODE,
                use_blocked: true,
            };

            let mut desired_move_speed = 0.0_f32;
            let mut follow_active_path = false;

            // Externally steered combatants (e.g. dismounted police patrol officers
            // owned by `pursuit.rs`) skip tactical movement & WebPath searches while
            // retaining sensory LOS and Shootout-tier return fire in Step E.
            if !movement_allowed {
                brain.clear_active_path();
                brain.active_corner = None;
                if brain.has_visual_los && input.player_alive {
                    brain.active_job = NativeTacticalJob::NormalFight;
                    brain.facing_yaw = yaw_toward(shooter.pos, input.player_pos);
                } else {
                    brain.active_job = NativeTacticalJob::Idle;
                }
                shooter.crouching = shooter.reload_remaining_ms > 0;
            }
            // Priority 1: `AIACTION_RUNAWAYDIST` — low-HP / unarmed retreat via `find_way_runaway_v1`.
            else if aware_of_target && (low_hp || unarmed) {
                let danger_pos = brain.last_known_target_pos.unwrap_or(input.player_pos);
                brain.active_job = NativeTacticalJob::RunawayDist;
                brain.active_corner = None;
                shooter.crouching = false;

                let need_path =
                    brain.active_path.is_empty() || brain.path_cursor >= brain.active_path.len();
                if need_path
                    && brain.repath_cooldown_ms == 0
                    && web_searches_this_tick < MAX_FULL_WEB_SEARCHES_PER_TICK
                {
                    brain.sync_blocked_cons_to_wayfind(input.now_ms);
                    if let Some(web) = self.nav_cache.web_path.as_mut() {
                        web_searches_this_tick += 1;
                        brain.repath_cooldown_ms = REPATH_COOLDOWN_MS;
                        if brain.wayfind.find_way_runaway_v1(
                            to_way_vec3(danger_pos),
                            to_way_vec3(shooter.pos),
                            RUNAWAY_TARGET_DIST_M,
                            opts,
                            web,
                            world,
                        ) {
                            let (pts, nodes) = extract_wayfind_path(&mut brain.wayfind, web, None);
                            brain.active_path = pts;
                            brain.active_path_nodes = nodes;
                            brain.path_cursor = 0;
                            brain.stuck_anchor_pos = shooter.pos;
                            brain.stuck_elapsed_ms = 0;
                        }
                    }
                }
                follow_active_path = !brain.active_path.is_empty();
                desired_move_speed = HOSTILE_RUN_SPEED_MPS;
            }
            // Priority 2: `AIACTION_STRAFEBEWARE` — 800 ms crossfire dodge.
            else if brain.strafe_dodge_remaining_ms > 0 {
                brain.active_job = NativeTacticalJob::StrafeBeware;
                shooter.crouching = false;

                let step = HOSTILE_DODGE_SPEED_MPS * dt_sec;
                let desired = [
                    shooter.pos[0] + brain.strafe_dodge_dir_xz[0] * step,
                    shooter.pos[1],
                    shooter.pos[2] + brain.strafe_dodge_dir_xz[1] * step,
                ];
                let moved = resolve_npc_move(shooter.pos, desired);
                if is_finite_arr3(moved) {
                    let moved_xz = dist_xz(shooter.pos, moved);
                    shooter.pos = moved;
                    if step > 1e-4 && moved_xz < step * 0.35 {
                        brain.strafe_dodge_dir_xz =
                            [-brain.strafe_dodge_dir_xz[0], -brain.strafe_dodge_dir_xz[1]];
                    }
                }
                if brain.has_visual_los {
                    brain.facing_yaw = yaw_toward(shooter.pos, input.player_pos);
                }
            }
            // Priorities 3–5: Active visual engagement (`CornerFight`, `BarricadeCrouchFight`, `NormalFight`).
            else if brain.has_visual_los && input.player_alive {
                // Validate any existing corner cover assignment.
                if let Some(corner) = brain.active_corner {
                    let corner_pos = from_way_vec3(corner.pos);
                    let player_to_corner = dist_xz(input.player_pos, corner_pos);
                    if player_to_corner < 2.5 || player_to_corner > 42.0 {
                        brain.active_corner = None;
                    }
                }

                // Priority 3: `AIACTION_CORNERFIGHT` via `find_way_corner_near`.
                if brain.active_corner.is_none()
                    && self.nav_cache.corner_count() > 0
                    && brain.repath_cooldown_ms == 0
                    && web_searches_this_tick < MAX_FULL_WEB_SEARCHES_PER_TICK
                {
                    brain.sync_blocked_cons_to_wayfind(input.now_ms);
                    if let Some(web) = self.nav_cache.web_path.as_mut() {
                        web_searches_this_tick += 1;
                        brain.repath_cooldown_ms = REPATH_COOLDOWN_MS;
                        if let Some(hide_info) = brain.wayfind.find_way_corner_near(
                            to_way_vec3(shooter.pos),
                            to_way_vec3(input.player_pos),
                            opts,
                            web,
                            &self.nav_cache.clusters,
                            world,
                        ) {
                            let hide_pos = from_way_vec3(hide_info.pos);
                            let (pts, nodes) =
                                extract_wayfind_path(&mut brain.wayfind, web, Some(hide_pos));
                            brain.active_corner = Some(hide_info);
                            brain.corner_peek_timer_ms = 0;
                            brain.corner_peeking = false;
                            brain.active_path = pts;
                            brain.active_path_nodes = nodes;
                            brain.path_cursor = 0;
                            brain.stuck_anchor_pos = shooter.pos;
                            brain.stuck_elapsed_ms = 0;
                        }
                    }
                }

                if let Some(corner) = brain.active_corner {
                    brain.active_job = NativeTacticalJob::CornerFight;
                    let hide_pos = from_way_vec3(corner.pos);
                    let dist_to_hide = dist_xz(shooter.pos, hide_pos);
                    if dist_to_hide > WAYPOINT_ARRIVAL_RADIUS_M {
                        shooter.crouching = false;
                        follow_active_path = true;
                        desired_move_speed = HOSTILE_RUN_SPEED_MPS;
                    } else {
                        // Arrived at corner cover: run crouch/peek cycle.
                        brain.clear_active_path();
                        brain.facing_yaw = yaw_toward(shooter.pos, input.player_pos);
                        if shooter.reload_remaining_ms > 0 {
                            brain.corner_peeking = false;
                            brain.corner_peek_timer_ms = 0;
                            shooter.crouching = true;
                        } else {
                            brain.corner_peek_timer_ms =
                                brain.corner_peek_timer_ms.saturating_add(input.dt_ms);
                            if !brain.corner_peeking {
                                shooter.crouching = true;
                                if brain.corner_peek_timer_ms >= CORNER_HIDE_DURATION_MS {
                                    brain.corner_peeking = true;
                                    brain.corner_peek_timer_ms = 0;
                                    shooter.crouching = false;
                                }
                            } else {
                                shooter.crouching = false;
                                if brain.corner_peek_timer_ms >= CORNER_PEEK_DURATION_MS {
                                    brain.corner_peeking = false;
                                    brain.corner_peek_timer_ms = 0;
                                    shooter.crouching = true;
                                }
                            }
                        }
                    }
                }
                // Priority 4: `AIACTION_BARRICADEFIGHT` / `CROUCHFIGHT` with `AiSpaceCoverage::compute` fan-out.
                else if shooter.reload_remaining_ms > 0
                    || ((BARRICADE_MIN_DIST_M..=BARRICADE_MAX_DIST_M).contains(&dist_to_player)
                        && (shooter_id.is_multiple_of(2) || shooter.crouching))
                {
                    let entering_barricade =
                        brain.active_job != NativeTacticalJob::BarricadeCrouchFight;
                    brain.active_job = NativeTacticalJob::BarricadeCrouchFight;
                    brain.clear_active_path();
                    brain.facing_yaw = yaw_toward(shooter.pos, input.player_pos);

                    // Compute 8-way `AiSpaceCoverage` fan-out preferences.
                    brain
                        .space_coverage
                        .compute(to_action_vec3(eye_pos), 0xff, 0.5, input.now_ms);
                    let to_player_action = (to_action_vec3(input.player_pos)
                        - to_action_vec3(shooter.pos))
                    .normalized();
                    brain.space_coverage.preffer(to_player_action, 1.0, true);

                    let mut crowd_repel_x = 0.0_f32;
                    let mut crowd_repel_z = 0.0_f32;
                    for sibling in alive_snap {
                        if sibling.id == shooter_id {
                            continue;
                        }
                        let d = dist_xz(shooter.pos, sibling.pos);
                        if d > 1e-3 && d < SIBLING_FANOUT_DIST_M {
                            let away = to_action_vec3([
                                shooter.pos[0] - sibling.pos[0],
                                0.0,
                                shooter.pos[2] - sibling.pos[2],
                            ])
                            .normalized();
                            brain.space_coverage.preffer(away, 1.5, true);
                            crowd_repel_x += away.x;
                            crowd_repel_z += away.z;
                        }
                    }

                    if entering_barricade {
                        let sample = [HostileActorSensorSample {
                            actor: ai_action_combat::ActorId(NATIVE_AI_PLAYER_ACTOR_ID),
                            sniffed_pos: Some(to_action_vec3(input.player_pos)),
                            threat_level: Some(1.0),
                        }];
                        let cov_action = brain.action_combat.new_hostile_coverage(
                            HostileCoverageEntity {
                                actor: ai_action_combat::ActorId(shooter_id),
                                head_world_pos: to_action_vec3(eye_pos),
                                space_mask: 0xff,
                                space_threshold: 0.5,
                            },
                            HOSTILE_COVER_CYCLE_MS,
                            Some(&sample),
                            0,
                            input.now_ms,
                        );
                        brain.action_combat.new_job(cov_action);
                    }

                    // Fan out along highest-preferred `DIR8_TABLE_N` bucket when crowded.
                    if crowd_repel_x.hypot(crowd_repel_z) > 0.1 {
                        let best_dir_idx = brain
                            .space_coverage
                            .preffer
                            .iter()
                            .enumerate()
                            .max_by(|a, b| a.1.total_cmp(b.1))
                            .map_or(0, |(i, _)| i);
                        let dir = DIR8_TABLE_N[best_dir_idx];
                        let step = HOSTILE_FANOUT_SPEED_MPS * dt_sec;
                        let desired = [
                            shooter.pos[0] + dir.x * step,
                            shooter.pos[1],
                            shooter.pos[2] + dir.z * step,
                        ];
                        let moved = resolve_npc_move(shooter.pos, desired);
                        if is_finite_arr3(moved) {
                            shooter.pos = moved;
                        }
                    }

                    // Crouch/peek combat stance cycling while holding barricade arc.
                    if shooter.reload_remaining_ms > 0 {
                        shooter.crouching = true;
                        shooter.cover_timer_ms = 0;
                    } else {
                        let elapsed = shooter.cover_timer_ms.saturating_add(input.dt_ms);
                        if elapsed >= HOSTILE_COVER_CYCLE_MS {
                            shooter.cover_timer_ms = elapsed % HOSTILE_COVER_CYCLE_MS;
                            shooter.crouching = !shooter.crouching;
                        } else {
                            shooter.cover_timer_ms = elapsed;
                        }
                    }
                }
                // Priority 5: `AIACTION_NORMALFIGHT` — advance/flank via `find_way_forward_v2`.
                else {
                    brain.active_job = NativeTacticalJob::NormalFight;
                    shooter.crouching = false;
                    brain.facing_yaw = yaw_toward(shooter.pos, input.player_pos);

                    let need_advance = dist_to_player > NORMAL_FIGHT_MIN_DIST_M
                        && (brain.active_path.is_empty()
                            || brain.path_cursor >= brain.active_path.len());
                    if need_advance
                        && brain.repath_cooldown_ms == 0
                        && web_searches_this_tick < MAX_FULL_WEB_SEARCHES_PER_TICK
                    {
                        brain.sync_blocked_cons_to_wayfind(input.now_ms);
                        if let Some(web) = self.nav_cache.web_path.as_mut() {
                            web_searches_this_tick += 1;
                            brain.repath_cooldown_ms = REPATH_COOLDOWN_MS;
                            let min_dist_sq = NORMAL_FIGHT_MIN_DIST_M * NORMAL_FIGHT_MIN_DIST_M;
                            let found = brain.wayfind.find_way_forward_v2(
                                to_way_vec3(shooter.pos),
                                to_way_vec3(input.player_pos),
                                min_dist_sq,
                                opts,
                                web,
                                world,
                            ) || brain.wayfind.find_way_shortest(
                                to_way_vec3(shooter.pos),
                                to_way_vec3(input.player_pos),
                                opts,
                                web,
                                world,
                            );
                            if found {
                                let (pts, nodes) =
                                    extract_wayfind_path(&mut brain.wayfind, web, None);
                                brain.active_path = pts;
                                brain.active_path_nodes = nodes;
                                brain.path_cursor = 0;
                                brain.stuck_anchor_pos = shooter.pos;
                                brain.stuck_elapsed_ms = 0;
                            }
                        }
                    }
                    follow_active_path =
                        dist_to_player > NORMAL_FIGHT_MIN_DIST_M && !brain.active_path.is_empty();
                    desired_move_speed = HOSTILE_WALK_SPEED_MPS;
                }
            }
            // Priority 6: `AIACTION_SEARCH` — investigate last-known / sniffed / heard position.
            else if let Some(search_pos) = brain.last_known_target_pos {
                let entering_search = brain.active_job != NativeTacticalJob::Search;
                brain.active_job = NativeTacticalJob::Search;
                brain.active_corner = None;
                shooter.crouching = false;

                if entering_search {
                    let search_action = brain.action_combat.new_search(
                        to_action_vec3(search_pos),
                        12.0,
                        NATIVE_AI_WEB_MODE,
                        0,
                        input.now_ms,
                    );
                    brain.action_combat.new_job(search_action);
                    brain.clear_active_path();
                    brain.search_scan_elapsed_ms = 0;
                }

                let dist_to_search = dist_xz(shooter.pos, search_pos);
                if dist_to_search <= WAYPOINT_ARRIVAL_RADIUS_M {
                    brain.clear_active_path();
                    brain.search_scan_elapsed_ms =
                        brain.search_scan_elapsed_ms.saturating_add(input.dt_ms);
                    brain.facing_yaw = wrap_yaw(brain.facing_yaw + 1.4 * dt_sec);
                    if brain.search_scan_elapsed_ms >= SEARCH_SCAN_TIMEOUT_MS {
                        brain.last_known_target_pos = None;
                        brain.search_scan_elapsed_ms = 0;
                        brain.active_job = NativeTacticalJob::Idle;
                    }
                } else {
                    let need_path = brain.active_path.is_empty()
                        || brain.path_cursor >= brain.active_path.len();
                    if need_path
                        && brain.repath_cooldown_ms == 0
                        && web_searches_this_tick < MAX_FULL_WEB_SEARCHES_PER_TICK
                    {
                        brain.sync_blocked_cons_to_wayfind(input.now_ms);
                        if let Some(web) = self.nav_cache.web_path.as_mut() {
                            web_searches_this_tick += 1;
                            brain.repath_cooldown_ms = REPATH_COOLDOWN_MS;
                            let found = brain.wayfind.find_way_shortest(
                                to_way_vec3(shooter.pos),
                                to_way_vec3(search_pos),
                                opts,
                                web,
                                world,
                            ) || brain.wayfind.find_way_shortest(
                                to_way_vec3(shooter.pos),
                                to_way_vec3(search_pos),
                                WayfindOptions {
                                    mode: NATIVE_AI_PASSAGE_WEB_MODE,
                                    use_blocked: true,
                                },
                                web,
                                world,
                            );
                            if found {
                                let (pts, nodes) =
                                    extract_wayfind_path(&mut brain.wayfind, web, Some(search_pos));
                                brain.active_path = pts;
                                brain.active_path_nodes = nodes;
                                brain.path_cursor = 0;
                                brain.stuck_anchor_pos = shooter.pos;
                                brain.stuck_elapsed_ms = 0;
                            }
                        }
                    }
                    follow_active_path = !brain.active_path.is_empty();
                    desired_move_speed = HOSTILE_WALK_SPEED_MPS;
                }
            } else {
                brain.active_job = NativeTacticalJob::Idle;
                brain.active_corner = None;
                shooter.crouching = false;
                brain.clear_active_path();
            }

            // ---------------------------------------------------------------
            // Step D: Waypoint Movement & 600 ms Stuck Detection -> add_blocked_con
            // ---------------------------------------------------------------
            if follow_active_path && desired_move_speed > 0.0 {
                while brain.path_cursor < brain.active_path.len()
                    && dist_xz(shooter.pos, brain.active_path[brain.path_cursor])
                        <= WAYPOINT_ARRIVAL_RADIUS_M
                {
                    brain.path_cursor += 1;
                }

                if brain.path_cursor < brain.active_path.len() {
                    let wp = brain.active_path[brain.path_cursor];
                    let dx = wp[0] - shooter.pos[0];
                    let dz = wp[2] - shooter.pos[2];
                    let horiz = dx.hypot(dz);
                    if horiz.is_finite() && horiz > 1e-4 {
                        let step = (desired_move_speed * dt_sec).min(horiz);
                        let desired = [
                            shooter.pos[0] + (dx / horiz) * step,
                            shooter.pos[1],
                            shooter.pos[2] + (dz / horiz) * step,
                        ];
                        let resolved = resolve_npc_move(shooter.pos, desired);
                        if is_finite_arr3(resolved) {
                            shooter.pos = resolved;
                        }
                        if !brain.has_visual_los
                            || brain.active_job == NativeTacticalJob::RunawayDist
                        {
                            brain.facing_yaw = yaw_toward([0.0, 0.0, 0.0], [dx, 0.0, dz]);
                        }
                    }

                    // 600 ms stuck detection: record blocked connection & force repath.
                    let progress = dist_xz(brain.stuck_anchor_pos, shooter.pos);
                    if progress >= STUCK_MIN_PROGRESS_M {
                        brain.stuck_anchor_pos = shooter.pos;
                        brain.stuck_elapsed_ms = 0;
                    } else {
                        brain.stuck_elapsed_ms = brain.stuck_elapsed_ms.saturating_add(input.dt_ms);
                        if brain.stuck_elapsed_ms >= STUCK_DETECT_MS {
                            if let Some(web) = self.nav_cache.web_path.as_ref() {
                                let blocked = build_stuck_blocked_con(
                                    &brain.active_path_nodes,
                                    brain.path_cursor,
                                    web,
                                    input.now_ms,
                                );
                                if let Some(bc) = blocked {
                                    brain.combat.add_blocked_con(bc);
                                    brain.sync_blocked_cons_to_wayfind(input.now_ms);
                                }
                            }
                            brain.clear_active_path();
                            brain.stuck_anchor_pos = shooter.pos;
                            brain.repath_cooldown_ms = 0;
                        }
                    }
                }
            }

            // ---------------------------------------------------------------
            // Step E: Weapon Reload & Return-Fire Execution
            // ---------------------------------------------------------------
            shooter.alerted = brain.has_visual_los || heard_alert_active;

            if input.player_alive {
                if shooter.reload_remaining_ms > 0 {
                    shooter.crouching = true;
                    shooter.reload_remaining_ms =
                        shooter.reload_remaining_ms.saturating_sub(input.dt_ms);
                    if shooter.reload_remaining_ms == 0 {
                        shooter.mag_ammo = shooter.max_mag_ammo.max(1);
                        shooter.crouching = false;
                        shooter.cover_timer_ms = 0;
                    }
                } else {
                    let suppressed_by_tactic = brain.active_job == NativeTacticalJob::RunawayDist
                        || (brain.active_job == NativeTacticalJob::CornerFight
                            && !brain.corner_peeking);

                    if brain.has_visual_los
                        && brain.armed
                        && !suppressed_by_tactic
                        && dist_to_player <= HOSTILE_ACQUISITION_RANGE_M
                        && can_fire(shooter_id)
                    {
                        let remaining = shooter.fire_timer_ms.saturating_sub(input.dt_ms);
                        if remaining > 0 {
                            shooter.fire_timer_ms = remaining;
                        } else if shooter.mag_ammo == 0 {
                            shooter.reload_remaining_ms = HOSTILE_RELOAD_DURATION_MS;
                            shooter.crouching = true;
                            shooter.cover_timer_ms = 0;
                        } else {
                            let base_acc = shooter.base_accuracy;
                            let weapon_dmg = shooter.weapon_damage;
                            let next_cadence = self.next_cadence_ms();
                            let hit_roll = self.next_unit_f32();
                            let crouch_scale = if input.player_crouching { 0.80 } else { 1.0 };
                            let prob =
                                (HostileAiTracker::hit_probability(base_acc, dist_to_player)
                                    * crouch_scale)
                                    .clamp(0.05, 0.95);
                            let hit_player = hit_roll < prob;
                            let damage = if hit_player { weapon_dmg as f32 } else { 0.0 };

                            let fire_muzzle_y = if shooter.crouching {
                                HOSTILE_CROUCHING_AIM_HEIGHT_M
                            } else {
                                HOSTILE_STANDING_AIM_HEIGHT_M
                            };
                            let shooter_muzzle = [
                                shooter.pos[0],
                                shooter.pos[1] + fire_muzzle_y,
                                shooter.pos[2],
                            ];

                            shooter.fire_timer_ms = next_cadence;
                            shooter.shots_fired = shooter.shots_fired.saturating_add(1);
                            shooter.mag_ammo = shooter.mag_ammo.saturating_sub(1);
                            if shooter.mag_ammo == 0 {
                                shooter.reload_remaining_ms = HOSTILE_RELOAD_DURATION_MS;
                                shooter.crouching = true;
                                shooter.cover_timer_ms = 0;
                            }

                            if hit_player {
                                let splash_span = BLOOD_SPLASH_MAX_MS - BLOOD_SPLASH_MIN_MS + 1;
                                hostile_ai.blood_splash_ms =
                                    BLOOD_SPLASH_MIN_MS + (self.next_u32() % splash_span);
                                hostile_ai.blood_splash_screen_xy =
                                    [self.next_unit_f32(), self.next_unit_f32()];
                            }

                            out_fire_events.push(HostileFireEvent {
                                shooter_pos: shooter_muzzle,
                                target_pos: target_aim_pos,
                                damage,
                                hit_player,
                            });
                        }
                    }
                }
            }

            hostile_ai.shooters_mut()[idx] = shooter;
            self.brains.insert(shooter_id, brain);
        }

        true
    }
}

/// Constructs a `BlockedCon` record for the web edge or node at `path_cursor` when
/// stuck detection triggers after [`STUCK_DETECT_MS`] (`600` ms).
fn build_stuck_blocked_con(
    path_nodes: &[u32],
    path_cursor: usize,
    web: &WebPath,
    now_ms: u32,
) -> Option<ai_entity_combat::BlockedCon> {
    let expire = now_ms.saturating_add(BLOCKED_CON_EXPIRE_MS);
    let target_node = path_nodes
        .get(path_cursor)
        .copied()
        .filter(|&n| n != ai_sensors_wayfind::WAYFIND_NODE_NONE && (n as usize) < web.nodes.len());

    if path_cursor > 0 {
        if let (Some(prev), Some(next)) = (
            path_nodes
                .get(path_cursor - 1)
                .copied()
                .filter(|&n| (n as usize) < web.nodes.len()),
            target_node,
        ) {
            if let Some(conn_idx) = web.nodes[prev as usize]
                .conns
                .iter()
                .position(|c| u32::from(c.node) == next)
            {
                return Some(ai_entity_combat::BlockedCon {
                    node: prev,
                    blocked_node: next,
                    conn: conn_idx as u32,
                    time: expire,
                });
            }
        }
    }

    let node = target_node.or_else(|| {
        path_nodes
            .iter()
            .copied()
            .find(|&n| n != ai_sensors_wayfind::WAYFIND_NODE_NONE && (n as usize) < web.nodes.len())
    })?;
    Some(ai_entity_combat::BlockedCon {
        node,
        blocked_node: node,
        conn: ai_entity_combat::BLOCKED_CON_NODE,
        time: expire,
    })
}

// ---------------------------------------------------------------------------
// Comprehensive Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic test world supporting vertical wall planes in XZ for LOS & wayfinding tests.
    #[derive(Default)]
    struct WallMockWorld {
        time: u32,
        /// Axis-aligned vertical wall segments `(x_plane, z_min, z_max)`.
        x_walls: Vec<(f32, f32, f32)>,
        /// Axis-aligned vertical wall segments `(z_plane, x_min, x_max)`.
        z_walls: Vec<(f32, f32, f32)>,
        block_all_h: bool,
        rnd_val: f32,
    }

    impl WallMockWorld {
        fn new(time: u32) -> Self {
            Self {
                time,
                x_walls: Vec::new(),
                z_walls: Vec::new(),
                block_all_h: false,
                rnd_val: 0.5,
            }
        }

        fn segment_hits_wall(
            &self,
            from: ai_sensors_wayfind::Vec3,
            dir: ai_sensors_wayfind::Vec3,
        ) -> bool {
            let to = from + dir;
            for &(wx, z_min, z_max) in &self.x_walls {
                let dx = to.x - from.x;
                if dx.abs() > 1e-6 {
                    let t = (wx - from.x) / dx;
                    if t > 0.01 && t < 0.99 {
                        let z = from.z + (to.z - from.z) * t;
                        if z >= z_min && z <= z_max {
                            return true;
                        }
                    }
                }
            }
            for &(wz, x_min, x_max) in &self.z_walls {
                let dz = to.z - from.z;
                if dz.abs() > 1e-6 {
                    let t = (wz - from.z) / dz;
                    if t > 0.01 && t < 0.99 {
                        let x = from.x + (to.x - from.x) * t;
                        if x >= x_min && x <= x_max {
                            return true;
                        }
                    }
                }
            }
            false
        }
    }

    impl WayfindWorld for WallMockWorld {
        fn game_time(&self) -> u32 {
            self.time
        }

        fn test_line_v(
            &self,
            from: ai_sensors_wayfind::Vec3,
            dir: ai_sensors_wayfind::Vec3,
            _flags: u32,
            _flags2: u32,
        ) -> bool {
            self.segment_hits_wall(from, dir)
        }

        fn test_line_h(
            &self,
            from: ai_sensors_wayfind::Vec3,
            dir: ai_sensors_wayfind::Vec3,
            _flags: u32,
            _flags2: u32,
        ) -> bool {
            self.block_all_h || self.segment_hits_wall(from, dir)
        }

        fn next_rnd(&mut self) -> f32 {
            self.rnd_val
        }
    }

    fn make_node(x: f32, y: f32, z: f32, id: u16) -> WebNode {
        WebNode {
            pos: ai_sensors_wayfind::Vec3::new(x, y, z),
            flags: ai_sensors_wayfind::WEBF_PEDESTRIAN,
            id,
            width: 80, // 0.8 m corridor width
            packed_desc: 0,
            conns: Vec::new(),
        }
    }

    /// Encodes one `0x38`-byte `AiSegCorner` disk record matching `clusters.seg`.
    fn encode_corner_bytes(
        pos: [f32; 3],
        edges: [[f32; 2]; 2],
        across: [f32; 2],
        radius: f32,
        angle: f32,
        flags: i32,
    ) -> [u8; 0x38] {
        let mut rec = [0u8; 0x38];
        rec[0x00..0x04].copy_from_slice(&pos[0].to_le_bytes());
        rec[0x04..0x08].copy_from_slice(&pos[1].to_le_bytes());
        rec[0x08..0x0c].copy_from_slice(&pos[2].to_le_bytes());
        rec[0x0c..0x10].copy_from_slice(&edges[0][0].to_le_bytes());
        rec[0x10..0x14].copy_from_slice(&edges[0][1].to_le_bytes());
        rec[0x14..0x18].copy_from_slice(&edges[1][0].to_le_bytes());
        rec[0x18..0x1c].copy_from_slice(&edges[1][1].to_le_bytes());
        rec[0x1c..0x20].copy_from_slice(&across[0].to_le_bytes());
        rec[0x20..0x24].copy_from_slice(&across[1].to_le_bytes());
        rec[0x24..0x28].copy_from_slice(&radius.to_le_bytes());
        rec[0x28..0x2c].copy_from_slice(&angle.to_le_bytes());
        rec[0x2c..0x30].copy_from_slice(&flags.to_le_bytes());
        rec
    }

    /// Loads synthetic `clusters.seg` corner records through the real `game_ai_segments::CheckSegClusters` loader.
    fn build_game_segments_with_corners(
        corner_records: &[[u8; 0x38]],
    ) -> game_ai_segments::CheckSegClusters {
        struct SliceIo {
            bytes: Vec<u8>,
            cursor: usize,
        }
        impl game_ai_segments::SegmentsIo for SliceIo {
            type File = ();
            type Error = &'static str;
            fn open(&mut self, _path: &[u8], _archive: bool) -> Result<Option<()>, Self::Error> {
                Ok(Some(()))
            }
            fn read(&mut self, _: &mut (), out: &mut [u8]) -> Result<usize, Self::Error> {
                let n = out.len().min(self.bytes.len().saturating_sub(self.cursor));
                out[..n].copy_from_slice(&self.bytes[self.cursor..self.cursor + n]);
                self.cursor += n;
                Ok(n)
            }
            fn close(&mut self, _: ()) -> Result<(), Self::Error> {
                Ok(())
            }
        }

        let mut file_bytes = b"AISEG-V1.1-JIPO\0".to_vec();
        file_bytes.extend_from_slice(&(corner_records.len() as u32).to_le_bytes());
        for rec in corner_records {
            // 1 special of type 2 (Corner), segment data type 0 (no payload).
            let flags: u32 = (1u32 << 28) | (2u32 << 4);
            file_bytes.extend_from_slice(&flags.to_le_bytes());
            file_bytes.extend_from_slice(&0u32.to_le_bytes()); // unknown_word
            file_bytes.extend_from_slice(&rec[0x00..0x0c]); // segment pos
            file_bytes.extend_from_slice(&0u32.to_le_bytes()); // index count
            file_bytes.extend_from_slice(rec); // 0x38-byte Corner special
        }

        let mut clusters = game_ai_segments::CheckSegClusters::new();
        let mut io = SliceIo {
            bytes: file_bytes,
            cursor: 0,
        };
        assert_eq!(clusters.load(b"test", &mut io), Ok(true));
        clusters
    }

    #[test]
    fn nav_cache_routes_around_wall_obstacle_and_clears_cleanly() {
        // U-shaped WebPath sorted ascending by X around a wall at x = 5, z in [-2, 4].
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0.0, 0));
        web.add_node(make_node(0.0, 0.0, 6.0, 1));
        web.add_node(make_node(10.0, 0.0, 6.0, 2));
        web.add_node(make_node(10.0, 0.0, 0.0, 3));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(1, 2, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(2, 3, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        assert!(web.is_sorted());

        let mut world = WallMockWorld::new(1000);
        world.x_walls.push((5.0, -2.0, 4.0));

        // Direct straight line across the wall is blocked.
        assert!(world.test_line_h(
            to_way_vec3([0.0, 1.0, 0.0]),
            to_way_vec3([10.0, 0.0, 0.0]),
            0,
            0
        ));

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };

        let waypoints = state
            .nav_cache
            .query_shortest_waypoints([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], &world)
            .expect("path around wall should be found");
        assert!(waypoints.len() >= 3);
        assert!(
            waypoints.iter().any(|wp| wp[2] > 4.0),
            "waypoints should route around wall beyond z=4: {waypoints:?}"
        );

        // Hostile at (0,0,0) hears gunshot at (10,0,0) behind the wall and navigates around it.
        let mut tracker = HostileAiTracker::new();
        tracker.register_shooter(HostileCombatant::new(1, [0.0, 0.0, 0.0], 100));
        state.record_player_gunshot([10.0, 0.0, 0.0], 1000);

        let mut events = Vec::new();
        let mut max_z = 0.0_f32;
        for step in 0..55 {
            world.time = 1000 + step * 100;
            let input = NativeAiTickInput {
                dt_ms: 100,
                now_ms: world.time,
                player_pos: [10.0, 0.0, 0.0],
                player_alive: false,
                ..Default::default()
            };
            assert!(state.step_hostiles_native_ai(
                &input,
                &mut tracker,
                &mut events,
                &mut world,
                |_| false,
                |_| true,
                |_, desired| desired,
            ));
            max_z = max_z.max(tracker.shooters()[0].pos[2]);
        }
        assert!(
            max_z > 3.5,
            "hostile should route around wall in +Z (reached max_z={max_z})"
        );
        assert!(
            tracker.shooters()[0].pos[0] > 5.0,
            "hostile should reach far side of wall (pos={:?})",
            tracker.shooters()[0].pos
        );

        state.clear();
        assert!(!state.nav_cache.has_web_path());
        assert!(state.brains.is_empty());
        assert!(state.player_blob_trail.is_empty());
    }

    #[test]
    fn sensors_vision_cone_los_occlusion_gunshot_hearing_4000ms_and_smell_blob() {
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, -30.0, 0));
        web.add_node(make_node(0.0, 0.0, 0.0, 1));
        web.add_node(make_node(0.0, 0.0, 12.0, 2));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(1, 2, ai_sensors_wayfind::WEBF_PEDESTRIAN);

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };

        let mut tracker = HostileAiTracker::new();
        let hostile = HostileCombatant::new(10, [0.0, 0.0, 0.0], 100);
        tracker.register_shooter(hostile);
        // Face directly +Z (`facing_yaw = 0.0`).
        state.set_brain_facing(&hostile, 0.0);

        let mut world = WallMockWorld::new(1000);
        let mut events = Vec::new();

        // 1. Player behind hostile at 15 m (outside 120° cone & outside 4 m 360° radius) -> unseen.
        let behind_far = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 1000,
            player_pos: [0.0, 0.0, -15.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &behind_far,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        assert!(!state.brains[&10].has_visual_los);
        assert_eq!(
            state.brains[&10]
                .sensors
                .has_visual_con(Some(NATIVE_AI_PLAYER_ACTOR_ID)),
            -1
        );

        // 2. Player behind hostile at 3 m (within 4 m 360° awareness) -> seen!
        world.time = 1100;
        let behind_close = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 1100,
            player_pos: [0.0, 0.0, -3.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &behind_close,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        assert!(state.brains[&10].has_visual_los);
        assert!(state.brains[&10]
            .last_sensor_events
            .iter()
            .any(|e| e.event_id == ai_sensors_wayfind::ENTITY_EVENT_SEE));

        // 3. Player moves to +12 m in front with clear LOS (updates blob trail at 1400 ms).
        state.brains.get_mut(&10).unwrap().facing_yaw = 0.0;
        world.time = 1400;
        let front_clear = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 1400,
            player_pos: [0.0, 0.0, 12.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &front_clear,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        assert!(state.brains[&10].has_visual_los);
        assert!(state
            .player_blob_trail
            .last()
            .is_some_and(|&(p, _)| dist_xz(p, [0.0, 0.0, 12.0]) < 0.01));

        // 4. Wall occludes LOS -> cancel_visual_con emits LOST_SIGHT + creates smell blob -> Search!
        world.block_all_h = true;
        world.time = 1500;
        let occluded = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 1500,
            player_pos: [4.0, 0.0, 12.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &occluded,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        let brain = &state.brains[&10];
        assert!(!brain.has_visual_los);
        assert_eq!(
            brain
                .sensors
                .has_visual_con(Some(NATIVE_AI_PLAYER_ACTOR_ID)),
            -1
        );
        assert!(brain
            .last_sensor_events
            .iter()
            .any(|e| e.event_id == ai_sensors_wayfind::ENTITY_EVENT_LOST_SIGHT));
        assert!(
            brain.sensors.has_smell_con(Some(NATIVE_AI_PLAYER_ACTOR_ID)) >= 0,
            "LOS loss must convert latest player AiBlob into a smell contact"
        );
        assert_eq!(brain.active_job, NativeTacticalJob::Search);
        assert!(brain.last_known_target_pos.is_some());

        // 5. Gunshot hearing within 45 m (`ARENA_SOUND_SHOT`) and 4000 ms expiration.
        state.record_player_gunshot([0.0, 0.0, -30.0], 2000);
        world.time = 2050;
        let shot_tick = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 2050,
            player_pos: [0.0, 0.0, -30.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &shot_tick,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        assert!(
            state.brains[&10].sensors.has_sound_con(
                Some(NATIVE_AI_PLAYER_ACTOR_ID),
                ai_sensors_wayfind::ARENA_SOUND_SHOT,
                false,
            ) >= 0
        );
        assert!(state.brains[&10]
            .last_sensor_events
            .iter()
            .any(|e| e.event_id == ai_sensors_wayfind::ENTITY_EVENT_HEAR_SHOT));
        assert_eq!(state.brains[&10].heard_alert_until_ms, 6000);
        assert_eq!(
            state.brains[&10].last_known_target_pos,
            Some([0.0, 0.0, -30.0])
        );

        // Advance past 4000 ms (`2000 + 4000 = 6000 < 6200`) -> `is_hearable` expires sound contact.
        world.time = 6200;
        let expired_tick = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 6200,
            player_pos: [0.0, 0.0, -30.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &expired_tick,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        assert_eq!(
            state.brains[&10].sensors.has_sound_con(
                Some(NATIVE_AI_PLAYER_ACTOR_ID),
                ai_sensors_wayfind::ARENA_SOUND_SHOT,
                false,
            ),
            -1
        );
    }

    #[test]
    fn corner_record_decoding_validation_corner_cover_and_crouch_peek_cycle() {
        // 1. Valid corner at (6, 0, 0) plus two corrupt corners (NaN and negative radius).
        let valid_corner = encode_corner_bytes(
            [6.0, 0.0, 0.0],
            [[-1.0, 0.0], [0.0, 1.0]],
            [-0.707_106_77, -0.707_106_77],
            1.5,
            1.0,
            0,
        );
        let nan_corner = encode_corner_bytes(
            [f32::NAN, 0.0, 0.0],
            [[-1.0, 0.0], [0.0, 1.0]],
            [-0.707_106_77, -0.707_106_77],
            1.5,
            1.0,
            0,
        );
        let neg_radius_corner = encode_corner_bytes(
            [8.0, 0.0, 0.0],
            [[-1.0, 0.0], [0.0, 1.0]],
            [-0.707_106_77, -0.707_106_77],
            -0.5,
            1.0,
            0,
        );

        let raw_clusters =
            build_game_segments_with_corners(&[valid_corner, nan_corner, neg_radius_corner]);
        let decoded = SessionAiNavCache::decode_check_seg_clusters(&raw_clusters);
        assert_eq!(decoded.segments.len(), 1);
        assert_eq!(decoded.segments[0].specials.len(), 1);

        // 2. Build X-sorted WebPath connecting player(0,0,0) - corner(6,0,0.6) - hostile(14,0,0).
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0.0, 0));
        web.add_node(make_node(6.0, 0.0, 0.6, 1));
        web.add_node(make_node(10.0, 0.0, 0.0, 2));
        web.add_node(make_node(14.0, 0.0, 0.0, 3));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(1, 2, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(2, 3, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        assert!(web.is_sorted());

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), decoded),
            ..NativeAiState::default()
        };
        assert_eq!(state.nav_cache.corner_count(), 1);

        let mut tracker = HostileAiTracker::new();
        tracker.register_shooter(HostileCombatant::new(7, [14.0, 0.0, 0.0], 100));

        let mut world = WallMockWorld::new(1000);
        let mut events = Vec::new();

        // First tick acquires corner cover via `find_way_corner_near`.
        let tick0 = NativeAiTickInput {
            dt_ms: 100,
            now_ms: 1000,
            player_pos: [0.0, 0.0, 0.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &tick0,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| true,
            |_, desired| desired,
        ));
        assert_eq!(state.brains[&7].active_job, NativeTacticalJob::CornerFight);
        let hide_pos = from_way_vec3(
            state.brains[&7]
                .active_corner
                .expect("corner cover should be claimed")
                .pos,
        );

        // Advance until hostile reaches the corner hide position.
        let mut now = 1100u32;
        for _ in 0..30 {
            world.time = now;
            let input = NativeAiTickInput {
                dt_ms: 100,
                now_ms: now,
                player_pos: [0.0, 0.0, 0.0],
                ..Default::default()
            };
            state.step_hostiles_native_ai(
                &input,
                &mut tracker,
                &mut events,
                &mut world,
                |_| false,
                |_| true,
                |_, desired| desired,
            );
            now += 100;
            if dist_xz(tracker.shooters()[0].pos, hide_pos) <= WAYPOINT_ARRIVAL_RADIUS_M {
                break;
            }
        }
        assert!(
            dist_xz(tracker.shooters()[0].pos, hide_pos) <= WAYPOINT_ARRIVAL_RADIUS_M,
            "hostile should reach corner cover"
        );

        // Observe full crouch-in-cover -> peek-out -> duck-back cycle.
        let mut saw_crouched_hide = false;
        let mut saw_standing_peek = false;
        for _ in 0..40 {
            world.time = now;
            let input = NativeAiTickInput {
                dt_ms: 100,
                now_ms: now,
                player_pos: [0.0, 0.0, 0.0],
                ..Default::default()
            };
            state.step_hostiles_native_ai(
                &input,
                &mut tracker,
                &mut events,
                &mut world,
                |_| false,
                |_| true,
                |_, desired| desired,
            );
            now += 100;
            let b = &state.brains[&7];
            let s = &tracker.shooters()[0];
            if !b.corner_peeking && s.crouching {
                saw_crouched_hide = true;
            }
            if b.corner_peeking && !s.crouching {
                saw_standing_peek = true;
            }
        }
        assert!(saw_crouched_hide, "expected crouched hide phase at corner");
        assert!(saw_standing_peek, "expected standing peek phase at corner");
    }

    #[test]
    fn beware_cross_fire_dodge_and_low_hp_runaway_retreat() {
        // Linear X-sorted web along +X from 0 to 30 m.
        let mut web = WebPath::new();
        for i in 0..=6 {
            web.add_node(make_node(i as f32 * 5.0, 0.0, 0.0, i as u16));
        }
        for i in 0..6 {
            web.connect_both(
                i as u16,
                (i + 1) as u16,
                ai_sensors_wayfind::WEBF_PEDESTRIAN,
            );
        }

        // Part A: `beware_cross_fire` dodge when player aims straight along +X at healthy hostile.
        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(
                Some(web.clone()),
                CheckSegClusters::default(),
            ),
            ..NativeAiState::default()
        };

        let mut tracker = HostileAiTracker::new();
        tracker.register_shooter(HostileCombatant::new(20, [10.0, 0.0, 0.0], 100));

        let mut world = WallMockWorld::new(500);
        let mut events = Vec::new();
        // Player at (0,0,0) aiming +X (`yaw = PI / 2`) straight at hostile at (10,0,0).
        let aim_tick = NativeAiTickInput {
            dt_ms: 100,
            now_ms: 500,
            player_pos: [0.0, 0.0, 0.0],
            player_yaw: std::f32::consts::FRAC_PI_2,
            player_aiming: true,
            player_weapon_range_m: 45.0,
            player_weapon_spread: 0.0,
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &aim_tick,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |_, desired| desired,
        ));
        assert_eq!(
            state.brains[&20].active_job,
            NativeTacticalJob::StrafeBeware
        );
        assert!(state.brains[&20].strafe_dodge_remaining_ms > 0);
        assert!(
            tracker.shooters()[0].pos[2].abs() > 0.1,
            "crossfire dodge should sidestep perpendicular to +X aim line (pos={:?})",
            tracker.shooters()[0].pos
        );

        // Part B: Low-HP retreat via `find_way_runaway_v1` (Priority 1 overrides combat/dodge).
        let mut flee_state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };
        let mut flee_tracker = HostileAiTracker::new();
        let healthy = HostileCombatant::new(21, [8.0, 0.0, 0.0], 100);
        flee_tracker.register_shooter(healthy);
        flee_state.set_brain_facing(&healthy, -std::f32::consts::FRAC_PI_2);
        // Drop HP to 15 (<= 25% of 100 max HP).
        flee_tracker.update_shooter_pos(21, [8.0, 0.0, 0.0], 15);

        let mut flee_events = Vec::new();
        for step in 0..30 {
            world.time = 1000 + step * 100;
            let input = NativeAiTickInput {
                dt_ms: 100,
                now_ms: world.time,
                player_pos: [0.0, 0.0, 0.0],
                ..Default::default()
            };
            assert!(flee_state.step_hostiles_native_ai(
                &input,
                &mut flee_tracker,
                &mut flee_events,
                &mut world,
                |_| false,
                |_| true,
                |_, desired| desired,
            ));
        }
        assert_eq!(
            flee_state.brains[&21].active_job,
            NativeTacticalJob::RunawayDist
        );
        assert!(
            flee_tracker.shooters()[0].pos[0] > 14.0,
            "low-HP hostile should retreat away from player along web (pos={:?})",
            flee_tracker.shooters()[0].pos
        );
        assert!(
            flee_events.is_empty(),
            "retreating low-HP hostile should prioritize escape over firing"
        );
    }

    #[test]
    fn script_job_guard_and_cutscene_guard_skip_native_ai_steering() {
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0.0, 0));
        web.add_node(make_node(10.0, 0.0, 0.0, 1));
        web.add_node(make_node(20.0, 0.0, 0.0, 2));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(1, 2, ai_sensors_wayfind::WEBF_PEDESTRIAN);

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };

        let mut tracker = HostileAiTracker::new();
        let mut scripted = HostileCombatant::new(1, [15.0, 0.0, 0.0], 100);
        scripted.fire_timer_ms = 0;
        let mut native_npc = HostileCombatant::new(2, [15.0, 0.0, 1.0], 100);
        native_npc.fire_timer_ms = 0;
        tracker.register_shooter(scripted);
        tracker.register_shooter(native_npc);

        let mut world = WallMockWorld::new(1000);
        let mut events = Vec::new();
        state.record_player_gunshot([0.0, 0.0, 0.0], 1000);

        for step in 0..20 {
            world.time = 1000 + step * 100;
            let input = NativeAiTickInput {
                dt_ms: 100,
                now_ms: world.time,
                player_pos: [0.0, 0.0, 0.0],
                player_yaw: std::f32::consts::FRAC_PI_2,
                player_aiming: true,
                ..Default::default()
            };
            assert!(state.step_hostiles_native_ai(
                &input,
                &mut tracker,
                &mut events,
                &mut world,
                |id| id == 1, // Hostile 1 has an active VM script_job / ESCRIPTF_STOPPED!
                |_| true,
                |_, desired| desired,
            ));
        }

        let s1 = tracker.shooters().iter().find(|s| s.id == 1).unwrap();
        assert_eq!(s1.pos, [15.0, 0.0, 0.0]);
        assert!(!s1.alerted);
        assert!(!s1.crouching);
        assert_eq!(s1.shots_fired, 0);
        assert!(state.brains[&1].script_guarded_last_tick);

        let s2 = tracker.shooters().iter().find(|s| s.id == 2).unwrap();
        assert!(s2.alerted);
        assert!(
            s2.pos != [15.0, 0.0, 1.0] || s2.shots_fired > 0,
            "unscripted hostile 2 must remain under native AI control"
        );

        // Cutscene guard must freeze all remaining hostiles too.
        let pos_before_cutscene = s2.pos;
        let shots_before_cutscene = s2.shots_fired;
        let cutscene_input = NativeAiTickInput {
            dt_ms: 200,
            now_ms: 3000,
            player_pos: [0.0, 0.0, 0.0],
            cutscene_active: true,
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &cutscene_input,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| true,
            |_, desired| desired,
        ));
        let s2_after = tracker.shooters().iter().find(|s| s.id == 2).unwrap();
        assert_eq!(s2_after.pos, pos_before_cutscene);
        assert_eq!(s2_after.shots_fired, shots_before_cutscene);
    }

    #[test]
    fn fallback_without_web_path_and_600ms_stuck_detection_blocks_edge() {
        // Without a WebPath, `step_hostiles_native_ai` gracefully returns `false`.
        let mut empty_state = NativeAiState::default();
        let mut tracker = HostileAiTracker::new();
        tracker.register_shooter(HostileCombatant::new(1, [5.0, 0.0, 0.0], 100));
        let mut world = WallMockWorld::new(1000);
        let mut events = Vec::new();
        assert!(!empty_state.step_hostiles_native_ai(
            &NativeAiTickInput::default(),
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| true,
            |_, desired| desired,
        ));

        // 600 ms stuck detection adds a `BlockedCon` and clears active_path for repath.
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0.0, 0));
        web.add_node(make_node(5.0, 0.0, 0.0, 1));
        web.add_node(make_node(10.0, 0.0, 0.0, 2));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(1, 2, ai_sensors_wayfind::WEBF_PEDESTRIAN);

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };
        let mut stuck_tracker = HostileAiTracker::new();
        stuck_tracker.register_shooter(HostileCombatant::new(5, [0.0, 0.0, 0.0], 100));
        state.record_player_gunshot([10.0, 0.0, 0.0], 1000);
        world.block_all_h = true;

        for step in 0..7 {
            world.time = 1000 + step * 100;
            let input = NativeAiTickInput {
                dt_ms: 100,
                now_ms: world.time,
                player_pos: [10.0, 0.0, 0.0],
                ..Default::default()
            };
            // Always pin movement to `cur` so the hostile makes zero progress (stuck!).
            assert!(state.step_hostiles_native_ai(
                &input,
                &mut stuck_tracker,
                &mut events,
                &mut world,
                |_| false,
                |_| false,
                |cur, _| cur,
            ));
        }
        assert!(
            !state.brains[&5].combat.blocked_cons.is_empty(),
            "600 ms without progress must record a BlockedCon via add_blocked_con"
        );
    }

    #[test]
    fn web_path_view_projection_preserves_x_sort_and_wayfind_world_adapter() {
        use crate::mission_components::{
            MissionAllocation, MissionAllocator, MissionComponent, MissionComponentKind,
            MissionMemoryDomain, MissionMemoryDomainId, WebArrayKind, WebPathAllocator,
            WebPathChunk,
        };

        struct TestAlloc {
            domain: MissionMemoryDomainId,
            next: u32,
        }
        impl TestAlloc {
            fn new() -> Self {
                Self {
                    domain: MissionMemoryDomainId::fresh(),
                    next: 0x20000,
                }
            }
            fn alloc(&mut self, len: usize) -> MissionAllocation {
                let id = self.next;
                self.next += (len as u32 + 16).max(32);
                MissionAllocation {
                    domain: self.domain,
                    identity: id,
                    bytes: vec![0u8; len],
                }
            }
        }
        impl MissionMemoryDomain for TestAlloc {
            fn mission_memory_domain(&self) -> MissionMemoryDomainId {
                self.domain
            }
        }
        impl MissionAllocator for TestAlloc {
            type Error = ();
            fn allocate(
                &mut self,
                kind: MissionComponentKind,
            ) -> Result<Option<MissionAllocation>, ()> {
                Ok(Some(self.alloc(kind.allocation_size())))
            }
            fn free(&mut self, _identity: u32) -> Result<(), ()> {
                Ok(())
            }
            fn open_effects_table(&mut self) -> Result<bool, ()> {
                Ok(false)
            }
        }
        impl WebPathAllocator for TestAlloc {
            fn allocate_web_array(
                &mut self,
                _kind: WebArrayKind,
                _elements: u32,
                byte_length: u32,
            ) -> Result<Option<MissionAllocation>, ()> {
                Ok(Some(self.alloc(byte_length as usize)))
            }
        }

        struct SliceChunk<'a> {
            bytes: &'a [u8],
            pos: usize,
        }
        impl WebPathChunk for SliceChunk<'_> {
            type Error = ();
            type Bound = i32;
            fn is_open(&self) -> bool {
                true
            }
            fn is_writing(&self) -> bool {
                false
            }
            fn active_bound(&self) -> Option<i32> {
                Some(self.bytes.len() as i32)
            }
            fn seek_current(&mut self) -> Result<i32, ()> {
                Ok(self.pos as i32)
            }
            fn read_bound(&self, bound: i32) -> Result<i32, ()> {
                Ok(bound)
            }
            fn read_data(&mut self, dst: &mut [u8]) -> Result<usize, ()> {
                let n = dst.len().min(self.bytes.len().saturating_sub(self.pos));
                dst[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            }
        }

        let make_raw_node = |pos: [f32; 3], flags: u16, id: u16, width_cm: u32, conn_count: u8| {
            let mut b = [0u8; 30];
            b[0..4].copy_from_slice(&pos[0].to_le_bytes());
            b[4..8].copy_from_slice(&pos[1].to_le_bytes());
            b[8..12].copy_from_slice(&pos[2].to_le_bytes());
            b[12..14].copy_from_slice(&flags.to_le_bytes());
            b[14..16].copy_from_slice(&id.to_le_bytes());
            b[16..20].copy_from_slice(&width_cm.to_le_bytes());
            b[29] = conn_count;
            b
        };
        let make_raw_conn = |target: u16, flags: u16, dist: f32| {
            let mut c = [0u8; 8];
            c[0..2].copy_from_slice(&target.to_le_bytes());
            c[2..4].copy_from_slice(&flags.to_le_bytes());
            c[4..8].copy_from_slice(&dist.to_le_bytes());
            c
        };

        let ped = ai_sensors_wayfind::WEBF_PEDESTRIAN;
        let mut payload = 0x01ab_cedfu32.to_le_bytes().to_vec();
        payload.extend_from_slice(&2u32.to_le_bytes());
        payload.extend_from_slice(&make_raw_node([-2.0, 0.0, 0.0], ped, 10, 120, 1));
        payload.extend_from_slice(&make_raw_node([8.0, 0.0, 0.0], ped, 11, 120, 1));
        payload.extend_from_slice(&make_raw_conn(1, ped, 10.0));
        payload.extend_from_slice(&make_raw_conn(0, ped, 10.0));

        let mut alloc = TestAlloc::new();
        let comp_alloc = alloc
            .allocate(MissionComponentKind::WebPath)
            .unwrap()
            .unwrap();
        let mut comp =
            MissionComponent::construct(MissionComponentKind::WebPath, comp_alloc).unwrap();
        let mut chunk = SliceChunk {
            bytes: &payload,
            pos: 0,
        };
        comp.load_web_nodes(&mut alloc, &mut chunk).unwrap();

        let empty_segs = game_ai_segments::CheckSegClusters::new();
        let mut cache = SessionAiNavCache::new();
        cache.ensure_initialized(comp.web_path(), &empty_segs);
        assert!(cache.has_web_path());
        let projected = cache.web_path().expect("projected web path");
        assert!(projected.is_sorted());
        assert_eq!(projected.nodes.len(), 2);
        assert!((projected.nodes[0].width_meters() - 1.2).abs() < 1e-5);
        assert_eq!(projected.nodes[0].conns.len(), 1);
        assert_eq!(projected.nodes[0].conns[0].node, 1);

        // Verify `SessionWayfindWorld` over `GameCollision::default()` (empty level = clear rays).
        let collision = GameCollision::default();
        let mut world = SessionWayfindWorld::new(&collision, 2500, 1);
        assert_eq!(world.game_time(), 2500);
        assert!(!world.test_line_v(
            to_way_vec3([-2.0, 0.5, 0.0]),
            to_way_vec3([10.0, 0.0, 0.0]),
            ai_sensors_wayfind::COLF_ALL,
            0,
        ));
        assert!(world.test_line_h(
            ai_sensors_wayfind::Vec3::new(f32::NAN, 0.0, 0.0),
            to_way_vec3([1.0, 0.0, 0.0]),
            ai_sensors_wayfind::COLF_ALL,
            0,
        ));
        let rnd = world.next_rnd();
        assert!((0.0..1.0).contains(&rnd));

        let wps = cache
            .query_shortest_waypoints([-2.0, 0.0, 0.0], [8.0, 0.0, 0.0], &world)
            .expect("projected web should route cleanly");
        assert!(!wps.is_empty());
    }

    #[test]
    fn repath_budget_caps_two_searches_per_tick_and_space_coverage_fans_out_squad() {
        let mut web = WebPath::new();
        for i in 0..=4 {
            web.add_node(make_node(i as f32 * 5.0, 0.0, 0.0, i as u16));
        }
        for i in 0..4 {
            web.connect_both(
                i as u16,
                (i + 1) as u16,
                ai_sensors_wayfind::WEBF_PEDESTRIAN,
            );
        }

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };

        // 4 hostiles searching for a gunshot behind occlusion -> max 2 full WebPath searches on tick 0.
        let mut tracker = HostileAiTracker::new();
        for id in 1..=4 {
            tracker.register_shooter(HostileCombatant::new(id, [0.0, 0.0, id as f32 * 0.2], 100));
        }
        state.record_player_gunshot([20.0, 0.0, 0.0], 1000);
        let mut world = WallMockWorld::new(1000);
        world.block_all_h = true;
        let mut events = Vec::new();
        let tick0 = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 1000,
            player_pos: [20.0, 0.0, 0.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &tick0,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        let paths_tick0 = state
            .brains
            .values()
            .filter(|b| !b.active_path.is_empty())
            .count();
        assert_eq!(
            paths_tick0, MAX_FULL_WEB_SEARCHES_PER_TICK,
            "at most 2 full WebPath searches should execute on tick 0"
        );
        // Searching hostiles should also have their 500 ms repath cooldown armed.
        assert_eq!(state.brains[&1].repath_cooldown_ms, REPATH_COOLDOWN_MS);

        // Next tick fills the remaining 2 hostiles' paths.
        world.time = 1050;
        let tick1 = NativeAiTickInput {
            dt_ms: 50,
            now_ms: 1050,
            player_pos: [20.0, 0.0, 0.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &tick1,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |cur, _| cur,
        ));
        let paths_tick1 = state
            .brains
            .values()
            .filter(|b| !b.active_path.is_empty())
            .count();
        assert_eq!(paths_tick1, 4);

        // Two crowded even-ID hostiles with clear LOS enter `BarricadeCrouchFight` and fan out via `AiSpaceCoverage`.
        state.brains.clear();
        let mut squad_tracker = HostileAiTracker::new();
        squad_tracker.register_shooter(HostileCombatant::new(12, [12.0, 0.0, 0.0], 100));
        squad_tracker.register_shooter(HostileCombatant::new(14, [12.0, 0.0, 0.5], 100));
        world.block_all_h = false;
        world.time = 2000;
        let squad_tick = NativeAiTickInput {
            dt_ms: 200,
            now_ms: 2000,
            player_pos: [0.0, 0.0, 0.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &squad_tick,
            &mut squad_tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| false,
            |_, desired| desired,
        ));
        assert_eq!(
            state.brains[&12].active_job,
            NativeTacticalJob::BarricadeCrouchFight
        );
        assert_eq!(
            state.brains[&14].active_job,
            NativeTacticalJob::BarricadeCrouchFight
        );
        let sep_after = dist_xz(
            squad_tracker.shooters()[0].pos,
            squad_tracker.shooters()[1].pos,
        );
        assert!(
            sep_after > 0.5,
            "AiSpaceCoverage fan-out should increase separation between crowded siblings (sep={sep_after})"
        );
    }

    #[test]
    fn idle_hostile_at_tick_zero_is_not_alerted_without_gunshot() {
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0.0, 0));
        web.add_node(make_node(10.0, 0.0, 0.0, 1));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);

        let mut state = NativeAiState {
            nav_cache: SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default()),
            ..NativeAiState::default()
        };

        let mut tracker = HostileAiTracker::new();
        tracker.register_shooter(HostileCombatant::new(1, [0.0, 0.0, 0.0], 100));
        // Unarmed/low-HP idle hostile must also stay Idle (not RunawayDist) at now_ms == 0.
        let mut unarmed = HostileCombatant::new(2, [2.0, 0.0, 0.0], 10);
        unarmed.weapon_damage = 0;
        tracker.register_shooter(unarmed);

        let mut world = WallMockWorld::new(0);
        world.block_all_h = true;
        let mut events = Vec::new();
        let tick0 = NativeAiTickInput {
            dt_ms: 16,
            now_ms: 0,
            player_pos: [60.0, 0.0, 0.0],
            ..Default::default()
        };
        assert!(state.step_hostiles_native_ai(
            &tick0,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| true,
            |_, desired| desired,
        ));
        assert!(
            !tracker.shooters()[0].alerted,
            "idle hostile at now_ms == 0 with no gunshot must NOT be alerted"
        );
        assert!(
            !tracker.shooters()[1].alerted,
            "idle unarmed hostile at now_ms == 0 with no gunshot must NOT be alerted"
        );
        assert_eq!(state.brains[&1].heard_alert_until_ms, 0);
        assert_eq!(state.brains[&1].active_job, NativeTacticalJob::Idle);
        assert_eq!(state.brains[&2].active_job, NativeTacticalJob::Idle);

        // Once a gunshot IS heard at now_ms == 0 within range, alert activates cleanly.
        state.record_player_gunshot([15.0, 0.0, 0.0], 0);
        assert!(state.step_hostiles_native_ai(
            &tick0,
            &mut tracker,
            &mut events,
            &mut world,
            |_| false,
            |_| true,
            |cur, _| cur,
        ));
        assert!(state.brains[&1].heard_alert_until_ms > 0);
        assert!(tracker.shooters()[0].alerted);
    }

    #[test]
    fn apply_blocked_web_nodes_sets_webf_blocked_on_matching_ids() {
        let mut web = WebPath::new();
        web.add_node(make_node(0.0, 0.0, 0.0, 10));
        web.add_node(make_node(10.0, 0.0, 0.0, 20));
        web.add_node(make_node(20.0, 0.0, 0.0, 30));
        web.connect_both(0, 1, ai_sensors_wayfind::WEBF_PEDESTRIAN);
        web.connect_both(1, 2, ai_sensors_wayfind::WEBF_PEDESTRIAN);

        let mut cache = SessionAiNavCache::from_parts(Some(web), CheckSegClusters::default());
        let mut blocked = BTreeSet::new();
        blocked.insert(20);
        cache.apply_blocked_web_nodes(&blocked);

        let projected = cache.web_path().expect("cached web path");
        assert_eq!(projected.nodes[0].flags & ai_sensors_wayfind::WEBF_BLOCKED, 0);
        assert_ne!(projected.nodes[1].flags & ai_sensors_wayfind::WEBF_BLOCKED, 0);
        assert_eq!(projected.nodes[2].flags & ai_sensors_wayfind::WEBF_BLOCKED, 0);
    }
}
