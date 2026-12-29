//! Pure geometry, collision, frame-name classifier, dabing, and stable-name helpers.
#![forbid(unsafe_code)]

use super::{
    sector_is_prepared, sector_is_retained, ActorReferenceId, CollisionLineOutputs,
    CollisionLineRequest, CollisionTraversalState, DabingFaceId, DabingFaceSink, FrameKey,
    FrameKind, FrameReferenceId, ModelArena, NoDynamicCollisionResolver, SQuat, SceneKey,
    SectorKey, CAMERA_PITCH_MAX, CAMERA_PITCH_MIN, DABING_FRAME_TIME_MS,
    FALLBACK_DEFAULT_SPAWN_POS, FALLBACK_SPAWN_MIN_ORIGIN_DIST_SQ, GROUND_RAY_SPAN_M,
    GROUND_RAY_UP_M, INTERIOR_DETECTOR_KEYWORDS, MAX_LOOKUP_VISITS, PI, PUNCTURED_WHEEL_WOBBLE_RAD,
    TAU,
};

/// Flush non-finite or subnormal floats to `0.0` so every value passed into
/// LS3DF's PC24 transform and collision pipelines stays strictly normal-or-zero.
pub(super) fn flush_pc24(value: f32) -> f32 {
    if !value.is_finite() || value.abs() < 1e-12 {
        0.0
    } else {
        value
    }
}

pub(super) fn flush_vec3(v: [f32; 3]) -> [f32; 3] {
    [flush_pc24(v[0]), flush_pc24(v[1]), flush_pc24(v[2])]
}

pub(super) fn clamp01(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(super) fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

pub(super) fn dist_xz_finite(a: [f32; 2], b: [f32; 2]) -> Option<f32> {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return None;
    }
    let dx = a[0] - b[0];
    let dz = a[1] - b[1];
    let d = (dx * dx + dz * dz).sqrt();
    d.is_finite().then_some(d)
}

/// Wrap an angle in radians into `(-PI, PI]`.
pub(super) fn wrap_angle(mut angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    while angle > PI {
        angle -= TAU;
    }
    while angle <= -PI {
        angle += TAU;
    }
    flush_pc24(angle)
}

