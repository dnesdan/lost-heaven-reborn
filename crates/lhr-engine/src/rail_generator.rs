//! `C_rail_generator` derived storage and lifecycle/AI ports for the original
//! PC actor (kind 38).
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA 0x596620, Init 0x596690, LoadData 0x596710, vtable VA
//! 0x6259e8, 0x84 bytes (PS2's 0xa0).
//! Reference: mafia-re c894500 `game/vehicles/C_rail_generator.h` and
//! `game/vehicles/C_rail_generator.cpp`:
//! - `C_rail_generator::Init` (GAME RVA 0x196690 / VA 0x596690, `C_rail_generator.cpp:58-62`)
//! - `C_rail_generator::GameInit` (GAME RVA 0x196860 / VA 0x596860, `C_rail_generator.cpp:94-318`)
//! - `C_rail_generator::GameDone` (GAME RVA 0x197a20 / VA 0x597a20, `C_rail_generator.cpp:322-354`)
//! - `C_rail_generator::AI` (GAME RVA 0x197bf0 / VA 0x597bf0, `C_rail_generator.cpp:359-408`)

#![forbid(unsafe_code)]

use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// `C_rail_generator::GameInit` entry, GAME RVA 0x196860 (VA 0x596860).
pub const RAIL_GENERATOR_GAME_INIT_ENTRY: u32 = 0x596860;
/// `C_rail_generator::GameDone` entry, GAME RVA 0x197a20 (VA 0x597a20).
pub const RAIL_GENERATOR_GAME_DONE_ENTRY: u32 = 0x597a20;
/// `C_rail_generator::AI` entry, GAME RVA 0x197bf0 (VA 0x597bf0).
pub const RAIL_GENERATOR_AI_ENTRY: u32 = 0x597bf0;

/// Node ID marking an elevated railway / metro track (`C_rail_generator.cpp:23`).
pub const RAIL_METRO_ID: u32 = 999;
/// `WEBF_STOP` (`game/ai/pathweb.h:45`).
pub const RAIL_WEBF_STOP: u32 = 0x8;
/// `WEBF_ONEWAY` (`game/ai/pathweb.h:29`).
pub const RAIL_WEBF_ONEWAY: u32 = 0x80;
/// `WEBF_SEMAPHORE` (`game/ai/pathweb.h:61`).
pub const RAIL_WEBF_SEMAPHORE: u32 = 0x800;
/// `NEARNODE_NONE` (`game/ai/road_web.h:112`).
pub const RAIL_NEARNODE_NONE: u16 = 0xffff;
/// `NEARNODE_INDEX` (`game/ai/road_web.h:109`).
pub const RAIL_NEARNODE_INDEX: u16 = 0x7fff;
/// `RAILHF_POOLED` (`game/vehicles/C_railway.h:128`).
pub const RAILHF_POOLED: u32 = 0x1;
/// `RAILHF_FREE` (`game/vehicles/C_railway.h:130`).
pub const RAILHF_FREE: u32 = 0x2;
/// `RAILVIS_HIDDEN` (`game/vehicles/C_railway.h:346`).
pub const RAILVIS_HIDDEN: i32 = 3;
/// `RANIM_SED` (`game/vehicles/C_railway.h:103`).
pub const RANIM_SED: i32 = 4;
/// `RANIM_ZEN_SALSEZ` (`game/vehicles/C_railway.h:112`).
pub const RANIM_ZEN_SALSEZ: i32 = 25;

/// Actual untouched allocation bytes of one 0x84-byte rail generator object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailGeneratorSeed {
    pub bytes_00_83: [u8; 0x84],
}

/// Owned rail generator bytes after construction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailGeneratorState {
    bytes: [u8; 0x84],
}

impl RailGeneratorState {
    pub(crate) fn allocation(seed: RailGeneratorSeed) -> Self {
        Self {
            bytes: seed.bytes_00_83,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Original constructor body (`C_rail_generator.cpp:41-49`): base actor
    /// owns vtable/kind; derived defaults live on [`RailGeneratorRuntime`].
    pub(crate) fn complete_constructor(&mut self) {}
}

/// One web-path connection (`C_web_connection`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailWebConnection {
    pub target_node: usize,
    pub flags: u32,
}

/// One web-path node used by rail track discovery and AI traversal.
#[derive(Clone, Debug, PartialEq)]
pub struct RailWebNode {
    pub id: u32,
    pub flags: u32,
    pub pos: [f32; 3],
    pub conns: Vec<RailWebConnection>,
}

/// One road crossing inspected during `C_rail_generator::GameInit` semaphore
/// matching (`C_rail_generator.cpp:221-254`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailRoadCrossing {
    pub pos: [f32; 3],
    pub semaphore: bool,
    pub conns: [u16; 4],
}

/// One `S_rail_track` closed track (`C_rail_generator.h:12-20`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailTrack {
    pub nodes: Vec<usize>,
    pub vehicle: Option<ActorReferenceId>,
    pub metro: bool,
    pub time: u32,
}

