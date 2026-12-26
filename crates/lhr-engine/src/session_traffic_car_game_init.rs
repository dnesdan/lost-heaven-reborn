//! Session-level `C_traffic_car::GameInit` (`0x4b54a0`),
//! `C_traffic_car::GameDone` (`0x4b8010`), and leak-free host teardown
//! (`release_traffic_cars_host`).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/vehicles/C_trf_c.cpp`).

#![forbid(unsafe_code)]

use super::MissionLoadSession;
use crate::actor_world::{
    debustize_frame, get_frame_actor, no_shadow_frame, set_frame_actor, ActorSource, ActorVtable,
};
use crate::animation_catalog::original_anim_info_name;
use crate::animation_set_store::{open_animation_set_from_installation, AnimationSetKey};
use crate::frame_transform::{FrameKey, FrameKind};
use crate::mission_content_loading::SetupActorKind;
use crate::model_loading::ModelKey;
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::ActorReferenceId;
use crate::traffic_car_actor::driver::AiDriver;
use crate::traffic_car_actor::{
    compute_traffic_car_plan, select_valid_colors, TrafficCarBridge, TrafficCarElement,
    TrafficListSlot, TRAFFIC_CIVILMASK_MAFIA, TRAFFIC_MAX_CAR_COLORS, TRAFFIC_RADAR_CIVIL,
    TRAFFIC_RADAR_MAFIA, TRAFFIC_RADAR_POLICE,
};

/// `ANIM_AUTO_RIDIC_STATIV` (`0xf6`, `"AutoRidicStativ.i3d"`, `C_actor.h:755`).
const ANIM_AUTO_RIDIC_STATIV: u32 = 0xf6;
/// `ANIM_AUTO_SPOL_STATIV` (`0xf8`, `"AutoSpolStativ.i3d"`, `C_actor.h:757`).
const ANIM_AUTO_SPOL_STATIV: u32 = 0xf8;
/// `VEHINITF_NO_SLAIFS` (`C_Vehicle.h:357`).
const VEHINITF_NO_SLAIFS: u32 = 0x1;

/// Diagnostic summary of one `C_traffic_car::GameInit` (`0x4b54a0`) execution
/// on a live [`MissionLoadSession`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficCarGameInitSessionReport {
    pub actor: ActorReferenceId,
    pub name_entries: usize,
    pub planned_elems: usize,
    pub pool_size: usize,
    pub active_cars_spawned: usize,
    pub crossing_lanes_cleared: bool,
}

impl Default for TrafficCarGameInitSessionReport {
    fn default() -> Self {
        Self {
            actor: ActorReferenceId::from_existing(0),
            name_entries: 0,
            planned_elems: 0,
            pool_size: 0,
            active_cars_spawned: 0,
            crossing_lanes_cleared: false,
        }
    }
}

fn squared_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dz * dz + dy * dy
}

impl MissionLoadSession {
    /// GAME `0x4b54a0` `C_traffic_car::GameInit` over this session's actors,
    /// arena, driver, model/animation caches, `CarDatabase`, `RoadNetwork`,
    /// `IndicatorsState`, and `TrafficCarStatics`.
    #[allow(clippy::too_many_lines)]
    pub fn traffic_car_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<TrafficCarGameInitSessionReport, String> {
        {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_traffic_car::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            world
                .traffic_car(actor)
                .map_err(|error| format!("C_traffic_car::GameInit: {error:?}"))?;
            world.base_game_init_admission(&self.arena, actor)?;
        }

        // 1. Base `C_actor::GameInit` (`C_trf_c.cpp:2780`) and static resets (`2786-2787`).
        self.loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .base_game_init(&mut self.arena, scene, actor)?;
        self.traffic_car_statics.reset_for_game_init();

        // 2. Preload static driver/passenger seated animation sets (`C_trf_c.cpp:2789-2796`).
        let as1 = self.traffic_car_create_anim_set(ANIM_AUTO_RIDIC_STATIV)?;
        let as2 = match self.traffic_car_create_anim_set(ANIM_AUTO_SPOL_STATIV) {
            Ok(set) => set,
            Err(error) => {
                self.traffic_car_release_anim_set(as1)?;
                return Err(error);
            }
        };

        let result = self.traffic_car_game_init_body(scene, actor, as1, as2);

        // Always release both caller animation-set references on every exit path.
        let rel1 = self.traffic_car_release_anim_set(as1);
        let rel2 = self.traffic_car_release_anim_set(as2);
        let report = result?;
        rel1?;
        rel2?;
        Ok(report)
    }

