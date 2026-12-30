//! Deterministic scripted gameplay capture runner, offscreen DX12 HUD
//! compositing, and telemetry/profile builders.
#![forbid(unsafe_code)]

use super::{
    apply_scene_camera_to_resident_snapshot, apply_session_visual_environment_with_draw_distance,
    boot_mission_session, camera_mode_label_for, estimate_rpm_norm, first_mission_capture,
    gpu_sync, is_carcyclopedia_mission, is_menu_or_cutscene_mission, is_night_mission, playback,
    playback_stopped, race_capture, resolve_planar_reflection_config,
    resolve_scene_camera_for_resident_snapshot, script_menu, teardown_live_resources,
    validate_mission_name, validate_model_directories, validate_root_path, validate_viewport,
    BootInfo, CarcyclopediaHostState, SceneCameraPose, SceneGpuSync, TickSummary,
    CAMERA_MODE_LABELS, DEFAULT_CAPTURE_VIEWPORT, FIXED_TICK_MS, INTERACTIVE_AUDIO_SAMPLE_RATE,
    MAX_SCRIPTED_TICKS,
};
use lhr_engine::{
    cutscene_camera::CutsceneTimelineState,
    game_loadsave_lifecycle::FreerideState,
    game_options::GameOptions,
    host_message_pump::HostMessagePumpMode,
    mafia_hud_assets::MafiaHudAssets,
    mise01_mission::Mise01MissionState,
    mission_load_session::{
        GameplayInputState, MissionLoadSession, MissionOwnedCounts, FREERIDE_MISSION,
    },
    save_profile::{self, GameSaveProfile, SAVE_PROFILE_VERSION},
    scene_render::SceneSnapshotSequence,
    session_hud_overlay::{
        composite_hud_on_png_with_assets, load_localized_text_db, project_world_fx_with_camera,
        telemetry_from_session_with_text, HudTextLookup, LiveHudTelemetry, PauseMenuOverlay,
    },
    session_vehicle_audio_bridge::mafia_music,
    session_world_fx,
};
use lhr_render::{Renderer, Scene, ShadowMapConfig};
use std::path::{Path, PathBuf};

/// Default Freeride selection (`CAR=1, FLAGS=0, LOCATION=1, TRAFFIC=1.0, PEDESTRIANS=1.0, POLICE=1.0`).
pub fn default_freeride_selection() -> FreerideState {
    let mut state = FreerideState::default();
    state.store_a(1, 0, 1.0, 1.0, 1.0);
    state.store_b(1);
    state
}

/// Deterministic gameplay input script executed by [`run_scripted_gameplay_capture`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScriptedAction {
    #[default]
    Idle,
    WalkForward,
    DriveForward,
    DriveTurnRight,
    BoardAndDrive,
    CityShowcase,
    Mise01Playthrough,
    FreerideTaxi,
    CombatShowcase,
    LocomotionShowcase,
    AutodromRace,
    TaxiShift,
    WeaponShowcase,
    MorelloParty,
    ParnikMission,
    MolotovShowcase,
    GalleryFinale,
    CombatMechanicsShowcase,
    CarcyclopediaShowcase,
    ChampionshipShowcase,
    PoliceShowcase,
}

