//! `C_actor::GameInit` and `C_detector::GameInit` over the live actor world
//! and the model arena, with the frame helpers they reach.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! Bodies read on the binary with llvm-objdump (`C_actor::GameInit` GAME
//! 0x405fa0-0x4063de, `C_detector::GameInit` GAME 0x432a00-0x432a71,
//! `DebustizeFrame` 0x407cd0, `NoShadowFrame` 0x407d10, `SetFrameActor`
//! 0x547130); mafia-re c894500 game/actors/C_actor.cpp:994-1061,
//! :1621-1645, game/actors/C_actor.h:540-556 and
//! game/actors/C_detector.cpp:56-73 name them. The byte-address base port in
//! `car_game_init_actor.rs` (ledger-credited) is the same body over
//! projected memory; this is its typed owner path.
use super::*;
use crate::actor_frames::{ActorDataRecordId, FrameUserData};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::model_loading::ModelArena;
use crate::native_precision;
use crate::native_transform::SQuat;
use crate::scene_ownership::SceneKey;

/// `ACTOR_ACTOR` (the plain actor, `cmp ecx, 1` at 0x405fb0).
pub const ACTOR_ACTOR: u32 = 1;
/// `ACTOR_CAR` (`cmp ecx, 4` at 0x405fc5).
pub const ACTOR_CAR: u32 = 4;
/// `ACTOR_ACTOR_SHOT` (`cmp eax, 0x21` at 0x406111).
pub const ACTOR_ACTOR_SHOT: u32 = 0x21;

/// The frame placement `C_actor::GameInit` saves for `GameDone`
/// (mafia-re c894500 game/actors/C_actor.h:361-364: `saved_pos` +0x3c, `saved_rot`
/// +0x48, `saved_parent` +0x58, `saved_on` +0x5c; the names are mafia-re's).
/// Equality compares the float words bit for bit, as stored.
#[derive(Clone, Copy, Debug)]
pub struct SavedFramePlacement {
    /// `frame->IsOn()` (`flags & 1`, 0x40609b-0x4060a9).
    pub on: bool,
    /// `frame->GetPos()`, the local translation row (+0x80).
    pub pos: [f32; 3],
    /// `frame->GetRot()` (+0x9c), remade from the matrix first when
    /// `FRMFLAGS_QUAT_VALID` was clear.
    pub rot: SQuat,
    /// `frame->GetParent()` (+0x120).
    pub parent: Option<FrameReferenceId>,
}

impl PartialEq for SavedFramePlacement {
    fn eq(&self, other: &Self) -> bool {
        self.on == other.on
            && self.pos.map(f32::to_bits) == other.pos.map(f32::to_bits)
            && self.rot.wxyz.map(f32::to_bits) == other.rot.wxyz.map(f32::to_bits)
            && self.parent == other.parent
    }
}
impl Eq for SavedFramePlacement {}

fn arena_error(stage: &str, error: impl std::fmt::Debug) -> String {
    format!("{stage}: {error:?}")
}

/// The live arena key of an actor's frame reference.
pub(crate) fn live_frame_key(
    arena: &ModelArena,
    frame: FrameReferenceId,
) -> Result<FrameKey, String> {
    let key = FrameKey(frame.identity());
    if arena.lookup_reference(key) != frame || arena.frame(key).is_err() {
        return Err(format!("frame {frame:?} is not live in the arena"));
    }
    Ok(key)
}

/// GAME 0x604d90 `GetFrameActor` (mafia-re c894500
/// game/actors/C_actor.h:540-545: inline `frm->GetData()`; the out-of-line
/// copy at 0x604d90 is folded with other one-load bodies): the frame's user
/// data as the slot holding its actor. `None` is a NULL user data. User data
/// that is not an actor slot (an external or opaque pointer) would be
/// dereferenced natively and refuses here.
pub fn get_frame_actor(
    arena: &ModelArena,
    frame: FrameKey,
) -> Result<Option<ActorDataRecordId>, String> {
    match arena
        .user_data(frame)
        .map_err(|error| arena_error("GetFrameActor", error))?
    {
        FrameUserData::Null => Ok(None),
        FrameUserData::ActorRecord(record) => Ok(Some(record)),
        other => Err(format!(
            "GetFrameActor: frame user data {other:?} is not an actor slot"
        )),
    }
}

