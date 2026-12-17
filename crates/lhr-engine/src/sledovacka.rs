//! Car chase / flee / follow manager (`C_sledovacka`, `InitStep::CameraAndChase`).
//!
//! Reference: mafia-re `c894500`, `game/ai/C_sledovacka.h`,
//! `game/ai/C_sledovacka.cpp:29-97, 452-480, 2018-2103`, and
//! `game/ai/road_web.cpp:357-416` (`C_roads::GetNearNode`).
//! Pinned `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`):
//! - `C_sledovacka::C_sledovacka`: VA `0x4a0320`
//! - `C_sledovacka::EnableChangeTables`: VA `0x4a0350` (global `change_tables` VA `0x634a18` = `true`)
//! - `C_sledovacka::Init`: VA `0x4a0360`
//! - `C_sledovacka::Done`: VA `0x4a0660`
//! - `C_sledovacka::HoniMiHoNekdoZKanclu`: VA `0x4a0700`
//! - `C_sledovacka::RemoveCar`: VA `0x4a1c30`
//! - `C_sledovacka::ActionStatus`: VA `0x4a8670`
//! - `C_sledovacka::SetActionStatus`: VA `0x4a86d0`
//! - `C_sledovacka::GetVoleMode`: VA `0x4a8730`
//! - `C_sledovacka::VypicujMiToyotu`: VA `0x4a8790`
//! - `C_sledovacka::DevaaateeeZasNeznaCas`: VA `0x4a88c0`
//! - `C_roads::GetNearNode`: VA `0x55b370`
#![forbid(unsafe_code)]

use crate::native_transform::{vector_square, vector_sub};
use crate::road_network::{RoadNetwork, ROAD_INVALID_NODE};
use crate::script_scheduler::ActorReferenceId;

// `C_sledovacka::S_ELEMENT::flags` (`C_sledovacka.h:16-43`).
pub const SLEDF_ROADS: u32 = 0x1;
pub const SLEDF_STRAIGHT: u32 = 0x2;
pub const SLEDF_BESIDE: u32 = 0x4;
pub const SLEDF_ESCAPE: u32 = 0x10;
pub const SLEDF_MOVE_BACKWARDS: u32 = 0x20;
pub const SLEDF_MOVE_ROADS: u32 = 0x40;
pub const SLEDF_SLEDOVANI: u32 = 0x100;
pub const SLEDF_ROBERTEK: u32 = 0x200;
pub const SLEDF_BOKOVKA: u32 = 0x400;
pub const SLEDF_ZPET_NI_KROK: u32 = 0x800;
pub const SLEDF_UNKNOWN_1000: u32 = 0x1000;
pub const SLEDF_PUSH_THROUGH: u32 = 0x10_0000;
pub const SLEDF_NATVRDO: u32 = 0x20_0000;
pub const SLEDF_LEFT_SIDE: u32 = 0x100_0000;
pub const SLEDF_ROBERTEK_ONCE: u32 = 0x200_0000;
pub const SLEDF_UNKNOWN_4000000: u32 = 0x400_0000;
pub const SLEDF_UNKNOWN_8000000: u32 = 0x800_0000;
pub const SLEDF_IN_FRONT: u32 = 0x2000_0000;
pub const SLEDF_AT_SIDE: u32 = 0x4000_0000;
pub const SLEDF_TO_SIDE: u32 = 0x8000_0000;

// `S_ELEMENT::vole_mode` (`C_sledovacka.h:47-50`).
pub const VOLE_TARGET: i32 = 1;
pub const VOLE_PLACE: i32 = 2;
pub const VOLE_ESCAPE: i32 = 3;
pub const VOLE_MOVE_TO: i32 = 4;

/// Savegame header version (`C_sledovacka.h:212`).
pub const SLEDOVACKA_SAVEGAME_VERSION: u16 = 6;
/// Native `DRIVER_STATE_BLOCKED` flag bit cleared by `VypicujMiToyotu`.
pub const DRIVER_STATE_BLOCKED: u32 = 0x2;

