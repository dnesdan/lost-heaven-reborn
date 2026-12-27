//! Player special actions published by BoxPlacementRecompile and DestSetOU.
//! The existing host E selector supplies a live entry from C_using_object.
#![forbid(unsafe_code)]

use super::*;
use crate::frame_lookup::find_child_frame;
use crate::human_actor::{
    box_carry_invalid_actions, box_pickup_anim_pairs, box_pickup_latch_reset,
    box_put_down_anim_bases, box_put_down_latch_reset, fucking_box_entry_gate, HumanGameInitValue,
    HumanState, GAMEITEM_COLT_1911, GAMEITEM_COLT_DETECTIVE, GAMEITEM_SAWED_OFF, GAMEITEM_SHOTGUN,
    GAMEITEM_SW_MAGNUM, GAMEITEM_SW_MP, GAMEITEM_THOMPSON,
};
use crate::indicators::INDF_THIEF;
use crate::native_transform::SQuat;
use crate::player_actor::{IndicatorAimedContext, PlayerState};

#[path = "drop.rs"]
mod drop;

impl MissionLoadSession {
    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1449-1459. Pickup removes
    // the placement only after the human accepts the frame. Delivery moves
    // it first, while the player still owns the carried frame.
    pub(in crate::mission_load_session) fn use_box_action(
        &mut self,
        player: ActorReferenceId,
        object: UsingObjectId,
    ) -> Result<(), String> {
        if self.game_lists.interrupted_box_action.is_some() {
            return Err("interrupted box action cannot be replayed".into());
        }
        let action = self.box_action(object).ok_or("expired box action")?;
        if self
            .using_object
            .invalid_items()
            .contains(&(action.item.ammo_loaded as u32))
        {
            return Err("box action is disabled".into());
        }
        if self.game_inline.get_player() != Some(player) {
            return Err("box action requires the current player".into());
        }
        let world = &self
            .loader
            .as_ref()
            .ok_or("missing box world")?
            .content
            .actors
            .world;
        let controls = world.player(player).map_err(error)?;
        let human = world.human(player).map_err(error)?;
        if human.car().is_some()
            || controls.controls_locked()
            || world.state(player).map_err(error)?.get_dead()
        {
            return Err("box action requires an active on-foot player".into());
        }
        let taking = matches!(object, UsingObjectId::BoxPlacement(_));
        if !fucking_box_entry_gate(
            taking,
            human.carrying_box(),
            human.carrying_dead_body(),
            human.runtime.right_hand.is_some(),
        ) {
            return Err("box rejected by carrier".into());
        }
        let hand = human.runtime.right_hand.ok_or("missing carrier hand")?;
        let root = live_frame_key(
            &self.arena,
            world
                .state(player)
                .map_err(error)?
                .frame
                .ok_or("carrier frame missing")?,
        )?;
        check_hand(&self.arena, hand, root)?;
        match object {
            UsingObjectId::BoxPlacement(key) => {
                if !self.game_lists.boxes.contains(&key) {
                    return Err("unlisted pickup".into());
                }
                let frame = live_frame_key(&self.arena, key.frame())?;
                self.game_lists.interrupted_box_action = Some(object);
                let mut boxes = self.box_placements()?;
                let id = boxes.offer_drop(key)?;
                let human = boxes.world.human_mut(player).map_err(error)?;
                human.runtime.box_index = id;
                human.set_carried_box_frame(Some(key.frame()));
                boxes
                    .arena
                    .set_frame_position(frame, [0.0; 3])
                    .map_err(error)?;
                boxes
                    .arena
                    .set_frame_direction(frame, [0.0, 0.0, 1.0], 0.0)
                    .map_err(error)?;
                boxes.arena.update_frame(frame).map_err(error)?;
                boxes
                    .arena
                    .link_frame(frame, Some(hand), 0)
                    .map_err(error)?;
                self.change_box_carry(player, root, true)?;
                self.box_placements()?.remove_and_recompile(key)?;
            }
            UsingObjectId::BoxDestination(dest) => {
                let HumanCarriedFrame::Frame(frame) = human.carried_box() else {
                    return Err("unresolved carried box".into());
                };
                let carried = live_frame_key(&self.arena, frame)?;
                if self.arena.links(carried).map_err(error)?.parent != Some(hand) {
                    return Err("box no longer held by this player".into());
                }
                let index = self
                    .game_lists
                    .box_dests
                    .iter()
                    .rposition(|d| d.frame == dest && d.id == human.runtime.box_index)
                    .ok_or("expired delivery target")?;
                self.game_lists.interrupted_box_action = Some(object);
                let mut boxes = self.box_placements()?;
                boxes.put_down(frame, index)?;
                self.end_box_carry(player, root)?;
            }
            _ => return Err("foreign box action".into()),
        }
        self.game_lists.interrupted_box_action = None;
        Ok(())
    }

