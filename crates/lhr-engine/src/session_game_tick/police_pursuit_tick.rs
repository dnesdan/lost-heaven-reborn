//! Police roadblock spawning and police officer/roadblock teardown.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    // ========================================================================
    // Milestone 43: Tier 3 Police Roadblock Spawning & Zero-Leak Teardown
    // ========================================================================

    /// Host Tier 3 roadblock. Prefer a clear stretch of road 45..80 m ahead.
    /// Link each dedicated cruiser directly under the primary sector.
    pub(super) fn spawn_police_roadblock(
        &mut self,
        primary_sector: Option<FrameKey>,
        player_pos: [f32; 3],
    ) {
        // Escalation can occur with a live arrest crew. A restored save can
        // also have wounded officers on foot but no owned cruiser models.
        self.release_roadblock_models();

        let Some((mut center, yaw)) = self.roadblock_pose(player_pos) else {
            self.gameplay_tick.police.set_roadblock_active(false);
            return;
        };
        center[1] = self.query_ground_height(center);
        let (sin_y, cos_y) = yaw.sin_cos();
        let right_x = cos_y;
        let right_z = -sin_y;

        // Spawn 2 transverse police cruisers rotated ±75° across the road.
        let angle_offset = 75.0_f32.to_radians();
        let car_placements: [(f32, f32); 2] =
            [(-2.6, yaw + angle_offset), (2.6, yaw - angle_offset)];
        for (lat_m, car_yaw) in car_placements {
            let cx = flush_pc24(center[0] + right_x * lat_m);
            let cz = flush_pc24(center[2] + right_z * lat_m);
            let cy = self.query_ground_height([cx, center[1], cz]);
            let car_pos = [cx, cy, cz];
            let car_dir = direction_from_yaw(wrap_angle(car_yaw));

            for candidate in POLICE_ROADBLOCK_CAR_CANDIDATES {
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
                        // CRITICAL ZERO-LEAK RULE: NEVER call `scene_add_frame`;
                        // linking under `primary_sector` keeps frame refcount = 1.
                        let _ = self.arena.link_frame(root, primary_sector, 0);
                        let _ = self.arena.set_frame_position(root, car_pos);
                        let _ = self.arena.set_frame_direction(root, car_dir, 0.0);
                        let _ = self.arena.set_frame_on(root, 1);
                        let _ = self.arena.update_frame(root);
                        self.gameplay_tick.police_roadblock_models.push(model);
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
        }

        if self.gameplay_tick.police_roadblock_models.is_empty() {
            self.gameplay_tick.police.set_roadblock_active(false);
            return;
        }
        self.gameplay_tick.police_roadblock_pos = Some(center);
        self.gameplay_tick.police.set_roadblock_active(true);
        // Deploy an armed `C_irenka` roadblock spike strip directly across the approach lane.
        let strip_pos = [
            flush_pc24(center[0] - sin_y * 2.0),
            center[1],
            flush_pc24(center[2] - cos_y * 2.0),
        ];
        self.gameplay_tick.police.deploy_spike_strip(strip_pos);

        // Register 2 armed police officers flanking the roadblock cruisers.
        let officer_offsets: [(f32, f32); 2] = [(-3.8, 2.0), (3.8, 2.0)];
        for (i, (lat_m, fwd_m)) in officer_offsets.into_iter().enumerate() {
            let ox = flush_pc24(center[0] + right_x * lat_m + sin_y * fwd_m);
            let oz = flush_pc24(center[2] + right_z * lat_m + cos_y * fwd_m);
            let oy = self.query_ground_height([ox, center[1], oz]);
            let officer_id = crate::police_pursuit::POLICE_HOSTILE_ID_BASE + i as u32;
            if self
                .gameplay_tick
                .hostile_ai
                .shooters()
                .iter()
                .any(|s| s.id == officer_id && s.health > 0)
            {
                continue;
            }
            self.gameplay_tick.hostile_ai.register_shooter(
                crate::combat_gameplay::HostileCombatant::new(officer_id, [ox, oy, oz], 85),
            );
        }
    }

    /// Cleanly unlink, close, and release every host-spawned 3D police roadblock
    /// cruiser model and tear down roadblock officer visuals with zero leaks.
    pub(crate) fn release_police_roadblocks(&mut self) {
        self.release_police_officers(pursuit::is_police_officer);
        self.release_patrol_cars();
        self.release_roadblock_models();
        self.gameplay_tick.police.set_roadblock_active(false);
        self.gameplay_tick.police.clear_spike_strip();
        self.gameplay_tick.audio_bridge.set_siren(false);
    }

    pub(super) fn release_roadblock_models(&mut self) {
        let models = std::mem::take(&mut self.gameplay_tick.police_roadblock_models);
        for model in models {
            self.release_roadblock_damage(model);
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
        }
        self.gameplay_tick.police_roadblock_pos = None;
    }

    pub(super) fn release_police_officers(&mut self, release: impl Fn(u32) -> bool) {
        let police_ids: Vec<u32> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| release(s.id))
            .map(|s| s.id)
            .collect();
        for id in police_ids {
            self.gameplay_tick.hostile_ai.remove_shooter(id);
        }
        self.gameplay_tick.combat_targets.retain(|target| {
            !target
                .id
                .checked_sub(HOSTILE_AI_TARGET_ID_BASE)
                .is_some_and(&release)
        });

        // Tear down any hostile visual bindings belonging to police officers cleanly
        // (without triggering defeat weapon drops).
        let mut idx = 0usize;
        while idx < self.gameplay_tick.hostile_visuals.len() {
            if release(self.gameplay_tick.hostile_visuals[idx].hostile_id) {
                let binding = self.gameplay_tick.hostile_visuals.remove(idx);
                if self
                    .arena
                    .state(binding.frame)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                    && self.arena.model(ModelKey(binding.frame)).is_ok()
                {
                    let model = ModelKey(binding.frame);
                    // Restore any masked callback bits on Tier-A / Tier-B police human children
                    // before stopping animations or closing/restoring the model.
                    if let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) {
                        let mut cb_idx = 0usize;
                        while cb_idx < self.gameplay_tick.saved_hostile_callback_flags.len() {
                            let (child, bits) =
                                self.gameplay_tick.saved_hostile_callback_flags[cb_idx];
                            if child == binding.frame || model_frames.contains(&child) {
                                self.gameplay_tick
                                    .saved_hostile_callback_flags
                                    .remove(cb_idx);
                                if self.arena.frame(child).is_ok() {
                                    let _ = self.arena.graph.change_flags(child, 0, bits);
                                }
                            } else {
                                cb_idx += 1;
                            }
                        }
                    }
                    for slot in [0u32, 1u32] {
                        let _ = self.arena.stop_original_model_animation(model, slot);
                        let _ = self
                            .arena
                            .set_model_animation_set_host(model, None, slot, 0.0, 0);
                    }
                }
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
                        let current_parent =
                            self.arena.links(saved.frame).ok().and_then(|l| l.parent);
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
            } else {
                idx += 1;
            }
        }
    }
}
