//! `C_pumper::GameInit` (`GAME 0x47caa0`, RVA `0x7caa0`) and `C_pumper::ground`
//! (`GAME 0x47f830`, RVA `0x7f830`) helpers, preflight admission, disposal,
//! and read-only session census.
//!
//! Verified against `Game.exe` SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (`llvm-objdump` `0x47caa0..0x47e6d8` and `0x47f830..0x47f8d4`; mafia-re
//! `c894500` `game/actors/C_pumper.cpp:134-372`, 92.13%).
//!
//! Call order of `C_pumper::GameInit` (`0x47caa0`):
//! 1. turn off `_pumpa_cigaro%i`, `_pumpa_cigaro_box%i`, `_pumpa_xcigaro%i`,
//!    `_pumpa_xcigaro_box%i` children of `frame` (`FindChildFrame`, `ENUMF_ALL`)
//!    and clear the 4 pointers;
//! 2. create 4 `FRAME_MODEL` frames, open `FMVcigareta2.I3D`, `FMVcigara.i3d`,
//!    `FMVcigareta2.I3D`, `FMVcigara.i3d` via `model_cache.Open`, link to
//!    `r_hand`, `r_hand`, `neck`, `l_hand` with exact `SetPos`, `SetRot`
//!    (`S_quat::Normalize` `0x60fc3c`), and `Update`, then `SetOn(false)` in
//!    order `[cigaro, xcigaro, cigaro_box, xcigaro_box]`;
//! 3. take `scene->FindFrame("_pumpa_hadice%i", ENUMF_ALL)` when `FRAME_MODEL`:
//!    if parented, store `hadice_parent`, `LinkTo(primary_sector,
//!    I3DLINK_UPDMATRIX)`, `SetFrameSector(hadice)`, then `DebustizeFrame`,
//!    `NoShadowFrame`, `GetAnimIndex(ANIM_PUMPAR_HADICE)` -> `anim_cache.Create`
//!    -> `SetAnimation(set, 0, 1.0, 0)` -> `Tick(0)` -> `Release()`,
//!    `hadice->SetOn(true)`;
//! 4. `C_actor::GameInit` (`0x405fa0`), `state = PUMPER_STATE_IDLE (1)`,
//!    `anims.Init(this)` (`0x40e660`), `anim = -1`,
//!    `next_anim = GetAnimIndex(ANIM_BREATH01A)`, `anim_once = true`,
//!    `anim_use_track = false`, `SetAnim(0.0f)` (`0x47f8e0`);
//! 5. primary sector `FindChildFrame("_pumpa%i")` and `"_pumpa_camera%i"`;
//! 6. `GetAnimIndex(ANIM_PUMPAR)` -> `anim_cache.Create` -> `"notify"` note
//!    keys `0x2a`/`0x2b` -> `Release()` -> `pump_time = (note_end - note_start)`
//!    clamped unsigned `< 1000 => 1000`;
//! 7. `last_node = &web->nodes[FindNodeID(home_node_id)]`; if `conns > 0`,
//!    `node = &web->nodes[conn(0)]`; if both non-null, `pos = last_node->pos`,
//!    `dir = normalize(node->pos - last_node->pos)` (`(x*x + y*y) + z*z`
//!    summation order at `0x47e1dc..0x47e2f5`);
//! 8. `frame->GetHRBoundVolume(bv)`, `inv_matrix = frame->GetMatrix().Invert()`,
//!    build `colls[0]` (`DYNCOLL_SPHERE`, `DYNCOLLF_DOG_PUMPER | DYNCOLLF_UPPER`)
//!    and `colls[1]` (`DYNCOLL_OBB`, `DYNCOLLF_DOG_PUMPER | DYNCOLLF_LOWER`),
//!    `gifCollision.DynInsert(colls[0])`, `gifCollision.DynInsert(colls[1])`;
//! 9. `ground_timer.Reset(rnd(100) + 100)`;
//! 10. `notify = frame->FindChildFrame("notify", ENUMF_ALL)`: if present,
//!     `SetCallback(0x4809c0, LS3D_CALLBACK_NOTE)`;
//! 11. `pumping = false`, `InitSounds()` (`0x480e20`),
//!     `wait_timer.Reset(rnd(2000) + 2000)`;
//! 12. `LoadTrack` (`0x40e020`) of `"turn1.tck"`, `"Nuda01.tck"`, `"Nuda02.tck"`;
//! 13. `pumpa_pumpa = scene->FindFrame("_pumpa_pumpa%i", ENUMF_ALL)`,
//!     `DebustizeFrame(frame)`, `NoShadowFrame(frame)`, `particles = [-1; 3]`,
//!     `ground()` (`0x47f830`).
#![forbid(unsafe_code)]

use super::game_init::live_frame_key;
use super::*;
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::frame_callback::LS3D_CALLBACK_NOTE;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, GameCollision,
    NoDynamicCollisionResolver,
};
use crate::mission_components::WebPathView;
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_precision;
use crate::pumper_actor::{PumperAnimationMachine, PUMPER_GROUND_SELECTOR};
use crate::scene_ownership::SceneKey;

/// Shared by the pumper ground query and live physical-object contacts.
/// Resolve the actor descriptor and each referenced matrix at query time.
pub(crate) struct ActorCollisionResolver<'a> {
    pub(crate) world: &'a ActorWorld,
    pub(crate) arena: &'a mut ModelArena,
}

