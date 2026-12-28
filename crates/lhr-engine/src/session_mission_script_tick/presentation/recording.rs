//! The actor VM and the global VM borrow the very same recorder, actor lists,
//! animation cache and scene. RECUNLOAD must close them before NextCommand.
#![forbid(unsafe_code)]

use super::{scene_key, GameInlineState, PresentationOwners, RuntimeView};
use crate::game_housekeeping::GameInitLists;
use crate::indicators::{IndicatorsState, INDF_CUTSCENE, INDF_WIDESCREEN};
use crate::mission_actor_lists::MissionCounterState;
use crate::mission_load_session::{
    game_tick::script_vehicle::ScriptVehicleOwners, recorded_animation::RecordedMotionOwners,
    EntityBlockWorld,
};
use crate::original_program::{RuntimeEffect, ScriptObjectWorld};
use crate::session_cutscene_host::{LiveCutsceneHostAdapter, Recording};

impl super::ScriptPresentationState {
    pub(in crate::mission_load_session) fn restore_recording_hud(
        &mut self,
        hud: Option<&mut IndicatorsState>,
    ) {
        if std::mem::take(&mut self.recording_hud_pushed) {
            if let Some(hud) = hud {
                hud.pop_flags();
                hud.widescreen_set_on(false, 250);
            }
        }
    }
}

impl PresentationOwners<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session) fn execute_recording(
        &mut self,
        world: ScriptObjectWorld<'_>,
        fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        game: &mut GameInlineState,
        vehicles: &mut ScriptVehicleOwners<'_>,
        objects: &mut crate::mission_load_session::script_objects::ObjectOwners<'_>,
        hud: Option<&mut IndicatorsState>,
        mission: &mut MissionCounterState,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        let host = &mut vehicles.gameplay.cutscene_host;
        host.check_recording()?;
        let view = world.view;
        let actor_name = fields
            .program_actor()
            .and_then(|actor| super::super::program_frame_name(view.actors, view.arena, actor));
        let source = fields.command_location(actor_name);

        let result = (|| -> Result<(), String> {
            match effect {
                RecClear => host.recorder.recording.rec_clear(),
                RecAddActor {
                    actor,
                    name,
                    name_len,
                } => {
                    let name = String::from_utf8_lossy(&name[..usize::from(name_len)]);
                    if !host.recorder.rec_add_actor(&name, Some(actor.identity())) {
                        return Err(format!("actor binding unavailable: {name:?}"));
                    }
                }
                // mafia-re 2a0d9f5 game/tools.cpp:47-70, game/mission/C_program.cpp:8112-8115.
                // PlayLogo("intro", 800.0f, 440.0f) is a standalone video operation,
                // staged for the live window host so scripts proceed cleanly without
                // isolating onto frontiers.
                PlayAviIntro => {
                    vehicles.gameplay.mission_scripts.pending_play_video =
                        Some("intro".to_string());
                }
                DialogBegin {
                    left_actor,
                    right_actor,
                    ..
                } => {
                    host.begin_dialog(left_actor, right_actor, Some(view.actors), view.arena);
                }
                DialogEnd => host.end_dialog(),
                DialogCamSwitch { actor, mode } => {
                    host.switch_dialog_camera(actor, mode, Some(view.actors), view.arena);
                }
                RecLoad { .. } | RecLoadFull { .. } | RecUnload => {
                    if vehicles.gameplay.championship.active {
                        return Err("story recording disabled in Championship".into());
                    }
                    let scene = scene_key(view.arena, view.scene)?;
                    let owners = EntityBlockWorld {
                        actors: view.actors,
                        recording: Some(RecordedMotionOwners {
                            game,
                            index: self.anim_index,
                            caches: self.caches,
                            cache_memory: self.cache_memory,
                            tracks: self.tracks,
                            options: objects.options,
                            definitions: objects.definitions,
                            sound_arena: self.sound_arena,
                            sound_table: self.sound_table,
                            presentation: self.state,
                        }),
                        lists: world.lists.ok_or("recording actor lists unavailable")?,
                        game_lists: objects.game_lists,
                        scene: Some(view.scene),
                        driver: self.driver,
                        resources: self.resources,
                        initialized: objects.initialized,
                        collision: vehicles.collision,
                    };
                    let mut adapter = LiveCutsceneHostAdapter::new(
                        crate::session_cutscene_host::CutsceneOwners {
                            scene_key: Some(scene),
                            effects: self.effects,
                            arena: view.arena,
                            entities: Some(owners),
                            installation: self.installation,
                            loading_anim: self.loading_anim,
                            pump: self.pump,
                            host,
                            mission,
                        },
                    );
                    if matches!(effect, RecUnload) {
                        adapter.close_recording();
                        host.check_entity_block()?;
                        self.state.restore_recording_hud(hud);
                        if let Some(player) = game.get_player() {
                            view.actors
                                .human_mut(player)
                                .map_err(|e| format!("RECUNLOAD player: {e:?}"))?
                                .set_idle_anims(true);
                        }
                        if mission.get_skip_frames() < 2 {
                            mission.set_skip_frames(2);
                        }
                        self.sound_arena.init();
                        destroy_film_streams(game, objects.game_lists);
                    } else {
                        // Read the original operand. The bounded, legacy external
                        // effect queue must never truncate the live file path.
                        let name = lhr_assets::decode_windows1250(fields.recording_filename()?)
                            .map_err(|error| format!("recording name: {error}"))?;
                        let kind = if matches!(effect, RecLoadFull { .. }) {
                            Recording::Full
                        } else {
                            Recording::Partial
                        };
                        adapter.load_recording(&name, kind)?;
                        host.recording_source.get_or_insert_with(|| source.clone());
                        if kind == Recording::Full {
                            // mafia-re 2a0d9f5 game/mission/C_program.cpp:3685-3727.
                            game.subtitles.clear();
                            if let Some(hud) = hud {
                                if !self.state.recording_hud_pushed {
                                    hud.push_flags();
                                    self.state.recording_hud_pushed = true;
                                }
                                hud.set_flags(INDF_CUTSCENE | INDF_WIDESCREEN);
                                hud.set_widescreen_ratio(1.0 / 1.85);
                                hud.widescreen_set_on(true, 250);
                            }
                            if let Some(player) = game.get_player() {
                                view.actors
                                    .human_mut(player)
                                    .map_err(|e| format!("RECLOADFULL player: {e:?}"))?
                                    .set_idle_anims(false);
                            }
                            if mission.get_skip_frames() < 1 {
                                mission.set_skip_frames(1);
                            }
                        }
                    }
                }
                _ => return Err("not a recording command".into()),
            }
            Ok(())
        })();
        result.map_err(|error| host.interrupt_recording(format!("{source}: {error}")))
    }
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:3716-3729 and
// game/mission/game.cpp:3939-3946. Leave non-film streams alone.
pub(in crate::mission_load_session) fn destroy_film_streams(
    game: &mut GameInlineState,
    lists: &mut GameInitLists,
) {
    while let Some(stream) = lists.film_music_streams.pop() {
        game.destroy_ishow(stream);
    }
}
