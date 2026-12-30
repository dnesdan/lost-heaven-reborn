//! `C_game::Init`'s actors' `GameInit` loop over the session's live owners.
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! `C_game::Init` (GAME 0x5a0810) from the loop setup (0x5a1b16) to the
//! list rebuild (0x5a1c2d); mafia-re c894500 game/mission/game.cpp:564-588.
//! `Init` scores 76.81% there, so the span was read on the binary
//! (llvm-objdump, confirmed by REA
//! ev_3a6fb96e40166ef2ba3140edecbbe9ce3ffdcd221e7d448a532b9ff13116bba7): the step `.6f / size` (`fild` of the size as a 64-bit
//! integer, `fdivr` by the binary32 0.6 at 0x623774), `every` (`size / 20`
//! unsigned above 20, else the size), the `intern_load` (+0x363c) clears of
//! `holes` (0x64 dwords at +0x5b8) and `scratches` (0x190 dwords at
//! +0x2fd8), then per actor, rereading the list bounds and the actor each
//! time: `act_mission->FrmActBuff_IsActiveActor` (0x546770), else the
//! virtual `GameInit` (vtable +0x64), or `SetActState(0)` (0x406da0) when
//! kept; `CalmVehicle(20)` (0x4ce960, `this` + 0x70) for `type == 4`; and
//! `++count >= every` (signed) resetting the count and calling
//! `_show_progress_(i * step + .1f)` (`fild i; fmul step; fadd` the binary32
//! 0.1 at 0x6234bc).
//!
//! The loop starts with a host check that has no effect (native `Init` has
//! none): every actor is mapped to an owned class `GameInit` before the
//! first store, and a non-car actor carrying `ACTOR_CAR` refuses before any
//! side effect.
//! The actors share one CRT random stream and read each other's state, so a
//! partial or reordered run would not be the native one; an unowned
//! dependency refuses the whole step, which stays re-runnable.
use super::MissionLoadSession;
use crate::actor_world::{
    ActorSource, ActorVtable, BoxNewGameInitReport, BridgeGameInitReport, DoorGameInitCall,
    DoorGameInitOwners, PumperGameInitReport, TrafficGameInitOwners, TrafficGameInitReport,
    ACTSTATE_ACTIVE,
};
use crate::native_precision::{self, Pc24PrecisionState};
use crate::script_scheduler::ActorReferenceId;

/// Structured error type for session actor `GameInit` preflight, dispatch, and actor-init helpers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorInitError {
    InvalidActorReference { actor: u64, context: &'static str },
    MissingModel { name: String, detail: String },
    AnimationBind { slot: u32, detail: String },
    SoundInit { index: u32, detail: String },
    GroundProbe { detail: String },
    SessionGuard { detail: String },
}

impl std::fmt::Display for ActorInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidActorReference { actor, context } => {
                if context.is_empty() {
                    write!(f, "invalid actor reference {actor}")
                } else {
                    write!(f, "{context}: invalid actor reference {actor}")
                }
            }
            Self::MissingModel { name, detail } => {
                if detail.is_empty() {
                    write!(f, "missing model {name}")
                } else {
                    f.write_str(detail)
                }
            }
            Self::AnimationBind { slot, detail } => {
                if detail.is_empty() {
                    write!(f, "animation bind failed for slot {slot}")
                } else {
                    f.write_str(detail)
                }
            }
            Self::SoundInit { index, detail } => {
                if detail.is_empty() {
                    write!(f, "sound initialization failed for index {index}")
                } else {
                    f.write_str(detail)
                }
            }
            Self::GroundProbe { detail } | Self::SessionGuard { detail } => f.write_str(detail),
        }
    }
}

impl std::error::Error for ActorInitError {}

impl From<ActorInitError> for String {
    fn from(error: ActorInitError) -> Self {
        error.to_string()
    }
}

/// `C_mission::active_actors` (+0xbc, mafia-re c894500
/// game/mission/Mission.h:166; the actors kept active between missions). Only
/// `FrmActBuff_StoreActiveActor` (GAME 0x5464d0, from `C_game::Done`)
/// fills it, so a fresh start finds it empty. Session-scoped like the
/// mission; no ported caller stores into it yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionKeptActiveActors {
    actors: Vec<ActorReferenceId>,
}

impl MissionKeptActiveActors {
    pub fn actors(&self) -> &[ActorReferenceId] {
        &self.actors
    }

    /// GAME 0x546770 `C_mission::FrmActBuff_IsActiveActor` (mafia-re
    /// c894500 game/mission/Mission.cpp:2022-2040) over this list. With the
    /// list empty the scan finds nothing and the answer is false, with no
    /// effect. A non-empty list refuses: a kept actor leaves the list and is
    /// reborn (a car `Reset(0, true)` and `SetFuel(GetTankSize())` first);
    /// the take-back order is
    /// [`crate::mission_scene_loading::frm_act_buff_is_active_actor`], but
    /// `Rebirth`, `Reset` and `SetFuel` have no owner here.
    /// Typed variant of [`Self::is_active_actor`].
    pub fn is_active_actor_typed(&self, _actor: ActorReferenceId) -> Result<bool, ActorInitError> {
        if self.actors.is_empty() {
            return Ok(false);
        }
        Err(ActorInitError::SessionGuard {
            detail: self.unported(),
        })
    }

    pub fn is_active_actor(&self, actor: ActorReferenceId) -> Result<bool, String> {
        self.is_active_actor_typed(actor).map_err(String::from)
    }

    fn unported(&self) -> String {
        format!(
            "C_mission kept-active list (+0xbc) holds {} actors; FrmActBuff_IsActiveActor's take-back (Rebirth, car Reset/SetFuel) is not ported",
            self.actors.len()
        )
    }

    #[cfg(test)]
    pub(crate) fn push_for_test(&mut self, actor: ActorReferenceId) {
        self.actors.push(actor);
    }
}

/// One distinct pedestrian model in the census (host diagnostics): where
/// the model cache's `Open` would take it from (a cached item or a
/// directory path) and what CreateModel would read from it, or the native
/// word `Open` would fail with, or (`Err`) why the prediction stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficModelCensusEntry {
    pub name: Vec<u8>,
    pub outcome: Result<TrafficModelOpen, String>,
}

/// A predicted `model_cache.Open` of one pedestrian model.
#[derive(Clone, Debug, PartialEq)]
pub enum TrafficModelOpen {
    /// It loads: from a cached item or a directory path, with what
    /// CreateModel would read from it.
    Loaded {
        source: String,
        shape: crate::actor_world::TrafficModelShape,
    },
    /// It fails with a native result word: CreateModel releases the frame
    /// and returns false before its back1 read, so `model_type` stays
    /// unwritten.
    OpenFails { result: i32, detail: String },
}

impl TrafficModelOpen {
    /// What CreateModel leaves in `model_type` (`Err`: a host stop in
    /// CreateModel, see [`crate::actor_world::created_model_type`]).
    fn created_model_type(&self) -> Result<crate::actor_world::CreatedModelType, ActorInitError> {
        match self {
            Self::Loaded { source, shape } => crate::actor_world::created_model_type(shape)
                .map(|created| match created {
                    crate::actor_world::CreatedModelType::Unwritten(why) => {
                        crate::actor_world::CreatedModelType::Unwritten(format!("{source}: {why}"))
                    }
                    stored => stored,
                })
                .map_err(|reason| ActorInitError::MissingModel {
                    name: source.clone(),
                    detail: format!("{source}: {reason}"),
                }),
            Self::OpenFails { detail, .. } => Ok(crate::actor_world::CreatedModelType::Unwritten(
                detail.clone(),
            )),
        }
    }
}

/// The traffic generators' model prediction shared across one preflight: a
/// copy of the frame-actor buffer the generators' CreateModel calls take
/// from in list order, and each name's cache-`Open` outcome once predicted.
struct TrafficModelPrediction {
    buffer: Vec<crate::mission_scene_loading::FrameActorBufferEntry>,
    models: Vec<(
        Vec<u8>,
        Result<crate::actor_world::CreatedModelType, ActorInitError>,
    )>,
}

/// The elements of one generator whose `model_type` the prediction finds
/// unwritten: the model name, the element count and why.
type TrafficModelTypePolicy = Vec<(Vec<u8>, i32, String)>;

impl TrafficModelPrediction {
    fn new(buffer: &[crate::mission_scene_loading::FrameActorBufferEntry]) -> Self {
        Self {
            buffer: buffer.to_vec(),
            models: Vec::new(),
        }
    }
}

/// Which class `GameInit` an actor's virtual call reaches, by its vtable,
/// with mafia-re's class names (the original names for these classes).
fn game_init_class(vtable: ActorVtable) -> (String, Option<ClassGameInit>) {
    match vtable {
        // Factory kind 1 (ACTOR_ACTOR, 0x70 bytes) uses the base vtable.
        ActorVtable::Base => ("C_actor".into(), Some(ClassGameInit::Actor)),
        ActorVtable::Detector => ("C_detector".into(), Some(ClassGameInit::Detector)),
        ActorVtable::Railway => ("C_railway".into(), Some(ClassGameInit::Railway)),
        ActorVtable::Bridge => ("C_bridge".into(), Some(ClassGameInit::Bridge)),
        ActorVtable::Door => ("C_door".into(), Some(ClassGameInit::Door)),
        ActorVtable::TrafficCar => ("C_traffic_car".into(), Some(ClassGameInit::TrafficCar)),
        ActorVtable::Pumper => ("C_pumper".into(), Some(ClassGameInit::Pumper)),
        ActorVtable::BoxNew => ("C_box_new".into(), Some(ClassGameInit::BoxNew)),
        ActorVtable::DynObject => ("C_dyn_object".into(), Some(ClassGameInit::DynObject)),
        ActorVtable::Bottle => ("C_bottle".into(), Some(ClassGameInit::Bottle)),
        ActorVtable::Dog => ("C_dog".into(), Some(ClassGameInit::Dog)),
        ActorVtable::Airplane => ("C_airplane".into(), Some(ClassGameInit::Airplane)),
        ActorVtable::Seagull => ("C_seagull".into(), Some(ClassGameInit::Seagull)),
        ActorVtable::Turnout => ("C_turnout".into(), Some(ClassGameInit::Turnout)),
        ActorVtable::Scatter => ("C_scatter".into(), Some(ClassGameInit::Scatter)),
        ActorVtable::Wagon => ("C_wagon".into(), Some(ClassGameInit::Wagon)),
        ActorVtable::Irenka => ("C_irenka".into(), Some(ClassGameInit::Irenka)),
        ActorVtable::PublicPhysics => (
            "C_public_physics".into(),
            Some(ClassGameInit::PublicPhysics),
        ),
        ActorVtable::DropInWeapon => ("C_drop_in_weapon".into(), None),
        ActorVtable::Human => ("C_human".into(), Some(ClassGameInit::Human)),
        ActorVtable::Player => ("C_player".into(), Some(ClassGameInit::Player)),
        ActorVtable::Entity => ("C_entity".into(), Some(ClassGameInit::Entity)),
        ActorVtable::Car => ("C_car".into(), Some(ClassGameInit::Car)),
        ActorVtable::CarEx => ("C_car_ex".into(), Some(ClassGameInit::Car)),
        ActorVtable::Clock => ("C_clock".into(), Some(ClassGameInit::Clock)),
        ActorVtable::ActorShot => ("C_actor_shot".into(), Some(ClassGameInit::ActorShot)),
        ActorVtable::RailGenerator => (
            "C_rail_generator".into(),
            Some(ClassGameInit::RailGenerator),
        ),
        ActorVtable::Racecam => ("C_racecam".into(), Some(ClassGameInit::Racecam)),
        ActorVtable::TrafficGenerator => (
            "C_traffic_generator".into(),
            Some(ClassGameInit::TrafficGenerator),
        ),
        ActorVtable::DonOcas => ("C_don_ocas".into(), Some(ClassGameInit::DonOcas)),
        ActorVtable::Opaque(tag) => (format!("vtable {tag:#x}"), None),
    }
}

/// The first dependency with no session owner of an unowned class
/// `GameInit` this session has surveyed. All previously surveyed dependencies
/// for `C_pumper` are now owned.
fn unowned_game_init_dependency(
    _vtable: ActorVtable,
    _first_actor: ActorReferenceId,
    _world: &crate::actor_world::ActorWorld,
    _arena: &crate::model_loading::ModelArena,
    _scene: crate::scene_ownership::SceneKey,
) -> Option<&'static str> {
    None
}

/// The class `GameInit` bodies this session owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClassGameInit {
    /// GAME 0x405fa0 `C_actor::GameInit`.
    Actor,
    /// GAME 0x432a00 `C_detector::GameInit`.
    Detector,
    /// GAME 0x567650 `C_box_new::GameInit`.
    BoxNew,
    /// GAME 0x4195f0 `C_dyn_object::GameInit`.
    DynObject,
    /// GAME 0x413120 `C_bottle::GameInit`.
    Bottle,
    /// GAME 0x434690 `C_dog::GameInit`.
    Dog,
    /// GAME 0x409b00 `C_airplane::GameInit`.
    Airplane,
    /// GAME 0x59e890 `C_seagull::GameInit`.
    Seagull,
    /// GAME 0x4bc8c0 `C_turnout::GameInit`.
    Turnout,
    /// GAME 0x58e590 `C_scatter::GameInit`.
    Scatter,
    /// GAME 0x4f4d70 `C_wagon::GameInit`.
    Wagon,
    /// GAME 0x4458c0 `C_irenka::GameInit`.
    Irenka,
    /// GAME 0x47c3f0 `C_public_physics::GameInit` (`C_PhThing::GameInit` + `not_saved`, skipping `spawned_things` FIFO during initial load).
    PublicPhysics,
    /// GAME 0x439eb0 `C_door::GameInit`.
    Door,
    /// GAME 0x44e500 `C_traffic_generator::GameInit`.
    TrafficGenerator,
    /// GAME 0x47caa0 `C_pumper::GameInit`.
    Pumper,
    /// GAME 0x569510 `C_bridge::GameInit`.
    Bridge,
    /// GAME 0x574bd0 `C_human::GameInit`.
    Human,
    /// GAME 0x594060 `C_player::GameInit`.
    Player,
    /// GAME 0x5074d0 `C_entity::GameInit`.
    Entity,
    /// GAME 0x41ed00 `C_car::GameInit` (+ `C_Vehicle::GameInit` / `CalmVehicle`).
    Car,
    /// GAME 0x4b54a0 `C_traffic_car::GameInit`.
    TrafficCar,
    /// GAME 0x48a390 `C_railway::GameInit`.
    Railway,
    /// GAME 0x56ae90 `C_clock::GameInit`.
    Clock,
    /// `C_actor_shot::GameInit` (base `C_actor::GameInit`).
    ActorShot,
    /// `C_rail_generator::GameInit` (base `C_actor::GameInit`).
    RailGenerator,
    /// `C_racecam::GameInit` (base `C_actor::GameInit`).
    Racecam,
    /// `C_don_ocas::GameInit` (base `C_actor::GameInit`).
    DonOcas,
}

/// One class in the preflight census: its count and first index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorClassCensus {
    pub class: String,
    pub count: usize,
    pub first: usize,
    pub owned: bool,
    /// For an unowned class whose `GameInit` is surveyed, the first
    /// dependency it would reach with no session owner.
    pub blocked_on: Option<&'static str>,
}

/// One buffered actor sound entry in `C_mission::actor_sounds` (+0xcc,
/// mafia-re c894500 `game/mission/Mission.h:108-115, 167`): stored by
/// `C_mission::FrmActBuff_StoreActorSound` (GAME `0x546830`) and retrieved by
/// `C_mission::FrmActBuff_GetActorSound` (GAME `0x546aa0`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionActorSoundEntry {
    pub actor: ActorReferenceId,
    pub number: i32,
    pub sound: crate::frame_sound::SoundKey,
}

/// The mission's attendants and the models, animations, tracks, and sounds
/// their `C_pumper::GameInit` would open (see
/// [`MissionLoadSession::pumper_census`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PumperCensus {
    pub entries: Vec<crate::actor_world::PumperCensusEntry>,
    /// Each distinct model name with its `model_cache.Open` prediction.
    pub models: Vec<(&'static [u8], Result<String, String>)>,
    /// `ANIM_PUMPAR_HADICE`, `ANIM_BREATH01A`, and `ANIM_PUMPAR` resolved
    /// through the session's `_anim_index_` and opened into a scratch
    /// animation set (no cache or arena effect).
    pub anims: Vec<Result<crate::actor_world::PumperAnimPrediction, String>>,
    /// Each distinct attendant `sound_id` looked up read-only in the session's
    /// `sound_table` (`tables\sounds.dat`) with file-presence checks over the
    /// session's cached sound items and configured `sound_cache` directories
    /// (no RNG draw, no sound frame, no cache mutation).
    pub sounds: Vec<crate::actor_world::PumperSoundPrediction>,
    /// Each track with its `LoadTrack` prediction, in call order.
    pub tracks: Vec<(
        &'static [u8],
        Result<crate::animation_blending::TrackLoadPrediction, String>,
    )>,
}

