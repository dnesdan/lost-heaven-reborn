//! Session-level `C_human::GameInit` (`0x574bd0`), `C_human::GameDone`
//! (`0x5757c0`), `C_player::GameInit` (`0x594060`), `C_player::GameDone`
//! (`0x594180`), and zero-leak host disposal
//! (`release_humans_players_entities_host`).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/actors/C_human.cpp` and `game/actors/C_player.cpp`).
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use super::MissionLoadSession;
use crate::actor_world::{debustize_frame, no_shadow_frame, ActorVtable, ActorWorld, ACTOR_CAR};
use crate::animation_controller::PoseId;
use crate::animation_pose::I3dPose;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::driver_scene::DriverSceneOwner;
use crate::driver_strings::{VISUAL_OBJECT, VISUAL_SINGLEMESH, VISUAL_SINGLEMORPH};
use crate::frame_callback::{FrameCallbackToken, LS3D_CALLBACK_NOTE};
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_shadow::UnownedShadowTextures;
use crate::frame_sound::SoundKey;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, DynamicCollisionResolver,
    DYNCOLLF_UPPER,
};
use crate::game_definition_tables::GameDefinitionTables;
use crate::game_housekeeping::{
    add_frame_for_shadow_live, del_frame_for_shadow_live, lightness_add_live, lightness_del_live,
    set_frame_for_shadow_live, GameInitLists, GameInlineState, GameRandomSource,
    LightnessFrameQuery, ShadowFrameOwners,
};
use crate::human_actor::{
    change_weapon_model, clip_hidden_without_mag, create_dyn_colls, erase_dyn_colls,
    game_init_through_pose_setup, pose_validate, ChangeWeaponModelBackend,
    ChangeWeaponModelContext, HumanGameInitBackend, HumanGameInitValue, HumanPoseValidateBackend,
    HumanState, HumanWeaponItemSpec, HUMAN_NOTIFY_CALLBACK_ENTRY, HUMAN_PROPERTY_ENERGY,
    WEAPON_KIND_FISTS,
};
use crate::indexed_sound_manager::{SessionSoundConstructBackend, SoundTable};
use crate::indicators::{IndicatorsState, INDF_THIEF};
use crate::mission_resources::{CpuMissionCacheMemory, MissionCaches};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_precision::add;
use crate::player_actor::{IndicatorAimedContext, PlayerState};
use crate::runtime_audio::SoundKind;
use crate::scene_ownership::{FrameOwner, SceneKey};
use crate::scene_resources::SceneResources;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

const ENUMF_ALL: u32 = 0xffff;
const ENUMF_DUMMY: u32 = 0x20;
pub(super) const SHADOW_TYPE_HUMAN: i32 = 0;

#[path = "session_entity_block.rs"]
mod entity_block;
#[path = "session_human_placement.rs"]
mod placement;
pub use entity_block::EntityBlockWorld;
const HUMAN_NOTIFY_CALLBACK_TOKEN: FrameCallbackToken =
    FrameCallbackToken(HUMAN_NOTIFY_CALLBACK_ENTRY);

/// Diagnostic report returned by [`MissionLoadSession::human_game_init_in_session`].
#[derive(Clone, Debug, PartialEq)]
pub struct HumanGameInitSessionReport {
    pub actor: ActorReferenceId,
    pub is_player: bool,
    pub dyn_colls_inserted: usize,
    pub weapon_models_created: usize,
    pub shadow_added: bool,
    pub lightness_added: bool,
    pub skeleton_bones_found: usize,
}

impl Default for HumanGameInitSessionReport {
    fn default() -> Self {
        Self {
            actor: ActorReferenceId::from_existing(0),
            is_player: false,
            dyn_colls_inserted: 0,
            weapon_models_created: 0,
            shadow_added: false,
            lightness_added: false,
            skeleton_bones_found: 0,
        }
    }
}

/// Diagnostic report returned by [`MissionLoadSession::player_game_init_in_session`].
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerGameInitSessionReport {
    pub actor: ActorReferenceId,
    pub human: HumanGameInitSessionReport,
    pub alpha_objects_added: usize,
    pub indicators_updated: bool,
}

impl Default for PlayerGameInitSessionReport {
    fn default() -> Self {
        Self {
            actor: ActorReferenceId::from_existing(0),
            human: HumanGameInitSessionReport::default(),
            alpha_objects_added: 0,
            indicators_updated: false,
        }
    }
}

/// Live session backend for the contiguous `C_human::GameInit` prefix through
/// `CreatePose`/`SetPose` (`game_init_through_pose_setup`).
struct SessionHumanPrefixBackend<'a> {
    world: &'a mut ActorWorld,
    arena: &'a mut ModelArena,
    scene: SceneKey,
    base_frame_key: Option<FrameKey>,
    retained_for_detach: bool,
    scene_detached: bool,
    poses: [Option<PoseId>; 3],
    pose_cursor: usize,
}

impl HumanGameInitBackend for SessionHumanPrefixBackend<'_> {
    type Error = String;

    fn human(&self, actor: ActorReferenceId) -> Result<&HumanState, Self::Error> {
        self.world
            .human(actor)
            .map_err(|error| format!("C_human::GameInit human: {error:?}"))
    }

    fn human_mut(&mut self, actor: ActorReferenceId) -> Result<&mut HumanState, Self::Error> {
        self.world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit human_mut: {error:?}"))
    }

    fn actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<FrameReferenceId>, Self::Error> {
        Ok(self
            .world
            .state(actor)
            .map_err(|error| format!("C_human::GameInit state: {error:?}"))?
            .frame)
    }

    fn actor_position(&self, actor: ActorReferenceId) -> Result<[f32; 3], Self::Error> {
        Ok(self
            .world
            .state(actor)
            .map_err(|error| format!("C_human::GameInit pos: {error:?}"))?
            .pos())
    }

    fn base_actor_game_init(&mut self, actor: ActorReferenceId) -> Result<(), Self::Error> {
        self.world.base_game_init(self.arena, self.scene, actor)?;
        self.world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit sync alive: {error:?}"))?
            .set_alive(true);
        Ok(())
    }

    fn find_child_frame_all(
        &mut self,
        frame: FrameReferenceId,
        name: &[u8],
    ) -> Result<Option<FrameReferenceId>, Self::Error> {
        let key = FrameKey(frame.identity());
        let found = find_child_frame(self.arena, key, Some(name), ENUMF_ALL, MAX_LOOKUP_VISITS)
            .map_err(|error| {
                format!(
                    "C_human::GameInit FindChildFrame({}): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })?;
        if name == b"base" {
            self.base_frame_key = found;
        }
        Ok(found.map(|child| self.arena.lookup_reference(child)))
    }

    fn retain_frame(&mut self, frame: FrameReferenceId) -> Result<(), Self::Error> {
        let key = FrameKey(frame.identity());
        let owned_by_scene = self
            .arena
            .frame(key)
            .map_err(|error| format!("C_human::GameInit frame owner: {error:?}"))?
            .owner
            == Some(FrameOwner::Scene(self.scene));
        if owned_by_scene {
            self.arena
                .retain(key)
                .map_err(|error| format!("C_human::GameInit frame->AddRef: {error:?}"))?;
            self.retained_for_detach = true;
        }
        Ok(())
    }

    fn delete_scene_frame(
        &mut self,
        _actor: ActorReferenceId,
        frame: Option<FrameReferenceId>,
    ) -> Result<(), Self::Error> {
        if self.retained_for_detach {
            if let Some(frame) = frame {
                let key = FrameKey(frame.identity());
                self.arena
                    .scene_delete_frame(self.scene, key)
                    .map_err(|error| format!("C_human::GameInit scene->DeleteFrame: {error:?}"))?;
                self.retained_for_detach = false;
                self.scene_detached = true;
            }
        }
        Ok(())
    }

    fn debustize_frame(&mut self, frame: Option<FrameReferenceId>) -> Result<(), Self::Error> {
        debustize_frame(self.arena, frame.map(|f| FrameKey(f.identity())))
    }

    fn no_shadow_frame(&mut self, frame: Option<FrameReferenceId>) -> Result<(), Self::Error> {
        no_shadow_frame(self.arena, frame.map(|f| FrameKey(f.identity())))
    }

    fn create_pose(&mut self) -> Result<Option<crate::animation_pose::PoseHandle>, Self::Error> {
        let pose_id = self
            .arena
            .create_pose()
            .map_err(|error| format!("C_human::GameInit driver->CreatePose: {error:?}"))?;
        if self.pose_cursor < self.poses.len() {
            self.poses[self.pose_cursor] = Some(pose_id);
            self.pose_cursor += 1;
        }
        Ok(Some(Rc::new(RefCell::new(I3dPose::new_in([
            1.0, 1.0, 1.0,
        ])))))
    }

    fn set_model_pose(
        &mut self,
        frame: FrameReferenceId,
        name: &[u8],
        _pose: Option<crate::animation_pose::PoseHandle>,
    ) -> Result<(), Self::Error> {
        let slot = match name {
            b"back1" => Some(0),
            b"back2" => Some(1),
            b"neck" => Some(2),
            _ => None,
        };
        let Some(pose_id) = slot.and_then(|idx| self.poses[idx]) else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if self
            .arena
            .state(key)
            .is_ok_and(|state| state.kind == FrameKind::Model)
            && self.arena.model(ModelKey(key)).is_ok()
        {
            // Native SetPose returns I3DERR_OBJECTNOTFOUND (0x8000_0006) when
            // a model lacks that bone and continues without failing.
            let _hr = self
                .arena
                .set_model_pose_named(ModelKey(key), name, pose_id)
                .map_err(|error| {
                    format!(
                        "C_human::GameInit SetPose({}): {error:?}",
                        String::from_utf8_lossy(name)
                    )
                })?;
        }
        Ok(())
    }
}

/// Live session implementation of [`ShadowFrameOwners`] for human shadow items.
pub(super) struct SessionHumanShadowOwners<'a> {
    pub(super) arena: &'a mut ModelArena,
    pub(super) driver: &'a mut DriverSceneOwner,
    pub(super) resources: &'a SceneResources,
    pub(super) scene: Option<SceneKey>,
}

impl MissionLoadSession {
    /// Death and GameDone can both reach this registration. The live list
    /// owns the shadow frame and removes the entry on the first release.
    /// mafia-re 2a0d9f5 game/actors/C_human.cpp:1694-1701.
    pub(super) fn remove_human_shadow(
        &mut self,
        actor: ActorReferenceId,
        frame: Option<FrameKey>,
    ) -> Result<(), String> {
        self.loader
            .as_mut()
            .ok_or("C_human shadow: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human shadow: {error:?}"))?
            .runtime
            .shadow_frame = None;
        if let Some(frame) = frame {
            let scene = self.scene().ok().flatten();
            let mut owners = SessionHumanShadowOwners {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene,
            };
            del_frame_for_shadow_live(&mut self.game_lists, frame, SHADOW_TYPE_HUMAN, &mut owners)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8642-8643.
    pub(super) fn refresh_box_carrier_shadow(&mut self, frame: FrameKey) -> Result<(), String> {
        let scene = self.scene().map_err(|error| format!("{error:?}"))?;
        let mut owners = SessionHumanShadowOwners {
            arena: &mut self.arena,
            driver: &mut self.driver,
            resources: &self.resources,
            scene,
        };
        set_frame_for_shadow_live(
            &mut self.game_lists,
            frame,
            SHADOW_TYPE_HUMAN,
            SHADOW_TYPE_HUMAN,
            &mut owners,
        )?;
        Ok(())
    }
}

impl ShadowFrameOwners for SessionHumanShadowOwners<'_> {
    fn create_shadow_frame(&mut self) -> Result<FrameKey, String> {
        let scene = self
            .scene
            .ok_or("no mission Scene for C_human shadow CreateFrame")?;
        self.driver
            .create_shadow_frame(self.arena, self.resources, scene)
            .map_err(|error| format!("CreateFrame(FRAME_SHADOW): {error:?}"))
    }

    fn unlink_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .link_shadow_frame(model, None, 0, self.driver.shadow_visuals_mut())
            .map(|_| ())
            .map_err(|error| format!("shadow LinkTo(NULL): {error:?}"))
    }

    fn link_shadow_to_frame(&mut self, model: FrameKey, parent: FrameKey) -> Result<(), String> {
        self.arena
            .link_shadow_frame(model, Some(parent), 0, self.driver.shadow_visuals_mut())
            .map(|_| ())
            .map_err(|error| format!("shadow LinkTo(frame): {error:?}"))
    }

    fn close_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .shadow_close(model, &mut UnownedShadowTextures)
            .map_err(|error| format!("shadow Close: {error:?}"))
    }

    fn release_shadow(&mut self, model: FrameKey) -> Result<(), String> {
        self.arena
            .release_shadow_frame(
                model,
                self.driver.shadow_visuals_mut(),
                &mut UnownedShadowTextures,
            )
            .map_err(|error| format!("shadow Release: {error:?}"))
    }

    fn duplicate_shadow(&mut self, dst: FrameKey, src: FrameKey) -> Result<(), String> {
        self.arena
            .duplicate_shadow(dst, src, &mut UnownedShadowTextures)
            .map(|_| ())
            .map_err(|error| format!("shadow Duplicate: {error:?}"))
    }

    fn update_frame(&mut self, frame: FrameKey) -> Result<(), String> {
        self.arena
            .update_frame(frame)
            .map_err(|error| format!("shadow frame Update: {error:?}"))
    }

    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String> {
        self.arena
            .set_frame_on(frame, u32::from(on))
            .map_err(|error| format!("shadow frame SetOn({on}): {error:?}"))
    }
}

