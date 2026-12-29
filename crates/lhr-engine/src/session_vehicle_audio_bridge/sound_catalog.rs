//! Authentic Mafia 1 gameplay SFX, weapon, surface-footstep, and vehicle sound-bank catalog resolution.
#![forbid(unsafe_code)]

use super::bridge::GameplayAudioSlot;
use super::vehicle_6dof::clamp01;
use crate::combat_gameplay::{
    GAMEITEM_BASEBALL_BAT, GAMEITEM_COLT_DETECTIVE, GAMEITEM_CROWBAR, GAMEITEM_KNIFE,
    GAMEITEM_KNUCKLEDUSTER, GAMEITEM_MOSIN_NAGANT, GAMEITEM_PUMP_SHOTGUN, GAMEITEM_SAWED_OFF,
    GAMEITEM_SPRINGFIELD, GAMEITEM_SW_MODEL_10, GAMEITEM_SW_MODEL_27, GAMEITEM_THOMPSON_1928,
};
/// Default Mafia 1 gunshot WAV asset path (`Sounds/colt_l.wav`).
pub const SFX_GUNSHOT_PATH: &str = "sounds/colt_l.wav";

/// Default Mafia 1 car door WAV asset path (`Sounds/t-door.wav`).
pub const SFX_CAR_DOOR_PATH: &str = "sounds/t-door.wav";

/// Default Mafia 1 police siren WAV asset path (`Sounds/sirene1.wav`).
pub const SFX_SIREN_PATH: &str = "sounds/sirene1.wav";

/// Authentic 1930s 4-speed automatic gear upshift thresholds (`km/h`) used for
/// `C_Vehicle_sounds` engine RPM pitch modulation (`1->2`, `2->3`, `3->4`).
pub const VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH: [f32; 3] = [22.0, 48.0, 78.0];

/// Minimum smooth engine playback pitch ratio at idle (`C_Vehicle_sounds`).
pub const ENGINE_RPM_PITCH_MIN: f32 = 0.72;

/// Maximum smooth engine playback pitch ratio at redline (`C_Vehicle_sounds`).
pub const ENGINE_RPM_PITCH_MAX: f32 = 1.85;

/// Authentic retail Mafia 1 WAV paths resolved for each [`GameplayAudioSlot`],
/// preferring seamless `A0.dta` vehicle, weapon, and footstep loops over
/// cutscene foley WAVs (`01b_motoron.wav`, `014a_kroky1a.wav`, etc.).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameplaySoundPaths {
    pub engine: Option<String>,
    pub skid: Option<String>,
    pub horn: Option<String>,
    pub gear_shift: Option<String>,
    pub footstep: Option<String>,
    pub gunshot: Option<String>,
    pub car_door: Option<String>,
    pub siren: Option<String>,
    pub glass_shatter: Option<String>,
    pub vehicle_explosion: Option<String>,
    pub reload: Option<String>,
    pub car_crash: Option<String>,
}

impl GameplaySoundPaths {
    /// Return the selected WAV path for `slot`, if discovered.
    pub fn path_for(&self, slot: GameplayAudioSlot) -> Option<&str> {
        match slot {
            GameplayAudioSlot::Engine => self.engine.as_deref(),
            GameplayAudioSlot::Skid => self.skid.as_deref(),
            GameplayAudioSlot::Horn => self.horn.as_deref(),
            GameplayAudioSlot::GearShift => self.gear_shift.as_deref(),
            GameplayAudioSlot::Footstep => self.footstep.as_deref(),
            GameplayAudioSlot::Gunshot => self.gunshot.as_deref(),
            GameplayAudioSlot::CarDoor => self.car_door.as_deref(),
            GameplayAudioSlot::Siren => self.siren.as_deref(),
            GameplayAudioSlot::GlassShatter => self.glass_shatter.as_deref(),
            GameplayAudioSlot::VehicleExplosion => self.vehicle_explosion.as_deref(),
            GameplayAudioSlot::Reload => self.reload.as_deref(),
            GameplayAudioSlot::CarCrash => self.car_crash.as_deref(),
        }
    }

    /// Iterate gameplay audio slots with their selected optional WAV paths.
    pub fn iter_slots(&self) -> [(GameplayAudioSlot, Option<&str>); 12] {
        [
            (GameplayAudioSlot::Engine, self.engine.as_deref()),
            (GameplayAudioSlot::Skid, self.skid.as_deref()),
            (GameplayAudioSlot::Horn, self.horn.as_deref()),
            (GameplayAudioSlot::GearShift, self.gear_shift.as_deref()),
            (GameplayAudioSlot::Footstep, self.footstep.as_deref()),
            (GameplayAudioSlot::Gunshot, self.gunshot.as_deref()),
            (GameplayAudioSlot::CarDoor, self.car_door.as_deref()),
            (GameplayAudioSlot::Siren, self.siren.as_deref()),
            (
                GameplayAudioSlot::GlassShatter,
                self.glass_shatter.as_deref(),
            ),
            (
                GameplayAudioSlot::VehicleExplosion,
                self.vehicle_explosion.as_deref(),
            ),
            (GameplayAudioSlot::Reload, self.reload.as_deref()),
            (GameplayAudioSlot::CarCrash, self.car_crash.as_deref()),
        ]
    }
}