    #[allow(clippy::too_many_lines)]
    fn traffic_car_game_init_body(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
        as1: Option<AnimationSetKey>,
        as2: Option<AnimationSetKey>,
    ) -> Result<TrafficCarGameInitSessionReport, String> {
        let (name_entries, data_num_elems, tuning) = {
            let world = &self.loader.as_ref().unwrap().content.actors.world;
            let state = world
                .traffic_car(actor)
                .map_err(|error| format!("C_traffic_car::GameInit: {error:?}"))?;
            (
                state.parse_name_entries(),
                state.field_21c_word() as i32,
                world.traffic_tuning().clone(),
            )
        };

        // 3. Deterministic PC24 weighted spawn plan (`C_trf_c.cpp:2797-2867`).
        let Some(plan) = compute_traffic_car_plan(&name_entries, &tuning, data_num_elems) else {
            return Ok(TrafficCarGameInitSessionReport {
                actor,
                name_entries: name_entries.len(),
                planned_elems: 0,
                pool_size: 0,
                active_cars_spawned: 0,
                crossing_lanes_cleared: false,
            });
        };

        let planned_elems = plan.num_elems;
        let total_pool_size: usize = plan.pool_sizes.iter().sum();

        // 4. Load `tables\carcyclopedia.def` (`C_trf_c.cpp:2868`), ensuring
        // balanced `unload_details()` on every exit path.
        let installation = &self.installation;
        let _ = self.car_database.load_details(|path| {
            installation
                .read_optional(path)
                .map_err(|error| error.to_string())
        });

        let spawn_result = (|| -> Result<Option<usize>, String> {
            let mut active_cars_spawned = 0usize;

            for (i, entry) in name_entries.iter().enumerate() {
                let car_id = self.car_database.get_id_by_model(&entry.name, 0, 0) & 0xffff;
                let ncolors = (self.car_database.get_car_max_color(car_id) + 1) as usize;
                let valid_colors = select_valid_colors(i, ncolors, entry.max_colors_usize());
                if valid_colors.is_empty() {
                    // Exact native `last < 0` bailout (`C_trf_c.cpp:2883-2895`).
                    return Ok(None);
                }
                let mut color_mask = [false; TRAFFIC_MAX_CAR_COLORS];
                for &idx in &valid_colors {
                    if idx < TRAFFIC_MAX_CAR_COLORS {
                        color_mask[idx] = true;
                    }
                }

                let name_str = String::from_utf8_lossy(&entry.name).into_owned();
                let pool_count = plan.pool_sizes[i];
                let mut color = 0usize;
                let mut j = 0usize;

                while j < pool_count {
                    if !color_mask[color] {
                        color = (color + 1) % TRAFFIC_MAX_CAR_COLORS;
                        continue;
                    }
                    let model_file = format!("{name_str}1{color}.i3d");
                    color = (color + 1) % TRAFFIC_MAX_CAR_COLORS;

                    if self.traffic_car_spawn_pool_element(
                        scene,
                        model_file.as_bytes(),
                        entry.police,
                        !entry.police && entry.mafia,
                        entry.no_lane_change,
                        as1,
                        as2,
                    )? {
                        active_cars_spawned += 1;
                    }
                    j += 1;
                }
            }
            Ok(Some(active_cars_spawned))
        })();

        self.car_database.unload_details();

        let active_cars_spawned = match spawn_result? {
            Some(count) => count,
            None => {
                // Native `last < 0` bailout sets `dame_slofika_vcil = false`
                // and tears down via `GameDone()` (`C_trf_c.cpp:2892-2894`).
                self.traffic_car_statics.dame_slofika_vcil = false;
                self.traffic_car_game_done_in_session(actor)?;
                return Ok(TrafficCarGameInitSessionReport {
                    actor,
                    name_entries: name_entries.len(),
                    planned_elems,
                    pool_size: total_pool_size,
                    active_cars_spawned: 0,
                    crossing_lanes_cleared: false,
                });
            }
        };

        // 5. Clear road crossing lane counts (`C_trf_c.cpp:3138-3149`).
        let crossing_lanes_cleared = if let Some(net) = self.roads.network_mut() {
            net.clear_crossing_lane_counts();
            true
        } else {
            false
        };

        // 6. Register mission bridges with their nearest road crossing (`C_trf_c.cpp:3150-3168`).
        if self.traffic_car_statics.v_bridges.is_empty() {
            if let Some(roads) = self.roads.network() {
                let bridges: Vec<(ActorReferenceId, [f32; 3])> = {
                    let world = &self.loader.as_ref().unwrap().content.actors.world;
                    let mut out = Vec::new();
                    for act in world
                        .source(ActorSource::Primary)
                        .iter()
                        .rev()
                        .flatten()
                        .copied()
                    {
                        let Ok(st) = world.state(act) else {
                            continue;
                        };
                        if st.vtable != ActorVtable::Bridge {
                            continue;
                        }
                        let pos = st
                            .frame
                            .and_then(|fref| {
                                self.arena
                                    .frame_world_position(FrameKey(fref.identity()))
                                    .ok()
                            })
                            .unwrap_or_else(|| st.pos());
                        out.push((act, pos));
                    }
                    out
                };
                for (bridge_actor, world_pos) in bridges {
                    let Some(node_idx) = roads.get_near_node(world_pos) else {
                        continue;
                    };
                    let Some(link) = roads.links.get(node_idx) else {
                        continue;
                    };
                    let (cross0, cross1) = link.endpoints();
                    let chosen = match (
                        roads.nodes.get(usize::from(cross0)),
                        roads.nodes.get(usize::from(cross1)),
                    ) {
                        (Some(c0), Some(c1)) => {
                            let d0 = squared_dist(c0.position(), world_pos);
                            let d1 = squared_dist(c1.position(), world_pos);
                            if d0 < d1 {
                                cross0
                            } else {
                                cross1
                            }
                        }
                        (Some(_), None) => cross0,
                        (None, Some(_)) => cross1,
                        (None, None) => continue,
                    };
                    self.traffic_car_statics.v_bridges.push(TrafficCarBridge {
                        bridge: bridge_actor,
                        node: chosen,
                    });
                }
            }
        }

        // 7. Scan global actors for `"Corle auto<n>"` cars to advance `cores_count`
        // (`C_trf_c.cpp:3169-3181`).
        let car_frame_names: Vec<Vec<u8>> = {
            let world = &self.loader.as_ref().unwrap().content.actors.world;
            let mut names = Vec::new();
            for act in world
                .source(ActorSource::Static)
                .iter()
                .rev()
                .flatten()
                .copied()
            {
                let Ok(st) = world.state(act) else {
                    continue;
                };
                if !matches!(st.vtable, ActorVtable::Car | ActorVtable::CarEx) {
                    continue;
                }
                if let Some(fref) = st.frame {
                    if let Ok(name) = self.arena.frame_name_or_empty(FrameKey(fref.identity())) {
                        names.push(name.to_vec());
                    }
                }
            }
            names
        };
        for name in &car_frame_names {
            self.traffic_car_statics.observe_corle_auto_name(name);
        }

        // 8. Clear visibility/sleep flags (`C_trf_c.cpp:3182-3184`).
        self.traffic_car_statics.finish_game_init();

        Ok(TrafficCarGameInitSessionReport {
            actor,
            name_entries: name_entries.len(),
            planned_elems,
            pool_size: total_pool_size,
            active_cars_spawned,
            crossing_lanes_cleared,
        })
    }

