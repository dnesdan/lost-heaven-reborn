//! Live gameplay wiring for all 39 M62-A setpiece, chapter, and mode opcodes:
//! - All 20 [`SetpieceOpKind`] variants in [`RuntimeEffect::SetpieceOp`]
//! - [`RuntimeEffect::SetNpcKillEvent`] NPC death listeners
//! - [`RuntimeEffect::RemoteRegisterWrite`] cross-script register mutations
//! - Shared per-dispatch [`M62LookupBridge`] backing all M62-A
//!   [`crate::original_program::RuntimeLookupWorld`] queries with intra-block
//!   coherence and zero-leak frame/state teardown.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::TAU;
use std::rc::Rc;

use super::super::game_tick::script_vehicle::ScriptVehicleOwners;
use super::super::game_tick::{GameplayInputState, BASE_BLOCK_STREAM_RADIUS_M};
use super::super::MissionLoadSession;
use super::{push_capped, MissionScriptTickState};
use crate::actor_world::{
    live_frame_key, ActorPhase, ActorProgramKind, ActorVtable, ActorWorld, ACTSTATE_ACTIVE,
    ACTSTATE_NONE,
};
use crate::airplane_actor::{
    AIRPLANE_INDF_REFULLING, AIRPLANE_STATE_FLYING, AIRPLANE_STATE_STANDING,
};
use crate::car_actor_methods::MAT_WATER_DEATH;
use crate::collision_queries::COLLHF_DISABLED;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::{frm_wmat_valid, FrameKey};
use crate::game_collision::DynamicCollisionKey;
use crate::game_housekeeping::{BoxPlacementRef, GameInlineState};
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER};
use crate::indicators::IndicatorsState;
use crate::model_loading::ModelArena;
use crate::native_transform::SQuat;
use crate::original_program::{
    CProgram, RemoteRegisterValue, RuntimeEffect, RuntimeStage, SetpieceOpKind, SetpieceTarget,
};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// Original frame transform, visibility, and parent recorded before any M62-D
/// setpiece mutates a scene frame, restored verbatim on teardown for zero leaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedM62FrameTransform {
    pub frame: FrameKey,
    pub orig_pos: [f32; 3],
    pub orig_rot: SQuat,
    pub orig_on: u32,
    pub orig_parent: Option<FrameKey>,
}

/// Live scripted state for one `C_airplane` actor (`AIRPLANE_START` / `START2` /
/// `AIRPLANESHOWDAMAGE` / `AIRPLANE_ISDESTROYED`).
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptAirplaneState {
    pub actor: ActorReferenceId,
    pub state: i32,
    pub mode: i32,
    pub speed_mps: f32,
    pub target_speed_mps: f32,
    pub show_damage: bool,
    pub engine_energy_left: f32,
    pub engine_energy_right: f32,
    pub destroyed: bool,
    pub propeller_angle_rad: f32,
    pub current_node: Option<usize>,
}

impl ScriptAirplaneState {
    fn new(actor: ActorReferenceId) -> Self {
        Self {
            actor,
            state: AIRPLANE_STATE_STANDING,
            mode: 0,
            speed_mps: 0.0,
            target_speed_mps: 25.0,
            show_damage: false,
            engine_energy_left: 400.0,
            engine_energy_right: 400.0,
            destroyed: false,
            propeller_angle_rad: 0.0,
            current_node: None,
        }
    }

    pub fn damage_progress(&self) -> f32 {
        let total = (self.engine_energy_left.max(0.0) + self.engine_energy_right.max(0.0)) / 800.0;
        if total.is_finite() {
            total.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// Live scripted state for one `C_wagon` actor (`WAGON_SETEVENT` /
/// `WAGON_GETLASTNODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScriptWagonState {
    pub wagon: ActorReferenceId,
    pub event_target: Option<ActorReferenceId>,
    pub event_id: i32,
    pub last_node: i32,
    pub initial_node: Option<i32>,
    pub target_node: Option<i32>,
    pub event_fired: bool,
}

/// Saved dynamic collider state for an actor hidden/retired by `ACTOR_DELETE`,
/// restored verbatim on teardown for zero-leak invariants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedDeletedActorColliders {
    pub actor: ActorReferenceId,
    pub car_dyn_colls_on: Option<(bool, bool)>,
    pub human_colls_active: Option<bool>,
    pub objects: Vec<(DynamicCollisionKey, u32, bool, bool)>,
}

/// Live boarding binding for an entity NPC riding a `C_railway` tram
/// (`ENEMY_USE_RAILWAY` / `ENEMY_EXIT_RAILWAY`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityRailwayRide {
    pub entity: ActorReferenceId,
    pub railway: ActorReferenceId,
    pub local_offset: [f32; 3],
    pub orig_parent: Option<FrameKey>,
}

/// Active entity box-approach order (`ENEMY_BOX_GOTO`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityBoxGotoOrder {
    pub entity: ActorReferenceId,
    pub group_id: i32,
    pub target_frame: Option<FrameReferenceId>,
    pub stop_dist: f32,
}

/// Frame bound onto a vehicle via `SETMODELTOCAR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarBoundModel {
    pub frame: FrameReferenceId,
    pub car: Option<ActorReferenceId>,
    pub car_frame: Option<FrameKey>,
}

/// Human mounted in a truck cargo bed via `HUMAN_ENTERTOTRUCK`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TruckCargoRider {
    pub human: ActorReferenceId,
    pub truck: ActorReferenceId,
    pub orig_parent: Option<FrameKey>,
    pub orig_pos: [f32; 3],
}

/// Steamboat / rocking camera swing state controlled by `CAMERA_SETSWING`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraSwingState {
    pub enabled: bool,
    pub amplitude: f32,
    pub reference_frame: Option<FrameReferenceId>,
    pub phase_rad: f32,
}

/// Registered `SETNPCKILLEVENT` listener fired when a matching NPC dies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpcKillEventListener {
    pub listener_actor: ActorReferenceId,
    pub event_id: i32,
    pub name_pattern: String,
}

/// Persistent M62-D setpiece, chapter, and mode runtime state stored on
/// [`MissionScriptTickState`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct M62SetpieceState {
    /// Active scripted airplanes keyed by actor identity.
    pub airplanes: BTreeMap<u32, ScriptAirplaneState>,
    /// Active scripted wagons keyed by actor identity.
    pub wagons: BTreeMap<u32, ScriptWagonState>,
    /// Entities currently riding a `C_railway` tram, keyed by entity identity.
    pub railway_riders: BTreeMap<u32, EntityRailwayRide>,
    /// Active `ENEMY_BOX_GOTO` approach orders keyed by entity identity.
    pub box_orders: BTreeMap<u32, EntityBoxGotoOrder>,
    /// Logical carried box group per entity/human (`Some(group_id)` while carrying).
    pub entity_carried_boxes: BTreeMap<u32, Option<i32>>,
    /// Placed boxes temporarily hidden while carried by an entity NPC (restored on teardown).
    pub hidden_placed_boxes: Vec<BoxPlacementRef>,
    /// Crate counts loaded onto trucks/cars keyed by `(car_identity, group_id)`.
    pub car_box_counts: BTreeMap<(u32, i32), i32>,
    /// Vehicle seat door open fractions (`0.0..=1.0`) keyed by `(car_identity, seat)`.
    pub car_door_open: BTreeMap<(u32, i32), f32>,
    /// Vehicle special collision flags (`CAR_SETSPECCOLL`) keyed by car identity.
    pub car_spec_colls: BTreeMap<u32, bool>,
    /// Model frames bound to vehicles via `SETMODELTOCAR`.
    pub car_bound_models: Vec<CarBoundModel>,
    /// Humans mounted inside truck cargo beds (`HUMAN_ENTERTOTRUCK`) keyed by human identity.
    pub truck_riders: BTreeMap<u32, TruckCargoRider>,
    /// Live camera swing amplitude and phase (`CAMERA_SETSWING`).
    pub camera_swing: CameraSwingState,
    /// Registered player water-fall callback `(recipient_actor, event_id)` (`SETPLAYERWFALLEVENT`).
    pub player_wfall_event: Option<(ActorReferenceId, i32)>,
    /// Number of times `player_wfall_event` fired during this session.
    pub player_wfall_fired_count: u32,
    /// Drawbridges shut down / frozen via `BRIDGE_SHUTDOWN`, keyed by bridge identity.
    pub shutdown_bridges: BTreeMap<u32, bool>,
    /// Actors hidden/retired via `ACTOR_DELETE`, keyed by actor identity.
    pub deleted_actors: BTreeSet<u32>,
    /// Logical/resolved actor duplicates `(source, duplicate, plain_actor)` from `ACTOR_DUPLICATE`.
    pub duplicated_actors: Vec<(ActorReferenceId, ActorReferenceId, bool)>,
    /// Latch set by `M7_ZASTAVZKURVENEPOLISE` halting motorized police spawns/pursuits.
    pub m7_police_stopped: bool,
    /// Cumulative `CITYCACHING_TICK` calls observed in this mission.
    pub city_caching_ticks: u32,
    /// Pending incremental `cache.bin` streaming steps to run outside the PC24 scope.
    pub pending_city_caching_steps: u32,
    /// Freeride taxi passenger mode flag (`TAXIDRIVER_ENABLE`).
    pub taxi_driver_enabled: bool,
    /// Active `SETNPCKILLEVENT` listeners.
    pub npc_kill_events: Vec<NpcKillEventListener>,
    /// Fired `SETNPCKILLEVENT` deliveries `(listener, event_id, victim)` (capped).
    pub fired_npc_kill_events: Vec<(ActorReferenceId, i32, ActorReferenceId)>,
    /// Optional explicitly tagged telephone frame identities for `FRAMEISTELEPHONE`.
    pub telephone_frames: BTreeSet<u32>,
    /// Original transforms/parents/visibility of every scene frame mutated by M62-D
    /// setpieces, restored verbatim on teardown for zero leaks.
    pub saved_frames: Vec<SavedM62FrameTransform>,
    /// Saved dynamic collider states disabled by `ACTOR_DELETE`, restored on teardown.
    pub saved_deleted_actor_colliders: Vec<SavedDeletedActorColliders>,
    /// Saved static collision volume properties disabled by `ACTOR_DELETE`, restored on teardown.
    pub saved_deleted_coll_volumes: Vec<(usize, u32)>,
    /// Saved placed-box collider states disabled by `ACTOR_DELETE`, restored on teardown.
    pub saved_deleted_placed_boxes: Vec<(BoxPlacementRef, bool, u32, bool)>,
}

/// Deferred world/arena mutations queued during `RuntimeBackend::effect` and
/// drained synchronously as soon as `ActorWorld` and `ModelArena` borrows return.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PendingM62WorldEffects {
    pub(crate) airplane_starts: Vec<ActorReferenceId>,
    pub(crate) railway_boards: Vec<(ActorReferenceId, f32)>,
    pub(crate) railway_exits: Vec<ActorReferenceId>,
    pub(crate) box_gotos: Vec<(ActorReferenceId, i32, f32)>,
    pub(crate) box_takes: Vec<(ActorReferenceId, i32)>,
    pub(crate) box_puts: Vec<(ActorReferenceId, i32, Option<ActorReferenceId>)>,
    pub(crate) car_door_opens: Vec<(ActorReferenceId, i32, f32)>,
    pub(crate) car_spec_colls: Vec<(ActorReferenceId, bool)>,
    pub(crate) models_to_car: Vec<FrameReferenceId>,
    pub(crate) truck_mounts: Vec<(ActorReferenceId, ActorReferenceId, bool)>,
    pub(crate) bridge_shutdowns: Vec<(ActorReferenceId, bool)>,
    pub(crate) actor_deletes: Vec<ActorReferenceId>,
    pub(crate) stop_motorized_police: bool,
    pub(crate) remote_register_writes: Vec<(ActorReferenceId, i32, RemoteRegisterValue)>,
}

