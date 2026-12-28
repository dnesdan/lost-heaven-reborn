//! Lost Heaven city services: Gas Station Refueling (`C_pumper`),
//! Salieri's Garage (`SalieriGarageState`), and Yellow Pete's Gunshop
//! (`YellowPeteGunshopState`).
//!
//! Pure `#![forbid(unsafe_code)]` gameplay services module with authentic
//! Mafia 1 retail coordinates, Czech UI labels, and deterministic state transitions.

#![forbid(unsafe_code)]

use crate::campaign_missions::EXTREME_CHALLENGES;
use crate::combat_gameplay::{WeaponLoadout, MAFIA_WEAPON_SPECS};

/// Interaction radius (meters) for refueling at a gas station pump (`C_pumper`).
pub const GAS_STATION_INTERACT_RADIUS_M: f32 = 6.5;
/// Cost in USD to refuel a vehicle tank to full in Freeride / priced modes.
pub const GAS_REFUEL_COST_USD: i32 = 25;

/// Maximum number of player-parked vehicles persisted in Salieri's Garage.
pub const MAX_GARAGE_CARS: usize = 25;
/// Authentic retail Salieri's Bar courtyard garage anchor (`Works Quarter` / `Little Italy`).
pub const SALIERI_GARAGE_ANCHOR: [f32; 3] = [-1768.0, -5.0, 26.0];
/// Authentic Little Italy spawn courtyard anchor directly outside Salieri's Bar.
pub const SALIERI_LITTLE_ITALY_SPAWN_ANCHOR: [f32; 3] = [-1783.0, -5.5, 20.0];
/// Interaction radius (meters) covering Salieri's Bar courtyard & Little Italy spawn
/// for opening Salieri's Garage menu (`F6`).
pub const SALIERI_GARAGE_INTERACT_RADIUS_M: f32 = 22.0;
/// Cost in USD to repair the active vehicle at Salieri's Garage.
pub const GARAGE_REPAIR_COST_USD: i32 = 50;

/// Authentic retail Yellow Pete's Gunshop anchor (Hoboken Cinema basement).
pub const YELLOW_PETE_ANCHOR: [f32; 3] = [-158.0, 8.0, -45.0];
/// Interaction radius (meters) for opening Yellow Pete's Gunshop menu (`F7`).
pub const YELLOW_PETE_INTERACT_RADIUS_M: f32 = 8.0;

/// Authentic retail Lucas Bertone's Workshop anchor (under Giuliano Bridge, Hoboken / New Ark).
pub const LUCAS_BERTONE_ANCHOR: [f32; 3] = [-385.0, 2.5, -215.0];
/// Interaction radius (meters) for interacting with Lucas Bertone's Workshop.
pub const LUCAS_BERTONE_INTERACT_RADIUS_M: f32 = 10.0;
/// Czech HUD interaction prompt shown near Lucas Bertone's Workshop.
pub const LUCAS_BERTONE_PROMPT: &str =
    "[G] Autoservis Lucase Bertoneho — speciální zakázky a úpravy";

/// Retail gas station anchor descriptor (`C_pumper`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasStationSpec {
    pub name: &'static str,
    pub district: &'static str,
    pub pos: [f32; 3],
}

/// Three authentic Mafia 1 retail gas stations across Lost Heaven.
pub const RETAIL_GAS_STATIONS: [GasStationSpec; 3] = [
    GasStationSpec {
        name: "Čerpací stanice Works Quarter",
        district: "Works Quarter",
        pos: [-1783.7, -4.9, -212.4],
    },
    GasStationSpec {
        name: "Čerpací stanice Chinatown",
        district: "Chinatown",
        pos: [-1380.7, -6.9, -63.4],
    },
    GasStationSpec {
        name: "Čerpací stanice Hoboken",
        district: "Hoboken",
        pos: [-110.6, 8.5, -135.5],
    },
];

/// Nearest gas station within [`GAS_STATION_INTERACT_RADIUS_M`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasStationProximity {
    pub name: &'static str,
    pub pos: [f32; 3],
    pub distance_m: f32,
}

/// Outcome of attempting to refuel a vehicle at a gas station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefuelOutcome {
    pub refueled: bool,
    pub cost_usd: i32,
    pub toast: String,
}

fn horizontal_dist(a: [f32; 3], b: [f32; 3]) -> Option<f32> {
    if !a[0].is_finite() || !a[2].is_finite() || !b[0].is_finite() || !b[2].is_finite() {
        return None;
    }
    let dist = (b[0] - a[0]).hypot(b[2] - a[2]);
    dist.is_finite().then_some(dist)
}