/// GAME 0x547130 `SetFrameActor` (mafia-re c894500
/// game/actors/C_actor.h:547-559): the frame takes `slot`, the slot it held
/// before is freed when it differs, and a slot pointing to no actor is
/// freed and replaced by NULL. Freeing is the arena record's retirement.
pub fn set_frame_actor(
    arena: &mut ModelArena,
    frame: FrameKey,
    slot: Option<ActorDataRecordId>,
) -> Result<(), String> {
    let old = get_frame_actor(arena, frame)?;
    if let Some(record) = slot {
        // Read before any free: `*actor` is read after the old delete
        // natively, which cannot free this slot (it differs from it).
        arena
            .actor_data_record(record)
            .map_err(|error| arena_error("SetFrameActor slot", error))?;
    }
    if old != slot {
        if let Some(old) = old {
            arena
                .retire_actor_data_record(old)
                .map_err(|error| arena_error("SetFrameActor delete", error))?;
        }
    }
    let mut slot = slot;
    if let Some(record) = slot {
        if arena
            .actor_data_record(record)
            .map_err(|error| arena_error("SetFrameActor slot", error))?
            .is_none()
        {
            arena
                .retire_actor_data_record(record)
                .map_err(|error| arena_error("SetFrameActor delete", error))?;
            slot = None;
        }
    }
    arena
        .set_user_data(
            frame,
            slot.map_or(FrameUserData::Null, FrameUserData::ActorRecord),
        )
        .map_err(|error| arena_error("SetFrameActor store", error))
}

fn is_visual(kind: FrameKind) -> bool {
    // FRAME_VISUAL (type word 1): the arena's visual kinds, as the session's
    // frame-type map gives them.
    matches!(
        kind,
        FrameKind::Mesh | FrameKind::Singlemesh | FrameKind::Projector | FrameKind::Lensflare
    )
}

/// The reverse-child walk `DebustizeFrame` and `NoShadowFrame` share: the
/// frame first, then `GetChild(i)` for `i` from `NumChildren() - 1` down to
/// 0, each child's subtree before the next. Natively each child is a
/// recursive call that returns at once for NULL, so a NULL child is skipped
/// and the sibling loop continues.
fn walk_visuals(
    arena: &mut ModelArena,
    frame: Option<FrameKey>,
    stage: &str,
    mut visit: impl FnMut(&mut ModelArena, FrameKey) -> Result<(), String>,
) -> Result<(), String> {
    let mut pending: Vec<(FrameKey, Option<u32>)> = Vec::new();
    if let Some(frame) = frame {
        pending.push((frame, None));
    }
    while let Some((frame, remaining)) = pending.pop() {
        let remaining = match remaining {
            Some(remaining) => remaining,
            None => {
                let kind = arena
                    .state(frame)
                    .map_err(|error| arena_error(stage, error))?
                    .kind;
                if is_visual(kind) {
                    visit(arena, frame)?;
                }
                arena
                    .links(frame)
                    .map_err(|error| arena_error(stage, error))?
                    .child_count
            }
        };
        if remaining == 0 {
            continue;
        }
        let index = remaining - 1;
        let child = arena
            .child_at(frame, index as i32)
            .map_err(|error| arena_error(stage, error))?;
        pending.push((frame, Some(index)));
        if let Some(child) = child {
            pending.push((child, None));
        }
    }
    Ok(())
}

/// GAME 0x407cd0 `C_actor::DebustizeFrame` (mafia-re c894500
/// game/actors/C_actor.cpp:1621-1632): `SetProjectorMode(SHADOW_MODE_0)` on
/// every visual of the frame's subtree, last child first. NULL returns.
pub fn debustize_frame(arena: &mut ModelArena, frame: Option<FrameKey>) -> Result<(), String> {
    walk_visuals(arena, frame, "DebustizeFrame", |arena, visual| {
        arena
            .graph
            .set_visual_projector_mode(visual, 0)
            .map(|_| ())
            .map_err(|error| arena_error("SetProjectorMode", error))
    })
}

/// GAME 0x407d10 `C_actor::NoShadowFrame` (mafia-re c894500
/// game/actors/C_actor.cpp:1634-1645): `SetShadowMode(SHADOW_MODE_0)` on
/// every visual of the frame's subtree, last child first. NULL returns.
pub fn no_shadow_frame(arena: &mut ModelArena, frame: Option<FrameKey>) -> Result<(), String> {
    walk_visuals(arena, frame, "NoShadowFrame", |arena, visual| {
        arena
            .graph
            .set_visual_shadow_mode(visual, 0)
            .map(|_| ())
            .map_err(|error| arena_error("SetShadowMode", error))
    })
}

