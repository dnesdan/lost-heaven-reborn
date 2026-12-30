//! Interactive Carcyclopedia showroom (`autosalon` / `GM_Carcyclopedia`) state,
//! database loading, turntable controls, and showroom orbit camera framing.
#![forbid(unsafe_code)]

use super::{vec3_is_finite, SceneCameraPose};
use lhr_engine::{
    car_database::CarDatabase,
    session_hud_overlay::{CarcyclopediaHudCard, HudTextLookup},
};
use winit::{event::MouseButton, keyboard::KeyCode};

/// Single car entry loaded from `tables/carindex.def` + `tables/carcyclopedia.def`.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarcyclopediaCard {
    pub car_index: u32,
    pub model_id: String,
    pub car_name: String,
    pub manufacturer_class: String,
    pub color_count: u32,
    pub description: String,
}

/// Interactive showroom state for `autosalon` / `GM_Carcyclopedia`.
#[derive(Clone, Debug)]
pub struct CarcyclopediaHostState {
    pub selected_index: usize,
    pub turntable_yaw: f32,
    pub zoom: f32,
    pub auto_rotate: bool,
    pub dragging: bool,
    pub last_cursor: Option<[f32; 2]>,
    pub entries: Vec<CarcyclopediaCard>,
}

/// Outcome of handling a keyboard or mouse input inside the Carcyclopedia showroom.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CarcyclopediaKeyOutcome {
    Consumed,
    ExitToMainMenu,
}

fn czech_manufacturer_label(mask: u32) -> &'static str {
    let idx = if mask == 0 { 0 } else { mask.trailing_zeros() };
    match idx {
        0 => "Bolt",
        1 => "Schubert",
        2 => "Lassiter",
        3 => "Falconer",
        4 => "Silver Fletcher",
        5 => "Bruno",
        6 => "Celeste",
        7 => "Thor",
        8 => "Trautenberg",
        9 => "Ulver",
        10 => "Wright",
        11 => "Guardian",
        12 => "Crusader",
        13 => "Brubaker",
        14 => "Carrozella",
        _ => "Lost Heaven Motorworks",
    }
}

fn czech_car_class_label(class_mask: u32) -> &'static str {
    if class_mask == 0 {
        return "Klasický automobil";
    }
    if (class_mask & 0x01) != 0 {
        "Lidový vůz"
    } else if (class_mask & 0x02) != 0 {
        "Rodinný sedan"
    } else if (class_mask & 0x04) != 0 {
        "Luxusní limuzína"
    } else if (class_mask & 0x08) != 0 {
        "Sportovní kupé"
    } else if (class_mask & 0x10) != 0 {
        "Závodní speciál"
    } else if (class_mask & 0x20) != 0 {
        "Užitkový vůz"
    } else if (class_mask & 0x40) != 0 {
        "Služební vůz"
    } else {
        "Speciální prototyp"
    }
}

impl CarcyclopediaHostState {
    fn decode_car_text(bytes: &[u8]) -> String {
        lhr_assets::decode_windows1250(bytes)
            .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
            .trim()
            .to_string()
    }

