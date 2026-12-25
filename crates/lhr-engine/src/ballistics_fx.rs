//! Deterministic screen-space gunfire ballistics visual effects simulation.
//!
//! Tracks ejected shell casings, bullet/buckshot tracers, impact sparks, and
//! barrel muzzle-star flash state with fixed capacities, finite-value guards,
//! and zero heap allocations during [`BallisticsFxState::tick`].

#![forbid(unsafe_code)]

use std::f32::consts::TAU;

/// Maximum number of active ejected shell casings tracked at once.
pub const MAX_SHELL_CASINGS: usize = 24;
/// Maximum number of active bullet/pellet tracers tracked at once.
pub const MAX_BULLET_TRACERS: usize = 16;
/// Maximum number of active impact sparks tracked at once.
pub const MAX_IMPACT_SPARKS: usize = 24;

const SLOT_COLT_1911: usize = 0;
const SLOT_THOMPSON_1928: usize = 1;
const SLOT_PUMP_SHOTGUN: usize = 2;

const MUZZLE_STAR_DURATION_MS: u32 = 75;
const COLT_MUZZLE_STAR_SCALE: f32 = 1.0;
const THOMPSON_MUZZLE_STAR_SCALE: f32 = 1.2;
const SHOTGUN_MUZZLE_STAR_SCALE: f32 = 1.6;

const CASING_ORIGIN_X: f32 = 0.55;
const CASING_ORIGIN_Y: f32 = 0.56;
const TRACER_START_X: f32 = 0.54;
const TRACER_START_Y: f32 = 0.55;
const CROSSHAIR_X: f32 = 0.50;
const CROSSHAIR_Y: f32 = 0.50;

const SHOTGUN_PELLET_COUNT: usize = 5;
const IMPACT_SPARK_COUNT: usize = 5;

const CASING_GRAVITY_NORM: f32 = 1.9;
const SPARK_GRAVITY_NORM: f32 = 0.9;

const CASING_WORLD_GRAVITY_MPS2: f32 = -9.81;
const SPARK_WORLD_GRAVITY_MPS2: f32 = -4.5;
const DEFAULT_TRACER_WORLD_RANGE_M: f32 = 35.0;

const DEFAULT_PRNG_SEED: u32 = 0x5A17_1930;

fn is_finite_vec3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

/// Builds a left-handed Mafia orthonormal basis `(fwd, right, up)` from `raw_dir`.
fn orthonormal_basis_from_dir(raw_dir: [f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let len_sq = raw_dir[0] * raw_dir[0] + raw_dir[1] * raw_dir[1] + raw_dir[2] * raw_dir[2];
    let fwd = if is_finite_vec3(raw_dir) && len_sq.is_finite() && len_sq > 1e-10 {
        let inv = 1.0 / len_sq.sqrt();
        [raw_dir[0] * inv, raw_dir[1] * inv, raw_dir[2] * inv]
    } else {
        [0.0, 0.0, 1.0]
    };

    let rx = fwd[2];
    let rz = -fwd[0];
    let r_len_sq = rx * rx + rz * rz;
    let right = if r_len_sq.is_finite() && r_len_sq > 1e-8 {
        let inv = 1.0 / r_len_sq.sqrt();
        [rx * inv, 0.0, rz * inv]
    } else {
        [1.0, 0.0, 0.0]
    };

    let ux = fwd[1] * right[2] - fwd[2] * right[1];
    let uy = fwd[2] * right[0] - fwd[0] * right[2];
    let uz = fwd[0] * right[1] - fwd[1] * right[0];
    let u_len_sq = ux * ux + uy * uy + uz * uz;
    let up = if u_len_sq.is_finite() && u_len_sq > 1e-8 {
        let inv = 1.0 / u_len_sq.sqrt();
        [ux * inv, uy * inv, uz * inv]
    } else {
        [0.0, 1.0, 0.0]
    };

    (fwd, right, up)
}

/// Ejected cartridge casing or 12-gauge shotgun hull arcing across the viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellCasing {
    pub x_norm: f32,
    pub y_norm: f32,
    pub vx_norm: f32,
    pub vy_norm: f32,
    pub age_ms: u32,
    pub life_ms: u32,
    pub is_shotgun_hull: bool,
    pub world_pos: Option<[f32; 3]>,
    pub world_vel: Option<[f32; 3]>,
}

impl ShellCasing {
    /// Returns opacity in `[0.0, 1.0]`, holding full brightness for the first
    /// 70% of lifetime and smoothly fading out across the final 30%.
    pub fn alpha(&self) -> f32 {
        if self.life_ms == 0 || self.age_ms >= self.life_ms {
            return 0.0;
        }
        let progress = (self.age_ms as f32 / self.life_ms as f32).clamp(0.0, 1.0);
        if progress <= 0.7 {
            1.0
        } else {
            ((1.0 - progress) / 0.3).clamp(0.0, 1.0)
        }
    }
}

/// Short-lived bullet or shotgun pellet streak from muzzle toward crosshair,
/// or incoming enemy gunfire streak.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BulletTracer {
    pub start_x: f32,
    pub start_y: f32,
    pub end_x: f32,
    pub end_y: f32,
    pub age_ms: u32,
    pub life_ms: u32,
    pub is_pellet: bool,
    pub is_enemy: bool,
    pub world_start: Option<[f32; 3]>,
    pub world_end: Option<[f32; 3]>,
}