impl crate::game_collision::DynamicCollisionResolver for ActorCollisionResolver<'_> {
    type Error = String;

    fn dynamic_object(
        &self,
        key: DynamicCollisionKey,
    ) -> Result<Option<&DynamicCollisionObject>, String> {
        Ok(self.world.resolve_dynamic_collision_object(key))
    }

    fn resolve_matrix(&mut self, matrix: DynamicCollisionMatrix) -> Result<[f32; 16], String> {
        self.world
            .resolve_dynamic_collision_matrix(self.arena, matrix)
    }
}

/// `ENUMF_ALL`, the mask each lookup of GameInit passes.
pub(crate) const PUMPER_ENUMF_ALL: u32 = 0xffff;

/// The child names GameInit formats with the attendant's `id`, in its
/// order (`push` of GAME 0x6344f4, 0x6344e0, 0x6344cc and 0x6344b4 at
/// 0x47caca-0x47cb8f).
pub(crate) fn scene_cigarette_names(id: i32) -> [Vec<u8>; 4] {
    [
        format!("_pumpa_cigaro{id}"),
        format!("_pumpa_cigaro_box{id}"),
        format!("_pumpa_xcigaro{id}"),
        format!("_pumpa_xcigaro_box{id}"),
    ]
    .map(String::into_bytes)
}

/// The bones the four cigarette models link to, then the frame whose
/// callback GameInit sets.
pub const PUMPER_BONES: [&[u8]; 4] = [b"r_hand", b"neck", b"l_hand", b"notify"];

/// The four models GameInit opens through `model_cache.Open`, in its order
/// (STRING GAME 0x6344a0 and 0x634490).
pub const PUMPER_CIGARETTE_MODELS: [&[u8]; 4] = [
    b"FMVcigareta2.I3D",
    b"FMVcigara.i3d",
    b"FMVcigareta2.I3D",
    b"FMVcigara.i3d",
];

/// Exact model, bone, position, and WXYZ quaternion bits for each of the four
/// cigarette models in `C_pumper::GameInit` (`Game.exe` `0x47cb90..0x47d968`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PumperCigaretteSpec {
    pub model: &'static [u8],
    pub bone: &'static [u8],
    pub pos_bits: [u32; 3],
    pub rot_wxyz_bits: [u32; 4],
}

pub(crate) const PUMPER_CIGARETTE_SPECS: [PumperCigaretteSpec; 4] = [
    // cigaro (+0x238): Game.exe 0x47ce68..0x47cf0a
    PumperCigaretteSpec {
        model: b"FMVcigareta2.I3D",
        bone: b"r_hand",
        pos_bits: [0x3e03_126f, 0xbcdd_2f1b, 0x3c8b_4396],
        rot_wxyz_bits: [0x3f3e_8555, 0xbf08_753e, 0x3e89_09d0, 0x3e99_e94b],
    },
    // cigaro_box (+0x23c): Game.exe 0x47d1d3..0x47d275
    PumperCigaretteSpec {
        model: b"FMVcigara.i3d",
        bone: b"r_hand",
        pos_bits: [0x3dc4_9ba6, 0xbd1f_be77, 0x3ca3_d70a],
        rot_wxyz_bits: [0x3f68_e5b4, 0x3ddf_3ade, 0xbd0f_2e06, 0x3ecc_50ce],
    },
    // xcigaro (+0x240): Game.exe 0x47d542..0x47d5e4
    PumperCigaretteSpec {
        model: b"FMVcigareta2.I3D",
        bone: b"neck",
        pos_bits: [0xbb79_14d4, 0x3c92_de5f, 0x3de5_84f5],
        rot_wxyz_bits: [0x3b37_820d, 0x3ed7_7d52, 0x3f68_36b9, 0xbbe9_35e4],
    },
    // xcigaro_box (+0x244): Game.exe 0x47d8b1..0x47d953
    PumperCigaretteSpec {
        model: b"FMVcigara.i3d",
        bone: b"l_hand",
        pos_bits: [0xbdbc_6816, 0xbd3d_b0d0, 0x3d04_7c81],
        rot_wxyz_bits: [0x3f57_65cb, 0x3e2b_a2be, 0x3d60_229a, 0xbf02_c6bd],
    },
];

/// The tracks GameInit loads, in its order (STRING GAME 0x634450,
/// 0x634444, 0x634438).
pub const PUMPER_TRACKS: [&[u8]; 3] = [b"turn1.tck", b"Nuda01.tck", b"Nuda02.tck"];

/// Exact `S_vector::Normalize` inlined in `C_pumper::GameInit` (`Game.exe`
/// `0x47e1dc..0x47e2f5`): sums `(x*x + y*y) + z*z`, keeps vectors with
/// `|sq - 1.0| < 1e-8_f64`, falls back for `sq < 1e-8_f32` checking `x`, then
/// `z`, else `y` (`-1.0` if `< 0.0`, else `+1.0`), otherwise multiplies each
/// lane by `1.0 / sqrt(sq)` in PC24 binary32 precision.
pub(crate) fn pumper_dir_normalize(mut dir: [f32; 3]) -> [f32; 3] {
    use native_precision::{add, div, mul, sqrt, sub};
    let [x, y, z] = dir;
    let sq = add(add(mul(x, x), mul(y, y)), mul(z, z));
    if f64::from(sub(sq, 1.0).abs()) < f64::from(1.0e-8_f32) {
        return dir;
    }
    if sq < 1.0e-8_f32 {
        let axis = if x != 0.0 {
            0
        } else if z != 0.0 {
            2
        } else {
            1
        };
        dir[axis] = if dir[axis] < 0.0 { -1.0 } else { 1.0 };
    } else {
        let inv = div(1.0, sqrt(sq));
        dir[0] = mul(dir[0], inv);
        dir[1] = mul(dir[1], inv);
        dir[2] = mul(dir[2], inv);
    }
    dir
}

