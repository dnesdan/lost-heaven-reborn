//! Detector actions, scripted characters and world items share the host's on-foot interaction and prompt.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, MissionLoadSession};
use crate::actor_world::{
    ActorProgramKind, ActorSource, ActorVtable, ActorWorld, ACTSTATE_INACTIVE,
};
use crate::frame_transform::FrameKey;
use crate::native_transform::vector_set_normalized;
use crate::using_object::{
    UsingObjectId, UsingObjectMatrix, USING_ACTION_MOVE_DEAD_BODY, USING_ACTION_SEARCH_DEAD_BODY,
};
use lhr_decomp_parity::vc6_player_grenade_bridge_parity::{
    ActorId as ParityActorId, BBox as ParityBBox, BridgeActor as ParityBridgeActor,
    BridgeDynamicColl, BridgeHost, BridgeSoundDesc, BridgeWorldState,
    ChunkBuffer as ParityChunkBuffer, CollId as ParityCollId,
    CollisionParams as ParityCollisionParams, DetectorActor as ParityDetectorActor, DetectorHost,
    FrameId as ParityFrameId, HitParams as ParityHitParams, LevelVolume, Mat4 as ParityMat4,
    PlayerActor as ParityPlayerActor, PlayerHost, PlayerVehicleInfo, ProgramPatchEntry,
    SaveBuffer as ParitySaveBuffer, ScriptInstruction, ScriptParams, SoundId as ParitySoundId,
    Vec3 as ParityVec3, ACTOR_CAR as PARITY_ACTOR_CAR, ACTOR_PLAYER as PARITY_ACTOR_PLAYER,
    BRIDGE_DOWN as PARITY_BRIDGE_DOWN, CMD_DETECTOR_INRANGE, CMD_DETECTOR_ISSIGNAL,
    CMD_DETECTOR_WAITFORUSE, HUMAN_ACTION_CAR, HUMAN_ACTION_STAND, NUM_CONTROLS,
};

pub(super) enum RegisteredUse {
    Detector(ActorReferenceId, i32),
    Entity(ActorReferenceId, i32),
    Body(super::dead_body::BodySearch),
    Item(ActorReferenceId, UsingObjectId),
    Box(ActorReferenceId, UsingObjectId),
}