/// Normalize a direction vector safely inside LS3DF's PC24 domain, avoiding
/// subnormals, zero-length vectors, and vertical gimbal lock.
pub(super) fn sanitize_direction(raw: [f32; 3]) -> [f32; 3] {
    let cleaned = raw.map(|c| {
        if !c.is_finite() || c.abs() < 1e-6 {
            0.0
        } else {
            c
        }
    });
    let len_sq = cleaned[0] * cleaned[0] + cleaned[1] * cleaned[1] + cleaned[2] * cleaned[2];
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return [0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    let mut dir = [cleaned[0] * inv, cleaned[1] * inv, cleaned[2] * inv];
    if dir[1].abs() > 0.98 {
        dir[1] = dir[1].signum() * 0.98;
        let horiz = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        let target_horiz = (1.0 - dir[1] * dir[1]).sqrt();
        if horiz > 1e-5 {
            let scale = target_horiz / horiz;
            dir[0] *= scale;
            dir[2] *= scale;
        } else {
            dir[0] = 0.0;
            dir[2] = target_horiz;
        }
    }
    [
        if dir[0].abs() < 1e-6 { 0.0 } else { dir[0] },
        if dir[1].abs() < 1e-6 { 0.0 } else { dir[1] },
        if dir[2].abs() < 1e-6 { 0.0 } else { dir[2] },
    ]
}

pub(super) fn yaw_from_direction(dir: [f32; 3]) -> f32 {
    let x = flush_pc24(dir[0]);
    let z = flush_pc24(dir[2]);
    if x * x + z * z < 1e-8 {
        0.0
    } else {
        wrap_angle(x.atan2(z))
    }
}

pub(super) fn direction_from_yaw(yaw: f32) -> [f32; 3] {
    let (s, c) = yaw.sin_cos();
    sanitize_direction([s, 0.0, c])
}

pub(in crate::mission_load_session) fn weapon_open_input_name(candidate: &str) -> String {
    if candidate.len() >= 4
        && candidate.is_char_boundary(candidate.len() - 4)
        && candidate[candidate.len() - 4..].eq_ignore_ascii_case(".4ds")
    {
        format!("{}.i3d", &candidate[..candidate.len() - 4])
    } else if candidate.contains('.') {
        candidate.to_string()
    } else {
        format!("{candidate}.i3d")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FallbackSpawnPose {
    pub(super) anchor_pos: [f32; 3],
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) eye_height: f32,
    pub(super) forward_offset: f32,
}

pub(super) fn trim_nul_bytes(name: &[u8]) -> &[u8] {
    match name.iter().position(|&b| b == 0) {
        Some(nul) => &name[..nul],
        None => name,
    }
}

pub(super) fn bytes_contain_ascii_ci(haystack: &[u8], needle_upper: &[u8]) -> bool {
    if needle_upper.is_empty() || haystack.len() < needle_upper.len() {
        return false;
    }
    haystack
        .windows(needle_upper.len())
        .any(|window| window.eq_ignore_ascii_case(needle_upper))
}

fn bytes_start_with_ascii_ci(haystack: &[u8], prefix_upper: &[u8]) -> bool {
    haystack.len() >= prefix_upper.len()
        && haystack[..prefix_upper.len()].eq_ignore_ascii_case(prefix_upper)
}

fn bytes_start_with_token_ci(haystack: &[u8], prefix_upper: &[u8]) -> bool {
    if !bytes_start_with_ascii_ci(haystack, prefix_upper) {
        return false;
    }
    match haystack.get(prefix_upper.len()) {
        None => true,
        Some(&b) => !b.is_ascii_alphabetic(),
    }
}

pub(super) fn trim_nul_and_local_name(name: &[u8]) -> &[u8] {
    let trimmed = trim_nul_bytes(name);
    match trimmed.iter().rposition(|&b| b == b'.') {
        Some(dot) => &trimmed[dot + 1..],
        None => trimmed,
    }
}

pub(super) fn is_valid_non_origin_pos(pos: [f32; 3]) -> bool {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return false;
    }
    let len_sq = pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2];
    len_sq.is_finite() && len_sq > FALLBACK_SPAWN_MIN_ORIGIN_DIST_SQ
}

/// Default LS3D editor camera position saved in `scene2.bin` when a scene relies
/// on scripts to place the gameplay camera (`[10.0, 5.0, 10.0]`). Skipping this
/// sentinel allows real interior actors and detectors to anchor the camera.
pub(super) fn is_default_editor_camera_pos(pos: [f32; 3]) -> bool {
    (pos[0] - FALLBACK_DEFAULT_SPAWN_POS[0]).abs() < 0.05
        && (pos[1] - FALLBACK_DEFAULT_SPAWN_POS[1]).abs() < 0.05
        && (pos[2] - FALLBACK_DEFAULT_SPAWN_POS[2]).abs() < 0.05
}

pub(super) fn frame_name_is_energy_meter(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    !trimmed.is_empty() && bytes_contain_ascii_ci(trimmed, b"ENERGYMETER")
}

pub(super) fn frame_name_is_tommy_or_player(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    let local = trim_nul_and_local_name(trimmed);
    bytes_start_with_ascii_ci(trimmed, b"TOMMY")
        || bytes_start_with_ascii_ci(trimmed, b"PLAYER")
        || bytes_start_with_ascii_ci(local, b"TOMMY")
        || bytes_start_with_ascii_ci(local, b"PLAYER")
}

