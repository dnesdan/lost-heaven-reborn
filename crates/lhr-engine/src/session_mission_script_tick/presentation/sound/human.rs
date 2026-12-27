//! Human animation notes share the mission sound table, mixer voices and
//! the numbered C_game list. Feet and pump sounds stay with their actor.
#![forbid(unsafe_code)]

use super::{
    audio_error, audio_owner, ModelArena, PlaybackQuery, PlayingSound, SessionSoundTableBackend,
    SoundBinding, SoundKey,
};
use crate::mission_load_session::recorded_animation::NoteTick;
use crate::native_precision::add;

impl NoteTick<'_, '_> {
    fn construct(
        &mut self,
        arena: &mut ModelArena,
        sound: SoundKey,
        id: u32,
    ) -> Result<bool, String> {
        let mut backend = SessionSoundTableBackend {
            sound,
            arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: self.owners.game.random_source(),
        };
        self.owners
            .sound_table
            .construct_sound(id, &mut backend)
            .map_err(|error| format!("human ConstructSound({id}): {error:?}"))
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:822-838. The material
    // lookup for ConstructSound follows the IsPlaying / SetOn calls.
    pub(in crate::mission_load_session) fn step_sound(
        &mut self,
        arena: &mut ModelArena,
        sound: SoundKey,
        material: u8,
        volume: f32,
    ) -> Result<(), String> {
        let binding = SoundBinding::new(arena, sound)?;
        let audio = audio_owner(arena)?;
        if !audio
            .sound_is_playing(&binding.id, PlaybackQuery::Logical)
            .map_err(audio_error)?
        {
            binding.set_on(arena, &audio, false, false)?;
        }
        let id = self
            .owners
            .definitions
            .material_step_sound(material)
            .ok_or_else(|| format!("missing step material {material}"))?;
        if self.construct(arena, sound, id)? {
            binding.sync(arena, &audio)?;
            binding.set_on(arena, &audio, true, false)?;
            audio
                .set_sound_volume(&binding.id, volume)
                .map_err(audio_error)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:9821-9846.
    pub(in crate::mission_load_session) fn pump_sound(
        &mut self,
        arena: &mut ModelArena,
        sound: SoundKey,
    ) -> Result<(), String> {
        let binding = SoundBinding::new(arena, sound)?;
        let audio = audio_owner(arena)?;
        binding.sync(arena, &audio)?;
        binding.set_on(arena, &audio, true, false)
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:862-877,998-1041 and
    // game/mission/game.cpp:3608-3620. Volume precedes ConstructSound.
    // Play3DSound takes ownership even when the table entry is absent.
    pub(in crate::mission_load_session) fn one_shot(
        &mut self,
        arena: &mut ModelArena,
        id: u32,
        volume: Option<f32>,
    ) -> Result<(), String> {
        let actor = &mut self.owners.actor;
        let scene = actor.scene.ok_or("human sound has no scene")?;
        let sounds = &mut self.owners.presentation.sounds;
        let sound = actor
            .driver
            .create_sound_frame(arena, actor.resources, scene)
            .map_err(|failure| {
                sounds.pending.extend(failure.frame);
                format!("human sound frame: {:?}", failure.error)
            })?;
        sounds.pending.push(sound);
        let binding = SoundBinding::new(arena, sound)?;
        let audio = audio_owner(arena)?;
        if let Some(volume) = volume {
            audio
                .set_sound_volume(&binding.id, volume)
                .map_err(audio_error)?;
        }
        let mut pos = arena
            .frame_world_position(actor.model.root())
            .map_err(|error| format!("human sound GetWorldPos: {error:?}"))?;
        pos[1] = add(pos[1], 1.0);
        arena
            .set_frame_position(sound.frame(), pos)
            .map_err(|error| format!("human sound SetPos: {error:?}"))?;
        self.construct(arena, sound, id)?;
        binding.sync(arena, &audio)?;
        binding.set_on(arena, &audio, true, false)?;
        let sounds = &mut self.owners.presentation.sounds;
        sounds.playing.push(PlayingSound {
            binding,
            number: self.owners.game.allocate_sound_number(),
            target_volume: None,
            fade: None,
            last_time_ms: 0,
        });
        sounds.pending.pop();
        Ok(())
    }
}