    pub fn load_for_installation(
        installation: Option<&lhr_assets::Installation>,
        text_db: Option<&lhr_assets::TextDb>,
    ) -> Self {
        let mut entries = Vec::new();
        if let Some(inst) = installation {
            let mut db = CarDatabase::new();
            let _ = db.init(|rel| {
                let normalized = rel.replace('\\', "/");
                inst.read_optional(&normalized).map_err(|e| format!("{e}"))
            });
            let _ = db.load_details(|rel| {
                let normalized = rel.replace('\\', "/");
                inst.read_optional(&normalized).map_err(|e| format!("{e}"))
            });

            let total = db.car_count();
            for idx in 0..total {
                let rec = db.get_car(idx);
                let id_str = String::from_utf8_lossy(rec.id_bytes()).trim().to_string();
                let raw_name = Self::decode_car_text(rec.name_bytes());
                if id_str.is_empty()
                    || id_str.eq_ignore_ascii_case("none")
                    || raw_name.starts_with("Spatny")
                {
                    continue;
                }
                let car_name = if raw_name.is_empty() {
                    id_str.clone()
                } else {
                    raw_name
                };
                let details = db.get_car_details(idx);
                let color_count = details.map_or(1, |d| d.num_colors.max(1));
                let mfg = czech_manufacturer_label(rec.manufacturer);
                let class_name = czech_car_class_label(rec.car_class);
                let manufacturer_class = format!("{mfg}  |  {class_name}");
                let description = details
                    .and_then(|d| (d.text_id != 0).then_some(d.text_id))
                    .and_then(|text_id| text_db.and_then(|t| t.lookup_hud_text(text_id)))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        let doors = rec.doors.max(2);
                        format!(
                            "Klasický vůz značky {mfg} z ulic Lost Heaven 30. let ({class_name}, {doors} dveře, {color_count} barevné varianty)."
                        )
                    });
                entries.push(CarcyclopediaCard {
                    car_index: idx,
                    model_id: id_str,
                    car_name,
                    manufacturer_class,
                    color_count,
                    description,
                });
            }
        }

        if entries.is_empty() {
            entries = vec![
                CarcyclopediaCard {
                    car_index: 1,
                    model_id: "fordttud".into(),
                    car_name: "Bolt Ace Tudor".into(),
                    manufacturer_class: "Bolt  |  Lidový vůz".into(),
                    color_count: 5,
                    description: "Kultovní dvoudveřový vůz konce dvacátých let. Jednoduchý, spolehlivý a všudypřítomný v ulicích Lost Heaven.".into(),
                },
                CarcyclopediaCard {
                    car_index: 2,
                    model_id: "schubert".into(),
                    car_name: "Schubert Six".into(),
                    manufacturer_class: "Schubert  |  Rodinný sedan".into(),
                    color_count: 4,
                    description: "Elegantní šestiválcový sedan oblíbený mezi taxikáři i obchodníky na Central Islandu.".into(),
                },
                CarcyclopediaCard {
                    car_index: 3,
                    model_id: "lassiter".into(),
                    car_name: "Lassiter V16 Phaeton".into(),
                    manufacturer_class: "Lassiter  |  Luxusní limuzína".into(),
                    color_count: 3,
                    description: "Prestižní šestnáctiválcový křižník s mohutným výkonem a ručně zpracovanou karoserií.".into(),
                },
            ];
        }

        Self {
            selected_index: 0,
            turntable_yaw: 0.55,
            zoom: 1.0,
            auto_rotate: true,
            dragging: false,
            last_cursor: None,
            entries,
        }
    }

    pub fn next_car(&mut self) {
        if !self.entries.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.entries.len();
        }
    }

    pub fn prev_car(&mut self) {
        if !self.entries.is_empty() {
            self.selected_index =
                (self.selected_index + self.entries.len() - 1) % self.entries.len();
        }
    }

    pub fn adjust_zoom(&mut self, delta: f32) {
        if delta.is_finite() {
            self.zoom = (self.zoom + delta).clamp(0.55, 1.85);
        }
    }

    pub fn toggle_auto_rotate(&mut self) {
        self.auto_rotate = !self.auto_rotate;
    }

    pub fn tick(&mut self, dt_ms: u32) {
        if self.auto_rotate && !self.dragging {
            let dt_s = (dt_ms as f32 * 0.001).clamp(0.0, 0.1);
            self.turntable_yaw =
                (self.turntable_yaw + dt_s * 0.42).rem_euclid(std::f32::consts::TAU);
        }
    }

    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        pressed: bool,
    ) -> CarcyclopediaKeyOutcome {
        match button {
            MouseButton::Left => {
                self.dragging = pressed;
                if pressed {
                    self.auto_rotate = false;
                }
                CarcyclopediaKeyOutcome::Consumed
            }
            MouseButton::Right if pressed => {
                self.dragging = false;
                self.last_cursor = None;
                CarcyclopediaKeyOutcome::ExitToMainMenu
            }
            _ => CarcyclopediaKeyOutcome::Consumed,
        }
    }

    pub fn handle_cursor_moved(&mut self, pos: [f32; 2]) -> bool {
        if !pos[0].is_finite() || !pos[1].is_finite() {
            return false;
        }
        let prev = self.last_cursor.replace(pos);
        if !self.dragging {
            return false;
        }
        let Some(prev) = prev else {
            return false;
        };
        let dx = pos[0] - prev[0];
        if !dx.is_finite() || dx == 0.0 {
            return false;
        }
        self.turntable_yaw = (self.turntable_yaw + dx * 0.008).rem_euclid(std::f32::consts::TAU);
        true
    }

    pub fn handle_mouse_wheel(&mut self, delta_y: f32) -> bool {
        if !delta_y.is_finite() || delta_y == 0.0 {
            return false;
        }
        let zoom_delta = (-delta_y * 0.08).clamp(-0.25, 0.25);
        self.adjust_zoom(zoom_delta);
        true
    }

    pub(super) fn handle_key(&mut self, code: KeyCode) -> Option<CarcyclopediaKeyOutcome> {
        match code {
            KeyCode::ArrowLeft | KeyCode::KeyA => {
                self.prev_car();
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::ArrowRight | KeyCode::KeyD => {
                self.next_car();
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::ArrowUp => {
                self.adjust_zoom(-0.12);
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::ArrowDown => {
                self.adjust_zoom(0.12);
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::KeyR => {
                self.toggle_auto_rotate();
                Some(CarcyclopediaKeyOutcome::Consumed)
            }
            KeyCode::Escape => Some(CarcyclopediaKeyOutcome::ExitToMainMenu),
            _ => None,
        }
    }

    pub fn selected_card(&self) -> Option<&CarcyclopediaCard> {
        self.entries.get(
            self.selected_index
                .min(self.entries.len().saturating_sub(1)),
        )
    }

    pub fn to_hud_card(&self) -> CarcyclopediaHudCard {
        let total = self.entries.len().max(1);
        let idx = self.selected_index.min(total - 1);
        let entry = &self.entries[idx];
        let description_lines = entry
            .description
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        CarcyclopediaHudCard {
            car_name: entry.car_name.clone(),
            manufacturer_class: entry.manufacturer_class.clone(),
            index_label: format!("{} / {}", idx + 1, total),
            color_count: entry.color_count,
            description_lines,
            auto_rotate: self.auto_rotate,
            footer_hint:
                "Šipky / A-D: Vůz  |  LMB tažení: Otáčení  |  Kolečko: Zoom  |  R: Auto-rotace  |  Esc / RMB: Zpět"
                    .to_string(),
        }
    }

    /// Compute a smooth finite showroom camera pose strictly inside the
    /// `autosalon` showroom walls, anchored to `"NGon02"` + `[0.0, 0.90, 0.0]`
    /// and derived from `"autosalon2"` / `"autosalon"` camera height & radius,
    /// with a gentle rightward look-at shift so the 3D car sits centered in
    /// the left 60% of the viewport without left-edge cropping while keeping
    /// the showroom background and mirror cleanly visible.
    pub(super) fn compute_orbit_camera_pose(
        &self,
        turntable_anchor_pc: Option<[f32; 3]>,
        showroom_camera_pc: Option<[f32; 3]>,
        fallback_camera: Option<&SceneCameraPose>,
    ) -> SceneCameraPose {
        let turntable_pc = turntable_anchor_pc
            .filter(|p| vec3_is_finite(*p))
            .unwrap_or([0.0, 0.0, 0.0]);
        let car_target_pc =
            glam::Vec3::new(turntable_pc[0], turntable_pc[1] + 0.90, turntable_pc[2]);

        let zoom = if self.zoom.is_finite() {
            self.zoom.clamp(0.55, 1.85)
        } else {
            1.0
        };

        let ref_cam_pc = showroom_camera_pc
            .filter(|p| vec3_is_finite(*p))
            .or_else(|| {
                fallback_camera
                    .map(|cam| cam.eye_pc)
                    .filter(|p| vec3_is_finite(*p))
            });

        let (base_azimuth, base_radius, base_height) = if let Some(cam) = ref_cam_pc {
            let dx = cam[0] - turntable_pc[0];
            let dz = cam[2] - turntable_pc[2];
            let horiz = dx.hypot(dz);
            let az = if horiz.is_finite() && horiz > 0.25 {
                dx.atan2(dz)
            } else {
                0.55
            };
            let radius = if horiz.is_finite() && horiz > 1.0 {
                horiz.clamp(7.0, 7.9)
            } else {
                7.5
            };
            let rel_y = cam[1] - turntable_pc[1];
            let height = if rel_y.is_finite() && rel_y > 0.5 {
                rel_y.clamp(1.85, 2.30)
            } else {
                2.05
            };
            (az, radius, height)
        } else {
            (0.55_f32, 7.5_f32, 2.05_f32)
        };

        let (sin_az, cos_az) = base_azimuth.sin_cos();
        let horiz_r = (base_radius * zoom).clamp(4.2, 8.0);
        let eye_rel_y = (base_height * (0.85 + 0.15 * zoom)).clamp(1.70, 2.45);
        let mut offset = glam::Vec3::new(sin_az * horiz_r, eye_rel_y, cos_az * horiz_r);
        let dist = offset.length();
        if dist > 8.2 {
            offset *= 8.2 / dist;
        } else if dist < 4.2 {
            offset *= 4.2 / dist.max(1e-4);
        }

        let eye_pc_vec = glam::Vec3::from_array(turntable_pc) + offset;
        let raw_fwd_pc = (car_target_pc - eye_pc_vec)
            .try_normalize()
            .unwrap_or(glam::Vec3::Z);
        // PC LH space (+Y up, +Z forward; GPU negates Z): screen-right in PC space is Y.cross(fwd).
        let right_pc = glam::Vec3::Y
            .cross(raw_fwd_pc)
            .try_normalize()
            .unwrap_or(glam::Vec3::X);
        let right_shift_m = (offset.length() * 0.14).clamp(0.65, 1.25);
        let framed_target_pc = car_target_pc + right_pc * right_shift_m;
        let fwd_pc = (framed_target_pc - eye_pc_vec)
            .try_normalize()
            .unwrap_or(raw_fwd_pc);

        SceneCameraPose {
            frame_name: if ref_cam_pc.is_some() {
                "carcyclopedia_turntable".into()
            } else {
                "carcyclopedia_turntable_fallback".into()
            },
            eye_pc: eye_pc_vec.to_array(),
            forward_pc: fwd_pc.to_array(),
            up_pc: [0.0, 1.0, 0.0],
            vertical_fov_radians: 48.0_f32.to_radians(),
            near: 0.1,
            far: 400.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carcyclopedia_mouse_drag_orbit_wheel_zoom_and_right_click_exit() {
        let mut state = CarcyclopediaHostState::load_for_installation(None, None);
        assert!(!state.dragging);
        assert!(state.last_cursor.is_none());
        assert!(state.auto_rotate);

        // Left press starts dragging and pauses auto-rotate.
        assert_eq!(
            state.handle_mouse_button(MouseButton::Left, true),
            CarcyclopediaKeyOutcome::Consumed
        );
        assert!(state.dragging);
        assert!(!state.auto_rotate);

        // First move seeds last_cursor; second move orbits smoothly by dx * 0.008.
        let initial_yaw = state.turntable_yaw;
        assert!(!state.handle_cursor_moved([200.0, 300.0]));
        assert!(state.handle_cursor_moved([250.0, 300.0]));
        let expected_yaw = (initial_yaw + 50.0 * 0.008).rem_euclid(std::f32::consts::TAU);
        assert!((state.turntable_yaw - expected_yaw).abs() < 1e-5);

        // Releasing left button stops dragging; further cursor movement does not orbit.
        assert_eq!(
            state.handle_mouse_button(MouseButton::Left, false),
            CarcyclopediaKeyOutcome::Consumed
        );
        assert!(!state.dragging);
        let yaw_after_release = state.turntable_yaw;
        assert!(!state.handle_cursor_moved([320.0, 300.0]));
        assert!((state.turntable_yaw - yaw_after_release).abs() < 1e-6);

        // Mouse wheel zooms smoothly and clamps within [0.55, 1.85].
        assert!(!state.handle_mouse_wheel(0.0));
        assert!(!state.handle_mouse_wheel(f32::NAN));
        let zoom_before = state.zoom;
        assert!(state.handle_mouse_wheel(1.0));
        assert!(state.zoom < zoom_before);
        for _ in 0..20 {
            assert!(state.handle_mouse_wheel(10.0));
        }
        assert!((state.zoom - 0.55).abs() < 1e-5);
        for _ in 0..20 {
            assert!(state.handle_mouse_wheel(-10.0));
        }
        assert!((state.zoom - 1.85).abs() < 1e-5);

        // Right-click release is ignored; right-click press exits to main menu.
        assert_eq!(
            state.handle_mouse_button(MouseButton::Right, false),
            CarcyclopediaKeyOutcome::Consumed
        );
        assert_eq!(
            state.handle_mouse_button(MouseButton::Right, true),
            CarcyclopediaKeyOutcome::ExitToMainMenu
        );
    }
}