    /// GAME `0x4b8010` `C_traffic_car::GameDone` over this session's owners:
    /// tears down every pooled/external traffic car, driver/passenger model,
    /// car `GameInit` state, radar entry, frame-actor slot, and static vector
    /// cleanly so zero owners leak.
    pub fn traffic_car_game_done_in_session(
        &mut self,
        actor: ActorReferenceId,
    ) -> Result<(), String> {
        self.traffic_car_release_pooled_elements()?;
        self.traffic_car_statics.v_elems.clear();
        self.traffic_car_statics.v_car_corovacka.clear();
        self.traffic_car_statics.clear_for_game_done();

        if let Some(loader) = self.loader.as_mut() {
            if loader.content.actors.world.traffic_car(actor).is_ok() {
                loader
                    .content
                    .actors
                    .world
                    .base_game_done(&mut self.arena, actor)?;
            }
        }
        Ok(())
    }

    /// Host disposal helper: runs `traffic_car_game_done_in_session` on every
    /// `C_traffic_car` actor and clears `self.traffic_car_statics` so zero
    /// frames, sounds, actors, collisions, using-objects, or radar rows leak.
    pub(crate) fn release_traffic_cars_host(&mut self) -> Result<(), String> {
        let actors: Vec<ActorReferenceId> = match self.loader.as_ref() {
            Some(loader) => {
                let world = &loader.content.actors.world;
                world
                    .owned_actor_references()
                    .filter(|&actor| world.inspect_traffic_car(actor).is_some())
                    .collect()
            }
            None => Vec::new(),
        };
        for actor in actors {
            self.traffic_car_game_done_in_session(actor)?;
        }
        // Defensive teardown if statics hold elements without a live actor.
        self.traffic_car_release_pooled_elements()?;
        self.traffic_car_statics.v_elems.clear();
        self.traffic_car_statics.v_car_corovacka.clear();
        self.traffic_car_statics.clear_for_game_done();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn traffic_car_spawn_pool_element(
        &mut self,
        scene: SceneKey,
        model_file: &[u8],
        police: bool,
        mafia: bool,
        no_lane_change: bool,
        as1: Option<AnimationSetKey>,
        as2: Option<AnimationSetKey>,
    ) -> Result<bool, String> {
        // Create & open car model frame (`C_trf_c.cpp:2929-2931`).
        let model = self
            .driver
            .create_model_frame(&mut self.arena, &self.resources, scene)
            .map_err(|error| {
                format!(
                    "C_traffic_car::GameInit CreateFrame({}): {error:?}",
                    String::from_utf8_lossy(model_file)
                )
            })?;
        let open_res = self.caches.open_static_model(
            &mut self.arena,
            &self.installation,
            model,
            model_file,
            &mut self.cache_memory,
        );
        if !matches!(open_res, Ok(0)) {
            self.arena.release(model.root()).map_err(|error| {
                format!("C_traffic_car::GameInit release unopened car model: {error:?}")
            })?;
            return Ok(false);
        }

        let car_frame = model.root();
        let car_frame_ref = self.arena.lookup_reference(car_frame);
        let setup_car = (|| -> Result<Option<ActorReferenceId>, String> {
            // Virtual `I3D_model::SetName` (`C_trf_c.cpp:2934`) propagates the
            // `"traffic_element."` prefix to every member frame so `C_Vehicle::Init`
            // finds prefixed `BODYCOL`/`DOOR*`/`WHL*` suffixes cleanly.
            self.arena
                .rename_original_model(model, Some(b"traffic_element"))
                .map_err(|error| format!("C_traffic_car::GameInit SetName: {error:?}"))?;
            self.arena
                .set_frame_on(car_frame, 0)
                .map_err(|error| format!("C_traffic_car::GameInit SetOn(0): {error:?}"))?;

            // Construct `C_car`, set `VEHINITF_NO_SLAIFS`, run `C_car::Init` (`C_trf_c.cpp:2945-2951`).
            let Some(car_actor) = self
                .loader
                .as_mut()
                .unwrap()
                .content
                .create_setup_actor(SetupActorKind::Car)
                .map_err(|error| format!("C_traffic_car::GameInit new C_car: {error:?}"))?
            else {
                return Ok(None);
            };
            {
                let car = self
                    .loader
                    .as_mut()
                    .unwrap()
                    .content
                    .actors
                    .world
                    .car_mut(car_actor)
                    .map_err(|error| format!("C_traffic_car::GameInit car_mut: {error:?}"))?;
                let _ = car.set_init_flags(VEHINITF_NO_SLAIFS);
            }
            Ok(Some(car_actor))
        })();
        let car_actor = match setup_car {
            Ok(Some(actor)) => actor,
            Ok(None) => {
                self.arena.release(car_frame).map_err(|error| {
                    format!("C_traffic_car::GameInit release car frame on OOM: {error:?}")
                })?;
                return Ok(false);
            }
            Err(error) => {
                let _ = self.arena.release(car_frame);
                return Err(error);
            }
        };

        // Some shipped LOD1 traffic car models (e.g. `cordca10.4ds`) carry a
        // non-texture deform tag like `[DEFORM LIGHT]` on a `LIGHT*` frame.
        // Native `texture_cache.Open` tolerates missing textures, whereas
        // `VehicleFrameBackend::vehicle_light_texture_cache` aborts `C_Vehicle::Init`
        // mid-flight (leaving temporary vehicle heap vectors owned). Clear any
        // `LIGHT*` bracket property whose `maps/<name>` asset does not exist.
        self.sanitize_missing_traffic_light_projector_properties(model)?;

        let init_ok = self
            .loader
            .as_mut()
            .unwrap()
            .content
            .init_setup_actor(
                car_actor,
                car_frame_ref,
                &mut self.arena,
                &self.installation,
            )
            .unwrap_or(false);

        // Give the car actor ownership of its created frame when attached so
        // `MissionContentOwner::discard_terminal` releases it cleanly after
        // `destroy_car_resources`; otherwise release the frame immediately.
        let attached_frame = self
            .loader
            .as_ref()
            .unwrap()
            .content
            .actors
            .world
            .state(car_actor)
            .ok()
            .and_then(|st| st.frame);
        if attached_frame.is_some() {
            if let Ok(st) = self
                .loader
                .as_mut()
                .unwrap()
                .content
                .actors
                .world
                .state_mut_inner(car_actor)
            {
                st.set_own_frame(true);
            }
        } else {
            self.arena.release(car_frame).map_err(|error| {
                format!("C_traffic_car::GameInit release unattached car frame: {error:?}")
            })?;
            return Ok(false);
        }

        if !init_ok {
            return Ok(false);
        }

        // Bind frame-actor slot (`C_trf_c.cpp:2942-2944`).
        let record = self
            .arena
            .create_actor_data_record(Some(car_actor))
            .map_err(|error| format!("C_traffic_car::GameInit actor data slot: {error:?}"))?;
        if let Err(error) = set_frame_actor(&mut self.arena, car_frame, Some(record)) {
            let _ = self.arena.set_actor_data_record(record, None);
            return Err(error);
        }

        // Run `C_car::GameInit` and configure pooled traffic car (`C_trf_c.cpp:2950-2962`).
        self.car_game_init_in_session(scene, car_actor)?;

        let (num_seats, seat0_pos, seat1_pos, car_model_name, veh_size, veh_pivot) = {
            let world = &mut self.loader.as_mut().unwrap().content.actors.world;
            world
                .state_mut_inner(car_actor)
                .map_err(|error| format!("C_traffic_car::GameInit SetNotSaved: {error:?}"))?
                .set_not_saved(true);
            let car = world
                .car_mut(car_actor)
                .map_err(|error| format!("C_traffic_car::GameInit car_mut: {error:?}"))?;
            let _ = car.set_cut_time(42);
            let _ = car.set_detail_flags(0);
            let _ = car.set_traffic_car(true);
            let num_seats = car.num_seats();
            let seat0_pos = car
                .v_seat_pos(0)
                .or_else(|| car.seat_pos(0))
                .unwrap_or([0.0; 3]);
            let seat1_pos = car
                .v_seat_pos(1)
                .or_else(|| car.seat_pos(1))
                .unwrap_or([0.0; 3]);
            let car_model_name = car.model_name().unwrap_or_default().to_vec();
            let veh_size = car.vehicle_size(false).unwrap_or([1.8, 1.5, 4.2]);
            let veh_pivot = car.pivot_pos(false).unwrap_or([0.0; 3]);
            (
                num_seats,
                seat0_pos,
                seat1_pos,
                car_model_name,
                veh_size,
                veh_pivot,
            )
        };

        self.car_set_enter_protect_in_session(car_actor, true)?;
        self.car_deactivate_in_session(car_actor, 0)?;

        let mut ai_driver = AiDriver::new();
        let initial_gear = ai_driver.set_car(Some(car_actor), veh_size, veh_pivot);
        if let Ok(car) = self
            .loader
            .as_mut()
            .unwrap()
            .content
            .actors
            .world
            .car_mut(car_actor)
        {
            let _ = car.set_gear(initial_gear);
        }

        // Spawn seated driver & optional passenger models (`C_trf_c.cpp:2965-3121`).
        // If passenger creation fails after a driver model was spawned, release `dm`
        // before propagating the error so no orphan model leaks.
        let (driver_model, passenger_model) = if police {
            let dm = self.traffic_car_spawn_driver_model(
                scene,
                car_frame,
                b"pol01.i3d",
                b"trf_car_driver1",
                seat0_pos,
                as1,
            )?;
            let pm = if num_seats > 1 {
                match self.traffic_car_spawn_driver_model(
                    scene,
                    car_frame,
                    b"pol11.i3d",
                    b"trf_car_driver2",
                    seat1_pos,
                    as2,
                ) {
                    Ok(pm) => pm,
                    Err(error) => {
                        if let Some(frame) = dm {
                            let _ = self.traffic_car_release_model_frame(frame);
                        }
                        return Err(error);
                    }
                }
            } else {
                None
            };
            (dm, pm)
        } else if mafia {
            let candidates: Vec<Vec<u8>> = self
                .car_database
                .get_players_by_civil_mask(TRAFFIC_CIVILMASK_MAFIA)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect();
            let driver_name = self.traffic_car_pick_driver_name(&candidates)?;
            let dm = self.traffic_car_spawn_driver_model(
                scene,
                car_frame,
                &driver_name,
                b"trf_car_driver",
                seat0_pos,
                as1,
            )?;
            let pm = if num_seats > 1 {
                let spawn_pass = (|| -> Result<Option<FrameKey>, String> {
                    let pass_name = self.traffic_car_pick_driver_name(&candidates)?;
                    self.traffic_car_spawn_driver_model(
                        scene,
                        car_frame,
                        &pass_name,
                        b"trf_car_driver2",
                        seat1_pos,
                        as2,
                    )
                })();
                match spawn_pass {
                    Ok(pm) => pm,
                    Err(error) => {
                        if let Some(frame) = dm {
                            let _ = self.traffic_car_release_model_frame(frame);
                        }
                        return Err(error);
                    }
                }
            } else {
                None
            };
            (dm, pm)
        } else {
            let mask = self.car_database.get_civil_mask_by_model(&car_model_name);
            let candidates: Vec<Vec<u8>> = self
                .car_database
                .get_players_by_civil_mask(mask)
                .into_iter()
                .map(<[u8]>::to_vec)
                .collect();
            let driver_name = self.traffic_car_pick_driver_name(&candidates)?;
            let dm = self.traffic_car_spawn_driver_model(
                scene,
                car_frame,
                &driver_name,
                b"trf_car_driver",
                seat0_pos,
                as1,
            )?;
            (dm, None)
        };

        // Register pooled car on HUD radar (`C_trf_c.cpp:3122-3127`).
        if let Some(indicators) = self.indicators.as_mut() {
            let color = if police {
                TRAFFIC_RADAR_POLICE
            } else if mafia {
                TRAFFIC_RADAR_MAFIA
            } else {
                TRAFFIC_RADAR_CIVIL
            };
            indicators.radar_add_car(Some(car_actor), color);
        }

        // Track pooled element inside `traffic_car_statics` so `GameDone` and
        // `release_traffic_cars_host` tear down every created resource cleanly.
        self.traffic_car_statics
            .v_elems_external
            .push(TrafficCarElement {
                active: false,
                frame: Some(car_frame),
                orig_frame: None,
                car: Some(car_actor),
                orig_car: None,
                driver: Some(ai_driver),
                camera_dist: 0.0,
                driver_model,
                passenger_model,
                door_anim_on: false,
                driver_out: false,
                getting_in: false,
                no_lane_change,
                police,
                swapped: false,
                taken_over: false,
                picked: 0,
                external: false,
                mafia,
            });
        self.traffic_car_statics.v_elems.push(TrafficListSlot {
            frame: car_frame.0,
            car: car_actor.identity(),
        });

        Ok(true)
    }

    pub(super) fn sanitize_missing_traffic_light_projector_properties(
        &mut self,
        model: ModelKey,
    ) -> Result<(), String> {
        let Ok(members) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return Ok(());
        };
        let mut to_clear = Vec::new();
        for child in members {
            let Ok(frame) = self.arena.frame(child) else {
                continue;
            };
            if frame.properties.len() <= 2 {
                continue;
            }
            let local_name = match frame.name_bytes.iter().rposition(|&b| b == b'.') {
                Some(dot) => &frame.name_bytes[dot + 1..],
                None => frame.name_bytes.as_slice(),
            };
            let is_light_frame = local_name.len() >= 7
                && [
                    b"LIGHTRE".as_slice(),
                    b"LIGHTIN",
                    b"LIGHTBI",
                    b"LIGHTLI",
                    b"LIGHTBR",
                    b"LIGHTBA",
                ]
                .iter()
                .any(|prefix| local_name[..7].eq_ignore_ascii_case(prefix));
            if !is_light_frame {
                continue;
            }
            let Some(open) = frame.properties.iter().position(|&b| b == b'[') else {
                continue;
            };
            let suffix = &frame.properties[open + 1..];
            let Some(close) = suffix.iter().rposition(|&b| b == b']') else {
                continue;
            };
            if close == 0 {
                continue;
            }
            let tex_bytes = &suffix[..close];
            let missing = match std::str::from_utf8(tex_bytes) {
                Ok(tex_name) => {
                    let clean = tex_name.split('\0').next().unwrap_or_default();
                    if clean.is_empty() {
                        true
                    } else {
                        let path = format!("maps/{clean}");
                        matches!(self.installation.read_optional(&path), Ok(None) | Err(_))
                    }
                }
                Err(_) => true,
            };
            if missing {
                to_clear.push(child);
            }
        }
        for child in to_clear {
            self.arena
                .set_frame_property(child, None)
                .map_err(|error| format!("C_traffic_car sanitize light property: {error:?}"))?;
        }
        Ok(())
    }

