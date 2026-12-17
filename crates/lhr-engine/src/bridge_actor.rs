//! C_bridge derived storage for the original PC actor lifecycle (kind 20).
//!
//! Game.exe SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA0x567d10, Init0x567e70, LoadData0x56a6b0, ShutDown0x56a7b0,
//! vtable VA0x625588, 0x194 bytes (PS2's 0x1a0). Actual PS2 SLUS_206.71
//! SHA256 adf4944c5cdac23fcc4e9af9ef3ec1ba6234497e57cec2af2ff1a7a15c62a46f
//! corroborates the class name only, not the PC member layout. Offsets below
//! are byte offsets into the derived object; the base C_actor occupies 0x70.
//! Member names are descriptive PC projections; no PS2 member layout is assumed.

use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::DynamicCollisionObject;
use crate::native_transform::SMatrix;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use lhr_assets::klz::PrimitiveId;

/// `C_bridge::state` constants (mafia-re c894500 `game/actors/C_bridge.h:11-16`;
/// verified against `Game.exe` `0x567fb0..0x56845a` jump table `0x568524`).
pub const BRIDGE_DOWN: i32 = 0;
pub const BRIDGE_SIGNAL: i32 = 1;
pub const BRIDGE_START: i32 = 2;
pub const BRIDGE_RAISING: i32 = 3;
pub const BRIDGE_UP: i32 = 4;
pub const BRIDGE_LOWERING: i32 = 5;

/// Steamship route counts and sentinels (`Game.exe` `0x569f76..0x56a57e`).
pub const PARNIK_ROUTES: usize = 4;
pub const PARNIK_NODES: usize = 7;
pub const PARNIKS: usize = 2;
pub const PARNIK_NO_ROUTE: u32 = 0xffff;

/// Default bridge sound table IDs (`C_bridge::C_bridge` `0x567d10`) and
/// steamship horn ID (`C_bridge::Update` `0x568f2b`).
pub const SOUND_BRIDGE_RAISE: u32 = 0x71;
pub const SOUND_BRIDGE_UP: u32 = 0x72;
pub const SOUND_BRIDGE_LOWER: u32 = 0x73;
pub const SOUND_BRIDGE_DOWN: u32 = 0x74;
pub const SOUND_BRIDGE_START: u32 = 0xb6;
pub const SOUND_BRIDGE_SIGNAL: u32 = 0xb5;
pub const SOUND_PARNIK_HORN: u32 = 0x146;

/// Default `max_angle` bits stored by `C_bridge::C_bridge` (`50.0f * PI / 180.0f`).
pub const BRIDGE_DEFAULT_MAX_ANGLE_BITS: u32 = 0x3f5f_66f3;

/// Semaphore visual names for bridge index 0 (`*frame->GetName() == 'L'`,
/// `Game.exe 0x569bde..0x569c84`).
pub const BRIDGE_LIGHT_NAMES_L: [&[u8]; 6] = [
    b"watercity.RED11",
    b"watercity.RED10",
    b"watercity.RED8",
    b"watercity.RED9",
    b"watercity.RED7",
    b"watercity.RED12",
];
pub const BRIDGE_OVER_NAME_L: &[u8] = b"watercity.nadparnik1";

/// Semaphore visual names for bridge index 1 (`*frame->GetName() != 'L'`,
/// `Game.exe 0x569c89..0x569d2b`).
pub const BRIDGE_LIGHT_NAMES_OTHER: [&[u8]; 6] = [
    b"watercity.RED5",
    b"watercity.RED4",
    b"watercity.RED2",
    b"watercity.RED3",
    b"watercity.RED1",
    b"watercity.RED6",
];
pub const BRIDGE_OVER_NAME_OTHER: &[u8] = b"watercity.nadparnik2";

/// One node of a steamship route (`G_ParnikUzel`, `0x18` bytes; `Game.exe 0x647060`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParnikUzel {
    pub pos: [f32; 3],
    pub dir: [f32; 3],
}

