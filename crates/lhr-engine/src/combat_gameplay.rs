//! Live player combat, weapon feedback, vehicle health/fuel, and hostile
//! pursuer fire simulation.
//!
//! Pure `#![forbid(unsafe_code)]` gameplay module designed to be stepped from
//! the live session loop without external crate dependencies.

#![forbid(unsafe_code)]

use crate::grenade_explosions::ThrowableKind;

/// Default player maximum health (`0..=100`).
pub const DEFAULT_PLAYER_MAX_HEALTH: i32 = 100;
/// Health threshold at or below which the player enters low-HP danger state.
pub const LOW_HP_DANGER_THRESHOLD: i32 = 25;
/// Default vehicle hull integrity (`0.0..=100.0`).
pub const DEFAULT_CAR_HEALTH: f32 = 100.0;
/// Default vehicle fuel fraction (`0.0..=1.0`).
pub const DEFAULT_CAR_FUEL: f32 = 0.85;
/// Muzzle flash visibility duration in milliseconds.
pub const MUZZLE_FLASH_DURATION_MS: u32 = 110;
/// Screen damage flash duration in milliseconds.
pub const DAMAGE_FLASH_DURATION_MS: u32 = 320;
/// Manual weapon reload duration in milliseconds.
pub const RELOAD_DURATION_MS: u32 = 900;

/// Total number of quick-select weapon slots (`1..=6`).
pub const WEAPON_SLOT_COUNT: usize = 6;

/// Weapon slot index for the Colt 1911 pistol (or equipped pistol).
pub const SLOT_COLT_1911: usize = 0;
/// Weapon slot index for the Thompson 1928 submachine gun (or equipped SMG/rifle).
pub const SLOT_THOMPSON_1928: usize = 1;
/// Weapon slot index for the Pump Shotgun (or equipped shotgun).
pub const SLOT_PUMP_SHOTGUN: usize = 2;
/// Weapon slot index for the Baseball Bat (or equipped melee weapon).
pub const SLOT_BASEBALL_BAT: usize = 3;
/// Weapon slot index for the Molotov Cocktail (throwable, hotkey `5`).
pub const SLOT_MOLOTOV: usize = 4;
/// Weapon slot index for the Frag Grenade (throwable, hotkey `6`).
pub const SLOT_GRENADE: usize = 5;
/// Alias for [`SLOT_GRENADE`] (Frag Grenade quick slot).
pub const SLOT_FRAG_GRENADE: usize = SLOT_GRENADE;

/// Retail `tables/predmety.def` item IDs for the 15-weapon Mafia 1 arsenal.
pub const GAMEITEM_KNUCKLEDUSTER: u16 = 2;
pub const GAMEITEM_KNIFE: u16 = 3;
pub const GAMEITEM_BASEBALL_BAT: u16 = 4;
pub const GAMEITEM_MOLOTOV: u16 = 5;
pub const GAMEITEM_COLT_DETECTIVE: u16 = 6;
pub const GAMEITEM_SW_MODEL_27: u16 = 7;
pub const GAMEITEM_SW_MODEL_10: u16 = 8;
pub const GAMEITEM_COLT_1911: u16 = 9;
pub const GAMEITEM_THOMPSON_1928: u16 = 10;
pub const GAMEITEM_PUMP_SHOTGUN: u16 = 11;
pub const GAMEITEM_SAWED_OFF: u16 = 12;
pub const GAMEITEM_SPRINGFIELD: u16 = 13;
pub const GAMEITEM_MOSIN_NAGANT: u16 = 14;
pub const GAMEITEM_FRAG_GRENADE: u16 = 15;
pub const GAMEITEM_CROWBAR: u16 = 25;

/// Default retail item IDs occupying the 6 quick slots `[Pistol, SMG/Rifle, Shotgun, Melee, Molotov, Grenade]`.
pub const DEFAULT_SLOT_ITEM_IDS: [u16; WEAPON_SLOT_COUNT] = [
    GAMEITEM_COLT_1911,
    GAMEITEM_THOMPSON_1928,
    GAMEITEM_PUMP_SHOTGUN,
    GAMEITEM_BASEBALL_BAT,
    GAMEITEM_MOLOTOV,
    GAMEITEM_FRAG_GRENADE,
];

/// Returns the bitmask bit for a retail `predmety.def` weapon `item_id` (`0..32`).
pub const fn weapon_unlock_bit(item_id: u16) -> u32 {
    if item_id < 32 {
        1u32 << item_id
    } else {
        0
    }
}

/// Default bitmask with all 6 starter weapons unlocked (`9, 10, 11, 4, 5, 15`).
pub const DEFAULT_UNLOCKED_WEAPONS_MASK: u32 = weapon_unlock_bit(GAMEITEM_COLT_1911)
    | weapon_unlock_bit(GAMEITEM_THOMPSON_1928)
    | weapon_unlock_bit(GAMEITEM_PUMP_SHOTGUN)
    | weapon_unlock_bit(GAMEITEM_BASEBALL_BAT)
    | weapon_unlock_bit(GAMEITEM_MOLOTOV)
    | weapon_unlock_bit(GAMEITEM_FRAG_GRENADE);

/// Weapon family classification for the 15-weapon Mafia 1 arsenal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MafiaWeaponKind {
    Melee,
    Pistol,
    Smg,
    Shotgun,
    Rifle,
    Thrown,
}

/// Authentic Mafia 1 weapon specification matching retail `tables/predmety.def`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MafiaWeaponSpec {
    pub item_id: u16,
    pub czech_name: &'static str,
    pub hud_label: &'static str,
    pub model_4ds: &'static str,
    pub kind: MafiaWeaponKind,
    pub slot_index: usize,
    pub mag_size: u32,
    pub max_reserve: u32,
    pub damage: i32,
    pub cooldown_ms: u32,
    pub recoil_pitch_rad: f32,
    pub pellets: u8,
    pub spread_rad: f32,
    pub range_m: f32,
    pub price_usd: i32,
    pub close_range: bool,
    pub has_scope: bool,
}

/// Full 15-weapon Mafia 1 retail arsenal table (`tables/predmety.def`).
pub const MAFIA_WEAPON_SPECS: [MafiaWeaponSpec; 15] = [
    MafiaWeaponSpec {
        item_id: GAMEITEM_KNUCKLEDUSTER,
        czech_name: "Boxer",
        hud_label: "BOXER",
        model_4ds: "2boxer.4ds",
        kind: MafiaWeaponKind::Melee,
        slot_index: SLOT_BASEBALL_BAT,
        mag_size: 0,
        max_reserve: 0,
        damage: 28,
        cooldown_ms: 340,
        recoil_pitch_rad: 0.012,
        pellets: 1,
        spread_rad: 0.0,
        range_m: MELEE_FIST_RANGE_M,
        price_usd: 15,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_KNIFE,
        czech_name: "Nůž",
        hud_label: "NŮŽ",
        model_4ds: "2knife.4ds",
        kind: MafiaWeaponKind::Melee,
        slot_index: SLOT_BASEBALL_BAT,
        mag_size: 0,
        max_reserve: 0,
        damage: 38,
        cooldown_ms: 360,
        recoil_pitch_rad: 0.014,
        pellets: 1,
        spread_rad: 0.0,
        range_m: 2.5,
        price_usd: 25,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_BASEBALL_BAT,
        czech_name: "Baseballová pálka",
        hud_label: "BASEBALLKA",
        model_4ds: "2bbat1.4ds",
        kind: MafiaWeaponKind::Melee,
        slot_index: SLOT_BASEBALL_BAT,
        mag_size: 0,
        max_reserve: 0,
        damage: BAT_DAMAGE,
        cooldown_ms: BAT_SWING_COOLDOWN_MS,
        recoil_pitch_rad: BAT_RECOIL_PITCH_RAD,
        pellets: 1,
        spread_rad: 0.0,
        range_m: BAT_MELEE_RANGE_M,
        price_usd: 30,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_CROWBAR,
        czech_name: "Páčidlo",
        hud_label: "PÁČIDLO",
        model_4ds: "2crowbar.4ds",
        kind: MafiaWeaponKind::Melee,
        slot_index: SLOT_BASEBALL_BAT,
        mag_size: 0,
        max_reserve: 0,
        damage: 42,
        cooldown_ms: 400,
        recoil_pitch_rad: 0.015,
        pellets: 1,
        spread_rad: 0.0,
        range_m: 2.7,
        price_usd: 20,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_COLT_DETECTIVE,
        czech_name: "Colt Detective Special",
        hud_label: "COLT DETECTIVE",
        model_4ds: "2coltds.4ds",
        kind: MafiaWeaponKind::Pistol,
        slot_index: SLOT_COLT_1911,
        mag_size: 6,
        max_reserve: 30,
        damage: 30,
        cooldown_ms: 500,
        recoil_pitch_rad: 0.042,
        pellets: 1,
        spread_rad: 0.008,
        range_m: WEAPON_MAX_RANGE_M,
        price_usd: 60,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_SW_MODEL_10,
        czech_name: "S&W Model 10 M&P",
        hud_label: "S&W MODEL 10",
        model_4ds: "2sw10.4ds",
        kind: MafiaWeaponKind::Pistol,
        slot_index: SLOT_COLT_1911,
        mag_size: 6,
        max_reserve: 30,
        damage: 40,
        cooldown_ms: 500,
        recoil_pitch_rad: 0.048,
        pellets: 1,
        spread_rad: 0.006,
        range_m: WEAPON_MAX_RANGE_M,
        price_usd: 80,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_SW_MODEL_27,
        czech_name: "S&W Model 27 Magnum",
        hud_label: "S&W MAGNUM",
        model_4ds: "2sw27.4ds",
        kind: MafiaWeaponKind::Pistol,
        slot_index: SLOT_COLT_1911,
        mag_size: 6,
        max_reserve: 30,
        damage: 75,
        cooldown_ms: 500,
        recoil_pitch_rad: 0.072,
        pellets: 1,
        spread_rad: 0.0045,
        range_m: WEAPON_MAX_RANGE_M,
        price_usd: 140,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_COLT_1911,
        czech_name: "Colt 1911",
        hud_label: "COLT 1911",
        model_4ds: "2c1911.4ds",
        kind: MafiaWeaponKind::Pistol,
        slot_index: SLOT_COLT_1911,
        mag_size: 7,
        max_reserve: 35,
        damage: COLT_DAMAGE,
        cooldown_ms: COLT_FIRE_COOLDOWN_MS,
        recoil_pitch_rad: COLT_RECOIL_PITCH_RAD,
        pellets: 1,
        spread_rad: 0.005,
        range_m: WEAPON_MAX_RANGE_M,
        price_usd: 110,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_THOMPSON_1928,
        czech_name: "Thompson 1928",
        hud_label: "THOMPSON 1928",
        model_4ds: "2tommy.4ds",
        kind: MafiaWeaponKind::Smg,
        slot_index: SLOT_THOMPSON_1928,
        mag_size: 50,
        max_reserve: 200,
        damage: THOMPSON_DAMAGE,
        cooldown_ms: THOMPSON_FIRE_COOLDOWN_MS,
        recoil_pitch_rad: THOMPSON_RECOIL_PITCH_RAD,
        pellets: 1,
        spread_rad: 0.012,
        range_m: WEAPON_MAX_RANGE_M,
        price_usd: 280,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_PUMP_SHOTGUN,
        czech_name: "Pumpovací brokovnice",
        hud_label: "PUMP SHOTGUN",
        model_4ds: "2shotgun.4ds",
        kind: MafiaWeaponKind::Shotgun,
        slot_index: SLOT_PUMP_SHOTGUN,
        mag_size: 8,
        max_reserve: 32,
        damage: SHOTGUN_DAMAGE,
        cooldown_ms: SHOTGUN_FIRE_COOLDOWN_MS,
        recoil_pitch_rad: SHOTGUN_RECOIL_PITCH_RAD,
        pellets: 5,
        spread_rad: 0.042,
        range_m: SHOTGUN_MAX_RANGE_M,
        price_usd: 220,
        close_range: true,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_SAWED_OFF,
        czech_name: "Upilovaná brokovnice",
        hud_label: "SAWED-OFF",
        model_4ds: "2sawoff2.4ds",
        kind: MafiaWeaponKind::Shotgun,
        slot_index: SLOT_PUMP_SHOTGUN,
        mag_size: 2,
        max_reserve: 30,
        damage: 75,
        cooldown_ms: 220,
        recoil_pitch_rad: 0.080,
        pellets: 6,
        spread_rad: 0.072,
        range_m: 20.0,
        price_usd: 240,
        close_range: true,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_SPRINGFIELD,
        czech_name: "US Rifle M1903 Springfield",
        hud_label: "SPRINGFIELD",
        model_4ds: "2m1903.4ds",
        kind: MafiaWeaponKind::Rifle,
        slot_index: SLOT_THOMPSON_1928,
        mag_size: 5,
        max_reserve: 30,
        damage: 80,
        cooldown_ms: 950,
        recoil_pitch_rad: 0.075,
        pellets: 1,
        spread_rad: 0.0018,
        range_m: 120.0,
        price_usd: 300,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_MOSIN_NAGANT,
        czech_name: "Mosin-Nagant 1891/30",
        hud_label: "MOSIN-NAGANT",
        model_4ds: "2mosin.4ds",
        kind: MafiaWeaponKind::Rifle,
        slot_index: SLOT_THOMPSON_1928,
        mag_size: 5,
        max_reserve: 30,
        damage: 100,
        cooldown_ms: 1050,
        recoil_pitch_rad: 0.085,
        pellets: 1,
        spread_rad: 0.0012,
        range_m: 140.0,
        price_usd: 380,
        close_range: false,
        has_scope: true,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_MOLOTOV,
        czech_name: "Molotovův koktejl",
        hud_label: MOLOTOV_LABEL,
        model_4ds: "2mol.4ds",
        kind: MafiaWeaponKind::Thrown,
        slot_index: SLOT_MOLOTOV,
        mag_size: MOLOTOV_INITIAL_AMMO,
        max_reserve: 0,
        damage: 0,
        cooldown_ms: MOLOTOV_COOLDOWN_MS,
        recoil_pitch_rad: THROW_RECOIL_PITCH_RAD,
        pellets: 1,
        spread_rad: 0.0,
        range_m: 25.0,
        price_usd: 40,
        close_range: false,
        has_scope: false,
    },
    MafiaWeaponSpec {
        item_id: GAMEITEM_FRAG_GRENADE,
        czech_name: "Granát",
        hud_label: GRENADE_LABEL,
        model_4ds: "2grenade.4ds",
        kind: MafiaWeaponKind::Thrown,
        slot_index: SLOT_GRENADE,
        mag_size: GRENADE_INITIAL_AMMO,
        max_reserve: 0,
        damage: 0,
        cooldown_ms: GRENADE_COOLDOWN_MS,
        recoil_pitch_rad: THROW_RECOIL_PITCH_RAD,
        pellets: 1,
        spread_rad: 0.0,
        range_m: 25.0,
        price_usd: 60,
        close_range: false,
        has_scope: false,
    },
];

/// Look up an authentic Mafia 1 weapon spec by retail `tables/predmety.def` `item_id`.
pub fn mafia_weapon_spec(item_id: u16) -> Option<&'static MafiaWeaponSpec> {
    MAFIA_WEAPON_SPECS
        .iter()
        .find(|spec| spec.item_id == item_id)
}

/// Look up an authentic Mafia 1 weapon spec by `item_id`, falling back to Colt 1911
/// (`GAMEITEM_COLT_1911`) if `item_id` is unknown.
pub fn weapon_spec_for_item_id(item_id: u16) -> &'static MafiaWeaponSpec {
    mafia_weapon_spec(item_id).unwrap_or(&MAFIA_WEAPON_SPECS[7])
}

/// Returns the default retail `tables/predmety.def` `item_id` for a 0-based quick slot (`0..6`).
pub const fn default_item_id_for_slot(slot: usize) -> u16 {
    if slot < DEFAULT_SLOT_ITEM_IDS.len() {
        DEFAULT_SLOT_ITEM_IDS[slot]
    } else {
        GAMEITEM_COLT_1911
    }
}

/// Returns the index (`0..15`) of `item_id` inside [`MAFIA_WEAPON_SPECS`].
pub fn mafia_weapon_spec_index(item_id: u16) -> Option<usize> {
    MAFIA_WEAPON_SPECS
        .iter()
        .position(|spec| spec.item_id == item_id)
}

/// 1-based hotkey weapon slot for the Colt 1911 pistol.
pub const WEAPON_SLOT_COLT_1911: u8 = 1;
/// 1-based hotkey weapon slot for the Thompson 1928 submachine gun.
pub const WEAPON_SLOT_THOMPSON_1928: u8 = 2;
/// 1-based hotkey weapon slot for the Pump Shotgun.
pub const WEAPON_SLOT_PUMP_SHOTGUN: u8 = 3;
/// 1-based hotkey weapon slot for the Baseball Bat.
pub const WEAPON_SLOT_BASEBALL_BAT: u8 = 4;
/// 1-based hotkey weapon slot for the Molotov Cocktail.
pub const WEAPON_SLOT_MOLOTOV: u8 = 5;
/// 1-based hotkey weapon slot for the Frag Grenade.
pub const WEAPON_SLOT_GRENADE: u8 = 6;

/// Starting Molotov cocktail count.
pub const MOLOTOV_INITIAL_AMMO: u32 = 4;
/// Maximum Molotov cocktail carry capacity.
pub const MOLOTOV_MAX_AMMO: u32 = 8;
/// Authentic Czech HUD label for Molotov cocktail.
pub const MOLOTOV_LABEL: &str = "MOLOTOV";
/// Throw cooldown for the Molotov cocktail in milliseconds.
pub const MOLOTOV_COOLDOWN_MS: u32 = 650;

/// Starting Frag Grenade count.
pub const GRENADE_INITIAL_AMMO: u32 = 3;
/// Maximum Frag Grenade carry capacity.
pub const GRENADE_MAX_AMMO: u32 = 6;
/// Authentic Czech HUD label for Frag Grenade.
pub const GRENADE_LABEL: &str = "GRANÁT";
/// Throw cooldown for the Frag Grenade in milliseconds.
pub const GRENADE_COOLDOWN_MS: u32 = 750;
/// Subtle camera recoil kick (radians) when throwing a Molotov or grenade.
pub const THROW_RECOIL_PITCH_RAD: f32 = 0.018;

/// Squared close-range knockdown threshold (`5.0 m`) for `ITEMF_CLOSE_RANGE`
/// (`mafia-re/game/actors/C_human.cpp:3885`).
pub const CLOSE_RANGE_KNOCKDOWN_DIST_SQ: f32 = 25.0;
/// Squared close-range instant-lethal threshold (`3.0 m`) for `ITEMF_CLOSE_RANGE`
/// (`mafia-re/game/actors/C_human.cpp:3888`).
pub const CLOSE_RANGE_LETHAL_DIST_SQ: f32 = 9.0;
/// Instant-lethal damage floor (`energy = 0.0`) for point-blank close-range shotgun hits.
pub const CLOSE_RANGE_INSTANT_LETHAL_DAMAGE: f32 = 100.0;