/// Finds the nearest retail gas station or scene-placed `C_pumper` within
/// [`GAS_STATION_INTERACT_RADIUS_M`] of `pos` (using horizontal XZ distance).
pub fn nearest_gas_station(
    pos: [f32; 3],
    extra_pump_positions: &[[f32; 3]],
) -> Option<GasStationProximity> {
    let mut best: Option<GasStationProximity> = None;

    for station in &RETAIL_GAS_STATIONS {
        if let Some(dist) = horizontal_dist(pos, station.pos) {
            if dist <= GAS_STATION_INTERACT_RADIUS_M
                && best.is_none_or(|current| dist < current.distance_m)
            {
                best = Some(GasStationProximity {
                    name: station.name,
                    pos: station.pos,
                    distance_m: dist,
                });
            }
        }
    }

    for &pump_pos in extra_pump_positions {
        if let Some(dist) = horizontal_dist(pos, pump_pos) {
            if dist <= GAS_STATION_INTERACT_RADIUS_M
                && best.is_none_or(|current| dist < current.distance_m)
            {
                best = Some(GasStationProximity {
                    name: "Čerpací stanice",
                    pos: pump_pos,
                    distance_m: dist,
                });
            }
        }
    }

    best
}

/// Attempts to refuel `fuel` (`0.0..=1.0`) to `1.0`.
///
/// When `charge_cash` is `true` (Freeride), requires and deducts [`GAS_REFUEL_COST_USD`].
pub fn try_refuel_vehicle(fuel: &mut f32, cash_usd: &mut i32, charge_cash: bool) -> RefuelOutcome {
    let current_fuel = if fuel.is_finite() {
        fuel.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if current_fuel >= 0.999 {
        return RefuelOutcome {
            refueled: false,
            cost_usd: 0,
            toast: "Nádrž je již plná.".to_string(),
        };
    }

    let cost = if charge_cash { GAS_REFUEL_COST_USD } else { 0 };
    if charge_cash && *cash_usd < cost {
        return RefuelOutcome {
            refueled: false,
            cost_usd: 0,
            toast: format!("Nedostatek peněz na tankování (${cost})."),
        };
    }

    *fuel = 1.0;
    if charge_cash {
        *cash_usd = cash_usd.saturating_sub(cost);
    }

    let toast = if charge_cash {
        format!("Natankováno do plna (-${cost}).")
    } else {
        "Natankováno do plna.".to_string()
    };

    RefuelOutcome {
        refueled: true,
        cost_usd: cost,
        toast,
    }
}

/// Kind of stationary Lost Heaven city service location (Salieri's Garage,
/// Yellow Pete's Gunshop, or Lucas Bertone's Workshop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityServiceLocationKind {
    SalieriGarage,
    YellowPeteGunshop,
    LucasBertoneWorkshop,
}

/// Proximity and Czech HUD prompt metadata for a Lost Heaven city service anchor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CityServiceProximity {
    pub kind: CityServiceLocationKind,
    pub name: &'static str,
    pub anchor: [f32; 3],
    pub distance_m: f32,
    pub interact_radius_m: f32,
    pub within_range: bool,
    pub prompt_text: &'static str,
}

/// Returns `true` when `pos` is within [`SALIERI_GARAGE_INTERACT_RADIUS_M`] of
/// [`SALIERI_GARAGE_ANCHOR`] (covering Salieri's Bar courtyard and Little Italy spawn).
pub fn is_near_salieri_garage(pos: [f32; 3]) -> bool {
    salieri_garage_proximity(pos).is_some_and(|p| p.within_range)
}

/// Computes horizontal distance and interaction prompt metadata for Salieri's Garage
/// (covering both [`SALIERI_GARAGE_ANCHOR`] and [`SALIERI_LITTLE_ITALY_SPAWN_ANCHOR`]).
pub fn salieri_garage_proximity(pos: [f32; 3]) -> Option<CityServiceProximity> {
    let courtyard_dist = horizontal_dist(pos, SALIERI_GARAGE_ANCHOR)?;
    let spawn_dist =
        horizontal_dist(pos, SALIERI_LITTLE_ITALY_SPAWN_ANCHOR).unwrap_or(f32::INFINITY);
    let within_range = courtyard_dist <= SALIERI_GARAGE_INTERACT_RADIUS_M || spawn_dist <= 10.0;
    Some(CityServiceProximity {
        kind: CityServiceLocationKind::SalieriGarage,
        name: "Salieriho garáž",
        anchor: SALIERI_GARAGE_ANCHOR,
        distance_m: courtyard_dist,
        interact_radius_m: SALIERI_GARAGE_INTERACT_RADIUS_M,
        within_range,
        prompt_text: "[F6] Salieriho garáž",
    })
}

/// Action kind for an entry in Salieri's Garage modal menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SalieriGarageEntryKind {
    SpawnCar {
        model_id: String,
        display_name: String,
        is_prototype: bool,
    },
    ParkCurrentCar,
    RepairCurrentCar,
    Close,
}

/// Single rendered row in Salieri's Garage modal menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SalieriGarageMenuEntry {
    pub label: String,
    pub kind: SalieriGarageEntryKind,
}

/// Persistent state for Salieri's Garage (`stored_cars` up to `25` + UI modal).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SalieriGarageState {
    pub stored_cars: Vec<String>,
    pub modal_open: bool,
    pub selected_index: usize,
}

