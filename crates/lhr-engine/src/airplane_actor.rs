//! `C_airplane` actor ports for the original PC lifecycle.
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! Reference: mafia-re c894500 `game/vehicles/C_airplane.h` (vtable VA
//! 0x623318, 0x3f0-byte object) and `game/vehicles/C_airplane.cpp`:
//! - `C_airplane::Start` (GAME RVA 0xc610 / VA 0x40c610, `C_airplane.cpp:534-572`)
//! - `C_airplane::Start2` (GAME RVA 0xc7f0 / VA 0x40c7f0, `C_airplane.cpp:575-582`)
//! - `C_airplane::IsDestroyed` (GAME RVA 0xd6c0 / VA 0x40d6c0, `C_airplane.cpp:769-774`)
//! - `C_airplane::SaveGameGetSize` (GAME RVA 0xd6f0 / VA 0x40d6f0, `C_airplane.cpp:777-780`)
//! - `C_airplane::ChangeState` (GAME RVA 0xdce0 / VA 0x40dce0, `C_airplane.cpp:893-925`)
//! - `C_airplane::ShowDamageIndicator` (GAME RVA 0xddd0 / VA 0x40ddd0, `C_airplane.cpp:928-938`)
//! - `C_airplane::GetMaterialID` (GAME RVA 0xdf30 / VA 0x40df30, `C_airplane.cpp:941-944`)

#![forbid(unsafe_code)]

use crate::native_transform::SQuat;

/// `C_airplane::state`: inactive / flight ended (`C_airplane.h:12`).
pub const AIRPLANE_STATE_NONE: i32 = 0;
/// `C_airplane::state`: standing / taxiing with idling engines (`C_airplane.h:13`).
pub const AIRPLANE_STATE_STANDING: i32 = 1;
/// `C_airplane::state`: flying (`C_airplane.h:14`).
pub const AIRPLANE_STATE_FLYING: i32 = 2;

/// Number of airplane engine sound slots (`C_airplane.h:23`).
pub const AIRPLANE_SOUNDS: usize = 3;
/// Number of airplane OBB collision parts `"Dummy01"`..`"Dummy04"` (`C_airplane.h:24`).
pub const AIRPLANE_PARTS: usize = 4;

/// `C_airplane::E_AIRPLANE_SOUND::AIRPLANE_SOUND_IDLE` (`C_airplane.h:61`).
pub const AIRPLANE_SOUND_IDLE: usize = 0;
/// `C_airplane::E_AIRPLANE_SOUND::AIRPLANE_SOUND_TAKEOFF` (`C_airplane.h:62`).
pub const AIRPLANE_SOUND_TAKEOFF: usize = 1;
/// `C_airplane::E_AIRPLANE_SOUND::AIRPLANE_SOUND_FLIGHT` (`C_airplane.h:63`).
pub const AIRPLANE_SOUND_FLIGHT: usize = 2;

/// `ACTSTATE_ACTIVE` (`C_actor.h:66`).
pub const AIRPLANE_ACTSTATE_ACTIVE: i32 = 0;
/// `ACTSTATE_NONE` (`C_actor.h:68`).
pub const AIRPLANE_ACTSTATE_NONE: i32 = 2;

/// `WEBF_ONEWAY` (`game/ai/pathweb.h:29`).
pub const AIRPLANE_WEBF_ONEWAY: u32 = 0x80;

/// `INDF_REFULLING` HUD indicator flag (`game/ui/g_indicators.h:58`).
pub const AIRPLANE_INDF_REFULLING: u32 = 0x40000;

/// Extra save-game bytes written by `C_airplane` past the base `C_actor`
/// payload (`sizeof(S_airplane_savegame)` = 0x7c = 124, `C_airplane.h:28-47`).
pub const AIRPLANE_SAVE_GAME_EXTRA: i32 = 124;

/// Material index returned by `C_airplane::GetMaterialID`: `MAT_METAL_STRUCTURE`
/// (`game/g_material.h:13`).
pub const AIRPLANE_MATERIAL_ID: i32 = 0x13;

/// `C_airplane::Start` entry, GAME RVA 0xc610 (VA 0x40c610).
pub const AIRPLANE_START_ENTRY: u32 = 0x40c610;
/// `C_airplane::Start2` entry, GAME RVA 0xc7f0 (VA 0x40c7f0).
pub const AIRPLANE_START2_ENTRY: u32 = 0x40c7f0;
/// `C_airplane::IsDestroyed` entry, GAME RVA 0xd6c0 (VA 0x40d6c0).
pub const AIRPLANE_IS_DESTROYED_ENTRY: u32 = 0x40d6c0;
/// `C_airplane::SaveGameGetSize` entry, GAME RVA 0xd6f0 (VA 0x40d6f0).
pub const AIRPLANE_SAVE_GAME_GET_SIZE_ENTRY: u32 = 0x40d6f0;
/// `C_airplane::ChangeState` entry, GAME RVA 0xdce0 (VA 0x40dce0).
pub const AIRPLANE_CHANGE_STATE_ENTRY: u32 = 0x40dce0;
/// `C_airplane::ShowDamageIndicator` entry, GAME RVA 0xddd0 (VA 0x40ddd0).
pub const AIRPLANE_SHOW_DAMAGE_INDICATOR_ENTRY: u32 = 0x40ddd0;
/// `C_airplane::GetMaterialID` entry, GAME RVA 0xdf30 (VA 0x40df30).
pub const AIRPLANE_GET_MATERIAL_ID_ENTRY: u32 = 0x40df30;

/// The two engine energies read by `C_airplane::IsDestroyed` (mafia-re c894500
/// `game/vehicles/C_airplane.h:173-174`: `engine_energy_left` at +0x1c8,
/// `engine_energy_right` at +0x1cc).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirplaneEngines {
    /// Left engine energy (`engine_energy_left` +0x1c8).
    pub energy_1: f32,
    /// Right engine energy (`engine_energy_right` +0x1cc).
    pub energy_2: f32,
}

