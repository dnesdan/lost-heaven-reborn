//! Dynamic and static (`effects.bin`) mission particles. The original effect
//! table and GUID lists stay on [`SessionEffects`]. The particle clock, phase
//! changes, standalone world-matrix emitters, and parent-relative spawns use
//! the existing `game_mission_misc` types (`C_effects::ClientTick` order:
//! `static_emitters` first, then `in_use`).
#![forbid(unsafe_code)]

use super::SessionEffects;
use crate::driver_scene::DriverSceneOwner;
use crate::effects_table::{EffectPart, EffectSubpart};
use crate::frame_lookup::{enum_subtree, find_child_frame, ENUM_OK, MAX_LOOKUP_VISITS};
use crate::frame_transform::FrameKey;
use crate::game_housekeeping::{
    add_cutscene_particle, destroy_cutscene_particles, rnd_unit, CutsceneParticlesBackend,
    GameInlineState, GameRandomSource,
};
#[cfg(test)]
use crate::game_mission_misc::ParticleVisual;
use crate::game_mission_misc::{
    Mat4, ParticleEmitter, ParticleEmitterInitParams, ParticleFrame, ParticlePools,
    ParticleSubpart, ParticleType, ParticleTypeInitParams, Quat, RngSource, Vec3,
};
use crate::mission_effects::try_tick_active_emitters;
use crate::model_loading::{ModelArena, ModelError, ModelKey};
use crate::native_transform::ftol_low_word;
use crate::script_scheduler::FrameReferenceId;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

mod visual;
pub use visual::ParticleSprite;
use visual::{ParticleTextureCache, SpriteTemplate};

/// Resolved live particle visual with selected animation texture frame,
/// additive blend flag, and billboard roll angle for textured GPU rendering.
#[derive(Clone)]
pub struct TexturedParticleVisual {
    pub pos: [f32; 3],
    pub scale: [f32; 3],
    pub size: [f32; 3],
    pub radius: f32,
    pub rot: Quat,
    pub roll_rad: f32,
    pub billboard: bool,
    pub color: [f32; 4],
    pub texture_tint: [f32; 3],
    pub transparency: f32,
    pub part_flags: u32,
    pub sort_group: u16,
    pub animated: bool,
    pub age_ms: u32,
    pub frame_index: usize,
    pub texture: Option<Arc<lhr_render::Texture>>,
    pub additive: bool,
}

impl std::fmt::Debug for TexturedParticleVisual {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TexturedParticleVisual")
            .field("pos", &self.pos)
            .field("scale", &self.scale)
            .field("size", &self.size)
            .field("radius", &self.radius)
            .field("rot", &self.rot)
            .field("roll_rad", &self.roll_rad)
            .field("billboard", &self.billboard)
            .field("color", &self.color)
            .field("texture_tint", &self.texture_tint)
            .field("transparency", &self.transparency)
            .field("part_flags", &self.part_flags)
            .field("sort_group", &self.sort_group)
            .field("animated", &self.animated)
            .field("age_ms", &self.age_ms)
            .field("frame_index", &self.frame_index)
            .field("has_texture", &self.texture.is_some())
            .field("additive", &self.additive)
            .finish()
    }
}

#[derive(Clone, Debug)]
struct CachedVisualFrame {
    name_bytes: Vec<u8>,
    source_frame_id: u32,
    rotation: Quat,
    template: SpriteTemplate,
}

#[derive(Clone, Debug)]
struct CachedEffectModel {
    frames: Vec<CachedVisualFrame>,
}

/// The public GUID and the driver sort group are independent of the private
/// reusable slot. Only `EffectsState::in_use` and `free_emitters` own dynamic
/// slot indices; `static_slots` owns hydrated `effects.bin` emitters.
#[derive(Debug, Default)]
pub(super) struct DynamicParticles {
    slots: Vec<EmitterSlot>,
    static_slots: Vec<EmitterSlot>,
    pools: ParticlePools,
    cutscene: Vec<i32>,
    cached_static_models: BTreeMap<String, Option<CachedEffectModel>>,
    texture_cache: ParticleTextureCache,
}

#[derive(Debug, Default)]
struct EmitterSlot {
    guid: i32,
    parent: Option<FrameReferenceId>,
    world_pos: [f32; 3],
    world_dir: [f32; 3],
    emitter: ParticleEmitter,
    sprites: Vec<ParticleSprite>,
    /// Per-`ParticleType`, per-live-`Particle` accumulated age in milliseconds
    /// for animated sprite frame selection across phase transitions.
    ages_ms: Vec<Vec<u32>>,
}

impl DynamicParticles {
    pub(super) fn pooled_entries(&self) -> usize {
        self.pools.particle_pool.len()
            + self.pools.particle_parts.len()
            + self.pools.particle_subparts.len()
            + self.cutscene.len()
    }

    pub(super) fn static_slot_count(&self) -> usize {
        self.static_slots.len()
    }

    pub(super) fn cached_static_model_count(&self) -> usize {
        self.cached_static_models
            .values()
            .filter(|entry| entry.is_some())
            .count()
    }

    pub(super) fn cached_static_model_entries(&self) -> usize {
        self.cached_static_models.len()
    }

    pub(super) fn cached_texture_count(&self) -> usize {
        self.texture_cache.len()
    }
}

impl EmitterSlot {
    fn reset(&mut self, pools: &mut ParticlePools) {
        let start = pools.particle_parts.len();
        self.emitter.reset(pools);
        // The native parent pointer is borrowed. The Rust frame adapter
        // must not keep the previous parent alive through a recycled type.
        for part in &mut pools.particle_parts[start..] {
            part.parent = None;
        }
        self.parent = None;
        self.world_pos = [0.0; 3];
        self.world_dir = [0.0, 1.0, 0.0];
        self.sprites.clear();
        self.ages_ms.clear();
    }

