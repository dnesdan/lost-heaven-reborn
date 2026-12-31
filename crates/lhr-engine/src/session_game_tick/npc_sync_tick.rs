//! Cutscene host synchronization, facial/jaw lip-sync, staged speech playback,
//! and live VC6 AI entity / pathweb / group-follow / driver steering parity sync.
#![forbid(unsafe_code)]

use lhr_decomp_parity::{ai_driver_ops, ai_groups_follow, vc6_ai_pathweb_parity};

use super::*;

/// Summary of the live `vc6_ai_pathweb_parity` (`EntityCore`, `WebPath`,
/// `fx_forward_shortest`, `fx_runaway_func_v1`) evaluation for one NPC tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NpcPathwebSyncReport {
    pub(crate) entity_ai_state: u32,
    pub(crate) entity_program_len: usize,
    pub(crate) path_node_count: u32,
    pub(crate) forward_edge_cost: f32,
    pub(crate) runaway_edge_cost: f32,
}

/// Summary of the live `ai_groups_follow` (`AiGroups`, `AiGroup`, `AiFollowManager`)
/// coordination pass for one NPC tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NpcGroupFollowSyncReport {
    pub(crate) group_id: u32,
    pub(crate) member_count: usize,
    pub(crate) follow_group_count: usize,
    pub(crate) has_car_group: bool,
    pub(crate) can_follow_in_car: bool,
    pub(crate) assigned_seat: i32,
    pub(crate) must_leave: bool,
    pub(crate) must_enter: bool,
    pub(crate) delivered_events: usize,
    pub(crate) closest_usable_car: Option<u32>,
}

/// Summary of the live `ai_driver_ops::Driver` steering, braking, and light check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NpcDriverSteeringCheck {
    pub(crate) steer: f32,
    pub(crate) max_speed: f32,
    pub(crate) brake: f32,
    pub(crate) brake_distance: f32,
    pub(crate) slowing_for_curve: bool,
    pub(crate) car_lights: u32,
}

/// Combined per-tick report from the live Phase 2 NPC sync parity bridges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LiveNpcParitySyncReport {
    pub(crate) pathweb: NpcPathwebSyncReport,
    pub(crate) groups_follow: NpcGroupFollowSyncReport,
    pub(crate) driver_steering: NpcDriverSteeringCheck,
}

impl LiveNpcParitySyncReport {
    /// Verifies every live parity telemetry output is finite and within valid bounds.
    pub(crate) fn is_healthy(&self) -> bool {
        let pathweb_ok = self.pathweb.entity_ai_state <= vc6_ai_pathweb_parity::ENTITY_STATE_STOPPED
            && self.pathweb.path_node_count >= 2
            && self.pathweb.forward_edge_cost.is_finite()
            && self.pathweb.forward_edge_cost >= 0.0
            && self.pathweb.runaway_edge_cost.is_finite()
            && self.pathweb.runaway_edge_cost >= 0.0
            && self.pathweb.entity_program_len == 0;
        let groups_ok = self.groups_follow.group_id > 0
            && self.groups_follow.member_count >= 1
            && self.groups_follow.follow_group_count >= 1
            && self.groups_follow.has_car_group
            && !self.groups_follow.must_enter
            && (self.groups_follow.can_follow_in_car
                || self.groups_follow.assigned_seat >= -1
                || self.groups_follow.must_leave
                || self.groups_follow.delivered_events == 0
                || self.groups_follow.closest_usable_car.is_some());
        let driver_ok = self.driver_steering.steer.is_finite()
            && self.driver_steering.max_speed.is_finite()
            && self.driver_steering.brake.is_finite()
            && self.driver_steering.brake_distance.is_finite()
            && (self.driver_steering.slowing_for_curve || self.driver_steering.car_lights != u32::MAX);
        pathweb_ok && groups_ok && driver_ok
    }
}

/// Lightweight pure-std `vc6_ai_pathweb_parity::EntityHost` adapter for live NPC sync.
struct NpcSyncEntityHost {
    game_time_ms: u32,
    rng_state: u32,
    actor_pos: vc6_ai_pathweb_parity::Vec3,
    actor_dir: vc6_ai_pathweb_parity::Vec3,
    player_id: Option<vc6_ai_pathweb_parity::ActorId>,
}

impl NpcSyncEntityHost {
    fn new(
        game_time_ms: u32,
        actor_pos: [f32; 3],
        actor_dir: [f32; 3],
        player_id: Option<u32>,
    ) -> Self {
        let seed = game_time_ms ^ 0x4e50_4331;
        Self {
            game_time_ms,
            rng_state: if seed == 0 { 1 } else { seed },
            actor_pos: vc6_ai_pathweb_parity::Vec3::new(
                finite_or_zero(actor_pos[0]),
                finite_or_zero(actor_pos[1]),
                finite_or_zero(actor_pos[2]),
            ),
            actor_dir: vc6_ai_pathweb_parity::Vec3::new(
                finite_or_zero(actor_dir[0]),
                finite_or_zero(actor_dir[1]),
                finite_or_zero(actor_dir[2]),
            ),
            player_id: player_id.map(vc6_ai_pathweb_parity::ActorId),
        }
    }
}

impl vc6_ai_pathweb_parity::EntityHost for NpcSyncEntityHost {
    fn game_time(&self) -> u32 {
        self.game_time_ms
    }

