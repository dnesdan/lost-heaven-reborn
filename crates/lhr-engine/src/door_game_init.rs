//! `C_door::GameInit` and the part of `C_door::SetState` it reaches, over the
//! live actor world, the model arena, the session's collision owner
//! (`gifCollision`) and its `C_using_object`, with the host release of what
//! `GameInit` made.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! - `C_door::GameInit` GAME 0x439eb0 (mafia-re c894500
//!   game/actors/C_door.cpp:205-388, 85.92%; read on the binary with
//!   llvm-objdump 0x439eb0-0x43ad50 and REA read_bytes
//!   ev_324477e1b908af207269eb17bf7059730ffde18d6c36500a9feb2aea70a9cd97:
//!   `C_actor::GameInit` (0x405fa0, called once, at 0x439fa4) runs after
//!   the child-door loop and after the master test at 0x439f82, whose
//!   `je 0x43ad46` is the epilogue);
//! - `C_door::SetState` GAME 0x439610 (mafia-re c894500
//!   game/actors/C_door.cpp:88-146; REA procedure_assembly
//!   ev_81aec78afaa2757441d85a78fc2b28b47b832ac5cb012a2096a69fff8297592e);
//! - the inline `TurnFrame` (mafia-re c894500 game/actors/C_door.h:133-156)
//!   as GameInit's copy spells it (0x43aa3d-0x43ad2a).
//!
//! The binary's spellings this port follows where the reference's source
//! reads differently: the child loop stops at the first door child (as the
//! source's `break`); `old_parent` stays `saved_parent` when that frame is a
//! door's; the reverse turning axis is stored as (-0, -1, -0); the normal's
//! flip multiplies each lane by -1.0f; the normal's and the turning axis'
//! rotation and the using object's placement use the imported
//! `S_vector::operator*=` (LS3DF 0x2e920) association, while the bounding
//! sphere's centre goes through `operator*(S_vector, S_matrix)` (LS3DF
//! 0x2e980); the turn is `rot * q` (`cross = rot.v x q.v`, the dot at GAME
//! 0x407570 with `this = rot.v`); the using object's `Magnitude` is the
//! inline one (squares summed z, y, x; a square below 1e-8f is 0 and one
//! within 1e-8 of 1 is 1); `open_away` compares the unspilled x87
//! `AngleTo` result with PI/2f (`fcomp dword [0x623490]` at GAME
//! 0x4398e2).
use super::game_init::live_frame_key;
use super::*;
use crate::door_actor::{
    DoorLink, DoorMotionState, DoorState, DOORF_IN_GAMEINIT, DOORF_LOCKED, DOORF_NO_COLL,
    DOORF_NO_USE, DOORF_REVERSE, DOORF_SILENT, DOORF_USING,
};
use crate::frame_transform::FrameKey;
use crate::game_collision::{DynamicCollisionMatrix, GameCollision, DYNCOLLF_BOX, DYNCOLL_OBB};
use crate::model_loading::ModelArena;
use crate::native_precision::{add, mul, sqrt, sub};
use crate::native_transform::{SMatrix, SQuat};
use crate::scene_ownership::SceneKey;
use crate::using_object::{
    UsingObjectEntry, UsingObjectId, UsingObjects, GAMEITEM_SPECIAL_ACTION,
    USING_ACTION_CLOSE_DOOR, USING_ACTION_OPEN_DOOR,
};

#[path = "door_game_init/motion.rs"]
mod motion;
pub(crate) use motion::{DoorMotionHost, DoorSound};

/// The owners `C_door::GameInit` and `SetState` reach beyond the actor
/// world: the frames, the mission Scene, `gifCollision`, the game's
/// `C_using_object` (+0x29ec), `GetPlayer()` (+0xe4), `IsInitialized()`
/// (+0x40) and the game's act-state flag.
pub struct DoorGameInitOwners<'a> {
    pub arena: &'a mut ModelArena,
    pub scene: SceneKey,
    pub collision: &'a mut GameCollision,
    pub using_object: &'a mut UsingObjects,
    pub player: Option<ActorReferenceId>,
    pub initialized: bool,
    pub act_state_changed: &'a mut bool,
}

/// Which way one `C_door::GameInit` call went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorGameInitPath {
    /// `DOORF_IN_GAMEINIT` was set: returned at once.
    AlreadyDone,
    /// The frame's parent is a door not in its own GameInit: returned
    /// after the prefix (the master's GameInit runs this one again).
    DeferredToMaster,
    /// The whole body, with no master.
    Full,
    /// The whole body as the linked door of the master running it.
    Slave,
}

/// One `C_door::GameInit` call, in call order (a master's recursion into
/// its linked door precedes the master's own entry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorGameInitCall {
    pub door: ActorReferenceId,
    pub path: DoorGameInitPath,
    /// 0 for the call the caller made, 1 for its recursion, and so on.
    pub depth: u32,
}

fn arena_error(stage: &str, error: impl std::fmt::Debug) -> String {
    format!("{stage}: {error:?}")
}

/// `S_vector::operator*=(const S_matrix &)` (LS3DF 0x2e920): x is
/// `((m8 z + m4 y) + m0 x) + m12`, y and z `((m[8+a] z + m[a] x) + m[4+a] y)
/// + m[12+a]`, in binary32.
pub(crate) fn vector_times_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    let [x, y, z] = v;
    let lane = |a: usize| {
        add(
            add(add(mul(e[8 + a], z), mul(e[a], x)), mul(e[4 + a], y)),
            e[12 + a],
        )
    };
    [
        add(add(add(mul(e[8], z), mul(e[4], y)), mul(e[0], x)), e[12]),
        lane(1),
        lane(2),
    ]
}

/// The world matrix with its translation row stored as 0.0f (the rotation
/// the normal and the turning axis are carried by).
pub(crate) fn without_translation(world: &SMatrix) -> SMatrix {
    let mut m = *world;
    m.elements[12] = 0.0;
    m.elements[13] = 0.0;
    m.elements[14] = 0.0;
    m
}

/// The collision sphere's radius: the largest world scale lane (`y > z ?
/// y : z`, then `x > that ? x : that`, strict, so NaN takes the later
/// operand) times the hierarchy sphere's radius.
pub(crate) fn door_sphere_radius(scale: [f32; 3], radius: f32) -> f32 {
    let [x, y, z] = scale;
    let yz = if y > z { y } else { z };
    let largest = if x > yz { x } else { yz };
    mul(largest, radius)
}