/// Live sound-table backend for `C_human::ChangeWeaponModel` sound construction.
struct HumanSoundTableBackend<'a> {
    sound: SoundKey,
    arena: &'a mut ModelArena,
    caches: &'a mut MissionCaches,
    cache_memory: &'a mut CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    random: GameRandomSource,
}

impl HumanSoundTableBackend<'_> {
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
            .map_err(|error| format!("sound host backend: {error:?}"))?
            .audio
            .clone();
        let id = self
            .arena
            .sound(self.sound)
            .map_err(|error| format!("sound frame: {error:?}"))?
            .audio_id()
            .clone();
        Ok((audio, id))
    }
}

impl SessionSoundConstructBackend for HumanSoundTableBackend<'_> {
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
                    "sound_cache.Open({}): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })?;
        Ok(hr == 0)
    }

    fn set_sound_type(&mut self, sound_type: u32) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_kind_from_record(&id, sound_type)
            .map_err(|error| format!("I3D_sound::SetSoundType({sound_type}): {error}"))
    }

    fn set_range(&mut self, range: [f32; 4]) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_range(&id, range)
            .map_err(|error| format!("I3D_sound::SetRange: {error}"))
    }

    fn set_cone(&mut self, cone: [f32; 2]) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_cone(&id, cone)
            .map_err(|error| format!("I3D_sound::SetCone: {error}"))
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_volume(&id, volume)
            .map_err(|error| format!("I3D_sound::SetVolume: {error}"))
    }

    fn set_out_volume(&mut self, out_volume: f32) -> Result<(), String> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_outside_volume(&id, out_volume)
            .map_err(|error| format!("I3D_sound::SetOutVol: {error}"))
    }
}

/// Collects every `I3D_VISUAL_OBJECT` frame inside `root`'s frame subtree
/// (iterative traversal matching `C_player::cbAlpha` / `cbDelAlpha`).
fn collect_visual_object_frames(arena: &ModelArena, root: FrameKey) -> Vec<FrameKey> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    let mut visited = 0usize;
    while let Some(key) = stack.pop() {
        if visited >= MAX_LOOKUP_VISITS {
            break;
        }
        visited += 1;
        if arena.visual_type(key) == Some(VISUAL_OBJECT) {
            out.push(key);
        }
        if let Ok(links) = arena.links(key) {
            let mut child = links.child;
            while let Some(c) = child {
                stack.push(c);
                child = arena.links(c).ok().and_then(|l| l.next);
            }
        }
    }
    out
}

/// Live session backend for `C_human::ChangeWeaponModel` (`0x57ec20`).
struct SessionChangeWeaponModelBackend<'a> {
    arena: &'a mut ModelArena,
    driver: &'a mut DriverSceneOwner,
    resources: &'a SceneResources,
    scene: SceneKey,
    caches: &'a mut MissionCaches,
    cache_memory: &'a mut CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    sound_table: &'a mut SoundTable,
    definition_tables: &'a GameDefinitionTables,
    game_lists: &'a mut GameInitLists,
    game_inline: &'a GameInlineState,
    indicators: Option<&'a mut IndicatorsState>,
    player: Option<&'a mut PlayerState>,
    actor_frame: FrameKey,
    carrying_box: bool,
    carrying_dead_body: bool,
    car_is_car: bool,
    seat: i32,
    using_car_is_car: bool,
}

impl SessionChangeWeaponModelBackend<'_> {
    fn set_sound_playback(&mut self, sound: SoundKey, on: bool) -> Result<(), String> {
        self.arena
            .set_frame_on(sound.frame(), u32::from(on))
            .map_err(|error| format!("ChangeWeaponModel sound SetOn({on}): {error:?}"))?;
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| format!("sound host backend: {error:?}"))?
            .audio
            .clone();
        let id = self
            .arena
            .sound(sound)
            .map_err(|error| format!("sound frame: {error:?}"))?
            .audio_id()
            .clone();
        audio
            .set_sound_playback(&id, on, false)
            .map_err(|error| format!("I3D_sound::SetOn({on}): {error}"))
    }
}