pub(super) fn frame_name_is_camera_or_intro(name: &[u8], is_camera_kind: bool) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    let local = trim_nul_and_local_name(trimmed);
    let check = |s: &[u8]| {
        bytes_contain_ascii_ci(s, b"CAMERA")
            || bytes_contain_ascii_ci(s, b"KAMERA")
            || bytes_contain_ascii_ci(s, b"_CAM")
            || bytes_contain_ascii_ci(s, b"_INTRO")
            || bytes_start_with_token_ci(s, b"CAM")
            || bytes_start_with_token_ci(s, b"INTRO")
            || (is_camera_kind
                && (bytes_contain_ascii_ci(s, b"CAM") || bytes_contain_ascii_ci(s, b"INTRO")))
    };
    check(trimmed) || check(local)
}

pub(super) fn query_ground_hit_y_in_collision(
    collision: &crate::game_collision::GameCollision,
    pos: [f32; 3],
) -> Option<f32> {
    let origin = [
        flush_pc24(pos[0]),
        flush_pc24(pos[1] + GROUND_RAY_UP_M),
        flush_pc24(pos[2]),
    ];
    let delta = [0.0, -GROUND_RAY_SPAN_M, 0.0];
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
    if let Ok(Some(hit)) =
        collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
    {
        if let Some(point) = outputs.point {
            if point[1].is_finite() {
                return Some(flush_pc24(point[1]));
            }
        }
        let hit_y = origin[1] + delta[1] * hit.fraction;
        if hit_y.is_finite() {
            return Some(flush_pc24(hit_y));
        }
    }
    None
}

/// Host wheel support uses the same step envelope as the driving collision
/// pass. An absent hit must never be treated as ground at the query height.
pub(in crate::mission_load_session) fn host_wheel_touches_road(
    collision: &crate::game_collision::GameCollision,
    bottom: [f32; 3],
) -> bool {
    query_ground_hit_y_in_collision(collision, bottom).is_some_and(|ground| {
        (bottom[1] - ground).abs() <= super::super::collision_response::MAX_VEHICLE_CURB_STEP_M
    })
}

pub(super) fn query_ground_height_in_collision(
    collision: &crate::game_collision::GameCollision,
    pos: [f32; 3],
) -> f32 {
    query_ground_hit_y_in_collision(collision, pos).unwrap_or_else(|| flush_pc24(pos[1]))
}

pub(super) fn raycast_static_fraction_in_collision(
    collision: &crate::game_collision::GameCollision,
    from: [f32; 3],
    to: [f32; 3],
    reject_mask: u32,
) -> Option<f32> {
    if !collision.loaded_level() {
        return None;
    }
    let delta = [
        flush_pc24(to[0] - from[0]),
        flush_pc24(to[1] - from[1]),
        flush_pc24(to[2] - from[2]),
    ];
    if delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2] < 1e-6 {
        return None;
    }
    let request = CollisionLineRequest {
        origin: flush_vec3(from),
        delta,
        selector: -1,
        reject_mask,
    };
    let mut outputs = CollisionLineOutputs::default();
    let mut traversal = CollisionTraversalState::default();
    let mut resolver = NoDynamicCollisionResolver;
    match collision.test_line_v(&request, &mut outputs, &mut traversal, &mut resolver) {
        Ok(Some(hit)) if hit.fraction.is_finite() && hit.fraction < 1.0 => Some(hit.fraction),
        _ => None,
    }
}

pub(super) fn has_static_line_of_sight_in_collision(
    collision: &crate::game_collision::GameCollision,
    from_ground_pos: [f32; 3],
    target_xz: [f32; 2],
) -> bool {
    if !collision.loaded_level() {
        return true;
    }
    let from = [
        flush_pc24(from_ground_pos[0]),
        flush_pc24(from_ground_pos[1] + 1.35),
        flush_pc24(from_ground_pos[2]),
    ];
    let target_ground_y = query_ground_height_in_collision(
        collision,
        [target_xz[0], from_ground_pos[1], target_xz[1]],
    );
    let to = [
        flush_pc24(target_xz[0]),
        flush_pc24(target_ground_y + 1.25),
        flush_pc24(target_xz[1]),
    ];
    !matches!(
        raycast_static_fraction_in_collision(
            collision,
            from,
            to,
            crate::collision_queries::COLF2_SEE_THROUGH,
        ),
        Some(frac) if frac < 0.95
    )
}