/// Number of dedicated per-weapon gunshot WAV pool slots cached alongside the
/// base Colt 1911 (`GameplayAudioSlot::Gunshot`) slot.
pub(super) const WEAPON_GUNSHOT_POOL_LEN: usize = 5;

/// Weapon audio family used to route per-weapon gunshot WAVs and fallback
/// pitch differentiation when a specific retail WAV is absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponSoundFamily {
    Colt1911,
    ColtDetective,
    Magnum,
    Thompson,
    Shotgun,
    Rifle,
    Melee,
}

impl WeaponSoundFamily {
    /// Map a retail `predmety.def` `item_id` to its weapon gunshot audio family.
    pub const fn from_item_id(item_id: u16) -> Self {
        match item_id {
            GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MODEL_10 => Self::ColtDetective,
            GAMEITEM_SW_MODEL_27 => Self::Magnum,
            GAMEITEM_THOMPSON_1928 => Self::Thompson,
            GAMEITEM_PUMP_SHOTGUN | GAMEITEM_SAWED_OFF => Self::Shotgun,
            GAMEITEM_SPRINGFIELD | GAMEITEM_MOSIN_NAGANT => Self::Rifle,
            GAMEITEM_KNUCKLEDUSTER | GAMEITEM_KNIFE | GAMEITEM_BASEBALL_BAT | GAMEITEM_CROWBAR => {
                Self::Melee
            }
            _ => Self::Colt1911,
        }
    }

    /// Pool index for weapon families that probe a dedicated retail `A0.dta` WAV.
    pub(super) const fn pool_index(self) -> Option<usize> {
        match self {
            Self::Thompson => Some(0),
            Self::Shotgun => Some(1),
            Self::Rifle => Some(2),
            Self::Magnum => Some(3),
            Self::Melee => Some(4),
            Self::Colt1911 | Self::ColtDetective => None,
        }
    }

    /// Retail `A0.dta` candidate WAV paths for this weapon family.
    const fn retail_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Thompson => &["sounds/tommy_1.wav", "sounds/tommy.wav"],
            Self::Shotgun => &[
                "sounds/shotgun1.wav",
                "sounds/shotgun.wav",
                "sounds/brok.wav",
            ],
            Self::Rifle => &["sounds/mosin.wav", "sounds/spring.wav", "sounds/rifle.wav"],
            Self::Magnum => &["sounds/magnum.wav", "sounds/sw27.wav"],
            Self::Melee => &["sounds/melee.wav", "sounds/hit1.wav"],
            Self::Colt1911 | Self::ColtDetective => &["sounds/colt_l.wav"],
        }
    }

    /// Fallback playback pitch ratio applied to `colt_l.wav` when a dedicated
    /// weapon WAV is not present in the archive, keeping every weapon audibly distinct.
    pub const fn fallback_pitch(self) -> f32 {
        match self {
            Self::Colt1911 => 1.0,
            Self::ColtDetective => 1.06,
            Self::Magnum => 0.85,
            Self::Thompson => 1.12,
            Self::Shotgun => 0.68,
            Self::Rifle => 0.78,
            Self::Melee => 1.25,
        }
    }

    pub(super) const POOLED_FAMILIES: [Self; WEAPON_GUNSHOT_POOL_LEN] = [
        Self::Thompson,
        Self::Shotgun,
        Self::Rifle,
        Self::Magnum,
        Self::Melee,
    ];
}

fn is_cutscene_foley_basename(base: &str) -> bool {
    base.as_bytes().first().is_some_and(u8::is_ascii_digit)
        || base.starts_with("copy of ")
        || base.starts_with("intro")
}

