//! Ordered `C_game::Init` dependency driver, not a substitute for the owners.
//!
//! Reference: mafia-re `c894500`, game/mission/game.cpp:259-1030, `C_game::Init`
//! (PC 0x5a0810, 0x314c bytes). Every reached operation is required;
//! unavailable dependencies return `Err`. Production wiring over the live
//! session owners follows below; VM, player, camera and HUD intake stays
//! out of scope and never becomes a silent success.
//!
//! Step order follows the native body verbatim, including progress marks and
//! `intern_load`/`anim_preload` gates. Names are descriptive; only PC
//! addresses and mafia-re-attributed PS2 names are cited as evidence.
#![forbid(unsafe_code)]

/// Descriptive phase boundaries in native `Init` order, not separately
/// reconstructed functions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InitStep {
    /// Refuse when already initialized (native `return false`).
    GuardNotInitialized,
    /// Mission state reset: pass flags, weather read, sound mute, score,
    /// cheats, timers, and cleared pools.
    ResetMissionState,
    /// Police shift begin: `ZacatekSmeny` + groups/follow/fight `Init`.
    PoliceBeginShift,
    /// Progress 0.0 (`_show_progress_`, GAME 0x5a3960 at 0x5a09ba), player
    /// navipoint clear and car-damage latch.
    PlayerNavi,
    /// Vehicle light/sound sector rebuild (`intern_load` only).
    VehicleSectors,
    /// Physics, cheat, time, program-pointer, and pool clears.
    PhysicsClear,
    /// `shvestky.GameInit`.
    PoliceGameInit,
    /// Taxi-driver flags and scream validity.
    TrafficFlags,
    /// Sound arena init, lightness clear, radar clear.
    SoundAndLightness,
    /// `GlobalProgramGameInit` then `Run("GameInitStart")`.
    GlobalProgramStart,
    /// `mafiaIndicators.GameInit` (game.cpp:334).
    IndicatorsGameInit,
    /// Box pools, static particles, `Mission_Start`, web `DeRiciConns`,
    /// force-feedback init.
    EffectsStart,
    /// Difference/crash pools clear.
    DiffClear,
    /// `blood_manager.GameInit` + frame-pool clears.
    BloodAndFramePools,
    /// Driver `FAST_FIND` save/clear, randomize, console registration.
    DriverAndConsoles,
    /// `AIManager.segments.Load`.
    SegmentsLoad,
    /// Clear `ActiveNewMission`, then load car tables only if `intern_load` is set.
    CarTables,
    /// `DelAllHydrants`, `DabingInit`, using-object clears, `driver_men`
    /// clear, then the steering wheels' animation times through the anim
    /// cache (game.cpp:400-420).
    HydrantsAndWheels,
    /// Shadow-model preload (`intern_load && anim_preload`: the 43
    /// `AddShadowModel` calls), shadow-item clears, progress 0.1
    /// (game.cpp:421-512).
    ShadowModels,
    /// Player select (last non-cutscene `ACTOR_PLAYER`), radar cars,
    /// `player_pos`/`player_speed`, camera behind the player,
    /// `camera_human`, `new C_don_ocas`, traffic visibility and element
    /// clear, door `ResetLinks` (mafia-re c894500
    /// game/mission/game.cpp:515-562, GAME 0x5a1549-0x5a1b14).
    PlayerSelect,
    /// The actors' loop (mafia-re c894500 game/mission/game.cpp:564-588,
    /// GAME 0x5a1b16-0x5a1c2b): `step`/`every`, the `intern_load` clears of
    /// `holes` and `scratches`, then per actor `SetActState(0)` when kept
    /// active or its class `GameInit`, `CalmVehicle(20)` for cars, and
    /// `_show_progress_(i * step + 0.1)` every `every` actors. A host check
    /// with no effect runs first (native Init has none): it refuses unless
    /// every actor's class `GameInit` is owned, refuses an `ACTOR_CAR` while
    /// `CalmVehicle` is not, and runs each owned actor's admission check;
    /// for a traffic generator that check predicts every counted model
    /// (the frame-actor buffer as `GameInit` would consume it, then
    /// `model_cache.Open`'s policy loaded into a scratch arena, then the
    /// `back1` read) and refuses a generator whose `CreateModel` would hit a
    /// host stop (a host loader error such as a missing file, a `back1`
    /// property of 64 or more characters, an unreadable "base" child).
    /// Unowned classes are named first, followed by the owned actors that
    /// would refuse too. Owned: `C_actor`'s, `C_detector`'s,
    /// `C_box_new`'s (InitBox or InitWheel, then `C_PhThing::GameInit`'s
    /// grid insert into the session's `gifCollision` and its sound frame
    /// from the session driver) and `C_door`'s (the linked door first, the
    /// frame relinked into the primary or omni sector, its grid box and
    /// `C_using_object::AddObject` entry, `SetState` for an open door, the
    /// turn; no sound plays because `initialized` is still false here) and
    /// `C_traffic_generator`'s (the active limit, the pedestrian order
    /// shuffled on the game's CRT `rand` stream, one
    /// `C_traffic_element::CreateModel` per listed model through the
    /// frame-actor buffer or the model cache and the arena's pose registry,
    /// the police count and the generators' statics). HOST POLICY, not
    /// native behaviour: kind bytes `CreateModel` leaves unwritten (a
    /// native `Open` failure word, no `back1` child, a `back1` property that
    /// is not 6 characters) read as 0, a non-police civilian, where natively
    /// they are leftover heap bytes (see
    /// `actor_world::unwritten_model_type_host_policy`).
    ActorsGameInit,
    /// Active/inactive/dead list rebuild + `ChangeActState`.
    ActorLists,
    /// InterCity init, traffic timers, fires clear.
    InterCityAndTraffic,
    /// Camera reset/bind/player, anim preload, dog/sledovacka/glass/debris.
    CameraAndChase,
    /// Compass, semaphores, roadblocks, telephones, signals, taxi points,
    /// city-music/scream areas, shadow tick; progress 0.7.
    MissionSystems,
    /// Track/scratch/stone/cartridge/hole/sound/sheet resources
    /// (`intern_load` only); progress 0.75 to 0.86.
    TrackResources,
    /// `rmorf.Mission_Start`, driver-state restore, indicator flags.
    RmorfAndDriverRestore,
    /// Player HUD clamp, `UpdateControls`, racing/garage init; progress 0.9.
    PlayerHud,
    /// Write buffers, `Run("GameInitEnd")`, skip frames, settings update,
    /// progress 1.0, progress teardown, volume restore.
    BuffersAndPrograms,
    /// Base-cache blocks (`base_cache.IsOpen()` only; `PrepareBaseBlocks`
    /// 0x5a3990 is itself a stub upstream).
    BaseBlocks,
    /// `initialized = true`, weather repair, player latch.
    MarkInitialized,
}

