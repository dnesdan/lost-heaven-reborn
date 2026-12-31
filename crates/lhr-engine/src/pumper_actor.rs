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
//! Members no constructor store reaches are initialized to zero/identity on
//! construction and populated by `C_pumper::GameInit` (`state` +0xd0,
//! `camera_frame` +0x21c, `inv_matrix` +0x268, `coll_objects` backing
//! `colls[0..2]` +0x220..+0x228); the allocation bytes are not read.
#![forbid(unsafe_code)]

use crate::animation_set_store::AnimationSetKey;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_callback::FrameCallbackToken;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionObject, DynamicCollisionResolver, GameCollision,
    SessionCollisionQueryError,
};
use crate::native_precision;
use crate::native_transform::{
    try_vector_angle_to, vector_dot, vector_length, vector_sub, SMatrix,
};
use crate::player_control::AnimationIndexTable;
use crate::police_state::PoliceTimer as STimer;
use crate::script_scheduler::ActorReferenceId;

/// `C_pumper::CanPump` result codes (`C_pumper.h:15-16`).
pub const PUMPER_CAN_PUMP: i32 = 1;
pub const PUMPER_BUSY: i32 = 2;

/// `C_pumper::state` values (`C_pumper.h:23-40`).
pub const PUMPER_STATE_WALK: u32 = 0;
/// `PUMPER_STATE_IDLE` (`1`, verified at `Game.exe` `0x47dd3d`: `movl $0x1, 0xd0(%ebp)`).
pub const PUMPER_STATE_IDLE: u32 = 1;
pub const PUMPER_STATE_TURN: u32 = 2;
pub const PUMPER_STATE_UNKNOWN_3: u32 = 3;
pub const PUMPER_STATE_TALK_PREPARE: u32 = 4;
pub const PUMPER_STATE_PUMP: u32 = 5;
pub const PUMPER_STATE_TALK: u32 = 6;
pub const PUMPER_STATE_START: u32 = 7;
pub const PUMPER_STATE_PLAYER_TALK: u32 = 8;
pub const PUMPER_STATE_PLAYER_REPLY: u32 = 9;
pub const PUMPER_STATE_AT_PUMP: u32 = 0xa;
pub const PUMPER_STATE_NUDA_PLAY: u32 = 0xb;
pub const PUMPER_STATE_NUDA_WAIT: u32 = 0xc;
pub const PUMPER_STATE_SMOKE_LOOP: u32 = 0xd;
pub const PUMPER_STATE_SMOKE_PUFF: u32 = 0xe;
pub const PUMPER_STATE_SMOKE_LIGHT: u32 = 0xf;
pub const PUMPER_STATE_SMOKE_TOSS: u32 = 0x10;
pub const PUMPER_STATE_PANIC: u32 = 0x11;

/// Speech ID played by `C_pumper::Start` (`C_pumper.h:57`).
pub const PUMPER_SPEECH_SERVE: u32 = 28_940_023;
/// Particle effect ID created on load in smoking states (`C_pumper.h:83`).
pub const PUMPER_PARTICLE_CIGARO: i32 = 0x18;

/// `C_pumper::CanPump` limits and HUD text IDs (`C_pumper.h:95-100`).
pub const PUMPER_FUEL_RANGE: f32 = 6.0;
pub const PUMPER_CAR_RANGE: f32 = 4.0;
pub const PUMPER_CAR_SPEED: f32 = 0.1001;
pub const PUMPER_CAR_ANGLE: f32 = core::f32::consts::FRAC_PI_4;
pub const PUMPER_TEXT_POLICE: u32 = 0x325;
pub const PUMPER_TEXT_PARK: u32 = 0x324;