/// What `ActorsGameInit` did, for diagnostics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActorsGameInitReport {
    /// The census of the mission's actors, by first index.
    pub census: Vec<ActorClassCensus>,
    /// `actors.size()` at the loop setup.
    pub actors: usize,
    /// `step` and `every` as computed.
    pub step: f32,
    pub every: usize,
    /// Whether the `intern_load` clears ran.
    pub track_slots_cleared: bool,
    /// The actors in `GameInit` call order with their class.
    pub game_inits: Vec<(ActorReferenceId, String)>,
    /// What each `C_box_new::GameInit` chose, in call order.
    pub box_inits: Vec<(ActorReferenceId, BoxNewGameInitReport)>,
    /// Every `C_door::GameInit` call, a master's recursion included, in
    /// call order.
    pub door_inits: Vec<DoorGameInitCall>,
    /// What each `C_traffic_generator::GameInit` did, in call order.
    pub traffic_inits: Vec<TrafficGameInitReport>,
    /// What each `C_pumper::GameInit` did, in call order.
    pub pumper_inits: Vec<PumperGameInitReport>,
    /// What each `C_bridge::GameInit` did, in call order.
    pub bridge_inits: Vec<BridgeGameInitReport>,
    /// What each `C_human::GameInit` did, in call order.
    pub human_inits: Vec<super::HumanGameInitSessionReport>,
    /// What each `C_player::GameInit` did, in call order.
    pub player_inits: Vec<super::PlayerGameInitSessionReport>,
    /// What each `C_entity::GameInit` did, in call order.
    pub entity_inits: Vec<super::EntityGameInitSessionReport>,
    /// What each `C_car::GameInit` (+ `CalmVehicle(20)`) did, in call order.
    pub car_inits: Vec<super::CarGameInitSessionReport>,
    /// What each `C_traffic_car::GameInit` did, in call order.
    pub traffic_car_inits: Vec<super::TrafficCarGameInitSessionReport>,
    /// What each `C_railway::GameInit` did, in call order.
    pub railway_inits: Vec<super::RailwayGameInitSessionReport>,
    /// The fractions passed to `_show_progress_`, in call order.
    pub progress: Vec<f32>,
    /// Whether the loop ran to its end.
    pub completed: bool,
}

/// The step's reads, checked before its first effect.
struct ActorsGameInitPlan {
    census: Vec<ActorClassCensus>,
}

impl MissionLoadSession {
    /// `ActorsGameInit` without host presentation, returning a typed [`ActorInitError`].
    pub fn actors_game_init_for_init_typed(&mut self) -> Result<(), ActorInitError> {
        self.actors_game_init_for_init_presented_typed(&mut |_| {
            Err("GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation, which the unpresented Init has not".into())
        })
    }

    /// `ActorsGameInit` without host presentation: a live loading screen
    /// stops at the first `_show_progress_` `Present`, as in `PlayerNavi`.
    pub fn actors_game_init_for_init(&mut self) -> Result<(), String> {
        self.actors_game_init_for_init_typed().map_err(String::from)
    }