/// Diagnostic summary of one executed `C_pumper::GameInit` (`GAME 0x47caa0`).
#[derive(Clone, Debug, PartialEq)]
pub struct PumperGameInitReport {
    pub actor: ActorReferenceId,
    pub id: i32,
    pub cigarettes_opened: u8,
    pub hose_initialized: bool,
    pub pump_time: u32,
    pub home_node: u32,
    pub next_node: Option<u32>,
    pub ground_hit: Option<[f32; 3]>,
}

/// Read-only prediction of `C_sound_table::ConstructSound` (GAME `0x55f820`)
/// for one distinct pumper `sound_id`, with zero RNG draws and zero mutations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PumperSoundPrediction {
    pub id: i32,
    /// Whether `tables\sounds.dat` contains a row with this ID (and `enabled`).
    pub row_found: bool,
    pub enabled: bool,
    pub variants: usize,
    /// `(filename, present_in_sound_cache_or_dirs)` for each weighted file in
    /// the row, checked read-only against cached sound items and the configured
    /// `sound_cache` search directories.
    pub files: Vec<(Vec<u8>, Result<bool, String>)>,
}

/// Read-only prediction of `C_pumper::GameInit`'s `GetAnimIndex` +
/// `anim_cache.Create` lookup for one animation code (`ANIM_PUMPAR_HADICE`,
/// `ANIM_BREATH01A`, or `ANIM_PUMPAR`), plus `t = 0` channel sampling
/// verification and the `notify` note-key `pump_time` calculation for
/// `ANIM_PUMPAR`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PumperAnimPrediction {
    pub index: i32,
    pub name: &'static [u8],
    pub end_time_ms: Option<i32>,
    /// Count of POS/ROT/SCALE channels decoded and sampled cleanly at `t = 0`
    /// through the driver `AnimationSetOwner` sampling path (when `Open` succeeded).
    pub t0_channels: Option<Result<usize, String>>,
    /// For `ANIM_PUMPAR`: `(note_start, note_end, pump_time)` from `"notify"`
    /// notes `0x2a`/`0x2b` with the unsigned `< 1000 => 1000` clamp.
    pub pump_notes: Option<(i32, i32, u32)>,
}

/// Decode and sample every present POS/ROT/SCALE channel in `set` at `t = 0`
/// using the exact driver word-image path that `OwnedInterpolatorTick` uses.
/// Pure read-only verification; returns the number of sampled channels or the
/// first decode/sampling error.
pub fn predict_anim_t0_channels(
    set: &crate::animation_set_keys::AnimationSetOwner,
) -> Result<usize, String> {
    use crate::animation_set_keys::{ANIMF_POS, ANIMF_ROT, ANIMF_SCALE};
    let mut sampled = 0usize;
    for anim in set.anims().unwrap_or(&[]) {
        let flags = anim.flags();
        let label = String::from_utf8_lossy(&anim.frame_name);
        if (flags & ANIMF_POS) != 0 {
            let (times, values) = anim
                .position_keys()
                .ok_or_else(|| format!("{label}: truncated position track"))?;
            lhr_assets::animation::sample_position_keys(times, &values, 0)
                .map_err(|error| format!("{label} pos: {error}"))?;
            sampled += 1;
        }
        if (flags & ANIMF_ROT) != 0 {
            let (times, values) = anim
                .rotation_keys()
                .ok_or_else(|| format!("{label}: truncated rotation track"))?;
            crate::rotation_animation::sample_rotation_keys(times, &values, 0)
                .map_err(|error| format!("{label} rot: {error:?}"))?;
            sampled += 1;
        }
        if (flags & ANIMF_SCALE) != 0 {
            let (times, values) = anim
                .scale_keys()
                .ok_or_else(|| format!("{label}: truncated scale track"))?;
            lhr_assets::animation::sample_scale_keys(times, &values, 0)
                .map_err(|error| format!("{label} scale: {error}"))?;
            sampled += 1;
        }
    }
    Ok(sampled)
}

/// Compute `C_pumper::GameInit`'s `(note_start, note_end, pump_time)` from a
/// loaded `ANIM_PUMPAR` [`crate::animation_set_keys::AnimationSetOwner`]
/// (GAME `0x47ddf2-0x47e0d1`; `if (set)` note-key loop and unsigned `< 1000`
/// clamp at `0x47df77-0x47e0d1`, mafia-re c894500 `game/actors/C_pumper.cpp:279-309`).
pub fn predict_pumper_pump_time(
    set: &crate::animation_set_keys::AnimationSetOwner,
) -> (i32, i32, u32) {
    use crate::animation_set_keys::{
        anim_index, get_note_key, num_note_keys, DbgBackend, StrcmpBackend,
    };
    use crate::pumper_actor::{PUMPER_NOTE_END_FUEL, PUMPER_NOTE_START_FUEL};

    struct ByteStrcmp;
    impl StrcmpBackend for ByteStrcmp {
        fn strcmp(&mut self, a: &[u8], b: &[u8]) -> i32 {
            match a.cmp(b) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        }
    }
    struct SilentDbg;
    impl DbgBackend for SilentDbg {
        fn dbg(&mut self, _: &'static str, _: u32, _: u32) {}
    }

    let mut note_start = 0i32;
    let mut note_end = 0i32;
    let link = anim_index(set, b"notify", &mut ByteStrcmp);
    let num = num_note_keys(set, 0, link as u32, None, &mut SilentDbg);
    for key in 0..num {
        if let Ok((time, note)) = get_note_key(set, 0, link as u32, key as u32, &mut SilentDbg) {
            let note = note as i16;
            if note == PUMPER_NOTE_START_FUEL {
                note_start = time;
            } else if note == PUMPER_NOTE_END_FUEL {
                note_end = time;
            }
        }
    }
    let diff = note_end.wrapping_sub(note_start) as u32;
    let pump_time = if diff < 1000 { 1000 } else { diff };
    (note_start, note_end, pump_time)
}

/// What `_pumpa_hadice%i` is in the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PumperHose {
    /// No frame of that name: GameInit skips the hose.
    Absent,
    /// A frame of another type: skipped as well.
    NotModel(FrameKind),
    /// A model, with or without a parent (GameInit relinks it only with
    /// one).
    Model { parented: bool },
}

