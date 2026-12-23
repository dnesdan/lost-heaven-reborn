#![forbid(unsafe_code)]

//! Cutscene timeline playback, Czech subtitle beats, and cinematic camera animation.

/// World-space camera pose for a cutscene frame (PC engine coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct CutsceneCameraPose {
    pub eye_pc: [f32; 3],
    pub forward_pc: [f32; 3],
    pub up_pc: [f32; 3],
    pub vertical_fov_radians: f32,
}

/// Active cutscene playback timeline state.
#[derive(Clone, Debug, PartialEq)]
pub struct CutsceneTimelineState {
    pub active: bool,
    pub scene_name: String,
    pub elapsed_ms: u64,
    pub duration_ms: u64,
}

const DEFAULT_CUTSCENE_DURATION_MS: u64 = 12_000;
const INTRO_DURATION_MS: u64 = 16_000;
const ENDING_DURATION_MS: u64 = 15_000;
const DEFAULT_FOV_RADIANS: f32 = std::f32::consts::FRAC_PI_3;
const MIN_FOV_RADIANS: f32 = 0.2;
const MAX_FOV_RADIANS: f32 = 2.6;
const MAX_DOLLY_METERS: f32 = 0.45;
const MAX_YAW_PAN_RADIANS: f32 = 0.08;
const MAX_FOV_BREATH_RADIANS: f32 = 0.02;

/// Returns `true` when `mission` identifies a Mafia 1 cutscene scene.
pub fn is_cutscene_scene(mission: &str) -> bool {
    let normalized = mission.trim().to_ascii_lowercase();
    if normalized == "00menu" {
        return false;
    }
    normalized == "intro" || normalized.starts_with("intermezzo") || normalized.starts_with("fmv")
}

impl CutsceneTimelineState {
    /// Returns `true` when `mission` identifies a Mafia 1 cutscene scene.
    pub fn is_cutscene_scene(mission: &str) -> bool {
        is_cutscene_scene(mission)
    }

    /// Initializes a timeline state for `scene_name`, activating it for cutscene scenes.
    pub fn for_scene(scene_name: &str) -> Self {
        let active = is_cutscene_scene(scene_name);
        let duration_ms = if !active {
            0
        } else {
            match scene_name.trim().to_ascii_lowercase().as_str() {
                "intro" => INTRO_DURATION_MS,
                "fmv konec" => ENDING_DURATION_MS,
                _ => DEFAULT_CUTSCENE_DURATION_MS,
            }
        };

        Self {
            active,
            scene_name: scene_name.to_string(),
            elapsed_ms: 0,
            duration_ms,
        }
    }

    /// Advances the cutscene timeline by `dt_ms` milliseconds.
    pub fn tick(&mut self, dt_ms: u32) {
        if !self.active {
            return;
        }
        let next = self.elapsed_ms.saturating_add(u64::from(dt_ms));
        self.elapsed_ms = if self.duration_ms > 0 {
            next.min(self.duration_ms)
        } else {
            next
        };
    }

    /// Returns the timed authentic Czech subtitle for the current cutscene beat.
    pub fn current_subtitle(&self) -> Option<&'static str> {
        if !self.active {
            return None;
        }

        let normalized = self.scene_name.trim().to_ascii_lowercase();
        let t = self.elapsed_ms;

