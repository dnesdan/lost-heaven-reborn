//! Session wiring for `C_game::Init` tail steps 26–29 (`TrackResources`,
//! `RmorfAndDriverRestore`, `PlayerHud`, `BuffersAndPrograms`) and zero-leak
//! host teardown (`release_init_tail_part2_host`).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/mission/game.cpp:637-980`, `1448-1592`, and `game/mission/C_rmorf.cpp`).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use super::{MissionLoadPhase, MissionLoadSession};
use crate::actor_world::{debustize_frame, no_shadow_frame};
use crate::cheat_detector::TimeTransparentHost;
use crate::driver_scene::DriverSceneOwner;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_sound::SoundKey;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_housekeeping::GameRandomSource;
use crate::game_loadsave_lifecycle::LoadSaveProgress;
use crate::game_track_resources::{
    TrackFrameHandle, TrackLightHandle, TrackResourcesHost, TrackResourcesOwner, TrackSoundHandle,
    TrackTextureHandle, TrackTextureSpec,
};
use crate::host_scene_adapters::InstallationImages;
use crate::human_actor::HUMAN_PROPERTY_ENERGY;
use crate::indexed_sound_manager::{SessionSoundConstructBackend, SoundTable};
use crate::indicators::INDF_PLAYER;
use crate::itexture::{CreateDeviceCaps, TextureError, TextureFactoryError};
use crate::load_scene_callback::LoadingScreenFrame;
use crate::menu_draw_resources::MenuDrawResources;
use crate::menu_shared_resources::MenuSharedResources;
use crate::mission_resources::{CpuMissionCacheMemory, MissionCaches};
use crate::model_loading::ModelArena;
use crate::rmorf::{RmorfVisualBackend, RmorfVisualHandle};
use crate::scene_ownership::SceneKey;
use crate::scene_resources::SceneResources;
use crate::script_scheduler::FrameReferenceId;

const ENUMF_ALL: u32 = 0xffff;
// Game.exe REA ev_30921810c9, RVAs 0x1a36fc-0x1a36fe. SetSkipFrames
// stores the argument unchanged (mafia-re 2a0d9f5 game/mission/Mission.h:279-282).
const INIT_SKIP_FRAMES: i32 = 10;
const UNPRESENTED_INIT_ERROR: &str = "GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation, which the unpresented Init has not";

/// Show one `_show_progress_` checkpoint over borrowed session menu owners.
fn show_progress_parts(
    load_save_progress: &mut LoadSaveProgress,
    menu_draw_resources: &MenuDrawResources,
    menu_shared_resources: &MenuSharedResources,
    fraction: f32,
    present: &mut dyn FnMut(LoadingScreenFrame<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let live = load_save_progress.progress.is_some();
    if !crate::mission_actor_lists::show_progress_gate(live) {
        return Ok(());
    }
    let screen = load_save_progress
        .progress
        .as_mut()
        .ok_or("Init _show_progress_ screen vanished after its gate")?;
    screen
        .set_progress_game_init(fraction)
        .map_err(|error| format!("Init _show_progress_({fraction:?}): {error}"))?;
    present(LoadingScreenFrame::for_init(
        screen,
        menu_draw_resources,
        menu_shared_resources,
    ))
    .map_err(|error| format!("Init _show_progress_({fraction:?}): {error}"))
}

/// Toggle a sound frame's `SetOn` flag and its bound `RuntimeAudio` voice state.
fn set_sound_frame_on(arena: &mut ModelArena, key: FrameKey, on: bool) {
    let _ = arena.set_frame_on(key, u32::from(on));
    let Ok(sound_key) = arena.sound_key(key) else {
        return;
    };
    let Ok(audio_backend) = arena.host_sound_backend() else {
        return;
    };
    let audio = audio_backend.audio.clone();
    if let Ok(audio_id) = arena.sound(sound_key).map(|s| s.audio_id().clone()) {
        let _ = audio.set_sound_enabled(&audio_id, on);
    }
}

/// Release one `TrackTextureHandle` from the session's canonical CPU texture
/// factory, looking up its live `TextureKey` by slot.
fn release_track_texture(
    menu_draw_resources: &mut MenuDrawResources,
    texture: TrackTextureHandle,
) -> Result<(), String> {
    let (textures, storage) = menu_draw_resources
        .cpu_texture_context_mut()
        .ok_or("track texture CPU factory unavailable")?;
    let key = textures
        .cached()
        .iter()
        .chain(textures.uncached().iter())
        .copied()
        .find(|candidate| candidate.slot() == texture.0)
        .ok_or_else(|| format!("track texture slot {} not found for Release", texture.0))?;
    textures
        .release_texture(key, storage)
        .map(|_| ())
        .map_err(|error| format!("track texture slot {} Release: {error:?}", texture.0))
}

/// Sound-table backend connecting `C_sound_table::ConstructSound` for
/// `TrackResources` delayed sounds (`SOUND_SHOT_WHIZZ`) to the session's live
/// sound cache, `ModelArena`, `RuntimeAudio`, and CRT random stream.
struct TrackSoundTableBackend<'a> {
    sound: SoundKey,
    arena: &'a mut ModelArena,
    caches: &'a mut MissionCaches,
    cache_memory: &'a mut CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    random: GameRandomSource,
}

impl TrackSoundTableBackend<'_> {
    fn audio_and_id(
        &self,
    ) -> Result<
        (
            crate::runtime_audio::RuntimeAudio,
            crate::runtime_audio::SoundId,
        ),
        String,
    > {
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| format!("track sound host backend: {error:?}"))?
            .audio
            .clone();
        let id = self
            .arena
            .sound(self.sound)
            .map_err(|error| format!("track sound frame: {error:?}"))?
            .audio_id()
            .clone();
        Ok((audio, id))
    }
}