pub(super) fn frame_name_is_interior_detector(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    INTERIOR_DETECTOR_KEYWORDS
        .iter()
        .any(|kw| bytes_contain_ascii_ci(trimmed, kw))
}

pub(super) fn frame_name_is_player_spawn_dummy(name: &[u8]) -> bool {
    let trimmed = trim_nul_bytes(name);
    if trimmed.is_empty() || frame_name_is_energy_meter(trimmed) {
        return false;
    }
    let local = trim_nul_and_local_name(trimmed);
    let check = |s: &[u8]| {
        bytes_contain_ascii_ci(s, b"POLOHA PLAYERA")
            || bytes_contain_ascii_ci(s, b"POLOHA_PLAYERA")
            || bytes_contain_ascii_ci(s, b"PLAYER_START")
            || bytes_contain_ascii_ci(s, b"PLAYER START")
    };
    check(trimmed) || check(local)
}

pub(super) fn median_f32(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        flush_pc24((values[mid - 1] + values[mid]) * 0.5)
    } else {
        flush_pc24(values[mid])
    }
}

/// Walk the scene's circular sector ring (`scene_sector_head` ->
/// `sector_next_in_scene_of`) and collect all non-retained, prepared interior
/// sectors (`!sector_is_retained(flags) && sector_is_prepared(flags)`).
pub(super) fn collect_prepared_interior_sectors(
    arena: &ModelArena,
    scene: SceneKey,
) -> Vec<SectorKey> {
    let mut result = Vec::new();
    let Ok(Some(head)) = arena.scene_sector_head(scene) else {
        return result;
    };
    let mut current = Some(head);
    let mut visited = std::collections::HashSet::<u32>::new();
    for _ in 0..MAX_LOOKUP_VISITS {
        let Some(sector) = current else {
            break;
        };
        if !visited.insert(sector.frame().0) {
            break;
        }
        if let Ok(flags) = arena.sector_flags_word(sector) {
            if !sector_is_retained(flags) && sector_is_prepared(flags) {
                result.push(sector);
            }
        }
        current = arena.sector_next_in_scene_of(sector).ok().flatten();
        if current == Some(head) {
            break;
        }
    }
    result
}

/// Returns `true` when `pos` falls inside a non-retained interior sector via
/// `scene_get_sector(scene_key, pos, None)`.
pub(super) fn is_inside_interior_sector(
    arena: &mut ModelArena,
    scene_key: SceneKey,
    pos: [f32; 3],
) -> bool {
    if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return false;
    }
    let clean = flush_vec3(pos);
    arena
        .scene_get_sector(scene_key, clean, None)
        .ok()
        .and_then(|sector| arena.sector_flags_word(sector).ok())
        .is_some_and(|flags| !sector_is_retained(flags))
}

/// Walks a frame's parent chain to detect whether it is parented inside a
/// non-retained interior sector.
fn frame_has_interior_sector_ancestor(arena: &ModelArena, frame: FrameKey) -> bool {
    let mut current = arena.links(frame).ok().and_then(|links| links.parent);
    for _ in 0..64 {
        let Some(parent) = current else {
            break;
        };
        if arena
            .state(parent)
            .is_ok_and(|st| st.kind == FrameKind::Sector)
        {
            if let Ok(flags) = arena.sector_flags_word(SectorKey(parent)) {
                return !sector_is_retained(flags);
            }
        }
        current = arena.links(parent).ok().and_then(|links| links.parent);
    }
    false
}

/// Returns `true` when `pos` is inside a non-retained interior sector or, if
/// `scene_get_sector` returns `Primary` (e.g. floor/hull boundary), when
/// `frame` has a non-retained interior sector ancestor.
pub(super) fn is_frame_inside_interior_sector(
    arena: &mut ModelArena,
    scene_key: SceneKey,
    frame: FrameKey,
    pos: [f32; 3],
) -> bool {
    is_inside_interior_sector(arena, scene_key, pos)
        || frame_has_interior_sector_ancestor(arena, frame)
}

