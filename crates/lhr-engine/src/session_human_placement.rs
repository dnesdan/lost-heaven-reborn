//! Live human shadow and weapon updates shared by scripts, placement and gameplay.
#![forbid(unsafe_code)]

use super::*;
use crate::mission_load_session::mission_script_tick::presentation::PresentationOwners;
use crate::mission_load_session::script_objects::ObjectOwners;
use crate::original_program::ScriptPresentationWorld;
use crate::weapon_models::{WeaponBinding, WeaponModelFrame};

fn weapon_error(error: impl std::fmt::Debug) -> String {
    format!("ChangeWeaponModel: {error:?}")
}

impl WeaponBinding {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:5674-5684,5956-5973.
    // A seat transfer can change the holding hand without changing the item.
    fn matches_hand(
        &self,
        arena: &ModelArena,
        human: &HumanState,
        context: ChangeWeaponModelContext,
    ) -> bool {
        use crate::human_actor::{
            HUMAN_SEAT_NONE, WEAPON_KIND_PISTOL, WEAPON_KIND_RIFLE, WEAPON_KIND_SMG,
        };
        let Some(parent) = self.primary.parent else {
            return true;
        };
        let seated =
            human.seat() != HUMAN_SEAT_NONE && (context.car_is_car || context.using_car_is_car);
        let left = seated
            && match human.weapon_kind() {
                WEAPON_KIND_RIFLE | WEAPON_KIND_SMG => {
                    !context.seat_is_left && human.runtime.right_hand_target.is_some()
                }
                WEAPON_KIND_PISTOL if human.seat() == 0 => {
                    // A right-side driver keeps the existing grip on entry.
                    if !context.seat_is_left {
                        return true;
                    }
                    true
                }
                _ => false,
            };
        let hand = if left {
            human.runtime.left_hand
        } else {
            human.runtime.right_hand
        };
        hand.is_some_and(|key| arena.lookup_reference(key) == parent)
    }

    pub(in crate::mission_load_session) fn observe(
        arena: &ModelArena,
        actor: Option<ActorReferenceId>,
        carrier: FrameKey,
        model: ModelKey,
        secondary: Option<ModelKey>,
        item: u16,
    ) -> Result<Self, String> {
        let carrier_epoch = (arena.state(carrier).map_err(weapon_error)?.kind == FrameKind::Model)
            .then(|| arena.lifecycle_epoch(ModelKey(carrier)))
            .transpose()
            .map_err(weapon_error)?;
        let observe = |key: ModelKey| -> Result<WeaponModelFrame, String> {
            let parent = arena.links(key.root()).map_err(weapon_error)?.parent;
            Ok(WeaponModelFrame {
                root: arena.lookup_reference(key.root()),
                epoch: arena.lifecycle_epoch(key).map_err(weapon_error)?,
                parent: parent.map(|key| arena.lookup_reference(key)),
            })
        };
        Ok(Self {
            actor,
            carrier: arena.lookup_reference(carrier),
            carrier_epoch,
            primary: observe(model)?,
            secondary: secondary.map(observe).transpose()?,
            item,
        })
    }
}

impl SessionChangeWeaponModelBackend<'_> {
    // GameInit, scripted changes and gameplay all publish the actual
    // post-ChangeWeaponModel links, including an empty or unavailable hand.
    pub(super) fn change(
        &mut self,
        actor: ActorReferenceId,
        human: &mut HumanState,
        context: ChangeWeaponModelContext,
    ) -> Result<(), String> {
        let change = change_weapon_model(human, context, self)?;
        human.runtime.weapon_binding = human
            .runtime
            .weapon_model
            .map(|model| {
                WeaponBinding::observe(
                    self.arena,
                    Some(actor),
                    self.actor_frame,
                    model,
                    human.runtime.weapon_model2,
                    change.right_hand_item_index as u16,
                )
            })
            .transpose()?;
        Ok(())
    }
}

impl ModelArena {
    // A linked weapon is still a creator-owned model. Its parent is not
    // its frame-list owner. Never Close a scene model or the carrier itself.
    pub(super) fn check_weapon_owner(
        &self,
        actor: ActorReferenceId,
        carrier: Option<FrameKey>,
        human: &HumanState,
    ) -> Result<(), String> {
        let rig = &human.runtime;
        if rig.weapon_model.is_some() && rig.weapon_model == rig.weapon_model2 {
            return Err("ChangeWeaponModel aliased weapon roots".into());
        }
        for model in [rig.weapon_model, rig.weapon_model2].into_iter().flatten() {
            let root = self.frame(model.root()).map_err(weapon_error)?;
            if Some(root.key) == carrier || root.owner.is_some() {
                return Err("ChangeWeaponModel foreign model root".into());
            }
        }
        if let Some(binding) = rig.weapon_binding {
            let root = |model: ModelKey| self.lookup_reference(model.root());
            if binding.actor != Some(actor)
                || rig.weapon_model.map(root) != Some(binding.primary.root)
                || rig.weapon_model2.map(root) != binding.secondary.map(|model| model.root)
            {
                return Err("ChangeWeaponModel foreign weapon owner".into());
            }
        }
        Ok(())
    }

