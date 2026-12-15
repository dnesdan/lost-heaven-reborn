//! `C_pumper` (the petrol pump attendants, kind 25, 0x2ac bytes; mafia-re
//! c894500 game/actors/C_pumper.h:140-253 names the members) as typed
//! state, with its constructor and `LoadData`.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! vtable GAME 0x624990:
//! - `C_pumper::C_pumper` GAME 0x47c540 (mafia-re c894500
//!   game/actors/C_pumper.cpp:28-73, 100%; read with llvm-objdump
//!   0x47c540-0x47c6d9): the base constructor (0x405d20), `particle_timer`
//!   {0, 200}, the animation machine's constructor (0x40e010: its actor and
//!   model NULL), `ground_timer` and `wait_timer` {0, 200}, then the stores
//!   below in the binary's order, `GetAnimIndex(ANIM_BREATH01A)` (0x408760,
//!   `ecx = 1`) into `next_anim` then `anim`, the six sound ids
//!   `0x78 + i` with their sounds NULL, `sound_ids[0] = 30`, and
//!   `wait_timer.Reset(0)`;
//! - `C_pumper::LoadData` GAME 0x47c860 (mafia-re c894500
//!   game/actors/C_pumper.cpp:105-115, 100%): a version byte read and left
//!   alone, `home_node_id`, `pump_node_id`, `dabing_id`, `id`, then the
//!   0x18 bytes of `sound_ids`, each read on its own.
//!
//! The actual PS2 SLUS_206.71 SHA256
//! adf4944c5cdac23fcc4e9af9ef3ec1ba6234497e57cec2af2ff1a7a15c62a46f
//! corroborates the class name only, not the PC member layout.
//!
//! The constructor calls `GetAnimIndex(ANIM_BREATH01A)` (`GAME 0x408760`)
//! over the caller's [`crate::player_control::AnimationIndexTable`]
//! (`_anim_index_`, built by `InitAnimIndex` `GAME 0x4086b0` at process start,
//! mafia-re c894500 game/Main.cpp:1168): `0` when initialized over the
//! original catalog, or `u32::MAX` (`-1`) when `_anim_index_` is null.
//!
//! Members no constructor store and no ported function reaches (`state`
//! +0xd0, `camera_frame` +0x21c, `inv_matrix` +0x268 and the animation
//! machine's other members) are not represented; the allocation bytes are
//! not read.
#![forbid(unsafe_code)]

use crate::animation_set_store::AnimationSetKey;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::DynamicCollisionKey;
use crate::player_control::AnimationIndexTable;
use crate::police_state::PoliceTimer as STimer;
use crate::script_scheduler::ActorReferenceId;

/// `PUMPER_NUM_SOUNDS` (mafia-re c894500 game/actors/C_pumper.h:92).
pub const PUMPER_NUM_SOUNDS: usize = 6;
/// `PUMPER_SOUND_FIRST` and `PUMPER_SOUND_FIRST_ID` (mafia-re c894500
/// game/actors/C_pumper.h:89-90): the constructor's `0x78 + i`, then 30
/// for the first.
pub const PUMPER_SOUND_FIRST: i32 = 0x78;
pub const PUMPER_SOUND_FIRST_ID: i32 = 30;
/// `ANIM_BREATH01A`, the code the constructor and `GameInit` look up.
pub const ANIM_BREATH01A: u32 = 0x0001;
/// `ANIM_PUMPAR` and `ANIM_PUMPAR_HADICE` (the `_anim_info_` codes of
/// "pumpar.i3d" and "pumpar hadice.i3d"), which `GameInit` looks up.
pub const ANIM_PUMPAR: u32 = 0x0153;
pub const ANIM_PUMPAR_HADICE: u32 = 0x0154;
/// The pumping animation's notes `GameInit` takes `pump_time` from
/// (`PUMPER_NOTE_START_FUEL`/`END_FUEL`, mafia-re c894500
/// game/actors/C_pumper.h:65-66).
pub const PUMPER_NOTE_START_FUEL: i16 = 0x2a;
pub const PUMPER_NOTE_END_FUEL: i16 = 0x2b;

/// Allocation bytes of one 0x2ac-byte pumper object, as the factory gets
/// them. The constructor stores every represented member, so no byte is
/// read (see the module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PumperSeed {
    pub bytes_00_2ab: [u8; 0x2ac],
}

