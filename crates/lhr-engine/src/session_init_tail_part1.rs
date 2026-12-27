//! `C_game::Init` tail part 1 over `MissionLoadSession`'s live owners:
//! - `InitStep::ActorLists` (`game.cpp:589-595`)
//! - `InitStep::InterCityAndTraffic` (`game.cpp:596-599`)
//! - `InitStep::CameraAndChase` (`game.cpp:600-608`)
//! - `InitStep::MissionSystems` (`game.cpp:609-635`, through `_show_progress_(0.7f)`)
//!
//! Reference: mafia-re `c894500`, `game/mission/game.cpp:116-218, 589-635,
//! 3805-3880, 6182-6348, 7331-7450`. Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`, `C_game::Init` VA `0x5a0810`).
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashSet};

use super::MissionLoadSession;
use crate::actor_world::{ActorSource, ActorVtable, ActorWorld};
use crate::debris::DEFAULT_DEBRIS_GRAVITY;
use crate::driver_scene::DriverSceneOwner;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_shadow::UnownedShadowTextures;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_actor_lists::{ActorStateBackend, GameActorLists, ACTSTATE_ACTIVE, ACTSTATE_NONE};
use crate::game_camera_begin::CAMERA_P_BEHIND;
use crate::game_camera_runtime::{CameraTickInput, GameCameraRuntime};
use crate::game_housekeeping::{setup_shadow_select, ShadowDuplicateSource, ShadowTemplateEntry};
use crate::game_inter_city::{
    init_traffic_selection, InterCityBackend, InterCityBox, InterCityBoxSpec,
    TrafficGeneratorCandidate, TrafficTimer,
};
use crate::game_mission_systems::{
    AreaFrameCandidate, CompassState, DummyFrameCandidate, MissionSystemsState, ModelFileCandidate,
    SemaphoreCandidate, SemaphoreFrameBackend, ShadowItemRecord, ShadowTickBackend,
};
use crate::model_loading::ModelArena;
use crate::native_precision::Pc24PrecisionState;
use crate::native_transform::SQuat;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};

/// `ENUMF_ALL` (`I3d_common.h:229`).
const ENUMF_ALL: u32 = 0xffff;
/// Fallback viewport dimensions when the scene viewport is not yet configured.
const DEFAULT_SCREEN_WIDTH: i32 = 800;
const DEFAULT_SCREEN_HEIGHT: i32 = 600;
/// Medium shadow option count (`SHADOW_LEVELS[SHADOWS_MEDIUM] = 6`).
const DEFAULT_MAX_SHADOWS: i32 = 6;
/// Single nominal frame step (ms) used to snap the initial behind-player camera.
const INIT_CAMERA_TICK_MS: u32 = 16;

/// Live `ActorStateBackend` reading `C_actor::act_state` from `ActorWorld`.
struct SessionActorStateBackend<'a> {
    world: &'a ActorWorld,
}

impl ActorStateBackend for SessionActorStateBackend<'_> {
    fn act_state(&self, actor: ActorReferenceId) -> u32 {
        self.world
            .state(actor)
            .map_or(ACTSTATE_NONE, |state| state.act_state())
    }

    fn change_state(&mut self, _actor: ActorReferenceId) {}
}

/// Live `SemaphoreFrameBackend` toggling lamp frames in `ModelArena`.
struct SessionSemaphoreBackend<'a> {
    arena: &'a mut ModelArena,
}

impl SemaphoreFrameBackend for SessionSemaphoreBackend<'_> {
    fn set_on(&mut self, frame: FrameReferenceId, on: bool) {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame && self.arena.frame(key).is_ok() {
            let _ = self.arena.set_frame_on(key, u32::from(on));
        }
    }
}

/// Live `ShadowTickBackend` bridging `MissionSystemsState::tick_shadows` to
/// `ModelArena` and `DriverSceneOwner`'s shadow visuals.
struct SessionShadowTickBackend<'a> {
    arena: &'a mut ModelArena,
    driver: &'a mut DriverSceneOwner,
    shadow_temp: &'a [ShadowTemplateEntry],
    world_positions: &'a BTreeMap<u32, [f32; 3]>,
}

impl ShadowTickBackend for SessionShadowTickBackend<'_> {
    fn frame_world_pos(&self, frame: FrameReferenceId) -> [f32; 3] {
        self.world_positions
            .get(&frame.identity())
            .copied()
            .unwrap_or([0.0; 3])
    }

    fn setup_shadow(&mut self, item: &ShadowItemRecord) {
        let shadow_key = FrameKey(item.shadow_frame.identity());
        if self.arena.lookup_reference(shadow_key) != item.shadow_frame
            || self.arena.frame(shadow_key).is_err()
        {
            return;
        }
        let template_index = match setup_shadow_select(
            self.shadow_temp,
            item.name.as_deref().map(str::as_bytes),
            item.model_index as usize,
        ) {
            ShadowDuplicateSource::Template(idx) | ShadowDuplicateSource::ModelIndex(idx) => {
                Some(idx)
            }
            ShadowDuplicateSource::NoMatch => None,
        };
        if let Some(template) = template_index.and_then(|idx| self.shadow_temp.get(idx)) {
            let _ =
                self.arena
                    .duplicate_shadow(shadow_key, template.model, &mut UnownedShadowTextures);
        }
    }

    fn link_shadow(&mut self, shadow_frame: FrameReferenceId, parent: Option<FrameReferenceId>) {
        let shadow_key = FrameKey(shadow_frame.identity());
        if self.arena.lookup_reference(shadow_key) != shadow_frame
            || self.arena.frame(shadow_key).is_err()
        {
            return;
        }
        let parent_key = parent.and_then(|parent_ref| {
            let key = FrameKey(parent_ref.identity());
            (self.arena.lookup_reference(key) == parent_ref && self.arena.frame(key).is_ok())
                .then_some(key)
        });
        let _ = self.arena.link_shadow_frame(
            shadow_key,
            parent_key,
            0,
            self.driver.shadow_visuals_mut(),
        );
    }

    fn close_shadow(&mut self, shadow_frame: FrameReferenceId) {
        let shadow_key = FrameKey(shadow_frame.identity());
        if self.arena.lookup_reference(shadow_key) != shadow_frame
            || self.arena.frame(shadow_key).is_err()
        {
            return;
        }
        let _ = self
            .arena
            .shadow_close(shadow_key, &mut UnownedShadowTextures);
    }

    fn update_frame(&mut self, frame: FrameReferenceId) {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame && self.arena.frame(key).is_ok() {
            let _ = self.arena.update_frame(key);
        }
    }

    fn set_frame_on(&mut self, frame: FrameReferenceId, on: bool) {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame && self.arena.frame(key).is_ok() {
            let _ = self.arena.set_frame_on(key, u32::from(on));
        }
    }
}

