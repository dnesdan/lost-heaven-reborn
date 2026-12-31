//! Difference sources and actors share the mission allocator. They stay
//! outside the scene2 program list and its one-time GlobalProgramGameInit.
#![forbid(unsafe_code)]

use super::*;
use crate::game_housekeeping::{DiffChunkReader, DiffProgram};
use crate::human_actor::ActorDataReader;
use crate::program_patch::ProgramPatchTable;

impl MissionContentOwner {
    pub(crate) fn load_diff_program(
        &mut self,
        chunk: &mut DiffChunkReader<'_>,
        arena: &ModelArena,
        patches: &ProgramPatchTable,
        backend: &mut impl RuntimeBackend,
        index: usize,
    ) -> Result<DiffProgram, String> {
        self.available()?;
        // mafia-re 2a0d9f5 game/mission/game.cpp:4192-4200. REA ev_07a02d27fd,
        // GAME 0x5af75a. The sources are adjacent without ae51 wrappers.
        if self.diff_programs.len() != index {
            return Err("interrupted difference source owner".into());
        }
        if index >= crate::script_lookup::MAX_ACTOR_SOURCES {
            return Err("host difference program source limit".into());
        }
        self.diff_programs
            .try_reserve(1)
            .map_err(|_| "difference source allocation")?;
        // A failed read or Init can still own allocations. Keep that
        // unpublished tail until ClearDiffData retires it.
        self.diff_programs.push(CProgram::construct(program_seed()));
        let program = self.diff_programs.last_mut().unwrap();
        let frames = ModelFrameLookup::borrow(arena, true);
        let mut reader = ProgramSliceReader::new(chunk.remaining_slice());
        let result = program.load_source_code(
            &mut reader,
            patches.replacements(),
            &mut ActorProgramContext {
                world: &self.actors.world,
                frames: &frames,
                mission_path: self.mission_path.as_deref(),
            },
            &mut self.memory,
        );
        chunk
            .advance(reader.position())
            .map_err(|e| format!("{e:?}"))?;
        result.map_err(|e| format!("difference LoadSourceCode: {e:?}"))?;
        if reader.position() == 0 {
            return Err("difference LoadSourceCode consumed no bytes".into());
        }
        let name = program
            .name()
            .and_then(ProgramString::c_bytes)
            .ok_or("missing difference program name")?;
        let name = std::str::from_utf8(name)
            .map_err(|_| "invalid difference program name")?
            .to_owned();
        let progress = program
            .init_fresh_runtime(backend)
            .map_err(|e| format!("difference program {name} Init: {e:?}"))?;
        if progress.errors != 0 {
            return Err(format!(
                "difference program {name} compile errors: {}",
                progress.errors
            ));
        }
        Ok(DiffProgram { name })
    }

    pub(crate) fn retire_diff_program(
        &mut self,
        backend: &mut impl RuntimeBackend,
    ) -> Result<Option<usize>, String> {
        let Some(program) = self.diff_programs.last_mut() else {
            return Ok(None);
        };
        if let Some(runtime) = program.runtime() {
            if matches!(
                runtime.stage,
                RuntimeStage::Ready | RuntimeStage::ProcessInterrupted
            ) {
                program
                    .done_fresh_runtime(backend)
                    .map_err(|e| format!("difference program Done: {e:?}"))?;
            }
            program
                .discard_runtime_host()
                .map_err(|e| format!("difference program disposal: {e:?}"))?;
        }
        program
            .destruct(&mut self.memory)
            .map_err(|e| format!("difference source disposal: {e:?}"))?;
        self.diff_programs.pop();
        Ok(Some(self.diff_programs.len()))
    }