impl ScriptedAction {
    /// Parse a CLI script selector into a [`ScriptedAction`].
    #[allow(dead_code)]
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "idle" => Ok(Self::Idle),
            "walk" | "walk-forward" | "walk_forward" => Ok(Self::WalkForward),
            "drive" | "drive-forward" | "drive_forward" => Ok(Self::DriveForward),
            "turn-right" | "drive-turn-right" | "drive_turn_right" => Ok(Self::DriveTurnRight),
            "board" | "board-and-drive" | "board_and_drive" => Ok(Self::BoardAndDrive),
            "city-showcase" | "city_showcase" | "showcase" => Ok(Self::CityShowcase),
            "mise01-playthrough" | "mise01_playthrough" | "mise01" | "mission1" => {
                Ok(Self::Mise01Playthrough)
            }
            "freeride-taxi" | "freeride_taxi" | "taxi" => Ok(Self::FreerideTaxi),
            "combat-showcase" | "combat_showcase" | "combat" => Ok(Self::CombatShowcase),
            "locomotion-showcase" | "locomotion_showcase" | "anim-showcase" | "locomotion" => {
                Ok(Self::LocomotionShowcase)
            }
            "autodrom-race" | "autodrom_race" | "autodrom" | "fairplay" => Ok(Self::AutodromRace),
            "taxi-shift" | "taxi_shift" | "mise02a-taxi" => Ok(Self::TaxiShift),
            "weapon-showcase" | "weapon_showcase" | "weapons" => Ok(Self::WeaponShowcase),
            "morello-party" | "morello_party" | "mise03-morello" => Ok(Self::MorelloParty),
            "parnik-mission" | "parnik_mission" | "mise14-parnik" => Ok(Self::ParnikMission),
            "molotov-showcase" | "molotov_showcase" | "molotov" | "grenades" => {
                Ok(Self::MolotovShowcase)
            }
            "gallery-finale" | "gallery_finale" | "gallery" | "mise20-galery" => {
                Ok(Self::GalleryFinale)
            }
            "combat-mechanics-showcase"
            | "combat_mechanics_showcase"
            | "combat-mechanics"
            | "combat_mechanics" => Ok(Self::CombatMechanicsShowcase),
            "carcyclopedia-showcase"
            | "carcyclopedia_showcase"
            | "carcyclopedia"
            | "autosalon" => Ok(Self::CarcyclopediaShowcase),
            "championship-showcase"
            | "championship_showcase"
            | "championship"
            | "grand-prix"
            | "grand_prix" => Ok(Self::ChampionshipShowcase),
            "police-showcase"
            | "police_showcase"
            | "police"
            | "police-pursuit"
            | "police_pursuit" => Ok(Self::PoliceShowcase),
            _ => Err(format!(
                "Unknown gameplay script '{raw}'; expected idle, walk-forward, drive-forward, drive-turn-right, board-and-drive, city-showcase, mise01-playthrough, freeride-taxi, combat-showcase, locomotion-showcase, autodrom-race, taxi-shift, weapon-showcase, morello-party, parnik-mission, molotov-showcase, gallery-finale, combat-mechanics-showcase, carcyclopedia-showcase, championship-showcase or police-showcase"
            )),
        }
    }

    /// Generate the [`GameplayInputState`] for zero-based `tick_index`, taking
    /// into account whether the player is currently inside a vehicle.
    pub fn input_for_tick(self, tick_index: u32, in_car: bool) -> GameplayInputState {
        match self {
            Self::Idle => GameplayInputState::default(),
            Self::WalkForward => GameplayInputState {
                forward: 1.0,
                ..GameplayInputState::default()
            },
            Self::DriveForward => {
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::DriveTurnRight => {
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        right: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::BoardAndDrive => {
                if in_car {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                } else if tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        enter_exit_car_pressed: tick_index.is_multiple_of(15),
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::CityShowcase => {
                // Ticks 1..=10 (0-based 0..=9): briefly draw Colt 1911 (`1`),
                // holster (`Q`), board nearby car (`E`) if not yet in car, and
                // toggle headlights ON (`L`) when daytime.
                if tick_index < 10 {
                    return GameplayInputState {
                        select_weapon_slot: (tick_index == 0).then_some(1),
                        toggle_holster: tick_index == 3,
                        enter_exit_car_pressed: !in_car && (tick_index == 5 || tick_index == 8),
                        toggle_headlights: tick_index == 6,
                        ..GameplayInputState::default()
                    };
                }
                // Ticks 11..=180+: accelerate smoothly through Lost Heaven
                // streets with gentle curves so city speeding & radar blips shine.
                if !in_car {
                    GameplayInputState {
                        forward: 1.0,
                        enter_exit_car_pressed: tick_index.is_multiple_of(15),
                        ..GameplayInputState::default()
                    }
                } else {
                    let (left, right) = if (110..125).contains(&tick_index) {
                        (0.0, 0.15)
                    } else if (140..155).contains(&tick_index) {
                        (0.15, 0.0)
                    } else {
                        (0.0, 0.0)
                    };
                    GameplayInputState {
                        forward: 1.0,
                        left,
                        right,
                        ..GameplayInputState::default()
                    }
                }
            }
            // The VM handles boarding. Street steering needs the live
            // network and cab, so it is supplied by the capture loop.
            Self::Mise01Playthrough => GameplayInputState::default(),
            Self::FreerideTaxi => {
                // Drive smoothly forward in the Freeride taxi to pick up the
                // passenger waypoint and head toward dropoff, exercising the
                // `$500` cash HUD, vehicle health/fuel gauges, and fare loop.
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::CombatShowcase => {
                let select_weapon_slot = match tick_index {
                    0 => Some(1),
                    115 => Some(2),
                    _ => None,
                };
                let fire_weapon = matches!(tick_index, 4 | 24 | 44)
                    || ((120..=140).contains(&tick_index) && (tick_index - 120).is_multiple_of(6));
                let reload_weapon = tick_index == 50;
                GameplayInputState {
                    select_weapon_slot,
                    fire_weapon,
                    reload_weapon,
                    ..GameplayInputState::default()
                }
            }
            Self::LocomotionShowcase => match tick_index {
                0..=24 => GameplayInputState::default(),
                25..=84 => GameplayInputState {
                    forward: 1.0,
                    ..GameplayInputState::default()
                },
                85..=139 => GameplayInputState {
                    forward: 1.0,
                    sprint_or_handbrake: true,
                    ..GameplayInputState::default()
                },
                140..=174 => GameplayInputState {
                    backward: 1.0,
                    ..GameplayInputState::default()
                },
                175..=214 => GameplayInputState {
                    right: 1.0,
                    select_weapon_slot: (tick_index == 175).then_some(1),
                    fire_weapon: matches!(tick_index, 185 | 200),
                    ..GameplayInputState::default()
                },
                215..=259 => GameplayInputState {
                    forward: 1.0,
                    select_weapon_slot: (tick_index == 215).then_some(2),
                    fire_weapon: matches!(tick_index, 225 | 232 | 239),
                    ..GameplayInputState::default()
                },
                _ => GameplayInputState::default(),
            },
            Self::AutodromRace => {
                // Drive forward on the Fairplay circuit (boarding on tick 0 if
                // on foot) with gentle right-hand steering through the oval
                // bends to exercise `mise06-autodrom` race HUD/telemetry.
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    let (left, right) = if (120..155).contains(&tick_index) {
                        (0.0, 0.25)
                    } else if (210..245).contains(&tick_index) {
                        (0.0, 0.2)
                    } else {
                        (0.0, 0.0)
                    };
                    GameplayInputState {
                        forward: 1.0,
                        left,
                        right,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::TaxiShift => {
                // Drive forward through Lost Heaven (boarding on tick 0 if on
                // foot) to exercise `mise02a-taxi` 5-passenger shift HUD/telemetry.
                if !in_car && tick_index == 0 {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    GameplayInputState {
                        forward: 1.0,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::WeaponShowcase => {
                // Deterministic 175-tick showcase exercising all 4 3D weapons in
                // Tommy's hand: Colt 1911 (1), Thompson 1928 (2), Pump Shotgun
                // (3), and Baseball Bat (4).
                let select_weapon_slot = match tick_index {
                    0 => Some(1),
                    45 => Some(2),
                    95 => Some(3),
                    140 => Some(4),
                    _ => None,
                };
                let fire_weapon = matches!(tick_index, 12 | 30 | 55 | 62 | 69 | 110 | 155);
                GameplayInputState {
                    select_weapon_slot,
                    fire_weapon,
                    ..GameplayInputState::default()
                }
            }
            Self::MorelloParty => {
                // Draw Baseball Bat (4) on tick 0, sprint toward Morello's cars,
                // and swing periodically every 30 ticks to exercise `mise03-morello`.
                GameplayInputState {
                    select_weapon_slot: (tick_index == 0).then_some(4),
                    forward: 1.0,
                    sprint_or_handbrake: true,
                    fire_weapon: tick_index > 0 && tick_index.is_multiple_of(30),
                    ..GameplayInputState::default()
                }
            }
            Self::ParnikMission => {
                // Draw Colt 1911 (1) on tick 0, walk forward along the steamboat
                // deck, and fire on tick 70 to exercise `mise14-parnik`.
                GameplayInputState {
                    select_weapon_slot: (tick_index == 0).then_some(1),
                    forward: 1.0,
                    fire_weapon: tick_index == 70,
                    ..GameplayInputState::default()
                }
            }
            Self::MolotovShowcase => {
                // Ticks 0..=5 select Molotov (5), tick 8 throws Molotov,
                // ticks 10..=45 watch impact & burning fire pool,
                // tick 50 selects Frag Grenade (6), tick 54 throws Frag Grenade,
                // ticks 55..=145+ watch bounce & 5s explosion.
                let select_weapon_slot = match tick_index {
                    0..=5 => Some(5),
                    50 => Some(6),
                    _ => None,
                };
                let fire_weapon = matches!(tick_index, 8 | 54);
                GameplayInputState {
                    select_weapon_slot,
                    fire_weapon,
                    ..GameplayInputState::default()
                }
            }
            Self::GalleryFinale => {
                // Art Gallery ("Smrt umění") combat showcase:
                // tick 0 selects Thompson 1928 (2), advances & fires bursts at
                // hostile enemies, tick 56 selects Molotov (5) & tick 62 throws it,
                // ticks 72 / 110 press G Medkit, tick 80 re-equips Thompson (2)
                // and engages in sustained return-fire combat.
                let select_weapon_slot = match tick_index {
                    0 | 80 => Some(2),
                    56 => Some(5),
                    _ => None,
                };
                let forward = if (1..=55).contains(&tick_index) || (85..=120).contains(&tick_index)
                {
                    1.0
                } else if (68..=78).contains(&tick_index) {
                    0.5
                } else {
                    0.0
                };
                let fire_weapon = matches!(tick_index, 20 | 26 | 32 | 38 | 44 | 50 | 62)
                    || ((85..=170).contains(&tick_index) && (tick_index - 85).is_multiple_of(8));
                let use_medkit_pressed = matches!(tick_index, 72 | 110);
                GameplayInputState {
                    forward,
                    select_weapon_slot,
                    fire_weapon,
                    use_medkit_pressed,
                    ..GameplayInputState::default()
                }
            }
            Self::CombatMechanicsShowcase => match tick_index {
                // Ticks 1..=30: crouch walk forward.
                1..=30 => GameplayInputState {
                    forward: 1.0,
                    crouch: true,
                    ..GameplayInputState::default()
                },
                // Tick 35: jump.
                35 => GameplayInputState {
                    jump_pressed: true,
                    ..GameplayInputState::default()
                },
                // Ticks 50..=120: select Colt 1911 (Digit1), aim & fire at hostile targets.
                50..=120 => GameplayInputState {
                    select_weapon_slot: (tick_index == 50).then_some(1),
                    fire_weapon: tick_index >= 54 && (tick_index - 54).is_multiple_of(8),
                    ..GameplayInputState::default()
                },
                // Ticks 121..=160: approach and trigger interact (`E`) to collect pickups/interact.
                121..=160 => GameplayInputState {
                    forward: 1.0,
                    enter_exit_car_pressed: (tick_index - 121).is_multiple_of(10),
                    ..GameplayInputState::default()
                },
                _ => GameplayInputState::default(),
            },
            Self::CarcyclopediaShowcase => GameplayInputState::default(),
            Self::ChampionshipShowcase => {
                // Racing Championship showcase: board car if not already seated, then
                // accelerate hard down the first stretch of Autodrom Round 1.
                if !in_car && tick_index.is_multiple_of(10) {
                    GameplayInputState {
                        enter_exit_car_pressed: true,
                        ..GameplayInputState::default()
                    }
                } else {
                    let (left, right) = if (90..112).contains(&tick_index) {
                        (0.0, 0.22)
                    } else if (130..150).contains(&tick_index) {
                        (0.15, 0.0)
                    } else {
                        (0.0, 0.0)
                    };
                    GameplayInputState {
                        forward: 1.0,
                        left,
                        right,
                        ..GameplayInputState::default()
                    }
                }
            }
            Self::PoliceShowcase => {
                // Police pursuit showcase in freeride: exit car if seated, draw Thompson 1928,
                // and fire bursts to trigger Tier 3 Shootout & 3D police roadblock!
                if in_car && tick_index < 6 {
                    GameplayInputState {
                        enter_exit_car_pressed: tick_index == 0 || tick_index == 3,
                        ..GameplayInputState::default()
                    }
                } else if tick_index < 10 {
                    GameplayInputState {
                        select_weapon_slot: (tick_index == 6).then_some(2),
                        ..GameplayInputState::default()
                    }
                } else {
                    let fire_weapon = matches!(tick_index, 12 | 16 | 20 | 24)
                        || (tick_index >= 32 && tick_index.is_multiple_of(18));
                    let forward = if (30..80).contains(&tick_index) {
                        0.85
                    } else {
                        0.0
                    };
                    GameplayInputState {
                        forward,
                        fire_weapon,
                        ..GameplayInputState::default()
                    }
                }
            }
        }
    }
}

/// Configuration for [`run_scripted_gameplay_capture`].
#[derive(Clone, Debug)]
pub struct ScriptedCaptureConfig {
    pub root: PathBuf,
    pub mission: String,
    pub model_directories: Vec<String>,
    pub freeride_selection: Option<FreerideState>,
    pub script: ScriptedAction,
    pub ticks: u32,
    pub output_path: PathBuf,
    /// Optional 44.1 kHz stereo WAV of the audio mixed on executed ticks.
    pub audio_out_path: Option<PathBuf>,
    /// Optional intermediate captures `(tick_1_based, path)` recorded during the run.
    /// The final frame is always written to [`Self::output_path`] after all ticks complete.
    pub extra_captures: Vec<(u32, PathBuf)>,
    pub viewport: [u32; 2],
    pub linear_filtering: bool,
}

impl ScriptedCaptureConfig {
    #[allow(dead_code)]
    pub fn new(
        root: PathBuf,
        mission: impl Into<String>,
        script: ScriptedAction,
        ticks: u32,
        output_path: PathBuf,
    ) -> Self {
        Self {
            root,
            mission: mission.into(),
            model_directories: vec!["Models".into()],
            freeride_selection: None,
            script,
            ticks,
            output_path,
            audio_out_path: None,
            extra_captures: Vec::new(),
            viewport: DEFAULT_CAPTURE_VIEWPORT,
            linear_filtering: false,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_root_path(&self.root)?;
        validate_mission_name(&self.mission)?;
        validate_model_directories(&self.model_directories)?;
        validate_viewport(self.viewport)?;
        if self.ticks > MAX_SCRIPTED_TICKS {
            return Err(format!(
                "Scripted gameplay tick count {} exceeds maximum {MAX_SCRIPTED_TICKS}",
                self.ticks
            ));
        }
        if self.output_path.as_os_str().is_empty() {
            return Err("Scripted gameplay capture requires a non-empty output path".into());
        }
        if let Some(ref audio_path) = self.audio_out_path {
            if audio_path.as_os_str().is_empty() {
                return Err("Scripted gameplay audio output path must not be empty".into());
            }
        }
        for (tick, path) in &self.extra_captures {
            if *tick == 0 || *tick > self.ticks {
                return Err(format!(
                    "Extra capture tick {tick} must be within 1..={}",
                    self.ticks
                ));
            }
            if path.as_os_str().is_empty() {
                return Err("Extra capture path must not be empty".into());
            }
        }
        Ok(())
    }
}

/// Summary returned by [`run_scripted_gameplay_capture`].
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ScriptedCaptureReport {
    pub mission: String,
    pub script: ScriptedAction,
    pub ticks_executed: u64,
    pub initial_streamed_blocks: usize,
    pub initial_streamed_models: usize,
    pub total_streamed_blocks_activated: usize,
    pub total_streamed_models_spawned: usize,
    pub player_anim_ticked_frames: u64,
    pub final_player_pos: [f32; 3],
    pub final_player_yaw: f32,
    pub final_in_car: bool,
    pub final_car_speed_kmh: f32,
    pub final_car_gear: i32,
    pub final_camera_pos: [f32; 3],
    pub final_camera_target: [f32; 3],
    pub final_traffic_cars_active: usize,
    pub final_traffic_cars_moved: usize,
    pub final_pedestrians_moved: usize,
    pub final_pedestrians_animated: usize,
    pub final_mission_humans_animated: usize,
    pub final_headlights_lit: usize,
    pub final_railways_moved: usize,
    pub final_bridges_updated: usize,
    pub final_mise01: Mise01MissionState,
    pub shots_fired: u32,
    pub hits_landed: u32,
    pub enemies_defeated: u32,
    pub hostile_visuals: usize,
    pub dropped_weapons: usize,
    pub cash_usd: i32,
    pub fares_completed: u32,
    pub fines_paid: u32,
    pub game_over: bool,
    pub captured_paths: Vec<PathBuf>,
    pub owned_counts_after_disposal: MissionOwnedCounts,
    pub zero_leaks: bool,
}

pub(super) fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "Cannot create screenshot directory {}: {error}",
                    parent.display()
                )
            })?;
        }
    }
    Ok(())
}

pub(super) fn build_live_hud_telemetry(
    session: &MissionLoadSession,
    text_db: Option<&lhr_assets::TextDb>,
    summary: &TickSummary,
    viewport: [u32; 2],
    mission_label: &str,
    fallback_camera_label: &'static str,
) -> LiveHudTelemetry {
    let tick_state = session.gameplay_tick_state();
    let live_rpm = tick_state.car_rpm;
    let rpm_norm = if summary.in_car && live_rpm.is_finite() && live_rpm > 0.0 {
        live_rpm.clamp(0.0, 1.0)
    } else {
        estimate_rpm_norm(summary.in_car, summary.car_speed_kmh, summary.car_gear)
    };
    let live_camera_label = if tick_state.tick_count > 0 {
        camera_mode_label_for(tick_state.camera_distance_mode)
    } else {
        fallback_camera_label
    };
    let mut hud = telemetry_from_session_with_text(
        session,
        text_db.map(|db| db as &dyn HudTextLookup),
        summary.in_car,
        summary.car_speed_kmh,
        summary.car_gear,
        rpm_norm,
        summary.player_pos,
        summary.player_yaw,
        mission_label,
        live_camera_label,
        summary.tick_count,
    );
    hud.is_night_mission = is_night_mission(mission_label);
    hud.speed_limiter_on = tick_state.speed_limiter_enabled;
    let camera_under_roof =
        session_world_fx::is_camera_under_roof(session.collision(), summary.camera_pos);
    hud.rain_intensity = if camera_under_roof {
        0.0
    } else {
        tick_state.weather_particles.rain_intensity
    };
    if tick_state.freeride_economy.active {
        if let Some(detailed) = tick_state.freeride_economy.objective_text_detailed() {
            hud.objective_text = Some(detailed);
        }
    }
    hud.exhaust_smoke_alpha = tick_state.weather_particles.exhaust_smoke_alpha;
    hud.particle_tick = tick_state.weather_particles.tick_counter;
    hud.crosshair_spread = tick_state.crosshair_spread();
    hud.crosshair_hit_flash = tick_state.crosshair_hit_flash();
    hud.engine_smoke_alpha = tick_state.engine_smoke_alpha;
    hud.sniper_scope_active = tick_state.sniper_scope_active;
    hud.city_service_prompt = tick_state.city_service_prompt.clone();
    let cam_delta_sq = (summary.camera_target[0] - summary.camera_pos[0]).powi(2)
        + (summary.camera_target[1] - summary.camera_pos[1]).powi(2)
        + (summary.camera_target[2] - summary.camera_pos[2]).powi(2);
    if cam_delta_sq.is_finite() && cam_delta_sq > 1e-4 {
        let aspect = viewport[0] as f32 / viewport[1].max(1) as f32;
        project_world_fx_with_camera(
            tick_state,
            summary.camera_pos,
            summary.camera_target,
            aspect,
            &mut hud,
        );
    }
    hud.suppress_2d_world_fx = true;
    hud
}

#[allow(dead_code)]
pub(super) fn build_cutscene_hud_telemetry(
    cutscene: &CutsceneTimelineState,
    pause_menu: Option<PauseMenuOverlay>,
) -> LiveHudTelemetry {
    LiveHudTelemetry {
        cutscene_letterbox: true,
        subtitle_text: cutscene.current_subtitle().map(str::to_string),
        pause_menu,
        ..LiveHudTelemetry::default()
    }
}

pub(super) fn build_cutscene_hud_telemetry_with_host(
    session: &MissionLoadSession,
    text_db: Option<&lhr_assets::TextDb>,
    _cutscene: &CutsceneTimelineState,
    pause_menu: Option<PauseMenuOverlay>,
) -> LiveHudTelemetry {
    let ch = &session.gameplay_tick_state().cutscene_host;
    let subtitle_text = ch
        .active_subtitle_id
        .and_then(|id| text_db.and_then(|db| db.lookup_hud_text(id)))
        .or_else(|| {
            lhr_engine::session_hud_overlay::resolve_staged_subtitle(
                session.game_state().subtitles(),
                text_db.map(|db| db as &dyn HudTextLookup),
            )
        });
    LiveHudTelemetry {
        cutscene_letterbox: true,
        cutscene_fade_alpha: if ch.overlay_fade_alpha.is_finite() {
            ch.overlay_fade_alpha.clamp(0.0, 1.0)
        } else {
            0.0
        },
        cutscene_fade_color: ch.overlay_fade_color,
        credits_screen: ch.credits_overlay(),
        subtitle_text,
        pause_menu,
        ..LiveHudTelemetry::default()
    }
}

pub(super) fn build_save_profile_from_session(
    mission_name: &str,
    summary: &TickSummary,
    session: &MissionLoadSession,
    slot: u8,
) -> GameSaveProfile {
    let tick_state = session.gameplay_tick_state();
    GameSaveProfile {
        version: SAVE_PROFILE_VERSION,
        slot,
        mission_name: mission_name.to_string(),
        player_pos: summary.player_pos,
        player_yaw: summary.player_yaw,
        player_health: tick_state.combat.player_health,
        car_health: tick_state.combat.car_health,
        cash_usd: tick_state.freeride_economy.cash_usd,
        fares_completed: tick_state.freeride_economy.fares_completed,
        completed_missions: Vec::new(),
        garage_cars: tick_state.salieri_garage.stored_cars.clone(),
        unlocked_weapons_mask: tick_state.weapons.unlocked_weapons_mask,
    }
}

/// Restore saved pose, combat, and economy progress from `profile` onto a live
/// [`MissionLoadSession`] and display the Czech load confirmation toast.
#[allow(dead_code)]
pub fn apply_saved_profile_to_session(
    session: &mut MissionLoadSession,
    profile: &GameSaveProfile,
) -> Result<(), String> {
    profile.validate_gameplay_restore()?;
    let active = &session.gameplay_tick_state().active_mission_name;
    if !active.is_empty() && !active.eq_ignore_ascii_case(&profile.mission_name) {
        return Err("text save does not match the running mission".into());
    }
    session.apply_saved_player_pose(profile.player_pos, profile.player_yaw);
    let max_hp = session
        .gameplay_tick_state()
        .combat
        .player_max_health
        .max(1);
    session.restore_player_lives(profile.player_health, max_hp);
    let state = session.gameplay_tick_state_mut();
    state.combat.car_health = if profile.car_health.is_finite() {
        profile.car_health.clamp(0.0, 100.0)
    } else {
        100.0
    };
    state.freeride_economy.cash_usd = profile.cash_usd;
    state.freeride_economy.fares_completed = profile.fares_completed;
    state.salieri_garage.stored_cars = profile.garage_cars.clone();
    state.salieri_garage.close();
    state.salieri_garage.selected_index = 0;
    state.yellow_pete_gunshop.close();
    state.yellow_pete_gunshop.selected_index = 0;
    if profile.unlocked_weapons_mask != 0 {
        state.weapons.unlocked_weapons_mask = profile.unlocked_weapons_mask;
    }
    state.combat.set_toast("Hra načtena (Slot 1)", 2500);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn capture_frame_with_hud(
    session: &mut MissionLoadSession,
    installation: &lhr_assets::Installation,
    menu: &script_menu::MenuController,
    text_db: Option<&lhr_assets::TextDb>,
    hud_assets: Option<&MafiaHudAssets>,
    options: &GameOptions,
    renderer: &mut Renderer,
    gpu_sync: &mut SceneGpuSync,
    viewport: [u32; 2],
    sequence: &mut SceneSnapshotSequence,
    summary: &mut TickSummary,
    mission_label: &str,
    camera_mode_label: &'static str,
    use_scene_camera: bool,
    boot_scene_camera: Option<&SceneCameraPose>,
    cutscene: &CutsceneTimelineState,
    carcyclopedia: Option<&CarcyclopediaHostState>,
    path: &Path,
) -> Result<(), String> {
    ensure_parent_dir(path)?;
    let mut snapshot = session
        .snapshot_loaded_resident_scene(
            viewport,
            sequence,
            options.draw_distance_multiplier,
            &mut |key| gpu_sync.is_resident(key),
        )
        .map_err(|error| format!("Resident scene snapshot failed: {error}"))?;
    if let Some(cc) = carcyclopedia {
        let (turntable_anchor_pc, showroom_camera_pc) = session.carcyclopedia_showroom_anchors();
        let orbit_pose = cc.compute_orbit_camera_pose(
            turntable_anchor_pc,
            showroom_camera_pc,
            boot_scene_camera,
        );
        apply_scene_camera_to_resident_snapshot(&orbit_pose, viewport, &mut snapshot);
        summary.camera_pos = orbit_pose.eye_pc;
        summary.camera_target = [
            orbit_pose.eye_pc[0] + orbit_pose.forward_pc[0] * 10.0,
            orbit_pose.eye_pc[1] + orbit_pose.forward_pc[1] * 10.0,
            orbit_pose.eye_pc[2] + orbit_pose.forward_pc[2] * 10.0,
        ];
    } else if use_scene_camera {
        resolve_scene_camera_for_resident_snapshot(
            boot_scene_camera,
            session,
            &mut snapshot,
            viewport,
            summary,
        );
    } else if session
        .gameplay_tick_state()
        .cutscene_host
        .active_camera_pose
        .is_some()
        || session
            .gameplay_tick_state()
            .cutscene_host
            .dialog_camera_pose
            .is_some()
    {
        resolve_scene_camera_for_resident_snapshot(None, session, &mut snapshot, viewport, summary);
    }
    let elapsed_ms = session.gameplay_tick_state().elapsed_ms;
    let preview_seconds = if elapsed_ms > 0 {
        elapsed_ms as f32 * 0.001
    } else {
        summary.tick_count as f32 * (FIXED_TICK_MS as f32 * 0.001)
    };
    apply_session_visual_environment_with_draw_distance(
        renderer,
        session,
        mission_label,
        summary.camera_pos,
        preview_seconds,
        options.draw_distance_multiplier,
    )
    .map_err(|error| format!("Visual environment setup failed: {error}"))?;
    if !options.sun_shadows {
        renderer.set_shadow_map(ShadowMapConfig::default());
    }
    let world_fx_summary = summary.to_world_fx_summary();
    session_world_fx::apply_session_world_fx_and_lights(
        renderer,
        session,
        &world_fx_summary,
        preview_seconds,
    )
    .map_err(|error| format!("World FX and dynamic lights setup failed: {error}"))?;
    gpu_sync.load_default_headlight_projector_texture(installation);
    let (session_projectors, projector_textures) =
        session_world_fx::build_session_projectors_for_summary(
            session,
            &world_fx_summary,
            summary.in_car,
            summary.car_gear,
            summary.brake_input,
            summary.handbrake,
            &snapshot.projectors,
            gpu_sync.default_headlight_projector_texture(),
        );
    gpu_sync.sync_projectors(renderer, &session_projectors, &projector_textures)?;
    let mesh_ids = gpu_sync.sync_resident(renderer, &mut snapshot)?;
    session
        .gameplay_tick_state_mut()
        .set_detected_water_plane_y(snapshot.detected_water_plane_y);
    let planar_cfg = if snapshot.detected_mirror_plane.is_some() {
        gpu_sync::resolve_planar_reflection_from_mirror_or_water(
            snapshot.detected_mirror_plane,
            snapshot.detected_water_plane_y,
            options.planar_reflections,
        )
    } else {
        resolve_planar_reflection_config(options, snapshot.detected_water_plane_y, mission_label)
    };
    renderer.set_planar_reflection(planar_cfg);
    let resident_frame = snapshot.into_resident_scene_frame(&mesh_ids)?;
    renderer
        .capture_resident_scene_frame(viewport[0], viewport[1], &resident_frame, path)
        .map_err(|error| {
            format!(
                "DX12 resident scene frame capture to {} failed: {error}",
                path.display()
            )
        })?;
    renderer.device.poll(wgpu::Maintain::Wait);
    if menu.is_open() {
        let telemetry = LiveHudTelemetry {
            pause_menu: Some(menu.overlay(session, text_db)?),
            ..LiveHudTelemetry::default()
        };
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)?;
    } else if let Some(cc) = carcyclopedia {
        let telemetry = LiveHudTelemetry {
            carcyclopedia: Some(cc.to_hud_card()),
            ..LiveHudTelemetry::default()
        };
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)
            .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))?;
    } else if cutscene.active {
        let telemetry = build_cutscene_hud_telemetry_with_host(session, text_db, cutscene, None);
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)
            .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))?;
    } else if !is_menu_or_cutscene_mission(mission_label) {
        let telemetry = build_live_hud_telemetry(
            session,
            text_db,
            summary,
            viewport,
            mission_label,
            camera_mode_label,
        );
        composite_hud_on_png_with_assets(path, &telemetry, hud_assets)
            .map_err(|error| format!("HUD compositing on {} failed: {error}", path.display()))?;
    }
    Ok(())
}