impl AirplaneEngines {
    pub const fn new(energy_1: f32, energy_2: f32) -> Self {
        Self { energy_1, energy_2 }
    }
}

/// One outgoing connection of a path-web node examined by `C_airplane::Start`
/// (`C_airplane.cpp:549-553`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirplaneWebConnection {
    pub target_node_index: usize,
    pub flags: u32,
}

/// Opaque handle to a dynamic collision object owned by `C_airplane`.
pub type AirplaneCollId = u32;
/// Opaque handle to an `I3D_sound` owned by `C_airplane`.
pub type AirplaneSoundId = u32;

/// Typed runtime state for `C_airplane` members touched by `Start`, `Start2`,
/// `ChangeState`, `ShowDamageIndicator`, `IsDestroyed`, and `PlaySound`
/// (mafia-re c894500 `game/vehicles/C_airplane.h:122-181`).
#[derive(Clone, Debug, PartialEq)]
pub struct AirplaneState {
    /// Base `C_actor::act_state`.
    pub act_state: i32,
    /// Base `C_actor::pos`.
    pub pos: [f32; 3],
    /// +0xa8 `max_energy` (400.0 from constructor).
    pub max_energy: f32,
    /// +0xb4 `state` (`AIRPLANE_STATE_*`).
    pub state: i32,
    /// +0xb8 `speed` (m/s).
    pub speed: f32,
    /// +0xd0 `rot`.
    pub rot: SQuat,
    /// +0xf0 `rot_from`.
    pub rot_from: SQuat,
    /// +0x110 `node` index into the mission web path.
    pub node: Option<usize>,
    /// +0x114 `prev_node` index into the mission web path.
    pub prev_node: Option<usize>,
    /// +0x14c `sounds[AIRPLANE_SOUNDS]`.
    pub sounds: [Option<AirplaneSoundId>; AIRPLANE_SOUNDS],
    /// +0x158 `sound_old` (-1 for none).
    pub sound_old: i32,
    /// +0x15c `sound_new` (-1 for none).
    pub sound_new: i32,
    /// +0x160 `sound_old_volume`.
    pub sound_old_volume: f32,
    /// +0x164 `sound_new_volume`.
    pub sound_new_volume: f32,
    /// +0x168 `show_on_vrt`.
    pub show_on_vrt: bool,
    /// +0x169 `show_vrt`.
    pub show_vrt: bool,
    /// +0x16a `show_damage`.
    pub show_damage: bool,
    /// +0x16c `coll_engine_left`.
    pub coll_engine_left: Option<AirplaneCollId>,
    /// +0x170 `coll_engine_right`.
    pub coll_engine_right: Option<AirplaneCollId>,
    /// +0x174 `coll_parts[AIRPLANE_PARTS]`.
    pub coll_parts: [Option<AirplaneCollId>; AIRPLANE_PARTS],
    /// +0x1c4 `start_node_id` (666 from constructor).
    pub start_node_id: i32,
    /// +0x1c8/+0x1cc engine energies.
    pub engines: AirplaneEngines,
    /// +0x1d0 `smoke_particle_left` (-1 for none).
    pub smoke_particle_left: i32,
    /// +0x1d4 `smoke_particle_right` (-1 for none).
    pub smoke_particle_right: i32,
}