        let line = match normalized.as_str() {
            "intro" => {
                if t < 4_000 {
                    "Lost Heaven, 1938. Kavárna v centru města..."
                } else if t < 8_500 {
                    "Tommy Angelo: Potřebuju vaši ochranu, detektive Normane. Chci mluvit o rodině Salieri."
                } else if t < 12_500 {
                    "Detektiv Norman: Dobře, pane Angelo. Povězte mi všechno od začátku."
                } else {
                    "Tommy Angelo: Začalo to na podzim roku 1930. Tehdy jsem byl ještě obyčejný taxikář..."
                }
            }
            "intermezzo02" | "intermezzo2" => {
                if t < 4_000 {
                    "Detektiv Norman: Takže jste pro Salieriho začal pracovat dobrovolně?"
                } else if t < 8_000 {
                    "Tommy Angelo: V tomhle městě si člověk moc nevybírá. Buď jste s rodinou, nebo proti ní."
                } else {
                    "Tommy Angelo: A Don Salieri se o své lidi uměl postarat."
                }
            }
            "intermezzo03" | "intermezzo3" => {
                if t < 4_000 {
                    "Detektiv Norman: A co Paulie a Sam? Vypadá to, že jste drželi při sobě."
                } else if t < 8_000 {
                    "Tommy Angelo: Byli jsme nejlepší přátelé. Peníze, respekt, hezké obleky... všechno šlo nahoru."
                } else {
                    "Tommy Angelo: Tehdy jsem si ještě myslel, že to bude trvat věčně."
                }
            }
            "intermezzo04" | "intermezzo4" => {
                if t < 4_000 {
                    "Detektiv Norman: Kdy se to všechno začalo kazit?"
                } else if t < 8_000 {
                    "Tommy Angelo: Válka s Morellem změnila všechno. Každý začal podezírat každého."
                } else {
                    "Tommy Angelo: Přestalo jít o čest. Šlo už jen o moc a přežití."
                }
            }
            "fmv intermezzo05" => {
                if t < 4_000 {
                    "Detektiv Norman: A pak přišla ta banka. To byla poslední kapka, že?"
                } else if t < 8_000 {
                    "Tommy Angelo: Paulie chtěl jen vypadnout a začít nový život. Stejně jako já."
                } else {
                    "Tommy Angelo: Ale z rodiny Salieri se neodchází po dobrém."
                }
            }
            "fmv konec" => {
                if t < 4_500 {
                    "Tommy Angelo: Víte, svět neřídí zákony napsané na papíře. Řídí ho lidi."
                } else if t < 9_500 {
                    "Tommy Angelo: Někdo se snaží urvat moc, někdo chce jen žít v klidu se svou rodinou."
                } else {
                    "Tommy Angelo: Přátelství je k ničemu, když vás na konci čeká jen prázdná ulice... Pozdravuje pan Salieri."
                }
            }
            _ => {
                if t < 6_000 {
                    "Lost Heaven — příběhová scéna..."
                } else {
                    "Tommy Angelo: Každé rozhodnutí v tomhle městě má svou cenu."
                }
            }
        };

        Some(line)
    }

    /// Computes a smooth, finite-guarded cinematic camera pose around the authored base pose.
    pub fn animate_camera(
        &self,
        base_eye_pc: [f32; 3],
        base_forward_pc: [f32; 3],
        base_up_pc: [f32; 3],
        base_fov_rad: f32,
    ) -> CutsceneCameraPose {
        let eye = sanitize_vec3(base_eye_pc, [0.0, 1.7, 0.0]);
        let forward = normalize_or(base_forward_pc, [0.0, 0.0, 1.0]);
        let raw_up = normalize_or(base_up_pc, [0.0, 1.0, 0.0]);

        let right_candidate = cross(forward, raw_up);
        let right = if vec3_len_sq(right_candidate) > 1.0e-8 {
            normalize_or(right_candidate, [1.0, 0.0, 0.0])
        } else {
            let fallback_up = if forward[1].abs() < 0.9 {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            normalize_or(cross(forward, fallback_up), [1.0, 0.0, 0.0])
        };
        let ortho_up = normalize_or(cross(right, forward), [0.0, 1.0, 0.0]);

        let base_fov = if base_fov_rad.is_finite() && base_fov_rad > 0.0 {
            base_fov_rad.clamp(MIN_FOV_RADIANS, MAX_FOV_RADIANS)
        } else {
            DEFAULT_FOV_RADIANS
        };

        if !self.active {
            return CutsceneCameraPose {
                eye_pc: eye,
                forward_pc: forward,
                up_pc: ortho_up,
                vertical_fov_radians: base_fov,
            };
        }

        let t_sec = (self.elapsed_ms as f32) * 0.001;
        let dolly = (t_sec * 0.35).sin() * MAX_DOLLY_METERS;
        let yaw = (t_sec * 0.25).sin() * MAX_YAW_PAN_RADIANS;
        let fov_delta = (t_sec * 0.40).sin() * MAX_FOV_BREATH_RADIANS;

        let animated_eye = sanitize_vec3(
            [
                eye[0] + right[0] * dolly,
                eye[1] + right[1] * dolly,
                eye[2] + right[2] * dolly,
            ],
            eye,
        );

        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let animated_forward = normalize_or(
            [
                forward[0] * cos_yaw + right[0] * sin_yaw,
                forward[1] * cos_yaw + right[1] * sin_yaw,
                forward[2] * cos_yaw + right[2] * sin_yaw,
            ],
            forward,
        );

        let animated_fov = (base_fov + fov_delta).clamp(MIN_FOV_RADIANS, MAX_FOV_RADIANS);

        CutsceneCameraPose {
            eye_pc: animated_eye,
            forward_pc: animated_forward,
            up_pc: ortho_up,
            vertical_fov_radians: animated_fov,
        }
    }
}