impl SalieriGarageState {
    /// Creates an empty, closed [`SalieriGarageState`].
    pub const fn new() -> Self {
        Self {
            stored_cars: Vec::new(),
            modal_open: false,
            selected_index: 0,
        }
    }

    /// Parks a vehicle model ID in Salieri's Garage (up to [`MAX_GARAGE_CARS`] = `25`,
    /// deduplicated case-insensitively). Returns `true` if newly added.
    pub fn park_car(&mut self, model_id: &str) -> bool {
        let trimmed = model_id.trim();
        if trimmed.is_empty() || self.stored_cars.len() >= MAX_GARAGE_CARS {
            return false;
        }
        if self
            .stored_cars
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            return false;
        }
        self.stored_cars.push(trimmed.to_string());
        true
    }

    /// Removes the stored vehicle at `index`, returning its model ID if valid.
    pub fn remove_car(&mut self, index: usize) -> Option<String> {
        if index >= self.stored_cars.len() {
            return None;
        }
        let removed = self.stored_cars.remove(index);
        if self.selected_index > 0 && self.selected_index >= self.stored_cars.len() {
            self.selected_index = self.selected_index.saturating_sub(1);
        }
        Some(removed)
    }

    /// Opens the Salieri's Garage modal and resets selection to `0`.
    pub fn open(&mut self) {
        self.modal_open = true;
        self.selected_index = 0;
    }

    /// Closes the Salieri's Garage modal.
    pub fn close(&mut self) {
        self.modal_open = false;
    }

    /// Moves the modal cursor by `delta` with wrap-around across `entry_count`.
    pub fn move_selection(&mut self, delta: i32, entry_count: usize) {
        if entry_count == 0 {
            self.selected_index = 0;
            return;
        }
        let current = (self.selected_index % entry_count) as isize;
        self.selected_index = (current + delta as isize).rem_euclid(entry_count as isize) as usize;
    }

    /// Builds the Czech menu entries combining `stored_cars`, unlocked Freeride Extreme
    /// prototype cars from `extreme_completed_mask`, and garage action buttons.
    pub fn menu_entries(&self, extreme_completed_mask: u32) -> Vec<SalieriGarageMenuEntry> {
        let mut entries = Vec::with_capacity(self.stored_cars.len() + 22);

        for model in &self.stored_cars {
            entries.push(SalieriGarageMenuEntry {
                label: format!("Vůz: {model}"),
                kind: SalieriGarageEntryKind::SpawnCar {
                    model_id: model.clone(),
                    display_name: model.clone(),
                    is_prototype: false,
                },
            });
        }

        for challenge in &EXTREME_CHALLENGES {
            let bit = 1u32.checked_shl(challenge.index as u32).unwrap_or(0);
            if (extreme_completed_mask & bit) == 0 {
                continue;
            }
            if self
                .stored_cars
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(challenge.prototype_model_id))
            {
                continue;
            }
            entries.push(SalieriGarageMenuEntry {
                label: format!("Prototyp: {}", challenge.prototype_car),
                kind: SalieriGarageEntryKind::SpawnCar {
                    model_id: challenge.prototype_model_id.to_string(),
                    display_name: challenge.prototype_car.to_string(),
                    is_prototype: true,
                },
            });
        }

        entries.push(SalieriGarageMenuEntry {
            label: "[Zaparkovat aktuální vůz]".to_string(),
            kind: SalieriGarageEntryKind::ParkCurrentCar,
        });
        entries.push(SalieriGarageMenuEntry {
            label: format!("[Opravit vůz (${GARAGE_REPAIR_COST_USD})]"),
            kind: SalieriGarageEntryKind::RepairCurrentCar,
        });
        entries.push(SalieriGarageMenuEntry {
            label: "[Zavřít]".to_string(),
            kind: SalieriGarageEntryKind::Close,
        });

        entries
    }
}