impl InitStep {
    /// Native order; used by tests to lock the sequence.
    pub const ORDER: &'static [InitStep] = &[
        InitStep::GuardNotInitialized,
        InitStep::ResetMissionState,
        InitStep::PoliceBeginShift,
        InitStep::PlayerNavi,
        InitStep::VehicleSectors,
        InitStep::PhysicsClear,
        InitStep::PoliceGameInit,
        InitStep::TrafficFlags,
        InitStep::SoundAndLightness,
        InitStep::GlobalProgramStart,
        InitStep::IndicatorsGameInit,
        InitStep::EffectsStart,
        InitStep::DiffClear,
        InitStep::BloodAndFramePools,
        InitStep::DriverAndConsoles,
        InitStep::SegmentsLoad,
        InitStep::CarTables,
        InitStep::HydrantsAndWheels,
        InitStep::ShadowModels,
        InitStep::PlayerSelect,
        InitStep::ActorsGameInit,
        InitStep::ActorLists,
        InitStep::InterCityAndTraffic,
        InitStep::CameraAndChase,
        InitStep::MissionSystems,
        InitStep::TrackResources,
        InitStep::RmorfAndDriverRestore,
        InitStep::PlayerHud,
        InitStep::BuffersAndPrograms,
        InitStep::BaseBlocks,
        InitStep::MarkInitialized,
    ];
}

/// Operations over the caller's actual game owners. There is no fallback
/// implementation for an unavailable dependency.
pub trait InitOperations {
    type Error;