impl Default for AirplaneState {
    fn default() -> Self {
        Self::new()
    }
}

impl AirplaneState {
    /// Constructor defaults matching `C_airplane::C_airplane`
    /// (`game/vehicles/C_airplane.cpp:25-66`).
    pub const fn new() -> Self {
        Self {
            act_state: AIRPLANE_ACTSTATE_ACTIVE,
            pos: [0.0, 0.0, 0.0],
            max_energy: 400.0,
            state: AIRPLANE_STATE_NONE,
            speed: 0.0,
            rot: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            rot_from: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            node: None,
            prev_node: None,
            sounds: [None; AIRPLANE_SOUNDS],
            sound_old: -1,
            sound_new: -1,
            sound_old_volume: 0.0,
            sound_new_volume: 0.0,
            show_on_vrt: false,
            show_vrt: false,
            show_damage: false,
            coll_engine_left: None,
            coll_engine_right: None,
            coll_parts: [None; AIRPLANE_PARTS],
            start_node_id: 666,
            engines: AirplaneEngines::new(400.0, 400.0),
            smoke_particle_left: -1,
            smoke_particle_right: -1,
        }
    }

    /// `C_airplane::PlaySound` (`C_airplane.cpp:845-859`): crossfades to
    /// `sound` when it is in range and differs from `sound_new`.
    pub fn play_sound(&mut self, sound: usize, backend: &mut impl AirplaneBackend) {
        if sound < AIRPLANE_SOUNDS && (sound as i32) != self.sound_new {
            self.sound_old = self.sound_new;
            self.sound_old_volume = self.sound_new_volume;
            self.sound_new = sound as i32;
            self.sound_new_volume = 0.0;
            if let Some(sound_id) = self.sounds[sound] {
                backend.sound_set_volume(sound_id, 0.0);
                backend.sound_set_on(sound_id, true, true);
            }
        }
    }
}

/// World/HUD/sound/collision boundary for `C_airplane` methods.
pub trait AirplaneBackend {
    /// Native `C_actor::SetActState(act_state)`.
    fn set_act_state(&mut self, act_state: i32);
    /// Native `act_mission->web_path->FindNodeID(node_id)`.
    fn find_web_node_id(&self, node_id: u32) -> Option<usize>;
    /// Native `web_path->nodes[index].GetPos()`.
    fn web_node_pos(&self, index: usize) -> [f32; 3];
    /// Outgoing connections of `web_path->nodes[index]`.
    fn web_node_conns(&self, index: usize) -> &[AirplaneWebConnection];
    /// Native `frame->SetOn(on)`.
    fn set_frame_on(&mut self, on: bool);
    /// Native `sounds[idx]->SetVolume(volume)`.
    fn sound_set_volume(&mut self, sound: AirplaneSoundId, volume: f32);
    /// Native `sounds[idx]->SetOn(on, reset)`.
    fn sound_set_on(&mut self, sound: AirplaneSoundId, on: bool, reset: bool);
    /// Native `primary_sector->DeleteSound(sound); sound->Release();`
    /// (`C_airplane::ReleaseSounds`, `C_airplane.cpp:755-766`).
    fn release_sound(&mut self, sound: AirplaneSoundId);
    /// Native `gifCollision.DynErase(coll); delete coll;`.
    fn dyn_erase_and_delete(&mut self, coll: AirplaneCollId);
    /// Native `act_mission->GetEffects()->DestroyParticle(id)`.
    fn destroy_particle(&mut self, particle_id: i32);
    /// Native `mafiaIndicators.RefullingIndicatorSetValue(value)`.
    fn set_refulling_indicator_value(&mut self, value: f32);
    /// Native `mafiaIndicators.show_flags |= flag` / `&= ~flag`.
    fn set_indicator_flag(&mut self, flag: u32, on: bool);
}

