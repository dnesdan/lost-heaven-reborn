//! Script placement of a seated human. This path exits before the regular
//! actor attachment guard and never runs the ordinary placement epilogue.
#![forbid(unsafe_code)]

use super::super::{
    ActionOwners, MissionLoadSession, ObjectOwners, PresentationOwners, ScriptObjectWorld,
};
use super::*;
use crate::human_actor::{HumanState, HUMAN_SEAT_NONE};
use crate::indicators::{
    IndicatorsState, INDF_CAR_DAMAGE, INDF_RADAR, INDF_SPEED_LIMITER, INDF_TACHOMETR,
};
use crate::model_loading::ModelKey;
use crate::player_actor::{IndicatorAimedContext, PlayerState};
use crate::police_state::PoliceGameInitState;

pub(in crate::mission_load_session::script_objects) struct CarExit {
    actor: ActorReferenceId,
    car: ActorReferenceId,
    target: FrameReferenceId,
}

// mafia-re 2a0d9f5 game/mission/C_program.cpp:4793-4804. Dispatch even
// for seat -1. Intern_FromCar itself returns early in that case.
pub(in crate::mission_load_session::script_objects) fn car_exit(
    world: &ActorWorld,
    actor: ActorReferenceId,
    target: FrameReferenceId,
) -> Result<Option<CarExit>, String> {
    if matches!(
        world.actor_type_word(actor).map_err(actor_error)?,
        ACTOR_PLAYER | ACTOR_ENTITY
    ) {
        if let Some(car) = world.human(actor).map_err(actor_error)?.car() {
            if world.actor_type_word(car).map_err(actor_error)? == ACTOR_CAR {
                return Ok(Some(CarExit { actor, car, target }));
            }
        }
    }
    Ok(None)
}

fn restore_animation(rider: &mut HumanState, arena: &mut ModelArena) -> Result<(), String> {
    if let Some(reference) = rider.animation_machine.model() {
        let model = ModelKey(live_frame(arena, reference)?);
        for slot in 0..8 {
            arena
                .stop_original_model_animation(model, slot)
                .map_err(|e| format!("Intern_FromCar StopAnims: {e:?}"))?;
        }
    }
    if let Some(machine) = rider.animation_machine.playback_mut() {
        crate::animation_blending::reset_machine(machine);
    }
    if rider.alive() {
        rider.apply_do_stop_anim();
    }
    HumanState::hide_legs_empty(false);
    Ok(())
}

