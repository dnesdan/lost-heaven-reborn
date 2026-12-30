//! RAC1 keeps the original fixed field. RAC2 prefixes the four script
//! arguments and uses the declared number of opponent timing records.
//! Gates, models, frame keys and actor IDs are rebound by the owning session.
#![forbid(unsafe_code)]

use super::*;
use crate::race_course::{RaceRun, Rival, ScriptRaceSettings};
use crate::racing_championship::{
    ChampionshipCarClass as Class, ChampionshipDifficulty as Difficulty, ChampionshipPhase as Phase,
};
use glam::Vec2;

// Gate count, three class/phase bytes, two flags, seven counters, three
// coordinates and four championship result pairs. Each rival adds six words.
const FIXED_BYTES: usize = 4 + 3 + 2 + 7 * 4 + 3 * 4 + 4 * 8;
const RIVAL_BYTES: usize = 6 * 4;
const LEGACY_RIVALS: usize = 3;

impl BinarySaveSnapshot {
    /// The caller must bind the same grid before applying vehicles and clocks.
    pub fn script_race_settings(&self) -> Option<(u32, u32, u32, u32)> {
        let settings = self.extensions.race.as_ref()?.script?;
        Some((
            settings.laps,
            settings.opponents,
            settings.circuit,
            settings.car_id,
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedRace {
    pub script: Option<ScriptRaceSettings>,
    pub gates: usize,
    pub class: Class,
    pub difficulty: Difficulty,
    pub phase: Phase,
    pub run: RaceRun,
    pub best: [Option<u32>; 4],
    pub places: [u32; 4],
}

impl SavedRace {
    pub(super) fn tag(&self) -> &'static [u8; 4] {
        if self.script.is_some() {
            b"RAC2"
        } else {
            b"RAC1"
        }
    }

    pub fn validate(&self) -> Result<(), SaveGameError> {
        let run = &self.run;
        let (rivals, laps) = if let Some(settings) = self.script {
            settings.validate().map_err(SaveGameError::Validation)?;
            if run.sign != 1.0
                || self.phase != Phase::Racing
                || self.class != Class::default()
                || self.difficulty != Difficulty::default()
                || self.best != [None; 4]
                || self.places != [0; 4]
                || (run.elapsed_ms == 0 && run.passed != 0)
                || (run.elapsed_ms > 0
                    && run.position != run.player_position(run.laps_done == settings.laps))
            {
                return Err(SaveGameError::Validation(
                    "inconsistent mission race state".into(),
                ));
            }
            (settings.opponents as usize, settings.laps)
        } else {
            (LEGACY_RIVALS, 5)
        };
        if !(3..=65536).contains(&self.gates)
            || run.next >= self.gates
            || run.rivals.len() != rivals
            || run.laps_done > laps
            || run.passed > self.gates as u32 * laps + 1
            || run.lap_ms > run.elapsed_ms
            || !run.previous.is_finite()
            || !run.meters.is_finite()
            || run.meters.abs() > 1_000_000.0
            || !(1..=rivals as u32 + 1).contains(&run.position)
            || self.places.iter().any(|&p| p > 4)
            || !matches!(run.sign, -1.0 | 1.0)
        {
            return Err(SaveGameError::Validation(
                "invalid race timing or gate state".into(),
            ));
        }
        // A start position can be just ahead of gate zero or behind it.
        // Only the latter adds an extra crossing before the first timed lap.
        let step = if run.sign < 0.0 {
            (self.gates - run.next) % self.gates
        } else {
            run.next
        };
        let within_lap = (step + self.gates - 1) % self.gates;
        let expected = run.laps_done * self.gates as u32 + within_lap as u32;
        if (!run.started && (run.passed != 0 || run.laps_done != 0 || run.next != 0))
            || (run.started && !matches!(run.passed.checked_sub(expected), Some(0 | 1)))
            || (run.laps_done > 0) != run.best_ms.is_some()
            || run
                .best_ms
                .is_some_and(|time| time == 0 || time > run.elapsed_ms)
        {
            return Err(SaveGameError::Validation(
                "inconsistent race crossings".into(),
            ));
        }
        for r in &run.rivals {
            if !(-1.0..=1.0).contains(&r.lane)
                || !(0.0..=300.0).contains(&r.speed)
                || !r.meters.is_finite()
                || r.meters.abs() > 1_000_000.0
                || r.lap_start_ms > run.elapsed_ms
                || r.finish_ms.is_some_and(|t| t > run.elapsed_ms)
            {
                return Err(SaveGameError::Validation(
                    "invalid race opponent state".into(),
                ));
            }
            if self.script.is_some()
                && (r.best_ms.is_some_and(|t| t == 0 || t > r.lap_start_ms)
                    || r.finish_ms
                        .is_some_and(|t| t == 0 || t < r.lap_start_ms || r.best_ms.is_none()))
            {
                return Err(SaveGameError::Validation(
                    "inconsistent mission opponent timing".into(),
                ));
            }
        }
        Ok(())
    }

    /// Only the rebound course knows where the last timing line actually is.
    /// A finished rival may have carried on beyond it during its cool-down.
    pub(crate) fn validate_mission_progress(
        &self,
        length: f32,
        player_slot: usize,
    ) -> Result<(), SaveGameError> {
        let Some(settings) = self.script else {
            return Ok(());
        };
        let run = &self.run;
        let finish = settings.laps as f32 * length;
        let completed = run.laps_done as f32 * length;
        let min = if run.started { completed } else { -length };
        let max = if run.started {
            (completed + length).min(finish)
        } else {
            0.0
        };
        // Allow for rounding in the recomputed f32 centre-line length.
        let tolerance = 4.0 * f32::EPSILON * finish;
        if !(min - tolerance..=max + tolerance).contains(&run.meters)
            || (run.elapsed_ms == 0 && run.position as usize != player_slot + 1)
            || run.rivals.iter().any(|r| {
                let wrong_side = if r.finish_ms.is_some() {
                    r.meters < finish - tolerance
                } else {
                    r.meters > finish + tolerance
                };
                wrong_side || r.meters < -length || (run.elapsed_ms == 0 && r.speed != 0.0)
            })
        {
            return Err(SaveGameError::Validation(
                "mission race progress does not match the installed course".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_round(
        &self,
        championship: bool,
        round: u32,
    ) -> Result<(), SaveGameError> {
        use crate::racing_championship::CHAMPIONSHIP_ROUNDS;
        self.validate()?;
        let (laps, reverse) = if let Some(settings) = self.script {
            if championship {
                return Err(SaveGameError::Validation(
                    "mission race cannot restore a championship".into(),
                ));
            }
            (settings.laps, false)
        } else if championship {
            let spec = CHAMPIONSHIP_ROUNDS
                .get(round as usize)
                .ok_or_else(|| SaveGameError::Validation("invalid championship round".into()))?;
            (spec.laps, spec.reversed)
        } else {
            (crate::campaign_missions::AUTODROM_TOTAL_LAPS, false)
        };
        let run = &self.run;
        let finished = run.laps_done == laps;
        let mut places = self.places;
        places.sort_unstable();
        let phase_ok = if !championship {
            self.phase == Phase::Racing && self.class == Class::default()
        } else if finished {
            let last = round as usize + 1 == CHAMPIONSHIP_ROUNDS.len();
            self.phase
                == if last {
                    Phase::PodiumFinish
                } else {
                    Phase::RoundStandings
                }
                && places == [1, 2, 3, 4]
                && self.places[0] == run.position
        } else {
            self.phase == Phase::Racing
                // A v2 save carries round and points but no live timing.
                // Its first save after loading can be on any fresh grid.
                || (self.phase == Phase::PreRaceSetup
                    && run.elapsed_ms == 0
                    && run.passed == 0)
        };
        if !phase_ok
            || (run.sign < 0.0) != reverse
            || run.laps_done > laps
            || (finished
                && (run.lap_ms != 0 || run.next != if reverse { self.gates - 1 } else { 1 }))
        {
            return Err(SaveGameError::Validation(
                "race phase does not match the saved round".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
        if let Some(settings) = self.script {
            for value in [
                settings.laps,
                settings.opponents,
                settings.circuit,
                settings.car_id,
            ] {
                write_u32(&mut b, value);
            }
        }
        write_u32(&mut b, self.gates as u32);
        write_u8(
            &mut b,
            match self.class {
                Class::Brubaker4wd => 0,
                Class::CarrozellaCOtto4wd => 1,
                Class::TrautenbergRacer4wd => 2,
                Class::Caesar8cMostro => 3,
            },
        );
        write_u8(
            &mut b,
            match self.difficulty {
                Difficulty::Easy => 0,
                Difficulty::Normal => 1,
                Difficulty::Hard => 2,
            },
        );
        write_u8(
            &mut b,
            match self.phase {
                Phase::PreRaceSetup => 0,
                Phase::Racing => 1,
                Phase::RoundStandings => 2,
                Phase::PodiumFinish => 3,
            },
        );
        let r = &self.run;
        write_bool(&mut b, r.sign < 0.0);
        write_bool(&mut b, r.started);
        for value in [
            r.next as u32,
            r.passed,
            r.laps_done,
            r.elapsed_ms,
            r.lap_ms,
            r.best_ms.unwrap_or(0),
            r.position,
        ] {
            write_u32(&mut b, value);
        }
        for value in [r.previous.x, r.previous.y, r.meters] {
            write_f32(&mut b, value);
        }
        for rival in &r.rivals {
            for value in [rival.meters, rival.speed, rival.lane] {
                write_f32(&mut b, value);
            }
            for value in [
                rival.lap_start_ms,
                rival.best_ms.unwrap_or(0),
                rival.finish_ms.unwrap_or(0),
            ] {
                write_u32(&mut b, value);
            }
        }
        for (best, place) in self.best.into_iter().zip(self.places) {
            write_u32(&mut b, best.unwrap_or(0));
            write_u32(&mut b, place);
        }
        b
    }

    pub(super) fn decode(bytes: &[u8]) -> Result<Self, SaveGameError> {
        Self::decode_field(Cursor::new(bytes), None)
    }

    pub(super) fn decode_script(bytes: &[u8]) -> Result<Self, SaveGameError> {
        let mut c = Cursor::new(bytes);
        let settings = ScriptRaceSettings {
            laps: c.read_u32("race laps")?,
            opponents: c.read_u32("opponent count")?,
            circuit: c.read_u32("circuit index")?,
            car_id: c.read_u32("player race car")?,
        };
        settings.validate().map_err(SaveGameError::Validation)?;
        Self::decode_field(c, Some(settings))
    }

    fn decode_field(
        mut c: Cursor<'_>,
        script: Option<ScriptRaceSettings>,
    ) -> Result<Self, SaveGameError> {
        // Validate the bounded count and exact extent before allocating.
        let opponents = script.map_or(LEGACY_RIVALS, |s| s.opponents as usize);
        let expected_len = FIXED_BYTES + opponents * RIVAL_BYTES;
        if c.remaining() < expected_len {
            return Err(SaveGameError::Truncated(
                "race payload size does not match the grid".into(),
            ));
        }
        if c.remaining() > expected_len {
            return Err(SaveGameError::TrailingData(
                "race payload size does not match the grid".into(),
            ));
        }
        let gates = c.read_u32("course size")? as usize;
        let class = match c.read_u8("race car")? {
            0 => Class::Brubaker4wd,
            1 => Class::CarrozellaCOtto4wd,
            2 => Class::TrautenbergRacer4wd,
            3 => Class::Caesar8cMostro,
            _ => return Err(SaveGameError::Validation("unknown race car".into())),
        };
        let difficulty = match c.read_u8("race difficulty")? {
            0 => Difficulty::Easy,
            1 => Difficulty::Normal,
            2 => Difficulty::Hard,
            _ => return Err(SaveGameError::Validation("unknown race difficulty".into())),
        };
        let phase = match c.read_u8("race phase")? {
            0 => Phase::PreRaceSetup,
            1 => Phase::Racing,
            2 => Phase::RoundStandings,
            3 => Phase::PodiumFinish,
            _ => return Err(SaveGameError::Validation("unknown race phase".into())),
        };
        let time = |ms| (ms != 0).then_some(ms);
        let mut run = RaceRun {
            sign: if c.read_bool("reversed")? { -1.0 } else { 1.0 },
            started: c.read_bool("started")?,
            next: c.read_u32("next gate")? as usize,
            passed: c.read_u32("gates passed")?,
            laps_done: c.read_u32("completed laps")?,
            elapsed_ms: c.read_u32("elapsed")?,
            lap_ms: c.read_u32("lap time")?,
            best_ms: time(c.read_u32("fastest lap")?),
            position: c.read_u32("position")?,
            previous: Vec2::new(c.read_finite_f32("car.x")?, c.read_finite_f32("car.z")?),
            meters: c.read_finite_f32("progress")?,
            rivals: vec![Rival::default(); opponents],
        };
        for r in &mut run.rivals {
            r.meters = c.read_finite_f32("opponent progress")?;
            r.speed = c.read_finite_f32("opponent speed")?;
            r.lane = c.read_finite_f32("opponent lane")?;
            r.lap_start_ms = c.read_u32("opponent start")?;
            r.best_ms = time(c.read_u32("opponent lap")?);
            r.finish_ms = time(c.read_u32("opponent finish")?);
        }
        let mut best = [None; 4];
        let mut places = [0; 4];
        for i in 0..4 {
            best[i] = time(c.read_u32("championship best")?);
            places[i] = c.read_u32("round place")?;
        }
        if c.remaining() != 0 {
            return Err(SaveGameError::TrailingData(
                "trailing bytes in race state".into(),
            ));
        }
        let saved = Self {
            script,
            gates,
            class,
            difficulty,
            phase,
            run,
            best,
            places,
        };
        saved.validate()?;
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_save_preserves_sub_lap_progress_and_rejects_bad_sections() {
        let race = SavedRace {
            script: None,
            gates: 27,
            class: Class::TrautenbergRacer4wd,
            difficulty: Difficulty::Hard,
            phase: Phase::Racing,
            run: RaceRun {
                sign: -1.,
                started: true,
                next: 24,
                passed: 29,
                laps_done: 1,
                elapsed_ms: 132_704,
                lap_ms: 13_223,
                best_ms: Some(119_481),
                position: 2,
                previous: Vec2::new(47., -140.),
                meters: 3630.5,
                rivals: vec![
                    Rival {
                        meters: 3600.,
                        speed: 21.3,
                        lap_start_ms: 124_000,
                        best_ms: Some(124_000),
                        finish_ms: None,
                        lane: -0.5,
                    };
                    3
                ],
            },
            best: [Some(124_000), None, Some(127_342), None],
            places: [1, 3, 2, 4],
        };
        race.validate_round(true, 1).unwrap();
        assert!(race.validate_round(true, 0).is_err());
        assert!(race.validate_round(true, 3).is_err());
        assert!(race.validate_round(false, 0).is_err());
        let mut migrated = race.clone();
        migrated.phase = Phase::PreRaceSetup;
        assert!(migrated.validate_round(true, 1).is_err());
        migrated.run.elapsed_ms = 0;
        migrated.run.lap_ms = 0;
        migrated.run.passed = 0;
        migrated.run.laps_done = 0;
        migrated.run.best_ms = None;
        migrated.run.next = 26;
        migrated.run.rivals.fill(Rival::default());
        migrated.validate_round(true, 1).unwrap();
        assert_eq!(SavedRace::decode(&migrated.encode()).unwrap(), migrated);
        assert!(migrated.validate_round(true, 2).is_err());
        migrated.run.sign = 1.0;
        migrated.run.next = 1;
        migrated.validate_round(true, 2).unwrap();
        migrated.run.elapsed_ms = 1;
        assert!(migrated.validate_round(true, 2).is_err());

        let mut invalid = race.clone();
        invalid.run.passed += 2;
        assert!(invalid.validate().is_err());
        invalid = race.clone();
        invalid.phase = Phase::RoundStandings;
        assert!(invalid.validate_round(true, 1).is_err());
        invalid = race.clone();
        invalid.run.laps_done = 3;
        invalid.run.next = 26;
        invalid.run.passed = 82;
        invalid.run.lap_ms = 0;
        invalid.run.position = 1;
        assert!(invalid.validate_round(true, 1).is_err());
        invalid.phase = Phase::RoundStandings;
        invalid.validate_round(true, 1).unwrap();
        invalid.places[1] = 1;
        assert!(invalid.validate_round(true, 1).is_err());
        let mut bytes = race.encode();
        assert_eq!((race.tag(), bytes.len()), (b"RAC1", 153));
        assert_eq!(SavedRace::decode(&bytes).unwrap(), race);
        for len in 0..bytes.len() {
            assert!(SavedRace::decode(&bytes[..len]).is_err());
        }
        bytes[9..13].copy_from_slice(&27_u32.to_le_bytes());
        assert!(SavedRace::decode(&bytes).is_err());
    }

    fn mission_race() -> SavedRace {
        SavedRace {
            script: Some(ScriptRaceSettings {
                laps: 5,
                opponents: 12,
                circuit: 0,
                car_id: 44,
            }),
            gates: 27,
            class: Class::default(),
            difficulty: Difficulty::default(),
            phase: Phase::Racing,
            run: RaceRun {
                sign: 1.0,
                started: true,
                next: 1,
                passed: 109,
                laps_done: 4,
                elapsed_ms: 501_000,
                lap_ms: 1000,
                best_ms: Some(111_000),
                position: 13,
                previous: Vec2::new(0.1, 0.3),
                meters: 4012.0,
                rivals: (0..12)
                    .map(|i| Rival {
                        meters: 4200.0 - i as f32 * 8.0,
                        speed: 15.0 + i as f32,
                        lap_start_ms: 450_000 + i * 100,
                        best_ms: Some(110_000 + i * 100),
                        finish_ms: None,
                        lane: if i % 2 == 0 { 0.5 } else { -0.5 },
                    })
                    .collect(),
            },
            best: [None; 4],
            places: [0; 4],
        }
    }

    #[test]
    fn only_a_live_mission_race_can_recreate_the_suspended_start() {
        let mut snapshot = BinarySaveSnapshot {
            mission_name: "mise06-autodrom".into(),
            player: BinaryPlayerState {
                health: 100,
                max_health: 100,
                ..Default::default()
            },
            extensions: BinarySaveExtensions {
                race: Some(mission_race()),
                ..Default::default()
            },
            ..Default::default()
        };
        snapshot.validate_gameplay_restore().unwrap();
        snapshot.mission_name = "freeride".into();
        assert!(snapshot.validate_gameplay_restore().is_err());
        snapshot.mission_name = "mise06-autodrom".into();
        snapshot.championship_active = true;
        assert!(snapshot.validate_gameplay_restore().is_err());
        snapshot.championship_active = false;
        snapshot.player.health = 0;
        assert!(snapshot.validate_gameplay_restore().is_err());
    }

    #[test]
    fn mission_extension_binds_settings_and_all_opponents_including_lap_five() {
        let mut saved = mission_race();
        saved.validate_round(false, 0).unwrap();
        saved.validate_mission_progress(1000., 5).unwrap();
        assert!(saved.validate_mission_progress(1100., 5).is_err());
        assert!(saved.validate_round(true, 2).is_err());
        let payload = saved.encode();
        assert_eq!((saved.tag(), payload.len()), (b"RAC2", 16 + 81 + 12 * 24));
        assert_eq!(SavedRace::decode_script(&payload).unwrap(), saved);
        assert!(SavedRace::decode(&payload).is_err());
        let extensions = BinarySaveExtensions {
            race: Some(saved.clone()),
            ..Default::default()
        };
        let mut bytes = Vec::new();
        encode_extensions(&mut bytes, &extensions);
        assert_eq!(&bytes[4..8], b"RAC2");
        let mut snapshot = BinarySaveSnapshot::default();
        assert_eq!(snapshot.script_race_settings(), None);
        snapshot.extensions = decode_extensions(&mut Cursor::new(&bytes)).unwrap();
        assert_eq!(snapshot.extensions, extensions);
        assert_eq!(snapshot.script_race_settings(), Some((5, 12, 0, 44)));

        saved.run.laps_done += 1;
        saved.run.passed += 27;
        saved.run.lap_ms = 0;
        saved.run.meters = 5000.;
        saved.run.position = 2;
        saved.run.rivals[11].finish_ms = Some(500_000);
        saved.run.rivals[11].lap_start_ms = 500_000;
        saved.run.rivals[11].meters = 5010.;
        saved.validate_round(false, 0).unwrap();
        saved.validate_mission_progress(1000., 5).unwrap();
        assert_eq!(SavedRace::decode_script(&saved.encode()).unwrap(), saved);
        // A valid final timing record no longer belongs to a waiting START.
        snapshot.mission_name = "mise06-autodrom".into();
        snapshot.player.health = 100;
        snapshot.extensions.race = Some(saved.clone());
        assert!(snapshot.validate_gameplay_restore().is_err());
        saved.run.rivals[11].meters = 4900.;
        assert!(saved.validate_mission_progress(1000., 5).is_err());
        saved.run.rivals[11].meters = 5010.;
        saved.run.rivals[11].finish_ms = None;
        assert!(saved.validate_mission_progress(1000., 5).is_err());
        saved.run.rivals[11].finish_ms = Some(500_000);
        saved.run.position = 1;
        assert!(saved.validate_round(false, 0).is_err());
    }

    #[test]
    fn mission_grid_before_the_start_uses_its_own_slot_count() {
        for opponents in [1, 3, 5, 12, 15] {
            let mut race = mission_race();
            race.script.as_mut().unwrap().opponents = opponents;
            let player_slot = opponents.min(5);
            let meters = |slot| -5.0 - 8.0 * slot as f32;
            race.run = RaceRun {
                sign: 1.,
                started: false,
                next: 0,
                passed: 0,
                laps_done: 0,
                elapsed_ms: 0,
                lap_ms: 0,
                best_ms: None,
                position: player_slot + 1,
                previous: Vec2::new(meters(player_slot), 0.),
                meters: meters(player_slot),
                rivals: (0..=opponents)
                    .filter(|&i| i != player_slot)
                    .map(|i| Rival {
                        meters: meters(i),
                        ..Rival::default()
                    })
                    .collect(),
            };
            let encoded = race.encode();
            assert_eq!(encoded.len(), 16 + 81 + opponents as usize * 24);
            let loaded = SavedRace::decode_script(&encoded).unwrap();
            assert_eq!(race, loaded);
            loaded.validate_round(false, 0).unwrap();
            loaded
                .validate_mission_progress(1000., player_slot as usize)
                .unwrap();
            assert!(loaded.validate_mission_progress(1000., 0).is_err());
        }
    }

    #[test]
    fn mission_extension_rejects_bad_counts_parameters_and_conflicting_versions() {
        let mut saved = mission_race();
        let bytes = saved.encode();
        for n in 0..bytes.len() {
            assert!(SavedRace::decode_script(&bytes[..n]).is_err());
        }
        for (at, value) in [
            (0, 0),
            (0, 3),
            (0, u32::MAX),
            (4, 0),
            (4, 11),
            (4, 13),
            (4, 16),
            (4, u32::MAX),
            (8, u32::MAX),
            (12, 0),
            (12, u32::MAX),
            (16 + 33, 14),
            (16 + 49 + 11 * 24, f32::NAN.to_bits()),
        ] {
            let mut corrupted = bytes.clone();
            corrupted[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert!(
                SavedRace::decode_script(&corrupted).is_err(),
                "offset {at} = {value}"
            );
        }
        let mut too_long = bytes;
        too_long.push(0);
        assert!(SavedRace::decode_script(&too_long).is_err());
        saved.run.rivals.pop();
        assert!(saved.validate().is_err());

        let extensions = BinarySaveExtensions {
            race: Some(mission_race()),
            ..Default::default()
        };
        let mut encoded = Vec::new();
        encode_extensions(&mut encoded, &extensions);
        encoded[..4].copy_from_slice(&2u32.to_le_bytes());
        encoded.extend_from_slice(b"RAC1");
        write_u32(&mut encoded, 0);
        assert!(decode_extensions(&mut Cursor::new(&encoded))
            .unwrap_err()
            .to_string()
            .contains("conflicting"));
    }
}