/// Packed `S_actor_savegame` header version and size (`C_actor.h:147-161`).
pub const ACTOR_SAVEGAME_VERSION: u8 = 3;
pub const ACTOR_SAVEGAME_SIZE: usize = 13;
/// `S_pumper_savegame` version and 4-byte-aligned size (`C_pumper.h:106-135`).
pub const PUMPER_SAVEGAME_VERSION: u8 = 5;
pub const PUMPER_SAVEGAME_SIZE: usize = 0x60;
/// Total `C_pumper::SaveGameGetSize` wire size (`13 + 96 = 109` bytes).
pub const PUMPER_TOTAL_SAVEGAME_SIZE: usize = ACTOR_SAVEGAME_SIZE + PUMPER_SAVEGAME_SIZE;
/// Native callback pointer `pumper_notify_callback` (`GAME 0x4809c0`, passed
/// with `LS3D_CALLBACK_NOTE = 0x200` at `Game.exe` `0x47e609..0x47e614`).
pub const PUMPER_NOTIFY_CALLBACK_TOKEN: FrameCallbackToken = FrameCallbackToken(0x0048_09c0);
/// Dynamic collision selector mask passed by `C_pumper::ground` (`Game.exe`
/// `0x47f865`: `pushl $0xffdffffe`).
pub const PUMPER_GROUND_SELECTOR: i32 = 0xffdf_fffe_u32 as i32;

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
    /// +0xd0, `E_pumper_state` (`PUMPER_STATE_IDLE = 1` stored by `GameInit`
    /// at GAME `0x47dd3d`; unwritten by the constructor, seeded to 0).
    pub state: u32,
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
    /// +0x21c, "_pumpa_camera%i"; NULL.
    pub camera_frame: Option<FrameKey>,
    /// +0x220, +0x224: the upper sphere and lower OBB collisions; NULL.
    pub colls: [Option<DynamicCollisionKey>; 2],
    /// Owned `tDynamicCollObject` storage for `colls[0]` (sphere) and
    /// `colls[1]` (OBB), matching native `new tDynamicCollObject` at
    /// GAME `0x47e33d` and `0x47e426`.
    pub coll_objects: [Option<DynamicCollisionObject>; 2],
    /// Host tracking of the `"notify"` child frame when `GameInit` installs
    /// [`PUMPER_NOTIFY_CALLBACK_TOKEN`] (`GAME 0x47e5ee..0x47e616`), so host
    /// disposal can clear the callback cleanly.
    pub notify_frame: Option<FrameKey>,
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
    /// +0x268, `inv_matrix`: `frame->GetMatrix().Invert()` written by
    /// `GameInit` at GAME `0x47e3f0..0x47e41b` and referenced by
    /// `colls[0..2].inv_matrix`.
    pub inv_matrix: SMatrix,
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
            state: 0,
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
            camera_frame: None,
            colls: [None; 2],
            coll_objects: [None, None],
            notify_frame: None,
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
            inv_matrix: SMatrix::identity(),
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

    /// GAME 0x480e20 (`C_pumper::InitSounds`, RVA `0x80e20`, mafia-re c894500
    /// `game/actors/C_pumper.cpp:1148-1152`): loops `i = 0..6`, calling
    /// [`Self::init_sound`] for each slot.
    pub fn init_sounds<B: PumperSoundBackend>(&mut self, backend: &mut B) -> Result<(), B::Error> {
        for i in 0..PUMPER_NUM_SOUNDS as u32 {
            self.init_sound(i, backend)?;
        }
        Ok(())
    }

    /// GAME 0x480e40 (`C_pumper::InitSound`, RVA `0x80e40`, mafia-re c894500
    /// `game/actors/C_pumper.cpp:1155-1174`, verified with `llvm-objdump
    /// 0x480e40..0x480ef5`):
    /// 1. Unsigned `index >= 6` or `self.sounds[index].is_some()` -> return.
    /// 2. `act_mission->FrmActBuff_GetActorSound(this, index)` (GAME `0x546aa0`);
    ///    when found, stores it and returns immediately (no `SetOn`/`SetLoop`/`LinkTo`).
    /// 3. `driver->CreateFrame(FRAME_SOUND = 4)` -> stored in `self.sounds[index]`;
    ///    if `sound_table.ConstructSound(sound, self.sound_ids[index])` (GAME `0x55f820`)
    ///    returns `false`, calls `sound->Release()` and clears `self.sounds[index]`.
    /// 4. If `self.sounds[index]` is live: `SetOn(false)`, `SetLoop(false)`,
    ///    `LinkTo(self.frame, 0)`, in exact binary order.
    pub fn init_sound<B: PumperSoundBackend>(
        &mut self,
        index: u32,
        backend: &mut B,
    ) -> Result<(), B::Error> {
        if index >= PUMPER_NUM_SOUNDS as u32 {
            return Ok(());
        }
        let slot = index as usize;
        if self.sounds[slot].is_some() {
            return Ok(());
        }
        if let Some(buffered) = backend.get_actor_sound(index as i32) {
            self.sounds[slot] = Some(buffered);
            return Ok(());
        }
        let Some(sound) = backend.create_sound_frame()? else {
            return Ok(());
        };
        self.sounds[slot] = Some(sound);
        let id = self.sound_ids[slot] as u32;
        if !backend.construct_sound(sound, id)? {
            backend.release_sound_frame(sound)?;
            self.sounds[slot] = None;
            return Ok(());
        }
        backend.set_sound_on(sound, false)?;
        backend.set_sound_loop(sound, false)?;
        backend.link_sound_to_actor(sound)?;
        Ok(())
    }

    /// GAME 0x480f00 (`C_pumper::ReleaseSounds`, RVA `0x80f00`, mafia-re c894500
    /// `game/actors/C_pumper.cpp:1177-1187`, verified with `llvm-objdump
    /// 0x480f00..0x480f33`): for `i = 0..6`, moves each live `self.sounds[i]`
    /// into `act_mission->FrmActBuff_StoreActorSound(this, i, sound)` (GAME
    /// `0x546830`) and sets `self.sounds[i] = None` after the store succeeds
    /// (matching `0x480f1c..0x480f21`; a refused duplicate store keeps the live
    /// sound in `self.sounds[i]` so it is never orphaned).
    pub fn release_sounds<B: PumperSoundBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), B::Error> {
        for (i, slot) in self.sounds.iter_mut().enumerate() {
            if let Some(sound) = *slot {
                backend.store_actor_sound(i as i32, sound)?;
                *slot = None;
            }
        }
        Ok(())
    }

    /// GAME `0x47f830` (RVA `0x7f830`, `C_pumper::ground`, verified on
    /// `Game.exe` `0x47f830..0x47f8d4` via `llvm-objdump`):
    /// 1. `gifCollision.DynSetNextCollOwnerMult(&colls[0], 2, 0)` (`0x5c3d60`)
    /// 2. `origin = [pos[0], pos[1] + 1.0f, pos[2]]`, `delta = [0.0f, -2.5f, 0.0f]`
    /// 3. `gifCollision.TestLineV(origin, delta, &hit_pos, &hit_normal, 0xffdffffe, 0)`
    ///    (`0x5d5910` -> `_TestLineV` `0x5c6b10`)
    /// 4. `gifCollision.DynSetNextCollOwner(NULL, 0)` (`0x5c3d10`)
    /// 5. If `TestLineV` hit, copies `hit_pos` verbatim into `actor_pos`
    ///    (without calling `frame->SetPos`).
    pub fn ground<R: DynamicCollisionResolver + ?Sized>(
        &self,
        actor_pos: &mut [f32; 3],
        collision: &mut GameCollision,
        resolver: &mut R,
    ) -> Result<Option<[f32; 3]>, SessionCollisionQueryError<R::Error>> {
        let mut own_keys = [DynamicCollisionKey::Actor {
            actor: ActorReferenceId::from_existing(0),
            slot: 0,
        }; 2];
        let mut count = 0usize;
        for coll in self.colls.into_iter().flatten() {
            own_keys[count] = coll;
            count += 1;
        }
        collision.dyn_set_next_coll_owner_mult(Some(&own_keys[..count]), 0);
        let request = CollisionLineRequest {
            origin: [
                actor_pos[0],
                native_precision::add(actor_pos[1], f32::from_bits(0x3f80_0000)),
                actor_pos[2],
            ],
            delta: [0.0, f32::from_bits(0xc020_0000), 0.0],
            selector: PUMPER_GROUND_SELECTOR,
            reject_mask: 0,
        };
        let mut outputs = CollisionLineOutputs {
            point: Some([0.0; 3]),
            normal: Some([0.0; 3]),
        };
        let mut traversal = CollisionTraversalState::default();
        let hit = collision.test_line_v(&request, &mut outputs, &mut traversal, resolver);
        collision.dyn_set_next_coll_owner(None, 0);
        if hit?.is_some() {
            if let Some(point) = outputs.point {
                *actor_pos = point;
                Ok(Some(point))
            } else {
                Ok(None)
            }
        } else {
            Ok(None)
        }
    }

    /// GAME `0x4805d0` (RVA `0x805d0`, `C_pumper::CanPump`, mafia-re
    /// `game/actors/C_pumper.cpp:984-1019`):
    /// returns `0` when no `pump_frame`, in `PUMPER_STATE_PANIC`, or the car's
    /// world fuel-cap position is farther than `PUMPER_FUEL_RANGE` (6.0 m) from
    /// `pump_frame`; returns `PUMPER_BUSY` (2) with `PUMPER_TEXT_POLICE` when
    /// police/office chase is active; returns `PUMPER_CAN_PUMP` (1) when the
    /// car is within `PUMPER_CAR_RANGE` (4.0 m), speed <= `PUMPER_CAR_SPEED`
    /// (0.1001), and heading angle <= `PUMPER_CAR_ANGLE` (pi/4), otherwise
    /// `PUMPER_BUSY` (flashing `PUMPER_TEXT_PARK` when too far or misaligned).
    pub fn can_pump<B: PumperServiceBackend + ?Sized>(
        &self,
        car: ActorReferenceId,
        backend: &mut B,
    ) -> i32 {
        let Some(pump_frame) = self.pump_frame else {
            return 0;
        };
        if self.state == PUMPER_STATE_PANIC {
            return 0;
        }
        let pump_pos = backend.frame_pos(pump_frame);
        let fuel_world = backend
            .car_model_matrix(car)
            .transform_point(backend.car_fuel_pos(car));
        let fuel_dist = vector_length(vector_sub(pump_pos, fuel_world));
        if fuel_dist.is_nan() || fuel_dist > PUMPER_FUEL_RANGE {
            return 0;
        }
        if backend.car_has_driver(car) && backend.police_chasing_player_for_pumper() {
            backend.race_flash_text(PUMPER_TEXT_POLICE, 4.0);
            return PUMPER_BUSY;
        }
        if backend.office_chase_active_for_car(car) {
            backend.race_flash_text(PUMPER_TEXT_POLICE, 4.0);
            return PUMPER_BUSY;
        }
        let car_pos = backend.car_pos(car);
        let car_dist = vector_length(vector_sub(pump_pos, car_pos));
        if car_dist <= PUMPER_CAR_RANGE {
            if backend.car_speed(car) <= PUMPER_CAR_SPEED {
                let pump_dir = backend.frame_dir(pump_frame);
                let car_dir = backend.car_dir(car);
                let angle = pumper_vector_angle_to(car_dir, pump_dir);
                if angle <= PUMPER_CAR_ANGLE {
                    return PUMPER_CAN_PUMP;
                }
                backend.race_flash_text(PUMPER_TEXT_PARK, 4.0);
            }
            return PUMPER_BUSY;
        }
        backend.race_flash_text(PUMPER_TEXT_PARK, 4.0);
        PUMPER_BUSY
    }

    /// GAME `0x480190` (RVA `0x80190`, `C_pumper::Start`, mafia-re
    /// `game/actors/C_pumper.cpp:926-977`):
    /// if `CanPump(car) != 0`, enters `PUMPER_STATE_START`, starts
    /// `PUMPER_SPEECH_SERVE`, hides cigarettes and destroys active particles,
    /// aligns and snaps the car's fuel cap horizontally onto `pump_frame`,
    /// activates and locks the car with engine off, locks player controls if
    /// driven by the player, pushes the pump camera targeting `"base"`, and
    /// binds `self.car = Some(car)`.
    pub fn start<B: PumperServiceBackend + ?Sized>(
        &mut self,
        car: ActorReferenceId,
        anim_index: &AnimationIndexTable,
        backend: &mut B,
    ) -> bool {
        if self.can_pump(car, backend) == 0 {
            return false;
        }
        let Some(pump_frame) = self.pump_frame else {
            return false;
        };
        self.state = PUMPER_STATE_START;
        self.next_anim = anim_index.get_anim_index(ANIM_BREATH01A) as u32;
        self.anim_once = false;
        self.anim_use_track = false;
        self.dabing_channel = backend.dabing_get_free_channel();
        backend.dabing_set_model_self(self.dabing_channel);
        backend.dabing_speak(self.dabing_channel, PUMPER_SPEECH_SERVE, false, 0);
        for cig in self.cigarettes.into_iter().flatten() {
            backend.set_frame_on(cig, false);
        }
        for particle in self.particles {
            if particle != -1 {
                backend.destroy_particle(particle);
            }
        }
        backend.car_deactivate(car, 0);
        let pump_dir = backend.frame_dir(pump_frame);
        backend.car_set_frame_dir(car, pump_dir, 0.0);
        backend.car_frame_update(car);
        backend.car_reset(car, 0.0, false);
        backend.car_deactivate(car, 0);
        let fuel_world = backend
            .car_model_matrix(car)
            .transform_point(backend.car_fuel_pos(car));
        let fp = backend.frame_pos(pump_frame);
        let cur_pos = backend.car_frame_pos(car);
        let snapped_pos = [
            cur_pos[0] - (fuel_world[0] - fp[0]),
            cur_pos[1],
            cur_pos[2] - (fuel_world[2] - fp[2]),
        ];
        backend.car_set_frame_pos(car, snapped_pos);
        backend.car_reset(car, 0.0, false);
        backend.car_set_active(car);
        backend.car_increment_locks(car);
        backend.car_set_engine_on(car, false, true);
        if backend.car_driver_is_player(car) {
            backend.player_lock_controls(car, true);
        }
        backend.camera_push_mode();
        if let Some(cam_frame) = self.camera_frame {
            let look = backend.frame_pos(cam_frame);
            backend.camera_set_look_to_base(look);
        }
        self.car = Some(car);
        true
    }

    /// GAME `0x481190` (RVA `0x81190`, `C_pumper::SaveGameGetSize`, mafia-re
    /// `game/actors/C_pumper.cpp:1264-1267`):
    /// `C_actor::SaveGameGetSize()` (`sizeof(S_actor_savegame) = 13` for non-car
    /// actors) + `sizeof(S_pumper_savegame)` (`0x60 = 96`) = `109` (`0x6d`).
    pub fn save_game_get_size(&self) -> i32 {
        PUMPER_TOTAL_SAVEGAME_SIZE as i32
    }

    /// GAME `0x4811a0` (RVA `0x811a0`, `C_pumper::SaveGameSave`, mafia-re
    /// `game/actors/C_pumper.cpp:1271-1327`):
    /// writes the 13-byte `S_actor_savegame` header followed by the 96-byte
    /// `S_pumper_savegame` record (`PUMPER_SAVEGAME_VERSION = 5`) in exact
    /// native little-endian layout. Returns `false` if `buf.len() < 109`.
    pub fn save_game_save<B: PumperSaveGameBackend + ?Sized>(
        &self,
        base: &PumperActorBaseSave,
        buf: &mut [u8],
        backend: &B,
    ) -> bool {
        if buf.len() < PUMPER_TOTAL_SAVEGAME_SIZE {
            return false;
        }
        // S_actor_savegame (13 bytes, packed, C_actor.h:147-156)
        buf[0x00] = ACTOR_SAVEGAME_VERSION;
        buf[0x01] = base.act_state;
        buf[0x02..0x06].copy_from_slice(&base.number.to_le_bytes());
        buf[0x06] = u8::from(base.alive);
        buf[0x07] = u8::from(base.dead);
        buf[0x08] = u8::from(base.frame_on);
        buf[0x09..0x0d].copy_from_slice(&0i32.to_le_bytes());

        // S_pumper_savegame (0x60 bytes at offset 0x0d, C_pumper.h:109-135)
        let s = &mut buf[ACTOR_SAVEGAME_SIZE..PUMPER_TOTAL_SAVEGAME_SIZE];
        s.fill(0);
        s[0x00] = PUMPER_SAVEGAME_VERSION;
        s[0x04..0x08].copy_from_slice(&self.unknown_cc.to_le_bytes());
        s[0x08..0x0c].copy_from_slice(&(self.state as i32).to_le_bytes());
        write_vec3_le(&mut s[0x0c..0x18], base.pos);
        write_vec3_le(&mut s[0x18..0x24], base.dir);
        s[0x24..0x28].copy_from_slice(&self.next_anim.to_le_bytes());
        s[0x28] = u8::from(self.anim_once);
        s[0x29] = u8::from(self.anim_use_track);
        let (anim_time, anim_len) = backend.active_anim_time();
        let anim_frac = if anim_len != 0 {
            (anim_time as f32) / (anim_len as f32)
        } else {
            0.0
        };
        s[0x2c..0x30].copy_from_slice(&anim_frac.to_le_bytes());
        let model_anim_time = self
            .hadice
            .map_or(0, |hadice| backend.model_anim_time(hadice, 0));
        s[0x30..0x34].copy_from_slice(&model_anim_time.to_le_bytes());
        let node_idx = self.node.map_or(-1i32, |idx| idx as i32);
        let last_node_idx = self.last_node.map_or(-1i32, |idx| idx as i32);
        let unknown_214_idx = self.unknown_214.map_or(-1i32, |idx| idx as i32);
        let car_num = self
            .car
            .and_then(|c| backend.car_actor_number(c))
            .unwrap_or(-1i32);
        s[0x34..0x38].copy_from_slice(&node_idx.to_le_bytes());
        s[0x38..0x3c].copy_from_slice(&last_node_idx.to_le_bytes());
        s[0x3c..0x40].copy_from_slice(&unknown_214_idx.to_le_bytes());
        s[0x40..0x44].copy_from_slice(&car_num.to_le_bytes());
        s[0x44..0x48].copy_from_slice(&(self.pump_time as i32).to_le_bytes());
        s[0x48..0x4c].copy_from_slice(&self.fuel_rate.to_le_bytes());
        s[0x4c] = u8::from(self.pumping);
        s[0x50..0x54].copy_from_slice(&self.wait_timer.period_ms().to_le_bytes());
        s[0x54..0x58].copy_from_slice(&self.wait_timer.time_ms().to_le_bytes());
        s[0x58] = self.repeats;
        s[0x59] = u8::from(self.cigarettes[0].is_some_and(|frame| backend.is_frame_on(frame)));
        s[0x5a] = u8::from(self.cigarettes[1].is_some_and(|frame| backend.is_frame_on(frame)));
        s[0x5b] = u8::from(self.cigarettes[2].is_some_and(|frame| backend.is_frame_on(frame)));
        s[0x5c] = u8::from(self.cigarettes[3].is_some_and(|frame| backend.is_frame_on(frame)));
        true
    }

    /// GAME `0x4813e0` (RVA `0x813e0`, `C_pumper::SaveGameLoad`, mafia-re
    /// `game/actors/C_pumper.cpp:1333-1421`):
    /// validates `ACTOR_SAVEGAME_VERSION` (`3`) and `PUMPER_SAVEGAME_VERSION`
    /// (`5`), restores actor and pumper state (leaving `pump_time` untouched as
    /// in native), restores animations, web nodes, car reference, timer,
    /// cigarette visibility (including native's `xcigaro`/`xcigaro_box` slip),
    /// state-dependent car/camera/particle/panic side effects, hidden-pump hose
    /// check, and final `Update(0)`.
    pub fn save_game_load<B: PumperSaveGameBackend + ?Sized>(
        &mut self,
        base: &mut PumperActorBaseSave,
        buf: &[u8],
        backend: &mut B,
    ) -> bool {
        if buf.len() < PUMPER_TOTAL_SAVEGAME_SIZE {
            return false;
        }
        // S_actor_savegame
        if buf[0x00] != ACTOR_SAVEGAME_VERSION {
            return false;
        }
        let act_state = buf[0x01];
        let number = read_i32_le(buf, 0x02);
        let alive = buf[0x06] != 0;
        let dead = buf[0x07] != 0;
        let frame_on = buf[0x08] != 0;
        base.number = number;
        base.dead = dead;
        base.alive = alive;
        base.frame_on = frame_on;
        backend.set_self_frame_on(frame_on);
        base.act_state = act_state;
        backend.set_self_act_state(act_state);

        // S_pumper_savegame
        let s = &buf[ACTOR_SAVEGAME_SIZE..PUMPER_TOTAL_SAVEGAME_SIZE];
        if s[0x00] != PUMPER_SAVEGAME_VERSION {
            return false;
        }
        self.unknown_cc = read_f32_le(s, 0x04);
        self.state = read_i32_le(s, 0x08) as u32;
        base.pos = read_vec3_le(&s[0x0c..0x18]);
        base.dir = read_vec3_le(&s[0x18..0x24]);
        self.next_anim = read_u32_le(s, 0x24);
        self.anim_once = s[0x28] != 0;
        self.anim_use_track = s[0x29] != 0;
        let anim_time = read_f32_le(s, 0x2c);
        if self.anim != self.next_anim {
            backend.set_anim_on_load(
                self.next_anim,
                self.anim_once,
                self.anim_use_track,
                anim_time,
            );
            self.anim = self.next_anim;
        }
        let model_anim_time = read_i32_le(s, 0x30);
        if let Some(hadice) = self.hadice {
            backend.set_model_anim_time(hadice, 0, model_anim_time);
        }
        let num_nodes = backend.web_node_count();
        let decode_node = |raw: i32| -> Option<u32> {
            (raw >= 0 && (raw as u32) < num_nodes).then_some(raw as u32)
        };
        let raw_node = read_i32_le(s, 0x34);
        let raw_last_node = read_i32_le(s, 0x38);
        let raw_unknown_214 = read_i32_le(s, 0x3c);
        self.node = decode_node(raw_node);
        self.last_node = decode_node(raw_last_node);
        self.unknown_214 = decode_node(raw_unknown_214);
        let raw_car = read_i32_le(s, 0x40);
        self.car = if raw_car != -1 {
            backend.actor_from_guid(raw_car)
        } else {
            None
        };
        // pump_time at 0x44 is intentionally saved but not loaded (C_pumper.h:125).
        self.fuel_rate = read_f32_le(s, 0x48);
        self.pumping = s[0x4c] != 0;
        let timer_period = read_u32_le(s, 0x50);
        let timer_time = read_u32_le(s, 0x54);
        self.wait_timer.reset(timer_period);
        self.wait_timer.tick(timer_time);
        self.repeats = s[0x58];

        let cigaro_on = s[0x59] != 0;
        let cigaro_box_on = s[0x5a] != 0;
        let xcigaro_on = s[0x5b] != 0;
        let xcigaro_box_on = s[0x5c] != 0;
        if let Some(cigaro) = self.cigarettes[0] {
            backend.set_frame_on(cigaro, cigaro_on);
        }
        if let Some(cigaro_box) = self.cigarettes[1] {
            backend.set_frame_on(cigaro_box, cigaro_box_on);
        }
        // Native slip preserved from C_pumper.cpp:1379-1382: xcigaro/xcigaro_box
        // presence tests switch cigaro/cigaro_box respectively.
        if let (Some(_xcigaro), Some(cigaro)) = (self.cigarettes[2], self.cigarettes[0]) {
            backend.set_frame_on(cigaro, xcigaro_on);
        }
        if let (Some(_xcigaro_box), Some(cigaro_box)) = (self.cigarettes[3], self.cigarettes[1]) {
            backend.set_frame_on(cigaro_box, xcigaro_box_on);
        }

        match self.state {
            PUMPER_STATE_WALK | PUMPER_STATE_TURN | PUMPER_STATE_PUMP | PUMPER_STATE_TALK
            | PUMPER_STATE_AT_PUMP => {
                if let Some(car) = self.car {
                    backend.car_set_active(car);
                    backend.car_increment_locks(car);
                    if backend.car_driver_is_player(car) {
                        backend.player_lock_controls(car, true);
                    }
                    backend.camera_push_mode();
                    if let Some(cam_frame) = self.camera_frame {
                        let look = backend.frame_pos(cam_frame);
                        backend.camera_set_look_to_self(look);
                    }
                }
            }
            PUMPER_STATE_SMOKE_LOOP
            | PUMPER_STATE_SMOKE_PUFF
            | PUMPER_STATE_SMOKE_LIGHT
            | PUMPER_STATE_SMOKE_TOSS => {
                self.particles[0] = backend.create_particle(
                    PUMPER_PARTICLE_CIGARO,
                    [0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    0,
                    self.cigarettes[0],
                );
            }
            PUMPER_STATE_PANIC => {
                backend.set_self_frame_on(false);
                backend.release_colls(&mut self.colls, &mut self.coll_objects);
            }
            _ => {}
        }

        if let Some(pumpa) = self.pumpa_pumpa {
            if !backend.is_frame_on(pumpa) {
                if let Some(hadice) = self.hadice {
                    backend.set_frame_on(hadice, false);
                }
            }
        }
        backend.post_load_update();
        true
    }

    /// Whether any member a `GameInit` stores holds a live owner: the frames,
    /// sounds, collisions, set or nodes it would make or find. The
    /// constructor and `LoadData` leave none.
    pub fn holds_game_init_state(&self) -> bool {
        self.sounds.iter().any(Option::is_some)
            || self.colls.iter().any(Option::is_some)
            || self.coll_objects.iter().any(Option::is_some)
            || self.cigarettes.iter().any(Option::is_some)
            || self.hadice.is_some()
            || self.hadice_anim.is_some()
            || self.hadice_parent.is_some()
            || self.pump_frame.is_some()
            || self.camera_frame.is_some()
            || self.pumpa_pumpa.is_some()
            || self.notify_frame.is_some()
            || self.node.is_some()
            || self.last_node.is_some()
            || self.anims != PumperAnimationMachine::uninitialized()
    }
}