impl PendingM62WorldEffects {
    pub(crate) fn is_empty(&self) -> bool {
        self.airplane_starts.is_empty()
            && self.railway_boards.is_empty()
            && self.railway_exits.is_empty()
            && self.box_gotos.is_empty()
            && self.box_takes.is_empty()
            && self.box_puts.is_empty()
            && self.car_door_opens.is_empty()
            && self.car_spec_colls.is_empty()
            && self.models_to_car.is_empty()
            && self.truck_mounts.is_empty()
            && self.bridge_shutdowns.is_empty()
            && self.actor_deletes.is_empty()
            && !self.stop_motorized_police
            && self.remote_register_writes.is_empty()
    }
}

/// Per-dispatch shared bridge allowing [`crate::mission_content_loading::MissionProgramWorldContext`]
/// (`RuntimeLookupWorld`) and `LiveScriptProgramEffects`/`SessionProgramEffects`
/// (`RuntimeBackend`) to observe M62-D state live within the same `commandblock`.
#[derive(Clone, Debug, Default)]
pub(crate) struct M62LookupBridge {
    pub(crate) airplanes_destroyed: BTreeMap<u32, bool>,
    pub(crate) wagons_last_node: BTreeMap<u32, i32>,
    pub(crate) entity_carried_boxes: BTreeMap<u32, Option<i32>>,
    pub(crate) car_box_counts: BTreeMap<(u32, i32), i32>,
    pub(crate) nearest_car_by_entity: BTreeMap<u32, ActorReferenceId>,
    pub(crate) cars_over_water_material: BTreeSet<u32>,
    pub(crate) detected_water_plane_y: Option<f32>,
    pub(crate) deleted_actors: BTreeSet<u32>,
    pub(crate) duplicated_actors: Vec<(ActorReferenceId, ActorReferenceId, bool)>,
    pub(crate) taxi_driver_enabled: bool,
    pub(crate) has_taxi_passenger_candidate: bool,
    pub(crate) telephone_frames: BTreeSet<u32>,
    pub(crate) current_input: GameplayInputState,
    pub(crate) prev_input: GameplayInputState,
}

pub(crate) type SharedM62LookupBridge = Rc<RefCell<M62LookupBridge>>;

impl M62LookupBridge {
    pub(crate) fn from_session_and_state(
        session: &MissionLoadSession,
        m62: &M62SetpieceState,
    ) -> SharedM62LookupBridge {
        let mut cars_over_water_material = BTreeSet::new();
        let mut nearest_car_by_entity = BTreeMap::new();
        let mut has_live_ped = session
            .gameplay_tick
            .freeride_economy
            .passenger_npc_pos
            .is_some()
            || (session.gameplay_tick.freeride_economy.active
                && session.gameplay_tick.freeride_economy.taxi_phase
                    != crate::freeride_gameplay::TaxiFarePhase::Idle)
            || session
                .gameplay_tick
                .city_tick
                .pedestrians
                .iter()
                .any(|p| !p.defeated);

        let player = session.game_inline.get_player();
        if let Some(loader) = session.loader.as_ref() {
            let world = &loader.content.actors.world;
            let mut cars: Vec<(ActorReferenceId, [f32; 3])> = Vec::new();
            let mut entities: Vec<(ActorReferenceId, [f32; 3])> = Vec::new();
            for actor in world.owned_actor_references() {
                if world.phase(actor) != Ok(ActorPhase::Ready) {
                    continue;
                }
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                if base.get_dead() {
                    continue;
                }
                let kind = base.actor_type();
                if matches!(kind, ACTOR_ENTITY | ACTOR_HUMAN) && Some(actor) != player {
                    has_live_ped = true;
                }
                if kind != ACTOR_CAR && !matches!(kind, ACTOR_ENTITY | ACTOR_PLAYER) {
                    continue;
                }
                // Read world translation from `arena.state(k)` without triggering
                // `update_frame` so dirty-frame invariants (e.g. `ACTORUPDATEPLACEMENT`)
                // stay untouched; fall back to `actor.pos()` / `frame_local_position`.
                let pos = base
                    .frame_id()
                    .and_then(|f| live_frame_key(&session.arena, f).ok())
                    .and_then(|k| {
                        session
                            .arena
                            .state(k)
                            .ok()
                            .filter(|st| frm_wmat_valid(st.flags))
                            .map(|st| {
                                [
                                    st.world.elements[12],
                                    st.world.elements[13],
                                    st.world.elements[14],
                                ]
                            })
                            .filter(|p| p.iter().all(|v| v.is_finite()))
                            .or_else(|| {
                                let actor_pos = base.pos();
                                actor_pos.iter().all(|v| v.is_finite()).then_some(actor_pos)
                            })
                            .or_else(|| {
                                session
                                    .arena
                                    .frame_local_position(k)
                                    .ok()
                                    .filter(|p| p.iter().all(|v| v.is_finite()))
                            })
                    })
                    .unwrap_or_else(|| base.pos());
                if !pos.iter().all(|v| v.is_finite()) {
                    continue;
                }
                if kind == ACTOR_CAR {
                    if let Some((hit_y, Some(mat))) = session.query_ground_material_at(pos) {
                        if i32::from(mat) == MAT_WATER_DEATH && (pos[1] - hit_y).abs() <= 1.5 {
                            cars_over_water_material.insert(actor.identity());
                        }
                    }
                    cars.push((actor, pos));
                } else if matches!(kind, ACTOR_ENTITY | ACTOR_PLAYER) {
                    entities.push((actor, pos));
                }
            }
            if !cars.is_empty() {
                for (entity, epos) in entities {
                    let mut best: Option<(ActorReferenceId, f32)> = None;
                    for &(car, cpos) in &cars {
                        let dx = cpos[0] - epos[0];
                        let dy = cpos[1] - epos[1];
                        let dz = cpos[2] - epos[2];
                        let dsq = dx * dx + dy * dy + dz * dz;
                        if dsq.is_finite() && dsq <= 144.0 && best.is_none_or(|(_, bsq)| dsq < bsq)
                        {
                            best = Some((car, dsq));
                        }
                    }
                    if let Some((car, _)) = best {
                        nearest_car_by_entity.insert(entity.identity(), car);
                    }
                }
            }
        }

        let airplanes_destroyed = m62
            .airplanes
            .iter()
            .map(|(&id, st)| (id, st.destroyed))
            .collect();
        let wagons_last_node = m62
            .wagons
            .iter()
            .map(|(&id, st)| (id, st.last_node))
            .collect();

        Rc::new(RefCell::new(Self {
            airplanes_destroyed,
            wagons_last_node,
            entity_carried_boxes: m62.entity_carried_boxes.clone(),
            car_box_counts: m62.car_box_counts.clone(),
            nearest_car_by_entity,
            cars_over_water_material,
            detected_water_plane_y: session.gameplay_tick.detected_water_plane_y,
            deleted_actors: m62.deleted_actors.clone(),
            duplicated_actors: Vec::new(),
            taxi_driver_enabled: m62.taxi_driver_enabled,
            has_taxi_passenger_candidate: has_live_ped,
            telephone_frames: m62.telephone_frames.clone(),
            current_input: session.gameplay_tick.current_input.clone(),
            prev_input: session.gameplay_tick.prev_input.clone(),
        }))
    }

    pub(crate) fn merge_into_state(bridge: &SharedM62LookupBridge, m62: &mut M62SetpieceState) {
        let mut guard = bridge.borrow_mut();
        for dup in guard.duplicated_actors.drain(..) {
            push_capped(&mut m62.duplicated_actors, dup);
        }
    }
}

impl MissionScriptTickState {
    /// Merge M62-D setpiece state produced while `GameInitStart` ran against
    /// `session.gameplay_tick.mission_scripts` into the live tick `state`.
    pub(super) fn absorb_global_init_m62(&mut self, source: &mut Self) {
        let src = std::mem::take(&mut source.m62);
        self.m62.airplanes.extend(src.airplanes);
        self.m62.wagons.extend(src.wagons);
        self.m62.railway_riders.extend(src.railway_riders);
        self.m62.box_orders.extend(src.box_orders);
        self.m62
            .entity_carried_boxes
            .extend(src.entity_carried_boxes);
        for b in src.hidden_placed_boxes {
            if !self.m62.hidden_placed_boxes.contains(&b) {
                self.m62.hidden_placed_boxes.push(b);
            }
        }
        for (k, v) in src.car_box_counts {
            *self.m62.car_box_counts.entry(k).or_insert(0) += v;
        }
        self.m62.car_door_open.extend(src.car_door_open);
        self.m62.car_spec_colls.extend(src.car_spec_colls);
        for bound in src.car_bound_models {
            if !self.m62.car_bound_models.contains(&bound) {
                push_capped(&mut self.m62.car_bound_models, bound);
            }
        }
        self.m62.truck_riders.extend(src.truck_riders);
        if src.camera_swing.enabled {
            self.m62.camera_swing = src.camera_swing;
        }
        if src.player_wfall_event.is_some() {
            self.m62.player_wfall_event = src.player_wfall_event;
        }
        self.m62.player_wfall_fired_count = self
            .m62
            .player_wfall_fired_count
            .saturating_add(src.player_wfall_fired_count);
        self.m62.shutdown_bridges.extend(src.shutdown_bridges);
        self.m62.deleted_actors.extend(src.deleted_actors);
        for dup in src.duplicated_actors {
            push_capped(&mut self.m62.duplicated_actors, dup);
        }
        if src.m7_police_stopped {
            self.m62.m7_police_stopped = true;
        }
        self.m62.city_caching_ticks = self
            .m62
            .city_caching_ticks
            .saturating_add(src.city_caching_ticks);
        self.m62.pending_city_caching_steps = self
            .m62
            .pending_city_caching_steps
            .saturating_add(src.pending_city_caching_steps);
        if src.taxi_driver_enabled {
            self.m62.taxi_driver_enabled = true;
        }
        for listener in src.npc_kill_events {
            push_capped(&mut self.m62.npc_kill_events, listener);
        }
        for fired in src.fired_npc_kill_events {
            push_capped(&mut self.m62.fired_npc_kill_events, fired);
        }
        self.m62.telephone_frames.extend(src.telephone_frames);
        for saved in src.saved_frames {
            if !self.m62.saved_frames.iter().any(|s| s.frame == saved.frame) {
                self.m62.saved_frames.push(saved);
            }
        }
        for saved in src.saved_deleted_actor_colliders {
            if !self
                .m62
                .saved_deleted_actor_colliders
                .iter()
                .any(|s| s.actor == saved.actor)
            {
                self.m62.saved_deleted_actor_colliders.push(saved);
            }
        }
        for (idx, props) in src.saved_deleted_coll_volumes {
            if !self
                .m62
                .saved_deleted_coll_volumes
                .iter()
                .any(|&(i, _)| i == idx)
            {
                self.m62.saved_deleted_coll_volumes.push((idx, props));
            }
        }
        for entry in src.saved_deleted_placed_boxes {
            if !self
                .m62
                .saved_deleted_placed_boxes
                .iter()
                .any(|&(k, ..)| k == entry.0)
            {
                self.m62.saved_deleted_placed_boxes.push(entry);
            }
        }
    }
}