impl ChangeWeaponModelBackend for SessionChangeWeaponModelBackend<'_> {
    type Error = String;

    fn clear_thief_indicator(&mut self) -> Result<(), Self::Error> {
        if let Some(ind) = self.indicators.as_deref_mut() {
            ind.remove_flags(INDF_THIEF);
        }
        Ok(())
    }

    fn del_extended_anim(&mut self, _blend: f32) -> Result<(), Self::Error> {
        Ok(())
    }

    fn disable_player_car_free_look(&mut self) -> Result<(), Self::Error> {
        if let Some(player) = self.player.as_deref_mut() {
            player.runtime.car_free_look = false;
        }
        Ok(())
    }

    fn entity_weapon_get_info(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn item_spec(&self, index: usize) -> HumanWeaponItemSpec {
        let Some(def) = self.definition_tables.item_def(index) else {
            return HumanWeaponItemSpec::default();
        };
        HumanWeaponItemSpec {
            flags: def.flags,
            model: String::from_utf8_lossy(&def.model).into_owned(),
            sound: def.sound,
            reload_sound: def.reload_sound,
            kind: def.kind as u32,
        }
    }

    fn set_player_sniper_mode_off(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn player_set_ammo(&mut self, loaded: u32, spare: i32) -> Result<(), Self::Error> {
        if let Some(ind) = self.indicators.as_deref_mut() {
            ind.player_set_ammo(loaded, spare as u32);
        }
        Ok(())
    }

    fn player_del_alpha_object(&mut self, model: ModelKey) -> Result<(), Self::Error> {
        let visuals = collect_visual_object_frames(self.arena, model.root());
        if let Some(player) = self.player.as_deref_mut() {
            let _ = player.del_alpha_objects(visuals);
            // Close/Open may already have retired the previous generation
            // before this change. Its visuals are no longer in the subtree.
            player
                .runtime
                .alpha_objects
                .retain(|&key| self.arena.frame(key).is_ok());
        }
        Ok(())
    }

    fn player_add_alpha_object(&mut self, model: ModelKey) -> Result<(), Self::Error> {
        let visuals = collect_visual_object_frames(self.arena, model.root());
        if let Some(player) = self.player.as_deref_mut() {
            let _ = player.add_alpha_objects(visuals);
        }
        Ok(())
    }

    fn set_model_on(&mut self, model: ModelKey, on: bool) -> Result<(), Self::Error> {
        self.arena
            .set_frame_on(model.root(), u32::from(on))
            .map_err(|error| format!("ChangeWeaponModel SetOn({on}): {error:?}"))
    }

    fn delete_from_target(&mut self, target: FrameKey, model: ModelKey) -> Result<(), Self::Error> {
        self.arena
            .target_delete_frame(target, model.root())
            .map_err(|error| format!("ChangeWeaponModel DeleteFromTarget: {error:?}"))
    }

    fn add_to_target(&mut self, target: FrameKey, model: ModelKey) -> Result<(), Self::Error> {
        self.arena
            .target_add_frame(target, model.root())
            .map_err(|error| format!("ChangeWeaponModel AddToTarget: {error:?}"))
    }

    fn unlink_model(&mut self, model: ModelKey) -> Result<(), Self::Error> {
        self.arena
            .link_frame(model.root(), None, 0)
            .map(|_| ())
            .map_err(|error| format!("ChangeWeaponModel LinkTo(NULL): {error:?}"))
    }

    fn set_sound_on(&mut self, sound: SoundKey, on: bool) -> Result<(), Self::Error> {
        self.set_sound_playback(sound, on)
    }

    fn construct_sound(&mut self, sound: SoundKey, sound_id: u32) -> Result<(), Self::Error> {
        if sound_id == 0 {
            return Ok(());
        }
        let mut backend = HumanSoundTableBackend {
            sound,
            arena: self.arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: self.game_inline.random_source(),
        };
        let _ = self
            .sound_table
            .construct_sound(sound_id, &mut backend)
            .map_err(|error| format!("ChangeWeaponModel ConstructSound({sound_id}): {error:?}"))?;
        Ok(())
    }

    fn close_and_unlink_model(&mut self, model: ModelKey) -> Result<(), Self::Error> {
        self.arena
            .retire_weapon_members(model)
            .map_err(|error| format!("ChangeWeaponModel shadow: {error:?}"))?;
        self.arena
            .close(model)
            .map_err(|error| format!("ChangeWeaponModel model->Close: {error:?}"))?;
        self.arena
            .unlink_all_frame_children(model.root())
            .map_err(|error| format!("ChangeWeaponModel UnlinkAllFrameChild: {error:?}"))
    }

    fn open_weapon_model(&mut self, model: ModelKey, path: &str) -> Result<bool, Self::Error> {
        // A missing installation asset is an empty hand. A host error after
        // entering the shared model cache would interrupt all later opens.
        let Some(asset) = crate::weapon_models::normalize_model_asset_path(path) else {
            return Ok(false);
        };
        let input = super::game_tick::weapon_open_input_name(&asset["models/".len()..]);
        let Some((stem, _)) = input.rsplit_once('.') else {
            return Ok(false);
        };
        let geometry = format!("models/{stem}.4ds");
        if self
            .installation
            .read_optional(&geometry)
            .map_err(|e| e.to_string())?
            .is_none()
        {
            return Ok(false);
        }
        let hr = self
            .caches
            .open_static_model(
                self.arena,
                self.installation,
                model,
                input.as_bytes(),
                self.cache_memory,
            )
            .map_err(|error| format!("ChangeWeaponModel model_cache.Open({path}): {error:?}"))?;
        Ok(hr == 0)
    }

    fn set_model_name(&mut self, model: ModelKey, name: &str) -> Result<(), Self::Error> {
        self.arena
            .set_frame_name(model.root(), Some(name.as_bytes()))
            .map_err(|error| format!("ChangeWeaponModel SetName({name}): {error:?}"))
    }

    fn hide_clip_without_mag(&mut self, item_id: u16, model: ModelKey) -> Result<(), Self::Error> {
        let clip = find_child_frame(
            self.arena,
            model.root(),
            Some(b"clip"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("ChangeWeaponModel FindChildFrame(clip): {error:?}"))?;
        if let Some(clip_key) = clip {
            let clip_is_visual = self.arena.visual_type(clip_key).is_some();
            if clip_hidden_without_mag(i32::from(item_id), true, clip_is_visual) {
                self.arena
                    .set_frame_on(clip_key, 0)
                    .map_err(|error| format!("ChangeWeaponModel clip SetOn(0): {error:?}"))?;
            }
        }
        Ok(())
    }

    fn attach_weapon_model(
        &mut self,
        model: ModelKey,
        parent: FrameKey,
    ) -> Result<(), Self::Error> {
        debustize_frame(self.arena, Some(model.root()))?;
        no_shadow_frame(self.arena, Some(model.root()))?;
        self.arena
            .link_frame(model.root(), Some(parent), 0)
            .map_err(|error| format!("ChangeWeaponModel attach LinkTo: {error:?}"))?;
        self.arena
            .set_frame_position(model.root(), [0.0, 0.0, 0.0])
            .map_err(|error| format!("ChangeWeaponModel attach SetPos: {error:?}"))?;
        self.arena
            .set_frame_direction(model.root(), [0.0, 0.0, 1.0], 0.0)
            .map_err(|error| format!("ChangeWeaponModel attach SetDir: {error:?}"))?;
        self.arena
            .update_frame(model.root())
            .map_err(|error| format!("ChangeWeaponModel attach Update: {error:?}"))
    }

    fn link_model_to(&mut self, model: ModelKey, parent: FrameKey) -> Result<(), Self::Error> {
        self.arena
            .link_frame(model.root(), Some(parent), 0)
            .map(|_| ())
            .map_err(|error| format!("ChangeWeaponModel LinkTo: {error:?}"))
    }

    fn find_model_child_all(
        &mut self,
        model: ModelKey,
        name: &str,
    ) -> Result<Option<FrameKey>, Self::Error> {
        find_child_frame(
            self.arena,
            model.root(),
            Some(name.as_bytes()),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("ChangeWeaponModel FindChildFrame({name}): {error:?}"))
    }

    fn find_model_child_dummy(
        &mut self,
        model: ModelKey,
        name: &str,
    ) -> Result<Option<FrameKey>, Self::Error> {
        find_child_frame(
            self.arena,
            model.root(),
            Some(name.as_bytes()),
            ENUMF_DUMMY,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("ChangeWeaponModel FindChildFrame({name}, DUMMY): {error:?}"))
    }

    fn frame_property(&self, frame: FrameKey) -> Option<String> {
        let bytes = self.arena.frame_property_or_empty(frame).ok()?;
        (!bytes.is_empty()).then(|| String::from_utf8_lossy(bytes).into_owned())
    }

    fn set_ff_shot_duration(&mut self, _duration_us: u32) -> Result<(), Self::Error> {
        Ok(())
    }

    fn set_frame_for_shadow(&mut self) -> Result<(), Self::Error> {
        let mut owners = SessionHumanShadowOwners {
            arena: self.arena,
            driver: self.driver,
            resources: self.resources,
            scene: Some(self.scene),
        };
        let _ = set_frame_for_shadow_live(
            self.game_lists,
            self.actor_frame,
            SHADOW_TYPE_HUMAN,
            SHADOW_TYPE_HUMAN,
            &mut owners,
        )?;
        Ok(())
    }

    fn player_indicator_set_aimed(&mut self, weapon_kind: u32) -> Result<(), Self::Error> {
        if let Some(ind) = self.indicators.as_deref_mut() {
            let mut flags = ind.show_flags();
            PlayerState::indicator_set_aimed(
                &mut flags,
                IndicatorAimedContext {
                    weapon_kind,
                    camera_is_sniper: false,
                    carrying_box: self.carrying_box,
                    carrying_dead_body: self.carrying_dead_body,
                    car_is_car: self.car_is_car,
                    seat: self.seat,
                    using_car_is_car: self.using_car_is_car,
                },
            );
            ind.set_flags(flags);
        }
        Ok(())
    }
}

/// Live session backend for `C_human::PoseValidate` (`0x57a5f0`).
pub(super) struct SessionHumanPoseValidateBackend<'a> {
    pub(super) arena: &'a mut ModelArena,
}

impl HumanPoseValidateBackend for SessionHumanPoseValidateBackend<'_> {
    type Error = String;

    fn set_pose_blend(&mut self, frame: FrameKey, blend: f32) -> Result<(), Self::Error> {
        if self.arena.model(ModelKey(frame)).is_ok() {
            let _hr = self
                .arena
                .set_model_pose_blend(ModelKey(frame), blend)
                .map_err(|error| format!("C_human::PoseValidate SetPoseBlend: {error:?}"))?;
        }
        Ok(())
    }

    fn tick_frame(&mut self, frame: FrameKey, time_ms: u32) -> Result<(), Self::Error> {
        if self.arena.model(ModelKey(frame)).is_ok() {
            let _ = self
                .arena
                .tick_model(ModelKey(frame), time_ms as i32)
                .map_err(|error| format!("C_human::PoseValidate Tick: {error:?}"))?;
        }
        Ok(())
    }
}