/// Host teardown backend ensuring any dummy frames stored in `InterCityState`
/// are cleanly released in `ModelArena`.
struct SessionInterCityReleaseBackend<'a> {
    arena: &'a mut ModelArena,
    error: Option<String>,
}

impl InterCityBackend for SessionInterCityReleaseBackend<'_> {
    fn create_dummy_frame(
        &mut self,
        _spec: &InterCityBoxSpec,
        _rotation: SQuat,
    ) -> FrameReferenceId {
        unreachable!("create_dummy_frame is never called during InterCity teardown")
    }

    fn dyn_insert(&mut self, _index: usize, _coll: &InterCityBox) {}

    fn dyn_erase(&mut self, _index: usize, _coll: &InterCityBox) {}

    fn release_dummy_frame(&mut self, frame: FrameReferenceId) {
        let key = FrameKey(frame.identity());
        if self.arena.lookup_reference(key) == frame && self.arena.frame(key).is_ok() {
            if let Err(error) = self.arena.release(key) {
                self.error
                    .get_or_insert_with(|| format!("InterCity dummy frame Release: {error:?}"));
            }
        }
    }
}

struct OwnedSemaphore {
    file_name: String,
    red: Option<FrameReferenceId>,
    orange: Option<FrameReferenceId>,
    green: Option<FrameReferenceId>,
    world_dir: [f32; 3],
}

struct OwnedDummy {
    frame: FrameReferenceId,
    name: String,
    world_pos: [f32; 3],
}

struct OwnedArea {
    frame: FrameReferenceId,
    name: String,
}

struct OwnedModelFile {
    frame: FrameReferenceId,
    file_name: String,
}

