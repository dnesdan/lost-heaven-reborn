//! Camera ownership across script locks and mission teardown.
//! mafia-re 2a0d9f5 game/camera/g_camera.cpp:221-226,1383-1397,1433-1468.
#![forbid(unsafe_code)]

use super::{
    CameraRuntimeError, GameCameraRuntime, ModelArena, ModelError, CAMERA_C_LOCK, OFF_MODE_CHANGED,
};
use crate::frame_camera::CameraError;
use crate::game_camera_begin::{self, UnlockOutcome};

#[derive(Clone, Copy, Debug)]
pub(super) struct SavedMode {
    mode: u32,
    fov: f32,
    range: [f32; 2],
}

impl GameCameraRuntime {
    fn push_mode(&mut self, arena: &ModelArena) -> Result<(), CameraRuntimeError> {
        if let Some(key) = self.camera_key {
            let missing = || ModelError::from(CameraError::IncompleteProjection(key));
            self.saved_modes.push(SavedMode {
                mode: self.mode(),
                fov: arena.camera_fov(key)?.ok_or_else(missing)?,
                range: arena.camera_clip_range(key)?.ok_or_else(missing)?,
            });
        }
        Ok(())
    }

    fn pop_mode(&mut self, arena: &mut ModelArena, clear: bool) -> Result<(), CameraRuntimeError> {
        if let Some(saved) = self.saved_modes.last().copied() {
            self.set_mode(arena, saved.mode, true)?;
            if let Some(key) = self.camera_key {
                arena.camera_set_fov(key, saved.fov)?;
                arena.camera_set_range(key, saved.range[0], saved.range[1])?;
                arena.camera_update(key)?;
            }
            if clear {
                self.raw[OFF_MODE_CHANGED] = 0;
            }
            self.saved_modes.pop();
        }
        Ok(())
    }

    pub(crate) fn lock_at(
        &mut self,
        arena: &mut ModelArena,
        position: [f32; 3],
        direction: [f32; 3],
    ) -> Result<(), CameraRuntimeError> {
        if self.mode() != CAMERA_C_LOCK {
            self.push_mode(arena)?;
            self.set_mode(arena, CAMERA_C_LOCK, true)?;
        }
        if let Some(key) = self.camera_key {
            arena.camera_set_position(key, position)?;
            arena.camera_set_direction(key, direction, 0.0)?;
            arena.camera_update(key)?;
        }
        Ok(())
    }

    pub(crate) fn unlock(
        &mut self,
        arena: &mut ModelArena,
        clear: bool,
    ) -> Result<(), CameraRuntimeError> {
        if let UnlockOutcome::PopPending { clear } = game_camera_begin::unlock(&self.raw, clear)? {
            self.pop_mode(arena, clear)?;
        }
        Ok(())
    }

    pub(crate) fn game_done(&mut self, arena: &mut ModelArena) -> Result<(), CameraRuntimeError> {
        while !self.saved_modes.is_empty() {
            self.pop_mode(arena, false)?;
        }
        Ok(())
    }
}