/// `FindNodeID(home_node_id)` and what GameInit indexes with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PumperHomeNode {
    /// The node index (`last_node`).
    pub index: i32,
    /// Its position, bit-preserved.
    pub pos: [f32; 3],
    /// Its connection count.
    pub conns: u8,
    /// Connection 0's node (`node`), with its position; `None` with no
    /// connection (`node` stays the constructor's NULL).
    pub next: Option<(u16, [f32; 3])>,
}

/// One attendant as GameInit would find it (host diagnostics).
#[derive(Clone, Debug, PartialEq)]
pub struct PumperCensusEntry {
    pub actor: ActorReferenceId,
    pub frame_name: Vec<u8>,
    pub id: i32,
    pub home_node_id: i32,
    pub pump_node_id: i32,
    pub dabing_id: i32,
    pub sound_ids: [i32; crate::pumper_actor::PUMPER_NUM_SOUNDS],
    /// The four `_pumpa_*cigaro*%i` children found under the actor frame.
    pub scene_cigarettes: [bool; 4],
    /// [`PUMPER_BONES`] found under the actor frame.
    pub bones: [bool; 4],
    pub hose: Option<PumperHose>,
    /// The primary sector's `_pumpa%i` and `_pumpa_camera%i`, and the
    /// scene's `_pumpa_pumpa%i`.
    pub pump_frame: bool,
    pub camera_frame: bool,
    pub pumpa_pumpa: bool,
    /// `FindNodeID(home_node_id)` (`Err` for a miss or no web).
    pub home_node: Result<PumperHomeNode, String>,
    /// `FindNodeID(pump_node_id)` as a host diagnostic (`ChooseNextAction`
    /// compares `node->GetId()` against `pump_node_id`; neither `GameInit`
    /// nor `Start` calls `FindNodeID(pump_node_id)`).
    pub pump_node: Option<i32>,
    /// Read-only prediction of `C_pumper::ground` (`GAME 0x47f830`) over the
    /// loaded static `CollisionLevel` from `home_node.pos` (`None` if no
    /// `home_node` or `CollisionLevel` is installed).
    pub ground_prediction: Option<Result<Option<[f32; 3]>, String>>,
    /// Why GameInit could not run here (a NULL or dead frame, non-model frame,
    /// a lookup fault, a `FindNodeID` miss).
    pub refusal: Option<String>,
}

fn lookup<T>(
    result: Result<T, crate::frame_lookup::FrameLookupError>,
    what: &str,
) -> Result<T, String> {
    result.map_err(|error| format!("{what}: {error:?}"))
}

impl ActorWorld {
    /// Read-only preflight admission for `C_pumper::GameInit` (`GAME 0x47caa0`):
    /// ensures the actor is a live pumper not already initialized, has a live
    /// `FRAME_MODEL` actor frame, satisfies `C_actor::GameInit` admission, has
    /// a live scene primary sector, and resolves `FindNodeID(home_node_id)`
    /// (preventing native `nodes[-1]` out-of-bounds).
    pub fn pumper_game_init_admission(
        &self,
        arena: &ModelArena,
        scene: SceneKey,
        web: Option<WebPathView<'_>>,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let pumper = self
            .pumper(actor)
            .map_err(|error| format!("C_pumper::GameInit: {error:?}"))?;
        if pumper.holds_game_init_state() {
            return Err(format!(
                "C_pumper::GameInit of actor {}: already holds GameInit state",
                actor.identity()
            ));
        }
        let state = self
            .state(actor)
            .map_err(|error| format!("C_pumper::GameInit: {error:?}"))?;
        let frame_ref = state
            .frame
            .ok_or("C_pumper::GameInit: no frame (natively dereferenced)")?;
        let frame = live_frame_key(arena, frame_ref)?;
        let kind = arena
            .state(frame)
            .map_err(|error| format!("C_pumper::GameInit frame GetType: {error:?}"))?
            .kind;
        if kind != FrameKind::Model {
            return Err(format!(
                "C_pumper::GameInit: actor frame has kind {kind:?}, expected Model"
            ));
        }
        self.base_game_init_admission(arena, actor)?;
        arena
            .scene_primary_sector(scene)
            .map_err(|error| format!("C_pumper::GameInit GetPrimarySector: {error:?}"))?;
        pumper_home_node(web.as_ref(), pumper.home_node_id)?;
        Ok(())
    }

