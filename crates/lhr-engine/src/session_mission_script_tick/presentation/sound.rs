//! C_game's numbered effects own a creator reference. PLAYSOUNDEX operates
//! on a caller's existing scene frame and never allocates a game number.
//! mafia-re 2a0d9f5 game/mission/game.cpp:3547-3606,3622-3633 and
//! game/mission/C_program.cpp:3491-3525,5196-5210.
#![forbid(unsafe_code)]

use super::{
    frame_key, scene_key, FrameReferenceId, GameInlineState, ModelArena, PresentationOwners,
    ScriptPresentationWorld,
};
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKind;
use crate::mission_load_session::actors_game_init::SessionSoundTableBackend;
use crate::model_loading::ModelError;
use crate::runtime_audio::{PlaybackQuery, RuntimeAudio, SoundId, SoundKind};

#[path = "sound/human.rs"]
mod human;
#[path = "sound/impact.rs"]
mod impact;
#[path = "sound/volume.rs"]
mod volume;
pub(crate) use volume::get_volume;
pub(super) use volume::set_volume;

#[derive(Default)]
pub(super) struct SpatialSounds {
    playing: Vec<PlayingSound>,
    borrowed: Vec<SoundBinding>,
    // A host interruption can leave an allocated frame before publication.
    pending: Vec<SoundKey>,
}

struct PlayingSound {
    binding: SoundBinding,
    number: i32,
    // Play3DSound only establishes a target when the caller requests a
    // fade-in. An ordinary stop never needs to read this field.
    target_volume: Option<f32>,
    fade: Option<f32>,
    last_time_ms: u32,
}

#[derive(Clone)]
struct SoundBinding {
    key: SoundKey,
    id: SoundId,
}

enum SoundAnchor {
    Parent(Option<FrameReferenceId>),
    World([f32; 3]),
}

pub(super) struct ScriptSound<'a> {
    pub kind: SoundKind,
    pub name: &'a [u8],
    pub range: f32,
    pub volume: f32,
    pub fade: f32,
}

fn audio_owner(arena: &ModelArena) -> Result<RuntimeAudio, String> {
    Ok(arena
        .host_sound_backend()
        .map_err(|error| format!("sound backend: {error:?}"))?
        .audio
        .clone())
}

fn audio_error(error: crate::runtime_audio::AudioError) -> String {
    format!("script spatial sound: {error}")
}

impl ModelArena {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3334-3387 and
    // ls3df/I3D/frames/I3d_sound.cpp:347-390. FRM_SETON takes the
    // immediate two-argument overload on the existing sound frame.
    pub(crate) fn set_script_sound_playback(
        &mut self,
        frame: crate::frame_transform::FrameKey,
        on: bool,
    ) -> Result<(), String> {
        let key = self
            .sound_key(frame)
            .map_err(|error| format!("sound frame: {error:?}"))?;
        let binding = SoundBinding::new(self, key)?;
        let audio = audio_owner(self)?;
        if on {
            binding.sync(self, &audio)?;
        }
        binding.set_on(self, &audio, on, true)
    }
}

impl SoundBinding {
    fn new(arena: &ModelArena, key: SoundKey) -> Result<Self, String> {
        let id = arena
            .sound(key)
            .map_err(|error| format!("script sound frame: {error:?}"))?
            .audio_id()
            .clone();
        Ok(Self { key, id })
    }

    fn validate(&self, arena: &ModelArena) -> Result<(), String> {
        let frame = arena
            .sound(self.key)
            .map_err(|error| format!("script sound frame: {error:?}"))?;
        if frame.audio_id() != &self.id {
            return Err("script sound lost its original mixer identity".into());
        }
        Ok(())
    }

    fn sync(&self, arena: &mut ModelArena, audio: &RuntimeAudio) -> Result<(), String> {
        self.validate(arena)?;
        let frame = self.key.frame();
        let world = arena
            .graph
            .presentation_world_matrix(frame)
            .map_err(|error| format!("sound transform: {error:?}"))?;
        let scale = arena
            .state(frame)
            .map_err(|error| format!("sound scale: {error:?}"))?
            .world_scale;
        audio
            .set_sound_transform(
                &self.id,
                std::array::from_fn(|i| world.elements[12 + i]),
                std::array::from_fn(|i| world.elements[8 + i]),
                scale,
            )
            .map_err(audio_error)
    }

