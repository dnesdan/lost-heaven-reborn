//! Detector actions, scripted characters and world items share the host's on-foot interaction and prompt.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, MissionLoadSession};
use crate::actor_world::{ActorProgramKind, ACTSTATE_INACTIVE};
use crate::frame_transform::FrameKey;
use crate::native_transform::vector_set_normalized;
use crate::using_object::{
    UsingObjectId, UsingObjectMatrix, USING_ACTION_MOVE_DEAD_BODY, USING_ACTION_SEARCH_DEAD_BODY,
};

pub(super) enum RegisteredUse {
    Detector(ActorReferenceId, i32),
    Entity(ActorReferenceId, i32),
    Body(super::dead_body::BodySearch),
    Item(ActorReferenceId, UsingObjectId),
    Box(ActorReferenceId, UsingObjectId),
}

impl MissionLoadSession {
    /// Host selection of one action for E. The original pickup menu can
    /// present several choices. Take the nearest eligible entry and
    /// resolve ties in reverse registration order.
    pub(super) fn registered_use_target(&mut self) -> Option<RegisteredUse> {
        let tick = &self.gameplay_tick;
        if self.using_object.objects().is_empty()
            || tick.in_car.is_some()
            || tick.in_tram.is_some()
            || tick.lockpick.is_some()
            || tick.combat.game_over
            || tick.championship.active
            || tick.race_grid.is_some()
            || self.script_menu.is_open()
        {
            return None;
        }
        let player = self.resolve_gameplay_player_actor()?;
        let frame = self.resolve_live_actor_frame(player)?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let human = world.human(player).ok()?;
        if world.state(player).ok()?.get_dead()
            || world.player(player).ok()?.controls_locked()
            || human.car().is_some()
            || human.carrying_dead_body()
        {
            return None;
        }

        // mafia-re 2a0d9f5 game/actors/C_player.cpp:1268-1281,1323-1331.
        // This runs inside the gameplay PC24 scope. Keep the f32 offset
        // operations separate, adding .9 to the offset before translation.
        let dir = vector_set_normalized(self.arena.frame_world_direction(frame).ok()?);
        let pos = self.arena.frame_world_position(frame).ok()?;
        let probe = [
            pos[0] + dir[0] * 0.8,
            pos[1] + (dir[1] * 0.8 + 0.9),
            pos[2] + dir[2] * 0.8,
        ];
        let parent = self
            .arena
            .links(frame)
            .ok()?
            .parent
            .map(|p| self.arena.lookup_reference(p));

        // mafia-re 2a0d9f5 game/tools.cpp:344-387. CreateUO has no
        // transform matrix. Entity buttons follow their live frame.
        let mut nearest = None;
        let mut best = f32::INFINITY;
        for entry in self.using_object.objects().iter().rev() {
            let body;
            let (object, target) = match entry.object {
                UsingObjectId::Detector(actor) => {
                    let Ok(detector) = world.detector(actor) else {
                        continue;
                    };
                    let Some(object) = detector.using_object.as_ref() else {
                        continue;
                    };
                    if !detector.wait_for_use
                        || !tick.mission_scripts.is_waiting_for_use(actor)
                        || !world
                            .state(actor)
                            .is_ok_and(|base| base.act_state() == ACTSTATE_INACTIVE)
                        || tick
                            .mission_scripts
                            .is_actor_paused(actor, ActorProgramKind::Detector)
                    {
                        continue;
                    }
                    (
                        object,
                        RegisteredUse::Detector(actor, object.item.ammo_loaded),
                    )
                }
                UsingObjectId::Entity(actor) => {
                    let Ok(entity) = world.entity(actor) else {
                        continue;
                    };
                    let Some(object) = entity.game_init_state().using_object.as_ref() else {
                        continue;
                    };
                    let action = object.item.ammo_loaded;
                    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1332-1355.
                    // Neither body action goes to the program's event handler.
                    if matches!(
                        action,
                        USING_ACTION_MOVE_DEAD_BODY | USING_ACTION_SEARCH_DEAD_BODY
                    ) || object.actor != Some(actor)
                        || object.frame != entry.frame
                        || object.flags != entry.flags
                        || !world
                            .state(actor)
                            .is_ok_and(|base| !base.get_dead() && base.frame == object.frame)
                        || tick
                            .mission_scripts
                            .is_actor_paused(actor, ActorProgramKind::Entity)
                    {
                        continue;
                    }
                    (object, RegisteredUse::Entity(actor, action))
                }
                UsingObjectId::DeadBodySearch { .. } => {
                    let Some((record, choice)) = self.registered_body_search(player, entry) else {
                        continue;
                    };
                    body = record;
                    (&body, RegisteredUse::Body(choice))
                }
                id @ (UsingObjectId::ItemFrame(_) | UsingObjectId::DroppedWeapon(_)) => {
                    let Some(object) = self.registered_world_item(entry) else {
                        continue;
                    };
                    (object, RegisteredUse::Item(player, id))
                }
                id @ (UsingObjectId::BoxPlacement(_) | UsingObjectId::BoxDestination(_)) => {
                    if human.runtime.right_hand.is_none()
                        || human.carrying_box() != matches!(id, UsingObjectId::BoxDestination(_))
                    {
                        continue;
                    }
                    let Some(object) = self.registered_box_action(entry) else {
                        continue;
                    };
                    (object, RegisteredUse::Box(player, id))
                }
                _ => continue,
            };
            if self
                .using_object
                .invalid_items()
                .contains(&(object.item.ammo_loaded as u32))
                || (object.sector.is_some() && object.sector != parent)
            {
                continue;
            }
            let radius_sq = object.radius_sq;
            let position = object.pos;
            let point = match object.matrix {
                None => position,
                Some(UsingObjectMatrix::FrameWorld(reference)) => {
                    let key = FrameKey(reference.identity());
                    if self.arena.lookup_reference(key) != reference {
                        continue;
                    }
                    let Ok(matrix) = self.arena.world_matrix(key) else {
                        continue;
                    };
                    let Ok(point) = matrix.try_transform_point(position) else {
                        continue;
                    };
                    point
                }
            };
            let dy = point[1] - probe[1];
            let dx = point[0] - probe[0];
            let dz = point[2] - probe[2];
            let distance = dx * dx + dz * dz;
            if dy * dy < 2.25 && distance <= radius_sq && distance < best {
                nearest = Some(target);
                best = distance;
            }
        }
        nearest
    }

    pub(super) fn use_entity_button(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        use crate::mission_load_session::entity_game_init::EVENT_USE_AB;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("entity use requires a live mission")?
            .content
            .actors
            .world;
        // The text ID is presentation data. The event is always USE_AB.
        // SetEvent owns activation and can decline a nested event.
        world
            .program_set_event(
                actor,
                EVENT_USE_AB,
                Some(self.game_inline.act_state_changed_mut()),
            )
            .map_err(|e| format!("entity use {actor:?}: {e:?}"))?;
        Ok(())
    }
}