/// Host backend for `C_pumper::InitSounds` (GAME `0x480e20`), `InitSound`
/// (`0x480e40`), and `ReleaseSounds` (`0x480f00`).
pub trait PumperSoundBackend {
    type Error;

    /// GAME `0x546aa0` `act_mission->FrmActBuff_GetActorSound(this, number)`.
    fn get_actor_sound(&mut self, number: i32) -> Option<SoundKey>;

    /// GAME `0x546830` `act_mission->FrmActBuff_StoreActorSound(this, number, sound)`.
    /// Returning `Err` (e.g. on a duplicate `(actor, number)` that would
    /// otherwise orphan a live sound frame) leaves `self.sounds[number]` intact.
    fn store_actor_sound(&mut self, number: i32, sound: SoundKey) -> Result<(), Self::Error>;

    /// `driver->CreateFrame(FRAME_SOUND = 4)` (vtable `+0x50`).
    /// Returns `Ok(None)` only for the native NULL-allocation arm; host
    /// creation errors return `Err`.
    fn create_sound_frame(&mut self) -> Result<Option<SoundKey>, Self::Error>;

    /// GAME `0x55f820` `sound_table.ConstructSound(sound, id)`.
    fn construct_sound(&mut self, sound: SoundKey, id: u32) -> Result<bool, Self::Error>;

