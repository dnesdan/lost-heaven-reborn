//! A fired round keeps its original weapon parameters through the actor pass.
#![forbid(unsafe_code)]

use super::{
    city_tick, destruction::PlayerGunshot, detector_hit::DynamicImpact, human_damage,
    human_target::Attack, ActorReferenceId, MissionLoadSession, CHAPTER_ENEMY_TARGET_ID_BASE,
    PEDESTRIAN_TARGET_ID_BASE,
};
use crate::combat_gameplay::CombatTickOutput;
use crate::native_precision::Pc24PrecisionState;

pub(super) struct PlayerRound {
    pub shot: PlayerGunshot,
    pub player_actor: Option<ActorReferenceId>,
    pub player_pos: [f32; 3],
    pub aim_yaw: f32,
    pub active_slot: usize,
    pub weapon_slot: usize,
    pub active_item_id: u16,
    pub base_damage: f32,
    pub close_range: bool,
}

impl MissionLoadSession {
    // TickShoot delivers Hit after AI. GAME 0x5a5604, 0x5a5735, 0x5a5a47
    // and 0x5a6370 (mafia-re 2a0d9f5 game/mission/game.cpp:1987-2111, 82.37%,
    // REA ev_672ad5a2d74228021870afd4ef5057958d06edf96b7bced006648e57770d987e).
    // Ammo, recoil, cooldown and the penetration draw belong to the initial
    // firing step. Resolve the entire outstanding segment once, at live poses.
    pub(super) fn commit_pending_shot(&mut self, mut round: PlayerRound) -> Result<(), String> {
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let impact = session.refresh_player_gunshot(&mut round.shot)?;
                let mut out = CombatTickOutput {
                    shot_fired: true,
                    ..Default::default()
                };
                if !round.shot.pellet_target_hits.is_empty() {
                    session.apply_planned_gunshot_target_hits(
                        &round.shot,
                        round.active_item_id,
                        round.base_damage,
                        &mut out,
                    );
                } else if let Some(index) = round.shot.target_index {
                    let state = &mut session.gameplay_tick;
                    state.combat.resolve_weapon_hit(
                        [round.player_pos[0], round.player_pos[2]],
                        round.aim_yaw,
                        round.active_slot,
                        std::slice::from_mut(&mut state.combat_targets[index]),
                        &mut out,
                    );
                }
                session.finish_player_shot(round, impact, &mut out)?;
                session.present_combat_hit(&out);
                Ok(())
            },
        )
    }

    pub(super) fn finish_player_shot(
        &mut self,
        round: PlayerRound,
        impact: Option<DynamicImpact>,
        out: &mut CombatTickOutput,
    ) -> Result<(), String> {
        let shot = round.shot;
        let mut human_hit = false;
        if let Some(hit) = impact {
            self.deliver_dynamic_impact(
                hit,
                Attack::Bullet,
                shot.aim_dir,
                shot.end,
                round.base_damage,
            )?;
        } else if let Some(contact) = shot.human {
            human_hit = self.commit_player_hit(
                round.player_actor.ok_or("lost player during shot")?,
                contact,
                human_damage::MissionHumanHit::Shot {
                    power: round.base_damage,
                    part: contact.part,
                    close_range: round.close_range,
                },
            )?;
        } else {
            if shot.chapter.is_some() {
                let _ = self.apply_aimed_chapter_hit(
                    round.player_pos,
                    round.weapon_slot,
                    round.base_damage,
                    shot.chapter,
                    out,
                );
            }
            if !shot.pellet_target_hits.is_empty() {
                self.reconcile_gunshot_pellet_targets(round.player_pos, &shot, out);
            } else if shot.chapter.is_none() && shot.target_index.is_some() {
                let _ = self.reconcile_standalone_hostile_hit(round.player_pos, out);
            }
        }
        let fx = &mut self.gameplay_tick.ballistics_fx;
        fx.spawn_gunshot_world(
            round.active_slot,
            human_hit || out.hit_target_id.is_some(),
            Some(shot.muzzle),
            Some(shot.aim_dir),
            Some(shot.end),
        );
        // Pin only the primary bullet to its measured hit, leaving pellet spread.
        if let Some(primary) = fx.tracers.last_mut() {
            primary.world_end = Some(shot.end);
        }
        // A confirmed dynamic hit owns its response. Do not shatter a
        // different window, launch a nearby prop or puncture a tyre on
        // the other side of the measured surface by proximity.
        if impact.is_none() {
            self.handle_gunfire_vehicle_and_glass_hits(&shot, round.active_slot)?;
            if let Some(vehicle) = shot.vehicle {
                self.apply_tank_hit_count_name_fallback(vehicle, shot.end, round.player_pos)?;
            }
            let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
            city_tick::apply_ambient_impact(self, &mut city_state, shot.end, 1.8, 7.0);
            self.gameplay_tick.city_tick = city_state;
        }

        // Persistent 3D world decals: crimson ground blood pool on human/enemy hit,
        // or dark bullet impact hole on static wall/ground surface contact.
        let hit_living = human_hit || out.hit_target_id.is_some();
        if hit_living {
            let blood_y = self.query_ground_height(shot.end);
            let lethal = out.enemy_defeated;
            let size = if lethal { 0.85 } else { 0.55 };
            self.gameplay_tick
                .push_world_decal(crate::session_world_fx::PersistentWorldDecal {
                    pos: [shot.end[0], blood_y, shot.end[2]],
                    yaw: round.aim_yaw,
                    width: size,
                    length: size * 1.15,
                    color: [0.42, 0.03, 0.03, 0.84],
                    age_ms: 0,
                    max_age_ms: 25_000,
                });
        } else if shot.end.iter().all(|v| v.is_finite())
            && shot.muzzle.iter().all(|v| v.is_finite())
        {
            let dx = shot.end[0] - shot.muzzle[0];
            let dy = shot.end[1] - shot.muzzle[1];
            let dz = shot.end[2] - shot.muzzle[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            // Emit bullet-hole decal when the ray struck a surface within range.
            if impact.is_some()
                || shot.vehicle.is_some()
                || (dist.is_finite()
                    && dist > 0.25
                    && dist < super::DEFAULT_PLAYER_TRACER_RANGE_M - 0.5)
            {
                self.gameplay_tick.push_world_decal(
                    crate::session_world_fx::PersistentWorldDecal {
                        pos: shot.end,
                        yaw: round.aim_yaw,
                        width: 0.14,
                        length: 0.14,
                        color: [0.08, 0.07, 0.06, 0.85],
                        age_ms: 0,
                        max_age_ms: 20_000,
                    },
                );
            }
        }
        Ok(())
    }

    /// Case-insensitive actor/frame-name fallback for `SETTANKHITCOUNT` (`191`)
    /// when a gunshot hits a vehicle frame whose actor handle was not directly
    /// resolved by `hit_car_actor` inside `damage_vehicle_on_shot`.
    fn apply_tank_hit_count_name_fallback(
        &mut self,
        vehicle: super::destruction::VehicleMeshHit,
        impact_pos: [f32; 3],
        player_pos: [f32; 3],
    ) -> Result<(), String> {
        if self
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .is_empty()
        {
            return Ok(());
        }
        let root = vehicle.root();
        if self.arena.frame(root).is_err() || self.gameplay_tick.vehicle_disabled(root) {
            return Ok(());
        }
        // `damage_vehicle_on_shot` already decremented `car_tank_hit_counts`
        // whenever `hit_car_actor(root)` or `in_car` resolved the car actor.
        if self.hit_car_actor(root)?.is_some()
            || self
                .gameplay_tick
                .in_car
                .is_some_and(|car| self.resolve_live_actor_frame(car) == Some(root))
        {
            return Ok(());
        }
        let root_name = super::helpers::trim_nul_bytes(
            self.arena.frame_name_or_empty(root).unwrap_or(&[]),
        );
        if root_name.is_empty() {
            return Ok(());
        }
        let matched_actor_id = self.loader.as_ref().and_then(|loader| {
            let world = &loader.content.actors.world;
            self.gameplay_tick
                .mission_scripts
                .car_tank_hit_counts
                .keys()
                .copied()
                .find(|&actor_id| {
                    if self
                        .gameplay_tick
                        .mission_scripts
                        .unbreakable_cars
                        .contains(&actor_id)
                    {
                        return false;
                    }
                    world.owned_actor_references().any(|actor| {
                        if actor.identity() != actor_id {
                            return false;
                        }
                        let Some(frame_ref) = world.state(actor).ok().and_then(|s| s.frame_id())
                        else {
                            return false;
                        };
                        let key = crate::frame_transform::FrameKey(frame_ref.identity());
                        if self.arena.lookup_reference(key) != frame_ref {
                            return false;
                        }
                        let name = super::helpers::trim_nul_bytes(
                            self.arena.frame_name_or_empty(key).unwrap_or(&[]),
                        );
                        !name.is_empty() && name.eq_ignore_ascii_case(root_name)
                    })
                })
        });
        let Some(actor_id) = matched_actor_id else {
            return Ok(());
        };
        let tank_exploded = self
            .gameplay_tick
            .mission_scripts
            .car_tank_hit_counts
            .get_mut(&actor_id)
            .is_some_and(|(hits_left, _)| {
                if *hits_left > 0 {
                    *hits_left -= 1;
                    *hits_left == 0
                } else {
                    false
                }
            });
        if tank_exploded && !self.gameplay_tick.vehicle_disabled(root) {
            let center = self
                .arena
                .frame_world_position(root)
                .ok()
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or(impact_pos);
            let root_ref = self.arena.lookup_reference(root);
            if let Some(event) = self.begin_script_vehicle_blast(root_ref, center) {
                self.finish_script_vehicle_parts(root, false);
                self.apply_script_vehicle_host_reactions(event, player_pos);
            }
        }
        Ok(())
    }

    pub(super) fn present_combat_hit(&mut self, out: &CombatTickOutput) {
        if let Some(target_id) = out.hit_target_id {
            self.gameplay_tick.crosshair_hit_flash_ms = 220;
            if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE).contains(&target_id) {
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::trigger_pedestrian_combat_reaction(
                    self,
                    &mut city_state,
                    target_id - PEDESTRIAN_TARGET_ID_BASE,
                    out.enemy_defeated,
                );
                self.gameplay_tick.city_tick = city_state;
            }
        }
    }
}
