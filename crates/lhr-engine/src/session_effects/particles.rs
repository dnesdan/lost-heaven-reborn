//! Dynamic mission particles. The original effect table and GUID lists stay on
//! SessionEffects. The particle clock, phase changes and parent-relative spawns
//! use the existing game_mission_misc types. Only the presentation of their
//! visuals is a WorldFx approximation.
#![forbid(unsafe_code)]

use super::SessionEffects;
use crate::driver_scene::DriverSceneOwner;
use crate::effects_table::{EffectPart, EffectSubpart};
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_transform::FrameKey;
use crate::game_housekeeping::{
    add_cutscene_particle, destroy_cutscene_particles, rnd_unit, CutsceneParticlesBackend,
    GameInlineState, GameRandomSource,
};
use crate::game_mission_misc::{
    Mat4, ParticleEmitter, ParticleEmitterInitParams, ParticleFrame, ParticlePools,
    ParticleSubpart, ParticleType, ParticleTypeInitParams, ParticleVisual, Quat, RngSource, Vec3,
};
use crate::mission_effects::try_tick_active_emitters;
use crate::model_loading::{ModelArena, ModelError, ModelKey};
use crate::native_transform::ftol_low_word;
use crate::script_scheduler::FrameReferenceId;
use std::cell::RefCell;
use std::rc::Rc;

mod visual;
pub(crate) use visual::ParticleSprite;

/// The public GUID and the driver sort group are independent of the private
/// reusable slot. Only EffectsState::in_use and free_emitters own slot indices.
#[derive(Debug, Default)]
pub(super) struct DynamicParticles {
    slots: Vec<EmitterSlot>,
    pools: ParticlePools,
    cutscene: Vec<i32>,
}

#[derive(Debug, Default)]
struct EmitterSlot {
    guid: i32,
    parent: Option<FrameReferenceId>,
    emitter: ParticleEmitter,
    sprites: Vec<ParticleSprite>,
}

impl DynamicParticles {
    pub(super) fn pooled_entries(&self) -> usize {
        self.pools.particle_pool.len()
            + self.pools.particle_parts.len()
            + self.pools.particle_subparts.len()
            + self.cutscene.len()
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
        self.sprites.clear();
    }

    fn tick(
        &mut self,
        arena: &mut ModelArena,
        time: i32,
        pools: &mut ParticlePools,
        rng: &mut ParticleRandom,
    ) -> Result<bool, String> {
        let reference = self.parent.ok_or("particle emitter lost its parent")?;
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
        if !needs_matrix {
            return Ok(self.emitter.tick(time, pools, rng));
        }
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
        Ok(self.emitter.tick(time, pools, rng))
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
            let sprite = ParticleSprite::read(arena, source)?;
            let mut visual = ParticleFrame::new(source.0);
            let [w, x, y, z] = arena
                .graph
                .frame_rotation(source)
                .map_err(|error| format!("particle template rotation: {error:?}"))?
                .wxyz;
            visual.rotation = Quat::new(w, x, y, z);
            visual.has_animated_material = sprite.animated;
            let kind = make_type(part, &frame, visual, &mut storage.pools);
            slot.emitter.types.push(kind);
            slot.sprites.push(sprite);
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
        self.dynamic = DynamicParticles::default();
    }

    // mafia-re 2a0d9f5 game/mission/C_effects.cpp:213-231. The existing
    // static handles are separate and do not index the dynamic slot array.
    pub(crate) fn tick_script_particles(
        &mut self,
        arena: &mut ModelArena,
        game: &GameInlineState,
        time: u32,
    ) -> Result<(), String> {
        let mut rng = ParticleRandom(game.random_source());
        let storage = &mut self.dynamic;
        try_tick_active_emitters(&mut self.state, |handle| {
            let slot = &mut storage.slots[handle as usize];
            let alive = slot.tick(arena, time as i32, &mut storage.pools, &mut rng)?;
            if !alive {
                slot.reset(&mut storage.pools);
            }
            Ok(alive)
        })
    }

    pub(crate) fn particle_visuals(
        &self,
    ) -> impl Iterator<Item = (&ParticleVisual, &ParticleSprite)> {
        self.state.in_use.iter().flat_map(move |&handle| {
            let slot = &self.dynamic.slots[handle as usize];
            slot.emitter
                .types
                .iter()
                .zip(&slot.sprites)
                .flat_map(|(kind, sprite)| {
                    kind.particles.iter().filter_map(move |p| {
                        p.visual.as_ref().filter(|v| v.on).map(|v| (v, sprite))
                    })
                })
        })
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
    parent: &Rc<RefCell<ParticleFrame>>,
    visual: ParticleFrame,
    pools: &mut ParticlePools,
) -> ParticleType {
    let words = &part.parameter_words;
    let mut kind = pools.particle_parts.pop().unwrap_or_default();
    kind.init(ParticleTypeInitParams {
        parent: Some(Rc::clone(parent)),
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
