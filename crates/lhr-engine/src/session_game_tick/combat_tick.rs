//! Combat target synchronization, gunshot/melee hit reconciliation, hostile visuals, and dropped weapons.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    /// Ground all newly registered `campaign_chapter` and `mise14_parnik` hostiles onto
    /// the real static terrain surface rather than copying `start_pos[1]`.
    pub(super) fn ground_mission_hostiles(&mut self, hint_y: f32) {
        let base_y = finite_or_zero(hint_y);
        if self.gameplay_tick.campaign_chapter.active {
            let count = self.gameplay_tick.campaign_chapter.enemy_count;
            for idx in 0..count {
                let enemy = self.gameplay_tick.campaign_chapter.enemies[idx];
                if !enemy.alive || !enemy.pos_xz[0].is_finite() || !enemy.pos_xz[1].is_finite() {
                    continue;
                }
                let grounded_y =
                    self.query_ground_height([enemy.pos_xz[0], base_y, enemy.pos_xz[1]]);
                let shooter_id = (idx + 1) as u32;
                let hp = enemy.hp.ceil().max(1.0) as i32;
                let _ = self.gameplay_tick.hostile_ai.update_shooter_pos(
                    shooter_id,
                    [enemy.pos_xz[0], grounded_y, enemy.pos_xz[1]],
                    hp,
                );
                self.gameplay_tick
                    .combat_target_y
                    .insert(CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32, grounded_y);
            }
        }
        if self.gameplay_tick.mise14_parnik.active
            && matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            let g = self.gameplay_tick.mise14_parnik.councilman_xz;
            if g[0].is_finite() && g[1].is_finite() {
                let grounded_y = self.query_ground_height([g[0], base_y, g[1]]);
                let _ = self
                    .gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(PARNIK_GUARD_HOSTILE_ID, [g[0], grounded_y, g[1]]);
                self.gameplay_tick.combat_target_y.insert(
                    HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID,
                    grounded_y,
                );
            }
        }
    }

    /// Broadcast a non-silenced player firearm shot (`ARENA_SOUND_SHOT`) into
    /// the native AI director's auditory sensor queue.
    pub(super) fn record_player_firearm_shot_noise(&mut self, pos: [f32; 3]) {
        let active_item_id = self.gameplay_tick.weapons.active_item_id();
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let is_non_silenced_firearm = matches!(
            spec.kind,
            crate::combat_gameplay::MafiaWeaponKind::Pistol
                | crate::combat_gameplay::MafiaWeaponKind::Smg
                | crate::combat_gameplay::MafiaWeaponKind::Shotgun
                | crate::combat_gameplay::MafiaWeaponKind::Rifle
        );
        if is_non_silenced_firearm {
            let now_ms = self.gameplay_tick.elapsed_ms as u32;
            self.gameplay_tick
                .native_ai
                .record_player_gunshot(pos, now_ms);
        }
    }

    // These are host-only reactions shared by projectiles and vehicle
    // blasts. The live actor pass, including traffic, has already run.
    pub(super) fn apply_host_explosion_reactions(
        &mut self,
        ev: crate::grenade_explosions::ExplosionEvent,
        player_pos: [f32; 3],
    ) -> bool {
        let now_ms = self.gameplay_tick.elapsed_ms as u32;
        self.gameplay_tick
            .native_ai
            .record_player_gunshot(ev.pos, now_ms);
        // Apply explosive blast damage to nearby armed police shooters.
        let police_hits: Vec<(u32, [f32; 3], i32)> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| s.health > 0 && pursuit::is_police_officer(s.id))
            .filter_map(|s| {
                let d = dist_xz_finite([ev.pos[0], ev.pos[2]], [s.pos[0], s.pos[2]])?;
                (d <= ev.radius).then(|| {
                    let dmg = (ev.power * (1.0 - (d / ev.radius.max(0.1)) * 0.5))
                        .round()
                        .max(1.0) as i32;
                    (s.id, s.pos, s.health.saturating_sub(dmg))
                })
            })
            .collect();
        for (pid, ppos, new_hp) in police_hits {
            if new_hp <= 0 {
                self.gameplay_tick.hostile_ai.remove_shooter(pid);
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
            } else {
                self.gameplay_tick
                    .hostile_ai
                    .update_shooter_pos(pid, ppos, new_hp);
            }
        }
        if !ev.is_fire && self.gameplay_tick.campaign_chapter.active {
            let kills = self
                .gameplay_tick
                .campaign_chapter
                .apply_explosion_damage(ev.pos, ev.radius, ev.power);
            if kills > 0 {
                self.gameplay_tick.combat.enemies_defeated = self
                    .gameplay_tick
                    .combat
                    .enemies_defeated
                    .saturating_add(kills as u32);
            }
        }
        if self.gameplay_tick.mise14_parnik.active
            && matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            if let Some(d) = dist_xz_finite(
                [ev.pos[0], ev.pos[2]],
                self.gameplay_tick.mise14_parnik.councilman_xz,
            ) {
                if d <= ev.radius {
                    self.gameplay_tick.mise14_parnik.phase =
                        crate::campaign_missions::ParnikPhase::EscapeToBoat;
                    self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                        [player_pos[0], player_pos[2]],
                        self.gameplay_tick.mise14_parnik.boat_xz,
                    )
                    .unwrap_or(0.0);
                    self.gameplay_tick.mise14_parnik.toast = Some((
                        "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                        3200,
                    ));
                    self.gameplay_tick.combat.enemies_defeated =
                        self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
                }
            }
        }
        self.gameplay_tick.crash_shake_ms = self.gameplay_tick.crash_shake_ms.max(280);
        self.gameplay_tick.crash_shake_intensity =
            self.gameplay_tick.crash_shake_intensity.max(0.65);
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        city_tick::apply_ambient_impact(self, &mut city_state, ev.pos, ev.radius.max(2.5), 12.0);
        city_state.trigger_pedestrian_panic(ev.pos, (ev.radius * 2.5).max(35.0));
        self.gameplay_tick.city_tick = city_state;
        dist_xz_finite([player_pos[0], player_pos[2]], [ev.pos[0], ev.pos[2]])
            .is_some_and(|d| d <= 60.0)
    }

    /// Sync a hit to the standalone shooter and advance the councilman
    /// objective on a lethal hit. Gunshots have already tested cover.
    /// Punches and melee swings still need the static visibility check.
    pub(super) fn reconcile_standalone_hostile_hit(
        &mut self,
        player_pos: [f32; 3],
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<()> {
        let hit_id = out.hit_target_id?;
        if !(HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&hit_id) {
            return None;
        }
        let shooter_id = hit_id - HOSTILE_AI_TARGET_ID_BASE;
        let shooter = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == shooter_id)
            .copied()?;

        // A firearm already tested the exact muzzle-to-torso segment.
        // Melee hits (even under 2.5 m) ALWAYS enforce static LOS to prevent wall-clip punching.
        let visible = out.shot_fired
            || self.has_static_line_of_sight(player_pos, [shooter.pos[0], shooter.pos[2]]);
        if !visible {
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == hit_id)
            {
                t.health = shooter.health;
            }
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_sub(1);
            if out.enemy_defeated {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }
            out.hit_target_id = None;
            return None;
        }

        let new_hp = self
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == hit_id)
            .map(|t| t.health)?;

        if new_hp <= 0 {
            self.gameplay_tick.hostile_ai.remove_shooter(shooter_id);
            if shooter_id == PARNIK_GUARD_HOSTILE_ID
                && self.gameplay_tick.mise14_parnik.active
                && matches!(
                    self.gameplay_tick.mise14_parnik.phase,
                    crate::campaign_missions::ParnikPhase::FindCouncilman
                        | crate::campaign_missions::ParnikPhase::EliminateCouncilman
                )
            {
                self.gameplay_tick.mise14_parnik.phase =
                    crate::campaign_missions::ParnikPhase::EscapeToBoat;
                self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                    [player_pos[0], player_pos[2]],
                    self.gameplay_tick.mise14_parnik.boat_xz,
                )
                .unwrap_or(0.0);
                self.gameplay_tick.mise14_parnik.toast = Some((
                    "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                    3200,
                ));
            }
        } else {
            self.gameplay_tick
                .hostile_ai
                .update_shooter_pos(shooter_id, shooter.pos, new_hp);
        }

        Some(())
    }

    /// Sync every target struck by `shot.pellet_target_hits` (including secondary
    /// multi-target shotgun pellet hits) back to `hostile_ai`, `campaign_chapter`,
    /// and pedestrian combat reactions without double-applying primary chapter damage.
    pub(super) fn reconcile_gunshot_pellet_targets(
        &mut self,
        player_pos: [f32; 3],
        shot: &destruction::PlayerGunshot,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) {
        let primary_chapter_idx = shot.chapter.map(|(idx, _, _)| idx);
        for &(tid, _, _) in &shot.pellet_target_hits {
            let new_hp = self
                .gameplay_tick
                .combat_targets
                .iter()
                .find(|t| t.id == tid)
                .map(|t| t.health);
            let Some(new_hp) = new_hp else {
                continue;
            };
            if (HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&tid) {
                let shooter_id = tid - HOSTILE_AI_TARGET_ID_BASE;
                let Some(shooter) = self
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .find(|s| s.id == shooter_id)
                    .copied()
                else {
                    continue;
                };
                if new_hp <= 0 {
                    self.gameplay_tick.hostile_ai.remove_shooter(shooter_id);
                    if shooter_id == PARNIK_GUARD_HOSTILE_ID
                        && self.gameplay_tick.mise14_parnik.active
                        && matches!(
                            self.gameplay_tick.mise14_parnik.phase,
                            crate::campaign_missions::ParnikPhase::FindCouncilman
                                | crate::campaign_missions::ParnikPhase::EliminateCouncilman
                        )
                    {
                        self.gameplay_tick.mise14_parnik.phase =
                            crate::campaign_missions::ParnikPhase::EscapeToBoat;
                        self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                            [player_pos[0], player_pos[2]],
                            self.gameplay_tick.mise14_parnik.boat_xz,
                        )
                        .unwrap_or(0.0);
                        self.gameplay_tick.mise14_parnik.toast = Some((
                            "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                            3200,
                        ));
                    }
                } else {
                    self.gameplay_tick.hostile_ai.update_shooter_pos(
                        shooter_id,
                        shooter.pos,
                        new_hp,
                    );
                }
            } else if (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE).contains(&tid)
                && self.gameplay_tick.campaign_chapter.active
            {
                let enemy_idx = (tid - CHAPTER_ENEMY_TARGET_ID_BASE) as usize;
                if Some(enemy_idx) == primary_chapter_idx {
                    continue;
                }
                if let Some(enemy) = self
                    .gameplay_tick
                    .campaign_chapter
                    .enemies
                    .get_mut(enemy_idx)
                {
                    if enemy.alive {
                        enemy.hp = (new_hp.max(0)) as f32;
                        if new_hp <= 0 {
                            enemy.alive = false;
                        }
                    }
                }
            } else if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE).contains(&tid)
                && out.hit_target_id != Some(tid)
            {
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::trigger_pedestrian_combat_reaction(
                    self,
                    &mut city_state,
                    tid - PEDESTRIAN_TARGET_ID_BASE,
                    new_hp <= 0,
                );
                self.gameplay_tick.city_tick = city_state;
            }
        }
    }

    /// Reconcile a player weapon/melee/punch hit against `campaign_chapter`
    /// enemies using static-wall line-of-sight and authentic body-part damage.
    ///
    /// Gated so a single attack cannot hit both a pedestrian / standalone hostile
    /// and a chapter enemy, and restores mirrored target health + kill credits
    /// whenever `step_combat` / `step_unarmed_punch` hit an occluded chapter enemy.
    pub(super) fn reconcile_chapter_enemy_hit(
        &mut self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        weapon_slot: usize,
        base_damage: f32,
        range: f32,
        cone_rad: f32,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<[f32; 3]> {
        let aimed_enemy = self.aimed_chapter_enemy(player_pos, aim_yaw, cone_rad, range);
        self.apply_aimed_chapter_hit(player_pos, weapon_slot, base_damage, aimed_enemy, out)
    }

    pub(super) fn aimed_chapter_enemy(
        &self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        cone_rad: f32,
        range: f32,
    ) -> Option<(usize, [f32; 2], f32)> {
        self.gameplay_tick.campaign_chapter.find_aimed_enemy(
            player_pos,
            aim_yaw,
            cone_rad,
            range,
            |enemy_xz, _| {
                has_static_line_of_sight_in_collision(&self.collision, player_pos, enemy_xz)
            },
        )
    }

    /// Resolve a `CombatTarget`'s real 3D feet position `[x, y, z]`, preferring
    /// stored grounded Y coordinates in `combat_target_y`, then live `hostile_ai`
    /// shooter / pedestrian positions, then terrain raycast fallback.
    pub(in crate::mission_load_session) fn combat_target_feet_pos(
        &self,
        target: &crate::combat_gameplay::CombatTarget,
        fallback_y: f32,
    ) -> [f32; 3] {
        let [x, z] = target.pos_xz;
        let y = self
            .gameplay_tick
            .combat_target_y
            .get(&target.id)
            .copied()
            .filter(|v| v.is_finite())
            .or_else(|| {
                if (HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&target.id) {
                    let sid = target.id - HOSTILE_AI_TARGET_ID_BASE;
                    self.gameplay_tick
                        .hostile_ai
                        .shooters()
                        .iter()
                        .find(|s| s.id == sid)
                        .map(|s| s.pos[1])
                        .filter(|v| v.is_finite())
                } else if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE)
                    .contains(&target.id)
                {
                    let fid = target.id - PEDESTRIAN_TARGET_ID_BASE;
                    self.gameplay_tick
                        .city_tick
                        .pedestrians
                        .iter()
                        .find(|p| p.frame.0 == fid)
                        .map(|p| p.pos[1])
                        .filter(|v| v.is_finite())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| self.query_ground_height([x, finite_or_zero(fallback_y), z]));
        [x, y, z]
    }

    /// Commit exact 3D multi-pellet hits resolved by `plan_player_gunshot` directly
    /// onto `combat_targets`, applying real 3D `HitZone` multipliers for precision
    /// single-projectile weapons and proportional per-pellet damage for shotguns.
    pub(super) fn apply_planned_gunshot_target_hits(
        &mut self,
        shot: &destruction::PlayerGunshot,
        active_item_id: u16,
        base_damage: f32,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) {
        if shot.pellet_target_hits.is_empty() {
            return;
        }
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let base_dmg_i32 = if base_damage.is_finite() && base_damage > 0.0 {
            base_damage.round() as i32
        } else {
            spec.damage
        };
        let total_pellets = shot.total_pellets.max(1);
        let primary_id = shot
            .target_index
            .and_then(|idx| self.gameplay_tick.combat_targets.get(idx))
            .map(|t| t.id);

        let mut hit_id: Option<u32> = None;
        let mut any_defeated = false;
        let mut primary_defeated = false;

        for &(tid, pellets_hit, zone) in &shot.pellet_target_hits {
            let Some(target) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == tid && t.health > 0)
            else {
                continue;
            };
            let is_chapter = (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                .contains(&tid)
                && self.gameplay_tick.campaign_chapter.active;
            let dmg = if total_pellets > 1 {
                crate::combat_gameplay::pellet_damage_share(
                    base_dmg_i32,
                    pellets_hit,
                    total_pellets,
                )
            } else if is_chapter {
                // `apply_aimed_chapter_hit` applies authentic scaled damage & syncs lockstep HP.
                (base_dmg_i32 as f32 * zone.damage_multiplier()).round() as i32
            } else {
                (base_dmg_i32 as f32 * zone.damage_multiplier()).round() as i32
            };
            target.health = target.health.saturating_sub(dmg.max(1)).max(0);
            if hit_id.is_none() || Some(tid) == primary_id {
                hit_id = Some(tid);
            }
            if target.health == 0 {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
                any_defeated = true;
                if Some(tid) == primary_id || primary_id.is_none() {
                    primary_defeated = true;
                }
            }
        }

        if let Some(tid) = hit_id {
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_add(1);
            out.hit_target_id = Some(tid);
            if primary_defeated || any_defeated {
                out.enemy_defeated = true;
                self.gameplay_tick
                    .combat
                    .set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
            } else {
                self.gameplay_tick.combat.set_toast("ZÁSAH!", 1200);
            }
        }
    }

    pub(super) fn apply_aimed_chapter_hit(
        &mut self,
        player_pos: [f32; 3],
        weapon_slot: usize,
        base_damage: f32,
        aimed_enemy: Option<(usize, [f32; 2], f32)>,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<[f32; 3]> {
        if !self.gameplay_tick.campaign_chapter.active {
            return None;
        }
        let step_hit_chapter_idx = out.hit_target_id.and_then(|id| {
            (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                .contains(&id)
                .then(|| (id - CHAPTER_ENEMY_TARGET_ID_BASE) as usize)
        });
        // Gate chapter damage so a single shot/punch cannot hit both a
        // pedestrian / standalone hostile AND a campaign chapter enemy.
        if out.hit_target_id.is_some() && step_hit_chapter_idx.is_none() {
            return None;
        }

        if let Some((enemy_idx, enemy_xz, hit_dist)) = aimed_enemy {
            // If `step_combat` / `step_unarmed_punch` hit a different (e.g. occluded)
            // chapter enemy `prev_idx`, restore its mirrored target health and undo
            // any kill credit attributed to `prev_idx`.
            if let Some(prev_idx) = step_hit_chapter_idx {
                if prev_idx != enemy_idx {
                    let prev_target_id = CHAPTER_ENEMY_TARGET_ID_BASE + prev_idx as u32;
                    let orig_hp = self
                        .gameplay_tick
                        .campaign_chapter
                        .enemies_slice()
                        .get(prev_idx)
                        .map_or(0, |e| {
                            if e.alive {
                                e.hp.ceil().max(1.0) as i32
                            } else {
                                0
                            }
                        });
                    if let Some(t) = self
                        .gameplay_tick
                        .combat_targets
                        .iter_mut()
                        .find(|t| t.id == prev_target_id)
                    {
                        t.health = orig_hp;
                    }
                    if out.enemy_defeated {
                        self.gameplay_tick.combat.enemies_defeated =
                            self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                        out.enemy_defeated = false;
                    }
                }
            }

            let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + enemy_idx as u32;
            let gy = self
                .gameplay_tick
                .combat_target_y
                .get(&target_id)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or_else(|| {
                    self.query_ground_height([enemy_xz[0], player_pos[1], enemy_xz[1]])
                });
            // Derive hit body part from the actual 3D ray-vs-cylinder intersection height
            // (`last_shot_hit_zone`), falling back to 3D ray elevation for non-gunshot calls.
            let hit_part = if let Some(zone) = self.gameplay_tick.last_shot_hit_zone.take() {
                zone.to_body_part()
            } else {
                let aim_eye_y = 1.35
                    + if self.gameplay_tick.crouching {
                        CROUCH_CAMERA_Y_OFFSET_M
                    } else {
                        0.0
                    };
                let aim_pitch = finite_or_zero(self.gameplay_tick.camera_pitch)
                    .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
                let dir = crate::combat_gameplay::cam_dir_from_yaw_pitch(0.0, aim_pitch);
                let horiz = dir[2].abs().max(1e-4);
                let ray_y = player_pos[1] + aim_eye_y + dir[1] * (hit_dist / horiz);
                crate::combat_gameplay::classify_hit_zone_3d(
                    ray_y,
                    gy,
                    crate::combat_gameplay::DEFAULT_TARGET_HEIGHT_M,
                )
                .map_or(crate::combat_gameplay::HitBodyPart::Body, |z| {
                    z.to_body_part()
                })
            };
            let active_item_id = self.gameplay_tick.weapons.active_item_id();
            let (authentic_dmg, _knockdown) =
                if crate::combat_gameplay::weapon_spec_for_item_id(active_item_id).slot_index
                    == weapon_slot
                {
                    crate::combat_gameplay::compute_authentic_shot_damage_for_item(
                        active_item_id,
                        base_damage,
                        hit_part,
                        hit_dist,
                    )
                } else {
                    crate::combat_gameplay::compute_authentic_shot_damage(
                        weapon_slot,
                        base_damage,
                        hit_part,
                        hit_dist,
                    )
                };
            let kills = self
                .gameplay_tick
                .campaign_chapter
                .apply_player_attack_to_enemy(enemy_idx, player_pos, authentic_dmg);

            // Keep the mirrored CombatTarget health in lockstep.
            let remaining_hp = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .get(enemy_idx)
                .map_or(0, |e| {
                    if e.alive {
                        e.hp.ceil().max(1.0) as i32
                    } else {
                        0
                    }
                });
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == target_id)
            {
                t.health = remaining_hp;
            }

            if out.hit_target_id.is_none() {
                self.gameplay_tick.combat.hits_landed =
                    self.gameplay_tick.combat.hits_landed.saturating_add(1);
            }
            out.hit_target_id = Some(target_id);
            self.gameplay_tick.crosshair_hit_flash_ms = 220;

            let step_already_killed_same =
                step_hit_chapter_idx == Some(enemy_idx) && out.enemy_defeated;
            if kills > 0 {
                if !step_already_killed_same {
                    self.gameplay_tick.combat.enemies_defeated = self
                        .gameplay_tick
                        .combat
                        .enemies_defeated
                        .saturating_add(kills as u32);
                }
                out.enemy_defeated = true;
            } else if step_already_killed_same {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }

            Some([
                flush_pc24(enemy_xz[0]),
                flush_pc24(gy + 1.25),
                flush_pc24(enemy_xz[1]),
            ])
        } else if let Some(idx) = step_hit_chapter_idx {
            // `step_combat` / `step_unarmed_punch` hit a chapter enemy that was occluded
            // by a static wall: revert it.
            let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32;
            let orig_hp = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .get(idx)
                .map_or(0, |e| {
                    if e.alive {
                        e.hp.ceil().max(1.0) as i32
                    } else {
                        0
                    }
                });
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == target_id)
            {
                t.health = orig_hp;
            }
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_sub(1);
            if out.enemy_defeated {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }
            out.hit_target_id = None;
            None
        } else {
            None
        }
    }

    // A direct pedestrian hit must not refresh unrelated campaign or AI health.
    pub(in crate::mission_load_session) fn sync_pedestrian_combat_target(
        &mut self,
        index: usize,
    ) -> Option<&mut crate::combat_gameplay::CombatTarget> {
        let ped = self.gameplay_tick.city_tick.pedestrians.get(index)?;
        let pos_xz = [ped.pos[0], ped.pos[2]];
        let ped_y = ped.pos[1];
        if !pos_xz[0].is_finite() || !pos_xz[1].is_finite() {
            return None;
        }
        let id = PEDESTRIAN_TARGET_ID_BASE.saturating_add(ped.frame.0);
        if ped_y.is_finite() {
            self.gameplay_tick.combat_target_y.insert(id, ped_y);
        }
        let targets = &mut self.gameplay_tick.combat_targets;
        if let Some(slot) = targets.iter().position(|t| t.id == id) {
            targets[slot].pos_xz = pos_xz;
            return Some(&mut targets[slot]);
        }
        targets.push(crate::combat_gameplay::CombatTarget {
            id,
            pos_xz,
            radius_m: if self.traffic_generator.tick().all_visible() {
                PEDESTRIAN_TARGET_RADIUS_M
            } else {
                0.0
            },
            health: 100,
        });
        targets.last_mut()
    }

    /// Synchronize `combat_targets` with active city pedestrians, alive
    /// `campaign_chapter` and `hostile_ai` enemies while
    /// preserving per-target remaining `health` by `id`.
    pub(super) fn sync_combat_targets(&mut self) {
        for index in 0..self.gameplay_tick.city_tick.pedestrians.len() {
            let _ = self.sync_pedestrian_combat_target(index);
        }

        // Sync alive `campaign_chapter` enemies (`100..200`).
        let mut alive_chapter_ids: Vec<u32> = Vec::new();
        if self.gameplay_tick.campaign_chapter.active {
            for (idx, enemy) in self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .enumerate()
            {
                if !enemy.alive || !enemy.pos_xz[0].is_finite() || !enemy.pos_xz[1].is_finite() {
                    continue;
                }
                let id = CHAPTER_ENEMY_TARGET_ID_BASE.saturating_add(idx as u32);
                let hp = enemy.hp.ceil().max(1.0) as i32;
                alive_chapter_ids.push(id);
                if let Some(shooter) = self
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .find(|s| s.id == (idx + 1) as u32)
                {
                    if shooter.pos[1].is_finite() {
                        self.gameplay_tick
                            .combat_target_y
                            .insert(id, shooter.pos[1]);
                    }
                }
                if let Some(existing) = self
                    .gameplay_tick
                    .combat_targets
                    .iter_mut()
                    .find(|t| t.id == id)
                {
                    existing.pos_xz = enemy.pos_xz;
                    existing.health = hp;
                } else {
                    self.gameplay_tick
                        .combat_targets
                        .push(crate::combat_gameplay::CombatTarget {
                            id,
                            pos_xz: enemy.pos_xz,
                            radius_m: 1.0,
                            health: hp,
                        });
                }
            }
        }
        self.gameplay_tick.combat_targets.retain(|t| {
            !(CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE).contains(&t.id)
                || alive_chapter_ids.contains(&t.id)
        });

        // Sync alive standalone `hostile_ai` shooters (`200..1000`) not mirrored by `campaign_chapter`.
        let chapter_count = if self.gameplay_tick.campaign_chapter.active {
            self.gameplay_tick.campaign_chapter.enemy_count as u32
        } else {
            0
        };
        let mut alive_hostile_ids: Vec<u32> = Vec::new();
        for shooter in self.gameplay_tick.hostile_ai.shooters() {
            if shooter.health <= 0
                || !shooter.pos[0].is_finite()
                || !shooter.pos[2].is_finite()
                || (chapter_count > 0 && shooter.id >= 1 && shooter.id <= chapter_count)
            {
                continue;
            }
            let id = HOSTILE_AI_TARGET_ID_BASE.saturating_add(shooter.id);
            if id >= HOSTILE_AI_TARGET_ID_END {
                continue;
            }
            let pos_xz = [shooter.pos[0], shooter.pos[2]];
            alive_hostile_ids.push(id);
            if shooter.pos[1].is_finite() {
                self.gameplay_tick
                    .combat_target_y
                    .insert(id, shooter.pos[1]);
            }
            if let Some(existing) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == id)
            {
                existing.pos_xz = pos_xz;
                existing.health = shooter.health;
            } else {
                self.gameplay_tick
                    .combat_targets
                    .push(crate::combat_gameplay::CombatTarget {
                        id,
                        pos_xz,
                        radius_m: 1.0,
                        health: shooter.health,
                    });
            }
        }
        self.gameplay_tick.combat_targets.retain(|t| {
            !(HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&t.id)
                || alive_hostile_ids.contains(&t.id)
        });
    }

    pub(super) fn spawn_dropped_weapon(
        &mut self,
        primary_sector: Option<FrameKey>,
        pos: [f32; 3],
        weapon_slot: usize,
        weapon_item_id: Option<u16>,
        ammo: u16,
    ) {
        // Enforce fixed cap (16) by cleanly releasing the oldest pickup first.
        while self.gameplay_tick.dropped_weapons.len() >= MAX_DROPPED_WEAPONS {
            let oldest = self.gameplay_tick.dropped_weapons.remove(0);
            if let Some(wf) = oldest.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let _ = self.arena.link_frame(wf, None, 0);
                    if self
                        .arena
                        .state(wf)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(ModelKey(wf));
                    }
                    let _ = self.arena.release(wf);
                }
            }
        }

        if !self.gameplay_tick.weapon_visual.items_loaded {
            self.gameplay_tick.weapon_visual.items_loaded = true;
            if let Ok(Some(bytes)) = self.installation.read_optional("tables/predmety.def") {
                self.gameplay_tick.weapon_visual.items = weapon_models::parse_predmety_def(&bytes);
            }
        }

        let ground_y = self.query_ground_height(pos);
        let drop_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];

        let candidates = weapon_models::resolve_weapon_model_candidates(
            &self.gameplay_tick.weapon_visual.items,
            weapon_slot,
        );
        let mut model_frame: Option<FrameKey> = None;
        for candidate in &candidates {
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
                    // NEVER call `scene_add_frame` — linking to `primary_sector` keeps refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(
                        root,
                        [drop_pos[0], flush_pc24(drop_pos[1] + 0.18), drop_pos[2]],
                    );
                    let _ = self.arena.set_frame_direction(root, [0.0, 0.0, 1.0], 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    model_frame = Some(root);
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

        self.gameplay_tick
            .dropped_weapons
            .push(DroppedWeaponPickup {
                pos: drop_pos,
                weapon_slot,
                weapon_item_id,
                ammo,
                model_frame,
                phase: 0.0,
            });
    }

    pub(super) fn collect_dropped_weapon_at_index(&mut self, idx: usize) {
        if idx >= self.gameplay_tick.dropped_weapons.len() {
            return;
        }
        let pickup = self.gameplay_tick.dropped_weapons.remove(idx);
        if let Some(wf) = pickup.model_frame {
            if self.arena.frame(wf).is_ok() {
                let _ = self.arena.link_frame(wf, None, 0);
                if self
                    .arena
                    .state(wf)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(ModelKey(wf));
                }
                let _ = self.arena.release(wf);
            }
        }
        if let Some(item_id) = pickup.weapon_item_id {
            self.gameplay_tick.weapons.unlocked_weapons_mask |=
                crate::combat_gameplay::weapon_unlock_bit(item_id);
        }
        let slot_idx = pickup
            .weapon_slot
            .min(self.gameplay_tick.weapons.slots.len() - 1);
        let slot = &mut self.gameplay_tick.weapons.slots[slot_idx];
        let label = pickup
            .weapon_item_id
            .and_then(crate::combat_gameplay::mafia_weapon_spec)
            .map_or(slot.label, |spec| spec.hud_label);
        if slot.is_throwable {
            slot.loaded = slot.loaded.saturating_add(pickup.ammo);
        } else if !crate::combat_gameplay::is_melee_slot(slot_idx) {
            slot.reserve = slot.reserve.saturating_add(pickup.ammo);
        }
        self.gameplay_tick
            .combat
            .set_toast(format!("SEBRÁNA ZBRAŇ: {label} (+{})", pickup.ammo), 2000);
    }

    pub(super) fn find_nearest_dropped_weapon(
        &self,
        player_pos: [f32; 3],
        max_dist_m: f32,
    ) -> Option<usize> {
        // Host drops carry a shortcut and an amount, not an inventory item.
        // Keep them in the world when only real player items can be collected.
        if !self.uses_host_weapons() {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for (idx, pickup) in self.gameplay_tick.dropped_weapons.iter().enumerate() {
            if let Some(d) = dist_xz_finite(
                [player_pos[0], player_pos[2]],
                [pickup.pos[0], pickup.pos[2]],
            ) {
                if d <= max_dist_m && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((idx, d));
                }
            }
        }
        best.map(|(idx, _)| idx)
    }

    pub(super) fn collect_nearest_dropped_weapon(
        &mut self,
        player_pos: [f32; 3],
        max_dist_m: f32,
    ) -> bool {
        if let Some(idx) = self.find_nearest_dropped_weapon(player_pos, max_dist_m) {
            self.collect_dropped_weapon_at_index(idx);
            true
        } else {
            false
        }
    }

    pub(super) fn tick_dropped_weapons(&mut self, player_pos: [f32; 3], dt_sec: f32) {
        let on_foot = self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
            && self.uses_host_weapons();
        let mut auto_collect_idx: Option<usize> = None;

        for (idx, pickup) in self.gameplay_tick.dropped_weapons.iter_mut().enumerate() {
            pickup.phase = wrap_angle(pickup.phase + dt_sec * 1.8);
            if let Some(wf) = pickup.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let bob_y = flush_pc24(pickup.pos[1] + 0.18 + 0.05 * pickup.phase.sin());
                    let _ = self
                        .arena
                        .set_frame_position(wf, [pickup.pos[0], bob_y, pickup.pos[2]]);
                    let _ =
                        self.arena
                            .set_frame_direction(wf, direction_from_yaw(pickup.phase), 0.0);
                    let _ = self.arena.update_frame(wf);
                }
            }
            if on_foot && auto_collect_idx.is_none() {
                if let Some(d) = dist_xz_finite(
                    [player_pos[0], player_pos[2]],
                    [pickup.pos[0], pickup.pos[2]],
                ) {
                    if d <= DROPPED_WEAPON_AUTO_PICKUP_DIST_M {
                        auto_collect_idx = Some(idx);
                    }
                }
            }
        }

        if let Some(idx) = auto_collect_idx {
            self.collect_dropped_weapon_at_index(idx);
        }
    }

    pub(super) fn release_dropped_weapons(&mut self) {
        for pickup in self.gameplay_tick.dropped_weapons.drain(..) {
            if let Some(wf) = pickup.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let _ = self.arena.link_frame(wf, None, 0);
                    if self
                        .arena
                        .state(wf)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(ModelKey(wf));
                    }
                    let _ = self.arena.release(wf);
                }
            }
        }
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn claim_scene_hostile_actor(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Option<(ActorReferenceId, SavedFrameState, ([f32; 3], [f32; 3]))> {
        let mut best: Option<(u8, ActorReferenceId, FrameKey)> = None;

        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if player_actor == Some(actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(st.vtable, ActorVtable::Human | ActorVtable::Entity)
                        || st.actor_type() == ACTOR_PLAYER
                        || st.get_dead()
                        || self.reserved_for_mission_actor(actor)
                    {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    if player_frame == Some(frame)
                        || self
                            .gameplay_tick
                            .city_tick
                            .pedestrians
                            .iter()
                            .any(|p| p.frame == frame)
                        || self
                            .gameplay_tick
                            .city_tick
                            .mission_humans
                            .iter()
                            .any(|h| h.frame == frame && h.is_player)
                        || self
                            .gameplay_tick
                            .hostile_visuals
                            .iter()
                            .any(|h| h.frame == frame)
                    {
                        continue;
                    }
                    let is_model = self
                        .arena
                        .state(frame)
                        .is_ok_and(|s| s.kind == FrameKind::Model)
                        && self.arena.model(ModelKey(frame)).is_ok();
                    let name = actor_frame_name(&self.arena, frame);
                    let keyword_match = HOSTILE_ACTOR_NAME_KEYWORDS
                        .iter()
                        .any(|kw| bytes_contain_ascii_ci(name, kw));
                    let prio: u8 = match (keyword_match, is_model) {
                        (true, true) => 0,
                        (false, true) => 1,
                        (true, false) => 2,
                        (false, false) => 3,
                    };
                    if best.is_none_or(|(bp, ..)| prio < bp) {
                        best = Some((prio, actor, frame));
                        if prio == 0 {
                            break;
                        }
                    }
                }
            }
        }

        let (_, actor, frame) = best?;
        let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
        let orig_parent = self.arena.links(frame).ok().and_then(|l| l.parent);
        let orig_pos = self
            .arena
            .graph
            .frame_local_position(frame)
            .ok()
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .map(flush_vec3)
            .unwrap_or([0.0, 0.0, 0.0]);
        let orig_dir = self
            .arena
            .frame_world_direction(frame)
            .map(sanitize_direction)
            .unwrap_or([0.0, 0.0, 1.0]);

        if orig_parent.is_none() {
            if let Some(primary) = primary_sector {
                let _ = self.arena.link_frame(frame, Some(primary), 0);
            }
        }
        let _ = self.arena.set_frame_on(frame, 1);

        Some((
            actor,
            SavedFrameState {
                frame,
                orig_on,
                orig_parent,
            },
            (orig_pos, orig_dir),
        ))
    }

    pub(super) fn spawn_owned_hostile_model(
        &mut self,
        hostile_id: u32,
        primary_sector: Option<FrameKey>,
        pos: [f32; 3],
    ) -> Option<ModelKey> {
        let candidates = if pursuit::is_police_officer(hostile_id) {
            POLICE_HOSTILE_MODEL_CANDIDATES
        } else {
            HOSTILE_MODEL_CANDIDATES
        };
        for &candidate in candidates {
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
                    // NEVER call `scene_add_frame` — linking to `primary_sector` keeps refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(root, pos);
                    let _ = self.arena.set_frame_direction(root, [0.0, 0.0, 1.0], 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    return Some(model);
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
        None
    }

    pub(super) fn apply_hostile_blended_animation(
        &mut self,
        binding_idx: usize,
        key: HumanAnimKey,
        dt_ms: u32,
        instant: bool,
    ) -> Result<(), String> {
        let Some((actor, frame)) = self
            .gameplay_tick
            .hostile_visuals
            .get(binding_idx)
            .map(|b| (b.actor, b.frame))
        else {
            return Ok(());
        };
        if self.script_controls_animation(frame)
            || self
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&self.arena, frame)
        {
            self.gameplay_tick.hostile_visuals[binding_idx].blender = HumanAnimBlender::new();
            return Ok(());
        }
        if !self
            .arena
            .state(frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            return Ok(());
        }
        let model = ModelKey(frame);
        let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return Ok(());
        };
        let death_override = if key.loco == HumanLocomotionKind::Death {
            self.gameplay_tick
                .hostile_visuals
                .get(binding_idx)
                .and_then(|b| b.death_anim_code)
                .and_then(|code| self.resolve_player_anim_code(code))
        } else {
            None
        };
        let Some((key, set_key)) = death_override
            .map(|set| (key, set))
            .or_else(|| {
                self.gameplay_human_clip(actor, frame, key)
                    .ok()
                    .flatten()
                    .map(|set| (key, set))
            })
            .or_else(|| {
                self.running_human_clip(
                    model,
                    &self.gameplay_tick.hostile_visuals[binding_idx].blender,
                )
            })
        else {
            return Ok(());
        };

        for child in model_frames {
            if let Ok(state) = self.arena.state(child) {
                let bits = state.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                if bits != 0
                    && !self
                        .gameplay_tick
                        .saved_hostile_callback_flags
                        .iter()
                        .any(|&(f, _)| f == child)
                    && self.arena.graph.change_flags(child, bits, 0).is_ok()
                {
                    self.gameplay_tick
                        .saved_hostile_callback_flags
                        .push((child, bits));
                }
            }
        }

        let Some(binding) = self.gameplay_tick.hostile_visuals.get_mut(binding_idx) else {
            return Ok(());
        };
        let trans_cmd = binding.blender.request_transition(key, set_key, instant);
        if let Some(stop_slot) = trans_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        if let Some((slot, set, weight, op)) = trans_cmd.bind_slot {
            let _ = self
                .arena
                .set_model_animation_set_host(model, Some(set), slot, weight, op);
        }

        let adv_cmd = binding.blender.advance_blend(dt_ms);
        if let Some(stop_slot) = adv_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        for (slot, weight) in adv_cmd.set_blends {
            if binding.blender.slot_sets[slot as usize].is_some() {
                let _ = self
                    .arena
                    .set_original_model_animation_blend(model, slot, weight);
            }
        }

        let _ = self
            .arena
            .tick_blended_model_animation(model, dt_ms.max(1) as i32);
        Ok(())
    }

    pub(super) fn sync_and_tick_hostile_visuals(
        &mut self,
        primary_sector: Option<FrameKey>,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        player_pos: [f32; 3],
        dt_ms: u32,
    ) -> Result<(), String> {
        #[derive(Clone, Copy)]
        struct HostileSyncSnapshot {
            id: u32,
            pos: [f32; 3],
            health: i32,
            alerted: bool,
            shots_fired: u32,
            crouching: bool,
            weapon_damage: u8,
            max_mag_ammo: u8,
        }

        // Snapshot current hostile combatants so we can bind/update without borrow conflicts.
        let shooters: Vec<HostileSyncSnapshot> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|c| c.health > 0)
            .map(|c| HostileSyncSnapshot {
                id: c.id,
                pos: c.pos,
                health: c.health,
                alerted: c.alerted,
                shots_fired: c.shots_fired,
                crouching: c.crouching,
                weapon_damage: c.weapon_damage,
                max_mag_ammo: c.max_mag_ammo,
            })
            .collect();

        // Lazily bind any newly registered hostile combatant (capped at MAX_HOSTILE_SHOOTERS = 16).
        for &HostileSyncSnapshot {
            id,
            pos,
            health,
            shots_fired,
            crouching,
            weapon_damage,
            max_mag_ammo,
            ..
        } in &shooters
        {
            if self
                .gameplay_tick
                .hostile_visuals
                .iter()
                .any(|b| b.hostile_id == id)
            {
                continue;
            }
            if self.gameplay_tick.hostile_visuals.len() >= MAX_HOSTILE_SHOOTERS {
                break;
            }
            let ground_y = self.query_ground_height(pos);
            let world_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];

            let is_police_officer = pursuit::is_police_officer(id);
            if let Some((actor, saved_frame, saved_orig_pos_dir)) = (!is_police_officer)
                .then(|| self.claim_scene_hostile_actor(player_actor, player_frame, primary_sector))
                .flatten()
            {
                let weapon_item_id = self.resolve_hostile_equipped_weapon_id(
                    id,
                    Some(actor),
                    weapon_damage,
                    max_mag_ammo,
                );
                let frame = saved_frame.frame;
                let local_pos = self.world_pos_to_frame_local(frame, world_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                let _ = self.arena.update_frame(frame);
                self.gameplay_tick
                    .hostile_visuals
                    .push(HostileVisualBinding {
                        hostile_id: id,
                        actor: Some(actor),
                        frame,
                        owned_model: None,
                        blender: HumanAnimBlender::new(),
                        saved_frame: Some(saved_frame),
                        saved_orig_pos_dir: Some(saved_orig_pos_dir),
                        hit_anim_ms: 0,
                        fire_anim_ms: 0,
                        defeated: false,
                        last_health: health,
                        last_shots_fired: shots_fired,
                        last_pos: world_pos,
                        weapon_drop_spawned: false,
                        weapon_item_id: Some(weapon_item_id),
                        death_anim_code: None,
                        last_hit_zone: crate::combat_gameplay::HitZone::Body,
                        last_hit_from_front: true,
                        last_crouching: crouching,
                    });
            } else if let Some(model) =
                self.spawn_owned_hostile_model(id, primary_sector, world_pos)
            {
                let weapon_item_id =
                    self.resolve_hostile_equipped_weapon_id(id, None, weapon_damage, max_mag_ammo);
                self.gameplay_tick
                    .hostile_visuals
                    .push(HostileVisualBinding {
                        hostile_id: id,
                        actor: None,
                        frame: model.root(),
                        owned_model: Some(model),
                        blender: HumanAnimBlender::new(),
                        saved_frame: None,
                        saved_orig_pos_dir: None,
                        hit_anim_ms: 0,
                        fire_anim_ms: 0,
                        defeated: false,
                        last_health: health,
                        last_shots_fired: shots_fired,
                        last_pos: world_pos,
                        weapon_drop_spawned: false,
                        weapon_item_id: Some(weapon_item_id),
                        death_anim_code: None,
                        last_hit_zone: crate::combat_gameplay::HitZone::Body,
                        last_hit_from_front: true,
                        last_crouching: crouching,
                    });
            }
        }

        // Sync transforms, combat reaction timers, dropped weapon spawns, and 2-channel animations.
        let mut drops_to_spawn: Vec<([f32; 3], usize, Option<u16>, u16)> = Vec::new();
        let last_shot_zone = self
            .gameplay_tick
            .last_shot_hit_zone
            .unwrap_or(crate::combat_gameplay::HitZone::Body);
        let binding_len = self.gameplay_tick.hostile_visuals.len();
        for idx in 0..binding_len {
            let (hostile_id, frame, was_defeated) = {
                let b = &self.gameplay_tick.hostile_visuals[idx];
                (b.hostile_id, b.frame, b.defeated)
            };
            if self.arena.frame(frame).is_err() {
                continue;
            }
            let frame_dir = self
                .arena
                .frame_world_direction(frame)
                .unwrap_or([0.0, 0.0, 1.0]);

            if let Some(&HostileSyncSnapshot {
                pos,
                health,
                alerted,
                shots_fired,
                crouching,
                ..
            }) = shooters.iter().find(|s| s.id == hostile_id)
            {
                let ground_y = self.query_ground_height(pos);
                let world_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
                let to_player_x = player_pos[0] - world_pos[0];
                let to_player_z = player_pos[2] - world_pos[2];
                let hit_from_front = frame_dir[0] * to_player_x + frame_dir[2] * to_player_z >= 0.0;
                let (anim_key, instant, run_direction) = {
                    let b = &mut self.gameplay_tick.hostile_visuals[idx];
                    if was_defeated {
                        b.weapon_drop_spawned = false;
                        b.death_anim_code = None;
                        b.last_shots_fired = shots_fired;
                        b.last_health = health;
                        b.hit_anim_ms = 0;
                        b.fire_anim_ms = 0;
                    }
                    b.defeated = false;
                    b.last_crouching = crouching;
                    b.hit_anim_ms = b.hit_anim_ms.saturating_sub(dt_ms);
                    b.fire_anim_ms = b.fire_anim_ms.saturating_sub(dt_ms);
                    if shots_fired > b.last_shots_fired {
                        b.fire_anim_ms = HOSTILE_FIRE_ANIM_DURATION_MS;
                        b.last_shots_fired = shots_fired;
                    } else if shots_fired < b.last_shots_fired {
                        b.last_shots_fired = shots_fired;
                    }
                    if health < b.last_health {
                        b.hit_anim_ms = HOSTILE_HIT_ANIM_DURATION_MS;
                        b.last_hit_zone = last_shot_zone;
                        b.last_hit_from_front = hit_from_front;
                    }
                    b.last_health = health;
                    let motion = [
                        world_pos[0] - b.last_pos[0],
                        0.0,
                        world_pos[2] - b.last_pos[2],
                    ];
                    let run_direction = (pursuit::is_patrol_officer(hostile_id)
                        && motion[0].hypot(motion[2]) > 0.001
                        && b.fire_anim_ms == 0)
                        .then_some(motion);
                    b.last_pos = world_pos;

                    let key = if b.hit_anim_ms > 0 {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::HitReaction,
                            crouching,
                        )
                    } else if b.fire_anim_ms > 0 {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::Firing,
                            crouching,
                        )
                    } else if run_direction.is_some() {
                        HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Run)
                    } else if pursuit::is_patrol_officer(hostile_id) && !alerted {
                        HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle)
                    } else if alerted {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::AlertAim,
                            crouching,
                        )
                    } else {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::Idle,
                            crouching,
                        )
                    };
                    (key, was_defeated, run_direction)
                };

                if was_defeated {
                    let _ = self.arena.set_frame_on(frame, 1);
                }
                let local_pos = self.world_pos_to_frame_local(frame, world_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                if alerted || pursuit::is_patrol_officer(hostile_id) {
                    let dir = sanitize_direction(run_direction.unwrap_or([
                        player_pos[0] - world_pos[0],
                        0.0,
                        player_pos[2] - world_pos[2],
                    ]));
                    let _ = self.arena.set_frame_direction(frame, dir, 0.0);
                }
                let _ = self.arena.update_frame(frame);
                self.apply_hostile_blended_animation(idx, anim_key, dt_ms, instant)?;
            } else {
                // Hostile has been defeated: select authentic directional Death clip via
                // `death_anim_id_for_hit` and drop the hostile's actual equipped `weapon_item_id`.
                let just_defeated = {
                    let b = &mut self.gameplay_tick.hostile_visuals[idx];
                    b.defeated = true;
                    b.fire_anim_ms = 0;
                    b.hit_anim_ms = 0;
                    if !was_defeated || b.death_anim_code.is_none() {
                        let to_player_x = player_pos[0] - b.last_pos[0];
                        let to_player_z = player_pos[2] - b.last_pos[2];
                        let from_front =
                            frame_dir[0] * to_player_x + frame_dir[2] * to_player_z >= 0.0;
                        b.last_hit_zone = last_shot_zone;
                        b.last_hit_from_front = from_front;
                        b.death_anim_code = Some(crate::human_anim_blender::death_anim_id_for_hit(
                            b.last_hit_zone,
                            b.last_crouching,
                            b.last_hit_from_front,
                        ));
                    }
                    if !b.weapon_drop_spawned {
                        b.weapon_drop_spawned = true;
                        let item_id = b
                            .weapon_item_id
                            .unwrap_or(crate::combat_gameplay::GAMEITEM_COLT_1911);
                        let spec = crate::combat_gameplay::weapon_spec_for_item_id(item_id);
                        let drop_slot = spec.slot_index;
                        let drop_ammo: u16 = match spec.kind {
                            crate::combat_gameplay::MafiaWeaponKind::Pistol => {
                                (spec.mag_size.max(7) * 2).min(u32::from(u16::MAX)) as u16
                            }
                            crate::combat_gameplay::MafiaWeaponKind::Smg => {
                                spec.mag_size.clamp(20, 30) as u16
                            }
                            crate::combat_gameplay::MafiaWeaponKind::Shotgun
                            | crate::combat_gameplay::MafiaWeaponKind::Rifle => {
                                spec.mag_size.max(5).min(u32::from(u16::MAX)) as u16
                            }
                            _ => 1,
                        };
                        drops_to_spawn.push((b.last_pos, drop_slot, Some(item_id), drop_ammo));
                    }
                    !was_defeated
                };
                let death_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Death);
                self.apply_hostile_blended_animation(idx, death_key, dt_ms, just_defeated)?;
            }
        }

        for (drop_pos, slot, weapon_item_id, ammo) in drops_to_spawn {
            self.spawn_dropped_weapon(primary_sector, drop_pos, slot, weapon_item_id, ammo);
        }
        Ok(())
    }

    pub(super) fn release_hostile_visuals(&mut self) {
        let bindings = std::mem::take(&mut self.gameplay_tick.hostile_visuals);

        // 1. Stop & unbind BOTH animation slots (0 and 1) on every hostile model FIRST.
        for binding in &bindings {
            if self
                .arena
                .state(binding.frame)
                .is_ok_and(|st| st.kind == FrameKind::Model)
                && self.arena.model(ModelKey(binding.frame)).is_ok()
            {
                let model = ModelKey(binding.frame);
                for slot in [0u32, 1u32] {
                    let _ = self.arena.stop_original_model_animation(model, slot);
                    let _ = self
                        .arena
                        .set_model_animation_set_host(model, None, slot, 0.0, 0);
                }
            }
        }

        // 2. Restore masked `0x1200 | 0x800` callback bits BEFORE closing/releasing models.
        for (child, bits) in self.gameplay_tick.saved_hostile_callback_flags.drain(..) {
            if self.arena.frame(child).is_ok() {
                let _ = self.arena.graph.change_flags(child, 0, bits);
            }
        }

        // 3. Unlink+close+release owned `.4ds` models or restore Tier-A reused scene frames.
        for binding in bindings {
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
                    let current_parent = self.arena.links(saved.frame).ok().and_then(|l| l.parent);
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
        }
    }

    /// Synchronizes a Yellow Pete's Gunshop (`F7`) purchase into the live VM actor's
    /// [`crate::inventory_system::InventorySystem`] and re-projects the HUD inventory
    /// when a VM-owned chapter controls the player's inventory.
    pub fn sync_gunshop_purchase_to_inventory(&mut self, item_id: u16) -> Result<(), String> {
        let Some(player) = self.gameplay_tick.weapon_visual.inventory_owner else {
            return Ok(());
        };
        if self.game_inline.get_player() != Some(player) {
            return Ok(());
        }
        let Ok(catalog) = self.definition_tables.weapon_catalog() else {
            return Ok(());
        };
        let defs = catalog.inventory_defs();
        let Some(def) = defs.get(usize::from(item_id)) else {
            return Ok(());
        };
        let spec = crate::combat_gameplay::mafia_weapon_spec(item_id);
        let (loaded, spare) = match spec.map(|s| s.kind) {
            Some(
                crate::combat_gameplay::MafiaWeaponKind::Melee
                | crate::combat_gameplay::MafiaWeaponKind::Thrown,
            ) => (0i32, 0i32),
            _ => (
                if def.ammo_max > 0 {
                    def.ammo_max as i32
                } else {
                    spec.map_or(0, |s| s.mag_size as i32)
                },
                if def.spare_max > 0 {
                    def.spare_max as i32
                } else {
                    spec.map_or(0, |s| s.max_reserve as i32)
                },
            ),
        };
        let Some(loader) = self.loader.as_mut() else {
            return Ok(());
        };
        let Ok(human) = loader.content.actors.world.human_mut(player) else {
            return Ok(());
        };
        let (inventory, drops) = human.inventory_mut().script_slots_and_drops();
        let mut item = crate::inventory_system::GameItem::new(item_id, loaded, spare);
        inventory.insert_new(&mut item, Some(drops), defs);
        inventory.select_by_id(u32::from(item_id), Some(drops), defs);
        if inventory.right_hand().id == item_id && loaded > 0 {
            let hand = inventory.right_hand_mut();
            hand.ammo_loaded = hand.ammo_loaded.max(loaded);
            hand.ammo_spare = hand.ammo_spare.max(spare);
        }
        self.project_player_inventory()?;
        let _ = self.refresh_gun_shop_weapon_model(player);
        Ok(())
    }

    /// Resolve a hostile combatant's actual equipped retail `GAMEITEM_*` weapon ID
    /// (from its live `ActorWorld` human hand item when borrowed, or its weapon profile).
    pub(super) fn resolve_hostile_equipped_weapon_id(
        &self,
        hostile_id: u32,
        actor: Option<ActorReferenceId>,
        weapon_damage: u8,
        max_mag_ammo: u8,
    ) -> u16 {
        if let (Some(actor), Some(loader)) = (actor, self.loader.as_ref()) {
            if let Ok(human) = loader.content.actors.world.human(actor) {
                let hand_id = human.inventory().right_hand().id;
                if hand_id != 0 && crate::combat_gameplay::mafia_weapon_spec(hand_id).is_some() {
                    return hand_id;
                }
            }
        }
        if pursuit::is_police_officer(hostile_id) {
            return if hostile_id == crate::police_pursuit::POLICE_HOSTILE_ID_BASE + 1 {
                crate::combat_gameplay::GAMEITEM_PUMP_SHOTGUN
            } else {
                crate::combat_gameplay::GAMEITEM_COLT_DETECTIVE
            };
        }
        if max_mag_ammo >= 20 {
            crate::combat_gameplay::GAMEITEM_THOMPSON_1928
        } else if weapon_damage >= 20 {
            crate::combat_gameplay::GAMEITEM_PUMP_SHOTGUN
        } else {
            crate::combat_gameplay::GAMEITEM_COLT_1911
        }
    }
}
