//! Campaign scene metadata and the remaining host-authored controllers.
//!
//! [`script_owns_chapter`] identifies scenes where only the VM can request a
//! story transition. [`CampaignChapterState`] supplies fallback objectives for the
//! remaining chapters. [`Mise14ParnikState`] handles the boat scene separately,
//! and [`AutodromRaceState`] supports the standalone race.

#![forbid(unsafe_code)]

/// Total laps required to complete the Fairplay Autodrom race (`mise06-autodrom`).
pub const AUTODROM_TOTAL_LAPS: u32 = 3;
/// Number of ordered checkpoints around the closed Fairplay Autodrom circuit.
pub const AUTODROM_CHECKPOINTS_PER_LAP: usize = 6;
/// Arrival radius (meters) for clearing an Autodrom checkpoint.
pub const AUTODROM_CHECKPOINT_RADIUS_M: f32 = 24.0;

/// Rival progression speeds in checkpoints per millisecond.
const AUTODROM_RIVAL_PACES_CP_PER_MS: [f32; 3] = [0.00018, 0.00016, 0.00014];
/// Initial staggered grid head-start for the 3 AI rivals so Tommy starts 4th.
const AUTODROM_RIVAL_INITIAL_PROGRESS: [f32; 3] = [0.30, 0.22, 0.14];
/// Default banner display duration (milliseconds) for race start and lap announcements.
const AUTODROM_BANNER_DURATION_MS: u32 = 2500;
/// Banner display duration (milliseconds) when crossing the finish line.
const AUTODROM_FINISH_BANNER_DURATION_MS: u32 = 4000;

/// Closed 6-checkpoint oval circuit offsets `(forward_m, right_m)` relative to start pose.
///
/// Forms a smooth ~110–120 m radius loop with checkpoint 0 straight ahead along `start_yaw`
/// (~105 m) and ~112–117 m segment spacing between consecutive checkpoints.
const AUTODROM_LOOP_LOCAL: [[f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP] = [
    [105.0, 0.0],
    [200.0, 65.0],
    [175.0, 175.0],
    [65.0, 215.0],
    [-25.0, 145.0],
    [-5.0, 35.0],
];

/// Distance ahead along `start_yaw` (meters) to the councilman on the upper deck stage.
pub const PARNIK_COUNCILMAN_DISTANCE_M: f32 = 24.0;
/// Distance behind along `-start_yaw` (meters) to Paulie's stern escape boat.
pub const PARNIK_BOAT_DISTANCE_M: f32 = 18.0;
/// Approach radius (meters) to spot the councilman on stage.
pub const PARNIK_SPOT_RADIUS_M: f32 = 16.0;
/// Attack reach (meters) to eliminate the councilman on stage.
pub const PARNIK_ELIMINATE_RADIUS_M: f32 = 24.0;
/// Arrival radius (meters) to board Paulie's escape boat at the stern.
pub const PARNIK_BOAT_RADIUS_M: f32 = 10.0;

fn finite_or_zero(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn dist_xz(a: [f32; 2], b: [f32; 2]) -> f32 {
    if !a[0].is_finite() || !a[1].is_finite() || !b[0].is_finite() || !b[1].is_finite() {
        return f32::INFINITY;
    }
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn project_waypoint_xz(origin_xz: [f32; 2], yaw_rad: f32, distance_m: f32) -> [f32; 2] {
    let ox = finite_or_zero(origin_xz[0]);
    let oz = finite_or_zero(origin_xz[1]);
    let yaw = finite_or_zero(yaw_rad);
    let dist = finite_or_zero(distance_m);
    let (sin_y, cos_y) = yaw.sin_cos();
    [ox + sin_y * dist, oz + cos_y * dist]
}

fn interpolate_loop_xz(
    checkpoints_xz: &[[f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP],
    progress: f32,
) -> [f32; 2] {
    let p = finite_or_zero(progress).max(0.0);
    let wrapped = p.rem_euclid(AUTODROM_CHECKPOINTS_PER_LAP as f32);
    let seg_idx = (wrapped.floor() as usize) % AUTODROM_CHECKPOINTS_PER_LAP;
    let frac = (wrapped - wrapped.floor()).clamp(0.0, 1.0);
    let prev_idx = (seg_idx + AUTODROM_CHECKPOINTS_PER_LAP - 1) % AUTODROM_CHECKPOINTS_PER_LAP;
    let a = checkpoints_xz[prev_idx];
    let b = checkpoints_xz[seg_idx];
    [a[0] + (b[0] - a[0]) * frac, a[1] + (b[1] - a[1]) * frac]
}

/// Host race simulation used by the standalone Autodrom mode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutodromRaceState {
    pub active: bool,
    pub checkpoints_xz: [[f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP],
    pub(crate) course_target: Option<[f32; 2]>,
    pub current_lap: u32,
    pub checkpoint_index: usize,
    pub checkpoints_passed: u32,
    pub race_elapsed_ms: u32,
    pub position: u32,
    pub rival_progress: [f32; 3],
    pub rival_xz: [[f32; 2]; 3],
    pub distance_to_checkpoint_m: f32,
    pub finished: bool,
    pub won: bool,
    pub banner_timer_ms: u32,
    pub last_banner: Option<String>,
}

impl AutodromRaceState {
    pub(crate) fn is_circuit_mission(mission_name: &str) -> bool {
        mission_name.eq_ignore_ascii_case("mise06-autodrom")
    }

    /// Construct initial Autodrom race state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise06-autodrom"` case-insensitively;
    /// otherwise returns an inactive default state.
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !Self::is_circuit_mission(mission_name) {
            return Self::default();
        }
        let start_x = finite_or_zero(start_pos[0]);
        let start_z = finite_or_zero(start_pos[2]);
        let yaw = finite_or_zero(start_yaw);
        let (sin_y, cos_y) = yaw.sin_cos();
        let fwd = [sin_y, cos_y];
        let right = [cos_y, -sin_y];

        let mut checkpoints_xz = [[0.0_f32; 2]; AUTODROM_CHECKPOINTS_PER_LAP];
        for (slot, [fwd_m, right_m]) in checkpoints_xz.iter_mut().zip(AUTODROM_LOOP_LOCAL) {
            *slot = [
                start_x + fwd[0] * fwd_m + right[0] * right_m,
                start_z + fwd[1] * fwd_m + right[1] * right_m,
            ];
        }

        let rival_progress = AUTODROM_RIVAL_INITIAL_PROGRESS;
        let rival_xz = [
            interpolate_loop_xz(&checkpoints_xz, rival_progress[0]),
            interpolate_loop_xz(&checkpoints_xz, rival_progress[1]),
            interpolate_loop_xz(&checkpoints_xz, rival_progress[2]),
        ];
        let distance_to_checkpoint_m = dist_xz([start_x, start_z], checkpoints_xz[0]);

        Self {
            active: true,
            checkpoints_xz,
            course_target: None,
            current_lap: 1,
            checkpoint_index: 0,
            checkpoints_passed: 0,
            race_elapsed_ms: 0,
            position: 4,
            rival_progress,
            rival_xz,
            distance_to_checkpoint_m,
            finished: false,
            won: false,
            banner_timer_ms: AUTODROM_BANNER_DURATION_MS,
            last_banner: Some("ZÁVOD FAIRPLAY — START!".to_string()),
        }
    }

    /// Advance the Fairplay Autodrom race by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], speed_kmh: f32) {
        if !self.active {
            return;
        }
        let _ = finite_or_zero(speed_kmh).max(0.0);
        self.banner_timer_ms = self.banner_timer_ms.saturating_sub(dt_ms);

        if self.finished {
            return;
        }

        self.race_elapsed_ms = self.race_elapsed_ms.saturating_add(dt_ms);

        // Advance all 3 AI rivals smoothly along the closed 6-checkpoint loop.
        let dt_f = dt_ms as f32;
        for ((progress, xz), pace) in self
            .rival_progress
            .iter_mut()
            .zip(self.rival_xz.iter_mut())
            .zip(AUTODROM_RIVAL_PACES_CP_PER_MS)
        {
            let current = finite_or_zero(*progress).max(0.0);
            *progress = current + pace * dt_f;
            *xz = interpolate_loop_xz(&self.checkpoints_xz, *progress);
        }

        let pos_valid = player_pos[0].is_finite() && player_pos[2].is_finite();
        let player_xz = [player_pos[0], player_pos[2]];

        let mut lap_just_finished = false;
        if pos_valid {
            let target_cp =
                self.checkpoints_xz[self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP];
            let dist = dist_xz(player_xz, target_cp);
            self.distance_to_checkpoint_m = dist;

            if dist <= AUTODROM_CHECKPOINT_RADIUS_M {
                self.checkpoints_passed = self.checkpoints_passed.saturating_add(1);
                self.checkpoint_index = (self.checkpoint_index + 1) % AUTODROM_CHECKPOINTS_PER_LAP;

                if self.checkpoint_index == 0 {
                    if self.current_lap >= AUTODROM_TOTAL_LAPS {
                        self.finished = true;
                        self.distance_to_checkpoint_m = 0.0;
                        lap_just_finished = true;
                    } else {
                        self.current_lap = self.current_lap.saturating_add(1);
                        self.banner_timer_ms = AUTODROM_BANNER_DURATION_MS;
                        self.last_banner = Some(if self.current_lap >= AUTODROM_TOTAL_LAPS {
                            "POSLEDNÍ KOLO!".to_string()
                        } else {
                            format!("KOLO {} / {}", self.current_lap, AUTODROM_TOTAL_LAPS)
                        });
                    }
                }

                if !self.finished {
                    let next_cp =
                        self.checkpoints_xz[self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP];
                    self.distance_to_checkpoint_m = dist_xz(player_xz, next_cp);
                }
            }
        }

        // Compute live race position (1..=4) against the 3 AI rivals.
        let segment_fraction = if self.finished || !pos_valid {
            0.0
        } else {
            let next_idx = self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP;
            let prev_idx =
                (next_idx + AUTODROM_CHECKPOINTS_PER_LAP - 1) % AUTODROM_CHECKPOINTS_PER_LAP;
            let seg_len =
                dist_xz(self.checkpoints_xz[prev_idx], self.checkpoints_xz[next_idx]).max(1.0);
            let dist_to_next = finite_or_zero(self.distance_to_checkpoint_m).max(0.0);
            (1.0 - dist_to_next / seg_len).clamp(0.0, 0.999)
        };
        let player_progress = self.checkpoints_passed as f32 + segment_fraction;
        let rivals_ahead = self
            .rival_progress
            .iter()
            .filter(|&&r| finite_or_zero(r) > player_progress)
            .count() as u32;
        self.position = (1 + rivals_ahead).clamp(1, 4);

        if lap_just_finished {
            self.won = self.position == 1;
            self.banner_timer_ms = AUTODROM_FINISH_BANNER_DURATION_MS;
            self.last_banner = Some(if self.won {
                "VÍTĚZSTVÍ V ZÁVODĚ!".to_string()
            } else {
                format!("DOJEL JSI NA {}. MÍSTĚ", self.position)
            });
        }
    }

    /// Czech HUD objective text for the active Fairplay race.
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        if self.finished {
            Some("Závod Fairplay dokončen!".to_string())
        } else {
            Some(format!(
                "Závod Fairplay — Kolo {}/{} | Pozice {}/4",
                self.current_lap.min(AUTODROM_TOTAL_LAPS),
                AUTODROM_TOTAL_LAPS,
                self.position
            ))
        }
    }

    /// Active center-screen Czech banner text while its timer is non-zero.
    pub fn active_banner(&self) -> Option<&str> {
        if !self.active || self.banner_timer_ms == 0 {
            return None;
        }
        self.last_banner.as_deref()
    }

    /// Host commentary for the current lap or finish.
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        if self.finished {
            return Some(if self.won {
                "Ralph: Dokázal jsi to, Tommy! Celý autodrom šílí, Don Salieri bude nadšený!"
            } else {
                "Ralph: Dobrá jízda, Tommy, ale na první místo to tentokrát nestačilo."
            });
        }
        Some(match self.current_lap {
            1 => "Komentátor: Závod na autodromu v Lost Heaven odstartoval — drž se v zatáčkách!",
            2 => "Komentátor: Druhé kolo! Závodní speciál drží stopu, dožeň čelo závodu!",
            _ => "Komentátor: Poslední kolo! Šlápni na plyn a dojeď pro vítězství!",
        })
    }

    /// World-space `[x, z]` coordinates of the player's next checkpoint, if racing.
    pub fn next_checkpoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active || self.finished {
            return None;
        }
        self.course_target.or_else(|| {
            Some(self.checkpoints_xz[self.checkpoint_index % AUTODROM_CHECKPOINTS_PER_LAP])
        })
    }

    /// World-space `[x, z]` positions of the 3 AI race rivals.
    pub fn rival_positions_xz(&self) -> &[[f32; 2]; 3] {
        &self.rival_xz
    }
}

/// Active phase of Chapter 14 "Všechno nejlepší — Parník" (`mise14-parnik`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ParnikPhase {
    #[default]
    FindCouncilman,
    EliminateCouncilman,
    EscapeToBoat,
    MissionComplete,
}

/// Dedicated host controller for the boat scene (`mise14-parnik`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mise14ParnikState {
    pub active: bool,
    pub phase: ParnikPhase,
    pub councilman_xz: [f32; 2],
    pub boat_xz: [f32; 2],
    pub distance_to_target_m: f32,
    pub elapsed_ms: u32,
    pub toast: Option<(String, u32)>,
}

impl Mise14ParnikState {
    /// Construct initial Chapter 14 "Všechno nejlepší — Parník" state for `mission_name`.
    ///
    /// Activates only when `mission_name` matches `"mise14-parnik"` case-insensitively,
    /// placing the councilman `24 m` ahead along `start_yaw` (upper deck stage) and Paulie's
    /// escape boat `18 m` behind along `-start_yaw` (stern).
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        if !mission_name.eq_ignore_ascii_case("mise14-parnik") {
            return Self::default();
        }
        let start_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        let councilman_xz = project_waypoint_xz(start_xz, yaw, PARNIK_COUNCILMAN_DISTANCE_M);
        let boat_xz = project_waypoint_xz(start_xz, yaw, -PARNIK_BOAT_DISTANCE_M);
        let distance_to_target_m = dist_xz(start_xz, councilman_xz);

        Self {
            active: true,
            phase: ParnikPhase::FindCouncilman,
            councilman_xz,
            boat_xz,
            distance_to_target_m,
            elapsed_ms: 0,
            toast: None,
        }
    }

    /// Advance Chapter 14 "Všechno nejlepší — Parník" by `dt_ms`.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3], attack_triggered: bool) {
        if !self.active {
            return;
        }

        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }

        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);

        if self.phase == ParnikPhase::MissionComplete {
            self.distance_to_target_m = 0.0;
            return;
        }

        if !player_pos[0].is_finite() || !player_pos[2].is_finite() {
            return;
        }
        let player_xz = [player_pos[0], player_pos[2]];

        match self.phase {
            ParnikPhase::FindCouncilman => {
                self.distance_to_target_m = dist_xz(player_xz, self.councilman_xz);
                if self.distance_to_target_m <= PARNIK_SPOT_RADIUS_M {
                    self.phase = ParnikPhase::EliminateCouncilman;
                    self.toast = Some(("Radní je na pódiu! Zneškodni ho!".to_string(), 3000));
                }
            }
            ParnikPhase::EliminateCouncilman => {
                self.distance_to_target_m = dist_xz(player_xz, self.councilman_xz);
                if attack_triggered && self.distance_to_target_m <= PARNIK_ELIMINATE_RADIUS_M {
                    self.phase = ParnikPhase::EscapeToBoat;
                    self.distance_to_target_m = dist_xz(player_xz, self.boat_xz);
                    self.toast = Some((
                        "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                        3200,
                    ));
                }
            }
            ParnikPhase::EscapeToBoat => {
                self.distance_to_target_m = dist_xz(player_xz, self.boat_xz);
                if self.distance_to_target_m <= PARNIK_BOAT_RADIUS_M {
                    self.phase = ParnikPhase::MissionComplete;
                    self.distance_to_target_m = 0.0;
                    self.toast = Some(("Útěk člunem se zdařil! Mise splněna!".to_string(), 3500));
                }
            }
            ParnikPhase::MissionComplete => {}
        }
    }

    /// Czech HUD objective text for Chapter 14 "Všechno nejlepší — Parník".
    pub fn objective_text(&self) -> Option<String> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            ParnikPhase::FindCouncilman => {
                "Všechno nejlepší: Najdi radního na horní palubě parníku".to_string()
            }
            ParnikPhase::EliminateCouncilman => {
                "Všechno nejlepší: Zneškodni radního na pódiu!".to_string()
            }
            ParnikPhase::EscapeToBoat => {
                "Všechno nejlepší: Uteč na záď k Paulieho člunu!".to_string()
            }
            ParnikPhase::MissionComplete => "Mise splněna — únik z parníku se zdařil!".to_string(),
        })
    }

    /// Host dialogue for the current boat objective.
    pub fn subtitle_text(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        Some(match self.phase {
            ParnikPhase::FindCouncilman => {
                "Tommy: Jsem na palubě parníku Lost Heaven Queen. Musím najít radního u pódia."
            }
            ParnikPhase::EliminateCouncilman => {
                "Radní: Dámy a pánové, děkuji vám za toto vřelé přivítání k mým narozeninám!"
            }
            ParnikPhase::EscapeToBoat => {
                "Paulie: Mám nastartovaný člun u zádi, Tommy! Skákej dolů, než se sem seběhnou bodyguardi!"
            }
            ParnikPhase::MissionComplete => {
                "Paulie: To byla jízda, Tommy! Oslava skončila, mizíme přes řeku do přístavu!"
            }
        })
    }

    /// Center-screen Czech mission completion banner once Tommy reaches Paulie's boat.
    pub fn mission_banner(&self) -> Option<&'static str> {
        (self.active && self.phase == ParnikPhase::MissionComplete)
            .then_some("MISE SPLNĚNA — VŠECHNO NEJLEPŠÍ!")
    }

    /// Active Czech toast notification while its timer is non-zero.
    pub fn active_toast(&self) -> Option<&str> {
        if !self.active {
            return None;
        }
        self.toast
            .as_ref()
            .and_then(|(msg, remaining)| (*remaining > 0).then_some(msg.as_str()))
    }

    /// World-space `[x, z]` coordinates of the active steamboat mission waypoint.
    pub fn active_waypoint_xz(&self) -> Option<[f32; 2]> {
        if !self.active {
            return None;
        }
        match self.phase {
            ParnikPhase::FindCouncilman | ParnikPhase::EliminateCouncilman => {
                Some(self.councilman_xz)
            }
            ParnikPhase::EscapeToBoat => Some(self.boat_xz),
            ParnikPhase::MissionComplete => None,
        }
    }
}

