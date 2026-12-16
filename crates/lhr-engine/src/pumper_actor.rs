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
use crate::native_transform::SMatrix;
use crate::player_control::AnimationIndexTable;
use crate::police_state::PoliceTimer as STimer;
use crate::script_scheduler::ActorReferenceId;

/// `PUMPER_STATE_IDLE` (`1`, verified at `Game.exe` `0x47dd3d`: `movl $0x1, 0xd0(%ebp)`).
pub const PUMPER_STATE_IDLE: u32 = 1;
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
            let point = outputs.point.expect("point output requested");
            *actor_pos = point;
            Ok(Some(point))
        } else {
            Ok(None)
        }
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