    pub(crate) fn run_diff_program<B: RuntimeBackend, D: MissionProgramDiagnostic>(
        &mut self,
        index: usize,
        name: &[u8],
        budget: &mut crate::script_scheduler::DispatchBudget,
        context: &mut MissionProgramWorldContext<'_, B, D>,
    ) -> Result<(), String> {
        self.available()?;
        let program = self.diff_programs.get_mut(index)
            .filter(|p| p.name().and_then(ProgramString::c_bytes).is_some_and(|s| s.eq_ignore_ascii_case(name)))
            .ok_or_else(|| format!("C_game::GlobalProgramRun (GAME 0x5afd50) matched diff program Some({index}), whose CallSubroutine has no program owner"))?;
        context
            .call_subroutine(program, &mut self.actors.world, budget)
            .map_err(|e| {
                format!(
                    "difference CallSubroutine {}: {e:?}",
                    program.command_location()
                )
            })
    }

    pub(crate) fn load_diff_actor_data(
        &mut self,
        actor: ActorReferenceId,
        file_type: u32,
        bytes: &[u8],
        arena: &mut ModelArena,
        patches: &ProgramPatchTable,
    ) -> Result<(), String> {
        let world = &mut self.actors.world;
        let mut reader = ActorDataReader::new(bytes);
        match file_type {
            1 => Ok(()),
            // Player records create entities but contain only human data.
            2 => world.load_human_data(actor, &mut reader),
            4 => world.load_car_data(actor, &mut reader, arena).map(|_| ()),
            5 => {
                let mut program_reader = ProgramSliceReader::new(bytes);
                world.load_detector_data(
                    actor,
                    &mut program_reader,
                    patches.replacements(),
                    self.mission_path.as_deref(),
                    &ModelFrameLookup::borrow(arena, true),
                    &mut self.memory,
                )
            }
            27 => world.load_entity_data(
                actor,
                &mut reader,
                patches.replacements(),
                self.mission_path.as_deref(),
                &ModelFrameLookup::borrow(arena, true),
                &mut self.memory,
            ),
            33 => world.load_actor_shot_data(actor).map(|_| ()),
            _ => return Err(format!("unsupported difference actor type {file_type}")),
        }
        .map_err(|e| format!("difference actor {file_type} LoadData: {e:?}"))
    }

    pub(crate) fn release_diff_actor(
        &mut self,
        actor: ActorReferenceId,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        let world = &mut self.actors.world;
        let mut frames = ModelActorFrames::borrow(arena, true);
        let class = world.state(actor).map_err(|e| format!("{e:?}"))?.vtable;
        if matches!(
            world.phase(actor),
            Ok(ActorPhase::InitializationInterrupted | ActorPhase::LoadingInterrupted)
        ) {
            // An unpublished creator never reached mission membership.
            // Interrupted owners admit host destruction but not virtual Release.
            return match class {
                ActorVtable::Base => world.delete_base(
                    actor,
                    1,
                    &mut ContentFrames {
                        frames,
                        memory: &mut self.memory,
                    },
                ),
                ActorVtable::ActorShot => {
                    world.delete_actor_shot(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Entity => world.delete_entity(actor, 1, &mut frames, &mut self.memory),
                ActorVtable::Detector => {
                    world.delete_detector(actor, 1, &mut frames, &mut self.memory)
                }
                ActorVtable::Car => world.delete_car(actor, 1, &mut frames, &mut self.memory),
                _ => {
                    return Err(format!(
                        "unsupported interrupted difference actor {class:?}"
                    ))
                }
            }
            .map_err(|e| format!("interrupted difference actor disposal: {e:?}"));
        }
        match class {
            ActorVtable::Base => world.release(
                actor,
                &mut ContentFrames {
                    frames,
                    memory: &mut self.memory,
                },
            ),
            ActorVtable::ActorShot => {
                world.release_actor_shot(actor, &mut frames, &mut self.memory)
            }
            ActorVtable::Entity => world.release_entity(actor, &mut frames, &mut self.memory),
            ActorVtable::Detector => world.release_detector(actor, &mut frames, &mut self.memory),
            ActorVtable::Car => world.release_car(actor, &mut frames, &mut self.memory),
            kind => return Err(format!("unsupported difference actor Release: {kind:?}")),
        }
        .map(|_| ())
        .map_err(|e| format!("difference actor Release: {e:?}"))
    }
}