    fn tick(
        &mut self,
        arena: &mut ModelArena,
        time: i32,
        pools: &mut ParticlePools,
        rng: &mut ParticleRandom,
    ) -> Result<bool, String> {
        if let Some(reference) = self.parent {
            let key = FrameKey(reference.identity());
            if arena.lookup_reference(key) != reference {
                return Err("particle emitter belongs to a different scene owner".into());
            }
            match arena.frame(key) {
                // Host lifetime rule for an unlinked, released effect source.
                // Never bind a stale script reference to another model.
                Err(ModelError::UnknownFrame(_)) => return Ok(false),
                Err(error) => return Err(format!("particle parent: {error:?}")),
                Ok(_) => {}
            }
            let needs_matrix = self.emitter.local_pos
                || self.emitter.local_dir
                || self
                    .emitter
                    .types
                    .iter()
                    .any(|kind| kind.is_local_pos() || kind.is_local_dir());
            if needs_matrix {
                // All types share this view. There are no frame mutations during
                // ParticleEmitter::tick. Older particles keep their world positions.
                let world = arena
                    .graph
                    .presentation_world_matrix(key)
                    .map_err(|error| format!("particle parent matrix: {error:?}"))?;
                let parent = self
                    .emitter
                    .parent
                    .as_ref()
                    .ok_or("particle parent view missing")?;
                parent.borrow_mut().matrix = Mat4 {
                    m: std::array::from_fn(|i| std::array::from_fn(|j| world.elements[4 * i + j])),
                };
            }
        } else {
            // Standalone static emitter: emit directly from world_pos and
            // normalized world_dir with no parent frame lookup.
            self.emitter.pos = Vec3::new(self.world_pos[0], self.world_pos[1], self.world_pos[2]);
            self.emitter.dir = Vec3::new(self.world_dir[0], self.world_dir[1], self.world_dir[2]);
        }
        Ok(self.tick_emitter_and_ages(time, pools, rng))
    }

    fn tick_emitter_and_ages(
        &mut self,
        time: i32,
        pools: &mut ParticlePools,
        rng: &mut ParticleRandom,
    ) -> bool {
        if self.emitter.frozen || time <= 0 {
            return self.emitter.tick(time, pools, rng);
        }
        if self.ages_ms.len() != self.emitter.types.len() {
            self.ages_ms = self
                .emitter
                .types
                .iter()
                .map(|kind| {
                    kind.particles
                        .iter()
                        .map(|p| p.duration.saturating_sub(p.time_left).max(0) as u32)
                        .collect()
                })
                .collect();
        }
        let dt = time as u32;
        for (kind, ages) in self.emitter.types.iter().zip(&mut self.ages_ms) {
            if ages.len() != kind.particles.len() {
                *ages = kind
                    .particles
                    .iter()
                    .map(|p| p.duration.saturating_sub(p.time_left).max(0) as u32)
                    .collect();
            }
            let mut surviving = Vec::with_capacity(ages.len());
            for (p, &age) in kind.particles.iter().zip(ages.iter()) {
                let remaining = p.time_left.saturating_sub(time);
                let next_subpart = p.subpart.saturating_add(1);
                let dies = remaining <= 0
                    && (kind.subparts.is_empty()
                        || next_subpart < 0
                        || (next_subpart as usize) >= kind.subparts.len());
                if !dies {
                    surviving.push(age.saturating_add(dt));
                }
            }
            *ages = surviving;
        }

        let alive = self.emitter.tick(time, pools, rng);

        for ((kind, sprite), ages) in self
            .emitter
            .types
            .iter_mut()
            .zip(&self.sprites)
            .zip(&mut self.ages_ms)
        {
            if ages.len() < kind.particles.len() {
                for p in &kind.particles[ages.len()..] {
                    let initial_age = p.duration.saturating_sub(p.time_left).max(0) as u32;
                    ages.push(initial_age);
                }
            } else if ages.len() > kind.particles.len() {
                ages.truncate(kind.particles.len());
            }
            if sprite.animated && !sprite.frames.is_empty() {
                for (p, &age_ms) in kind.particles.iter_mut().zip(ages.iter()) {
                    if let Some(visual) = p.visual.as_mut() {
                        visual.anim_current_frame = sprite.frame_index_for_age(age_ms) as i32;
                    }
                }
            }
        }
        alive
    }
}

struct ParticleRandom(GameRandomSource);

impl RngSource for ParticleRandom {
    fn next_unit(&mut self) -> f32 {
        // tick_script_particles holds the game owner for this whole pass.
        rnd_unit(self.0.next_raw().expect("borrowed game random source"))
    }
}

impl SessionEffects {
    // mafia-re 2a0d9f5 game/mission/C_effects.cpp:118-139. The signed
    // operand is compared as unsigned before dereferencing the table.
    pub(crate) fn script_particle_model(&self, index: i32) -> Option<&[u8]> {
        let effect = self.state.effects.get(index as u32 as usize)?;
        (!effect.parts.is_empty() && !effect.model.is_empty()).then_some(&effect.model)
    }

    // mafia-re 2a0d9f5 game/mission/C_effects.cpp:139-207. Verified against
    // Game.exe RVAs 0x496e0..0x4a0d0. Script variant zero bypasses the
    // positive-variant filter, even for parts with a nonzero variant.
    pub(crate) fn create_script_particle(
        &mut self,
        index: i32,
        parent: FrameReferenceId,
        model: ModelKey,
        arena: &mut ModelArena,
        driver: &mut DriverSceneOwner,
    ) -> Result<i32, String> {
        let effect = self
            .state
            .effects
            .get(index as u32 as usize)
            .ok_or("EMITPARTICLE: effect disappeared during model open")?;
        let storage = &mut self.dynamic;
        let handle = if let Some(handle) = self.state.free_emitters.pop() {
            handle
        } else {
            let handle = u32::try_from(storage.slots.len()).map_err(|_| "particle slot limit")?;
            storage.slots.push(EmitterSlot::default());
            handle
        };
        let slot = &mut storage.slots[handle as usize];
        let frame = Rc::new(RefCell::new(ParticleFrame::new(parent.identity())));
        slot.parent = Some(parent);
        slot.world_pos = [0.0; 3];
        slot.world_dir = [0.0, 0.0, 1.0];
        slot.emitter.init_with_id(
            ParticleEmitterInitParams {
                parent: Some(Rc::clone(&frame)),
                pos: Vec3::ZERO,
                dir: Vec3::new(0.0, 0.0, 1.0),
                local_dir: effect.flags[0] != 0,
                local_pos: effect.flags[1] != 0,
                offset: vector(&effect.vectors[0]),
                offset_spread: vector(&effect.vectors[1]),
            },
            driver.allocate_emitor_id(),
        );
        let built = effect.parts.iter().try_for_each(|part| {
            if part.frame.is_empty() {
                return Ok(());
            }
            const ENUMF_VISUAL: u32 = 1;
            let source = find_child_frame(
                arena,
                model.root(),
                Some(&part.frame),
                ENUMF_VISUAL,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| format!("EMITPARTICLE FindChildFrame: {error:?}"))?;
            let Some(source) = source.filter(|_| !part.subparts.is_empty()) else {
                return Ok(());
            };
            let part_blend = part.parameter_words[28] as i32;
            let sprite =
                ParticleSprite::read(arena, source, part_blend, &mut storage.texture_cache)?;
            let mut visual = ParticleFrame::new(source.0);
            let [w, x, y, z] = arena
                .graph
                .frame_rotation(source)
                .map_err(|error| format!("particle template rotation: {error:?}"))?
                .wxyz;
            visual.rotation = Quat::new(w, x, y, z);
            visual.has_animated_material = sprite.animated;
            let kind = make_type(part, Some(&frame), visual, &mut storage.pools);
            slot.emitter.types.push(kind);
            slot.sprites.push(sprite);
            slot.ages_ms.push(Vec::new());
            Ok::<_, String>(())
        });
        if built.is_err() || slot.emitter.types.is_empty() {
            slot.reset(&mut storage.pools);
            self.state.free_emitters.push(handle);
            return built.map(|()| -1);
        }
        self.state.last_guid = self.state.last_guid.wrapping_add(1);
        slot.guid = self.state.last_guid;
        self.state.in_use.push(handle);
        Ok(slot.guid)
    }

