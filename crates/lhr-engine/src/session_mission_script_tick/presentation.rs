//! Synchronous script effects shared by session globals and live actor programs.
//! The program owners borrow disjoint session fields. The mission context
//! supplies the current Scene selection, arena and actor world at dispatch.
#![forbid(unsafe_code)]

use crate::driver_scene::DriverSceneOwner;
use crate::frame_transform::FrameKey;
use crate::game_camera_runtime::GameCameraRuntime;
use crate::game_housekeeping::{CutsceneParticlesBackend, GameInlineState};
use crate::indicators::IndicatorsState;
use crate::mission_load_session::MissionLoadSession;
use crate::mission_resources::{CpuMissionCacheMemory, MissionCaches};
use crate::model_loading::ModelArena;
use crate::original_program::{
    ExtendedParameter, RuntimeView, ScriptPresentationCommand, ScriptPresentationWorld,
};
use crate::scene_ownership::SceneKey;
use crate::scene_resources::SceneResources;
use crate::script_scheduler::FrameReferenceId;

#[path = "presentation/animation.rs"]
mod animation;
#[path = "presentation/camera.rs"]
mod camera;
#[path = "presentation/lights.rs"]
mod lights;
#[path = "presentation/model.rs"]
mod model;
#[path = "presentation/recording.rs"]
mod recording;
#[path = "presentation/sound.rs"]
mod sound;

pub(in crate::mission_load_session) use lights::use_light_cache;
pub(super) use model::remove_model;
pub(in crate::mission_load_session) use recording::destroy_film_streams;
pub(crate) use sound::get_volume as sound_get_volume;

#[derive(Default)]
pub(in crate::mission_load_session) struct ScriptPresentationState {
    sounds: sound::SpatialSounds,
    animations: Vec<animation::AnimationBinding>,
    recording_hud_pushed: bool,
}

pub(in crate::mission_load_session) struct PresentationOwners<'a> {
    pub(in crate::mission_load_session) anim_index:
        &'a crate::animation_catalog::OriginalAnimationIndex,
    pub(in crate::mission_load_session) animation_models:
        Option<&'a mut Vec<crate::mission_scene_loading::AnimatedSceneModel>>,
    pub(in crate::mission_load_session) player: &'a mut crate::player_actor::PlayerStatics,
    pub(in crate::mission_load_session) state: &'a mut ScriptPresentationState,
    pub(in crate::mission_load_session) driver: &'a mut DriverSceneOwner,
    pub(in crate::mission_load_session) effects: &'a mut crate::session_effects::SessionEffects,
    pub(in crate::mission_load_session) resources: &'a SceneResources,
    pub(in crate::mission_load_session) caches: &'a mut MissionCaches,
    pub(in crate::mission_load_session) cache_memory: &'a mut CpuMissionCacheMemory,
    pub(in crate::mission_load_session) installation: &'a lhr_assets::Installation,
    pub(in crate::mission_load_session) sound_table:
        &'a mut crate::indexed_sound_manager::SoundTable,
    pub(in crate::mission_load_session) sound_arena: &'a mut crate::game_housekeeping::SoundArena,
    pub(in crate::mission_load_session) tracks: &'a mut crate::animation_blending::AnimationTracks,
    pub(in crate::mission_load_session) loading_anim: &'a mut bool,
    pub(in crate::mission_load_session) pump: &'a mut crate::host_message_pump::HostMessagePump,
}

// A method taking &mut MissionLoadSession would exclude the world and other
// owners held for the same dispatch. Keep the split identical at all call sites.
macro_rules! borrow_presentation {
    ($session:ident) => {
        $crate::mission_load_session::mission_script_tick::presentation::PresentationOwners {
            anim_index: &$session.anim_index,
            animation_models: None,
            player: &mut $session.player_statics,
            state: &mut $session.script_presentation,
            driver: &mut $session.driver,
            effects: &mut $session.effects,
            resources: &$session.resources,
            caches: &mut $session.caches,
            cache_memory: &mut $session.cache_memory,
            installation: &$session.installation,
            sound_table: &mut $session.sound_table,
            sound_arena: &mut $session.sound_arena,
            tracks: &mut $session.animation_tracks,
            loading_anim: &mut $session.ls3df_loading_anim,
            pump: &mut $session.host_message_pump,
        }
    };
}
pub(in crate::mission_load_session) use borrow_presentation;

fn frame_key(arena: &ModelArena, reference: FrameReferenceId) -> Result<FrameKey, String> {
    let key = FrameKey(reference.identity());
    if arena.lookup_reference(key) != reference {
        return Err("script presentation: foreign frame reference".into());
    }
    arena
        .frame(key)
        .map_err(|error| format!("script presentation frame: {error:?}"))?;
    Ok(key)
}

