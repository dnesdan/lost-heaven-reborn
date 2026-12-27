//! PLAYER_LOCKCONTROLS uses C_game::GetPlayer, not the lookup world's
//! separate two-element array used for actor-name searches.
#![forbid(unsafe_code)]

use super::{RuntimeBackend, RuntimeError, RuntimeLookupWorld};
use crate::actor_world::ActorWorldError;
use crate::animation_blending::reset_machine;
use crate::frame_transform::FrameKey;
use crate::human_actor::{
    HumanState, HUMAN_ACTION_STEAL, HUMAN_ACTION_STEPS, HUMAN_VEHICLE_CAR_IN,
    HUMAN_VEHICLE_CAR_OUT, HUMAN_VEHICLE_CAR_THROWN_OUT, HUMAN_VEHICLE_RAILWAY_IN,
    HUMAN_VEHICLE_RAILWAY_OUT,
};
use crate::indicators::{INDF_MAP, INDF_THIEF};
use crate::model_loading::{ModelArena, ModelKey};

fn actor_error(error: ActorWorldError) -> RuntimeError {
    RuntimeError::Effect(format!("player controls owner: {error:?}"))
}

/// The represented player and HUD effects of LockControls (GAME RVA
/// 0x195f00), mafia-re 2a0d9f5 game/actors/C_player.cpp:1837-1891.
/// The live human's PersonAnim request remains an animation handoff.
pub(super) fn set(
    game: &mut impl RuntimeBackend,
    world: &mut impl RuntimeLookupWorld,
    locked: bool,
) -> Result<(), RuntimeError> {
    let Some(player) = game.script_player()? else {
        return Ok(());
    };
    let (actors, arena) = world.mission_actor_owners().map_err(RuntimeError::Effect)?;
    let (human, controls) = actors.human_and_player_mut(player).map_err(actor_error)?;
    controls.set_controls_locked(locked);
    if locked {
        let hud = game
            .script_indicators_mut()
            .ok_or(RuntimeError::Domain("player lock indicators unavailable"))?;
        hud.remove_flags(INDF_MAP);
        match human.action_state() {
            HUMAN_ACTION_STEAL => {
                // RemoveFlags only hides the bar. Can_UseCar initializes
                // its value on the next attempt.
                hud.remove_flags(INDF_THIEF);
                game.interrupt_player_theft(player, human, arena)
                    .map_err(RuntimeError::Effect)?;
                settle(human, arena)?;
            }
            1..=HUMAN_ACTION_STEPS => settle(human, arena)?,
            _ => {}
        }
    }

    // Both lock and unlock reread GetPlayer before Do_Breath. See
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:4518-4525.
    let player = game.script_player()?.ok_or(RuntimeError::Domain(
        "player unavailable after controls change",
    ))?;
    actors
        .human_mut(player)
        .map_err(actor_error)?
        .apply_do_breath();
    Ok(())
}

fn settle(human: &mut HumanState, arena: &mut ModelArena) -> Result<(), RuntimeError> {
    if matches!(
        human.vehicle_action(),
        HUMAN_VEHICLE_CAR_IN
            | HUMAN_VEHICLE_CAR_OUT
            | HUMAN_VEHICLE_CAR_THROWN_OUT
            | HUMAN_VEHICLE_RAILWAY_IN
            | HUMAN_VEHICLE_RAILWAY_OUT
    ) {
        return Err(RuntimeError::Domain(
            "player lock vehicle action unavailable",
        ));
    }
    human.set_vehicle_action(0);
    human.set_using_car(None);
    human.apply_force_can_working();
    if let Some(machine) = human.animation_machine.playback_mut() {
        reset_machine(machine);
    }
    if let Some(reference) = human.animation_machine.model() {
        let key = FrameKey(reference.identity());
        if arena.lookup_reference(key) != reference {
            return Err(RuntimeError::Domain("stale player animation model"));
        }
        // StopAnims (GAME RVA 0xe8e0) with the fallible live slot owner.
        for slot in 0..8 {
            arena
                .stop_original_model_animation(ModelKey(key), slot)
                .map_err(|error| {
                    RuntimeError::Effect(format!("player lock animation: {error:?}"))
                })?;
        }
    }
    human.runtime.velocity_ramp = 0.0;
    if human.crouching() && !human.carrying_box() && !human.carrying_dead_body() {
        return Err(RuntimeError::Domain(
            "player lock headroom probe unavailable",
        ));
    }
    // With no probe required the supplied headroom verdict is unread.
    human.apply_reset_actions(false);
    human.pose_null_rotate();
    Ok(())
}
