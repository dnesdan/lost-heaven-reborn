//! Binary save/restore snapshots, VM program state capture/restore, and world actor restore.
#![forbid(unsafe_code)]

use super::*;

impl MissionLoadSession {
    /// Validate and apply a saved `(player_pos, player_yaw)` onto live gameplay
    /// state, `game_inline`, and the active player or car frame.
    pub fn apply_saved_player_pose(&mut self, pos: [f32; 3], yaw: f32) -> bool {
        let pos_valid = pos.iter().all(|v| v.is_finite());
        let yaw_valid = yaw.is_finite();
        if !pos_valid && !yaw_valid {
            return false;
        }
        // A restored pose has no matching published view yet. Do not
        // smooth a chase camera across the level or fire from its old pose.
        self.gameplay_tick.last_view = None;
        self.gameplay_tick.ledge_vault = None;
        let clean_yaw = if yaw_valid {
            wrap_angle(yaw)
        } else {
            self.gameplay_tick.player_yaw
        };
        if yaw_valid {
            self.gameplay_tick.player_yaw = clean_yaw;
            self.gameplay_tick.camera_yaw_offset = 0.0;
        }
        let dir = direction_from_yaw(clean_yaw);
        let clean_pos = pos_valid.then(|| flush_vec3(pos));
        if let Some(p) = clean_pos {
            self.game_inline.set_player_pos(p);
            self.game_inline.set_player_speed(0.0);
        }

        if let Some(car_actor) = self.gameplay_tick.in_car {
            if let Some(car_frame) = self.resolve_live_actor_frame(car_actor) {
                if let Some(p) = clean_pos {
                    let local_pos = self.world_pos_to_frame_local(car_frame, p);
                    let _ = self.arena.set_frame_position(car_frame, local_pos);
                }
                if yaw_valid {
                    let _ = self.arena.set_frame_direction(car_frame, dir, 0.0);
                }
                let _ = self.arena.update_frame(car_frame);
            }
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor) {
                    if let Some(p) = clean_pos {
                        base.set_pos(p);
                    }
                    if yaw_valid {
                        base.set_dir(dir);
                    }
                }
            }
            if let Some(player_actor) = self.resolve_gameplay_player_actor() {
                if let Some(pframe) = self.resolve_gameplay_player_frame(Some(player_actor)) {
                    let _ = self.arena.update_frame(pframe);
                }
            }
        } else {
            let player_actor = self.resolve_gameplay_player_actor();
            let player_frame = self.resolve_gameplay_player_frame(player_actor);
            if let Some(pframe) = player_frame {
                if let Some(p) = clean_pos {
                    let local_pos = self.world_pos_to_frame_local(pframe, p);
                    let _ = self.arena.set_frame_position(pframe, local_pos);
                }
                if yaw_valid {
                    let _ = self.arena.set_frame_direction(pframe, dir, 0.0);
                }
                let _ = self.arena.update_frame(pframe);
            }
            if let (Some(actor), Some(loader)) = (player_actor, self.loader.as_mut()) {
                if let Ok(base) = loader.content.actors.world.state_mut_inner(actor) {
                    if let Some(p) = clean_pos {
                        base.set_pos(p);
                    }
                    if yaw_valid {
                        base.set_dir(dir);
                    }
                }
            }
        }
        true
    }

    // ========================================================================
    // Milestone 43: Full Binary Mid-Mission Save Capture & Restore
    // ========================================================================

    /// Capture a complete mid-mission [`crate::binary_savegame::BinarySaveSnapshot`]
    /// covering player pose/HP/weapons, vehicle state, economy, campaign chapter
    /// enemies, standalone hostiles, Extreme rotation, police pursuit, and
    /// Racing Championship progress.
    pub fn capture_binary_save_snapshot(
        &self,
        mission_name: &str,
        completed_missions: &[String],
    ) -> crate::binary_savegame::BinarySaveSnapshot {
        let gt = &self.gameplay_tick;
        let effective_mission = {
            let trimmed = mission_name.trim();
            if !trimmed.is_empty() {
                trimmed.to_string()
            } else if !gt.active_mission_name.trim().is_empty() {
                gt.active_mission_name.trim().to_string()
            } else {
                "freeride".to_string()
            }
        };

        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);
        let live_player_pos = if let Some(car_actor) = gt.in_car {
            self.resolve_live_actor_frame(car_actor)
                .and_then(|f| self.frame_world_or_local_pos(f))
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()))
        } else {
            player_frame
                .and_then(|f| self.frame_world_or_local_pos(f))
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .unwrap_or_else(|| flush_vec3(self.game_inline.player_pos()))
        };
        let live_player_yaw = if gt.player_yaw.is_finite() {
            wrap_angle(gt.player_yaw)
        } else {
            0.0
        };

        let mut weapon_slots = [(0u32, 0u32); crate::binary_savegame::BINARY_WEAPON_SLOTS];
        for (dst, src) in weapon_slots.iter_mut().zip(gt.weapons.slots.iter()) {
            *dst = (u32::from(src.loaded), u32::from(src.reserve));
        }

        let player = crate::binary_savegame::BinaryPlayerState {
            pos: flush_vec3(live_player_pos),
            yaw: live_player_yaw,
            health: gt.combat.player_health,
            max_health: gt.combat.player_max_health,
            active_slot: (gt
                .weapons
                .active_slot
                .min(crate::binary_savegame::BINARY_WEAPON_SLOTS - 1))
                as u8,
            holstered: gt.weapons.holstered,
            in_car: gt.in_car.is_some(),
            weapon_slots,
        };

        let tracked_car_actor = self.tracked_vehicle_actor();
        let (car_pos, car_yaw) = if let Some(car_actor) = tracked_car_actor {
            if let Some(cframe) = self.resolve_live_actor_frame(car_actor) {
                let cpos = self
                    .frame_world_or_local_pos(cframe)
                    .filter(|p| p.iter().all(|v| v.is_finite()))
                    .map(flush_vec3)
                    .unwrap_or(player.pos);
                let cyaw = self
                    .loader
                    .as_ref()
                    .and_then(|l| l.content.actors.world.state(car_actor).ok())
                    .map(|st| yaw_from_direction(st.dir()))
                    .or_else(|| {
                        self.arena.state(cframe).ok().map(|st| {
                            yaw_from_direction([
                                st.world.elements[8],
                                st.world.elements[9],
                                st.world.elements[10],
                            ])
                        })
                    })
                    .filter(|v| v.is_finite())
                    .map(wrap_angle)
                    .unwrap_or(live_player_yaw);
                (cpos, cyaw)
            } else {
                (player.pos, live_player_yaw)
            }
        } else {
            (player.pos, live_player_yaw)
        };

        let (car_health, car_fuel) = self.tracked_vehicle_gauges(tracked_car_actor);
        let car = Some(crate::binary_savegame::BinaryCarState {
            pos: car_pos,
            yaw: car_yaw,
            car_health,
            car_fuel,
            speed_mps: finite_or_zero(gt.car_speed_mps),
            headlights_on: self.headlights_active(),
            speed_limiter_on: self.player_speed_limiter(),
        });

        let chapter_phase = match gt.campaign_chapter.phase {
            crate::campaign_missions::ChapterPhase::ActiveObjective => 0,
            crate::campaign_missions::ChapterPhase::EliminateHostiles => 1,
            crate::campaign_missions::ChapterPhase::ReachExit => 2,
            crate::campaign_missions::ChapterPhase::Complete => 3,
        };

        let mut enemies = Vec::new();
        if gt.campaign_chapter.active {
            for (idx, enemy) in gt.campaign_chapter.enemies_slice().iter().enumerate() {
                enemies.push(crate::binary_savegame::BinaryEnemyState {
                    index: idx as u32,
                    anchor_xz: [
                        finite_or_zero(enemy.anchor_xz[0]),
                        finite_or_zero(enemy.anchor_xz[1]),
                    ],
                    pos_xz: [
                        finite_or_zero(enemy.pos_xz[0]),
                        finite_or_zero(enemy.pos_xz[1]),
                    ],
                    hp: finite_or_zero(enemy.hp),
                    max_hp: finite_or_zero(enemy.max_hp),
                    alive: enemy.alive,
                });
            }
        }

        let chapter_count = if gt.campaign_chapter.active {
            gt.campaign_chapter.enemy_count as u32
        } else {
            0
        };
        let mut standalone_hostiles = Vec::new();
        for shooter in gt.hostile_ai.shooters() {
            if shooter.health <= 0
                || !shooter.pos.iter().all(|v| v.is_finite())
                || (chapter_count > 0 && shooter.id >= 1 && shooter.id <= chapter_count)
            {
                continue;
            }
            standalone_hostiles.push(crate::binary_savegame::BinaryStandaloneHostileState {
                hostile_id: shooter.id,
                pos: flush_vec3(shooter.pos),
                health: shooter.health as f32,
            });
        }

        crate::binary_savegame::BinarySaveSnapshot {
            mission_name: effective_mission,
            elapsed_ms: gt.elapsed_ms.min(u64::from(u32::MAX)) as u32,
            chapter_phase,
            cash_usd: gt.freeride_economy.cash_usd,
            fares_completed: gt.freeride_economy.fares_completed,
            fines_paid: gt.freeride_economy.fines_paid,
            extreme_current_index: gt.campaign_chapter.extreme.current_index as u32,
            extreme_completed_mask: gt.campaign_chapter.extreme.completed_mask,
            extreme_challenge_accepted: gt.campaign_chapter.extreme.challenge_accepted,
            police_tier: gt.police.tier().as_u8(),
            police_progress: clamp01(gt.police.progress()),
            championship_active: gt.championship.active,
            championship_round: gt.championship.round_index as u32,
            championship_points: gt.championship.points_array(),
            completed_missions: completed_missions.to_vec(),
            extensions: crate::binary_savegame::BinarySaveExtensions {
                vehicles: self.save_vehicle_damage(tracked_car_actor),
                race: self.gameplay_tick.saved_race(),
                garage_cars: gt.salieri_garage.stored_cars.clone(),
                unlocked_weapons_mask: gt.weapons.unlocked_weapons_mask,
                slot_weapon_ids: gt.weapons.slot_item_ids,
                item_ammo: gt.weapons.item_ammo,
                medkit_used: gt.campaign_chapter.medkit_used,
                parnik_phase: if gt.mise14_parnik.active {
                    gt.mise14_parnik.phase as u8
                } else {
                    0
                },
                vm_programs: self.capture_vm_program_states(),
                vm_programs_full: self.capture_vm_program_states_full(),
                world_state: self.capture_world_actor_state(),
            },
            player,
            car,
            enemies,
            standalone_hostiles,
        }
    }

    /// Capture live `Ready` `C_program` VM execution states for entity, detector,
    /// and global mission programs into `VMS1` records.
    pub fn capture_vm_program_states(&self) -> Vec<crate::binary_savegame::BinaryVmProgramState> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let capture_program =
            |kind: u8,
             owner_id: u32,
             program: &crate::original_program::CProgram,
             out: &mut Vec<crate::binary_savegame::BinaryVmProgramState>| {
                if out.len() >= 512 {
                    return;
                }
                let Some(rt) = program.runtime() else {
                    return;
                };
                if rt.stage != crate::original_program::RuntimeStage::Ready {
                    return;
                }
                let floats = rt
                    .fields
                    .floats
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .take(1024)
                    .map(|&v| finite_or_zero(v))
                    .collect();
                out.push(crate::binary_savegame::BinaryVmProgramState {
                    kind,
                    owner_id,
                    program_counter: rt.fields.program_counter(),
                    elapsed: rt.fields.elapsed,
                    command_time: rt.fields.command_time,
                    continuation: u8::from(rt.fields.continuation()),
                    floats,
                });
            };

        let world = &loader.content.actors.world;
        let mut seen = BTreeSet::new();
        for source in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                if !seen.insert(actor.identity()) {
                    continue;
                }
                if let Ok(entity) = world.entity(actor) {
                    if let Some(program) = entity.program() {
                        capture_program(0, actor.identity(), program, &mut out);
                    }
                }
                if let Ok(detector) = world.detector(actor) {
                    if let Some(program) = detector.program() {
                        capture_program(1, actor.identity(), program, &mut out);
                    }
                }
            }
        }
        for (idx, program) in loader.content.programs().iter().enumerate() {
            if let Ok(owner_id) = u32::try_from(idx) {
                capture_program(2, owner_id, program, &mut out);
            }
        }
        out
    }

    /// Capture full live `Ready` `C_program` VM execution states (`VMS2`) for
    /// entity, detector, and global mission programs, translating volatile
    /// actor/frame registers into stable names so saves survive scene reloads.
    pub fn capture_vm_program_states_full(
        &self,
    ) -> Vec<crate::binary_savegame::BinaryVmProgramFullState> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let world = &loader.content.actors.world;
        let arena = &self.arena;
        let mut out = Vec::new();
        let mut capture_one =
            |kind: u8,
             owner_name: String,
             owner_id: u32,
             program: &crate::original_program::CProgram| {
                if out.len() >= 512 {
                    return;
                }
                let Some(snap) = program.capture_full_vm_state(
                    |actor_id| resolve_actor_stable_name(world, arena, actor_id),
                    |frame_id| resolve_frame_ref_stable_name(arena, frame_id),
                ) else {
                    return;
                };
                out.push(
                    crate::binary_savegame::BinaryVmProgramFullState::from_snapshot(
                        kind, owner_name, owner_id, snap,
                    ),
                );
            };

        let mut seen = BTreeSet::new();
        for source in [
            ActorSource::Primary,
            ActorSource::Static,
            ActorSource::Active,
        ] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                if !seen.insert(actor.identity()) {
                    continue;
                }
                if let Ok(entity) = world.entity(actor) {
                    if let Some(program) = entity.program() {
                        let owner_name = resolve_actor_stable_name(world, arena, actor)
                            .or_else(|| resolve_program_stable_name(program))
                            .unwrap_or_default();
                        capture_one(0, owner_name, actor.identity(), program);
                    }
                }
                if let Ok(detector) = world.detector(actor) {
                    if let Some(program) = detector.program() {
                        let owner_name = resolve_actor_stable_name(world, arena, actor)
                            .or_else(|| resolve_program_stable_name(program))
                            .unwrap_or_default();
                        capture_one(1, owner_name, actor.identity(), program);
                    }
                }
            }
        }
        for (idx, program) in loader.content.programs().iter().enumerate() {
            if let Ok(owner_id) = u32::try_from(idx) {
                let owner_name = resolve_program_stable_name(program)
                    .unwrap_or_else(|| format!("global_{owner_id}"));
                capture_one(2, owner_name, owner_id, program);
            }
        }
        out
    }

    pub(super) fn collect_named_scene_frames(
        &self,
    ) -> (BTreeMap<String, FrameKey>, BTreeMap<String, FrameKey>) {
        let mut by_name = BTreeMap::new();
        let mut by_name_lower = BTreeMap::new();
        let mut stack: Vec<FrameKey> = Vec::new();
        if let Ok(Some(scene_key)) = self.scene() {
            stack.push(scene_key.root());
            if let Ok(scene) = self.arena.scene(scene_key) {
                for &sector in &scene.sectors {
                    stack.push(sector.frame());
                }
            }
        }
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    if let Some(actor) = *slot {
                        if let Some(fk) = self.resolve_live_actor_frame(actor) {
                            stack.push(fk);
                        }
                    }
                }
            }
        }
        let mut visited: BTreeSet<u32> = BTreeSet::new();
        while let Some(fk) = stack.pop() {
            if !visited.insert(fk.0) {
                continue;
            }
            if let Some(name) = resolve_frame_key_stable_name(&self.arena, fk) {
                let lower = name.to_ascii_lowercase();
                by_name.entry(name).or_insert(fk);
                by_name_lower.entry(lower).or_insert(fk);
            }
            if let Ok(links) = self.arena.links(fk) {
                if let Some(child) = links.child {
                    stack.push(child);
                }
                if let Some(next) = links.next {
                    stack.push(next);
                }
            }
        }
        (by_name, by_name_lower)
    }

    /// Compile/initialize fresh entity, detector, and mission-global `CProgram`
    /// runtimes (`init_fresh_runtime`, WITHOUT executing `GameInitStart`), rebuild
    /// `actor_lists`, and mark script bootstrap flags complete before restoring
    /// saved `VMS2`/`VMS1` execution states onto a fresh session.
    pub(super) fn bootstrap_vm_runtimes_for_save_restore(&mut self) {
        use crate::original_program::{RuntimeBackend, RuntimeEffect, RuntimeView};
        use crate::program_parameters::ScalarParameter;

        struct SaveRestoreVmCompileBackend<'a> {
            game: &'a mut crate::game_housekeeping::GameInlineState,
        }

        impl RuntimeBackend for SaveRestoreVmCompileBackend<'_> {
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
                        "save-restore VM compile reached unexpected runtime effect: {other:?}"
                    )),
                }
            }
        }

        let compile_all = |session: &mut Self| {
            let Some(loader) = session.loader.as_mut() else {
                return;
            };
            let mut effects = SaveRestoreVmCompileBackend {
                game: &mut session.game_inline,
            };
            let mut initialized_any = false;

            // 1. Compile fresh mission-global CProgram runtimes in reverse native order
            //    without executing `GameInitStart`.
            let global_count = loader.content.programs().len();
            for idx in (0..global_count).rev() {
                if let Some(program) = loader.content.program_mut(idx) {
                    if program.runtime().is_none() && program.fresh_init_admitted() {
                        let _ = program.init_fresh_runtime(&mut effects);
                        initialized_any = true;
                    }
                }
            }

            // 2. Compile fresh embedded C_entity and C_detector CProgram runtimes.
            let world = &mut loader.content.actors.world;
            let actors: Vec<ActorReferenceId> = world.owned_actor_references().collect();
            for kind in [ActorProgramKind::Entity, ActorProgramKind::Detector] {
                for &actor in &actors {
                    if world.phase(actor) != Ok(ActorPhase::Ready) {
                        continue;
                    }
                    let needs_compile = match kind {
                        ActorProgramKind::Entity => world
                            .entity(actor)
                            .ok()
                            .and_then(|e| e.program())
                            .is_some_and(|p| p.runtime().is_none() && p.fresh_init_admitted()),
                        ActorProgramKind::Detector => world
                            .detector(actor)
                            .ok()
                            .and_then(|d| d.program())
                            .is_some_and(|p| p.runtime().is_none() && p.fresh_init_admitted()),
                    };
                    if !needs_compile {
                        continue;
                    }
                    let _ = world.with_program_dispatch_lease(actor, kind, |_, program| {
                        let _ = program.set_owner(Some(actor));
                        let _ = program.init_fresh_runtime(&mut effects);
                        initialized_any = true;
                    });
                }
            }

            if initialized_any {
                session
                    .gameplay_tick
                    .mission_scripts
                    .initialized_runtimes_in_gameplay = true;
            }
        };

        if crate::native_precision::current_precision().is_some() {
            compile_all(self);
        } else {
            Pc24PrecisionState::run_owner(self, |s| &mut s.precision, compile_all);
        }

        if self.actor_lists.needs_mission_init() {
            let _ = self.rebuild_actor_lists_from_mission();
        }
        self.gameplay_tick.mission_scripts.bootstrapped = true;
        self.game_init_programs.entered = true;
        self.game_init_programs.initialized = true;
    }

    /// Restore full live `Ready` `C_program` VM execution states (`VMS2`), matching
    /// stably by `(kind, owner_name)` with `owner_id` fallback and re-resolving
    /// saved actor/frame register names to current live handles.
    pub fn restore_vm_program_states_full(
        &mut self,
        states: &[crate::binary_savegame::BinaryVmProgramFullState],
    ) -> usize {
        if states.is_empty() {
            return 0;
        }
        let (frames_by_name, frames_by_name_lower) = self.collect_named_scene_frames();
        let frame_refs_by_name: BTreeMap<String, FrameReferenceId> = frames_by_name
            .iter()
            .map(|(k, &fk)| (k.clone(), self.arena.lookup_reference(fk)))
            .collect();
        let frame_refs_by_name_lower: BTreeMap<String, FrameReferenceId> = frames_by_name_lower
            .iter()
            .map(|(k, &fk)| (k.clone(), self.arena.lookup_reference(fk)))
            .collect();

        let Some(loader) = self.loader.as_mut() else {
            return 0;
        };
        let arena = &self.arena;
        let mut actors_by_identity: BTreeMap<u32, ActorReferenceId> = BTreeMap::new();
        let mut actors_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut actors_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entity_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entity_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detector_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detector_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut global_by_name: BTreeMap<String, usize> = BTreeMap::new();
        let mut global_by_name_lower: BTreeMap<String, usize> = BTreeMap::new();

        {
            let world = &loader.content.actors.world;
            let mut seen = BTreeSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if !seen.insert(actor.identity()) {
                        continue;
                    }
                    actors_by_identity.insert(actor.identity(), actor);
                    if let Some(name) = resolve_actor_stable_name(world, arena, actor) {
                        let lower = name.to_ascii_lowercase();
                        actors_by_name.entry(name.clone()).or_insert(actor);
                        actors_by_name_lower.entry(lower.clone()).or_insert(actor);
                        if world.entity(actor).is_ok() {
                            entity_by_name.entry(name.clone()).or_insert(actor);
                            entity_by_name_lower.entry(lower.clone()).or_insert(actor);
                        }
                        if world.detector(actor).is_ok() {
                            detector_by_name.entry(name).or_insert(actor);
                            detector_by_name_lower.entry(lower).or_insert(actor);
                        }
                    }
                    if let Ok(entity) = world.entity(actor) {
                        if let Some(pname) = entity.program().and_then(resolve_program_stable_name)
                        {
                            let lower = pname.to_ascii_lowercase();
                            entity_by_name.entry(pname).or_insert(actor);
                            entity_by_name_lower.entry(lower).or_insert(actor);
                        }
                    }
                    if let Ok(detector) = world.detector(actor) {
                        if let Some(pname) =
                            detector.program().and_then(resolve_program_stable_name)
                        {
                            let lower = pname.to_ascii_lowercase();
                            detector_by_name.entry(pname).or_insert(actor);
                            detector_by_name_lower.entry(lower).or_insert(actor);
                        }
                    }
                }
            }
            for (idx, program) in loader.content.programs().iter().enumerate() {
                if let Some(pname) = resolve_program_stable_name(program) {
                    let lower = pname.to_ascii_lowercase();
                    global_by_name.entry(pname).or_insert(idx);
                    global_by_name_lower.entry(lower).or_insert(idx);
                }
            }
        }

        let lookup_actor = |name: &str| -> Option<ActorReferenceId> {
            actors_by_name.get(name).copied().or_else(|| {
                actors_by_name_lower
                    .get(&name.to_ascii_lowercase())
                    .copied()
            })
        };
        let lookup_frame = |name: &str| -> Option<FrameReferenceId> {
            frame_refs_by_name.get(name).copied().or_else(|| {
                frame_refs_by_name_lower
                    .get(&name.to_ascii_lowercase())
                    .copied()
            })
        };

        let mut restored = 0usize;
        for state in states {
            let snap = state.to_snapshot();
            let owner_trimmed = state.owner_name.trim();
            match state.kind {
                0 => {
                    let actor = (!owner_trimmed.is_empty())
                        .then(|| {
                            entity_by_name.get(owner_trimmed).copied().or_else(|| {
                                entity_by_name_lower
                                    .get(&owner_trimmed.to_ascii_lowercase())
                                    .copied()
                            })
                        })
                        .flatten()
                        .or_else(|| actors_by_identity.get(&state.owner_id).copied());
                    let Some(actor) = actor else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_entity_program(actor) {
                        if program.restore_full_vm_state(&snap, lookup_actor, lookup_frame) {
                            restored += 1;
                        }
                        let _ = world.return_entity_program(actor, Some(program));
                    }
                }
                1 => {
                    let actor = (!owner_trimmed.is_empty())
                        .then(|| {
                            detector_by_name.get(owner_trimmed).copied().or_else(|| {
                                detector_by_name_lower
                                    .get(&owner_trimmed.to_ascii_lowercase())
                                    .copied()
                            })
                        })
                        .flatten()
                        .or_else(|| actors_by_identity.get(&state.owner_id).copied());
                    let Some(actor) = actor else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_detector_program(actor) {
                        if program.restore_full_vm_state(&snap, lookup_actor, lookup_frame) {
                            restored += 1;
                        }
                        let _ = world.return_detector_program(actor, Some(program));
                    }
                }
                2 => {
                    let idx = (!owner_trimmed.is_empty())
                        .then(|| {
                            global_by_name.get(owner_trimmed).copied().or_else(|| {
                                global_by_name_lower
                                    .get(&owner_trimmed.to_ascii_lowercase())
                                    .copied()
                            })
                        })
                        .flatten()
                        .unwrap_or(state.owner_id as usize);
                    if let Some(program) = loader.content.program_mut(idx) {
                        if program.restore_full_vm_state(&snap, lookup_actor, lookup_frame) {
                            restored += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        restored
    }

    /// Capture live world door, entity/NPC, detector, broken glass, objective,
    /// countdown timer, and unbreakable car states (`WRL1`). Returns `None` when
    /// none of those world records exist on the session.
    pub fn capture_world_actor_state(
        &self,
    ) -> Option<crate::binary_savegame::BinaryWorldActorState> {
        use crate::binary_savegame::{
            BinaryDetectorState, BinaryDoorState, BinaryEntityActorState, BinaryWorldActorState,
            MAX_BROKEN_WORLD_GLASS, MAX_MISSION_OBJECTIVES, MAX_UNBREAKABLE_CARS,
            MAX_WORLD_DETECTORS, MAX_WORLD_DOORS, MAX_WORLD_ENTITIES,
        };

        let mut doors = Vec::new();
        let mut entities = Vec::new();
        let mut detectors = Vec::new();
        let mut unbreakable_cars = Vec::new();
        let mut unbreakable_seen = BTreeSet::new();

        let player_actor = self.resolve_gameplay_player_actor();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            let mut seen = BTreeSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if !seen.insert(actor.identity()) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };

                    if self
                        .gameplay_tick
                        .mission_scripts
                        .unbreakable_cars
                        .contains(&actor.identity())
                        && unbreakable_cars.len() < MAX_UNBREAKABLE_CARS
                    {
                        if let Some(car_name) = resolve_actor_stable_name(world, &self.arena, actor)
                        {
                            if unbreakable_seen.insert(car_name.to_ascii_lowercase()) {
                                unbreakable_cars.push(car_name);
                            }
                        }
                    }

                    match st.vtable {
                        ActorVtable::Door if doors.len() < MAX_WORLD_DOORS => {
                            let Some(frame_name) =
                                resolve_actor_stable_name(world, &self.arena, actor)
                            else {
                                continue;
                            };
                            let Ok(door) = world.door(actor) else {
                                continue;
                            };
                            let active = self
                                .gameplay_tick
                                .active_doors
                                .iter()
                                .find(|d| d.actor == actor);
                            let in_gameinit = (door.flags & DOORF_IN_GAMEINIT) != 0;
                            let open = if let Some(ad) = active {
                                matches!(
                                    ad.motion,
                                    DoorMotionState::Open | DoorMotionState::Opening
                                )
                            } else if in_gameinit {
                                matches!(
                                    door.motion_state(),
                                    Some(DoorMotionState::Open | DoorMotionState::Opening)
                                ) || door.open != 0
                            } else {
                                door.open != 0
                            };
                            let angle = if let Some(ad) = active {
                                finite_or_zero(ad.angle)
                            } else if in_gameinit {
                                finite_or_zero(door.angle)
                            } else if open {
                                finite_or_zero(door.max_angle)
                            } else {
                                0.0
                            };
                            let locked = door.is_locked() || (door.flags & DOORF_LOCKED) != 0;
                            let usable = self
                                .gameplay_tick
                                .restored_door_usable
                                .get(&actor.identity())
                                .copied()
                                .unwrap_or(
                                    (door.flags & DOORF_NO_USE) == 0
                                        && (!in_gameinit || door.using_listed),
                                );
                            doors.push(BinaryDoorState {
                                frame_name,
                                open,
                                locked,
                                usable,
                                angle,
                            });
                        }
                        ActorVtable::Entity | ActorVtable::Human
                            if Some(actor) != player_actor
                                && entities.len() < MAX_WORLD_ENTITIES =>
                        {
                            let Some(frame_name) =
                                resolve_actor_stable_name(world, &self.arena, actor)
                            else {
                                continue;
                            };
                            let frame = self.resolve_live_actor_frame(actor);
                            let pos = frame
                                .and_then(|fk| self.frame_world_or_local_pos(fk))
                                .filter(|p| p.iter().all(|v| v.is_finite()))
                                .unwrap_or_else(|| flush_vec3(st.pos()));
                            let yaw = frame
                                .and_then(|fk| self.arena.state(fk).ok())
                                .map(|fst| {
                                    yaw_from_direction([
                                        fst.world.elements[8],
                                        fst.world.elements[9],
                                        fst.world.elements[10],
                                    ])
                                })
                                .filter(|v| v.is_finite())
                                .unwrap_or_else(|| yaw_from_direction(st.dir()));
                            let yaw = if yaw.is_finite() {
                                wrap_angle(yaw)
                            } else {
                                0.0
                            };
                            let (health, active_weapon_id, in_car_name) =
                                if let Ok(human) = world.human(actor) {
                                    let hp =
                                        finite_or_zero(human.current_properties.float_component(
                                            crate::human_actor::HUMAN_PROPERTY_ENERGY,
                                        ));
                                    let weapon = human.weapon_kind();
                                    let car_name = human.car().and_then(|car_actor| {
                                        resolve_actor_stable_name(world, &self.arena, car_actor)
                                    });
                                    (hp, weapon, car_name)
                                } else {
                                    (0.0, 0, None)
                                };
                            let (ai_state, ai_substate) = if let Ok(entity) = world.entity(actor) {
                                let gi = entity.game_init_state();
                                if gi.ai_state != 0 || gi.ai_substate != 0 {
                                    (gi.ai_state, gi.ai_substate.max(0) as u32)
                                } else if let Some(&(s, sub, _)) = self
                                    .gameplay_tick
                                    .mission_scripts
                                    .entity_ai_states
                                    .get(&actor.identity())
                                {
                                    (s, sub)
                                } else {
                                    (0, 0)
                                }
                            } else {
                                self.gameplay_tick
                                    .mission_scripts
                                    .entity_ai_states
                                    .get(&actor.identity())
                                    .map_or((0, 0), |&(s, sub, _)| (s, sub))
                            };
                            entities.push(BinaryEntityActorState {
                                frame_name,
                                pos: flush_vec3(pos),
                                yaw,
                                health,
                                ai_state,
                                ai_substate,
                                active_weapon_id,
                                dead: st.get_dead(),
                                in_car_name,
                            });
                        }
                        ActorVtable::Detector if detectors.len() < MAX_WORLD_DETECTORS => {
                            let Some(frame_name) =
                                resolve_actor_stable_name(world, &self.arena, actor)
                            else {
                                continue;
                            };
                            let Ok(det) = world.detector(actor) else {
                                continue;
                            };
                            let wait_for_use = det.wait_for_use
                                || self.gameplay_tick.mission_scripts.is_waiting_for_use(actor);
                            detectors.push(BinaryDetectorState {
                                frame_name,
                                signal: i32::from(det.get_signal()),
                                wait_for_use,
                                wait_for_hit: det.wait_for_hit,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }

        let mut broken_world_glass = Vec::new();
        let mut glass_seen = BTreeSet::new();
        for &(frame, _) in &self.gameplay_tick.shattered_glass_frames {
            if broken_world_glass.len() >= MAX_BROKEN_WORLD_GLASS {
                break;
            }
            if let Some(name) = resolve_frame_key_stable_name(&self.arena, frame) {
                if glass_seen.insert(name.to_ascii_lowercase()) {
                    broken_world_glass.push(name);
                }
            }
        }

        let mission_objectives: Vec<i32> = self
            .game_inline
            .objectives()
            .iter()
            .take(MAX_MISSION_OBJECTIVES)
            .map(|&id| id as i32)
            .collect();

        let active_timer_ms = self.indicators.as_ref().and_then(|hud| {
            hud.is_shown(crate::indicators::INDF_TIMER)
                .then(|| hud.timer_get_interval())
        });

        if doors.is_empty()
            && entities.is_empty()
            && detectors.is_empty()
            && broken_world_glass.is_empty()
            && mission_objectives.is_empty()
            && active_timer_ms.is_none()
            && unbreakable_cars.is_empty()
        {
            return None;
        }

        Some(BinaryWorldActorState {
            doors,
            entities,
            detectors,
            broken_world_glass,
            mission_objectives,
            active_timer_ms,
            unbreakable_cars,
        })
    }

    /// Restore live world door, entity/NPC, detector, broken glass, objective,
    /// countdown timer, and unbreakable car states from a `WRL1` payload with
    /// zero frame/using-object leaks.
    pub fn restore_world_actor_state(
        &mut self,
        world_state: &crate::binary_savegame::BinaryWorldActorState,
    ) {
        let (frames_by_name, frames_by_name_lower) = self.collect_named_scene_frames();

        // Build deterministic name -> actor lookup tables from live ActorWorld.
        let mut doors_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut doors_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entities_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut entities_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detectors_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut detectors_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut cars_by_name: BTreeMap<String, ActorReferenceId> = BTreeMap::new();
        let mut cars_by_name_lower: BTreeMap<String, ActorReferenceId> = BTreeMap::new();

        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            let mut seen = BTreeSet::new();
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if !seen.insert(actor.identity()) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    let Some(name) = resolve_actor_stable_name(world, &self.arena, actor) else {
                        continue;
                    };
                    let lower = name.to_ascii_lowercase();
                    match st.vtable {
                        ActorVtable::Door => {
                            doors_by_name.entry(name).or_insert(actor);
                            doors_by_name_lower.entry(lower).or_insert(actor);
                        }
                        ActorVtable::Entity | ActorVtable::Human => {
                            entities_by_name.entry(name).or_insert(actor);
                            entities_by_name_lower.entry(lower).or_insert(actor);
                        }
                        ActorVtable::Detector => {
                            detectors_by_name.entry(name).or_insert(actor);
                            detectors_by_name_lower.entry(lower).or_insert(actor);
                        }
                        ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar => {
                            cars_by_name.entry(name).or_insert(actor);
                            cars_by_name_lower.entry(lower).or_insert(actor);
                        }
                        _ => {}
                    }
                }
            }
        }

        // 1. Restore C_door actors (locked, usable, open/closed, angle).
        self.gameplay_tick.restored_door_usable.clear();
        for saved in &world_state.doors {
            let key = saved.frame_name.trim();
            let Some(actor) = doors_by_name
                .get(key)
                .copied()
                .or_else(|| doors_by_name_lower.get(&key.to_ascii_lowercase()).copied())
            else {
                continue;
            };
            let door_meta = self.loader.as_mut().and_then(|loader| {
                let world = &mut loader.content.actors.world;
                let _ = world.set_door_locked(actor, saved.locked);
                let door = world.door(actor).ok()?;
                let in_gameinit = (door.flags & DOORF_IN_GAMEINIT) != 0;
                let max_angle = if door.max_angle.is_finite() && door.max_angle.abs() > 0.05 {
                    door.max_angle.abs().clamp(0.1, 3.0)
                } else {
                    std::f32::consts::FRAC_PI_2
                };
                let open_speed = if door.open_speed.is_finite() && door.open_speed > 1e-5 {
                    door.open_speed.clamp(0.0005, 0.05)
                } else {
                    0.004
                };
                let close_speed = if door.close_speed.is_finite() && door.close_speed > 1e-5 {
                    door.close_speed.clamp(0.0005, 0.05)
                } else {
                    0.004
                };
                let reverse = door.reverse != 0;
                let mut needs_usable_override = !in_gameinit;
                if in_gameinit {
                    let _ = world.door_enable_using(actor, saved.usable, &mut self.using_object);
                    if let Ok(updated) = world.door(actor) {
                        let effective = (updated.flags & DOORF_NO_USE) == 0 && updated.using_listed;
                        if effective != saved.usable {
                            needs_usable_override = true;
                        }
                    }
                    let angle = finite_or_zero(saved.angle);
                    let percent = if saved.open || angle.abs() > 1e-4 {
                        if max_angle > 1e-4 {
                            (angle / max_angle * 100.0).clamp(0.0, 100.0)
                        } else if saved.open {
                            100.0
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    let _ = world.door_set_open_pose(
                        &mut self.arena,
                        &mut self.collision,
                        actor,
                        percent,
                    );
                }
                Some((
                    in_gameinit,
                    needs_usable_override,
                    max_angle,
                    open_speed,
                    close_speed,
                    reverse,
                ))
            });
            if let Some((_, true, _, _, _, _)) = door_meta {
                self.gameplay_tick
                    .restored_door_usable
                    .insert(actor.identity(), saved.usable);
            }
            if let Some((false, _, max_angle, open_speed, close_speed, reverse)) = door_meta {
                let angle = if saved.angle.is_finite() && saved.angle.abs() > 1e-4 {
                    saved
                        .angle
                        .clamp(-std::f32::consts::PI, std::f32::consts::PI)
                } else if saved.open {
                    max_angle
                } else {
                    0.0
                };
                if saved.open || angle.abs() > 1e-4 {
                    if let Some(door_frame) = self.resolve_live_actor_frame(actor) {
                        let orig_rot =
                            self.arena
                                .graph
                                .frame_rotation(door_frame)
                                .unwrap_or(SQuat {
                                    wxyz: [1.0, 0.0, 0.0, 0.0],
                                });
                        self.gameplay_tick.active_doors.push(ActiveDoorState {
                            actor,
                            frame: door_frame,
                            orig_rot,
                            base_rot: orig_rot,
                            angle,
                            max_angle,
                            open_speed,
                            close_speed,
                            reverse,
                            motion: if saved.open {
                                DoorMotionState::Open
                            } else {
                                DoorMotionState::Closed
                            },
                        });
                        Self::apply_door_frame_rotation(
                            &mut self.arena,
                            door_frame,
                            orig_rot,
                            reverse,
                            angle,
                        );
                    }
                }
            }
        }

        // 2. Restore C_entity / mission human actors (pos, yaw, health, AI state, weapon, dead, car seat).
        let primary_sector = self
            .scene()
            .ok()
            .flatten()
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let car_frames: BTreeSet<u32> = cars_by_name
            .values()
            .filter_map(|&car| self.resolve_live_actor_frame(car).map(|fk| fk.0))
            .collect();
        for saved in &world_state.entities {
            let key = saved.frame_name.trim();
            let Some(actor) = entities_by_name.get(key).copied().or_else(|| {
                entities_by_name_lower
                    .get(&key.to_ascii_lowercase())
                    .copied()
            }) else {
                continue;
            };
            let clean_pos = flush_vec3(saved.pos);
            let dir = direction_from_yaw(wrap_angle(finite_or_zero(saved.yaw)));
            let car_actor = saved.in_car_name.as_deref().and_then(|car_name| {
                let ckey = car_name.trim();
                cars_by_name
                    .get(ckey)
                    .copied()
                    .or_else(|| cars_by_name_lower.get(&ckey.to_ascii_lowercase()).copied())
            });
            let prev_car = self.loader.as_ref().and_then(|loader| {
                loader
                    .content
                    .actors
                    .world
                    .human_car(actor)
                    .ok()
                    .flatten()
                    .flatten()
            });
            let car_frame = car_actor.and_then(|car| self.resolve_live_actor_frame(car));
            if let Some(frame) = self.resolve_live_actor_frame(actor) {
                city_tick::save_frame_state_once(
                    &self.arena,
                    &mut self.gameplay_tick.city_tick.saved_frames,
                    frame,
                );
                let current_parent = self.arena.links(frame).ok().and_then(|links| links.parent);
                if let Some(cframe) = car_frame {
                    if current_parent != Some(cframe) {
                        let _ = self.arena.link_frame(frame, Some(cframe), 0);
                    }
                } else if (prev_car.is_some()
                    || current_parent.is_some_and(|parent| car_frames.contains(&parent.0)))
                    && current_parent != primary_sector
                {
                    let _ = self.arena.link_frame(frame, primary_sector, 0);
                }
                let local_pos = self.world_pos_to_frame_local(frame, clean_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                let _ = self.arena.set_frame_direction(frame, dir, 0.0);
                let _ = self.arena.update_frame(frame);
            }
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let desired_act_state = if saved.dead {
                    ACTSTATE_NONE
                } else {
                    ACTSTATE_ACTIVE
                };
                if let Ok(base) = world.state_mut_inner(actor) {
                    base.set_pos(clean_pos);
                    base.set_dir(dir);
                    base.set_alive(!saved.dead);
                    if base.act_state() != desired_act_state {
                        base.store_act_state(desired_act_state);
                        *self.game_inline.act_state_changed_mut() = true;
                    }
                }
                let _ = world.set_actor_dead(actor, saved.dead);
                let _ = world.set_human_property(
                    actor,
                    crate::human_actor::HUMAN_PROPERTY_ENERGY,
                    finite_or_zero(saved.health).max(0.0),
                );
                if let Ok(human) = world.human_mut(actor) {
                    human.set_alive(!saved.dead);
                    human.set_weapon_kind(saved.active_weapon_id);
                }
                let _ = world.set_human_car(actor, car_actor);
                if let Ok(entity) = world.entity_mut(actor) {
                    let gi = entity.game_init_state_mut();
                    gi.ai_state = saved.ai_state;
                    gi.ai_substate = saved.ai_substate as i32;
                }
                let _ = world.sync_on_foot_collisions(&mut self.arena, &mut self.collision, actor);
            }
            if saved.ai_state != 0 || saved.ai_substate != 0 {
                self.gameplay_tick
                    .mission_scripts
                    .entity_ai_states
                    .insert(actor.identity(), (saved.ai_state, saved.ai_substate, 0));
            } else {
                self.gameplay_tick
                    .mission_scripts
                    .entity_ai_states
                    .remove(&actor.identity());
            }
        }

        // 3. Restore C_detector actors (signal, wait_for_hit, wait_for_use).
        for saved in &world_state.detectors {
            let key = saved.frame_name.trim();
            let Some(actor) = detectors_by_name.get(key).copied().or_else(|| {
                detectors_by_name_lower
                    .get(&key.to_ascii_lowercase())
                    .copied()
            }) else {
                continue;
            };
            if let Some(loader) = self.loader.as_mut() {
                let world = &mut loader.content.actors.world;
                let _ = world.set_detector_signal(actor, saved.signal != 0);
                if let Ok(mut flags) = world.detector_collision_flags(actor) {
                    flags.wait_for_hit = saved.wait_for_hit;
                    let _ = world.set_detector_collision_flags(actor, flags);
                }
                if saved.wait_for_use {
                    if !self.gameplay_tick.mission_scripts.is_waiting_for_use(actor) {
                        let entry = mission_script_tick::DetectorWaitForUseEntry {
                            actor,
                            action: 0,
                            in_sector: false,
                        };
                        let _ = entry.arm(
                            world,
                            &mut self.arena,
                            &mut self.using_object,
                            &mut self.gameplay_tick.mission_scripts.waiting_for_use,
                        );
                    }
                } else {
                    self.gameplay_tick
                        .mission_scripts
                        .waiting_for_use
                        .retain(|entry| entry.actor != actor);
                    let _ = self
                        .using_object
                        .del_object(crate::using_object::UsingObjectId::Detector(actor));
                }
            }
        }

        // 4. Re-hide broken world glass frames while saving original on-state for zero-leak teardown.
        for glass_name in &world_state.broken_world_glass {
            let key = glass_name.trim();
            let Some(frame) = frames_by_name
                .get(key)
                .copied()
                .or_else(|| frames_by_name_lower.get(&key.to_ascii_lowercase()).copied())
            else {
                continue;
            };
            if self.arena.frame(frame).is_err()
                || self
                    .gameplay_tick
                    .shattered_glass_frames
                    .iter()
                    .any(|&(f, _)| f == frame)
            {
                continue;
            }
            let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
            if orig_on != 0 {
                self.gameplay_tick
                    .shattered_glass_frames
                    .push((frame, orig_on));
                let _ = self.arena.set_frame_on(frame, 0);
            }
        }

        // 5. Restore active script objectives.
        self.game_inline.mission_objectives_clear();
        for &obj_id in &world_state.mission_objectives {
            if obj_id > 0 {
                self.game_inline.mission_objectives_add(obj_id as u32);
            }
        }

        // 6. Restore countdown timer state.
        if let Some(hud) = self.indicators.as_mut() {
            if let Some(timer_ms) = world_state.active_timer_ms {
                hud.add_flags(crate::indicators::INDF_TIMER);
                hud.timer_set_interval(timer_ms);
            } else {
                self.game_inline.timer_off();
                hud.remove_flags(crate::indicators::INDF_TIMER);
            }
        }

        // 7. Restore script-protected unbreakable cars.
        self.gameplay_tick.mission_scripts.unbreakable_cars.clear();
        for car_name in &world_state.unbreakable_cars {
            let key = car_name.trim();
            if let Some(car_actor) = cars_by_name
                .get(key)
                .copied()
                .or_else(|| cars_by_name_lower.get(&key.to_ascii_lowercase()).copied())
            {
                self.gameplay_tick
                    .mission_scripts
                    .unbreakable_cars
                    .insert(car_actor.identity());
            }
        }
        if !self.actor_lists.needs_mission_init() {
            mission_script_tick::synchronize_actor_lists(self);
        }
    }

    /// Restore live `Ready` `C_program` VM execution states from `VMS1` binary
    /// save records, safely clamping each `program_counter` strictly below its
    /// active instruction count. Returns the number of restored VM programs.
    pub fn restore_vm_program_states(
        &mut self,
        states: &[crate::binary_savegame::BinaryVmProgramState],
    ) -> usize {
        if states.is_empty() {
            return 0;
        }
        let Some(loader) = self.loader.as_mut() else {
            return 0;
        };
        let needs_actor_map = states.iter().any(|s| s.kind == 0 || s.kind == 1);
        let mut actors_by_identity = BTreeMap::new();
        if needs_actor_map {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    if let Some(actor) = *slot {
                        actors_by_identity.entry(actor.identity()).or_insert(actor);
                    }
                }
            }
        }

        let mut restored = 0usize;
        for state in states {
            match state.kind {
                0 => {
                    let Some(&actor) = actors_by_identity.get(&state.owner_id) else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_entity_program(actor) {
                        if program.restore_vm_state(
                            state.program_counter,
                            state.elapsed,
                            state.command_time,
                            state.continuation != 0,
                            &state.floats,
                        ) {
                            restored += 1;
                        }
                        let _ = world.return_entity_program(actor, Some(program));
                    }
                }
                1 => {
                    let Some(&actor) = actors_by_identity.get(&state.owner_id) else {
                        continue;
                    };
                    let world = &mut loader.content.actors.world;
                    if let Ok(Some(mut program)) = world.take_detector_program(actor) {
                        if program.restore_vm_state(
                            state.program_counter,
                            state.elapsed,
                            state.command_time,
                            state.continuation != 0,
                            &state.floats,
                        ) {
                            restored += 1;
                        }
                        let _ = world.return_detector_program(actor, Some(program));
                    }
                }
                2 => {
                    if let Some(program) = loader.content.program_mut(state.owner_id as usize) {
                        if program.restore_vm_state(
                            state.program_counter,
                            state.elapsed,
                            state.command_time,
                            state.continuation != 0,
                            &state.floats,
                        ) {
                            restored += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        restored
    }

    pub(super) fn find_any_live_car_actor(
        &self,
        near_pos: [f32; 3],
    ) -> Option<(ActorReferenceId, FrameKey)> {
        let loader = self.loader.as_ref()?;
        let world = &loader.content.actors.world;
        let mut best: Option<(ActorReferenceId, FrameKey, f32)> = None;
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(st) = world.state(actor) else {
                    continue;
                };
                if !matches!(
                    st.vtable,
                    ActorVtable::Car | ActorVtable::CarEx | ActorVtable::TrafficCar
                ) {
                    continue;
                }
                let Some(cframe) = self.resolve_live_actor_frame(actor) else {
                    continue;
                };
                let cpos = self.frame_world_or_local_pos(cframe).unwrap_or(st.pos());
                let dist_sq = if near_pos.iter().all(|v| v.is_finite())
                    && cpos.iter().all(|v| v.is_finite())
                {
                    let dx = cpos[0] - near_pos[0];
                    let dz = cpos[2] - near_pos[2];
                    dx * dx + dz * dz
                } else {
                    0.0
                };
                if best.is_none_or(|(_, _, bd)| dist_sq < bd) {
                    best = Some((actor, cframe, dist_sq));
                }
            }
        }
        best.map(|(a, f, _)| (a, f))
    }

    pub(super) fn exit_car_for_restore(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Result<(), String> {
        let passenger = self.player_is_passenger();
        let Some(car_actor) = self.gameplay_tick.in_car.take() else {
            return Ok(());
        };
        if self.resolve_live_actor_frame(car_actor).is_some()
            && !passenger
            && !self.gameplay_tick.unlocked_cars.contains(&car_actor)
        {
            self.gameplay_tick.unlocked_cars.push(car_actor);
        }
        if let Some(pframe) = player_frame {
            let restore_parent = self
                .gameplay_tick
                .player_pre_car_parent
                .take()
                .filter(|&parent| self.arena.frame(parent).is_ok())
                .or(primary_sector);
            let _ = self.arena.link_frame(pframe, restore_parent, 0);
            let _ = self.arena.set_frame_on(pframe, 1);
            let _ = self.arena.update_frame(pframe);
            let exit_key =
                self.desired_player_anim_key(&GameplayInputState::default(), false, false);
            self.apply_player_blended_animation(pframe, exit_key, 0, 0.0, true)?;
        } else {
            self.gameplay_tick.player_pre_car_parent = None;
        }
        let _ = self.leave_gameplay_seat(player_actor);
        self.restore_saved_brake_lights();
        self.gameplay_tick.punctured_wheel_spark_positions.clear();
        self.gameplay_tick.car_speed_mps = 0.0;
        self.gameplay_tick.prev_car_speed_mps = 0.0;
        self.gameplay_tick.car_steer_rad = 0.0;
        self.gameplay_tick.car_gear = 0;
        self.gameplay_tick.car_rpm = 0.0;
        self.gameplay_tick.engine_smoke_alpha = 0.0;
        self.gameplay_tick.vehicle_drive = VehicleDriveState::default();
        let mut settings = GameplayCameraSettings;
        let _ = self
            .camera_runtime
            .set_car(&mut self.arena, None, &mut settings);
        if let Some(indicators) = self.indicators.as_mut() {
            indicators.radar_set_player_car(None);
            indicators.remove_flags(INDF_TACHOMETR);
        }
        Ok(())
    }

    pub(super) fn setup_extreme_challenge_for_restore(
        &mut self,
        index: usize,
        player_xz: [f32; 2],
        accepted: bool,
    ) {
        let clamped = index.min(crate::campaign_missions::EXTREME_CHALLENGE_COUNT - 1);
        let spec = &crate::campaign_missions::EXTREME_CHALLENGES[clamped];
        let chapter = &mut self.gameplay_tick.campaign_chapter;
        let yaw = finite_or_zero(chapter.extreme.start_yaw);
        let project = |origin: [f32; 2], local: [f32; 2]| -> [f32; 2] {
            let (sin_y, cos_y) = yaw.sin_cos();
            let fwd = [sin_y, cos_y];
            let right = [cos_y, -sin_y];
            [
                origin[0] + right[0] * local[0] + fwd[0] * local[1],
                origin[1] + right[1] * local[0] + fwd[1] * local[1],
            ]
        };

        let beacon_xz = project(chapter.spawn_xz, spec.beacon_offset_xz);
        let enemy_count =
            (spec.enemy_count as usize).min(crate::campaign_missions::CAMPAIGN_MAX_ENEMIES);
        let mut enemies = [crate::campaign_missions::ChapterEnemy::default();
            crate::campaign_missions::CAMPAIGN_MAX_ENEMIES];
        for (i, slot) in enemies.iter_mut().take(enemy_count).enumerate() {
            let spread = if enemy_count <= 1 {
                0.0
            } else {
                let frac = (i as f32) / ((enemy_count - 1) as f32);
                (frac - 0.5) * 2.2
            };
            let radius = 2.5 + ((i % 2) as f32) * 1.5;
            let (s, c) = spread.sin_cos();
            let local_offset = [
                spec.target_offset_xz[0] + s * radius,
                spec.target_offset_xz[1] + c * radius,
            ];
            let anchor_xz = project(beacon_xz, local_offset);
            *slot = crate::campaign_missions::ChapterEnemy {
                anchor_xz,
                pos_xz: anchor_xz,
                hp: 100.0,
                max_hp: 100.0,
                alive: true,
                patrol_phase: (i as f32) * 1.3,
            };
        }

        chapter.extreme.active = true;
        chapter.extreme.current_index = clamped;
        chapter.extreme.waving_man_beacon_xz = beacon_xz;
        chapter.extreme.challenge_accepted = accepted;
        chapter.extreme.active_banner = Some(spec.czech_banner);
        chapter.target_xz = if accepted {
            project(beacon_xz, spec.target_offset_xz)
        } else {
            beacon_xz
        };
        chapter.enemies = enemies;
        chapter.enemy_count = enemy_count;
        chapter.medkit_used = false;
        chapter.medkit_xz = Some(project(
            chapter.spawn_xz,
            [
                spec.beacon_offset_xz[0] * 0.5 + 2.5,
                spec.beacon_offset_xz[1] * 0.5,
            ],
        ));
        chapter.distance_to_target_m = dist_xz_finite(player_xz, chapter.target_xz).unwrap_or(0.0);
    }

    /// Restore a full mid-mission [`crate::binary_savegame::BinarySaveSnapshot`]
    /// onto live gameplay state, player/car transforms, weapons, economy,
    /// campaign enemies, standalone hostiles, Extreme rotation, police pursuit,
    /// and Racing Championship standings without leaking host visuals.
    pub fn apply_binary_save_snapshot(
        &mut self,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let saved_race = self.validate_save_target(snapshot)?;
        // 1. Ensure scene initialization has completed BEFORE restoring saved state
        //    so Tick 1 (`initialized_from_scene == false`) never clobbers restored pose/state.
        self.ensure_initialized_from_scene()?;

        if let Some(settings) = saved_race {
            self.restore_script_race_owner(settings)?;
        }

        // 2. Tear down transient & M42 visual state cleanly before overwriting actor/hostile tables.
        self.release_garage_spawned_car();
        self.release_police_roadblocks();
        self.release_hostile_visuals();
        self.release_dropped_weapons();
        self.restore_active_doors();
        self.cancel_lockpick();
        self.restore_vehicle_damage()?;
        self.restore_vehicle_deform_backups();
        self.restore_punctured_wheels();
        self.restore_shattered_glass_frames();
        self.restore_car_entry_transition();
        self.restore_carjacked_drivers();
        self.gameplay_tick.restored_door_usable.clear();
        self.gameplay_tick.world_decals.clear();
        self.gameplay_tick.ledge_vault = None;
        self.gameplay_tick.grenade_explosions.clear();
        self.reset_lip_sync_state();
        self.gameplay_tick.hostile_ai.clear();
        self.gameplay_tick.native_ai.reset_dynamic_state();
        self.gameplay_tick.combat_targets.clear();
        self.gameplay_tick.combat_target_y.clear();
        self.gameplay_tick.last_shot_hit_zone = None;
        self.gameplay_tick.fuel_empty_toast_cooldown_ms = 0;

        // 3. Enable Racing Championship mode before restoring pose/speed/standings when saved.
        let restore_championship = snapshot.restores_championship();
        if restore_championship && !self.gameplay_tick.championship.active {
            self.enable_racing_championship()?;
        } else if !restore_championship && self.gameplay_tick.race_grid.is_some() {
            self.gameplay_tick.championship = Default::default();
        }

        if self.gameplay_tick.race_grid.is_some() {
            self.restore_race_grid(snapshot)?;
        }
        self.gameplay_tick.elapsed_ms = u64::from(snapshot.elapsed_ms);

        // Restore player health & game-over state.
        let max_hp = snapshot.player.max_health.max(1);
        let hp = snapshot.player.health.clamp(0, max_hp);
        self.restore_player_lives(hp, max_hp);

        // Restore all 6 weapon slots, active slot, and holster state.
        for (dst, &(loaded, reserve)) in self
            .gameplay_tick
            .weapons
            .slots
            .iter_mut()
            .zip(snapshot.player.weapon_slots.iter())
        {
            dst.loaded = loaded.min(u32::from(u16::MAX)) as u16;
            dst.reserve = reserve.min(u32::from(u16::MAX)) as u16;
        }
        self.gameplay_tick.weapons.active_slot = usize::from(snapshot.player.active_slot)
            .min(self.gameplay_tick.weapons.slots.len() - 1);
        self.gameplay_tick.weapons.holstered = snapshot.player.holstered;
        self.gameplay_tick.salieri_garage.stored_cars = snapshot.extensions.garage_cars.clone();
        self.gameplay_tick.salieri_garage.close();
        self.gameplay_tick.salieri_garage.selected_index = 0;
        self.gameplay_tick.yellow_pete_gunshop.close();
        self.gameplay_tick.yellow_pete_gunshop.selected_index = 0;
        self.gameplay_tick.weapons.item_ammo = [None; 15];
        if snapshot.extensions.unlocked_weapons_mask != 0 {
            self.gameplay_tick.weapons.unlocked_weapons_mask =
                snapshot.extensions.unlocked_weapons_mask;
            self.gameplay_tick.weapons.slot_item_ids = snapshot.extensions.slot_weapon_ids;
            for (idx, &item_id) in snapshot.extensions.slot_weapon_ids.iter().enumerate() {
                if let Some(spec) = crate::combat_gameplay::mafia_weapon_spec(item_id) {
                    let slot = &mut self.gameplay_tick.weapons.slots[idx];
                    slot.label = spec.hud_label;
                    slot.cooldown_ms = spec.cooldown_ms;
                    slot.is_throwable =
                        spec.kind == crate::combat_gameplay::MafiaWeaponKind::Thrown;
                    slot.mag_size = match spec.kind {
                        crate::combat_gameplay::MafiaWeaponKind::Melee => 0,
                        crate::combat_gameplay::MafiaWeaponKind::Thrown => {
                            if item_id == crate::combat_gameplay::GAMEITEM_MOLOTOV {
                                crate::combat_gameplay::MOLOTOV_MAX_AMMO as u16
                            } else {
                                crate::combat_gameplay::GRENADE_MAX_AMMO as u16
                            }
                        }
                        _ => spec.mag_size.min(u32::from(u16::MAX)) as u16,
                    };
                }
            }
        } else {
            let defaults = LiveWeaponInventory::default();
            self.gameplay_tick.weapons.unlocked_weapons_mask =
                crate::combat_gameplay::DEFAULT_UNLOCKED_WEAPONS_MASK;
            self.gameplay_tick.weapons.slot_item_ids =
                crate::combat_gameplay::DEFAULT_SLOT_ITEM_IDS;
            for (dst, def) in self
                .gameplay_tick
                .weapons
                .slots
                .iter_mut()
                .zip(defaults.slots.iter())
            {
                dst.label = def.label;
                dst.cooldown_ms = def.cooldown_ms;
                dst.is_throwable = def.is_throwable;
                dst.mag_size = def.mag_size;
            }
        }
        if snapshot.extensions.item_ammo.iter().any(Option::is_some) {
            self.gameplay_tick.weapons.item_ammo = snapshot.extensions.item_ammo;
        }
        for idx in 0..self.gameplay_tick.weapons.slots.len() {
            let item_id = self.gameplay_tick.weapons.slot_item_ids[idx];
            if let Some(spec_idx) = crate::combat_gameplay::mafia_weapon_spec_index(item_id) {
                let slot = self.gameplay_tick.weapons.slots[idx];
                self.gameplay_tick.weapons.item_ammo[spec_idx] = Some((slot.loaded, slot.reserve));
            }
        }
        self.restore_sniper_scope_fov();

        // Restore car telemetry. Headlights need the final seat owner below.
        if let Some(car) = snapshot.car {
            self.gameplay_tick.combat.car_health = finite_or_zero(car.car_health).clamp(0.0, 100.0);
            self.gameplay_tick.combat.car_fuel = finite_or_zero(car.car_fuel).clamp(0.0, 1.0);
        }

        // 4. Explicitly reconcile `snapshot.player.in_car` BEFORE applying pose & car speed.
        let primary_sector = self
            .scene()
            .ok()
            .flatten()
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame());
        let player_actor = self.resolve_gameplay_player_actor();
        let player_frame = self.resolve_gameplay_player_frame(player_actor);

        self.prepare_saved_traffic(&snapshot.extensions.vehicles, primary_sector)?;
        let saved_vehicle = snapshot.extensions.vehicles.iter().find(|car| car.tracked);
        let saved_actor = saved_vehicle.and_then(|car| self.saved_vehicle_actor(car));
        if saved_actor.is_some_and(|(actor, _)| !self.gameplay_tick.race_allows_car(actor)) {
            return Err("saved driver does not own the selected racer".into());
        }
        if saved_vehicle.is_some() && saved_actor.is_none() {
            // A stale model/slot must not transfer its legacy gauges to a different car.
            self.gameplay_tick.combat.car_health = crate::combat_gameplay::DEFAULT_CAR_HEALTH;
            self.gameplay_tick.combat.car_fuel = crate::combat_gameplay::DEFAULT_CAR_FUEL;
        }
        if self.gameplay_tick.in_car.is_some()
            && (!snapshot.player.in_car
                || (saved_vehicle.is_some()
                    && saved_actor.map(|(actor, _)| actor) != self.gameplay_tick.in_car))
        {
            self.exit_car_for_restore(player_actor, player_frame, primary_sector)?;
        }
        if snapshot.player.in_car && self.gameplay_tick.in_car.is_none() {
            if let Some(pframe) = player_frame {
                let search_pos = snapshot.car.map_or(snapshot.player.pos, |c| c.pos);
                let target_car = if saved_vehicle.is_some() {
                    saved_actor
                } else {
                    self.gameplay_tick
                        .unlocked_cars
                        .last()
                        .copied()
                        .and_then(|actor| {
                            self.resolve_live_actor_frame(actor)
                                .map(|frame| (actor, frame))
                        })
                        .or_else(|| self.find_nearest_boardable_car(search_pos))
                        .or_else(|| {
                            self.gameplay_tick
                                .initial_spawn_pos
                                .and_then(|sp| self.find_nearest_boardable_car(sp))
                        })
                        .or_else(|| self.find_any_live_car_actor(search_pos))
                };
                if let Some((car_actor, car_frame)) = target_car {
                    self.board_car_immediately(car_actor, car_frame, player_actor, pframe)?;
                }
            }
        }

        // Boarding installs the rider's current preference. Restore the saved
        // preference only once the final driver/passenger state is known.
        if let Some(car) = snapshot.car {
            self.set_player_speed_limiter(car.speed_limiter_on);
        }

        // 5. Apply saved player pose and vehicle pose/speed cleanly.
        if snapshot.player.in_car && self.gameplay_tick.in_car.is_some() {
            if let Some(car) = snapshot.car {
                let _ = self.apply_saved_player_pose(car.pos, car.yaw);
                let spd = finite_or_zero(car.speed_mps);
                self.gameplay_tick.car_speed_mps = spd;
                self.gameplay_tick.prev_car_speed_mps = spd;
                self.gameplay_tick.vehicle_drive.speed_mps = spd;
            } else {
                let _ = self.apply_saved_player_pose(snapshot.player.pos, snapshot.player.yaw);
            }
        } else {
            let _ = self.apply_saved_player_pose(snapshot.player.pos, snapshot.player.yaw);
            if let Some(car) = snapshot.car.filter(|_| saved_vehicle.is_none()) {
                let parked_car = self
                    .gameplay_tick
                    .unlocked_cars
                    .last()
                    .copied()
                    .and_then(|actor| {
                        self.resolve_live_actor_frame(actor)
                            .map(|frame| (actor, frame))
                    })
                    .or_else(|| self.find_any_live_car_actor(car.pos));
                if let Some((car_actor, cframe)) = parked_car {
                    if car.pos.iter().all(|v| v.is_finite()) {
                        let clean_pos = flush_vec3(car.pos);
                        let local_pos = self.world_pos_to_frame_local(cframe, clean_pos);
                        let _ = self.arena.set_frame_position(cframe, local_pos);
                        if let Some(loader) = self.loader.as_mut() {
                            if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor)
                            {
                                base.set_pos(clean_pos);
                            }
                        }
                    }
                    if car.yaw.is_finite() {
                        let dir = direction_from_yaw(wrap_angle(car.yaw));
                        let _ = self.arena.set_frame_direction(cframe, dir, 0.0);
                        if let Some(loader) = self.loader.as_mut() {
                            if let Ok(base) = loader.content.actors.world.state_mut_inner(car_actor)
                            {
                                base.set_dir(dir);
                            }
                        }
                    }
                    let _ = self.arena.update_frame(cframe);
                }
            }
        }

        self.apply_saved_vehicle_damage(snapshot)?;
        self.gameplay_tick.city_tick.headlights_override = snapshot
            .car
            .filter(|_| snapshot.player.in_car && !self.gameplay_tick.player_vehicle_disabled())
            .and_then(|saved| {
                self.player_driven_car()
                    .map(|car| (car, saved.headlights_on))
            });

        // Restore Freeride economy cash, completed fares, and fines paid.
        self.gameplay_tick.freeride_economy.cash_usd = snapshot.cash_usd.max(0);
        self.gameplay_tick.freeride_economy.fares_completed = snapshot.fares_completed;
        self.gameplay_tick.freeride_economy.fines_paid = snapshot.fines_paid;

        // 6. Restore campaign chapter phase, Extreme sub-mission targets/beacon, and enemy states.
        let is_extreme = self.gameplay_tick.campaign_chapter.extreme.active
            || snapshot.mission_name.eq_ignore_ascii_case("EXTREME");
        if !self.gameplay_tick.campaign_chapter.active
            && is_extreme
            && !snapshot.has_vm_or_world_state()
        {
            self.gameplay_tick.campaign_chapter =
                crate::campaign_missions::CampaignChapterState::for_synthetic_fallback(
                    "EXTREME",
                    snapshot.player.pos,
                    snapshot.player.yaw,
                );
        }
        let restored_phase = match snapshot.chapter_phase {
            1 => crate::campaign_missions::ChapterPhase::EliminateHostiles,
            2 => crate::campaign_missions::ChapterPhase::ReachExit,
            3 => crate::campaign_missions::ChapterPhase::Complete,
            _ => crate::campaign_missions::ChapterPhase::ActiveObjective,
        };
        if self.gameplay_tick.campaign_chapter.active || !snapshot.enemies.is_empty() {
            if is_extreme {
                let clamped_idx = (snapshot.extreme_current_index as usize)
                    .min(crate::campaign_missions::EXTREME_CHALLENGE_COUNT - 1);
                let player_xz = [
                    finite_or_zero(snapshot.player.pos[0]),
                    finite_or_zero(snapshot.player.pos[2]),
                ];
                self.setup_extreme_challenge_for_restore(
                    clamped_idx,
                    player_xz,
                    snapshot.extreme_challenge_accepted,
                );
                self.gameplay_tick.campaign_chapter.extreme.completed_mask =
                    snapshot.extreme_completed_mask;
                self.gameplay_tick.campaign_chapter.extreme.unlocked_count =
                    self.gameplay_tick
                        .campaign_chapter
                        .extreme
                        .completed_count() as u8;
            }
            self.gameplay_tick.campaign_chapter.phase = restored_phase;
            if !snapshot.enemies.is_empty() {
                let mut max_count = 0usize;
                for slot in &mut self.gameplay_tick.campaign_chapter.enemies {
                    slot.alive = false;
                    slot.hp = 0.0;
                }
                for saved_e in &snapshot.enemies {
                    let idx = saved_e.index as usize;
                    if idx < crate::campaign_missions::CAMPAIGN_MAX_ENEMIES {
                        let slot = &mut self.gameplay_tick.campaign_chapter.enemies[idx];
                        slot.anchor_xz = [
                            finite_or_zero(saved_e.anchor_xz[0]),
                            finite_or_zero(saved_e.anchor_xz[1]),
                        ];
                        slot.pos_xz = [
                            finite_or_zero(saved_e.pos_xz[0]),
                            finite_or_zero(saved_e.pos_xz[1]),
                        ];
                        slot.hp = finite_or_zero(saved_e.hp).max(0.0);
                        slot.max_hp = finite_or_zero(saved_e.max_hp).max(1.0);
                        slot.alive = saved_e.alive && slot.hp > 0.0;
                        max_count = max_count.max(idx + 1);
                    }
                }
                self.gameplay_tick.campaign_chapter.enemy_count = max_count;
            }
        }

        self.gameplay_tick.campaign_chapter.medkit_used = snapshot.extensions.medkit_used;
        if self.gameplay_tick.mise14_parnik.active {
            self.gameplay_tick.mise14_parnik.phase = match snapshot.extensions.parnik_phase {
                1 => crate::campaign_missions::ParnikPhase::EliminateCouncilman,
                2 => crate::campaign_missions::ParnikPhase::EscapeToBoat,
                3 => crate::campaign_missions::ParnikPhase::MissionComplete,
                _ => crate::campaign_missions::ParnikPhase::FindCouncilman,
            };
        }

        // Re-register living campaign chapter enemies into `hostile_ai`.
        let ground_y = finite_or_zero(snapshot.player.pos[1]);
        if self.gameplay_tick.campaign_chapter.active {
            for (idx, enemy) in self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .enumerate()
            {
                if !enemy.alive {
                    continue;
                }
                let id = (idx + 1) as u32;
                let e_hp = enemy.hp.ceil().max(1.0) as i32;
                let ey = self.query_ground_height([enemy.pos_xz[0], ground_y, enemy.pos_xz[1]]);
                self.gameplay_tick.hostile_ai.register_shooter(
                    crate::combat_gameplay::HostileCombatant::new(
                        id,
                        [enemy.pos_xz[0], ey, enemy.pos_xz[1]],
                        e_hp,
                    ),
                );
            }
        }

        // The save carries the alert and living officers, never arena handles,
        // an old road route or a claim that a 3D roadblock has been rebuilt.
        if self.police_enabled() && !restore_championship {
            self.gameplay_tick
                .police
                .restore_from_save(snapshot.police_tier, snapshot.police_progress);
        } else {
            self.gameplay_tick.police.reset();
        }

        // Restore standalone hostile shooters (e.g. dedicated guards / armed police).
        for hostile in &snapshot.standalone_hostiles {
            if !self.restore_police_officer_allowed(hostile.hostile_id) {
                continue;
            }
            if hostile.health <= 0.0 || !hostile.pos.iter().all(|v| v.is_finite()) {
                continue;
            }
            let h_hp = hostile.health.ceil().max(1.0) as i32;
            self.gameplay_tick.hostile_ai.register_shooter(
                crate::combat_gameplay::HostileCombatant::new(
                    hostile.hostile_id,
                    flush_vec3(hostile.pos),
                    h_hp,
                ),
            );
        }
        self.hide_restored_patrol_seats();

        self.gameplay_tick.police_alert = self.gameplay_tick.police.alert_kind();
        self.gameplay_tick.police_progress = self.gameplay_tick.police.progress();

        // 7. Non-circuit hosts can still read legacy championship standings.
        if self.gameplay_tick.race_grid.is_none()
            && (restore_championship || self.gameplay_tick.championship.active)
        {
            self.gameplay_tick.championship.restore_progress(
                snapshot.championship_round as usize,
                snapshot.championship_points,
            );
            self.sync_autodrom_from_championship();
        }

        if let Some(indicators) = self.indicators.as_mut() {
            indicators.player_set_lives(hp.max(0) as u32);
        }
        self.sync_combat_targets();
        if !snapshot.extensions.vm_programs_full.is_empty()
            || !snapshot.extensions.vm_programs.is_empty()
        {
            self.bootstrap_vm_runtimes_for_save_restore();
        }
        if !snapshot.extensions.vm_programs_full.is_empty() {
            self.restore_vm_program_states_full(&snapshot.extensions.vm_programs_full);
        } else {
            self.restore_vm_program_states(&snapshot.extensions.vm_programs);
        }
        if let Some(world_state) = &snapshot.extensions.world_state {
            self.restore_world_actor_state(world_state);
        }
        Ok(())
    }
}