    /// Typed variant of [`Self::actors_game_init_for_init_presented`].
    pub(crate) fn actors_game_init_for_init_presented_typed(
        &mut self,
        present: &mut dyn FnMut(
            crate::load_scene_callback::LoadingScreenFrame<'_>,
        ) -> Result<(), String>,
    ) -> Result<(), ActorInitError> {
        self.game_init_admission()
            .map_err(|error| ActorInitError::SessionGuard {
                detail: error.to_string(),
            })?;
        if self.actors_game_init_entered {
            return Err(ActorInitError::SessionGuard {
                detail: "ActorsGameInit already entered; no replay".into(),
            });
        }
        if self.player_select.is_none() {
            return Err(ActorInitError::SessionGuard {
                detail: "ActorsGameInit requires the completed PlayerSelect span".into(),
            });
        }
        let scene = self
            .scene()
            .map_err(|error| ActorInitError::SessionGuard {
                detail: format!("mission Scene owner: {error:?}"),
            })?
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "no mission Scene (act_mission->GetScene())".into(),
            })?;
        let plan = self.actors_game_init_plan(scene)?;
        self.actors_game_init_entered = true;
        let mut report = ActorsGameInitReport {
            census: plan.census,
            ..Default::default()
        };
        let result = Pc24PrecisionState::run_owner(
            self,
            |session| &mut session.precision,
            |session| session.actors_game_init_effects(scene, &mut report, present),
        );
        report.completed = result.is_ok();
        self.actors_game_init = Some(report);
        result
    }

    /// The actors' `GameInit` loop in `Init` order (see the module docs).
    ///
    /// Refused with no effect, and re-runnable: an unfinished `PlayerSelect`,
    /// no Scene, no mission actors (or content no longer admitting them), a
    /// non-empty kept-active list, a NULL actor slot (natively
    /// dereferenced), any actor whose class `GameInit` this session does
    /// not own (the error names the first and lists every class), a non-car
    /// actor carrying `ACTOR_CAR` without `C_car` storage, and an owned actor its
    /// `GameInit` could not take (see
    /// [`crate::actor_world::ActorWorld::base_game_init_admission`],
    /// [`crate::actor_world::ActorWorld::detector_game_init_admission`] and
    /// [`crate::actor_world::ActorWorld::box_new_game_init_admission`]; a box
    /// also needs the bound host sound backend its `CreateFrame(FRAME_SOUND)`
    /// creates through and the Scene's primary sector; a traffic generator
    /// needs every counted model predicted without a host stop, see
    /// [`Self::traffic_generator_model_admission`]). An unowned class
    /// refuses first; its error also names the owned actors that would
    /// refuse.
    /// These checks are the host's; native `Init` has none.
    /// Once the preflight passes the step is entered and runs once; a later
    /// stop (an arena fault, a compile failure, an unpresented `Present`)
    /// keeps the effects already made.
    pub(crate) fn actors_game_init_for_init_presented(
        &mut self,
        present: &mut dyn FnMut(
            crate::load_scene_callback::LoadingScreenFrame<'_>,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
        self.actors_game_init_for_init_presented_typed(present)
            .map_err(String::from)
    }

    /// The census and every owned actor's admission, with no effect.
    fn actors_game_init_plan(
        &self,
        scene: crate::scene_ownership::SceneKey,
    ) -> Result<ActorsGameInitPlan, ActorInitError> {
        let content = &self
            .loader
            .as_ref()
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "mission actors (C_mission::GetActors) unavailable".into(),
            })?
            .content;
        if !content.admits_game_actors() {
            return Err(ActorInitError::SessionGuard {
                detail: "mission content is stopped or terminal".into(),
            });
        }
        if !self.kept_active_actors.actors().is_empty() {
            return Err(ActorInitError::SessionGuard {
                detail: self.kept_active_actors.unported(),
            });
        }
        let world = &content.actors.world;
        let mut census: Vec<ActorClassCensus> = Vec::new();
        let mut owned_actors = Vec::new();
        for (index, slot) in world.source(ActorSource::Primary).iter().enumerate() {
            let actor = slot.ok_or_else(|| ActorInitError::SessionGuard {
                detail: format!(
                    "mission actor {index} is NULL (natively dereferenced by FrmActBuff_IsActiveActor's caller)"
                ),
            })?;
            let state = world
                .state(actor)
                .map_err(|error| ActorInitError::SessionGuard {
                    detail: format!("mission actor {index}: {error:?}"),
                })?;
            let (vtable, actor_type) = (state.vtable, state.actor_type());
            let (class, owner) = game_init_class(vtable);
            match census.iter_mut().find(|entry| entry.class == class) {
                Some(entry) => entry.count += 1,
                None => census.push(ActorClassCensus {
                    class,
                    count: 1,
                    first: index,
                    owned: owner.is_some(),
                    blocked_on: unowned_game_init_dependency(
                        vtable,
                        actor,
                        world,
                        &self.arena,
                        scene,
                    ),
                }),
            }
            if let Some(owner) = owner {
                owned_actors.push((index, actor, owner, actor_type));
            }
        }
        // Every owned actor's admission, in list order, before any refusal
        // is reported: an unowned class still refuses first, and names the
        // owned actors that would refuse as well.
        let mut traffic = TrafficModelPrediction::new(&self.frame_actor_buffer);
        let mut second_bridge_seen = false;
        let mut refusals: Vec<ActorInitError> = Vec::new();
        for &(index, actor, owner, actor_type) in &owned_actors {
            if let Err(error) = self.owned_actor_admission(
                scene,
                world,
                index,
                actor,
                owner,
                actor_type,
                &mut traffic,
                &mut second_bridge_seen,
            ) {
                refusals.push(error);
            }
        }
        let unowned: Vec<&ActorClassCensus> = census.iter().filter(|entry| !entry.owned).collect();
        if let Some(first) = unowned.first() {
            let list = |entries: Vec<&ActorClassCensus>| {
                if entries.is_empty() {
                    return "none".to_string();
                }
                entries
                    .iter()
                    .map(|entry| {
                        let mut label =
                            format!("{}\u{d7}{}@{}", entry.class, entry.count, entry.first);
                        if let Some(blocked_on) = entry.blocked_on {
                            label.push_str(&format!(" [first unowned: {blocked_on}]"));
                        }
                        label
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let owned = census.iter().filter(|entry| entry.owned).collect();
            let mut error = format!(
                "unowned GameInit for {} (first at actor {}); unowned {}; owned {}",
                first.class,
                first.first,
                list(unowned.clone()),
                list(owned)
            );
            if !refusals.is_empty() {
                let refusal_text = refusals
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" | ");
                error.push_str(&format!(
                    "; owned actors that would refuse too: {refusal_text}"
                ));
            }
            return Err(ActorInitError::SessionGuard { detail: error });
        }
        if let Some(first) = refusals.into_iter().next() {
            return Err(first);
        }
        Ok(ActorsGameInitPlan { census })
    }

    /// One owned actor's admission, with no effect (see
    /// [`Self::actors_game_init_for_init_presented`]).
    #[allow(clippy::too_many_arguments)]
    fn owned_actor_admission(
        &self,
        scene: crate::scene_ownership::SceneKey,
        world: &crate::actor_world::ActorWorld,
        index: usize,
        actor: ActorReferenceId,
        owner: ClassGameInit,
        actor_type: u32,
        traffic: &mut TrafficModelPrediction,
        second_bridge_seen: &mut bool,
    ) -> Result<(), ActorInitError> {
        {
            if actor_type == crate::actor_world::ACTOR_CAR && world.car(actor).is_err() {
                return Err(ActorInitError::SessionGuard {
                    detail: format!(
                        "mission actor {index} has ACTOR_CAR type word but no C_car storage for CalmVehicle"
                    ),
                });
            }
            let guard = |detail: String| ActorInitError::SessionGuard { detail };
            match owner {
                ClassGameInit::Actor
                | ClassGameInit::ActorShot
                | ClassGameInit::RailGenerator
                | ClassGameInit::Racecam
                | ClassGameInit::DonOcas
                | ClassGameInit::DynObject
                | ClassGameInit::Bottle
                | ClassGameInit::Dog
                | ClassGameInit::Airplane
                | ClassGameInit::Seagull
                | ClassGameInit::Turnout
                | ClassGameInit::Scatter
                | ClassGameInit::Wagon
                | ClassGameInit::Irenka => world
                    .base_game_init_admission(&self.arena, actor)
                    .map_err(|error| guard(format!("mission actor {index}: {error}")))?,
                ClassGameInit::PublicPhysics => {
                    world
                        .public_physics_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.arena.host_sound_backend().map_err(|error| {
                        ActorInitError::SoundInit {
                            index: 0,
                            detail: format!("mission actor {index}: C_public_physics::GameInit CreateFrame(FRAME_SOUND) needs the host sound backend: {error:?}"),
                        }
                    })?;
                    self.arena.scene_primary_sector(scene).map_err(|error| {
                        guard(format!("mission actor {index}: C_public_physics::GameInit GetPrimarySector: {error:?}"))
                    })?;
                }
                ClassGameInit::Detector => {
                    world
                        .detector_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?
                }
                ClassGameInit::BoxNew => {
                    world
                        .box_new_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.arena.host_sound_backend().map_err(|error| {
                        ActorInitError::SoundInit {
                            index: 0,
                            detail: format!("mission actor {index}: C_box_new::GameInit CreateFrame(FRAME_SOUND) needs the host sound backend: {error:?}"),
                        }
                    })?;
                    self.arena.scene_primary_sector(scene).map_err(|error| {
                        guard(format!("mission actor {index}: C_PhThing::GameInit GetPrimarySector: {error:?}"))
                    })?;
                }
                ClassGameInit::Door => {
                    world
                        .door_game_init_admission(&self.arena, actor, self.game_inline.get_player())
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.arena.scene_primary_sector(scene).map_err(|error| {
                        guard(format!(
                            "mission actor {index}: C_door::GameInit GetPrimarySector: {error:?}"
                        ))
                    })?;
                    self.arena.scene_omni_sector(scene).map_err(|error| {
                        guard(format!(
                            "mission actor {index}: C_door::GameInit omni_sector: {error:?}"
                        ))
                    })?;
                }
                ClassGameInit::TrafficGenerator => {
                    world
                        .traffic_generator_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.traffic_generator_model_admission(world, actor, traffic)
                        .map_err(|error| match error {
                            ActorInitError::MissingModel { name, detail } => {
                                ActorInitError::MissingModel {
                                    name,
                                    detail: format!("mission actor {index}: {detail}"),
                                }
                            }
                            other => guard(format!("mission actor {index}: {other}")),
                        })?;
                    // Unwritten `model_type` bytes are admitted: GameInit
                    // reads them through the host policy (listed in the
                    // census and the report).
                }
                ClassGameInit::Pumper => {
                    world
                        .pumper_game_init_admission(
                            &self.arena,
                            scene,
                            self.navigation.web_path(),
                            actor,
                        )
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.arena.host_sound_backend().map_err(|error| {
                        ActorInitError::SoundInit {
                            index: 0,
                            detail: format!(
                                "mission actor {index}: C_pumper::GameInit InitSounds needs the host sound backend: {error:?}"
                            ),
                        }
                    })?;
                    if self.host_message_pump.mode().is_none() {
                        return Err(ActorInitError::AnimationBind {
                            slot: 0,
                            detail: format!(
                                "mission actor {index}: C_pumper::GameInit animation opens need a selected host message pump"
                            ),
                        });
                    }
                    if let Some(level) = self.collision.level() {
                        if level.phase() != crate::game_collision::CollisionLevelPhase::Coherent {
                            return Err(ActorInitError::GroundProbe {
                                detail: format!(
                                    "mission actor {index}: C_pumper::GameInit ground() needs a coherent CollisionLevel (found {:?})",
                                    level.phase()
                                ),
                            });
                        }
                    }
                }
                ClassGameInit::Bridge => {
                    world
                        .bridge_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.arena.host_sound_backend().map_err(|error| {
                        ActorInitError::SoundInit {
                            index: 0,
                            detail: format!(
                                "mission actor {index}: C_bridge::GameInit CreateFrame(FRAME_SOUND) needs the host sound backend: {error:?}"
                            ),
                        }
                    })?;
                    if let Some(level) = self.collision.level() {
                        if level.phase() != crate::game_collision::CollisionLevelPhase::Coherent {
                            return Err(guard(format!(
                                "mission actor {index}: C_bridge::GameInit FindCollsByFrame/Update needs a coherent CollisionLevel (found {:?})",
                                level.phase()
                            )));
                        }
                    }
                    let bridge = world
                        .bridge(actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error:?}")))?;
                    if bridge.index != 0 {
                        if world.bridge_globals().holds_live_steamships() || *second_bridge_seen {
                            return Err(guard(format!(
                                "mission actor {index}: C_bridge::GameInit index!=0 would overwrite live steamship globals without releasing prior models/sounds"
                            )));
                        }
                        *second_bridge_seen = true;
                        self.arena.scene_primary_sector(scene).map_err(|error| {
                            guard(format!(
                                "mission actor {index}: C_bridge::GameInit GetPrimarySector: {error:?}"
                            ))
                        })?;
                        let parnik_bytes = self
                            .installation
                            .read_optional("tables/parnik.def")
                            .map_err(|error| {
                                guard(format!(
                                    "mission actor {index}: C_bridge::GameInit tables/parnik.def: {error:?}"
                                ))
                            })?;
                        if let Some(bytes) = parnik_bytes.as_deref() {
                            const EXPECTED_PARNIK_DEF: usize = 8
                                + crate::bridge_actor::PARNIK_ROUTES
                                    * crate::bridge_actor::PARNIK_NODES
                                    * 24;
                            if bytes.len() < EXPECTED_PARNIK_DEF {
                                return Err(guard(format!(
                                    "mission actor {index}: C_bridge::GameInit tables/parnik.def truncated ({} bytes, need at least {EXPECTED_PARNIK_DEF})",
                                    bytes.len()
                                )));
                            }
                        }
                        if let Err(error) = self.caches.predict_model_open(
                            &self.arena,
                            &self.installation,
                            b"lodriver.i3d",
                            |_, _| Ok(()),
                        ) {
                            return Err(ActorInitError::MissingModel {
                                name: "lodriver.i3d".into(),
                                detail: format!(
                                    "mission actor {index}: C_bridge::GameInit model_cache.Open(lodriver.i3d): {error}"
                                ),
                            });
                        }
                    }
                }
                ClassGameInit::Human | ClassGameInit::Player | ClassGameInit::Entity => {
                    world
                        .base_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    self.arena.host_sound_backend().map_err(|error| {
                        ActorInitError::SoundInit {
                            index: 0,
                            detail: format!(
                                "mission actor {index}: C_human::GameInit CreateFrame(FRAME_SOUND) needs the host sound backend: {error:?}"
                            ),
                        }
                    })?;
                }
                ClassGameInit::Car => {
                    world
                        .base_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                }
                ClassGameInit::TrafficCar => {
                    world
                        .base_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                }
                ClassGameInit::Railway => {
                    world
                        .base_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    let frame = world
                        .state(actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error:?}")))?
                        .frame
                        .ok_or_else(|| {
                            guard(format!(
                                "mission actor {index}: C_railway::GameInit: missing actor frame"
                            ))
                        })?;
                    let key = crate::frame_transform::FrameKey(frame.identity());
                    if self.arena.lookup_reference(key) != frame {
                        return Err(guard(format!(
                            "mission actor {index}: C_railway::GameInit: actor frame not live"
                        )));
                    }
                }
                ClassGameInit::Clock => {
                    world
                        .base_game_init_admission(&self.arena, actor)
                        .map_err(|error| guard(format!("mission actor {index}: {error}")))?;
                    let clock = world.clock(actor).map_err(|error| {
                        guard(format!(
                            "mission actor {index}: C_clock::GameInit: {error:?}"
                        ))
                    })?;
                    for (label, id) in [
                        ("hand_hour", clock.hand_hour()),
                        ("hand_minute", clock.hand_minute()),
                        ("hand_second", clock.hand_second()),
                    ] {
                        if id != 0 {
                            let key = crate::frame_transform::FrameKey(id);
                            self.arena.state(key).map_err(|error| {
                                guard(format!(
                                    "mission actor {index}: C_clock::GameInit {label}: {error:?}"
                                ))
                            })?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The models a generator's GameInit will make, predicted with no
    /// effect in loop order: each counted name is taken from the (simulated)
    /// frame-actor buffer while it holds one, else predicted through the
    /// model cache's `Open` policy
    /// ([`crate::mission_resources::MissionCaches::predict_model_open`]).
    /// A host stop CreateModel would reach refuses the generator, naming
    /// the model and the reason: a host loader error (such as a missing
    /// file, which the native cache would answer with a result word the
    /// host loader cannot give), a back1 property that would overrun
    /// CreateModel's 0x40-byte copy buffer (a native stack overrun), or a
    /// "base" child whose visual type cannot be read. A model whose
    /// `model_type` stays unwritten (a native `Open` failure word, no
    /// "back1" child, a property that is not six characters) is admitted:
    /// GameInit reads it through the host policy
    /// ([`crate::actor_world::unwritten_model_type_host_policy`]); those
    /// elements are returned.
    fn traffic_generator_model_admission(
        &self,
        world: &crate::actor_world::ActorWorld,
        actor: ActorReferenceId,
        traffic: &mut TrafficModelPrediction,
    ) -> Result<TrafficModelTypePolicy, ActorInitError> {
        use crate::actor_world::CreatedModelType;
        let mut policy = TrafficModelTypePolicy::new();
        for (model, name, count) in world
            .traffic_generator_counted_models(actor)
            .map_err(|detail| ActorInitError::SessionGuard { detail })?
        {
            let model_name = String::from_utf8_lossy(&name).into_owned();
            let refuse = |reason: String| {
                ActorInitError::MissingModel {
                name: model_name.clone(),
                detail: format!(
                    "C_traffic_generator::GameInit of generator actor {} would stop in CreateModel (no effect made): models[{model}] {:?} x{count}: {reason}",
                    actor.identity(),
                    model_name
                ),
            }
            };
            let mut unwritten = |elements: i32, why: String| match policy
                .iter_mut()
                .find(|(known, _, known_why)| *known == name && *known_why == why)
            {
                Some((_, total, _)) => *total += elements,
                None => policy.push((name.clone(), elements, why)),
            };
            let mut from_buffer = 0;
            while from_buffer < count {
                let Some(index) =
                    crate::mission_scene_loading::frm_act_buff_find_model(&traffic.buffer, &name)
                else {
                    break;
                };
                from_buffer += 1;
                let frame = traffic.buffer.swap_remove(index).frame;
                let shape = self
                    .arena
                    .model_by_root(frame)
                    .map_err(|error| format!("{error:?}"))
                    .and_then(|model| {
                        crate::actor_world::inspect_pedestrian_model(&self.arena, model)
                    })
                    .map_err(|error| refuse(format!("frame-actor buffer model: {error}")))?;
                if let CreatedModelType::Unwritten(why) =
                    crate::actor_world::created_model_type(&shape)
                        .map_err(|reason| refuse(format!("frame-actor buffer model: {reason}")))?
                {
                    unwritten(1, format!("frame-actor buffer model: {why}"));
                }
            }
            if from_buffer == count {
                continue;
            }
            let known = traffic
                .models
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&name))
                .map(|(_, outcome)| outcome.clone());
            let outcome = match known {
                Some(outcome) => outcome,
                None => {
                    let outcome = self
                        .predict_traffic_model(&name)
                        .and_then(|open| open.created_model_type());
                    traffic.models.push((name.clone(), outcome.clone()));
                    outcome
                }
            };
            if let CreatedModelType::Unwritten(why) =
                outcome.map_err(|err| refuse(err.to_string()))?
            {
                unwritten(count - from_buffer, why);
            }
        }
        Ok(policy)
    }

    fn actors_game_init_effects(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        report: &mut ActorsGameInitReport,
        present: &mut dyn FnMut(
            crate::load_scene_callback::LoadingScreenFrame<'_>,
        ) -> Result<(), String>,
    ) -> Result<(), ActorInitError> {
        let size = self.primary_actor_count()?;
        // `fild` of the size (exact), `fdivr` 0.6f: one binary32 division.
        let step = if size != 0 {
            native_precision::div(0.6, size as f32)
        } else {
            0.0
        };
        let every = if size > 20 { size / 20 } else { size };
        report.actors = size;
        report.step = step;
        report.every = every;
        if self.game_inline.intern_load() {
            self.game_inline.track_slots_mut().clear_for_init();
            report.track_slots_cleared = true;
        }
        let mut count = 0usize;
        let mut index = 0usize;
        loop {
            // The bounds and the actor are reread each iteration.
            if index >= self.primary_actor_count()? {
                break;
            }
            let world = &self
                .loader
                .as_ref()
                .ok_or_else(|| ActorInitError::SessionGuard {
                    detail: "mission actors vanished during ActorsGameInit".into(),
                })?
                .content
                .actors
                .world;
            let actor = world.source(ActorSource::Primary)[index].ok_or_else(|| {
                ActorInitError::SessionGuard {
                    detail: format!("mission actor {index} is NULL"),
                }
            })?;
            let state = world
                .state(actor)
                .map_err(|error| ActorInitError::SessionGuard {
                    detail: format!("mission actor {index}: {error:?}"),
                })?;
            let (vtable, actor_type) = (state.vtable, state.actor_type());
            if self.kept_active_actors.is_active_actor_typed(actor)? {
                let world = &mut self
                    .loader
                    .as_mut()
                    .ok_or_else(|| ActorInitError::SessionGuard {
                        detail: "mission actors vanished during actor GameInit".into(),
                    })?
                    .content
                    .actors
                    .world;
                world
                    .set_actor_act_state(
                        actor,
                        ACTSTATE_ACTIVE,
                        Some(self.game_inline.act_state_changed_mut()),
                    )
                    .map_err(|error| ActorInitError::SessionGuard {
                        detail: format!("mission actor {index} SetActState: {error:?}"),
                    })?;
            } else {
                let (class, owner) = game_init_class(vtable);
                let actors_vanished = || ActorInitError::SessionGuard {
                    detail: "mission actors vanished during ActorsGameInit".into(),
                };
                match owner {
                    Some(
                        ClassGameInit::Actor
                        | ClassGameInit::ActorShot
                        | ClassGameInit::RailGenerator
                        | ClassGameInit::Racecam
                        | ClassGameInit::DonOcas,
                    ) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .base_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Detector) => self
                        .detector_game_init_in_session(scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::BoxNew) => {
                        let chosen =
                            self.box_new_game_init_in_session(scene, actor)
                                .map_err(|error| ActorInitError::SessionGuard {
                                    detail: format!("mission actor {index} {class}: {error}"),
                                })?;
                        report.box_inits.push((actor, chosen));
                    }
                    Some(ClassGameInit::Door) => self
                        .door_game_init_in_session(scene, actor, &mut report.door_inits)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::TrafficGenerator) => {
                        let done = self
                            .traffic_generator_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.traffic_inits.push(done);
                    }
                    Some(ClassGameInit::Pumper) => {
                        let done = self
                            .pumper_game_init_in_session_typed(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.pumper_inits.push(done);
                    }
                    Some(ClassGameInit::Bridge) => {
                        let done = self
                            .bridge_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.bridge_inits.push(done);
                    }
                    Some(ClassGameInit::Human) => {
                        let done = self
                            .human_game_init_in_session(scene, actor, false)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.human_inits.push(done);
                    }
                    Some(ClassGameInit::Player) => {
                        let done = self
                            .player_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.player_inits.push(done);
                    }
                    Some(ClassGameInit::Entity) => {
                        let done = self
                            .entity_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.entity_inits.push(done);
                    }
                    Some(ClassGameInit::Car) => {
                        let done = self
                            .car_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.car_inits.push(done);
                    }
                    Some(ClassGameInit::TrafficCar) => {
                        let done = self
                            .traffic_car_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.traffic_car_inits.push(done);
                    }
                    Some(ClassGameInit::Railway) => {
                        let done = self
                            .railway_game_init_in_session(scene, actor)
                            .map_err(|error| ActorInitError::SessionGuard {
                                detail: format!("mission actor {index} {class}: {error}"),
                            })?;
                        report.railway_inits.push(done);
                    }
                    Some(ClassGameInit::Clock) => self
                        .clock_game_init_in_session(scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::DynObject) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .dyn_object_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Bottle) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .bottle_game_init(
                            &mut self.arena,
                            scene,
                            actor,
                            Some(self.game_inline.act_state_changed_mut()),
                        )
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Dog) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .dog_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Airplane) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .airplane_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Seagull) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .seagull_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Turnout) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .turnout_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Scatter) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .scatter_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Wagon) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .wagon_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::Irenka) => self
                        .loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .irenka_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    Some(ClassGameInit::PublicPhysics) => self
                        .public_physics_game_init_in_session(scene, actor)
                        .map_err(|error| ActorInitError::SessionGuard {
                            detail: format!("mission actor {index} {class}: {error}"),
                        })?,
                    None => {
                        return Err(ActorInitError::SessionGuard {
                            detail: format!(
                                "mission actor {index}: {class} GameInit is not owned (the list changed after the preflight)"
                            ),
                        })
                    }
                }
                report.game_inits.push((actor, class));
            }
            if actor_type == crate::actor_world::ACTOR_CAR {
                let calm = self.calm_vehicle_in_session(actor, 20).map_err(|error| {
                    ActorInitError::SessionGuard {
                        detail: format!(
                            "mission actor {index} C_Vehicle::CalmVehicle(20): {error}"
                        ),
                    }
                })?;
                if let Some(last_car) = report.car_inits.last_mut() {
                    if last_car.actor == actor {
                        last_car.calm = Some(calm);
                    }
                }
            }
            count += 1;
            if count >= every {
                count = 0;
                let fraction =
                    native_precision::add(native_precision::mul(index as f32, step), 0.1);
                report.progress.push(fraction);
                self.show_progress_for_init_typed(fraction, present)
                    .map_err(|error| ActorInitError::SessionGuard {
                        detail: error.to_string(),
                    })?;
            }
            index += 1;
        }
        Ok(())
    }

    /// `C_clock::GameInit` (GAME 0x56ae90; `mafia-re/game/actors/c_clock.cpp:47-68`):
    /// zeroes elapsed/angles, runs base `C_actor::GameInit`, sets `not_saved = true`,
    /// sets hour/minute angles from current wall time, and updates the hour, minute,
    /// and optional second hand frames via `SetDir((0, 1, 0), roll)` + `Update()`.
    fn clock_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), ActorInitError> {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let secs_of_day = secs % 86_400;
        let hour = (secs_of_day / 3_600) as u16;
        let minute = ((secs_of_day % 3_600) / 60) as u16;
        let (hands, hour_dir, minute_dir) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or_else(|| ActorInitError::SessionGuard {
                    detail: "mission actors vanished during ActorsGameInit".into(),
                })?
                .content
                .actors
                .world;
            world
                .base_game_init(&mut self.arena, scene, actor)
                .map_err(|detail| ActorInitError::SessionGuard { detail })?;
            world
                .state_mut(actor)
                .map_err(|_| ActorInitError::InvalidActorReference {
                    actor: u64::from(actor.identity()),
                    context: "C_clock::GameInit state_mut",
                })?
                .set_not_saved(true);
            world
                .game_init_clock(actor, hour, minute)
                .map_err(|error| ActorInitError::SessionGuard {
                    detail: format!("C_clock::GameInit: {error:?}"),
                })?;
            let clock = world
                .clock(actor)
                .map_err(|_| ActorInitError::InvalidActorReference {
                    actor: u64::from(actor.identity()),
                    context: "C_clock::GameInit",
                })?;
            (
                (clock.hand_hour(), clock.hand_minute(), clock.hand_second()),
                clock.hour_hand_direction(),
                clock.minute_hand_direction(),
            )
        };
        let apply_hand = |arena: &mut crate::model_loading::ModelArena,
                          label: &str,
                          id: u32,
                          roll: f32|
         -> Result<(), ActorInitError> {
            if id == 0 {
                return Ok(());
            }
            let key = crate::frame_transform::FrameKey(id);
            arena
                .set_frame_direction(key, [0.0, 1.0, 0.0], roll)
                .map_err(|error| ActorInitError::SessionGuard {
                    detail: format!("C_clock::GameInit {label} SetDir: {error:?}"),
                })?;
            arena
                .update_frame(key)
                .map_err(|error| ActorInitError::SessionGuard {
                    detail: format!("C_clock::GameInit {label} Update: {error:?}"),
                })?;
            Ok(())
        };
        apply_hand(&mut self.arena, "hand_hour", hands.0, hour_dir)?;
        apply_hand(&mut self.arena, "hand_minute", hands.1, minute_dir)?;
        apply_hand(
            &mut self.arena,
            "hand_second",
            hands.2,
            crate::clock_actor::ClockState::second_hand_reset_direction(),
        )?;
        Ok(())
    }

    /// `C_public_physics::GameInit` (GAME 0x47c3f0) for a scene-placed kind-32
    /// actor during initial mission load: runs `C_PhThing::GameInit` +
    /// `not_saved = true` + frame retain, skipping `spawned_things` FIFO since
    /// `game->IsInitialized()` is false during `ActorsGameInit`.
    fn public_physics_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<(), ActorInitError> {
        let driver = &mut self.driver;
        let resources = &self.resources;
        let mut create_sound = |arena: &mut crate::model_loading::ModelArena| {
            driver
                .create_sound_frame(arena, resources, scene)
                .map_err(|failure| {
                    let mut detail = format!("{:?}", failure.error);
                    if let Some(frame) = failure.frame {
                        if let Err(error) = arena.release(frame.frame()) {
                            detail.push_str(&format!("; releasing its frame: {error:?}"));
                        }
                    }
                    detail
                })
        };
        self.loader
            .as_mut()
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "mission actors vanished during ActorsGameInit".into(),
            })?
            .content
            .actors
            .world
            .init_temporary_box(
                &mut self.arena,
                scene,
                actor,
                crate::ph_thing_state::ThingBox {
                    weight: 1.0,
                    velocity: [0.0; 3],
                    friction: 0.45,
                },
                None,
                &mut self.collision,
                &mut create_sound,
                self.game_inline.act_state_changed_mut(),
            )
            .map_err(|detail| ActorInitError::SessionGuard { detail })
    }

    /// `C_box_new::GameInit` (GAME 0x567650) over this session's actors,
    /// arena, collision owner (`gifCollision`), driver (`CreateFrame`) and
    /// `C_game` act-state flag. A sound-frame creation that fails after
    /// making its frame releases that frame before the error returns.
    fn box_new_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<BoxNewGameInitReport, ActorInitError> {
        let driver = &mut self.driver;
        let resources = &self.resources;
        let mut create_sound = |arena: &mut crate::model_loading::ModelArena| {
            driver
                .create_sound_frame(arena, resources, scene)
                .map_err(|failure| {
                    let mut detail = format!("{:?}", failure.error);
                    if let Some(frame) = failure.frame {
                        if let Err(error) = arena.release(frame.frame()) {
                            detail.push_str(&format!("; releasing its frame: {error:?}"));
                        }
                    }
                    detail
                })
        };
        self.loader
            .as_mut()
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "mission actors vanished during ActorsGameInit".into(),
            })?
            .content
            .actors
            .world
            .box_new_game_init(
                &mut self.arena,
                scene,
                actor,
                &mut self.collision,
                &mut create_sound,
                self.game_inline.act_state_changed_mut(),
            )
            .map_err(|detail| ActorInitError::SessionGuard { detail })
    }

    /// `C_door::GameInit` (GAME 0x439eb0) over this session's actors,
    /// arena, collision owner (`gifCollision`), `C_using_object`, player and
    /// `C_game` act-state flag. `IsInitialized()` reads the session's
    /// `initialized` owner (the `MarkInitialized` step), false here: `C_game::Init`
    /// stores `initialized` (+0x40) only at 0x5a37b0, after the actors loop
    /// (0x5a1ba8-0x5a1c28), and returns at once when it is already set
    /// (0x5a0831; REA
    /// ev_a5f381011b2a1be9986f38dbd70676bfb36084df0644c691381404df11f20c38),
    /// so no door sound gate passes.
    fn door_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
        calls: &mut Vec<DoorGameInitCall>,
    ) -> Result<(), ActorInitError> {
        let player = self.game_inline.get_player();
        let mut owners = DoorGameInitOwners {
            arena: &mut self.arena,
            scene,
            collision: &mut self.collision,
            using_object: &mut self.using_object,
            player,
            initialized: self.game_initialized,
            act_state_changed: self.game_inline.act_state_changed_mut(),
        };
        self.loader
            .as_mut()
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "mission actors vanished during ActorsGameInit".into(),
            })?
            .content
            .actors
            .world
            .door_game_init(&mut owners, actor, calls)
            .map_err(|detail| ActorInitError::SessionGuard { detail })
    }

    /// `C_traffic_generator::GameInit` (GAME 0x44e500) over this session's
    /// actors, arena (frames, actor slots, poses), driver (`CreateFrame`),
    /// model cache (`model_cache.Open`), frame-actor buffer, the game's
    /// CRT stream (seeded by `DriverAndConsoles`; the sequence depends on
    /// that seed and every draw before this one), the density ratios,
    /// the generators' statics and `don_ocas`.
    fn traffic_generator_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<TrafficGameInitReport, ActorInitError> {
        let driver = &mut self.driver;
        let resources = &self.resources;
        let mut create_model = |arena: &mut crate::model_loading::ModelArena| {
            driver
                .create_model_frame(arena, resources, scene)
                .map_err(|error| format!("{error:?}"))
        };
        let caches = &mut self.caches;
        let installation = &self.installation;
        let cache_memory = &mut self.cache_memory;
        // Divergence: a model file the host loader cannot read is a host
        // error here, not the native NOFILE word, and it interrupts the
        // model cache. The preflight's prediction refuses such a model with
        // no effect, so this stop needs the files to change after it.
        let mut open_model = |arena: &mut crate::model_loading::ModelArena,
                              target: crate::model_loading::ModelKey,
                              name: &[u8]| {
            caches
                .open_static_model(arena, installation, target, name, cache_memory)
                .map_err(|error| format!("{error:?}"))
        };
        let mut random = self.game_inline.random_source();
        let mut rand = || {
            random
                .next_raw()
                .ok_or_else(|| "the game's CRT random stream is gone".to_string())
        };
        let mut owners = TrafficGameInitOwners {
            arena: &mut self.arena,
            scene,
            frame_actor_buffer: &mut self.frame_actor_buffer,
            create_model: &mut create_model,
            open_model: &mut open_model,
            rand: &mut rand,
            ratios: &self.traffic_ratios,
            statics: &mut self.traffic_generator,
            don_ocas: self.game_inline.don_ocas(),
        };
        self.loader
            .as_mut()
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "mission actors vanished during ActorsGameInit".into(),
            })?
            .content
            .actors
            .world
            .traffic_generator_game_init(&mut owners, actor)
            .map_err(|detail| ActorInitError::SessionGuard { detail })
    }

    /// The mission's traffic generators (host diagnostics; see
    /// [`crate::actor_world::TrafficGeneratorCensusEntry`]), or `None`
    /// without mission actors. A generator's admission includes the
    /// preflight's model prediction (see
    /// [`Self::actors_game_init_for_init_presented`]), run over the
    /// generators in census order with no effect.
    pub fn traffic_generator_census(
        &self,
    ) -> Option<Vec<crate::actor_world::TrafficGeneratorCensusEntry>> {
        let world = &self.loader.as_ref()?.content.actors.world;
        let mut census = world.traffic_generator_census(&self.arena);
        let mut traffic = TrafficModelPrediction::new(&self.frame_actor_buffer);
        for entry in &mut census {
            if let Some(Ok(_)) = entry.admission {
                match self.traffic_generator_model_admission(world, entry.actor, &mut traffic) {
                    Ok(policy) => entry.model_type_policy = policy,
                    Err(error) => entry.admission = Some(Err(error.to_string())),
                }
            }
        }
        Some(census)
    }

    /// Each distinct model name a generator counts (count above zero),
    /// predicted through the model cache's `Open` policy
    /// ([`crate::mission_resources::MissionCaches::predict_model_open`]):
    /// host diagnostics, no session frame, cache item, pose or CRT draw.
    pub fn traffic_model_census(&self) -> Option<Vec<TrafficModelCensusEntry>> {
        let world = &self.loader.as_ref()?.content.actors.world;
        let census = world.traffic_generator_census(&self.arena);
        let mut names: Vec<Vec<u8>> = Vec::new();
        for entry in &census {
            for (name, count) in &entry.models {
                if let (Ok(name), Some(count)) = (name, count) {
                    if *count > 0 && !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
                        names.push(name.clone());
                    }
                }
            }
        }
        Some(
            names
                .into_iter()
                .map(|name| {
                    let outcome = self.predict_traffic_model(&name).map_err(String::from);
                    TrafficModelCensusEntry { name, outcome }
                })
                .collect(),
        )
    }

    /// One pedestrian model's cache `Open`, predicted with no effect, and
    /// what CreateModel would read from it: where it comes from, or why
    /// `Open` fails (a native word: CreateModel then returns false) or the
    /// prediction stopped (a host error).
    fn predict_traffic_model(&self, name: &[u8]) -> Result<TrafficModelOpen, ActorInitError> {
        use crate::mission_resources::ModelOpenPrediction;
        match self.caches.predict_model_open(
            &self.arena,
            &self.installation,
            name,
            crate::actor_world::inspect_pedestrian_model,
        ) {
            Ok(ModelOpenPrediction::Cached(shape)) => Ok(TrafficModelOpen::Loaded {
                source: "cached item".into(),
                shape,
            }),
            Ok(ModelOpenPrediction::Loaded { path, model }) => Ok(TrafficModelOpen::Loaded {
                source: String::from_utf8_lossy(&path).into_owned(),
                shape: model,
            }),
            Ok(ModelOpenPrediction::Failed { result, tried }) => {
                let tried: Vec<String> = tried
                    .iter()
                    .map(|(path, word)| format!("{}: {word:#010x}", String::from_utf8_lossy(path)))
                    .collect();
                Ok(TrafficModelOpen::OpenFails {
                    result,
                    detail: format!(
                        "model_cache.Open returns the native word {result:#010x}, so CreateModel returns false before its back1 read (tried [{}])",
                        tried.join("; ")
                    ),
                })
            }
            Err(error) => Err(ActorInitError::MissingModel {
                name: String::from_utf8_lossy(name).into_owned(),
                detail: format!("host stop in the Open prediction: {error}"),
            }),
        }
    }

    /// The last seed the game's CRT stream took: `DriverAndConsoles`' host
    /// time, or a later host reseed (`seed_owned_game_random`).
    pub fn init_random_seed(&self) -> Option<u32> {
        self.init_random_seed
    }

    /// One `C_door::GameInit` call outside the step, over the session's
    /// owners (tests only).
    #[cfg(test)]
    pub(crate) fn door_game_init_for_test(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Vec<DoorGameInitCall>, String> {
        let scene = self.scene().unwrap().unwrap();
        let mut calls = Vec::new();
        self.door_game_init_in_session(scene, actor, &mut calls)?;
        Ok(calls)
    }

    /// `C_door::SetState(state, notify, true, true)` over the session's
    /// owners with a chosen `IsInitialized()` (tests only).
    #[cfg(test)]
    pub(crate) fn door_set_state_for_test(
        &mut self,
        actor: ActorReferenceId,
        state: crate::door_actor::DoorMotionState,
        notify: Option<ActorReferenceId>,
        initialized: bool,
    ) -> Result<(), String> {
        let scene = self.scene().unwrap().unwrap();
        let player = self.game_inline.get_player();
        let mut owners = DoorGameInitOwners {
            arena: &mut self.arena,
            scene,
            collision: &mut self.collision,
            using_object: &mut self.using_object,
            player,
            initialized,
            act_state_changed: self.game_inline.act_state_changed_mut(),
        };
        self.loader
            .as_mut()
            .ok_or("mission actors vanished during actor GameInit")?
            .content
            .actors
            .world
            .door_set_state(&mut owners, actor, state, notify, true, true)
    }

    /// The mission's doors (host diagnostics; see
    /// [`crate::actor_world::DoorCensusEntry`]): their loaded settings, the
    /// frame-tree prediction of their master and linked door (meaningful
    /// before `ActorsGameInit` only) and their own stored links, motion
    /// state and angle; `None` without mission actors.
    pub fn door_census(&self) -> Option<Vec<crate::actor_world::DoorCensusEntry>> {
        let loader = self.loader.as_ref()?;
        Some(
            loader
                .content
                .actors
                .world
                .door_census(&self.arena, self.game_inline.get_player()),
        )
    }

    /// The mission's attendants as `C_pumper::GameInit` would find them
    /// (host diagnostics; see [`crate::actor_world::PumperCensusEntry`]),
    /// with what its `model_cache.Open` of
    /// [`crate::actor_world::PUMPER_CIGARETTE_MODELS`], its `GetAnimIndex` +
    /// `anim_cache.Create` of `ANIM_PUMPAR_HADICE` and `ANIM_PUMPAR` (plus
    /// `notify` note keys `0x2a`/`0x2b` for `pump_time`), and its `LoadTrack`
    /// of [`crate::actor_world::PUMPER_TRACKS`] would give for the first
    /// attendant: the models through
    /// [`crate::mission_resources::MissionCaches::predict_model_open`], the
    /// animations into a scratch [`crate::animation_set_keys::AnimationSetOwner`]
    /// using a clone of `self.host_message_pump` (if no host message pump mode
    /// was selected on the session yet, `anims` reports that refusal before
    /// file lookup), and the tracks over a scratch
    /// [`crate::animation_blending::AnimationTracks`] (the process vector GAME
    /// 0x63d2d8, which no step this session owns fills), so a later attendant
    /// finds `turn1.tck` loaded. `None` without mission actors. No session
    /// frame, cache item, animation set, pump count, track or CRT draw is made.
    pub fn pumper_census(&self) -> Option<PumperCensus> {
        let world = &self.loader.as_ref()?.content.actors.world;
        let scene = self.scene().map_err(|error| format!("{error:?}"));
        let entries = world.pumper_census(
            &self.arena,
            scene,
            self.navigation.web_path(),
            &self.collision,
        );
        if entries.is_empty() {
            return Some(PumperCensus::default());
        }
        let mut models: Vec<(&'static [u8], Result<String, String>)> = Vec::new();
        for name in crate::actor_world::PUMPER_CIGARETTE_MODELS {
            if models.iter().any(|(known, _)| *known == name) {
                continue;
            }
            use crate::mission_resources::ModelOpenPrediction;
            let prediction = self
                .caches
                .predict_model_open(&self.arena, &self.installation, name, |_, _| Ok(()))
                .map(|prediction| match prediction {
                    ModelOpenPrediction::Cached(()) => "cached".to_string(),
                    ModelOpenPrediction::Loaded { path, .. } => {
                        format!("loads {:?}", String::from_utf8_lossy(&path))
                    }
                    ModelOpenPrediction::Failed { result, tried } => format!(
                        "fails {result:#010x} after {:?}",
                        tried
                            .iter()
                            .map(|(path, _)| String::from_utf8_lossy(path).into_owned())
                            .collect::<Vec<_>>()
                    ),
                });
            models.push((name, prediction));
        }
        let anims = [
            (crate::pumper_actor::ANIM_PUMPAR_HADICE, false),
            (crate::pumper_actor::ANIM_BREATH01A, false),
            (crate::pumper_actor::ANIM_PUMPAR, true),
        ]
        .into_iter()
        .map(|(code, read_pump_notes)| {
            let Some((index, name)) = self.anim_index.anim_name(code) else {
                return Err(format!("GetAnimIndex({code:#x}) returned -1"));
            };
            if !name.is_ascii() {
                return Err(format!("anim_info[{index}] outside ASCII"));
            }
            let text = std::str::from_utf8(name).expect("ASCII");
            let path = format!("Anims\\{text}");
            let mut scratch_set = crate::animation_set_keys::AnimationSetOwner::new();
            let mut scratch_loading = false;
            let mut scratch_pump = self.host_message_pump.clone();
            let open_res = crate::animation_set_store::open_animation_set_from_installation(
                &mut scratch_set,
                &path,
                0,
                &self.installation,
                &mut scratch_loading,
                &mut scratch_pump,
            )?;
            let (end_time_ms, t0_channels, pump_notes) = if open_res == 0 {
                let end = Some(scratch_set.end_time_ms());
                let t0 = Some(crate::actor_world::predict_anim_t0_channels(&scratch_set));
                let notes = read_pump_notes
                    .then(|| crate::actor_world::predict_pumper_pump_time(&scratch_set));
                (end, t0, notes)
            } else {
                (None, None, read_pump_notes.then_some((0, 0, 1000)))
            };
            Ok(crate::actor_world::PumperAnimPrediction {
                index,
                name,
                end_time_ms,
                t0_channels,
                pump_notes,
            })
        })
        .collect();
        let sound_dirs = self
            .caches
            .directory_bytes(crate::mission_resources::MissionCacheKind::Sound)
            .map_err(|error| format!("sound_cache directories: {error:?}"));
        let mut sounds = Vec::new();
        for entry in &entries {
            for id in entry.sound_ids {
                if sounds
                    .iter()
                    .any(|s: &crate::actor_world::PumperSoundPrediction| s.id == id)
                {
                    continue;
                }
                let prediction = match self.sound_table.find_row(id as u32) {
                    None => crate::actor_world::PumperSoundPrediction {
                        id,
                        row_found: false,
                        enabled: false,
                        variants: 0,
                        files: Vec::new(),
                    },
                    Some(row) => {
                        let files = row
                            .files
                            .iter()
                            .map(|file| {
                                let res = if file.name.is_empty() {
                                    Ok(false)
                                } else if !file.name.is_ascii() {
                                    Err("sound filename outside ASCII".into())
                                } else {
                                    let cached = self
                                        .caches
                                        .sound_cache_contains_name(&file.name)
                                        .map_err(|error| format!("sound_cache lookup: {error:?}"));
                                    match cached {
                                        Ok(true) => Ok(true),
                                        Err(error) => Err(error),
                                        Ok(false) => match &sound_dirs {
                                            Err(error) => Err(error.clone()),
                                            Ok(dirs) => {
                                                let mut found = Ok(false);
                                                for dir in dirs {
                                                    let mut full = dir.clone();
                                                    full.extend_from_slice(&file.name);
                                                    if !full.is_ascii() {
                                                        found =
                                                            Err("sound path outside ASCII".into());
                                                        break;
                                                    }
                                                    let path =
                                                        std::str::from_utf8(&full).expect("ASCII");
                                                    match self
                                                        .installation
                                                        .read_optional_original_path(path)
                                                    {
                                                        Ok(Some(_)) => {
                                                            found = Ok(true);
                                                            break;
                                                        }
                                                        Ok(None) => {}
                                                        Err(error) => {
                                                            found =
                                                                Err(format!("{path}: {error:?}"));
                                                            break;
                                                        }
                                                    }
                                                }
                                                found
                                            }
                                        },
                                    }
                                };
                                (file.name.clone(), res)
                            })
                            .collect();
                        crate::actor_world::PumperSoundPrediction {
                            id,
                            row_found: true,
                            enabled: row.enabled,
                            variants: row.settings.len(),
                            files,
                        }
                    }
                };
                sounds.push(prediction);
            }
        }
        let installation = &self.installation;
        let mut open = |path: &str| {
            installation
                .read_optional_original_path(path)
                .map_err(|error| format!("{path}: {error:?}"))
        };
        let mut scratch = crate::animation_blending::AnimationTracks::default();
        let mut tracks = Vec::new();
        for name in crate::actor_world::PUMPER_TRACKS {
            let prediction = scratch.load_track_and_report(name, &mut open);
            tracks.push((name, prediction));
        }
        Some(PumperCensus {
            entries,
            models,
            anims,
            sounds,
            tracks,
        })
    }

    fn primary_actor_count(&self) -> Result<usize, ActorInitError> {
        Ok(self
            .loader
            .as_ref()
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "mission actors (C_mission::GetActors) unavailable".into(),
            })?
            .content
            .actors
            .world
            .source(ActorSource::Primary)
            .len())
    }

    /// What `ActorsGameInit` did, once it was entered.
    pub fn actors_game_init(&self) -> Option<&ActorsGameInitReport> {
        self.actors_game_init.as_ref()
    }

    /// The census of the mission's boxes over the session's arena and
    /// dynamic grid (host diagnostics; see
    /// [`crate::actor_world::BoxNewCensus`]), or `None` without mission
    /// actors. The hierarchy boxes are read through `GetHRBoundVolume`, which
    /// refreshes a stale cached box in the arena as `GameInit` would.
    pub fn box_new_census(&mut self) -> Option<crate::actor_world::BoxNewCensus> {
        let loader = self.loader.as_ref()?;
        Some(
            loader
                .content
                .actors
                .world
                .box_new_census(&mut self.arena, self.collision.dynamic_grid()),
        )
    }

    /// The `C_mission` kept-active list.
    pub fn kept_active_actors(&self) -> &MissionKeptActiveActors {
        &self.kept_active_actors
    }

    #[cfg(test)]
    pub(crate) fn collision_mut_for_test(&mut self) -> &mut crate::game_collision::GameCollision {
        &mut self.collision
    }

    #[cfg(test)]
    pub(crate) fn kept_active_actors_mut_for_test(&mut self) -> &mut MissionKeptActiveActors {
        &mut self.kept_active_actors
    }
}