    fn set_on(
        &self,
        arena: &mut ModelArena,
        audio: &RuntimeAudio,
        on: bool,
        immediate: bool,
    ) -> Result<(), String> {
        self.validate(arena)?;
        audio.validate_sound_id(&self.id).map_err(audio_error)?;
        arena
            .set_frame_on(self.key.frame(), u32::from(on))
            .map_err(|error| format!("script frame SetOn: {error:?}"))?;
        audio
            .set_sound_playback(&self.id, on, immediate)
            .map_err(audio_error)
    }

    fn release(&self, arena: &mut ModelArena, audio: &RuntimeAudio) -> Result<(), String> {
        self.set_on(arena, audio, false, true)?;
        arena
            .link_frame(self.key.frame(), None, 0)
            .map_err(|error| format!("script sound unlink: {error:?}"))?;
        arena
            .release(self.key.frame())
            .map_err(|error| format!("script sound release: {error:?}"))
    }
}

impl crate::mission_load_session::MissionLoadSession {
    // mafia-re 2a0d9f5 game/vehicles/VE_BreakageGlass.cpp:448-454.
    // GAME RVA 0x162170, call at 0x1626ae verified against REA. The
    // one-shot belongs to the primary sector at the pane's world position.
    pub(in crate::mission_load_session) fn play_explosion_glass_sample(
        &mut self,
        name: &str,
        pos: [f32; 3],
    ) -> Result<(), String> {
        let scene = self
            .scene()
            .map_err(|e| format!("BreakGlass scene: {e:?}"))?
            .ok_or("BreakGlass scene unavailable")?;
        let mut owners = super::borrow_presentation!(self);
        owners.play_script_sound(
            &mut self.arena,
            scene,
            &mut self.game_inline,
            SoundAnchor::World(pos),
            Some(1.0),
            ScriptSound {
                kind: SoundKind::Point,
                name: name.as_bytes(),
                range: 25.0,
                volume: 1.0,
                fade: 0.0,
            },
        )?;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/game.cpp:3248-3260,3608-3620.
    // The creator reference belongs to this same pending/playing list
    // even if the script stops between creation and Play3DSound.
    pub(in crate::mission_load_session) fn create_explosion_sound(
        &mut self,
    ) -> Result<SoundKey, String> {
        let scene = self
            .scene()
            .map_err(|e| format!("EXPLOSION scene: {e:?}"))?
            .ok_or("EXPLOSION scene unavailable")?;
        let sounds = &mut self.script_presentation.sounds;
        let sound = self
            .driver
            .create_sound_frame(&mut self.arena, &self.resources, scene)
            .map_err(|failure| {
                sounds.pending.extend(failure.frame);
                format!("EXPLOSION sound frame: {:?}", failure.error)
            })?;
        sounds.pending.push(sound);
        Ok(sound)
    }

    pub(in crate::mission_load_session) fn finish_explosion_sound(
        &mut self,
        key: SoundKey,
        play: bool,
    ) -> Result<(), String> {
        let sounds = &mut self.script_presentation.sounds;
        if sounds.pending.last() != Some(&key) {
            return Err("EXPLOSION sound frame changed".into());
        }
        if play {
            let binding = SoundBinding::new(&self.arena, key)?;
            let audio = audio_owner(&self.arena)?;
            binding.sync(&mut self.arena, &audio)?;
            binding.set_on(&mut self.arena, &audio, true, false)?;
            sounds.playing.push(PlayingSound {
                binding,
                number: self.game_inline.allocate_sound_number(),
                target_volume: None,
                fade: None,
                last_time_ms: 0,
            });
        } else {
            self.arena
                .release(key.frame())
                .map_err(|e| format!("EXPLOSION sound release: {e:?}"))?;
        }
        sounds.pending.pop();
        Ok(())
    }
}

impl PresentationOwners<'_> {
    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1293-1317 and
    // game/mission/game.cpp:3610-3620. The game takes the new frame as
    // configured, including when ConstructSound misses its table row.
    pub(in crate::mission_load_session) fn play_pickup_sound(
        &mut self,
        arena: &mut ModelArena,
        scene: crate::scene_ownership::SceneKey,
        game: &mut GameInlineState,
        player: FrameReferenceId,
        table_id: u32,
    ) -> Result<(), String> {
        let sounds = &mut self.state.sounds;
        let sound = self
            .driver
            .create_sound_frame(arena, self.resources, scene)
            .map_err(|failure| {
                sounds.pending.extend(failure.frame);
                format!("pickup sound frame: {:?}", failure.error)
            })?;
        sounds.pending.push(sound);
        let frame = frame_key(arena, player)?;
        let mut pos = arena
            .frame_world_position(frame)
            .map_err(|e| format!("pickup sound player: {e:?}"))?;
        pos[1] = crate::native_precision::add(pos[1], 1.0);
        arena
            .set_frame_position(sound.frame(), pos)
            .map_err(|e| format!("pickup sound SetPos: {e:?}"))?;
        let mut backend = SessionSoundTableBackend {
            sound,
            arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: game.random_source(),
        };
        self.sound_table
            .construct_sound(table_id, &mut backend)
            .map_err(|e| format!("pickup ConstructSound: {e:?}"))?;
        let binding = SoundBinding::new(arena, sound)?;
        let audio = audio_owner(arena)?;
        audio
            .set_sound_kind(&binding.id, SoundKind::Ambient)
            .map_err(audio_error)?;
        binding.sync(arena, &audio)?;
        binding.set_on(arena, &audio, true, false)?;
        binding.set_on(arena, &audio, true, false)?;
        sounds.playing.push(PlayingSound {
            binding,
            number: game.allocate_sound_number(),
            target_volume: None,
            fade: None,
            last_time_ms: 0,
        });
        sounds.pending.pop();
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4958-4965. This
    // optional cue is ambient even when the player is far from the origin.
    pub(super) fn play_mission_end_sound(
        &mut self,
        world: ScriptPresentationWorld<'_>,
        game: &mut GameInlineState,
        name: &[u8],
    ) -> Result<(), String> {
        let scene = scene_key(world.arena, world.scene)?;
        let request = ScriptSound {
            name,
            kind: SoundKind::Ambient,
            range: 20.0,
            volume: 1.0,
            fade: 0.001,
        };
        self.play_script_sound(
            world.arena,
            scene,
            game,
            SoundAnchor::Parent(None),
            Some(20.0),
            request,
        )?;
        Ok(())
    }

    pub(super) fn play_sound(
        &mut self,
        world: ScriptPresentationWorld<'_>,
        game: &mut GameInlineState,
        parent: Option<FrameReferenceId>,
        request: ScriptSound<'_>,
    ) -> Result<i32, String> {
        let arena = world.arena;
        let scene = scene_key(arena, world.scene)?;
        self.play_script_sound(
            arena,
            scene,
            game,
            SoundAnchor::Parent(parent),
            None,
            request,
        )
    }

    // mafia-re 2a0d9f5 game/actors/C_door.cpp:98-130. A door uses an
    // explicit near distance and never fades in. Retain the same numbered
    // source, frame tracking, cache-miss release and mixer as PLAYSOUND.
    pub(in crate::mission_load_session) fn play_door_sound(
        &mut self,
        arena: &mut ModelArena,
        scene: crate::scene_ownership::SceneKey,
        game: &mut GameInlineState,
        parent: Option<FrameReferenceId>,
        name: &[u8],
    ) -> Result<(), String> {
        let request = ScriptSound {
            name,
            kind: SoundKind::Point,
            range: 15.0,
            volume: 1.0,
            fade: 0.0,
        };
        self.play_script_sound(
            arena,
            scene,
            game,
            SoundAnchor::Parent(parent),
            Some(4.0),
            request,
        )?;
        Ok(())
    }

    fn play_script_sound(
        &mut self,
        arena: &mut ModelArena,
        scene: crate::scene_ownership::SceneKey,
        game: &mut GameInlineState,
        anchor: SoundAnchor,
        near: Option<f32>,
        request: ScriptSound<'_>,
    ) -> Result<i32, String> {
        let sounds = &mut self.state.sounds;
        let key = self
            .driver
            .create_sound_frame(arena, self.resources, scene)
            .map_err(|failure| {
                sounds.pending.extend(failure.frame);
                format!("PLAYSOUND CreateFrame: {:?}", failure.error)
            })?;
        sounds.pending.push(key);
        let result = self
            .caches
            .open_static_sound(
                arena,
                self.installation,
                key,
                request.name,
                self.cache_memory,
            )
            .map_err(|error| format!("PLAYSOUND sound_cache.Open: {error:?}"))?;
        if result != 0 {
            arena
                .release(key.frame())
                .map_err(|error| format!("PLAYSOUND cache miss release: {error:?}"))?;
            sounds.pending.pop();
            return Ok(-1);
        }

        let (parent, position) = match anchor {
            SoundAnchor::Parent(frame) => (frame, [0.0; 3]),
            SoundAnchor::World(position) => (None, position),
        };
        arena
            .set_frame_position(key.frame(), position)
            .map_err(|error| format!("PLAYSOUND SetPos: {error:?}"))?;
        let parent = match parent {
            Some(reference) => frame_key(arena, reference)?,
            None => arena
                .scene_primary_sector(scene)
                .map_err(|error| format!("PLAYSOUND primary sector: {error:?}"))?
                .frame(),
        };
        arena
            .link_frame(key.frame(), Some(parent), 0)
            .map_err(|error| format!("PLAYSOUND LinkTo: {error:?}"))?;

        let binding = SoundBinding::new(arena, key)?;
        let audio = audio_owner(arena)?;
        audio
            .set_sound_kind(&binding.id, request.kind)
            .map_err(audio_error)?;
        let near = near.unwrap_or_else(|| crate::native_precision::mul(request.range, 0.5));
        audio
            .set_sound_range(&binding.id, [near, request.range, 0.4, 0.3])
            .map_err(audio_error)?;
        audio
            .set_sound_cone(&binding.id, [std::f32::consts::TAU; 2])
            .map_err(audio_error)?;
        audio
            .set_sound_outside_volume(&binding.id, 0.0)
            .map_err(audio_error)?;
        audio
            .set_sound_volume(&binding.id, request.volume)
            .map_err(audio_error)?;
        arena
            .update_frame(key.frame())
            .map_err(|error| format!("PLAYSOUND Update: {error:?}"))?;
        binding.sync(arena, &audio)?;
        audio.update_sound(&binding.id).map_err(audio_error)?;
        binding.set_on(arena, &audio, true, false)?;
        audio
            .set_sound_looping(&binding.id, false)
            .map_err(audio_error)?;

        let number = game.allocate_sound_number();
        let fade = (request.fade != 0.0).then_some(request.fade);
        if fade.is_some() {
            audio
                .set_sound_volume(&binding.id, 0.0)
                .map_err(audio_error)?;
            game.begin_sound_fade();
        }
        sounds.playing.push(PlayingSound {
            binding,
            number,
            target_volume: fade.map(|_| request.volume),
            fade,
            last_time_ms: 0,
        });
        sounds.pending.pop();
        Ok(number)
    }

    pub(super) fn play_sound_ex(
        &mut self,
        arena: &mut ModelArena,
        game: &GameInlineState,
        reference: FrameReferenceId,
        table_id: u32,
    ) -> Result<(), String> {
        let frame = frame_key(arena, reference)?;
        if arena
            .state(frame)
            .map_err(|error| format!("PLAYSOUNDEX GetType: {error:?}"))?
            .kind
            != FrameKind::Sound
        {
            return Ok(());
        }
        let sound = arena
            .sound_key(frame)
            .map_err(|error| format!("PLAYSOUNDEX sound: {error:?}"))?;
        let mut backend = SessionSoundTableBackend {
            sound,
            arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: game.random_source(),
        };
        if !self
            .sound_table
            .construct_sound(table_id, &mut backend)
            .map_err(|error| format!("PLAYSOUNDEX ConstructSound: {error:?}"))?
        {
            return Ok(());
        }
        let binding = SoundBinding::new(arena, sound)?;
        let audio = audio_owner(arena)?;
        self.state.sounds.track_borrowed(&binding);
        audio
            .set_sound_looping(&binding.id, true)
            .map_err(audio_error)?;
        binding.sync(arena, &audio)?;
        binding.set_on(arena, &audio, true, true)
    }
}

impl SpatialSounds {
    fn track_borrowed(&mut self, binding: &SoundBinding) {
        if !self.borrowed.iter().any(|entry| entry.key == binding.key) {
            self.borrowed.push(binding.clone());
        }
    }