pub(super) fn actor_frame_name(arena: &ModelArena, frame: FrameKey) -> &[u8] {
    let primary = arena.frame_name_or_empty(frame).unwrap_or(&[]);
    if !trim_nul_bytes(primary).is_empty() {
        primary
    } else {
        arena.frame_orig_name_or_empty(frame).unwrap_or(&[])
    }
}

pub(super) fn pitch_from_direction(dir: [f32; 3]) -> f32 {
    let clean = sanitize_direction(dir);
    flush_pc24((-clean[1]).clamp(-0.98, 0.98).asin()).clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX)
}

fn frame_name_is_brake_light(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return false;
    }
    bytes_contain_ascii_ci(local, b"STOP") || bytes_contain_ascii_ci(local, b"LIGHTBR")
}

fn frame_name_is_billboard(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    !local.is_empty() && bytes_contain_ascii_ci(local, b"BILLBOARD")
}

/// Collect brake-light child frames (`STOP` / `LIGHTBR*`) and any nested
/// `BILLBOARD*` glow frames under `car_frame` (bounded iterative DFS).
pub(super) fn collect_car_brake_light_frames(
    arena: &ModelArena,
    car_frame: FrameKey,
) -> Vec<FrameKey> {
    let mut result = Vec::new();
    let mut stack: Vec<(FrameKey, bool)> = Vec::new();
    if let Ok(links) = arena.links(car_frame) {
        let mut child = links.child;
        while let Some(c) = child {
            stack.push((c, false));
            child = arena.links(c).ok().and_then(|l| l.next);
        }
    }
    let mut visited = 0usize;
    while let Some((key, under_brake_light)) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        let name = arena.frame_name_or_empty(key).unwrap_or(&[]);
        let is_brake = frame_name_is_brake_light(name);
        let is_billboard_child = under_brake_light && frame_name_is_billboard(name);
        if (is_brake || is_billboard_child) && !result.contains(&key) {
            result.push(key);
        }
        let next_under = under_brake_light || is_brake;
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push((c, next_under));
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    result
}

pub(super) fn is_wheel_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    !local.is_empty()
        && (bytes_contain_ascii_ci(local, b"WHL") || bytes_contain_ascii_ci(local, b"WHR"))
}

pub(super) fn classify_wheel_slot_for_frame(
    arena: &ModelArena,
    frame: FrameKey,
    front_hint: Option<bool>,
) -> Option<usize> {
    let name = actor_frame_name(arena, frame);
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return None;
    }
    let is_left = bytes_contain_ascii_ci(local, b"WHL");
    let is_right = !is_left && bytes_contain_ascii_ci(local, b"WHR");
    if !is_left && !is_right {
        return None;
    }
    let is_front =
        if bytes_contain_ascii_ci(local, b"WHL0") || bytes_contain_ascii_ci(local, b"WHR0") {
            true
        } else if bytes_contain_ascii_ci(local, b"WHL1")
            || bytes_contain_ascii_ci(local, b"WHR1")
            || bytes_contain_ascii_ci(local, b"WHL2")
            || bytes_contain_ascii_ci(local, b"WHR2")
        {
            false
        } else if let Some(hint) = front_hint {
            hint
        } else {
            arena
                .frame_local_position(frame)
                .map(|p| p[2] >= 0.0)
                .unwrap_or(true)
        };
    Some(match (is_front, is_right) {
        (true, false) => 0,  // FL
        (true, true) => 1,   // FR
        (false, false) => 2, // RL
        (false, true) => 3,  // RR
    })
}

pub(super) fn is_glass_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    if local.is_empty() {
        return false;
    }
    const GLASS_TOKENS: &[&[u8]] = &[
        b"WINDOW", b"WINDS", b"GLASS", b"SKLO", b"OKNO", b"WIN_", b"WND",
    ];
    GLASS_TOKENS
        .iter()
        .any(|token| bytes_contain_ascii_ci(local, token))
}