/// The `GetDir` inlined in `C_actor::GameInit` (0x4061c2-0x40634d). With
/// `FRMFLAGS_MAT_VALID` (0x10) clear: the flag is set, the rotation is
/// normalized and the local matrix rebuilt from it, and its row 2 is
/// returned raw (the arena's `frame_local_direction` path). Otherwise row 2
/// is normalized in place of a copy, its squares summed as
/// `(z*z + x*x) + y*y` (fld/fmul/faddp at 0x40621f-0x406239; the
/// out-of-line `GetDir` and LS3DF `SetNormalized` sum `(y*y + z*z) + x*x`):
/// within `1e-8` (a binary32 constant, compared in double) of unit length
/// it stays; below `1e-8f` the first nonzero lane of x, then z, else y
/// becomes its sign (`-1` below zero, else `1`), the other lanes untouched;
/// else each lane is multiplied by `1 / sqrt(squared)`. Precision policy:
/// each operation rounds as binary32 (the game's PC24 x87 mode) through
/// [`native_precision`]; the x87 extended exponent range is not modeled.
pub(crate) fn game_init_direction(
    arena: &mut ModelArena,
    frame: FrameKey,
) -> Result<[f32; 3], String> {
    let state = arena
        .state(frame)
        .map_err(|error| arena_error("GetDir", error))?;
    if !crate::frame_transform::frm_mat_valid(state.flags) {
        return arena
            .frame_local_direction(frame)
            .map_err(|error| arena_error("GetDir", error));
    }
    Ok(game_init_normalized_direction(local_matrix_row(
        &state.local,
        2,
    )))
}

/// Row `row` (0 x axis, 1 y axis, 2 z axis or direction, 3 translation) of
/// an LS3D row-major 4x4 matrix, its first three lanes.
fn local_matrix_row(matrix: &crate::native_transform::SMatrix, row: usize) -> [f32; 3] {
    let base = row * 4;
    [
        matrix.elements[base],
        matrix.elements[base + 1],
        matrix.elements[base + 2],
    ]
}

/// The normalization half of [`game_init_direction`] over a matrix row.
pub(crate) fn game_init_normalized_direction(mut direction: [f32; 3]) -> [f32; 3] {
    use native_precision::{add, div, mul, sqrt, sub};
    let [x, y, z] = direction;
    let squared = add(add(mul(z, z), mul(x, x)), mul(y, y));
    if f64::from(sub(squared, 1.0).abs()) < f64::from(1e-8f32) {
        return direction;
    }
    if squared < 1e-8f32 {
        let axis = if x != 0.0 {
            0
        } else if z != 0.0 {
            2
        } else {
            1
        };
        direction[axis] = if direction[axis] < 0.0 { -1.0 } else { 1.0 };
        return direction;
    }
    let reciprocal = div(1.0, sqrt(squared));
    direction.map(|lane| mul(lane, reciprocal))
}

impl ActorWorld {
    /// What `C_actor::GameInit` dereferences, checked with no effect: a
    /// Ready actor and, for one with a frame, a live frame whose user data
    /// is NULL or a live actor slot (a freed slot would be read natively).
    pub fn base_game_init_admission(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.ready(actor)
            .map_err(|error| arena_error("C_actor::GameInit actor", error))?;
        if let Some(frame) = self.actors[self.index(actor).unwrap()].state.frame {
            let key = live_frame_key(arena, frame)?;
            if let Some(record) = get_frame_actor(arena, key)? {
                arena
                    .actor_data_record(record)
                    .map_err(|error| arena_error("GetFrameActor slot", error))?;
            }
        }
        Ok(())
    }