fn leaf_world_normal(arena: &mut ModelArena, frame: FrameKey) -> Result<[f32; 3], String> {
    let bbox = arena
        .hr_bound_volume(frame)
        .map_err(|error| arena_error("GetHRBoundVolume", error))?
        .bbox;
    let world = arena
        .world_matrix(frame)
        .map_err(|error| arena_error("GetMatrix", error))?;
    Ok(vector_times_matrix(
        door_local_normal(bbox),
        &without_translation(&world),
    ))
}

/// The normal before the frame's rotation: across the leaf's thinner
/// horizontal side of the box, flipped toward the side the box lies on.
pub(crate) fn door_local_normal(bbox: [[f32; 3]; 2]) -> [f32; 3] {
    let [min, max] = bbox;
    let ext_x = sub(max[0], min[0]);
    let ext_z = sub(max[2], min[2]);
    let (normal, flip) = if ext_x > ext_z {
        ([0.0, 0.0, 1.0], min[0].abs() > max[0].abs())
    } else {
        ([1.0, 0.0, 0.0], min[2].abs() < max[2].abs())
    };
    if flip {
        normal.map(|lane: f32| mul(lane, -1.0))
    } else {
        normal
    }
}

/// `leaf_end` and the leaf's far edge: the box side farthest from the
/// hinge along x or z (min x, max x, min z, max z, each taking over only
/// when strictly farther), and the point 0.4f beyond it.
pub(crate) fn door_leaf_edge(bbox: [[f32; 3]; 2]) -> ([f32; 3], [f32; 3]) {
    let [min, max] = bbox;
    let beyond = f32::from_bits(0x3ecc_cccd);
    let mut reach = min[0].abs();
    let mut leaf_end = [sub(min[0], beyond), 0.0, 0.0];
    let mut edge = [min[0], 0.0, 0.0];
    if max[0].abs() > reach {
        reach = max[0].abs();
        leaf_end = [add(max[0], beyond), 0.0, 0.0];
        edge = [max[0], 0.0, 0.0];
    }
    if min[2].abs() > reach {
        reach = min[2].abs();
        leaf_end = [0.0, 0.0, sub(min[2], beyond)];
        edge = [0.0, 0.0, min[2]];
    }
    if max[2].abs() > reach {
        leaf_end = [0.0, 0.0, add(max[2], beyond)];
        edge = [0.0, 0.0, max[2]];
    }
    (leaf_end, edge)
}

/// The inline `S_vector::Magnitude` GameInit's using object reads: the
/// squares summed z, y, x; a square whose bits compare below 1e-8f's
/// (0x322bcc77) is 0, one within 1e-8 (the double) of 1.0 is 1, else the
/// square root.
pub(crate) fn inline_magnitude(v: [f32; 3]) -> f32 {
    let [x, y, z] = v;
    let square = add(add(mul(z, z), mul(y, y)), mul(x, x));
    if (square.to_bits() as i32) < 0x322b_cc77 {
        return 0.0;
    }
    if f64::from(sub(square, 1.0).abs()) < 9.999_999_939_225_29e-9 {
        return 1.0;
    }
    sqrt(square)
}

/// The using object's `radius_sq`: `|edge| + .15f` with a linked door,
/// else `|edge| * .5f + .15f`, at least .75f (strict compare).
pub(crate) fn door_using_radius(edge: [f32; 3], linked: bool) -> f32 {
    let magnitude = inline_magnitude(edge);
    let reach = if linked {
        magnitude
    } else {
        mul(magnitude, 0.5)
    };
    let radius = add(reach, f32::from_bits(0x3e19_999a));
    let floor = f32::from_bits(0x3f40_0000);
    if radius > floor {
        radius
    } else {
        floor
    }
}

fn census_link(link: DoorLink) -> Result<Option<ActorReferenceId>, u32> {
    match link {
        DoorLink::Allocation(word) => Err(word),
        DoorLink::Door(door) => Ok(door),
    }
}

/// A door loaded open is turned by `max_angle` (`TurnFrame`'s
/// `S_quat::Make(axis, angle)`); refuse with no effect when the host's
/// `Make` cannot take that angle (the availability domain of
/// [`SQuat::try_make_axis_angle_reduced`], the same original entry with
/// the widest host domain; the narrower [-2, 2] one would stop
/// `ActorsGameInit` after the door's `DynInsert` and `AddObject`). The axis
/// is a rotated unit vector, so the angle decides.
pub(crate) fn door_open_angle_admission(door: &DoorState) -> Result<(), String> {
    if door.open == 0 {
        return Ok(());
    }
    SQuat::try_make_axis_angle_reduced([0.0, 1.0, 0.0], door.max_angle)
        .map(|_| ())
        .map_err(|error| {
            format!(
                "C_door::GameInit: max_angle {} (bits {:#010x}) is outside S_quat::Make's host domain: {error:?}",
                door.max_angle,
                door.max_angle.to_bits()
            )
        })
}

/// SetState's `open_away` side: `normal.AngleTo(away)` (LS3DF 0x2e7a0,
/// which tail-calls `acos`) compared on the x87 stack, unspilled, with
/// PI/2f (`fcomp dword [0x623490]` at GAME 0x4398e2): greater is the
/// reverse side.
pub(crate) fn door_side_is_reverse(normal: [f32; 3], away: [f32; 3]) -> Result<bool, String> {
    let ordering = crate::native_transform::try_retained_vector_angle(normal, away)
        .and_then(|angle| angle.compare(f32::from_bits(0x3fc9_0fdb)))
        .map_err(|error| arena_error("S_vector::AngleTo", error))?;
    Ok(ordering == std::cmp::Ordering::Greater)
}

/// TurnFrame's axis before the rotation: (0, 1, 0), or with `reverse`
/// (+0x11e) the stored (-0, -1, -0).
pub(crate) fn door_turn_axis(reverse: u8) -> [f32; 3] {
    if reverse != 0 {
        [-0.0, -1.0, -0.0]
    } else {
        [0.0, 1.0, 0.0]
    }
}

impl ActorWorld {
    fn door_ref(&self, actor: ActorReferenceId) -> Result<&DoorState, String> {
        let i = self
            .index(actor)
            .map_err(|error| arena_error("C_door actor", error))?;
        if self.actors[i].state.vtable != ActorVtable::Door {
            return Err("C_door: the actor is not a door".into());
        }
        self.actors[i]
            .door
            .as_ref()
            .ok_or_else(|| "C_door: the actor is not a door".into())
    }

    fn door_mut(&mut self, actor: ActorReferenceId) -> Result<&mut DoorState, String> {
        self.door_ref(actor)?;
        let i = self.index(actor).unwrap();
        Ok(self.actors[i].door.as_mut().unwrap())
    }

