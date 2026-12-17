//! Inter-city collision boxes, traffic generator selection timer, and fires
//! list (`InitStep::InterCityAndTraffic`).
//!
//! Reference: mafia-re `c894500`, `game/mission/game.cpp:181-218, 596-599,
//! 7331-7450`, `game/tools.h:17-41, 235-267`, and `game/collision/g_colls.h:52,
//! 98`. Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `C_game::InterCity_GameInit`: VA `0x5bab80` (RVA `0x1bab80`)
//! - `AddInterCityBox`: VA `0x5bb570` (RVA `0x1bb570`)
//! - `C_game::InterCity_GameDoneInGameDone`: VA `0x5bbb20` (RVA `0x1bbb20`)
//! - `C_game::SetActiveTrafficP`: inline at `game.cpp:181-218`
#![forbid(unsafe_code)]

use crate::native_matrix::InverseUnavailable;
use crate::native_transform::{vector_length, vector_sub, MakeUnavailable, SMatrix, SQuat};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// Native `DYNCOLL_OBB` (`mafia-re/game/collision/g_colls.h:52`).
pub const DYNCOLL_OBB: u32 = 0x40;
/// Native `DYNCOLLF_TRIGGER` (`mafia-re/game/collision/g_colls.h:98`).
pub const DYNCOLLF_TRIGGER: u32 = 0x4000;
/// Native `traffic_timer.Reset(6000)` period in milliseconds (`game.cpp:597`).
pub const TRAFFIC_TIMER_PERIOD_MS: u32 = 6000;
/// Mission name that appends the four extra inter-city boxes (`Game.exe`
/// string at VA `0x63787c`, `game.cpp:7382`).
pub const MISE16_CITY_MISSION_NAME: &str = "mise16-mesto";

/// Static specification of one inter-city collision OBB (`game.cpp:7389-7417`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InterCityBoxSpec {
    pub pos: [f32; 3],
    pub axis: [f32; 3],
    pub angle_deg: f32,
    pub scale: [f32; 3],
}

/// The 9 base inter-city OBB specs created whenever the city base-block cache
/// is open (`game.cpp:7389-7406`, VA `0x5bab80`).
pub const INTER_CITY_BASE_SPECS: [InterCityBoxSpec; 9] = [
    InterCityBoxSpec {
        pos: [561.601, -0.364, 13.733],
        axis: [-0.061, -0.991, -0.12],
        angle_deg: 65.83,
        scale: [22.15, 2.955, 0.358],
    },
    InterCityBoxSpec {
        pos: [-764.324, 5.911, 466.544],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 179.445,
        scale: [1.604, 3.066, 0.347],
    },
    InterCityBoxSpec {
        pos: [-775.669, 5.664, 466.665],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 177.698,
        scale: [3.134, 3.642, 0.158],
    },
    InterCityBoxSpec {
        pos: [-780.123, 5.041, 466.292],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 179.445,
        scale: [3.138, 3.066, 0.347],
    },
    InterCityBoxSpec {
        pos: [-742.653, 5.641, 467.539],
        axis: [0.007, 0.969, 0.246],
        angle_deg: 179.66,
        scale: [1.546, 1.0, 2.371],
    },
    InterCityBoxSpec {
        pos: [-735.396, 5.641, 462.545],
        axis: [0.245, 0.942, 0.23],
        angle_deg: 94.16,
        scale: [1.546, 1.0, 2.371],
    },
    InterCityBoxSpec {
        pos: [-735.561, 5.715, 450.99],
        axis: [0.185, 0.968, 0.17],
        angle_deg: 92.645,
        scale: [2.127, 1.0, 2.371],
    },
    InterCityBoxSpec {
        pos: [-735.349, 6.378, 450.0],
        axis: [0.185, 0.968, 0.17],
        angle_deg: 92.645,
        scale: [0.28, 1.0, 2.371],
    },
    InterCityBoxSpec {
        pos: [-735.319, 6.378, 451.956],
        axis: [0.185, 0.968, 0.17],
        angle_deg: 92.645,
        scale: [0.28, 1.0, 2.371],
    },
];

