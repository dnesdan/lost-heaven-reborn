//! Live gameplay wiring for M59-A `RuntimeEffect` variants, the 10 previously
//! stubbed gameplay opcodes, `CONSOLE_ADDTEXT` HUD toasts, and real `AiGroups`
//! squad coordination (`crate::ai_groups_follow::AiGroups`).
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::super::city_tick;
use super::super::game_tick::script_actions::ActionOwners;
use super::super::game_tick::script_vehicle::ScriptVehicleOwners;
use super::super::MissionLoadSession;
use super::{presentation, push_capped, MissionScriptTickReport, MissionScriptTickState};
use crate::actor_world::{ActorPhase, ActorVtable, ActorWorld, ACTSTATE_NONE};
use crate::ai_entity_core::{ENTITY_STATE_HOSTILE, ENTITY_STATE_PANIC, ENTITY_STATE_SCRIPT};
use crate::ai_groups_follow::{
    AiGroup, AiGroupEvent, AiGroupMember, AiGroups, AIGROUPEVENT_UNDER_ATTACK, GROUPADD_BOTH,
    GROUPADD_CAST, GROUPADD_RECEIVE,
};
use crate::ai_logs_fight_police::{
    AiLogs as Relations, ENTITY_FACTION_FRIEND, LOGREL_ENEMY, LOGREL_FRIEND,
};
use crate::collision_queries::COLLHF_DISABLED;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::dabing::{DabingFaceId, DabingFaceSink, DabingSpeakerId};
use crate::door_actor::DoorMotionState;
use crate::entity_actor::game_init::{AiCharacterLog, ENTITYF_NOSTATESWITCH};
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_transform::FrameKey;
use crate::game_collision::{GameCollision, NoDynamicCollisionResolver};
use crate::game_housekeeping::GameInlineState;
use crate::human_actor::{
    ACTOR_CAR, ACTOR_ENTITY, ACTOR_HUMAN, ACTOR_PLAYER, HUMAN_PROPERTY_ENERGY, HUMAN_SEAT_NONE,
};
use crate::indicators::{
    IndicatorsState, INDF_CAR_DAMAGE, INDF_RADAR, INDF_SPEED_LIMITER, INDF_TACHOMETR,
    INDF_WINGMAN1, INDF_WINGMAN2, INDF_WINGMAN3, INDF_WINGMAN4,
};
use crate::original_program::{RuntimeEffect, RuntimeView};
use crate::police_state::PoliceGameInitState;
use crate::scene_weather::WsParam;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::session_hud_overlay::{load_localized_text_db, HudTextLookup};
use crate::session_vehicle_audio_bridge::speech::Speaker;
use crate::session_vehicle_audio_bridge::VehicleDriveState;

/// Default display duration (ms) for a scripted `CONSOLE_ADDTEXT` HUD toast.
pub(crate) const CONSOLE_TOAST_DURATION_MS: u32 = 3500;
/// Maximum queued `CONSOLE_ADDTEXT` HUD toasts retained simultaneously.
const MAX_PENDING_CONSOLE_TOASTS: usize = 16;

/// Extended weather parameters controlled by `WEATHER_SETPARAM` (`208`) beyond
/// the core on/count/density/wind/snow fields.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherParamState {
    pub speed: f32,
    pub len: f32,
    pub width: f32,
    pub color_high: u32,
    pub color_low: u32,
    pub max_dist: f32,
    pub max_height: f32,
    pub sectors: bool,
    pub dummies: bool,
    pub mode: u32,
}

/// Live script weather override controlled by `WEATHER_RESET` (`207`) and
/// `WEATHER_SETPARAM` (`208`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptWeatherOverride {
    pub active: bool,
    pub on: bool,
    pub count: i32,
    pub density: f32,
    pub wind: [f32; 3],
    pub snow: bool,
    pub rain_intensity_override: Option<f32>,
    pub params: WeatherParamState,
}

impl ScriptWeatherOverride {
    fn recompute_rain_intensity(&mut self) {
        if !self.on {
            self.rain_intensity_override = Some(0.0);
        } else if self.count > 0 {
            self.rain_intensity_override = Some((self.count as f32 / 800.0).clamp(0.20, 1.0));
        } else if self.density.is_finite() && self.density > 0.0 {
            self.rain_intensity_override = Some(self.density.clamp(0.10, 1.0));
        } else {
            self.rain_intensity_override = Some(0.65);
        }
    }

    pub(crate) fn apply_ws_param(&mut self, ws_param: WsParam, value_bits: u32) {
        self.active = true;
        match ws_param {
            WsParam::On => {
                self.on = value_bits != 0;
            }
            WsParam::SectorTest => {
                self.params.sectors = value_bits != 0;
            }
            WsParam::DummyTest => {
                self.params.dummies = value_bits != 0;
            }
            WsParam::Color => {
                self.params.color_high = value_bits;
            }
            WsParam::Color2 => {
                self.params.color_low = value_bits;
            }
            WsParam::Density => {
                let d = f32::from_bits(value_bits);
                if d.is_finite() {
                    self.density = d.max(0.0);
                }
            }
            WsParam::Size => {
                let s = f32::from_bits(value_bits);
                if s.is_finite() {
                    let clamped = s.max(0.0);
                    self.params.len = clamped;
                    self.params.width = clamped;
                }
            }
            WsParam::Speed => {
                let spd = f32::from_bits(value_bits);
                if spd.is_finite() {
                    self.params.speed = spd.max(0.0);
                }
            }
            WsParam::RangeX => {
                let rx = f32::from_bits(value_bits);
                if rx.is_finite() {
                    self.params.max_dist = rx.max(0.0);
                }
            }
            WsParam::RangeY => {
                let ry = f32::from_bits(value_bits);
                if ry.is_finite() {
                    self.params.max_height = ry.max(0.0);
                }
            }
            WsParam::Count => {
                self.count = (value_bits as i32).max(0);
            }
            WsParam::WindX => {
                let w = f32::from_bits(value_bits);
                if w.is_finite() {
                    self.wind[0] = w;
                }
            }
            WsParam::WindY => {
                let w = f32::from_bits(value_bits);
                if w.is_finite() {
                    self.wind[1] = w;
                }
            }
            WsParam::WindZ => {
                let w = f32::from_bits(value_bits);
                if w.is_finite() {
                    self.wind[2] = w;
                }
            }
            WsParam::Snow => {
                self.snow = value_bits != 0;
            }
            WsParam::Mode => {
                self.params.mode = value_bits;
            }
            WsParam::Last => {}
        }
        self.recompute_rain_intensity();
    }
}

/// Active fleeing-car escape order installed by `ENEMY_CAR_ESCAPE` (`0x100d`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptCarEscapeOrder {
    pub actor: ActorReferenceId,
    pub car: ActorReferenceId,
    pub target: ActorReferenceId,
    pub destination: FrameReferenceId,
    pub stop: bool,
    pub speed_mps: f32,
    pub escape_dist: f32,
    pub factor: f32,
}

/// Active tactical movement order issued by `ENEMY_ENTER_DOOR`,
/// `ENEMY_MOVE_TO_FRAME`, `ENEMY_ACTION_RUNCLOSERTO`, `ENEMY_ACTION_STEPAWAY`,
/// `ENEMY_ACTION_STRAFE`, or `ENEMY_ACTION_JUMP`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TacticalMoveOrder {
    EnterDoor {
        door: ActorReferenceId,
        close: bool,
        opened: bool,
    },
    MoveToFrame {
        frame: FrameReferenceId,
        stop_dist: f32,
        run: bool,
    },
    RunCloserTo {
        target: ActorReferenceId,
        stop_dist: f32,
    },
    StepAway {
        target: ActorReferenceId,
        retreat_dist: f32,
    },
    Strafe {
        remaining_ms: u32,
        right: bool,
    },
    Jump {
        elapsed_ms: u32,
        duration_ms: u32,
        base_y: Option<f32>,
        flags: u32,
    },
}

/// Deferred world/arena mutations queued during `RuntimeBackend::effect` and
/// applied synchronously as soon as `ActorWorld` and `ModelArena` borrows return.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PendingM59WorldEffects {
    pub(crate) disable_colls: Vec<FrameReferenceId>,
    pub(crate) wingman_removals: Vec<(ActorReferenceId, i32)>,
    pub(crate) human_deaths: Vec<ActorReferenceId>,
    pub(crate) car_speeds: Vec<(ActorReferenceId, f32)>,
    pub(crate) human_from_car: Vec<(ActorReferenceId, FrameReferenceId)>,
    pub(crate) destroy_physical_objects: Vec<FrameReferenceId>,
    pub(crate) stop_talks: Vec<ActorReferenceId>,
    pub(crate) car_repairs: Vec<ActorReferenceId>,
    pub(crate) entity_set_states: Vec<(ActorReferenceId, u32, u32, f32)>,
    pub(crate) group_memberships: Vec<(ActorReferenceId, u32)>,
    pub(crate) group_alerts: Vec<(u32, ActorReferenceId, ActorReferenceId, Vec<u32>)>,
    pub(crate) group_disbands: Vec<Vec<u32>>,
    pub(crate) console_toast_ids: Vec<u32>,
    pub(crate) pending_human_model_swaps: Vec<(u32, String)>,
}

impl PendingM59WorldEffects {
    pub(crate) fn is_empty(&self) -> bool {
        self.disable_colls.is_empty()
            && self.wingman_removals.is_empty()
            && self.human_deaths.is_empty()
            && self.car_speeds.is_empty()
            && self.human_from_car.is_empty()
            && self.destroy_physical_objects.is_empty()
            && self.stop_talks.is_empty()
            && self.car_repairs.is_empty()
            && self.entity_set_states.is_empty()
            && self.group_memberships.is_empty()
            && self.group_alerts.is_empty()
            && self.group_disbands.is_empty()
            && self.console_toast_ids.is_empty()
            && self.pending_human_model_swaps.is_empty()
    }
}

