//! CHANGE_MISSION to the windowed session lifecycle.
//!
//! The PC keeps actors across Close/Open (mafia-re 2a0d9f5
//! game/mission/C_program.cpp:3791-3846 and game/Main.cpp:254).
//! Our installation, frame arena and actor world belong to one session. Carry
//! only values, construct fresh actors before GameInitStart, and restore seats
//! after ActorsGameInit. No source-session handles cross this boundary.
#![forbid(unsafe_code)]

use super::script_stacks::ScriptStacks;
use super::vehicle_spawn::BoundActor;
use super::*;
use crate::actor_world::ActorWorld;
use crate::game_housekeeping::GameInlineState;
use crate::human_actor::HumanProperties;
use crate::inventory_system::InventorySystem;
use crate::mission_actor_lists::MissionCounterState;
use crate::mission_content_loading::SetupActorKind;
use crate::native_transform::SMatrix;
use glam::{Mat4, Vec3};

#[path = "transition_car.rs"]
mod car;
use car::CarriedCar;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::mission_load_session) struct Request {
    target: String,
    entry: Option<String>,
    speed_kmh: f32,
}

fn name(raw: &[u8]) -> Result<String, String> {
    let name = std::str::from_utf8(trim_nul_bytes(raw))
        .map_err(|_| "unsupported encoding in mission name")?
        .trim();
    if name.is_empty()
        || name.contains(['/', '\\', ':', '\0'])
        || matches!(name, "." | "..")
        || name.chars().any(char::is_control)
    {
        return Err("invalid mission or entry name".into());
    }
    Ok(name.to_owned())
}

impl Request {
    pub(in crate::mission_load_session) fn new(
        mission: &[u8],
        entry: &[u8],
        speed_kmh: f32,
    ) -> Result<Self, String> {
        if !speed_kmh.is_finite() {
            return Err("non-finite mission entry speed".into());
        }
        Ok(Self {
            target: name(mission)?,
            entry: (!entry.is_empty()).then(|| name(entry)).transpose()?,
            speed_kmh,
        })
    }
}

/// Scene-local identities survive until the host transfers ownership. The
/// command fixes the pose now, but later commands can still mutate the actors.
/// mafia-re 2a0d9f5 game/mission/C_program.cpp:3791-3846.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PendingTransition {
    destination: MissionDestination,
    actors: Option<DepartingActors>,
}

#[derive(Clone, Debug, PartialEq)]
struct DepartingActors {
    player: ActorReferenceId,
    vehicle: Option<DepartingVehicle>,
    relative: Mat4,
    world_pose: Mat4,
}

/// Keep the player's seat claim with the car selected by CHANGE_MISSION.
/// A later command can move the player while the original car is retained.
/// mafia-re 2a0d9f5 game/mission/C_program.cpp:3804-3824, game/Main.cpp:424-434.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DepartingVehicle {
    id: ActorReferenceId,
    seat: i32,
    garage_slot: Option<(usize, u32)>,
}

impl DepartingVehicle {
    fn check_claim(&self, world: &ActorWorld, player: ActorReferenceId) -> Result<(), String> {
        let car = world
            .car(self.id)
            .map_err(|e| format!("departing car: {e:?}"))?;
        if self.seat < 0
            || self.seat as usize >= car.num_seats()
            || car.seat_owner(self.seat as usize) != Some(player)
        {
            return Err(format!("invalid departing seat claim {}", self.seat));
        }
        Ok(())
    }
}

/// Read-only destination for menus and UI. It is not a saved scene.
#[derive(Clone, Debug, PartialEq)]
pub struct MissionDestination {
    request: Request,
    number: i32,
}

impl MissionDestination {
    pub fn target(&self) -> &str {
        &self.request.target
    }
    pub fn entry(&self) -> Option<&str> {
        self.request.entry.as_deref()
    }
    pub fn mission_number(&self) -> i32 {
        self.number
    }
    pub fn speed_kmh(&self) -> f32 {
        self.request.speed_kmh
    }
}

