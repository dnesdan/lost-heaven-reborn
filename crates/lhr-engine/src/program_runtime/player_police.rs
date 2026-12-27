//! C_program police commands use the current mission's actor identities,
//! police records and AI logs at the instruction.
#![forbid(unsafe_code)]

use super::{
    read_game_clock, Process, ResetState, RuntimeBackend, RuntimeError, RuntimeLookupWorld,
};
use crate::actor_world::ActorWorldError;
use crate::human_actor::{ACTOR_CAR, ACTOR_PLAYER};

impl<B: RuntimeBackend> Process<'_, B> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:6158-6168.
    pub(super) fn force_arrest(&mut self, state: &ResetState) -> Result<(), RuntimeError> {
        let words = self.current_remaining_words(state)?;
        let &[Some(register), Some(on), Some(alert)] = words.as_slice() else {
            return Err(RuntimeError::Domain("force arrest parameters unavailable"));
        };
        if register < 0 || register as u32 >= *self.actor_count {
            return Ok(());
        }
        let Some(actor) = self.actor_register(register) else {
            return Ok(());
        };
        if self
            .backend
            .lookup_world()
            .and_then(|world| world.is_human(actor))
            .map_err(RuntimeError::Lookup)?
        {
            self.backend
                .police_manager_mut()
                .ok_or(RuntimeError::Domain("police manager unavailable"))?
                .apply_force_arrest_for_human(actor.identity(), on != 0, alert != 0);
        }
        Ok(())
    }
}

/// SetActive calls AddPerson once on the off-to-on transition. The two
/// incoming slots can hold a car followed by its driver. A mission transfer
/// binds the destination player before C_game has selected one.
/// mafia-re 2a0d9f5 game/ai/C_shvestky.cpp:778-785,803-817,1031-1054.
/// REA ev_1e66c3992e00, GAME 0x49b88b-0x49b8be and 0x49bac3-0x49bb0c.
pub(super) fn register_player(
    effects: &mut impl RuntimeBackend,
    world: &mut impl RuntimeLookupWorld,
) -> Result<(), String> {
    let player = effects
        .script_player()
        .map_err(|error| format!("police player: {error:?}"))?
        .or_else(|| effects.incoming_police_player());
    let actors = world.script_register_actors()?;
    let error = |err| format!("police player actor: {err:?}");
    let mut selected = player;
    if selected.is_none() {
        for id in actors.players.into_iter().flatten() {
            if actors.actor_type_word(id).map_err(error)? == ACTOR_PLAYER {
                selected = Some(id);
                break;
            }
        }
    }
    let Some(player) = selected else {
        return Ok(());
    };
    let police = effects
        .police_manager_mut()
        .ok_or("police manager unavailable")?;
    if !police.has_record_for_human(player.identity()) {
        let car = match actors.human(player).map_err(error)?.car() {
            Some(id) if actors.actor_type_word(id).map_err(error)? == ACTOR_CAR => {
                Some(id.identity())
            }
            _ => None,
        };
        police.add_person(player.identity(), car);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerPoliceQuery {
    RecentlySeen,
    PoliceItch,
}

fn actor_error(error: ActorWorldError) -> RuntimeError {
    RuntimeError::Effect(format!("police query actor: {error:?}"))
}

impl PlayerPoliceQuery {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:7011-7025,7454-7475.
    pub(super) fn read(
        self,
        effects: &mut impl RuntimeBackend,
        world: &mut impl RuntimeLookupWorld,
    ) -> Result<bool, RuntimeError> {
        let Some(player) = effects.script_player()? else {
            return Ok(false);
        };
        let (actors, _) = world.mission_actor_owners().map_err(RuntimeError::Effect)?;
        actors.state(player).map_err(actor_error)?;
        match self {
            Self::RecentlySeen => {
                // mafia-re 2a0d9f5 game/ai/jp_ai_prislusnici.cpp:1522-1535,
                // game/ai/jp_ai_actor_history.cpp:522-529. GetLog returns
                // the first matching entry. Both timestamps are unsigned.
                let now = read_game_clock(&effects.game_clock())?;
                let board = effects
                    .ai_police_mut()
                    .ok_or(RuntimeError::Domain("police board unavailable"))?;
                let seen = crate::police_bulletin::try_recent_sighting::<RuntimeError>(
                    now,
                    player,
                    board
                        .actions()
                        .iter()
                        .map(|a| (a.suspect, a.members.as_slice())),
                    |member, suspect| {
                        let officer = actors.entity(member).map_err(actor_error)?;
                        let logs = &officer.game_init_state().logs.logs;
                        Ok(logs
                            .iter()
                            .find(|log| log.character == Some(suspect))
                            .map(|log| log.seen_time))
                    },
                )?;
                Ok(seen
                    || board
                        .patrol_action
                        .as_ref()
                        .is_some_and(|action| action.recently_seen(player, now)))
            }
            Self::PoliceItch => {
                // mafia-re 2a0d9f5 game/ai/C_shvestky.cpp:1454-1469,1484-1492
                // and game/ai/jp_ai_prislusnici.cpp:1558-1561.
                let police = effects
                    .police_manager()
                    .ok_or(RuntimeError::Domain("police manager unavailable"))?;
                let mut living = 0usize;
                for &actor in police.pursuing_actors(player.identity()).iter().rev() {
                    if !actors.actor_dead(actor).map_err(actor_error)? {
                        living += 1;
                    }
                }
                if living != 0 {
                    Ok(!police.nevi_for_human(player.identity()))
                } else {
                    let watched = police.has_record_for_human(player.identity());
                    let lost = police.nevi_for_human(player.identity());
                    let board = effects
                        .ai_police_mut()
                        .ok_or(RuntimeError::Domain("police board unavailable"))?;
                    if watched
                        && board
                            .patrol_action
                            .as_ref()
                            .is_some_and(|a| a.pursuing(player))
                    {
                        Ok(!lost)
                    } else {
                        Ok(board.on_duty() != 0)
                    }
                }
            }
        }
    }
}