/// The 4 additional inter-city OBB specs created only in `mise16-mesto`
/// (`game.cpp:7407-7417`, bringing the total to 13).
pub const INTER_CITY_MISE16_EXTRA_SPECS: [InterCityBoxSpec; 4] = [
    InterCityBoxSpec {
        pos: [-338.627, 14.89, 188.401],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 90.0,
        scale: [1.036, 5.0, 12.43],
    },
    InterCityBoxSpec {
        pos: [-351.433, 13.947, 188.491],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 90.0,
        scale: [1.0, 5.0, 13.34],
    },
    InterCityBoxSpec {
        pos: [-351.433, 14.919, 153.997],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 90.0,
        scale: [1.0, 5.0, 13.34],
    },
    InterCityBoxSpec {
        pos: [-338.627, 15.861, 153.906],
        axis: [0.0, -1.0, 0.0],
        angle_deg: 90.0,
        scale: [1.036, 5.0, 12.43],
    },
];

/// Error returned while constructing an inter-city box matrix or inverse.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InterCityError {
    Rotation(MakeUnavailable),
    Inverse(InverseUnavailable),
    SingularMatrix,
}

/// Constructed inter-city dynamic collision OBB (`AddInterCityBox`, VA `0x5bb570`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InterCityBox {
    pub coll_type: u32,
    pub flags: u32,
    pub bsphere_pos: [f32; 3],
    pub bsphere_radius: f32,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub rotation: SQuat,
    pub scale: [f32; 3],
    pub matrix: SMatrix,
    pub inv_matrix: SMatrix,
    pub dummy_frame: Option<FrameReferenceId>,
}

/// Builds one inter-city box exactly as `AddInterCityBox` (`0x5bb570`,
/// `game.cpp:7331-7367`) constructs it from a unit dummy box `[-0.5, 0.5]^3`.
pub fn build_inter_city_box(spec: &InterCityBoxSpec) -> Result<InterCityBox, InterCityError> {
    let angle_rad = spec.angle_deg * std::f32::consts::PI / 180.0;
    let rotation = SQuat::try_make_axis_angle_reduced(spec.axis, angle_rad)
        .map_err(InterCityError::Rotation)?;

    // Unit dummy bbox is [-0.5, -0.5, -0.5]..[0.5, 0.5, 0.5], so max - min = [1, 1, 1].
    let unit_half_diag = vector_length([1.0, 1.0, 1.0]) * 0.5;
    let scale_half_mag = vector_length(spec.scale) * 0.5;
    let bsphere_radius = unit_half_diag * scale_half_mag;

    let bbox_min = [
        -0.5 * spec.scale[0],
        -0.5 * spec.scale[1],
        -0.5 * spec.scale[2],
    ];
    let bbox_max = [
        0.5 * spec.scale[0],
        0.5 * spec.scale[1],
        0.5 * spec.scale[2],
    ];

    let mut matrix = rotation.rotation_matrix();
    matrix.elements[12] = spec.pos[0];
    matrix.elements[13] = spec.pos[1];
    matrix.elements[14] = spec.pos[2];

    let (inv_matrix, invertible) = matrix.inverse().map_err(InterCityError::Inverse)?;
    if !invertible {
        return Err(InterCityError::SingularMatrix);
    }

    Ok(InterCityBox {
        coll_type: DYNCOLL_OBB,
        flags: DYNCOLLF_TRIGGER,
        bsphere_pos: spec.pos,
        bsphere_radius,
        bbox_min,
        bbox_max,
        rotation,
        scale: spec.scale,
        matrix,
        inv_matrix,
        dummy_frame: None,
    })
}

/// Optional host backend for registering/unregistering inter-city dummy frames
/// and dynamic collision objects with `gifCollision` (`DynInsert` / `DynErase`).
pub trait InterCityBackend {
    fn create_dummy_frame(&mut self, spec: &InterCityBoxSpec, rotation: SQuat) -> FrameReferenceId;
    fn dyn_insert(&mut self, index: usize, coll: &InterCityBox);
    fn dyn_erase(&mut self, index: usize, coll: &InterCityBox);
    fn release_dummy_frame(&mut self, frame: FrameReferenceId);
}

/// Owned inter-city boundary OBB state (`C_game::inter_city_*`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InterCityState {
    boxes: Vec<InterCityBox>,
}

impl InterCityState {
    pub fn new() -> Self {
        Self::default()
    }

