//! Select a live mission actor without manufacturing a parallel CombatTarget.
//! The sight line is a host control. The muzzle-to-contact trace is still
//! clipped against static geometry, vehicles and shootable detectors before
//! the inventory or an actor's energy is changed.
#![forbid(unsafe_code)]

use super::human_damage::{MissionHumanDamage, MissionHumanHit};
use super::{ActorReferenceId, ActorSource, ActorVtable, MissionLoadSession, ModelArena};
use crate::actor_shot::ShotHitPart;
use crate::actor_world::ACTSTATE_ACTIVE;
use crate::game_actors_misc as shot;
use crate::human_actor::{HumanState, ShotSkeleton, HUMAN_TYPE_FRIEND};
use glam::Vec3;

#[derive(Clone, Copy, Debug)]
pub(super) struct HumanContact {
    pub actor: ActorReferenceId,
    pub point: [f32; 3],
    pub part: ShotHitPart,
}

#[derive(Clone, Copy)]
pub(super) enum Attack {
    Bullet,
    Strike,
}

fn vector(value: Vec3) -> shot::Vec3 {
    shot::Vec3::new(value.x, value.y, value.z)
}

// Read the joint transforms of the current pose only at the instant of
// the shot. An unresolved joint excludes its bones instead of introducing
// an artificial rectangle between the character and the world origin.
// mafia-re 2a0d9f5 game/actors/g_shot.cpp:45-100 (GAME 0x5d6f80, 0x5d6fe0).
fn skeleton_hit(
    arena: &mut ModelArena,
    skeleton: &ShotSkeleton,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<(ShotHitPart, Vec3)> {
    let pose = shot::ShotSkeleton {
        joint_positions: skeleton.joints.map(|joint| {
            joint
                .and_then(|key| arena.frame_world_position(key).ok())
                .map_or_else(|| vector(Vec3::NAN), |p| vector(Vec3::from_array(p)))
        }),
        bones: skeleton.bones.map(|bone| shot::ShotBone {
            joint0: bone.joint0,
            joint1: bone.joint1,
            start: bone.start,
            end: bone.end,
            radius: bone.radius,
            part: bone.part as i32,
        }),
    };
    let (part, depth) = pose.forward_hit(vector(origin), vector(direction), range * range)?;
    let part = match part {
        shot::HIT_PART_HAND_R => ShotHitPart::HandR,
        shot::HIT_PART_HAND_L => ShotHitPart::HandL,
        shot::HIT_PART_LEG_R => ShotHitPart::LegR,
        shot::HIT_PART_LEG_L => ShotHitPart::LegL,
        shot::HIT_PART_BODY => ShotHitPart::Body,
        shot::HIT_PART_HEAD => ShotHitPart::Head,
        _ => return None,
    };
    Some((part, origin + direction * depth))
}

#[derive(Clone, Copy)]
struct Sight {
    origin: Vec3,
    direction: Vec3,
    range: f32,
    attack: Attack,
}

impl Sight {
    // The host's narrow centre assist accounts for the gap between the
    // orbit camera and the hand. It can only choose a torso. Deliberate
    // high or low aim still needs to intersect an animated bone.
    fn contact(
        self,
        arena: &mut ModelArena,
        human: &HumanState,
        feet: Vec3,
    ) -> Option<(ShotHitPart, Vec3)> {
        let seated = human.car().is_some();
        let height = if seated {
            0.65
        } else if human.crouching() {
            0.9
        } else {
            1.35
        };
        let centre = feet + Vec3::Y * height;
        let delta = centre - self.origin;
        let depth = delta.dot(self.direction);
        if !depth.is_finite() || depth <= 0.0 || depth > self.range + 1.0 {
            return None;
        }
        let offset = delta - self.direction * depth;
        if offset.length_squared() > 2.5 * 2.5 {
            return None;
        }
        let aim = match self.attack {
            Attack::Bullet => {
                if let Some(hit) = skeleton_hit(
                    arena,
                    &human.runtime.shot_skeleton,
                    self.origin,
                    self.direction,
                    self.range,
                ) {
                    return Some(hit);
                }
                (offset.length_squared() <= 0.3 * 0.3).then_some(centre)?
            }
            Attack::Strike => {
                if seated
                    || offset.y.abs() > 0.9
                    || offset.x * offset.x + offset.z * offset.z > 0.55 * 0.55
                {
                    return None;
                }
                Vec3::new(centre.x, self.origin.y, centre.z)
            }
        };
        (aim.distance_squared(self.origin) <= self.range * self.range)
            .then_some((ShotHitPart::Body, aim))
    }
}

impl MissionLoadSession {
    // The host currently commits a single normal strike. Charged swings,
    // back attacks and the animated strike-frame sweep are separate work.
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:1954-1975,1996-2004.
    pub(super) fn player_strike_power(&self, player: ActorReferenceId) -> Result<f32, String> {
        use crate::human_actor::{
            GAMEITEM_BASEBALL_BAT, GAMEITEM_KNIFE, GAMEITEM_KNUCKLEDUSTER, GAMEITEM_SWORD,
            HUMAN_PROPERTY_STRENGTH,
        };
        let world = &self
            .loader
            .as_ref()
            .ok_or("lost strike world")?
            .content
            .actors
            .world;
        let human = world
            .human(player)
            .map_err(|e| format!("strike owner: {e:?}"))?;
        let gt = &self.gameplay_tick;
        let hand = if gt.weapon_visual.inventory_owner == Some(player) {
            human.inventory().right_hand().item_id()
        } else if gt.weapons.holstered {
            0
        } else {
            crate::weapon_models::weapon_slot_to_gameitem_id(gt.weapons.active_slot) as u16
        };
        let power = match hand {
            0 => 4.0,
            GAMEITEM_KNUCKLEDUSTER => 7.0,
            GAMEITEM_KNIFE => 6.0,
            GAMEITEM_BASEBALL_BAT => 10.0,
            GAMEITEM_SWORD => 50.0,
            _ => 5.0,
        };
        Ok(crate::native_precision::mul(
            power,
            human
                .current_properties()
                .float_component(HUMAN_PROPERTY_STRENGTH),
        ))
    }

    pub(super) fn aimed_mission_human(
        &mut self,
        origin: [f32; 3],
        direction: [f32; 3],
        range: f32,
        attack: Attack,
    ) -> Option<HumanContact> {
        let player = self.resolve_gameplay_player_actor()?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let shooter_type = world.human(player).ok()?.human_type_mask();
        let sight = Sight {
            origin: Vec3::from_array(origin),
            direction: Vec3::from_array(direction).try_normalize()?,
            range,
            attack,
        };
        let mut closest = None;
        let mut best = f32::INFINITY;
        for &actor in world.source(ActorSource::Primary).iter().flatten() {
            if actor == player {
                continue;
            }
            let Ok(base) = world.state(actor) else {
                continue;
            };
            if !matches!(base.vtable, ActorVtable::Entity | ActorVtable::Human)
                || base.act_state() != ACTSTATE_ACTIVE
                || base.get_dead()
                || !base.alive()
            {
                continue;
            }
            let Ok(human) = world.human(actor) else {
                continue;
            };
            // GameInit transfers the model reference from the scene to
            // the actor until GameDone. This changes ownership only. An
            // active human can still be visible and hit during that time.
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:3193-3197,3466-3471.
            if !human.alive()
                || human.runtime.dead
                // The anger exception belongs to an entity shooting the
                // player. This path always starts at the player.
                || !HumanState::can_hit_filter_human_type(shooter_type, human.human_type_mask(), false)
            {
                continue;
            }
            let Some(frame) = self.resolve_live_actor_frame(actor) else {
                continue;
            };
            if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            let Some((part, point)) = sight.contact(&mut self.arena, human, Vec3::from_array(pos))
            else {
                continue;
            };
            let distance = point.distance_squared(sight.origin);
            if distance < best {
                best = distance;
                closest = Some(HumanContact {
                    actor,
                    point: point.to_array(),
                    part,
                });
            }
        }
        closest
    }

    pub(super) fn commit_player_hit(
        &mut self,
        player: ActorReferenceId,
        contact: HumanContact,
        hit: MissionHumanHit,
    ) -> Result<bool, String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("lost player hit world")?
            .content
            .actors
            .world;
        let kind = world
            .human(contact.actor)
            .map_err(|e| format!("hit actor: {e:?}"))?
            .human_type_mask();
        let damage = self.damage_mission_human(player, contact.actor, hit)?;
        if damage == MissionHumanDamage::Ignored {
            return Ok(false);
        }
        let combat = &mut self.gameplay_tick.combat;
        combat.hits_landed = combat.hits_landed.saturating_add(1);
        if !matches!(
            kind,
            HUMAN_TYPE_FRIEND
                | crate::entity_actor::game_init::HUMAN_TYPE_CIVILIAN
                | crate::entity_actor::game_init::HUMAN_TYPE_CIVILIAN_ARMED
        ) && damage == MissionHumanDamage::Killed
        {
            combat.enemies_defeated = combat.enemies_defeated.saturating_add(1);
        }
        self.gameplay_tick.crosshair_hit_flash_ms = 220;
        Ok(true)
    }
}

#[cfg(test)]
#[path = "human_target/tests.rs"]
mod tests;