/// Native `C_sledovacka::E_STATUS` (`C_sledovacka.h:61-67`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum SledovackaStatus {
    Done = 1,
    Failed = 2,
    DriverDead = 3,
    NoEnergy = 4,
}

/// Bridge actor paired with its nearest crossing index (`C_sledovacka::S_BRIDGE`,
/// `C_sledovacka.h:71-75`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SledovackaBridge {
    pub actor: ActorReferenceId,
    /// Index into `RoadNetwork::nodes` (native `C_roads::crossings`).
    pub crossing: u16,
}

/// Driver-side references held by a chase element so `VypicujMiToyotu`
/// (`0x4a8790`) can clear invalidated actors cleanly.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SledovackaDriverRefs {
    pub state: u32,
    pub blocking_car: Option<ActorReferenceId>,
    pub lane_blocker: Option<ActorReferenceId>,
    pub ignored_target: Option<ActorReferenceId>,
    pub ignored_chased: Option<ActorReferenceId>,
}

/// Active car chase record (`C_sledovacka::S_ELEMENT`, `C_sledovacka.h:77-109`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SledovackaElement {
    pub car: ActorReferenceId,
    pub driver: SledovackaDriverRefs,
    pub chased: Option<ActorReferenceId>,
    pub target: Option<ActorReferenceId>,
    pub target_pos: [f32; 3],
    pub flags: u32,
    /// `0` while active, or one of [`SledovackaStatus`] once ended.
    pub status: i32,
    pub vole_mode: i32,
    pub timer: u32,
    pub timer2: u32,
    pub blocking_car: Option<ActorReferenceId>,
    pub limit: f32,
    pub limit2: f32,
    pub horn_time: i32,
}

impl SledovackaElement {
    pub fn new(car: ActorReferenceId, vole_mode: i32, flags: u32) -> Self {
        Self {
            car,
            driver: SledovackaDriverRefs::default(),
            chased: None,
            target: None,
            target_pos: [0.0; 3],
            flags,
            status: 0,
            vole_mode,
            timer: 0,
            timer2: 0,
            blocking_car: None,
            limit: 0.0,
            limit2: 0.0,
            horn_time: 0,
        }
    }
}

/// Car mutation contract for `C_sledovacka::RemoveCar` (`0x4a1c30`,
/// `C_sledovacka.cpp:452-480`).
pub trait SledovackaCarBackend {
    fn set_handbrake_lock(&mut self, car: ActorReferenceId, locked: bool);
    fn set_horn(&mut self, car: ActorReferenceId, on: bool);
    fn set_invisible(&mut self, car: ActorReferenceId, invisible: bool);
    fn set_dynamic_colls_off(&mut self, car: ActorReferenceId, off: bool);
    fn set_power(&mut self, car: ActorReferenceId, power: f32, force: bool);
    fn set_brake(&mut self, car: ActorReferenceId, brake: f32);
    fn actual_level(&self, car: ActorReferenceId) -> i32;
    fn set_actual_level(&mut self, car: ActorReferenceId, level: i32);
    fn set_axis(&mut self, car: ActorReferenceId, axis: u32);
    fn set_max_cut_time(&mut self, car: ActorReferenceId, seconds: f32);
}