/// Value-only handoff captured when the outgoing session is about to close.
#[derive(Clone, Debug, PartialEq)]
pub struct MissionTransition {
    destination: MissionDestination,
    carried: Option<CarriedActors>,
    stacks: ScriptStacks,
}

impl MissionTransition {
    pub fn target(&self) -> &str {
        self.destination.target()
    }
    pub fn entry(&self) -> Option<&str> {
        self.destination.entry()
    }
    pub fn mission_number(&self) -> i32 {
        self.destination.mission_number()
    }
    pub fn speed_kmh(&self) -> f32 {
        self.destination.speed_kmh()
    }
    pub(in crate::mission_load_session) fn garage_slot(&self) -> Option<(usize, u32)> {
        self.carried.as_ref()?.vehicle.as_ref()?.garage_slot
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Model {
    file: String,
    label: String,
}

#[derive(Clone, Debug, PartialEq)]
struct CarriedActors {
    player: Model,
    vehicle: Option<CarriedCar>,
    relative: Mat4,
    world_pose: Mat4,
    // InternMissionInit reuses the actual player after the new game's
    // Init. Preserve both property banks, including fractions of a life,
    // limb injuries and maxima that differ from a fresh C_player's.
    // mafia-re 2a0d9f5 game/Main.cpp:347-371,454-471.
    max_properties: HumanProperties,
    current_properties: HumanProperties,

    inventory: InventorySystem,
    weapons: LiveWeaponInventory,
}

fn live_frame(
    world: &ActorWorld,
    arena: &ModelArena,
    id: ActorReferenceId,
) -> Result<FrameKey, String> {
    let reference = world
        .state(id)
        .map_err(|e| format!("transition actor: {e:?}"))?
        .frame
        .ok_or("transition actor has no frame")?;
    let key = FrameKey(reference.identity());
    if arena.frame(key).is_err() || arena.lookup_reference(key) != reference {
        return Err("stale transition frame".into());
    }
    Ok(key)
}

fn model(arena: &ModelArena, frame: FrameKey) -> Result<Model, String> {
    let path = arena
        .model_file_name_or_empty(ModelKey(frame))
        .map_err(|e| format!("carried model: {e:?}"))?;
    let basename = path
        .rsplit(|c| matches!(c, b'/' | b'\\'))
        .next()
        .unwrap_or_default();
    let file = name(basename).map_err(|_| "no usable file name for carried model")?;
    let label =
        name(actor_frame_name(arena, frame)).map_err(|_| "no usable name for carried actor")?;
    Ok(Model { file, label })
}

/// Host f32 placement. I3D's row vectors are the columns for glam's
/// column-vector convention. Reject degenerate frames instead of publishing NaN.
fn matrix(arena: &mut ModelArena, frame: FrameKey) -> Result<Mat4, String> {
    let live = arena
        .world_matrix(frame)
        .map_err(|e| format!("entry matrix: {e:?}"))?;
    let m = Mat4::from_cols_array(&live.elements);
    if !m.is_finite() || m.determinant().abs() < f32::EPSILON {
        return Err("invalid transition frame transform".into());
    }
    Ok(m)
}

fn placed_pose(entry: Mat4, relative: Mat4) -> Result<Mat4, String> {
    let world = entry * relative;
    let pos = world.transform_point3(Vec3::ZERO);
    let forward = world
        .transform_vector3(Vec3::Z)
        .try_normalize()
        .ok_or("invalid entry direction")?;
    let right = world
        .transform_vector3(Vec3::Y)
        .cross(forward)
        .try_normalize()
        .ok_or("invalid entry up")?;
    if !pos.is_finite() {
        return Err("invalid entry position".into());
    }
    Ok(Mat4::from_cols(
        right.extend(0.0),
        forward.cross(right).extend(0.0),
        forward.extend(0.0),
        pos.extend(1.0),
    ))
}

impl GameplaySessionState {
    /// Only reached once ENDOFMISSION has finished waiting for the HUD.
    /// GameLoopSingle handles the result before ActiveNewMission, so even
    /// the garage must stop treating a previously selected car as outgoing.
    /// mafia-re 2a0d9f5 game/mission/C_program.cpp:4927-4958, game/Main.cpp:591-610.
    pub(in crate::mission_load_session) fn finish_script_mission(
        &mut self,
        game: &mut GameInlineState,
        passed: bool,
    ) {
        self.pending_transition = None;
        if passed {
            game.set_mission_end(1);
        }
        game.set_mission_passed(passed);
    }

    pub(in crate::mission_load_session) fn request_mission_change(
        &mut self,
        world: &ActorWorld,
        arena: &mut ModelArena,
        game: &mut GameInlineState,
        counters: &mut MissionCounterState,
        owner: Option<ActorReferenceId>,
        request: Request,
    ) -> Result<(), String> {
        // A later CHANGE_MISSION in this command block still advances the
        // script's mission number, but needs no actors for a cancelled move.
        if game.mission_end() != 0 {
            counters.keep_mission_number();
            self.pending_transition = None;
            return Ok(());
        }
        let actors = if let (Some(_), Some(player)) = (&request.entry, game.get_player()) {
            let human = world
                .human(player)
                .map_err(|e| format!("carried player: {e:?}"))?;
            let frame = live_frame(world, arena, player)?;
            let origin = live_frame(world, arena, owner.ok_or("entry needs a script actor")?)?;
            let vehicle = human.car().map(|id| DepartingVehicle {
                id,
                seat: human.seat(),
                garage_slot: None,
            });
            let primary = match vehicle {
                Some(car) => {
                    car.check_claim(world, player)?;
                    live_frame(world, arena, car.id)?
                }
                None => frame,
            };
            let world_pose = matrix(arena, primary)?;
            let relative = matrix(arena, origin)?.inverse() * world_pose;
            Some(DepartingActors {
                player,
                vehicle,
                relative,
                world_pose,
            })
        } else {
            None
        };
        game.set_mission_passed(true);
        counters.keep_mission_number();
        self.pending_transition = Some(Box::new(PendingTransition {
            actors,
            destination: MissionDestination {
                request,
                number: counters.get_mission_number(),
            },
        }));
        Ok(())
    }
}

/// Destination-only staging. Frame and actor references are allocated locally.
pub(in crate::mission_load_session) struct Arrival {
    transfer: MissionTransition,
    player: Option<BoundActor>,
    vehicle: Option<BoundActor>,
}

impl Arrival {
    pub(in crate::mission_load_session) fn garage_binding(
        &self,
    ) -> Option<(usize, u32, ActorReferenceId)> {
        let (index, car) = self.transfer.garage_slot()?;
        Some((index, car, self.vehicle.as_ref()?.id))
    }

    /// SetActive may run before PlayerSelect in the destination.
    pub(in crate::mission_load_session) fn police_player(&self) -> Option<ActorReferenceId> {
        self.player.as_ref().map(|player| player.id)
    }
}

// A negative request leaves the car's speed alone. Zero is an explicit stop.
// mafia-re 2a0d9f5 game/Main.cpp:490-503.
fn entry_speed(request_kmh: f32, current_mps: f32) -> f32 {
    if request_kmh < 0.0 {
        current_mps
    } else if request_kmh == 0.0 {
        0.0
    } else {
        request_kmh / 3.6
    }
}

impl MissionLoadSession {
    /// A refused mission or a dead campaign actor cannot be recovered by
    /// resetting the host's health and position. The VM owns its own actors,
    /// waits, timers, registers and exchanges with other scenes.
    pub fn campaign_failed(&self) -> bool {
        let gt = &self.gameplay_tick;
        self.mission_failure().is_some()
            || (gt.combat.game_over
                && !gt.championship.active
                && (gt.story_race()
                    || (!gt.autodrom_race.active
                        && !gt.campaign_chapter.active
                        && crate::campaign_missions::script_owns_chapter(&gt.active_mission_name))))
    }

    /// The player may also ask to repeat a damaged or lost story race
    /// before the script reaches the end-of-mission dialog.
    pub fn requires_scene_retry(&self) -> bool {
        self.campaign_failed()
            || (self.gameplay_tick.story_race() && self.gameplay_tick.race_retry_available())
    }

    /// A confirmed successful exit returns to the shell after garage choices.
    pub fn campaign_finished(&self) -> bool {
        self.game_inline.mission_end() == 1
            && self.game_inline.mission_passed()
            && self.garage_allows_transition()
            && !self.campaign_failed()
    }

    /// A script can request an immediate change. Death and race failure still
    /// take precedence over a request made earlier in the same frame.
    pub fn pending_mission_change(&self) -> Option<&MissionDestination> {
        let gt = &self.gameplay_tick;
        if !self.game_inline.mission_passed() || !self.garage_allows_transition() {
            return None;
        }
        if gt.combat.game_over
            || self.mission_failure().is_some()
            || self.game_inline.mission_end() != 0
            || gt.championship.active
            || (gt.autodrom_race.active && (!gt.autodrom_race.finished || !gt.autodrom_race.won))
        {
            return None;
        }
        gt.pending_transition
            .as_ref()
            .map(|pending| &pending.destination)
    }

    pub(in crate::mission_load_session) fn outgoing_garage_actor(
        &self,
    ) -> Option<ActorReferenceId> {
        if self.game_inline.mission_end() != 0 {
            return None;
        }
        self.gameplay_tick
            .pending_transition
            .as_ref()?
            .actors
            .as_ref()?
            .vehicle
            .map(|car| car.id)
    }

    pub(in crate::mission_load_session) fn carry_garage_slot(&mut self, index: usize, car: u32) {
        if let Some(vehicle) = self
            .gameplay_tick
            .pending_transition
            .as_mut()
            .and_then(|pending| pending.actors.as_mut())
            .and_then(|actors| actors.vehicle.as_mut())
        {
            vehicle.garage_slot = Some((index, car));
        }
    }

    /// Main takes the inventory immediately before Done/Close. In particular
    /// CHANGE_MISSION does not stop the rest of the current command block.
    /// mafia-re 2a0d9f5 game/Main.cpp:288-303,454-471.
    pub fn capture_mission_change(&self) -> Result<Option<MissionTransition>, String> {
        let Some(destination) = self.pending_mission_change() else {
            return Ok(None);
        };
        let gt = &self.gameplay_tick;
        let actors = gt
            .pending_transition
            .as_ref()
            .and_then(|p| p.actors.as_ref());
        let carried = if let Some(actors) = actors {
            let world = &self
                .loader
                .as_ref()
                .ok_or("missing departing world")?
                .content
                .actors
                .world;
            let human = world
                .human(actors.player)
                .map_err(|e| format!("departing player: {e:?}"))?;
            let frame = live_frame(world, &self.arena, actors.player)?;
            let vehicle = if let Some(mut car) = actors.vehicle {
                // Follow seat changes inside the retained car only. Once the
                // player leaves it, the old seat is normally unclaimed.
                if human.car() == Some(car.id) {
                    car.seat = human.seat();
                    car.check_claim(world, actors.player)?;
                }
                Some(CarriedCar::capture(
                    self,
                    world,
                    car,
                    destination.speed_kmh(),
                )?)
            } else {
                None
            };
            Some(CarriedActors {
                player: model(&self.arena, frame)?,
                vehicle,
                relative: actors.relative,
                world_pose: actors.world_pose,
                max_properties: human.properties().clone(),
                current_properties: human.current_properties().clone(),
                weapons: gt.weapons,
                inventory: human.inventory().system().clone_for_scene(),
            })
        } else {
            None
        };
        Ok(Some(MissionTransition {
            destination: destination.clone(),
            stacks: gt.script_stacks.for_scene(),
            carried,
        }))
    }

    pub fn stage_mission_change(
        &mut self,
        mission: &str,
        transfer: MissionTransition,
    ) -> Result<(), String> {
        if !mission.eq_ignore_ascii_case(transfer.target()) {
            return Err(format!(
                "requested scene {} does not match {mission}",
                transfer.target()
            ));
        }
        if self.incoming_change.is_some() {
            return Err("a scene change is already staged".into());
        }
        self.incoming_change = Some(Box::new(Arrival {
            transfer,
            player: None,
            vehicle: None,
        }));
        Ok(())
    }

    pub(in crate::mission_load_session) fn attach_incoming_actors(&mut self) -> Result<(), String> {
        let Some(mut arrival) = self.incoming_change.take() else {
            return Ok(());
        };
        // A script may push for a later mission even when there is no
        // physical player handoff. Its globals can pop before actor init.
        self.gameplay_tick.script_stacks = std::mem::take(&mut arrival.transfer.stacks);
        let transfer = &arrival.transfer;
        self.mission_counters
            .set_mission_number(transfer.mission_number());
        self.mission_counters.keep_mission_number();
        let Some(carried) = &transfer.carried else {
            return Ok(());
        };
        let name = transfer.entry().ok_or("carried actors need an entry")?;
        // mafia-re 2a0d9f5 game/Main.cpp:377-392: if the target scene has no
        // frame matching NewMission_ENTRY (e.g. MISE04-SALIERY -> mise04-mesto
        // "start"), keep the carried actor's departing world pose intact.
        let pose = if let Some(entry) = self.find_scene_frame_ci(name) {
            placed_pose(matrix(&mut self.arena, entry)?, carried.relative)?
        } else {
            carried.world_pose
        };
        if let Some(car) = &carried.vehicle {
            let mut model = car.model.clone();
            if self.find_scene_frame_ci(&model.label).is_some() {
                model.label.push('_');
            }
            arrival.vehicle = Some(self.bind_arrival(SetupActorKind::Car, &model, pose)?);
        }
        arrival.player = Some(self.bind_arrival(SetupActorKind::Player, &carried.player, pose)?);
        self.incoming_change = Some(arrival);
        Ok(())
    }

    fn bind_arrival(
        &mut self,
        kind: SetupActorKind,
        model: &Model,
        pose: Mat4,
    ) -> Result<BoundActor, String> {
        let existing = match kind {
            SetupActorKind::Car => None,
            SetupActorKind::Player => self.resolve_gameplay_player_actor(),
        };
        let bound = if let Some(id) = existing {
            // Some scene variants supply their own player. Reuse an identical
            // model only. Never let lookups select a second, unrelated player.
            let frame = self
                .resolve_live_actor_frame(id)
                .ok_or("scene player has no frame")?;
            let local = self::model(&self.arena, frame)?;
            if !local.file.eq_ignore_ascii_case(&model.file)
                || !local.label.eq_ignore_ascii_case(&model.label)
            {
                return Err("the scene player conflicts with the incoming model".into());
            }
            BoundActor { id, frame }
        } else {
            self.attach_gameplay_actor(
                kind,
                &model.file,
                &model.label,
                pose.w_axis.truncate().to_array(),
                pose.z_axis.truncate().to_array(),
            )?
        };
        self.arena
            .graph
            .set_frame_local_matrix(
                bound.frame,
                SMatrix {
                    elements: pose.to_cols_array(),
                },
            )
            .map_err(|e| format!("place incoming actor: {e:?}"))?;
        self.arena
            .update_frame(bound.frame)
            .map_err(|e| format!("update incoming actor: {e:?}"))?;
        Ok(bound)
    }

    /// The new scene owns the handles at this point. Only now are its seat,
    /// collision, camera and indicator owners ready for use. The carried
    /// inventory replaces the temporary one *after* Init, including any
    /// changes by global programs, then the hand model is refreshed.
    /// mafia-re 2a0d9f5 game/Main.cpp:347-371 (InternMissionInit).
    pub fn finish_incoming_transition(&mut self) -> Result<(), String> {
        let Some(arrival) = self.incoming_change.take() else {
            return self.refresh_player_inventory();
        };
        let Some(carried) = arrival.transfer.carried else {
            return self.refresh_player_inventory();
        };
        let player = arrival
            .player
            .ok_or("incoming player missing after GameInit")?;
        if self.game_inline.get_player() != Some(player.id) {
            return Err("GameInit selected a different player during the scene change".into());
        }
        self.ensure_initialized_from_scene()?;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("incoming scene has no world")?
            .content
            .actors
            .world;
        let human = world
            .human_mut(player.id)
            .map_err(|e| format!("incoming player: {e:?}"))?;
        human.properties = carried.max_properties;
        human.current_properties = carried.current_properties;
        *human.inventory_mut().system_mut() = carried.inventory;
        self.gameplay_tick.bind_player_inventory(player.id);
        self.gameplay_tick.weapons = carried.weapons;
        let (energy, maximum) = super::human_damage::live_energy(human)
            .ok_or("invalid player energy during scene handoff")?;
        super::human_damage::project_player_energy(
            &mut self.gameplay_tick.combat,
            self.indicators.as_mut(),
            energy,
            maximum,
        );
        if let Some(car) = carried.vehicle {
            car.restore(
                self,
                player.id,
                arrival
                    .vehicle
                    .ok_or("incoming vehicle missing after GameInit")?,
            )?;
        } else {
            let pos = self
                .arena
                .frame_world_position(player.frame)
                .map_err(|e| format!("incoming position: {e:?}"))?;
            self.game_inline.set_player_pos(pos);
            self.game_inline.set_player_speed(0.0);
        }
        self.refresh_player_inventory()?;
        self.update_gameplay_hud();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_inventory_arrival_replaces_the_temporary_hand_and_stale_shortcuts() {
        use super::super::player_inventory::tests::with_player;
        use crate::inventory_system::GameItem;

        with_player(|s| {
            let id = s.game_inline.get_player().unwrap();
            let frame = s.resolve_live_actor_frame(id).unwrap();
            let world = &mut s.loader.as_mut().unwrap().content.actors.world;
            world
                .human_mut(id)
                .unwrap()
                .inventory_mut()
                .set_right_hand(GameItem::new(6, 6, 0));
            s.refresh_player_inventory().unwrap();
            assert_eq!(s.gameplay_tick.weapon_visual.attached_item, Some(6));

            // The new world has bound its player and finished GameInit.
            // The old scene's shortcuts can predate the final script writes.
            let mut inventory = InventorySystem::new();
            let defs = s
                .definition_tables
                .weapon_catalog()
                .unwrap()
                .inventory_defs();
            for mut item in [
                GameItem::new(9, 3, 21),
                GameItem::new(16, 0, 0),
                GameItem::new(22, 0, 0),
            ] {
                assert!(inventory.insert(&mut item, false, defs));
            }
            let mut weapons = LiveWeaponInventory::default();
            weapons.select_and_draw(2);
            let human = s
                .loader
                .as_ref()
                .unwrap()
                .content
                .actors
                .world
                .human(id)
                .unwrap();
            // The fixture only opened a model. Simulate a living departure
            // with initialized property banks, like a completed GameInit.
            let mut max_properties = human.properties().clone();
            max_properties
                .set_component_bits(crate::human_actor::HUMAN_PROPERTY_ENERGY, 200f32.to_bits());
            let carried = CarriedActors {
                player: Model {
                    file: "player.i3d".into(),
                    label: "player".into(),
                },
                vehicle: None,
                relative: Mat4::IDENTITY,
                world_pose: Mat4::IDENTITY,
                current_properties: max_properties.clone(),
                max_properties,
                inventory,
                weapons,
            };
            s.incoming_change = Some(Box::new(Arrival {
                transfer: MissionTransition {
                    destination: MissionDestination {
                        request: Request::new(b"destination", b"entrance", 0.0).unwrap(),
                        number: 1,
                    },
                    carried: Some(carried),
                    stacks: ScriptStacks::default(),
                },
                player: Some(BoundActor { id, frame }),
                vehicle: None,
            }));
            s.finish_incoming_transition().unwrap();
            let gt = &s.gameplay_tick;
            assert_eq!(gt.weapon_visual.inventory_owner, Some(id));
            assert_eq!(gt.weapon_visual.attached_item, Some(9));
            assert_eq!(
                gt.weapons.inventory_items,
                [Some(9), None, None, None, None, None]
            );
            assert_eq!(gt.weapons.active_slot, 0);
            assert!(!gt.weapons.holstered);
            assert_eq!(s.indicators().unwrap().ammo(), (3, 21));

            s.tick_gameplay(
                16,
                &GameplayInputState {
                    fire_weapon: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let world = &s.loader().unwrap().content.actors.world;
            let inv = world.human(id).unwrap().inventory();
            assert_eq!(inv.right_hand(), &GameItem::new(9, 2, 21));
            assert_eq!(
                inv.items().iter().map(|item| item.id).collect::<Vec<_>>(),
                [16, 22]
            );
            assert_eq!(s.indicators().unwrap().ammo(), (2, 21));
        });
    }

    #[test]
    fn arrival_preserves_current_energy_and_limbs_independently_of_display_rounding() {
        use super::super::player_inventory::tests::with_player;
        use crate::human_actor::{HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R};

        with_player(|s| {
            let id = s.game_inline.get_player().unwrap();
            let frame = s.resolve_live_actor_frame(id).unwrap();
            let human = s
                .loader
                .as_ref()
                .unwrap()
                .content
                .actors
                .world
                .human(id)
                .unwrap();
            let mut max_properties = human.properties().clone();
            max_properties.set_component_bits(HUMAN_PROPERTY_ENERGY, 400f32.to_bits());
            max_properties.set_component_bits(HUMAN_PROPERTY_ENERGY_LEG_R, 40f32.to_bits());
            let mut current_properties = max_properties.clone();
            current_properties.set_component_bits(HUMAN_PROPERTY_ENERGY, 291.75f32.to_bits());
            current_properties.set_component_bits(HUMAN_PROPERTY_ENERGY_LEG_R, 12.5f32.to_bits());
            let carried = CarriedActors {
                player: Model {
                    file: "player.i3d".into(),
                    label: "player".into(),
                },
                vehicle: None,
                relative: Mat4::IDENTITY,
                world_pose: Mat4::IDENTITY,
                max_properties,
                current_properties,

                inventory: InventorySystem::new(),
                weapons: LiveWeaponInventory::default(),
            };
            s.incoming_change = Some(Box::new(Arrival {
                transfer: MissionTransition {
                    destination: MissionDestination {
                        request: Request::new(b"next", b"entrance", 0.0).unwrap(),
                        number: 1,
                    },
                    carried: Some(carried),
                    stacks: ScriptStacks::default(),
                },
                player: Some(BoundActor { id, frame }),
                vehicle: None,
            }));
            s.finish_incoming_transition().unwrap();
            let world = &s.loader.as_ref().unwrap().content.actors.world;
            let energy = world
                .human_property(id, HUMAN_PROPERTY_ENERGY)
                .unwrap()
                .unwrap();
            let leg = world
                .human_property(id, HUMAN_PROPERTY_ENERGY_LEG_R)
                .unwrap()
                .unwrap();
            assert_eq!((energy.current, energy.max), (291.75, 400.));
            assert_eq!((leg.current, leg.max), (12.5, 40.));
            assert_eq!(s.gameplay_tick.combat.player_health, 72);
            assert_eq!(s.indicators().unwrap().lives(), 72);
        });
    }

    #[test]
    fn handoff_keeps_the_requested_pose_but_reads_the_final_player_after_script_writes() {
        use super::super::player_inventory::tests::with_player;
        use crate::human_actor::HUMAN_PROPERTY_ENERGY;
        use crate::inventory_system::GameItem;

        with_player(|s| {
            let player = s.game_inline.get_player().unwrap();
            let scene = s.scene().unwrap().unwrap();
            let parent = s.arena.scene_primary_sector(scene).unwrap().frame();
            let model = s.arena.create_model().unwrap();
            let root = model.root();
            s.arena
                .finish_original_model_open(model, b"player.4ds")
                .unwrap();
            s.arena.set_frame_name(root, Some(b"player")).unwrap();
            s.arena.link_frame(root, Some(parent), 0).unwrap();
            s.arena.scene_add_frame(scene, root).unwrap();
            s.arena.release(root).unwrap();
            let world = &mut s.loader.as_mut().unwrap().content.actors.world;
            world.base_state_mut_for_test(player).frame = Some(s.arena.lookup_reference(root));
            let human = world.human_mut(player).unwrap();
            human
                .properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 400f32.to_bits());
            human
                .current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 400f32.to_bits());
            s.gameplay_tick
                .request_mission_change(
                    world,
                    &mut s.arena,
                    &mut s.game_inline,
                    &mut s.mission_counters,
                    Some(player),
                    Request::new(b"next", b"door", -1.0).unwrap(),
                )
                .unwrap();

            // Still in the originating command block. Combat has not yet
            // projected the new energy and the model has moved again.
            let human = world.human_mut(player).unwrap();
            human
                .current_properties
                .set_component_bits(HUMAN_PROPERTY_ENERGY, 200f32.to_bits());
            human
                .inventory_mut()
                .set_right_hand(GameItem::new(9, 2, 11));
            s.arena.set_frame_position(root, [5.0, 0.0, 0.0]).unwrap();
            s.arena.update_frame(root).unwrap();
            let transfer = s.capture_mission_change().unwrap().unwrap();
            let carried = transfer.carried.as_ref().unwrap();
            assert_eq!(carried.relative, Mat4::IDENTITY);
            assert_eq!(
                carried
                    .current_properties
                    .float_component(HUMAN_PROPERTY_ENERGY),
                200.0
            );
            assert_eq!(s.gameplay_tick.combat.player_health, 100);
            s.incoming_change = Some(Box::new(Arrival {
                transfer,
                player: Some(BoundActor {
                    id: player,
                    frame: root,
                }),
                vehicle: None,
            }));
            s.finish_incoming_transition().unwrap();
            assert_eq!(s.gameplay_tick.combat.player_health, 50);
            assert_eq!(s.indicators().unwrap().lives(), 50);
            assert_eq!(
                s.loader()
                    .unwrap()
                    .content
                    .actors
                    .world
                    .human(player)
                    .unwrap()
                    .inventory()
                    .right_hand(),
                &GameItem::new(9, 2, 11)
            );
        });
    }

    #[test]
    fn change_validates_destination_entry_and_speed() {
        let request = Request::new(b" Hotel ", b"from_city", -1.0).unwrap();
        assert_eq!(request.target, "Hotel");
        assert_eq!(request.entry.as_deref(), Some("from_city"));
        assert!(Request::new(b"FMV KONEC", b"", 0.0)
            .unwrap()
            .entry
            .is_none());
        for invalid in [
            "",
            ".",
            "..",
            "  ",
            "../x",
            "path\\x",
            "d:game",
            "hi\nthere",
        ] {
            assert!(Request::new(invalid.as_bytes(), b"", 0.0).is_err());
        }
        assert!(Request::new(b"Hotel", b"../x", 0.0).is_err());
        assert!(Request::new(b"Hotel", b"door", f32::NAN).is_err());
    }

    #[test]
    fn entry_speed_distinguishes_stop_inherit_and_override() {
        assert_eq!(entry_speed(-1.0, -2.0), -2.0);
        assert_eq!(entry_speed(0.0, 10.0), 0.0);
        assert_eq!(entry_speed(-0.0, 10.0).to_bits(), 0);
        assert_eq!(entry_speed(72.0, 8.0), 20.0);
    }

    #[test]
    fn entry_keeps_relative_position_and_rotates_both_axes() {
        let old = Mat4::from_translation(Vec3::new(50.0, 10.0, -40.0));
        let player = old * Mat4::from_translation(Vec3::Z * 3.0) * Mat4::from_rotation_x(0.2);
        let entry = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0))
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let actual = placed_pose(entry, old.inverse() * player).unwrap();
        assert!(actual
            .w_axis
            .truncate()
            .abs_diff_eq(Vec3::new(4.0, 2.0, 3.0), 1e-5));
        assert!(actual
            .z_axis
            .truncate()
            .abs_diff_eq(Vec3::new(0.2_f32.cos(), -0.2_f32.sin(), 0.0), 1e-5));
        assert!(actual
            .y_axis
            .truncate()
            .abs_diff_eq(Vec3::new(0.2_f32.sin(), 0.2_f32.cos(), 0.0), 1e-5));
        assert!(placed_pose(Mat4::ZERO, player).is_err());
    }
}