/// Borrowed view over M59-B persistent state shared by both
/// [`super::LiveScriptProgramEffects`] and [`super::super::SessionProgramEffects`].
pub(crate) struct M59StateRefs<'a> {
    pub(crate) frame_lm_levels: &'a mut BTreeMap<u32, i32>,
    pub(crate) disabled_coll_frames: &'a mut BTreeSet<u32>,
    pub(crate) human_model_overrides: &'a mut BTreeMap<u32, String>,
    pub(crate) script_killed_actors: &'a mut Vec<ActorReferenceId>,
    pub(crate) script_car_speeds: &'a mut BTreeMap<u32, f32>,
    pub(crate) car_tank_hit_counts: &'a mut BTreeMap<u32, (i32, i32)>,
    pub(crate) destroyed_physical_frames: &'a mut BTreeSet<u32>,
    pub(crate) car_damage_visible: &'a mut bool,
    pub(crate) next_ai_group_id: &'a mut u32,
    pub(crate) ai_groups: &'a mut Vec<(u32, ActorReferenceId)>,
    pub(crate) ai_groups_state: &'a mut AiGroups,
    pub(crate) active_car_escapes: &'a mut Vec<ScriptCarEscapeOrder>,
    pub(crate) entity_ai_states: &'a mut BTreeMap<u32, (u32, u32, u32)>,
    pub(crate) blocked_web_nodes: &'a mut BTreeSet<u16>,
    pub(crate) script_weather: &'a mut ScriptWeatherOverride,
    pub(crate) unbreakable_cars: &'a mut BTreeSet<u32>,
    pub(crate) tactical_orders: &'a mut Vec<(ActorReferenceId, TacticalMoveOrder)>,
    pub(crate) staged_speech_ids: &'a mut Vec<(Option<ActorReferenceId>, u32)>,
    pub(crate) console_text_ids: &'a mut Vec<u32>,
    pub(crate) pending_console_toast_ids: &'a mut VecDeque<u32>,
    pub(crate) active_console_toast_id: &'a mut Option<(u32, u32)>,
    pub(crate) pending: &'a mut PendingM59WorldEffects,
}

impl MissionScriptTickState {
    pub(crate) fn m59_refs(&mut self) -> M59StateRefs<'_> {
        M59StateRefs {
            frame_lm_levels: &mut self.frame_lm_levels,
            disabled_coll_frames: &mut self.disabled_coll_frames,
            human_model_overrides: &mut self.human_model_overrides,
            script_killed_actors: &mut self.script_killed_actors,
            script_car_speeds: &mut self.script_car_speeds,
            car_tank_hit_counts: &mut self.car_tank_hit_counts,
            destroyed_physical_frames: &mut self.destroyed_physical_frames,
            car_damage_visible: &mut self.car_damage_visible,
            next_ai_group_id: &mut self.next_ai_group_id,
            ai_groups: &mut self.ai_groups,
            ai_groups_state: &mut self.ai_groups_state,
            active_car_escapes: &mut self.active_car_escapes,
            entity_ai_states: &mut self.entity_ai_states,
            blocked_web_nodes: &mut self.blocked_web_nodes,
            script_weather: &mut self.script_weather,
            unbreakable_cars: &mut self.unbreakable_cars,
            tactical_orders: &mut self.tactical_orders,
            staged_speech_ids: &mut self.staged_speech_ids,
            console_text_ids: &mut self.console_text_ids,
            pending_console_toast_ids: &mut self.pending_console_toast_ids,
            active_console_toast_id: &mut self.active_console_toast_id,
            pending: &mut self.pending_m59,
        }
    }

    /// Returns the active pre-resolved localized Czech/UTF-8 console toast, if any.
    pub fn active_console_toast_text(&self) -> Option<&str> {
        if let Some((_, ref text, remaining)) = self.active_console_toast {
            if remaining > 0 && !text.is_empty() {
                return Some(text.as_str());
            }
        }
        self.pending_console_toasts
            .front()
            .filter(|s| !s.is_empty())
            .map(String::as_str)
    }

    /// Returns the active `CONSOLE_ADDTEXT` ID for external `text_db` lookup.
    pub fn active_console_toast_id(&self) -> Option<u32> {
        if let Some((id, remaining)) = self.active_console_toast_id {
            if remaining > 0 {
                return Some(id);
            }
        }
        self.pending_console_toast_ids.front().copied()
    }

    /// Advance active `CONSOLE_ADDTEXT` toast timers by `dt_ms` and promote the
    /// next queued toast once the current one expires.
    pub fn tick_console_toasts(&mut self, dt_ms: u32) {
        if let Some((_, _, remaining)) = &mut self.active_console_toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.active_console_toast = None;
            }
        }
        if self.active_console_toast.is_none() {
            if let Some(text) = self.pending_console_toasts.pop_front() {
                self.active_console_toast = Some((None, text, CONSOLE_TOAST_DURATION_MS));
            }
        }
        if let Some((_, remaining)) = &mut self.active_console_toast_id {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.active_console_toast_id = None;
            }
        }
        if self.active_console_toast_id.is_none() {
            if let Some(id) = self.pending_console_toast_ids.pop_front() {
                self.active_console_toast_id = Some((id, CONSOLE_TOAST_DURATION_MS));
            }
        }
    }

    /// Look up the recorded lightmap level for `frame`, if set via `SETLMLEVEL`.
    pub fn frame_lm_level(&self, frame: FrameReferenceId) -> Option<i32> {
        self.frame_lm_levels.get(&frame.identity()).copied()
    }

    /// Returns `true` if `car` is currently marked invulnerable via `CAR_UNBREAKABLE`.
    pub fn is_car_unbreakable(&self, car: ActorReferenceId) -> bool {
        self.unbreakable_cars.contains(&car.identity())
    }
}

fn wingman_flag_for_slot(slot: i32) -> Option<u32> {
    match slot {
        0 => Some(INDF_WINGMAN1),
        1 => Some(INDF_WINGMAN2),
        2 => Some(INDF_WINGMAN3),
        3 => Some(INDF_WINGMAN4),
        _ => None,
    }
}

fn ensure_ai_group(groups: &mut AiGroups, group_id: u32) -> Option<&mut AiGroup> {
    if group_id == 0 {
        return None;
    }
    let id_i32 = group_id as i32;
    if groups.get_group(group_id).is_none() {
        groups.groups.push(AiGroup::new(id_i32));
        if groups.last_id < id_i32 {
            groups.last_id = id_i32;
        }
    }
    groups.get_group_mut(group_id)
}

fn upsert_tactical_order(
    orders: &mut Vec<(ActorReferenceId, TacticalMoveOrder)>,
    actor: ActorReferenceId,
    order: TacticalMoveOrder,
) {
    if let Some(existing) = orders.iter_mut().find(|(a, _)| *a == actor) {
        existing.1 = order;
    } else {
        push_capped(orders, (actor, order));
    }
}

