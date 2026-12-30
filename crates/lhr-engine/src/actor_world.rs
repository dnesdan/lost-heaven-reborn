//! Owned base actors and their distinct Game source collections.
//!
//! Base C_actor, C_detector, C_railway and constructor/source-admitted
//! Human/Player/Entity own their real derived and embedded program lifetimes.
//! This is not derived GameInit,
//! compiled instruction execution, a mission loader or an LS3DF scene constructor.
//! Names C_actor, AddActorToGlobal and C_mission::UnloadActor are corroborated
//! by original PS2 symbols; field names below remain descriptive PC projections.
//! Native allocation is an explicit dependency, separate from Rust storage.
//! Host work/storage bounds allow 65,536 total constructed incarnations (dead
//! tombstones remain inspectable) and 65,536 entries per source. These are host
//! admission limits, not native actor limits. Unsupported native allocator
//! exceptions, allocator callback reentry into collection mutation, other derived virtuals and
//! nonzero manager cleanup flags have no implicit successful implementation.
use crate::actor_shot::{ActorShotSeed, ActorShotState};
use crate::box_new_actor::{BoxLoadFlag, BoxNewSeed, BoxNewState};
use crate::bridge_actor::{
    BridgeGlobalState, BridgeSectors, BridgeSeed, BridgeState, BridgeTable,
    TrafficBridgeCarRegistry,
};
use crate::car_actor::{CarActorServices, CarActorState, CarSeed};
use crate::car_ex_actor::{CarExSeed, CarExState};
use crate::clock_actor::{ClockSeed, ClockState};
use crate::cutscene_records::{
    ActorUserData, CutsceneRecordArena, RecordedActorAssociation, RecordedActorId,
};
use crate::derived_scene_actors::{
    AirplaneActorState, BottleActorState, DogActorState, DynObjectActorState, DynObjectLoadError,
    IrenkaActorState, ScatterActorState, SeagullActorState, TurnoutActorState, WagonActorState,
    ACTOR_AIRPLANE, ACTOR_BOTTLE, ACTOR_DOG, ACTOR_DYN_OBJECT, ACTOR_IRENKA, ACTOR_PUBLIC_PHYSICS,
    ACTOR_SCATTER, ACTOR_SEAGULL, ACTOR_TURNOUT, ACTOR_WAGON, AIRPLANE_NATIVE_SIZE,
    BOTTLE_NATIVE_SIZE, DOG_NATIVE_SIZE, DYN_OBJECT_NATIVE_SIZE, IRENKA_NATIVE_SIZE,
    PUBLIC_PHYSICS_NATIVE_SIZE, SCATTER_NATIVE_SIZE, SEAGULL_NATIVE_SIZE, TURNOUT_NATIVE_SIZE,
    WAGON_NATIVE_SIZE,
};
use crate::door_actor::{DoorLoadVersion, DoorSeed, DoorState};
use crate::entity_actor::{EntityProcessState, EntityResourceSlot, EntitySeed, EntityState};
use crate::frame_lookup::{FrameLookupBackend, SceneRoots};
use crate::game_definition_tables::GameDefinitionTables;
use crate::human_actor::{
    ActorDataReader, HumanDataError, HumanResourceSlot, HumanSeed, HumanState,
};
use crate::original_program::{
    CProgram, OwnerFrameName, ProgramBackend, ProgramContext, ProgramError, ProgramReader,
    ProgramReplacement, ProgramSeed,
};
use crate::player_actor::{PlayerSeed, PlayerState};
use crate::pumper_actor::{PumperSeed, PumperState};
use crate::racecam::{RacecamSeed, RacecamState};
use crate::rail_generator::{RailGeneratorSeed, RailGeneratorState};
use crate::railway_actor::{RailwayAllocation, RailwaySeed, RailwayState, RailwayVectorSlot};
use crate::script_lookup::{ActorLifetime, LookupError, LookupWorldBackend, MAX_ACTOR_SOURCES};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::traffic_car_actor::{
    TrafficCarSeed, TrafficCarState, TrafficLoadVersion, TrafficTuning,
};
use crate::traffic_generator::{
    TrafficAllocationId, TrafficBackingKind, TrafficGeneratorSeed, TrafficGeneratorState,
};

#[path = "actor_world/detector_hit.rs"]
mod detector_hit;
#[path = "actor_world/detector_use.rs"]
mod detector_use;
#[path = "actor_world_traffic.rs"]
mod traffic;
pub(crate) use detector_hit::DetectorHit;

#[cfg(test)]
#[path = "car_material_publication_tests.rs"]
mod car_material_publication_tests;

#[cfg(test)]
#[path = "car_particle_publication_tests.rs"]
mod car_particle_publication_tests;

/// Bytes/fields left untouched by the base constructor. There is deliberately
/// no default: the allocator/caller must supply the actual storage seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseActorSeed {
    pub word_0e: u16,
    pub actor_id: u32,
    pub state_1c: u32,
    pub bytes_21_5f: [u8; 63],
    pub bytes_64_65: [u8; 2],
    pub byte_67: u8,
    pub release_frame: u8,
    pub bytes_6d_6f: [u8; 3],
}