    fn traffic_car_pick_driver_name(&mut self, candidates: &[Vec<u8>]) -> Result<Vec<u8>, String> {
        if candidates.is_empty() {
            return Ok(b"czena06.i3d".to_vec());
        }
        let raw = self
            .game_inline
            .random_source()
            .next_raw()
            .ok_or_else(|| "C_traffic_car::GameInit: CRT random stream is gone".to_string())?;
        let idx = (raw as usize) % candidates.len();
        Ok(candidates[idx].clone())
    }

    pub(super) fn traffic_car_spawn_driver_model(
        &mut self,
        scene: SceneKey,
        car_frame: FrameKey,
        model_name: &[u8],
        frame_name: &[u8],
        seat_pos: [f32; 3],
        anim_set: Option<AnimationSetKey>,
    ) -> Result<Option<FrameKey>, String> {
        let model = self
            .driver
            .create_model_frame(&mut self.arena, &self.resources, scene)
            .map_err(|error| {
                format!(
                    "C_traffic_car::GameInit CreateFrame(driver {}): {error:?}",
                    String::from_utf8_lossy(model_name)
                )
            })?;
        let open_res = self.caches.open_static_model(
            &mut self.arena,
            &self.installation,
            model,
            model_name,
            &mut self.cache_memory,
        );
        if !matches!(open_res, Ok(0)) {
            self.arena.release(model.root()).map_err(|error| {
                format!("C_traffic_car::GameInit release failed driver model: {error:?}")
            })?;
            return Ok(None);
        }

        let root = model.root();
        let setup = (|| -> Result<(), String> {
            debustize_frame(&mut self.arena, Some(root))?;
            no_shadow_frame(&mut self.arena, Some(root))?;
            self.arena
                .rename_original_model(model, Some(frame_name))
                .map_err(|error| format!("C_traffic_car driver SetName: {error:?}"))?;
            self.arena
                .set_frame_on(root, 1)
                .map_err(|error| format!("C_traffic_car driver SetOn(1): {error:?}"))?;
            self.arena
                .link_frame(root, Some(car_frame), 0)
                .map_err(|error| format!("C_traffic_car driver LinkTo: {error:?}"))?;
            self.arena
                .set_frame_position(root, seat_pos)
                .map_err(|error| format!("C_traffic_car driver SetPos: {error:?}"))?;
            self.arena
                .set_frame_direction(root, [0.0, 0.0, 1.0], 0.0)
                .map_err(|error| format!("C_traffic_car driver SetDir: {error:?}"))?;
            self.arena
                .update_frame(root)
                .map_err(|error| format!("C_traffic_car driver Update: {error:?}"))?;
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = self.traffic_car_release_model_frame(root);
            return Err(error);
        }

        if let Some(set) = anim_set {
            // Clear unowned animation callback flags (`0x1200 | 0x800`, matching
            // `session_game_tick::bind_player_animation`) while baking the one-shot
            // seated pose so `tick_original_model_animation` does not interrupt and
            // poison `skin_pose_error` on the live driver/passenger singlemesh.
            const UNOWNED_ANIM_CALLBACK_FLAGS: u32 = 0x1200 | 0x800;
            let mut saved_flags = Vec::new();
            if let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) {
                for child in model_frames {
                    if let Ok(state) = self.arena.state(child) {
                        let bits = state.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                        if bits != 0 && self.arena.graph.change_flags(child, bits, 0).is_ok() {
                            saved_flags.push((child, bits));
                        }
                    }
                }
            }

            let tick_res = if self
                .arena
                .set_model_animation_set_host(model, Some(set), 0, 1.0, 0)
                .is_ok()
            {
                let res = self.arena.tick_original_model_animation(model, 100);
                let _ = self.arena.stop_original_model_animation(model, 0);
                res
            } else {
                Ok(false)
            };

            for (child, bits) in saved_flags {
                let _ = self.arena.graph.change_flags(child, bits, bits);
            }

            if tick_res.is_err() {
                // Never leave a model with a poisoned `skin_pose_error` attached to
                // an active car frame; release it cleanly instead.
                self.traffic_car_release_model_frame(root)?;
                return Ok(None);
            }
        }

        Ok(Some(root))
    }