/// One `S_rail_human` pooled passenger record (`C_rail_generator.cpp:295-315`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailHumanRecord {
    pub id: u32,
    pub flags: u32,
    pub frame_model: Option<FrameReferenceId>,
    pub should_keep_sitting: u32,
    pub animation_number: i32,
    pub new_animation_number: i32,
}

/// One `S_rail_semaphore` link created during `GameInit`
/// (`C_rail_generator.cpp:250-251`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailSemaphoreLink {
    pub crossing_index: usize,
    pub web_node_index: usize,
}

/// Active camera snapshot read by `C_rail_generator::AI`
/// (`C_rail_generator.cpp:362-375, 422-492`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailCamera {
    pub pos: [f32; 3],
    pub world_pos: [f32; 3],
    pub dir: [f32; 3],
}

/// Owned runtime state for `C_rail_generator` instance fields + static pools
/// (`C_rail_generator.h:55-68`).
#[derive(Clone, Debug, PartialEq)]
pub struct RailGeneratorRuntime {
    /// +0x70 `num_vehicles` (1 from constructor).
    pub num_vehicles: u32,
    /// +0x74 `ai_period` in ms (5000 from constructor).
    pub ai_period: u32,
    /// +0x78 `range` in meters (130.0 from constructor).
    pub range: f32,
    /// +0x80 `ai_timer` in ms.
    pub ai_timer: u32,
    /// Static `max_person_count` (10 from constructor).
    pub max_person_count: u32,
    /// Static `rail_tracks`.
    pub rail_tracks: Vec<RailTrack>,
    /// Static `actor_tram` (holds both trams and metros in Game.exe).
    pub actor_tram: Vec<(ActorReferenceId, FrameReferenceId)>,
    /// Static `actor_metro`.
    pub actor_metro: Vec<(ActorReferenceId, FrameReferenceId)>,
    /// Static `actor_persons`.
    pub actor_persons: Vec<RailHumanRecord>,
    /// `C_railway::semaphores` recorded during `GameInit`.
    pub semaphores: Vec<RailSemaphoreLink>,
}

impl Default for RailGeneratorRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl RailGeneratorRuntime {
    /// Constructor defaults matching `C_rail_generator::C_rail_generator`
    /// (`C_rail_generator.cpp:41-49`).
    pub fn new() -> Self {
        Self {
            num_vehicles: 1,
            ai_period: 5000,
            range: 130.0,
            ai_timer: 0,
            max_person_count: 10,
            rail_tracks: Vec::new(),
            actor_tram: Vec::new(),
            actor_metro: Vec::new(),
            actor_persons: Vec::new(),
            semaphores: Vec::new(),
        }
    }
}

/// World/model/path/traffic boundary for `C_rail_generator::GameInit`.
pub trait RailGeneratorInitBackend {
    /// Acquire a model from `FrmActBuff_GetModel` or create+open from cache.
    fn acquire_model(&mut self, model_name: &str) -> Option<FrameReferenceId>;
    /// Release an unused or rejected model frame.
    fn release_model(&mut self, model: FrameReferenceId);
    /// Set model name and `SetOn(false)`, construct `C_railway`, run
    /// `Init(model)`, set `num_wagons`, and run `GameInit()`. Returns `None`
    /// if `Init` fails (caller releases model).
    fn spawn_railway(
        &mut self,
        model: FrameReferenceId,
        name: &str,
        num_wagons: u32,
    ) -> Option<ActorReferenceId>;
    /// Mutable access to the mission's web-path nodes.
    fn web_nodes_mut(&mut self) -> &mut [RailWebNode];
    /// Read-only access to the mission's road crossings.
    fn road_crossings(&self) -> &[RailRoadCrossing];
    /// Read-only access to the mission's road node positions.
    fn road_node_positions(&self) -> &[[f32; 3]];
    /// Returns the first `ACTOR_TRAFFIC_GENERATOR`'s model list (and marks
    /// `gen->no_range = true`), or `None` if no traffic generator exists.
    fn take_first_traffic_generator_models(&mut self) -> Option<Vec<String>>;
    /// Native `rnd(bound)` in `0..bound`.
    fn rnd_below(&mut self, bound: u32) -> u32;
    /// Returns `"back1"` child property string for `model`, if present.
    fn back1_property(&self, model: FrameReferenceId) -> Option<String>;
    /// Whether `model` is a woman passenger (`S_rail_human::IsWoman`).
    fn is_woman_model(&self, model: FrameReferenceId) -> bool;
    /// Hide `"targetE"` and `"targetN"` child frames, initialize animation
    /// container on `model`, and call `SetAnim(500)`. Returns a unique person id.
    fn init_rail_human(&mut self, model: FrameReferenceId, new_anim: i32) -> u32;
}