/// `C_roads::GetNearNode` (VA `0x55b370`, `road_web.cpp:357-416`): binary
/// search over `RoadNetwork::links` (native `C_roads::nodes`, sorted by X),
/// returning the nearest link index (`0..links.len()`) or [`ROAD_INVALID_NODE`]
/// (`0xFFFF`) when empty.
pub fn road_get_near_node(roads: &RoadNetwork, pos: [f32; 3]) -> u16 {
    let links = &roads.links;
    if links.is_empty() {
        return ROAD_INVALID_NODE;
    }
    let last = (links.len() - 1) as u16;
    let mid_start: u16 = if pos[0] < links[0].position()[0] {
        0
    } else if pos[0] > links[last as usize].position()[0] {
        last
    } else {
        let mut lo: u16 = 0;
        let mut hi: u16 = last;
        loop {
            let mid = ((u32::from(lo) + u32::from(hi)) / 2) as u16;
            if pos[0] < links[mid as usize].position()[0] {
                hi = mid;
            } else {
                lo = mid;
            }
            if hi.saturating_sub(lo) <= 1 {
                break mid;
            }
        }
    };

    let mut best = 3.4e38_f32;
    let mut nearest = ROAD_INVALID_NODE;

    let mut down = mid_start;
    while down != ROAD_INVALID_NODE {
        let p = links[down as usize].position();
        let dy = pos[1] - p[1];
        let dx = pos[0] - p[0];
        if dx * dx > best {
            break;
        }
        let dz = pos[2] - p[2];
        let dist = dx * dx + dy * dy + dz * dz;
        if dist < best {
            best = dist;
            nearest = down;
        }
        down = down.wrapping_sub(1);
    }

    let mut up = mid_start.wrapping_add(1);
    while (up as usize) < links.len() {
        let p = links[up as usize].position();
        let dy = pos[1] - p[1];
        let dx = p[0] - pos[0];
        if dx * dx > best {
            break;
        }
        let dz = p[2] - pos[2];
        let dist = dx * dx + dy * dy + dz * dz;
        if dist < best {
            best = dist;
            nearest = up;
        }
        up = up.wrapping_add(1);
    }

    nearest
}

/// Owned `C_sledovacka` state (`game.h:571`).
#[derive(Clone, Debug, PartialEq)]
pub struct SledovackaState {
    bridges: Vec<SledovackaBridge>,
    elements: Vec<SledovackaElement>,
    /// Native static `C_sledovacka::change_tables` (VA `0x634a18`, initialized
    /// to `true` in `.data`).
    change_tables: bool,
}

impl Default for SledovackaState {
    fn default() -> Self {
        Self::new()
    }
}

impl SledovackaState {
    /// `C_sledovacka::C_sledovacka` (VA `0x4a0320`).
    pub fn new() -> Self {
        Self {
            bridges: Vec::new(),
            elements: Vec::new(),
            change_tables: true,
        }
    }

    /// `C_sledovacka::EnableChangeTables` (VA `0x4a0350`).
    pub fn enable_change_tables(&mut self, enable: bool) {
        self.change_tables = enable;
    }

    pub fn change_tables(&self) -> bool {
        self.change_tables
    }

    pub fn bridges(&self) -> &[SledovackaBridge] {
        &self.bridges
    }

    pub fn elements(&self) -> &[SledovackaElement] {
        &self.elements
    }

    pub fn elements_mut(&mut self) -> &mut [SledovackaElement] {
        &mut self.elements
    }

    /// `C_sledovacka::Init` (VA `0x4a0360`, `C_sledovacka.cpp:53-73`).
    ///
    /// Scans mission bridge actors in **reverse** order. For each bridge,
    /// finds the nearest road node (`GetNearNode`), reads its endpoint
    /// crossings `(cross0, cross1)` from `RoadLink::backrefs()`, and records
    /// the nearer crossing in `bridges`.
    pub fn init(&mut self, roads: &RoadNetwork, bridge_actors: &[(ActorReferenceId, [f32; 3])]) {
        for &(actor, world_pos) in bridge_actors.iter().rev() {
            let near = road_get_near_node(roads, world_pos);
            if near == ROAD_INVALID_NODE {
                continue;
            }
            let node_index = usize::from(near & 0x7fff);
            let Some(link) = roads.links.get(node_index) else {
                continue;
            };
            let (cross0, cross1) = link.backrefs();
            let (Some(c0), Some(c1)) = (
                roads.nodes.get(usize::from(cross0)),
                roads.nodes.get(usize::from(cross1)),
            ) else {
                continue;
            };
            let d0 = vector_sub(c0.position(), world_pos);
            let d1 = vector_sub(c1.position(), world_pos);
            let crossing = if vector_square(d0) < vector_square(d1) {
                cross0
            } else {
                cross1
            };
            self.bridges.push(SledovackaBridge { actor, crossing });
        }
    }

