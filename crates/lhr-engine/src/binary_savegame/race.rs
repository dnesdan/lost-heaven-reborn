//! Optional RAC1 payload. Contains only timing and stable class choices.
//! Gates, models, frame keys and actor IDs are rebound by the owning session.
#![forbid(unsafe_code)]

use super::*;
use crate::race_course::{RaceRun, Rival};
use crate::racing_championship::{
    ChampionshipCarClass as Class, ChampionshipDifficulty as Difficulty, ChampionshipPhase as Phase,
};
use glam::Vec2;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedRace {
    pub gates: usize,
    pub class: Class,
    pub difficulty: Difficulty,
    pub phase: Phase,
    pub run: RaceRun,
    pub best: [Option<u32>; 4],
    pub places: [u32; 4],
}

impl SavedRace {
    pub fn validate(&self) -> Result<(), String> {
        let run = &self.run;
        if !(3..=65536).contains(&self.gates)
            || run.next >= self.gates
            || run.laps_done > 5
            || run.passed > self.gates as u32 * 5 + 1
            || run.lap_ms > run.elapsed_ms
            || !run.previous.is_finite()
            || !run.meters.is_finite()
            || run.meters.abs() > 1_000_000.0
            || !(1..=4).contains(&run.position)
            || self.places.iter().any(|&p| p > 4)
            || !matches!(run.sign, -1.0 | 1.0)
        {
            return Err("invalid race timing or gate state".into());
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
            return Err("inconsistent race crossings".into());
        }
        for r in &run.rivals {
            if !(-1.0..=1.0).contains(&r.start_lane)
                || !(0.0..=300.0).contains(&r.speed)
                || !r.meters.is_finite()
                || r.meters.abs() > 1_000_000.0
                || r.lap_start_ms > run.elapsed_ms
                || r.finish_ms.is_some_and(|t| t > run.elapsed_ms)
            {
                return Err("invalid race opponent state".into());
            }
        }
        Ok(())
    }

    pub(crate) fn validate_round(&self, championship: bool, round: u32) -> Result<(), String> {
        use crate::racing_championship::CHAMPIONSHIP_ROUNDS;
        self.validate()?;
        let (laps, reverse) = if championship {
            let spec = CHAMPIONSHIP_ROUNDS
                .get(round as usize)
                .ok_or("invalid championship round")?;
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
            return Err("race phase does not match the saved round".into());
        }
        Ok(())
    }

    pub(super) fn encode(&self) -> Vec<u8> {
        let mut b = Vec::new();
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
        for rival in r.rivals {
            for value in [rival.meters, rival.speed, rival.start_lane] {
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

    pub(super) fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut c = Cursor::new(bytes);
        let gates = c.read_u32("course size")? as usize;
        let class = match c.read_u8("race car")? {
            0 => Class::Brubaker4wd,
            1 => Class::CarrozellaCOtto4wd,
            2 => Class::TrautenbergRacer4wd,
            3 => Class::Caesar8cMostro,
            _ => return Err("unknown race car".into()),
        };
        let difficulty = match c.read_u8("race difficulty")? {
            0 => Difficulty::Easy,
            1 => Difficulty::Normal,
            2 => Difficulty::Hard,
            _ => return Err("unknown race difficulty".into()),
        };
        let phase = match c.read_u8("race phase")? {
            0 => Phase::PreRaceSetup,
            1 => Phase::Racing,
            2 => Phase::RoundStandings,
            3 => Phase::PodiumFinish,
            _ => return Err("unknown race phase".into()),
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
            rivals: [Rival::default(); 3],
        };
        for r in &mut run.rivals {
            r.meters = c.read_finite_f32("opponent progress")?;
            r.speed = c.read_finite_f32("opponent speed")?;
            r.start_lane = c.read_finite_f32("opponent grid lane")?;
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
            return Err("trailing bytes in race state".into());
        }
        let saved = Self {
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
                rivals: [Rival {
                    meters: 3600.,
                    speed: 21.3,
                    lap_start_ms: 124_000,
                    best_ms: Some(124_000),
                    finish_ms: None,
                    start_lane: -0.5,
                }; 3],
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
        assert_eq!(SavedRace::decode(&bytes).unwrap(), race);
        for len in 0..bytes.len() {
            assert!(SavedRace::decode(&bytes[..len]).is_err());
        }
        bytes[9..13].copy_from_slice(&27_u32.to_le_bytes());
        assert!(SavedRace::decode(&bytes).is_err());
    }
}