    fn door_frame_key(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
    ) -> Result<FrameKey, String> {
        self.door_ref(actor)?;
        let frame = self.actors[self.index(actor).unwrap()]
            .state
            .frame
            .ok_or("C_door: no frame (natively dereferenced)")?;
        live_frame_key(arena, frame)
    }

    /// The door whose actor a frame's user data holds (`GetFrameActor`,
    /// then `(*p)->GetType() == ACTOR_DOOR`), `None` for a NULL slot, a
    /// slot naming no actor or another type. A slot naming a dead actor, or
    /// an `ACTOR_DOOR` type word on an actor with no door state, refuses.
    pub(crate) fn frame_door(
        &self,
        arena: &ModelArena,
        frame: FrameKey,
    ) -> Result<Option<ActorReferenceId>, String> {
        let Some(record) = get_frame_actor(arena, frame)? else {
            return Ok(None);
        };
        let Some(actor) = arena
            .actor_data_record(record)
            .map_err(|error| arena_error("GetFrameActor slot", error))?
        else {
            return Ok(None);
        };
        let i = self
            .index(actor)
            .map_err(|error| arena_error("GetFrameActor actor", error))?;
        if self.actors[i].state.actor_type() != crate::door_actor::ACTOR_DOOR {
            return Ok(None);
        }
        self.door_ref(actor)
            .map_err(|error| format!("ACTOR_DOOR type word: {error}"))?;
        Ok(Some(actor))
    }

    /// What one door's `GameInit` dereferences or this port cannot repeat,
    /// checked with no effect: the base admission, a door with a live frame
    /// (`NumChildren` reads it unconditionally), links `ResetLinks` stored
    /// (an allocation word is never followed), a door loaded open whose
    /// `max_angle` `S_quat::Make` (LS3DF 0x2ee00) takes in this host's
    /// availability domain (`TurnFrame` turns it by that angle), and,
    /// unless `DOORF_IN_GAMEINIT` already returns at once, a collision
    /// object in no cell and a using object not listed (a second whole
    /// GameInit is not ported). Strict admission also refuses an open slave whose
    /// `SetState(OPENING, player, 1, 1)` would reach an unlocked
    /// `open_away` master before that master's `GameInit` stored its
    /// `normal`: natively `AngleTo` then reads the master's leftover
    /// allocation memory as the normal and continues; this port has no such
    /// value, and refusing here keeps the step free of effects. In the
    /// interactive host we can measure the current leaf instead.
    pub fn door_game_init_admission(
        &self,
        arena: &ModelArena,
        actor: ActorReferenceId,
        player: Option<ActorReferenceId>,
    ) -> Result<(), String> {
        self.base_game_init_admission(arena, actor)?;
        let frame = self.door_frame_key(arena, actor)?;
        let door = self.door_ref(actor)?;
        door.linked.door()?;
        door.master.door()?;
        door_open_angle_admission(door)?;
        if !self.permissive_original_data()
            && door.flags & DOORF_IN_GAMEINIT == 0
            && door.open != 0
            && player.is_some()
        {
            let parent = arena
                .links(frame)
                .map_err(|error| arena_error("GetParent", error))?
                .parent;
            if let Some(parent) = parent {
                if let Some(master) = self.frame_door(arena, parent)? {
                    let master = self.door_ref(master)?;
                    if master.locked == 0 && master.open_away != 0 && !master.normal_known {
                        return Err(
                            "C_door::GameInit: an open slave's SetState would reach its open_away master before the master's normal is stored (natively the master's leftover allocation memory is read as the normal)"
                                .into(),
                        );
                    }
                }
            }
        }
        if door.flags & DOORF_IN_GAMEINIT == 0 && door.holds_game_init_state() {
            return Err(
                "C_door::GameInit over a door still in the dynamic grid or the using list (a second GameInit is not ported)"
                    .into(),
            );
        }
        Ok(())
    }

    /// GAME 0x439eb0 `C_door::GameInit`, in binary order:
    /// - with `DOORF_IN_GAMEINIT` set, return;
    /// - `lock_sound_time = 0`, `DebustizeFrame(frame)`, a passive door
    ///   `DOORF_NO_COLL | DOORF_NO_USE`;
    /// - the frame's children from the last: the first whose actor is a
    ///   door gets `GameInit` (this one flagged `DOORF_IN_GAMEINIT` around
    ///   the call) and becomes `linked`, this one its `master`;
    /// - a parent frame whose actor is a door becomes `master`; unless that
    ///   door is in its GameInit, return; otherwise this is its slave
    ///   (`DOORF_NO_USE | DOORF_SILENT`);
    /// - `C_actor::GameInit`;
    /// - a door whose saved parent is not a door's but whose grandparent is:
    ///   the saved placement restored (`SetPos` unless locked, `SetRot`
    ///   normalized, `Update`) and relinked to the saved parent; then the
    ///   omni sector (`LinkTo(omni, I3DLINK_UPDMATRIX)`), else unless just
    ///   restored the primary sector and `SetFrameSectorPos` at the world
    ///   position; a slave relinked to its master frame's parent, the
    ///   master frame updated;
    /// - `DOORF_LOCKED` and `DOORF_REVERSE` from `locked` and `reverse`;
    ///   `rot` the world rotation;
    /// - `coll` cleared and set (an oriented box around the frame's
    ///   hierarchy volume, the sphere scaled by the largest world scale lane
    ///   and carried by the world matrix, `DYNCOLLF_BOX`, the world and
    ///   `inv_matrix` live), `DynInsert` unless `DOORF_NO_COLL`;
    /// - `normal` (see [`door_local_normal`]) rotated by the world matrix;
    /// - `open`: `SetState(STATE_OPENING, GetPlayer(), true, true)`, then
    ///   `STATE_OPEN` at `max_angle`; else `STATE_CLOSED` at 0;
    /// - `leaf_end` (see [`door_leaf_edge`]); unless `DOORF_NO_USE` the
    ///   using object (between the two leaves with a linked door, else at the
    ///   edge's middle; the radius of [`door_using_radius`]; the open or
    ///   close action) is added (`AddObject`), `DOORF_USING`;
    /// - `TurnFrame`, `SetActState(ACTSTATE_INACTIVE)` (raising the game's
    ///   act-state flag when it stores), `DOORF_IN_GAMEINIT`.
    ///
    /// `calls` receives each call, recursion included. A refusal after the
    /// first store keeps the effects made.
    pub fn door_game_init(
        &mut self,
        owners: &mut DoorGameInitOwners<'_>,
        actor: ActorReferenceId,
        calls: &mut Vec<DoorGameInitCall>,
    ) -> Result<(), String> {
        self.door_game_init_depth(owners, actor, 0, calls)
    }