/// World/model/actor boundary for `C_rail_generator::GameDone`.
pub trait RailGeneratorDoneBackend {
    /// `tram->GameDone(); tram->GetFrame()->LinkTo(NULL, 0); FrmActBuff_StoreModel(frame); delete tram;`
    fn teardown_tram(&mut self, actor: ActorReferenceId, frame: FrameReferenceId);
    /// `metro->GameDone(); FrmActBuff_StoreModel(frame); delete metro;`
    fn teardown_metro(&mut self, actor: ActorReferenceId, frame: FrameReferenceId);
    /// If `frame_model` is `Some`, unlink & store model; then `person->Done(); delete person;`.
    fn teardown_person(&mut self, person: &RailHumanRecord);
}

/// World/camera/actor boundary for `C_rail_generator::AI`.
pub trait RailGeneratorAiBackend {
    /// Active camera, or `None` when none is set.
    fn active_camera(&self) -> Option<RailCamera>;
    /// Read-only access to the mission's web-path nodes.
    fn web_nodes(&self) -> &[RailWebNode];
    /// Native `rnd()` returning a sample in `[0.0, 1.0)`.
    fn rnd_unit(&mut self) -> f32;
    /// Native `vehicle->GetVisibility()`.
    fn vehicle_visibility(&self, vehicle: ActorReferenceId) -> i32;
    /// Active actors list (`act_mission->GetGame()->GetActiveActors()`).
    fn active_actors_mut(&mut self) -> &mut Vec<ActorReferenceId>;
    /// Native `act_mission->GetGame()->InvalidateActor(actor, false)`.
    fn invalidate_actor(&mut self, actor: ActorReferenceId, flag: bool);
}

fn vec_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec_square(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn vec_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = (vec_square(a) * vec_square(b)).sqrt();
    if denom <= 1e-12 {
        return 0.0;
    }
    (vec_dot(a, b) / denom).clamp(-1.0, 1.0).acos()
}

/// `C_rail_generator::GetNextTrackNode` (`C_rail_generator.cpp:449-459`):
/// last non-`WEBF_ONEWAY` outgoing connection.
fn get_next_track_node(nodes: &[RailWebNode], node_idx: usize) -> Option<usize> {
    let node = nodes.get(node_idx)?;
    let mut next = None;
    for conn in &node.conns {
        if (conn.flags & RAIL_WEBF_ONEWAY) == 0 && conn.target_node < nodes.len() {
            next = Some(conn.target_node);
        }
    }
    next
}

/// `C_rail_generator::GetPrevTrackNode` (`C_rail_generator.cpp:463-473`):
/// last `WEBF_ONEWAY` outgoing connection.
fn get_prev_track_node(nodes: &[RailWebNode], node_idx: usize) -> Option<usize> {
    let node = nodes.get(node_idx)?;
    let mut prev = None;
    for conn in &node.conns {
        if (conn.flags & RAIL_WEBF_ONEWAY) != 0 && conn.target_node < nodes.len() {
            prev = Some(conn.target_node);
        }
    }
    prev
}

/// `C_rail_generator::GetNearFreeTrackIDandNodeInRange`
/// (`C_rail_generator.cpp:417-444`).
fn get_near_free_track_and_node(
    runtime: &RailGeneratorRuntime,
    nodes: &[RailWebNode],
    camera: &RailCamera,
) -> Option<(usize, usize)> {
    let range_sq = runtime.range * runtime.range;
    let mut best_dist = -1.0_f32;
    let mut best: Option<(usize, usize)> = None;
    for (track_idx, track) in runtime.rail_tracks.iter().enumerate() {
        if track.vehicle.is_some() {
            continue;
        }
        for &node_idx in &track.nodes {
            if let Some(node) = nodes.get(node_idx) {
                let dist = vec_square(vec_sub(camera.world_pos, node.pos));
                if dist < range_sq && (best_dist == -1.0 || dist < best_dist) {
                    best_dist = dist;
                    best = Some((track_idx, node_idx));
                }
            }
        }
    }
    best
}

/// `C_rail_generator::GetNodeOutOfRange` (`C_rail_generator.cpp:477-493`).
fn get_node_out_of_range(
    range: f32,
    nodes: &[RailWebNode],
    camera: &RailCamera,
    forward: bool,
    start_node: usize,
) -> Option<usize> {
    let range_sq = range * range;
    let mut cur = if forward {
        get_next_track_node(nodes, start_node)
    } else {
        get_prev_track_node(nodes, start_node)
    };
    let mut steps = 0usize;
    while let Some(idx) = cur {
        if idx == start_node || steps >= nodes.len() {
            break;
        }
        steps += 1;
        let d = vec_sub(camera.pos, nodes[idx].pos);
        if vec_square(d) > range_sq {
            return Some(idx);
        }
        cur = if forward {
            get_next_track_node(nodes, idx)
        } else {
            get_prev_track_node(nodes, idx)
        };
    }
    None
}

/// `C_rail_generator::GetFreeTram` (`C_rail_generator.cpp:497-511`).
fn get_free_tram(runtime: &RailGeneratorRuntime) -> Option<ActorReferenceId> {
    for &(tram, _) in &runtime.actor_tram {
        let in_use = runtime
            .rail_tracks
            .iter()
            .any(|track| track.vehicle == Some(tram));
        if !in_use {
            return Some(tram);
        }
    }
    None
}

