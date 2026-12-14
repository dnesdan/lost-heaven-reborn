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
//! first store, and an `ACTOR_CAR` refuses while `CalmVehicle` is unowned.
//! The actors share one CRT random stream and read each other's state, so a
//! partial or reordered run would not be the native one; an unowned
//! dependency refuses the whole step, which stays re-runnable.
use super::MissionLoadSession;
use crate::actor_world::{
    ActorSource, ActorVtable, BoxNewGameInitReport, DoorGameInitCall, DoorGameInitOwners,
    ACTSTATE_ACTIVE,
};
use crate::native_precision::{self, Pc24PrecisionState};
use crate::script_scheduler::ActorReferenceId;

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
    pub fn is_active_actor(&self, _actor: ActorReferenceId) -> Result<bool, String> {
        if self.actors.is_empty() {
            return Ok(false);
        }
        Err(self.unported())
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

/// Which class `GameInit` an actor's virtual call reaches, by its vtable,
/// with mafia-re's class names (the original names for these classes).
fn game_init_class(vtable: ActorVtable) -> (String, Option<ClassGameInit>) {
    let name = match vtable {
        // Only factory kind 1 (ACTOR_ACTOR, 0x70 bytes) has the base vtable;
        // its GameInit is C_actor::GameInit itself.
        ActorVtable::Base => return ("C_actor".into(), Some(ClassGameInit::Actor)),
        ActorVtable::Detector => return ("C_detector".into(), Some(ClassGameInit::Detector)),
        ActorVtable::Railway => "C_railway",
        ActorVtable::Bridge => "C_bridge",
        ActorVtable::Door => return ("C_door".into(), Some(ClassGameInit::Door)),
        ActorVtable::TrafficCar => "C_traffic_car",
        ActorVtable::Pumper => "C_pumper",
        ActorVtable::BoxNew => return ("C_box_new".into(), Some(ClassGameInit::BoxNew)),
        ActorVtable::Human => "C_human",
        ActorVtable::Player => "C_player",
        ActorVtable::Entity => "C_entity",
        ActorVtable::Car => "C_car",
        ActorVtable::CarEx => "C_car_ex",
        ActorVtable::Clock => "C_clock",
        ActorVtable::ActorShot => "C_actor_shot",
        ActorVtable::RailGenerator => "C_rail_generator",
        ActorVtable::Racecam => "C_racecam",
        ActorVtable::TrafficGenerator => "C_traffic_generator",
        ActorVtable::DonOcas => "C_don_ocas",
        ActorVtable::Opaque(tag) => return (format!("vtable {tag:#x}"), None),
    };
    (name.into(), None)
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
    /// GAME 0x439eb0 `C_door::GameInit`.
    Door,
}

/// One class in the preflight census: its count and first index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorClassCensus {
    pub class: String,
    pub count: usize,
    pub first: usize,
    pub owned: bool,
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
    /// `ActorsGameInit` without host presentation: a live loading screen
    /// stops at the first `_show_progress_` `Present`, as in `PlayerNavi`.
    pub fn actors_game_init_for_init(&mut self) -> Result<(), String> {
        self.actors_game_init_for_init_presented(&mut |_| {
            Err("GM_LoadProgress::Present (GAME 0x5e3d40) needs host presentation, which the unpresented Init has not".into())
        })
    }

    /// The actors' `GameInit` loop in `Init` order (see the module docs).
    ///
    /// Refused with no effect, and re-runnable: an unfinished `PlayerSelect`,
    /// no Scene, no mission actors (or content no longer admitting them), a
    /// non-empty kept-active list, a NULL actor slot (natively
    /// dereferenced), any actor whose class `GameInit` this session does
    /// not own (the error names the first and lists every class), an
    /// `ACTOR_CAR` (its `CalmVehicle` is unowned), and an owned actor its
    /// `GameInit` could not take (see
    /// [`crate::actor_world::ActorWorld::base_game_init_admission`],
    /// [`crate::actor_world::ActorWorld::detector_game_init_admission`] and
    /// [`crate::actor_world::ActorWorld::box_new_game_init_admission`]; a box
    /// also needs the bound host sound backend its `CreateFrame(FRAME_SOUND)`
    /// creates through and the Scene's primary sector).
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
        self.game_init_admission()?;
        if self.actors_game_init_entered {
            return Err("ActorsGameInit already entered; no replay".into());
        }
        if self.player_select.is_none() {
            return Err("ActorsGameInit requires the completed PlayerSelect span".into());
        }
        let scene = self
            .scene()
            .map_err(|error| format!("mission Scene owner: {error:?}"))?
            .ok_or("no mission Scene (act_mission->GetScene())")?;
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

    /// The census and every owned actor's admission, with no effect.
    fn actors_game_init_plan(
        &self,
        scene: crate::scene_ownership::SceneKey,
    ) -> Result<ActorsGameInitPlan, String> {
        let content = &self
            .loader
            .as_ref()
            .ok_or("mission actors (C_mission::GetActors) unavailable")?
            .content;
        if !content.admits_game_actors() {
            return Err("mission content is stopped or terminal".into());
        }
        if !self.kept_active_actors.actors().is_empty() {
            return Err(self.kept_active_actors.unported());
        }
        let world = &content.actors.world;
        let mut census: Vec<ActorClassCensus> = Vec::new();
        let mut owned_actors = Vec::new();
        for (index, slot) in world.source(ActorSource::Primary).iter().enumerate() {
            let actor = slot.ok_or_else(|| {
                format!("mission actor {index} is NULL (natively dereferenced by FrmActBuff_IsActiveActor's caller)")
            })?;
            let state = world
                .state(actor)
                .map_err(|error| format!("mission actor {index}: {error:?}"))?;
            let (vtable, actor_type) = (state.vtable, state.actor_type());
            let (class, owner) = game_init_class(vtable);
            match census.iter_mut().find(|entry| entry.class == class) {
                Some(entry) => entry.count += 1,
                None => census.push(ActorClassCensus {
                    class,
                    count: 1,
                    first: index,
                    owned: owner.is_some(),
                }),
            }
            if let Some(owner) = owner {
                owned_actors.push((index, actor, owner, actor_type));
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
                    .map(|entry| format!("{}\u{d7}{}@{}", entry.class, entry.count, entry.first))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let owned = census.iter().filter(|entry| entry.owned).collect();
            return Err(format!(
                "unowned GameInit for {} (first at actor {}); unowned {}; owned {}",
                first.class,
                first.first,
                list(unowned.clone()),
                list(owned)
            ));
        }
        for (index, actor, owner, actor_type) in owned_actors {
            // The loop calls CalmVehicle(20) after each ACTOR_CAR's GameInit
            // (0x5a1beb-0x5a1bf6); with no owner for it, such an actor would
            // stop the loop after effects, so it refuses here first.
            if actor_type == crate::actor_world::ACTOR_CAR {
                return Err(format!(
                    "mission actor {index} is an ACTOR_CAR: C_Vehicle::CalmVehicle (GAME 0x4ce960) is not owned"
                ));
            }
            match owner {
                ClassGameInit::Actor => world
                    .base_game_init_admission(&self.arena, actor)
                    .map_err(|error| format!("mission actor {index}: {error}"))?,
                ClassGameInit::Detector => {
                    world
                        .detector_game_init_admission(&self.arena, actor)
                        .map_err(|error| format!("mission actor {index}: {error}"))?
                }
                ClassGameInit::BoxNew => {
                    world
                        .box_new_game_init_admission(&self.arena, actor)
                        .map_err(|error| format!("mission actor {index}: {error}"))?;
                    self.arena.host_sound_backend().map_err(|error| {
                        format!("mission actor {index}: C_box_new::GameInit CreateFrame(FRAME_SOUND) needs the host sound backend: {error:?}")
                    })?;
                    self.arena.scene_primary_sector(scene).map_err(|error| {
                        format!("mission actor {index}: C_PhThing::GameInit GetPrimarySector: {error:?}")
                    })?;
                }
                ClassGameInit::Door => {
                    world
                        .door_game_init_admission(&self.arena, actor, self.game_inline.get_player())
                        .map_err(|error| format!("mission actor {index}: {error}"))?;
                    self.arena.scene_primary_sector(scene).map_err(|error| {
                        format!(
                            "mission actor {index}: C_door::GameInit GetPrimarySector: {error:?}"
                        )
                    })?;
                    self.arena.scene_omni_sector(scene).map_err(|error| {
                        format!("mission actor {index}: C_door::GameInit omni_sector: {error:?}")
                    })?;
                }
            }
        }
        Ok(ActorsGameInitPlan { census })
    }

    fn actors_game_init_effects(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        report: &mut ActorsGameInitReport,
        present: &mut dyn FnMut(
            crate::load_scene_callback::LoadingScreenFrame<'_>,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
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
                .ok_or("mission actors vanished during ActorsGameInit")?
                .content
                .actors
                .world;
            let actor = world.source(ActorSource::Primary)[index]
                .ok_or_else(|| format!("mission actor {index} is NULL"))?;
            let state = world
                .state(actor)
                .map_err(|error| format!("mission actor {index}: {error:?}"))?;
            let (vtable, actor_type) = (state.vtable, state.actor_type());
            if self.kept_active_actors.is_active_actor(actor)? {
                let world = &mut self.loader.as_mut().unwrap().content.actors.world;
                world
                    .set_actor_act_state(
                        actor,
                        ACTSTATE_ACTIVE,
                        Some(self.game_inline.act_state_changed_mut()),
                    )
                    .map_err(|error| format!("mission actor {index} SetActState: {error:?}"))?;
            } else {
                let (class, owner) = game_init_class(vtable);
                match owner {
                    Some(ClassGameInit::Actor) => self
                        .loader
                        .as_mut()
                        .ok_or("mission actors vanished during ActorsGameInit")?
                        .content
                        .actors
                        .world
                        .base_game_init(&mut self.arena, scene, actor)
                        .map_err(|error| format!("mission actor {index} {class}: {error}"))?,
                    Some(ClassGameInit::Detector) => self
                        .detector_game_init_in_session(scene, actor)
                        .map_err(|error| format!("mission actor {index} {class}: {error}"))?,
                    Some(ClassGameInit::BoxNew) => {
                        let chosen = self
                            .box_new_game_init_in_session(scene, actor)
                            .map_err(|error| format!("mission actor {index} {class}: {error}"))?;
                        report.box_inits.push((actor, chosen));
                    }
                    Some(ClassGameInit::Door) => self
                        .door_game_init_in_session(scene, actor, &mut report.door_inits)
                        .map_err(|error| format!("mission actor {index} {class}: {error}"))?,
                    None => {
                        return Err(format!(
                            "mission actor {index}: {class} GameInit is not owned (the list changed after the preflight)"
                        ))
                    }
                }
                report.game_inits.push((actor, class));
            }
            // Unreachable while the check above refuses every ACTOR_CAR;
            // kept so the loop's order stays the native one when car
            // GameInit and CalmVehicle gain owners.
            if actor_type == crate::actor_world::ACTOR_CAR {
                crate::vehicle_small_accessors::vehicle_calm_vehicle_unsupported(20).map_err(
                    |error| format!("mission actor {index} C_Vehicle::CalmVehicle(20): {error:?}"),
                )?;
            }
            count += 1;
            if count >= every {
                count = 0;
                let fraction =
                    native_precision::add(native_precision::mul(index as f32, step), 0.1);
                report.progress.push(fraction);
                self.show_progress_for_init(fraction, present)?;
            }
            index += 1;
        }
        Ok(())
    }

    /// `C_box_new::GameInit` (GAME 0x567650) over this session's actors,
    /// arena, collision owner (`gifCollision`), driver (`CreateFrame`) and
    /// `C_game` act-state flag. A sound-frame creation that fails after
    /// making its frame releases that frame before the error returns.
    fn box_new_game_init_in_session(
        &mut self,
        scene: crate::scene_ownership::SceneKey,
        actor: ActorReferenceId,
    ) -> Result<BoxNewGameInitReport, String> {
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
            .ok_or("mission actors vanished during ActorsGameInit")?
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
    ) -> Result<(), String> {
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
            .ok_or("mission actors vanished during ActorsGameInit")?
            .content
            .actors
            .world
            .door_game_init(&mut owners, actor, calls)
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
            .unwrap()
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

    fn primary_actor_count(&self) -> Result<usize, String> {
        Ok(self
            .loader
            .as_ref()
            .ok_or("mission actors (C_mission::GetActors) unavailable")?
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