    /// `I3D_sound::Release` (vtable `+0x00`).
    fn release_sound_frame(&mut self, sound: SoundKey) -> Result<(), Self::Error>;

    /// `I3D_sound::SetOn(on)` (vtable `+0x24`, clearing/setting `FRMFLAGS_ON`
    /// and updating `RuntimeAudio`).
    fn set_sound_on(&mut self, sound: SoundKey, on: bool) -> Result<(), Self::Error>;

    /// `I3D_sound::SetLoop(looping)` (vtable `+0x6c`).
    fn set_sound_loop(&mut self, sound: SoundKey, looping: bool) -> Result<(), Self::Error>;

    /// `I3D_sound::LinkTo(self.frame, 0)` (vtable `+0x2c`).
    fn link_sound_to_actor(&mut self, sound: SoundKey) -> Result<(), Self::Error>;
}

fn pumper_vector_angle_to(first: [f32; 3], second: [f32; 3]) -> f32 {
    try_vector_angle_to(first, second).unwrap_or_else(|_| {
        let denom = vector_length(first) * vector_length(second);
        if denom == 0.0 {
            0.0
        } else {
            (vector_dot(first, second) / denom).clamp(-1.0, 1.0).acos()
        }
    })
}

fn write_vec3_le(dst: &mut [u8], v: [f32; 3]) {
    dst[0..4].copy_from_slice(&v[0].to_le_bytes());
    dst[4..8].copy_from_slice(&v[1].to_le_bytes());
    dst[8..12].copy_from_slice(&v[2].to_le_bytes());
}

