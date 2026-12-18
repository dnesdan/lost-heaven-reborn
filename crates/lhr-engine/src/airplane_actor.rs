//! `C_airplane` actor ports for the original PC lifecycle.
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! Reference: mafia-re c894500 `game/vehicles/C_airplane.h` (vtable VA
//! 0x623318, 0x3f0-byte object) and `game/vehicles/C_airplane.cpp`:
//! - `C_airplane::C_airplane` (GAME RVA 0x9390 / VA 0x409390, `C_airplane.cpp:25-66`)
//! - `C_airplane::\`scalar deleting destructor'` (GAME RVA 0x9500 / VA 0x409500, `C_airplane.h:197-198`)
//! - `C_airplane::~C_airplane` (GAME RVA 0x9520 / VA 0x409520, `C_airplane.cpp:69-71`)
//! - `C_airplane::NextNode` (GAME RVA 0xa8e0 / VA 0x40a8e0, `C_airplane.cpp:280-328`)
//! - `C_airplane::AI_fly` (GAME RVA 0xae30 / VA 0x40ae30, `C_airplane.cpp:333-386`)
//! - `C_airplane::Vrtule` (GAME RVA 0xba70 / VA 0x40ba70, `C_airplane.cpp:389-429`)
//! - `C_airplane::Start` (GAME RVA 0xc610 / VA 0x40c610, `C_airplane.cpp:534-572`)
//! - `C_airplane::Start2` (GAME RVA 0xc7f0 / VA 0x40c7f0, `C_airplane.cpp:575-582`)
//! - `C_airplane::InitVrtule` (GAME RVA 0xc810 / VA 0x40c810, `C_airplane.cpp:585-591`)
//! - `C_airplane::UpdateParticles` (GAME RVA 0xcb00 / VA 0x40cb00, `C_airplane.cpp:647-691`)
//! - `C_airplane::GetEnginesPos` (GAME RVA 0xcd40 / VA 0x40cd40, `C_airplane.cpp:694-709`)
//! - `C_airplane::InitSounds` (GAME RVA 0xd5c0 / VA 0x40d5c0, `C_airplane.cpp:727-752`)
//! - `C_airplane::ReleaseSounds` (GAME RVA 0xd680 / VA 0x40d680, `C_airplane.cpp:755-766`)
//! - `C_airplane::IsDestroyed` (GAME RVA 0xd6c0 / VA 0x40d6c0, `C_airplane.cpp:769-774`)
//! - `C_airplane::SaveGameGetSize` (GAME RVA 0xd6f0 / VA 0x40d6f0, `C_airplane.cpp:777-780`)
//! - `C_airplane::PlaySound` (GAME RVA 0xd980 / VA 0x40d980, `C_airplane.cpp:845-859`)
//! - `C_airplane::TickSounds` (GAME RVA 0xd9f0 / VA 0x40d9f0, `C_airplane.cpp:862-890`)
//! - `C_airplane::ChangeState` (GAME RVA 0xdce0 / VA 0x40dce0, `C_airplane.cpp:893-925`)
//! - `C_airplane::ShowDamageIndicator` (GAME RVA 0xddd0 / VA 0x40ddd0, `C_airplane.cpp:928-938`)
//! - `C_airplane::GetMaterialID` (GAME RVA 0xdf30 / VA 0x40df30, `C_airplane.cpp:941-944`)

#![forbid(unsafe_code)]

use crate::native_transform::{SMatrix, SQuat};

/// `ACTOR_AIRPLANE` (`C_actor.h:41`).
pub const AIRPLANE_ACTOR_TYPE: i32 = 0x16;
/// `ACTOR_PLAYER` (`C_actor.h:19`).
pub const AIRPLANE_ACTOR_PLAYER: i32 = 2;
/// `ACTOR_HUMAN` (`C_actor.h:20`).
pub const AIRPLANE_ACTOR_HUMAN: i32 = 3;
/// `ACTOR_ENTITY` (`C_actor.h:46`).
pub const AIRPLANE_ACTOR_ENTITY: i32 = 0x1b;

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

/// Default `C_sound_table` ID for `AIRPLANE_SOUND_IDLE` (`C_airplane.h:191`).
pub const AIRPLANE_SNDID_IDLE: i32 = 0x82;
/// Default `C_sound_table` ID for `AIRPLANE_SOUND_TAKEOFF` (`C_airplane.h:192`).
pub const AIRPLANE_SNDID_TAKEOFF: i32 = 0x83;
/// Default `C_sound_table` ID for `AIRPLANE_SOUND_FLIGHT` (`C_airplane.h:193`).
pub const AIRPLANE_SNDID_FLIGHT: i32 = 0x84;

/// `AIRPLANE_SMOKE_NONE` (`C_airplane.h:185`).
pub const AIRPLANE_SMOKE_NONE: i32 = 0;
/// `AIRPLANE_SMOKE_DAMAGED` (`C_airplane.h:186`).
pub const AIRPLANE_SMOKE_DAMAGED: i32 = 1;
/// `AIRPLANE_SMOKE_DESTROYED` (`C_airplane.h:187`).
pub const AIRPLANE_SMOKE_DESTROYED: i32 = 2;

/// Default damaged-engine particle effect ID (`C_airplane.h:194`).
pub const AIRPLANE_PARTICLE_DAMAGED: i32 = 9;
/// Default destroyed-engine particle effect ID (`C_airplane.h:195`).
pub const AIRPLANE_PARTICLE_DESTROYED: i32 = 6;

/// `ACTSTATE_ACTIVE` (`C_actor.h:66`).
pub const AIRPLANE_ACTSTATE_ACTIVE: i32 = 0;
/// `ACTSTATE_NONE` (`C_actor.h:68`).
pub const AIRPLANE_ACTSTATE_NONE: i32 = 2;

/// `WEBF_ONEWAY` (`game/ai/pathweb.h:29`).
pub const AIRPLANE_WEBF_ONEWAY: u32 = 0x80;

/// `DYNCOLL_DYNAMIC` (`game/collision/g_colls.h:75`).
pub const AIRPLANE_DYNCOLL_DYNAMIC: u32 = 0x40;
/// `COLF_ALL` (`game/collision/g_colls.h:39`).
pub const AIRPLANE_COLF_ALL: u32 = 0xffff_ffff;

/// `INDF_REFULLING` HUD indicator flag (`game/ui/g_indicators.h:58`).
pub const AIRPLANE_INDF_REFULLING: u32 = 0x40000;

/// Extra save-game bytes written by `C_airplane` past the base `C_actor`
/// payload (`sizeof(S_airplane_savegame)` = 0x7c = 124, `C_airplane.h:28-47`).
pub const AIRPLANE_SAVE_GAME_EXTRA: i32 = 124;

/// Material index returned by `C_airplane::GetMaterialID`: `MAT_METAL_STRUCTURE`
/// (`game/g_material.h:13`).
pub const AIRPLANE_MATERIAL_ID: i32 = 0x13;

/// Native `PI` constant (`I3d_math.h:12`, `0x40490fdb`).
pub const AIRPLANE_PI: f32 = core::f32::consts::PI;
/// Native `MRG_ZERO` threshold (`ls3df.h:48`).
pub const AIRPLANE_MRG_ZERO: f32 = 1e-8_f32;

/// `C_airplane::C_airplane` entry, GAME RVA 0x9390 (VA 0x409390).
pub const AIRPLANE_CTOR_ENTRY: u32 = 0x409390;
/// `C_airplane::\`scalar deleting destructor'` entry, GAME RVA 0x9500 (VA 0x409500).
pub const AIRPLANE_SCALAR_DELETING_DTOR_ENTRY: u32 = 0x409500;
/// `C_airplane::~C_airplane` entry, GAME RVA 0x9520 (VA 0x409520).
pub const AIRPLANE_DTOR_ENTRY: u32 = 0x409520;
/// `C_airplane::NextNode` entry, GAME RVA 0xa8e0 (VA 0x40a8e0).
pub const AIRPLANE_NEXT_NODE_ENTRY: u32 = 0x40a8e0;
/// `C_airplane::AI_fly` entry, GAME RVA 0xae30 (VA 0x40ae30).
pub const AIRPLANE_AI_FLY_ENTRY: u32 = 0x40ae30;
/// `C_airplane::Vrtule` entry, GAME RVA 0xba70 (VA 0x40ba70).
pub const AIRPLANE_VRTULE_ENTRY: u32 = 0x40ba70;
/// `C_airplane::Start` entry, GAME RVA 0xc610 (VA 0x40c610).
pub const AIRPLANE_START_ENTRY: u32 = 0x40c610;
/// `C_airplane::Start2` entry, GAME RVA 0xc7f0 (VA 0x40c7f0).
pub const AIRPLANE_START2_ENTRY: u32 = 0x40c7f0;
/// `C_airplane::InitVrtule` entry, GAME RVA 0xc810 (VA 0x40c810).
pub const AIRPLANE_INIT_VRTULE_ENTRY: u32 = 0x40c810;
/// `C_airplane::UpdateParticles` entry, GAME RVA 0xcb00 (VA 0x40cb00).
pub const AIRPLANE_UPDATE_PARTICLES_ENTRY: u32 = 0x40cb00;
/// `C_airplane::GetEnginesPos` entry, GAME RVA 0xcd40 (VA 0x40cd40).
pub const AIRPLANE_GET_ENGINES_POS_ENTRY: u32 = 0x40cd40;
/// `C_airplane::InitSounds` entry, GAME RVA 0xd5c0 (VA 0x40d5c0).
pub const AIRPLANE_INIT_SOUNDS_ENTRY: u32 = 0x40d5c0;
/// `C_airplane::ReleaseSounds` entry, GAME RVA 0xd680 (VA 0x40d680).
pub const AIRPLANE_RELEASE_SOUNDS_ENTRY: u32 = 0x40d680;
/// `C_airplane::IsDestroyed` entry, GAME RVA 0xd6c0 (VA 0x40d6c0).
pub const AIRPLANE_IS_DESTROYED_ENTRY: u32 = 0x40d6c0;
/// `C_airplane::SaveGameGetSize` entry, GAME RVA 0xd6f0 (VA 0x40d6f0).
pub const AIRPLANE_SAVE_GAME_GET_SIZE_ENTRY: u32 = 0x40d6f0;
/// `C_airplane::PlaySound` entry, GAME RVA 0xd980 (VA 0x40d980).
pub const AIRPLANE_PLAY_SOUND_ENTRY: u32 = 0x40d980;
/// `C_airplane::TickSounds` entry, GAME RVA 0xd9f0 (VA 0x40d9f0).
pub const AIRPLANE_TICK_SOUNDS_ENTRY: u32 = 0x40d9f0;
/// `C_airplane::ChangeState` entry, GAME RVA 0xdce0 (VA 0x40dce0).
pub const AIRPLANE_CHANGE_STATE_ENTRY: u32 = 0x40dce0;
/// `C_airplane::ShowDamageIndicator` entry, GAME RVA 0xddd0 (VA 0x40ddd0).
pub const AIRPLANE_SHOW_DAMAGE_INDICATOR_ENTRY: u32 = 0x40ddd0;
/// `C_airplane::GetMaterialID` entry, GAME RVA 0xdf30 (VA 0x40df30).
pub const AIRPLANE_GET_MATERIAL_ID_ENTRY: u32 = 0x40df30;

/// 3D vector alias matching `S_vector` (`[x, y, z]`).
pub type AirplaneVec3 = [f32; 3];
/// Opaque handle to an `I3D_frame` owned or referenced by `C_airplane`.
pub type AirplaneFrameId = u32;
/// Opaque handle to a dynamic collision object owned by `C_airplane`.
pub type AirplaneCollId = u32;
/// Opaque handle to an `I3D_sound` owned by `C_airplane`.
pub type AirplaneSoundId = u32;
/// The 6 contiguous collision handles ignored during `AI_fly`'s nose sweep
/// (`coll_engine_left`, `coll_engine_right`, `coll_parts[0..4]`).
pub type AirplaneCollIgnoreList = [Option<AirplaneCollId>; 6];

/// The three world-space points computed by `C_airplane::GetEnginesPos`
/// (`C_airplane.cpp:694-709`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirplaneEnginePositions {
    /// Left engine world position (`(pos - side * 2.9) + dir * 4.0`).
    pub engine_left: AirplaneVec3,
    /// Right engine world position (`(pos + side * 2.9) + dir * 4.0`).
    pub engine_right: AirplaneVec3,
    /// Nose world position (`(pos + up * 0.7) + dir * 7.5`).
    pub nose: AirplaneVec3,
}