    /// GAME 0x405fa0 `C_actor::GameInit` (mafia-re c894500
    /// game/actors/C_actor.cpp:994-1061; the base body every override
    /// calls first), in binary order:
    /// - `act_state = ACTSTATE_ACTIVE` stored directly (not SetActState);
    /// - `not_saved = (type == ACTOR_ACTOR)` (+0x65);
    /// - with a frame:
    ///   - a car whose parent is not a sector: `LinkTo(primary_sector,
    ///     I3DLINK_UPDMATRIX)`, then `SetFrameSectorPos` at its world
    ///     position one metre higher (`y + 1.0f`, x and z as read);
    ///   - the frame's actor slot: one already holding an actor leaves
    ///     `frame_actor_set` (+0x64) false; otherwise it is set, a NULL
    ///     user data gets a new slot, the slot takes this actor and
    ///     `SetFrameActor` stores it;
    ///   - `saved_on`, `saved_pos`, `saved_rot`, `saved_parent`;
    ///   - but for plain actors and shots: in a sector, `SetFrameSectorPos`
    ///     at its world position; a model under another frame is linked to
    ///     the first sector above it and updated;
    ///   - `pos = GetPos()`, `dir` the inlined `GetDir`;
    /// - without a frame `pos = 0`, `dir = (0, 0, 1)`;
    /// - `dead = false`, `alive = true`, `rendered = false`;
    /// - a plain actor with a frame: `DebustizeFrame`, `NoShadowFrame`.
    ///
    /// Arena refusals after the first store keep the effects already made.
    pub fn base_game_init(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.base_game_init_admission(arena, actor)?;
        let i = self.index(actor).unwrap();
        let actor_type = self.actors[i].state.actor_type();
        // A direct store, not SetActState: no game flag.
        self.actors[i].state.store_act_state(ACTSTATE_ACTIVE);
        self.actors[i]
            .state
            .set_not_saved(actor_type == ACTOR_ACTOR);
        let frame = match self.actors[i].state.frame {
            Some(frame) => Some(live_frame_key(arena, frame)?),
            None => None,
        };
        let Some(frame) = frame else {
            self.actors[i].state.set_pos([0.0, 0.0, 0.0]);
            self.actors[i].state.set_dir([0.0, 0.0, 1.0]);
            self.finish_base_game_init(arena, actor, actor_type, None)?;
            return Ok(());
        };
        let kind_of = |arena: &ModelArena, key: FrameKey| {
            arena
                .state(key)
                .map(|state| state.kind)
                .map_err(|error| arena_error("GetType", error))
        };
        let parent_of = |arena: &ModelArena, key: FrameKey| {
            arena
                .links(key)
                .map(|links| links.parent)
                .map_err(|error| arena_error("GetParent", error))
        };
        if actor_type == ACTOR_CAR {
            if let Some(parent) = parent_of(arena, frame)? {
                if kind_of(arena, parent)? != FrameKind::Sector {
                    let primary = arena
                        .scene_primary_sector(scene)
                        .map_err(|error| arena_error("GetPrimarySector", error))?
                        .frame();
                    arena
                        .link_frame(frame, Some(primary), 1)
                        .map_err(|error| arena_error("car LinkTo(primary sector)", error))?;
                    let [x, y, z] = arena
                        .frame_world_position(frame)
                        .map_err(|error| arena_error("car GetWorldPos", error))?;
                    let raised = [x, native_precision::add(y, 1.0), z];
                    arena
                        .set_frame_sector_pos(scene, frame, raised)
                        .map_err(|error| arena_error("car SetFrameSectorPos", error))?;
                }
            }
        }
        match get_frame_actor(arena, frame)? {
            Some(record)
                if arena
                    .actor_data_record(record)
                    .map_err(|error| arena_error("GetFrameActor", error))?
                    .is_some() =>
            {
                self.actors[i].state.set_frame_actor_set(false);
            }
            existing => {
                self.actors[i].state.set_frame_actor_set(true);
                let record = match existing {
                    Some(record) => record,
                    None => {
                        let record = arena
                            .create_actor_data_record(None)
                            .map_err(|error| arena_error("new C_actor *", error))?;
                        arena
                            .set_user_data(frame, FrameUserData::ActorRecord(record))
                            .map_err(|error| arena_error("m_UserData", error))?;
                        record
                    }
                };
                arena
                    .set_actor_data_record(record, Some(actor))
                    .map_err(|error| arena_error("*p = this", error))?;
                set_frame_actor(arena, frame, Some(record))?;
            }
        }
        let state = *arena
            .state(frame)
            .map_err(|error| arena_error("saved placement", error))?;
        let on = crate::frame_transform::frame_is_on_flag(state.flags);
        let pos = local_matrix_row(&state.local, 3);
        let rot = arena
            .graph
            .frame_rotation(frame)
            .map_err(|error| arena_error("GetRot", error))?;
        let parent = parent_of(arena, frame)?;
        self.actors[i].state.saved_placement = Some(SavedFramePlacement {
            on,
            pos,
            rot,
            parent: parent.map(|parent| arena.lookup_reference(parent)),
        });
        let placed = actor_type != ACTOR_ACTOR && actor_type != ACTOR_ACTOR_SHOT;
        if placed {
            if let Some(parent) = parent {
                if kind_of(arena, parent)? == FrameKind::Sector {
                    let position = arena
                        .frame_world_position(frame)
                        .map_err(|error| arena_error("GetWorldPos", error))?;
                    arena
                        .set_frame_sector_pos(scene, frame, position)
                        .map_err(|error| arena_error("SetFrameSectorPos", error))?;
                }
            }
        }
        if placed && kind_of(arena, frame)? == FrameKind::Model {
            let parent = parent_of(arena, frame)?;
            let mut sector = parent;
            while let Some(key) = sector {
                if kind_of(arena, key)? == FrameKind::Sector {
                    break;
                }
                sector = parent_of(arena, key)?;
            }
            if let Some(sector) = sector {
                if Some(sector) != parent {
                    arena
                        .link_frame(frame, Some(sector), 1)
                        .map_err(|error| arena_error("model LinkTo(sector)", error))?;
                    arena
                        .update_frame(frame)
                        .map_err(|error| arena_error("model Update", error))?;
                }
            }
        }
        let pos = arena
            .frame_local_position(frame)
            .map_err(|error| arena_error("GetPos", error))?;
        let dir = game_init_direction(arena, frame)?;
        let i = self.index(actor).unwrap();
        self.actors[i].state.set_pos(pos);
        self.actors[i].state.set_dir(dir);
        self.finish_base_game_init(arena, actor, actor_type, Some(frame))
    }

