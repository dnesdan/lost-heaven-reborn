//! Mission random morph weights (`C_rmorf`, `InitStep::RmorfAndDriverRestore`).
//!
//! Reference: mafia-re `c894500`, `game/mission/C_rmorf.h`,
//! `game/mission/C_rmorf.cpp:1-345`.
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `RMRF_S_SETREF::LoadRAWSet`: VA `0x4990d0` (RVA `0x990d0`)
//! - `C_rmorf::C_rmorf`: VA `0x499280` (RVA `0x99280`)
//! - `C_rmorf::Mission_Start`: VA `0x499330` (RVA `0x99330`)
//! - `C_rmorf::Mission_Done`: VA `0x499560` (RVA `0x99560`)
//! - `C_rmorf::Tick`: VA `0x4995b0` (RVA `0x995b0`)
//! - Path format string VA `0x63495c`: `"missions\\%s\\rmorf.bin"`
#![forbid(unsafe_code)]

use crate::game_housekeeping::GameRandomSource;
use crate::script_scheduler::FrameReferenceId;

/// The single `rmorf.bin` version accepted by `C_rmorf::Mission_Start` (`0.1f`).
pub const RMORF_VERSION: f32 = 0.1_f32;
/// Byte size of `S_rmorf_header` (`size: i32`, `version: f32`, `num_sets: i32`).
pub const RMORF_HEADER_SIZE: usize = 12;
/// Maximum morph regions per set (`C_rmorf.cpp:38`).
pub const RMORF_MAX_REGIONS: usize = 16;
/// Maximum morph levels per set (`C_rmorf.cpp:39`).
pub const RMORF_MAX_LEVELS: usize = 8;

/// Half-cosine smooth interpolation mode (`C_rmorf.cpp:42`).
pub const RMORF_MODE_SMOOTH: u32 = 1;
/// Cyclic shift mode: each level takes the previous level's weight (`C_rmorf.cpp:43`).
pub const RMORF_MODE_CYCLE: u32 = 0x80;

/// Formats the relative archive path `missions\<name>\rmorf.bin` matching
/// `Game.exe` string VA `0x63495c` (`C_rmorf.cpp:176`).
pub fn rmorf_mission_path(mission_name: &str) -> String {
    format!("missions\\{mission_name}\\rmorf.bin")
}

/// Resolved morphable visual entry belonging to one [`RmorfSet`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RmorfVisualHandle {
    pub frame: FrameReferenceId,
    pub num_levels: u32,
    pub num_regions: u32,
}

/// Host scene/visual contract for `LoadRAWSet` (`0x4990d0`) and `Tick`
/// (`0x4995b0`).
pub trait RmorfVisualBackend {
    fn find_visual(&self, name: &str) -> Option<RmorfVisualHandle>;
    fn set_weight(&mut self, frame: FrameReferenceId, region: u32, level: u32, weight: f32);
}

/// Random number source for `C_rmorf::Tick` (`rand()` calls in `0x4995b0`).
pub trait RmorfRandom {
    fn next_rand(&mut self) -> u32;
}

impl RmorfRandom for GameRandomSource {
    fn next_rand(&mut self) -> u32 {
        self.next_raw().unwrap_or(0)
    }
}

/// Outcome of loading optional `missions\<name>\rmorf.bin`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RmorfLoadOutcome {
    /// File was absent; `C_rmorf::Mission_Start` leaves `sets` unchanged.
    Missing,
    /// Header version did not equal [`RMORF_VERSION`] (`0.1f`).
    UnsupportedVersion(f32),
    /// Header declared no payload beyond the 12-byte header.
    EmptyPayload,
    /// Parsed `loaded_sets` set records into the head-first set list.
    Loaded { loaded_sets: usize },
}

/// Parse error for malformed non-empty `rmorf.bin` payloads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RmorfParseError {
    TruncatedHeader {
        observed: usize,
    },
    InvalidDeclaredSize {
        declared: i32,
        observed: usize,
    },
    NegativeSetCount {
        num_sets: i32,
    },
    TruncatedSetHeader {
        set_index: usize,
    },
    UnterminatedVisualName {
        set_index: usize,
        visual_index: usize,
    },
}

