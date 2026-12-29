//! Vehicle crash handling, body mesh deformation, wheel punctures, and glass shattering.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    /// Consume the one-shot glass-shatter audio trigger set when a vehicle
    /// windshield/window or scene glass frame shatters from a heavy crash or gunfire.
    pub fn take_glass_shatter_audio_trigger(&mut self) -> bool {
        std::mem::take(&mut self.gameplay_tick.pending_glass_shatter_sfx)
    }

    // ========================================================================
    // Milestone 42 Part B2: 3D Car Deformation, Punctured Tires, Glass Shatter
    // & Facial/Jaw Lip-Sync Morphing (strict zero-leak restoration)
    // ========================================================================

    pub(super) fn handle_car_crash_m42(
        &mut self,
        car_frame: FrameKey,
        speed_drop: f32,
        coll_res: Option<super::super::VehicleCollisionResolution>,
    ) {
        let intensity = (speed_drop / 12.0).clamp(0.15, 1.0);
        self.gameplay_tick.crash_audio_intensity = self
            .gameplay_tick
            .crash_audio_intensity
            .max((speed_drop / 12.0).clamp(0.2, 1.0));
        let yaw = self.gameplay_tick.player_yaw;
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd_xz = [sin_y, cos_y];
        let right_xz = [cos_y, -sin_y];
        let car_pos = self
            .arena
            .frame_world_position(car_frame)
            .unwrap_or_else(|_| self.game_inline.player_pos());
        let reversing = self.gameplay_tick.car_gear < 0 || self.gameplay_tick.car_speed_mps < -0.25;

        let (car_local_impact, car_local_inward, world_impact, world_inward, has_explicit_hit) =
            if let Some(normal_xz) = coll_res.and_then(|c| c.impact_normal_xz) {
                let w_in = sanitize_direction([normal_xz[0], 0.0, normal_xz[1]]);
                let loc_x = normal_xz[0] * right_xz[0] + normal_xz[1] * right_xz[1];
                let loc_z = normal_xz[0] * fwd_xz[0] + normal_xz[1] * fwd_xz[1];
                let l_in = sanitize_direction([loc_x, 0.0, loc_z]);
                let has_pt = coll_res
                    .and_then(|c| c.impact_point)
                    .is_some_and(|p| p.iter().all(|v| v.is_finite()));
                let w_pt = coll_res.and_then(|c| c.impact_point).unwrap_or_else(|| {
                    let reach = (l_in[2].abs() * 1.95 + l_in[0].abs() * 0.85).max(0.85);
                    flush_vec3([
                        car_pos[0] - w_in[0] * reach,
                        car_pos[1] + 0.55,
                        car_pos[2] - w_in[2] * reach,
                    ])
                });
                let l_pt = self
                    .arena
                    .world_matrix(car_frame)
                    .map(|m| world_point_to_matrix_local(&m, w_pt))
                    .unwrap_or([
                        flush_pc24(-l_in[0] * 0.85),
                        0.55,
                        flush_pc24(-l_in[2] * 1.95),
                    ]);
                (l_pt, l_in, w_pt, w_in, has_pt)
            } else if reversing {
                let l_pt = [0.0, 0.55, -1.95];
                let l_in = [0.0, 0.0, 1.0];
                let w_in = sanitize_direction([fwd_xz[0], 0.0, fwd_xz[1]]);
                let w_pt = flush_vec3([
                    car_pos[0] - fwd_xz[0] * 1.95,
                    car_pos[1] + 0.55,
                    car_pos[2] - fwd_xz[1] * 1.95,
                ]);
                (l_pt, l_in, w_pt, w_in, false)
            } else {
                let l_pt = [0.0, 0.55, 1.95];
                let l_in = [0.0, 0.0, -1.0];
                let w_in = sanitize_direction([-fwd_xz[0], 0.0, -fwd_xz[1]]);
                let w_pt = flush_vec3([
                    car_pos[0] + fwd_xz[0] * 1.95,
                    car_pos[1] + 0.55,
                    car_pos[2] + fwd_xz[1] * 1.95,
                ]);
                (l_pt, l_in, w_pt, w_in, false)
            };

        // 1. Real 3D car body vertex deformation + metal-scrape sparks.
        self.deform_car_body_meshes(
            car_frame,
            car_local_impact,
            car_local_inward,
            world_impact,
            world_inward,
            has_explicit_hit,
            intensity,
            None,
        );
        let world_outward = sanitize_direction([-world_inward[0], 0.25, -world_inward[2]]);
        self.emit_crash_metal_sparks(world_impact, world_outward, 7);

        // 2. Heavy crash tire puncture (`speed_drop > 9.5` or `car_health < 35.0`).
        if speed_drop > 9.5 || self.gameplay_tick.combat.car_health < 35.0 {
            let car_pw = self.gameplay_tick.punctured_wheels_for_car(car_frame);
            let flat_slot = if car_local_impact[0] > 0.08 || car_local_inward[0] < -0.15 {
                1 // FR
            } else if car_local_impact[0] < -0.08 || car_local_inward[0] > 0.15 || !car_pw[0] {
                0 // FL
            } else {
                1 // FR
            };
            self.gameplay_tick.set_wheel_punctured(car_frame, flat_slot);
            self.tuck_punctured_wheel_slot_under_car(car_frame, flat_slot);
        }

        // 3. Heavy crash windshield / nearest intact glass frame shatter (`speed_drop > 6.5`).
        if speed_drop > 6.5 {
            self.shatter_car_windshield_or_nearest_glass(car_frame, world_impact, world_outward);
        }
        self.detach_crash_parts(car_frame, world_impact, speed_drop);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn deform_car_body_meshes(
        &mut self,
        car_frame: FrameKey,
        car_local_impact: [f32; 3],
        car_local_inward: [f32; 3],
        world_impact: [f32; 3],
        world_inward: [f32; 3],
        has_explicit_hit_point: bool,
        intensity: f32,
        saved_seed: Option<u32>,
    ) {
        let radius = (0.70 + intensity * 0.75).clamp(0.70, 1.45);
        let mut body_meshes: Vec<FrameKey> = Vec::new();
        let player = self.resolve_gameplay_player_frame(self.resolve_gameplay_player_actor());
        let mut stack: Vec<FrameKey> = vec![car_frame];
        let mut visited = 0usize;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            let name = actor_frame_name(&self.arena, key);
            if key != car_frame
                && (Some(key) == player || is_wheel_frame_name(name) || self.is_vehicle_glass(key))
            {
                continue;
            }
            if self
                .arena
                .state(key)
                .is_ok_and(|st| st.kind == FrameKind::Mesh)
            {
                body_meshes.push(key);
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        if body_meshes.is_empty() {
            return;
        }

        // Pre-resolve `(mesh_frame, level_key, num_vertices, mesh_world_matrix)` so we
        // can lock/deform cleanly without overlapping arena borrows.
        let mut targets: Vec<(
            FrameKey,
            MeshLevelKey,
            usize,
            crate::native_transform::SMatrix,
        )> = Vec::new();
        let mut seen_levels: Vec<MeshLevelKey> = Vec::new();
        for mesh_frame in body_meshes {
            let Some(object) = self.arena.frame_object_resources(mesh_frame).ok().flatten() else {
                continue;
            };
            let level_info = {
                let Some(res) = self.arena.loaded_visual_resources() else {
                    break;
                };
                let Ok(obj) = res.objects().object(object) else {
                    continue;
                };
                let Some(mesh_key) = obj.mesh else {
                    continue;
                };
                let Ok(mesh_obj) = res.objects().managed().resources().mesh_object(mesh_key) else {
                    continue;
                };
                let Some(level_key) = mesh_obj.levels[0] else {
                    continue;
                };
                let Ok(level) = res.objects().managed().resources().mesh_level(level_key) else {
                    continue;
                };
                // Never dent a level owned by a different instance too.
                if level.num_vertices == 0
                    || mesh_obj.references > 1
                    || level.references.saturating_sub(level.external_references()) > 1
                {
                    continue;
                }
                Some((level_key, level.num_vertices as usize))
            };
            let Some((level_key, num_vertices)) = level_info else {
                continue;
            };
            if seen_levels.contains(&level_key) {
                continue;
            }
            seen_levels.push(level_key);
            let Ok(world_mat) = self.arena.world_matrix(mesh_frame) else {
                continue;
            };
            targets.push((mesh_frame, level_key, num_vertices, world_mat));
        }
        if targets.is_empty() {
            return;
        }

        let car_world = self.arena.world_matrix(car_frame).ok();
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return;
        };

        // Ensure pristine vertex backups exist for every target level and compute an
        // aggregate car-local AABB when no explicit static/traffic contact point exists.
        let mut car_min = [f32::INFINITY; 3];
        let mut car_max = [f32::NEG_INFINITY; 3];
        let mut locked_any = false;
        for &(_mesh_frame, level_key, num_vertices, ref mesh_world) in &targets {
            if !res.game_lock_level_vertices(level_key, 0).unwrap_or(false) {
                continue;
            }
            locked_any = true;
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            let orig_verts =
                self.gameplay_tick
                    .vehicle_deform_backup
                    .get_or_insert_with(level_key, || {
                        let mut snap = Vec::with_capacity(num_vertices);
                        for i in 0..num_vertices {
                            let pos = res
                                .game_vertex_position_normal(window, i)
                                .map(|[p, _]| p)
                                .unwrap_or([0.0, 0.0, 0.0]);
                            snap.push(pos);
                        }
                        snap
                    });
            if !has_explicit_hit_point {
                for &v in orig_verts.iter() {
                    let w = mesh_world.transform_point(v);
                    let cl = car_world
                        .as_ref()
                        .map(|cm| world_point_to_matrix_local(cm, w))
                        .unwrap_or(v);
                    for a in 0..3 {
                        if cl[a].is_finite() {
                            if cl[a] < car_min[a] {
                                car_min[a] = cl[a];
                            }
                            if cl[a] > car_max[a] {
                                car_max[a] = cl[a];
                            }
                        }
                    }
                }
            }
        }

        // Resolve the effective world impact point (clamping to the car body's real
        // extent when no explicit static/traffic contact point was reported).
        let effective_world_impact = if !has_explicit_hit_point
            && car_min.iter().all(|v| v.is_finite())
            && car_max.iter().all(|v| v.is_finite())
        {
            let mid = [
                (car_min[0] + car_max[0]) * 0.5,
                (car_min[1] + car_max[1]) * 0.5,
                (car_min[2] + car_max[2]) * 0.5,
            ];
            let local_pt = if car_local_inward[2] < -0.5 {
                [mid[0], mid[1], car_max[2]]
            } else if car_local_inward[2] > 0.5 {
                [mid[0], mid[1], car_min[2]]
            } else if car_local_inward[0] < -0.5 {
                [car_max[0], mid[1], mid[2]]
            } else if car_local_inward[0] > 0.5 {
                [car_min[0], mid[1], mid[2]]
            } else {
                car_local_impact
            };
            car_world
                .as_ref()
                .map(|cm| cm.transform_point(local_pt))
                .unwrap_or(world_impact)
        } else {
            world_impact
        };

        let crash_salt =
            saved_seed.unwrap_or_else(|| (self.gameplay_tick.tick_count as u32).wrapping_add(1));
        for &(_mesh_frame, level_key, num_vertices, ref mesh_world) in &targets {
            let Some(orig_verts) = self.gameplay_tick.vehicle_deform_backup.get(level_key) else {
                continue;
            };
            if orig_verts.len() < num_vertices {
                continue;
            }
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            let local_impact = world_point_to_matrix_local(mesh_world, effective_world_impact);
            let local_inward = world_dir_to_matrix_local(mesh_world, world_inward);

            for (i, &orig) in orig_verts.iter().take(num_vertices).enumerate() {
                let Ok([cur, _]) = res.game_vertex_position_normal(window, i) else {
                    continue;
                };
                let dx = cur[0] - local_impact[0];
                let dy = cur[1] - local_impact[1];
                let dz = cur[2] - local_impact[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if !dist.is_finite() || dist >= radius {
                    continue;
                }
                let t = (1.0 - dist / radius).clamp(0.0, 1.0);
                let falloff = t * t;
                let base_push = (0.07 + intensity * 0.16) * falloff;
                let crease_scale = 1.0 + 0.25 * deform_hash_signed(i, crash_salt);
                let push = base_push * crease_scale;
                let jitter_amp = 0.025 * intensity * falloff;
                let cand = [
                    cur[0]
                        + local_inward[0] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(1)) * jitter_amp,
                    cur[1]
                        + local_inward[1] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(2)) * jitter_amp,
                    cur[2]
                        + local_inward[2] * push
                        + deform_hash_signed(i, crash_salt.wrapping_add(3)) * jitter_amp,
                ];
                let ox = cand[0] - orig[0];
                let oy = cand[1] - orig[1];
                let oz = cand[2] - orig[2];
                let total_disp = (ox * ox + oy * oy + oz * oz).sqrt();
                let next = if total_disp.is_finite() && total_disp > VEHICLE_DEFORM_MAX_DISP_M {
                    let s = VEHICLE_DEFORM_MAX_DISP_M / total_disp;
                    [
                        flush_pc24(orig[0] + ox * s),
                        flush_pc24(orig[1] + oy * s),
                        flush_pc24(orig[2] + oz * s),
                    ]
                } else {
                    flush_vec3(cand)
                };
                let _ = res.game_write_vertex_word(window, i, 0, next[0]);
                let _ = res.game_write_vertex_word(window, i, 1, next[1]);
                let _ = res.game_write_vertex_word(window, i, 2, next[2]);
            }
        }

        if locked_any {
            let _ = res.game_unlock_frame_buffers();
            if saved_seed.is_none() {
                if let Some(matrix) = car_world {
                    self.record_vehicle_dent(
                        car_frame,
                        crate::binary_savegame::BinaryVehicleDent {
                            local_point: world_point_to_matrix_local(
                                &matrix,
                                effective_world_impact,
                            ),
                            local_inward: world_dir_to_matrix_local(&matrix, world_inward),
                            intensity,
                            seed: crash_salt,
                        },
                    );
                }
            }
        }
    }

    pub(super) fn emit_crash_metal_sparks(
        &mut self,
        world_point: [f32; 3],
        world_outward: [f32; 3],
        count: usize,
    ) {
        if !world_point.iter().all(|v| v.is_finite()) {
            return;
        }
        let out = sanitize_direction(world_outward);
        let right = sanitize_direction([out[2], 0.0, -out[0]]);
        let seed_base = (self.gameplay_tick.tick_count as u32).wrapping_add(17);
        for i in 0..count {
            let h0 = deform_hash_signed(i, seed_base);
            let h1 = deform_hash_signed(i, seed_base.wrapping_add(3));
            let h2 = deform_hash_signed(i, seed_base.wrapping_add(7));
            let speed_out = 2.2 + (h0 * 0.5 + 0.5) * 3.8;
            let speed_lat = h1 * 2.6;
            let speed_up = 1.4 + (h2 * 0.5 + 0.5) * 2.8;
            let vel = flush_vec3([
                out[0] * speed_out + right[0] * speed_lat,
                out[1] * speed_out + speed_up,
                out[2] * speed_out + right[2] * speed_lat,
            ]);
            let life_ms = 240 + ((i as u32 * 37 + seed_base) % 180);
            let sparks = &mut self.gameplay_tick.ballistics_fx.sparks;
            while sparks.len() >= MAX_IMPACT_SPARKS {
                sparks.remove(0);
            }
            sparks.push(ImpactSpark {
                x_norm: 0.5,
                y_norm: 0.5,
                vx_norm: flush_pc24(h1 * 0.25),
                vy_norm: flush_pc24(-0.12 - (h2 * 0.5 + 0.5) * 0.18),
                age_ms: 0,
                life_ms,
                world_pos: Some(flush_vec3(world_point)),
                world_vel: Some(vel),
            });
        }
    }

    pub(super) fn restore_vehicle_deform_backups(&mut self) {
        let mut backups = std::mem::take(&mut self.gameplay_tick.vehicle_deform_backup);
        if backups.is_empty() {
            return;
        }
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return;
        };
        let mut locked_any = false;
        for (level_key, orig_positions) in backups.drain_all() {
            if !res.game_lock_level_vertices(level_key, 0).unwrap_or(false) {
                continue;
            }
            locked_any = true;
            let Ok(window) = res.game_level_vertex_window(level_key) else {
                continue;
            };
            for (i, pos) in orig_positions.into_iter().enumerate() {
                let _ = res.game_write_vertex_word(window, i, 0, pos[0]);
                let _ = res.game_write_vertex_word(window, i, 1, pos[1]);
                let _ = res.game_write_vertex_word(window, i, 2, pos[2]);
            }
        }
        if locked_any {
            let _ = res.game_unlock_frame_buffers();
        }
    }

    pub(super) fn tuck_punctured_wheel_frame(&mut self, wheel: FrameKey) {
        if self.arena.frame(wheel).is_err() {
            return;
        }
        let orig_local = if let Some(&(_, saved)) = self
            .gameplay_tick
            .saved_wheel_local_positions
            .iter()
            .find(|&&(f, _)| f == wheel)
        {
            saved
        } else {
            let cur = self.resting_wheel_position(wheel).unwrap_or_default();
            self.gameplay_tick
                .saved_wheel_local_positions
                .push((wheel, cur));
            cur
        };
        let tucked = [
            orig_local[0],
            flush_pc24(orig_local[1] + PUNCTURED_WHEEL_TUCK_Y_M),
            orig_local[2],
        ];
        let _ = self.arena.set_frame_position(wheel, tucked);
        let _ = self.arena.update_frame(wheel);
    }

    /// Puncture a specific wheel slot (`0=FL, 1=FR, 2=RL, 3=RR`) on `car_frame`,
    /// recording the puncture state and applying visual tire droop tuck.
    pub(crate) fn puncture_vehicle_wheel(&mut self, car_frame: FrameKey, slot: usize) {
        if slot < 4 {
            self.gameplay_tick.set_wheel_punctured(car_frame, slot);
            self.tuck_punctured_wheel_slot_under_car(car_frame, slot);
        }
    }

    pub(super) fn tuck_punctured_wheel_slot_under_car(&mut self, car_frame: FrameKey, slot: usize) {
        let wheels = collect_car_wheel_frames(&self.arena, car_frame);
        let candidates: Vec<(FrameKey, bool)> = wheels
            .front
            .into_iter()
            .map(|f| (f, true))
            .chain(wheels.rear.into_iter().map(|f| (f, false)))
            .collect();
        for (wheel, is_front) in candidates {
            if classify_wheel_slot_for_frame(&self.arena, wheel, Some(is_front)) == Some(slot) {
                self.tuck_punctured_wheel_frame(wheel);
            }
        }
    }

    pub(super) fn restore_punctured_wheels(&mut self) {
        let saved = std::mem::take(&mut self.gameplay_tick.saved_wheel_local_positions);
        for (frame, orig_pos) in saved {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_position(frame, orig_pos);
                let _ = self.arena.update_frame(frame);
            }
        }
        self.gameplay_tick.punctured_wheels_by_car.clear();
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
    }

    pub(super) fn shatter_car_windshield_or_nearest_glass(
        &mut self,
        car_frame: FrameKey,
        world_impact: [f32; 3],
        world_outward: [f32; 3],
    ) {
        let mut glass_frames: Vec<FrameKey> = Vec::new();
        let mut stack: Vec<FrameKey> = Vec::new();
        if let Ok(links) = self.arena.links(car_frame) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = self.arena.links(c).ok().and_then(|l| l.next);
            }
        }
        let mut visited = 0usize;
        while let Some(key) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            if self.is_vehicle_glass(key)
                && self.arena.graph.frame_is_on(key).unwrap_or(false)
                && !self
                    .gameplay_tick
                    .shattered_glass_frames
                    .iter()
                    .any(|&(f, _)| f == key)
            {
                glass_frames.push(key);
            }
            if let Ok(links) = self.arena.links(key) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
        }
        if glass_frames.is_empty() {
            return;
        }
        // Prefer front windshield (`WINDOW_F` / `WINDS*`), otherwise nearest intact glass child.
        let chosen = glass_frames
            .iter()
            .copied()
            .find(|&f| is_windshield_frame_name(actor_frame_name(&self.arena, f)))
            .or_else(|| {
                let mut best: Option<(FrameKey, f32)> = None;
                for &f in &glass_frames {
                    let pos = self.arena.frame_world_position(f).unwrap_or(world_impact);
                    let dx = pos[0] - world_impact[0];
                    let dy = pos[1] - world_impact[1];
                    let dz = pos[2] - world_impact[2];
                    let d_sq = dx * dx + dy * dy + dz * dz;
                    if best.is_none_or(|(_, bd)| d_sq < bd) {
                        best = Some((f, d_sq));
                    }
                }
                best.map(|(f, _)| f)
            });
        if let Some(target) = chosen {
            let _ = self.shatter_glass_frame(target, world_outward);
        }
    }

    pub(super) fn shatter_glass_frame(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        let shattered = self.shatter_glass_visual(frame, burst_dir);
        if shattered {
            self.gameplay_tick.pending_glass_shatter_sfx = true;
        }
        shattered
    }

    pub(super) fn shatter_glass_visual(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        if self.arena.frame(frame).is_err() {
            return false;
        }
        if self
            .gameplay_tick
            .shattered_glass_frames
            .iter()
            .any(|&(f, _)| f == frame)
        {
            return false;
        }
        let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
        if orig_on == 0 {
            return false;
        }
        self.gameplay_tick
            .shattered_glass_frames
            .push((frame, orig_on));
        let _ = self.arena.set_frame_on(frame, 0);

        let origin = self
            .arena
            .frame_world_position(frame)
            .ok()
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .unwrap_or_else(|| self.game_inline.player_pos());
        let dir = sanitize_direction(burst_dir);
        let right = sanitize_direction([dir[2], 0.0, -dir[0]]);
        let seed_base = (self.gameplay_tick.tick_count as u32)
            .wrapping_mul(31)
            .wrapping_add(frame.0);

        for i in 0..GLASS_SHATTER_SHARD_COUNT {
            let h0 = deform_hash_signed(i, seed_base);
            let h1 = deform_hash_signed(i, seed_base.wrapping_add(5));
            let h2 = deform_hash_signed(i, seed_base.wrapping_add(11));
            let h3 = deform_hash_signed(i, seed_base.wrapping_add(19));

            let pos = flush_vec3([
                origin[0] + right[0] * (h0 * 0.22) + dir[0] * 0.05,
                origin[1] + h1 * 0.16,
                origin[2] + right[2] * (h0 * 0.22) + dir[2] * 0.05,
            ]);
            let fwd_spd = 1.4 + (h2 * 0.5 + 0.5) * 3.2;
            let lat_spd = h0 * 2.4;
            let up_spd = 0.8 + (h1 * 0.5 + 0.5) * 2.6;
            let vel = flush_vec3([
                dir[0] * fwd_spd + right[0] * lat_spd,
                dir[1] * fwd_spd + up_spd,
                dir[2] * fwd_spd + right[2] * lat_spd,
            ]);
            let rot_angle = wrap_angle((h0 + 1.0) * PI);
            let rot_vel = flush_pc24(if h3 >= 0.0 {
                4.5 + h3 * 9.0
            } else {
                -4.5 + h3 * 9.0
            });
            let half_size = flush_pc24(0.03 + (h2 * 0.5 + 0.5) * 0.06);
            let lifetime_ms = 1200 + ((i as u32 * 53 + seed_base) % 1001);

            let shards = &mut self.gameplay_tick.glass_shards;
            while shards.len() >= MAX_GLASS_SHARDS {
                shards.remove(0);
            }
            shards.push(GlassShardParticle {
                pos,
                vel,
                rot_angle,
                rot_vel,
                half_size,
                age_ms: 0,
                lifetime_ms,
            });
        }
        true
    }

    pub(super) fn tick_glass_shards(&mut self, dt_ms: u32, dt_sec: f32, fallback_ground_y: f32) {
        if self.gameplay_tick.glass_shards.is_empty() {
            return;
        }
        let collision = &self.collision;
        let fallback_y = finite_or_zero(fallback_ground_y);
        self.gameplay_tick.glass_shards.retain_mut(|shard| {
            shard.age_ms = shard.age_ms.saturating_add(dt_ms);
            if shard.age_ms >= shard.lifetime_ms {
                return false;
            }
            shard.vel[1] = flush_pc24(shard.vel[1] + GLASS_SHARD_GRAVITY_MPS2 * dt_sec);
            shard.pos[0] = flush_pc24(shard.pos[0] + shard.vel[0] * dt_sec);
            shard.pos[1] = flush_pc24(shard.pos[1] + shard.vel[1] * dt_sec);
            shard.pos[2] = flush_pc24(shard.pos[2] + shard.vel[2] * dt_sec);
            shard.rot_angle = wrap_angle(shard.rot_angle + shard.rot_vel * dt_sec);

            if shard.vel[1] < 0.0 {
                let ground_y =
                    query_ground_hit_y_in_collision(collision, shard.pos).unwrap_or(fallback_y);
                let floor_y = flush_pc24(ground_y + 0.02);
                if shard.pos[1] < floor_y {
                    shard.pos[1] = floor_y;
                    if shard.vel[1] < -0.35 {
                        shard.vel[1] = flush_pc24(-shard.vel[1] * 0.35);
                        shard.vel[0] = flush_pc24(shard.vel[0] * 0.65);
                        shard.vel[2] = flush_pc24(shard.vel[2] * 0.65);
                        shard.rot_vel = flush_pc24(shard.rot_vel * 0.60);
                    } else {
                        shard.vel = [
                            flush_pc24(shard.vel[0] * 0.50),
                            0.0,
                            flush_pc24(shard.vel[2] * 0.50),
                        ];
                        shard.rot_vel = flush_pc24(shard.rot_vel * 0.40);
                    }
                }
            }
            true
        });
    }

    pub(super) fn restore_shattered_glass_frames(&mut self) {
        let frames = std::mem::take(&mut self.gameplay_tick.shattered_glass_frames);
        for (frame, orig_on) in frames {
            if self.arena.frame(frame).is_ok() {
                let _ = self.arena.set_frame_on(frame, orig_on);
            }
        }
        self.gameplay_tick.glass_shards.clear();
        self.gameplay_tick.pending_glass_shatter_sfx = false;
    }

    pub(super) fn handle_gunfire_vehicle_and_glass_hits(
        &mut self,
        shot: &destruction::PlayerGunshot,
        active_slot: usize,
    ) -> Result<(), String> {
        let muzzle_pos = shot.muzzle;
        let impact_pos = shot.end;
        let aim_dir = shot.aim_dir;
        let wheel_dist_sq_max = GUNFIRE_WHEEL_PUNCTURE_DIST_M * GUNFIRE_WHEEL_PUNCTURE_DIST_M;
        let glass_dist_sq_max = GUNFIRE_GLASS_SHATTER_DIST_M * GUNFIRE_GLASS_SHATTER_DIST_M;
        if let Some(frame) = shot.vehicle {
            let damage = match active_slot {
                crate::combat_gameplay::SLOT_PUMP_SHOTGUN => 22.0,
                crate::combat_gameplay::SLOT_THOMPSON_1928 => 8.0,
                _ => 12.0,
            };
            self.damage_vehicle_on_shot(frame, muzzle_pos, impact_pos, damage)?;
        }
        let mut hit_wheels: Vec<(FrameKey, FrameKey, usize, [f32; 3])> = Vec::new();
        let mut best_glass: Option<(FrameKey, f32)> = None;

        for &car_frame in &shot.cars {
            if shot.vehicle.is_some_and(|hit| hit.root() != car_frame) {
                continue;
            }
            // Quick coarse check against car root before walking child hierarchy.
            if let Ok(cpos) = self.arena.frame_world_position(car_frame) {
                if point_to_segment_dist_sq(cpos, muzzle_pos, impact_pos) > 25.0 {
                    continue;
                }
            }
            let mut stack: Vec<FrameKey> = Vec::new();
            if let Ok(links) = self.arena.links(car_frame) {
                let mut child = links.child;
                while let Some(c) = child {
                    stack.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
            }
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if let Some(slot) = classify_wheel_slot_for_frame(&self.arena, key, None) {
                    if let Ok(wpos) = self.arena.frame_world_position(key) {
                        if point_to_segment_dist_sq(wpos, muzzle_pos, impact_pos)
                            <= wheel_dist_sq_max
                        {
                            hit_wheels.push((car_frame, key, slot, wpos));
                        }
                    }
                } else {
                    if self.is_vehicle_glass(key)
                        && self.arena.graph.frame_is_on(key).unwrap_or(false)
                        && !self
                            .gameplay_tick
                            .shattered_glass_frames
                            .iter()
                            .any(|&(f, _)| f == key)
                    {
                        if let Ok(gpos) = self.arena.frame_world_position(key) {
                            let d_sq = point_to_segment_dist_sq(gpos, muzzle_pos, impact_pos);
                            if d_sq <= glass_dist_sq_max
                                && best_glass.is_none_or(|(_, bd)| d_sq < bd)
                            {
                                best_glass = Some((key, d_sq));
                            }
                        }
                    }
                }
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
        }

        // Skip car subtrees here. Otherwise a window on a second car could
        // be selected again as scene glass despite the nearer car blocking it.
        if let Ok(Some(scene_key)) = self.scene() {
            let mut stack: Vec<FrameKey> = vec![scene_key.root()];
            if let Ok(scene) = self.arena.scene(scene_key) {
                for &sector in &scene.sectors {
                    stack.push(sector.frame());
                }
            }
            let mut visited = 0usize;
            while let Some(key) = stack.pop() {
                if visited >= MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if shot.cars.contains(&key) {
                    continue;
                }
                let name = actor_frame_name(&self.arena, key);
                if is_glass_frame_name(name)
                    && self.arena.graph.frame_is_on(key).unwrap_or(false)
                    && !self
                        .gameplay_tick
                        .shattered_glass_frames
                        .iter()
                        .any(|&(f, _)| f == key)
                {
                    if let Ok(gpos) = self.arena.frame_world_position(key) {
                        let d_sq = point_to_segment_dist_sq(gpos, muzzle_pos, impact_pos);
                        if d_sq <= glass_dist_sq_max && best_glass.is_none_or(|(_, bd)| d_sq < bd) {
                            best_glass = Some((key, d_sq));
                        }
                    }
                }
                if let Ok(links) = self.arena.links(key) {
                    let mut child = links.child;
                    while let Some(c) = child {
                        stack.push(c);
                        child = self.arena.links(c).ok().and_then(|l| l.next);
                    }
                }
            }
        }

        for (car_frame, wheel_frame, slot, wpos) in hit_wheels {
            self.gameplay_tick.set_wheel_punctured(car_frame, slot);
            self.tuck_punctured_wheel_frame(wheel_frame);
            let spark_out = sanitize_direction([-aim_dir[0], 0.35, -aim_dir[2]]);
            self.emit_crash_metal_sparks(wpos, spark_out, 4);
        }

        if let Some((glass_frame, _)) = best_glass {
            let _ = self.shatter_glass_frame(glass_frame, aim_dir);
        }
        Ok(())
    }
}