/// Original `C_airplane::SaveGameGetSize`, GAME RVA 0xd6f0 (VA 0x40d6f0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:777-780`): returns
/// `C_actor::SaveGameGetSize() + sizeof(S_airplane_savegame)` (`base_size + 124`).
/// 32-bit wrapping matches the native `int` addition.
pub fn airplane_save_game_size(base_size: i32) -> i32 {
    base_size.wrapping_add(AIRPLANE_SAVE_GAME_EXTRA)
}

/// Original `C_airplane::GetMaterialID`, GAME RVA 0xdf30 (VA 0x40df30;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:941-944`): returns
/// `MAT_METAL_STRUCTURE` (`0x13`) and ignores the frame argument.
pub fn airplane_material_id() -> i32 {
    AIRPLANE_MATERIAL_ID
}

/// Original `C_airplane::IsDestroyed`, GAME RVA 0xd6c0 (VA 0x40d6c0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:769-774`): true when both
/// engine energies are below `0.01`, checking `engine_energy_right` (+0x1cc)
/// first and `engine_energy_left` (+0x1c8) second. Each `f32` is promoted to
/// `f64` for the comparison, matching the native float-against-double literal
/// comparison.
pub fn airplane_is_destroyed(engines: &AirplaneEngines) -> bool {
    f64::from(engines.energy_2) < 0.01 && f64::from(engines.energy_1) < 0.01
}

/// Original `C_airplane::Start`, GAME RVA 0xc610 (VA 0x40c610;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:534-572`):
///
/// 1. Activates the actor (`SetActState(ACTSTATE_ACTIVE)`) and records
///    `start_node_id = node_id as i32`.
/// 2. Looks up `node_id` in the mission path web (`FindNodeID`); returns early
///    when not found.
/// 3. Stores `speed = new_speed`, `node = Some(index)`, `prev_node = None`,
///    and turns the frame on (`frame->SetOn(true)`).
/// 4. When `speed > 0.0`:
///    - Moves `pos` to `node->GetPos()`.
///    - Scans `node`'s connections from highest index down to 0 for a
///      non-`WEBF_ONEWAY` connection (native `C_airplane.cpp:554` has an
///      inverted `if (!next)` guard that would dereference a null `next` if no
///      non-oneway connection existed and skips `rot.SetDir` when `next` is
///      found; safe Rust never dereferences null and preserves the native
///      non-null skip behavior).
///    - Switches to running propellers (`show_on_vrt = true`, `show_vrt = false`),
///      plays `AIRPLANE_SOUND_TAKEOFF`, and enters `AIRPLANE_STATE_FLYING`.
/// 5. Otherwise (`speed <= 0.0`):
///    - Switches to standing propellers (`show_on_vrt = false`, `show_vrt = true`),
///      plays `AIRPLANE_SOUND_IDLE`, and enters `AIRPLANE_STATE_STANDING`.
pub fn airplane_start(
    airplane: &mut AirplaneState,
    node_id: u32,
    new_speed: f32,
    backend: &mut impl AirplaneBackend,
) {
    airplane.act_state = AIRPLANE_ACTSTATE_ACTIVE;
    backend.set_act_state(AIRPLANE_ACTSTATE_ACTIVE);
    airplane.start_node_id = node_id as i32;
    let index = match backend.find_web_node_id(node_id) {
        Some(index) => index,
        None => return,
    };
    airplane.speed = new_speed;
    airplane.node = Some(index);
    airplane.prev_node = None;
    backend.set_frame_on(true);
    if airplane.speed > 0.0 {
        airplane.pos = backend.web_node_pos(index);
        let mut _next: Option<usize> = None;
        for conn in backend.web_node_conns(index).iter().rev() {
            if (conn.flags & AIRPLANE_WEBF_ONEWAY) == 0 {
                _next = Some(conn.target_node_index);
            }
        }
        // Native `if (!next)` at C_airplane.cpp:554 skips orientation when a
        // valid connection exists and would fault on null when none exists;
        // safe Rust avoids the null dereference without altering valid cases.
        airplane.show_on_vrt = true;
        airplane.show_vrt = false;
        airplane.play_sound(AIRPLANE_SOUND_TAKEOFF, backend);
        airplane.state = AIRPLANE_STATE_FLYING;
    } else {
        airplane.show_on_vrt = false;
        airplane.show_vrt = true;
        airplane.play_sound(AIRPLANE_SOUND_IDLE, backend);
        airplane.state = AIRPLANE_STATE_STANDING;
    }
}