/// Live session implementation of [`crate::animation_blending::SetAnimBackend`]
/// binding `C_animations_machine_de_luxe::SetAnim` (`GAME 0x40e950`) directly
/// onto the session's `ModelArena`, `MissionCaches` (`anim_cache`),
/// `Installation`, and `HostMessagePump`.
pub(crate) struct SessionSetAnimBackend<'a> {
    pub(super) model: crate::model_loading::ModelKey,
    /// Non-owning identities of the two human blend slots this script bound.
    /// Other hosts retain their existing single-slot tick path.
    pub(super) script_slots:
        Option<&'a mut [Option<crate::animation_set_store::AnimationSetKey>; 2]>,
    pub(super) arena: &'a mut crate::model_loading::ModelArena,
    pub(super) caches: &'a mut crate::mission_resources::MissionCaches,
    pub(super) cache_memory: &'a mut crate::mission_resources::CpuMissionCacheMemory,
    pub(super) installation: &'a lhr_assets::Installation,
    pub(super) ls3df_loading_anim: &'a mut bool,
    pub(super) host_message_pump: &'a mut crate::host_message_pump::HostMessagePump,
}

impl crate::animation_blending::SetAnimBackend for SessionSetAnimBackend<'_> {
    type Set = crate::animation_set_store::AnimationSetKey;
    type Error = String;

    fn model_pos(&mut self) -> Result<[f32; 3], String> {
        self.arena
            .frame_local_position(self.model.root())
            .map_err(|error| format!("I3D_frame::GetPos: {error:?}"))
    }

    fn model_local_matrix(&mut self) -> Result<[[f32; 4]; 4], String> {
        self.arena
            .frame_local_matrix(self.model.root())
            .map_err(|error| format!("I3D_frame::GetLocalMatrix: {error:?}"))
    }

    fn create_anim_set(
        &mut self,
        name: &[u8],
    ) -> Result<Option<crate::animation_set_store::AnimationSetKey>, String> {
        let installation = self.installation;
        let loading_anim = &mut *self.ls3df_loading_anim;
        let pump = &mut *self.host_message_pump;
        let created = self
            .caches
            .create_animation_set(self.arena, name, self.cache_memory, &mut |set, path| {
                let path = std::str::from_utf8(path)
                    .map_err(|_| "animation path outside the ASCII admission".to_string())?;
                crate::animation_set_store::open_animation_set_from_installation(
                    set,
                    path,
                    0,
                    installation,
                    loading_anim,
                    pump,
                )
            })
            .map_err(|error| {
                format!(
                    "anim_cache.Create({}) (GAME 0x4104f0): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })?;
        Ok(created.set)
    }

    fn release_anim_set(
        &mut self,
        set: crate::animation_set_store::AnimationSetKey,
    ) -> Result<(), String> {
        self.arena
            .animation_sets_mut()
            .release(set)
            .map(|_| ())
            .map_err(|error| format!("I3D_animation_set::Release: {error:?}"))
    }

    fn set_anim_options(
        &mut self,
        set: crate::animation_set_store::AnimationSetKey,
        options: u32,
    ) -> Result<(), String> {
        self.arena
            .animation_sets_mut()
            .get_mut(set)
            .map(|owner| owner.set_options(options))
            .map_err(|error| format!("I3D_animation_set::SetOptions: {error:?}"))
    }

    fn anim_set_end_time(
        &self,
        set: crate::animation_set_store::AnimationSetKey,
    ) -> Result<i32, String> {
        self.arena
            .animation_sets()
            .get(set)
            .map(|owner| owner.end_time_ms())
            .map_err(|error| format!("I3D_animation_set::GetEndTime: {error:?}"))
    }

    fn anim_base_delta(
        &self,
        set: crate::animation_set_store::AnimationSetKey,
    ) -> Result<[f32; 3], String> {
        self.arena
            .animation_sets()
            .get(set)
            .map(crate::animation_blending::anim_base_delta_from_owner)
            .map_err(|error| format!("GetAnimBaseDelta: {error:?}"))
    }

    fn model_set_animation(
        &mut self,
        set: crate::animation_set_store::AnimationSetKey,
        slot: u32,
        weight: f32,
        mode: i32,
    ) -> Result<(), String> {
        let result = self
            .arena
            .set_model_animation_set_host(self.model, Some(set), slot, weight, mode)
            .map_err(|error| format!("I3D_model::SetAnimation: {error:?}"))?;
        if let Some(slots) = self.script_slots.as_deref_mut() {
            // A failed evaluator allocation can leave the destination
            // changed. Record only the set the live model actually owns.
            let bound = self
                .arena
                .original_model_driver_animation_set(self.model, slot)
                .map_err(|error| format!("I3D_model::GetAnimationSet: {error:?}"))?;
            if bound == Some(set) {
                *slots
                    .get_mut(slot as usize)
                    .ok_or("script animation outside blend slots")? = bound;
            }
            if result != 0 || bound != Some(set) {
                return Err(format!(
                    "PERSON_PLAYANIM SetAnimation slot {slot} failed ({result:#x})"
                ));
            }
        }
        Ok(())
    }

    fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), String> {
        self.arena
            .set_original_model_animation_blend(self.model, slot, blend)
            .map_err(|error| format!("I3D_model::SetAnimBlend: {error:?}"))
    }

    fn model_stop_animation(&mut self, slot: u32) -> Result<(), String> {
        self.arena
            .stop_original_model_animation(self.model, slot)
            .map_err(|error| format!("I3D_model::StopAnimation: {error:?}"))
    }

    fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<i32>, String> {
        if let Some(key) = self
            .arena
            .original_model_driver_animation_set(self.model, slot)
            .map_err(|error| format!("I3D_model::GetAnimationSet: {error:?}"))?
        {
            let end = self
                .arena
                .animation_sets()
                .get(key)
                .map(|owner| owner.end_time_ms())
                .map_err(|error| format!("I3D_animation_set::GetEndTime: {error:?}"))?;
            return Ok(Some(end));
        }
        if let Some(live) = self
            .arena
            .original_model_controller(self.model)
            .map_err(|error| format!("I3D_model::GetAnimationSet: {error:?}"))?
            .and_then(|controller| controller.live_animation(slot as usize))
        {
            return Ok(Some(live.source().duration_ms() as i32));
        }
        Ok(None)
    }

    fn model_anim_time(&self, slot: u32) -> Result<i32, String> {
        self.arena
            .original_model_animation_time(self.model, slot)
            .map_err(|error| format!("I3D_model::GetAnimTime: {error:?}"))
    }

    fn model_set_anim_time(&mut self, slot: u32, time: i32) -> Result<(), String> {
        self.arena
            .set_original_model_animation_time(self.model, slot, time)
            .map_err(|error| format!("I3D_model::SetAnimTime: {error:?}"))
    }

    fn model_tick(&mut self, delta: i32) -> Result<(), String> {
        if self.script_slots.is_some() {
            self.arena.tick_blended_model_animation(self.model, delta)
        } else {
            self.arena.tick_original_model_animation(self.model, delta)
        }
        .map(|_| ())
        .map_err(|error| format!("I3D_model::Tick({delta}): {error:?}"))
    }
}

impl MissionLoadSession {
    /// Typed variant of [`Self::bind_model_animation_and_tick_zero`].
    pub fn bind_model_animation_and_tick_zero_typed(
        &mut self,
        model: crate::model_loading::ModelKey,
        name: &[u8],
    ) -> Result<Option<crate::animation_set_store::AnimationSetKey>, ActorInitError> {
        let mut backend = SessionSetAnimBackend {
            model,
            script_slots: None,
            arena: &mut self.arena,
            caches: &mut self.caches,
            cache_memory: &mut self.cache_memory,
            installation: &self.installation,
            ls3df_loading_anim: &mut self.ls3df_loading_anim,
            host_message_pump: &mut self.host_message_pump,
        };
        use crate::animation_blending::SetAnimBackend;
        let set = backend
            .create_anim_set(name)
            .map_err(|detail| ActorInitError::AnimationBind { slot: 0, detail })?;
        let result = (|| -> Result<(), ActorInitError> {
            if let Some(key) = set {
                backend
                    .model_set_animation(key, 0, 1.0, 0)
                    .map_err(|detail| ActorInitError::AnimationBind { slot: 0, detail })?;
            }
            backend
                .model_tick(0)
                .map_err(|detail| ActorInitError::AnimationBind { slot: 0, detail })?;
            Ok(())
        })();
        if let Some(key) = set {
            let release = backend
                .release_anim_set(key)
                .map_err(|detail| ActorInitError::AnimationBind { slot: 0, detail });
            result?;
            release?;
        } else {
            result?;
        }
        Ok(set)
    }

    /// Native hose animation setup sequence from `C_pumper::GameInit`
    /// (GAME `0x47dab8..0x47dd21`): `anim_cache.Create(name, &set, NULL, NULL)`,
    /// if `set` then `model->SetAnimation(set, 0, 1.0f, 0)`, then
    /// `model->Tick(0)`, then if `set` then `set->Release()`. Releases the
    /// caller's reference even if `SetAnimation` or `Tick(0)` errors.
    pub fn bind_model_animation_and_tick_zero(
        &mut self,
        model: crate::model_loading::ModelKey,
        name: &[u8],
    ) -> Result<Option<crate::animation_set_store::AnimationSetKey>, String> {
        self.bind_model_animation_and_tick_zero_typed(model, name)
            .map_err(String::from)
    }

    /// Typed variant of [`Self::pumper_set_anim`].
    pub fn pumper_set_anim_typed(
        &mut self,
        actor: ActorReferenceId,
        start: f32,
        tracks: &mut crate::animation_blending::AnimationTracks,
    ) -> Result<(), ActorInitError> {
        Self::pumper_set_anim_inner(
            &mut self.loader,
            &mut self.arena,
            &mut self.caches,
            &mut self.cache_memory,
            &self.installation,
            &mut self.ls3df_loading_anim,
            &mut self.host_message_pump,
            actor,
            start,
            tracks,
        )
    }

    /// Run `C_pumper::SetAnim` (`GAME 0x47f8e0` -> `C_animations_machine_de_luxe::SetAnim`
    /// `GAME 0x40e950`) on a live session pumper actor whose `anims` machine is
    /// bound to a `FRAME_MODEL` in `self.arena`.
    ///
    /// Note: single-slot playback (`GameInit` idle into slot 0 at weight 1.0)
    /// ticks cleanly; a blending transition with `start >= 0.0` (weights 0.95
    /// / 0.05) surfaces `OwnedInterpolatorTick`'s multi-slot blend boundary
    /// explicitly while still releasing the caller's animation-set reference.
    pub fn pumper_set_anim(
        &mut self,
        actor: ActorReferenceId,
        start: f32,
        tracks: &mut crate::animation_blending::AnimationTracks,
    ) -> Result<(), String> {
        self.pumper_set_anim_typed(actor, start, tracks)
            .map_err(String::from)
    }

    #[allow(clippy::too_many_arguments)]
    fn pumper_set_anim_inner(
        loader: &mut Option<crate::mission_scene_loading::MissionSceneLoader>,
        arena: &mut crate::model_loading::ModelArena,
        caches: &mut crate::mission_resources::MissionCaches,
        cache_memory: &mut crate::mission_resources::CpuMissionCacheMemory,
        installation: &lhr_assets::Installation,
        ls3df_loading_anim: &mut bool,
        host_message_pump: &mut crate::host_message_pump::HostMessagePump,
        actor: ActorReferenceId,
        start: f32,
        tracks: &mut crate::animation_blending::AnimationTracks,
    ) -> Result<(), ActorInitError> {
        let missing_actors = || ActorInitError::SessionGuard {
            detail: "mission actors unavailable".into(),
        };
        let invalid_actor = || ActorInitError::InvalidActorReference {
            actor: u64::from(actor.identity()),
            context: "C_pumper::SetAnim",
        };
        let model_frame = {
            let loader = loader.as_ref().ok_or_else(missing_actors)?;
            let pumper = loader
                .content
                .actors
                .world
                .pumper(actor)
                .map_err(|_| invalid_actor())?;
            pumper.anims.model
        };
        let Some(model_frame) = model_frame else {
            // Native C_pumper::SetAnim still writes `anim = next_anim` even
            // when `anims.SetAnim` early-outs on a NULL model (0x47f93f).
            let loader = loader.as_mut().ok_or_else(missing_actors)?;
            let pumper = loader
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor())?;
            pumper.anim = pumper.next_anim;
            return Ok(());
        };
        let model = crate::model_loading::ModelKey(model_frame);
        arena
            .model(model)
            .map_err(|error| ActorInitError::AnimationBind {
                slot: 0,
                detail: format!("C_pumper::SetAnim: model frame {model_frame:?}: {error:?}"),
            })?;
        let loader = loader.as_mut().ok_or_else(missing_actors)?;
        let pumper = loader
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor())?;
        let mut open_track = |path: &str| {
            installation
                .read_optional_original_path(path)
                .map_err(|error| format!("{path}: {error:?}"))
        };
        let mut backend = SessionSetAnimBackend {
            model,
            script_slots: None,
            arena,
            caches,
            cache_memory,
            installation,
            ls3df_loading_anim,
            host_message_pump,
        };
        pumper
            .set_anim(start, tracks, &mut open_track, &mut backend)
            .map_err(|error| ActorInitError::AnimationBind {
                slot: 0,
                detail: format!("C_pumper::SetAnim: {error:?}"),
            })
    }

    /// Read-only view of the session-owned `sound_table` (`tables\sounds.dat`,
    /// GAME `0x646f50`, loaded at session startup via `0x55f390`).
    pub fn sound_table(&self) -> &crate::indexed_sound_manager::SoundTable {
        &self.sound_table
    }

    /// Read-only view of the session-owned `.tck` animation tracks vector
    /// (`GAME 0x63d2d8`, populated by `C_animations_machine_de_luxe::LoadTrack`
    /// `0x40e020`).
    pub fn animation_tracks(&self) -> &crate::animation_blending::AnimationTracks {
        &self.animation_tracks
    }

    /// Read-only view of `C_mission::actor_sounds` (+0xcc).
    pub fn actor_sound_buffer(&self) -> &[SessionActorSoundEntry] {
        &self.actor_sound_buffer
    }

    /// Typed variant of [`Self::pumper_ground`].
    pub fn pumper_ground_typed(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<Option<[f32; 3]>, ActorInitError> {
        let missing_actors = || ActorInitError::SessionGuard {
            detail: "mission actors unavailable".into(),
        };
        let invalid_actor = |context: &'static str| ActorInitError::InvalidActorReference {
            actor: u64::from(actor.identity()),
            context,
        };
        let mut pos = {
            let loader = self.loader.as_ref().ok_or_else(missing_actors)?;
            let world = &loader.content.actors.world;
            world
                .pumper(actor)
                .map_err(|_| invalid_actor("C_pumper::ground"))?;
            world
                .state(actor)
                .map_err(|_| invalid_actor("C_pumper::ground actor state"))?
                .pos()
        };
        let hit = {
            let loader = self.loader.as_ref().ok_or_else(missing_actors)?;
            let world = &loader.content.actors.world;
            let pumper = world
                .pumper(actor)
                .map_err(|_| invalid_actor("C_pumper::ground"))?;
            let mut resolver = crate::actor_world::ActorCollisionResolver {
                world,
                arena: &mut self.arena,
            };
            pumper
                .ground(&mut pos, &mut self.collision, &mut resolver)
                .map_err(|error| ActorInitError::GroundProbe {
                    detail: format!("C_pumper::ground (GAME 0x47f830): {error:?}"),
                })?
        };
        if hit.is_some() {
            let loader = self.loader.as_mut().ok_or_else(missing_actors)?;
            loader
                .content
                .actors
                .world
                .state_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::ground write pos"))?
                .set_pos(pos);
        }
        Ok(hit)
    }

    /// Run `C_pumper::ground` (GAME `0x47f830`, RVA `0x7f830`) on a live
    /// session pumper actor against the session's `GameCollision` (`gifCollision`),
    /// excluding `pumper.colls[0..2]` via `DynSetNextCollOwnerMult` /
    /// `DynSetNextCollOwner`, and copying any hit position into `actor.position`.
    pub fn pumper_ground(&mut self, actor: ActorReferenceId) -> Result<Option<[f32; 3]>, String> {
        self.pumper_ground_typed(actor).map_err(String::from)
    }

    /// Typed variant of [`Self::pumper_game_init_in_session`].
    pub fn pumper_game_init_in_session_typed(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<PumperGameInitReport, ActorInitError> {
        use crate::actor_world::{
            debustize_frame, no_shadow_frame, predict_pumper_pump_time, pumper_dir_normalize,
            pumper_home_node, scene_cigarette_names, PUMPER_CIGARETTE_SPECS, PUMPER_ENUMF_ALL,
            PUMPER_TRACKS,
        };
        use crate::frame_callback::LS3D_CALLBACK_NOTE;
        use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
        use crate::frame_transform::{FrameKey, FrameKind, I3DLINK_UPDMATRIX};
        use crate::game_collision::{
            DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject,
            DYNCOLLF_DOG_PUMPER, DYNCOLLF_LOWER, DYNCOLLF_UPPER, DYNCOLL_OBB, DYNCOLL_SPHERE,
        };
        use crate::model_loading::ModelKey;
        use crate::native_transform::SQuat;
        use crate::pumper_actor::{
            ANIM_BREATH01A, ANIM_PUMPAR, ANIM_PUMPAR_HADICE, PUMPER_NOTIFY_CALLBACK_TOKEN,
            PUMPER_STATE_IDLE,
        };

        let actors_vanished = || ActorInitError::SessionGuard {
            detail: "mission actors vanished during actor GameInit".into(),
        };
        let invalid_actor = |context: &'static str| ActorInitError::InvalidActorReference {
            actor: u64::from(actor.identity()),
            context,
        };
        let guard = |detail: String| ActorInitError::SessionGuard { detail };

        let (id, actor_frame_ref, actor_frame) = {
            let loader = self
                .loader
                .as_ref()
                .ok_or_else(|| guard("mission actors vanished during C_pumper::GameInit".into()))?;
            let world = &loader.content.actors.world;
            let pumper = world
                .pumper(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?;
            let frame_ref = world
                .state(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit actor state"))?
                .frame
                .ok_or_else(|| guard("C_pumper::GameInit: no frame".into()))?;
            let frame = FrameKey(frame_ref.identity());
            if self.arena.lookup_reference(frame) != frame_ref || self.arena.frame(frame).is_err() {
                return Err(guard(format!(
                    "C_pumper::GameInit: actor frame {frame_ref:?} is not live"
                )));
            }
            (pumper.id, frame_ref, frame)
        };

        // 1. Hide scene-authored cigarette children under actor frame (`0x47caca..0x47cb8f`).
        for (slot, name) in scene_cigarette_names(id).iter().enumerate() {
            let found = find_child_frame(
                &self.arena,
                actor_frame,
                Some(name),
                PUMPER_ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| {
                guard(format!(
                    "C_pumper::GameInit FindChildFrame({}): {error:?}",
                    String::from_utf8_lossy(name)
                ))
            })?;
            if let Some(child) = found {
                self.arena.set_frame_on(child, 0).map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit scene cigarette SetOn(0): {error:?}"
                    ))
                })?;
            }
            self.loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                .cigarettes[slot] = None;
        }

        // 2. Create and open the four `FRAME_MODEL` cigarette frames (`0x47cb90..0x47d9c0`).
        let mut cigarettes_opened = 0u8;
        for (slot, spec) in PUMPER_CIGARETTE_SPECS.iter().enumerate() {
            let model = self
                .driver
                .create_model_frame(&mut self.arena, &self.resources, scene)
                .map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit CreateFrame(FRAME_MODEL) cigarette[{slot}]: {error:?}"
                    ))
                })?;
            let root = model.root();
            self.loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                .cigarettes[slot] = Some(root);
            let hr = self
                .caches
                .open_static_model(
                    &mut self.arena,
                    &self.installation,
                    model,
                    spec.model,
                    &mut self.cache_memory,
                )
                .map_err(|error| ActorInitError::MissingModel {
                    name: String::from_utf8_lossy(spec.model).into_owned(),
                    detail: format!(
                        "C_pumper::GameInit model_cache.Open({}): {error:?}",
                        String::from_utf8_lossy(spec.model)
                    ),
                })?;
            if hr == 0 {
                cigarettes_opened += 1;
                let hand = find_child_frame(
                    &self.arena,
                    actor_frame,
                    Some(spec.bone),
                    PUMPER_ENUMF_ALL,
                    MAX_LOOKUP_VISITS,
                )
                .map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit FindChildFrame({}): {error:?}",
                        String::from_utf8_lossy(spec.bone)
                    ))
                })?;
                self.arena.link_frame(root, hand, 0).map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit cigarette[{slot}] LinkTo: {error:?}"
                    ))
                })?;
                self.arena
                    .set_frame_position(root, spec.pos_bits.map(f32::from_bits))
                    .map_err(|error| {
                        guard(format!(
                            "C_pumper::GameInit cigarette[{slot}] SetPos: {error:?}"
                        ))
                    })?;
                self.arena
                    .graph
                    .assign_rotation(
                        root,
                        SQuat {
                            wxyz: spec.rot_wxyz_bits.map(f32::from_bits),
                        },
                    )
                    .map_err(|error| {
                        guard(format!(
                            "C_pumper::GameInit cigarette[{slot}] SetRot: {error:?}"
                        ))
                    })?;
                self.arena.update_frame(root).map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit cigarette[{slot}] Update: {error:?}"
                    ))
                })?;
            } else {
                self.arena.release(root).map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit cigarette[{slot}] Release: {error:?}"
                    ))
                })?;
                self.loader
                    .as_mut()
                    .ok_or_else(actors_vanished)?
                    .content
                    .actors
                    .world
                    .pumper_mut(actor)
                    .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                    .cigarettes[slot] = None;
            }
        }
        // Native turns them off in order cigaro (0), xcigaro (2), cigaro_box (1), xcigaro_box (3).
        for slot in [0usize, 2, 1, 3] {
            let cig = self
                .loader
                .as_ref()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                .cigarettes[slot];
            if let Some(frame) = cig {
                self.arena.set_frame_on(frame, 0).map_err(|error| {
                    guard(format!(
                        "C_pumper::GameInit cigarette[{slot}] SetOn(0): {error:?}"
                    ))
                })?;
            }
        }

        // 3. Hose `_pumpa_hadice%i` (`0x47d9c0..0x47dd2e`).
        let mut hose_initialized = false;
        let hose_name = format!("_pumpa_hadice{id}");
        let hose = self
            .arena
            .scene_find_frame(
                scene,
                Some(hose_name.as_bytes()),
                PUMPER_ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| {
                guard(format!(
                    "C_pumper::GameInit FindFrame({hose_name}): {error:?}"
                ))
            })?;
        if let Some(hose) = hose {
            let kind = self
                .arena
                .state(hose)
                .map_err(|error| guard(format!("C_pumper::GameInit hose GetType: {error:?}")))?
                .kind;
            if kind == FrameKind::Model {
                hose_initialized = true;
                self.loader
                    .as_mut()
                    .ok_or_else(actors_vanished)?
                    .content
                    .actors
                    .world
                    .pumper_mut(actor)
                    .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                    .hadice = Some(hose);
                let parent = self
                    .arena
                    .links(hose)
                    .map_err(|error| {
                        guard(format!("C_pumper::GameInit hose GetParent: {error:?}"))
                    })?
                    .parent;
                if let Some(parent) = parent {
                    self.loader
                        .as_mut()
                        .ok_or_else(actors_vanished)?
                        .content
                        .actors
                        .world
                        .pumper_mut(actor)
                        .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                        .hadice_parent = Some(parent);
                    let primary = self
                        .arena
                        .scene_primary_sector(scene)
                        .map_err(|error| {
                            guard(format!("C_pumper::GameInit GetPrimarySector: {error:?}"))
                        })?
                        .frame();
                    self.arena
                        .link_frame(hose, Some(primary), I3DLINK_UPDMATRIX)
                        .map_err(|error| {
                            guard(format!("C_pumper::GameInit hose LinkTo: {error:?}"))
                        })?;
                    self.arena
                        .scene_set_frame_sector(scene, hose)
                        .map_err(|error| {
                            guard(format!("C_pumper::GameInit hose SetFrameSector: {error:?}"))
                        })?;
                }
                debustize_frame(&mut self.arena, Some(hose)).map_err(guard)?;
                no_shadow_frame(&mut self.arena, Some(hose)).map_err(guard)?;
                let hose_anim_idx = self.anim_index.get_anim_index(ANIM_PUMPAR_HADICE);
                if hose_anim_idx > -1 {
                    if let Some(name) =
                        crate::animation_catalog::original_anim_info_name(hose_anim_idx)
                    {
                        let set =
                            self.bind_model_animation_and_tick_zero_typed(ModelKey(hose), name)?;
                        self.loader
                            .as_mut()
                            .ok_or_else(actors_vanished)?
                            .content
                            .actors
                            .world
                            .pumper_mut(actor)
                            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                            .hadice_anim = set;
                    }
                }
                self.arena.set_frame_on(hose, 1).map_err(|error| {
                    guard(format!("C_pumper::GameInit hose SetOn(1): {error:?}"))
                })?;
            }
        }

        // 4. `C_actor::GameInit`, `state = PUMPER_STATE_IDLE (1)`, `anims.Init`, `SetAnim(0.0f)` (`0x47dd2f..0x47dd7c`).
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .base_game_init(&mut self.arena, scene, actor)
            .map_err(guard)?;
        let breath_idx = self.anim_index.get_anim_index(ANIM_BREATH01A) as u32;
        {
            let pumper = self
                .loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?;
            pumper.state = PUMPER_STATE_IDLE;
            pumper.anims.init_actor(actor, Some(actor_frame));
            pumper.anim = u32::MAX;
            pumper.next_anim = breath_idx;
            pumper.anim_once = true;
            pumper.anim_use_track = false;
        }
        self.pumper_set_anim_with_session_tracks(actor, 0.0)?;

        // 5. Primary sector `_pumpa%i` and `_pumpa_camera%i` (`0x47dd7d..0x47ddf1`).
        let primary = self
            .arena
            .scene_primary_sector(scene)
            .map_err(|error| guard(format!("C_pumper::GameInit GetPrimarySector: {error:?}")))?
            .frame();
        let pump_name = format!("_pumpa{id}");
        let pump_frame = find_child_frame(
            &self.arena,
            primary,
            Some(pump_name.as_bytes()),
            PUMPER_ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| {
            guard(format!(
                "C_pumper::GameInit FindChildFrame({pump_name}): {error:?}"
            ))
        })?;
        let camera_name = format!("_pumpa_camera{id}");
        let camera_frame = find_child_frame(
            &self.arena,
            primary,
            Some(camera_name.as_bytes()),
            PUMPER_ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| {
            guard(format!(
                "C_pumper::GameInit FindChildFrame({camera_name}): {error:?}"
            ))
        })?;
        {
            let pumper = self
                .loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?;
            pumper.pump_frame = pump_frame;
            pumper.camera_frame = camera_frame;
        }

        // 6. `ANIM_PUMPAR` `"notify"` note keys `0x2a`/`0x2b` -> `pump_time` (`0x47ddf2..0x47e0d1`).
        let mut pump_time = 1000u32;
        let pump_anim_idx = self.anim_index.get_anim_index(ANIM_PUMPAR);
        if pump_anim_idx > -1 {
            if let Some(name) = crate::animation_catalog::original_anim_info_name(pump_anim_idx) {
                let installation = &self.installation;
                let loading_anim = &mut self.ls3df_loading_anim;
                let host_pump = &mut self.host_message_pump;
                let created = self
                    .caches
                    .create_animation_set(
                        &mut self.arena,
                        name,
                        &mut self.cache_memory,
                        &mut |set, path| {
                            let path = std::str::from_utf8(path).map_err(|_| {
                                "animation path outside the ASCII admission".to_string()
                            })?;
                            crate::animation_set_store::open_animation_set_from_installation(
                                set,
                                path,
                                0,
                                installation,
                                loading_anim,
                                host_pump,
                            )
                        },
                    )
                    .map_err(|error| ActorInitError::AnimationBind {
                        slot: 0,
                        detail: format!(
                            "C_pumper::GameInit anim_cache.Create({}): {error:?}",
                            String::from_utf8_lossy(name)
                        ),
                    })?;
                if let Some(set_key) = created.set {
                    let read_res = self
                        .arena
                        .animation_sets()
                        .get(set_key)
                        .map(predict_pumper_pump_time)
                        .map_err(|error| ActorInitError::AnimationBind {
                            slot: 0,
                            detail: format!("C_pumper::GameInit ANIM_PUMPAR get: {error:?}"),
                        });
                    let release_res = self
                        .arena
                        .animation_sets_mut()
                        .release(set_key)
                        .map(|_| ())
                        .map_err(|error| ActorInitError::AnimationBind {
                            slot: 0,
                            detail: format!("C_pumper::GameInit ANIM_PUMPAR Release: {error:?}"),
                        });
                    let (_, _, computed) = read_res?;
                    release_res?;
                    pump_time = computed;
                }
            }
        }
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .pump_time = pump_time;

        // 7. Web path home node & initial `pos`/`dir` (`0x47e0d2..0x47e30c`).
        let home_node_id = self
            .loader
            .as_ref()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .home_node_id;
        let home =
            pumper_home_node(self.navigation.web_path().as_ref(), home_node_id).map_err(guard)?;
        let home_node_u32 = home.index as u32;
        let next_node_u32 = home.next.map(|(n, _)| u32::from(n));
        {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world;
            let pumper = world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?;
            pumper.last_node = Some(home_node_u32);
            if let Some((next_idx, next_pos)) = home.next {
                pumper.node = Some(u32::from(next_idx));
                let diff =
                    [0, 1, 2].map(|lane| native_precision::sub(next_pos[lane], home.pos[lane]));
                let dir = pumper_dir_normalize(diff);
                let state = world
                    .state_mut(actor)
                    .map_err(|_| invalid_actor("C_pumper::GameInit actor state"))?;
                state.set_pos(home.pos);
                state.set_dir(dir);
            }
        }

        // 8. Dynamic collisions `colls[0]` (sphere) & `colls[1]` (OBB) + `DynInsert` (`0x47e30d..0x47e5d2`).
        let bv = self
            .arena
            .hr_bound_volume(actor_frame)
            .map_err(|error| guard(format!("C_pumper::GameInit GetHRBoundVolume: {error:?}")))?;
        let world_mat = self
            .arena
            .world_matrix(actor_frame)
            .map_err(|error| guard(format!("C_pumper::GameInit GetMatrix: {error:?}")))?;
        let (inv_mat, _) = world_mat
            .inverse()
            .map_err(|error| guard(format!("C_pumper::GameInit inv_matrix.Invert: {error:?}")))?;
        let actor_pos = self
            .loader
            .as_ref()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .state(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit actor state"))?
            .pos();
        let half = [0, 1, 2].map(|lane| {
            native_precision::mul(
                native_precision::sub(bv.bbox[1][lane], bv.bbox[0][lane]),
                f32::from_bits(0x3f00_0000),
            )
        });
        let sphere0_pos = [0, 1, 2].map(|lane| native_precision::add(half[lane], bv.bbox[0][lane]));
        let k0 = DynamicCollisionKey::Actor { actor, slot: 0 };
        let k1 = DynamicCollisionKey::Actor { actor, slot: 1 };
        let mut c0 = DynamicCollisionObject::zeroed(k0);
        c0.kind = DYNCOLL_SPHERE;
        c0.frame = Some(actor_frame_ref);
        c0.owner = Some(actor);
        c0.sphere_radius = bv.radius;
        c0.flags = DYNCOLLF_DOG_PUMPER | DYNCOLLF_UPPER;
        c0.matrix = Some(DynamicCollisionMatrix::FrameWorld(actor_frame_ref));
        c0.inv_matrix = Some(DynamicCollisionMatrix::PumperInvMatrix(actor));
        c0.sphere_pos = sphere0_pos;

        let mut c1 = DynamicCollisionObject::zeroed(k1);
        c1.kind = DYNCOLL_OBB;
        c1.frame = Some(actor_frame_ref);
        c1.owner = Some(actor);
        c1.sphere_radius = bv.radius;
        c1.flags = DYNCOLLF_DOG_PUMPER | DYNCOLLF_LOWER;
        c1.bbox = bv.bbox;
        c1.matrix = Some(DynamicCollisionMatrix::FrameWorld(actor_frame_ref));
        c1.inv_matrix = Some(DynamicCollisionMatrix::PumperInvMatrix(actor));
        c1.sphere_pos = actor_pos;

        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .inv_matrix = inv_mat;
        self.collision
            .dyn_insert(&mut c0)
            .map_err(|error| guard(format!("C_pumper::GameInit DynInsert(colls[0]): {error:?}")))?;
        {
            let pumper = self
                .loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?;
            pumper.colls[0] = Some(k0);
            pumper.coll_objects[0] = Some(c0);
        }
        self.collision
            .dyn_insert(&mut c1)
            .map_err(|error| guard(format!("C_pumper::GameInit DynInsert(colls[1]): {error:?}")))?;
        {
            let pumper = self
                .loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?;
            pumper.colls[1] = Some(k1);
            pumper.coll_objects[1] = Some(c1);
        }

        // 9. `ground_timer.Reset(rnd(100) + 100)` (`0x47e5d3..0x47e5ed`).
        let ground_roll = self.game_inline.random_source().next_raw().ok_or_else(|| {
            guard("C_pumper::GameInit ground_timer: CRT random stream is gone".into())
        })?;
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .ground_timer
            .reset((ground_roll % 100) + 100);

        // 10. `notify` child `SetCallback(pumper_notify_callback, LS3D_CALLBACK_NOTE)` (`0x47e5ee..0x47e616`).
        let notify = find_child_frame(
            &self.arena,
            actor_frame,
            Some(b"notify"),
            PUMPER_ENUMF_ALL,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| {
            guard(format!(
                "C_pumper::GameInit FindChildFrame(notify): {error:?}"
            ))
        })?;
        if let Some(notify) = notify {
            self.arena
                .set_frame_callback(
                    notify,
                    Some(PUMPER_NOTIFY_CALLBACK_TOKEN),
                    LS3D_CALLBACK_NOTE,
                )
                .map_err(|error| {
                    guard(format!("C_pumper::GameInit notify SetCallback: {error:?}"))
                })?;
            self.loader
                .as_mut()
                .ok_or_else(actors_vanished)?
                .content
                .actors
                .world
                .pumper_mut(actor)
                .map_err(|_| invalid_actor("C_pumper::GameInit"))?
                .notify_frame = Some(notify);
        }

        // 11. `pumping = false`, `InitSounds()`, `wait_timer.Reset(rnd(2000) + 2000)` (`0x47e617..0x47e644`).
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .pumping = false;
        self.pumper_init_sounds_typed(actor)?;
        let wait_roll = self.game_inline.random_source().next_raw().ok_or_else(|| {
            guard("C_pumper::GameInit wait_timer: CRT random stream is gone".into())
        })?;
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .wait_timer
            .reset((wait_roll % 2000) + 2000);

        // 12. `LoadTrack` of `"turn1.tck"`, `"Nuda01.tck"`, `"Nuda02.tck"` (`0x47e645..0x47e65d`).
        {
            let installation = &self.installation;
            let mut open_track = |path: &str| {
                installation
                    .read_optional_original_path(path)
                    .map_err(|error| format!("{path}: {error:?}"))
            };
            for name in PUMPER_TRACKS {
                self.animation_tracks
                    .load_track(name, &mut open_track)
                    .map_err(|error| ActorInitError::AnimationBind {
                        slot: 0,
                        detail: format!(
                            "C_pumper::GameInit LoadTrack({}): {error}",
                            String::from_utf8_lossy(name)
                        ),
                    })?;
            }
        }

        // 13. `_pumpa_pumpa%i`, `DebustizeFrame(frame)`, `NoShadowFrame(frame)`, `particles = [-1; 3]`, `ground()` (`0x47e65e..0x47e6c1`).
        let pumpa_pumpa_name = format!("_pumpa_pumpa{id}");
        let pumpa_pumpa = self
            .arena
            .scene_find_frame(
                scene,
                Some(pumpa_pumpa_name.as_bytes()),
                PUMPER_ENUMF_ALL,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| {
                guard(format!(
                    "C_pumper::GameInit FindFrame({pumpa_pumpa_name}): {error:?}"
                ))
            })?;
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .pumpa_pumpa = pumpa_pumpa;
        debustize_frame(&mut self.arena, Some(actor_frame)).map_err(guard)?;
        no_shadow_frame(&mut self.arena, Some(actor_frame)).map_err(guard)?;
        self.loader
            .as_mut()
            .ok_or_else(actors_vanished)?
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper::GameInit"))?
            .particles = [-1, -1, -1];
        let ground_hit = self.pumper_ground_typed(actor)?;

        Ok(PumperGameInitReport {
            actor,
            id,
            cigarettes_opened,
            hose_initialized,
            pump_time,
            home_node: home_node_u32,
            next_node: next_node_u32,
            ground_hit,
        })
    }

    /// Run `C_pumper::GameInit` (GAME `0x47caa0`, RVA `0x7caa0`) in exact
    /// binary order over the session's live owners (see `pumper_game_init`
    /// module docs for the 13-step walk).
    pub fn pumper_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<PumperGameInitReport, String> {
        self.pumper_game_init_in_session_typed(scene, actor)
            .map_err(String::from)
    }

    /// Run `C_pumper::SetAnim` (`GAME 0x47f8e0`) against the session's owned
    /// `animation_tracks` vector (`GAME 0x63d2d8`).
    fn pumper_set_anim_with_session_tracks(
        &mut self,
        actor: ActorReferenceId,
        start: f32,
    ) -> Result<(), ActorInitError> {
        Self::pumper_set_anim_inner(
            &mut self.loader,
            &mut self.arena,
            &mut self.caches,
            &mut self.cache_memory,
            &self.installation,
            &mut self.ls3df_loading_anim,
            &mut self.host_message_pump,
            actor,
            start,
            &mut self.animation_tracks,
        )
    }

    /// Typed variant of [`Self::construct_sound_in_session`].
    pub fn construct_sound_in_session_typed(
        &mut self,
        sound: crate::frame_sound::SoundKey,
        id: u32,
    ) -> Result<bool, ActorInitError> {
        let random = self.game_inline.random_source();
        let mut backend = SessionSoundTableBackend {
            sound,
            arena: &mut self.arena,
            caches: &mut self.caches,
            cache_memory: &mut self.cache_memory,
            installation: &self.installation,
            random,
        };
        self.sound_table
            .construct_sound(id, &mut backend)
            .map_err(|error| ActorInitError::SoundInit {
                index: id,
                detail: format!("C_sound_table::ConstructSound({id}) (GAME 0x55f820): {error:?}"),
            })
    }

    /// Run `C_sound_table::ConstructSound(sound, id)` (GAME `0x55f820`) over
    /// the session's `sound_table`, `sound_cache`, `arena`, `audio`, and
    /// shared Game CRT random stream (`holdrand` GAME `0x63a200`).
    pub fn construct_sound_in_session(
        &mut self,
        sound: crate::frame_sound::SoundKey,
        id: u32,
    ) -> Result<bool, String> {
        self.construct_sound_in_session_typed(sound, id)
            .map_err(String::from)
    }

    /// Typed variant of [`Self::pumper_init_sounds`].
    pub fn pumper_init_sounds_typed(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), ActorInitError> {
        self.with_pumper_sound_backend(actor, |pumper, backend| pumper.init_sounds(backend))
    }

    /// Run `C_pumper::InitSounds` (GAME `0x480e20`) on a live session pumper
    /// actor, creating and constructing all 6 sound frames (`sound_ids[0..6]`)
    /// through `actor_sound_buffer`, `driver`, `sound_table`, `sound_cache`,
    /// `RuntimeAudio`, and the shared Game CRT random stream.
    pub fn pumper_init_sounds(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        self.pumper_init_sounds_typed(actor).map_err(String::from)
    }

    /// Typed variant of [`Self::pumper_init_sound`].
    pub fn pumper_init_sound_typed(
        &mut self,
        actor: ActorReferenceId,
        index: u32,
    ) -> Result<(), ActorInitError> {
        self.with_pumper_sound_backend(actor, |pumper, backend| pumper.init_sound(index, backend))
    }

    /// Run `C_pumper::InitSound(index)` (GAME `0x480e40`) on a live session
    /// pumper actor.
    pub fn pumper_init_sound(&mut self, actor: ActorReferenceId, index: u32) -> Result<(), String> {
        self.pumper_init_sound_typed(actor, index)
            .map_err(String::from)
    }

    /// Typed variant of [`Self::pumper_release_sounds`].
    pub fn pumper_release_sounds_typed(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), ActorInitError> {
        self.with_pumper_sound_backend(actor, |pumper, backend| pumper.release_sounds(backend))
    }

    /// Run `C_pumper::ReleaseSounds` (GAME `0x480f00`) on a live session
    /// pumper actor, moving each live `sounds[i]` into `C_mission::actor_sounds`
    /// (`FrmActBuff_StoreActorSound`, GAME `0x546830`) and clearing `sounds[i]`.
    pub fn pumper_release_sounds(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        self.pumper_release_sounds_typed(actor)
            .map_err(String::from)
    }

    fn with_pumper_sound_backend<R>(
        &mut self,
        actor: ActorReferenceId,
        f: impl FnOnce(
            &mut crate::pumper_actor::PumperState,
            &mut SessionPumperSoundBackend<'_>,
        ) -> Result<R, ActorInitError>,
    ) -> Result<R, ActorInitError> {
        let missing_actors = || ActorInitError::SessionGuard {
            detail: "mission actors unavailable".into(),
        };
        let invalid_actor = |context: &'static str| ActorInitError::InvalidActorReference {
            actor: u64::from(actor.identity()),
            context,
        };
        let scene = self
            .scene()
            .map_err(|error| ActorInitError::SessionGuard {
                detail: format!("mission Scene owner: {error:?}"),
            })?
            .ok_or_else(|| ActorInitError::SessionGuard {
                detail: "no mission Scene for C_pumper sound initialization".into(),
            })?;
        let actor_frame = {
            let loader = self.loader.as_ref().ok_or_else(missing_actors)?;
            let world = &loader.content.actors.world;
            world.pumper(actor).map_err(|_| invalid_actor("C_pumper"))?;
            let frame_ref = world
                .state(actor)
                .map_err(|_| invalid_actor("C_pumper actor state"))?
                .frame;
            match frame_ref {
                Some(reference) => {
                    let key = crate::frame_transform::FrameKey(reference.identity());
                    if self.arena.lookup_reference(key) != reference
                        || self.arena.frame(key).is_err()
                    {
                        return Err(ActorInitError::SessionGuard {
                            detail: format!("C_pumper frame {reference:?} is no longer live"),
                        });
                    }
                    Some(key)
                }
                None => None,
            }
        };
        let random = self.game_inline.random_source();
        let loader = self.loader.as_mut().ok_or_else(missing_actors)?;
        let pumper = loader
            .content
            .actors
            .world
            .pumper_mut(actor)
            .map_err(|_| invalid_actor("C_pumper"))?;
        let mut backend = SessionPumperSoundBackend {
            actor,
            actor_frame,
            scene,
            arena: &mut self.arena,
            driver: &mut self.driver,
            resources: &self.resources,
            caches: &mut self.caches,
            cache_memory: &mut self.cache_memory,
            installation: &self.installation,
            sound_table: &mut self.sound_table,
            actor_sound_buffer: &mut self.actor_sound_buffer,
            random,
        };
        f(pumper, &mut backend)
    }
}

