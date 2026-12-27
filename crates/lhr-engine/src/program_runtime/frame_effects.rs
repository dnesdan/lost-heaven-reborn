//! Frame operations that must finish before the VM advances its instruction.
#![forbid(unsafe_code)]

use super::super::ScriptPresentationWorld;
use crate::actor_world::live_frame_key;
use crate::frame_transform::FrameKind;
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::FrameReferenceId;

// mafia-re 2a0d9f5 game/mission/C_program.cpp:6690-6712. SetPos is local.
// Update can affect the hierarchy. Only consult the selected scene after
// Update, and only for a root or a direct sector child.
pub(super) fn set_position(
    world: ScriptPresentationWorld<'_>,
    frame: FrameReferenceId,
    pos_bits: [u32; 3],
) -> Result<(), String> {
    let arena = world.arena;
    let key = live_frame_key(arena, frame).map_err(|why| format!("FRM_SETPOS: {why}"))?;
    let error = |why| format!("FRM_SETPOS {frame:?}: {why:?}");
    arena
        .set_frame_position(key, pos_bits.map(f32::from_bits))
        .map_err(error)?;
    arena.update_frame(key).map_err(error)?;
    if let Some(parent) = arena.links(key).map_err(error)?.parent {
        if arena.state(parent).map_err(error)?.kind != FrameKind::Sector {
            return Ok(());
        }
    }
    let scene =
        live_frame_key(arena, world.scene).map_err(|why| format!("FRM_SETPOS scene: {why}"))?;
    arena
        .scene_set_frame_sector(SceneKey(scene), key)
        .map_err(error)?;
    Ok(())
}
