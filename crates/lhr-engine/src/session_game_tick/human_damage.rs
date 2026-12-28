//! Live mission hits. Only the represented parts of C_human::Hit are bound
//! here. Its full animation, item drop, sound and effects backends are not
//! available on a borrowed ActorWorld human. Do not run a second damage pass.
//! Arithmetic uses the gameplay tick's binary32 products, sums and truncation.
#![forbid(unsafe_code)]

use super::{
    city_tick, mission_script_tick, ActorReferenceId, MissionLoadSession, MissionScriptTickReport,
    MissionScriptTickState,
};
use crate::actor_shot::ShotHitPart;
use crate::actor_world::{ActorProgramKind, ActorWorld, ActorWorldError, ACTSTATE_NONE};
use crate::ai_logs_fight_police::{
    AiLogs as Relations, ENTITY_FACTION_FRIEND, LOGREL_ENEMY, LOGREL_FRIEND, LOGREL_NEUTRAL,
    LOGREL_SUSPECT,
};
use crate::combat_gameplay::{CombatState, HitBodyPart, LOW_HP_DANGER_THRESHOLD};
use crate::entity_actor::game_init::{AiCharacterLog, EntityGameInitState};
use crate::frame_transform::FrameKey;
use crate::game_camera_begin::CAMERA_DEATH;
use crate::human_actor::{
    HumanState, ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER, GAMEF_INVULNERABLE,
    HUMANF_EVENT_HIT_FROM_PLAYER, HUMAN_ACTION_STEAL, HUMAN_PROPERTY_ENERGY,
    HUMAN_PROPERTY_ENERGY_HAND_L, HUMAN_PROPERTY_ENERGY_HAND_R, HUMAN_PROPERTY_ENERGY_LEG_L,
    HUMAN_PROPERTY_ENERGY_LEG_R, HUMAN_SEAT_NONE, HUMAN_TYPE_FRIEND, HUMAN_TYPE_POLICE,
};
use crate::indicators::{IndicatorsState, INDF_MAP, INDF_THIEF};
use crate::native_precision::{self, Pc24PrecisionState};
use crate::original_program::RuntimeStage;
use crate::player_actor::PlayerState;
use crate::program_cutscene_effects::EVENT_HIT_FROM_PLAYER;

#[path = "human_damage/script_energy.rs"]
mod script_energy;

#[cfg(test)]
#[path = "human_damage/tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MissionHumanHit {
    Shot {
        power: f32,
        part: ShotHitPart,
        close_range: bool,
    },
    Stroke {
        power: f32,
    },
    /// A host encounter has already resolved cover and damage. Route it
    /// through the actor's hit gates and death instead of charging the HUD.
    HostDamage {
        power: f32,
    },
    Explosion {
        power: f32,
    },
    Fire {
        power: f32,
    },
    Landing {
        power: f32,
    },
    InCar {
        power: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::mission_load_session) enum MissionHumanDamage {
    Ignored,
    Wounded,
    Killed,
}

// Once a hit is accepted, even a failed handoff must let the actor
// finish dying. Preserve the first effect error for the caller.
struct ChargedHit {
    damage: MissionHumanDamage,
    effects: Result<(), String>,
}

impl ChargedHit {
    const IGNORED: Self = Self {
        damage: MissionHumanDamage::Ignored,
        effects: Ok(()),
    };
}

fn actor_error(error: ActorWorldError) -> String {
    format!("mission human hit: {error:?}")
}

fn alive(world: &ActorWorld, actor: ActorReferenceId) -> Result<bool, String> {
    let base = world.state(actor).map_err(actor_error)?;
    let human = world.human(actor).map_err(actor_error)?;
    Ok(base.alive() && !base.get_dead() && human.alive() && !human.runtime.dead)
}

/// Read C_human directly. The VM's human_property lookup adds an
/// ENTITY/PLAYER type filter that does not apply to a base human hit.
pub(super) fn live_energy(human: &HumanState) -> Option<(f32, f32)> {
    let current = human
        .current_properties()
        .float_component(HUMAN_PROPERTY_ENERGY);
    let maximum = human.properties().float_component(HUMAN_PROPERTY_ENERGY);
    (current.is_finite() && maximum.is_finite() && maximum > 0.0).then_some((current, maximum))
}