impl ObjectOwners<'_> {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:5694-5752, GAME RVA
    // 0x17e500. Keep failed placement observable at its first bad owner:
    // the human's car latches clear before reading the destination, while
    // the vehicle releases its seat only after relinking the human.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::mission_load_session::script_objects) fn place_from_car(
        &mut self,
        object: ScriptObjectWorld<'_>,
        game: &mut GameInlineState,
        vehicles: &mut ScriptVehicleOwners<'_>,
        actions: &mut ActionOwners<'_>,
        presentation: &mut PresentationOwners<'_>,
        mut indicators: Option<&mut IndicatorsState>,
        police: &mut PoliceGameInitState,
        CarExit { actor, car, target }: CarExit,
    ) -> Result<(), String> {
        let mut view = object.view;
        let rider = view.actors.human_mut(actor).map_err(actor_error)?;
        let seat = rider.seat();
        if seat == HUMAN_SEAT_NONE {
            return Ok(());
        }
        let player = game.get_player() == Some(actor);
        if player {
            self.traffic_flags.clear_player_in_taxi();
            if rider.aimed() {
                rider.apply_do_aimed(false);
                view.actors
                    .player_mut(actor)
                    .map_err(actor_error)?
                    .runtime
                    .car_free_look = false;
                vehicles
                    .camera
                    .enable_free_look(view.arena, false, false)
                    .map_err(|e| format!("Intern_FromCar EnableFreeLook: {e:?}"))?;
            }
        }
        view.actors
            .human_mut(actor)
            .map_err(actor_error)?
            .apply_force_can_working();
        if seat == 0 {
            view.actors
                .car_mut(car)
                .map_err(actor_error)?
                .stop_placed_driver_engine(view.arena)?;
            if police.active() {
                police.apply_drive_car_for_human(actor.identity(), None);
            }
        }
        let rider = view.actors.human_mut(actor).map_err(actor_error)?;
        if !rider.apply_intern_from_car(true, true) {
            return Err("Intern_FromCar lost seat during exit".into());
        }
        let frame = copy_target(&mut view, actor, target, true)?;
        view.arena
            .update_frame(frame)
            .map_err(|e| format!("Intern_FromCar Update: {e:?}"))?;
        let scene = scene_key(view.arena, view.scene)?;
        let primary = view
            .arena
            .scene_primary_sector(scene)
            .map_err(|e| format!("Intern_FromCar primary sector: {e:?}"))?;
        view.arena
            .link_frame(frame, Some(primary.frame()), 0)
            .map_err(|e| format!("Intern_FromCar LinkTo: {e:?}"))?;
        if let Some(base) = view.actors.human(actor).map_err(actor_error)?.base_frame() {
            let key = live_frame(view.arena, base)?;
            let pos = world_position(view.arena, key)?;
            view.arena
                .set_frame_sector_pos(scene, frame, pos)
                .map_err(|e| format!("Intern_FromCar SetFrameSectorPos: {e:?}"))?;
        }
        if player {
            if let Some(hud) = indicators.as_deref_mut() {
                hud.remove_flags(
                    INDF_RADAR | INDF_TACHOMETR | INDF_SPEED_LIMITER | INDF_CAR_DAMAGE,
                );
                hud.radar_set_player_car(None);
            }
        }
        vehicles.free_placed_seat(&mut view, game, car, seat)?;
        actions.cancel_departed_move(view.actors, view.arena, vehicles, actor, car, seat)?;
        if view.actors.actor_type_word(actor).map_err(actor_error)? == ACTOR_ENTITY {
            view.actors
                .entity_mut(actor)
                .map_err(actor_error)?
                .game_init_state_mut()
                .script_passenger = None;
        }
        let rider = view.actors.human_mut(actor).map_err(actor_error)?;
        if self.initialized {
            vehicles.restore_rider_collisions(rider, view.arena)?;
            self.restore_rider_shadow(view.arena, presentation, scene, frame, rider)?;
        }
        if player {
            if let Some(hud) = indicators.as_deref_mut() {
                let mut flags = hud.show_flags();
                PlayerState::indicator_set_aimed(
                    &mut flags,
                    IndicatorAimedContext {
                        weapon_kind: rider.weapon_kind(),
                        camera_is_sniper: vehicles.camera.mode()
                            == crate::game_camera_begin::CAMERA_CP_SNIPER,
                        carrying_box: rider.carrying_box(),
                        carrying_dead_body: rider.carrying_dead_body(),
                        car_is_car: false,
                        seat: rider.seat(),
                        using_car_is_car: false,
                    },
                );
                hud.set_flags(flags);
            }
            vehicles.leave_placed_car(view.arena, game, rider.runtime.pos, rider.dir())?;
        }
        if let Some(first) = MissionLoadSession::restore_car_inventory(rider, self.definitions)? {
            let drops = ScriptObjectWorld {
                view: ScriptPresentationWorld {
                    actors: view.actors,
                    arena: view.arena,
                    scene: view.scene,
                },
                lists: object.lists,
                factory: object.factory,
            };
            self.drop_inventory_items(
                drops,
                vehicles,
                presentation,
                game,
                indicators.as_deref_mut(),
                actor,
                first,
            )?;
        }
        self.restore_rider_weapon(
            &mut view,
            presentation,
            game,
            indicators,
            actor,
            scene,
            frame,
        )?;
        restore_animation(
            view.actors.human_mut(actor).map_err(actor_error)?,
            view.arena,
        )
    }
}