impl Default for ParnikUzel {
    fn default() -> Self {
        Self {
            pos: [0.0, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
        }
    }
}

/// One steamship (`S_parnik`, `0x24` bytes; `Game.exe 0x646fa8`).
#[derive(Clone, Debug, PartialEq)]
pub struct ParnikState {
    pub route: u32,
    pub node: u32,
    pub last_node: u32,
    pub pos: f32,
    pub model: Option<FrameKey>,
    pub speed: f32,
    pub leonardo: Option<FrameKey>,
    pub kate: Option<FrameKey>,
    pub sound: Option<SoundKey>,
}

impl Default for ParnikState {
    fn default() -> Self {
        Self {
            route: 0,
            node: 0,
            last_node: 0,
            pos: 0.0,
            model: None,
            speed: 0.0,
            leonardo: None,
            kate: None,
            sound: None,
        }
    }
}

/// One bridge leaf collision volume and its leaf-local matrices (`C_bridge::S_BridgeCol`,
/// `0x84` bytes; `Game.exe 0x56971f..0x56997d`, `0x5685c4..0x5687d6`).
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeCol {
    pub primitive: PrimitiveId,
    pub matrix: SMatrix,
    pub inv_matrix: SMatrix,
}

/// Session-scoped mirror of the `C_bridge.cpp` module globals:
/// `uzly` (`0x647060`), `uzlyDist` (`0x646ff0`), `parnik` (`0x646fa8`),
/// `bridgeNeedUp` (`0x646f9c`), `bridgeIsUp` (`0x646f94`),
/// `bridgeObsazen` (`0x646f8c`), `mostObsazen` (`0x646f80`), and
/// `globalFirstBridge` (`0x636770`).
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeGlobalState {
    pub uzly: [[ParnikUzel; PARNIK_NODES]; PARNIK_ROUTES],
    pub uzly_dist: [[f32; PARNIK_NODES]; PARNIK_ROUTES],
    pub parnik: [ParnikState; PARNIKS],
    pub bridge_need_up: [i32; 2],
    pub bridge_is_up: [i32; 2],
    pub bridge_obsazen: [i32; 2],
    pub most_obsazen: [i32; 3],
    pub global_first_bridge: bool,
}

impl Default for BridgeGlobalState {
    fn default() -> Self {
        Self {
            uzly: [[ParnikUzel::default(); PARNIK_NODES]; PARNIK_ROUTES],
            uzly_dist: [[0.0; PARNIK_NODES]; PARNIK_ROUTES],
            parnik: std::array::from_fn(|_| ParnikState::default()),
            bridge_need_up: [0; 2],
            bridge_is_up: [0; 2],
            bridge_obsazen: [0; 2],
            most_obsazen: [0; 3],
            global_first_bridge: true,
        }
    }
}

impl BridgeGlobalState {
    /// Mirror `C_bridge::Init` (`0x567f59..0x567f9b`): set `parnik[i].route =
    /// PARNIK_NO_ROUTE` and clear `mostObsazen[0..2]`, `bridgeIsUp`,
    /// `bridgeObsazen`, `bridgeNeedUp`.
    pub fn init_refresh(&mut self) {
        for ship in &mut self.parnik {
            ship.route = PARNIK_NO_ROUTE;
        }
        self.clear_occupancy_tables();
    }

    /// Mirror `C_bridge::GameInit` (`0x56a584..0x56a5b2`): clear the first two
    /// entries of `mostObsazen` plus `bridgeIsUp`, `bridgeObsazen`, `bridgeNeedUp`.
    pub fn clear_occupancy_tables(&mut self) {
        self.most_obsazen[0] = 0;
        self.most_obsazen[1] = 0;
        self.bridge_is_up = [0; 2];
        self.bridge_obsazen = [0; 2];
        self.bridge_need_up = [0; 2];
    }