/// Live session implementation of
/// [`crate::indexed_sound_manager::SessionSoundConstructBackend`] connecting
/// `C_sound_table::ConstructSound` (GAME `0x55f820`) directly to the session's
/// `sound_cache`, `RuntimeAudio`, `ModelArena`, `Installation`, and shared
/// `GameRandomSource`.
pub(super) struct SessionSoundTableBackend<'a> {
    pub(super) sound: crate::frame_sound::SoundKey,
    pub(super) arena: &'a mut crate::model_loading::ModelArena,
    pub(super) caches: &'a mut crate::mission_resources::MissionCaches,
    pub(super) cache_memory: &'a mut crate::mission_resources::CpuMissionCacheMemory,
    pub(super) installation: &'a lhr_assets::Installation,
    pub(super) random: crate::game_housekeeping::GameRandomSource,
}

impl SessionSoundTableBackend<'_> {
    fn audio_and_id(
        &self,
    ) -> Result<
        (
            crate::runtime_audio::RuntimeAudio,
            crate::runtime_audio::SoundId,
        ),
        ActorInitError,
    > {
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("sound host backend: {error:?}"),
            })?
            .audio
            .clone();
        let id = self
            .arena
            .sound(self.sound)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("sound frame: {error:?}"),
            })?
            .audio_id()
            .clone();
        Ok((audio, id))
    }
}