    fn finish_base_game_init(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        actor_type: u32,
        frame: Option<FrameKey>,
    ) -> Result<(), String> {
        let i = self.index(actor).unwrap();
        let state = &mut self.actors[i].state;
        state.dead = false;
        state.alive = true;
        state.rendered = false;
        if actor_type == ACTOR_ACTOR && frame.is_some() {
            debustize_frame(arena, frame)?;
            no_shadow_frame(arena, frame)?;
        }
        Ok(())
    }

    /// GAME `0x4063e0` `C_actor::GameDone` (mafia-re c894500
    /// `game/actors/C_actor.cpp:1066-1085`): when the actor has a frame,
    /// restores `SetOn(true)`, `LinkTo(saved_parent, 0)`, `SetPos(saved_pos)`,
    /// `SetRot(saved_rot)`, `Update()`, `SetOn(saved_on)`, and if
    /// `frame_actor_set` clears the frame-actor slot (`*p = NULL;
    /// SetFrameActor(frame, p)`).
    pub fn base_game_done(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        let i = self
            .ready(actor)
            .map_err(|error| arena_error("C_actor::GameDone actor", error))?;
        let Some(frame_ref) = self.actors[i].state.frame else {
            return Ok(());
        };
        let frame = live_frame_key(arena, frame_ref)?;
        let saved = self.actors[i].state.saved_placement;
        let frame_actor_set = self.actors[i].state.frame_actor_set();
        if let Some(saved) = saved {
            arena
                .set_frame_on(frame, 1)
                .map_err(|error| arena_error("C_actor::GameDone SetOn(1)", error))?;
            let saved_parent = match saved.parent {
                Some(parent_ref) => Some(live_frame_key(arena, parent_ref)?),
                None => None,
            };
            arena
                .link_frame(frame, saved_parent, 0)
                .map_err(|error| arena_error("C_actor::GameDone LinkTo", error))?;
            arena
                .set_frame_position(frame, saved.pos)
                .map_err(|error| arena_error("C_actor::GameDone SetPos", error))?;
            arena
                .graph
                .assign_rotation(frame, saved.rot)
                .map_err(|error| arena_error("C_actor::GameDone SetRot", error))?;
            arena
                .update_frame(frame)
                .map_err(|error| arena_error("C_actor::GameDone Update", error))?;
            arena
                .set_frame_on(frame, u32::from(saved.on))
                .map_err(|error| arena_error("C_actor::GameDone SetOn(saved)", error))?;
        }
        if frame_actor_set {
            if let Some(record) = get_frame_actor(arena, frame)? {
                let current = arena
                    .actor_data_record(record)
                    .map_err(|error| arena_error("C_actor::GameDone GetFrameActor", error))?;
                if current.is_some() {
                    arena
                        .set_actor_data_record(record, None)
                        .map_err(|error| arena_error("C_actor::GameDone *p = NULL", error))?;
                    set_frame_actor(arena, frame, Some(record))?;
                }
            }
            // Game.exe 0x40649b..0x4064e1 leaves `frame_actor_set` (+0x64)
            // unchanged after clearing `*p = NULL` and `frame->user_data = NULL`.
        }
        Ok(())
    }

