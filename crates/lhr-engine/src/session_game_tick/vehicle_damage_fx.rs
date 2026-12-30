//! Vehicle crash handling, body mesh deformation, wheel punctures, and glass shattering.
#![forbid(unsafe_code)]

use super::*;

/// Cracked glass diffuse/alpha map names and flags (`VE_BreakageGlass` / `C_railway`).
const CRACKED_GLASS_DIFFUSE: &str = "2ft19r.bmp";
const CRACKED_GLASS_ALPHA: &str = "2ft19r+.bmp";
const CRACKED_GLASS_TEXTURE_FLAGS: u32 = 4;
/// Number of small initial glass chips emitted on Stage 1 crack before full shatter.
const GLASS_CRACK_CHIP_COUNT: usize = 4;
/// Speed drop threshold above which a severe crash shatters glass immediately
/// instead of cracking it first (`6.5 < speed_drop <= 12.5` cracks first).
const SEVERE_CRASH_GLASS_SHATTER_SPEED_DROP: f32 = 12.5;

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
        //    Prefer ported `vehicle_damage::vehicle_do_damage` (`SessionVehicleDamageBackend`)
        //    with pre-Lock pristine vertex backup when the car has live deform zones;
        //    fall back cleanly to `deform_car_body_meshes` for synthetic test cars.
        let world_outward = sanitize_direction([-world_inward[0], 0.25, -world_inward[2]]);
        let crash_seed = (self.gameplay_tick.tick_count as u32).wrapping_add(1);
        let car_actor = self.hit_car_actor(car_frame).ok().flatten();
        let native_outcome = if let (Some(actor), Some(loader)) = (car_actor, self.loader.as_mut())
        {
            if let Ok((car, services)) = loader.content.actors.world.car_and_services_mut(actor) {
                let radius = (0.70 + intensity * 0.75).clamp(0.70, 1.45);
                let strength = (speed_drop * 180.0).clamp(150.0, 4500.0);
                crate::session_vehicle_native_sim::apply_native_vehicle_damage(
                    car,
                    services,
                    &mut self.arena,
                    Some(self.installation.as_ref()),
                    &mut self.gameplay_tick.vehicle_deform_backup,
                    world_impact,
                    world_inward,
                    radius,
                    strength,
                    crash_seed,
                )
            } else {
                None
            }
        } else {
            None
        };

        let mut glass_handled_by_native = false;
        let mut parts_handled_by_native = false;
        if let Some(outcome) = native_outcome {
            if outcome.vertices_modified {
                let _ = self.arena.publish_runtime_buffers();
                self.record_vehicle_dent(
                    car_frame,
                    crate::binary_savegame::BinaryVehicleDent {
                        local_point: car_local_impact,
                        local_inward: car_local_inward,
                        intensity,
                        seed: crash_seed,
                    },
                );
            }
            if !outcome.glass_breaks.is_empty() {
                let force_shatter = speed_drop > SEVERE_CRASH_GLASS_SHATTER_SPEED_DROP;
                self.shatter_car_windshield_or_nearest_glass(
                    car_frame,
                    world_impact,
                    world_outward,
                    force_shatter,
                );
                glass_handled_by_native = true;
            }
            if !outcome.part_detaches.is_empty() {
                self.detach_crash_parts(car_frame, world_impact, speed_drop.max(10.0));
                parts_handled_by_native = true;
            }
            for wheel_detach in &outcome.wheel_detaches {
                self.puncture_vehicle_wheel(car_frame, (wheel_detach.wheel_index as usize).min(3));
            }
            if outcome.engine_smoke_triggered {
                self.gameplay_tick.engine_smoke_alpha =
                    self.gameplay_tick.engine_smoke_alpha.max(0.55);
            }
        } else {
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
        }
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

        // 3. Heavy crash windshield / nearest intact glass frame damage (`speed_drop > 6.5`):
        // moderate crash (`6.5 < speed_drop <= 12.5`) cracks first; severe crash
        // (`speed_drop > 12.5`) shatters immediately (`force_shatter = true`).
        if !glass_handled_by_native && speed_drop > 6.5 {
            let force_shatter = speed_drop > SEVERE_CRASH_GLASS_SHATTER_SPEED_DROP;
            self.shatter_car_windshield_or_nearest_glass(
                car_frame,
                world_impact,
                world_outward,
                force_shatter,
            );
        }
        if !parts_handled_by_native {
            self.detach_crash_parts(car_frame, world_impact, speed_drop);
        }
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
        force_shatter: bool,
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
            let _ = self.crack_or_shatter_glass_frame(target, world_outward, force_shatter);
        }
    }

    /// Authentic 2-stage glass damage (`VE_BreakageGlass` / `2ft19r.bmp`):
    /// Stage 1 cracks an intact pane (swapping every face group across all
    /// LODs to isolated cracked-glass materials while keeping the frame ON and
    /// emitting 4 initial glass chips); Stage 2 (or `force_shatter == true`, or
    /// fallback when retail `2ft19r.bmp` is absent) shatters and hides the pane
    /// with a full shard burst.
    pub fn crack_or_shatter_glass_frame(
        &mut self,
        frame: FrameKey,
        burst_dir: [f32; 3],
        force_shatter: bool,
    ) -> bool {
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
        if !self.arena.graph.frame_is_on(frame).unwrap_or(false) {
            return false;
        }
        let already_cracked = self
            .gameplay_tick
            .cracked_glass_frames
            .iter()
            .any(|rec| rec.frame == frame);
        if !already_cracked && !force_shatter && self.try_crack_glass_frame(frame, burst_dir) {
            return true;
        }
        self.shatter_glass_frame(frame, burst_dir)
    }

    fn try_crack_glass_frame(&mut self, frame: FrameKey, burst_dir: [f32; 3]) -> bool {
        let Some(object) = self.arena.frame_object_resources(frame).ok().flatten() else {
            return false;
        };
        let preflight = {
            let Some(res) = self.arena.loaded_visual_resources() else {
                return false;
            };
            if res.has_incomplete_admission() {
                return false;
            }
            let Ok(obj) = res.objects().object(object) else {
                return false;
            };
            if !matches!(
                obj.visual_type(),
                crate::i3d_object::ObjectVisualType::Plain
                    | crate::i3d_object::ObjectVisualType::Billboard
            ) {
                return false;
            }
            let Some(orig_mesh) = obj.mesh else {
                return false;
            };
            let Ok(mesh_obj) = res.objects().managed().resources().mesh_object(orig_mesh) else {
                return false;
            };
            let mut is_shared = mesh_obj.references > 1;
            let mut planned_swaps: Vec<(u32, u32, FaceGroupKey, MaterialKey)> = Vec::new();
            let mut level_keys: Vec<MeshLevelKey> = Vec::new();
            for (level_idx, level_opt) in mesh_obj
                .levels
                .iter()
                .take(mesh_obj.num_lods as usize)
                .enumerate()
            {
                let Some(level_key) = *level_opt else {
                    continue;
                };
                let Ok(level) = res.objects().managed().resources().mesh_level(level_key) else {
                    return false;
                };
                if level.references > 1 {
                    is_shared = true;
                }
                level_keys.push(level_key);
                let mut next_fg = level.fgroups;
                let mut fg_idx = 0u32;
                while let Some(fg_key) = next_fg {
                    let Ok(fg) = res.objects().managed().resources().face_group(fg_key) else {
                        return false;
                    };
                    if let Some(orig_material) = fg.material {
                        let Ok(mat_data) =
                            res.objects().managed().resources().material(orig_material)
                        else {
                            return false;
                        };
                        if mat_data.animation.is_some() {
                            return false;
                        }
                        planned_swaps.push((level_idx as u32, fg_idx, fg_key, orig_material));
                    }
                    next_fg = fg.next;
                    fg_idx = fg_idx.saturating_add(1);
                }
            }
            if planned_swaps.is_empty() {
                return false;
            }
            if is_shared {
                if res.mesh_bounds(orig_mesh).is_err() {
                    return false;
                }
                for lod_key in level_keys {
                    let Ok(lod) = res.objects().managed().resources().mesh_level(lod_key) else {
                        return false;
                    };
                    if lod.num_vertices != 0 && res.game_level_vertex_window(lod_key).is_err() {
                        return false;
                    }
                    let mut next_fg = lod.fgroups;
                    while let Some(fg_key) = next_fg {
                        let Ok(fg) = res.objects().managed().resources().face_group(fg_key) else {
                            return false;
                        };
                        if fg.num_faces != 0 && fg.index_buffer.graphics.is_none() {
                            return false;
                        }
                        next_fg = fg.next;
                    }
                }
            }
            Some((orig_mesh, planned_swaps, is_shared))
        };
        let Some((orig_mesh, planned_swaps, is_shared)) = preflight else {
            return false;
        };

        let tex = if let Some(cached) = self.gameplay_tick.cracked_glass_texture {
            cached
        } else {
            let installation = &self.installation;
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return false;
            };
            let Ok(loaded) = res.game_load_glass_texture(
                installation,
                CRACKED_GLASS_DIFFUSE,
                CRACKED_GLASS_ALPHA,
                CRACKED_GLASS_TEXTURE_FLAGS,
            ) else {
                return false;
            };
            self.gameplay_tick.cracked_glass_texture = Some(loaded);
            loaded
        };

        let mut material_map: Vec<(MaterialKey, MaterialKey)> = Vec::new();
        {
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return false;
            };
            for &(_, _, _, orig_material) in &planned_swaps {
                if material_map.iter().any(|&(orig, _)| orig == orig_material) {
                    continue;
                }
                let Ok(mat) = res.deform_create_material() else {
                    for &(_, created) in &material_map {
                        let _ = res.deform_release_material(created);
                    }
                    return false;
                };
                if res
                    .deform_set_material_copy(mat, Some(orig_material))
                    .is_err()
                    || res.game_set_material_texture(mat, Some(tex)).is_err()
                {
                    let _ = res.deform_release_material(mat);
                    for &(_, created) in &material_map {
                        let _ = res.deform_release_material(created);
                    }
                    return false;
                }
                material_map.push((orig_material, mat));
            }
        }
        let cracked_materials: Vec<MaterialKey> =
            material_map.iter().map(|&(_, created)| created).collect();
        let lookup_cracked = |orig: MaterialKey| -> MaterialKey {
            material_map
                .iter()
                .find_map(|&(o, c)| (o == orig).then_some(c))
                .expect("every planned original material has a cracked material clone")
        };

        let (saved_orig_mesh, saved_cracked_mesh, swaps) = if is_shared {
            let isolated = {
                let Some(res) = self.arena.loaded_visual_resources_mut() else {
                    return false;
                };
                let release_created =
                    |res: &mut crate::loaded_visual_resources::LoadedVisualResources| {
                        for &cm in &cracked_materials {
                            let _ = res.deform_release_material(cm);
                        }
                    };
                let Ok(cracked_mesh) = res.deform_create_empty_mesh() else {
                    release_created(res);
                    return false;
                };
                if res
                    .deform_duplicate_mesh(cracked_mesh, Some(orig_mesh))
                    .is_err()
                {
                    let _ = res.deform_release_mesh(cracked_mesh);
                    release_created(res);
                    return false;
                }
                let mut swaps = Vec::with_capacity(planned_swaps.len());
                for &(level_idx, fg_idx, _, orig_material) in &planned_swaps {
                    let dup_fg = res
                        .deform_mesh_lod(cracked_mesh, 0, level_idx)
                        .ok()
                        .flatten()
                        .and_then(|lvl| res.deform_lod_face_group(lvl, fg_idx).ok().flatten());
                    let Some(dup_fg) = dup_fg else {
                        let _ = res.deform_release_mesh(cracked_mesh);
                        release_created(res);
                        return false;
                    };
                    let cracked_mat = lookup_cracked(orig_material);
                    if res
                        .game_set_group_material(dup_fg, Some(cracked_mat))
                        .is_err()
                    {
                        let _ = res.deform_release_mesh(cracked_mesh);
                        release_created(res);
                        return false;
                    }
                    swaps.push(CrackedGlassGroupSwap {
                        level_idx,
                        face_group_idx: fg_idx,
                        face_group: dup_fg,
                        orig_material,
                        cracked_material: cracked_mat,
                    });
                }
                if res.retain_mesh_object(orig_mesh).is_err() {
                    let _ = res.deform_release_mesh(cracked_mesh);
                    release_created(res);
                    return false;
                }
                (cracked_mesh, swaps)
            };
            let (cracked_mesh, swaps) = isolated;
            if self
                .arena
                .set_frame_mesh(frame, Some(cracked_mesh), false)
                .is_err()
            {
                if let Some(res) = self.arena.loaded_visual_resources_mut() {
                    let _ = res.release_mesh_object(orig_mesh);
                    let _ = res.deform_release_mesh(cracked_mesh);
                    for &cm in &cracked_materials {
                        let _ = res.deform_release_material(cm);
                    }
                }
                return false;
            }
            (Some(orig_mesh), Some(cracked_mesh), swaps)
        } else {
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return false;
            };
            let mut swaps: Vec<CrackedGlassGroupSwap> = Vec::with_capacity(planned_swaps.len());
            let mut failed = false;
            for &(level_idx, fg_idx, orig_fg, orig_material) in &planned_swaps {
                if res.deform_retain_material(orig_material).is_err() {
                    failed = true;
                    break;
                }
                let cracked_mat = lookup_cracked(orig_material);
                if res
                    .game_set_group_material(orig_fg, Some(cracked_mat))
                    .is_err()
                {
                    let _ = res.deform_release_material(orig_material);
                    failed = true;
                    break;
                }
                swaps.push(CrackedGlassGroupSwap {
                    level_idx,
                    face_group_idx: fg_idx,
                    face_group: orig_fg,
                    orig_material,
                    cracked_material: cracked_mat,
                });
            }
            if failed {
                for swap in swaps.into_iter().rev() {
                    let _ = res.game_set_group_material(swap.face_group, Some(swap.orig_material));
                    let _ = res.deform_release_material(swap.orig_material);
                }
                for &cm in &cracked_materials {
                    let _ = res.deform_release_material(cm);
                }
                return false;
            }
            (None, None, swaps)
        };

        self.gameplay_tick
            .cracked_glass_frames
            .push(CrackedGlassRecord {
                frame,
                object,
                orig_mesh: saved_orig_mesh,
                cracked_mesh: saved_cracked_mesh,
                swaps,
                cracked_materials,
            });
        let _ = self.arena.set_frame_on(frame, 1);
        self.spawn_glass_shards(frame, burst_dir, GLASS_CRACK_CHIP_COUNT, true);
        self.gameplay_tick.pending_glass_shatter_sfx = true;
        true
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

        if let Some(pos) = self
            .gameplay_tick
            .cracked_glass_frames
            .iter()
            .position(|rec| rec.frame == frame)
        {
            let rec = self.gameplay_tick.cracked_glass_frames.swap_remove(pos);
            self.restore_cracked_glass_record(rec);
        }

        self.spawn_glass_shards(frame, burst_dir, GLASS_SHATTER_SHARD_COUNT, false);
        true
    }

    fn spawn_glass_shards(
        &mut self,
        frame: FrameKey,
        burst_dir: [f32; 3],
        count: usize,
        small_chips: bool,
    ) {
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

        for i in 0..count {
            let h0 = deform_hash_signed(i, seed_base);
            let h1 = deform_hash_signed(i, seed_base.wrapping_add(5));
            let h2 = deform_hash_signed(i, seed_base.wrapping_add(11));
            let h3 = deform_hash_signed(i, seed_base.wrapping_add(19));

            let spread = if small_chips { 0.08 } else { 0.22 };
            let vert_spread = if small_chips { 0.06 } else { 0.16 };
            let pos = flush_vec3([
                origin[0] + right[0] * (h0 * spread) + dir[0] * 0.05,
                origin[1] + h1 * vert_spread,
                origin[2] + right[2] * (h0 * spread) + dir[2] * 0.05,
            ]);
            let (fwd_spd, lat_spd, up_spd, half_size, lifetime_ms) = if small_chips {
                (
                    0.9 + (h2 * 0.5 + 0.5) * 1.8,
                    h0 * 1.2,
                    0.5 + (h1 * 0.5 + 0.5) * 1.4,
                    flush_pc24(0.015 + (h2 * 0.5 + 0.5) * 0.025),
                    600 + ((i as u32 * 53 + seed_base) % 501),
                )
            } else {
                (
                    1.4 + (h2 * 0.5 + 0.5) * 3.2,
                    h0 * 2.4,
                    0.8 + (h1 * 0.5 + 0.5) * 2.6,
                    flush_pc24(0.03 + (h2 * 0.5 + 0.5) * 0.06),
                    1200 + ((i as u32 * 53 + seed_base) % 1001),
                )
            };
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
    }

    pub(super) fn restore_cracked_glass_record(&mut self, rec: CrackedGlassRecord) {
        let frame_alive = self.arena.frame(rec.frame).is_ok()
            && self.arena.frame_object_resources(rec.frame).ok().flatten() == Some(rec.object);

        if let (Some(orig_mesh), Some(cracked_mesh)) = (rec.orig_mesh, rec.cracked_mesh) {
            if frame_alive {
                let _ = self.arena.set_frame_mesh(rec.frame, Some(orig_mesh), false);
            }
            if let Some(res) = self.arena.loaded_visual_resources_mut() {
                let _ = res.release_mesh_object(orig_mesh);
                let _ = res.deform_release_mesh(cracked_mesh);
                for cm in rec.cracked_materials {
                    let _ = res.deform_release_material(cm);
                }
            }
        } else if let Some(res) = self.arena.loaded_visual_resources_mut() {
            let object_alive = frame_alive && res.objects().object(rec.object).is_ok();
            for swap in rec.swaps {
                if object_alive {
                    let _ = res.game_set_group_material(swap.face_group, Some(swap.orig_material));
                }
                let _ = res.deform_release_material(swap.orig_material);
            }
            for cm in rec.cracked_materials {
                let _ = res.deform_release_material(cm);
            }
        }
    }

    pub(super) fn restore_cracked_glass_frames(&mut self) {
        let cracked = std::mem::take(&mut self.gameplay_tick.cracked_glass_frames);
        for rec in cracked {
            self.restore_cracked_glass_record(rec);
        }
        if let Some(tex) = self.gameplay_tick.cracked_glass_texture.take() {
            if let Some(res) = self.arena.loaded_visual_resources_mut() {
                let _ = res.release_cpu_texture(tex);
            }
        }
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
        self.restore_cracked_glass_frames();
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
            let _ = self.crack_or_shatter_glass_frame(glass_frame, aim_dir, false);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        find_test_child, four_ds_with_material, mesh_frame_bytes, open_gameplay_test_session,
        spawn_dummy_actor, spawn_model_actor, TestFixture,
    };
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;

    fn make_test_bmp(value: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 58];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&58u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&1u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&1u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        bytes[54..57].fill(value);
        bytes
    }

    fn spawn_cached_car_actor(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        cache_name: &[u8],
        pos: [f32; 3],
    ) -> (ActorReferenceId, FrameKey) {
        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        assert_eq!(
            session
                .caches
                .open_static_model(
                    &mut session.arena,
                    &session.installation,
                    model,
                    cache_name,
                    &mut session.cache_memory,
                )
                .unwrap(),
            0
        );
        let frame = model.root();
        session.arena.link_frame(frame, Some(sector), 0).unwrap();
        session.arena.set_frame_position(frame, pos).unwrap();
        session
            .arena
            .set_frame_direction(frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.set_frame_on(frame, 1).unwrap();
        session.arena.update_frame(frame).unwrap();
        session.arena.scene_add_frame(scene, frame).unwrap();
        session.arena.release(frame).unwrap();
        let frame_ref = session.arena.lookup_reference(frame);
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(4);
        let base = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        base.frame = Some(frame_ref);
        base.set_pos(pos);
        base.set_dir([0.0, 0.0, 1.0]);
        (actor, frame)
    }

    fn frame_lod0_mesh_and_material(
        session: &MissionLoadSession,
        frame: FrameKey,
    ) -> (MeshObjectKey, MaterialKey) {
        let object = session
            .arena
            .frame_object_resources(frame)
            .unwrap()
            .unwrap();
        let res = session.arena.loaded_visual_resources().unwrap();
        let mesh = res.object_mesh(object).unwrap().unwrap();
        let level = res.deform_mesh_lod(mesh, 0, 0).unwrap().unwrap();
        let group = res.deform_lod_face_group(level, 0).unwrap().unwrap();
        let mat = res.deform_face_group_material(group).unwrap().unwrap();
        (mesh, mat)
    }

    #[test]
    fn m67_two_stage_crack_before_shatter_isolates_shared_meshes_with_zero_leaks() {
        let fixture = TestFixture::new("m67-crack-glass-shared");
        let pane_verts = [[-0.3, 0.0, 0.2], [0.3, 0.0, 0.2], [0.0, 0.4, 0.0]];
        let pane_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[mesh_frame_bytes(
            0,
            [0.0, 1.0, 0.8],
            b"WINDOW_F",
            &pane_verts,
            &pane_tris,
            None,
        )]);
        fixture.write("Models/SharedGlassCar.4ds", &car_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(210));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(128));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let (_car_a, frame_a) =
            spawn_cached_car_actor(&mut session, scene, b"SharedGlassCar.i3d", [2.0, 0.0, 4.0]);
        let (_car_b, frame_b) =
            spawn_cached_car_actor(&mut session, scene, b"SharedGlassCar.i3d", [8.0, 0.0, 4.0]);

        let win_a = find_test_child(&session.arena, frame_a, b"WINDOW_F");
        let win_b = find_test_child(&session.arena, frame_b, b"WINDOW_F");

        let (orig_mesh_a, orig_mat_a) = frame_lod0_mesh_and_material(&session, win_a);
        let (orig_mesh_b, orig_mat_b) = frame_lod0_mesh_and_material(&session, win_b);
        assert_eq!(orig_mesh_a, orig_mesh_b);
        assert_eq!(orig_mat_a, orig_mat_b);
        assert!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .mesh_object_references(orig_mesh_a)
                .unwrap()
                >= 2
        );

        // Stage 1: first hit cracks Car A's windshield, keeping it ON and isolating its mesh.
        assert!(session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false));
        assert!(
            session.arena.graph.frame_is_on(win_a).unwrap(),
            "Stage 1 cracked glass must keep frame ON"
        );
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);
        assert!(session.gameplay_tick.shattered_glass_frames.is_empty());
        assert_eq!(
            session.gameplay_tick_state().glass_shards().len(),
            GLASS_CRACK_CHIP_COUNT
        );
        assert!(session.take_glass_shatter_audio_trigger());

        let cracked_tex = session
            .gameplay_tick
            .cracked_glass_texture
            .expect("2ft19r.bmp cracked glass texture must be cached");
        let (cracked_mesh_a, cracked_mat_a) = frame_lod0_mesh_and_material(&session, win_a);
        assert_ne!(
            cracked_mesh_a, orig_mesh_a,
            "shared mesh must be isolated into a private MeshObject before swapping material"
        );
        assert_ne!(cracked_mat_a, orig_mat_a);
        {
            let res = session.arena.loaded_visual_resources().unwrap();
            let mat = res
                .objects()
                .managed()
                .resources()
                .material(cracked_mat_a)
                .unwrap();
            assert_eq!(mat.texture, Some(cracked_tex));
            assert_ne!(
                mat.flags & 0x4000_0000,
                0,
                "cracked glass material must preserve alpha-texture flag for 2ft19r+.bmp cutout"
            );
        }

        // Sibling Car B sharing the original cached model must remain completely unaffected.
        let (after_mesh_b, after_mat_b) = frame_lod0_mesh_and_material(&session, win_b);
        assert_eq!(after_mesh_b, orig_mesh_b);
        assert_eq!(after_mat_b, orig_mat_b);
        assert!(session.arena.graph.frame_is_on(win_b).unwrap());

        // Stage 2: second hit shatters Car A's windshield (hides frame + full 20-shard burst).
        assert!(session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false));
        assert!(
            !session.arena.graph.frame_is_on(win_a).unwrap(),
            "Stage 2 shattered glass must hide frame"
        );
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert_eq!(
            session.gameplay_tick.shattered_glass_frames,
            vec![(win_a, 1)]
        );
        assert_eq!(
            session.gameplay_tick_state().glass_shards().len(),
            GLASS_CRACK_CHIP_COUNT + GLASS_SHATTER_SHARD_COUNT
        );
        assert!(session.take_glass_shatter_audio_trigger());
        assert!(
            !session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false),
            "already shattered glass must return false"
        );

        // Crack Car B too, then verify restore_shattered_glass_frames restores both cars & zero leaks.
        assert!(session.crack_or_shatter_glass_frame(win_b, [0.0, 0.0, 1.0], false));
        assert!(session.arena.graph.frame_is_on(win_b).unwrap());
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);

        session.restore_shattered_glass_frames();
        assert!(session.arena.graph.frame_is_on(win_a).unwrap());
        assert!(session.arena.graph.frame_is_on(win_b).unwrap());
        assert_eq!(
            frame_lod0_mesh_and_material(&session, win_a),
            (orig_mesh_a, orig_mat_a)
        );
        assert_eq!(
            frame_lod0_mesh_and_material(&session, win_b),
            (orig_mesh_b, orig_mat_b)
        );
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert!(session.gameplay_tick.cracked_glass_texture.is_none());
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0,
            "restore_shattered_glass_frames must release cached 2ft19r.bmp texture cleanly"
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn m67_crash_thresholds_crack_on_moderate_and_shatter_on_severe_impact() {
        let fixture = TestFixture::new("m67-crash-glass-thresholds");
        let pane_verts = [[-0.3, 0.0, 0.2], [0.3, 0.0, 0.2], [0.0, 0.4, 0.0]];
        let pane_tris = [[0, 1, 2]];
        let car_4ds = four_ds_with_material(&[
            mesh_frame_bytes(
                0,
                [0.0, 1.0, 0.8],
                b"WINDOW_F",
                &pane_verts,
                &pane_tris,
                None,
            ),
            mesh_frame_bytes(
                0,
                [-0.7, 1.0, 0.0],
                b"WINDOW_L",
                &pane_verts,
                &pane_tris,
                None,
            ),
        ]);
        fixture.write("Models/CrashGlassCar.4ds", &car_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(190));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(110));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let (_car, car_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/CrashGlassCar.4ds",
            [1.5, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        session.game_inline.set_player(Some(player));

        let windshield = find_test_child(&session.arena, car_frame, b"WINDOW_F");
        let side_win = find_test_child(&session.arena, car_frame, b"WINDOW_L");

        // Moderate crash (6.5 < 8.0 <= 12.5) cracks windshield first (stays ON).
        session.handle_car_crash_m42(car_frame, 8.0, None);
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session
            .gameplay_tick
            .cracked_glass_frames
            .iter()
            .any(|rec| rec.frame == windshield));

        // Second moderate crash shatters the already-cracked windshield.
        session.handle_car_crash_m42(car_frame, 8.0, None);
        assert!(!session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session.arena.graph.frame_is_on(side_win).unwrap());

        // Severe crash (> 12.5) immediately shatters the remaining intact side window.
        session.handle_car_crash_m42(car_frame, 14.0, None);
        assert!(!session.arena.graph.frame_is_on(side_win).unwrap());

        session.release_gameplay_tick_host().unwrap();
        assert!(session.arena.graph.frame_is_on(windshield).unwrap());
        assert!(session.arena.graph.frame_is_on(side_win).unwrap());
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    fn multi_lod_multi_group_glass_4ds() -> Vec<u8> {
        let make_mat = |diffuse_r: f32| -> Vec<u8> {
            let mut m = Vec::new();
            m.extend(0u32.to_le_bytes()); // flags
            for v in [1.0f32, 1.0, 1.0, diffuse_r, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
                m.extend(v.to_le_bytes());
            }
            m.push(0); // empty texture name
            m
        };
        let verts = [
            [-0.3f32, 0.0, 0.2],
            [0.3, 0.0, 0.2],
            [0.0, 0.4, 0.0],
            [0.3, 0.4, 0.0],
        ];
        let mut frame = vec![1u8, 0u8, 0u8, 0u8]; // Mesh, plain visual
        frame.extend(0u16.to_le_bytes()); // parent = 0
        for v in [0.0f32, 1.0, 0.8, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            frame.extend(v.to_le_bytes());
        }
        frame.push(0x11); // visible/on
        frame.push(b"WINDOW_F".len() as u8);
        frame.extend_from_slice(b"WINDOW_F");
        frame.push(0); // properties
        frame.extend(0u16.to_le_bytes()); // instance_id = 0
        frame.push(2); // 2 LODs
        for distance in [0.0f32, 15.0f32] {
            frame.extend(distance.to_le_bytes());
            frame.extend((verts.len() as u16).to_le_bytes());
            for v in verts {
                for c in [v[0], v[1], v[2], 0.0, 1.0, 0.0, 0.0, 0.0] {
                    frame.extend(c.to_le_bytes());
                }
            }
            frame.push(2); // 2 face groups per LOD using materials 1 and 2
            for (tri, mat_id) in [([0u16, 1, 2], 1u16), ([1u16, 3, 2], 2u16)] {
                frame.extend(1u16.to_le_bytes()); // 1 triangle
                for idx in tri {
                    frame.extend(idx.to_le_bytes());
                }
                frame.extend(mat_id.to_le_bytes());
            }
        }
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(2u16.to_le_bytes()); // 2 distinct glass materials
        bytes.extend(make_mat(0.8));
        bytes.extend(make_mat(0.5));
        bytes.extend(1u16.to_le_bytes()); // 1 frame
        bytes.extend(frame);
        bytes.push(0); // LoadAnimCount
        bytes
    }

    fn frame_all_lod_group_materials(
        session: &MissionLoadSession,
        frame: FrameKey,
    ) -> (MeshObjectKey, Vec<(u32, u32, MaterialKey)>) {
        let object = session
            .arena
            .frame_object_resources(frame)
            .unwrap()
            .unwrap();
        let res = session.arena.loaded_visual_resources().unwrap();
        let mesh = res.object_mesh(object).unwrap().unwrap();
        let lod_count = res.deform_mesh_lod_count(mesh, 0).unwrap();
        let mut out = Vec::new();
        for lod_idx in 0..lod_count {
            let level = res.deform_mesh_lod(mesh, 0, lod_idx).unwrap().unwrap();
            let mut fg_idx = 0u32;
            while let Some(fg) = res.deform_lod_face_group(level, fg_idx).unwrap() {
                let mat = res.deform_face_group_material(fg).unwrap().unwrap();
                out.push((lod_idx, fg_idx, mat));
                fg_idx += 1;
            }
        }
        (mesh, out)
    }

    #[test]
    fn stage1_cracked_multi_lod_multi_group_glass_restores_cleanly_on_vehicle_repair() {
        let fixture = TestFixture::new("m67-crack-multi-lod-repair");
        let car_4ds = multi_lod_multi_group_glass_4ds();
        fixture.write("Models/MultiLodGlassCar.4ds", &car_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(210));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(128));

        let (mut session, scene, _cam) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        // 1. Shared cached car pair: cracking Car A swaps all 2 LODs x 2 face groups on an
        //    isolated mesh, leaving sibling Car B pristine; repairing Car A restores everything.
        let (car_a, frame_a) = spawn_cached_car_actor(
            &mut session,
            scene,
            b"MultiLodGlassCar.i3d",
            [2.0, 0.0, 4.0],
        );
        let (_car_b, frame_b) = spawn_cached_car_actor(
            &mut session,
            scene,
            b"MultiLodGlassCar.i3d",
            [8.0, 0.0, 4.0],
        );
        let win_a = find_test_child(&session.arena, frame_a, b"WINDOW_F");
        let win_b = find_test_child(&session.arena, frame_b, b"WINDOW_F");

        let (orig_mesh_a, orig_mats_a) = frame_all_lod_group_materials(&session, win_a);
        let (orig_mesh_b, orig_mats_b) = frame_all_lod_group_materials(&session, win_b);
        assert_eq!(orig_mesh_a, orig_mesh_b);
        assert_eq!(orig_mats_a.len(), 4);
        assert_eq!(orig_mats_a, orig_mats_b);

        assert!(session.crack_or_shatter_glass_frame(win_a, [0.0, 0.0, 1.0], false));
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);
        assert_eq!(session.gameplay_tick.cracked_glass_frames[0].swaps.len(), 4);
        assert_eq!(
            session.gameplay_tick.cracked_glass_frames[0]
                .cracked_materials
                .len(),
            2
        );

        let cracked_tex = session
            .gameplay_tick
            .cracked_glass_texture
            .expect("cracked glass texture cached");
        let (cracked_mesh_a, cracked_mats_a) = frame_all_lod_group_materials(&session, win_a);
        assert_ne!(cracked_mesh_a, orig_mesh_a);
        assert_eq!(cracked_mats_a.len(), 4);
        for (&(_, _, orig_m), &(_, _, cracked_m)) in orig_mats_a.iter().zip(&cracked_mats_a) {
            assert_ne!(cracked_m, orig_m);
            let mat = session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .objects()
                .managed()
                .resources()
                .material(cracked_m)
                .unwrap();
            assert_eq!(mat.texture, Some(cracked_tex));
        }
        // Sibling Car B must remain completely untouched across all LODs and face groups.
        assert_eq!(
            frame_all_lod_group_materials(&session, win_b),
            (orig_mesh_b, orig_mats_b)
        );

        // Vehicle repair must restore Stage-1 cracked glass cleanly and drop unused texture.
        session.repair_script_car(car_a);
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert!(session.gameplay_tick.cracked_glass_texture.is_none());
        assert_eq!(
            frame_all_lod_group_materials(&session, win_a),
            (orig_mesh_a, orig_mats_a)
        );
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0
        );

        // 2. Unshared car (in-place multi-LOD/multi-group material swap) -> vehicle repair.
        let (unshared_car, unshared_frame, _) = spawn_model_actor(
            &mut session,
            scene,
            4,
            "Models/MultiLodGlassCar.4ds",
            [14.0, 0.0, 4.0],
            [0.0, 0.0, 1.0],
        );
        let win_u = find_test_child(&session.arena, unshared_frame, b"WINDOW_F");
        let (orig_mesh_u, orig_mats_u) = frame_all_lod_group_materials(&session, win_u);
        assert_eq!(orig_mats_u.len(), 4);

        assert!(session.crack_or_shatter_glass_frame(win_u, [0.0, 0.0, 1.0], false));
        assert_eq!(session.gameplay_tick.cracked_glass_frames.len(), 1);
        assert!(session.gameplay_tick.cracked_glass_frames[0]
            .orig_mesh
            .is_none());
        assert_eq!(session.gameplay_tick.cracked_glass_frames[0].swaps.len(), 4);
        let (after_mesh_u, cracked_mats_u) = frame_all_lod_group_materials(&session, win_u);
        assert_eq!(after_mesh_u, orig_mesh_u);
        for (&(_, _, orig_m), &(_, _, cracked_m)) in orig_mats_u.iter().zip(&cracked_mats_u) {
            assert_ne!(cracked_m, orig_m);
        }

        session.repair_script_car(unshared_car);
        assert!(session.gameplay_tick.cracked_glass_frames.is_empty());
        assert!(session.gameplay_tick.cracked_glass_texture.is_none());
        assert_eq!(
            frame_all_lod_group_materials(&session, win_u),
            (orig_mesh_u, orig_mats_u)
        );
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0
        );

        session.release_gameplay_tick_host().unwrap();
        assert_eq!(
            *session.gameplay_tick_state(),
            GameplaySessionState::default()
        );
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