impl SessionSoundConstructBackend for TrackSoundTableBackend<'_> {
    type Error = String;

    fn rnd(&mut self, limit: u32) -> Result<u32, String> {
        if limit < 1 {
            return Ok(0);
        }
        let raw = self
            .random
            .next_raw()
            .ok_or_else(|| "the game's CRT random stream is gone".to_string())?;
        Ok(raw % limit)
    }

    fn open_sound(&mut self, name: &[u8]) -> Result<bool, String> {
        if name.is_empty() {
            return Ok(false);
        }
        let hr = self
            .caches
            .open_static_sound(
                self.arena,
                self.installation,
                self.sound,
                name,
                self.cache_memory,
            )
            .map_err(|error| {
                format!(
                    "track sound_cache.Open({}): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })?;
        Ok(hr == 0)
    }

    fn set_sound_type(&mut self, sound_type: u32) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_kind_from_record(&id, sound_type)
            .map_err(|error| format!("track I3D_sound::SetSoundType({sound_type}): {error}"))
    }

    fn set_range(&mut self, range: [f32; 4]) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_range(&id, range)
            .map_err(|error| format!("track I3D_sound::SetRange: {error}"))
    }

    fn set_cone(&mut self, cone: [f32; 2]) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_cone(&id, cone)
            .map_err(|error| format!("track I3D_sound::SetCone: {error}"))
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_volume(&id, volume)
            .map_err(|error| format!("track I3D_sound::SetVolume: {error}"))
    }

    fn set_out_volume(&mut self, out_volume: f32) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_outside_volume(&id, out_volume)
            .map_err(|error| format!("track I3D_sound::SetOutVol: {error}"))
    }
}

/// Live [`TrackResourcesHost`] implementation for `InitStep::TrackResources`
/// over the session's actual driver, arena, caches, textures, and sound table.
struct SessionTrackLoadHost<'a> {
    driver: &'a mut DriverSceneOwner,
    arena: &'a mut ModelArena,
    resources: &'a SceneResources,
    scene: Option<SceneKey>,
    caches: &'a mut MissionCaches,
    cache_memory: &'a mut CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    sound_table: &'a mut SoundTable,
    random: GameRandomSource,
    menu_draw_resources: &'a mut MenuDrawResources,
    menu_shared_resources: &'a MenuSharedResources,
    load_save_progress: &'a mut LoadSaveProgress,
    present: &'a mut dyn FnMut(LoadingScreenFrame<'_>) -> Result<(), String>,
    deferred_error: Option<String>,
    predicted_models: BTreeMap<String, bool>,
}

impl SessionTrackLoadHost<'_> {
    fn record_error(&mut self, error: String) {
        if self.deferred_error.is_none() {
            self.deferred_error = Some(error);
        }
    }
}