/// Fire cooldown for the Colt 1911 in milliseconds.
pub const COLT_FIRE_COOLDOWN_MS: u32 = 240;
/// Fire cooldown for the Thompson 1928 in milliseconds.
pub const THOMPSON_FIRE_COOLDOWN_MS: u32 = 90;
/// Fire cooldown for the Pump Shotgun in milliseconds.
pub const SHOTGUN_FIRE_COOLDOWN_MS: u32 = 650;
/// Swing cooldown for the Baseball Bat in milliseconds.
pub const BAT_SWING_COOLDOWN_MS: u32 = 420;
/// Upward camera recoil kick (radians) for the Colt 1911.
pub const COLT_RECOIL_PITCH_RAD: f32 = 0.045;
/// Upward camera recoil kick (radians) for the Thompson 1928.
pub const THOMPSON_RECOIL_PITCH_RAD: f32 = 0.022;
/// Upward camera recoil kick (radians) for the Pump Shotgun.
pub const SHOTGUN_RECOIL_PITCH_RAD: f32 = 0.065;
/// Subtle camera recoil kick (radians) for a Baseball Bat swing.
pub const BAT_RECOIL_PITCH_RAD: f32 = 0.015;
/// Per-shot hit damage for the Colt 1911.
pub const COLT_DAMAGE: i32 = 40;
/// Per-shot hit damage for the Thompson 1928.
pub const THOMPSON_DAMAGE: i32 = 25;
/// Per-shot hit damage for the Pump Shotgun.
pub const SHOTGUN_DAMAGE: i32 = 65;
/// Per-swing hit damage for the Baseball Bat.
pub const BAT_DAMAGE: i32 = 45;
/// Maximum horizontal firearm hitscan range in meters.
pub const WEAPON_MAX_RANGE_M: f32 = 75.0;
/// Maximum horizontal hitscan range in meters for the Pump Shotgun.
pub const SHOTGUN_MAX_RANGE_M: f32 = 28.0;
/// Maximum horizontal melee reach in meters for the Baseball Bat.
pub const BAT_MELEE_RANGE_M: f32 = 2.8;
/// Duration in milliseconds of a melee swing animation / feedback window.
pub const MELEE_SWING_DURATION_MS: u32 = 380;

/// Cooldown in milliseconds for an unarmed punch.
pub const MELEE_FIST_COOLDOWN_MS: u32 = 350;
/// Hit damage for an unarmed punch.
pub const MELEE_FIST_DAMAGE: i32 = 20;
/// Maximum horizontal melee reach in meters for an unarmed punch.
pub const MELEE_FIST_RANGE_M: f32 = 2.4;

/// Returns `true` if `slot` is a melee weapon slot (does not consume ammo).
pub const fn is_melee_slot(slot: usize) -> bool {
    slot == SLOT_BASEBALL_BAT
}

/// Returns `true` if `slot` is a throwable weapon slot (Molotov or Frag Grenade).
pub const fn is_throwable_slot(slot: usize) -> bool {
    slot == SLOT_MOLOTOV || slot == SLOT_GRENADE
}

/// Maps a 0-based throwable weapon slot (`SLOT_MOLOTOV` or `SLOT_GRENADE`) to its
/// [`ThrowableKind`].
pub const fn throwable_kind_for_slot(slot: usize) -> Option<ThrowableKind> {
    match slot {
        SLOT_MOLOTOV => Some(ThrowableKind::Molotov),
        SLOT_GRENADE => Some(ThrowableKind::FragGrenade),
        _ => None,
    }
}

/// Authentic `C_human::Hit(HIT_SHOT)` hit-location classification
/// (`mafia-re/game/actors/C_human.cpp:3854-3874`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitBodyPart {
    Head,
    Body,
    Leg,
    Arm,
}

impl HitBodyPart {
    /// Authentic `C_human::Hit(HIT_SHOT)` body-part damage multiplier:
    /// `Head = 1.5`, `Body = 1.0`, `Leg = 0.5`, `Arm = 0.3`.
    pub const fn damage_multiplier(self) -> f32 {
        match self {
            Self::Head => 1.5,
            Self::Body => 1.0,
            Self::Leg => 0.5,
            Self::Arm => 0.3,
        }
    }
}

/// Default standing human height (meters) for 3D vertical capsule/cylinder hit tests.
pub const DEFAULT_TARGET_HEIGHT_M: f32 = 1.80;

/// Vertical 3D body-zone classification returned by [`ray_hit_test_3d`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitZone {
    /// Top 20% of target height (`[0.80 * height, height]`).
    Head,
    /// Middle 40% of target height (`[0.40 * height, 0.80 * height)`).
    Body,
    /// Bottom 40% of target height (`[0.0, 0.40 * height)`).
    Legs,
}

impl HitZone {
    /// Convert a 3D vertical hit zone to [`HitBodyPart`].
    pub const fn to_body_part(self) -> HitBodyPart {
        match self {
            Self::Head => HitBodyPart::Head,
            Self::Body => HitBodyPart::Body,
            Self::Legs => HitBodyPart::Leg,
        }
    }

    /// Authentic Mafia 1 damage multiplier (`Head = 1.5`, `Body = 1.0`, `Legs = 0.5`).
    pub const fn damage_multiplier(self) -> f32 {
        self.to_body_part().damage_multiplier()
    }
}

/// Classify a 3D world intersection height `hit_y` against a vertical target span
/// `[target_feet_y, target_feet_y + height]` into `Head` (top 20%), `Body` (middle 40%),
/// or `Legs` (bottom 40%). Returns `None` if `hit_y` lies outside the vertical span.
pub fn classify_hit_zone_3d(hit_y: f32, target_feet_y: f32, height: f32) -> Option<HitZone> {
    if !hit_y.is_finite() || !target_feet_y.is_finite() || !height.is_finite() || height <= 0.0 {
        return None;
    }
    let rel_y = hit_y - target_feet_y;
    if !rel_y.is_finite() || rel_y < -1e-4 || rel_y > height + 1e-4 {
        return None;
    }
    let frac = (rel_y / height).clamp(0.0, 1.0);
    if frac >= 0.80 {
        Some(HitZone::Head)
    } else if frac >= 0.40 {
        Some(HitZone::Body)
    } else {
        Some(HitZone::Legs)
    }
}

/// True 3D ray-vs-vertical-cylinder hit test against a target standing at `target_feet_pos`
/// spanning `[target_feet_pos[1], target_feet_pos[1] + height]` with horizontal `radius`.
///
/// Returns `Some((distance_m, hit_zone))` at the closest 3D entry point within `0.0..=max_range`,
/// classifying `Head` (top 20%), `Body` (middle 40%), and `Legs` (bottom 40%) from the actual
/// 3D intersection height `hit_y - target_feet_pos[1]`.
pub fn ray_hit_test_3d(
    origin: [f32; 3],
    dir: [f32; 3],
    target_feet_pos: [f32; 3],
    height: f32,
    radius: f32,
    max_range: f32,
) -> Option<(f32, HitZone)> {
    if !origin.iter().all(|v| v.is_finite())
        || !dir.iter().all(|v| v.is_finite())
        || !target_feet_pos.iter().all(|v| v.is_finite())
        || !height.is_finite()
        || height <= 0.0
        || !radius.is_finite()
        || radius <= 0.0
        || !max_range.is_finite()
        || max_range <= 0.0
    {
        return None;
    }

    let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return None;
    }
    let inv_len = 1.0 / len_sq.sqrt();
    let dx = dir[0] * inv_len;
    let dy = dir[1] * inv_len;
    let dz = dir[2] * inv_len;

    let ox = origin[0] - target_feet_pos[0];
    let oy = origin[1] - target_feet_pos[1];
    let oz = origin[2] - target_feet_pos[2];

    // 1. Horizontal (XZ) infinite cylinder intersection: (ox + t*dx)^2 + (oz + t*dz)^2 <= r^2.
    let a = dx * dx + dz * dz;
    let c = ox * ox + oz * oz - radius * radius;
    let (t_xz_min, t_xz_max) = if a < 1e-10 {
        if c > 0.0 {
            return None;
        }
        (f32::NEG_INFINITY, f32::INFINITY)
    } else {
        let half_b = ox * dx + oz * dz;
        let disc = half_b * half_b - a * c;
        if !disc.is_finite() || disc < 0.0 {
            return None;
        }
        let sqrt_disc = disc.sqrt();
        ((-half_b - sqrt_disc) / a, (-half_b + sqrt_disc) / a)
    };

    // 2. Vertical (Y) slab intersection: 0.0 <= oy + t*dy <= height.
    let (t_y_min, t_y_max) = if dy.abs() < 1e-10 {
        if oy < 0.0 || oy > height {
            return None;
        }
        (f32::NEG_INFINITY, f32::INFINITY)
    } else {
        let t0 = -oy / dy;
        let t1 = (height - oy) / dy;
        (t0.min(t1), t0.max(t1))
    };

    // 3. Combine slab intervals against [0.0, max_range].
    let t_near = t_xz_min.max(t_y_min).max(0.0);
    let t_far = t_xz_max.min(t_y_max).min(max_range);
    if !t_near.is_finite() || !t_far.is_finite() || t_near > t_far {
        return None;
    }

    let hit_y = origin[1] + dy * t_near;
    let zone = classify_hit_zone_3d(hit_y, target_feet_pos[1], height)?;
    Some((t_near, zone))
}

/// Build a unit 3D camera direction vector from yaw and pitch radians matching
/// Mafia's pitch sign convention (`pitch < 0` aims up, `pitch > 0` aims down).
pub fn cam_dir_from_yaw_pitch(yaw_rad: f32, pitch_rad: f32) -> [f32; 3] {
    let yaw = if yaw_rad.is_finite() { yaw_rad } else { 0.0 };
    let pitch = if pitch_rad.is_finite() {
        pitch_rad.clamp(-1.55, 1.55)
    } else {
        0.0
    };
    let (sin_y, cos_y) = yaw.sin_cos();
    let (sin_p, cos_p) = pitch.sin_cos();
    [sin_y * cos_p, -sin_p, cos_y * cos_p]
}

/// Deterministic LCG hash for reproducible ballistic spread perturbation.
pub const fn ballistic_hash_u32(seed: u32) -> u32 {
    seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223)
}

/// Computes deterministic angular ballistic spread `(yaw_offset_rad, pitch_offset_rad)`
/// scaled by the weapon's base `spread_rad` plus dynamic `crosshair_spread` bloom.
///
/// For multi-pellet weapons (`spec.pellets > 1`), pellet `0` stays tight near center
/// while pellets `1..pellets` fan out evenly around the 360° cone with deterministic jitter.
pub fn compute_ballistic_spread_offsets(
    item_id: u16,
    crosshair_spread: f32,
    shot_seq: u32,
    pellet_index: u8,
) -> (f32, f32) {
    let spec = weapon_spec_for_item_id(item_id);
    let bloom = if crosshair_spread.is_finite() {
        crosshair_spread.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let total_spread = spec.spread_rad + bloom * 0.035;
    if !total_spread.is_finite() || total_spread <= 1e-6 {
        return (0.0, 0.0);
    }

    let seed = (shot_seq.wrapping_mul(0x9E37_79B9))
        ^ (u32::from(item_id).wrapping_mul(0x85EB_CA6B))
        ^ (u32::from(pellet_index).wrapping_mul(0xC2B2_AE35));
    let h1 = ballistic_hash_u32(seed);
    let h2 = ballistic_hash_u32(h1);
    let u1 = ((h1 >> 8) as f32) * (1.0 / 16_777_216.0);
    let u2 = ((h2 >> 8) as f32) * (1.0 / 16_777_216.0);

    let pellets = spec.pellets.max(1);
    if pellets > 1 {
        let (angle, radius_frac) = if pellet_index == 0 {
            // Keep center pellet tight near dead-center so aimed close-range shots reliably connect.
            (u1 * std::f32::consts::TAU, u2 * 0.22)
        } else {
            let ring_count = (pellets - 1) as f32;
            let sector = std::f32::consts::TAU / ring_count;
            let base_angle = f32::from(pellet_index - 1) * sector;
            let jitter_angle = (u1 - 0.5) * sector * 0.35;
            let radius = 0.50 + u2 * 0.50;
            (base_angle + jitter_angle, radius)
        };
        let (sa, ca) = angle.sin_cos();
        let r = total_spread * radius_frac;
        (r * ca, r * sa)
    } else {
        let angle = u1 * std::f32::consts::TAU;
        // Square-root radial bias keeps hits concentrated near center of the cone.
        let r = total_spread * u2.sqrt() * 0.75;
        let (sa, ca) = angle.sin_cos();
        (r * ca, r * sa)
    }
}

/// Applies `(yaw_offset_rad, pitch_offset_rad)` angular spread around a unit 3D aim direction.
pub fn apply_spread_to_direction(
    dir: [f32; 3],
    yaw_offset_rad: f32,
    pitch_offset_rad: f32,
) -> [f32; 3] {
    if !dir.iter().all(|v| v.is_finite()) {
        return [0.0, 0.0, 1.0];
    }
    let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
    if !len_sq.is_finite() || len_sq < 1e-10 {
        return [0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    let fwd = [dir[0] * inv, dir[1] * inv, dir[2] * inv];
    let yaw_off = if yaw_offset_rad.is_finite() {
        yaw_offset_rad.clamp(-0.6, 0.6)
    } else {
        0.0
    };
    let pitch_off = if pitch_offset_rad.is_finite() {
        pitch_offset_rad.clamp(-0.6, 0.6)
    } else {
        0.0
    };
    if yaw_off.abs() < 1e-7 && pitch_off.abs() < 1e-7 {
        return fwd;
    }

    // Orthonormal right/up basis around `fwd`.
    let ref_up = if fwd[1].abs() < 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let rx = ref_up[1] * fwd[2] - ref_up[2] * fwd[1];
    let ry = ref_up[2] * fwd[0] - ref_up[0] * fwd[2];
    let rz = ref_up[0] * fwd[1] - ref_up[1] * fwd[0];
    let r_len = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-6);
    let right = [rx / r_len, ry / r_len, rz / r_len];

    let ux = fwd[1] * right[2] - fwd[2] * right[1];
    let uy = fwd[2] * right[0] - fwd[0] * right[2];
    let uz = fwd[0] * right[1] - fwd[1] * right[0];
    let u_len = (ux * ux + uy * uy + uz * uz).sqrt().max(1e-6);
    let up = [ux / u_len, uy / u_len, uz / u_len];

    let ty = yaw_off.tan();
    let tp = pitch_off.tan();
    let px = fwd[0] + right[0] * ty + up[0] * tp;
    let py = fwd[1] + right[1] * ty + up[1] * tp;
    let pz = fwd[2] + right[2] * ty + up[2] * tp;
    let p_len = (px * px + py * py + pz * pz).sqrt();
    if p_len.is_finite() && p_len > 1e-6 {
        [px / p_len, py / p_len, pz / p_len]
    } else {
        fwd
    }
}

/// Generates all outgoing 3D unit ray directions for one discharge of `item_id`
/// (`1` ray for pistols/SMGs/rifles, `5` rays for Pump Shotgun, `6` rays for Sawed-Off).
pub fn generate_pellet_directions(
    item_id: u16,
    base_dir: [f32; 3],
    crosshair_spread: f32,
    shot_seq: u32,
) -> Vec<[f32; 3]> {
    let pellets = weapon_spec_for_item_id(item_id).pellets.max(1);
    let mut dirs = Vec::with_capacity(usize::from(pellets));
    for p in 0..pellets {
        let (yaw_off, pitch_off) =
            compute_ballistic_spread_offsets(item_id, crosshair_spread, shot_seq, p);
        dirs.push(apply_spread_to_direction(base_dir, yaw_off, pitch_off));
    }
    dirs
}

/// Computes the integer damage dealt when `pellets_hit` out of `total_pellets` connect
/// on a single target (full `total_damage` when all pellets connect, proportional share otherwise).
pub fn pellet_damage_share(total_damage: i32, pellets_hit: u8, total_pellets: u8) -> i32 {
    if total_damage <= 0 || pellets_hit == 0 {
        return 0;
    }
    let total = i32::from(total_pellets.max(1));
    let hit = i32::from(pellets_hit).min(total);
    if hit >= total {
        total_damage
    } else {
        ((total_damage * hit) / total).max(1)
    }
}

/// Computes authentic `C_human::Hit(HIT_SHOT)` shot damage and knockdown state
/// (`mafia-re/game/actors/C_human.cpp:3854-3891`) with an explicit `close_range`
/// (`ITEMF_CLOSE_RANGE`) flag covering both Pump Shotgun and Sawed-Off Shotgun.
pub fn compute_authentic_shot_damage_ex(
    close_range: bool,
    base_damage: f32,
    part: HitBodyPart,
    distance_m: f32,
) -> (f32, bool) {
    if !base_damage.is_finite() || base_damage <= 0.0 {
        return (0.0, false);
    }

    let mut damage = base_damage * part.damage_multiplier();
    let mut knockdown = false;

    if close_range && distance_m.is_finite() && distance_m >= 0.0 {
        let dist_sq = distance_m * distance_m;
        if dist_sq < CLOSE_RANGE_KNOCKDOWN_DIST_SQ {
            knockdown = true;
            if dist_sq < CLOSE_RANGE_LETHAL_DIST_SQ {
                damage = damage.max(CLOSE_RANGE_INSTANT_LETHAL_DAMAGE);
            }
        }
    }

    (damage, knockdown)
}

/// Computes authentic `C_human::Hit(HIT_SHOT)` shot damage and knockdown state
/// using a retail `tables/predmety.def` `item_id` (both `GAMEITEM_PUMP_SHOTGUN`
/// and `GAMEITEM_SAWED_OFF` carry `close_range = true`).
pub fn compute_authentic_shot_damage_for_item(
    item_id: u16,
    base_damage: f32,
    part: HitBodyPart,
    distance_m: f32,
) -> (f32, bool) {
    let close_range = mafia_weapon_spec(item_id).is_some_and(|spec| spec.close_range);
    compute_authentic_shot_damage_ex(close_range, base_damage, part, distance_m)
}

/// Computes authentic `C_human::Hit(HIT_SHOT)` shot damage and knockdown state
/// (`mafia-re/game/actors/C_human.cpp:3854-3891`).
///
/// - Applies [`HitBodyPart::damage_multiplier`].
/// - For `SLOT_PUMP_SHOTGUN` (`ITEMF_CLOSE_RANGE`, Pump Shotgun & Sawed-Off Shotgun):
///   - `dist² < 25.0` (`< 5.0 m`): knocks the target down (`knockdown = true`).
///   - `dist² < 9.0` (`< 3.0 m`): instant lethal (`energy = 0.0`, damage floored at `100.0`).
pub fn compute_authentic_shot_damage(
    weapon_slot: usize,
    base_damage: f32,
    part: HitBodyPart,
    distance_m: f32,
) -> (f32, bool) {
    compute_authentic_shot_damage_ex(
        weapon_slot == SLOT_PUMP_SHOTGUN,
        base_damage,
        part,
        distance_m,
    )
}

/// Single weapon slot entry in [`WeaponLoadout`] covering firearms, melee, and throwables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponLoadoutSlot {
    pub label: &'static str,
    pub loaded: u32,
    pub reserve: u32,
    pub max_ammo: u32,
    pub cooldown_ms: u32,
}

/// Six-slot player weapon loadout supporting keys `1..=6` (Colt 1911, Thompson 1928,
/// Pump Shotgun, Baseball Bat, Molotov Cocktail, and Frag Grenade) plus full 15-weapon
/// Mafia 1 arsenal tracking (`slot_item_ids` and `unlocked_weapons_mask`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponLoadout {
    pub slots: [WeaponLoadoutSlot; WEAPON_SLOT_COUNT],
    pub slot_item_ids: [u16; WEAPON_SLOT_COUNT],
    pub unlocked_weapons_mask: u32,
    /// Per-item `(loaded, reserve)` ammo indexed by [`MAFIA_WEAPON_SPECS`] position,
    /// preserving remaining ammunition when cycling between same-slot weapons.
    pub item_ammo: [Option<(u16, u16)>; 15],
    pub active_slot: usize,
    pub holstered: bool,
}