    /// Test-only helper that hydrates pending `effects.bin` static emitter
    /// requests without a live [`DriverSceneOwner`]. Production code calls
    /// [`Self::hydrate_static_emitters_with_driver`].
    #[cfg(test)]
    pub fn hydrate_static_emitters(
        &mut self,
        arena: &mut ModelArena,
        installation: &lhr_assets::Installation,
    ) -> usize {
        self.hydrate_static_emitters_inner(arena, None, installation)
    }

    /// Hydrate all pending `effects.bin` static emitter requests queued by
    /// [`Self::load_static_particles`] / [`Self::load_static_particles_with_permissive`],
    /// allocating each hydrated static emitter's sort group ID from
    /// `driver.allocate_emitor_id()`.
    ///
    /// Loads each unique `models/<effect.model>` via a temporary scratch
    /// [`ModelArena`] + [`crate::loaded_visual_resources::LoadedVisualResources`]
    /// (deduplicated through `cached_static_models`), decodes its static or
    /// animated [`ParticleSprite`] frames into shared `Arc<lhr_render::Texture>`s,
    /// and immediately releases the temporary model and visual resources so zero
    /// frames, buffers, or textures leak in either the scratch or caller arena.
    /// Returns the number of live static emitters activated.
    pub fn hydrate_static_emitters_with_driver(
        &mut self,
        arena: &mut ModelArena,
        driver: &mut DriverSceneOwner,
        installation: &lhr_assets::Installation,
    ) -> usize {
        self.hydrate_static_emitters_inner(arena, Some(driver), installation)
    }

    fn hydrate_static_emitters_inner(
        &mut self,
        arena: &mut ModelArena,
        mut driver: Option<&mut DriverSceneOwner>,
        installation: &lhr_assets::Installation,
    ) -> usize {
        let requests = std::mem::take(&mut self.static_emitter_requests);
        if requests.is_empty() {
            return 0;
        }
        let permissive = arena.permissive_original_data();
        let effects = &self.state.effects;
        let storage = &mut self.dynamic;
        let mut hydrated = 0usize;

        for req in requests {
            let Some(effect) = effects.get(req.effect_id as u32 as usize) else {
                continue;
            };
            if effect.parts.is_empty() || effect.model.is_empty() {
                continue;
            }
            if !req.world_pos.iter().all(|v| v.is_finite()) {
                continue;
            }
            let dir_vec =
                Vec3::new(req.world_dir[0], req.world_dir[1], req.world_dir[2]).normalized();
            let world_dir = [dir_vec.x, dir_vec.y, dir_vec.z];

            let parent = match req.frame {
                Some(frame_key) => {
                    if arena.frame(frame_key).is_err() {
                        continue;
                    }
                    Some(arena.lookup_reference(frame_key))
                }
                None => None,
            };

            let Some(open_path) = effect_model_open_path(&effect.model) else {
                continue;
            };
            let cache_key = open_path.to_ascii_lowercase().replace('\\', "/");
            if !storage.cached_static_models.contains_key(&cache_key) {
                let loaded = load_cached_effect_model(
                    permissive,
                    installation,
                    &open_path,
                    &mut storage.texture_cache,
                );
                storage
                    .cached_static_models
                    .insert(cache_key.clone(), loaded);
            }
            let Some(Some(cached_model)) = storage.cached_static_models.get(&cache_key) else {
                continue;
            };

            let parent_frame = parent
                .map(|reference| Rc::new(RefCell::new(ParticleFrame::new(reference.identity()))));
            let mut slot = EmitterSlot {
                guid: -1,
                parent,
                world_pos: req.world_pos,
                world_dir,
                emitter: ParticleEmitter::new(),
                sprites: Vec::new(),
                ages_ms: Vec::new(),
            };
            let params = ParticleEmitterInitParams {
                parent: parent_frame.clone(),
                pos: Vec3::new(req.world_pos[0], req.world_pos[1], req.world_pos[2]),
                dir: dir_vec,
                local_dir: effect.flags[0] != 0,
                local_pos: effect.flags[1] != 0,
                offset: vector(&effect.vectors[0]),
                offset_spread: vector(&effect.vectors[1]),
            };
            if let Some(drv) = driver.as_deref_mut() {
                slot.emitter.init_with_id(params, drv.allocate_emitor_id());
            } else {
                slot.emitter.init(params, &mut storage.pools);
            }

            for part in &effect.parts {
                let part_name = trim_nul(&part.frame);
                if part_name.is_empty() || part.subparts.is_empty() {
                    continue;
                }
                let Some(cached_frame) = cached_model
                    .frames
                    .iter()
                    .find(|frame| frame.name_bytes.eq_ignore_ascii_case(part_name))
                else {
                    continue;
                };
                let part_blend = part.parameter_words[28] as i32;
                let sprite = cached_frame.template.with_blend(part_blend);
                let mut visual = ParticleFrame::new(cached_frame.source_frame_id);
                visual.rotation = cached_frame.rotation;
                visual.has_animated_material = sprite.animated;
                let kind = make_type(part, parent_frame.as_ref(), visual, &mut storage.pools);
                slot.emitter.types.push(kind);
                slot.sprites.push(sprite);
                slot.ages_ms.push(Vec::new());
            }

            if slot.emitter.types.is_empty() {
                slot.reset(&mut storage.pools);
                continue;
            }
            storage.static_slots.push(slot);
            hydrated += 1;
        }
        hydrated
    }