/// Select preferred seamless `A0.dta` gameplay WAV paths from a catalog of
/// `sounds/*.wav` asset paths, avoiding cutscene foley (`01b_motoron.wav`,
/// `014a_kroky1a.wav`, etc.) whenever clean loop/SFX candidates exist.
pub fn select_authentic_gameplay_sound_paths_from_catalog(
    asset_paths: &[String],
) -> GameplaySoundPaths {
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let find_preferred = |preferred: &[&str]| -> Option<String> {
        for &target in preferred {
            let target_base = target.rsplit('/').next().unwrap_or(target);
            if let Some((_, orig)) = wavs
                .iter()
                .find(|(lower, _)| lower == target || lower.rsplit('/').next() == Some(target_base))
            {
                return Some(orig.clone());
            }
        }
        None
    };

    let find_matching = |predicate: &dyn Fn(&str) -> bool| -> Option<String> {
        wavs.iter()
            .find(|(lower, _)| {
                let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
                predicate(base)
            })
            .map(|(_, orig)| orig.clone())
    };

    let engine = find_preferred(&[
        "sounds/fordt_0.wav",
        "sounds/forda_0.wav",
        "sounds/fordv8_0.wav",
        "sounds/chev6_0.wav",
        "sounds/engine1.wav",
    ])
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && ((base.contains("ford") && base.ends_with("_0.wav"))
                    || (base.contains("chev") && base.ends_with("_0.wav"))
                    || base.contains("engine")
                    || base.contains("motor")
                    || base.contains("mot_")
                    || base.contains("idle"))
        })
    })
    .or_else(|| {
        find_matching(&|base| {
            base.contains("engine")
                || base.contains("motor")
                || base.contains("mot_")
                || base.contains("idle")
        })
    });

    let skid = find_preferred(&["sounds/pneu.wav", "sounds/pneu1.wav", "sounds/slip1.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && !base.contains("punc")
                    && (base.contains("pneu")
                        || base.contains("slip")
                        || base.contains("skid")
                        || base.contains("smyk")
                        || base.contains("brzd"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("pneu")
                    || base.contains("slip")
                    || base.contains("skid")
                    || base.contains("smyk")
                    || base.contains("brzd")
            })
        });

    let horn = find_preferred(&["sounds/horn1.wav", "sounds/horn2.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && !base.contains("boat")
                    && (base.contains("horn") || base.contains("klakson"))
            })
        })
        .or_else(|| find_matching(&|base| base.contains("horn") || base.contains("klakson")));

    let gear_shift = find_preferred(&["sounds/gear1.wav", "sounds/gear2.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && (base.contains("gear") || base.contains("razen") || base.contains("shift"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("gear") || base.contains("razen") || base.contains("shift")
            })
        });

    let car_door = find_preferred(&["sounds/t-door.wav", "sounds/door01op.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && (base.contains("t-door")
                        || base.contains("cardoor")
                        || base.contains("door"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("t-door") || base.contains("cardoor") || base.contains("door")
            })
        });

    let siren = find_preferred(&["sounds/sirene1.wav", "sounds/sirene2.wav"])
        .or_else(|| {
            find_matching(&|base| !is_cutscene_foley_basename(base) && base.contains("siren"))
        })
        .or_else(|| find_matching(&|base| base.contains("siren")));

    let gunshot = find_preferred(&["sounds/colt_l.wav", "sounds/revolver_l.wav"])
        .or_else(|| {
            find_matching(&|base| {
                !is_cutscene_foley_basename(base)
                    && (base.contains("colt")
                        || base.contains("revolver")
                        || base.contains("gunshot"))
            })
        })
        .or_else(|| {
            find_matching(&|base| {
                base.contains("colt") || base.contains("revolver") || base.contains("gunshot")
            })
        });

    // Prefer clean non-cutscene footstep WAVs (excluding digit-prefixed cutscene
    // foley like `014a_kroky1a.wav`), with authentic `A0.dta` concrete steps
    // (`c_conc1_1.wav`, `t_conc1_1.wav`, `b_conc1.wav`) and safe last-resort fallback.
    let footstep = find_matching(&|base| {
        !is_cutscene_foley_basename(base)
            && (base.starts_with("step")
                || base.starts_with("walk")
                || base.starts_with("krok")
                || base.starts_with("foot")
                || base.contains("footstep"))
    })
    .or_else(|| {
        find_preferred(&[
            "sounds/c_conc1_1.wav",
            "sounds/t_conc1_1.wav",
            "sounds/b_conc1.wav",
            "sounds/c_conc1_2.wav",
            "sounds/t_conc1_2.wav",
        ])
    })
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && (base.contains("step")
                    || base.contains("walk")
                    || base.contains("krok")
                    || base.contains("foot"))
        })
    })
    .or_else(|| {
        find_matching(&|base| {
            base.contains("foot")
                || base.contains("step")
                || base.contains("krok")
                || base.contains("walk")
        })
    });

    let glass_shatter = find_preferred(&[
        "sounds/glass_1.wav",
        "sounds/glass1.wav",
        "sounds/glass.wav",
        "sounds/sklo1.wav",
        "sounds/sklo.wav",
    ])
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && (base.contains("glass")
                    || base.contains("sklo")
                    || base.contains("window")
                    || base.contains("okno"))
        })
    })
    .or_else(|| {
        find_matching(&|base| {
            base.contains("glass")
                || base.contains("sklo")
                || base.contains("window")
                || base.contains("okno")
        })
    });

    let reload = find_preferred(&[
        "sounds/c_reload.wav",
        "sounds/reload.wav",
        "sounds/t_reload.wav",
        "sounds/s_reload.wav",
        "sounds/colt_r.wav",
        "sounds/r_colt.wav",
    ])
    .or_else(|| find_matching(&|base| !is_cutscene_foley_basename(base) && base.contains("reload")))
    .or_else(|| find_matching(&|base| base.contains("reload")));

    let car_crash = find_preferred(&[
        "sounds/c1_1.wav",
        "sounds/c2_1.wav",
        "sounds/crash1.wav",
        "sounds/crash.wav",
    ])
    .or_else(|| {
        find_matching(&|base| {
            !is_cutscene_foley_basename(base)
                && (base.contains("crash") || base.starts_with("c1_") || base.starts_with("c2_"))
        })
    })
    .or_else(|| find_matching(&|base| base.contains("crash")));

    GameplaySoundPaths {
        engine,
        skid,
        horn,
        gear_shift,
        footstep,
        gunshot,
        car_door,
        siren,
        glass_shatter,
        // The local sounds.dat row for CAR_EXPLOSION_SOUND (0xb7) has a
        // single file. Keep this optional like the other retail one-shots.
        vehicle_explosion: find_preferred(&["sounds/cardeath.wav"]),
        reload,
        car_crash,
    }
}