    /// Resolve a live [`DynamicCollisionObject`] from this world, including
    /// non-actor box placements and individual detector, vehicle and human slots.
    pub fn resolve_dynamic_collision_object(
        &self,
        key: DynamicCollisionKey,
    ) -> Option<&DynamicCollisionObject> {
        let (actor, slot) = match key {
            DynamicCollisionKey::Actor { actor, slot } => (actor, slot),
            DynamicCollisionKey::BoxPlacement(key) => {
                return self.placed_boxes.get(&key).map(|placement| &placement.coll);
            }
        };
        let index = self.index(actor).ok()?;
        let entry = &self.actors[index];
        if let Some(detector) = entry.detector.as_ref() {
            return detector.hit_collisions.object(slot as usize);
        }
        if let Some(thing) = entry.physical_thing() {
            if slot == 0 {
                return Some(&thing.coll);
            }
        }
        if let Some(door) = entry.door.as_ref() {
            if slot == 0 {
                return Some(&door.coll);
            }
        }
        if let Some(pumper) = entry.pumper.as_ref() {
            if let Some(obj) = pumper
                .coll_objects
                .get(slot as usize)
                .and_then(Option::as_ref)
            {
                return Some(obj);
            }
        }
        if let Some(bridge) = entry.bridge.as_ref() {
            if slot == 0 {
                if let Some(obj) = bridge.nadparnik_coll.as_ref() {
                    return Some(obj);
                }
            }
        }
        if let Some(traffic) = entry.traffic.as_ref() {
            if slot > 0 {
                if let Some(elements) = traffic.elements.as_ref() {
                    if let Some(elem) = elements.get((slot - 1) as usize) {
                        return Some(&elem.coll);
                    }
                }
            }
        }
        if let Some(human) = entry.human.as_ref() {
            if let Some(obj) = human
                .runtime
                .coll_objects
                .get(slot as usize)
                .and_then(Option::as_ref)
            {
                return Some(obj);
            }
        }
        if let Some(car) = entry.car.as_ref() {
            if let Some(obj) = car
                .session_handles()
                .dyn_coll_objects
                .iter()
                .find(|obj| obj.key() == key)
            {
                return Some(obj);
            }
        }
        if let Some(railway) = entry.railway.as_ref() {
            if let Some(rt) = railway.runtime() {
                if let Some(obj) = rt.colls.iter().find(|obj| obj.key() == key) {
                    return Some(obj);
                }
                if let Some(obj) = rt
                    .dummy_colls
                    .iter()
                    .map(|d| &d.coll)
                    .find(|obj| obj.key() == key)
                {
                    return Some(obj);
                }
                if let Some(obj) = rt.person_colls.iter().find(|obj| obj.key() == key) {
                    return Some(obj);
                }
            }
        }
        None
    }