/// Original `C_airplane::Start2`, GAME RVA 0xc7f0 (VA 0x40c7f0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:575-582`):
/// puts a plane that is not already in `AIRPLANE_STATE_FLYING` into flight and
/// starts `AIRPLANE_SOUND_TAKEOFF`.
pub fn airplane_start2(airplane: &mut AirplaneState, backend: &mut impl AirplaneBackend) {
    if airplane.state != AIRPLANE_STATE_FLYING {
        airplane.state = AIRPLANE_STATE_FLYING;
        airplane.play_sound(AIRPLANE_SOUND_TAKEOFF, backend);
    }
}

/// Original `C_airplane::ShowDamageIndicator`, GAME RVA 0xddd0 (VA 0x40ddd0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:928-938`):
/// records `show_damage = show`; when true, updates the refueling/damage bar to
/// `(engine_energy_left + engine_energy_right) / (2 * max_energy)` and sets
/// `INDF_REFULLING`; when false, clears `INDF_REFULLING`.
pub fn airplane_show_damage_indicator(
    airplane: &mut AirplaneState,
    show: bool,
    backend: &mut impl AirplaneBackend,
) {
    airplane.show_damage = show;
    if show {
        let ratio = if airplane.max_energy > 0.0 {
            (airplane.engines.energy_1 + airplane.engines.energy_2) / (2.0 * airplane.max_energy)
        } else {
            0.0
        };
        backend.set_refulling_indicator_value(ratio);
        backend.set_indicator_flag(AIRPLANE_INDF_REFULLING, true);
    } else {
        backend.set_indicator_flag(AIRPLANE_INDF_REFULLING, false);
    }
}