fn read_i32_le(src: &[u8], offset: usize) -> i32 {
    src.get(offset..offset + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, i32::from_le_bytes)
}

fn read_u32_le(src: &[u8], offset: usize) -> u32 {
    src.get(offset..offset + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn read_f32_le(src: &[u8], offset: usize) -> f32 {
    src.get(offset..offset + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0.0, f32::from_le_bytes)
}

fn read_vec3_le(src: &[u8]) -> [f32; 3] {
    [
        read_f32_le(src, 0),
        read_f32_le(src, 4),
        read_f32_le(src, 8),
    ]
}

/// Base `C_actor` fields serialized by `C_actor::SaveGameSave`/`SaveGameLoad`
/// alongside `pos`/`dir` (`C_actor.h:147-156`, `C_pumper.h:114-115`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PumperActorBaseSave {
    pub act_state: u8,
    pub number: i32,
    pub alive: bool,
    pub dead: bool,
    pub frame_on: bool,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
}

/// Host backend for `C_pumper::CanPump` (GAME `0x4805d0`) and `C_pumper::Start`
/// (GAME `0x480190`).
pub trait PumperServiceBackend {
    fn frame_pos(&self, frame: FrameKey) -> [f32; 3];
    fn frame_dir(&self, frame: FrameKey) -> [f32; 3];
    fn set_frame_on(&mut self, frame: FrameKey, on: bool);
    fn car_fuel_pos(&self, car: ActorReferenceId) -> [f32; 3];
    fn car_model_matrix(&self, car: ActorReferenceId) -> SMatrix;
    fn car_pos(&self, car: ActorReferenceId) -> [f32; 3];
    fn car_dir(&self, car: ActorReferenceId) -> [f32; 3];
    fn car_speed(&self, car: ActorReferenceId) -> f32;
    fn car_has_driver(&self, car: ActorReferenceId) -> bool;
    fn car_driver_is_player(&self, car: ActorReferenceId) -> bool;
    fn police_chasing_player_for_pumper(&self) -> bool;
    fn office_chase_active_for_car(&self, car: ActorReferenceId) -> bool;
    fn race_flash_text(&mut self, text_id: u32, alpha: f32);
    fn dabing_get_free_channel(&mut self) -> i32;
    fn dabing_set_model_self(&mut self, channel: i32);
    fn dabing_speak(&mut self, channel: i32, speech_id: u32, flag: bool, param: i32);
    fn destroy_particle(&mut self, particle_id: i32);
    fn car_deactivate(&mut self, car: ActorReferenceId, mode: i32);
    fn car_set_frame_dir(&mut self, car: ActorReferenceId, dir: [f32; 3], roll: f32);
    fn car_frame_update(&mut self, car: ActorReferenceId);
    fn car_frame_pos(&self, car: ActorReferenceId) -> [f32; 3];
    fn car_set_frame_pos(&mut self, car: ActorReferenceId, pos: [f32; 3]);
    fn car_reset(&mut self, car: ActorReferenceId, speed: f32, flag: bool);
    fn car_set_active(&mut self, car: ActorReferenceId);
    fn car_increment_locks(&mut self, car: ActorReferenceId);
    fn car_set_engine_on(&mut self, car: ActorReferenceId, on: bool, instant: bool);
    fn player_lock_controls(&mut self, car: ActorReferenceId, locked: bool);
    fn camera_push_mode(&mut self);
    fn camera_set_look_to_base(&mut self, look_pos: [f32; 3]);
}

/// Host backend for `C_pumper::SaveGameSave` (GAME `0x4811a0`) and
/// `C_pumper::SaveGameLoad` (GAME `0x4813e0`).
pub trait PumperSaveGameBackend {
    fn active_anim_time(&self) -> (u32, u32);
    fn model_anim_time(&self, model: FrameKey, slot: u32) -> i32;
    fn set_model_anim_time(&mut self, model: FrameKey, slot: u32, time: i32);
    fn set_anim_on_load(
        &mut self,
        next_anim: u32,
        anim_once: bool,
        anim_use_track: bool,
        start: f32,
    );
    fn car_actor_number(&self, car: ActorReferenceId) -> Option<i32>;
    fn actor_from_guid(&self, number: i32) -> Option<ActorReferenceId>;
    fn web_node_count(&self) -> u32;
    fn is_frame_on(&self, frame: FrameKey) -> bool;
    fn set_frame_on(&mut self, frame: FrameKey, on: bool);
    fn set_self_frame_on(&mut self, on: bool);
    fn set_self_act_state(&mut self, state: u8);
    fn car_set_active(&mut self, car: ActorReferenceId);
    fn car_increment_locks(&mut self, car: ActorReferenceId);
    fn car_driver_is_player(&self, car: ActorReferenceId) -> bool;
    fn player_lock_controls(&mut self, car: ActorReferenceId, locked: bool);
    fn camera_push_mode(&mut self);
    fn camera_set_look_to_self(&mut self, look_pos: [f32; 3]);
    fn frame_pos(&self, frame: FrameKey) -> [f32; 3];
    fn create_particle(
        &mut self,
        effect_id: i32,
        pos: [f32; 3],
        dir: [f32; 3],
        flags: u32,
        frame: Option<FrameKey>,
    ) -> i32;
    fn release_colls(
        &mut self,
        colls: &mut [Option<DynamicCollisionKey>; 2],
        coll_objects: &mut [Option<DynamicCollisionObject>; 2],
    );
    fn post_load_update(&mut self);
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
    fn init_sounds_and_release_sounds_match_binary_order_rva_80e20_80e40_80f00() {
        use crate::frame_transform::FrameKey;
        use crate::script_scheduler::FrameReferenceId;

        struct MockSoundBackend {
            next_id: u32,
            buffer: Vec<(i32, SoundKey)>,
            fail_id: Option<u32>,
            events: Vec<String>,
        }

        impl MockSoundBackend {
            fn make_key(&mut self) -> SoundKey {
                let id = self.next_id;
                self.next_id += 1;
                SoundKey::for_test(FrameKey(id), FrameReferenceId::scoped(id, 1))
            }
        }

        impl PumperSoundBackend for MockSoundBackend {
            type Error = &'static str;

            fn get_actor_sound(&mut self, number: i32) -> Option<SoundKey> {
                self.events.push(format!("get_buf({number})"));
                for i in (0..self.buffer.len()).rev() {
                    if self.buffer[i].0 == number {
                        let (_, key) = self.buffer.swap_remove(i);
                        self.events
                            .push(format!("buf_hit({number})={}", key.frame().0));
                        return Some(key);
                    }
                }
                None
            }

            fn store_actor_sound(
                &mut self,
                number: i32,
                sound: SoundKey,
            ) -> Result<(), Self::Error> {
                self.events
                    .push(format!("store_buf({number})={}", sound.frame().0));
                if self.buffer.iter().rev().any(|(n, _)| *n == number) {
                    return Err("duplicate actor sound slot");
                }
                self.buffer.push((number, sound));
                Ok(())
            }

            fn create_sound_frame(&mut self) -> Result<Option<SoundKey>, Self::Error> {
                let key = self.make_key();
                self.events.push(format!("create={}", key.frame().0));
                Ok(Some(key))
            }

            fn construct_sound(&mut self, sound: SoundKey, id: u32) -> Result<bool, Self::Error> {
                let ok = self.fail_id != Some(id);
                self.events
                    .push(format!("construct({}, {id})={ok}", sound.frame().0));
                Ok(ok)
            }

            fn release_sound_frame(&mut self, sound: SoundKey) -> Result<(), Self::Error> {
                self.events.push(format!("release({})", sound.frame().0));
                Ok(())
            }

            fn set_sound_on(&mut self, sound: SoundKey, on: bool) -> Result<(), Self::Error> {
                self.events
                    .push(format!("set_on({}, {on})", sound.frame().0));
                Ok(())
            }

            fn set_sound_loop(
                &mut self,
                sound: SoundKey,
                looping: bool,
            ) -> Result<(), Self::Error> {
                self.events
                    .push(format!("set_loop({}, {looping})", sound.frame().0));
                Ok(())
            }

            fn link_sound_to_actor(&mut self, sound: SoundKey) -> Result<(), Self::Error> {
                self.events.push(format!("link({})", sound.frame().0));
                Ok(())
            }
        }

        let mut pumper = constructed();
        let mut backend = MockSoundBackend {
            next_id: 10,
            buffer: Vec::new(),
            fail_id: Some(122), // slot 2 fails ConstructSound -> Release + NULL
            events: Vec::new(),
        };
        // Pre-buffer slot 1: must be returned immediately without CreateFrame/SetOn/SetLoop/LinkTo.
        let buffered_slot1 = SoundKey::for_test(FrameKey(99), FrameReferenceId::scoped(99, 1));
        backend.buffer.push((1, buffered_slot1));

        // Out-of-range unsigned indices (>= 6, including negative cast) are no-ops.
        pumper.init_sound(6, &mut backend).unwrap();
        pumper.init_sound(u32::MAX, &mut backend).unwrap();
        assert!(backend.events.is_empty());

        pumper.init_sounds(&mut backend).unwrap();
        assert_eq!(pumper.sounds[0].map(|k| k.frame().0), Some(10));
        assert_eq!(pumper.sounds[1], Some(buffered_slot1));
        assert_eq!(pumper.sounds[2], None);
        assert_eq!(pumper.sounds[3].map(|k| k.frame().0), Some(12));
        assert_eq!(pumper.sounds[4].map(|k| k.frame().0), Some(13));
        assert_eq!(pumper.sounds[5].map(|k| k.frame().0), Some(14));

        // Verify exact call order for slot 0 (constructed), slot 1 (buffered), slot 2 (failed construct).
        assert_eq!(
            &backend.events[0..14],
            &[
                "get_buf(0)",
                "create=10",
                "construct(10, 30)=true",
                "set_on(10, false)",
                "set_loop(10, false)",
                "link(10)",
                "get_buf(1)",
                "buf_hit(1)=99",
                "get_buf(2)",
                "create=11",
                "construct(11, 122)=false",
                "release(11)",
                "get_buf(3)",
                "create=12",
            ]
        );

        // Calling init_sound on an already-populated slot is a no-op.
        let count_before = backend.events.len();
        pumper.init_sound(0, &mut backend).unwrap();
        assert_eq!(backend.events.len(), count_before);

        // ReleaseSounds moves each non-null sound into actor_sounds in 0..6 order and clears slots.
        backend.events.clear();
        pumper.release_sounds(&mut backend).unwrap();
        assert!(pumper.sounds.iter().all(Option::is_none));
        assert_eq!(
            backend.events,
            vec![
                "store_buf(0)=10",
                "store_buf(1)=99",
                "store_buf(3)=12",
                "store_buf(4)=13",
                "store_buf(5)=14",
            ]
        );
        assert_eq!(backend.buffer.len(), 5);

        // A duplicate (actor, number) refuses without clearing pumper.sounds[0].
        let dup = SoundKey::for_test(FrameKey(77), FrameReferenceId::scoped(77, 1));
        pumper.sounds[0] = Some(dup);
        assert_eq!(
            pumper.release_sounds(&mut backend),
            Err("duplicate actor sound slot")
        );
        assert_eq!(pumper.sounds[0], Some(dup));
    }

    #[test]
    fn script_can_pump_second_spelling_returns_stub_zero() {
        // Same native as overlay-ported script_can_pump (RVA 0x81840): no credit.
        assert_eq!(pumper_script_can_pump_stub(), 0);
    }

    struct MockServiceBackend {
        pump_pos: [f32; 3],
        pump_dir: [f32; 3],
        cam_pos: [f32; 3],
        car_fuel_local: [f32; 3],
        car_pos: [f32; 3],
        car_dir: [f32; 3],
        car_speed: f32,
        car_has_driver: bool,
        car_driver_is_player: bool,
        police_chasing: bool,
        office_chase: bool,
        locks: u32,
        engine_on: bool,
        controls_locked: bool,
        flashes: Vec<(u32, f32)>,
        events: Vec<String>,
    }

    impl MockServiceBackend {
        fn park_ready() -> Self {
            Self {
                pump_pos: [10.0, 0.0, 20.0],
                pump_dir: [0.0, 0.0, 1.0],
                cam_pos: [12.0, 2.0, 15.0],
                car_fuel_local: [-1.0, 0.5, 0.0],
                car_pos: [11.5, 0.0, 20.5],
                car_dir: [0.0, 0.0, 1.0],
                car_speed: 0.0,
                car_has_driver: true,
                car_driver_is_player: true,
                police_chasing: false,
                office_chase: false,
                locks: 0,
                engine_on: true,
                controls_locked: false,
                flashes: Vec::new(),
                events: Vec::new(),
            }
        }
    }

    impl PumperServiceBackend for MockServiceBackend {
        fn frame_pos(&self, frame: FrameKey) -> [f32; 3] {
            if frame == FrameKey(100) {
                self.pump_pos
            } else {
                self.cam_pos
            }
        }
        fn frame_dir(&self, _frame: FrameKey) -> [f32; 3] {
            self.pump_dir
        }
        fn set_frame_on(&mut self, frame: FrameKey, on: bool) {
            self.events.push(format!("frame_on({}, {on})", frame.0));
        }
        fn car_fuel_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.car_fuel_local
        }
        fn car_model_matrix(&self, _car: ActorReferenceId) -> SMatrix {
            let mut m = SMatrix::identity();
            m.elements[12] = self.car_pos[0];
            m.elements[13] = self.car_pos[1];
            m.elements[14] = self.car_pos[2];
            m
        }
        fn car_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.car_pos
        }
        fn car_dir(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.car_dir
        }
        fn car_speed(&self, _car: ActorReferenceId) -> f32 {
            self.car_speed
        }
        fn car_has_driver(&self, _car: ActorReferenceId) -> bool {
            self.car_has_driver
        }
        fn car_driver_is_player(&self, _car: ActorReferenceId) -> bool {
            self.car_driver_is_player
        }
        fn police_chasing_player_for_pumper(&self) -> bool {
            self.police_chasing
        }
        fn office_chase_active_for_car(&self, _car: ActorReferenceId) -> bool {
            self.office_chase
        }
        fn race_flash_text(&mut self, text_id: u32, alpha: f32) {
            self.flashes.push((text_id, alpha));
        }
        fn dabing_get_free_channel(&mut self) -> i32 {
            self.events.push("dabing_channel".to_string());
            7
        }
        fn dabing_set_model_self(&mut self, channel: i32) {
            self.events.push(format!("dabing_model({channel})"));
        }
        fn dabing_speak(&mut self, channel: i32, speech_id: u32, flag: bool, param: i32) {
            self.events.push(format!(
                "dabing_speak({channel}, {speech_id}, {flag}, {param})"
            ));
        }
        fn destroy_particle(&mut self, particle_id: i32) {
            self.events.push(format!("destroy_particle({particle_id})"));
        }
        fn car_deactivate(&mut self, _car: ActorReferenceId, mode: i32) {
            self.events.push(format!("car_deactivate({mode})"));
        }
        fn car_set_frame_dir(&mut self, _car: ActorReferenceId, dir: [f32; 3], roll: f32) {
            self.car_dir = dir;
            self.events.push(format!("car_set_dir({roll})"));
        }
        fn car_frame_update(&mut self, _car: ActorReferenceId) {
            self.events.push("car_frame_update".to_string());
        }
        fn car_frame_pos(&self, _car: ActorReferenceId) -> [f32; 3] {
            self.car_pos
        }
        fn car_set_frame_pos(&mut self, _car: ActorReferenceId, pos: [f32; 3]) {
            self.car_pos = pos;
            self.events.push("car_set_pos".to_string());
        }
        fn car_reset(&mut self, _car: ActorReferenceId, speed: f32, flag: bool) {
            self.events.push(format!("car_reset({speed}, {flag})"));
        }
        fn car_set_active(&mut self, _car: ActorReferenceId) {
            self.events.push("car_set_active".to_string());
        }
        fn car_increment_locks(&mut self, _car: ActorReferenceId) {
            self.locks += 1;
        }
        fn car_set_engine_on(&mut self, _car: ActorReferenceId, on: bool, instant: bool) {
            self.engine_on = on;
            self.events.push(format!("car_engine({on}, {instant})"));
        }
        fn player_lock_controls(&mut self, _car: ActorReferenceId, locked: bool) {
            self.controls_locked = locked;
        }
        fn camera_push_mode(&mut self) {
            self.events.push("camera_push".to_string());
        }
        fn camera_set_look_to_base(&mut self, look_pos: [f32; 3]) {
            self.events.push(format!(
                "camera_look({},{},{})",
                look_pos[0], look_pos[1], look_pos[2]
            ));
        }
    }

    #[test]
    fn can_pump_rva_805d0_checks_range_chase_speed_and_angle() {
        // GAME 0x4805d0 (RVA 0x805d0): full decision tree of C_pumper::CanPump.
        let car = ActorReferenceId::from_existing(55);
        let mut pumper = constructed();
        pumper.state = PUMPER_STATE_IDLE;
        let mut backend = MockServiceBackend::park_ready();

        // Missing pump_frame -> 0.
        assert_eq!(pumper.can_pump(car, &mut backend), 0);

        pumper.pump_frame = Some(FrameKey(100));
        // Panic state -> 0.
        pumper.state = PUMPER_STATE_PANIC;
        assert_eq!(pumper.can_pump(car, &mut backend), 0);
        pumper.state = PUMPER_STATE_IDLE;

        // Well-parked car -> PUMPER_CAN_PUMP (1), no flash text.
        assert_eq!(pumper.can_pump(car, &mut backend), PUMPER_CAN_PUMP);
        assert!(backend.flashes.is_empty());

        // Fuel cap out of 6.0m range -> 0.
        backend.car_pos = [30.0, 0.0, 20.0];
        assert_eq!(pumper.can_pump(car, &mut backend), 0);

        // Fuel cap within 6.0m, but car center > 4.0m -> PUMPER_BUSY + PUMPER_TEXT_PARK.
        backend.car_pos = [14.5, 0.0, 20.0];
        backend.car_fuel_local = [-1.0, 0.0, 0.0];
        assert_eq!(pumper.can_pump(car, &mut backend), PUMPER_BUSY);
        assert_eq!(backend.flashes, vec![(PUMPER_TEXT_PARK, 4.0)]);

        // Moving too fast -> PUMPER_BUSY without flashing park text.
        backend = MockServiceBackend::park_ready();
        backend.car_speed = 0.5;
        assert_eq!(pumper.can_pump(car, &mut backend), PUMPER_BUSY);
        assert!(backend.flashes.is_empty());

        // Heading > 45 deg off -> PUMPER_BUSY + PUMPER_TEXT_PARK.
        backend = MockServiceBackend::park_ready();
        backend.car_dir = [1.0, 0.0, 0.0];
        assert_eq!(pumper.can_pump(car, &mut backend), PUMPER_BUSY);
        assert_eq!(backend.flashes, vec![(PUMPER_TEXT_PARK, 4.0)]);

        // Police chasing player -> PUMPER_BUSY + PUMPER_TEXT_POLICE.
        backend = MockServiceBackend::park_ready();
        backend.police_chasing = true;
        assert_eq!(pumper.can_pump(car, &mut backend), PUMPER_BUSY);
        assert_eq!(backend.flashes, vec![(PUMPER_TEXT_POLICE, 4.0)]);

        // Office chase active -> PUMPER_BUSY + PUMPER_TEXT_POLICE.
        backend = MockServiceBackend::park_ready();
        backend.office_chase = true;
        assert_eq!(pumper.can_pump(car, &mut backend), PUMPER_BUSY);
        assert_eq!(backend.flashes, vec![(PUMPER_TEXT_POLICE, 4.0)]);
    }

    #[test]
    fn start_rva_80190_activates_service_snaps_car_and_locks_player() {
        // GAME 0x480190 (RVA 0x80190): C_pumper::Start.
        let index = crate::animation_catalog::OriginalAnimationIndex::init_original();
        let car = ActorReferenceId::from_existing(55);
        let mut pumper = constructed();
        pumper.state = PUMPER_STATE_IDLE;
        pumper.pump_frame = Some(FrameKey(100));
        pumper.camera_frame = Some(FrameKey(101));
        pumper.cigarettes = [
            Some(FrameKey(1)),
            Some(FrameKey(2)),
            Some(FrameKey(3)),
            Some(FrameKey(4)),
        ];
        pumper.particles = [10, -1, 12];
        let mut backend = MockServiceBackend::park_ready();

        assert!(pumper.start(car, index.table(), &mut backend));
        assert_eq!(pumper.state, PUMPER_STATE_START);
        assert_eq!(pumper.next_anim, 0);
        assert!(!pumper.anim_once && !pumper.anim_use_track);
        assert_eq!(pumper.dabing_channel, 7);
        assert_eq!(pumper.car, Some(car));
        assert_eq!(backend.locks, 1);
        assert!(!backend.engine_on);
        assert!(backend.controls_locked);
        // Fuel cap at car_pos + (-1, 0.5, 0) snapped horizontally to pump_pos (10, 0, 20),
        // keeping car_pos.y = 0 -> car_pos = (11.0, 0.0, 20.0).
        assert!((backend.car_pos[0] - 11.0).abs() < 1e-4);
        assert!((backend.car_pos[1] - 0.0).abs() < 1e-4);
        assert!((backend.car_pos[2] - 20.0).abs() < 1e-4);
        assert!(backend
            .events
            .contains(&format!("dabing_speak(7, {PUMPER_SPEECH_SERVE}, false, 0)")));
        assert!(backend.events.contains(&"destroy_particle(10)".to_string()));
        assert!(backend.events.contains(&"destroy_particle(12)".to_string()));
        assert!(backend.events.contains(&"camera_push".to_string()));
        assert!(backend.events.contains(&"camera_look(12,2,15)".to_string()));

        // Out-of-range car fails Start and mutates nothing.
        let mut idle = constructed();
        idle.state = PUMPER_STATE_IDLE;
        idle.pump_frame = Some(FrameKey(100));
        let mut far = MockServiceBackend::park_ready();
        far.car_pos = [50.0, 0.0, 50.0];
        assert!(!idle.start(car, index.table(), &mut far));
        assert_eq!(idle.state, PUMPER_STATE_IDLE);
        assert_eq!(idle.car, None);
    }

    #[test]
    fn savegame_rva_81190_811a0_813e0_size_and_binary_roundtrip() {
        // GAME 0x481190 (SaveGameGetSize), 0x4811a0 (SaveGameSave), 0x4813e0 (SaveGameLoad).
        struct MockSaveBackend {
            anim_time_len: (u32, u32),
            hadice_anim_time: i32,
            car_actor: ActorReferenceId,
            car_number: i32,
            web_nodes: u32,
            frame_on: std::collections::HashMap<u32, bool>,
            cam_pos: [f32; 3],
            driver_is_player: bool,
            events: Vec<String>,
        }

        impl PumperSaveGameBackend for MockSaveBackend {
            fn active_anim_time(&self) -> (u32, u32) {
                self.anim_time_len
            }
            fn model_anim_time(&self, _model: FrameKey, _slot: u32) -> i32 {
                self.hadice_anim_time
            }
            fn set_model_anim_time(&mut self, _model: FrameKey, _slot: u32, time: i32) {
                self.hadice_anim_time = time;
            }
            fn set_anim_on_load(
                &mut self,
                next_anim: u32,
                anim_once: bool,
                anim_use_track: bool,
                start: f32,
            ) {
                self.events.push(format!(
                    "set_anim({next_anim},{anim_once},{anim_use_track},{start:.2})"
                ));
            }
            fn car_actor_number(&self, car: ActorReferenceId) -> Option<i32> {
                (car == self.car_actor).then_some(self.car_number)
            }
            fn actor_from_guid(&self, number: i32) -> Option<ActorReferenceId> {
                (number == self.car_number).then_some(self.car_actor)
            }
            fn web_node_count(&self) -> u32 {
                self.web_nodes
            }
            fn is_frame_on(&self, frame: FrameKey) -> bool {
                *self.frame_on.get(&frame.0).unwrap_or(&false)
            }
            fn set_frame_on(&mut self, frame: FrameKey, on: bool) {
                self.frame_on.insert(frame.0, on);
                self.events.push(format!("frame_on({},{on})", frame.0));
            }
            fn set_self_frame_on(&mut self, on: bool) {
                self.events.push(format!("self_on({on})"));
            }
            fn set_self_act_state(&mut self, state: u8) {
                self.events.push(format!("act_state({state})"));
            }
            fn car_set_active(&mut self, _car: ActorReferenceId) {
                self.events.push("car_active".to_string());
            }
            fn car_increment_locks(&mut self, _car: ActorReferenceId) {
                self.events.push("car_lock".to_string());
            }
            fn car_driver_is_player(&self, _car: ActorReferenceId) -> bool {
                self.driver_is_player
            }
            fn player_lock_controls(&mut self, _car: ActorReferenceId, locked: bool) {
                self.events.push(format!("player_lock({locked})"));
            }
            fn camera_push_mode(&mut self) {
                self.events.push("cam_push".to_string());
            }
            fn camera_set_look_to_self(&mut self, _look_pos: [f32; 3]) {
                self.events.push("cam_look_self".to_string());
            }
            fn frame_pos(&self, _frame: FrameKey) -> [f32; 3] {
                self.cam_pos
            }
            fn create_particle(
                &mut self,
                effect_id: i32,
                _pos: [f32; 3],
                _dir: [f32; 3],
                _flags: u32,
                _frame: Option<FrameKey>,
            ) -> i32 {
                self.events.push(format!("particle({effect_id})"));
                77
            }
            fn release_colls(
                &mut self,
                colls: &mut [Option<DynamicCollisionKey>; 2],
                coll_objects: &mut [Option<DynamicCollisionObject>; 2],
            ) {
                *colls = [None, None];
                *coll_objects = [None, None];
                self.events.push("release_colls".to_string());
            }
            fn post_load_update(&mut self) {
                self.events.push("update0".to_string());
            }
        }

        let car = ActorReferenceId::from_existing(42);
        let mut src = constructed();
        assert_eq!(src.save_game_get_size(), 109);
        assert_eq!(
            src.save_game_get_size() as usize,
            PUMPER_TOTAL_SAVEGAME_SIZE
        );

        src.unknown_cc = 1.25;
        src.state = PUMPER_STATE_PUMP;
        src.next_anim = 0x10008;
        src.anim_once = false;
        src.anim_use_track = true;
        src.hadice = Some(FrameKey(10));
        src.camera_frame = Some(FrameKey(11));
        src.pumpa_pumpa = Some(FrameKey(12));
        src.cigarettes = [
            Some(FrameKey(20)),
            Some(FrameKey(21)),
            Some(FrameKey(22)),
            Some(FrameKey(23)),
        ];
        src.node = Some(4);
        src.last_node = Some(2);
        src.unknown_214 = None;
        src.car = Some(car);
        src.pump_time = 4500;
        src.fuel_rate = 0.015;
        src.pumping = true;
        src.wait_timer.reset(3000);
        src.wait_timer.tick(750);
        src.repeats = 3;

        let base_in = PumperActorBaseSave {
            act_state: 2,
            number: 99,
            alive: true,
            dead: false,
            frame_on: true,
            pos: [1.0, 2.0, 3.0],
            dir: [0.0, 0.0, 1.0],
        };
        let mut backend = MockSaveBackend {
            anim_time_len: (250, 1000),
            hadice_anim_time: 1234,
            car_actor: car,
            car_number: 505,
            web_nodes: 16,
            frame_on: [(12, true), (20, true), (21, false), (22, false), (23, true)]
                .into_iter()
                .collect(),
            cam_pos: [5.0, 6.0, 7.0],
            driver_is_player: true,
            events: Vec::new(),
        };

        // Short buffer rejected cleanly.
        let mut short = [0u8; 64];
        assert!(!src.save_game_save(&base_in, &mut short, &backend));

        let mut buf = vec![0xeeu8; src.save_game_get_size() as usize];
        assert!(src.save_game_save(&base_in, &mut buf, &backend));
        assert_eq!(buf[0x00], ACTOR_SAVEGAME_VERSION);
        assert_eq!(buf[ACTOR_SAVEGAME_SIZE], PUMPER_SAVEGAME_VERSION);

        let mut dst = constructed();
        dst.hadice = Some(FrameKey(10));
        dst.camera_frame = Some(FrameKey(11));
        dst.pumpa_pumpa = Some(FrameKey(12));
        dst.cigarettes = src.cigarettes;
        dst.pump_time = 2222; // Must remain unchanged on load!
        let mut base_out = PumperActorBaseSave {
            act_state: 0,
            number: 0,
            alive: false,
            dead: true,
            frame_on: false,
            pos: [0.0; 3],
            dir: [0.0; 3],
        };
        backend.hadice_anim_time = 0;

        assert!(dst.save_game_load(&mut base_out, &buf, &mut backend));
        assert_eq!(base_out, base_in);
        assert_eq!(dst.unknown_cc, 1.25);
        assert_eq!(dst.state, PUMPER_STATE_PUMP);
        assert_eq!(dst.anim, 0x10008);
        assert_eq!(dst.next_anim, 0x10008);
        assert!(!dst.anim_once && dst.anim_use_track);
        assert_eq!(backend.hadice_anim_time, 1234);
        assert_eq!(
            (dst.node, dst.last_node, dst.unknown_214),
            (Some(4), Some(2), None)
        );
        assert_eq!(dst.car, Some(car));
        assert_eq!(dst.pump_time, 2222);
        assert_eq!(dst.fuel_rate, 0.015);
        assert!(dst.pumping);
        assert_eq!(
            (dst.wait_timer.period_ms(), dst.wait_timer.time_ms()),
            (3000, 750)
        );
        assert_eq!(dst.repeats, 3);
        assert!(backend
            .events
            .contains(&"set_anim(65544,false,true,0.25)".to_string()));
        assert!(backend.events.contains(&"car_active".to_string()));
        assert!(backend.events.contains(&"car_lock".to_string()));
        assert!(backend.events.contains(&"player_lock(true)".to_string()));
        assert!(backend.events.contains(&"cam_push".to_string()));
        assert!(backend.events.contains(&"cam_look_self".to_string()));
        assert!(backend.events.contains(&"update0".to_string()));

        // Wrong version fails cleanly.
        let mut bad_actor = buf.clone();
        bad_actor[0x00] = 99;
        assert!(!dst.save_game_load(&mut base_out, &bad_actor, &mut backend));
        let mut bad_pumper = buf.clone();
        bad_pumper[ACTOR_SAVEGAME_SIZE] = 4;
        assert!(!dst.save_game_load(&mut base_out, &bad_pumper, &mut backend));

        // Smoking state creates PUMPER_PARTICLE_CIGARO; panic state hides frame & releases colls.
        let mut smoke_buf = buf.clone();
        smoke_buf[ACTOR_SAVEGAME_SIZE + 0x08..ACTOR_SAVEGAME_SIZE + 0x0c]
            .copy_from_slice(&(PUMPER_STATE_SMOKE_LOOP as i32).to_le_bytes());
        backend.events.clear();
        assert!(dst.save_game_load(&mut base_out, &smoke_buf, &mut backend));
        assert_eq!(dst.particles[0], 77);
        assert!(backend
            .events
            .contains(&format!("particle({PUMPER_PARTICLE_CIGARO})")));

        let mut panic_buf = buf;
        panic_buf[ACTOR_SAVEGAME_SIZE + 0x08..ACTOR_SAVEGAME_SIZE + 0x0c]
            .copy_from_slice(&(PUMPER_STATE_PANIC as i32).to_le_bytes());
        backend.frame_on.insert(12, false); // pumpa_pumpa off -> hides hadice
        backend.events.clear();
        assert!(dst.save_game_load(&mut base_out, &panic_buf, &mut backend));
        assert!(backend.events.contains(&"self_on(false)".to_string()));
        assert!(backend.events.contains(&"release_colls".to_string()));
        assert!(backend.events.contains(&"frame_on(10,false)".to_string()));
    }
}