    /// Parse `tables\parnik.def` (`4 + 4 + 0x2a0` bytes) into `self.uzly`, or
    /// reset `self.uzly` to `pos = [0, 0, 0], dir = [1, 0, 0]` when the file is
    /// absent (`Game.exe 0x569ef2..0x569fb8`).
    pub fn load_parnik_def(&mut self, bytes: Option<&[u8]>) -> Result<bool, String> {
        let Some(raw) = bytes else {
            self.uzly = [[ParnikUzel::default(); PARNIK_NODES]; PARNIK_ROUTES];
            return Ok(false);
        };
        const HEADER: usize = 8;
        const PAYLOAD: usize = PARNIK_ROUTES * PARNIK_NODES * 24; // 0x2a0 = 672
        if raw.len() < HEADER + PAYLOAD {
            return Err(format!(
                "tables\\parnik.def truncated: {} bytes (need {})",
                raw.len(),
                HEADER + PAYLOAD
            ));
        }
        let mut cursor = HEADER;
        for route in 0..PARNIK_ROUTES {
            for node in 0..PARNIK_NODES {
                let f = |off: usize| {
                    f32::from_le_bytes(raw[off..off + 4].try_into().expect("parnik float"))
                };
                self.uzly[route][node] = ParnikUzel {
                    pos: [f(cursor), f(cursor + 4), f(cursor + 8)],
                    dir: [f(cursor + 12), f(cursor + 16), f(cursor + 20)],
                };
                cursor += 24;
            }
        }
        Ok(true)
    }

    pub fn holds_live_steamships(&self) -> bool {
        self.parnik.iter().any(|ship| {
            ship.model.is_some()
                || ship.leonardo.is_some()
                || ship.kate.is_some()
                || ship.sound.is_some()
        })
    }
}

/// One bridge-to-road-node mapping in `C_traffic_car::v_bridges` (`0x63d858`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficBridgeEntry {
    pub bridge: ActorReferenceId,
    pub node: u16,
}

/// One active traffic car's path snapshot read by `C_traffic_car::GetBridgeCarCount`
/// (`0x63d848`, `driver->GetNextNode()` at `+0x170` and `driver->GetPath()[k].road_node`
/// at `+0x164` stride `0x70` offset `+0x60`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficCarPathSnapshot {
    pub next_node: usize,
    pub path_road_nodes: Vec<u16>,
}

/// Session-scoped mirror of the `C_traffic_car` static bridge-car query tables
/// (`v_bridges` at `0x63d858` and `v_elems` at `0x63d848`). Empty before
/// `C_traffic_car::GameInit` populates them, so `get_bridge_car_count` returns
/// `0` during `C_bridge::GameInit` just as in `Game.exe`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrafficBridgeCarRegistry {
    pub bridges: Vec<TrafficBridgeEntry>,
    pub active_cars: Vec<TrafficCarPathSnapshot>,
}

impl TrafficBridgeCarRegistry {
    /// GAME `0x4ba930` (RVA `0xba930`) `C_traffic_car::GetBridgeCarCount`:
    /// scans `v_bridges` in reverse for `bridge`; if found with road `node`,
    /// scans `v_elems` in reverse and counts every car whose `path[next].road_node
    /// == node || (next > 0 && path[next - 1].road_node == node)`.
    pub fn get_bridge_car_count(&self, bridge: ActorReferenceId) -> i32 {
        let Some(entry) = self.bridges.iter().rev().find(|e| e.bridge == bridge) else {
            return 0;
        };
        let node = entry.node;
        let mut count = 0i32;
        for car in self.active_cars.iter().rev() {
            let next = car.next_node;
            let at_next = car.path_road_nodes.get(next).copied() == Some(node);
            let at_prev = next > 0 && car.path_road_nodes.get(next - 1).copied() == Some(node);
            if at_next || at_prev {
                count += 1;
            }
        }
        count
    }
}

/// Actual untouched allocation bytes of one 0x194-byte bridge object.
/// Pointer words overwritten by construction are not promoted into owners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeSeed {
    pub bytes_00_193: [u8; 0x194],
}