/// Returns ordered candidate `.4ds` vehicle model paths for a stored Salieri's
/// Garage ID or Freeride Extreme prototype `prototype_model_id` (e.g. `"fordhot"`,
/// `"blackdragon"`, `"mantaprot"`, `"flamer00"`, `"bolt_ace"`).
///
/// Always deduplicates case-insensitively and ends with `"models/fordt00.4ds"` as
/// a guaranteed retail fallback so callers can load a real 3D `.4ds` vehicle cleanly.
pub fn spawn_model_candidates_for_garage_id(model_id: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(6);
    let mut push_unique = |candidate: String| {
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&candidate))
        {
            out.push(candidate);
        }
    };

    let trimmed = model_id.trim().replace('\\', "/");
    if !trimmed.is_empty() {
        let lower = trimmed.to_ascii_lowercase();
        let without_prefix = lower.strip_prefix("models/").unwrap_or(&lower);
        let stem = without_prefix
            .strip_suffix(".4ds")
            .unwrap_or(without_prefix)
            .trim();

        if !stem.is_empty() {
            // Friendly alias mapping for common garage names alongside direct retail stems.
            let mapped_stem = match stem {
                "bolt_ace" | "boltace" | "bolt_ace_coupe" | "bolt_ace_fordor" => Some("fordt"),
                "bolt_model_b" | "boltmodelb" => Some("forda"),
                "bolt_v8" | "boltv8" => Some("fordv8"),
                "schubert_six" | "schubertsix" => Some("chevrolet"),
                "schubert_extra_six" => Some("chev00"),
                "lassiter_v16" | "lassiterv16" => Some("cad_phaeton"),
                "silver_fletcher" => Some("silver"),
                "thor_810" => Some("cord"),
                "celeste_marque" => Some("merc"),
                "bruno_speedster" => Some("alfa"),
                "trautenberg_model_j" => Some("duesenberg"),
                "falconer" => Some("blackha"),
                "guardian_terraplane" => Some("hudson"),
                "ulver_airstream" => Some("chrysler"),
                "wright_coupe" => Some("buick"),
                _ => None,
            };

            let compact = stem.replace(['_', '-', ' '], "");
            let stems: [&str; 3] = [
                stem,
                if compact != stem {
                    compact.as_str()
                } else {
                    ""
                },
                mapped_stem.unwrap_or(""),
            ];

            for s in stems {
                if s.is_empty() {
                    continue;
                }
                if s.ends_with("00") {
                    push_unique(format!("models/{s}.4ds"));
                } else {
                    push_unique(format!("models/{s}00.4ds"));
                    push_unique(format!("models/{s}.4ds"));
                }
            }
        }
    }

    push_unique("models/fordt00.4ds".to_string());
    out
}

/// Returns `true` when `pos` is within [`YELLOW_PETE_INTERACT_RADIUS_M`] of
/// [`YELLOW_PETE_ANCHOR`].
pub fn is_near_yellow_pete(pos: [f32; 3]) -> bool {
    yellow_pete_proximity(pos).is_some_and(|p| p.within_range)
}

/// Computes horizontal distance and interaction prompt metadata for Yellow Pete's Gunshop.
pub fn yellow_pete_proximity(pos: [f32; 3]) -> Option<CityServiceProximity> {
    let dist = horizontal_dist(pos, YELLOW_PETE_ANCHOR)?;
    Some(CityServiceProximity {
        kind: CityServiceLocationKind::YellowPeteGunshop,
        name: "Zbrojnice Yellow Pete",
        anchor: YELLOW_PETE_ANCHOR,
        distance_m: dist,
        interact_radius_m: YELLOW_PETE_INTERACT_RADIUS_M,
        within_range: dist <= YELLOW_PETE_INTERACT_RADIUS_M,
        prompt_text: "[F7] Zbrojnice Yellow Pete",
    })
}

/// Returns `true` when `pos` is within [`LUCAS_BERTONE_INTERACT_RADIUS_M`] of
/// [`LUCAS_BERTONE_ANCHOR`].
pub fn is_near_lucas_bertone(pos: [f32; 3]) -> bool {
    lucas_bertone_proximity(pos).is_some_and(|p| p.within_range)
}

/// Computes horizontal distance and interaction prompt metadata for Lucas Bertone's Workshop
/// beneath Giuliano Bridge.
pub fn lucas_bertone_proximity(pos: [f32; 3]) -> Option<CityServiceProximity> {
    let dist = horizontal_dist(pos, LUCAS_BERTONE_ANCHOR)?;
    Some(CityServiceProximity {
        kind: CityServiceLocationKind::LucasBertoneWorkshop,
        name: "Autoservis Lucase Bertoneho",
        anchor: LUCAS_BERTONE_ANCHOR,
        distance_m: dist,
        interact_radius_m: LUCAS_BERTONE_INTERACT_RADIUS_M,
        within_range: dist <= LUCAS_BERTONE_INTERACT_RADIUS_M,
        prompt_text: LUCAS_BERTONE_PROMPT,
    })
}

/// Authentic Czech service hint spoken/displayed by Lucas Bertone based on how many
/// exotic vehicles Tommy has already stashed in Salieri's Garage.
pub fn lucas_bertone_service_hint(stored_car_count: usize) -> &'static str {
    match stored_car_count {
        0 => "Lucas Bertone: Mám pro tebe tip na Lassiter V16 v Oakwoodu — stav se po práci!",
        1..=3 => "Lucas Bertone: Parádní kus! V Downtownu parkuje Thor 810, kdybys chtěl další.",
        _ => "Lucas Bertone: Královská sbírka, Tommy! Přivez kdykoli jakýkoli vůz na seřízení.",
    }
}

/// Returns the closest interactable city service (Salieri's Garage, Yellow Pete's Gunshop,
/// or Lucas Bertone's Workshop) when `pos` is within its interaction radius, suitable for
/// HUD prompts and host proximity checks.
pub fn nearest_city_service_prompt(pos: [f32; 3]) -> Option<CityServiceProximity> {
    let mut best: Option<CityServiceProximity> = None;
    for candidate in [
        salieri_garage_proximity(pos),
        yellow_pete_proximity(pos),
        lucas_bertone_proximity(pos),
    ]
    .into_iter()
    .flatten()
    {
        if candidate.within_range
            && best.is_none_or(|current| candidate.distance_m < current.distance_m)
        {
            best = Some(candidate);
        }
    }
    best
}