/// Record original frame state once before any M62-D setpiece mutation.
pub(crate) fn save_m62_frame_once(
    arena: &mut ModelArena,
    saved: &mut Vec<SavedM62FrameTransform>,
    frame: FrameKey,
) {
    if saved.iter().any(|entry| entry.frame == frame) {
        return;
    }
    if arena.frame(frame).is_err() {
        return;
    }
    let orig_pos = arena.frame_local_position(frame).unwrap_or([0.0; 3]);
    let orig_rot = arena.graph.frame_rotation(frame).unwrap_or(SQuat {
        wxyz: [1.0, 0.0, 0.0, 0.0],
    });
    let orig_on = u32::from(arena.graph.frame_is_on(frame).unwrap_or(true));
    let orig_parent = arena.links(frame).ok().and_then(|l| l.parent);
    saved.push(SavedM62FrameTransform {
        frame,
        orig_pos,
        orig_rot,
        orig_on,
        orig_parent,
    });
}

/// Apply a cross-script register write (`SET_REMOTE_FLOAT` 230,
/// `SET_REMOTE_FRAME` 231, `SET_REMOTE_ACTOR` 232) directly in-place onto
/// `program` without snapshot truncation or PC/flag mutation.
///
/// Returns `true` when the program accepted the write (or the register index
/// was safely out-of-range per native bounds guards), or `false` when the
/// program runtime is not in `Ready | Done`.
pub(crate) fn apply_remote_register_to_program(
    program: &mut CProgram,
    remote_reg: i32,
    value: RemoteRegisterValue,
) -> bool {
    let Some(rt) = program.runtime() else {
        return false;
    };
    if !matches!(rt.stage, RuntimeStage::Ready | RuntimeStage::Done) {
        return false;
    }
    if remote_reg < 0 {
        return true;
    }
    let idx = remote_reg as usize;
    let in_bounds = match value {
        RemoteRegisterValue::Float(_) => (remote_reg as u32) < rt.fields.float_count,
        RemoteRegisterValue::Frame(_) => (remote_reg as u32) < rt.fields.frame_count,
        RemoteRegisterValue::Actor(_) => (remote_reg as u32) < rt.fields.actor_count,
    };
    if !in_bounds {
        return true;
    }
    match value {
        RemoteRegisterValue::Float(bits) => program.set_remote_float_reg(idx, f32::from_bits(bits)),
        RemoteRegisterValue::Frame(frame_opt) => program.set_remote_frame_reg(idx, frame_opt),
        RemoteRegisterValue::Actor(actor_opt) => program.set_remote_actor_reg(idx, actor_opt),
    }
}

/// Sample live normalized (`0.0..=1.0`) player input state for all 47 Mafia 1
/// control IDs decoded by `CMD_CTRL_READ` (`297`) and `CMD_CTRL_READEX` (`298`).
pub(crate) fn read_control_value(input: &GameplayInputState, control_id: i32) -> f32 {
    let clamp_axis = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    match control_id {
        0x00 | 0x01 => clamp_axis(input.forward),
        0x02 | 0x03 => clamp_axis(input.backward),
        0x04 | 0x05 => clamp_axis(input.left),
        0x06 | 0x07 => clamp_axis(input.right),
        0x08 | 0x09 | 0x1b => flag(input.sprint_or_handbrake),
        0x0a | 0x0b => flag(input.enter_exit_car_pressed || input.use_medkit_pressed),
        0x0c | 0x0d => flag(input.fire_weapon),
        0x0e | 0x0f => flag(input.crouch),
        0x10 | 0x11 => flag(input.jump_pressed),
        0x18 => flag(input.select_weapon_slot.is_some() || input.cycle_weapon_delta != 0),
        0x19 => flag(input.toggle_holster),
        0x1c => flag(input.reload_weapon),
        0x1d => flag(input.toggle_sniper_scope_pressed),
        0x29 | 0x2a => flag(input.handbrake || input.sprint_or_handbrake),
        0x2b | 0x2c => flag(input.toggle_speed_limiter),
        0x2d | 0x2e => flag(input.manual_shift_delta > 0),
        0x2f | 0x30 => flag(input.manual_shift_delta < 0),
        0x31 | 0x32 => flag(input.horn_pressed),
        0x37 | 0x38 => flag(input.manual_transmission),
        0x39 => flag(input.siren_toggle_pressed),
        // `WEAPONDROP` (0x1a), `OBJECTIVES` (0x1e), `MAP` (0x1f), and unmapped IDs.
        _ => 0.0,
    }
}

/// ASCII case-insensitive substring check.
pub(crate) fn bytes_contain_ascii_ci(haystack: &[u8], needle_upper: &[u8]) -> bool {
    if needle_upper.is_empty() || haystack.len() < needle_upper.len() {
        return false;
    }
    haystack
        .windows(needle_upper.len())
        .any(|window| window.eq_ignore_ascii_case(needle_upper))
}

/// Returns `true` when `name` identifies a Mafia 1 telephone or phone-booth frame
/// (used by `CMD_FRAMEISTELEPHONE` `314`, e.g. Freeride Extreme phone-booth quests).
pub(crate) fn frame_name_is_telephone(name: &[u8]) -> bool {
    let trimmed = match name.iter().position(|&b| b == 0) {
        Some(nul) => &name[..nul],
        None => name,
    };
    if trimmed.is_empty() {
        return false;
    }
    const KEYWORDS: &[&[u8]] = &[
        b"TELEFON",
        b"TELEPHONE",
        b"PHONE",
        b"BUDKA",
        b"TELBUD",
        b"BOOTH",
        b"SLUCHATKO",
        b"TEL_",
    ];
    KEYWORDS
        .iter()
        .any(|kw| bytes_contain_ascii_ci(trimmed, kw))
}