pub(super) fn select_weapon_gunshot_paths_from_catalog(
    asset_paths: &[String],
) -> [Option<String>; WEAPON_GUNSHOT_POOL_LEN] {
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let find_preferred = |preferred: &[&str]| -> Option<String> {
        for &target in preferred {
            let target_base = target.rsplit('/').next().unwrap_or(target);
            if let Some((_, orig)) = wavs
                .iter()
                .find(|(lower, _)| lower == target || lower.rsplit('/').next() == Some(target_base))
            {
                return Some(orig.clone());
            }
        }
        None
    };

    let mut out: [Option<String>; WEAPON_GUNSHOT_POOL_LEN] = Default::default();
    for family in WeaponSoundFamily::POOLED_FAMILIES {
        if let Some(idx) = family.pool_index() {
            out[idx] = find_preferred(family.retail_candidates());
        }
    }
    out
}

/// Discover authentic seamless `A0.dta` vehicle, weapon, and footstep WAV paths
/// from `installation`, gracefully returning empty slots if `sounds/` is absent.
pub fn select_authentic_gameplay_sound_paths(
    installation: &lhr_assets::Installation,
) -> GameplaySoundPaths {
    let Ok(asset_paths) = installation.asset_paths("sounds") else {
        return GameplaySoundPaths::default();
    };
    select_authentic_gameplay_sound_paths_from_catalog(&asset_paths)
}

/// Maximum concurrent 3D spatialized voice-over channels mixed by
/// [`GameplayAudioBridge`].
pub const MAX_SPATIAL_VOICE_CHANNELS: usize = 4;

/// Maximum per-surface footstep WAV variants bound per [`FootstepSurface`].
const MAX_SURFACE_FOOTSTEP_VARIANTS: usize = 4;

/// Surface material classification for on-foot footsteps (shared contract with M58-C).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FootstepSurface {
    #[default]
    AsphaltConcrete,
    GrassDirt,
    Wood,
    Metal,
    Water,
}

impl FootstepSurface {
    /// Total number of surface variants.
    pub const COUNT: usize = 5;

    /// All surface variants in canonical index order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::AsphaltConcrete,
        Self::GrassDirt,
        Self::Wood,
        Self::Metal,
        Self::Water,
    ];

    pub(super) const fn index(self) -> usize {
        match self {
            Self::AsphaltConcrete => 0,
            Self::GrassDirt => 1,
            Self::Wood => 2,
            Self::Metal => 3,
            Self::Water => 4,
        }
    }

    /// Classify a 4DS/KLZ/texture material name (English or Czech Mafia 1 naming)
    /// into its [`FootstepSurface`], defaulting to [`Self::AsphaltConcrete`].
    pub fn from_material_name(name: &str) -> Self {
        let lower = name.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return Self::AsphaltConcrete;
        }
        if lower.contains("water")
            || lower.contains("voda")
            || lower.contains("river")
            || lower.contains("reka")
            || lower.contains("puddle")
            || lower.contains("kaluze")
            || lower.contains("pond")
            || lower.contains("lake")
            || lower.contains("stream")
            || lower.contains("potok")
            || lower.contains("splash")
            || lower.contains("canal")
            || lower.contains("fountain")
            || lower.contains("c_wat")
            || lower.contains("_wat")
        {
            return Self::Water;
        }
        if lower.contains("metal")
            || lower.contains("plech")
            || lower.contains("iron")
            || lower.contains("steel")
            || lower.contains("ocel")
            || lower.contains("zelezo")
            || lower.contains("kov")
            || lower.contains("grate")
            || lower.contains("mriz")
            || lower.contains("rail")
            || lower.contains("kolej")
            || lower.contains("copper")
            || lower.contains("brass")
            || lower.contains("alumin")
            || lower.contains("pipe")
            || lower.contains("trubk")
            || lower.contains("duct")
            || lower.contains("ladder")
            || lower.contains("zebrik")
        {
            return Self::Metal;
        }
        if lower.contains("wood")
            || lower.contains("drevo")
            || lower.contains("drev")
            || lower.contains("plank")
            || lower.contains("prkn")
            || lower.contains("board")
            || lower.contains("parquet")
            || lower.contains("parket")
            || lower.contains("timber")
            || lower.contains("lumber")
            || lower.contains("crate")
            || lower.contains("bedna")
            || lower.contains("dock")
            || lower.contains("molo")
            || lower.contains("pier")
            || lower.contains("deck")
            || lower.contains("palub")
            || lower.contains("porch")
            || lower.contains("oak")
            || lower.contains("pine")
        {
            return Self::Wood;
        }
        if lower.contains("grass")
            || lower.contains("trava")
            || lower.contains("trav")
            || lower.contains("dirt")
            || lower.contains("hlina")
            || lower.contains("hlin")
            || lower.contains("mud")
            || lower.contains("blato")
            || lower.contains("soil")
            || lower.contains("earth")
            || lower.contains("zeme")
            || lower.contains("sand")
            || lower.contains("pisek")
            || lower.contains("gravel")
            || lower.contains("sterk")
            || lower.contains("bush")
            || lower.contains("leaf")
            || lower.contains("forest")
            || lower.contains("les")
            || lower.contains("park")
            || lower.contains("lawn")
            || lower.contains("meadow")
            || lower.contains("louk")
            || lower.contains("garden")
            || lower.contains("zahrad")
            || lower.contains("turf")
            || lower.contains("moss")
            || lower.contains("clay")
        {
            return Self::GrassDirt;
        }
        Self::AsphaltConcrete
    }
}

