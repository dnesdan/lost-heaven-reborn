//! Session-level city base-block streaming (`C_cache_base_block::Tick`,
//! `ActivateBlock`, `DeactivateBlock`, `Close`) and `MarkInitialized` weather
//! application (`C_game::OsefujPocasi`) over [`MissionLoadSession`].
//!
//! Reference: mafia-re `c894500`, `game/mission/m_cache.cpp` (PC `0x4011f0`,
//! `0x4020b0`, `0x4025d0`, `0x402a50`) and `game/mission/game.cpp:988-989,
//! 6932-6967` (`C_game::OsefujPocasi` PC `0x5b9540`).
#![forbid(unsafe_code)]

use super::MissionLoadSession;
use crate::city_base_cache::{
    block_circle_contains, rewrite_unsupported_cache_model, CacheBaseBlock, CacheModelPlacement,
    CacheModelSet,
};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_weather_apply::SceneWeatherWordBackend;
use crate::mission_options::OPTION_HIGH;
use crate::mission_resources::ModelOpenPrediction;
use crate::model_loading::ModelArena;
use crate::native_precision::Pc24PrecisionState;
use crate::native_transform::SQuat;
use crate::scene_ownership::SceneKey;
use crate::scene_weather::SCENE_WORDS;
use std::collections::BTreeSet;

/// Outer deactivation hysteresis multiplier matching native `C_cache_base_block::Tick`
/// (`inner = 200.0`, `outer = 230.0`, ratio `1.15`; `m_cache.cpp:315`).
const BASE_BLOCKS_HYSTERESIS_FACTOR: f32 = 1.15;

/// Diagnostic summary returned by [`MissionLoadSession::tick_base_blocks_in_session`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BaseBlocksStreamReport {
    pub blocks_activated: usize,
    pub blocks_deactivated: usize,
    pub models_spawned: usize,
    pub models_failed_open: usize,
}

struct StreamObjectDescriptor {
    model_name: Vec<u8>,
    position: [f32; 3],
    rotation: SQuat,
    scale: [f32; 3],
    visual_scale: Option<[f32; 3]>,
}

pub(super) struct StreamBlockDescriptor {
    center_x: f32,
    center_z: f32,
    radius: f32,
    objects: Vec<StreamObjectDescriptor>,
}

fn ascii_lower(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(u8::to_ascii_lowercase).collect()
}

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn sanitize_vec3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    if v.iter().all(|c| c.is_finite()) {
        v
    } else {
        fallback
    }
}

fn sanitize_scale(v: [f32; 3]) -> [f32; 3] {
    if v.iter().all(|c| c.is_finite()) && v.iter().any(|&c| c != 0.0) {
        v
    } else {
        [1.0, 1.0, 1.0]
    }
}

fn sanitize_optional_visual_scale(v: [f32; 3]) -> Option<[f32; 3]> {
    if v.iter().all(|c| c.is_finite() && *c != 0.0) {
        Some(v)
    } else {
        None
    }
}

/// Normalize a `cache.bin` WXYZ quaternion and flush sub-`1e-12` export noise
/// to zero so it always stays inside LS3DF's PC24 verified scalar domain.
fn sanitize_cache_quat(wxyz: [f32; 4]) -> SQuat {
    let cleaned = wxyz.map(|c| {
        if !c.is_finite() || c.abs() < 1e-12 {
            0.0
        } else {
            c
        }
    });
    let norm_sq: f64 = cleaned.iter().map(|&c| f64::from(c) * f64::from(c)).sum();
    if !norm_sq.is_finite() || norm_sq < 1e-20 {
        return SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
    }
    let inv = 1.0 / norm_sq.sqrt();
    let normalized = cleaned.map(|c| {
        let v = (f64::from(c) * inv) as f32;
        if !v.is_finite() || v.abs() < 1e-12 {
            0.0
        } else {
            v
        }
    });
    SQuat { wxyz: normalized }
}

fn rewrite_model_name_bytes(raw: &[u8]) -> Vec<u8> {
    let trimmed = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
    std::str::from_utf8(trimmed)
        .ok()
        .and_then(rewrite_unsupported_cache_model)
        .map_or_else(
            || trimmed.to_vec(),
            |replacement| replacement.as_bytes().to_vec(),
        )
}

fn read_le_f32(bytes: &[u8], offset: usize) -> f32 {
    let slice: [u8; 4] = bytes[offset..offset + 4]
        .try_into()
        .expect("4-byte float slice");
    f32::from_le_bytes(slice)
}