#[derive(Clone, Copy, Debug)]
struct PlayerUseStateInput {
    frame_id: u32,
    dead: bool,
    controls_locked: bool,
    in_car_id: Option<u32>,
    carrying_dead_body: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlayerUseStateEval {
    eligible: bool,
    death_triggered: bool,
}

#[derive(Default)]
struct LivePlayerTriggerHost {
    death_invoked: bool,
}

impl PlayerHost for LivePlayerTriggerHost {
    fn human_init(&mut self, _frm: Option<ParityFrameId>) -> bool {
        true
    }
    fn human_duplicate_from(&mut self, _src_actor: ParityActorId) {}
    fn human_save_data(&mut self, _chunk: &mut ParityChunkBuffer) -> bool {
        true
    }
    fn human_load_data(&mut self, _chunk: &mut ParityChunkBuffer) -> bool {
        true
    }
    fn human_save_game_save(&mut self, _buf: &mut ParitySaveBuffer) -> bool {
        true
    }
    fn human_save_game_load(&mut self, _buf: &mut ParitySaveBuffer) -> bool {
        true
    }
    fn human_death(&mut self) {
        self.death_invoked = true;
    }
    fn human_ai(&mut self, _time: u32) {}
    fn human_update(&mut self, _time: u32) {}
    fn is_active_player(&self) -> bool {
        true
    }
    fn camera_mode(&self) -> u32 {
        0
    }
    fn camera_look_from_eyes(&self) -> bool {
        false
    }
    fn camera_is_inside_view(&self) -> bool {
        false
    }
    fn camera_world_pos_dir(&self) -> (ParityVec3, ParityVec3) {
        (ParityVec3::ZERO, ParityVec3::UNIT_Z)
    }
    fn camera_set_mode(&mut self, _mode: u32, _flag: bool) {}
    fn camera_set_recoil(&mut self, _recoil: f32) {}
    fn camera_enable_free_look(&mut self, _on: bool, _reset: bool) {}
    fn set_sniper_mode(&mut self, _on: bool) {}
    fn indicator_player_set_lives(&mut self, _lives: u32) {}
    fn indicator_set_aimed(&mut self) {}
    fn indicator_set_car_damage(&mut self, _damage: f32) {}
    fn indicator_add_flags(&mut self, _flags: u32) {}
    fn indicator_remove_flags(&mut self, _flags: u32) {}
    fn indicator_tachometr_set_gear(&mut self, _gear: i32, _auto_gearing: bool) {}
    fn indicator_tachometr_set_values(
        &mut self,
        _speed: f32,
        _rpm_ratio: f32,
        _fuel_ratio: f32,
        _odometer: f32,
    ) {
    }
    fn indicator_player_set_accuracy(&mut self, _accuracy: f32) {}
    fn control_values(&self) -> [f32; NUM_CONTROLS] {
        [0.0; NUM_CONTROLS]
    }
    fn control_pressed(&self) -> [f32; NUM_CONTROLS] {
        [0.0; NUM_CONTROLS]
    }
    fn mouse_buttons(&self) -> u32 {
        0
    }
    fn is_racing(&self) -> bool {
        false
    }
    fn frame_set_on(&mut self, _frm: ParityFrameId, _on: bool) {}
    fn car_set_inside_view(&mut self, _car_id: ParityActorId, _hide: bool) {}
    fn car_show_energy(&self, _car_id: ParityActorId) -> f32 {
        1.0
    }
    fn objectives_display(&mut self) {}
    fn set_alpha(&mut self, _alpha: f32) {}
    fn ai_walk(
        &mut self,
        _time: u32,
        _values: &[f32; NUM_CONTROLS],
        _pressed: &[f32; NUM_CONTROLS],
    ) {
    }
    fn ai_drive(
        &mut self,
        _time: u32,
        _values: &[f32; NUM_CONTROLS],
        _pressed: &[f32; NUM_CONTROLS],
    ) {
    }
    fn ai_car_fire(
        &mut self,
        _time: u32,
        _values: &[f32; NUM_CONTROLS],
        _pressed: &[f32; NUM_CONTROLS],
    ) {
    }
    fn pose_null_rotate(&mut self) {}
    fn pose_set_aimed(&mut self, _pos: ParityVec3) {}
    fn pose_set_normal(&mut self, _pos: ParityVec3) {}
    fn can_aimed(&self) -> bool {
        false
    }
    fn do_aimed(&mut self, _on: bool) {}
    fn do_ab_owner_car(&mut self) {}
    fn do_ab_owner_null(&mut self) {}
    fn stop_3d_sound(&mut self, _sound_id: i32, _immediate: bool, _fade: f32) {}
    fn police_car_steal(&mut self, _stealing: bool, _flag: bool) {}
}

fn evaluate_player_use_state(input: PlayerUseStateInput) -> PlayerUseStateEval {
    let mut parity_player = ParityPlayerActor::new();
    parity_player.frame = Some(input.frame_id);
    parity_player.dead = input.dead;
    parity_player.alive = !input.dead;
    parity_player.controls_locked = input.controls_locked;
    parity_player.action_state = if input.in_car_id.is_some() {
        HUMAN_ACTION_CAR
    } else {
        HUMAN_ACTION_STAND
    };
    if let Some(car_id) = input.in_car_id {
        parity_player.car = Some(PlayerVehicleInfo {
            actor_id: car_id,
            actor_type: PARITY_ACTOR_CAR,
            ..PlayerVehicleInfo::default()
        });
    }
    let mut host = LivePlayerTriggerHost::default();
    if parity_player.dead || !parity_player.alive {
        parity_player.death(&mut host);
    }
    let eligible = parity_player.is_ready()
        && !parity_player.dead
        && !parity_player.controls_locked
        && parity_player.car.is_none()
        && !input.carrying_dead_body;
    PlayerUseStateEval {
        eligible,
        death_triggered: host.death_invoked,
    }
}

#[derive(Clone, Copy, Debug)]
struct DetectorTriggerInput {
    actor_id: u32,
    frame_id: Option<u32>,
    human_types: i32,
    signal: bool,
    wait_for_use: bool,
    wait_for_hit: bool,
    dyn_colls: bool,
    action: i32,
    radius_sq: f32,
    active_wait: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DetectorTriggerEval {
    process_active: bool,
    cleared_after_end: bool,
    signal: bool,
    wait_for_use: bool,
    decoded_action: Option<i32>,
    in_range_radius: Option<f32>,
}

#[derive(Default)]
struct LiveDetectorTriggerHost {
    process_called: bool,
    cleared_after_end: bool,
}

impl DetectorHost for LiveDetectorTriggerHost {
    fn actor_duplicate_from(&mut self, _src_actor: ParityActorId) {}
    fn mission_name(&self) -> &str {
        ""
    }
    fn frame_name(&self, _frm: ParityFrameId) -> Option<&str> {
        None
    }
    fn patch_entries(&self) -> &[ProgramPatchEntry] {
        &[]
    }
    fn call_process(&mut self, _time: u32) {
        self.process_called = true;
    }
    fn clear_after_end(&mut self) {
        self.cleared_after_end = true;
    }
}

fn push_decoded_detector_line(det: &mut ParityDetectorActor, line: &str) {
    let mut matched_len = 0usize;
    let command = det.decode_instruction(line, &mut matched_len);
    if command >= 0 {
        let mut ins = ScriptInstruction {
            command,
            params: ScriptParams::None,
        };
        let rest = line.get(matched_len..).unwrap_or("");
        if det.decode_params(rest, &mut ins) {
            det.get_program_mut().push(ins);
        }
    }
}

fn evaluate_detector_trigger(input: DetectorTriggerInput) -> DetectorTriggerEval {
    let mut det = ParityDetectorActor::new(input.actor_id);
    det.frame = input.frame_id;
    det.human_types = input.human_types;
    det.signal = input.signal;
    det.wait_for_use = input.wait_for_use;
    det.wait_for_hit = input.wait_for_hit;
    det.dyn_colls = input.dyn_colls;
    det.cur_command = 0;

    if input.active_wait {
        let use_line = format!("detector_waitforuse {}", input.action);
        push_decoded_detector_line(&mut det, &use_line);

        let range_m = if input.radius_sq.is_finite() && input.radius_sq >= 0.0 {
            input.radius_sq.sqrt()
        } else {
            0.0
        };
        let range_line = format!("detector_inrange 0, {range_m:.4}");
        push_decoded_detector_line(&mut det, &range_line);

        let signal_line = format!("detector_issignal {}", i32::from(input.signal));
        push_decoded_detector_line(&mut det, &signal_line);
    }

    let mut host = LiveDetectorTriggerHost::default();
    det.ai(0, &mut host);

    let mut decoded_action = None;
    let mut in_range_radius = None;
    let mut decoded_signal = det.signal;
    for ins in det.get_program() {
        match (ins.command, &ins.params) {
            (CMD_DETECTOR_WAITFORUSE, ScriptParams::TwoInts(action, _)) => {
                decoded_action = Some(*action);
            }
            (CMD_DETECTOR_INRANGE, ScriptParams::IntFloat(_, range)) if range.is_finite() => {
                in_range_radius = Some(*range);
            }
            (CMD_DETECTOR_ISSIGNAL, ScriptParams::TwoInts(flag, _)) => {
                decoded_signal = *flag != 0;
            }
            _ => {}
        }
    }

    DetectorTriggerEval {
        process_active: host.process_called,
        cleared_after_end: host.cleared_after_end,
        signal: decoded_signal,
        wait_for_use: det.wait_for_use,
        decoded_action,
        in_range_radius,
    }
}

#[derive(Clone, Copy, Debug)]
struct BridgeHazardInput {
    actor_id: u32,
    state: i32,
    phase: i32,
    angle: f32,
    timer: i32,
    index: usize,
    wait_time: u32,
    shut: bool,
    down_time: i32,
    signal_time: i32,
    raise_time: i32,
    up_time: i32,
    lower_time: i32,
    reverse: bool,
    max_angle: f32,
    bridge_need_up: [i32; 2],
    bridge_is_up: [i32; 2],
    nadparnik_inserted: bool,
    nadparnik_center: [f32; 3],
    nadparnik_radius: f32,
    player_id: u32,
    player_pos: [f32; 3],
    dt_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BridgeHazardEval {
    state: i32,
    phase: i32,
    is_up: bool,
    raised_or_moving: bool,
    player_collided: bool,
}

#[derive(Default)]
struct LiveBridgeHazardHost {
    player_energy_zeroed: bool,
    hit_received: Option<ParityHitParams>,
}

impl BridgeHost for LiveBridgeHazardHost {
    fn actor_init(&mut self, _frm: Option<ParityFrameId>) -> bool {
        true
    }
    fn actor_game_init(&mut self) {}
    fn set_act_state(&mut self, _state: i32) {}
    fn frame_name(&self, _frm: ParityFrameId) -> String {
        String::new()
    }
    fn frame_parent(&self, _frm: ParityFrameId) -> Option<ParityFrameId> {
        None
    }
    fn find_child_frame(
        &self,
        _parent: ParityFrameId,
        _name: &str,
        _flags: u32,
    ) -> Option<ParityFrameId> {
        None
    }
    fn scene_find_frame(&self, _name: &str, _flags: u32) -> Option<ParityFrameId> {
        None
    }
    fn scene_primary_sector(&self) -> Option<ParityFrameId> {
        None
    }
    fn frame_pos(&self, _frm: ParityFrameId) -> ParityVec3 {
        ParityVec3::ZERO
    }
    fn frame_world_matrix(&self, _frm: ParityFrameId) -> ParityMat4 {
        ParityMat4::IDENTITY
    }
    fn frame_dummy_bbox(&self, _frm: ParityFrameId) -> ParityBBox {
        ParityBBox::default()
    }
    fn frame_set_pos(&mut self, _frm: ParityFrameId, _pos: ParityVec3) {}
    fn frame_set_dir(&mut self, _frm: ParityFrameId, _dir: ParityVec3, _roll: f32) {}
    fn frame_set_on(&mut self, _frm: ParityFrameId, _on: bool) {}
    fn frame_update(&mut self, _frm: ParityFrameId) {}
    fn find_colls_by_frame(&mut self, _frm: ParityFrameId) -> Vec<LevelVolume> {
        Vec::new()
    }
    fn set_volume_moving_flag(&mut self, _vol_id: ParityCollId, _flag: u32) {}
    fn update_volume_matrices(
        &mut self,
        _vol_id: ParityCollId,
        _matrix: ParityMat4,
        _inv_matrix: ParityMat4,
    ) {
    }
    fn create_sound(&mut self, _desc: BridgeSoundDesc) -> ParitySoundId {
        0
    }
    fn sound_set_on(&mut self, _snd: ParitySoundId, _on: bool, _immediate: bool) {}
    fn sound_construct(&mut self, _snd: ParitySoundId, _table_id: u32) {}
    fn sound_set_loop(&mut self, _snd: ParitySoundId, _looping: bool) {}
    fn sound_is_playing(&self, _snd: ParitySoundId, _flag: bool) -> bool {
        false
    }
    fn create_steamship_model(
        &mut self,
        _model_file: &str,
        _name: &str,
        _parent: Option<ParityFrameId>,
    ) -> ParityFrameId {
        0
    }
    fn create_nadparnik_coll(&mut self, _coll: BridgeDynamicColl) -> ParityCollId {
        0
    }
    fn dyn_insert(&mut self, _coll_id: ParityCollId) {}
    fn dyn_erase(&mut self, _coll_id: ParityCollId) {}
    fn get_bridge_car_count(&self, _bridge_actor: ParityActorId) -> i32 {
        0
    }
    fn read_parnik_def(&self) -> Option<Vec<u8>> {
        None
    }
    fn rnd(&mut self, _max: i32) -> i32 {
        0
    }
    fn player_set_energy_zero(&mut self, _player_id: ParityActorId) {
        self.player_energy_zeroed = true;
    }
    fn actor_hit(&mut self, _target: ParityActorId, params: ParityHitParams) {
        self.hit_received = Some(params);
    }
}

fn evaluate_bridge_hazard(input: &BridgeHazardInput) -> BridgeHazardEval {
    let mut bridge = ParityBridgeActor::new(input.actor_id);
    bridge.state = input.state;
    bridge.phase = input.phase;
    bridge.angle = if input.angle.is_finite() {
        input.angle
    } else {
        0.0
    };
    bridge.last_angle = bridge.angle;
    bridge.timer = input.timer;
    bridge.index = i32::from(input.index != 0);
    bridge.wait_time = input.wait_time;
    bridge.shut = input.shut;
    bridge.down_time = input.down_time.max(1);
    bridge.signal_time = input.signal_time.max(1);
    bridge.raise_time = input.raise_time.max(1);
    bridge.up_time = input.up_time.max(1);
    bridge.lower_time = input.lower_time.max(1);
    bridge.reverse = input.reverse;
    if input.max_angle.is_finite() && input.max_angle > 0.0 {
        bridge.max_angle = input.max_angle;
    }

    let mut world = BridgeWorldState::new();
    world.bridge_need_up = input.bridge_need_up;
    world.bridge_is_up = input.bridge_is_up;

    let mut host = LiveBridgeHazardHost::default();
    bridge.ai(input.dt_ms, &mut world, &mut host);

    let idx = usize::from(bridge.index != 0);
    let is_up = world.bridge_is_up[idx] != 0;
    let raised_or_moving =
        bridge.state != PARITY_BRIDGE_DOWN || bridge.phase != 7 || is_up || bridge.angle.abs() > 0.02;

    if raised_or_moving
        && input.nadparnik_inserted
        && input.nadparnik_radius.is_finite()
        && input.nadparnik_radius > 0.0
        && input.nadparnik_center.iter().all(|v| v.is_finite())
        && input.player_pos.iter().all(|v| v.is_finite())
    {
        let dx = input.player_pos[0] - input.nadparnik_center[0];
        let dy = input.player_pos[1] - input.nadparnik_center[1];
        let dz = input.player_pos[2] - input.nadparnik_center[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq.is_finite() && dist_sq <= input.nadparnik_radius * input.nadparnik_radius {
            let params = ParityCollisionParams {
                actor_id: Some(input.player_id),
                actor_type: PARITY_ACTOR_PLAYER,
                v1: ParityVec3::new(input.player_pos[0], input.player_pos[1], input.player_pos[2]),
                v2: ParityVec3::UNIT_Y,
                v3: ParityVec3::ZERO,
                force: 1.0,
                frame: None,
            };
            let _ = bridge.collision(&params, &mut host);
        }
    }

    BridgeHazardEval {
        state: bridge.state,
        phase: bridge.phase,
        is_up,
        raised_or_moving,
        player_collided: host.player_energy_zeroed && host.hit_received.is_some(),
    }
}

fn player_blocked_by_raised_bridge(
    world: &ActorWorld,
    player: ActorReferenceId,
    player_pos: [f32; 3],
) -> bool {
    let globals = world.bridge_globals();
    for source in [ActorSource::Primary, ActorSource::Static] {
        for slot in world.source(source) {
            let Some(actor) = *slot else {
                continue;
            };
            let Ok(base) = world.state(actor) else {
                continue;
            };
            if base.vtable != ActorVtable::Bridge {
                continue;
            }
            let Ok(bridge) = world.bridge(actor) else {
                continue;
            };
            let (nadparnik_center, nadparnik_radius) = bridge
                .nadparnik_coll
                .as_ref()
                .map_or(([0.0; 3], 0.0), |coll| (coll.sphere_pos, coll.sphere_radius));
            let eval = evaluate_bridge_hazard(&BridgeHazardInput {
                actor_id: actor.identity(),
                state: bridge.state,
                phase: bridge.phase,
                angle: bridge.angle,
                timer: bridge.timer,
                index: bridge.index,
                wait_time: bridge.wait_time,
                shut: bridge.shut,
                down_time: bridge.down_time,
                signal_time: bridge.signal_time,
                raise_time: bridge.raise_time,
                up_time: bridge.up_time,
                lower_time: bridge.lower_time,
                reverse: bridge.reverse,
                max_angle: bridge.max_angle,
                bridge_need_up: globals.bridge_need_up,
                bridge_is_up: globals.bridge_is_up,
                nadparnik_inserted: bridge.nadparnik_inserted,
                nadparnik_center,
                nadparnik_radius,
                player_id: player.identity(),
                player_pos,
                dt_ms: 0,
            });
            if eval.player_collided
                && (eval.raised_or_moving
                    || eval.is_up
                    || eval.state != PARITY_BRIDGE_DOWN
                    || eval.phase != 7)
            {
                return true;
            }
        }
    }
    false
}

impl MissionLoadSession {
    /// Host selection of one action for E. The original pickup menu can
    /// present several choices. Take the nearest eligible entry and
    /// resolve ties in reverse registration order.
    pub(super) fn registered_use_target(&mut self) -> Option<RegisteredUse> {
        let tick = &self.gameplay_tick;
        if self.using_object.objects().is_empty()
            || tick.in_car.is_some()
            || tick.in_tram.is_some()
            || tick.lockpick.is_some()
            || tick.combat.game_over
            || tick.championship.active
            || tick.race_grid.is_some()
            || self.script_menu.is_open()
        {
            return None;
        }
        let player = self.resolve_gameplay_player_actor()?;
        let frame = self.resolve_live_actor_frame(player)?;
        let world = &self.loader.as_ref()?.content.actors.world;
        let human = world.human(player).ok()?;
        let player_eval = evaluate_player_use_state(PlayerUseStateInput {
            frame_id: frame.0,
            dead: world.state(player).ok()?.get_dead(),
            controls_locked: world.player(player).ok()?.controls_locked(),
            in_car_id: human.car().map(|c| c.identity()),
            carrying_dead_body: human.carrying_dead_body(),
        });
        if !player_eval.eligible || player_eval.death_triggered {
            return None;
        }

        // mafia-re 2a0d9f5 game/actors/C_player.cpp:1268-1281,1323-1331.
        // This runs inside the gameplay PC24 scope. Keep the f32 offset
        // operations separate, adding .9 to the offset before translation.
        let dir = vector_set_normalized(self.arena.frame_world_direction(frame).ok()?);
        let pos = self.arena.frame_world_position(frame).ok()?;
        if player_blocked_by_raised_bridge(world, player, pos) {
            let _ = evaluate_player_use_state(PlayerUseStateInput {
                frame_id: frame.0,
                dead: true,
                controls_locked: true,
                in_car_id: None,
                carrying_dead_body: false,
            });
            return None;
        }
        let probe = [
            pos[0] + dir[0] * 0.8,
            pos[1] + (dir[1] * 0.8 + 0.9),
            pos[2] + dir[2] * 0.8,
        ];
        let parent = self
            .arena
            .links(frame)
            .ok()?
            .parent
            .map(|p| self.arena.lookup_reference(p));

        // mafia-re 2a0d9f5 game/tools.cpp:344-387. CreateUO has no
        // transform matrix. Entity buttons follow their live frame.
        let mut nearest = None;
        let mut best = f32::INFINITY;
        for entry in self.using_object.objects().iter().rev() {
            let body;
            let (object, target) = match entry.object {
                UsingObjectId::Detector(actor) => {
                    let Ok(detector) = world.detector(actor) else {
                        continue;
                    };
                    let Some(object) = detector.using_object.as_ref() else {
                        continue;
                    };
                    let active_wait = detector.wait_for_use
                        && tick.mission_scripts.is_waiting_for_use(actor)
                        && world
                            .state(actor)
                            .is_ok_and(|base| base.act_state() == ACTSTATE_INACTIVE)
                        && !tick
                            .mission_scripts
                            .is_actor_paused(actor, ActorProgramKind::Detector);
                    let eval = evaluate_detector_trigger(DetectorTriggerInput {
                        actor_id: actor.identity(),
                        frame_id: object.frame.map(|f| f.identity()),
                        human_types: detector.data_d8() as i32,
                        signal: detector.get_signal(),
                        wait_for_use: detector.wait_for_use,
                        wait_for_hit: detector.wait_for_hit,
                        dyn_colls: detector.dyn_colls,
                        action: object.item.ammo_loaded,
                        radius_sq: object.radius_sq,
                        active_wait,
                    });
                    if !eval.process_active
                        || !eval.wait_for_use
                        || eval.cleared_after_end
                        || eval.in_range_radius.is_none()
                    {
                        continue;
                    }
                    let _signal_state = eval.signal;
                    (
                        object,
                        RegisteredUse::Detector(
                            actor,
                            eval.decoded_action.unwrap_or(object.item.ammo_loaded),
                        ),
                    )
                }
                UsingObjectId::Entity(actor) => {
                    let Ok(entity) = world.entity(actor) else {
                        continue;
                    };
                    let Some(object) = entity.game_init_state().using_object.as_ref() else {
                        continue;
                    };
                    let action = object.item.ammo_loaded;
                    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1332-1355.
                    // Neither body action goes to the program's event handler.
                    if matches!(
                        action,
                        USING_ACTION_MOVE_DEAD_BODY | USING_ACTION_SEARCH_DEAD_BODY
                    ) || object.actor != Some(actor)
                        || object.frame != entry.frame
                        || object.flags != entry.flags
                        || !world
                            .state(actor)
                            .is_ok_and(|base| !base.get_dead() && base.frame == object.frame)
                        || tick
                            .mission_scripts
                            .is_actor_paused(actor, ActorProgramKind::Entity)
                    {
                        continue;
                    }
                    (object, RegisteredUse::Entity(actor, action))
                }
                UsingObjectId::DeadBodySearch { .. } => {
                    let Some((record, choice)) = self.registered_body_search(player, entry) else {
                        continue;
                    };
                    body = record;
                    (&body, RegisteredUse::Body(choice))
                }
                id @ (UsingObjectId::ItemFrame(_) | UsingObjectId::DroppedWeapon(_)) => {
                    let Some(object) = self.registered_world_item(entry) else {
                        continue;
                    };
                    (object, RegisteredUse::Item(player, id))
                }
                id @ (UsingObjectId::BoxPlacement(_) | UsingObjectId::BoxDestination(_)) => {
                    if human.runtime.right_hand.is_none()
                        || human.carrying_box() != matches!(id, UsingObjectId::BoxDestination(_))
                    {
                        continue;
                    }
                    let Some(object) = self.registered_box_action(entry) else {
                        continue;
                    };
                    (object, RegisteredUse::Box(player, id))
                }
                _ => continue,
            };
            if self
                .using_object
                .invalid_items()
                .contains(&(object.item.ammo_loaded as u32))
                || (object.sector.is_some() && object.sector != parent)
            {
                continue;
            }
            let radius_sq = object.radius_sq;
            let position = object.pos;
            let point = match object.matrix {
                None => position,
                Some(UsingObjectMatrix::FrameWorld(reference)) => {
                    let key = FrameKey(reference.identity());
                    if self.arena.lookup_reference(key) != reference {
                        continue;
                    }
                    let Ok(matrix) = self.arena.world_matrix(key) else {
                        continue;
                    };
                    let Ok(point) = matrix.try_transform_point(position) else {
                        continue;
                    };
                    point
                }
            };
            let dy = point[1] - probe[1];
            let dx = point[0] - probe[0];
            let dz = point[2] - probe[2];
            let distance = dx * dx + dz * dz;
            if dy * dy < 2.25 && distance <= radius_sq && distance < best {
                nearest = Some(target);
                best = distance;
            }
        }
        nearest
    }

    pub(super) fn use_entity_button(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        use crate::mission_load_session::entity_game_init::EVENT_USE_AB;
        let world = &mut self
            .loader
            .as_mut()
            .ok_or("entity use requires a live mission")?
            .content
            .actors
            .world;
        // The text ID is presentation data. The event is always USE_AB.
        // SetEvent owns activation and can decline a nested event.
        world
            .program_set_event(
                actor,
                EVENT_USE_AB,
                Some(self.game_inline.act_state_changed_mut()),
            )
            .map_err(|e| format!("entity use {actor:?}: {e:?}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_decomp_parity::vc6_player_grenade_bridge_parity::{
        BRIDGE_RAISING, BRIDGE_SIGNAL, BRIDGE_UP,
    };

    #[test]
    fn detector_actor_live_bridge_evaluates_ai_signal_and_range() {
        let active = evaluate_detector_trigger(DetectorTriggerInput {
            actor_id: 42,
            frame_id: Some(7),
            human_types: 1,
            signal: true,
            wait_for_use: true,
            wait_for_hit: false,
            dyn_colls: false,
            action: 2050,
            radius_sq: 6.25,
            active_wait: true,
        });
        assert!(active.process_active);
        assert!(!active.cleared_after_end);
        assert!(active.signal);
        assert!(active.wait_for_use);
        assert_eq!(active.decoded_action, Some(2050));
        assert!(active
            .in_range_radius
            .is_some_and(|r| (r - 2.5).abs() < 1e-3));

        let ended = evaluate_detector_trigger(DetectorTriggerInput {
            actor_id: 43,
            frame_id: Some(8),
            human_types: 0,
            signal: false,
            wait_for_use: false,
            wait_for_hit: false,
            dyn_colls: false,
            action: 2050,
            radius_sq: 4.0,
            active_wait: false,
        });
        assert!(!ended.process_active);
        assert!(ended.cleared_after_end);
        assert!(!ended.signal);
        assert!(!ended.wait_for_use);
        assert_eq!(ended.decoded_action, None);
    }

    #[test]
    fn bridge_actor_live_bridge_checks_drawbridge_phase_and_collision() {
        let mut input = BridgeHazardInput {
            actor_id: 10,
            state: PARITY_BRIDGE_DOWN,
            phase: 7,
            angle: 0.0,
            timer: 1000,
            index: 0,
            wait_time: 0,
            shut: false,
            down_time: 120_000,
            signal_time: 4_000,
            raise_time: 30_000,
            up_time: 10_000,
            lower_time: 20_000,
            reverse: false,
            max_angle: 50.0_f32.to_radians(),
            bridge_need_up: [0, 0],
            bridge_is_up: [0, 0],
            nadparnik_inserted: false,
            nadparnik_center: [10.0, 2.0, 20.0],
            nadparnik_radius: 5.0,
            player_id: 1,
            player_pos: [10.0, 2.0, 20.0],
            dt_ms: 0,
        };
        let down = evaluate_bridge_hazard(&input);
        assert_eq!(down.state, PARITY_BRIDGE_DOWN);
        assert_eq!(down.phase, 7);
        assert!(!down.is_up);
        assert!(!down.raised_or_moving);
        assert!(!down.player_collided);

        // Requesting bridge raise triggers BRIDGE_SIGNAL and phase 1 via BridgeActor::ai.
        input.bridge_need_up[0] = 1;
        let signalling = evaluate_bridge_hazard(&input);
        assert_eq!(signalling.state, BRIDGE_SIGNAL);
        assert_eq!(signalling.phase, 1);
        assert!(signalling.raised_or_moving);
        assert!(!signalling.player_collided);

        // Raised drawbridge with inserted nadparnik collision strikes player inside span.
        input.state = BRIDGE_UP;
        input.phase = 1;
        input.angle = input.max_angle;
        input.nadparnik_inserted = true;
        let up_hit = evaluate_bridge_hazard(&input);
        assert_eq!(up_hit.state, BRIDGE_UP);
        assert!(up_hit.is_up);
        assert!(up_hit.raised_or_moving);
        assert!(up_hit.player_collided);

        // Player outside the nadparnik radius on a raising bridge does not collide.
        input.state = BRIDGE_RAISING;
        input.player_pos = [40.0, 2.0, 20.0];
        let raising_clear = evaluate_bridge_hazard(&input);
        assert_eq!(raising_clear.state, BRIDGE_RAISING);
        assert!(raising_clear.raised_or_moving);
        assert!(!raising_clear.player_collided);
    }

    #[test]
    fn player_actor_live_bridge_queries_ready_state_and_death() {
        let on_foot = evaluate_player_use_state(PlayerUseStateInput {
            frame_id: 5,
            dead: false,
            controls_locked: false,
            in_car_id: None,
            carrying_dead_body: false,
        });
        assert!(on_foot.eligible);
        assert!(!on_foot.death_triggered);

        let locked = evaluate_player_use_state(PlayerUseStateInput {
            frame_id: 5,
            dead: false,
            controls_locked: true,
            in_car_id: None,
            carrying_dead_body: false,
        });
        assert!(!locked.eligible);
        assert!(!locked.death_triggered);

        let in_car = evaluate_player_use_state(PlayerUseStateInput {
            frame_id: 5,
            dead: false,
            controls_locked: false,
            in_car_id: Some(99),
            carrying_dead_body: false,
        });
        assert!(!in_car.eligible);
        assert!(!in_car.death_triggered);

        let dead = evaluate_player_use_state(PlayerUseStateInput {
            frame_id: 5,
            dead: true,
            controls_locked: false,
            in_car_id: None,
            carrying_dead_body: false,
        });
        assert!(!dead.eligible);
        assert!(dead.death_triggered);
    }
}
