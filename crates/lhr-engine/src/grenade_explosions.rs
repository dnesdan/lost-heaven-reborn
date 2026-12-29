//! Host projectile trajectories, burning pools and explosion presentation.
//! Grenade fuse, blast and Molotov fire parameters follow mafia-re 2a0d9f5
//! game/mission/game.cpp:3503-3529, verified at Game.exe RVA 0x1ac997
//! and 0x1aca03. The host fuse expires at zero. C_grenade::AI checks
//! for a negative time (mafia-re 2a0d9f5 game/actors/C_grenade.cpp:37-79).
//!
//! Pure `#![forbid(unsafe_code)]` simulation with fixed capacities, finite-value
//! guards, deterministic PRNG, and zero heap allocations during steady-state
//! ticks.

#![forbid(unsafe_code)]

use std::f32::consts::TAU;

#[path = "grenade_explosions/flight.rs"]
mod flight;
pub(crate) use flight::{FlightContact, FlightSegment};

/// Fixed maximum capacity of simultaneously flying/resting thrown projectiles.
pub const MAX_THROWN_PROJECTILES: usize = 12;
/// Fixed maximum capacity of active burning fire zones (main pools + scatter fires).
pub const MAX_ACTIVE_FIRE_ZONES: usize = 16;
/// Fixed maximum capacity of active explosion fireballs / flash lights.
pub const MAX_ACTIVE_EXPLOSIONS: usize = 8;
/// Fixed maximum capacity of active rising explosion smoke trails.
pub const MAX_EXPLOSION_SMOKE_TRAILS: usize = 32;

/// Authentic 3D model filename for `NEWGRENADE_MOLOTOV` (`"2mol.i3d"` -> `.4ds`).
pub const MOLOTOV_MODEL_NAME: &str = "2mol.4ds";
/// Authentic 3D model filename for `NEWGRENADE_GRENADE` (`"2grenade.i3d"` -> `.4ds`).
pub const GRENADE_MODEL_NAME: &str = "2grenade.4ds";

/// `NEWGRENADE_MOLOTOV` fire duration in milliseconds (`game.cpp:3527`).
pub const MOLOTOV_FIRE_TIME_MS: u32 = 5000;
/// `NEWGRENADE_MOLOTOV` burning pool radius in meters (`game.cpp:3527`).
pub const MOLOTOV_FIRE_RANGE_M: f32 = 2.5;
/// Fire strength. Live HIT_FIRE scales it by the remaining lifetime in seconds.
pub const MOLOTOV_FIRE_DAMAGE_DPS: f32 = 50.0;
/// Number of small scatter fires spawned on Molotov impact (`C_grenade.cpp:86`).
pub const MOLOTOV_SMALL_FIRE_COUNT: usize = 4;

/// `NEWGRENADE_GRENADE` fuse duration in milliseconds (`game.cpp:3511`).
pub const GRENADE_FUSE_TIME_MS: u32 = 5000;
/// `NEWGRENADE_GRENADE` radial blast radius in meters (`game.cpp:3513`).
pub const GRENADE_EXPLOSION_RADIUS_M: f32 = 15.0;
/// `NEWGRENADE_GRENADE` peak radial blast power (`game.cpp:3514`).
pub const GRENADE_EXPLOSION_POWER: f32 = 400.0;

/// Delayed host wreck radius, based on mafia-re 2a0d9f5 game/actors/C_crash_obj.cpp:282.
pub const CAR_EXPLOSION_RADIUS_M: f32 = 10.0;
/// Delayed host wreck power. Script CarExplosion uses the vehicle constants.
pub const CAR_EXPLOSION_POWER: f32 = 50.0;

/// Downward gravitational acceleration applied to thrown projectiles (m/s²).
pub const GRENADE_GRAVITY_MPS2: f32 = -9.81;
/// Vertical bounce restitution coefficient for frag grenades.
pub const GRENADE_RESTITUTION: f32 = 0.42;
/// Horizontal velocity retention factor on each ground bounce.
pub const GRENADE_BOUNCE_FRICTION: f32 = 0.65;
/// Default launch speed for a player-thrown projectile (m/s).
pub const DEFAULT_THROW_SPEED_MPS: f32 = 14.5;
/// Collision sphere radius of a thrown bottle/grenade (m).
pub const PROJECTILE_RADIUS_M: f32 = 0.12;
/// Terminal fall speed discard guard (`C_grenade.cpp:74`: `fall_speed > 50.0f`).
pub const PROJECTILE_FALL_SPEED_DISCARD_MPS: f32 = 50.0;

/// Fireball visual duration in milliseconds (`NewExplosion`).
pub const EXPLOSION_FIREBALL_DURATION_MS: u32 = 650;
/// Molotov impact flash/fireball burst duration in milliseconds.
pub const MOLOTOV_BURST_DURATION_MS: u32 = 420;
/// Dynamic flash light radius in meters (`game.cpp:3249`: `AddShootLight(pos, 12.0f, 100, 0)`).
pub const EXPLOSION_FLASH_RADIUS_M: f32 = 12.0;
/// Dynamic flash light duration in milliseconds (`game.cpp:3249`).
pub const EXPLOSION_FLASH_DURATION_MS: u32 = 100;
/// Minimum rising smoke trails spawned per `NewExplosion` (`game.cpp:3231`: `rnd(6) + 8`).
pub const EXPLOSION_SMOKE_TRAIL_MIN: usize = 8;
/// Maximum rising smoke trails spawned per `NewExplosion` (`game.cpp:3231`: `rnd(6) + 8`).
pub const EXPLOSION_SMOKE_TRAIL_MAX: usize = 13;