fn scene_key(arena: &ModelArena, reference: FrameReferenceId) -> Result<SceneKey, String> {
    MissionLoadSession::resolve_scene_reference(arena, &Some(reference))
        .map_err(|error| format!("script presentation scene: {error:?}"))?
        .ok_or_else(|| "script presentation: no scene".into())
}

impl ModelArena {
    pub(in crate::mission_load_session) fn presentation_world_position(
        &mut self,
        frame: FrameKey,
    ) -> Result<[f32; 3], crate::model_loading::ModelError> {
        self.frame(frame)?;
        let world = self.graph.presentation_world_matrix(frame)?;
        Ok(world.elements[12..15].try_into().unwrap())
    }
}

fn store_result(
    fields: RuntimeView<'_>,
    register: i32,
    value: impl Into<f64>,
) -> Result<(), String> {
    if (0..*fields.float_count as i32).contains(&register) {
        let target = fields
            .floats
            .as_deref_mut()
            .and_then(|bank| bank.get_mut(register as usize))
            .ok_or("script presentation: float register storage unavailable")?;
        // Every signed or unsigned 32-bit result is exact in f64. Round
        // once to the float register, keeping the caller's signedness.
        let exact = value.into();
        *target = exact as f32;
        crate::native_precision::record_precision(f64::from(*target) != exact);
    }
    Ok(())
}

impl PresentationOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_effects.cpp:118-207. A failed
    // native Open yields -1. An interrupted cache or resource owner is
    // still a host error. Always drop the temporary model reference.
    fn emit_particle(
        &mut self,
        world: ScriptPresentationWorld<'_>,
        parent: FrameReferenceId,
        index: i32,
    ) -> Result<i32, String> {
        let Some(name) = self.effects.script_particle_model(index) else {
            return Ok(-1);
        };
        frame_key(world.arena, parent)?;
        let scene = scene_key(world.arena, world.scene)?;
        let model = self
            .driver
            .create_model_frame(world.arena, self.resources, scene)
            .map_err(|error| format!("EMITPARTICLE model: {error:?}"))?;
        let result = match self.caches.open_static_model(
            world.arena,
            self.installation,
            model,
            name,
            self.cache_memory,
        ) {
            Ok(status) if status < 0 => Ok(-1),
            Ok(_) => {
                self.effects
                    .create_script_particle(index, parent, model, world.arena, self.driver)
            }
            Err(error) => Err(format!("EMITPARTICLE model cache: {error:?}")),
        };
        let release = world
            .arena
            .release(model.root())
            .map_err(|error| format!("EMITPARTICLE model release: {error:?}"));
        let guid = result?;
        release?;
        Ok(guid)
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3582-3599. Disabling the
    // flag leaves the HUD's previous destination alone, but clears navigation.
    pub(in crate::mission_load_session) fn set_compass(
        &mut self,
        indicators: Option<&mut IndicatorsState>,
        enabled: bool,
        target: Option<FrameReferenceId>,
    ) -> Result<(), String> {
        let hud = indicators.ok_or("SETCOMPASS: mafiaIndicators unavailable")?;
        if enabled {
            hud.set_compass_destination(target.is_some());
            hud.add_flags(crate::indicators::INDF_COMPASS);
        } else {
            hud.remove_flags(crate::indicators::INDF_COMPASS);
        }
        self.player.set_player_navi_point(target);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session) fn execute(
        &mut self,
        world: ScriptPresentationWorld<'_>,
        game: &mut GameInlineState,
        camera: &mut GameCameraRuntime,
        indicators: Option<&mut IndicatorsState>,
        fields: RuntimeView<'_>,
        command: ScriptPresentationCommand,
        recording_playing: impl FnOnce() -> bool,
    ) -> Result<(), String> {
        use ScriptPresentationCommand::*;
        match command {
            LockCamera(frame) => camera::lock(world, game, camera, frame),
            UnlockCamera => {
                camera
                    .unlock(world.arena, false)
                    .map_err(|error| format!("G_Camera::Unlock: {error:?}"))?;
                camera::recompute_lights(world, game)
            }
            SetCameraFov { radians_bits } => camera::set_fov(
                world,
                self.resources,
                indicators,
                f32::from_bits(radians_bits),
            ),
            SetCameraRange {
                near_bits,
                far_bits,
            } => {
                let scene = scene_key(world.arena, world.scene)?;
                let camera = world
                    .arena
                    .scene_active_camera(scene)
                    .map_err(|error| format!("CAMERA_SETRANGE camera: {error:?}"))?
                    .ok_or("CAMERA_SETRANGE: no active camera")?;
                world
                    .arena
                    .camera_set_range(camera, f32::from_bits(near_bits), f32::from_bits(far_bits))
                    .map_err(|error| format!("I3D_camera::SetRange: {error:?}"))
            }
            MissionEndSound => {
                let name = fields.mission_end_sound()?;
                if !name.is_empty() {
                    self.play_mission_end_sound(world, game, name)?;
                }
                Ok(())
            }
            PlaySound { parent } => {
                let Some(ExtendedParameter::PlaySound {
                    name,
                    range,
                    volume,
                    result_reg,
                    fade,
                    ..
                }) = fields.extended()
                else {
                    return Err("PLAYSOUND parameters unavailable".into());
                };
                let request = sound::ScriptSound {
                    kind: crate::runtime_audio::SoundKind::Point,
                    name,
                    range: *range,
                    volume: *volume,
                    fade: *fade,
                };
                let number = self.play_sound(world, game, parent, request)?;
                store_result(fields, *result_reg, number)
            }
            StopSound { number, fade_bits } => {
                self.state
                    .sounds
                    .stop(world.arena, game, number, f32::from_bits(fade_bits))
            }
            PlaySoundEx { frame, table_id } => {
                self.play_sound_ex(world.arena, game, frame, table_id)
            }
            EmitParticle {
                parent,
                effect_index,
                result_reg,
            } => {
                let guid = self.emit_particle(world, parent, effect_index)?;
                if recording_playing() {
                    self.effects.remember_cutscene_particle(guid);
                }
                store_result(fields, result_reg, guid)
            }
            StopParticle(guid) => {
                self.effects.destroy_particle(guid);
                Ok(())
            }
            SetSoundVolume(frame) => sound::set_volume(world.arena, frame, fields),
            ModelPlayAnim(frame) => {
                let Some(ExtendedParameter::ModelPlayAnim { name, name_len, .. }) =
                    fields.extended()
                else {
                    return Err("MODEL_PLAYANIM parameters unavailable".into());
                };
                let name = name
                    .get(..usize::from(*name_len))
                    .ok_or("invalid MODEL_PLAYANIM name")?;
                self.play_model(world.arena, frame, name)
            }
            SoundFade(fade) => {
                self.state
                    .sounds
                    .fade_volume(world.arena, fade, *fields.command_time)
            }
            EnemyChangeAnim(actor) => {
                animation::change_anim(world.actors, actor, fields.extended())
            }
            HumanChangeAnim(actor) => {
                animation::human_change_anim(world.actors, actor, fields.extended())
            }
            PersonPlayAnim(actor) => self.play_anim(
                world,
                game,
                indicators,
                actor,
                fields,
                animation::Playback::Person,
            ),
            EntityPlayAnim(actor) => self.play_anim(
                world,
                game,
                indicators,
                actor,
                fields,
                animation::Playback::Entity,
            ),
            PersonStopAnim(actor) => self.stop_anim(world, actor),
        }
    }
}