impl crate::indexed_sound_manager::SessionSoundConstructBackend for SessionSoundTableBackend<'_> {
    type Error = ActorInitError;

    fn rnd(&mut self, limit: u32) -> Result<u32, ActorInitError> {
        if limit < 1 {
            return Ok(0);
        }
        let raw = self
            .random
            .next_raw()
            .ok_or_else(|| ActorInitError::SoundInit {
                index: 0,
                detail: "the game's CRT random stream is gone".to_string(),
            })?;
        Ok(raw % limit)
    }

    fn open_sound(&mut self, name: &[u8]) -> Result<bool, ActorInitError> {
        if name.is_empty() {
            return Ok(false);
        }
        let hr = self
            .caches
            .open_static_sound(
                self.arena,
                self.installation,
                self.sound,
                name,
                self.cache_memory,
            )
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!(
                    "sound_cache.Open({}) (GAME 0x408d90): {error:?}",
                    String::from_utf8_lossy(name)
                ),
            })?;
        Ok(hr == 0)
    }

    fn set_sound_type(&mut self, sound_type: u32) -> Result<(), ActorInitError> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_kind_from_record(&id, sound_type)
            .map_err(|error| ActorInitError::SoundInit {
                index: sound_type,
                detail: format!("I3D_sound::SetSoundType({sound_type}): {error}"),
            })
    }

    fn set_range(&mut self, range: [f32; 4]) -> Result<(), ActorInitError> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_range(&id, range)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::SetRange: {error}"),
            })
    }

    fn set_cone(&mut self, cone: [f32; 2]) -> Result<(), ActorInitError> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_cone(&id, cone)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::SetCone: {error}"),
            })
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), ActorInitError> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_volume(&id, volume)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::SetVolume: {error}"),
            })
    }

    fn set_out_volume(&mut self, out_volume: f32) -> Result<(), ActorInitError> {
        let (audio, id) = self.audio_and_id()?;
        audio
            .set_sound_outside_volume(&id, out_volume)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::SetOutVol: {error}"),
            })
    }
}