/// Decode one `CacheModelPlacement` (`S_cache_model_inbb`, `+0x4..+0x44` in
/// `unknown_4`) when full `cache.bin` source geometry is unavailable on disk.
fn decode_staged_placement(
    placement: &CacheModelPlacement,
    model_sets: &[CacheModelSet],
) -> StreamObjectDescriptor {
    let model_name = model_sets
        .get(usize::from(placement.model_set))
        .map(|set| rewrite_model_name_bytes(&set.name))
        .unwrap_or_default();
    let raw = &placement.unknown_4;
    let position = sanitize_vec3(
        [
            read_le_f32(raw, 4),
            read_le_f32(raw, 8),
            read_le_f32(raw, 12),
        ],
        [0.0; 3],
    );
    let rotation = sanitize_cache_quat([
        read_le_f32(raw, 16),
        read_le_f32(raw, 20),
        read_le_f32(raw, 24),
        read_le_f32(raw, 28),
    ]);
    let scale = sanitize_scale([
        read_le_f32(raw, 32),
        read_le_f32(raw, 36),
        read_le_f32(raw, 40),
    ]);
    let visual_scale = sanitize_optional_visual_scale([
        read_le_f32(raw, 52),
        read_le_f32(raw, 56),
        read_le_f32(raw, 60),
    ]);
    StreamObjectDescriptor {
        model_name,
        position,
        rotation,
        scale,
        visual_scale,
    }
}

fn descriptors_from_staged_cache(
    blocks: &[CacheBaseBlock],
    model_sets: &[CacheModelSet],
) -> Vec<StreamBlockDescriptor> {
    blocks
        .iter()
        .map(|block| StreamBlockDescriptor {
            center_x: finite_or_zero(f32::from_bits(block.unknown_18)),
            center_z: finite_or_zero(f32::from_bits(block.unknown_1c)),
            radius: finite_or_zero(f32::from_bits(block.unknown_20)).max(0.0),
            objects: block
                .models
                .iter()
                .map(|placement| decode_staged_placement(placement, model_sets))
                .collect(),
        })
        .collect()
}

fn descriptors_from_parsed_cache(parsed: &lhr_assets::CityCache) -> Vec<StreamBlockDescriptor> {
    parsed
        .parts
        .iter()
        .map(|part| StreamBlockDescriptor {
            center_x: finite_or_zero(part.sphere_position[0]),
            center_z: finite_or_zero(part.sphere_position[1]),
            radius: finite_or_zero(part.sphere_radius).max(0.0),
            objects: part
                .objects
                .iter()
                .map(|obj| {
                    let model_name = rewrite_unsupported_cache_model(&obj.model)
                        .unwrap_or(obj.model.as_str())
                        .as_bytes()
                        .to_vec();
                    StreamObjectDescriptor {
                        model_name,
                        position: sanitize_vec3(obj.position, [0.0; 3]),
                        rotation: sanitize_cache_quat(obj.rotation_wxyz),
                        scale: sanitize_scale(obj.scale),
                        visual_scale: sanitize_optional_visual_scale(obj.secondary_scale),
                    }
                })
                .collect(),
        })
        .collect()
}

impl MissionLoadSession {
    fn installed_base_block_descriptors(&self) -> Option<Vec<StreamBlockDescriptor>> {
        let mission_bytes = self.open_mission_name.as_deref()?;
        let mission = std::str::from_utf8(mission_bytes).ok()?;
        let path = Self::open_cache_path(mission);
        let bytes = self.installation.read_optional(&path).ok()??;
        let parsed = lhr_assets::parse_city_cache(&bytes).ok()?;
        (parsed.parts.len() == self.base_cache.blocks().len())
            .then(|| descriptors_from_parsed_cache(&parsed))
    }

    /// Unlink and release every `FrameKey` in `frames` from the back. On any
    /// `Release` error the failing key is pushed back onto `frames` so retry
    /// or terminal disposal never drops or leaks ownership.
    fn release_streamed_frame_list(
        arena: &mut ModelArena,
        frames: &mut Vec<FrameKey>,
    ) -> Result<(), String> {
        while let Some(frame) = frames.pop() {
            let _ = arena.link_frame(frame, None, 0);
            if let Err(error) = arena.release(frame) {
                frames.push(frame);
                return Err(format!(
                    "base_cache streamed frame Release({frame:?}): {error:?}"
                ));
            }
        }
        Ok(())
    }

    /// Stream city `cache.bin` base-block prop/building models around
    /// `focus_pos` within `max_radius` (hysteresis deactivation beyond
    /// `max_radius * 1.15`, matching native `C_cache_base_block::Tick`).
    ///
    /// Returns `Ok(Default::default())` when `self.base_cache` is not open or
    /// when there is no live scene / primary sector.
    pub fn tick_base_blocks_in_session(
        &mut self,
        focus_pos: [f32; 3],
        max_radius: f32,
    ) -> Result<BaseBlocksStreamReport, String> {
        self.tick_base_blocks_in_session_bounded(focus_pos, max_radius, None)
    }