    fn door_game_init_depth(
        &mut self,
        owners: &mut DoorGameInitOwners<'_>,
        actor: ActorReferenceId,
        depth: u32,
        calls: &mut Vec<DoorGameInitCall>,
    ) -> Result<(), String> {
        let call = |path| DoorGameInitCall {
            door: actor,
            path,
            depth,
        };
        if self.door_ref(actor)?.flags & DOORF_IN_GAMEINIT != 0 {
            calls.push(call(DoorGameInitPath::AlreadyDone));
            return Ok(());
        }
        self.door_game_init_admission(owners.arena, actor, owners.player)?;
        let frame = self.door_frame_key(owners.arena, actor)?;
        self.door_mut(actor)?.lock_sound_time = 0;
        debustize_frame(owners.arena, Some(frame))?;
        if self.door_ref(actor)?.passive != 0 {
            self.door_mut(actor)?.flags |= DOORF_NO_COLL | DOORF_NO_USE;
        }
        let children = owners
            .arena
            .links(frame)
            .map_err(|error| arena_error("NumChildren", error))?
            .child_count;
        for index in (0..children).rev() {
            let child = owners
                .arena
                .child_at(frame, index as i32)
                .map_err(|error| arena_error("GetChild", error))?
                .ok_or("GetChild: NULL child below NumChildren")?;
            let Some(linked) = self.frame_door(owners.arena, child)? else {
                continue;
            };
            self.door_mut(actor)?.flags |= DOORF_IN_GAMEINIT;
            self.door_game_init_depth(owners, linked, depth + 1, calls)?;
            self.door_mut(actor)?.flags &= !DOORF_IN_GAMEINIT;
            self.door_mut(actor)?.linked = DoorLink::Door(Some(linked));
            self.door_mut(linked)?.master = DoorLink::Door(Some(actor));
            break;
        }
        let mut slave = false;
        let parent = owners
            .arena
            .links(frame)
            .map_err(|error| arena_error("GetParent", error))?
            .parent;
        if let Some(parent) = parent {
            if let Some(master) = self.frame_door(owners.arena, parent)? {
                self.door_mut(actor)?.master = DoorLink::Door(Some(master));
                if self.door_ref(master)?.flags & DOORF_IN_GAMEINIT == 0 {
                    calls.push(call(DoorGameInitPath::DeferredToMaster));
                    return Ok(());
                }
                slave = true;
                self.door_mut(actor)?.flags |= DOORF_NO_USE | DOORF_SILENT;
            }
        }
        self.base_game_init(owners.arena, owners.scene, actor)?;
        self.door_relink(owners, actor, frame, slave)?;
        let door = self.door_mut(actor)?;
        if door.locked != 0 {
            door.flags |= DOORF_LOCKED;
        }
        if door.reverse != 0 {
            door.flags |= DOORF_REVERSE;
        }
        let rot = owners
            .arena
            .graph
            .frame_world_rotation(frame)
            .map_err(|error| arena_error("GetWorldRot", error))?;
        self.door_mut(actor)?.rot = rot;
        self.door_collision(owners, actor, frame)?;
        let normal = leaf_world_normal(owners.arena, frame)?;
        let door = self.door_mut(actor)?;
        door.normal = normal;
        door.normal_known = true;
        if door.open != 0 {
            let player = owners.player;
            self.door_set_state(owners, actor, DoorMotionState::Opening, player, true, true)?;
            let door = self.door_mut(actor)?;
            door.state = DoorMotionState::Open as u32;
            door.angle = door.max_angle;
        } else {
            let door = self.door_mut(actor)?;
            door.state = DoorMotionState::Closed as u32;
            door.angle = 0.0;
        }
        let bbox = owners
            .arena
            .hr_bound_volume(frame)
            .map_err(|error| arena_error("GetHRBoundVolume", error))?
            .bbox;
        let (leaf_end, edge) = door_leaf_edge(bbox);
        self.door_mut(actor)?.leaf_end = leaf_end;
        if self.door_ref(actor)?.flags & DOORF_NO_USE == 0 {
            self.door_using_object(owners, actor, frame, edge)?;
        }
        self.door_turn_frame(owners.arena, owners.collision, actor, frame)?;
        self.set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(owners.act_state_changed))
            .map_err(|error| arena_error("SetActState", error))?;
        self.door_mut(actor)?.flags |= DOORF_IN_GAMEINIT;
        calls.push(call(if slave {
            DoorGameInitPath::Slave
        } else {
            DoorGameInitPath::Full
        }));
        Ok(())
    }

    /// The frame's links after `C_actor::GameInit` (see
    /// [`Self::door_game_init`]).
    fn door_relink(
        &mut self,
        owners: &mut DoorGameInitOwners<'_>,
        actor: ActorReferenceId,
        frame: FrameKey,
        slave: bool,
    ) -> Result<(), String> {
        let arena = &mut *owners.arena;
        let i = self.index(actor).unwrap();
        let saved = self.actors[i]
            .state
            .saved_placement
            .ok_or("C_door::GameInit: C_actor::GameInit left no saved placement")?;
        let saved_parent = match saved.parent {
            Some(parent) => Some(live_frame_key(arena, parent)?),
            None => None,
        };
        let mut in_sector = true;
        let mut old_parent = saved_parent;
        if let Some(parent) = saved_parent {
            if self.frame_door(arena, parent)?.is_none() {
                old_parent = arena
                    .links(parent)
                    .map_err(|error| arena_error("GetParent", error))?
                    .parent;
                if let Some(grandparent) = old_parent {
                    if self.frame_door(arena, grandparent)?.is_some() {
                        in_sector = false;
                        let [x, y, z] = saved.pos;
                        arena
                            .graph
                            .set_frame_position_xyz(frame, x, y, z)
                            .map_err(|error| arena_error("SetPos", error))?;
                        arena
                            .graph
                            .assign_rotation(frame, saved.rot)
                            .map_err(|error| arena_error("SetRot", error))?;
                        arena
                            .update_frame(frame)
                            .map_err(|error| arena_error("Update", error))?;
                        arena
                            .link_frame(frame, Some(parent), 0)
                            .map_err(|error| arena_error("LinkTo(saved_parent)", error))?;
                    }
                }
            }
        }
        if self.door_ref(actor)?.in_omni_sector != 0 {
            let omni = arena
                .scene_omni_sector(owners.scene)
                .map_err(|error| arena_error("omni_sector", error))?
                .frame();
            arena
                .link_frame(frame, Some(omni), 1)
                .map_err(|error| arena_error("LinkTo(omni sector)", error))?;
        } else if in_sector {
            let primary = arena
                .scene_primary_sector(owners.scene)
                .map_err(|error| arena_error("GetPrimarySector", error))?
                .frame();
            arena
                .link_frame(frame, Some(primary), 1)
                .map_err(|error| arena_error("LinkTo(primary sector)", error))?;
            let position = arena
                .frame_world_position(frame)
                .map_err(|error| arena_error("GetWorldPos", error))?;
            arena
                .set_frame_sector_pos(owners.scene, frame, position)
                .map_err(|error| arena_error("SetFrameSectorPos", error))?;
        }
        if slave {
            let master_frame = old_parent.ok_or("slave door with no saved parent")?;
            let above = arena
                .links(master_frame)
                .map_err(|error| arena_error("GetParent", error))?
                .parent;
            arena
                .link_frame(frame, above, 1)
                .map_err(|error| arena_error("slave LinkTo", error))?;
            arena
                .update_frame(master_frame)
                .map_err(|error| arena_error("master frame Update", error))?;
        }
        Ok(())
    }

    /// `coll` and `inv_matrix` (see [`Self::door_game_init`]).
    fn door_collision(
        &mut self,
        owners: &mut DoorGameInitOwners<'_>,
        actor: ActorReferenceId,
        frame: FrameKey,
    ) -> Result<(), String> {
        let arena = &mut *owners.arena;
        let reference = arena.lookup_reference(frame);
        let bounds = arena
            .hr_bound_volume(frame)
            .map_err(|error| arena_error("GetHRBoundVolume", error))?;
        let scale = arena
            .graph
            .frame_world_scale(frame)
            .map_err(|error| arena_error("GetWorldScale", error))?;
        let world = arena
            .world_matrix(frame)
            .map_err(|error| arena_error("GetMatrix", error))?;
        let center = world
            .try_transform_point(bounds.center)
            .map_err(|error| arena_error("bsphere.pos * GetMatrix()", error))?;
        let (inverse, _) = world
            .inverse()
            .map_err(|error| arena_error("S_matrix::Inverse", error))?;
        let door = self.door_mut(actor)?;
        let coll = &mut door.coll;
        coll.clear();
        coll.kind = DYNCOLL_OBB;
        coll.frame = Some(reference);
        coll.owner = Some(actor);
        coll.bbox = bounds.bbox;
        coll.sphere_radius = door_sphere_radius(scale, bounds.radius);
        coll.sphere_pos = center;
        coll.flags = DYNCOLLF_BOX;
        coll.matrix = Some(DynamicCollisionMatrix::FrameWorld(reference));
        door.inv_matrix = inverse;
        door.coll.inv_matrix = Some(DynamicCollisionMatrix::DoorInvMatrix(actor));
        if door.flags & DOORF_NO_COLL == 0 {
            owners
                .collision
                .dyn_insert(&mut door.coll)
                .map_err(|error| arena_error("DynInsert", error))?;
        }
        Ok(())
    }

    /// The using object and its `AddObject` (see [`Self::door_game_init`]).
    fn door_using_object(
        &mut self,
        owners: &mut DoorGameInitOwners<'_>,
        actor: ActorReferenceId,
        frame: FrameKey,
        edge: [f32; 3],
    ) -> Result<(), String> {
        let arena = &mut *owners.arena;
        let linked = self.door_ref(actor)?.linked.door()?;
        let (pos, radius) = match linked {
            Some(linked) => {
                let own = arena
                    .frame_world_position(frame)
                    .map_err(|error| arena_error("GetWorldPos", error))?;
                let other_frame = self.door_frame_key(arena, linked)?;
                let other = arena
                    .frame_world_position(other_frame)
                    .map_err(|error| arena_error("linked GetWorldPos", error))?;
                (
                    [0, 1, 2].map(|lane| mul(add(own[lane], other[lane]), 0.5)),
                    door_using_radius(edge, true),
                )
            }
            None => {
                let world = arena
                    .world_matrix(frame)
                    .map_err(|error| arena_error("GetMatrix", error))?;
                (
                    vector_times_matrix(edge.map(|lane| mul(lane, 0.5)), &world),
                    door_using_radius(edge, false),
                )
            }
        };
        let door = self.door_mut(actor)?;
        let object = UsingObjectId::Door(actor);
        let using = &mut door.using_object;
        using.pos = pos;
        using.radius_sq = radius;
        using.matrix = None;
        using.flags = 0;
        using.frame = None;
        using.actor = Some(actor);
        using.item.id = GAMEITEM_SPECIAL_ACTION;
        using.item.ammo_loaded = if door.state != DoorMotionState::Open as u32 {
            USING_ACTION_OPEN_DOOR
        } else {
            USING_ACTION_CLOSE_DOOR
        };
        using.item.using_object = Some(object);
        owners.using_object.add_object(UsingObjectEntry {
            object,
            flags: 0,
            frame: None,
        });
        door.using_listed = true;
        door.flags |= DOORF_USING;
        Ok(())
    }

    /// The inline `C_door::TurnFrame` as GameInit's copy spells it: the
    /// axis rotated by the world matrix without translation,
    /// `q = Make(axis, angle)` (LS3DF 0x2ee00), the product `rot * q` as
    /// GAME 0x43aae1-0x43abe5 spells it (`rot.w * q.w - rot.v.Dot(q.v)`,
    /// vector `(rot.v * q.w + q.v * rot.w) + rot.v x q.v`, which is
    /// [`SQuat::compose`] with `rot` on the left),
    /// `SetRot` (normalized) and `Update`; unless `DOORF_NO_COLL`,
    /// `inv_matrix` the new world's inverse and the sphere moved, then
    /// `DynUpdate`.
    pub(crate) fn door_turn_frame(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
        frame: FrameKey,
    ) -> Result<(), String> {
        let door = self.door_ref(actor)?;
        let (reverse, angle, rot) = (door.reverse, door.angle, door.rot);
        let world = arena
            .world_matrix(frame)
            .map_err(|error| arena_error("GetMatrix", error))?;
        let axis = vector_times_matrix(door_turn_axis(reverse), &without_translation(&world));
        let turn = SQuat::try_make_axis_angle_reduced(axis, angle)
            .map_err(|error| arena_error("S_quat::Make(axis, angle)", error))?;
        arena
            .graph
            .assign_rotation(frame, rot.compose(turn))
            .map_err(|error| arena_error("SetRot", error))?;
        arena
            .update_frame(frame)
            .map_err(|error| arena_error("Update", error))?;
        if self.door_ref(actor)?.flags & DOORF_NO_COLL != 0 {
            return Ok(());
        }
        let world = arena
            .world_matrix(frame)
            .map_err(|error| arena_error("GetMatrix", error))?;
        let (inverse, _) = world
            .inverse()
            .map_err(|error| arena_error("S_matrix::Inverse", error))?;
        let center = arena
            .hr_bound_volume(frame)
            .map_err(|error| arena_error("GetHRBoundVolume", error))?
            .center;
        let center = world
            .try_transform_point(center)
            .map_err(|error| arena_error("bsphere.pos * GetMatrix()", error))?;
        let door = self.door_mut(actor)?;
        door.inv_matrix = inverse;
        door.coll.sphere_pos = center;
        collision
            .dyn_update(&mut door.coll)
            .map_err(|error| arena_error("DynUpdate", error))
    }

    /// GAME 0x439610 `C_door::SetState`, in binary order:
    /// - with a `master` and `to_master`, the master's `SetState` instead;
    /// - `STATE_CLOSING`: the close sound (see below), then unless in the
    ///   omni sector `SetFrameSectorPos` at the world position;
    /// - `STATE_OPENING`: a locked door plays its lock sound (see below)
    ///   and returns; otherwise the open sound, and with `open_away` and an
    ///   actor, `reverse = normal.AngleTo(world pos - actor's frame world
    ///   pos) > PI/2f` (LS3DF 0x2e7a0) and unless in the omni sector
    ///   `SetFrameSectorPos` one `normal` toward the chosen side;
    /// - the linked door's `SetState(state, actor, true, false)`, `state`,
    ///   `SetActState(ACTSTATE_ACTIVE)`.
    ///
    /// A sound plays when the mission's `game_sounds` option is at least 1,
    /// `DOORF_SILENT` is clear, the name is not empty and the game
    /// `IsInitialized()` (the lock sound also when more than 1000 ms passed
    /// since the last). The conditions are pure reads: with the game not
    /// initialized, or the door silent or the name empty, no sound plays
    /// whatever the option. The init-only adapter refuses a reached sound.
    /// A live session supplies the game clock, options and spatial sound owner.
    /// Reading `normal` before GameInit stored it refuses in strict mode: natively
    /// `AngleTo` reads the leftover allocation memory there and continues
    /// (`door_game_init_admission` refuses the one `ActorsGameInit` case,
    /// an open slave under an unlocked `open_away` master, before any
    /// effect).
    pub fn door_set_state(
        &mut self,
        owners: &mut DoorGameInitOwners<'_>,
        actor: ActorReferenceId,
        state: DoorMotionState,
        notify: Option<ActorReferenceId>,
        unknown1: bool,
        to_master: bool,
    ) -> Result<(), String> {
        let _ = unknown1;
        self.door_set_state_with(owners, actor, state, notify, to_master)
    }

    pub(crate) fn door_set_state_with(
        &mut self,
        owners: &mut impl DoorMotionHost,
        actor: ActorReferenceId,
        state: DoorMotionState,
        notify: Option<ActorReferenceId>,
        to_master: bool,
    ) -> Result<(), String> {
        let master = self.door_ref(actor)?.master.door()?;
        if let (Some(master), true) = (master, to_master) {
            return self.door_set_state_with(owners, master, state, notify, true);
        }
        match state {
            DoorMotionState::Closing => {
                self.door_play_sound(owners, actor, DoorSound::Close)?;
                if self.door_ref(actor)?.in_omni_sector == 0 {
                    let (arena, scene) = owners.scene();
                    let frame = self.door_frame_key(arena, actor)?;
                    let position = arena
                        .frame_world_position(frame)
                        .map_err(|error| arena_error("GetWorldPos", error))?;
                    arena
                        .set_frame_sector_pos(scene, frame, position)
                        .map_err(|error| arena_error("SetFrameSectorPos", error))?;
                }
            }
            DoorMotionState::Opening => {
                if self.door_ref(actor)?.locked != 0 {
                    self.door_play_sound(owners, actor, DoorSound::Locked)?;
                    return Ok(());
                }
                self.door_play_sound(owners, actor, DoorSound::Open)?;
                if self.door_ref(actor)?.open_away != 0 {
                    if let Some(notify) = notify {
                        self.door_open_away(owners, actor, notify)?;
                    }
                }
            }
            DoorMotionState::Open | DoorMotionState::Closed => {}
        }
        if let Some(linked) = self.door_ref(actor)?.linked.door()? {
            self.door_set_state_with(owners, linked, state, notify, false)?;
        }
        self.door_mut(actor)?.state = state as u32;
        self.set_actor_act_state(actor, ACTSTATE_ACTIVE, Some(owners.act_state_changed()))
            .map_err(|error| arena_error("SetActState", error))?;
        Ok(())
    }

    /// SetState's `open_away` side choice (see [`Self::door_set_state`]).
    fn door_open_away(
        &mut self,
        owners: &mut impl DoorMotionHost,
        actor: ActorReferenceId,
        notify: ActorReferenceId,
    ) -> Result<(), String> {
        let (arena, scene) = owners.scene();
        let door = self.door_ref(actor)?;
        let frame = self.door_frame_key(arena, actor)?;
        let normal = if door.normal_known {
            door.normal
        } else if self.permissive_original_data() && door.flags & DOORF_IN_GAMEINIT != 0 {
            // An initially open linked leaf can notify its parent recursively,
            // before that parent computes its normal. The PC reads allocation
            // residue here. Host policy uses the same geometry as GameInit,
            // without publishing an early normal or reordering either leaf.
            leaf_world_normal(arena, frame)?
        } else {
            return Err(
                "C_door::SetState: normal still holds its allocation value (this door's GameInit has not stored it; natively AngleTo reads that leftover memory and continues)"
                    .into(),
            );
        };
        let i = self
            .index(notify)
            .map_err(|error| arena_error("SetState actor", error))?;
        let notify_frame = self.actors[i]
            .state
            .frame
            .ok_or("SetState actor has no frame (natively dereferenced)")?;
        let notify_frame = live_frame_key(arena, notify_frame)?;
        let own = arena
            .frame_world_position(frame)
            .map_err(|error| arena_error("GetWorldPos", error))?;
        let other = arena
            .frame_world_position(notify_frame)
            .map_err(|error| arena_error("actor GetWorldPos", error))?;
        let away = [0, 1, 2].map(|lane| sub(own[lane], other[lane]));
        let reverse = door_side_is_reverse(normal, away)?;
        let door = self.door_mut(actor)?;
        door.reverse = u8::from(reverse);
        if door.in_omni_sector == 0 {
            let side: f32 = if reverse { -1.0 } else { 1.0 };
            let position = [0, 1, 2].map(|lane| add(own[lane], mul(normal[lane], side)));
            arena
                .set_frame_sector_pos(scene, frame, position)
                .map_err(|error| arena_error("SetFrameSectorPos", error))?;
        }
        Ok(())
    }

    /// Host release of what `C_door::GameInit` made, for terminal disposal:
    /// the using object out of the game's list (`DelObject`), then the
    /// collision object out of the grid (`DynErase`). Natively
    /// `C_door::GameDone` (GAME 0x43ad60) takes them out after
    /// `C_actor::GameDone`, from `C_game::Done`, which returns at once after
    /// an interrupted `Init`; this release is not that body and runs only to
    /// let the session's owners be disposed. Returns whether anything was
    /// held.
    pub fn release_door_game_init(
        &mut self,
        collision: &mut GameCollision,
        using_object: &mut UsingObjects,
        actor: ActorReferenceId,
    ) -> Result<bool, String> {
        let door = self.door_mut(actor)?;
        let mut held = false;
        if door.using_listed {
            using_object.del_object(UsingObjectId::Door(actor))?;
            door.using_listed = false;
            held = true;
        }
        if door.coll.in_cell() {
            collision
                .dyn_erase(&mut door.coll)
                .map_err(|error| arena_error("DynErase", error))?;
            held = true;
        }
        Ok(held)
    }

    /// The doors still holding `GameInit` state (a grid cell or a listed
    /// using object), which deleting them would leave dangling.
    pub fn doors_holding_game_init_state(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry
                    .door
                    .as_ref()
                    .is_some_and(DoorState::holds_game_init_state)
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }
}

