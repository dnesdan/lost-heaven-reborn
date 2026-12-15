//! `C_pumper::GameInit` is not owned: this module names the dependencies
//! that refuse it and reads, with no effect, what the attendants' GameInit
//! would find in the live session (host diagnostics).
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! `C_pumper::GameInit` GAME 0x47caa0 (mafia-re c894500
//! game/actors/C_pumper.cpp:134-372, 92.13%; read on the binary with
//! llvm-objdump 0x47caa0-0x47e6e0). In the binary's call order it:
//! 1. turns off the four `_pumpa_cigaro%i`, `_pumpa_cigaro_box%i`,
//!    `_pumpa_xcigaro%i` and `_pumpa_xcigaro_box%i` children of the actor
//!    frame (`FindChildFrame`, `ENUMF_ALL`);
//! 2. creates four `FRAME_MODEL` frames and opens `FMVcigareta2.I3D`,
//!    `FMVcigara.i3d`, `FMVcigareta2.I3D` and `FMVcigara.i3d` through the
//!    inlined `model_cache.Open`, linked to `r_hand`, `r_hand`, `neck` and
//!    `l_hand` with their `SetPos`, `SetRot` and `Update`;
//! 3. takes the scene's `_pumpa_hadice%i` when it is a `FRAME_MODEL`
//!    (`cmpl $9` on the frame type): relinks it to the primary sector,
//!    inlined `SetFrameSector` (`GetWorldPos` + `SetFrameSectorPos`,
//!    scene vtable +0xbc), `DebustizeFrame` (0x407cd0),
//!    `NoShadowFrame` (0x407d10), then `GetAnimIndex(ANIM_PUMPAR_HADICE)`
//!    (0x408760, `ecx = 0x154`), `anim_cache.Create`, `SetAnimation` and
//!    `Tick(0)`;
//! 4. `C_actor::GameInit` (0x405fa0), `state = PUMPER_STATE_IDLE`,
//!    `anims.Init` (0x40e660), `GetAnimIndex(ANIM_BREATH01A)` and
//!    `C_pumper::SetAnim` (0x47f8e0), which reaches
//!    `C_animations_machine_de_luxe::SetAnim` (0x40e950);
//! 5. the primary sector's `_pumpa%i` and `_pumpa_camera%i`;
//! 6. `GetAnimIndex(ANIM_PUMPAR)` and the `notify` note keys 0x2a and 0x2b
//!    of `pumpar.i3d` for `pump_time` (an unsigned compare: below 1000 it
//!    is 1000);
//! 7. `C_web_path::FindNodeID(home_node_id)` (0x54af60) and the node it
//!    indexes, `nodes[-1]` on a miss;
//! 8. the two dynamic collisions and their `DynInsert` (0x5c36c0);
//! 9. `rnd(100)` (0x408450) for `ground_timer`;
//! 10. `notify`'s `SetCallback` (0x4809c0, `LS3D_CALLBACK_NOTE`);
//! 11. `InitSounds` (0x480e20, each `InitSound` 0x480e40), whose
//!     `ConstructSound` (0x55f820) draws `rnd(100)` and `rnd(num_params)`
//!     for each sound it makes, then `rnd(2000)` for `wait_timer`;
//! 12. `LoadTrack` (0x40e020) of `turn1.tck`, `Nuda01.tck` and `Nuda02.tck`;
//! 13. the scene's `_pumpa_pumpa%i`, `DebustizeFrame` and `NoShadowFrame`
//!     of the actor frame, the particles -1, and `ground` (0x47f830).
//!
//! So the Game CRT stream (the session's `GameRandom`) is drawn
//! `rnd(100)`, then the sounds' draws, then `rnd(2000)` per attendant, and
//! `ground` reaches the session collision query. The dependencies with no
//! session owner are [`PumperGameInitBlocker`], in that order.
#![forbid(unsafe_code)]
use super::game_init::live_frame_key;
use super::*;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::mission_components::WebPathView;
use crate::model_loading::ModelArena;
use crate::scene_ownership::SceneKey;

/// `ENUMF_ALL`, the mask each lookup of GameInit passes.
const ENUMF_ALL: u32 = 0xffff;

/// The child names GameInit formats with the attendant's `id`, in its
/// order (`push` of GAME 0x6344f4, 0x6344e0, 0x6344cc and 0x6344b4 at
/// 0x47caca-0x47cb8f).
fn scene_cigarette_names(id: i32) -> [Vec<u8>; 4] {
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

/// The tracks GameInit loads, in its order (STRING GAME 0x634450,
/// 0x634444, 0x634438).
pub const PUMPER_TRACKS: [&[u8]; 3] = [b"turn1.tck", b"Nuda01.tck", b"Nuda02.tck"];

/// A dependency of `C_pumper::GameInit` with no session owner, in the
/// binary's call order (`GetAnimIndex` GAME `0x408760` over `_anim_index_`,
/// driver `AnimationSetKey` -> `I3D_model::SetAnimation`/`Tick(0)` LS3DF
/// `0x337b0`, `C_animations_machine_de_luxe::SetAnim` GAME `0x40e950`,
/// `C_pumper::SetAnim`/`GetAnimName` GAME `0x47f8e0`/`0x480f40`, session
/// `sound_table` / `ConstructSound` GAME `0x55f820`, `FrmActBuff_GetActorSound`
/// `0x546aa0`, and `C_pumper::InitSounds`/`InitSound`/`ReleaseSounds` GAME
/// `0x480e20`/`0x480e40`/`0x480f00` are now owned).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PumperGameInitBlocker {
    /// `C_pumper::ground` GAME 0x47f830: `DynSetNextCollOwnerMult`
    /// (0x5c3d60), `TestLineV` (0x5d5910, `_TestLineV` 0x5c6b10 with the
    /// mask 0xffdffffe, so `LineInDynamics` then the level tree) and
    /// `DynSetNextCollOwner` (0x5c3d10): the session has no collision line
    /// query.
    Ground,
}

impl PumperGameInitBlocker {
    /// A short label with the GAME address.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ground => "C_pumper::ground GAME 0x47f830 (no session TestLineV 0x5c6b10)",
        }
    }
}