    /// `C_game::InterCity_GameInit` (VA `0x5bab80`, `game.cpp:7372-7418`) without
    /// external collision/frame side effects. Builds 0 boxes when the city base
    /// cache is closed, 9 boxes for regular city missions, and 13 boxes for
    /// `mise16-mesto` (ASCII case-insensitive).
    pub fn game_init(
        &mut self,
        base_cache_open: bool,
        mission_name: &str,
    ) -> Result<usize, InterCityError> {
        self.boxes.clear();
        if !base_cache_open {
            return Ok(0);
        }
        let is_mise16 = mission_name.eq_ignore_ascii_case(MISE16_CITY_MISSION_NAME);
        let count = if is_mise16 {
            INTER_CITY_BASE_SPECS.len() + INTER_CITY_MISE16_EXTRA_SPECS.len()
        } else {
            INTER_CITY_BASE_SPECS.len()
        };
        let mut built = Vec::with_capacity(count);
        for spec in &INTER_CITY_BASE_SPECS {
            built.push(build_inter_city_box(spec)?);
        }
        if is_mise16 {
            for spec in &INTER_CITY_MISE16_EXTRA_SPECS {
                built.push(build_inter_city_box(spec)?);
            }
        }
        self.boxes = built;
        Ok(self.boxes.len())
    }

    /// `C_game::InterCity_GameInit` (VA `0x5bab80`) wired to a live frame and
    /// dynamic-collision backend.
    pub fn game_init_with_backend<B: InterCityBackend>(
        &mut self,
        base_cache_open: bool,
        mission_name: &str,
        backend: &mut B,
    ) -> Result<usize, InterCityError> {
        self.boxes.clear();
        if !base_cache_open {
            return Ok(0);
        }
        let is_mise16 = mission_name.eq_ignore_ascii_case(MISE16_CITY_MISSION_NAME);
        let specs = if is_mise16 {
            INTER_CITY_BASE_SPECS
                .iter()
                .chain(INTER_CITY_MISE16_EXTRA_SPECS.iter())
                .collect::<Vec<_>>()
        } else {
            INTER_CITY_BASE_SPECS.iter().collect::<Vec<_>>()
        };

        self.boxes.reserve(specs.len());
        for (index, spec) in specs.into_iter().enumerate() {
            let mut entry = build_inter_city_box(spec)?;
            entry.dummy_frame = Some(backend.create_dummy_frame(spec, entry.rotation));
            backend.dyn_insert(index, &entry);
            self.boxes.push(entry);
        }
        Ok(self.boxes.len())
    }

    /// `C_game::InterCity_GameDoneInGameDone` (VA `0x5bbb20`, `game.cpp:7423-7450`):
    /// clears all owned boxes and matrices.
    pub fn game_done(&mut self) {
        self.boxes.clear();
    }

    /// `C_game::InterCity_GameDoneInGameDone` (VA `0x5bbb20`) wired to a live
    /// backend: erases collisions and releases dummy frames in reverse index
    /// order (`for (int i = num_inter_city; i--;)`), then clears the storage.
    pub fn game_done_with_backend<B: InterCityBackend>(&mut self, backend: &mut B) {
        for index in (0..self.boxes.len()).rev() {
            let entry = &self.boxes[index];
            backend.dyn_erase(index, entry);
            if let Some(frame) = entry.dummy_frame {
                backend.release_dummy_frame(frame);
            }
        }
        self.boxes.clear();
    }

    pub fn boxes(&self) -> &[InterCityBox] {
        &self.boxes
    }

    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }
}

/// Native `S_timer` (`mafia-re/game/tools.h:17-41`) used for `traffic_timer`
/// (`Reset(6000)` at `game.cpp:597`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrafficTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for TrafficTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl TrafficTimer {
    pub const fn new(period: u32) -> Self {
        Self { time: 0, period }
    }

    /// `S_timer::Reset(p)` (`tools.h:26-30`).
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    /// `S_timer::Tick(t)` (`tools.h:33-40`): adds `dt`, returning `false` while
    /// `time <= period`, otherwise subtracting `period` and returning `true`.
    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.wrapping_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time -= self.period;
        true
    }
}

/// Candidate `C_traffic_generator` inspected by `SetActiveTrafficP`
/// (`game.cpp:181-218`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficGeneratorCandidate {
    pub actor: ActorReferenceId,
    pub world_pos: [f32; 3],
    pub range: f32,
    pub no_range: bool,
    pub active: bool,
}

