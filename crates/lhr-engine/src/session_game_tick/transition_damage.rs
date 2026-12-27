//! M45 host effects on a car carried by CHANGE_MISSION. Only the local
//! damage and gauges travel. Contacts, blast events and flying debris end
//! with their scene, and are never replayed against the arriving player.
#![forbid(unsafe_code)]

use super::*;
use crate::car_actor::CarriedEnergy;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::mission_load_session::game_tick) struct CarriedDamage {
    vitals: Vitals,
    condition: VehicleCondition,
    punctured: [bool; 4],
    dents: Vec<BinaryVehicleDent>,
    missing: Vec<MissingPart>,
    owned_wreck: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct MissingPart {
    // The local name omits the model's scene-specific label. Distinguish
    // equal names by their occurrence in the model, even after detachment.
    name: Vec<u8>,
    occurrence: usize,
    kind: Option<PartKind>,
}

fn part_name(arena: &ModelArena, mesh: FrameKey) -> &[u8] {
    trim_nul_and_local_name(actor_frame_name(arena, mesh))
}

impl CarriedDamage {
    pub(in crate::mission_load_session::game_tick) fn fuel(&self) -> f32 {
        self.vitals.fuel
    }
}

impl MissionLoadSession {
    pub(in crate::mission_load_session::game_tick) fn departing_car_damage(
        &self,
        actor: ActorReferenceId,
        frame: FrameKey,
        repair: bool,
    ) -> Result<CarriedDamage, String> {
        let gt = &self.gameplay_tick;
        let root = self.arena.lookup_reference(frame);
        let damage = &gt.vehicle_damage;
        let car = damage.vehicles.iter().find(|car| car.root == root);
        // A later command can put the player in another car. Only the
        // owner of the current gauge pair may read CombatState here.
        let mut vitals = if damage.driver == Some(root)
            || (damage.driver.is_none() && gt.in_car == Some(actor))
        {
            gt.gauges()
        } else {
            car.and_then(|car| car.parked).unwrap_or_default()
        };
        if repair {
            vitals.health = DEFAULT_CAR_HEALTH;
        }
        let mut saved = CarriedDamage {
            vitals,
            condition: VehicleCondition::Running,
            punctured: [false; 4],
            dents: Vec::new(),
            missing: Vec::new(),
            owned_wreck: false,
        };
        if repair {
            return Ok(saved);
        }
        if let Some(car) = car {
            saved.condition = car.condition;
            saved.dents.clone_from(&car.dents);
            saved.owned_wreck = car.wreck_actor == Some(actor);
        }
        saved.punctured = gt.punctured_wheels_for_car(frame);
        let model = self
            .arena
            .model(ModelKey(frame))
            .map_err(|e| format!("departing car model: {e:?}"))?;
        for (index, &mesh) in model.frames.iter().enumerate() {
            let kind = damage
                .detached
                .iter()
                .find(|part| part.root == root && self.arena.lookup_reference(mesh) == part.frame)
                .map(|part| part.kind);
            if kind.is_none()
                && !gt
                    .shattered_glass_frames
                    .iter()
                    .any(|&(glass, _)| glass == mesh)
            {
                continue;
            }
            let name = part_name(&self.arena, mesh);
            let occurrence = model.frames[..index]
                .iter()
                .filter(|&&other| part_name(&self.arena, other) == name)
                .count();
            saved.missing.push(MissingPart {
                name: name.to_vec(),
                occurrence,
                kind,
            });
        }
        Ok(saved)
    }

    pub(in crate::mission_load_session::game_tick) fn restore_car_damage(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameKey,
        damage: CarriedDamage,
        inherited: Option<&CarriedEnergy>,
    ) -> Result<(), String> {
        let root = self.arena.lookup_reference(frame);
        if self.gameplay_tick.vehicle_damage.driver != Some(root) {
            return Err("incoming car has no live gauge owner".into());
        }
        let engine_pos = self
            .engine_position(frame)
            .ok_or("incoming engine position unavailable")?;
        let gt = &mut self.gameplay_tick;
        gt.set_gauges(damage.vitals);
        let car = gt.vehicle_damage.register(root);
        car.condition = damage.condition;
        car.engine_pos = engine_pos;
        car.hit_actor = inherited.map(|_| actor);
        car.hit_pending = inherited.is_some_and(CarriedEnergy::has_pending_hit);
        car.wreck_actor = damage.owned_wreck.then_some(actor);
        if !damage.dents.is_empty() {
            let world = self
                .arena
                .world_matrix(frame)
                .map_err(|e| format!("incoming body pose: {e:?}"))?;
            for dent in &damage.dents {
                let inward = Vec3::from_array(world.transform_point(dent.local_inward))
                    - Vec3::from_array(world.transform_point([0.0; 3]));
                self.deform_car_body_meshes(
                    frame,
                    dent.local_point,
                    dent.local_inward,
                    world.transform_point(dent.local_point),
                    sanitize_direction(inward.to_array()),
                    true,
                    dent.intensity,
                    Some(dent.seed),
                );
            }
        }
        self.gameplay_tick.vehicle_damage.register(root).dents = damage.dents;
        for part in damage.missing {
            let model = self
                .arena
                .model(ModelKey(frame))
                .map_err(|e| format!("incoming car model: {e:?}"))?;
            let mesh = model
                .frames
                .iter()
                .copied()
                .filter(|&key| part_name(&self.arena, key) == part.name)
                .nth(part.occurrence)
                .ok_or("incoming car is missing a damaged model part")?;
            if let Some(kind) = part.kind {
                if self.part_kind(mesh) != Some(kind) || !self.detach_part(frame, mesh, kind, 0.0) {
                    return Err("could not restore detached car part".into());
                }
                if let Some(part) = self.gameplay_tick.vehicle_damage.detached.last_mut() {
                    part.age_ms = DEBRIS_LIFETIME_MS;
                }
            } else if self.is_vehicle_glass(mesh) {
                self.gameplay_tick.shattered_glass_frames.push((mesh, 1));
            } else {
                return Err("incoming car glass does not match".into());
            }
            self.arena
                .set_frame_on(mesh, 0)
                .map_err(|e| format!("hide damaged part: {e:?}"))?;
            self.arena
                .update_frame(mesh)
                .map_err(|e| format!("update damaged part: {e:?}"))?;
        }
        for (slot, flat) in damage.punctured.into_iter().enumerate() {
            if flat {
                self.gameplay_tick.set_wheel_punctured(frame, slot);
                self.tuck_punctured_wheel_slot_under_car(frame, slot);
            }
        }
        if self.gameplay_tick.vehicle_missing_wheel(frame) {
            // Reset1 cleared the contact bits. Publish detached wheels for
            // IsCarUsable now, before the next driving tick samples the road.
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("incoming wheel owner")?
                .content
                .actors
                .world;
            let (car, services) = world
                .car_and_services_mut(actor)
                .map_err(|e| format!("incoming wheels: {e:?}"))?;
            car.sample_host_wheels(services, &mut self.arena, |_| false)?;
        }
        if damage.condition == VehicleCondition::Wreck {
            self.mark_wreck_meshes(frame);
        }
        if damage.condition != VehicleCondition::Running {
            self.stop_disabled_vehicle(actor);
        }
        Ok(())
    }
}
