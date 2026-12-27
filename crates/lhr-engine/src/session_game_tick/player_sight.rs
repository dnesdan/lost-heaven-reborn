//! The reticle is drawn at the projection centre. Keep the last published
//! line of sight, including recoil, camera collision and spring motion. A
//! simultaneous turn and shot share a single updated pose. This host policy
//! uses binary32 world coordinates, as does the viewport projection.
#![forbid(unsafe_code)]
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::mission_load_session::game_tick) struct PlayerView {
    eye: Vec3,
    forward: Vec3,
}

impl PlayerView {
    pub(in crate::mission_load_session::game_tick) fn new(
        eye: [f32; 3],
        target: [f32; 3],
    ) -> Option<Self> {
        let eye = Vec3::from_array(eye);
        let forward = (Vec3::from_array(target) - eye).try_normalize()?;
        Some(Self { eye, forward })
    }

    /// Retain the exact screen ray but discard its portion behind the
    /// shooter. A passerby between the chase camera and the player's back
    /// must never become the target of an outgoing shot.
    fn clipped(self, shoulder: Vec3) -> Self {
        let depth = (shoulder - self.eye).dot(self.forward).max(0.0);
        Self {
            eye: self.eye + self.forward * depth,
            ..self
        }
    }

    pub(super) fn ray(self) -> ([f32; 3], [f32; 3]) {
        (self.eye.to_array(), self.forward.to_array())
    }
}

impl GameplaySessionState {
    /// World-space origin and unit direction through the last reported
    /// viewport centre, absent until a valid camera has been presented.
    pub fn camera_ray(&self) -> Option<([f32; 3], [f32; 3])> {
        self.last_view.map(PlayerView::ray)
    }

    pub(super) fn shooting_line(&self, player: [f32; 3], yaw: f32) -> ([f32; 3], [f32; 3]) {
        let y = if self.crouching {
            CROUCH_CAMERA_Y_OFFSET_M
        } else {
            0.0
        };
        let shoulder = Vec3::from_array(player) + Vec3::Y * (1.35 + y);
        if let Some(view) = self.last_view {
            return view.clipped(shoulder).ray();
        }
        // Direct input during initialization has no preceding camera.
        let pitch = finite_or_zero(self.camera_pitch - self.combat.recoil_pitch_rad)
            .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
        let (sin_p, cos_p) = pitch.sin_cos();
        let (sin_y, cos_y) = yaw.sin_cos();
        (
            shoulder.to_array(),
            sanitize_direction([sin_y * cos_p, -sin_p, cos_y * cos_p]),
        )
    }
}

impl MissionLoadSession {
    /// Choose a point of convergence for the hand. This query has no
    /// ballistic side effects. In particular it never rolls the half-pass
    /// bit, consumes a detector or delivers a hit. The actual shot from
    /// the muzzle performs those operations once, even at point blank.
    pub(super) fn sight_contact(
        &mut self,
        cars: &[FrameKey],
        sight: [f32; 3],
        limit: [f32; 3],
    ) -> Result<Option<[f32; 3]>, String> {
        use crate::collision_queries::{COLF2_SHOT_PASS, COLF2_SHOT_PASS_HALF};
        let opaque = self.first_attack_obstruction(
            cars,
            sight,
            limit,
            COLF2_SHOT_PASS | COLF2_SHOT_PASS_HALF,
        );
        let wall = opaque.map(|hit| hit.point);
        Ok(self
            .dynamic_shot_point(sight, wall.unwrap_or(limit))?
            .or(wall))
    }
}