/// Result of [`select_active_traffic_generator`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrafficSelectionOutcome {
    /// `traffic_timer.Tick(dt)` returned `false`; candidates were untouched.
    NotDue,
    /// Timer fired and every candidate's `active` flag was updated.
    Evaluated { selected: Option<ActorReferenceId> },
}

/// `C_game::SetActiveTrafficP` (`game.cpp:181-218`).
///
/// Advances `timer` by `dt`. When the period expires, scans `candidates` in
/// reverse order, clearing every candidate's `active` flag:
/// - A ranged generator (`!no_range`) with `dist < range` becomes the selected
///   generator and latches `in_range = true` (because of reverse iteration, the
///   lowest-indexed in-range generator wins).
/// - A rangeless generator (`no_range`) wins only when no ranged generator has
///   matched yet (`!in_range`) and `dist < best` (starting from `1e30f`).
///
/// If a generator is chosen, its `active` flag is set to `true` and its actor
/// identity is returned so the caller can set `ACTSTATE_ACTIVE`.
pub fn select_active_traffic_generator(
    timer: &mut TrafficTimer,
    dt: u32,
    camera_world_pos: [f32; 3],
    candidates: &mut [TrafficGeneratorCandidate],
) -> TrafficSelectionOutcome {
    if !timer.tick(dt) {
        return TrafficSelectionOutcome::NotDue;
    }

    let mut best = 1e30_f32;
    let mut in_range = false;
    let mut selected_idx: Option<usize> = None;

    for i in (0..candidates.len()).rev() {
        let candidate = &mut candidates[i];
        candidate.active = false;
        let dist = vector_length(vector_sub(candidate.world_pos, camera_world_pos));
        if candidate.no_range {
            if !in_range && dist < best {
                best = dist;
                selected_idx = Some(i);
            }
        } else if dist < candidate.range {
            selected_idx = Some(i);
            in_range = true;
        }
    }

    let selected = selected_idx.map(|idx| {
        candidates[idx].active = true;
        candidates[idx].actor
    });
    TrafficSelectionOutcome::Evaluated { selected }
}

/// Convenience helper for the `InitStep::InterCityAndTraffic` traffic startup
/// lines (`game.cpp:597-598`): `traffic_timer.Reset(6000);
/// SetActiveTrafficP(traffic_timer.period + 1);`.
pub fn init_traffic_selection(
    timer: &mut TrafficTimer,
    camera_world_pos: [f32; 3],
    candidates: &mut [TrafficGeneratorCandidate],
) -> Option<ActorReferenceId> {
    timer.reset(TRAFFIC_TIMER_PERIOD_MS);
    match select_active_traffic_generator(timer, timer.period + 1, camera_world_pos, candidates) {
        TrafficSelectionOutcome::Evaluated { selected } => selected,
        TrafficSelectionOutcome::NotDue => None,
    }
}

/// Active fire instance (`C_fire`, `mafia-re/game/tools.h:235-267`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireEntry {
    pub pos: [f32; 3],
    pub frame: Option<FrameReferenceId>,
    pub life: i32,
    pub range_sq: f32,
    pub damage: f32,
    pub timer: TrafficTimer,
    pub sound: Option<FrameReferenceId>,
    pub hurts: bool,
    pub particle: i32,
}

/// Owned `C_game::fires` list (`game.h:518`, cleared at `game.cpp:599`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FiresState {
    fires: Vec<FireEntry>,
}

impl FiresState {
    pub fn new() -> Self {
        Self::default()
    }

    /// `fires.clear()` (`game.cpp:599`).
    pub fn clear(&mut self) {
        self.fires.clear();
    }

    pub fn push(&mut self, fire: FireEntry) {
        self.fires.push(fire);
    }

    pub fn len(&self) -> usize {
        self.fires.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fires.is_empty()
    }

    pub fn fires(&self) -> &[FireEntry] {
        &self.fires
    }

    pub fn fires_mut(&mut self) -> &mut [FireEntry] {
        &mut self.fires
    }