pub(super) fn is_windshield_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    is_glass_frame_name(local)
        && (bytes_contain_ascii_ci(local, b"WINDOW_F")
            || bytes_contain_ascii_ci(local, b"WINDS")
            || bytes_contain_ascii_ci(local, b"FRONT")
            || bytes_contain_ascii_ci(local, b"PREDNI")
            || bytes_contain_ascii_ci(local, b"_F"))
}

pub(super) fn is_lip_sync_jaw_frame_name(name: &[u8]) -> bool {
    let local = trim_nul_and_local_name(name);
    !local.is_empty()
        && (bytes_contain_ascii_ci(local, b"JAW")
            || bytes_contain_ascii_ci(local, b"HLAVA")
            || bytes_contain_ascii_ci(local, b"HEAD"))
}

pub(super) fn apply_wheel_camber_wobble(base_rot: SQuat, spin_rad: f32) -> SQuat {
    let spin = if spin_rad.is_finite() { spin_rad } else { 0.0 };
    let wobble = spin.sin() * PUNCTURED_WHEEL_WOBBLE_RAD;
    let Ok(q_wobble) = SQuat::try_make_axis_angle_reduced([0.0, 0.0, 1.0], wobble) else {
        return base_rot;
    };
    let mut combined = base_rot.compose(q_wobble);
    let len_sq = combined.wxyz[0] * combined.wxyz[0]
        + combined.wxyz[1] * combined.wxyz[1]
        + combined.wxyz[2] * combined.wxyz[2]
        + combined.wxyz[3] * combined.wxyz[3];
    if len_sq.is_finite() && len_sq > 1e-8 {
        let inv = 1.0 / len_sq.sqrt();
        for c in &mut combined.wxyz {
            *c = flush_pc24(*c * inv);
        }
        combined
    } else {
        base_rot
    }
}

pub(super) fn point_to_segment_dist_sq(point: [f32; 3], seg_a: [f32; 3], seg_b: [f32; 3]) -> f32 {
    if !point.iter().all(|v| v.is_finite())
        || !seg_a.iter().all(|v| v.is_finite())
        || !seg_b.iter().all(|v| v.is_finite())
    {
        return f32::INFINITY;
    }
    let ab = [
        seg_b[0] - seg_a[0],
        seg_b[1] - seg_a[1],
        seg_b[2] - seg_a[2],
    ];
    let ap = [
        point[0] - seg_a[0],
        point[1] - seg_a[1],
        point[2] - seg_a[2],
    ];
    let ab_len_sq = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if ab_len_sq.is_finite() && ab_len_sq > 1e-10 {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / ab_len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = seg_a[0] + ab[0] * t - point[0];
    let cy = seg_a[1] + ab[1] * t - point[1];
    let cz = seg_a[2] + ab[2] * t - point[2];
    let d_sq = cx * cx + cy * cy + cz * cz;
    if d_sq.is_finite() {
        d_sq
    } else {
        f32::INFINITY
    }
}

fn solve_row_matrix_local_3x3(e: &[f32; 16], d0: f64, d1: f64, d2: f64) -> [f32; 3] {
    let a00 = f64::from(e[0]);
    let a01 = f64::from(e[4]);
    let a02 = f64::from(e[8]);
    let a10 = f64::from(e[1]);
    let a11 = f64::from(e[5]);
    let a12 = f64::from(e[9]);
    let a20 = f64::from(e[2]);
    let a21 = f64::from(e[6]);
    let a22 = f64::from(e[10]);

    let c00 = a11 * a22 - a12 * a21;
    let c01 = a10 * a22 - a12 * a20;
    let c02 = a10 * a21 - a11 * a20;
    let det = a00 * c00 - a01 * c01 + a02 * c02;
    if !det.is_finite() || det.abs() <= 1e-12 {
        return flush_vec3([d0 as f32, d1 as f32, d2 as f32]);
    }
    let lx = (d0 * c00 - a01 * (d1 * a22 - a12 * d2) + a02 * (d1 * a21 - a11 * d2)) / det;
    let ly = (a00 * (d1 * a22 - a12 * d2) - d0 * c01 + a02 * (a10 * d2 - d1 * a20)) / det;
    let lz = (a00 * (a11 * d2 - d1 * a21) - a01 * (a10 * d2 - d1 * a20) + d0 * c02) / det;
    flush_vec3([lx as f32, ly as f32, lz as f32])
}

pub(super) fn world_point_to_matrix_local(
    mat: &crate::native_transform::SMatrix,
    world_pt: [f32; 3],
) -> [f32; 3] {
    let e = &mat.elements;
    solve_row_matrix_local_3x3(
        e,
        f64::from(world_pt[0]) - f64::from(e[12]),
        f64::from(world_pt[1]) - f64::from(e[13]),
        f64::from(world_pt[2]) - f64::from(e[14]),
    )
}

pub(super) fn world_dir_to_matrix_local(
    mat: &crate::native_transform::SMatrix,
    world_dir: [f32; 3],
) -> [f32; 3] {
    let raw = solve_row_matrix_local_3x3(
        &mat.elements,
        f64::from(world_dir[0]),
        f64::from(world_dir[1]),
        f64::from(world_dir[2]),
    );
    let len_sq = raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2];
    if len_sq.is_finite() && len_sq > 1e-10 {
        let inv = 1.0 / len_sq.sqrt();
        flush_vec3([raw[0] * inv, raw[1] * inv, raw[2] * inv])
    } else {
        [0.0, 0.0, -1.0]
    }
}