/// The embedded `C_animations_machine_de_luxe anims` (+0xe0): the constructor
/// (GAME `0x40e010`) nulls `actor` and `model`; `Init(C_actor *)` (`0x40e660`)
/// binds the actor and its `FRAME_MODEL` and clears the machine state.
#[derive(Clone, Debug, PartialEq)]
pub struct PumperAnimationMachine {
    pub actor: Option<ActorReferenceId>,
    pub model: Option<FrameKey>,
    pub machine: crate::animation_blending::AnimationMachine,
}

impl PumperAnimationMachine {
    /// GAME `0x40e010` constructor state (`actor = NULL`, `model = NULL`).
    pub fn uninitialized() -> Self {
        Self {
            actor: None,
            model: None,
            machine: crate::animation_blending::init_model_machine(None),
        }
    }

    /// GAME `0x40e660` `C_animations_machine_de_luxe::Init(C_actor *)`:
    /// binds the actor and its frame (`FrameKey`) and resets the blend/track
    /// state.
    pub fn init_actor(&mut self, actor: ActorReferenceId, model: Option<FrameKey>) {
        self.actor = Some(actor);
        self.model = model;
        self.machine = crate::animation_blending::init_actor_machine(
            Some(actor.identity()),
            model.map(|k| k.0),
        );
    }
}

/// The attendant's members (mafia-re c894500 game/actors/C_pumper.h:202-253
/// names and offsets).
#[derive(Clone, Debug, PartialEq)]
pub struct PumperState {
    /// +0x70 and +0x74: 2.0f and 0.5f from the constructor.
    pub walk_speed: f32,
    pub unknown_74: f32,
    /// +0x78 and +0x7c: the ids (`C_web_node::id`) of the node the
    /// attendant waits at and of the pump's node; 666 and 667.
    pub home_node_id: i32,
    pub pump_node_id: i32,
    /// +0x80, the script's and the frames' `%i`; 0.
    pub id: i32,
    /// +0x84, his words when he is done; 301004.
    pub dabing_id: i32,
    /// +0x88, the sound table's ids `InitSound` constructs from.
    pub sound_ids: [i32; PUMPER_NUM_SOUNDS],
    /// +0xa0 .. +0xa8: `cigaro_particle`, `breath_particle`,
    /// `xcigaro_particle`, -1 for none.
    pub particles: [i32; 3],
    /// +0xac.
    pub particle_timer: STimer,
    /// +0xb4, `InitSound`'s frames; NULL.
    pub sounds: [Option<SoundKey>; PUMPER_NUM_SOUNDS],
    /// +0xcc, saved and loaded only; 0.
    pub unknown_cc: f32,
    /// +0xd4, +0xd8: `_anim_info_` indices or `PUMPER_ANIM_*` ids (`uint`
    /// natively; `u32::MAX` for `-1`).
    pub anim: u32,
    pub next_anim: u32,
    /// +0xdc, +0xdd: `SetAnim`'s once (true) and use_track (false).
    pub anim_once: bool,
    pub anim_use_track: bool,
    /// +0xe0.
    pub anims: PumperAnimationMachine,
    /// +0x208, the hose's animation set; NULL.
    pub hadice_anim: Option<AnimationSetKey>,
    /// +0x20c, +0x210, +0x214: web nodes, by index into the web's nodes;
    /// NULL.
    pub node: Option<u32>,
    pub last_node: Option<u32>,
    pub unknown_214: Option<u32>,
    /// +0x218, "_pumpa%i"; NULL.
    pub pump_frame: Option<FrameKey>,
    /// +0x220, +0x224: the lower and upper collisions; NULL.
    pub colls: [Option<DynamicCollisionKey>; 2],
    /// +0x228.
    pub ground_timer: STimer,
    /// +0x230; 0.
    pub dabing_channel: i32,
    /// +0x234, the hose; +0x238 .. +0x244 the cigarettes' models
    /// (`cigaro`, `cigaro_box`, `xcigaro`, `xcigaro_box`); +0x248
    /// "_pumpa_pumpa%i"; all NULL.
    pub hadice: Option<FrameKey>,
    pub cigarettes: [Option<FrameKey>; 4],
    pub pumpa_pumpa: Option<FrameKey>,
    /// +0x24c, the car refuelled; NULL.
    pub car: Option<ActorReferenceId>,
    /// +0x250, +0x254, +0x258: 0, 0.0f, false.
    pub pump_time: u32,
    pub fuel_rate: f32,
    pub pumping: bool,
    /// +0x25c, after `Reset(0)`.
    pub wait_timer: STimer,
    /// +0x264; 0.
    pub repeats: u8,
    /// +0x2a8, the hose's parent; NULL.
    pub hadice_parent: Option<FrameKey>,
}