const DEFAULT_PRNG_SEED: u32 = 0x6712_1930;

/// Authentic `NEWGRENADE_*` throwable weapon variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThrowableKind {
    /// `NEWGRENADE_MOLOTOV`: detonates on first impact, spawning burning pool + 4 small fires.
    Molotov,
    /// `NEWGRENADE_GRENADE`: bounces until 5000 ms fuse expires, spawning 15 m / 400 power blast.
    FragGrenade,
}

impl ThrowableKind {
    /// Authentic `.4ds` model filename for this throwable.
    pub const fn model_name(self) -> &'static str {
        match self {
            Self::Molotov => MOLOTOV_MODEL_NAME,
            Self::FragGrenade => GRENADE_MODEL_NAME,
        }
    }

    /// Returns `true` if this throwable detonates immediately on first surface contact.
    pub const fn is_impact_detonated(self) -> bool {
        matches!(self, Self::Molotov)
    }

    /// Fuse duration in milliseconds (`0` for impact-only Molotovs, `5000` for Frag Grenades).
    pub const fn fuse_time_ms(self) -> u32 {
        match self {
            Self::Molotov => 0,
            Self::FragGrenade => GRENADE_FUSE_TIME_MS,
        }
    }
}

/// Active thrown Molotov cocktail or frag grenade in flight or resting on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrownProjectile {
    pub kind: ThrowableKind,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub spin_angle_rad: f32,
    pub spin_rate_rad_s: f32,
    pub fuse_remaining_ms: u32,
    pub impact_detonate: bool,
    pub timer_detonate: bool,
    pub bounces: u32,
    pub at_rest: bool,
    pub explosion_radius: f32,
    pub explosion_power: f32,
    pub fire_time_ms: u32,
    pub fire_range_m: f32,
    pub fire_damage_dps: f32,
}

/// Active burning ground pool (`NewFire`) or scatter flame (`NewSmallFires`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveFireZone {
    pub pos: [f32; 3],
    pub radius_m: f32,
    pub damage_dps: f32,
    pub remaining_ms: u32,
    pub total_duration_ms: u32,
    /// `true` for the 4 decorative scatter flames from `NewSmallFires`,
    /// `false` for the main damaging `C_fire` burning pool.
    pub is_small_fire: bool,
    pub flicker_phase: f32,
    /// C_fire's periodic HIT_FIRE for live humans. Cosmetic flames never
    /// acquire a timer. The zone owns both the lifetime and the timer.
    pub(crate) human_hit_timer: Option<crate::game_tail_helpers::STimer>,
}

impl ActiveFireZone {
    /// Normalized `[0.0, 1.0]` fire intensity for rendering and flickering lights,
    /// smoothly tapering off during the final 800 ms.
    pub fn intensity(&self) -> f32 {
        if self.remaining_ms == 0 || self.total_duration_ms == 0 {
            return 0.0;
        }
        let fade = (self.remaining_ms as f32 / 800.0).clamp(0.0, 1.0);
        let flicker = 0.88 + 0.12 * self.flicker_phase.sin();
        (fade * flicker).clamp(0.0, 1.0)
    }
}

/// Active fireball visual and dynamic flash light created by `NewExplosion` or Molotov ignition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveExplosion {
    pub pos: [f32; 3],
    pub radius_m: f32,
    pub power: f32,
    pub age_ms: u32,
    pub duration_ms: u32,
    pub flash_radius_m: f32,
    pub flash_remaining_ms: u32,
    pub is_fire: bool,
}

impl ActiveExplosion {
    /// Normalized `[0.0, 1.0]` lifetime progress of the fireball.
    pub fn fireball_progress(&self) -> f32 {
        if self.duration_ms == 0 {
            return 1.0;
        }
        (self.age_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
    }

    /// Normalized `[0.0, 1.0]` opacity of the expanding fireball.
    pub fn fireball_alpha(&self) -> f32 {
        if self.duration_ms == 0 || self.age_ms >= self.duration_ms {
            return 0.0;
        }
        (1.0 - self.fireball_progress()).clamp(0.0, 1.0)
    }

    /// Normalized `[0.0, 1.0]` intensity of the 12 m / 100 ms explosion flash light.
    pub fn flash_alpha(&self) -> f32 {
        (self.flash_remaining_ms as f32 / EXPLOSION_FLASH_DURATION_MS as f32).clamp(0.0, 1.0)
    }
}

/// Rising smoke trail launched upward from `NewExplosion` (`C_game::NewSmokeTrail`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionSmokeTrail {
    /// The preloaded mission slot stays busy for this trail's lifetime.
    /// Host grenade and vehicle effects have no mission smoke actor.
    pub(crate) source_frame: Option<crate::script_scheduler::FrameReferenceId>,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub age_ms: u32,
    pub lifetime_ms: u32,
    pub scale: f32,
}