pub(super) fn deform_hash_signed(vertex_index: usize, salt: u32) -> f32 {
    let mut x = (vertex_index as u32)
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(salt.wrapping_mul(0x85EB_CA6B));
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    let unit = ((x >> 8) as f32) * (1.0 / 16_777_216.0);
    unit * 2.0 - 1.0
}

pub(super) fn decode_dabing_dat_words(bytes: &[u8]) -> Option<Vec<u32>> {
    if bytes.len() < 12 {
        return None;
    }
    let mut words: Vec<u32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    // mafia-re 2a0d9f5 game/ui/g_dabing.h:47-54. Game RVA 0x1f5edb
    // (REA): the first payload starts at +8. The in-memory channel and
    // older compact fixtures have a one-word header.
    if bytes.len().is_multiple_of(8) {
        words.remove(1);
    }
    let available_frames = ((words.len().saturating_sub(1)) / 2) as u32;
    if available_frames == 0 {
        return None;
    }
    let header_count = words[0];
    let clamped_count = if header_count >= 2 {
        header_count.min(available_frames + 1)
    } else {
        available_frames + 1
    };
    words[0] = clamped_count;
    Some(words)
}

pub(super) fn synthesize_lip_sync_dat_words(stem: &str) -> Vec<u32> {
    // 2.5 seconds at 40 ms/frame (`DABING_FRAME_TIME_MS`) = 63 frames + 1 header word.
    const SYNTH_FRAMES: u32 = 63;
    let mut seed = 0x51A7_1930u32;
    for b in stem.bytes() {
        seed = seed
            .wrapping_mul(1_664_525)
            .wrapping_add(u32::from(b) + 101);
    }
    let phase_offset = ((seed & 0xff) as f32) * (TAU / 256.0);
    let mut words = Vec::with_capacity(1 + (SYNTH_FRAMES as usize) * 2);
    words.push(SYNTH_FRAMES + 1);
    for frame in 0..SYNTH_FRAMES {
        let t = (frame as f32) * (DABING_FRAME_TIME_MS as f32 * 0.001);
        // Smooth syllable envelope (~4.2 Hz primary + ~7.1 Hz harmonic) fading at end.
        let fade_end = ((2.5 - t) / 0.25).clamp(0.0, 1.0);
        let syll_a = (t * TAU * 4.2 + phase_offset).sin().mul_add(0.5, 0.5);
        let syll_b = (t * TAU * 7.1 + phase_offset * 1.7).cos().mul_add(0.5, 0.5);
        let open = (0.25 + 0.75 * syll_a) * fade_end;
        let round = (0.20 + 0.80 * syll_b) * fade_end;
        let w1 = (open * 230.0).clamp(0.0, 255.0) as u8;
        let w0 = ((0.35 + 0.65 * round) * 220.0).clamp(0.0, 255.0) as u8;
        let w2 = ((1.0 - round) * 160.0 * fade_end).clamp(0.0, 255.0) as u8;
        let w4 = (open * 180.0).clamp(0.0, 255.0) as u8;
        let w3 = (round * 190.0).clamp(0.0, 255.0) as u8;
        let w5 = ((0.5 * (open + round)) * 150.0).clamp(0.0, 255.0) as u8;
        // File byte order per `dabing.rs`: `[w1, w0, w2, w4, w3, w5, 0, 0]`.
        let lo = u32::from_le_bytes([w1, w0, w2, w4]);
        let hi = u32::from_le_bytes([w3, w5, 0, 0]);
        words.push(lo);
        words.push(hi);
    }
    words
}