/// Live session implementation of [`crate::pumper_actor::PumperSoundBackend`].
struct SessionPumperSoundBackend<'a> {
    actor: ActorReferenceId,
    actor_frame: Option<crate::frame_transform::FrameKey>,
    scene: crate::scene_ownership::SceneKey,
    arena: &'a mut crate::model_loading::ModelArena,
    driver: &'a mut crate::driver_scene::DriverSceneOwner,
    resources: &'a crate::scene_resources::SceneResources,
    caches: &'a mut crate::mission_resources::MissionCaches,
    cache_memory: &'a mut crate::mission_resources::CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    sound_table: &'a mut crate::indexed_sound_manager::SoundTable,
    actor_sound_buffer: &'a mut Vec<SessionActorSoundEntry>,
    random: crate::game_housekeeping::GameRandomSource,
}

impl crate::pumper_actor::PumperSoundBackend for SessionPumperSoundBackend<'_> {
    type Error = ActorInitError;

    fn get_actor_sound(&mut self, number: i32) -> Option<crate::frame_sound::SoundKey> {
        for index in (0..self.actor_sound_buffer.len()).rev() {
            if self.actor_sound_buffer[index].actor == self.actor
                && self.actor_sound_buffer[index].number == number
            {
                return Some(self.actor_sound_buffer.swap_remove(index).sound);
            }
        }
        None
    }

    fn store_actor_sound(
        &mut self,
        number: i32,
        sound: crate::frame_sound::SoundKey,
    ) -> Result<(), ActorInitError> {
        if self
            .actor_sound_buffer
            .iter()
            .rev()
            .any(|entry| entry.actor == self.actor && entry.number == number)
        {
            return Err(ActorInitError::SoundInit {
                index: number.max(0) as u32,
                detail: format!(
                    "C_mission::FrmActBuff_StoreActorSound (GAME 0x546830): duplicate buffered sound for actor {:?} slot {number} would orphan a live sound frame",
                    self.actor
                ),
            });
        }
        self.actor_sound_buffer.push(SessionActorSoundEntry {
            actor: self.actor,
            number,
            sound,
        });
        Ok(())
    }

    fn create_sound_frame(
        &mut self,
    ) -> Result<Option<crate::frame_sound::SoundKey>, ActorInitError> {
        let sound = self
            .driver
            .create_sound_frame(self.arena, self.resources, self.scene)
            .map_err(|failure| {
                let mut detail = format!("CreateFrame(FRAME_SOUND): {:?}", failure.error);
                if let Some(frame) = failure.frame {
                    if let Err(error) = self.arena.release(frame.frame()) {
                        detail.push_str(&format!("; releasing its frame: {error:?}"));
                    }
                }
                ActorInitError::SoundInit { index: 0, detail }
            })?;
        Ok(Some(sound))
    }

    fn construct_sound(
        &mut self,
        sound: crate::frame_sound::SoundKey,
        id: u32,
    ) -> Result<bool, ActorInitError> {
        let mut table_backend = SessionSoundTableBackend {
            sound,
            arena: self.arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            random: self.random.clone(),
        };
        self.sound_table
            .construct_sound(id, &mut table_backend)
            .map_err(|error| ActorInitError::SoundInit {
                index: id,
                detail: format!("C_sound_table::ConstructSound({id}) (GAME 0x55f820): {error:?}"),
            })
    }

    fn release_sound_frame(
        &mut self,
        sound: crate::frame_sound::SoundKey,
    ) -> Result<(), ActorInitError> {
        self.arena
            .release(sound.frame())
            .map(|_| ())
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::Release: {error:?}"),
            })
    }

    fn set_sound_on(
        &mut self,
        sound: crate::frame_sound::SoundKey,
        on: bool,
    ) -> Result<(), ActorInitError> {
        self.arena
            .set_frame_on(sound.frame(), u32::from(on))
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_frame::SetOn({on}): {error:?}"),
            })?;
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("sound host backend: {error:?}"),
            })?
            .audio
            .clone();
        let id = self
            .arena
            .sound(sound)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("sound frame: {error:?}"),
            })?
            .audio_id()
            .clone();
        audio
            .set_sound_enabled(&id, on)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::SetOn({on}): {error}"),
            })
    }

    fn set_sound_loop(
        &mut self,
        sound: crate::frame_sound::SoundKey,
        looping: bool,
    ) -> Result<(), ActorInitError> {
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("sound host backend: {error:?}"),
            })?
            .audio
            .clone();
        let id = self
            .arena
            .sound(sound)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("sound frame: {error:?}"),
            })?
            .audio_id()
            .clone();
        audio
            .set_sound_looping(&id, looping)
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::SetLoop({looping}): {error}"),
            })
    }

    fn link_sound_to_actor(
        &mut self,
        sound: crate::frame_sound::SoundKey,
    ) -> Result<(), ActorInitError> {
        self.arena
            .link_frame(sound.frame(), self.actor_frame, 0)
            .map(|_| ())
            .map_err(|error| ActorInitError::SoundInit {
                index: 0,
                detail: format!("I3D_sound::LinkTo: {error:?}"),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_named_actor_vtables_are_owned_in_game_init_class() {
        let cases = [
            (ActorVtable::Base, "C_actor", ClassGameInit::Actor),
            (ActorVtable::Detector, "C_detector", ClassGameInit::Detector),
            (ActorVtable::Railway, "C_railway", ClassGameInit::Railway),
            (ActorVtable::Bridge, "C_bridge", ClassGameInit::Bridge),
            (ActorVtable::Door, "C_door", ClassGameInit::Door),
            (
                ActorVtable::TrafficCar,
                "C_traffic_car",
                ClassGameInit::TrafficCar,
            ),
            (ActorVtable::Pumper, "C_pumper", ClassGameInit::Pumper),
            (ActorVtable::BoxNew, "C_box_new", ClassGameInit::BoxNew),
            (
                ActorVtable::DynObject,
                "C_dyn_object",
                ClassGameInit::DynObject,
            ),
            (ActorVtable::Bottle, "C_bottle", ClassGameInit::Bottle),
            (ActorVtable::Dog, "C_dog", ClassGameInit::Dog),
            (ActorVtable::Airplane, "C_airplane", ClassGameInit::Airplane),
            (ActorVtable::Seagull, "C_seagull", ClassGameInit::Seagull),
            (ActorVtable::Turnout, "C_turnout", ClassGameInit::Turnout),
            (ActorVtable::Scatter, "C_scatter", ClassGameInit::Scatter),
            (ActorVtable::Wagon, "C_wagon", ClassGameInit::Wagon),
            (ActorVtable::Irenka, "C_irenka", ClassGameInit::Irenka),
            (
                ActorVtable::PublicPhysics,
                "C_public_physics",
                ClassGameInit::PublicPhysics,
            ),
            (ActorVtable::Human, "C_human", ClassGameInit::Human),
            (ActorVtable::Player, "C_player", ClassGameInit::Player),
            (ActorVtable::Entity, "C_entity", ClassGameInit::Entity),
            (ActorVtable::Car, "C_car", ClassGameInit::Car),
            (ActorVtable::CarEx, "C_car_ex", ClassGameInit::Car),
            (ActorVtable::Clock, "C_clock", ClassGameInit::Clock),
            (
                ActorVtable::ActorShot,
                "C_actor_shot",
                ClassGameInit::ActorShot,
            ),
            (
                ActorVtable::RailGenerator,
                "C_rail_generator",
                ClassGameInit::RailGenerator,
            ),
            (ActorVtable::Racecam, "C_racecam", ClassGameInit::Racecam),
            (
                ActorVtable::TrafficGenerator,
                "C_traffic_generator",
                ClassGameInit::TrafficGenerator,
            ),
            (ActorVtable::DonOcas, "C_don_ocas", ClassGameInit::DonOcas),
        ];
        for (vtable, expected_name, expected_class) in cases {
            let (name, owner) = game_init_class(vtable);
            assert_eq!(name, expected_name);
            assert_eq!(owner, Some(expected_class));
        }
        assert_eq!(
            game_init_class(ActorVtable::Opaque(0xdead)),
            ("vtable 0xdead".to_string(), None)
        );
    }

    #[test]
    fn permissive_original_actors_run_base_game_init_and_done_with_zero_leaks() {
        use crate::actor_frames::ModelActorFrames;
        use crate::actor_world::{
            ActorAllocationBackend, ActorCollectionBackend, ActorDeallocationBackend,
            ActorStorageId, ActorWorld, BaseActorSeed, SourceBacking,
            PERMISSIVE_ORIGINAL_ACTOR_KINDS,
        };
        use crate::model_loading::ModelArena;

        struct Backend {
            next: u32,
            freed: usize,
        }
        impl ActorAllocationBackend for Backend {
            fn allocate_actor(
                &mut self,
                bytes: u32,
            ) -> Result<Option<(u32, BaseActorSeed)>, String> {
                assert_eq!(bytes, 0x70);
                self.next += 1;
                Ok(Some((
                    self.next,
                    BaseActorSeed {
                        word_0e: 0,
                        actor_id: 0,
                        state_1c: 0,
                        bytes_21_5f: [0; 63],
                        bytes_64_65: [0; 2],
                        byte_67: 0,
                        release_frame: 0,
                        bytes_6d_6f: [0; 3],
                    },
                )))
            }
        }
        impl ActorCollectionBackend for Backend {
            fn allocate_collection(
                &mut self,
                _: &ActorWorld,
                _: ActorSource,
                _: u32,
            ) -> Result<ActorStorageId, String> {
                panic!("source preallocated")
            }
            fn free_collection(
                &mut self,
                _: &ActorWorld,
                _: ActorSource,
                _: Option<ActorStorageId>,
            ) -> Result<(), String> {
                panic!("source preallocated")
            }
        }
        impl ActorDeallocationBackend for Backend {
            fn free_actor(&mut self, _: &ActorWorld, _: u32) -> Result<(), String> {
                self.freed += 1;
                Ok(())
            }
        }

        let backing = SourceBacking {
            storage: Some(ActorStorageId(1)),
            capacity: 16,
        };
        let mut world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
        let mut arena = ModelArena::default();
        let audio = crate::runtime_audio::RuntimeAudio::default();
        arena
            .bind_host_sound_backend(crate::frame_sound::HostSoundBackend::new(1, &audio))
            .unwrap();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let primary_sector = arena.scene_primary_sector(scene).unwrap().frame();
        let mut collision = crate::game_collision::GameCollision::default();
        collision.install_dynamic_grid_for_test(crate::game_collision::DynamicCollisionGrid {
            min_x: -10.0,
            min_z: -10.0,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            width: 4,
            height: 4,
        });
        // Add rail1 / rail2 frames in scene so C_turnout::GameInit resolves & toggles them.
        let rail1 = arena
            .insert(
                crate::frame_transform::I3dFrameState::dummy(),
                Some(0),
                b"rail1".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.link_frame(rail1, Some(primary_sector), 0).unwrap();
        let rail2 = arena
            .insert(
                crate::frame_transform::I3dFrameState::dummy(),
                Some(0),
                b"rail2".to_vec(),
                Vec::new(),
                None,
            )
            .unwrap();
        arena.link_frame(rail2, Some(primary_sector), 0).unwrap();
        let baseline_frames = arena.live_frame_count();
        let mut backend = Backend { next: 0, freed: 0 };
        let mut act_state_changed = false;
        let expected = [
            (
                9u32,
                ActorVtable::DynObject,
                "C_dyn_object",
                ClassGameInit::DynObject,
            ),
            (10, ActorVtable::Bottle, "C_bottle", ClassGameInit::Bottle),
            (21, ActorVtable::Dog, "C_dog", ClassGameInit::Dog),
            (
                22,
                ActorVtable::Airplane,
                "C_airplane",
                ClassGameInit::Airplane,
            ),
            (
                23,
                ActorVtable::Seagull,
                "C_seagull",
                ClassGameInit::Seagull,
            ),
            (
                24,
                ActorVtable::Turnout,
                "C_turnout",
                ClassGameInit::Turnout,
            ),
            (
                29,
                ActorVtable::Scatter,
                "C_scatter",
                ClassGameInit::Scatter,
            ),
            (30, ActorVtable::Wagon, "C_wagon", ClassGameInit::Wagon),
            (31, ActorVtable::Irenka, "C_irenka", ClassGameInit::Irenka),
            (
                32,
                ActorVtable::PublicPhysics,
                "C_public_physics",
                ClassGameInit::PublicPhysics,
            ),
        ];
        let mut actors = Vec::new();
        let mut extra_frames = Vec::new();
        for &(kind, expected_vtable, expected_name, expected_class) in &expected {
            let actor = world.create_actor(kind, &mut backend).unwrap().unwrap();
            let model = arena.create_model().unwrap();
            arena
                .link_frame(model.root(), Some(primary_sector), 0)
                .unwrap();
            if kind == 22 {
                let vrt1 = arena
                    .insert(
                        crate::frame_transform::I3dFrameState::dummy(),
                        Some(0),
                        b"vrt1".to_vec(),
                        Vec::new(),
                        None,
                    )
                    .unwrap();
                arena.link_frame(vrt1, Some(model.root()), 0).unwrap();
                extra_frames.push(vrt1);
                let on_vrt1 = arena
                    .insert(
                        crate::frame_transform::I3dFrameState::dummy(),
                        Some(0),
                        b"on_vrt1".to_vec(),
                        Vec::new(),
                        None,
                    )
                    .unwrap();
                arena.link_frame(on_vrt1, Some(model.root()), 0).unwrap();
                extra_frames.push(on_vrt1);
            } else if kind == 30 {
                let wheel = arena
                    .insert(
                        crate::frame_transform::I3dFrameState::dummy(),
                        Some(0),
                        b"vag.Kolo_LP".to_vec(),
                        Vec::new(),
                        None,
                    )
                    .unwrap();
                arena.link_frame(wheel, Some(model.root()), 0).unwrap();
                extra_frames.push(wheel);
            }
            let frame_ref = arena.lookup_reference(model.root());
            {
                let mut frames = ModelActorFrames::borrow(&mut arena, true);
                assert!(world.init(actor, Some(frame_ref), &mut frames).unwrap());
            }
            let state = world.state(actor).unwrap();
            assert_eq!(state.vtable, expected_vtable);
            assert_eq!(
                game_init_class(state.vtable),
                (expected_name.to_string(), Some(expected_class))
            );
            assert_eq!(state.actor_type(), kind);
            world.base_game_init_admission(&arena, actor).unwrap();
            match kind {
                9 => {
                    world.dyn_object_mut(actor).unwrap().density = 0.0;
                    world
                        .dyn_object_game_init(&mut arena, scene, actor)
                        .unwrap();
                    let d = world.dyn_object(actor).unwrap();
                    assert_eq!(d.density, 1.0);
                    assert!(!d.awake);
                }
                10 => {
                    world
                        .bottle_game_init(&mut arena, scene, actor, Some(&mut act_state_changed))
                        .unwrap();
                    assert_eq!(
                        world.state(actor).unwrap().act_state(),
                        crate::actor_world::ACTSTATE_INACTIVE
                    );
                    assert_eq!(world.bottle(actor).unwrap().bounce, 0.4);
                }
                21 => {
                    world.dog_game_init(&mut arena, scene, actor).unwrap();
                    let dog = world.dog(actor).unwrap();
                    assert_eq!(dog.energy, dog.max_energy);
                    assert_eq!(dog.state, crate::dog_actor::DogState::Idle);
                }
                22 => {
                    world.airplane_game_init(&mut arena, scene, actor).unwrap();
                    let plane = world.airplane(actor).unwrap();
                    assert_eq!(plane.vrt_frames.len(), 1);
                    assert_eq!(plane.on_vrt_frames.len(), 1);
                    assert!(plane.show_vrt);
                    assert!(!plane.show_on_vrt);
                }
                23 => {
                    world.seagull_game_init(&mut arena, scene, actor).unwrap();
                    assert!(world.state(actor).unwrap().is_unknown65());
                }
                24 => {
                    world.turnout_game_init(&mut arena, scene, actor).unwrap();
                    let t = world.turnout(actor).unwrap();
                    assert_eq!(t.rail1_frame, Some(rail1));
                    assert_eq!(t.rail2_frame, Some(rail2));
                    assert!(arena.graph.frame_is_on(rail1).unwrap());
                    assert!(!arena.graph.frame_is_on(rail2).unwrap());
                }
                29 => {
                    world.scatter_game_init(&mut arena, scene, actor).unwrap();
                    assert!(world.state(actor).unwrap().is_unknown65());
                }
                30 => {
                    world.wagon_game_init(&mut arena, scene, actor).unwrap();
                    let wagon = world.wagon(actor).unwrap();
                    assert_eq!(wagon.wheel_frames.len(), 1);
                    assert_eq!(wagon.deactivate_count, 2);
                }
                31 => {
                    world.irenka_game_init(&mut arena, scene, actor).unwrap();
                    assert!(world.state(actor).unwrap().is_unknown65());
                }
                32 => {
                    world
                        .public_physics_game_init_admission(&arena, actor)
                        .unwrap();
                    let mut create_sound = |arena: &mut ModelArena| {
                        arena
                            .create_owned_sound_frame()
                            .map_err(|e| format!("{e:?}"))
                    };
                    world
                        .init_temporary_box(
                            &mut arena,
                            scene,
                            actor,
                            crate::ph_thing_state::ThingBox {
                                weight: 1.0,
                                velocity: [0.0; 3],
                                friction: 0.45,
                            },
                            None,
                            &mut collision,
                            &mut create_sound,
                            &mut act_state_changed,
                        )
                        .unwrap();
                    assert!(world.state(actor).unwrap().is_unknown65());
                }
                _ => unreachable!(),
            }
            assert!(world.state(actor).unwrap().alive());
            actors.push((kind, actor, model));
        }

        for (kind, actor, model) in actors.into_iter().rev() {
            if kind == 32 {
                world
                    .public_physics_game_done(actor, &mut arena, &mut collision)
                    .unwrap();
                let mut frames = ModelActorFrames::borrow(&mut arena, true);
                world
                    .delete_public_physics(actor, &mut frames, &mut backend)
                    .unwrap();
            } else {
                assert!(world
                    .derived_scene_actor_game_done(&mut arena, actor)
                    .unwrap());
                let mut frames = ModelActorFrames::borrow(&mut arena, true);
                match kind {
                    9 => world
                        .delete_dyn_object(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    10 => world
                        .delete_bottle(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    21 => world
                        .delete_dog(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    22 => world
                        .delete_airplane(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    23 => world
                        .delete_seagull(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    24 => world
                        .delete_turnout(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    29 => world
                        .delete_scatter(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    30 => world
                        .delete_wagon(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    31 => world
                        .delete_irenka(actor, 1, &mut frames, &mut backend)
                        .unwrap(),
                    _ => unreachable!(),
                }
            }
            arena.destroy_model(model).unwrap();
        }
        for extra in extra_frames {
            arena.release(extra).unwrap();
        }
        assert!(arena.graph.frame_is_on(rail1).unwrap());
        assert!(arena.graph.frame_is_on(rail2).unwrap());
        collision.game_done().unwrap();
        assert_eq!(world.actor_count, 0);
        assert_eq!(backend.freed, PERMISSIVE_ORIGINAL_ACTOR_KINDS.len());
        assert_eq!(arena.live_actor_data_record_count(), 0);
        assert_eq!(arena.live_frame_count(), baseline_frames);
        assert_eq!(audio.live_sound_count().unwrap(), 0);
    }

    #[test]
    fn actor_init_error_variants_display_and_kept_active_actors_typed() {
        let variants = [
            (
                ActorInitError::InvalidActorReference {
                    actor: 42,
                    context: "C_pumper::ground",
                },
                "C_pumper::ground: invalid actor reference 42",
            ),
            (
                ActorInitError::MissingModel {
                    name: "lodriver.i3d".into(),
                    detail: "mission actor 0: C_bridge::GameInit model_cache.Open(lodriver.i3d): missing".into(),
                },
                "mission actor 0: C_bridge::GameInit model_cache.Open(lodriver.i3d): missing",
            ),
            (
                ActorInitError::AnimationBind {
                    slot: 0,
                    detail: "C_pumper::SetAnim: missing track".into(),
                },
                "C_pumper::SetAnim: missing track",
            ),
            (
                ActorInitError::SoundInit {
                    index: 30,
                    detail: "C_sound_table::ConstructSound(30) (GAME 0x55f820): UnsupportedSoundType(3)".into(),
                },
                "C_sound_table::ConstructSound(30) (GAME 0x55f820): UnsupportedSoundType(3)",
            ),
            (
                ActorInitError::GroundProbe {
                    detail: "C_pumper::ground (GAME 0x47f830): level incoherent".into(),
                },
                "C_pumper::ground (GAME 0x47f830): level incoherent",
            ),
            (
                ActorInitError::SessionGuard {
                    detail: "ActorsGameInit already entered; no replay".into(),
                },
                "ActorsGameInit already entered; no replay",
            ),
        ];
        for (err, expected) in variants {
            assert_eq!(err.to_string(), expected);
            assert_eq!(String::from(err.clone()), expected);
            let as_std: &dyn std::error::Error = &err;
            assert_eq!(as_std.to_string(), expected);
        }

        let mut kept = MissionKeptActiveActors::default();
        let actor = ActorReferenceId::from_existing(7);
        assert_eq!(kept.is_active_actor_typed(actor), Ok(false));
        kept.push_for_test(actor);
        let err = kept.is_active_actor_typed(actor).unwrap_err();
        assert!(matches!(err, ActorInitError::SessionGuard { .. }));
        assert!(err
            .to_string()
            .contains("C_mission kept-active list (+0xbc) holds 1 actors"));
        assert_eq!(kept.is_active_actor(actor), Err(err.to_string()));
    }
}