// Each reference is one outstanding release, even when both refer to the
// same car. The two lock counters have different owners and effects.
// mafia-re 2a0d9f5 game/actors/C_human.cpp:1708-1718.
fn unlock_human_vehicles(world: &mut ActorWorld, actor: ActorReferenceId) -> Result<(), String> {
    if let Some(car) = world.human(actor).map_err(actor_error)?.runtime.locked_car {
        world.car_mut(car).map_err(actor_error)?.lock_car(false)?;
        world
            .human_mut(actor)
            .map_err(actor_error)?
            .runtime
            .locked_car = None;
    }
    if let Some(car) = world
        .human(actor)
        .map_err(actor_error)?
        .runtime
        .locked_vehicle
    {
        let (vehicle, services) = world.car_and_services_mut(car).map_err(actor_error)?;
        vehicle.lock_vehicle(services, false)?;
        world
            .human_mut(actor)
            .map_err(actor_error)?
            .runtime
            .locked_vehicle = None;
    }
    Ok(())
}

// mafia-re 2a0d9f5 game/actors/C_player.cpp:1236-1252 and
// game/actors/C_human.cpp:4044-4049. Truncate after multiplying the ratio.
fn lives(energy: f32, maximum: f32) -> u32 {
    PlayerState::player_hit_lives(energy, maximum, energy > 0.0)
}

/// The live property bank retains fractional energy. Combat and the HUD
/// expose the same whole percentage, including the last living point.
/// mafia-re 2a0d9f5 game/actors/C_player.cpp:1236-1269.
pub(in crate::mission_load_session) fn project_player_energy(
    combat: &mut CombatState,
    hud: Option<&mut IndicatorsState>,
    energy: f32,
    maximum: f32,
) {
    let hp = lives(energy.max(0.0), maximum);
    combat.player_max_health = crate::combat_gameplay::DEFAULT_PLAYER_MAX_HEALTH;
    combat.player_health = hp.min(i32::MAX as u32) as i32;
    combat.low_hp_danger = (1..=LOW_HP_DANGER_THRESHOLD).contains(&combat.player_health);
    combat.game_over = hp == 0;
    if let Some(hud) = hud {
        hud.player_set_lives(hp);
    }
}

fn project_player_hit(
    combat: &mut CombatState,
    hud: Option<&mut IndicatorsState>,
    current: f32,
    maximum: f32,
    energy: f32,
) {
    // Apply the feedback only once, then derive the readout from the new bank.
    let loss = lives(current, maximum).saturating_sub(lives(energy, maximum));
    if loss > 0 {
        combat.apply_player_damage(loss.min(i32::MAX as u32) as i32);
    }
    project_player_energy(combat, hud, energy, maximum);
}

// Keep the generation-bearing identity in the entity's own contact list.
// mafia-re 2a0d9f5 game/ai/jp_ai_actor_history.cpp:19-43,124-277,393-437.
fn renew_contact(log: &mut AiCharacterLog, now: u32) {
    log.event_time = now;
    log.contact_end = now.wrapping_add(30_000);
    if log.contact_time == 0 {
        log.contact_time = now;
        log.encounters = log.encounters.wrapping_add(1);
        log.damage_taken = 0.0;
        log.damage_dealt = 0.0;
    }
}

// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16528-16534.
fn adjust_hit_stat(ai: &mut EntityGameInitState, amount: f32) {
    let modes = &mut ai.fight_modes;
    if let Some(mode) = modes.modes.get_mut(modes.mode as usize) {
        mode.hit_stat += amount * mode.weight[4] * 0.01;
    }
}

/// C_entity::Hit sends the original power to the victim's ATTACKED event
/// even when the human protection gate refused damage. Existing friends
/// bypass this event. Group speech and policing have separate owners.
/// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:1057-1073. Game.exe RVAs
/// 0x107f3e, 0x107f63 and 0x1240a0 (REA ev_e3167a3c18, ev_de8ea02106).
fn note_attack(
    world: &mut ActorWorld,
    target: ActorReferenceId,
    attacker: ActorReferenceId,
    power: f32,
    now: u32,
) -> Result<(), String> {
    let faction = match world.actor_type_word(attacker).map_err(actor_error)? {
        ACTOR_PLAYER => ENTITY_FACTION_FRIEND,
        ACTOR_ENTITY => {
            world
                .entity(attacker)
                .map_err(actor_error)?
                .game_init_state()
                .faction
        }
        _ => return Ok(()),
    };
    let ai = world
        .entity_mut(target)
        .map_err(actor_error)?
        .game_init_state_mut();
    let logs = &mut ai.logs.logs;
    let log = match logs
        .iter_mut()
        .find(|entry| entry.character == Some(attacker))
    {
        Some(entry) if entry.relation == LOGREL_FRIEND => return Ok(()),
        Some(entry) => entry,
        None => {
            logs.push(AiCharacterLog {
                character: Some(attacker),
                relation: Relations::initial_relation(ai.faction, faction),
                tick_time: now,
                ..AiCharacterLog::default()
            });
            logs.last_mut().expect("new contact")
        }
    };
    renew_contact(log, now);
    log.damage_taken += power;
    if matches!(log.relation, LOGREL_NEUTRAL | LOGREL_SUSPECT) {
        log.relation = LOGREL_ENEMY;
    }
    adjust_hit_stat(ai, -power);
    Ok(())
}

