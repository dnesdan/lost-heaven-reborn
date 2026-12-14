//! `C_game::Init`'s `PlayerSelect` span over the session's live owners.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! `C_game::Init` (GAME 0x5a0810) from after `_show_progress_(0.1f)`
//! (0x5a1544) to the actors' `GameInit` loop setup (0x5a1b16); mafia-re
//! c894500 game/mission/game.cpp:515-562 (Init scores 76.81% there, so the
//! order, constants and inlined reads below were confirmed on the Game.exe
//! body). The actors are `C_mission::GetActors` (inlined: mission+0x34),
//! here the mission content's primary actor source.
use super::MissionLoadSession;
use crate::actor_world::ActorSource;
use crate::native_precision::{self, Pc24PrecisionState};
use crate::script_scheduler::ActorReferenceId;

/// `ACTOR_PLAYER`, `ACTOR_CAR` and `ACTOR_DOOR`, the type words (+0x10)
/// `Init` compares in this span (`cmp [edi+0x10], 2` / `4` / `6`).
const ACTOR_PLAYER: u32 = crate::human_actor::ACTOR_PLAYER;
const ACTOR_CAR: u32 = crate::human_actor::ACTOR_CAR;
const ACTOR_DOOR: u32 = crate::door_actor::ACTOR_DOOR;
/// `ACTF_CUTSCENE`, tested as `test byte [edi+4], 0x10`.
const ACTF_CUTSCENE: u32 = crate::mission_actor_lists::ACTF_CUTSCENE as u32;
/// `RadarAddCar`'s colour argument here (`push -1`).
const INIT_RADAR_CAR_COLOR: u32 = 0xffff_ffff;

/// What `PlayerSelect` did, for diagnostics.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerSelectReport {
    /// Every `ACTOR_PLAYER` in the mission's actors, in list order, with
    /// whether its `ACTF_CUTSCENE` flag was set.
    pub player_candidates: Vec<(ActorReferenceId, bool)>,
    /// The selected `player`.
    pub player: Option<ActorReferenceId>,
    /// `player_pos` as stored.
    pub player_pos: [f32; 3],
    /// The cars `RadarAddCar` was called with, in call order.
    pub radar_cars: Vec<ActorReferenceId>,
    /// The camera's position written behind the player, when that block ran.
    pub camera_behind: Option<[f32; 3]>,
    /// The `C_don_ocas` created (`None`: NULL).
    pub don_ocas: Option<ActorReferenceId>,
    /// Whether `SetVisible(true)` changed `all_visible`.
    pub traffic_visibility_changed: bool,
    /// Pedestrians `ClearElements` forgot.
    pub traffic_elements_cleared: usize,
    /// Doors whose links `ResetLinks` cleared, in call order.
    pub doors_reset: Vec<ActorReferenceId>,
}

