//! Live player combat, weapon feedback, vehicle health/fuel, and hostile
//! pursuer fire simulation.
//!
//! Pure `#![forbid(unsafe_code)]` gameplay module designed to be stepped from
//! the live session loop without external crate dependencies.

#![forbid(unsafe_code)]

/// Default player maximum health (`0..=100`).
pub const DEFAULT_PLAYER_MAX_HEALTH: i32 = 100;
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

/// Weapon slot index for the Colt 1911 pistol.
pub const SLOT_COLT_1911: usize = 0;
/// Weapon slot index for the Thompson 1928 submachine gun.
pub const SLOT_THOMPSON_1928: usize = 1;

/// Fire cooldown for the Colt 1911 in milliseconds.
pub const COLT_FIRE_COOLDOWN_MS: u32 = 240;
/// Fire cooldown for the Thompson 1928 in milliseconds.
pub const THOMPSON_FIRE_COOLDOWN_MS: u32 = 90;
/// Upward camera recoil kick (radians) for the Colt 1911.
pub const COLT_RECOIL_PITCH_RAD: f32 = 0.045;
/// Upward camera recoil kick (radians) for the Thompson 1928.
pub const THOMPSON_RECOIL_PITCH_RAD: f32 = 0.022;
/// Per-shot hit damage for the Colt 1911.
pub const COLT_DAMAGE: i32 = 40;
/// Per-shot hit damage for the Thompson 1928.
pub const THOMPSON_DAMAGE: i32 = 25;
/// Maximum horizontal firearm hitscan range in meters.
pub const WEAPON_MAX_RANGE_M: f32 = 75.0;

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

/// Persistent player & vehicle combat state.
#[derive(Clone, Debug, PartialEq)]
pub struct CombatState {
    pub player_health: i32,
    pub player_max_health: i32,
    pub car_health: f32,
    pub car_fuel: f32,
    pub muzzle_flash_ms: u32,
    pub recoil_pitch_rad: f32,
    pub fire_cooldown_ms: u32,
    pub reload_remaining_ms: u32,
    pub damage_flash_ms: u32,
    pub shots_fired: u32,
    pub hits_landed: u32,
    pub enemies_defeated: u32,
    pub morello_fire_timer_ms: u32,
    pub game_over: bool,
    pub status_toast: Option<(String, u32)>,
}