/// One door for the census (host diagnostics; no native counterpart): its
/// loaded settings, the frame-tree prediction of the master and linked door
/// `GameInit` would find (valid before `ActorsGameInit` only: `GameInit`
/// moves a slave's frame away from its master's), and the door's own state
/// (its stored links, motion state, angle and whether its `GameInit` ran).
#[derive(Clone, Debug, PartialEq)]
pub struct DoorCensusEntry {
    pub actor: ActorReferenceId,
    /// The frame's name (empty without a live frame).
    pub frame_name: Vec<u8>,
    pub open: bool,
    pub locked: bool,
    pub passive: bool,
    pub omni: bool,
    pub open_away: bool,
    pub reverse: bool,
    /// The angle `TurnFrame` turns a door loaded open by.
    pub max_angle: f32,
    /// The frame's parent and child frames whose actors are doors (the
    /// master and the linked door GameInit would find, a prediction before
    /// `ActorsGameInit` only).
    pub parent_door: Option<ActorReferenceId>,
    pub child_door: Option<ActorReferenceId>,
    /// The stored `master` and `linked` (`Err` for an allocation word
    /// `ResetLinks` has not cleared).
    pub master: Result<Option<ActorReferenceId>, u32>,
    pub linked: Result<Option<ActorReferenceId>, u32>,
    /// The stored motion state (`Err` for an undecoded word) and angle.
    pub motion_state: Result<DoorMotionState, u32>,
    pub angle: f32,
    /// `DOORF_IN_GAMEINIT`: this door's `GameInit` completed.
    pub game_init_done: bool,
    pub open_sound: Vec<u8>,
    pub close_sound: Vec<u8>,
    pub lock_sound: Vec<u8>,
    /// Why GameInit could not run on this door now (its admission), if so.
    pub refusal: Option<String>,
}