/// Rendered row for Yellow Pete's Gunshop modal menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GunshopMenuEntry {
    pub item_id: u16,
    pub czech_name: &'static str,
    pub price_usd: i32,
    pub label: String,
}

/// Outcome of attempting to buy or refill a weapon at Yellow Pete's Gunshop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GunshopPurchaseOutcome {
    pub bought: bool,
    pub cost_usd: i32,
    pub item_id: u16,
    pub toast: String,
}

/// State for Yellow Pete's Gunshop modal in Hoboken Cinema basement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct YellowPeteGunshopState {
    pub modal_open: bool,
    pub selected_index: usize,
}

impl YellowPeteGunshopState {
    /// Creates a closed [`YellowPeteGunshopState`].
    pub const fn new() -> Self {
        Self {
            modal_open: false,
            selected_index: 0,
        }
    }

    /// Opens Yellow Pete's Gunshop modal and resets selection to `0`.
    pub fn open(&mut self) {
        self.modal_open = true;
        self.selected_index = 0;
    }

    /// Closes Yellow Pete's Gunshop modal.
    pub fn close(&mut self) {
        self.modal_open = false;
    }

    /// Moves the gunshop cursor by `delta` with wrap-around across all 15 weapons.
    pub fn move_selection(&mut self, delta: i32) {
        let count = MAFIA_WEAPON_SPECS.len();
        let current = (self.selected_index % count) as isize;
        self.selected_index = (current + delta as isize).rem_euclid(count as isize) as usize;
    }

    /// Lists all 15 authentic Mafia 1 weapons with Czech names and prices
    /// (free in story mode when `charge_cash == false`, priced in Freeride).
    pub fn menu_entries(&self, charge_cash: bool) -> Vec<GunshopMenuEntry> {
        MAFIA_WEAPON_SPECS
            .iter()
            .map(|spec| {
                let price = if charge_cash { spec.price_usd } else { 0 };
                let label = if charge_cash {
                    format!("{} — ${}", spec.czech_name, price)
                } else {
                    format!("{} — ZDARMA", spec.czech_name)
                };
                GunshopMenuEntry {
                    item_id: spec.item_id,
                    czech_name: spec.czech_name,
                    price_usd: price,
                    label,
                }
            })
            .collect()
    }

