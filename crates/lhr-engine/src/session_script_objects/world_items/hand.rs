//! C_program::Process 86/87, Game.exe RVA 0x6d3b0.
//! A hand prop is the script's live model. It is independent of the human's
//! inventory and weapon animation targets.
#![forbid(unsafe_code)]

use super::drop::PhysicalDrop;
use super::*;
use crate::original_program::ScriptHandAction;
use crate::ph_thing_state::ThingBox;

impl ObjectOwners<'_> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4306-4406.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session::script_objects) fn hand_model(
        &mut self,
        mut object: ScriptObjectWorld<'_>,
        vehicles: &mut ScriptVehicleOwners<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &mut GameInlineState,
        human: ActorReferenceId,
        frame: FrameReferenceId,
        action: ScriptHandAction,
    ) -> Result<(), String> {
        let arena = &mut *object.view.arena;
        let source = live_frame_key(arena, frame)?;
        if arena.state(source).map_err(frame_error)?.kind != FrameKind::Model {
            return Ok(());
        }
        if matches!(action, ScriptHandAction::Link { .. }) {
            save_placement(arena, &mut self.game_lists.frame_placements, source)?;
        }
        let hands = &object
            .view
            .actors
            .human(human)
            .map_err(|error| format!("hand model actor: {error:?}"))?
            .runtime;
        let (item_id, loaded, spare) = match action {
            ScriptHandAction::Link { left, keep_world } => {
                let hand = if left {
                    hands.left_hand
                } else {
                    hands.right_hand
                };
                let flags = if keep_world { I3DLINK_UPDMATRIX } else { 0 };
                arena.link_frame(source, hand, flags).map_err(frame_error)?;
                if !keep_world {
                    arena
                        .set_frame_position(source, [0.0; 3])
                        .map_err(frame_error)?;
                    arena
                        .set_frame_direction(source, [0.0, 0.0, 1.0], 0.0)
                        .map_err(frame_error)?;
                    arena.update_frame(source).map_err(frame_error)?;
                }
                return Ok(());
            }
            ScriptHandAction::Unlink {
                item_id,
                loaded,
                spare,
            } => {
                let parent = arena.links(source).map_err(frame_error)?.parent;
                if parent != hands.right_hand && parent != hands.left_hand {
                    return Ok(());
                }
                (item_id, loaded, spare)
            }
        };
        if self.world_items.interrupted.is_some() {
            return Err("interrupted world item owner".into());
        }
        // The signed comparison controls duplication. Only the later item
        // store narrows to ushort, which controls pickup and box semantics.
        let scene = scene_key(arena, object.view.scene)?;
        let copy = if item_id > 0 {
            Some(
                presentation
                    .driver
                    .create_model_frame(arena, presentation.resources, scene)
                    .map_err(frame_error)?,
            )
        } else {
            None
        };
        let item = GameItem::new(item_id as u16, loaded, spare);
        let mut retained = false;
        let publication = (|| {
            let root = place_in_sector(object.view.arena, scene, source, copy)?;
            // A negative word may still produce a nonzero item. Give its
            // pickup a reference of its own without taking the scene's.
            if copy.is_none() && item.id != 0 {
                object.view.arena.retain(source).map_err(frame_error)?;
                retained = true;
            }
            let drop = PhysicalDrop {
                root,
                item,
                body: ThingBox {
                    weight: 10.0,
                    velocity: [0.0, -0.11, 0.0],
                    friction: 0.45,
                },
                hit_sound: None,
            };
            self.publish_drop(&mut object, vehicles, presentation, game, scene, drop)
        })();
        let arena = object.view.arena;
        if let Some(model) = copy {
            if !matches!(publication, Ok(true)) {
                release_model(arena, model.root())?;
            } else if item.id == 0 {
                self.world_items
                    .box_copies
                    .push(arena.lookup_reference(model.root()));
            }
            // A native Init refusal still hides the source. A host failure
            // stops before this suffix, with the original hand link intact.
            publication?;
            arena.link_frame(source, None, 0).map_err(frame_error)?;
            arena.set_frame_on(source, 0).map_err(frame_error)?;
        } else {
            if retained && !matches!(publication, Ok(true)) {
                arena.release(source).map_err(frame_error)?;
            }
            publication?;
        }
        Ok(())
    }
}