    /// Execute the selected boundary in native order.
    fn execute(&mut self, step: InitStep) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct InitFailure<E> {
    pub step: InitStep,
    pub error: E,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InitRunError<E> {
    AlreadyEntered,
    Callback(InitFailure<E>),
}

/// Single-use progress for one invocation. Copying an unentered guard must
/// not provide two invocations of the same attempt.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct InitAttempt {
    entered: bool,
    last: Option<InitStep>,
}

impl InitAttempt {
    /// Run the same ordered initialization with host presentation at the
    /// reached sound-mute/render boundary. The frame is built from the live
    /// session only when that operation is reached. A failed capture/upload
    /// preserves the muted prefix and never marks volume restoration.
    ///
    /// This is integration of existing Rust owners, not a reconstruction of
    /// the original device virtual. Later unavailable Init owners still stop
    /// the attempt; producing a frame does not establish playable startup.
    pub fn run_with_presentation<F>(
        &mut self,
        session: &mut crate::mission_load_session::MissionLoadSession,
        target: [u32; 2],
        sequence: &mut crate::scene_render::SceneSnapshotSequence,
        present: F,
    ) -> Result<(), InitRunError<SessionInitError>>
    where
        F: FnMut(PresentedFrame<'_>) -> Result<(), String>,
    {
        self.run(&mut PresentedSessionInit {
            session,
            target,
            sequence,
            present,
        })
    }

    pub fn last(&self) -> Option<InitStep> {
        self.last
    }

    pub fn entered(&self) -> bool {
        self.entered
    }

    pub fn run<O: InitOperations>(&mut self, ops: &mut O) -> Result<(), InitRunError<O::Error>> {
        if self.entered {
            return Err(InitRunError::AlreadyEntered);
        }
        self.entered = true;
        for step in InitStep::ORDER {
            self.last = Some(*step);
            ops.execute(*step)
                .map_err(|error| InitRunError::Callback(InitFailure { step: *step, error }))?;
        }
        Ok(())
    }
}

/// What the host presentation receives from the presented `Init`: the
/// retained scene at the `ResetMissionState` render boundary, or the live
/// loading screen at a `GM_LoadProgress::Present` (GAME 0x5e3d40) reached
/// through `_show_progress_`. One callback, one host presentation path.
pub enum PresentedFrame<'a> {
    Scene(&'a crate::scene_render::CanonicalSceneSnapshot),
    LoadingScreen(crate::load_scene_callback::LoadingScreenFrame<'a>),
}

/// Production `Init` failure over the live session owners. The display
/// always carries the originating `InitStep` prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionInitError(pub String);

impl SessionInitError {
    fn prefixed(step: InitStep, detail: impl std::fmt::Display) -> Self {
        Self(format!("{step:?}: {detail}"))
    }
}

impl std::fmt::Display for SessionInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SessionInitError {}

struct PresentedSessionInit<'a, F> {
    session: &'a mut crate::mission_load_session::MissionLoadSession,
    target: [u32; 2],
    sequence: &'a mut crate::scene_render::SceneSnapshotSequence,
    present: F,
}

impl<F> InitOperations for PresentedSessionInit<'_, F>
where
    F: FnMut(PresentedFrame<'_>) -> Result<(), String>,
{
    type Error = SessionInitError;

    fn execute(&mut self, step: InitStep) -> Result<(), Self::Error> {
        let present = &mut self.present;
        match step {
            InitStep::ResetMissionState => self
                .session
                .reset_game_mission_state_with_presentation(
                    self.target,
                    self.sequence,
                    &mut |snapshot| present(PresentedFrame::Scene(snapshot)),
                )
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PlayerNavi => self
                .session
                .player_navi_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::ShadowModels => self
                .session
                .shadow_models_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::ActorsGameInit => self
                .session
                .actors_game_init_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::MissionSystems => self
                .session
                .mission_systems_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::TrackResources => self
                .session
                .track_resources_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PlayerHud => self
                .session
                .player_hud_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::BuffersAndPrograms => self
                .session
                .buffers_and_programs_for_init_presented(&mut |frame| {
                    present(PresentedFrame::LoadingScreen(frame))
                })
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            _ => self.session.execute(step),
        }
    }
}

/// Production wiring of the driver over the live session owners. Owned:
/// the `Init` guard (live initialized flag + open prefix), the reached
/// `ResetMissionState` span (weather reads, mute/render, list clears, score
/// with the installed HUD, flag stores), the `AIManager` police shift begin
/// and groups/follow/fight `Init`, the `PlayerNavi` progress mark,
/// navigation-point clear and car-damage latch, the `VehicleSectors`
/// `intern_load` gate with the `C_Vehicle` sector clears and the
/// `cbEnumSectors` walk of the primary sector, the `PhysicsClear` span,
/// police init, traffic flags, the sound-arena/lightness/radar clears,
/// the mission-global program `GameInit` and the `GameInitStart` run, the
/// HUD `GameInit` dial/icon selection, the `EffectsStart` box-placement
/// clears, `LoadStaticParticles`, `Mission_Start` and `DeRiciConns` up to
/// `ff_manager.GameInit`, the borrowed diff-list and crash-counter resets,
/// the base-cache `IsOpen` read, segment loading and, after its normal return,
/// the new-mission flag clear and the gated car tyre/material/particle
/// loads, `DelAllHydrants`, `DabingInit`, the using-object clears, the
/// `driver_men` clear and both steering-wheel times read through the anim
/// cache's `Create` over the installation (each `LoadAnimation` pumping
/// `ProcessWinMessages` once through the session's selected host message
/// pump), and `ShadowModels`: with its gate set, the 43 `AddShadowModel`
/// shadows created through the session driver and opened from the
/// installation's `.6ds` files (a missing file keeps an empty shadow), then
/// the shadow-item clears and the 0.1 progress mark (presented like
/// `PlayerNavi`'s), then `PlayerSelect` over the mission's actors: the
/// player, the radar cars, `player_pos`, the scene camera put behind the
/// player, `camera_human`, the game's `C_don_ocas`, the pedestrian
/// statics' `SetVisible(true)` and `ClearElements` and each door's
/// `ResetLinks`, then `ActorsGameInit` once its no-effect preflight finds
/// every mission actor's class `GameInit` owned (`C_actor`'s,
/// `C_detector`'s, `C_box_new`'s, `C_door`'s and `C_traffic_generator`'s
/// are) and every owned actor admitted (each class's own admission check;
/// for a traffic generator, the prediction of each counted model through
/// the frame-actor buffer, `model_cache.Open`'s policy in a scratch arena
/// and the `back1` read):
/// the `intern_load` holes/scratches clears, each actor's `GameInit` in list
/// order and the progress marks (presented like `PlayerNavi`'s); an unowned
/// class refuses the whole step before any effect, naming every class and
/// then the owned actors that would refuse too; with every class owned the
/// first refused actor is named.
/// Listed hydrants or using objects and an unselected pump
/// mode stop explicitly. The
/// `MarkInitialized` step owns its flag write. The driver stops at the first
/// unowned step, reports its name and preserves earlier effects.
/// Rendering never runs here. This is the owned `Init` prefix without
/// claiming gameplay.
impl InitOperations for crate::mission_load_session::MissionLoadSession {
    type Error = SessionInitError;

    fn execute(&mut self, step: InitStep) -> Result<(), Self::Error> {
        match step {
            InitStep::GuardNotInitialized => self
                .guard_game_init_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::ResetMissionState => self
                .reset_game_mission_state_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PoliceBeginShift => self
                .police_begin_shift_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PlayerNavi => self
                .player_navi_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::VehicleSectors => self
                .vehicle_sectors_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PhysicsClear => self
                .physics_clear_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PoliceGameInit => self
                .apply_police_game_init_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::TrafficFlags => self
                .apply_traffic_flags_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::SoundAndLightness => self
                .sound_and_lightness_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::GlobalProgramStart => self
                .global_program_start_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::IndicatorsGameInit => self
                .indicators_game_init_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::EffectsStart => self
                .effects_start_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::DiffClear => self
                .diff_clear_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::BloodAndFramePools => self
                .blood_and_frame_pools_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::DriverAndConsoles => self
                .driver_and_consoles_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::SegmentsLoad => self
                .segments_load_for_init()
                .map(|_| ())
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::CarTables => self
                .car_tables_for_init()
                .map(|_| ())
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::HydrantsAndWheels => self
                .hydrants_and_wheels_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::ShadowModels => self
                .shadow_models_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PlayerSelect => self
                .player_select_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::ActorsGameInit => self
                .actors_game_init_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::ActorLists => self
                .actor_lists_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::InterCityAndTraffic => self
                .inter_city_and_traffic_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::CameraAndChase => self
                .camera_and_chase_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::MissionSystems => self
                .mission_systems_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::TrackResources => self
                .track_resources_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::RmorfAndDriverRestore => self
                .rmorf_and_driver_restore_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::PlayerHud => self
                .player_hud_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::BuffersAndPrograms => self
                .buffers_and_programs_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::BaseBlocks => self
                .read_base_blocks_for_init()
                .map(|_| ())
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
            InitStep::MarkInitialized => self
                .mark_game_initialized_for_init()
                .map_err(|detail| SessionInitError::prefixed(step, detail)),
        }
    }
}

#[cfg(test)]
#[path = "game_init_session_tests.rs"]
mod session_tests;

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder {
        visited: Vec<InitStep>,
        fail_at: Option<InitStep>,
    }

    impl InitOperations for Recorder {
        type Error = &'static str;

        fn execute(&mut self, step: InitStep) -> Result<(), Self::Error> {
            self.visited.push(step);
            if self.fail_at == Some(step) {
                return Err("unavailable owner");
            }
            Ok(())
        }
    }

    #[test]
    fn order_matches_native_init_body() {
        // Guard first, mark-initialized last; player select precedes actor
        // init; programs close the sequence after resources.
        assert_eq!(
            InitStep::ORDER.first(),
            Some(&InitStep::GuardNotInitialized)
        );
        assert_eq!(InitStep::ORDER.last(), Some(&InitStep::MarkInitialized));
        let position = |step| InitStep::ORDER.iter().position(|s| *s == step).unwrap();
        assert!(position(InitStep::PlayerSelect) < position(InitStep::ActorsGameInit));
        assert!(position(InitStep::ActorsGameInit) < position(InitStep::CameraAndChase));
        assert!(position(InitStep::GlobalProgramStart) < position(InitStep::BuffersAndPrograms));
        assert!(position(InitStep::TrackResources) < position(InitStep::RmorfAndDriverRestore));
        assert_eq!(InitStep::ORDER.len(), 31);
        let mut distinct = InitStep::ORDER.to_vec();
        distinct.sort_by_key(|s| *s as u8);
        distinct.dedup_by_key(|s| *s as u8);
        assert_eq!(distinct.len(), InitStep::ORDER.len());
    }

    #[test]
    fn successful_run_visits_every_step_once() {
        let mut ops = Recorder {
            visited: Vec::new(),
            fail_at: None,
        };
        let mut attempt = InitAttempt::default();
        assert_eq!(attempt.run(&mut ops), Ok(()));
        assert_eq!(ops.visited, InitStep::ORDER);
        assert_eq!(attempt.last(), Some(InitStep::MarkInitialized));
        assert_eq!(attempt.run(&mut ops), Err(InitRunError::AlreadyEntered));
        assert_eq!(ops.visited, InitStep::ORDER);
    }

    #[test]
    fn failure_retains_prefix_and_refuses_replay() {
        let mut ops = Recorder {
            visited: Vec::new(),
            fail_at: Some(InitStep::PoliceGameInit),
        };
        let mut attempt = InitAttempt::default();
        assert_eq!(
            attempt.run(&mut ops),
            Err(InitRunError::Callback(InitFailure {
                step: InitStep::PoliceGameInit,
                error: "unavailable owner",
            }))
        );
        assert_eq!(attempt.last(), Some(InitStep::PoliceGameInit));
        assert_eq!(
            &ops.visited,
            &InitStep::ORDER[..=InitStep::ORDER
                .iter()
                .position(|s| *s == InitStep::PoliceGameInit)
                .unwrap()]
        );
        assert_eq!(attempt.run(&mut ops), Err(InitRunError::AlreadyEntered));
    }

    #[test]
    fn indicators_steps_delegate_to_hud_owner() {
        // The session still lacks the HUD field, so its own arms stay
        // unavailable; the live owner contract is `IndicatorsInit`, which
        // executes exactly the two indicator-owned steps.
        use crate::indicators::{IndicatorsInit, IndicatorsState, TimerClock, INDF_PLAYER};
        let mut state = IndicatorsState::constructed(TimerClock {
            hour: 9,
            minute: 0,
            second: 0,
        });
        let mut ops = IndicatorsInit {
            state: &mut state,
            night_mission: false,
            speedometer_mph: true,
            player_energy_fraction: Some(0.5),
        };
        ops.execute(InitStep::IndicatorsGameInit).unwrap();
        assert_eq!(ops.state.dial_asset(), Some("2intmph.tga"));
        ops.execute(InitStep::PlayerHud).unwrap();
        assert_eq!(ops.state.show_flags(), INDF_PLAYER);
        assert_eq!(ops.state.lives(), 50);
        let error = ops.execute(InitStep::PoliceBeginShift).unwrap_err();
        assert_eq!(error.step, InitStep::PoliceBeginShift);
    }
}