    /// Removes fires attached to `frame` (native `InvalidateActor` cleanup),
    /// returning removed entries so the caller can stop their sounds/particles.
    pub fn remove_for_frame(&mut self, frame: FrameReferenceId) -> Vec<FireEntry> {
        let mut removed = Vec::new();
        let mut i = 0;
        while i < self.fires.len() {
            if self.fires[i].frame == Some(frame) {
                removed.push(self.fires.swap_remove(i));
            } else {
                i += 1;
            }
        }
        removed
    }

    /// Advances every fire's `life` by `dt` ms (`game.cpp:2202-2212`,
    /// `C_fire::Tick` `tools.cpp:207-222`): burnt-out fires (`life < 0`) are
    /// swap-removed and returned for sound/particle teardown.
    pub fn tick_lifetimes(&mut self, dt: u32) -> Vec<FireEntry> {
        let mut expired = Vec::new();
        let mut i = 0;
        while i < self.fires.len() {
            self.fires[i].life = self.fires[i].life.wrapping_sub(dt as i32);
            if self.fires[i].life < 0 {
                expired.push(self.fires.swap_remove(i));
            } else {
                i += 1;
            }
        }
        expired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    fn frame(id: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(id)
    }

    struct RecordingBackend {
        next_frame: u32,
        inserted: Vec<usize>,
        erased: Vec<usize>,
        released: Vec<FrameReferenceId>,
    }

    impl RecordingBackend {
        fn new() -> Self {
            Self {
                next_frame: 100,
                inserted: Vec::new(),
                erased: Vec::new(),
                released: Vec::new(),
            }
        }
    }

    impl InterCityBackend for RecordingBackend {
        fn create_dummy_frame(
            &mut self,
            _spec: &InterCityBoxSpec,
            _rotation: SQuat,
        ) -> FrameReferenceId {
            let id = self.next_frame;
            self.next_frame += 1;
            frame(id)
        }

        fn dyn_insert(&mut self, index: usize, _coll: &InterCityBox) {
            self.inserted.push(index);
        }

        fn dyn_erase(&mut self, index: usize, _coll: &InterCityBox) {
            self.erased.push(index);
        }

        fn release_dummy_frame(&mut self, frame: FrameReferenceId) {
            self.released.push(frame);
        }
    }

    #[test]
    fn inter_city_closed_cache_builds_zero_boxes() {
        let mut state = InterCityState::new();
        let count = state.game_init(false, "mise16-mesto").unwrap();
        assert_eq!(count, 0);
        assert!(state.is_empty());
    }

    #[test]
    fn inter_city_standard_city_builds_9_boxes_with_valid_inverses() {
        let mut state = InterCityState::new();
        let count = state.game_init(true, "mise01-mesto").unwrap();
        assert_eq!(count, 9);

        for (idx, box_entry) in state.boxes().iter().enumerate() {
            assert_eq!(box_entry.coll_type, DYNCOLL_OBB);
            assert_eq!(box_entry.flags, DYNCOLLF_TRIGGER);
            assert_eq!(box_entry.bsphere_pos, INTER_CITY_BASE_SPECS[idx].pos);
            assert!(box_entry.bsphere_radius > 0.0);
            // matrix * inv_matrix ~= identity
            let prod = box_entry.matrix.mul_affine(&box_entry.inv_matrix);
            for row in 0..4 {
                for col in 0..4 {
                    let expected = if row == col { 1.0 } else { 0.0 };
                    let actual = prod.elements[row * 4 + col];
                    assert!(
                        (actual - expected).abs() < 1e-3,
                        "box {idx} ({row},{col}): expected {expected}, got {actual}"
                    );
                }
            }
        }
    }

    #[test]
    fn inter_city_mise16_case_insensitive_builds_13_boxes_and_tears_down_in_reverse() {
        let mut state = InterCityState::new();
        let mut backend = RecordingBackend::new();

        let count = state
            .game_init_with_backend(true, "MISE16-MESTO", &mut backend)
            .unwrap();
        assert_eq!(count, 13);
        assert_eq!(backend.inserted, (0..13).collect::<Vec<_>>());
        assert_eq!(state.boxes()[12].bsphere_pos, [-338.627, 15.861, 153.906]);
        assert_eq!(state.boxes()[12].bbox_min, [-0.518, -2.5, -6.215]);
        assert_eq!(state.boxes()[12].bbox_max, [0.518, 2.5, 6.215]);

        state.game_done_with_backend(&mut backend);
        assert!(state.is_empty());
        assert_eq!(backend.erased, (0..13).rev().collect::<Vec<_>>());
        assert_eq!(backend.released.len(), 13);
        assert_eq!(backend.released[0], frame(112));
        assert_eq!(backend.released[12], frame(100));
    }

    #[test]
    fn traffic_timer_reset_and_tick_semantics() {
        let mut timer = TrafficTimer::default();
        assert_eq!(timer.period, 200);
        timer.reset(TRAFFIC_TIMER_PERIOD_MS);
        assert_eq!(timer.time, 0);
        assert_eq!(timer.period, 6000);
        assert!(!timer.tick(6000)); // <= period does not fire
        assert_eq!(timer.time, 6000);
        assert!(timer.tick(1)); // 6001 > 6000 fires, leaves 1
        assert_eq!(timer.time, 1);
    }

    #[test]
    fn select_active_traffic_generator_prefers_ranged_over_rangeless() {
        let mut timer = TrafficTimer::default();
        let mut candidates = vec![
            TrafficGeneratorCandidate {
                actor: actor(1),
                world_pos: [1.0, 0.0, 0.0],
                range: 0.0,
                no_range: true,
                active: true,
            },
            TrafficGeneratorCandidate {
                actor: actor(2),
                world_pos: [20.0, 0.0, 0.0],
                range: 50.0,
                no_range: false,
                active: false,
            },
            TrafficGeneratorCandidate {
                actor: actor(3),
                world_pos: [10.0, 0.0, 0.0],
                range: 50.0,
                no_range: false,
                active: false,
            },
        ];

        // Reverse scan visits 3 (in range), then 2 (in range, overwrites gen),
        // then 1 (no_range, ignored because in_range is true).
        let selected = init_traffic_selection(&mut timer, [0.0, 0.0, 0.0], &mut candidates);
        assert_eq!(selected, Some(actor(2)));
        assert!(!candidates[0].active);
        assert!(candidates[1].active);
        assert!(!candidates[2].active);
        assert_eq!(timer.time, 1);
    }

    #[test]
    fn select_active_traffic_generator_falls_back_to_nearest_rangeless() {
        let mut timer = TrafficTimer::new(6000);
        let mut candidates = vec![
            TrafficGeneratorCandidate {
                actor: actor(10),
                world_pos: [100.0, 0.0, 0.0],
                range: 5.0,
                no_range: false,
                active: true,
            },
            TrafficGeneratorCandidate {
                actor: actor(11),
                world_pos: [40.0, 0.0, 0.0],
                range: 0.0,
                no_range: true,
                active: false,
            },
            TrafficGeneratorCandidate {
                actor: actor(12),
                world_pos: [15.0, 0.0, 0.0],
                range: 0.0,
                no_range: true,
                active: false,
            },
        ];

        assert_eq!(
            select_active_traffic_generator(&mut timer, 1000, [0.0, 0.0, 0.0], &mut candidates),
            TrafficSelectionOutcome::NotDue
        );
        assert!(candidates[0].active);

        let outcome =
            select_active_traffic_generator(&mut timer, 5001, [0.0, 0.0, 0.0], &mut candidates);
        assert_eq!(
            outcome,
            TrafficSelectionOutcome::Evaluated {
                selected: Some(actor(12))
            }
        );
        assert!(!candidates[0].active);
        assert!(!candidates[1].active);
        assert!(candidates[2].active);
    }

    #[test]
    fn fires_state_clear_and_lifetime_tick() {
        let mut fires = FiresState::new();
        fires.push(FireEntry {
            pos: [1.0, 2.0, 3.0],
            frame: Some(frame(5)),
            life: 500,
            range_sq: 4.0,
            damage: 10.0,
            timer: TrafficTimer::new(500),
            sound: None,
            hurts: true,
            particle: 1,
        });
        fires.push(FireEntry {
            pos: [4.0, 5.0, 6.0],
            frame: None,
            life: 2000,
            range_sq: 4.0,
            damage: 5.0,
            timer: TrafficTimer::new(500),
            sound: Some(frame(6)),
            hurts: false,
            particle: 2,
        });

        let expired = fires.tick_lifetimes(600);
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].particle, 1);
        assert_eq!(fires.len(), 1);
        assert_eq!(fires.fires()[0].life, 1400);

        fires.clear();
        assert!(fires.is_empty());
    }
}