impl BulletTracer {
    /// Returns opacity in `[0.0, 1.0]`, fading linearly to `0.0` at expiration.
    pub fn alpha(&self) -> f32 {
        if self.life_ms == 0 || self.age_ms >= self.life_ms {
            return 0.0;
        }
        (1.0 - (self.age_ms as f32 / self.life_ms as f32)).clamp(0.0, 1.0)
    }
}

/// Hot impact spark bursting outward from the crosshair when a shot lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImpactSpark {
    pub x_norm: f32,
    pub y_norm: f32,
    pub vx_norm: f32,
    pub vy_norm: f32,
    pub age_ms: u32,
    pub life_ms: u32,
    pub world_pos: Option<[f32; 3]>,
    pub world_vel: Option<[f32; 3]>,
}

impl ImpactSpark {
    /// Returns opacity in `[0.0, 1.0]`, fading linearly to `0.0` at expiration.
    pub fn alpha(&self) -> f32 {
        if self.life_ms == 0 || self.age_ms >= self.life_ms {
            return 0.0;
        }
        (1.0 - (self.age_ms as f32 / self.life_ms as f32)).clamp(0.0, 1.0)
    }
}

/// Fixed-capacity deterministic state for gunfire ballistics visual effects.
#[derive(Clone, Debug, PartialEq)]
pub struct BallisticsFxState {
    pub casings: Vec<ShellCasing>,
    pub tracers: Vec<BulletTracer>,
    pub sparks: Vec<ImpactSpark>,
    pub muzzle_star_ms: u32,
    pub muzzle_star_scale: f32,
    prng: u32,
}