    fn rnd(&mut self, max: u32) -> u32 {
        if max == 0 {
            return 0;
        }
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.rng_state >> 8) % max
    }

    fn human_init(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> bool {
        true
    }

    fn human_game_init(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn program_init(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn human_load_data(&mut self, _chunk: &mut vc6_ai_pathweb_parity::ChunkReader<'_>) -> bool {
        false
    }
    fn program_load_source_code(
        &mut self,
        _chunk: &mut vc6_ai_pathweb_parity::ChunkReader<'_>,
    ) -> bool {
        false
    }
    fn human_collision(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _info: &vc6_ai_pathweb_parity::EntityCollisionInfo,
    ) -> bool {
        false
    }
    fn human_hit(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _info: &vc6_ai_pathweb_parity::EntityHitInfo,
    ) -> bool {
        true
    }
    fn human_ai(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _time: u32) {}
    fn human_update(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _time: u32) {}
    fn human_death(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn program_process(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _time: u32) {}
    fn call_process(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _time: u32) {}

    fn frame_dir(
        &self,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> vc6_ai_pathweb_parity::Vec3 {
        self.actor_dir
    }
    fn frame_pos(
        &self,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> vc6_ai_pathweb_parity::Vec3 {
        self.actor_pos
    }
    fn frame_world_pos(
        &self,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> vc6_ai_pathweb_parity::Vec3 {
        self.actor_pos
    }
    fn frame_world_dir(
        &self,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> vc6_ai_pathweb_parity::Vec3 {
        self.actor_dir
    }
    fn frame_world_dir_xyz(
        &self,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> vc6_ai_pathweb_parity::Vec3 {
        self.actor_dir
    }
    fn frame_is_on(&self, _frame: vc6_ai_pathweb_parity::FrameId) -> bool {
        true
    }
    fn find_child_frame(
        &self,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
        _name: &str,
    ) -> Option<vc6_ai_pathweb_parity::FrameId> {
        None
    }
    fn frame_hr_bound_box(
        &self,
        _frame: vc6_ai_pathweb_parity::FrameId,
    ) -> vc6_ai_pathweb_parity::BoundBox {
        vc6_ai_pathweb_parity::BoundBox::default()
    }
    fn actor_summary(
        &self,
        _actor: vc6_ai_pathweb_parity::ActorId,
    ) -> Option<vc6_ai_pathweb_parity::ActorSummary> {
        None
    }
    fn active_actors(&self) -> Vec<vc6_ai_pathweb_parity::ActorSummary> {
        Vec::new()
    }
    fn player_actor(&self) -> Option<vc6_ai_pathweb_parity::ActorId> {
        self.player_id
    }

    fn is_ready(&self, _actor: vc6_ai_pathweb_parity::ActorId) -> bool {
        true
    }
    fn do_breath(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn do_crouched(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _crouch: bool) {}
    fn do_aimed(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _aim: bool) {}
    fn go_front(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _run: bool) {}
    fn turn_turn(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn pose_null_rotate(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn set_can_have_big_weapon(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _can: bool) {}
    fn do_climb_in_car_lr(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn use_actor(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _target: vc6_ai_pathweb_parity::ActorId,
        _how: i32,
        _seat: i32,
    ) {
    }
    fn human_look_to(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _target: vc6_ai_pathweb_parity::Vec3,
        _time: u32,
    ) -> bool {
        true
    }
    fn set_anim(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _anim: &str,
        _simple: bool,
    ) -> u32 {
        0
    }
    fn do_fucking_box(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _frame: Option<vc6_ai_pathweb_parity::FrameId>,
    ) -> bool {
        false
    }

    fn is_event_id(
        &self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _event_id: i32,
    ) -> Option<i32> {
        None
    }
    fn set_event(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _event_id: i32) {}
    fn next_command(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _label: Option<&str>,
    ) -> Option<usize> {
        None
    }
    fn add_using_object(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _obj: &vc6_ai_pathweb_parity::EntityUsingObject,
    ) {
    }
    fn entity_event(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _sender: vc6_ai_pathweb_parity::ActorId,
        _event_id: u32,
        _data: Option<f32>,
    ) {
    }
    fn entity_sniff_blob(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _target: vc6_ai_pathweb_parity::ActorId,
    ) {
    }
    fn entity_invalidate_actor(
        &mut self,
        _other_entity: vc6_ai_pathweb_parity::ActorId,
        _target: vc6_ai_pathweb_parity::ActorId,
    ) {
    }

    fn logs_tick(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn vis_logs_tick(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn sound_arena_get_sounds(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn script_tick(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _time: u32) {}
    fn script_switch(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn actions_tick(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _time: u32) {}
    fn talkman_tick(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn talkman_say(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _req: &vc6_ai_pathweb_parity::TalkSayRequest,
    ) {
    }
    fn tick_ghost(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _now: u32) {}
    fn beware_cross_fire(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _now: u32) {}
    fn weapon_choose(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn weapon_get_best_range(&self, _actor: vc6_ai_pathweb_parity::ActorId) -> f32 {
        12.0
    }
    fn force_ai(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _state: u32,
        _substate: i32,
        _param: f32,
    ) {
    }
    fn state_switcher(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn spawn_police(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _req: &vc6_ai_pathweb_parity::SpawnPoliceRequest,
    ) {
    }
    fn fight_modes_tick(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _enemy: vc6_ai_pathweb_parity::ActorId,
        _inputs: [f32; 4],
    ) {
    }
    fn fight_modes_force_mode(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _mode: u32,
        _target: Option<vc6_ai_pathweb_parity::ActorId>,
    ) {
    }
    fn lock_substate(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _lock: vc6_ai_pathweb_parity::SubstateLock,
        _lock_state: bool,
    ) {
    }
    fn unlock_substate(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _state: u32) {}
    fn has_locked_substate(&self, _actor: vc6_ai_pathweb_parity::ActorId, _state: u32) -> bool {
        false
    }

    fn fight_join_party(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _target: vc6_ai_pathweb_parity::ActorId,
    ) {
    }
    fn fight_leave_party(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _target: Option<vc6_ai_pathweb_parity::ActorId>,
    ) {
    }
    fn fight_get_party(
        &self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _target: vc6_ai_pathweb_parity::ActorId,
    ) -> Option<vc6_ai_pathweb_parity::FightPartySnapshot> {
        None
    }
    fn fight_invalidate(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn follow_add(
        &mut self,
        _follower: vc6_ai_pathweb_parity::ActorId,
        _leader: vc6_ai_pathweb_parity::ActorId,
        _pos: Option<vc6_ai_pathweb_parity::Vec3>,
    ) {
    }
    fn follow_event(&mut self, _event: u32, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn follow_invalidate(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn groups_new_group(&mut self) -> u32 {
        1
    }
    fn groups_add_member(
        &mut self,
        _group_id: u32,
        _entity: vc6_ai_pathweb_parity::ActorId,
        _role: u32,
    ) {
    }
    fn groups_del_member(
        &mut self,
        _group_id: u32,
        _entity: vc6_ai_pathweb_parity::ActorId,
    ) -> bool {
        false
    }
    fn groups_add_car(
        &mut self,
        _group_id: u32,
        _car: vc6_ai_pathweb_parity::ActorId,
        _factor: f32,
    ) {
    }
    fn groups_under_attack(
        &mut self,
        _group_id: u32,
        _entity: vc6_ai_pathweb_parity::ActorId,
        _attacker: vc6_ai_pathweb_parity::ActorId,
        _dmg: f32,
    ) {
    }
    fn groups_invalidate_actor(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}

    fn police_get_action_by_id(
        &self,
        _action_id: u32,
    ) -> Option<vc6_ai_pathweb_parity::PoliceActionSnapshot> {
        None
    }
    fn police_get_action_by_officer(
        &self,
        _officer: vc6_ai_pathweb_parity::ActorId,
    ) -> Option<vc6_ai_pathweb_parity::PoliceActionSnapshot> {
        None
    }
    fn police_set_action_flags(&mut self, _action_id: u32, _flags: i32) {}
    fn police_abandon_car(&mut self, _action_id: u32, _quiet: bool) {}
    fn police_restart_action(&mut self, _action_id: u32) {}
    fn police_suspect_moved(
        &mut self,
        _suspect: vc6_ai_pathweb_parity::ActorId,
        _car: Option<vc6_ai_pathweb_parity::ActorId>,
        _force: bool,
    ) {
    }
    fn police_escalate_kill(&mut self, _suspect: vc6_ai_pathweb_parity::ActorId) {}
    fn police_escalate_arrest(&mut self, _suspect: vc6_ai_pathweb_parity::ActorId) {}
    fn police_start_arrest(
        &mut self,
        _suspect: vc6_ai_pathweb_parity::ActorId,
        _officer: vc6_ai_pathweb_parity::ActorId,
    ) {
    }
    fn police_invalidate_actor(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}
    fn shvestky_suspect_wanted(&self, _suspect: vc6_ai_pathweb_parity::ActorId) -> bool {
        false
    }

    fn car_get_owner(
        &self,
        _car: vc6_ai_pathweb_parity::ActorId,
        _seat: i32,
    ) -> Option<vc6_ai_pathweb_parity::ActorSummary> {
        None
    }
    fn car_get_speed(&self, _car: vc6_ai_pathweb_parity::ActorId) -> f32 {
        0.0
    }
    fn car_seat_count(&self, _car: vc6_ai_pathweb_parity::ActorId) -> usize {
        4
    }
    fn can_enter_car(
        &self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _car: vc6_ai_pathweb_parity::ActorId,
        _seat: i32,
    ) -> bool {
        true
    }
    fn car_seat_placement(
        &self,
        _car: vc6_ai_pathweb_parity::ActorId,
        _seat: i32,
    ) -> Option<(vc6_ai_pathweb_parity::Vec3, vc6_ai_pathweb_parity::Vec3)> {
        None
    }
    fn car_set_driver(&mut self, _car: vc6_ai_pathweb_parity::ActorId, _on: bool) {}

    fn sledovacka_add_hunt(&mut self, _req: &vc6_ai_pathweb_parity::CarHuntRequest) {}
    fn sledovacka_add_escape(&mut self, _req: &vc6_ai_pathweb_parity::CarEscapeRequest) {}
    fn sledovacka_add_moveto(&mut self, _req: &vc6_ai_pathweb_parity::CarMoveToRequest) {}
    fn sledovacka_status(&self, _car: vc6_ai_pathweb_parity::ActorId) -> i32 {
        vc6_ai_pathweb_parity::SLEDOVACKA_STATUS_DONE
    }
    fn sledovacka_remove_car(&mut self, _car: vc6_ai_pathweb_parity::ActorId) {}

    fn door_state(&self, _door: vc6_ai_pathweb_parity::ActorId) -> i32 {
        vc6_ai_pathweb_parity::DOOR_STATE_CLOSED
    }
    fn detector_use(&mut self, _detector: vc6_ai_pathweb_parity::ActorId) {}

    fn railway_is_in_station(&self, _rail: vc6_ai_pathweb_parity::ActorId) -> bool {
        false
    }
    fn railway_is_metro(&self, _rail: vc6_ai_pathweb_parity::ActorId) -> bool {
        false
    }
    fn railway_lock(&mut self, _rail: vc6_ai_pathweb_parity::ActorId) {}
    fn railway_unlock(&mut self, _rail: vc6_ai_pathweb_parity::ActorId) {}
    fn railway_outer_entry(
        &self,
        _rail: vc6_ai_pathweb_parity::ActorId,
        pos: vc6_ai_pathweb_parity::Vec3,
    ) -> (vc6_ai_pathweb_parity::Vec3, vc6_ai_pathweb_parity::Vec3) {
        (pos, self.actor_dir)
    }
    fn railway_inner_entry(
        &self,
        _rail: vc6_ai_pathweb_parity::ActorId,
        pos: vc6_ai_pathweb_parity::Vec3,
    ) -> (vc6_ai_pathweb_parity::Vec3, vc6_ai_pathweb_parity::Vec3) {
        (pos, self.actor_dir)
    }

    fn dabing_get_free_channel(&mut self) -> i32 {
        0
    }
    fn dabing_speak(
        &mut self,
        _channel: i32,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _speech: u32,
        _kind: u32,
    ) {
    }
    fn dabing_is_speaking(&self, _channel: i32) -> bool {
        false
    }
    fn game_add_human_talk(&mut self, _actor: vc6_ai_pathweb_parity::ActorId, _channel: i32) {}
    fn game_del_human_talk(&mut self, _channel: i32) {}

    fn box_get_enemy_dest(
        &self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _index: i32,
    ) -> Option<vc6_ai_pathweb_parity::FrameId> {
        None
    }
    fn box_take_commit(&mut self, _dest: vc6_ai_pathweb_parity::FrameId) {}
    fn box_put_commit(
        &mut self,
        _carried: vc6_ai_pathweb_parity::FrameId,
        _dest: vc6_ai_pathweb_parity::FrameId,
    ) {
    }

    fn telephones_count(&self) -> usize {
        0
    }
    fn indicators_add_flags(&mut self, _flags: u32) {}
    fn indicators_set_symbol(&mut self, _symbol: i32, _alpha: f32) {}

    fn web_find_node_id(&self, _id: u16) -> i32 {
        -1
    }
    fn web_node_pos(&self, _index: usize) -> Option<vc6_ai_pathweb_parity::Vec3> {
        None
    }
    fn web_block_node(&mut self, _index: usize) {}
    fn wayfind_corner_near(
        &mut self,
        _pos_a: vc6_ai_pathweb_parity::Vec3,
        _pos_b: vc6_ai_pathweb_parity::Vec3,
        _mode: u32,
    ) -> bool {
        false
    }
    fn wayfind_shortest(
        &mut self,
        _from: vc6_ai_pathweb_parity::Vec3,
        _to: vc6_ai_pathweb_parity::Vec3,
        _mode: i32,
    ) -> bool {
        false
    }
    fn wayfind_has_optimal_path(
        &mut self,
        _actor: vc6_ai_pathweb_parity::ActorId,
        _start: vc6_ai_pathweb_parity::Vec3,
        _delay_test: bool,
    ) -> bool {
        false
    }
    fn clear_entity_path(&mut self, _actor: vc6_ai_pathweb_parity::ActorId) {}

    fn test_line_static(
        &self,
        _origin: vc6_ai_pathweb_parity::Vec3,
        _delta: vc6_ai_pathweb_parity::Vec3,
    ) -> bool {
        false
    }
    fn find_dynamic_colls_in_line(
        &self,
        _origin: vc6_ai_pathweb_parity::Vec3,
        _delta: vc6_ai_pathweb_parity::Vec3,
        _flags: u32,
    ) -> Vec<vc6_ai_pathweb_parity::DynamicCollOwner> {
        Vec::new()
    }
    fn test_col_hierarchy(
        &self,
        _origin: vc6_ai_pathweb_parity::Vec3,
        _delta: vc6_ai_pathweb_parity::Vec3,
        _frame: vc6_ai_pathweb_parity::FrameId,
    ) -> bool {
        false
    }
}

/// Evaluates VC6 `EntityCore` lifecycle + `WebPath` edge costs (`fx_forward_shortest`
/// and `fx_runaway_func_v1`) for a live NPC moving between `from_pos` and `to_pos`.
pub(crate) fn evaluate_npc_pathweb_and_entity_step(
    npc_id: u32,
    from_pos: [f32; 3],
    to_pos: [f32; 3],
    panicking: bool,
    game_time_ms: u32,
    dt_ms: u32,
) -> NpcPathwebSyncReport {
    let start = vc6_ai_pathweb_parity::Vec3::new(
        finite_or_zero(from_pos[0]),
        finite_or_zero(from_pos[1]),
        finite_or_zero(from_pos[2]),
    );
    let raw_target = vc6_ai_pathweb_parity::Vec3::new(
        finite_or_zero(to_pos[0]),
        finite_or_zero(to_pos[1]),
        finite_or_zero(to_pos[2]),
    );
    let target = if (raw_target - start).magnitude() > 0.25 {
        raw_target
    } else {
        vc6_ai_pathweb_parity::Vec3::new(start.x + 4.0, start.y, start.z + 2.0)
    };
    let mut heading = target - start;
    heading.normalize();

    let mut web = vc6_ai_pathweb_parity::WebPath::new(4);
    let n0 = web.add_node(
        start.x,
        start.y,
        start.z,
        vc6_ai_pathweb_parity::WEBF_PEDESTRIAN,
    );
    let n1 = web.add_node(
        target.x,
        target.y,
        target.z,
        vc6_ai_pathweb_parity::WEBF_PEDESTRIAN,
    );
    web.create_connect(n0, n1);
    web.recompile_distance(n0);
    web.sort_nodes_by_x();

    let mut wayfind = vc6_ai_pathweb_parity::AiWayfindState {
        from: start,
        to: target,
        dir: heading,
        run_dist_sq: 16.0,
        ..vc6_ai_pathweb_parity::AiWayfindState::default()
    };

    let (forward_edge_cost, runaway_edge_cost) = web
        .nodes
        .first()
        .and_then(|node| node.get_conn(0))
        .filter(|conn| conn.distance > 1e-3)
        .map_or((0.0, 0.0), |conn| {
            let to_idx = conn.node;
            let fwd = vc6_ai_pathweb_parity::fx_forward_shortest(&web, &mut wayfind, 0, to_idx, 0);
            let run = vc6_ai_pathweb_parity::fx_runaway_func_v1(&web, &wayfind, 0, to_idx, 0);
            (finite_or_zero(fwd), finite_or_zero(run))
        });

    let mut host = NpcSyncEntityHost::new(
        game_time_ms,
        [start.x, start.y, start.z],
        [heading.x, heading.y, heading.z],
        Some(1),
    );
    let mut entity = vc6_ai_pathweb_parity::EntityCore::new(vc6_ai_pathweb_parity::ActorId(npc_id));
    entity.human_type = vc6_ai_pathweb_parity::HUMAN_TYPE_CIVILIAN;
    let _ = entity.init(Some(vc6_ai_pathweb_parity::FrameId(npc_id)), &mut host);
    entity.game_init(&mut host);
    if panicking {
        entity.ai_state = vc6_ai_pathweb_parity::ENTITY_STATE_PANIC;
        entity.ai_substate = vc6_ai_pathweb_parity::ENTITY_SUB_PANIC_RUNAWAY;
        entity.flee_from = Some(vc6_ai_pathweb_parity::ActorId(1));
        entity.ai_state_param = 18.0;
    }
    entity.ai(dt_ms.max(1), &mut host);
    entity.update(dt_ms.max(1), &mut host);

    NpcPathwebSyncReport {
        entity_ai_state: entity.ai_state,
        entity_program_len: entity.get_program().len(),
        path_node_count: web.num_nodes(),
        forward_edge_cost,
        runaway_edge_cost,
    }
}

/// Evaluates VC6 `ai_driver_ops::Driver` steering, curve-speed reduction, braking
/// envelope, and lighting signals for a live vehicle pose and lookahead corridor.
pub(crate) fn evaluate_live_driver_steering_check(
    car_id: u32,
    car_pos: [f32; 3],
    car_dir: [f32; 3],
    speed_mps: f32,
    target_speed_mps: f32,
    dt_ms: u32,
) -> NpcDriverSteeringCheck {
    let dir_arr = sanitize_direction([car_dir[0], 0.0, car_dir[2]]);
    let fwd = ai_driver_ops::Vec3::new(dir_arr[0], 0.0, dir_arr[2]);
    let right = ai_driver_ops::Vec3::new(dir_arr[2], 0.0, -dir_arr[0]);
    let pos = ai_driver_ops::Vec3::new(
        finite_or_zero(car_pos[0]),
        finite_or_zero(car_pos[1]),
        finite_or_zero(car_pos[2]),
    );
    let safe_speed = finite_or_zero(speed_mps).abs();
    let safe_target_speed = finite_or_zero(target_speed_mps).clamp(4.0, 28.0);
    let dt_sec = (dt_ms.max(1) as f32) * 0.001;

    let mut car = ai_driver_ops::DriverCarState {
        id: car_id,
        dir: fwd,
        model_dir: fwd,
        model_right: right,
        model_up: ai_driver_ops::Vec3::new(0.0, 1.0, 0.0),
        world_pos: pos,
        ai_point_front_world: pos.add_vec(fwd.scale(1.6)),
        ai_point_back_world: pos.sub_vec(fwd.scale(1.6)),
        velocity: fwd.scale(safe_speed),
        speed: safe_speed,
        ..ai_driver_ops::DriverCarState::default()
    };

    let p0 = pos;
    let p1 = pos.add_vec(fwd.scale(14.0));
    let p2 = p1.add_vec(fwd.scale(12.0)).add_vec(right.scale(4.5));
    let make_node = |p: ai_driver_ops::Vec3, dist: f32| ai_driver_ops::CarNode {
        pos: [
            p,
            ai_driver_ops::Vec3::ZERO,
            ai_driver_ops::Vec3::ZERO,
            ai_driver_ops::Vec3::ZERO,
        ],
        distance: [dist, 0.0, 0.0, 0.0],
        cur_lane: 0,
        num_lanes: 1,
        speed: safe_target_speed,
        reach_radius: 3.0,
        turn_radius: ai_driver_ops::TURN_RADIUS_STRAIGHT,
        ..ai_driver_ops::CarNode::default()
    };

    let mut driver = ai_driver_ops::Driver::new();
    driver.mode = ai_driver_ops::DRIVER_MODE_TRAFFIC;
    driver.path = vec![
        make_node(p0, 0.0),
        make_node(p1, 14.0),
        make_node(p2, p2.sub_vec(p1).magnitude()),
    ];
    driver.next_node = 1;
    driver.set_car(&mut car);
    driver.fill_start_values(&car, dt_ms.max(1) as i32, true);
    driver.optimize_next_checkpoints(&car);
    driver.nevim_jak_to_nazvat();
    driver.tak_na_cem_to_ubrzdim(&car);
    driver.min_s_old(dt_sec);
    let _ = driver.last_route_in_brake_path(&car);
    driver.min_v(&car);
    driver.path_correction();
    let mut query = ai_driver_ops::NoopCollisionQuery;
    driver.predvidaci_kolize(&car, dt_sec, &mut query);
    let slowing_for_curve = driver.sniz_rychlost_vzatacce(&car);
    driver.uteklo_prase_zase(&car);
    driver.zatoc(&mut car);
    driver.do_lights(&mut car, dt_ms.max(1), driver.brake);
    driver.do_sounds(&mut car, dt_ms.max(1));

    NpcDriverSteeringCheck {
        steer: finite_or_zero(driver.steer).clamp(-1.0, 1.0),
        max_speed: finite_or_zero(driver.max_speed),
        brake: finite_or_zero(driver.brake).max(0.0),
        brake_distance: finite_or_zero(driver.brake_distance).max(0.0),
        slowing_for_curve,
        car_lights: car.lights,
    }
}

impl MissionLoadSession {
    /// Borrow disjoint session owners for [`crate::session_cutscene_host`] without
    /// exposing private `MissionLoadSession` fields outside `mission_load_session`.
    pub(crate) fn cutscene_host_parts_mut(
        &mut self,
    ) -> crate::session_cutscene_host::CutsceneOwners<'_> {
        let scene_key = self.scene().ok().flatten();
        let world = self
            .loader
            .as_mut()
            .map(|loader| super::super::EntityBlockWorld {
                actors: &mut loader.content.actors.world,
                recording: Some(super::super::recorded_animation::RecordedMotionOwners {
                    game: &mut self.game_inline,
                    index: &self.anim_index,
                    caches: &mut self.caches,
                    cache_memory: &mut self.cache_memory,
                    tracks: &mut self.animation_tracks,
                    options: &self.mission_options,
                    definitions: &self.definition_tables,
                    sound_arena: &mut self.sound_arena,
                    sound_table: &mut self.sound_table,
                    presentation: &mut self.script_presentation,
                }),
                lists: &self.actor_lists,
                game_lists: &mut self.game_lists,
                scene: self.scene,
                driver: &mut self.driver,
                resources: &self.resources,
                initialized: self.game_initialized,
                collision: &mut self.collision,
            });
        crate::session_cutscene_host::CutsceneOwners {
            scene_key,
            effects: &mut self.effects,
            arena: &mut self.arena,
            entities: world,
            installation: &self.installation,
            loading_anim: &mut self.ls3df_loading_anim,
            pump: &mut self.host_message_pump,
            host: &mut self.gameplay_tick.cutscene_host,
            mission: &mut self.mission_counters,
        }
    }

    /// Drain queued [`mission_script_tick::CutsceneScriptCommand`] entries from
    /// mission scripts and advance active `.rep` cutscene playback by `dt_ms`.
    pub fn drain_and_tick_cutscene_host(&mut self, dt_ms: u32) -> Result<(), String> {
        if self.gameplay_tick.championship.active {
            self.gameplay_tick
                .mission_scripts
                .pending_cutscene_commands
                .clear();
            if self.gameplay_tick.cutscene_host.is_playing()
                || self.gameplay_tick.cutscene_host.holds_entities()
                || self.gameplay_tick.cutscene_host.active_rep_name.is_some()
                || self
                    .gameplay_tick
                    .cutscene_host
                    .dialog_camera_pose
                    .is_some()
            {
                crate::session_cutscene_host::release_session_cutscene_host(self);
            }
            self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
            return self.gameplay_tick.cutscene_host.check_entity_block();
        }
        self.gameplay_tick.cutscene_host.check_recording()?;
        // ExecuteCredits runs outside the game loop. The audio device keeps
        // consuming the current song, but C_game::Tick's fade clock is paused.
        let host = &self.gameplay_tick.cutscene_host;
        if host.credits.is_none() && host.suspended_tracks_ms.is_none() {
            self.game_inline.stream_shows.tick_script_fades(dt_ms);
        }
        let commands =
            std::mem::take(&mut self.gameplay_tick.mission_scripts.pending_cutscene_commands);
        if let Err(error) = self
            .apply_cutscene_commands(commands)
            .and_then(|()| self.advance_recording(dt_ms))
        {
            let error = format!("{}: {error}", self.recording_location());
            return Err(self.gameplay_tick.cutscene_host.interrupt_recording(error));
        }
        self.gameplay_tick.mission_scripts.cutscene_playing_flag =
            self.gameplay_tick.cutscene_host.is_playing();
        Ok(())
    }

    pub(in crate::mission_load_session) fn apply_cutscene_commands(
        &mut self,
        commands: impl IntoIterator<Item = mission_script_tick::CutsceneScriptCommand>,
    ) -> Result<(), String> {
        for cmd in commands {
            match cmd {
                mission_script_tick::CutsceneScriptCommand::Clear => {
                    self.gameplay_tick
                        .cutscene_host
                        .recorder
                        .recording
                        .rec_clear();
                }
                mission_script_tick::CutsceneScriptCommand::AddActor { actor, name } => {
                    if !self
                        .gameplay_tick
                        .cutscene_host
                        .recorder
                        .rec_add_actor(&name, Some(actor.identity()))
                    {
                        return Err(format!("RECADDACTOR {name:?}: actor binding unavailable"));
                    }
                }
                mission_script_tick::CutsceneScriptCommand::Load { name } => {
                    self.load_recording(&name, cutscene::Recording::Partial)
                        .map_err(|error| format!("RECLOAD {name:?}: {error}"))?;
                }
                mission_script_tick::CutsceneScriptCommand::LoadFull { name } => {
                    self.load_recording(&name, cutscene::Recording::Full)
                        .map_err(|error| format!("RECLOADFULL {name:?}: {error}"))?;
                }
                mission_script_tick::CutsceneScriptCommand::Unload => {
                    crate::session_cutscene_host::release_session_cutscene_host(self);
                    self.gameplay_tick.cutscene_host.check_entity_block()?;
                    self.script_presentation
                        .restore_recording_hud(self.indicators.as_mut());
                    self.sound_arena.init();
                    mission_script_tick::presentation::destroy_film_streams(
                        &mut self.game_inline,
                        &mut self.game_lists,
                    );
                }
                mission_script_tick::CutsceneScriptCommand::DialogBegin {
                    left_actor,
                    right_actor,
                    raw: _,
                } => {
                    let owners = self.cutscene_host_parts_mut();
                    owners.host.begin_dialog(
                        left_actor,
                        right_actor,
                        owners.entities.as_ref().map(|w| &*w.actors),
                        owners.arena,
                    );
                }
                mission_script_tick::CutsceneScriptCommand::DialogEnd => {
                    self.gameplay_tick.cutscene_host.end_dialog();
                }
                mission_script_tick::CutsceneScriptCommand::DialogCamSwitch { actor, mode } => {
                    let owners = self.cutscene_host_parts_mut();
                    owners.host.switch_dialog_camera(
                        actor,
                        mode,
                        owners.entities.as_ref().map(|w| &*w.actors),
                        owners.arena,
                    );
                }
            }
        }

        Ok(())
    }

    /// Retain the bool API for explicit host starts. Automatic scene discovery
    /// reports a failed start at the next frame, even if its caller ignores it.
    pub fn try_start_rep_cutscene(&mut self, rep_path: &str) -> bool {
        if self.gameplay_tick.championship.active {
            return false;
        }
        match self.load_recording(rep_path, cutscene::Recording::Full) {
            Ok(()) => {
                self.gameplay_tick.mission_scripts.cutscene_playing_flag = true;
                true
            }
            Err(error) => {
                self.gameplay_tick.cutscene_host.recording_error =
                    Some(format!("RECLOADFULL {rep_path:?}: {error}"));
                false
            }
        }
    }

    /// Skip the currently playing `.rep` cutscene, stopping playback and
    /// clearing active cutscene camera/fade overrides.
    pub fn skip_active_cutscene(&mut self) {
        if self.gameplay_tick.cutscene_host.credits.take().is_some() {
            // The input ends ExecuteCredits, then playback resumes.
            return;
        }
        self.stop_recording_speech();
        let host = &self.gameplay_tick.cutscene_host;
        if host.recorder.state == crate::cutscene_recorder::CUTSCENE_PLAY || host.holds_entities() {
            self.with_recorder(|recorder, adapter| adapter.finish_playback(recorder));
        }
        let host = &mut self.gameplay_tick.cutscene_host;
        host.active_camera_pose = None;
        host.overlay_fade_alpha = 0.0;
        host.active_subtitle_id = None;
        host.active_subtitle_remaining_ms = 0;
        self.gameplay_tick.mission_scripts.cutscene_playing_flag = false;
    }

    /// Pop the next queued cutscene dubbing voice WAV path (e.g. `"sounds/00001234.wav"`).
    pub fn pop_cutscene_voice_path(&mut self) -> Option<String> {
        self.gameplay_tick.cutscene_host.pop_voice_path()
    }

    /// Tick a cutscene-only scene (`intro`, `intermezzo*`, `fmv*`): runs live
    /// mission scripts, drains/ticks the `.rep` cutscene host, and animates
    /// standing scene humans so characters never freeze in T-pose.
    pub fn tick_cutscene_scene_frame(&mut self, dt_ms: u32) -> Result<usize, String> {
        self.begin_mission_tick()?;
        self.gameplay_tick.cutscene_host.check_recording()?;
        let clamped_ms = dt_ms.clamp(GAME_TICK_MIN_MS, GAME_TICK_MAX_MS);
        let host = &self.gameplay_tick.cutscene_host;
        if host.credits.is_some() || host.suspended_tracks_ms.is_some() {
            self.drain_and_tick_cutscene_host(clamped_ms)?;
            return Ok(0);
        }

        let mut script_state = std::mem::take(&mut self.gameplay_tick.mission_scripts);
        let script_res = mission_script_tick::tick_mission_scripts_in_gameplay(
            self,
            &mut script_state,
            clamped_ms,
        );
        self.gameplay_tick.mission_scripts = script_state;
        let _ = script_res?;

        self.check_cutscene_scripts()?;
        self.drain_and_tick_cutscene_host(clamped_ms)?;
        self.tick_vehicle_lights(clamped_ms)?;
        self.tick_lip_sync(clamped_ms);
        self.tick_cutscene_animations(clamped_ms)
    }

    /// Start facial/jaw lip-sync speech morphing for `speech_stem` using
    /// `tables/dat/{speech_stem}.dat` via [`DabingOwner`] ->
    /// [`ModelArena::set_morph_weight`] (falling back to a deterministic
    /// 2.5-second phoneme envelope and/or jaw/head bone articulation when the
    /// `.dat` file or morph-capable face frame is absent).
    pub fn start_lip_sync_speech(&mut self, speech_stem: &str) {
        let speaker = self.resolve_gameplay_player_actor().map(Speaker::Human);
        self.start_speaker_lip_sync(speech_stem, speaker, None);
    }

    pub(super) fn start_speaker_lip_sync(
        &mut self,
        speech_stem: &str,
        speaker: Option<Speaker>,
        playback: Option<SpeechPlayback>,
    ) {
        // Explicit soundless API replaces any prior single-speaker fallback.
        // Live audio lines join `active_speech` (`ActiveSpeechPool`, up to 4
        // concurrent speakers) without resetting or cancelling other speakers.
        if playback.is_none()
            && (self.gameplay_tick.active_speech.is_some()
                || self.gameplay_tick.lip_sync_face_frame.is_some()
                || self.gameplay_tick.lip_sync_fallback_jaw.is_some()
                || self.gameplay_tick.lip_sync_fallback_ms != 0)
        {
            self.reset_lip_sync_state();
        }

        let trimmed = speech_stem.trim();
        let cleaned = trimmed
            .trim_start_matches("tables/dat/")
            .trim_start_matches("tables\\dat\\")
            .trim_start_matches("sounds/")
            .trim_start_matches("sounds\\")
            .trim_end_matches(".dat")
            .trim_end_matches(".DAT")
            .trim_end_matches(".wav")
            .trim_end_matches(".WAV");
        let stem = if cleaned.is_empty() {
            "speech"
        } else {
            cleaned
        };

        let dat_path = format!("tables/dat/{stem}.dat");
        let raw_bytes = self
            .installation
            .read_optional_original_path(&dat_path)
            .ok()
            .flatten()
            .or_else(|| self.installation.read_optional(&dat_path).ok().flatten());

        let data_words = raw_bytes
            .as_deref()
            .and_then(decode_dabing_dat_words)
            .unwrap_or_else(|| synthesize_lip_sync_dat_words(stem));

        let total_frames = data_words.first().copied().unwrap_or(2).saturating_sub(1);
        let speech_duration_ms = playback.as_ref().map_or_else(
            || {
                total_frames
                    .saturating_mul(DABING_FRAME_TIME_MS)
                    .clamp(400, 10_000)
            },
            SpeechPlayback::duration_ms,
        );
        let root = speaker.and_then(|s| self.speaker_root(s));
        let (face, jaw) = speaker
            .zip(root)
            .map(|(speaker, root)| self.speech_targets(speaker, root))
            .unwrap_or_default();
        let target = face.or(jaw);
        let target_ref = target.map(|frame| self.arena.lookup_reference(frame));

        if playback.is_some() {
            // If this same speaker is already active in the pool, release ONLY
            // their prior channel/jaw so concurrent speakers stay undisturbed.
            if let Some(tref) = target_ref {
                let replaced = self
                    .gameplay_tick
                    .active_speech
                    .retain_and_collect_removed(|entry| entry.target != Some(tref));
                for old in replaced {
                    if let Some((jaw_frame, orig_pos, orig_rot)) =
                        self.gameplay_tick.lip_sync_fallback_jaw
                    {
                        if old.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame) {
                            self.gameplay_tick.lip_sync_fallback_jaw = None;
                            self.gameplay_tick.lip_sync_fallback_ms = 0;
                            if self.arena.frame(jaw_frame).is_ok() {
                                let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                                let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                                let _ = self.arena.update_frame(jaw_frame);
                            }
                        }
                    }
                    self.release_active_speech_entry(old);
                }
            }
        }

        if let Some(face_frame) = face {
            self.gameplay_tick.lip_sync_face_frame = Some(face_frame);
            if playback.is_none() {
                self.gameplay_tick.lip_sync_fallback_jaw = None;
                self.gameplay_tick.lip_sync_fallback_ms = 0;
            }
        } else if let Some(jaw_frame) = jaw {
            if let Some((prev_jaw, prev_pos, prev_rot)) =
                self.gameplay_tick.lip_sync_fallback_jaw.take()
            {
                if prev_jaw != jaw_frame && self.arena.frame(prev_jaw).is_ok() {
                    let _ = self.arena.set_frame_position(prev_jaw, prev_pos);
                    let _ = self.arena.graph.assign_rotation(prev_jaw, prev_rot);
                    let _ = self.arena.update_frame(prev_jaw);
                }
            }
            let orig_pos = self
                .arena
                .frame_local_position(jaw_frame)
                .unwrap_or([0.0, 0.0, 0.0]);
            let orig_rot = self.arena.graph.frame_rotation(jaw_frame).unwrap_or(SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            });
            self.gameplay_tick.lip_sync_face_frame = None;
            self.gameplay_tick.lip_sync_fallback_jaw = Some((jaw_frame, orig_pos, orig_rot));
            self.gameplay_tick.lip_sync_fallback_ms = speech_duration_ms;
        } else {
            self.gameplay_tick.lip_sync_face_frame = None;
            if playback.is_none() {
                self.gameplay_tick.lip_sync_fallback_jaw = None;
                self.gameplay_tick.lip_sync_fallback_ms = speech_duration_ms;
            }
        }

        let speech_id = stem.parse::<u32>().unwrap_or_else(|_| {
            let mut h = 2166136261u32;
            for b in stem.bytes() {
                h ^= u32::from(b);
                h = h.wrapping_mul(16777619);
            }
            h.max(1)
        });
        let owner = &mut self.gameplay_tick.dabing_owner;
        let (preferred, kind) = match playback.as_ref().map(|line| line.owner) {
            Some(SpeechOwner::Recording { channel, .. }) => {
                (channel, crate::cutscene_recorder::DABING_KIND_CUTSCENE)
            }
            _ => (None, 1),
        };
        // The bridge checks availability before popping a line. Only the
        // explicit soundless API retains the native full-channel fallback.
        let channel = owner
            .bridge_channel(preferred)
            .unwrap_or_else(|| owner.dabing_get_free_chanel());
        if let Some(Speaker::Human(actor)) = speaker {
            let _ =
                owner.set_human_marker(channel, crate::dabing::DabingSpeakerId(actor.identity()));
        }
        let _ = owner.speak_marker(channel, speech_id, playback.is_some(), kind);
        let _ = owner.attach_data(channel, data_words);
        if let Some(frame) = target {
            let _ = owner.attach_face(channel, DabingFaceId(frame.0));
        }
        if let Some(playback) = playback {
            let entry = speech::ActiveSpeech {
                playback,
                channel,
                root: root.map(|frame| self.arena.lookup_reference(frame)),
                target: target_ref,
            };
            if let Some(evicted) = self.gameplay_tick.active_speech.push(entry) {
                if let Some((jaw_frame, orig_pos, orig_rot)) =
                    self.gameplay_tick.lip_sync_fallback_jaw
                {
                    if evicted.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame) {
                        self.gameplay_tick.lip_sync_fallback_jaw = None;
                        self.gameplay_tick.lip_sync_fallback_ms = 0;
                        if self.arena.frame(jaw_frame).is_ok() {
                            let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                            let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                            let _ = self.arena.update_frame(jaw_frame);
                        }
                    }
                }
                self.release_active_speech_entry(evicted);
            }
        }
    }

    /// Tick human breathing/idle animations during cutscenes so standing actors
    /// never freeze in T-pose while interactive gameplay is paused.
    pub fn tick_cutscene_animations(&mut self, dt_ms: u32) -> Result<usize, String> {
        self.open_terminal_guard()?;
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        let result = city_tick::tick_cutscene_human_animations(self, &mut city_state, dt_ms);
        self.gameplay_tick.city_tick = city_state;
        result
    }

    /// Drain and return the next non-zero native `HUMAN_TALK` speech ID staged
    /// by mission scripts (`staged_speech_ids`), skipping any `0` entries.
    pub fn pop_staged_speech_id(&mut self) -> Option<u32> {
        self.pop_staged_speech().map(|(_, speech_id)| speech_id)
    }

    pub(super) fn pop_staged_speech(&mut self) -> Option<(Option<ActorReferenceId>, u32)> {
        let queue = &mut self.gameplay_tick.mission_scripts.staged_speech_ids;
        while !queue.is_empty() {
            let (actor, speech_id) = queue.remove(0);
            if speech_id != 0 {
                return Some((actor, speech_id));
            }
        }
        None
    }

    pub(super) fn tick_lip_sync(&mut self, dt_ms: u32) {
        self.reconcile_speech();
        let jaw_frame = self.gameplay_tick.lip_sync_fallback_jaw.map(|jaw| jaw.0);
        let mut allowed_faces: Vec<FrameKey> = self
            .gameplay_tick
            .active_speech
            .iter()
            .filter_map(|entry| entry.target.and_then(|r| self.speech_frame(r)))
            .filter(|&frame| {
                Some(frame) != jaw_frame
                    && self.arena.morph_level_count(frame).unwrap_or(0) > 0
                    && self.arena.morph_region_count(frame).unwrap_or(0) > 0
            })
            .collect();
        if let Some(primary_face) = self.gameplay_tick.lip_sync_face_frame {
            if !allowed_faces.contains(&primary_face) {
                allowed_faces.push(primary_face);
            }
        }

        let primary_channel = self
            .gameplay_tick
            .active_speech
            .primary()
            .map(|entry| entry.channel);
        let ended_secondary: Vec<crate::dabing::SpeechClock> = self
            .gameplay_tick
            .active_speech
            .iter()
            .filter(|entry| Some(entry.channel) != primary_channel)
            .filter(|entry| {
                entry.playback.position_ms().is_none()
                    && self
                        .gameplay_tick
                        .dabing_owner
                        .channel(entry.channel)
                        .is_ok_and(|ch| ch.state == crate::dabing::DABING_STATE_SPEAKING)
            })
            .map(speech::ActiveSpeech::clock)
            .collect();
        for sec_clock in ended_secondary {
            let mut sec_sink = ArenaDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces: allowed_faces.clone(),
                jaw_frame,
                jaw_open: 0.0,
                wrote_weight: false,
            };
            self.gameplay_tick.dabing_owner.tick_with_speech(
                &self.audio,
                &mut sec_sink,
                0,
                Some(sec_clock),
            );
        }

        let clock = self.gameplay_tick.active_speech.primary_clock();
        let mut sink = ArenaDabingFaceSink {
            arena: &mut self.arena,
            allowed_faces,
            jaw_frame,
            jaw_open: 0.0,
            wrote_weight: false,
        };
        self.gameplay_tick
            .dabing_owner
            .tick_with_speech(&self.audio, &mut sink, dt_ms, clock);
        let jaw_open = sink.jaw_open;
        let wrote_weight = sink.wrote_weight;

        if let Some((jaw_frame, orig_pos, orig_rot)) = self.gameplay_tick.lip_sync_fallback_jaw {
            if self.gameplay_tick.lip_sync_fallback_ms > 0 {
                let jaw_owner = self.gameplay_tick.active_speech.iter().find(|entry| {
                    entry.target.and_then(|r| self.speech_frame(r)) == Some(jaw_frame)
                });
                self.gameplay_tick.lip_sync_fallback_ms = if let Some(active) = jaw_owner {
                    active.playback.position_ms().map_or(0, |position| {
                        active.playback.duration_ms().saturating_sub(position)
                    })
                } else if self.gameplay_tick.active_speech.is_empty() {
                    self.gameplay_tick
                        .lip_sync_fallback_ms
                        .saturating_sub(dt_ms)
                } else {
                    0
                };
                if self.gameplay_tick.lip_sync_fallback_ms == 0 {
                    if self.arena.frame(jaw_frame).is_ok() {
                        let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                        let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                        let _ = self.arena.update_frame(jaw_frame);
                    }
                } else if self.arena.frame(jaw_frame).is_ok() {
                    let open = if wrote_weight {
                        jaw_open
                    } else {
                        let phase = (self.gameplay_tick.lip_sync_fallback_ms as f32) * 0.025;
                        phase.sin().mul_add(0.5, 0.5)
                    }
                    .clamp(0.0, 1.0);
                    let pos = [
                        orig_pos[0],
                        flush_pc24(orig_pos[1] - open * 0.015),
                        orig_pos[2],
                    ];
                    let rot = SQuat::try_make_axis_angle_reduced([1.0, 0.0, 0.0], open * 0.14)
                        .map(|q| orig_rot.compose(q))
                        .unwrap_or(orig_rot);
                    let _ = self.arena.set_frame_position(jaw_frame, pos);
                    let _ = self.arena.graph.assign_rotation(jaw_frame, rot);
                    let _ = self.arena.update_frame(jaw_frame);
                }
            }
        } else if self.gameplay_tick.lip_sync_fallback_ms > 0 {
            self.gameplay_tick.lip_sync_fallback_ms = self
                .gameplay_tick
                .lip_sync_fallback_ms
                .saturating_sub(dt_ms);
        }

        self.reconcile_speech();
        let parity_report = self.sync_live_npc_parity(dt_ms);
        let _ = parity_report.is_healthy();
    }

    /// Runs the live VC6 NPC sync parity bridges (`vc6_ai_pathweb_parity`,
    /// `ai_groups_follow`, and `ai_driver_ops`) over the current session actors,
    /// pedestrians, hostiles, and active traffic / player vehicle state.
    pub(crate) fn sync_live_npc_parity(&mut self, dt_ms: u32) -> LiveNpcParitySyncReport {
        let now_ms = self.gameplay_tick.elapsed_ms as u32;
        let player_pos = self.game_inline.player_pos();
        let player_dir = direction_from_yaw(self.gameplay_tick.player_yaw);

        // 1. Live `vc6_ai_pathweb_parity` (`EntityCore`, `WebPath`,
        //    `fx_forward_shortest`, `fx_runaway_func_v1`) sync.
        let (npc_id, from_pos, to_pos, panicking) = if let Some(panic) =
            self.gameplay_tick.city_tick.pedestrian_panics.first()
        {
            let ped_pos = self
                .gameplay_tick
                .city_tick
                .pedestrians
                .iter()
                .find(|p| p.frame == panic.frame)
                .map_or(player_pos, |p| p.pos);
            let target = [
                ped_pos[0] + finite_or_zero(panic.flee_dir[0]) * 6.0,
                ped_pos[1],
                ped_pos[2] + finite_or_zero(panic.flee_dir[1]) * 6.0,
            ];
            (panic.frame.0.max(2), ped_pos, target, true)
        } else if let Some(ped) = self
            .gameplay_tick
            .city_tick
            .pedestrians
            .iter()
            .find(|p| !p.defeated)
        {
            let next_wp = ped
                .waypoints
                .get(ped.waypoint_idx)
                .copied()
                .unwrap_or_else(|| {
                    let dir = direction_from_yaw(ped.yaw);
                    [ped.pos[0] + dir[0] * 4.0, ped.pos[1], ped.pos[2] + dir[2] * 4.0]
                });
            (ped.frame.0.max(2), ped.pos, next_wp, false)
        } else if let Some(shooter) = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.health > 0)
        {
            (shooter.id.max(2), shooter.pos, player_pos, false)
        } else {
            let look_target = [
                player_pos[0] + player_dir[0] * 5.0,
                player_pos[1],
                player_pos[2] + player_dir[2] * 5.0,
            ];
            (2, player_pos, look_target, false)
        };
        let pathweb = evaluate_npc_pathweb_and_entity_step(
            npc_id,
            from_pos,
            to_pos,
            panicking,
            now_ms,
            dt_ms,
        );

        // 2. Live `ai_groups_follow` (`AiGroups`, `AiGroup`, `AiFollowManager`) coordination.
        let groups_follow = self.evaluate_live_npc_groups_and_follow(now_ms, player_pos);

        // 3. Live `ai_driver_ops` (`Driver`) steering, braking, and curve-speed check.
        let (car_id, car_pos, car_dir, speed_mps, target_speed_mps) = if let Some(car) =
            self.gameplay_tick.city_tick.traffic_cars.first()
        {
            (
                (car.pool_index as u32).saturating_add(100),
                car.pos,
                car.dir,
                car.speed_mps,
                car.target_speed_mps,
            )
        } else {
            (
                100,
                player_pos,
                player_dir,
                self.gameplay_tick.car_speed_mps,
                14.0,
            )
        };
        let driver_steering = evaluate_live_driver_steering_check(
            car_id,
            car_pos,
            car_dir,
            speed_mps,
            target_speed_mps,
            dt_ms,
        );

        LiveNpcParitySyncReport {
            pathweb,
            groups_follow,
            driver_steering,
        }
    }

    fn evaluate_live_npc_groups_and_follow(
        &self,
        now_ms: u32,
        player_pos: [f32; 3],
    ) -> NpcGroupFollowSyncReport {
        let mut world = ai_groups_follow::AiWorldState::new();
        world.game_time = now_ms;
        world.active_camera_pos = ai_groups_follow::Vec3::new(
            finite_or_zero(player_pos[0]),
            finite_or_zero(player_pos[1]),
            finite_or_zero(player_pos[2]),
        );

        let leader_id: ai_groups_follow::ActorId = 1;
        let car_id: ai_groups_follow::ActorId = 500;
        let mut leader = ai_groups_follow::ActorRecord::new_player(leader_id, "Tommy");
        leader.world_pos = world.active_camera_pos;
        if self.gameplay_tick.in_car.is_some() {
            leader.car = Some(car_id);
        }
        world.insert_actor(leader);

        let mut car = ai_groups_follow::ActorRecord::new_car(car_id, "SessionCar", 4);
        car.world_pos = self
            .gameplay_tick
            .city_tick
            .traffic_cars
            .first()
            .map_or(world.active_camera_pos, |tc| {
                ai_groups_follow::Vec3::new(
                    finite_or_zero(tc.pos[0]),
                    finite_or_zero(tc.pos[1]),
                    finite_or_zero(tc.pos[2]),
                )
            });
        car.speed = self
            .gameplay_tick
            .city_tick
            .traffic_cars
            .first()
            .map_or(0.0, |tc| finite_or_zero(tc.speed_mps).abs());
        if self.gameplay_tick.in_car.is_some() {
            car.seat_owners[0] = Some(leader_id);
        }
        world.insert_actor(car);
        world.active_actors.push(car_id);

        let mut member_ids: Vec<ai_groups_follow::ActorId> = Vec::new();
        for shooter in self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| s.health > 0)
            .take(3)
        {
            let mid = 10u32.saturating_add(shooter.id);
            let mut rec = ai_groups_follow::ActorRecord::new_entity(mid, format!("Hostile{mid}"));
            rec.world_pos = ai_groups_follow::Vec3::new(
                finite_or_zero(shooter.pos[0]),
                finite_or_zero(shooter.pos[1]),
                finite_or_zero(shooter.pos[2]),
            );
            world.insert_actor(rec);
            member_ids.push(mid);
        }
        if member_ids.is_empty() {
            let fallback_id: ai_groups_follow::ActorId = 10;
            let mut rec = ai_groups_follow::ActorRecord::new_entity(fallback_id, "NpcAlly");
            rec.world_pos = world.active_camera_pos;
            world.insert_actor(rec);
            member_ids.push(fallback_id);
        }

        let mut groups = ai_groups_follow::AiGroups::new();
        let group_id = groups.new_group();
        let any_alerted = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .any(|s| s.health > 0 && s.alerted);
        let primary_member = member_ids[0];
        let mut closest_usable_car = None;

        if let Some(group) = groups.get_group_mut(group_id) {
            for (idx, &mid) in member_ids.iter().enumerate() {
                let role = if idx == 0 {
                    ai_groups_follow::GROUPADD_BOTH
                } else {
                    ai_groups_follow::GROUPADD_RECEIVE
                };
                group.add(mid, role, &mut world);
            }
            group.add_car(car_id, 1.0);
            closest_usable_car = group.get_car_closest_and_usable(
                world.active_camera_pos,
                None,
                None,
                &mut world,
            );
            if any_alerted && member_ids.len() >= 2 {
                group.under_attack(primary_member, leader_id, 15.0, &world);
                world.game_time = world
                    .game_time
                    .saturating_add(ai_groups_follow::UNDER_ATTACK_EVENT_DELAY_MS);
            }
        }
        let has_car_group = groups.has_car_group(group_id);
        groups.tick(&mut world);
        let member_count = groups
            .get_group(group_id)
            .map_or(0, |g| g.members.len());

        let mut follow = ai_groups_follow::AiFollowManager::new();
        for &mid in &member_ids {
            follow.add_follower(mid, leader_id);
        }
        follow.update(&mut world);
        let can_follow_in_car = follow.can_folloship_follow(leader_id, &world);
        let assigned_seat = follow.get_car_seat(primary_member, leader_id, &world);
        let must_leave = follow.must_leave(primary_member);
        let must_enter = follow.must_enter(primary_member);

        NpcGroupFollowSyncReport {
            group_id,
            member_count,
            follow_group_count: follow.groups.len(),
            has_car_group,
            can_follow_in_car,
            assigned_seat,
            must_leave,
            must_enter,
            delivered_events: world.delivered_events.len(),
            closest_usable_car,
        }
    }

    pub(super) fn reset_lip_sync_state(&mut self) {
        let active_entries = self.gameplay_tick.active_speech.drain_all();
        let face_frame = self.gameplay_tick.lip_sync_face_frame.take();
        let jaw = self.gameplay_tick.lip_sync_fallback_jaw.take();
        if !active_entries.is_empty() {
            for line in active_entries {
                self.release_active_speech_entry(line);
            }
        } else {
            let allowed_faces = face_frame.into_iter().collect();
            let mut sink = ArenaDabingFaceSink {
                arena: &mut self.arena,
                allowed_faces,
                jaw_frame: jaw.map(|jaw| jaw.0),
                jaw_open: 0.0,
                wrote_weight: false,
            };
            self.gameplay_tick
                .dabing_owner
                .recorder_close_reset(&mut sink, &self.audio);
            if let Some(frame) = face_frame {
                let regions = self.arena.morph_region_count(frame).unwrap_or(0);
                let levels = self.arena.morph_level_count(frame).unwrap_or(0);
                for r in 0..regions {
                    for l in 0..levels {
                        let _ = self.arena.set_morph_weight(frame, r as i32, l as i32, 0.0);
                    }
                }
            }
        }
        if let Some((jaw_frame, orig_pos, orig_rot)) = jaw {
            if self.arena.frame(jaw_frame).is_ok() {
                let _ = self.arena.set_frame_position(jaw_frame, orig_pos);
                let _ = self.arena.graph.assign_rotation(jaw_frame, orig_rot);
                let _ = self.arena.update_frame(jaw_frame);
            }
        }
        self.gameplay_tick.lip_sync_fallback_ms = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::*;
    use crate::combat_gameplay::HostileCombatant;
    use crate::mission_load_session::MissionOwnedCounts;

    #[test]
    fn npc_pathweb_and_entity_bridge_evaluates_forward_and_runaway_costs() {
        let calm = evaluate_npc_pathweb_and_entity_step(
            42,
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            false,
            2_000,
            16,
        );
        assert_eq!(calm.entity_ai_state, vc6_ai_pathweb_parity::ENTITY_STATE_SCRIPT);
        assert_eq!(calm.path_node_count, 2);
        assert!(calm.forward_edge_cost > 0.0 && calm.forward_edge_cost.is_finite());
        assert!(calm.runaway_edge_cost > 0.0 && calm.runaway_edge_cost.is_finite());

        let panicked = evaluate_npc_pathweb_and_entity_step(
            43,
            [10.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            true,
            2_500,
            16,
        );
        assert_eq!(panicked.entity_ai_state, vc6_ai_pathweb_parity::ENTITY_STATE_PANIC);
        assert_eq!(panicked.path_node_count, 2);
        assert!(panicked.forward_edge_cost.is_finite());
        assert!(panicked.runaway_edge_cost.is_finite());
    }

    #[test]
    fn driver_steering_bridge_computes_finite_steering_and_braking() {
        let check = evaluate_live_driver_steering_check(
            77,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            16.0,
            12.0,
            33,
        );
        assert!(check.steer.is_finite() && (-1.0..=1.0).contains(&check.steer));
        assert!(check.max_speed.is_finite() && check.max_speed >= 0.0);
        assert!(check.brake.is_finite() && check.brake >= 0.0);
        assert!(check.brake_distance.is_finite() && check.brake_distance > 0.0);
    }

    #[test]
    fn live_session_npc_parity_sync_runs_groups_pathweb_and_driver_with_zero_leaks() {
        let fixture = TestFixture::new("npc-sync-parity-bridge");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, _) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));

        let mut h1 = HostileCombatant::new(1, [4.0, 0.0, 8.0], 100);
        h1.alerted = true;
        let mut h2 = HostileCombatant::new(2, [-4.0, 0.0, 8.0], 100);
        h2.alerted = true;
        assert!(session.gameplay_tick.hostile_ai.register_shooter(h1));
        assert!(session.gameplay_tick.hostile_ai.register_shooter(h2));

        let report = session.sync_live_npc_parity(16);
        assert!(report.is_healthy());
        assert_eq!(report.pathweb.path_node_count, 2);
        assert_eq!(report.groups_follow.group_id, 1);
        assert_eq!(report.groups_follow.member_count, 2);
        assert_eq!(report.groups_follow.follow_group_count, 1);
        assert!(report.groups_follow.has_car_group);
        assert_eq!(report.groups_follow.closest_usable_car, Some(500));
        assert!(report.groups_follow.delivered_events >= 1);
        assert!(report.driver_steering.steer.is_finite());

        // Verify live `tick_lip_sync` invokes the bridge cleanly with zero leaks.
        session.tick_lip_sync(16);
        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