fn vec3_is_finite(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn sanitize_vec3(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    if vec3_is_finite(v) {
        v
    } else {
        fallback
    }
}

fn vec3_len_sq(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

fn normalize_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    if !vec3_is_finite(v) {
        return fallback;
    }
    let len_sq = vec3_len_sq(v);
    if !len_sq.is_finite() || len_sq <= 1.0e-12 {
        return fallback;
    }
    let inv_len = len_sq.sqrt().recip();
    [v[0] * inv_len, v[1] * inv_len, v[2] * inv_len]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutscene_scene_detection_matches_expected_names() {
        assert!(is_cutscene_scene("intro"));
        assert!(is_cutscene_scene("INTRO"));
        assert!(is_cutscene_scene("intermezzo02"));
        assert!(is_cutscene_scene("Intermezzo04"));
        assert!(is_cutscene_scene("fmv intermezzo05"));
        assert!(is_cutscene_scene("FMV konec"));
        assert!(CutsceneTimelineState::is_cutscene_scene("intro"));

        assert!(!is_cutscene_scene("00menu"));
        assert!(!is_cutscene_scene("00MENU"));
        assert!(!is_cutscene_scene("mise01-ulice"));
        assert!(!is_cutscene_scene("freeride"));
    }

    #[test]
    fn timeline_for_scene_and_tick_behavior() {
        let mut gameplay = CutsceneTimelineState::for_scene("mise01-ulice");
        assert!(!gameplay.active);
        assert_eq!(gameplay.duration_ms, 0);
        gameplay.tick(500);
        assert_eq!(gameplay.elapsed_ms, 0);
        assert_eq!(gameplay.current_subtitle(), None);

        let mut intro = CutsceneTimelineState::for_scene("intro");
        assert!(intro.active);
        assert_eq!(intro.duration_ms, INTRO_DURATION_MS);
        intro.tick(2_500);
        assert_eq!(intro.elapsed_ms, 2_500);
        intro.tick(50_000);
        assert_eq!(intro.elapsed_ms, INTRO_DURATION_MS);
    }

    #[test]
    fn subtitles_progress_for_all_named_cutscenes_and_fallback() {
        let scenes = [
            "intro",
            "intermezzo02",
            "intermezzo03",
            "intermezzo04",
            "fmv intermezzo05",
            "fmv konec",
            "intermezzo99",
        ];

        for scene in scenes {
            let mut state = CutsceneTimelineState::for_scene(scene);
            let early = state.current_subtitle().expect("early subtitle");
            state.tick(10_000);
            let late = state.current_subtitle().expect("late subtitle");
            assert!(!early.is_empty());
            assert!(!late.is_empty());
            assert_ne!(early, late, "subtitle should advance for {scene}");
        }
    }

    #[test]
    fn animate_camera_is_smooth_bounded_and_finite_guarded() {
        let mut state = CutsceneTimelineState::for_scene("intermezzo02");
        let base_eye = [10.0, 2.0, -5.0];
        let base_fwd = [0.0, 0.0, 1.0];
        let base_up = [0.0, 1.0, 0.0];
        let base_fov = 1.0;

        let p0 = state.animate_camera(base_eye, base_fwd, base_up, base_fov);
        assert_eq!(p0.eye_pc, base_eye);
        assert!((p0.vertical_fov_radians - base_fov).abs() < 1.0e-6);

        state.tick(4_000);
        let p1 = state.animate_camera(base_eye, base_fwd, base_up, base_fov);
        assert_ne!(p1.eye_pc, base_eye);
        assert_ne!(p1.forward_pc, base_fwd);

        let dolly_dist = ((p1.eye_pc[0] - base_eye[0]).powi(2)
            + (p1.eye_pc[1] - base_eye[1]).powi(2)
            + (p1.eye_pc[2] - base_eye[2]).powi(2))
        .sqrt();
        assert!(dolly_dist <= MAX_DOLLY_METERS + 1.0e-4);

        let dot = (p1.forward_pc[0] * base_fwd[0]
            + p1.forward_pc[1] * base_fwd[1]
            + p1.forward_pc[2] * base_fwd[2])
            .clamp(-1.0, 1.0);
        assert!(dot.acos() <= MAX_YAW_PAN_RADIANS + 1.0e-4);
        assert!((p1.vertical_fov_radians - base_fov).abs() <= MAX_FOV_BREATH_RADIANS + 1.0e-4);

        let fwd_len = vec3_len_sq(p1.forward_pc).sqrt();
        let up_len = vec3_len_sq(p1.up_pc).sqrt();
        assert!((fwd_len - 1.0).abs() < 1.0e-5);
        assert!((up_len - 1.0).abs() < 1.0e-5);

        // Non-finite inputs must still produce a finite, valid pose.
        let guarded = state.animate_camera(
            [f32::NAN, f32::INFINITY, 0.0],
            [0.0, 0.0, 0.0],
            [f32::NEG_INFINITY, 1.0, 0.0],
            f32::NAN,
        );
        assert!(vec3_is_finite(guarded.eye_pc));
        assert!(vec3_is_finite(guarded.forward_pc));
        assert!(vec3_is_finite(guarded.up_pc));
        assert!(guarded.vertical_fov_radians.is_finite());
    }
}