impl PumperState {
    /// GAME 0x47c540 `C_pumper::C_pumper` after the base constructor (see
    /// the module docs). The allocation is consumed, not read.
    pub(crate) fn construct(_allocation: PumperSeed, anim_index: &AnimationIndexTable) -> Self {
        let mut sound_ids = [0; PUMPER_NUM_SOUNDS];
        for (index, id) in sound_ids.iter_mut().enumerate() {
            *id = PUMPER_SOUND_FIRST + index as i32;
        }
        sound_ids[0] = PUMPER_SOUND_FIRST_ID;
        let breath = anim_index.get_anim_index(ANIM_BREATH01A) as u32;
        let mut wait_timer = STimer::new();
        wait_timer.reset(0);
        Self {
            walk_speed: f32::from_bits(0x4000_0000),
            unknown_74: f32::from_bits(0x3f00_0000),
            home_node_id: 0x29a,
            pump_node_id: 0x29b,
            id: 0,
            dabing_id: 0x497cc,
            sound_ids,
            particles: [-1; 3],
            particle_timer: STimer::new(),
            sounds: [None; PUMPER_NUM_SOUNDS],
            unknown_cc: 0.0,
            anim: breath,
            next_anim: breath,
            anim_once: true,
            anim_use_track: false,
            anims: PumperAnimationMachine::uninitialized(),
            hadice_anim: None,
            node: None,
            last_node: None,
            unknown_214: None,
            pump_frame: None,
            colls: [None; 2],
            ground_timer: STimer::new(),
            dabing_channel: 0,
            hadice: None,
            cigarettes: [None; 4],
            pumpa_pumpa: None,
            car: None,
            pump_time: 0,
            fuel_rate: 0.0,
            pumping: false,
            wait_timer,
            repeats: 0,
            hadice_parent: None,
        }
    }

    /// GAME 0x47c860 `C_pumper::LoadData` over one bounded reader: each
    /// `C_chunk::Read` that the chunk cannot satisfy leaves its member as
    /// it was. Returns nothing: the native result is always true.
    pub(crate) fn load_data(&mut self, reader: &mut crate::human_actor::ActorDataReader<'_>) {
        let mut version = [0u8; 1];
        reader.read_bounded(&mut version);
        for member in [
            &mut self.home_node_id,
            &mut self.pump_node_id,
            &mut self.dabing_id,
            &mut self.id,
        ] {
            let mut word = [0u8; 4];
            if reader.read_bounded(&mut word) {
                *member = i32::from_le_bytes(word);
            }
        }
        let mut block = [0u8; 4 * PUMPER_NUM_SOUNDS];
        if reader.read_bounded(&mut block) {
            let (chunks, _) = block.as_chunks::<4>();
            for (id, bytes) in self.sound_ids.iter_mut().zip(chunks) {
                *id = i32::from_le_bytes(*bytes);
            }
        }
    }