    /// Nearest-first bounded variant of [`Self::tick_base_blocks_in_session`]:
    /// activates at most `max_blocks` closest unstreamed blocks per call.
    pub fn tick_base_blocks_in_session_bounded(
        &mut self,
        focus_pos: [f32; 3],
        max_radius: f32,
        max_blocks: Option<usize>,
    ) -> Result<BaseBlocksStreamReport, String> {
        self.open_terminal_guard()?;
        if !focus_pos.iter().all(|v| v.is_finite()) || !max_radius.is_finite() {
            return Err("base_cache tick requires finite focus_pos and max_radius".into());
        }
        if !self.base_cache.is_open() {
            return Ok(BaseBlocksStreamReport::default());
        }
        let Some(scene) = self
            .scene()
            .map_err(|error| format!("base_cache tick scene: {error:?}"))?
        else {
            return Ok(BaseBlocksStreamReport::default());
        };
        let Ok(primary_sector) = self.arena.scene_primary_sector(scene) else {
            return Ok(BaseBlocksStreamReport::default());
        };
        let primary_sector = primary_sector.frame();
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                session.tick_base_blocks_inner(
                    scene,
                    primary_sector,
                    focus_pos,
                    max_radius,
                    max_blocks,
                )
            },
        )
    }

    fn tick_base_blocks_inner(
        &mut self,
        scene: SceneKey,
        primary_sector: FrameKey,
        focus_pos: [f32; 3],
        max_radius: f32,
        max_blocks: Option<usize>,
    ) -> Result<BaseBlocksStreamReport, String> {
        // Installation assets are stable for an open mission. Only cache a
        // successful, aligned decode. On a missing or invalid source, use
        // live staged placements for this tick and retry on the next one.
        if self.base_block_descriptors.is_none() {
            self.base_block_descriptors = self.installed_base_block_descriptors();
        }
        let blocks = match &self.base_block_descriptors {
            Some(blocks) => blocks,
            None => &descriptors_from_staged_cache(
                self.base_cache.blocks(),
                self.base_cache.model_sets(),
            ),
        };
        let mut report = BaseBlocksStreamReport::default();
        let outer_radius = max_radius * BASE_BLOCKS_HYSTERESIS_FACTOR;

        // 1. Deactivate streamed blocks whose bounding circle is outside
        // `max_radius * 1.15` (reverse pass matching `m_cache.cpp:326-330`).
        let mut i = self.base_cache_streamed_frames.len();
        while i > 0 {
            i -= 1;
            let block_idx = self.base_cache_streamed_frames[i].0;
            let keep = max_radius >= 0.0
                && blocks.get(block_idx).is_some_and(|block| {
                    block_circle_contains(
                        block.center_x,
                        block.center_z,
                        block.radius,
                        focus_pos[0],
                        focus_pos[2],
                        outer_radius,
                    )
                });
            if !keep {
                let (idx, mut frames) = self.base_cache_streamed_frames.swap_remove(i);
                if let Err(error) = Self::release_streamed_frame_list(&mut self.arena, &mut frames)
                {
                    self.base_cache_streamed_frames.push((idx, frames));
                    return Err(error);
                }
                report.blocks_deactivated += 1;
            }
        }

        if max_radius < 0.0 {
            return Ok(report);
        }

        let active_blocks: BTreeSet<usize> = self
            .base_cache_streamed_frames
            .iter()
            .map(|&(idx, _)| idx)
            .collect();
        let mut failed_models: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut verified_models: BTreeSet<Vec<u8>> = BTreeSet::new();

        // 2. Activate unstreamed blocks whose bounding circle reaches within
        // `max_radius` of `focus_pos`, nearest first (optionally bounded).
        let mut candidates: Vec<(usize, f32)> = blocks
            .iter()
            .enumerate()
            .filter_map(|(block_idx, block)| {
                if active_blocks.contains(&block_idx) {
                    return None;
                }
                if !block_circle_contains(
                    block.center_x,
                    block.center_z,
                    block.radius,
                    focus_pos[0],
                    focus_pos[2],
                    max_radius,
                ) {
                    return None;
                }
                let dx = block.center_x - focus_pos[0];
                let dz = block.center_z - focus_pos[2];
                Some((block_idx, dx * dx + dz * dz))
            })
            .collect();
        candidates.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        if let Some(limit) = max_blocks {
            candidates.truncate(limit);
        }

        for (block_idx, _) in candidates {
            let block = &blocks[block_idx];

            let entry_idx = self.base_cache_streamed_frames.len();
            self.base_cache_streamed_frames
                .push((block_idx, Vec::new()));

            for obj in &block.objects {
                if obj.model_name.is_empty() {
                    report.models_failed_open += 1;
                    continue;
                }
                let lower_name = ascii_lower(&obj.model_name);
                if failed_models.contains(&lower_name) {
                    report.models_failed_open += 1;
                    continue;
                }

                // Pre-validate each distinct model once through `predict_model_open`
                // so missing or unsupported 4DS assets never poison `self.caches`.
                if !verified_models.contains(&lower_name) {
                    let predicted = self.caches.predict_model_open(
                        &self.arena,
                        &self.installation,
                        &obj.model_name,
                        |_, _| Ok(()),
                    );
                    if !matches!(
                        predicted,
                        Ok(ModelOpenPrediction::Cached(()) | ModelOpenPrediction::Loaded { .. })
                    ) {
                        failed_models.insert(lower_name);
                        report.models_failed_open += 1;
                        continue;
                    }
                    verified_models.insert(lower_name.clone());
                }

                let model = self
                    .driver
                    .create_model_frame(&mut self.arena, &self.resources, scene)
                    .map_err(|error| {
                        format!("base_cache CreateFrame(block {block_idx}): {error:?}")
                    })?;
                let root = model.root();

                match self.caches.open_static_model(
                    &mut self.arena,
                    &self.installation,
                    model,
                    &obj.model_name,
                    &mut self.cache_memory,
                ) {
                    Ok(0) => {}
                    Ok(_) | Err(_) => {
                        if let Err(error) = self.arena.release(root) {
                            self.base_cache_streamed_frames[entry_idx].1.push(root);
                            return Err(format!(
                                "base_cache release failed model(block {block_idx}): {error:?}"
                            ));
                        }
                        failed_models.insert(lower_name);
                        report.models_failed_open += 1;
                        continue;
                    }
                }

                let setup = (|| -> Result<(), String> {
                    self.arena
                        .link_frame(root, Some(primary_sector), 0)
                        .map_err(|error| {
                            format!("base_cache LinkTo(block {block_idx}): {error:?}")
                        })?;
                    self.arena.set_frame_on(root, 1).map_err(|error| {
                        format!("base_cache SetOn(block {block_idx}): {error:?}")
                    })?;
                    self.arena
                        .set_frame_position(root, obj.position)
                        .map_err(|error| {
                            format!("base_cache SetPos(block {block_idx}): {error:?}")
                        })?;
                    self.arena
                        .graph
                        .assign_rotation(root, obj.rotation)
                        .map_err(|error| {
                            format!("base_cache SetRot(block {block_idx}): {error:?}")
                        })?;
                    self.arena
                        .graph
                        .assign_scale(root, obj.scale)
                        .map_err(|error| {
                            format!("base_cache SetScale(block {block_idx}): {error:?}")
                        })?;
                    self.arena.update_frame(root).map_err(|error| {
                        format!("base_cache Update(block {block_idx}): {error:?}")
                    })?;
                    if let Some(visual_scale) = obj.visual_scale {
                        let child_frames = self
                            .arena
                            .model(model)
                            .map_err(|error| {
                                format!("base_cache model frames(block {block_idx}): {error:?}")
                            })?
                            .frames
                            .clone();
                        for child in child_frames {
                            if self.arena.state(child).is_ok_and(|st| {
                                matches!(
                                    st.kind,
                                    FrameKind::Mesh
                                        | FrameKind::Singlemesh
                                        | FrameKind::Projector
                                        | FrameKind::Lensflare
                                )
                            }) {
                                let current_scale = self
                                    .arena
                                    .graph
                                    .frame_scale(child)
                                    .unwrap_or([1.0, 1.0, 1.0]);
                                if current_scale != visual_scale {
                                    self.arena
                                        .graph
                                        .assign_scale(child, visual_scale)
                                        .map_err(|error| {
                                            format!(
                                                "base_cache visual SetScale(block {block_idx}): {error:?}"
                                            )
                                        })?;
                                    self.arena.update_frame(child).map_err(|error| {
                                        format!(
                                            "base_cache visual Update(block {block_idx}): {error:?}"
                                        )
                                    })?;
                                }
                            }
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = setup {
                    let _ = self.arena.link_frame(root, None, 0);
                    if self.arena.release(root).is_err() {
                        self.base_cache_streamed_frames[entry_idx].1.push(root);
                    }
                    return Err(error);
                }

                // Track the spawned model root immediately so any subsequent
                // error or terminal disposal releases it with zero leaks.
                self.base_cache_streamed_frames[entry_idx].1.push(root);
                report.models_spawned += 1;
            }

            report.blocks_activated += 1;
        }

        Ok(report)
    }

    /// Apply `self.weather_apply` from the active scene's weather words
    /// (`SceneWeatherWordBackend` over `self.resources` / `self.arena`) during
    /// `InitStep::MarkInitialized` (`C_game::Init` tail `game.cpp:988-989`,
    /// `C_game::OsefujPocasi` `0x5b9540`).
    pub fn apply_weather_on_init_in_session(&mut self) -> Result<(), String> {
        self.open_terminal_guard()?;
        let scene = self
            .scene()
            .map_err(|error| format!("apply_weather_on_init scene: {error:?}"))?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| {
                let mut shared_max = 0u32;
                let mut apply_to_words =
                    |words: &mut [u32; SCENE_WORDS],
                     weather_apply: &mut crate::game_weather_apply::WeatherApplyState,
                     game_init_weather: Option<(bool, i32)>| {
                        let mut backend = SceneWeatherWordBackend::new(words, &mut shared_max);
                        if !weather_apply.initialized {
                            if let Some((on, count)) = game_init_weather {
                                weather_apply.weather_on = on;
                                weather_apply.weather_count = count;
                                weather_apply.weather_buffer = -1;
                            } else if !weather_apply.weather_on && weather_apply.weather_count == 0
                            {
                                weather_apply.capture_initial_weather(&backend);
                            }
                        }
                        let _applied =
                            weather_apply.mark_initialized_and_apply(OPTION_HIGH, &mut backend);
                    };
                if let Some(key) = scene {
                    let weather_apply = &mut session.weather_apply;
                    let game_init_weather = session.game_init_weather;
                    session
                        .resources
                        .with_scene_weather_words_mut(&session.arena, key, |words| {
                            apply_to_words(words, weather_apply, game_init_weather);
                        })
                        .map_err(|error| format!("apply_weather_on_init words: {error:?}"))?;
                } else {
                    let mut words = [0u32; SCENE_WORDS];
                    apply_to_words(
                        &mut words,
                        &mut session.weather_apply,
                        session.game_init_weather,
                    );
                }
                Ok(())
            },
        )
    }

    /// Host disposal helper: pops every `(block_idx, frames)` entry from
    /// `self.base_cache_streamed_frames` and unlinks & releases every
    /// `FrameKey` (restoring the failing entry on `Err` so retry is lossless)
    /// so zero frames, textures, graphics, or visual allocations leak on
    /// terminal disposal.
    pub(crate) fn release_base_blocks_host(&mut self) -> Result<(), String> {
        while let Some((block_idx, mut frames)) = self.base_cache_streamed_frames.pop() {
            if let Err(error) = Self::release_streamed_frame_list(&mut self.arena, &mut frames) {
                self.base_cache_streamed_frames.push((block_idx, frames));
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver_scene::DriverSceneScreen;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::mission_resources::MissionCacheKind;
    use crate::model_loading::ModelError;
    use crate::scene_projection::SceneRenderBackend;
    use crate::scene_resources::SceneScreen;

    struct TempInstallation(std::path::PathBuf);

    impl TempInstallation {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-base-blocks-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/synthetic")).unwrap();
            std::fs::create_dir_all(path.join("models")).unwrap();
            std::fs::create_dir_all(path.join("Sounds")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }

        fn session(&self) -> MissionLoadSession {
            let mut session = MissionLoadSession::new(
                lhr_assets::Installation::open(&self.0).unwrap(),
                Pc24PrecisionState::new(false),
            )
            .unwrap();
            session
                .install_indicators(crate::indicators::IndicatorsState::constructed(
                    crate::indicators::TimerClock {
                        hour: 9,
                        minute: 0,
                        second: 0,
                    },
                ))
                .unwrap();
            session
        }
    }

    impl Drop for TempInstallation {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Default)]
    struct DummyScreen;

    impl SceneScreen for DummyScreen {
        type Error = &'static str;
        fn screen_sy(&mut self) -> Result<i32, Self::Error> {
            Ok(600)
        }
        fn screen_sx(&mut self) -> Result<i32, Self::Error> {
            Ok(800)
        }
    }

    impl DriverSceneScreen for DummyScreen {
        fn viewport_rectangle(&mut self) -> Result<[i32; 4], Self::Error> {
            Ok([0, 0, 800, 600])
        }
    }

    struct DummyRenderer;

    impl SceneRenderBackend for DummyRenderer {
        fn render_scene(
            &mut self,
            _arena: &ModelArena,
            _scene: SceneKey,
        ) -> Result<u32, ModelError> {
            Ok(0x8000_0005)
        }
    }

    impl LoadingScreenDevice for DummyRenderer {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }

    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
            payload,
        ]
        .concat()
    }

    fn text(value: &str) -> Vec<u8> {
        [
            u32::try_from(value.len()).unwrap().to_le_bytes().as_slice(),
            value.as_bytes(),
        ]
        .concat()
    }

    fn scene2_empty() -> Vec<u8> {
        chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
    }

    fn frame_prefix(kind: u8, parent: u16, name: &[u8]) -> Vec<u8> {
        let mut bytes = vec![kind];
        bytes.extend(parent.to_le_bytes());
        for value in [0f32, 0., 0., 1., 1., 1., 1., 0., 0., 0.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(0); // culling
        bytes.push(u8::try_from(name.len()).unwrap());
        bytes.extend(name);
        bytes.push(0); // properties
        bytes
    }

    fn dummy_frame(name: &[u8]) -> Vec<u8> {
        let mut bytes = frame_prefix(6, 0, name);
        bytes.extend([0u8; 24]);
        bytes
    }

    fn sector_frame() -> Vec<u8> {
        let mut bytes = frame_prefix(5, 0, b"synthetic sector");
        bytes.extend(0x801u32.to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        for value in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
            bytes.extend(value.to_le_bytes());
        }
        for index in [0u16, 1, 2] {
            bytes.extend(index.to_le_bytes());
        }
        for value in [0f32, 0., 0., 1., 1., 0.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(0); // portals
        bytes
    }

    fn four_ds(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(0u16.to_le_bytes()); // materials
        bytes.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
        for frame in frames {
            bytes.extend(frame);
        }
        bytes.push(0); // LoadAnimCount
        bytes
    }

    struct TestCacheObj<'a> {
        model: &'a str,
        pos: [f32; 3],
        rot_wxyz: [f32; 4],
        scale: [f32; 3],
        visual_scale: [f32; 3],
    }

    fn build_cache_bin(parts: &[(&str, [f32; 2], f32, &[TestCacheObj<'_>])]) -> Vec<u8> {
        let mut root = 1u32.to_le_bytes().to_vec();
        for &(name, sphere_pos, sphere_radius, objs) in parts {
            let mut part = text(name);
            part.extend(sphere_pos[0].to_le_bytes());
            part.extend(sphere_pos[1].to_le_bytes());
            part.extend(sphere_radius.to_le_bytes());
            part.extend([0u8; 16 * 4]); // bounds_and_edges
            for obj in objs {
                let mut body = text(obj.model);
                for value in obj.pos {
                    body.extend(value.to_le_bytes());
                }
                for value in obj.rot_wxyz {
                    body.extend(value.to_le_bytes());
                }
                for value in obj.scale {
                    body.extend(value.to_le_bytes());
                }
                body.extend(0u32.to_le_bytes()); // flags
                for value in obj.visual_scale {
                    body.extend(value.to_le_bytes());
                }
                part.extend(chunk(2000, &body));
            }
            root.extend(chunk(1000, &part));
        }
        chunk(500, &root)
    }

    fn open_synthetic(session: &mut MissionLoadSession) {
        let mut attempt = OpenAttempt::default();
        let mut screen = DummyScreen;
        let mut renderer = DummyRenderer;
        let result = session.open_source_in_order(
            &mut attempt,
            "synthetic",
            false,
            &[b"Models"],
            GameCameraProjection {
                global_mode: 0,
                screen_flag_46f4: false,
            },
            &mut screen,
            &mut renderer,
        );
        assert_eq!(result, Ok(OpenResult::Opened));
    }

    fn single_block(x: f32) -> Vec<u8> {
        build_cache_bin(&[("district", [x, 0.0], 1.0, &[])])
    }

    fn open_one_block(tag: &str) -> (TempInstallation, MissionLoadSession) {
        let fixture = TempInstallation::new(tag);
        fixture.write("missions/synthetic/scene.4ds", &four_ds(&[sector_frame()]));
        fixture.write("missions/synthetic/scene2.bin", &scene2_empty());
        fixture.write("missions/synthetic/cache.bin", &single_block(100.0));
        let mut session = fixture.session();
        open_synthetic(&mut session);
        (fixture, session)
    }

    #[test]
    fn installed_placements_are_lazy_and_scoped_to_one_cache_open() {
        let (fixture, mut session) = open_one_block("reopen");
        let path = "missions/synthetic/cache.bin";
        assert!(session
            .tick_base_blocks_in_session([f32::NAN; 3], 1.0)
            .is_err());
        assert!(session.base_block_descriptors.is_none());

        // The first admitted tick resolves the placements. A probe and
        // rejected calls must not replace that open's geometry.
        fixture.write(path, &single_block(200.0));
        session
            .tick_base_blocks_in_session_bounded([0.0; 3], 1.0, Some(0))
            .unwrap();
        fixture.write(path, &single_block(300.0));
        assert_eq!(session.probe_cache_bin_for_open("synthetic"), Ok(true));
        assert!(session.set_open_mission_name("").is_err());
        assert!(session.open_cache_bin_for_open("").is_err());
        let activate = |s: &mut MissionLoadSession, x| {
            let report = s.tick_base_blocks_in_session([x, 0.0, 0.0], 1.0).unwrap();
            assert_eq!(report.blocks_activated, 1);
            s.release_base_blocks_host().unwrap();
        };
        activate(&mut session, 200.0);

        // Neither the mission name nor the number of blocks changed.
        assert_eq!(session.open_cache_bin_for_open("synthetic"), Ok(true));
        assert!(session.base_block_descriptors.is_none());
        activate(&mut session, 300.0);
        fixture.write("missions/other/cache.bin", &single_block(400.0));
        session.set_open_mission_name("other").unwrap();
        activate(&mut session, 400.0);
        session.close_previous_for_open().unwrap();
        assert!(session.base_block_descriptors.is_none());
        session.discard_terminal().unwrap();
    }

    #[test]
    fn unavailable_or_misaligned_sources_retry_after_staged_fallback() {
        let (fixture, mut session) = open_one_block("fallback");
        let path = "missions/synthetic/cache.bin";
        std::fs::remove_file(fixture.0.join(path)).unwrap();
        for replacement in [None, Some(vec![0]), Some(build_cache_bin(&[]))] {
            if let Some(bytes) = replacement {
                fixture.write(path, &bytes);
            }
            // Staged block coordinates are zero in this intake.
            let report = session.tick_base_blocks_in_session([0.0; 3], 1.0).unwrap();
            assert_eq!(report.blocks_activated, 1);
            assert!(session.base_block_descriptors.is_none());
            session.release_base_blocks_host().unwrap();
        }
        fixture.write(path, &single_block(100.0));
        let report = session
            .tick_base_blocks_in_session([100.0, 0.0, 0.0], 1.0)
            .unwrap();
        assert_eq!(report.blocks_activated, 1);
        assert!(session.base_block_descriptors.is_some());
        session.discard_terminal().unwrap();
        assert!(session.base_block_descriptors.is_none());
    }

    #[test]
    fn failed_reopen_drops_geometry_but_preserves_the_base_cache_error_prefix() {
        let (fixture, mut session) = open_one_block("failed-reopen");
        session.tick_base_blocks_in_session([0.0; 3], 1.0).unwrap();
        assert!(session.base_block_descriptors.is_some());
        assert!(session.open_cache_bin_for_open("..").is_err());
        assert!(session.base_cache.is_open());
        assert!(session.base_block_descriptors.is_none());
        session.tick_base_blocks_in_session([0.0; 3], 1.0).unwrap();
        assert!(session.base_block_descriptors.is_some());
        fixture.write("missions/synthetic/cache.bin", b"bad");
        assert_eq!(session.open_cache_bin_for_open("synthetic"), Ok(false));
        assert!(!session.base_cache.is_open());
        assert!(session.base_block_descriptors.is_none());
        session.discard_terminal().unwrap();
    }

    #[test]
    fn tick_base_blocks_returns_default_without_open_cache_or_scene() {
        let fixture = TempInstallation::new("closed");
        let mut session = fixture.session();
        assert_eq!(
            session.tick_base_blocks_in_session([0.0, 0.0, 0.0], 200.0),
            Ok(BaseBlocksStreamReport::default())
        );
        assert!(session
            .tick_base_blocks_in_session([f32::NAN, 0.0, 0.0], 200.0)
            .is_err());
        assert!(session
            .tick_base_blocks_in_session([0.0, 0.0, 0.0], f32::INFINITY)
            .is_err());
    }

    #[test]
    fn tick_base_blocks_activates_applies_hysteresis_and_releases_cleanly() {
        let fixture = TempInstallation::new("stream");
        fixture.write("missions/synthetic/scene.4ds", &four_ds(&[sector_frame()]));
        fixture.write("missions/synthetic/scene2.bin", &scene2_empty());
        fixture.write("models/prop_a.4ds", &four_ds(&[dummy_frame(b"prop_root")]));
        fixture.write("models/0rek17.4ds", &four_ds(&[dummy_frame(b"rek_root")]));
        let block0_objs = [
            TestCacheObj {
                model: "prop_a.i3d",
                pos: [12.0, 3.0, 24.0],
                rot_wxyz: [0.707_106_77, 0.0, 0.707_106_77, 0.0],
                scale: [1.5, 2.0, 1.5],
                visual_scale: [1.0, 1.0, 1.0],
            },
            TestCacheObj {
                model: "0REK23.I3D",
                pos: [8.0, 0.0, 18.0],
                rot_wxyz: [1.0, 0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                visual_scale: [1.0, 1.0, 1.0],
            },
            TestCacheObj {
                model: "missing_prop.i3d",
                pos: [0.0, 0.0, 0.0],
                rot_wxyz: [1.0, 0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                visual_scale: [1.0, 1.0, 1.0],
            },
        ];
        let block1_objs = [TestCacheObj {
            model: "prop_a.i3d",
            pos: [500.0, 1.0, 0.0],
            rot_wxyz: [1.0, 0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            visual_scale: [1.0, 1.0, 1.0],
        }];
        let cache = build_cache_bin(&[
            ("block_near", [10.0, 20.0], 5.0, &block0_objs),
            ("block_far", [500.0, 0.0], 10.0, &block1_objs),
        ]);
        fixture.write("missions/synthetic/cache.bin", &cache);

        let mut session = fixture.session();
        open_synthetic(&mut session);
        assert!(session.base_cache().is_open());
        assert_eq!(session.base_cache().blocks().len(), 2);

        // Tick 1: focus near block 0 activates only block 0; missing model
        // increments `models_failed_open` without failing the block or
        // poisoning the model cache.
        let report1 = session
            .tick_base_blocks_in_session([0.0, 0.0, 0.0], 100.0)
            .unwrap();
        assert_eq!(
            report1,
            BaseBlocksStreamReport {
                blocks_activated: 1,
                blocks_deactivated: 0,
                models_spawned: 2,
                models_failed_open: 1,
            }
        );
        assert!(!session.caches().is_interrupted(MissionCacheKind::Model));
        assert_eq!(session.base_cache_streamed_frames.len(), 1);
        assert_eq!(session.base_cache_streamed_frames[0].0, 0);
        assert_eq!(session.base_cache_streamed_frames[0].1.len(), 2);

        let scene = session.scene().unwrap().unwrap();
        let primary = session.arena().scene_primary_sector(scene).unwrap().frame();
        let first_root = session.base_cache_streamed_frames[0].1[0];
        assert_eq!(
            session.arena().links(first_root).unwrap().parent,
            Some(primary)
        );
        assert_eq!(
            session.arena().frame_local_position(first_root).unwrap(),
            [12.0, 3.0, 24.0]
        );
        assert_eq!(
            session.arena().graph.frame_scale(first_root).unwrap(),
            [1.5, 2.0, 1.5]
        );

        // Tick 2: distance 105 from block 0 center (10, 20) is > 100 but
        // <= 100 * 1.15 + 5 = 120, so hysteresis keeps block 0 active.
        let report2 = session
            .tick_base_blocks_in_session([115.0, 0.0, 20.0], 100.0)
            .unwrap();
        assert_eq!(report2, BaseBlocksStreamReport::default());
        assert_eq!(session.base_cache_streamed_frames.len(), 1);

        // Tick 3: move to block 1 -> block 0 deactivates, block 1 activates.
        let report3 = session
            .tick_base_blocks_in_session([500.0, 0.0, 0.0], 100.0)
            .unwrap();
        assert_eq!(
            report3,
            BaseBlocksStreamReport {
                blocks_activated: 1,
                blocks_deactivated: 1,
                models_spawned: 1,
                models_failed_open: 0,
            }
        );
        assert_eq!(session.base_cache_streamed_frames.len(), 1);
        assert_eq!(session.base_cache_streamed_frames[0].0, 1);
        assert_eq!(session.base_cache_streamed_frames[0].1.len(), 1);

        // Terminal cleanup: release streamed base blocks then discard session
        // and verify zero live frames or cache leaks.
        session.release_base_blocks_host().unwrap();
        assert!(session.base_cache_streamed_frames.is_empty());
        session.discard_terminal().unwrap();
        let counts = session.owned_counts().unwrap();
        assert_eq!(counts.live_frames, 0);
        assert_eq!(counts.cache_allocations, 0);
        assert_eq!(counts.visual_graphics, 0);
        assert_eq!(counts.visual_textures, 0);
        assert_eq!(counts.visual_allocations, 0);
    }

    #[test]
    fn apply_weather_on_init_captures_scene_weather_and_marks_initialized() {
        let fixture = TempInstallation::new("weather");
        fixture.write("missions/synthetic/scene.4ds", &four_ds(&[sector_frame()]));
        fixture.write("missions/synthetic/scene2.bin", &scene2_empty());

        let mut session = fixture.session();
        open_synthetic(&mut session);
        assert!(!session.weather_apply.initialized);

        // Scene weather reset in Open sets Count = 1000, On = 0.
        session.apply_weather_on_init_in_session().unwrap();
        assert!(session.weather_apply.initialized);
        assert!(!session.weather_apply.weather_on);
        assert_eq!(session.weather_apply.weather_count, 1000);
        assert_eq!(session.weather_apply.weather_buffer, -1);

        // Re-running with captured game_init_weather and reset initialized
        // picks up the captured mission weather parameters and writes them
        // directly into the live SceneConstruction weather words.
        session.weather_apply = Default::default();
        session.game_init_weather = Some((true, 640));
        session.apply_weather_on_init_in_session().unwrap();
        assert!(session.weather_apply.initialized);
        assert!(session.weather_apply.weather_on);
        assert_eq!(session.weather_apply.weather_count, 640);
        assert_eq!(session.weather_apply.weather_buffer, -1);
        let scene = session.scene().unwrap().unwrap();
        let (live_on, live_count) = session
            .resources
            .game_init_weather_switches(&session.arena, scene)
            .unwrap();
        assert!(live_on);
        assert_eq!(live_count, 640);

        session.discard_terminal().unwrap();
        assert!(session.apply_weather_on_init_in_session().is_err());
    }

    #[test]
    fn release_base_blocks_host_restores_entry_on_release_error() {
        let fixture = TempInstallation::new("lossless");
        let mut session = fixture.session();
        let bogus = FrameKey(u32::MAX);
        session.base_cache_streamed_frames.push((7, vec![bogus]));
        assert!(session.release_base_blocks_host().is_err());
        assert_eq!(session.base_cache_streamed_frames, vec![(7, vec![bogus])]);
        session.base_cache_streamed_frames.clear();
    }
}