/// Parsed `RMRF_S_SETREF` (`C_rmorf.cpp:48-108`).
#[derive(Clone, Debug, PartialEq)]
pub struct RmorfSet {
    pub count: i32,
    pub visual_names: Vec<String>,
    pub visuals: Vec<Option<RmorfVisualHandle>>,
    pub num_levels: u32,
    pub num_regions: u32,
    pub time: u32,
    pub period: u32,
    pub weights: [[f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS],
    pub deltas: [[f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS],
    pub mode: u32,
    pub period_base: u32,
    pub period_rand: u32,
    pub count_base: u32,
    pub count_rand: u32,
}

impl RmorfSet {
    /// Native `RMRF_S_SETREF` constructor defaults (`C_rmorf.cpp:67-91`):
    /// level 0 of every region starts at weight `1.0`, all other weights and
    /// all deltas start at `0.0`.
    pub fn new_default() -> Self {
        let mut weights = [[0.0_f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS];
        for row in &mut weights {
            row[0] = 1.0;
        }
        Self {
            count: 0,
            visual_names: Vec::new(),
            visuals: Vec::new(),
            num_levels: 0,
            num_regions: 0,
            time: 0,
            period: 0,
            weights,
            deltas: [[0.0_f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS],
            mode: 0,
            period_base: 1000,
            period_rand: 1,
            count_base: 1,
            count_rand: 1,
        }
    }
}

/// Owned `C_rmorf` state (`game.h:506`).
///
/// Sets are stored head-first matching native `RMRF_S_SETREF::LoadRAWSet`
/// (`*list = new RMRF_S_SETREF(*list)`), so iterating `sets` visits sets in
/// exact native linked-list order (last-loaded set first).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RmorfState {
    sets: Vec<RmorfSet>,
}

impl RmorfState {
    /// `C_rmorf::C_rmorf` (VA `0x499280`).
    pub fn new() -> Self {
        Self { sets: Vec::new() }
    }

    pub fn sets(&self) -> &[RmorfSet] {
        &self.sets
    }

    pub fn sets_mut(&mut self) -> &mut [RmorfSet] {
        &mut self.sets
    }

    pub fn len(&self) -> usize {
        self.sets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sets.is_empty()
    }

    /// `C_rmorf::Mission_Start` (VA `0x499330`, `C_rmorf.cpp:173-204`) over an
    /// optional raw `missions\<name>\rmorf.bin` byte slice.
    pub fn mission_start<B: RmorfVisualBackend>(
        &mut self,
        file_bytes: Option<&[u8]>,
        backend: &B,
    ) -> Result<RmorfLoadOutcome, RmorfParseError> {
        let Some(bytes) = file_bytes else {
            return Ok(RmorfLoadOutcome::Missing);
        };
        if bytes.len() < RMORF_HEADER_SIZE {
            return Err(RmorfParseError::TruncatedHeader {
                observed: bytes.len(),
            });
        }
        let declared_size = read_i32_le(bytes, 0);
        let version = f32::from_bits(read_u32_le(bytes, 4));
        let num_sets = read_i32_le(bytes, 8);

        if version != RMORF_VERSION {
            return Ok(RmorfLoadOutcome::UnsupportedVersion(version));
        }
        if declared_size == RMORF_HEADER_SIZE as i32 {
            return Ok(RmorfLoadOutcome::EmptyPayload);
        }
        if declared_size < RMORF_HEADER_SIZE as i32 || (declared_size as usize) > bytes.len() {
            return Err(RmorfParseError::InvalidDeclaredSize {
                declared: declared_size,
                observed: bytes.len(),
            });
        }
        if num_sets < 0 {
            return Err(RmorfParseError::NegativeSetCount { num_sets });
        }

        let payload = &bytes[RMORF_HEADER_SIZE..declared_size as usize];
        let mut cursor = 0usize;
        let count = num_sets as usize;
        for set_index in 0..count {
            let (set, next_cursor) = load_raw_set(payload, cursor, set_index, backend)?;
            cursor = next_cursor;
            // Native LoadRAWSet inserts each new set at the head of `sets`.
            self.sets.insert(0, set);
        }
        Ok(RmorfLoadOutcome::Loaded { loaded_sets: count })
    }

    /// `C_rmorf::Mission_Done` (VA `0x499560`, `C_rmorf.cpp:218-223`):
    /// releases all loaded morph sets.
    pub fn mission_done(&mut self) {
        self.sets.clear();
    }

    /// `C_rmorf::Tick(int time)` (VA `0x4995b0`, `C_rmorf.cpp:229-345`).
    pub fn tick<R: RmorfRandom, B: RmorfVisualBackend>(
        &mut self,
        time: i32,
        rng: &mut R,
        backend: &mut B,
    ) {
        if time <= 0 || self.sets.is_empty() {
            return;
        }
        let dt = time as u32;
        for set in &mut self.sets {
            let num_regions = (set.num_regions as usize).min(RMORF_MAX_REGIONS);
            let num_levels = (set.num_levels as usize).min(RMORF_MAX_LEVELS);

            set.time = set.time.wrapping_add(dt);
            if set.time >= set.period {
                if set.period == 0 {
                    set.time = 0;
                } else {
                    set.time %= set.period;
                }
                set.period = set.period_base;
                if set.period_rand > 1 {
                    set.period = set.period.wrapping_add(rng.next_rand() % set.period_rand);
                }
                if set.time >= set.period {
                    set.time = 0;
                }

                if num_levels > 0 && num_regions > 0 {
                    if (set.mode & RMORF_MODE_CYCLE) != 0 {
                        for r in 0..num_regions {
                            for l in 0..num_levels {
                                set.weights[r][l] += set.deltas[r][l];
                            }
                            set.deltas[r][0] = set.weights[r][num_levels - 1] - set.weights[r][0];
                            for l in 1..num_levels {
                                set.deltas[r][l] = set.weights[r][l - 1] - set.weights[r][l];
                            }
                        }
                    } else {
                        for r in 0..num_regions {
                            let mut share = [0u32; RMORF_MAX_LEVELS];
                            let mut num_off = num_levels;
                            for ((weight, &delta), slot) in set.weights[r][..num_levels]
                                .iter_mut()
                                .zip(&set.deltas[r][..num_levels])
                                .zip(&mut share[..num_levels])
                            {
                                *weight += delta;
                                if *weight > 0.0 {
                                    num_off -= 1;
                                    *slot = 1;
                                } else {
                                    *slot = 0;
                                }
                            }
                            let mut total = 0u32;
                            let mut num = set.count_base;
                            if set.count_rand > 1 {
                                num = num.wrapping_add(rng.next_rand() % set.count_rand);
                            }
                            if num == 0 {
                                num = 1;
                            }
                            if (num as usize) > num_levels {
                                num = num_levels as u32;
                            }
                            if num_off <= num as usize {
                                for slot in &mut share[..num_levels] {
                                    *slot = if *slot != 0 { 0 } else { 2 };
                                }
                                num -= num_off as u32;
                            }
                            while num > 0 {
                                let mut picked = None;
                                // Native `do { i = rand() % num_levels; } while (share[i]);`
                                // bounded for safety against degenerate stub RNGs.
                                for _ in 0..(num_levels * 64) {
                                    let candidate = (rng.next_rand() as usize) % num_levels;
                                    if share[candidate] == 0 {
                                        picked = Some(candidate);
                                        break;
                                    }
                                }
                                let idx = picked.unwrap_or_else(|| {
                                    share[..num_levels]
                                        .iter()
                                        .position(|&slot| slot == 0)
                                        .unwrap_or(0)
                                });
                                share[idx] = 2;
                                num -= 1;
                            }
                            for slot in &mut share[..num_levels] {
                                if *slot == 2 {
                                    *slot = (rng.next_rand() % 10) + 1;
                                    total += *slot;
                                } else {
                                    *slot = 0;
                                }
                            }
                            for ((delta, &weight), &slot) in set.deltas[r][..num_levels]
                                .iter_mut()
                                .zip(&set.weights[r][..num_levels])
                                .zip(&share[..num_levels])
                            {
                                if slot != 0 {
                                    *delta = (slot as f32) / (total as f32) - weight;
                                } else {
                                    *delta = -weight;
                                }
                            }
                        }
                    }
                }
            }

            let mut t = if set.period > 0 {
                (set.time as f32) / (set.period as f32)
            } else {
                0.0
            };
            // Native `switch (s->mode) { case RMORF_MODE_SMOOTH: ... }` (exact == 1).
            if set.mode == RMORF_MODE_SMOOTH {
                t = (1.0 - (t * std::f32::consts::PI).cos()) * 0.5;
            }

            let mut interpolated = [[0.0_f32; RMORF_MAX_LEVELS]; RMORF_MAX_REGIONS];
            for ((interp_row, weight_row), delta_row) in interpolated[..num_regions]
                .iter_mut()
                .zip(&set.weights[..num_regions])
                .zip(&set.deltas[..num_regions])
            {
                for ((out, &weight), &delta) in interp_row[..num_levels]
                    .iter_mut()
                    .zip(&weight_row[..num_levels])
                    .zip(&delta_row[..num_levels])
                {
                    *out = weight + delta * t;
                }
            }

            for visual in set.visuals.iter().flatten() {
                let visual_regions = (visual.num_regions as usize).min(RMORF_MAX_REGIONS);
                for (r, interp_row) in interpolated[..visual_regions].iter().enumerate() {
                    for (l, &weight) in interp_row[..num_levels].iter().enumerate() {
                        backend.set_weight(visual.frame, r as u32, l as u32, weight);
                    }
                }
            }
        }
    }
}

/// `RMRF_S_SETREF::LoadRAWSet` (VA `0x4990d0`, `C_rmorf.cpp:123-153`).
fn load_raw_set<B: RmorfVisualBackend>(
    payload: &[u8],
    offset: usize,
    set_index: usize,
    backend: &B,
) -> Result<(RmorfSet, usize), RmorfParseError> {
    const SET_HEADER_BYTES: usize = 24; // 6 little-endian u32s
    if offset + SET_HEADER_BYTES > payload.len() {
        return Err(RmorfParseError::TruncatedSetHeader { set_index });
    }
    let mut set = RmorfSet::new_default();
    set.count = read_i32_le(payload, offset);
    set.mode = read_u32_le(payload, offset + 4);
    set.period_base = read_u32_le(payload, offset + 8);
    set.period_rand = read_u32_le(payload, offset + 12);
    set.count_base = read_u32_le(payload, offset + 16);
    set.count_rand = read_u32_le(payload, offset + 20);

    let mut cursor = offset + SET_HEADER_BYTES;
    if set.count >= 1 {
        let visual_count = set.count as usize;
        set.visual_names.reserve(visual_count);
        set.visuals.reserve(visual_count);
        for visual_index in 0..visual_count {
            let rel_nul = payload[cursor..].iter().position(|&b| b == 0).ok_or(
                RmorfParseError::UnterminatedVisualName {
                    set_index,
                    visual_index,
                },
            )?;
            let name = String::from_utf8_lossy(&payload[cursor..cursor + rel_nul]).into_owned();
            cursor += rel_nul + 1;
            let resolved = backend.find_visual(&name);
            set.visual_names.push(name);
            set.visuals.push(resolved);
        }
        // Native takes `data[0]->NumLevels()` and max `NumRegions()` across all visuals.
        if let Some(first) = set.visuals.first().copied().flatten() {
            set.num_levels = first.num_levels;
            set.num_regions = first.num_regions;
        }
        for visual in set.visuals.iter().skip(1).flatten() {
            if set.num_regions < visual.num_regions {
                set.num_regions = visual.num_regions;
            }
        }
    }
    Ok((set, cursor))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_i32_le(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_housekeeping::GameRandom;
    use std::collections::BTreeMap;

    fn frame(id: u32) -> FrameReferenceId {
        FrameReferenceId::from_existing(id)
    }

    struct MockVisualBackend {
        visuals: BTreeMap<String, RmorfVisualHandle>,
        weights: BTreeMap<(u32, u32, u32), f32>,
    }

    impl MockVisualBackend {
        fn new() -> Self {
            Self {
                visuals: BTreeMap::new(),
                weights: BTreeMap::new(),
            }
        }

        fn insert(&mut self, name: &str, id: u32, num_levels: u32, num_regions: u32) {
            self.visuals.insert(
                name.to_owned(),
                RmorfVisualHandle {
                    frame: frame(id),
                    num_levels,
                    num_regions,
                },
            );
        }
    }

    impl RmorfVisualBackend for MockVisualBackend {
        fn find_visual(&self, name: &str) -> Option<RmorfVisualHandle> {
            self.visuals.get(name).copied()
        }

        fn set_weight(&mut self, frame: FrameReferenceId, region: u32, level: u32, weight: f32) {
            self.weights
                .insert((frame.identity(), region, level), weight);
        }
    }

    type RmorfTestSet<'a> = (u32, u32, u32, u32, u32, &'a [&'a str]);

    fn build_rmorf_bin(version: f32, sets: &[RmorfTestSet<'_>]) -> Vec<u8> {
        let mut payload = Vec::new();
        for &(mode, period_base, period_rand, count_base, count_rand, names) in sets {
            payload.extend_from_slice(&(names.len() as i32).to_le_bytes());
            payload.extend_from_slice(&mode.to_le_bytes());
            payload.extend_from_slice(&period_base.to_le_bytes());
            payload.extend_from_slice(&period_rand.to_le_bytes());
            payload.extend_from_slice(&count_base.to_le_bytes());
            payload.extend_from_slice(&count_rand.to_le_bytes());
            for name in names {
                payload.extend_from_slice(name.as_bytes());
                payload.push(0);
            }
        }
        let total_size = (RMORF_HEADER_SIZE + payload.len()) as i32;
        let mut out = Vec::with_capacity(total_size as usize);
        out.extend_from_slice(&total_size.to_le_bytes());
        out.extend_from_slice(&version.to_bits().to_le_bytes());
        out.extend_from_slice(&(sets.len() as i32).to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }

    #[test]
    fn mission_path_matches_native_format() {
        assert_eq!(
            rmorf_mission_path("mise01-mesto"),
            "missions\\mise01-mesto\\rmorf.bin"
        );
    }

    #[test]
    fn missing_and_bad_version_files_leave_state_empty() {
        let mut state = RmorfState::new();
        let backend = MockVisualBackend::new();

        assert_eq!(
            state.mission_start(None, &backend),
            Ok(RmorfLoadOutcome::Missing)
        );
        assert!(state.is_empty());

        let bad_ver = build_rmorf_bin(0.2, &[(0, 1000, 1, 1, 1, &["mesh0"])]);
        assert_eq!(
            state.mission_start(Some(&bad_ver), &backend),
            Ok(RmorfLoadOutcome::UnsupportedVersion(0.2))
        );
        assert!(state.is_empty());

        let empty_payload = build_rmorf_bin(RMORF_VERSION, &[]);
        assert_eq!(
            state.mission_start(Some(&empty_payload), &backend),
            Ok(RmorfLoadOutcome::EmptyPayload)
        );
        assert!(state.is_empty());
    }

    #[test]
    fn parses_multiple_sets_head_first_with_max_regions_and_cleans_up() {
        let mut backend = MockVisualBackend::new();
        backend.insert("tree_a", 10, 3, 1);
        backend.insert("tree_b", 11, 3, 2);
        backend.insert("flag_a", 20, 4, 1);

        let bytes = build_rmorf_bin(
            RMORF_VERSION,
            &[
                (RMORF_MODE_CYCLE, 1000, 1, 1, 1, &["tree_a", "tree_b"]),
                (RMORF_MODE_SMOOTH, 2000, 1, 1, 1, &["flag_a"]),
            ],
        );

        let mut state = RmorfState::new();
        assert_eq!(
            state.mission_start(Some(&bytes), &backend),
            Ok(RmorfLoadOutcome::Loaded { loaded_sets: 2 })
        );
        assert_eq!(state.len(), 2);
        // Head-first list: second set ("flag_a") is at index 0, first set at index 1.
        assert_eq!(state.sets()[0].visual_names, vec!["flag_a"]);
        assert_eq!(state.sets()[0].num_levels, 4);
        assert_eq!(state.sets()[0].num_regions, 1);

        assert_eq!(state.sets()[1].visual_names, vec!["tree_a", "tree_b"]);
        assert_eq!(state.sets()[1].num_levels, 3);
        assert_eq!(state.sets()[1].num_regions, 2);

        state.mission_done();
        assert!(state.is_empty());
    }

    #[test]
    fn cycle_mode_rotates_weights_across_levels() {
        let mut backend = MockVisualBackend::new();
        backend.insert("v0", 1, 3, 1);
        let bytes = build_rmorf_bin(RMORF_VERSION, &[(RMORF_MODE_CYCLE, 1000, 1, 1, 1, &["v0"])]);

        let mut state = RmorfState::new();
        state.mission_start(Some(&bytes), &backend).unwrap();
        let rng_owner = GameRandom::default();
        let mut rng = rng_owner.source();

        // First tick (dt=10): period was 0 -> resets time=0, period=1000,
        // deltas become [w[2]-w[0], w[0]-w[1], w[1]-w[2]] = [-1, 1, 0], t=0.
        state.tick(10, &mut rng, &mut backend);
        assert!((backend.weights[&(1, 0, 0)] - 1.0).abs() < 1e-6);
        assert!((backend.weights[&(1, 0, 1)] - 0.0).abs() < 1e-6);
        assert!((backend.weights[&(1, 0, 2)] - 0.0).abs() < 1e-6);

        // Halfway through period (dt=500): t=0.5 -> [0.5, 0.5, 0.0].
        state.tick(500, &mut rng, &mut backend);
        assert!((backend.weights[&(1, 0, 0)] - 0.5).abs() < 1e-6);
        assert!((backend.weights[&(1, 0, 1)] - 0.5).abs() < 1e-6);
        assert!((backend.weights[&(1, 0, 2)] - 0.0).abs() < 1e-6);

        // Crossing period end (dt=500 -> time=1000 >= 1000): weights shift to [0, 1, 0],
        // new deltas [0, -1, 1], time=0 -> [0, 1, 0].
        state.tick(500, &mut rng, &mut backend);
        assert!((backend.weights[&(1, 0, 0)] - 0.0).abs() < 1e-6);
        assert!((backend.weights[&(1, 0, 1)] - 1.0).abs() < 1e-6);
        assert!((backend.weights[&(1, 0, 2)] - 0.0).abs() < 1e-6);
    }

    #[test]
    fn smooth_random_mode_produces_unit_sum_weights() {
        let mut backend = MockVisualBackend::new();
        backend.insert("cloth", 5, 4, 2);
        let bytes = build_rmorf_bin(
            RMORF_VERSION,
            &[(RMORF_MODE_SMOOTH, 1000, 1, 2, 1, &["cloth"])],
        );

        let mut state = RmorfState::new();
        state.mission_start(Some(&bytes), &backend).unwrap();
        let mut rng_owner = GameRandom::default();
        rng_owner.seed(12345);
        let mut rng = rng_owner.source();

        // Non-positive dt is a no-op.
        state.tick(0, &mut rng, &mut backend);
        assert!(backend.weights.is_empty());

        state.tick(100, &mut rng, &mut backend);
        state.tick(250, &mut rng, &mut backend);

        for region in 0..2 {
            let sum: f32 = (0..4).map(|lvl| backend.weights[&(5, region, lvl)]).sum();
            assert!((sum - 1.0).abs() < 1e-5, "region {region} sum = {sum}");
        }
    }
}