/// Typed projection of all 0x70 bytes of native base storage. Frame identities
/// and the base vtable tag replace native pointers; no host pointer is exposed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseActorState {
    pub vtable: ActorVtable,
    pub flags: u32,
    pub user_data: ActorUserData,
    pub references: u16,
    pub word_0e: u16,
    pub word_10: u32,
    pub word_14: u32,
    pub actor_id: u32,
    pub state_1c: u32,
    pub byte_20: u8,
    pub bytes_21_5f: [u8; 63],
    pub word_60: u32,
    pub bytes_64_65: [u8; 2],
    pub byte_66: u8,
    pub byte_67: u8,
    pub frame: Option<FrameReferenceId>,
    pub release_frame: u8,
    pub bytes_6d_6f: [u8; 3],
    /// Script-visible dead latch for GETACTORSDIST/actor reads (mafia-re
    /// c894500 game/actors/C_actor.h:369 dead at 0x5e, GetDead GAME 0x47afc0).
    /// Starts clear; `C_actor::GameInit` (GAME 0x405fa0,
    /// [`ActorWorld::base_game_init`]) clears it; Tick producers stay open.
    /// No overlay entry; rides Process 0x6d3b0.
    pub dead: bool,
    /// Script-visible alive latch (mafia-re c894500 game/actors/C_actor.h:368:
    /// 0x5d bool alive, true from GameInit till the end; GetAlive GAME
    /// 0x47afd0 reads it). Starts at not alive (working deterministic
    /// default for the pre-GameInit seed; the native C_actor ctor leaves it
    /// true); `C_actor::GameInit` ([`ActorWorld::base_game_init`]) sets it.
    /// No overlay entry of its own; rides the 0x17d2e0 stop entry.
    pub alive: bool,
    /// Script-visible rendered latch (mafia-re c894500
    /// game/actors/C_actor.h:370:
    /// 0x5f bool rendered, false from GameInit; GetRendered GAME 0x4a9990
    /// reads it; a copy of the body lives in g_sledovacka.cpp). Starts
    /// clear; `C_actor::GameInit` ([`ActorWorld::base_game_init`]) clears it;
    /// the scene-last-frame producer stays DEFERRED.
    /// No overlay entry of its own; rides the 0x17d2e0 stop entry.
    pub rendered: bool,
    /// The frame placement `C_actor::GameInit` (GAME 0x405fa0) saved
    /// (`saved_on` +0x5c, `saved_pos` +0x3c, `saved_rot` +0x48,
    /// `saved_parent` +0x58). `None` until a GameInit with a frame stores
    /// it; the raw window bytes at those offsets are stale seed, never read
    /// as placement.
    pub saved_placement: Option<SavedFramePlacement>,
}
/// Original active actor-state value (mafia-re 113b5b6
/// game/actors/C_actor.h:61 ACTSTATE_ACTIVE 0): the GameInit steady state,
/// also written by Rebirth.
pub const ACTSTATE_ACTIVE: u32 = 0;
/// Original inert actor-state value (mafia-re 113b5b6 game/actors/C_actor.h:63
/// ACTSTATE_NONE 2): SetActState enters it (the detector program commands
/// push 2, GAME 0x433f0d and 0x46e116) but never leaves it; Rebirth is the
/// only writer that does.
pub const ACTSTATE_NONE: u32 = 2;
/// Original resting actor-state value (mafia-re c894500
/// game/actors/C_actor.h:67 ACTSTATE_INACTIVE 1): the physical things enter it
/// when still (InitBox, InitWheel and C_PhThing::GameInit).
pub const ACTSTATE_INACTIVE: u32 = 1;
impl BaseActorState {
    fn construct(seed: BaseActorSeed) -> Self {
        Self {
            vtable: ActorVtable::Base,
            flags: 0,
            user_data: ActorUserData::Null,
            references: 1,
            word_0e: seed.word_0e,
            word_10: 1,
            word_14: 1,
            actor_id: seed.actor_id,
            state_1c: seed.state_1c,
            byte_20: 0,
            bytes_21_5f: seed.bytes_21_5f,
            word_60: 0,
            bytes_64_65: seed.bytes_64_65,
            byte_66: 0,
            byte_67: seed.byte_67,
            frame: None,
            release_frame: seed.release_frame,
            bytes_6d_6f: seed.bytes_6d_6f,
            dead: false,
            alive: false,
            rendered: false,
            saved_placement: None,
        }
    }
    /// Original GetDead read.
    pub fn get_dead(&self) -> bool {
        self.dead
    }
    /// Test/host setter for the dead latch (Tick producer deferred).
    pub fn set_dead(&mut self, dead: bool) {
        self.dead = dead;
    }
    /// GAME 0x47afd0 (RVA 0x7afd0) C_actor::GetAlive (mafia-re 113b5b6
    /// game/actors/C_actor.h:427-430): read the 0x5d alive latch.
    pub fn alive(&self) -> bool {
        self.alive
    }
    /// Test/host setter for the alive latch (GameInit/death writers deferred).
    pub fn set_alive(&mut self, alive: bool) {
        self.alive = alive;
    }
    /// GAME 0x4a9990 (RVA 0x4a9990) C_actor::GetRendered (mafia-re 113b5b6
    /// game/actors/C_actor.h:421-425; a copy of the body lives in
    /// g_sledovacka.cpp): read the 0x5f rendered latch.
    pub fn rendered(&self) -> bool {
        self.rendered
    }
    /// Test/host setter for the rendered latch (GameInit/scene writers deferred).
    pub fn set_rendered(&mut self, rendered: bool) {
        self.rendered = rendered;
    }
    /// GAME 0x47af20 (RVA 0x7af20) C_actor::GetSubtype (mafia-re 113b5b6
    /// game/actors/C_actor.h:394-397): read the 0x14 subtype word
    /// (ACTORSUB_*, 1 at first). Backed by the typed word_14 seed word.
    pub fn subtype(&self) -> u32 {
        self.word_14
    }
    /// GAME 0x47afb0 (RVA 0x7afb0) C_actor::GetFrame (mafia-re 113b5b6
    /// game/actors/C_actor.h:410-414; FOLDED with the C_mission
    /// GetMissionName copy, so this address names the shared body): read
    /// the 0x68 frame link, None without a frame.
    pub fn frame_id(&self) -> Option<FrameReferenceId> {
        self.frame
    }
    /// GAME 0x47af30 (RVA 0x7af30) C_actor::GetPos (mafia-re 113b5b6
    /// game/actors/C_actor.h:323-327): return the 0x24 position triplet by
    /// value. The words stay inside the staged 0x21 window; the read is a
    /// plain little-endian f32 triplet with no rounding.
    pub fn pos(&self) -> [f32; 3] {
        Self::window_triplet(&self.bytes_21_5f, POS_WINDOW_OFFSET)
    }
    /// GAME 0x47af50 (RVA 0x7af50) C_actor::SetPos (mafia-re 113b5b6
    /// game/actors/C_actor.h:399-403): store the 0x24 position triplet by
    /// value.
    pub fn set_pos(&mut self, pos: [f32; 3]) {
        Self::set_window_triplet(&mut self.bytes_21_5f, POS_WINDOW_OFFSET, pos);
    }
    /// GAME 0x47af70 (RVA 0x7af70) C_actor::GetDir (mafia-re 113b5b6
    /// game/actors/C_actor.h:329-332): return the 0x30 direction triplet by
    /// value, same windowed read as pos.
    pub fn dir(&self) -> [f32; 3] {
        Self::window_triplet(&self.bytes_21_5f, DIR_WINDOW_OFFSET)
    }
    /// GAME 0x47af90 (RVA 0x7af90) C_actor::SetDir (mafia-re 113b5b6
    /// game/actors/C_actor.h:405-408): store the 0x30 direction triplet by
    /// value.
    pub fn set_dir(&mut self, dir: [f32; 3]) {
        Self::set_window_triplet(&mut self.bytes_21_5f, DIR_WINDOW_OFFSET, dir);
    }
    /// GAME 0x47afe0 (RVA 0x7afe0) C_actor::SetOwnFrame (mafia-re 113b5b6
    /// game/actors/C_actor.h:431-435): store the 0x6c own-frame latch. The
    /// destructor/GameDone release reads it back (see destroy_base_inner);
    /// the original exposes no getter, see own_frame.
    pub fn set_own_frame(&mut self, own: bool) {
        self.release_frame = u8::from(own);
    }
    /// Working-name reader for the 0x6c own-frame latch written by
    /// set_own_frame (GAME 0x47afe0, RVA 0x7afe0): the original exposes no
    /// getter, the destructor reads the byte in place instead.
    pub fn own_frame(&self) -> bool {
        self.release_frame != 0
    }
    /// GAME 0x408040 (RVA 0x8040) C_actor::GetWorldDir (mafia-re 113b5b6
    /// game/actors/C_actor.cpp:1691-1697): the frame's world direction where
    /// one is staged, else the staged 0x30 direction. The frame/matrix owner
    /// stays DEFERRED, so the caller stages the frame direction.
    pub fn world_dir(&self, frame_dir: Option<[f32; 3]>) -> [f32; 3] {
        frame_dir.unwrap_or_else(|| self.dir())
    }
    fn window_triplet(window: &[u8; 63], offset: usize) -> [f32; 3] {
        std::array::from_fn(|lane| {
            f32::from_le_bytes(
                window[offset + lane * 4..offset + lane * 4 + 4]
                    .try_into()
                    .expect("window triplet"),
            )
        })
    }
    fn set_window_triplet(window: &mut [u8; 63], offset: usize, value: [f32; 3]) {
        for (lane, word) in value.iter().enumerate() {
            window[offset + lane * 4..offset + lane * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    /// GAME 0x47aff0 (RVA 0x7aff0) C_actor::SetUnknown65 (mafia-re 113b5b6
    /// game/actors/C_actor.h:437-440): store the 0x65 byte. Sibling writer
    /// C_detector::SetSignal clears the same byte first; see
    /// ActorWorld::set_detector_signal (GAME 0x47b760).
    pub fn set_unknown65(&mut self, on: bool) {
        self.bytes_64_65[1] = u8::from(on);
    }
    /// `not_saved` (+0x65, mafia-re c894500 game/actors/C_actor.h:378; the
    /// name is mafia-re's): the byte [`Self::set_unknown65`] stores, as
    /// `C_actor::GameInit` and `C_detector::GameInit` write it.
    pub fn set_not_saved(&mut self, on: bool) {
        self.set_unknown65(on);
    }
    /// The `act_state` word (+0x1c) stored directly, as `C_actor::Init` and
    /// `C_actor::GameInit` do; [`ActorWorld::set_actor_act_state`] is the
    /// guarded `SetActState`.
    pub fn store_act_state(&mut self, state: u32) {
        self.state_1c = state;
    }
    // Shared by ActorWorld::set_actor_act_state and callbacks that already
    // hold separate borrows of an actor's base and its embedded program.
    fn set_act_state(
        &mut self,
        state: u32,
        game_act_state_changed: Option<&mut bool>,
    ) -> Result<bool, ActorWorldError> {
        if !set_act_state_applies(self.act_state(), state) {
            return Ok(false);
        }
        let changed = game_act_state_changed.ok_or(ActorWorldError::Effect {
            stage: "SetActState",
            detail: "C_game act_state_changed owner unavailable".into(),
        })?;
        *changed = true;
        self.store_act_state(state);
        Ok(true)
    }
    /// GAME 0x4091d0 (RVA 0x91d0) C_actor::Release (mafia-re 113b5b6
    /// game/actors/C_actor.h:196-203): decrement the 0x0c reference count
    /// with 16-bit wrap and return the post-decrement count. The
    /// delete-this half (native `delete this` at zero) stays with the
    /// world owner; see ActorWorld::release.
    pub fn release_one(&mut self) -> u16 {
        self.references = self.references.wrapping_sub(1);
        self.references
    }
    /// GAME 0x547220 (RVA 0x47220) C_actor::SetFromMission (mafia-re
    /// 113b5b6 game/actors/C_actor.h:272-276; field game/actors/C_actor.h:
    /// 369-371: 0x66 from_mission, set for the mission file's actors):
    /// mark the actor as a mission-file actor. No phase gate or GameInit
    /// here; the phase-gated scene-stream marker is the sibling
    /// ActorWorld::mark_scene_loaded, which takes no credit for this RVA.
    pub fn set_from_mission(&mut self) {
        self.byte_66 = 1;
    }
    /// Original C_actor::RecordKey (GAME 0x404f30, mafia-re 113b5b6
    /// game/actors/C_actor.cpp:670-674; contract game/actors/C_actor.h:166):
    /// the record made for the time has no type here, always -1.
    pub fn record_key(&self, _time: i32) -> i32 {
        -1
    }
    /// GAME 0x4091f0 (RVA 0x91f0) C_actor::GetActorSpeed (mafia-re 113b5b6
    /// game/actors/C_actor.h:230-233): the base actor has no speed, so it
    /// zeroes the caller's speed word (`speed.Zero()` inline in the header;
    /// the out-of-line copy the linker kept is the folded SYNTHETIC at this
    /// address). The walking human override publishes its velocity instead;
    /// see HumanState::actor_speed_into (GAME 0x51af20).
    pub fn base_actor_speed_into(&self, speed: &mut [f32; 3]) {
        *speed = [0.0, 0.0, 0.0];
    }
    /// GAME 0x409210 (RVA 0x9210) C_actor::GetMaterialID (mafia-re 113b5b6
    /// game/actors/C_actor.h:250-253): the base reports material 0. The
    /// frame argument the native takes is unused by the base body and is
    /// not staged here; material owners stay DEFERRED.
    pub fn material_id(&self) -> i32 {
        0
    }
    /// GAME 0x407590 (RVA 0x7590) C_actor::IsPossibleColl (mafia-re 113b5b6
    /// game/actors/C_actor.h:254-258): the base never collides, so it
    /// returns false without reading any input. The native probe arguments
    /// (the other actor, both travel vectors, the radius, the distance out
    /// word and the hit-slot out word) are all unused by the base body and
    /// are not staged here; the pedestrian override with real probe math
    /// lives with the collision owner (DEFERRED).
    pub fn is_possible_coll(&self) -> bool {
        false
    }
    /// GAME 0x4aa450 (RVA 0x4a450) C_actor::Collision (mafia-re 113b5b6
    /// game/actors/C_actor.h:238-242): the base never collides, so it
    /// returns false without reading any input. The native arguments (the
    /// other actor, three vectors, the radius and the frame) are all unused
    /// by the base body and are not staged here.
    pub fn collision(&self) -> bool {
        false
    }
    /// GAME 0x404e00 (RVA 0x4e00) C_actor::AddToCutscene (mafia-re 113b5b6
    /// game/actors/C_actor.cpp:623-629): the base files one record kind of
    /// `sizeof(S_actor_record)` bytes (0x5c per game/actors/C_actor.h:102)
    /// and no other kinds, then reports true. The recorder call
    /// (`cutscene.AddActor`) stays with the cutscene owner (DEFERRED); this
    /// leaf only stages the three size words plus the constant verdict, in
    /// (sizes, verdict) order.
    pub fn add_to_cutscene(&self) -> ([u32; 3], bool) {
        ([0x5c, 0, 0], true)
    }
    /// GAME 0x4075a0 (RVA 0x75a0) `C_actor::GetBoundPoints2D` (`mafia-re`
    /// `game/actors/C_actor.cpp:1542-1619`): projects the frame's hierarchy
    /// bounding volume seen from above as world `(x, z)` points, appending
    /// four vertices to `points`. Returns `false` without mutating `points`
    /// when the actor has no frame (`self.frame.is_none()`) or no bound input
    /// is supplied.
    ///
    /// Upright frames (`m(1).Dot((0, 1, 0)) > 0.7071`) emit the four corners
    /// of the bbox padded by `0.2` outward in `x`/`z` at mid-height
    /// `(min.y + max.y) * 0.5`. Tilted frames (`<= 0.7071`) transform all
    /// eight corners (faithfully preserving the native `min - 0.2` and
    /// `max - 0.2` quirk on every axis), pick the corners furthest in
    /// `+x, -x, +z, -z` scanning `6..=0` from corner `7`, and push them in
    /// reverse index order (`-z, +z, -x, +x`).
    pub fn get_bound_points_2d(
        &self,
        frame_input: Option<ActorFrameBound2DInput>,
        points: &mut Vec<[f32; 2]>,
    ) -> bool {
        if self.frame.is_none() {
            return false;
        }
        let Some(input) = frame_input else {
            return false;
        };
        let m = input.matrix;
        let min = input.bbox_min;
        let max = input.bbox_max;
        let up_dot = m.elements[4] * 0.0_f32 + m.elements[5] * 1.0_f32 + m.elements[6] * 0.0_f32;
        points.reserve(4);
        #[allow(clippy::approx_constant)]
        const UPRIGHT_THRESHOLD: f32 = 0.7071_f32;
        if up_dot > UPRIGHT_THRESHOLD {
            let y = (min[1] + max[1]) * 0.5_f32;
            let corners = [
                [min[0] - 0.2_f32, y, min[2] - 0.2_f32],
                [max[0] + 0.2_f32, y, min[2] - 0.2_f32],
                [max[0] + 0.2_f32, y, max[2] + 0.2_f32],
                [min[0] - 0.2_f32, y, max[2] + 0.2_f32],
            ];
            for corner in corners {
                let world = m.transform_point(corner);
                points.push([world[0], world[2]]);
            }
        } else {
            let c = [
                m.transform_point([min[0] - 0.2_f32, min[1] - 0.2_f32, min[2] - 0.2_f32]),
                m.transform_point([min[0] - 0.2_f32, max[1] - 0.2_f32, min[2] - 0.2_f32]),
                m.transform_point([min[0] - 0.2_f32, min[1] - 0.2_f32, max[2] - 0.2_f32]),
                m.transform_point([min[0] - 0.2_f32, max[1] - 0.2_f32, max[2] - 0.2_f32]),
                m.transform_point([max[0] - 0.2_f32, min[1] - 0.2_f32, min[2] - 0.2_f32]),
                m.transform_point([max[0] - 0.2_f32, max[1] - 0.2_f32, min[2] - 0.2_f32]),
                m.transform_point([max[0] - 0.2_f32, min[1] - 0.2_f32, max[2] - 0.2_f32]),
                m.transform_point([max[0] - 0.2_f32, max[1] - 0.2_f32, max[2] - 0.2_f32]),
            ];
            let mut idx = [7usize; 4];
            let mut xs = [c[7][0], c[7][0]];
            let mut zs = [c[7][2], c[7][2]];
            for i in (0..7).rev() {
                if c[i][0] > xs[0] {
                    idx[0] = i;
                    xs[0] = c[i][0];
                }
                if c[i][0] < xs[1] {
                    idx[1] = i;
                    xs[1] = c[i][0];
                }
                if c[i][2] > zs[0] {
                    idx[2] = i;
                    zs[0] = c[i][2];
                }
                if c[i][2] < zs[1] {
                    idx[3] = i;
                    zs[1] = c[i][2];
                }
            }
            for i in (0..4).rev() {
                let pt = c[idx[i]];
                points.push([pt[0], pt[2]]);
            }
        }
        true
    }
    /// Inline C_actor::GetActState read (mafia-re 113b5b6
    /// game/actors/C_actor.h:281-286; working name, no standalone FUNCTION
    /// and no RVA claimed: C_game::ChangeActState reads the state through
    /// it at the call sites). Reads the 0x1c act-state word (ACTSTATE_*),
    /// backed by the staged state_1c word.
    pub fn act_state(&self) -> u32 {
        self.state_1c
    }
    /// GAME 0x406dd0 (RVA 0x6dd0) C_actor::Rebirth (mafia-re 113b5b6
    /// game/actors/C_actor.cpp:1366-1375): an actor in ACTSTATE_NONE returns
    /// to ACTSTATE_ACTIVE. Returns whether the game-side change flag would
    /// be raised (act_mission->game->act_state_changed = true); the game
    /// owner stays DEFERRED, so the edge is reported, not delivered.
    pub fn rebirth(&mut self) -> bool {
        if self.state_1c == ACTSTATE_NONE {
            self.state_1c = ACTSTATE_ACTIVE;
            return true;
        }
        false
    }
    /// Inline C_actor::GetType read (mafia-re 113b5b6
    /// game/actors/C_actor.h:294-299; working name, no standalone FUNCTION
    /// and no RVA claimed: VC6 left the callers out of line and the copies
    /// folded with C_mission::GetScene and others). Reads the 0x10 type
    /// word (ACTOR_*, ACTOR_ACTOR 1 from the constructor), backed by the
    /// staged word_10.
    pub fn actor_type(&self) -> u32 {
        self.word_10
    }
    /// Inline C_actor::GetActFlags read (mafia-re 113b5b6
    /// game/actors/C_actor.h:446-450; working name, no new address claimed:
    /// the only folded copy (GAME 0x604d80) is retained in the ledger).
    /// Reads the 0x04 act-flags word (ACTF_*), backed by the staged flags
    /// word.
    pub fn act_flags(&self) -> u32 {
        self.flags
    }
    /// Read of the C_actor::SetFromMission word (mafia-re 113b5b6
    /// game/actors/C_actor.h:271-276 and :369-371: 0x66 from_mission; the
    /// setter's address GAME 0x547220 is retained in the ledger and no
    /// reference getter exists, so this is a working name with no address
    /// claimed). Reports whether the actor was marked as a mission-file
    /// actor; the writer is BaseActorState::set_from_mission.
    pub fn from_mission(&self) -> bool {
        self.byte_66 != 0
    }
    /// Base C_actor::GetProgram leaf (mafia-re 113b5b6
    /// game/actors/C_actor.h:260-265; working name, no address claimed: the
    /// NULL-returning bodies were folded by the linker into the group kept
    /// under C_seagull::SaveGameGetSize at GAME 0x409220). The base actor
    /// carries no script, so the leaf reports no program; the detector and
    /// entity overrides live with their program owners.
    pub fn program(&self) -> Option<&CProgram> {
        None
    }
    /// Working-name read of the C_actor 0x20 net-direct latch (mafia-re
    /// 113b5b6 game/actors/C_actor.h:344-346: bool net_direct, false from
    /// the constructor; Tick runs NetDirect instead of AI while set; no
    /// standalone FUNCTION, the byte is read in place, so no RVA claimed).
    /// Reports whether the actor takes the network-direct tick path.
    pub fn is_net_direct(&self) -> bool {
        self.byte_20 != 0
    }
    /// Working-name write of the C_actor 0x20 net-direct latch (mafia-re
    /// 113b5b6 game/actors/C_actor.h:344-346; no standalone FUNCTION, the
    /// byte is written in place by construction/GameInit paths, so no RVA
    /// claimed). Stages the network-direct tick selector for tests; the
    /// mission tick owner stays DEFERRED.
    pub fn set_net_direct(&mut self, direct: bool) {
        self.byte_20 = u8::from(direct);
    }
    /// Working-name read of the C_actor 0x64 frame-actor-set latch
    /// (mafia-re 113b5b6 game/actors/C_actor.h:360-364: bool
    /// frame_actor_set, GameInit gives the frame its actor pointer while
    /// set; no standalone FUNCTION, the byte is read in place by GameDone,
    /// so no RVA claimed). Reports whether the frame currently carries the
    /// actor pointer.
    pub fn frame_actor_set(&self) -> bool {
        self.bytes_64_65[0] != 0
    }
    /// Working-name write of the C_actor 0x64 frame-actor-set latch
    /// (mafia-re 113b5b6 game/actors/C_actor.h:360-364; no standalone
    /// FUNCTION, the byte is written in place, so no RVA claimed). Stages
    /// the frame-pointer latch for tests; the frame owner stays DEFERRED.
    pub fn set_frame_actor_set(&mut self, set: bool) {
        self.bytes_64_65[0] = u8::from(set);
    }
    /// Working-name read of the C_actor 0x65 unknown latch (mafia-re 113b5b6
    /// game/actors/C_actor.h:365: bool unknown_65, set for plain actors by
    /// GameInit; no standalone getter, the byte is read in place by
    /// C_detector::SetSignal and GameDone paths, so no RVA claimed).
    /// Reports the staged byte written by [`Self::set_unknown65`].
    pub fn is_unknown65(&self) -> bool {
        self.bytes_64_65[1] != 0
    }
    /// Working-name read of the C_actor 0x0c reference count (mafia-re
    /// 113b5b6 game/actors/C_actor.h:196-203: ushort ref, 1 at first;
    /// Release decrements with 16-bit wrap; no standalone getter, the word
    /// is read in place, so no RVA claimed). Reports the staged count that
    /// [`Self::release_one`] decrements.
    pub fn reference_count(&self) -> u16 {
        self.references
    }
    /// Working-name read of the C_actor 0x18 actor number (mafia-re 113b5b6
    /// game/actors/C_actor.h:342: int number, the mission count when Init
    /// took the frame; SaveGameLoadGuid reads it back; no standalone
    /// getter, the word is read in place, so no RVA claimed). Reports the
    /// staged mission number.
    pub fn actor_number(&self) -> u32 {
        self.actor_id
    }
}
/// GAME 0x406590 (RVA 0x6590) C_actor::Actor_SaveGameGetSize (mafia-re
/// 113b5b6 game/actors/C_actor.cpp:1146-1155): the saved-actor reference
/// size for a staged frame name: two words without an actor, a nameless
/// frame or an empty name, else two words plus the NUL-terminated name.
/// The frame/car owners stay DEFERRED; the caller stages the frame name.
pub fn actor_savegame_size(frame_name: Option<&str>) -> u32 {
    match frame_name {
        Some(name) if !name.is_empty() => 8 + name.len() as u32 + 1,
        _ => 8,
    }
}
/// Working-name guard of C_actor::SetActState (mafia-re 113b5b6
/// game/actors/C_actor.cpp:1357-1364): the inlined early-return arms
/// (`act_state == ACTSTATE_NONE || act_state == state`). No standalone FUNCTION
/// copy exists for the guard alone and the parent entry is retained in the
/// overlay as ActorWorld::set_actor_act_state, so no new RVA is claimed here.
/// True when the store plus the game-side change notification would run;
/// [`ActorWorld::set_actor_act_state`] applies both.
pub fn set_act_state_applies(current: u32, new_state: u32) -> bool {
    current != ACTSTATE_NONE && current != new_state
}
/// Working-name select of C_actor::GetWorldPos (mafia-re 113b5b6
/// game/actors/C_actor.cpp:1682-1688): the staged frame world position where
/// present, else the staged 0x24 position. No new RVA is claimed here: the
/// address is retained in the overlay under a different owner, so this leaf
/// only stages the pure selection. The frame/matrix owner stays DEFERRED; the
/// caller stages `frame_pos`.
pub fn world_pos_select(frame_pos: Option<[f32; 3]>, pos: [f32; 3]) -> [f32; 3] {
    frame_pos.unwrap_or(pos)
}
/// Working-name select of the C_actor::GameInit plain-actor latch
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:998:
/// `unknown_65 = type == ACTOR_ACTOR`, with ACTOR_ACTOR 1 per
/// game/actors/C_actor.h:18). No standalone FUNCTION copy exists for the
/// assignment alone and the latch reads stage it in place, so no RVA is
/// claimed here. The frame owner stays DEFERRED; the caller stages the
/// actor type word.
pub fn game_init_unknown65_select(actor_type: u32) -> bool {
    actor_type == 1
}
/// Working-name select of the C_actor::GameInit frame-actor latch
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:1007-1012: `frame_actor_set`
/// stays false where the frame already carries a set actor slot, and is
/// set where it does not). No standalone FUNCTION copy exists for the
/// select alone, so no RVA is claimed here. The frame user-data owner stays
/// DEFERRED; the caller stages whether the slot is present and set.
pub fn game_init_frame_actor_select(slot_present_and_set: bool) -> bool {
    !slot_present_and_set
}
/// Working-name release gate of C_actor::GameDone (mafia-re 113b5b6
/// game/actors/C_actor.cpp:1082-1089: the actor pointer is taken back from
/// the frame slot only where `frame_actor_set` holds and the slot is still
/// present and set). No standalone FUNCTION copy exists for the gate alone,
/// so no RVA is claimed here. The frame user-data owner stays DEFERRED; the
/// caller stages both words.
pub fn game_done_frame_actor_release_gate(
    frame_actor_set: bool,
    slot_present_and_set: bool,
) -> bool {
    frame_actor_set && slot_present_and_set
}
/// Staged live-frame placement words read by C_actor::InternalPlacementReset
/// (mafia-re 113b5b6 game/actors/C_actor.h:350-354: 0x3c saved_pos,
/// 0x48 saved_rot, 0x58 saved_parent). The rotation is x/y/z/s like S_quat
/// (vector, then scalar), matching StagedActorRecord. The frame/matrix owner
/// stays DEFERRED; the caller stages the live words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveFramePlacement {
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub parent: Option<FrameReferenceId>,
}
/// GAME 0x405e60 (RVA 0x5e60) C_actor::InternalPlacementReset snapshot core
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:960-968): without a frame the
/// native returns early and keeps nothing; a staged frame's pos/rot/parent
/// words pass through as the saved words. The in-actor saved_* stores stay
/// DEFERRED with the actor owner; the caller keeps the returned words. The
/// GameInit saved_on writer is a separate producer and is not staged here.
pub fn snapshot_placement_for_reset(
    frame: Option<LiveFramePlacement>,
) -> Option<LiveFramePlacement> {
    frame
}
/// GAME 0x405ee0 (RVA 0x5ee0) C_actor::ResetPlacement frame-flag core
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:971-986): clear
/// FRMFLAGS_HR_BOUND_W_VALID (0x100), FRMFLAGS_WMAT_VALID (0x20),
/// FRMFLAGS_MAT_VALID (0x10) and FRMFLAGS_ROT_VALID (0x4), then set
/// FRMFLAGS_UPDATE (0x40000000) and FRMFLAGS_QUAT_VALID (0x8), exactly the
/// native mask surgery (mafia-re 113b5b6 LS3DF/I3D/I3D.h:259-267). The
/// LinkTo/SetPos/SetRot/Update/SetOn frame writes and the saved-rotation
/// Normalize (LS3DF math owner) stay DEFERRED with the frame owner; the
/// caller stages the current flags and applies the returned word with the
/// staged saved pos/rot/parent/on words.
pub fn restored_placement_flags(current_flags: u32) -> u32 {
    const CLEAR: u32 = 0x100 | 0x20 | 0x10 | 0x4;
    const SET: u32 = 0x4000_0000 | 0x8;
    (current_flags & !CLEAR) | SET
}
/// GAME 0x406d80 (RVA 0x6d80) C_actor::SaveGameLoadGuid number core
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:1343-1349): the staged savegame
/// version/number words (S_actor_savegame 0x0 version, 0x2 number per
/// game/actors/C_actor.h:138-148); the actor number is taken only for
/// ACTOR_SAVEGAME_VERSION (3), else left alone. The buffer cursor and the
/// in-actor number store stay DEFERRED; the caller applies the returned word.
pub fn load_guid_number_for_version(version: u8, number: i32) -> Option<i32> {
    const ACTOR_SAVEGAME_VERSION: u8 = 3;
    (version == ACTOR_SAVEGAME_VERSION).then_some(number)
}
/// Frame hierarchy bounding box and world matrix consumed by
/// [`BaseActorState::get_bound_points_2d`] (`C_actor::GetBoundPoints2D`,
/// GAME 0x4075a0 / RVA 0x75a0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActorFrameBound2DInput {
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub matrix: crate::native_transform::SMatrix,
}
/// `DETECTOR_SAVEGAME_VERSION` (`mafia-re` `game/actors/C_detector.h:24`).
pub const DETECTOR_SAVEGAME_VERSION: u8 = 1;
/// Packed `sizeof(S_detector_savegame)` in bytes (`C_detector.h:11-21`):
/// `version` (1) + `human_types` (4) + `signal` (1) + `wait_for_use` (1) +
/// `wait_for_hit` (1) + `action` (4) = 12 (`0x0c`).
pub const DETECTOR_SAVEGAME_RECORD_SIZE: usize = 0x0c;
/// `CMD_DETECTOR_WAITFORUSE` (`mafia-re` `game/mission/C_program.h:44`).
pub const CMD_DETECTOR_WAITFORUSE: u32 = 32;
/// Packed `sizeof(G_RaceCamera)` in bytes (`mafia-re`
/// `game/camera/g_camera.h:25-35`): `frame` ptr (4) + `unknown_4` (4) +
/// `unknown_8` (4) + `unknown_c` (4) + `gate_from` (4) + `gate_to` (4) = 24 (`0x18`).
pub const RACECAM_DATA_RECORD_SIZE: usize = 0x18;
/// Native entry addresses for graduated `C_detector` and `C_actor` methods.
pub const ACTOR_GET_BOUND_POINTS_2D_ENTRY: u32 = 0x4075a0;
pub const DETECTOR_SAVE_GAME_GET_SIZE_ENTRY: u32 = 0x432c10;
pub const DETECTOR_SAVE_GAME_SAVE_ENTRY: u32 = 0x432c30;
pub const DETECTOR_SAVE_GAME_LOAD_ENTRY: u32 = 0x432ca0;
pub const DETECTOR_USE_ENTRY: u32 = 0x433c60;
/// Loaded `G_RaceCamera` state owned by `C_racecam` (`mafia-re`
/// `game/camera/g_camera.h:25-35`, `game/camera/c_racecam.cpp:26-55`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RacecamCameraData {
    pub frame: Option<FrameReferenceId>,
    pub unknown_4: f32,
    pub unknown_8: f32,
    pub unknown_c: f32,
    pub gate_from: i32,
    pub gate_to: i32,
}
impl Default for RacecamCameraData {
    fn default() -> Self {
        Self {
            frame: None,
            unknown_4: 70.0,
            unknown_8: 70.0,
            unknown_c: 1.0,
            gate_from: 0,
            gate_to: 0,
        }
    }
}
/// Loaded `C_rail_generator` parameters (`mafia-re`
/// `game/vehicles/C_rail_generator.h:64-65`, `C_rail_generator.cpp:41-49, 76-83`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailGeneratorData {
    pub version: Option<u8>,
    pub num_vehicles: u32,
    pub ai_period: u32,
}
impl Default for RailGeneratorData {
    fn default() -> Self {
        Self {
            version: None,
            num_vehicles: 1,
            ai_period: 5000,
        }
    }
}
/// Typed `S_detector_savegame` payload serialized by
/// [`detector_savegame_save`] and restored by [`detector_savegame_load`]
/// (`mafia-re` `game/actors/C_detector.h:12-20`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetectorSaveRecord {
    pub human_types: i32,
    pub signal: bool,
    pub wait_for_use: bool,
    pub wait_for_hit: bool,
    /// `using_object.item.ammo_loaded` (`S_detector_savegame::action`, +0x8).
    pub action: i32,
}
/// Backend callbacks for [`detector_savegame_save`] (`C_detector.cpp:113-128`).
pub trait DetectorSaveGameSaveBackend {
    fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool;
    fn program_save_game_save(&mut self, out: &mut Vec<u8>) -> bool;
}
/// Backend callbacks for [`detector_savegame_load`] (`C_detector.cpp:133-159`).
pub trait DetectorSaveGameLoadBackend {
    fn del_using_object(&mut self);
    fn erase_colls(&mut self);
    fn actor_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool;
    fn program_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool;
    fn clear_actor_not_saved(&mut self);
    fn create_colls(&mut self, dynamic: bool);
    fn set_act_state(&mut self, state: u32);
    fn create_uo(&mut self, action: i32, in_sector: bool);
}
/// Backend callbacks for [`use_detector`] (`C_detector.cpp:380-389`).
pub trait DetectorUseBackend {
    fn set_act_state(&mut self, state: u32);
    fn del_using_object(&mut self);
    /// Current instruction opcode if `cur_command < instructions.size()`, else `None`.
    fn current_command_opcode(&self) -> Option<u32>;
    /// Advances the script via `C_program::NextCommand(NULL)`.
    fn next_command(&mut self);
}
/// RVA 0x32c10, VA 0x432c10 (`C_detector::SaveGameGetSize`, `mafia-re`
/// `game/actors/C_detector.cpp:106-110`): returns
/// `actor_size + program_size + sizeof(S_detector_savegame)` (`0x0c`) using
/// checked arithmetic; returns `None` on negative inputs or `i32` overflow.
pub fn detector_savegame_size(actor_size: i32, program_size: i32) -> Option<i32> {
    if actor_size < 0 || program_size < 0 {
        return None;
    }
    let record_size = i32::try_from(DETECTOR_SAVEGAME_RECORD_SIZE).ok()?;
    actor_size
        .checked_add(program_size)?
        .checked_add(record_size)
}
/// RVA 0x32c30, VA 0x432c30 (`C_detector::SaveGameSave`, `mafia-re`
/// `game/actors/C_detector.cpp:113-128`): writes `C_actor::SaveGameSave`,
/// `C_program::SaveGameSave`, then the packed 12-byte `S_detector_savegame`
/// record (`version = 1`). Truncates `out` back to its starting length on
/// failure so partial writes are never exposed.
pub fn detector_savegame_save(
    record: &DetectorSaveRecord,
    out: &mut Vec<u8>,
    backend: &mut impl DetectorSaveGameSaveBackend,
) -> bool {
    let start_len = out.len();
    if !backend.actor_save_game_save(out) {
        out.truncate(start_len);
        return false;
    }
    if !backend.program_save_game_save(out) {
        out.truncate(start_len);
        return false;
    }
    if out.try_reserve(DETECTOR_SAVEGAME_RECORD_SIZE).is_err() {
        out.truncate(start_len);
        return false;
    }
    out.push(DETECTOR_SAVEGAME_VERSION);
    out.extend_from_slice(&record.human_types.to_le_bytes());
    out.push(u8::from(record.signal));
    out.push(u8::from(record.wait_for_use));
    out.push(u8::from(record.wait_for_hit));
    out.extend_from_slice(&record.action.to_le_bytes());
    true
}
/// RVA 0x32ca0, VA 0x432ca0 (`C_detector::SaveGameLoad`, `mafia-re`
/// `game/actors/C_detector.cpp:133-159`): removes the using object and erases
/// collisions first, then reads `C_actor::SaveGameLoad`,
/// `C_program::SaveGameLoad`, and the packed 12-byte `S_detector_savegame`
/// record (`version == 1`). Rejects truncated buffers, cursor overflow, or
/// mismatched versions without advancing past the detector record. On
/// success, clears `not_saved` when `signal` is set, recreates static
/// collisions + sets `ACTSTATE_INACTIVE` when `wait_for_hit` is set, and
/// recreates the using object (`in_sector = true`) when `wait_for_use` is set.
pub fn detector_savegame_load(
    record: &mut DetectorSaveRecord,
    buf: &[u8],
    cursor: &mut usize,
    backend: &mut impl DetectorSaveGameLoadBackend,
) -> bool {
    backend.del_using_object();
    backend.erase_colls();
    if !backend.actor_save_game_load(buf, cursor) {
        return false;
    }
    if !backend.program_save_game_load(buf, cursor) {
        return false;
    }
    let end = match cursor.checked_add(DETECTOR_SAVEGAME_RECORD_SIZE) {
        Some(end) if end <= buf.len() => end,
        _ => return false,
    };
    let slice = &buf[*cursor..end];
    if slice[0] != DETECTOR_SAVEGAME_VERSION {
        return false;
    }
    let human_types = i32::from_le_bytes([slice[1], slice[2], slice[3], slice[4]]);
    let signal = slice[5] != 0;
    let wait_for_use = slice[6] != 0;
    let wait_for_hit = slice[7] != 0;
    let action = i32::from_le_bytes([slice[8], slice[9], slice[10], slice[11]]);
    record.human_types = human_types;
    record.signal = signal;
    if signal {
        backend.clear_actor_not_saved();
    }
    record.wait_for_use = wait_for_use;
    record.wait_for_hit = wait_for_hit;
    record.action = action;
    *cursor = end;
    if wait_for_hit {
        backend.create_colls(false);
        backend.set_act_state(ACTSTATE_INACTIVE);
    }
    if wait_for_use {
        backend.create_uo(action, true);
    }
    true
}
/// RVA 0x33c60, VA 0x433c60 (`C_detector::UseDetector`, `mafia-re`
/// `game/actors/C_detector.cpp:380-389`): returns `false` with no side
/// effects if `wait_for_use` is clear; otherwise clears `wait_for_use`, sets
/// `ACTSTATE_ACTIVE`, removes the detector's using object, and advances the
/// script via `NextCommand(NULL)` if the active instruction is
/// `CMD_DETECTOR_WAITFORUSE` (`32`).
pub fn use_detector(wait_for_use: &mut bool, backend: &mut impl DetectorUseBackend) -> bool {
    if !*wait_for_use {
        return false;
    }
    *wait_for_use = false;
    backend.set_act_state(ACTSTATE_ACTIVE);
    backend.del_using_object();
    if backend.current_command_opcode() == Some(CMD_DETECTOR_WAITFORUSE) {
        backend.next_command();
    }
    true
}
/// Byte offset of the 0x24 pos triplet inside the staged 0x21 window.
const POS_WINDOW_OFFSET: usize = 0x24 - 0x21;
/// Byte offset of the 0x30 dir triplet inside the staged 0x21 window.
const DIR_WINDOW_OFFSET: usize = 0x30 - 0x21;
/// One staged C_actor spline key for the GetRecordPos/GetRecordRot walk
/// cores (mafia-re 113b5b6 game/actors/C_actor.h:106-122 S_actor_record):
/// the key time, the frame position/rotation, the Hermite tangents and the
/// position/rotation eases, exactly the words the two walks read. The
/// rotation is x/y/z/s like S_quat (vector, then scalar). The 12 unknown
/// bytes, the anim word and the per-type record_sizes byte stepping live
/// with the recorder owner; callers stage the keys in record order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StagedActorRecord {
    pub time: i32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub tangent_out: [f32; 3],
    pub tangent_in: [f32; 3],
    pub ease_from: f32,
    pub ease_to: f32,
    pub rot_ease_from: f32,
    pub rot_ease_to: f32,
}
/// Shared Ease core of the record walks (mafia-re 113b5b6
/// game/mission/C_recorder.cpp:36-57): the time between two keys eased over
/// `a`, then linear, then over `b` (`a` and `b` scaled down to a sum of 1);
/// the time itself where they add up to nothing. Private helper, no port
/// claimed: the out-of-line Ease (GAME 0x598410) belongs to the recorder
/// owner. The f32 operations replicate the original exactly, including the
/// divide-by-zero NaN over a zero-length ease edge.
fn cutscene_ease(u: f32, a: f32, b: f32) -> f32 {
    let s = a + b;
    if s < 0.001 {
        return u;
    }
    let (a, b) = if s > 1.0 { (a / s, b / s) } else { (a, b) };
    let k = 1.0 / (2.0 - a - b);
    if u < a {
        return k / a * u * u;
    }
    if u < 1.0 - b {
        return k * (2.0 * u - a);
    }
    let u = 1.0 - u;
    1.0 - k / b * u * u
}
/// Bracket walk shared by the GetRecordPos/GetRecordRot cores (mafia-re
/// 113b5b6 game/actors/C_actor.cpp:855-865 and :1871-1881): the last key at
/// or before the query time plus the key after it, or the same key twice
/// past the last key time. The recorder's raw byte stepping by
/// record_sizes[type] is replaced by the staged slice order; an empty
/// slice never reaches this helper (callers return the zero
/// position/rotation first) and a missing successor (malformed input the
/// original trusts) settles on the available key. Returns the (previous,
/// next) indexes.
fn record_bracket(records: &[StagedActorRecord], last_key_time: i32, time: i32) -> (usize, usize) {
    let mut prev = 0;
    for (index, record) in records.iter().enumerate() {
        if record.time > last_key_time {
            break;
        }
        if record.time <= time {
            prev = index;
        }
        if record.time >= last_key_time {
            break;
        }
    }
    let next = if records[prev].time < last_key_time && prev + 1 < records.len() {
        prev + 1
    } else {
        prev
    };
    (prev, next)
}
/// GAME 0x405a00 (RVA 0x5a00) C_actor::GetRecordPos walk-and-blend core
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:849-884): the last record up
/// to the query time, blended towards the next by Hermite's basis over the
/// eased fraction, else the bracketing record's own position; the zero
/// vector without records. The recorder's block walk (first_block,
/// last_key_time) arrives staged as the record slice plus the last key
/// time. The rotation ease the original computes and discards is recomputed
/// and dropped the same way, so the staged rotation-ease words are read
/// exactly like the original reads them.
pub fn record_pos_at(records: &[StagedActorRecord], last_key_time: i32, time: i32) -> [f32; 3] {
    if records.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    let (prev, next) = record_bracket(records, last_key_time, time);
    let prev_record = records[prev];
    let next_record = records[next];
    if time <= prev_record.time {
        return prev_record.pos;
    }
    if next != prev && time <= next_record.time {
        let span = (next_record.time - prev_record.time) as f32;
        let f = (time - prev_record.time) as f32 / span;
        let _rotation_ease = cutscene_ease(f, prev_record.rot_ease_from, next_record.rot_ease_to);
        let s = cutscene_ease(f, prev_record.ease_from, next_record.ease_to);
        let s2 = s * s;
        let s3 = s2 * s;
        let w0 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let w1 = 3.0 * s2 - 2.0 * s3;
        let w2 = s3 - 2.0 * s2 + s;
        let w3 = s3 - s2;
        return std::array::from_fn(|i| {
            prev_record.pos[i] * w0
                + next_record.pos[i] * w1
                + prev_record.tangent_out[i] * w2
                + next_record.tangent_in[i] * w3
        });
    }
    next_record.pos
}
/// Slerp core of the rotation walk below, x/y/z/s order like S_quat
/// (vector, then scalar). Follows LS3DF S_quat::Slerp (mafia-re 113b5b6
/// ls3df/I3D/I3d_math.cpp:1188-1223 with SLERP_DELTA 0.0001): the shorter
/// arc always wins (the native `shorten` flag is read but never changes the
/// negate-on-negative-dot select), near-unit dots fall back to the linear
/// blend, and no normalization occurs. The delta-bound comparison keeps the
/// original float-vs-double promotion. Host f32 acos/sin back the
/// spherical branch: its transcendental rounding is host math, so only
/// branch selection and algebra are pinned here. Private helper, no port
/// claimed.
fn quat_slerp_short(first: [f32; 4], second: [f32; 4], fraction: f32) -> [f32; 4] {
    let mut cosom =
        first[0] * second[0] + first[1] * second[1] + first[2] * second[2] + first[3] * second[3];
    let mut to = second;
    if cosom < 0.0 {
        cosom = -cosom;
        to = [-second[0], -second[1], -second[2], -second[3]];
    }
    let (scale0, scale1) = if f64::from(1.0 - cosom) > 0.0001 {
        let omega = cosom.acos();
        let sinom = omega.sin();
        (
            ((1.0 - fraction) * omega).sin() / sinom,
            (fraction * omega).sin() / sinom,
        )
    } else {
        (1.0 - fraction, fraction)
    };
    [
        scale0 * first[0] + scale1 * to[0],
        scale0 * first[1] + scale1 * to[1],
        scale0 * first[2] + scale1 * to[2],
        scale0 * first[3] + scale1 * to[3],
    ]
}
/// GAME 0x42cc20 (RVA 0x2cc20) C_actor::GetRecordRot walk-and-slerp core
/// (mafia-re 113b5b6 game/actors/C_actor.cpp:1865-1893): the same bracket
/// walk as GetRecordPos, then the previous rotation, or the slerp towards
/// the next over the plain time fraction (the rotation ease plays no role
/// here); the zero quaternion without records. Same staging contract as
/// [`record_pos_at`].
pub fn record_rot_at(records: &[StagedActorRecord], last_key_time: i32, time: i32) -> [f32; 4] {
    if records.is_empty() {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let (prev, next) = record_bracket(records, last_key_time, time);
    let prev_rot = records[prev].rot;
    let next_rot = records[next].rot;
    if time <= records[prev].time {
        return prev_rot;
    }
    if next != prev && time <= records[next].time {
        let span = (records[next].time - records[prev].time) as f32;
        let f = (time - records[prev].time) as f32 / span;
        return quat_slerp_short(prev_rot, next_rot, f);
    }
    next_rot
}
/// The ten original `Game.exe` `C_mission::CreateActor` (`mafia-re/game/mission/Mission.cpp:219-305`)
/// named actor kinds graduated from permissive `ActorVtable::Base` stubs to real
/// derived actor classes with typed states, exact `CT_ACTORDATA` parsers, and
/// `GameInit`/`GameDone` lifecycle:
/// - `9`: `ACTOR_DYN_OBJECT` (`C_dyn_object`, `0xc9c` B)
/// - `10`: `ACTOR_BOTTLE` (`C_bottle`, `0x138` B)
/// - `21`: `ACTOR_DOG` (`C_dog`, `0x310` B)
/// - `22`: `ACTOR_AIRPLANE` (`C_airplane`, `0x3f0` B)
/// - `23`: `ACTOR_SEAGULL` (`C_seagull`, `0x244` B)
/// - `24`: `ACTOR_TURNOUT` (`C_turnout`, `0x1a0` B)
/// - `29`: `ACTOR_SCATTER` (`C_scatter`, `0xa0` B)
/// - `30`: `ACTOR_WAGON` (`C_wagon`, `0x1a8` B)
/// - `31`: `ACTOR_IRENKA` (`C_irenka`, `0x10c` B)
/// - `32`: `ACTOR_PUBLIC_PHYSICS` (`C_public_physics`, `0x38c` B)
pub const PERMISSIVE_ORIGINAL_ACTOR_KINDS: [u32; 10] = [9, 10, 21, 22, 23, 24, 29, 30, 31, 32];

/// Returns whether `kind` is one of the 10 graduated `C_mission::CreateActor`
/// scene actor kinds listed in [`PERMISSIVE_ORIGINAL_ACTOR_KINDS`].
pub fn is_permissive_original_actor_kind(kind: u32) -> bool {
    matches!(kind, 9 | 10 | 21 | 22 | 23 | 24 | 29 | 30 | 31 | 32)
}

/// Evidenced primary vtable identities; opaque tags supply no derived behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorVtable {
    Base,
    Detector,
    Railway,
    Bridge,
    Door,
    TrafficCar,
    Pumper,
    BoxNew,
    /// `C_dyn_object` (kind 9, `0xc9c` B, vtable GAME `0x6234f8`).
    DynObject,
    /// `C_bottle` (kind 10, `0x138` B, vtable GAME `0x6233f0`).
    Bottle,
    /// `C_dog` (kind 21, `0x310` B, vtable GAME `0x623a70`).
    Dog,
    /// `C_airplane` (kind 22, `0x3f0` B, vtable GAME `0x623318`).
    Airplane,
    /// `C_seagull` (kind 23, `0x244` B).
    Seagull,
    /// `C_turnout` (kind 24, `0x1a0` B, vtable GAME `0x624d58`).
    Turnout,
    /// `C_scatter` (kind 29, `0xa0` B, vtable GAME `0x6257d0`).
    Scatter,
    /// `C_wagon` (kind 30, `0x1a8` B, vtable GAME `0x624e78`).
    Wagon,
    /// `C_irenka` (kind 31, `0x10c` B, vtable GAME `0x623e08`).
    Irenka,
    /// `C_public_physics` (kind 32, `0x38c` B), both scene-placed and script-created.
    PublicPhysics,
    /// Physical weapon in flight (mafia-re 2a0d9f5 game/actors/C_drop_in_weapon.h:7-12).
    DropInWeapon,
    Human,
    Player,
    Entity,
    Car,
    CarEx,
    Clock,
    ActorShot,
    RailGenerator,
    Racecam,
    TrafficGenerator,
    /// `C_don_ocas` (VTABLE GAME 0x623ef8), the game's pedestrian-tail actor.
    DonOcas,
    Opaque(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorPhase {
    Constructing,
    Ready,
    Initializing,
    InitializationInterrupted,
    Loading,
    LoadingInterrupted,
    Destroying,
    DestructionInterrupted,
    Dead,
}
#[derive(Debug)]
struct OwnedActor {
    lifetime: ActorLifetime,
    state: BaseActorState,
    phase: ActorPhase,
    /// Host-only scoped borrow of the embedded CProgram. Unlike a manual
    /// take/return, callbacks cannot replace or retire this borrowed owner.
    program_dispatch_leased: bool,
    detector: Option<DetectorState>,
    railway: Option<RailwayState>,
    bridge: Option<BridgeState>,
    door: Option<DoorState>,
    traffic_car: Option<TrafficCarState>,
    pumper: Option<PumperState>,
    box_new: Option<BoxNewState>,
    dyn_object: Option<DynObjectActorState>,
    bottle: Option<BottleActorState>,
    dog: Option<DogActorState>,
    airplane: Option<AirplaneActorState>,
    seagull: Option<SeagullActorState>,
    turnout: Option<TurnoutActorState>,
    scatter: Option<ScatterActorState>,
    wagon: Option<WagonActorState>,
    irenka: Option<IrenkaActorState>,
    // Both temporary box classes use the same live C_PhThing body.
    public_physics: Option<Box<ph_thing_game_init::PublicPhysics>>,
    human: Option<HumanState>,
    player: Option<PlayerState>,
    entity: Option<EntityState>,
    car: Option<CarActorState>,
    car_ex: Option<CarExState>,
    clock: Option<ClockState>,
    actor_shot: Option<ActorShotState>,
    rail_generator: Option<RailGeneratorState>,
    rail_generator_data: Option<RailGeneratorData>,
    racecam: Option<RacecamState>,
    racecam_camera: Option<RacecamCameraData>,
    traffic: Option<TrafficGeneratorState>,
}

#[path = "actor_program_disposal.rs"]
mod program_disposal;
pub use program_disposal::{ActorProgramDiscard, ActorProgramDiscardError, ActorProgramKind};
#[path = "bridge_game_init.rs"]
mod bridge_game_init;
#[path = "door_game_init.rs"]
mod door_game_init;
#[path = "actor_game_init.rs"]
mod game_init;
#[path = "ph_thing_game_init.rs"]
mod ph_thing_game_init;
#[path = "actor_program_dispatch.rs"]
mod program_dispatch;
#[path = "pumper_game_init.rs"]
mod pumper_game_init;
#[path = "traffic_generator_game_init.rs"]
mod traffic_game_init;
pub use bridge_game_init::{
    bridge_hermite_point, bridge_parnik_dir_normalize, bridge_sound_midpoint,
    bridge_vector_magnitude, BridgeCensus, BridgeCensusEntry, BridgeGameInitReport,
};
pub(crate) use door_game_init::{door_sphere_radius, DoorMotionHost};
pub use door_game_init::{DoorCensusEntry, DoorGameInitCall, DoorGameInitOwners, DoorGameInitPath};
pub(crate) use game_init::live_frame_key;
pub use game_init::{
    debustize_frame, get_frame_actor, no_shadow_frame, set_frame_actor, SavedFramePlacement,
    ACTOR_ACTOR, ACTOR_ACTOR_SHOT, ACTOR_CAR,
};
pub(crate) use ph_thing_game_init::TemporaryBoxKind;
pub use ph_thing_game_init::{BoxNewCensus, BoxNewGameInitReport, PhThingSoundCreator};
pub use pumper_game_init::{
    predict_anim_t0_channels, predict_pumper_pump_time, PumperAnimPrediction, PumperCensusEntry,
    PumperGameInitReport, PumperHomeNode, PumperHose, PumperSoundPrediction, PUMPER_BONES,
    PUMPER_CIGARETTE_MODELS, PUMPER_TRACKS,
};
pub(crate) use pumper_game_init::{
    pumper_dir_normalize, pumper_home_node, scene_cigarette_names, ActorCollisionResolver,
    PUMPER_CIGARETTE_SPECS, PUMPER_ENUMF_ALL,
};
pub(crate) use traffic_game_init::{
    created_model_type, inspect_pedestrian_model, TRY_DO_RICI_GAME_INIT,
};
pub use traffic_game_init::{
    is_police_kind, unwritten_model_type_host_policy, Back1Property, CreatedModelType,
    ElementModelType, TrafficCreateModelCall, TrafficElement, TrafficGameInitOwners,
    TrafficGameInitRelease, TrafficGameInitReport, TrafficGeneratorCensusEntry,
    TrafficGeneratorGameInit, TrafficModelShape,
};
/// Untouched native detector storage, including the embedded program seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectorSeed {
    pub program: ProgramSeed,
    pub bytes_d8_ef: [u8; 24],
    pub word_f4: u32,
    pub bytes_105_107: [u8; 3],
    pub bytes_118_127: [u8; 16],
}
/// Actual source-only C_detector storage owned by the same actor incarnation.
/// The optional program is taken only during a serialized payload operation;
/// actor phase prevents same-actor reentry while context reads the live owner.
/// Admitted: construct_detector, C_detector::Init via the generic init prefix
/// (base init plus the +0xd8 human_types zero and program owner assignment),
/// C_program::Init/Compile via init_fresh_runtime with the base table, the
/// take/return_detector_program transport, and the C_detector::Process dispatch
/// owners below (human_types read, in-range candidate gate, collision-arm
/// flags, signal). The tick transport itself lives on the mission program
/// world.
/// C_detector::GameInit (GAME 0x432a00) runs whole as
/// `ActorWorld::detector_game_init` (actor_game_init.rs).
/// Collision registration and Hit live in `actor_world/detector_hit.rs`.
#[derive(Debug)]
pub struct DetectorState {
    program: Option<CProgram>,
    /// Detector +0xdc signal bit (mafia-re c894500
    /// game/actors/C_detector.h:60-71: GetSignal GAME 0x47b750 reads it,
    /// SetSignal GAME 0x47b760 stores it). The ctor leaves it, so it starts
    /// as the seed's byte; `C_detector::GameInit` (GAME 0x432a00) clears it.
    /// Typed owner for the evidenced bit only; the surrounding +0xd8 raw
    /// bytes stay untouched in bytes_d8_ef, and the actor +0x65 clear that
    /// SetSignal performs first lives on the world owner (see
    /// ActorWorld::set_detector_signal), which alone reaches base storage.
    /// Note: bytes_d8_ef[4] positionally images +0xdc but is the construction
    /// seed, never rewritten; all readers use signal, never that byte.
    pub signal: bool,
    /// DETECTOR_WAITFORHIT latch at +0xde (mafia-re c894500
    /// game/actors/C_detector.h:79-81): set while waiting for a hit with
    /// static collisions; CREATEDYNCOLL and ERASEDYNCOLL do nothing then.
    /// Starts as the seed's byte like signal; `C_detector::GameInit` (GAME
    /// 0x432a00, mafia-re c894500 game/actors/C_detector.cpp:56-73) clears
    /// it.
    pub wait_for_hit: bool,
    /// DETECTOR_CREATEDYNCOLL latch at +0xdf (mafia-re c894500
    /// game/actors/C_detector.h:82-84): dynamic collisions following the frame
    /// (Update) until ERASEDYNCOLL. Starts as the seed's byte; cleared by
    /// `C_detector::GameInit`.
    pub dyn_colls: bool,
    /// `wait_for_use` (+0xdd, mafia-re c894500 game/actors/C_detector.h:98:
    /// set by CreateUO until UseDetector; the name is mafia-re's). Taken
    /// from the seed byte at construction, cleared by GameInit (GAME 0x432a45).
    pub wait_for_use: bool,
    /// CreateUO captures the position and sector at the instruction.
    pub(crate) using_object: Option<crate::using_object::UsingObjectRecord>,
    /// Opaque construction seed until GameInit. Live registrations and
    /// both matrices are owned together in `hit_collisions`.
    pub collisions: DetectorCollisionWords,
    hit_collisions: detector_hit::DetectorCollisions,
    pub bytes_d8_ef: [u8; 24],
    pub word_f0: u32,
    pub word_f4: u32,
    pub words_f8_100: [u32; 3],
    pub byte_104: u8,
    pub bytes_105_107: [u8; 3],
    pub words_108_114: [u32; 4],
}
/// The four collision words of [`DetectorState::collisions`]: opaque native
/// values carried from the seed, never dereferenced or freed here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetectorCollisionWords {
    pub colls: u32,
    pub coll_matrices: u32,
    pub coll_inv_matrices: u32,
    pub num_colls: i32,
}
impl DetectorCollisionWords {
    fn from_seed(bytes: [u8; 16]) -> Self {
        let word = |i: usize| {
            u32::from_le_bytes([
                bytes[i * 4],
                bytes[i * 4 + 1],
                bytes[i * 4 + 2],
                bytes[i * 4 + 3],
            ])
        };
        Self {
            colls: word(0),
            coll_matrices: word(1),
            coll_inv_matrices: word(2),
            num_colls: word(3) as i32,
        }
    }
}
impl DetectorState {
    pub fn program(&self) -> Option<&CProgram> {
        self.program.as_ref()
    }
    /// Detector-side half of C_detector::GetSignal (mafia-re
    /// game/actors/C_detector.h:60-64, GAME 0x47b750): read the +0xdc signal
    /// bit. Full original semantics (live-owner resolution) are on
    /// ActorWorld::detector_signal.
    pub fn get_signal(&self) -> bool {
        self.signal
    }
    /// Detector-side half of C_detector::SetSignal (mafia-re
    /// game/actors/C_detector.h:65-71, GAME 0x47b760): store the +0xdc signal
    /// bit. The actor +0x65 clear that the original performs first is not
    /// reachable from this owner; use ActorWorld::set_detector_signal for the
    /// complete behavior.
    pub fn set_signal(&mut self, on: bool) {
        self.signal = on;
    }
    /// The stores ending C_detector::GameInit (GAME 0x432a3f-0x432a69,
    /// mafia-re c894500 game/actors/C_detector.cpp:65-72), in binary order:
    /// `signal`, `wait_for_use`, `wait_for_hit`, `dyn_colls` false, then
    /// the collision words NULL and `num_colls` 0, nothing freed. The whole
    /// GameInit is `ActorWorld::detector_game_init`.
    pub(crate) fn apply_game_init(&mut self) {
        self.signal = false;
        self.wait_for_use = false;
        self.using_object = None;
        self.wait_for_hit = false;
        self.dyn_colls = false;
        self.collisions = DetectorCollisionWords::default();
    }
    pub fn data_d8(&self) -> u32 {
        u32::from_le_bytes([
            self.bytes_d8_ef[0],
            self.bytes_d8_ef[1],
            self.bytes_d8_ef[2],
            self.bytes_d8_ef[3],
        ])
    }
    /// Projects live `DetectorState` fields into a [`DetectorSaveRecord`]
    /// (`using_object.item.ammo_loaded` lives at `+0x10c`, i.e. `words_108_114[1]`).
    pub fn save_record(&self) -> DetectorSaveRecord {
        DetectorSaveRecord {
            human_types: self.data_d8() as i32,
            signal: self.signal,
            wait_for_use: self.wait_for_use,
            wait_for_hit: self.wait_for_hit,
            action: self
                .using_object
                .as_ref()
                .map_or(self.words_108_114[1] as i32, |object| {
                    object.item.ammo_loaded
                }),
        }
    }
    /// Applies a loaded [`DetectorSaveRecord`] back onto `DetectorState`
    /// storage (`+0xd8`, `+0xdc..+0xde`, and `+0x10c`).
    pub fn apply_save_record(&mut self, record: &DetectorSaveRecord) {
        self.bytes_d8_ef[..4].copy_from_slice(&(record.human_types as u32).to_le_bytes());
        self.signal = record.signal;
        self.wait_for_use = record.wait_for_use;
        self.wait_for_hit = record.wait_for_hit;
        self.using_object = None;
        self.words_108_114[1] = record.action as u32;
    }
}
/// Read actual current actor attachment and frame full name at the replacement
/// comparison point. Mission path comes from the caller's mission owner; no
/// model root or metadata name is promoted to mission context.
pub struct ActorProgramContext<'a> {
    pub world: &'a ActorWorld,
    pub frames: &'a dyn FrameLookupBackend,
    pub mission_path: Option<&'a [u8]>,
}
impl ProgramContext for ActorProgramContext<'_> {
    fn default_c_locale(&self) -> bool {
        self.frames.default_c_locale()
    }
    fn mission_path(&mut self) -> Result<Option<&[u8]>, String> {
        Ok(self.mission_path)
    }
    fn owner_frame_name(
        &mut self,
        owner: Option<ActorReferenceId>,
    ) -> Result<OwnerFrameName<'_>, String> {
        let Some(owner) = owner else {
            return Ok(OwnerFrameName::NoFrame);
        };
        let state = self.world.state(owner).map_err(|e| format!("{e:?}"))?;
        let Some(frame) = state.frame else {
            return Ok(OwnerFrameName::NoFrame);
        };
        let view = self.frames.frame(frame).map_err(|e| format!("{e:?}"))?;
        Ok(OwnerFrameName::Frame(view.name))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorSource {
    Static,
    Primary,
    Active,
}
/// Opaque native backing allocation retained by the supplied allocator owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorStorageId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceBacking {
    pub storage: Option<ActorStorageId>,
    pub capacity: usize,
}
#[derive(Debug)]
struct ActorCollection {
    values: Vec<Option<ActorReferenceId>>,
    backing: SourceBacking,
    /// On a failed free the new native allocation still belongs to the backend.
    /// The old source/header has not committed. Further insertion is rejected.
    pending: Option<SourceBacking>,
}
impl ActorCollection {
    fn new(backing: SourceBacking) -> Result<Self, ActorWorldError> {
        if backing.capacity > MAX_ACTOR_SOURCES
            || (backing.capacity != 0 && backing.storage.is_none())
        {
            return Err(ActorWorldError::InvalidBacking);
        }
        let mut values = Vec::new();
        values
            .try_reserve(backing.capacity)
            .map_err(|_| ActorWorldError::HostAllocation)?;
        Ok(Self {
            values,
            backing,
            pending: None,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorWorldError {
    NullIdentity,
    DuplicateIdentity,
    InvalidBacking,
    HostAllocation,
    SourceLimit,
    StaleActor(ActorReferenceId),
    Busy(ActorReferenceId),
    IncompleteGrowth(ActorSource),
    UnsupportedKind(u32),
    UnsupportedManagerFlag,
    MissingAttachedFrame,
    UnsupportedVtable,
    NotDetector,
    NotRailway,
    NotBridge,
    NotDoor,
    NotTrafficCar,
    NotPumper,
    NotBoxNew,
    NotDynObject,
    NotBottle,
    NotDog,
    NotAirplane,
    NotSeagull,
    NotTurnout,
    NotScatter,
    NotWagon,
    NotIrenka,
    NotPublicPhysics,
    NotClock,
    NotActorShot,
    NotRailGenerator,
    NotRacecam,
    NotCarEx,
    BridgeTableUnavailable,
    BridgeTableTruncated,
    NotHuman,
    NotPlayer,
    NotEntity,
    NotTrafficGenerator,
    HumanData(HumanDataError),
    Program(ProgramError),
    Effect { stage: &'static str, detail: String },
}
#[derive(Debug, PartialEq, Eq)]
pub struct ActorCreationError {
    /// An interrupted constructor has already created this owned identity.
    pub actor: Option<ActorReferenceId>,
    pub source: ActorWorldError,
}
/// Allocate/free the original vector backing. Calls are serialized and must not
/// reenter source mutation. Reads of `world` observe the original header until
/// free completes; context primary commits before active allocation begins.
/// Errors are host availability failures, not recovered native allocator returns.
/// A failed free must retain both allocations for explicit backend recovery.
pub trait ActorCollectionBackend {
    fn allocate_collection(
        &mut self,
        world: &ActorWorld,
        source: ActorSource,
        bytes: u32,
    ) -> Result<ActorStorageId, String>;
    fn free_collection(
        &mut self,
        world: &ActorWorld,
        source: ActorSource,
        old: Option<ActorStorageId>,
    ) -> Result<(), String>;
}
/// Distinguishes a null frame userdata pointer from nonnull userdata whose first
/// actor word is null. Both are accepted by base Init.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameActorData {
    Null,
    Present(Option<ActorReferenceId>),
}
/// Actual frame operations; flags 0x40 are not the script lookup's 0x4ffff.
/// Callbacks may synchronously edit actor state and sources in this live world.
/// Reentering construction/Init/destruction of the same actor is rejected.
/// Backend errors preserve the exact already-applied prefix; they never imply
/// successful frame attachment, virtual release, or gameplay initialization.
pub trait ActorFrameBackend {
    fn init_car_owner(
        &mut self,
        _world: &mut ActorWorld,
        _actor: ActorReferenceId,
        _frame: Option<FrameReferenceId>,
    ) -> Result<bool, String> {
        Err("actual car model Init adapter unavailable".into())
    }
    fn destroy_car_resources(
        &mut self,
        _world: &mut ActorWorld,
        _actor: ActorReferenceId,
    ) -> Result<(), String> {
        Err("actual car model destruction adapter unavailable".into())
    }
    fn frame_is_model(
        &mut self,
        _world: &mut ActorWorld,
        _frame: FrameReferenceId,
    ) -> Result<bool, String> {
        Err("actor frame kind unavailable".into())
    }
    fn stop_model_animation(
        &mut self,
        _world: &mut ActorWorld,
        _frame: FrameReferenceId,
        _index: u32,
    ) -> Result<(), String> {
        Err("model StopAnimation unavailable".into())
    }
    fn actor_data(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
    ) -> Result<FrameActorData, String>;
    fn clear_actor_data(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
    ) -> Result<(), String>;
    fn find_child(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
        name: &[u8],
        flags: u32,
    ) -> Result<Option<FrameReferenceId>, String>;
    fn set_child_enabled(
        &mut self,
        world: &mut ActorWorld,
        child: FrameReferenceId,
        enabled: u32,
    ) -> Result<(), String>;
    fn release_frame(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
    ) -> Result<(), String>;
}
/// Allocator for supported actor factory branches. Returning storage and
/// seed does not construct a frame, BODY or mission payload.
pub trait ActorAllocationBackend {
    fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String>;
    fn allocate_traffic_generator(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, TrafficGeneratorSeed)>, String> {
        Err("traffic generator allocation unavailable".into())
    }
    /// Actual heap effect; content storage is published into the typed actor.
    /// Calls do not reenter actor mutation. Err/unwind may retain a heap lease.
    fn allocate_traffic_backing(
        &mut self,
        _world: &ActorWorld,
        _actor: ActorReferenceId,
        _kind: TrafficBackingKind,
        _bytes: u32,
    ) -> Result<Option<TrafficAllocationId>, String> {
        Err("traffic backing allocation unavailable".into())
    }
    fn allocate_car(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, CarSeed)>, String> {
        Err("car allocation unavailable".into())
    }
    fn allocate_player(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, PlayerSeed)>, String> {
        Err("player allocation unavailable".into())
    }
    fn allocate_entity(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, EntitySeed)>, String> {
        Err("entity allocation unavailable".into())
    }
    fn allocate_railway(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RailwaySeed)>, String> {
        Err("railway allocation unavailable".into())
    }
    /// Kind5 requires actual larger storage and its untouched allocation seed.
    fn allocate_detector(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
        Err("detector allocation unavailable".into())
    }
    /// Kind20 requires actual 0x194-byte storage and its untouched seed.
    fn allocate_bridge(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, BridgeSeed)>, String> {
        Err("bridge allocation unavailable".into())
    }
    /// Kind6 requires actual 0x1b8-byte storage and its untouched seed.
    fn allocate_door(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, DoorSeed)>, String> {
        Err("door allocation unavailable".into())
    }
    /// Kind12 requires actual 0x26c-byte storage and its untouched seed.
    fn allocate_traffic_car(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, TrafficCarSeed)>, String> {
        Err("traffic car allocation unavailable".into())
    }
    /// Kind25 requires actual 0x2ac-byte storage and its untouched seed.
    fn allocate_pumper(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, PumperSeed)>, String> {
        Err("pumper allocation unavailable".into())
    }
    /// Kind35 requires actual 0x3a8-byte storage and its untouched seed.
    fn allocate_box_new(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, BoxNewSeed)>, String> {
        Err("box allocation unavailable".into())
    }
    /// Kind34 requires actual 0x88-byte storage and its untouched seed.
    fn allocate_clock(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, ClockSeed)>, String> {
        Err("clock allocation unavailable".into())
    }
    /// Kind33 requires actual 0x8c-byte storage and its untouched seed.
    fn allocate_actor_shot(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, ActorShotSeed)>, String> {
        Err("actor shot allocation unavailable".into())
    }
    /// Kind38 requires actual 0x84-byte storage and its untouched seed.
    fn allocate_rail_generator(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RailGeneratorSeed)>, String> {
        Err("rail generator allocation unavailable".into())
    }
    /// Kind36 requires actual 0x227c-byte storage and its untouched seed.
    fn allocate_car_ex(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, CarExSeed)>, String> {
        Err("car_ex allocation unavailable".into())
    }
    /// Kind28 requires actual 0x88-byte storage and its untouched seed.
    fn allocate_racecam(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed, RacecamSeed)>, String> {
        Err("racecam allocation unavailable".into())
    }
    /// Kind9 (`C_dyn_object`, `0xc9c` B). Defaults to base actor allocation so
    /// existing host memory backends admit kind 9 without breaking, while
    /// overrides receive the exact native byte extent (`0xc9c`).
    fn allocate_dyn_object(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind10 (`C_bottle`, `0x138` B).
    fn allocate_bottle(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind21 (`C_dog`, `0x310` B).
    fn allocate_dog(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind22 (`C_airplane`, `0x3f0` B).
    fn allocate_airplane(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind23 (`C_seagull`, `0x244` B).
    fn allocate_seagull(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind24 (`C_turnout`, `0x1a0` B).
    fn allocate_turnout(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind29 (`C_scatter`, `0xa0` B).
    fn allocate_scatter(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind30 (`C_wagon`, `0x1a8` B).
    fn allocate_wagon(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind31 (`C_irenka`, `0x10c` B).
    fn allocate_irenka(&mut self, _bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
    /// Kind32 (`C_public_physics`, `0x38c` B).
    fn allocate_public_physics(
        &mut self,
        _bytes: u32,
    ) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.allocate_actor(0x70)
    }
}
/// Native backing/free dependencies. A failed scalar `free_actor` retains its
/// backend lease after object destruction. Traffic's reached resource frees may
/// instead have uncertain post-effect failure, as specified on that method.
pub trait ActorDeallocationBackend {
    /// May Err/unwind after the actual free. The caller latches interruption
    /// before entry and must use explicit host disposal, never replay this free.
    fn free_traffic_backing(
        &mut self,
        _world: &ActorWorld,
        _actor: ActorReferenceId,
        _kind: TrafficBackingKind,
        _allocation: Option<TrafficAllocationId>,
    ) -> Result<(), String> {
        Err("traffic backing free unavailable".into())
    }
    /// Explicit host terminal disposal of still-live actual heap leases. This
    /// must not replay original free callbacks after an uncertain prior effect.
    fn discard_traffic_backings_host(
        &mut self,
        _world: &ActorWorld,
        _actor: ActorReferenceId,
    ) -> Result<(), String> {
        Err("traffic host disposal unavailable".into())
    }
    /// Constructor-domain collections are genuinely empty. The native free
    /// boundary is still called in order, including its null allocation.
    fn free_human_collection(
        &mut self,
        _world: &ActorWorld,
        _actor: ActorReferenceId,
        _slot: HumanResourceSlot,
    ) -> Result<(), String> {
        Err("human empty collection disposal unavailable".into())
    }
    fn free_entity_collection(
        &mut self,
        _world: &ActorWorld,
        _actor: ActorReferenceId,
        _slot: EntityResourceSlot,
    ) -> Result<(), String> {
        Err("entity empty collection disposal unavailable".into())
    }
    /// Scalar free of each actual railway-owned backing, including null. Failed
    /// frees retain the header and backend ownership for explicit recovery.
    fn free_railway_allocation(
        &mut self,
        _world: &ActorWorld,
        _actor: ActorReferenceId,
        _slot: RailwayVectorSlot,
        _allocation: Option<RailwayAllocation>,
    ) -> Result<(), String> {
        Err("railway backing deallocation unavailable".into())
    }
    fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String>;
}
/// One manager+0x90 association record (native stride 0x58). Unknown payload is
/// preserved; the flag-zero destructor branch only reads/clears `actor`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorAssociation {
    OpaqueLegacy {
        prefix: [u8; 80],
        actor: Option<ActorReferenceId>,
        tail: u32,
    },
    Recorded(RecordedActorAssociation),
}
impl ActorAssociation {
    pub fn actor(&self) -> Option<ActorReferenceId> {
        match self {
            Self::OpaqueLegacy { actor, .. } => *actor,
            Self::Recorded(record) => record.actor,
        }
    }
    fn clear_actor(&mut self) {
        match self {
            Self::OpaqueLegacy { actor, .. } => *actor = None,
            Self::Recorded(record) => record.actor = None,
        }
    }
}

#[derive(Debug, Default)]
pub struct ActorManager {
    pub associations: Vec<ActorAssociation>,
    pub records: CutsceneRecordArena,
    pub first: Vec<ActorReferenceId>,
    pub second: Vec<ActorReferenceId>,
}
impl ActorManager {
    /// Bounded flag-zero dependency of the base destructor. Flag-one resource
    /// callbacks and actor userdata cleanup are explicitly unsupported.
    pub fn remove_association(
        &mut self,
        actor: ActorReferenceId,
        flag: bool,
    ) -> Result<(), ActorWorldError> {
        if flag {
            return Err(ActorWorldError::UnsupportedManagerFlag);
        }
        if let Some(index) = self
            .associations
            .iter()
            .position(|r| r.actor() == Some(actor))
        {
            self.associations[index].clear_actor();
            self.associations.remove(index);
        }
        Ok(())
    }
}
/// Opaque lifetime identity of the real mission actor context. Moving the
/// owner preserves it; moving a manager out cannot impersonate this context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorWorldIdentity(u64);
/// Genuine Rust ownership of base actor storage plus separate native-comparable
/// source collections. This does not construct the mission's derived actors.
#[derive(Debug)]
pub struct ActorWorld {
    identity: ActorWorldIdentity,
    /// World-owned non-actor collision objects. GameInitLists keeps their order.
    pub(crate) placed_boxes: std::collections::HashMap<
        crate::game_housekeeping::BoxPlacementRef,
        crate::game_housekeeping::LiveBoxPlacement,
    >,
    actors: Vec<OwnedActor>,
    static_actors: ActorCollection,
    primary: ActorCollection,
    active: ActorCollection,
    /// Host-side player slots. Not `C_game::player`: the game's `GetPlayer()`
    /// is `GameInlineState::player`, which `C_game::Init`'s PlayerSelect
    /// sets. No production path writes these slots yet, so their readers
    /// ([`ActorWorld::set_player_controls_locked`], the `game_player` bit of
    /// the human property read) see no player; natively both read
    /// `GetPlayer()` (mafia-re c894500 game/mission/C_program.cpp:4358,
    /// :4481). Routing them to the session's `player` is still open.
    pub players: [Option<ActorReferenceId>; 2],
    pub actor_count: u32,
    pub attachment_counter: u32,
    pub manager: ActorManager,
    railway_global_byte: Option<u8>,
    car_services: Option<CarActorServices>,
    bridge_table: Option<BridgeTable>,
    bridge_sectors: BridgeSectors,
    bridge_globals: BridgeGlobalState,
    bridge_traffic_registry: TrafficBridgeCarRegistry,
    traffic_tuning: TrafficTuning,
    /// Session `_anim_index_` view (`GAME 0x408760` `GetAnimIndex`), defaulting
    /// to NULL (returning `-1`) until the session installs the initialized table.
    anim_index: crate::player_control::AnimationIndexTable,
    /// When true, the 10 remaining named `C_mission::CreateActor` kinds
    /// (`PERMISSIVE_ORIGINAL_ACTOR_KINDS`) fall back to base `C_actor` (`0x70`
    /// bytes, `ActorVtable::Base`) while preserving their original `word_10`
    /// actor type. Defaults to `false` (strict mode).
    permissive_original_data: bool,
}
impl ActorWorld {
    pub(crate) fn lookup_actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<FrameReferenceId>, LookupError> {
        let i = self
            .index(actor)
            .map_err(|_| LookupError::StaleActor(actor))?;
        if self.actors[i].phase != ActorPhase::Ready {
            return Err(LookupError::Backend("actor lifecycle is incomplete".into()));
        }
        Ok(self.actors[i].state.frame)
    }
    pub fn identity(&self) -> ActorWorldIdentity {
        self.identity
    }
    /// Supply actual admitted initial counter/backing state. Empty sources are
    /// owned here; caller-provided native backing tokens retain their allocator.
    pub fn new(
        actor_count: u32,
        attachment_counter: u32,
        static_backing: SourceBacking,
        primary_backing: SourceBacking,
        active_backing: SourceBacking,
    ) -> Result<Self, ActorWorldError> {
        Ok(Self {
            identity: ActorWorldIdentity(crate::frame_lookup::incarnation()),
            placed_boxes: Default::default(),
            actors: Vec::new(),
            static_actors: ActorCollection::new(static_backing)?,
            primary: ActorCollection::new(primary_backing)?,
            active: ActorCollection::new(active_backing)?,
            players: [None; 2],
            actor_count,
            attachment_counter,
            manager: ActorManager::default(),
            railway_global_byte: None,
            car_services: None,
            bridge_table: None,
            bridge_sectors: BridgeSectors::default(),
            bridge_globals: BridgeGlobalState::default(),
            bridge_traffic_registry: TrafficBridgeCarRegistry::default(),
            traffic_tuning: TrafficTuning::default(),
            anim_index: crate::player_control::AnimationIndexTable::from_existing_entries(None)
                .expect("null animation index"),
            permissive_original_data: false,
        })
    }

    pub fn set_permissive_original_data(&mut self, enabled: bool) {
        self.permissive_original_data = enabled;
    }

    pub fn permissive_original_data(&self) -> bool {
        self.permissive_original_data
    }

    pub fn set_anim_index(&mut self, table: crate::player_control::AnimationIndexTable) {
        self.anim_index = table;
    }

    pub fn anim_index(&self) -> &crate::player_control::AnimationIndexTable {
        &self.anim_index
    }
    fn collection(&self, source: ActorSource) -> &ActorCollection {
        match source {
            ActorSource::Static => &self.static_actors,
            ActorSource::Primary => &self.primary,
            ActorSource::Active => &self.active,
        }
    }
    fn collection_mut(&mut self, source: ActorSource) -> &mut ActorCollection {
        match source {
            ActorSource::Static => &mut self.static_actors,
            ActorSource::Primary => &mut self.primary,
            ActorSource::Active => &mut self.active,
        }
    }
    pub fn source(&self, source: ActorSource) -> &[Option<ActorReferenceId>] {
        &self.collection(source).values
    }
    pub fn backing(&self, source: ActorSource) -> SourceBacking {
        self.collection(source).backing
    }
    pub fn pending_backing(&self, source: ActorSource) -> Option<SourceBacking> {
        self.collection(source).pending
    }
    fn index(&self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        self.actors
            .iter()
            .position(|a| a.lifetime.reference() == actor && a.phase != ActorPhase::Dead)
            .ok_or(ActorWorldError::StaleActor(actor))
    }
    /// Identities of actual live owned incarnations, including stopped prefixes.
    pub fn owned_actor_references(&self) -> impl Iterator<Item = ActorReferenceId> + '_ {
        self.actors
            .iter()
            .filter(|actor| actor.phase != ActorPhase::Dead)
            .map(|actor| actor.lifetime.reference())
    }
    /// Host terminal storage cleanup after every owned actor has died. Context
    /// lists may retain dead references; they carry no additional ownership.
    /// Each successful free commits its empty header before the next call.
    pub fn discard_empty_source_backings<B: ActorCollectionBackend>(
        &mut self,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        if let Some(actor) = self.owned_actor_references().next() {
            return Err(ActorWorldError::Busy(actor));
        }
        for source in [
            ActorSource::Static,
            ActorSource::Primary,
            ActorSource::Active,
        ] {
            if self.collection(source).pending.is_some() {
                return Err(ActorWorldError::IncompleteGrowth(source));
            }
            let storage = self.backing(source).storage;
            backend
                .free_collection(self, source, storage)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "discard_source_backing",
                    detail,
                })?;
            let collection = self.collection_mut(source);
            collection.values.clear();
            collection.backing = SourceBacking {
                storage: None,
                capacity: 0,
            };
        }
        Ok(())
    }
    /// Read-only storage inspection, including retired/interrupted incarnations.
    /// This grants no live actor resolution and cannot mutate retired storage.
    pub fn inspect(&self, actor: ActorReferenceId) -> Option<(ActorPhase, &BaseActorState)> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)
            .map(|a| (a.phase, &a.state))
    }
    pub fn state(&self, actor: ActorReferenceId) -> Result<&BaseActorState, ActorWorldError> {
        Ok(&self.actors[self.index(actor)?].state)
    }
    pub fn state_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut BaseActorState, ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].detector.is_some()
            || self.actors[i].railway.is_some()
            || self.actors[i].public_physics.is_some()
            || self.actors[i].human.is_some()
            || self.actors[i].car.is_some()
            || self.actors[i].traffic.is_some()
        {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        Ok(&mut self.actors[i].state)
    }
    /// Scene-stream load marker: flags one byte of base storage loaded.
    /// Related to Game.exe 0x547220 SetFromMission (working name,
    /// mafia-re game/actors/C_actor.h:272); the native from_mission field
    /// offset is unevidenced, so this helper takes no function credit for
    /// that RVA. This shared byte store does not expose derived storage or
    /// perform GameInit.
    pub fn mark_scene_loaded(&mut self, actor: ActorReferenceId) -> Result<(), ActorWorldError> {
        self.ready(actor)?;
        self.state_mut_inner(actor)?.byte_66 = 1;
        Ok(())
    }
    pub(crate) fn state_mut_inner(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut BaseActorState, ActorWorldError> {
        let i = self.index(actor)?;
        Ok(&mut self.actors[i].state)
    }
    /// Mutable actual attachment for shared base callbacks. Derived vtable/kind
    /// identity remains protected; native Init rereads this frame between calls.
    pub fn actor_frame_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut Option<FrameReferenceId>, ActorWorldError> {
        Ok(&mut self.state_mut_inner(actor)?.frame)
    }
    pub fn phase(&self, actor: ActorReferenceId) -> Result<ActorPhase, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].phase)
    }
    fn ready(&self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].phase != ActorPhase::Ready {
            return Err(ActorWorldError::Busy(actor));
        }
        Ok(i)
    }
    fn append<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        source: ActorSource,
        actor: Option<ActorReferenceId>,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let c = self.collection(source);
        if c.pending.is_some() {
            return Err(ActorWorldError::IncompleteGrowth(source));
        }
        let len = c.values.len();
        if len >= MAX_ACTOR_SOURCES {
            return Err(ActorWorldError::SourceLimit);
        }
        if len == c.backing.capacity {
            let capacity = len
                .checked_add(len.max(1))
                .filter(|n| *n <= MAX_ACTOR_SOURCES)
                .ok_or(ActorWorldError::SourceLimit)?;
            // Host storage is admitted before calling the native allocation dependency.
            self.collection_mut(source)
                .values
                .try_reserve(capacity - len)
                .map_err(|_| ActorWorldError::HostAllocation)?;
            let storage = backend
                .allocate_collection(self, source, (capacity * 4) as u32)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "allocate_collection",
                    detail,
                })?;
            let new_backing = SourceBacking {
                storage: Some(storage),
                capacity,
            };
            self.collection_mut(source).pending = Some(new_backing);
            let old = self.collection(source).backing.storage;
            backend
                .free_collection(self, source, old)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_collection",
                    detail,
                })?;
            let c = self.collection_mut(source);
            c.backing = new_backing;
            c.pending = None;
        }
        self.collection_mut(source).values.push(actor);
        Ok(())
    }
    /// Native static registration skips null and reverse-deduplicates pointers.
    pub fn add_actor_to_global<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        actor: Option<ActorReferenceId>,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let Some(actor) = actor else {
            return Ok(());
        };
        self.index(actor)?;
        if self
            .static_actors
            .values
            .iter()
            .rev()
            .any(|a| *a == Some(actor))
        {
            return Ok(());
        }
        self.append(ActorSource::Static, Some(actor), backend)
    }
    /// Static erasure fills the selected slot with the old final pointer.
    pub fn del_actor_from_global(&mut self, actor: Option<ActorReferenceId>) {
        if let Some(i) = self.static_actors.values.iter().rposition(|a| *a == actor) {
            self.static_actors.values.swap_remove(i);
        }
    }
    /// GAME 0x407fb0 (RVA 0x7fb0) C_actor::IsGlobalActor (mafia-re 113b5b6
    /// game/actors/C_actor.cpp:1667-1679): false for a null actor, else a
    /// reverse scan of the static (global) collection for the identity.
    /// Stale or unknown identities simply miss.
    pub fn is_global_actor(&self, actor: Option<ActorReferenceId>) -> bool {
        let Some(actor) = actor else {
            return false;
        };
        self.static_actors
            .values
            .iter()
            .rev()
            .any(|slot| *slot == Some(actor))
    }
    /// GAME 0x47b000 (RVA 0x7b000) C_actor::GetGlobalActors (mafia-re
    /// 113b5b6 game/actors/C_actor.h:442-445): the native returns the whole
    /// global_actors vector by reference; this is the live-entry count
    /// projection over the static collection. The vector itself stays with
    /// the collection owner; see add_actor_to_global/del_actor_from_global.
    pub fn global_actor_count(&self) -> usize {
        self.static_actors
            .values
            .iter()
            .filter(|a| a.is_some())
            .count()
    }
    /// Context AddActor returns immediately for a primary duplicate, including
    /// an attempted false-to-true active promotion.
    pub fn add_actor<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        actor: Option<ActorReferenceId>,
        active: bool,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        if let Some(a) = actor {
            self.index(a)?;
        }
        if self.primary.values.iter().rev().any(|a| *a == actor) {
            return Ok(());
        }
        self.append(ActorSource::Primary, actor, backend)?;
        if active && !self.active.values.iter().rev().any(|a| *a == actor) {
            self.append(ActorSource::Active, actor, backend)?;
        }
        Ok(())
    }
    /// Membership erasure preserves survivor order and never destroys an actor.
    /// The return predicate reports primary removal, including active-only cases.
    pub fn unload_actor(&mut self, actor: Option<ActorReferenceId>) -> bool {
        let primary = self.primary.values.iter().rposition(|a| *a == actor);
        if let Some(i) = primary {
            self.primary.values.remove(i);
        }
        if let Some(i) = self.active.values.iter().rposition(|a| *a == actor) {
            self.active.values.remove(i);
        }
        primary.is_some()
    }
    /// The constructor stores only evidenced fields, then increments the global
    /// count before static registration. Interrupted registration retains actor
    /// storage and its identity in Constructing phase, never a usable lookup actor.
    pub fn construct_base<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        seed: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        self.construct_base_with_railway(identity, seed, None, backend)
    }
    fn construct_base_with_railway<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        seed: BaseActorSeed,
        railway: Option<RailwayState>,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        let fail = |source| ActorCreationError {
            actor: None,
            source,
        };
        if identity == 0 {
            return Err(fail(ActorWorldError::NullIdentity));
        }
        if self
            .actors
            .iter()
            .any(|a| a.phase != ActorPhase::Dead && a.lifetime.reference().identity() == identity)
        {
            return Err(fail(ActorWorldError::DuplicateIdentity));
        }
        if self.actors.len() >= MAX_ACTOR_SOURCES {
            return Err(fail(ActorWorldError::SourceLimit));
        }
        self.actors
            .try_reserve(1)
            .map_err(|_| fail(ActorWorldError::HostAllocation))?;
        let lifetime = ActorLifetime::for_existing(identity);
        let actor = lifetime.reference();
        self.actors.push(OwnedActor {
            lifetime,
            state: BaseActorState::construct(seed),
            phase: ActorPhase::Constructing,
            program_dispatch_leased: false,
            detector: None,
            railway,
            bridge: None,
            door: None,
            traffic_car: None,
            pumper: None,
            box_new: None,
            dyn_object: None,
            bottle: None,
            dog: None,
            airplane: None,
            seagull: None,
            turnout: None,
            scatter: None,
            wagon: None,
            irenka: None,
            public_physics: None,
            human: None,
            player: None,
            entity: None,
            car: None,
            car_ex: None,
            clock: None,
            actor_shot: None,
            rail_generator: None,
            rail_generator_data: None,
            racecam: None,
            racecam_camera: None,
            traffic: None,
        });
        self.actor_count = self.actor_count.wrapping_add(1);
        self.add_actor_to_global(Some(actor), backend)
            .map_err(|source| ActorCreationError {
                actor: Some(actor),
                source,
            })?;
        let i = self.index(actor).expect("constructor owns actor");
        self.actors[i].phase = ActorPhase::Ready;
        Ok(actor)
    }
    /// Reached cutscene-manager attach, preserving the existing manager lists.
    /// Only the proven base/Car virtual flag operations are admitted; other
    /// classes retain list/userdata/flag effects before their virtual guard.
    pub fn attach_recorded_actor(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), ActorWorldError> {
        self.ready(actor)?;
        if self.manager.first.contains(&actor) || self.manager.second.contains(&actor) {
            return Ok(());
        }
        self.manager
            .first
            .try_reserve(1)
            .map_err(|_| ActorWorldError::HostAllocation)?;
        self.manager.first.push(actor);
        self.state_mut_inner(actor)?.user_data = ActorUserData::Null;
        self.state_mut_inner(actor)?.flags |= 0x10;
        if !matches!(
            self.state(actor)?.vtable,
            ActorVtable::Base | ActorVtable::Car
        ) {
            return Err(ActorWorldError::Effect {
                stage: "recorded_actor_virtual_mode",
                detail: "derived recording mode callbacks unavailable".into(),
            });
        }
        // Actual base virtual7(true), then virtual6(false). Reread live flags
        // at each operation; these native leaves invoke no external callbacks.
        let flags = self.state(actor)?.flags;
        if flags & 1 == 0 {
            self.state_mut_inner(actor)?.flags = flags | 4;
        }
        let flags = self.state(actor)?.flags;
        self.state_mut_inner(actor)?.flags = flags & !0x0a;
        Ok(())
    }
    pub fn set_recorded_actor_data(
        &mut self,
        actor: ActorReferenceId,
        record: RecordedActorId,
    ) -> Result<(), ActorWorldError> {
        self.ready(actor)?;
        self.manager
            .records
            .record(&record)
            .map_err(|error| ActorWorldError::Effect {
                stage: "recorded_actor_data",
                detail: format!("{error:?}"),
            })?;
        self.state_mut_inner(actor)?.user_data = ActorUserData::Recorded(record);
        Ok(())
    }
    pub fn append_recorded_association(
        &mut self,
        association: RecordedActorAssociation,
    ) -> Result<(), ActorWorldError> {
        if let Some(record) = &association.record {
            self.manager
                .records
                .record(record)
                .map_err(|error| ActorWorldError::Effect {
                    stage: "recorded_actor_association",
                    detail: format!("{error:?}"),
                })?;
        }
        self.manager
            .associations
            .try_reserve(1)
            .map_err(|_| ActorWorldError::HostAllocation)?;
        self.manager
            .associations
            .push(ActorAssociation::Recorded(association));
        Ok(())
    }
    /// Explicit host source context. It must be supplied before car construction;
    /// it does not assert an original process random state or run GameInit.
    pub fn configure_car_resources(&mut self, random_seed: u32) -> Result<(), ActorWorldError> {
        if self.car_services.is_some() {
            return Err(ActorWorldError::InvalidBacking);
        }
        self.car_services =
            Some(
                CarActorServices::new(random_seed).map_err(|detail| ActorWorldError::Effect {
                    stage: "car_resources",
                    detail,
                })?,
            );
        Ok(())
    }
    /// Run the Init tyre load on the configured mission car services.
    pub(crate) fn load_car_tyres_for_init(
        &mut self,
        installation: &lhr_assets::Installation,
    ) -> Result<bool, String> {
        self.car_services
            .as_mut()
            .ok_or("Init LoadTyres: mission car services unavailable")?
            .load_tyres_for_init(installation)
    }
    /// Publish startup definitions to the same services used by mission cars.
    /// The caller establishes that startup definition intake was reached.
    pub(crate) fn load_car_materials_for_init(
        &mut self,
        tables: &GameDefinitionTables,
    ) -> Result<(), String> {
        self.car_services
            .as_mut()
            .ok_or("Init LoadMaterials: mission car services unavailable")?
            .load_materials_for_init(tables)
    }
    /// Run the reached Init particle load on the shared mission car services.
    /// The services are required before any emitter is created.
    pub(crate) fn load_car_particles_for_init(
        &mut self,
        definitions: &GameDefinitionTables,
        owners: &mut crate::car_particles::CarParticleOwners<'_, '_>,
    ) -> Result<bool, String> {
        self.car_services
            .as_mut()
            .ok_or("Init LoadParticles: mission car services unavailable")?
            .load_particles_for_init(definitions, owners)
    }
    /// Host terminal cleanup: C_Vehicle::CloseParticles (GAME 0x4c5f80) over
    /// the shared car tables while the Scene and its sectors still live.
    /// Natively it runs only in `CloseSystem` (mafia-re c894500
    /// game/Main.cpp:1324) and Init's next LoadParticles; a session owns its
    /// arena, so its emitters must go before the Scene is released. No
    /// services means no particle table was ever published.
    pub fn close_car_particles_host(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
    ) -> Result<(), String> {
        match self.car_services.as_mut() {
            Some(services) => services.close_particles(arena),
            None => Ok(()),
        }
    }
    /// Diagnostic: published `v_particle` records and the live emitters the
    /// shared car tables own. None before LoadParticles published a table.
    pub fn car_particle_counts(&self) -> Option<(usize, usize)> {
        self.car_services.as_ref()?.particle_counts()
    }
    pub fn retained_car_particle_frames(&self) -> usize {
        self.car_services
            .as_ref()
            .map_or(0, CarActorServices::interrupted_particle_frames)
    }
    pub fn live_car_table_allocation_count(&self) -> usize {
        self.car_services
            .as_ref()
            .map_or(0, CarActorServices::table_allocations)
    }
    #[cfg(test)]
    pub(crate) fn first_tyre_surface_for_test(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        installation: &lhr_assets::Installation,
    ) -> [u32; 3] {
        use crate::vehicle_init::VehicleInitBackend;
        self.car_services
            .as_mut()
            .unwrap()
            .with_precision(|services| {
                let mut backend = services.init_backend(arena, Some(installation));
                let surface =
                    crate::vehicle_dynamics_prepare::material_record(&mut backend, 1, 0).unwrap();
                [0, 4, 12].map(|offset| backend.read_word(surface + offset).unwrap())
            })
    }
    /// Inspector only: includes dead/interrupted actual owners without reviving
    /// them, and validates each pointer against its non-reused backend lease.
    pub fn inspect_car_init_temporaries(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Vec<crate::car_actor::CarInitTemporaryDiagnostic>, ActorWorldError> {
        let car = self
            .inspect_car(actor)
            .ok_or(ActorWorldError::UnsupportedVtable)?;
        let Some(services) = self.car_services.as_ref() else {
            return Ok(Vec::new());
        };
        car.init_temporaries(services)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "car_init_temporaries",
                detail,
            })
    }
    pub fn live_car_track_count(&self) -> usize {
        self.car_services
            .as_ref()
            .map_or(0, CarActorServices::cached_tracks)
    }
    /// Explicit terminal host resource disposal, after actual car destruction.
    /// This releases the retained source cache; it executes no original GameDone.
    pub fn discard_car_services_host(&mut self) -> Result<(), ActorWorldError> {
        if let Some(owner) = self
            .actors
            .iter()
            .find(|owner| owner.car.is_some() && owner.phase != ActorPhase::Dead)
        {
            return Err(ActorWorldError::Busy(owner.lifetime.reference()));
        }
        if let Some(services) = self.car_services.as_mut() {
            for owner in &mut self.actors {
                if let Some(car) = &mut owner.car {
                    car.discard_init_temporaries_host(services)
                        .map_err(|detail| ActorWorldError::Effect {
                            stage: "car_init_temporary_host_discard",
                            detail,
                        })?;
                }
            }
            services
                .discard_tables_host()
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "car_table_host_discard",
                    detail,
                })?;
        }
        if self
            .car_services
            .as_ref()
            .is_some_and(|services| services.allocations() != 0)
        {
            return Err(ActorWorldError::Effect {
                stage: "car_service_host_discard",
                detail: "actual vehicle heap allocations remain owned".into(),
            });
        }
        for owner in &mut self.actors {
            if let Some(car) = &mut owner.car {
                car.discard_source_host();
            }
        }
        self.car_services = None;
        Ok(())
    }
    pub fn live_car_allocation_count(&self) -> usize {
        self.car_services
            .as_ref()
            .map_or(0, CarActorServices::allocations)
            + self
                .actors
                .iter()
                .filter_map(|owner| owner.car.as_ref())
                .map(CarActorState::retained_source_allocation_count)
                .sum::<usize>()
    }
    /// Read-only inspection of the retained actual tail, including dead and
    /// interrupted owners. This does not restore semantic actor liveness.
    pub fn inspect_car(&self, actor: ActorReferenceId) -> Option<&CarActorState> {
        self.actors
            .iter()
            .find(|owner| owner.lifetime.reference() == actor)?
            .car
            .as_ref()
    }
    pub fn car(&self, actor: ActorReferenceId) -> Result<&CarActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .car
            .as_ref()
            .ok_or(ActorWorldError::UnsupportedVtable)
    }
    pub fn car_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut CarActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)
    }
    /// Visit each active car and the shared vehicle services in one pass.
    /// Neither the actor list nor another car can be borrowed by the visitor.
    pub(crate) fn try_for_each_active_car(
        &mut self,
        mut visit: impl FnMut(
            ActorReferenceId,
            &BaseActorState,
            &mut CarActorState,
            &mut CarActorServices,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
        for owner in &mut self.actors {
            let Some(car) = &mut owner.car else { continue };
            if owner.phase == ActorPhase::Dead
                || owner.state.act_state() != ACTSTATE_ACTIVE
                || !car.game_init_entered()
            {
                continue;
            }
            let services = self
                .car_services
                .as_mut()
                .ok_or("car resources unavailable")?;
            visit(owner.lifetime.reference(), &owner.state, car, services)?;
        }
        Ok(())
    }
    pub(crate) fn car_and_services(
        &self,
        actor: ActorReferenceId,
    ) -> Result<(&CarActorState, &CarActorServices), ActorWorldError> {
        let car = self.car(actor)?;
        let services = self
            .car_services
            .as_ref()
            .ok_or(ActorWorldError::InvalidBacking)?;
        Ok((car, services))
    }
    pub(crate) fn car_and_services_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(&mut CarActorState, &mut CarActorServices), ActorWorldError> {
        let i = self.index(actor)?;
        let services = self.car_services.as_mut().ok_or(ActorWorldError::Effect {
            stage: "car_resources",
            detail: "Game car resource context unavailable".into(),
        })?;
        let car = self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?;
        Ok((car, services))
    }
    pub fn construct_car<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: CarSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        if self.car_services.is_none() {
            return Err(ActorCreationError {
                actor: None,
                source: ActorWorldError::Effect {
                    stage: "car_resources",
                    detail: "Game car resource context unavailable".into(),
                },
            });
        }
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed base actor");
        self.actors[i].phase = ActorPhase::Constructing;
        let result = (|| {
            let state = CarActorState::allocation(actor, seed).map_err(|detail| {
                ActorWorldError::Effect {
                    stage: "car_allocation",
                    detail,
                }
            })?;
            self.actors[i].car = Some(state);
            let services = self.car_services.as_mut().ok_or(ActorWorldError::Effect {
                stage: "car_resources",
                detail: "Game car resource context unavailable".into(),
            })?;
            let owner = &mut self.actors[i];
            let base = &mut owner.state;
            owner
                .car
                .as_mut()
                .ok_or(ActorWorldError::UnsupportedVtable)?
                .construct(services, || {
                    base.vtable = ActorVtable::Car;
                    base.word_10 = 4;
                    Ok(())
                })
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "car_constructor",
                    detail,
                })
        })();
        result.map_err(|source| ActorCreationError {
            actor: Some(actor),
            source,
        })?;
        self.actors[i].phase = ActorPhase::Ready;
        Ok(actor)
    }
    /// Actual shared-arena adapter entry. Base attachment remains the same
    /// ActorWorld operation, between the native car prelude and caller suffix.
    pub(crate) fn init_car_on_arena(
        &mut self,
        actor: ActorReferenceId,
        frame: Option<FrameReferenceId>,
        arena: &mut crate::model_loading::ModelArena,
        installation: Option<&lhr_assets::Installation>,
        default_c_locale: bool,
    ) -> Result<bool, ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].phase != ActorPhase::Initializing {
            return Err(ActorWorldError::Busy(actor));
        }
        let model = self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?
            .prepare_init(
                self.car_services
                    .as_mut()
                    .ok_or(ActorWorldError::InvalidBacking)?,
                arena,
                frame,
            )
            .map_err(|detail| ActorWorldError::Effect {
                stage: "car_init_prelude",
                detail,
            })?;
        let Some(frame) = frame else {
            return Ok(false);
        };
        if !self.init_inner(
            actor,
            frame,
            &mut crate::actor_frames::ModelActorFrames::borrow(arena, default_c_locale),
        )? {
            return Ok(false);
        }
        let services = self
            .car_services
            .as_mut()
            .ok_or(ActorWorldError::InvalidBacking)?;
        self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?
            .finish_init(services, arena, installation, model)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "car_init",
                detail,
            })
    }
    /// Shared `C_car::LoadData` (GAME 0x41e070) / `C_car_ex::LoadData`
    /// (GAME 0x42f110 / RVA 0x2f110, `mafia-re` `game/vehicles/C_car_ex.cpp:226-229`
    /// and `C_car.cpp:790-814`): `C_car_ex::LoadData` delegates directly to
    /// `C_car::LoadData(chunk) ? true : false`, reading version (`1`),
    /// compressed size (bounded against host OOM), `COMP` decoding,
    /// `ReadSaveStruct`, and `InitCar(&car_init, 0)` for both kind 4 (`Car`)
    /// and kind 36 (`CarEx`).
    pub fn load_car_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
        arena: &mut crate::model_loading::ModelArena,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].car.is_none()
            || !matches!(
                self.actors[i].state.vtable,
                ActorVtable::Car | ActorVtable::CarEx
            )
        {
            // CarEx without its car half reports the kind error; anything
            // else keeps the generic vtable error.
            if self.actors[i].state.vtable == ActorVtable::CarEx {
                return Err(ActorWorldError::NotCarEx);
            }
            return Err(ActorWorldError::UnsupportedVtable);
        }
        let car_services = self
            .car_services
            .as_mut()
            .ok_or(ActorWorldError::InvalidBacking)?;
        self.actors[i].phase = ActorPhase::Loading;
        let result = match self.actors[i].car.as_mut() {
            Some(car) => car
                .load_source(car_services, arena, reader)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "car_load_data",
                    detail,
                }),
            None => Err(ActorWorldError::UnsupportedVtable),
        };
        self.actors[i].phase = if result.is_err() {
            ActorPhase::LoadingInterrupted
        } else {
            ActorPhase::Ready
        };
        result
    }
    pub(crate) fn destroy_car_on_arena(
        &mut self,
        actor: ActorReferenceId,
        arena: &mut crate::model_loading::ModelArena,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].phase != ActorPhase::Destroying {
            return Err(ActorWorldError::Busy(actor));
        }
        if let Some(reference) = self.actors[i].state.frame {
            let key = crate::frame_transform::FrameKey(reference.identity());
            if arena.lookup_reference(key) != reference || arena.frame(key).is_err() {
                return Err(ActorWorldError::Effect {
                    stage: "car_destructor_arena",
                    detail: "foreign or stale actual base frame".into(),
                });
            }
        }
        self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?
            .destroy_derived(
                self.car_services
                    .as_mut()
                    .ok_or(ActorWorldError::InvalidBacking)?,
                arena,
            )
            .map_err(|detail| ActorWorldError::Effect {
                stage: "car_destructor",
                detail,
            })
    }
    pub fn destroy_car<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::InitializationInterrupted
                | ActorPhase::LoadingInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].car.is_none() {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        let vtable = self.actors[i].state.vtable;
        if !matches!(vtable, ActorVtable::Car | ActorVtable::CarEx) {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = vtable;
        let result = frames
            .destroy_car_resources(self, actor)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "car_destructor",
                detail,
            })
            .and_then(|()| self.destroy_base_inner(actor, frames));
        if result.is_err() {
            let i = self.index(actor)?;
            self.actors[i].phase = ActorPhase::DestructionInterrupted;
        }
        result
    }
    pub fn delete_car<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_car(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_car",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Shared C_car/C_car_ex virtual Release: the car_ex tail carries no
    /// native free, so the car deleting wrapper retires both owners.
    pub fn release_car<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Car | ActorVtable::CarEx
        ) {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_car(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    /// Base registration completes before the embedded source program and
    /// detector vtables are installed. No compiler/GameInit is invoked.
    pub fn construct_detector<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        mut seed: DetectorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        let program_address = identity.checked_add(0x70).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        identity.checked_add(0x127).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        seed.program.address_high_byte = (program_address >> 24) as u8;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructor owns actor");
        let mut program = CProgram::construct(seed.program);
        program.set_detector_vtable();
        self.actors[i].detector = Some(DetectorState {
            program: Some(program),
            // The ctor (GAME 0x432880, mafia-re c894500
            // game/actors/C_detector.cpp:18-22) writes none of +0xdc..+0xdf
            // or +0x118..+0x124: they keep the allocation's bytes until
            // C_detector::GameInit (GAME 0x432a00) clears them.
            signal: seed.bytes_d8_ef[0xdc - 0xd8] != 0,
            wait_for_use: seed.bytes_d8_ef[0xdd - 0xd8] != 0,
            using_object: None,
            wait_for_hit: seed.bytes_d8_ef[0xde - 0xd8] != 0,
            dyn_colls: seed.bytes_d8_ef[0xdf - 0xd8] != 0,
            collisions: DetectorCollisionWords::from_seed(seed.bytes_118_127),
            hit_collisions: Default::default(),
            bytes_d8_ef: seed.bytes_d8_ef,
            word_f0: 0,
            word_f4: seed.word_f4,
            words_f8_100: [0; 3],
            byte_104: 0,
            bytes_105_107: seed.bytes_105_107,
            words_108_114: [0; 4],
        });
        self.actors[i].state.vtable = ActorVtable::Detector;
        self.actors[i].state.word_10 = 5;
        Ok(actor)
    }
    pub fn detector(&self, actor: ActorReferenceId) -> Result<&DetectorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .detector
            .as_ref()
            .ok_or(ActorWorldError::NotDetector)
    }
    /// Read-only source ownership inspection, including retired/interrupted actors.
    pub fn inspect_detector(&self, actor: ActorReferenceId) -> Option<&DetectorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .detector
            .as_ref()
    }
    /// Original C_detector::GetSignal (mafia-re game/actors/C_detector.h:60-64,
    /// GAME 0x47b750, read by the C_program ISSIGNAL case
    /// game/mission/C_program.cpp:3351-3365): read the detector +0xdc signal
    /// bit from the live owner. Const read with host liveness only
    /// (Dead actors report StaleActor); no Ready-phase requirement and no
    /// base-byte effect, matching the single-load native body.
    pub fn detector_signal(&self, actor: ActorReferenceId) -> Result<bool, ActorWorldError> {
        Ok(self.detector(actor)?.get_signal())
    }
    /// Original C_detector::SetSignal (mafia-re game/actors/C_detector.h:65-71,
    /// GAME 0x47b760, stored by the C_program SETSIGNAL case
    /// game/mission/C_program.cpp:3341-3350 dispatching C_program::Process
    /// GAME 0x46d3b0):
    /// clear the base C_actor +0x65 byte, then store the detector +0xdc signal
    /// bit. The +0x65 byte is BaseActorState::bytes_64_65[1]; the sibling +0x64
    /// byte is untouched, matching the single-byte native store. Requires a
    /// Ready actor so construction/loading reentry stays rejected; the native
    /// body itself performs no phase check.
    pub fn set_detector_signal(
        &mut self,
        actor: ActorReferenceId,
        on: bool,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].detector.is_none() {
            return Err(ActorWorldError::NotDetector);
        }
        self.actors[i].state.bytes_64_65[1] = 0;
        if let Some(detector) = self.actors[i].detector.as_mut() {
            detector.set_signal(on);
        }
        Ok(())
    }
    /// Original C_detector +0xd8 human-type mask (mafia-re
    /// game/actors/C_detector.h:73-75; LoadData C_detector.cpp:73-82) for the
    /// DETECTOR_INRANGE scan (C_detector.cpp:205-227, GAME RVA 0x33d10): the
    /// bit mask of C_human::human_type values (C_human.h:951-954) the scan
    /// counts. Const read with host liveness only, like detector_signal; a
    /// non-detector reports NotDetector (the owner is implicit here, so there
    /// is no ISSIGNAL-style silent gate). LoadData stores the mask into
    /// bytes_d8_ef[..4], which data_d8 reads back.
    pub fn detector_human_types(&self, actor: ActorReferenceId) -> Result<u32, ActorWorldError> {
        Ok(self.detector(actor)?.data_d8())
    }
    /// Original DETECTOR_INRANGE candidate gate (mafia-re 113b5b6
    /// game/actors/C_detector.cpp:216-217) for one enumerated actor:
    /// ACTOR_ENTITY/ACTOR_PLAYER with a human record. None is the native type
    /// gate (the scan skips the actor). Some carries the live attached frame
    /// (None for a frameless host-only actor, which the scan skips like
    /// GETACTORSDIST instead of dereferencing null) and the live
    /// C_human::human_type mask. Stale actors propagate; no Ready-phase
    /// requirement, matching the scan's unconditional enumeration.
    pub fn detector_inrange_candidate(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<(Option<FrameReferenceId>, u32)>, ActorWorldError> {
        let i = self.index(actor)?;
        let entry = &self.actors[i];
        if !matches!(
            entry.state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Ok(None);
        }
        let Some(human) = entry.human.as_ref() else {
            return Ok(None);
        };
        Ok(Some((entry.state.frame, human.human_type_mask())))
    }
    /// Original C_detector collision-arm flags at +0xde/+0xdf (mafia-re
    /// game/actors/C_detector.h:79-84) for the WAITFORHIT, CREATEDYNCOLL and
    /// ERASEDYNCOLL Process arms. Const read with host liveness only, like
    /// detector_signal; a non-detector reports NotDetector.
    pub fn detector_collision_flags(
        &self,
        actor: ActorReferenceId,
    ) -> Result<crate::script_lookup::DetectorCollisionFlags, ActorWorldError> {
        let detector = self.detector(actor)?;
        Ok(crate::script_lookup::DetectorCollisionFlags {
            wait_for_hit: detector.wait_for_hit,
            dyn_colls: detector.dyn_colls,
        })
    }
    /// Store for the flags above, after the arm's condition read. Requires a
    /// Ready actor like set_detector_signal so construction/loading reentry
    /// stays rejected.
    pub fn set_detector_collision_flags(
        &mut self,
        actor: ActorReferenceId,
        flags: crate::script_lookup::DetectorCollisionFlags,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        let detector = self.actors[i]
            .detector
            .as_mut()
            .ok_or(ActorWorldError::NotDetector)?;
        detector.wait_for_hit = flags.wait_for_hit;
        detector.dyn_colls = flags.dyn_colls;
        Ok(())
    }
    pub fn railway_global_byte(&self) -> Option<u8> {
        self.railway_global_byte
    }
    /// Genuine base registration precedes construction of the larger derived
    /// allocation. Tail bytes remain separately owned, never aliased as base.
    pub fn construct_railway<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: RailwaySeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x36f).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base_with_railway(
            identity,
            base,
            Some(RailwayState::allocation(seed)),
            backend,
        )?;
        let i = self.index(actor).expect("constructed railway owner");
        self.actors[i]
            .railway
            .as_mut()
            .ok_or(ActorCreationError {
                actor: Some(actor),
                source: ActorWorldError::NotRailway,
            })?
            .complete_constructor(identity);
        self.actors[i].state.vtable = ActorVtable::Railway;
        self.actors[i].state.word_10 = 8;
        self.railway_global_byte = Some(0);
        Ok(actor)
    }
    pub fn railway(&self, actor: ActorReferenceId) -> Result<&RailwayState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .railway
            .as_ref()
            .ok_or(ActorWorldError::NotRailway)
    }
    pub fn railway_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut RailwayState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .railway
            .as_mut()
            .ok_or(ActorWorldError::NotRailway)
    }
    pub fn inspect_railway(&self, actor: ActorReferenceId) -> Option<&RailwayState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .railway
            .as_ref()
    }
    /// Genuine C_bridge construction: the caller's base owner plus the exact
    /// derived constructor bytes for kind 20 (0x194 bytes, vtable 0x625588).
    pub fn construct_bridge<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: BridgeSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x193).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed bridge owner");
        let mut state = BridgeState::allocation(seed);
        state.complete_constructor(identity);
        self.actors[i].bridge = Some(state);
        self.actors[i].state.vtable = ActorVtable::Bridge;
        self.actors[i].state.word_10 = 20;
        Ok(actor)
    }
    pub fn bridge(&self, actor: ActorReferenceId) -> Result<&BridgeState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .bridge
            .as_ref()
            .ok_or(ActorWorldError::NotBridge)
    }
    pub fn inspect_bridge(&self, actor: ActorReferenceId) -> Option<&BridgeState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .bridge
            .as_ref()
    }
    /// Shared ferry table retained from the session's tables\parnik.def read.
    /// A missing file stays absent here; only an arriving bridge record turns
    /// that absence into a LoadData error, matching the native per-call load.
    pub fn configure_bridge_table(&mut self, bytes: Option<Vec<u8>>) {
        self.bridge_table = bytes.map(BridgeTable::from_file);
    }
    pub fn bridge_table(&self) -> Option<&BridgeTable> {
        self.bridge_table.as_ref()
    }
    pub fn bridge_sectors(&self) -> &BridgeSectors {
        &self.bridge_sectors
    }
    /// Original C_bridge::LoadData reads no scene2 payload: it opens
    /// tables\parnik.def and retains the header plus 0x2a0 bytes in shared
    /// storage. The table must have been configured through
    /// configure_bridge_table (the session reads it from the installation on
    /// this path); an absent table fails closed here, matching the native
    /// failed open. Zero payload bytes are consumed here; the enclosing chunk
    /// reader skips the record by its declared extent, as for kind 1.
    pub fn load_bridge_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].bridge.is_none() || self.actors[i].state.vtable != ActorVtable::Bridge {
            return Err(ActorWorldError::NotBridge);
        }
        let bytes = self
            .bridge_table
            .as_ref()
            .map(|table| table.bytes().len())
            .ok_or(ActorWorldError::BridgeTableUnavailable)?;
        if bytes < 8 {
            return Err(ActorWorldError::BridgeTableTruncated);
        }
        self.actors[i].phase = ActorPhase::Ready;
        Ok(0)
    }
    /// Original C_bridge::Init tail after the base init: record the resolved
    /// sibling flap frame, the model-name L-flag and, unless the flag skips
    /// it, the shared sector refresh. A missing sibling fails closed like the
    /// native null FindFrame result. The name derivation itself lives with
    /// the bridge helpers; only resolved identities cross here.
    pub fn init_bridge_linked(
        &mut self,
        actor: ActorReferenceId,
        sibling: Option<FrameReferenceId>,
        model_starts_with_l: bool,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].bridge.is_none() || self.actors[i].state.vtable != ActorVtable::Bridge {
            return Err(ActorWorldError::NotBridge);
        }
        let Some(sibling) = sibling else {
            return Ok(false);
        };
        let bridge = self.actors[i].bridge.as_mut().expect("admitted bridge");
        bridge.set_other_frame(sibling);
        if model_starts_with_l {
            bridge.set_model_l_flag(0);
        } else {
            bridge.set_model_l_flag(1);
            self.bridge_sectors.refresh();
            self.bridge_globals.init_refresh();
        }
        Ok(true)
    }
    pub fn release_bridge<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].bridge.is_none() || self.actors[i].state.vtable != ActorVtable::Bridge {
            return Err(ActorWorldError::NotBridge);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_bridge(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_bridge<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].bridge.is_none() {
            return Err(ActorWorldError::NotBridge);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Bridge;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_bridge<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_bridge(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_bridge",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_door construction: the caller's base owner plus the
    /// derived constructor for kind 6 (0x1b8 bytes, vtable 0x623b20; see
    /// [`DoorState::construct`]), whose default sound names go into the
    /// door's own members.
    pub fn construct_door<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: DoorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x1b7).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed door owner");
        self.actors[i].door = Some(DoorState::construct(&seed, actor));
        self.actors[i].state.vtable = ActorVtable::Door;
        self.actors[i].state.word_10 = crate::door_actor::ACTOR_DOOR;
        Ok(actor)
    }
    pub fn door(&self, actor: ActorReferenceId) -> Result<&DoorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .door
            .as_ref()
            .ok_or(ActorWorldError::NotDoor)
    }
    /// Script `DOOR_LOCK` (`39`, `C_program.cpp:3618`): directly mutates
    /// `DoorState::locked` on the target `ActorVtable::Door`.
    pub fn set_door_locked(
        &mut self,
        actor: ActorReferenceId,
        locked: bool,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].state.vtable != ActorVtable::Door {
            return Err(ActorWorldError::NotDoor);
        }
        self.actors[i]
            .door
            .as_mut()
            .ok_or(ActorWorldError::NotDoor)?
            .set_locked(locked);
        Ok(())
    }
    /// Test staging of any actor's base words (type, flags, frame), also
    /// for the derived kinds [`ActorWorld::state_mut`] refuses.
    #[cfg(test)]
    pub(crate) fn base_state_mut_for_test(
        &mut self,
        actor: ActorReferenceId,
    ) -> &mut BaseActorState {
        let i = self.index(actor).expect("live test actor");
        &mut self.actors[i].state
    }
    #[cfg(test)]
    pub(crate) fn set_phase_for_test(&mut self, actor: ActorReferenceId, phase: ActorPhase) {
        let i = self.index(actor).expect("live test actor");
        self.actors[i].phase = phase;
    }
    #[cfg(test)]
    pub(crate) fn door_mut_for_test(&mut self, actor: ActorReferenceId) -> &mut DoorState {
        let i = self.index(actor).expect("live test actor");
        self.actors[i].door.as_mut().expect("test door")
    }
    #[cfg(test)]
    pub(crate) fn detector_mut_for_test(&mut self, actor: ActorReferenceId) -> &mut DetectorState {
        let i = self.index(actor).expect("live test actor");
        self.actors[i].detector.as_mut().expect("test detector")
    }
    /// The inline `C_door::ResetLinks` `C_game::Init` runs on each
    /// `ACTOR_DOOR` (see [`DoorState::reset_links`]).
    pub fn reset_door_links(&mut self, actor: ActorReferenceId) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        self.actors[i]
            .door
            .as_mut()
            .ok_or(ActorWorldError::NotDoor)?
            .reset_links();
        Ok(())
    }
    /// `new C_don_ocas` as `C_game::Init` runs it (GAME 0x5a1a8b-0x5a1ac6):
    /// `operator new(0x70)`, and for a non-NULL block the `C_actor` base
    /// constructor (count and global registration, see
    /// [`ActorWorld::construct_base`]) then `C_don_ocas::C_don_ocas` (GAME
    /// 0x44c640, [`crate::traffic_generator::DonOcasKind::new`]) storing
    /// `ACTOR_DON_OCAS`. A NULL block is the native NULL result. The actor
    /// joins no mission list.
    pub fn create_don_ocas<B: ActorAllocationBackend + ActorCollectionBackend + ?Sized>(
        &mut self,
        backend: &mut B,
    ) -> Result<Option<ActorReferenceId>, ActorCreationError> {
        let allocation = backend
            .allocate_actor(0x70)
            .map_err(|detail| ActorCreationError {
                actor: None,
                source: ActorWorldError::Effect {
                    stage: "allocate_don_ocas",
                    detail,
                },
            })?;
        let Some((identity, base)) = allocation else {
            return Ok(None);
        };
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed don_ocas base");
        self.actors[i].state.vtable = ActorVtable::DonOcas;
        self.actors[i].state.word_10 = crate::traffic_generator::DonOcasKind::new().actor_type;
        Ok(Some(actor))
    }
    pub fn inspect_door(&self, actor: ActorReferenceId) -> Option<&DoorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .door
            .as_ref()
    }
    /// Original C_door::LoadData version dispatch over the scene2 payload.
    /// Each field read is individually guarded: a truncated tail keeps the
    /// constructor values for the missing fields, and an absent version word
    /// consumes nothing. Returns consumed payload bytes for host inspection,
    /// not a native status; every path reports native success.
    pub fn load_door_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].door.is_none() || self.actors[i].state.vtable != ActorVtable::Door {
            return Err(ActorWorldError::NotDoor);
        }
        let start = reader.position();
        let mut version = [0u8; 4];
        if !reader.read_bounded(&mut version) {
            self.actors[i].phase = ActorPhase::Ready;
            return Ok(0);
        }
        let door = self.actors[i].door.as_mut().expect("admitted door");
        let mut byte = [0u8; 1];
        let mut word = [0u8; 4];
        let mut name = [0u8; 16];
        match DoorLoadVersion::decode(u32::from_le_bytes(version)) {
            DoorLoadVersion::V7 => {
                if reader.read_bounded(&mut byte) {
                    door.passive = byte[0];
                }
                if reader.read_bounded(&mut byte) {
                    door.open_away = byte[0];
                }
                Self::load_door_v5_fields(door, reader, &mut byte, &mut word, &mut name);
                Self::load_door_tail_names(door, reader, &mut name);
            }
            DoorLoadVersion::V6 => {
                if reader.read_bounded(&mut byte) {
                    door.open_away = byte[0];
                }
                Self::load_door_v5_fields(door, reader, &mut byte, &mut word, &mut name);
                Self::load_door_tail_names(door, reader, &mut name);
            }
            DoorLoadVersion::V5 => {
                Self::load_door_v5_fields(door, reader, &mut byte, &mut word, &mut name);
                Self::load_door_tail_names(door, reader, &mut name);
            }
            DoorLoadVersion::V8 => {
                if reader.read_bounded(&mut byte) {
                    door.passive = byte[0];
                }
                if reader.read_bounded(&mut byte) {
                    door.open_away = byte[0];
                }
                if reader.read_bounded(&mut byte) {
                    door.reverse = byte[0];
                }
                if reader.read_bounded(&mut word) {
                    door.max_angle = f32::from_le_bytes(word);
                }
                if reader.read_bounded(&mut byte) {
                    door.open = byte[0];
                }
                if reader.read_bounded(&mut byte) {
                    door.locked = byte[0];
                }
                if reader.read_bounded(&mut word) {
                    door.open_speed = f32::from_le_bytes(word);
                }
                if reader.read_bounded(&mut word) {
                    door.close_speed = f32::from_le_bytes(word);
                }
                if reader.read_bounded(&mut name) {
                    door.open_sound = name;
                }
                if reader.read_bounded(&mut name) {
                    door.close_sound = name;
                }
                if reader.read_bounded(&mut name) {
                    door.lock_sound = name;
                }
                if reader.read_bounded(&mut byte) {
                    door.in_omni_sector = byte[0];
                }
            }
            DoorLoadVersion::Unknown => {}
        }
        self.actors[i].phase = ActorPhase::Ready;
        Ok(reader.position() - start)
    }
    /// Version-5 field prefix shared by versions 5-7: one flag byte, one
    /// timer word, two flag bytes, two timer words and the 16-byte open-sound
    /// slot. The caller reads newer leading bytes first, matching the native
    /// fallthrough from the newer case into this shared sequence.
    fn load_door_v5_fields(
        door: &mut DoorState,
        reader: &mut ActorDataReader<'_>,
        byte: &mut [u8; 1],
        word: &mut [u8; 4],
        name: &mut [u8; 16],
    ) {
        if reader.read_bounded(&mut *byte) {
            door.reverse = byte[0];
        }
        if reader.read_bounded(&mut *word) {
            door.max_angle = f32::from_le_bytes(*word);
        }
        if reader.read_bounded(&mut *byte) {
            door.open = byte[0];
        }
        if reader.read_bounded(&mut *byte) {
            door.locked = byte[0];
        }
        if reader.read_bounded(&mut *word) {
            door.open_speed = f32::from_le_bytes(*word);
        }
        if reader.read_bounded(&mut *word) {
            door.close_speed = f32::from_le_bytes(*word);
        }
        if reader.read_bounded(&mut *name) {
            door.open_sound = *name;
        }
    }
    /// Tail name slots shared by versions 5-7 after their `break`: the
    /// close- and locked-sound buffers. Version 8 reads its own tail inline.
    fn load_door_tail_names(
        door: &mut DoorState,
        reader: &mut ActorDataReader<'_>,
        name: &mut [u8; 16],
    ) {
        if reader.read_bounded(&mut *name) {
            door.close_sound = *name;
        }
        if reader.read_bounded(&mut *name) {
            door.lock_sound = *name;
        }
    }
    pub fn release_door<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].door.is_none() || self.actors[i].state.vtable != ActorVtable::Door {
            return Err(ActorWorldError::NotDoor);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_door(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_door<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        let Some(door) = self.actors[i].door.as_ref() else {
            return Err(ActorWorldError::NotDoor);
        };
        // Host guard: a door still in a grid cell or the using list would
        // leave them naming freed storage.
        if door.holds_game_init_state() {
            return Err(ActorWorldError::Effect {
                stage: "destroy_door",
                detail: "C_door GameInit state (grid cell or using object) not released".into(),
            });
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Door;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_door<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_door(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_door",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_traffic_car construction: the caller's base owner plus the
    /// exact derived constructor bytes for kind 12 (0x26c bytes, vtable
    /// 0x624c98). The three unit floats go to shared world tuning storage,
    /// matching the native static writes.
    pub fn construct_traffic_car<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: TrafficCarSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x26b).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed traffic car owner");
        let mut state = TrafficCarState::allocation(seed);
        state.complete_constructor();
        self.actors[i].traffic_car = Some(state);
        self.actors[i].state.vtable = ActorVtable::TrafficCar;
        self.actors[i].state.word_10 = 12;
        self.traffic_tuning = TrafficTuning::construction_defaults();
        Ok(actor)
    }
    pub fn traffic_car(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&TrafficCarState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .traffic_car
            .as_ref()
            .ok_or(ActorWorldError::NotTrafficCar)
    }
    pub fn traffic_car_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut TrafficCarState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .traffic_car
            .as_mut()
            .ok_or(ActorWorldError::NotTrafficCar)
    }
    pub fn inspect_traffic_car(&self, actor: ActorReferenceId) -> Option<&TrafficCarState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .traffic_car
            .as_ref()
    }
    /// Shared traffic tuning written by construction and Init.
    pub fn traffic_tuning(&self) -> &TrafficTuning {
        &self.traffic_tuning
    }
    pub(crate) fn traffic_tuning_mut(&mut self) -> &mut TrafficTuning {
        &mut self.traffic_tuning
    }
    /// Original C_traffic_car::Init global refresh preceding the base init:
    /// one shared word copy. It persists even when the base init refuses the
    /// frame, so intake runs it before the base init call.
    pub fn refresh_traffic_tuning(&mut self) {
        self.traffic_tuning_mut().init_copy();
    }
    /// Original C_traffic_car::LoadData version dispatch over the scene2
    /// payload. Versions 4 and 5 share the four-word header plus the counted
    /// 0x20-byte element array, retained opaquely; other versions consume
    /// only the version word. Each field read is individually guarded.
    /// Returns consumed payload bytes; every path reports native success.
    pub fn load_traffic_car_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].traffic_car.is_none()
            || self.actors[i].state.vtable != ActorVtable::TrafficCar
        {
            return Err(ActorWorldError::NotTrafficCar);
        }
        let start = reader.position();
        let mut version = [0u8; 4];
        if !reader.read_bounded(&mut version) {
            self.actors[i].phase = ActorPhase::Ready;
            return Ok(0);
        }
        if matches!(
            TrafficLoadVersion::decode(u32::from_le_bytes(version)),
            TrafficLoadVersion::V4 | TrafficLoadVersion::V5
        ) {
            let car = self.actors[i]
                .traffic_car
                .as_mut()
                .expect("admitted traffic car");
            for offset in [0x224, 0x228, 0x22c, 0x21c] {
                let mut word = [0u8; 4];
                if reader.read_bounded(&mut word) {
                    car.put_load_word(offset, u32::from_le_bytes(word));
                }
            }
            car.replace_elements(Vec::new());
            let mut count = [0u8; 4];
            if reader.read_bounded(&mut count) {
                let count = u32::from_le_bytes(count);
                car.put_load_word(0x238, count);
                let bytes = (count as usize)
                    .checked_mul(0x20)
                    .ok_or(ActorWorldError::HostAllocation)?;
                let mut elements = Vec::new();
                elements
                    .try_reserve_exact(bytes)
                    .map_err(|_| ActorWorldError::HostAllocation)?;
                elements.resize(bytes, 0);
                for element in elements.chunks_mut(0x20) {
                    reader.read_bounded(element);
                }
                car.replace_elements(elements);
            }
        }
        self.actors[i].phase = ActorPhase::Ready;
        Ok(reader.position() - start)
    }
    pub fn release_traffic_car<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].traffic_car.is_none()
            || self.actors[i].state.vtable != ActorVtable::TrafficCar
        {
            return Err(ActorWorldError::NotTrafficCar);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_traffic_car(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_traffic_car<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].traffic_car.is_none() {
            return Err(ActorWorldError::NotTrafficCar);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::TrafficCar;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_traffic_car<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_traffic_car(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_traffic_car",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_pumper construction (GAME 0x47c540): the caller's base
    /// owner plus the typed derived state for kind 25 (0x2ac bytes, vtable
    /// 0x624990, see [`PumperState::construct`]), calling
    /// `GetAnimIndex(ANIM_BREATH01A)` over [`Self::anim_index`].
    pub fn construct_pumper<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: PumperSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x2ab).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed pumper owner");
        self.actors[i].pumper = Some(PumperState::construct(seed, &self.anim_index));
        self.actors[i].state.vtable = ActorVtable::Pumper;
        self.actors[i].state.word_10 = 25;
        Ok(actor)
    }
    pub fn pumper(&self, actor: ActorReferenceId) -> Result<&PumperState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .pumper
            .as_ref()
            .ok_or(ActorWorldError::NotPumper)
    }
    pub fn pumper_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut PumperState, ActorWorldError> {
        let index = self.index(actor)?;
        self.actors[index]
            .pumper
            .as_mut()
            .ok_or(ActorWorldError::NotPumper)
    }
    pub fn inspect_pumper(&self, actor: ActorReferenceId) -> Option<&PumperState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .pumper
            .as_ref()
    }
    /// GAME 0x47c860 `C_pumper::LoadData` over the scene2 payload (see
    /// [`PumperState::load_data`]): the version byte, `home_node_id`,
    /// `pump_node_id`, `dabing_id`, `id` and the six sound ids, each read
    /// on its own. Returns consumed payload bytes; every path reports
    /// native success.
    pub fn load_pumper_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].pumper.is_none() || self.actors[i].state.vtable != ActorVtable::Pumper {
            return Err(ActorWorldError::NotPumper);
        }
        let start = reader.position();
        self.actors[i]
            .pumper
            .as_mut()
            .expect("admitted pumper")
            .load_data(reader);
        self.actors[i].phase = ActorPhase::Ready;
        Ok(reader.position() - start)
    }
    pub fn release_pumper<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].pumper.is_none() || self.actors[i].state.vtable != ActorVtable::Pumper {
            return Err(ActorWorldError::NotPumper);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_pumper(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_pumper<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].pumper.is_none() {
            return Err(ActorWorldError::NotPumper);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Pumper;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_pumper<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_pumper(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_pumper",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_box_new construction: the caller's base owner, the
    /// `C_PhThing` constructor's defaults over the allocation (see
    /// [`BoxNewState::construct`]) and the kind marker for kind 35 (0x3a8
    /// bytes, vtable 0x6254f0); Init and LoadData populate the box members.
    pub fn construct_box_new<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: BoxNewSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x3a7).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed box owner");
        self.actors[i].box_new = Some(BoxNewState::construct(&seed, actor));
        self.actors[i].state.vtable = ActorVtable::BoxNew;
        self.actors[i].state.word_10 = 35;
        Ok(actor)
    }
    pub fn box_new(&self, actor: ActorReferenceId) -> Result<&BoxNewState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .box_new
            .as_ref()
            .ok_or(ActorWorldError::NotBoxNew)
    }
    pub fn box_new_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut BoxNewState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .box_new
            .as_mut()
            .ok_or(ActorWorldError::NotBoxNew)
    }
    /// Test access to a box's state.
    #[cfg(test)]
    pub(crate) fn box_new_mut_for_test(&mut self, actor: ActorReferenceId) -> &mut BoxNewState {
        let i = self.index(actor).unwrap();
        self.actors[i].box_new.as_mut().unwrap()
    }
    pub fn inspect_box_new(&self, actor: ActorReferenceId) -> Option<&BoxNewState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .box_new
            .as_ref()
    }
    /// Original C_box_new::Init tail after the base init: the six words from
    /// the caller-supplied hierarchy volume (see [`BoxNewState::complete_init`]).
    /// The caller refreshes bounds through the arena; only resolved volumes
    /// cross here. Always admits once reached.
    pub fn init_box_volume(
        &mut self,
        actor: ActorReferenceId,
        volume: f32,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].box_new.is_none() || self.actors[i].state.vtable != ActorVtable::BoxNew {
            return Err(ActorWorldError::NotBoxNew);
        }
        self.actors[i]
            .box_new
            .as_mut()
            .expect("admitted box")
            .complete_init(volume);
        Ok(true)
    }
    /// Original C_box_new::LoadData flag dispatch over the scene2 payload:
    /// variants 0..2 read `is_box` and the five floats, variant 1 then the
    /// hit sound, variant 2 the hit sound, the restart byte and the
    /// material; other flags consume only the flag byte.
    /// Every field read is individually guarded, and the trailing density
    /// clamp runs on all paths. Returns consumed payload bytes; every path
    /// reports native success.
    pub fn load_box_new_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].box_new.is_none() || self.actors[i].state.vtable != ActorVtable::BoxNew {
            return Err(ActorWorldError::NotBoxNew);
        }
        let start = reader.position();
        let mut flag = [0u8; 1];
        if !reader.read_bounded(&mut flag) {
            // Natively the switch reads an unset stack byte; whichever case
            // it takes, every read of the exhausted chunk stores nothing, and
            // the clamp still runs.
            self.actors[i]
                .box_new
                .as_mut()
                .expect("admitted box")
                .clamp_weight();
            self.actors[i].phase = ActorPhase::Ready;
            return Ok(0);
        }
        let bx = self.actors[i].box_new.as_mut().expect("admitted box");
        let mut byte = [0u8; 1];
        let mut word = [0u8; 4];
        let variant = BoxLoadFlag::decode(flag[0]);
        bx.loaded = Some(variant);
        match variant {
            BoxLoadFlag::V2 => {
                Self::load_box_flag10_fields(bx, reader, &mut byte, &mut word);
                if reader.read_bounded(&mut word) {
                    bx.thing.hit_sound = i32::from_le_bytes(word);
                }
                if reader.read_bounded(&mut byte) {
                    bx.thing.hit_sound_restart = byte[0];
                }
                if reader.read_bounded(&mut word) {
                    bx.thing.material = i32::from_le_bytes(word);
                }
            }
            BoxLoadFlag::V1 => {
                Self::load_box_flag10_fields(bx, reader, &mut byte, &mut word);
                if reader.read_bounded(&mut word) {
                    bx.thing.hit_sound = i32::from_le_bytes(word);
                }
            }
            BoxLoadFlag::V0 => {
                Self::load_box_flag10_fields(bx, reader, &mut byte, &mut word);
            }
            BoxLoadFlag::Other => {}
        }
        bx.clamp_weight();
        self.actors[i].phase = ActorPhase::Ready;
        Ok(reader.position() - start)
    }
    /// The variants' shared prefix: `is_box` and the five floats, each read
    /// individually guarded like the native skip-read chain.
    fn load_box_flag10_fields(
        bx: &mut BoxNewState,
        reader: &mut ActorDataReader<'_>,
        byte: &mut [u8; 1],
        word: &mut [u8; 4],
    ) {
        if reader.read_bounded(&mut *byte) {
            bx.is_box = byte[0];
        }
        for field in [
            &mut bx.radius,
            &mut bx.width,
            &mut bx.weight,
            &mut bx.friction,
            &mut bx.rolling_friction,
        ] {
            if reader.read_bounded(&mut *word) {
                *field = f32::from_le_bytes(*word);
            }
        }
    }
    pub fn release_box_new<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].box_new.is_none() || self.actors[i].state.vtable != ActorVtable::BoxNew {
            return Err(ActorWorldError::NotBoxNew);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_box_new(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_box_new<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        let Some(bx) = self.actors[i].box_new.as_ref() else {
            return Err(ActorWorldError::NotBoxNew);
        };
        // Host guard: a box still holding its GameInit sound frame or grid
        // cell would leave them naming freed storage.
        if bx.thing.coll.in_cell()
            || matches!(
                bx.thing.sound,
                crate::ph_thing_state::PhThingSound::Frame(_)
            )
        {
            return Err(ActorWorldError::Effect {
                stage: "destroy_box_new",
                detail: "C_PhThing GameInit state (sound frame or grid cell) not released".into(),
            });
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::BoxNew;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_box_new<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_box_new(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_box_new",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_clock construction: the caller's base owner plus the kind
    /// marker for kind 34 (0x88 bytes, vtable 0x625648). The constructor
    /// (mafia-re game/actors/c_clock.cpp:8-12) stores no other derived words;
    /// Init/GameInit/AI populate the hand words and angles.
    pub fn construct_clock<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: ClockSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x87).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed clock owner");
        let mut state = ClockState::allocation(seed);
        state.complete_constructor();
        self.actors[i].clock = Some(state);
        self.actors[i].state.vtable = ActorVtable::Clock;
        self.actors[i].state.word_10 = 34;
        Ok(actor)
    }
    pub fn clock(&self, actor: ActorReferenceId) -> Result<&ClockState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .clock
            .as_ref()
            .ok_or(ActorWorldError::NotClock)
    }
    pub fn inspect_clock(&self, actor: ActorReferenceId) -> Option<&ClockState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .clock
            .as_ref()
    }
    /// Original C_clock::Init tail after the base init (mafia-re game/actors/
    /// c_clock.cpp:14-29): record the resolved Mala/Velka/Sekundova visual
    /// hand frames. Missing hour or minute hands fail closed like the native
    /// refused init; a missing second hand stores zero and stays admitted,
    /// since the clock may lack one. Only resolved identities cross here; the
    /// ENUMF_VISUAL (0x1) child search lives with the loader link.
    pub fn init_clock_linked(
        &mut self,
        actor: ActorReferenceId,
        hour: Option<FrameReferenceId>,
        minute: Option<FrameReferenceId>,
        second: Option<FrameReferenceId>,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].clock.is_none() || self.actors[i].state.vtable != ActorVtable::Clock {
            return Err(ActorWorldError::NotClock);
        }
        let (Some(hour), Some(minute)) = (hour, minute) else {
            return Ok(false);
        };
        self.actors[i]
            .clock
            .as_mut()
            .expect("admitted clock")
            .set_hand_frames(
                hour.identity(),
                minute.identity(),
                second.map_or(0, |frame| frame.identity()),
            );
        Ok(true)
    }
    /// Original C_clock::GameInit derived math (mafia-re game/actors/
    /// c_clock.cpp:31-52): zero the elapsed/angles, then set both hands from
    /// the supplied local-time hour/minute words. The SetDir/Update frame
    /// effects stay with a future frame effect owner. Original GameDone
    /// (mafia-re c_clock.cpp:54-58) runs only the base Done and stores no
    /// derived word, so it has no effect owner here beyond shared destruction.
    pub fn game_init_clock(
        &mut self,
        actor: ActorReferenceId,
        hour: u16,
        minute: u16,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].clock.is_none() || self.actors[i].state.vtable != ActorVtable::Clock {
            return Err(ActorWorldError::NotClock);
        }
        self.actors[i]
            .clock
            .as_mut()
            .expect("admitted clock")
            .game_init(hour, minute);
        Ok(())
    }
    /// Original C_clock::AI (mafia-re game/actors/c_clock.cpp:73-96): add the
    /// tick milliseconds, turn the minute/hour hands each minute past, and
    /// turn the second hand with the time. See ClockState::advance for the
    /// verbatim transition; frame SetDir/Update effects stay with a future
    /// frame effect owner.
    pub fn tick_clock(
        &mut self,
        actor: ActorReferenceId,
        time: u32,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].clock.is_none() || self.actors[i].state.vtable != ActorVtable::Clock {
            return Err(ActorWorldError::NotClock);
        }
        self.actors[i]
            .clock
            .as_mut()
            .expect("admitted clock")
            .advance(time);
        Ok(())
    }
    /// C_clock has no scene2 LoadData override (mafia-re game/actors/
    /// c_clock.h lists none past the folded literal-success SaveGame leaves):
    /// zero payload bytes are consumed and native success is reported. The
    /// enclosing chunk reader skips the record by its declared extent.
    pub fn load_clock_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].clock.is_none() || self.actors[i].state.vtable != ActorVtable::Clock {
            return Err(ActorWorldError::NotClock);
        }
        self.actors[i].phase = ActorPhase::Ready;
        Ok(0)
    }
    pub fn release_clock<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].clock.is_none() || self.actors[i].state.vtable != ActorVtable::Clock {
            return Err(ActorWorldError::NotClock);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_clock(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_clock<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].clock.is_none() {
            return Err(ActorWorldError::NotClock);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Clock;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_clock<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_clock(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_clock",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_actor_shot construction: the caller's base owner plus the kind
    /// marker for kind 33 (0x8c bytes, vtable 0x625458). The stub constructor
    /// (mafia-re game/actors/C_actor_shot.cpp:9-12) stores no other derived
    /// words; the firing words stay allocation bytes.
    pub fn construct_actor_shot<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: ActorShotSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x8b).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed shot owner");
        let mut state = ActorShotState::allocation(seed);
        state.complete_constructor();
        self.actors[i].actor_shot = Some(state);
        self.actors[i].state.vtable = ActorVtable::ActorShot;
        self.actors[i].state.word_10 = 33;
        Ok(actor)
    }
    pub fn actor_shot(&self, actor: ActorReferenceId) -> Result<&ActorShotState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .actor_shot
            .as_ref()
            .ok_or(ActorWorldError::NotActorShot)
    }
    pub fn inspect_actor_shot(&self, actor: ActorReferenceId) -> Option<&ActorShotState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .actor_shot
            .as_ref()
    }
    /// C_actor_shot has no scene2 LoadData override (mafia-re game/actors/
    /// C_actor_shot.h lists none past the folded literal-success SaveGame
    /// leaves): zero payload bytes are consumed and native success is reported.
    /// The enclosing chunk reader skips the record by its declared extent.
    pub fn load_actor_shot_data(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].actor_shot.is_none()
            || self.actors[i].state.vtable != ActorVtable::ActorShot
        {
            return Err(ActorWorldError::NotActorShot);
        }
        self.actors[i].phase = ActorPhase::Ready;
        Ok(0)
    }
    pub fn release_actor_shot<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].actor_shot.is_none()
            || self.actors[i].state.vtable != ActorVtable::ActorShot
        {
            return Err(ActorWorldError::NotActorShot);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_actor_shot(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_actor_shot<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].actor_shot.is_none() {
            return Err(ActorWorldError::NotActorShot);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::ActorShot;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_actor_shot<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_actor_shot(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_actor_shot",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_rail_generator construction: the caller's base owner plus the
    /// kind marker for kind 38 (0x84 bytes, vtable 0x6259e8). The stub
    /// constructor (mafia-re game/vehicles/C_rail_generator.cpp:9-12) stores no
    /// other derived words; Init (mafia-re :26-30) stores the frame and
    /// returns true with no base call — the frame store is unobservable on
    /// the host (no slot, no reader; Update folded empty), so init records
    /// initialization only.
    pub fn construct_rail_generator<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: RailGeneratorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x83).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed rail owner");
        let mut state = RailGeneratorState::allocation(seed);
        state.complete_constructor();
        self.actors[i].rail_generator = Some(state);
        self.actors[i].rail_generator_data = Some(RailGeneratorData::default());
        self.actors[i].state.vtable = ActorVtable::RailGenerator;
        self.actors[i].state.word_10 = 38;
        Ok(actor)
    }
    pub fn rail_generator(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&RailGeneratorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .rail_generator
            .as_ref()
            .ok_or(ActorWorldError::NotRailGenerator)
    }
    /// Loaded `C_rail_generator` parameters (`num_vehicles`, `ai_period`, and
    /// last read `version` byte).
    pub fn rail_generator_data(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&RailGeneratorData, ActorWorldError> {
        self.actors[self.index(actor)?]
            .rail_generator_data
            .as_ref()
            .ok_or(ActorWorldError::NotRailGenerator)
    }
    pub fn inspect_rail_generator(&self, actor: ActorReferenceId) -> Option<&RailGeneratorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .rail_generator
            .as_ref()
    }
    /// GAME 0x596710 (RVA 0x196710) `C_rail_generator::LoadData` (`mafia-re`
    /// `game/vehicles/C_rail_generator.cpp:76-83`): reads `version` (`u8`),
    /// `num_vehicles` (`u32` LE), and `ai_period` (`u32` LE) via three
    /// individually bounded `C_chunk::Read` calls (9 bytes total), leaving
    /// constructor defaults intact on truncated payloads and returning
    /// consumed byte count.
    pub fn load_rail_generator_chunk_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].rail_generator.is_none()
            || self.actors[i].state.vtable != ActorVtable::RailGenerator
        {
            return Err(ActorWorldError::NotRailGenerator);
        }
        let start = reader.position();
        let data = self.actors[i]
            .rail_generator_data
            .get_or_insert_with(RailGeneratorData::default);
        let mut version = [0u8; 1];
        if reader.read_bounded(&mut version) {
            data.version = Some(version[0]);
        }
        let mut word = [0u8; 4];
        if reader.read_bounded(&mut word) {
            data.num_vehicles = u32::from_le_bytes(word);
        }
        if reader.read_bounded(&mut word) {
            data.ai_period = u32::from_le_bytes(word);
        }
        self.actors[i].phase = ActorPhase::Ready;
        Ok(reader.position() - start)
    }
    /// Zero-payload compatibility entry forwarding to
    /// [`ActorWorld::load_rail_generator_chunk_data`] for callers without a
    /// chunk reader.
    pub fn load_rail_generator_data(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<usize, ActorWorldError> {
        let mut empty = ActorDataReader::new(&[]);
        self.load_rail_generator_chunk_data(actor, &mut empty)
    }
    pub fn release_rail_generator<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].rail_generator.is_none()
            || self.actors[i].state.vtable != ActorVtable::RailGenerator
        {
            return Err(ActorWorldError::NotRailGenerator);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_rail_generator(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_rail_generator<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].rail_generator.is_none() {
            return Err(ActorWorldError::NotRailGenerator);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::RailGenerator;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_rail_generator<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_rail_generator(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_rail_generator",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Genuine C_car_ex construction: the caller's base owner, the shared car
    /// compatibility owner, plus the 0x60-byte truck tail for kind 36 (0x227c
    /// bytes, vtable 0x6237d8). The stub constructor (mafia-re game/vehicles/
    /// C_car_ex.cpp:9-12) stores nothing past the car prefix; the tail stays
    /// allocation bytes. Init/GameInit/GameDone/destruction reuse the car paths
    /// (C_car_ex stubs delegate to C_car); only the factory allocation, the
    /// kind marker and the tail/passenger owners are extended here.
    pub fn construct_car_ex<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: CarExSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x227b).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        if self.car_services.is_none() {
            return Err(ActorCreationError {
                actor: None,
                source: ActorWorldError::Effect {
                    stage: "car_resources",
                    detail: "Game car resource context unavailable".into(),
                },
            });
        }
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed base actor");
        self.actors[i].phase = ActorPhase::Constructing;
        let result = (|| {
            let state = CarActorState::allocation(actor, seed.car).map_err(|detail| {
                ActorWorldError::Effect {
                    stage: "car_allocation",
                    detail,
                }
            })?;
            self.actors[i].car = Some(state);
            let services = self.car_services.as_mut().ok_or(ActorWorldError::Effect {
                stage: "car_resources",
                detail: "Game car resource context unavailable".into(),
            })?;
            let owner = &mut self.actors[i];
            let base = &mut owner.state;
            owner
                .car
                .as_mut()
                .ok_or(ActorWorldError::UnsupportedVtable)?
                .construct(services, || {
                    base.vtable = ActorVtable::CarEx;
                    base.word_10 = 36;
                    Ok(())
                })
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "car_constructor",
                    detail,
                })?;
            self.actors[i].car_ex = Some(CarExState::allocation(seed));
            Ok(())
        })();
        result.map_err(|source| ActorCreationError {
            actor: Some(actor),
            source,
        })?;
        self.actors[i].phase = ActorPhase::Ready;
        Ok(actor)
    }
    pub fn car_ex(&self, actor: ActorReferenceId) -> Result<&CarExState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .car_ex
            .as_ref()
            .ok_or(ActorWorldError::NotCarEx)
    }
    pub fn inspect_car_ex(&self, actor: ActorReferenceId) -> Option<&CarExState> {
        self.actors
            .iter()
            .find(|owner| owner.lifetime.reference() == actor)?
            .car_ex
            .as_ref()
    }
    /// Original C_car_ex::CanUseTruck (mafia-re game/vehicles/C_car_ex.h:34-38,
    /// GAME 0x47b6d0) over the retained tail words.
    pub fn can_use_truck(&self, actor: ActorReferenceId) -> Result<bool, ActorWorldError> {
        Ok(self.car_ex(actor)?.can_use_truck())
    }
    /// Live truck passenger owners placed by DCAddPerson.
    pub fn car_ex_passengers(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&[crate::script_scheduler::ActorReferenceId], ActorWorldError> {
        Ok(self.car_ex(actor)?.passengers())
    }
    /// Original C_car_ex::DCAddPerson effect owner (STUB GAME 0x42f160,
    /// mafia-re game/vehicles/C_car_ex.cpp:63-67): retain the passenger owner.
    /// Only owner liveness is validated; the C_human shape gate stays open.
    pub fn dc_add_person(
        &mut self,
        actor: ActorReferenceId,
        human: crate::script_scheduler::ActorReferenceId,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].car_ex.is_none() || self.actors[i].state.vtable != ActorVtable::CarEx {
            return Err(ActorWorldError::NotCarEx);
        }
        self.index(human)?;
        Ok(self.actors[i]
            .car_ex
            .as_mut()
            .expect("admitted car_ex")
            .add_person(human))
    }
    /// Original C_car_ex::DCDelPerson effect owner (STUB GAME 0x42f320,
    /// mafia-re game/vehicles/C_car_ex.cpp:69-73): release the passenger owner.
    pub fn dc_del_person(
        &mut self,
        actor: ActorReferenceId,
        human: crate::script_scheduler::ActorReferenceId,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].car_ex.is_none() || self.actors[i].state.vtable != ActorVtable::CarEx {
            return Err(ActorWorldError::NotCarEx);
        }
        Ok(self.actors[i]
            .car_ex
            .as_mut()
            .expect("admitted car_ex")
            .remove_person(human))
    }
    /// Genuine C_racecam construction: the caller's base owner plus the kind
    /// marker for kind 28 (0x88 bytes, vtable 0x625950). The stub constructor
    /// (mafia-re game/camera/c_racecam.cpp:8-11) stores no other derived words.
    pub fn construct_racecam<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: RacecamSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x87).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed racecam owner");
        let mut state = RacecamState::allocation(seed);
        state.complete_constructor();
        self.actors[i].racecam = Some(state);
        self.actors[i].racecam_camera = Some(RacecamCameraData::default());
        self.actors[i].state.vtable = ActorVtable::Racecam;
        self.actors[i].state.word_10 = 28;
        Ok(actor)
    }
    pub fn racecam(&self, actor: ActorReferenceId) -> Result<&RacecamState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .racecam
            .as_ref()
            .ok_or(ActorWorldError::NotRacecam)
    }
    /// Loaded `G_RaceCamera` state for a `C_racecam` actor.
    pub fn racecam_camera(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&RacecamCameraData, ActorWorldError> {
        self.actors[self.index(actor)?]
            .racecam_camera
            .as_ref()
            .ok_or(ActorWorldError::NotRacecam)
    }
    pub fn inspect_racecam(&self, actor: ActorReferenceId) -> Option<&RacecamState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .racecam
            .as_ref()
    }
    /// GAME 0x5962e0 (RVA 0x1962e0) `C_racecam::LoadData` (`mafia-re`
    /// `game/camera/c_racecam.cpp:50-55`, `game/camera/g_camera.h:25-35`):
    /// reads the 24-byte (`0x18`) `G_RaceCamera` record via a bounded
    /// `C_chunk::Read`, discards the serialized frame pointer word, restores
    /// `race_camera.frame = actor.frame`, and returns consumed bytes (24 on
    /// full read, 0 on truncated payload while still rebinding `frame`).
    pub fn load_racecam_chunk_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].racecam.is_none() || self.actors[i].state.vtable != ActorVtable::Racecam {
            return Err(ActorWorldError::NotRacecam);
        }
        let start = reader.position();
        let actor_frame = self.actors[i].state.frame;
        let camera = self.actors[i]
            .racecam_camera
            .get_or_insert_with(RacecamCameraData::default);
        let mut raw = [0u8; RACECAM_DATA_RECORD_SIZE];
        if reader.read_bounded(&mut raw) {
            camera.unknown_4 = f32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
            camera.unknown_8 = f32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
            camera.unknown_c = f32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
            camera.gate_from = i32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]);
            camera.gate_to = i32::from_le_bytes([raw[20], raw[21], raw[22], raw[23]]);
        }
        camera.frame = actor_frame;
        self.actors[i].phase = ActorPhase::Ready;
        Ok(reader.position() - start)
    }
    /// Zero-payload compatibility entry forwarding to
    /// [`ActorWorld::load_racecam_chunk_data`] for callers without a chunk
    /// reader.
    pub fn load_racecam_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let mut empty = ActorDataReader::new(&[]);
        self.load_racecam_chunk_data(actor, &mut empty)
    }
    pub fn release_racecam<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].racecam.is_none() || self.actors[i].state.vtable != ActorVtable::Racecam {
            return Err(ActorWorldError::NotRacecam);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_racecam(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_racecam<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].racecam.is_none() {
            return Err(ActorWorldError::NotRacecam);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Racecam;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_racecam<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_racecam(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_racecam",
                    detail,
                })?;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Graduated derived scene actors: kinds 9, 10, 21, 22, 23, 24, 29, 30, 31, 32
    // -----------------------------------------------------------------------

    /// Kind `9` (`C_dyn_object`, `0xc9c` B) construction.
    pub fn construct_dyn_object<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(DYN_OBJECT_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed dyn_object owner");
        self.actors[i].dyn_object = Some(DynObjectActorState::new());
        self.actors[i].state.vtable = ActorVtable::DynObject;
        self.actors[i].state.word_10 = ACTOR_DYN_OBJECT;
        Ok(actor)
    }
    pub fn dyn_object(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&DynObjectActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .dyn_object
            .as_ref()
            .ok_or(ActorWorldError::NotDynObject)
    }
    pub fn dyn_object_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut DynObjectActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .dyn_object
            .as_mut()
            .ok_or(ActorWorldError::NotDynObject)
    }
    pub fn inspect_dyn_object(&self, actor: ActorReferenceId) -> Option<&DynObjectActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .dyn_object
            .as_ref()
    }
    /// Exact `C_dyn_object::LoadData` (`GAME 0x419b80`, `24 B`):
    /// validates `version == 0x11` before reading `density`, `friction`,
    /// `side_friction`, `restitution`, `is_cylinder`, and 3B padding.
    /// Returns `Ok(false)` on bad/truncated version without reading further,
    /// matching native `bool C_dyn_object::LoadData`.
    pub fn load_dyn_object_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].dyn_object.is_none()
            || self.actors[i].state.vtable != ActorVtable::DynObject
        {
            return Err(ActorWorldError::NotDynObject);
        }
        let dyn_obj = self.actors[i]
            .dyn_object
            .as_mut()
            .expect("admitted dyn_object");
        match dyn_obj.load_data(reader) {
            Ok(_) => Ok(true),
            Err(
                DynObjectLoadError::TruncatedVersion | DynObjectLoadError::VersionMismatch { .. },
            ) => Ok(false),
        }
    }
    pub fn dyn_object_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.dyn_object(actor)
            .map_err(|e| format!("C_dyn_object::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_dyn_object::GameInit: {e:?}"))?;
        let pos = self.actors[i].state.pos();
        let frame_ref = self.actors[i].state.frame;
        if let Some(frame_ref) = frame_ref {
            let key = live_frame_key(arena, frame_ref)?;
            debustize_frame(arena, Some(key))?;
            let bbox = arena
                .hr_bound_volume(key)
                .map(|v| v.bbox)
                .unwrap_or([[-0.5; 3], [0.5; 3]]);
            let scale = arena.graph.frame_scale(key).unwrap_or([1.0, 1.0, 1.0]);
            let world_mat = arena
                .world_matrix(key)
                .unwrap_or_else(|_| crate::native_transform::SMatrix::identity());
            let mut coll: Option<crate::derived_scene_actors::DynObjectCollSpec> = None;
            let mut stack = vec![key];
            let mut visited = 0usize;
            while let Some(node) = stack.pop() {
                if visited >= crate::frame_lookup::MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if node != key {
                    if let Ok(st) = arena.state(node) {
                        if st.kind == crate::frame_transform::FrameKind::Dummy {
                            if let Ok(loaded) = arena.frame(node) {
                                let kind = DynObjectActorState::classify_dummy_property(
                                    &loaded.properties,
                                )
                                .or_else(|| {
                                    DynObjectActorState::classify_dummy_property(&loaded.name_bytes)
                                });
                                if let Some(kind) = kind {
                                    coll = Some((node, kind, loaded.dummy_bounds));
                                }
                            }
                        }
                    }
                }
                if let Ok(links) = arena.links(node) {
                    for child_idx in (0..links.child_count).rev() {
                        if let Ok(Some(child)) = arena.child_at(node, child_idx as i32) {
                            stack.push(child);
                        }
                    }
                }
            }
            let dyn_obj = self.actors[i]
                .dyn_object
                .as_mut()
                .ok_or_else(|| "C_dyn_object::GameInit: NotDynObject".to_string())?;
            dyn_obj.init_mass_from_bounds(bbox, scale);
            dyn_obj.reset_runtime_for_game_init(pos, world_mat, coll);
        } else {
            let dyn_obj = self.actors[i]
                .dyn_object
                .as_mut()
                .ok_or_else(|| "C_dyn_object::GameInit: NotDynObject".to_string())?;
            dyn_obj.clamp_physics_params();
            dyn_obj.reset_runtime_for_game_init(
                pos,
                crate::native_transform::SMatrix::identity(),
                None,
            );
        }
        Ok(())
    }
    pub fn dyn_object_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.dyn_object(actor)
            .map_err(|e| format!("C_dyn_object::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_dyn_object::GameDone: {e:?}"))?;
        self.actors[i]
            .dyn_object
            .as_mut()
            .ok_or_else(|| "C_dyn_object::GameDone: NotDynObject".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_dyn_object<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].dyn_object.is_none()
            || self.actors[i].state.vtable != ActorVtable::DynObject
        {
            return Err(ActorWorldError::NotDynObject);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_dyn_object(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_dyn_object<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].dyn_object.is_none() {
            return Err(ActorWorldError::NotDynObject);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::DynObject;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_dyn_object<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_dyn_object(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_dyn_object",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `10` (`C_bottle`, `0x138` B) construction.
    pub fn construct_bottle<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(BOTTLE_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed bottle owner");
        self.actors[i].bottle = Some(BottleActorState::new());
        self.actors[i].state.vtable = ActorVtable::Bottle;
        self.actors[i].state.word_10 = ACTOR_BOTTLE;
        Ok(actor)
    }
    pub fn bottle(&self, actor: ActorReferenceId) -> Result<&BottleActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .bottle
            .as_ref()
            .ok_or(ActorWorldError::NotBottle)
    }
    pub fn bottle_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut BottleActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .bottle
            .as_mut()
            .ok_or(ActorWorldError::NotBottle)
    }
    pub fn inspect_bottle(&self, actor: ActorReferenceId) -> Option<&BottleActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .bottle
            .as_ref()
    }
    pub fn load_bottle_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].bottle.is_none() || self.actors[i].state.vtable != ActorVtable::Bottle {
            return Err(ActorWorldError::NotBottle);
        }
        let mut empty = ActorDataReader::new(&[]);
        Ok(self.actors[i]
            .bottle
            .as_mut()
            .ok_or(ActorWorldError::NotBottle)?
            .load_data(&mut empty))
    }
    pub fn bottle_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
        act_state_changed: Option<&mut bool>,
    ) -> Result<(), String> {
        self.bottle(actor)
            .map_err(|e| format!("C_bottle::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_bottle::GameInit: {e:?}"))?;
        let pos = self.actors[i].state.pos();
        let frame_ref = self.actors[i].state.frame;
        let (radius, axis) = if let Some(frame_ref) = frame_ref {
            let key = live_frame_key(arena, frame_ref)?;
            let raw_bbox = arena
                .hr_bound_volume(key)
                .map(|v| v.bbox)
                .unwrap_or([[-0.1; 3], [0.1; 3]]);
            let bbox = if (0..3).all(|a| {
                raw_bbox[0][a].is_finite()
                    && raw_bbox[1][a].is_finite()
                    && raw_bbox[1][a] >= raw_bbox[0][a]
            }) {
                raw_bbox
            } else {
                [[-0.1; 3], [0.1; 3]]
            };
            let wscale = arena
                .graph
                .frame_world_scale(key)
                .unwrap_or([1.0, 1.0, 1.0]);
            let sx = (bbox[1][0] - bbox[0][0]) * wscale[0];
            let sy = (bbox[1][1] - bbox[0][1]) * wscale[1];
            let sz = (bbox[1][2] - bbox[0][2]) * wscale[2];
            let radius = (sx * sx + sy * sy + sz * sz).sqrt() * 0.5;
            let world_mat = arena
                .world_matrix(key)
                .unwrap_or_else(|_| crate::native_transform::SMatrix::identity());
            let axis = [
                world_mat.elements[4],
                world_mat.elements[5],
                world_mat.elements[6],
            ];
            (radius, axis)
        } else {
            (0.1, [0.0, 1.0, 0.0])
        };
        self.actors[i]
            .bottle
            .as_mut()
            .ok_or_else(|| "C_bottle::GameInit: NotBottle".to_string())?
            .apply_game_init(pos, radius, axis, [0.0, 1.0, 0.0]);
        if let Some(changed) = act_state_changed {
            self.set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(changed))
                .map_err(|e| format!("C_bottle::GameInit SetActState: {e:?}"))?;
        } else {
            self.actors[i].state.store_act_state(ACTSTATE_INACTIVE);
        }
        Ok(())
    }
    pub fn bottle_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.bottle(actor)
            .map_err(|e| format!("C_bottle::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_bottle::GameDone: {e:?}"))?;
        self.actors[i]
            .bottle
            .as_mut()
            .ok_or_else(|| "C_bottle::GameDone: NotBottle".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_bottle<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].bottle.is_none() || self.actors[i].state.vtable != ActorVtable::Bottle {
            return Err(ActorWorldError::NotBottle);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_bottle(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_bottle<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].bottle.is_none() {
            return Err(ActorWorldError::NotBottle);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Bottle;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_bottle<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_bottle(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_bottle",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `21` (`C_dog`, `0x310` B) construction.
    pub fn construct_dog<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(DOG_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed dog owner");
        self.actors[i].dog = Some(DogActorState::new());
        self.actors[i].state.vtable = ActorVtable::Dog;
        self.actors[i].state.word_10 = ACTOR_DOG;
        Ok(actor)
    }
    pub fn dog(&self, actor: ActorReferenceId) -> Result<&DogActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .dog
            .as_ref()
            .ok_or(ActorWorldError::NotDog)
    }
    pub fn dog_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut DogActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i].dog.as_mut().ok_or(ActorWorldError::NotDog)
    }
    pub fn inspect_dog(&self, actor: ActorReferenceId) -> Option<&DogActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .dog
            .as_ref()
    }
    pub fn load_dog_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].dog.is_none() || self.actors[i].state.vtable != ActorVtable::Dog {
            return Err(ActorWorldError::NotDog);
        }
        Ok(self.actors[i]
            .dog
            .as_mut()
            .ok_or(ActorWorldError::NotDog)?
            .load_data(reader))
    }
    pub fn dog_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.dog(actor)
            .map_err(|e| format!("C_dog::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_dog::GameInit: {e:?}"))?;
        let dir = self.actors[i].state.dir();
        let frame_ref = self.actors[i].state.frame;
        let mut notify_frame = None;
        if let Some(frame_ref) = frame_ref {
            let key = live_frame_key(arena, frame_ref)?;
            debustize_frame(arena, Some(key))?;
            notify_frame = crate::frame_lookup::find_child_frame(
                arena,
                key,
                Some(b"notify"),
                PUMPER_ENUMF_ALL,
                crate::frame_lookup::MAX_LOOKUP_VISITS,
            )
            .ok()
            .flatten();
        }
        self.actors[i]
            .dog
            .as_mut()
            .ok_or_else(|| "C_dog::GameInit: NotDog".to_string())?
            .apply_game_init(dir, notify_frame);
        Ok(())
    }
    pub fn dog_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.dog(actor)
            .map_err(|e| format!("C_dog::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_dog::GameDone: {e:?}"))?;
        self.actors[i]
            .dog
            .as_mut()
            .ok_or_else(|| "C_dog::GameDone: NotDog".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_dog<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].dog.is_none() || self.actors[i].state.vtable != ActorVtable::Dog {
            return Err(ActorWorldError::NotDog);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_dog(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_dog<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].dog.is_none() {
            return Err(ActorWorldError::NotDog);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Dog;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_dog<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_dog(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_dog",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `22` (`C_airplane`, `0x3f0` B) construction.
    pub fn construct_airplane<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(AIRPLANE_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed airplane owner");
        self.actors[i].airplane = Some(AirplaneActorState::new());
        self.actors[i].state.vtable = ActorVtable::Airplane;
        self.actors[i].state.word_10 = ACTOR_AIRPLANE;
        Ok(actor)
    }
    pub fn airplane(
        &self,
        actor: ActorReferenceId,
    ) -> Result<&AirplaneActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .airplane
            .as_ref()
            .ok_or(ActorWorldError::NotAirplane)
    }
    pub fn airplane_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut AirplaneActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .airplane
            .as_mut()
            .ok_or(ActorWorldError::NotAirplane)
    }
    pub fn inspect_airplane(&self, actor: ActorReferenceId) -> Option<&AirplaneActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .airplane
            .as_ref()
    }
    pub fn load_airplane_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].airplane.is_none() || self.actors[i].state.vtable != ActorVtable::Airplane
        {
            return Err(ActorWorldError::NotAirplane);
        }
        Ok(self.actors[i]
            .airplane
            .as_mut()
            .ok_or(ActorWorldError::NotAirplane)?
            .load_data(reader))
    }
    pub fn airplane_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.airplane(actor)
            .map_err(|e| format!("C_airplane::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_airplane::GameInit: {e:?}"))?;
        let frame_ref = self.actors[i].state.frame;
        let mut vrt_frames = Vec::new();
        let mut on_vrt_frames = Vec::new();
        let mut propeller_axis = None;
        let mut part_frames = [None; 4];
        if let Some(frame_ref) = frame_ref {
            let key = live_frame_key(arena, frame_ref)?;
            for (slot, name) in [b"Dummy01", b"Dummy02", b"Dummy03", b"Dummy04"]
                .iter()
                .enumerate()
            {
                if let Ok(Some(part)) = crate::frame_lookup::find_child_frame(
                    arena,
                    key,
                    Some(&name[..]),
                    PUMPER_ENUMF_ALL,
                    crate::frame_lookup::MAX_LOOKUP_VISITS,
                ) {
                    if arena
                        .state(part)
                        .is_ok_and(|st| st.kind == crate::frame_transform::FrameKind::Dummy)
                    {
                        part_frames[slot] = Some(part);
                    }
                }
            }
            for (vrt_name, on_vrt_name) in [
                (&b"vrt1"[..], &b"on_vrt1"[..]),
                (&b"vrt2"[..], &b"on_vrt2"[..]),
                (&b"vrt3"[..], &b"on_vrt3"[..]),
            ] {
                if let Ok(Some(frm)) = crate::frame_lookup::find_child_frame(
                    arena,
                    key,
                    Some(vrt_name),
                    PUMPER_ENUMF_ALL,
                    crate::frame_lookup::MAX_LOOKUP_VISITS,
                ) {
                    let was_on = arena.graph.frame_is_on(frm).unwrap_or(true);
                    vrt_frames.push((frm, was_on));
                    if let Ok(dir) = arena.frame_local_direction(frm) {
                        propeller_axis = Some(dir);
                    }
                }
                if let Ok(Some(frm)) = crate::frame_lookup::find_child_frame(
                    arena,
                    key,
                    Some(on_vrt_name),
                    PUMPER_ENUMF_ALL,
                    crate::frame_lookup::MAX_LOOKUP_VISITS,
                ) {
                    let was_on = arena.graph.frame_is_on(frm).unwrap_or(true);
                    on_vrt_frames.push((frm, was_on));
                    if let Ok(dir) = arena.frame_local_direction(frm) {
                        propeller_axis = Some(dir);
                    }
                }
            }
            for &(frm, _) in &vrt_frames {
                arena
                    .set_frame_on(frm, 1)
                    .map_err(|e| format!("C_airplane::GameInit vrt SetOn(1): {e:?}"))?;
            }
            for &(frm, _) in &on_vrt_frames {
                arena
                    .set_frame_on(frm, 0)
                    .map_err(|e| format!("C_airplane::GameInit on_vrt SetOn(0): {e:?}"))?;
            }
            debustize_frame(arena, Some(key))?;
        }
        self.actors[i]
            .airplane
            .as_mut()
            .ok_or_else(|| "C_airplane::GameInit: NotAirplane".to_string())?
            .apply_game_init(
                vrt_frames,
                on_vrt_frames,
                propeller_axis,
                part_frames,
            );
        Ok(())
    }
    pub fn airplane_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.airplane(actor)
            .map_err(|e| format!("C_airplane::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_airplane::GameDone: {e:?}"))?;
        let (saved_vrt, saved_on_vrt) = {
            let plane = self.actors[i]
                .airplane
                .as_mut()
                .ok_or_else(|| "C_airplane::GameDone: NotAirplane".to_string())?;
            let a = std::mem::take(&mut plane.saved_vrt_on);
            let b = std::mem::take(&mut plane.saved_on_vrt_on);
            plane.reset_for_game_done();
            (a, b)
        };
        for (frm, was_on) in saved_vrt.into_iter().chain(saved_on_vrt) {
            if arena.frame(frm).is_ok() {
                arena
                    .set_frame_on(frm, u32::from(was_on))
                    .map_err(|e| format!("C_airplane::GameDone propeller SetOn: {e:?}"))?;
            }
        }
        self.base_game_done(arena, actor)
    }
    pub fn release_airplane<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].airplane.is_none() || self.actors[i].state.vtable != ActorVtable::Airplane
        {
            return Err(ActorWorldError::NotAirplane);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_airplane(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_airplane<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].airplane.is_none() {
            return Err(ActorWorldError::NotAirplane);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Airplane;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_airplane<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_airplane(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_airplane",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `23` (`C_seagull`, `0x244` B) construction.
    pub fn construct_seagull<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(SEAGULL_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed seagull owner");
        self.actors[i].seagull = Some(SeagullActorState::new());
        self.actors[i].state.vtable = ActorVtable::Seagull;
        self.actors[i].state.word_10 = ACTOR_SEAGULL;
        Ok(actor)
    }
    pub fn seagull(&self, actor: ActorReferenceId) -> Result<&SeagullActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .seagull
            .as_ref()
            .ok_or(ActorWorldError::NotSeagull)
    }
    pub fn seagull_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut SeagullActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .seagull
            .as_mut()
            .ok_or(ActorWorldError::NotSeagull)
    }
    pub fn inspect_seagull(&self, actor: ActorReferenceId) -> Option<&SeagullActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .seagull
            .as_ref()
    }
    pub fn load_seagull_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].seagull.is_none() || self.actors[i].state.vtable != ActorVtable::Seagull {
            return Err(ActorWorldError::NotSeagull);
        }
        let mut empty = ActorDataReader::new(&[]);
        Ok(self.actors[i]
            .seagull
            .as_mut()
            .ok_or(ActorWorldError::NotSeagull)?
            .load_data(&mut empty))
    }
    pub fn seagull_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.seagull(actor)
            .map_err(|e| format!("C_seagull::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_seagull::GameInit: {e:?}"))?;
        self.actors[i].state.set_not_saved(true);
        self.actors[i]
            .seagull
            .as_mut()
            .ok_or_else(|| "C_seagull::GameInit: NotSeagull".to_string())?
            .apply_game_init();
        Ok(())
    }
    pub fn seagull_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.seagull(actor)
            .map_err(|e| format!("C_seagull::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_seagull::GameDone: {e:?}"))?;
        self.actors[i]
            .seagull
            .as_mut()
            .ok_or_else(|| "C_seagull::GameDone: NotSeagull".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_seagull<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].seagull.is_none() || self.actors[i].state.vtable != ActorVtable::Seagull {
            return Err(ActorWorldError::NotSeagull);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_seagull(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_seagull<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].seagull.is_none() {
            return Err(ActorWorldError::NotSeagull);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Seagull;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_seagull<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_seagull(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_seagull",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `24` (`C_turnout`, `0x1a0` B) construction.
    pub fn construct_turnout<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(TURNOUT_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed turnout owner");
        self.actors[i].turnout = Some(TurnoutActorState::new());
        self.actors[i].state.vtable = ActorVtable::Turnout;
        self.actors[i].state.word_10 = ACTOR_TURNOUT;
        Ok(actor)
    }
    pub fn turnout(&self, actor: ActorReferenceId) -> Result<&TurnoutActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .turnout
            .as_ref()
            .ok_or(ActorWorldError::NotTurnout)
    }
    pub fn turnout_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut TurnoutActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .turnout
            .as_mut()
            .ok_or(ActorWorldError::NotTurnout)
    }
    pub fn inspect_turnout(&self, actor: ActorReferenceId) -> Option<&TurnoutActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .turnout
            .as_ref()
    }
    pub fn load_turnout_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].turnout.is_none() || self.actors[i].state.vtable != ActorVtable::Turnout {
            return Err(ActorWorldError::NotTurnout);
        }
        Ok(self.actors[i]
            .turnout
            .as_mut()
            .ok_or(ActorWorldError::NotTurnout)?
            .load_data(reader))
    }
    pub fn turnout_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.turnout(actor)
            .map_err(|e| format!("C_turnout::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_turnout::GameInit: {e:?}"))?;
        let (rail1_name, rail2_name, switched) = {
            let t = self.actors[i]
                .turnout
                .as_ref()
                .ok_or_else(|| "C_turnout::GameInit: NotTurnout".to_string())?;
            (
                t.rail1_name_bytes().to_vec(),
                t.rail2_name_bytes().to_vec(),
                t.switched,
            )
        };
        let resolve_rail = |name: &[u8]| -> Option<(crate::frame_transform::FrameKey, bool)> {
            if name.is_empty() {
                return None;
            }
            let key = arena
                .scene_find_frame(
                    scene,
                    Some(name),
                    PUMPER_ENUMF_ALL,
                    crate::frame_lookup::MAX_LOOKUP_VISITS,
                )
                .ok()
                .flatten()?;
            let was_on = arena.graph.frame_is_on(key).unwrap_or(true);
            Some((key, was_on))
        };
        let rail1 = resolve_rail(&rail1_name);
        let rail2 = resolve_rail(&rail2_name);
        let angle = {
            let t = self.actors[i]
                .turnout
                .as_mut()
                .ok_or_else(|| "C_turnout::GameInit: NotTurnout".to_string())?;
            t.apply_game_init(rail1, rail2);
            t.angle
        };
        if let Some(frame_ref) = self.actors[i].state.frame {
            let key = live_frame_key(arena, frame_ref)?;
            let dir = arena
                .frame_local_direction(key)
                .unwrap_or_else(|_| self.actors[i].state.dir());
            self.actors[i].state.set_dir(dir);
            if angle.is_finite()
                && dir.iter().all(|v| v.is_finite())
                && (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]) > 1e-8
            {
                let _ = arena.set_frame_direction(key, dir, angle);
            }
            arena
                .update_frame(key)
                .map_err(|e| format!("C_turnout::GameInit Update: {e:?}"))?;
        }
        if !switched {
            if let Some((r2, _)) = rail2 {
                arena
                    .set_frame_on(r2, 0)
                    .map_err(|e| format!("C_turnout::GameInit rail2 SetOn(0): {e:?}"))?;
            }
            if let Some((r1, _)) = rail1 {
                arena
                    .set_frame_on(r1, 1)
                    .map_err(|e| format!("C_turnout::GameInit rail1 SetOn(1): {e:?}"))?;
            }
        } else {
            if let Some((r1, _)) = rail1 {
                arena
                    .set_frame_on(r1, 0)
                    .map_err(|e| format!("C_turnout::GameInit rail1 SetOn(0): {e:?}"))?;
            }
            if let Some((r2, _)) = rail2 {
                arena
                    .set_frame_on(r2, 1)
                    .map_err(|e| format!("C_turnout::GameInit rail2 SetOn(1): {e:?}"))?;
            }
        }
        Ok(())
    }
    pub fn turnout_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.turnout(actor)
            .map_err(|e| format!("C_turnout::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_turnout::GameDone: {e:?}"))?;
        let (r1, r2) = {
            let t = self.actors[i]
                .turnout
                .as_mut()
                .ok_or_else(|| "C_turnout::GameDone: NotTurnout".to_string())?;
            let a = t.rail1_frame.zip(t.saved_rail1_on);
            let b = t.rail2_frame.zip(t.saved_rail2_on);
            t.reset_for_game_done();
            (a, b)
        };
        for (frm, was_on) in r1.into_iter().chain(r2) {
            if arena.frame(frm).is_ok() {
                arena
                    .set_frame_on(frm, u32::from(was_on))
                    .map_err(|e| format!("C_turnout::GameDone rail SetOn: {e:?}"))?;
            }
        }
        self.base_game_done(arena, actor)
    }
    pub fn release_turnout<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].turnout.is_none() || self.actors[i].state.vtable != ActorVtable::Turnout {
            return Err(ActorWorldError::NotTurnout);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_turnout(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_turnout<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].turnout.is_none() {
            return Err(ActorWorldError::NotTurnout);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Turnout;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_turnout<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_turnout(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_turnout",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `29` (`C_scatter`, `0xa0` B) construction.
    pub fn construct_scatter<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(SCATTER_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed scatter owner");
        self.actors[i].scatter = Some(ScatterActorState::new());
        self.actors[i].state.vtable = ActorVtable::Scatter;
        self.actors[i].state.word_10 = ACTOR_SCATTER;
        Ok(actor)
    }
    pub fn scatter(&self, actor: ActorReferenceId) -> Result<&ScatterActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .scatter
            .as_ref()
            .ok_or(ActorWorldError::NotScatter)
    }
    pub fn scatter_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut ScatterActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .scatter
            .as_mut()
            .ok_or(ActorWorldError::NotScatter)
    }
    pub fn inspect_scatter(&self, actor: ActorReferenceId) -> Option<&ScatterActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .scatter
            .as_ref()
    }
    pub fn load_scatter_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].scatter.is_none() || self.actors[i].state.vtable != ActorVtable::Scatter {
            return Err(ActorWorldError::NotScatter);
        }
        Ok(self.actors[i]
            .scatter
            .as_mut()
            .ok_or(ActorWorldError::NotScatter)?
            .load_data(reader))
    }
    pub fn scatter_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.scatter(actor)
            .map_err(|e| format!("C_scatter::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_scatter::GameInit: {e:?}"))?;
        self.actors[i].state.set_not_saved(true);
        self.actors[i]
            .scatter
            .as_mut()
            .ok_or_else(|| "C_scatter::GameInit: NotScatter".to_string())?
            .apply_game_init();
        Ok(())
    }
    pub fn scatter_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.scatter(actor)
            .map_err(|e| format!("C_scatter::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_scatter::GameDone: {e:?}"))?;
        self.actors[i]
            .scatter
            .as_mut()
            .ok_or_else(|| "C_scatter::GameDone: NotScatter".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_scatter<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].scatter.is_none() || self.actors[i].state.vtable != ActorVtable::Scatter {
            return Err(ActorWorldError::NotScatter);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_scatter(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_scatter<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].scatter.is_none() {
            return Err(ActorWorldError::NotScatter);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Scatter;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_scatter<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_scatter(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_scatter",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `30` (`C_wagon`, `0x1a8` B) construction.
    pub fn construct_wagon<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(WAGON_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed wagon owner");
        self.actors[i].wagon = Some(WagonActorState::new());
        self.actors[i].state.vtable = ActorVtable::Wagon;
        self.actors[i].state.word_10 = ACTOR_WAGON;
        Ok(actor)
    }
    pub fn wagon(&self, actor: ActorReferenceId) -> Result<&WagonActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .wagon
            .as_ref()
            .ok_or(ActorWorldError::NotWagon)
    }
    pub fn wagon_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut WagonActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .wagon
            .as_mut()
            .ok_or(ActorWorldError::NotWagon)
    }
    pub fn inspect_wagon(&self, actor: ActorReferenceId) -> Option<&WagonActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .wagon
            .as_ref()
    }
    pub fn load_wagon_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].wagon.is_none() || self.actors[i].state.vtable != ActorVtable::Wagon {
            return Err(ActorWorldError::NotWagon);
        }
        let mut empty = ActorDataReader::new(&[]);
        Ok(self.actors[i]
            .wagon
            .as_mut()
            .ok_or(ActorWorldError::NotWagon)?
            .load_data(&mut empty))
    }
    pub fn wagon_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.wagon(actor)
            .map_err(|e| format!("C_wagon::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_wagon::GameInit: {e:?}"))?;
        let pos = self.actors[i].state.pos();
        let dir = self.actors[i].state.dir();
        let frame_ref = self.actors[i].state.frame;
        let mut wheel_frames = Vec::new();
        let mut inv_wheel_radius = 1.0f32;
        if let Some(frame_ref) = frame_ref {
            let key = live_frame_key(arena, frame_ref)?;
            debustize_frame(arena, Some(key))?;
            // Exact native `S_hlp::cbEnumFrame` DFS walk (`GAME 0x4f5b30`):
            // collect frames whose leaf name after last `.` starts with `"kolo"` (case-insensitive).
            let mut stack = vec![key];
            let mut visited = 0usize;
            while let Some(node) = stack.pop() {
                if visited >= crate::frame_lookup::MAX_LOOKUP_VISITS {
                    break;
                }
                visited += 1;
                if let Ok(name) = arena.frame_name_or_empty(node) {
                    if WagonActorState::is_wheel_frame_name(name) {
                        wheel_frames.push(node);
                    }
                }
                if let Ok(links) = arena.links(node) {
                    for child_idx in 0..links.child_count {
                        if let Ok(Some(child)) = arena.child_at(node, child_idx as i32) {
                            stack.push(child);
                        }
                    }
                }
            }
            if let Some(&first_wheel) = wheel_frames.first() {
                if let Ok(bv) = arena.hr_bound_volume_w(first_wheel) {
                    let half_h = (bv.bbox[1][1] - bv.bbox[0][1]) * 0.5;
                    if half_h.is_finite() && half_h > 1e-6 {
                        inv_wheel_radius = 1.0 / half_h;
                    }
                }
            }
        }
        self.actors[i]
            .wagon
            .as_mut()
            .ok_or_else(|| "C_wagon::GameInit: NotWagon".to_string())?
            .apply_game_init(pos, dir, wheel_frames, inv_wheel_radius);
        Ok(())
    }
    pub fn wagon_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.wagon(actor)
            .map_err(|e| format!("C_wagon::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_wagon::GameDone: {e:?}"))?;
        self.actors[i]
            .wagon
            .as_mut()
            .ok_or_else(|| "C_wagon::GameDone: NotWagon".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_wagon<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].wagon.is_none() || self.actors[i].state.vtable != ActorVtable::Wagon {
            return Err(ActorWorldError::NotWagon);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_wagon(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_wagon<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].wagon.is_none() {
            return Err(ActorWorldError::NotWagon);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Wagon;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_wagon<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_wagon(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_wagon",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Kind `31` (`C_irenka`, `0x10c` B) construction.
    pub fn construct_irenka<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(IRENKA_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed irenka owner");
        self.actors[i].irenka = Some(IrenkaActorState::new());
        self.actors[i].state.vtable = ActorVtable::Irenka;
        self.actors[i].state.word_10 = ACTOR_IRENKA;
        Ok(actor)
    }
    pub fn irenka(&self, actor: ActorReferenceId) -> Result<&IrenkaActorState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .irenka
            .as_ref()
            .ok_or(ActorWorldError::NotIrenka)
    }
    pub fn irenka_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut IrenkaActorState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .irenka
            .as_mut()
            .ok_or(ActorWorldError::NotIrenka)
    }
    pub fn inspect_irenka(&self, actor: ActorReferenceId) -> Option<&IrenkaActorState> {
        self.actors
            .iter()
            .find(|a| a.lifetime.reference() == actor)?
            .irenka
            .as_ref()
    }
    pub fn load_irenka_data(&mut self, actor: ActorReferenceId) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].irenka.is_none() || self.actors[i].state.vtable != ActorVtable::Irenka {
            return Err(ActorWorldError::NotIrenka);
        }
        let mut empty = ActorDataReader::new(&[]);
        Ok(self.actors[i]
            .irenka
            .as_mut()
            .ok_or(ActorWorldError::NotIrenka)?
            .load_data(&mut empty))
    }
    pub fn irenka_game_init(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.irenka(actor)
            .map_err(|e| format!("C_irenka::GameInit: {e:?}"))?;
        self.base_game_init(arena, scene, actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_irenka::GameInit: {e:?}"))?;
        let frame_ref = self.actors[i].state.frame;
        if let Some(frame_ref) = frame_ref {
            let key = live_frame_key(arena, frame_ref)?;
            let bv = arena
                .hr_bound_volume(key)
                .unwrap_or(crate::mesh_bounds::MeshBoundVolume {
                    bbox: [[-0.05, 0.0, -1.0], [0.05, 1.0, 1.0]],
                    center: [0.0; 3],
                    radius: 1.0,
                });
            let world_mat = arena
                .world_matrix(key)
                .unwrap_or_else(|_| crate::native_transform::SMatrix::identity());
            let world_scale = arena
                .graph
                .frame_world_scale(key)
                .unwrap_or([1.0, 1.0, 1.0]);
            self.actors[i]
                .irenka
                .as_mut()
                .ok_or_else(|| "C_irenka::GameInit: NotIrenka".to_string())?
                .apply_game_init(bv.bbox, bv.center, world_mat, world_scale);
        } else {
            self.actors[i]
                .irenka
                .as_mut()
                .ok_or_else(|| "C_irenka::GameInit: NotIrenka".to_string())?
                .apply_game_init(
                    [[-0.05, 0.0, -1.0], [0.05, 1.0, 1.0]],
                    [0.0; 3],
                    crate::native_transform::SMatrix::identity(),
                    [1.0, 1.0, 1.0],
                );
        }
        self.actors[i].state.set_not_saved(true);
        Ok(())
    }
    pub fn irenka_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.irenka(actor)
            .map_err(|e| format!("C_irenka::GameDone: {e:?}"))?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_irenka::GameDone: {e:?}"))?;
        self.actors[i]
            .irenka
            .as_mut()
            .ok_or_else(|| "C_irenka::GameDone: NotIrenka".to_string())?
            .reset_for_game_done();
        self.base_game_done(arena, actor)
    }
    pub fn release_irenka<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].irenka.is_none() || self.actors[i].state.vtable != ActorVtable::Irenka {
            return Err(ActorWorldError::NotIrenka);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_irenka(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    pub fn destroy_irenka<F: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut F,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].irenka.is_none() {
            return Err(ActorWorldError::NotIrenka);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Irenka;
        self.destroy_base_inner(actor, backend)
    }
    pub fn delete_irenka<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_irenka(actor, frames)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_irenka",
                    detail,
                })?;
        }
        Ok(())
    }

    /// Unified `GameDone` dispatcher for the 9 newly-graduated scene actor classes
    /// (`DynObject`, `Bottle`, `Dog`, `Airplane`, `Seagull`, `Turnout`, `Scatter`,
    /// `Wagon`, `Irenka`). Returns `Ok(true)` if dispatched, `Ok(false)` otherwise.
    pub fn derived_scene_actor_game_done(
        &mut self,
        arena: &mut crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<bool, String> {
        let vtable = self
            .state(actor)
            .map_err(|e| format!("derived_scene_actor_game_done: {e:?}"))?
            .vtable;
        match vtable {
            ActorVtable::DynObject => self.dyn_object_game_done(arena, actor).map(|()| true),
            ActorVtable::Bottle => self.bottle_game_done(arena, actor).map(|()| true),
            ActorVtable::Dog => self.dog_game_done(arena, actor).map(|()| true),
            ActorVtable::Airplane => self.airplane_game_done(arena, actor).map(|()| true),
            ActorVtable::Seagull => self.seagull_game_done(arena, actor).map(|()| true),
            ActorVtable::Turnout => self.turnout_game_done(arena, actor).map(|()| true),
            ActorVtable::Scatter => self.scatter_game_done(arena, actor).map(|()| true),
            ActorVtable::Wagon => self.wagon_game_done(arena, actor).map(|()| true),
            ActorVtable::Irenka => self.irenka_game_done(arena, actor).map(|()| true),
            _ => Ok(false),
        }
    }

    /// Kind `32` (`C_public_physics`, `0x38c` B) scene-factory construction,
    /// reusing the existing `ActorVtable::PublicPhysics` + `OwnedActor.public_physics`.
    pub fn construct_public_physics<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity
            .checked_add(PUBLIC_PHYSICS_NATIVE_SIZE - 1)
            .ok_or(ActorCreationError {
                actor: None,
                source: ActorWorldError::InvalidBacking,
            })?;
        struct SizedCollection<'a, B: ActorCollectionBackend + ?Sized>(&'a mut B);
        impl<B: ActorCollectionBackend + ?Sized> ActorCollectionBackend for SizedCollection<'_, B> {
            fn allocate_collection(
                &mut self,
                world: &ActorWorld,
                source: ActorSource,
                bytes: u32,
            ) -> Result<ActorStorageId, String> {
                self.0.allocate_collection(world, source, bytes)
            }
            fn free_collection(
                &mut self,
                world: &ActorWorld,
                source: ActorSource,
                old: Option<ActorStorageId>,
            ) -> Result<(), String> {
                self.0.free_collection(world, source, old)
            }
        }
        let mut adapter = SizedCollection(backend);
        self.construct_temporary_box(identity, base, TemporaryBoxKind::Public, &mut adapter)
    }
    pub fn public_physics_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut crate::ph_thing_state::PhThingState, ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].state.vtable != ActorVtable::PublicPhysics {
            return Err(ActorWorldError::NotPublicPhysics);
        }
        self.actors[i]
            .physical_thing_mut()
            .ok_or(ActorWorldError::NotPublicPhysics)
    }
    pub fn load_public_physics_data(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].public_physics.is_none()
            || self.actors[i].state.vtable != ActorVtable::PublicPhysics
        {
            return Err(ActorWorldError::NotPublicPhysics);
        }
        Ok(0)
    }
    pub fn public_physics_game_init_admission(
        &self,
        arena: &crate::model_loading::ModelArena,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.base_game_init_admission(arena, actor)?;
        let thing = self.public_physics(actor)?;
        let i = self
            .index(actor)
            .map_err(|e| format!("C_public_physics: {e:?}"))?;
        let frame = self.actors[i]
            .state
            .frame
            .ok_or_else(|| "C_public_physics has no frame".to_string())?;
        live_frame_key(arena, frame)?;
        if thing.coll.in_cell() {
            return Err(
                "C_public_physics::GameInit over a thing still in the dynamic grid (a second GameInit is not ported)"
                    .into(),
            );
        }
        if matches!(thing.sound, crate::ph_thing_state::PhThingSound::Frame(_)) {
            return Err(
                "C_public_physics::GameInit over a thing holding a sound frame (a second GameInit is not ported)"
                    .into(),
            );
        }
        Ok(())
    }
    pub fn public_physics_game_done(
        &mut self,
        actor: ActorReferenceId,
        arena: &mut crate::model_loading::ModelArena,
        collision: &mut crate::game_collision::GameCollision,
    ) -> Result<(), String> {
        self.release_public_physics(actor, arena, collision)
    }
    pub fn release_public_physics_actor<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].public_physics.is_none()
            || self.actors[i].state.vtable != ActorVtable::PublicPhysics
        {
            return Err(ActorWorldError::NotPublicPhysics);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            struct SizedFrames<'a, F: ActorFrameBackend + ?Sized>(&'a mut F);
            impl<F: ActorFrameBackend + ?Sized> ActorFrameBackend for SizedFrames<'_, F> {
                fn init_car_owner(
                    &mut self,
                    world: &mut ActorWorld,
                    actor: ActorReferenceId,
                    frame: Option<FrameReferenceId>,
                ) -> Result<bool, String> {
                    self.0.init_car_owner(world, actor, frame)
                }
                fn destroy_car_resources(
                    &mut self,
                    world: &mut ActorWorld,
                    actor: ActorReferenceId,
                ) -> Result<(), String> {
                    self.0.destroy_car_resources(world, actor)
                }
                fn frame_is_model(
                    &mut self,
                    world: &mut ActorWorld,
                    frame: FrameReferenceId,
                ) -> Result<bool, String> {
                    self.0.frame_is_model(world, frame)
                }
                fn stop_model_animation(
                    &mut self,
                    world: &mut ActorWorld,
                    frame: FrameReferenceId,
                    index: u32,
                ) -> Result<(), String> {
                    self.0.stop_model_animation(world, frame, index)
                }
                fn actor_data(
                    &mut self,
                    world: &mut ActorWorld,
                    frame: FrameReferenceId,
                ) -> Result<FrameActorData, String> {
                    self.0.actor_data(world, frame)
                }
                fn clear_actor_data(
                    &mut self,
                    world: &mut ActorWorld,
                    frame: FrameReferenceId,
                ) -> Result<(), String> {
                    self.0.clear_actor_data(world, frame)
                }
                fn find_child(
                    &mut self,
                    world: &mut ActorWorld,
                    frame: FrameReferenceId,
                    name: &[u8],
                    flags: u32,
                ) -> Result<Option<FrameReferenceId>, String> {
                    self.0.find_child(world, frame, name, flags)
                }
                fn set_child_enabled(
                    &mut self,
                    world: &mut ActorWorld,
                    child: FrameReferenceId,
                    enabled: u32,
                ) -> Result<(), String> {
                    self.0.set_child_enabled(world, child, enabled)
                }
                fn release_frame(
                    &mut self,
                    world: &mut ActorWorld,
                    frame: FrameReferenceId,
                ) -> Result<(), String> {
                    self.0.release_frame(world, frame)
                }
            }
            struct SizedDealloc<'a, B: ActorDeallocationBackend + ?Sized>(&'a mut B);
            impl<B: ActorDeallocationBackend + ?Sized> ActorDeallocationBackend for SizedDealloc<'_, B> {
                fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String> {
                    self.0.free_actor(world, identity)
                }
            }
            let mut f_adapter = SizedFrames(frames);
            let mut b_adapter = SizedDealloc(backend);
            self.delete_public_physics(actor, &mut f_adapter, &mut b_adapter)?;
        }
        Ok(count)
    }
    /// Native LoadData returns AL1 even when bounded read guards skip fields.
    /// Returns consumed payload bytes for host inspection, not a native status.
    pub fn load_railway_data(
        &mut self,
        actor: ActorReferenceId,
        payload: &[u8],
    ) -> Result<usize, ActorWorldError> {
        let i = self.ready(actor)?;
        let railway = self.actors[i]
            .railway
            .as_mut()
            .ok_or(ActorWorldError::NotRailway)?;
        Ok(railway.load_payload(payload))
    }
    /// Actual Human primary-base construction. Factory kind3 remains absent;
    /// this owner is composed by the genuine Player/Entity constructors.
    pub fn construct_human<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: HumanSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        let actor = self.construct_base(identity, base, backend)?;
        let i = self.index(actor).expect("constructed human base");
        self.actors[i].human = Some(HumanState::construct(seed));
        self.actors[i].state.vtable = ActorVtable::Human;
        self.actors[i].state.word_10 = 3;
        self.actors[i].state.word_14 = 2;
        Ok(actor)
    }
    pub fn construct_player<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        seed: PlayerSeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0xaff).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let actor = self.construct_human(identity, base, seed.human, backend)?;
        let i = self.index(actor).expect("constructed player base");
        let human = self.actors[i].human.as_mut().ok_or(ActorCreationError {
            actor: Some(actor),
            source: ActorWorldError::NotHuman,
        })?;
        let player = PlayerState::construct(seed.allocator_tag, human);
        self.actors[i].player = Some(player);
        self.actors[i].state.vtable = ActorVtable::Player;
        self.actors[i].state.word_10 = 2;
        Ok(actor)
    }
    pub fn construct_entity<B: ActorCollectionBackend + ?Sized>(
        &mut self,
        identity: u32,
        base: BaseActorSeed,
        mut seed: EntitySeed,
        backend: &mut B,
    ) -> Result<ActorReferenceId, ActorCreationError> {
        identity.checked_add(0x128b).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        let program_identity = identity.checked_add(0xa9c).ok_or(ActorCreationError {
            actor: None,
            source: ActorWorldError::InvalidBacking,
        })?;
        seed.program.address_high_byte = (program_identity >> 24) as u8;
        let actor = self.construct_human(identity, base, seed.human.clone(), backend)?;
        let i = self.index(actor).expect("constructed entity base");
        self.actors[i].entity = Some(EntityState::construct(seed));
        self.actors[i].state.vtable = ActorVtable::Entity;
        self.actors[i].state.word_10 = 27;
        Ok(actor)
    }
    pub fn human(&self, actor: ActorReferenceId) -> Result<&HumanState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .human
            .as_ref()
            .ok_or(ActorWorldError::NotHuman)
    }
    pub fn human_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut HumanState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)
    }
    /// InsertNew can change both the receiving inventory and the source
    /// magazine. Resolve both incarnations before exposing either owner.
    pub(crate) fn human_pair_mut(
        &mut self,
        first: ActorReferenceId,
        second: ActorReferenceId,
    ) -> Result<(&mut HumanState, &mut HumanState), ActorWorldError> {
        let indices = [self.index(first)?, self.index(second)?];
        let [a, b] = self
            .actors
            .get_disjoint_mut(indices)
            .map_err(|_| ActorWorldError::DuplicateIdentity)?;
        Ok((
            a.human.as_mut().ok_or(ActorWorldError::NotHuman)?,
            b.human.as_mut().ok_or(ActorWorldError::NotHuman)?,
        ))
    }
    /// An actor-targeted animation track reads and writes C_actor's pose
    /// while advancing the same actor's embedded human animation machine.
    pub(crate) fn human_animation_owners(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(&mut BaseActorState, &mut HumanState), ActorWorldError> {
        let index = self.index(actor)?;
        let entry = &mut self.actors[index];
        Ok((
            &mut entry.state,
            entry.human.as_mut().ok_or(ActorWorldError::NotHuman)?,
        ))
    }
    pub fn player(&self, actor: ActorReferenceId) -> Result<&PlayerState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .player
            .as_ref()
            .ok_or(ActorWorldError::NotPlayer)
    }
    pub fn player_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut PlayerState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .player
            .as_mut()
            .ok_or(ActorWorldError::NotPlayer)
    }
    pub fn entity(&self, actor: ActorReferenceId) -> Result<&EntityState, ActorWorldError> {
        self.actors[self.index(actor)?]
            .entity
            .as_ref()
            .ok_or(ActorWorldError::NotEntity)
    }
    pub fn entity_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<&mut EntityState, ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .entity
            .as_mut()
            .ok_or(ActorWorldError::NotEntity)
    }
    pub fn human_and_player_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(&mut HumanState, &mut PlayerState), ActorWorldError> {
        let i = self.index(actor)?;
        let owner = &mut self.actors[i];
        let human = owner.human.as_mut().ok_or(ActorWorldError::NotHuman)?;
        let player = owner.player.as_mut().ok_or(ActorWorldError::NotPlayer)?;
        Ok((human, player))
    }
    pub fn human_and_entity_mut(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(&mut HumanState, &mut EntityState), ActorWorldError> {
        let i = self.index(actor)?;
        let owner = &mut self.actors[i];
        let human = owner.human.as_mut().ok_or(ActorWorldError::NotHuman)?;
        let entity = owner.entity.as_mut().ok_or(ActorWorldError::NotEntity)?;
        Ok((human, entity))
    }
    /// Live Process scratch of an entity actor for program dispatch. The
    /// actor stays the authoritative owner; dispatch round-trips every value
    /// back through [`Self::store_entity_process_state`].
    pub fn entity_process_state(
        &self,
        actor: ActorReferenceId,
    ) -> Result<EntityProcessState, ActorWorldError> {
        Ok(self.entity(actor)?.process_state())
    }
    pub fn store_entity_process_state(
        &mut self,
        actor: ActorReferenceId,
        state: &EntityProcessState,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i]
            .entity
            .as_mut()
            .ok_or(ActorWorldError::NotEntity)?
            .store_process_state(state);
        Ok(())
    }
    /// Script `GETENEMYAISTATE` (`174`, `C_program.cpp:5698`): reads normalized
    /// AI state (`ENTITY_STATE_*`, stripping `ENTITY_STATE_STOPPED=10000` and
    /// `ENTITY_STATE_BLOCKED=666`) for an `ACTOR_ENTITY`, or `None` for non-entities.
    pub fn entity_ai_state(&self, actor: ActorReferenceId) -> Result<Option<u32>, ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].state.vtable != ActorVtable::Entity {
            return Ok(None);
        }
        let Some(entity) = self.actors[i].entity.as_ref() else {
            return Ok(None);
        };
        let mut state = entity.game_init_state().ai_state;
        if state >= crate::ai_entity_core::ENTITY_STATE_STOPPED {
            state -= crate::ai_entity_core::ENTITY_STATE_STOPPED;
        }
        if state >= crate::ai_entity_core::ENTITY_STATE_BLOCKED {
            state -= crate::ai_entity_core::ENTITY_STATE_BLOCKED;
        }
        Ok(Some(state))
    }
    /// Script `ENEMY_LOCKSTATE` (`0x1026`, `jp_ai_entity.cpp:11156`): updates
    /// locked AI state/substate on an `ACTOR_ENTITY` (silent no-op on non-entities).
    pub fn set_entity_lock_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
        substate: u32,
        unlock: bool,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if let Some(entity) = self.actors[i].entity.as_mut() {
            let gi = entity.game_init_state_mut();
            if unlock {
                gi.locked_state = crate::entity_actor::game_init::ENTITY_STATE_NONE;
                gi.locked_substate = 0;
            } else {
                gi.locked_state = state;
                gi.locked_substate = substate as i32;
            }
        }
        Ok(())
    }
    /// Take an entity actor's embedded program for one tick. The actor keeps
    /// its identity and phase; only the program moves. The caller must return
    /// it through [`Self::return_entity_program`] on every path, including
    /// failed ticks: dropping a live program is host cleanup, never a
    /// sanctioned native free. This manual API does not provide unwind
    /// restoration. MissionProgramWorldContext uses a host dispatch lease
    /// instead; while that lease is active, take/return and current-owner
    /// lifetime/source operations refuse before changing the actor.
    pub fn take_entity_program(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<CProgram>, ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        Ok(self.actors[i]
            .entity
            .as_mut()
            .ok_or(ActorWorldError::NotEntity)?
            .program
            .take())
    }
    pub fn return_entity_program(
        &mut self,
        actor: ActorReferenceId,
        program: Option<CProgram>,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.guard_program_dispatch(actor)?;
        self.actors[i]
            .entity
            .as_mut()
            .ok_or(ActorWorldError::NotEntity)?
            .program = program;
        Ok(())
    }
    /// Take a detector actor's embedded program for one init or tick pass. The
    /// actor keeps its identity and phase; only the program moves. The caller
    /// must return it through [`Self::return_detector_program`] on every path,
    /// including failed passes: dropping a live program is host cleanup, never
    /// a sanctioned native free. This mirrors [`Self::take_entity_program`]
    /// for the C_detector::GameInit (mafia-re 113b5b6
    /// game/actors/C_detector.cpp:44-58, GAME 0x432a00) C_program::Init prefix
    /// (GAME 0x461580) and for the C_detector::Process tick dispatch (GAME
    /// 0x433d10, C_detector.cpp:189-271).
    pub fn take_detector_program(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<CProgram>, ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        Ok(self.actors[i]
            .detector
            .as_mut()
            .ok_or(ActorWorldError::NotDetector)?
            .program
            .take())
    }
    pub fn return_detector_program(
        &mut self,
        actor: ActorReferenceId,
        program: Option<CProgram>,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.guard_program_dispatch(actor)?;
        self.actors[i]
            .detector
            .as_mut()
            .ok_or(ActorWorldError::NotDetector)?
            .program = program;
        Ok(())
    }
    /// Owned slice of C_detector::Init (mafia-re game/actors/C_detector.cpp:24-30,
    /// GAME 0x432990): zero the human_types mask (+0xd8). The C_actor::Init
    /// gate and the actor=self assignment stay with the base owner.
    pub fn init_detector(&mut self, actor: ActorReferenceId) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        let detector = self.actors[i]
            .detector
            .as_mut()
            .ok_or(ActorWorldError::NotDetector)?;
        detector.bytes_d8_ef[..4].copy_from_slice(&[0; 4]);
        Ok(())
    }
    /// GAME 0x406da0 C_actor::SetActState (mafia-re c894500
    /// game/actors/C_actor.cpp:1364-1372; Game.exe body read with
    /// llvm-objdump: `mov eax,[ecx+0x1c]; cmp eax,2; je ret; cmp eax,[esp+4];
    /// je ret; mov eax,[0x63788c]; mov eax,[eax+0x24]; mov byte [eax+0x10c],1;
    /// mov [ecx+0x1c],edx; ret 4`). An actor in ACTSTATE_NONE keeps it and
    /// the same state stores nothing; otherwise the game's
    /// `act_state_changed` (C_game +0x10c) is raised first, then the +0x1c
    /// word is stored. The caller lends the game's flag; without it a store
    /// that would run refuses before any effect (no silent drop of the
    /// notification). Returns whether the store ran.
    pub fn set_actor_act_state(
        &mut self,
        actor: ActorReferenceId,
        state: u32,
        game_act_state_changed: Option<&mut bool>,
    ) -> Result<bool, ActorWorldError> {
        self.state_mut_inner(actor)?
            .set_act_state(state, game_act_state_changed)
    }
    /// C_program's ENTITY/PLAYER inventory gate. A valid actor of another
    /// kind is skipped, a stale identity or missing human owner is an error.
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:3915-4046.
    pub(crate) fn script_inventory_owner(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<&mut HumanState>, ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Ok(None);
        }
        self.actors[i]
            .human
            .as_mut()
            .map(Some)
            .ok_or(ActorWorldError::NotHuman)
    }
    /// Original C_actor::GetDead read (mafia-re game/actors/C_actor.h:359 at
    /// 0x5e, GetDead GAME 0x47afc0) for GETACTORSDIST. Stale actors propagate.
    pub fn actor_dead(&self, actor: ActorReferenceId) -> Result<bool, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].state.get_dead())
    }
    /// Test/host setter for the dead latch (Tick producer deferred).
    pub fn set_actor_dead(
        &mut self,
        actor: ActorReferenceId,
        dead: bool,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i].state.set_dead(dead);
        Ok(())
    }
    /// Working-name world projection of C_actor::GetSubtype (mafia-re 113b5b6
    /// game/actors/C_actor.h:393-397): read the 0x14 subtype word through the
    /// staged actor. No new RVA is claimed here: the base entry is retained in
    /// the overlay as BaseActorState::subtype, so this wrapper only stages the
    /// lookup. Stale actors propagate.
    pub fn actor_subtype(&self, actor: ActorReferenceId) -> Result<u32, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].state.subtype())
    }
    /// Working-name world projection of C_actor::GetType (mafia-re 113b5b6
    /// game/actors/C_actor.h:296-299): read the 0x10 type word through the
    /// staged actor. No RVA is claimed: the read is inlined with no standalone
    /// FUNCTION copy (VC6 left callers out of line and folded copies with
    /// C_mission::GetScene), so this wrapper only stages the lookup. Stale
    /// actors propagate.
    pub fn actor_type_word(&self, actor: ActorReferenceId) -> Result<u32, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].state.actor_type())
    }
    /// Working-name world projection of C_actor::GetActState (mafia-re 113b5b6
    /// game/actors/C_actor.h:283-286): read the 0x1c act-state word through
    /// the staged actor. No RVA is claimed: the read is inlined with no
    /// standalone FUNCTION copy (C_game::ChangeActState reads it at call
    /// sites), so this wrapper only stages the lookup. Stale actors propagate.
    pub fn actor_act_state_word(&self, actor: ActorReferenceId) -> Result<u32, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].state.act_state())
    }
    /// Working-name world projection of C_actor::GetActFlags (mafia-re 113b5b6
    /// game/actors/C_actor.h:447-450): read the 0x04 act-flags word through
    /// the staged actor. No new RVA is claimed here: the folded copy needs no
    /// new owner and the base leaf already stages the word, so this wrapper
    /// only stages the lookup. Stale actors propagate.
    pub fn actor_act_flags_word(&self, actor: ActorReferenceId) -> Result<u32, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].state.act_flags())
    }
    /// Working-name world projection of C_actor::GetAlive (mafia-re 113b5b6
    /// game/actors/C_actor.h:427-430): read the 0x5d alive latch through the
    /// staged actor. No new RVA is claimed here: the base entry is retained in
    /// the overlay as BaseActorState::alive, so this wrapper only stages the
    /// lookup. Stale actors propagate.
    pub fn actor_alive(&self, actor: ActorReferenceId) -> Result<bool, ActorWorldError> {
        Ok(self.actors[self.index(actor)?].state.alive())
    }
    /// Original C_human::GetCar read (mafia-re game/actors/C_human.h:1120 GAME
    /// 0x47b7b0) for HUMAN_GETOWNER. Returns None for a resolved non-human
    /// (native type gate, caller advances without dest write); Some carries
    /// the live car latch (None for no car, caller writes null). Stale actors
    /// propagate. The three-conjunct nulling gate (GetCar()->GetType() ==
    /// ACTOR_CAR plus action_state != HUMAN_ACTION_CAR && seat > -1 per
    /// C_program.cpp:4325, HUMAN_ACTION_CAR 9 per C_human.h:145) needs
    /// enter-car AI and stays DEFERRED with the seat/action writers.
    pub fn human_car(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<Option<ActorReferenceId>>, ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Ok(None);
        }
        let human = self.actors[i]
            .human
            .as_ref()
            .ok_or(ActorWorldError::NotHuman)?;
        Ok(Some(human.car()))
    }
    /// Property read for HUMAN_GETPROPERTY/SETPROPERTY (mafia-re c894500
    /// game/mission/C_program.cpp:4438-4501). LHR's `properties` bank is the
    /// native max_properties and `current_properties` the native properties.
    /// None for a resolved non-human (native type gate). Stale actors
    /// propagate.
    pub fn human_property(
        &self,
        actor: ActorReferenceId,
        property: usize,
    ) -> Result<Option<crate::script_lookup::HumanPropertyRead>, ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Ok(None);
        }
        let human = self.actors[i]
            .human
            .as_ref()
            .ok_or(ActorWorldError::NotHuman)?;
        Ok(Some(crate::script_lookup::HumanPropertyRead {
            current: human.current_properties.float_component(property),
            max: human.properties.float_component(property),
            energy: human
                .current_properties
                .float_component(crate::human_actor::HUMAN_PROPERTY_ENERGY),
            alive: self.actors[i].state.alive(),
            // Natively `human == GetPlayer()` (C_program.cpp:4481); see the
            // `players` field: not yet the session's `player`.
            game_player: self.players[0] == Some(actor),
            wingman: human.wingman(),
        }))
    }
    /// C_human::SetWingman store for WINGMAN_SETINDICATOR. Non-humans are a
    /// host defect here: the caller has already passed the type gate.
    pub fn set_human_wingman(
        &mut self,
        actor: ActorReferenceId,
        slot: i32,
        name: u32,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Err(ActorWorldError::NotHuman);
        }
        self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)?
            .set_wingman(slot, name);
        Ok(())
    }
    /// Current-bank store for HUMAN_SETPROPERTY. Non-humans are a host
    /// defect here: the caller has already passed the type gate.
    pub fn set_human_property(
        &mut self,
        actor: ActorReferenceId,
        property: usize,
        value: f32,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Err(ActorWorldError::NotHuman);
        }
        self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)?
            .current_properties
            .set_component_bits(property, value.to_bits());
        Ok(())
    }
    /// Test/host setter for the human car latch (enter-car AI deferred).
    pub fn set_human_car(
        &mut self,
        actor: ActorReferenceId,
        car: Option<ActorReferenceId>,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Entity | ActorVtable::Player
        ) {
            return Err(ActorWorldError::NotHuman);
        }
        self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)?
            .set_car(car);
        Ok(())
    }
    /// CAR_GETSPEED reads velocity magnitude in m/s (mafia-re 2a0d9f5
    /// game/vehicles/C_Vehicle.h:1233-1242, game/mission/C_program.cpp:5418-5425).
    /// The host integrator retains its signed longitudinal speed.
    pub fn car_speed(&self, actor: ActorReferenceId) -> Result<Option<f32>, ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Car | ActorVtable::CarEx
        ) {
            return Ok(None);
        }
        let car = self.actors[i]
            .car
            .as_ref()
            .ok_or(ActorWorldError::UnsupportedVtable)?;
        Ok(Some(car.script_speed_mps().abs()))
    }
    /// Test/host setter for the car speed latch.
    pub fn set_car_speed(
        &mut self,
        actor: ActorReferenceId,
        speed_mps: f32,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Car | ActorVtable::CarEx
        ) {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?
            .set_script_speed_mps(speed_mps);
        Ok(())
    }
    /// ISCARUSABLE applies the CAR type gate before reading the live vehicle.
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:5374-5380 and
    /// game/vehicles/C_car.cpp:4133-4181 (GAME 0x429850).
    pub fn is_car_usable(&self, actor: ActorReferenceId) -> Result<Option<bool>, ActorWorldError> {
        let owner = &self.actors[self.index(actor)?];
        if owner.state.actor_type() != ACTOR_CAR {
            return Ok(None);
        }
        let car = owner
            .car
            .as_ref()
            .ok_or(ActorWorldError::UnsupportedVtable)?;
        let services = self
            .car_services
            .as_ref()
            .ok_or(ActorWorldError::InvalidBacking)?;
        car.script_car_usable(services, || owner.state.get_dead())
            .map(Some)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "IsCarUsable",
                detail,
            })
    }
    /// Original C_car::SetBreakMotor store (mafia-re game/vehicles/C_car.h:193
    /// GAME 0x47b3e0, break_motor at 0x210d; C_program.cpp:5002). Returns
    /// false for a resolved non-car (native type gate, no store); true after
    /// storing. Stale actors propagate.
    pub fn set_car_break_motor(
        &mut self,
        actor: ActorReferenceId,
        on: bool,
    ) -> Result<bool, ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Car | ActorVtable::CarEx
        ) {
            return Ok(false);
        }
        self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?
            .set_break_motor(on);
        Ok(true)
    }
    /// Original CAR_FORCESTOP tail (mafia-re game/mission/C_program.cpp:5803:
    /// `Deactivate(0)` + `Reset(0.0f, true)`). Returns false for a resolved
    /// non-car (native type gate, no store); true after latching. The
    /// physics/AI effects of those calls stay DEFERRED. Stale propagates.
    pub fn force_stop_car(&mut self, actor: ActorReferenceId) -> Result<bool, ActorWorldError> {
        let i = self.index(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Car | ActorVtable::CarEx
        ) {
            return Ok(false);
        }
        self.actors[i]
            .car
            .as_mut()
            .ok_or(ActorWorldError::UnsupportedVtable)?
            .apply_force_stop();
        Ok(true)
    }
    /// Original C_player::LockControls store (mafia-re game/actors/C_player.h:60
    /// GAME 0x595f00 STUB; C_program.cpp:4172) for PLAYER_LOCKCONTROLS.
    /// Locks the game player (players[0]); no player advances without effect.
    /// Natively the player is `GetPlayer()` (C_program.cpp:4358); `players[0]`
    /// is not yet routed to the session's `player` (see the field).
    /// Do_Breath stays DEFERRED. Stale player propagates as a host defect.
    pub fn set_player_controls_locked(&mut self, locked: bool) -> Result<(), ActorWorldError> {
        let Some(player) = self.players[0] else {
            return Ok(());
        };
        let i = self.index(player)?;
        self.actors[i]
            .player
            .as_mut()
            .ok_or(ActorWorldError::NotPlayer)?
            .set_controls_locked(locked);
        Ok(())
    }
    /// Original C_program::SetEvent for a target actor's embedded program.
    /// Returns true if the caller should advance (no event or event started),
    /// false if the caller should jump to its label (already inside an event).
    /// Only entity and detector programs are considered; other actors return
    /// true (no jump), matching the native type gate. Stale actors propagate.
    /// A started event ends with the native `actor->SetActState(ACTSTATE_ACTIVE)`
    /// (mafia-re c894500 game/mission/C_program.cpp:2821-2822) through
    /// [`Self::set_actor_act_state`] with the lent game flag. Without a flag
    /// the call refuses before the program moves whenever that store could
    /// run; the outcome (no event, busy) is not predicted first, so this
    /// also refuses calls that would not reach the store. Every ported
    /// caller with a game owner lends the flag.
    pub fn program_set_event(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
        game_act_state_changed: Option<&mut bool>,
    ) -> Result<bool, ActorWorldError> {
        self.program_set_event_with_caller(actor, event_id, game_act_state_changed, None)
    }

    pub(crate) fn program_set_event_with_caller(
        &mut self,
        actor: ActorReferenceId,
        event_id: i32,
        game_act_state_changed: Option<&mut bool>,
        suspended: Option<crate::original_program::SessionCommand>,
    ) -> Result<bool, ActorWorldError> {
        let i = self.index(actor)?;
        self.guard_program_dispatch(actor)?;
        if let Some(call) = suspended {
            if call.issuer() != actor
                || !matches!(
                    self.program_register_source(actor)?,
                    crate::original_program::ScriptRegisterSource::Stored(_)
                )
            {
                return Err(ActorWorldError::Busy(actor));
            }
        }
        let is_entity = self.actors[i].entity.is_some();
        let is_detector = self.actors[i].detector.is_some();
        if !is_entity && !is_detector {
            return Ok(true);
        }
        if game_act_state_changed.is_none()
            && set_act_state_applies(self.actors[i].state.state_1c, ACTSTATE_ACTIVE)
        {
            return Err(ActorWorldError::Effect {
                stage: "SetEvent SetActState",
                detail: "C_game act_state_changed owner unavailable".into(),
            });
        }
        let outcome = {
            let entry = &mut self.actors[i];
            let result = if let Some(entity) = &mut entry.entity {
                let (program, process) = entity.program_and_process_mut();
                let Some(program) = program else {
                    return Ok(true);
                };
                program.set_actor_event(event_id, Some(process), suspended)
            } else if let Some(detector) = &mut entry.detector {
                match &mut detector.program {
                    Some(p) => p.set_actor_event(event_id, None, suspended),
                    None => return Ok(true),
                }
            } else {
                return Ok(true);
            };
            result.map_err(|detail| {
                ActorWorldError::Program(crate::original_program::ProgramError::Effect {
                    stage: "set_event",
                    detail,
                })
            })?
        };
        match outcome {
            crate::original_program::SetEventOutcome::NoEvent => Ok(true),
            crate::original_program::SetEventOutcome::Started => {
                self.set_actor_act_state(actor, ACTSTATE_ACTIVE, game_act_state_changed)?;
                Ok(true)
            }
            crate::original_program::SetEventOutcome::Busy => Ok(false),
        }
    }
    pub fn inspect_human(&self, actor: ActorReferenceId) -> Option<&HumanState> {
        self.actors
            .iter()
            .find(|owned| owned.lifetime.reference() == actor)?
            .human
            .as_ref()
    }
    pub fn inspect_entity(&self, actor: ActorReferenceId) -> Option<&EntityState> {
        self.actors
            .iter()
            .find(|owned| owned.lifetime.reference() == actor)?
            .entity
            .as_ref()
    }
    fn init_human_owner<B: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frame: Option<FrameReferenceId>,
        backend: &mut B,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        self.actors[i].phase = ActorPhase::Initializing;
        let result = (|| {
            // Entity stores the secondary C_program owner before Human's
            // null/type/base guards, including every rejected Init prefix.
            if let Some(entity) = self.actors[i].entity.as_mut() {
                entity
                    .program
                    .as_mut()
                    .expect("constructed entity program")
                    .set_owner(Some(actor))
                    .map_err(ActorWorldError::Program)?;
            }
            let Some(frame) = frame else {
                return Ok(false);
            };
            if !backend
                .frame_is_model(self, frame)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "human_frame_kind",
                    detail,
                })?
            {
                return Ok(false);
            }
            if !self.init_inner(actor, frame, backend)? {
                return Ok(false);
            }
            let i = self.index(actor)?;
            self.actors[i]
                .human
                .as_mut()
                .ok_or(ActorWorldError::NotHuman)?
                .human_type_mask = 0;
            for (name, target_e) in [
                (b"targetE".as_slice(), true),
                (b"targetN".as_slice(), false),
            ] {
                let frame = self
                    .state(actor)?
                    .frame
                    .ok_or(ActorWorldError::MissingAttachedFrame)?;
                let found = backend
                    .find_child(self, frame, name, 0x40)
                    .map_err(|detail| ActorWorldError::Effect {
                        stage: "human_find_target",
                        detail,
                    })?;
                let i = self.index(actor)?;
                let human = self.actors[i]
                    .human
                    .as_mut()
                    .ok_or(ActorWorldError::NotHuman)?;
                if target_e {
                    human.target_e = found;
                } else {
                    human.target_n = found;
                }
            }
            if let Some(child) = self.human(actor)?.target_e {
                backend
                    .set_child_enabled(self, child, 0)
                    .map_err(|detail| ActorWorldError::Effect {
                        stage: "human_disable_target_e",
                        detail,
                    })?;
            }
            if let Some(child) = self.human(actor)?.target_n {
                backend
                    .set_child_enabled(self, child, 0)
                    .map_err(|detail| ActorWorldError::Effect {
                        stage: "human_disable_target_n",
                        detail,
                    })?;
            }
            let frame = self
                .state(actor)?
                .frame
                .ok_or(ActorWorldError::MissingAttachedFrame)?;
            let base = backend
                .find_child(self, frame, b"base", 0xffff)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "human_find_base",
                    detail,
                })?;
            let i = self.index(actor)?;
            self.actors[i]
                .human
                .as_mut()
                .ok_or(ActorWorldError::NotHuman)?
                .base_frame = base;
            if self.actors[i].player.is_some() {
                self.actors[i]
                    .human
                    .as_mut()
                    .ok_or(ActorWorldError::NotHuman)?
                    .human_type_mask = 1;
            }
            Ok(true)
        })();
        let i = self.index(actor)?;
        self.actors[i].phase = if result.is_err() {
            ActorPhase::InitializationInterrupted
        } else {
            ActorPhase::Ready
        };
        result
    }
    pub fn load_human_data(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        if self.actors[i].human.is_none() {
            return Err(ActorWorldError::NotHuman);
        }
        self.actors[i].phase = ActorPhase::Loading;
        let result = self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)
            .and_then(|human| {
                human
                    .load_source_data(reader)
                    .map_err(ActorWorldError::HumanData)
            });
        self.actors[i].phase = if result.is_err() {
            ActorPhase::LoadingInterrupted
        } else {
            ActorPhase::Ready
        };
        result
    }
    pub fn load_entity_data<P: ProgramBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut ActorDataReader<'_>,
        replacements: &[ProgramReplacement],
        mission_path: Option<&[u8]>,
        frames: &dyn FrameLookupBackend,
        backend: &mut P,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        if self.actors[i].entity.is_none() {
            return Err(ActorWorldError::NotEntity);
        }
        self.actors[i].phase = ActorPhase::Loading;
        let result = self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)
            .and_then(|human| {
                human
                    .load_source_data(reader)
                    .map_err(ActorWorldError::HumanData)
            });
        if let Err(error) = result {
            self.actors[i].phase = ActorPhase::LoadingInterrupted;
            return Err(error);
        }
        // The derived version byte is ignored, including an unavailable bounded
        // read. CProgram sees the exact same cursor after this native operation.
        reader.read_bounded(&mut [0]);
        let Some(mut program) = self.actors[i]
            .entity
            .as_mut()
            .and_then(|entity| entity.program.take())
        else {
            self.actors[i].phase = ActorPhase::LoadingInterrupted;
            return Err(ActorWorldError::NotEntity);
        };
        let mut context = ActorProgramContext {
            world: self,
            frames,
            mission_path,
        };
        let result = program.load_source_code(reader, replacements, &mut context, backend);
        if let Some(entity) = self.actors[i].entity.as_mut() {
            entity.program = Some(program);
        }
        self.actors[i].phase = if result.is_err() {
            ActorPhase::LoadingInterrupted
        } else {
            ActorPhase::Ready
        };
        result.map_err(ActorWorldError::Program)
    }
    fn begin_human_destruction(
        &mut self,
        actor: ActorReferenceId,
        vtable: ActorVtable,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.guard_program_dispatch(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::InitializationInterrupted
                | ActorPhase::LoadingInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.actors[i].human.is_none() {
            return Err(ActorWorldError::NotHuman);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = vtable;
        Ok(())
    }
    fn human_destruction_result(
        &mut self,
        actor: ActorReferenceId,
        result: Result<(), ActorWorldError>,
    ) -> Result<(), ActorWorldError> {
        if result.is_err() {
            let i = self.index(actor)?;
            self.actors[i].phase = ActorPhase::DestructionInterrupted;
        }
        result
    }
    fn destroy_human_inner<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.state_mut_inner(actor)?.vtable = ActorVtable::Human;
        // Actual dtor captures this frame once for its inline type check and
        // StopAnimation call. Later fields/base destruction are read live.
        if let Some(frame) = self.state(actor)?.frame {
            if frames
                .frame_is_model(self, frame)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "human_destructor_frame_kind",
                    detail,
                })?
            {
                frames
                    .stop_model_animation(self, frame, 0)
                    .map_err(|detail| ActorWorldError::Effect {
                        stage: "human_stop_animation",
                        detail,
                    })?;
            }
        }
        for slot in [
            HumanResourceSlot::LastAuxiliary,
            HumanResourceSlot::SecondAuxiliary,
            HumanResourceSlot::FirstAuxiliary,
            HumanResourceSlot::Inventory,
        ] {
            backend
                .free_human_collection(self, actor, slot)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_human_collection",
                    detail,
                })?;
            let i = self.index(actor)?;
            self.actors[i]
                .human
                .as_mut()
                .ok_or(ActorWorldError::NotHuman)?
                .clear_resource(slot);
        }
        let i = self.index(actor)?;
        self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)?
            .animation_machine
            .destruct();
        backend
            .free_human_collection(self, actor, HumanResourceSlot::CustomAnimations)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "free_human_collection",
                detail,
            })?;
        let i = self.index(actor)?;
        self.actors[i]
            .human
            .as_mut()
            .ok_or(ActorWorldError::NotHuman)?
            .clear_resource(HumanResourceSlot::CustomAnimations);
        self.destroy_base_inner(actor, frames)
    }
    pub fn destroy_human<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        if self.actors[i].player.is_some() || self.actors[i].entity.is_some() {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        self.begin_human_destruction(actor, ActorVtable::Human)?;
        let result = self.destroy_human_inner(actor, frames, backend);
        self.human_destruction_result(actor, result)
    }
    pub fn destroy_player<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.player(actor)?;
        self.begin_human_destruction(actor, ActorVtable::Player)?;
        let result = (|| {
            backend
                .free_human_collection(self, actor, HumanResourceSlot::Player)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_player_collection",
                    detail,
                })?;
            let i = self.index(actor)?;
            self.actors[i]
                .player
                .as_mut()
                .ok_or(ActorWorldError::NotPlayer)?
                .collection
                .clear();
            self.destroy_human_inner(actor, frames, backend)
        })();
        self.human_destruction_result(actor, result)
    }
    pub fn destroy_entity<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ProgramBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.entity(actor)?;
        self.begin_human_destruction(actor, ActorVtable::Entity)?;
        let i = self.index(actor)?;
        self.actors[i]
            .entity
            .as_mut()
            .ok_or(ActorWorldError::NotEntity)?
            .program
            .as_mut()
            .expect("owned entity program")
            .set_entity_vtable();
        let result = (|| {
            for slot in [
                EntityResourceSlot::Last,
                EntityResourceSlot::Auxiliary,
                EntityResourceSlot::ThirdUnsigned,
                EntityResourceSlot::SecondUnsigned,
                EntityResourceSlot::FirstUnsigned,
                EntityResourceSlot::SubstateLocks,
                EntityResourceSlot::CharacterLogs,
            ] {
                backend
                    .free_entity_collection(self, actor, slot)
                    .map_err(|detail| ActorWorldError::Effect {
                        stage: "free_entity_collection",
                        detail,
                    })?;
                let i = self.index(actor)?;
                self.actors[i]
                    .entity
                    .as_mut()
                    .ok_or(ActorWorldError::NotEntity)?
                    .clear_resource(slot);
            }
            let i = self.index(actor)?;
            let mut program = self.actors[i]
                .entity
                .as_mut()
                .ok_or(ActorWorldError::NotEntity)?
                .program
                .take()
                .expect("owned entity program");
            let result = program.destruct(backend);
            if let Some(entity) = self.actors[i].entity.as_mut() {
                entity.program = Some(program);
            }
            result.map_err(ActorWorldError::Program)?;
            self.destroy_human_inner(actor, frames, backend)
        })();
        self.human_destruction_result(actor, result)
    }
    pub fn delete_human<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_human(actor, frames, backend)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_human",
                    detail,
                })?;
        }
        Ok(())
    }
    pub fn delete_player<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_player(actor, frames, backend)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_player",
                    detail,
                })?;
        }
        Ok(())
    }
    pub fn delete_entity<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ProgramBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_entity(actor, frames, backend)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_entity",
                    detail,
                })?;
        }
        Ok(())
    }
    pub fn release_player<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].state.vtable != ActorVtable::Player {
            return Err(ActorWorldError::NotPlayer);
        }
        let references = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = references;
        if references == 0 {
            self.delete_player(actor, 1, frames, backend)?;
        }
        Ok(references)
    }
    pub fn release_entity<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ProgramBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        if self.actors[i].state.vtable != ActorVtable::Entity {
            return Err(ActorWorldError::NotEntity);
        }
        let references = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = references;
        if references == 0 {
            self.delete_entity(actor, 1, frames, backend)?;
        }
        Ok(references)
    }
    /// Supported factory branches allocate their actual derived extents.
    /// Other derived kinds remain explicit dependencies.
    pub fn create_actor<B: ActorAllocationBackend + ActorCollectionBackend + ?Sized>(
        &mut self,
        kind: u32,
        backend: &mut B,
    ) -> Result<Option<ActorReferenceId>, ActorCreationError> {
        // The original switch names this sparse set. Its default returns NULL,
        // including holes inside 1..=38; only named unavailable classes fail.
        if !matches!(kind, 1 | 2 | 4 | 5 | 6 | 8 | 9 | 10 | 12 | 18 | 20..=25 | 27..=36 | 38) {
            return Ok(None);
        }
        if kind == 2 {
            let allocation =
                backend
                    .allocate_player(0xb00)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_player",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_player(identity, base, seed, backend))
                .transpose();
        }
        if kind == 18 {
            let allocation =
                backend
                    .allocate_traffic_generator(0xb8)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_traffic_generator",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| {
                    self.construct_traffic_generator(identity, base, seed, backend)
                })
                .transpose();
        }
        if kind == 4 {
            let allocation = backend
                .allocate_car(0x221c)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_car",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_car(identity, base, seed, backend))
                .transpose();
        }
        if kind == 27 {
            let allocation =
                backend
                    .allocate_entity(0x128c)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_entity",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_entity(identity, base, seed, backend))
                .transpose();
        }
        if kind == 8 {
            let allocation =
                backend
                    .allocate_railway(0x370)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_railway",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_railway(identity, base, seed, backend))
                .transpose();
        }
        if kind == 5 {
            let allocation =
                backend
                    .allocate_detector(0x128)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_detector",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| {
                    self.construct_detector(identity, base, seed, backend)
                })
                .transpose();
        }
        if kind == 20 {
            let allocation =
                backend
                    .allocate_bridge(0x194)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_bridge",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_bridge(identity, base, seed, backend))
                .transpose();
        }
        if kind == 6 {
            let allocation = backend
                .allocate_door(0x1b8)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_door",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_door(identity, base, seed, backend))
                .transpose();
        }
        if kind == 12 {
            let allocation =
                backend
                    .allocate_traffic_car(0x26c)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_traffic_car",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| {
                    self.construct_traffic_car(identity, base, seed, backend)
                })
                .transpose();
        }
        if kind == 25 {
            let allocation =
                backend
                    .allocate_pumper(0x2ac)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_pumper",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_pumper(identity, base, seed, backend))
                .transpose();
        }
        if kind == 35 {
            let allocation =
                backend
                    .allocate_box_new(0x3a8)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_box_new",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_box_new(identity, base, seed, backend))
                .transpose();
        }
        if kind == 28 {
            let allocation =
                backend
                    .allocate_racecam(0x88)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_racecam",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_racecam(identity, base, seed, backend))
                .transpose();
        }
        if kind == 33 {
            let allocation =
                backend
                    .allocate_actor_shot(0x8c)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_actor_shot",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| {
                    self.construct_actor_shot(identity, base, seed, backend)
                })
                .transpose();
        }
        if kind == 34 {
            let allocation = backend
                .allocate_clock(0x88)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_clock",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_clock(identity, base, seed, backend))
                .transpose();
        }
        if kind == 36 {
            let allocation =
                backend
                    .allocate_car_ex(0x227c)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_car_ex",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| self.construct_car_ex(identity, base, seed, backend))
                .transpose();
        }
        if kind == 38 {
            let allocation =
                backend
                    .allocate_rail_generator(0x84)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_rail_generator",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base, seed)| {
                    self.construct_rail_generator(identity, base, seed, backend)
                })
                .transpose();
        }
        if kind == ACTOR_DYN_OBJECT {
            let allocation = backend
                .allocate_dyn_object(DYN_OBJECT_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_dyn_object",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_dyn_object(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_BOTTLE {
            let allocation = backend
                .allocate_bottle(BOTTLE_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_bottle",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_bottle(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_DOG {
            let allocation =
                backend
                    .allocate_dog(DOG_NATIVE_SIZE)
                    .map_err(|detail| ActorCreationError {
                        actor: None,
                        source: ActorWorldError::Effect {
                            stage: "allocate_dog",
                            detail,
                        },
                    })?;
            return allocation
                .map(|(identity, base)| self.construct_dog(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_AIRPLANE {
            let allocation = backend
                .allocate_airplane(AIRPLANE_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_airplane",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_airplane(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_SEAGULL {
            let allocation = backend
                .allocate_seagull(SEAGULL_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_seagull",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_seagull(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_TURNOUT {
            let allocation = backend
                .allocate_turnout(TURNOUT_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_turnout",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_turnout(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_SCATTER {
            let allocation = backend
                .allocate_scatter(SCATTER_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_scatter",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_scatter(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_WAGON {
            let allocation = backend
                .allocate_wagon(WAGON_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_wagon",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_wagon(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_IRENKA {
            let allocation = backend
                .allocate_irenka(IRENKA_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_irenka",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_irenka(identity, base, backend))
                .transpose();
        }
        if kind == ACTOR_PUBLIC_PHYSICS {
            let allocation = backend
                .allocate_public_physics(PUBLIC_PHYSICS_NATIVE_SIZE)
                .map_err(|detail| ActorCreationError {
                    actor: None,
                    source: ActorWorldError::Effect {
                        stage: "allocate_public_physics",
                        detail,
                    },
                })?;
            return allocation
                .map(|(identity, base)| self.construct_public_physics(identity, base, backend))
                .transpose();
        }
        if kind != 1 {
            return Err(ActorCreationError {
                actor: None,
                source: ActorWorldError::UnsupportedKind(kind),
            });
        }
        let allocation = backend
            .allocate_actor(0x70)
            .map_err(|detail| ActorCreationError {
                actor: None,
                source: ActorWorldError::Effect {
                    stage: "allocate_actor",
                    detail,
                },
            })?;
        let Some((identity, seed)) = allocation else {
            return Ok(None);
        };
        let actor = self.construct_base(identity, seed, backend)?;
        Ok(Some(actor))
    }
    pub fn init<B: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frame: Option<FrameReferenceId>,
        backend: &mut B,
    ) -> Result<bool, ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        if self.actors[i].car.is_some() {
            self.actors[i].phase = ActorPhase::Initializing;
            let result = backend
                .init_car_owner(self, actor, frame)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "car_init",
                    detail,
                });
            self.actors[i].phase = if result.is_err() {
                ActorPhase::InitializationInterrupted
            } else {
                ActorPhase::Ready
            };
            return result;
        }
        if self.actors[i].human.is_some() {
            return self.init_human_owner(actor, frame, backend);
        }
        if self.actors[i].rail_generator.is_some() {
            // Native Init stores the frame and returns true
            // (C_rail_generator.cpp:26-30, no null check, no base call).
            // The frame has no host slot and no reader (Update is folded
            // empty), so the store is unobservable: initialization only.
            return Ok(true);
        }
        let Some(frame) = frame else {
            return Ok(false);
        };
        if (self.actors[i].railway.is_some()
            || self.actors[i].dyn_object.is_some()
            || self.actors[i].scatter.is_some())
            && !backend
                .frame_is_model(self, frame)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "model_frame_kind",
                    detail,
                })?
        {
            return Ok(false);
        }
        self.actors[i].phase = if self.actors[i].traffic.is_some() {
            // Latch before base Init callbacks, including caught unwind. The
            // derived Init4393a0 has no effects beyond this actual base call.
            ActorPhase::InitializationInterrupted
        } else {
            ActorPhase::Initializing
        };
        let mut result = self.init_inner(actor, frame, backend);
        let i = self.index(actor)?;
        if matches!(result, Ok(true)) {
            if let Some(detector) = &mut self.actors[i].detector {
                detector.bytes_d8_ef[..4].fill(0);
                if let Err(error) = detector
                    .program
                    .as_mut()
                    .expect("ready detector program")
                    .set_owner(Some(actor))
                {
                    result = Err(ActorWorldError::Program(error));
                }
            }
        }
        self.actors[i].phase = if result.is_err() {
            ActorPhase::InitializationInterrupted
        } else {
            ActorPhase::Ready
        };
        result
    }
    fn init_inner<B: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameReferenceId,
        backend: &mut B,
    ) -> Result<bool, ActorWorldError> {
        let data = backend
            .actor_data(self, frame)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "frame_actor_data",
                detail,
            })?;
        if matches!(data, FrameActorData::Present(Some(owner)) if owner != actor) {
            return Ok(false);
        }
        self.state_mut_inner(actor)?.frame = Some(frame);
        backend
            .clear_actor_data(self, frame)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "clear_frame_actor_data",
                detail,
            })?;
        self.attachment_counter = self.attachment_counter.wrapping_add(1);
        let counter = self.attachment_counter;
        let state = self.state_mut_inner(actor)?;
        state.actor_id = counter;
        state.release_frame = 0;
        // The first null check guards the entire pair. The second native call
        // rereads actor+0x68 without a second null guard after callback return.
        if let Some(frame) = self.state(actor)?.frame {
            self.init_target_child(frame, b"targetE", backend)?;
            let frame = self
                .state(actor)?
                .frame
                .ok_or(ActorWorldError::MissingAttachedFrame)?;
            self.init_target_child(frame, b"targetN", backend)?;
        }
        self.state_mut_inner(actor)?.state_1c = 0;
        Ok(true)
    }
    fn init_target_child<B: ActorFrameBackend + ?Sized>(
        &mut self,
        frame: FrameReferenceId,
        name: &[u8],
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let child = backend
            .find_child(self, frame, name, 0x40)
            .map_err(|detail| ActorWorldError::Effect {
                stage: "find_target_child",
                detail,
            })?;
        if let Some(child) = child {
            backend
                .set_child_enabled(self, child, 0)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "disable_target_child",
                    detail,
                })?;
        }
        Ok(())
    }
    fn remove_from_manager(&mut self, actor: ActorReferenceId) -> Result<bool, ActorWorldError> {
        self.manager.remove_association(actor, false)?;
        if let Some(i) = self.manager.first.iter().position(|a| *a == actor) {
            self.state_mut_inner(actor)?.flags &= !0x10;
            self.manager.first.remove(i);
            return Ok(true);
        }
        if let Some(i) = self.manager.second.iter().position(|a| *a == actor) {
            self.manager.second.remove(i);
            return Ok(true);
        }
        Ok(false)
    }
    /// Actual base destruction: decrement, manager flag-zero removal, conditional
    /// frame virtual0, static erasure. Context/player membership is independent.
    /// A failed frame release retains an explicitly unusable owned actor and
    /// cannot be retried by repeating destruction and decrementing again.
    pub fn destroy_base<B: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        if !matches!(
            self.actors[i].state.vtable,
            ActorVtable::Base | ActorVtable::DonOcas
        ) || self.actors[i].detector.is_some()
            || self.actors[i].railway.is_some()
            || self.actors[i].bridge.is_some()
            || self.actors[i].door.is_some()
            || self.actors[i].traffic_car.is_some()
            || self.actors[i].pumper.is_some()
            || self.actors[i].box_new.is_some()
            || self.actors[i].dyn_object.is_some()
            || self.actors[i].bottle.is_some()
            || self.actors[i].dog.is_some()
            || self.actors[i].airplane.is_some()
            || self.actors[i].seagull.is_some()
            || self.actors[i].turnout.is_some()
            || self.actors[i].scatter.is_some()
            || self.actors[i].wagon.is_some()
            || self.actors[i].irenka.is_some()
            || self.actors[i].public_physics.is_some()
            || self.actors[i].human.is_some()
            || self.actors[i].player.is_some()
            || self.actors[i].entity.is_some()
            || self.actors[i].car.is_some()
            || self.actors[i].car_ex.is_some()
            || self.actors[i].clock.is_some()
            || self.actors[i].actor_shot.is_some()
            || self.actors[i].rail_generator.is_some()
            || self.actors[i].racecam.is_some()
            || self.actors[i].traffic.is_some()
        {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        self.destroy_base_inner(actor, backend)
    }
    fn destroy_base_inner<B: ActorFrameBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.actors[i].phase = if self.actors[i].traffic.is_some() {
            ActorPhase::DestructionInterrupted
        } else {
            ActorPhase::Destroying
        };
        self.actors[i].state.vtable = ActorVtable::Base;
        self.actor_count = self.actor_count.wrapping_sub(1);
        if let Err(err) = self.remove_from_manager(actor) {
            if let Ok(idx) = self.index(actor) {
                self.actors[idx].phase = ActorPhase::DestructionInterrupted;
            }
            return Err(err);
        }
        let state = self.state(actor)?;
        if state.release_frame != 0 {
            if let Some(frame) = state.frame {
                if let Err(detail) = backend.release_frame(self, frame) {
                    let i = self.index(actor)?;
                    self.actors[i].phase = ActorPhase::DestructionInterrupted;
                    return Err(ActorWorldError::Effect {
                        stage: "release_actor_frame",
                        detail,
                    });
                }
            }
        }
        self.del_actor_from_global(Some(actor));
        let i = self.index(actor)?;
        self.actors[i].phase = ActorPhase::Dead;
        Ok(())
    }
    /// Scalar deleting wrapper: base destruction precedes optional memory free;
    /// only argument bit0 controls the free. Death does not depend on free success.
    pub fn delete_base<B: ActorFrameBackend + ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_base(actor, backend)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_actor",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Base virtual Release decrements the native 16-bit field with wrapping;
    /// reaching zero calls the deleting wrapper with argument1. No unknown
    /// derived virtual deleting destructor is supplied by this base-only owner.
    /// `C_game::Done`'s `don_ocas->Release()` (mafia-re c894500
    /// game/mission/game.cpp:1279-1283) will need [`ActorVtable::DonOcas`]
    /// admitted here (its destructor is empty, GAME 0x44c680); until then
    /// terminal disposal deletes the `C_don_ocas` as host cleanup.
    pub fn release<B: ActorFrameBackend + ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].state.vtable != ActorVtable::Base || self.actors[i].detector.is_some() {
            return Err(ActorWorldError::UnsupportedVtable);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_base(actor, 1, backend)?;
        }
        Ok(count)
    }
    /// C_railway destructor486760: stop model animation0, clear/free vector
    /// backing in observed reverse order, then actual inherited destruction.
    pub fn destroy_railway<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].railway.is_none() {
            return Err(ActorWorldError::NotRailway);
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Railway;
        let result = self.destroy_railway_inner(actor, frames, backend);
        if result.is_err() {
            let i = self.index(actor)?;
            self.actors[i].phase = ActorPhase::DestructionInterrupted;
        }
        result
    }
    fn destroy_railway_inner<
        F: ActorFrameBackend + ?Sized,
        B: ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        if let Some(frame) = self.state(actor)?.frame {
            if frames
                .frame_is_model(self, frame)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "railway_destructor_frame_kind",
                    detail,
                })?
            {
                frames
                    .stop_model_animation(self, frame, 0)
                    .map_err(|detail| ActorWorldError::Effect {
                        stage: "railway_stop_animation",
                        detail,
                    })?;
            }
        }
        let i = self.index(actor)?;
        let railway = self.actors[i]
            .railway
            .as_mut()
            .ok_or(ActorWorldError::NotRailway)?;
        railway.put_word(0x158, 0);
        railway.put_word(0x15c, 0);
        for slot in [
            RailwayVectorSlot::At278,
            RailwayVectorSlot::At260,
            RailwayVectorSlot::At250,
            RailwayVectorSlot::At100,
            RailwayVectorSlot::AtEc,
            RailwayVectorSlot::AtA8,
            RailwayVectorSlot::At7c,
        ] {
            let allocation = self.railway(actor)?.vector(slot).begin;
            // The At7c element helper4d2040 is an actual RET8 with no effects.
            backend
                .free_railway_allocation(self, actor, slot, allocation)
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_railway_backing",
                    detail,
                })?;
            let i = self.index(actor)?;
            self.actors[i]
                .railway
                .as_mut()
                .ok_or(ActorWorldError::NotRailway)?
                .clear_vector(slot);
        }
        self.destroy_base_inner(actor, frames)
    }
    pub fn delete_railway<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<(), ActorWorldError> {
        self.destroy_railway(actor, frames, backend)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_railway",
                    detail,
                })?;
        }
        Ok(())
    }
    pub fn release_railway<F: ActorFrameBackend + ?Sized, B: ActorDeallocationBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut B,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        if self.actors[i].railway.is_none() || self.actors[i].state.vtable != ActorVtable::Railway {
            return Err(ActorWorldError::NotRailway);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_railway(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
    /// Detector virtual LoadData: the detector's version and raw d8 field precede
    /// embedded source disposal/reads. Source callbacks borrow only the program;
    /// they cannot mutate this exclusively borrowed world during replacement.
    pub fn load_detector_data<R: ProgramReader + ?Sized, P: ProgramBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        reader: &mut R,
        replacements: &[ProgramReplacement],
        mission_path: Option<&[u8]>,
        frames: &dyn FrameLookupBackend,
        backend: &mut P,
    ) -> Result<(), ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        if self.actors[i].detector.is_none() {
            return Err(ActorWorldError::NotDetector);
        }
        self.actors[i].phase = ActorPhase::Loading;
        let read = reader.read_exact(&mut [0]).and_then(|()| {
            let detector = self.actors[i]
                .detector
                .as_mut()
                .ok_or_else(|| "missing detector state".to_string())?;
            reader.read_exact(&mut detector.bytes_d8_ef[..4])
        });
        if let Err(detail) = read {
            self.actors[i].phase = ActorPhase::LoadingInterrupted;
            return Err(ActorWorldError::Effect {
                stage: "detector_read",
                detail,
            });
        }
        let Some(mut program) = self.actors[i]
            .detector
            .as_mut()
            .and_then(|detector| detector.program.take())
        else {
            self.actors[i].phase = ActorPhase::LoadingInterrupted;
            return Err(ActorWorldError::NotDetector);
        };
        let mut context = ActorProgramContext {
            world: self,
            frames,
            mission_path,
        };
        let result = program.load_source_code(reader, replacements, &mut context, backend);
        if let Some(detector) = self.actors[i].detector.as_mut() {
            detector.program = Some(program);
        }
        self.actors[i].phase = if result.is_ok() {
            ActorPhase::Ready
        } else {
            ActorPhase::LoadingInterrupted
        };
        result.map_err(ActorWorldError::Program)
    }
    /// Source-only detector destruction: embedded program before the genuine
    /// base destructor. A source free failure prevents all base destruction.
    pub fn destroy_detector<F: ActorFrameBackend + ?Sized, P: ProgramBackend + ?Sized>(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut P,
    ) -> Result<(), ActorWorldError> {
        let i = self.index(actor)?;
        self.guard_program_dispatch(actor)?;
        if !matches!(
            self.actors[i].phase,
            ActorPhase::Ready
                | ActorPhase::LoadingInterrupted
                | ActorPhase::InitializationInterrupted
        ) {
            return Err(ActorWorldError::Busy(actor));
        }
        if self.detector(actor)?.collision_count() != 0 {
            return Err(ActorWorldError::Busy(actor));
        }
        self.actors[i].phase = ActorPhase::Destroying;
        self.actors[i].state.vtable = ActorVtable::Detector;
        let Some(program) = self.actors[i]
            .detector
            .as_mut()
            .and_then(|detector| detector.program.as_mut())
        else {
            self.actors[i].phase = ActorPhase::DestructionInterrupted;
            return Err(ActorWorldError::NotDetector);
        };
        let result = program.destruct(backend);
        if let Err(error) = result {
            self.actors[i].phase = ActorPhase::DestructionInterrupted;
            return Err(ActorWorldError::Program(error));
        }
        self.destroy_base_inner(actor, frames)
    }
    pub fn delete_detector<
        F: ActorFrameBackend + ?Sized,
        P: ProgramBackend + ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        argument: u32,
        frames: &mut F,
        backend: &mut P,
    ) -> Result<(), ActorWorldError> {
        self.destroy_detector(actor, frames, backend)?;
        if argument & 1 != 0 {
            backend
                .free_actor(self, actor.identity())
                .map_err(|detail| ActorWorldError::Effect {
                    stage: "free_detector",
                    detail,
                })?;
        }
        Ok(())
    }
    /// Shared 16-bit Release dispatched to the detector deleting wrapper.
    pub fn release_detector<
        F: ActorFrameBackend + ?Sized,
        P: ProgramBackend + ActorDeallocationBackend + ?Sized,
    >(
        &mut self,
        actor: ActorReferenceId,
        frames: &mut F,
        backend: &mut P,
    ) -> Result<u16, ActorWorldError> {
        let i = self.ready(actor)?;
        self.guard_program_dispatch(actor)?;
        if self.actors[i].detector.is_none() || self.actors[i].state.vtable != ActorVtable::Detector
        {
            return Err(ActorWorldError::NotDetector);
        }
        let count = self.actors[i].state.references.wrapping_sub(1);
        if count == 0 && self.detector(actor)?.collision_count() != 0 {
            return Err(ActorWorldError::Busy(actor));
        }
        self.actors[i].state.references = count;
        if count == 0 {
            self.delete_detector(actor, 1, frames, backend)?;
        }
        Ok(count)
    }
}
/// Explicit diagnostic effect with access to the same live owner/collections.
/// Subsequent lookup reads observe callback mutations, including a changed owner.
pub trait ActorWorldDiagnosticBackend {
    fn message_beep(
        &mut self,
        world: &mut ActorWorld,
        owner: &mut Option<ActorReferenceId>,
        argument: i32,
    ) -> Result<(), LookupError>;
}
pub struct ActorWorldLookup<'a> {
    pub world: &'a mut ActorWorld,
    pub owner: Option<ActorReferenceId>,
    pub frames: &'a dyn FrameLookupBackend,
    pub scene: Option<SceneRoots>,
    pub diagnostic: &'a mut dyn ActorWorldDiagnosticBackend,
    pub diagnostic_default_c_locale: bool,
}
impl LookupWorldBackend for ActorWorldLookup<'_> {
    fn diagnostic_default_c_locale(&self) -> bool {
        self.diagnostic_default_c_locale
    }
    fn owner(&self) -> Result<Option<ActorReferenceId>, LookupError> {
        Ok(self.owner)
    }
    fn actor_frame(
        &self,
        actor: ActorReferenceId,
    ) -> Result<Option<FrameReferenceId>, LookupError> {
        self.world.lookup_actor_frame(actor)
    }
    fn primary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(self.world.source(ActorSource::Primary))
    }
    fn players(&self) -> Result<[Option<ActorReferenceId>; 2], LookupError> {
        Ok(self.world.players)
    }
    fn secondary(&self) -> Result<&[Option<ActorReferenceId>], LookupError> {
        Ok(self.world.source(ActorSource::Static))
    }
    fn frames(&self) -> Result<&dyn FrameLookupBackend, LookupError> {
        Ok(self.frames)
    }
    fn scene(&self) -> Result<SceneRoots, LookupError> {
        self.scene.ok_or(LookupError::MissingScene)
    }
    fn message_beep(&mut self, argument: i32) -> Result<(), LookupError> {
        self.diagnostic
            .message_beep(self.world, &mut self.owner, argument)
    }
}