    pub(super) fn stop(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        number: i32,
        speed: f32,
    ) -> Result<(), String> {
        let Some(entry) = self
            .playing
            .iter_mut()
            .rfind(|entry| entry.number == number)
        else {
            return Ok(());
        };
        entry.fade = (speed != 0.0).then_some(-speed);
        if entry.fade.is_some() {
            // The PC increments on each request, even a repeated fade.
            game.begin_sound_fade();
        } else {
            let audio = audio_owner(arena)?;
            entry.binding.set_on(arena, &audio, false, true)?;
        }
        Ok(())
    }

    /// The typed equivalent of the already verified game_spatial_sound
    /// tick phase (GAME 0x5a5a64..0x5a5c7a). Transform sync is independent
    /// of the strict periodic lifetime check. Only PCM advances the cursor.
    pub(super) fn tick(
        &mut self,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        dt_ms: u32,
    ) -> Result<(), String> {
        let due = game.sound_effects_due(dt_ms);
        if self.playing.is_empty() && self.borrowed.is_empty() {
            return Ok(());
        }
        let audio = audio_owner(arena)?;
        self.borrowed.retain(|entry| {
            !matches!(
                arena.frame(entry.key.frame()),
                Err(ModelError::UnknownFrame(_))
            )
        });
        for binding in &self.borrowed {
            binding.sync(arena, &audio)?;
        }
        let mut index = 0;
        while let Some(entry) = self.playing.get_mut(index) {
            entry.binding.sync(arena, &audio)?;
            if due {
                if entry.finished(&audio)? {
                    entry.binding.release(arena, &audio)?;
                    self.playing.swap_remove(index);
                    continue;
                }
                entry.tick_fade(arena, &audio, game, dt_ms)?;
            }
            index += 1;
        }
        Ok(())
    }

