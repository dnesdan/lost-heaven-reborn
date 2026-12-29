//! Session-level `C_bridge::GameInit` (`0x569510`), `C_bridge::AI` (`0x567fb0`),
//! `C_bridge::Update` (`0x568540`), `C_bridge::ShutDown` (`0x56a7b0`),
//! `C_bridge::GameDone` (`0x56a600`), and read-only `bridge_census` diagnostics.
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/actors/C_bridge.cpp`).

use super::MissionLoadSession;
use crate::actor_world::{
    bridge_hermite_point, bridge_parnik_dir_normalize, bridge_sound_midpoint,
    bridge_vector_magnitude, ActorVtable, BridgeCensus, BridgeCensusEntry, BridgeGameInitReport,
};
use crate::bridge_actor::{
    BridgeCol, BRIDGE_DOWN, BRIDGE_LIGHT_NAMES_L, BRIDGE_LIGHT_NAMES_OTHER, BRIDGE_LOWERING,
    BRIDGE_OVER_NAME_L, BRIDGE_OVER_NAME_OTHER, BRIDGE_RAISING, BRIDGE_SIGNAL, BRIDGE_START,
    BRIDGE_UP, PARNIKS, PARNIK_NODES, PARNIK_ROUTES, SOUND_PARNIK_HORN,
};
use crate::collision_volumes::VolumeGeometry;
use crate::frame_lookup::MAX_LOOKUP_VISITS;
use crate::frame_sound::SoundKey;
use crate::frame_transform::FrameKey;
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, COLLHF_MOVING,
    DYNCOLLF_TRACK, DYNCOLL_OBB,
};
use crate::mission_resources::ModelOpenPrediction;
use crate::native_precision::{add, div, mul, sub};
use crate::native_transform::SMatrix;
use crate::runtime_audio::{PlaybackQuery, SoundKind};
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::ActorReferenceId;
use lhr_assets::klz::{PrimitiveId, PrimitiveKind};

const ENUMF_VISUAL: u32 = 0x1;
const ENUMF_DUMMY: u32 = 0x20;
const BRIDGE_LODRIVER_MODEL: &[u8] = b"lodriver.i3d";
const BRIDGE_PARNIK_NAME: &[u8] = b"most_parnik";
const BRIDGE_PARNIK_DEF_PATH: &str = "tables/parnik.def";

impl MissionLoadSession {
    /// GAME `0x569510` `C_bridge::GameInit` over this session's actors, arena,
    /// driver, collision level/dynamic grid, sound table, model cache, and CRT
    /// RNG stream.
    ///
    /// Executes the exact binary sequence:
    /// 1. `C_actor::GameInit()` (`0x405fa0`);
    /// 2. Reset `blink_timer = 1`, `blink = false`, `timer = down_time`,
    ///    `state = BRIDGE_DOWN`, `angle = 0.0`, `last_angle = -1.0`,
    ///    `SetActState(ACTSTATE_ACTIVE)`, `wait_time = 0`, `shut = false`,
    ///    clamp zero `down_time`/`up_time`/`lower_time`/`raise_time` to `1`;
    /// 3. `frame->SetDir([0,0,1], angle)`, `other_frame->SetDir([0,0,1], -angle)`,
    ///    `Update()` both leaves;
    /// 4. `gifCollision.FindCollsByFrame` on `frame` and `other_frame`, compute
    ///    leaf-local `inv_matrix`/`matrix` for `VOLTYPE_XTOBB`/`VOLTYPE_OBB`,
    ///    set `COLLHF_MOVING`, push into `colls` / `other_colls`;
    /// 5. Create ambient `sound` and `signal_sound` linked to `frame->GetParent()`
    ///    at `(frame->GetPos() + other_frame->GetPos()) * 0.5f`, range `20..50`,
    ///    `Update()`, `SetOn(false)`;
    /// 6. Resolve 6 semaphore lights (`ENUMF_VISUAL`) and `nadparnik1`/`nadparnik2`
    ///    (`ENUMF_DUMMY`), `phase = 7`, build `nadparnik_coll` (`DYNCOLLF_TRACK`,
    ///    `DYNCOLL_OBB`, not yet inserted in `gifCollision`);
    /// 7. If `index != 0`: read `tables\parnik.def` (or default), compute
    ///    `uzlyDist`, create both `lodriver.i3d` steamship models & point horn
    ///    sounds (`rnd(6)` per ship), clear occupancy tables, and run 60 warmup
    ///    ticks (`AI(1000)` then `Update(1000)`).
    pub fn bridge_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<BridgeGameInitReport, String> {
        {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_bridge::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            world.bridge_game_init_admission(&self.arena, actor)?;
        }

        // 1. Base C_actor::GameInit (`0x569531`).
        self.loader
            .as_mut()
            .ok_or("C_bridge: no loaded mission actors")?
            .content
            .actors
            .world
            .base_game_init(&mut self.arena, scene, actor)?;

        // 2. State reset + SetActState(ACTSTATE_ACTIVE) + clamp zero timers (`0x569536..0x5695bb`).
        let (actor_frame, other_frame, index) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world;
            let state_act_changed = self.game_inline.act_state_changed_mut();
            let frame_ref = world
                .state(actor)
                .map_err(|error| format!("C_bridge::GameInit state: {error:?}"))?
                .frame
                .ok_or("C_bridge::GameInit: missing actor frame")?;
            let (down_time, other_ref, index) = {
                let b = world
                    .bridge_mut(actor)
                    .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?;
                b.game_init_entered = true;
                b.blink_timer = 1;
                b.blink = false;
                b.timer = b.down_time;
                b.state = BRIDGE_DOWN;
                b.angle = 0.0;
                b.last_angle = -1.0;
                (
                    b.down_time,
                    b.other_frame
                        .ok_or("C_bridge::GameInit: missing other_frame")?,
                    b.index,
                )
            };
            world
                .set_actor_act_state(
                    actor,
                    crate::actor_world::ACTSTATE_ACTIVE,
                    Some(state_act_changed),
                )
                .map_err(|error| format!("C_bridge::GameInit SetActState: {error:?}"))?;
            let b = world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?;
            b.wait_time = 0;
            b.set_shutdown_byte(0);
            if down_time == 0 {
                b.down_time = 1;
            }
            if b.up_time == 0 {
                b.up_time = 1;
            }
            if b.lower_time == 0 {
                b.lower_time = 1;
            }
            if b.raise_time == 0 {
                b.raise_time = 1;
            }
            (
                FrameKey(frame_ref.identity()),
                FrameKey(other_ref.identity()),
                index,
            )
        };

        // 3. Leaf direction reset & Update (`0x5695bb..0x569632`).
        self.arena
            .set_frame_direction(actor_frame, [0.0, 0.0, 1.0], 0.0)
            .map_err(|error| format!("C_bridge::GameInit frame->SetDir: {error:?}"))?;
        self.arena
            .set_frame_direction(other_frame, [0.0, 0.0, 1.0], -0.0)
            .map_err(|error| format!("C_bridge::GameInit other_frame->SetDir: {error:?}"))?;
        self.arena
            .update_frame(actor_frame)
            .map_err(|error| format!("C_bridge::GameInit frame->Update: {error:?}"))?;
        self.arena
            .update_frame(other_frame)
            .map_err(|error| format!("C_bridge::GameInit other_frame->Update: {error:?}"))?;

        // 4. Leaf collision volumes (`0x569632..0x569983`).
        let mut found = Vec::new();
        let leaf_colls = self.collect_bridge_leaf_colls(actor_frame, &mut found)?;
        let other_leaf_colls = self.collect_bridge_leaf_colls(other_frame, &mut found)?;
        let leaf_colls_count = leaf_colls.len();
        let other_leaf_colls_count = other_leaf_colls.len();
        {
            let b = self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?;
            b.colls = leaf_colls;
            b.other_colls = other_leaf_colls;
        }

        // 5. Ambient `sound` and `signal_sound` (`0x569983..0x569bbf`).
        let parent = self
            .arena
            .links(actor_frame)
            .map_err(|error| format!("C_bridge::GameInit frame->GetParent: {error:?}"))?
            .parent;
        let frame_pos = self
            .arena
            .frame_local_position(actor_frame)
            .map_err(|error| format!("C_bridge::GameInit frame->GetPos: {error:?}"))?;
        let other_pos = self
            .arena
            .frame_local_position(other_frame)
            .map_err(|error| format!("C_bridge::GameInit other_frame->GetPos: {error:?}"))?;
        let midpoint = bridge_sound_midpoint(frame_pos, other_pos);

        let sound = self.bridge_create_sound(scene, SoundKind::Ambient, parent, Some(midpoint))?;
        self.loader
            .as_mut()
            .ok_or("C_bridge: no loaded mission actors")?
            .content
            .actors
            .world
            .bridge_mut(actor)
            .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?
            .sound = Some(sound);

        let signal_sound =
            self.bridge_create_sound(scene, SoundKind::Ambient, parent, Some(midpoint))?;
        self.loader
            .as_mut()
            .ok_or("C_bridge: no loaded mission actors")?
            .content
            .actors
            .world
            .bridge_mut(actor)
            .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?
            .signal_sound = Some(signal_sound);

        // 6. Semaphore lights & nadparnik dynamic OBB (`0x569bbf..0x569ee4`).
        let starts_with_l = self
            .arena
            .frame(actor_frame)
            .map_err(|error| format!("C_bridge::GameInit frame name: {error:?}"))?
            .name_bytes
            .first()
            == Some(&b'L');
        let (light_names, over_name) = if starts_with_l {
            (&BRIDGE_LIGHT_NAMES_L, BRIDGE_OVER_NAME_L)
        } else {
            (&BRIDGE_LIGHT_NAMES_OTHER, BRIDGE_OVER_NAME_OTHER)
        };
        let mut lights = [None; 6];
        let mut lights_found = 0usize;
        for (slot, &name) in light_names.iter().enumerate() {
            let found_light = self
                .arena
                .scene_find_frame(scene, Some(name), ENUMF_VISUAL, MAX_LOOKUP_VISITS)
                .map_err(|error| {
                    format!(
                        "C_bridge::GameInit FindFrame({}): {error:?}",
                        String::from_utf8_lossy(name)
                    )
                })?;
            if let Some(key) = found_light {
                lights[slot] = Some(self.arena.lookup_reference(key));
                lights_found += 1;
            }
        }
        let over = self
            .arena
            .scene_find_frame(scene, Some(over_name), ENUMF_DUMMY, MAX_LOOKUP_VISITS)
            .map_err(|error| {
                format!(
                    "C_bridge::GameInit FindFrame({}): {error:?}",
                    String::from_utf8_lossy(over_name)
                )
            })?;
        {
            let b = self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?;
            b.lights = lights;
            b.set_phase(7);
        }

        let has_nadparnik_coll = if let Some(over_key) = over {
            let over_pos = self
                .arena
                .frame_local_position(over_key)
                .map_err(|error| format!("C_bridge::GameInit over->GetPos: {error:?}"))?;
            let over_bbox = self
                .arena
                .dummy_bound_box(over_key)
                .map_err(|error| format!("C_bridge::GameInit over->bbox: {error:?}"))?;
            let diag = [0, 1, 2].map(|k| sub(over_bbox[1][k], over_bbox[0][k]));
            let radius = bridge_vector_magnitude(diag);
            let over_wm = self
                .arena
                .world_matrix(over_key)
                .map_err(|error| format!("C_bridge::GameInit over->GetMatrix: {error:?}"))?;
            let over_mat = SMatrix {
                elements: over_wm.elements,
            };
            let (over_inv, _) = over_mat
                .inverse()
                .map_err(|error| format!("C_bridge::GameInit over inv_matrix: {error:?}"))?;
            let over_ref = self.arena.lookup_reference(over_key);
            let mut coll =
                DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 });
            coll.flags = DYNCOLLF_TRACK;
            coll.owner = Some(actor);
            coll.frame = Some(over_ref);
            coll.matrix = Some(DynamicCollisionMatrix::BridgeNadparnikMatrix(actor));
            coll.inv_matrix = Some(DynamicCollisionMatrix::BridgeNadparnikInvMatrix(actor));
            coll.kind = DYNCOLL_OBB;
            coll.sphere_pos = over_pos;
            coll.bbox = over_bbox;
            coll.sphere_radius = radius;

            let b = self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?;
            b.nadparnik_matrix = over_mat;
            b.nadparnik_inv_matrix = over_inv;
            b.nadparnik_coll = Some(coll);
            b.nadparnik_inserted = false;
            true
        } else {
            let b = self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::GameInit: {error:?}"))?;
            b.nadparnik_coll = None;
            b.nadparnik_inserted = false;
            false
        };

        // 7. Second bridge (`index != 0`): parnik.def, uzlyDist, 2 steamships,
        // occupancy table clear, and 60 warmup ticks (`0x569ee4..0x56a5da`).
        let mut parnik_def_loaded = false;
        let mut warmup_ticks = 0u32;
        if index != 0 {
            let parnik_bytes = self
                .installation
                .read_optional(BRIDGE_PARNIK_DEF_PATH)
                .map_err(|error| format!("C_bridge::GameInit parnik.def: {error:?}"))?;
            {
                let globals = self
                    .loader
                    .as_mut()
                    .ok_or("C_bridge: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .bridge_globals_mut();
                parnik_def_loaded = globals.load_parnik_def(parnik_bytes.as_deref())?;
                for r in 0..PARNIK_ROUTES {
                    for n in 0..(PARNIK_NODES - 1) {
                        let p0 = globals.uzly[r][n].pos;
                        let p1 = globals.uzly[r][n + 1].pos;
                        let diff = [0, 1, 2].map(|k| sub(p1[k], p0[k]));
                        globals.uzly_dist[r][n] = add(bridge_vector_magnitude(diff), 1.0);
                    }
                }
            }

            let primary_sector = self
                .arena
                .scene_primary_sector(scene)
                .map_err(|error| format!("C_bridge::GameInit GetPrimarySector: {error:?}"))?
                .frame();

            for j in 0..PARNIKS {
                let roll = self
                    .game_inline
                    .random_source()
                    .next_raw()
                    .ok_or("C_bridge::GameInit parnik rnd(6): CRT random stream is gone")?;
                let start_node = roll % ((PARNIK_NODES - 1) as u32);
                let start_route = if j != 0 { 2 } else { 0 };

                let model = self
                    .driver
                    .create_model_frame(&mut self.arena, &self.resources, scene)
                    .map_err(|error| {
                        format!(
                            "C_bridge::GameInit CreateFrame(FRAME_MODEL) parnik[{j}]: {error:?}"
                        )
                    })?;
                let root = model.root();
                {
                    let ship = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .bridge_globals_mut()
                        .parnik[j];
                    ship.node = start_node;
                    ship.last_node = 0;
                    ship.pos = 0.0;
                    ship.route = start_route;
                    ship.speed = 5.0;
                    ship.model = Some(root);
                    ship.leonardo = None;
                    ship.kate = None;
                    ship.sound = None;
                }
                let _hr = self
                    .caches
                    .open_static_model(
                        &mut self.arena,
                        &self.installation,
                        model,
                        BRIDGE_LODRIVER_MODEL,
                        &mut self.cache_memory,
                    )
                    .map_err(|error| {
                        format!("C_bridge::GameInit model_cache.Open(lodriver.i3d): {error:?}")
                    })?;
                self.arena
                    .set_frame_name(root, Some(BRIDGE_PARNIK_NAME))
                    .map_err(|error| {
                        format!("C_bridge::GameInit parnik[{j}] SetName: {error:?}")
                    })?;
                self.arena.set_frame_on(root, 1).map_err(|error| {
                    format!("C_bridge::GameInit parnik[{j}] SetOn(1): {error:?}")
                })?;
                self.arena
                    .link_frame(root, Some(primary_sector), 0)
                    .map_err(|error| {
                        format!("C_bridge::GameInit parnik[{j}] LinkTo(primary): {error:?}")
                    })?;
                self.arena
                    .update_frame(root)
                    .map_err(|error| format!("C_bridge::GameInit parnik[{j}] Update: {error:?}"))?;

                let ship_sound =
                    self.bridge_create_sound(scene, SoundKind::Point, Some(root), None)?;
                self.loader
                    .as_mut()
                    .ok_or("C_bridge: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .bridge_globals_mut()
                    .parnik[j]
                    .sound = Some(ship_sound);
            }

            self.loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_globals_mut()
                .clear_occupancy_tables();

            for _ in 0..60 {
                self.bridge_ai_in_session(actor, 1000)?;
                self.bridge_update_in_session(actor, 1000)?;
                warmup_ticks += 1;
            }
        }

        Ok(BridgeGameInitReport {
            actor,
            index,
            leaf_colls: leaf_colls_count,
            other_leaf_colls: other_leaf_colls_count,
            lights_found,
            has_nadparnik_coll,
            parnik_def_loaded,
            warmup_ticks,
        })
    }

    /// GAME `0x567fb0` `C_bridge::AI(uint time)`.
    pub fn bridge_ai_in_session(
        &mut self,
        actor: ActorReferenceId,
        time: u32,
    ) -> Result<(), String> {
        let (index, state, shut, sound, signal_sound, actor_frame, other_frame) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world;
            let frame_ref = world
                .state(actor)
                .map_err(|error| format!("C_bridge::AI state: {error:?}"))?
                .frame
                .ok_or("C_bridge::AI: missing actor frame")?;
            let b = world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
            if time >= b.wait_time {
                b.wait_time = 0;
            } else {
                b.wait_time -= time;
            }
            if b.wait_time != 0 {
                return Ok(());
            }
            let other_ref = b.other_frame.ok_or("C_bridge::AI: missing other_frame")?;
            (
                b.index,
                b.state,
                b.shut,
                b.sound.ok_or("C_bridge::AI: missing sound")?,
                b.signal_sound.ok_or("C_bridge::AI: missing signal_sound")?,
                FrameKey(frame_ref.identity()),
                FrameKey(other_ref.identity()),
            )
        };

        match state {
            BRIDGE_SIGNAL => {
                let (expired, sound_start) = {
                    let world = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world;
                    world.bridge_globals_mut().bridge_is_up[index] = 0;
                    let car_count = world.bridge_traffic_registry().get_bridge_car_count(actor);
                    let b = world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    b.timer = b.timer.wrapping_sub(time as i32);
                    if b.timer < 0 || shut {
                        if car_count <= 0 && !shut {
                            b.state = BRIDGE_START;
                            (true, b.sound_start)
                        } else {
                            b.timer = 1000;
                            (false, 0)
                        }
                    } else {
                        (false, 0)
                    }
                };
                if expired {
                    self.bridge_play_sound(sound, sound_start, false, true)?;
                }
            }
            BRIDGE_START => {
                {
                    let world = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world;
                    world.bridge_globals_mut().bridge_is_up[index] = 0;
                    world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?
                        .timer = 0;
                }
                let playing = self.bridge_sound_is_playing(sound)?;
                if !playing || shut {
                    let sound_raise = {
                        let b = self
                            .loader
                            .as_mut()
                            .ok_or("C_bridge: no loaded mission actors")?
                            .content
                            .actors
                            .world
                            .bridge_mut(actor)
                            .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                        b.state = BRIDGE_RAISING;
                        b.timer = b.raise_time;
                        b.angle = mul(
                            sub(1.0, div(b.timer as f32, b.raise_time as f32)),
                            b.max_angle,
                        );
                        b.sound_raise
                    };
                    self.bridge_play_sound(sound, sound_raise, true, false)?;
                    let b = self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    if let Some(coll) = b.nadparnik_coll.as_mut() {
                        self.collision
                            .dyn_insert(coll)
                            .map_err(|error| format!("C_bridge::AI DynInsert: {error:?}"))?;
                        b.nadparnik_inserted = true;
                    }
                }
            }
            BRIDGE_RAISING => {
                let reached_up = {
                    let world = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world;
                    world.bridge_globals_mut().bridge_is_up[index] = 0;
                    let b = world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    b.timer = b.timer.wrapping_sub(time as i32);
                    if b.timer > 0 && !shut {
                        b.angle = mul(
                            sub(1.0, div(b.timer as f32, b.raise_time as f32)),
                            b.max_angle,
                        );
                        None
                    } else {
                        b.timer = b.timer.wrapping_add(b.up_time);
                        b.state = BRIDGE_UP;
                        b.angle = b.max_angle;
                        Some(b.sound_up)
                    }
                };
                if let Some(sound_up) = reached_up {
                    self.bridge_play_sound(sound, sound_up, false, false)?;
                }
            }
            BRIDGE_UP => {
                let start_lower = {
                    let world = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world;
                    world.bridge_globals_mut().bridge_is_up[index] = 1;
                    let need_up = world.bridge_globals().bridge_need_up[index];
                    let b = world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    b.timer = b.timer.wrapping_sub(time as i32);
                    if b.timer < 0 || shut {
                        if need_up == 0 {
                            b.timer = b.timer.wrapping_add(b.lower_time);
                            b.state = BRIDGE_LOWERING;
                            b.angle = div(mul(b.timer as f32, b.max_angle), b.lower_time as f32);
                            Some(b.sound_lower)
                        } else {
                            b.timer = 0;
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some(sound_lower) = start_lower {
                    self.bridge_play_sound(sound, sound_lower, true, false)?;
                }
            }
            BRIDGE_LOWERING => {
                let reached_down = {
                    let world = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world;
                    world.bridge_globals_mut().bridge_is_up[index] = 0;
                    let b = world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    b.timer = b.timer.wrapping_sub(time as i32);
                    if b.timer > 0 && !shut {
                        b.angle = div(mul(b.timer as f32, b.max_angle), b.lower_time as f32);
                        None
                    } else {
                        b.timer = b.timer.wrapping_add(b.down_time);
                        b.state = BRIDGE_DOWN;
                        b.angle = 0.0;
                        Some(b.sound_down)
                    }
                };
                if let Some(sound_down) = reached_down {
                    self.bridge_play_sound(sound, sound_down, false, false)?;
                    self.bridge_set_sound_on(signal_sound, false, false)?;
                    let b = self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    b.set_phase(7);
                    if let Some(coll) = b.nadparnik_coll.as_mut() {
                        self.collision
                            .dyn_erase(coll)
                            .map_err(|error| format!("C_bridge::AI DynErase: {error:?}"))?;
                        b.nadparnik_inserted = false;
                    }
                }
            }
            _ => {
                let start_signal = {
                    let world = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world;
                    world.bridge_globals_mut().bridge_is_up[index] = 0;
                    let need_up = world.bridge_globals().bridge_need_up[index];
                    let b = world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
                    if !shut {
                        b.timer = b.timer.wrapping_sub(time as i32);
                        if need_up != 0 {
                            b.timer = b.signal_time;
                            b.blink_timer = 600;
                            b.state = BRIDGE_SIGNAL;
                            Some(b.sound_signal)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                if let Some(sound_signal) = start_signal {
                    self.bridge_play_sound(signal_sound, sound_signal, true, false)?;
                    self.loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .bridge_mut(actor)
                        .map_err(|error| format!("C_bridge::AI: {error:?}"))?
                        .set_phase(1);
                }
            }
        }

        let turn = {
            let b = self
                .loader
                .as_ref()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge(actor)
                .map_err(|error| format!("C_bridge::AI: {error:?}"))?;
            (b.last_angle != b.angle).then_some((b.reverse, b.angle))
        };
        if let Some((reverse, angle)) = turn {
            let (a0, a1) = if reverse {
                (angle, -angle)
            } else {
                (-angle, angle)
            };
            self.arena
                .set_frame_direction(actor_frame, [0.0, 0.0, 1.0], a0)
                .map_err(|error| format!("C_bridge::AI frame->SetDir: {error:?}"))?;
            self.arena
                .set_frame_direction(other_frame, [0.0, 0.0, 1.0], a1)
                .map_err(|error| format!("C_bridge::AI other_frame->SetDir: {error:?}"))?;
            self.arena
                .update_frame(actor_frame)
                .map_err(|error| format!("C_bridge::AI frame->Update: {error:?}"))?;
            self.arena
                .update_frame(other_frame)
                .map_err(|error| format!("C_bridge::AI other_frame->Update: {error:?}"))?;
            self.loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::AI: {error:?}"))?
                .last_angle = angle;
        }
        Ok(())
    }

    /// GAME `0x568540` `C_bridge::Update(uint time)`.
    pub fn bridge_update_in_session(
        &mut self,
        actor: ActorReferenceId,
        time: u32,
    ) -> Result<(), String> {
        let (actor_frame, other_frame, colls, other_colls) = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world;
            let frame_ref = world
                .state(actor)
                .map_err(|error| format!("C_bridge::Update state: {error:?}"))?
                .frame
                .ok_or("C_bridge::Update: missing actor frame")?;
            let b = world
                .bridge(actor)
                .map_err(|error| format!("C_bridge::Update: {error:?}"))?;
            let other_ref = b
                .other_frame
                .ok_or("C_bridge::Update: missing other_frame")?;
            (
                FrameKey(frame_ref.identity()),
                FrameKey(other_ref.identity()),
                b.colls.clone(),
                b.other_colls.clone(),
            )
        };

        self.update_bridge_leaf_colls(actor_frame, &colls)?;
        self.update_bridge_leaf_colls(other_frame, &other_colls)?;

        // Semaphore light blinking (`0x5687dc..0x568937`).
        let light_states: Option<[Option<(FrameKey, bool)>; 6]> = {
            let b = self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_mut(actor)
                .map_err(|error| format!("C_bridge::Update: {error:?}"))?;
            if b.blink_timer != 0 {
                b.blink_timer = b.blink_timer.wrapping_sub(time as i32);
                if b.blink_timer <= 0 {
                    if b.state == BRIDGE_DOWN {
                        b.blink_timer = 0;
                        Some(
                            b.lights
                                .map(|opt| opt.map(|r| (FrameKey(r.identity()), false))),
                        )
                    } else {
                        b.blink_timer = b.blink_timer.wrapping_add(600);
                        if b.blink_timer == 0 {
                            b.blink_timer = 1;
                        }
                        b.blink = !b.blink;
                        let blink = b.blink;
                        Some(std::array::from_fn(|idx| {
                            b.lights[idx].map(|r| {
                                (FrameKey(r.identity()), if idx < 3 { !blink } else { blink })
                            })
                        }))
                    }
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(states) = light_states {
            for (key, on) in states.into_iter().flatten() {
                self.arena
                    .set_frame_on(key, u32::from(on))
                    .map_err(|error| format!("C_bridge::Update light SetOn({on}): {error:?}"))?;
            }
        }

        let (index, wait_time) = {
            let b = self
                .loader
                .as_ref()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge(actor)
                .map_err(|error| format!("C_bridge::Update: {error:?}"))?;
            (b.index, b.wait_time)
        };
        if index == 0 {
            return Ok(());
        }

        // Steamship sailing (`0x568943..0x5694e4`).
        let dt = mul(time as f32, f32::from_bits(0x3a83_126f)); // 0.001f
        let need_up = {
            let globals = self
                .loader
                .as_mut()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_globals_mut();
            let prev = globals.bridge_need_up;
            globals.bridge_need_up = [0, 0];
            prev
        };

        for i in 0..PARNIKS {
            let (mut node, route, mut speed, mut pos) = {
                let ship = &mut self
                    .loader
                    .as_mut()
                    .ok_or("C_bridge: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .bridge_globals_mut()
                    .parnik[i];
                let node = ship.node as usize;
                ship.last_node = ship.node;
                (node, ship.route as usize, ship.speed, ship.pos)
            };
            let dist = self
                .loader
                .as_ref()
                .ok_or("C_bridge: no loaded mission actors")?
                .content
                .actors
                .world
                .bridge_globals()
                .uzly_dist[route][node];
            let step = div(speed, dist);
            pos = add(mul(dt, step), pos);
            if pos > 1.0 {
                pos = div(sub(pos, 1.0), step);
                node += 1;
                if node >= PARNIK_NODES - 1 {
                    node = 0;
                    pos = 0.0;
                    let roll = self
                        .game_inline
                        .random_source()
                        .next_raw()
                        .ok_or("C_bridge::Update parnik rnd(2): CRT random stream is gone")?;
                    let new_route = (roll % 2) + if i != 0 { 2 } else { 0 };
                    let ship = &mut self
                        .loader
                        .as_mut()
                        .ok_or("C_bridge: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .bridge_globals_mut()
                        .parnik[i];
                    ship.route = new_route;
                    ship.speed = 5.0;
                    speed = 5.0;
                }
                // Note: Game.exe 0x568a1b keeps local `route` (pre-wrap) for
                // the rest of this tick!
                let next_dist = self
                    .loader
                    .as_ref()
                    .ok_or("C_bridge: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .bridge_globals()
                    .uzly_dist[route][node];
                pos = mul(div(speed, next_dist), pos);
            }
            let (need, ship_sound, ship_model, pt, dir) = {
                let globals = self
                    .loader
                    .as_mut()
                    .ok_or("C_bridge: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .bridge_globals_mut();
                globals.parnik[i].node = node as u32;
                globals.parnik[i].pos = pos;
                let where_pos = add(node as f32, pos);
                let mut stop = wait_time != 0;
                let tag = (i + 1) as i32;
                if globals.bridge_obsazen[0] == tag {
                    globals.bridge_obsazen[0] = 0;
                }
                if globals.bridge_obsazen[1] == tag {
                    globals.bridge_obsazen[1] = 0;
                }
                if globals.most_obsazen[0] == tag {
                    globals.most_obsazen[0] = 0;
                }
                if globals.most_obsazen[1] == tag {
                    globals.most_obsazen[1] = 0;
                }
                if globals.most_obsazen[2] == tag {
                    globals.most_obsazen[2] = 0;
                }
                let mut need = 0xffffusize;
                match route {
                    0 => {
                        if where_pos > f32::from_bits(0x3f38_51ec)
                            && where_pos < f32::from_bits(0x3fa6_6666)
                        {
                            globals.bridge_need_up[0] |= 1 << i;
                            need = 0;
                        }
                        if where_pos > f32::from_bits(0x3f6b_851f)
                            && where_pos < 1.0
                            && globals.bridge_is_up[0] == 0
                        {
                            stop = true;
                        }
                        if where_pos > f32::from_bits(0x3f19_999a) {
                            if where_pos < f32::from_bits(0x3f99_999a)
                                && globals.bridge_obsazen[0] != 0
                            {
                                stop = true;
                            }
                            if where_pos < 2.0 && globals.bridge_obsazen[0] == 0 {
                                globals.bridge_obsazen[0] = tag;
                            }
                        }
                        if where_pos > 4.0 {
                            if where_pos < 4.5 && globals.most_obsazen[0] != 0 {
                                stop = true;
                            }
                            if where_pos < 5.0 && globals.most_obsazen[0] == 0 {
                                globals.most_obsazen[0] = tag;
                            }
                        }
                    }
                    1 => {
                        if where_pos > 4.0 && where_pos < f32::from_bits(0x40a6_6666) {
                            globals.bridge_need_up[0] |= 1 << i;
                            need = 0;
                        }
                        if where_pos > f32::from_bits(0x4099_47ae)
                            && where_pos < 5.0
                            && globals.bridge_is_up[0] == 0
                        {
                            stop = true;
                        }
                        if where_pos > 4.0 {
                            if where_pos < 5.0 && globals.bridge_obsazen[0] != 0 {
                                stop = true;
                            }
                            if where_pos < f32::from_bits(0x40a9_999a)
                                && globals.bridge_obsazen[0] == 0
                            {
                                globals.bridge_obsazen[0] = tag;
                            }
                        }
                    }
                    2 => {
                        if where_pos > f32::from_bits(0x408c_cccd)
                            && where_pos < f32::from_bits(0x40a6_6666)
                        {
                            globals.bridge_need_up[1] |= 1 << i;
                            need = 1;
                        }
                        if where_pos > f32::from_bits(0x409b_3333)
                            && where_pos < 5.0
                            && globals.bridge_is_up[1] == 0
                        {
                            stop = true;
                        }
                        if where_pos > f32::from_bits(0x4086_6666) {
                            if where_pos < f32::from_bits(0x40a6_6666)
                                && globals.bridge_obsazen[1] != 0
                            {
                                stop = true;
                            }
                            if where_pos < f32::from_bits(0x40ac_cccd)
                                && globals.bridge_obsazen[1] == 0
                            {
                                globals.bridge_obsazen[1] = tag;
                            }
                        }
                        if where_pos > 0.5 {
                            if where_pos < 1.0 && globals.most_obsazen[0] != 0 {
                                stop = true;
                            }
                            if where_pos < 1.5 && globals.most_obsazen[0] == 0 {
                                globals.most_obsazen[0] = tag;
                            }
                        }
                    }
                    3 => {
                        if where_pos > f32::from_bits(0x3e99_999a)
                            && where_pos < f32::from_bits(0x3fa6_6666)
                        {
                            globals.bridge_need_up[1] |= 1 << i;
                            need = 1;
                        }
                        if where_pos > 0.75 && where_pos < 1.0 && globals.bridge_is_up[1] == 0 {
                            stop = true;
                        }
                        if where_pos > f32::from_bits(0x3e99_999a) {
                            if where_pos < f32::from_bits(0x3f99_999a)
                                && globals.bridge_obsazen[1] != 0
                            {
                                stop = true;
                            }
                            if where_pos < 2.0 && globals.bridge_obsazen[1] == 0 {
                                globals.bridge_obsazen[1] = tag;
                            }
                        }
                        if where_pos > 4.0 {
                            if where_pos < 5.0 && globals.most_obsazen[0] != 0 {
                                stop = true;
                            }
                            if where_pos < 5.5 && globals.most_obsazen[0] == 0 {
                                globals.most_obsazen[0] = tag;
                            }
                        }
                    }
                    _ => {}
                }

                if stop {
                    speed = sub(speed, dt);
                    if speed < 0.0 {
                        speed = 0.0;
                    }
                } else {
                    speed = add(speed, dt);
                    if speed > 5.0 {
                        speed = 5.0;
                    }
                }
                globals.parnik[i].speed = speed;

                let len = globals.uzly_dist[route][node];
                let u0 = globals.uzly[route][node];
                let u1 = globals.uzly[route][node + 1];
                let pt = bridge_hermite_point(u0.pos, u0.dir, u1.pos, u1.dir, len, pos);
                let t_next = add(pos, f32::from_bits(0x3c23_d70a)); // 0.01f
                let pt2 = bridge_hermite_point(u0.pos, u0.dir, u1.pos, u1.dir, len, t_next);
                let raw_dir = [0, 1, 2].map(|k| sub(pt2[k], pt[k]));
                let dir = bridge_parnik_dir_normalize(raw_dir);
                (
                    need,
                    globals.parnik[i].sound,
                    globals.parnik[i].model,
                    pt,
                    dir,
                )
            };

            if need < 2 && need_up[need] == 0 {
                if let Some(horn) = ship_sound {
                    self.bridge_play_sound(horn, SOUND_PARNIK_HORN, false, true)?;
                }
            }
            if let Some(model) = ship_model {
                let ship_pos = [0, 1, 2].map(|k| sub(pt[k], mul(dir[k], 30.0)));
                self.arena
                    .set_frame_position(model, ship_pos)
                    .map_err(|error| format!("C_bridge::Update parnik[{i}] SetPos: {error:?}"))?;
                self.arena
                    .set_frame_direction(model, dir, 0.0)
                    .map_err(|error| format!("C_bridge::Update parnik[{i}] SetDir: {error:?}"))?;
                self.arena
                    .update_frame(model)
                    .map_err(|error| format!("C_bridge::Update parnik[{i}] Update: {error:?}"))?;
            }
        }
        Ok(())
    }

    /// GAME `0x56a7b0` (RVA `0x16a7b0`) `C_bridge::ShutDown(bool shut)` over
    /// the session's world and `gifCollision`.
    pub fn bridge_shut_down_in_session(
        &mut self,
        actor: ActorReferenceId,
        shut: bool,
    ) -> Result<(), String> {
        self.loader
            .as_mut()
            .ok_or("C_bridge::ShutDown: no loaded mission actors")?
            .content
            .actors
            .world
            .bridge_shut_down(&mut self.collision, actor, shut)
    }

    /// GAME `0x56a600` (RVA `0x16a600`) `C_bridge::GameDone` over the session's
    /// world, arena, and `gifCollision`.
    pub fn bridge_game_done_in_session(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        self.loader
            .as_mut()
            .ok_or("C_bridge::GameDone: no loaded mission actors")?
            .content
            .actors
            .world
            .bridge_game_done(&mut self.arena, &mut self.collision, actor)
    }

    /// Read-only census of every `C_bridge` actor in the loaded mission for
    /// host probe diagnostics (no side effects).
    pub fn bridge_census(&self) -> Option<BridgeCensus> {
        let loader = self.loader.as_ref()?;
        let scene = self.scene().ok().flatten()?;
        let world = &loader.content.actors.world;
        let mut entries = Vec::new();
        let mut scratch = Vec::new();
        for actor in world
            .source(crate::actor_world::ActorSource::Primary)
            .iter()
            .flatten()
            .copied()
        {
            let Ok(state) = world.state(actor) else {
                continue;
            };
            if state.vtable != ActorVtable::Bridge {
                continue;
            }
            let Ok(bridge) = world.bridge(actor) else {
                continue;
            };
            let (name, leaf_colls, starts_with_l) = match state.frame {
                Some(frame_ref) => {
                    let key = FrameKey(frame_ref.identity());
                    let name = self
                        .arena
                        .frame(key)
                        .map(|f| f.name_bytes.clone())
                        .unwrap_or_default();
                    let starts_with_l = name.first() == Some(&b'L');
                    let colls = self.collision.find_colls_by_frame(key, &mut scratch);
                    (name, colls, starts_with_l)
                }
                None => (Vec::new(), 0, false),
            };
            let (other_frame_name, other_leaf_colls) = match bridge.other_frame {
                Some(other_ref) => {
                    let key = FrameKey(other_ref.identity());
                    let other_name = self.arena.frame(key).map(|f| f.name_bytes.clone()).ok();
                    let colls = self.collision.find_colls_by_frame(key, &mut scratch);
                    (other_name, colls)
                }
                None => (None, 0),
            };
            let (light_names, over_name) = if starts_with_l {
                (&BRIDGE_LIGHT_NAMES_L, BRIDGE_OVER_NAME_L)
            } else {
                (&BRIDGE_LIGHT_NAMES_OTHER, BRIDGE_OVER_NAME_OTHER)
            };
            let lights_found = light_names
                .iter()
                .filter(|&&n| {
                    matches!(
                        self.arena.scene_find_frame(
                            scene,
                            Some(n),
                            ENUMF_VISUAL,
                            MAX_LOOKUP_VISITS
                        ),
                        Ok(Some(_))
                    )
                })
                .count();
            let over_found = matches!(
                self.arena
                    .scene_find_frame(scene, Some(over_name), ENUMF_DUMMY, MAX_LOOKUP_VISITS),
                Ok(Some(_))
            );
            entries.push(BridgeCensusEntry {
                name,
                index: bridge.index,
                other_frame_name,
                leaf_colls,
                other_leaf_colls,
                lights_found,
                over_found,
            });
        }
        let parnik_def_bytes = self
            .installation
            .read_optional(BRIDGE_PARNIK_DEF_PATH)
            .ok()
            .flatten()
            .map(|b| b.len());
        let lodriver_predicted = if entries.iter().any(|e| e.index != 0) {
            Some(
                match self.caches.predict_model_open(
                    &self.arena,
                    &self.installation,
                    BRIDGE_LODRIVER_MODEL,
                    |_, _| Ok(()),
                ) {
                    Ok(ModelOpenPrediction::Cached(())) => "cached".into(),
                    Ok(ModelOpenPrediction::Loaded { path, .. }) => {
                        format!("loads {:?}", String::from_utf8_lossy(&path))
                    }
                    Ok(ModelOpenPrediction::Failed { result, .. }) => {
                        format!("fails {result:#010x}")
                    }
                    Err(error) => format!("error({error})"),
                },
            )
        } else {
            None
        };
        Some(BridgeCensus {
            entries,
            parnik_def_bytes,
            lodriver_predicted,
        })
    }

    fn collect_bridge_leaf_colls(
        &mut self,
        leaf: FrameKey,
        found: &mut Vec<PrimitiveId>,
    ) -> Result<Vec<BridgeCol>, String> {
        let leaf_wm = self
            .arena
            .world_matrix(leaf)
            .map_err(|error| format!("C_bridge::GameInit leaf GetMatrix: {error:?}"))?;
        let leaf_matrix = SMatrix {
            elements: leaf_wm.elements,
        };
        let (leaf_inv, _) = leaf_matrix
            .inverse()
            .map_err(|error| format!("C_bridge::GameInit leaf Invert: {error:?}"))?;

        self.collision.find_colls_by_frame(leaf, found);
        let mut out = Vec::with_capacity(found.len());
        let mut last_mat = SMatrix::identity();
        let mut last_inv = SMatrix::identity();
        for &primitive in found.iter() {
            if let Some(level) = self.collision.level_mut() {
                if let Some(
                    VolumeGeometry::XtObb {
                        matrix, inverse, ..
                    }
                    | VolumeGeometry::Obb {
                        matrix, inverse, ..
                    },
                ) = level.volume_geometry(primitive)
                {
                    let vol_mat = SMatrix { elements: matrix };
                    let vol_inv = SMatrix { elements: inverse };
                    last_inv = leaf_matrix.try_mul_affine(&vol_inv).map_err(|error| {
                        format!("C_bridge::GameInit leaf_matrix * vol.inv_matrix: {error:?}")
                    })?;
                    last_mat = vol_mat.try_mul_affine(&leaf_inv).map_err(|error| {
                        format!("C_bridge::GameInit vol.matrix * leaf_inv: {error:?}")
                    })?;
                }
                level.or_volume_flags(primitive, COLLHF_MOVING)?;
            }
            out.push(BridgeCol {
                primitive,
                matrix: last_mat,
                inv_matrix: last_inv,
            });
        }
        Ok(out)
    }

    fn update_bridge_leaf_colls(
        &mut self,
        leaf: FrameKey,
        colls: &[BridgeCol],
    ) -> Result<(), String> {
        let wm = self
            .arena
            .world_matrix(leaf)
            .map_err(|error| format!("C_bridge::Update leaf GetMatrix: {error:?}"))?;
        let wm = SMatrix {
            elements: wm.elements,
        };
        let (inv, _) = wm
            .inverse()
            .map_err(|error| format!("C_bridge::Update leaf Inverse: {error:?}"))?;
        if let Some(level) = self.collision.level_mut() {
            for col in colls {
                if matches!(
                    col.primitive.kind,
                    PrimitiveKind::XtObb | PrimitiveKind::Obb
                ) {
                    let new_inv = inv.try_mul_affine(&col.inv_matrix).map_err(|error| {
                        format!("C_bridge::Update inv * col.inv_matrix: {error:?}")
                    })?;
                    let new_mat = col
                        .matrix
                        .try_mul_affine(&wm)
                        .map_err(|error| format!("C_bridge::Update col.matrix * wm: {error:?}"))?;
                    level.set_volume_matrices(col.primitive, new_mat.elements, new_inv.elements)?;
                }
            }
        }
        Ok(())
    }

    fn bridge_create_sound(
        &mut self,
        scene: SceneKey,
        kind: SoundKind,
        parent: Option<FrameKey>,
        pos: Option<[f32; 3]>,
    ) -> Result<SoundKey, String> {
        let sound = self
            .driver
            .create_sound_frame(&mut self.arena, &self.resources, scene)
            .map_err(|failure| {
                let mut detail = format!("CreateFrame(FRAME_SOUND): {:?}", failure.error);
                if let Some(frame) = failure.frame {
                    if let Err(error) = self.arena.release(frame.frame()) {
                        detail.push_str(&format!("; releasing its frame: {error:?}"));
                    }
                }
                detail
            })?;
        let setup = (|| -> Result<(), String> {
            let audio = self
                .arena
                .host_sound_backend()
                .map_err(|error| format!("sound host backend: {error:?}"))?
                .audio
                .clone();
            let id = self
                .arena
                .sound(sound)
                .map_err(|error| format!("sound frame: {error:?}"))?
                .audio_id()
                .clone();
            audio
                .set_sound_kind(&id, kind)
                .map_err(|error| format!("I3D_sound::SetSoundType: {error}"))?;
            self.arena
                .link_frame(sound.frame(), parent, 0)
                .map_err(|error| format!("I3D_sound::LinkTo: {error:?}"))?;
            if let Some(pos) = pos {
                self.arena
                    .set_frame_position(sound.frame(), pos)
                    .map_err(|error| format!("I3D_sound::SetPos: {error:?}"))?;
            }
            audio
                .set_sound_outside_volume(&id, 0.0)
                .map_err(|error| format!("I3D_sound::SetOutVol: {error}"))?;
            audio
                .set_sound_volume(&id, 1.0)
                .map_err(|error| format!("I3D_sound::SetVolume: {error}"))?;
            audio
                .set_sound_range(&id, [20.0, 50.0, 0.0, 0.0])
                .map_err(|error| format!("I3D_sound::SetRange: {error}"))?;
            self.arena
                .update_frame(sound.frame())
                .map_err(|error| format!("I3D_sound::Update(frame): {error:?}"))?;
            audio
                .update_sound(&id)
                .map_err(|error| format!("I3D_sound::Update(audio): {error}"))?;
            self.bridge_set_sound_on(sound, false, false)?;
            Ok(())
        })();
        if let Err(error) = setup {
            let _ = self.arena.release(sound.frame());
            return Err(error);
        }
        Ok(sound)
    }

    fn bridge_set_sound_on(
        &mut self,
        sound: SoundKey,
        on: bool,
        immediate: bool,
    ) -> Result<(), String> {
        self.arena
            .set_frame_on(sound.frame(), u32::from(on))
            .map_err(|error| format!("I3D_frame::SetOn({on}): {error:?}"))?;
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| format!("sound host backend: {error:?}"))?
            .audio
            .clone();
        let id = self
            .arena
            .sound(sound)
            .map_err(|error| format!("sound frame: {error:?}"))?
            .audio_id()
            .clone();
        audio
            .set_sound_playback(&id, on, immediate)
            .map_err(|error| format!("I3D_sound::SetOn({on}, {immediate}): {error}"))
    }

    fn bridge_sound_is_playing(&self, sound: SoundKey) -> Result<bool, String> {
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| format!("sound host backend: {error:?}"))?
            .audio
            .clone();
        let id = self
            .arena
            .sound(sound)
            .map_err(|error| format!("sound frame: {error:?}"))?
            .audio_id()
            .clone();
        audio
            .sound_is_playing(&id, PlaybackQuery::Logical)
            .map_err(|error| format!("I3D_sound::IsPlaying(false): {error}"))
    }

    fn bridge_play_sound(
        &mut self,
        sound: SoundKey,
        sound_id: u32,
        looping: bool,
        immediate_on: bool,
    ) -> Result<(), String> {
        self.bridge_set_sound_on(sound, false, true)?;
        self.construct_sound_in_session(sound, sound_id)?;
        let audio = self
            .arena
            .host_sound_backend()
            .map_err(|error| format!("sound host backend: {error:?}"))?
            .audio
            .clone();
        let id = self
            .arena
            .sound(sound)
            .map_err(|error| format!("sound frame: {error:?}"))?
            .audio_id()
            .clone();
        audio
            .set_sound_looping(&id, looping)
            .map_err(|error| format!("I3D_sound::SetLoop({looping}): {error}"))?;
        self.bridge_set_sound_on(sound, true, immediate_on)
    }
}