impl Default for WeaponLoadout {
    fn default() -> Self {
        Self {
            slots: [
                WeaponLoadoutSlot {
                    label: "COLT 1911",
                    loaded: 7,
                    reserve: 42,
                    max_ammo: 49,
                    cooldown_ms: COLT_FIRE_COOLDOWN_MS,
                },
                WeaponLoadoutSlot {
                    label: "THOMPSON 1928",
                    loaded: 50,
                    reserve: 150,
                    max_ammo: 200,
                    cooldown_ms: THOMPSON_FIRE_COOLDOWN_MS,
                },
                WeaponLoadoutSlot {
                    label: "PUMP SHOTGUN",
                    loaded: 8,
                    reserve: 32,
                    max_ammo: 40,
                    cooldown_ms: SHOTGUN_FIRE_COOLDOWN_MS,
                },
                WeaponLoadoutSlot {
                    label: "BASEBALLKA",
                    loaded: 0,
                    reserve: 0,
                    max_ammo: 0,
                    cooldown_ms: BAT_SWING_COOLDOWN_MS,
                },
                WeaponLoadoutSlot {
                    label: MOLOTOV_LABEL,
                    loaded: MOLOTOV_INITIAL_AMMO,
                    reserve: 0,
                    max_ammo: MOLOTOV_MAX_AMMO,
                    cooldown_ms: MOLOTOV_COOLDOWN_MS,
                },
                WeaponLoadoutSlot {
                    label: GRENADE_LABEL,
                    loaded: GRENADE_INITIAL_AMMO,
                    reserve: 0,
                    max_ammo: GRENADE_MAX_AMMO,
                    cooldown_ms: GRENADE_COOLDOWN_MS,
                },
            ],
            slot_item_ids: DEFAULT_SLOT_ITEM_IDS,
            unlocked_weapons_mask: DEFAULT_UNLOCKED_WEAPONS_MASK,
            item_ammo: [None; 15],
            active_slot: SLOT_COLT_1911,
            holstered: true,
        }
    }
}

impl WeaponLoadout {
    /// Returns the currently selected weapon slot descriptor.
    pub fn active(&self) -> &WeaponLoadoutSlot {
        let idx = self.active_slot.min(self.slots.len() - 1);
        &self.slots[idx]
    }

    /// Returns the retail `tables/predmety.def` `item_id` of the active slot.
    pub fn active_item_id(&self) -> u16 {
        let idx = self.active_slot.min(self.slot_item_ids.len() - 1);
        self.slot_item_ids[idx]
    }

    /// Returns the [`MafiaWeaponSpec`] for the currently active slot, if known.
    pub fn active_spec(&self) -> Option<&'static MafiaWeaponSpec> {
        mafia_weapon_spec(self.active_item_id())
    }

    /// Returns `true` when the active weapon has an optical scope (Mosin-Nagant 1891/30).
    pub fn active_has_scope(&self) -> bool {
        self.active_spec().is_some_and(|spec| spec.has_scope)
    }

    /// Returns `true` when the active weapon is a rifle (Springfield or Mosin-Nagant).
    pub fn active_is_rifle(&self) -> bool {
        self.active_spec()
            .is_some_and(|spec| spec.kind == MafiaWeaponKind::Rifle)
    }

    /// Returns `true` when the active weapon has `ITEMF_CLOSE_RANGE` (Pump Shotgun or Sawed-Off).
    pub fn active_is_close_range(&self) -> bool {
        self.active_spec().is_some_and(|spec| spec.close_range)
    }

    /// Returns `true` if the given retail `item_id` is unlocked in `unlocked_weapons_mask`.
    pub const fn is_weapon_unlocked(&self, item_id: u16) -> bool {
        (self.unlocked_weapons_mask & weapon_unlock_bit(item_id)) != 0
    }

    /// Unlocks `item_id`, places it in its category quick slot
    /// (Pistol->0, SMG/Rifle->1, Shotgun->2, Melee->3, Molotov->4, Grenade->5),
    /// selects & draws it, and updates slot label/ammo/fire-rate metadata.
    pub fn equip_item_id(&mut self, item_id: u16, refill_ammo: bool) -> bool {
        let Some(spec_idx) = mafia_weapon_spec_index(item_id) else {
            return false;
        };
        let spec = &MAFIA_WEAPON_SPECS[spec_idx];
        let slot = spec.slot_index;
        let prev_item_id = self.slot_item_ids[slot];
        let changed_item = prev_item_id != item_id;
        if changed_item {
            if let Some(prev_idx) = mafia_weapon_spec_index(prev_item_id) {
                let prev_entry = &self.slots[slot];
                self.item_ammo[prev_idx] = Some((
                    prev_entry.loaded.min(u32::from(u16::MAX)) as u16,
                    prev_entry.reserve.min(u32::from(u16::MAX)) as u16,
                ));
            }
        }
        let was_unlocked = self.is_weapon_unlocked(item_id);
        self.unlocked_weapons_mask |= weapon_unlock_bit(item_id);
        self.slot_item_ids[slot] = item_id;
        self.active_slot = slot;
        self.holstered = false;

        let saved_ammo = self.item_ammo[spec_idx];
        let entry = &mut self.slots[slot];
        entry.label = spec.hud_label;
        entry.cooldown_ms = spec.cooldown_ms;

        match spec.kind {
            MafiaWeaponKind::Melee => {
                entry.loaded = 0;
                entry.reserve = 0;
                entry.max_ammo = 0;
            }
            MafiaWeaponKind::Thrown => {
                let cap = if item_id == GAMEITEM_MOLOTOV {
                    MOLOTOV_MAX_AMMO
                } else {
                    GRENADE_MAX_AMMO
                };
                entry.max_ammo = cap;
                entry.reserve = 0;
                if refill_ammo {
                    entry.loaded = cap;
                } else if changed_item {
                    if let Some((saved_loaded, _)) = saved_ammo {
                        entry.loaded = u32::from(saved_loaded).min(cap);
                    } else if !was_unlocked || saved_ammo.is_none() {
                        entry.loaded = spec.mag_size.min(cap);
                    }
                }
            }
            MafiaWeaponKind::Pistol
            | MafiaWeaponKind::Smg
            | MafiaWeaponKind::Shotgun
            | MafiaWeaponKind::Rifle => {
                entry.max_ammo = spec.mag_size.saturating_add(spec.max_reserve);
                if refill_ammo {
                    entry.loaded = spec.mag_size;
                    entry.reserve = spec.max_reserve;
                } else if changed_item {
                    if let Some((saved_loaded, saved_reserve)) = saved_ammo {
                        entry.loaded = u32::from(saved_loaded).min(spec.mag_size);
                        entry.reserve = u32::from(saved_reserve).min(spec.max_reserve);
                    } else {
                        entry.loaded = spec.mag_size;
                        entry.reserve = spec.max_reserve;
                    }
                } else if !was_unlocked && saved_ammo.is_none() {
                    entry.loaded = spec.mag_size;
                    entry.reserve = spec.max_reserve;
                }
            }
        }
        self.item_ammo[spec_idx] = Some((
            entry.loaded.min(u32::from(u16::MAX)) as u16,
            entry.reserve.min(u32::from(u16::MAX)) as u16,
        ));
        true
    }

    /// Cycles across all unlocked `GAMEITEM_*` weapons in deterministic arsenal order
    /// (for `[` / `]` keys and mouse wheel), equipping and returning the newly active `item_id`.
    pub fn cycle_owned_weapon(&mut self, delta: i8) -> Option<u16> {
        let mut owned = [0u16; 15];
        let mut count = 0usize;
        for spec in &MAFIA_WEAPON_SPECS {
            if self.is_weapon_unlocked(spec.item_id) {
                owned[count] = spec.item_id;
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let step = if delta == 0 {
            1isize
        } else {
            isize::from(delta)
        };
        let current_id = self.active_item_id();
        let next_idx = if self.holstered {
            if step >= 0 {
                0
            } else {
                count - 1
            }
        } else if let Some(pos) = owned[..count].iter().position(|&id| id == current_id) {
            (pos as isize + step).rem_euclid(count as isize) as usize
        } else {
            0
        };
        let next_id = owned[next_idx];
        self.equip_item_id(next_id, false);
        Some(next_id)
    }

    /// Selects a 1-based weapon slot (`1..=6`) and draws it.
    /// Returns `true` if `slot_1_based` was valid (`1..=6`).
    pub fn select_and_draw(&mut self, slot_1_based: u8) -> bool {
        if let Some(idx) = usize::from(slot_1_based).checked_sub(1) {
            if idx < self.slots.len() {
                self.active_slot = idx;
                self.holstered = false;
                return true;
            }
        }
        false
    }

    /// Returns `true` when the active slot is drawn and ready to fire, swing, or throw.
    pub fn can_fire_now(&self) -> bool {
        !self.holstered && (is_melee_slot(self.active_slot) || self.active().loaded > 0)
    }

    /// Consumes one throwable or round from the active slot when drawn and non-empty.
    pub fn consume_one(&mut self) -> bool {
        if self.holstered {
            return false;
        }
        let idx = self.active_slot.min(self.slots.len() - 1);
        if self.slots[idx].loaded == 0 {
            return false;
        }
        self.slots[idx].loaded -= 1;
        true
    }

    /// Adds throwable/ammunition count to a 0-based slot, clamped at `max_ammo`.
    pub fn add_ammo(&mut self, slot: usize, amount: u32) -> u32 {
        let Some(entry) = self.slots.get_mut(slot) else {
            return 0;
        };
        if is_throwable_slot(slot) {
            let before = entry.loaded;
            entry.loaded = entry.loaded.saturating_add(amount).min(entry.max_ammo);
            entry.loaded - before
        } else {
            let before = entry.reserve;
            let max_reserve = entry.max_ammo.saturating_sub(entry.loaded);
            entry.reserve = entry.reserve.saturating_add(amount).min(max_reserve);
            entry.reserve - before
        }
    }
}

/// Fixed maximum capacity of active hostile shooters tracked by [`HostileAiTracker`].
pub const MAX_HOSTILE_SHOOTERS: usize = 16;
/// Maximum engagement acquisition distance for hostile return fire (meters).
pub const HOSTILE_ACQUISITION_RANGE_M: f32 = 32.0;
/// Minimum hostile shot cadence interval in milliseconds.
pub const HOSTILE_FIRE_CADENCE_MIN_MS: u32 = 1100;
/// Maximum hostile shot cadence interval in milliseconds.
pub const HOSTILE_FIRE_CADENCE_MAX_MS: u32 = 1800;
/// Default damage inflicted by a hostile firearm hit.
pub const HOSTILE_DEFAULT_DAMAGE: u8 = 8;
/// Default magazine capacity for a tactical hostile shooter.
pub const HOSTILE_DEFAULT_MAG_AMMO: u8 = 7;
/// Reload duration (milliseconds) when a tactical hostile empties its magazine.
pub const HOSTILE_RELOAD_DURATION_MS: u32 = 1600;
/// Standing aim/muzzle height above feet (meters) for tactical hostile LOS & targeting.
pub const HOSTILE_STANDING_AIM_HEIGHT_M: f32 = 1.35;
/// Crouching aim/muzzle height above feet (meters) for tactical hostile LOS & targeting.
pub const HOSTILE_CROUCHING_AIM_HEIGHT_M: f32 = 0.88;
/// Tactical cover/peek cycle interval (milliseconds).
pub const HOSTILE_COVER_CYCLE_MS: u32 = 2400;
/// Lateral tactical strafing/flanking speed (m/s) when exposed with line of sight.
pub const HOSTILE_STRAFE_SPEED_MPS: f32 = 1.35;
/// Incoming melee damage multiplier when actively blocking (`75%` damage reduction).
pub const MELEE_BLOCK_DAMAGE_MULTIPLIER: f32 = 0.25;
/// Maximum melee heavy-attack charge duration (milliseconds).
pub const MELEE_HEAVY_CHARGE_MAX_MS: u32 = 600;
/// Damage multiplier delivered on a fully charged (`600 ms`) heavy melee backswing.
pub const MELEE_HEAVY_DAMAGE_MULTIPLIER: f32 = 1.6;
/// Minimum player blood splash duration in milliseconds (`C_human.cpp:3897`: `+ 50`).
pub const BLOOD_SPLASH_MIN_MS: u32 = 50;
/// Maximum player blood splash duration in milliseconds (`C_human.cpp:3897`: `400 + 50`).
pub const BLOOD_SPLASH_MAX_MS: u32 = 450;

const HOSTILE_PRNG_SEED: u32 = 0x9E37_1930;

/// Active hostile combatant participating in return-fire combat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostileCombatant {
    pub id: u32,
    pub pos: [f32; 3],
    pub health: i32,
    pub weapon_damage: u8,
    pub base_accuracy: f32,
    pub fire_timer_ms: u32,
    pub alerted: bool,
    pub shots_fired: u32,
    /// Rounds remaining in the shooter's current magazine.
    pub mag_ammo: u8,
    /// Maximum magazine capacity restored when a reload finishes.
    pub max_mag_ammo: u8,
    /// Remaining tactical reload countdown in milliseconds (`0` when ready).
    pub reload_remaining_ms: u32,
    /// `true` while ducking in cover or reloading.
    pub crouching: bool,
    /// Signed lateral strafe/flank direction (`-1.0` left, `+1.0` right).
    pub tactical_strafe_dir: f32,
    /// Elapsed milliseconds in the current cover/peek posture cycle.
    pub cover_timer_ms: u32,
}

/// Alias for [`HostileCombatant`] used by tactical AI callers.
pub type HostileShooter = HostileCombatant;

impl HostileCombatant {
    /// Creates a new hostile combatant with default return-fire and tactical parameters.
    pub fn new(id: u32, pos: [f32; 3], health: i32) -> Self {
        Self {
            id,
            pos,
            health,
            weapon_damage: HOSTILE_DEFAULT_DAMAGE,
            base_accuracy: 0.75,
            fire_timer_ms: HOSTILE_FIRE_CADENCE_MIN_MS,
            alerted: false,
            shots_fired: 0,
            mag_ammo: HOSTILE_DEFAULT_MAG_AMMO,
            max_mag_ammo: HOSTILE_DEFAULT_MAG_AMMO,
            reload_remaining_ms: 0,
            crouching: false,
            tactical_strafe_dir: if id.is_multiple_of(2) { 1.0 } else { -1.0 },
            cover_timer_ms: 0,
        }
    }
}

/// Event emitted whenever a hostile combatant discharges a return-fire shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostileFireEvent {
    pub shooter_pos: [f32; 3],
    pub target_pos: [f32; 3],
    pub damage: f32,
    pub hit_player: bool,
}

/// Batch of hostile return-fire events emitted during one AI step.
pub type HostileFireEvents = Vec<HostileFireEvent>;

/// Fixed-capacity (`16` shooters) hostile return-fire AI tracker with distance-scaled
/// accuracy and `C_human.cpp:3897` player blood splash tracking.
#[derive(Clone, Debug, PartialEq)]
pub struct HostileAiTracker {
    shooters: Vec<HostileCombatant>,
    pub blood_splash_ms: u32,
    pub blood_splash_screen_xy: [f32; 2],
    prng: u32,
}

impl Default for HostileAiTracker {
    fn default() -> Self {
        Self {
            shooters: Vec::with_capacity(MAX_HOSTILE_SHOOTERS),
            blood_splash_ms: 0,
            blood_splash_screen_xy: [0.5, 0.5],
            prng: HOSTILE_PRNG_SEED,
        }
    }
}

impl HostileAiTracker {
    /// Creates a new pre-allocated [`HostileAiTracker`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all tracked shooters and resets the blood splash timer.
    pub fn clear(&mut self) {
        self.shooters.clear();
        self.blood_splash_ms = 0;
    }

    fn next_u32(&mut self) -> u32 {
        self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.prng
    }

    fn next_unit_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    fn next_cadence_ms(&mut self) -> u32 {
        let span = HOSTILE_FIRE_CADENCE_MAX_MS - HOSTILE_FIRE_CADENCE_MIN_MS + 1;
        HOSTILE_FIRE_CADENCE_MIN_MS + (self.next_u32() % span)
    }

    /// Registers or updates a hostile shooter (up to [`MAX_HOSTILE_SHOOTERS`] = `16`).
    /// Returns `false` if all 16 slots are occupied by living shooters or `pos` is non-finite.
    pub fn register_shooter(&mut self, mut combatant: HostileCombatant) -> bool {
        if !combatant.pos[0].is_finite()
            || !combatant.pos[1].is_finite()
            || !combatant.pos[2].is_finite()
        {
            return false;
        }
        if combatant.fire_timer_ms == 0 {
            combatant.fire_timer_ms = self.next_cadence_ms();
        }
        if let Some(existing) = self.shooters.iter_mut().find(|s| s.id == combatant.id) {
            existing.pos = combatant.pos;
            existing.health = combatant.health;
            existing.weapon_damage = combatant.weapon_damage;
            existing.base_accuracy = combatant.base_accuracy;
            return true;
        }
        if self.shooters.len() >= MAX_HOSTILE_SHOOTERS {
            if let Some(dead) = self.shooters.iter_mut().find(|s| s.health <= 0) {
                *dead = combatant;
                return true;
            }
            return false;
        }
        self.shooters.push(combatant);
        true
    }