#[cfg(test)]
#[path = "actor_world/inline_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "actor_world/railway_tests.rs"]
mod railway_tests;

#[cfg(test)]
#[path = "actor_world/bridge_tests.rs"]
mod bridge_tests;

#[cfg(test)]
#[path = "actor_world/door_tests.rs"]
mod door_tests;

#[cfg(test)]
#[path = "actor_world/traffic_car_tests.rs"]
mod traffic_car_tests;

#[cfg(test)]
#[path = "actor_world/pumper_tests.rs"]
mod pumper_tests;

#[cfg(test)]
#[path = "actor_world/box_new_tests.rs"]
mod box_new_tests;

#[cfg(test)]
#[path = "actor_world/clock_tests.rs"]
mod clock_tests;

#[cfg(test)]
#[path = "actor_world/actor_shot_tests.rs"]
mod actor_shot_tests;

#[cfg(test)]
#[path = "actor_world/rail_generator_tests.rs"]
mod rail_generator_tests;

#[cfg(test)]
#[path = "actor_world/car_ex_tests.rs"]
mod car_ex_tests;

#[cfg(test)]
#[path = "actor_world/racecam_tests.rs"]
mod racecam_tests;

#[cfg(test)]
#[path = "actor_world/human_owner_tests.rs"]
mod human_owner_tests;