/// Boot a mission, execute scripted 16 ms gameplay ticks, capture DX12 GPU
/// screenshots with HUD compositing, and verify zero leaks on disposal.
pub fn run_scripted_gameplay_capture(
    config: ScriptedCaptureConfig,
) -> Result<ScriptedCaptureReport, String> {
    config.validate()?;
    let (mut session, boot_info, mut sequence) = boot_mission_session(
        &config.root,
        &config.mission,
        &config.model_directories,
        config.freeride_selection,
        config.viewport,
        HostMessagePumpMode::NoWindow,
    )?;

    let mut audio = playback::Playback::default();
    let body_result =
        execute_scripted_capture(&mut session, &config, &boot_info, &mut sequence, &mut audio);
    let teardown_result = teardown_live_resources(&mut session, &mut audio.bridge, &mut None);

    match (body_result, teardown_result) {
        (Ok(mut report), Ok(counts)) => {
            report.owned_counts_after_disposal = counts;
            report.zero_leaks = counts == MissionOwnedCounts::default();
            if !report.zero_leaks {
                return Err(format!(
                    "Scripted gameplay capture leaked session owners after disposal: {counts:?}"
                ));
            }
            println!(
                "Gameplay city summary: mission={} ticks={} traffic_cars={} (moved={}) pedestrians={} (animated={}) mission_humans_animated={} headlights_lit={} railways={} bridges={}",
                report.mission,
                report.ticks_executed,
                report.final_traffic_cars_active,
                report.final_traffic_cars_moved,
                report.final_pedestrians_moved,
                report.final_pedestrians_animated,
                report.final_mission_humans_animated,
                report.final_headlights_lit,
                report.final_railways_moved,
                report.final_bridges_updated,
            );
            println!(
                "Gameplay combat/economy summary: shots_fired={} hits_landed={} enemies_defeated={} hostile_visuals={} dropped_weapons={} cash_usd=${} fares_completed={} fines_paid={} game_over={}",
                report.shots_fired,
                report.hits_landed,
                report.enemies_defeated,
                report.hostile_visuals,
                report.dropped_weapons,
                report.cash_usd,
                report.fares_completed,
                report.fines_paid,
                report.game_over,
            );
            if report.final_mise01.active {
                println!(
                    "MISE01 script phase={:?} mission_complete={}",
                    report.final_mise01.phase,
                    report.final_mise01.is_complete(),
                );
            }
            Ok(report)
        }
        (Ok(_), Err(teardown_err)) => Err(format!(
            "Scripted gameplay capture completed, but session disposal failed: {teardown_err}"
        )),
        (Err(body_err), Ok(counts)) => {
            if counts != MissionOwnedCounts::default() {
                Err(format!(
                    "{body_err}; session disposal also leaked owners: {counts:?}"
                ))
            } else {
                Err(body_err)
            }
        }
        (Err(body_err), Err(teardown_err)) => Err(format!(
            "{body_err}; session disposal also failed: {teardown_err}"
        )),
    }
}