/// Owned bridge bytes after construction plus typed `C_bridge` runtime state.
/// Words the constructor stores remain synchronized in `bytes` for the
/// documented constructor/Init/ShutDown/LoadData offset inspectors.
#[derive(Clone, Debug, PartialEq)]
pub struct BridgeState {
    bytes: [u8; 0x194],
    pub colls: Vec<BridgeCol>,
    pub other_colls: Vec<BridgeCol>,
    pub other_frame: Option<FrameReferenceId>,
    pub sound: Option<SoundKey>,
    pub signal_sound: Option<SoundKey>,
    pub lights: [Option<FrameReferenceId>; 6],
    pub nadparnik_coll: Option<DynamicCollisionObject>,
    pub nadparnik_inserted: bool,
    pub nadparnik_matrix: SMatrix,
    pub nadparnik_inv_matrix: SMatrix,
    pub phase: i32,
    pub shut: bool,
    pub index: usize,
    pub state: i32,
    pub angle: f32,
    pub last_angle: f32,
    pub timer: i32,
    pub blink_timer: i32,
    pub blink: bool,
    pub wait_time: u32,
    pub down_time: i32,
    pub signal_time: i32,
    pub raise_time: i32,
    pub up_time: i32,
    pub lower_time: i32,
    pub reverse: bool,
    pub max_angle: f32,
    pub sound_raise: u32,
    pub sound_up: u32,
    pub sound_lower: u32,
    pub sound_down: u32,
    pub sound_start: u32,
    pub sound_signal: u32,
    pub game_init_entered: bool,
}

