//! Scene gameplay initialization, fallback spawn pose selection, and player animation blending.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    // ========================================================================
    // Milestone 43: Lost Heaven Grand Prix Racing Championship
    // ========================================================================

    pub(super) fn ensure_initialized_from_scene(&mut self) -> Result<(), String> {
        if self.gameplay_tick.initialized_from_scene {
            return Ok(());
        }
        let scene = self.scene().ok().flatten();
        let active_camera = scene.and_then(|s| self.arena.scene_active_camera(s).ok().flatten());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);
        self.initialize_gameplay_from_scene(scene, active_camera, player_actor, player_frame)
    }

    pub(super) fn resolve_gameplay_player_actor(&self) -> Option<ActorReferenceId> {
        if let Some(player) = self.game_inline.get_player() {
            return Some(player);
        }
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for slot in world.source(ActorSource::Primary).iter().rev() {
                let Some(actor) = *slot else {
                    continue;
                };
                if let Ok(state) = world.state(actor) {
                    if state.vtable == ActorVtable::Player || state.actor_type() == ACTOR_PLAYER {
                        return Some(actor);
                    }
                }
            }
        }
        self.freeride_setup.player()
    }

    pub(in crate::mission_load_session) fn resolve_live_actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Option<FrameKey> {
        let loader = self.loader.as_ref()?;
        let frame_ref = loader.content.actors.world.state(actor).ok()?.frame?;
        let key = FrameKey(frame_ref.identity());
        if self.arena.lookup_reference(key) == frame_ref && self.arena.frame(key).is_ok() {
            Some(key)
        } else {
            None
        }
    }

    pub(super) fn resolve_gameplay_player_frame(
        &self,
        player_actor: Option<ActorReferenceId>,
    ) -> Option<FrameKey> {
        if let Some(actor) = player_actor {
            if let Some(frame) = self.resolve_live_actor_frame(actor) {
                return Some(frame);
            }
        }
        if let Some(frame) = self.camera_runtime.player_frame() {
            if self.arena.frame(frame).is_ok() {
                return Some(frame);
            }
        }
        None
    }

    pub(super) fn detect_initial_car(
        &self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
    ) -> Option<ActorReferenceId> {
        let loader = self.loader.as_ref()?;
        let world = &loader.content.actors.world;
        if let Some(actor) = player_actor {
            if let Ok(human) = world.human(actor) {
                if let Some(car_actor) = human.car() {
                    if self.resolve_live_actor_frame(car_actor).is_some() {
                        return Some(car_actor);
                    }
                }
            }
        }
        // Also detect if Tommy's frame is already parented to a car actor's frame.
        if let Some(pframe) = player_frame {
            if let Ok(links) = self.arena.links(pframe) {
                if let Some(parent) = links.parent {
                    for source in [ActorSource::Primary, ActorSource::Static] {
                        for slot in world.source(source) {
                            let Some(actor) = *slot else {
                                continue;
                            };
                            let Ok(state) = world.state(actor) else {
                                continue;
                            };
                            if !matches!(state.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                                continue;
                            }
                            if self.resolve_live_actor_frame(actor) == Some(parent) {
                                return Some(actor);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub(super) fn horizontal_clearance_m(&self, eye_pos: [f32; 3], yaw: f32) -> f32 {
        let (sin_y, cos_y) = yaw.sin_cos();
        let probe_to = [
            flush_pc24(eye_pos[0] + sin_y * FALLBACK_SIGHTLINE_PROBE_DIST_M),
            flush_pc24(eye_pos[1]),
            flush_pc24(eye_pos[2] + cos_y * FALLBACK_SIGHTLINE_PROBE_DIST_M),
        ];
        match self.raycast_static_fraction(eye_pos, probe_to) {
            Some(frac) => (frac.clamp(0.0, 1.0)) * FALLBACK_SIGHTLINE_PROBE_DIST_M,
            None => FALLBACK_SIGHTLINE_PROBE_DIST_M,
        }
    }

    /// Keeps `preferred_yaw` when it has at least `3.0 m` of horizontal static
    /// collision clearance; otherwise (or when `preferred_yaw` is `None`),
    /// picks the compass direction (`0..8`) with the longest clearance.
    pub(super) fn pick_open_sightline_yaw(
        &self,
        eye_pos: [f32; 3],
        preferred_yaw: Option<f32>,
    ) -> f32 {
        let mut best_yaw = 0.0_f32;
        let mut best_clearance = -1.0_f32;
        if let Some(pref) = preferred_yaw {
            let wrapped = wrap_angle(pref);
            let clearance = self.horizontal_clearance_m(eye_pos, wrapped);
            if clearance >= FALLBACK_SIGHTLINE_MIN_CLEARANCE_M {
                return wrapped;
            }
            best_yaw = wrapped;
            best_clearance = clearance;
        }
        for i in 0..8 {
            let candidate = wrap_angle((i as f32) * (TAU / 8.0));
            let clearance = self.horizontal_clearance_m(eye_pos, candidate);
            if clearance > best_clearance {
                best_clearance = clearance;
                best_yaw = candidate;
            }
        }
        best_yaw
    }

    /// Deterministic, original-scene-grounded spawn fallback priority chain for
    /// scenes where `player_actor` is `None`:
    /// 1. `Tommy*` / `Player*` human or entity actor frame with finite non-origin position
    ///    (preferring interior sectors when present).
    /// 2. Scene's active camera or named `"camera"` / `"cam"` / `"intro"` camera frame
    ///    (gated to non-retained interior sectors when the scene has prepared interior sectors).
    /// 3. Interior `poloha playera*` dummy frames or live human/entity, car, named interior
    ///    gameplay detector, or other non-`EnergyMeter` actor inside an interior sector.
    /// 4. Densest prepared interior sector centroid (component-wise median of direct
    ///    child frames & lights) with ground snap and open-sightline yaw.
    /// 5. Exterior live actor/detector fallback (or all actors when 0 interior sectors).
    /// 6. Last-resort default `[10.0, 5.0, 10.0]`.
    pub(super) fn resolve_fallback_spawn_pose(
        &mut self,
        scene: Option<SceneKey>,
        active_camera: Option<CameraKey>,
    ) -> FallbackSpawnPose {
        let interior_sectors = scene
            .map(|scene_key| collect_prepared_interior_sectors(&self.arena, scene_key))
            .unwrap_or_default();
        let has_road_network = self
            .roads
            .network()
            .is_some_and(|net| !net.nodes.is_empty() || !net.links.is_empty());
        let prefer_interior_sectors = !interior_sectors.is_empty() && !has_road_network;

        // Collect live mission actors deterministically across Primary / Active / Static.
        let mut live_actors: Vec<(ActorVtable, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Active,
                ActorSource::Static,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    live_actors.push((state.vtable, frame));
                }
            }
        }

        // Tier 1: `Tommy*` / `Player*` human/entity actor frame with finite non-origin position.
        let mut best_tommy: Option<(u8, [f32; 3], [f32; 3])> = None;
        for &(vtable, frame) in &live_actors {
            if !matches!(
                vtable,
                ActorVtable::Human | ActorVtable::Entity | ActorVtable::Player
            ) {
                continue;
            }
            if !frame_name_is_tommy_or_player(actor_frame_name(&self.arena, frame)) {
                continue;
            }
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            if !is_valid_non_origin_pos(pos) {
                continue;
            }
            let in_interior = if prefer_interior_sectors {
                scene.is_some_and(|scene_key| {
                    is_frame_inside_interior_sector(&mut self.arena, scene_key, frame, pos)
                })
            } else {
                true
            };
            let dir = self
                .arena
                .frame_world_direction(frame)
                .map(sanitize_direction)
                .unwrap_or([0.0, 0.0, 1.0]);
            let is_on = self.arena.graph.frame_is_on(frame).unwrap_or(false);
            let prio = (u8::from(!in_interior) << 1) | u8::from(!is_on);
            if best_tommy.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                best_tommy = Some((prio, pos, dir));
                if prio == 0 {
                    break;
                }
            }
        }
        if let Some((_, pos, dir)) = best_tommy {
            let ground_y = self.query_ground_height(pos);
            let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
            let eye_pos = [
                anchor_pos[0],
                flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                anchor_pos[2],
            ];
            let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
            return FallbackSpawnPose {
                anchor_pos,
                yaw,
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset: FREE_CAM_HUMAN_FWD_OFFSET_M,
            };
        }

        // Tier 2a: scene's active camera if finite, non-origin, not the LS3D
        // default editor camera sentinel `[10.0, 5.0, 10.0]`, and (when the
        // scene has prepared interior sectors) located inside an interior sector.
        let mut best_camera: Option<([f32; 3], [f32; 3])> = None;
        if let Some(cam) = active_camera {
            let cam_frame = cam.frame();
            if !frame_name_is_energy_meter(actor_frame_name(&self.arena, cam_frame)) {
                if let Ok(pos) = self.arena.frame_world_position(cam_frame) {
                    if is_valid_non_origin_pos(pos)
                        && !is_default_editor_camera_pos(pos)
                        && (!prefer_interior_sectors
                            || scene.is_some_and(|scene_key| {
                                is_inside_interior_sector(&mut self.arena, scene_key, pos)
                            }))
                    {
                        let dir = self
                            .arena
                            .frame_world_direction(cam_frame)
                            .map(sanitize_direction)
                            .unwrap_or([0.0, 0.0, 1.0]);
                        best_camera = Some((pos, dir));
                    }
                }
            }
        }

        // Tier 2b: named `"camera"` / `"kamera"` / `"cam"` / `"intro"` camera frame
        // or other `FrameKind::Camera` in the scene graph (gated to interior
        // sectors when `prefer_interior_sectors` is `true`).
        if best_camera.is_none() {
            if let Some(scene_key) = scene {
                let mut stack = vec![scene_key.root()];
                if let Ok(scene_obj) = self.arena.scene(scene_key) {
                    for &sector in &scene_obj.sectors {
                        stack.push(sector.frame());
                    }
                }
                for &sector in &interior_sectors {
                    stack.push(sector.frame());
                }
                let mut visited = std::collections::HashSet::<u32>::new();
                let mut visits = 0usize;
                let mut best_scene_cam: Option<(u8, [f32; 3], [f32; 3])> = None;

                while let Some(key) = stack.pop() {
                    if visits >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    if !visited.insert(key.0) {
                        continue;
                    }
                    visits += 1;

                    if let Ok(links) = self.arena.links(key) {
                        if let Some(next) = links.next {
                            stack.push(next);
                        }
                        if let Some(child) = links.child {
                            stack.push(child);
                        }
                    }

                    let Ok(kind) = self.arena.state(key).map(|st| st.kind) else {
                        continue;
                    };
                    let is_camera_kind = kind == FrameKind::Camera;
                    let name = actor_frame_name(&self.arena, key);
                    if frame_name_is_energy_meter(name) {
                        continue;
                    }
                    let is_named_cam = frame_name_is_camera_or_intro(name, is_camera_kind);
                    if !is_camera_kind && !is_named_cam {
                        continue;
                    }

                    let Ok(pos) = self.arena.frame_world_position(key) else {
                        continue;
                    };
                    if !is_valid_non_origin_pos(pos) || is_default_editor_camera_pos(pos) {
                        continue;
                    }
                    if prefer_interior_sectors
                        && !is_inside_interior_sector(&mut self.arena, scene_key, pos)
                    {
                        continue;
                    }
                    let dir = self
                        .arena
                        .frame_world_direction(key)
                        .map(sanitize_direction)
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let prio: u8 = match (is_camera_kind, is_named_cam) {
                        (true, true) => 0,
                        (false, true) => 1,
                        (true, false) => 2,
                        (false, false) => continue,
                    };
                    if best_scene_cam.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                        best_scene_cam = Some((prio, pos, dir));
                        if prio == 0 {
                            break;
                        }
                    }
                }
                if let Some((_, pos, dir)) = best_scene_cam {
                    best_camera = Some((pos, dir));
                }
            }
        }

        if let Some((cam_pos, cam_dir)) = best_camera {
            let (anchor_pos, eye_height) = match self.query_ground_hit_y(cam_pos) {
                Some(hit_y) if (0.3..=2.8).contains(&(cam_pos[1] - hit_y)) => (
                    [flush_pc24(cam_pos[0]), hit_y, flush_pc24(cam_pos[2])],
                    flush_pc24(cam_pos[1] - hit_y),
                ),
                _ => (flush_vec3(cam_pos), 0.0),
            };
            return FallbackSpawnPose {
                anchor_pos,
                yaw: yaw_from_direction(cam_dir),
                pitch: pitch_from_direction(cam_dir),
                eye_height,
                forward_offset: 0.0,
            };
        }

        // Tier 3a (interior scenes): check `poloha playera*` dummy frames inside
        // prepared interior sectors before generic interior actors/detectors.
        if prefer_interior_sectors {
            if let Some(scene_key) = scene {
                let mut stack = vec![scene_key.root()];
                if let Ok(scene_obj) = self.arena.scene(scene_key) {
                    for &sector in &scene_obj.sectors {
                        stack.push(sector.frame());
                    }
                }
                for &sector in &interior_sectors {
                    stack.push(sector.frame());
                }
                let mut visited = std::collections::HashSet::<u32>::new();
                let mut visits = 0usize;
                let mut best_dummy: Option<(u8, [f32; 3], [f32; 3])> = None;

                while let Some(key) = stack.pop() {
                    if visits >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    if !visited.insert(key.0) {
                        continue;
                    }
                    visits += 1;

                    if let Ok(links) = self.arena.links(key) {
                        if let Some(next) = links.next {
                            stack.push(next);
                        }
                        if let Some(child) = links.child {
                            stack.push(child);
                        }
                    }

                    let Ok(kind) = self.arena.state(key).map(|st| st.kind) else {
                        continue;
                    };
                    if matches!(kind, FrameKind::Sector | FrameKind::Camera) {
                        continue;
                    }
                    let name = actor_frame_name(&self.arena, key);
                    if !frame_name_is_player_spawn_dummy(name) {
                        continue;
                    }
                    let Ok(pos) = self.arena.frame_world_position(key) else {
                        continue;
                    };
                    if !is_valid_non_origin_pos(pos)
                        || !is_frame_inside_interior_sector(&mut self.arena, scene_key, key, pos)
                    {
                        continue;
                    }
                    let dir = self
                        .arena
                        .frame_world_direction(key)
                        .map(sanitize_direction)
                        .unwrap_or([0.0, 0.0, 1.0]);
                    let is_on = self.arena.graph.frame_is_on(key).unwrap_or(false);
                    let prio = u8::from(!is_on);
                    if best_dummy.is_none_or(|(best_prio, _, _)| prio < best_prio) {
                        best_dummy = Some((prio, pos, dir));
                        if prio == 0 {
                            break;
                        }
                    }
                }

                if let Some((_, pos, dir)) = best_dummy {
                    let ground_y = self.query_ground_height(pos);
                    let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
                    let eye_pos = [
                        anchor_pos[0],
                        flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                        anchor_pos[2],
                    ];
                    let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
                    return FallbackSpawnPose {
                        anchor_pos,
                        yaw,
                        pitch: 0.0,
                        eye_height: FREE_CAM_EYE_HEIGHT_M,
                        forward_offset: 0.0,
                    };
                }
            }
        }

        // Tier 3b: live human/entity, car, named interior gameplay detector, or
        // first finite non-origin detector/actor not named `"EnergyMeter"`.
        // When `prefer_interior_sectors` is `true`, actors inside a non-retained
        // interior sector strictly take precedence over `Primary sector` actors.
        let mut best_interior: Option<(u8, ActorVtable, [f32; 3], [f32; 3])> = None;
        let mut best_exterior: Option<(u8, ActorVtable, [f32; 3], [f32; 3])> = None;
        for &(vtable, frame) in &live_actors {
            let name = actor_frame_name(&self.arena, frame);
            if frame_name_is_energy_meter(name) {
                continue;
            }
            let is_interior_det =
                vtable == ActorVtable::Detector && frame_name_is_interior_detector(name);
            let is_on = self.arena.graph.frame_is_on(frame).unwrap_or(false);
            let prio: u8 = match vtable {
                ActorVtable::Human | ActorVtable::Entity => {
                    if is_on {
                        0
                    } else {
                        1
                    }
                }
                ActorVtable::Car | ActorVtable::CarEx => {
                    if is_on {
                        2
                    } else {
                        3
                    }
                }
                ActorVtable::Detector if is_interior_det => 4,
                ActorVtable::Detector => 5,
                _ => 6,
            };
            let Ok(pos) = self.arena.frame_world_position(frame) else {
                continue;
            };
            if !is_valid_non_origin_pos(pos) {
                continue;
            }
            let in_interior = prefer_interior_sectors
                && scene.is_some_and(|scene_key| {
                    is_frame_inside_interior_sector(&mut self.arena, scene_key, frame, pos)
                });
            let slot = if in_interior {
                &mut best_interior
            } else {
                &mut best_exterior
            };
            if slot.is_some_and(|(best_prio, _, _, _)| prio >= best_prio) {
                continue;
            }
            let dir = self
                .arena
                .frame_world_direction(frame)
                .map(sanitize_direction)
                .unwrap_or([0.0, 0.0, 1.0]);
            *slot = Some((prio, vtable, pos, dir));
            if prio == 0 && (in_interior || !prefer_interior_sectors) {
                break;
            }
        }
        if let Some((_, vtable, pos, dir)) = best_interior {
            let ground_y = self.query_ground_height(pos);
            let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
            let eye_pos = [
                anchor_pos[0],
                flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                anchor_pos[2],
            ];
            let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
            let forward_offset = if matches!(vtable, ActorVtable::Human | ActorVtable::Entity) {
                FREE_CAM_HUMAN_FWD_OFFSET_M
            } else {
                0.0
            };
            return FallbackSpawnPose {
                anchor_pos,
                yaw,
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset,
            };
        }

        // Tier 3.5: Densest prepared interior sector centroid (component-wise
        // median of direct child frames & lights), snapped to floor height with
        // an open-sightline yaw among 8 compass directions.
        if prefer_interior_sectors {
            let mut scored_sectors: Vec<(usize, usize, usize, SectorKey)> =
                Vec::with_capacity(interior_sectors.len());
            for &sector in &interior_sectors {
                let mut direct_children = 0usize;
                let mut child = self.arena.links(sector.frame()).ok().and_then(|l| l.child);
                let mut guard = 0usize;
                while let Some(c) = child {
                    if guard >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    guard += 1;
                    direct_children += 1;
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
                let light_count = self.arena.sector_light_count(sector).unwrap_or(0);
                let score = direct_children.saturating_add(light_count);
                scored_sectors.push((score, direct_children, light_count, sector));
            }
            scored_sectors.sort_by_key(|a| std::cmp::Reverse((a.0, a.1, a.2)));

            for &(_, _, _, sector) in &scored_sectors {
                let mut member_frames: Vec<FrameKey> = Vec::new();
                let mut child = self.arena.links(sector.frame()).ok().and_then(|l| l.child);
                let mut guard = 0usize;
                while let Some(c) = child {
                    if guard >= MAX_LOOKUP_VISITS {
                        break;
                    }
                    guard += 1;
                    member_frames.push(c);
                    child = self.arena.links(c).ok().and_then(|l| l.next);
                }
                if let Ok(lights) = self.arena.sector_lights_of(sector) {
                    member_frames.extend_from_slice(lights);
                }

                let mut xs = Vec::new();
                let mut ys = Vec::new();
                let mut zs = Vec::new();
                for frame in member_frames {
                    if frame_name_is_energy_meter(actor_frame_name(&self.arena, frame)) {
                        continue;
                    }
                    if let Ok(pos) = self.arena.frame_world_position(frame) {
                        if is_valid_non_origin_pos(pos) {
                            xs.push(pos[0]);
                            ys.push(pos[1]);
                            zs.push(pos[2]);
                        }
                    }
                }
                if !xs.is_empty() {
                    let med = [
                        median_f32(&mut xs),
                        median_f32(&mut ys),
                        median_f32(&mut zs),
                    ];
                    if is_valid_non_origin_pos(med) {
                        let ground_y = self.query_ground_height(med);
                        let anchor_pos = [med[0], ground_y, med[2]];
                        let eye_pos = [
                            anchor_pos[0],
                            flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                            anchor_pos[2],
                        ];
                        let yaw = self.pick_open_sightline_yaw(eye_pos, None);
                        return FallbackSpawnPose {
                            anchor_pos,
                            yaw,
                            pitch: 0.0,
                            eye_height: FREE_CAM_EYE_HEIGHT_M,
                            forward_offset: 0.0,
                        };
                    }
                }
            }

            // Secondary Tier 3.5 fallback: highest-scoring sector's bounding-box center.
            for &(_, _, _, sector) in &scored_sectors {
                if let Ok(Some([min, max])) = self.arena.sector_bounds_of(sector) {
                    let center = [
                        flush_pc24((min[0] + max[0]) * 0.5),
                        flush_pc24((min[1] + max[1]) * 0.5),
                        flush_pc24((min[2] + max[2]) * 0.5),
                    ];
                    if is_valid_non_origin_pos(center) {
                        let ground_y = self.query_ground_height(center);
                        let anchor_pos = [center[0], ground_y, center[2]];
                        let eye_pos = [
                            anchor_pos[0],
                            flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                            anchor_pos[2],
                        ];
                        let yaw = self.pick_open_sightline_yaw(eye_pos, None);
                        return FallbackSpawnPose {
                            anchor_pos,
                            yaw,
                            pitch: 0.0,
                            eye_height: FREE_CAM_EYE_HEIGHT_M,
                            forward_offset: 0.0,
                        };
                    }
                }
            }
        }

        // Exterior Tier 3 fallback (used directly when 0 interior sectors exist,
        // or after Tier 3.5 finds no interior anchor).
        if let Some((_, vtable, pos, dir)) = best_exterior {
            let ground_y = self.query_ground_height(pos);
            let anchor_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
            let eye_pos = [
                anchor_pos[0],
                flush_pc24(anchor_pos[1] + FREE_CAM_EYE_HEIGHT_M),
                anchor_pos[2],
            ];
            let yaw = self.pick_open_sightline_yaw(eye_pos, Some(yaw_from_direction(dir)));
            let forward_offset = if matches!(vtable, ActorVtable::Human | ActorVtable::Entity) {
                FREE_CAM_HUMAN_FWD_OFFSET_M
            } else {
                0.0
            };
            return FallbackSpawnPose {
                anchor_pos,
                yaw,
                pitch: 0.0,
                eye_height: FREE_CAM_EYE_HEIGHT_M,
                forward_offset,
            };
        }

        // Tier 4: last-resort fallback when the scene has no valid non-origin anchor.
        FallbackSpawnPose {
            anchor_pos: FALLBACK_DEFAULT_SPAWN_POS,
            yaw: 0.0,
            pitch: 0.0,
            eye_height: FREE_CAM_EYE_HEIGHT_M,
            forward_offset: 0.0,
        }
    }

    pub(super) fn initialize_gameplay_from_scene(
        &mut self,
        scene: Option<SceneKey>,
        active_camera: Option<CameraKey>,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
    ) -> Result<(), String> {
        let use_fallback_spawn = player_actor.is_none()
            && player_frame.is_none_or(|frame| {
                !self
                    .arena
                    .frame_world_position(frame)
                    .ok()
                    .is_some_and(|p| is_valid_non_origin_pos(p) && !is_default_editor_camera_pos(p))
            });

        if use_fallback_spawn {
            let fallback = self.resolve_fallback_spawn_pose(scene, active_camera);
            self.gameplay_tick.free_camera_anchor_active = true;
            self.gameplay_tick.free_camera_eye_height = fallback.eye_height;
            self.gameplay_tick.free_camera_forward_offset = fallback.forward_offset;
            self.gameplay_tick.player_yaw = fallback.yaw;
            self.gameplay_tick.camera_yaw_offset = 0.0;
            self.gameplay_tick.camera_pitch = fallback.pitch;
            self.gameplay_tick.camera_distance_mode = 2;
            self.gameplay_tick.in_car = None;
            self.gameplay_tick.initial_spawn_pos = Some(fallback.anchor_pos);
            self.gameplay_tick.initial_spawn_yaw = fallback.yaw;
            self.gameplay_tick.initialized_from_scene = true;
            self.game_inline.set_player_pos(fallback.anchor_pos);
            self.game_inline.set_player_speed(0.0);

            // Re-anchor universal chapter waypoints & hostiles around the real
            // interior fallback spawn when booted before `initialize_gameplay_from_scene`
            // (including scenes whose default editor camera placed initial spawn at `[10, 5, 10]`).
            let chapter_spawn_is_sentinel = self.gameplay_tick.campaign_chapter.spawn_xz
                == [0.0, 0.0]
                || ((self.gameplay_tick.campaign_chapter.spawn_xz[0]
                    - FALLBACK_DEFAULT_SPAWN_POS[0])
                    .abs()
                    < 0.05
                    && (self.gameplay_tick.campaign_chapter.spawn_xz[1]
                        - FALLBACK_DEFAULT_SPAWN_POS[2])
                        .abs()
                        < 0.05);
            if self.gameplay_tick.campaign_chapter.active
                && !self.gameplay_tick.active_mission_name.is_empty()
                && chapter_spawn_is_sentinel
            {
                let mission_name = self.gameplay_tick.active_mission_name.clone();
                self.gameplay_tick.campaign_chapter =
                    crate::campaign_missions::CampaignChapterState::for_mission(
                        &mission_name,
                        fallback.anchor_pos,
                        fallback.yaw,
                    );
                self.gameplay_tick
                    .register_mission_hostiles(fallback.anchor_pos[1]);
            }

            if self.camera_runtime.scene_key().is_none() && scene.is_some() {
                self.camera_runtime.set_scene(scene);
            }
            if self.camera_runtime.camera_key().is_none() && active_camera.is_some() {
                let _ = self
                    .camera_runtime
                    .set_camera(&mut self.arena, active_camera);
            }
            return Ok(());
        }

        self.gameplay_tick.free_camera_anchor_active = false;
        let initial_car = self.detect_initial_car(player_actor, player_frame);
        let focus_frame = initial_car
            .and_then(|car| self.resolve_live_actor_frame(car))
            .or(player_frame)
            .or_else(|| active_camera.map(CameraKey::frame));

        let initial_yaw = if let Some(frame) = focus_frame {
            self.arena
                .frame_world_direction(frame)
                .map(yaw_from_direction)
                .unwrap_or(0.0)
        } else {
            0.0
        };

        self.gameplay_tick.player_yaw = initial_yaw;
        self.gameplay_tick.in_car = initial_car;
        let passenger = self.player_is_passenger();
        self.sync_driver_limiter();
        if self.gameplay_tick.initial_spawn_pos.is_none() {
            let spawn_pos = focus_frame
                .and_then(|frame| self.arena.frame_world_position(frame).ok())
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .map(flush_vec3)
                .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()));
            self.gameplay_tick.initial_spawn_pos = Some(spawn_pos);
            self.gameplay_tick.initial_spawn_yaw = initial_yaw;
        }
        self.gameplay_tick.initialized_from_scene = true;

        // Keep the driven car for host save restoration. Nearby cars have
        // their own entry state, even when parked beside the spawn point.
        if let Some(car_actor) = initial_car {
            if !passenger && !self.gameplay_tick.unlocked_cars.contains(&car_actor) {
                self.gameplay_tick.unlocked_cars.push(car_actor);
            }
        }

        // Ensure `G_Camera` runtime knows about the scene, active camera, and player.
        if self.camera_runtime.scene_key().is_none() && scene.is_some() {
            self.camera_runtime.set_scene(scene);
        }
        if self.camera_runtime.camera_key().is_none() && active_camera.is_some() {
            let _ = self
                .camera_runtime
                .set_camera(&mut self.arena, active_camera);
        }
        if self.camera_runtime.player_frame().is_none() && player_frame.is_some() {
            let _ = self
                .camera_runtime
                .set_player(&mut self.arena, player_frame);
        }
        if let Some(car_actor) = initial_car {
            let car_frame = self.resolve_live_actor_frame(car_actor);
            let mut settings = GameplayCameraSettings;
            let _ = self
                .camera_runtime
                .set_car(&mut self.arena, car_frame, &mut settings);
            self.gameplay_tick.car_gear = i32::from(!passenger);
            self.gameplay_tick.car_rpm = if passenger { 0.0 } else { 0.15 };
            if let Some(indicators) = self.indicators.as_mut() {
                indicators.radar_set_player_car((!passenger).then_some(car_actor));
            }
        }

        // Pre-resolve Tommy's standing idle & walk `.5ds` animation sets via the
        // player animation cache so Tommy drops out of T-pose immediately on tick 1.
        let idle_set = self
            .resolve_player_anim_code(ANIM_PLAYER_IDLE_PRIMARY)
            .or_else(|| self.resolve_player_anim_code(ANIM_PLAYER_IDLE_FALLBACK));
        let walk_set = self
            .resolve_player_anim_code(ANIM_PLAYER_WALK_PRIMARY)
            .or_else(|| self.resolve_player_anim_code(ANIM_PLAYER_WALK_FALLBACK));

        if let Some(key) = idle_set {
            if let Ok(owner) = self.arena.animation_sets_mut().get_mut(key) {
                owner.set_options(I3DANIMOP_LOOP);
            }
        }
        if let Some(key) = walk_set {
            if let Ok(owner) = self.arena.animation_sets_mut().get_mut(key) {
                owner.set_options(I3DANIMOP_LOOP);
            }
        }

        self.gameplay_tick.player_idle_anim_set = idle_set;
        self.gameplay_tick.player_walk_anim_set = walk_set;

        if let Some(car_actor) = initial_car {
            if let (Some(pframe), Some(cframe)) =
                (player_frame, self.resolve_live_actor_frame(car_actor))
            {
                if self.gameplay_tick.player_pre_car_parent.is_none() {
                    if let Ok(links) = self.arena.links(pframe) {
                        if links.parent != Some(cframe) {
                            self.gameplay_tick.player_pre_car_parent = links.parent;
                        }
                    }
                }
                let seat_pos = self.player_seat_offset(car_actor);
                let _ = self.arena.link_frame(pframe, Some(cframe), 0);
                let _ = self.arena.set_frame_position(pframe, seat_pos);
                let _ = self.arena.set_frame_direction(pframe, [0.0, 0.0, 1.0], 0.0);
                let _ = self.arena.set_frame_on(pframe, 1);
                let _ = self.arena.update_frame(pframe);
                self.apply_player_blended_animation(
                    pframe,
                    self.desired_player_anim_key(&GameplayInputState::default(), true, false),
                    0,
                    0.0,
                    true,
                )?;
            }
        } else if let Some(pframe) = player_frame {
            self.apply_player_blended_animation(
                pframe,
                HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle),
                0,
                0.0,
                true,
            )?;
        }
        Ok(())
    }

    pub(super) fn load_gameplay_anim_set(&mut self, anim_code: u32) -> Option<AnimationSetKey> {
        self.host_message_pump.mode()?;
        let idx = self.anim_index.get_anim_index(anim_code);
        if idx <= -1 {
            return None;
        }
        let name = original_anim_info_name(idx)?;
        let installation = &self.installation;
        let loading_anim = &mut self.ls3df_loading_anim;
        let pump = &mut self.host_message_pump;
        match self.caches.create_animation_set(
            &mut self.arena,
            name,
            &mut self.cache_memory,
            &mut |set, path| {
                let path = std::str::from_utf8(path)
                    .map_err(|_| "animation path outside ASCII admission".to_string())?;
                open_animation_set_from_installation(set, path, 0, installation, loading_anim, pump)
            },
        ) {
            Ok(created) => created.set,
            Err(_) => None,
        }
    }

    pub(super) fn resolve_player_anim_code(&mut self, code: u32) -> Option<AnimationSetKey> {
        if let Some(cached) = self.gameplay_tick.player_anim_cache.get(code) {
            return cached;
        }
        let loaded = self.load_gameplay_anim_set(code);
        self.gameplay_tick.player_anim_cache.insert(code, loaded);
        loaded
    }

    pub(super) fn resolve_player_anim_set(&mut self, key: HumanAnimKey) -> Option<AnimationSetKey> {
        if key.loco == HumanLocomotionKind::Death {
            if let Some(death_code) = self.gameplay_tick.player_death_anim_code {
                if let Some(set) = self.resolve_player_anim_code(death_code) {
                    return Some(set);
                }
            }
        }
        let (primary, fallback) = catalog_codes_for(key);
        if let Some(set) = self.resolve_player_anim_code(primary) {
            return Some(set);
        }
        if fallback != primary {
            if let Some(set) = self.resolve_player_anim_code(fallback) {
                return Some(set);
            }
        }
        if primary != ANIM_PLAYER_IDLE_PRIMARY && fallback != ANIM_PLAYER_IDLE_PRIMARY {
            if let Some(set) = self.resolve_player_anim_code(ANIM_PLAYER_IDLE_PRIMARY) {
                return Some(set);
            }
        }
        if primary != ANIM_PLAYER_IDLE_FALLBACK && fallback != ANIM_PLAYER_IDLE_FALLBACK {
            if let Some(set) = self.resolve_player_anim_code(ANIM_PLAYER_IDLE_FALLBACK) {
                return Some(set);
            }
        }
        None
    }

    pub(super) fn desired_player_anim_key(
        &self,
        input: &GameplayInputState,
        in_car: bool,
        moving: bool,
    ) -> HumanAnimKey {
        if self.gameplay_tick.combat.game_over {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Death);
        }
        if in_car {
            let kind = if self.player_is_passenger() {
                HumanLocomotionKind::CarPassenger
            } else if self.gameplay_tick.autodrom_race.active {
                HumanLocomotionKind::FormulaDriver
            } else {
                HumanLocomotionKind::CarDriver
            };
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, kind);
        }
        if self.gameplay_tick.lockpick.is_some() {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Lockpick);
        }
        if self.gameplay_tick.combat.is_melee_swinging() {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeSwing);
        }
        if self.gameplay_tick.combat.melee_blocking {
            return HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::MeleeBlock);
        }
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:5419-5427,5441-5462,
        // 8579-8614. The carry overrides are on the ordinary walking clips.
        let carrying = self.player_carry_action().is_some();
        let stance = if carrying || self.gameplay_tick.weapons.holstered {
            HumanWeaponStance::Unarmed
        } else if self.gameplay_tick.weapons.active_is_rifle() {
            HumanWeaponStance::Rifle
        } else {
            match self.gameplay_tick.weapons.active_slot {
                0 => HumanWeaponStance::Pistol,
                1 | 2 => HumanWeaponStance::Smg,
                _ => HumanWeaponStance::Unarmed,
            }
        };
        if self.gameplay_tick.airborne {
            return HumanAnimKey::new(stance, HumanLocomotionKind::Jump);
        }
        let loco = if !moving {
            HumanLocomotionKind::Idle
        } else if !carrying && input.sprint_or_handbrake && input.forward > 0.1 {
            HumanLocomotionKind::Run
        } else if input.backward > 0.1 && input.forward <= 0.1 {
            HumanLocomotionKind::Back
        } else if input.left > 0.1 && input.forward <= 0.1 && input.backward <= 0.1 {
            HumanLocomotionKind::StrafeLeft
        } else if input.right > 0.1 && input.forward <= 0.1 && input.backward <= 0.1 {
            HumanLocomotionKind::StrafeRight
        } else {
            HumanLocomotionKind::Walk
        };
        HumanAnimKey::new_crouched(stance, loco, self.gameplay_tick.crouching)
    }

    pub(super) fn apply_player_blended_animation(
        &mut self,
        player_frame: FrameKey,
        key: HumanAnimKey,
        dt_ms: u32,
        actual_speed_mps: f32,
        instant: bool,
    ) -> Result<bool, String> {
        if self.script_controls_animation(player_frame)
            || self
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&self.arena, player_frame)
        {
            // The script or recorder advances its own model slots.
            // Resume locomotion with a fresh binding after it releases them.
            self.gameplay_tick.player_anim_blender = HumanAnimBlender::new();
            return Ok(false);
        }
        if !self
            .arena
            .state(player_frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            return Ok(false);
        }
        let model = ModelKey(player_frame);
        let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return Ok(false);
        };
        let player = self.resolve_gameplay_player_actor();
        let Some((key, set_key)) = self
            .gameplay_human_clip(player, player_frame, key)?
            .map(|set| (key, set))
            .or_else(|| self.running_human_clip(model, &self.gameplay_tick.player_anim_blender))
        else {
            return Ok(false);
        };

        if self.gameplay_tick.saved_player_callback_flags.is_empty() {
            const UNOWNED_ANIM_CALLBACK_FLAGS: u32 = 0x1200 | 0x800;
            for child in model_frames {
                if let Ok(state) = self.arena.state(child) {
                    let bits = state.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                    if bits != 0 && self.arena.graph.change_flags(child, bits, 0).is_ok() {
                        self.gameplay_tick
                            .saved_player_callback_flags
                            .push((child, bits));
                    }
                }
            }
        }

        let trans_cmd = self
            .gameplay_tick
            .player_anim_blender
            .request_transition(key, set_key, instant);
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

        let adv_cmd = self.gameplay_tick.player_anim_blender.advance_blend(dt_ms);
        if let Some(stop_slot) = adv_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        for (slot, weight) in adv_cmd.set_blends {
            if self.gameplay_tick.player_anim_blender.slot_sets[slot as usize].is_some() {
                let _ = self
                    .arena
                    .set_original_model_animation_blend(model, slot, weight);
            }
        }

        self.gameplay_tick.active_player_anim_kind = match key.loco {
            HumanLocomotionKind::Walk
            | HumanLocomotionKind::Run
            | HumanLocomotionKind::Back
            | HumanLocomotionKind::StrafeLeft
            | HumanLocomotionKind::StrafeRight => ANIM_KIND_WALK,
            _ => ANIM_KIND_IDLE,
        };

        let scaled_dt = stride_synced_delta_ms(dt_ms, actual_speed_mps, key.loco);
        self.arena
            .tick_blended_model_animation(model, scaled_dt)
            .map_err(|error| format!("player animation tick: {error:?}"))
    }
}
