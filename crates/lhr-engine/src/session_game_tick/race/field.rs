//! Resolve a complete entry list before allocating scene actors.
#![forbid(unsafe_code)]

use super::CLASSES;
use crate::car_database::{CarDatabase, CAR_INDEX_MASK, CAR_VARIANT_SHIFT};
use crate::frame_transform::FrameKey;
use crate::race_course::ScriptRaceSettings;
use crate::racing_manager::{
    DeterministicRng, MemoryRacingStorage, RacerSlot, RacingCarDatabase, RacingManager,
    CIRCUITS_DEF_PATH, RACE_MODE_RACE, RACE_TYPE_SINGLE, RACING_DIFFICULTY_EASY,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Opponent {
    pub model: String,
    pub pace: f32,
    pub frame: Option<FrameKey>,
}

pub(super) struct Field {
    /// Vehicle allocation order is stable across a save/load, including
    /// class changes that move the championship player between vehicles.
    pub cars: Vec<String>,
    pub player_slot: usize,
    pub player_model: String,
    pub opponents: Vec<Opponent>,
}

impl Field {
    pub fn standalone() -> Self {
        Self {
            cars: CLASSES
                .iter()
                .map(|class| format!("{}.i3d", class.model_id()))
                .collect(),
            player_slot: CLASSES.len() - 1,
            player_model: "tommyracer.i3d".into(),
            opponents: [1.0, 0.96, 0.92]
                .into_iter()
                .map(|pace| Opponent {
                    model: "tommyracer2.i3d".into(),
                    pace,
                    frame: None,
                })
                .collect(),
        }
    }

    /// mafia-re 2a0d9f5 game/ui/multiloop.cpp:368-386 and
    /// game/ui/racing.cpp:1320-1380,1512-1554. The PC class/color cycle
    /// and first mission opponent were also checked with REA at RVA 0x152360.
    pub fn mission(
        settings: ScriptRaceSettings,
        mission: &[u8],
        circuits: Vec<u8>,
        db: &CarDatabase,
        mut available: impl FnMut(&str) -> Result<bool, String>,
    ) -> Result<Self, String> {
        settings.validate()?;
        if settings.car_id & CAR_INDEX_MASK >= db.car_count()
            || db.get_car_details(settings.car_id).is_none()
            || settings.car_id >> CAR_VARIANT_SHIFT > db.get_car_max_color(settings.car_id)
        {
            return Err(format!("unknown mission race car {:#x}", settings.car_id));
        }
        // Only the installed circuit table participates here. The temporary
        // manager must never create a profile or best-times file on disk.
        let mut storage = MemoryRacingStorage::new();
        storage.insert(CIRCUITS_DEF_PATH, circuits);
        let mut manager = RacingManager::new(b"Tommy Angelo", 0, &mut storage);
        let circuit = manager
            .get_circuit(settings.circuit)
            .ok_or("unknown mission circuit")?;
        if !circuit.mission_name_bytes().eq_ignore_ascii_case(mission) {
            return Err("mission race circuit does not match the loaded scene".into());
        }
        manager.current_circuit = Some(settings.circuit as usize);
        manager.mission_race = true;
        manager.race_type = RACE_TYPE_SINGLE;
        manager.race_mode = RACE_MODE_RACE;
        manager.difficulty = RACING_DIFFICULTY_EASY;
        manager.human_opponent.car_id = settings.car_id;
        manager.laps = settings.laps as i32;

        // A host seed keeps driver choices reproducible on a fresh binding.
        let mut rng = DeterministicRng::new(settings.car_id ^ settings.circuit.rotate_left(16));
        manager.generate_opponents(settings.opponents, &mut Cars(db), &mut rng);
        manager.init_racers();
        let count = settings.opponents as usize + 1;
        if manager.opponent_count as usize != count {
            return Err("cannot generate the requested number of race opponents".into());
        }
        let mut cars = Vec::with_capacity(count);
        let mut opponents = Vec::with_capacity(count - 1);
        let mut player = None;
        for (i, &slot) in manager.opponents[..count].iter().enumerate() {
            let slot = slot.ok_or("empty race slot")?;
            let entry = manager
                .racer(slot)
                .ok_or("no driver assigned to race slot")?;
            let human = slot == RacerSlot::Human;
            let model = model_name(db.get_player_model(entry.driver_model))?;
            if !available(&model)? {
                return Err(format!("missing or unsupported race driver model {model}"));
            }
            cars.push(car_model(db, entry.car_id, human, &mut available)?);
            if human {
                player = Some((i, model));
            } else {
                // Host path follower scaled by the preset and the mission's
                // easy power coefficient (mafia-re 2a0d9f5 game/ui/racing.cpp:2883).
                opponents.push(Opponent {
                    model,
                    pace: 0.8 * entry.power_coeff,
                    frame: None,
                });
            }
        }
        let (player_slot, player_model) = player.ok_or("no player in mission race")?;
        Ok(Self {
            cars,
            player_slot,
            player_model,
            opponents,
        })
    }
}

fn model_name(bytes: &[u8]) -> Result<String, String> {
    let bytes = bytes.split(|&v| v == 0).next().unwrap_or_default();
    let name = std::str::from_utf8(bytes).map_err(|_| "invalid race model name")?;
    if !name.is_ascii()
        || name.contains(['/', '\\', ':'])
        || name.contains("..")
        || name.len() <= 4
        || !name.to_ascii_lowercase().ends_with(".i3d")
    {
        return Err(format!("invalid race model name {name:?}"));
    }
    Ok(name.to_owned())
}

pub(super) fn usable_model(bytes: &[u8], permissive: bool) -> bool {
    if permissive {
        lhr_assets::parse_four_ds_scene_billboards_permissive(bytes).is_ok()
    } else {
        lhr_assets::parse_four_ds_scene_morphs(bytes).is_ok()
    }
}

/// mafia-re 2a0d9f5 game/ui/racing.cpp:605-634,682-683. REA at PC RVA
/// 0x14eb40 confirms the secondary lookup for AI and the base-model retry.
/// Reject unusable alternates before entering the actor factory. A partially
/// initialized actor must never be replayed as a model lookup failure.
fn car_model(
    db: &CarDatabase,
    id: u32,
    human: bool,
    available: &mut impl FnMut(&str) -> Result<bool, String>,
) -> Result<String, String> {
    for secondary in [true, false] {
        if human && secondary {
            continue;
        }
        let mut bytes = [0; 40];
        if !db
            .get_car_model(id, &mut bytes, secondary)
            .map_err(|e| format!("race car {id}: {e:?}"))?
        {
            return Err(format!("unknown race car {id}"));
        }
        let name = model_name(&bytes)?;
        if available(&name)? {
            return Ok(name);
        }
    }
    Err(format!("missing or unsupported race car model for {id:#x}"))
}

/// The session acquires the fallible details-table lease around generation.
/// The manager borrows the same live tables for all of its queries.
struct Cars<'a>(&'a CarDatabase);