/// Maximum number of hostile NPCs tracked simultaneously in a [`CampaignChapterState`] chapter.
pub const CAMPAIGN_MAX_ENEMIES: usize = 8;
/// Arrival radius (meters) for reaching a chapter's primary objective waypoint.
pub const CHAPTER_OBJECTIVE_RADIUS_M: f32 = 8.0;
/// Arrival radius (meters) for reaching a chapter's exit / extraction waypoint.
pub const CHAPTER_EXIT_RADIUS_M: f32 = 8.5;
/// Interaction radius (meters) for picking up a Medkit station.
pub const CHAPTER_MEDKIT_RADIUS_M: f32 = 3.5;
/// Health restored by a host medkit station.
pub const CHAPTER_MEDKIT_HEAL_AMOUNT: f32 = 50.0;
/// Default hit points for chapter hostiles.
pub const CHAPTER_ENEMY_BASE_HP: f32 = 100.0;
/// Default display duration (milliseconds) for chapter status toasts.
const CHAPTER_TOAST_DURATION_MS: u32 = 3000;

/// Scene catalogue entry. The objective, dialogue and encounter fields belong
/// to the host fallback and are empty for scenes run by the script VM.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CampaignChapterDescriptor {
    /// `0` for Tutorial, `1..=20` for story chapters, `99` for Freeride Extreme.
    pub chapter_number: u8,
    /// Scene identifier in the menu's casing.
    pub scene_id: &'static str,
    pub czech_title: &'static str,
    pub czech_objective: &'static str,
    pub czech_intro_subtitle: &'static str,
    pub czech_complete_subtitle: &'static str,
    /// A unique static `CHANGE_MISSION` destination for VM scenes, or the host's
    /// fallback link. Branching scripts have no single destination.
    pub next_scene_id: Option<&'static str>,
    /// Spawn-local `[right_m, forward_m]` objective offset relative to player spawn.
    pub target_offset_xz: [f32; 2],
    pub enemy_count: u8,
    pub has_medkit: bool,
}

impl CampaignChapterDescriptor {
    fn script_owned(&self) -> bool {
        matches!(self.chapter_number, 1..=3 | 6 | 8 | 20)
    }

    fn dedicated(&self) -> bool {
        self.script_owned() || self.scene_id == "mise14-parnik"
    }
}

const fn script_scene(
    chapter_number: u8,
    scene_id: &'static str,
    czech_title: &'static str,
    next_scene_id: Option<&'static str>,
) -> CampaignChapterDescriptor {
    CampaignChapterDescriptor {
        chapter_number,
        scene_id,
        czech_title,
        next_scene_id,
        czech_objective: "",
        czech_intro_subtitle: "",
        czech_complete_subtitle: "",
        target_offset_xz: [0.0; 2],
        enemy_count: 0,
        has_medkit: false,
    }
}