    pub(crate) fn remember_cutscene_particle(&mut self, guid: i32) {
        add_cutscene_particle(&mut self.dynamic.cutscene, guid);
    }

    pub(crate) fn destroy_cutscene_particles(&mut self) {
        let mut guids = std::mem::take(&mut self.dynamic.cutscene);
        destroy_cutscene_particles(&mut guids, self);
        self.dynamic.cutscene = guids;
    }

    /// The script owners can be released before Mission_Done, including
    /// after an interrupted load which never reached Mission_Start.
    pub(crate) fn release_script_particles(&mut self) {
        self.state.in_use.clear();
        self.state.free_emitters.clear();
        self.static_emitter_requests.clear();
        self.dynamic = DynamicParticles::default();
        self.emitor_textures.0.borrow_mut().clear();
    }

    /// Public tick entry point advancing static `effects.bin` emitters first,
    /// then active dynamic script emitters (`C_effects::ClientTick`, GAME 0x44a0d0).
    pub fn tick_particles(
        &mut self,
        arena: &mut ModelArena,
        game: &GameInlineState,
        time: u32,
    ) -> Result<(), String> {
        self.tick_script_particles(arena, game, time)
    }

    // mafia-re 2a0d9f5 game/mission/C_effects.cpp:211-225 (`C_effects::ClientTick`).
    // Ticks `static_slots` first (even when `last_guid == -1`), then `in_use`.
    pub(crate) fn tick_script_particles(
        &mut self,
        arena: &mut ModelArena,
        game: &GameInlineState,
        time: u32,
    ) -> Result<(), String> {
        let mut rng = ParticleRandom(game.random_source());
        let storage = &mut self.dynamic;
        for slot in &mut storage.static_slots {
            let _ = slot.tick(arena, time as i32, &mut storage.pools, &mut rng)?;
        }
        try_tick_active_emitters(&mut self.state, |handle| {
            let slot = &mut storage.slots[handle as usize];
            let alive = slot.tick(arena, time as i32, &mut storage.pools, &mut rng)?;
            if !alive {
                slot.reset(&mut storage.pools);
            }
            Ok(alive)
        })
    }

    /// Live particle visuals paired with their extracted sprite metadata,
    /// yielding `static_slots` first, then `in_use` (`C_effects::ClientTick` order).
    #[cfg(test)]
    pub(crate) fn particle_visuals(
        &self,
    ) -> impl Iterator<Item = (&ParticleVisual, &ParticleSprite)> {
        let static_iter = self.dynamic.static_slots.iter().flat_map(slot_visuals);
        let dynamic_iter = self
            .state
            .in_use
            .iter()
            .flat_map(move |&handle| slot_visuals(&self.dynamic.slots[handle as usize]));
        static_iter.chain(dynamic_iter)
    }

    /// Resolved textured and animated particle visuals ready for GPU rendering,
    /// yielding `static_slots` first, then `in_use` (`C_effects::ClientTick` order).
    pub fn textured_particle_visuals(&self) -> impl Iterator<Item = TexturedParticleVisual> + '_ {
        let static_iter = self
            .dynamic
            .static_slots
            .iter()
            .flat_map(slot_textured_visuals);
        let dynamic_iter =
            self.state.in_use.iter().flat_map(move |&handle| {
                slot_textured_visuals(&self.dynamic.slots[handle as usize])
            });
        static_iter.chain(dynamic_iter)
    }

    #[cfg(test)]
    pub(crate) fn active_particle_guids(&self) -> Vec<i32> {
        self.state
            .in_use
            .iter()
            .map(|&h| self.dynamic.slots[h as usize].guid)
            .collect()
    }
}

#[cfg(test)]
fn slot_visuals(slot: &EmitterSlot) -> impl Iterator<Item = (&ParticleVisual, &ParticleSprite)> {
    slot.emitter
        .types
        .iter()
        .zip(&slot.sprites)
        .flat_map(|(kind, sprite)| {
            kind.particles
                .iter()
                .filter_map(move |p| p.visual.as_ref().filter(|v| v.on).map(|v| (v, sprite)))
        })
}

fn slot_textured_visuals(slot: &EmitterSlot) -> impl Iterator<Item = TexturedParticleVisual> + '_ {
    slot.emitter
        .types
        .iter()
        .enumerate()
        .zip(&slot.sprites)
        .flat_map(move |((type_idx, kind), sprite)| {
            let ages = slot.ages_ms.get(type_idx).map(Vec::as_slice).unwrap_or(&[]);
            kind.particles
                .iter()
                .enumerate()
                .filter_map(move |(p_idx, p)| {
                    let v = p.visual.as_ref().filter(|v| v.on)?;
                    let age_ms = ages
                        .get(p_idx)
                        .copied()
                        .unwrap_or_else(|| p.duration.saturating_sub(p.time_left).max(0) as u32);
                    let frame_index = sprite.frame_index_for_age(age_ms);
                    let texture = sprite.frames.get(frame_index).cloned();
                    Some(TexturedParticleVisual {
                        pos: [v.pos.x, v.pos.y, v.pos.z],
                        scale: [v.scale.x, v.scale.y, v.scale.z],
                        size: sprite.size,
                        radius: sprite.radius,
                        rot: v.rot,
                        roll_rad: 2.0 * v.rot.v.z.atan2(v.rot.s),
                        billboard: v.billboard,
                        color: sprite.color,
                        texture_tint: sprite.texture_tint,
                        transparency: v.transparency,
                        part_flags: v.part_flags,
                        sort_group: v.sort_group,
                        animated: sprite.animated,
                        age_ms,
                        frame_index,
                        texture,
                        additive: sprite.additive || (v.part_flags & 3) == 0,
                    })
                })
        })
}

