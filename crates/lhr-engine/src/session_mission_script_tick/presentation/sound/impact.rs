//! C_PhThing uses its own sound frame, without registering a separate
//! numbered Play3DSound or taking another reference to it.
#![forbid(unsafe_code)]

use super::*;
use crate::game_definition_tables::{DefinitionKind, GameDefinitionTables};
use crate::game_housekeeping::GameRandomSource;
use crate::native_precision::{add, div, mul, sub};
use crate::ph_thing_state::{PhThingSound, PhThingState};

impl PresentationOwners<'_> {
    // mafia-re 2a0d9f5 game/actors/C_PhThings.cpp:273-299 (99.09%),
    // Game.exe 0x45a7a0, REA/Ghidra
    // ev_96bdf53f8937279942b8431998000da16538c53ea179146d69f080ad13142b31.
    // The existing ph_thing_update::collision_sound also verifies the
    // PC24 volume expression. The caller clears the contact on success.
    pub(in crate::mission_load_session) fn play_thing_impact(
        &mut self,
        arena: &mut ModelArena,
        definitions: &GameDefinitionTables,
        random: &GameRandomSource,
        body: &mut PhThingState,
        ms: u32,
    ) -> Result<(), String> {
        let PhThingSound::Frame(reference) = body.sound else {
            return Err("C_PhThing lost impact sound".into());
        };
        body.hit_sound_time = body.hit_sound_time.wrapping_add(ms);
        let frame = frame_key(arena, reference)?;
        let sound = arena
            .sound_key(frame)
            .map_err(|e| format!("impact sound: {e:?}"))?;
        let binding = SoundBinding::new(arena, sound)?;
        let audio = audio_owner(arena)?;
        let playing = || {
            audio
                .sound_is_playing(&binding.id, PlaybackQuery::Logical)
                .map_err(audio_error)
        };
        let busy = playing()?;
        let low = mul(body.weight, 0.4);
        let high = mul(body.weight, 5.6);
        if (busy && body.hit_sound_time <= 150) || body.hit_impulse <= low {
            return Ok(());
        }
        let material = *body
            .contact_materials
            .get(usize::from(body.hit_index))
            .ok_or("C_PhThing hit index out of bounds")?;
        if material == 0
            || usize::from(material) >= definitions.count(DefinitionKind::Materials)
            || (body.hit_sound_restart == 0 && playing()?)
        {
            return Ok(());
        }
        binding.set_on(arena, &audio, false, false)?;
        let table_id = definitions
            .material_hit_sound(material, body.hit_sound)
            .ok_or("C_PhThing material sound table unavailable")?;
        let mut backend = SessionSoundTableBackend {
            sound,
            arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: random.clone(),
        };
        if self
            .sound_table
            .construct_sound(table_id, &mut backend)
            .map_err(|e| format!("C_PhThing ConstructSound: {e:?}"))?
        {
            binding.set_on(arena, &audio, true, false)?;
            let volume = if body.hit_impulse > high {
                1.0
            } else {
                let fraction = div(sub(body.hit_impulse, low), sub(high, low));
                add(mul(fraction, 0.8), 0.19)
            };
            audio
                .set_sound_volume(&binding.id, volume)
                .map_err(audio_error)?;
            arena
                .set_frame_position(frame, body.hit_point)
                .map_err(|e| format!("C_PhThing sound SetPos: {e:?}"))?;
            binding.sync(arena, &audio)?;
        }
        body.hit_sound_time = 0;
        Ok(())
    }
}