pub(super) struct ArenaDabingFaceSink<'a> {
    pub(super) arena: &'a mut ModelArena,
    pub(super) allowed_faces: Vec<FrameKey>,
    pub(super) jaw_frame: Option<FrameKey>,
    pub(super) jaw_open: f32,
    pub(super) wrote_weight: bool,
}

impl DabingFaceSink for ArenaDabingFaceSink<'_> {
    fn set_face_weight(&mut self, face: DabingFaceId, region: u32, level: u32, weight: f32) {
        let key = FrameKey(face.0);
        let is_face = self.allowed_faces.contains(&key);
        let is_jaw = self.jaw_frame == Some(key);
        if !is_face && !is_jaw {
            return;
        }
        let w = if weight.is_finite() {
            weight.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if is_jaw && level > 0 && w > self.jaw_open {
            self.jaw_open = w;
        }
        self.wrote_weight = true;
        if is_face {
            let _ = self
                .arena
                .set_morph_weight(key, region as i32, level as i32, w);
        }
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

pub(super) fn resolve_frame_key_stable_name(arena: &ModelArena, frame: FrameKey) -> Option<String> {
    if arena.frame(frame).is_err() {
        return None;
    }
    let raw = actor_frame_name(arena, frame);
    let nul_trimmed = raw.split(|&b| b == 0).next().unwrap_or_default();
    let decoded = String::from_utf8_lossy(nul_trimmed);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded = truncate_utf8_bytes(trimmed, 256);
    (!bounded.trim().is_empty()).then_some(bounded)
}

pub(super) fn resolve_frame_ref_stable_name(
    arena: &ModelArena,
    frame_ref: FrameReferenceId,
) -> Option<String> {
    let key = FrameKey(frame_ref.identity());
    if arena.frame(key).is_err() {
        return None;
    }
    resolve_frame_key_stable_name(arena, key)
}

pub(super) fn resolve_actor_stable_name(
    world: &crate::actor_world::ActorWorld,
    arena: &ModelArena,
    actor: ActorReferenceId,
) -> Option<String> {
    let fref = world.state(actor).ok()?.frame_id()?;
    resolve_frame_ref_stable_name(arena, fref)
}

pub(super) fn resolve_program_stable_name(
    program: &crate::original_program::CProgram,
) -> Option<String> {
    let raw = program.name()?.c_bytes()?;
    let nul_trimmed = raw.split(|&b| b == 0).next().unwrap_or_default();
    let decoded = String::from_utf8_lossy(nul_trimmed);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bounded = truncate_utf8_bytes(trimmed, 256);
    (!bounded.trim().is_empty()).then_some(bounded)
}