/// Dynamic actor owner attached to a nose-sweep sphere hit in `C_airplane::AI_fly`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirplaneHitOwner {
    pub actor_id: u32,
    pub actor_type: i32,
    pub world_pos: AirplaneVec3,
}

/// Sphere-sweep collision result returned by `TestSphereB` in `C_airplane::AI_fly`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirplaneSphereHit {
    pub flags: u32,
    pub hit_pos: AirplaneVec3,
    pub hit_normal: AirplaneVec3,
    pub owner: Option<AirplaneHitOwner>,
}

/// Payload delivered to `owner->Collision(...)` when `C_airplane::AI_fly` pushes
/// an alive actor out of the nose's path (`C_airplane.cpp:374-383`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirplaneActorCollision {
    pub target_actor_id: u32,
    pub from: AirplaneVec3,
    pub push: AirplaneVec3,
    pub hit_normal: AirplaneVec3,
    pub force: f32,
    pub frame: Option<AirplaneFrameId>,
}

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

/// One outgoing connection of a path-web node examined by `C_airplane::Start`,
/// `NextNode`, and `AI_fly` (`C_airplane.cpp:285-304, 345-349, 549-553`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirplaneWebConnection {
    pub target_node_index: usize,
    pub flags: u32,
}

/// Typed runtime state for `C_airplane` members (mafia-re c894500
/// `game/vehicles/C_airplane.h:122-181`).
#[derive(Clone, Debug, PartialEq)]
pub struct AirplaneState {
    /// Base `C_actor::type` (`ACTOR_AIRPLANE` = `0x16`).
    pub actor_type: i32,
    /// Base `C_actor::act_state`.
    pub act_state: i32,
    /// Base `C_actor::pos`.
    pub pos: [f32; 3],
    /// Base `C_actor::dir`.
    pub dir: [f32; 3],
    /// Base `C_actor::frame`.
    pub frame: Option<AirplaneFrameId>,
    /// Base `C_actor::own_frame` (whether `~C_actor` releases `frame`).
    pub own_frame: bool,
    /// +0x70 `acceleration` (5.0 m/s^2 from constructor).
    pub acceleration: f32,
    /// +0x74 `max_speed` (25.0 m/s from constructor).
    pub max_speed: f32,
    /// +0x78 `start_speed` (0.0 from constructor).
    pub start_speed: f32,
    /// +0x7c `propeller_speed` (5.0 from constructor).
    pub propeller_speed: f32,
    /// +0x80 `taxi_speed` (9.0 from constructor).
    pub taxi_speed: f32,
    /// +0x84 `turn_factor` (1.0 from constructor).
    pub turn_factor: f32,
    /// +0x88 `pitch_min` (0.8 from constructor).
    pub pitch_min: f32,
    /// +0x8c `pitch_max` (1.5 from constructor).
    pub pitch_max: f32,
    /// +0x90 `sound_ids[AIRPLANE_SOUNDS]` (`[0x82, 0x83, 0x84]`).
    pub sound_ids: [i32; AIRPLANE_SOUNDS],
    /// +0x9c `propeller_turn_start` (0.01 from constructor).
    pub propeller_turn_start: f32,
    /// +0xa0 `propeller_turn_max` (0.1 from constructor).
    pub propeller_turn_max: f32,
    /// +0xa4 `propeller_turn_accel` (0.015 from constructor).
    pub propeller_turn_accel: f32,
    /// +0xa8 `max_energy` (400.0 from constructor).
    pub max_energy: f32,
    /// +0xac `particle_damaged` (9 from constructor).
    pub particle_damaged: i32,
    /// +0xb0 `particle_destroyed` (6 from constructor).
    pub particle_destroyed: i32,
    /// +0xb4 `state` (`AIRPLANE_STATE_*`).
    pub state: i32,
    /// +0xb8 `speed` (m/s).
    pub speed: f32,
    /// +0xbc `turn_progress` (0.0 from constructor and `NextNode`).
    pub turn_progress: f32,
    /// +0xc0 `rot_pitch`.
    pub rot_pitch: SQuat,
    /// +0xd0 `rot`.
    pub rot: SQuat,
    /// +0xe0 `rot_init`.
    pub rot_init: SQuat,
    /// +0xf0 `rot_from`.
    pub rot_from: SQuat,
    /// +0x100 `rot_to`.
    pub rot_to: SQuat,
    /// +0x110 `node` index into the mission web path.
    pub node: Option<usize>,
    /// +0x114 `prev_node` index into the mission web path.
    pub prev_node: Option<usize>,
    /// +0x118 `vrt` standing propeller blade child frames.
    pub vrt: Vec<AirplaneFrameId>,
    /// +0x128 `on_vrt` blurred running propeller child frames.
    pub on_vrt: Vec<AirplaneFrameId>,
    /// +0x138 `propeller_angle` (radians, wrapped at `2 * PI`).
    pub propeller_angle: f32,
    /// +0x13c `propeller_turn` (radians per tick).
    pub propeller_turn: f32,
    /// +0x140 `propeller_axis` (axis passed to child `SetDir`).
    pub propeller_axis: [f32; 3],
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
    /// +0x1d8 `smoke_state_left` (`AIRPLANE_SMOKE_*`).
    pub smoke_state_left: i32,
    /// +0x1dc `smoke_state_right` (`AIRPLANE_SMOKE_*`).
    pub smoke_state_right: i32,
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
            actor_type: AIRPLANE_ACTOR_TYPE,
            act_state: AIRPLANE_ACTSTATE_ACTIVE,
            pos: [0.0, 0.0, 0.0],
            dir: [0.0, 0.0, 0.0],
            frame: None,
            own_frame: false,
            acceleration: 5.0,
            max_speed: 25.0,
            start_speed: 0.0,
            propeller_speed: 5.0,
            taxi_speed: 9.0,
            turn_factor: 1.0,
            pitch_min: 0.8,
            pitch_max: 1.5,
            sound_ids: [
                AIRPLANE_SNDID_IDLE,
                AIRPLANE_SNDID_TAKEOFF,
                AIRPLANE_SNDID_FLIGHT,
            ],
            propeller_turn_start: 0.01,
            propeller_turn_max: 0.1,
            propeller_turn_accel: 0.015,
            max_energy: 400.0,
            particle_damaged: AIRPLANE_PARTICLE_DAMAGED,
            particle_destroyed: AIRPLANE_PARTICLE_DESTROYED,
            state: AIRPLANE_STATE_NONE,
            speed: 0.0,
            turn_progress: 0.0,
            rot_pitch: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            rot: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            rot_init: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            rot_from: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            rot_to: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            node: None,
            prev_node: None,
            vrt: Vec::new(),
            on_vrt: Vec::new(),
            propeller_angle: 0.0,
            propeller_turn: 0.0,
            propeller_axis: [0.0, 0.0, 0.0],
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
            smoke_state_left: AIRPLANE_SMOKE_NONE,
            smoke_state_right: AIRPLANE_SMOKE_NONE,
        }
    }

    /// `C_airplane::PlaySound` (`C_airplane.cpp:845-859`): crossfades to
    /// `sound` when it is in range and differs from `sound_new`.
    pub fn play_sound(&mut self, sound: usize, backend: &mut impl AirplaneBackend) {
        airplane_play_sound(self, sound, backend);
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

/// Base `C_actor::~C_actor` teardown boundary for `C_airplane::~C_airplane` and
/// `C_airplane::\`scalar deleting destructor'` (`C_actor.cpp:918-925`).
pub trait AirplaneLifecycleBackend {
    /// Native `cutscene.RemoveActor(this, flag)`.
    fn cutscene_remove_actor(&mut self, flag: bool);
    /// Native `frame->Release()` when `own_frame && frame`.
    fn release_frame(&mut self, frame: AirplaneFrameId);
    /// Native `DelActorFromGlobal(this)` (alongside `global_refs--`).
    fn del_actor_from_global(&mut self);
}

/// Shared query for the actor's frame forward direction (`frame->GetDir()`).
pub trait AirplaneFrameDir {
    /// Native `frame->GetDir()`.
    fn frame_get_dir(&self) -> AirplaneVec3;
}

/// Frame orientation and dynamic-collision boundary for `C_airplane::NextNode`
/// and `C_airplane::AI_fly` (`C_airplane.cpp:280-386`).
pub trait AirplaneFlightBackend: AirplaneBackend + AirplaneFrameDir {
    /// Native `frame->SetDir(dir, roll)`.
    fn frame_set_dir(&mut self, dir: AirplaneVec3, roll: f32);
    /// Native `frame->GetRot()`.
    fn frame_get_rot(&self) -> SQuat;
    /// Native `frame->GetLocalMatrix()(row)` (row 0 = local X, row 2 = local Z).
    fn frame_get_local_axis(&self, row: usize) -> AirplaneVec3;
    /// Native `gifCollision.DynSetNextCollOwnerMult(&coll_engine_left, 6, NULL)`.
    fn dyn_set_next_coll_owner_mult(&mut self, ignored: AirplaneCollIgnoreList);
    /// Native `gifCollision.DynSetNextCollOwner(NULL, NULL)`.
    fn dyn_clear_next_coll_owner(&mut self);
    /// Native `gifCollision.TestSphereB(from, step, radius, &hit_pos, &hit_normal, flags_a, flags_b)`.
    fn test_sphere_b(
        &mut self,
        from: AirplaneVec3,
        step: AirplaneVec3,
        radius: f32,
        flags_a: u32,
        flags_b: u32,
    ) -> Option<AirplaneSphereHit>;
    /// Native `owner->Collision(this, from, push, hit_normal, 4000.0f, frame)`.
    fn notify_actor_collision(&mut self, collision: AirplaneActorCollision);
}

/// Child-frame boundary for `C_airplane::InitVrtule` and `C_airplane::Vrtule`
/// (`C_airplane.cpp:389-429, 585-591`).
pub trait AirplaneVrtuleBackend {
    /// Native `child->SetOn(on)`.
    fn child_frame_set_on(&mut self, frame: AirplaneFrameId, on: bool);
    /// Native `child->SetDir(axis, angle)`.
    fn child_frame_set_dir(&mut self, frame: AirplaneFrameId, axis: AirplaneVec3, angle: f32);
    /// Native `child->Update()`.
    fn child_frame_update(&mut self, frame: AirplaneFrameId);
}

/// Effects boundary for `C_airplane::UpdateParticles` (`C_airplane.cpp:647-691`).
pub trait AirplaneParticleBackend: AirplaneBackend {
    /// Native `act_mission->GetEffects()->CreateParticle(effect_id, pos, dir, flags, frame)`.
    fn create_particle(
        &mut self,
        effect_id: i32,
        pos: AirplaneVec3,
        dir: AirplaneVec3,
        flags: u32,
        frame: Option<AirplaneFrameId>,
    ) -> i32;
}

/// Sound-creation and Doppler boundary for `C_airplane::InitSounds` and
/// `C_airplane::TickSounds` (`C_airplane.cpp:727-752, 862-890`).
pub trait AirplaneSoundBackend: AirplaneBackend + AirplaneFrameDir {
    /// Native `(I3D_sound *)driver->CreateFrame(FRAME_SOUND)`.
    fn create_sound_frame(&mut self) -> Option<AirplaneSoundId>;
    /// Native `sound_table.ConstructSound(sound, sound_id)`.
    fn construct_sound(&mut self, sound: AirplaneSoundId, sound_id: i32) -> bool;
    /// Native `sound->Release()` when `ConstructSound` fails before sector insertion.
    fn sound_release_only(&mut self, sound: AirplaneSoundId);
    /// Native `sound->SetLoop(looping)`.
    fn sound_set_loop(&mut self, sound: AirplaneSoundId, looping: bool);
    /// Native `sound->LinkTo(frame, flags)`.
    fn sound_link_to(&mut self, sound: AirplaneSoundId, frame: Option<AirplaneFrameId>, flags: u32);
    /// Native `act_mission->GetScene()->GetPrimarySector()->AddSound(sound)`.
    fn primary_sector_add_sound(&mut self, sound: AirplaneSoundId);
    /// Native `sound->SetVelocity(velocity)`.
    fn sound_set_velocity(&mut self, sound: AirplaneSoundId, velocity: AirplaneVec3);
}

#[inline]
fn vec3_add(a: AirplaneVec3, b: AirplaneVec3) -> AirplaneVec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn vec3_sub(a: AirplaneVec3, b: AirplaneVec3) -> AirplaneVec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn vec3_scale(v: AirplaneVec3, s: f32) -> AirplaneVec3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline]
fn vec3_dot(a: AirplaneVec3, b: AirplaneVec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_magnitude(v: AirplaneVec3) -> f32 {
    if !v.iter().all(|c| c.is_finite()) {
        return 0.0;
    }
    let sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !sq.is_finite() || sq < AIRPLANE_MRG_ZERO {
        return 0.0;
    }
    if (sq - 1.0).abs() < AIRPLANE_MRG_ZERO {
        return 1.0;
    }
    sq.sqrt()
}

/// Faithful port of `S_vector::Normalize` (`I3d_math.h:239-256`) with finite guards.
fn vec3_normalize(mut v: AirplaneVec3) -> AirplaneVec3 {
    if !v.iter().all(|c| c.is_finite()) {
        return [0.0, 1.0, 0.0];
    }
    let sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !sq.is_finite() {
        return [0.0, 1.0, 0.0];
    }
    if (sq - 1.0).abs() < AIRPLANE_MRG_ZERO {
        return v;
    }
    if sq < AIRPLANE_MRG_ZERO {
        if v[0] != 0.0 {
            v[0] = if v[0] < 0.0 { -1.0 } else { 1.0 };
        } else if v[2] != 0.0 {
            v[2] = if v[2] < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if v[1] < 0.0 { -1.0 } else { 1.0 };
        }
        return v;
    }
    let inv = 1.0 / sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Faithful port of `S_vector::AngleTo` (`I3d_math.cpp:802-809`) with division
/// and `acos` domain guards.
fn vec3_angle_to(a: AirplaneVec3, b: AirplaneVec3) -> f32 {
    if !a.iter().all(|c| c.is_finite()) || !b.iter().all(|c| c.is_finite()) {
        return 0.0;
    }
    let denom = vec3_magnitude(a) * vec3_magnitude(b);
    if !denom.is_finite() || denom < AIRPLANE_MRG_ZERO {
        return 0.0;
    }
    let dot = vec3_dot(a, b);
    if !dot.is_finite() {
        return 0.0;
    }
    let cos_val = (dot / denom).clamp(-1.0, 1.0);
    if !cos_val.is_finite() {
        return 0.0;
    }
    cos_val.acos()
}

/// Faithful port of `S_vector2::DistanceToLine` (`I3d_math.h:661-666`) with
/// division and finite guards.
fn vec2_distance_to_line(pt: [f32; 2], p: [f32; 2], dir: [f32; 2]) -> f32 {
    if !pt.iter().all(|c| c.is_finite())
        || !p.iter().all(|c| c.is_finite())
        || !dir.iter().all(|c| c.is_finite())
    {
        return 0.0;
    }
    let mut n = [-dir[1], dir[0]];
    let len_sq = n[0] * n[0] + n[1] * n[1];
    if len_sq.is_finite() && len_sq > 0.0 {
        let len = len_sq.sqrt();
        if len > AIRPLANE_MRG_ZERO && len.is_finite() {
            n[0] /= len;
            n[1] /= len;
        }
    }
    let d = (pt[0] * n[0] + pt[1] * n[1]) - (p[0] * n[0] + p[1] * n[1]);
    if d.is_finite() {
        d
    } else {
        0.0
    }
}

/// Faithful port of `S_quat::Make(const S_vector &axis, float angle)`
/// (`I3d_math.cpp:1020-1035`) with full finite and degenerate-norm guards.
fn quat_make_axis_angle(axis: AirplaneVec3, angle: f32) -> SQuat {
    if !angle.is_finite() || !axis.iter().all(|c| c.is_finite()) {
        return SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
    }
    let half = angle * 0.5;
    let s = half.cos();
    let sin_half = half.sin();
    let vx = axis[0] * sin_half;
    let vy = axis[1] * sin_half;
    let vz = axis[2] * sin_half;
    let sq = vx * vx + vy * vy + vz * vz + s * s;
    if !sq.is_finite() || sq < AIRPLANE_MRG_ZERO {
        return SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
    }
    if (sq - 1.0).abs() < AIRPLANE_MRG_ZERO {
        return SQuat {
            wxyz: [s, vx, vy, vz],
        };
    }
    let inv = 1.0 / sq.sqrt();
    SQuat {
        wxyz: [s * inv, vx * inv, vy * inv, vz * inv],
    }
}

/// Scans `conns` from highest index down to 0 and returns the lowest-index
/// non-`WEBF_ONEWAY` target node, matching `C_airplane.cpp:285-289, 300-304, 345-349`.
fn find_next_web_node(conns: &[AirplaneWebConnection]) -> Option<usize> {
    let mut next = None;
    for conn in conns.iter().rev() {
        if (conn.flags & AIRPLANE_WEBF_ONEWAY) == 0 {
            next = Some(conn.target_node_index);
        }
    }
    next
}

#[inline]
fn sound_slot(
    sounds: &[Option<AirplaneSoundId>; AIRPLANE_SOUNDS],
    idx: i32,
) -> Option<AirplaneSoundId> {
    if idx >= 0 && (idx as usize) < AIRPLANE_SOUNDS {
        sounds[idx as usize]
    } else {
        None
    }
}

/// Original `C_airplane::C_airplane`, GAME RVA 0x9390 (VA 0x409390;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:25-66`): initializes an
/// airplane actor with `ACTOR_AIRPLANE`, default flight/propeller/pitch/damage
/// parameters, sound IDs `0x82..=0x84`, and inactive sound/particle handles.
pub fn airplane_construct() -> AirplaneState {
    let mut airplane = AirplaneState::new();
    airplane.actor_type = AIRPLANE_ACTOR_TYPE;
    airplane.acceleration = 5.0;
    airplane.max_speed = 25.0;
    airplane.start_speed = 0.0;
    airplane.node = None;
    airplane.turn_factor = 1.0;
    airplane.prev_node = None;
    airplane.start_node_id = 666;
    airplane.turn_progress = 0.0;
    airplane.propeller_angle = 0.0;
    airplane.sound_ids = [
        AIRPLANE_SNDID_IDLE,
        AIRPLANE_SNDID_TAKEOFF,
        AIRPLANE_SNDID_FLIGHT,
    ];
    airplane.sounds = [None; AIRPLANE_SOUNDS];
    airplane.max_energy = 400.0;
    airplane.engines = AirplaneEngines::new(airplane.max_energy, airplane.max_energy);
    airplane.pitch_min = 0.8;
    airplane.pitch_max = 1.5;
    airplane.propeller_turn_start = 0.01;
    airplane.propeller_turn_max = 0.1;
    airplane.propeller_turn_accel = 0.015;
    airplane.particle_damaged = AIRPLANE_PARTICLE_DAMAGED;
    airplane.particle_destroyed = AIRPLANE_PARTICLE_DESTROYED;
    airplane.smoke_particle_left = -1;
    airplane.smoke_particle_right = -1;
    airplane.propeller_speed = 5.0;
    airplane.taxi_speed = 9.0;
    airplane.sound_old = -1;
    airplane.sound_new = -1;
    airplane.show_on_vrt = false;
    airplane.show_vrt = false;
    airplane.sound_old_volume = 0.0;
    airplane.sound_new_volume = 0.0;
    airplane.show_damage = false;
    airplane
}

/// Original `C_airplane::~C_airplane`, GAME RVA 0x9520 (VA 0x409520;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:69-71` + member/base teardown
/// `C_actor::~C_actor` at `C_actor.cpp:918-925`): clears owned propeller frame
/// vectors (`on_vrt`, `vrt`), removes the actor from the cutscene manager,
/// releases `frame` when `own_frame` is set, and removes the actor from the
/// global actor list.
pub fn airplane_destroy(airplane: &mut AirplaneState, backend: &mut impl AirplaneLifecycleBackend) {
    airplane.on_vrt.clear();
    airplane.vrt.clear();
    backend.cutscene_remove_actor(false);
    let owned = airplane.own_frame;
    airplane.own_frame = false;
    if let Some(frame_id) = airplane.frame.take() {
        if owned {
            backend.release_frame(frame_id);
        }
    }
    backend.del_actor_from_global();
}

/// Original `C_airplane::\`scalar deleting destructor'`, GAME RVA 0x9500
/// (VA 0x409500; mafia-re c894500 `game/vehicles/C_airplane.h:197-198`):
/// runs [`airplane_destroy`] (`~C_airplane`) and returns `true` when MSVC's
/// deleting-destructor flag bit 0 (`flags & 1 != 0`) requests `operator delete`.
pub fn airplane_scalar_deleting_destructor(
    airplane: &mut AirplaneState,
    flags: u32,
    backend: &mut impl AirplaneLifecycleBackend,
) -> bool {
    airplane_destroy(airplane, backend);
    (flags & 1) != 0
}

/// Original `C_airplane::NextNode`, GAME RVA 0xa8e0 (VA 0x40a8e0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:280-328`):
///
/// Resets `turn_progress` to `0.0`, selects the lowest-index non-`WEBF_ONEWAY`
/// outgoing node from `node` (deactivating the airplane and hiding its frame if
/// none exists), advances `prev_node`/`node`, and when a following `after` node
/// exists computes the banked/pitched target rotation `rot_to` using planar
/// (Y=0) path vectors before recording `rot_from = rot`.
pub fn airplane_next_node(airplane: &mut AirplaneState, backend: &mut impl AirplaneFlightBackend) {
    airplane.turn_progress = 0.0;
    let cur_node = match airplane.node {
        Some(idx) => idx,
        None => {
            airplane.state = AIRPLANE_STATE_NONE;
            airplane.act_state = AIRPLANE_ACTSTATE_NONE;
            backend.set_act_state(AIRPLANE_ACTSTATE_NONE);
            backend.set_frame_on(false);
            return;
        }
    };
    let next_idx = match find_next_web_node(backend.web_node_conns(cur_node)) {
        Some(idx) => idx,
        None => {
            airplane.state = AIRPLANE_STATE_NONE;
            airplane.act_state = AIRPLANE_ACTSTATE_NONE;
            backend.set_act_state(AIRPLANE_ACTSTATE_NONE);
            backend.set_frame_on(false);
            return;
        }
    };
    airplane.prev_node = Some(cur_node);
    airplane.node = Some(next_idx);

    if let Some(after_idx) = find_next_web_node(backend.web_node_conns(next_idx)) {
        let mut node_pos = backend.web_node_pos(next_idx);
        let mut after_pos = backend.web_node_pos(after_idx);
        let mut prev_pos = backend.web_node_pos(cur_node);
        node_pos[1] = 0.0;
        prev_pos[1] = 0.0;
        after_pos[1] = 0.0;
        let from_prev = vec3_sub(node_pos, prev_pos);
        let to_after = vec3_sub(after_pos, node_pos);
        let angle = vec3_angle_to(from_prev, to_after);

        let saved_dir = backend.frame_get_dir();
        backend.frame_set_dir(to_after, 0.0);
        airplane.rot_to = backend.frame_get_rot();
        let turn_angle = angle * airplane.turn_factor;
        let turn = quat_make_axis_angle(backend.frame_get_local_axis(2), turn_angle);
        if airplane.state == AIRPLANE_STATE_FLYING {
            airplane.rot_pitch = quat_make_axis_angle(backend.frame_get_local_axis(0), -0.24);
        }
        backend.frame_set_dir(saved_dir, 0.0);
        if airplane.state != AIRPLANE_STATE_STANDING {
            airplane.rot_to = airplane.rot_to.compose(airplane.rot_pitch).compose(turn);
        }
    }
    airplane.rot_from = airplane.rot;
}

/// Original `C_airplane::AI_fly`, GAME RVA 0xae30 (VA 0x40ae30;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:333-386`):
///
/// Advances `turn_progress` along `prev_node -> node`, steers toward the
/// interpolated point on `node -> next` (or directly toward `node` when no
/// `prev_node` or `next` exists), sweeps a 2.7 m sphere ahead of the nose
/// while ignoring the airplane's own 6 dynamic collision shapes, pushes any
/// struck `ACTOR_HUMAN`/`ACTOR_ENTITY`/`ACTOR_PLAYER` sideways at 5 m/s with
/// 4000.0 force, and integrates `pos += step`.
pub fn airplane_ai_fly(
    airplane: &mut AirplaneState,
    time: u32,
    backend: &mut impl AirplaneFlightBackend,
) {
    let node_idx = match airplane.node {
        Some(idx) => idx,
        None => return,
    };
    let node_pos = backend.web_node_pos(node_idx);
    let dt_sec = (time as f32) * 0.001;
    let speed = if airplane.speed.is_finite() {
        airplane.speed
    } else {
        0.0
    };
    let advance = {
        let d = speed * dt_sec;
        if d.is_finite() {
            d
        } else {
            0.0
        }
    };

    if let Some(prev_idx) = airplane.prev_node {
        let prev_pos = backend.web_node_pos(prev_idx);
        let seg = vec3_sub(node_pos, prev_pos);
        let tp = if airplane.turn_progress.is_finite() {
            airplane.turn_progress
        } else {
            0.0
        };
        let seg_dir = vec3_normalize(seg);
        let along = vec3_add(
            vec3_add(prev_pos, vec3_scale(seg, tp)),
            vec3_scale(seg_dir, advance),
        );
        let seg_len = vec3_magnitude(seg);
        if seg_len > AIRPLANE_MRG_ZERO && seg_len.is_finite() {
            let new_tp = vec3_magnitude(vec3_sub(along, prev_pos)) / seg_len;
            airplane.turn_progress = if new_tp.is_finite() { new_tp } else { 1.0 };
        } else {
            airplane.turn_progress = 1.0;
        }
        if let Some(next_idx) = find_next_web_node(backend.web_node_conns(node_idx)) {
            let next_pos = backend.web_node_pos(next_idx);
            let target = vec3_add(
                node_pos,
                vec3_scale(vec3_sub(next_pos, node_pos), airplane.turn_progress),
            );
            airplane.dir = vec3_sub(target, airplane.pos);
        } else {
            airplane.dir = vec3_sub(node_pos, airplane.pos);
        }
    } else {
        airplane.dir = vec3_sub(node_pos, airplane.pos);
    }

    airplane.dir = vec3_normalize(airplane.dir);
    let step = vec3_scale(airplane.dir, advance);

    let ignored: AirplaneCollIgnoreList = [
        airplane.coll_engine_left,
        airplane.coll_engine_right,
        airplane.coll_parts[0],
        airplane.coll_parts[1],
        airplane.coll_parts[2],
        airplane.coll_parts[3],
    ];
    backend.dyn_set_next_coll_owner_mult(ignored);

    let frame_rot = backend.frame_get_rot();
    let rot_mat = if frame_rot.wxyz.iter().all(|c| c.is_finite()) {
        frame_rot.rotation_matrix()
    } else {
        SMatrix::identity()
    };
    let nose_offset = rot_mat.transform_point([0.0, 0.3, 4.4]);
    let from = vec3_add(airplane.pos, nose_offset);

    let hit = backend.test_sphere_b(from, step, 2.7, 0, AIRPLANE_COLF_ALL);
    backend.dyn_clear_next_coll_owner();

    if let Some(hit) = hit {
        // Native C_airplane.cpp:371-373 only assigns `obj` when DYNCOLL_DYNAMIC
        // is set (leaving it uninitialized otherwise); safe Rust requires both
        // the flag and a valid dynamic owner.
        if (hit.flags & AIRPLANE_DYNCOLL_DYNAMIC) != 0 {
            if let Some(owner) = hit.owner {
                if owner.actor_type == AIRPLANE_ACTOR_HUMAN
                    || owner.actor_type == AIRPLANE_ACTOR_ENTITY
                    || owner.actor_type == AIRPLANE_ACTOR_PLAYER
                {
                    let side = vec2_distance_to_line(
                        [owner.world_pos[0], owner.world_pos[2]],
                        [from[0], from[2]],
                        [step[0], step[2]],
                    );
                    let raw_push = if side < 0.0 {
                        [step[2], step[1], -step[0]]
                    } else {
                        [-step[2], step[1], step[0]]
                    };
                    let push = vec3_scale(vec3_normalize(raw_push), 5.0);
                    backend.notify_actor_collision(AirplaneActorCollision {
                        target_actor_id: owner.actor_id,
                        from,
                        push,
                        hit_normal: hit.hit_normal,
                        force: 4000.0,
                        frame: airplane.frame,
                    });
                }
            }
        }
    }

    airplane.pos = vec3_add(airplane.pos, step);
}

/// Original `C_airplane::InitVrtule`, GAME RVA 0xc810 (VA 0x40c810;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:585-591`): toggles standing
/// (`vrt`) and running (`on_vrt`) propeller child frames in reverse order to
/// match `show_vrt` and `show_on_vrt`.
pub fn airplane_init_vrtule(airplane: &AirplaneState, backend: &mut impl AirplaneVrtuleBackend) {
    for &frm in airplane.vrt.iter().rev() {
        backend.child_frame_set_on(frm, airplane.show_vrt);
    }
    for &frm in airplane.on_vrt.iter().rev() {
        backend.child_frame_set_on(frm, airplane.show_on_vrt);
    }
}

/// Original `C_airplane::Vrtule`, GAME RVA 0xba70 (VA 0x40ba70;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:389-429`):
///
/// Switches from standing blades (`vrt`) to blurred blades (`on_vrt`) once
/// `speed > propeller_speed`, rotates active propeller frames around
/// `propeller_axis` (wrapping `propeller_angle` at `2 * PI`), and updates
/// `propeller_turn` with the native double `< propeller_turn_max` check.
pub fn airplane_vrtule(
    airplane: &mut AirplaneState,
    time: u32,
    backend: &mut impl AirplaneVrtuleBackend,
) {
    let two_pi = 2.0 * AIRPLANE_PI;
    if !airplane.propeller_angle.is_finite() {
        airplane.propeller_angle = 0.0;
    }
    if airplane.speed > airplane.propeller_speed && airplane.show_vrt {
        airplane.show_vrt = false;
        airplane.show_on_vrt = true;
        airplane.propeller_angle = 0.0;
        airplane_init_vrtule(airplane, backend);
    }
    if airplane.show_vrt {
        let turn_step = if airplane.propeller_turn.is_finite() {
            airplane.propeller_turn
        } else {
            0.0
        };
        for &frm in &airplane.vrt {
            airplane.propeller_angle += turn_step;
            if airplane.propeller_angle > two_pi {
                airplane.propeller_angle -= two_pi;
            }
            backend.child_frame_set_dir(frm, airplane.propeller_axis, airplane.propeller_angle);
            backend.child_frame_update(frm);
        }
        if airplane.propeller_turn < airplane.propeller_turn_max {
            let accel = (time as f32) * airplane.propeller_turn_accel * 0.001;
            if accel.is_finite() {
                airplane.propeller_turn += accel;
            }
        }
        // Preserves native C_airplane.cpp:414-415 `<` condition verbatim.
        if airplane.propeller_turn < airplane.propeller_turn_max {
            airplane.propeller_turn = airplane.propeller_turn_max;
        }
    }
    if airplane.show_on_vrt {
        for &frm in &airplane.on_vrt {
            airplane.propeller_angle += 0.02;
            if airplane.propeller_angle > two_pi {
                airplane.propeller_angle -= two_pi;
            }
            backend.child_frame_set_dir(frm, airplane.propeller_axis, airplane.propeller_angle);
            backend.child_frame_update(frm);
        }
    }
}

/// Original `C_airplane::UpdateParticles`, GAME RVA 0xcb00 (VA 0x40cb00;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:647-691`):
///
/// Updates smoke particles attached to the airplane frame at the local engine
/// offsets `(-2.9, 0.0, 4.0)` and `(+2.9, 0.0, 4.0)`, transitioning each engine
/// into `AIRPLANE_SMOKE_DESTROYED` when energy equals `0.0` or
/// `AIRPLANE_SMOKE_DAMAGED` when energy drops below `max_energy * 0.5`.
pub fn airplane_update_particles(
    airplane: &mut AirplaneState,
    backend: &mut impl AirplaneParticleBackend,
) {
    let pos_left: AirplaneVec3 = [-2.9, 0.0, 4.0];
    let pos_right: AirplaneVec3 = [2.9, 0.0, 4.0];
    let smoke_dir: AirplaneVec3 = [0.0, 0.0, 1.0];
    let half_max = airplane.max_energy * 0.5;

    if airplane.engines.energy_1 == 0.0 {
        if airplane.smoke_state_left != AIRPLANE_SMOKE_DESTROYED {
            if airplane.smoke_particle_left != -1 {
                backend.destroy_particle(airplane.smoke_particle_left);
            }
            airplane.smoke_particle_left = backend.create_particle(
                airplane.particle_destroyed,
                pos_left,
                smoke_dir,
                0,
                airplane.frame,
            );
            airplane.smoke_state_left = AIRPLANE_SMOKE_DESTROYED;
        }
    } else if airplane.engines.energy_1 < half_max
        && airplane.smoke_state_left != AIRPLANE_SMOKE_DAMAGED
    {
        if airplane.smoke_particle_left != -1 {
            backend.destroy_particle(airplane.smoke_particle_left);
        }
        airplane.smoke_particle_left = backend.create_particle(
            airplane.particle_damaged,
            pos_left,
            smoke_dir,
            0,
            airplane.frame,
        );
        airplane.smoke_state_left = AIRPLANE_SMOKE_DAMAGED;
    }

    if airplane.engines.energy_2 == 0.0 {
        if airplane.smoke_state_right != AIRPLANE_SMOKE_DESTROYED {
            if airplane.smoke_particle_right != -1 {
                backend.destroy_particle(airplane.smoke_particle_right);
            }
            airplane.smoke_particle_right = backend.create_particle(
                airplane.particle_destroyed,
                pos_right,
                smoke_dir,
                0,
                airplane.frame,
            );
            airplane.smoke_state_right = AIRPLANE_SMOKE_DESTROYED;
        }
    } else if airplane.engines.energy_2 < half_max
        && airplane.smoke_state_right != AIRPLANE_SMOKE_DAMAGED
    {
        if airplane.smoke_particle_right != -1 {
            backend.destroy_particle(airplane.smoke_particle_right);
        }
        airplane.smoke_particle_right = backend.create_particle(
            airplane.particle_damaged,
            pos_right,
            smoke_dir,
            0,
            airplane.frame,
        );
        airplane.smoke_state_right = AIRPLANE_SMOKE_DAMAGED;
    }
}

/// Original `C_airplane::GetEnginesPos`, GAME RVA 0xcd40 (VA 0x40cd40;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:694-709`):
///
/// Transforms the basis vectors `(1,0,0)`, `(0,1,0)`, `(0,0,1)` by
/// `frame_rot.rotation_matrix()`, normalizes each axis, and returns the world
/// positions of the left engine (`-2.9 * side + 4.0 * dir`), right engine
/// (`+2.9 * side + 4.0 * dir`), and nose (`+0.7 * up + 7.5 * dir`) relative to
/// `airplane.pos`.
pub fn airplane_get_engines_pos(
    airplane: &AirplaneState,
    frame_rot: SQuat,
) -> AirplaneEnginePositions {
    let m = if frame_rot.wxyz.iter().all(|c| c.is_finite()) {
        frame_rot.rotation_matrix()
    } else {
        SMatrix::identity()
    };
    let side = vec3_normalize(m.transform_point([1.0, 0.0, 0.0]));
    let up = vec3_normalize(m.transform_point([0.0, 1.0, 0.0]));
    let dir = vec3_normalize(m.transform_point([0.0, 0.0, 1.0]));

    let engine_left = vec3_add(
        vec3_sub(airplane.pos, vec3_scale(side, 2.9)),
        vec3_scale(dir, 4.0),
    );
    let engine_right = vec3_add(
        vec3_add(airplane.pos, vec3_scale(side, 2.9)),
        vec3_scale(dir, 4.0),
    );
    let nose = vec3_add(
        vec3_add(airplane.pos, vec3_scale(up, 0.7)),
        vec3_scale(dir, 7.5),
    );
    AirplaneEnginePositions {
        engine_left,
        engine_right,
        nose,
    }
}

/// Original `C_airplane::InitSounds`, GAME RVA 0xd5c0 (VA 0x40d5c0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:727-752`):
///
/// Resets crossfade state and creates/constructs the 3 looping engine sounds
/// linked to `airplane.frame` and added to the primary sector, releasing any
/// frame whose `ConstructSound` call fails.
pub fn airplane_init_sounds(airplane: &mut AirplaneState, backend: &mut impl AirplaneSoundBackend) {
    airplane.sound_old = -1;
    airplane.sound_new = -1;
    airplane.sound_old_volume = 0.0;
    airplane.sound_new_volume = 0.0;

    for (slot, &sound_id) in airplane.sounds.iter_mut().zip(airplane.sound_ids.iter()) {
        let created = backend.create_sound_frame();
        *slot = created;
        if let Some(snd) = created {
            if !backend.construct_sound(snd, sound_id) {
                backend.sound_release_only(snd);
                *slot = None;
            } else {
                backend.sound_set_on(snd, false, false);
                backend.sound_set_loop(snd, true);
                backend.sound_link_to(snd, airplane.frame, 0);
                backend.primary_sector_add_sound(snd);
            }
        }
    }
}

/// Original `C_airplane::ReleaseSounds`, GAME RVA 0xd680 (VA 0x40d680;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:755-766`): deletes each live
/// engine sound from the primary sector, releases it, and clears its slot.
pub fn airplane_release_sounds(airplane: &mut AirplaneState, backend: &mut impl AirplaneBackend) {
    for slot in &mut airplane.sounds {
        if let Some(sound) = slot.take() {
            backend.release_sound(sound);
        }
    }
}

/// Original `C_airplane::PlaySound`, GAME RVA 0xd980 (VA 0x40d980;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:845-859`): crossfades to
/// `sound` when it is in range (`< AIRPLANE_SOUNDS`) and differs from
/// `sound_new`, resetting its volume to `0.0` and starting it with reset.
pub fn airplane_play_sound(
    airplane: &mut AirplaneState,
    sound: usize,
    backend: &mut impl AirplaneBackend,
) {
    if sound < AIRPLANE_SOUNDS && (sound as i32) != airplane.sound_new {
        airplane.sound_old = airplane.sound_new;
        airplane.sound_old_volume = airplane.sound_new_volume;
        airplane.sound_new = sound as i32;
        airplane.sound_new_volume = 0.0;
        if let Some(sound_id) = airplane.sounds[sound] {
            backend.sound_set_volume(sound_id, 0.0);
            backend.sound_set_on(sound_id, true, true);
        }
    }
}

/// Original `C_airplane::TickSounds`, GAME RVA 0xd9f0 (VA 0x40d9f0;
/// mafia-re c894500 `game/vehicles/C_airplane.cpp:862-890`):
///
/// Fades `sound_old` out and `sound_new` in over 6000 ms, turns off `sound_old`
/// once its volume reaches `<= 0.0`, clamps `sound_new_volume` at `1.0`, and
/// updates Doppler velocity (`frame->GetDir() * speed`) on active slots.
pub fn airplane_tick_sounds(
    airplane: &mut AirplaneState,
    time: u32,
    backend: &mut impl AirplaneSoundBackend,
) {
    let delta = (time as f32) / 6000.0;

    if airplane.sound_old != -1 {
        if !airplane.sound_old_volume.is_finite() {
            airplane.sound_old_volume = 0.0;
        }
        airplane.sound_old_volume -= delta;
        if airplane.sound_old_volume <= 0.0 {
            if let Some(sound_id) = sound_slot(&airplane.sounds, airplane.sound_old) {
                backend.sound_set_on(sound_id, false, false);
            }
            airplane.sound_old = -1;
            airplane.sound_old_volume = 0.0;
        } else if let Some(sound_id) = sound_slot(&airplane.sounds, airplane.sound_old) {
            backend.sound_set_volume(sound_id, airplane.sound_old_volume);
        }
    }

    if airplane.sound_new != -1 && airplane.sound_new_volume != 1.0 {
        if !airplane.sound_new_volume.is_finite() {
            airplane.sound_new_volume = 0.0;
        }
        airplane.sound_new_volume += delta;
        if airplane.sound_new_volume > 1.0 {
            airplane.sound_new_volume = 1.0;
        }
        if let Some(sound_id) = sound_slot(&airplane.sounds, airplane.sound_new) {
            backend.sound_set_volume(sound_id, airplane.sound_new_volume);
        }
    }

    let frame_dir = backend.frame_get_dir();
    let speed = if airplane.speed.is_finite() {
        airplane.speed
    } else {
        0.0
    };
    let raw_velocity = vec3_scale(frame_dir, speed);
    let velocity = if raw_velocity.iter().all(|c| c.is_finite()) {
        raw_velocity
    } else {
        [0.0, 0.0, 0.0]
    };

    if let Some(sound_id) = sound_slot(&airplane.sounds, airplane.sound_old) {
        backend.sound_set_velocity(sound_id, velocity);
    }
    if let Some(sound_id) = sound_slot(&airplane.sounds, airplane.sound_new) {
        backend.sound_set_velocity(sound_id, velocity);
    }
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
        let ratio = if airplane.max_energy.is_finite() && airplane.max_energy > 0.0 {
            let raw = (airplane.engines.energy_1 + airplane.engines.energy_2)
                / (2.0 * airplane.max_energy);
            if raw.is_finite() {
                raw
            } else {
                0.0
            }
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
    airplane_release_sounds(airplane, backend);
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

    struct FullMockBackend {
        base: MockAirplaneBackend,
        frame_dir: AirplaneVec3,
        frame_rot: SQuat,
        local_axes: [AirplaneVec3; 3],
        next_sphere_hit: Option<AirplaneSphereHit>,
        last_ignored_colls: Option<AirplaneCollIgnoreList>,
        collisions: Vec<AirplaneActorCollision>,
        next_particle_id: i32,
        next_sound_id: AirplaneSoundId,
        fail_create_at: Option<usize>,
        fail_construct_sound_ids: Vec<i32>,
        create_calls: usize,
        sound_velocities: Vec<(AirplaneSoundId, AirplaneVec3)>,
        vrtule_dir_calls: Vec<(AirplaneFrameId, AirplaneVec3, f32)>,
        created_particles: Vec<(
            i32,
            AirplaneVec3,
            AirplaneVec3,
            u32,
            Option<AirplaneFrameId>,
        )>,
    }

    impl Default for FullMockBackend {
        fn default() -> Self {
            Self {
                base: MockAirplaneBackend::default(),
                frame_dir: [0.0, 0.0, 1.0],
                frame_rot: SQuat {
                    wxyz: [1.0, 0.0, 0.0, 0.0],
                },
                local_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                next_sphere_hit: None,
                last_ignored_colls: None,
                collisions: Vec::new(),
                next_particle_id: 500,
                next_sound_id: 200,
                fail_create_at: None,
                fail_construct_sound_ids: Vec::new(),
                create_calls: 0,
                sound_velocities: Vec::new(),
                vrtule_dir_calls: Vec::new(),
                created_particles: Vec::new(),
            }
        }
    }

    impl AirplaneBackend for FullMockBackend {
        fn set_act_state(&mut self, act_state: i32) {
            self.base.set_act_state(act_state);
        }
        fn find_web_node_id(&self, node_id: u32) -> Option<usize> {
            self.base.find_web_node_id(node_id)
        }
        fn web_node_pos(&self, index: usize) -> [f32; 3] {
            self.base.web_node_pos(index)
        }
        fn web_node_conns(&self, index: usize) -> &[AirplaneWebConnection] {
            self.base.web_node_conns(index)
        }
        fn set_frame_on(&mut self, on: bool) {
            self.base.set_frame_on(on);
        }
        fn sound_set_volume(&mut self, sound: AirplaneSoundId, volume: f32) {
            self.base.sound_set_volume(sound, volume);
        }
        fn sound_set_on(&mut self, sound: AirplaneSoundId, on: bool, reset: bool) {
            self.base.sound_set_on(sound, on, reset);
        }
        fn release_sound(&mut self, sound: AirplaneSoundId) {
            self.base.release_sound(sound);
        }
        fn dyn_erase_and_delete(&mut self, coll: AirplaneCollId) {
            self.base.dyn_erase_and_delete(coll);
        }
        fn destroy_particle(&mut self, particle_id: i32) {
            self.base.destroy_particle(particle_id);
        }
        fn set_refulling_indicator_value(&mut self, value: f32) {
            self.base.set_refulling_indicator_value(value);
        }
        fn set_indicator_flag(&mut self, flag: u32, on: bool) {
            self.base.set_indicator_flag(flag, on);
        }
    }

    impl AirplaneLifecycleBackend for FullMockBackend {
        fn cutscene_remove_actor(&mut self, flag: bool) {
            self.base.events.push(format!("cutscene_rm:{flag}"));
        }
        fn release_frame(&mut self, frame: AirplaneFrameId) {
            self.base.events.push(format!("release_frame:{frame}"));
        }
        fn del_actor_from_global(&mut self) {
            self.base.events.push("del_global".to_string());
        }
    }

    impl AirplaneFrameDir for FullMockBackend {
        fn frame_get_dir(&self) -> AirplaneVec3 {
            self.frame_dir
        }
    }

    impl AirplaneFlightBackend for FullMockBackend {
        fn frame_set_dir(&mut self, dir: AirplaneVec3, roll: f32) {
            self.frame_dir = vec3_normalize(dir);
            // Update synthetic yaw-only quaternion around Y from +Z toward `dir`
            // so NextNode sees a realistic rotated frame_get_rot().
            let angle = vec3_angle_to([0.0, 0.0, 1.0], self.frame_dir);
            let sign = if self.frame_dir[0] < 0.0 { -1.0 } else { 1.0 };
            self.frame_rot = quat_make_axis_angle([0.0, 1.0, 0.0], sign * angle);
            let m = self.frame_rot.rotation_matrix();
            self.local_axes = [
                m.transform_point([1.0, 0.0, 0.0]),
                m.transform_point([0.0, 1.0, 0.0]),
                m.transform_point([0.0, 0.0, 1.0]),
            ];
            self.base.events.push(format!(
                "set_dir:{:.2},{:.2},{:.2}:{roll}",
                dir[0], dir[1], dir[2]
            ));
        }
        fn frame_get_rot(&self) -> SQuat {
            self.frame_rot
        }
        fn frame_get_local_axis(&self, row: usize) -> AirplaneVec3 {
            self.local_axes[row.min(2)]
        }
        fn dyn_set_next_coll_owner_mult(&mut self, ignored: AirplaneCollIgnoreList) {
            self.last_ignored_colls = Some(ignored);
            self.base.events.push("coll_ignore_set".to_string());
        }
        fn dyn_clear_next_coll_owner(&mut self) {
            self.base.events.push("coll_ignore_clear".to_string());
        }
        fn test_sphere_b(
            &mut self,
            from: AirplaneVec3,
            step: AirplaneVec3,
            radius: f32,
            flags_a: u32,
            flags_b: u32,
        ) -> Option<AirplaneSphereHit> {
            self.base.events.push(format!(
                "test_sphere:{:.2},{:.2},{:.2}|r={radius}|fa={flags_a}|fb={flags_b:#x}|step={:.2},{:.2},{:.2}",
                from[0], from[1], from[2], step[0], step[1], step[2]
            ));
            self.next_sphere_hit
        }
        fn notify_actor_collision(&mut self, collision: AirplaneActorCollision) {
            self.collisions.push(collision);
            self.base
                .events
                .push(format!("actor_coll:{}", collision.target_actor_id));
        }
    }

    impl AirplaneVrtuleBackend for FullMockBackend {
        fn child_frame_set_on(&mut self, frame: AirplaneFrameId, on: bool) {
            self.base.events.push(format!("child_on:{frame}:{on}"));
        }
        fn child_frame_set_dir(&mut self, frame: AirplaneFrameId, axis: AirplaneVec3, angle: f32) {
            self.vrtule_dir_calls.push((frame, axis, angle));
            self.base.events.push(format!("child_dir:{frame}"));
        }
        fn child_frame_update(&mut self, frame: AirplaneFrameId) {
            self.base.events.push(format!("child_upd:{frame}"));
        }
    }

    impl AirplaneParticleBackend for FullMockBackend {
        fn create_particle(
            &mut self,
            effect_id: i32,
            pos: AirplaneVec3,
            dir: AirplaneVec3,
            flags: u32,
            frame: Option<AirplaneFrameId>,
        ) -> i32 {
            let id = self.next_particle_id;
            self.next_particle_id += 1;
            self.created_particles
                .push((effect_id, pos, dir, flags, frame));
            self.base
                .events
                .push(format!("create_particle:{effect_id}:{id}"));
            id
        }
    }

    impl AirplaneSoundBackend for FullMockBackend {
        fn create_sound_frame(&mut self) -> Option<AirplaneSoundId> {
            let idx = self.create_calls;
            self.create_calls += 1;
            if self.fail_create_at == Some(idx) {
                self.base.events.push("create_snd:none".to_string());
                return None;
            }
            let id = self.next_sound_id;
            self.next_sound_id += 1;
            self.base.events.push(format!("create_snd:{id}"));
            Some(id)
        }
        fn construct_sound(&mut self, sound: AirplaneSoundId, sound_id: i32) -> bool {
            let ok = !self.fail_construct_sound_ids.contains(&sound_id);
            self.base
                .events
                .push(format!("construct_snd:{sound}:{sound_id:#x}:{ok}"));
            ok
        }
        fn sound_release_only(&mut self, sound: AirplaneSoundId) {
            self.base.events.push(format!("release_only:{sound}"));
        }
        fn sound_set_loop(&mut self, sound: AirplaneSoundId, looping: bool) {
            self.base.events.push(format!("snd_loop:{sound}:{looping}"));
        }
        fn sound_link_to(
            &mut self,
            sound: AirplaneSoundId,
            frame: Option<AirplaneFrameId>,
            flags: u32,
        ) {
            self.base
                .events
                .push(format!("snd_link:{sound}:{frame:?}:{flags}"));
        }
        fn primary_sector_add_sound(&mut self, sound: AirplaneSoundId) {
            self.base.events.push(format!("sector_add_snd:{sound}"));
        }
        fn sound_set_velocity(&mut self, sound: AirplaneSoundId, velocity: AirplaneVec3) {
            self.sound_velocities.push((sound, velocity));
            self.base.events.push(format!("snd_vel:{sound}"));
        }
    }

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    fn approx_vec3(a: AirplaneVec3, b: AirplaneVec3, eps: f32) -> bool {
        approx_eq(a[0], b[0], eps) && approx_eq(a[1], b[1], eps) && approx_eq(a[2], b[2], eps)
    }

    #[test]
    fn rva_9390_construct_initializes_all_native_defaults() {
        // C_airplane::C_airplane GAME RVA 0x9390 (VA 0x409390).
        assert_eq!(AIRPLANE_CTOR_ENTRY, 0x409390);
        let plane = airplane_construct();
        assert_eq!(plane, AirplaneState::new());
        assert_eq!(plane.actor_type, AIRPLANE_ACTOR_TYPE);
        assert_eq!(plane.acceleration, 5.0);
        assert_eq!(plane.max_speed, 25.0);
        assert_eq!(plane.start_speed, 0.0);
        assert_eq!(plane.node, None);
        assert_eq!(plane.turn_factor, 1.0);
        assert_eq!(plane.prev_node, None);
        assert_eq!(plane.start_node_id, 666);
        assert_eq!(plane.turn_progress, 0.0);
        assert_eq!(plane.propeller_angle, 0.0);
        assert_eq!(
            plane.sound_ids,
            [
                AIRPLANE_SNDID_IDLE,
                AIRPLANE_SNDID_TAKEOFF,
                AIRPLANE_SNDID_FLIGHT
            ]
        );
        assert_eq!(plane.sounds, [None; AIRPLANE_SOUNDS]);
        assert_eq!(plane.max_energy, 400.0);
        assert_eq!(plane.engines, AirplaneEngines::new(400.0, 400.0));
        assert_eq!(plane.pitch_min, 0.8);
        assert_eq!(plane.pitch_max, 1.5);
        assert_eq!(plane.propeller_turn_start, 0.01);
        assert_eq!(plane.propeller_turn_max, 0.1);
        assert_eq!(plane.propeller_turn_accel, 0.015);
        assert_eq!(plane.particle_damaged, AIRPLANE_PARTICLE_DAMAGED);
        assert_eq!(plane.particle_destroyed, AIRPLANE_PARTICLE_DESTROYED);
        assert_eq!(plane.smoke_particle_left, -1);
        assert_eq!(plane.smoke_particle_right, -1);
        assert_eq!(plane.propeller_speed, 5.0);
        assert_eq!(plane.taxi_speed, 9.0);
        assert_eq!(plane.sound_old, -1);
        assert_eq!(plane.sound_new, -1);
        assert!(!plane.show_on_vrt);
        assert!(!plane.show_vrt);
        assert_eq!(plane.sound_old_volume, 0.0);
        assert_eq!(plane.sound_new_volume, 0.0);
        assert!(!plane.show_damage);
    }

    #[test]
    fn rva_9520_destroy_and_rva_9500_scalar_deleting_destructor() {
        // C_airplane::~C_airplane (0x409520) and scalar deleting destructor (0x409500).
        assert_eq!(AIRPLANE_DTOR_ENTRY, 0x409520);
        assert_eq!(AIRPLANE_SCALAR_DELETING_DTOR_ENTRY, 0x409500);

        let mut backend = FullMockBackend::default();
        let mut plane = airplane_construct();
        plane.vrt = vec![10, 11];
        plane.on_vrt = vec![20, 21];
        plane.frame = Some(77);
        plane.own_frame = true;

        airplane_destroy(&mut plane, &mut backend);
        assert!(plane.vrt.is_empty());
        assert!(plane.on_vrt.is_empty());
        assert_eq!(plane.frame, None);
        assert!(!plane.own_frame);
        assert_eq!(
            backend.base.events,
            vec!["cutscene_rm:false", "release_frame:77", "del_global"]
        );

        // Non-owned frame must NOT call release_frame; flag bit 0 controls return.
        backend.base.events.clear();
        plane.frame = Some(88);
        plane.own_frame = false;
        assert!(!airplane_scalar_deleting_destructor(
            &mut plane,
            0,
            &mut backend
        ));
        assert_eq!(plane.frame, None);
        assert_eq!(backend.base.events, vec!["cutscene_rm:false", "del_global"]);

        backend.base.events.clear();
        plane.frame = Some(99);
        plane.own_frame = true;
        assert!(airplane_scalar_deleting_destructor(
            &mut plane,
            1,
            &mut backend
        ));
        assert_eq!(
            backend.base.events,
            vec!["cutscene_rm:false", "release_frame:99", "del_global"]
        );
    }

    #[test]
    fn rva_a8e0_next_node_handles_end_of_path_standing_and_flying_turns() {
        // C_airplane::NextNode GAME RVA 0xa8e0 (VA 0x40a8e0).
        assert_eq!(AIRPLANE_NEXT_NODE_ENTRY, 0x40a8e0);
        let mut backend = FullMockBackend::default();
        backend.base.nodes = vec![
            // Node 0 -> Node 1 (skipping oneway connection to 2; lowest non-oneway is 1)
            TestNode {
                id: 0,
                pos: [0.0, 5.0, 0.0],
                conns: vec![
                    AirplaneWebConnection {
                        target_node_index: 1,
                        flags: 0,
                    },
                    AirplaneWebConnection {
                        target_node_index: 2,
                        flags: AIRPLANE_WEBF_ONEWAY,
                    },
                    AirplaneWebConnection {
                        target_node_index: 2,
                        flags: 0,
                    },
                ],
            },
            // Node 1 -> Node 2 (90 degree turn in XZ; Y differs and must be zeroed)
            TestNode {
                id: 1,
                pos: [0.0, 50.0, 100.0],
                conns: vec![AirplaneWebConnection {
                    target_node_index: 2,
                    flags: 0,
                }],
            },
            // Node 2: dead-end (only oneway)
            TestNode {
                id: 2,
                pos: [100.0, 80.0, 100.0],
                conns: vec![AirplaneWebConnection {
                    target_node_index: 0,
                    flags: AIRPLANE_WEBF_ONEWAY,
                }],
            },
        ];

        // FLYING: computes rot_pitch (-0.24 around local X) and banked rot_to.
        let mut plane = airplane_construct();
        plane.state = AIRPLANE_STATE_FLYING;
        plane.node = Some(0);
        plane.turn_progress = 0.9;
        plane.rot = SQuat {
            wxyz: [0.9, 0.1, 0.2, 0.3],
        };
        airplane_next_node(&mut plane, &mut backend);
        assert_eq!(plane.turn_progress, 0.0);
        assert_eq!(plane.prev_node, Some(0));
        assert_eq!(plane.node, Some(1));
        assert_eq!(plane.rot_from, plane.rot);
        assert!(plane.rot_to.wxyz.iter().all(|c| c.is_finite()));
        assert_ne!(
            plane.rot_pitch,
            SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0]
            }
        );
        // Original frame direction restored after temporary SetDir(to_after).
        assert!(approx_vec3(backend.frame_dir, [0.0, 0.0, 1.0], 1e-5));

        // STANDING: does NOT apply rot_pitch * turn composition to rot_to.
        let mut standing = airplane_construct();
        standing.state = AIRPLANE_STATE_STANDING;
        standing.node = Some(0);
        let initial_pitch = standing.rot_pitch;
        airplane_next_node(&mut standing, &mut backend);
        assert_eq!(standing.rot_pitch, initial_pitch);
        // rot_to is purely yawed toward +X (from [0,0,100] to [100,0,100]).
        let expected_yaw = quat_make_axis_angle([0.0, 1.0, 0.0], AIRPLANE_PI * 0.5);
        for i in 0..4 {
            assert!(approx_eq(
                standing.rot_to.wxyz[i],
                expected_yaw.wxyz[i],
                1e-5
            ));
        }

        // End of path (only oneway conn): deactivates actor and hides frame.
        backend.base.events.clear();
        plane.node = Some(2);
        airplane_next_node(&mut plane, &mut backend);
        assert_eq!(plane.state, AIRPLANE_STATE_NONE);
        assert_eq!(plane.act_state, AIRPLANE_ACTSTATE_NONE);
        assert_eq!(backend.base.events, vec!["act_state:2", "frame_on:false"]);

        // Guarded None node: cleanly deactivates without panic.
        backend.base.events.clear();
        plane.node = None;
        plane.state = AIRPLANE_STATE_FLYING;
        airplane_next_node(&mut plane, &mut backend);
        assert_eq!(plane.state, AIRPLANE_STATE_NONE);
        assert_eq!(backend.base.events, vec!["act_state:2", "frame_on:false"]);
    }

    #[test]
    fn rva_ae30_ai_fly_advances_along_web_and_pushes_hit_actors() {
        // C_airplane::AI_fly GAME RVA 0xae30 (VA 0x40ae30).
        assert_eq!(AIRPLANE_AI_FLY_ENTRY, 0x40ae30);
        let mut backend = FullMockBackend::default();
        backend.base.nodes = vec![
            TestNode {
                id: 0,
                pos: [0.0, 0.0, 0.0],
                conns: vec![AirplaneWebConnection {
                    target_node_index: 1,
                    flags: 0,
                }],
            },
            TestNode {
                id: 1,
                pos: [0.0, 0.0, 100.0],
                conns: vec![AirplaneWebConnection {
                    target_node_index: 2,
                    flags: 0,
                }],
            },
            TestNode {
                id: 2,
                pos: [0.0, 0.0, 200.0],
                conns: vec![],
            },
        ];

        let mut plane = airplane_construct();
        plane.frame = Some(42);
        plane.pos = [0.0, 0.0, 0.0];
        plane.prev_node = Some(0);
        plane.node = Some(1);
        plane.speed = 20.0;
        plane.turn_progress = 0.0;
        plane.coll_engine_left = Some(1);
        plane.coll_engine_right = Some(2);
        plane.coll_parts = [Some(3), Some(4), None, Some(6)];

        // Human standing on right (+X) side of +Z flight path: pushed to +X.
        backend.next_sphere_hit = Some(AirplaneSphereHit {
            flags: AIRPLANE_DYNCOLL_DYNAMIC,
            hit_pos: [1.0, 0.3, 6.0],
            hit_normal: [0.0, 0.0, -1.0],
            owner: Some(AirplaneHitOwner {
                actor_id: 55,
                actor_type: AIRPLANE_ACTOR_HUMAN,
                world_pos: [2.0, 0.0, 6.0],
            }),
        });

        airplane_ai_fly(&mut plane, 500, &mut backend);
        // 20 m/s * 0.5 s = 10 m along +Z => turn_progress = 10/100 = 0.1.
        assert!(approx_eq(plane.turn_progress, 0.1, 1e-5));
        assert!(approx_vec3(plane.dir, [0.0, 0.0, 1.0], 1e-5));
        assert!(approx_vec3(plane.pos, [0.0, 0.0, 10.0], 1e-5));
        assert_eq!(
            backend.last_ignored_colls,
            Some([Some(1), Some(2), Some(3), Some(4), None, Some(6)])
        );
        assert_eq!(backend.collisions.len(), 1);
        let coll = backend.collisions[0];
        assert_eq!(coll.target_actor_id, 55);
        assert_eq!(coll.force, 4000.0);
        assert_eq!(coll.frame, Some(42));
        assert!(approx_vec3(coll.from, [0.0, 0.3, 4.4], 1e-5));
        // For step=(0,0,10): n=(-10,0) normalized=(-1,0); side=(2-0)*(-1)=-2 < 0 -> push=(step.z,0,-step.x)=(+5,0,0).
        assert!(approx_vec3(coll.push, [5.0, 0.0, 0.0], 1e-5));

        // Human on left (-X) side -> pushed to -X.
        backend.collisions.clear();
        backend.next_sphere_hit = Some(AirplaneSphereHit {
            flags: AIRPLANE_DYNCOLL_DYNAMIC,
            hit_pos: [-1.0, 0.3, 16.0],
            hit_normal: [0.0, 0.0, -1.0],
            owner: Some(AirplaneHitOwner {
                actor_id: 56,
                actor_type: AIRPLANE_ACTOR_PLAYER,
                world_pos: [-2.0, 0.0, 16.0],
            }),
        });
        airplane_ai_fly(&mut plane, 500, &mut backend);
        assert_eq!(backend.collisions.len(), 1);
        assert!(approx_vec3(
            backend.collisions[0].push,
            [-5.0, 0.0, 0.0],
            1e-5
        ));

        // Static hit (DYNCOLL_DYNAMIC unset) or non-living actor type must NOT notify.
        backend.collisions.clear();
        backend.next_sphere_hit = Some(AirplaneSphereHit {
            flags: 0,
            hit_pos: [0.0, 0.0, 25.0],
            hit_normal: [0.0, 1.0, 0.0],
            owner: Some(AirplaneHitOwner {
                actor_id: 57,
                actor_type: AIRPLANE_ACTOR_ENTITY,
                world_pos: [0.0, 0.0, 25.0],
            }),
        });
        airplane_ai_fly(&mut plane, 100, &mut backend);
        assert!(backend.collisions.is_empty());

        // Degenerate zero-length segment + NaN speed never produces NaN.
        backend.base.nodes[1].pos = backend.base.nodes[0].pos;
        plane.speed = f32::NAN;
        airplane_ai_fly(&mut plane, 100, &mut backend);
        assert!(plane.pos.iter().all(|c| c.is_finite()));
        assert!(plane.turn_progress.is_finite());
    }

    #[test]
    fn rva_c810_init_vrtule_and_rva_ba70_vrtule_blade_rotation_and_switch() {
        // C_airplane::InitVrtule (0x40c810) and C_airplane::Vrtule (0x40ba70).
        assert_eq!(AIRPLANE_INIT_VRTULE_ENTRY, 0x40c810);
        assert_eq!(AIRPLANE_VRTULE_ENTRY, 0x40ba70);

        let mut backend = FullMockBackend::default();
        let mut plane = airplane_construct();
        plane.vrt = vec![10, 11];
        plane.on_vrt = vec![20, 21];
        plane.propeller_axis = [0.0, 0.0, 1.0];
        plane.show_vrt = true;
        plane.show_on_vrt = false;
        plane.propeller_turn = 0.01;
        plane.propeller_angle = 2.0 * AIRPLANE_PI - 0.005;

        // InitVrtule visits vrt then on_vrt in reverse order.
        airplane_init_vrtule(&plane, &mut backend);
        assert_eq!(
            backend.base.events,
            vec![
                "child_on:11:true",
                "child_on:10:true",
                "child_on:21:false",
                "child_on:20:false",
            ]
        );

        // Vrtule below propeller_speed rotates standing blades, wraps > 2*PI,
        // and preserves the native second `<` check jumping propeller_turn to max.
        backend.base.events.clear();
        backend.vrtule_dir_calls.clear();
        plane.speed = 3.0;
        airplane_vrtule(&mut plane, 100, &mut backend);
        assert!(plane.show_vrt);
        assert!(!plane.show_on_vrt);
        assert_eq!(backend.vrtule_dir_calls.len(), 2);
        assert!(approx_eq(backend.vrtule_dir_calls[0].2, 0.005, 1e-5));
        assert!(approx_eq(backend.vrtule_dir_calls[1].2, 0.015, 1e-5));
        assert!(approx_eq(
            plane.propeller_turn,
            plane.propeller_turn_max,
            1e-6
        ));

        // Exceeding propeller_speed switches to on_vrt, resets angle, calls InitVrtule,
        // and advances on_vrt by +0.02 per frame in the same tick.
        backend.base.events.clear();
        backend.vrtule_dir_calls.clear();
        plane.speed = 6.0;
        airplane_vrtule(&mut plane, 100, &mut backend);
        assert!(!plane.show_vrt);
        assert!(plane.show_on_vrt);
        assert_eq!(backend.vrtule_dir_calls.len(), 2);
        assert_eq!(backend.vrtule_dir_calls[0].0, 20);
        assert!(approx_eq(backend.vrtule_dir_calls[0].2, 0.02, 1e-6));
        assert_eq!(backend.vrtule_dir_calls[1].0, 21);
        assert!(approx_eq(backend.vrtule_dir_calls[1].2, 0.04, 1e-6));
        assert_eq!(
            &backend.base.events[..4],
            &[
                "child_on:11:false",
                "child_on:10:false",
                "child_on:21:true",
                "child_on:20:true",
            ]
        );
    }

    #[test]
    fn rva_cb00_update_particles_transitions_healthy_damaged_and_destroyed() {
        // C_airplane::UpdateParticles GAME RVA 0xcb00 (VA 0x40cb00).
        assert_eq!(AIRPLANE_UPDATE_PARTICLES_ENTRY, 0x40cb00);
        let mut backend = FullMockBackend::default();
        let mut plane = airplane_construct();
        plane.frame = Some(7);

        // Above half energy: no particles created.
        plane.engines = AirplaneEngines::new(200.0, 350.0);
        airplane_update_particles(&mut plane, &mut backend);
        assert!(backend.created_particles.is_empty());
        assert_eq!(plane.smoke_state_left, AIRPLANE_SMOKE_NONE);
        assert_eq!(plane.smoke_state_right, AIRPLANE_SMOKE_NONE);

        // Left below half -> damaged; right == 0 -> destroyed.
        plane.engines = AirplaneEngines::new(150.0, 0.0);
        airplane_update_particles(&mut plane, &mut backend);
        assert_eq!(plane.smoke_state_left, AIRPLANE_SMOKE_DAMAGED);
        assert_eq!(plane.smoke_particle_left, 500);
        assert_eq!(plane.smoke_state_right, AIRPLANE_SMOKE_DESTROYED);
        assert_eq!(plane.smoke_particle_right, 501);
        assert_eq!(
            backend.created_particles[0],
            (
                AIRPLANE_PARTICLE_DAMAGED,
                [-2.9, 0.0, 4.0],
                [0.0, 0.0, 1.0],
                0,
                Some(7)
            )
        );
        assert_eq!(
            backend.created_particles[1],
            (
                AIRPLANE_PARTICLE_DESTROYED,
                [2.9, 0.0, 4.0],
                [0.0, 0.0, 1.0],
                0,
                Some(7)
            )
        );

        // Repeating at same state is a no-op.
        backend.base.events.clear();
        airplane_update_particles(&mut plane, &mut backend);
        assert!(backend.base.events.is_empty());

        // Left reaches 0.0 -> destroys previous damaged particle (500) and spawns destroyed (502).
        plane.engines.energy_1 = 0.0;
        airplane_update_particles(&mut plane, &mut backend);
        assert_eq!(plane.smoke_state_left, AIRPLANE_SMOKE_DESTROYED);
        assert_eq!(plane.smoke_particle_left, 502);
        assert_eq!(
            backend.base.events,
            vec!["destroy_particle:500", "create_particle:6:502"]
        );
    }

    #[test]
    fn rva_cd40_get_engines_pos_identity_and_rotated() {
        // C_airplane::GetEnginesPos GAME RVA 0xcd40 (VA 0x40cd40).
        assert_eq!(AIRPLANE_GET_ENGINES_POS_ENTRY, 0x40cd40);
        let mut plane = airplane_construct();
        plane.pos = [10.0, 20.0, 30.0];

        let identity = SQuat {
            wxyz: [1.0, 0.0, 0.0, 0.0],
        };
        let pos = airplane_get_engines_pos(&plane, identity);
        assert!(approx_vec3(pos.engine_left, [7.1, 20.0, 34.0], 1e-5));
        assert!(approx_vec3(pos.engine_right, [12.9, 20.0, 34.0], 1e-5));
        assert!(approx_vec3(pos.nose, [10.0, 20.7, 37.5], 1e-5));

        // 90-deg rotation around Y: side -> +Z, up -> +Y, dir -> -X.
        let half = AIRPLANE_PI * 0.25;
        let yaw90 = SQuat {
            wxyz: [half.cos(), 0.0, half.sin(), 0.0],
        };
        let rot_pos = airplane_get_engines_pos(&plane, yaw90);
        assert!(approx_vec3(rot_pos.engine_left, [6.0, 20.0, 27.1], 1e-4));
        assert!(approx_vec3(rot_pos.engine_right, [6.0, 20.0, 32.9], 1e-4));
        assert!(approx_vec3(rot_pos.nose, [2.5, 20.7, 30.0], 1e-4));

        // Non-finite quaternion falls back safely to identity without NaN.
        let bad_quat = SQuat {
            wxyz: [f32::NAN, 0.0, 0.0, 0.0],
        };
        let safe_pos = airplane_get_engines_pos(&plane, bad_quat);
        assert!(approx_vec3(safe_pos.engine_left, [7.1, 20.0, 34.0], 1e-5));
    }

    #[test]
    fn rva_d5c0_init_sounds_and_rva_d680_release_sounds() {
        // C_airplane::InitSounds (0x40d5c0) and C_airplane::ReleaseSounds (0x40d680).
        assert_eq!(AIRPLANE_INIT_SOUNDS_ENTRY, 0x40d5c0);
        assert_eq!(AIRPLANE_RELEASE_SOUNDS_ENTRY, 0x40d680);

        let mut backend = FullMockBackend {
            fail_create_at: Some(1),
            fail_construct_sound_ids: vec![AIRPLANE_SNDID_FLIGHT],
            ..Default::default()
        };

        let mut plane = airplane_construct();
        plane.frame = Some(15);
        plane.sound_old = 2;
        plane.sound_new = 1;
        plane.sound_old_volume = 0.5;
        plane.sound_new_volume = 0.8;

        airplane_init_sounds(&mut plane, &mut backend);
        assert_eq!(plane.sound_old, -1);
        assert_eq!(plane.sound_new, -1);
        assert_eq!(plane.sound_old_volume, 0.0);
        assert_eq!(plane.sound_new_volume, 0.0);
        // Slot 0 succeeded (id 200), slot 1 failed CreateFrame, slot 2 failed ConstructSound.
        assert_eq!(plane.sounds, [Some(200), None, None]);
        assert_eq!(
            backend.base.events,
            vec![
                "create_snd:200",
                "construct_snd:200:0x82:true",
                "snd_on:200:false:false",
                "snd_loop:200:true",
                "snd_link:200:Some(15):0",
                "sector_add_snd:200",
                "create_snd:none",
                "create_snd:201",
                "construct_snd:201:0x84:false",
                "release_only:201",
            ]
        );

        // ReleaseSounds tears down remaining live slots.
        backend.base.events.clear();
        plane.sounds[2] = Some(202);
        airplane_release_sounds(&mut plane, &mut backend);
        assert_eq!(plane.sounds, [None; AIRPLANE_SOUNDS]);
        assert_eq!(
            backend.base.events,
            vec!["release_snd:200", "release_snd:202"]
        );
    }

    #[test]
    fn rva_d980_play_sound_and_rva_d9f0_tick_sounds_crossfade_and_doppler() {
        // C_airplane::PlaySound (0x40d980) and C_airplane::TickSounds (0x40d9f0).
        assert_eq!(AIRPLANE_PLAY_SOUND_ENTRY, 0x40d980);
        assert_eq!(AIRPLANE_TICK_SOUNDS_ENTRY, 0x40d9f0);

        let mut backend = FullMockBackend {
            frame_dir: [0.0, 0.0, 1.0],
            ..Default::default()
        };
        let mut plane = airplane_construct();
        plane.sounds = [Some(10), Some(11), Some(12)];
        plane.speed = 20.0;

        // Out-of-range sound is ignored.
        airplane_play_sound(&mut plane, AIRPLANE_SOUNDS, &mut backend);
        assert_eq!(plane.sound_new, -1);
        assert!(backend.base.events.is_empty());

        // Start IDLE, then fade halfway (3000 ms => +0.5 volume).
        airplane_play_sound(&mut plane, AIRPLANE_SOUND_IDLE, &mut backend);
        assert_eq!(plane.sound_old, -1);
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_IDLE as i32);
        assert_eq!(plane.sound_new_volume, 0.0);
        assert_eq!(
            backend.base.events,
            vec!["snd_vol:10:0", "snd_on:10:true:true"]
        );

        // Calling PlaySound with same sound_new is a no-op.
        backend.base.events.clear();
        airplane_play_sound(&mut plane, AIRPLANE_SOUND_IDLE, &mut backend);
        assert!(backend.base.events.is_empty());

        airplane_tick_sounds(&mut plane, 3000, &mut backend);
        assert!(approx_eq(plane.sound_new_volume, 0.5, 1e-6));
        assert_eq!(backend.sound_velocities, vec![(10, [0.0, 0.0, 20.0])]);

        // Crossfade to TAKEOFF: old=IDLE (vol 0.5), new=TAKEOFF (vol 0.0).
        backend.base.events.clear();
        backend.sound_velocities.clear();
        airplane_play_sound(&mut plane, AIRPLANE_SOUND_TAKEOFF, &mut backend);
        assert_eq!(plane.sound_old, AIRPLANE_SOUND_IDLE as i32);
        assert!(approx_eq(plane.sound_old_volume, 0.5, 1e-6));
        assert_eq!(plane.sound_new, AIRPLANE_SOUND_TAKEOFF as i32);
        assert_eq!(plane.sound_new_volume, 0.0);

        // Tick 1500 ms (delta = 0.25): old drops to 0.25, new rises to 0.25, both get Doppler.
        backend.base.events.clear();
        backend.sound_velocities.clear();
        airplane_tick_sounds(&mut plane, 1500, &mut backend);
        assert!(approx_eq(plane.sound_old_volume, 0.25, 1e-6));
        assert!(approx_eq(plane.sound_new_volume, 0.25, 1e-6));
        assert_eq!(
            backend.sound_velocities,
            vec![(10, [0.0, 0.0, 20.0]), (11, [0.0, 0.0, 20.0])]
        );

        // Tick 6000 ms (delta = 1.0): old finishes & stops (sound_old = -1, no velocity),
        // new clamps at 1.0 and receives Doppler velocity.
        backend.base.events.clear();
        backend.sound_velocities.clear();
        airplane_tick_sounds(&mut plane, 6000, &mut backend);
        assert_eq!(plane.sound_old, -1);
        assert_eq!(plane.sound_old_volume, 0.0);
        assert_eq!(plane.sound_new_volume, 1.0);
        assert_eq!(
            backend.base.events,
            vec!["snd_on:10:false:false", "snd_vol:11:1", "snd_vel:11"]
        );
        assert_eq!(backend.sound_velocities, vec![(11, [0.0, 0.0, 20.0])]);

        // Once sound_new_volume == 1.0, subsequent ticks skip SetVolume and only update Doppler.
        backend.base.events.clear();
        airplane_tick_sounds(&mut plane, 1000, &mut backend);
        assert_eq!(backend.base.events, vec!["snd_vel:11"]);

        // Out-of-bounds indices and NaN speed/volumes stay safe without panicking.
        plane.sound_old = 99;
        plane.sound_old_volume = f32::NAN;
        plane.sound_new = 42;
        plane.sound_new_volume = f32::NAN;
        plane.speed = f32::INFINITY;
        backend.base.events.clear();
        airplane_tick_sounds(&mut plane, 500, &mut backend);
        assert_eq!(plane.sound_old, -1);
        assert!(plane.sound_new_volume.is_finite());
        assert!(backend.base.events.is_empty());
    }

    #[test]
    fn edge_cases_ai_fly_no_prev_and_next_node_no_after() {
        let mut backend = FullMockBackend::default();
        backend.base.nodes = vec![
            TestNode {
                id: 0,
                pos: [0.0, 0.0, 0.0],
                conns: vec![AirplaneWebConnection {
                    target_node_index: 1,
                    flags: 0,
                }],
            },
            TestNode {
                id: 1,
                pos: [0.0, 0.0, 50.0],
                conns: vec![],
            },
        ];

        // AI_fly with prev_node == None steers straight toward node.
        let mut plane = airplane_construct();
        plane.node = Some(1);
        plane.prev_node = None;
        plane.speed = 10.0;
        airplane_ai_fly(&mut plane, 1000, &mut backend);
        assert!(approx_vec3(plane.dir, [0.0, 0.0, 1.0], 1e-5));
        assert!(approx_vec3(plane.pos, [0.0, 0.0, 10.0], 1e-5));

        // AI_fly with prev_node == Some(0), node == Some(1) (no next conn) steers to node_pos.
        plane.prev_node = Some(0);
        plane.turn_progress = 0.2;
        airplane_ai_fly(&mut plane, 1000, &mut backend);
        assert!(approx_eq(plane.turn_progress, 0.4, 1e-5));
        assert!(approx_vec3(plane.pos, [0.0, 0.0, 20.0], 1e-5));

        // NextNode when `after` is None leaves rot_to untouched and copies rot -> rot_from.
        let saved_rot_to = SQuat {
            wxyz: [0.5, 0.5, 0.5, 0.5],
        };
        plane.node = Some(0);
        plane.rot = SQuat {
            wxyz: [0.8, 0.0, 0.6, 0.0],
        };
        plane.rot_to = saved_rot_to;
        airplane_next_node(&mut plane, &mut backend);
        assert_eq!(plane.prev_node, Some(0));
        assert_eq!(plane.node, Some(1));
        assert_eq!(plane.rot_to, saved_rot_to);
        assert_eq!(plane.rot_from, plane.rot);

        // Vrtule guards NaN angle and skips acceleration once propeller_turn >= max.
        let mut vrt_plane = airplane_construct();
        vrt_plane.vrt = vec![1];
        vrt_plane.show_vrt = true;
        vrt_plane.propeller_angle = f32::NAN;
        vrt_plane.propeller_turn = 0.25;
        airplane_vrtule(&mut vrt_plane, 1000, &mut backend);
        assert!(approx_eq(vrt_plane.propeller_angle, 0.25, 1e-6));
        assert!(approx_eq(vrt_plane.propeller_turn, 0.25, 1e-6));
    }
}