    /// Resolve a live [`DynamicCollisionMatrix`] referenced by a dynamic
    /// collision object against this world and `arena` (`FrameWorld` lazily
    /// computes `I3D_frame::GetMatrix()`).
    pub fn resolve_dynamic_collision_matrix(
        &self,
        arena: &mut ModelArena,
        matrix: DynamicCollisionMatrix,
    ) -> Result<[f32; 16], String> {
        match matrix {
            DynamicCollisionMatrix::DetectorMatrix {
                actor,
                index,
                generation,
                inverse,
            } => self
                .detector(actor)
                .map_err(|e| format!("detector collision matrix actor: {e:?}"))?
                .hit_collisions
                .matrix(index, generation, inverse),
            DynamicCollisionMatrix::PhThingMatrix(actor) => {
                let index = self
                    .index(actor)
                    .map_err(|error| format!("PhThingMatrix actor: {error:?}"))?;
                self.actors[index]
                    .physical_thing()
                    .map(|thing| thing.matrix.elements)
                    .ok_or_else(|| format!("PhThingMatrix: actor {actor:?} has no C_PhThing"))
            }
            DynamicCollisionMatrix::PhThingInvMatrix(actor) => {
                let index = self
                    .index(actor)
                    .map_err(|error| format!("PhThingInvMatrix actor: {error:?}"))?;
                self.actors[index]
                    .physical_thing()
                    .map(|thing| thing.inv_matrix.elements)
                    .ok_or_else(|| format!("PhThingInvMatrix: actor {actor:?} has no C_PhThing"))
            }
            DynamicCollisionMatrix::BoxInvMatrix(key) => {
                live_frame_key(arena, key.frame())?;
                self.placed_boxes
                    .get(&key)
                    .map(|placement| placement.inverse.elements)
                    .ok_or_else(|| "expired box placement inverse".into())
            }
            DynamicCollisionMatrix::FrameWorld(frame_ref) => {
                let key = live_frame_key(arena, frame_ref)?;
                arena
                    .world_matrix(key)
                    .map(|m| m.elements)
                    .map_err(|error| format!("FrameWorld GetMatrix: {error:?}"))
            }
            DynamicCollisionMatrix::DoorInvMatrix(actor) => {
                let index = self
                    .index(actor)
                    .map_err(|error| format!("DoorInvMatrix actor: {error:?}"))?;
                self.actors[index]
                    .door
                    .as_ref()
                    .map(|door| door.inv_matrix.elements)
                    .ok_or_else(|| format!("DoorInvMatrix: actor {actor:?} has no DoorState"))
            }
            DynamicCollisionMatrix::PumperInvMatrix(actor) => self
                .pumper(actor)
                .map(|pumper| pumper.inv_matrix.elements)
                .map_err(|error| format!("PumperInvMatrix: {error:?}")),
            DynamicCollisionMatrix::BridgeNadparnikMatrix(actor) => self
                .bridge(actor)
                .map(|bridge| bridge.nadparnik_matrix.elements)
                .map_err(|error| format!("BridgeNadparnikMatrix: {error:?}")),
            DynamicCollisionMatrix::BridgeNadparnikInvMatrix(actor) => self
                .bridge(actor)
                .map(|bridge| bridge.nadparnik_inv_matrix.elements)
                .map_err(|error| format!("BridgeNadparnikInvMatrix: {error:?}")),
            DynamicCollisionMatrix::TrafficElementInvMatrix { generator, element } => {
                let index = self
                    .index(generator)
                    .map_err(|error| format!("TrafficElementInvMatrix actor: {error:?}"))?;
                let elem = self.actors[index]
                    .traffic
                    .as_ref()
                    .and_then(|traffic| traffic.elements.as_ref())
                    .and_then(|elements| elements.get(element as usize))
                    .ok_or_else(|| {
                        format!(
                            "TrafficElementInvMatrix: generator {generator:?} element {element} not live"
                        )
                    })?;
                elem.inv_matrix
                    .map(|m| m.elements)
                    .ok_or_else(|| {
                        format!(
                            "TrafficElementInvMatrix: generator {generator:?} element {element} has no inv_matrix"
                        )
                    })
            }
            DynamicCollisionMatrix::CarModelMatrix(actor) => {
                let frame_ref = self
                    .state(actor)
                    .map_err(|error| format!("CarModelMatrix actor: {error:?}"))?
                    .frame
                    .ok_or_else(|| format!("CarModelMatrix: actor {actor:?} has no frame"))?;
                let key = live_frame_key(arena, frame_ref)?;
                arena
                    .world_matrix(key)
                    .map(|m| m.elements)
                    .map_err(|error| format!("CarModelMatrix GetMatrix: {error:?}"))
            }
            DynamicCollisionMatrix::CarInvModelMatrix(actor) => {
                let frame_ref = self
                    .state(actor)
                    .map_err(|error| format!("CarInvModelMatrix actor: {error:?}"))?
                    .frame
                    .ok_or_else(|| format!("CarInvModelMatrix: actor {actor:?} has no frame"))?;
                let key = live_frame_key(arena, frame_ref)?;
                let world = arena
                    .world_matrix(key)
                    .map_err(|error| format!("CarInvModelMatrix GetMatrix: {error:?}"))?;
                let (inv, _) = world
                    .inverse()
                    .map_err(|error| format!("CarInvModelMatrix Inverse: {error:?}"))?;
                Ok(inv.elements)
            }
            DynamicCollisionMatrix::RailwayCollMatrix { actor, index } => {
                let rlw = self
                    .railway(actor)
                    .map_err(|error| format!("RailwayCollMatrix actor: {error:?}"))?;
                let rt = rlw
                    .runtime()
                    .ok_or_else(|| format!("RailwayCollMatrix: actor {actor:?} has no runtime"))?;
                if index == 0 {
                    Ok(rt.coll_matrix.elements)
                } else {
                    let frame = rt
                        .wagon_frames
                        .get(index - 1)
                        .copied()
                        .flatten()
                        .ok_or_else(|| {
                            format!("RailwayCollMatrix: actor {actor:?} wagon {index} missing")
                        })?;
                    arena
                        .world_matrix(frame)
                        .map(|m| m.elements)
                        .map_err(|error| format!("RailwayCollMatrix wagon GetMatrix: {error:?}"))
                }
            }
            DynamicCollisionMatrix::RailwayInvMatrix { actor, index } => {
                let rlw = self
                    .railway(actor)
                    .map_err(|error| format!("RailwayInvMatrix actor: {error:?}"))?;
                rlw.runtime()
                    .and_then(|rt| rt.inv_matrices.get(index))
                    .map(|m| m.elements)
                    .ok_or_else(|| {
                        format!("RailwayInvMatrix: actor {actor:?} index {index} missing")
                    })
            }
            DynamicCollisionMatrix::RailwayDummyMatrix { actor, index } => {
                let rlw = self
                    .railway(actor)
                    .map_err(|error| format!("RailwayDummyMatrix actor: {error:?}"))?;
                rlw.runtime()
                    .and_then(|rt| rt.dummy_colls.get(index))
                    .map(|d| d.matrix.elements)
                    .ok_or_else(|| {
                        format!("RailwayDummyMatrix: actor {actor:?} index {index} missing")
                    })
            }
            DynamicCollisionMatrix::RailwayDummyInvMatrix { actor, index } => {
                let rlw = self
                    .railway(actor)
                    .map_err(|error| format!("RailwayDummyInvMatrix actor: {error:?}"))?;
                rlw.runtime()
                    .and_then(|rt| rt.dummy_colls.get(index))
                    .map(|d| d.inv_matrix.elements)
                    .ok_or_else(|| {
                        format!("RailwayDummyInvMatrix: actor {actor:?} index {index} missing")
                    })
            }
        }
    }

    /// Pumpers holding any `GameInit` state (sounds, collisions, cigarette
    /// models, hose/idle animations, notify callback, or borrowed frames/nodes).
    pub fn pumpers_holding_game_init_state(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry
                    .pumper
                    .as_ref()
                    .is_some_and(crate::pumper_actor::PumperState::holds_game_init_state)
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }

    /// Host release of all `GameInit` state held by a pumper for terminal
    /// disposal (not `C_pumper::GameDone`, which moves sounds into
    /// `actor_sounds` and restores scene cigarettes/hose). Every slot is
    /// cleared only after its release succeeds so a stop never orphans an owner.
    pub fn release_pumper_game_init(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let i = self
            .index(actor)
            .map_err(|error| format!("C_pumper actor: {error:?}"))?;
        let Some(pumper) = self.actors[i].pumper.as_mut() else {
            return Ok(());
        };
        for slot in &mut pumper.sounds {
            if let Some(sound) = *slot {
                arena
                    .release(sound.frame())
                    .map_err(|error| format!("C_pumper sound Release: {error:?}"))?;
                *slot = None;
            }
        }
        for slot in 0..2 {
            if let Some(obj) = pumper.coll_objects[slot].as_mut() {
                collision
                    .dyn_erase(obj)
                    .map_err(|error| format!("C_pumper coll[{slot}] DynErase: {error:?}"))?;
                pumper.coll_objects[slot] = None;
            }
            pumper.colls[slot] = None;
        }
        for slot in &mut pumper.cigarettes {
            if let Some(frame) = *slot {
                arena
                    .release(frame)
                    .map_err(|error| format!("C_pumper cigarette Release: {error:?}"))?;
                *slot = None;
            }
        }
        if let Some(hose) = pumper.hadice {
            if arena.model(ModelKey(hose)).is_ok() {
                arena
                    .clear_original_model_animation(ModelKey(hose))
                    .map_err(|error| format!("C_pumper hose clear_animation: {error:?}"))?;
            }
            pumper.hadice = None;
        }
        pumper.hadice_anim = None;
        pumper.hadice_parent = None;
        if let Some(model) = pumper.anims.model {
            if arena.model(ModelKey(model)).is_ok() {
                arena
                    .clear_original_model_animation(ModelKey(model))
                    .map_err(|error| format!("C_pumper anims clear_animation: {error:?}"))?;
            }
        }
        pumper.anims = PumperAnimationMachine::uninitialized();
        if let Some(notify) = pumper.notify_frame {
            if arena.frame(notify).is_ok() {
                arena
                    .set_frame_callback(notify, None, LS3D_CALLBACK_NOTE)
                    .map_err(|error| format!("C_pumper notify clear callback: {error:?}"))?;
            }
            pumper.notify_frame = None;
        }
        pumper.pump_frame = None;
        pumper.camera_frame = None;
        pumper.pumpa_pumpa = None;
        pumper.node = None;
        pumper.last_node = None;
        pumper.unknown_214 = None;
        Ok(())
    }

    /// Every attendant in storage order as `C_pumper::GameInit` would find
    /// it over `arena`, the mission `scene`, the loaded `web`, and the static
    /// `collision` level (see [`PumperCensusEntry`]). Reads only.
    pub fn pumper_census(
        &self,
        arena: &ModelArena,
        scene: Result<Option<SceneKey>, String>,
        web: Option<WebPathView<'_>>,
        collision: &GameCollision,
    ) -> Vec<PumperCensusEntry> {
        let mut entries = Vec::new();
        for entry in &self.actors {
            let Some(pumper) = entry.pumper.as_ref() else {
                continue;
            };
            let id = pumper.id;
            let mut census = PumperCensusEntry {
                actor: entry.lifetime.reference(),
                frame_name: Vec::new(),
                id,
                home_node_id: pumper.home_node_id,
                pump_node_id: pumper.pump_node_id,
                dabing_id: pumper.dabing_id,
                sound_ids: pumper.sound_ids,
                scene_cigarettes: [false; 4],
                bones: [false; 4],
                hose: None,
                pump_frame: false,
                camera_frame: false,
                pumpa_pumpa: false,
                home_node: Err("not read".into()),
                pump_node: None,
                ground_prediction: None,
                refusal: None,
            };
            let mut refusals = Vec::new();
            let frame = entry
                .state
                .frame
                .ok_or_else(|| "C_pumper: no frame (natively dereferenced)".to_string())
                .and_then(|frame| live_frame_key(arena, frame));
            match frame {
                Ok(frame) => {
                    match arena.state(frame) {
                        Ok(state) if state.kind != FrameKind::Model => refusals.push(format!(
                            "C_pumper: actor frame has kind {:?}, expected Model",
                            state.kind
                        )),
                        Ok(_) => {}
                        Err(error) => {
                            refusals.push(format!("C_pumper frame GetType: {error:?}"));
                        }
                    }
                    census.frame_name = arena
                        .frame_name_or_empty(frame)
                        .map(<[u8]>::to_vec)
                        .unwrap_or_default();
                    let find = |name: &[u8]| {
                        lookup(
                            find_child_frame(
                                arena,
                                frame,
                                Some(name),
                                PUMPER_ENUMF_ALL,
                                MAX_LOOKUP_VISITS,
                            ),
                            &format!("FindChildFrame({})", String::from_utf8_lossy(name)),
                        )
                        .map(|found| found.is_some())
                    };
                    for (slot, name) in scene_cigarette_names(id).iter().enumerate() {
                        match find(name) {
                            Ok(found) => census.scene_cigarettes[slot] = found,
                            Err(error) => refusals.push(error),
                        }
                    }
                    for (slot, name) in PUMPER_BONES.iter().enumerate() {
                        match find(name) {
                            Ok(found) => census.bones[slot] = found,
                            Err(error) => refusals.push(error),
                        }
                    }
                }
                Err(error) => refusals.push(error),
            }
            match &scene {
                Ok(Some(scene)) => {
                    self.pumper_scene_frames(arena, *scene, id, &mut census, &mut refusals);
                }
                Ok(None) => refusals.push("no mission Scene (act_mission->GetScene())".into()),
                Err(error) => refusals.push(format!("mission Scene owner: {error}")),
            }
            census.home_node = pumper_home_node(web.as_ref(), pumper.home_node_id);
            if let Err(error) = &census.home_node {
                refusals.push(error.clone());
            }
            census.pump_node = web
                .as_ref()
                .and_then(|web| web.find_node_id(pumper.pump_node_id as u16).ok());
            if let (Ok(home), true) = (&census.home_node, collision.level().is_some()) {
                let request = CollisionLineRequest {
                    origin: [
                        home.pos[0],
                        native_precision::add(home.pos[1], f32::from_bits(0x3f80_0000)),
                        home.pos[2],
                    ],
                    delta: [0.0, f32::from_bits(0xc020_0000), 0.0],
                    // Static-only read-only prediction (dynamic cells are empty before GameInit).
                    selector: if collision.dynamic_entry_count() == 0 {
                        PUMPER_GROUND_SELECTOR
                    } else {
                        -1
                    },
                    reject_mask: 0,
                };
                let mut outputs = CollisionLineOutputs {
                    point: Some([0.0; 3]),
                    normal: Some([0.0; 3]),
                };
                let mut traversal = CollisionTraversalState::default();
                let mut no_dyn = NoDynamicCollisionResolver;
                let pred = collision
                    .test_line_v(&request, &mut outputs, &mut traversal, &mut no_dyn)
                    .map(|hit| hit.map(|_| outputs.point.expect("point output")))
                    .map_err(|error| format!("TestLineV: {error:?}"));
                census.ground_prediction = Some(pred);
            }
            if !refusals.is_empty() {
                census.refusal = Some(refusals.join("; "));
            }
            entries.push(census);
        }
        entries
    }