/// Discovered `A0.dta` footstep WAV path pools grouped by [`FootstepSurface`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SurfaceFootstepPaths {
    pub concrete: Vec<String>,
    pub grass_dirt: Vec<String>,
    pub wood: Vec<String>,
    pub metal: Vec<String>,
    pub water: Vec<String>,
}

impl SurfaceFootstepPaths {
    /// Return discovered WAV paths for `surface`, falling back to concrete when empty.
    pub fn paths_for(&self, surface: FootstepSurface) -> &[String] {
        let primary = self.raw_paths_for(surface);
        if primary.is_empty() {
            &self.concrete
        } else {
            primary
        }
    }

    /// Return raw discovered WAV paths for `surface` without concrete fallback.
    pub fn raw_paths_for(&self, surface: FootstepSurface) -> &[String] {
        match surface {
            FootstepSurface::AsphaltConcrete => &self.concrete,
            FootstepSurface::GrassDirt => &self.grass_dirt,
            FootstepSurface::Wood => &self.wood,
            FootstepSurface::Metal => &self.metal,
            FootstepSurface::Water => &self.water,
        }
    }
}

/// Select per-surface `A0.dta` footstep WAV pools from `asset_paths`, avoiding
/// cutscene foley and collecting up to 4 clean variants per surface.
pub fn select_surface_footstep_paths_from_catalog(asset_paths: &[String]) -> SurfaceFootstepPaths {
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let collect_surface =
        |primary: &dyn Fn(&str) -> bool, secondary: &dyn Fn(&str) -> bool| -> Vec<String> {
            let mut out = Vec::new();
            for pred in [primary, secondary] {
                for (lower, orig) in &wavs {
                    if out.len() >= MAX_SURFACE_FOOTSTEP_VARIANTS {
                        break;
                    }
                    let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
                    if !is_cutscene_foley_basename(base) && pred(base) && !out.contains(orig) {
                        out.push(orig.clone());
                    }
                }
                if !out.is_empty() {
                    break;
                }
            }
            out
        };

    let concrete = collect_surface(
        &|b| b.starts_with("c_conc") || b.starts_with("step") || b.starts_with("foot"),
        &|b| b.starts_with("t_conc") || b.starts_with("b_conc") || b.starts_with("f00_conc"),
    );
    let grass_dirt = collect_surface(
        &|b| {
            b.starts_with("c_grass")
                || b.starts_with("c_dirt")
                || b.starts_with("c_hlina")
                || b.starts_with("c_gravel")
        },
        &|b| {
            b.starts_with("t_grass")
                || b.starts_with("t_grav")
                || b.starts_with("t_sand")
                || b.starts_with("b_grass")
                || b.starts_with("f00_gras")
        },
    );
    let wood = collect_surface(
        &|b| b.starts_with("c_wood") || b.starts_with("c_drevo"),
        &|b| b.starts_with("t_wood") || b.starts_with("f00_wood") || b.starts_with("f09_wood"),
    );
    let metal = collect_surface(
        &|b| b.starts_with("c_metal") || b.starts_with("c_plech") || b.starts_with("c_iron"),
        &|b| {
            b.starts_with("t_metal")
                || b.starts_with("p_iron")
                || b.starts_with("p_metal")
                || b.starts_with("f00_metal")
        },
    );
    let water = collect_surface(
        &|b| b.starts_with("c_water") || b.starts_with("c_voda") || b.starts_with("c_wat"),
        &|b| {
            b.starts_with("pa_wat")
                || b.starts_with("f00_wat")
                || b.starts_with("f08_wat")
                || b.starts_with("h_water")
        },
    );

    SurfaceFootstepPaths {
        concrete,
        grass_dirt,
        wood,
        metal,
        water,
    }
}

/// Vehicle acoustic class mapping Mafia 1 car model names to their authentic
/// `A0.dta` `C_Vehicle_sounds` engine & chassis WAV banks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VehicleSoundClass {
    #[default]
    BoltModelT,
    BoltModelA,
    BoltV8,
    SchubertSix,
    LassiterV16,
    Thor810,
    SilverFletcher,
    CelesteMarque,
    RaceCar,
    Truck,
    Bus,
    Police,
    CoupeSedan,
}

impl VehicleSoundClass {
    /// All vehicle sound classes for deterministic catalog caching.
    pub const ALL: [Self; 13] = [
        Self::BoltModelT,
        Self::BoltModelA,
        Self::BoltV8,
        Self::SchubertSix,
        Self::LassiterV16,
        Self::Thor810,
        Self::SilverFletcher,
        Self::CelesteMarque,
        Self::RaceCar,
        Self::Truck,
        Self::Bus,
        Self::Police,
        Self::CoupeSedan,
    ];