    fn traffic_car_create_anim_set(
        &mut self,
        anim_code: u32,
    ) -> Result<Option<AnimationSetKey>, String> {
        if self.host_message_pump.mode().is_none() {
            return Ok(None);
        }
        let idx = self.anim_index.get_anim_index(anim_code);
        if idx <= -1 {
            return Ok(None);
        }
        let Some(name) = original_anim_info_name(idx) else {
            return Ok(None);
        };
        let installation = &self.installation;
        let loading_anim = &mut self.ls3df_loading_anim;
        let pump = &mut self.host_message_pump;
        let created = self
            .caches
            .create_animation_set(
                &mut self.arena,
                name,
                &mut self.cache_memory,
                &mut |set, path| {
                    let path = std::str::from_utf8(path)
                        .map_err(|_| "animation path outside ASCII admission".to_string())?;
                    open_animation_set_from_installation(
                        set,
                        path,
                        0,
                        installation,
                        loading_anim,
                        pump,
                    )
                },
            )
            .map_err(|error| {
                format!(
                    "C_traffic_car anim_cache.Create({}): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })?;
        Ok(created.set)
    }

    fn traffic_car_release_anim_set(&mut self, set: Option<AnimationSetKey>) -> Result<(), String> {
        if let Some(key) = set {
            self.arena
                .animation_sets_mut()
                .release(key)
                .map_err(|error| format!("C_traffic_car I3D_animation_set::Release: {error:?}"))?;
        }
        Ok(())
    }

    fn traffic_car_release_pooled_elements(&mut self) -> Result<(), String> {
        while let Some(mut elem) = self.traffic_car_statics.v_elems_external.pop() {
            let step = (|| -> Result<(), String> {
                if let Some(dm) = elem.driver_model.take() {
                    if let Err(error) = self.traffic_car_release_model_frame(dm) {
                        elem.driver_model = Some(dm);
                        return Err(error);
                    }
                }
                if let Some(pm) = elem.passenger_model.take() {
                    if let Err(error) = self.traffic_car_release_model_frame(pm) {
                        elem.passenger_model = Some(pm);
                        return Err(error);
                    }
                }

                let car_actor = elem.car.take();
                if let Some(car) = car_actor {
                    let _ = self.car_game_done_in_session(car);
                    if let Some(indicators) = self.indicators.as_mut() {
                        indicators.radar_remove_car(car);
                    }
                }

                if let Some(frame) = elem.frame.take() {
                    let release_frame = (|| -> Result<(), String> {
                        if self.arena.frame(frame).is_ok() {
                            if let Some(record) = get_frame_actor(&self.arena, frame)? {
                                self.arena.set_actor_data_record(record, None).map_err(
                                    |error| format!("C_traffic_car::GameDone *p = NULL: {error:?}"),
                                )?;
                                set_frame_actor(&mut self.arena, frame, Some(record))?;
                            }
                            let _ = self.arena.link_frame(frame, None, 0);
                            // Only release `frame` directly if no `C_car` actor owns it
                            // (`set_own_frame(true)` releases `frame` when `discard_terminal`
                            // runs `delete_car` after `destroy_car_resources`).
                            let car_owns_frame = car_actor.is_some_and(|car| {
                                self.loader
                                    .as_ref()
                                    .and_then(|loader| loader.content.actors.world.state(car).ok())
                                    .is_some_and(|st| st.own_frame() && st.frame.is_some())
                            });
                            if !car_owns_frame {
                                self.arena.release(frame).map_err(|error| {
                                    format!("C_traffic_car::GameDone car frame Release: {error:?}")
                                })?;
                            }
                        }
                        Ok(())
                    })();
                    if let Err(error) = release_frame {
                        elem.frame = Some(frame);
                        return Err(error);
                    }
                }
                Ok(())
            })();
            if let Err(error) = step {
                self.traffic_car_statics.v_elems_external.push(elem);
                return Err(error);
            }
        }
        Ok(())
    }

    pub(super) fn traffic_car_release_model_frame(
        &mut self,
        frame: FrameKey,
    ) -> Result<(), String> {
        if self
            .arena
            .state(frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            let mkey = ModelKey(frame);
            let _ = self.arena.stop_original_model_animation(mkey, 0);
            let _ = self.arena.stop_original_model_animation(mkey, 1);
        }
        let _ = self.arena.link_frame(frame, None, 0);
        self.arena
            .release(frame)
            .map_err(|error| format!("C_traffic_car driver/passenger Release: {error:?}"))?;
        Ok(())
    }
}