/// Original `C_airplane::ChangeState`, GAME RVA 0xdce0 (VA 0x40dce0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:893-925`):
/// when `act_state == ACTSTATE_NONE`, hides the damage indicator, erases and
/// deletes `coll_engine_left`, `coll_engine_right`, and each live `coll_parts[i]`,
/// releases all live engine sounds (`ReleaseSounds`), and destroys live smoke
/// particles (`smoke_particle_left`, `smoke_particle_right` when `!= -1`).
pub fn airplane_change_state(airplane: &mut AirplaneState, backend: &mut impl AirplaneBackend) {
    if airplane.act_state != AIRPLANE_ACTSTATE_NONE {
        return;
    }
    airplane_show_damage_indicator(airplane, false, backend);
    if let Some(coll) = airplane.coll_engine_left.take() {
        backend.dyn_erase_and_delete(coll);
    }
    if let Some(coll) = airplane.coll_engine_right.take() {
        backend.dyn_erase_and_delete(coll);
    }
    for slot in &mut airplane.coll_parts {
        if let Some(coll) = slot.take() {
            backend.dyn_erase_and_delete(coll);
        }
    }
    for slot in &mut airplane.sounds {
        if let Some(sound) = slot.take() {
            backend.release_sound(sound);
        }
    }
    if airplane.smoke_particle_left != -1 {
        backend.destroy_particle(airplane.smoke_particle_left);
    }
    if airplane.smoke_particle_right != -1 {
        backend.destroy_particle(airplane.smoke_particle_right);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestNode {
        id: u32,
        pos: [f32; 3],
        conns: Vec<AirplaneWebConnection>,
    }

    #[derive(Default)]
    struct MockAirplaneBackend {
        nodes: Vec<TestNode>,
        events: Vec<String>,
        indicator_flags: u32,
        last_indicator_value: Option<f32>,
    }

    impl AirplaneBackend for MockAirplaneBackend {
        fn set_act_state(&mut self, act_state: i32) {
            self.events.push(format!("act_state:{act_state}"));
        }

        fn find_web_node_id(&self, node_id: u32) -> Option<usize> {
            self.nodes.iter().position(|n| n.id == node_id)
        }

        fn web_node_pos(&self, index: usize) -> [f32; 3] {
            self.nodes[index].pos
        }

        fn web_node_conns(&self, index: usize) -> &[AirplaneWebConnection] {
            &self.nodes[index].conns
        }

        fn set_frame_on(&mut self, on: bool) {
            self.events.push(format!("frame_on:{on}"));
        }

        fn sound_set_volume(&mut self, sound: AirplaneSoundId, volume: f32) {
            self.events.push(format!("snd_vol:{sound}:{volume}"));
        }

        fn sound_set_on(&mut self, sound: AirplaneSoundId, on: bool, reset: bool) {
            self.events.push(format!("snd_on:{sound}:{on}:{reset}"));
        }

        fn release_sound(&mut self, sound: AirplaneSoundId) {
            self.events.push(format!("release_snd:{sound}"));
        }

        fn dyn_erase_and_delete(&mut self, coll: AirplaneCollId) {
            self.events.push(format!("erase_coll:{coll}"));
        }

        fn destroy_particle(&mut self, particle_id: i32) {
            self.events.push(format!("destroy_particle:{particle_id}"));
        }

        fn set_refulling_indicator_value(&mut self, value: f32) {
            self.last_indicator_value = Some(value);
            self.events.push(format!("ind_val:{value}"));
        }

        fn set_indicator_flag(&mut self, flag: u32, on: bool) {
            if on {
                self.indicator_flags |= flag;
            } else {
                self.indicator_flags &= !flag;
            }
            self.events.push(format!("ind_flag:{flag:#x}:{on}"));
        }
    }

    #[test]
    fn rva_d6c0_is_destroyed_needs_both_engines_spent() {
        // C_airplane::IsDestroyed GAME RVA 0xd6c0 (VA 0x40d6c0).
        assert_eq!(AIRPLANE_IS_DESTROYED_ENTRY, 0x40d6c0);
        assert!(airplane_is_destroyed(&AirplaneEngines::new(0.0, 0.0)));
        assert!(airplane_is_destroyed(&AirplaneEngines::new(0.009, 0.009)));
        assert!(airplane_is_destroyed(&AirplaneEngines::new(-1.0, 0.0)));
        assert!(!airplane_is_destroyed(&AirplaneEngines::new(0.02, 0.0)));
        assert!(!airplane_is_destroyed(&AirplaneEngines::new(0.0, 0.5)));
        assert!(!airplane_is_destroyed(&AirplaneEngines::new(1.0, 1.0)));
    }

    #[test]
    fn rva_d6f0_save_game_size_adds_124() {
        // C_airplane::SaveGameGetSize GAME RVA 0xd6f0 (VA 0x40d6f0).
        assert_eq!(AIRPLANE_SAVE_GAME_GET_SIZE_ENTRY, 0x40d6f0);
        assert_eq!(AIRPLANE_SAVE_GAME_EXTRA, 124);
        assert_eq!(airplane_save_game_size(0), 124);
        assert_eq!(airplane_save_game_size(100), 224);
        assert_eq!(
            airplane_save_game_size(i32::MAX),
            i32::MIN.wrapping_add(123)
        );
    }

    #[test]
    fn rva_df30_get_material_id_returns_metal_structure() {
        // C_airplane::GetMaterialID GAME RVA 0xdf30 (VA 0x40df30).
        assert_eq!(AIRPLANE_GET_MATERIAL_ID_ENTRY, 0x40df30);
        assert_eq!(AIRPLANE_MATERIAL_ID, 0x13);
        assert_eq!(airplane_material_id(), 0x13);
    }

    #[test]
    fn rva_c610_start_handles_missing_standing_and_flying_nodes() {
        // C_airplane::Start GAME RVA 0xc610 (VA 0x40c610), mafia-re c894500
        // game/vehicles/C_airplane.cpp:534-572.
        assert_eq!(AIRPLANE_START_ENTRY, 0x40c610);
        let mut backend = MockAirplaneBackend {
            nodes: vec![
                TestNode {
                    id: 10,
                    pos: [100.0, 20.0, -50.0],
                    conns: vec![AirplaneWebConnection {
                        target_node_index: 1,
                        flags: 0,
                    }],
                },
                TestNode {
                    id: 11,
                    pos: [120.0, 20.0, -50.0],
                    conns: vec![],
                },
            ],
            ..Default::default()
        };

        // Missing node still activates actor and records start_node_id, then returns.
        let mut plane = AirplaneState::new();
        plane.sounds = [Some(100), Some(101), Some(102)];
        plane.prev_node = Some(99);
        airplane_start(&mut plane, 777, 25.0, &mut backend);
        assert_eq!(plane.act_state, AIRPLANE_ACTSTATE_ACTIVE);
        assert_eq!(plane.start_node_id, 777);
        assert_eq!(plane.node, None);
        assert_eq!(plane.prev_node, Some(99));
        assert_eq!(plane.state, AIRPLANE_STATE_NONE);
        assert_eq!(backend.events, vec!["act_state:0"]);

        // Non-positive speed enters STANDING and plays IDLE.
        backend.events.clear();
        airplane_start(&mut plane, 10, 0.0, &mut backend);
        assert_eq!(plane.node, Some(0));
        assert_eq!(plane.prev_node, None);
        assert_eq!(plane.speed, 0.0);
        assert!(!plane.show_on_vrt);
        assert!(plane.show_vrt);
        assert_eq!(plane.state, AIRPLANE_STATE_STANDING);
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_IDLE as i32);
        assert_eq!(
            backend.events,
            vec![
                "act_state:0",
                "frame_on:true",
                "snd_vol:100:0",
                "snd_on:100:true:true"
            ]
        );

        // Positive speed moves pos to node, enables on_vrt, plays TAKEOFF, enters FLYING.
        backend.events.clear();
        plane.sound_new_volume = 0.75;
        airplane_start(&mut plane, 10, 30.0, &mut backend);
        assert_eq!(plane.pos, [100.0, 20.0, -50.0]);
        assert_eq!(plane.speed, 30.0);
        assert!(plane.show_on_vrt);
        assert!(!plane.show_vrt);
        assert_eq!(plane.state, AIRPLANE_STATE_FLYING);
        assert_eq!(plane.sound_old, AIRPLANE_SOUND_IDLE as i32);
        assert_eq!(plane.sound_old_volume, 0.75);
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_TAKEOFF as i32);
        assert_eq!(plane.sound_new_volume, 0.0);
        assert_eq!(
            backend.events,
            vec![
                "act_state:0",
                "frame_on:true",
                "snd_vol:101:0",
                "snd_on:101:true:true"
            ]
        );
    }

    #[test]
    fn rva_c7f0_start2_transitions_non_flying_to_flying_with_takeoff_sound() {
        // C_airplane::Start2 GAME RVA 0xc7f0 (VA 0x40c7f0), mafia-re c894500
        // game/vehicles/C_airplane.cpp:575-582.
        assert_eq!(AIRPLANE_START2_ENTRY, 0x40c7f0);
        let mut backend = MockAirplaneBackend::default();
        let mut plane = AirplaneState::new();
        plane.sounds = [Some(10), Some(11), Some(12)];
        plane.state = AIRPLANE_STATE_STANDING;
        plane.sound_new = AIRPLANE_SOUND_IDLE as i32;
        plane.sound_new_volume = 1.0;

        airplane_start2(&mut plane, &mut backend);
        assert_eq!(plane.state, AIRPLANE_STATE_FLYING);
        assert_eq!(plane.sound_old, AIRPLANE_SOUND_IDLE as i32);
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_TAKEOFF as i32);
        assert_eq!(backend.events, vec!["snd_vol:11:0", "snd_on:11:true:true"]);

        // Already flying: complete no-op.
        backend.events.clear();
        airplane_start2(&mut plane, &mut backend);
        assert!(backend.events.is_empty());
    }

    #[test]
    fn rva_ddd0_show_damage_indicator_sets_ratio_and_toggles_flag() {
        // C_airplane::ShowDamageIndicator GAME RVA 0xddd0 (VA 0x40ddd0), mafia-re
        // c894500 game/vehicles/C_airplane.cpp:928-938.
        assert_eq!(AIRPLANE_SHOW_DAMAGE_INDICATOR_ENTRY, 0x40ddd0);
        let mut backend = MockAirplaneBackend::default();
        let mut plane = AirplaneState::new();
        plane.max_energy = 400.0;
        plane.engines = AirplaneEngines::new(300.0, 100.0);

        airplane_show_damage_indicator(&mut plane, true, &mut backend);
        assert!(plane.show_damage);
        assert_eq!(backend.last_indicator_value, Some(0.5));
        assert_eq!(backend.indicator_flags, AIRPLANE_INDF_REFULLING);

        // Preserve unrelated indicator flags when clearing INDF_REFULLING.
        backend.indicator_flags |= 0x1;
        airplane_show_damage_indicator(&mut plane, false, &mut backend);
        assert!(!plane.show_damage);
        assert_eq!(backend.indicator_flags, 0x1);
    }

    #[test]
    fn rva_dce0_change_state_tears_down_resources_only_on_actstate_none() {
        // C_airplane::ChangeState GAME RVA 0xdce0 (VA 0x40dce0), mafia-re c894500
        // game/vehicles/C_airplane.cpp:893-925.
        assert_eq!(AIRPLANE_CHANGE_STATE_ENTRY, 0x40dce0);
        let mut backend = MockAirplaneBackend::default();
        let mut plane = AirplaneState::new();
        plane.show_damage = true;
        plane.coll_engine_left = Some(1);
        plane.coll_engine_right = Some(2);
        plane.coll_parts = [Some(3), None, Some(5), Some(6)];
        plane.sounds = [Some(10), None, Some(12)];
        plane.smoke_particle_left = 41;
        plane.smoke_particle_right = -1;

        // While ACTIVE, ChangeState does nothing.
        plane.act_state = AIRPLANE_ACTSTATE_ACTIVE;
        airplane_change_state(&mut plane, &mut backend);
        assert!(backend.events.is_empty());
        assert_eq!(plane.coll_engine_left, Some(1));

        // On ACTSTATE_NONE, tears down in exact native order.
        plane.act_state = AIRPLANE_ACTSTATE_NONE;
        airplane_change_state(&mut plane, &mut backend);
        assert!(!plane.show_damage);
        assert_eq!(plane.coll_engine_left, None);
        assert_eq!(plane.coll_engine_right, None);
        assert_eq!(plane.coll_parts, [None; AIRPLANE_PARTS]);
        assert_eq!(plane.sounds, [None; AIRPLANE_SOUNDS]);
        assert_eq!(
            backend.events,
            vec![
                "ind_flag:0x40000:false",
                "erase_coll:1",
                "erase_coll:2",
                "erase_coll:3",
                "erase_coll:5",
                "erase_coll:6",
                "release_snd:10",
                "release_snd:12",
                "destroy_particle:41",
            ]
        );
    }
}