/// The first unconditional dependency of every `C_pumper::GameInit` with no
/// owner.
pub const PUMPER_FIRST_BLOCKER: PumperGameInitBlocker = PumperGameInitBlocker::Ground;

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
    /// The dependencies this attendant's GameInit would reach with no
    /// owner, in call order.
    pub blockers: Vec<PumperGameInitBlocker>,
    /// Why GameInit could not run here even with every dependency owned
    /// (a NULL or dead frame, a lookup fault, a `FindNodeID` miss).
    pub refusal: Option<String>,
}

fn lookup<T>(
    result: Result<T, crate::frame_lookup::FrameLookupError>,
    what: &str,
) -> Result<T, String> {
    result.map_err(|error| format!("{what}: {error:?}"))
}

impl ActorWorld {
    /// First unowned `C_pumper::GameInit` dependency for `actor` in call order.
    /// Now that animations (`SetAnim`) and sounds (`InitSounds` / `ConstructSound`)
    /// are owned, every attendant reaches `Ground` (`TestLineV` `0x5c6b10`) last.
    pub fn pumper_first_blocker(
        &self,
        _actor: ActorReferenceId,
        _arena: &ModelArena,
        _scene: SceneKey,
    ) -> PumperGameInitBlocker {
        PUMPER_FIRST_BLOCKER
    }

    /// Pumpers still holding live sound frames in `C_pumper::sounds` (+0xb4).
    pub fn pumpers_holding_sounds(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry
                    .pumper
                    .as_ref()
                    .is_some_and(|pumper| pumper.sounds.iter().any(Option::is_some))
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }

    /// Host release of sound frames still held by a pumper (`C_pumper::sounds`)
    /// for terminal disposal (not `C_pumper::ReleaseSounds`, which moves them
    /// into `C_mission::actor_sounds`). Returns whether any sound was released.
    pub fn release_pumper_sounds_for_disposal(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<bool, String> {
        let i = self
            .index(actor)
            .map_err(|error| format!("C_pumper actor: {error:?}"))?;
        let Some(pumper) = self.actors[i].pumper.as_mut() else {
            return Ok(false);
        };
        let mut held = false;
        for slot in &mut pumper.sounds {
            if let Some(sound) = *slot {
                arena
                    .release(sound.frame())
                    .map_err(|error| format!("C_pumper sound Release: {error:?}"))?;
                *slot = None;
                held = true;
            }
        }
        Ok(held)
    }

    /// Every attendant in storage order as `C_pumper::GameInit` would find
    /// it over `arena`, the mission `scene` and the loaded `web` (see
    /// [`PumperCensusEntry`]). Reads only.
    pub fn pumper_census(
        &self,
        arena: &ModelArena,
        scene: Result<Option<SceneKey>, String>,
        web: Option<WebPathView<'_>>,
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
                blockers: Vec::new(),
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
                                ENUMF_ALL,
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
            census.blockers.push(PumperGameInitBlocker::Ground);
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
                arena.scene_find_frame(scene, Some(name.as_bytes()), ENUMF_ALL, MAX_LOOKUP_VISITS),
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
                            ENUMF_ALL,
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
fn pumper_home_node(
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