    /// Resolve a Mafia 1 vehicle model / garage / actor name (e.g. `"fordt"`,
    /// `"bolt_ace"`, `"taxi"`, `"schubert_six"`, `"lassiter_v16"`, `"thor_810"`,
    /// `"silver_fletcher"`, `"celeste_marque"`, `"car00"`, `"brubaker"`,
    /// `"trautenberg"`, `"boltc"`, `"truck"`, `"bus"`, `"police"`) into its
    /// [`VehicleSoundClass`].
    pub fn from_model_name(model_name: &str) -> Self {
        let trimmed = model_name.trim().to_ascii_lowercase().replace('\\', "/");
        let base = trimmed
            .rsplit('/')
            .next()
            .unwrap_or(&trimmed)
            .trim_end_matches(".4ds");
        if base.is_empty() {
            return Self::BoltModelT;
        }
        if base.contains("police") || base.contains("polic") {
            return Self::Police;
        }
        if base.contains("bus") || base.contains("m6h") {
            return Self::Bus;
        }
        if base.contains("truck")
            || base.contains("boltc")
            || base.contains("boltr")
            || base.contains("naklad")
        {
            return Self::Truck;
        }
        if base.contains("taxi") || base.contains("yellowcar") {
            return Self::SchubertSix;
        }
        if base.contains("race")
            || base.contains("brubaker")
            || base.contains("trautenberg")
            || base.contains("dues")
            || base.contains("alfa")
            || base.contains("bruno")
            || base.contains("bug")
            || base.contains("miller")
            || base.contains("aubur")
            || base.contains("speedster")
            || base.contains("flamer")
            || base.contains("hotrod")
            || base.contains("fordhot")
            || base.contains("thunder")
            || base.contains("dragon")
            || base.contains("manta")
        {
            return Self::RaceCar;
        }
        if base.contains("lassiter")
            || base.contains("cad")
            || base.contains("phaeton")
            || base.contains("phant")
        {
            return Self::LassiterV16;
        }
        if base.contains("thor") || base.contains("cord") {
            return Self::Thor810;
        }
        if base.contains("silver") || base.contains("arrow") || base.contains("pierce") {
            return Self::SilverFletcher;
        }
        if base.contains("celeste") || base.contains("merc") {
            return Self::CelesteMarque;
        }
        if base.contains("schubert") || base.contains("shubert") || base.contains("chev") {
            return Self::SchubertSix;
        }
        if base.contains("fordv8") || base.contains("bolt_v8") || base.contains("boltv8") {
            return Self::BoltV8;
        }
        if base.contains("forda") || base.contains("bolt_model_b") || base.contains("boltmodelb") {
            return Self::BoltModelA;
        }
        if base.contains("fordt") || base.contains("bolt") {
            return Self::BoltModelT;
        }
        if base.contains("buick")
            || base.contains("wright")
            || base.contains("hudson")
            || base.contains("guardian")
            || base.contains("terraplane")
            || base.contains("airflow")
            || base.contains("ulver")
            || base.contains("chrysler")
            || base.contains("falconer")
            || base.contains("blackha")
            || base.contains("pontiac")
        {
            return Self::CoupeSedan;
        }
        if base == "car"
            || (base.starts_with("car")
                && base[3..].bytes().all(|b| b.is_ascii_digit() || b == b'_'))
        {
            return Self::RaceCar;
        }
        Self::BoltModelT
    }

    /// Subtle per-class engine pitch character multiplier (`1.0` for default
    /// `BoltModelT` so baseline 4-gear pitch sweeps remain exact).
    pub const fn pitch_scale(self) -> f32 {
        match self {
            Self::BoltModelT => 1.0,
            Self::BoltModelA => 0.98,
            Self::BoltV8 => 0.95,
            Self::SchubertSix => 1.02,
            Self::LassiterV16 => 0.90,
            Self::Thor810 => 1.04,
            Self::SilverFletcher => 0.96,
            Self::CelesteMarque => 1.05,
            Self::RaceCar => 1.12,
            Self::Truck => 0.84,
            Self::Bus => 0.82,
            Self::Police => 1.03,
            Self::CoupeSedan => 0.97,
        }
    }