impl TrackResourcesHost for SessionTrackLoadHost<'_> {
    type Error = String;

    fn show_progress(&mut self, progress: f32) -> Result<(), Self::Error> {
        show_progress_parts(
            self.load_save_progress,
            self.menu_draw_resources,
            self.menu_shared_resources,
            progress,
            self.present,
        )
    }

    fn create_texture(
        &mut self,
        spec: TrackTextureSpec,
    ) -> Result<Option<TrackTextureHandle>, Self::Error> {
        let (textures, storage) = self
            .menu_draw_resources
            .cpu_texture_context_mut()
            .ok_or("track texture CPU factory unavailable")?;
        let mut images = InstallationImages(self.installation);
        let result = textures.create_texture_full(
            Some(spec.diffuse.as_bytes()),
            None,
            spec.alpha.map(str::as_bytes),
            spec.flags,
            0,
            0,
            0,
            &CreateDeviceCaps::CPU,
            &mut images,
            storage,
        );
        let result = match result {
            Err(TextureFactoryError::State(TextureError::HostAllocation))
                if spec.alpha.is_some() =>
            {
                textures.create_texture_full(
                    Some(spec.diffuse.as_bytes()),
                    None,
                    None,
                    spec.flags,
                    0,
                    0,
                    0,
                    &CreateDeviceCaps::CPU,
                    &mut images,
                    storage,
                )
            }
            other => other,
        };
        match result {
            Ok((key, _)) => Ok(Some(TrackTextureHandle(key.slot()))),
            Err(error)
                if error.is_native_creation_failure()
                    || matches!(
                        error,
                        TextureFactoryError::State(TextureError::HostAllocation)
                    ) =>
            {
                Ok(None)
            }
            Err(error) => Err(format!("track CreateITexture({}): {error:?}", spec.diffuse)),
        }
    }

    fn release_texture(&mut self, texture: TrackTextureHandle) {
        if let Err(error) = release_track_texture(self.menu_draw_resources, texture) {
            self.record_error(error);
        }
    }

    fn create_projector(
        &mut self,
        mode: u32,
        orthogonal: bool,
        on: bool,
    ) -> Result<Option<TrackFrameHandle>, Self::Error> {
        let key = self
            .arena
            .create_projector()
            .map_err(|error| format!("track CreateVisual(PROJECTOR): {error:?}"))?;
        let setup = (|| -> Result<(), String> {
            self.arena
                .set_frame_on(key, u32::from(on))
                .map_err(|error| format!("track projector SetOn({on}): {error:?}"))?;
            self.arena
                .set_projector_mode(key, mode)
                .map_err(|error| format!("track projector SetMode({mode}): {error:?}"))?;
            self.arena
                .set_projector_orthogonal(key, u8::from(orthogonal))
                .map_err(|error| {
                    format!("track projector SetOrthogonal({orthogonal}): {error:?}")
                })?;
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = self.arena.release(key);
            return Err(error);
        }
        Ok(Some(TrackFrameHandle(key.0)))
    }

    fn erase_projector_collision(&mut self, _projector_index: usize) {}

    fn open_model(&mut self, filename: &str) -> Result<Option<TrackFrameHandle>, Self::Error> {
        let scene = self
            .scene
            .ok_or("no mission Scene for TrackResources model open")?;
        let key_name = filename.to_ascii_lowercase();
        let ok_to_open = if let Some(&cached) = self.predicted_models.get(&key_name) {
            cached
        } else {
            let valid = self
                .caches
                .predict_model_open(
                    self.arena,
                    self.installation,
                    filename.as_bytes(),
                    |_, _| Ok(()),
                )
                .is_ok();
            self.predicted_models.insert(key_name, valid);
            valid
        };
        if !ok_to_open {
            return Ok(None);
        }
        let model = self
            .driver
            .create_model_frame(self.arena, self.resources, scene)
            .map_err(|error| format!("track CreateFrame(FRAME_MODEL) {filename}: {error:?}"))?;
        let open_result = self.caches.open_static_model(
            self.arena,
            self.installation,
            model,
            filename.as_bytes(),
            self.cache_memory,
        );
        match open_result {
            Ok(0) => Ok(Some(TrackFrameHandle(model.root().0))),
            Ok(_) => {
                self.arena
                    .release(model.root())
                    .map_err(|error| format!("track model Release({filename}): {error:?}"))?;
                Ok(None)
            }
            Err(error) => {
                let _ = self.arena.release(model.root());
                Err(format!("track model_cache.Open({filename}): {error:?}"))
            }
        }
    }

    fn model_first_visual_child(&self, model: TrackFrameHandle) -> Option<TrackFrameHandle> {
        let child = self.arena.child_at(FrameKey(model.0), 0).ok()??;
        let kind = self.arena.state(child).ok()?.kind;
        if matches!(
            kind,
            FrameKind::Mesh | FrameKind::Singlemesh | FrameKind::Projector
        ) {
            Some(TrackFrameHandle(child.0))
        } else {
            None
        }
    }

    fn find_child_frame(
        &self,
        model: TrackFrameHandle,
        child_name: &str,
    ) -> Option<TrackFrameHandle> {
        find_child_frame(
            self.arena,
            FrameKey(model.0),
            Some(child_name.as_bytes()),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .ok()
        .flatten()
        .map(|child| TrackFrameHandle(child.0))
    }

    fn create_visual_object_duplicate(
        &mut self,
        source: TrackFrameHandle,
    ) -> Result<Option<TrackFrameHandle>, Self::Error> {
        let obj = self
            .arena
            .create_visual_object()
            .map_err(|error| format!("track CreateVisual(OBJECT): {error:?}"))?;
        let src = FrameKey(source.0);
        let setup = (|| -> Result<(), String> {
            self.arena
                .duplicate_frame(obj, src)
                .map_err(|error| format!("track object Duplicate: {error:?}"))?;
            self.arena
                .copy_live_duplicate_derived(obj, src)
                .map_err(|error| format!("track object Duplicate derived: {error:?}"))?;
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = self.arena.release(obj);
            return Err(error);
        }
        Ok(Some(TrackFrameHandle(obj.0)))
    }

    fn create_visual_object(&mut self) -> Result<Option<TrackFrameHandle>, Self::Error> {
        let obj = self
            .arena
            .create_visual_object()
            .map_err(|error| format!("track CreateVisual(OBJECT): {error:?}"))?;
        Ok(Some(TrackFrameHandle(obj.0)))
    }

    fn set_frame_name(&mut self, frame: TrackFrameHandle, name: &str) {
        if let Err(error) = self
            .arena
            .set_frame_name(FrameKey(frame.0), Some(name.as_bytes()))
        {
            self.record_error(format!("track SetName({name}): {error:?}"));
        }
    }

    fn set_frame_on(&mut self, frame: TrackFrameHandle, on: bool) {
        if let Err(error) = self.arena.set_frame_on(FrameKey(frame.0), u32::from(on)) {
            self.record_error(format!("track SetOn({on}): {error:?}"));
        }
    }

    fn unlink_frame(&mut self, frame: TrackFrameHandle) {
        let key = FrameKey(frame.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            if let Err(error) = self.arena.link_frame(key, None, 0) {
                self.record_error(format!("track LinkTo(NULL): {error:?}"));
            }
        }
    }

    fn debustize_and_no_shadow(&mut self, frame: TrackFrameHandle) {
        let key = FrameKey(frame.0);
        if let Err(error) = debustize_frame(self.arena, Some(key)) {
            self.record_error(format!("track DebustizeFrame: {error}"));
            return;
        }
        if let Err(error) = no_shadow_frame(self.arena, Some(key)) {
            self.record_error(format!("track NoShadowFrame: {error}"));
        }
    }

    fn release_frame(&mut self, frame: TrackFrameHandle) {
        let key = FrameKey(frame.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
        if let Err(error) = self.arena.release(key) {
            self.record_error(format!("track frame Release({key:?}): {error:?}"));
        }
    }

    fn create_sound(&mut self) -> Result<Option<TrackSoundHandle>, Self::Error> {
        if self.driver.host_sound_backend().is_none() {
            return Ok(None);
        }
        let scene = self
            .scene
            .ok_or("no mission Scene for TrackResources sound")?;
        match self
            .driver
            .create_sound_frame(self.arena, self.resources, scene)
        {
            Ok(sound) => Ok(Some(TrackSoundHandle(sound.frame().0))),
            Err(failure) => {
                if let Some(frame) = failure.frame {
                    let _ = self.arena.release(frame.frame());
                }
                Err(format!(
                    "track CreateFrame(FRAME_SOUND): {:?}",
                    failure.error
                ))
            }
        }
    }

    fn construct_sound(&mut self, sound: TrackSoundHandle, sound_id: u32, looping: bool, on: bool) {
        let key = FrameKey(sound.0);
        let Ok(sound_key) = self.arena.sound_key(key) else {
            return;
        };
        let mut backend = TrackSoundTableBackend {
            sound: sound_key,
            arena: self.arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: self.random.clone(),
        };
        // Native `ConstructSound` tolerates missing sound rows / WAV files without failing Init.
        let _ = self.sound_table.construct_sound(sound_id, &mut backend);
        if let Ok(audio_backend) = self.arena.host_sound_backend() {
            if let Ok(audio_id) = self.arena.sound(sound_key).map(|s| s.audio_id().clone()) {
                let audio = audio_backend.audio.clone();
                let _ = audio.set_sound_looping(&audio_id, looping);
            }
        }
        self.set_sound_on(sound, on);
    }

    fn set_sound_on(&mut self, sound: TrackSoundHandle, on: bool) {
        set_sound_frame_on(self.arena, FrameKey(sound.0), on);
    }

    fn release_sound(&mut self, sound: TrackSoundHandle) {
        let key = FrameKey(sound.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
        if let Err(error) = self.arena.release(key) {
            self.record_error(format!("track sound Release({key:?}): {error:?}"));
        }
    }

    fn create_shoot_light(
        &mut self,
        light_type: u32,
        diffuse: [f32; 3],
        diffuse_power: f32,
        mode: u32,
        on: bool,
    ) -> Result<Option<TrackLightHandle>, Self::Error> {
        let scene = self
            .scene
            .ok_or("no mission Scene for TrackResources shoot light")?;
        let light = self
            .driver
            .create_light_frame(self.arena, self.resources, scene)
            .map_err(|error| format!("track CreateFrame(FRAME_LIGHT): {error:?}"))?;
        let setup = (|| -> Result<(), String> {
            self.arena
                .graph
                .set_light_type(light, light_type)
                .map_err(|error| format!("track light SetLightType({light_type}): {error:?}"))?;
            self.arena
                .graph
                .set_light_diffuse(light, diffuse)
                .map_err(|error| format!("track light SetDiffuse: {error:?}"))?;
            self.arena
                .graph
                .set_light_diffuse_power(light, diffuse_power)
                .map_err(|error| {
                    format!("track light SetDiffusePower({diffuse_power}): {error:?}")
                })?;
            self.arena
                .graph
                .set_light_mode(light, mode)
                .map_err(|error| format!("track light SetMode({mode}): {error:?}"))?;
            self.arena
                .set_light_on(light, on)
                .map_err(|error| format!("track light SetOn({on}): {error:?}"))?;
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = self.arena.release(light);
            return Err(error);
        }
        Ok(Some(TrackLightHandle(light.0)))
    }

    fn unlink_and_turn_off_light(&mut self, light: TrackLightHandle) {
        let key = FrameKey(light.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
        let _ = self.arena.set_light_on(key, false);
    }

    fn release_light(&mut self, light: TrackLightHandle) {
        self.unlink_and_turn_off_light(light);
        let key = FrameKey(light.0);
        if let Err(error) = self.arena.release(key) {
            self.record_error(format!("track light Release({key:?}): {error:?}"));
        }
    }
}

/// Live [`TrackResourcesHost`] implementation for `done_intern_release` with
/// per-handle release tracking so an error restores every unreleased handle
/// cleanly and never drops or double-frees any resource on retry.
struct SessionTrackReleaseHost<'a> {
    arena: &'a mut ModelArena,
    menu_draw_resources: &'a mut MenuDrawResources,
    first_error: Option<String>,
    released_textures: BTreeMap<TrackTextureHandle, usize>,
    released_frames: BTreeMap<TrackFrameHandle, usize>,
    released_sounds: BTreeMap<TrackSoundHandle, usize>,
    released_lights: BTreeMap<TrackLightHandle, usize>,
}

impl<'a> SessionTrackReleaseHost<'a> {
    fn new(arena: &'a mut ModelArena, menu_draw_resources: &'a mut MenuDrawResources) -> Self {
        Self {
            arena,
            menu_draw_resources,
            first_error: None,
            released_textures: BTreeMap::new(),
            released_frames: BTreeMap::new(),
            released_sounds: BTreeMap::new(),
            released_lights: BTreeMap::new(),
        }
    }
}

impl TrackResourcesHost for SessionTrackReleaseHost<'_> {
    type Error = String;

    fn show_progress(&mut self, _progress: f32) -> Result<(), Self::Error> {
        Ok(())
    }

    fn create_texture(
        &mut self,
        _spec: TrackTextureSpec,
    ) -> Result<Option<TrackTextureHandle>, Self::Error> {
        Ok(None)
    }

    fn release_texture(&mut self, texture: TrackTextureHandle) {
        if self.first_error.is_some() {
            return;
        }
        match release_track_texture(self.menu_draw_resources, texture) {
            Ok(()) => {
                *self.released_textures.entry(texture).or_insert(0) += 1;
            }
            Err(error) => {
                self.first_error = Some(error);
            }
        }
    }

    fn create_projector(
        &mut self,
        _mode: u32,
        _orthogonal: bool,
        _on: bool,
    ) -> Result<Option<TrackFrameHandle>, Self::Error> {
        Ok(None)
    }

    fn erase_projector_collision(&mut self, _projector_index: usize) {}

    fn open_model(&mut self, _filename: &str) -> Result<Option<TrackFrameHandle>, Self::Error> {
        Ok(None)
    }

    fn model_first_visual_child(&self, _model: TrackFrameHandle) -> Option<TrackFrameHandle> {
        None
    }

    fn find_child_frame(
        &self,
        _model: TrackFrameHandle,
        _child_name: &str,
    ) -> Option<TrackFrameHandle> {
        None
    }

    fn create_visual_object_duplicate(
        &mut self,
        _source: TrackFrameHandle,
    ) -> Result<Option<TrackFrameHandle>, Self::Error> {
        Ok(None)
    }

    fn create_visual_object(&mut self) -> Result<Option<TrackFrameHandle>, Self::Error> {
        Ok(None)
    }

    fn set_frame_name(&mut self, _frame: TrackFrameHandle, _name: &str) {}

    fn set_frame_on(&mut self, frame: TrackFrameHandle, on: bool) {
        if self.first_error.is_some() {
            return;
        }
        let _ = self.arena.set_frame_on(FrameKey(frame.0), u32::from(on));
    }

    fn unlink_frame(&mut self, frame: TrackFrameHandle) {
        if self.first_error.is_some() {
            return;
        }
        let key = FrameKey(frame.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
    }

    fn debustize_and_no_shadow(&mut self, _frame: TrackFrameHandle) {}

    fn release_frame(&mut self, frame: TrackFrameHandle) {
        if self.first_error.is_some() {
            return;
        }
        let key = FrameKey(frame.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
        match self.arena.release(key) {
            Ok(()) => {
                *self.released_frames.entry(frame).or_insert(0) += 1;
            }
            Err(error) => {
                self.first_error = Some(format!("track frame {key:?} Release: {error:?}"));
            }
        }
    }

    fn create_sound(&mut self) -> Result<Option<TrackSoundHandle>, Self::Error> {
        Ok(None)
    }

    fn construct_sound(
        &mut self,
        _sound: TrackSoundHandle,
        _sound_id: u32,
        _looping: bool,
        _on: bool,
    ) {
    }

    fn set_sound_on(&mut self, sound: TrackSoundHandle, on: bool) {
        if self.first_error.is_some() {
            return;
        }
        set_sound_frame_on(self.arena, FrameKey(sound.0), on);
    }

    fn release_sound(&mut self, sound: TrackSoundHandle) {
        if self.first_error.is_some() {
            return;
        }
        let key = FrameKey(sound.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
        match self.arena.release(key) {
            Ok(()) => {
                *self.released_sounds.entry(sound).or_insert(0) += 1;
            }
            Err(error) => {
                self.first_error = Some(format!("track sound {key:?} Release: {error:?}"));
            }
        }
    }

    fn create_shoot_light(
        &mut self,
        _light_type: u32,
        _diffuse: [f32; 3],
        _diffuse_power: f32,
        _mode: u32,
        _on: bool,
    ) -> Result<Option<TrackLightHandle>, Self::Error> {
        Ok(None)
    }

    fn unlink_and_turn_off_light(&mut self, light: TrackLightHandle) {
        if self.first_error.is_some() {
            return;
        }
        let key = FrameKey(light.0);
        if self
            .arena
            .links(key)
            .is_ok_and(|links| links.parent.is_some())
        {
            let _ = self.arena.link_frame(key, None, 0);
        }
        let _ = self.arena.set_light_on(key, false);
    }

    fn release_light(&mut self, light: TrackLightHandle) {
        if self.first_error.is_some() {
            return;
        }
        self.unlink_and_turn_off_light(light);
        let key = FrameKey(light.0);
        match self.arena.release(key) {
            Ok(()) => {
                *self.released_lights.entry(light).or_insert(0) += 1;
            }
            Err(error) => {
                self.first_error = Some(format!("track light {key:?} Release: {error:?}"));
            }
        }
    }
}

fn track_resources_has_live_handles(owner: &TrackResourcesOwner) -> bool {
    owner.track_textures.iter().any(Option::is_some)
        || owner.track_projectors.iter().any(|p| p.frame.is_some())
        || owner.scratches.iter().any(|s| s.frame.is_some())
        || owner.smoke_trails.iter().any(Option::is_some)
        || owner.cartridges.iter().any(Option::is_some)
        || owner.shotgun_shells.iter().any(Option::is_some)
        || !owner.hole_models.is_empty()
        || owner.holes.iter().any(Option::is_some)
        || owner.cartridge_sounds.iter().any(Option::is_some)
        || owner.shoot_sounds.iter().any(Option::is_some)
        || owner.shoot_lights.iter().any(|l| l.light.is_some())
        || owner.delayed_sounds.iter().any(|s| s.sound.is_some())
        || owner.sheet.is_some()
        || owner.unknown_365c.is_some()
        || owner.money.is_some()
}

fn consume_released<K: Ord>(map: &mut BTreeMap<K, usize>, key: &K) -> bool {
    let Some(count) = map.get_mut(key) else {
        return false;
    };
    if *count == 0 {
        return false;
    }
    *count -= 1;
    if *count == 0 {
        map.remove(key);
    }
    true
}

/// Remove only the handles that were already released before an error stopped
/// `done_intern_release`, matching `done_intern_release`'s exact visitation order.
fn strip_released_track_handles(
    owner: &mut TrackResourcesOwner,
    textures: &mut BTreeMap<TrackTextureHandle, usize>,
    frames: &mut BTreeMap<TrackFrameHandle, usize>,
    sounds: &mut BTreeMap<TrackSoundHandle, usize>,
    lights: &mut BTreeMap<TrackLightHandle, usize>,
) {
    for slot in owner.track_textures.iter_mut().rev() {
        if let Some(tex) = *slot {
            if consume_released(textures, &tex) {
                *slot = None;
            }
        }
    }
    for p in owner.track_projectors.iter_mut().rev() {
        if let Some(frame) = p.frame {
            if consume_released(frames, &frame) {
                p.frame = None;
                p.in_collision = false;
                p.growing = false;
                p.scale = 0.0;
                p.hit_frame = None;
            }
        }
    }
    for s in owner.scratches.iter_mut().rev() {
        if let Some(frame) = s.frame {
            if consume_released(frames, &frame) {
                s.frame = None;
                s.car_id = None;
                s.car_frame = None;
                s.hits = 0;
            }
        }
    }
    for slot in &mut owner.smoke_trails {
        if let Some(trail) = *slot {
            if consume_released(frames, &trail.frame) {
                *slot = None;
            }
        }
    }
    for slot in &mut owner.cartridges {
        if let Some(cart) = *slot {
            if consume_released(frames, &cart.frame) {
                *slot = None;
            }
        }
    }
    for slot in &mut owner.shotgun_shells {
        if let Some(shell) = *slot {
            if consume_released(frames, &shell.frame) {
                *slot = None;
            }
        }
    }
    for slot in &mut owner.holes {
        if let Some(frame) = *slot {
            if consume_released(frames, &frame) {
                *slot = None;
            }
        }
    }
    let mut kept_hole_models = Vec::with_capacity(owner.hole_models.len());
    for frame in owner.hole_models.iter().copied().rev() {
        if !consume_released(frames, &frame) {
            kept_hole_models.push(frame);
        }
    }
    kept_hole_models.reverse();
    owner.hole_models = kept_hole_models;
    for slot in &mut owner.cartridge_sounds {
        if let Some(sound) = *slot {
            if consume_released(sounds, &sound) {
                *slot = None;
            }
        }
    }
    for slot in &mut owner.shoot_sounds {
        if let Some(sound) = *slot {
            if consume_released(sounds, &sound) {
                *slot = None;
            }
        }
    }
    for slot in &mut owner.shoot_lights {
        if let Some(light) = slot.light {
            if consume_released(lights, &light) {
                slot.light = None;
                slot.time = -1;
                slot.flags = 0;
            }
        }
    }
    for slot in &mut owner.delayed_sounds {
        if let Some(sound) = slot.sound {
            if consume_released(sounds, &sound) {
                slot.sound = None;
                slot.time = -1;
            }
        }
    }
    if let Some(sheet) = owner.sheet {
        if consume_released(frames, &sheet) {
            owner.sheet = None;
        }
    }
    if let Some(extra) = owner.unknown_365c {
        if consume_released(frames, &extra) {
            owner.unknown_365c = None;
        }
    }
    if let Some(money) = owner.money {
        if consume_released(frames, &money) {
            owner.money = None;
        }
    }
}

/// Live [`RmorfVisualBackend`] over the session's `ModelArena` and active scene.
struct SessionRmorfBackend<'a> {
    arena: &'a mut ModelArena,
    scene: Option<SceneKey>,
}

impl RmorfVisualBackend for SessionRmorfBackend<'_> {
    fn find_visual(&self, name: &str) -> Option<RmorfVisualHandle> {
        let scene = self.scene?;
        let key = self
            .arena
            .scene_find_frame(scene, Some(name.as_bytes()), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .ok()??;
        let num_levels = self.arena.morph_level_count(key).ok()? as u32;
        let num_regions = self.arena.morph_region_count(key).ok()? as u32;
        Some(RmorfVisualHandle {
            frame: self.arena.lookup_reference(key),
            num_levels,
            num_regions,
        })
    }

    fn set_weight(&mut self, frame: FrameReferenceId, region: u32, level: u32, weight: f32) {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame {
            let _ = self
                .arena
                .set_morph_weight(key, region as i32, level as i32, weight);
        }
    }
}

/// Live [`TimeTransparentHost`] for draining `self.time_transparent` cleanly
/// during host disposal.
struct SessionTimeTransparentReleaseHost<'a> {
    arena: &'a mut ModelArena,
    first_error: &'a mut Option<String>,
    released_count: &'a mut usize,
}

impl TimeTransparentHost for SessionTimeTransparentReleaseHost<'_> {
    fn add_ref(&mut self, _object: FrameKey) {}

    fn set_transparency(&mut self, _object: FrameKey, _transparency: f32) {}

    fn release(&mut self, object: FrameKey) {
        if self.first_error.is_some() {
            return;
        }
        if self.arena.frame(object).is_ok() {
            match self.arena.release(object) {
                Ok(()) => *self.released_count += 1,
                Err(error) => {
                    *self.first_error =
                        Some(format!("time_transparent Release({object:?}): {error:?}"));
                }
            }
        } else {
            *self.released_count += 1;
        }
    }
}

impl MissionLoadSession {
    /// Read-only view of the session-owned `TrackResourcesOwner`.
    pub fn track_resources(&self) -> &TrackResourcesOwner {
        &self.track_resources
    }

    /// Read-only view of the session-owned `C_rmorf` state.
    pub fn rmorf(&self) -> &crate::rmorf::RmorfState {
        &self.rmorf
    }

    /// Read-only view of the session-owned `C_mission::t_transparent` list.
    pub fn time_transparent(&self) -> &crate::cheat_detector::TimeTransparentObjects {
        &self.time_transparent
    }

    /// `InitStep::TrackResources` (`game.cpp:637-939`) without host loading-screen
    /// presentation. Stops if a live loading screen reaches `Present`.
    pub fn track_resources_for_init(&mut self) -> Result<(), String> {
        self.track_resources_for_init_presented(&mut |_| Err(UNPRESENTED_INIT_ERROR.into()))
    }

    /// [`MissionLoadSession::track_resources_for_init`] with host presentation
    /// receiving each `_show_progress_` checkpoint (`0.75..=0.86`).
    pub(crate) fn track_resources_for_init_presented(
        &mut self,
        present: &mut dyn FnMut(LoadingScreenFrame<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.game_init_admission()?;
        if !self.track_resources.intern_loaded
            && track_resources_has_live_handles(&self.track_resources)
        {
            return Err(
                "TrackResources already holds live handles from an interrupted Init; no replay"
                    .into(),
            );
        }
        let intern_load = self.game_inline.intern_load() && !self.track_resources.intern_loaded;
        let anim_preload = self.game_inline.anim_preload();
        let scene = if intern_load {
            Some(
                self.scene()
                    .map_err(|error| format!("mission Scene owner: {error:?}"))?
                    .ok_or("no mission Scene for TrackResources")?,
            )
        } else {
            None
        };
        let random = self.game_inline.random_source();
        let Self {
            track_resources,
            driver,
            arena,
            resources,
            caches,
            cache_memory,
            installation,
            sound_table,
            menu_draw_resources,
            menu_shared_resources,
            load_save_progress,
            ..
        } = self;
        let mut host = SessionTrackLoadHost {
            driver,
            arena,
            resources,
            scene,
            caches,
            cache_memory,
            installation,
            sound_table,
            random,
            menu_draw_resources,
            menu_shared_resources,
            load_save_progress,
            present,
            deferred_error: None,
            predicted_models: BTreeMap::new(),
        };
        track_resources.intern_load(&mut host, intern_load, anim_preload)?;
        if let Some(error) = host.deferred_error {
            return Err(error);
        }
        Ok(())
    }

    /// `InitStep::RmorfAndDriverRestore` (`game.cpp:940-942`): loads optional
    /// `missions/<mission_name>/rmorf.bin` into `self.rmorf`, restores
    /// `RS_FAST_FIND` from `self.saved_init_fast_find`, and sets `INDF_PLAYER`
    /// on `self.indicators` when installed.
    pub fn rmorf_and_driver_restore_for_init(&mut self) -> Result<(), String> {
        self.game_init_admission()?;
        self.rmorf.mission_done();
        if let Some(mission) = self
            .open_mission_name
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
        {
            let path = format!("missions/{mission}/rmorf.bin");
            let bytes = self
                .installation
                .read_optional(&path)
                .map_err(|error| format!("C_rmorf source {path}: {error}"))?;
            if let Some(bytes) = bytes {
                let scene = self
                    .scene()
                    .map_err(|error| format!("C_rmorf scene owner: {error:?}"))?;
                let backend = SessionRmorfBackend {
                    arena: &mut self.arena,
                    scene,
                };
                self.rmorf
                    .mission_start(Some(&bytes), &backend)
                    .map_err(|error| format!("C_rmorf::Mission_Start({path}): {error:?}"))?;
            }
        }
        if let Some(saved) = self.saved_init_fast_find.take() {
            self.arena.set_fast_find_enabled(saved.enabled);
        }
        if let Some(indicators) = self.indicators.as_mut() {
            indicators.set_flags(INDF_PLAYER);
        }
        Ok(())
    }

    /// `InitStep::PlayerHud` (`game.cpp:942-959`) without host presentation.
    pub fn player_hud_for_init(&mut self) -> Result<(), String> {
        self.player_hud_for_init_presented(&mut |_| Err(UNPRESENTED_INIT_ERROR.into()))
    }

    /// [`MissionLoadSession::player_hud_for_init`] with host presentation
    /// receiving `_show_progress_(0.9f)`.
    pub(crate) fn player_hud_for_init_presented(
        &mut self,
        present: &mut dyn FnMut(LoadingScreenFrame<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.game_init_admission()?;
        let energy_fraction = if let Some(player) = self.game_inline.get_player() {
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(human) = loader.content.actors.world.human_mut(player) {
                    let max_energy = human.properties().float_component(HUMAN_PROPERTY_ENERGY);
                    let mut energy = human
                        .current_properties()
                        .float_component(HUMAN_PROPERTY_ENERGY);
                    if energy > max_energy {
                        human
                            .current_properties
                            .set_component_bits(HUMAN_PROPERTY_ENERGY, max_energy.to_bits());
                        energy = max_energy;
                    }
                    if max_energy > 0.0 && energy.is_finite() && max_energy.is_finite() {
                        Some(energy / max_energy)
                    } else {
                        Some(1.0)
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(indicators) = self.indicators.as_mut() {
            indicators.apply_player_hud(energy_fraction);
        }
        self.camera_runtime.set_mode_changed();
        self.garage_game_init()?;
        self.show_progress_for_init(0.9, present)
    }

    /// `InitStep::BuffersAndPrograms` (`game.cpp:960-979`) without host
    /// presentation.
    pub fn buffers_and_programs_for_init(&mut self) -> Result<(), String> {
        self.buffers_and_programs_for_init_presented(&mut |_| Err(UNPRESENTED_INIT_ERROR.into()))
    }

    /// [`MissionLoadSession::buffers_and_programs_for_init`] with host
    /// presentation receiving `_show_progress_(1.0f)`.
    pub(crate) fn buffers_and_programs_for_init_presented(
        &mut self,
        present: &mut dyn FnMut(LoadingScreenFrame<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.game_init_admission()?;
        if self.phase == MissionLoadPhase::PrefixComplete
            && self.loader.is_some()
            && self.game_init_programs.initialized
        {
            self.request_game_init_end()?;
        } else {
            self.finish_game_init_programs();
        }
        self.show_progress_for_init(1.0, present)?;
        self.discard_loading_menus()?;
        self.load_save_progress.progress = None;
        if self.audio_present_for_open() && self.open_configured_volume.is_finite() {
            self.audio
                .set_master_gain(self.open_configured_volume)
                .map_err(|error| format!("Init restore audio: {error}"))?;
            self.open_restored = Some(self.open_configured_volume);
            self.open_muted = false;
        }
        Ok(())
    }

    // After GameInitEnd returns, apply pending changes to the existing lists
    // before SetSkipFrames. A host that skipped ActorLists still needs the
    // dirty flag when it builds them at first tick.
    // mafia-re 2a0d9f5 game/mission/game.cpp:962-965 and Game.exe REA
    // ev_30921810c9, RVAs 0x1a36dd-0x1a36fe.
    pub(super) fn finish_game_init_programs(&mut self) {
        if !self.actor_lists.needs_mission_init() {
            super::mission_script_tick::synchronize_actor_lists(self);
        }
        self.mission_counters.set_skip_frames(INIT_SKIP_FRAMES);
    }

    /// Zero-leak host teardown for `TrackResources`, `Rmorf`, and
    /// `TimeTransparentObjects`. Restores any unreleased handles on `Err` so a
    /// retry never loses or double-frees resources.
    pub(crate) fn release_init_tail_part2_host(&mut self) -> Result<(), String> {
        if !self.track_resources.intern_loaded
            && track_resources_has_live_handles(&self.track_resources)
        {
            self.track_resources.intern_loaded = true;
        }
        if self.track_resources.intern_loaded {
            let snapshot = self.track_resources.clone();
            let Self {
                track_resources,
                arena,
                menu_draw_resources,
                ..
            } = self;
            let mut host = SessionTrackReleaseHost::new(arena, menu_draw_resources);
            track_resources.done_intern_release(&mut host);
            if let Some(error) = host.first_error {
                *track_resources = snapshot;
                strip_released_track_handles(
                    track_resources,
                    &mut host.released_textures,
                    &mut host.released_frames,
                    &mut host.released_sounds,
                    &mut host.released_lights,
                );
                track_resources.intern_loaded = track_resources_has_live_handles(track_resources);
                return Err(error);
            }
        }
        self.rmorf.mission_done();
        if !self.time_transparent.is_empty() {
            let snapshot_tt = self.time_transparent.clone();
            let mut tt_error: Option<String> = None;
            let mut released_count = 0usize;
            {
                let mut host = SessionTimeTransparentReleaseHost {
                    arena: &mut self.arena,
                    first_error: &mut tt_error,
                    released_count: &mut released_count,
                };
                self.time_transparent.close_release_all_with_host(&mut host);
            }
            if let Some(error) = tt_error {
                let keep = snapshot_tt.len().saturating_sub(released_count);
                for entry in &snapshot_tt.entries()[..keep] {
                    let _ = self.time_transparent.add(entry.object, entry.fade_time);
                }
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::game_init_consoles::SavedFastFind;
    use crate::game_track_resources::{
        CARTRIDGE_SOUNDS, MAX_HOLES, MAX_SCRATCHES, MAX_TRACK_PROJECTORS, NUM_DELAYED_SOUNDS,
        NUM_SHOOT_LIGHTS, NUM_SHOOT_SOUNDS,
    };
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::LoadingScreenDevice;
    use crate::mission_load_session::MissionOwnedCounts;
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::native_precision::Pc24PrecisionState;
    use crate::rmorf::{RMORF_HEADER_SIZE, RMORF_MODE_CYCLE, RMORF_VERSION};

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-init-tail-part2-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for TestFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct DummyDevice;

    impl crate::scene_projection::SceneRenderBackend for DummyDevice {
        fn render_scene(
            &mut self,
            _: &ModelArena,
            _: SceneKey,
        ) -> Result<u32, crate::model_loading::ModelError> {
            Ok(0)
        }
    }

    impl LoadingScreenDevice for DummyDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }

    fn minimal_4ds() -> Vec<u8> {
        let mut world = b"4DS\0".to_vec();
        world.extend(29u16.to_le_bytes());
        world.extend([0; 8]);
        world.extend(0u16.to_le_bytes());
        world.extend(0u16.to_le_bytes());
        world.push(0);
        world
    }

    fn minimal_scene2() -> Vec<u8> {
        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
        }
        chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
    }

    fn tiny_bmp(pixel: [u8; 3]) -> Vec<u8> {
        let mut bytes = vec![0; 54];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&70u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&2u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&2u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        for _ in 0..2 {
            bytes.extend(pixel);
            bytes.extend(pixel);
            bytes.extend([0, 0]);
        }
        bytes
    }

    fn build_rmorf_bin(names: &[&str]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&(names.len() as i32).to_le_bytes());
        payload.extend_from_slice(&RMORF_MODE_CYCLE.to_le_bytes());
        payload.extend_from_slice(&1000u32.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        for name in names {
            payload.extend_from_slice(name.as_bytes());
            payload.push(0);
        }
        let total = (RMORF_HEADER_SIZE + payload.len()) as i32;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(&total.to_le_bytes());
        out.extend_from_slice(&RMORF_VERSION.to_bits().to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }

    fn open_test_session(fixture: &TestFixture) -> MissionLoadSession {
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        fixture.write("missions/mise01/scene.4ds", &minimal_4ds());
        fixture.write("missions/mise01/scene2.bin", &minimal_scene2());
        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 9,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();
        assert_eq!(
            session.open_source_in_order(
                &mut OpenAttempt::default(),
                "mise01",
                false,
                &[],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut InspectionScreen {
                    size: [800, 600],
                    viewport: [0, 0, 800, 600],
                },
                &mut DummyDevice,
            ),
            Ok(OpenResult::Opened)
        );
        session
    }

    #[test]
    fn track_resources_init_and_zero_leak_release() {
        let fixture = TestFixture::new("track-zero-leak");
        fixture.write("Maps/2blood.bmp", &tiny_bmp([200, 10, 10]));
        fixture.write("Maps/2blood+.bmp", &tiny_bmp([128, 128, 128]));
        fixture.write("Maps/2flek.bmp", &tiny_bmp([50, 40, 30]));
        fixture.write("Maps/2flek+.bmp", &tiny_bmp([200, 200, 200]));
        let mut session = open_test_session(&fixture);
        assert!(session.game_inline.intern_load());

        session.track_resources_for_init().unwrap();
        assert!(session.track_resources.intern_loaded);
        assert!(session.track_resources.track_textures[0].is_some());
        assert!(session.track_resources.track_textures[1].is_some());
        assert_eq!(
            session
                .track_resources
                .track_projectors
                .iter()
                .filter(|p| p.frame.is_some())
                .count(),
            MAX_TRACK_PROJECTORS
        );
        assert_eq!(
            session
                .track_resources
                .scratches
                .iter()
                .filter(|s| s.frame.is_some())
                .count(),
            MAX_SCRATCHES
        );
        assert_eq!(
            session
                .track_resources
                .holes
                .iter()
                .filter(|h| h.is_some())
                .count(),
            MAX_HOLES
        );
        assert_eq!(
            session
                .track_resources
                .cartridge_sounds
                .iter()
                .filter(|s| s.is_some())
                .count(),
            CARTRIDGE_SOUNDS
        );
        assert_eq!(
            session
                .track_resources
                .shoot_sounds
                .iter()
                .filter(|s| s.is_some())
                .count(),
            NUM_SHOOT_SOUNDS
        );
        assert_eq!(
            session
                .track_resources
                .shoot_lights
                .iter()
                .filter(|l| l.light.is_some())
                .count(),
            NUM_SHOOT_LIGHTS
        );
        assert_eq!(
            session
                .track_resources
                .delayed_sounds
                .iter()
                .filter(|s| s.sound.is_some())
                .count(),
            NUM_DELAYED_SOUNDS
        );
        // Optional models absent on disk remain None without failing Init.
        assert!(session.track_resources.sheet.is_none());
        assert!(session.track_resources.money.is_none());

        // Calling a second time while already loaded is a safe no-op.
        let frames_before = session.arena.live_frame_count();
        session.track_resources_for_init().unwrap();
        assert_eq!(session.arena.live_frame_count(), frames_before);

        session.release_init_tail_part2_host().unwrap();
        assert!(!session.track_resources.intern_loaded);
        assert!(!track_resources_has_live_handles(&session.track_resources));

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn track_resources_release_restores_remaining_handles_on_error() {
        let fixture = TestFixture::new("track-error-restore");
        let mut session = open_test_session(&fixture);
        let valid = session.arena.create_visual_object().unwrap();
        session.track_resources.intern_loaded = true;
        session.track_resources.sheet = Some(TrackFrameHandle(u32::MAX));
        session.track_resources.money = Some(TrackFrameHandle(valid.0));

        // `done_intern_release` visits `sheet` before `money`, so `sheet` fails
        // first and `money` must remain intact for retry.
        assert!(session.release_init_tail_part2_host().is_err());
        assert!(session.track_resources.intern_loaded);
        assert_eq!(
            session.track_resources.sheet,
            Some(TrackFrameHandle(u32::MAX))
        );
        assert_eq!(
            session.track_resources.money,
            Some(TrackFrameHandle(valid.0))
        );

        // With live handles retained and `intern_loaded == false`, re-entering
        // `track_resources_for_init` must refuse instead of overwriting handles.
        session.track_resources.intern_loaded = false;
        assert!(session.track_resources_for_init().is_err());
        session.track_resources.intern_loaded = true;

        // Removing the bad handle lets retry cleanly release `money` with zero leaks.
        session.track_resources.sheet = None;
        session.release_init_tail_part2_host().unwrap();
        assert!(!session.track_resources.intern_loaded);
        assert!(session.track_resources.money.is_none());
        assert!(session.arena.frame(valid).is_err());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn rmorf_and_driver_restore_loads_file_restores_fast_find_and_sets_flags() {
        let fixture = TestFixture::new("rmorf-restore");
        fixture.write(
            "missions/mise01/rmorf.bin",
            &build_rmorf_bin(&["missing_vis"]),
        );
        let mut session = open_test_session(&fixture);
        session.arena.set_fast_find_enabled(false);
        session.saved_init_fast_find = Some(SavedFastFind { enabled: true });

        session.rmorf_and_driver_restore_for_init().unwrap();
        assert_eq!(session.rmorf.len(), 1);
        assert!(session.arena.fast_find_enabled());
        assert!(session.saved_init_fast_find.is_none());
        assert_eq!(session.indicators().unwrap().show_flags(), INDF_PLAYER);

        // Also stage a time-transparent entry backed by a live retained frame.
        let frame = session.arena.create_visual_object().unwrap();
        assert!(session.time_transparent.add(frame, 100));

        session.release_init_tail_part2_host().unwrap();
        assert!(session.rmorf.is_empty());
        assert!(session.time_transparent.is_empty());
        assert!(session.arena.frame(frame).is_err());

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }

    #[test]
    fn player_hud_fallback_and_buffers_and_programs_restore_volume() {
        let fixture = TestFixture::new("hud-and-buffers");
        let mut session = open_test_session(&fixture);
        session.set_open_configured_volume(0.65).unwrap();
        session.audio.set_master_gain(0.0).unwrap();
        session.open_muted = true;

        session.player_hud_for_init().unwrap();
        let hud = session.indicators().unwrap();
        assert_eq!(hud.show_flags(), INDF_PLAYER);
        assert_eq!(hud.lives(), 100);
        assert!((hud.accuracy() - 1.0).abs() < 1e-6);
        assert!(session.camera_runtime.mode_changed());

        session.buffers_and_programs_for_init().unwrap();
        assert_eq!(session.skip_frames_for_tick(), 10);
        assert_eq!(session.open_restored(), Some(0.65));
        assert!(!session.open_muted());
        assert!((session.audio.master_gain().unwrap() - 0.65).abs() < 1e-6);
        assert!(session.load_save_progress.progress.is_none());

        session.release_init_tail_part2_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