/// ASCII case-insensitive pattern match supporting `*` wildcards for `SETNPCKILLEVENT`.
pub(crate) fn wildcard_match_ascii_ci(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    if p.is_empty() {
        return false;
    }
    if !p.contains(&b'*') {
        return p.eq_ignore_ascii_case(t);
    }
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;
    while ti < t.len() {
        if pi < p.len() && p[pi].eq_ignore_ascii_case(&t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

/// Execute any M62-A `SetpieceOp`, `SetNpcKillEvent`, or `RemoteRegisterWrite`
/// effect immediately on the borrowed session owners and queue world/arena
/// mutations onto `pending` for synchronous drain right after VM dispatch.
#[allow(clippy::too_many_arguments)]
pub(in crate::mission_load_session) fn handle_m62_effect(
    effect: RuntimeEffect,
    m62: &mut M62SetpieceState,
    pending: &mut PendingM62WorldEffects,
    bridge: Option<&SharedM62LookupBridge>,
    vehicles: &mut ScriptVehicleOwners<'_>,
    game: &mut GameInlineState,
    ai_police: &mut crate::ai_manager::AiPoliceNastenka,
    indicators: Option<&mut IndicatorsState>,
) -> Result<bool, String> {
    match effect {
        RuntimeEffect::SetpieceOp {
            op,
            target,
            arg0,
            arg1: _,
            arg2_bits,
        } => {
            match op {
                SetpieceOpKind::AirplaneStart => {
                    if let SetpieceTarget::Actor(plane) = target {
                        let raw_speed = f32::from_bits(arg2_bits);
                        let speed_mps = if raw_speed.is_finite() && raw_speed >= 0.0 {
                            raw_speed
                        } else {
                            25.0
                        };
                        let entry = m62
                            .airplanes
                            .entry(plane.identity())
                            .or_insert_with(|| ScriptAirplaneState::new(plane));
                        entry.actor = plane;
                        entry.mode = arg0;
                        entry.target_speed_mps = if speed_mps > 0.0 { speed_mps } else { 25.0 };
                        entry.state = if arg0 == 0 && speed_mps <= 0.0 {
                            AIRPLANE_STATE_STANDING
                        } else {
                            AIRPLANE_STATE_FLYING
                        };
                        if entry.state == AIRPLANE_STATE_FLYING && entry.speed_mps <= 0.0 {
                            entry.speed_mps = entry.target_speed_mps.min(9.0);
                        }
                        if let Some(b) = bridge {
                            b.borrow_mut()
                                .airplanes_destroyed
                                .insert(plane.identity(), entry.destroyed);
                        }
                        pending.airplane_starts.push(plane);
                    }
                }
                SetpieceOpKind::AirplaneStart2 => {
                    if let SetpieceTarget::Actor(plane) = target {
                        let entry = m62
                            .airplanes
                            .entry(plane.identity())
                            .or_insert_with(|| ScriptAirplaneState::new(plane));
                        entry.actor = plane;
                        entry.state = AIRPLANE_STATE_FLYING;
                        entry.target_speed_mps = entry.target_speed_mps.max(25.0);
                        if entry.speed_mps < 9.0 {
                            entry.speed_mps = 9.0;
                        }
                        if let Some(b) = bridge {
                            b.borrow_mut()
                                .airplanes_destroyed
                                .insert(plane.identity(), entry.destroyed);
                        }
                        pending.airplane_starts.push(plane);
                    }
                }
                SetpieceOpKind::AirplaneShowDamage => {
                    if let SetpieceTarget::Actor(plane) = target {
                        let show = arg0 != 0;
                        let entry = m62
                            .airplanes
                            .entry(plane.identity())
                            .or_insert_with(|| ScriptAirplaneState::new(plane));
                        entry.actor = plane;
                        entry.show_damage = show;
                        let progress = entry.damage_progress();
                        if let Some(hud) = indicators {
                            if show {
                                hud.add_flags(AIRPLANE_INDF_REFULLING);
                                hud.set_progress(progress);
                            } else {
                                hud.remove_flags(AIRPLANE_INDF_REFULLING);
                            }
                        }
                    }
                }
                SetpieceOpKind::WagonSetEvent => {
                    let (wagon, event_target) = match target {
                        SetpieceTarget::ActorPair(w, owner) => (Some(w), Some(owner)),
                        SetpieceTarget::Actor(w) => (Some(w), None),
                        _ => (None, None),
                    };
                    if let Some(wagon) = wagon {
                        let entry =
                            m62.wagons
                                .entry(wagon.identity())
                                .or_insert(ScriptWagonState {
                                    wagon,
                                    event_target,
                                    event_id: arg0,
                                    last_node: -1,
                                    initial_node: None,
                                    target_node: None,
                                    event_fired: false,
                                });
                        entry.wagon = wagon;
                        entry.event_target = event_target;
                        entry.event_id = arg0;
                        entry.initial_node = None;
                        entry.event_fired = false;
                        if let Some(b) = bridge {
                            b.borrow_mut()
                                .wagons_last_node
                                .insert(wagon.identity(), entry.last_node);
                        }
                    }
                }
                SetpieceOpKind::EntityUseRailway => {
                    if let SetpieceTarget::Actor(entity) = target {
                        let raw = f32::from_bits(arg2_bits);
                        let radius_sq = if raw.is_finite() && raw >= 0.0 {
                            raw
                        } else {
                            0.0
                        };
                        pending.railway_boards.push((entity, radius_sq));
                    }
                }
                SetpieceOpKind::EntityExitRailway => {
                    if let SetpieceTarget::Actor(entity) = target {
                        pending.railway_exits.push(entity);
                    }
                }
                SetpieceOpKind::EntityBoxGoto => {
                    if let SetpieceTarget::Actor(entity) = target {
                        let raw = f32::from_bits(arg2_bits);
                        let stop_dist = if raw.is_finite() && raw >= 0.0 {
                            raw
                        } else {
                            2.0
                        };
                        m62.box_orders.insert(
                            entity.identity(),
                            EntityBoxGotoOrder {
                                entity,
                                group_id: arg0,
                                target_frame: None,
                                stop_dist,
                            },
                        );
                        pending.box_gotos.push((entity, arg0, stop_dist));
                    }
                }
                SetpieceOpKind::EntityBoxTake => {
                    if let SetpieceTarget::Actor(entity) = target {
                        m62.box_orders.remove(&entity.identity());
                        m62.entity_carried_boxes
                            .insert(entity.identity(), Some(arg0));
                        if let Some(b) = bridge {
                            b.borrow_mut()
                                .entity_carried_boxes
                                .insert(entity.identity(), Some(arg0));
                        }
                        pending.box_takes.push((entity, arg0));
                    }
                }
                SetpieceOpKind::EntityBoxPut => {
                    if let SetpieceTarget::Actor(entity) = target {
                        let group_id = m62
                            .entity_carried_boxes
                            .insert(entity.identity(), None)
                            .flatten()
                            .unwrap_or(0);
                        let mut immediate_car = None;
                        if let Some(b) = bridge {
                            let mut guard = b.borrow_mut();
                            guard.entity_carried_boxes.insert(entity.identity(), None);
                            if let Some(&car) = guard.nearest_car_by_entity.get(&entity.identity())
                            {
                                *guard
                                    .car_box_counts
                                    .entry((car.identity(), group_id))
                                    .or_insert(0) += 1;
                                *m62.car_box_counts
                                    .entry((car.identity(), group_id))
                                    .or_insert(0) += 1;
                                immediate_car = Some(car);
                            }
                        }
                        pending.box_puts.push((entity, group_id, immediate_car));
                    }
                }
                SetpieceOpKind::CarSetDoorOpen => {
                    if let SetpieceTarget::Actor(car) = target {
                        if arg0 >= 0 {
                            let raw = f32::from_bits(arg2_bits);
                            let pct = if raw.is_finite() {
                                raw.clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            pending.car_door_opens.push((car, arg0, pct));
                        }
                    }
                }
                SetpieceOpKind::CarSetSpecColl => {
                    if let SetpieceTarget::Actor(car) = target {
                        let enable = arg0 != 0;
                        m62.car_spec_colls.insert(car.identity(), enable);
                        pending.car_spec_colls.push((car, enable));
                    }
                }
                SetpieceOpKind::SetModelToCar => {
                    if let SetpieceTarget::Frame(frame) = target {
                        if !m62.car_bound_models.iter().any(|m| m.frame == frame) {
                            push_capped(
                                &mut m62.car_bound_models,
                                CarBoundModel {
                                    frame,
                                    car: None,
                                    car_frame: None,
                                },
                            );
                        }
                        pending.models_to_car.push(frame);
                    }
                }
                SetpieceOpKind::HumanEnterToTruck => {
                    if let SetpieceTarget::ActorPair(human, truck) = target {
                        pending.truck_mounts.push((human, truck, arg0 != 0));
                    }
                }
                SetpieceOpKind::CameraSetSwing => {
                    let on = arg0 != 0;
                    if on {
                        let raw = f32::from_bits(arg2_bits);
                        let amplitude = if raw.is_finite() && raw >= 0.0 {
                            raw
                        } else {
                            0.0
                        };
                        let reference_frame = match target {
                            SetpieceTarget::Frame(f) => Some(f),
                            _ => None,
                        };
                        m62.camera_swing.enabled = true;
                        m62.camera_swing.amplitude = amplitude;
                        m62.camera_swing.reference_frame = reference_frame;
                    } else {
                        m62.camera_swing = CameraSwingState::default();
                    }
                }
                SetpieceOpKind::SetPlayerWFallEvent => {
                    m62.player_wfall_event = match target {
                        SetpieceTarget::Actor(actor) if arg0 != 0 => Some((actor, arg0)),
                        _ => None,
                    };
                }
                SetpieceOpKind::BridgeShutdown => {
                    if let SetpieceTarget::Actor(bridge_actor) = target {
                        let shut = arg0 != 0;
                        m62.shutdown_bridges.insert(bridge_actor.identity(), shut);
                        pending.bridge_shutdowns.push((bridge_actor, shut));
                    }
                }
                SetpieceOpKind::ActorDelete => {
                    if let SetpieceTarget::Actor(actor) = target {
                        let is_player = game.get_player() == Some(actor);
                        let is_distinct_duplicate = m62
                            .duplicated_actors
                            .iter()
                            .any(|&(src, dst, _)| dst == actor && src != dst)
                            || bridge.as_ref().is_some_and(|b| {
                                b.borrow()
                                    .duplicated_actors
                                    .iter()
                                    .any(|&(src, dst, _)| dst == actor && src != dst)
                            });
                        if !is_player && is_distinct_duplicate {
                            m62.deleted_actors.insert(actor.identity());
                            if let Some(b) = bridge {
                                b.borrow_mut().deleted_actors.insert(actor.identity());
                            }
                            pending.actor_deletes.push(actor);
                        }
                    }
                }
                SetpieceOpKind::M7StopMotorizedPolice => {
                    m62.m7_police_stopped = true;
                    vehicles.gameplay.police.reset();
                    ai_police.zacatek_smeny();
                    pending.stop_motorized_police = true;
                }
                SetpieceOpKind::CityCachingTick => {
                    m62.city_caching_ticks = m62.city_caching_ticks.saturating_add(1);
                    m62.pending_city_caching_steps =
                        m62.pending_city_caching_steps.saturating_add(1).min(8);
                }
                SetpieceOpKind::TaxiDriverEnable => {
                    let enable = arg0 != 0;
                    m62.taxi_driver_enabled = enable;
                    if let Some(b) = bridge {
                        b.borrow_mut().taxi_driver_enabled = enable;
                    }
                }
            }
            Ok(true)
        }
        RuntimeEffect::SetNpcKillEvent {
            actor,
            event_id,
            name,
            name_len,
        } => {
            let n = usize::from(name_len).min(name.len());
            let pattern = String::from_utf8_lossy(&name[..n])
                .trim_end_matches('\0')
                .to_owned();
            if event_id == 0 && pattern.is_empty() {
                m62.npc_kill_events
                    .retain(|entry| entry.listener_actor != actor);
            } else if let Some(existing) = m62
                .npc_kill_events
                .iter_mut()
                .find(|entry| entry.listener_actor == actor && entry.event_id == event_id)
            {
                existing.name_pattern = pattern;
            } else {
                push_capped(
                    &mut m62.npc_kill_events,
                    NpcKillEventListener {
                        listener_actor: actor,
                        event_id,
                        name_pattern: pattern,
                    },
                );
            }
            Ok(true)
        }
        RuntimeEffect::RemoteRegisterWrite {
            target,
            remote_reg,
            value,
        } => {
            pending
                .remote_register_writes
                .push((target, remote_reg, value));
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn find_vehicle_door_frame_for_seat(
    arena: &ModelArena,
    car_root: FrameKey,
    seat: i32,
) -> Option<FrameKey> {
    if seat < 0 {
        return None;
    }
    let right_side = seat % 2 != 0;
    let rear_seat = seat >= 2;
    let exact_door = format!("DOOR{seat}");
    let exact_dvere = format!("DVERE{seat}");
    let mut stack = vec![car_root];
    let mut visited = 0usize;
    let mut side_match = None;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if key != car_root {
            if let Ok(raw_name) = arena.frame_name_or_empty(key) {
                let trimmed = match raw_name.iter().position(|&b| b == 0) {
                    Some(nul) => &raw_name[..nul],
                    None => raw_name,
                };
                if bytes_contain_ascii_ci(trimmed, b"DOOR")
                    || bytes_contain_ascii_ci(trimmed, b"DVERE")
                {
                    if bytes_contain_ascii_ci(trimmed, exact_door.as_bytes())
                        || bytes_contain_ascii_ci(trimmed, exact_dvere.as_bytes())
                    {
                        return Some(key);
                    }
                    let other_seat_numbered = (0..8).filter(|&d| d != seat).any(|d| {
                        let d_door = format!("DOOR{d}");
                        let d_dvere = format!("DVERE{d}");
                        bytes_contain_ascii_ci(trimmed, d_door.as_bytes())
                            || bytes_contain_ascii_ci(trimmed, d_dvere.as_bytes())
                    });
                    if !other_seat_numbered {
                        let matches_side = if right_side {
                            if rear_seat {
                                bytes_contain_ascii_ci(trimmed, b"RR")
                            } else {
                                bytes_contain_ascii_ci(trimmed, b"_R")
                                    || bytes_contain_ascii_ci(trimmed, b"RDOOR")
                                    || bytes_contain_ascii_ci(trimmed, b"FR")
                            }
                        } else if rear_seat {
                            bytes_contain_ascii_ci(trimmed, b"RL")
                        } else {
                            bytes_contain_ascii_ci(trimmed, b"_L")
                                || bytes_contain_ascii_ci(trimmed, b"LDOOR")
                                || bytes_contain_ascii_ci(trimmed, b"FL")
                        };
                        if matches_side && side_match.is_none() {
                            side_match = Some(key);
                        }
                    }
                }
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    side_match
}

fn collect_m62_frame_subtree(arena: &ModelArena, root: FrameKey) -> BTreeSet<u32> {
    let mut ids = BTreeSet::new();
    if arena.frame(root).is_err() {
        return ids;
    }
    let mut stack = vec![root];
    while let Some(key) = stack.pop() {
        if !ids.insert(key.0) || ids.len() >= MAX_LOOKUP_VISITS {
            break;
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                if stack.len() >= MAX_LOOKUP_VISITS {
                    break;
                }
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    ids
}

fn find_airplane_propeller_frame(arena: &ModelArena, root: FrameKey) -> Option<FrameKey> {
    let mut stack = vec![root];
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if key != root {
            if let Ok(raw_name) = arena.frame_name_or_empty(key) {
                let trimmed = match raw_name.iter().position(|&b| b == 0) {
                    Some(nul) => &raw_name[..nul],
                    None => raw_name,
                };
                if bytes_contain_ascii_ci(trimmed, b"VRTUL")
                    || bytes_contain_ascii_ci(trimmed, b"PROP")
                {
                    return Some(key);
                }
            }
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    None
}

fn find_nearest_live_car(
    world: &ActorWorld,
    arena: &mut ModelArena,
    origin: [f32; 3],
    max_dist_sq: f32,
) -> Option<(ActorReferenceId, FrameKey)> {
    let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
    for actor in world.owned_actor_references() {
        if world.phase(actor) != Ok(ActorPhase::Ready) {
            continue;
        }
        let Ok(base) = world.state(actor) else {
            continue;
        };
        if base.get_dead() || base.actor_type() != ACTOR_CAR {
            continue;
        }
        let Some(frame_ref) = base.frame_id() else {
            continue;
        };
        let Ok(key) = live_frame_key(arena, frame_ref) else {
            continue;
        };
        let Ok(pos) = arena.frame_world_position(key) else {
            continue;
        };
        let dx = pos[0] - origin[0];
        let dy = pos[1] - origin[1];
        let dz = pos[2] - origin[2];
        let dsq = dx * dx + dy * dy + dz * dz;
        if dsq.is_finite() && dsq <= max_dist_sq && best.is_none_or(|(_, _, b)| dsq < b) {
            best = Some((actor, key, dsq));
        }
    }
    best.map(|(a, k, _)| (a, k))
}

impl MissionLoadSession {
    /// Synchronously apply all deferred M62-D world/arena/actor mutations
    /// queued during the preceding VM execution segment.
    pub(in crate::mission_load_session) fn apply_pending_m62_world_effects(
        &mut self,
        state: &mut MissionScriptTickState,
    ) {
        if state.pending_m62.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut state.pending_m62);

        // 1. `AIRPLANE_START` / `START2`: activate airplane actor & snapshot initial frame.
        for plane in pending.airplane_starts {
            if let Some(frame) = self.resolve_live_actor_frame(plane) {
                save_m62_frame_once(&mut self.arena, &mut state.m62.saved_frames, frame);
                let _ = self.arena.set_frame_on(frame, 1);
            }
            if let Some(loader) = self.loader.as_mut() {
                let _ = loader.content.actors.world.set_actor_act_state(
                    plane,
                    ACTSTATE_ACTIVE,
                    Some(self.game_inline.act_state_changed_mut()),
                );
            }
        }

        // 2. `ENEMY_USE_RAILWAY`: board entity NPC onto nearest active `C_railway` tram within `radius_sq`.
        for (entity, radius_sq) in pending.railway_boards {
            self.apply_entity_use_railway(&mut state.m62, entity, radius_sq);
        }

        // 3. `ENEMY_EXIT_RAILWAY`: disembark entity NPC from its `C_railway` tram.
        for entity in pending.railway_exits {
            self.apply_entity_exit_railway(&mut state.m62, entity);
        }

        // 4. `ENEMY_BOX_GOTO`: resolve nearest placed crate frame matching `group_id`.
        for (entity, group_id, stop_dist) in pending.box_gotos {
            let target_frame = self.find_nearest_box_frame_for_group(entity, group_id);
            state.m62.box_orders.insert(
                entity.identity(),
                EntityBoxGotoOrder {
                    entity,
                    group_id,
                    target_frame,
                    stop_dist,
                },
            );
        }

        // 5. `ENEMY_BOX_TAKE`: bind crate pickup onto entity human (`carried_box` + `box_index`).
        for (entity, group_id) in pending.box_takes {
            self.apply_entity_box_take(&mut state.m62, entity, group_id);
        }

        // 6. `ENEMY_BOX_PUT`: release carried crate onto nearest truck/car & increment `car_box_counts`.
        for (entity, group_id, already_counted_car) in pending.box_puts {
            self.apply_entity_box_put(&mut state.m62, entity, group_id, already_counted_car);
        }

        // 7. `CAR_SETDOOROPEN`: validate `0 <= seat < car.num_seats()`, call `open_door`
        //    with script flag `true` (`C_program.cpp:5351`), and rotate only a matched door frame.
        for (car, seat, pct) in pending.car_door_opens {
            let valid_seat = if let Some(loader) = self.loader.as_mut() {
                if let Ok(car_state) = loader.content.actors.world.car_mut(car) {
                    if seat < 0 || (seat as usize) >= car_state.num_seats() {
                        false
                    } else {
                        let _ = car_state.open_door(seat, pct, true);
                        true
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !valid_seat {
                continue;
            }
            state.m62.car_door_open.insert((car.identity(), seat), pct);
            if let Some(car_root) = self.resolve_live_actor_frame(car) {
                if let Some(door_frame) =
                    find_vehicle_door_frame_for_seat(&self.arena, car_root, seat)
                {
                    save_m62_frame_once(&mut self.arena, &mut state.m62.saved_frames, door_frame);
                    let orig_rot = state
                        .m62
                        .saved_frames
                        .iter()
                        .find(|s| s.frame == door_frame)
                        .map(|s| s.orig_rot)
                        .unwrap_or(SQuat {
                            wxyz: [1.0, 0.0, 0.0, 0.0],
                        });
                    let axis = if seat % 2 != 0 {
                        [0.0, -1.0, 0.0]
                    } else {
                        [0.0, 1.0, 0.0]
                    };
                    let angle_rad = pct * 1.15_f32;
                    if let Ok(turn) = SQuat::try_make_axis_angle_reduced(axis, angle_rad) {
                        let _ = self
                            .arena
                            .graph
                            .assign_rotation(door_frame, orig_rot.compose(turn));
                        let _ = self.arena.update_frame(door_frame);
                    }
                }
            }
        }

        // 8. `CAR_SETSPECCOLL`: toggle `special_dynamic_colls` on live `CarActorState`.
        for (car, enable) in pending.car_spec_colls {
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(car_state) = loader.content.actors.world.car_mut(car) {
                    car_state.set_special_dynamic_colls(enable);
                }
            }
        }

        // 9. `SETMODELTOCAR`: track/bind model frame onto target car.
        for model_frame in pending.models_to_car {
            self.apply_set_model_to_car(&mut state.m62, model_frame);
        }

        // 10. `HUMAN_ENTERTOTRUCK`: mount/dismount human into truck cargo bed.
        for (human, truck, enter) in pending.truck_mounts {
            self.apply_human_enter_to_truck(&mut state.m62, human, truck, enter);
        }

        // 11. `BRIDGE_SHUTDOWN`: shut down / freeze `C_bridge` actor cleanly.
        for (bridge_actor, shut_down) in pending.bridge_shutdowns {
            let _ = self.bridge_shut_down_in_session(bridge_actor, shut_down);
        }

        // 12. `ACTOR_DELETE`: refuse player/un-duplicated handles, hide frame, disable
        //     matching dynamic/static colliders (saving state for zero-leak teardown),
        //     and deactivate actor.
        for actor in pending.actor_deletes {
            let is_player = self.game_inline.get_player() == Some(actor)
                || self.loader.as_ref().is_some_and(|loader| {
                    loader.content.actors.world.actor_type_word(actor) == Ok(ACTOR_PLAYER)
                });
            let is_distinct_duplicate = state
                .m62
                .duplicated_actors
                .iter()
                .any(|&(src, dst, _)| dst == actor && src != dst);
            if is_player || !is_distinct_duplicate {
                state.m62.deleted_actors.remove(&actor.identity());
                continue;
            }
            let frame_subtree = if let Some(frame) = self.resolve_live_actor_frame(actor) {
                save_m62_frame_once(&mut self.arena, &mut state.m62.saved_frames, frame);
                let _ = self.arena.set_frame_on(frame, 0);
                collect_m62_frame_subtree(&self.arena, frame)
            } else {
                BTreeSet::new()
            };
            if !frame_subtree.is_empty() {
                if let Some(level) = self.collision.level_mut() {
                    for (idx, volume) in level.volumes.iter_mut().enumerate() {
                        if volume.frame.is_some_and(|f| frame_subtree.contains(&f.0)) {
                            if !state
                                .m62
                                .saved_deleted_coll_volumes
                                .iter()
                                .any(|&(i, _)| i == idx)
                            {
                                state
                                    .m62
                                    .saved_deleted_coll_volumes
                                    .push((idx, volume.properties));
                            }
                            volume.properties |= COLLHF_DISABLED;
                        }
                    }
                }
            }
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let player_ref = self.game_inline.get_player();
                let mut collider_targets = vec![actor];
                if !frame_subtree.is_empty() {
                    for candidate in world.owned_actor_references() {
                        if candidate == actor || Some(candidate) == player_ref {
                            continue;
                        }
                        if world
                            .state(candidate)
                            .ok()
                            .and_then(|s| s.frame_id())
                            .is_some_and(|f| frame_subtree.contains(&f.identity()))
                        {
                            collider_targets.push(candidate);
                        }
                    }
                    for (&box_key, placed) in &mut world.placed_boxes {
                        if placed
                            .coll
                            .frame
                            .is_some_and(|f| frame_subtree.contains(&f.identity()))
                        {
                            let orig_on = placed.on;
                            let orig_flags = placed.coll.flags;
                            let was_in_cell = placed.coll.in_cell();
                            if !state
                                .m62
                                .saved_deleted_placed_boxes
                                .iter()
                                .any(|&(k, ..)| k == box_key)
                            {
                                state.m62.saved_deleted_placed_boxes.push((
                                    box_key,
                                    orig_on,
                                    orig_flags,
                                    was_in_cell,
                                ));
                            }
                            placed.on = false;
                            placed.coll.flags |= COLLHF_DISABLED;
                            if was_in_cell {
                                let _ = self.collision.dyn_erase(&mut placed.coll);
                            }
                        }
                    }
                }
                for target_actor in collider_targets {
                    let Ok(base) = world.state(target_actor) else {
                        continue;
                    };
                    match base.vtable {
                        ActorVtable::Car | ActorVtable::CarEx => {
                            if let Ok(car) = world.car_mut(target_actor) {
                                let orig_on = (car.dynamic_colls_on(), car.dynamic_colls_unknown());
                                car.set_dynamic_colls_on(false, false);
                                let handles = car.session_handles_mut();
                                let mut saved_objs = Vec::new();
                                for object in &mut handles.dyn_coll_objects {
                                    let key = object.key();
                                    let orig_flags = object.flags;
                                    let was_in_cell = object.in_cell();
                                    let was_in_handles = handles.dyn_colls.contains(&key);
                                    saved_objs.push((key, orig_flags, was_in_cell, was_in_handles));
                                    object.flags |= COLLHF_DISABLED;
                                    if was_in_cell {
                                        let _ = self.collision.dyn_erase(object);
                                        handles.dyn_colls.retain(|k| *k != key);
                                    }
                                }
                                if !state
                                    .m62
                                    .saved_deleted_actor_colliders
                                    .iter()
                                    .any(|s| s.actor == target_actor)
                                {
                                    state.m62.saved_deleted_actor_colliders.push(
                                        SavedDeletedActorColliders {
                                            actor: target_actor,
                                            car_dyn_colls_on: Some(orig_on),
                                            human_colls_active: None,
                                            objects: saved_objs,
                                        },
                                    );
                                }
                            }
                        }
                        ActorVtable::Human | ActorVtable::Entity => {
                            if let Ok(human) = world.human_mut(target_actor) {
                                let orig_active = human.runtime.colls_active;
                                human.runtime.colls_active = false;
                                let mut saved_objs = Vec::new();
                                for object in human.runtime.coll_objects.iter_mut().flatten() {
                                    let key = object.key();
                                    let orig_flags = object.flags;
                                    let was_in_cell = object.in_cell();
                                    saved_objs.push((key, orig_flags, was_in_cell, false));
                                    object.flags |= COLLHF_DISABLED;
                                    if was_in_cell {
                                        let _ = self.collision.dyn_erase(object);
                                    }
                                }
                                if !state
                                    .m62
                                    .saved_deleted_actor_colliders
                                    .iter()
                                    .any(|s| s.actor == target_actor)
                                {
                                    state.m62.saved_deleted_actor_colliders.push(
                                        SavedDeletedActorColliders {
                                            actor: target_actor,
                                            car_dyn_colls_on: None,
                                            human_colls_active: Some(orig_active),
                                            objects: saved_objs,
                                        },
                                    );
                                }
                            }
                        }
                        ActorVtable::Door => {
                            let _ = world.release_door_game_init(
                                &mut self.collision,
                                &mut self.using_object,
                                target_actor,
                            );
                        }
                        ActorVtable::Detector => {
                            let _ =
                                world.detector_erase_colls(target_actor, Some(&mut self.collision));
                        }
                        _ => {}
                    }
                }
                let _ = world.set_actor_dead(actor, true);
                let _ = world.set_actor_act_state(
                    actor,
                    ACTSTATE_NONE,
                    Some(self.game_inline.act_state_changed_mut()),
                );
            }
            state.m62.airplanes.remove(&actor.identity());
            state.m62.wagons.remove(&actor.identity());
            state.m62.railway_riders.remove(&actor.identity());
            state.m62.truck_riders.remove(&actor.identity());
            state.m62.box_orders.remove(&actor.identity());
        }

        // 13. `M7_ZASTAVZKURVENEPOLISE`: retire any deployed roadblocks as well.
        if pending.stop_motorized_police {
            self.release_police_roadblocks();
            self.gameplay_tick.police.reset();
        }

        // 14. Deferred `RemoteRegisterWrite` entries (e.g. when target was leased during dispatch).
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            for (target, remote_reg, value) in pending.remote_register_writes {
                let Ok(base) = world.state(target) else {
                    continue;
                };
                let kind = match base.vtable {
                    ActorVtable::Entity => ActorProgramKind::Entity,
                    ActorVtable::Detector => ActorProgramKind::Detector,
                    _ => continue,
                };
                let _ = world.with_program_dispatch_lease(target, kind, |_, program| {
                    apply_remote_register_to_program(program, remote_reg, value)
                });
            }
        }
    }

    fn apply_entity_use_railway(
        &mut self,
        m62: &mut M62SetpieceState,
        entity: ActorReferenceId,
        radius_sq: f32,
    ) {
        let Some(entity_frame) = self.resolve_live_actor_frame(entity) else {
            return;
        };
        let Ok(entity_pos) = self.arena.frame_world_position(entity_frame) else {
            return;
        };
        let nearest = {
            let Some(loader) = self.loader.as_ref() else {
                return;
            };
            let world = &loader.content.actors.world;
            let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
            for candidate in world.owned_actor_references() {
                if world.phase(candidate) != Ok(ActorPhase::Ready) {
                    continue;
                }
                let Ok(base) = world.state(candidate) else {
                    continue;
                };
                if base.vtable != ActorVtable::Railway || base.get_dead() {
                    continue;
                }
                let Some(rail_ref) = base.frame_id() else {
                    continue;
                };
                let Ok(rail_key) = live_frame_key(&self.arena, rail_ref) else {
                    continue;
                };
                let Ok(rail_pos) = self.arena.frame_world_position(rail_key) else {
                    continue;
                };
                let dx = rail_pos[0] - entity_pos[0];
                let dy = rail_pos[1] - entity_pos[1];
                let dz = rail_pos[2] - entity_pos[2];
                let dsq = dx * dx + dy * dy + dz * dz;
                if dsq.is_finite()
                    && (radius_sq <= 0.0 || dsq <= radius_sq)
                    && best.is_none_or(|(_, _, b)| dsq < b)
                {
                    best = Some((candidate, rail_key, dsq));
                }
            }
            best
        };
        let Some((railway, rail_frame, _)) = nearest else {
            return;
        };
        save_m62_frame_once(&mut self.arena, &mut m62.saved_frames, entity_frame);
        let orig_parent = self.arena.links(entity_frame).ok().and_then(|l| l.parent);
        let rider_slot = m62
            .railway_riders
            .values()
            .filter(|r| r.railway == railway)
            .count() as f32;
        let local_offset = [0.0, 0.45, -1.5 + rider_slot * 0.75];
        let _ = self.arena.link_frame(entity_frame, Some(rail_frame), 0);
        let _ = self.arena.set_frame_position(entity_frame, local_offset);
        let _ = self.arena.update_frame(entity_frame);
        let world_pos = self
            .arena
            .frame_world_position(entity_frame)
            .unwrap_or(entity_pos);
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok(human) = world.human_mut(entity) {
                human.set_car(Some(railway));
                human.stop_script_motion();
                human.runtime.pos = world_pos;
            }
            if let Ok(base) = world.state_mut_inner(entity) {
                base.set_pos(world_pos);
            }
        }
        m62.railway_riders.insert(
            entity.identity(),
            EntityRailwayRide {
                entity,
                railway,
                local_offset,
                orig_parent,
            },
        );
    }

    fn apply_entity_exit_railway(&mut self, m62: &mut M62SetpieceState, entity: ActorReferenceId) {
        let ride = m62.railway_riders.remove(&entity.identity());
        let railway = ride.map(|r| r.railway).or_else(|| {
            self.loader
                .as_ref()
                .and_then(|l| l.content.actors.world.human(entity).ok())
                .and_then(|h| h.car())
        });
        let Some(entity_frame) = self.resolve_live_actor_frame(entity) else {
            return;
        };
        let exit_pos = railway
            .and_then(|r| self.resolve_live_actor_frame(r))
            .and_then(|rf| {
                let pos = self.arena.frame_world_position(rf).ok()?;
                let dir = self
                    .arena
                    .frame_world_direction(rf)
                    .ok()
                    .filter(|d| d.iter().all(|v| v.is_finite()))
                    .unwrap_or([0.0, 0.0, 1.0]);
                let len = dir[0].hypot(dir[2]).max(1e-4);
                let right = [dir[2] / len, 0.0, -dir[0] / len];
                Some([pos[0] + right[0] * 2.2, pos[1], pos[2] + right[2] * 2.2])
            })
            .or_else(|| self.arena.frame_world_position(entity_frame).ok())
            .unwrap_or([0.0; 3]);
        let primary_sector = self
            .scene()
            .ok()
            .flatten()
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sec| sec.frame());
        let target_parent = ride
            .and_then(|r| r.orig_parent)
            .filter(|&p| self.arena.frame(p).is_ok())
            .or(primary_sector);
        let _ = self.arena.link_frame(entity_frame, target_parent, 0);
        let _ = self.arena.set_frame_position(entity_frame, exit_pos);
        let _ = self.arena.update_frame(entity_frame);
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok(human) = world.human_mut(entity) {
                human.set_car(None);
                human.runtime.pos = exit_pos;
            }
            if let Ok(base) = world.state_mut_inner(entity) {
                base.set_pos(exit_pos);
            }
        }
    }

    fn find_nearest_box_frame_for_group(
        &mut self,
        entity: ActorReferenceId,
        group_id: i32,
    ) -> Option<FrameReferenceId> {
        let entity_pos = self
            .resolve_live_actor_frame(entity)
            .and_then(|k| self.arena.frame_world_position(k).ok())
            .unwrap_or([0.0; 3]);
        let loader = self.loader.as_ref()?;
        let world = &loader.content.actors.world;
        let mut best: Option<(FrameReferenceId, f32)> = None;
        for (&key, placed) in &world.placed_boxes {
            if !placed.on || (group_id >= 0 && placed.id != group_id) {
                continue;
            }
            let Ok(fk) = live_frame_key(&self.arena, key.frame()) else {
                continue;
            };
            let Ok(bpos) = self.arena.frame_world_position(fk) else {
                continue;
            };
            let dx = bpos[0] - entity_pos[0];
            let dy = bpos[1] - entity_pos[1];
            let dz = bpos[2] - entity_pos[2];
            let dsq = dx * dx + dy * dy + dz * dz;
            if dsq.is_finite() && best.is_none_or(|(_, b)| dsq < b) {
                best = Some((key.frame(), dsq));
            }
        }
        best.map(|(f, _)| f)
    }

    fn apply_entity_box_take(
        &mut self,
        m62: &mut M62SetpieceState,
        entity: ActorReferenceId,
        group_id: i32,
    ) {
        let entity_frame = self.resolve_live_actor_frame(entity);
        let entity_pos = entity_frame
            .and_then(|k| self.arena.frame_world_position(k).ok())
            .unwrap_or([0.0; 3]);
        let chosen_box = {
            let Some(loader) = self.loader.as_ref() else {
                return;
            };
            let world = &loader.content.actors.world;
            let mut best: Option<(BoxPlacementRef, f32)> = None;
            for (&key, placed) in &world.placed_boxes {
                if !placed.on || (group_id >= 0 && placed.id != group_id) {
                    continue;
                }
                let Ok(fk) = live_frame_key(&self.arena, key.frame()) else {
                    continue;
                };
                let Ok(bpos) = self.arena.frame_world_position(fk) else {
                    continue;
                };
                let dx = bpos[0] - entity_pos[0];
                let dy = bpos[1] - entity_pos[1];
                let dz = bpos[2] - entity_pos[2];
                let dsq = dx * dx + dy * dy + dz * dz;
                if dsq.is_finite() && best.is_none_or(|(_, b)| dsq < b) {
                    best = Some((key, dsq));
                }
            }
            best.map(|(k, _)| k)
        };

        if let Some(box_key) = chosen_box {
            if let Ok(box_fk) = live_frame_key(&self.arena, box_key.frame()) {
                save_m62_frame_once(&mut self.arena, &mut m62.saved_frames, box_fk);
                if let Some(ef) = entity_frame {
                    let _ = self.arena.link_frame(box_fk, Some(ef), 0);
                    let _ = self.arena.set_frame_position(box_fk, [0.0, 1.0, 0.5]);
                    let _ = self.arena.update_frame(box_fk);
                }
            }
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                if let Some(placed) = world.placed_boxes.get_mut(&box_key) {
                    placed.on = false;
                }
                if !m62.hidden_placed_boxes.contains(&box_key) {
                    m62.hidden_placed_boxes.push(box_key);
                }
                if let Ok(human) = world.human_mut(entity) {
                    human.runtime.box_index = group_id;
                    human.set_carried_box_frame(Some(box_key.frame()));
                }
            }
        } else if let Some(loader) = self.loader.as_mut() {
            if let Ok(human) = loader.content.actors.world.human_mut(entity) {
                human.runtime.box_index = group_id;
                human.set_carrying_box(true);
            }
        }
    }

    fn apply_entity_box_put(
        &mut self,
        m62: &mut M62SetpieceState,
        entity: ActorReferenceId,
        group_id: i32,
        already_counted_car: Option<ActorReferenceId>,
    ) {
        let entity_pos = self
            .resolve_live_actor_frame(entity)
            .and_then(|k| self.arena.frame_world_position(k).ok())
            .unwrap_or([0.0; 3]);
        let carried_frame = self
            .loader
            .as_ref()
            .and_then(|l| l.content.actors.world.human(entity).ok())
            .and_then(|h| match h.carried_box() {
                crate::human_actor::HumanCarriedFrame::Frame(f) => Some(f),
                _ => None,
            });
        let target_car = already_counted_car
            .and_then(|car| self.resolve_live_actor_frame(car).map(|frame| (car, frame)))
            .or_else(|| {
                let loader = self.loader.as_ref()?;
                find_nearest_live_car(
                    &loader.content.actors.world,
                    &mut self.arena,
                    entity_pos,
                    144.0,
                )
            });

        if let Some(box_ref) = carried_frame {
            if let Ok(box_fk) = live_frame_key(&self.arena, box_ref) {
                save_m62_frame_once(&mut self.arena, &mut m62.saved_frames, box_fk);
                if let Some((_, car_frame)) = target_car {
                    let _ = self.arena.link_frame(box_fk, Some(car_frame), 0);
                    let _ = self.arena.set_frame_position(box_fk, [0.0, 0.9, -1.0]);
                    let _ = self.arena.update_frame(box_fk);
                } else {
                    let primary = self
                        .scene()
                        .ok()
                        .flatten()
                        .and_then(|s| self.arena.scene_primary_sector(s).ok())
                        .map(|sec| sec.frame());
                    let _ = self.arena.link_frame(box_fk, primary, 0);
                    let _ = self.arena.set_frame_position(box_fk, entity_pos);
                    let _ = self.arena.update_frame(box_fk);
                }
            }
        }

        if let Some((car, _)) = target_car {
            if already_counted_car != Some(car) {
                *m62.car_box_counts
                    .entry((car.identity(), group_id))
                    .or_insert(0) += 1;
            }
        }

        if let Some(loader) = self.loader.as_mut() {
            if let Ok(human) = loader.content.actors.world.human_mut(entity) {
                human.set_carried_box_frame(None);
                human.runtime.box_index = -1;
            }
        }
    }

    fn apply_set_model_to_car(
        &mut self,
        m62: &mut M62SetpieceState,
        model_frame: FrameReferenceId,
    ) {
        let Ok(frame_key) = live_frame_key(&self.arena, model_frame) else {
            return;
        };
        save_m62_frame_once(&mut self.arena, &mut m62.saved_frames, frame_key);
        let mut cursor = self.arena.links(frame_key).ok().and_then(|l| l.parent);
        let mut resolved_car = None;
        for _ in 0..MAX_LOOKUP_VISITS {
            let Some(parent) = cursor else {
                break;
            };
            if let Ok(Some(slot)) = crate::actor_world::get_frame_actor(&self.arena, parent) {
                if let Ok(Some(actor)) = self.arena.actor_data_record(slot) {
                    if self.loader.as_ref().is_some_and(|l| {
                        l.content.actors.world.actor_type_word(actor) == Ok(ACTOR_CAR)
                    }) {
                        resolved_car = Some((actor, parent));
                        break;
                    }
                }
            }
            cursor = self.arena.links(parent).ok().and_then(|l| l.parent);
        }
        if resolved_car.is_none() {
            if let Ok(pos) = self.arena.frame_world_position(frame_key) {
                if let Some(loader) = self.loader.as_ref() {
                    if let Some((car, car_frame)) = find_nearest_live_car(
                        &loader.content.actors.world,
                        &mut self.arena,
                        pos,
                        64.0,
                    ) {
                        let _ = self.arena.link_frame(frame_key, Some(car_frame), 0);
                        let _ = self.arena.update_frame(frame_key);
                        resolved_car = Some((car, car_frame));
                    }
                }
            }
        }
        if let Some(entry) = m62
            .car_bound_models
            .iter_mut()
            .find(|m| m.frame == model_frame)
        {
            entry.car = resolved_car.map(|(a, _)| a);
            entry.car_frame = resolved_car.map(|(_, f)| f);
        }
    }

    fn apply_human_enter_to_truck(
        &mut self,
        m62: &mut M62SetpieceState,
        human: ActorReferenceId,
        truck: ActorReferenceId,
        enter: bool,
    ) {
        let Some(human_frame) = self.resolve_live_actor_frame(human) else {
            return;
        };
        let Some(truck_frame) = self.resolve_live_actor_frame(truck) else {
            return;
        };
        if enter {
            save_m62_frame_once(&mut self.arena, &mut m62.saved_frames, human_frame);
            let orig_parent = self.arena.links(human_frame).ok().and_then(|l| l.parent);
            let orig_pos = self
                .arena
                .frame_world_position(human_frame)
                .unwrap_or([0.0; 3]);
            let slot_idx = m62
                .truck_riders
                .values()
                .filter(|r| r.truck == truck)
                .count() as f32;
            let bed_offset = [
                if (slot_idx as usize).is_multiple_of(2) {
                    -0.45
                } else {
                    0.45
                },
                0.85,
                -1.2 - (slot_idx * 0.5),
            ];
            let _ = self.arena.link_frame(human_frame, Some(truck_frame), 0);
            let _ = self.arena.set_frame_position(human_frame, bed_offset);
            let _ = self.arena.update_frame(human_frame);
            let world_pos = self
                .arena
                .frame_world_position(human_frame)
                .unwrap_or(orig_pos);
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                if let Ok(h) = world.human_mut(human) {
                    h.set_car(Some(truck));
                    h.stop_script_motion();
                    h.runtime.pos = world_pos;
                }
                if let Ok(base) = world.state_mut_inner(human) {
                    base.set_pos(world_pos);
                }
            }
            m62.truck_riders.insert(
                human.identity(),
                TruckCargoRider {
                    human,
                    truck,
                    orig_parent,
                    orig_pos,
                },
            );
        } else {
            let rider = m62.truck_riders.remove(&human.identity());
            let truck_pos = self
                .arena
                .frame_world_position(truck_frame)
                .unwrap_or([0.0; 3]);
            let truck_dir = self
                .arena
                .frame_world_direction(truck_frame)
                .ok()
                .filter(|d| d.iter().all(|v| v.is_finite()))
                .unwrap_or([0.0, 0.0, 1.0]);
            let len = truck_dir[0].hypot(truck_dir[2]).max(1e-4);
            let exit_pos = [
                truck_pos[0] - (truck_dir[0] / len) * 3.0,
                truck_pos[1],
                truck_pos[2] - (truck_dir[2] / len) * 3.0,
            ];
            let primary_sector = self
                .scene()
                .ok()
                .flatten()
                .and_then(|s| self.arena.scene_primary_sector(s).ok())
                .map(|sec| sec.frame());
            let target_parent = rider
                .and_then(|r| r.orig_parent)
                .filter(|&p| self.arena.frame(p).is_ok())
                .or(primary_sector);
            let _ = self.arena.link_frame(human_frame, target_parent, 0);
            let _ = self.arena.set_frame_position(human_frame, exit_pos);
            let _ = self.arena.update_frame(human_frame);
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                if let Ok(h) = world.human_mut(human) {
                    h.set_car(None);
                    h.runtime.pos = exit_pos;
                }
                if let Ok(base) = world.state_mut_inner(human) {
                    base.set_pos(exit_pos);
                }
            }
        }
    }

    /// Advance continuous M62-D setpiece simulations (airplanes, wagons, box
    /// walkers, camera swing phase) once per script action tick.
    pub(in crate::mission_load_session) fn tick_m62_setpieces(
        &mut self,
        state: &mut MissionScriptTickState,
        dt_ms: u32,
    ) {
        let dt_s = dt_ms as f32 * 0.001;

        // 1. Advance `CAMERA_SETSWING` rocking phase smoothly.
        if state.m62.camera_swing.enabled {
            state.m62.camera_swing.phase_rad =
                (state.m62.camera_swing.phase_rad + dt_s * 1.45).rem_euclid(TAU);
        }

        // 2. Advance active scripted `C_airplane` flight + propeller spin + HUD damage.
        if !state.m62.airplanes.is_empty() {
            let plane_ids: Vec<u32> = state.m62.airplanes.keys().copied().collect();
            for id in plane_ids {
                let Some(mut plane) = state.m62.airplanes.get(&id).cloned() else {
                    continue;
                };
                let is_dead = self
                    .loader
                    .as_ref()
                    .and_then(|l| l.content.actors.world.actor_dead(plane.actor).ok())
                    .unwrap_or(false);
                if is_dead || (plane.engine_energy_left <= 0.0 && plane.engine_energy_right <= 0.0)
                {
                    plane.destroyed = true;
                    plane.engine_energy_left = 0.0;
                    plane.engine_energy_right = 0.0;
                }
                if plane.state == AIRPLANE_STATE_FLYING {
                    let accel = 5.0 * dt_s;
                    if plane.speed_mps < plane.target_speed_mps {
                        plane.speed_mps = (plane.speed_mps + accel).min(plane.target_speed_mps);
                    } else if plane.speed_mps > plane.target_speed_mps {
                        plane.speed_mps = (plane.speed_mps - accel).max(plane.target_speed_mps);
                    }
                    if let Some(frame) = self.resolve_live_actor_frame(plane.actor) {
                        save_m62_frame_once(&mut self.arena, &mut state.m62.saved_frames, frame);
                        if let Ok(pos) = self.arena.frame_world_position(frame) {
                            let mut dir = self
                                .arena
                                .frame_world_direction(frame)
                                .ok()
                                .filter(|d| {
                                    d.iter().all(|v| v.is_finite())
                                        && (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) > 1e-8
                                })
                                .unwrap_or([0.0, 0.0, 1.0]);
                            if plane.destroyed {
                                dir[1] = (dir[1] - 0.15 * dt_s).clamp(-0.6, 0.0);
                            }
                            let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2])
                                .sqrt()
                                .max(1e-4);
                            let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
                            let next_pos = [
                                pos[0] + unit[0] * plane.speed_mps * dt_s,
                                pos[1] + unit[1] * plane.speed_mps * dt_s,
                                pos[2] + unit[2] * plane.speed_mps * dt_s,
                            ];
                            if next_pos.iter().all(|v| v.is_finite()) {
                                let _ = self.arena.set_frame_position(frame, next_pos);
                                let _ = self.arena.set_frame_direction(frame, unit, 0.0);
                                let _ = self.arena.update_frame(frame);
                                if let Some(loader) = self.loader.as_mut() {
                                    if let Ok(base) =
                                        loader.content.actors.world.state_mut_inner(plane.actor)
                                    {
                                        base.set_pos(next_pos);
                                        base.set_dir(unit);
                                    }
                                }
                            }
                            if let Some(prop) = find_airplane_propeller_frame(&self.arena, frame) {
                                save_m62_frame_once(
                                    &mut self.arena,
                                    &mut state.m62.saved_frames,
                                    prop,
                                );
                                plane.propeller_angle_rad =
                                    (plane.propeller_angle_rad + dt_s * 24.0).rem_euclid(TAU);
                                if let Ok(q) = SQuat::try_make_axis_angle_reduced(
                                    [0.0, 0.0, 1.0],
                                    plane.propeller_angle_rad,
                                ) {
                                    let _ = self.arena.graph.assign_rotation(prop, q);
                                    let _ = self.arena.update_frame(prop);
                                }
                            }
                        }
                    }
                }
                if plane.show_damage {
                    if let Some(hud) = self.indicators.as_mut() {
                        hud.add_flags(AIRPLANE_INDF_REFULLING);
                        hud.set_progress(plane.damage_progress());
                    }
                }
                state.m62.airplanes.insert(id, plane);
            }
        }

        // 3. Update `C_wagon` last reached track node and fire bound `WagonSetEvent`.
        if !state.m62.wagons.is_empty() {
            let wagon_ids: Vec<u32> = state.m62.wagons.keys().copied().collect();
            for id in wagon_ids {
                let Some(mut wagon) = state.m62.wagons.get(&id).copied() else {
                    continue;
                };
                if let Some(frame) = self.resolve_live_actor_frame(wagon.wagon) {
                    if let Ok(wpos) = self.arena.frame_world_position(frame) {
                        if let Some(web) = self.navigation.web_path() {
                            let mut nearest: Option<(i32, f32)> = None;
                            for idx in 0..web.node_count() {
                                if let Some(node) = web.node(idx as usize) {
                                    let npos = node.pos();
                                    let dx = npos[0] - wpos[0];
                                    let dz = npos[2] - wpos[2];
                                    let dsq = dx * dx + dz * dz;
                                    if dsq.is_finite()
                                        && dsq <= 16.0
                                        && nearest.is_none_or(|(_, b)| dsq < b)
                                    {
                                        nearest = Some((i32::from(node.id()), dsq));
                                    }
                                }
                            }
                            if let Some((node_id, _)) = nearest {
                                wagon.last_node = node_id;
                            }
                        }
                    }
                }
                let start_node = *wagon.initial_node.get_or_insert(wagon.last_node);
                let reached_target = match wagon.target_node {
                    Some(target) => wagon.last_node == target && wagon.last_node != start_node,
                    None => wagon.last_node >= 0 && wagon.last_node != start_node,
                };
                if !wagon.event_fired && wagon.event_id != 0 && reached_target {
                    if let Some(recipient) = wagon.event_target {
                        if let Some(loader) = self.loader.as_mut() {
                            let _ = loader.content.actors.world.program_set_event(
                                recipient,
                                wagon.event_id,
                                Some(self.game_inline.act_state_changed_mut()),
                            );
                        }
                        wagon.event_fired = true;
                    }
                }
                state.m62.wagons.insert(id, wagon);
            }
        }

        // 4. Advance `ENEMY_BOX_GOTO` walkers toward their target crate frame.
        if !state.m62.box_orders.is_empty() {
            let order_ids: Vec<u32> = state.m62.box_orders.keys().copied().collect();
            for id in order_ids {
                let Some(order) = state.m62.box_orders.get(&id).copied() else {
                    continue;
                };
                let Some(entity_frame) = self.resolve_live_actor_frame(order.entity) else {
                    state.m62.box_orders.remove(&id);
                    continue;
                };
                let Some(target_ref) = order.target_frame else {
                    state.m62.box_orders.remove(&id);
                    continue;
                };
                let Ok(target_key) = live_frame_key(&self.arena, target_ref) else {
                    state.m62.box_orders.remove(&id);
                    continue;
                };
                let (Ok(cur_pos), Ok(dst_pos)) = (
                    self.arena.frame_world_position(entity_frame),
                    self.arena.frame_world_position(target_key),
                ) else {
                    continue;
                };
                let dx = dst_pos[0] - cur_pos[0];
                let dz = dst_pos[2] - cur_pos[2];
                let dist = dx.hypot(dz);
                if !dist.is_finite() || dist <= order.stop_dist.max(0.25) {
                    state.m62.box_orders.remove(&id);
                    continue;
                }
                save_m62_frame_once(&mut self.arena, &mut state.m62.saved_frames, entity_frame);
                let step = (2.1 * dt_s).min(dist - order.stop_dist.max(0.25));
                if step > 0.0 {
                    let dir = [dx / dist, 0.0, dz / dist];
                    let next_pos = [
                        cur_pos[0] + dir[0] * step,
                        cur_pos[1],
                        cur_pos[2] + dir[2] * step,
                    ];
                    let _ = self.arena.set_frame_position(entity_frame, next_pos);
                    let _ = self.arena.set_frame_direction(entity_frame, dir, 0.0);
                    let _ = self.arena.update_frame(entity_frame);
                    if let Some(loader) = self.loader.as_mut() {
                        let world = &mut loader.content.actors.world;
                        if let Ok(h) = world.human_mut(order.entity) {
                            h.runtime.pos = next_pos;
                            h.set_dir(dir);
                        }
                        if let Ok(base) = world.state_mut_inner(order.entity) {
                            base.set_pos(next_pos);
                            base.set_dir(dir);
                        }
                    }
                }
            }
        }
    }

    /// Execute any queued incremental `CITYCACHING_TICK` city `cache.bin`
    /// streaming steps outside any active `Pc24PrecisionState` scope.
    pub(in crate::mission_load_session) fn drain_pending_city_caching_ticks(
        &mut self,
        state: &mut MissionScriptTickState,
    ) {
        if state.m62.pending_city_caching_steps == 0 {
            return;
        }
        if crate::native_precision::current_precision().is_some() {
            return;
        }
        let steps = std::mem::take(&mut state.m62.pending_city_caching_steps);
        let focus = self.game_inline.player_pos();
        let focus = if focus.iter().all(|v| v.is_finite()) {
            focus
        } else {
            [0.0; 3]
        };
        for _ in 0..steps {
            let _ = self.tick_base_blocks_in_session_bounded(
                focus,
                BASE_BLOCK_STREAM_RADIUS_M,
                Some(1),
            );
        }
    }

    /// Deliver `SETNPCKILLEVENT` callbacks matching a dying NPC's frame name.
    pub(in crate::mission_load_session) fn notify_m62_npc_kill_events(
        &mut self,
        state: &mut MissionScriptTickState,
        dying_actor: ActorReferenceId,
    ) {
        if state.m62.npc_kill_events.is_empty() {
            return;
        }
        let frame_name = self
            .loader
            .as_ref()
            .and_then(|loader| {
                super::program_frame_name(&loader.content.actors.world, &self.arena, dying_actor)
            })
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .unwrap_or_default();
        if frame_name.is_empty() {
            return;
        }
        let matched: Vec<(ActorReferenceId, i32)> = state
            .m62
            .npc_kill_events
            .iter()
            .filter(|listener| wildcard_match_ascii_ci(&listener.name_pattern, &frame_name))
            .map(|listener| (listener.listener_actor, listener.event_id))
            .collect();
        if matched.is_empty() {
            return;
        }
        let Some(loader) = self.loader.as_mut() else {
            return;
        };
        let world = &mut loader.content.actors.world;
        for (listener_actor, event_id) in matched {
            let _ = world.program_set_event(
                listener_actor,
                event_id,
                Some(self.game_inline.act_state_changed_mut()),
            );
            push_capped(
                &mut state.m62.fired_npc_kill_events,
                (listener_actor, event_id, dying_actor),
            );
        }
    }

    /// Fire any registered `SETPLAYERWFALLEVENT` script callback when the
    /// player falls into water.
    pub(in crate::mission_load_session) fn fire_player_wfall_event(&mut self) -> bool {
        let Some((recipient, event_id)) = self.gameplay_tick.mission_scripts.m62.player_wfall_event
        else {
            return false;
        };
        if event_id == 0 {
            return false;
        }
        let Some(loader) = self.loader.as_mut() else {
            return false;
        };
        let fired = loader
            .content
            .actors
            .world
            .program_set_event(
                recipient,
                event_id,
                Some(self.game_inline.act_state_changed_mut()),
            )
            .is_ok();
        if fired {
            self.gameplay_tick
                .mission_scripts
                .m62
                .player_wfall_fired_count = self
                .gameplay_tick
                .mission_scripts
                .m62
                .player_wfall_fired_count
                .saturating_add(1);
        }
        fired
    }

    /// Restore all scene frames mutated by M62-D setpieces back to their exact
    /// original parent, position, rotation, and visibility for zero-leak teardown.
    pub(in crate::mission_load_session) fn restore_m62_setpiece_frames(
        &mut self,
        m62: &mut M62SetpieceState,
    ) {
        if let Some(level) = self.collision.level_mut() {
            for (idx, orig_props) in m62.saved_deleted_coll_volumes.drain(..).rev() {
                if let Some(volume) = level.volumes.get_mut(idx) {
                    volume.properties = orig_props;
                }
            }
        }
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            for (box_key, orig_on, orig_flags, was_in_cell) in
                m62.saved_deleted_placed_boxes.drain(..).rev()
            {
                if let Some(placed) = world.placed_boxes.get_mut(&box_key) {
                    placed.on = orig_on;
                    placed.coll.flags = orig_flags;
                    if was_in_cell
                        && !placed.coll.in_cell()
                        && self.collision.dynamic_grid().is_some()
                    {
                        let _ = self.collision.dyn_insert(&mut placed.coll);
                    }
                }
            }
            for saved in m62.saved_deleted_actor_colliders.drain(..).rev() {
                if let Some((on, unknown)) = saved.car_dyn_colls_on {
                    if let Ok(car) = world.car_mut(saved.actor) {
                        car.set_dynamic_colls_on(on, unknown);
                        let handles = car.session_handles_mut();
                        for (key, orig_flags, was_in_cell, was_in_handles) in saved.objects {
                            if let Some(obj) = handles
                                .dyn_coll_objects
                                .iter_mut()
                                .find(|obj| obj.key() == key)
                            {
                                obj.flags = orig_flags;
                                if was_in_cell
                                    && !obj.in_cell()
                                    && self.collision.dynamic_grid().is_some()
                                {
                                    let _ = self.collision.dyn_insert(obj);
                                }
                            }
                            if was_in_handles && !handles.dyn_colls.contains(&key) {
                                handles.dyn_colls.push(key);
                            }
                        }
                    }
                } else if let Some(active) = saved.human_colls_active {
                    if let Ok(human) = world.human_mut(saved.actor) {
                        human.runtime.colls_active = active;
                        for (key, orig_flags, was_in_cell, _) in saved.objects {
                            if let Some(obj) = human
                                .runtime
                                .coll_objects
                                .iter_mut()
                                .flatten()
                                .find(|obj| obj.key() == key)
                            {
                                obj.flags = orig_flags;
                                if was_in_cell
                                    && !obj.in_cell()
                                    && self.collision.dynamic_grid().is_some()
                                {
                                    let _ = self.collision.dyn_insert(obj);
                                }
                            }
                        }
                    }
                }
            }
            for key in m62.hidden_placed_boxes.drain(..) {
                if let Some(placed) = world.placed_boxes.get_mut(&key) {
                    placed.on = true;
                }
            }
            for (_, ride) in std::mem::take(&mut m62.railway_riders) {
                if let Ok(h) = world.human_mut(ride.entity) {
                    h.set_car(None);
                }
            }
            for (_, rider) in std::mem::take(&mut m62.truck_riders) {
                if let Ok(h) = world.human_mut(rider.human) {
                    h.set_car(None);
                }
            }
        }
        for saved in m62.saved_frames.drain(..).rev() {
            if self.arena.frame(saved.frame).is_err() {
                continue;
            }
            let parent = saved.orig_parent.filter(|&p| self.arena.frame(p).is_ok());
            let _ = self.arena.link_frame(saved.frame, parent, 0);
            let _ = self.arena.set_frame_position(saved.frame, saved.orig_pos);
            let _ = self
                .arena
                .graph
                .assign_rotation(saved.frame, saved.orig_rot);
            let _ = self.arena.set_frame_on(saved.frame, saved.orig_on);
            let _ = self.arena.update_frame(saved.frame);
        }
        if let Some(hud) = self.indicators.as_mut() {
            hud.remove_flags(AIRPLANE_INDF_REFULLING);
        }
    }
}