impl Default for BallisticsFxState {
    fn default() -> Self {
        Self {
            casings: Vec::with_capacity(MAX_SHELL_CASINGS),
            tracers: Vec::with_capacity(MAX_BULLET_TRACERS),
            sparks: Vec::with_capacity(MAX_IMPACT_SPARKS),
            muzzle_star_ms: 0,
            muzzle_star_scale: COLT_MUZZLE_STAR_SCALE,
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

impl BallisticsFxState {
    /// Creates a new pre-allocated [`BallisticsFxState`].
    pub fn new() -> Self {
        Self::default()
    }

    fn next_u32(&mut self) -> u32 {
        self.prng = self
            .prng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.prng
    }

    /// Returns a deterministic finite float in `[0.0, 1.0)`.
    fn next_unit_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    /// Returns a deterministic finite float in `[-1.0, 1.0)`.
    fn next_signed_f32(&mut self) -> f32 {
        self.next_unit_f32() * 2.0 - 1.0
    }

    /// Spawns muzzle star flash, ejected shell casing, bullet/buckshot tracers,
    /// and (when `hit_landed` is `true`) an outward burst of impact sparks.
    pub fn spawn_gunshot(&mut self, weapon_slot: usize, hit_landed: bool) {
        self.spawn_gunshot_world(weapon_slot, hit_landed, None, None, None);
    }

    /// Spawns muzzle star flash, ejected shell casing, bullet/buckshot tracers,
    /// and (when `hit_landed` is `true`) an outward burst of impact sparks,
    /// populating optional 3D world-space endpoints/trajectories alongside the
    /// 2D screen-normalized coordinates.
    pub fn spawn_gunshot_world(
        &mut self,
        weapon_slot: usize,
        hit_landed: bool,
        muzzle_pos: Option<[f32; 3]>,
        aim_dir: Option<[f32; 3]>,
        impact_pos: Option<[f32; 3]>,
    ) {
        self.muzzle_star_ms = MUZZLE_STAR_DURATION_MS;
        self.muzzle_star_scale = match weapon_slot {
            SLOT_COLT_1911 => COLT_MUZZLE_STAR_SCALE,
            SLOT_THOMPSON_1928 => THOMPSON_MUZZLE_STAR_SCALE,
            SLOT_PUMP_SHOTGUN => SHOTGUN_MUZZLE_STAR_SCALE,
            _ => COLT_MUZZLE_STAR_SCALE,
        };

        let muzzle_pos = muzzle_pos.filter(|&p| is_finite_vec3(p));
        let aim_dir = aim_dir.filter(|&d| is_finite_vec3(d));
        let impact_pos = impact_pos.filter(|&p| is_finite_vec3(p));
        let resolved_dir = aim_dir.or_else(|| match (muzzle_pos, impact_pos) {
            (Some(m), Some(imp)) => Some([imp[0] - m[0], imp[1] - m[1], imp[2] - m[2]]),
            _ => None,
        });
        let basis = resolved_dir.map(orthonormal_basis_from_dir);

        let is_shotgun = weapon_slot == SLOT_PUMP_SHOTGUN;

        // Eject 1 shell casing arcing up-right from the ejection port.
        let casing_vx = if is_shotgun {
            0.22 + self.next_unit_f32() * 0.14
        } else {
            0.26 + self.next_unit_f32() * 0.18
        };
        let casing_vy = if is_shotgun {
            -(0.40 + self.next_unit_f32() * 0.14)
        } else {
            -(0.44 + self.next_unit_f32() * 0.18)
        };
        let casing_life_ms = 680 + (self.next_u32() % 181);
        let (casing_world_pos, casing_world_vel) =
            if let (Some(muzzle), Some((fwd, right, up))) = (muzzle_pos, basis) {
                let wpos = [
                    muzzle[0] - fwd[0] * 0.12 + right[0] * 0.04,
                    muzzle[1] - fwd[1] * 0.12 + right[1] * 0.04,
                    muzzle[2] - fwd[2] * 0.12 + right[2] * 0.04,
                ];
                let right_mps = casing_vx * 6.5;
                let up_mps = (-casing_vy) * 4.2;
                let back_mps = -0.35_f32;
                let wvel = [
                    right[0] * right_mps + up[0] * up_mps + fwd[0] * back_mps,
                    right[1] * right_mps + up[1] * up_mps + fwd[1] * back_mps,
                    right[2] * right_mps + up[2] * up_mps + fwd[2] * back_mps,
                ];
                if is_finite_vec3(wpos) && is_finite_vec3(wvel) {
                    (Some(wpos), Some(wvel))
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };

        push_capped(
            &mut self.casings,
            ShellCasing {
                x_norm: CASING_ORIGIN_X,
                y_norm: CASING_ORIGIN_Y,
                vx_norm: casing_vx,
                vy_norm: casing_vy,
                age_ms: 0,
                life_ms: casing_life_ms,
                is_shotgun_hull: is_shotgun,
                world_pos: casing_world_pos,
                world_vel: casing_world_vel,
            },
            MAX_SHELL_CASINGS,
        );

        // Spawn tracer(s) from barrel muzzle toward crosshair with organic spread.
        let (tracer_count, spread_radius, base_life_ms) = if is_shotgun {
            (SHOTGUN_PELLET_COUNT, 0.042_f32, 90_u32)
        } else if weapon_slot == SLOT_THOMPSON_1928 {
            (1, 0.014_f32, 75_u32)
        } else {
            (1, 0.008_f32, 80_u32)
        };

        let base_world_target = match (muzzle_pos, impact_pos, basis) {
            (Some(muzzle), Some(imp), _) => {
                let dx = imp[0] - muzzle[0];
                let dy = imp[1] - muzzle[1];
                let dz = imp[2] - muzzle[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0);
                Some((muzzle, imp, dist))
            }
            (Some(muzzle), None, Some((fwd, _, _))) => {
                let imp = [
                    muzzle[0] + fwd[0] * DEFAULT_TRACER_WORLD_RANGE_M,
                    muzzle[1] + fwd[1] * DEFAULT_TRACER_WORLD_RANGE_M,
                    muzzle[2] + fwd[2] * DEFAULT_TRACER_WORLD_RANGE_M,
                ];
                is_finite_vec3(imp).then_some((muzzle, imp, DEFAULT_TRACER_WORLD_RANGE_M))
            }
            _ => None,
        };

        for _ in 0..tracer_count {
            let spread_x = self.next_signed_f32() * spread_radius;
            let spread_y = self.next_signed_f32() * spread_radius;
            let life_ms = base_life_ms + (self.next_u32() % 21);
            let (world_start, world_end) = if let Some((muzzle, base_end, dist)) = base_world_target
            {
                let spread_scale = if is_shotgun { dist * 1.1 } else { dist * 0.15 };
                let wend = if let Some((_, right, up)) = basis {
                    [
                        base_end[0] + (right[0] * spread_x - up[0] * spread_y) * spread_scale,
                        base_end[1] + (right[1] * spread_x - up[1] * spread_y) * spread_scale,
                        base_end[2] + (right[2] * spread_x - up[2] * spread_y) * spread_scale,
                    ]
                } else {
                    base_end
                };
                if is_finite_vec3(wend) {
                    (Some(muzzle), Some(wend))
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };

            push_capped(
                &mut self.tracers,
                BulletTracer {
                    start_x: TRACER_START_X,
                    start_y: TRACER_START_Y,
                    end_x: CROSSHAIR_X + spread_x,
                    end_y: CROSSHAIR_Y + spread_y,
                    age_ms: 0,
                    life_ms,
                    is_pellet: is_shotgun,
                    is_enemy: false,
                    world_start,
                    world_end,
                },
                MAX_BULLET_TRACERS,
            );
        }

        // Spawn 5 outward impact sparks when the shot connects.
        if hit_landed {
            let angle_offset = self.next_unit_f32() * TAU;
            let (spark_fwd, spark_right, spark_up) =
                basis.unwrap_or(([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
            for i in 0..IMPACT_SPARK_COUNT {
                let sector = (i as f32) * (TAU / IMPACT_SPARK_COUNT as f32);
                let jitter = self.next_signed_f32() * 0.25;
                let angle = angle_offset + sector + jitter;
                let speed = 0.22 + self.next_unit_f32() * 0.28;
                let vx_norm = angle.cos() * speed;
                let vy_norm = angle.sin() * speed - 0.06;
                let life_ms = 220 + (self.next_u32() % 121);
                let (spark_world_pos, spark_world_vel) = if let Some(imp) = impact_pos {
                    let speed_3d = speed * 7.5;
                    let r_comp = angle.cos() * speed_3d;
                    let u_comp = angle.sin() * speed_3d + 0.6;
                    let b_comp = -(0.8 + speed_3d * 0.5);
                    let wvel = [
                        spark_right[0] * r_comp + spark_up[0] * u_comp + spark_fwd[0] * b_comp,
                        spark_right[1] * r_comp + spark_up[1] * u_comp + spark_fwd[1] * b_comp,
                        spark_right[2] * r_comp + spark_up[2] * u_comp + spark_fwd[2] * b_comp,
                    ];
                    if is_finite_vec3(wvel) {
                        (Some(imp), Some(wvel))
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                };
                push_capped(
                    &mut self.sparks,
                    ImpactSpark {
                        x_norm: CROSSHAIR_X,
                        y_norm: CROSSHAIR_Y,
                        vx_norm,
                        vy_norm,
                        age_ms: 0,
                        life_ms,
                        world_pos: spark_world_pos,
                        world_vel: spark_world_vel,
                    },
                    MAX_IMPACT_SPARKS,
                );
            }
        }
    }

    /// Spawns a hot orange-red incoming enemy tracer line in the existing
    /// fixed-capacity tracer buffer with zero heap allocations.
    ///
    /// Accepts either pre-projected 2D screen-normalized coordinates
    /// (`origin[2] == 0.0 && target[2] == 0.0` with `x, y` in `[-0.25, 1.25]`)
    /// or 3D world-space `[x, y, z]` shooter and target positions (mapped
    /// deterministically into an incoming viewport streak while preserving
    /// `world_start` and `world_end`). Non-finite inputs are ignored safely.
    pub fn spawn_enemy_tracer(&mut self, origin: [f32; 3], target: [f32; 3]) {
        if !origin.iter().all(|v| v.is_finite()) || !target.iter().all(|v| v.is_finite()) {
            return;
        }

        let is_screen_projected = origin[2] == 0.0
            && target[2] == 0.0
            && (-0.25..=1.25).contains(&origin[0])
            && (-0.25..=1.25).contains(&origin[1])
            && (-0.25..=1.25).contains(&target[0])
            && (-0.25..=1.25).contains(&target[1])
            && (origin[0] - target[0]).hypot(origin[1] - target[1]) > 0.01;

        let (start_x, start_y, end_x, end_y, world_start, world_end) = if is_screen_projected {
            (origin[0], origin[1], target[0], target[1], None, None)
        } else {
            let dx = origin[0] - target[0];
            let dy = origin[1] - target[1];
            let dz = origin[2] - target[2];
            let horiz = (dx * dx + dz * dz).sqrt().max(0.5);
            let lateral = (dx / horiz).clamp(-1.0, 1.0);
            let elev = (dy / horiz).clamp(-0.6, 0.6);

            let sx = (0.50 + lateral * 0.38 + self.next_signed_f32() * 0.03).clamp(0.06, 0.94);
            let sy = (0.44 - elev * 0.24 + self.next_signed_f32() * 0.03).clamp(0.10, 0.72);
            let ex = (0.50 + self.next_signed_f32() * 0.08).clamp(0.32, 0.68);
            let ey = (0.62 + self.next_signed_f32() * 0.06).clamp(0.48, 0.78);
            (sx, sy, ex, ey, Some(origin), Some(target))
        };

        let life_ms = 110 + (self.next_u32() % 31);
        push_capped(
            &mut self.tracers,
            BulletTracer {
                start_x,
                start_y,
                end_x,
                end_y,
                age_ms: 0,
                life_ms,
                is_pellet: false,
                is_enemy: true,
                world_start,
                world_end,
            },
            MAX_BULLET_TRACERS,
        );
    }

    /// Advances all timers, physics, and expirations by `dt_ms` milliseconds.
    /// Performs zero heap allocations and drops any non-finite or expired particles.
    pub fn tick(&mut self, dt_ms: u32) {
        self.muzzle_star_ms = self.muzzle_star_ms.saturating_sub(dt_ms);
        if !self.muzzle_star_scale.is_finite() {
            self.muzzle_star_scale = COLT_MUZZLE_STAR_SCALE;
        }

        let dt = dt_ms as f32 * 0.001;

        self.casings.retain_mut(|casing| {
            casing.age_ms = casing.age_ms.saturating_add(dt_ms);
            if casing.age_ms >= casing.life_ms {
                return false;
            }
            if !casing.x_norm.is_finite()
                || !casing.y_norm.is_finite()
                || !casing.vx_norm.is_finite()
                || !casing.vy_norm.is_finite()
            {
                return false;
            }
            casing.x_norm += casing.vx_norm * dt;
            casing.y_norm += casing.vy_norm * dt;
            casing.vy_norm += CASING_GRAVITY_NORM * dt;
            if let (Some(pos), Some(vel)) = (&mut casing.world_pos, &mut casing.world_vel) {
                if !is_finite_vec3(*pos) || !is_finite_vec3(*vel) {
                    return false;
                }
                pos[0] += vel[0] * dt;
                pos[1] += vel[1] * dt;
                pos[2] += vel[2] * dt;
                vel[1] += CASING_WORLD_GRAVITY_MPS2 * dt;
                if !is_finite_vec3(*pos) || !is_finite_vec3(*vel) {
                    return false;
                }
            } else if casing.world_pos.is_some_and(|p| !is_finite_vec3(p))
                || casing.world_vel.is_some_and(|v| !is_finite_vec3(v))
            {
                return false;
            }
            casing.x_norm.is_finite()
                && casing.y_norm.is_finite()
                && casing.vx_norm.is_finite()
                && casing.vy_norm.is_finite()
        });

        self.tracers.retain_mut(|tracer| {
            tracer.age_ms = tracer.age_ms.saturating_add(dt_ms);
            if tracer.age_ms >= tracer.life_ms {
                return false;
            }
            tracer.start_x.is_finite()
                && tracer.start_y.is_finite()
                && tracer.end_x.is_finite()
                && tracer.end_y.is_finite()
                && tracer.world_start.is_none_or(is_finite_vec3)
                && tracer.world_end.is_none_or(is_finite_vec3)
        });

        self.sparks.retain_mut(|spark| {
            spark.age_ms = spark.age_ms.saturating_add(dt_ms);
            if spark.age_ms >= spark.life_ms {
                return false;
            }
            if !spark.x_norm.is_finite()
                || !spark.y_norm.is_finite()
                || !spark.vx_norm.is_finite()
                || !spark.vy_norm.is_finite()
            {
                return false;
            }
            spark.x_norm += spark.vx_norm * dt;
            spark.y_norm += spark.vy_norm * dt;
            spark.vy_norm += SPARK_GRAVITY_NORM * dt;
            if let (Some(pos), Some(vel)) = (&mut spark.world_pos, &mut spark.world_vel) {
                if !is_finite_vec3(*pos) || !is_finite_vec3(*vel) {
                    return false;
                }
                pos[0] += vel[0] * dt;
                pos[1] += vel[1] * dt;
                pos[2] += vel[2] * dt;
                vel[1] += SPARK_WORLD_GRAVITY_MPS2 * dt;
                if !is_finite_vec3(*pos) || !is_finite_vec3(*vel) {
                    return false;
                }
            } else if spark.world_pos.is_some_and(|p| !is_finite_vec3(p))
                || spark.world_vel.is_some_and(|v| !is_finite_vec3(v))
            {
                return false;
            }
            spark.x_norm.is_finite()
                && spark.y_norm.is_finite()
                && spark.vx_norm.is_finite()
                && spark.vy_norm.is_finite()
        });
    }

    /// Returns normalized muzzle star flash alpha in `[0.0, 1.0]`.
    pub fn muzzle_star_alpha(&self) -> f32 {
        (self.muzzle_star_ms as f32 / MUZZLE_STAR_DURATION_MS as f32).clamp(0.0, 1.0)
    }

    /// Clears all active particles and resets muzzle-star state without shrinking
    /// internal buffer capacities.
    pub fn clear(&mut self) {
        self.casings.clear();
        self.tracers.clear();
        self.sparks.clear();
        self.muzzle_star_ms = 0;
        self.muzzle_star_scale = COLT_MUZZLE_STAR_SCALE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_empty_and_preallocated() {
        let fx = BallisticsFxState::default();
        assert!(fx.casings.is_empty());
        assert!(fx.tracers.is_empty());
        assert!(fx.sparks.is_empty());
        assert_eq!(fx.muzzle_star_ms, 0);
        assert_eq!(fx.muzzle_star_alpha(), 0.0);
        assert!(fx.casings.capacity() >= MAX_SHELL_CASINGS);
        assert!(fx.tracers.capacity() >= MAX_BULLET_TRACERS);
        assert!(fx.sparks.capacity() >= MAX_IMPACT_SPARKS);
    }

    #[test]
    fn colt_and_thompson_spawn_brass_casing_single_tracer_and_scales() {
        let mut colt_fx = BallisticsFxState::default();
        colt_fx.spawn_gunshot(0, false);

        assert_eq!(colt_fx.muzzle_star_ms, 75);
        assert!((colt_fx.muzzle_star_scale - 1.0).abs() < 1e-6);
        assert!((colt_fx.muzzle_star_alpha() - 1.0).abs() < 1e-6);
        assert_eq!(colt_fx.casings.len(), 1);
        assert_eq!(colt_fx.tracers.len(), 1);
        assert!(colt_fx.sparks.is_empty());

        let casing = colt_fx.casings[0];
        assert!(!casing.is_shotgun_hull);
        assert!((casing.x_norm - 0.55).abs() < 1e-6);
        assert!((casing.y_norm - 0.56).abs() < 1e-6);
        assert!(casing.vx_norm > 0.0, "casing must arc right");
        assert!(casing.vy_norm < 0.0, "casing must arc upward");

        let tracer = colt_fx.tracers[0];
        assert!(!tracer.is_pellet);
        assert!((tracer.start_x - 0.54).abs() < 1e-6);
        assert!((tracer.start_y - 0.55).abs() < 1e-6);
        assert!((tracer.end_x - 0.50).abs() <= 0.02);
        assert!((tracer.end_y - 0.50).abs() <= 0.02);

        let mut thompson_fx = BallisticsFxState::default();
        thompson_fx.spawn_gunshot(1, false);
        assert_eq!(thompson_fx.muzzle_star_ms, 75);
        assert!((thompson_fx.muzzle_star_scale - 1.2).abs() < 1e-6);
        assert_eq!(thompson_fx.casings.len(), 1);
        assert!(!thompson_fx.casings[0].is_shotgun_hull);
        assert_eq!(thompson_fx.tracers.len(), 1);
        assert!(!thompson_fx.tracers[0].is_pellet);
        assert!(thompson_fx.sparks.is_empty());
    }

    #[test]
    fn pump_shotgun_spawns_red_hull_five_buckshot_pellets_and_large_muzzle_star() {
        let mut fx = BallisticsFxState::default();
        fx.spawn_gunshot(2, false);

        assert_eq!(fx.muzzle_star_ms, 75);
        assert!((fx.muzzle_star_scale - 1.6).abs() < 1e-6);
        assert_eq!(fx.casings.len(), 1);
        assert!(fx.casings[0].is_shotgun_hull);
        assert_eq!(fx.tracers.len(), 5);
        assert!(fx.tracers.iter().all(|t| t.is_pellet));
        assert!(fx.sparks.is_empty());

        // Buckshot pellets should have distinct spread endpoints near crosshair.
        for tracer in &fx.tracers {
            assert!((tracer.start_x - 0.54).abs() < 1e-6);
            assert!((tracer.start_y - 0.55).abs() < 1e-6);
            assert!((tracer.end_x - 0.50).abs() <= 0.05);
            assert!((tracer.end_y - 0.50).abs() <= 0.05);
        }
        assert!(fx.tracers.windows(2).any(|w| w[0].end_x != w[1].end_x));
    }

    #[test]
    fn hit_landed_spawns_five_outward_impact_sparks() {
        let mut fx = BallisticsFxState::default();
        fx.spawn_gunshot(0, true);

        assert_eq!(fx.sparks.len(), 5);
        for spark in &fx.sparks {
            assert!((spark.x_norm - 0.50).abs() < 1e-6);
            assert!((spark.y_norm - 0.50).abs() < 1e-6);
            let speed_sq = spark.vx_norm * spark.vx_norm + spark.vy_norm * spark.vy_norm;
            assert!(speed_sq > 0.01, "spark should burst outward");
        }
    }

    #[test]
    fn tick_applies_gravity_decays_muzzle_star_and_expires_particles() {
        let mut fx = BallisticsFxState::default();
        fx.spawn_gunshot(0, true);

        let initial_casing = fx.casings[0];
        let initial_spark = fx.sparks[0];

        // Advance by 50 ms (dt = 0.05 s) and check exact Euler step + gravity.
        fx.tick(50);
        assert_eq!(fx.muzzle_star_ms, 25);
        assert!((fx.muzzle_star_alpha() - (25.0 / 75.0)).abs() < 1e-5);

        let stepped_casing = fx.casings[0];
        assert_eq!(stepped_casing.age_ms, 50);
        assert!(
            (stepped_casing.x_norm - (initial_casing.x_norm + initial_casing.vx_norm * 0.05)).abs()
                < 1e-6
        );
        assert!(
            (stepped_casing.y_norm - (initial_casing.y_norm + initial_casing.vy_norm * 0.05)).abs()
                < 1e-6
        );
        assert!((stepped_casing.vy_norm - (initial_casing.vy_norm + 1.9 * 0.05)).abs() < 1e-6);

        let stepped_spark = fx.sparks[0];
        assert_eq!(stepped_spark.age_ms, 50);
        assert!(
            (stepped_spark.x_norm - (initial_spark.x_norm + initial_spark.vx_norm * 0.05)).abs()
                < 1e-6
        );
        assert!(
            (stepped_spark.y_norm - (initial_spark.y_norm + initial_spark.vy_norm * 0.05)).abs()
                < 1e-6
        );
        assert!((stepped_spark.vy_norm - (initial_spark.vy_norm + 0.9 * 0.05)).abs() < 1e-6);

        // Tracers expire quickly (~80..100 ms), muzzle star at 75 ms.
        fx.tick(100);
        assert_eq!(fx.muzzle_star_ms, 0);
        assert_eq!(fx.muzzle_star_alpha(), 0.0);
        assert!(fx.tracers.is_empty());
        assert!(!fx.casings.is_empty());

        // Sparks expire within ~350 ms; casings expire within ~1000 ms.
        fx.tick(400);
        assert!(fx.sparks.is_empty());
        assert!(!fx.casings.is_empty());

        fx.tick(1000);
        assert!(fx.casings.is_empty());
    }

    #[test]
    fn particle_alpha_helpers_fade_as_expected() {
        let mut casing = ShellCasing {
            x_norm: 0.55,
            y_norm: 0.56,
            vx_norm: 0.3,
            vy_norm: -0.4,
            age_ms: 0,
            life_ms: 1000,
            is_shotgun_hull: false,
            world_pos: None,
            world_vel: None,
        };
        assert_eq!(casing.alpha(), 1.0);
        casing.age_ms = 700;
        assert_eq!(casing.alpha(), 1.0);
        casing.age_ms = 850;
        assert!((casing.alpha() - 0.5).abs() < 1e-5);
        casing.age_ms = 1000;
        assert_eq!(casing.alpha(), 0.0);

        let tracer = BulletTracer {
            start_x: 0.54,
            start_y: 0.55,
            end_x: 0.50,
            end_y: 0.50,
            age_ms: 40,
            life_ms: 80,
            is_pellet: false,
            is_enemy: false,
            world_start: None,
            world_end: None,
        };
        assert!((tracer.alpha() - 0.5).abs() < 1e-5);

        let spark = ImpactSpark {
            x_norm: 0.50,
            y_norm: 0.50,
            vx_norm: 0.1,
            vy_norm: -0.1,
            age_ms: 75,
            life_ms: 300,
            world_pos: None,
            world_vel: None,
        };
        assert!((spark.alpha() - 0.75).abs() < 1e-5);
    }

    #[test]
    fn capacity_caps_are_strictly_enforced_without_growing_buffers() {
        let mut fx = BallisticsFxState::default();
        let initial_casing_cap = fx.casings.capacity();
        let initial_tracer_cap = fx.tracers.capacity();
        let initial_spark_cap = fx.sparks.capacity();

        for _ in 0..40 {
            fx.spawn_gunshot(2, true);
        }

        assert_eq!(fx.casings.len(), MAX_SHELL_CASINGS);
        assert_eq!(fx.tracers.len(), MAX_BULLET_TRACERS);
        assert_eq!(fx.sparks.len(), MAX_IMPACT_SPARKS);
        assert_eq!(fx.casings.capacity(), initial_casing_cap);
        assert_eq!(fx.tracers.capacity(), initial_tracer_cap);
        assert_eq!(fx.sparks.capacity(), initial_spark_cap);
    }

    #[test]
    fn non_finite_particles_are_dropped_during_tick() {
        let mut fx = BallisticsFxState::default();
        fx.casings.push(ShellCasing {
            x_norm: f32::NAN,
            y_norm: 0.5,
            vx_norm: 0.1,
            vy_norm: 0.1,
            age_ms: 0,
            life_ms: 500,
            is_shotgun_hull: false,
            world_pos: None,
            world_vel: None,
        });
        fx.tracers.push(BulletTracer {
            start_x: 0.54,
            start_y: f32::INFINITY,
            end_x: 0.50,
            end_y: 0.50,
            age_ms: 0,
            life_ms: 100,
            is_pellet: false,
            is_enemy: false,
            world_start: None,
            world_end: None,
        });
        fx.sparks.push(ImpactSpark {
            x_norm: 0.5,
            y_norm: 0.5,
            vx_norm: f32::NEG_INFINITY,
            vy_norm: 0.0,
            age_ms: 0,
            life_ms: 200,
            world_pos: None,
            world_vel: None,
        });
        fx.casings.push(ShellCasing {
            x_norm: 0.5,
            y_norm: 0.5,
            vx_norm: 0.1,
            vy_norm: -0.1,
            age_ms: 0,
            life_ms: 500,
            is_shotgun_hull: false,
            world_pos: Some([f32::NAN, 1.0, 2.0]),
            world_vel: Some([1.0, 1.0, 0.0]),
        });
        fx.tracers.push(BulletTracer {
            start_x: 0.54,
            start_y: 0.55,
            end_x: 0.50,
            end_y: 0.50,
            age_ms: 0,
            life_ms: 100,
            is_pellet: false,
            is_enemy: false,
            world_start: Some([0.0, 1.0, 0.0]),
            world_end: Some([0.0, f32::INFINITY, 10.0]),
        });
        fx.sparks.push(ImpactSpark {
            x_norm: 0.5,
            y_norm: 0.5,
            vx_norm: 0.1,
            vy_norm: 0.1,
            age_ms: 0,
            life_ms: 200,
            world_pos: Some([0.0, 1.0, 5.0]),
            world_vel: Some([0.0, f32::NAN, 0.0]),
        });
        fx.muzzle_star_scale = f32::NAN;

        fx.tick(16);

        assert!(fx.casings.is_empty());
        assert!(fx.tracers.is_empty());
        assert!(fx.sparks.is_empty());
        assert!(fx.muzzle_star_scale.is_finite());
    }

    #[test]
    fn clear_empties_all_vectors_and_resets_muzzle_star() {
        let mut fx = BallisticsFxState::default();
        fx.spawn_gunshot(2, true);
        assert!(!fx.casings.is_empty());
        assert!(!fx.tracers.is_empty());
        assert!(!fx.sparks.is_empty());
        assert_eq!(fx.muzzle_star_ms, 75);

        fx.clear();

        assert!(fx.casings.is_empty());
        assert!(fx.tracers.is_empty());
        assert!(fx.sparks.is_empty());
        assert_eq!(fx.muzzle_star_ms, 0);
        assert_eq!(fx.muzzle_star_alpha(), 0.0);
        assert!((fx.muzzle_star_scale - 1.0).abs() < 1e-6);
    }

    #[test]
    fn deterministic_prng_produces_identical_sequences() {
        let mut a = BallisticsFxState::default();
        let mut b = BallisticsFxState::default();

        for (slot, hit) in [(0, false), (1, true), (2, true), (2, false)] {
            a.spawn_gunshot(slot, hit);
            b.spawn_gunshot(slot, hit);
            a.tick(33);
            b.tick(33);
        }

        assert_eq!(a, b);
    }

    #[test]
    fn spawn_enemy_tracer_marks_is_enemy_and_allocates_nothing() {
        let mut fx = BallisticsFxState::default();
        let initial_cap = fx.tracers.capacity();

        // Player gunshot tracer is not marked enemy.
        fx.spawn_gunshot(0, false);
        assert_eq!(fx.tracers.len(), 1);
        assert!(!fx.tracers[0].is_enemy);

        // Screen-projected 2D enemy tracer preserves normalized endpoints.
        fx.spawn_enemy_tracer([0.22, 0.34, 0.0], [0.51, 0.58, 0.0]);
        assert_eq!(fx.tracers.len(), 2);
        let screen_tracer = fx.tracers[1];
        assert!(screen_tracer.is_enemy);
        assert!(!screen_tracer.is_pellet);
        assert!((screen_tracer.start_x - 0.22).abs() < 1e-6);
        assert!((screen_tracer.start_y - 0.34).abs() < 1e-6);
        assert!((screen_tracer.end_x - 0.51).abs() < 1e-6);
        assert!((screen_tracer.end_y - 0.58).abs() < 1e-6);

        // 3D world-space enemy tracer maps deterministically to finite viewport coords.
        fx.spawn_enemy_tracer([18.0, 2.2, 24.0], [0.0, 1.5, 0.0]);
        let world_tracer = *fx.tracers.last().unwrap();
        assert!(world_tracer.is_enemy);
        assert!(world_tracer.start_x.is_finite() && (0.0..=1.0).contains(&world_tracer.start_x));
        assert!(world_tracer.start_y.is_finite() && (0.0..=1.0).contains(&world_tracer.start_y));
        assert!(world_tracer.end_x.is_finite() && (0.0..=1.0).contains(&world_tracer.end_x));
        assert!(world_tracer.end_y.is_finite() && (0.0..=1.0).contains(&world_tracer.end_y));
        assert!(
            world_tracer.start_x > 0.5,
            "enemy to the right (+X) should originate on right half of viewport"
        );

        // Non-finite inputs are ignored cleanly.
        let count_before_nan = fx.tracers.len();
        fx.spawn_enemy_tracer([f32::NAN, 1.0, 2.0], [0.0, 0.0, 0.0]);
        fx.spawn_enemy_tracer([1.0, 1.0, 2.0], [0.0, f32::INFINITY, 0.0]);
        assert_eq!(fx.tracers.len(), count_before_nan);

        // Flooding beyond MAX_BULLET_TRACERS never reallocates.
        for i in 0..48 {
            fx.spawn_enemy_tracer([-12.0 + i as f32, 1.6, 15.0], [0.0, 1.5, 0.0]);
        }
        assert_eq!(fx.tracers.len(), MAX_BULLET_TRACERS);
        assert_eq!(fx.tracers.capacity(), initial_cap);
        assert!(fx.tracers.iter().all(|t| t.is_enemy));

        // Enemy tracers expire cleanly on tick.
        fx.tick(200);
        assert!(fx.tracers.is_empty());
    }

    #[test]
    fn spawn_gunshot_world_and_enemy_tracer_populate_and_tick_3d_physics() {
        let mut fx = BallisticsFxState::default();
        let initial_caps = (
            fx.casings.capacity(),
            fx.tracers.capacity(),
            fx.sparks.capacity(),
        );

        let muzzle = [10.0, 1.5, 20.0];
        let aim_dir = [0.0, 0.0, 1.0];
        let impact = [10.0, 1.5, 45.0];
        fx.spawn_gunshot_world(0, true, Some(muzzle), Some(aim_dir), Some(impact));

        assert_eq!(fx.casings.len(), 1);
        assert_eq!(fx.tracers.len(), 1);
        assert_eq!(fx.sparks.len(), 5);

        let tracer = fx.tracers[0];
        assert_eq!(tracer.world_start, Some(muzzle));
        let w_end = tracer.world_end.expect("tracer has 3D world_end");
        assert!((w_end[2] - impact[2]).abs() < 1e-4);

        let casing0 = fx.casings[0];
        let c_pos0 = casing0.world_pos.expect("casing has 3D world_pos");
        let c_vel0 = casing0.world_vel.expect("casing has 3D world_vel");
        assert!(c_vel0[0] > 0.0, "casing ejects to the right (+X)");
        assert!(c_vel0[1] > 0.0, "casing ejects upward (+Y)");

        let spark0 = fx.sparks[0];
        let s_pos0 = spark0.world_pos.expect("spark has 3D world_pos");
        let s_vel0 = spark0.world_vel.expect("spark has 3D world_vel");
        assert_eq!(s_pos0, impact);

        // Advance 50 ms (dt = 0.05 s) and verify exact 3D Euler step + gravity.
        fx.tick(50);
        let c_pos1 = fx.casings[0].world_pos.unwrap();
        let c_vel1 = fx.casings[0].world_vel.unwrap();
        for axis in 0..3 {
            assert!((c_pos1[axis] - (c_pos0[axis] + c_vel0[axis] * 0.05)).abs() < 1e-5);
        }
        assert!((c_vel1[1] - (c_vel0[1] - 9.81 * 0.05)).abs() < 1e-5);

        let s_pos1 = fx.sparks[0].world_pos.unwrap();
        let s_vel1 = fx.sparks[0].world_vel.unwrap();
        for axis in 0..3 {
            assert!((s_pos1[axis] - (s_pos0[axis] + s_vel0[axis] * 0.05)).abs() < 1e-5);
        }
        assert!((s_vel1[1] - (s_vel0[1] - 4.5 * 0.05)).abs() < 1e-5);

        // 3D enemy tracer preserves exact world endpoints; screen-projected keeps None.
        let enemy_start = [18.0, 2.2, 24.0];
        let enemy_end = [0.0, 1.5, 0.0];
        fx.spawn_enemy_tracer(enemy_start, enemy_end);
        let enemy_tracer = *fx.tracers.last().unwrap();
        assert!(enemy_tracer.is_enemy);
        assert_eq!(enemy_tracer.world_start, Some(enemy_start));
        assert_eq!(enemy_tracer.world_end, Some(enemy_end));

        fx.spawn_enemy_tracer([0.22, 0.34, 0.0], [0.51, 0.58, 0.0]);
        let screen_enemy = *fx.tracers.last().unwrap();
        assert!(screen_enemy.is_enemy);
        assert_eq!(screen_enemy.world_start, None);
        assert_eq!(screen_enemy.world_end, None);

        assert_eq!(
            (
                fx.casings.capacity(),
                fx.tracers.capacity(),
                fx.sparks.capacity(),
            ),
            initial_caps
        );
    }
}