    /// Updates a registered shooter's world position and health.
    pub fn update_shooter_pos(&mut self, id: u32, pos: [f32; 3], health: i32) -> bool {
        if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
            return false;
        }
        if let Some(shooter) = self.shooters.iter_mut().find(|s| s.id == id) {
            shooter.pos = pos;
            shooter.health = health;
            true
        } else {
            false
        }
    }

    /// Updates a registered living shooter's world position while preserving its
    /// current `health`. Returns `false` if `pos` is non-finite or no living shooter
    /// with `id` is currently tracked.
    pub fn update_shooter_pos_only(&mut self, id: u32, pos: [f32; 3]) -> bool {
        if !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
            return false;
        }
        if let Some(shooter) = self
            .shooters
            .iter_mut()
            .find(|s| s.id == id && s.health > 0)
        {
            shooter.pos = pos;
            true
        } else {
            false
        }
    }

    /// Removes a shooter by `id`. Returns `true` if a matching shooter was removed.
    pub fn remove_shooter(&mut self, id: u32) -> bool {
        let before = self.shooters.len();
        self.shooters.retain(|s| s.id != id);
        self.shooters.len() < before
    }

    /// Read-only view of currently tracked hostile shooters.
    pub fn shooters(&self) -> &[HostileCombatant] {
        &self.shooters
    }

    /// Mutable view of currently tracked hostile shooters for tactical inspection/tuning.
    pub fn shooters_mut(&mut self) -> &mut [HostileCombatant] {
        &mut self.shooters
    }

    /// Number of living tracked shooters.
    pub fn active_count(&self) -> usize {
        self.shooters.iter().filter(|s| s.health > 0).count()
    }

    /// Normalized `[0.0, 1.0]` blood splash overlay alpha (`C_human.cpp:3897`).
    pub fn blood_splash_alpha(&self) -> f32 {
        (self.blood_splash_ms as f32 / BLOOD_SPLASH_MAX_MS as f32).clamp(0.0, 1.0)
    }

    /// Distance-scaled hit probability in `[0.0, 0.95]` within [`HOSTILE_ACQUISITION_RANGE_M`].
    pub fn hit_probability(base_accuracy: f32, distance_m: f32) -> f32 {
        if !base_accuracy.is_finite()
            || !distance_m.is_finite()
            || distance_m < 0.0
            || distance_m > HOSTILE_ACQUISITION_RANGE_M
        {
            return 0.0;
        }
        let norm_dist = (distance_m / HOSTILE_ACQUISITION_RANGE_M).clamp(0.0, 1.0);
        let dist_scale = (1.0 - norm_dist * 0.72).clamp(0.15, 1.0);
        (base_accuracy.clamp(0.05, 1.0) * dist_scale).clamp(0.05, 0.95)
    }

    /// Steps all hostile shooters by `dt_ms`, writing any return-fire events into
    /// `out_events` and updating `blood_splash_ms` whenever a shot hits the player.
    pub fn tick_into(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_alive: bool,
        out_events: &mut Vec<HostileFireEvent>,
    ) {
        self.tick_into_filtered(dt_ms, player_pos, player_alive, out_events, |_| true);
    }

    fn tick_into_filtered(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_alive: bool,
        out_events: &mut Vec<HostileFireEvent>,
        mut can_fire: impl FnMut(&HostileCombatant) -> bool,
    ) {
        self.blood_splash_ms = self.blood_splash_ms.saturating_sub(dt_ms);
        self.shooters.retain(|s| s.health > 0);

        if !player_alive
            || dt_ms == 0
            || !player_pos[0].is_finite()
            || !player_pos[1].is_finite()
            || !player_pos[2].is_finite()
        {
            return;
        }

        let len = self.shooters.len();
        for idx in 0..len {
            let (s_pos, base_acc, weapon_dmg) = {
                let s = &self.shooters[idx];
                (s.pos, s.base_accuracy, s.weapon_damage)
            };
            let dx = player_pos[0] - s_pos[0];
            let dy = player_pos[1] - s_pos[1];
            let dz = player_pos[2] - s_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if !dist_sq.is_finite() {
                continue;
            }
            let dist_m = dist_sq.sqrt();
            if dist_m > HOSTILE_ACQUISITION_RANGE_M || !can_fire(&self.shooters[idx]) {
                self.shooters[idx].alerted = false;
                continue;
            }

            self.shooters[idx].alerted = true;
            let remaining = self.shooters[idx].fire_timer_ms.saturating_sub(dt_ms);
            if remaining > 0 {
                self.shooters[idx].fire_timer_ms = remaining;
                continue;
            }

            let next_cadence = self.next_cadence_ms();
            let hit_roll = self.next_unit_f32();
            let prob = Self::hit_probability(base_acc, dist_m);
            let hit_player = hit_roll < prob;
            let damage = if hit_player { weapon_dmg as f32 } else { 0.0 };

            self.shooters[idx].fire_timer_ms = next_cadence;
            self.shooters[idx].shots_fired = self.shooters[idx].shots_fired.saturating_add(1);

            if hit_player {
                let splash_span = BLOOD_SPLASH_MAX_MS - BLOOD_SPLASH_MIN_MS + 1;
                self.blood_splash_ms = BLOOD_SPLASH_MIN_MS + (self.next_u32() % splash_span);
                self.blood_splash_screen_xy = [self.next_unit_f32(), self.next_unit_f32()];
            }

            out_events.push(HostileFireEvent {
                shooter_pos: s_pos,
                target_pos: player_pos,
                damage,
                hit_player,
            });
        }
    }

    /// Steps all hostile shooters by `dt_ms`, returning any return-fire events emitted.
    pub fn tick(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_alive: bool,
    ) -> Vec<HostileFireEvent> {
        self.tick_filtered(dt_ms, player_pos, player_alive, |_| true)
    }

    /// Keep disarmed or occluded combatants targetable. They hold their fire
    /// timers and consume no random rolls until permitted to engage again.
    pub fn tick_filtered(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_alive: bool,
        can_fire: impl FnMut(&HostileCombatant) -> bool,
    ) -> Vec<HostileFireEvent> {
        let mut events = Vec::new();
        self.tick_into_filtered(dt_ms, player_pos, player_alive, &mut events, can_fire);
        events
    }

    /// Tactical hostile combat step enforcing finite magazines + reload windows,
    /// crouch/peek cover cycles, lateral strafing/flanking when exposed, mandatory
    /// line-of-sight gating BEFORE firing, and lowered aim height (`+0.88 m` vs
    /// `+1.35 m`) when `player_crouching == true`.
    pub fn step_hostiles_tactical<F>(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_crouching: bool,
        mut has_los: F,
    ) -> HostileFireEvents
    where
        F: FnMut([f32; 3], [f32; 3]) -> bool,
    {
        self.step_hostiles_tactical_by_id(dt_ms, player_pos, player_crouching, |_id, from, to| {
            has_los(from, to)
        })
    }

    /// Tactical hostile combat step identical to [`Self::step_hostiles_tactical`]
    /// except that `has_los` also receives each shooter's unique `shooter_id` so
    /// callers can gate specific IDs (such as non-lethal Tier 2 police officers)
    /// without silencing adjacent non-police hostiles sharing similar XZ coordinates.
    pub fn step_hostiles_tactical_by_id<F>(
        &mut self,
        dt_ms: u32,
        player_pos: [f32; 3],
        player_crouching: bool,
        mut has_los: F,
    ) -> HostileFireEvents
    where
        F: FnMut(u32, [f32; 3], [f32; 3]) -> bool,
    {
        let mut out_events = Vec::new();
        self.blood_splash_ms = self.blood_splash_ms.saturating_sub(dt_ms);
        self.shooters.retain(|s| s.health > 0);

        if dt_ms == 0
            || !player_pos[0].is_finite()
            || !player_pos[1].is_finite()
            || !player_pos[2].is_finite()
        {
            return out_events;
        }

        let target_aim_height = if player_crouching {
            HOSTILE_CROUCHING_AIM_HEIGHT_M
        } else {
            HOSTILE_STANDING_AIM_HEIGHT_M
        };
        let target_aim_pos = [
            player_pos[0],
            player_pos[1] + target_aim_height,
            player_pos[2],
        ];
        let dt_sec = dt_ms as f32 * 0.001;

        let len = self.shooters.len();
        for idx in 0..len {
            let s_pos = self.shooters[idx].pos;
            let dx = player_pos[0] - s_pos[0];
            let dy = player_pos[1] - s_pos[1];
            let dz = player_pos[2] - s_pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if !dist_sq.is_finite() {
                continue;
            }
            let dist_m = dist_sq.sqrt();
            if dist_m > HOSTILE_ACQUISITION_RANGE_M {
                self.shooters[idx].alerted = false;
                self.shooters[idx].crouching = false;
                continue;
            }

            // Active reload: duck into cover and wait out reload_remaining_ms.
            if self.shooters[idx].reload_remaining_ms > 0 {
                self.shooters[idx].crouching = true;
                self.shooters[idx].reload_remaining_ms =
                    self.shooters[idx].reload_remaining_ms.saturating_sub(dt_ms);
                if self.shooters[idx].reload_remaining_ms == 0 {
                    let cap = self.shooters[idx].max_mag_ammo.max(1);
                    self.shooters[idx].mag_ammo = cap;
                    self.shooters[idx].crouching = false;
                    self.shooters[idx].cover_timer_ms = 0;
                }
                continue;
            }

            let muzzle_height = if self.shooters[idx].crouching {
                HOSTILE_CROUCHING_AIM_HEIGHT_M
            } else {
                HOSTILE_STANDING_AIM_HEIGHT_M
            };
            let shooter_muzzle = [s_pos[0], s_pos[1] + muzzle_height, s_pos[2]];

            // Mandatory line-of-sight check BEFORE firing (prevents blind shots into walls).
            let shooter_id = self.shooters[idx].id;
            if !has_los(shooter_id, shooter_muzzle, target_aim_pos) {
                self.shooters[idx].alerted = false;
                let cover_elapsed = self.shooters[idx].cover_timer_ms.saturating_add(dt_ms);
                if cover_elapsed >= HOSTILE_COVER_CYCLE_MS {
                    self.shooters[idx].cover_timer_ms = cover_elapsed % HOSTILE_COVER_CYCLE_MS;
                    self.shooters[idx].crouching = !self.shooters[idx].crouching;
                    let dir = if self.shooters[idx].tactical_strafe_dir >= 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    self.shooters[idx].tactical_strafe_dir = dir;
                } else {
                    self.shooters[idx].cover_timer_ms = cover_elapsed;
                }
                continue;
            }

            self.shooters[idx].alerted = true;

            // Fire only when cadence timer expires AND rounds remain in magazine.
            let remaining = self.shooters[idx].fire_timer_ms.saturating_sub(dt_ms);
            if remaining > 0 {
                self.shooters[idx].fire_timer_ms = remaining;
            } else if self.shooters[idx].mag_ammo == 0 {
                self.shooters[idx].reload_remaining_ms = HOSTILE_RELOAD_DURATION_MS;
                self.shooters[idx].crouching = true;
                self.shooters[idx].cover_timer_ms = 0;
                continue;
            } else {
                let base_acc = self.shooters[idx].base_accuracy;
                let weapon_dmg = self.shooters[idx].weapon_damage;
                let next_cadence = self.next_cadence_ms();
                let hit_roll = self.next_unit_f32();
                let crouch_scale = if player_crouching { 0.80 } else { 1.0 };
                let prob =
                    (Self::hit_probability(base_acc, dist_m) * crouch_scale).clamp(0.05, 0.95);
                let hit_player = hit_roll < prob;
                let damage = if hit_player { weapon_dmg as f32 } else { 0.0 };

                self.shooters[idx].fire_timer_ms = next_cadence;
                self.shooters[idx].shots_fired = self.shooters[idx].shots_fired.saturating_add(1);
                self.shooters[idx].mag_ammo = self.shooters[idx].mag_ammo.saturating_sub(1);
                if self.shooters[idx].mag_ammo == 0 {
                    self.shooters[idx].reload_remaining_ms = HOSTILE_RELOAD_DURATION_MS;
                    self.shooters[idx].crouching = true;
                    self.shooters[idx].cover_timer_ms = 0;
                }

                if hit_player {
                    let splash_span = BLOOD_SPLASH_MAX_MS - BLOOD_SPLASH_MIN_MS + 1;
                    self.blood_splash_ms = BLOOD_SPLASH_MIN_MS + (self.next_u32() % splash_span);
                    self.blood_splash_screen_xy = [self.next_unit_f32(), self.next_unit_f32()];
                }

                out_events.push(HostileFireEvent {
                    shooter_pos: shooter_muzzle,
                    target_pos: target_aim_pos,
                    damage,
                    hit_player,
                });
            }

            // When exposed with clear LOS and not reloading, run cover/peek cycle
            // and lateral flanking/strafing perpendicular to the player sightline.
            if self.shooters[idx].reload_remaining_ms == 0 {
                let cover_elapsed = self.shooters[idx].cover_timer_ms.saturating_add(dt_ms);
                if cover_elapsed >= HOSTILE_COVER_CYCLE_MS {
                    self.shooters[idx].cover_timer_ms = cover_elapsed % HOSTILE_COVER_CYCLE_MS;
                    self.shooters[idx].crouching = !self.shooters[idx].crouching;
                    let flipped = if self.shooters[idx].tactical_strafe_dir >= 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    self.shooters[idx].tactical_strafe_dir = flipped;
                } else {
                    self.shooters[idx].cover_timer_ms = cover_elapsed;
                }

                let horiz_sq = dx * dx + dz * dz;
                if horiz_sq > 6.25 {
                    let inv_h = 1.0 / horiz_sq.sqrt();
                    let to_x = dx * inv_h;
                    let to_z = dz * inv_h;
                    // Right-hand lateral tangent vector perpendicular to player direction.
                    let right_x = to_z;
                    let right_z = -to_x;
                    let raw_dir = self.shooters[idx].tactical_strafe_dir;
                    let strafe_sign = if raw_dir.is_finite() && raw_dir.abs() > 1e-3 {
                        raw_dir.signum()
                    } else {
                        1.0
                    };
                    let speed = if self.shooters[idx].crouching {
                        HOSTILE_STRAFE_SPEED_MPS * 0.45
                    } else {
                        HOSTILE_STRAFE_SPEED_MPS
                    };
                    let step = speed * dt_sec * strafe_sign;
                    self.shooters[idx].pos[0] += right_x * step;
                    self.shooters[idx].pos[2] += right_z * step;
                }
            }
        }

        out_events
    }
}

/// Maximum distance (meters) at which Morello's pursuers open fire.
pub const MORELLO_ENGAGE_RANGE_M: f32 = 42.0;
/// Interval (milliseconds) between hostile bursts from Morello's pursuers.
pub const MORELLO_BURST_INTERVAL_MS: u32 = 1400;
/// Vehicle hull damage dealt per hostile burst when player is inside a car.
pub const MORELLO_CAR_DAMAGE: f32 = 6.0;
/// Player health damage dealt per hostile burst when player is on foot.
pub const MORELLO_PLAYER_DAMAGE: i32 = 8;
/// Splash damage applied to the player if their vehicle is destroyed while inside.
pub const CAR_DESTROYED_PLAYER_SPLASH_DAMAGE: i32 = 15;

/// A live mission owns the car's fire timer and deals occupant damage on
/// detonation. Standalone combat simulations have no vehicle tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatVehicle {
    OnFoot,
    Standalone,
    Live,
}

/// Host gameplay timing. This is a fixed escape window, not a reconstruction
/// of the original engine's failure delay.
pub const VEHICLE_ESCAPE_MS: u32 = 5_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VehicleCondition {
    #[default]
    Running,
    Burning {
        remaining_ms: u32,
    },
    Wreck,
}

impl From<bool> for CombatVehicle {
    fn from(in_car: bool) -> Self {
        if in_car {
            Self::Standalone
        } else {
            Self::OnFoot
        }
    }
}

/// Persistent player & vehicle combat state.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatState {
    pub player_health: i32,
    pub player_max_health: i32,
    pub car_health: f32,
    pub car_fuel: f32,
    pub muzzle_flash_ms: u32,
    pub melee_swing_ms: u32,
    pub recoil_pitch_rad: f32,
    pub fire_cooldown_ms: u32,
    pub reload_remaining_ms: u32,
    pub damage_flash_ms: u32,
    pub blood_splash_ms: u32,
    pub low_hp_danger: bool,
    pub shots_fired: u32,
    pub hits_landed: u32,
    pub enemies_defeated: u32,
    pub morello_fire_timer_ms: u32,
    pub game_over: bool,
    pub status_toast: Option<(String, u32)>,
    /// Active retail `predmety.def` `item_id` synced from [`WeaponLoadout::active_item_id`],
    /// used when `step_combat` / `resolve_weapon_hit` are called via slot-based signatures.
    pub active_weapon_item_id: Option<u16>,
    /// Deterministic shot sequence counter driving reproducible ballistic spread.
    pub ballistic_shot_seq: u32,
    /// `true` while Tommy is holding the melee guard/block stance (unarmed or melee weapon),
    /// reducing incoming melee damage by 75%.
    pub melee_blocking: bool,
    /// Accumulated heavy melee wind-up charge in milliseconds (`0..=600`).
    pub melee_charge_ms: u32,
}

impl Default for CombatState {
    fn default() -> Self {
        Self {
            player_health: DEFAULT_PLAYER_MAX_HEALTH,
            player_max_health: DEFAULT_PLAYER_MAX_HEALTH,
            car_health: DEFAULT_CAR_HEALTH,
            car_fuel: DEFAULT_CAR_FUEL,
            muzzle_flash_ms: 0,
            melee_swing_ms: 0,
            recoil_pitch_rad: 0.0,
            fire_cooldown_ms: 0,
            reload_remaining_ms: 0,
            damage_flash_ms: 0,
            blood_splash_ms: 0,
            low_hp_danger: false,
            shots_fired: 0,
            hits_landed: 0,
            enemies_defeated: 0,
            morello_fire_timer_ms: 0,
            game_over: false,
            status_toast: None,
            active_weapon_item_id: None,
            ballistic_shot_seq: 0,
            melee_blocking: false,
            melee_charge_ms: 0,
        }
    }
}

/// Horizontal-plane target descriptor used for hitscan combat ray tests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatTarget {
    pub id: u32,
    pub pos_xz: [f32; 2],
    pub radius_m: f32,
    pub health: i32,
}

/// Per-tick event summary returned by [`CombatState::step_combat`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CombatTickOutput {
    pub shot_fired: bool,
    pub melee_swung: bool,
    pub throwable_thrown: Option<ThrowableKind>,
    pub reload_started: bool,
    pub reload_completed: bool,
    pub hit_target_id: Option<u32>,
    pub enemy_defeated: bool,
    pub hostile_burst_fired: bool,
    pub became_game_over: bool,
}

impl CombatState {
    /// Restore health, vehicle condition, fuel, and transient timers for a
    /// mission retry after game over.
    pub fn reset_for_retry(&mut self) {
        self.player_max_health = DEFAULT_PLAYER_MAX_HEALTH;
        self.player_health = DEFAULT_PLAYER_MAX_HEALTH;
        self.car_health = DEFAULT_CAR_HEALTH;
        self.car_fuel = DEFAULT_CAR_FUEL;
        self.muzzle_flash_ms = 0;
        self.melee_swing_ms = 0;
        self.recoil_pitch_rad = 0.0;
        self.fire_cooldown_ms = 0;
        self.reload_remaining_ms = 0;
        self.damage_flash_ms = 0;
        self.blood_splash_ms = 0;
        self.low_hp_danger = false;
        self.morello_fire_timer_ms = 0;
        self.game_over = false;
        self.status_toast = None;
        self.melee_blocking = false;
        self.melee_charge_ms = 0;
    }

    /// Normalized `[0.0, 1.0]` muzzle flash intensity for HUD/camera overlays.
    pub fn muzzle_flash_alpha(&self) -> f32 {
        (self.muzzle_flash_ms as f32 / MUZZLE_FLASH_DURATION_MS as f32).clamp(0.0, 1.0)
    }

    /// Normalized `[0.0, 1.0]` red damage vignette intensity.
    pub fn damage_flash_alpha(&self) -> f32 {
        (self.damage_flash_ms as f32 / DAMAGE_FLASH_DURATION_MS as f32).clamp(0.0, 1.0)
    }

    /// Returns `true` while a manual reload timer is active.
    pub fn is_reloading(&self) -> bool {
        self.reload_remaining_ms > 0
    }

    /// Returns `true` while a melee swing animation / feedback timer is active.
    pub fn is_melee_swinging(&self) -> bool {
        self.melee_swing_ms > 0
    }

    /// Active Czech combat status toast message, if its timer has not expired.
    pub fn active_toast(&self) -> Option<&str> {
        self.status_toast
            .as_ref()
            .and_then(|(msg, remaining_ms)| (*remaining_ms > 0).then_some(msg.as_str()))
    }