fn execute_scripted_capture(
    session: &mut MissionLoadSession,
    config: &ScriptedCaptureConfig,
    boot_info: &BootInfo,
    sequence: &mut SceneSnapshotSequence,
    audio: &mut playback::Playback,
) -> Result<ScriptedCaptureReport, String> {
    let instance = lhr_render::instance();
    let mut renderer = pollster::block_on(Renderer::new(
        &instance,
        None,
        &Scene { meshes: Vec::new() },
        wgpu::TextureFormat::Rgba8Unorm,
        config.linear_filtering,
    ))
    .map_err(|error| format!("Offscreen DX12 renderer initialization failed: {error}"))?;
    let mut gpu_sync = SceneGpuSync::default();
    let result = execute_scripted_capture_with_renderer(
        session,
        config,
        boot_info,
        sequence,
        audio,
        &mut renderer,
        &mut gpu_sync,
    );
    gpu_sync.clear_resident_pool(&mut renderer);
    result
}

fn execute_scripted_capture_with_renderer(
    session: &mut MissionLoadSession,
    config: &ScriptedCaptureConfig,
    boot_info: &BootInfo,
    sequence: &mut SceneSnapshotSequence,
    audio: &mut playback::Playback,
    renderer: &mut Renderer,
    gpu_sync: &mut SceneGpuSync,
) -> Result<ScriptedCaptureReport, String> {
    let installation = session.installation_arc();
    let text_db = load_localized_text_db(&installation);
    let hud_assets = Some(MafiaHudAssets::load(&installation));

    let mission_label = config.mission.to_ascii_uppercase();
    let camera_mode_label = CAMERA_MODE_LABELS[0];
    let use_scene_camera = is_menu_or_cutscene_mission(&config.mission);
    let _has_player_actor = boot_info.has_player_actor;
    // The scene detector owns the recording name, its differences and its
    // start time. The scene classification only selects the host tick/HUD.
    let cutscene = CutsceneTimelineState::for_scene(&config.mission);
    let mut carcyclopedia = (is_carcyclopedia_mission(&config.mission)
        || config.script == ScriptedAction::CarcyclopediaShowcase)
        .then(|| {
            CarcyclopediaHostState::load_for_installation(Some(&installation), text_db.as_ref())
        });
    if let Some(cc) = carcyclopedia.as_ref() {
        if let Some(card) = cc.selected_card() {
            session.sync_carcyclopedia_car_model(&card.model_id, 0, cc.turntable_yaw);
        }
    }
    if config.script == ScriptedAction::ChampionshipShowcase {
        session.enable_racing_championship()?;
        session.championship_confirm_or_advance()?;
    }
    let mut taxi_driver = None;
    let race_driver = matches!(
        config.script,
        ScriptedAction::AutodromRace | ScriptedAction::ChampionshipShowcase
    )
    .then(|| race_capture::CaptureDriver::from_grid(session))
    .transpose()?;
    audio.attach(session, &installation, &config.mission);
    let options = GameOptions::load_from_dir(&save_profile::default_save_dir());
    audio
        .bridge
        .set_volume_levels(options.music_volume, options.sfx_volume);
    session
        .gameplay_tick_state_mut()
        .audio_bridge
        .set_volume_levels(options.music_volume, options.sfx_volume);
    let mut capture = config.audio_out_path.as_ref().map(|_| Vec::new());
    let mut menu = script_menu::MenuController::default();
    menu.refresh(session);
    let mut total_streamed_blocks = boot_info.initial_streamed_blocks;
    let mut total_streamed_models = boot_info.initial_streamed_models;
    let mut player_anim_ticked_frames: u64 = 0;
    let mut max_explosions_observed: usize = 0;
    let mut captured_paths = Vec::new();
    let mut summary = TickSummary {
        player_pos: boot_info.initial_player_pos,
        in_car: session.gameplay_tick_state().in_car.is_some()
            || config.mission.eq_ignore_ascii_case(FREERIDE_MISSION),
        ..TickSummary::default()
    };

    for tick_idx in 0..config.ticks {
        if playback_stopped(session, &menu) {
            break;
        }
        let completed_tick = tick_idx + 1;
        if let Some(cc) = carcyclopedia.as_mut() {
            cc.tick(FIXED_TICK_MS);
            if config.script == ScriptedAction::CarcyclopediaShowcase {
                if completed_tick.is_multiple_of(25) {
                    cc.next_car();
                }
                if completed_tick == 40 {
                    cc.adjust_zoom(-0.18);
                }
            }
            if let Some(card) = cc.selected_card() {
                session.sync_carcyclopedia_car_model(&card.model_id, 0, cc.turntable_yaw);
            }
            summary.tick_count = u64::from(completed_tick);
        } else if use_scene_camera {
            if cutscene.active || session.gameplay_tick_state().cutscene_host.is_playing() {
                summary.mission_humans_animated = session
                    .tick_cutscene_scene_frame(FIXED_TICK_MS)
                    .map_err(|error| {
                        format!(
                            "tick_cutscene_scene_frame failed at tick {completed_tick}: {error}"
                        )
                    })?;
                session.play_pending_speech(&mut audio.bridge);
            }
            summary.tick_count = u64::from(completed_tick);
        } else {
            let mut input = if config.script == ScriptedAction::Mise01Playthrough {
                let state = session.gameplay_tick_state();
                if !state.mise01.active {
                    return Err("mise01-playthrough requires MISE01".into());
                }
                if state.cutscene_host.is_playing() {
                    session.skip_active_cutscene();
                    GameplayInputState::default()
                } else if state.in_car.is_some() && session.pending_mission_change().is_none() {
                    let driver = match &mut taxi_driver {
                        Some(existing) => existing,
                        None => taxi_driver.insert(first_mission_capture::Driver::new(session)?),
                    };
                    driver.input(session, summary.player_pos)
                } else {
                    GameplayInputState::default()
                }
            } else if let Some(driver) = &race_driver {
                if tick_idx == 0 {
                    GameplayInputState::default()
                } else {
                    driver.input(session, summary.player_pos)
                }
            } else {
                config.script.input_for_tick(tick_idx, summary.in_car)
            };
            if config.script == ScriptedAction::CityShowcase
                && input.toggle_headlights
                && session.headlights_active()
            {
                // Keep headlights ON during city-showcase even in night missions.
                input.toggle_headlights = false;
            }
            let report = session
                .tick_gameplay(FIXED_TICK_MS, &input)
                .map_err(|error| {
                    format!("tick_gameplay failed at tick {completed_tick}: {error}")
                })?;
            total_streamed_blocks += report.streamed_blocks_activated;
            total_streamed_models += report.streamed_models_spawned;
            if report.player_anim_ticked {
                player_anim_ticked_frames += 1;
            }
            max_explosions_observed = max_explosions_observed.max(
                session
                    .gameplay_tick_state()
                    .grenade_explosions
                    .explosions
                    .len(),
            );
            audio.on_gameplay_tick(session, &summary, &report, &installation, &config.mission)?;
            summary = TickSummary::from_report(&report);
        }

        menu.refresh(session);
        if !playback_stopped(session, &menu) {
            let block = audio.mix_tick(session, FIXED_TICK_MS, &mut None)?;
            if let Some(pcm) = &mut capture {
                pcm.extend_from_slice(block);
            }
        }
        // A headless game frame has one virtual presentation. An explicit
        // diagnostic capture can inspect even a frame hidden in the window.
        if carcyclopedia.is_none() && !playback_stopped(session, &menu) {
            session.present_mission_frame()?;
        }
        for (target_tick, extra_path) in &config.extra_captures {
            if *target_tick == completed_tick {
                capture_frame_with_hud(
                    session,
                    &installation,
                    &menu,
                    text_db.as_ref(),
                    hud_assets.as_ref(),
                    &options,
                    renderer,
                    gpu_sync,
                    config.viewport,
                    sequence,
                    &mut summary,
                    &mission_label,
                    camera_mode_label,
                    use_scene_camera,
                    boot_info.scene_camera.as_ref(),
                    &cutscene,
                    carcyclopedia.as_ref(),
                    extra_path,
                )?;
                captured_paths.push(extra_path.clone());
            }
        }
    }

    capture_frame_with_hud(
        session,
        &installation,
        &menu,
        text_db.as_ref(),
        hud_assets.as_ref(),
        &options,
        renderer,
        gpu_sync,
        config.viewport,
        sequence,
        &mut summary,
        &mission_label,
        camera_mode_label,
        use_scene_camera,
        boot_info.scene_camera.as_ref(),
        &cutscene,
        carcyclopedia.as_ref(),
        &config.output_path,
    )?;
    captured_paths.push(config.output_path.clone());

    if let (Some(path), Some(pcm)) = (&config.audio_out_path, capture) {
        ensure_parent_dir(path)?;
        mafia_music::write_stereo_wav_i16(path, &pcm, INTERACTIVE_AUDIO_SAMPLE_RATE)?;
        println!(
            "Saved gameplay audio to {} ({} stereo frames)",
            path.display(),
            pcm.len() / 2
        );
    }

    let tick_state = session.gameplay_tick_state();
    if let Some((gates, meters, rivals, driven)) = tick_state.race_course_stats() {
        println!("Race course: gates={gates} length_m={meters:.1} rivals={rivals} progress_m={driven:.1}");
    }
    if tick_state.autodrom_race.active {
        println!(
            "Autodrom race summary: lap={}/{} position={}/{} checkpoints_passed={} finished={}",
            tick_state.autodrom_race.current_lap,
            tick_state.race_total_laps(),
            tick_state.autodrom_race.position,
            tick_state.race_competitor_count(),
            tick_state.autodrom_race.checkpoints_passed,
            tick_state.autodrom_race.finished,
        );
    }
    if tick_state.championship.active {
        let ch = &tick_state.championship;
        println!(
            "Racing championship summary: round={}/{} phase={:?} lap={}/{} position={}/4 car={} difficulty={}",
            ch.round_index + 1,
            lhr_engine::racing_championship::CHAMPIONSHIP_ROUND_COUNT,
            ch.phase,
            ch.current_lap,
            ch.current_round_spec().laps,
            ch.live_position,
            ch.car_class.czech_name(),
            ch.difficulty.czech_name(),
        );
    }
    if tick_state.police_tier() > 0 || tick_state.is_busted() {
        println!(
            "Police pursuit summary: tier={} arrest_progress={:.2} busted={} roadblock={:?} prompt={:?} pursuers={} officers={} dismounted={} siren={}",
            tick_state.police_tier(),
            tick_state.police_arrest_progress(),
            tick_state.is_busted(),
            tick_state.police_roadblock_pos(),
            tick_state.police_prompt(),
            tick_state.police_pursuers().count(),
            tick_state.police_officer_count(),
            tick_state.patrol_officer_count(),
            tick_state.police_siren_active(),
        );
    }
    if lhr_engine::campaign_missions::script_owns_chapter(&tick_state.active_mission_name) {
        let vm = &tick_state.mission_scripts;
        println!(
            "Campaign VM ticks={} isolated={} compass={:?} end={:?} change={:?}",
            vm.tick_count,
            vm.frontiers.len(),
            tick_state.script_waypoint,
            vm.mission_end_status,
            session
                .pending_mission_change()
                .map(|request| request.target()),
        );
    }
    if tick_state.mise14_parnik.active {
        println!(
            "MISE14 Parnik summary: phase={:?} distance_to_target_m={:.1}",
            tick_state.mise14_parnik.phase, tick_state.mise14_parnik.distance_to_target_m,
        );
    }
    if tick_state.campaign_chapter.active {
        let ch = &tick_state.campaign_chapter;
        let title = ch
            .descriptor()
            .map_or(config.mission.as_str(), |d| d.czech_title);
        println!(
            "Campaign chapter summary: title='{}' phase={:?} enemies_alive={}/{} medkit_used={} distance_to_target_m={:.1} next_scene={:?}",
            title,
            ch.phase,
            ch.alive_enemy_count(),
            ch.enemy_count,
            ch.medkit_used,
            ch.distance_to_target_m,
            session.next_campaign_transition_target(),
        );
    }
    let hostile_shots: u32 = tick_state
        .hostile_ai
        .shooters()
        .iter()
        .map(|s| s.shots_fired)
        .sum();
    if !tick_state.grenade_explosions.projectiles.is_empty()
        || !tick_state.grenade_explosions.fire_zones.is_empty()
        || !tick_state.grenade_explosions.explosions.is_empty()
        || max_explosions_observed > 0
        || hostile_shots > 0
    {
        println!(
            "Explosions & hostile AI summary: projectiles={} fire_zones={} explosions={} max_explosions={} hostile_shooters={} hostile_shots={}",
            tick_state.grenade_explosions.projectiles.len(),
            tick_state.grenade_explosions.fire_zones.len(),
            tick_state.grenade_explosions.explosions.len(),
            max_explosions_observed,
            tick_state.hostile_ai.active_count(),
            hostile_shots,
        );
    }
    Ok(ScriptedCaptureReport {
        mission: config.mission.clone(),
        script: config.script,
        ticks_executed: summary.tick_count,
        initial_streamed_blocks: boot_info.initial_streamed_blocks,
        initial_streamed_models: boot_info.initial_streamed_models,
        total_streamed_blocks_activated: total_streamed_blocks,
        total_streamed_models_spawned: total_streamed_models,
        player_anim_ticked_frames,
        final_player_pos: summary.player_pos,
        final_player_yaw: summary.player_yaw,
        final_in_car: summary.in_car,
        final_car_speed_kmh: summary.car_speed_kmh,
        final_car_gear: summary.car_gear,
        final_camera_pos: summary.camera_pos,
        final_camera_target: summary.camera_target,
        final_traffic_cars_active: summary.traffic_cars_active,
        final_traffic_cars_moved: summary.traffic_cars_moved,
        final_pedestrians_moved: summary.pedestrians_moved,
        final_pedestrians_animated: summary.pedestrians_animated,
        final_mission_humans_animated: summary.mission_humans_animated,
        final_headlights_lit: summary.headlights_lit,
        final_railways_moved: summary.railways_moved,
        final_bridges_updated: summary.bridges_updated,
        final_mise01: tick_state.mise01.clone(),
        shots_fired: tick_state.combat.shots_fired,
        hits_landed: tick_state.combat.hits_landed,
        enemies_defeated: tick_state.combat.enemies_defeated,
        hostile_visuals: tick_state.active_hostile_visual_count(),
        dropped_weapons: tick_state.dropped_weapon_count(),
        cash_usd: tick_state.freeride_economy.cash_usd,
        fares_completed: tick_state.freeride_economy.fares_completed,
        fines_paid: tick_state.freeride_economy.fines_paid,
        game_over: tick_state.combat.game_over,
        captured_paths,
        owned_counts_after_disposal: MissionOwnedCounts::default(),
        zero_leaks: false,
    })
}