    /// FUNCTION: GAME 0x480f40, RVA 0x80f40 (`C_pumper::GetAnimName`, verified
    /// on `Game.exe` `0x480f40..0x480fa1` via `llvm-objdump`, jump table
    /// `0x480fa4` and strings `0x634504..0x634584`).
    ///
    /// Maps pumper-private animation IDs `0x10000..=0x10008` to their `.I3D`
    /// animation filenames, or `None` for any other code.
    pub fn get_anim_name(anim: u32) -> Option<&'static [u8]> {
        match anim {
            0x10000 => Some(b"Nuda01.I3D"),
            0x10001 => Some(b"Nuda02.I3D"),
            0x10002 => Some(b"Nuda03.I3D"),
            0x10003 => Some(b"NudaStativ.I3D"),
            0x10004 => Some(b"KurakZapaleni.I3D"),
            0x10005 => Some(b"KurakZahozeni.I3D"),
            0x10006 => Some(b"KurakPotahnuti.I3D"),
            0x10007 => Some(b"KurakLoop.I3D"),
            0x10008 => Some(b"turn1.I3D"),
            _ => None,
        }
    }

    /// FUNCTION: GAME 0x47f8e0, RVA 0x7f8e0 (`C_pumper::SetAnim`, verified on
    /// `Game.exe` `0x47f8e0..0x47f94e` via `llvm-objdump`): when
    /// `self.anim != self.next_anim`, resolves `self.next_anim` via
    /// `_anim_info_[next_anim].filename` (`next_anim < 0xffff`) or
    /// [`Self::get_anim_name`] (`next_anim >= 0xffff`), invokes
    /// `anims.SetAnim(name, false, false, self.anim_once, 4.0f, start,
    /// self.anim_use_track, false, NULL, false, -1)` if a name was resolved,
    /// and updates `self.anim = self.next_anim`.
    pub fn set_anim<B: crate::animation_blending::SetAnimBackend>(
        &mut self,
        start: f32,
        tracks: &mut crate::animation_blending::AnimationTracks,
        open_track: &mut crate::animation_blending::TrackFileOpen<'_>,
        backend: &mut B,
    ) -> Result<(), crate::animation_blending::SetAnimError<B::Error>> {
        if self.anim == self.next_anim {
            return Ok(());
        }
        let name = if self.next_anim < 0xffff {
            crate::animation_catalog::original_anim_info_name(self.next_anim as i32)
        } else {
            Self::get_anim_name(self.next_anim)
        };
        if let Some(name) = name {
            crate::animation_blending::set_anim(
                &mut self.anims.machine,
                name,
                crate::animation_blending::SetAnimParams {
                    stop_blended: false,
                    equal_time: false,
                    once: self.anim_once,
                    speed: f32::from_bits(0x4080_0000),
                    start,
                    use_track: self.anim_use_track,
                    load_track: false,
                    scale: None,
                    keep_track: false,
                    id: u32::MAX,
                },
                tracks,
                open_track,
                backend,
            )?;
        }
        self.anim = self.next_anim;
        Ok(())
    }

    /// Whether any member a `GameInit` stores holds a live owner: the frames,
    /// sounds, collisions, set or nodes it would make or find. The
    /// constructor and `LoadData` leave none.
    pub fn holds_game_init_state(&self) -> bool {
        self.sounds.iter().any(Option::is_some)
            || self.colls.iter().any(Option::is_some)
            || self.cigarettes.iter().any(Option::is_some)
            || self.hadice.is_some()
            || self.hadice_anim.is_some()
            || self.hadice_parent.is_some()
            || self.pump_frame.is_some()
            || self.pumpa_pumpa.is_some()
            || self.node.is_some()
            || self.last_node.is_some()
            || self.anims != PumperAnimationMachine::uninitialized()
    }
}

/// RVA 0x81840, VA 0x481840 (`C_pumper::ScriptCanPump`, mafia-re fe7e746
/// `game/actors/C_pumper.cpp:15-20`).
/// Already ported in the overlay as `game_housekeeping::script_can_pump`,
/// so this spelling carries no new function credit: same native, second host
/// spelling.
/// STUB: explicit Unsupported. The upstream stub body logs and returns 0; the
/// mission attendant lookup that decides `PUMPER_CAN_PUMP`/`PUMPER_BUSY`
/// (mafia-re fe7e746 `game/actors/C_pumper.h:7-10`) has no mission owner here,
/// so the stub literal 0 (neither servable nor busy) is returned.
pub fn pumper_script_can_pump_stub() -> i32 {
    0
}

/// RVA 0x805d0, VA 0x4805d0 (`C_pumper::CanPump`, mafia-re fe7e746
/// `game/actors/C_pumper.cpp:121-126`).
/// STUB: explicit Unsupported. The upstream stub body logs and returns 0; the
/// `C_car` service check has no car owner here, so the stub literal is
/// returned.
pub fn pumper_can_pump_stub() -> i32 {
    0
}

/// RVA 0x80190, VA 0x480190 (`C_pumper::Start`, mafia-re fe7e746
/// `game/actors/C_pumper.cpp:115-119`).
/// STUB: explicit Unsupported. Refuelling the car runs through the car/fuel
/// owners, which do not exist here, so no state is changed.
pub fn pumper_start_unsupported() {}

