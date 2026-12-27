//! Session-level `C_entity::GameInit` (`0x5074d0`) and `C_entity::GameDone`
//! (`0x507d30`) over live `MissionLoadSession` owners.
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/ai/jp_ai_entity.cpp`).
#![forbid(unsafe_code)]

use super::{HumanGameInitSessionReport, MissionLoadSession};
use crate::actor_world::ActorProgramKind;
use crate::entity_actor::game_init::{
    EntityGameInitTailInput, ENTITY_USE_AB_POS, ENTITY_USE_AB_RADIUS_SQ,
};
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_transform::FrameKey;
use crate::game_housekeeping::GameInlineState;
use crate::human_actor::HUMANF_EVENT_HIT_FROM_PLAYER;
use crate::original_program::{
    program_is_event_id, RuntimeBackend, RuntimeEffect, RuntimeError, RuntimeStage, RuntimeView,
};
use crate::program_parameters::ScalarParameter;
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::using_object::{
    GameItem, UsingObjectEntry, UsingObjectId, UsingObjectMatrix, UsingObjectRecord,
    GAMEITEM_SPECIAL_ACTION,
};

const ENUMF_ALL: u32 = 0xffff;
/// `EVENT_USE_AB` (`C_program.h:417`, `program_event_parameters.rs:16`).
pub(super) const EVENT_USE_AB: i32 = 60000;
/// `EVENT_HIT_FROM_PLAYER` (`C_program.h:421`, `program_event_parameters.rs:20`).
const EVENT_HIT_FROM_PLAYER: i32 = 60004;

/// Diagnostic report returned by [`MissionLoadSession::entity_game_init_in_session`].
#[derive(Clone, Debug, PartialEq)]
pub struct EntityGameInitSessionReport {
    pub actor: ActorReferenceId,
    pub human: HumanGameInitSessionReport,
    pub faction: u32,
    pub using_object_added: bool,
}

impl Default for EntityGameInitSessionReport {
    fn default() -> Self {
        Self {
            actor: ActorReferenceId::from_existing(0),
            human: HumanGameInitSessionReport::default(),
            faction: 0,
            using_object_added: false,
        }
    }
}

/// Builds the native `S_using_object` record that `C_entity::GameInit`
/// (`0x5074d0`, `jp_ai_entity.cpp:913-923`) populates when the entity's script
/// handles `EVENT_USE_AB`.
pub(crate) fn entity_use_ab_record(
    actor: ActorReferenceId,
    frame: Option<FrameReferenceId>,
    param: u32,
) -> UsingObjectRecord {
    let id = UsingObjectId::Entity(actor);
    UsingObjectRecord {
        pos: ENTITY_USE_AB_POS,
        radius_sq: ENTITY_USE_AB_RADIUS_SQ,
        matrix: frame.map(UsingObjectMatrix::FrameWorld),
        flags: 0,
        frame,
        actor: Some(actor),
        sector: None,
        scripted: false,
        item: GameItem {
            id: GAMEITEM_SPECIAL_ACTION,
            clip_out: 0,
            ammo_loaded: param as i32,
            ammo_spare: 0,
            using_object: Some(id),
        },
    }
}

/// GameInit and AddUsingObject publish the same embedded record. Register
/// its identity separately so DelUsingObject can unlink it without freeing it.
/// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:14184-14200.
pub(super) fn register_entity_action_button(
    entity: &mut crate::entity_actor::EntityState,
    objects: &mut crate::using_object::UsingObjects,
    actor: ActorReferenceId,
    frame: Option<FrameReferenceId>,
    action: i32,
) {
    let slot = &mut entity.game_init_state_mut().using_object;
    let mut record = entity_use_ab_record(actor, frame, action as u32);
    if let Some(previous) = slot {
        // AddUsingObject does not initialize these members on reuse.
        record.sector = previous.sector;
        record.scripted = previous.scripted;
        record.item.clip_out = previous.item.clip_out;
        record.item.ammo_spare = previous.item.ammo_spare;
    }
    *slot = Some(record);
    objects.add_object(UsingObjectEntry {
        object: UsingObjectId::Entity(actor),
        flags: record.flags,
        frame: record.frame,
    });
}

/// Minimal `RuntimeBackend` for `C_entity`'s `C_program::Init` and
/// `C_program::Done` compile/teardown storage lifecycle.
struct EntityProgramLifecycleBackend<'a> {
    game: &'a mut GameInlineState,
}

impl RuntimeBackend for EntityProgramLifecycleBackend<'_> {
    fn random_source(&self) -> Option<crate::game_housekeeping::GameRandomSource> {
        Some(self.game.random_source())
    }

    fn game_clock(&self) -> Option<crate::game_housekeeping::GameClockSource> {
        Some(self.game.game_clock())
    }

    fn game_act_state_changed(&mut self) -> Option<&mut bool> {
        Some(self.game.act_state_changed_mut())
    }

    fn effect(
        &mut self,
        _fields: RuntimeView<'_>,
        effect: RuntimeEffect,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        use RuntimeEffect::*;
        match effect {
            AllocateWorkingSource(_)
            | ReleaseWorkingSource
            | AllocateScalar
            | ConvertScalar
            | AllocateName
            | ConvertNameRegister
            | ReleaseName(_)
            | AllocatePair
            | ConvertPair(_)
            | ReleasePair(_)
            | AllocateQuad
            | ConvertQuad(_)
            | ReleaseQuad(_)
            | AllocateActState
            | ConvertActStateActor
            | ConvertActState
            | ReleaseActState(_)
            | AllocateBlock
            | ReleaseBlock(_)
            | AllocateIfFlt
            | ConvertIfFlt(_)
            | ReleaseIfFlt(_)
            | AllocateEvent
            | ConvertEventId
            | ConvertEventExtra
            | ReleaseEvent(_)
            | AllocateSetEvent
            | ConvertSetEventRegister
            | ConvertSetEventId
            | ReleaseSetEvent(_)
            | AllocateDetectorSignal
            | ConvertDetectorSignalRegister
            | ReleaseDetectorSignal(_)
            | AllocateGetActorsDist
            | ConvertGetActorsDist(_)
            | AllocateHumanProperty
            | ConvertHumanProperty(_)
            | ReleaseHumanProperty(_)
            | ReleaseGetActorsDist(_)
            | AllocateHumanTalk
            | ConvertHumanTalk(_)
            | ReleaseHumanTalk(_)
            | AllocateEndOfMission
            | ConvertEndOfMission(_)
            | ReleaseEndOfMission(_)
            | AllocateChangeMission
            | ReleaseChangeMission(_)
            | AllocateRemaining(_)
            | ConvertRemaining(_)
            | ReleaseRemaining(_)
            | AllocateFlow
            | ConvertFlowOperand(_)
            | ReleaseFlow(_)
            | AllocateRecords(_)
            | ReleaseOldRecordBacking
            | ReleaseScalar(_)
            | ReleaseActors
            | ReleaseFrames
            | AllocateActors(_)
            | AllocateFrames(_)
            | AllocateFloats(_)
            | ReleaseFloats => Ok(()),
            other => Err(format!(
                "C_entity program lifecycle reached unexpected runtime effect: {other:?}"
            )),
        }
    }
}

impl MissionLoadSession {
    /// GAME `0x5074d0` (RVA `0x1074d0`) `C_entity::GameInit` over this
    /// session's live owners:
    /// 1. Inherited `C_human::GameInit` (`is_player = false`);
    /// 2. Embedded `C_program::Init` (`actor = this`, compile source if fresh,
    ///    query `EVENT_USE_AB` and `EVENT_HIT_FROM_PLAYER`);
    /// 3. Steps 3–24 via `EntityState::apply_game_init_tail` (`human_type` ->
    ///    `faction`, all 12 AI substructures, burst/pause `rnd` deadlines,
    ///    `"Neck"`/`"neck"` lookup);
    /// 4. Register `UsingObjectId::Entity(actor)` in `self.using_object` when
    ///    `EVENT_USE_AB` is present, set `HUMANF_EVENT_HIT_FROM_PLAYER` when
    ///    `EVENT_HIT_FROM_PLAYER` is present, and apply `pose_null_rotate`,
    ///    `set_can_have_big_weapon_true`, and `empty_ghost_colls`.
    pub fn entity_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<EntityGameInitSessionReport, String> {
        {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_entity::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let entity = world
                .entity(actor)
                .map_err(|error| format!("C_entity::GameInit: {error:?}"))?;
            if entity.game_init_state().game_init_entered {
                return Err("C_entity::GameInit: already initialized".into());
            }
            let _ = world
                .human(actor)
                .map_err(|error| format!("C_entity::GameInit human: {error:?}"))?;
        }

        // 1. Inherited `C_human::GameInit()` (`jp_ai_entity.cpp:862`).
        let human_report = self.human_game_init_in_session(scene, actor, false)?;

        // 2. `actor = this; C_program::Init();` + event queries (`jp_ai_entity.cpp:863-864, 913, 925`).
        let (use_ab_param, has_hit_from_player) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_entity::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let mut effects = EntityProgramLifecycleBackend {
                game: &mut self.game_inline,
            };
            world
                .with_program_dispatch_lease(actor, ActorProgramKind::Entity, |_, program| {
                    program
                        .set_owner(Some(actor))
                        .map_err(|error| format!("C_entity::GameInit actor = this: {error:?}"))?;
                    if program.fresh_init_admitted() {
                        match program.init_fresh_runtime(&mut effects) {
                            Ok(_) => {}
                            Err(RuntimeError::Compile(_)) => {
                                // Native `C_entity::GameInit` (`jp_ai_entity.cpp:863-864`) calls
                                // void `C_program::Init()` and continues mission boot even when a
                                // retail entity script contains a compile typo (e.g.
                                // `EmptyInstruction` in `mise08-hotel` or `RejectedWordCount` in
                                // `mise15-mesto`). Leave the runtime in `CompileInterrupted` so
                                // gameplay tick isolates it and `entity_game_done_in_session`
                                // discards it with zero leaks.
                            }
                            Err(error) => {
                                return Err(format!(
                                    "C_entity::GameInit C_program::Init: {error:?}"
                                ));
                            }
                        }
                    }
                    let events = match program.runtime() {
                        Some(runtime) if runtime.stage == RuntimeStage::Ready => {
                            let (has_use_ab, param) =
                                program_is_event_id(&runtime.instructions, EVENT_USE_AB);
                            let (has_hit, _) =
                                program_is_event_id(&runtime.instructions, EVENT_HIT_FROM_PLAYER);
                            let use_ab = has_use_ab.then_some(param.unwrap_or(0) as u32);
                            (use_ab, has_hit)
                        }
                        Some(_) | None => (None, false),
                    };
                    Ok::<(Option<u32>, bool), String>(events)
                })
                .map_err(|error| format!("C_entity::GameInit program lease: {error:?}"))??
        };

        // Gather inputs for steps 3–24 (`human_type`, `frame_dir`, `game_time`, `"Neck"`/`"neck"`).
        let (human_type, frame_dir, actor_frame_ref, neck_frame) = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_entity::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let human_type = world
                .human(actor)
                .map_err(|error| format!("C_entity::GameInit human_type: {error:?}"))?
                .human_type_mask();
            let state = world
                .state(actor)
                .map_err(|error| format!("C_entity::GameInit state: {error:?}"))?;
            let frame_dir = state.dir();
            let actor_frame_ref = state.frame;
            let neck_frame = if let Some(frame_ref) = actor_frame_ref {
                let frame_key = FrameKey(frame_ref.identity());
                match find_child_frame(
                    &self.arena,
                    frame_key,
                    Some(b"Neck"),
                    ENUMF_ALL,
                    MAX_LOOKUP_VISITS,
                )
                .map_err(|error| format!("C_entity::GameInit FindChildFrame(Neck): {error:?}"))?
                {
                    Some(found) => Some(found),
                    None => find_child_frame(
                        &self.arena,
                        frame_key,
                        Some(b"neck"),
                        ENUMF_ALL,
                        MAX_LOOKUP_VISITS,
                    )
                    .map_err(|error| {
                        format!("C_entity::GameInit FindChildFrame(neck): {error:?}")
                    })?,
                }
            } else {
                None
            };
            (human_type, frame_dir, actor_frame_ref, neck_frame)
        };

        let game_time = self.game_inline.game_clock().read().unwrap_or(0) as u32;
        let tail_input = EntityGameInitTailInput {
            actor,
            human_type,
            frame_dir,
            game_time,
            use_ab_param,
            has_hit_from_player,
            neck_frame,
        };

        // 3. Steps 3–24 (`apply_game_init_tail`) + paired `HumanState` effects.
        let mut random = self.game_inline.random_source();
        let mut rnd = |range: u32| -> u32 {
            if range == 0 {
                return 0;
            }
            random.next_raw().unwrap_or(0) % range
        };

        let tail_report = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_entity::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let (human, entity) = world
                .human_and_entity_mut(actor)
                .map_err(|error| format!("C_entity::GameInit human+entity: {error:?}"))?;
            let report = entity.apply_game_init_tail(tail_input, &mut rnd);
            if let Some(action) = report.use_ab_param {
                register_entity_action_button(
                    entity,
                    &mut self.using_object,
                    actor,
                    actor_frame_ref,
                    action as i32,
                );
            }
            if report.has_hit_from_player {
                human.set_human_flag(HUMANF_EVENT_HIT_FROM_PLAYER);
            }
            human.pose_null_rotate();
            human.inventory_mut().set_can_have_big_weapon_true();
            human.empty_ghost_colls();
            report
        };

        Ok(EntityGameInitSessionReport {
            actor,
            human: human_report,
            faction: tail_report.faction,
            using_object_added: tail_report.use_ab_param.is_some(),
        })
    }

    /// GAME `0x507d30` (RVA `0x107d30`) `C_entity::GameDone` over this
    /// session's live owners:
    /// 1. Steps 1–4 via `EntityState::apply_game_done_head` (`action_manager`,
    ///    `blocked_cons`, `fight_modes`, `sensors`);
    /// 2. Inherited `C_human::GameDone`;
    /// 3. Embedded `C_program::Done` (`done_fresh_runtime` + host runtime
    ///    discard so `program_disposal_pending()` stays clean);
    /// 4. `UsingObjects::del_object(UsingObjectId::Entity(actor))`.
    pub fn entity_game_done_in_session(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        // 1. Steps 1–4 (`jp_ai_entity.cpp:1018-1021`).
        {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_entity::GameDone: no loaded mission actors")?
                .content
                .actors
                .world;
            world
                .entity_mut(actor)
                .map_err(|error| format!("C_entity::GameDone: {error:?}"))?
                .apply_game_done_head();
        }

        // 2. Inherited `C_human::GameDone()` (`jp_ai_entity.cpp:1022`).
        self.human_game_done_in_session(actor)?;
        self.game_inline.retire_script_recipient(actor);
        self.gameplay_tick.retire_detector_prompt(actor);

        // 3. `C_program::Done()` (`jp_ai_entity.cpp:1023`).
        {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_entity::GameDone: no loaded mission actors")?
                .content
                .actors
                .world;
            let mut effects = EntityProgramLifecycleBackend {
                game: &mut self.game_inline,
            };
            world
                .with_program_dispatch_lease(actor, ActorProgramKind::Entity, |_, program| {
                    if let Some(runtime) = program.runtime() {
                        if matches!(
                            runtime.stage,
                            RuntimeStage::Ready | RuntimeStage::ProcessInterrupted
                        ) {
                            program.done_fresh_runtime(&mut effects).map_err(|error| {
                                format!("C_entity::GameDone C_program::Done: {error:?}")
                            })?;
                        }
                        program.discard_runtime_host().map_err(|error| {
                            format!("C_entity::GameDone discard_runtime_host: {error:?}")
                        })?;
                    }
                    Ok::<(), String>(())
                })
                .map_err(|error| format!("C_entity::GameDone program lease: {error:?}"))??;
        }

        // 4. `UsingObjects::DelObject(&using_object)` (`jp_ai_entity.cpp:1024`).
        let _ = self.using_object.del_object(UsingObjectId::Entity(actor))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity_actor::game_init::{
        ENTITY_FACTION_DEFAULT, ENTITY_FACTION_MAFIOSO, HUMAN_TYPE_MAFIA,
    };
    use crate::game_camera_projection::GameCameraProjection;
    use crate::game_collision::DynamicCollisionGrid;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::model_loading::{ModelArena, ModelKey};
    use crate::native_precision::Pc24PrecisionState;
    use crate::original_program::{CProgram, ProgramAllocation, ProgramBackend, ProgramBuffer};
    use crate::scene_projection::{SceneRenderBackend, NOT_INITIALIZED};

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-entity-gi-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for TestFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct DummyDevice;

    impl SceneRenderBackend for DummyDevice {
        fn render_scene(
            &mut self,
            _arena: &ModelArena,
            _scene: SceneKey,
        ) -> Result<u32, crate::model_loading::ModelError> {
            Ok(NOT_INITIALIZED)
        }
    }

    impl LoadingScreenDevice for DummyDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn present_loading_screen(&mut self, _: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct TestProgramBackend {
        next: u64,
    }

    impl ProgramBackend for TestProgramBackend {
        fn allocate(
            &mut self,
            _program: &CProgram,
            _buffer: ProgramBuffer,
            _bytes: u32,
        ) -> Result<ProgramAllocation, String> {
            self.next += 1;
            Ok(ProgramAllocation(self.next))
        }

        fn free(
            &mut self,
            _program: &CProgram,
            _buffer: ProgramBuffer,
            _allocation: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    fn minimal_4ds() -> Vec<u8> {
        let mut world = b"4DS\0".to_vec();
        world.extend(29u16.to_le_bytes());
        world.extend([0; 8]);
        world.extend(0u16.to_le_bytes());
        world.extend(0u16.to_le_bytes());
        world.push(0);
        world
    }

    fn minimal_scene2() -> Vec<u8> {
        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
        }
        chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
    }

    fn open_test_session(fixture: &TestFixture) -> (MissionLoadSession, SceneKey) {
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        fixture.write("missions/mise01/scene.4ds", &minimal_4ds());
        fixture.write("missions/mise01/scene2.bin", &minimal_scene2());
        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 9,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();
        assert_eq!(
            session.open_source_in_order(
                &mut OpenAttempt::default(),
                "mise01",
                false,
                &[],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut InspectionScreen {
                    size: [800, 600],
                    viewport: [0, 0, 800, 600],
                },
                &mut DummyDevice,
            ),
            Ok(OpenResult::Opened)
        );
        session
            .collision
            .install_dynamic_grid_for_test(DynamicCollisionGrid {
                min_x: -100.0,
                min_z: -100.0,
                cell_size_x: 10.0,
                cell_size_z: 10.0,
                width: 20,
                height: 20,
            });
        let scene = session.scene().unwrap().unwrap();
        (session, scene)
    }

    fn attach_entity_rig(
        session: &mut MissionLoadSession,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> (ModelKey, FrameKey) {
        let model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        let root = model.root();
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        session.arena.link_frame(root, Some(primary), 0).unwrap();
        session
            .arena
            .set_frame_position(root, [1.0, 0.0, 2.0])
            .unwrap();
        session.arena.update_frame(root).unwrap();

        let mut neck_key = None;
        for name in [
            b"base".as_slice(),
            b"back1",
            b"back2",
            b"Neck",
            b"r_hand",
            b"l_hand",
        ] {
            let child = session.arena.create_dummy_frame().unwrap();
            session.arena.set_frame_name(child, Some(name)).unwrap();
            session.arena.link_frame(child, Some(root), 0).unwrap();
            session.arena.add_frame(model, child).unwrap();
            session.arena.release(child).unwrap();
            if name == b"Neck" {
                neck_key = Some(child);
            }
        }
        session.arena.scene_add_frame(scene, root).unwrap();
        session.arena.release(root).unwrap();

        let root_ref = session.arena.lookup_reference(root);
        let state = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(actor);
        state.frame = Some(root_ref);
        (model, neck_key.unwrap())
    }

    #[test]
    fn report_default_and_use_ab_record_match_native_constants() {
        let report = EntityGameInitSessionReport::default();
        assert_eq!(report.actor, ActorReferenceId::from_existing(0));
        assert_eq!(report.faction, 0);
        assert!(!report.using_object_added);

        let actor = ActorReferenceId::from_existing(42);
        let frame = Some(FrameReferenceId::from_existing(7));
        let rec = entity_use_ab_record(actor, frame, 2014);
        assert_eq!(rec.pos, ENTITY_USE_AB_POS);
        assert_eq!(rec.radius_sq.to_bits(), ENTITY_USE_AB_RADIUS_SQ.to_bits());
        assert_eq!(rec.flags, 0);
        assert_eq!(rec.frame, frame);
        assert_eq!(rec.actor, Some(actor));
        assert_eq!(rec.item.id, GAMEITEM_SPECIAL_ACTION);
        assert_eq!(rec.item.ammo_loaded, 2014);
        assert_eq!(rec.item.using_object, Some(UsingObjectId::Entity(actor)));
    }

    #[test]
    fn entity_game_init_registers_using_object_events_and_cleans_up_with_zero_leaks() {
        let fixture = TestFixture::new("entity-events");
        let (mut session, scene) = open_test_session(&fixture);
        let entity = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(27);
        let (_model, neck_key) = attach_entity_rig(&mut session, scene, entity);
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            world.human_mut(entity).unwrap().human_type_mask = HUMAN_TYPE_MAFIA;
            let mut prog_mem = TestProgramBackend::default();
            world
                .with_program_dispatch_lease(entity, ActorProgramKind::Entity, |_, program| {
                    program
                        .set_source_code(
                            Some(b"event use_AB, 2014\nevent hit_from_player\nend"),
                            &mut prog_mem,
                        )
                        .unwrap();
                })
                .unwrap();
        }
        let before = session.owned_counts().unwrap();

        let report = session.entity_game_init_in_session(scene, entity).unwrap();
        assert_eq!(report.actor, entity);
        assert!(!report.human.is_player);
        assert_eq!(report.faction, ENTITY_FACTION_MAFIOSO);
        assert!(report.using_object_added);
        assert_eq!(session.using_object.objects().len(), 1);
        assert_eq!(
            session.using_object.objects()[0].object,
            UsingObjectId::Entity(entity)
        );
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let human = world.human(entity).unwrap();
            let ent = world.entity(entity).unwrap();
            let button = ent.game_init_state().using_object.unwrap();
            assert_eq!(button.item.ammo_loaded, 2014);
            assert_eq!(button.frame, world.state(entity).unwrap().frame_id());
            assert!(human.runtime.ab_created);
            assert_ne!(
                human.game_init_fields().human_flags.unwrap_or(0) & HUMANF_EVENT_HIT_FROM_PLAYER,
                0
            );
            assert!(human.inventory().can_have_big_weapon());
            assert_eq!(ent.game_init_state().neck, Some(neck_key));
            assert!(ent.game_init_state().fight_modes.has_corner_hide_info());
            assert!(ent.talkman_enabled());
        }

        session.entity_game_done_in_session(entity).unwrap();
        assert!(session.using_object.objects().is_empty());
        {
            let world = &session.loader.as_ref().unwrap().content.actors.world;
            let ent = world.entity(entity).unwrap();
            assert!(!ent.holds_game_init_state());
            assert!(!ent.game_init_state().fight_modes.has_corner_hide_info());
            assert!(ent.program().unwrap().runtime().is_none());
            assert!(!world.program_disposal_pending());
        }
        let after = session.owned_counts().unwrap();
        assert_eq!(after.poses, 0);
        assert_eq!(after.pose_faults, 0);
        assert_eq!(after.collision_dynamic_objects, 0);
        assert_eq!(after.driver_sound_frames, before.driver_sound_frames);
        assert_eq!(after.audio_sounds, before.audio_sounds);
        assert_eq!(after.live_frames, before.live_frames);
    }

    #[test]
    fn entity_without_use_ab_skips_using_object_and_tears_down_via_host_release() {
        let fixture = TestFixture::new("entity-plain");
        let (mut session, scene) = open_test_session(&fixture);
        let entity = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(27);
        let (_model, _neck_key) = attach_entity_rig(&mut session, scene, entity);
        let before = session.owned_counts().unwrap();

        let report = session.entity_game_init_in_session(scene, entity).unwrap();
        assert_eq!(report.faction, ENTITY_FACTION_DEFAULT);
        assert!(!report.using_object_added);
        assert!(session.using_object.objects().is_empty());

        session.release_humans_players_entities_host().unwrap();
        let after = session.owned_counts().unwrap();
        assert_eq!(after.poses, 0);
        assert_eq!(after.pose_faults, 0);
        assert_eq!(after.collision_dynamic_objects, 0);
        assert_eq!(after.driver_sound_frames, before.driver_sound_frames);
        assert_eq!(after.audio_sounds, before.audio_sounds);
        assert_eq!(after.live_frames, before.live_frames);
    }

    #[test]
    fn entity_game_init_tolerates_script_compile_error_and_tears_down_with_zero_leaks() {
        for (tag, source) in [
            ("empty-instr", b"\nevent use_AB, 2014\nend".as_slice()),
            (
                "bad-word-count",
                b"event use_AB, 2014\nenemy_lookto 1, 2, 3, 4\nend".as_slice(),
            ),
        ] {
            let fixture = TestFixture::new(tag);
            let (mut session, scene) = open_test_session(&fixture);
            let entity = session
                .loader
                .as_mut()
                .unwrap()
                .content
                .create_mission_actor_for_test(27);
            let (_model, neck_key) = attach_entity_rig(&mut session, scene, entity);
            {
                let world = &mut session.loader.as_mut().unwrap().content.actors.world;
                world.human_mut(entity).unwrap().human_type_mask = HUMAN_TYPE_MAFIA;
                let mut prog_mem = TestProgramBackend::default();
                world
                    .with_program_dispatch_lease(entity, ActorProgramKind::Entity, |_, program| {
                        program
                            .set_source_code(Some(source), &mut prog_mem)
                            .unwrap();
                    })
                    .unwrap();
            }
            let before = session.owned_counts().unwrap();

            let report = session.entity_game_init_in_session(scene, entity).unwrap();
            assert_eq!(report.actor, entity);
            assert!(!report.human.is_player);
            assert_eq!(report.faction, ENTITY_FACTION_MAFIOSO);
            assert!(!report.using_object_added);
            assert!(session.using_object.objects().is_empty());
            {
                let world = &session.loader.as_ref().unwrap().content.actors.world;
                let human = world.human(entity).unwrap();
                let ent = world.entity(entity).unwrap();
                let runtime = ent
                    .program()
                    .unwrap()
                    .runtime()
                    .expect("failed compile leaves CompileInterrupted runtime for isolation");
                assert_eq!(runtime.stage, RuntimeStage::CompileInterrupted);
                assert_eq!(
                    human.game_init_fields().human_flags.unwrap_or(0)
                        & HUMANF_EVENT_HIT_FROM_PLAYER,
                    0
                );
                assert!(human.inventory().can_have_big_weapon());
                assert_eq!(ent.game_init_state().neck, Some(neck_key));
                assert!(ent.game_init_state().fight_modes.has_corner_hide_info());
                assert!(ent.talkman_enabled());
            }

            session.entity_game_done_in_session(entity).unwrap();
            assert!(session.using_object.objects().is_empty());
            {
                let world = &session.loader.as_ref().unwrap().content.actors.world;
                let ent = world.entity(entity).unwrap();
                assert!(!ent.holds_game_init_state());
                assert!(!ent.game_init_state().fight_modes.has_corner_hide_info());
                assert!(ent.program().unwrap().runtime().is_none());
                assert!(!world.program_disposal_pending());
            }
            let after = session.owned_counts().unwrap();
            assert_eq!(after.poses, 0);
            assert_eq!(after.pose_faults, 0);
            assert_eq!(after.collision_dynamic_objects, 0);
            assert_eq!(after.driver_sound_frames, before.driver_sound_frames);
            assert_eq!(after.audio_sounds, before.audio_sounds);
            assert_eq!(after.live_frames, before.live_frames);
        }
    }
}