    /// `C_sledovacka::Done` (VA `0x4a0660`, `C_sledovacka.cpp:77-83`):
    /// clears all chase elements (and their drivers) and all bridge mappings.
    pub fn done(&mut self) {
        self.elements.clear();
        self.bridges.clear();
    }

    /// `C_sledovacka::HoniMiHoNekdoZKanclu` (VA `0x4a0700`): reports whether
    /// `car` is currently tracked in `elements` (reverse scan).
    pub fn has_car(&self, car: ActorReferenceId) -> bool {
        self.elements.iter().rev().any(|e| e.car == car)
    }

    /// Inserts a chase element if `element.car` is not already tracked.
    pub fn add_element(&mut self, element: SledovackaElement) -> bool {
        if self.has_car(element.car) {
            return false;
        }
        self.elements.push(element);
        true
    }

    /// `C_sledovacka::RemoveCar` (VA `0x4a1c30`, `C_sledovacka.cpp:452-480`).
    ///
    /// Scans `elements` from the back. When `car` is found, restores its
    /// vehicle flags/controls/level and removes the element via ordered erase.
    /// Returns `true` if the car was removed.
    pub fn remove_car<B: SledovackaCarBackend>(
        &mut self,
        car: ActorReferenceId,
        backend: &mut B,
    ) -> bool {
        for i in (0..self.elements.len()).rev() {
            if self.elements[i].car == car {
                let elem = self.elements[i];
                backend.set_handbrake_lock(car, false);
                backend.set_horn(car, false);
                backend.set_invisible(car, false);
                backend.set_dynamic_colls_off(car, false);
                if elem.status != SledovackaStatus::DriverDead as i32 {
                    backend.set_power(car, 0.0, true);
                    backend.set_brake(car, 1.0);
                }
                if (self.change_tables
                    || elem.vole_mode == VOLE_ESCAPE
                    || elem.vole_mode == VOLE_MOVE_TO)
                    && backend.actual_level(car) > 0
                {
                    backend.set_actual_level(car, 0);
                }
                backend.set_axis(car, 0);
                backend.set_max_cut_time(car, 1.0);
                self.elements.remove(i);
                return true;
            }
        }
        false
    }

    /// `C_sledovacka::ActionStatus` (VA `0x4a8670`, `C_sledovacka.cpp:2018-2026`):
    /// returns the car's status, or `SledovackaStatus::Done as u32` if absent.
    pub fn action_status(&self, car: ActorReferenceId) -> u32 {
        for elem in self.elements.iter().rev() {
            if elem.car == car {
                return elem.status as u32;
            }
        }
        SledovackaStatus::Done as u32
    }

    /// `C_sledovacka::SetActionStatus` (VA `0x4a86d0`, `C_sledovacka.cpp:2029-2040`).
    pub fn set_action_status(&mut self, car: ActorReferenceId, status: SledovackaStatus) -> bool {
        for elem in self.elements.iter_mut().rev() {
            if elem.car == car {
                elem.status = status as i32;
                return true;
            }
        }
        false
    }

    /// `C_sledovacka::GetVoleMode` (VA `0x4a8730`, `C_sledovacka.cpp:2043-2051`):
    /// returns `0` when `car` has no active chase.
    pub fn get_vole_mode(&self, car: ActorReferenceId) -> i32 {
        for elem in self.elements.iter().rev() {
            if elem.car == car {
                return elem.vole_mode;
            }
        }
        0
    }

