//! Session-owned side effects of FRM_SETON.
#![forbid(unsafe_code)]

use super::{
    scene_key, world_items, FrameReferenceId, GameInlineState, ObjectOwners, PresentationOwners,
};
use crate::actor_world::{get_frame_actor, live_frame_key, ActorWorld};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_camera_begin::CAMERA_C_CHASE;
use crate::game_camera_runtime::GameCameraRuntime;
use crate::game_housekeeping::{add_frame_for_shadow_live, del_frame_for_shadow_live};
use crate::game_track_resources::TrackFrameHandle;
use crate::human_actor::{ACTOR_CAR, ACTOR_ENTITY, ACTOR_PLAYER};
use crate::mission_load_session::human_player_game_init::{
    SessionHumanShadowOwners, SHADOW_TYPE_HUMAN,
};
use crate::original_program::RuntimeLookupWorld;
use crate::script_scheduler::ActorReferenceId;

fn detail(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

fn chase_camera_car(
    world: &ActorWorld,
    actor: Option<ActorReferenceId>,
    game: &GameInlineState,
    camera: &GameCameraRuntime,
) -> Result<bool, String> {
    let Some(actor) = actor else { return Ok(false) };
    if world.actor_type_word(actor).map_err(detail)? != ACTOR_CAR {
        return Ok(false);
    }
    let Some(player) = game.get_player() else {
        return Ok(false);
    };
    Ok(
        world.human(player).map_err(detail)?.car() == Some(actor)
            && camera.mode() == CAMERA_C_CHASE,
    )
}

impl ObjectOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:3334-3387 and
    // game/mission/game.cpp:3686-3731,3766-3798,4513-4534,4857-4863.
    pub(in crate::mission_load_session) fn switch_frame(
        &mut self,
        world: &mut dyn RuntimeLookupWorld,
        frame: FrameReferenceId,
        on: bool,
        game: &GameInlineState,
        camera: &GameCameraRuntime,
        presentation: &mut PresentationOwners<'_>,
    ) -> Result<(), String> {
        let view = world.presentation_owners()?;
        let key = live_frame_key(view.arena, frame)?;
        if view.arena.state(key).map_err(detail)?.kind == FrameKind::Sound {
            return world.set_frame_on(frame, on).map(|_| ()).map_err(detail);
        }
        let slot = get_frame_actor(view.arena, key)?;
        if let (true, Some(slot)) = (on, slot) {
            let actor = view.arena.actor_data_record(slot).map_err(detail)?;
            if chase_camera_car(view.actors, actor, game, camera)? {
                return Ok(());
            }
        }
        world_items::save_placement(view.arena, &mut self.game_lists.frame_placements, key)?;
        world.set_frame_on(frame, on).map_err(detail)?;

        let view = world.presentation_owners()?;
        if !on {
            for projector in self.projectors.iter().rev() {
                if projector.hit_frame == Some(TrackFrameHandle(key.0)) {
                    let model = projector
                        .frame
                        .ok_or("matching track projector has no frame")?;
                    view.arena
                        .set_frame_on(FrameKey(model.0), 0)
                        .map_err(detail)?;
                }
            }
        }
        // GetFrameActor returns a slot. Read its actor again after the switch.
        let Some(slot) = slot else { return Ok(()) };
        let Some(actor) = view.arena.actor_data_record(slot).map_err(detail)? else {
            return Ok(());
        };
        // The separate vehicle simulation does not expose a live
        // C_actor::Tick(1) / C_car::Update call at this boundary.
        if !matches!(
            view.actors.actor_type_word(actor).map_err(detail)?,
            ACTOR_PLAYER | ACTOR_ENTITY
        ) {
            return Ok(());
        }
        if view.actors.state(actor).map_err(detail)?.frame_id() != Some(frame) {
            return Err(format!(
                "human {actor:?} does not own switched frame {frame:?}"
            ));
        }
        let human = view.actors.human_mut(actor).map_err(detail)?;
        if on && human.car().is_some() {
            return Ok(());
        }
        let scene = scene_key(view.arena, view.scene)?;
        let mut owners = SessionHumanShadowOwners {
            arena: view.arena,
            driver: presentation.driver,
            resources: presentation.resources,
            scene: Some(scene),
        };
        if on {
            human.runtime.shadow_frame = add_frame_for_shadow_live(
                self.game_lists,
                Some(key),
                SHADOW_TYPE_HUMAN,
                SHADOW_TYPE_HUMAN,
                None,
                None,
                &mut owners,
            )?;
        } else {
            del_frame_for_shadow_live(self.game_lists, key, SHADOW_TYPE_HUMAN, &mut owners)?;
            // The session must not retain the released model key.
            human.runtime.shadow_frame = None;
        }
        Ok(())
    }
}