    // Both delivery and a physical drop retire the player's shared action.
    // NPCs never own the player's restrictions or destination.
    fn end_box_carry(&mut self, carrier: ActorReferenceId, root: FrameKey) -> Result<(), String> {
        let mut boxes = self.box_placements()?;
        let destination = if boxes.game.get_player() == Some(carrier) {
            boxes.set_destination(None)
        } else {
            Ok(())
        };
        boxes
            .world
            .human_mut(carrier)
            .map_err(error)?
            .set_carried_box_frame(None);
        destination.and(self.change_box_carry(carrier, root, false))
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:8510-8644. ChangeAnim
    // edits the same override list read by PersonAnim. An interrupted
    // handoff cannot replay the model transfer or release the clip twice.
    fn change_box_carry(
        &mut self,
        carrier: ActorReferenceId,
        root: FrameKey,
        taking: bool,
    ) -> Result<(), String> {
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("missing box world")?
            .content
            .actors
            .world;
        let human = world.human_mut(carrier).map_err(error)?;
        if taking {
            for (base, replacement) in box_pickup_anim_pairs() {
                human.change_anim(base.as_bytes(), replacement.as_bytes())?;
            }
        } else {
            for base in box_put_down_anim_bases() {
                human.change_anim(base.as_bytes(), b"")?;
            }
        }
        let visible = !taking && box_put_down_latch_reset().weapon_models_on;
        for model in [human.runtime.weapon_model, human.runtime.weapon_model2]
            .into_iter()
            .flatten()
        {
            self.arena.model(model).map_err(error)?;
            self.arena
                .set_frame_on(model.root(), u32::from(visible))
                .map_err(error)?;
        }
        if taking {
            let reset = box_pickup_latch_reset();
            human.runtime.throw_swung = reset.throw_swung;
            if let Some(hud) = &mut self.indicators {
                hud.set_flags(hud.show_flags() & !INDF_THIEF);
            }
            let machine = human
                .animation_machine
                .playback_mut()
                .ok_or("missing carrier animation machine")?;
            crate::animation_blending::del_extended_anim(machine, 4.0);
            reset_weapon_effects(&mut self.arena, human)?;
            human.set_reload_effects(reset.reload_effects);
            human.apply_do_aimed(false);
            human.set_fire_held(reset.fire_held);
        }
        let car = human.car();
        if self.game_inline.get_player() != Some(carrier) {
            return if car.is_none() {
                self.refresh_box_carrier_shadow(root)
            } else {
                Ok(())
            };
        }
        for id in box_carry_invalid_actions() {
            self.using_object.set_action_invalid(id, taking);
        }
        if let Some(hud) = &mut self.indicators {
            let human = world.human(carrier).map_err(error)?;
            let mut flags = hud.show_flags();
            let using_car = human
                .using_car()
                .map(|actor| world.actor_type_word(actor))
                .transpose()
                .map_err(error)?;
            PlayerState::indicator_set_aimed(
                &mut flags,
                IndicatorAimedContext {
                    weapon_kind: human.weapon_kind(),
                    camera_is_sniper: self.camera_runtime.mode()
                        == crate::game_camera_begin::CAMERA_CP_SNIPER,
                    carrying_box: human.carrying_box(),
                    carrying_dead_body: human.carrying_dead_body(),
                    car_is_car: car
                        .map(|actor| world.actor_type_word(actor))
                        .transpose()
                        .map_err(error)?
                        == Some(ACTOR_CAR),
                    seat: human.seat(),
                    using_car_is_car: using_car == Some(ACTOR_CAR),
                },
            );
            hud.set_flags(flags);
        }
        if car.is_none() {
            self.refresh_box_carrier_shadow(root)?;
        }
        Ok(())
    }
}

// Human hand slots are model-local FrameKeys. A recycled or foreign key
// must belong to this current actor's model before it can acquire a box.
fn check_hand(arena: &ModelArena, hand: FrameKey, root: FrameKey) -> Result<(), String> {
    let mut cursor = hand;
    for _ in 0..MAX_LOOKUP_VISITS {
        let Some(parent) = arena.links(cursor).map_err(error)?.parent else {
            return Err("box hand outside the carrier model".into());
        };
        if parent == root {
            return Ok(());
        }
        cursor = parent;
    }
    Err("cycle in carrier model".into())
}

// mafia-re 2a0d9f5 game/actors/C_human.cpp:10051-10108. The pickup
// clears the firing sequence and resets moving parts before releasing
// any magazine held in the other hand.
fn reset_weapon_effects(arena: &mut ModelArena, human: &mut HumanState) -> Result<(), String> {
    human.apply_reset_weapon_effects();
    let item = human.inventory().right_hand().item_id();
    let part = |arena: &ModelArena, name: &[u8]| {
        let model = human
            .runtime
            .weapon_model
            .ok_or("missing carrier weapon model")?;
        find_child_frame(arena, model.root(), Some(name), 0xffff, MAX_LOOKUP_VISITS).map_err(error)
    };
    let rotation = match item {
        GAMEITEM_COLT_DETECTIVE | GAMEITEM_SW_MAGNUM | GAMEITEM_SW_MP => {
            Some((b"cylinder".as_slice(), [0.0, 0.0, 1.0]))
        }
        GAMEITEM_SAWED_OFF => Some((b"hlavne".as_slice(), [1.0, 0.0, 0.0])),
        _ => None,
    };
    if let Some((name, axis)) = rotation {
        if let Some(frame) = part(arena, name)? {
            let q = SQuat::try_make_axis_angle(axis, 0.0).map_err(error)?;
            arena.graph.assign_rotation(frame, q).map_err(error)?;
            arena.update_frame(frame).map_err(error)?;
        }
    } else if matches!(i32::from(item), GAMEITEM_COLT_1911 | GAMEITEM_SHOTGUN) {
        let name = if i32::from(item) == GAMEITEM_SHOTGUN {
            b"foregrip".as_slice()
        } else {
            b"zaver1".as_slice()
        };
        if let Some(frame) = part(arena, name)? {
            arena.set_frame_position(frame, [0.0; 3]).map_err(error)?;
            arena.update_frame(frame).map_err(error)?;
        }
    }
    if item == GAMEITEM_THOMPSON || i32::from(item) == GAMEITEM_SHOTGUN {
        if let Some(clip) = part(arena, b"clip")? {
            arena.set_frame_on(clip, 1).map_err(error)?;
        }
    }
    human.runtime.effect_step = 0;
    human.runtime.effect_frame = None;
    human.runtime.pump_time = -1;
    let clip = match human.game_init_fields().hand_clip {
        HumanGameInitValue::Established(Some(id)) => {
            let frame = live_frame_key(arena, id)?;
            if human.runtime.hand_clip.is_some_and(|other| other != frame) {
                return Err("conflicting hand clip owners".into());
            }
            Some(frame)
        }
        _ => human.runtime.hand_clip,
    };
    if let Some(frame) = clip {
        // A runtime clip is a copy attached to the left hand (C_human.cpp:9870-9879).
        // Do not unlink an unrelated frame if that slot has been recycled.
        if arena.links(frame).map_err(error)?.parent != human.runtime.left_hand {
            return Err("hand clip outside the carrier model".into());
        }
        human.runtime.hand_clip = None;
        human.game_init_fields_mut().hand_clip = HumanGameInitValue::Established(None);
        arena.link_frame(frame, None, 0).map_err(error)?;
        arena.release(frame).map_err(error)?;
    }
    Ok(())
}