    /// What `C_detector::GameInit` needs beyond the base: a detector whose
    /// embedded program is present and never initialized. Natively
    /// `C_program::Init` clears and recompiles a compiled program; that
    /// re-Init is not ported, so a program that already has a runtime
    /// refuses here, with no effect.
    pub fn detector_game_init_admission(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.base_game_init_admission(arena, actor)?;
        let detector = self
            .detector(actor)
            .map_err(|error| arena_error("C_detector::GameInit", error))?;
        let program = detector
            .program()
            .ok_or("C_detector::GameInit: the embedded program is borrowed")?;
        if !program.fresh_init_admitted() {
            return Err(
                "C_detector::GameInit: C_program::Init over an already initialized program (re-Init not ported)"
                    .into(),
            );
        }
        Ok(())
    }

    /// GAME 0x432a00 `C_detector::GameInit` (mafia-re c894500
    /// game/actors/C_detector.cpp:56-73; order confirmed on the binary):
    /// - `C_actor::GameInit` ([`Self::base_game_init`]);
    /// - the program's `actor = this` (program +0x44);
    /// - `C_program::Init` (GAME 0x461580): the source compiled, with the
    ///   AI priority zeroed when no instruction results;
    /// - `not_saved = true` when the program has no instruction (a size
    ///   compare, `jae` at 0x432a31);
    /// - `DebustizeFrame(frame)`;
    /// - `signal`, `wait_for_use`, `wait_for_hit`, `dyn_colls` false, then
    ///   `colls`, `coll_matrices`, `coll_inv_matrices` NULL and
    ///   `num_colls` 0, stored without freeing.
    ///
    /// Stops after the base keep the effects already made; a failed
    /// compile leaves the program's interrupted runtime with its owner.
    /// When [`Self::permissive_original_data`] is enabled, a
    /// [`crate::original_program::RuntimeError::Compile`] error from
    /// `C_program::Init` is tolerated (matching native `void C_program::Init()`
    /// for retail script typos such as `EmptyInstruction` in `MISE05-SALIERY`,
    /// `MISE16-SALIERY`, and `TUTORIAL`): the runtime remains in
    /// `CompileInterrupted`, instruction count is treated as 0 (setting
    /// `not_saved = true`), and `GameInit` completes cleanly.
    pub fn detector_game_init<B: crate::original_program::RuntimeBackend>(
        &mut self,
        arena: &mut ModelArena,
        scene: SceneKey,
        actor: ActorReferenceId,
        effects: &mut B,
    ) -> Result<(), String> {
        self.detector_game_init_admission(arena, actor)?;
        self.base_game_init(arena, scene, actor)?;
        let permissive = self.permissive_original_data();
        let instructions = self
            .with_program_dispatch_lease(actor, ActorProgramKind::Detector, |_, program| {
                program
                    .set_owner(Some(actor))
                    .map_err(|error| arena_error("C_program actor = this", error))?;
                match program.init_fresh_runtime(effects) {
                    Ok(_) => {}
                    Err(crate::original_program::RuntimeError::Compile(_)) if permissive => {
                        // Native `C_detector::GameInit` (`0x432a00`,
                        // `game/actors/C_detector.cpp:56-73`) calls void
                        // `C_program::Init()` and continues mission boot even
                        // when a retail detector script contains a compile typo
                        // (e.g. `EmptyInstruction` in `MISE05-SALIERY`,
                        // `MISE16-SALIERY`, and `TUTORIAL`). Leave the runtime
                        // in `CompileInterrupted` so live script ticks isolate
                        // it and teardown discards it with zero leaks.
                    }
                    Err(error) => {
                        return Err(arena_error("C_program::Init", error));
                    }
                }
                Ok::<usize, String>(match program.runtime() {
                    Some(runtime)
                        if runtime.stage == crate::original_program::RuntimeStage::Ready =>
                    {
                        runtime.instructions.active().len()
                    }
                    Some(_) | None => 0,
                })
            })
            .map_err(|error| arena_error("C_detector::GameInit program", error))??;
        let i = self.index(actor).unwrap();
        if instructions < 1 {
            self.actors[i].state.set_not_saved(true);
        }
        let frame = match self.actors[i].state.frame {
            Some(frame) => Some(live_frame_key(arena, frame)?),
            None => None,
        };
        debustize_frame(arena, frame)?;
        let detector = self.actors[i]
            .detector
            .as_mut()
            .ok_or_else(|| "C_detector::GameInit: not a detector".to_string())?;
        detector.apply_game_init();
        Ok(())
    }