impl ExplosionSmokeTrail {
    /// Normalized `[0.0, 1.0]` opacity of the rising smoke plume.
    pub fn alpha(&self) -> f32 {
        if self.lifetime_ms == 0 || self.age_ms >= self.lifetime_ms {
            return 0.0;
        }
        let progress = (self.age_ms as f32 / self.lifetime_ms as f32).clamp(0.0, 1.0);
        (1.0 - progress).clamp(0.0, 1.0)
    }
}

/// Detonation event emitted when a grenade, Molotov, or vehicle explodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExplosionEvent {
    pub pos: [f32; 3],
    pub radius: f32,
    pub power: f32,
    pub is_fire: bool,
}

/// Fixed-capacity deterministic simulation state for thrown Molotovs/grenades,
/// active fire zones, explosions, and rising smoke trails.
#[derive(Clone, Debug, PartialEq)]
pub struct GrenadeExplosionsState {
    pub projectiles: Vec<ThrownProjectile>,
    pub fire_zones: Vec<ActiveFireZone>,
    pub explosions: Vec<ActiveExplosion>,
    pub smoke_trails: Vec<ExplosionSmokeTrail>,
    prng: u32,
}

impl Default for GrenadeExplosionsState {
    fn default() -> Self {
        Self {
            projectiles: Vec::with_capacity(MAX_THROWN_PROJECTILES),
            fire_zones: Vec::with_capacity(MAX_ACTIVE_FIRE_ZONES),
            explosions: Vec::with_capacity(MAX_ACTIVE_EXPLOSIONS),
            smoke_trails: Vec::with_capacity(MAX_EXPLOSION_SMOKE_TRAILS),
            prng: DEFAULT_PRNG_SEED,
        }
    }
}

fn push_capped<T>(items: &mut Vec<T>, item: T, max_len: usize) {
    if max_len == 0 {
        items.clear();
        return;
    }
    while items.len() >= max_len {
        items.remove(0);
    }
    items.push(item);
}

fn is_finite_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