impl BridgeState {
    pub(crate) fn allocation(seed: BridgeSeed) -> Self {
        Self {
            bytes: seed.bytes_00_193,
            colls: Vec::new(),
            other_colls: Vec::new(),
            other_frame: None,
            sound: None,
            signal_sound: None,
            lights: [None; 6],
            nadparnik_coll: None,
            nadparnik_inserted: false,
            nadparnik_matrix: SMatrix::identity(),
            nadparnik_inv_matrix: SMatrix::identity(),
            phase: 0,
            shut: false,
            index: 0,
            state: BRIDGE_DOWN,
            angle: 0.0,
            last_angle: 0.0,
            timer: 0,
            blink_timer: 0,
            blink: false,
            wait_time: 0,
            down_time: 0,
            signal_time: 0,
            raise_time: 0,
            up_time: 0,
            lower_time: 0,
            reverse: false,
            max_angle: 0.0,
            sound_raise: 0,
            sound_up: 0,
            sound_lower: 0,
            sound_down: 0,
            sound_start: 0,
            sound_signal: 0,
            game_init_entered: false,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn put_word(&mut self, offset: usize, value: u32) {
        self.bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_byte(&mut self, offset: usize, value: u8) {
        self.bytes[offset] = value;
    }

    fn word(&self, offset: usize) -> u32 {
        u32::from_le_bytes(
            self.bytes[offset..offset + 4]
                .try_into()
                .expect("bridge word"),
        )
    }

    fn byte(&self, offset: usize) -> u8 {
        self.bytes[offset]
    }

    /// Original constructor body in dependency order: base C_actor
    /// construction runs first (owned by the caller through construct_base),
    /// then the identity-derived control bytes, zeroed ranges, and the stored
    /// timer/flag words. Offsets below are byte offsets; the original indexes
    /// DWORD slots (each times four).
    pub(crate) fn complete_constructor(&mut self, identity: u32) {
        let control = (identity >> 24) as u8;
        self.put_byte(0x1c, control);
        self.put_word(0x74, 0);
        self.put_word(0x78, 0);
        self.put_word(0x7c, 0);
        self.put_byte(0x20, control);
        self.put_word(0x84, 0);
        self.put_word(0x88, 0);
        self.put_word(0x8c, 0);
        self.put_byte(0x5d, 0);
        self.put_word(0x90, 0);
        self.put_word(0x94, 0);
        self.put_byte(0x4f, 0);
        // The vtable store and kind marker live on the base actor owner, not
        // in these derived bytes; see construct_bridge.
        self.put_word(0x178, BRIDGE_DEFAULT_MAX_ANGLE_BITS);
        self.put_word(0x160, 120000);
        self.put_word(0x164, 4000);
        self.put_word(0x168, 30000);
        self.put_word(0x16c, 10000);
        self.put_word(0x170, 20000);
        self.put_word(0x17c, SOUND_BRIDGE_RAISE);
        self.put_word(0x180, SOUND_BRIDGE_UP);
        self.put_word(0x184, SOUND_BRIDGE_LOWER);
        self.put_word(0x188, SOUND_BRIDGE_DOWN);
        self.put_word(0x18c, SOUND_BRIDGE_START);
        self.put_word(0x190, SOUND_BRIDGE_SIGNAL);
        self.put_word(0x138, 7);
        self.reverse = false;
        self.max_angle = f32::from_bits(BRIDGE_DEFAULT_MAX_ANGLE_BITS);
        self.down_time = 120000;
        self.signal_time = 4000;
        self.raise_time = 30000;
        self.up_time = 10000;
        self.lower_time = 20000;
        self.sound_raise = SOUND_BRIDGE_RAISE;
        self.sound_up = SOUND_BRIDGE_UP;
        self.sound_lower = SOUND_BRIDGE_LOWER;
        self.sound_down = SOUND_BRIDGE_DOWN;
        self.sound_start = SOUND_BRIDGE_START;
        self.sound_signal = SOUND_BRIDGE_SIGNAL;
        self.other_frame = None;
        self.sound = None;
        self.phase = 7;
        self.shut = false;
    }

    /// ShutDown target flag at +0x13c (byte).
    pub fn shutdown_byte(&self) -> u8 {
        self.byte(0x13c)
    }

    pub fn set_shutdown_byte(&mut self, value: u8) {
        self.put_byte(0x13c, value);
        self.shut = value != 0;
    }

    /// Secondary frame handle resolved by Init at +0x90; zero means none.
    pub fn frame_handle(&self) -> u32 {
        self.word(0x90)
    }

    pub(crate) fn set_frame_handle(&mut self, value: u32) {
        self.put_word(0x90, value);
    }

    pub(crate) fn set_other_frame(&mut self, frame: FrameReferenceId) {
        self.other_frame = Some(frame);
        self.set_frame_handle(frame.identity());
    }

    /// Model-name L-flag at +0x140 (`index`, 0 for `L*`, 1 otherwise).
    pub fn model_l_flag(&self) -> u32 {
        self.word(0x140)
    }

    pub(crate) fn set_model_l_flag(&mut self, value: u32) {
        self.put_word(0x140, value);
        self.index = value as usize;
    }

    pub fn set_phase(&mut self, phase: i32) {
        self.phase = phase;
        self.put_word(0x138, phase as u32);
    }

    pub fn holds_game_init_state(&self) -> bool {
        self.game_init_entered
            || self.sound.is_some()
            || self.signal_sound.is_some()
            || self.nadparnik_coll.is_some()
            || !self.colls.is_empty()
            || !self.other_colls.is_empty()
    }
}

/// Derive the sibling flap name the original Init looks up: an exact copy
/// with the last byte incremented (wrapping), matching the native last-char
/// `+ 1`. An empty name has no sibling; the original finds nothing for it.
pub fn derive_sibling_name(name: &[u8]) -> Option<Vec<u8>> {
    if name.is_empty() {
        return None;
    }
    let mut derived = name.to_vec();
    if let Some(last) = derived.last_mut() {
        *last = last.wrapping_add(1);
    }
    Some(derived)
}

/// The model-name L-flag selecting the shared sector refresh: names starting
/// with L skip it, all others run it.
pub fn model_name_starts_with_l(name: &[u8]) -> bool {
    name.first() == Some(&b'L')
}
/// Shared ferry definition retained from tables\parnik.def by LoadData. The
/// original reads the file per LoadData call into game-global storage; the
/// bytes stay opaque here (an extractor or future effect owner interprets
/// them). A single retained load stands in for repeated identical reloads of
/// the immutable archive file.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BridgeTable {
    bytes: Vec<u8>,
}

impl BridgeTable {
    pub fn from_file(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Shared sector refresh written by Init when the bridge model name does not
/// start with L. Mirrors the game-global DAT_00646fa8 table (two nine-word
/// rows refreshed to 0xffff) and the six cleared words around DAT_00646f80.
/// Meanings are not interpreted; offsets and values are retained exactly.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BridgeSectors {
    pub rows: [[u32; 9]; 2],
    /// Cleared words at DAT_00646f80, 84, 8c, 90, 94, 98, 9c and a0, in order.
    pub cleared: [u32; 8],
}

impl BridgeSectors {
    pub(crate) fn refresh(&mut self) {
        for row in &mut self.rows {
            for word in row.iter_mut() {
                *word = 0xffff;
            }
        }
        self.cleared = [0; 8];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constructed(identity: u32) -> BridgeState {
        let mut state = BridgeState::allocation(BridgeSeed {
            bytes_00_193: [0xaa; 0x194],
        });
        state.complete_constructor(identity);
        state
    }

    #[test]
    fn constructor_stores_exact_control_words_and_flags() {
        let state = constructed(0x81000000);
        assert_eq!(state.byte(0x1c), 0x81);
        assert_eq!(state.byte(0x20), 0x81);
        for offset in [0x74, 0x78, 0x7c, 0x84, 0x88, 0x8c, 0x90, 0x94] {
            assert_eq!(state.word(offset), 0, "{offset:#x}");
        }
        assert_eq!(state.byte(0x5d), 0);
        assert_eq!(state.byte(0x4f), 0);
        assert_eq!(state.word(0x178), 0x3f5f66f3);
        assert_eq!(
            [
                state.word(0x160),
                state.word(0x164),
                state.word(0x168),
                state.word(0x16c),
                state.word(0x170)
            ],
            [120000, 4000, 30000, 10000, 20000]
        );
        assert_eq!(
            [
                state.word(0x17c),
                state.word(0x180),
                state.word(0x184),
                state.word(0x188)
            ],
            [0x71, 0x72, 0x73, 0x74]
        );
        assert_eq!([state.word(0x18c), state.word(0x190)], [0xb6, 0xb5]);
        assert_eq!(state.word(0x138), 7);
    }

    #[test]
    fn constructor_control_byte_follows_identity_high_byte() {
        let state = constructed(0x42000000);
        assert_eq!(state.byte(0x1c), 0x42);
        assert_eq!(state.byte(0x20), 0x42);
    }

    #[test]
    fn sibling_name_copies_and_increments_last_byte() {
        assert_eq!(
            derive_sibling_name(b"LLsklap01"),
            Some(b"LLsklap02".to_vec())
        );
        assert_eq!(derive_sibling_name(b"s"), Some(b"t".to_vec()));
        assert_eq!(derive_sibling_name(b"\xff"), Some(b"\x00".to_vec()));
        assert_eq!(derive_sibling_name(b""), None);
        assert!(model_name_starts_with_l(b"LLsklap01"));
        assert!(!model_name_starts_with_l(b"sklapx01"));
        assert!(!model_name_starts_with_l(b""));
    }

    #[test]
    fn sector_refresh_sets_table_and_clears_words() {
        let mut sectors = BridgeSectors::default();
        sectors.refresh();
        assert_eq!(sectors.rows, [[0xffff; 9]; 2]);
        assert_eq!(sectors.cleared, [0; 8]);
    }

    #[test]
    fn shutdown_handle_and_l_flag_round_trip() {
        let mut state = constructed(0x81000000);
        assert_eq!(state.shutdown_byte(), 0xaa);
        state.set_shutdown_byte(1);
        assert_eq!(state.shutdown_byte(), 1);
        state.set_frame_handle(0x10203040);
        assert_eq!(state.frame_handle(), 0x10203040);
        state.set_model_l_flag(1);
        assert_eq!(state.model_l_flag(), 1);
    }

    #[test]
    fn ferry_table_retains_opaque_bytes() {
        let table = BridgeTable::from_file(vec![4, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(table.bytes(), &[4, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(BridgeTable::default().bytes(), &[]);
    }
}