impl MissionLoadSession {
    /// `PlayerSelect` in `Init` order (GAME 0x5a1549-0x5a1b14):
    /// - `player` = NULL, then the last (by index) mission actor whose type
    ///   is `ACTOR_PLAYER` without `ACTF_CUTSCENE` (the loop breaks at it);
    /// - last to first, `mafiaIndicators.RadarAddCar(car, 0xffffffff)` for
    ///   each `ACTOR_CAR`;
    /// - the scene's active camera (inline field read, scene+0x17c);
    /// - `player_pos` = (0,0,0), then the player frame's `GetWorldPos`, or
    ///   without a player the camera's; a player without a frame keeps zero;
    /// - `player_speed` = 0;
    /// - with a player and a camera: the player frame's `GetPos` and
    ///   `GetDir` (inlined, 0x5a1847-0x5a19c9; with `MAT_VALID` set by the
    ///   `GetWorldPos` refresh it normalizes local row 2 summing the
    ///   squares as `(y*y + z*z) + x*x`, see
    ///   [`crate::native_transform::vector_set_normalized`]), the camera's
    ///   `SetDir(dir, 0)` (vtable +0xc), `SetPos`
    ///   (inline) to `pos - (dir + dir)` with 2.0 added to y only, and
    ///   `Update` (vtable +0x18);
    /// - `camera_human` = `player`;
    /// - `don_ocas` = `new C_don_ocas` (0x70 bytes, NULL tested);
    /// - `C_traffic_generator::SetVisible(true)` (GAME 0x44e960);
    /// - `act_state_changed` = false;
    /// - `C_traffic_generator::ClearElements()` (GAME 0x44fd50);
    /// - last to first, the inline `C_door::ResetLinks` of each
    ///   `ACTOR_DOOR`.
    ///
    /// Owners the span needs and this session lacks refuse before any
    /// effect: the mission actors (and content still admitting the
    /// `C_don_ocas`), a null or dead actor slot, a door type without a
    /// ready door owner, `mafiaIndicators` while a car is listed, the scene,
    /// an incompletely constructed camera, and a player without a frame
    /// where the camera block would dereference it (natively a NULL
    /// dereference). Later stops keep the effects already applied: host
    /// faults of the frame owners (such as `Update` with a sector light add
    /// pending), and the pedestrian statics' refusals (a listed pedestrian
    /// whose frame `SetVisible` would switch, a listed animation machine
    /// `ClearElements` would delete), which a fresh session cannot reach
    /// because nothing lists pedestrians yet. The step runs once.
    pub fn player_select_for_init(&mut self) -> Result<(), String> {
        self.game_init_admission()?;
        if self.player_select_entered {
            return Err("PlayerSelect already entered; no replay".into());
        }
        let scene = self
            .scene()
            .map_err(|error| format!("mission Scene owner: {error:?}"))?
            .ok_or("no mission Scene (act_mission->GetScene())")?;
        // Natively a field read (scene+0x17c) after the radar loop; nothing
        // before it in the span changes the scene's camera.
        let camera = self
            .arena
            .scene_active_camera(scene)
            .map_err(|error| format!("I3D_scene active camera: {error:?}"))?;
        if let Some(camera) = camera {
            self.arena
                .require_camera_ready(camera)
                .map_err(|error| format!("I3D_scene active camera: {error:?}"))?;
        }
        let plan = self.player_select_plan(camera.is_some())?;
        self.player_select_entered = true;
        let report = Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| session.player_select_effects(plan, camera),
        )?;
        self.player_select = Some(report);
        Ok(())
    }

    /// The span's actor reads, checked before any effect. Nothing in the
    /// span adds or removes a mission actor, so the reads stay valid until
    /// the effects run.
    fn player_select_plan(&self, camera: bool) -> Result<PlayerSelectPlan, String> {
        let content = &self
            .loader
            .as_ref()
            .ok_or("mission actors (C_mission::GetActors) unavailable")?
            .content;
        if !content.admits_game_actors() {
            return Err("mission content is stopped or terminal (new C_don_ocas)".into());
        }
        let world = &content.actors.world;
        let actors = world.source(ActorSource::Primary);
        let mut plan = PlayerSelectPlan::default();
        for (index, slot) in actors.iter().enumerate() {
            let actor = slot.ok_or_else(|| {
                format!("mission actor {index} is NULL (natively dereferenced by GetType)")
            })?;
            let state = world
                .state(actor)
                .map_err(|error| format!("mission actor {index}: {error:?}"))?;
            match state.actor_type() {
                ACTOR_PLAYER => plan
                    .player_candidates
                    .push((actor, state.act_flags() & ACTF_CUTSCENE != 0)),
                ACTOR_CAR => plan.cars.push(actor),
                ACTOR_DOOR => {
                    world
                        .door(actor)
                        .map_err(|error| format!("ACTOR_DOOR {index}: {error:?}"))?;
                    let phase = world
                        .phase(actor)
                        .map_err(|error| format!("ACTOR_DOOR {index}: {error:?}"))?;
                    if phase != crate::actor_world::ActorPhase::Ready {
                        return Err(format!("ACTOR_DOOR {index} is not ready ({phase:?})"));
                    }
                    plan.doors.push(actor);
                }
                _ => {}
            }
        }
        plan.player = plan
            .player_candidates
            .iter()
            .rev()
            .find(|(_, cutscene)| !cutscene)
            .map(|(actor, _)| *actor);
        if !plan.cars.is_empty() && self.indicators.is_none() {
            return Err("mafiaIndicators (RadarAddCar) not installed".into());
        }
        if let Some(player) = plan.player {
            plan.player_frame = world
                .state(player)
                .map_err(|error| format!("player: {error:?}"))?
                .frame
                .map(|frame| {
                    let key = crate::frame_transform::FrameKey(frame.identity());
                    if self.arena.lookup_reference(key) != frame || self.arena.frame(key).is_err() {
                        return Err(format!("player frame {frame:?} is not live in the arena"));
                    }
                    Ok(key)
                })
                .transpose()?;
            if camera && plan.player_frame.is_none() {
                return Err(
                    "player without a frame behind the camera (natively a NULL dereference at GAME 0x5a182f)"
                        .into(),
                );
            }
        }
        Ok(plan)
    }

    fn player_select_effects(
        &mut self,
        plan: PlayerSelectPlan,
        camera: Option<crate::frame_camera::CameraKey>,
    ) -> Result<PlayerSelectReport, String> {
        self.game_inline.set_player(None);
        self.game_inline.set_player(plan.player);
        for &car in plan.cars.iter().rev() {
            self.indicators
                .as_mut()
                .ok_or("mafiaIndicators (RadarAddCar) not installed")?
                .radar_add_car(Some(car), INIT_RADAR_CAR_COLOR);
        }
        self.game_inline.set_player_pos([0.0; 3]);
        let pos_frame = match (plan.player, camera) {
            (Some(_), _) => plan.player_frame,
            (None, Some(camera)) => Some(camera.frame()),
            (None, None) => None,
        };
        if let Some(frame) = pos_frame {
            let pos = self
                .arena
                .frame_world_position(frame)
                .map_err(|error| format!("GetWorldPos: {error:?}"))?;
            self.game_inline.set_player_pos(pos);
        }
        self.game_inline.set_player_speed(0.0);
        let mut camera_behind = None;
        if let (Some(_), Some(camera), Some(frame)) = (plan.player, camera, plan.player_frame) {
            let pos = self
                .arena
                .frame_local_position(frame)
                .map_err(|error| format!("player GetPos: {error:?}"))?;
            let dir = self
                .arena
                .frame_local_direction(frame)
                .map_err(|error| format!("player GetDir: {error:?}"))?;
            self.arena
                .set_frame_direction(camera.frame(), dir, 0.0)
                .map_err(|error| format!("camera SetDir: {error:?}"))?;
            // Binary order (GAME 0x5a19e5-0x5a1a43): `dir + dir` (fadd
            // st0,st0), subtracted from pos per component, then 2.0f added
            // to y alone; x and z take no `+ 0.0`. Precision policy: the
            // game runs with the x87 at 24-bit precision (PC24), where each
            // of these operations rounds like a binary32 one (round to
            // nearest); the host evaluates them in binary32 and records the
            // sticky precision flag. The x87 extended exponent range is not
            // modeled (a host divergence only for overflowing or denormal
            // results).
            let mut behind = [0.0; 3];
            for axis in 0..3 {
                behind[axis] =
                    native_precision::sub(pos[axis], native_precision::add(dir[axis], dir[axis]));
            }
            behind[1] = native_precision::add(behind[1], 2.0);
            self.arena
                .set_frame_position(camera.frame(), behind)
                .map_err(|error| format!("camera SetPos: {error:?}"))?;
            self.arena
                .update_frame(camera.frame())
                .map_err(|error| format!("camera Update: {error:?}"))?;
            camera_behind = Some(
                self.arena
                    .frame_local_position(camera.frame())
                    .map_err(|error| format!("camera GetPos: {error:?}"))?,
            );
        }
        self.game_inline.set_camera_human(plan.player);
        let don_ocas = self
            .loader
            .as_mut()
            .ok_or("mission actor world unavailable for new C_don_ocas")?
            .content
            .create_don_ocas()
            .map_err(|error| format!("new C_don_ocas: {error:?}"))?;
        self.game_inline.set_don_ocas(don_ocas);
        let traffic_visibility_changed = self.traffic_generator.set_visible(true)?;
        self.game_inline.set_act_state_changed(false);
        let cleared = self.traffic_generator.clear_elements()?;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("mission actor world unavailable for ResetLinks")?
            .content
            .actors
            .world;
        for &door in plan.doors.iter().rev() {
            world
                .reset_door_links(door)
                .map_err(|error| format!("C_door::ResetLinks: {error:?}"))?;
        }
        Ok(PlayerSelectReport {
            player_candidates: plan.player_candidates,
            player: plan.player,
            player_pos: self.game_inline.player_pos(),
            radar_cars: plan.cars.iter().rev().copied().collect(),
            camera_behind,
            don_ocas,
            traffic_visibility_changed,
            traffic_elements_cleared: cleared.dropped_elements,
            doors_reset: plan.doors.iter().rev().copied().collect(),
        })
    }

    /// What `PlayerSelect` did, once it completed.
    pub fn player_select(&self) -> Option<&PlayerSelectReport> {
        self.player_select.as_ref()
    }

    /// Test access to the mission content and the arena it borrows.
    #[cfg(test)]
    pub(crate) fn content_and_arena_mut_for_test(
        &mut self,
    ) -> (
        &mut crate::mission_content_loading::MissionContentOwner,
        &mut crate::model_loading::ModelArena,
    ) {
        (
            &mut self.loader.as_mut().expect("loaded mission").content,
            &mut self.arena,
        )
    }

    /// Test access to the pedestrian generator statics.
    #[cfg(test)]
    pub(crate) fn traffic_generator_mut_for_test(
        &mut self,
    ) -> &mut crate::traffic_generator::TrafficGeneratorStatics {
        &mut self.traffic_generator
    }

    /// The pedestrian generator statics `PlayerSelect` reaches.
    pub fn traffic_generator(&self) -> &crate::traffic_generator::TrafficGeneratorStatics {
        &self.traffic_generator
    }
}

/// The actor reads `PlayerSelect` takes before its effects.
#[derive(Default)]
struct PlayerSelectPlan {
    player_candidates: Vec<(ActorReferenceId, bool)>,
    player: Option<ActorReferenceId>,
    player_frame: Option<crate::frame_transform::FrameKey>,
    cars: Vec<ActorReferenceId>,
    doors: Vec<ActorReferenceId>,
}