/// Original `C_rail_generator::Init`, GAME RVA 0x196690 (VA 0x596690;
/// mafia-re c894500 `game/vehicles/C_rail_generator.cpp:58-62`): stores the
/// frame on the caller-owned `C_actor` base and returns `true`.
pub fn rail_generator_init(frame: u32) -> (u32, bool) {
    (frame, true)
}

/// Original `C_rail_generator::GameInit`, GAME RVA 0x196860 (VA 0x596860;
/// mafia-re c894500 `game/vehicles/C_rail_generator.cpp:94-318`):
///
/// 1. Spawns `num_vehicles` trams (`"salina.i3d"`, `"Salina{i}"`, 0 wagons)
///    and `num_vehicles` metro trains (`"metro.i3d"`, `"metro{i}"`, 1 wagon),
///    pushing both into `actor_tram` exactly as native `Game.exe` does.
/// 2. Builds closed `rail_tracks` starting from `WEBF_STOP` web nodes, marking
///    any track containing node ID `999` as `metro`.
/// 3. Links road crossings with semaphores to the nearest non-metro track node
///    within squared distance `6.0` and heading angle in `(-0.5, 0.5)`,
///    setting `WEBF_SEMAPHORE`.
/// 4. Pools up to `max_person_count` rail passengers from the first
///    `ACTOR_TRAFFIC_GENERATOR`, filtering out models whose `"back1"` property
///    has length > 3 and uppercased byte `[6]` in `'B' | 'D' | 'E'`.
pub fn rail_generator_game_init(
    runtime: &mut RailGeneratorRuntime,
    backend: &mut impl RailGeneratorInitBackend,
) {
    for i in 0..runtime.num_vehicles {
        if let Some(model) = backend.acquire_model("salina.i3d") {
            let name = format!("Salina{i}");
            if let Some(tram) = backend.spawn_railway(model, &name, 0) {
                runtime.actor_tram.push((tram, model));
            } else {
                backend.release_model(model);
            }
        }
    }

    for i in 0..runtime.num_vehicles {
        if let Some(model) = backend.acquire_model("metro.i3d") {
            let name = format!("metro{i}");
            if let Some(train) = backend.spawn_railway(model, &name, 1) {
                runtime.actor_tram.push((train, model));
            } else {
                backend.release_model(model);
            }
        }
    }

    // Track discovery over WEBF_STOP web nodes.
    {
        let nodes = backend.web_nodes_mut();
        let mut pending: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, node)| {
                if (node.flags & RAIL_WEBF_STOP) != 0 {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();

        while !pending.is_empty() {
            let start = pending.remove(0);
            let mut track = RailTrack {
                nodes: vec![start],
                vehicle: None,
                metro: nodes[start].id == RAIL_METRO_ID,
                time: 0,
            };
            let mut cur = get_next_track_node(nodes, start);
            let mut steps = 0usize;
            while let Some(cur_idx) = cur {
                if cur_idx == start {
                    break;
                }
                if steps >= nodes.len() {
                    cur = None;
                    break;
                }
                steps += 1;
                if nodes[cur_idx].id == RAIL_METRO_ID {
                    track.metro = true;
                }
                track.nodes.push(cur_idx);
                if nodes[cur_idx].flags == RAIL_WEBF_STOP {
                    if let Some(pos) = pending.iter().position(|&idx| idx == cur_idx) {
                        pending.remove(pos);
                    }
                }
                cur = get_next_track_node(nodes, cur_idx);
            }
            if cur == Some(start) {
                runtime.rail_tracks.push(track);
            }
        }
    }

    // Semaphore matching for non-metro tracks.
    let crossings: Vec<RailRoadCrossing> = backend.road_crossings().to_vec();
    let road_nodes: Vec<[f32; 3]> = backend.road_node_positions().to_vec();
    {
        let web_nodes = backend.web_nodes_mut();
        for track in &runtime.rail_tracks {
            if track.metro || track.nodes.is_empty() {
                continue;
            }
            for (c_idx, crossing) in crossings.iter().enumerate() {
                if !crossing.semaphore {
                    continue;
                }
                for &cn in &crossing.conns {
                    if cn == RAIL_NEARNODE_NONE {
                        continue;
                    }
                    let rn_idx = usize::from(cn & RAIL_NEARNODE_INDEX);
                    let rn_pos = match road_nodes.get(rn_idx) {
                        Some(&p) => p,
                        None => continue,
                    };
                    let mut best_idx = track.nodes[0];
                    let mut best_len = vec_square(vec_sub(rn_pos, web_nodes[best_idx].pos));
                    for &node_idx in &track.nodes {
                        let len = vec_square(vec_sub(rn_pos, web_nodes[node_idx].pos));
                        if best_len > len {
                            best_len = len;
                            best_idx = node_idx;
                        }
                    }
                    if let Some(prev_idx) = get_prev_track_node(web_nodes, best_idx) {
                        let angle = vec_angle_to(
                            vec_sub(crossing.pos, rn_pos),
                            vec_sub(web_nodes[best_idx].pos, web_nodes[prev_idx].pos),
                        );
                        if best_len < 6.0 && angle > -0.5 && angle < 0.5 {
                            web_nodes[best_idx].flags |= RAIL_WEBF_SEMAPHORE;
                            runtime.semaphores.push(RailSemaphoreLink {
                                crossing_index: c_idx,
                                web_node_index: best_idx,
                            });
                        }
                    }
                }
            }
        }
    }

    // Pooled rail passengers from the first traffic generator.
    if let Some(models) = backend.take_first_traffic_generator_models() {
        if !models.is_empty() {
            for _ in 0..runtime.max_person_count {
                let pick = (backend.rnd_below(models.len() as u32) as usize) % models.len();
                let model = match backend.acquire_model(&models[pick]) {
                    Some(m) => m,
                    None => continue,
                };
                if let Some(prop) = backend.back1_property(model) {
                    if prop.len() > 3 {
                        let upper = prop.to_ascii_uppercase();
                        if matches!(upper.as_bytes().get(6), Some(b'B' | b'D' | b'E')) {
                            backend.release_model(model);
                            continue;
                        }
                    }
                }
                let should_keep_sitting = backend.rnd_below(3);
                let new_anim = if backend.is_woman_model(model) {
                    RANIM_ZEN_SALSEZ + (backend.rnd_below(2) as i32)
                } else {
                    RANIM_SED
                };
                let id = backend.init_rail_human(model, new_anim);
                runtime.actor_persons.push(RailHumanRecord {
                    id,
                    flags: RAILHF_FREE | RAILHF_POOLED,
                    frame_model: Some(model),
                    should_keep_sitting,
                    animation_number: -1,
                    new_animation_number: new_anim,
                });
            }
        }
    }
}

/// Original `C_rail_generator::GameDone`, GAME RVA 0x197a20 (VA 0x597a20;
/// mafia-re c894500 `game/vehicles/C_rail_generator.cpp:322-354`):
/// clears `rail_tracks`, tears down and clears `actor_tram`, `actor_metro`,
/// and `actor_persons` in exact native order.
pub fn rail_generator_game_done(
    runtime: &mut RailGeneratorRuntime,
    backend: &mut impl RailGeneratorDoneBackend,
) {
    runtime.rail_tracks.clear();

    for &(actor, frame) in &runtime.actor_tram {
        backend.teardown_tram(actor, frame);
    }
    runtime.actor_tram.clear();

    for &(actor, frame) in &runtime.actor_metro {
        backend.teardown_metro(actor, frame);
    }
    runtime.actor_metro.clear();

    for person in &runtime.actor_persons {
        backend.teardown_person(person);
    }
    runtime.actor_persons.clear();
}

/// Original `C_rail_generator::AI`, GAME RVA 0x197bf0 (VA 0x597bf0; mafia-re
/// c894500 `game/vehicles/C_rail_generator.cpp:359-408`):
///
/// 1. Advances `ai_timer += time_ms`. When `ai_timer > ai_period` and an
///    active camera exists, subtracts `ai_period`, finds the nearest free track
///    with a node inside `range`, picks a travel direction relative to camera
///    forward (randomly flipped with 50% probability), verifies a node out of
///    camera range exists on that track, and assigns a free tram to it.
/// 2. For every track currently holding a vehicle: if the vehicle is
///    `RAILVIS_HIDDEN` and `track.time > ai_period`, invalidates and removes it
///    from the active actors list and clears the track's vehicle/time; then
///    adds `time_ms` to `track.time`.
pub fn rail_generator_ai(
    runtime: &mut RailGeneratorRuntime,
    time_ms: u32,
    backend: &mut impl RailGeneratorAiBackend,
) {
    runtime.ai_timer = runtime.ai_timer.wrapping_add(time_ms);
    if runtime.ai_timer > runtime.ai_period {
        if let Some(camera) = backend.active_camera() {
            runtime.ai_timer -= runtime.ai_period;
            let nodes_snapshot: Vec<RailWebNode> = backend.web_nodes().to_vec();
            if let Some((track_idx, node_idx)) =
                get_near_free_track_and_node(runtime, &nodes_snapshot, &camera)
            {
                if let Some(next_idx) = get_next_track_node(&nodes_snapshot, node_idx) {
                    let dir = vec_sub(nodes_snapshot[next_idx].pos, nodes_snapshot[node_idx].pos);
                    let dot_pos = vec_dot(camera.dir, dir) > 0.0;
                    let forward = if backend.rnd_unit() < 0.5 {
                        !dot_pos
                    } else {
                        dot_pos
                    };
                    if get_node_out_of_range(
                        runtime.range,
                        &nodes_snapshot,
                        &camera,
                        forward,
                        node_idx,
                    )
                    .is_some()
                    {
                        if let Some(tram) = get_free_tram(runtime) {
                            runtime.rail_tracks[track_idx].time = 0;
                            runtime.rail_tracks[track_idx].vehicle = Some(tram);
                        }
                    }
                }
            }
        }
    }

    for track in &mut runtime.rail_tracks {
        if let Some(vehicle) = track.vehicle {
            if backend.vehicle_visibility(vehicle) == RAILVIS_HIDDEN
                && track.time > runtime.ai_period
            {
                let found_pos = backend
                    .active_actors_mut()
                    .iter()
                    .position(|&actor| actor == vehicle);
                if let Some(pos) = found_pos {
                    backend.invalidate_actor(vehicle, false);
                    backend.active_actors_mut().remove(pos);
                    track.vehicle = None;
                    track.time = 0;
                }
            }
            track.time = track.time.wrapping_add(time_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn actor(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    fn frame(id: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(id)
    }

    struct MockInitBackend {
        next_model: u32,
        next_actor: u32,
        next_person: u32,
        web_nodes: Vec<RailWebNode>,
        crossings: Vec<RailRoadCrossing>,
        road_nodes: Vec<[f32; 3]>,
        traffic_models: Option<Vec<String>>,
        back1_props: HashMap<FrameReferenceId, String>,
        women_models: Vec<FrameReferenceId>,
        spawned: Vec<(String, u32)>,
        released: Vec<FrameReferenceId>,
        rnd_seq: Vec<u32>,
        rnd_idx: usize,
    }

    impl MockInitBackend {
        fn new() -> Self {
            Self {
                next_model: 100,
                next_actor: 1,
                next_person: 1,
                web_nodes: Vec::new(),
                crossings: Vec::new(),
                road_nodes: Vec::new(),
                traffic_models: None,
                back1_props: HashMap::new(),
                women_models: Vec::new(),
                spawned: Vec::new(),
                released: Vec::new(),
                rnd_seq: vec![0, 1, 0, 2],
                rnd_idx: 0,
            }
        }
    }

    impl RailGeneratorInitBackend for MockInitBackend {
        fn acquire_model(&mut self, _model_name: &str) -> Option<FrameReferenceId> {
            let f = frame(self.next_model);
            self.next_model += 1;
            Some(f)
        }

        fn release_model(&mut self, model: FrameReferenceId) {
            self.released.push(model);
        }

        fn spawn_railway(
            &mut self,
            _model: FrameReferenceId,
            name: &str,
            num_wagons: u32,
        ) -> Option<ActorReferenceId> {
            self.spawned.push((name.to_string(), num_wagons));
            let a = actor(self.next_actor);
            self.next_actor += 1;
            Some(a)
        }

        fn web_nodes_mut(&mut self) -> &mut [RailWebNode] {
            &mut self.web_nodes
        }

        fn road_crossings(&self) -> &[RailRoadCrossing] {
            &self.crossings
        }

        fn road_node_positions(&self) -> &[[f32; 3]] {
            &self.road_nodes
        }

        fn take_first_traffic_generator_models(&mut self) -> Option<Vec<String>> {
            self.traffic_models.take()
        }

        fn rnd_below(&mut self, bound: u32) -> u32 {
            if bound == 0 {
                return 0;
            }
            let v = self.rnd_seq[self.rnd_idx % self.rnd_seq.len()];
            self.rnd_idx += 1;
            v % bound
        }

        fn back1_property(&self, model: FrameReferenceId) -> Option<String> {
            self.back1_props.get(&model).cloned()
        }

        fn is_woman_model(&self, model: FrameReferenceId) -> bool {
            self.women_models.contains(&model)
        }

        fn init_rail_human(&mut self, _model: FrameReferenceId, _new_anim: i32) -> u32 {
            let id = self.next_person;
            self.next_person += 1;
            id
        }
    }

    #[derive(Default)]
    struct MockDoneBackend {
        events: Vec<String>,
    }

    impl RailGeneratorDoneBackend for MockDoneBackend {
        fn teardown_tram(&mut self, a: ActorReferenceId, f: FrameReferenceId) {
            self.events
                .push(format!("tram:{}:{}", a.identity(), f.identity()));
        }

        fn teardown_metro(&mut self, a: ActorReferenceId, f: FrameReferenceId) {
            self.events
                .push(format!("metro:{}:{}", a.identity(), f.identity()));
        }

        fn teardown_person(&mut self, person: &RailHumanRecord) {
            self.events.push(format!("person:{}", person.id));
        }
    }

    struct MockAiBackend {
        camera: Option<RailCamera>,
        nodes: Vec<RailWebNode>,
        rnd_val: f32,
        visibility: HashMap<ActorReferenceId, i32>,
        active_actors: Vec<ActorReferenceId>,
        invalidated: Vec<(ActorReferenceId, bool)>,
    }

    impl RailGeneratorAiBackend for MockAiBackend {
        fn active_camera(&self) -> Option<RailCamera> {
            self.camera
        }

        fn web_nodes(&self) -> &[RailWebNode] {
            &self.nodes
        }

        fn rnd_unit(&mut self) -> f32 {
            self.rnd_val
        }

        fn vehicle_visibility(&self, vehicle: ActorReferenceId) -> i32 {
            self.visibility.get(&vehicle).copied().unwrap_or(0)
        }

        fn active_actors_mut(&mut self) -> &mut Vec<ActorReferenceId> {
            &mut self.active_actors
        }

        fn invalidate_actor(&mut self, a: ActorReferenceId, flag: bool) {
            self.invalidated.push((a, flag));
        }
    }

    #[test]
    fn constructor_stores_no_derived_words() {
        let mut state = RailGeneratorState::allocation(RailGeneratorSeed {
            bytes_00_83: [0xaa; 0x84],
        });
        state.complete_constructor();
        assert_eq!(state.bytes, [0xaa; 0x84]);
        assert_eq!(state.bytes(), &[0xaa; 0x84]);
    }

    #[test]
    fn rva_196690_init_publishes_frame_and_true() {
        assert_eq!(rail_generator_init(0), (0, true));
        assert_eq!(rail_generator_init(0x1234), (0x1234, true));
        assert_eq!(rail_generator_init(u32::MAX), (u32::MAX, true));
    }

    #[test]
    fn rva_196860_game_init_builds_vehicles_tracks_semaphores_and_passengers() {
        // C_rail_generator::GameInit GAME RVA 0x196860 (VA 0x596860), mafia-re
        // c894500 game/vehicles/C_rail_generator.cpp:94-318.
        assert_eq!(RAIL_GENERATOR_GAME_INIT_ENTRY, 0x596860);
        let mut runtime = RailGeneratorRuntime::new();
        runtime.num_vehicles = 1;
        runtime.max_person_count = 2;

        let mut backend = MockInitBackend::new();
        // Closed 2-node tram loop (0 <-> 1) plus 2-node metro loop (2 <-> 3, node 3 has id 999).
        backend.web_nodes = vec![
            RailWebNode {
                id: 10,
                flags: RAIL_WEBF_STOP,
                pos: [0.0, 0.0, 0.0],
                conns: vec![
                    RailWebConnection {
                        target_node: 1,
                        flags: 0,
                    },
                    RailWebConnection {
                        target_node: 1,
                        flags: RAIL_WEBF_ONEWAY,
                    },
                ],
            },
            RailWebNode {
                id: 11,
                flags: 0,
                pos: [10.0, 0.0, 0.0],
                conns: vec![
                    RailWebConnection {
                        target_node: 0,
                        flags: 0,
                    },
                    RailWebConnection {
                        target_node: 0,
                        flags: RAIL_WEBF_ONEWAY,
                    },
                ],
            },
            RailWebNode {
                id: 20,
                flags: RAIL_WEBF_STOP,
                pos: [50.0, 10.0, 0.0],
                conns: vec![RailWebConnection {
                    target_node: 3,
                    flags: 0,
                }],
            },
            RailWebNode {
                id: RAIL_METRO_ID,
                flags: RAIL_WEBF_STOP,
                pos: [60.0, 10.0, 0.0],
                conns: vec![RailWebConnection {
                    target_node: 2,
                    flags: 0,
                }],
            },
        ];
        // Semaphore crossing aligned with segment 0 -> 1 at node 1.
        backend.road_nodes = vec![[10.0, 0.0, 0.5]];
        backend.crossings = vec![RailRoadCrossing {
            pos: [15.0, 0.0, 0.5],
            semaphore: true,
            conns: [
                0,
                RAIL_NEARNODE_NONE,
                RAIL_NEARNODE_NONE,
                RAIL_NEARNODE_NONE,
            ],
        }];
        backend.traffic_models = Some(vec!["civ01.i3d".to_string()]);
        // Model 102 (first passenger) rejected via back1[6] == 'b', model 103 accepted as woman.
        backend
            .back1_props
            .insert(frame(102), "012345b".to_string());
        backend.women_models.push(frame(103));

        rail_generator_game_init(&mut runtime, &mut backend);

        assert_eq!(
            backend.spawned,
            vec![("Salina0".to_string(), 0), ("metro0".to_string(), 1)]
        );
        assert_eq!(runtime.actor_tram.len(), 2);
        assert!(runtime.actor_metro.is_empty());
        assert_eq!(runtime.rail_tracks.len(), 2);
        assert!(!runtime.rail_tracks[0].metro);
        assert_eq!(runtime.rail_tracks[0].nodes, vec![0, 1]);
        assert!(runtime.rail_tracks[1].metro);
        assert_eq!(runtime.rail_tracks[1].nodes, vec![2, 3]);
        assert_eq!(
            runtime.semaphores,
            vec![RailSemaphoreLink {
                crossing_index: 0,
                web_node_index: 1,
            }]
        );
        assert_ne!(backend.web_nodes[1].flags & RAIL_WEBF_SEMAPHORE, 0);
        assert_eq!(backend.released, vec![frame(102)]);
        assert_eq!(runtime.actor_persons.len(), 1);
        assert_eq!(runtime.actor_persons[0].flags, RAILHF_FREE | RAILHF_POOLED);
        assert_eq!(runtime.actor_persons[0].frame_model, Some(frame(103)));
        assert!(
            runtime.actor_persons[0].new_animation_number == RANIM_ZEN_SALSEZ
                || runtime.actor_persons[0].new_animation_number == RANIM_ZEN_SALSEZ + 1
        );
    }

    #[test]
    fn rva_197a20_game_done_tears_down_all_pools_in_order() {
        // C_rail_generator::GameDone GAME RVA 0x197a20 (VA 0x597a20), mafia-re
        // c894500 game/vehicles/C_rail_generator.cpp:322-354.
        assert_eq!(RAIL_GENERATOR_GAME_DONE_ENTRY, 0x597a20);
        let mut runtime = RailGeneratorRuntime::new();
        runtime.rail_tracks.push(RailTrack {
            nodes: vec![0, 1],
            vehicle: None,
            metro: false,
            time: 0,
        });
        runtime.actor_tram.push((actor(1), frame(10)));
        runtime.actor_metro.push((actor(2), frame(20)));
        runtime.actor_persons.push(RailHumanRecord {
            id: 7,
            flags: RAILHF_FREE | RAILHF_POOLED,
            frame_model: Some(frame(30)),
            should_keep_sitting: 1,
            animation_number: -1,
            new_animation_number: RANIM_SED,
        });

        let mut backend = MockDoneBackend::default();
        rail_generator_game_done(&mut runtime, &mut backend);
        assert!(runtime.rail_tracks.is_empty());
        assert!(runtime.actor_tram.is_empty());
        assert!(runtime.actor_metro.is_empty());
        assert!(runtime.actor_persons.is_empty());
        assert_eq!(backend.events, vec!["tram:1:10", "metro:2:20", "person:7"]);
    }

    #[test]
    fn rva_197bf0_ai_assigns_free_tram_and_despawns_hidden_vehicle() {
        // C_rail_generator::AI GAME RVA 0x197bf0 (VA 0x597bf0), mafia-re
        // c894500 game/vehicles/C_rail_generator.cpp:359-408.
        assert_eq!(RAIL_GENERATOR_AI_ENTRY, 0x597bf0);
        let mut runtime = RailGeneratorRuntime::new();
        runtime.ai_period = 100;
        runtime.range = 50.0;
        runtime.actor_tram.push((actor(7), frame(70)));
        runtime.rail_tracks.push(RailTrack {
            nodes: vec![0, 1],
            vehicle: None,
            metro: false,
            time: 0,
        });

        let mut backend = MockAiBackend {
            camera: Some(RailCamera {
                pos: [0.0, 0.0, 0.0],
                world_pos: [0.0, 0.0, 0.0],
                dir: [1.0, 0.0, 0.0],
            }),
            nodes: vec![
                RailWebNode {
                    id: 1,
                    flags: RAIL_WEBF_STOP,
                    pos: [10.0, 0.0, 0.0],
                    conns: vec![
                        RailWebConnection {
                            target_node: 1,
                            flags: 0,
                        },
                        RailWebConnection {
                            target_node: 1,
                            flags: RAIL_WEBF_ONEWAY,
                        },
                    ],
                },
                RailWebNode {
                    id: 2,
                    flags: 0,
                    pos: [200.0, 0.0, 0.0], // outside range 50.0
                    conns: vec![
                        RailWebConnection {
                            target_node: 0,
                            flags: 0,
                        },
                        RailWebConnection {
                            target_node: 0,
                            flags: RAIL_WEBF_ONEWAY,
                        },
                    ],
                },
            ],
            rnd_val: 0.75,
            visibility: HashMap::new(),
            active_actors: vec![actor(7)],
            invalidated: Vec::new(),
        };

        // Tick 1: ai_timer reaches 120 > 100 -> subtracts 100 (=20), assigns actor(7), then adds 120 to track.time.
        rail_generator_ai(&mut runtime, 120, &mut backend);
        assert_eq!(runtime.ai_timer, 20);
        assert_eq!(runtime.rail_tracks[0].vehicle, Some(actor(7)));
        assert_eq!(runtime.rail_tracks[0].time, 120);

        // Tick 2: mark actor(7) hidden; track.time (120) > ai_period (100) -> invalidates and removes from active_actors.
        backend.visibility.insert(actor(7), RAILVIS_HIDDEN);
        rail_generator_ai(&mut runtime, 10, &mut backend);
        assert_eq!(runtime.rail_tracks[0].vehicle, None);
        assert_eq!(runtime.rail_tracks[0].time, 10);
        assert!(backend.active_actors.is_empty());
        assert_eq!(backend.invalidated, vec![(actor(7), false)]);
    }
}