fn basename_backslash(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Iterative pre-order walk of all descendants beneath `root` (mirroring
/// `I3D_frame::EnumFrames` over `primary_sector`), guarded against cycles.
fn collect_scene_descendants(arena: &ModelArena, root: FrameKey) -> Result<Vec<FrameKey>, String> {
    let mut visited = HashSet::new();
    visited.insert(root.0);
    let mut stack = Vec::new();
    let root_count = arena
        .links(root)
        .map_err(|error| format!("EnumFrames root links: {error:?}"))?
        .child_count;
    for index in (0..root_count).rev() {
        if let Some(child) = arena
            .child_at(root, index as i32)
            .map_err(|error| format!("EnumFrames root child {index}: {error:?}"))?
        {
            stack.push(child);
        }
    }

    let mut out = Vec::new();
    while let Some(frame) = stack.pop() {
        if !visited.insert(frame.0) {
            continue;
        }
        out.push(frame);
        let child_count = arena
            .links(frame)
            .map_err(|error| format!("EnumFrames frame links: {error:?}"))?
            .child_count;
        for index in (0..child_count).rev() {
            if let Some(child) = arena
                .child_at(frame, index as i32)
                .map_err(|error| format!("EnumFrames child {index}: {error:?}"))?
            {
                stack.push(child);
            }
        }
    }
    Ok(out)
}

impl MissionLoadSession {
    /// `InitStep::ActorLists` (`game.cpp:589-595`): rebuilds `active_actors` in
    /// reverse order from `C_mission::actors`, clears `inactive_actors` and
    /// `dead_humans`, and runs `C_game::ChangeActState` (`0x5a5070`) when
    /// `act_state_changed` is set, clearing the dirty flag on `game_inline`.
    pub fn actor_lists_for_init(&mut self) -> Result<(), String> {
        self.game_init_admission()?;
        if !self
            .actors_game_init
            .as_ref()
            .is_some_and(|report| report.completed)
        {
            return Err("ActorLists requires completed ActorsGameInit".into());
        }
        self.rebuild_actor_lists_from_mission()
    }

    // OpenBin appends each initialized actor in stream order. GameInit runs
    // forward, then Init fills the active list from the last primary slot.
    // mafia-re 2a0d9f5 game/mission/Mission.cpp:311-318,1544-1582 and
    // game/mission/game.cpp:575-595. Game.exe REA ev_a7dc9ee7c1, RVAs
    // 0x144a16-0x144b82 and ev_30921810c9, RVAs 0x1a1ba6-0x1a1cdf.
    pub(super) fn rebuild_actor_lists_from_mission(&mut self) -> Result<(), String> {
        let world = &self
            .loader
            .as_ref()
            .ok_or("mission actors (C_mission::GetActors) unavailable")?
            .content
            .actors
            .world;
        let slots = world.source(ActorSource::Primary);
        let mut mission_actors = Vec::with_capacity(slots.len());
        for (index, slot) in slots.iter().enumerate() {
            let actor = slot.ok_or_else(|| {
                format!("mission actor {index} is NULL (natively dereferenced in ActorLists)")
            })?;
            mission_actors.push(actor);
        }
        self.actor_lists
            .rebuild_from_mission_actors(&mission_actors);
        let dirty = self.game_inline.act_state_changed() || self.actor_lists.act_state_changed();
        if dirty {
            *self.game_inline.act_state_changed_mut() = false;
            let mut backend = SessionActorStateBackend { world };
            let _report = self.actor_lists.change_act_state(&mut backend);
        }
        Ok(())
    }

    /// `InitStep::InterCityAndTraffic` (`game.cpp:596-599`): initializes the
    /// inter-city OBB boundaries (`InterCity_GameInit`), resets `traffic_timer`
    /// to 6000 ms and selects the initial active `C_traffic_generator`
    /// (`SetActiveTrafficP`), and clears `fires`.
    pub fn inter_city_and_traffic_for_init(&mut self) -> Result<(), String> {
        self.game_init_admission()?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            Self::inter_city_and_traffic_inner,
        )
    }

    fn inter_city_and_traffic_inner(&mut self) -> Result<(), String> {
        self.release_inter_city_boxes()?;
        let base_cache_open = self.base_cache.is_open();
        let mission_name = self
            .open_mission_name
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or("");
        self.inter_city
            .game_init(base_cache_open, mission_name)
            .map_err(|error| format!("InterCity_GameInit: {error:?}"))?;

        let scene = self
            .scene()
            .map_err(|error| format!("mission Scene owner: {error:?}"))?;
        let active_camera = match scene {
            Some(scene) => self
                .arena
                .scene_active_camera(scene)
                .map_err(|error| format!("I3D_scene active camera: {error:?}"))?,
            None => None,
        };
        let camera_world_pos = if let Some(camera) = active_camera {
            self.arena
                .frame_world_position(camera.frame())
                .map_err(|error| format!("SetActiveTrafficP camera GetWorldPos: {error:?}"))?
        } else {
            self.game_inline.player_pos()
        };

        let mut candidates = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for slot in world.source(ActorSource::Primary) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(state) = world.state(actor) else {
                    continue;
                };
                if state.vtable != ActorVtable::TrafficGenerator {
                    continue;
                }
                let Ok(generator) = world.traffic_generator(actor) else {
                    continue;
                };
                let world_pos = match state.frame {
                    Some(frame_ref) => {
                        let key = FrameKey(frame_ref.identity());
                        if self.arena.lookup_reference(key) == frame_ref
                            && self.arena.frame(key).is_ok()
                        {
                            self.arena.frame_world_position(key).map_err(|error| {
                                format!("SetActiveTrafficP generator GetWorldPos: {error:?}")
                            })?
                        } else {
                            state.pos()
                        }
                    }
                    None => state.pos(),
                };
                let no_range = generator.enabled_byte().unwrap_or(1) != 0;
                let range = generator.scalar_bits()[0]
                    .bits()
                    .map(f32::from_bits)
                    .unwrap_or(100.0);
                let active = generator.game_init().active.unwrap_or(false);
                candidates.push(TrafficGeneratorCandidate {
                    actor,
                    world_pos,
                    range,
                    no_range,
                    active,
                });
            }
        }

        let selected =
            init_traffic_selection(&mut self.traffic_timer, camera_world_pos, &mut candidates);
        if let Some(loader) = self.loader.as_mut() {
            for candidate in &candidates {
                if let Ok(generator) = loader
                    .content
                    .actors
                    .world
                    .traffic_generator_mut(candidate.actor)
                {
                    generator.game_init.active = Some(candidate.active);
                }
            }
            if let Some(selected_actor) = selected {
                loader
                    .content
                    .actors
                    .world
                    .set_actor_act_state(
                        selected_actor,
                        ACTSTATE_ACTIVE,
                        Some(self.game_inline.act_state_changed_mut()),
                    )
                    .map_err(|error| format!("SetActiveTrafficP SetActState: {error:?}"))?;
            }
        }

        self.fires.clear();
        Ok(())
    }

    /// `InitStep::CameraAndChase` (`game.cpp:600-608`): resets `G_Camera`,
    /// binds the scene's active camera and the selected player (gracefully
    /// handling playerless missions/cutscenes), snaps the live 3D camera behind
    /// Tommy when both camera and player frame are present, initializes
    /// `sledovacka` from live road crossings and bridge actors, and initializes
    /// `debris` with 10.0 m/s^2 gravity.
    pub fn camera_and_chase_for_init(&mut self) -> Result<(), String> {
        self.game_init_admission()?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            Self::camera_and_chase_inner,
        )
    }

    fn camera_and_chase_inner(&mut self) -> Result<(), String> {
        let scene = self
            .scene()
            .map_err(|error| format!("mission Scene owner: {error:?}"))?;
        let active_camera = match scene {
            Some(scene) => self
                .arena
                .scene_active_camera(scene)
                .map_err(|error| format!("I3D_scene active camera: {error:?}"))?,
            None => None,
        };

        self.camera_runtime.set_scene(scene);
        self.camera_runtime.reset_with_mode(CAMERA_P_BEHIND);
        self.camera_runtime
            .set_camera(&mut self.arena, active_camera)
            .map_err(|error| format!("G_Camera::SetCamera: {error:?}"))?;

        let player_frame = self
            .game_inline
            .get_player()
            .and_then(|player| {
                self.loader
                    .as_ref()?
                    .content
                    .actors
                    .world
                    .state(player)
                    .ok()?
                    .frame
            })
            .and_then(|frame_ref| {
                let key = FrameKey(frame_ref.identity());
                (self.arena.lookup_reference(key) == frame_ref && self.arena.frame(key).is_ok())
                    .then_some(key)
            });

        self.camera_runtime
            .set_player(&mut self.arena, player_frame)
            .map_err(|error| format!("G_Camera::SetPlayer: {error:?}"))?;

        if active_camera.is_some() && player_frame.is_some() {
            self.camera_runtime.set_mode_changed();
            self.camera_runtime
                .tick(
                    &mut self.arena,
                    INIT_CAMERA_TICK_MS,
                    &CameraTickInput::default(),
                )
                .map_err(|error| format!("G_Camera::Tick initial placement: {error:?}"))?;
        }

        self.sledovacka.done();
        if let Some(roads) = self.roads.network() {
            let mut bridges = Vec::new();
            if let Some(loader) = self.loader.as_ref() {
                let world = &loader.content.actors.world;
                for slot in world.source(ActorSource::Primary) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    if state.vtable != ActorVtable::Bridge {
                        continue;
                    }
                    let world_pos = match state.frame {
                        Some(frame_ref) => {
                            let key = FrameKey(frame_ref.identity());
                            if self.arena.lookup_reference(key) == frame_ref
                                && self.arena.frame(key).is_ok()
                            {
                                self.arena.frame_world_position(key).map_err(|error| {
                                    format!("C_sledovacka bridge GetWorldPos: {error:?}")
                                })?
                            } else {
                                state.pos()
                            }
                        }
                        None => state.pos(),
                    };
                    bridges.push((actor, world_pos));
                }
            }
            self.sledovacka.init(roads, &bridges);
        }

        self.debris
            .done_in_arena(&mut self.arena)
            .map_err(|error| format!("C_Debris::Done before Init: {error:?}"))?;
        let _ = self.debris.init(DEFAULT_DEBRIS_GRAVITY);
        Ok(())
    }

    /// `InitStep::MissionSystems` without host presentation: a live loading
    /// screen stops at `_show_progress_(0.7f)`'s `Present`.
    pub fn mission_systems_for_init(&mut self) -> Result<(), String> {
        self.mission_systems_for_init_presented(&mut |_| {
            Err("GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation, which the unpresented Init has not".into())
        })
    }

    /// `InitStep::MissionSystems` (`game.cpp:609-635`): resets compass and
    /// mission-system scalars, scans the live scene primary sector for
    /// semaphores, roadblocks, telephones, signal marks, taxi points,
    /// city-music areas, and scream areas, ticks semaphores and shadows once,
    /// and reports `_show_progress_(0.7f)`.
    pub(crate) fn mission_systems_for_init_presented(
        &mut self,
        present: &mut dyn FnMut(
            crate::load_scene_callback::LoadingScreenFrame<'_>,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
        self.game_init_admission()?;
        Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            Self::mission_systems_effects,
        )?;
        self.show_progress_for_init(0.7, present)
    }

    fn mission_systems_effects(&mut self) -> Result<(), String> {
        let scene = self
            .scene()
            .map_err(|error| format!("mission Scene owner: {error:?}"))?;
        let (screen_width, screen_height) = scene
            .and_then(|s| self.resources.scene_viewport_rect(s).ok())
            .and_then(|rect| {
                let w = rect[2].saturating_sub(rect[0]);
                let h = rect[3].saturating_sub(rect[1]);
                (w > 0 && h > 0).then_some((w, h))
            })
            .unwrap_or((DEFAULT_SCREEN_WIDTH, DEFAULT_SCREEN_HEIGHT));

        self.mission_systems
            .reset_for_mission_init(screen_width, screen_height);

        let mut owned_semaphores = Vec::new();
        let mut owned_dummies = Vec::new();
        let mut owned_areas = Vec::new();
        let mut owned_models = Vec::new();

        if let Some(primary_sector) = scene
            .and_then(|s| self.arena.scene_primary_sector(s).ok())
            .map(|sector| sector.frame())
        {
            let frames = collect_scene_descendants(&self.arena, primary_sector)?;
            for key in frames {
                let kind = self
                    .arena
                    .state(key)
                    .map_err(|error| format!("MissionSystems frame state: {error:?}"))?
                    .kind;
                match kind {
                    FrameKind::Model => {
                        let Ok(model_key) = self.arena.model_by_root(key) else {
                            continue;
                        };
                        let raw_file =
                            self.arena
                                .model_file_name_or_empty(model_key)
                                .map_err(|error| {
                                    format!("MissionSystems model file name: {error:?}")
                                })?;
                        let file_name = String::from_utf8_lossy(raw_file).into_owned();
                        let base = basename_backslash(&file_name);
                        if base.eq_ignore_ascii_case("semafor.i3d") {
                            let red = find_child_frame(
                                &self.arena,
                                key,
                                Some(b"RED"),
                                ENUMF_ALL,
                                MAX_LOOKUP_VISITS,
                            )
                            .map_err(|error| format!("LoadSemaphores RED: {error:?}"))?
                            .map(|child| self.arena.lookup_reference(child));
                            let orange = find_child_frame(
                                &self.arena,
                                key,
                                Some(b"ORANGE"),
                                ENUMF_ALL,
                                MAX_LOOKUP_VISITS,
                            )
                            .map_err(|error| format!("LoadSemaphores ORANGE: {error:?}"))?
                            .map(|child| self.arena.lookup_reference(child));
                            let green = find_child_frame(
                                &self.arena,
                                key,
                                Some(b"GREEN"),
                                ENUMF_ALL,
                                MAX_LOOKUP_VISITS,
                            )
                            .map_err(|error| format!("LoadSemaphores GREEN: {error:?}"))?
                            .map(|child| self.arena.lookup_reference(child));
                            let world_dir =
                                self.arena.frame_world_direction(key).map_err(|error| {
                                    format!("LoadSemaphores GetWorldDir: {error:?}")
                                })?;
                            owned_semaphores.push(OwnedSemaphore {
                                file_name,
                                red,
                                orange,
                                green,
                                world_dir,
                            });
                        } else if base.eq_ignore_ascii_case("alarm01.i3d")
                            || base.eq_ignore_ascii_case("PHbox01.i3d")
                        {
                            owned_models.push(OwnedModelFile {
                                frame: self.arena.lookup_reference(key),
                                file_name,
                            });
                        }
                    }
                    FrameKind::Dummy => {
                        let raw_name = self
                            .arena
                            .frame_name_or_empty(key)
                            .map_err(|error| format!("MissionSystems dummy name: {error:?}"))?;
                        let name = String::from_utf8_lossy(raw_name).into_owned();
                        let bytes = name.as_bytes();
                        let is_roadblock =
                            bytes.len() >= 9 && bytes[..9].eq_ignore_ascii_case(b"ROADBLOCK");
                        let is_taxi =
                            bytes.len() >= 10 && bytes[..10].eq_ignore_ascii_case(b"taxi_point");
                        if is_roadblock || is_taxi {
                            let world_pos = if is_roadblock {
                                self.arena.frame_world_position(key).map_err(|error| {
                                    format!("LoadRoadBlocks GetWorldPos: {error:?}")
                                })?
                            } else {
                                [0.0; 3]
                            };
                            owned_dummies.push(OwnedDummy {
                                frame: self.arena.lookup_reference(key),
                                name,
                                world_pos,
                            });
                        }
                    }
                    FrameKind::Area => {
                        let raw_name = self
                            .arena
                            .frame_name_or_empty(key)
                            .map_err(|error| format!("MissionSystems area name: {error:?}"))?;
                        let name = String::from_utf8_lossy(raw_name).into_owned();
                        owned_areas.push(OwnedArea {
                            frame: self.arena.lookup_reference(key),
                            name,
                        });
                    }
                    _ => {}
                }
            }
        }

        let semaphore_candidates: Vec<SemaphoreCandidate<'_>> = owned_semaphores
            .iter()
            .map(|entry| SemaphoreCandidate {
                file_name: &entry.file_name,
                red: entry.red,
                orange: entry.orange,
                green: entry.green,
                world_dir: entry.world_dir,
            })
            .collect();
        self.mission_systems.load_semaphores(&semaphore_candidates);
        {
            let mut sem_backend = SessionSemaphoreBackend {
                arena: &mut self.arena,
            };
            self.mission_systems.tick_semaphores(&mut sem_backend);
        }

        let dummy_candidates: Vec<DummyFrameCandidate<'_>> = owned_dummies
            .iter()
            .map(|entry| DummyFrameCandidate {
                frame: entry.frame,
                name: &entry.name,
                world_pos: entry.world_pos,
            })
            .collect();
        if let Some(roads) = self.roads.network() {
            self.mission_systems
                .load_road_blocks(&dummy_candidates, roads);
        } else {
            self.mission_systems.road_blocks.clear();
        }

        let model_candidates: Vec<ModelFileCandidate<'_>> = owned_models
            .iter()
            .map(|entry| ModelFileCandidate {
                frame: entry.frame,
                file_name: &entry.file_name,
            })
            .collect();
        self.mission_systems
            .load_telephones(&model_candidates, Some(&self.base_cache));
        self.mission_systems
            .create_signal_mark_idx(Some(&self.base_cache));
        self.mission_systems.load_taxi_points(&dummy_candidates);

        let area_candidates: Vec<AreaFrameCandidate<'_>> = owned_areas
            .iter()
            .map(|entry| AreaFrameCandidate {
                frame: entry.frame,
                name: &entry.name,
            })
            .collect();
        self.mission_systems.load_city_music_areas(&area_candidates);
        self.mission_systems.load_scream_areas(&area_candidates);

        self.tick_shadows_for_init(scene)?;
        Ok(())
    }

    fn tick_shadows_for_init(
        &mut self,
        scene: Option<crate::scene_ownership::SceneKey>,
    ) -> Result<(), String> {
        if !self.game_lists.live_shadow_items.is_empty()
            || !self.game_lists.live_car_shadow_items.is_empty()
        {
            self.mission_systems.shadow_items = self
                .game_lists
                .live_shadow_items
                .iter()
                .map(|item| ShadowItemRecord {
                    frame: self.arena.lookup_reference(item.frame),
                    shadow_frame: self.arena.lookup_reference(item.model),
                    replaced_frame: item
                        .replaced_frame
                        .map(|frame| self.arena.lookup_reference(frame)),
                    on: item.on,
                    name: item
                        .name
                        .as_ref()
                        .map(|bytes| String::from_utf8_lossy(bytes).into_owned()),
                    model_index: item.model_index,
                    dist: item.dist,
                })
                .collect();
            self.mission_systems.car_shadow_items = self
                .game_lists
                .live_car_shadow_items
                .iter()
                .map(|item| ShadowItemRecord {
                    frame: self.arena.lookup_reference(item.frame),
                    shadow_frame: self.arena.lookup_reference(item.model),
                    replaced_frame: item
                        .replaced_frame
                        .map(|frame| self.arena.lookup_reference(frame)),
                    on: item.on,
                    name: item
                        .name
                        .as_ref()
                        .map(|bytes| String::from_utf8_lossy(bytes).into_owned()),
                    model_index: item.model_index,
                    dist: item.dist,
                })
                .collect();
        }

        let active_camera = match scene {
            Some(scene) => self
                .arena
                .scene_active_camera(scene)
                .map_err(|error| format!("TickShadows active camera: {error:?}"))?,
            None => None,
        };
        let (camera_world_pos, camera_world_dir) = if let Some(camera) = active_camera {
            (
                self.arena
                    .frame_world_position(camera.frame())
                    .map_err(|error| format!("TickShadows camera GetWorldPos: {error:?}"))?,
                self.arena
                    .frame_world_direction(camera.frame())
                    .map_err(|error| format!("TickShadows camera GetWorldDir: {error:?}"))?,
            )
        } else {
            (self.game_inline.player_pos(), [0.0, 0.0, 1.0])
        };

        let player_frame = self.game_inline.get_player().and_then(|player| {
            self.loader
                .as_ref()?
                .content
                .actors
                .world
                .state(player)
                .ok()?
                .frame
        });
        let player_car_frame = self.game_inline.get_player().and_then(|player| {
            let world = &self.loader.as_ref()?.content.actors.world;
            let car = world.human(player).ok()?.car()?;
            world.state(car).ok()?.frame
        });

        let mut world_positions = BTreeMap::new();
        for item in self
            .mission_systems
            .shadow_items
            .iter()
            .chain(self.mission_systems.car_shadow_items.iter())
        {
            let key = FrameKey(item.frame.identity());
            if self.arena.lookup_reference(key) == item.frame && self.arena.frame(key).is_ok() {
                if let Ok(pos) = self.arena.frame_world_position(key) {
                    world_positions.insert(item.frame.identity(), pos);
                }
            }
        }

        let has_shadow_templates = !self.game_lists.shadow_temp.is_empty();
        let tick_dt = self.mission_systems.shadow_timer.period.wrapping_add(1);
        {
            let mut backend = SessionShadowTickBackend {
                arena: &mut self.arena,
                driver: &mut self.driver,
                shadow_temp: &self.game_lists.shadow_temp,
                world_positions: &world_positions,
            };
            self.mission_systems.tick_shadows(
                tick_dt,
                DEFAULT_MAX_SHADOWS,
                has_shadow_templates,
                camera_world_pos,
                camera_world_dir,
                player_frame,
                player_car_frame,
                &mut backend,
            );
        }

        for record in &self.mission_systems.shadow_items {
            if let Some(live) = self
                .game_lists
                .live_shadow_items
                .iter_mut()
                .find(|entry| entry.frame.0 == record.frame.identity())
            {
                live.on = record.on;
                live.dist = record.dist;
            }
        }
        for record in &self.mission_systems.car_shadow_items {
            if let Some(live) = self
                .game_lists
                .live_car_shadow_items
                .iter_mut()
                .find(|entry| entry.frame.0 == record.frame.identity())
            {
                live.on = record.on;
                live.dist = record.dist;
            }
        }
        Ok(())
    }

    /// Zero-leak host teardown for all Init tail part 1 owners: releases any
    /// live debris frames and inter-city dummy frames in `ModelArena`, restores
    /// semaphore lamps, and clears `sledovacka`, `mission_systems`,
    /// `inter_city`, `traffic_timer`, `fires`, `actor_lists`, and
    /// `camera_runtime`.
    pub(crate) fn release_init_tail_part1_host(&mut self) -> Result<(), String> {
        self.debris
            .done_in_arena(&mut self.arena)
            .map_err(|error| format!("C_Debris::Done: {error:?}"))?;
        self.sledovacka.done();

        {
            let mut sem_backend = SessionSemaphoreBackend {
                arena: &mut self.arena,
            };
            self.mission_systems.free_semaphores(&mut sem_backend);
        }
        self.mission_systems.game_failed = false;
        self.mission_systems.compass = CompassState::default();
        self.mission_systems.removed_actors.clear();
        self.mission_systems.road_blocks.clear();
        self.mission_systems.telephones.clear();
        self.mission_systems.signal_mark_idx.clear();
        self.mission_systems.taxi_points.clear();
        self.mission_systems.taxi_passenger = None;
        self.mission_systems.city_music_areas.clear();
        self.mission_systems.city_music_area = None;
        self.mission_systems.city_music_time = -1;
        self.mission_systems.city_music = -1;
        self.mission_systems.city_music_old = -1;
        self.mission_systems.city_music_paused = false;
        self.mission_systems.scream_areas.clear();
        self.mission_systems.scream_areas_time = -1;
        self.mission_systems.camera_scream_areas = 1;
        self.mission_systems.shadow_items.clear();
        self.mission_systems.car_shadow_items.clear();

        self.release_inter_city_boxes()?;
        self.traffic_timer = TrafficTimer::default();
        self.fires.clear();
        self.actor_lists.clear();

        self.camera_runtime.set_scene(None);
        self.camera_runtime.reset_with_mode(CAMERA_P_BEHIND);
        Ok(())
    }

    fn release_inter_city_boxes(&mut self) -> Result<(), String> {
        let mut backend = SessionInterCityReleaseBackend {
            arena: &mut self.arena,
            error: None,
        };
        self.inter_city.game_done_with_backend(&mut backend);
        if let Some(error) = backend.error {
            return Err(error);
        }
        Ok(())
    }

    /// Owned `C_game` actor state lists (`active_actors`, `inactive_actors`,
    /// `dead_humans`).
    pub fn actor_lists(&self) -> &GameActorLists {
        &self.actor_lists
    }

    /// Live `G_Camera` runtime owner.
    pub fn camera_runtime(&self) -> &GameCameraRuntime {
        &self.camera_runtime
    }

    /// Owned `InitStep::MissionSystems` state (compass, semaphores, roadblocks,
    /// telephones, signal marks, taxi points, city-music & scream areas,
    /// shadows).
    pub fn mission_systems(&self) -> &MissionSystemsState {
        &self.mission_systems
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debris::DebrisPiece;
    use crate::game_actor_lists::ACTSTATE_INACTIVE;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::game_inter_city::{FireEntry, TRAFFIC_TIMER_PERIOD_MS};
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::scene_ownership::SceneKey;
    use crate::scene_projection::{SceneRenderBackend, NOT_INITIALIZED};

    struct TestFixture(std::path::PathBuf);

    impl TestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-init-tail-p1-{tag}-{}-{}",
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
        let scene = session.scene().unwrap().unwrap();
        (session, scene)
    }

    #[test]
    fn actor_lists_refuses_until_actors_game_init_completes_and_partitions_actors() {
        let fixture = TestFixture::new("actor-lists");
        let (mut session, _scene) = open_test_session(&fixture);

        assert!(session.actor_lists_for_init().is_err());

        let a1 = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(1);
        let a2 = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(1);
        let a3 = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(1);

        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            world
                .set_actor_act_state(
                    a2,
                    ACTSTATE_INACTIVE,
                    Some(session.game_inline.act_state_changed_mut()),
                )
                .unwrap();
        }
        assert!(session.game_inline.act_state_changed());

        session.actors_game_init = Some(super::super::ActorsGameInitReport {
            completed: true,
            ..Default::default()
        });
        session.actor_lists_for_init().unwrap();

        assert!(!session.game_inline.act_state_changed());
        assert_eq!(session.actor_lists().active_actors(), &[a3, a1]);
        assert_eq!(session.actor_lists().inactive_actors(), &[a2]);
        assert!(session.actor_lists().dead_humans().is_empty());

        session.release_init_tail_part1_host().unwrap();
        assert!(session.actor_lists().active_actors().is_empty());
        assert!(session.actor_lists().inactive_actors().is_empty());
    }

    #[test]
    fn inter_city_and_traffic_resets_timer_activates_generator_and_clears_fires() {
        let fixture = TestFixture::new("inter-city-traffic");
        let (mut session, _scene) = open_test_session(&fixture);

        let gen_actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(18);
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            world
                .set_actor_act_state(
                    gen_actor,
                    ACTSTATE_INACTIVE,
                    Some(session.game_inline.act_state_changed_mut()),
                )
                .unwrap();
        }
        session.game_inline.set_act_state_changed(false);
        session.fires.push(FireEntry {
            pos: [1.0, 2.0, 3.0],
            frame: None,
            life: 1000,
            range_sq: 4.0,
            damage: 5.0,
            timer: TrafficTimer::new(500),
            sound: None,
            hurts: true,
            particle: 1,
        });

        session.inter_city_and_traffic_for_init().unwrap();

        assert!(session.inter_city.is_empty());
        assert_eq!(session.traffic_timer.period, TRAFFIC_TIMER_PERIOD_MS);
        assert_eq!(session.traffic_timer.time, 1);
        assert!(session.fires.is_empty());
        let state = session
            .loader
            .as_ref()
            .unwrap()
            .content
            .actors
            .world
            .state(gen_actor)
            .unwrap();
        assert_eq!(state.act_state(), ACTSTATE_ACTIVE);
        assert!(session.game_inline.act_state_changed());

        session.release_init_tail_part1_host().unwrap();
    }

    #[test]
    fn camera_and_chase_handles_no_player_and_snaps_camera_behind_player_with_zero_leaks() {
        let fixture = TestFixture::new("camera-chase");
        let (mut session, scene) = open_test_session(&fixture);

        // Playerless path succeeds cleanly.
        session.camera_and_chase_for_init().unwrap();
        assert_eq!(session.camera_runtime().player_frame(), None);
        assert_eq!(
            session.debris.gravity(),
            [0.0, -DEFAULT_DEBRIS_GRAVITY, 0.0]
        );

        // Install an active scene camera and a player frame at (10, 0, 20) facing +Z.
        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        let cam = session
            .driver
            .create_camera_frame(&mut session.arena, &session.resources, scene, &mut screen)
            .unwrap();
        session
            .arena
            .scene_set_active_camera(scene, Some(cam))
            .unwrap();
        session.arena.release(cam.frame()).unwrap();

        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
        let player = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(2);
        let player_frame = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .link_frame(player_frame, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(player_frame, [10.0, 0.0, 20.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(player_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.update_frame(player_frame).unwrap();
        session.arena.scene_add_frame(scene, player_frame).unwrap();
        session.arena.release(player_frame).unwrap();
        let player_ref = session.arena.lookup_reference(player_frame);
        session
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_state_mut_for_test(player)
            .frame = Some(player_ref);
        session.game_inline.set_player(Some(player));

        let before = session.owned_counts().unwrap();
        session.camera_and_chase_for_init().unwrap();

        assert_eq!(session.camera_runtime().camera_key(), Some(cam));
        assert_eq!(session.camera_runtime().player_frame(), Some(player_frame));
        let cam_pos = session.arena.frame_world_position(cam.frame()).unwrap();
        let cam_dir = session.arena.frame_world_direction(cam.frame()).unwrap();
        assert!((cam_pos[0] - 10.0).abs() < 1e-2, "cam_pos={cam_pos:?}");
        assert!(cam_pos[1] > 1.5, "cam_pos={cam_pos:?}");
        assert!(cam_pos[2] < 20.0, "cam_pos={cam_pos:?}");
        assert!(cam_dir[2] > 0.9, "cam_dir={cam_dir:?}");

        // Stage a live debris frame and verify release_init_tail_part1_host releases it cleanly.
        let debris_frame = session.arena.create_dummy_frame().unwrap();
        session.debris.push_debris(DebrisPiece::new(
            Some(debris_frame),
            [0.0, 2.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            0.0,
        ));
        session.release_init_tail_part1_host().unwrap();

        let after = session.owned_counts().unwrap();
        assert_eq!(after.live_frames, before.live_frames);
        assert!(session.debris.is_empty());
        assert_eq!(session.camera_runtime().camera_key(), None);
        assert_eq!(session.camera_runtime().player_frame(), None);
    }

    #[test]
    fn mission_systems_scans_scene_frames_and_releases_cleanly() {
        let fixture = TestFixture::new("mission-systems");
        let (mut session, scene) = open_test_session(&fixture);
        let primary = session.arena.scene_primary_sector(scene).unwrap().frame();

        // 1. Semaphore model (`semafor.i3d`) with RED/ORANGE/GREEN children.
        let sem_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        let sem_root = sem_model.root();
        session
            .arena
            .finish_original_model_open(sem_model, b"models\\semafor.i3d")
            .unwrap();
        session
            .arena
            .link_frame(sem_root, Some(primary), 0)
            .unwrap();
        session
            .arena
            .set_frame_direction(sem_root, [1.0, 0.0, 0.0], 0.0)
            .unwrap();
        session.arena.update_frame(sem_root).unwrap();
        let red_child = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(red_child, Some(b"RED"))
            .unwrap();
        session
            .arena
            .link_frame(red_child, Some(sem_root), 0)
            .unwrap();
        session.arena.add_frame(sem_model, red_child).unwrap();
        session.arena.release(red_child).unwrap();
        let green_child = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(green_child, Some(b"GREEN"))
            .unwrap();
        session
            .arena
            .link_frame(green_child, Some(sem_root), 0)
            .unwrap();
        session.arena.add_frame(sem_model, green_child).unwrap();
        session.arena.release(green_child).unwrap();
        session.arena.scene_add_frame(scene, sem_root).unwrap();
        session.arena.release(sem_root).unwrap();

        // 2. Telephone booth model (`PHbox01.i3d`).
        let phone_model = session
            .driver
            .create_model_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        let phone_root = phone_model.root();
        session
            .arena
            .finish_original_model_open(phone_model, b"models\\PHbox01.i3d")
            .unwrap();
        session
            .arena
            .link_frame(phone_root, Some(primary), 0)
            .unwrap();
        session.arena.scene_add_frame(scene, phone_root).unwrap();
        session.arena.release(phone_root).unwrap();

        // 3. Taxi point dummy (`taxi_point_01`).
        let taxi_dummy = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(taxi_dummy, Some(b"taxi_point_01"))
            .unwrap();
        session
            .arena
            .link_frame(taxi_dummy, Some(primary), 0)
            .unwrap();
        session.arena.scene_add_frame(scene, taxi_dummy).unwrap();
        session.arena.release(taxi_dummy).unwrap();

        // 4. City-music area and scream area.
        let music_area = session
            .driver
            .create_area_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        session
            .arena
            .set_frame_name(music_area.frame(), Some(b"city_music_downtown"))
            .unwrap();
        session
            .arena
            .link_frame(music_area.frame(), Some(primary), 0)
            .unwrap();
        session
            .arena
            .scene_add_frame(scene, music_area.frame())
            .unwrap();
        session.arena.release(music_area.frame()).unwrap();

        let scream_area = session
            .driver
            .create_area_frame(&mut session.arena, &session.resources, scene)
            .unwrap();
        session
            .arena
            .set_frame_name(scream_area.frame(), Some(b"enm_scrm_bar(0x04)"))
            .unwrap();
        session
            .arena
            .link_frame(scream_area.frame(), Some(primary), 0)
            .unwrap();
        session
            .arena
            .scene_add_frame(scene, scream_area.frame())
            .unwrap();
        session.arena.release(scream_area.frame()).unwrap();

        session.mission_systems_for_init().unwrap();

        let ms = session.mission_systems();
        assert_eq!(ms.compass.pos_x, 800 / 25);
        assert_eq!(ms.compass.pos_y, 600 / 40);
        assert_eq!(ms.semaphores.len(), 1);
        assert_eq!(ms.telephones.len(), 1);
        assert!(ms.telephones[0].phone_box);
        assert_eq!(ms.taxi_points.len(), 1);
        assert_eq!(ms.city_music_areas.len(), 1);
        assert_eq!(ms.scream_areas.len(), 1);
        assert_eq!(ms.scream_areas[0].id, 0x04);
        // PhaseX starts at 0 => red ON, green OFF.
        assert_ne!(session.arena.state(red_child).unwrap().flags & 1, 0);
        assert_eq!(session.arena.state(green_child).unwrap().flags & 1, 0);

        session.release_init_tail_part1_host().unwrap();
        // FreeSemaphores restores all lamps ON and clears mission_systems.
        assert_ne!(session.arena.state(green_child).unwrap().flags & 1, 0);
        assert!(session.mission_systems().semaphores.is_empty());
        assert!(session.mission_systems().telephones.is_empty());
        assert!(session.mission_systems().taxi_points.is_empty());
        assert!(session.mission_systems().city_music_areas.is_empty());
        assert!(session.mission_systems().scream_areas.is_empty());
    }
}