impl Default for CombatState {
    fn default() -> Self {
        Self {
            player_health: DEFAULT_PLAYER_MAX_HEALTH,
            player_max_health: DEFAULT_PLAYER_MAX_HEALTH,
            car_health: DEFAULT_CAR_HEALTH,
            car_fuel: DEFAULT_CAR_FUEL,
            muzzle_flash_ms: 0,
            recoil_pitch_rad: 0.0,
            fire_cooldown_ms: 0,
            reload_remaining_ms: 0,
            damage_flash_ms: 0,
            shots_fired: 0,
            hits_landed: 0,
            enemies_defeated: 0,
            morello_fire_timer_ms: 0,
            game_over: false,
            status_toast: None,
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
        self.recoil_pitch_rad = 0.0;
        self.fire_cooldown_ms = 0;
        self.reload_remaining_ms = 0;
        self.damage_flash_ms = 0;
        self.morello_fire_timer_ms = 0;
        self.game_over = false;
        self.status_toast = None;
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

    /// Active Czech combat status toast message, if its timer has not expired.
    pub fn active_toast(&self) -> Option<&str> {
        self.status_toast
            .as_ref()
            .and_then(|(msg, remaining_ms)| (*remaining_ms > 0).then_some(msg.as_str()))
    }

    /// Display a Czech combat status toast for `duration_ms` milliseconds.
    pub fn set_toast(&mut self, msg: impl Into<String>, duration_ms: u32) {
        if duration_ms == 0 {
            self.status_toast = None;
        } else {
            self.status_toast = Some((msg.into(), duration_ms));
        }
    }

    /// Apply damage to the player, clamping health to `>= 0`, triggering the
    /// damage flash, and setting `game_over` when health reaches `0`.
    pub fn apply_player_damage(&mut self, amount: i32) {
        if amount <= 0 {
            return;
        }
        self.player_health = self.player_health.saturating_sub(amount).max(0);
        self.damage_flash_ms = DAMAGE_FLASH_DURATION_MS;
        if self.player_health == 0 {
            self.game_over = true;
        }
    }

    /// Apply damage to the player's vehicle, clamping hull integrity to `>= 0.0`.
    /// When the car reaches `0.0` while the player is inside, splashes damage to
    /// the player and triggers `game_over`.
    pub fn apply_car_damage(&mut self, amount: f32, player_in_car: bool) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let current = if self.car_health.is_finite() {
            self.car_health
        } else {
            0.0
        };
        self.car_health = (current - amount).clamp(0.0, DEFAULT_CAR_HEALTH);
        if self.car_health <= 0.0 && player_in_car {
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

    /// Advance combat timers, manual reload, weapon firing + hitscan, and
    /// hostile Morello pursuer bursts for one frame tick.
    #[allow(clippy::too_many_arguments)]
    pub fn step_combat(
        &mut self,
        dt_ms: u32,
        player_xz: [f32; 2],
        player_yaw: f32,
        in_car: bool,
        fire_requested: bool,
        reload_requested: bool,
        active_slot: usize,
        can_fire_weapon: bool,
        can_reload_weapon: bool,
        targets: &mut [CombatTarget],
        morello_pursuer_xz: Option<[f32; 2]>,
    ) -> CombatTickOutput {
        let mut output = CombatTickOutput::default();
        let was_game_over = self.game_over;

        // Decay visual & weapon timers.
        self.muzzle_flash_ms = self.muzzle_flash_ms.saturating_sub(dt_ms);
        self.damage_flash_ms = self.damage_flash_ms.saturating_sub(dt_ms);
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

        if let Some((_, remaining)) = &mut self.status_toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.status_toast = None;
            }
        }

        // Advance active reload timer.
        if self.reload_remaining_ms > 0 {
            self.reload_remaining_ms = self.reload_remaining_ms.saturating_sub(dt_ms);
            if self.reload_remaining_ms == 0 {
                output.reload_completed = true;
                self.set_toast("PŘEBITO", 1400);
            }
        }

        if !self.game_over {
            // Start manual reload if requested and eligible.
            if reload_requested && !self.is_reloading() && can_reload_weapon {
                self.reload_remaining_ms = RELOAD_DURATION_MS;
                output.reload_started = true;
                self.set_toast("PŘEBÍJENÍ...", RELOAD_DURATION_MS);
            }

            // Fire active weapon if requested and ready.
            if fire_requested
                && !self.is_reloading()
                && self.fire_cooldown_ms == 0
                && can_fire_weapon
            {
                let (cooldown_ms, recoil_kick, damage) = match active_slot {
                    SLOT_THOMPSON_1928 => (
                        THOMPSON_FIRE_COOLDOWN_MS,
                        THOMPSON_RECOIL_PITCH_RAD,
                        THOMPSON_DAMAGE,
                    ),
                    _ => (COLT_FIRE_COOLDOWN_MS, COLT_RECOIL_PITCH_RAD, COLT_DAMAGE),
                };

                self.muzzle_flash_ms = MUZZLE_FLASH_DURATION_MS;
                self.recoil_pitch_rad = (self.recoil_pitch_rad + recoil_kick).clamp(0.0, 0.35);
                self.fire_cooldown_ms = cooldown_ms;
                self.shots_fired = self.shots_fired.saturating_add(1);
                output.shot_fired = true;

                if let Some(hit_idx) =
                    Self::ray_hit_test_xz(player_xz, player_yaw, WEAPON_MAX_RANGE_M, targets)
                {
                    let target = &mut targets[hit_idx];
                    target.health = target.health.saturating_sub(damage).max(0);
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
                            if in_car {
                                self.apply_car_damage(MORELLO_CAR_DAMAGE, true);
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
}