/// The attacker's cbHitInfo only updates an existing enemy contact. It
/// receives hit-part damage, independently of the victim's energy floor.
/// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:1128-1140,
/// game/actors/C_human.cpp:3987-3992,4393-4396.
fn note_hit(
    world: &mut ActorWorld,
    attacker: ActorReferenceId,
    target: ActorReferenceId,
    damage: f32,
    seated: bool,
    now: u32,
) -> Result<(), String> {
    let kind = world.actor_type_word(attacker).map_err(actor_error)?;
    if kind == ACTOR_ENTITY {
        let ai = world
            .entity_mut(attacker)
            .map_err(actor_error)?
            .game_init_state_mut();
        if let Some(log) = ai
            .logs
            .logs
            .iter_mut()
            .find(|entry| entry.character == Some(target))
        {
            if log.relation == LOGREL_ENEMY {
                renew_contact(log, now);
                log.damage_dealt += damage;
                adjust_hit_stat(ai, damage);
            }
        }
    }
    if !seated && matches!(kind, ACTOR_PLAYER | ACTOR_ENTITY) {
        world.human_mut(attacker).map_err(actor_error)?.runtime.hits += 1.0;
    }
    Ok(())
}

impl MissionHumanHit {
    fn power(self) -> f32 {
        match self {
            Self::Shot { power, .. }
            | Self::HostDamage { power }
            | Self::Stroke { power }
            | Self::Explosion { power }
            | Self::Fire { power }
            | Self::Landing { power }
            | Self::InCar { power } => power,
        }
    }

    /// HitInCar charges unscaled shots and HIT_IN_CAR. A car link with
    /// seat -1 selects HIT_IN_CAR in Process but not HitInCar in Hit.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:3815-3816,3858-3900,
    /// 3927-3940,3977-3982,4390-4396.
    fn cost(self, seated: bool) -> (f32, Option<usize>) {
        use ShotHitPart::*;
        match self {
            Self::HostDamage { power } => (power, Option::None),
            Self::Shot { power, .. } if seated => (power, Option::None),
            Self::Shot { power, part, .. } => {
                let (region, limb) = match part {
                    HandR => (HitBodyPart::Arm, Some(HUMAN_PROPERTY_ENERGY_HAND_R)),
                    HandL => (HitBodyPart::Arm, Some(HUMAN_PROPERTY_ENERGY_HAND_L)),
                    LegR => (HitBodyPart::Leg, Some(HUMAN_PROPERTY_ENERGY_LEG_R)),
                    LegL => (HitBodyPart::Leg, Some(HUMAN_PROPERTY_ENERGY_LEG_L)),
                    Head => (HitBodyPart::Head, Option::None),
                    Body => (HitBodyPart::Body, Option::None),
                    None => return (0.0, Option::None),
                };
                (power * region.damage_multiplier(), limb)
            }
            Self::InCar { power } => (if seated { power } else { 0.0 }, Option::None),
            Self::Stroke { power }
            | Self::Explosion { power }
            | Self::Fire { power }
            | Self::Landing { power } => (if seated { 0.0 } else { power }, Option::None),
        }
    }
}

impl MissionLoadSession {
    /// Only a live, initialized player supplies an energy bank. Standalone
    /// combat fixtures with no actor use the host's whole-life counter.
    pub(in crate::mission_load_session) fn script_player_energy(
        &self,
    ) -> Option<(ActorReferenceId, f32, f32)> {
        let actor = self.game_inline.get_player()?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let (current, maximum) = live_energy(world.human(actor).ok()?)?;
        alive(world, actor)
            .ok()?
            .then_some((actor, current, maximum))
    }