/// Dynamic collision resolver for `C_human::GameInit` ground probe (`TestLineV`),
/// resolving human collision objects before delegating to `ActorWorld`.
struct SessionHumanCollisionResolver<'a> {
    world: &'a ActorWorld,
    arena: &'a mut ModelArena,
}

impl DynamicCollisionResolver for SessionHumanCollisionResolver<'_> {
    type Error = String;

    fn dynamic_object(
        &self,
        key: DynamicCollisionKey,
    ) -> Result<Option<&DynamicCollisionObject>, String> {
        let DynamicCollisionKey::Actor { actor, slot } = key else {
            return Ok(self.world.resolve_dynamic_collision_object(key));
        };
        if let Ok(human) = self.world.human(actor) {
            if let Some(obj) = human
                .runtime
                .coll_objects
                .get(slot as usize)
                .and_then(Option::as_ref)
            {
                return Ok(Some(obj));
            }
        }
        Ok(self.world.resolve_dynamic_collision_object(key))
    }

    fn resolve_matrix(&mut self, matrix: DynamicCollisionMatrix) -> Result<[f32; 16], String> {
        self.world
            .resolve_dynamic_collision_matrix(self.arena, matrix)
    }
}

struct HumanGameInitPrefix {
    actor_frame_ref: FrameReferenceId,
    actor_frame: FrameKey,
    base_frame_key: Option<FrameKey>,
}

