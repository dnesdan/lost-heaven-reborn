//! Bind the installed course and its racers to mission actors.
//!
//! Mission races use the script settings and installed car and driver tables.
//! Standalone Fairplay and the championship share the original four-car field.
#![forbid(unsafe_code)]

#[path = "race/field.rs"]
mod field;
#[cfg(test)]
#[path = "race/tests.rs"]
mod tests;

use super::vehicle_spawn::BoundActor;
use super::*;
use crate::mission_content_loading::SetupActorKind;
use crate::mission_load_session::collision_response::{
    racing_car_contact, MovingCar, VehicleContact,
};
use crate::race_course::{
    GridPose, RaceCourse, RaceRival, RaceRun, RaceTraffic, ScriptRaceSettings, MAX_RIVALS,
};
use crate::racing_championship::{ChampionshipCarClass as Class, ChampionshipPhase};
use crate::session_vehicle_audio_bridge::CarWheelFrames;
use field::{Field, Opponent};
use glam::{Vec2, Vec3, Vec3Swizzles};
use lhr_decomp_parity::game_ui_championship::{
    format_c_uints, GmDesignStruct, GmFactoryContext, GmProgressBarFactory,
    GmStaticTextNumFactory, GmStaticTextTimeFactory, ScreenScale, TextDatabase as UiTextDatabase,
    COMPF_ENABLED, COMPF_VISIBLE, TYPE_PROGRESS_BAR, TYPE_STATIC_TEXT_NUM, TYPE_STATIC_TEXT_TIME,
};
use lhr_decomp_parity::vc6_racecam_carc_parity::{
    cmp_i32_to_ordering, compare_champ_point, compare_pos, compare_qtime,
    ChampResult as ParityChampResult, MemoryChunk, RaceCamActor, RaceCamInitHost, RaceCamera,
    RaceOpponent as ParityRaceOpponent,
};
use lhr_decomp_parity::vc6_racing_menu_parity::{
    BestTime as MenuBestTime, ChampCircuit as MenuChampCircuit, ChampResult as MenuChampResult,
    Championship as MenuChampionship, Circuit as MenuCircuit, GmChampionshipResults,
    GmSingleRaceResults, Opponent as MenuOpponent, OpponentRef, RacingMenuEnv,
    CHAMPRESULTS_BEST_LAP, CHAMPRESULTS_PLACE, CHAMPRESULTS_STANDING_POINTS,
    CHAMPRESULTS_TOTAL_TIME, ER_LOCK_OPEN, ER_LOCK_PASSED, RACE_MODE_RACE, RACE_TYPE_CHAMPIONSHIP,
    RACE_TYPE_SINGLE, SINGLERACERESULTS_BEST_LAP, SINGLERACERESULTS_FINISHED,
    SINGLERACERESULTS_RACE_TIME, TEXT_ORDINALS, TEXT_PLACES, TEXT_YOU_ARE,
    TEXT_YOU_DID_NOT_FINISH, TEXT_YOU_FINISHED,
};
use std::cmp::Ordering;

struct SessionRaceCamInitHost<'a> {
    arena: &'a mut ModelArena,
    next_actor_num: i32,
}