    /// `C_sledovacka::DevaaateeeZasNeznaCas` (VA `0x4a88c0`,
    /// `C_sledovacka.cpp:2091-2103`): returns `timer` for a `VOLE_TARGET` chase
    /// with a `chased` actor and without `SLEDF_BESIDE`, else `0`.
    pub fn devaaateee_zas_nezna_cas(&self, car: ActorReferenceId) -> u32 {
        for elem in self.elements.iter().rev() {
            if elem.car == car {
                if elem.vole_mode == VOLE_TARGET
                    && (elem.flags & SLEDF_BESIDE) == 0
                    && elem.chased.is_some()
                {
                    return elem.timer;
                }
                return 0;
            }
        }
        0
    }

    /// `C_sledovacka::VypicujMiToyotu` (VA `0x4a8790`,
    /// `C_sledovacka.cpp:2055-2088`): actor invalidation cleanup across all
    /// chases and driver references.
    pub fn invalidate_actor<B: SledovackaCarBackend>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut B,
    ) {
        let mut i = self.elements.len();
        while i > 0 {
            i = i.min(self.elements.len());
            if i == 0 {
                break;
            }
            i -= 1;
            if self.elements[i].car == actor {
                self.remove_car(actor, backend);
                continue;
            }
            let elem = &mut self.elements[i];
            if elem.chased == Some(actor) {
                elem.status = SledovackaStatus::Done as i32;
            }
            if elem.target == Some(actor) {
                elem.status = SledovackaStatus::Done as i32;
            }
            if elem.driver.blocking_car == Some(actor) {
                elem.driver.blocking_car = None;
                elem.driver.state &= !DRIVER_STATE_BLOCKED;
            }
            if elem.blocking_car == Some(actor) {
                elem.blocking_car = None;
                elem.driver.state &= !DRIVER_STATE_BLOCKED;
            }
            if elem.driver.lane_blocker == Some(actor) {
                elem.driver.lane_blocker = None;
                elem.driver.state &= !DRIVER_STATE_BLOCKED;
            }
            if elem.driver.ignored_target == Some(actor) {
                elem.driver.ignored_target = None;
            }
            if elem.driver.ignored_chased == Some(actor) {
                elem.driver.ignored_chased = None;
            }
        }
    }

    /// Finds the bridge mapped to `crossing` (reverse scan, matching
    /// `RecompilePath` `C_sledovacka.cpp:654-658`).
    pub fn bridge_for_crossing(&self, crossing: u16) -> Option<ActorReferenceId> {
        self.bridges
            .iter()
            .rev()
            .find(|b| b.crossing == crossing)
            .map(|b| b.actor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::road_network::{
        RoadLink, RoadNode, ROAD_LINK_BACKREF_OFFSET, ROAD_LINK_SIZE, ROAD_NODE_SIZE,
        ROAD_POSITION_OFFSET,
    };
    use std::collections::BTreeMap;

    fn actor(id: u32) -> ActorReferenceId {
        ActorReferenceId::from_existing(id)
    }

    fn make_crossing(pos: [f32; 3]) -> RoadNode {
        let mut bytes = [0u8; ROAD_NODE_SIZE];
        bytes[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4]
            .copy_from_slice(&pos[0].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 4..ROAD_POSITION_OFFSET + 8]
            .copy_from_slice(&pos[1].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 8..ROAD_POSITION_OFFSET + 12]
            .copy_from_slice(&pos[2].to_le_bytes());
        RoadNode { bytes }
    }

    fn make_link(pos: [f32; 3], cross0: u16, cross1: u16) -> RoadLink {
        let mut bytes = [0u8; ROAD_LINK_SIZE];
        bytes[ROAD_POSITION_OFFSET..ROAD_POSITION_OFFSET + 4]
            .copy_from_slice(&pos[0].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 4..ROAD_POSITION_OFFSET + 8]
            .copy_from_slice(&pos[1].to_le_bytes());
        bytes[ROAD_POSITION_OFFSET + 8..ROAD_POSITION_OFFSET + 12]
            .copy_from_slice(&pos[2].to_le_bytes());
        bytes[ROAD_LINK_BACKREF_OFFSET..ROAD_LINK_BACKREF_OFFSET + 2]
            .copy_from_slice(&cross0.to_le_bytes());
        bytes[ROAD_LINK_BACKREF_OFFSET + 2..ROAD_LINK_BACKREF_OFFSET + 4]
            .copy_from_slice(&cross1.to_le_bytes());
        RoadLink { bytes }
    }

    struct MockCarBackend {
        levels: BTreeMap<u32, i32>,
        calls: Vec<(u32, &'static str)>,
    }

    impl MockCarBackend {
        fn new(levels: &[(u32, i32)]) -> Self {
            Self {
                levels: levels.iter().copied().collect(),
                calls: Vec::new(),
            }
        }
    }

    impl SledovackaCarBackend for MockCarBackend {
        fn set_handbrake_lock(&mut self, car: ActorReferenceId, _locked: bool) {
            self.calls.push((car.identity(), "handbrake"));
        }
        fn set_horn(&mut self, car: ActorReferenceId, _on: bool) {
            self.calls.push((car.identity(), "horn"));
        }
        fn set_invisible(&mut self, car: ActorReferenceId, _invisible: bool) {
            self.calls.push((car.identity(), "invisible"));
        }
        fn set_dynamic_colls_off(&mut self, car: ActorReferenceId, _off: bool) {
            self.calls.push((car.identity(), "dyncolls"));
        }
        fn set_power(&mut self, car: ActorReferenceId, _power: f32, _force: bool) {
            self.calls.push((car.identity(), "power"));
        }
        fn set_brake(&mut self, car: ActorReferenceId, _brake: f32) {
            self.calls.push((car.identity(), "brake"));
        }
        fn actual_level(&self, car: ActorReferenceId) -> i32 {
            *self.levels.get(&car.identity()).unwrap_or(&0)
        }
        fn set_actual_level(&mut self, car: ActorReferenceId, level: i32) {
            self.levels.insert(car.identity(), level);
            self.calls.push((car.identity(), "level"));
        }
        fn set_axis(&mut self, car: ActorReferenceId, _axis: u32) {
            self.calls.push((car.identity(), "axis"));
        }
        fn set_max_cut_time(&mut self, car: ActorReferenceId, _seconds: f32) {
            self.calls.push((car.identity(), "max_cut_time"));
        }
    }

    #[test]
    fn init_maps_bridges_in_reverse_to_nearer_endpoint_crossing() {
        let roads = RoadNetwork {
            nodes: vec![
                make_crossing([0.0, 0.0, 0.0]),
                make_crossing([100.0, 0.0, 0.0]),
                make_crossing([200.0, 0.0, 0.0]),
            ],
            // Sorted by X as required by GetNearNode.
            links: vec![
                make_link([10.0, 0.0, 0.0], 0, 1),
                make_link([180.0, 0.0, 0.0], 1, 2),
            ],
        };

        let mut state = SledovackaState::new();
        state.init(
            &roads,
            &[
                (actor(10), [12.0, 0.0, 0.0]),  // nearer crossing 0
                (actor(20), [175.0, 0.0, 0.0]), // nearer crossing 2
            ],
        );

        assert_eq!(
            state.bridges(),
            &[
                SledovackaBridge {
                    actor: actor(20),
                    crossing: 2,
                },
                SledovackaBridge {
                    actor: actor(10),
                    crossing: 0,
                },
            ]
        );
        assert_eq!(state.bridge_for_crossing(2), Some(actor(20)));
        assert_eq!(state.bridge_for_crossing(0), Some(actor(10)));
        assert_eq!(state.bridge_for_crossing(1), None);

        state.done();
        assert!(state.bridges().is_empty());
    }

    #[test]
    fn remove_car_restores_controls_and_respects_driver_dead_and_change_tables() {
        let mut state = SledovackaState::new();
        assert!(state.change_tables());

        // Element 1: normal VOLE_TARGET chase with level 2.
        let elem1 = SledovackaElement::new(actor(1), VOLE_TARGET, SLEDF_ROADS);
        // Element 2: driver dead with change_tables disabled -> skips power/brake and level reset.
        let mut elem2 = SledovackaElement::new(actor(2), VOLE_TARGET, SLEDF_ROADS);
        elem2.status = SledovackaStatus::DriverDead as i32;
        // Element 3: VOLE_ESCAPE resets level even when change_tables is false.
        let elem3 = SledovackaElement::new(actor(3), VOLE_ESCAPE, SLEDF_ESCAPE);

        assert!(state.add_element(elem1));
        assert!(!state.add_element(elem1)); // duplicate refused
        assert!(state.add_element(elem2));
        assert!(state.add_element(elem3));

        let mut backend = MockCarBackend::new(&[(1, 2), (2, 2), (3, 2)]);
        assert!(state.remove_car(actor(1), &mut backend));
        assert_eq!(backend.levels[&1], 0);
        assert_eq!(
            backend.calls,
            vec![
                (1, "handbrake"),
                (1, "horn"),
                (1, "invisible"),
                (1, "dyncolls"),
                (1, "power"),
                (1, "brake"),
                (1, "level"),
                (1, "axis"),
                (1, "max_cut_time"),
            ]
        );

        state.enable_change_tables(false);
        backend.calls.clear();
        assert!(state.remove_car(actor(2), &mut backend));
        assert_eq!(backend.levels[&2], 2); // kept because change_tables == false & VOLE_TARGET
        assert_eq!(
            backend.calls,
            vec![
                (2, "handbrake"),
                (2, "horn"),
                (2, "invisible"),
                (2, "dyncolls"),
                (2, "axis"),
                (2, "max_cut_time"),
            ]
        );

        backend.calls.clear();
        assert!(state.remove_car(actor(3), &mut backend));
        assert_eq!(backend.levels[&3], 0); // reset because VOLE_ESCAPE
        assert!(!state.has_car(actor(3)));
        assert_eq!(state.action_status(actor(3)), SledovackaStatus::Done as u32);
    }

    #[test]
    fn invalidate_actor_updates_chases_and_driver_references() {
        let mut state = SledovackaState::new();
        let mut elem = SledovackaElement::new(actor(10), VOLE_TARGET, SLEDF_ROADS);
        elem.chased = Some(actor(50));
        elem.timer = 777;
        elem.blocking_car = Some(actor(50));
        elem.driver.blocking_car = Some(actor(50));
        elem.driver.state = DRIVER_STATE_BLOCKED;
        elem.driver.ignored_chased = Some(actor(50));
        state.add_element(elem);

        assert_eq!(state.devaaateee_zas_nezna_cas(actor(10)), 777);
        assert_eq!(state.get_vole_mode(actor(10)), VOLE_TARGET);

        let mut backend = MockCarBackend::new(&[]);
        state.invalidate_actor(actor(50), &mut backend);

        assert_eq!(
            state.action_status(actor(10)),
            SledovackaStatus::Done as u32
        );
        assert_eq!(state.elements()[0].blocking_car, None);
        assert_eq!(state.elements()[0].driver.blocking_car, None);
        assert_eq!(state.elements()[0].driver.ignored_chased, None);
        assert_eq!(state.elements()[0].driver.state & DRIVER_STATE_BLOCKED, 0);

        // Invalidating the chased car itself removes it.
        state.invalidate_actor(actor(10), &mut backend);
        assert!(state.elements().is_empty());
    }
}