/// RVA 0x81190, VA 0x481190 (`C_pumper::SaveGameGetSize`, mafia-re fe7e746
/// `game/actors/C_pumper.cpp:101-106`).
/// STUB: explicit Unsupported. The upstream body delegates to
/// `C_actor::SaveGameGetSize`; the base chunk-size owner does not exist here,
/// so no size is reported.
pub fn pumper_savegame_size_unsupported() {}

/// RVA 0x811a0, VA 0x4811a0 (`C_pumper::SaveGameSave`, mafia-re fe7e746
/// `game/actors/C_pumper.cpp:108-113`).
/// STUB: explicit Unsupported. The save buffer cursor lives with the deferred
/// record owner, so no bytes are written.
pub fn pumper_savegame_save_unsupported() {}

/// RVA 0x813e0, VA 0x4813e0 (`C_pumper::SaveGameLoad`, mafia-re fe7e746
/// `game/actors/C_pumper.cpp:128-132`).
/// STUB: explicit Unsupported. The load buffer cursor lives with the deferred
/// record owner, so no bytes are consumed.
pub fn pumper_savegame_load_unsupported() {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human_actor::ActorDataReader;

    fn constructed() -> PumperState {
        let index = crate::animation_catalog::OriginalAnimationIndex::init_original();
        PumperState::construct(
            PumperSeed {
                bytes_00_2ab: [0xaa; 0x2ac],
            },
            index.table(),
        )
    }

    #[test]
    fn constructor_rva_7c540_stores_the_binary_values() {
        let state = constructed();
        assert_eq!(state.walk_speed.to_bits(), 0x4000_0000);
        assert_eq!(state.unknown_74.to_bits(), 0x3f00_0000);
        assert_eq!(
            (
                state.home_node_id,
                state.pump_node_id,
                state.id,
                state.dabing_id
            ),
            (666, 667, 0, 301004)
        );
        assert_eq!(state.sound_ids, [30, 0x79, 0x7a, 0x7b, 0x7c, 0x7d]);
        assert_eq!(state.particles, [-1; 3]);
        assert_eq!(
            (
                state.particle_timer.time_ms(),
                state.particle_timer.period_ms()
            ),
            (0, 200)
        );
        assert_eq!(
            (state.ground_timer.time_ms(), state.ground_timer.period_ms()),
            (0, 200)
        );
        // Reset(0) after the {0, 200} construction.
        assert_eq!(
            (state.wait_timer.time_ms(), state.wait_timer.period_ms()),
            (0, 0)
        );
        assert_eq!(state.unknown_cc.to_bits(), 0);
        assert_eq!((state.anim, state.next_anim), (0, 0));
        assert!(state.anim_once && !state.anim_use_track);
        assert_eq!((state.pump_time, state.fuel_rate.to_bits()), (0, 0));
        assert!(!state.pumping);
        assert_eq!((state.dabing_channel, state.repeats), (0, 0));
        assert!(!state.holds_game_init_state());

        // Before InitAnimIndex (_anim_index_ == NULL), GetAnimIndex returns -1.
        let null_index = AnimationIndexTable::from_existing_entries(None).unwrap();
        let pre_init = PumperState::construct(
            PumperSeed {
                bytes_00_2ab: [0xaa; 0x2ac],
            },
            &null_index,
        );
        assert_eq!((pre_init.anim, pre_init.next_anim), (u32::MAX, u32::MAX));
    }

    #[test]
    fn holds_game_init_state_reports_each_owned_game_init_member() {
        let mut with_node = constructed();
        with_node.last_node = Some(7);
        assert!(with_node.holds_game_init_state());

        let mut with_machine = constructed();
        with_machine.anims.actor =
            Some(crate::script_lookup::ActorLifetime::for_existing(1).reference());
        assert!(with_machine.holds_game_init_state());
    }

    #[test]
    fn load_data_rva_7c860_reads_each_member_in_order_and_keeps_short_tails() {
        let mut payload = vec![0x7fu8];
        for word in [670i32, 669, 300748, 2] {
            payload.extend(word.to_le_bytes());
        }
        for id in [30i32, 0x79, 0x7a, 0x7b, 0x7c, 0x7d] {
            payload.extend((id + 1).to_le_bytes());
        }
        let mut state = constructed();
        let mut reader = ActorDataReader::new(&payload);
        state.load_data(&mut reader);
        assert_eq!(reader.position(), 41);
        assert_eq!(
            (
                state.home_node_id,
                state.pump_node_id,
                state.dabing_id,
                state.id
            ),
            (670, 669, 300748, 2)
        );
        assert_eq!(state.sound_ids, [31, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e]);
        // A payload ending inside the sound block keeps the old ids, and a
        // word cut short keeps that member.
        let mut fresh = constructed();
        let mut reader = ActorDataReader::new(&payload[..20]);
        fresh.load_data(&mut reader);
        assert_eq!(reader.position(), 17);
        assert_eq!(fresh.id, 2);
        assert_eq!(fresh.sound_ids, constructed().sound_ids);
        let mut cut = constructed();
        let mut reader = ActorDataReader::new(&payload[..7]);
        cut.load_data(&mut reader);
        assert_eq!((cut.home_node_id, cut.pump_node_id), (670, 667));
    }

    #[test]
    fn get_anim_name_rva_80f40_matches_binary_switch_table() {
        // GAME 0x480f40, jump table 0x480fa4, strings 0x634504..0x634584.
        let expected: [(u32, &[u8]); 9] = [
            (0x10000, b"Nuda01.I3D"),
            (0x10001, b"Nuda02.I3D"),
            (0x10002, b"Nuda03.I3D"),
            (0x10003, b"NudaStativ.I3D"),
            (0x10004, b"KurakZapaleni.I3D"),
            (0x10005, b"KurakZahozeni.I3D"),
            (0x10006, b"KurakPotahnuti.I3D"),
            (0x10007, b"KurakLoop.I3D"),
            (0x10008, b"turn1.I3D"),
        ];
        for (code, name) in expected {
            assert_eq!(PumperState::get_anim_name(code), Some(name));
        }
        assert_eq!(PumperState::get_anim_name(0x0ffff), None);
        assert_eq!(PumperState::get_anim_name(0x10009), None);
        assert_eq!(PumperState::get_anim_name(u32::MAX), None);
    }

    #[test]
    fn set_anim_rva_7f8e0_dispatches_catalog_and_private_names_and_updates_anim() {
        // GAME 0x47f8e0: skips when anim == next_anim; < 0xffff looks up
        // _anim_info_, >= 0xffff calls GetAnimName (0x480f40), passes
        // speed = 4.0f / id = -1, then assigns anim = next_anim.
        #[derive(Default)]
        struct Capture {
            names: Vec<Vec<u8>>,
            options: Vec<u32>,
            blends: Vec<(u32, f32)>,
            ticks: Vec<i32>,
            times: Vec<(u32, i32)>,
        }
        impl crate::animation_blending::SetAnimBackend for Capture {
            type Set = u32;
            type Error = ();
            fn model_pos(&mut self) -> Result<[f32; 3], ()> {
                Ok([0.0; 3])
            }
            fn model_local_matrix(&mut self) -> Result<[[f32; 4]; 4], ()> {
                Ok([
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ])
            }
            fn create_anim_set(&mut self, name: &[u8]) -> Result<Option<u32>, ()> {
                self.names.push(name.to_vec());
                Ok(Some(1))
            }
            fn release_anim_set(&mut self, _: u32) -> Result<(), ()> {
                Ok(())
            }
            fn set_anim_options(&mut self, _: u32, options: u32) -> Result<(), ()> {
                self.options.push(options);
                Ok(())
            }
            fn anim_set_end_time(&self, _: u32) -> Result<i32, ()> {
                Ok(1000)
            }
            fn anim_base_delta(&self, _: u32) -> Result<[f32; 3], ()> {
                Ok([0.0; 3])
            }
            fn model_set_animation(&mut self, _: u32, _: u32, _: f32, _: i32) -> Result<(), ()> {
                Ok(())
            }
            fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), ()> {
                self.blends.push((slot, blend));
                Ok(())
            }
            fn model_stop_animation(&mut self, _: u32) -> Result<(), ()> {
                Ok(())
            }
            fn model_animation_set_end_time(&self, _: u32) -> Result<Option<i32>, ()> {
                Ok(Some(1000))
            }
            fn model_anim_time(&self, _: u32) -> Result<i32, ()> {
                Ok(0)
            }
            fn model_set_anim_time(&mut self, slot: u32, time: i32) -> Result<(), ()> {
                self.times.push((slot, time));
                Ok(())
            }
            fn model_tick(&mut self, delta: i32) -> Result<(), ()> {
                self.ticks.push(delta);
                Ok(())
            }
        }

        let mut pumper = constructed();
        let actor = crate::script_lookup::ActorLifetime::for_existing(5).reference();
        pumper.anims.init_actor(actor, Some(FrameKey(9)));
        let mut tracks = crate::animation_blending::AnimationTracks::default();
        let mut no_open = |_: &str| Ok(None);
        let mut cap = Capture::default();

        // Initially anim == next_anim == 0: no-op.
        pumper
            .set_anim(0.0, &mut tracks, &mut no_open, &mut cap)
            .unwrap();
        assert!(cap.names.is_empty());

        // GameInit pattern: anim = -1, next_anim = 0 (ANIM_BREATH01A -> "breath01a.i3d").
        pumper.anim = u32::MAX;
        pumper.next_anim = 0;
        pumper.anim_once = true;
        pumper.anim_use_track = false;
        pumper
            .set_anim(0.0, &mut tracks, &mut no_open, &mut cap)
            .unwrap();
        assert_eq!(cap.names, vec![b"breath01a.i3d".to_vec()]);
        assert_eq!(cap.options, vec![crate::animation_blending::I3DANIMOP_ONCE]);
        assert_eq!(cap.ticks, vec![0]);
        assert_eq!(cap.times, vec![(0, 0)]);
        assert_eq!(pumper.anim, 0);
        assert_eq!(pumper.anims.machine.anim0_id, u32::MAX);

        // Private pumper animation 0x10008 -> "turn1.I3D" with speed 4.0 -> -4.0 into slot 1.
        pumper.next_anim = 0x10008;
        pumper.anim_once = false;
        pumper
            .set_anim(-1.0, &mut tracks, &mut no_open, &mut cap)
            .unwrap();
        assert_eq!(cap.names[1], b"turn1.I3D");
        assert_eq!(cap.options[1], crate::animation_blending::I3DANIMOP_LOOP);
        assert_eq!(pumper.anims.machine.blend_speed, -4.0);
        assert_eq!(pumper.anim, 0x10008);

        // Unknown private code (and boundary 0xffff / out-of-range catalog index 600)
        // still update anim = next_anim without calling SetAnim.
        for code in [0x10099, 0xffff, 600] {
            pumper.next_anim = code;
            pumper
                .set_anim(0.0, &mut tracks, &mut no_open, &mut cap)
                .unwrap();
            assert_eq!(cap.names.len(), 2);
            assert_eq!(pumper.anim, code);
        }
    }

    #[test]
    fn script_can_pump_second_spelling_returns_stub_zero() {
        // Same native as overlay-ported script_can_pump (RVA 0x81840): no credit.
        assert_eq!(pumper_script_can_pump_stub(), 0);
    }

    #[test]
    fn can_pump_rva_805d0_returns_stub_zero() {
        // STUB: GAME 0x4805d0 (VA 0x4805d0), mafia-re fe7e746
        // game/actors/C_pumper.cpp:121-126: car owner deferred.
        assert_eq!(pumper_can_pump_stub(), 0);
    }

    #[test]
    fn start_rva_80190_is_unsupported_stub() {
        // STUB: GAME 0x480190 (VA 0x480190), mafia-re fe7e746
        // game/actors/C_pumper.cpp:115-119: car/fuel owners deferred.
        pumper_start_unsupported();
    }

    #[test]
    fn savegame_size_rva_81190_is_unsupported_stub() {
        // STUB: GAME 0x481190 (VA 0x481190), mafia-re fe7e746
        // game/actors/C_pumper.cpp:101-106: base chunk owner deferred.
        pumper_savegame_size_unsupported();
    }

    #[test]
    fn savegame_save_rva_811a0_is_unsupported_stub() {
        // STUB: GAME 0x4811a0 (VA 0x4811a0), mafia-re fe7e746
        // game/actors/C_pumper.cpp:108-113: record owner deferred.
        pumper_savegame_save_unsupported();
    }

    #[test]
    fn savegame_load_rva_813e0_is_unsupported_stub() {
        // STUB: GAME 0x4813e0 (VA 0x4813e0), mafia-re fe7e746
        // game/actors/C_pumper.cpp:128-132: record owner deferred.
        pumper_savegame_load_unsupported();
    }
}