/// Scene catalogue for the story, Tutorial and Freeride Extreme.
pub const CAMPAIGN_CHAPTERS: &[CampaignChapterDescriptor] = &[
    // ── Tutorial ─────────────────────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 0,
        scene_id: "TUTORIAL",
        czech_title: "Výuka — Sklad",
        czech_objective: "Vyzkoušej pohyb, střelbu na střelnici a ovládání vozu ve skladu",
        czech_intro_subtitle: "Vincenzo: Vítej ve skladu, Tommy. Než vyrazíš do ulic, natrénuj si střelbu i jízdu.",
        czech_complete_subtitle: "Vincenzo: Výborně, základy máš v malíku. Teď už můžeš vyrazit do Lost Heaven.",
        next_scene_id: Some("MISE01"),
        target_offset_xz: [0.0, 14.0],
        enemy_count: 1,
        has_medkit: true,
    },
    // ── Chapter 1: Nabídka, která se neodmítá ────────────────────────────────
    script_scene(1, "MISE01", "Nabídka, která se neodmítá", Some("mise02a-taxi")),
    // ── Chapter 2: Uprchlík ──────────────────────────────────────────────────
    script_scene(2, "mise02a-taxi", "Uprchlík — Taxikář", Some("mise02-ulicka")),
    script_scene(2, "mise02-ulicka", "Uprchlík — Ulička", Some("MISE02-SALIERY")),
    script_scene(2, "MISE02-SALIERY", "Uprchlík — Salieriho bar", Some("MISE03-SALIERY")),
    // ── Chapter 3: Molotov Party ─────────────────────────────────────────────
    script_scene(3, "MISE03-SALIERY", "Molotov Party — Salieriho bar", Some("mise03-morello")),
    script_scene(3, "mise03-morello", "Molotov Party", Some("MISE03-SALIERYKONEC")),
    script_scene(3, "MISE03-SALIERYKONEC", "Molotov Party — Návrat", Some("MISE04-SALIERY")),
    // ── Chapter 4: Běžná rutina ──────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 4,
        scene_id: "MISE04-SALIERY",
        czech_title: "Běžná rutina — Salieriho bar",
        czech_objective: "Vyslechni pokyny k výběru výpalného a připrav se na cestu s Pauliem a Samem",
        czech_intro_subtitle: "Don Salieri: Dneska objedete podniky a vyberete peníze za ochranu. Naposledy jedete ke Clarkovu motorestu.",
        czech_complete_subtitle: "Paulie: Vyzvedneme si bouchačky u Vincenza a vyrazíme do města.",
        next_scene_id: Some("mise04-mesto"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 4,
        scene_id: "mise04-mesto",
        czech_title: "Běžná rutina — Město",
        czech_objective: "Objedťe místní podniky v Lost Heaven a vyrazte ven z města ke Clarkovu motorestu",
        czech_intro_subtitle: "Sam: První zastávka je pekařství, pak čínská prádelna a nakonec Clarkův motorest za městem.",
        czech_complete_subtitle: "Paulie: Město máme hotové, teď už jen ten motorest na venkově.",
        next_scene_id: Some("MISE04-MOTOREST"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 4,
        scene_id: "mise04-krajina",
        czech_title: "Běžná rutina — Venkov",
        czech_objective: "Dojeď po venkovské silnici ke Clarkovu motorestu",
        czech_intro_subtitle: "Paulie: U motorestu je podezřelé ticho. Radši buď připravený, Tommy.",
        czech_complete_subtitle: "Tommy: Jsme u motorestu, jdu dovnitř najít Sama.",
        next_scene_id: Some("MISE04-MOTOREST"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 4,
        scene_id: "MISE04-MOTOREST",
        czech_title: "Běžná rutina — Clarkův motorest",
        czech_objective: "Probojuj se Clarkovým motorestem, zachraň Sama a získej peníze",
        czech_intro_subtitle: "Paulie: Je to past! Sama drží uvnitř motorestu — prostřílej si cestu dovnitř, Tommy!",
        czech_complete_subtitle: "Sam: Díky, Tommy, zachránil jsi mi krk. Odvez mě zpátky do města, musíme to říct Donovi.",
        next_scene_id: Some("mise05-mesto"),
        target_offset_xz: [0.0, 18.0],
        enemy_count: 4,
        has_medkit: true,
    },
    // ── Chapter 5: Fairplay — Sabotáž ────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 5,
        scene_id: "MISE05-SALIERY",
        czech_title: "Fairplay — Salieriho bar",
        czech_objective: "Vyslechni plán Dona Salieriho na sabotáž soupeřova závodního vozu",
        czech_intro_subtitle: "Frank: Zítra se jede velký závod na autodromu. Musíš v noci odvézt soupeřův speciál k Lucasovi.",
        czech_complete_subtitle: "Ralph: Na autodromu tě pustí hlídač Bobby. Hlavně auto nerozbij cestou zpátky!",
        next_scene_id: Some("mise05-mesto"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 5,
        scene_id: "mise05-mesto",
        czech_title: "Fairplay — Sabotáž",
        czech_objective: "Dostaň soupeřův závodní speciál k Lucasovi Bertonemu a vrať ho před svítáním na autodrom",
        czech_intro_subtitle: "Lucas Bertone: Dovez mi tu evropskou raketu do garáže pod mostem, trochu jí upravím motor.",
        czech_complete_subtitle: "Lucas Bertone: Hotovo! Zítra v posledním kole soupeři odejde motor. Teď rychle zpátky na okruh.",
        next_scene_id: Some("mise06-autodrom"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 2,
        has_medkit: false,
    },
    // ── Chapter 6: Fairplay — Závod ──────────────────────────────────────────
    script_scene(6, "MISE06-SALIERY", "Fairplay — Závod (Bar)", Some("mise06-mesto")),
    script_scene(6, "mise06-mesto", "Fairplay — Cesta na autodrom", None),
    script_scene(6, "mise06-autodrom", "Fairplay — Závod", Some("mise06-oslava")),
    script_scene(6, "mise06-oslava", "Fairplay — Oslava", Some("mise06-mesto")),
    // ── Chapter 7: Sára & Radši si zvykej ────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 7,
        scene_id: "MISE07-SALIERY",
        czech_title: "Sára — Salieriho bar",
        czech_objective: "Nabídni Sáře doprovod domů přes noční Čínskou čtvrť",
        czech_intro_subtitle: "Luigi: Tommy, prosím tě, doprovoď mou dceru Sáru domů — kolem baru se potulují nějací výrostci.",
        czech_complete_subtitle: "Sára: Díky, Tommy. S tebou se v noci nebudu bát.",
        next_scene_id: Some("MISE07-SARA"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 7,
        scene_id: "MISE07-SARA",
        czech_title: "Sára",
        czech_objective: "Obraň Sáru před pouličním gangem a bezpečně ji doprovoď domů",
        czech_intro_subtitle: "Sára: Tommy, pozor! To jsou ti chuligáni z minule — blokují nám cestu uličkou!",
        czech_complete_subtitle: "Sára: Děkuji, Tommy, zachránil jsi mě. Pojď na chvíli dál, ošetřím ti ty rány.",
        next_scene_id: Some("MISE07B-CHULIGANI"),
        target_offset_xz: [0.0, 18.0],
        enemy_count: 3,
        has_medkit: true,
    },
    CampaignChapterDescriptor {
        chapter_number: 7,
        scene_id: "MISE07B-SALIERY",
        czech_title: "Radši si zvykej — Salieriho bar",
        czech_objective: "Vyslechni Donův rozkaz k odplatě za přepadení Sáry",
        czech_intro_subtitle: "Don Salieri: V mé čtvrti nikdo nebude obtěžovat Luigiho dceru. Dejte těm výrostkům lekci!",
        czech_complete_subtitle: "Paulie: Vezmeme si baseballky a vyrazíme k opuštěné čerpací stanici v Čínské čtvrti.",
        next_scene_id: Some("MISE07B-CHULIGANI"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 7,
        scene_id: "MISE07B-CHULIGANI",
        czech_title: "Radši si zvykej — Chuligáni",
        czech_objective: "Rozpráš gang chuligánů v Čínské čtvrti a vyřiď jejich vůdce",
        czech_intro_subtitle: "Paulie: Tamhle stojí celá jejich banda! Ukážeme jim, komu patří Malá Itálie!",
        czech_complete_subtitle: "Paulie: To jim bude stačit na hodně dlouho. Mizíme odtud, než přijedou poldové!",
        next_scene_id: Some("mise08-hotel"),
        target_offset_xz: [0.0, 20.0],
        enemy_count: 4,
        has_medkit: true,
    },
    // ── Chapter 8: Kněz ──────────────────────────────────────────────────────
    script_scene(8, "mise08-mesto", "Kněz — Město", None),
    script_scene(8, "mise08-hotel", "Kněz — Hotel Corleone", Some("mise08-kostel")),
    script_scene(8, "mise08-kostel", "Kněz — Kostel", Some("mise08-mesto")),
    // ── Chapter 9: Výlet do přírody ──────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 9,
        scene_id: "MISE09-SALIERY",
        czech_title: "Výlet do přírody — Salieriho bar",
        czech_objective: "Vyzvedni si zbraně a vyraz se Samem a Pauliem na farmu pro zásilku whisky",
        czech_intro_subtitle: "Don Salieri: Dnes v noci přivážíme kanadskou whisky. Počkejte na farmě za městem, než přijede náklaďák.",
        czech_complete_subtitle: "Paulie: Vezmeme náklaďák ze skladu a jedem za město. Bude to snadný kšeft.",
        next_scene_id: Some("mise09-krajina"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 9,
        scene_id: "MISE09-MESTO",
        czech_title: "Výlet do přírody — Město",
        czech_objective: "Vyzvedni náklaďák ve skladu a vyraz ven z města na opuštěnou farmu",
        czech_intro_subtitle: "Paulie: Venku leje jako z konve. Přes most dojedeme rovnou na venkovskou farmu.",
        czech_complete_subtitle: "Tommy: Blížíme se k farmě — ale všude kolem je až moc světla a hluku.",
        next_scene_id: Some("mise09-krajina"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 9,
        scene_id: "mise09-krajina",
        czech_title: "Výlet do přírody — Farma",
        czech_objective: "Probojuj se deštivou farmou, zachraň zraněného Sama a odraz přepadení",
        czech_intro_subtitle: "Paulie: Zabili naše chlapy! Sam je uvězněný ve stodole — jdi ho najít, kryju ti záda!",
        czech_complete_subtitle: "Sam: Díky, hoši... byla to policejní léčka. Naložte mě na korbu a zmizte zpátky do města!",
        next_scene_id: Some("MISE10-LETISTE"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 5,
        has_medkit: true,
    },
    CampaignChapterDescriptor {
        chapter_number: 9,
        scene_id: "MISE09-PREJIMKA",
        czech_title: "Výlet do přírody — Přejímka",
        czech_objective: "Odraz zbývající pronásledovatele a doprav Sama k doktorovi",
        czech_intro_subtitle: "Paulie: Stále nám jedou za zadkem! Střílej po nich z korby, Tommy!",
        czech_complete_subtitle: "Paulie: Setřásli jsme je! Doktor dá Sama dohromady.",
        next_scene_id: Some("MISE10-LETISTE"),
        target_offset_xz: [0.0, 18.0],
        enemy_count: 3,
        has_medkit: true,
    },
    // ── Chapter 10: Omerta ───────────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 10,
        scene_id: "MISE10-SALIERY",
        czech_title: "Omerta — Salieriho bar",
        czech_objective: "Vyslechni rozkaz Dona Salieriho — Frank zradil rodinu a ukradl účetní knihy",
        czech_intro_subtitle: "Don Salieri: Frank mě zradil a chce svědčit u federálů. Najdi ho, Tommy, a získej zpět účetní knihy.",
        czech_complete_subtitle: "Tommy: Frank byl vždycky přítel... ale rozkaz Dona se neodmítá.",
        next_scene_id: Some("MISE10-LETISTE"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 10,
        scene_id: "MISE10-MESTO",
        czech_title: "Omerta — Město",
        czech_objective: "Vystopuj Franka přes informátory ve městě až na městské letiště",
        czech_intro_subtitle: "Velký Biff: Federálové vezou Franka na letiště za městem. Jestli chceš mluvit s Frankem, pospěš si!",
        czech_complete_subtitle: "Tommy: Konvoj míří přímo do hangáru na letišti. Musím tam být včas.",
        next_scene_id: Some("MISE10-LETISTE"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 10,
        scene_id: "MISE10-LETISTE",
        czech_title: "Omerta — Letiště",
        czech_objective: "Vyřaď federální agenty na letišti a dostihni Franka u hangáru",
        czech_intro_subtitle: "Tommy: Frank stojí u letadla a všude kolem jsou federálové. Musím vyčistit ranvej!",
        czech_complete_subtitle: "Frank: Díky, Tommy... necháš mě odletět s rodinou. Účetní knihy jsou v bance, tady máš klíč.",
        next_scene_id: Some("MISE11-VILA"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 5,
        has_medkit: true,
    },
    // ── Chapter 11: Návštěva lepších lidí ────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 11,
        scene_id: "MISE11-SALIERY",
        czech_title: "Návštěva lepších lidí — Salieriho bar",
        czech_objective: "Seznam se se Salvatorovým plánem na vloupání do prokurátorovy vily",
        czech_intro_subtitle: "Don Salieri: Státní zástupce má v sejfu důkazy proti rodině. Se Salvatorem se v noci vloupejte do jeho vily.",
        czech_complete_subtitle: "Salvatore: Dej mi pár minut u sejfu, Tommy, a otevřu ti ho jako konzervu.",
        next_scene_id: Some("MISE11-VILA"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 11,
        scene_id: "mise11-mesto",
        czech_title: "Návštěva lepších lidí — Město",
        czech_objective: "Vyzvedni Salvatora a dojeď k vile v Oak Hill",
        czech_intro_subtitle: "Salvatore: Nahoře v Oak Hill bydlí jen samí boháči. Zaparkuj u brány a drž se ve stínu.",
        czech_complete_subtitle: "Tommy: Jsme u vily. Jdeme dovnitř pro ty dokumenty.",
        next_scene_id: Some("MISE11-VILA"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 11,
        scene_id: "MISE11-VILA",
        czech_title: "Návštěva lepších lidí — Vila",
        czech_objective: "Pronikni do prokurátorovy vily v Oak Hill, otevři sejf a unikni ochrance",
        czech_intro_subtitle: "Salvatore: V zahradě hlídají stráže se psy. Dostaň mě k pracovně se sejfem v prvním patře!",
        czech_complete_subtitle: "Tommy: Dokumenty ze sejfu máme! Rychle k autu, než se vrátí prokurátor!",
        next_scene_id: Some("mise12-garage"),
        target_offset_xz: [0.0, 16.0],
        enemy_count: 4,
        has_medkit: true,
    },
    // ── Chapter 12: Skvělý obchod ────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 12,
        scene_id: "MISE12-SALIERY",
        czech_title: "Skvělý obchod — Salieriho bar",
        czech_objective: "Připrav se s Pauliem a Samem na nákup whisky v patrových garážích",
        czech_intro_subtitle: "Don Salieri: V patrové garáži v centru kupujeme velkou zásilku alkoholu. Dohlédněte, ať obchod proběhne hladce.",
        czech_complete_subtitle: "Paulie: Vezmeme si pořádné bouchačky, u takhle velkých kšeftů nikdy nevíš.",
        next_scene_id: Some("mise12-garage"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 12,
        scene_id: "MISE12-MESTO",
        czech_title: "Skvělý obchod — Město",
        czech_objective: "Dojeď k vícepodlažní garáži v Central Islandu",
        czech_intro_subtitle: "Sam: Obchod probíhá na střeše garáže. Zaparkujeme nahoře a přeložíme bedny.",
        czech_complete_subtitle: "Tommy: Vjíždíme do garáže, oči na stopkách.",
        next_scene_id: Some("mise12-garage"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 12,
        scene_id: "mise12-garage",
        czech_title: "Skvělý obchod — Garáž",
        czech_objective: "Probojuj se patry garáže proti Morellově přepadení a odvez náklaďák s whisky",
        czech_intro_subtitle: "Paulie: Morellovi zabijáci zablokovali výjezd! Prostřílej nám cestu dolů přes všechna patra!",
        czech_complete_subtitle: "Sam: Celá garáž je čistá a whisky je v bezpečí! Vyjíždíme ke skladu!",
        next_scene_id: Some("MISE13-RESTAURACE"),
        target_offset_xz: [0.0, 16.0],
        enemy_count: 5,
        has_medkit: true,
    },
    // ── Chapter 13: Bon Appétit ──────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 13,
        scene_id: "mise13-mesto",
        czech_title: "Bon Appétit — Město",
        czech_objective: "Odvez Dona Salieriho na oběd do Pepeho restaurace",
        czech_intro_subtitle: "Don Salieri: Carlo dneska onemocněl, tak mě do Pepeho restaurace zavezeš ty, Tommy.",
        czech_complete_subtitle: "Don Salieri: Pepe vaří nejlepší těstoviny v Lost Heaven. Pojď se mnou na oběd.",
        next_scene_id: Some("MISE13-RESTAURACE"),
        target_offset_xz: [0.0, 20.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 13,
        scene_id: "MISE13-RESTAURACE",
        czech_title: "Bon Appétit — Pepeho restaurace",
        czech_objective: "Ochraň Dona Salieriho před Morellovými atentátníky v Pepeho restauraci",
        czech_intro_subtitle: "Don Salieri: K zemi, Tommy! Morellovi chlapi rozstříleli výlohu — jdou přímo po mně!",
        czech_complete_subtitle: "Don Salieri: Zachránil jsi mi život, Tommy. Tohle mohl prozradit jedině zrádce Carlo!",
        next_scene_id: Some("mise14-parnik"),
        target_offset_xz: [0.0, 14.0],
        enemy_count: 4,
        has_medkit: true,
    },
    CampaignChapterDescriptor {
        chapter_number: 13,
        scene_id: "MISE13-MESTO2",
        czech_title: "Bon Appétit — Útok",
        czech_objective: "Dovez Dona Salieriho před byt zrádce Carla v Malé Itálii",
        czech_intro_subtitle: "Don Salieri: Carlo zaplatí za zradu ještě dnes. Jedeme k jeho bytu!",
        czech_complete_subtitle: "Don Salieri: Zastav tady, Tommy — a vyřiď toho hada osobně.",
        next_scene_id: Some("MISE13-ZRADCE"),
        target_offset_xz: [0.0, 20.0],
        enemy_count: 2,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 13,
        scene_id: "MISE13-ZRADCE",
        czech_title: "Bon Appétit — Zrádce Carlo",
        czech_objective: "Dopadni a zneškodni zrádce Carla a jeho komplice na dvorku",
        czech_intro_subtitle: "Carlo: Dostali jste mě! Ale zadarmo se nevzdám!",
        czech_complete_subtitle: "Don Salieri: Takhle končí každý, kdo zradí rodinu Salieri. Odteď je to otevřená válka s Morellem.",
        next_scene_id: Some("mise14-parnik"),
        target_offset_xz: [0.0, 16.0],
        enemy_count: 3,
        has_medkit: true,
    },
    // ── Chapter 14: Všechno nejlepší ─────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 14,
        scene_id: "MISE14-SALIERY",
        czech_title: "Všechno nejlepší — Salieriho bar",
        czech_objective: "Vyslechni plán atentátu na zkorumpovaného radního během plavby parníkem",
        czech_intro_subtitle: "Don Salieri: Radní slaví narozeniny na parníku Lost Heaven Queen. Dostaneš se tam v přestrojení za námořníka.",
        czech_complete_subtitle: "Paulie: Až bude po všem, budu na tebe čekat v motorovém člunu u zádi parníku.",
        next_scene_id: Some("mise14-parnik"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 14,
        scene_id: "mise14-mesto",
        czech_title: "Všechno nejlepší — Město",
        czech_objective: "Dojeď k přístavišti a naloď se na parník Lost Heaven Queen",
        czech_intro_subtitle: "Tommy: Parník vyplouvá za chvíli. Musím získat námořnickou uniformu a dostat se na palubu.",
        czech_complete_subtitle: "Tommy: Jsem na palubě, slavnost právě začíná.",
        next_scene_id: Some("mise14-parnik"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 14,
        scene_id: "mise14-parnik",
        czech_title: "Všechno nejlepší — Parník",
        czech_objective: "Najdi radního na horní palubě parníku, zneškodni ho a uteč k Paulieho člunu",
        czech_intro_subtitle: "Tommy: Jsem na palubě parníku Lost Heaven Queen. Musím najít radního u pódia.",
        czech_complete_subtitle: "Paulie: To byla jízda, Tommy! Oslava skončila, mizíme přes řeku do přístavu!",
        next_scene_id: Some("MISE15-PRISTAV"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 1,
        has_medkit: true,
    },
    // ── Chapter 15: Bastard se štěstím ───────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 15,
        scene_id: "mise15-saliery",
        czech_title: "Bastard se štěstím — Salieriho bar",
        czech_objective: "Připrav plán likvidace Sergia Morella v přístavu",
        czech_intro_subtitle: "Don Salieri: Sergio Morello už nám třikrát proklouzl mezi prsty. Tentokrát se před námi neschová!",
        czech_complete_subtitle: "Paulie: Musíme ho vystopovat až k dokům v přístavu a skoncovat s ním jednou provždy.",
        next_scene_id: Some("MISE15-PRISTAV"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 15,
        scene_id: "mise15-mesto",
        czech_title: "Bastard se štěstím — Město",
        czech_objective: "Pronásleduj Sergia Morella ulicemi města až k bráně přístavu",
        czech_intro_subtitle: "Tommy: Sergio ujíždí směrem do Works Quarter! Nesmím ho ztratit z dohledu!",
        czech_complete_subtitle: "Tommy: Schoval se v přístavním areálu — teď už nemá kam utéct!",
        next_scene_id: Some("MISE15-PRISTAV"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 15,
        scene_id: "MISE15-PRISTAV",
        czech_title: "Bastard se štěstím — Přístav",
        czech_objective: "Probojuj se přístavem, vyčisti skladiště a zlikviduj Sergia Morella",
        czech_intro_subtitle: "Tommy: Celý přístav je plný Sergiových ozbrojenců a odstřelovačů na jeřábech. Musím se dostat ke skladu!",
        czech_complete_subtitle: "Tommy: Sergio Morello je vyřízený. Tím končí jeho štěstí — teď zbývá jen jeho bratr.",
        next_scene_id: Some("MISE16-LETISTE"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 6,
        has_medkit: true,
    },
    // ── Chapter 16: Smetánka ─────────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 16,
        scene_id: "MISE16-SALIERY",
        czech_title: "Smetánka — Salieriho bar",
        czech_objective: "Vyslechni plán posledního úderu proti samotnému Donu Morellovi",
        czech_intro_subtitle: "Don Salieri: Dnes večer je Morello v divadle. Po představení ho s Pauliem a Samem jednou provždy odstraňte.",
        czech_complete_subtitle: "Sam: Žádné slitování — dneska válka o Lost Heaven skončí.",
        next_scene_id: Some("MISE16-LETISTE"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 16,
        scene_id: "mise16-mesto",
        czech_title: "Smetánka — Město",
        czech_objective: "Pronásleduj limuzínu Dona Morella z centra ven z města",
        czech_intro_subtitle: "Paulie: Tamhle vyjíždí Morellova stříbrná limuzína! Drž se jí za nárazníkem, Tommy!",
        czech_complete_subtitle: "Sam: Míří z města na venkov — určitě chce uletět ze soukromého letiště!",
        next_scene_id: Some("MISE16-LETISTE"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 16,
        scene_id: "mise16-krajina",
        czech_title: "Smetánka — Venkov",
        czech_objective: "Dohon Morellovu kolonu po venkovských silnicích až na letiště",
        czech_intro_subtitle: "Paulie: Ještě kousek, brzy budeme na letišti! Nesmí vzlétnout!",
        czech_complete_subtitle: "Tommy: Vjeli na letiště — teď ho dostaneme!",
        next_scene_id: Some("MISE16-LETISTE"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 16,
        scene_id: "MISE16-LETISTE",
        czech_title: "Smetánka — Letiště",
        czech_objective: "Zlikviduj Morellovu ochranku na ranveji a zastav Dona Morella před útěkem",
        czech_intro_subtitle: "Sam: Morello běží k letadlu! Vyřaď jeho ochranku a prostřel motory, než vzlétne!",
        czech_complete_subtitle: "Paulie: Je po něm! Don Morello je mrtvý — Lost Heaven patří Salierimu!",
        next_scene_id: Some("mise17-vezeni"),
        target_offset_xz: [0.0, 24.0],
        enemy_count: 5,
        has_medkit: true,
    },
    // ── Chapter 17: Volební kampaň ───────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 17,
        scene_id: "mise17-saliery",
        czech_title: "Volební kampaň — Salieriho bar",
        czech_objective: "Vyslechni úkol na odstranění politika ze staré vězeňské věže",
        czech_intro_subtitle: "Don Salieri: Ten politik chce zničit náš byznys. Ze strážní věže staré věznice budeš mít čistý výstřel.",
        czech_complete_subtitle: "Vincenzo: Tady máš odstřelovačku Mosin-Nagant. Jedna rána a mizíš.",
        next_scene_id: Some("mise17-vezeni"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 17,
        scene_id: "mise17-mesto",
        czech_title: "Volební kampaň — Město",
        czech_objective: "Dojeď ke staré opuštěné věznici na severu města",
        czech_intro_subtitle: "Tommy: Přes starou věznici se dostanu na strážní věž přímo naproti ostrůvku, kde má politik projev.",
        czech_complete_subtitle: "Tommy: Jsem u kanálu pod věznicí, jdu dovnitř.",
        next_scene_id: Some("mise17-vezeni"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 17,
        scene_id: "mise17-vezeni",
        czech_title: "Volební kampaň — Stará věznice",
        czech_objective: "Probojuj se starou věznicí na strážní věž a zlikviduj stráže i cíl",
        czech_intro_subtitle: "Tommy: Stará věznice je plná ozbrojených pobudů. Musím se probojovat na věž a splnit úkol.",
        czech_complete_subtitle: "Tommy: Úkol splněn. Teď rychle ven z věznice, než ji obklíčí policie.",
        next_scene_id: Some("mise18-pristav"),
        target_offset_xz: [0.0, 16.0],
        enemy_count: 5,
        has_medkit: true,
    },
    // ── Chapter 18: Jen tak pro radost ───────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 18,
        scene_id: "MISE18-SALIERY",
        czech_title: "Jen tak pro radost — Salieriho bar",
        czech_objective: "Vyslechni plán krádeže bedny kubánských doutníků z přístavu",
        czech_intro_subtitle: "Don Salieri: V přístavu leží zásilka vzácných doutníků. Uneste náklaďák a přivezte je do našeho skladu.",
        czech_complete_subtitle: "Paulie: Zní to jako hračka — vezmeme si pár zbraní a vyrazíme k dokům.",
        next_scene_id: Some("mise18-pristav"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 18,
        scene_id: "mise18-mesto",
        czech_title: "Jen tak pro radost — Město",
        czech_objective: "Zastav nákladní vůz, převezmi papíry a vjeď do přístavu",
        czech_intro_subtitle: "Sam: Nejdřív musíme získat papíry od řidiče a pak zajet přímo ke skladu v přístavu.",
        czech_complete_subtitle: "Tommy: Doklady máme, míříme k přístavní bráně.",
        next_scene_id: Some("mise18-pristav"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 18,
        scene_id: "mise18-pristav",
        czech_title: "Jen tak pro radost — Přístav",
        czech_objective: "Získej bedny z přístavního skladu, zneškodni ostrahu a odhal pravý náklad",
        czech_intro_subtitle: "Paulie: Nakládej ty bedny, Tommy — a pozor, ostraha si nás všimla!",
        czech_complete_subtitle: "Paulie: To nejsou doutníky, Tommy — jsou to diamanty! Salieri nám lhal! Musíme si zařídit vlastní budoucnost.",
        next_scene_id: Some("mise19-banka"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 5,
        has_medkit: true,
    },
    // ── Chapter 19: Melouch ──────────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 19,
        scene_id: "MISE19-PAULI",
        czech_title: "Melouch — Paulieho byt",
        czech_objective: "Domluv s Pauliem plán vyloupení First National Bank",
        czech_intro_subtitle: "Paulie: Jedna velká akce v bance a máme vystaráno na celý život, Tommy. Jdeš do toho se mnou?",
        czech_complete_subtitle: "Tommy: Dobře, Paulie. Jednou a naposledy — a pak vypadneme z tohohle života.",
        next_scene_id: Some("mise19-banka"),
        target_offset_xz: [0.0, 12.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 19,
        scene_id: "mise19-mesto",
        czech_title: "Melouch — Město",
        czech_objective: "Vyzvedni výbavu u Žlutého Petea a dojeď před First National Bank",
        czech_intro_subtitle: "Paulie: Zastavíme se pro zbraně u Žlutého Petea a pak rovnou k bance. Žádné chyby!",
        czech_complete_subtitle: "Paulie: Jsme před bankou. Nasadit klobouky a jdeme pro trezor!",
        next_scene_id: Some("mise19-banka"),
        target_offset_xz: [0.0, 22.0],
        enemy_count: 0,
        has_medkit: false,
    },
    CampaignChapterDescriptor {
        chapter_number: 19,
        scene_id: "mise19-banka",
        czech_title: "Melouch — First National Bank",
        czech_objective: "Vyřaď ostrahu First National Bank, vyber trezor a uteč s lupem",
        czech_intro_subtitle: "Paulie: Všichni na zem, tohle je přepadení! Tommy, získej klíče od ředitele a otevři trezor!",
        czech_complete_subtitle: "Paulie: Povedlo se to, Tommy! Máme balík peněz — zítra se rozdělíme a začneme nový život!",
        next_scene_id: Some("MISE20-GALERY"),
        target_offset_xz: [0.0, 14.0],
        enemy_count: 5,
        has_medkit: true,
    },
    // ── Chapter 20: Smrt umění ───────────────────────────────────────────────
    script_scene(20, "MISE20-PAULI", "Smrt umění — Paulieho byt", Some("MISE20-MESTO")),
    script_scene(20, "MISE20-MESTO", "Smrt umění — Město", Some("MISE20-GALERY")),
    script_scene(20, "MISE20-GALERY", "Smrt umění — Galerie", Some("fmv konec")),
    // ── Freeride Extreme ─────────────────────────────────────────────────────
    CampaignChapterDescriptor {
        chapter_number: 99,
        scene_id: "EXTREME",
        czech_title: "Volná jízda — Extrémní",
        czech_objective: "Splň extrémní výzvu v Lost Heaven a přežij přestřelku s gangstery",
        czech_intro_subtitle: "Lucas Bertone: Vítej v Extrémní jízdě, Tommy — čekají tě šílené výzvy, kaskadérské skoky a ostrá palba!",
        czech_complete_subtitle: "Lucas Bertone: Neuvěřitelný výkon, Tommy! Speciální prototypový vůz je odemčený!",
        next_scene_id: None,
        target_offset_xz: [0.0, 26.0],
        enemy_count: 5,
        has_medkit: true,
    },
];

/// Whether the loaded mission programs own this scene's story progression.
pub fn script_owns_chapter(mission_name: &str) -> bool {
    chapter_descriptor_for_mission(mission_name)
        .is_some_and(CampaignChapterDescriptor::script_owned)
}

/// Scenes excluded from the generic host controller, including the dedicated boat scene.
pub fn is_dedicated_campaign_mission(mission_name: &str) -> bool {
    chapter_descriptor_for_mission(mission_name).is_some_and(CampaignChapterDescriptor::dedicated)
}

/// Look up a campaign scene by name, ignoring ASCII case and surrounding whitespace.
pub fn chapter_descriptor_for_mission(
    mission_name: &str,
) -> Option<&'static CampaignChapterDescriptor> {
    let trimmed = mission_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    CAMPAIGN_CHAPTERS
        .iter()
        .find(|desc| desc.scene_id.eq_ignore_ascii_case(trimmed))
}

/// Look up the catalogue link. In a VM scene only `CHANGE_MISSION` can
/// authorize a transition, even when this lookup has a single destination.
pub fn next_campaign_scene(mission_name: &str) -> Option<&'static str> {
    chapter_descriptor_for_mission(mission_name).and_then(|desc| desc.next_scene_id)
}

fn project_local_xz(origin_xz: [f32; 2], yaw_rad: f32, local_xz: [f32; 2]) -> [f32; 2] {
    let ox = finite_or_zero(origin_xz[0]);
    let oz = finite_or_zero(origin_xz[1]);
    let yaw = finite_or_zero(yaw_rad);
    let lx = finite_or_zero(local_xz[0]);
    let lz = finite_or_zero(local_xz[1]);
    let (sin_y, cos_y) = yaw.sin_cos();
    let fwd = [sin_y, cos_y];
    let right = [cos_y, -sin_y];
    [
        ox + right[0] * lx + fwd[0] * lz,
        oz + right[1] * lx + fwd[1] * lz,
    ]
}

/// Total number of Freeride Extreme (`EXTREME`) sub-mission challenges in the rotation.
pub const EXTREME_CHALLENGE_COUNT: usize = 19;
/// Banner display duration (milliseconds) for Freeride Extreme challenge announcements and unlocks.
const EXTREME_BANNER_DURATION_MS: u32 = 4000;

/// Challenge types used by the host Freeride Extreme rotation.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ExtremeChallengeKind {
    #[default]
    HarborAmbush,
    UfoChase,
    SpeedBomb,
    DemonVan,
    OakwoodSnipers,
    InvisibleMan,
    SeaMonster,
    ExplodingCeleste,
    ZeppelinDrop,
    PlanePursuit,
    TelephoneBoothRace,
    BombTruck,
    GasLeak,
    GangsterConvoy,
    DocksideRampage,
    BridgeJump,
    ArmoredHeist,
    MidnightAmbush,
    LighthouseFinale,
}

/// Static specification for one Freeride Extreme (`EXTREME`) waving-man sub-mission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtremeChallengeSpec {
    pub kind: ExtremeChallengeKind,
    pub index: usize,
    pub czech_name: &'static str,
    pub district: &'static str,
    pub czech_objective: &'static str,
    pub czech_banner: &'static str,
    pub czech_waving_man_subtitle: &'static str,
    pub czech_active_subtitle: &'static str,
    pub czech_complete_subtitle: &'static str,
    pub prototype_car: &'static str,
    pub prototype_model_id: &'static str,
    pub unlock_notice: &'static str,
    /// Waving-man radar beacon offset `[right_m, forward_m]` relative to spawn.
    pub beacon_offset_xz: [f32; 2],
    /// Combat/target zone offset `[right_m, forward_m]` relative to the waving-man beacon.
    pub target_offset_xz: [f32; 2],
    /// Number of hostile wave enemies/targets spawned for this challenge (`1..=8`).
    pub enemy_count: u8,
}

/// Ordered 19-challenge Lost Heaven Freeride Extreme (`EXTREME`) sub-mission rotation.
pub const EXTREME_CHALLENGES: [ExtremeChallengeSpec; EXTREME_CHALLENGE_COUNT] = [
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::HarborAmbush,
        index: 0,
        czech_name: "Přepadení u přístavu",
        district: "Works Quarter — Přístav",
        czech_objective:
            "Zlikviduj gangstery přepadávající skladiště u přístavu a vrať se k Lucasovi",
        czech_banner: "EXTRÉMNÍ VÝZVA 1/19: PŘEPADENÍ U PŘÍSTAVU",
        czech_waving_man_subtitle:
            "Mávající muž: Hej, Tommy! U přístavního mola chystají gangsteři přepadení — zastav je!",
        czech_active_subtitle:
            "Tommy: Přístavní banda je tady! Vyřadím je do jednoho a ukořistím prototyp!",
        czech_complete_subtitle:
            "Lucas Bertone: Parádní práce u přístavu! V garáži na tebe čeká Crazy Horse!",
        prototype_car: "Crazy Horse",
        prototype_model_id: "fordhot",
        unlock_notice: "ODEMČEN PROTOTYP: Crazy Horse!",
        beacon_offset_xz: [4.0, 14.0],
        target_offset_xz: [2.0, 18.0],
        enemy_count: 3,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::UfoChase,
        index: 1,
        czech_name: "Sledování UFO",
        district: "Central Island — Maják",
        czech_objective: "Sleduj létající talíř k majáku, zneškodni tajemnou ochranku a vrať se",
        czech_banner: "EXTRÉMNÍ VÝZVA 2/19: SLEDOVÁNÍ UFO",
        czech_waving_man_subtitle:
            "Mávající muž: Nad Lost Heaven letí UFO! Sleduj světelný paprsek až k majáku!",
        czech_active_subtitle:
            "Tommy: Nevěřím vlastním očím — nad střechami fakt letí talíř a dole číhají agenti!",
        czech_complete_subtitle:
            "Lucas Bertone: UFO zmizelo v mracích! Za odvahu máš v garáži Black Dragon 4WD!",
        prototype_car: "Black Dragon 4WD",
        prototype_model_id: "blackdragon",
        unlock_notice: "ODEMČEN PROTOTYP: Black Dragon 4WD!",
        beacon_offset_xz: [-12.0, 16.0],
        target_offset_xz: [-6.0, 20.0],
        enemy_count: 4,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::SpeedBomb,
        index: 2,
        czech_name: "Rychlostní bomba",
        district: "Downtown — Bulvár",
        czech_objective: "Projeď trasou s bombou v motoru, vyřaď blokádu a dovez vůz do cíle",
        czech_banner: "EXTRÉMNÍ VÝZVA 3/19: RYCHLOSTNÍ BOMBA",
        czech_waving_man_subtitle:
            "Mávající muž: V tom autě je bomba — jak zpomalíš, vyletíš do povětří! Šlápni na plyn!",
        czech_active_subtitle:
            "Tommy: Držím plyn na podlaze! Musím prorazit zátaras a zneškodnit bombovou četu!",
        czech_complete_subtitle:
            "Lucas Bertone: Bomba zneškodněna na poslední vteřinu! Manta Prototype je tvůj!",
        prototype_car: "Manta Prototype",
        prototype_model_id: "mantaprot",
        unlock_notice: "ODEMČEN PROTOTYP: Manta Prototype!",
        beacon_offset_xz: [14.0, 12.0],
        target_offset_xz: [8.0, 22.0],
        enemy_count: 4,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::DemonVan,
        index: 3,
        czech_name: "Démonická dodávka",
        district: "Little Italy — Nábřeží",
        czech_objective: "Zastav šílenou dodávku na nábřeží, vyřaď posádku a unikni zpět",
        czech_banner: "EXTRÉMNÍ VÝZVA 4/19: DÉMONICKÁ DODÁVKA",
        czech_waving_man_subtitle:
            "Mávající muž: Démonická dodávka řádí na nábřeží! Zastav ji, než smete celé město!",
        czech_active_subtitle:
            "Tommy: Tahle dodávka má za volantem šílence — prostřílím jí chladič i posádku!",
        czech_complete_subtitle:
            "Lucas Bertone: Démonická dodávka je vyřízená! Odemkl se ti speciál Flower Power!",
        prototype_car: "Flower Power",
        prototype_model_id: "flower",
        unlock_notice: "ODEMČEN PROTOTYP: Flower Power!",
        beacon_offset_xz: [-14.0, -10.0],
        target_offset_xz: [-6.0, 20.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::OakwoodSnipers,
        index: 4,
        czech_name: "Odstřelovači z Oakwoodu",
        district: "Oakwood",
        czech_objective:
            "Vyčisti ulice Oakwoodu od všech odstřelovačů na střechách a vrať se vítězně",
        czech_banner: "EXTRÉMNÍ VÝZVA 5/19: ODSTŘELOVAČI Z OAKWOODU",
        czech_waving_man_subtitle:
            "Mávající muž: V Oakwoodu se zabarikádovali odstřelovači! Sejmi je všechny, Tommy!",
        czech_active_subtitle:
            "Tommy: Střílejí z oken i ze střech — jdu po jednom, žádné slitování!",
        czech_complete_subtitle:
            "Lucas Bertone: Oakwood je zase bezpečný! V garáži už burácí tvůj HotRod!",
        prototype_car: "HotRod",
        prototype_model_id: "hotrodp2",
        unlock_notice: "ODEMČEN PROTOTYP: HotRod!",
        beacon_offset_xz: [10.0, -12.0],
        target_offset_xz: [4.0, 22.0],
        enemy_count: 6,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::InvisibleMan,
        index: 5,
        czech_name: "Neviditelný muž",
        district: "Central Island — Divadlo",
        czech_objective:
            "Sleduj neviditelného běžce přes Central Island, vyřaď jeho komplice a vrať se",
        czech_banner: "EXTRÉMNÍ VÝZVA 6/19: NEVIDITELNÝ MUŽ",
        czech_waving_man_subtitle:
            "Mávající muž: Právě tu proběhl neviditelný chlap v klobouku! Drž se mu v patách!",
        czech_active_subtitle:
            "Tommy: Vidím jen klobouk a stopy na chodníku — a za rohem čeká jeho ochranka!",
        czech_complete_subtitle:
            "Lucas Bertone: Neviditelný muž chycen! Odměnou je obrněný Black Metal 4WD!",
        prototype_car: "Black Metal 4WD",
        prototype_model_id: "blackmetal",
        unlock_notice: "ODEMČEN PROTOTYP: Black Metal 4WD!",
        beacon_offset_xz: [-8.0, 18.0],
        target_offset_xz: [6.0, 18.0],
        enemy_count: 4,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::SeaMonster,
        index: 6,
        czech_name: "Mořská příšera",
        district: "Works Quarter — Molo",
        czech_objective:
            "Zachraň rukojmí u přístavního mola, zneškodni únosce a vrať se do garáže",
        czech_banner: "EXTRÉMNÍ VÝZVA 7/19: MOŘSKÁ PŘÍŠERA",
        czech_waving_man_subtitle:
            "Mávající muž: U mola přivázali ženu ke sloupu — a z vody se vynořuje něco obrovského!",
        czech_active_subtitle:
            "Tommy: Musím rychle sundat ty chlapy na molu a rozvázat ji, než bude pozdě!",
        czech_complete_subtitle:
            "Lucas Bertone: Hrdinská záchrana u vody! Do garáže přibyl Bob Mylan 4WD!",
        prototype_car: "Bob Mylan 4WD",
        prototype_model_id: "bobmylan",
        unlock_notice: "ODEMČEN PROTOTYP: Bob Mylan 4WD!",
        beacon_offset_xz: [15.0, 8.0],
        target_offset_xz: [-5.0, 21.0],
        enemy_count: 4,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::ExplodingCeleste,
        index: 7,
        czech_name: "Vybuchující Celeste",
        district: "New Ark — Nemocnice",
        czech_objective:
            "Prokličkuj kolem zaminovaných aut v New Arku, zneškodni sabotéry a vrať se",
        czech_banner: "EXTRÉMNÍ VÝZVA 8/19: VYBUCHUJÍCÍ CELESTE",
        czech_waving_man_subtitle:
            "Mávající muž: Ulice kolem nemocnice jsou plné výbušnin! Proklouzni a zastav sabotéry!",
        czech_active_subtitle:
            "Tommy: Všude samé rány a dým — vyřídím pyrotechniky dřív, než srovnají čtvrť se zemí!",
        czech_complete_subtitle:
            "Lucas Bertone: Sabotáži je konec! V garáži na tebe čeká dravý Bolt Thrower!",
        prototype_car: "Bolt Thrower",
        prototype_model_id: "boltthrower",
        unlock_notice: "ODEMČEN PROTOTYP: Bolt Thrower!",
        beacon_offset_xz: [-15.0, 6.0],
        target_offset_xz: [9.0, 19.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::ZeppelinDrop,
        index: 8,
        czech_name: "Vzducholoď nad městem",
        district: "Downtown — Mrakodrapy",
        czech_objective:
            "Dostaň se pod vzducholoď v Downtownu, zlikviduj výsadek a vrať se vítězně",
        czech_banner: "EXTRÉMNÍ VÝZVA 9/19: VZDUCHOLOĎ NAD MĚSTEM",
        czech_waving_man_subtitle:
            "Mávající muž: Nad Downtownem krouží vzducholoď a shazuje sudy i ozbrojence!",
        czech_active_subtitle:
            "Tommy: Z nebe prší oheň — musím vyčistit náměstí a zajistit závodní kořist!",
        czech_complete_subtitle:
            "Lucas Bertone: Skvělý kousek! Závodní klenot Caesar 8C Mostro je připravený!",
        prototype_car: "Caesar 8C Mostro",
        prototype_model_id: "caesar8c",
        unlock_notice: "ODEMČEN PROTOTYP: Caesar 8C Mostro!",
        beacon_offset_xz: [6.0, -16.0],
        target_offset_xz: [-4.0, 23.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::PlanePursuit,
        index: 9,
        czech_name: "Pronásledování letadla",
        district: "Central Island — Most",
        czech_objective:
            "Pronásleduj nízko letící dvouplošník přes město, vyřaď pozemní hlídku a vrať se",
        czech_banner: "EXTRÉMNÍ VÝZVA 10/19: PRONÁSLEDOVÁNÍ LETADLA",
        czech_waving_man_subtitle:
            "Mávající muž: Nad mostem letí pašerácké letadlo! Dožeň jeho pozemní doprovod!",
        czech_active_subtitle:
            "Tommy: Ten dvouplošník letí přímo nad střechami — postarám se o jeho hlídku na zemi!",
        czech_complete_subtitle:
            "Lucas Bertone: Pašeráci jsou vyřízení! Odemkl se ti pekelný speciál Demoniac!",
        prototype_car: "Demoniac",
        prototype_model_id: "demoniac",
        unlock_notice: "ODEMČEN PROTOTYP: Demoniac!",
        beacon_offset_xz: [-11.0, -14.0],
        target_offset_xz: [7.0, 20.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::TelephoneBoothRace,
        index: 10,
        czech_name: "Závod telefonních budek",
        district: "Chinatown — Křižovatka",
        czech_objective:
            "Zvedni vyzvánějící budky v Chinatownu, přemůžeš léčku triád a vrať se zpět",
        czech_banner: "EXTRÉMNÍ VÝZVA 11/19: ZÁVOD TELEFONNÍCH BUDEK",
        czech_waving_man_subtitle:
            "Mávající muž: V Chinatownu zvoní telefonní budky jedna za druhou — běž to zvednout!",
        czech_active_subtitle:
            "Tommy: Celý ten telefonát byla past — musím se prostřílet z křižovatky ven!",
        czech_complete_subtitle:
            "Lucas Bertone: Stihl jsi všechny budky včas! V garáži parkuje Disorder 4WD!",
        prototype_car: "Disorder 4WD",
        prototype_model_id: "disorder",
        unlock_notice: "ODEMČEN PROTOTYP: Disorder 4WD!",
        beacon_offset_xz: [12.0, 15.0],
        target_offset_xz: [-7.0, 18.0],
        enemy_count: 4,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::BombTruck,
        index: 11,
        czech_name: "Nákladní auto s bombou",
        district: "Hoboken — Skladiště",
        czech_objective:
            "Vyčisti cestu pro nákladní vůz s výbušninou v Hobokenu a vrať se do bezpečí",
        czech_banner: "EXTRÉMNÍ VÝZVA 12/19: NÁKLADNÍ AUTO S BOMBOU",
        czech_waving_man_subtitle:
            "Mávající muž: V Hobokenu stojí náklaďák plný TNT — odstraň gangy blokující výjezd!",
        czech_active_subtitle:
            "Tommy: Jeden špatný náraz a půl Hobokenu zmizí — nejdřív musím vyčistit dvůr!",
        czech_complete_subtitle:
            "Lucas Bertone: Náklad v bezpečí! Za nervy ze železa dostáváš Flame Spear 4WD!",
        prototype_car: "Flame Spear 4WD",
        prototype_model_id: "flamespear",
        unlock_notice: "ODEMČEN PROTOTYP: Flame Spear 4WD!",
        beacon_offset_xz: [-16.0, 12.0],
        target_offset_xz: [5.0, 21.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::GasLeak,
        index: 12,
        czech_name: "Únik plynu",
        district: "Works Quarter — Továrna",
        czech_objective:
            "Zastav žháře u továrny s unikajícím plynem ve Works Quarter a vrať se",
        czech_banner: "EXTRÉMNÍ VÝZVA 13/19: ÚNIK PLYNU",
        czech_waving_man_subtitle:
            "Mávající muž: Z potrubí uniká plyn a žháři chystají zapálit celou továrnu!",
        czech_active_subtitle:
            "Tommy: Cítím plyn až sem — musím vyřídit ty žháře dřív, než škrtnou sirkou!",
        czech_complete_subtitle:
            "Lucas Bertone: Továrna zachráněna! Plamenný speciál Flamer už čeká v garáži!",
        prototype_car: "Flamer",
        prototype_model_id: "flamer00",
        unlock_notice: "ODEMČEN PROTOTYP: Flamer!",
        beacon_offset_xz: [16.0, -6.0],
        target_offset_xz: [-8.0, 19.0],
        enemy_count: 4,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::GangsterConvoy,
        index: 13,
        czech_name: "Gangsterský konvoj",
        district: "Oak Hill — Serpentiny",
        czech_objective:
            "Přepadni ozbrojený konvoj v serpentinách Oak Hillu a dovez kořist zpět",
        czech_banner: "EXTRÉMNÍ VÝZVA 14/19: GANGSTERSKÝ KONVOJ",
        czech_waving_man_subtitle:
            "Mávající muž: Do Oak Hillu míří těžce ozbrojený konvoj — přetrhni jim cestu!",
        czech_active_subtitle:
            "Tommy: Tři auta plná ozbrojenců na úzké silnici — perfektní místo na přepad!",
        czech_complete_subtitle:
            "Lucas Bertone: Konvoj je rozprášený! Odměnou je terénní Hillbilly 5.1 FWD!",
        prototype_car: "Hillbilly 5.1 FWD",
        prototype_model_id: "hillbilly",
        unlock_notice: "ODEMČEN PROTOTYP: Hillbilly 5.1 FWD!",
        beacon_offset_xz: [-9.0, -16.0],
        target_offset_xz: [4.0, 22.0],
        enemy_count: 6,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::DocksideRampage,
        index: 14,
        czech_name: "Závod v docích",
        district: "Works Quarter — Doky",
        czech_objective:
            "Probojuj se přes překladiště v docích, vyřaď stráže a vrať se k Lucasovi",
        czech_banner: "EXTRÉMNÍ VÝZVA 15/19: ZÁVOD V DOCÍCH",
        czech_waving_man_subtitle:
            "Mávající muž: V docích drží pašeráci tajný prototyp pod zámkem — vyrvi jim ho!",
        czech_active_subtitle:
            "Tommy: Mezi bednami je plno hlídek — pročistím doky a vyzvednu klíčky!",
        czech_complete_subtitle:
            "Lucas Bertone: Doky jsou tvoje! V garáži na tebe svítí Luciferion FWD!",
        prototype_car: "Luciferion FWD",
        prototype_model_id: "luciferion",
        unlock_notice: "ODEMČEN PROTOTYP: Luciferion FWD!",
        beacon_offset_xz: [8.0, 17.0],
        target_offset_xz: [-3.0, 21.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::BridgeJump,
        index: 15,
        czech_name: "Skok přes most",
        district: "Central Island — Giulianův most",
        czech_objective:
            "Proraz zátaras u Giulianova mostu, vyřaď hlídky a vrať se do garáže",
        czech_banner: "EXTRÉMNÍ VÝZVA 16/19: SKOK PŘES MOST",
        czech_waving_man_subtitle:
            "Mávající muž: Na zvedacím mostě čeká rampa i ozbrojená blokáda — skoč přes ně!",
        czech_active_subtitle:
            "Tommy: Plný plyn na rampu a pak rychlá přestřelka na druhém břehu!",
        czech_complete_subtitle:
            "Lucas Bertone: Neuvěřitelný skok! V garáži máš nejrychlejší taxík Manta Taxi FWD!",
        prototype_car: "Manta Taxi FWD",
        prototype_model_id: "mantataxi",
        unlock_notice: "ODEMČEN PROTOTYP: Manta Taxi FWD!",
        beacon_offset_xz: [-13.0, 14.0],
        target_offset_xz: [6.0, 20.0],
        enemy_count: 5,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::ArmoredHeist,
        index: 16,
        czech_name: "Přepadení obrněného vozu",
        district: "Downtown — Banka",
        czech_objective:
            "Zastav obrněný transport před bankou v Downtownu, vyřaď eskortu a unikni",
        czech_banner: "EXTRÉMNÍ VÝZVA 17/19: PŘEPADENÍ OBRNĚNÉHO VOZU",
        czech_waving_man_subtitle:
            "Mávající muž: Před bankou stojí obrněný transport — odstav eskortu a seber prototyp!",
        czech_active_subtitle:
            "Tommy: Těžká eskorta kolem trezorového vozu — granáty a Tommy gun to vyřeší!",
        czech_complete_subtitle:
            "Lucas Bertone: Čistá práce před bankou! V garáži už stojí elegantní Masseur!",
        prototype_car: "Masseur",
        prototype_model_id: "masseur",
        unlock_notice: "ODEMČEN PROTOTYP: Masseur!",
        beacon_offset_xz: [13.0, -10.0],
        target_offset_xz: [-6.0, 22.0],
        enemy_count: 6,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::MidnightAmbush,
        index: 17,
        czech_name: "Půlnoční léčka",
        district: "New Ark — Parkoviště",
        czech_objective:
            "Přežij noční přepadení na parkovišti v New Arku, vyřaď útočníky a vrať se",
        czech_banner: "EXTRÉMNÍ VÝZVA 18/19: PŮLNOČNÍ LÉČKA",
        czech_waving_man_subtitle:
            "Mávající muž: Na patrovém parkovišti v New Arku číhá elitní komando — ukaž jim!",
        czech_active_subtitle:
            "Tommy: Obklíčili parkoviště ze všech stran — prostřílím si cestu zpět na ulici!",
        czech_complete_subtitle:
            "Lucas Bertone: Ani škrábnutí! Odemkl se ti speciální taxík Masseur Taxi!",
        prototype_car: "Masseur Taxi",
        prototype_model_id: "masseurtaxi",
        unlock_notice: "ODEMČEN PROTOTYP: Masseur Taxi!",
        beacon_offset_xz: [-7.0, 15.0],
        target_offset_xz: [8.0, 19.0],
        enemy_count: 6,
    },
    ExtremeChallengeSpec {
        kind: ExtremeChallengeKind::LighthouseFinale,
        index: 18,
        czech_name: "Finále u majáku",
        district: "Oak Hill — Maják",
        czech_objective:
            "Poraz závěrečnou elitní gardu u majáku nad Lost Heaven a získej poslední prototyp",
        czech_banner: "EXTRÉMNÍ VÝZVA 19/19: FINÁLE U MAJÁKU",
        czech_waving_man_subtitle:
            "Mávající muž: Poslední extrémní zkouška, Tommy! U majáku čeká celá elitní garda!",
        czech_active_subtitle:
            "Tommy: Devatenáctá a poslední výzva — smetu je ze skály a odjedu jako král města!",
        czech_complete_subtitle:
            "Lucas Bertone: Všech devatenáct extrémních výzev splněno! Poslední skvost Mutagen FWD je tvůj!",
        prototype_car: "Mutagen FWD",
        prototype_model_id: "mutagen",
        unlock_notice: "ODEMČEN PROTOTYP: Mutagen FWD!",
        beacon_offset_xz: [5.0, -15.0],
        target_offset_xz: [0.0, 24.0],
        enemy_count: 6,
    },
];

/// Zero-allocation runtime state for the 19-challenge Freeride Extreme (`EXTREME`) rotation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExtremeRotationState {
    pub active: bool,
    pub current_index: usize,
    pub completed_mask: u32,
    pub unlocked_count: u8,
    pub start_yaw: f32,
    pub waving_man_beacon_xz: [f32; 2],
    pub challenge_accepted: bool,
    pub banner_timer_ms: u32,
    pub active_banner: Option<&'static str>,
    pub last_unlocked_car: Option<&'static str>,
}

impl ExtremeRotationState {
    /// Active challenge specification, when Extreme rotation is active.
    pub fn current_spec(&self) -> Option<&'static ExtremeChallengeSpec> {
        self.active
            .then(|| EXTREME_CHALLENGES.get(self.current_index.min(EXTREME_CHALLENGE_COUNT - 1)))
            .flatten()
    }

    /// Active challenge kind, when Extreme rotation is active.
    pub fn current_kind(&self) -> Option<ExtremeChallengeKind> {
        self.current_spec().map(|s| s.kind)
    }

    /// Number of completed Extreme sub-missions (`0..=19`).
    pub fn completed_count(&self) -> usize {
        (self.completed_mask & 0x7_ffff).count_ones() as usize
    }

    /// Whether challenge `index` (`0..19`) has been completed.
    pub fn is_completed(&self, index: usize) -> bool {
        index < EXTREME_CHALLENGE_COUNT && (self.completed_mask & (1u32 << index)) != 0
    }

    /// Whether all 19 Freeride Extreme challenges have been completed.
    pub fn all_completed(&self) -> bool {
        self.completed_count() >= EXTREME_CHALLENGE_COUNT
    }

    /// Prototype bonus cars unlocked so far in order.
    pub fn unlocked_cars(&self) -> Vec<&'static str> {
        EXTREME_CHALLENGES
            .iter()
            .enumerate()
            .filter(|(idx, _)| self.is_completed(*idx))
            .map(|(_, spec)| spec.prototype_car)
            .collect()
    }

    /// World-space `[x, z]` coordinates of the active waving-man radar beacon while awaiting acceptance.
    pub fn waving_man_beacon_xz(&self) -> Option<[f32; 2]> {
        (self.active && !self.challenge_accepted && !self.all_completed())
            .then_some(self.waving_man_beacon_xz)
    }

    /// Currently active Czech Extreme challenge or prototype unlock banner, if timer > 0.
    pub fn active_banner(&self) -> Option<&'static str> {
        (self.active && self.banner_timer_ms > 0)
            .then_some(self.active_banner)
            .flatten()
    }
}

/// Active phase of a host-controlled chapter ([`CampaignChapterState`]).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ChapterPhase {
    #[default]
    ActiveObjective,
    EliminateHostiles,
    ReachExit,
    Complete,
}

/// Hostile enemy tracked inside a [`CampaignChapterState`] chapter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChapterEnemy {
    pub anchor_xz: [f32; 2],
    pub pos_xz: [f32; 2],
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
    pub patrol_phase: f32,
}

/// Host fallback for campaign scenes, Tutorial and Freeride Extreme.
/// Script-owned chapters and the dedicated boat controller leave this inactive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CampaignChapterState {
    pub active: bool,
    pub descriptor: Option<&'static CampaignChapterDescriptor>,
    pub phase: ChapterPhase,
    pub spawn_xz: [f32; 2],
    pub target_xz: [f32; 2],
    pub exit_xz: [f32; 2],
    pub enemies: [ChapterEnemy; CAMPAIGN_MAX_ENEMIES],
    pub enemy_count: usize,
    pub medkit_xz: Option<[f32; 2]>,
    pub medkit_used: bool,
    pub distance_to_target_m: f32,
    pub elapsed_ms: u32,
    pub toast: Option<(&'static str, u32)>,
    pub extreme: ExtremeRotationState,
}

fn populate_chapter_enemies(
    origin_xz: [f32; 2],
    yaw: f32,
    target_offset_xz: [f32; 2],
    requested_count: u8,
) -> ([ChapterEnemy; CAMPAIGN_MAX_ENEMIES], usize) {
    let enemy_count = (requested_count as usize).min(CAMPAIGN_MAX_ENEMIES);
    let mut enemies = [ChapterEnemy::default(); CAMPAIGN_MAX_ENEMIES];
    for (i, slot) in enemies.iter_mut().take(enemy_count).enumerate() {
        let spread = if enemy_count <= 1 {
            0.0
        } else {
            let frac = (i as f32) / ((enemy_count - 1) as f32);
            (frac - 0.5) * 2.2
        };
        let radius = 2.5 + ((i % 2) as f32) * 1.5;
        let (s, c) = spread.sin_cos();
        let local_offset = [
            target_offset_xz[0] + s * radius,
            target_offset_xz[1] + c * radius,
        ];
        let anchor_xz = project_local_xz(origin_xz, yaw, local_offset);
        *slot = ChapterEnemy {
            anchor_xz,
            pos_xz: anchor_xz,
            hp: CHAPTER_ENEMY_BASE_HP,
            max_hp: CHAPTER_ENEMY_BASE_HP,
            alive: true,
            patrol_phase: (i as f32) * 1.3,
        };
    }
    (enemies, enemy_count)
}

impl CampaignChapterState {
    /// Initialize only scenes that still use the host fallback.
    pub fn for_mission(mission_name: &str, start_pos: [f32; 3], start_yaw: f32) -> Self {
        let Some(desc) = chapter_descriptor_for_mission(mission_name) else {
            return Self::default();
        };
        if desc.dedicated() {
            return Self::default();
        }

        let spawn_xz = [finite_or_zero(start_pos[0]), finite_or_zero(start_pos[2])];
        let yaw = finite_or_zero(start_yaw);
        // The host uses the initial player position as its extraction point.
        let exit_xz = spawn_xz;

        if desc.scene_id.eq_ignore_ascii_case("EXTREME") {
            let spec = &EXTREME_CHALLENGES[0];
            let beacon_xz = project_local_xz(spawn_xz, yaw, spec.beacon_offset_xz);
            let (enemies, enemy_count) =
                populate_chapter_enemies(beacon_xz, yaw, spec.target_offset_xz, spec.enemy_count);
            let medkit_xz = Some(project_local_xz(
                spawn_xz,
                yaw,
                [
                    spec.beacon_offset_xz[0] * 0.5 + 2.5,
                    spec.beacon_offset_xz[1] * 0.5,
                ],
            ));
            let distance_to_target_m = dist_xz(spawn_xz, beacon_xz);
            return Self {
                active: true,
                descriptor: Some(desc),
                phase: ChapterPhase::ActiveObjective,
                spawn_xz,
                target_xz: beacon_xz,
                exit_xz,
                enemies,
                enemy_count,
                medkit_xz,
                medkit_used: false,
                distance_to_target_m,
                elapsed_ms: 0,
                toast: Some((spec.czech_banner, CHAPTER_TOAST_DURATION_MS)),
                extreme: ExtremeRotationState {
                    active: true,
                    current_index: 0,
                    completed_mask: 0,
                    unlocked_count: 0,
                    start_yaw: yaw,
                    waving_man_beacon_xz: beacon_xz,
                    challenge_accepted: false,
                    banner_timer_ms: EXTREME_BANNER_DURATION_MS,
                    active_banner: Some(spec.czech_banner),
                    last_unlocked_car: None,
                },
            };
        }

        let target_xz = project_local_xz(spawn_xz, yaw, desc.target_offset_xz);
        let medkit_xz = desc.has_medkit.then(|| {
            let local_medkit = [
                desc.target_offset_xz[0] * 0.45 + 2.5,
                desc.target_offset_xz[1] * 0.45,
            ];
            project_local_xz(spawn_xz, yaw, local_medkit)
        });

        let (enemies, enemy_count) =
            populate_chapter_enemies(spawn_xz, yaw, desc.target_offset_xz, desc.enemy_count);

        let distance_to_target_m = dist_xz(spawn_xz, target_xz);

        Self {
            active: true,
            descriptor: Some(desc),
            phase: ChapterPhase::ActiveObjective,
            spawn_xz,
            target_xz,
            exit_xz,
            enemies,
            enemy_count,
            medkit_xz,
            medkit_used: false,
            distance_to_target_m,
            elapsed_ms: 0,
            toast: None,
            extreme: ExtremeRotationState::default(),
        }
    }

    fn setup_extreme_challenge(&mut self, index: usize, player_xz: [f32; 2]) {
        let clamped = index.min(EXTREME_CHALLENGE_COUNT - 1);
        let spec = &EXTREME_CHALLENGES[clamped];
        let yaw = self.extreme.start_yaw;
        let beacon_xz = project_local_xz(self.spawn_xz, yaw, spec.beacon_offset_xz);
        let (enemies, enemy_count) =
            populate_chapter_enemies(beacon_xz, yaw, spec.target_offset_xz, spec.enemy_count);
        self.extreme.current_index = clamped;
        self.extreme.waving_man_beacon_xz = beacon_xz;
        self.extreme.challenge_accepted = false;
        self.phase = ChapterPhase::ActiveObjective;
        self.target_xz = beacon_xz;
        self.enemies = enemies;
        self.enemy_count = enemy_count;
        self.medkit_used = false;
        self.medkit_xz = Some(project_local_xz(
            self.spawn_xz,
            yaw,
            [
                spec.beacon_offset_xz[0] * 0.5 + 2.5,
                spec.beacon_offset_xz[1] * 0.5,
            ],
        ));
        self.distance_to_target_m = dist_xz(player_xz, beacon_xz);
    }

    /// Advance the host fallback by `dt_ms`.
    ///
    /// Performs zero heap allocations.
    pub fn tick(&mut self, dt_ms: u32, player_pos: [f32; 3]) {
        if !self.active {
            return;
        }

        if let Some((_, remaining)) = &mut self.toast {
            *remaining = remaining.saturating_sub(dt_ms);
            if *remaining == 0 {
                self.toast = None;
            }
        }
        if self.extreme.active {
            self.extreme.banner_timer_ms = self.extreme.banner_timer_ms.saturating_sub(dt_ms);
        }

        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);

        // Subtle bounded patrol for alive enemies (pure stack math, zero allocations).
        let t_sec = (self.elapsed_ms as f32) * 0.001;
        for enemy in self.enemies.iter_mut().take(self.enemy_count) {
            if !enemy.alive {
                continue;
            }
            let sway = (t_sec * 0.75 + enemy.patrol_phase).sin() * 0.75;
            let cross_sway = (t_sec * 0.5 + enemy.patrol_phase).cos() * 0.4;
            enemy.pos_xz = [enemy.anchor_xz[0] + sway, enemy.anchor_xz[1] + cross_sway];
        }

        if self.phase == ChapterPhase::Complete {
            self.distance_to_target_m = 0.0;
            return;
        }

        if !player_pos[0].is_finite() || !player_pos[2].is_finite() {
            return;
        }
        let player_xz = [player_pos[0], player_pos[2]];

        match self.phase {
            ChapterPhase::ActiveObjective => {
                if self.extreme.active && !self.extreme.challenge_accepted {
                    self.distance_to_target_m =
                        dist_xz(player_xz, self.extreme.waving_man_beacon_xz);
                    if self.distance_to_target_m <= CHAPTER_OBJECTIVE_RADIUS_M {
                        let spec = &EXTREME_CHALLENGES
                            [self.extreme.current_index.min(EXTREME_CHALLENGE_COUNT - 1)];
                        self.extreme.challenge_accepted = true;
                        self.extreme.active_banner = Some(spec.czech_banner);
                        self.extreme.banner_timer_ms = EXTREME_BANNER_DURATION_MS;
                        self.target_xz = project_local_xz(
                            self.extreme.waving_man_beacon_xz,
                            self.extreme.start_yaw,
                            spec.target_offset_xz,
                        );
                        self.distance_to_target_m = dist_xz(player_xz, self.target_xz);
                        self.toast = Some((
                            "Mávající muž: Výzva přijata! Do akce!",
                            CHAPTER_TOAST_DURATION_MS,
                        ));
                    }
                    return;
                }
                self.distance_to_target_m = dist_xz(player_xz, self.target_xz);
                if self.distance_to_target_m <= CHAPTER_OBJECTIVE_RADIUS_M {
                    if self.alive_enemy_count() > 0 {
                        self.phase = ChapterPhase::EliminateHostiles;
                        self.toast = Some((
                            "Nepřátelé na dohled! Zneškodni všechny útočníky!",
                            CHAPTER_TOAST_DURATION_MS,
                        ));
                        self.distance_to_target_m = self.nearest_alive_enemy_dist(player_xz);
                    } else {
                        self.phase = ChapterPhase::ReachExit;
                        self.distance_to_target_m = dist_xz(player_xz, self.exit_xz);
                        self.toast = Some((
                            "Cíl splněn! Přesuň se k bodu úniku!",
                            CHAPTER_TOAST_DURATION_MS,
                        ));
                    }
                }
            }
            ChapterPhase::EliminateHostiles => {
                if self.alive_enemy_count() == 0 {
                    self.phase = ChapterPhase::ReachExit;
                    self.distance_to_target_m = dist_xz(player_xz, self.exit_xz);
                    self.toast = Some((
                        "Všichni nepřátelé vyřazeni! Přesuň se k bodu úniku!",
                        CHAPTER_TOAST_DURATION_MS,
                    ));
                } else {
                    self.distance_to_target_m = self.nearest_alive_enemy_dist(player_xz);
                }
            }
            ChapterPhase::ReachExit => {
                self.distance_to_target_m = dist_xz(player_xz, self.exit_xz);
                if self.distance_to_target_m <= CHAPTER_EXIT_RADIUS_M {
                    if self.extreme.active {
                        let idx = self.extreme.current_index.min(EXTREME_CHALLENGE_COUNT - 1);
                        let spec = &EXTREME_CHALLENGES[idx];
                        let bit = 1u32 << idx;
                        if (self.extreme.completed_mask & bit) == 0 {
                            self.extreme.completed_mask |= bit;
                            self.extreme.unlocked_count = self.extreme.completed_count() as u8;
                        }
                        self.extreme.last_unlocked_car = Some(spec.prototype_car);
                        self.extreme.active_banner = Some(spec.unlock_notice);
                        self.extreme.banner_timer_ms = EXTREME_BANNER_DURATION_MS;
                        self.toast = Some((spec.unlock_notice, 3500));

                        if idx + 1 < EXTREME_CHALLENGE_COUNT {
                            self.setup_extreme_challenge(idx + 1, player_xz);
                        } else {
                            self.phase = ChapterPhase::Complete;
                            self.distance_to_target_m = 0.0;
                            self.extreme.active_banner = Some("VŠECH 19 EXTRÉMNÍCH VÝZEV SPLNĚNO!");
                            self.extreme.banner_timer_ms = EXTREME_BANNER_DURATION_MS;
                        }
                    } else {
                        self.phase = ChapterPhase::Complete;
                        self.distance_to_target_m = 0.0;
                        self.toast = Some(("Kapitola dokončena! Postup do další mise.", 3500));
                    }
                }
            }
            ChapterPhase::Complete => {}
        }
    }

    fn nearest_alive_enemy_dist(&self, from_xz: [f32; 2]) -> f32 {
        let mut best = f32::INFINITY;
        for enemy in self.enemies.iter().take(self.enemy_count) {
            if !enemy.alive {
                continue;
            }
            let d = dist_xz(from_xz, enemy.pos_xz);
            if d < best {
                best = d;
            }
        }
        if best.is_finite() {
            best
        } else {
            0.0
        }
    }

    /// Find the nearest alive hostile within `range_m` and within `max_cone_rad`
    /// of `aim_yaw` (allowing close-quarters targets within `2.5m` regardless of
    /// aim cone or occlusion) that passes `line_of_sight(enemy_pos_xz, dist_m)`.
    ///
    /// Returns `Some((enemy_index, enemy_pos_xz, distance_m))`.
    pub fn find_aimed_enemy<F>(
        &self,
        attacker_pos: [f32; 3],
        aim_yaw: f32,
        max_cone_rad: f32,
        range_m: f32,
        mut line_of_sight: F,
    ) -> Option<(usize, [f32; 2], f32)>
    where
        F: FnMut([f32; 2], f32) -> bool,
    {
        const CLOSE_QUARTERS_M: f32 = 2.5;
        if !self.active || self.phase == ChapterPhase::Complete {
            return None;
        }
        if !attacker_pos[0].is_finite()
            || !attacker_pos[2].is_finite()
            || !aim_yaw.is_finite()
            || !max_cone_rad.is_finite()
            || !range_m.is_finite()
            || range_m <= 0.0
        {
            return None;
        }

        let attacker_xz = [attacker_pos[0], attacker_pos[2]];
        let (sin_y, cos_y) = aim_yaw.sin_cos();
        let cos_limit = max_cone_rad.clamp(0.0, std::f32::consts::PI).cos();

        let mut best: Option<(usize, [f32; 2], f32)> = None;
        for (idx, enemy) in self.enemies.iter().take(self.enemy_count).enumerate() {
            if !enemy.alive {
                continue;
            }
            let dx = enemy.pos_xz[0] - attacker_xz[0];
            let dz = enemy.pos_xz[1] - attacker_xz[1];
            let d = dx.hypot(dz);
            if !d.is_finite() || d > range_m {
                continue;
            }
            if d > CLOSE_QUARTERS_M {
                let dot = (dx * sin_y + dz * cos_y) / d.max(1e-5);
                if !dot.is_finite() || dot < cos_limit {
                    continue;
                }
                if !line_of_sight(enemy.pos_xz, d) {
                    continue;
                }
            }
            if best.is_none_or(|(_, _, best_d)| d < best_d) {
                best = Some((idx, enemy.pos_xz, d));
            }
        }
        best
    }

    /// Apply `damage` to a specific alive hostile `enemy_idx` (chosen after
    /// aim-cone and static wall-occlusion checks), advancing
    /// `EliminateHostiles -> ReachExit` if the final hostile falls.
    /// Returns `1` if the enemy was defeated, `0` otherwise.
    pub fn apply_player_attack_to_enemy(
        &mut self,
        enemy_idx: usize,
        attacker_pos: [f32; 3],
        damage: f32,
    ) -> usize {
        if !self.active
            || self.phase == ChapterPhase::Complete
            || enemy_idx >= self.enemy_count
            || !damage.is_finite()
            || damage <= 0.0
        {
            return 0;
        }
        let enemy = &mut self.enemies[enemy_idx];
        if !enemy.alive {
            return 0;
        }
        enemy.hp = (enemy.hp - damage).max(0.0);
        if enemy.hp <= 0.0 {
            enemy.alive = false;
            if self.phase == ChapterPhase::EliminateHostiles && self.alive_enemy_count() == 0 {
                let attacker_xz = [
                    finite_or_zero(attacker_pos[0]),
                    finite_or_zero(attacker_pos[2]),
                ];
                self.phase = ChapterPhase::ReachExit;
                self.distance_to_target_m = dist_xz(attacker_xz, self.exit_xz);
                self.toast = Some((
                    "Všichni nepřátelé vyřazeni! Přesuň se k bodu úniku!",
                    CHAPTER_TOAST_DURATION_MS,
                ));
            } else {
                self.toast = Some(("Nepřítel vyřazen!", 2200));
            }
            1
        } else {
            0
        }
    }

    /// Apply a player gunfire or melee attack from `attacker_pos` with `range_m` and `damage`.
    ///
    /// Hits the nearest alive hostile within `range_m` and returns the number of hostiles
    /// eliminated (`0` or `1`). Advances `EliminateHostiles -> ReachExit` if the final hostile
    /// falls.
    pub fn apply_player_attack(
        &mut self,
        attacker_pos: [f32; 3],
        range_m: f32,
        damage: f32,
    ) -> usize {
        if !self.active || self.phase == ChapterPhase::Complete {
            return 0;
        }
        if !attacker_pos[0].is_finite()
            || !attacker_pos[2].is_finite()
            || !range_m.is_finite()
            || !damage.is_finite()
            || range_m <= 0.0
            || damage <= 0.0
        {
            return 0;
        }

        let attacker_xz = [attacker_pos[0], attacker_pos[2]];
        let mut target_idx: Option<(usize, f32)> = None;
        for (idx, enemy) in self.enemies.iter().take(self.enemy_count).enumerate() {
            if !enemy.alive {
                continue;
            }
            let d = dist_xz(attacker_xz, enemy.pos_xz);
            if d <= range_m && target_idx.is_none_or(|(_, best_d)| d < best_d) {
                target_idx = Some((idx, d));
            }
        }

        let Some((idx, _)) = target_idx else {
            return 0;
        };

        self.apply_player_attack_to_enemy(idx, attacker_pos, damage)
    }

    /// Apply area-of-effect explosion or Molotov fire damage at `pos` with `radius` and `power`.
    ///
    /// Damages all alive hostiles within `radius` (with smooth distance falloff from 100% at the
    /// epicenter to 50% at the edge) and returns the number of hostiles eliminated.
    pub fn apply_explosion_damage(&mut self, pos: [f32; 3], radius: f32, power: f32) -> usize {
        if !self.active || self.phase == ChapterPhase::Complete {
            return 0;
        }
        if !pos[0].is_finite()
            || !pos[2].is_finite()
            || !radius.is_finite()
            || !power.is_finite()
            || radius <= 0.0
            || power <= 0.0
        {
            return 0;
        }

        let blast_xz = [pos[0], pos[2]];
        let mut kills = 0usize;

        for enemy in self.enemies.iter_mut().take(self.enemy_count) {
            if !enemy.alive {
                continue;
            }
            let d = dist_xz(blast_xz, enemy.pos_xz);
            if d <= radius {
                let falloff = (1.0 - (d / radius) * 0.5).clamp(0.5, 1.0);
                enemy.hp = (enemy.hp - power * falloff).max(0.0);
                if enemy.hp <= 0.0 {
                    enemy.alive = false;
                    kills += 1;
                }
            }
        }

        if kills > 0 {
            if self.phase == ChapterPhase::EliminateHostiles && self.alive_enemy_count() == 0 {
                self.phase = ChapterPhase::ReachExit;
                self.distance_to_target_m = dist_xz(blast_xz, self.exit_xz);
                self.toast = Some((
                    "Všichni nepřátelé vyřazeni! Přesuň se k bodu úniku!",
                    CHAPTER_TOAST_DURATION_MS,
                ));
            } else {
                self.toast = Some(("Exploze vyřadila nepřátele!", 2500));
            }
        }

        kills
    }

    /// Attempt to use the chapter's wall Medkit station from `player_pos`.
    ///
    /// Returns `true` once when the player is within [`CHAPTER_MEDKIT_RADIUS_M`] of an unused
    /// Medkit station, marking it consumed so each station heals only once.
    pub fn try_use_medkit(&mut self, player_pos: [f32; 3]) -> bool {
        if !self.active || self.medkit_used {
            return false;
        }
        let Some(medkit_xz) = self.medkit_xz else {
            return false;
        };
        if !player_pos[0].is_finite() || !player_pos[2].is_finite() {
            return false;
        }
        let player_xz = [player_pos[0], player_pos[2]];
        if dist_xz(player_xz, medkit_xz) <= CHAPTER_MEDKIT_RADIUS_M {
            self.medkit_used = true;
            self.toast = Some(("Lékárnička použita (+50 HP)!", 2500));
            true
        } else {
            false
        }
    }

    /// Number of currently alive hostile NPCs in this chapter.
    pub fn alive_enemy_count(&self) -> usize {
        self.enemies
            .iter()
            .take(self.enemy_count)
            .filter(|e| e.alive)
            .count()
    }

    /// Slice of all configured hostiles (`0..=CAMPAIGN_MAX_ENEMIES`) in this chapter.
    pub fn enemies_slice(&self) -> &[ChapterEnemy] {
        &self.enemies[..self.enemy_count.min(CAMPAIGN_MAX_ENEMIES)]
    }

    /// World-space `[x, z]` radar blips for all alive hostiles in this chapter.
    pub fn enemy_blips(&self) -> Vec<[f32; 2]> {
        if !self.active || self.phase == ChapterPhase::Complete {
            return Vec::new();
        }
        self.enemies_slice()
            .iter()
            .filter(|e| e.alive)
            .map(|e| e.pos_xz)
            .collect()
    }

    /// World-space `[x, z]` radar blip for the chapter's unused Medkit station, if present.
    pub fn medkit_blip(&self) -> Option<[f32; 2]> {
        if !self.active || self.medkit_used || self.phase == ChapterPhase::Complete {
            return None;
        }
        self.medkit_xz
    }

    /// World-space `[x, z]` radar blip for the active objective or extraction waypoint.
    pub fn target_blip(&self) -> Option<[f32; 2]> {
        if !self.active {
            return None;
        }
        match self.phase {
            ChapterPhase::ActiveObjective => Some(self.target_xz),
            ChapterPhase::EliminateHostiles => self
                .enemies_slice()
                .iter()
                .find(|e| e.alive)
                .map(|e| e.pos_xz)
                .or(Some(self.target_xz)),
            ChapterPhase::ReachExit => Some(self.exit_xz),
            ChapterPhase::Complete => None,
        }
    }

    /// Descriptor for the active host scene.
    pub fn descriptor(&self) -> Option<&'static CampaignChapterDescriptor> {
        self.active.then_some(self.descriptor).flatten()
    }

    /// Destination after the host objective completes, if any.
    pub fn next_scene_id(&self) -> Option<&'static str> {
        self.descriptor().and_then(|d| d.next_scene_id)
    }

    /// Active Freeride Extreme 19-challenge rotation state when playing `EXTREME`.
    pub fn extreme_state(&self) -> Option<&ExtremeRotationState> {
        (self.active && self.extreme.active).then_some(&self.extreme)
    }

    /// Czech HUD objective text for the active chapter phase.
    pub fn objective_text(&self) -> Option<String> {
        let desc = self.descriptor()?;
        if self.extreme.active {
            if self.phase == ChapterPhase::Complete {
                return Some(format!(
                    "Extrémní jízda ({}/{}) — Všechny prototypy odemčeny!",
                    self.extreme.completed_count(),
                    EXTREME_CHALLENGE_COUNT
                ));
            }
            if let Some(spec) = self.extreme.current_spec() {
                let num = spec.index + 1;
                return Some(match self.phase {
                    ChapterPhase::ActiveObjective if !self.extreme.challenge_accepted => format!(
                        "Extrémní ({num}/{EXTREME_CHALLENGE_COUNT}) {}: Dojdi k mávajícímu muži",
                        spec.czech_name
                    ),
                    ChapterPhase::ActiveObjective => format!(
                        "Extrémní ({num}/{EXTREME_CHALLENGE_COUNT}) {}: {}",
                        spec.czech_name, spec.czech_objective
                    ),
                    ChapterPhase::EliminateHostiles => format!(
                        "Extrémní ({num}/{EXTREME_CHALLENGE_COUNT}) {}: Vyřaď cíle ({} zbývá)",
                        spec.czech_name,
                        self.alive_enemy_count()
                    ),
                    ChapterPhase::ReachExit => format!(
                        "Extrémní ({num}/{EXTREME_CHALLENGE_COUNT}) {}: Vrať se pro prototyp {}",
                        spec.czech_name, spec.prototype_car
                    ),
                    ChapterPhase::Complete => format!(
                        "Extrémní jízda ({}/{}) — Všechny prototypy odemčeny!",
                        self.extreme.completed_count(),
                        EXTREME_CHALLENGE_COUNT
                    ),
                });
            }
        }
        Some(match self.phase {
            ChapterPhase::ActiveObjective => {
                format!("{}: {}", desc.czech_title, desc.czech_objective)
            }
            ChapterPhase::EliminateHostiles => format!(
                "{}: Zneškodni nepřátele ({} zbývá)",
                desc.czech_title,
                self.alive_enemy_count()
            ),
            ChapterPhase::ReachExit => {
                format!("{}: Přesuň se k bodu úniku", desc.czech_title)
            }
            ChapterPhase::Complete => {
                format!("{} — Kapitola dokončena!", desc.czech_title)
            }
        })
    }

    /// Host dialogue for the current chapter phase.
    pub fn subtitle_text(&self) -> Option<&'static str> {
        let desc = self.descriptor()?;
        if self.extreme.active {
            if self.phase == ChapterPhase::Complete {
                return Some(
                    EXTREME_CHALLENGES[EXTREME_CHALLENGE_COUNT - 1].czech_complete_subtitle,
                );
            }
            if let Some(spec) = self.extreme.current_spec() {
                return Some(match self.phase {
                    ChapterPhase::ActiveObjective if !self.extreme.challenge_accepted => {
                        spec.czech_waving_man_subtitle
                    }
                    ChapterPhase::ActiveObjective | ChapterPhase::EliminateHostiles => {
                        spec.czech_active_subtitle
                    }
                    ChapterPhase::ReachExit | ChapterPhase::Complete => {
                        spec.czech_complete_subtitle
                    }
                });
            }
        }
        Some(match self.phase {
            ChapterPhase::ActiveObjective => desc.czech_intro_subtitle,
            ChapterPhase::EliminateHostiles => {
                "Tommy: Kryju se — musím vyřadit všechny nepřátele v cestě!"
            }
            ChapterPhase::ReachExit => {
                "Tommy: Cesta je volná, rychle k bodu úniku než dorazí posily!"
            }
            ChapterPhase::Complete => desc.czech_complete_subtitle,
        })
    }

    /// Center-screen Czech completion banner when the chapter finishes (or active Extreme challenge/unlock banner).
    pub fn mission_banner(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }
        if self.extreme.active {
            if let Some(banner) = self.extreme.active_banner() {
                return Some(banner);
            }
            return (self.phase == ChapterPhase::Complete)
                .then_some("VŠECH 19 EXTRÉMNÍCH VÝZEV SPLNĚNO!");
        }
        (self.phase == ChapterPhase::Complete).then_some("KAPITOLA DOKONČENA!")
    }

    /// Active Czech toast notification while its timer is non-zero.
    pub fn active_toast(&self) -> Option<&str> {
        if !self.active {
            return None;
        }
        self.toast
            .and_then(|(msg, remaining)| (remaining > 0).then_some(msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_matching_missions_stay_inactive() {
        let mut race = AutodromRaceState::for_mission("mise01", [10.0, 0.0, 20.0], 0.5);
        assert!(!race.active);
        assert_eq!(race.objective_text(), None);
        assert_eq!(race.active_banner(), None);
        assert_eq!(race.subtitle_text(), None);
        assert_eq!(race.next_checkpoint_xz(), None);
        race.tick(1000, [10.0, 0.0, 20.0], 100.0);
        assert!(!race.active);
        assert_eq!(race.race_elapsed_ms, 0);

        let mut parnik = Mise14ParnikState::for_mission("mise15-pristav", [10.0, 0.0, 20.0], 0.5);
        assert!(!parnik.active);
        assert_eq!(parnik.objective_text(), None);
        assert_eq!(parnik.subtitle_text(), None);
        assert_eq!(parnik.mission_banner(), None);
        assert_eq!(parnik.active_toast(), None);
        assert_eq!(parnik.active_waypoint_xz(), None);
        parnik.tick(1000, [10.0, 0.0, 20.0], true);
        assert!(!parnik.active);
        assert_eq!(parnik.elapsed_ms, 0);
    }

    #[test]
    fn autodrom_full_three_lap_victory_and_banners() {
        let mut race = AutodromRaceState::for_mission("MISE06-AUTODROM", [0.0, 0.0, 0.0], 0.0);
        assert!(race.active);
        assert_eq!(race.current_lap, 1);
        assert_eq!(race.position, 4);
        assert_eq!(race.banner_timer_ms, 2500);
        assert_eq!(race.active_banner(), Some("ZÁVOD FAIRPLAY — START!"));
        assert_eq!(
            race.objective_text().as_deref(),
            Some("Závod Fairplay — Kolo 1/3 | Pozice 4/4")
        );
        assert!(race.subtitle_text().is_some());
        assert_eq!(race.next_checkpoint_xz(), Some(race.checkpoints_xz[0]));

        // Verify circuit geometry: loop radius around centroid stays in 90..=140 m.
        let mut cx = 0.0_f32;
        let mut cz = 0.0_f32;
        for cp in &race.checkpoints_xz {
            cx += cp[0];
            cz += cp[1];
        }
        cx /= AUTODROM_CHECKPOINTS_PER_LAP as f32;
        cz /= AUTODROM_CHECKPOINTS_PER_LAP as f32;
        for cp in &race.checkpoints_xz {
            let r = dist_xz([cx, cz], *cp);
            assert!(
                (90.0..=140.0).contains(&r),
                "expected checkpoint radius in 90..=140 m, got {r}"
            );
        }

        // Start banner expires after 2500 ms.
        race.tick(2500, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(race.active_banner(), None);
        assert_eq!(race.position, 4);

        // Drive fast through all 18 checkpoints (3 laps * 6 checkpoints) to win in 1st place.
        for lap in 1..=AUTODROM_TOTAL_LAPS {
            for cp_idx in 0..AUTODROM_CHECKPOINTS_PER_LAP {
                let cp = race.checkpoints_xz[cp_idx];
                // Arrive 10m before checkpoint (<= 24m arrival radius).
                race.tick(200, [cp[0] + 10.0, 0.0, cp[1]], 135.0);

                if cp_idx + 1 < AUTODROM_CHECKPOINTS_PER_LAP {
                    assert_eq!(race.current_lap, lap);
                    assert_eq!(race.checkpoint_index, cp_idx + 1);
                } else if lap == 1 {
                    assert_eq!(race.current_lap, 2);
                    assert_eq!(race.checkpoint_index, 0);
                    assert_eq!(race.active_banner(), Some("KOLO 2 / 3"));
                } else if lap == 2 {
                    assert_eq!(race.current_lap, 3);
                    assert_eq!(race.checkpoint_index, 0);
                    assert_eq!(race.active_banner(), Some("POSLEDNÍ KOLO!"));
                } else {
                    assert!(race.finished);
                    assert!(race.won);
                    assert_eq!(race.position, 1);
                    assert_eq!(race.active_banner(), Some("VÍTĚZSTVÍ V ZÁVODĚ!"));
                    assert_eq!(
                        race.objective_text().as_deref(),
                        Some("Závod Fairplay dokončen!")
                    );
                    assert_eq!(race.next_checkpoint_xz(), None);
                }
            }
        }

        assert_eq!(race.checkpoints_passed, 18);
        assert!(race
            .rival_positions_xz()
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite()));
        assert!(race.subtitle_text().unwrap().contains("Ralph"));
    }

    #[test]
    fn autodrom_tracks_live_position_and_non_winning_finish() {
        let mut race = AutodromRaceState::for_mission("mise06-autodrom", [0.0, 0.0, 0.0], 0.0);

        // Wait 110 seconds so rival 0 (0.00018/ms -> ~20.1 cp) is ahead of lap 3 finish (18 cp),
        // rival 1 (0.00016/ms -> ~17.82 cp) and rival 2 (0.00014/ms -> ~15.54 cp) are behind 18 cp.
        race.tick(110_000, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(race.position, 4);
        assert!(race.rival_progress[0] > 18.0);
        assert!(race.rival_progress[1] < 18.0);
        assert!(race.rival_progress[2] < 18.0);

        // Now complete all 18 checkpoints quickly (in 18 * 10ms = 180ms).
        for _ in 0..(AUTODROM_TOTAL_LAPS as usize * AUTODROM_CHECKPOINTS_PER_LAP) {
            let cp = race.next_checkpoint_xz().expect("checkpoint active");
            race.tick(10, [cp[0], 0.0, cp[1]], 120.0);
        }

        assert!(race.finished);
        assert!(!race.won);
        assert_eq!(race.position, 2);
        assert_eq!(race.active_banner(), Some("DOJEL JSI NA 2. MÍSTĚ"));

        // Further ticks decay banner but keep finished position/win immutable.
        race.tick(5000, [0.0, 0.0, 0.0], 0.0);
        assert_eq!(race.active_banner(), None);
        assert_eq!(race.position, 2);
        assert!(!race.won);
    }

    #[test]
    fn nan_and_inf_inputs_stay_finite_and_safe() {
        let mut race = AutodromRaceState::for_mission(
            "mise06-autodrom",
            [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            f32::NAN,
        );
        assert!(race.active);
        assert!(race.distance_to_checkpoint_m.is_finite());
        for cp in &race.checkpoints_xz {
            assert!(cp[0].is_finite() && cp[1].is_finite());
        }
        for rival in race.rival_positions_xz() {
            assert!(rival[0].is_finite() && rival[1].is_finite());
        }

        race.tick(500, [f32::NAN, 0.0, f32::INFINITY], f32::NAN);
        assert!(race.distance_to_checkpoint_m.is_finite());
        assert_eq!(race.checkpoints_passed, 0);
        assert!((1..=4).contains(&race.position));
        for rival in race.rival_positions_xz() {
            assert!(rival[0].is_finite() && rival[1].is_finite());
        }

        let mut parnik = Mise14ParnikState::for_mission(
            "mise14-parnik",
            [f32::INFINITY, f32::NAN, f32::NEG_INFINITY],
            f32::NEG_INFINITY,
        );
        assert!(parnik.active);
        assert!(parnik.councilman_xz[0].is_finite() && parnik.councilman_xz[1].is_finite());
        assert!(parnik.boat_xz[0].is_finite() && parnik.boat_xz[1].is_finite());
        assert!(parnik.distance_to_target_m.is_finite());

        parnik.tick(500, [f32::NEG_INFINITY, 0.0, f32::NAN], true);
        assert_eq!(parnik.phase, ParnikPhase::FindCouncilman);
        assert!(parnik.distance_to_target_m.is_finite());
        assert!(parnik.councilman_xz[0].is_finite() && parnik.councilman_xz[1].is_finite());
        assert!(parnik.boat_xz[0].is_finite() && parnik.boat_xz[1].is_finite());
    }

    #[test]
    fn mise14_parnik_full_playthrough_and_waypoints() {
        let mut parnik = Mise14ParnikState::for_mission("MISE14-PARNIK", [10.0, 2.0, 20.0], 0.0);
        assert!(parnik.active);
        assert_eq!(parnik.phase, ParnikPhase::FindCouncilman);
        assert_eq!(parnik.mission_banner(), None);
        assert_eq!(parnik.active_toast(), None);

        // Verify councilman 24 m ahead along +Z and boat 18 m behind along -Z.
        assert!((parnik.councilman_xz[0] - 10.0).abs() < 1e-3);
        assert!((parnik.councilman_xz[1] - 44.0).abs() < 1e-3);
        assert!((parnik.boat_xz[0] - 10.0).abs() < 1e-3);
        assert!((parnik.boat_xz[1] - 2.0).abs() < 1e-3);
        assert!((parnik.distance_to_target_m - 24.0).abs() < 1e-3);
        assert_eq!(parnik.active_waypoint_xz(), Some(parnik.councilman_xz));

        let find_sub = parnik.subtitle_text().expect("find subtitle");
        assert!(parnik.objective_text().unwrap().contains("Najdi radního"));

        // Still 20 m away (> 16 m) -> stays in FindCouncilman even if attack is pressed.
        parnik.tick(200, [10.0, 2.0, 24.0], true);
        assert_eq!(parnik.phase, ParnikPhase::FindCouncilman);
        assert!((parnik.distance_to_target_m - 20.0).abs() < 1e-3);

        // Approach within 16 m (12 m away) -> transitions to EliminateCouncilman.
        parnik.tick(200, [10.0, 2.0, 32.0], false);
        assert_eq!(parnik.phase, ParnikPhase::EliminateCouncilman);
        assert_eq!(
            parnik.active_toast(),
            Some("Radní je na pódiu! Zneškodni ho!")
        );
        assert_eq!(parnik.active_waypoint_xz(), Some(parnik.councilman_xz));
        let elim_sub = parnik.subtitle_text().expect("eliminate subtitle");
        assert_ne!(find_sub, elim_sub);
        assert!(parnik
            .objective_text()
            .unwrap()
            .contains("Zneškodni radního"));

        // Attacking from too far (> 24 m) must NOT eliminate the councilman.
        parnik.tick(200, [10.0, 2.0, 15.0], true);
        assert_eq!(parnik.phase, ParnikPhase::EliminateCouncilman);

        // Attacking within 24 m (18 m away) eliminates the councilman -> EscapeToBoat.
        parnik.tick(200, [10.0, 2.0, 26.0], true);
        assert_eq!(parnik.phase, ParnikPhase::EscapeToBoat);
        assert_eq!(
            parnik.active_toast(),
            Some("Radní zneškodněn! Rychle na záď k Paulieho člunu!")
        );
        assert_eq!(parnik.active_waypoint_xz(), Some(parnik.boat_xz));
        let escape_sub = parnik.subtitle_text().expect("escape subtitle");
        assert_ne!(elim_sub, escape_sub);
        assert!(parnik.objective_text().unwrap().contains("člunu"));

        // 15 m away from boat (> 10 m) -> stays in EscapeToBoat.
        parnik.tick(200, [10.0, 2.0, 17.0], false);
        assert_eq!(parnik.phase, ParnikPhase::EscapeToBoat);
        assert!((parnik.distance_to_target_m - 15.0).abs() < 1e-3);

        // Arrive within 10 m of Paulie's boat -> MissionComplete!
        parnik.tick(200, [10.0, 2.0, 8.0], false);
        assert_eq!(parnik.phase, ParnikPhase::MissionComplete);
        assert_eq!(parnik.distance_to_target_m, 0.0);
        assert_eq!(
            parnik.mission_banner(),
            Some("MISE SPLNĚNA — VŠECHNO NEJLEPŠÍ!")
        );
        assert_eq!(parnik.active_waypoint_xz(), None);
        assert!(parnik.subtitle_text().unwrap().contains("Paulie"));

        // Toast decays cleanly after sufficient time.
        parnik.tick(5000, [10.0, 2.0, 2.0], false);
        assert_eq!(parnik.active_toast(), None);
        assert_eq!(parnik.phase, ParnikPhase::MissionComplete);
    }

    #[test]
    fn vm_scene_links_follow_direct_change_mission_targets() {
        for (chapter, scene, target) in [
            (1, "MISE01", "mise02a-taxi"),
            (2, "mise02a-taxi", "mise02-ulicka"),
            (2, "mise02-ulicka", "MISE02-SALIERY"),
            (2, "MISE02-SALIERY", "MISE03-SALIERY"),
            (3, "MISE03-SALIERY", "mise03-morello"),
            (3, "mise03-morello", "MISE03-SALIERYKONEC"),
            (3, "MISE03-SALIERYKONEC", "MISE04-SALIERY"),
            (6, "MISE06-SALIERY", "mise06-mesto"),
            (6, "mise06-autodrom", "mise06-oslava"),
            (6, "mise06-oslava", "mise06-mesto"),
            (8, "mise08-hotel", "mise08-kostel"),
            (8, "mise08-kostel", "mise08-mesto"),
            (20, "MISE20-PAULI", "MISE20-MESTO"),
            (20, "MISE20-MESTO", "MISE20-GALERY"),
            (20, "MISE20-GALERY", "fmv konec"),
        ] {
            let desc = chapter_descriptor_for_mission(scene).expect(scene);
            assert_eq!(desc.chapter_number, chapter, "{scene}");
            assert!(script_owns_chapter(scene), "{scene}");
            assert_eq!(next_campaign_scene(scene), Some(target), "{scene}");
        }
        assert_eq!(next_campaign_scene("  mise20-galery "), Some("fmv konec"));
        assert_eq!(next_campaign_scene("fmv konec"), None);
    }

    #[test]
    fn branching_city_scenes_leave_the_destination_to_the_vm() {
        // Chapter 6 can enter the race or continue to chapter 7. Chapter 8
        // can enter the hotel or continue to the third intermezzo.
        for (chapter, scene) in [(6, "mise06-mesto"), (8, "mise08-mesto")] {
            let desc = chapter_descriptor_for_mission(scene).expect(scene);
            assert_eq!(desc.chapter_number, chapter);
            assert!(script_owns_chapter(scene));
            assert_eq!(desc.next_scene_id, None, "{scene}");
            assert_eq!(next_campaign_scene(scene), None, "{scene}");
        }
    }

    #[test]
    fn host_scene_links_preserve_the_fallback_routes() {
        for (chapter, scene, target) in [
            (0, "TUTORIAL", "MISE01"),
            (4, "MISE04-SALIERY", "mise04-mesto"),
            (4, "mise04-mesto", "MISE04-MOTOREST"),
            (4, "mise04-krajina", "MISE04-MOTOREST"),
            (4, "MISE04-MOTOREST", "mise05-mesto"),
            (5, "MISE05-SALIERY", "mise05-mesto"),
            (5, "mise05-mesto", "mise06-autodrom"),
            (7, "MISE07-SALIERY", "MISE07-SARA"),
            (7, "MISE07-SARA", "MISE07B-CHULIGANI"),
            (7, "MISE07B-SALIERY", "MISE07B-CHULIGANI"),
            (7, "MISE07B-CHULIGANI", "mise08-hotel"),
            (9, "MISE09-SALIERY", "mise09-krajina"),
            (9, "MISE09-MESTO", "mise09-krajina"),
            (9, "mise09-krajina", "MISE10-LETISTE"),
            (9, "MISE09-PREJIMKA", "MISE10-LETISTE"),
            (10, "MISE10-SALIERY", "MISE10-LETISTE"),
            (10, "MISE10-MESTO", "MISE10-LETISTE"),
            (10, "MISE10-LETISTE", "MISE11-VILA"),
            (11, "MISE11-SALIERY", "MISE11-VILA"),
            (11, "mise11-mesto", "MISE11-VILA"),
            (11, "MISE11-VILA", "mise12-garage"),
            (12, "MISE12-SALIERY", "mise12-garage"),
            (12, "MISE12-MESTO", "mise12-garage"),
            (12, "mise12-garage", "MISE13-RESTAURACE"),
            (13, "mise13-mesto", "MISE13-RESTAURACE"),
            (13, "MISE13-RESTAURACE", "mise14-parnik"),
            (13, "MISE13-MESTO2", "MISE13-ZRADCE"),
            (13, "MISE13-ZRADCE", "mise14-parnik"),
            (14, "MISE14-SALIERY", "mise14-parnik"),
            (14, "mise14-mesto", "mise14-parnik"),
            (14, "mise14-parnik", "MISE15-PRISTAV"),
            (15, "mise15-saliery", "MISE15-PRISTAV"),
            (15, "mise15-mesto", "MISE15-PRISTAV"),
            (15, "MISE15-PRISTAV", "MISE16-LETISTE"),
            (16, "MISE16-SALIERY", "MISE16-LETISTE"),
            (16, "mise16-mesto", "MISE16-LETISTE"),
            (16, "mise16-krajina", "MISE16-LETISTE"),
            (16, "MISE16-LETISTE", "mise17-vezeni"),
            (17, "mise17-saliery", "mise17-vezeni"),
            (17, "mise17-mesto", "mise17-vezeni"),
            (17, "mise17-vezeni", "mise18-pristav"),
            (18, "MISE18-SALIERY", "mise18-pristav"),
            (18, "mise18-mesto", "mise18-pristav"),
            (18, "mise18-pristav", "mise19-banka"),
            (19, "MISE19-PAULI", "mise19-banka"),
            (19, "mise19-mesto", "mise19-banka"),
            (19, "mise19-banka", "MISE20-GALERY"),
        ] {
            let desc = chapter_descriptor_for_mission(scene).expect(scene);
            assert_eq!(desc.chapter_number, chapter, "{scene}");
            assert!(!script_owns_chapter(scene), "{scene}");
            assert_eq!(next_campaign_scene(scene), Some(target), "{scene}");
        }
        let extreme = chapter_descriptor_for_mission("EXTREME").expect("EXTREME descriptor");
        assert_eq!(extreme.chapter_number, 99);
        assert_eq!(extreme.next_scene_id, None);
        assert!(extreme.enemy_count > 0);
        assert!(extreme.has_medkit);
        assert_eq!(next_campaign_scene("tutorial"), Some("MISE01"));
    }

    #[test]
    fn campaign_scenes_are_unique_and_only_host_scenes_define_encounters() {
        let mut seen = std::collections::HashSet::new();
        for desc in CAMPAIGN_CHAPTERS {
            let scene = desc.scene_id;
            assert!(
                seen.insert(scene.to_ascii_lowercase()),
                "duplicate scene {scene}"
            );
            assert!(!desc.czech_title.is_empty(), "{scene}");
            if let Some(next) = desc.next_scene_id {
                assert!(
                    next == "fmv konec" || chapter_descriptor_for_mission(next).is_some(),
                    "broken link from {scene} to {next}"
                );
            }
            if script_owns_chapter(scene) {
                assert!(desc.czech_objective.is_empty(), "{scene}");
                assert!(desc.czech_intro_subtitle.is_empty(), "{scene}");
                assert!(desc.czech_complete_subtitle.is_empty(), "{scene}");
                assert_eq!(desc.target_offset_xz, [0.0; 2], "{scene}");
                assert_eq!(desc.enemy_count, 0, "{scene}");
                assert!(!desc.has_medkit, "{scene}");
                continue;
            }

            assert!(!desc.czech_objective.is_empty(), "{scene}");
            assert!(!desc.czech_intro_subtitle.is_empty(), "{scene}");
            assert!(!desc.czech_complete_subtitle.is_empty(), "{scene}");
            assert!(desc.enemy_count as usize <= CAMPAIGN_MAX_ENEMIES, "{scene}");
            let [x, z] = desc.target_offset_xz;
            assert!(x.is_finite() && z.is_finite(), "{scene}");
            let dist = x.hypot(z);
            assert!(
                dist > CHAPTER_OBJECTIVE_RADIUS_M && dist <= 50.0,
                "unexpected host objective distance {dist} for {scene}"
            );
        }
    }

    #[test]
    fn vm_chapters_cannot_advance_or_show_objectives_through_the_host() {
        let spawn = [10.0, 0.0, 20.0];
        for desc in CAMPAIGN_CHAPTERS {
            let scene = desc.scene_id;
            let name = format!("  {} ", scene.to_ascii_uppercase());
            let scripted = [1, 2, 3, 6, 8, 20].contains(&desc.chapter_number);
            let dedicated = scripted || scene == "mise14-parnik";
            assert_eq!(script_owns_chapter(&name), scripted, "{scene}");
            assert_eq!(is_dedicated_campaign_mission(&name), dedicated, "{scene}");

            let mut state = CampaignChapterState::for_mission(&name, spawn, 0.0);
            if !dedicated {
                assert!(state.active, "{scene}");
                assert_eq!(state.descriptor(), Some(desc), "{scene}");
                assert_eq!(state.next_scene_id(), desc.next_scene_id, "{scene}");
                continue;
            }

            assert!(!state.active, "{scene}");
            state.tick(1000, spawn);
            assert_eq!(state.apply_player_attack(spawn, 100.0, 200.0), 0);
            assert_eq!(state.apply_explosion_damage(spawn, 100.0, 300.0), 0);
            assert!(!state.try_use_medkit(spawn));
            state.tick(1000, spawn);
            assert_eq!(state, CampaignChapterState::default(), "{scene}");
            assert_eq!(state.objective_text(), None);
            assert_eq!(state.subtitle_text(), None);
            assert_eq!(state.mission_banner(), None);
            assert_eq!(state.active_toast(), None);
            assert_eq!(state.target_blip(), None);
            assert_eq!(state.medkit_blip(), None);
            assert!(state.enemy_blips().is_empty());
            assert_eq!(state.next_scene_id(), None);
        }
    }

    #[test]
    fn unlisted_scenes_do_not_acquire_a_campaign_controller() {
        for scene in [
            "",
            "freeride",
            "00menu",
            "fmv konec",
            "mise03-unknown",
            "mise20",
        ] {
            assert_eq!(chapter_descriptor_for_mission(scene), None);
            assert!(!script_owns_chapter(scene));
            assert!(!is_dedicated_campaign_mission(scene));
            let state = CampaignChapterState::for_mission(scene, [0.0; 3], 0.0);
            assert_eq!(state, CampaignChapterState::default(), "{scene}");
        }
    }

    #[test]
    fn campaign_chapter_state_full_combat_medkit_and_completion_flow() {
        let mut ch = CampaignChapterState::for_mission("MISE15-PRISTAV", [10.0, 0.0, 20.0], 0.0);
        assert!(ch.active);
        assert_eq!(ch.phase, ChapterPhase::ActiveObjective);
        assert_eq!(ch.enemy_count, 6);
        assert_eq!(ch.alive_enemy_count(), 6);
        assert_eq!(ch.enemy_blips().len(), 6);
        assert_eq!(ch.next_scene_id(), Some("MISE16-LETISTE"));
        assert_eq!(ch.mission_banner(), None);
        assert_eq!(ch.target_blip(), Some(ch.target_xz));
        assert!(ch.objective_text().unwrap().contains("Bastard se štěstím"));
        assert!(ch.subtitle_text().unwrap().contains("Tommy:"));

        // Medkit station heals once when within range and rejects distant or repeated use.
        let medkit = ch.medkit_blip().expect("MISE15-PRISTAV has a medkit");
        assert!(!ch.try_use_medkit([10.0, 0.0, 20.0]));
        assert!(ch.try_use_medkit([medkit[0] + 1.0, 0.0, medkit[1]]));
        assert!(ch.medkit_used);
        assert_eq!(ch.medkit_blip(), None);
        assert!(!ch.try_use_medkit([medkit[0], 0.0, medkit[1]]));

        // Move to objective waypoint -> transitions ActiveObjective -> EliminateHostiles.
        let target = ch.target_xz;
        ch.tick(200, [target[0], 0.0, target[1] - 4.0]);
        assert_eq!(ch.phase, ChapterPhase::EliminateHostiles);
        assert!(ch.objective_text().unwrap().contains("6 zbývá"));
        assert!(ch.active_toast().is_some());

        // Partial gunfire hit damages nearest enemy without killing; second hit kills it.
        let first_enemy_pos = ch.enemies[0].pos_xz;
        let kills_half = ch.apply_player_attack(
            [first_enemy_pos[0], 0.0, first_enemy_pos[1] - 2.0],
            15.0,
            60.0,
        );
        assert_eq!(kills_half, 0);
        assert_eq!(ch.alive_enemy_count(), 6);
        assert!(ch.enemies[0].hp < CHAPTER_ENEMY_BASE_HP);

        let kills_finish = ch.apply_player_attack(
            [first_enemy_pos[0], 0.0, first_enemy_pos[1] - 2.0],
            15.0,
            60.0,
        );
        assert_eq!(kills_finish, 1);
        assert!(!ch.enemies[0].alive);
        assert_eq!(ch.alive_enemy_count(), 5);
        assert_eq!(ch.enemy_blips().len(), 5);

        // Frag grenade / Molotov blast centered on target clears the remaining 5 hostiles
        // and immediately advances EliminateHostiles -> ReachExit!
        let blast_kills = ch.apply_explosion_damage([target[0], 0.0, target[1]], 12.0, 220.0);
        assert_eq!(blast_kills, 5);
        assert_eq!(ch.alive_enemy_count(), 0);
        assert!(ch.enemy_blips().is_empty());
        assert_eq!(ch.phase, ChapterPhase::ReachExit);
        assert_eq!(ch.target_blip(), Some(ch.exit_xz));
        assert!(ch.objective_text().unwrap().contains("bodu úniku"));

        // Walk back to spawn/exit -> Complete!
        let exit = ch.exit_xz;
        ch.tick(200, [exit[0] + 2.0, 0.0, exit[1]]);
        assert_eq!(ch.phase, ChapterPhase::Complete);
        assert_eq!(ch.distance_to_target_m, 0.0);
        assert_eq!(ch.mission_banner(), Some("KAPITOLA DOKONČENA!"));
        assert_eq!(ch.target_blip(), None);
        assert_eq!(ch.next_scene_id(), Some("MISE16-LETISTE"));
        assert!(ch
            .subtitle_text()
            .unwrap()
            .contains("Sergio Morello je vyřízený"));

        // Toast decays cleanly on subsequent ticks.
        ch.tick(5000, [exit[0], 0.0, exit[1]]);
        assert_eq!(ch.active_toast(), None);
    }

    #[test]
    fn campaign_chapter_state_briefing_skips_combat_phase() {
        let mut bar = CampaignChapterState::for_mission("MISE04-SALIERY", [0.0, 0.0, 0.0], 0.0);
        assert!(bar.active);
        assert_eq!(bar.phase, ChapterPhase::ActiveObjective);
        assert_eq!(bar.enemy_count, 0);
        assert_eq!(bar.medkit_blip(), None);
        assert!(!bar.try_use_medkit([0.0, 0.0, 0.0]));
        assert_eq!(bar.next_scene_id(), Some("mise04-mesto"));

        // Reach objective -> jumps directly to ReachExit since enemy_count == 0.
        let target = bar.target_xz;
        bar.tick(200, [target[0], 0.0, target[1]]);
        assert_eq!(bar.phase, ChapterPhase::ReachExit);

        // Return to exit -> Complete!
        let exit = bar.exit_xz;
        bar.tick(200, [exit[0], 0.0, exit[1]]);
        assert_eq!(bar.phase, ChapterPhase::Complete);
        assert_eq!(bar.mission_banner(), Some("KAPITOLA DOKONČENA!"));
    }

    #[test]
    fn campaign_chapter_state_nan_and_inf_inputs_stay_safe() {
        let mut ch = CampaignChapterState::for_mission(
            "MISE04-MOTOREST",
            [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            f32::NAN,
        );
        assert!(ch.active);
        assert!(ch.target_xz[0].is_finite() && ch.target_xz[1].is_finite());
        assert!(ch.exit_xz[0].is_finite() && ch.exit_xz[1].is_finite());
        assert!(ch.distance_to_target_m.is_finite());

        ch.tick(250, [f32::NAN, 0.0, f32::INFINITY]);
        assert_eq!(ch.phase, ChapterPhase::ActiveObjective);
        assert_eq!(ch.apply_player_attack([f32::NAN, 0.0, 0.0], 20.0, 100.0), 0);
        assert_eq!(
            ch.apply_explosion_damage([0.0, 0.0, f32::INFINITY], 20.0, 200.0),
            0
        );
        assert!(!ch.try_use_medkit([f32::NAN, 0.0, f32::NEG_INFINITY]));
        assert!(ch
            .enemy_blips()
            .iter()
            .all(|p| p[0].is_finite() && p[1].is_finite()));
    }

    #[test]
    fn extreme_nineteen_challenge_rotation_and_prototype_car_unlocks() {
        let mut ch = CampaignChapterState::for_mission("EXTREME", [10.0, 0.0, 20.0], 0.0);
        assert!(ch.active);
        let ext = ch.extreme_state().expect("EXTREME rotation must be active");
        assert_eq!(EXTREME_CHALLENGE_COUNT, 19);
        assert_eq!(ext.current_index, 0);
        assert_eq!(ext.current_kind(), Some(ExtremeChallengeKind::HarborAmbush));
        assert!(!ext.challenge_accepted);
        assert_eq!(ext.completed_count(), 0);
        assert_eq!(ext.completed_mask, 0u32);
        assert!(ext.unlocked_cars().is_empty());
        assert!(ext.waving_man_beacon_xz().is_some());
        assert_eq!(
            ch.mission_banner(),
            Some("EXTRÉMNÍ VÝZVA 1/19: PŘEPADENÍ U PŘÍSTAVU")
        );
        assert!(ch
            .objective_text()
            .unwrap()
            .contains("Přepadení u přístavu"));
        assert!(ch.subtitle_text().unwrap().contains("Mávající muž"));

        let expected_cars = [
            "Crazy Horse",
            "Black Dragon 4WD",
            "Manta Prototype",
            "Flower Power",
            "HotRod",
            "Black Metal 4WD",
            "Bob Mylan 4WD",
            "Bolt Thrower",
            "Caesar 8C Mostro",
            "Demoniac",
            "Disorder 4WD",
            "Flame Spear 4WD",
            "Flamer",
            "Hillbilly 5.1 FWD",
            "Luciferion FWD",
            "Manta Taxi FWD",
            "Masseur",
            "Masseur Taxi",
            "Mutagen FWD",
        ];
        assert_eq!(expected_cars.len(), EXTREME_CHALLENGE_COUNT);

        // Verify metadata uniqueness and banner format across all 19 challenges.
        let mut seen_models = std::collections::HashSet::new();
        for (idx, spec) in EXTREME_CHALLENGES.iter().enumerate() {
            assert_eq!(spec.index, idx);
            assert_eq!(spec.prototype_car, expected_cars[idx]);
            assert!(!spec.district.is_empty());
            assert!(!spec.prototype_model_id.is_empty());
            assert!(
                seen_models.insert(spec.prototype_model_id),
                "duplicate prototype_model_id: {}",
                spec.prototype_model_id
            );
            let expected_prefix = format!("EXTRÉMNÍ VÝZVA {}/19: ", idx + 1);
            assert!(
                spec.czech_banner.starts_with(&expected_prefix),
                "banner '{}' must start with '{expected_prefix}'",
                spec.czech_banner
            );
        }

        for (idx, &expected_car) in expected_cars.iter().enumerate() {
            let spec = &EXTREME_CHALLENGES[idx];
            assert_eq!(ch.extreme.current_index, idx);
            assert_eq!(ch.extreme.current_kind(), Some(spec.kind));
            assert!(!ch.extreme.challenge_accepted);
            assert!(ch.objective_text().unwrap().contains(spec.czech_name));

            // 1. Approach waving-man beacon to accept the Extreme sub-mission.
            let beacon = ch
                .extreme
                .waving_man_beacon_xz()
                .expect("waving-man beacon must exist before acceptance");
            assert_eq!(ch.target_blip(), Some(beacon));
            ch.tick(100, [beacon[0], 0.0, beacon[1]]);
            assert!(ch.extreme.challenge_accepted);
            assert_eq!(ch.extreme.waving_man_beacon_xz(), None);
            assert_eq!(ch.phase, ChapterPhase::ActiveObjective);
            assert_eq!(ch.mission_banner(), Some(spec.czech_banner));

            // 2. Reach combat/target zone to engage wave enemies.
            let target = ch.target_xz;
            ch.tick(100, [target[0], 0.0, target[1]]);
            assert_eq!(ch.phase, ChapterPhase::EliminateHostiles);
            let alive = ch.alive_enemy_count();
            assert!(alive >= 3, "challenge {idx} must spawn wave enemies");

            // 3. Eliminate all wave enemies -> ReachExit.
            let kills = ch.apply_explosion_damage([target[0], 0.0, target[1]], 20.0, 250.0);
            assert_eq!(kills, alive);
            assert_eq!(ch.alive_enemy_count(), 0);
            assert_eq!(ch.phase, ChapterPhase::ReachExit);
            assert!(ch.objective_text().unwrap().contains(expected_car));

            // 4. Return to exit/garage point -> unlocks prototype bonus car and advances rotation.
            let exit = ch.exit_xz;
            ch.tick(100, [exit[0], 0.0, exit[1]]);
            assert!(ch.extreme.is_completed(idx));
            assert_eq!(ch.extreme.completed_count(), idx + 1);
            assert_eq!(ch.extreme.completed_mask, (1u32 << (idx + 1)) - 1);
            assert_eq!(ch.extreme.last_unlocked_car, Some(expected_car));
            assert_eq!(ch.active_toast(), Some(spec.unlock_notice));

            if idx + 1 < EXTREME_CHALLENGE_COUNT {
                assert_eq!(ch.phase, ChapterPhase::ActiveObjective);
                assert_eq!(ch.extreme.current_index, idx + 1);
                assert!(!ch.extreme.challenge_accepted);
                assert_eq!(ch.mission_banner(), Some(spec.unlock_notice));
            } else {
                assert_eq!(ch.phase, ChapterPhase::Complete);
                assert!(ch.extreme.all_completed());
                assert_eq!(ch.extreme.completed_mask, 0x7_ffff);
                assert_eq!(
                    ch.mission_banner(),
                    Some("VŠECH 19 EXTRÉMNÍCH VÝZEV SPLNĚNO!")
                );
            }
        }

        assert_eq!(ch.extreme.unlocked_cars(), expected_cars.to_vec());
    }
}