    pub(in crate::mission_load_session) fn set_rider_weapons_on(
        &mut self,
        actor: ActorReferenceId,
        carrier: Option<FrameKey>,
        human: &HumanState,
        on: bool,
    ) -> Result<(), String> {
        self.check_weapon_owner(actor, carrier, human)?;
        for model in [human.runtime.weapon_model, human.runtime.weapon_model2]
            .into_iter()
            .flatten()
        {
            self.set_frame_on(model.root(), u32::from(on))
                .map_err(weapon_error)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:3374-3382. Search the
    // selected actor's current hierarchy, including after a rig replacement.
    pub(in crate::mission_load_session) fn weapon_hand(
        &self,
        frame: FrameKey,
        left: bool,
    ) -> Result<Option<FrameKey>, String> {
        let (socket, hand) = if left {
            (b"gun2", b"l_hand")
        } else {
            (b"gun1", b"r_hand")
        };
        for name in [socket.as_slice(), hand.as_slice()] {
            if let Some(key) =
                find_child_frame(self, frame, Some(name), ENUMF_ALL, MAX_LOOKUP_VISITS)
                    .map_err(weapon_error)?
            {
                return Ok(Some(key));
            }
        }
        Ok(None)
    }

    fn bind_weapon_hands(&mut self, frame: FrameKey, human: &mut HumanState) -> Result<(), String> {
        let rig = &mut human.runtime;
        rig.right_hand = self.weapon_hand(frame, false)?;
        rig.left_hand = self.weapon_hand(frame, true)?;
        for (target, hand) in [
            (rig.right_hand_target, rig.right_hand),
            (rig.left_hand_target, rig.left_hand),
        ] {
            if let Some(target) = target {
                if self.links(target).map_err(weapon_error)?.parent != hand {
                    self.link_frame(target, hand, 0).map_err(weapon_error)?;
                    self.update_frame(target).map_err(weapon_error)?;
                }
            }
        }
        Ok(())
    }
}

fn weapon_context(
    world: &ActorWorld,
    actor: ActorReferenceId,
    game: &GameInlineState,
    definitions: &GameDefinitionTables,
) -> Result<ChangeWeaponModelContext, String> {
    let human = world.human(actor).map_err(weapon_error)?;
    let is_car = |car| world.actor_type_word(car).ok() == Some(ACTOR_CAR);
    let car = human.car().filter(|&id| is_car(id));
    let using_car = human.using_car().filter(|&id| is_car(id));
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:5956-5973 and
    // game/vehicles/C_car.cpp:4545-4554. An occupied seat takes precedence.
    let seat_is_left = usize::try_from(human.seat()).ok().is_some_and(|seat| {
        [car, using_car]
            .into_iter()
            .flatten()
            .filter_map(|id| world.car(id).ok())
            .find(|car| seat < car.num_seats())
            .is_some_and(|car| !car.v_seat_pos(seat).is_some_and(|p| p[0] > 0.0))
    });
    Ok(ChangeWeaponModelContext {
        is_player: game.get_player() == Some(actor),
        is_entity: world.actor_type_word(actor).map_err(weapon_error)?
            == crate::human_actor::ACTOR_ENTITY,
        car_is_car: car.is_some(),
        using_car_is_car: using_car.is_some(),
        seat_is_left,
        is_night_mission: game.night_mission(),
        ff_human_effects: false,
        num_game_items: definitions.item_count(),
    })
}

impl ObjectOwners<'_> {
    pub(in crate::mission_load_session) fn restore_rider_shadow(
        &mut self,
        arena: &mut ModelArena,
        presentation: &mut PresentationOwners<'_>,
        scene: SceneKey,
        frame: FrameKey,
        rider: &mut HumanState,
    ) -> Result<(), String> {
        let mut owners = SessionHumanShadowOwners {
            arena,
            driver: presentation.driver,
            resources: presentation.resources,
            scene: Some(scene),
        };
        // A host seat transfer can leave an existing shadow registered.
        // Keep its owning handle when AddFrameForShadow detects a duplicate.
        let shadow = add_frame_for_shadow_live(
            self.game_lists,
            Some(frame),
            SHADOW_TYPE_HUMAN,
            SHADOW_TYPE_HUMAN,
            None,
            None,
            &mut owners,
        )?;
        rider.runtime.shadow_frame = shadow.or_else(|| {
            self.game_lists
                .live_shadow_items
                .iter()
                .rev()
                .find(|item| item.frame == frame)
                .map(|item| item.model)
        });
        Ok(())
    }

    pub(in crate::mission_load_session) fn sync_human_weapon_model(
        &mut self,
        mut view: ScriptPresentationWorld<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &GameInlineState,
        actor: ActorReferenceId,
        force: bool,
    ) -> Result<(), String> {
        let human = view.actors.human(actor).map_err(weapon_error)?;
        let Some(model) = human.runtime.weapon_model else {
            return Ok(());
        };
        let frame = view
            .actors
            .state(actor)
            .map_err(weapon_error)?
            .frame_id()
            .ok_or("ChangeWeaponModel missing actor frame")?;
        let key = FrameKey(frame.identity());
        if view.arena.lookup_reference(key) != frame || view.arena.frame(key).is_err() {
            return Err("ChangeWeaponModel stale actor frame".into());
        }
        view.arena.check_weapon_owner(actor, Some(key), human)?;
        // Use the effective table index, as ChangeWeaponModel does. A hand
        // retained across an unloaded table must cease publishing its mesh.
        let item = human
            .inventory()
            .get_weapon_in_right_hand(self.definitions.item_count()) as u16;
        let binding = WeaponBinding::observe(
            view.arena,
            Some(actor),
            key,
            model,
            human.runtime.weapon_model2,
            item,
        )?;
        // Replaying ChangeWeaponModel for a stable hand cancels aiming and reloading.
        if !force
            && human.runtime.weapon_binding == Some(binding)
            && view.arena.weapon_hand(key, false)? == human.runtime.right_hand
            && view.arena.weapon_hand(key, true)? == human.runtime.left_hand
            && binding.matches_hand(
                view.arena,
                human,
                weapon_context(view.actors, actor, game, self.definitions)?,
            )
        {
            return Ok(());
        }
        let scene = MissionLoadSession::resolve_scene_reference(view.arena, &Some(view.scene))
            .map_err(weapon_error)?
            .ok_or("ChangeWeaponModel missing scene")?;
        self.change_human_weapon_model(&mut view, presentation, game, None, actor, scene, key)
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session) fn restore_rider_weapon(
        &mut self,
        view: &mut ScriptPresentationWorld<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &GameInlineState,
        indicators: Option<&mut IndicatorsState>,
        actor: ActorReferenceId,
        scene: SceneKey,
        actor_frame: FrameKey,
    ) -> Result<(), String> {
        // mafia-re 2a0d9f5 game/actors/C_human.cpp:5735-5742. Both
        // vehicle latches are already empty when ChangeWeaponModel runs.
        let rider = view.actors.human(actor).map_err(weapon_error)?;
        view.arena
            .check_weapon_owner(actor, Some(actor_frame), rider)?;
        self.change_human_weapon_model(
            view,
            presentation,
            game,
            indicators,
            actor,
            scene,
            actor_frame,
        )?;
        let human = view.actors.human(actor).map_err(weapon_error)?;
        view.arena
            .set_rider_weapons_on(actor, Some(actor_frame), human, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn change_human_weapon_model(
        &mut self,
        view: &mut ScriptPresentationWorld<'_>,
        presentation: &mut PresentationOwners<'_>,
        game: &GameInlineState,
        indicators: Option<&mut IndicatorsState>,
        actor: ActorReferenceId,
        scene: SceneKey,
        actor_frame: FrameKey,
    ) -> Result<(), String> {
        let context = weapon_context(view.actors, actor, game, self.definitions)?;
        let (human, player) = if context.is_player {
            let (human, player) = view
                .actors
                .human_and_player_mut(actor)
                .map_err(weapon_error)?;
            (human, Some(player))
        } else {
            let human = view.actors.human_mut(actor).map_err(weapon_error)?;
            (human, None)
        };
        if human.runtime.weapon_model.is_some() {
            view.arena.bind_weapon_hands(actor_frame, human)?;
        }
        let mut backend = SessionChangeWeaponModelBackend {
            arena: view.arena,
            driver: presentation.driver,
            resources: presentation.resources,
            scene,
            caches: presentation.caches,
            cache_memory: presentation.cache_memory,
            installation: presentation.installation,
            sound_table: presentation.sound_table,
            definition_tables: self.definitions,
            game_lists: self.game_lists,
            game_inline: game,
            indicators,
            player,
            actor_frame,
            carrying_box: human.carrying_box(),
            carrying_dead_body: human.carrying_dead_body(),
            car_is_car: context.car_is_car,
            using_car_is_car: context.using_car_is_car,
            seat: human.seat(),
        };
        backend.change(actor, human, context)
    }
}