    /// Feedback remains live while a results panel freezes the simulation.
    pub(crate) fn tick_status_toast(&mut self, dt_ms: u32) {
        if let Some((_, remaining)) = &mut self.status_toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.status_toast = None;
            }
        }
    }

    /// Display a Czech combat status toast for `duration_ms` milliseconds.
    pub fn set_toast(&mut self, msg: impl Into<String>, duration_ms: u32) {
        if duration_ms == 0 {
            self.status_toast = None;
        } else {
            self.status_toast = Some((msg.into(), duration_ms));
        }
    }

    /// Returns `true` while the player is in the low-HP danger warning state.
    pub fn is_low_hp_danger(&self) -> bool {
        self.low_hp_danger
    }

    /// Apply damage to the player, clamping health to `>= 0`, triggering the
    /// damage flash, updating low-HP danger state, and setting `game_over` when
    /// health reaches `0`.
    pub fn apply_player_damage(&mut self, amount: i32) {
        if amount <= 0 {
            return;
        }
        self.player_health = self.player_health.saturating_sub(amount).max(0);
        self.damage_flash_ms = DAMAGE_FLASH_DURATION_MS;
        self.blood_splash_ms = BLOOD_SPLASH_MAX_MS;
        self.low_hp_danger =
            self.player_health > 0 && self.player_health <= LOW_HP_DANGER_THRESHOLD;
        if self.player_health == 0 {
            self.game_over = true;
        }
    }

    /// Heals the player by up to `amount` HP (e.g. Medkit pickup), clamping at
    /// `player_max_health` (`100`), clearing the low-HP danger & damage flash
    /// states, and returning the actual HP restored.
    pub fn heal_player(&mut self, amount: u8) -> u8 {
        if self.game_over || self.player_health <= 0 || amount == 0 {
            return 0;
        }
        let cap = self.player_max_health.clamp(0, DEFAULT_PLAYER_MAX_HEALTH);
        let before = self.player_health.clamp(0, cap);
        let after = before.saturating_add(i32::from(amount)).min(cap);
        let healed = (after - before).max(0) as u8;
        self.player_health = after;
        if healed > 0 {
            self.low_hp_danger = false;
            self.damage_flash_ms = 0;
            self.blood_splash_ms = 0;
        }
        healed
    }

    /// Only standalone combat resolves a destroyed vehicle immediately.
    pub fn apply_car_damage(&mut self, amount: f32, vehicle: impl Into<CombatVehicle>) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let current = if self.car_health.is_finite() {
            self.car_health
        } else {
            0.0
        };
        self.car_health = (current - amount).clamp(0.0, DEFAULT_CAR_HEALTH);
        if self.car_health <= 0.0 && vehicle.into() == CombatVehicle::Standalone {
            self.apply_player_damage(CAR_DESTROYED_PLAYER_SPLASH_DAMAGE);
            self.game_over = true;
        }
    }

    /// Advance vehicle fuel consumption when the player is driving.
    ///
    /// Uses a gentle, realistic burn rate (`~0.0005 / s` at idle plus a
    /// proportional speed factor) clamped to `0.0..=1.0`.
    pub fn step_fuel(&mut self, dt_ms: u32, in_car: bool, speed_kmh: f32) {
        if !in_car || dt_ms == 0 {
            return;
        }
        let dt_s = dt_ms as f32 * 0.001;
        let speed = if speed_kmh.is_finite() {
            speed_kmh.abs()
        } else {
            0.0
        };
        let burn_per_sec = 0.0005 + speed * 0.00002;
        let current = if self.car_fuel.is_finite() {
            self.car_fuel
        } else {
            0.0
        };
        self.car_fuel = (current - burn_per_sec * dt_s).clamp(0.0, 1.0);
    }

    /// Test a horizontal XZ ray from `origin_xz` along `[yaw_rad.sin(), yaw_rad.cos()]`
    /// against alive `targets`, returning the index of the closest intersected
    /// target within `0.5..=max_range_m` and `target.radius_m`.
    pub fn ray_hit_test_xz(
        origin_xz: [f32; 2],
        yaw_rad: f32,
        max_range_m: f32,
        targets: &[CombatTarget],
    ) -> Option<usize> {
        Self::ray_hit_test_xz_filtered(origin_xz, yaw_rad, max_range_m, targets, |_| true)
    }

    /// 2D XZ forward ray hit test identical to [`Self::ray_hit_test_xz`],
    /// skipping any candidate rejected by `can_hit` (e.g. static wall LOS or
    /// vertical `|dy|` checks) before selecting the nearest hit target.
    pub fn ray_hit_test_xz_filtered<F>(
        origin_xz: [f32; 2],
        yaw_rad: f32,
        max_range_m: f32,
        targets: &[CombatTarget],
        mut can_hit: F,
    ) -> Option<usize>
    where
        F: FnMut(&CombatTarget) -> bool,
    {
        if !origin_xz[0].is_finite()
            || !origin_xz[1].is_finite()
            || !yaw_rad.is_finite()
            || !max_range_m.is_finite()
            || max_range_m < 0.5
        {
            return None;
        }
        let dir_x = yaw_rad.sin();
        let dir_z = yaw_rad.cos();
        let mut best: Option<(usize, f32)> = None;

        for (idx, target) in targets.iter().enumerate() {
            if target.health <= 0
                || !target.pos_xz[0].is_finite()
                || !target.pos_xz[1].is_finite()
                || !target.radius_m.is_finite()
                || target.radius_m <= 0.0
            {
                continue;
            }
            let dx = target.pos_xz[0] - origin_xz[0];
            let dz = target.pos_xz[1] - origin_xz[1];
            let along = dx * dir_x + dz * dir_z;
            if !along.is_finite() || along < 0.5 || along > max_range_m {
                continue;
            }
            let dist_sq = dx * dx + dz * dz;
            let perp_sq = (dist_sq - along * along).max(0.0);
            if perp_sq <= target.radius_m * target.radius_m {
                if !can_hit(target) {
                    continue;
                }
                let is_closer = match best {
                    None => true,
                    Some((_, best_dist)) => along < best_dist,
                };
                if is_closer {
                    best = Some((idx, along));
                }
            }
        }

        best.map(|(idx, _)| idx)
    }

    /// Synchronize the currently equipped retail weapon `item_id` so both item-based
    /// and slot-based combat dispatch resolve authentic per-weapon specs.
    pub fn set_active_weapon_item_id(&mut self, item_id: u16) {
        self.active_weapon_item_id = Some(item_id);
    }

    /// Advance and return the next deterministic ballistic shot sequence number.
    pub fn next_ballistic_shot_seq(&mut self) -> u32 {
        let seq = self.ballistic_shot_seq;
        self.ballistic_shot_seq = self.ballistic_shot_seq.wrapping_add(1);
        seq
    }

    fn resolve_item_id_for_slot(&self, active_slot: usize) -> u16 {
        self.active_weapon_item_id
            .filter(|&id| mafia_weapon_spec(id).is_some_and(|spec| spec.slot_index == active_slot))
            .unwrap_or_else(|| default_item_id_for_slot(active_slot))
    }

    /// True 3D ray-vs-vertical-cylinder hit test convenience alias for [`ray_hit_test_3d`].
    pub fn ray_hit_test_3d(
        origin: [f32; 3],
        dir: [f32; 3],
        target_feet_pos: [f32; 3],
        height: f32,
        radius: f32,
        max_range: f32,
    ) -> Option<(f32, HitZone)> {
        ray_hit_test_3d(origin, dir, target_feet_pos, height, radius, max_range)
    }

    // A round provisionally stopped by a moving object may reach this
    // target after AI. Resolve only the hit, never the firing step twice.
    pub(crate) fn resolve_weapon_hit(
        &mut self,
        player_xz: [f32; 2],
        player_yaw: f32,
        active_slot: usize,
        targets: &mut [CombatTarget],
        output: &mut CombatTickOutput,
    ) {
        let item_id = self.resolve_item_id_for_slot(active_slot);
        self.resolve_weapon_hit_for_item(player_xz, player_yaw, item_id, targets, output);
    }

    /// Dispatch hit resolution by retail `item_id` (`weapon_spec_for_item_id`),
    /// supporting per-weapon damage/range and multi-pellet shotgun fan-out.
    pub(crate) fn resolve_weapon_hit_for_item(
        &mut self,
        player_xz: [f32; 2],
        player_yaw: f32,
        active_item_id: u16,
        targets: &mut [CombatTarget],
        output: &mut CombatTickOutput,
    ) {
        let spec = weapon_spec_for_item_id(active_item_id);
        let max_range_m = spec.range_m;
        let pellets = spec.pellets.max(1);

        if pellets > 1 {
            let shot_seq = self.next_ballistic_shot_seq();
            let mut hit_counts: Vec<(usize, u8)> = Vec::new();
            for p in 0..pellets {
                let (yaw_off, _) =
                    compute_ballistic_spread_offsets(active_item_id, 0.0, shot_seq, p);
                if let Some(hit_idx) =
                    Self::ray_hit_test_xz(player_xz, player_yaw + yaw_off, max_range_m, targets)
                {
                    if let Some((_, count)) = hit_counts.iter_mut().find(|(idx, _)| *idx == hit_idx)
                    {
                        *count = count.saturating_add(1);
                    } else {
                        hit_counts.push((hit_idx, 1));
                    }
                }
            }
            if hit_counts.is_empty() {
                return;
            }
            let mut primary_target_id = None;
            let mut any_defeated = false;
            for (hit_idx, count) in hit_counts {
                let dmg = pellet_damage_share(spec.damage, count, pellets);
                let target = &mut targets[hit_idx];
                if target.health <= 0 {
                    continue;
                }
                target.health = target.health.saturating_sub(dmg).max(0);
                if primary_target_id.is_none() {
                    primary_target_id = Some(target.id);
                }
                if target.health == 0 {
                    self.enemies_defeated = self.enemies_defeated.saturating_add(1);
                    any_defeated = true;
                }
            }
            if let Some(tid) = primary_target_id {
                self.hits_landed = self.hits_landed.saturating_add(1);
                output.hit_target_id = Some(tid);
                if any_defeated {
                    output.enemy_defeated = true;
                    self.set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
                } else {
                    self.set_toast("ZÁSAH!", 1200);
                }
            }
            return;
        }

        let Some(hit_idx) = Self::ray_hit_test_xz(player_xz, player_yaw, max_range_m, targets)
        else {
            return;
        };
        let target = &mut targets[hit_idx];
        target.health = target.health.saturating_sub(spec.damage).max(0);
        self.hits_landed = self.hits_landed.saturating_add(1);
        output.hit_target_id = Some(target.id);
        if target.health == 0 {
            self.enemies_defeated = self.enemies_defeated.saturating_add(1);
            output.enemy_defeated = true;
            self.set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
        } else {
            self.set_toast("ZÁSAH!", 1200);
        }
    }

    /// Advance combat timers, manual reload, weapon firing + hitscan, and
    /// hostile Morello pursuer bursts for one frame tick.
    ///
    /// Dispatches weapon stats via [`weapon_spec_for_item_id`] using the synced
    /// [`Self::active_weapon_item_id`] (when matching `active_slot`) or the slot's
    /// default retail weapon item ID.
    #[allow(clippy::too_many_arguments)]
    pub fn step_combat(
        &mut self,
        dt_ms: u32,
        player_xz: [f32; 2],
        player_yaw: f32,
        vehicle: impl Into<CombatVehicle>,
        fire_requested: bool,
        reload_requested: bool,
        active_slot: usize,
        can_fire_weapon: bool,
        can_reload_weapon: bool,
        targets: &mut [CombatTarget],
        morello_pursuer_xz: Option<[f32; 2]>,
    ) -> CombatTickOutput {
        let item_id = self.resolve_item_id_for_slot(active_slot);
        self.step_combat_for_item(
            dt_ms,
            player_xz,
            player_yaw,
            vehicle,
            fire_requested,
            reload_requested,
            item_id,
            can_fire_weapon,
            can_reload_weapon,
            targets,
            morello_pursuer_xz,
        )
    }

    /// Advance combat timers, manual reload, weapon firing + hitscan, and
    /// hostile Morello pursuer bursts dispatching explicitly by retail `active_item_id`
    /// (`tables/predmety.def` ID via [`weapon_spec_for_item_id`]).
    #[allow(clippy::too_many_arguments)]
    pub fn step_combat_for_item(
        &mut self,
        dt_ms: u32,
        player_xz: [f32; 2],
        player_yaw: f32,
        vehicle: impl Into<CombatVehicle>,
        fire_requested: bool,
        reload_requested: bool,
        active_item_id: u16,
        can_fire_weapon: bool,
        can_reload_weapon: bool,
        targets: &mut [CombatTarget],
        morello_pursuer_xz: Option<[f32; 2]>,
    ) -> CombatTickOutput {
        let mut output = CombatTickOutput::default();
        let was_game_over = self.game_over;
        let spec = weapon_spec_for_item_id(active_item_id);
        let active_slot = spec.slot_index;
        self.active_weapon_item_id = Some(spec.item_id);

        // Decay visual & weapon timers.
        self.muzzle_flash_ms = self.muzzle_flash_ms.saturating_sub(dt_ms);
        self.melee_swing_ms = self.melee_swing_ms.saturating_sub(dt_ms);
        self.damage_flash_ms = self.damage_flash_ms.saturating_sub(dt_ms);
        self.blood_splash_ms = self.blood_splash_ms.saturating_sub(dt_ms);
        self.fire_cooldown_ms = self.fire_cooldown_ms.saturating_sub(dt_ms);

        let dt_s = dt_ms as f32 * 0.001;
        if self.recoil_pitch_rad.is_finite() {
            self.recoil_pitch_rad *= (-10.0 * dt_s).exp();
            if self.recoil_pitch_rad.abs() < 1e-4 {
                self.recoil_pitch_rad = 0.0;
            }
        } else {
            self.recoil_pitch_rad = 0.0;
        }

        self.tick_status_toast(dt_ms);

        // Advance active reload timer.
        if self.reload_remaining_ms > 0 {
            self.reload_remaining_ms = self.reload_remaining_ms.saturating_sub(dt_ms);
            if self.reload_remaining_ms == 0 {
                output.reload_completed = true;
                self.set_toast("PŘEBITO", 1400);
            }
        }

        if !self.game_over {
            // Start manual reload if requested and eligible (melee/throwable weapons do not reload).
            if reload_requested
                && !self.is_reloading()
                && can_reload_weapon
                && spec.kind != MafiaWeaponKind::Melee
                && spec.kind != MafiaWeaponKind::Thrown
            {
                self.reload_remaining_ms = RELOAD_DURATION_MS;
                output.reload_started = true;
                self.set_toast("PŘEBÍJENÍ...", RELOAD_DURATION_MS);
            }

            // Fire, swing, or throw active weapon if requested and ready.
            if fire_requested
                && !self.is_reloading()
                && self.fire_cooldown_ms == 0
                && can_fire_weapon
            {
                if let Some(throw_kind) = throwable_kind_for_slot(active_slot) {
                    self.recoil_pitch_rad =
                        (self.recoil_pitch_rad + spec.recoil_pitch_rad).clamp(0.0, 0.35);
                    self.fire_cooldown_ms = spec.cooldown_ms;
                    output.throwable_thrown = Some(throw_kind);
                } else {
                    let melee = spec.kind == MafiaWeaponKind::Melee;
                    if melee {
                        self.melee_swing_ms = MELEE_SWING_DURATION_MS;
                        output.melee_swung = true;
                    } else {
                        self.muzzle_flash_ms = MUZZLE_FLASH_DURATION_MS;
                        self.shots_fired = self.shots_fired.saturating_add(1);
                        output.shot_fired = true;
                    }
                    self.recoil_pitch_rad =
                        (self.recoil_pitch_rad + spec.recoil_pitch_rad).clamp(0.0, 0.35);
                    self.fire_cooldown_ms = spec.cooldown_ms;

                    self.resolve_weapon_hit_for_item(
                        player_xz,
                        player_yaw,
                        spec.item_id,
                        targets,
                        &mut output,
                    );
                }
            }

            // Hostile Morello pursuer bursts within engagement range.
            if let Some(pursuer_xz) = morello_pursuer_xz {
                if player_xz[0].is_finite()
                    && player_xz[1].is_finite()
                    && pursuer_xz[0].is_finite()
                    && pursuer_xz[1].is_finite()
                {
                    let dist_m = (pursuer_xz[0] - player_xz[0]).hypot(pursuer_xz[1] - player_xz[1]);
                    if dist_m <= MORELLO_ENGAGE_RANGE_M {
                        self.morello_fire_timer_ms =
                            self.morello_fire_timer_ms.saturating_add(dt_ms);
                        if self.morello_fire_timer_ms >= MORELLO_BURST_INTERVAL_MS {
                            self.morello_fire_timer_ms %= MORELLO_BURST_INTERVAL_MS;
                            output.hostile_burst_fired = true;
                            let vehicle = vehicle.into();
                            if vehicle != CombatVehicle::OnFoot {
                                self.apply_car_damage(MORELLO_CAR_DAMAGE, vehicle);
                            } else {
                                self.apply_player_damage(MORELLO_PLAYER_DAMAGE);
                            }
                            self.set_toast("MORELLO STŘÍLÍ!", 1600);
                        }
                    } else {
                        self.morello_fire_timer_ms = 0;
                    }
                }
            } else {
                self.morello_fire_timer_ms = 0;
            }
        }

        output.became_game_over = !was_game_over && self.game_over;
        output
    }

    /// Execute an unarmed punch if combat is active and attack cooldown is ready.
    ///
    /// Uses [`MELEE_FIST_COOLDOWN_MS`], [`MELEE_FIST_DAMAGE`], and
    /// [`MELEE_FIST_RANGE_M`], setting `melee_swing_ms = MELEE_SWING_DURATION_MS`
    /// without muzzle flash or ammo consumption.
    pub fn step_unarmed_punch(
        &mut self,
        player_xz: [f32; 2],
        player_yaw: f32,
        targets: &mut [CombatTarget],
    ) -> CombatTickOutput {
        self.step_unarmed_punch_filtered(player_xz, player_yaw, targets, |_| true)
    }

    /// Execute an unarmed punch filtering candidate targets through `can_hit`
    /// (enforcing static wall LOS and vertical `|dy| <= 2.2 m` checks) before
    /// selecting the nearest valid target and applying fist damage.
    pub fn step_unarmed_punch_filtered<F>(
        &mut self,
        player_xz: [f32; 2],
        player_yaw: f32,
        targets: &mut [CombatTarget],
        mut can_hit: F,
    ) -> CombatTickOutput
    where
        F: FnMut(&CombatTarget) -> bool,
    {
        let mut output = CombatTickOutput::default();
        if self.game_over || self.is_reloading() || self.fire_cooldown_ms > 0 {
            return output;
        }

        self.melee_swing_ms = MELEE_SWING_DURATION_MS;
        self.recoil_pitch_rad = (self.recoil_pitch_rad + BAT_RECOIL_PITCH_RAD).clamp(0.0, 0.35);
        self.fire_cooldown_ms = MELEE_FIST_COOLDOWN_MS;
        output.melee_swung = true;

        if let Some(hit_idx) = Self::ray_hit_test_xz_filtered(
            player_xz,
            player_yaw,
            MELEE_FIST_RANGE_M,
            targets,
            &mut can_hit,
        ) {
            let target = &mut targets[hit_idx];
            target.health = target.health.saturating_sub(MELEE_FIST_DAMAGE).max(0);
            self.hits_landed = self.hits_landed.saturating_add(1);
            output.hit_target_id = Some(target.id);
            if target.health == 0 {
                self.enemies_defeated = self.enemies_defeated.saturating_add(1);
                output.enemy_defeated = true;
                self.set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
            } else {
                self.set_toast("ZÁSAH!", 1200);
            }
        }

        output
    }

    /// Update active melee guard/blocking stance (`kryt`).
    ///
    /// Blocking is only permitted while alive, not reloading, and unarmed or holding
    /// a melee weapon (`unarmed_or_melee == true`). Entering block stance cancels any
    /// active heavy melee wind-up charge.
    pub fn set_melee_blocking(&mut self, blocking: bool, unarmed_or_melee: bool) -> bool {
        let active = blocking && unarmed_or_melee && !self.game_over && !self.is_reloading();
        self.melee_blocking = active;
        if active {
            self.melee_charge_ms = 0;
        }
        active
    }

    /// Apply incoming melee damage to the player, reducing it by 75% when
    /// `self.melee_blocking == true`, and returning the effective HP damage applied.
    pub fn apply_incoming_melee_damage(&mut self, raw_damage: i32) -> i32 {
        if raw_damage <= 0 || self.game_over {
            return 0;
        }
        let effective = if self.melee_blocking {
            let reduced = ((raw_damage as f32) * MELEE_BLOCK_DAMAGE_MULTIPLIER).round() as i32;
            self.set_toast("ZABLOKOVÁNO!", 900);
            reduced.max(1)
        } else {
            raw_damage
        };
        self.apply_player_damage(effective);
        effective
    }

    /// Normalized `[0.0, 1.0]` heavy melee wind-up charge progress.
    pub fn melee_charge_ratio(&self) -> f32 {
        (self.melee_charge_ms as f32 / MELEE_HEAVY_CHARGE_MAX_MS as f32).clamp(0.0, 1.0)
    }

    /// Returns `true` when the melee heavy attack has reached full charge (`>= 600 ms`).
    pub const fn is_melee_heavy_charged(&self) -> bool {
        self.melee_charge_ms >= MELEE_HEAVY_CHARGE_MAX_MS
    }

    /// Computes melee damage multiplier (`1.0..=1.6`) for a given charge duration (`0..=600 ms`).
    pub fn melee_damage_multiplier_for_charge(charge_ms: u32) -> f32 {
        let ratio =
            (charge_ms.min(MELEE_HEAVY_CHARGE_MAX_MS) as f32) / (MELEE_HEAVY_CHARGE_MAX_MS as f32);
        1.0 + (MELEE_HEAVY_DAMAGE_MULTIPLIER - 1.0) * ratio
    }

    /// Consumes the accumulated `melee_charge_ms`, resets it to `0`, and returns the
    /// resulting damage multiplier (`1.0` uncharged .. `1.6` at `600 ms`).
    pub fn release_melee_charge_multiplier(&mut self) -> f32 {
        let charged = self.melee_charge_ms;
        self.melee_charge_ms = 0;
        Self::melee_damage_multiplier_for_charge(charged)
    }

    /// Advance heavy melee attack charging while `attack_held` is `true` (up to `600 ms`)
    /// and deliver the swing on release (`attack_held == false` with `melee_charge_ms > 0`).
    ///
    /// Returns `(CombatTickOutput, was_heavy_swing)` where a full `600 ms` charge deals
    /// `1.6x` base melee damage.
    #[allow(clippy::too_many_arguments)]
    pub fn step_melee_charge(
        &mut self,
        dt_ms: u32,
        attack_held: bool,
        melee_or_unarmed: bool,
        active_item_id: Option<u16>,
        player_xz: [f32; 2],
        player_yaw: f32,
        targets: &mut [CombatTarget],
    ) -> (CombatTickOutput, bool) {
        let mut output = CombatTickOutput::default();
        if !melee_or_unarmed || self.game_over || self.is_reloading() || self.melee_blocking {
            self.melee_charge_ms = 0;
            return (output, false);
        }

        if attack_held {
            self.melee_charge_ms = self
                .melee_charge_ms
                .saturating_add(dt_ms)
                .min(MELEE_HEAVY_CHARGE_MAX_MS);
            return (output, false);
        }

        if self.melee_charge_ms == 0 {
            return (output, false);
        }

        let charged_ms = self.melee_charge_ms;
        self.melee_charge_ms = 0;
        if self.fire_cooldown_ms > 0 {
            return (output, false);
        }

        let (base_damage, range_m, cooldown_ms, recoil) = active_item_id
            .and_then(mafia_weapon_spec)
            .filter(|spec| spec.kind == MafiaWeaponKind::Melee)
            .map(|spec| {
                (
                    spec.damage,
                    spec.range_m,
                    spec.cooldown_ms,
                    spec.recoil_pitch_rad,
                )
            })
            .unwrap_or((
                MELEE_FIST_DAMAGE,
                MELEE_FIST_RANGE_M,
                MELEE_FIST_COOLDOWN_MS,
                BAT_RECOIL_PITCH_RAD,
            ));

        let is_heavy = charged_ms >= MELEE_HEAVY_CHARGE_MAX_MS;
        let mult = Self::melee_damage_multiplier_for_charge(charged_ms);
        let final_damage = ((base_damage as f32) * mult).round().max(1.0) as i32;

        self.melee_swing_ms = MELEE_SWING_DURATION_MS;
        self.recoil_pitch_rad = (self.recoil_pitch_rad + recoil * mult).clamp(0.0, 0.35);
        self.fire_cooldown_ms = cooldown_ms;
        output.melee_swung = true;

        if let Some(hit_idx) = Self::ray_hit_test_xz(player_xz, player_yaw, range_m, targets) {
            let target = &mut targets[hit_idx];
            target.health = target.health.saturating_sub(final_damage).max(0);
            self.hits_landed = self.hits_landed.saturating_add(1);
            output.hit_target_id = Some(target.id);
            if target.health == 0 {
                self.enemies_defeated = self.enemies_defeated.saturating_add(1);
                output.enemy_defeated = true;
                self.set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
            } else if is_heavy {
                self.set_toast("TĚŽKÝ ÚDER!", 1400);
            } else {
                self.set_toast("ZÁSAH!", 1200);
            }
        }

        (output, is_heavy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_and_reset_for_retry() {
        let mut combat = CombatState::default();
        assert_eq!(combat.player_health, 100);
        assert_eq!(combat.player_max_health, 100);
        assert!((combat.car_health - 100.0).abs() < 1e-6);
        assert!((combat.car_fuel - 0.85).abs() < 1e-6);
        assert!(!combat.game_over);
        assert_eq!(combat.muzzle_flash_alpha(), 0.0);
        assert_eq!(combat.damage_flash_alpha(), 0.0);
        assert!(!combat.is_reloading());
        assert_eq!(combat.active_toast(), None);

        combat.apply_player_damage(120);
        combat.car_health = 12.0;
        combat.car_fuel = 0.1;
        combat.muzzle_flash_ms = 90;
        combat.recoil_pitch_rad = 0.04;
        combat.fire_cooldown_ms = 200;
        combat.reload_remaining_ms = 400;
        combat.morello_fire_timer_ms = 900;
        combat.set_toast("MORELLO STŘÍLÍ!", 1000);
        assert!(combat.game_over);
        assert_eq!(combat.player_health, 0);
        assert_eq!(combat.damage_flash_alpha(), 1.0);
        assert_eq!(combat.active_toast(), Some("MORELLO STŘÍLÍ!"));

        combat.reset_for_retry();
        assert_eq!(combat.player_health, 100);
        assert!((combat.car_health - 100.0).abs() < 1e-6);
        assert!((combat.car_fuel - 0.85).abs() < 1e-6);
        assert!(!combat.game_over);
        assert_eq!(combat.muzzle_flash_ms, 0);
        assert_eq!(combat.melee_swing_ms, 0);
        assert_eq!(combat.recoil_pitch_rad, 0.0);
        assert_eq!(combat.fire_cooldown_ms, 0);
        assert_eq!(combat.reload_remaining_ms, 0);
        assert_eq!(combat.damage_flash_ms, 0);
        assert_eq!(combat.morello_fire_timer_ms, 0);
        assert_eq!(combat.active_toast(), None);
    }

    #[test]
    fn ray_hit_test_selects_closest_alive_target_and_guards_non_finite() {
        let targets = [
            CombatTarget {
                id: 1,
                pos_xz: [0.0, 20.0],
                radius_m: 1.5,
                health: 0, // dead -> ignored
            },
            CombatTarget {
                id: 2,
                pos_xz: [0.5, 30.0],
                radius_m: 1.0,
                health: 100,
            },
            CombatTarget {
                id: 3,
                pos_xz: [-0.4, 15.0],
                radius_m: 1.0,
                health: 50,
            },
            CombatTarget {
                id: 4,
                pos_xz: [0.0, 0.2], // too close (< 0.5m)
                radius_m: 1.0,
                health: 50,
            },
            CombatTarget {
                id: 5,
                pos_xz: [0.0, 100.0], // beyond max_range
                radius_m: 2.0,
                health: 50,
            },
        ];

        // Yaw = 0 => forward [0, 1] (+Z). Target id 3 at z=15 is closer than id 2 at z=30.
        assert_eq!(
            CombatState::ray_hit_test_xz([0.0, 0.0], 0.0, 75.0, &targets),
            Some(2)
        );
        // Aiming opposite direction misses all.
        assert_eq!(
            CombatState::ray_hit_test_xz([0.0, 0.0], std::f32::consts::PI, 75.0, &targets),
            None
        );
        // Non-finite inputs are safely rejected.
        assert_eq!(
            CombatState::ray_hit_test_xz([f32::NAN, 0.0], 0.0, 75.0, &targets),
            None
        );
        assert_eq!(
            CombatState::ray_hit_test_xz([0.0, 0.0], f32::INFINITY, 75.0, &targets),
            None
        );
    }

    #[test]
    fn colt_and_thompson_fire_hit_defeat_and_cooldowns() {
        let mut combat = CombatState::default();
        let mut targets = [CombatTarget {
            id: 42,
            pos_xz: [0.0, 12.0],
            radius_m: 1.2,
            health: 75,
        }];

        // Shot 1: Colt 1911 deals 40 damage -> target health 35, toast "ZÁSAH!".
        let out1 = combat.step_combat(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_COLT_1911,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out1.shot_fired);
        assert_eq!(out1.hit_target_id, Some(42));
        assert!(!out1.enemy_defeated);
        assert_eq!(targets[0].health, 35);
        assert_eq!(combat.fire_cooldown_ms, COLT_FIRE_COOLDOWN_MS);
        assert_eq!(combat.muzzle_flash_ms, MUZZLE_FLASH_DURATION_MS);
        assert!((combat.recoil_pitch_rad - COLT_RECOIL_PITCH_RAD).abs() < 1e-6);
        assert_eq!(combat.active_toast(), Some("ZÁSAH!"));

        // Firing again while cooldown active is blocked.
        let out_blocked = combat.step_combat(
            100,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_COLT_1911,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(!out_blocked.shot_fired);
        assert_eq!(combat.shots_fired, 1);

        // Wait out remaining cooldown (140ms) and fire Thompson (25 dmg -> 10 hp).
        let out2 = combat.step_combat(
            140,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_THOMPSON_1928,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out2.shot_fired);
        assert_eq!(targets[0].health, 10);
        assert_eq!(combat.fire_cooldown_ms, THOMPSON_FIRE_COOLDOWN_MS);

        // Wait 90ms and finish enemy with Thompson (25 dmg -> 0 hp).
        let out3 = combat.step_combat(
            90,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_THOMPSON_1928,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out3.shot_fired);
        assert!(out3.enemy_defeated);
        assert_eq!(targets[0].health, 0);
        assert_eq!(combat.enemies_defeated, 1);
        assert_eq!(combat.hits_landed, 3);
        assert_eq!(combat.shots_fired, 3);
        assert_eq!(combat.active_toast(), Some("NEPŘÍTEL ZNEŠKODNĚN"));
    }

    #[test]
    fn manual_reload_blocks_fire_until_complete() {
        let mut combat = CombatState::default();
        let mut targets = [];

        let out_start = combat.step_combat(
            16,
            [0.0, 0.0],
            0.0,
            false,
            false,
            true,
            SLOT_COLT_1911,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out_start.reload_started);
        assert!(!out_start.reload_completed);
        assert!(combat.is_reloading());
        assert_eq!(combat.reload_remaining_ms, RELOAD_DURATION_MS);

        // Attempt to fire mid-reload fails.
        let out_mid = combat.step_combat(
            450,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_COLT_1911,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(!out_mid.shot_fired);
        assert!(!out_mid.reload_completed);
        assert!(combat.is_reloading());

        // Finish reload and fire on the same tick.
        let out_done = combat.step_combat(
            450,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_COLT_1911,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out_done.reload_completed);
        assert!(out_done.shot_fired);
        assert!(!combat.is_reloading());
    }

    #[test]
    fn milestone45_live_morello_burst_leaves_the_escape_window_to_the_vehicle_tick() {
        let mut combat = CombatState {
            car_health: 4.0,
            ..CombatState::default()
        };
        let result = combat.step_combat(
            1400,
            [0.0, 0.0],
            0.0,
            CombatVehicle::Live,
            false,
            false,
            SLOT_COLT_1911,
            false,
            false,
            &mut [],
            Some([0.0, 15.0]),
        );
        assert!(result.hostile_burst_fired);
        assert_eq!(combat.car_health, 0.0);
        assert_eq!(combat.player_health, 100);
        assert!(!result.became_game_over && !combat.game_over);
    }

    #[test]
    fn morello_pursuer_bursts_and_car_destruction_game_over() {
        let mut combat = CombatState::default();
        let mut targets = [];

        // Out of range (50m > 42m): no burst.
        let out_far = combat.step_combat(
            1500,
            [0.0, 0.0],
            0.0,
            true,
            false,
            false,
            SLOT_COLT_1911,
            false,
            false,
            &mut targets,
            Some([0.0, 50.0]),
        );
        assert!(!out_far.hostile_burst_fired);
        assert!((combat.car_health - 100.0).abs() < 1e-6);

        // Within 42m, in car: burst every 1400ms deals 6.0 car damage.
        let out_car = combat.step_combat(
            1400,
            [0.0, 0.0],
            0.0,
            true,
            false,
            false,
            SLOT_COLT_1911,
            false,
            false,
            &mut targets,
            Some([10.0, 20.0]),
        );
        assert!(out_car.hostile_burst_fired);
        assert!((combat.car_health - 94.0).abs() < 1e-5);
        assert_eq!(combat.active_toast(), Some("MORELLO STŘÍLÍ!"));

        // Within 42m, on foot: deals 8 player damage.
        let out_foot = combat.step_combat(
            1400,
            [0.0, 0.0],
            0.0,
            false,
            false,
            false,
            SLOT_COLT_1911,
            false,
            false,
            &mut targets,
            Some([5.0, 5.0]),
        );
        assert!(out_foot.hostile_burst_fired);
        assert_eq!(combat.player_health, 92);
        assert_eq!(combat.damage_flash_ms, DAMAGE_FLASH_DURATION_MS);

        // Destroying car while inside splashes player damage and triggers game over.
        combat.car_health = 4.0;
        let out_boom = combat.step_combat(
            1400,
            [0.0, 0.0],
            0.0,
            true,
            false,
            false,
            SLOT_COLT_1911,
            false,
            false,
            &mut targets,
            Some([0.0, 15.0]),
        );
        assert!(out_boom.hostile_burst_fired);
        assert!(out_boom.became_game_over);
        assert!(combat.game_over);
        assert_eq!(combat.car_health, 0.0);
        assert_eq!(
            combat.player_health,
            92 - CAR_DESTROYED_PLAYER_SPLASH_DAMAGE
        );
    }

    #[test]
    fn fuel_depletes_gently_only_when_in_car() {
        let mut combat = CombatState::default();
        let start_fuel = combat.car_fuel;

        combat.step_fuel(10_000, false, 60.0);
        assert!((combat.car_fuel - start_fuel).abs() < 1e-6);

        // 10s at idle: ~0.005 burned.
        combat.step_fuel(10_000, true, 0.0);
        let after_idle = combat.car_fuel;
        assert!(after_idle < start_fuel);
        assert!((start_fuel - after_idle - 0.005).abs() < 1e-5);

        // 10s at 60 km/h burns faster than idle.
        combat.step_fuel(10_000, true, 60.0);
        let burned_driving = after_idle - combat.car_fuel;
        assert!(burned_driving > 0.005);
        assert!(combat.car_fuel >= 0.0);
    }

    #[test]
    fn pump_shotgun_stats_range_cooldown_and_recoil() {
        assert!(!is_melee_slot(SLOT_COLT_1911));
        assert!(!is_melee_slot(SLOT_THOMPSON_1928));
        assert!(!is_melee_slot(SLOT_PUMP_SHOTGUN));
        assert!(is_melee_slot(SLOT_BASEBALL_BAT));

        let mut combat = CombatState::default();
        // Target beyond 28m range is missed by the Pump Shotgun.
        let mut far_targets = [CombatTarget {
            id: 10,
            pos_xz: [0.0, 32.0],
            radius_m: 1.2,
            health: 100,
        }];
        let out_miss = combat.step_combat(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_PUMP_SHOTGUN,
            true,
            true,
            &mut far_targets,
            None,
        );
        assert!(out_miss.shot_fired);
        assert!(!out_miss.melee_swung);
        assert_eq!(out_miss.hit_target_id, None);
        assert_eq!(far_targets[0].health, 100);
        assert_eq!(combat.fire_cooldown_ms, SHOTGUN_FIRE_COOLDOWN_MS);
        assert_eq!(combat.muzzle_flash_ms, MUZZLE_FLASH_DURATION_MS);
        assert_eq!(combat.melee_swing_ms, 0);
        assert!((combat.recoil_pitch_rad - SHOTGUN_RECOIL_PITCH_RAD).abs() < 1e-6);

        // Cooldown blocks firing before 650ms elapses.
        let mut close_targets = [CombatTarget {
            id: 11,
            pos_xz: [0.0, 20.0],
            radius_m: 1.2,
            health: 100,
        }];
        let out_blocked = combat.step_combat(
            500,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_PUMP_SHOTGUN,
            true,
            true,
            &mut close_targets,
            None,
        );
        assert!(!out_blocked.shot_fired);
        assert_eq!(close_targets[0].health, 100);

        // After full 650ms cooldown, target within 28m takes 65 damage.
        let out_hit = combat.step_combat(
            150,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_PUMP_SHOTGUN,
            true,
            true,
            &mut close_targets,
            None,
        );
        assert!(out_hit.shot_fired);
        assert_eq!(out_hit.hit_target_id, Some(11));
        assert!(!out_hit.enemy_defeated);
        assert_eq!(close_targets[0].health, 35);
        assert_eq!(combat.shots_fired, 2);
        assert_eq!(combat.hits_landed, 1);
    }

    #[test]
    fn baseball_bat_melee_swing_range_damage_no_muzzle_flash_and_unarmed_punch() {
        let mut combat = CombatState::default();
        // Reloading a melee slot is ignored.
        let mut targets = [
            CombatTarget {
                id: 20,
                pos_xz: [0.0, 4.0], // beyond 2.8m bat range
                radius_m: 1.0,
                health: 80,
            },
            CombatTarget {
                id: 21,
                pos_xz: [0.0, 2.2], // within 2.8m bat range and 2.4m fist range
                radius_m: 1.0,
                health: 80,
            },
        ];

        // Swing Baseball Bat: hits id 21 for 45 damage (80 -> 35), no muzzle flash, no shot_fired.
        let out_bat = combat.step_combat(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            true,
            SLOT_BASEBALL_BAT,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(!out_bat.reload_started);
        assert!(!out_bat.shot_fired);
        assert!(out_bat.melee_swung);
        assert_eq!(out_bat.hit_target_id, Some(21));
        assert!(!out_bat.enemy_defeated);
        assert_eq!(targets[0].health, 80);
        assert_eq!(targets[1].health, 35);
        assert_eq!(combat.fire_cooldown_ms, BAT_SWING_COOLDOWN_MS);
        assert_eq!(combat.melee_swing_ms, MELEE_SWING_DURATION_MS);
        assert!(combat.is_melee_swinging());
        assert_eq!(combat.muzzle_flash_ms, 0);
        assert_eq!(combat.shots_fired, 0);
        assert!((combat.recoil_pitch_rad - BAT_RECOIL_PITCH_RAD).abs() < 1e-6);

        // Swing timer decays by dt_ms.
        let out_decay = combat.step_combat(
            200,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_BASEBALL_BAT,
            true,
            false,
            &mut targets,
            None,
        );
        assert!(!out_decay.melee_swung);
        assert_eq!(combat.melee_swing_ms, 180);

        // Advance past remaining 220ms cooldown (420ms total) and finish id 21 -> 0 hp.
        let out_bat2 = combat.step_combat(
            220,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_BASEBALL_BAT,
            true,
            false,
            &mut targets,
            None,
        );
        assert!(out_bat2.melee_swung);
        assert!(out_bat2.enemy_defeated);
        assert_eq!(targets[1].health, 0);
        assert_eq!(combat.enemies_defeated, 1);
        assert_eq!(combat.muzzle_flash_ms, 0);

        // Next swing only has target id 20 at 4.0m (> 2.8m) -> misses.
        let out_bat_miss = combat.step_combat(
            420,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_BASEBALL_BAT,
            true,
            false,
            &mut targets,
            None,
        );
        assert!(out_bat_miss.melee_swung);
        assert_eq!(out_bat_miss.hit_target_id, None);
        assert_eq!(targets[0].health, 80);

        // Unarmed punch helper hits close target for 20 damage with 350ms cooldown and 380ms swing.
        combat.fire_cooldown_ms = 0;
        combat.melee_swing_ms = 0;
        let mut punch_targets = [CombatTarget {
            id: 30,
            pos_xz: [0.0, 2.0],
            radius_m: 1.0,
            health: 20,
        }];
        let out_punch = combat.step_unarmed_punch([0.0, 0.0], 0.0, &mut punch_targets);
        assert!(out_punch.melee_swung);
        assert!(!out_punch.shot_fired);
        assert_eq!(out_punch.hit_target_id, Some(30));
        assert!(out_punch.enemy_defeated);
        assert_eq!(punch_targets[0].health, 0);
        assert_eq!(combat.fire_cooldown_ms, MELEE_FIST_COOLDOWN_MS);
        assert_eq!(combat.melee_swing_ms, MELEE_SWING_DURATION_MS);
        assert_eq!(combat.muzzle_flash_ms, 0);
    }

    #[test]
    fn throwable_weapon_slots_loadout_and_step_combat_cooldowns() {
        assert_eq!(WEAPON_SLOT_MOLOTOV, 5);
        assert_eq!(WEAPON_SLOT_GRENADE, 6);
        assert!(is_throwable_slot(SLOT_MOLOTOV));
        assert!(is_throwable_slot(SLOT_GRENADE));
        assert!(!is_throwable_slot(SLOT_COLT_1911));
        assert!(!is_throwable_slot(SLOT_BASEBALL_BAT));
        assert_eq!(
            throwable_kind_for_slot(SLOT_MOLOTOV),
            Some(ThrowableKind::Molotov)
        );
        assert_eq!(
            throwable_kind_for_slot(SLOT_GRENADE),
            Some(ThrowableKind::FragGrenade)
        );
        assert_eq!(throwable_kind_for_slot(SLOT_PUMP_SHOTGUN), None);

        let mut loadout = WeaponLoadout::default();
        assert!(loadout.holstered);
        assert!(!loadout.select_and_draw(0));
        assert!(!loadout.select_and_draw(7));
        assert!(loadout.holstered);

        // Keys 1..=4 remain valid.
        for key in 1..=4 {
            assert!(loadout.select_and_draw(key));
            assert!(!loadout.holstered);
            assert_eq!(loadout.active_slot, usize::from(key - 1));
        }

        // Key 5 = Molotov (ammo 4, max 8, label "MOLOTOV", cooldown 650 ms).
        assert!(loadout.select_and_draw(WEAPON_SLOT_MOLOTOV));
        assert_eq!(loadout.active_slot, SLOT_MOLOTOV);
        assert_eq!(loadout.active().label, "MOLOTOV");
        assert_eq!(loadout.active().loaded, 4);
        assert_eq!(loadout.active().max_ammo, 8);
        assert_eq!(loadout.active().cooldown_ms, 650);
        assert!(loadout.can_fire_now());
        assert!(loadout.consume_one());
        assert_eq!(loadout.active().loaded, 3);
        assert_eq!(loadout.add_ammo(SLOT_MOLOTOV, 10), 5);
        assert_eq!(loadout.active().loaded, 8);

        // Key 6 = Frag Grenade (ammo 3, max 6, label "GRANÁT", cooldown 750 ms).
        assert!(loadout.select_and_draw(WEAPON_SLOT_GRENADE));
        assert_eq!(loadout.active_slot, SLOT_GRENADE);
        assert_eq!(loadout.active().label, "GRANÁT");
        assert_eq!(loadout.active().loaded, 3);
        assert_eq!(loadout.active().max_ammo, 6);
        assert_eq!(loadout.active().cooldown_ms, 750);
        assert!(loadout.can_fire_now());

        // Step combat with Molotov & Frag Grenade: emits throwable_thrown, no reload/muzzle flash.
        let mut combat = CombatState::default();
        let mut targets = [];
        let out_mol = combat.step_combat(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            true,
            SLOT_MOLOTOV,
            true,
            true,
            &mut targets,
            None,
        );
        assert_eq!(out_mol.throwable_thrown, Some(ThrowableKind::Molotov));
        assert!(!out_mol.shot_fired);
        assert!(!out_mol.melee_swung);
        assert!(!out_mol.reload_started);
        assert_eq!(combat.fire_cooldown_ms, MOLOTOV_COOLDOWN_MS);
        assert_eq!(combat.muzzle_flash_ms, 0);

        let out_gren = combat.step_combat(
            MOLOTOV_COOLDOWN_MS,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            SLOT_GRENADE,
            true,
            false,
            &mut targets,
            None,
        );
        assert_eq!(out_gren.throwable_thrown, Some(ThrowableKind::FragGrenade));
        assert_eq!(combat.fire_cooldown_ms, GRENADE_COOLDOWN_MS);
    }

    #[test]
    fn authentic_hit_body_part_multipliers_and_shotgun_close_range_rules() {
        assert!((HitBodyPart::Head.damage_multiplier() - 1.5).abs() < 1e-6);
        assert!((HitBodyPart::Body.damage_multiplier() - 1.0).abs() < 1e-6);
        assert!((HitBodyPart::Leg.damage_multiplier() - 0.5).abs() < 1e-6);
        assert!((HitBodyPart::Arm.damage_multiplier() - 0.3).abs() < 1e-6);

        // Colt 1911 (40 base damage) across body parts: no shotgun knockdown.
        assert_eq!(
            compute_authentic_shot_damage(SLOT_COLT_1911, 40.0, HitBodyPart::Head, 2.0),
            (60.0, false)
        );
        assert_eq!(
            compute_authentic_shot_damage(SLOT_COLT_1911, 40.0, HitBodyPart::Body, 2.0),
            (40.0, false)
        );
        assert_eq!(
            compute_authentic_shot_damage(SLOT_COLT_1911, 40.0, HitBodyPart::Leg, 2.0),
            (20.0, false)
        );
        let (arm_dmg, arm_kd) =
            compute_authentic_shot_damage(SLOT_COLT_1911, 40.0, HitBodyPart::Arm, 2.0);
        assert!((arm_dmg - 12.0).abs() < 1e-5);
        assert!(!arm_kd);

        // Pump Shotgun (ITEMF_CLOSE_RANGE):
        // - >= 5.0m: standard body-part scaling, no knockdown.
        let (far_dmg, far_kd) =
            compute_authentic_shot_damage(SLOT_PUMP_SHOTGUN, 65.0, HitBodyPart::Body, 5.0);
        assert!((far_dmg - 65.0).abs() < 1e-5);
        assert!(!far_kd);

        // - 3.0m <= dist < 5.0m (dist² in [9, 25)): knockdown = true, normal damage.
        let (mid_dmg, mid_kd) =
            compute_authentic_shot_damage(SLOT_PUMP_SHOTGUN, 65.0, HitBodyPart::Leg, 4.0);
        assert!((mid_dmg - 32.5).abs() < 1e-5);
        assert!(mid_kd);

        // - dist < 3.0m (dist² < 9.0): knockdown = true AND instant lethal (>= 100.0).
        let (pb_dmg, pb_kd) =
            compute_authentic_shot_damage(SLOT_PUMP_SHOTGUN, 65.0, HitBodyPart::Arm, 2.5);
        assert!(pb_dmg >= 100.0);
        assert!(pb_kd);

        // Non-finite / non-positive base damage safely yields (0.0, false).
        assert_eq!(
            compute_authentic_shot_damage(SLOT_PUMP_SHOTGUN, f32::NAN, HitBodyPart::Head, 1.0),
            (0.0, false)
        );
        assert_eq!(
            compute_authentic_shot_damage(SLOT_PUMP_SHOTGUN, -5.0, HitBodyPart::Head, 1.0),
            (0.0, false)
        );
    }

    #[test]
    fn heal_player_clamps_at_100_clears_low_hp_danger_and_returns_actual_healed() {
        let mut combat = CombatState::default();
        assert!(!combat.is_low_hp_danger());
        assert_eq!(combat.heal_player(50), 0);

        // Drop player to 20 HP -> low-HP danger state active.
        combat.apply_player_damage(80);
        assert_eq!(combat.player_health, 20);
        assert!(combat.is_low_hp_danger());
        assert!(combat.damage_flash_ms > 0);
        assert!(combat.blood_splash_ms > 0);

        // Heal by 50 -> 70 HP, returns 50, clears low-HP danger & flashes.
        assert_eq!(combat.heal_player(50), 50);
        assert_eq!(combat.player_health, 70);
        assert!(!combat.is_low_hp_danger());
        assert_eq!(combat.damage_flash_ms, 0);
        assert_eq!(combat.blood_splash_ms, 0);

        // Heal by 50 again -> clamps at 100, returns actual 30.
        assert_eq!(combat.heal_player(50), 30);
        assert_eq!(combat.player_health, 100);

        // Cannot heal once dead / game_over.
        combat.apply_player_damage(100);
        assert!(combat.game_over);
        assert_eq!(combat.heal_player(50), 0);
        assert_eq!(combat.player_health, 0);
    }

    #[test]
    fn hostile_ai_filtered_fire_preserves_targets_cadence_and_other_shooters() {
        let mut tracker = HostileAiTracker::new();
        let officer = HostileCombatant::new(1, [1.0, 0.0, 0.0], 85);
        let guard = HostileCombatant::new(2, [0.0, 0.0, 4.0], 65);
        assert!(tracker.register_shooter(officer));
        assert!(tracker.register_shooter(guard));
        let mut only_guard = HostileAiTracker::new();
        assert!(only_guard.register_shooter(guard));
        let events = tracker.tick_filtered(2000, [0.0; 3], true, |s| s.id != officer.id);
        assert_eq!(events, only_guard.tick(2000, [0.0; 3], true));
        assert_eq!(events.len(), 1);
        assert_eq!(tracker.shooters()[0], officer);
        assert_eq!(tracker.shooters()[1], only_guard.shooters()[0]);
        assert!(tracker.update_shooter_pos(officer.id, officer.pos, 42));
        assert!(tracker.tick(1000, [0.0; 3], true).is_empty());
        assert_eq!(
            tracker.tick(100, [0.0; 3], true)[0].shooter_pos,
            officer.pos
        );
        assert_eq!(tracker.shooters()[0].health, 42);
        tracker.tick_filtered(100, [0.0; 3], true, |_| false);
        assert!(tracker.shooters().iter().all(|s| !s.alerted));
    }

    #[test]
    fn hostile_ai_tracker_range_cadence_accuracy_capacity_and_blood_splash() {
        let mut tracker = HostileAiTracker::new();

        // Accuracy strictly scales down with distance and drops to 0 beyond 32 m.
        let p_close = HostileAiTracker::hit_probability(0.8, 3.0);
        let p_mid = HostileAiTracker::hit_probability(0.8, 16.0);
        let p_far = HostileAiTracker::hit_probability(0.8, 31.0);
        assert!(p_close > p_mid);
        assert!(p_mid > p_far);
        assert!(p_far > 0.0);
        assert_eq!(HostileAiTracker::hit_probability(0.8, 32.5), 0.0);

        // Shooter beyond 32m does not engage or fire.
        assert!(tracker.register_shooter(HostileCombatant::new(1, [0.0, 0.0, 40.0], 100)));
        assert!(tracker.tick(2000, [0.0, 0.0, 0.0], true).is_empty());
        assert!(!tracker.shooters()[0].alerted);

        // Move shooter inside 32m: fires within 1100..=1800 ms cadence and triggers blood splash on hit.
        assert!(tracker.update_shooter_pos(1, [0.0, 0.0, 6.0], 100));
        let mut total_events = 0usize;
        let mut total_hits = 0usize;
        let mut saw_blood_splash = false;
        for _ in 0..40 {
            let events = tracker.tick(200, [0.0, 0.0, 0.0], true);
            for ev in events {
                total_events += 1;
                assert_eq!(ev.shooter_pos, [0.0, 0.0, 6.0]);
                assert_eq!(ev.target_pos, [0.0, 0.0, 0.0]);
                if ev.hit_player {
                    total_hits += 1;
                    assert!(ev.damage > 0.0);
                    assert!((BLOOD_SPLASH_MIN_MS..=BLOOD_SPLASH_MAX_MS)
                        .contains(&tracker.blood_splash_ms));
                    saw_blood_splash = true;
                } else {
                    assert_eq!(ev.damage, 0.0);
                }
            }
            let next_timer = tracker.shooters()[0].fire_timer_ms;
            assert!(next_timer <= HOSTILE_FIRE_CADENCE_MAX_MS);
        }
        assert!(total_events >= 4);
        assert!(total_hits >= 1);
        assert!(saw_blood_splash);

        // Fixed capacity of 16 active shooters enforced.
        tracker.clear();
        for id in 1..=20u32 {
            let ok = tracker.register_shooter(HostileCombatant::new(id, [id as f32, 0.0, 5.0], 80));
            if id <= MAX_HOSTILE_SHOOTERS as u32 {
                assert!(ok);
            } else {
                assert!(!ok);
            }
        }
        assert_eq!(tracker.active_count(), MAX_HOSTILE_SHOOTERS);
    }

    #[test]
    fn full_15_weapon_arsenal_specs_equip_cycle_and_close_range_damage() {
        assert_eq!(MAFIA_WEAPON_SPECS.len(), 15);

        // Verify all 15 authentic retail predmety.def item IDs are unique and present.
        let expected_ids = [2u16, 3, 4, 25, 6, 8, 7, 9, 10, 11, 12, 13, 14, 5, 15];
        for id in expected_ids {
            assert!(
                mafia_weapon_spec(id).is_some(),
                "missing weapon spec for item_id {id}"
            );
        }
        assert!(mafia_weapon_spec(99).is_none());

        let mut loadout = WeaponLoadout::default();
        assert_eq!(loadout.slot_item_ids, [9, 10, 11, 4, 5, 15]);
        assert_eq!(loadout.active_item_id(), GAMEITEM_COLT_1911);
        assert!(!loadout.active_has_scope());
        assert!(!loadout.active_is_rifle());
        assert!(!loadout.active_is_close_range());

        // Equip Mosin-Nagant (14): unlocks bit 14, places in slot 1 (SMG/Rifle), sets scope & rifle flags.
        assert!(loadout.equip_item_id(GAMEITEM_MOSIN_NAGANT, true));
        assert_eq!(loadout.active_slot, SLOT_THOMPSON_1928);
        assert_eq!(loadout.active_item_id(), GAMEITEM_MOSIN_NAGANT);
        assert_eq!(loadout.active().label, "MOSIN-NAGANT");
        assert_eq!(loadout.active().loaded, 5);
        assert_eq!(loadout.active().reserve, 30);
        assert_eq!(loadout.active().cooldown_ms, 1050);
        assert!(loadout.active_has_scope());
        assert!(loadout.active_is_rifle());
        assert!(!loadout.active_is_close_range());
        assert!(loadout.is_weapon_unlocked(GAMEITEM_MOSIN_NAGANT));

        // Equip Springfield (13): rifle without scope.
        assert!(loadout.equip_item_id(GAMEITEM_SPRINGFIELD, false));
        assert!(loadout.active_is_rifle());
        assert!(!loadout.active_has_scope());

        // Equip Sawed-Off Shotgun (12): slot 2, close_range = true, 2/30 ammo, 220ms cooldown.
        assert!(loadout.equip_item_id(GAMEITEM_SAWED_OFF, true));
        assert_eq!(loadout.active_slot, SLOT_PUMP_SHOTGUN);
        assert_eq!(loadout.active().loaded, 2);
        assert_eq!(loadout.active().reserve, 30);
        assert_eq!(loadout.active().cooldown_ms, 220);
        assert!(loadout.active_is_close_range());

        // Both Pump Shotgun (11) and Sawed-Off (12) get authentic <5m knockdown & <3m instant lethal.
        for shotgun_id in [GAMEITEM_PUMP_SHOTGUN, GAMEITEM_SAWED_OFF] {
            let (dmg_mid, kd_mid) =
                compute_authentic_shot_damage_for_item(shotgun_id, 75.0, HitBodyPart::Body, 4.0);
            assert!(kd_mid, "shotgun {shotgun_id} must knock down at 4m");
            assert!((dmg_mid - 75.0).abs() < 1e-5);

            let (dmg_pb, kd_pb) =
                compute_authentic_shot_damage_for_item(shotgun_id, 75.0, HitBodyPart::Arm, 2.0);
            assert!(kd_pb, "shotgun {shotgun_id} must knock down at 2m");
            assert!(
                dmg_pb >= CLOSE_RANGE_INSTANT_LETHAL_DAMAGE,
                "shotgun {shotgun_id} must be instant-lethal at 2m"
            );
        }

        // Cycle owned weapons forward and backward across unlocked arsenal.
        let before_cycle = loadout.active_item_id();
        let next_id = loadout.cycle_owned_weapon(1).expect("cycle forward");
        assert_ne!(next_id, before_cycle);
        let back_id = loadout.cycle_owned_weapon(-1).expect("cycle backward");
        assert_eq!(back_id, before_cycle);

        // Invalid item ID returns false.
        assert!(!loadout.equip_item_id(999, true));
    }

    #[test]
    fn cycling_same_slot_weapons_preserves_ammo_without_free_refill() {
        let mut loadout = WeaponLoadout::default();

        // Select Thompson (slot 1) and spend 3 rounds + 10 reserve.
        assert!(loadout.select_and_draw(WEAPON_SLOT_THOMPSON_1928));
        assert!(loadout.consume_one());
        assert!(loadout.consume_one());
        assert!(loadout.consume_one());
        loadout.slots[SLOT_THOMPSON_1928].reserve = 140;
        assert_eq!(loadout.active().loaded, 47);
        assert_eq!(loadout.active().reserve, 140);

        // Unlock & equip Mosin-Nagant (same slot 1) with full ammo, then fire 2 shots.
        assert!(loadout.equip_item_id(GAMEITEM_MOSIN_NAGANT, true));
        assert_eq!(loadout.active().loaded, 5);
        assert_eq!(loadout.active().reserve, 30);
        assert!(loadout.consume_one());
        assert!(loadout.consume_one());
        assert_eq!(loadout.active().loaded, 3);

        // Switch back to Thompson without refill: must restore (47, 140), NOT (50, 200).
        assert!(loadout.equip_item_id(GAMEITEM_THOMPSON_1928, false));
        assert_eq!(loadout.active().loaded, 47);
        assert_eq!(loadout.active().reserve, 140);

        // Cycle back to Mosin-Nagant via equip_item_id(..., false): must restore (3, 30).
        assert!(loadout.equip_item_id(GAMEITEM_MOSIN_NAGANT, false));
        assert_eq!(loadout.active().loaded, 3);
        assert_eq!(loadout.active().reserve, 30);

        // Explicit refill_ammo == true refills Mosin-Nagant to (5, 30).
        assert!(loadout.equip_item_id(GAMEITEM_MOSIN_NAGANT, true));
        assert_eq!(loadout.active().loaded, 5);
        assert_eq!(loadout.active().reserve, 30);
    }

    #[test]
    fn rifle_and_revolver_dispatch_by_item_id_differs_from_thompson_and_colt() {
        let thompson = weapon_spec_for_item_id(GAMEITEM_THOMPSON_1928);
        let springfield = weapon_spec_for_item_id(GAMEITEM_SPRINGFIELD);
        let mosin = weapon_spec_for_item_id(GAMEITEM_MOSIN_NAGANT);
        let magnum = weapon_spec_for_item_id(GAMEITEM_SW_MODEL_27);

        assert_eq!(thompson.slot_index, SLOT_THOMPSON_1928);
        assert_eq!(springfield.slot_index, SLOT_THOMPSON_1928);
        assert_eq!(mosin.slot_index, SLOT_THOMPSON_1928);
        assert_eq!(thompson.cooldown_ms, 90);
        assert_eq!(thompson.damage, 25);
        assert_eq!(springfield.cooldown_ms, 950);
        assert_eq!(springfield.damage, 80);
        assert_eq!(mosin.cooldown_ms, 1050);
        assert_eq!(mosin.damage, 100);
        assert!(springfield.spread_rad < thompson.spread_rad);
        assert!(mosin.spread_rad < springfield.spread_rad);
        assert_eq!(magnum.damage, 75);
        assert_eq!(magnum.cooldown_ms, 500);

        // Springfield M1903 sharing SLOT_THOMPSON_1928 must fire at 950ms and deal 80 dmg (not 90ms/25).
        let mut combat = CombatState::default();
        let mut targets = [CombatTarget {
            id: 701,
            pos_xz: [0.0, 25.0],
            radius_m: 1.0,
            health: 100,
        }];
        let out_sp = combat.step_combat_for_item(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            GAMEITEM_SPRINGFIELD,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out_sp.shot_fired);
        assert_eq!(targets[0].health, 20, "Springfield must deal 80 dmg");
        assert_eq!(combat.fire_cooldown_ms, 950);
        // Must remain blocked after 500ms (unlike Thompson's 90ms).
        let out_sp_blocked = combat.step_combat_for_item(
            500,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            GAMEITEM_SPRINGFIELD,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(!out_sp_blocked.shot_fired);

        // Mosin-Nagant deals 100 dmg (one-shot kill) with 1050ms bolt-action cooldown.
        let mut combat_m = CombatState::default();
        let mut targets_m = [CombatTarget {
            id: 702,
            pos_xz: [0.0, 40.0],
            radius_m: 1.0,
            health: 100,
        }];
        let out_m = combat_m.step_combat_for_item(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            GAMEITEM_MOSIN_NAGANT,
            true,
            true,
            &mut targets_m,
            None,
        );
        assert!(out_m.shot_fired);
        assert!(out_m.enemy_defeated);
        assert_eq!(targets_m[0].health, 0);
        assert_eq!(combat_m.fire_cooldown_ms, 1050);

        // Thompson still fires at 90ms and deals 25 dmg.
        let mut combat_t = CombatState::default();
        let mut targets_t = [CombatTarget {
            id: 703,
            pos_xz: [0.0, 20.0],
            radius_m: 1.0,
            health: 100,
        }];
        let out_t = combat_t.step_combat_for_item(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            GAMEITEM_THOMPSON_1928,
            true,
            true,
            &mut targets_t,
            None,
        );
        assert!(out_t.shot_fired);
        assert_eq!(targets_t[0].health, 75);
        assert_eq!(combat_t.fire_cooldown_ms, 90);
    }

    #[test]
    fn shotgun_fans_multiple_deterministic_spread_pellets() {
        let pump = weapon_spec_for_item_id(GAMEITEM_PUMP_SHOTGUN);
        let sawoff = weapon_spec_for_item_id(GAMEITEM_SAWED_OFF);
        assert_eq!(pump.pellets, 5);
        assert!(sawoff.pellets >= 5);
        assert!(sawoff.spread_rad > pump.spread_rad);

        let base_dir = [0.0, 0.0, 1.0];
        let dirs_a = generate_pellet_directions(GAMEITEM_PUMP_SHOTGUN, base_dir, 0.1, 7);
        let dirs_b = generate_pellet_directions(GAMEITEM_PUMP_SHOTGUN, base_dir, 0.1, 7);
        assert_eq!(dirs_a.len(), 5);
        assert_eq!(dirs_a, dirs_b, "pellet spread must be 100% deterministic");

        // Pellets must fan out into distinct unit directions (not identical rays).
        for (i, d) in dirs_a.iter().enumerate() {
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5, "pellet {i} must be unit length");
            for (j, other) in dirs_a.iter().enumerate() {
                if i != j {
                    let dot = d[0] * other[0] + d[1] * other[1] + d[2] * other[2];
                    assert!(dot < 0.99999, "pellets {i} and {j} must fan out");
                }
            }
        }

        // Two targets side by side at 15m can both be struck by fanned Sawed-Off pellets in one shot.
        let mut combat = CombatState::default();
        let mut targets = [
            CombatTarget {
                id: 801,
                pos_xz: [-0.65, 14.0],
                radius_m: 0.45,
                health: 100,
            },
            CombatTarget {
                id: 802,
                pos_xz: [0.65, 14.0],
                radius_m: 0.45,
                health: 100,
            },
        ];
        let out = combat.step_combat_for_item(
            16,
            [0.0, 0.0],
            0.0,
            false,
            true,
            false,
            GAMEITEM_SAWED_OFF,
            true,
            true,
            &mut targets,
            None,
        );
        assert!(out.shot_fired);
        assert!(
            targets[0].health < 100 && targets[1].health < 100,
            "spread pellets must hit both side-by-side targets: {:?}",
            targets
        );
    }

    #[test]
    fn ray_hit_test_3d_classifies_head_body_legs_and_misses_sky_and_ground() {
        let feet = [0.0, 0.0, 12.0];
        let height = DEFAULT_TARGET_HEIGHT_M; // 1.80m -> Head [1.44, 1.80], Body [0.72, 1.44), Legs [0.0, 0.72)
        let radius = 0.45;
        let origin = [0.0, 1.35, 0.0];

        // 1. Aiming up into the sky (pitch = -0.45 rad -> dir.y = +0.435) misses the street target completely.
        let sky_dir = cam_dir_from_yaw_pitch(0.0, -0.45);
        assert_eq!(
            ray_hit_test_3d(origin, sky_dir, feet, height, radius, 75.0),
            None,
            "aiming into the sky must miss street target"
        );

        // 2. Aiming steeply down into the ground (pitch = +0.45 rad) misses the street target.
        let ground_dir = cam_dir_from_yaw_pitch(0.0, 0.45);
        assert_eq!(
            ray_hit_test_3d(origin, ground_dir, feet, height, radius, 75.0),
            None,
            "aiming into the ground must miss street target"
        );

        // 3. Aiming at head height (y = 1.65 at z = 12.0) hits HitZone::Head.
        let head_dir = [0.0, 1.65 - origin[1], 12.0];
        let (head_dist, head_zone) = ray_hit_test_3d(origin, head_dir, feet, height, radius, 75.0)
            .expect("head-level shot must hit");
        assert_eq!(head_zone, HitZone::Head);
        assert!((head_dist - (12.0 - radius)).abs() < 0.1);

        // 4. Aiming level at torso height (y = 1.10 at z = 12.0) hits HitZone::Body.
        let body_dir = [0.0, 1.10 - origin[1], 12.0];
        let (_, body_zone) = ray_hit_test_3d(origin, body_dir, feet, height, radius, 75.0)
            .expect("torso-level shot must hit");
        assert_eq!(body_zone, HitZone::Body);

        // 5. Aiming at legs (y = 0.35 at z = 12.0) hits HitZone::Legs.
        let legs_dir = [0.0, 0.35 - origin[1], 12.0];
        let (_, legs_zone) = ray_hit_test_3d(origin, legs_dir, feet, height, radius, 75.0)
            .expect("leg-level shot must hit");
        assert_eq!(legs_zone, HitZone::Legs);

        // 6. Elevated target on a balcony (feet_y = 4.0): level shot misses, aimed-up shot hits Head!
        let balcony_feet = [0.0, 4.0, 12.0];
        assert_eq!(
            ray_hit_test_3d(origin, [0.0, 0.0, 1.0], balcony_feet, height, radius, 75.0),
            None
        );
        let balcony_head_dir = [0.0, (4.0 + 1.65) - origin[1], 12.0];
        let (_, balcony_zone) =
            ray_hit_test_3d(origin, balcony_head_dir, balcony_feet, height, radius, 75.0)
                .expect("aiming up at balcony target must hit");
        assert_eq!(balcony_zone, HitZone::Head);

        // 7. Non-finite inputs safely return None.
        assert_eq!(
            ray_hit_test_3d(
                [f32::NAN, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                feet,
                height,
                radius,
                75.0
            ),
            None
        );
    }

    #[test]
    fn tactical_hostile_ai_enforces_los_reload_crouch_aim_height_and_strafing() {
        let mut tracker = HostileAiTracker::new();
        let mut shooter: HostileShooter = HostileCombatant::new(10, [0.0, 0.0, 12.0], 100);
        shooter.mag_ammo = 2;
        shooter.max_mag_ammo = 2;
        shooter.fire_timer_ms = 100;
        assert!(tracker.register_shooter(shooter));

        // 1. Blocked LOS prevents firing and preserves magazine ammo completely.
        let mut los_queries = Vec::new();
        let blocked = tracker.step_hostiles_tactical(200, [0.0, 0.0, 0.0], false, |from, to| {
            los_queries.push((from, to));
            false
        });
        assert!(blocked.is_empty());
        assert_eq!(los_queries.len(), 1);
        assert!(
            (los_queries[0].1[1] - HOSTILE_STANDING_AIM_HEIGHT_M).abs() < 1e-5,
            "standing player aim height must be +1.35m"
        );
        assert_eq!(tracker.shooters()[0].mag_ammo, 2);
        assert!(!tracker.shooters()[0].alerted);

        // 2. Clear LOS with crouching player targets lowered aim height (+0.88m) & strafes laterally.
        let pos_before = tracker.shooters()[0].pos;
        let shot1 = tracker.step_hostiles_tactical(200, [0.0, 0.0, 0.0], true, |_, _| true);
        assert_eq!(shot1.len(), 1);
        assert!(
            (shot1[0].target_pos[1] - HOSTILE_CROUCHING_AIM_HEIGHT_M).abs() < 1e-5,
            "crouching player aim height must be +0.88m, got {}",
            shot1[0].target_pos[1]
        );
        assert_eq!(tracker.shooters()[0].mag_ammo, 1);
        assert!(
            (tracker.shooters()[0].pos[0] - pos_before[0]).abs() > 0.05,
            "exposed shooter should strafe laterally along X"
        );

        // 3. Emptying the last round triggers reload_remaining_ms and crouching cover posture.
        tracker.shooters_mut()[0].fire_timer_ms = 100;
        let shot2 = tracker.step_hostiles_tactical(150, [0.0, 0.0, 0.0], false, |_, _| true);
        assert_eq!(shot2.len(), 1);
        assert!((shot2[0].target_pos[1] - HOSTILE_STANDING_AIM_HEIGHT_M).abs() < 1e-5);
        assert_eq!(tracker.shooters()[0].mag_ammo, 0);
        assert_eq!(
            tracker.shooters()[0].reload_remaining_ms,
            HOSTILE_RELOAD_DURATION_MS
        );
        assert!(tracker.shooters()[0].crouching);

        // 4. Cannot fire during reload window even with clear LOS.
        tracker.shooters_mut()[0].fire_timer_ms = 0;
        let mid_reload = tracker.step_hostiles_tactical(800, [0.0, 0.0, 0.0], false, |_, _| true);
        assert!(mid_reload.is_empty());
        assert_eq!(
            tracker.shooters()[0].reload_remaining_ms,
            HOSTILE_RELOAD_DURATION_MS - 800
        );
        assert!(tracker.shooters()[0].crouching);

        // 5. Completing reload restores magazine to max_mag_ammo and stands back up.
        let finish_reload =
            tracker.step_hostiles_tactical(800, [0.0, 0.0, 0.0], false, |_, _| true);
        assert!(finish_reload.is_empty());
        assert_eq!(tracker.shooters()[0].reload_remaining_ms, 0);
        assert_eq!(tracker.shooters()[0].mag_ammo, 2);
        assert!(!tracker.shooters()[0].crouching);

        // 6. Next tick can fire again after reload completes.
        let post_reload = tracker.step_hostiles_tactical(100, [0.0, 0.0, 0.0], false, |_, _| true);
        assert_eq!(post_reload.len(), 1);
        assert_eq!(tracker.shooters()[0].mag_ammo, 1);
    }

    #[test]
    fn melee_blocking_reduces_damage_by_75_percent_and_heavy_charge_deals_1_6x() {
        let mut combat = CombatState::default();

        // Blocking requires unarmed or melee weapon.
        assert!(!combat.set_melee_blocking(true, false));
        assert!(!combat.melee_blocking);
        assert!(combat.set_melee_blocking(true, true));
        assert!(combat.melee_blocking);

        // Incoming 40 melee damage is reduced by 75% to 10 damage while blocking.
        let blocked_dmg = combat.apply_incoming_melee_damage(40);
        assert_eq!(blocked_dmg, 10);
        assert_eq!(combat.player_health, 90);
        assert_eq!(combat.active_toast(), Some("ZABLOKOVÁNO!"));

        // Dropping block takes full unreduced 40 melee damage.
        assert!(!combat.set_melee_blocking(false, true));
        let unblocked_dmg = combat.apply_incoming_melee_damage(40);
        assert_eq!(unblocked_dmg, 40);
        assert_eq!(combat.player_health, 50);

        // Heavy melee charge ramps up to 600 ms and delivers 1.6x Baseball Bat damage (45 * 1.6 = 72).
        let mut targets = [CombatTarget {
            id: 901,
            pos_xz: [0.0, 2.0],
            radius_m: 1.0,
            health: 100,
        }];
        let (hold1, heavy1) = combat.step_melee_charge(
            300,
            true,
            true,
            Some(GAMEITEM_BASEBALL_BAT),
            [0.0, 0.0],
            0.0,
            &mut targets,
        );
        assert!(!hold1.melee_swung);
        assert!(!heavy1);
        assert_eq!(combat.melee_charge_ms, 300);
        assert!(!combat.is_melee_heavy_charged());

        // Holding past 600 ms clamps cleanly at MELEE_HEAVY_CHARGE_MAX_MS.
        let (hold2, _) = combat.step_melee_charge(
            500,
            true,
            true,
            Some(GAMEITEM_BASEBALL_BAT),
            [0.0, 0.0],
            0.0,
            &mut targets,
        );
        assert!(!hold2.melee_swung);
        assert_eq!(combat.melee_charge_ms, MELEE_HEAVY_CHARGE_MAX_MS);
        assert!(combat.is_melee_heavy_charged());
        assert!((combat.melee_charge_ratio() - 1.0).abs() < 1e-6);

        // Releasing delivers heavy backswing: 45 * 1.6 = 72 damage (100 -> 28 HP).
        let (rel_out, was_heavy) = combat.step_melee_charge(
            16,
            false,
            true,
            Some(GAMEITEM_BASEBALL_BAT),
            [0.0, 0.0],
            0.0,
            &mut targets,
        );
        assert!(rel_out.melee_swung);
        assert!(was_heavy);
        assert_eq!(rel_out.hit_target_id, Some(901));
        assert_eq!(targets[0].health, 28);
        assert_eq!(combat.melee_charge_ms, 0);
        assert_eq!(combat.active_toast(), Some("TĚŽKÝ ÚDER!"));
    }

    #[test]
    fn tactical_id_suppression_does_not_silence_adjacent_non_police_hostile() {
        let mut tracker = HostileAiTracker::new();
        let mut cop = HostileCombatant::new(300_000, [0.0, 0.0, 10.0], 85);
        cop.fire_timer_ms = 1;
        let mut gangster = HostileCombatant::new(42, [0.01, 0.0, 10.01], 80);
        gangster.fire_timer_ms = 1;
        tracker.register_shooter(cop);
        tracker.register_shooter(gangster);

        // Suppress only police officer id 300_000; adjacent gangster 42 at nearly identical XZ fires!
        let events = tracker.step_hostiles_tactical_by_id(
            100,
            [0.0, 0.0, 0.0],
            false,
            |shooter_id, _, _| shooter_id != 300_000,
        );
        assert_eq!(
            events.len(),
            1,
            "ID-based suppression must silence only the blocked police officer, not an adjacent hostile"
        );
        assert_eq!(tracker.shooters()[0].shots_fired, 0);
        assert_eq!(tracker.shooters()[1].shots_fired, 1);
    }

    #[test]
    fn filtered_unarmed_punch_skips_occluded_closer_target_and_hits_visible_target() {
        let mut combat = CombatState::default();
        let mut targets = [
            CombatTarget {
                id: 1001,
                pos_xz: [0.0, 1.0],
                radius_m: 0.8,
                health: 50,
            },
            CombatTarget {
                id: 1002,
                pos_xz: [0.0, 1.8],
                radius_m: 0.8,
                health: 50,
            },
        ];
        // Reject closer occluded/elevated target 1001 -> hits visible target 1002 cleanly.
        let out =
            combat.step_unarmed_punch_filtered([0.0, 0.0], 0.0, &mut targets, |t| t.id != 1001);
        assert!(out.melee_swung);
        assert_eq!(out.hit_target_id, Some(1002));
        assert_eq!(targets[0].health, 50);
        assert_eq!(targets[1].health, 50 - MELEE_FIST_DAMAGE);
    }
}
