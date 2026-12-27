//! Borrow the same animation cache and model backend as PersonAnim and
//! PERSON_PLAYANIM for the duration of a recording callback.
#![forbid(unsafe_code)]

use super::actors_game_init::SessionSetAnimBackend;
use super::mission_script_tick::presentation::ScriptPresentationState;
use crate::actor_world::BaseActorState;
use crate::animation_blending::{
    self, AnimationTracks, SetAnimBackend, SetAnimParams, I3DANIMOP_LOOP, I3DANIMOP_ONCE,
};
use crate::animation_catalog::OriginalAnimationIndex;
use crate::animation_set_store::AnimationSetKey;
use crate::driver_scene::DriverSceneOwner;
use crate::game_definition_tables::GameDefinitionTables;
use crate::game_housekeeping::{rnd_mod, GameInlineState, SoundArena};
use crate::host_message_pump::HostMessagePump;
use crate::human_actor::HumanState;
use crate::indexed_sound_manager::SoundTable;
use crate::mission_options::MissionOptions;
use crate::mission_resources::{CpuMissionCacheMemory, MissionCaches};
use crate::model_loading::{ModelArena, ModelKey};
use crate::scene_ownership::SceneKey;
use crate::scene_resources::SceneResources;
use crate::script_scheduler::ActorReferenceId;
use lhr_assets::Installation;

#[path = "notify.rs"]
mod notify;
pub(super) use notify::NoteTick;

pub(crate) struct RecordedMotionOwners<'a> {
    pub(super) game: &'a mut GameInlineState,
    pub(super) index: &'a OriginalAnimationIndex,
    pub(super) caches: &'a mut MissionCaches,
    pub(super) cache_memory: &'a mut CpuMissionCacheMemory,
    pub(super) tracks: &'a mut AnimationTracks,
    pub(super) options: &'a MissionOptions,
    pub(super) definitions: &'a GameDefinitionTables,
    pub(super) sound_arena: &'a mut SoundArena,
    pub(super) sound_table: &'a mut SoundTable,
    pub(super) presentation: &'a mut ScriptPresentationState,
}

pub(crate) struct RecordedActor<'a> {
    pub model: ModelKey,
    pub owner: ActorReferenceId,
    pub base: &'a BaseActorState,
    pub scene: Option<SceneKey>,
    pub driver: &'a mut DriverSceneOwner,
    pub resources: &'a SceneResources,
}

pub(super) struct NoteOwners<'a> {
    pub(super) actor: RecordedActor<'a>,
    pub(super) game: &'a mut GameInlineState,
    pub(super) options: &'a MissionOptions,
    pub(super) definitions: &'a GameDefinitionTables,
    pub(super) sound_arena: &'a mut SoundArena,
    pub(super) sound_table: &'a mut SoundTable,
    pub(super) presentation: &'a mut ScriptPresentationState,
}

pub(crate) struct RecordedPlayer<'a> {
    backend: SessionSetAnimBackend<'a>,
    notes: NoteOwners<'a>,
    index: &'a OriginalAnimationIndex,
    tracks: &'a mut AnimationTracks,
}

impl RecordedMotionOwners<'_> {
    pub(crate) fn player<'a>(
        &'a mut self,
        actor: RecordedActor<'a>,
        slots: &'a mut [Option<AnimationSetKey>; 2],
        arena: &'a mut ModelArena,
        installation: &'a Installation,
        loading_anim: &'a mut bool,
        pump: &'a mut HostMessagePump,
    ) -> RecordedPlayer<'a> {
        RecordedPlayer {
            backend: SessionSetAnimBackend {
                model: actor.model,
                script_slots: Some(slots),
                arena,
                caches: self.caches,
                cache_memory: self.cache_memory,
                installation,
                ls3df_loading_anim: loading_anim,
                host_message_pump: pump,
            },
            notes: NoteOwners {
                actor,
                game: self.game,
                options: self.options,
                definitions: self.definitions,
                sound_arena: self.sound_arena,
                sound_table: self.sound_table,
                presentation: self.presentation,
            },
            index: self.index,
            tracks: self.tracks,
        }
    }
}