impl MissionLoadSession {
    /// Called once inside the host script tick's PC24 scope. It shares the
    /// existing game counters and mixer clock across every program.
    pub(in crate::mission_load_session) fn tick_script_presentation(
        &mut self,
        dt_ms: u32,
    ) -> Result<(), String> {
        self.repair_script_camera_rotation()?;
        // Spatial sources follow the actor's current animated transform.
        self.tick_script_animations(dt_ms)?;
        self.effects
            .tick_script_particles(&mut self.arena, &self.game_inline, dt_ms)?;
        self.script_presentation
            .sounds
            .tick(&mut self.arena, &mut self.game_inline, dt_ms)
    }

    pub(in crate::mission_load_session) fn release_script_presentation(
        &mut self,
    ) -> Result<(), String> {
        if crate::native_precision::current_precision().is_none() {
            return crate::native_precision::Pc24PrecisionState::run_owner(
                self,
                |session| &mut session.precision,
                Self::release_script_presentation_inner,
            );
        }
        self.release_script_presentation_inner()
    }

    fn release_script_presentation_inner(&mut self) -> Result<(), String> {
        self.effects.release_script_particles();
        self.script_presentation
            .restore_recording_hud(self.indicators.as_mut());
        self.script_presentation.sounds.clear(&mut self.arena)?;
        self.release_script_animations()?;
        self.camera_runtime
            .game_done(&mut self.arena)
            .map_err(|error| format!("G_Camera::GameDone: {error:?}"))?;
        let _ = self.game_inline.take_camera_rotation();
        Ok(())
    }
}