    const fn idle_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &["sounds/fordt_0.wav", "sounds/forda_0.wav"],
            Self::BoltModelA => &["sounds/forda_0.wav", "sounds/fordt_0.wav"],
            Self::BoltV8 => &[
                "sounds/fordv8_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::SchubertSix => &[
                "sounds/chev6_0.wav",
                "sounds/cheve_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_0.wav",
                "sounds/phant_0.wav",
                "sounds/fordv8_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_0.wav",
                "sounds/fordv8_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_0.wav",
                "sounds/cad_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_0.wav",
                "sounds/cord_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_0.wav",
                "sounds/miller_0.wav",
                "sounds/dues_0.wav",
                "sounds/bug_0.wav",
                "sounds/aubur_0.wav",
                "sounds/th_0.wav",
                "sounds/fordv8_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Truck => &[
                "sounds/truck_0.wav",
                "sounds/m6h_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Bus => &[
                "sounds/m6h_0.wav",
                "sounds/truck_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::Police => &[
                "sounds/fordv8_0.wav",
                "sounds/chev6_0.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_0.wav",
                "sounds/airflow_0.wav",
                "sounds/hudson_0.wav",
                "sounds/black_0.wav",
                "sounds/pontiac_1.wav",
                "sounds/forda_0.wav",
                "sounds/fordt_0.wav",
            ],
        }
    }

    const fn accel_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &[
                "sounds/fordt_2.wav",
                "sounds/fordt_1.wav",
                "sounds/fordt_0.wav",
            ],
            Self::BoltModelA => &[
                "sounds/forda_2.wav",
                "sounds/forda_1.wav",
                "sounds/forda_0.wav",
            ],
            Self::BoltV8 => &[
                "sounds/fordv8_2.wav",
                "sounds/fordv8_1.wav",
                "sounds/fordv8_0.wav",
            ],
            Self::SchubertSix => &[
                "sounds/chev6_2.wav",
                "sounds/cheve_2.wav",
                "sounds/chev6_1.wav",
                "sounds/chev6_0.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_2.wav",
                "sounds/cad_3.wav",
                "sounds/phant_1.wav",
                "sounds/cad_0.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_2.wav",
                "sounds/cord_1.wav",
                "sounds/cord_0.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_2.wav",
                "sounds/arrow_1.wav",
                "sounds/arrow_0.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_2.wav",
                "sounds/merc_1.wav",
                "sounds/merc_0.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_2.wav",
                "sounds/miller_2.wav",
                "sounds/dues_2.wav",
                "sounds/bug_2.wav",
                "sounds/aubur_2.wav",
            ],
            Self::Truck => &[
                "sounds/truck_2.wav",
                "sounds/truck_1.wav",
                "sounds/truck_0.wav",
            ],
            Self::Bus => &["sounds/m6h_2.wav", "sounds/truck_2.wav", "sounds/m6h_0.wav"],
            Self::Police => &[
                "sounds/fordv8_2.wav",
                "sounds/chev6_2.wav",
                "sounds/fordv8_0.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_2.wav",
                "sounds/airflow_2.wav",
                "sounds/hudson_2.wav",
                "sounds/black_1.wav",
            ],
        }
    }

    const fn decel_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &["sounds/fordt_x.wav", "sounds/forda_x.wav"],
            Self::BoltModelA => &["sounds/forda_x.wav", "sounds/fordt_x.wav"],
            Self::BoltV8 => &["sounds/fordv8_x.wav", "sounds/fordt_x.wav"],
            Self::SchubertSix => &[
                "sounds/cheve_x.wav",
                "sounds/forda_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_x.wav",
                "sounds/phant_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_x.wav",
                "sounds/fordv8_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_x.wav",
                "sounds/cad_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_x.wav",
                "sounds/cord_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_x.wav",
                "sounds/miller_x.wav",
                "sounds/dues_x.wav",
                "sounds/bug_x.wav",
                "sounds/aubur_x.wav",
                "sounds/fordv8_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Truck => &[
                "sounds/truck_x.wav",
                "sounds/m6h_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Bus => &[
                "sounds/m6h_x.wav",
                "sounds/truck_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::Police => &[
                "sounds/fordv8_x.wav",
                "sounds/cheve_x.wav",
                "sounds/fordt_x.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_x.wav",
                "sounds/airflow_x.wav",
                "sounds/hudson_x.wav",
                "sounds/pontiac_x.wav",
                "sounds/fordt_x.wav",
            ],
        }
    }

    const fn reverse_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Truck | Self::Bus => &[
                "sounds/truck_r.wav",
                "sounds/revers1.wav",
                "sounds/revers2.wav",
                "sounds/revers3.wav",
            ],
            _ => &[
                "sounds/revers1.wav",
                "sounds/revers2.wav",
                "sounds/revers3.wav",
                "sounds/truck_r.wav",
            ],
        }
    }

    const fn brake_squeal_candidates(self) -> &'static [&'static str] {
        match self {
            Self::RaceCar => &[
                "sounds/pneu_race.wav",
                "sounds/pneu.wav",
                "sounds/pneu1.wav",
                "sounds/slip1.wav",
            ],
            _ => &[
                "sounds/pneu.wav",
                "sounds/pneu1.wav",
                "sounds/slip1.wav",
                "sounds/hand1.wav",
            ],
        }
    }

    const fn ignition_candidates(self) -> &'static [&'static str] {
        match self {
            Self::BoltModelT => &[
                "sounds/fordt_on.wav",
                "sounds/forda_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::BoltModelA => &[
                "sounds/forda_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::BoltV8 => &[
                "sounds/fordv8_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::SchubertSix => &[
                "sounds/chev6_on.wav",
                "sounds/cheve_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::LassiterV16 => &[
                "sounds/cad_on.wav",
                "sounds/phant_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::Thor810 => &[
                "sounds/cord_on.wav",
                "sounds/fordt_on.wav",
                "sounds/startbad1.wav",
            ],
            Self::SilverFletcher => &[
                "sounds/arrow_on.wav",
                "sounds/cad_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::CelesteMarque => &[
                "sounds/merc_on.wav",
                "sounds/cord_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::RaceCar => &[
                "sounds/alfa8c_on.wav",
                "sounds/dues_on.wav",
                "sounds/bug_on.wav",
                "sounds/aubur_on.wav",
                "sounds/fordv8_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::Truck => &[
                "sounds/truck_on.wav",
                "sounds/m6h_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::Bus => &[
                "sounds/m6h_on.wav",
                "sounds/truck_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::Police => &[
                "sounds/fordv8_on.wav",
                "sounds/chev6_on.wav",
                "sounds/fordt_on.wav",
            ],
            Self::CoupeSedan => &[
                "sounds/buick_on.wav",
                "sounds/airflow_on.wav",
                "sounds/hudson_on.wav",
                "sounds/black_on.wav",
                "sounds/fordt_on.wav",
            ],
        }
    }
}