/// Execute any of the M59-A / M59-B live gameplay effects immediately on the
/// borrowed session owners and queue any `ActorWorld`/`ModelArena` mutations
/// for synchronous drain right after the VM dispatch pass.
///
/// Returns `Ok(true)` if `effect` was handled here, or `Ok(false)` if not an
/// M59 effect variant.
#[allow(clippy::too_many_arguments)]
pub(in crate::mission_load_session) fn handle_m59_effect(
    fields: &mut RuntimeView<'_>,
    effect: RuntimeEffect,
    m59: &mut M59StateRefs<'_>,
    presentation: &mut presentation::PresentationOwners<'_>,
    vehicles: &mut ScriptVehicleOwners<'_>,
    game: &mut GameInlineState,
    police: &mut PoliceGameInitState,
    ai_police: &crate::ai_manager::AiPoliceNastenka,
    actions: &mut ActionOwners<'_>,
    indicators: Option<&mut IndicatorsState>,
) -> Result<bool, String> {
    use RuntimeEffect::*;
    match effect {
        SetLmLevel { frame, level } => {
            m59.frame_lm_levels.insert(frame.identity(), level);
        }
        DisableColls { frame } => {
            m59.disabled_coll_frames.insert(frame.identity());
            let key = FrameKey(frame.identity());
            if let Some(level) = vehicles.collision.level_mut() {
                for volume in &mut level.volumes {
                    if volume.frame == Some(key) {
                        volume.properties |= COLLHF_DISABLED;
                    }
                }
            }
            m59.pending.disable_colls.push(frame);
        }
        WingmanDelIndicator { actor, slot } => {
            if let Some(flag) = wingman_flag_for_slot(slot) {
                if let Some(hud) = indicators {
                    hud.remove_flags(flag);
                }
            }
            m59.pending.wingman_removals.push((actor, slot));
        }
        HumanChangeModel {
            actor,
            name,
            name_len,
        } => {
            let full_bytes = fields
                .human_change_model_name()
                .unwrap_or_else(|| &name[..usize::from(name_len).min(name.len())]);
            let model_name = String::from_utf8_lossy(full_bytes)
                .trim_end_matches('\0')
                .to_owned();
            if !model_name.is_empty() {
                m59.human_model_overrides
                    .insert(actor.identity(), model_name.clone());
                m59.pending
                    .pending_human_model_swaps
                    .push((actor.identity(), model_name));
            }
        }
        HumanDeath { actor } => {
            if !m59.script_killed_actors.contains(&actor) {
                push_capped(m59.script_killed_actors, actor);
            }
            m59.pending.human_deaths.push(actor);
        }
        CarSetSpeed {
            car,
            speed_mps_bits,
        } => {
            let raw = f32::from_bits(speed_mps_bits);
            let speed_mps = if raw.is_finite() { raw } else { 0.0 };
            m59.script_car_speeds.insert(car.identity(), speed_mps);
            if vehicles.gameplay.in_car == Some(car) {
                vehicles.gameplay.car_speed_mps = speed_mps;
                vehicles.gameplay.prev_car_speed_mps = speed_mps;
                vehicles.gameplay.vehicle_drive.speed_mps = speed_mps;
                game.set_player_speed(speed_mps.abs());
            }
            for traffic in &mut vehicles.gameplay.city_tick.traffic_cars {
                if traffic.car_actor == Some(car) {
                    traffic.speed_mps = speed_mps.abs();
                }
            }
            m59.pending.car_speeds.push((car, speed_mps));
        }
        HumanFromCar { human, frame } => {
            m59.pending.human_from_car.push((human, frame));
        }
        GetPoliceNumPredators {
            human,
            float_register,
        } => {
            let mut unique_pursuers = BTreeSet::new();
            for &actor in police.pursuing_actors(human) {
                unique_pursuers.insert(actor.identity());
            }
            for action in ai_police.actions() {
                if action.suspect.is_some_and(|s| s.identity() == human) {
                    for &member in &action.members {
                        unique_pursuers.insert(member.identity());
                    }
                }
            }
            let is_player = game
                .get_player()
                .is_some_and(|player| player.identity() == human);
            let mut count = unique_pursuers.len();
            if is_player {
                let mut host_cruisers = 0usize;
                for cruiser in vehicles.gameplay.police_pursuers() {
                    if cruiser
                        .car_actor
                        .is_none_or(|a| !unique_pursuers.contains(&a.identity()))
                    {
                        host_cruisers += 1;
                    }
                }
                count = count.saturating_add(host_cruisers);
                if count == 0 && vehicles.gameplay.police_tier() > 0 {
                    count = 1;
                }
            }
            if let Some(bank) = fields.floats.as_mut() {
                if let Some(slot) = bank.get_mut(float_register) {
                    *slot = count as f32;
                }
            }
        }
        SetTankHitCount { car, count } => {
            let clamped = count.max(0);
            m59.car_tank_hit_counts
                .insert(car.identity(), (clamped, clamped));
        }
        DestroyPhysicalObject { frame } => {
            m59.destroyed_physical_frames.insert(frame.identity());
            m59.pending.destroy_physical_objects.push(frame);
        }
        HumanStopTalk { actor } => {
            m59.staged_speech_ids
                .retain(|(speaker, _)| *speaker != Some(actor));
            if let Some(active) = vehicles.gameplay.active_speech.as_ref() {
                if active.playback.owner.speaker() == Some(Speaker::Human(actor)) {
                    active.playback.stop.stop();
                }
            }
            m59.pending.stop_talks.push(actor);
        }
        CarDamageVisible(on) => {
            *m59.car_damage_visible = on;
            presentation.player.set_can_car_damage(on);
            if let Some(hud) = indicators {
                if on {
                    hud.add_flags(INDF_CAR_DAMAGE);
                    if vehicles.gameplay.in_car.is_some() {
                        let health = vehicles.gameplay.combat.car_health;
                        let dmg = if health.is_finite() {
                            (1.0 - (health / 100.0)).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        hud.set_car_damage(dmg);
                    }
                } else {
                    hud.remove_flags(INDF_CAR_DAMAGE);
                }
            }
        }
        EntityGroupNew {
            actor,
            float_register,
        } => {
            let group_id = m59.ai_groups_state.new_group();
            *m59.next_ai_group_id = group_id;
            if let Some(group) = m59.ai_groups_state.get_group_mut(group_id) {
                group.members.push(AiGroupMember {
                    entity: actor.identity(),
                    role: GROUPADD_BOTH as i32,
                });
            }
            push_capped(m59.ai_groups, (group_id, actor));
            m59.pending.group_memberships.push((actor, group_id));
            if let Some(bank) = fields.floats.as_mut() {
                if let Some(slot) = bank.get_mut(float_register) {
                    *slot = group_id as f32;
                }
            }
        }
        EntityGroupAdd {
            actor,
            group_id,
            member,
            priority,
        } => {
            let target_member = member.unwrap_or(actor);
            let role = match priority {
                1 => GROUPADD_RECEIVE,
                2 => GROUPADD_CAST,
                _ => GROUPADD_BOTH,
            };
            if let Some(group) = ensure_ai_group(m59.ai_groups_state, group_id) {
                if !group
                    .members
                    .iter()
                    .any(|m| m.entity == target_member.identity())
                {
                    group.members.push(AiGroupMember {
                        entity: target_member.identity(),
                        role: role as i32,
                    });
                    group.events.clear();
                }
            }
            if !m59.ai_groups.contains(&(group_id, target_member)) {
                push_capped(m59.ai_groups, (group_id, target_member));
            }
            m59.pending
                .group_memberships
                .push((target_member, group_id));
        }
        EntityGroupAddCar {
            actor: _,
            group_id,
            car,
            factor_bits,
        } => {
            let raw = f32::from_bits(factor_bits);
            let factor = if raw.is_finite() && raw > 0.0 {
                raw
            } else {
                1.0
            };
            if let Some(group) = ensure_ai_group(m59.ai_groups_state, group_id) {
                group.add_car(car.identity(), factor);
            }
        }
        EntityGroupChcipniHajzle {
            actor,
            group_id,
            target,
        } => {
            let now = game.get_game_time().max(0) as u32;
            let mut receivers = Vec::new();
            if let Some(group) = m59.ai_groups_state.get_group_mut(group_id) {
                if !group.attackers.contains(&target.identity()) {
                    group.attackers.push(target.identity());
                }
                group.events.push(AiGroupEvent {
                    event_type: AIGROUPEVENT_UNDER_ATTACK,
                    time: now,
                    damage: 100.0,
                    entity: actor.identity(),
                    attacker: target.identity(),
                });
                for member in &group.members {
                    if group.can_receive(member.entity) {
                        receivers.push(member.entity);
                    }
                }
            }
            m59.pending
                .group_alerts
                .push((group_id, actor, target, receivers));
        }
        GroupDisband { group_id } => {
            let mut former_members = Vec::new();
            if let Some(pos) = m59
                .ai_groups_state
                .groups
                .iter()
                .position(|g| g.id == group_id as i32)
            {
                let removed = m59.ai_groups_state.groups.remove(pos);
                former_members.extend(removed.members.iter().map(|m| m.entity));
            }
            for &(gid, actor) in m59.ai_groups.iter() {
                if gid == group_id && !former_members.contains(&actor.identity()) {
                    former_members.push(actor.identity());
                }
            }
            m59.ai_groups.retain(|(gid, _)| *gid != group_id);
            let _ = actions.groups;
            if !former_members.is_empty() {
                m59.tactical_orders
                    .retain(|(actor, _)| !former_members.contains(&actor.identity()));
                m59.active_car_escapes
                    .retain(|order| !former_members.contains(&order.actor.identity()));
                m59.pending
                    .group_alerts
                    .retain(|(gid, _, _, _)| *gid != group_id);
                for &id in &former_members {
                    m59.entity_ai_states.remove(&id);
                }
                m59.pending.group_disbands.push(former_members);
            }
        }
        EntityCarEscape {
            actor,
            car,
            target,
            destination,
            stop,
            speed_bits,
            dist_bits,
            factor_bits,
        } => {
            let raw_speed = f32::from_bits(speed_bits);
            let raw_dist = f32::from_bits(dist_bits);
            let raw_factor = f32::from_bits(factor_bits);
            let speed_kmh = if raw_speed.is_finite() && raw_speed > 0.0 {
                raw_speed
            } else {
                30.0
            };
            let factor = if raw_factor.is_finite() && raw_factor > 0.0 {
                raw_factor.clamp(0.25, 3.0)
            } else {
                1.0
            };
            let escape_dist = if raw_dist.is_finite() && raw_dist > 0.0 {
                raw_dist
            } else {
                1000.0
            };
            let order = ScriptCarEscapeOrder {
                actor,
                car,
                target,
                destination,
                stop,
                speed_mps: (speed_kmh / 3.6).clamp(2.0, 50.0),
                escape_dist,
                factor,
            };
            if let Some(existing) = m59
                .active_car_escapes
                .iter_mut()
                .find(|entry| entry.car == car || entry.actor == actor)
            {
                *existing = order;
            } else {
                push_capped(m59.active_car_escapes, order);
            }
        }
        EntitySetState {
            actor,
            state,
            substate,
            time_bits,
        } => {
            let raw_time = f32::from_bits(time_bits);
            let duration_s = if raw_time.is_finite() && raw_time > 0.0 {
                raw_time
            } else {
                0.0
            };
            let duration_remaining_ms = if duration_s > 0.0 {
                let ms = (f64::from(duration_s) * 1000.0).round();
                if ms.is_finite() && ms >= 1.0 {
                    ms.min(f64::from(u32::MAX)) as u32
                } else {
                    1
                }
            } else {
                0
            };
            m59.entity_ai_states
                .insert(actor.identity(), (state, substate, duration_remaining_ms));
            m59.pending
                .entity_set_states
                .push((actor, state, substate, duration_s));
        }
        EntityBlockCheckpoint { actor: _, node_id } => {
            m59.blocked_web_nodes.insert(node_id);
        }
        WeatherReset => {
            *m59.script_weather = ScriptWeatherOverride {
                active: true,
                on: false,
                count: 0,
                density: 0.0,
                wind: [0.0; 3],
                snow: false,
                rain_intensity_override: Some(0.0),
                params: WeatherParamState::default(),
            };
            vehicles.gameplay.weather_particles.rain_scene = false;
            vehicles.gameplay.weather_particles.rain_intensity = 0.0;
        }
        WeatherSetParam { param, value_bits } => {
            let weather = &mut *m59.script_weather;
            weather.active = true;
            if let Some(ws_param) = WsParam::from_word(param as u32) {
                weather.apply_ws_param(ws_param, value_bits);
            } else {
                weather.recompute_rain_intensity();
            }
            vehicles.gameplay.weather_particles.rain_scene = weather.on;
            if let Some(intensity) = weather.rain_intensity_override {
                vehicles.gameplay.weather_particles.rain_intensity = intensity;
            }
        }
        CarUnbreakable { car, unbreakable } => {
            if unbreakable {
                m59.unbreakable_cars.insert(car.identity());
            } else {
                m59.unbreakable_cars.remove(&car.identity());
            }
        }
        CarRepair { car } => {
            if vehicles.gameplay.in_car == Some(car) {
                vehicles.gameplay.combat.car_health = crate::combat_gameplay::DEFAULT_CAR_HEALTH;
                vehicles.gameplay.engine_smoke_alpha = 0.0;
            }
            if let Some(entry) = m59.car_tank_hit_counts.get_mut(&car.identity()) {
                entry.0 = entry.1;
            }
            m59.pending.car_repairs.push(car);
        }
        EntityEnterDoor { actor, door, close } => {
            if let Some(door_actor) = door {
                upsert_tactical_order(
                    m59.tactical_orders,
                    actor,
                    TacticalMoveOrder::EnterDoor {
                        door: door_actor,
                        close,
                        opened: false,
                    },
                );
            }
        }
        EntityMoveToFrame {
            actor,
            frame,
            distance_bits,
            run,
        } => {
            if let Some(frame) = frame {
                let raw = f32::from_bits(distance_bits);
                let stop_dist = if raw.is_finite() && raw >= 0.0 {
                    raw
                } else {
                    0.5
                };
                upsert_tactical_order(
                    m59.tactical_orders,
                    actor,
                    TacticalMoveOrder::MoveToFrame {
                        frame,
                        stop_dist,
                        run,
                    },
                );
            }
        }
        EntityRunCloserTo {
            actor,
            target,
            min_dist_bits,
            max_dist_bits,
        } => {
            if let Some(target) = target {
                let min_d = f32::from_bits(min_dist_bits);
                let max_d = f32::from_bits(max_dist_bits);
                let min_clean = if min_d.is_finite() && min_d >= 0.0 {
                    min_d
                } else {
                    1.5
                };
                let max_clean = if max_d.is_finite() && max_d > min_clean {
                    max_d
                } else {
                    min_clean.max(2.0)
                };
                let stop_dist = min_clean.clamp(0.5, max_clean);
                upsert_tactical_order(
                    m59.tactical_orders,
                    actor,
                    TacticalMoveOrder::RunCloserTo { target, stop_dist },
                );
            }
        }
        EntityStepAway { actor, target } => {
            if let Some(target) = target {
                upsert_tactical_order(
                    m59.tactical_orders,
                    actor,
                    TacticalMoveOrder::StepAway {
                        target,
                        retreat_dist: 3.0,
                    },
                );
            }
        }
        EntityStrafe {
            actor,
            time_bits,
            flags,
        } => {
            let secs = f32::from_bits(time_bits);
            let duration_ms = if secs.is_finite() && secs > 0.0 {
                (secs.clamp(0.1, 10.0) * 1000.0) as u32
            } else {
                500
            };
            upsert_tactical_order(
                m59.tactical_orders,
                actor,
                TacticalMoveOrder::Strafe {
                    remaining_ms: duration_ms,
                    right: (flags & crate::ai_entity_core::STRAFEF_RIGHT) != 0,
                },
            );
        }
        EntityJump { actor, flags } => {
            upsert_tactical_order(
                m59.tactical_orders,
                actor,
                TacticalMoveOrder::Jump {
                    elapsed_ms: 0,
                    duration_ms: 420,
                    base_y: None,
                    flags,
                },
            );
        }
        ConsoleAddText(id) => {
            push_capped(m59.console_text_ids, id);
            if m59.pending_console_toast_ids.len() >= MAX_PENDING_CONSOLE_TOASTS {
                m59.pending_console_toast_ids.pop_front();
            }
            m59.pending_console_toast_ids.push_back(id);
            *m59.active_console_toast_id = Some((id, CONSOLE_TOAST_DURATION_MS));
            m59.pending.console_toast_ids.push(id);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn collect_frame_subtree(
    arena: &crate::model_loading::ModelArena,
    root: FrameKey,
) -> Vec<FrameKey> {
    let mut keys = Vec::new();
    if arena.frame(root).is_err() {
        return keys;
    }
    let mut stack = vec![root];
    let mut visited = BTreeSet::new();
    while let Some(key) = stack.pop() {
        if !visited.insert(key.0) || visited.len() > MAX_LOOKUP_VISITS {
            break;
        }
        keys.push(key);
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(next) = child {
                if stack.len() >= MAX_LOOKUP_VISITS {
                    break;
                }
                stack.push(next);
                child = arena.links(next).ok().and_then(|l| l.next);
            }
        }
    }
    keys
}

fn disable_actor_colliders_for_frames(
    world: &mut ActorWorld,
    collision: &mut GameCollision,
    using_object: &mut crate::using_object::UsingObjects,
    targets: &BTreeSet<u32>,
) {
    let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
    for actor in actors {
        let Ok(base) = world.state(actor) else {
            continue;
        };
        let Some(frame) = base.frame_id() else {
            continue;
        };
        if !targets.contains(&frame.identity()) {
            continue;
        }
        match base.vtable {
            ActorVtable::Car | ActorVtable::CarEx => {
                if let Ok(car) = world.car_mut(actor) {
                    car.set_dynamic_colls_on(false, false);
                    let handles = car.session_handles_mut();
                    for object in &mut handles.dyn_coll_objects {
                        object.flags |= COLLHF_DISABLED;
                        if object.in_cell() {
                            let _ = collision.dyn_erase(object);
                            handles.dyn_colls.retain(|k| *k != object.key());
                        }
                    }
                }
            }
            ActorVtable::Door => {
                let _ = world.release_door_game_init(collision, using_object, actor);
            }
            ActorVtable::Player | ActorVtable::Human | ActorVtable::Entity => {
                if let Ok(human) = world.human_mut(actor) {
                    human.runtime.colls_active = false;
                    for object in human.runtime.coll_objects.iter_mut().flatten() {
                        object.flags |= COLLHF_DISABLED;
                        if object.in_cell() {
                            let _ = collision.dyn_erase(object);
                        }
                    }
                }
            }
            ActorVtable::Detector => {
                let _ = world.detector_erase_colls(actor, Some(collision));
            }
            _ => {}
        }
    }
}

fn find_live_actor_by_identity(world: &ActorWorld, identity: u32) -> Option<ActorReferenceId> {
    world
        .owned_actor_references()
        .find(|actor| actor.identity() == identity && world.phase(*actor) == Ok(ActorPhase::Ready))
}

fn mark_entity_hostile_toward(
    world: &mut ActorWorld,
    entity_actor: ActorReferenceId,
    target: ActorReferenceId,
    damage: f32,
    now: u32,
) {
    let target_faction = match world.actor_type_word(target) {
        Ok(ACTOR_PLAYER) => ENTITY_FACTION_FRIEND,
        Ok(ACTOR_ENTITY) => world
            .entity(target)
            .map(|e| e.game_init_state().faction)
            .unwrap_or(0),
        _ => 0,
    };
    let Ok(entity) = world.entity_mut(entity_actor) else {
        return;
    };
    let ai = entity.game_init_state_mut();
    ai.ai_state = ENTITY_STATE_HOSTILE;
    ai.ai_substate = 2;
    ai.fight_target = Some(target);
    if entity_actor == target {
        return;
    }
    let logs = &mut ai.logs.logs;
    let entry = match logs.iter_mut().find(|l| l.character == Some(target)) {
        Some(existing) if existing.relation == LOGREL_FRIEND => {
            existing.relation = LOGREL_ENEMY;
            existing
        }
        Some(existing) => existing,
        None => {
            let mut rel = Relations::initial_relation(ai.faction, target_faction);
            if rel != LOGREL_ENEMY {
                rel = LOGREL_ENEMY;
            }
            logs.push(AiCharacterLog {
                character: Some(target),
                relation: rel,
                tick_time: now,
                ..AiCharacterLog::default()
            });
            logs.last_mut().expect("pushed enemy contact")
        }
    };
    entry.event_time = now;
    entry.contact_end = now.wrapping_add(30_000);
    if entry.contact_time == 0 {
        entry.contact_time = now;
        entry.encounters = entry.encounters.wrapping_add(1);
    }
    entry.damage_taken += damage;
    entry.relation = LOGREL_ENEMY;
}

fn escape_flush_pc24(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < 1e-12 {
        0.0
    } else {
        value.clamp(-1.0e10, 1.0e10)
    }
}

/// Probe static level geometry along a horizontal ray for `ENEMY_CAR_ESCAPE`
/// obstacle avoidance. Returns `Some((fraction, outward_normal))` for steep
/// walls (`|normal.y| < 0.65`) and `None` for open space or drivable slopes.
fn escape_probe_wall(
    collision: &GameCollision,
    origin: [f32; 3],
    dir_xz: [f32; 2],
    dist: f32,
) -> Option<(f32, [f32; 3])> {
    if !collision.loaded_level() || !dist.is_finite() || dist <= 1e-4 {
        return None;
    }
    let clean_origin = [
        escape_flush_pc24(origin[0]),
        escape_flush_pc24(origin[1]),
        escape_flush_pc24(origin[2]),
    ];
    let delta = [
        escape_flush_pc24(dir_xz[0] * dist),
        0.0,
        escape_flush_pc24(dir_xz[1] * dist),
    ];
    if delta[0] * delta[0] + delta[2] * delta[2] < 1e-10 {
        return None;
    }
    let request = CollisionLineRequest {
        origin: clean_origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs {
        point: Some([0.0; 3]),
        normal: Some([0.0; 3]),
    };
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    let hit = match collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver) {
        Ok(Some(hit)) if hit.fraction.is_finite() && hit.fraction >= 0.0 && hit.fraction < 1.0 => {
            hit
        }
        _ => return None,
    };
    let normal = outputs
        .normal
        .filter(|n| {
            n.iter().all(|v| v.is_finite()) && (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) > 1e-8
        })
        .unwrap_or([-dir_xz[0], 0.0, -dir_xz[1]]);
    if normal[1].abs() >= 0.65 {
        return None;
    }
    Some((hit.fraction, normal))
}

/// Cast a downward static collision ray to keep fleeing cars grounded on roads
/// and slopes instead of floating or sinking through terrain.
fn escape_query_ground_y(collision: &GameCollision, x: f32, ref_y: f32, z: f32) -> Option<f32> {
    if !collision.loaded_level() {
        return None;
    }
    let origin = [
        escape_flush_pc24(x),
        escape_flush_pc24(ref_y + 1.5),
        escape_flush_pc24(z),
    ];
    let delta = [0.0, -5.0, 0.0];
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: -1,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs {
        point: Some([0.0; 3]),
        normal: None,
    };
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    let hit = match collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver) {
        Ok(Some(hit)) if hit.fraction.is_finite() => hit,
        _ => return None,
    };
    if let Some(pt) = outputs.point {
        if pt[1].is_finite() {
            return Some(escape_flush_pc24(pt[1]));
        }
    }
    let hit_y = origin[1] + delta[1] * hit.fraction;
    hit_y.is_finite().then(|| escape_flush_pc24(hit_y))
}

impl MissionLoadSession {
    /// Synchronously apply all deferred M59-B world/arena/HUD mutations queued
    /// during the preceding VM execution segment.
    pub(in crate::mission_load_session) fn apply_pending_m59_world_effects(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
    ) {
        // Preserve `pending_human_model_swaps` for `tick_pipeline.rs` to drain
        // during the gameplay tick pass (when caches and arena are ready).
        let pending_swaps = std::mem::take(&mut state.pending_m59.pending_human_model_swaps);
        if state.pending_m59.is_empty() {
            state.pending_m59.pending_human_model_swaps = pending_swaps;
            return;
        }
        let pending = std::mem::take(&mut state.pending_m59);
        state.pending_m59.pending_human_model_swaps = pending_swaps;

        // 1. `DISABLECOLLS`: mark static volumes in subtree and disable actor colliders.
        for frame in pending.disable_colls {
            let root = FrameKey(frame.identity());
            let subtree = collect_frame_subtree(&self.arena, root);
            let mut id_set = BTreeSet::new();
            id_set.insert(frame.identity());
            for key in &subtree {
                id_set.insert(key.0);
            }
            if let Some(level) = self.collision.level_mut() {
                for volume in &mut level.volumes {
                    if volume.frame.is_some_and(|f| id_set.contains(&f.0)) {
                        volume.properties |= COLLHF_DISABLED;
                    }
                }
            }
            if let Some(loader) = self.loader.as_mut() {
                disable_actor_colliders_for_frames(
                    &mut loader.content.actors.world,
                    &mut self.collision,
                    &mut self.using_object,
                    &id_set,
                );
            }
        }

        // 2. `WINGMAN_DELINDICATOR`: clear actor wingman assignment + indicator slot.
        for (actor, slot) in pending.wingman_removals {
            let mut assigned_slot = None;
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(human) = loader.content.actors.world.human_mut(actor) {
                    assigned_slot = Some(human.wingman());
                    human.set_wingman(-1, 0);
                }
            }
            if let Some(hud) = self.indicators.as_mut() {
                if let Some(flag) = wingman_flag_for_slot(slot) {
                    hud.remove_flags(flag);
                }
                if let Some(prev) = assigned_slot.and_then(wingman_flag_for_slot) {
                    hud.remove_flags(prev);
                }
            }
        }

        // 3. `CAR_SETSPEED`: sync script speed on live `CarActorState`.
        for (car, speed_mps) in pending.car_speeds {
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                if world.actor_type_word(car) == Ok(ACTOR_CAR) {
                    if let Ok(car_state) = world.car_mut(car) {
                        car_state.set_script_speed_mps(speed_mps);
                    }
                }
            }
        }

        // 4. `HUMAN_FROMCAR`: dismount human cleanly to exit frame world pose.
        for (human, exit_frame) in pending.human_from_car {
            let _ = self.apply_script_human_from_car(human, exit_frame);
        }

        // 5. `HUMAN_STOPTALK`: cancel entity script speech, release matching dabing
        //    channels, & reconcile lip-sync.
        for actor in pending.stop_talks {
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(entity) = loader.content.actors.world.entity_mut(actor) {
                    entity.game_init_state_mut().script_speech = None;
                    let mut proc_state = entity.process_state();
                    proc_state.process_flags &= !0x20;
                    entity.store_process_state(&proc_state);
                }
            }
            let target_id = DabingSpeakerId(actor.identity());
            struct ArenaStopTalkSink<'a>(&'a mut crate::model_loading::ModelArena);
            impl DabingFaceSink for ArenaStopTalkSink<'_> {
                fn set_face_weight(
                    &mut self,
                    face: DabingFaceId,
                    region: u32,
                    level: u32,
                    weight: f32,
                ) {
                    let key = FrameKey(face.0);
                    if self.0.frame(key).is_ok() {
                        let w = if weight.is_finite() {
                            weight.clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let _ = self.0.set_morph_weight(key, region as i32, level as i32, w);
                    }
                }
            }
            let mut matching_channels = Vec::new();
            for ch_idx in 0..crate::dabing::NUM_DABING_CHANELS {
                if self
                    .gameplay_tick
                    .dabing_owner
                    .channel(ch_idx)
                    .is_ok_and(|ch| ch.speaker == Some(target_id))
                {
                    matching_channels.push(ch_idx);
                }
            }
            for ch_idx in matching_channels {
                let mut sink = ArenaStopTalkSink(&mut self.arena);
                self.gameplay_tick
                    .dabing_owner
                    .release_bridge_channel(ch_idx, &mut sink);
            }
            self.reconcile_speech();
        }

        // 6. `DESTROY_PHYSICALOBJECT`: retire matching public physics actor / hide frame cleanly.
        for frame in pending.destroy_physical_objects {
            self.apply_destroy_physical_object(frame);
        }

        // 7. `CAR_REPAIR`: restore target car health, tires, glass, and deformed body.
        for car in pending.car_repairs {
            self.repair_script_car(car);
        }

        // 8. `ENEMY_GROUP_NEW` / `ADD` / `GROUP_DISBAND`: sync live `entity.group_id`
        //    and clear former members' combat orders, targets, logs, and `ENTITYF_NOSTATESWITCH`.
        let mut disbanded_actors = Vec::new();
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            for (actor, group_id) in pending.group_memberships {
                if let Ok(entity) = world.entity_mut(actor) {
                    entity.game_init_state_mut().group_id = group_id;
                }
            }
            for former_members in pending.group_disbands {
                for entity_id in former_members {
                    if let Some(actor) = find_live_actor_by_identity(world, entity_id) {
                        if !disbanded_actors.contains(&actor) {
                            disbanded_actors.push(actor);
                        }
                    }
                }
            }
        }
        for actor in disbanded_actors {
            if let Some(loader) = self.loader.as_mut() {
                super::super::game_tick::script_actions::stop_order(
                    &mut loader.content.actors.world,
                    &mut self.ai_manager.follow,
                    actor,
                );
                let world = &mut loader.content.actors.world;
                if let Ok((human, entity)) = world.human_and_entity_mut(actor) {
                    human.stop_script_motion();
                    human.apply_do_aimed(false);
                    {
                        let ai = entity.game_init_state_mut();
                        ai.group_id = 0;
                        ai.fight_target = None;
                        ai.flee_from = None;
                        ai.logs.logs.clear();
                        ai.action_manager.script_job = None;
                        ai.action_manager.event_job = None;
                        ai.ai_state_flags &= !ENTITYF_NOSTATESWITCH;
                        if ai.ai_state == ENTITY_STATE_HOSTILE {
                            ai.ai_state = ENTITY_STATE_SCRIPT;
                            ai.ai_substate = 0;
                        }
                    }
                    let mut proc_state = entity.process_state();
                    proc_state.visibility_bits &= !ENTITYF_NOSTATESWITCH;
                    entity.store_process_state(&proc_state);
                } else if let Ok(entity) = world.entity_mut(actor) {
                    {
                        let ai = entity.game_init_state_mut();
                        ai.group_id = 0;
                        ai.fight_target = None;
                        ai.flee_from = None;
                        ai.logs.logs.clear();
                        ai.action_manager.script_job = None;
                        ai.action_manager.event_job = None;
                        ai.ai_state_flags &= !ENTITYF_NOSTATESWITCH;
                        if ai.ai_state == ENTITY_STATE_HOSTILE {
                            ai.ai_state = ENTITY_STATE_SCRIPT;
                            ai.ai_substate = 0;
                        }
                    }
                    let mut proc_state = entity.process_state();
                    proc_state.visibility_bits &= !ENTITYF_NOSTATESWITCH;
                    entity.store_process_state(&proc_state);
                }
            }
            state.tactical_orders.retain(|(a, _)| *a != actor);
            state.active_car_escapes.retain(|o| o.actor != actor);
            state.entity_ai_states.remove(&actor.identity());
        }

        // 9. `ENEMY_GROUP_CHCIPNI_HAJZLE`: alert owner and squad receivers into hostile combat.
        let now = self.game_inline.get_game_time().max(0) as u32;
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            for (_group_id, actor, target, receivers) in pending.group_alerts {
                mark_entity_hostile_toward(world, actor, target, 1000.0, now);
                for member_id in receivers {
                    if member_id == actor.identity() {
                        continue;
                    }
                    if let Some(member_actor) = find_live_actor_by_identity(world, member_id) {
                        mark_entity_hostile_toward(world, member_actor, target, 100.0, now);
                    }
                }
            }
        }

        // 10. `ENTITY_SETSTATE`: update live `entity.ai_state` / `ai_substate` + behavior.
        let player = self.game_inline.get_player();
        for (actor, ai_state, substate, _duration_s) in pending.entity_set_states {
            self.apply_entity_set_state(actor, ai_state, substate, player, now);
        }

        // 11. `HUMAN_DEATH`: kill actor cleanly (energy=0, dead pose, remove shooter, finish_human_death).
        for actor in pending.human_deaths {
            let _ = self.apply_script_human_death(state, report, actor);
        }

        // 12. `CONSOLE_ADDTEXT`: resolve localized Czech/UTF-8 text string from text_db
        //     into `MissionScriptTickState::pending_console_toasts`.
        if !pending.console_toast_ids.is_empty() {
            let mut fallback_db: Option<Option<lhr_assets::TextDb>> = None;
            for id in pending.console_toast_ids {
                let resolved = self
                    .menu_draw_resources
                    .text_database()
                    .lookup_hud_text(id)
                    .or_else(|| {
                        fallback_db
                            .get_or_insert_with(|| load_localized_text_db(&self.installation))
                            .as_ref()
                            .and_then(|db| db.lookup_hud_text(id))
                    });
                if let Some(text) = resolved {
                    if state.pending_console_toasts.len() >= MAX_PENDING_CONSOLE_TOASTS {
                        state.pending_console_toasts.pop_front();
                    }
                    state.pending_console_toasts.push_back(text.clone());
                    state.active_console_toast = Some((Some(id), text, CONSOLE_TOAST_DURATION_MS));
                }
            }
        }
    }

    fn apply_entity_set_state(
        &mut self,
        actor: ActorReferenceId,
        ai_state: u32,
        substate: u32,
        player: Option<ActorReferenceId>,
        now: u32,
    ) {
        let should_stop = matches!(
            (ai_state, substate),
            (ENTITY_STATE_SCRIPT, 2) | (ENTITY_STATE_PANIC, 1)
        );
        if should_stop {
            if let Some(loader) = self.loader.as_mut() {
                super::super::game_tick::script_actions::stop_order(
                    &mut loader.content.actors.world,
                    &mut self.ai_manager.follow,
                    actor,
                );
            }
        }
        let Some(loader) = self.loader.as_mut() else {
            return;
        };
        let world = &mut loader.content.actors.world;
        if let Ok((human, entity)) = world.human_and_entity_mut(actor) {
            {
                let mut proc_state = entity.process_state();
                proc_state.visibility_bits |= ENTITYF_NOSTATESWITCH;
                entity.store_process_state(&proc_state);
            }
            let ai = entity.game_init_state_mut();
            ai.ai_state = ai_state;
            ai.ai_substate = substate as i32;
            ai.ai_state_flags |= ENTITYF_NOSTATESWITCH;
            match (ai_state, substate) {
                // SLEEP (0, 2) / FREEZE (4, 1)
                (ENTITY_STATE_SCRIPT, 2) | (ENTITY_STATE_PANIC, 1) => {
                    human.stop_script_motion();
                    human.apply_do_aimed(false);
                    ai.fight_target = None;
                    ai.flee_from = None;
                }
                // RUNAWAY (4, 0)
                (ENTITY_STATE_PANIC, 0) => {
                    ai.flee_from = player.filter(|&p| p != actor);
                    ai.fight_target = None;
                    human.apply_do_aimed(false);
                }
                // HOSTILE (2, 2)
                (ENTITY_STATE_HOSTILE, 2) => {
                    if let Some(target) = player.filter(|&p| p != actor) {
                        mark_entity_hostile_toward(world, actor, target, 0.0, now);
                    }
                }
                // SEARCH (2, 0)
                (ENTITY_STATE_HOSTILE, 0) => {
                    ai.flee_from = None;
                }
                _ => {}
            }
        }
    }

    fn apply_script_human_death(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let Some(loader) = self.loader.as_mut() else {
            return Ok(());
        };
        let world = &mut loader.content.actors.world;
        let Ok(kind) = world.actor_type_word(actor) else {
            return Ok(());
        };
        if !matches!(kind, ACTOR_PLAYER | ACTOR_HUMAN | ACTOR_ENTITY) {
            return Ok(());
        }
        if world.state(actor).is_ok_and(|s| s.get_dead()) {
            return Ok(());
        }
        let is_player = self.game_inline.get_player() == Some(actor);
        let max_energy = world
            .human(actor)
            .ok()
            .map(|h| h.properties().float_component(HUMAN_PROPERTY_ENERGY))
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(100.0);
        if let Ok(human) = world.human_mut(actor) {
            human
                .current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 0.0f32.to_bits());
            human.stop_script_motion();
            human.set_alive(false);
        }
        if let Ok(base) = world.state_mut_inner(actor) {
            base.set_alive(false);
        }
        if is_player {
            super::super::game_tick::human_damage::project_player_energy(
                &mut self.gameplay_tick.combat,
                self.indicators.as_mut(),
                0.0,
                max_energy,
            );
        }
        // Remove any matching hostile shooter bound to this actor.
        let mut defeated_shooter_ids = Vec::new();
        for binding in &mut self.gameplay_tick.hostile_visuals {
            if binding.actor == Some(actor) {
                binding.defeated = true;
                binding.last_health = 0;
                defeated_shooter_ids.push(binding.hostile_id);
            }
        }
        for shooter_id in defeated_shooter_ids {
            self.gameplay_tick.hostile_ai.remove_shooter(shooter_id);
        }
        if !is_player {
            if let Some(frame) = self.resolve_live_actor_frame(actor) {
                let mut city = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::trigger_pedestrian_combat_reaction(self, &mut city, frame.0, true);
                self.gameplay_tick.city_tick = city;
            }
        }
        // Retire any tactical or escape orders belonging to the dying actor.
        state.tactical_orders.retain(|(a, _)| *a != actor);
        state.active_car_escapes.retain(|o| o.actor != actor);

        self.finish_human_death(state, report, actor)
    }

    fn apply_script_human_from_car(
        &mut self,
        human: ActorReferenceId,
        exit_frame: FrameReferenceId,
    ) -> Result<(), String> {
        let exit_key = crate::actor_world::live_frame_key(&self.arena, exit_frame)
            .map_err(|why| format!("HUMAN_FROMCAR exit frame: {why}"))?;
        let exit_pos = self
            .arena
            .frame_world_position(exit_key)
            .map_err(|e| format!("HUMAN_FROMCAR exit pos: {e:?}"))?;
        let exit_dir = self
            .arena
            .frame_world_direction(exit_key)
            .ok()
            .filter(|d| d.iter().all(|v| v.is_finite()) && (d[0] * d[0] + d[2] * d[2]) > 1e-8)
            .unwrap_or([0.0, 0.0, 1.0]);

        let is_player = self.game_inline.get_player() == Some(human);
        let seated_car = self
            .loader
            .as_ref()
            .and_then(|l| l.content.actors.world.human(human).ok())
            .and_then(|h| h.car())
            .or_else(|| is_player.then_some(self.gameplay_tick.in_car).flatten());

        let Some(car) = seated_car else {
            return Ok(());
        };
        let human_frame = self.resolve_live_actor_frame(human);
        let scene_primary = self
            .scene()
            .ok()
            .flatten()
            .and_then(|scene| self.arena.scene_primary_sector(scene).ok())
            .map(|sector| sector.frame());

        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            let seat = world
                .human(human)
                .ok()
                .map(|h| h.seat())
                .unwrap_or(HUMAN_SEAT_NONE);
            if let Ok(car_state) = world.car_mut(car) {
                let _ = car_state.try_release_seat(human);
                if car_state.game_init_entered() {
                    let protected = car_state.enter_protect_flag() == Some(true);
                    let _ = Self::sync_car_seat_objects(
                        car_state,
                        car,
                        &mut self.using_object,
                        protected,
                    );
                }
            }
            if seat == 0 && self.police_init.active() {
                self.police_init
                    .apply_drive_car_for_human(human.identity(), None);
            }
            if let Ok(rider) = world.human_mut(human) {
                if !rider.apply_intern_from_car(true, true) {
                    rider.set_car(None);
                }
                rider.runtime.pos = exit_pos;
                rider.set_dir(exit_dir);
            }
            if let Ok(base) = world.state_mut_inner(human) {
                base.set_pos(exit_pos);
                base.set_dir(exit_dir);
            }
            if let Ok(entity) = world.entity_mut(human) {
                entity.game_init_state_mut().script_passenger = None;
            }
        }

        if let Some(frame) = human_frame {
            let target_parent = if is_player {
                self.gameplay_tick.player_pre_car_parent.or(scene_primary)
            } else {
                scene_primary
            };
            if let Some(parent) = target_parent {
                if self.arena.frame(parent).is_ok() {
                    let _ = self.arena.link_frame(frame, Some(parent), 0);
                }
            }
            let _ = self.arena.set_frame_position(frame, exit_pos);
            let _ = self.arena.set_frame_direction(frame, exit_dir, 0.0);
            let _ = self.arena.update_frame(frame);
            if let Some(loader) = self.loader.as_mut() {
                let _ = loader.content.actors.world.sync_on_foot_collisions(
                    &mut self.arena,
                    &mut self.collision,
                    human,
                );
            }
        }

        if is_player || self.gameplay_tick.in_car == Some(car) {
            let _ = self.camera_runtime.set_car(
                &mut self.arena,
                None,
                &mut super::super::game_tick::GameplayCameraSettings,
            );
            let gt = &mut self.gameplay_tick;
            gt.punctured_wheel_spark_positions.clear();
            gt.in_car = None;
            gt.player_pre_car_parent = None;
            Self::sync_vehicle_gauges(gt, &mut self.arena, None);
            gt.car_speed_mps = 0.0;
            gt.prev_car_speed_mps = 0.0;
            gt.car_steer_rad = 0.0;
            gt.car_gear = 0;
            gt.car_rpm = 0.0;
            gt.engine_smoke_alpha = 0.0;
            gt.speed_limiter_enabled = false;
            gt.vehicle_drive = VehicleDriveState::default();
            gt.player_yaw = exit_dir[0].atan2(exit_dir[2]);
            self.game_inline.set_player_pos(exit_pos);
            self.game_inline.set_player_speed(0.0);
            if let Some(hud) = self.indicators.as_mut() {
                hud.remove_flags(
                    INDF_RADAR | INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_CAR_DAMAGE,
                );
                hud.radar_set_player_car(None);
            }
        }
        Ok(())
    }

    fn apply_destroy_physical_object(&mut self, frame: FrameReferenceId) {
        let mut matched_actor = None;
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for actor in world.public_physics_actors() {
                if world.state(actor).ok().and_then(|s| s.frame_id()) == Some(frame) {
                    matched_actor = Some(actor);
                    break;
                }
            }
        }
        if let Some(actor) = matched_actor {
            self.script_physics.spawned.retain(|&id| id != actor);
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let _ = world.invalidate_temporary_links(actor, None);
                let _ = world.release_public_physics(actor, &mut self.arena, &mut self.collision);
                let _ = world.set_actor_dead(actor, true);
                let _ = world.set_actor_act_state(
                    actor,
                    ACTSTATE_NONE,
                    Some(self.game_inline.act_state_changed_mut()),
                );
            }
        }
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame && self.arena.frame(key).is_ok() {
            city_tick::save_frame_state_once(
                &self.arena,
                &mut self.gameplay_tick.city_tick.saved_frames,
                key,
            );
            let _ = self.arena.set_frame_on(key, 0);
        }
        if let Some(level) = self.collision.level_mut() {
            for volume in &mut level.volumes {
                if volume.frame == Some(key) {
                    volume.properties |= COLLHF_DISABLED;
                }
            }
        }
    }

    /// Step active `ENEMY_CAR_ESCAPE`, timed `ENTITY_SETSTATE` durations, and
    /// tactical movement orders on each script action tick.
    pub(in crate::mission_load_session) fn tick_m59_script_orders(
        &mut self,
        state: &mut MissionScriptTickState,
        dt_ms: u32,
    ) {
        state.tick_console_toasts(dt_ms);
        self.tick_entity_set_state_timers(state, dt_ms);
        self.tick_car_escape_orders(state, dt_ms);
        self.tick_tactical_move_orders(state, dt_ms);
    }

    fn tick_entity_set_state_timers(&mut self, state: &mut MissionScriptTickState, dt_ms: u32) {
        if state.entity_ai_states.is_empty() || dt_ms == 0 {
            return;
        }
        let mut expired_actors = Vec::new();
        for (&entity_id, &mut (_, _, ref mut remaining_ms)) in &mut state.entity_ai_states {
            if *remaining_ms == 0 {
                continue;
            }
            *remaining_ms = remaining_ms.saturating_sub(dt_ms);
            if *remaining_ms == 0 {
                expired_actors.push(entity_id);
            }
        }
        if expired_actors.is_empty() {
            return;
        }
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            for entity_id in expired_actors {
                if let Some(actor) = find_live_actor_by_identity(world, entity_id) {
                    if let Ok(entity) = world.entity_mut(actor) {
                        entity.game_init_state_mut().ai_state_flags &= !ENTITYF_NOSTATESWITCH;
                        let mut proc_state = entity.process_state();
                        proc_state.visibility_bits &= !ENTITYF_NOSTATESWITCH;
                        entity.store_process_state(&proc_state);
                    }
                }
            }
        }
    }

    fn tick_car_escape_orders(&mut self, state: &mut MissionScriptTickState, dt_ms: u32) {
        if state.active_car_escapes.is_empty() {
            return;
        }
        let dt_s = dt_ms as f32 * 0.001;
        let orders = std::mem::take(&mut state.active_car_escapes);
        let mark_escape_done = |session: &mut MissionLoadSession, actor: ActorReferenceId| {
            if let Some(loader) = session.loader.as_mut() {
                if let Ok(entity) = loader.content.actors.world.entity_mut(actor) {
                    let mut p = entity.process_state();
                    if p.process_flags & 0x800 != 0 {
                        p.process_flags |= 0x400;
                        entity.store_process_state(&p);
                    }
                }
            }
        };
        let mut kept = Vec::with_capacity(orders.len());
        for order in orders {
            let alive = self.loader.as_ref().is_some_and(|l| {
                let w = &l.content.actors.world;
                w.state(order.actor).is_ok_and(|s| !s.get_dead())
                    && w.state(order.car).is_ok_and(|s| !s.get_dead())
            });
            let Some(car_frame) = alive
                .then(|| self.resolve_live_actor_frame(order.car))
                .flatten()
            else {
                mark_escape_done(self, order.actor);
                continue;
            };
            if self.gameplay_tick.vehicle_disabled(car_frame) {
                // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:10247-10250:
                // STATUS_FAILED removes the car from sledovacka without calling
                // NextCommand(NULL), so the script does not fall through to the
                // "escaped" endofmission branch when the player disables the car.
                continue;
            }
            let Ok(car_pos) = self.arena.frame_world_position(car_frame) else {
                mark_escape_done(self, order.actor);
                continue;
            };
            let dest_pos = crate::actor_world::live_frame_key(&self.arena, order.destination)
                .ok()
                .and_then(|k| self.arena.frame_world_position(k).ok());
            let target_pos = self
                .resolve_live_actor_frame(order.target)
                .and_then(|k| self.arena.frame_world_position(k).ok());

            if let Some(tpos) = target_pos {
                let dist_from_target = (car_pos[0] - tpos[0]).hypot(car_pos[2] - tpos[2]);
                if dist_from_target.is_finite() && dist_from_target >= order.escape_dist {
                    if order.stop {
                        if let Some(loader) = self.loader.as_mut() {
                            if let Ok(car_state) = loader.content.actors.world.car_mut(order.car) {
                                car_state.set_script_speed_mps(0.0);
                            }
                        }
                    }
                    mark_escape_done(self, order.actor);
                    continue;
                }
            }
            let mut dx = 0.0f32;
            let mut dz = 0.0f32;
            if let Some(dpos) = dest_pos {
                dx = dpos[0] - car_pos[0];
                dz = dpos[2] - car_pos[2];
                let dist_to_dest = dx.hypot(dz);
                if dist_to_dest <= 2.5 {
                    if order.stop {
                        if let Some(loader) = self.loader.as_mut() {
                            if let Ok(car_state) = loader.content.actors.world.car_mut(order.car) {
                                car_state.set_script_speed_mps(0.0);
                            }
                        }
                    }
                    mark_escape_done(self, order.actor);
                    continue;
                }
            }
            if dx.hypot(dz) <= 1e-4 {
                if let Some(tpos) = target_pos {
                    dx = car_pos[0] - tpos[0];
                    dz = car_pos[2] - tpos[2];
                }
            }
            let len = dx.hypot(dz);
            if !len.is_finite() || len <= 1e-4 {
                kept.push(order);
                continue;
            }
            let desired_dir = [dx / len, 0.0, dz / len];
            let speed = order.speed_mps * order.factor;
            let mut step = (speed * dt_s).min(len);
            let mut dir = desired_dir;

            if self.collision.loaded_level() {
                let probe_dist = (step + 3.2).clamp(3.2, 8.0);
                let probe_origin = [car_pos[0], car_pos[1] + 0.65, car_pos[2]];
                if let Some((hit_frac, wall_normal)) = escape_probe_wall(
                    &self.collision,
                    probe_origin,
                    [desired_dir[0], desired_dir[2]],
                    probe_dist,
                ) {
                    // Prefer turning toward the side aligned with the car's current heading
                    // or wall tangent so escape steering smoothly wraps around corners.
                    let cur_fwd = self
                        .arena
                        .frame_world_direction(car_frame)
                        .ok()
                        .filter(|d| {
                            d[0].is_finite()
                                && d[2].is_finite()
                                && (d[0] * d[0] + d[2] * d[2]) > 1e-6
                        })
                        .unwrap_or(desired_dir);
                    let cross = cur_fwd[0] * desired_dir[2] - cur_fwd[2] * desired_dir[0];
                    let wall_cross =
                        wall_normal[0] * desired_dir[2] - wall_normal[2] * desired_dir[0];
                    let preferred_sign: f32 = if cross.abs() > 0.08 {
                        if cross >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        }
                    } else if wall_cross >= 0.0 {
                        1.0
                    } else {
                        -1.0
                    };

                    let mut best_dir = desired_dir;
                    let mut best_clear_dist = hit_frac * probe_dist;
                    let mut found_clear = false;
                    for deg in [25.0_f32, 50.0, 75.0, 100.0] {
                        for sign in [preferred_sign, -preferred_sign] {
                            let theta = (deg * sign).to_radians();
                            let (s, c) = theta.sin_cos();
                            let cand_x = desired_dir[0] * c - desired_dir[2] * s;
                            let cand_z = desired_dir[0] * s + desired_dir[2] * c;
                            match escape_probe_wall(
                                &self.collision,
                                probe_origin,
                                [cand_x, cand_z],
                                probe_dist,
                            ) {
                                None => {
                                    best_dir = [cand_x, 0.0, cand_z];
                                    best_clear_dist = probe_dist;
                                    found_clear = true;
                                    break;
                                }
                                Some((frac, _)) => {
                                    let clear_dist = frac * probe_dist;
                                    if clear_dist > best_clear_dist {
                                        best_clear_dist = clear_dist;
                                        best_dir = [cand_x, 0.0, cand_z];
                                    }
                                }
                            }
                        }
                        if found_clear {
                            break;
                        }
                    }
                    dir = best_dir;
                    if !found_clear {
                        step = step.min((best_clear_dist - 2.05).max(0.0));
                    }
                }
            }

            let next_x = car_pos[0] + dir[0] * step;
            let next_z = car_pos[2] + dir[2] * step;
            let next_y = if self.collision.loaded_level() {
                escape_query_ground_y(&self.collision, next_x, car_pos[1], next_z)
                    .filter(|&gy| (gy - car_pos[1]).abs() <= 2.5)
                    .unwrap_or(car_pos[1])
            } else {
                car_pos[1]
            };
            let next_pos = [next_x, next_y, next_z];
            if !next_pos.iter().all(|v| v.is_finite()) {
                kept.push(order);
                continue;
            }
            city_tick::save_frame_state_once(
                &self.arena,
                &mut self.gameplay_tick.city_tick.saved_frames,
                car_frame,
            );
            let _ = self.arena.set_frame_position(car_frame, next_pos);
            let _ = self.arena.set_frame_direction(car_frame, dir, 0.0);
            let _ = self.arena.update_frame(car_frame);
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                if let Ok(base) = world.state_mut_inner(order.car) {
                    base.set_pos(next_pos);
                    base.set_dir(dir);
                }
                if let Ok(car_state) = world.car_mut(order.car) {
                    car_state.set_script_speed_mps(speed);
                }
            }
            kept.push(order);
        }
        state.active_car_escapes = kept;
    }

    fn tick_tactical_move_orders(&mut self, state: &mut MissionScriptTickState, dt_ms: u32) {
        if state.tactical_orders.is_empty() {
            return;
        }
        let orders = std::mem::take(&mut state.tactical_orders);
        let mut kept = Vec::with_capacity(orders.len());
        for (actor, mut order) in orders {
            let alive = self.loader.as_ref().is_some_and(|l| {
                let w = &l.content.actors.world;
                w.state(actor).is_ok_and(|s| !s.get_dead() && s.alive())
                    && w.human(actor)
                        .is_ok_and(|h| h.alive() && !h.runtime.dead && h.car().is_none())
            });
            if !alive {
                continue;
            }
            let done = match &mut order {
                TacticalMoveOrder::EnterDoor {
                    door,
                    close,
                    opened,
                } => {
                    let door_actor = *door;
                    if !*opened {
                        let _ = self.open_script_door_for_actor(door_actor, actor);
                        *opened = true;
                    }
                    let goal = self
                        .resolve_live_actor_frame(door_actor)
                        .and_then(|k| self.arena.frame_world_position(k).ok());
                    if let Some(goal) = goal {
                        let arrived =
                            self.step_tactical_walk(actor, goal, 0.4, false, false, dt_ms);
                        if arrived && *close {
                            let _ = self.close_script_door_for_actor(door_actor, actor);
                        }
                        arrived
                    } else {
                        true
                    }
                }
                TacticalMoveOrder::MoveToFrame {
                    frame,
                    stop_dist,
                    run,
                } => {
                    let goal = crate::actor_world::live_frame_key(&self.arena, *frame)
                        .ok()
                        .and_then(|k| self.arena.frame_world_position(k).ok());
                    if let Some(goal) = goal {
                        self.step_tactical_walk(actor, goal, *stop_dist, false, *run, dt_ms)
                    } else {
                        true
                    }
                }
                TacticalMoveOrder::RunCloserTo { target, stop_dist } => {
                    let goal = self
                        .resolve_live_actor_frame(*target)
                        .and_then(|k| self.arena.frame_world_position(k).ok());
                    if let Some(goal) = goal {
                        self.step_tactical_walk(actor, goal, *stop_dist, false, true, dt_ms)
                    } else {
                        true
                    }
                }
                TacticalMoveOrder::StepAway {
                    target,
                    retreat_dist,
                } => {
                    let goal = self
                        .resolve_live_actor_frame(*target)
                        .and_then(|k| self.arena.frame_world_position(k).ok());
                    if let Some(goal) = goal {
                        self.step_tactical_walk(actor, goal, *retreat_dist, true, false, dt_ms)
                    } else {
                        true
                    }
                }
                TacticalMoveOrder::Strafe {
                    remaining_ms,
                    right,
                } => {
                    let step_ms = dt_ms.min(*remaining_ms);
                    *remaining_ms = remaining_ms.saturating_sub(step_ms);
                    self.step_tactical_strafe(actor, *right, step_ms);
                    *remaining_ms == 0
                }
                TacticalMoveOrder::Jump {
                    elapsed_ms,
                    duration_ms,
                    base_y,
                    flags: _,
                } => {
                    if let Some(frame) = self.resolve_live_actor_frame(actor) {
                        if let Ok(pos) = self.arena.frame_world_position(frame) {
                            let origin_y = *base_y.get_or_insert(pos[1]);
                            *elapsed_ms = elapsed_ms.saturating_add(dt_ms);
                            let t =
                                (*elapsed_ms as f32 / (*duration_ms).max(1) as f32).clamp(0.0, 1.0);
                            let arc_y = origin_y + 4.0 * 0.65 * t * (1.0 - t);
                            let next = [pos[0], arc_y, pos[2]];
                            if next.iter().all(|v| v.is_finite()) {
                                city_tick::save_frame_state_once(
                                    &self.arena,
                                    &mut self.gameplay_tick.city_tick.saved_frames,
                                    frame,
                                );
                                let _ = self.arena.set_frame_position(frame, next);
                                let _ = self.arena.update_frame(frame);
                                if let Some(loader) = self.loader.as_mut() {
                                    let world = &mut loader.content.actors.world;
                                    if let Ok(base) = world.state_mut_inner(actor) {
                                        base.set_pos(next);
                                    }
                                    if let Ok(human) = world.human_mut(actor) {
                                        human.runtime.pos = next;
                                    }
                                }
                            }
                            *elapsed_ms >= *duration_ms
                        } else {
                            true
                        }
                    } else {
                        true
                    }
                }
            };
            if !done {
                kept.push((actor, order));
            }
        }
        state.tactical_orders = kept;
    }

    fn open_script_door_for_actor(
        &mut self,
        door: ActorReferenceId,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let is_closed = self
            .loader
            .as_ref()
            .and_then(|l| l.content.actors.world.door(door).ok())
            .is_some_and(|leaf| leaf.motion_state() == Some(DoorMotionState::Closed));
        if is_closed && !self.use_initialized_door(door, Some(actor))? {
            if let Some(loader) = self.loader.as_mut() {
                let _ = loader.content.actors.world.door_set_open_pose(
                    &mut self.arena,
                    &mut self.collision,
                    door,
                    100.0,
                );
            }
        }
        Ok(())
    }

    fn close_script_door_for_actor(
        &mut self,
        door: ActorReferenceId,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let is_open = self
            .loader
            .as_ref()
            .and_then(|l| l.content.actors.world.door(door).ok())
            .is_some_and(|leaf| leaf.motion_state() == Some(DoorMotionState::Open));
        if is_open && !self.use_initialized_door(door, Some(actor))? {
            if let Some(loader) = self.loader.as_mut() {
                let _ = loader.content.actors.world.door_set_open_pose(
                    &mut self.arena,
                    &mut self.collision,
                    door,
                    0.0,
                );
            }
        }
        Ok(())
    }

    fn step_tactical_walk(
        &mut self,
        actor: ActorReferenceId,
        goal: [f32; 3],
        stop_dist: f32,
        fleeing: bool,
        run: bool,
        dt_ms: u32,
    ) -> bool {
        let Some(frame) = self.resolve_live_actor_frame(actor) else {
            return true;
        };
        let Ok(from) = self.arena.frame_world_position(frame) else {
            return true;
        };
        let dx = goal[0] - from[0];
        let dz = goal[2] - from[2];
        let dist = dx.hypot(dz);
        if !dist.is_finite() {
            return true;
        }
        let arrived = if fleeing {
            dist >= stop_dist
        } else {
            dist <= stop_dist + 0.05
        };
        if arrived {
            return true;
        }
        let dir = if dist > 1e-5 {
            if fleeing {
                [-dx / dist, 0.0, -dz / dist]
            } else {
                [dx / dist, 0.0, dz / dist]
            }
        } else {
            [0.0, 0.0, 1.0]
        };
        let speed_mps = if run { 4.2 } else { 1.85 };
        let remaining = if fleeing {
            (stop_dist - dist).max(0.0)
        } else {
            (dist - stop_dist).max(0.0)
        };
        let step = (speed_mps * (dt_ms as f32 * 0.001)).min(remaining);
        let desired = [from[0] + dir[0] * step, from[1], from[2] + dir[2] * step];
        let resolved = self.resolve_session_npc_move(from, desired);
        city_tick::save_frame_state_once(
            &self.arena,
            &mut self.gameplay_tick.city_tick.saved_frames,
            frame,
        );
        let _ = self.arena.set_frame_position(frame, resolved.pos);
        let _ = self.arena.set_frame_direction(frame, dir, 0.0);
        let _ = self.arena.update_frame(frame);
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok(base) = world.state_mut_inner(actor) {
                base.set_pos(resolved.pos);
                base.set_dir(dir);
            }
            if let Ok(human) = world.human_mut(actor) {
                human.runtime.pos = resolved.pos;
                human.set_dir(dir);
                let _ = human.apply_go_front(run, false);
            }
            let _ = world.sync_on_foot_collisions(&mut self.arena, &mut self.collision, actor);
        }
        let new_dist = (goal[0] - resolved.pos[0]).hypot(goal[2] - resolved.pos[2]);
        if fleeing {
            new_dist >= stop_dist
        } else {
            new_dist <= stop_dist + 0.05
        }
    }

    fn step_tactical_strafe(&mut self, actor: ActorReferenceId, right: bool, dt_ms: u32) {
        let Some(frame) = self.resolve_live_actor_frame(actor) else {
            return;
        };
        let Ok(from) = self.arena.frame_world_position(frame) else {
            return;
        };
        let fwd = self
            .arena
            .frame_world_direction(frame)
            .ok()
            .filter(|d| d[0].is_finite() && d[2].is_finite() && (d[0] * d[0] + d[2] * d[2]) > 1e-6)
            .unwrap_or([0.0, 0.0, 1.0]);
        let f_len = fwd[0].hypot(fwd[2]).max(1e-6);
        let fx = fwd[0] / f_len;
        let fz = fwd[2] / f_len;
        // Left-handed (+X right, +Z forward): right = (fz, 0, -fx).
        let lateral = if right {
            [fz, 0.0, -fx]
        } else {
            [-fz, 0.0, fx]
        };
        let step = 1.65 * (dt_ms as f32 * 0.001);
        let desired = [
            from[0] + lateral[0] * step,
            from[1],
            from[2] + lateral[2] * step,
        ];
        let resolved = self.resolve_session_npc_move(from, desired);
        city_tick::save_frame_state_once(
            &self.arena,
            &mut self.gameplay_tick.city_tick.saved_frames,
            frame,
        );
        let _ = self.arena.set_frame_position(frame, resolved.pos);
        let _ = self.arena.update_frame(frame);
        if let Some(loader) = self.loader.as_mut() {
            let world = &mut loader.content.actors.world;
            if let Ok(base) = world.state_mut_inner(actor) {
                base.set_pos(resolved.pos);
            }
            if let Ok(human) = world.human_mut(actor) {
                human.runtime.pos = resolved.pos;
                if right {
                    let _ = human.apply_go_right(false, false);
                } else {
                    let _ = human.apply_go_left(false, false);
                }
            }
            let _ = world.sync_on_foot_collisions(&mut self.arena, &mut self.collision, actor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_setparam_stores_extended_weather_param_state() {
        let mut weather = ScriptWeatherOverride::default();
        weather.apply_ws_param(WsParam::On, 1);
        weather.apply_ws_param(WsParam::Speed, 14.5_f32.to_bits());
        weather.apply_ws_param(WsParam::Size, 0.75_f32.to_bits());
        weather.apply_ws_param(WsParam::Color, 0x8060_6060);
        weather.apply_ws_param(WsParam::Color2, 0x0040_4040);
        weather.apply_ws_param(WsParam::RangeX, 32.0_f32.to_bits());
        weather.apply_ws_param(WsParam::RangeY, 18.0_f32.to_bits());
        weather.apply_ws_param(WsParam::SectorTest, 1);
        weather.apply_ws_param(WsParam::DummyTest, 1);
        weather.apply_ws_param(WsParam::Mode, 2);

        assert!(weather.active);
        assert!(weather.on);
        assert_eq!(weather.params.speed, 14.5);
        assert_eq!(weather.params.len, 0.75);
        assert_eq!(weather.params.width, 0.75);
        assert_eq!(weather.params.color_high, 0x8060_6060);
        assert_eq!(weather.params.color_low, 0x0040_4040);
        assert_eq!(weather.params.max_dist, 32.0);
        assert_eq!(weather.params.max_height, 18.0);
        assert!(weather.params.sectors);
        assert!(weather.params.dummies);
        assert_eq!(weather.params.mode, 2);

        // Non-finite values must not corrupt stored finite parameters.
        weather.apply_ws_param(WsParam::Speed, f32::NAN.to_bits());
        weather.apply_ws_param(WsParam::RangeX, f32::INFINITY.to_bits());
        assert_eq!(weather.params.speed, 14.5);
        assert_eq!(weather.params.max_dist, 32.0);
    }
}