/// Authentic `NewExplosion` linear radial falloff damage (`game.cpp:3284`):
/// `(1.0 - dist / radius).clamp(0.0, 1.0) * power`.
pub fn radial_damage(origin: [f32; 3], radius: f32, power: f32, target_pos: [f32; 3]) -> f32 {
    if !is_finite_vec3(origin)
        || !is_finite_vec3(target_pos)
        || !radius.is_finite()
        || radius <= 0.0
        || !power.is_finite()
        || power <= 0.0
    {
        return 0.0;
    }
    let dx = target_pos[0] - origin[0];
    let dy = target_pos[1] - origin[1];
    let dz = target_pos[2] - origin[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    if !dist_sq.is_finite() {
        return 0.0;
    }
    let dist = dist_sq.sqrt();
    (1.0 - dist / radius).clamp(0.0, 1.0) * power
}

impl GrenadeExplosionsState {
    /// Creates a new pre-allocated [`GrenadeExplosionsState`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all active projectiles, fire zones, explosions, and smoke trails
    /// while preserving pre-allocated buffer capacities.
    pub fn clear(&mut self) {
        self.projectiles.clear();
        self.fire_zones.clear();
        self.explosions.clear();
        self.smoke_trails.clear();
    }

    fn next_u32(&mut self) -> u32 {
        self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.prng
    }

    /// Deterministic float in `[0.0, 1.0)`.
    fn next_unit_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    /// Deterministic float in `[-1.0, 1.0)`.
    fn next_signed_f32(&mut self) -> f32 {
        self.next_unit_f32() * 2.0 - 1.0
    }

    /// Associated alias for [`radial_damage`], computing linear blast falloff:
    /// `(1.0 - dist / radius).clamp(0.0, 1.0) * power`.
    pub fn radial_damage(origin: [f32; 3], radius: f32, power: f32, target_pos: [f32; 3]) -> f32 {
        radial_damage(origin, radius, power, target_pos)
    }

    /// Launches a new Molotov cocktail or frag grenade from `origin` along
    /// `forward_dir` tilted by `pitch_rad`.
    ///
    /// Returns `false` if `origin` is non-finite. Evicts the oldest active
    /// projectile if the fixed capacity (`12`) is already full.
    pub fn throw_projectile(
        &mut self,
        kind: ThrowableKind,
        origin: [f32; 3],
        forward_dir: [f32; 3],
        pitch_rad: f32,
    ) -> bool {
        if !is_finite_vec3(origin) {
            return false;
        }

        let safe_pitch = if pitch_rad.is_finite() {
            pitch_rad
        } else {
            0.0
        };

        let (hx, hz, base_pitch) = if is_finite_vec3(forward_dir) {
            let len_sq = forward_dir[0] * forward_dir[0]
                + forward_dir[1] * forward_dir[1]
                + forward_dir[2] * forward_dir[2];
            if len_sq > 1e-8 && len_sq.is_finite() {
                let inv_len = len_sq.sqrt().recip();
                let nx = forward_dir[0] * inv_len;
                let ny = (forward_dir[1] * inv_len).clamp(-1.0, 1.0);
                let nz = forward_dir[2] * inv_len;
                let h_len = nx.hypot(nz);
                if h_len > 1e-5 {
                    (nx / h_len, nz / h_len, ny.asin())
                } else {
                    (0.0, 1.0, ny.asin())
                }
            } else {
                (0.0, 1.0, 0.0)
            }
        } else {
            (0.0, 1.0, 0.0)
        };

        // Slight upward lob (+0.22 rad) matching natural underhand/overhand throw arc.
        let throw_pitch = (base_pitch + safe_pitch + 0.22).clamp(-1.15, 1.30);
        let cos_p = throw_pitch.cos();
        let sin_p = throw_pitch.sin();
        let vel = [
            hx * cos_p * DEFAULT_THROW_SPEED_MPS,
            sin_p * DEFAULT_THROW_SPEED_MPS,
            hz * cos_p * DEFAULT_THROW_SPEED_MPS,
        ];

        let projectile = match kind {
            ThrowableKind::Molotov => ThrownProjectile {
                kind,
                pos: origin,
                vel,
                spin_angle_rad: 0.0,
                spin_rate_rad_s: 7.5,
                fuse_remaining_ms: 0,
                impact_detonate: true,
                timer_detonate: false,
                bounces: 0,
                at_rest: false,
                explosion_radius: 0.0,
                explosion_power: 0.0,
                fire_time_ms: MOLOTOV_FIRE_TIME_MS,
                fire_range_m: MOLOTOV_FIRE_RANGE_M,
                fire_damage_dps: MOLOTOV_FIRE_DAMAGE_DPS,
            },
            ThrowableKind::FragGrenade => ThrownProjectile {
                kind,
                pos: origin,
                vel,
                spin_angle_rad: 0.0,
                spin_rate_rad_s: 9.0,
                fuse_remaining_ms: GRENADE_FUSE_TIME_MS,
                impact_detonate: false,
                timer_detonate: true,
                bounces: 0,
                at_rest: false,
                explosion_radius: GRENADE_EXPLOSION_RADIUS_M,
                explosion_power: GRENADE_EXPLOSION_POWER,
                fire_time_ms: 0,
                fire_range_m: 0.0,
                fire_damage_dps: 0.0,
            },
        };

        push_capped(&mut self.projectiles, projectile, MAX_THROWN_PROJECTILES);
        true
    }

    /// Launches a Molotov cocktail or frag grenade from `origin` with an
    /// explicit initial world-space velocity (`CMD_HUMAN_THROWGRENADE` 345).
    pub fn throw_projectile_with_velocity(
        &mut self,
        kind: ThrowableKind,
        origin: [f32; 3],
        vel: [f32; 3],
    ) -> bool {
        if !is_finite_vec3(origin) || !is_finite_vec3(vel) {
            return false;
        }
        let projectile = match kind {
            ThrowableKind::Molotov => ThrownProjectile {
                kind,
                pos: origin,
                vel,
                spin_angle_rad: 0.0,
                spin_rate_rad_s: 7.5,
                fuse_remaining_ms: 0,
                impact_detonate: true,
                timer_detonate: false,
                bounces: 0,
                at_rest: false,
                explosion_radius: 0.0,
                explosion_power: 0.0,
                fire_time_ms: MOLOTOV_FIRE_TIME_MS,
                fire_range_m: MOLOTOV_FIRE_RANGE_M,
                fire_damage_dps: MOLOTOV_FIRE_DAMAGE_DPS,
            },
            ThrowableKind::FragGrenade => ThrownProjectile {
                kind,
                pos: origin,
                vel,
                spin_angle_rad: 0.0,
                spin_rate_rad_s: 9.0,
                fuse_remaining_ms: GRENADE_FUSE_TIME_MS,
                impact_detonate: false,
                timer_detonate: true,
                bounces: 0,
                at_rest: false,
                explosion_radius: GRENADE_EXPLOSION_RADIUS_M,
                explosion_power: GRENADE_EXPLOSION_POWER,
                fire_time_ms: 0,
                fire_range_m: 0.0,
                fire_damage_dps: 0.0,
            },
        };
        push_capped(&mut self.projectiles, projectile, MAX_THROWN_PROJECTILES);
        true
    }

    /// Triggers an authentic `C_game::NewExplosion(pos, radius, power)` effect:
    /// spawns a 650 ms fireball, a 12 m / 100 ms flash light, and `8..=13` rising
    /// smoke trails (`rnd(6) + 8`).
    pub fn trigger_explosion(&mut self, pos: [f32; 3], radius: f32, power: f32) -> ExplosionEvent {
        let event = self.start_fireball(pos, radius, power);
        self.flash_fireball(EXPLOSION_FLASH_RADIUS_M, EXPLOSION_FLASH_DURATION_MS);

        let trail_span = (EXPLOSION_SMOKE_TRAIL_MAX - EXPLOSION_SMOKE_TRAIL_MIN + 1) as u32;
        let trail_count = EXPLOSION_SMOKE_TRAIL_MIN + (self.next_u32() % trail_span) as usize;
        for _ in 0..trail_count {
            let samples = std::array::from_fn(|_| self.next_unit_f32());
            self.spawn_blast_trail(None, event.pos, 10.0, 15.0, samples);
        }
        event
    }

    /// Script NewExplosion owns the option gates and effect order. Share
    /// the host visuals without submitting a second radial damage event.
    pub(crate) fn start_fireball(
        &mut self,
        pos: [f32; 3],
        radius: f32,
        power: f32,
    ) -> ExplosionEvent {
        let safe_pos = if is_finite_vec3(pos) {
            pos
        } else {
            [0.0, 0.0, 0.0]
        };
        let safe_radius = if radius.is_finite() && radius > 0.0 {
            radius
        } else {
            0.0
        };
        let safe_power = if power.is_finite() && power > 0.0 {
            power
        } else {
            0.0
        };

        push_capped(
            &mut self.explosions,
            ActiveExplosion {
                pos: safe_pos,
                radius_m: safe_radius,
                power: safe_power,
                age_ms: 0,
                duration_ms: EXPLOSION_FIREBALL_DURATION_MS,
                flash_radius_m: 0.0,
                flash_remaining_ms: 0,
                is_fire: false,
            },
            MAX_ACTIVE_EXPLOSIONS,
        );

        ExplosionEvent {
            pos: safe_pos,
            radius: safe_radius,
            power: safe_power,
            is_fire: false,
        }
    }

    pub(crate) fn flash_fireball(&mut self, range: f32, time_ms: u32) {
        if let Some(fireball) = self.explosions.last_mut() {
            fireball.flash_radius_m = range;
            fireball.flash_remaining_ms = time_ms;
        }
    }

    /// mafia-re 2a0d9f5 game/mission/game.cpp:3302-3317. Velocity uses
    /// binary32 and four caller-supplied samples. Lifetime and scale remain
    /// host presentation choices and never consume mission random numbers.
    pub(crate) fn spawn_blast_trail(
        &mut self,
        source_frame: Option<crate::script_scheduler::FrameReferenceId>,
        pos: [f32; 3],
        min_speed: f32,
        max_speed: f32,
        [x, y, z, speed]: [f32; 4],
    ) {
        let dx = x * 2.0 - 1.0;
        let mut dy = y + 0.3;
        let dz = z * 2.0 - 1.0;
        if dy < 0.4 {
            dy += 0.4;
        }
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        let speed = min_speed + speed * (max_speed - min_speed);
        let lifetime_ms = 1100 + (self.next_u32() % 700);
        let scale = 0.55 + self.next_unit_f32() * 0.45;
        push_capped(
            &mut self.smoke_trails,
            ExplosionSmokeTrail {
                source_frame,
                pos,
                vel: [dx / len * speed, dy / len * speed, dz / len * speed],
                age_ms: 0,
                lifetime_ms,
                scale,
            },
            MAX_EXPLOSION_SMOKE_TRAILS,
        );
    }

    /// Host crash fuse effect with the C_crash_obj blast parameters.
    pub fn trigger_car_explosion(&mut self, pos: [f32; 3]) -> ExplosionEvent {
        self.trigger_explosion(pos, CAR_EXPLOSION_RADIUS_M, CAR_EXPLOSION_POWER)
    }

    /// Spawns a Molotov ignition at `pos`: 4 small scatter fires (`NewSmallFires(pos, 4)`),
    /// the main burning pool (`NewFire`: 5000 ms, 2.5 m, 50.0 dmg/s), and an ignition flash.
    pub fn trigger_molotov_fire(&mut self, pos: [f32; 3]) -> ExplosionEvent {
        let safe_pos = if is_finite_vec3(pos) {
            pos
        } else {
            [0.0, 0.0, 0.0]
        };

        // Spawn 4 small scatter fires first so the main pool is newest in the capped buffer.
        for i in 0..MOLOTOV_SMALL_FIRE_COUNT {
            let base_angle = (i as f32) * (TAU / MOLOTOV_SMALL_FIRE_COUNT as f32);
            let jitter = self.next_signed_f32() * 0.35;
            let angle = base_angle + jitter;
            let dist = 0.55 + self.next_unit_f32() * 1.45;
            let small_pos = [
                safe_pos[0] + angle.cos() * dist,
                safe_pos[1],
                safe_pos[2] + angle.sin() * dist,
            ];
            let duration_ms = MOLOTOV_FIRE_TIME_MS.saturating_sub(self.next_u32() % 600);
            let phase = self.next_unit_f32() * TAU;
            push_capped(
                &mut self.fire_zones,
                ActiveFireZone {
                    pos: small_pos,
                    radius_m: 0.9,
                    damage_dps: 0.0,
                    remaining_ms: duration_ms,
                    total_duration_ms: duration_ms,
                    is_small_fire: true,
                    flicker_phase: phase,
                    human_hit_timer: None,
                },
                MAX_ACTIVE_FIRE_ZONES,
            );
        }

        // Main damaging burning pool (`C_game::NewFire`).
        let main_phase = self.next_unit_f32() * TAU;
        push_capped(
            &mut self.fire_zones,
            ActiveFireZone {
                pos: safe_pos,
                radius_m: MOLOTOV_FIRE_RANGE_M,
                damage_dps: MOLOTOV_FIRE_DAMAGE_DPS,
                remaining_ms: MOLOTOV_FIRE_TIME_MS,
                total_duration_ms: MOLOTOV_FIRE_TIME_MS,
                is_small_fire: false,
                flicker_phase: main_phase,
                human_hit_timer: None,
            },
            MAX_ACTIVE_FIRE_ZONES,
        );

        // Brief fire ignition burst + flicker flash (`AddShootLight`).
        push_capped(
            &mut self.explosions,
            ActiveExplosion {
                pos: safe_pos,
                radius_m: MOLOTOV_FIRE_RANGE_M,
                power: MOLOTOV_FIRE_DAMAGE_DPS,
                age_ms: 0,
                duration_ms: MOLOTOV_BURST_DURATION_MS,
                flash_radius_m: 10.0,
                flash_remaining_ms: EXPLOSION_FLASH_DURATION_MS,
                is_fire: true,
            },
            MAX_ACTIVE_EXPLOSIONS,
        );

        ExplosionEvent {
            pos: safe_pos,
            radius: MOLOTOV_FIRE_RANGE_M,
            power: MOLOTOV_FIRE_DAMAGE_DPS,
            is_fire: true,
        }
    }

    /// Total fire damage-per-second inflicted on an actor standing at `pos`
    /// from all active burning pools overlapping `pos`.
    pub fn fire_dps_at(&self, pos: [f32; 3]) -> f32 {
        if !is_finite_vec3(pos) {
            return 0.0;
        }
        let mut total_dps = 0.0_f32;
        for zone in &self.fire_zones {
            if zone.remaining_ms == 0
                || !zone.damage_dps.is_finite()
                || zone.damage_dps <= 0.0
                || !zone.radius_m.is_finite()
                || zone.radius_m <= 0.0
            {
                continue;
            }
            let dx = pos[0] - zone.pos[0];
            let dy = pos[1] - zone.pos[1];
            let dz = pos[2] - zone.pos[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if dist_sq.is_finite() && dist_sq <= zone.radius_m * zone.radius_m {
                total_dps += zone.damage_dps;
            }
        }
        total_dps
    }

    /// Steps all projectiles, fire zones, explosions, and smoke trails by `dt_ms`
    /// using `ground_y_fn(x, z) -> ground_y`, writing any detonation events into
    /// `out_events` with zero heap allocations when `out_events` has capacity.
    pub fn tick_into<F>(
        &mut self,
        dt_ms: u32,
        mut ground_y_fn: F,
        out_events: &mut Vec<ExplosionEvent>,
    ) where
        F: FnMut(f32, f32) -> f32,
    {
        let Ok(()) = self.tick_contacts_into(
            dt_ms,
            |segment| {
                let [x, _, z] = segment.end();
                Ok::<_, std::convert::Infallible>(segment.with_floor(ground_y_fn(x, z), None))
            },
            out_events,
        );
    }

    pub(crate) fn tick_contacts_into<E>(
        &mut self,
        dt_ms: u32,
        mut trace: impl FnMut(FlightSegment) -> Result<Option<FlightContact>, E>,
        out_events: &mut Vec<ExplosionEvent>,
    ) -> Result<(), E> {
        if dt_ms == 0 {
            return Ok(());
        }
        let dt_s = dt_ms as f32 * 0.001;

        // Stage the bounded flight results before ageing effects or publishing
        // detonations. A failed geometry query cannot lose an earlier grenade.
        let mut moved = [None; MAX_THROWN_PROJECTILES];
        let first = self
            .projectiles
            .len()
            .saturating_sub(MAX_THROWN_PROJECTILES);
        for (next, &projectile) in moved.iter_mut().zip(&self.projectiles[first..]) {
            *next = projectile.advance(dt_ms, &mut trace)?;
        }

        // Advance existing fire zones, explosions, and smoke trails before spawning new ones
        // so freshly spawned effects start at full age=0 / remaining=duration this frame.
        self.fire_zones.retain_mut(|zone| {
            zone.remaining_ms = zone.remaining_ms.saturating_sub(dt_ms);
            zone.flicker_phase = (zone.flicker_phase + dt_s * 14.0) % TAU;
            zone.remaining_ms > 0
        });

        self.explosions.retain_mut(|exp| {
            exp.age_ms = exp.age_ms.saturating_add(dt_ms);
            exp.flash_remaining_ms = exp.flash_remaining_ms.saturating_sub(dt_ms);
            exp.age_ms < exp.duration_ms
        });

        let horiz_drag = (-1.8 * dt_s).exp();
        let vert_drag = (-1.2 * dt_s).exp();
        self.smoke_trails.retain_mut(|trail| {
            trail.age_ms = trail.age_ms.saturating_add(dt_ms);
            if trail.age_ms >= trail.lifetime_ms {
                return false;
            }
            trail.vel[0] *= horiz_drag;
            trail.vel[2] *= horiz_drag;
            trail.vel[1] = (trail.vel[1] * vert_drag).max(1.2);
            trail.pos[0] += trail.vel[0] * dt_s;
            trail.pos[1] += trail.vel[1] * dt_s;
            trail.pos[2] += trail.vel[2] * dt_s;
            trail.scale += 0.9 * dt_s;
            is_finite_vec3(trail.pos)
        });

        self.projectiles.clear();
        for projectile in moved.into_iter().flatten() {
            if !projectile.detonates() {
                self.projectiles.push(projectile);
                continue;
            }
            let event = match projectile.kind {
                ThrowableKind::Molotov => self.trigger_molotov_fire(projectile.pos),
                ThrowableKind::FragGrenade => self.trigger_explosion(
                    projectile.pos,
                    projectile.explosion_radius,
                    projectile.explosion_power,
                ),
            };
            out_events.push(event);
        }
        Ok(())
    }

    /// Steps all throwables, fires, explosions, and smoke trails by `dt_ms`,
    /// returning any detonation events emitted on this tick (zero heap allocation
    /// when no detonations occur).
    pub fn tick<F>(&mut self, dt_ms: u32, ground_y_fn: F) -> Vec<ExplosionEvent>
    where
        F: FnMut(f32, f32) -> f32,
    {
        let mut events = Vec::new();
        self.tick_into(dt_ms, ground_y_fn, &mut events);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throwable_kind_authentic_constants() {
        assert_eq!(ThrowableKind::Molotov.model_name(), "2mol.4ds");
        assert!(ThrowableKind::Molotov.is_impact_detonated());
        assert_eq!(ThrowableKind::Molotov.fuse_time_ms(), 0);

        assert_eq!(ThrowableKind::FragGrenade.model_name(), "2grenade.4ds");
        assert!(!ThrowableKind::FragGrenade.is_impact_detonated());
        assert_eq!(ThrowableKind::FragGrenade.fuse_time_ms(), 5000);
    }

    #[test]
    fn molotov_detonates_on_first_impact_spawns_pool_and_four_small_fires() {
        let mut state = GrenadeExplosionsState::new();
        assert!(state.throw_projectile(
            ThrowableKind::Molotov,
            [0.0, 1.6, 0.0],
            [0.0, 0.0, 1.0],
            0.0,
        ));
        assert_eq!(state.projectiles.len(), 1);
        assert!(state.projectiles[0].impact_detonate);
        assert!(!state.projectiles[0].timer_detonate);

        // Step in 50ms increments until ground impact (y = 0.0).
        let mut detonated = Vec::new();
        for _ in 0..80 {
            let events = state.tick(50, |_, _| 0.0);
            detonated.extend(events);
            if !detonated.is_empty() {
                break;
            }
        }

        assert_eq!(detonated.len(), 1);
        let ev = detonated[0];
        assert!(ev.is_fire);
        assert!((ev.radius - MOLOTOV_FIRE_RANGE_M).abs() < 1e-5);
        assert!((ev.power - MOLOTOV_FIRE_DAMAGE_DPS).abs() < 1e-5);
        assert!(ev.pos[2] > 1.0, "molotov should have traveled forward");
        assert!(state.projectiles.is_empty());

        // 1 main pool + 4 small scatter fires = 5 fire zones.
        assert_eq!(state.fire_zones.len(), 1 + MOLOTOV_SMALL_FIRE_COUNT);
        let main_count = state.fire_zones.iter().filter(|z| !z.is_small_fire).count();
        let small_count = state.fire_zones.iter().filter(|z| z.is_small_fire).count();
        assert_eq!(main_count, 1);
        assert_eq!(small_count, 4);

        // Standing inside the burning pool inflicts 50.0 dmg/s; outside inflicts 0.0.
        assert!((state.fire_dps_at(ev.pos) - 50.0).abs() < 1e-5);
        assert!((state.fire_dps_at([ev.pos[0] + 1.5, ev.pos[1], ev.pos[2]]) - 50.0).abs() < 1e-5);
        assert_eq!(
            state.fire_dps_at([ev.pos[0] + 3.0, ev.pos[1], ev.pos[2]]),
            0.0
        );

        // Fire pool lasts 5000ms, then expires completely.
        state.tick(4900, |_, _| 0.0);
        assert!((state.fire_dps_at(ev.pos) - 50.0).abs() < 1e-5);
        state.tick(100, |_, _| 0.0);
        assert_eq!(state.fire_dps_at(ev.pos), 0.0);
        assert!(state.fire_zones.is_empty());
    }

    #[test]
    fn frag_grenade_bounces_with_gravity_and_detonates_at_5000ms_fuse() {
        let mut state = GrenadeExplosionsState::new();
        assert!(state.throw_projectile(
            ThrowableKind::FragGrenade,
            [0.0, 1.6, 0.0],
            [0.0, 0.0, 1.0],
            -0.25,
        ));
        assert_eq!(state.projectiles.len(), 1);
        assert_eq!(state.projectiles[0].fuse_remaining_ms, 5000);

        // Tick 2500ms in 50ms steps: should bounce on the ground without detonating early.
        let mut saw_bounce = false;
        for _ in 0..50 {
            let events = state.tick(50, |_, _| 0.0);
            assert!(events.is_empty(), "grenade must not detonate before 5000ms");
            if let Some(p) = state.projectiles.first() {
                if p.bounces > 0 {
                    saw_bounce = true;
                }
            }
        }
        assert!(saw_bounce, "frag grenade should bounce on ground contact");
        assert_eq!(state.projectiles.len(), 1);
        assert_eq!(state.projectiles[0].fuse_remaining_ms, 2500);

        // Tick remaining 2450ms -> still active; final 50ms -> detonates!
        assert!(state.tick(2450, |_, _| 0.0).is_empty());
        assert_eq!(state.projectiles.len(), 1);
        let events = state.tick(50, |_, _| 0.0);
        assert_eq!(events.len(), 1);
        assert!(!events[0].is_fire);
        assert!((events[0].radius - 15.0).abs() < 1e-5);
        assert!((events[0].power - 400.0).abs() < 1e-5);
        assert!(state.projectiles.is_empty());

        // Explosion spawns 650ms fireball, 12m / 100ms flash, and 8..=13 rising smoke trails.
        assert_eq!(state.explosions.len(), 1);
        let exp = state.explosions[0];
        assert_eq!(exp.duration_ms, 650);
        assert!((exp.flash_radius_m - 12.0).abs() < 1e-5);
        assert_eq!(exp.flash_remaining_ms, 100);
        assert!((exp.flash_alpha() - 1.0).abs() < 1e-5);
        assert!(
            (EXPLOSION_SMOKE_TRAIL_MIN..=EXPLOSION_SMOKE_TRAIL_MAX)
                .contains(&state.smoke_trails.len()),
            "expected 8..=13 smoke trails, got {}",
            state.smoke_trails.len()
        );

        // Flash decays after 100ms while fireball remains alive until 650ms.
        state.tick(100, |_, _| 0.0);
        assert_eq!(state.explosions.len(), 1);
        assert_eq!(state.explosions[0].flash_remaining_ms, 0);
        assert_eq!(state.explosions[0].flash_alpha(), 0.0);
        assert!(state.explosions[0].fireball_alpha() > 0.0);

        // Smoke trails rise upward.
        assert!(state.smoke_trails.iter().all(|t| t.pos[1] > exp.pos[1]));

        // Fireball expires at 650ms total.
        state.tick(550, |_, _| 0.0);
        assert!(state.explosions.is_empty());
    }

    #[test]
    fn radial_damage_matches_linear_falloff_and_car_explosion_constants() {
        let origin = [10.0, 0.0, 10.0];
        // Center: full power (400.0)
        assert!((radial_damage(origin, 15.0, 400.0, origin) - 400.0).abs() < 1e-4);
        // Halfway (7.5m): half power (200.0)
        assert!(
            (GrenadeExplosionsState::radial_damage(origin, 15.0, 400.0, [17.5, 0.0, 10.0]) - 200.0)
                .abs()
                < 1e-4
        );
        // Edge and beyond: 0.0
        assert_eq!(radial_damage(origin, 15.0, 400.0, [25.0, 0.0, 10.0]), 0.0);
        assert_eq!(radial_damage(origin, 15.0, 400.0, [30.0, 0.0, 10.0]), 0.0);
        // Non-finite guards
        assert_eq!(
            radial_damage([f32::NAN, 0.0, 0.0], 15.0, 400.0, origin),
            0.0
        );
        assert_eq!(radial_damage(origin, -1.0, 400.0, origin), 0.0);

        // The delayed host crash keeps the C_crash_obj parameters.
        let mut state = GrenadeExplosionsState::new();
        let ev = state.trigger_car_explosion([5.0, 1.0, -3.0]);
        assert!(!ev.is_fire);
        assert!((ev.radius - 10.0).abs() < 1e-5);
        assert!((ev.power - 50.0).abs() < 1e-5);
        assert_eq!(state.explosions.len(), 1);
    }

    #[test]
    fn fixed_capacities_never_overflow_and_clear_resets_cleanly() {
        let mut state = GrenadeExplosionsState::new();
        for i in 0..25 {
            assert!(state.throw_projectile(
                ThrowableKind::FragGrenade,
                [i as f32, 2.0, 0.0],
                [0.0, 0.0, 1.0],
                0.0,
            ));
        }
        assert_eq!(state.projectiles.len(), MAX_THROWN_PROJECTILES);

        for i in 0..15 {
            state.trigger_explosion([i as f32, 0.0, 0.0], 15.0, 400.0);
        }
        assert_eq!(state.explosions.len(), MAX_ACTIVE_EXPLOSIONS);
        assert_eq!(state.smoke_trails.len(), MAX_EXPLOSION_SMOKE_TRAILS);

        for i in 0..10 {
            state.trigger_molotov_fire([i as f32, 0.0, 0.0]);
        }
        assert_eq!(state.fire_zones.len(), MAX_ACTIVE_FIRE_ZONES);

        // Non-finite origin is rejected cleanly.
        assert!(!state.throw_projectile(
            ThrowableKind::Molotov,
            [f32::NAN, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0.0,
        ));

        state.clear();
        assert!(state.projectiles.is_empty());
        assert!(state.fire_zones.is_empty());
        assert!(state.explosions.is_empty());
        assert!(state.smoke_trails.is_empty());
    }
}