/// Resolved per-vehicle `A0.dta` WAV asset paths for one vehicle model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VehicleSoundBankPaths {
    pub class: VehicleSoundClass,
    pub idle: Option<String>,
    pub accel: Option<String>,
    pub decel: Option<String>,
    pub reverse: Option<String>,
    pub wind_road: Option<String>,
    pub brake_squeal: Option<String>,
    pub tire_puncture: Option<String>,
    pub ignition: Option<String>,
}

/// Resolve authentic `A0.dta` per-vehicle engine & chassis WAV candidates for
/// `model_name` from `asset_paths`, safely falling back to `fordt_0.wav` if a
/// model-specific WAV is absent.
pub fn resolve_vehicle_sound_bank_from_catalog(
    model_name: &str,
    asset_paths: &[String],
) -> VehicleSoundBankPaths {
    let class = VehicleSoundClass::from_model_name(model_name);
    let mut wavs: Vec<(String, String)> = asset_paths
        .iter()
        .filter_map(|raw| {
            let norm = raw.replace('\\', "/");
            let lower = norm.to_ascii_lowercase();
            if lower.ends_with(".wav") {
                Some((lower, norm))
            } else {
                None
            }
        })
        .collect();
    wavs.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let find_preferred = |preferred: &[&str]| -> Option<String> {
        for &target in preferred {
            let target_base = target.rsplit('/').next().unwrap_or(target);
            if let Some((_, orig)) = wavs
                .iter()
                .find(|(lower, _)| lower == target || lower.rsplit('/').next() == Some(target_base))
            {
                return Some(orig.clone());
            }
        }
        None
    };

    let idle = find_preferred(class.idle_candidates()).or_else(|| {
        find_preferred(&[
            "sounds/fordt_0.wav",
            "sounds/forda_0.wav",
            "sounds/fordv8_0.wav",
            "sounds/chev6_0.wav",
            "sounds/engine1.wav",
        ])
    });
    let accel = find_preferred(class.accel_candidates()).or_else(|| idle.clone());
    let decel = find_preferred(class.decel_candidates());
    let reverse = find_preferred(class.reverse_candidates());
    let wind_road = find_preferred(&[
        "sounds/air1.1.wav",
        "sounds/air1.2.wav",
        "sounds/air2.wav",
        "sounds/air4.wav",
        "sounds/out_wind1.wav",
        "sounds/out_air.wav",
    ]);
    let brake_squeal = find_preferred(class.brake_squeal_candidates());
    let tire_puncture = find_preferred(&["sounds/pneu_punc.wav"]);
    let ignition = find_preferred(class.ignition_candidates());

    VehicleSoundBankPaths {
        class,
        idle,
        accel,
        decel,
        reverse,
        wind_road,
        brake_squeal,
        tire_puncture,
        ignition,
    }
}

/// Resolve per-vehicle `A0.dta` WAV paths from `installation` for `model_name`.
pub fn resolve_vehicle_sound_bank(
    model_name: &str,
    installation: &lhr_assets::Installation,
) -> VehicleSoundBankPaths {
    let Ok(asset_paths) = installation.asset_paths("sounds") else {
        return VehicleSoundBankPaths {
            class: VehicleSoundClass::from_model_name(model_name),
            ..VehicleSoundBankPaths::default()
        };
    };
    resolve_vehicle_sound_bank_from_catalog(model_name, &asset_paths)
}

/// Compute target 1930s 4-speed gear (`1..=4`) and smooth target engine pitch
/// (`0.72..=1.85`) from vehicle speed (`km/h`) and normalized throttle (`0.0..=1.0`).
///
/// Shifts at authentic 1930s speed thresholds (`22`, `48`, `78` km/h) with a
/// natural RPM drop across each upshift.
pub fn compute_engine_gear_and_pitch(speed_kmh: f32, throttle: f32) -> (u8, f32) {
    let speed = if speed_kmh.is_finite() {
        speed_kmh.abs()
    } else {
        0.0
    };
    let gear = if speed < VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[0] {
        1
    } else if speed < VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[1] {
        2
    } else if speed < VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[2] {
        3
    } else {
        4
    };
    let pitch = engine_target_pitch_for_gear(gear, speed, throttle);
    (gear, pitch)
}

pub(super) fn engine_target_pitch_for_gear(gear: u8, speed_kmh: f32, throttle: f32) -> f32 {
    let speed = if speed_kmh.is_finite() {
        speed_kmh.abs()
    } else {
        0.0
    };
    let thr = clamp01(throttle);
    let (band_min, band_max) = match gear.clamp(1, 4) {
        1 => (0.0_f32, VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[0]),
        2 => (14.0_f32, VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[1]),
        3 => (34.0_f32, VEHICLE_AUDIO_GEAR_THRESHOLDS_KMH[2]),
        _ => (56.0_f32, 132.0_f32),
    };
    let span = (band_max - band_min).max(1.0);
    let gear_progress = ((speed - band_min) / span).clamp(0.0, 1.0);
    let rpm_factor = (gear_progress * 0.88 + thr * 0.12).clamp(0.0, 1.0);
    let pitch = ENGINE_RPM_PITCH_MIN + rpm_factor * (ENGINE_RPM_PITCH_MAX - ENGINE_RPM_PITCH_MIN);
    pitch.clamp(ENGINE_RPM_PITCH_MIN, ENGINE_RPM_PITCH_MAX)
}