    /// Teardown counterpart for [`Self::detector_game_init`]: restores saved
    /// base actor frame placement via [`Self::base_game_done`], runs
    /// `C_program::Done` only when the embedded detector program is in `Ready`
    /// or `ProcessInterrupted` (skipping `done_fresh_runtime` for
    /// `CompileInterrupted`), then discards the host runtime and erases
    /// registered detector collisions. A missing grid owner leaves any
    /// reached collision storage attached for explicit cleanup.
    pub fn detector_game_done<B: crate::original_program::RuntimeBackend>(
        &mut self,
        arena: &mut ModelArena,
        actor: ActorReferenceId,
        effects: &mut B,
    ) -> Result<(), String> {
        self.base_game_done(arena, actor)?;
        self.with_program_dispatch_lease(actor, ActorProgramKind::Detector, |_, program| {
            if let Some(runtime) = program.runtime() {
                if matches!(
                    runtime.stage,
                    crate::original_program::RuntimeStage::Ready
                        | crate::original_program::RuntimeStage::ProcessInterrupted
                ) {
                    program.done_fresh_runtime(effects).map_err(|error| {
                        arena_error("C_detector::GameDone C_program::Done", error)
                    })?;
                }
                program.discard_runtime_host().map_err(|error| {
                    arena_error("C_detector::GameDone discard_runtime_host", error)
                })?;
            }
            Ok::<(), String>(())
        })
        .map_err(|error| arena_error("C_detector::GameDone program", error))??;
        // mafia-re 2a0d9f5 game/actors/C_detector.cpp:76-82. The script's
        // Done runs before removing the detector from the game's grid.
        self.detector_erase_colls(actor, effects.game_collision())?;
        let i = self.index(actor).unwrap();
        if let Some(detector) = self.actors[i].detector.as_mut() {
            detector.apply_game_init();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame_transform::I3dFrameState;

    fn frame(arena: &mut ModelArena, state: I3dFrameState) -> FrameKey {
        arena
            .insert(state, None, Vec::new(), Vec::new(), None)
            .unwrap()
    }

    #[test]
    fn game_init_direction_sums_squares_in_binary_order() {
        // (z*z + x*x) + y*y, then 1 / sqrt; the (y*y + z*z) + x*x order of
        // the out-of-line GetDir gives [3194723108, 3204745936, 3209884355].
        let row = [-1063.0 / 1024.0, -2392.0 / 1024.0, -3807.0 / 1024.0];
        assert_eq!(
            game_init_normalized_direction(row).map(f32::to_bits),
            [3194723106, 3204745935, 3209884353]
        );
        assert_eq!(
            game_init_normalized_direction([3.0, 0.0, 4.0]).map(f32::to_bits),
            [1058642330, 0, 1061997773]
        );
        // Unit length within 1e-8 stays as read.
        assert_eq!(
            game_init_normalized_direction([0.0, -1.0, 0.0]),
            [0.0, -1.0, 0.0]
        );
    }

    #[test]
    fn game_init_direction_below_epsilon_takes_the_first_nonzero_axis_sign() {
        // x first, then z, else y; only that lane changes.
        assert_eq!(
            game_init_normalized_direction([-1e-6, 2e-6, 3e-6]),
            [-1.0, 2e-6, 3e-6]
        );
        assert_eq!(
            game_init_normalized_direction([0.0, 2e-6, 3e-6]),
            [0.0, 2e-6, 1.0]
        );
        assert_eq!(
            game_init_normalized_direction([0.0, -2e-6, 0.0]),
            [0.0, -1.0, 0.0]
        );
        // All zero: y becomes +1 (`0 < 0` is false).
        assert_eq!(
            game_init_normalized_direction([0.0, 0.0, 0.0]),
            [0.0, 1.0, 0.0]
        );
    }

    #[test]
    fn frame_walks_visit_visuals_last_child_first() {
        let mut arena = ModelArena::default();
        let root = frame(&mut arena, I3dFrameState::mesh());
        let first = frame(&mut arena, I3dFrameState::mesh());
        let nested = frame(&mut arena, I3dFrameState::mesh());
        let dummy = frame(&mut arena, I3dFrameState::dummy());
        let under_dummy = frame(&mut arena, I3dFrameState::mesh());
        arena.graph.link_to(first, Some(root)).unwrap();
        arena.graph.link_to(nested, Some(first)).unwrap();
        arena.graph.link_to(dummy, Some(root)).unwrap();
        arena.graph.link_to(under_dummy, Some(dummy)).unwrap();
        // A newly linked child takes index 0.
        assert_eq!(arena.child_at(root, 0).unwrap(), Some(dummy));
        assert_eq!(arena.child_at(root, 1).unwrap(), Some(first));
        let mut visited = Vec::new();
        walk_visuals(&mut arena, Some(root), "walk", |_, key| {
            visited.push(key);
            Ok(())
        })
        .unwrap();
        // GetChild(1) before GetChild(0); the dummy is walked through but
        // not visited.
        assert_eq!(visited, vec![root, first, nested, under_dummy]);

        for key in [root, first, nested, dummy, under_dummy] {
            arena.graph.set_visual_projector_mode(key, 2).unwrap();
            arena.graph.set_visual_shadow_mode(key, 2).unwrap();
        }
        debustize_frame(&mut arena, Some(root)).unwrap();
        for key in [root, first, nested, under_dummy] {
            assert_eq!(arena.state(key).unwrap().visual_flags & 0x6600, 0x0600);
        }
        no_shadow_frame(&mut arena, Some(first)).unwrap();
        assert_eq!(arena.state(first).unwrap().visual_flags & 0x6600, 0);
        assert_eq!(arena.state(nested).unwrap().visual_flags & 0x6600, 0);
        assert_eq!(arena.state(root).unwrap().visual_flags & 0x6600, 0x0600);
        assert_eq!(arena.state(dummy).unwrap().visual_flags & 0x6600, 0x6600);
        // NULL returns.
        debustize_frame(&mut arena, None).unwrap();
        no_shadow_frame(&mut arena, None).unwrap();
    }

    #[test]
    fn set_frame_actor_frees_the_replaced_slot_and_an_empty_one() {
        let mut arena = ModelArena::default();
        let key = arena.create_dummy_frame().unwrap();
        let actor = ActorReferenceId::from_existing(7);
        assert_eq!(get_frame_actor(&arena, key), Ok(None));
        let first = arena.create_actor_data_record(Some(actor)).unwrap();
        set_frame_actor(&mut arena, key, Some(first)).unwrap();
        assert_eq!(get_frame_actor(&arena, key), Ok(Some(first)));
        // The same slot again frees nothing.
        set_frame_actor(&mut arena, key, Some(first)).unwrap();
        assert_eq!(arena.actor_data_record(first), Ok(Some(actor)));
        let second = arena.create_actor_data_record(Some(actor)).unwrap();
        set_frame_actor(&mut arena, key, Some(second)).unwrap();
        assert!(arena.actor_data_record(first).is_err());
        assert_eq!(get_frame_actor(&arena, key), Ok(Some(second)));
        // A slot pointing to no actor is freed and replaced by NULL.
        let empty = arena.create_actor_data_record(None).unwrap();
        set_frame_actor(&mut arena, key, Some(empty)).unwrap();
        assert!(arena.actor_data_record(second).is_err());
        assert!(arena.actor_data_record(empty).is_err());
        assert_eq!(get_frame_actor(&arena, key), Ok(None));
        assert_eq!(arena.live_actor_data_record_count(), 0);
        // User data that is not an actor slot refuses.
        arena
            .set_user_data(key, FrameUserData::ExternalRecord(0x40))
            .unwrap();
        assert!(get_frame_actor(&arena, key).is_err());
        assert!(set_frame_actor(&mut arena, key, None).is_err());
    }
}