    /// Attempts to purchase (or refill ammo for) the weapon at `index` in
    /// [`MAFIA_WEAPON_SPECS`], deducting cash when `charge_cash` is `true` and
    /// equipping the weapon with full ammunition in `loadout`.
    pub fn try_purchase(
        &self,
        index: usize,
        cash_usd: &mut i32,
        charge_cash: bool,
        loadout: &mut WeaponLoadout,
    ) -> GunshopPurchaseOutcome {
        let Some(spec) = MAFIA_WEAPON_SPECS.get(index) else {
            return GunshopPurchaseOutcome {
                bought: false,
                cost_usd: 0,
                item_id: 0,
                toast: "Neplatná položka v obchodě se zbraněmi.".to_string(),
            };
        };

        let cost = if charge_cash { spec.price_usd } else { 0 };
        if charge_cash && *cash_usd < cost {
            return GunshopPurchaseOutcome {
                bought: false,
                cost_usd: 0,
                item_id: spec.item_id,
                toast: format!("Nedostatek peněz na {} (${cost}).", spec.czech_name),
            };
        }

        let already_owned = loadout.is_weapon_unlocked(spec.item_id);
        if charge_cash {
            *cash_usd = cash_usd.saturating_sub(cost);
        }
        loadout.equip_item_id(spec.item_id, true);

        let toast = if already_owned {
            if charge_cash {
                format!("Doplněna munice: {} (-${cost}).", spec.czech_name)
            } else {
                format!("Doplněna munice: {}.", spec.czech_name)
            }
        } else if charge_cash {
            format!("Zakoupeno: {} (-${cost}).", spec.czech_name)
        } else {
            format!("Vybaveno: {}.", spec.czech_name)
        };

        GunshopPurchaseOutcome {
            bought: true,
            cost_usd: cost,
            item_id: spec.item_id,
            toast,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::campaign_missions::EXTREME_CHALLENGE_COUNT;
    use crate::combat_gameplay::{GAMEITEM_MOSIN_NAGANT, GAMEITEM_SAWED_OFF};

    #[test]
    fn gas_station_proximity_and_refuel_rules() {
        assert_eq!(RETAIL_GAS_STATIONS.len(), 3);

        // Near Works Quarter pump -> found.
        let near_wq = nearest_gas_station([-1780.0, -4.9, -210.0], &[])
            .expect("should detect Works Quarter gas station");
        assert!(near_wq.name.contains("Works Quarter"));
        assert!(near_wq.distance_m <= GAS_STATION_INTERACT_RADIUS_M);

        // Far from all retail stations -> None, unless extra pump is placed nearby.
        assert_eq!(nearest_gas_station([500.0, 0.0, 500.0], &[]), None);
        let extra = nearest_gas_station([500.0, 0.0, 500.0], &[[502.0, 0.0, 501.0]])
            .expect("should detect extra scene pump");
        assert!(extra.distance_m < 3.0);

        // Non-finite query safely returns None.
        assert_eq!(nearest_gas_station([f32::NAN, 0.0, 0.0], &[]), None);

        // Refuel with insufficient funds in Freeride -> rejected.
        let mut fuel = 0.35;
        let mut cash = 10;
        let denied = try_refuel_vehicle(&mut fuel, &mut cash, true);
        assert!(!denied.refueled);
        assert_eq!(denied.cost_usd, 0);
        assert!((fuel - 0.35).abs() < 1e-6);
        assert_eq!(cash, 10);

        // Refuel with sufficient funds -> fills to 1.0 and deducts $25.
        cash = 100;
        let ok = try_refuel_vehicle(&mut fuel, &mut cash, true);
        assert!(ok.refueled);
        assert_eq!(ok.cost_usd, GAS_REFUEL_COST_USD);
        assert!((fuel - 1.0).abs() < 1e-6);
        assert_eq!(cash, 75);

        // Already full -> no charge.
        let full = try_refuel_vehicle(&mut fuel, &mut cash, true);
        assert!(!full.refueled);
        assert_eq!(full.cost_usd, 0);
        assert_eq!(cash, 75);

        // Story mode (charge_cash = false) refuels for free even with $0.
        fuel = 0.2;
        cash = 0;
        let free = try_refuel_vehicle(&mut fuel, &mut cash, false);
        assert!(free.refueled);
        assert_eq!(free.cost_usd, 0);
        assert!((fuel - 1.0).abs() < 1e-6);
    }

    #[test]
    fn salieri_garage_park_dedup_capacity_extreme_prototypes_and_remove() {
        assert!(is_near_salieri_garage([-1766.0, -5.0, 27.0]));
        assert!(!is_near_salieri_garage([0.0, 0.0, 0.0]));

        let mut garage = SalieriGarageState::new();
        assert!(!garage.modal_open);
        garage.open();
        assert!(garage.modal_open);

        // Case-insensitive deduplication and empty string rejection.
        assert!(!garage.park_car("   "));
        assert!(garage.park_car("bolt_ace"));
        assert!(!garage.park_car("BOLT_ACE"));
        assert_eq!(garage.stored_cars.len(), 1);

        // Fill up to 25 cars, 26th rejected.
        for idx in 1..MAX_GARAGE_CARS {
            assert!(garage.park_car(&format!("car_{idx:02}")));
        }
        assert_eq!(garage.stored_cars.len(), MAX_GARAGE_CARS);
        assert!(!garage.park_car("overflow_car"));

        // Remove a car and verify count drops.
        assert_eq!(garage.remove_car(0).as_deref(), Some("bolt_ace"));
        assert_eq!(garage.stored_cars.len(), MAX_GARAGE_CARS - 1);
        assert_eq!(garage.remove_car(99), None);

        // Fresh garage + all 19 Extreme challenges unlocked merges all 19 prototype cars.
        let mut proto_garage = SalieriGarageState::new();
        let all_19_mask: u32 = (1u32 << EXTREME_CHALLENGE_COUNT) - 1;
        let entries = proto_garage.menu_entries(all_19_mask);
        let proto_count = entries
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    SalieriGarageEntryKind::SpawnCar {
                        is_prototype: true,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(proto_count, 19);
        assert_eq!(entries.len(), 19 + 3); // 19 prototypes + Park + Repair + Close
        assert_eq!(entries[19].label, "[Zaparkovat aktuální vůz]");
        assert_eq!(entries[20].label, "[Opravit vůz ($50)]");
        assert_eq!(entries[21].label, "[Zavřít]");

        // Selection wraps cleanly.
        proto_garage.move_selection(-1, entries.len());
        assert_eq!(proto_garage.selected_index, entries.len() - 1);
        proto_garage.move_selection(1, entries.len());
        assert_eq!(proto_garage.selected_index, 0);
        proto_garage.close();
        assert!(!proto_garage.modal_open);
    }

    #[test]
    fn yellow_pete_gunshop_lists_all_15_weapons_and_enforces_cash_guard() {
        assert!(is_near_yellow_pete([-156.0, 8.0, -44.0]));
        assert!(!is_near_yellow_pete([0.0, 0.0, 0.0]));

        let mut shop = YellowPeteGunshopState::new();
        shop.open();
        assert!(shop.modal_open);

        let freeride_menu = shop.menu_entries(true);
        assert_eq!(freeride_menu.len(), 15);
        assert!(freeride_menu.iter().all(|e| e.price_usd > 0));

        let story_menu = shop.menu_entries(false);
        assert_eq!(story_menu.len(), 15);
        assert!(story_menu
            .iter()
            .all(|e| e.price_usd == 0 && e.label.contains("ZDARMA")));

        let mosin_idx = MAFIA_WEAPON_SPECS
            .iter()
            .position(|s| s.item_id == GAMEITEM_MOSIN_NAGANT)
            .expect("Mosin-Nagant in table");
        let sawoff_idx = MAFIA_WEAPON_SPECS
            .iter()
            .position(|s| s.item_id == GAMEITEM_SAWED_OFF)
            .expect("Sawed-Off in table");

        let mut loadout = WeaponLoadout::default();
        let mut cash = 100;

        // Insufficient funds for Mosin-Nagant ($380) in Freeride -> blocked.
        let blocked = shop.try_purchase(mosin_idx, &mut cash, true, &mut loadout);
        assert!(!blocked.bought);
        assert_eq!(blocked.cost_usd, 0);
        assert_eq!(cash, 100);
        assert!(!loadout.is_weapon_unlocked(GAMEITEM_MOSIN_NAGANT));

        // Enough funds -> buys Mosin-Nagant, unlocks it, equips with full ammo, deducts $380.
        cash = 500;
        let bought = shop.try_purchase(mosin_idx, &mut cash, true, &mut loadout);
        assert!(bought.bought);
        assert_eq!(bought.cost_usd, 380);
        assert_eq!(bought.item_id, GAMEITEM_MOSIN_NAGANT);
        assert_eq!(cash, 120);
        assert_eq!(loadout.active_item_id(), GAMEITEM_MOSIN_NAGANT);
        assert!(loadout.active_has_scope());
        assert_eq!(loadout.active().loaded, 5);
        assert_eq!(loadout.active().reserve, 30);

        // Story mode (charge_cash = false) grants Sawed-Off for free and refills ammo.
        cash = 0;
        let free_buy = shop.try_purchase(sawoff_idx, &mut cash, false, &mut loadout);
        assert!(free_buy.bought);
        assert_eq!(free_buy.cost_usd, 0);
        assert_eq!(loadout.active_item_id(), GAMEITEM_SAWED_OFF);
        assert!(loadout.active_is_close_range());

        // Consume a shell then re-purchase to refill ammo.
        assert!(loadout.consume_one());
        assert_eq!(loadout.active().loaded, 1);
        let refill = shop.try_purchase(sawoff_idx, &mut cash, false, &mut loadout);
        assert!(refill.bought);
        assert!(refill.toast.contains("Doplněna munice"));
        assert_eq!(loadout.active().loaded, 2);

        shop.move_selection(-1);
        assert_eq!(shop.selected_index, 14);
        shop.close();
        assert!(!shop.modal_open);
    }

    #[test]
    fn m51b_spawn_model_candidates_maps_all_19_extreme_prototypes_and_garage_ids() {
        for challenge in &EXTREME_CHALLENGES {
            let candidates = spawn_model_candidates_for_garage_id(challenge.prototype_model_id);
            assert!(
                !candidates.is_empty(),
                "prototype '{}' must produce candidates",
                challenge.prototype_model_id
            );
            let expected_first = if challenge.prototype_model_id.ends_with("00") {
                format!("models/{}.4ds", challenge.prototype_model_id)
            } else {
                format!("models/{}00.4ds", challenge.prototype_model_id)
            };
            assert_eq!(
                candidates[0], expected_first,
                "first candidate for '{}' should match retail .4ds naming",
                challenge.prototype_model_id
            );
            assert!(
                candidates.iter().any(|c| c == "models/fordt00.4ds"),
                "candidates for '{}' must include models/fordt00.4ds fallback",
                challenge.prototype_model_id
            );
            // Deduplicated case-insensitively.
            let mut uniq = std::collections::HashSet::new();
            for c in &candidates {
                assert!(
                    uniq.insert(c.to_ascii_lowercase()),
                    "duplicate candidate '{c}' for '{}'",
                    challenge.prototype_model_id
                );
            }
        }

        // Standard garage car IDs & aliases.
        let fordhot = spawn_model_candidates_for_garage_id("fordhot");
        assert_eq!(
            fordhot,
            vec![
                "models/fordhot00.4ds",
                "models/fordhot.4ds",
                "models/fordt00.4ds",
            ]
        );

        let flamer = spawn_model_candidates_for_garage_id("flamer00");
        assert_eq!(flamer, vec!["models/flamer00.4ds", "models/fordt00.4ds"]);

        let bolt_ace = spawn_model_candidates_for_garage_id("bolt_ace");
        assert!(bolt_ace.contains(&"models/bolt_ace00.4ds".to_string()));
        assert!(bolt_ace.contains(&"models/fordt00.4ds".to_string()));

        // Already-prefixed / mixed-case input normalizes cleanly.
        let prefixed = spawn_model_candidates_for_garage_id("  MODELS\\MantaProt.4DS ");
        assert_eq!(
            prefixed,
            vec![
                "models/mantaprot00.4ds",
                "models/mantaprot.4ds",
                "models/fordt00.4ds",
            ]
        );

        // Blank input still provides guaranteed retail fallback.
        assert_eq!(
            spawn_model_candidates_for_garage_id("   "),
            vec!["models/fordt00.4ds"]
        );
    }

    #[test]
    fn city_service_proximity_helpers_cover_salieri_courtyard_little_italy_spawn_and_yellow_pete() {
        // Salieri's Bar courtyard anchor -> within range with F6 prompt.
        let courtyard = salieri_garage_proximity(SALIERI_GARAGE_ANCHOR)
            .expect("courtyard proximity must be finite");
        assert!(courtyard.within_range);
        assert!(courtyard.distance_m < 1e-4);
        assert_eq!(courtyard.kind, CityServiceLocationKind::SalieriGarage);
        assert!(courtyard.prompt_text.contains("[F6]"));
        assert!(is_near_salieri_garage(SALIERI_GARAGE_ANCHOR));

        // Little Italy spawn right outside Salieri's Bar -> also covered by is_near_salieri_garage.
        assert!(is_near_salieri_garage(SALIERI_LITTLE_ITALY_SPAWN_ANCHOR));
        let spawn_prompt = nearest_city_service_prompt(SALIERI_LITTLE_ITALY_SPAWN_ANCHOR)
            .expect("Little Italy spawn must report Salieri's Garage prompt");
        assert_eq!(spawn_prompt.kind, CityServiceLocationKind::SalieriGarage);
        assert!(spawn_prompt.within_range);

        // 100 m south of Salieri's Bar -> outside range, reports exact distance.
        let far_south = salieri_garage_proximity([-1768.0, -5.0, -74.0]).unwrap();
        assert!(!far_south.within_range);
        assert!((far_south.distance_m - 100.0).abs() < 1e-3);
        assert!(!is_near_salieri_garage([-1768.0, -5.0, -74.0]));
        assert_eq!(nearest_city_service_prompt([-1768.0, -5.0, -74.0]), None);

        // Yellow Pete's Gunshop in Hoboken -> within range with F7 prompt.
        let pete = yellow_pete_proximity([
            YELLOW_PETE_ANCHOR[0] + 2.0,
            YELLOW_PETE_ANCHOR[1],
            YELLOW_PETE_ANCHOR[2] - 1.5,
        ])
        .expect("Yellow Pete proximity must be finite");
        assert!(pete.within_range);
        assert!(pete.distance_m <= YELLOW_PETE_INTERACT_RADIUS_M);
        assert_eq!(pete.kind, CityServiceLocationKind::YellowPeteGunshop);
        assert!(pete.prompt_text.contains("[F7]"));
        assert_eq!(
            nearest_city_service_prompt(YELLOW_PETE_ANCHOR).map(|p| p.kind),
            Some(CityServiceLocationKind::YellowPeteGunshop)
        );

        // Non-finite positions safely return None / false.
        assert!(!is_near_salieri_garage([f32::NAN, 0.0, 0.0]));
        assert!(!is_near_yellow_pete([0.0, 0.0, f32::INFINITY]));
        assert_eq!(nearest_city_service_prompt([f32::NAN, 0.0, 0.0]), None);
    }

    #[test]
    fn lucas_bertone_workshop_proximity_and_czech_hints() {
        assert!(is_near_lucas_bertone(LUCAS_BERTONE_ANCHOR));
        let near = lucas_bertone_proximity([
            LUCAS_BERTONE_ANCHOR[0] + 4.0,
            LUCAS_BERTONE_ANCHOR[1],
            LUCAS_BERTONE_ANCHOR[2] - 3.0,
        ])
        .expect("finite Lucas Bertone proximity");
        assert!(near.within_range);
        assert!((near.distance_m - 5.0).abs() < 1e-4);
        assert_eq!(near.kind, CityServiceLocationKind::LucasBertoneWorkshop);
        assert!(near.prompt_text.contains("Lucase Bertoneho"));

        let prompt = nearest_city_service_prompt(LUCAS_BERTONE_ANCHOR)
            .expect("Lucas Bertone anchor must produce nearest city service prompt");
        assert_eq!(prompt.kind, CityServiceLocationKind::LucasBertoneWorkshop);

        // Far away -> out of range.
        let far = lucas_bertone_proximity([
            LUCAS_BERTONE_ANCHOR[0] + 40.0,
            LUCAS_BERTONE_ANCHOR[1],
            LUCAS_BERTONE_ANCHOR[2],
        ])
        .unwrap();
        assert!(!far.within_range);
        assert!(!is_near_lucas_bertone([0.0, 0.0, 0.0]));
        assert!(!is_near_lucas_bertone([f32::NAN, 0.0, 0.0]));
        assert_eq!(lucas_bertone_proximity([0.0, 0.0, f32::INFINITY]), None);

        // Distinct Czech hints based on garage progress.
        let h0 = lucas_bertone_service_hint(0);
        let h2 = lucas_bertone_service_hint(2);
        let h5 = lucas_bertone_service_hint(5);
        assert!(h0.contains("Lucas Bertone"));
        assert_ne!(h0, h2);
        assert_ne!(h2, h5);
    }
}