impl ActorWorld {
    /// Every door in storage order with the links GameInit would find (host
    /// diagnostics). Reads only.
    pub fn door_census(
        &self,
        arena: &ModelArena,
        player: Option<ActorReferenceId>,
    ) -> Vec<DoorCensusEntry> {
        let mut entries = Vec::new();
        for entry in &self.actors {
            let Some(door) = entry.door.as_ref() else {
                continue;
            };
            let actor = entry.lifetime.reference();
            let mut parent_door = None;
            let mut child_door = None;
            let frame_name = self
                .door_frame_key(arena, actor)
                .ok()
                .and_then(|frame| arena.frame_name_or_empty(frame).ok())
                .map(<[u8]>::to_vec)
                .unwrap_or_default();
            let links = self.door_frame_key(arena, actor).and_then(|frame| {
                let links = arena
                    .links(frame)
                    .map_err(|error| arena_error("links", error))?;
                if let Some(parent) = links.parent {
                    parent_door = self.frame_door(arena, parent)?;
                }
                for index in (0..links.child_count).rev() {
                    let Some(child) = arena
                        .child_at(frame, index as i32)
                        .map_err(|error| arena_error("GetChild", error))?
                    else {
                        continue;
                    };
                    if let Some(found) = self.frame_door(arena, child)? {
                        child_door = Some(found);
                        break;
                    }
                }
                Ok(())
            });
            let refusal = links
                .and_then(|()| self.door_game_init_admission(arena, actor, player))
                .err();
            entries.push(DoorCensusEntry {
                actor,
                frame_name,
                open: door.open != 0,
                locked: door.locked != 0,
                passive: door.passive != 0,
                omni: door.in_omni_sector != 0,
                open_away: door.open_away != 0,
                reverse: door.reverse != 0,
                max_angle: door.max_angle,
                parent_door,
                child_door,
                master: census_link(door.master),
                linked: census_link(door.linked),
                motion_state: door.motion_state().ok_or(door.state),
                angle: door.angle,
                game_init_done: door.flags & DOORF_IN_GAMEINIT != 0,
                open_sound: door.open_sound().to_vec(),
                close_sound: door.close_sound().to_vec(),
                lock_sound: door.locked_sound().to_vec(),
                refusal,
            });
        }
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> SMatrix {
        SMatrix::identity()
    }

    #[test]
    fn vector_times_matrix_adds_translation_last_in_operator_order() {
        let mut m = identity();
        m.elements[12] = 2.0;
        m.elements[13] = -3.0;
        m.elements[14] = 0.5;
        assert_eq!(vector_times_matrix([1.0, 2.0, 3.0], &m), [3.0, -1.0, 3.5]);
        // A zero translation still adds +0: -0 lanes become +0.
        let r = vector_times_matrix([-0.0, -1.0, -0.0], &without_translation(&m));
        assert_eq!(r.map(f32::to_bits), [0, 0xbf80_0000, 0]);
    }

    #[test]
    fn sphere_radius_takes_the_largest_lane_with_strict_compares() {
        assert_eq!(door_sphere_radius([1.0, 3.0, 2.0], 2.0), 6.0);
        assert_eq!(door_sphere_radius([4.0, 3.0, 2.0], 0.5), 2.0);
        // y > z fails on NaN and takes z; x > NaN fails and keeps it.
        assert_eq!(door_sphere_radius([5.0, f32::NAN, 2.0], 1.0), 5.0);
        assert!(door_sphere_radius([5.0, 1.0, f32::NAN], 1.0).is_nan());
    }

    #[test]
    fn local_normal_follows_the_thinner_side_and_the_box_side() {
        // A leaf wide in x: normal along z, flipped when min.x is farther.
        assert_eq!(
            door_local_normal([[-1.0, 0.0, -0.05], [0.1, 2.0, 0.05]]).map(f32::to_bits),
            [
                (-0.0f32).to_bits(),
                (-0.0f32).to_bits(),
                (-1.0f32).to_bits()
            ]
        );
        assert_eq!(
            door_local_normal([[-0.1, 0.0, -0.05], [1.0, 2.0, 0.05]]),
            [0.0, 0.0, 1.0]
        );
        // A leaf wide in z: normal along x, flipped when |min.z| < |max.z|.
        assert_eq!(
            door_local_normal([[-0.05, 0.0, -0.1], [0.05, 2.0, 1.0]]).map(f32::to_bits),
            [
                (-1.0f32).to_bits(),
                (-0.0f32).to_bits(),
                (-0.0f32).to_bits()
            ]
        );
        assert_eq!(
            door_local_normal([[-0.05, 0.0, -1.0], [0.05, 2.0, 0.1]]),
            [1.0, 0.0, 0.0]
        );
        // Equal extents take the z-wide arm (strict >).
        assert_eq!(
            door_local_normal([[-1.0, 0.0, -1.0], [0.0, 2.0, 0.0]]),
            [1.0, 0.0, 0.0]
        );
    }

    #[test]
    fn leaf_edge_takes_the_farthest_side_strictly() {
        let (leaf_end, edge) = door_leaf_edge([[-0.05, 0.0, -0.02], [0.9, 2.0, 0.02]]);
        assert_eq!(edge, [0.9, 0.0, 0.0]);
        assert_eq!(leaf_end, [0.9 + f32::from_bits(0x3ecc_cccd), 0.0, 0.0]);
        let (leaf_end, edge) = door_leaf_edge([[-0.9, 0.0, -0.02], [0.05, 2.0, 0.02]]);
        assert_eq!(edge, [-0.9, 0.0, 0.0]);
        assert_eq!(leaf_end, [-0.9 - f32::from_bits(0x3ecc_cccd), 0.0, 0.0]);
        let (_, edge) = door_leaf_edge([[-0.05, 0.0, -0.8], [0.05, 2.0, 0.9]]);
        assert_eq!(edge, [0.0, 0.0, 0.9]);
        // A tie keeps the earlier side.
        let (_, edge) = door_leaf_edge([[-0.5, 0.0, -0.5], [0.5, 2.0, 0.5]]);
        assert_eq!(edge, [-0.5, 0.0, 0.0]);
    }

    #[test]
    fn inline_magnitude_snaps_tiny_and_unit_squares() {
        assert_eq!(inline_magnitude([0.0, 0.0, 0.0]), 0.0);
        assert_eq!(inline_magnitude([1e-5, 0.0, 0.0]), 0.0);
        assert_eq!(inline_magnitude([1.0, 0.0, 0.0]), 1.0);
        assert_eq!(inline_magnitude([0.0, 0.0, -0.9]), 0.9f32);
        assert_eq!(inline_magnitude([3.0, 0.0, 4.0]), 5.0);
    }

    #[test]
    fn using_radius_has_a_floor_of_three_quarters() {
        // Hand-derived: |0.9| * .5 + .15 = .6 < .75.
        assert_eq!(door_using_radius([0.9, 0.0, 0.0], false), 0.75);
        // 1.5 * .5 + .15 = .9.
        assert_eq!(
            door_using_radius([1.5, 0.0, 0.0], false),
            add(0.75, f32::from_bits(0x3e19_999a))
        );
        // Linked: |0.9| + .15 = 1.05.
        assert_eq!(
            door_using_radius([0.0, 0.0, 0.9], true),
            add(0.9, f32::from_bits(0x3e19_999a))
        );
    }

    #[test]
    fn turn_axis_is_stored_signed() {
        assert_eq!(door_turn_axis(0), [0.0, 1.0, 0.0]);
        assert_eq!(
            door_turn_axis(1).map(f32::to_bits),
            [0x8000_0000, 0xbf80_0000, 0x8000_0000]
        );
    }

    #[test]
    fn open_away_side_compares_the_unspilled_angle_with_half_pi() {
        // cos = -7e-8: the angle is PI/2 + 7e-8 = 1.5707963968, above
        // PI/2f (1.5707963705) by less than half its ulp (5.96e-8), so it
        // spills to PI/2f's bits; the x87 compare still finds it greater.
        let normal = [0.0, 0.0, 1.0];
        let away = [1.0, 0.0, -7e-8];
        let angle = crate::native_transform::try_retained_vector_angle(normal, away).unwrap();
        assert_eq!(angle.spill().unwrap().to_bits(), 0x3fc9_0fdb);
        assert_eq!(door_side_is_reverse(normal, away), Ok(true));
        // Exactly perpendicular: PI/2 is below PI/2f.
        assert_eq!(door_side_is_reverse(normal, [1.0, 0.0, 0.0]), Ok(false));
        assert_eq!(door_side_is_reverse(normal, [0.0, 0.0, -1.0]), Ok(true));
        assert_eq!(door_side_is_reverse(normal, [0.0, 0.0, 1.0]), Ok(false));
    }

    #[test]
    fn open_angle_admission_takes_the_widest_make_domain() {
        let mut door = DoorState::construct(
            &crate::door_actor::DoorSeed {
                bytes_00_1b7: [0; 0x1b8],
            },
            ActorReferenceId::scoped(7, 1),
        );
        door.max_angle = 2.5;
        assert_eq!(door_open_angle_admission(&door), Ok(()));
        door.open = 1;
        assert_eq!(door_open_angle_admission(&door), Ok(()));
        // The [-2, 2] entry would refuse this angle.
        assert!(SQuat::try_make_axis_angle([0.0, 1.0, 0.0], 2.5).is_err());
        door.max_angle = f32::NAN;
        assert!(door_open_angle_admission(&door)
            .unwrap_err()
            .contains("max_angle"));
    }
}