impl RaceCamInitHost for SessionRaceCamInitHost<'_> {
    fn frame_actor(&self, frame: u32) -> Option<u32> {
        let fk = FrameKey(frame);
        let record = crate::actor_world::get_frame_actor(self.arena, fk).ok()??;
        self.arena
            .actor_data_record(record)
            .ok()?
            .map(ActorReferenceId::identity)
    }

    fn clear_frame_user_data(&mut self, _frame: u32) {}

    fn next_actor_number(&mut self) -> i32 {
        self.next_actor_num = self.next_actor_num.saturating_add(1);
        self.next_actor_num
    }

    fn find_child_frame(&self, parent: u32, name: &str, _enum_flags: u32) -> Option<u32> {
        let mut stack = Vec::new();
        if let Ok(links) = self.arena.links(FrameKey(parent)) {
            if let Some(child) = links.child {
                stack.push(child);
            }
        }
        let mut visited = 0usize;
        while let Some(fk) = stack.pop() {
            if visited >= MAX_LOOKUP_VISITS {
                break;
            }
            visited += 1;
            if let Ok(raw) = self.arena.frame_name_or_empty(fk) {
                let trimmed = trim_nul_bytes(raw);
                if std::str::from_utf8(trimmed)
                    .is_ok_and(|s| s.trim().eq_ignore_ascii_case(name))
                {
                    return Some(fk.0);
                }
            }
            if let Ok(links) = self.arena.links(fk) {
                if let Some(next) = links.next {
                    stack.push(next);
                }
                if let Some(child) = links.child {
                    stack.push(child);
                }
            }
        }
        None
    }

    fn set_frame_on(&mut self, frame: u32, on: bool) {
        let fk = FrameKey(frame);
        if self.arena.frame(fk).is_ok() {
            let _ = self.arena.set_frame_on(fk, u32::from(on));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct LiveRaceHudWidgets {
    lap_clock_text: String,
    best_lap_text: String,
    rank_text: String,
    progress_value: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LiveRaceResultsSummary {
    menu_name: &'static str,
    headline: String,
    best_lap_ms: u32,
    total_time_ms: u32,
    standing_points: u32,
}

fn race_points_from_parity(place: u32, dead: bool) -> u32 {
    MenuOpponent {
        id: place as i32,
        dead,
        ..MenuOpponent::default()
    }
    .get_race_points()
}

fn build_parity_opponent(
    id: i32,
    dead: bool,
    meters: f32,
    laps_done: u32,
    best_ms: Option<u32>,
    course_len: f32,
    gate_count: usize,
) -> ParityRaceOpponent {
    let safe_len = if course_len.is_finite() && course_len > 1.0 {
        course_len
    } else {
        1.0
    };
    let safe_meters = if meters.is_finite() { meters } else { 0.0 };
    let starting = safe_meters < 0.0;
    let gates = gate_count.max(1);
    let wrapped = safe_meters.rem_euclid(safe_len);
    let gate_span = safe_len / gates as f32;
    let raw_gate = (wrapped / gate_span).floor().max(0.0) as usize;
    // Native Mafia 1 gate progression (`C_racing`): non-starting racers advance
    // `1 -> 2 -> ... -> (gates - 1) -> 0` before incrementing `lap`, so gate `0`
    // represents the final sector approaching the finish line.
    let gate_number = if starting {
        (raw_gate % gates) as u32
    } else {
        ((raw_gate + 1) % gates) as u32
    };
    let gate_progress = ((wrapped - raw_gate as f32 * gate_span) / gate_span).clamp(0.0, 0.9999);
    ParityRaceOpponent {
        dead,
        qtime: best_ms.map_or(-1, |t| t.min(i32::MAX as u32) as i32),
        id,
        lap: laps_done,
        starting,
        gate_number,
        gate_progress,
    }
}

fn compare_race_opponents_total(
    a_idx: usize,
    a: &ParityRaceOpponent,
    b_idx: usize,
    b: &ParityRaceOpponent,
) -> Ordering {
    if a_idx == b_idx {
        return Ordering::Equal;
    }
    let ab = compare_pos(Some(a), Some(b));
    let ba = compare_pos(Some(b), Some(a));
    if (ab < 0 && ba > 0) || (ab > 0 && ba < 0) {
        cmp_i32_to_ordering(ab)
    } else {
        a_idx.cmp(&b_idx)
    }
}

fn rank_race_opponents_by_pos(
    entries: &[(usize, Option<u32>, ParityRaceOpponent)],
) -> Vec<usize> {
    let mut ranked: Vec<(usize, Option<u32>, ParityRaceOpponent)> = entries.to_vec();
    ranked.sort_by(|a, b| match (a.1, b.1) {
        (Some(ta), Some(tb)) => ta.cmp(&tb).then_with(|| a.0.cmp(&b.0)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => compare_race_opponents_total(a.0, &a.2, b.0, &b.2),
    });
    ranked.into_iter().map(|(idx, _, _)| idx).collect()
}

fn rank_race_opponents_by_qtime(entries: &[(usize, ParityRaceOpponent)]) -> Vec<usize> {
    let mut ranked: Vec<(usize, ParityRaceOpponent)> = entries.to_vec();
    ranked.sort_by(|a, b| {
        if a.0 == b.0 {
            return Ordering::Equal;
        }
        let ab = compare_qtime(Some(&a.1), Some(&b.1));
        let ba = compare_qtime(Some(&b.1), Some(&a.1));
        if (ab < 0 && ba > 0) || (ab > 0 && ba < 0) {
            cmp_i32_to_ordering(ab)
        } else {
            a.0.cmp(&b.0)
        }
    });
    ranked.into_iter().map(|(idx, _)| idx).collect()
}

fn rank_championship_standings_parity(
    entries: &[(ParityChampResult, ParityRaceOpponent)],
) -> Vec<usize> {
    let mut ranked: Vec<(ParityChampResult, ParityRaceOpponent)> = entries.to_vec();
    ranked.sort_by(|a, b| {
        if a.0.opponent_index == b.0.opponent_index {
            return Ordering::Equal;
        }
        let pts_cmp = cmp_i32_to_ordering(compare_champ_point(Some(&a.0), Some(&b.0)));
        if pts_cmp != Ordering::Equal {
            return pts_cmp;
        }
        let qt_ab = compare_qtime(Some(&a.1), Some(&b.1));
        let qt_ba = compare_qtime(Some(&b.1), Some(&a.1));
        if (qt_ab < 0 && qt_ba > 0) || (qt_ab > 0 && qt_ba < 0) {
            cmp_i32_to_ordering(qt_ab)
        } else {
            a.0.opponent_index.cmp(&b.0.opponent_index)
        }
    });
    ranked.into_iter().map(|(res, _)| res.opponent_index).collect()
}

fn format_live_race_hud_widgets(
    lap_ms: u32,
    best_ms: Option<u32>,
    position: u32,
    progress_ratio: f32,
) -> LiveRaceHudWidgets {
    let text_db = UiTextDatabase::new();
    let ctx = GmFactoryContext::new(ScreenScale::default(), &text_db);
    let base_flags = COMPF_VISIBLE | COMPF_ENABLED;

    let time_design = GmDesignStruct {
        id: 1,
        comp_type: TYPE_STATIC_TEXT_TIME,
        x: 0.0,
        y: 0.0,
        sx: 120.0,
        sy: 24.0,
        text_id: 0,
        flags: base_flags,
    };
    let mut lap_clock = GmStaticTextTimeFactory::make(&time_design, None, ctx);
    lap_clock.set_dword(lap_ms);

    let mut best_clock = GmStaticTextTimeFactory::make(&time_design, None, ctx);
    if let Some(best) = best_ms {
        best_clock.set_dword(best);
    } else {
        best_clock.buffer = format_c_uints("%d:%02d:%03d", &[0, 0, 0], 32);
    }

    let num_design = GmDesignStruct {
        id: 2,
        comp_type: TYPE_STATIC_TEXT_NUM,
        x: 0.0,
        y: 28.0,
        sx: 60.0,
        sy: 24.0,
        text_id: 0,
        flags: base_flags,
    };
    let mut rank_num = GmStaticTextNumFactory::make(&num_design, None, ctx);
    rank_num.set_dword(position);

    let bar_design = GmDesignStruct {
        id: 3,
        comp_type: TYPE_PROGRESS_BAR,
        x: 0.0,
        y: 56.0,
        sx: 200.0,
        sy: 12.0,
        text_id: 0,
        flags: base_flags,
    };
    let mut progress_bar = GmProgressBarFactory::make(&bar_design, None, ctx);
    let clamped = if progress_ratio.is_finite() {
        progress_ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    progress_bar.set_float(clamped);

    LiveRaceHudWidgets {
        lap_clock_text: lap_clock.buffer,
        best_lap_text: best_clock.buffer,
        rank_text: rank_num.buffer,
        progress_value: progress_bar.value,
    }
}

fn build_live_race_results_summary(
    championship_active: bool,
    mission_race: bool,
    player_place: u32,
    player_dead: bool,
    best_lap_ms: u32,
    total_time_ms: u32,
    champ_points_order: &[(usize, u32, String)],
) -> LiveRaceResultsSummary {
    let mut env = RacingMenuEnv::default();
    env.text_db.insert(TEXT_YOU_FINISHED, "You finished ");
    env.text_db.insert(TEXT_ORDINALS, "1st;2nd;3rd;4th;5th;6th");
    env.text_db
        .insert(TEXT_YOU_DID_NOT_FINISH, "You did not finish");
    env.text_db.insert(TEXT_YOU_ARE, "You are ");
    env.text_db.insert(TEXT_PLACES, "1st!;2nd!;3rd!;4th ");
    env.car_db.add_car("Brubaker 4WD", Default::default());
    env.car_db.add_car("Carrozella C-Otto 4WD", Default::default());

    let best_times = if best_lap_ms > 0 {
        vec![MenuBestTime {
            record_id: 1,
            name: "Tommy Angelo".to_owned(),
            time: best_lap_ms,
            name_index: 1,
        }]
    } else {
        Vec::new()
    };
    env.racing.mission_race = mission_race;
    env.racing.race_mode = RACE_MODE_RACE;
    env.racing.race_type = if championship_active {
        RACE_TYPE_CHAMPIONSHIP
    } else {
        RACE_TYPE_SINGLE
    };
    env.racing.circuits.push(MenuCircuit {
        name: "Autodrom".to_owned(),
        lock_state: ER_LOCK_OPEN,
        best_times: best_times.clone(),
        racer_count: champ_points_order.len().max(1) as u32,
    });
    env.racing.current_circuit_index = Some(0);
    env.racing.human_opponent = MenuOpponent {
        name: "Tommy Angelo".to_owned(),
        car_id: 1,
        id: player_place as i32,
        qtime: best_lap_ms as i32,
        best_lap_time: best_lap_ms,
        race_time: total_time_ms as i32,
        best_lap_record_id: (best_lap_ms > 0).then_some(1),
        best_race_record_id: (best_lap_ms > 0).then_some(1),
        finished: !player_dead,
        dead: player_dead,
    };
    env.racing.race_opponents.push(OpponentRef::Human);

    let mut champ_results = Vec::new();
    for &(comp_idx, points, ref name) in champ_points_order {
        if comp_idx == 0 {
            champ_results.push(MenuChampResult {
                opponent: OpponentRef::Human,
                points,
            });
        } else {
            let ai_idx = env.racing.champ_opponents.len();
            env.racing.champ_opponents.push(MenuOpponent {
                name: name.clone(),
                car_id: 0,
                id: (ai_idx + 2) as i32,
                finished: true,
                ..MenuOpponent::default()
            });
            env.racing.race_opponents.push(OpponentRef::Ai(ai_idx));
            champ_results.push(MenuChampResult {
                opponent: OpponentRef::Ai(ai_idx),
                points,
            });
        }
    }

    if championship_active {
        let champ = MenuChampionship {
            lock_state: ER_LOCK_PASSED,
            opponent_count: env.racing.champ_opponents.len() as u32,
            circuits: vec![MenuChampCircuit {
                circuit_index: Some(0),
                lock_state: ER_LOCK_OPEN,
                best_times,
            }],
            results: champ_results,
        };
        let standing_points = champ.get_results(OpponentRef::Human);
        let _champ_pos = champ.get_championship_pos(OpponentRef::Human);
        env.racing.champs.push(champ);
        env.racing.current_champ_index = Some(0);
        env.racing.current_champ_circuit_index = Some(0);

        let mut menu = GmChampionshipResults::new();
        let menu_name = menu.on_before_create();
        let _ = menu.on_create(&env);
        let headline = menu
            .menu
            .component(CHAMPRESULTS_PLACE)
            .map(|c| c.text.clone())
            .unwrap_or_default();
        let recorded_best = menu.menu.get_dword(CHAMPRESULTS_BEST_LAP);
        let recorded_total = menu.menu.get_dword(CHAMPRESULTS_TOTAL_TIME);
        let _row0_pts = menu.menu.get_dword(CHAMPRESULTS_STANDING_POINTS);
        LiveRaceResultsSummary {
            menu_name,
            headline,
            best_lap_ms: recorded_best,
            total_time_ms: recorded_total,
            standing_points,
        }
    } else {
        let standing_points = env.racing.human_opponent.get_race_points();
        let mut menu = GmSingleRaceResults::new();
        let menu_name = menu.on_before_create();
        let _ = menu.on_create(&env);
        let headline = menu
            .menu
            .component(SINGLERACERESULTS_FINISHED)
            .map(|c| c.text.clone())
            .unwrap_or_default();
        LiveRaceResultsSummary {
            menu_name,
            headline,
            best_lap_ms: menu.menu.get_dword(SINGLERACERESULTS_BEST_LAP),
            total_time_ms: menu.menu.get_dword(SINGLERACERESULTS_RACE_TIME),
            standing_points,
        }
    }
}

const CLASSES: [Class; 4] = [
    Class::Brubaker4wd,
    Class::CarrozellaCOtto4wd,
    Class::TrautenbergRacer4wd,
    Class::Caesar8cMostro,
];

#[derive(Clone, Debug, PartialEq)]
struct Racer {
    actor: BoundActor,
    wheels: CarWheelFrames,
    seat: [f32; 3],
    radius: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct RaceGrid {
    course: RaceCourse,
    starts: Vec<GridPose>,
    cars: Vec<Racer>,
    driver: BoundActor,
    opponents: Vec<Opponent>,
    rival_dynamics: Vec<RaceRival>,
    player_slot: usize,
    first_car: usize,
    script: Option<ScriptRaceSettings>,
    pub(super) run: RaceRun,
    pub(super) reset: bool,
}

impl RaceGrid {
    fn car_at(&self, slot: usize) -> &Racer {
        &self.cars[(self.first_car + slot) % self.cars.len()]
    }

    fn player(&self) -> &Racer {
        self.car_at(self.player_slot)
    }

    fn rival_slot(&self, i: usize) -> usize {
        i + usize::from(i >= self.player_slot)
    }

    fn rival_car(&self, i: usize) -> &Racer {
        self.car_at(self.rival_slot(i))
    }

    fn rival_pose(&self, i: usize) -> GridPose {
        if self.run.elapsed_ms == 0 {
            self.start_pose(self.rival_slot(i), self.run.sign < 0.0)
        } else {
            let base = self.run.rival_pose(&self.course, i);
            self.rival_dynamics
                .get(i)
                .map_or(base, |dyn_state| dyn_state.apply_to_pose(base, 3.5))
        }
    }

    fn start_pose(&self, slot: usize, reverse: bool) -> GridPose {
        if reverse {
            let pose = self.starts[self.starts.len() - 1 - slot];
            GridPose {
                dir: -pose.dir,
                ..pose
            }
        } else {
            self.starts[slot]
        }
    }
}

impl GameplaySessionState {
    // The ticking code temporarily owns the grid while advancing the field.
    fn race_lap_limit(&self, script: Option<ScriptRaceSettings>) -> u32 {
        if let Some(script) = script {
            script.laps
        } else if self.championship.active {
            self.championship.current_round_spec().laps
        } else {
            crate::campaign_missions::AUTODROM_TOTAL_LAPS
        }
    }

    pub fn race_total_laps(&self) -> u32 {
        self.race_lap_limit(self.race_grid.as_ref().and_then(|grid| grid.script))
    }

    pub fn race_competitor_count(&self) -> u32 {
        self.race_grid
            .as_ref()
            .map_or(CLASSES.len(), |grid| grid.cars.len()) as u32
    }

    pub(crate) fn script_race_clock(&self) -> Option<(u32, Option<u32>)> {
        let grid = self.race_grid.as_ref()?;
        grid.script.map(|_| (grid.run.lap_ms, grid.run.best_ms))
    }

    pub(crate) fn race_rival_positions(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        let legacy = self.autodrom_race.rival_positions_xz();
        (0..self.race_competitor_count() as usize - 1).map(move |i| {
            self.race_grid
                .as_ref()
                .map_or_else(|| legacy[i], |grid| grid.rival_pose(i).pos.xz().to_array())
        })
    }

    pub fn race_route(&self) -> Option<Vec<[f32; 2]>> {
        self.race_grid.as_ref().map(|grid| grid.course.route())
    }

    /// Course telemetry for the capture harness. A missing course cannot be
    /// mistaken for a successful race on the synthetic test track.
    pub fn race_course_stats(&self) -> Option<(usize, f32, usize, f32)> {
        self.race_grid.as_ref().map(|grid| {
            (
                grid.course.gate_count(),
                grid.course.length_m(),
                grid.opponents.iter().filter(|o| o.frame.is_some()).count(),
                grid.run.meters,
            )
        })
    }

    pub(crate) fn race_opponents(
        &self,
    ) -> impl Iterator<Item = super::super::collision_response::MovingCar> + Clone + '_ {
        self.race_grid.iter().flat_map(|grid| {
            (0..grid.opponents.len()).map(move |i| {
                let pose = grid.rival_pose(i);
                let actor = grid.rival_car(i).actor;
                super::super::collision_response::MovingCar {
                    frame: actor.frame,
                    car_actor: Some(actor.id),
                    pos: pose.pos.to_array(),
                    dir: pose.dir.to_array(),
                    speed_mps: grid.run.rivals[i].speed,
                }
            })
        })
    }

    pub(super) fn saved_race(&self) -> Option<crate::binary_savegame::SavedRace> {
        let grid = self.race_grid.as_ref()?;
        let champ = self.championship.active.then_some(&self.championship);
        Some(crate::binary_savegame::SavedRace {
            script: grid.script,
            gates: grid.course.gate_count(),
            class: champ.map(|c| c.car_class).unwrap_or_default(),
            difficulty: champ.map(|c| c.difficulty).unwrap_or_default(),
            phase: champ.map_or(ChampionshipPhase::Racing, |c| c.phase),
            run: grid.run.clone(),
            best: std::array::from_fn(|i| champ.and_then(|c| c.competitors[i].best_lap_ms)),
            places: std::array::from_fn(|i| champ.map_or(0, |c| c.competitors[i].last_round_place)),
        })
    }

    pub(super) fn championship_results_open(&self) -> bool {
        self.championship.active
            && matches!(
                self.championship.phase,
                ChampionshipPhase::RoundStandings | ChampionshipPhase::PodiumFinish
            )
    }

    pub fn championship_modal_open(&self) -> bool {
        self.championship.active && self.championship.phase != ChampionshipPhase::Racing
    }

    /// The player may leave a burning racer, but cannot take over a rival.
    pub(super) fn race_allows_car(&self, actor: ActorReferenceId) -> bool {
        self.race_grid
            .as_ref()
            .is_none_or(|g| g.player().actor.id == actor)
    }

    pub(super) fn driver_seat(&self, actor: ActorReferenceId) -> [f32; 3] {
        self.race_grid
            .as_ref()
            .map(RaceGrid::player)
            .filter(|player| player.actor.id == actor)
            .map_or(DRIVER_SEAT_LOCAL_OFFSET, |player| player.seat)
    }

    pub fn race_retry_available(&self) -> bool {
        if self.championship_modal_open() || !self.autodrom_race.active {
            return false;
        }
        if self.autodrom_race.finished {
            return !self.autodrom_race.won;
        }
        self.race_grid.as_ref().is_some_and(|grid| {
            let frame = grid.player().actor.frame;
            self.vehicle_disabled(frame) || self.vehicle_missing_wheel(frame)
        })
    }

    pub(super) fn race_driving(&self) -> bool {
        self.race_grid.is_some() && self.in_car.is_some()
    }
}

impl MissionLoadSession {
    /// Called by the common boot path after mission Open/Init. Fixtures that
    /// only exercise the in-memory controllers never invoke the asset loader.
    pub fn prepare_live_race(&mut self) -> Result<(), String> {
        if !self.gameplay_tick.autodrom_race.active || self.gameplay_tick.race_grid.is_some() {
            return Ok(());
        }
        self.prepare_race_grid(Field::standalone(), None)
    }

    /// Bind the race requested by RACING_MISSION6_INIT, or reconstruct its
    /// field before restoring a RAC2 save. Re-entering the same race must not
    /// respawn actors or reset a running clock.
    pub fn prepare_script_race(
        &mut self,
        laps: u32,
        opponents: u32,
        circuit: u32,
        car_id: u32,
    ) -> Result<(), String> {
        let settings = ScriptRaceSettings {
            laps,
            opponents,
            circuit,
            car_id,
        };
        settings.validate()?;
        if self.gameplay_tick.championship.active {
            return Err("cannot start a mission race during a championship".into());
        }
        if let Some(grid) = &self.gameplay_tick.race_grid {
            return if grid.script == Some(settings)
                && grid.opponents.iter().all(|o| o.frame.is_some())
            {
                Ok(())
            } else {
                Err("a different or incomplete racing grid is already bound".into())
            };
        }
        let installation = &self.installation;
        let circuits = installation
            .read_original_path(crate::racing_manager::CIRCUITS_DEF_PATH)
            .map_err(|e| format!("race circuit table: {e}"))?;
        let acquired = !self.car_database.details_loaded();
        if acquired {
            self.car_database
                .load_details(|path| {
                    installation
                        .read_optional_original_path(path)
                        .map_err(|e| e.to_string())
                })
                .map_err(|e| format!("race car details: {e:?}"))?;
        }
        // An alternate may exist in an older 4DS format. Use the same
        // reader as the actor loader before creating any frames and only
        // check each shared model once during this binding.
        let mut models = std::collections::HashMap::new();
        let permissive = self.arena.permissive_original_data();
        let field = Field::mission(
            settings,
            self.open_mission_name()
                .unwrap_or(self.gameplay_tick.active_mission_name.as_bytes()),
            circuits,
            &self.car_database,
            |name| {
                if let Some(&usable) = models.get(name) {
                    return Ok(usable);
                }
                let stem = &name[..name.len() - 4];
                let usable = installation
                    .read_optional(&format!("models/{stem}.4ds"))
                    .map_err(|e| format!("race model {name}: {e}"))?
                    .is_some_and(|bytes| field::usable_model(&bytes, permissive));
                models.insert(name.to_owned(), usable);
                Ok(usable)
            },
        );
        if acquired {
            self.car_database.unload_details();
        }
        self.prepare_race_grid(field?, Some(settings))
    }

    fn prepare_race_grid(
        &mut self,
        field: Field,
        script: Option<ScriptRaceSettings>,
    ) -> Result<(), String> {
        let course = RaceCourse::from_web(
            self.navigation()
                .web_path()
                .ok_or("circuit needs check.bin")?,
        )?;
        let mut starts = Vec::with_capacity(field.cars.len());
        let forward = course.pose(0.0, 0.0, 1.0).dir;
        for i in 0..field.cars.len() {
            let key = self
                .find_scene_frame_ci(&format!("start{i}"))
                .ok_or_else(|| format!("no grid frame start{i}"))?;
            let pos = Vec3::from_array(
                self.arena
                    .frame_world_position(key)
                    .map_err(|e| format!("start{i} position: {e:?}"))?,
            );
            let dir = Vec3::from_array(
                self.arena
                    .frame_world_direction(key)
                    .map_err(|e| format!("start{i} direction: {e:?}"))?,
            );
            if !pos.is_finite() || !dir.is_finite() || dir.length_squared() < 0.1 {
                return Err(format!("invalid grid frame start{i}"));
            }
            // Use the authored orientation, with the sign given by the ordered road.
            starts.push(GridPose {
                pos,
                dir: if dir.dot(forward) >= 0.0 { dir } else { -dir },
            });
        }
        let mut cars = Vec::with_capacity(field.cars.len());
        for (i, model) in field.cars.iter().enumerate() {
            let (slot, label) = if script.is_some() {
                (i, format!("racing_car{i}"))
            } else {
                (
                    (i + field.player_slot) % starts.len(),
                    format!("race_car_{i}"),
                )
            };
            let pose = starts[slot];
            let actor = self.spawn_gameplay_actor(
                SetupActorKind::Car,
                model,
                &label,
                pose.pos.to_array(),
                pose.dir.to_array(),
            )?;
            if self.car_driving_level(actor.id) != Some(0) {
                return Err(format!("missing base driving level for {model}"));
            }
            let wheels = collect_car_wheel_frames(&self.arena, actor.frame);
            let radius = VehicleDriveParams::from_session_car(self, actor.id).wheel_radius_m;
            // The pose is relative to the model's driver origin, not the
            // physical seat mass. Zero is a valid origin on open racers.
            // mafia-re 2a0d9f5 game/actors/C_human.cpp:5642, game/ui/racing.cpp:721.
            let seat = self
                .loader()
                .and_then(|loader| loader.content.actors.world.car(actor.id).ok())
                .and_then(|car| car.v_seat_pos(0))
                .filter(|s| s.iter().all(|v| v.is_finite() && v.abs() < 3.0))
                .ok_or_else(|| format!("invalid driver origin for {model}"))?;
            cars.push(Racer {
                actor,
                wheels,
                seat,
                radius,
            });
        }
        let driver = if let Some((id, frame)) = self
            .resolve_gameplay_player_actor()
            .and_then(|id| self.resolve_live_actor_frame(id).map(|f| (id, f)))
        {
            BoundActor { id, frame }
        } else {
            let start = starts[field.player_slot];
            self.spawn_gameplay_actor(
                SetupActorKind::Player,
                &field.player_model,
                if script.is_some() {
                    "racing_player"
                } else {
                    "race_driver"
                },
                start.pos.to_array(),
                start.dir.to_array(),
            )?
        };
        self.game_inline.set_player(Some(driver.id));
        self.ensure_initialized_from_scene()?;
        self.gameplay_tick.free_camera_anchor_active = false;
        self.gameplay_tick.camera_distance_mode = 0;
        self.gameplay_tick.camera_pitch = 0.0;
        self.gameplay_tick.campaign_chapter.active = false;
        self.gameplay_tick.hostile_ai.clear();
        self.gameplay_tick.native_ai.reset_dynamic_state();
        let run = RaceRun::new(&course, &starts, field.player_slot, false);
        let rival_dynamics = vec![RaceRival::default(); field.opponents.len()];
        let mut grid = RaceGrid {
            course,
            starts,
            cars,
            driver,
            player_slot: field.player_slot,
            opponents: field.opponents,
            rival_dynamics,
            first_car: 0,
            script,
            run,
            reset: false,
        };
        let result = self.place_grid(&mut grid);
        self.gameplay_tick.race_grid = Some(grid);
        result
    }

    fn place_grid(&mut self, grid: &mut RaceGrid) -> Result<(), String> {
        let champ = &self.gameplay_tick.championship;
        if grid.script.is_some() && champ.active {
            return Err("cannot turn a mission grid into a championship".into());
        }
        grid.first_car = if grid.script.is_some() {
            0
        } else {
            let selected = if champ.active {
                champ.car_class
            } else {
                Class::default()
            };
            CLASSES
                .iter()
                .position(|&v| v == selected)
                .ok_or("unknown championship car")?
                + 1
        };
        let reverse = champ.active && champ.current_round_spec().reversed;
        let poses: Vec<_> = (0..grid.starts.len())
            .map(|slot| grid.start_pose(slot, reverse))
            .collect();
        grid.run = RaceRun::new(&grid.course, &poses, grid.player_slot, reverse);
        grid.rival_dynamics = vec![RaceRival::default(); grid.opponents.len()];
        let scene = self
            .scene()
            .map_err(|e| format!("race scene: {e:?}"))?
            .ok_or("missing race scene")?;
        let primary = self
            .arena
            .scene_primary_sector(scene)
            .map_err(|e| format!("race sector: {e:?}"))?
            .frame();
        self.restore_saved_brake_lights();
        let driver = grid.driver;
        if self.gameplay_tick.in_car.is_some() {
            self.exit_car_for_restore(Some(driver.id), Some(driver.frame), Some(primary))?;
        }
        let set = if grid.script.is_some() {
            self.resolve_player_anim_code(crate::racing_manager::ANIM_AUTO_RIDIC_STATIV)
        } else {
            self.resolve_player_anim_code(0x00f7)
                .or_else(|| self.resolve_player_anim_code(0x00fa))
                .or_else(|| self.resolve_player_anim_code(0x00f6))
        };
        for (slot, &pose) in poses.iter().enumerate() {
            let racer = grid.car_at(slot);
            self.position_race_car(racer, pose, 0.0, 0.0)?;
            if slot == grid.player_slot {
                self.board_car_immediately(
                    racer.actor.id,
                    racer.actor.frame,
                    Some(driver.id),
                    driver.frame,
                )?;
                self.arena
                    .set_frame_position(driver.frame, racer.seat)
                    .map_err(|e| format!("seat player: {e:?}"))?;
                self.arena
                    .update_frame(driver.frame)
                    .map_err(|e| format!("seat update: {e:?}"))?;
                continue;
            }
            let i = slot - usize::from(slot > grid.player_slot);
            if let Some(npc) = grid.opponents[i].frame {
                self.arena
                    .link_frame(npc, Some(racer.actor.frame), 0)
                    .map_err(|e| format!("link driver: {e:?}"))?;
                self.arena
                    .set_frame_position(npc, racer.seat)
                    .map_err(|e| format!("seat driver: {e:?}"))?;
                self.arena
                    .update_frame(npc)
                    .map_err(|e| format!("update driver: {e:?}"))?;
            } else {
                let name = if grid.script.is_some() {
                    format!("racing_driver{slot}")
                } else {
                    format!("race_opponent_{slot}")
                };
                let npc = self
                    .traffic_car_spawn_driver_model(
                        scene,
                        racer.actor.frame,
                        grid.opponents[i].model.as_bytes(),
                        name.as_bytes(),
                        racer.seat,
                        set,
                    )?
                    .ok_or_else(|| format!("cannot bind driver in grid slot {slot}"))?;
                grid.opponents[i].frame = Some(npc);
            }
        }
        let start = poses[grid.player_slot];
        let yaw = yaw_from_direction(start.dir.to_array());
        self.gameplay_tick.initial_spawn_pos = Some(start.pos.to_array());
        self.gameplay_tick.initial_spawn_yaw = yaw;
        self.gameplay_tick.player_yaw = yaw;
        self.gameplay_tick.camera_yaw_offset = 0.0;
        self.game_inline.set_player_pos(start.pos.to_array());
        self.game_inline.set_player_speed(0.0);
        grid.reset = false;
        let _ = self.init_scene_race_cameras(grid.course.gate_count());
        self.publish_race_progress(grid, 0, false);
        Ok(())
    }

    fn init_scene_race_cameras(&mut self, gate_count: usize) -> Vec<RaceCamActor> {
        let mut raw_cams: Vec<(u32, FrameKey)> = Vec::new();
        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Active,
                ActorSource::Static,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    let id = actor.identity();
                    if raw_cams.iter().any(|&(existing, _)| existing == id) {
                        continue;
                    }
                    let Ok(state) = world.state(actor) else {
                        continue;
                    };
                    if state.vtable != ActorVtable::Racecam {
                        continue;
                    }
                    if let Some(frame) = self.resolve_live_actor_frame(actor) {
                        raw_cams.push((id, frame));
                    }
                }
            }
        }
        if raw_cams.is_empty() {
            return Vec::new();
        }
        let gates = gate_count.max(1);
        let cam_count = raw_cams.len();
        let mut host = SessionRaceCamInitHost {
            arena: &mut self.arena,
            next_actor_num: 0,
        };
        let mut actors = Vec::with_capacity(cam_count);
        for (idx, (actor_id, frame)) in raw_cams.into_iter().enumerate() {
            let mut cam = RaceCamActor::new(actor_id);
            if cam.init(Some(frame.0), &mut host) {
                let gate_from = (idx * gates / cam_count) as i32;
                let gate_to = ((idx + 1) * gates / cam_count)
                    .saturating_sub(1)
                    .max(gate_from as usize) as i32;
                cam.race_camera.gate_from = gate_from;
                cam.race_camera.gate_to = gate_to;
                let mut chunk = MemoryChunk::default();
                let _ = cam.save_data(&mut chunk);
                if let Some(restored) = RaceCamera::from_disk_bytes(&chunk.bytes) {
                    let mut verified = RaceCamActor::new(actor_id);
                    verified.race_camera = restored;
                    cam.duplicate_from(&verified);
                }
                actors.push(cam);
            }
        }
        actors
    }

    fn select_race_camera_pose(
        &mut self,
        gate: usize,
        cams: &[RaceCamActor],
        target_pos: [f32; 3],
    ) -> Option<([f32; 3], [f32; 3])> {
        if !target_pos.iter().all(|c| c.is_finite()) {
            return None;
        }
        let gate_i32 = gate as i32;
        let selected = cams
            .iter()
            .find(|c| (c.race_camera.gate_from..=c.race_camera.gate_to).contains(&gate_i32))
            .or_else(|| cams.first())?;
        let frame = FrameKey(selected.race_camera.frame?);
        let cam_pos = self.arena.frame_world_position(frame).ok()?;
        if !cam_pos.iter().all(|c| c.is_finite()) {
            return None;
        }
        let dx = target_pos[0] - cam_pos[0];
        let dy = target_pos[1] - cam_pos[1];
        let dz = target_pos[2] - cam_pos[2];
        if dx * dx + dy * dy + dz * dz < 0.25 {
            return None;
        }
        Some((cam_pos, target_pos))
    }

    fn position_race_car(
        &mut self,
        racer: &Racer,
        pose: GridPose,
        distance: f32,
        front_steer_rad: f32,
    ) -> Result<(), String> {
        let BoundActor { id, frame } = racer.actor;
        let dir = pose.dir.to_array();
        let pos = pose.pos.to_array();
        self.arena
            .set_frame_position(frame, pos)
            .map_err(|e| format!("race position: {e:?}"))?;
        self.arena
            .set_frame_direction(frame, dir, 0.0)
            .map_err(|e| format!("race direction: {e:?}"))?;
        self.arena
            .update_frame(frame)
            .map_err(|e| format!("race transform: {e:?}"))?;
        if let Some(loader) = &mut self.loader {
            let state = loader
                .content
                .actors
                .world
                .state_mut_inner(id)
                .map_err(|e| format!("race actor: {e:?}"))?;
            state.set_pos(pos);
            state.set_dir(dir);
        }
        let spin = (distance / racer.radius.max(0.15)).rem_euclid(TAU);
        let front_rot = wheel_local_rotation_quat(front_steer_rad, spin);
        let rear_rot = wheel_local_rotation_quat(0.0, spin);
        for &wheel in &racer.wheels.front {
            self.arena
                .graph
                .assign_rotation(wheel, front_rot)
                .map_err(|e| format!("race front wheel: {e:?}"))?;
            self.arena
                .update_frame(wheel)
                .map_err(|e| format!("race front wheel update: {e:?}"))?;
        }
        for &wheel in &racer.wheels.rear {
            self.arena
                .graph
                .assign_rotation(wheel, rear_rot)
                .map_err(|e| format!("race rear wheel: {e:?}"))?;
            self.arena
                .update_frame(wheel)
                .map_err(|e| format!("race rear wheel update: {e:?}"))?;
        }
        Ok(())
    }

    /// Results are modal. Keep the view and HUD live, but advance neither the
    /// driver's physics nor combat until the next grid has been prepared.
    pub(super) fn hold_race_results(
        &mut self,
        camera: Option<CameraKey>,
        sector: Option<FrameKey>,
        dt_sec: f32,
    ) -> Result<CoreTickOutput, String> {
        let player_pos = self.game_inline.player_pos();
        let (gate_count, active_gate) = self
            .gameplay_tick
            .race_grid
            .as_ref()
            .map_or((1, 0), |g| (g.course.gate_count(), g.run.next));
        let race_cams = self.init_scene_race_cameras(gate_count);
        let (camera_pos, camera_target) =
            if let Some((cam_pos, cam_target)) =
                self.select_race_camera_pose(active_gate, &race_cams, player_pos)
            {
                if let Some(cam) = camera {
                    let look_dir = sanitize_direction([
                        cam_target[0] - cam_pos[0],
                        cam_target[1] - cam_pos[1],
                        cam_target[2] - cam_pos[2],
                    ]);
                    let _ = self.arena.camera_set_position(cam, cam_pos);
                    let _ = self.arena.camera_set_direction(cam, look_dir, 0.0);
                    let _ = self.arena.camera_update(cam);
                }
                (cam_pos, cam_target)
            } else {
                self.tick_chase_camera(camera, sector, player_pos, dt_sec, false, false)?
            };
        self.update_gameplay_hud();
        Ok(CoreTickOutput {
            player_pos,
            camera_pos,
            camera_target,
            player_anim_ticked: false,
            rmorf_entries: self.rmorf.len(),
            debris_active: self.debris.debris().len() + self.debris.flashes().len(),
            drive_step: None,
            shot_fired: false,
            pending_shot: None,
        })
    }

    pub(super) fn restart_current_race(&mut self) {
        let gt = &mut self.gameplay_tick;
        if gt.championship.active {
            gt.championship.start_race();
        }
        let start = gt
            .initial_spawn_pos
            .unwrap_or(self.game_inline.player_pos());
        gt.autodrom_race = crate::campaign_missions::AutodromRaceState::for_mission(
            &gt.active_mission_name,
            start,
            gt.initial_spawn_yaw,
        );
        if let Some(grid) = &mut gt.race_grid {
            grid.reset = true;
        }
    }

    pub(super) fn reset_race_grid_if_requested(&mut self) -> Result<(), String> {
        if self
            .gameplay_tick
            .race_grid
            .as_ref()
            .is_some_and(|g| g.reset)
        {
            // Starting over is a repair. Loading a saved race must bypass this
            // branch so that fuel, dents, flat tyres and fires survive a load.
            self.restore_vehicle_damage()?;
            self.restore_vehicle_deform_backups();
            self.restore_punctured_wheels();
            self.restore_shattered_glass_frames();
            self.gameplay_tick.crash_shake_ms = 0;
            self.gameplay_tick.crash_shake_intensity = 0.0;
            self.gameplay_tick.prev_car_speed_mps = 0.0;
            self.gameplay_tick.unlocked_cars.clear();
            let Some(mut grid) = self.gameplay_tick.race_grid.take() else {
                return Ok(());
            };
            let result = self.place_grid(&mut grid);
            self.gameplay_tick.race_grid = Some(grid);
            result?;
        }
        Ok(())
    }

    pub(super) fn restore_race_grid(
        &mut self,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let Some(mut grid) = self.gameplay_tick.race_grid.take() else {
            return Ok(());
        };
        let result = self.load_race_progress(&mut grid, snapshot);
        self.gameplay_tick.race_grid = Some(grid);
        result
    }

    fn load_race_progress(
        &mut self,
        grid: &mut RaceGrid,
        snapshot: &crate::binary_savegame::BinarySaveSnapshot,
    ) -> Result<(), String> {
        let champ = &mut self.gameplay_tick.championship;
        let saved = snapshot.extensions.race.as_ref();
        if saved.and_then(|race| race.script) != grid.script {
            return Err("saved mission race settings do not match the bound grid".into());
        }
        if let Some(race) = saved {
            race.validate_round(champ.active, snapshot.championship_round)?;
            if race.gates != grid.course.gate_count()
                || race.run.rivals.len() != grid.opponents.len()
            {
                return Err("saved race does not match the installed course and grid".into());
            }
            race.validate_mission_progress(grid.course.length_m(), grid.player_slot)?;
        }
        if champ.active {
            champ.restore_progress(
                snapshot.championship_round as usize,
                snapshot.championship_points,
            );
        }
        if let Some(saved) = saved.filter(|_| champ.active) {
            champ.car_class = saved.class;
            champ.difficulty = saved.difficulty;
            champ.phase = saved.phase;
            for (i, entry) in champ.competitors.iter_mut().enumerate() {
                entry.best_lap_ms = saved.best[i];
                entry.last_round_place = saved.places[i];
                entry.last_round_points = if saved.places[i] == 0 {
                    0
                } else {
                    race_points_from_parity(saved.places[i], false)
                };
            }
            let standings_input: Vec<(ParityChampResult, ParityRaceOpponent)> = champ
                .competitors
                .iter()
                .map(|entry| {
                    (
                        ParityChampResult {
                            opponent_index: entry.index,
                            points: entry.points,
                        },
                        ParityRaceOpponent {
                            qtime: entry
                                .best_lap_ms
                                .map_or(-1, |t| t.min(i32::MAX as u32) as i32),
                            id: entry.last_round_place as i32,
                            ..ParityRaceOpponent::default()
                        },
                    )
                })
                .collect();
            let _restored_order = rank_championship_standings_parity(&standings_input);
        }
        self.place_grid(grid)?;
        if let Some(saved) = saved {
            grid.run = saved.run.clone();
            self.sync_rival_poses(grid)?;
            // The prelude recreated the start notice. It has no bearing
            // on a mid-race restore (the finish notice is derived below).
            if grid.script.is_some() && grid.run.elapsed_ms != 0 {
                self.gameplay_tick.autodrom_race.banner_timer_ms = 0;
                self.gameplay_tick.autodrom_race.last_banner = None;
            }
            self.publish_race_progress(grid, 0, false);
        }
        Ok(())
    }

    pub(super) fn release_race_drivers(&mut self) -> Result<(), String> {
        if let Some(grid) = self.gameplay_tick.race_grid.take() {
            for driver in grid.opponents.into_iter().rev().filter_map(|o| o.frame) {
                self.traffic_car_release_model_frame(driver)?;
            }
        }
        Ok(())
    }

    pub(super) fn tick_race_grid(&mut self, dt: u32, pos: [f32; 3]) -> Result<(), String> {
        let Some(mut grid) = self.gameplay_tick.race_grid.take() else {
            return Ok(());
        };
        let result = self.drive_rivals(&mut grid, dt, pos);
        self.gameplay_tick.race_grid = Some(grid);
        // Restore the grid before damage looks up either vehicle, including
        // when an error interrupts a contact or the next driver update.
        for (mover, contact) in result? {
            self.damage_driven_vehicle_contact(mover, contact)?;
        }
        Ok(())
    }

    fn drive_rivals(
        &mut self,
        grid: &mut RaceGrid,
        dt: u32,
        pos: [f32; 3],
    ) -> Result<Vec<(FrameKey, VehicleContact)>, String> {
        let mut contacts = Vec::new();
        if self.gameplay_tick.autodrom_race.finished {
            let race = &mut self.gameplay_tick.autodrom_race;
            race.banner_timer_ms = race.banner_timer_ms.saturating_sub(dt);
            return Ok(contacts);
        }
        let state = &self.gameplay_tick;
        let champ = &state.championship;
        if state.combat.game_over || state.championship_modal_open() {
            return Ok(contacts);
        }
        let laps = state.race_lap_limit(grid.script);
        let mut paces = [0.0; MAX_RIVALS];
        let mut racers = [grid.player().actor; MAX_RIVALS];
        for (i, opponent) in grid.opponents.iter().enumerate() {
            let actor = grid.rival_car(i).actor;
            if self.resolve_live_actor_frame(actor.id) != Some(actor.frame) {
                return Err(format!("race car {i} lost its assigned frame"));
            }
            racers[i] = actor;
            paces[i] = if state.vehicle_disabled(actor.frame)
                || !self.arena.graph.frame_is_on(actor.frame).unwrap_or(false)
            {
                0.0
            } else if champ.active {
                champ.difficulty.pace_multiplier()
                    * champ.competitors[i + 1].preset_speed
                    * champ.current_round_spec().rival_pace_multiplier
            } else {
                opponent.pace
            };
        }
        let previous_lap = grid.run.laps_done;
        let driving = state.in_car == Some(grid.player().actor.id);
        let xz = Vec3::from_array(pos).xz();
        let player = if driving { xz } else { grid.run.previous };
        let racers = &racers[..grid.opponents.len()];
        let mut controlled = self.controlled_collision_cars();
        // A racer also referenced by a mission order already occupies its
        // grid slot. Never add a second, stationary copy to its own route.
        controlled.retain(|car| {
            !racers
                .iter()
                .any(|r| car.frame == r.frame || car.car_actor == Some(r.id))
        });
        let cars: Vec<_> = controlled
            .iter()
            .filter_map(|car| {
                grid.course.traffic_car(
                    Vec3::from_array(car.pos),
                    Vec3::from_array(car.dir) * car.speed_mps,
                    grid.run.sign,
                )
            })
            .collect();
        if grid.course.start_countdown_ms > 0 {
            let _ = grid.course.tick_start_countdown(dt);
        }
        let mut rival_ram_impulses: Vec<(usize, f32, f32)> = Vec::new();
        grid.run.step_with_traffic(
            &grid.course,
            dt,
            player,
            laps,
            &paces[..grid.opponents.len()],
            RaceTraffic {
                cars: &cars,
                contact: &mut |i, pose, speed_mps| {
                    let racer = racers[i];
                    let mover = MovingCar {
                        frame: racer.frame,
                        car_actor: Some(racer.id),
                        pos: pose.pos.to_array(),
                        dir: pose.dir.to_array(),
                        speed_mps,
                    };
                    let hit = racing_car_contact(mover, &controlled)?;
                    if hit.speed_loss_mps > 0.0 {
                        let right = Vec3::new(pose.dir.z, 0.0, -pose.dir.x).normalize_or_zero();
                        let delta = Vec3::from_array(hit.point) - pose.pos;
                        let side_sign = if delta.dot(right) >= 0.0 { -1.0 } else { 1.0 };
                        let lat_imp = side_sign * (hit.speed_loss_mps * 0.45).clamp(0.5, 6.0);
                        let spin_imp = side_sign * (hit.speed_loss_mps * 0.20).clamp(0.2, 2.5);
                        rival_ram_impulses.push((i, lat_imp, spin_imp));
                        contacts.push((racer.frame, hit));
                    }
                    Some(hit.speed_loss_mps)
                },
            },
        );
        if grid.rival_dynamics.len() < grid.run.rivals.len() {
            grid.rival_dynamics
                .resize(grid.run.rivals.len(), RaceRival::default());
        }
        for (i, lat_imp, spin_imp) in rival_ram_impulses {
            if let Some(dyn_state) = grid.rival_dynamics.get_mut(i) {
                dyn_state.apply_ram_impulse(lat_imp, spin_imp);
            }
        }
        let dt_s = dt as f32 * 0.001;
        for (i, rival) in grid.run.rivals.iter().enumerate() {
            if let Some(dyn_state) = grid.rival_dynamics.get_mut(i) {
                dyn_state.step_dynamics(&grid.course, rival.meters, grid.run.sign, dt_s);
            }
        }
        self.sync_rival_poses(grid)?;
        self.publish_race_progress(grid, dt, previous_lap != grid.run.laps_done);
        Ok(contacts)
    }

    /// Apply a lateral shove and yaw spin impulse (`RaceRival::apply_ram_impulse`)
    /// when the player's race car contacts a rival OBB.
    pub(super) fn apply_player_rival_ram(
        &mut self,
        rival_frame: FrameKey,
        impact_point: [f32; 3],
        impact_normal_xz: Option<[f32; 2]>,
        closing_speed_mps: f32,
    ) {
        let Some(grid) = self.gameplay_tick.race_grid.as_mut() else {
            return;
        };
        if !closing_speed_mps.is_finite() || closing_speed_mps <= 0.25 {
            return;
        }
        if grid.rival_dynamics.len() < grid.opponents.len() {
            grid.rival_dynamics
                .resize(grid.opponents.len(), RaceRival::default());
        }
        for i in 0..grid.opponents.len() {
            if grid.rival_car(i).actor.frame != rival_frame {
                continue;
            }
            let pose = grid.rival_pose(i);
            let right = Vec3::new(pose.dir.z, 0.0, -pose.dir.x).normalize_or_zero();
            let push_dir = impact_normal_xz.map_or_else(
                || (pose.pos - Vec3::from_array(impact_point)).normalize_or_zero(),
                |n| Vec3::new(-n[0], 0.0, -n[1]).normalize_or_zero(),
            );
            let lat_sign = {
                let d = push_dir.dot(right);
                if d.abs() > 0.05 {
                    d.signum()
                } else {
                    1.0
                }
            };
            let rel_along = (Vec3::from_array(impact_point) - pose.pos).dot(pose.dir);
            let spin_sign = if rel_along < 0.0 { lat_sign } else { -lat_sign };
            let lat_imp = lat_sign * (closing_speed_mps * 0.55).clamp(0.8, 8.0);
            let spin_imp = spin_sign * (closing_speed_mps * 0.24).clamp(0.3, 3.2);
            if let Some(dyn_state) = grid.rival_dynamics.get_mut(i) {
                dyn_state.apply_ram_impulse(lat_imp, spin_imp);
            }
            break;
        }
    }

    fn sync_rival_poses(&mut self, grid: &RaceGrid) -> Result<(), String> {
        for (i, rival) in grid.run.rivals.iter().enumerate() {
            let (distance, front_steer) = if grid.run.elapsed_ms == 0 {
                (0.0, 0.0)
            } else {
                let curve_steer = grid.run.rival_front_steer(&grid.course, i);
                let steer = grid.rival_dynamics.get(i).map_or(curve_steer, |dyn_state| {
                    if dyn_state.spin_offset_rad.abs() > 1e-4
                        || dyn_state.lateral_offset_m.abs() > 1e-4
                    {
                        dyn_state.front_steer_rad
                    } else {
                        curve_steer
                    }
                });
                (rival.meters, steer)
            };
            self.position_race_car(grid.rival_car(i), grid.rival_pose(i), distance, front_steer)?;
        }
        Ok(())
    }

    fn publish_race_progress(&mut self, grid: &RaceGrid, dt: u32, crossed_lap: bool) {
        let run = &grid.run;
        let target = run.target(&grid.course);
        let distance = run.previous.distance(Vec2::from_array(target));
        // Legacy session views have three slots. The HUD, contacts and save
        // read the complete field directly from the grid.
        let mut positions = [[0.0; 2]; 3];
        let mut progress = [0.0; 3];
        for (i, rival) in run.rivals.iter().take(positions.len()).enumerate() {
            positions[i] = grid.rival_pose(i).pos.xz().to_array();
            progress[i] = rival.meters;
        }
        let laps = self.gameplay_tick.race_lap_limit(grid.script);
        let finished = run.laps_done >= laps;
        let current_lap = (run.laps_done + 1).min(laps);
        let course_len = grid.course.length_m();
        let gate_count = grid.course.gate_count();

        let player_dead = self.gameplay_tick.combat.game_over
            || self
                .gameplay_tick
                .vehicle_disabled(grid.player().actor.frame);
        let mut live_entries = Vec::with_capacity(run.rivals.len() + 1);
        let mut qtime_entries = Vec::with_capacity(run.rivals.len() + 1);
        let player_parity = build_parity_opponent(
            1,
            player_dead,
            run.meters,
            run.laps_done,
            run.best_ms,
            course_len,
            gate_count,
        );
        live_entries.push((0usize, finished.then_some(run.elapsed_ms), player_parity));
        qtime_entries.push((0usize, player_parity));
        for (i, rival) in run.rivals.iter().enumerate() {
            let rival_dead = self
                .gameplay_tick
                .vehicle_disabled(grid.rival_car(i).actor.frame);
            let rival_laps = if course_len.is_finite() && course_len > 1.0 && rival.meters > 0.0 {
                ((rival.meters / course_len).floor() as u32).min(laps)
            } else {
                0
            };
            let opp = build_parity_opponent(
                (i + 2) as i32,
                rival_dead,
                rival.meters,
                rival_laps,
                rival.best_ms,
                course_len,
                gate_count,
            );
            live_entries.push((i + 1, rival.finish_ms, opp));
            qtime_entries.push((i + 1, opp));
        }
        let live_order = rank_race_opponents_by_pos(&live_entries);
        let _best_lap_order = rank_race_opponents_by_qtime(&qtime_entries);
        let live_position = if run.elapsed_ms == 0 {
            run.position
        } else {
            live_order
                .iter()
                .position(|&idx| idx == 0)
                .map_or(run.position, |rank| (rank + 1) as u32)
        };
        let total_race_m = (course_len * laps as f32).max(1.0);
        let hud_widgets = format_live_race_hud_widgets(
            run.lap_ms,
            run.best_ms,
            live_position,
            run.meters / total_race_m,
        );
        let _hud_widgets_ready = !hud_widgets.lap_clock_text.is_empty()
            && !hud_widgets.best_lap_text.is_empty()
            && !hud_widgets.rank_text.is_empty()
            && hud_widgets.progress_value.is_finite();

        let champ = &mut self.gameplay_tick.championship;
        let banner = if crossed_lap && !finished {
            Some(format!("KOLO {current_lap} / {laps}"))
        } else {
            None
        };
        if champ.active {
            champ.current_lap = current_lap;
            champ.current_lap_ms = run.lap_ms;
            champ.best_lap_ms = run.best_ms;
            champ.round_elapsed_ms = run.elapsed_ms;
            champ.checkpoint_index = run.next;
            champ.checkpoints_passed = run.passed;
            champ.course_target = Some(target);
            champ.distance_to_checkpoint_m = if finished { 0.0 } else { distance };
            champ.live_position = live_position;
            champ.rival_progress = progress;
            champ.rival_xz = positions;
            champ.banner_timer_ms = champ.banner_timer_ms.saturating_sub(dt);
            if let Some(text) = banner {
                champ.last_banner = Some(text);
                champ.banner_timer_ms = 2500;
            }
            if finished && dt != 0 && champ.phase == ChampionshipPhase::Racing {
                for (entry, lap) in champ
                    .competitors
                    .iter_mut()
                    .zip(std::iter::once(run.best_ms).chain(run.rivals.iter().map(|r| r.best_ms)))
                {
                    if let Some(time) = lap {
                        entry.best_lap_ms =
                            Some(entry.best_lap_ms.map_or(time, |old| old.min(time)));
                    }
                }
                let order: [usize; crate::racing_championship::CHAMPIONSHIP_COMPETITOR_COUNT] =
                    std::array::from_fn(|i| live_order.get(i).copied().unwrap_or(i));
                champ.assign_round_points(order);

                let standings_input: Vec<(ParityChampResult, ParityRaceOpponent)> = champ
                    .competitors
                    .iter()
                    .map(|entry| {
                        (
                            ParityChampResult {
                                opponent_index: entry.index,
                                points: entry.points,
                            },
                            ParityRaceOpponent {
                                qtime: entry
                                    .best_lap_ms
                                    .map_or(-1, |t| t.min(i32::MAX as u32) as i32),
                                id: entry.last_round_place as i32,
                                ..ParityRaceOpponent::default()
                            },
                        )
                    })
                    .collect();
                let ranked_indices = rank_championship_standings_parity(&standings_input);
                let champ_rows: Vec<(usize, u32, String)> = ranked_indices
                    .iter()
                    .filter_map(|&idx| {
                        let entry = champ.competitors.get(idx)?;
                        Some((entry.index, entry.points, entry.name.clone()))
                    })
                    .collect();
                let summary = build_live_race_results_summary(
                    true,
                    grid.script.is_some(),
                    champ.competitors[0].last_round_place,
                    player_dead,
                    champ.competitors[0].best_lap_ms.unwrap_or(0),
                    run.elapsed_ms,
                    &champ_rows,
                );
                let _summary_valid = !summary.menu_name.is_empty()
                    && !summary.headline.is_empty()
                    && summary.total_time_ms == run.elapsed_ms
                    && summary.best_lap_ms == champ.competitors[0].best_lap_ms.unwrap_or(0)
                    && summary.standing_points == champ.competitors[0].points;
            }
            self.sync_autodrom_from_championship();
        } else {
            let race = &mut self.gameplay_tick.autodrom_race;
            race.active = true;
            race.current_lap = current_lap;
            race.race_elapsed_ms = run.elapsed_ms;
            race.checkpoint_index = run.next;
            race.checkpoints_passed = run.passed;
            race.course_target = Some(target);
            race.distance_to_checkpoint_m = if finished { 0.0 } else { distance };
            race.position = live_position;
            race.rival_progress = progress;
            race.rival_xz = positions;
            race.finished = finished;
            race.won = finished && race.position == 1;
            race.banner_timer_ms = race.banner_timer_ms.saturating_sub(dt);
            if finished {
                let single_rows = vec![(0usize, race_points_from_parity(race.position, player_dead), "Tommy Angelo".to_owned())];
                let summary = build_live_race_results_summary(
                    false,
                    grid.script.is_some(),
                    race.position,
                    player_dead,
                    run.best_ms.unwrap_or(0),
                    run.elapsed_ms,
                    &single_rows,
                );
                let _summary_valid = !summary.menu_name.is_empty()
                    && !summary.headline.is_empty()
                    && summary.best_lap_ms == run.best_ms.unwrap_or(0)
                    && summary.total_time_ms == run.elapsed_ms
                    && summary.standing_points == race_points_from_parity(race.position, player_dead);
                race.last_banner = Some(format!("CÍL — {}. MÍSTO", race.position));
                race.banner_timer_ms = 4000;
            } else if let Some(text) = banner {
                race.last_banner = Some(text);
                race.banner_timer_ms = 2500;
            }
        }
    }
}

#[cfg(test)]
mod parity_bridge_tests {
    use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::*;
    use crate::mission_load_session::MissionOwnedCounts;

    #[test]
    fn vc6_race_standings_qtime_champ_points_and_ui_widgets_bridge() {
        // 1. Live lap/gate/dead/starting ranking via vc6_racecam_carc_parity::compare_pos.
        let leader = build_parity_opponent(1, false, 850.0, 2, Some(42_100), 400.0, 4);
        let second = build_parity_opponent(2, false, 450.0, 1, Some(43_500), 400.0, 4);
        let starting = build_parity_opponent(3, false, -5.0, 0, None, 400.0, 4);
        let wrecked = build_parity_opponent(4, true, 900.0, 2, Some(41_000), 400.0, 4);
        let live_order = rank_race_opponents_by_pos(&[
            (3, None, wrecked),
            (2, None, starting),
            (1, None, second),
            (0, None, leader),
        ]);
        assert_eq!(live_order, vec![0, 1, 2, 3]);

        // 2. Qualifying / best-lap ranking via vc6_racecam_carc_parity::compare_qtime.
        let q_order = rank_race_opponents_by_qtime(&[
            (2, starting),
            (1, second),
            (0, leader),
            (3, wrecked),
        ]);
        assert_eq!(q_order, vec![0, 1, 2, 3]);

        // 3. Championship points ranking via compare_champ_point + vc6_racing_menu_parity points.
        assert_eq!(race_points_from_parity(1, false), 10);
        assert_eq!(race_points_from_parity(2, false), 8);
        assert_eq!(race_points_from_parity(1, true), 0);
        let champ_order = rank_championship_standings_parity(&[
            (
                ParityChampResult {
                    opponent_index: 1,
                    points: 18,
                },
                second,
            ),
            (
                ParityChampResult {
                    opponent_index: 0,
                    points: 20,
                },
                leader,
            ),
            (
                ParityChampResult {
                    opponent_index: 2,
                    points: 18,
                },
                leader,
            ),
        ]);
        assert_eq!(champ_order, vec![0, 2, 1]);

        // 4. Live race results menus via vc6_racing_menu_parity.
        let champ_rows = vec![
            (0, 20, "Tommy Angelo".to_owned()),
            (1, 18, "Martin Lichtenberg".to_owned()),
        ];
        let champ_summary =
            build_live_race_results_summary(true, false, 1, false, 42_100, 180_500, &champ_rows);
        assert_eq!(champ_summary.menu_name, "championshipresults");
        assert_eq!(champ_summary.best_lap_ms, 42_100);
        assert_eq!(champ_summary.total_time_ms, 180_500);
        assert_eq!(champ_summary.standing_points, 20);
        assert!(champ_summary.headline.contains("You are"));

        let single_summary =
            build_live_race_results_summary(false, true, 1, false, 42_100, 180_500, &champ_rows);
        assert_eq!(single_summary.menu_name, "singleraceresults");
        assert_eq!(single_summary.standing_points, 10);
        assert!(single_summary.headline.contains("You finished"));

        // 5. Live HUD time / rank / progress formatting via game_ui_championship.
        let widgets = format_live_race_hud_widgets(95_250, Some(42_100), 1, 0.75);
        assert_eq!(widgets.lap_clock_text, "1:35:250");
        assert_eq!(widgets.best_lap_text, "0:42:100");
        assert_eq!(widgets.rank_text, "1.");
        assert!((widgets.progress_value - 0.75).abs() < 1.0e-5);
    }

    #[test]
    fn live_racecam_actor_initializes_serializes_and_frames_hold_race_results() {
        let fixture = TestFixture::new("racecam-parity-bridge");
        let (mut session, scene, cam_key) = open_gameplay_test_session(&fixture);

        let cam_pos = [25.0_f32, 6.0, 10.0];
        let (_racecam_actor, racecam_frame) =
            spawn_dummy_actor(&mut session, scene, 28, cam_pos, [-1.0, 0.0, 0.0]);
        let target_e = session.arena.create_dummy_frame().unwrap();
        session
            .arena
            .set_frame_name(target_e, Some(b"targetE"))
            .unwrap();
        session
            .arena
            .link_frame(target_e, Some(racecam_frame), 0)
            .unwrap();
        session.arena.set_frame_on(target_e, 1).unwrap();
        session.arena.scene_add_frame(scene, target_e).unwrap();
        session.arena.release(target_e).unwrap();

        let cams = session.init_scene_race_cameras(4);
        assert_eq!(cams.len(), 1);
        assert_eq!(cams[0].race_camera.frame, Some(racecam_frame.0));
        assert_eq!(cams[0].race_camera.unknown_4, 70.0);
        assert_eq!(cams[0].race_camera.unknown_8, 70.0);
        assert_eq!(cams[0].race_camera.unknown_c, 1.0);
        assert_eq!(cams[0].race_camera.gate_from, 0);
        assert_eq!(cams[0].race_camera.gate_to, 3);
        assert!(!session.arena.graph.frame_is_on(target_e).unwrap());

        session.game_inline.set_player_pos([0.0, 0.0, 0.0]);
        let out = session
            .hold_race_results(Some(cam_key), None, 0.016)
            .unwrap();
        assert_eq!(out.camera_pos, cam_pos);
        assert_eq!(out.camera_target, [0.0, 0.0, 0.0]);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