    pub(super) fn clear(&mut self, arena: &mut ModelArena) -> Result<(), String> {
        while let Some(&key) = self.pending.last() {
            if arena.sound(key).is_ok() {
                let audio = audio_owner(arena)?;
                SoundBinding::new(arena, key)?.release(arena, &audio)?;
            } else {
                arena
                    .release(key.frame())
                    .map_err(|error| format!("pending script sound release: {error:?}"))?;
            }
            self.pending.pop();
        }
        while let Some(entry) = self.playing.last() {
            let audio = audio_owner(arena)?;
            entry.binding.release(arena, &audio)?;
            self.playing.pop();
        }
        while let Some(binding) = self.borrowed.last() {
            if !matches!(
                arena.frame(binding.key.frame()),
                Err(ModelError::UnknownFrame(_))
            ) {
                let audio = audio_owner(arena)?;
                binding.set_on(arena, &audio, false, true)?;
            }
            self.borrowed.pop();
        }
        Ok(())
    }
}

impl PlayingSound {
    fn finished(&mut self, audio: &RuntimeAudio) -> Result<bool, String> {
        let id = &self.binding.id;
        if !audio
            .sound_is_playing(id, PlaybackQuery::Logical)
            .map_err(audio_error)?
        {
            return Ok(true);
        }
        if !audio.sound_looping(id).map_err(audio_error)? {
            if self.last_time_ms > audio.sound_position_ms(id).map_err(audio_error)? {
                return Ok(true);
            }
            self.last_time_ms = audio.sound_position_ms(id).map_err(audio_error)?;
        }
        Ok(false)
    }

    fn tick_fade(
        &mut self,
        arena: &mut ModelArena,
        audio: &RuntimeAudio,
        game: &mut GameInlineState,
        dt_ms: u32,
    ) -> Result<(), String> {
        let Some(rate) = self.fade else { return Ok(()) };
        let current = audio.sound_volume(&self.binding.id).map_err(audio_error)?;
        let mut value = crate::game_spatial_sound::fade_value::<()>(dt_ms, rate, current)
            .map_err(|error| format!("script sound fade: {error:?}"))?;
        if rate > 0.0 {
            let target = self
                .target_volume
                .ok_or("script sound fade has no initialized target")?;
            if value >= target {
                self.fade = None;
                game.finish_sound_fade();
                value = target;
            }
        } else if value <= 0.0 {
            self.binding.set_on(arena, audio, false, true)?;
            game.finish_sound_fade();
            return Ok(());
        }
        audio
            .set_sound_volume(&self.binding.id, value)
            .map_err(audio_error)
    }
}