    pub(in crate::mission_load_session) fn sync_script_player_energy(
        &mut self,
        before: Option<(ActorReferenceId, f32, f32)>,
    ) {
        let after = self.script_player_energy();
        if after == before {
            return;
        }
        if let Some((_, energy, maximum)) = after {
            project_player_energy(
                &mut self.gameplay_tick.combat,
                self.indicators.as_mut(),
                energy,
                maximum,
            );
        }
    }

    /// Convert a loss expressed in HUD points once. Keep the fractional
    /// remainder in the live property rather than rounding each impact.
    pub(super) fn damage_host_player(&mut self, amount: i32) -> Result<bool, String> {
        if amount <= 0 || self.gameplay_tick.combat.game_over {
            return Ok(false);
        }
        let Some((player, current, maximum)) = self.script_player_energy() else {
            self.gameplay_tick.combat.apply_player_damage(amount);
            return Ok(true);
        };
        let power = if amount >= lives(current, maximum) as i32 {
            current
        } else {
            maximum * amount as f32 / 100.0
        };
        let hit = self.damage_unattributed_human(player, MissionHumanHit::HostDamage { power })?;
        Ok(hit != MissionHumanDamage::Ignored)
    }

    /// Legacy profiles store whole percentages only. Restore the actor too
    /// so the next VM property read cannot resurrect the pre-load value.
    pub fn restore_player_lives(&mut self, health: i32, max_health: i32) {
        let cap = max_health.max(1);
        let hp = health.clamp(0, cap);
        let combat = &mut self.gameplay_tick.combat;
        combat.player_max_health = cap;
        combat.player_health = hp;
        combat.low_hp_danger = (1..=LOW_HP_DANGER_THRESHOLD).contains(&hp);
        combat.game_over = hp == 0;
        if let Some(ind) = &mut self.indicators {
            ind.player_set_lives(hp as u32);
        }
        let Some(player) = self.game_inline.get_player() else {
            return;
        };
        let Some(world) = self
            .loader
            .as_mut()
            .map(|loader| &mut loader.content.actors.world)
        else {
            return;
        };
        let Ok(human) = world.human_mut(player) else {
            return;
        };
        let Some((_, maximum)) = live_energy(human) else {
            return;
        };
        let energy = maximum * hp as f32 / cap as f32;
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, energy.to_bits());
    }

    pub(super) fn heal_host_player(&mut self, amount: u8) -> Result<u8, String> {
        let Some((player, current, maximum)) = self.script_player_energy() else {
            return Ok(self.gameplay_tick.combat.heal_player(amount));
        };
        if self.gameplay_tick.combat.game_over || current <= 0.0 || current >= maximum {
            return Ok(0);
        }
        let energy = (current + maximum * f32::from(amount) / 100.0).min(maximum);
        self.loader
            .as_mut()
            .ok_or("missing first aid world")?
            .content
            .actors
            .world
            .set_human_property(player, HUMAN_PROPERTY_ENERGY, energy)
            .map_err(actor_error)?;
        let combat = &mut self.gameplay_tick.combat;
        project_player_energy(combat, self.indicators.as_mut(), energy, maximum);
        combat.damage_flash_ms = 0;
        combat.blood_splash_ms = 0;
        Ok(lives(energy, maximum)
            .saturating_sub(lives(current, maximum))
            .min(255) as u8)
    }

    pub(super) fn damage_mission_human(
        &mut self,
        attacker: ActorReferenceId,
        target: ActorReferenceId,
        hit: MissionHumanHit,
    ) -> Result<MissionHumanDamage, String> {
        self.with_human_hit_state(|session, state, report| {
            session.apply_mission_human_hit(state, report, Some(attacker), target, hit)
        })
    }

    pub(super) fn damage_unattributed_human(
        &mut self,
        target: ActorReferenceId,
        hit: MissionHumanHit,
    ) -> Result<MissionHumanDamage, String> {
        self.with_human_hit_state(|session, state, report| {
            session.apply_mission_human_hit(state, report, None, target, hit)
        })
    }

    // Hits outside the active script pass borrow the same VM and death
    // dispatcher as FIRE. Return the owner's state even when a hit fails.
    pub(super) fn with_human_hit_state<T>(
        &mut self,
        apply: impl FnOnce(
            &mut Self,
            &mut MissionScriptTickState,
            &mut MissionScriptTickReport,
        ) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        let mut report = MissionScriptTickReport {
            budget_remaining: mission_script_tick::PER_ACTOR_SCRIPT_DISPATCH_BUDGET,
            ..MissionScriptTickReport::default()
        };
        let dispatch = |session: &mut Self| apply(session, &mut state, &mut report);
        let result = if native_precision::current_precision().is_some() {
            dispatch(self)
        } else {
            Pc24PrecisionState::run_owner(self, |s| &mut s.precision, dispatch)
        };
        self.gameplay_tick.mission_scripts = state;
        result
    }

    pub(in crate::mission_load_session) fn damage_mission_human_explosion(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        source: Option<ActorReferenceId>,
        target: ActorReferenceId,
        power: f32,
    ) -> Result<MissionHumanDamage, String> {
        self.apply_mission_human_hit(
            state,
            report,
            source,
            target,
            MissionHumanHit::Explosion { power },
        )
    }

    pub(super) fn apply_mission_human_hit(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        source: Option<ActorReferenceId>,
        target: ActorReferenceId,
        hit: MissionHumanHit,
    ) -> Result<MissionHumanDamage, String> {
        use MissionHumanDamage::*;
        let power = hit.power();
        if !power.is_finite()
            || power <= 0.0
            || source == Some(target)
            || matches!(
                hit,
                MissionHumanHit::Shot {
                    part: ShotHitPart::None,
                    ..
                }
            )
        {
            return Ok(Ignored);
        }
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing mission hit world")?
            .content
            .actors
            .world;
        if let Some(actor) = source {
            world.state(actor).map_err(actor_error)?;
            if !matches!(hit, MissionHumanHit::Explosion { .. }) && !alive(world, actor)? {
                return Ok(Ignored);
            }
        }
        if !alive(world, target)? {
            return Ok(Ignored);
        }
        let entity = world.actor_type_word(target).map_err(actor_error)? == ACTOR_ENTITY;
        if entity {
            // C_entity::Hit resets its ghost before entering C_human::Hit.
            world
                .entity_mut(target)
                .map_err(actor_error)?
                .game_init_state_mut()
                .ghost
                .reset();
        }
        let ChargedHit {
            damage,
            mut effects,
        } = self.charge_human_hit(state, source, target, hit)?;
        if let (true, Some(attacker)) = (entity, source) {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("missing hit history world")?
                .content
                .actors
                .world;
            effects = effects.and(note_attack(
                world,
                target,
                attacker,
                power,
                self.game_inline.get_game_time() as u32,
            ));
        }
        if damage == Killed {
            effects = effects.and(self.finish_human_death(state, report, target));
        }
        effects.map(|()| damage)
    }

    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:3890-3899. Use the
    /// actors' world origins, independently of the ray contact point.
    fn lethal_close_shot(
        &mut self,
        source: Option<ActorReferenceId>,
        frame: FrameKey,
    ) -> Result<bool, String> {
        let from = source
            .and_then(|id| self.resolve_live_actor_frame(id))
            .ok_or("missing or stale close-range attacker frame")?;
        let a = self
            .arena
            .frame_world_position(from)
            .map_err(|e| format!("attacker position: {e:?}"))?;
        let b = self
            .arena
            .frame_world_position(frame)
            .map_err(|e| format!("target position: {e:?}"))?;
        let [x, y, z] = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let square = (x * x + y * y) + z * z;
        if !square.is_finite() {
            return Err("invalid close-range hit separation".into());
        }
        Ok(square < 9.0)
    }

    fn charge_human_hit(
        &mut self,
        state: &mut MissionScriptTickState,
        source: Option<ActorReferenceId>,
        target: ActorReferenceId,
        hit: MissionHumanHit,
    ) -> Result<ChargedHit, String> {
        use MissionHumanDamage::*;
        let player = self.resolve_gameplay_player_actor();
        let is_player = player == Some(target);
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing mission hit world")?
            .content
            .actors
            .world;
        let human = world.human(target).map_err(actor_error)?;
        let kind = world.actor_type_word(target).map_err(actor_error)?;
        // mafia-re 2a0d9f5 game/actors/C_player.cpp:1236-1241,
        // game/ai/jp_ai_prislusnici.cpp:1570-1587, game/actors/C_human.cpp:3757-3769.
        if kind == ACTOR_PLAYER
            && world.player(target).map_err(actor_error)?.controls_locked()
            && !self
                .ai_manager
                .police
                .actions()
                .iter()
                .any(|a| a.suspect == Some(target) || a.members.contains(&target))
        {
            return Ok(ChargedHit::IGNORED);
        }
        if self.game_inline.cheat_input().cheats & GAMEF_INVULNERABLE != 0
            && (is_player || human.human_type_mask() == HUMAN_TYPE_FRIEND)
        {
            return Ok(ChargedHit::IGNORED);
        }
        let seated = match human.car() {
            Some(car) if human.seat() != HUMAN_SEAT_NONE => {
                world.actor_type_word(car).map_err(actor_error)? == ACTOR_CAR
            }
            _ => false,
        };
        let (damage, limb) = hit.cost(seated);
        if !damage.is_finite()
            || (!seated && damage <= 0.0 && !matches!(hit, MissionHumanHit::InCar { .. }))
        {
            return Ok(ChargedHit::IGNORED);
        }
        let frame = self
            .resolve_live_actor_frame(target)
            .ok_or("missing or stale hit target frame")?;
        let script_ready = kind == ACTOR_ENTITY
            && !state.is_actor_paused(target, ActorProgramKind::Entity)
            && world
                .entity(target)
                .map_err(actor_error)?
                .program()
                .and_then(|p| p.runtime())
                .is_some_and(|p| p.stage == RuntimeStage::Ready);
        let notify_hit = script_ready
            && source.is_some()
            && player == source
            && human.game_init_fields().human_flags.unwrap_or_default()
                & HUMANF_EVENT_HIT_FROM_PLAYER
                != 0;
        let close_kill = !seated
            && matches!(
                hit,
                MissionHumanHit::Shot {
                    close_range: true,
                    ..
                }
            )
            && self.lethal_close_shot(source, frame)?;

        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing mission hit world")?
            .content
            .actors
            .world;
        if notify_hit {
            world
                .program_set_event(
                    target,
                    EVENT_HIT_FROM_PLAYER,
                    Some(self.game_inline.act_state_changed_mut()),
                )
                .map_err(actor_error)?;
        }
        let human = world.human_mut(target).map_err(actor_error)?;
        let (current, maximum) = live_energy(human).ok_or("invalid live human energy")?;
        if current < 0.01 {
            return Ok(ChargedHit::IGNORED);
        }
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:3786-3799. A wound
        // also drops the box, after protection gates but before damage.
        if is_player {
            if let Some(hud) = &mut self.indicators {
                hud.remove_flags(INDF_MAP | INDF_THIEF);
            }
        }
        human.runtime.killer = source;
        let mut effects = if human.carrying_box() {
            self.drop_carried_box(target)
        } else {
            Ok(())
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing mission hit world")?
            .content
            .actors
            .world;
        let human = world.human_mut(target).map_err(actor_error)?;
        let box_released = !human.carrying_box();
        // Keep the existing host HUMAN_CANDIE floor. A protected target
        // already below one point must never gain energy from a hit.
        let can_die = !state.human_can_die.contains(&(Some(target), false));
        let effective_damage = if is_player
            && matches!(hit, MissionHumanHit::Stroke { .. })
            && self.gameplay_tick.combat.melee_blocking
        {
            self.gameplay_tick.combat.set_toast("ZABLOKOVÁNO!", 900);
            damage * crate::combat_gameplay::MELEE_BLOCK_DAMAGE_MULTIPLIER
        } else {
            damage
        };
        let mut energy = if close_kill {
            0.0
        } else {
            current - effective_damage
        };
        if !can_die {
            energy = energy.max(current.min(1.0));
        }
        if energy < 0.01 {
            energy = 0.0;
        }
        if is_player {
            project_player_hit(
                &mut self.gameplay_tick.combat,
                self.indicators.as_mut(),
                current,
                maximum,
                energy,
            );
        }
        let killed = energy == 0.0;
        human.runtime.throw_swung = false;
        human.set_loading_shells(false);
        human.set_fire_held(false);
        human.apply_do_aimed(false);
        human.pose_null_rotate();
        human.apply_reset_weapon_effects();
        human.set_reload_effects(false);
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:3803-3814. Only the
        // active player's current theft owns the lockpick and police flag.
        let interrupt_theft = is_player
            && human.action_state() == HUMAN_ACTION_STEAL
            && self.gameplay_tick.lockpick.is_some_and(|pick| {
                pick.player_actor == target && Some(pick.car_actor) == human.runtime.stealing_car
            });
        if interrupt_theft {
            human.runtime.action_time = -1;
        }
        // The on-foot path also clears already negative limb values.
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:4017-4024.
        if !seated {
            for index in HUMAN_PROPERTY_ENERGY_HAND_L..=HUMAN_PROPERTY_ENERGY_LEG_R {
                let value = human.current_properties.float_component(index);
                // mafia-re 2a0d9f5 game/actors/C_human.cpp:3956-3962.
                // Fire injures all four limbs even on a non-lethal hit.
                let loss = match (hit, index) {
                    (
                        MissionHumanHit::Fire { .. },
                        HUMAN_PROPERTY_ENERGY_HAND_L | HUMAN_PROPERTY_ENERGY_HAND_R,
                    ) => Some(damage * 0.3),
                    (
                        MissionHumanHit::Fire { .. },
                        HUMAN_PROPERTY_ENERGY_LEG_L | HUMAN_PROPERTY_ENERGY_LEG_R,
                    ) => Some(damage * 0.5),
                    _ if limb == Some(index) => Some(damage),
                    _ => None,
                };
                let next = loss.map_or(value, |loss| value - loss);
                if next < 0.0 {
                    human
                        .current_properties
                        .set_component_bits(index, 0.0f32.to_bits());
                } else if loss.is_some() {
                    human
                        .current_properties
                        .set_component_bits(index, next.to_bits());
                }
            }
        }
        human
            .current_properties
            .set_component_bits(HUMAN_PROPERTY_ENERGY, energy.to_bits());
        let animate = killed || (!seated && !human.no_anim_hit());
        let wingman = human.wingman();
        if let Some(attacker) = source {
            effects = effects.and(note_hit(
                world,
                attacker,
                target,
                if seated { hit.power() } else { damage },
                seated,
                self.game_inline.get_game_time() as u32,
            ));
        }
        if interrupt_theft {
            self.cancel_lockpick();
        }
        if killed {
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:4010-4015,4050-4085,
            // 4397-4415. Terminal reactions replace even a looping script.
            effects = effects.and(self.record_lethal_hit(target, source, hit, seated));
            effects = effects.and(self.release_actor_script_animation(target));
            // Do_WeaponDrop would otherwise retry an interrupted box transfer.
            if !seated && box_released {
                effects = effects.and(self.drop_scripted_death_weapon(state, target, true));
            }
        }
        if wingman >= 0 {
            if let Some(hud) = &mut self.indicators {
                hud.player_set_wingman_lives(wingman as u32, lives(energy, maximum));
            }
        }
        if !is_player && animate && !self.script_controls_animation(frame) {
            let mut city = std::mem::take(&mut self.gameplay_tick.city_tick);
            city_tick::trigger_pedestrian_combat_reaction(self, &mut city, frame.0, killed);
            self.gameplay_tick.city_tick = city;
        }
        let damage = if killed {
            Killed
        } else if damage == 0.0 {
            Ignored
        } else {
            Wounded
        };
        Ok(ChargedHit { damage, effects })
    }

    /// Apply the lethal part of the hit before the entity receives
    /// ATTACKED. Its Death callback observes the depleted bank and !alive.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:3995-4016,4397-4401,4416-4430.
    fn record_lethal_hit(
        &mut self,
        target: ActorReferenceId,
        source: Option<ActorReferenceId>,
        hit: MissionHumanHit,
        seated: bool,
    ) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing lethal hit world")?
            .content
            .actors
            .world;
        let human = world.human_mut(target).map_err(actor_error)?;
        let dead_driver = if seated && human.seat() == 0 && !human.runtime.net_direct {
            human.car()
        } else {
            None
        };
        let score = self.game_inline.score();
        let police = human.human_type_mask() == HUMAN_TYPE_POLICE;
        if score.is_score_on()
            && source.is_some()
            && source == self.game_inline.get_player()
            && (police || human.score_bonus())
        {
            if let Some(hud) = &mut self.indicators {
                // A police kill refreshes the HUD without adding a bonus.
                let bonus = if police { 0 } else { 500 };
                crate::game_housekeeping::score_set(
                    self.game_inline.score_mut(),
                    score.get_score().wrapping_add(bonus),
                    &mut mission_script_tick::IndicatorsBonusSink(hud),
                );
            }
        }
        human.stop_script_motion();
        human.set_alive(false);
        if !seated && matches!(hit, MissionHumanHit::Shot { .. }) {
            human.set_killed_by_shot(true);
        }
        truncate_inventory(human, &self.definition_tables);
        world
            .state_mut_inner(target)
            .map_err(actor_error)?
            .set_alive(false);
        if let Some(car) = dead_driver {
            world
                .car_mut(car)
                .map_err(actor_error)?
                .set_driver_killed(true)?;
        }
        Ok(())
    }

    /// The host settles the actor immediately, without a second clock or a
    /// simulated native animation duration. Run the owner's event before
    /// clearing its job and publishing dead, just as C_entity::Death does.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:7957-7969,
    /// game/actors/C_human.cpp:1694-1719,4866-4871. The timer exit to
    /// ACTSTATE_NONE was checked at Game.exe RVA 0x17aba0 (REA ev_2edfd73b63).
    pub(in crate::mission_load_session) fn finish_human_death(
        &mut self,
        state: &mut MissionScriptTickState,
        report: &mut MissionScriptTickReport,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        // A forced death leaves a stopped pose. The player has a separate
        // blender. Neither may be claimed by the city's idle controller.
        if let Some(presentation) = self
            .gameplay_tick
            .city_tick
            .mission_humans
            .iter_mut()
            .find(|human| human.actor == actor)
        {
            presentation.defeated = true;
            presentation.bound_idle_anim = false;
            presentation.hit_anim_ms = 0;
        }
        let drive = self.stop_dying_script_drives(actor);
        let callback = mission_script_tick::dispatch_death_event(self, state, report, actor);
        self.notify_m62_npc_kill_events(state, actor);
        self.release_actor_script_activity(actor);
        let shadow = self.remove_human_shadow(actor, self.resolve_live_actor_frame(actor));
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing death world")?
            .content
            .actors
            .world;
        if let Ok(entity) = world.entity_mut(actor) {
            let ai = entity.game_init_state_mut();
            ai.action_manager.clear(false);
            ai.ai_state_flags |= crate::ai_entity_core::AISTATEF_DISMISSED;
        }
        let human = world.human_mut(actor).map_err(actor_error)?;
        human.stop_script_motion();
        human.runtime.last_velocity = [0.0; 3];
        human.runtime.velocity_ramp = 0.0;
        human.pose_null_rotate();
        // Keep the upper collision and the allocations owned by GameDone.
        // A passenger release above may have reinserted both collisions.
        let flags: Vec<_> = human
            .runtime
            .coll_objects
            .iter()
            .flatten()
            .map(|o| o.flags)
            .collect();
        let erase = human.apply_deactivate_colls(true, &flags);
        human.runtime.colls_active = false;
        let mut cleanup = Ok(());
        for (object, selected) in human.runtime.coll_objects.iter_mut().flatten().zip(erase) {
            if selected && object.in_cell() {
                if let Err(error) = self.collision.dyn_erase(object) {
                    cleanup = Err(format!("death DynErase: {error:?}"));
                }
            }
        }
        self.police_init.del_person(actor.identity());
        let camera = if self.game_inline.get_player() == Some(actor) {
            self.camera_runtime
                .set_mode(&mut self.arena, CAMERA_DEATH, true)
                .map(|_| ())
                .map_err(|error| format!("death camera: {error:?}"))
        } else {
            Ok(())
        };
        if let Some(base) = human.runtime.base_frame_key {
            crate::game_housekeeping::lightness_del_live(&mut self.game_lists, base);
        }
        let locks = unlock_human_vehicles(world, actor);
        world.human_mut(actor).map_err(actor_error)?.runtime.dead = true;
        world.set_actor_dead(actor, true).map_err(actor_error)?;
        world
            .set_actor_act_state(
                actor,
                ACTSTATE_NONE,
                Some(self.game_inline.act_state_changed_mut()),
            )
            .map_err(actor_error)?;
        let search = self.register_dead_body_search(actor);
        let drive = drive.and_then(|held| match held {
            Some(call) if callback.is_ok() => self.finish_held_drive_death(state, call),
            _ => Ok(()),
        });
        callback
            .and(drive)
            .and(shadow)
            .and(cleanup)
            .and(camera)
            .and(locks)
            .and(search)
    }
}

fn truncate_inventory(
    human: &mut HumanState,
    definitions: &crate::game_definition_tables::GameDefinitionTables,
) {
    human.apply_inventory_truncate(definitions.item_count() as u32, &|id| {
        definitions
            .item_def(usize::from(id))
            .map(|d| (d.ammo_max, d.spare_max))
    });
}