fn trim_nul(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())]
}

fn effect_model_open_path(raw: &[u8]) -> Option<String> {
    let trimmed = trim_nul(raw);
    if trimmed.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(trimmed).ok()?;
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("models/") || lower.starts_with("models\\") {
        Some(text.to_owned())
    } else {
        Some(format!("models/{text}"))
    }
}

/// Load a static effect `.4ds` into an isolated scratch [`ModelArena`], extract
/// all visual child templates and decoded textures, and immediately release the
/// temporary `ModelKey` and unused buffers so zero arena or visual allocations
/// leak.
fn load_cached_effect_model(
    permissive: bool,
    installation: &lhr_assets::Installation,
    open_path: &str,
    texture_cache: &mut ParticleTextureCache,
) -> Option<CachedEffectModel> {
    let mut scratch = ModelArena::default();
    scratch.set_permissive_original_data(permissive);
    if let Ok(visuals) = scratch.visual_resource_owner_mut() {
        let _ = visuals.enable_inspection_rgba8_color_key();
    }
    let model = scratch.create_model().ok()?;
    let usable = match scratch.open_original_cache_model(model, installation, open_path) {
        Ok(_) => true,
        Err(failure) => {
            !failure.partial.frames().is_empty()
                && !scratch
                    .loaded_visual_resources()
                    .is_some_and(|resources| resources.has_incomplete_admission())
        }
    };

    let mut frames = Vec::new();
    if usable {
        const ENUMF_VISUAL: u32 = 1;
        let mut visual_keys = Vec::new();
        let mut at = scratch.links(model.root()).ok().and_then(|l| l.child);
        while let Some(child) = at {
            let _ = enum_subtree(
                &scratch,
                child,
                &mut |key| {
                    visual_keys.push(key);
                    ENUM_OK
                },
                ENUMF_VISUAL,
                None,
                MAX_LOOKUP_VISITS,
            );
            at = scratch.links(child).ok().and_then(|l| l.next);
        }
        for source in visual_keys {
            let Ok(name_bytes) = scratch.frame_orig_name_or_empty(source) else {
                continue;
            };
            let name_bytes = name_bytes.to_vec();
            let Ok(rot) = scratch.graph.frame_rotation(source) else {
                continue;
            };
            let Ok(template) = ParticleSprite::read_template(&scratch, source, texture_cache)
            else {
                continue;
            };
            let [w, x, y, z] = rot.wxyz;
            frames.push(CachedVisualFrame {
                name_bytes,
                source_frame_id: source.0,
                rotation: Quat::new(w, x, y, z),
                template,
            });
        }
    }

    let _ = scratch.release(model.root());
    if let Some(resources) = scratch.loaded_visual_resources_mut() {
        let _ = resources.reclaim_unused_buffers();
    }
    usable.then_some(CachedEffectModel { frames })
}

impl CutsceneParticlesBackend for SessionEffects {
    // mafia-re 2a0d9f5 game/mission/C_effects.cpp:237-295. Erase by GUID,
    // preserving order. An unknown or already retired GUID does nothing.
    fn destroy_particle(&mut self, guid: i32) {
        let Ok(at) = self
            .state
            .in_use
            .binary_search_by_key(&guid, |&handle| self.dynamic.slots[handle as usize].guid)
        else {
            return;
        };
        let handle = self.state.in_use.remove(at);
        self.dynamic.slots[handle as usize].reset(&mut self.dynamic.pools);
        self.state.free_emitters.push(handle);
    }
}

// File-format boundary. The reader keeps scalar words so the integer
// fields survive bit-for-bit. Only the three millisecond/count operands
// are converted with the PC float-to-long operation. See mafia-re 2a0d9f5
// game/mission/C_effects.h:69-86,159-181 and Game.exe RVAs 0x49d48..0x4a017.
fn vector(words: &[u32]) -> Vec3 {
    Vec3::new(
        f32::from_bits(words[0]),
        f32::from_bits(words[1]),
        f32::from_bits(words[2]),
    )
}

fn make_type(
    part: &EffectPart,
    parent: Option<&Rc<RefCell<ParticleFrame>>>,
    visual: ParticleFrame,
    pools: &mut ParticlePools,
) -> ParticleType {
    let words = &part.parameter_words;
    let mut kind = pools.particle_parts.pop().unwrap_or_default();
    kind.init(ParticleTypeInitParams {
        parent: parent.map(Rc::clone),
        frame: Some(Rc::new(RefCell::new(visual))),
        offset: vector(words),
        offset_spread: vector(&words[3..]),
        burst: words[23] as i32,
        rate: f32::from_bits(words[22]),
        rate_fall: f32::from_bits(words[24]),
        fall_delay: ftol_low_word(f32::from_bits(words[25])),
        repeats: ftol_low_word(f32::from_bits(words[26])),
        restart_delay: ftol_low_word(f32::from_bits(words[27])),
    });
    kind.dir = vector(&words[6..]);
    kind.dir_spread = vector(&words[9..]);
    kind.speed = f32::from_bits(words[12]);
    kind.speed_spread = f32::from_bits(words[13]);
    kind.scale = vector(&words[14..]);
    kind.scale_spread = vector(&words[17..]);
    kind.transparency = f32::from_bits(words[20]);
    kind.transparency_spread = f32::from_bits(words[21]);
    kind.blend = words[28] as i32;
    kind.flags = words[30] as i32;
    for subpart in &part.subparts {
        let mut phase = pools.particle_subparts.pop().unwrap_or_default();
        read_phase(&mut phase, subpart);
        kind.subparts.push(phase);
    }
    kind
}