impl MissionLoadSession {
    /// GAME `0x574bd0` (RVA `0x174bd0`) `C_human::GameInit` over this session's
    /// live owners (`ActorWorld`, `ModelArena`, `DriverSceneOwner`,
    /// `GameCollision`, `GameInitLists`, `SoundTable`, `MissionCaches`,
    /// `GameDefinitionTables`, `IndicatorsState`, `ProfileAudioSettings`).
    pub fn human_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        is_player: bool,
    ) -> Result<HumanGameInitSessionReport, String> {
        self.human_game_init_admit(actor)?;

        // 1. Contiguous prefix (`C_actor::GameInit`, "base" lookup, scene detach,
        // DebustizeFrame, NoShadowFrame, motion/gameplay resets, 3x CreatePose/SetPose).
        let prefix = self.human_game_init_prefix(scene, actor)?;
        let actor_frame = prefix.actor_frame;

        // 2. Dynamic collision spheres (`CreateDynColls`, `0x575ca0`).
        let dyn_colls_inserted = self.human_init_dyn_colls(actor, &prefix)?;

        // 3. Five sound frames (`step_sound`, `weapon_sound`, `reload_sound`, `pump_sound`, `voice`).
        self.human_init_sounds(scene, actor, actor_frame, is_player)?;

        // 4. `C_ShotSkeleton::Init(frame)` (`0x5d6f80`).
        let skeleton_bones_found = self.human_init_shot_skeleton(actor, actor_frame)?;

        // 5. Optional `"notify"` child callback (`LS3D_CALLBACK_NOTE`).
        self.human_init_notify_callback(actor, actor_frame)?;

        // 6. Combat/stance scalars & `AddFrameForShadow`.
        let shadow_added = self.human_init_scalars_and_shadow(scene, actor, actor_frame)?;

        // 7. Weapon models (`weapon_model`, `weapon_model2`) & hand target frames.
        let weapon_models_created =
            self.human_init_weapon_models_and_hands(scene, actor, actor_frame)?;

        // 8. Fire-action reset, inventory reset, `ChangeWeaponModel`.
        self.human_init_inventory_and_weapon_model(scene, actor, actor_frame, is_player)?;

        // 9. `PoseValidate(true)` (`0x57a5f0`).
        {
            let mut pose_backend = SessionHumanPoseValidateBackend {
                arena: &mut self.arena,
            };
            let _ = pose_validate(Some(actor_frame), true, &mut pose_backend)?;
        }

        // 10. Ground probe (`TestLineV` excluding own dynamic collisions).
        self.human_init_ground_probe(actor)?;

        // 11. Lightness registration (`LightnessAdd(this, base_frame, 0, [0, 1, 0])`).
        let lightness_added = if let Some(base_key) = prefix.base_frame_key {
            lightness_add_live(
                &mut self.game_lists,
                Some(actor),
                Some(base_key),
                0,
                [0.0, 1.0, 0.0],
                &self.arena,
            )
        } else {
            false
        };

        // 12. Cutscene / `.tck` tail defaults.
        {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit tail: {error:?}"))?;
            human.runtime.cutscene_channel_0 = true;
            human.runtime.cutscene_blending = false;
            human.runtime.cutscene_blend = 1.0;
            human.runtime.tck_time = 0;
            human.runtime.tck_on = false;
        }

        Ok(HumanGameInitSessionReport {
            actor,
            is_player,
            dyn_colls_inserted,
            weapon_models_created,
            shadow_added,
            lightness_added,
            skeleton_bones_found,
        })
    }

    fn human_game_init_admit(&self, actor: ActorReferenceId) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world;
        let human = world
            .human(actor)
            .map_err(|error| format!("C_human::GameInit: {error:?}"))?;
        if human.runtime.game_init_entered {
            return Err("C_human::GameInit: already initialized".into());
        }
        world.base_game_init_admission(&self.arena, actor)?;
        Ok(())
    }

    fn human_game_init_prefix(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<HumanGameInitPrefix, String> {
        let (scene_detached, base_frame_key, poses) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let mut backend = SessionHumanPrefixBackend {
                world,
                arena: &mut self.arena,
                scene,
                base_frame_key: None,
                retained_for_detach: false,
                scene_detached: false,
                poses: [None; 3],
                pose_cursor: 0,
            };
            let prefix_result = game_init_through_pose_setup(&mut backend, actor);
            let scene_detached = backend.scene_detached;
            let base_frame_key = backend.base_frame_key;
            let poses = backend.poses;
            let retained_for_detach = backend.retained_for_detach;
            if let Err(error) = prefix_result {
                if retained_for_detach {
                    if let Some(frame_ref) = world.state(actor).ok().and_then(|state| state.frame) {
                        let _ = self.arena.release(FrameKey(frame_ref.identity()));
                    }
                }
                if scene_detached {
                    if let Some(frame_ref) = world.state(actor).ok().and_then(|state| state.frame) {
                        let key = FrameKey(frame_ref.identity());
                        if self.arena.scene_add_frame(scene, key).is_ok() {
                            let _ = self.arena.release(key);
                        }
                    }
                }
                if let Some(frame_ref) = world.state(actor).ok().and_then(|state| state.frame) {
                    let key = FrameKey(frame_ref.identity());
                    if self.arena.model(ModelKey(key)).is_ok() {
                        let _ = self.arena.reset_all_model_poses(ModelKey(key));
                    }
                }
                for pose in poses.into_iter().flatten() {
                    let _ = self.arena.release_pose(pose);
                }
                let _ = world.base_game_done(&mut self.arena, actor);
                return Err(format!("C_human::GameInit prefix: {error:?}"));
            }
            (scene_detached, base_frame_key, poses)
        };

        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world;
        let actor_frame_ref = world
            .state(actor)
            .map_err(|error| format!("C_human::GameInit state: {error:?}"))?
            .frame
            .ok_or("C_human::GameInit: missing actor frame")?;
        let human = world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit human_mut: {error:?}"))?;
        human.runtime.game_init_entered = true;
        human.runtime.scene_detached = scene_detached;
        human.runtime.base_frame_key = base_frame_key;
        human.runtime.poses = poses;
        Ok(HumanGameInitPrefix {
            actor_frame_ref,
            actor_frame: FrameKey(actor_frame_ref.identity()),
            base_frame_key,
        })
    }

    fn human_init_dyn_colls(
        &mut self,
        actor: ActorReferenceId,
        prefix: &HumanGameInitPrefix,
    ) -> Result<usize, String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world;
        let human = world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit CreateDynColls: {error:?}"))?;
        let arena = &mut self.arena;
        let active = create_dyn_colls(
            human,
            actor,
            prefix.actor_frame,
            Some(prefix.actor_frame_ref),
            prefix.base_frame_key,
            &mut self.collision,
            |key| arena.frame_world_position(key).unwrap_or([0.0; 3]),
        )
        .map_err(|error| format!("C_human::GameInit CreateDynColls: {error:?}"))?;
        if active {
            Ok(human
                .runtime
                .coll_objects
                .iter()
                .filter(|slot| slot.as_ref().is_some_and(|obj| obj.in_cell()))
                .count())
        } else {
            Ok(0)
        }
    }

    fn human_init_sounds(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        actor_frame: FrameKey,
        is_player: bool,
    ) -> Result<(), String> {
        let is_selected_player = is_player || self.game_inline.get_player() == Some(actor);
        let step_y = if is_selected_player { 1.5 } else { 0.1 };
        let step_sound = self.human_create_sound(scene, actor_frame, [0.0, step_y, 0.0], false)?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit step_sound: {error:?}"))?
            .runtime
            .step_sound = Some(step_sound);

        let weapon_sound = self.human_create_sound(scene, actor_frame, [0.0, 1.0, 0.0], false)?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit weapon_sound: {error:?}"))?
            .runtime
            .weapon_sound = Some(weapon_sound);

        let reload_sound = self.human_create_sound(scene, actor_frame, [0.0, 1.0, 0.0], false)?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit reload_sound: {error:?}"))?
            .runtime
            .reload_sound = Some(reload_sound);

        let pump_sound = self.human_create_sound(scene, actor_frame, [0.0, 1.0, 0.0], false)?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit pump_sound: {error:?}"))?
            .runtime
            .pump_sound = Some(pump_sound);

        let voice = self.human_create_sound(scene, actor_frame, [0.0, 1.7, 0.0], true)?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit voice: {error:?}"))?
            .runtime
            .voice = Some(voice);
        Ok(())
    }

    fn human_init_shot_skeleton(
        &mut self,
        actor: ActorReferenceId,
        actor_frame: FrameKey,
    ) -> Result<usize, String> {
        let arena = &self.arena;
        let human = self
            .loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit shot_skeleton: {error:?}"))?;
        Ok(human.runtime.shot_skeleton.init(|joint_name| {
            find_child_frame(
                arena,
                actor_frame,
                Some(joint_name.as_bytes()),
                ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .ok()
            .flatten()
        }))
    }

    fn human_init_notify_callback(
        &mut self,
        actor: ActorReferenceId,
        actor_frame: FrameKey,
    ) -> Result<(), String> {
        let notify = find_child_frame(
            &self.arena,
            actor_frame,
            Some(b"notify"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("C_human::GameInit FindChildFrame(notify): {error:?}"))?;
        if let Some(notify_key) = notify {
            self.arena
                .set_frame_callback(
                    notify_key,
                    Some(HUMAN_NOTIFY_CALLBACK_TOKEN),
                    LS3D_CALLBACK_NOTE,
                )
                .map_err(|error| format!("C_human::GameInit notify SetCallback: {error:?}"))?;
            self.loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit notify_frame: {error:?}"))?
                .runtime
                .notify_frame = Some(notify_key);
        }
        Ok(())
    }

    fn human_init_scalars_and_shadow(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        actor_frame: FrameKey,
    ) -> Result<bool, String> {
        {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit scalars: {error:?}"))?;
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:3348-3356.
            human.clear_resource(crate::human_actor::HumanResourceSlot::CustomAnimations);
            human.apply_do_aimed(false);
            human.set_fire_held(false);
            human.set_crouching(false);
            human.set_strike_index(0);
            human.set_weapon_kind(WEAPON_KIND_FISTS);
            human.runtime.ground_material = 0;
            human.set_tilt(0.5);
            human.runtime.tilt = 0.5;
            human.runtime.pose_flags = 0;
        }

        let shadow_frame = {
            let mut shadow_owners = SessionHumanShadowOwners {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene: Some(scene),
            };
            add_frame_for_shadow_live(
                &mut self.game_lists,
                Some(actor_frame),
                SHADOW_TYPE_HUMAN,
                SHADOW_TYPE_HUMAN,
                None,
                None,
                &mut shadow_owners,
            )?
        };
        let shadow_added = shadow_frame.is_some();
        if let Some(shadow_key) = shadow_frame {
            self.loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit shadow_frame: {error:?}"))?
                .runtime
                .shadow_frame = Some(shadow_key);
        }
        Ok(shadow_added)
    }

    fn human_init_weapon_models_and_hands(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        actor_frame: FrameKey,
    ) -> Result<usize, String> {
        let mut weapon_models_created = 0usize;
        let weapon_model = self
            .driver
            .create_model_frame(&mut self.arena, &self.resources, scene)
            .map_err(|error| {
                format!("C_human::GameInit CreateFrame(FRAME_MODEL) weapon_model: {error:?}")
            })?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit weapon_model: {error:?}"))?
            .runtime
            .weapon_model = Some(weapon_model);
        self.arena
            .set_frame_name(weapon_model.root(), Some(b"weapon"))
            .map_err(|error| format!("C_human::GameInit weapon_model SetName: {error:?}"))?;
        weapon_models_created += 1;

        let weapon_model2 = self
            .driver
            .create_model_frame(&mut self.arena, &self.resources, scene)
            .map_err(|error| {
                format!("C_human::GameInit CreateFrame(FRAME_MODEL) weapon_model2: {error:?}")
            })?;
        self.loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameInit weapon_model2: {error:?}"))?
            .runtime
            .weapon_model2 = Some(weapon_model2);
        self.arena
            .set_frame_name(weapon_model2.root(), Some(b"weapon"))
            .map_err(|error| format!("C_human::GameInit weapon_model2 SetName: {error:?}"))?;
        weapon_models_created += 1;

        let right_hand = match find_child_frame(
            &self.arena,
            actor_frame,
            Some(b"gun1"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("C_human::GameInit FindChildFrame(gun1): {error:?}"))?
        {
            Some(found) => Some(found),
            None => find_child_frame(
                &self.arena,
                actor_frame,
                Some(b"r_hand"),
                ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| format!("C_human::GameInit FindChildFrame(r_hand): {error:?}"))?,
        };
        let left_hand = match find_child_frame(
            &self.arena,
            actor_frame,
            Some(b"gun2"),
            ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("C_human::GameInit FindChildFrame(gun2): {error:?}"))?
        {
            Some(found) => Some(found),
            None => find_child_frame(
                &self.arena,
                actor_frame,
                Some(b"l_hand"),
                ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| format!("C_human::GameInit FindChildFrame(l_hand): {error:?}"))?,
        };
        {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit hands: {error:?}"))?;
            human.runtime.right_hand = right_hand;
            human.runtime.left_hand = left_hand;
            human.runtime.left_hand_target = None;
            human.runtime.right_hand_target = None;
        }
        if let Some(lh) = left_hand {
            let target = self
                .driver
                .create_target_frame(&mut self.arena, &self.resources, scene)
                .map_err(|error| {
                    format!("C_human::GameInit CreateFrame(FRAME_TARGET) left: {error:?}")
                })?;
            self.loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit left_hand_target: {error:?}"))?
                .runtime
                .left_hand_target = Some(target);
            self.arena
                .set_frame_position(target, [0.0, 0.0, 0.0])
                .map_err(|error| format!("C_human::GameInit left_hand_target SetPos: {error:?}"))?;
            self.arena
                .link_frame(target, Some(lh), 0)
                .map_err(|error| format!("C_human::GameInit left_hand_target LinkTo: {error:?}"))?;
            self.arena
                .update_frame(target)
                .map_err(|error| format!("C_human::GameInit left_hand_target Update: {error:?}"))?;
        }
        if let Some(rh) = right_hand {
            let target = self
                .driver
                .create_target_frame(&mut self.arena, &self.resources, scene)
                .map_err(|error| {
                    format!("C_human::GameInit CreateFrame(FRAME_TARGET) right: {error:?}")
                })?;
            self.loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit right_hand_target: {error:?}"))?
                .runtime
                .right_hand_target = Some(target);
            self.arena
                .set_frame_position(target, [0.0, 0.0, 0.0])
                .map_err(|error| {
                    format!("C_human::GameInit right_hand_target SetPos: {error:?}")
                })?;
            self.arena
                .link_frame(target, Some(rh), 0)
                .map_err(|error| {
                    format!("C_human::GameInit right_hand_target LinkTo: {error:?}")
                })?;
            self.arena.update_frame(target).map_err(|error| {
                format!("C_human::GameInit right_hand_target Update: {error:?}")
            })?;
        }
        Ok(weapon_models_created)
    }

    fn human_init_inventory_and_weapon_model(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        actor_frame: FrameKey,
        is_player: bool,
    ) -> Result<(), String> {
        let (is_entity, car_is_car, using_car_is_car, has_player_owner) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let vtable = world
                .state(actor)
                .map_err(|error| format!("C_human::GameInit state: {error:?}"))?
                .vtable;
            let (car, using_car) = {
                let human = world
                    .human_mut(actor)
                    .map_err(|error| format!("C_human::GameInit inventory: {error:?}"))?;
                human.apply_reset_weapon_effects();
                human.inventory_mut().reset_for_game_init();
                human.inventory_mut().set_can_have_big_weapon_true();
                (human.car(), human.using_car())
            };
            let car_is_car = car.is_some_and(|c| world.actor_type_word(c).ok() == Some(ACTOR_CAR));
            let using_car_is_car =
                using_car.is_some_and(|c| world.actor_type_word(c).ok() == Some(ACTOR_CAR));
            (
                vtable == ActorVtable::Entity,
                car_is_car,
                using_car_is_car,
                is_player && world.player(actor).is_ok(),
            )
        };

        let ctx = ChangeWeaponModelContext {
            is_player,
            is_entity,
            car_is_car,
            using_car_is_car,
            seat_is_left: false,
            is_night_mission: self.game_inline.night_mission(),
            ff_human_effects: false,
            num_game_items: self.definition_tables.item_count(),
        };
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("C_human::GameInit: no loaded mission actors")?
            .content
            .actors
            .world;
        if has_player_owner {
            let (human, player) = world
                .human_and_player_mut(actor)
                .map_err(|error| format!("C_human::GameInit human+player: {error:?}"))?;
            let mut backend = SessionChangeWeaponModelBackend {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene,
                caches: &mut self.caches,
                cache_memory: &mut self.cache_memory,
                installation: &self.installation,
                sound_table: &mut self.sound_table,
                definition_tables: &self.definition_tables,
                game_lists: &mut self.game_lists,
                game_inline: &self.game_inline,
                indicators: self.indicators.as_mut(),
                player: Some(player),
                actor_frame,
                carrying_box: human.carrying_box(),
                carrying_dead_body: human.carrying_dead_body(),
                car_is_car,
                seat: human.seat(),
                using_car_is_car,
            };
            backend.change(actor, human, ctx)?;
        } else {
            let human = world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit human: {error:?}"))?;
            let mut backend = SessionChangeWeaponModelBackend {
                arena: &mut self.arena,
                driver: &mut self.driver,
                resources: &self.resources,
                scene,
                caches: &mut self.caches,
                cache_memory: &mut self.cache_memory,
                installation: &self.installation,
                sound_table: &mut self.sound_table,
                definition_tables: &self.definition_tables,
                game_lists: &mut self.game_lists,
                game_inline: &self.game_inline,
                indicators: self.indicators.as_mut(),
                player: None,
                actor_frame,
                carrying_box: human.carrying_box(),
                carrying_dead_body: human.carrying_dead_body(),
                car_is_car,
                seat: human.seat(),
                using_car_is_car,
            };
            backend.change(actor, human, ctx)?;
        }
        Ok(())
    }

    fn human_init_ground_probe(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let (pos, own_keys, own_count) = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let pos = world
                .state(actor)
                .map_err(|error| format!("C_human::GameInit ground pos: {error:?}"))?
                .pos();
            let human = world
                .human(actor)
                .map_err(|error| format!("C_human::GameInit ground human: {error:?}"))?;
            let mut keys = [DynamicCollisionKey::Actor { actor, slot: 0 }; 2];
            let mut count = 0usize;
            for coll in human.runtime.coll_objects.iter().flatten() {
                keys[count] = coll.key();
                count += 1;
            }
            (pos, keys, count)
        };
        self.collision
            .dyn_set_next_coll_owner_mult(Some(&own_keys[..own_count]), 0);
        let request = CollisionLineRequest {
            origin: [pos[0], add(pos[1], 1.0), pos[2]],
            delta: [0.0, -5.0, 0.0],
            selector: DYNCOLLF_UPPER as i32,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: None,
        };
        let mut traversal = CollisionTraversalState::default();
        let hit = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let mut resolver = SessionHumanCollisionResolver {
                world,
                arena: &mut self.arena,
            };
            self.collision
                .test_line_v(&request, &mut outputs, &mut traversal, &mut resolver)
        };
        self.collision.dyn_set_next_coll_owner(None, 0);
        let hit = hit.map_err(|error| format!("C_human::GameInit TestLineV: {error:?}"))?;
        if let Some(hit) = hit {
            let mat = self.collision.hit_material(hit);
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_human::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            if let Some(ground) = outputs.point {
                world
                    .state_mut_inner(actor)
                    .map_err(|error| format!("C_human::GameInit write ground pos: {error:?}"))?
                    .set_pos(ground);
            }
            world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameInit write ground mat: {error:?}"))?
                .runtime
                .ground_material = mat;
        }
        Ok(())
    }

    /// GAME `0x5757c0` (RVA `0x1757c0`) `C_human::GameDone` over this session's
    /// live owners, releasing every dynamic collision, sound frame, pose,
    /// shadow item, lightness item, weapon model, hand target, and scene
    /// detachment cleanly with zero leaks.
    pub fn human_game_done_in_session(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let (actor_frame_opt, hand_clip_opt) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_human::GameDone: no loaded mission actors")?
                .content
                .actors
                .world;
            let human = world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameDone: {error:?}"))?;
            if !human.holds_game_init_state() {
                return Ok(());
            }
            let hand_clip = match human.game_init_fields_mut().hand_clip {
                HumanGameInitValue::Established(Some(clip_ref)) => {
                    human.game_init_fields_mut().hand_clip = HumanGameInitValue::Established(None);
                    Some(FrameKey(clip_ref.identity()))
                }
                _ => None,
            };
            let frame_opt = world
                .state(actor)
                .map_err(|error| format!("C_human::GameDone state: {error:?}"))?
                .frame
                .map(|f| FrameKey(f.identity()))
                .filter(|&k| self.arena.frame(k).is_ok());
            (frame_opt, hand_clip)
        };

        if let Some(clip) = hand_clip_opt {
            if self.arena.frame(clip).is_ok() {
                self.arena
                    .link_frame(clip, None, 0)
                    .map_err(|error| format!("C_human::GameDone hand_clip LinkTo: {error:?}"))?;
                self.arena
                    .release(clip)
                    .map_err(|error| format!("C_human::GameDone hand_clip Release: {error:?}"))?;
            }
        }

        self.release_dead_body_search(actor)?;

        // Base `C_actor::GameDone` (`0x4063e0`).
        self.loader
            .as_mut()
            .ok_or("C_human::GameDone: no loaded mission actors")?
            .content
            .actors
            .world
            .base_game_done(&mut self.arena, actor)?;

        // Lightness removal (`LightnessDel(base_frame)`).
        let base_frame_key = self
            .loader
            .as_mut()
            .ok_or("C_human::GameDone: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameDone base_frame: {error:?}"))?
            .runtime
            .base_frame_key
            .take();
        if let Some(base_key) = base_frame_key {
            let _ = lightness_del_live(&mut self.game_lists, base_key);
        }

        // Shadow removal (`DelFrameForShadow(frame, SHADOW_TYPE_HUMAN)`).
        self.remove_human_shadow(actor, actor_frame_opt)?;

        // `anim_machine.StopAnims()`.
        if let Some(actor_frame) = actor_frame_opt {
            if self.arena.model(ModelKey(actor_frame)).is_ok() {
                for channel in 0..8 {
                    let _ = self
                        .arena
                        .stop_original_model_animation(ModelKey(actor_frame), channel);
                }
            }
        }

        // Re-attach scene frame & drop the extra `GameInit` reference.
        let scene_detached = {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameDone: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameDone scene_detached: {error:?}"))?;
            let was_detached = human.runtime.scene_detached;
            human.runtime.scene_detached = false;
            was_detached
        };
        if scene_detached {
            if let Some(actor_frame) = actor_frame_opt {
                self.arena
                    .set_frame_on(actor_frame, 1)
                    .map_err(|error| format!("C_human::GameDone frame->SetOn(1): {error:?}"))?;
                if let Some(scene) = self.scene().ok().flatten() {
                    self.arena
                        .scene_add_frame(scene, actor_frame)
                        .map_err(|error| format!("C_human::GameDone scene->AddFrame: {error:?}"))?;
                    self.arena
                        .release(actor_frame)
                        .map_err(|error| format!("C_human::GameDone frame->Release: {error:?}"))?;
                }
            }
        }

        // Detach and release the 3 `I3D_pose` objects (`back1`, `back2`, `neck`).
        if let Some(actor_frame) = actor_frame_opt {
            if self.arena.model(ModelKey(actor_frame)).is_ok() {
                let _ = self
                    .arena
                    .reset_all_model_poses(ModelKey(actor_frame))
                    .map_err(|error| format!("C_human::GameDone SetPose(NULL): {error:?}"))?;
            }
        }
        let poses = {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameDone: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameDone poses: {error:?}"))?;
            let taken = human.runtime.poses;
            human.runtime.poses = [None; 3];
            let fields = human.game_init_fields_mut();
            fields.pose_back1 = HumanGameInitValue::Established(None);
            fields.pose_back2 = HumanGameInitValue::Established(None);
            fields.pose_neck = HumanGameInitValue::Established(None);
            taken
        };
        for pose_id in poses.into_iter().flatten() {
            self.arena
                .release_pose(pose_id)
                .map_err(|error| format!("C_human::GameDone pose->Release: {error:?}"))?;
        }

        // `EraseDynColls()` (`0x575ed0`).
        {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameDone: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameDone EraseDynColls: {error:?}"))?;
            let _ = erase_dyn_colls(human, &mut self.collision)
                .map_err(|error| format!("C_human::GameDone EraseDynColls: {error:?}"))?;
        }

        // Stop, unlink, and release all 5 sound frames.
        let sounds = {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameDone: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameDone sounds: {error:?}"))?;
            [
                human.runtime.step_sound.take(),
                human.runtime.weapon_sound.take(),
                human.runtime.reload_sound.take(),
                human.runtime.pump_sound.take(),
                human.runtime.voice.take(),
            ]
        };
        for sound in sounds.into_iter().flatten() {
            self.human_release_sound(sound)?;
        }

        // Clear `"notify"` callback.
        let notify_frame = self
            .loader
            .as_mut()
            .ok_or("C_human::GameDone: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameDone notify: {error:?}"))?
            .runtime
            .notify_frame
            .take();
        if let Some(notify_key) = notify_frame {
            if self.arena.frame(notify_key).is_ok() {
                self.arena
                    .set_frame_callback(notify_key, None, LS3D_CALLBACK_NOTE)
                    .map_err(|error| {
                        format!("C_human::GameDone notify SetCallback(NULL): {error:?}")
                    })?;
            }
        }

        // mafia-re 2a0d9f5 game/actors/C_human.cpp:3528-3549. Release
        // the creator reference. Only the last Release closes the model.
        let (left_target, right_target, target_e, target_n) = {
            let human = self
                .loader
                .as_mut()
                .ok_or("C_human::GameDone: no loaded mission actors")?
                .content
                .actors
                .world
                .human_mut(actor)
                .map_err(|error| format!("C_human::GameDone weapons: {error:?}"))?;
            self.arena
                .check_weapon_owner(actor, actor_frame_opt, human)?;
            if let Some(model) = human.runtime.weapon_model {
                for target in [
                    human.runtime.left_hand_target,
                    human.runtime.right_hand_target,
                ]
                .into_iter()
                .flatten()
                {
                    self.arena
                        .target_delete_frame(target, model.root())
                        .map_err(|error| format!("C_human::GameDone weapon target: {error:?}"))?;
                }
                self.arena.release_weapon_model(model).map_err(|error| {
                    format!("C_human::GameDone weapon_model Release: {error:?}")
                })?;
                human.runtime.weapon_model = None;
            }
            human.runtime.weapon_binding = None;
            self.gameplay_tick.weapon_visual.forget_human_weapon(actor);
            if let Some(model) = human.runtime.weapon_model2 {
                self.arena.release_weapon_model(model).map_err(|error| {
                    format!("C_human::GameDone weapon_model2 Release: {error:?}")
                })?;
                human.runtime.weapon_model2 = None;
            }
            let lt = human.runtime.left_hand_target.take();
            let rt = human.runtime.right_hand_target.take();
            human.runtime.right_hand = None;
            human.runtime.left_hand = None;
            human.runtime.cartridge_frame = None;
            human.runtime.shot_frame = None;
            human.runtime.strike_frames = [None; 4];
            human.runtime.num_strike_frames = 0;
            human.runtime.shot_skeleton.clear();
            human.runtime.game_init_entered = false;
            (lt, rt, human.target_e(), human.target_n())
        };

        if let Some(lt) = left_target {
            self.arena
                .link_frame(lt, None, 0)
                .map_err(|error| format!("C_human::GameDone left_hand_target LinkTo: {error:?}"))?;
            self.arena.release(lt).map_err(|error| {
                format!("C_human::GameDone left_hand_target Release: {error:?}")
            })?;
        }
        if let Some(rt) = right_target {
            self.arena.link_frame(rt, None, 0).map_err(|error| {
                format!("C_human::GameDone right_hand_target LinkTo: {error:?}")
            })?;
            self.arena.release(rt).map_err(|error| {
                format!("C_human::GameDone right_hand_target Release: {error:?}")
            })?;
        }

        // Re-link `target_e` / `target_n` back onto `frame` and disable them.
        if let Some(actor_frame) = actor_frame_opt {
            for target_ref in [target_e, target_n].into_iter().flatten() {
                let target_key = FrameKey(target_ref.identity());
                if self.arena.frame(target_key).is_ok() {
                    let _ = self.arena.set_frame_on(target_key, 0);
                    let _ = self.arena.link_frame(target_key, Some(actor_frame), 0);
                }
            }
        }

        // mafia-re 2a0d9f5 game/actors/C_human.cpp:3555-3563. The
        // human drops the names after restoring both target links.
        self.loader
            .as_mut()
            .ok_or("C_human::GameDone: no loaded mission actors")?
            .content
            .actors
            .world
            .human_mut(actor)
            .map_err(|error| format!("C_human::GameDone animations: {error:?}"))?
            .clear_resource(crate::human_actor::HumanResourceSlot::CustomAnimations);
        Ok(())
    }

    /// GAME `0x594060` (RVA `0x194060`) `C_player::GameInit` over this
    /// session's live owners: pre-human player setup (`alpha_base`, controls,
    /// turn/fade/timer reset), inherited `C_human::GameInit`, then post-human
    /// player setup (`inventory.SetMessages(true)`, `idle_anims = true`,
    /// horn reset, sniper mode off, indicator ammo/lives sync).
    pub fn player_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<PlayerGameInitSessionReport, String> {
        let alpha_base = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_player::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let player = world
                .player(actor)
                .map_err(|error| format!("C_player::GameInit: {error:?}"))?;
            if player.runtime.game_init_entered {
                return Err("C_player::GameInit: already initialized".into());
            }
            let frame_ref = world
                .state(actor)
                .map_err(|error| format!("C_player::GameInit state: {error:?}"))?
                .frame;
            if let Some(frame_ref) = frame_ref {
                let frame_key = FrameKey(frame_ref.identity());
                let base = find_child_frame(
                    &self.arena,
                    frame_key,
                    Some(b"base"),
                    ENUMF_ALL,
                    MAX_LOOKUP_VISITS,
                )
                .map_err(|error| format!("C_player::GameInit FindChildFrame(base): {error:?}"))?;
                base.filter(|&key| {
                    matches!(
                        self.arena.visual_type(key),
                        Some(VISUAL_SINGLEMESH | VISUAL_SINGLEMORPH)
                    )
                })
            } else {
                None
            }
        };

        // Pre-human player setup (`C_player.cpp:1176-1201`).
        self.loader
            .as_mut()
            .ok_or("C_player::GameInit: no loaded mission actors")?
            .content
            .actors
            .world
            .player_mut(actor)
            .map_err(|error| format!("C_player::GameInit player_mut: {error:?}"))?
            .apply_game_init_pre_human(alpha_base);

        // Inherited `C_human::GameInit` (`C_player.cpp:1202`).
        let human_report = self.human_game_init_in_session(scene, actor, true)?;

        // Post-human player tail (`C_player.cpp:1203-1206`) + sniper/HUD sync.
        let (alpha_objects_added, energy, max_energy, alive) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_player::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let has_frame = world
                .state(actor)
                .map_err(|error| format!("C_player::GameInit state: {error:?}"))?
                .frame
                .is_some();
            let (human, player) = world
                .human_and_player_mut(actor)
                .map_err(|error| format!("C_player::GameInit human+player: {error:?}"))?;
            player.apply_game_init_post_human_with_human(human);
            let _ = PlayerState::set_sniper_mode_off(human, false, has_frame, false);
            (
                player.runtime.alpha_objects.len(),
                human
                    .current_properties()
                    .float_component(HUMAN_PROPERTY_ENERGY),
                human.properties().float_component(HUMAN_PROPERTY_ENERGY),
                human.alive(),
            )
        };

        let indicators_updated = if let Some(ind) = self.indicators.as_mut() {
            if max_energy > 0.0 {
                let lives = PlayerState::player_hit_lives(energy, max_energy, alive);
                ind.player_set_lives(lives);
            }
            true
        } else {
            false
        };

        Ok(PlayerGameInitSessionReport {
            actor,
            human: human_report,
            alpha_objects_added,
            indicators_updated,
        })
    }

    /// GAME `0x594180` (RVA `0x194180`) `C_player::GameDone` over this session's
    /// live owners: stops and releases any live `horn_sound`, clears alpha
    /// object tracking, then calls [`Self::human_game_done_in_session`].
    pub fn player_game_done_in_session(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let horn_sound = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_player::GameDone: no loaded mission actors")?
                .content
                .actors
                .world;
            let player = world
                .player_mut(actor)
                .map_err(|error| format!("C_player::GameDone: {error:?}"))?;
            let _ = player.take_horn_sound_for_shutdown();
            player.runtime.alpha_objects.clear();
            player.runtime.alpha_base = None;
            player.runtime.game_init_entered = false;
            player.runtime.horn_sound.take()
        };
        if let Some(horn) = horn_sound {
            self.human_release_sound(horn)?;
        }
        self.human_game_done_in_session(actor)
    }

    /// Host disposal helper that walks all live Human, Player, and Entity
    /// actors holding `GameInit` state and tears each down cleanly via
    /// `entity_game_done_in_session` / `player_game_done_in_session` /
    /// `human_game_done_in_session` so every dynamic collision, using-object,
    /// weapon model, hand target, shadow item, lightness item, pose, sound
    /// frame, and alpha list is released with zero leaks.
    pub(crate) fn release_humans_players_entities_host(&mut self) -> Result<(), String> {
        let actors: Vec<(ActorVtable, ActorReferenceId)> = {
            let Some(loader) = self.loader.as_ref() else {
                return Ok(());
            };
            let world = &loader.content.actors.world;
            world
                .owned_actor_references()
                .filter_map(|actor| {
                    let state = world.state(actor).ok()?;
                    match state.vtable {
                        ActorVtable::Entity => {
                            let entity_live = world
                                .entity(actor)
                                .is_ok_and(|entity| entity.holds_game_init_state());
                            let human_live = world
                                .human(actor)
                                .is_ok_and(|human| human.holds_game_init_state());
                            (entity_live || human_live).then_some((ActorVtable::Entity, actor))
                        }
                        ActorVtable::Player => {
                            let player_live = world
                                .player(actor)
                                .is_ok_and(|player| player.holds_game_init_state());
                            let human_live = world
                                .human(actor)
                                .is_ok_and(|human| human.holds_game_init_state());
                            (player_live || human_live).then_some((ActorVtable::Player, actor))
                        }
                        ActorVtable::Human => {
                            let human_live = world
                                .human(actor)
                                .is_ok_and(|human| human.holds_game_init_state());
                            human_live.then_some((ActorVtable::Human, actor))
                        }
                        _ => None,
                    }
                })
                .collect()
        };

        for (vtable, actor) in actors {
            match vtable {
                ActorVtable::Entity => self.entity_game_done_in_session(actor)?,
                ActorVtable::Player => self.player_game_done_in_session(actor)?,
                ActorVtable::Human => self.human_game_done_in_session(actor)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn human_create_sound(
        &mut self,
        scene: SceneKey,
        parent: FrameKey,
        pos: [f32; 3],
        is_voice: bool,
    ) -> Result<SoundKey, String> {
        let sound = self
            .driver
            .create_sound_frame(&mut self.arena, &self.resources, scene)
            .map_err(|failure| {
                let mut detail = format!("CreateFrame(FRAME_SOUND): {:?}", failure.error);
                if let Some(frame) = failure.frame {
                    if let Err(error) = self.arena.release(frame.frame()) {
                        detail.push_str(&format!("; releasing its frame: {error:?}"));
                    }
                }
                detail
            })?;
        let setup = (|| -> Result<(), String> {
            let audio = self
                .arena
                .host_sound_backend()
                .map_err(|error| format!("sound host backend: {error:?}"))?
                .audio
                .clone();
            let id = self
                .arena
                .sound(sound)
                .map_err(|error| format!("sound frame: {error:?}"))?
                .audio_id()
                .clone();
            if is_voice {
                audio
                    .set_sound_looping(&id, false)
                    .map_err(|error| format!("voice SetLoop(false): {error}"))?;
            }
            self.arena
                .set_frame_on(sound.frame(), 0)
                .map_err(|error| format!("I3D_sound::SetOn(false): {error:?}"))?;
            audio
                .set_sound_playback(&id, false, false)
                .map_err(|error| format!("I3D_sound::SetOn(false): {error}"))?;
            self.arena
                .set_frame_position(sound.frame(), pos)
                .map_err(|error| format!("I3D_sound::SetPos: {error:?}"))?;
            self.arena
                .link_frame(sound.frame(), Some(parent), 0)
                .map_err(|error| format!("I3D_sound::LinkTo: {error:?}"))?;
            self.arena
                .update_frame(sound.frame())
                .map_err(|error| format!("I3D_sound::Update(frame): {error:?}"))?;
            audio
                .update_sound(&id)
                .map_err(|error| format!("I3D_sound::Update(audio): {error}"))?;
            if is_voice {
                audio
                    .set_sound_kind(&id, SoundKind::Point)
                    .map_err(|error| format!("voice SetSoundType: {error}"))?;
                audio
                    .set_sound_range(&id, [7.0, 15.0, 1.0, 0.0])
                    .map_err(|error| format!("voice SetRange: {error}"))?;
                audio
                    .set_sound_volume(&id, self.profile_audio.get_speech_volume())
                    .map_err(|error| format!("voice SetVolume: {error}"))?;
                audio
                    .set_sound_outside_volume(&id, 0.0)
                    .map_err(|error| format!("voice SetOutVol: {error}"))?;
            }
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = self.arena.link_frame(sound.frame(), None, 0);
            let _ = self.arena.release(sound.frame());
            return Err(error);
        }
        Ok(sound)
    }

    fn human_release_sound(&mut self, sound: SoundKey) -> Result<(), String> {
        if self.arena.frame(sound.frame()).is_err() {
            return Ok(());
        }
        self.arena
            .set_frame_on(sound.frame(), 0)
            .map_err(|error| format!("C_human::GameDone sound SetOn(0): {error:?}"))?;
        if let Ok(backend) = self.arena.host_sound_backend() {
            let audio = backend.audio.clone();
            if let Ok(sound_frame) = self.arena.sound(sound) {
                let id = sound_frame.audio_id().clone();
                let _ = audio.set_sound_playback(&id, false, false);
            }
        }
        self.arena
            .link_frame(sound.frame(), None, 0)
            .map_err(|error| format!("C_human::GameDone sound LinkTo(NULL): {error:?}"))?;
        self.arena
            .release(sound.frame())
            .map_err(|error| format!("C_human::GameDone sound Release: {error:?}"))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::game_collision::DynamicCollisionGrid;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::native_precision::Pc24PrecisionState;
    use crate::scene_projection::{SceneRenderBackend, NOT_INITIALIZED};

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-human-player-gi-{tag}-{}-{}",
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

    impl SceneRenderBackend for DummyDevice {
        fn render_scene(
            &mut self,
            _arena: &ModelArena,
            _scene: SceneKey,
        ) -> Result<u32, crate::model_loading::ModelError> {
            Ok(NOT_INITIALIZED)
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

    fn open_test_session(fixture: &TestFixture) -> (MissionLoadSession, SceneKey) {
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
            .collision
            .install_dynamic_grid_for_test(DynamicCollisionGrid {
                min_x: -100.0,
                min_z: -100.0,
                cell_size_x: 10.0,
                cell_size_z: 10.0,
                width: 20,
                height: 20,
            });
        let scene = session.scene().unwrap().unwrap();
        (session, scene)
    }

    pub(in crate::mission_load_session) fn attach_human_rig(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> ModelKey {
        let model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        let root = model.root();
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        session.arena.link_frame(root, Some(primary), 0).unwrap();
        session
            .arena
            .set_frame_position(root, [2.0, 0.0, 3.0])
            .unwrap();
        session.arena.update_frame(root).unwrap();

        for name in [
            b"base".as_slice(),
            b"back1",
            b"back2",
            b"neck",
            b"r_hand",
            b"l_hand",
            b"notify",
        ] {
            let child = session.arena.create_dummy_frame().unwrap();
            session.arena.set_frame_name(child, Some(name)).unwrap();
            session.arena.link_frame(child, Some(root), 0).unwrap();
            session.arena.add_frame(model, child).unwrap();
            session.arena.release(child).unwrap();
        }
        session.arena.scene_add_frame(scene, root).unwrap();
        session.arena.release(root).unwrap();

        let root_ref = session.arena.lookup_reference(root);
        let state = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        state.frame = Some(root_ref);
        model
    }

    #[test]
    fn report_defaults_construct_cleanly() {
        let human = HumanGameInitSessionReport::default();
        assert_eq!(human.actor, ActorReferenceId::from_existing(0));
        assert!(!human.is_player);
        assert_eq!(human.dyn_colls_inserted, 0);
        assert_eq!(human.weapon_models_created, 0);
        assert!(!human.shadow_added);
        assert!(!human.lightness_added);
        assert_eq!(human.skeleton_bones_found, 0);

        let player = PlayerGameInitSessionReport::default();
        assert_eq!(player.actor, ActorReferenceId::from_existing(0));
        assert_eq!(player.alpha_objects_added, 0);
        assert!(!player.indicators_updated);
    }

    #[test]
    fn human_game_init_and_done_round_trip_with_zero_leaks() {
        let fixture = TestFixture::new("human-roundtrip");
        let (mut session, scene) = open_test_session(&fixture);
        let actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(27);
        let _model = attach_human_rig(&mut session, scene, actor);
        let before = session.owned_counts().unwrap();

        let report = session
            .human_game_init_in_session(scene, actor, false)
            .unwrap();
        assert_eq!(report.actor, actor);
        assert!(!report.is_player);
        assert_eq!(report.dyn_colls_inserted, 2);
        assert_eq!(report.weapon_models_created, 2);
        assert_eq!(report.skeleton_bones_found, 5);

        let mid = session.owned_counts().unwrap();
        assert_eq!(mid.poses, 3);
        assert_eq!(mid.pose_faults, 0);
        assert_eq!(mid.collision_dynamic_objects, 2);
        assert_eq!(mid.driver_sound_frames, before.driver_sound_frames + 5);

        session.human_game_done_in_session(actor).unwrap();
        let after = session.owned_counts().unwrap();
        assert_eq!(after.poses, 0);
        assert_eq!(after.pose_faults, 0);
        assert_eq!(after.collision_dynamic_objects, 0);
        assert_eq!(after.driver_sound_frames, before.driver_sound_frames);
        assert_eq!(after.audio_sounds, before.audio_sounds);
        assert_eq!(after.live_frames, before.live_frames);
        assert!(session.game_lists.live_shadow_items.is_empty());
        assert!(session.game_lists.live_lightness.is_empty());
    }

    #[test]
    fn player_game_init_and_release_host_leave_zero_leaks() {
        let fixture = TestFixture::new("player-roundtrip");
        let (mut session, scene) = open_test_session(&fixture);
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let _model = attach_human_rig(&mut session, scene, player);
        let before = session.owned_counts().unwrap();

        let report = session.player_game_init_in_session(scene, player).unwrap();
        assert_eq!(report.actor, player);
        assert!(report.human.is_player);
        assert!(report.indicators_updated);
        assert_eq!(report.human.dyn_colls_inserted, 2);
        assert_eq!(report.human.weapon_models_created, 2);
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let human = world.human(player).unwrap();
            let ps = world.player(player).unwrap();
            assert!(human.idle_anims());
            assert!(human.inventory().messages());
            assert!(ps.runtime.game_init_entered);
            assert_eq!(ps.runtime.primary_controls, 0xffff);
        }
        assert_eq!(session.indicators.as_ref().unwrap().lives(), 100);

        session.release_humans_players_entities_host().unwrap();
        let after = session.owned_counts().unwrap();
        assert_eq!(after.poses, 0);
        assert_eq!(after.pose_faults, 0);
        assert_eq!(after.collision_dynamic_objects, 0);
        assert_eq!(after.driver_sound_frames, before.driver_sound_frames);
        assert_eq!(after.audio_sounds, before.audio_sounds);
        assert_eq!(after.live_frames, before.live_frames);
    }
}
