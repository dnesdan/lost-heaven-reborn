//! Camera scripts operate on G_Camera and on the mission's active camera.
//! These are separate selections in the original runtime.
#![forbid(unsafe_code)]

use super::{
    frame_key, scene_key, FrameReferenceId, GameCameraRuntime, GameInlineState, IndicatorsState,
    MissionLoadSession, SceneResources, ScriptPresentationWorld,
};
use crate::frame_camera::CameraKey;
use crate::game_camera_projection::GameCameraProjection;
use crate::native_precision::add;

// mafia-re 2a0d9f5 game/mission/C_program.cpp:5017-5033 and game/mission/game.cpp:7114-7124.
pub(super) fn lock(
    world: ScriptPresentationWorld<'_>,
    game: &mut GameInlineState,
    camera: &mut GameCameraRuntime,
    frame: Option<FrameReferenceId>,
) -> Result<(), String> {
    if let Some(reference) = frame {
        let target = frame_key(world.arena, reference)?;
        let position = world
            .arena
            .presentation_world_position(target)
            .map_err(|error| format!("CAMERA_LOCK position: {error:?}"))?;
        let direction = world
            .arena
            .frame_world_direction(target)
            .map_err(|error| format!("CAMERA_LOCK direction: {error:?}"))?;
        camera
            .lock_at(world.arena, position, direction)
            .map_err(|error| format!("G_Camera::LockAt: {error:?}"))?;
    }
    if game.get_init_frames() < 6 {
        let scene = scene_key(world.arena, world.scene)?;
        if let Some(active) = world
            .arena
            .scene_active_camera(scene)
            .map_err(|error| format!("SetCameraRotRepair active camera: {error:?}"))?
        {
            let rotation = world
                .arena
                .graph
                .frame_rotation(active.frame())
                .map_err(|error| format!("SetCameraRotRepair rotation: {error:?}"))?;
            game.remember_camera_rotation(rotation);
        }
    }
    recompute_lights(world, game)
}

// mafia-re 2a0d9f5 game/mission/game.cpp:5978-5985.
pub(super) fn recompute_lights(
    world: ScriptPresentationWorld<'_>,
    game: &mut GameInlineState,
) -> Result<(), String> {
    game.set_light_cache_time(-1);
    if game
        .light_cache()
        .is_some_and(|cache| !cache.lights.is_empty())
    {
        let scene = scene_key(world.arena, world.scene)?;
        MissionLoadSession::evaluate_light_cache(world.arena, game, scene, 0)?;
    }
    game.set_light_cache_time(-1);
    Ok(())
}

// mafia-re 2a0d9f5 game/ui/g_indicators.cpp:4832-4873. The HUD owns
// the layout. Before its first resize the selected scene's actual viewport
// supplies the dimensions available to this host.
pub(super) fn set_fov(
    world: ScriptPresentationWorld<'_>,
    resources: &SceneResources,
    indicators: Option<&mut IndicatorsState>,
    radians: f32,
) -> Result<(), String> {
    let scene = scene_key(world.arena, world.scene)?;
    let Some(camera) = world
        .arena
        .scene_active_camera(scene)
        .map_err(|error| format!("CAMERA_SETFOV camera: {error:?}"))?
    else {
        return Ok(());
    };
    let hud = indicators.ok_or("CAMERA_SETFOV: mafiaIndicators unavailable")?;
    let projection = GameCameraProjection {
        global_mode: hud.parhelia_layout().index() as u32,
        screen_flag_46f4: hud.parhelia_center(),
    };
    world
        .arena
        .camera_set_fov(camera, projection.fov(radians)?)
        .map_err(|error| format!("I3D_camera::SetFOV: {error:?}"))?;
    let [width, height] = hud.layout().0;
    let (width, height) = if width > 0.0 && height > 0.0 {
        (width, height as i32)
    } else {
        let [left, top, right, bottom] = resources
            .scene_viewport_rect(scene)
            .map_err(|error| format!("CAMERA_SETFOV viewport: {error:?}"))?;
        (
            GameCameraProjection::width_single(right.wrapping_sub(left)),
            bottom.wrapping_sub(top),
        )
    };
    world
        .arena
        .camera_set_aspect_ratio(camera, projection.aspect(width, height))
        .map_err(|error| format!("I3D_camera::SetAspectRatio: {error:?}"))
}

/// World-space eye and look-at point shared by render and audio.
type LockedPose = ([f32; 3], [f32; 3]);

impl MissionLoadSession {
    pub(in crate::mission_load_session) fn active_locked_camera_pose(
        &mut self,
    ) -> Result<Option<LockedPose>, String> {
        let Some(scene) = self
            .scene()
            .map_err(|error| format!("locked camera scene: {error:?}"))?
        else {
            return Ok(None);
        };
        let camera = self
            .arena
            .scene_active_camera(scene)
            .map_err(|error| format!("locked camera selection: {error:?}"))?;
        self.locked_camera_pose(camera)
    }

    // The existing game_mission_core camera warm-up consumes the saved
    // quaternion on init frame six. Do not start a second host clock.
    pub(super) fn repair_script_camera_rotation(&mut self) -> Result<(), String> {
        if self.game_inline.get_init_frames() != 6 || !self.game_inline.camera_rot_repair() {
            return Ok(());
        }
        let Some(scene) = self
            .scene()
            .map_err(|error| format!("camera repair scene: {error:?}"))?
        else {
            return Ok(());
        };
        let Some(active) = self
            .arena
            .scene_active_camera(scene)
            .map_err(|error| format!("camera repair active camera: {error:?}"))?
        else {
            return Ok(());
        };
        if let Some(rotation) = self.game_inline.take_camera_rotation() {
            self.arena
                .graph
                .assign_rotation(active.frame(), rotation)
                .map_err(|error| format!("camera repair SetRot: {error:?}"))?;
            self.arena
                .camera_update(active)
                .map_err(|error| format!("camera repair Update: {error:?}"))?;
        }
        Ok(())
    }

    /// The chase host must not write new transforms in CAMERA_C_LOCK. Read
    /// the actual frame for both rendering telemetry and the audio listener.
    pub(in crate::mission_load_session) fn locked_camera_pose(
        &mut self,
        active: Option<CameraKey>,
    ) -> Result<Option<LockedPose>, String> {
        if self.camera_runtime.mode() != crate::game_camera_begin::CAMERA_C_LOCK {
            return Ok(None);
        }
        let Some(camera) = active else {
            return Ok(None);
        };
        let pos = self
            .arena
            .presentation_world_position(camera.frame())
            .map_err(|error| format!("locked camera position: {error:?}"))?;
        let direction = self
            .arena
            .frame_world_direction(camera.frame())
            .map_err(|error| format!("locked camera direction: {error:?}"))?;
        Ok(Some((
            pos,
            std::array::from_fn(|index| add(pos[index], direction[index])),
        )))
    }
}