fn read_phase(phase: &mut ParticleSubpart, subpart: &EffectSubpart) {
    let words = &subpart.parameter_words;
    phase.dir = vector(words);
    phase.dir_spread = vector(&words[3..]);
    phase.rot_speed = vector(&words[6..]);
    phase.duration = words[9] as i32;
    phase.duration_range = words[10] as i32;
    phase.scale = vector(&words[11..]);
    phase.scale_range = vector(&words[14..]);
    phase.transparency = f32::from_bits(words[17]);
    phase.transparency_range = f32::from_bits(words[18]);
    phase.speed_change = f32::from_bits(words[19]);
    phase.speed_change_range = f32::from_bits(words[20]);
    phase.flags = words[21] as i32;
    phase.gravity = f32::from_bits(words[22]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects_table::Effect;
    use crate::mission_effects::EffectsTableBackend;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct StaticTable(Vec<Effect>);
    impl EffectsTableBackend<Effect> for StaticTable {
        type Error = String;
        fn load_effects_table(&mut self, effects: &mut Vec<Effect>) -> Result<(), String> {
            effects.extend(self.0.iter().cloned());
            Ok(())
        }
    }

    struct TempAssetDir(PathBuf);
    impl TempAssetDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(1);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "lhr-session-effects-{tag}-{}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, bytes).unwrap();
        }
    }

    impl Drop for TempAssetDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn make_solid_bmp_24(rgb: [u8; 3]) -> Vec<u8> {
        let mut bytes = vec![0u8; 70];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&70u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&2i32.to_le_bytes());
        bytes[22..26].copy_from_slice(&2i32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        let bgr = [rgb[2], rgb[1], rgb[0]];
        for row in 0..2 {
            let base = 54 + row * 8;
            bytes[base..base + 3].copy_from_slice(&bgr);
            bytes[base + 3..base + 6].copy_from_slice(&bgr);
        }
        bytes
    }

    fn material_bytes(
        flags: u32,
        diffuse: [f32; 3],
        emission: [f32; 3],
        opacity: f32,
        texture: &str,
        alpha_texture: Option<&str>,
        anim: Option<(u8, u32, u32)>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(flags.to_le_bytes());
        for v in [
            1.0f32,
            1.0,
            1.0,
            diffuse[0],
            diffuse[1],
            diffuse[2],
            emission[0],
            emission[1],
            emission[2],
            opacity,
        ] {
            out.extend(v.to_le_bytes());
        }
        out.push(u8::try_from(texture.len()).unwrap());
        out.extend_from_slice(texture.as_bytes());
        if let Some(alpha) = alpha_texture {
            out.push(u8::try_from(alpha.len()).unwrap());
            out.extend_from_slice(alpha.as_bytes());
        }
        if let Some((num_frames, loop_frame, frame_delay)) = anim {
            out.push(num_frames);
            out.push(0); // env_num_frames
            out.extend(loop_frame.to_le_bytes());
            out.extend(frame_delay.to_le_bytes());
            out.extend(0u32.to_le_bytes());
            out.extend(0u32.to_le_bytes());
        }
        out
    }

    fn mesh_frame_bytes(name: &[u8], mat_id: u16) -> Vec<u8> {
        let verts = [[-1.0f32, -0.5, 0.0], [1.0, -0.5, 0.0], [0.0, 0.5, 0.0]];
        let mut b = vec![1u8, 0u8, 0u8, 0u8];
        b.extend(0u16.to_le_bytes()); // parent = 0
        for v in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            b.extend(v.to_le_bytes());
        }
        b.push(0x11);
        b.push(u8::try_from(name.len()).unwrap());
        b.extend_from_slice(name);
        b.push(0); // properties
        b.extend(0u16.to_le_bytes()); // instance_id = 0
        b.push(1); // 1 LOD
        b.extend(0.0f32.to_le_bytes());
        b.extend(3u16.to_le_bytes());
        for v in verts {
            for c in [v[0], v[1], v[2], 0.0, 1.0, 0.0, 0.0, 0.0] {
                b.extend(c.to_le_bytes());
            }
        }
        b.push(1); // 1 face group
        b.extend(1u16.to_le_bytes()); // 1 triangle
        for idx in [0u16, 1, 2] {
            b.extend(idx.to_le_bytes());
        }
        b.extend(mat_id.to_le_bytes());
        b
    }

    fn four_ds(materials: &[Vec<u8>], frames: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"4DS\0".to_vec();
        out.extend(29u16.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend(u16::try_from(materials.len()).unwrap().to_le_bytes());
        for m in materials {
            out.extend_from_slice(m);
        }
        out.extend(u16::try_from(frames.len()).unwrap().to_le_bytes());
        for f in frames {
            out.extend_from_slice(f);
        }
        out.push(0); // LoadAnimCount
        out
    }

    fn make_chunk(kind: u16, body: &[u8]) -> Vec<u8> {
        let mut out = kind.to_le_bytes().to_vec();
        out.extend(((body.len() + 6) as i32).to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    fn matrix_bytes(pos: [f32; 3], dir: [f32; 3]) -> [u8; 0x40] {
        let mut m = [0.0f32; 16];
        m[0] = 1.0;
        m[4] = dir[0];
        m[5] = dir[1];
        m[6] = dir[2];
        m[10] = 1.0;
        m[12] = pos[0];
        m[13] = pos[1];
        m[14] = pos[2];
        m[15] = 1.0;
        let mut out = [0u8; 0x40];
        for (i, v) in m.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&v.to_le_bytes());
        }
        out
    }

    fn effect_chunk(effect_id: i32, pos: [f32; 3], dir: [f32; 3], frame: Option<&[u8]>) -> Vec<u8> {
        let mut body = matrix_bytes(pos, dir).to_vec();
        body.extend(effect_id.to_le_bytes());
        if let Some(name) = frame {
            let mut n = name.to_vec();
            n.push(0);
            body.extend(make_chunk(0x10, &n));
        }
        make_chunk(0x3e8, &body)
    }

    fn build_effect(
        model: &[u8],
        frame: &[u8],
        blend: u32,
        local_pos: bool,
        rate: f32,
        duration_ms: u32,
    ) -> Effect {
        let mut sub = EffectSubpart::default();
        sub.parameter_words[9] = duration_ms;
        sub.parameter_words[17] = 1.0f32.to_bits(); // end transparency = 1.0
        sub.parameter_words[21] = 0x20; // SUBPARTF_STILL so world pos stays exact

        let mut part = EffectPart {
            frame: frame.to_vec(),
            ..EffectPart::default()
        };
        part.parameter_words[12] = 0.0f32.to_bits(); // speed = 0
        part.parameter_words[20] = 1.0f32.to_bits(); // transparency = 1.0
        part.parameter_words[22] = rate.to_bits();
        part.parameter_words[23] = 1; // burst = 1
        part.parameter_words[26] = 0.0f32.to_bits(); // single cycle
        part.parameter_words[28] = blend;
        part.parameter_words[30] = 1; // PTYPEF_BILLBOARD
        part.subparts.push(sub);

        Effect {
            model: model.to_vec(),
            parts: vec![part],
            flags: [0, u8::from(local_pos)],
            ..Effect::default()
        }
    }

    #[test]
    fn static_effects_bin_hydrates_textured_animated_emitters_and_releases_with_zero_leaks() {
        let dir = TempAssetDir::new("static-hydrated");

        // 6-frame animated additive flame (FLAME1_0000..0005.bmp, 180ms/frame, loop_frame = 2).
        for idx in 0..6u8 {
            let color = [200 + idx * 10, 80 + idx * 20, 10];
            dir.write(
                &format!("maps/FLAME1_000{idx}.bmp"),
                &make_solid_bmp_24(color),
            );
        }
        // Alpha-masked smoke texture (2smoke1.bmp + 2smoke1+.bmp grayscale alpha = 128).
        dir.write("maps/2smoke1.bmp", &make_solid_bmp_24([180, 180, 180]));
        dir.write("maps/2smoke1+.bmp", &make_solid_bmp_24([128, 128, 128]));

        let flame_mat = material_bytes(
            0x8404_0000, // MATF_ADD_MODE | MATF_ANIM_TEXTURE | MATF_DIFFUSE_MAP
            [1.0, 1.0, 1.0],
            [0.5, 0.2, 0.0],
            1.0,
            "FLAME1_0000.bmp",
            None,
            Some((6, 2, 180)),
        );
        let smoke_mat = material_bytes(
            0x4004_0000, // MATF_TXT_ALPHA | MATF_DIFFUSE_MAP
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            1.0,
            "2smoke1.bmp",
            Some("2smoke1+.bmp"),
            None,
        );
        dir.write(
            "models/ohen.4ds",
            &four_ds(
                &[flame_mat, smoke_mat],
                &[mesh_frame_bytes(b"Flame", 1), mesh_frame_bytes(b"Smoke", 2)],
            ),
        );

        let installation = lhr_assets::Installation::open(&dir.0).unwrap();
        let mut arena = ModelArena::default();
        let attached_model = arena.create_model().unwrap();
        let attached_frame = attached_model.root();
        arena
            .set_frame_position(attached_frame, [30.0, 4.0, -12.0])
            .unwrap();
        let live_frames_before = arena.live_frame_count();

        // Effect 0: standalone world-matrix animated flame (local_pos = false, burst only).
        // Effect 1: frame-attached alpha-masked smoke (local_pos = true, burst + 0.5/s rate).
        let mut effects = SessionEffects::construct_with(&mut StaticTable(vec![
            build_effect(b"ohen.i3d", b"flame", 2, false, 0.0, 3000),
            build_effect(b"ohen.i3d", b"smoke", 1, true, 0.5, 3000),
        ]))
        .unwrap();
        assert!(effects
            .mission_start_with(&mut StaticTable(Vec::new()))
            .unwrap());

        // Build effects.bin with 1 standalone flame + 1 frame-attached smoke.
        let mut bin_body = effect_chunk(0, [10.0, 2.0, 5.0], [0.0, 3.0, 0.0], None);
        bin_body.extend(effect_chunk(
            1,
            [1.0, 0.5, -2.0],
            [0.0, 1.0, 0.0],
            Some(b"xv sud10"),
        ));
        let effects_bin = make_chunk(0x64, &bin_body);

        let outcome = effects
            .load_static_particles_with_permissive(
                Some(&effects_bin),
                |name| {
                    assert_eq!(name, b"xv sud10");
                    Ok(Some(attached_frame))
                },
                true,
            )
            .unwrap();
        assert_eq!(
            outcome,
            super::super::StaticParticlesOutcome::Read { effects: 2 }
        );
        assert_eq!(effects.pending_static_emitter_count(), 2);

        // Hydrate: models/ohen.4ds is loaded ONCE, cached, and scratch resources
        // are released immediately with zero live frame leaks on caller's arena.
        let hydrated = effects.hydrate_static_emitters(&mut arena, &installation);
        assert_eq!(hydrated, 2);
        assert_eq!(effects.pending_static_emitter_count(), 0);
        assert_eq!(effects.active_static_emitter_count(), 2);
        assert_eq!(effects.cached_static_model_count(), 1);
        assert_eq!(arena.live_frame_count(), live_frames_before);
        // Re-hydrating is idempotent and does not duplicate emitters.
        assert_eq!(
            effects.hydrate_static_emitters(&mut arena, &installation),
            0
        );

        // Tick static emitters even though `last_guid == -1` (no script emits).
        assert_eq!(effects.last_guid(), -1);
        let mut game = GameInlineState::default();
        game.seed_random(42);
        effects.tick_particles(&mut arena, &game, 16).unwrap();

        let visuals: Vec<_> = effects.textured_particle_visuals().collect();
        assert_eq!(visuals.len(), 2);

        // Visual 0: standalone animated flame at [10, 2, 5], frame 0 at age 0ms.
        let flame = &visuals[0];
        assert_eq!(flame.pos, [10.0, 2.0, 5.0]);
        assert!(flame.additive);
        assert!(flame.animated);
        assert_eq!(flame.age_ms, 0);
        assert_eq!(flame.frame_index, 0);
        let flame_tex_0 = flame.texture.as_ref().expect("flame frame 0 texture");
        assert_eq!(flame_tex_0.repeat, [false, false]);
        assert_eq!(&flame_tex_0.rgba[..4], &[200, 80, 10, 255]);

        // Visual 1: frame-attached smoke follows `attached_frame` ([30, 4, -12] + [1, 0.5, -2]),
        // with `+.bmp` grayscale alpha 128 composed into RGBA8!
        let smoke = &visuals[1];
        assert_eq!(smoke.pos, [31.0, 4.5, -14.0]);
        assert!(!smoke.additive);
        assert!(!smoke.animated);
        let smoke_tex = smoke.texture.as_ref().expect("smoke alpha-masked texture");
        assert_eq!(smoke_tex.repeat, [false, false]);
        assert_eq!(&smoke_tex.rgba[..4], &[180, 180, 180, 128]);

        // Advance 180ms -> flame selects frame 1 (`[210, 100, 10, 255]`).
        effects.tick_particles(&mut arena, &game, 180).unwrap();
        let visuals_180: Vec<_> = effects.textured_particle_visuals().collect();
        assert_eq!(visuals_180.len(), 2);
        assert_eq!(visuals_180[0].age_ms, 180);
        assert_eq!(visuals_180[0].frame_index, 1);
        assert_eq!(
            &visuals_180[0].texture.as_ref().unwrap().rgba[..4],
            &[210, 100, 10, 255]
        );

        // Advance another 180ms (360ms total) -> flame selects frame 2.
        effects.tick_particles(&mut arena, &game, 180).unwrap();
        let visuals_360: Vec<_> = effects.textured_particle_visuals().collect();
        assert_eq!(visuals_360.len(), 2);
        assert_eq!(visuals_360[0].age_ms, 360);
        assert_eq!(visuals_360[0].frame_index, 2);
        assert_eq!(
            &visuals_360[0].texture.as_ref().unwrap().rgba[..4],
            &[220, 120, 10, 255]
        );

        // Advance 720ms (1080ms total -> raw frame 6) -> wraps to `loop_frame == 2`!
        effects.tick_particles(&mut arena, &game, 720).unwrap();
        let visuals_1080: Vec<_> = effects.textured_particle_visuals().collect();
        assert_eq!(visuals_1080.len(), 2);
        assert_eq!(visuals_1080[0].age_ms, 1080);
        assert_eq!(visuals_1080[0].frame_index, 2);
        assert!(Arc::ptr_eq(
            visuals_1080[0].texture.as_ref().unwrap(),
            visuals_360[0].texture.as_ref().unwrap()
        ));

        // Move `attached_frame` and advance 1000ms (smoke emit_time reaches 2080ms >= 2000ms):
        // original smoke keeps its world position while the newly emitted smoke follows the moved frame.
        arena
            .set_frame_position(attached_frame, [50.0, 8.0, -20.0])
            .unwrap();
        effects.tick_particles(&mut arena, &game, 1000).unwrap();
        let visuals_moved: Vec<_> = effects.textured_particle_visuals().collect();
        assert_eq!(visuals_moved.len(), 3);
        assert_eq!(visuals_moved[1].pos, [31.0, 4.5, -14.0]);
        assert_eq!(visuals_moved[2].pos, [51.0, 8.5, -22.0]);
        assert!(Arc::ptr_eq(
            visuals_moved[1].texture.as_ref().unwrap(),
            visuals_moved[2].texture.as_ref().unwrap()
        ));

        // Release via `mission_done`: zero static/dynamic emitters, zero cached
        // models/textures, zero live mission entries.
        assert!(effects.mission_done());
        assert_eq!(effects.static_emitter_count(), 0);
        assert_eq!(effects.active_static_emitter_count(), 0);
        assert_eq!(effects.pending_static_emitter_count(), 0);
        assert_eq!(effects.cached_static_model_count(), 0);
        assert_eq!(effects.cached_texture_count(), 0);
        assert_eq!(effects.live_mission_entries(), 0);
        assert_eq!(effects.particle_visuals().count(), 0);
        assert_eq!(effects.textured_particle_visuals().count(), 0);

        arena.release(attached_model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    }

    #[test]
    fn pre_mission_start_abort_releases_hydrated_static_emitters_and_caches_to_zero() {
        let dir = TempAssetDir::new("pre-mission-start-abort");
        dir.write("maps/2smoke1.bmp", &make_solid_bmp_24([180, 180, 180]));
        let smoke_mat = material_bytes(
            0x0004_0000, // MATF_DIFFUSE_MAP
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            1.0,
            "2smoke1.bmp",
            None,
            None,
        );
        dir.write(
            "models/smoke_only.4ds",
            &four_ds(&[smoke_mat], &[mesh_frame_bytes(b"Smoke", 1)]),
        );

        let installation = lhr_assets::Installation::open(&dir.0).unwrap();
        let mut arena = ModelArena::default();
        let mut driver = DriverSceneOwner::default();
        let mut effects = SessionEffects::construct_with(&mut StaticTable(vec![build_effect(
            b"smoke_only.i3d",
            b"smoke",
            1,
            false,
            0.0,
            3000,
        )]))
        .unwrap();

        // Load and hydrate static particles BEFORE `mission_start` is ever entered.
        assert!(!effects.started());
        let effects_bin = make_chunk(
            0x64,
            &effect_chunk(0, [4.0, 1.0, 2.0], [0.0, 1.0, 0.0], None),
        );
        effects
            .load_static_particles_with_permissive(Some(&effects_bin), |_| Ok(None), true)
            .unwrap();
        assert_eq!(effects.pending_static_emitter_count(), 1);
        assert!(effects.live_mission_entries() >= 2);

        let hydrated =
            effects.hydrate_static_emitters_with_driver(&mut arena, &mut driver, &installation);
        assert_eq!(hydrated, 1);
        assert_eq!(effects.pending_static_emitter_count(), 0);
        assert_eq!(effects.active_static_emitter_count(), 1);
        assert_eq!(effects.cached_static_model_count(), 1);
        assert_eq!(effects.cached_texture_count(), 1);
        assert!(
            effects.live_mission_entries() >= 4,
            "live_mission_entries must count static_emitters, static_slots, cached_static_models, and texture_cache"
        );

        // Simulate `MissionLoadSession` discard teardown before `Mission_Start`:
        // `mission_done()` returns false when `!started`, so fallback `release_effects()` runs.
        let done = effects.mission_done();
        assert!(!done);
        if !done {
            effects.release_effects();
        }
        assert_eq!(effects.static_emitter_count(), 0);
        assert_eq!(effects.active_static_emitter_count(), 0);
        assert_eq!(effects.pending_static_emitter_count(), 0);
        assert_eq!(effects.cached_static_model_count(), 0);
        assert_eq!(effects.cached_texture_count(), 0);
        assert_eq!(effects.cached_emitor_texture_count(), 0);
        assert_eq!(effects.live_mission_entries(), 0);
        assert_eq!(arena.live_frame_count(), 0);
    }
}