impl RacingCarDatabase for Cars<'_> {
    fn segment_id_for_car(&self, id: u32) -> u32 {
        self.0.get_car(id).segment_id
    }

    fn carcyclopedia_mask(&self, id: u32) -> Option<u32> {
        self.0.get_car_details(id).map(|d| d.carcyclopedia_mask)
    }

    fn car_class(&self, id: u32) -> u32 {
        self.0.get_car_class(id)
    }

    fn cars_by_class(&self, class: u32) -> Vec<u32> {
        let mut cars = Vec::new();
        self.0.get_cars_by_class(class, &mut cars, None);
        cars
    }

    fn car_max_color(&self, index: u32) -> u32 {
        self.0.get_car_max_color(index)
    }

    fn id_by_params(&self, index: u32, level: u32, color: u32) -> u32 {
        self.0.get_id_by_params(index, level, color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_database::{
        CarDetailsRecord, CarIndexRecord, IndexTable, PLAYER_INDEX_RECORD_BYTES,
    };
    use crate::racing_manager::{CARCYCLOPEDIA_CLASS_MASK, CIRCUIT_DEF_RECORD_BYTES};

    fn fixture() -> (CarDatabase, Vec<u8>, ScriptRaceSettings) {
        let mut cars = Vec::new();
        let mut details = Vec::new();
        for i in 0..45 {
            let mut car = CarIndexRecord::default();
            let name = match i {
                41 => "peer",
                43 => "pole",
                44 => "hero",
                _ => "",
            };
            if !name.is_empty() {
                car.id[..name.len()].copy_from_slice(name.as_bytes());
                car.car_class = 0x30;
            }
            cars.extend(car.to_bytes());
            details.extend(
                CarDetailsRecord {
                    car,
                    num_colors: if i == 41 { 2 } else { 1 },
                    carcyclopedia_mask: CARCYCLOPEDIA_CLASS_MASK,
                    ..CarDetailsRecord::default()
                }
                .to_bytes(),
            );
        }
        let mut players = vec![0; PLAYER_INDEX_RECORD_BYTES * 62];
        for (i, row) in players
            .as_chunks_mut::<PLAYER_INDEX_RECORD_BYTES>()
            .0
            .iter_mut()
            .enumerate()
        {
            let name = format!("driver{i}.i3d");
            row[..name.len()].copy_from_slice(name.as_bytes());
        }
        let mut db = CarDatabase::new();
        db.read_index_tables(|path| {
            Ok(Some(if path == IndexTable::Cars.path() {
                cars.clone()
            } else {
                players.clone()
            }))
        })
        .unwrap();
        db.load_details(|_| Ok(Some(details.clone()))).unwrap();
        let mut circuits = vec![0; CIRCUIT_DEF_RECORD_BYTES];
        circuits[32..36].copy_from_slice(b"test");
        let settings = ScriptRaceSettings {
            laps: 5,
            opponents: 12,
            circuit: 0,
            car_id: 44,
        };
        (db, circuits, settings)
    }

    #[test]
    fn only_ai_retries_the_base_model_when_the_alternate_cannot_open() {
        let (db, _, _) = fixture();
        // One dummy frame with an identity transform, no materials or animation.
        let mut model = b"4DS\0".to_vec();
        model.extend(29u16.to_le_bytes());
        model.extend([0; 10]);
        model.extend([1, 0, 6, 0, 0]);
        for value in [0_f32, 0., 0., 1., 1., 1., 1., 0., 0., 0.] {
            model.extend(value.to_le_bytes());
        }
        model.extend([0; 3 + 24 + 1]);
        let mut older = model.clone();
        older[4..6].copy_from_slice(&27u16.to_le_bytes());
        for permissive in [false, true] {
            let mut tried = Vec::new();
            let mut check = |name: &str| {
                tried.push(name.to_owned());
                let bytes = if name == "pole10.i3d" { &older } else { &model };
                Ok(usable_model(bytes, permissive))
            };
            assert_eq!(car_model(&db, 43, false, &mut check).unwrap(), "pole00.i3d");
            assert_eq!(tried, ["pole10.i3d", "pole00.i3d"]);
            assert!(car_model(&db, 43, true, &mut |name| {
                assert_eq!(name, "pole00.i3d");
                Ok(usable_model(&older, permissive))
            })
            .is_err());
        }
        assert!(car_model(&db, 43, false, &mut |_| Err("archive read failed".into())).is_err());
    }

    #[test]
    fn mission_uses_database_variants_qualified_player_and_repeatable_drivers() {
        let (db, circuits, settings) = fixture();
        let make = || {
            Field::mission(settings, b"TEST", circuits.clone(), &db, |name| {
                Ok(name != "pole10.i3d")
            })
            .unwrap()
        };
        let field = make();
        assert_eq!(
            (field.cars.len(), field.opponents.len(), field.player_slot),
            (13, 12, 5)
        );
        assert_eq!(field.player_model, "driver58.i3d");
        assert_eq!(field.opponents[0].model, "driver61.i3d");
        assert_eq!(
            &field.cars[..6],
            &[
                "pole00.i3d",
                "pole00.i3d",
                "hero10.i3d",
                "peer11.i3d",
                "peer10.i3d",
                "hero00.i3d"
            ]
        );
        assert_eq!(field.opponents, make().opponents);
        assert!(field
            .opponents
            .iter()
            .all(|o| o.frame.is_none() && o.pace > 0.));
        let standalone = Field::standalone();
        assert_eq!((standalone.cars.len(), standalone.player_slot), (4, 3));
    }

    #[test]
    fn mission_rejects_wrong_course_missing_models_and_invalid_settings() {
        let (db, circuits, settings) = fixture();
        let make = |s, scene: &[u8], available| {
            Field::mission(s, scene, circuits.clone(), &db, |_| Ok(available))
        };
        assert!(make(settings, b"other", true).is_err());
        assert!(make(settings, b"test", false).is_err());
        for invalid in [
            ScriptRaceSettings {
                laps: 0,
                ..settings
            },
            ScriptRaceSettings {
                opponents: 0,
                ..settings
            },
            ScriptRaceSettings {
                opponents: 16,
                ..settings
            },
            ScriptRaceSettings {
                circuit: 1,
                ..settings
            },
            ScriptRaceSettings {
                car_id: 45,
                ..settings
            },
            ScriptRaceSettings {
                car_id: 44 | (1 << CAR_VARIANT_SHIFT),
                ..settings
            },
        ] {
            assert!(make(invalid, b"test", true).is_err(), "{invalid:?}");
        }
        for opponents in [1, 3, 5, 12, 15] {
            let field = make(
                ScriptRaceSettings {
                    opponents,
                    ..settings
                },
                b"test",
                true,
            )
            .unwrap();
            assert_eq!(field.cars.len(), opponents as usize + 1);
            assert_eq!(field.opponents.len(), opponents as usize);
            assert_eq!(field.player_slot, opponents.min(5) as usize);
        }
    }
}