    /// The scene lookups of GameInit, each read on its own: a host stop in
    /// one (named with the frame looked for) leaves the others reported.
    fn pumper_scene_frames(
        &self,
        arena: &ModelArena,
        scene: SceneKey,
        id: i32,
        census: &mut PumperCensusEntry,
        refusals: &mut Vec<String>,
    ) {
        let scene_find = |name: &str| {
            lookup(
                arena.scene_find_frame(
                    scene,
                    Some(name.as_bytes()),
                    PUMPER_ENUMF_ALL,
                    MAX_LOOKUP_VISITS,
                ),
                &format!("I3D_scene::FindFrame({name})"),
            )
        };
        let hose_name = format!("_pumpa_hadice{id}");
        census.hose = scene_find(&hose_name)
            .and_then(|hose| {
                let Some(hose) = hose else {
                    return Ok(PumperHose::Absent);
                };
                let kind = arena
                    .state(hose)
                    .map_err(|error| format!("hose GetType: {error:?}"))?
                    .kind;
                if kind != FrameKind::Model {
                    return Ok(PumperHose::NotModel(kind));
                }
                let parented = arena
                    .links(hose)
                    .map_err(|error| format!("hose GetParent: {error:?}"))?
                    .parent
                    .is_some();
                Ok(PumperHose::Model { parented })
            })
            .map_err(|error| refusals.push(error))
            .ok();
        match arena.scene_primary_sector(scene) {
            Ok(primary) => {
                let primary: FrameKey = primary.frame();
                let mut sector_find = |name: String| {
                    lookup(
                        find_child_frame(
                            arena,
                            primary,
                            Some(name.as_bytes()),
                            PUMPER_ENUMF_ALL,
                            MAX_LOOKUP_VISITS,
                        ),
                        &format!("primary sector FindChildFrame({name})"),
                    )
                    .map(|found| found.is_some())
                    .unwrap_or_else(|error| {
                        refusals.push(error);
                        false
                    })
                };
                census.pump_frame = sector_find(format!("_pumpa{id}"));
                census.camera_frame = sector_find(format!("_pumpa_camera{id}"));
            }
            Err(error) => refusals.push(format!("GetPrimarySector: {error:?}")),
        }
        census.pumpa_pumpa = match scene_find(&format!("_pumpa_pumpa{id}")) {
            Ok(found) => found.is_some(),
            Err(error) => {
                refusals.push(error);
                false
            }
        };
    }
}

/// `last_node = &nodes[FindNodeID(home_node_id)]` and its connection 0,
/// refused where the native read leaves the array (`nodes[-1]` on a miss,
/// a NULL array with no web).
pub(crate) fn pumper_home_node(
    web: Option<&WebPathView<'_>>,
    home_node_id: i32,
) -> Result<PumperHomeNode, String> {
    let web = web.ok_or("no loaded web (act_mission->GetWebPath() nodes NULL; nodes[-1] read)")?;
    let index = web.find_node_id(home_node_id as u16)?;
    if index < 0 {
        return Err(format!(
            "FindNodeID({home_node_id}) misses (GAME 0x54af60 gives -1; GameInit reads nodes[-1])"
        ));
    }
    let node = web
        .node(index as usize)
        .ok_or_else(|| format!("web node {index} is not live"))?;
    let next = if node.connection_count() > 0 {
        let connection = node
            .connection(0)
            .ok_or_else(|| format!("web node {index}: connection 0 is not live"))?;
        let next_node = web.node(usize::from(connection.node_index)).ok_or_else(|| {
            format!(
                "web node {index}: connection 0 targets node {} outside web (GameInit dereferences node->pos)",
                connection.node_index
            )
        })?;
        Some((connection.node_index, next_node.pos()))
    } else {
        None
    };
    Ok(PumperHomeNode {
        index,
        pos: node.pos(),
        conns: node.connection_count(),
        next,
    })
}