impl RecordedPlayer<'_> {
    pub(crate) fn arena(&mut self) -> &mut ModelArena {
        self.backend.arena
    }

    pub(crate) fn tick(&mut self, human: &mut HumanState, dt: i32) -> Result<(), String> {
        let (machine, fields) = human.animation_note_parts();
        self.notes.tick(&mut self.backend, machine, fields, dt)
    }

    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:184-212. The recorder's
    /// already opened set is bound directly, with per-slot playback options.
    pub(crate) fn set_animation(
        &mut self,
        set: AnimationSetKey,
        slot: u32,
        weight: f32,
        looping: bool,
    ) -> Result<(), String> {
        let mode = if looping {
            I3DANIMOP_LOOP
        } else {
            I3DANIMOP_ONCE
        };
        self.backend
            .model_set_animation(set, slot, weight, mode as i32)
    }

    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:177-182,2940-2998,3047-3055
    /// and game/actors/C_animations.cpp:329-393. A repeated catalog key
    /// keeps its phase. An unresolved new key must not reuse a previous
    /// slot's length or count its existing set as a successful acquisition.
    pub(crate) fn person_anim(
        &mut self,
        human: &mut HumanState,
        start: f32,
        stance: bool,
        once: bool,
        reset: bool,
    ) -> Result<(), String> {
        if reset {
            let machine = human
                .animation_machine
                .playback_mut()
                .ok_or("PersonAnim: missing animation machine for Reset")?;
            animation_blending::reset_machine(machine);
        }
        let mut random = self.notes.game.random_source();
        let Some((start, breath)) = human.begin_recorded_person_motion(start, stance, |n| {
            rnd_mod(random.next_raw().expect("game owner is borrowed"), n as i32) as u32
        }) else {
            return Ok(());
        };
        let motion = human.anim_id();
        let name = human
            .person_anim_name(motion, |id| {
                let (_, name) = self.index.anim_name(id as u32)?;
                std::str::from_utf8(name).ok().map(str::to_owned)
            })
            .ok_or_else(|| format!("PersonAnim: missing catalog clip {motion:#x}"))?
            .into_owned();
        let (scale, id) = human.person_motion_scale();
        let (machine, fields) = human.animation_note_parts();
        let machine =
            machine.ok_or_else(|| format!("PersonAnim {name}: missing animation machine"))?;
        let installation = self.backend.installation;
        animation_blending::set_anim_with_tick(
            machine,
            name.as_bytes(),
            SetAnimParams {
                stop_blended: false,
                equal_time: false,
                once,
                speed: 4.0,
                start,
                use_track: true,
                load_track: false,
                scale,
                keep_track: true,
                id,
            },
            self.tracks,
            &mut |path| {
                installation
                    .read_optional_original_path(path)
                    .map_err(|error| format!("{path}: {error:?}"))
            },
            &mut self.backend,
            |backend, machine| self.notes.tick(backend, Some(machine), fields, 0),
        )
        .map_err(|error| format!("PersonAnim {name}: {error:?}"))?;
        let slot = machine.anim_index;
        if self
            .backend
            .script_slots
            .as_deref()
            .and_then(|slots| slots.get(slot as usize))
            .copied()
            .flatten()
            .is_none()
        {
            return Err(format!(
                "PersonAnim: failed to bind catalog clip {motion:#x} '{name}'"
            ));
        }
        if breath {
            let length = self
                .backend
                .model_animation_set_end_time(slot)?
                .ok_or_else(|| format!("PersonAnim {name}: no bound animation"))?;
            human.runtime.breath_time = if length > 280 { length - 280 } else { length };
        }
        Ok(())
    }
}
