//! Combat target synchronization, gunshot/melee hit reconciliation, hostile visuals,
//! live VC6 `AiEntity` combat posture/target evaluation, and dropped weapons.
#![forbid(unsafe_code)]

use lhr_decomp_parity::{ai_entity_core, vc6_ai_pathweb_parity};

use super::*;

/// Synthetic `ai_entity_core::ActorId` representing Tommy during hostile combat ticks.
const COMBAT_ENTITY_PLAYER_ID: u32 = 0x7fff_fffe;

/// Compact input bundle for live VC6 `ai_entity_core::AiEntity` hostile evaluation.
#[derive(Clone, Copy, Debug)]
pub(super) struct HostileCombatEvalInput {
    pub(super) hostile_id: u32,
    pub(super) is_police: bool,
    pub(super) world_pos: [f32; 3],
    pub(super) frame_dir: [f32; 3],
    pub(super) player_pos: [f32; 3],
    pub(super) health: i32,
    pub(super) alerted: bool,
    pub(super) crouching: bool,
    pub(super) took_damage: bool,
    pub(super) damage_taken: f32,
    pub(super) weapon_item_id: u16,
    pub(super) now_ms: u32,
}

/// Live hostile state-switching, posture, and target-line evaluation produced by
/// `lhr_decomp_parity::ai_entity_core::AiEntity` and `vc6_ai_pathweb_parity::dot_product`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HostileEntityCombatEval {
    pub(super) ai_state: u32,
    pub(super) fight_target: Option<u32>,
    pub(super) can_safe_shoot: bool,
    pub(super) facing_player_dot: f32,
    pub(super) posture_crouching: bool,
    pub(super) weapon_armed: bool,
    pub(super) weapon_best_range: f32,
    pub(super) friendly_in_fire_line: bool,
}

/// Evaluates front-facing hit alignment via VC6 `vc6_ai_pathweb_parity::dot_product` (`0x00523370`).
pub(super) fn hostile_facing_target_dot(
    frame_dir: [f32; 3],
    from_pos: [f32; 3],
    to_pos: [f32; 3],
) -> f32 {
    let dir = vc6_ai_pathweb_parity::Vec3::new(
        finite_or_zero(frame_dir[0]),
        0.0,
        finite_or_zero(frame_dir[2]),
    );
    let to_target = vc6_ai_pathweb_parity::Vec3::new(
        finite_or_zero(to_pos[0] - from_pos[0]),
        0.0,
        finite_or_zero(to_pos[2] - from_pos[2]),
    );
    finite_or_zero(vc6_ai_pathweb_parity::dot_product(dir, to_target))
}

/// Minimal pure-std `ai_entity_core::AiWorldContext` adapter for live hostile combat ticks.
struct CombatEntityWorld {
    game_time_ms: u32,
    player_id: ai_entity_core::ActorId,
    actors: Vec<(ai_entity_core::ActorId, u32, ai_entity_core::Vec3)>,
    in_fire_line_events: Vec<ai_entity_core::ActorId>,
}

impl CombatEntityWorld {
    fn new(
        game_time_ms: u32,
        player_pos: [f32; 3],
        siblings: &[(u32, [f32; 3])],
    ) -> Self {
        let player_id = ai_entity_core::ActorId(COMBAT_ENTITY_PLAYER_ID);
        let mut actors = Vec::with_capacity(siblings.len() + 1);
        actors.push((
            player_id,
            ai_entity_core::ACTOR_PLAYER,
            ai_entity_core::Vec3::new(
                finite_or_zero(player_pos[0]),
                finite_or_zero(player_pos[1]),
                finite_or_zero(player_pos[2]),
            ),
        ));
        for &(sid, pos) in siblings {
            actors.push((
                ai_entity_core::ActorId(sid),
                ai_entity_core::ACTOR_ENTITY,
                ai_entity_core::Vec3::new(
                    finite_or_zero(pos[0]),
                    finite_or_zero(pos[1]),
                    finite_or_zero(pos[2]),
                ),
            ));
        }
        Self {
            game_time_ms,
            player_id,
            actors,
            in_fire_line_events: Vec::new(),
        }
    }
}

impl ai_entity_core::AiWorldContext for CombatEntityWorld {
    fn game_time(&self) -> u32 {
        self.game_time_ms
    }
    fn player_id(&self) -> Option<ai_entity_core::ActorId> {
        Some(self.player_id)
    }
    fn actor_type(&self, id: ai_entity_core::ActorId) -> Option<u32> {
        self.actors
            .iter()
            .find(|(aid, _, _)| *aid == id)
            .map(|(_, ty, _)| *ty)
    }
    fn actor_has_frame(&self, id: ai_entity_core::ActorId) -> bool {
        self.actors.iter().any(|(aid, _, _)| *aid == id)
    }
    fn actor_alive(&self, id: ai_entity_core::ActorId) -> bool {
        self.actors.iter().any(|(aid, _, _)| *aid == id)
    }
    fn actor_ready(&self, id: ai_entity_core::ActorId) -> bool {
        self.actors.iter().any(|(aid, _, _)| *aid == id)
    }
    fn actor_crouching(&self, _id: ai_entity_core::ActorId) -> bool {
        false
    }
    fn actor_vehicle_action(&self, _id: ai_entity_core::ActorId) -> u32 {
        0
    }
    fn actor_world_pos(&self, id: ai_entity_core::ActorId) -> Option<ai_entity_core::Vec3> {
        self.actors
            .iter()
            .find(|(aid, _, _)| *aid == id)
            .map(|(_, _, pos)| *pos)
    }
    fn actor_world_dir(&self, _id: ai_entity_core::ActorId) -> Option<ai_entity_core::Vec3> {
        Some(ai_entity_core::Vec3::FORWARD)
    }
    fn actor_neck_pos(&self, _id: ai_entity_core::ActorId) -> Option<ai_entity_core::Vec3> {
        None
    }
    fn actor_velocity(&self, _id: ai_entity_core::ActorId) -> ai_entity_core::Vec3 {
        ai_entity_core::Vec3::ZERO
    }
    fn actor_car(&self, _id: ai_entity_core::ActorId) -> Option<ai_entity_core::ActorId> {
        None
    }
    fn actor_has_weapon_in_hand(&self, _id: ai_entity_core::ActorId) -> bool {
        true
    }
    fn actor_blob(
        &self,
        _id: ai_entity_core::ActorId,
        _back: usize,
    ) -> Option<ai_entity_core::AiBlob> {
        None
    }
    fn find_actor_by_name(&self, _name: &str) -> Option<ai_entity_core::ActorId> {
        None
    }
    fn active_actor_ids(&self) -> Vec<ai_entity_core::ActorId> {
        self.actors.iter().map(|(id, _, _)| *id).collect()
    }

    fn car_speed(&self, _car: ai_entity_core::ActorId) -> f32 {
        0.0
    }
    fn car_num_seats(&self, _car: ai_entity_core::ActorId) -> u32 {
        0
    }
    fn car_seat_owner(
        &self,
        _car: ai_entity_core::ActorId,
        _seat: u32,
    ) -> Option<ai_entity_core::ActorId> {
        None
    }
    fn car_is_window_open(&self, _car: ai_entity_core::ActorId, _seat: u32) -> bool {
        false
    }
    fn car_open_window(&mut self, _car: ai_entity_core::ActorId, _seat: u32, _open: bool) {}
    fn car_model_right(&self, _car: ai_entity_core::ActorId) -> ai_entity_core::Vec3 {
        ai_entity_core::Vec3::new(1.0, 0.0, 0.0)
    }
    fn car_seat_is_left(&self, _car: ai_entity_core::ActorId, seat: u32) -> bool {
        (seat & 1) == 0
    }
    fn car_tank_pos(&self, _car: ai_entity_core::ActorId) -> ai_entity_core::Vec3 {
        ai_entity_core::Vec3::ZERO
    }
    fn car_is_usable(&self, _car: ai_entity_core::ActorId, _mask: u32) -> bool {
        false
    }
    fn car_placement(
        &self,
        _car: ai_entity_core::ActorId,
        _seat: u32,
    ) -> Option<(ai_entity_core::Vec3, ai_entity_core::Vec3)> {
        None
    }
    fn rail_in_stop(&self, _rail: ai_entity_core::ActorId) -> bool {
        false
    }
    fn rail_outer_entry(
        &self,
        _rail: ai_entity_core::ActorId,
        _seat: i32,
    ) -> Option<(ai_entity_core::Vec3, ai_entity_core::Vec3)> {
        None
    }
    fn rail_lock(&mut self, _rail: ai_entity_core::ActorId) {}
    fn rail_unlock(&mut self, _rail: ai_entity_core::ActorId) {}
    fn set_salina_v_kine(&mut self, _on: bool) {}
    fn door_state(&self, _door: ai_entity_core::ActorId) -> u32 {
        ai_entity_core::DOOR_STATE_CLOSED
    }
    fn door_set_state(
        &mut self,
        _door: ai_entity_core::ActorId,
        _state: u32,
        _user: ai_entity_core::ActorId,
    ) {
    }

    fn test_line_h(
        &self,
        _from: ai_entity_core::Vec3,
        _delta: ai_entity_core::Vec3,
    ) -> Option<ai_entity_core::LineHit> {
        None
    }
    fn test_line_h_dynamic(
        &self,
        _from: ai_entity_core::Vec3,
        _delta: ai_entity_core::Vec3,
    ) -> bool {
        false
    }
    fn test_sphere_b(
        &self,
        _from: ai_entity_core::Vec3,
        _delta: ai_entity_core::Vec3,
        _radius: f32,
    ) -> bool {
        false
    }
    fn find_way_shortest(
        &mut self,
        _from: ai_entity_core::Vec3,
        _to: ai_entity_core::Vec3,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<ai_entity_core::AiPath> {
        None
    }
    fn find_way_runaway(
        &mut self,
        _threat: ai_entity_core::Vec3,
        _from: ai_entity_core::Vec3,
        _dist: f32,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<ai_entity_core::AiPath> {
        None
    }
    fn find_way_corner_near(
        &mut self,
        _from: ai_entity_core::Vec3,
        _threat: ai_entity_core::Vec3,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<(ai_entity_core::AiPath, ai_entity_core::AiCornerHideInfo)> {
        None
    }
    fn find_way_forward(
        &mut self,
        _from: ai_entity_core::Vec3,
        _to: ai_entity_core::Vec3,
        _end_dist_sq: f32,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<ai_entity_core::AiPath> {
        None
    }
    fn find_way_search(
        &mut self,
        _from: ai_entity_core::Vec3,
        _center: ai_entity_core::Vec3,
        _max_center_dist_sq: f32,
        _way_mode: u32,
        _rerouted: bool,
    ) -> Option<ai_entity_core::AiPath> {
        None
    }
    fn corner_query(
        &self,
        _corner: ai_entity_core::CornerId,
    ) -> Option<ai_entity_core::CornerSnapshot> {
        None
    }
    fn corner_claim(
        &mut self,
        _corner: ai_entity_core::CornerId,
        _user: ai_entity_core::ActorId,
        _now: u32,
    ) {
    }
    fn has_corner_vis_hide(
        &self,
        _corner: ai_entity_core::CornerId,
        _threat: ai_entity_core::Vec3,
        _crouching: bool,
    ) -> Option<(ai_entity_core::Vec3, ai_entity_core::Vec3, u32)> {
        None
    }

    fn follow_add_follower(
        &mut self,
        _follower: ai_entity_core::ActorId,
        _target: ai_entity_core::ActorId,
    ) {
    }
    fn follow_del_follower(&mut self, _target: ai_entity_core::ActorId) {}
    fn follow_must_leave(&self, _entity: ai_entity_core::ActorId) -> bool {
        false
    }
    fn follow_must_enter(&self, _entity: ai_entity_core::ActorId) -> bool {
        false
    }
    fn follow_can_follow(&self, _target: ai_entity_core::ActorId) -> bool {
        false
    }
    fn follow_get_car_seat(
        &self,
        _entity: ai_entity_core::ActorId,
        _target: ai_entity_core::ActorId,
    ) -> i32 {
        -1
    }
    fn follow_event(&mut self, _ev: u32, _entity: ai_entity_core::ActorId) {}

    fn group_under_attack(
        &mut self,
        _group_id: u32,
        _victim: ai_entity_core::ActorId,
        _attacker: Option<ai_entity_core::ActorId>,
        _weight: f32,
    ) {
    }
    fn group_get_sniff(
        &mut self,
        _group_id: u32,
        _entity: ai_entity_core::ActorId,
        _target: ai_entity_core::ActorId,
    ) {
    }
    fn groups_lock_until(&mut self, _until: u32) {}

    fn police_action_by_id(&self, _action_id: u32) -> Option<ai_entity_core::PoliceActionSnapshot> {
        None
    }
    fn police_action_for_entity(
        &self,
        _entity: ai_entity_core::ActorId,
    ) -> Option<ai_entity_core::PoliceActionSnapshot> {
        None
    }
    fn police_restart_action(&mut self, _action_id: u32) {}
    fn police_set_action_flag(&mut self, _action_id: u32, _flag: u32) {}
    fn police_invalidate_actor(&mut self, _act: ai_entity_core::ActorId) {}
    fn police_escalate_kill(&mut self, _suspect: ai_entity_core::ActorId) {}
    fn police_escalate_arrest(&mut self, _suspect: ai_entity_core::ActorId) {}
    fn police_warn_driver(
        &mut self,
        _target: ai_entity_core::ActorId,
        _officer: ai_entity_core::ActorId,
    ) {
    }
    fn police_is_busting(&self, _target: ai_entity_core::ActorId) -> bool {
        false
    }
    fn police_report_call(&mut self, _suspect: ai_entity_core::ActorId) {}
    fn police_arrest_begin(
        &mut self,
        _officer: ai_entity_core::ActorId,
        _target: ai_entity_core::ActorId,
    ) {
    }
    fn police_arrest_end(
        &mut self,
        _officer: ai_entity_core::ActorId,
        _target: ai_entity_core::ActorId,
        _is_fine: bool,
    ) {
    }
    fn police_whistle_alert(
        &mut self,
        _target: ai_entity_core::ActorId,
        _pos: ai_entity_core::Vec3,
        _radius: f32,
    ) {
    }

    fn telephones(&self) -> Vec<ai_entity_core::Vec3> {
        Vec::new()
    }
    fn find_child_frame(
        &self,
        _actor: ai_entity_core::ActorId,
        _name: &str,
    ) -> Option<ai_entity_core::FrameId> {
        None
    }
    fn register_using_object(&mut self, _obj: ai_entity_core::UsingObject) {}
    fn emit_entity_event(
        &mut self,
        target: ai_entity_core::ActorId,
        _sender: ai_entity_core::ActorId,
        event_id: u32,
    ) {
        if event_id == ai_entity_core::ENTITY_EVENT_IN_FIRE_LINE {
            self.in_fire_line_events.push(target);
        }
    }
    fn death_human_talk(&mut self, _entity: ai_entity_core::ActorId) {}
    fn target_drop_weapon(&mut self, _target: ai_entity_core::ActorId) {}
    fn target_set_pose(
        &mut self,
        _target: ai_entity_core::ActorId,
        _pos: ai_entity_core::Vec3,
        _dir: ai_entity_core::Vec3,
    ) {
    }
    fn target_play_anim(&mut self, _target: ai_entity_core::ActorId, _anim: &str) -> u32 {
        0
    }
    fn score_add(&mut self, _delta: i32) {}
}

/// Evaluates VC6 `ai_entity_core::AiEntity` combat state switching, weapon
/// selection/range, friendly-fire target line (`can_safe_shoot`), and facing
/// dot product (`vc6_ai_pathweb_parity::dot_product`) for a live hostile tick.
pub(super) fn evaluate_hostile_entity_combat_state(
    input: HostileCombatEvalInput,
    siblings: &[(u32, [f32; 3])],
) -> HostileEntityCombatEval {
    let facing_player_dot =
        hostile_facing_target_dot(input.frame_dir, input.world_pos, input.player_pos);
    let mut world = CombatEntityWorld::new(input.now_ms, input.player_pos, siblings);
    let player_id = ai_entity_core::ActorId(COMBAT_ENTITY_PLAYER_ID);

    let mut entity = ai_entity_core::AiEntity::new();
    entity.id = ai_entity_core::ActorId(input.hostile_id);
    entity.faction = if input.is_police {
        ai_entity_core::ENTITY_FACTION_POLICE
    } else {
        ai_entity_core::ENTITY_FACTION_MAFIOSO
    };
    entity.pos = ai_entity_core::Vec3::new(
        finite_or_zero(input.world_pos[0]),
        finite_or_zero(input.world_pos[1]),
        finite_or_zero(input.world_pos[2]),
    );
    entity.dir = ai_entity_core::Vec3::new(
        finite_or_zero(input.frame_dir[0]),
        0.0,
        finite_or_zero(input.frame_dir[2]),
    );
    entity.crouching = input.crouching;

    let spec = crate::combat_gameplay::weapon_spec_for_item_id(input.weapon_item_id);
    let (weapon_kind, item_flags) = match spec.kind {
        crate::combat_gameplay::MafiaWeaponKind::Pistol => (
            ai_entity_core::WEAPON_KIND_PISTOL,
            ai_entity_core::ITEMF_WEAPON,
        ),
        crate::combat_gameplay::MafiaWeaponKind::Smg => (
            ai_entity_core::WEAPON_KIND_SMG,
            ai_entity_core::ITEMF_WEAPON,
        ),
        crate::combat_gameplay::MafiaWeaponKind::Shotgun
        | crate::combat_gameplay::MafiaWeaponKind::Rifle => (
            ai_entity_core::WEAPON_KIND_RIFLE,
            ai_entity_core::ITEMF_WEAPON,
        ),
        crate::combat_gameplay::MafiaWeaponKind::Melee
        | crate::combat_gameplay::MafiaWeaponKind::Thrown => (
            ai_entity_core::WEAPON_KIND_FISTS,
            ai_entity_core::ITEMF_MELEE,
        ),
    };
    let item_id_u32 = u32::from(input.weapon_item_id);
    entity.inventory.register_item_def(ai_entity_core::ItemDef {
        id: item_id_u32,
        flags: item_flags,
        kind: weapon_kind,
        min_range: 0.0,
        best_range: (spec.range_m * 0.5).max(4.0),
        range: spec.range_m,
        accuracy: (spec.spread_rad * 100.0).max(0.5),
        ..ai_entity_core::ItemDef::default()
    });
    entity.inventory.right_hand = ai_entity_core::GameItem {
        id: item_id_u32,
        clip_out: 0,
        ammo_loaded: spec.mag_size.max(1) as i32,
        ammo_spare: spec.max_reserve as i32,
    };
    entity.weapon_kind = weapon_kind;
    entity.weapon_get_info();
    entity.weapon_choose(&world);

    let (anger, fear) = if input.alerted || input.took_damage {
        let anger_val = if input.took_damage { 0.95 } else { 0.80 };
        let fear_val = if input.health <= 10 && !input.is_police {
            1.10
        } else if input.health <= 30 {
            0.35
        } else {
            0.15
        };
        (anger_val, fear_val)
    } else {
        (0.0, 0.0)
    };

    entity.logs.entries.push(ai_entity_core::AiCharacterLog {
        character: player_id,
        relation: ai_entity_core::LOGREL_ENEMY,
        anger,
        fear,
        seen_time: input.now_ms,
        ..ai_entity_core::AiCharacterLog::default()
    });

    for (slot_idx, &(sid, _)) in siblings
        .iter()
        .take(ai_entity_core::VISLOG_ENTRIES)
        .enumerate()
    {
        let sibling_id = ai_entity_core::ActorId(sid);
        entity.vis_logs.entries[slot_idx] = ai_entity_core::AiVisEntry {
            actor: Some(sibling_id),
            ..ai_entity_core::AiVisEntry::default()
        };
        entity.logs.entries.push(ai_entity_core::AiCharacterLog {
            character: sibling_id,
            relation: ai_entity_core::LOGREL_FRIEND,
            ..ai_entity_core::AiCharacterLog::default()
        });
    }

    if input.took_damage {
        entity.event(
            player_id,
            ai_entity_core::ENTITY_EVENT_ATTACKED,
            ai_entity_core::EventData::Damage(finite_or_zero(input.damage_taken).max(1.0)),
            &mut world,
        );
    }

    entity.state_switcher(&mut world);
    if input.is_police && (input.alerted || input.took_damage) {
        entity.force_ai(
            ai_entity_core::ENTITY_STATE_POLICE,
            ai_entity_core::ENTITY_SUB_POLICE_FIGHT as u32,
            0,
            0.0,
            &mut world,
        );
    }

    let can_safe_shoot = entity.can_safe_shoot(player_id, false, false, &mut world);
    let friendly_in_fire_line = !world.in_fire_line_events.is_empty();

    HostileEntityCombatEval {
        ai_state: entity.ai_state,
        fight_target: entity.fight_target.map(|id| id.0),
        can_safe_shoot,
        facing_player_dot,
        posture_crouching: entity.crouching,
        weapon_armed: entity.weapon_is_armed(),
        weapon_best_range: finite_or_zero(entity.weapon_get_best_range()),
        friendly_in_fire_line,
    }
}

impl MissionLoadSession {
    /// Ground all newly registered `campaign_chapter` and `mise14_parnik` hostiles onto
    /// the real static terrain surface rather than copying `start_pos[1]`.
    pub(super) fn ground_mission_hostiles(&mut self, hint_y: f32) {
        let base_y = finite_or_zero(hint_y);
        if self.gameplay_tick.campaign_chapter.active {
            let count = self.gameplay_tick.campaign_chapter.enemy_count;
            for idx in 0..count {
                let enemy = self.gameplay_tick.campaign_chapter.enemies[idx];
                if !enemy.alive || !enemy.pos_xz[0].is_finite() || !enemy.pos_xz[1].is_finite() {
                    continue;
                }
                let grounded_y =
                    self.query_ground_height([enemy.pos_xz[0], base_y, enemy.pos_xz[1]]);
                let shooter_id = (idx + 1) as u32;
                let hp = enemy.hp.ceil().max(1.0) as i32;
                let _ = self.gameplay_tick.hostile_ai.update_shooter_pos(
                    shooter_id,
                    [enemy.pos_xz[0], grounded_y, enemy.pos_xz[1]],
                    hp,
                );
                self.gameplay_tick
                    .combat_target_y
                    .insert(CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32, grounded_y);
            }
        }
        if self.gameplay_tick.mise14_parnik.active
            && matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            let g = self.gameplay_tick.mise14_parnik.councilman_xz;
            if g[0].is_finite() && g[1].is_finite() {
                let grounded_y = self.query_ground_height([g[0], base_y, g[1]]);
                let _ = self
                    .gameplay_tick
                    .hostile_ai
                    .update_shooter_pos_only(PARNIK_GUARD_HOSTILE_ID, [g[0], grounded_y, g[1]]);
                self.gameplay_tick.combat_target_y.insert(
                    HOSTILE_AI_TARGET_ID_BASE + PARNIK_GUARD_HOSTILE_ID,
                    grounded_y,
                );
            }
        }
    }

    /// Broadcast a non-silenced player firearm shot (`ARENA_SOUND_SHOT`) into
    /// the native AI director's auditory sensor queue.
    pub(super) fn record_player_firearm_shot_noise(&mut self, pos: [f32; 3]) {
        let active_item_id = self.gameplay_tick.weapons.active_item_id();
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let is_non_silenced_firearm = matches!(
            spec.kind,
            crate::combat_gameplay::MafiaWeaponKind::Pistol
                | crate::combat_gameplay::MafiaWeaponKind::Smg
                | crate::combat_gameplay::MafiaWeaponKind::Shotgun
                | crate::combat_gameplay::MafiaWeaponKind::Rifle
        );
        if is_non_silenced_firearm {
            let now_ms = self.gameplay_tick.elapsed_ms as u32;
            self.gameplay_tick
                .native_ai
                .record_player_gunshot(pos, now_ms);
        }
    }

    // These are host-only reactions shared by projectiles and vehicle
    // blasts. The live actor pass, including traffic, has already run.
    pub(super) fn apply_host_explosion_reactions(
        &mut self,
        ev: crate::grenade_explosions::ExplosionEvent,
        player_pos: [f32; 3],
    ) -> bool {
        let now_ms = self.gameplay_tick.elapsed_ms as u32;
        self.gameplay_tick
            .native_ai
            .record_player_gunshot(ev.pos, now_ms);
        // Apply explosive blast damage to nearby armed police shooters.
        let police_hits: Vec<(u32, [f32; 3], i32)> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|s| s.health > 0 && pursuit::is_police_officer(s.id))
            .filter_map(|s| {
                let d = dist_xz_finite([ev.pos[0], ev.pos[2]], [s.pos[0], s.pos[2]])?;
                (d <= ev.radius).then(|| {
                    let dmg = (ev.power * (1.0 - (d / ev.radius.max(0.1)) * 0.5))
                        .round()
                        .max(1.0) as i32;
                    (s.id, s.pos, s.health.saturating_sub(dmg))
                })
            })
            .collect();
        for (pid, ppos, new_hp) in police_hits {
            if new_hp <= 0 {
                self.gameplay_tick.hostile_ai.remove_shooter(pid);
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
            } else {
                self.gameplay_tick
                    .hostile_ai
                    .update_shooter_pos(pid, ppos, new_hp);
            }
        }
        if !ev.is_fire && self.gameplay_tick.campaign_chapter.active {
            let kills = self
                .gameplay_tick
                .campaign_chapter
                .apply_explosion_damage(ev.pos, ev.radius, ev.power);
            if kills > 0 {
                self.gameplay_tick.combat.enemies_defeated = self
                    .gameplay_tick
                    .combat
                    .enemies_defeated
                    .saturating_add(kills as u32);
            }
        }
        if self.gameplay_tick.mise14_parnik.active
            && matches!(
                self.gameplay_tick.mise14_parnik.phase,
                crate::campaign_missions::ParnikPhase::FindCouncilman
                    | crate::campaign_missions::ParnikPhase::EliminateCouncilman
            )
        {
            if let Some(d) = dist_xz_finite(
                [ev.pos[0], ev.pos[2]],
                self.gameplay_tick.mise14_parnik.councilman_xz,
            ) {
                if d <= ev.radius {
                    self.gameplay_tick.mise14_parnik.phase =
                        crate::campaign_missions::ParnikPhase::EscapeToBoat;
                    self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                        [player_pos[0], player_pos[2]],
                        self.gameplay_tick.mise14_parnik.boat_xz,
                    )
                    .unwrap_or(0.0);
                    self.gameplay_tick.mise14_parnik.toast = Some((
                        "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                        3200,
                    ));
                    self.gameplay_tick.combat.enemies_defeated =
                        self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
                }
            }
        }
        self.gameplay_tick.crash_shake_ms = self.gameplay_tick.crash_shake_ms.max(280);
        self.gameplay_tick.crash_shake_intensity =
            self.gameplay_tick.crash_shake_intensity.max(0.65);
        let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
        city_tick::apply_ambient_impact(self, &mut city_state, ev.pos, ev.radius.max(2.5), 12.0);
        city_state.trigger_pedestrian_panic(ev.pos, (ev.radius * 2.5).max(35.0));
        self.gameplay_tick.city_tick = city_state;
        dist_xz_finite([player_pos[0], player_pos[2]], [ev.pos[0], ev.pos[2]])
            .is_some_and(|d| d <= 60.0)
    }

    /// Sync a hit to the standalone shooter and advance the councilman
    /// objective on a lethal hit. Gunshots have already tested cover.
    /// Punches and melee swings still need the static visibility check.
    pub(super) fn reconcile_standalone_hostile_hit(
        &mut self,
        player_pos: [f32; 3],
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<()> {
        let hit_id = out.hit_target_id?;
        if !(HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&hit_id) {
            return None;
        }
        let shooter_id = hit_id - HOSTILE_AI_TARGET_ID_BASE;
        let shooter = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .find(|s| s.id == shooter_id)
            .copied()?;

        // A firearm already tested the exact muzzle-to-torso segment.
        // Melee hits (even under 2.5 m) ALWAYS enforce static LOS to prevent wall-clip punching.
        let visible = out.shot_fired
            || self.has_static_line_of_sight(player_pos, [shooter.pos[0], shooter.pos[2]]);
        if !visible {
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == hit_id)
            {
                t.health = shooter.health;
            }
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_sub(1);
            if out.enemy_defeated {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }
            out.hit_target_id = None;
            return None;
        }

        let new_hp = self
            .gameplay_tick
            .combat_targets
            .iter()
            .find(|t| t.id == hit_id)
            .map(|t| t.health)?;

        if new_hp <= 0 {
            self.gameplay_tick.hostile_ai.remove_shooter(shooter_id);
            if shooter_id == PARNIK_GUARD_HOSTILE_ID
                && self.gameplay_tick.mise14_parnik.active
                && matches!(
                    self.gameplay_tick.mise14_parnik.phase,
                    crate::campaign_missions::ParnikPhase::FindCouncilman
                        | crate::campaign_missions::ParnikPhase::EliminateCouncilman
                )
            {
                self.gameplay_tick.mise14_parnik.phase =
                    crate::campaign_missions::ParnikPhase::EscapeToBoat;
                self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                    [player_pos[0], player_pos[2]],
                    self.gameplay_tick.mise14_parnik.boat_xz,
                )
                .unwrap_or(0.0);
                self.gameplay_tick.mise14_parnik.toast = Some((
                    "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                    3200,
                ));
            }
        } else {
            let dealt_damage = shooter.health.saturating_sub(new_hp).max(1) as f32;
            let _ = evaluate_hostile_entity_combat_state(
                HostileCombatEvalInput {
                    hostile_id: shooter_id,
                    is_police: pursuit::is_police_officer(shooter_id),
                    world_pos: shooter.pos,
                    frame_dir: [
                        player_pos[0] - shooter.pos[0],
                        0.0,
                        player_pos[2] - shooter.pos[2],
                    ],
                    player_pos,
                    health: new_hp,
                    alerted: true,
                    crouching: shooter.crouching,
                    took_damage: true,
                    damage_taken: dealt_damage,
                    weapon_item_id: crate::combat_gameplay::GAMEITEM_COLT_1911,
                    now_ms: self.gameplay_tick.elapsed_ms as u32,
                },
                &[],
            );
            self.gameplay_tick
                .hostile_ai
                .update_shooter_pos(shooter_id, shooter.pos, new_hp);
        }

        Some(())
    }

    /// Sync every target struck by `shot.pellet_target_hits` (including secondary
    /// multi-target shotgun pellet hits) back to `hostile_ai`, `campaign_chapter`,
    /// and pedestrian combat reactions without double-applying primary chapter damage.
    pub(super) fn reconcile_gunshot_pellet_targets(
        &mut self,
        player_pos: [f32; 3],
        shot: &destruction::PlayerGunshot,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) {
        let primary_chapter_idx = shot.chapter.map(|(idx, _, _)| idx);
        for &(tid, _, _) in &shot.pellet_target_hits {
            let new_hp = self
                .gameplay_tick
                .combat_targets
                .iter()
                .find(|t| t.id == tid)
                .map(|t| t.health);
            let Some(new_hp) = new_hp else {
                continue;
            };
            if (HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&tid) {
                let shooter_id = tid - HOSTILE_AI_TARGET_ID_BASE;
                let Some(shooter) = self
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .find(|s| s.id == shooter_id)
                    .copied()
                else {
                    continue;
                };
                if new_hp <= 0 {
                    self.gameplay_tick.hostile_ai.remove_shooter(shooter_id);
                    if shooter_id == PARNIK_GUARD_HOSTILE_ID
                        && self.gameplay_tick.mise14_parnik.active
                        && matches!(
                            self.gameplay_tick.mise14_parnik.phase,
                            crate::campaign_missions::ParnikPhase::FindCouncilman
                                | crate::campaign_missions::ParnikPhase::EliminateCouncilman
                        )
                    {
                        self.gameplay_tick.mise14_parnik.phase =
                            crate::campaign_missions::ParnikPhase::EscapeToBoat;
                        self.gameplay_tick.mise14_parnik.distance_to_target_m = dist_xz_finite(
                            [player_pos[0], player_pos[2]],
                            self.gameplay_tick.mise14_parnik.boat_xz,
                        )
                        .unwrap_or(0.0);
                        self.gameplay_tick.mise14_parnik.toast = Some((
                            "Radní zneškodněn! Rychle na záď k Paulieho člunu!".to_string(),
                            3200,
                        ));
                    }
                } else {
                    self.gameplay_tick.hostile_ai.update_shooter_pos(
                        shooter_id,
                        shooter.pos,
                        new_hp,
                    );
                }
            } else if (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE).contains(&tid)
                && self.gameplay_tick.campaign_chapter.active
            {
                let enemy_idx = (tid - CHAPTER_ENEMY_TARGET_ID_BASE) as usize;
                if Some(enemy_idx) == primary_chapter_idx {
                    continue;
                }
                if let Some(enemy) = self
                    .gameplay_tick
                    .campaign_chapter
                    .enemies
                    .get_mut(enemy_idx)
                {
                    if enemy.alive {
                        enemy.hp = (new_hp.max(0)) as f32;
                        if new_hp <= 0 {
                            enemy.alive = false;
                        }
                    }
                }
            } else if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE).contains(&tid)
                && out.hit_target_id != Some(tid)
            {
                let mut city_state = std::mem::take(&mut self.gameplay_tick.city_tick);
                city_tick::trigger_pedestrian_combat_reaction(
                    self,
                    &mut city_state,
                    tid - PEDESTRIAN_TARGET_ID_BASE,
                    new_hp <= 0,
                );
                self.gameplay_tick.city_tick = city_state;
            }
        }
    }

    /// Reconcile a player weapon/melee/punch hit against `campaign_chapter`
    /// enemies using static-wall line-of-sight and authentic body-part damage.
    ///
    /// Gated so a single attack cannot hit both a pedestrian / standalone hostile
    /// and a chapter enemy, and restores mirrored target health + kill credits
    /// whenever `step_combat` / `step_unarmed_punch` hit an occluded chapter enemy.
    pub(super) fn reconcile_chapter_enemy_hit(
        &mut self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        weapon_slot: usize,
        base_damage: f32,
        range: f32,
        cone_rad: f32,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<[f32; 3]> {
        let aimed_enemy = self.aimed_chapter_enemy(player_pos, aim_yaw, cone_rad, range);
        self.apply_aimed_chapter_hit(player_pos, weapon_slot, base_damage, aimed_enemy, out)
    }

    pub(super) fn aimed_chapter_enemy(
        &self,
        player_pos: [f32; 3],
        aim_yaw: f32,
        cone_rad: f32,
        range: f32,
    ) -> Option<(usize, [f32; 2], f32)> {
        self.gameplay_tick.campaign_chapter.find_aimed_enemy(
            player_pos,
            aim_yaw,
            cone_rad,
            range,
            |enemy_xz, _| {
                has_static_line_of_sight_in_collision(&self.collision, player_pos, enemy_xz)
            },
        )
    }

    /// Resolve a `CombatTarget`'s real 3D feet position `[x, y, z]`, preferring
    /// stored grounded Y coordinates in `combat_target_y`, then live `hostile_ai`
    /// shooter / pedestrian positions, then terrain raycast fallback.
    pub(in crate::mission_load_session) fn combat_target_feet_pos(
        &self,
        target: &crate::combat_gameplay::CombatTarget,
        fallback_y: f32,
    ) -> [f32; 3] {
        let [x, z] = target.pos_xz;
        let y = self
            .gameplay_tick
            .combat_target_y
            .get(&target.id)
            .copied()
            .filter(|v| v.is_finite())
            .or_else(|| {
                if (HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&target.id) {
                    let sid = target.id - HOSTILE_AI_TARGET_ID_BASE;
                    self.gameplay_tick
                        .hostile_ai
                        .shooters()
                        .iter()
                        .find(|s| s.id == sid)
                        .map(|s| s.pos[1])
                        .filter(|v| v.is_finite())
                } else if (PEDESTRIAN_TARGET_ID_BASE..CHAPTER_ENEMY_TARGET_ID_BASE)
                    .contains(&target.id)
                {
                    let fid = target.id - PEDESTRIAN_TARGET_ID_BASE;
                    self.gameplay_tick
                        .city_tick
                        .pedestrians
                        .iter()
                        .find(|p| p.frame.0 == fid)
                        .map(|p| p.pos[1])
                        .filter(|v| v.is_finite())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| self.query_ground_height([x, finite_or_zero(fallback_y), z]));
        [x, y, z]
    }

    /// Commit exact 3D multi-pellet hits resolved by `plan_player_gunshot` directly
    /// onto `combat_targets`, applying real 3D `HitZone` multipliers for precision
    /// single-projectile weapons and proportional per-pellet damage for shotguns.
    pub(super) fn apply_planned_gunshot_target_hits(
        &mut self,
        shot: &destruction::PlayerGunshot,
        active_item_id: u16,
        base_damage: f32,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) {
        if shot.pellet_target_hits.is_empty() {
            return;
        }
        let spec = crate::combat_gameplay::weapon_spec_for_item_id(active_item_id);
        let base_dmg_i32 = if base_damage.is_finite() && base_damage > 0.0 {
            base_damage.round() as i32
        } else {
            spec.damage
        };
        let total_pellets = shot.total_pellets.max(1);
        let primary_id = shot
            .target_index
            .and_then(|idx| self.gameplay_tick.combat_targets.get(idx))
            .map(|t| t.id);

        let mut hit_id: Option<u32> = None;
        let mut any_defeated = false;
        let mut primary_defeated = false;

        for &(tid, pellets_hit, zone) in &shot.pellet_target_hits {
            let Some(target) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == tid && t.health > 0)
            else {
                continue;
            };
            let is_chapter = (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                .contains(&tid)
                && self.gameplay_tick.campaign_chapter.active;
            let dmg = if total_pellets > 1 {
                crate::combat_gameplay::pellet_damage_share(
                    base_dmg_i32,
                    pellets_hit,
                    total_pellets,
                )
            } else if is_chapter {
                // `apply_aimed_chapter_hit` applies authentic scaled damage & syncs lockstep HP.
                (base_dmg_i32 as f32 * zone.damage_multiplier()).round() as i32
            } else {
                (base_dmg_i32 as f32 * zone.damage_multiplier()).round() as i32
            };
            target.health = target.health.saturating_sub(dmg.max(1)).max(0);
            if hit_id.is_none() || Some(tid) == primary_id {
                hit_id = Some(tid);
            }
            if target.health == 0 {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_add(1);
                any_defeated = true;
                if Some(tid) == primary_id || primary_id.is_none() {
                    primary_defeated = true;
                }
            }
        }

        if let Some(tid) = hit_id {
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_add(1);
            out.hit_target_id = Some(tid);
            if primary_defeated || any_defeated {
                out.enemy_defeated = true;
                self.gameplay_tick
                    .combat
                    .set_toast("NEPŘÍTEL ZNEŠKODNĚN", 2000);
            } else {
                self.gameplay_tick.combat.set_toast("ZÁSAH!", 1200);
            }
        }
    }

    pub(super) fn apply_aimed_chapter_hit(
        &mut self,
        player_pos: [f32; 3],
        weapon_slot: usize,
        base_damage: f32,
        aimed_enemy: Option<(usize, [f32; 2], f32)>,
        out: &mut crate::combat_gameplay::CombatTickOutput,
    ) -> Option<[f32; 3]> {
        if !self.gameplay_tick.campaign_chapter.active {
            return None;
        }
        let step_hit_chapter_idx = out.hit_target_id.and_then(|id| {
            (CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE)
                .contains(&id)
                .then(|| (id - CHAPTER_ENEMY_TARGET_ID_BASE) as usize)
        });
        // Gate chapter damage so a single shot/punch cannot hit both a
        // pedestrian / standalone hostile AND a campaign chapter enemy.
        if out.hit_target_id.is_some() && step_hit_chapter_idx.is_none() {
            return None;
        }

        if let Some((enemy_idx, enemy_xz, hit_dist)) = aimed_enemy {
            // If `step_combat` / `step_unarmed_punch` hit a different (e.g. occluded)
            // chapter enemy `prev_idx`, restore its mirrored target health and undo
            // any kill credit attributed to `prev_idx`.
            if let Some(prev_idx) = step_hit_chapter_idx {
                if prev_idx != enemy_idx {
                    let prev_target_id = CHAPTER_ENEMY_TARGET_ID_BASE + prev_idx as u32;
                    let orig_hp = self
                        .gameplay_tick
                        .campaign_chapter
                        .enemies_slice()
                        .get(prev_idx)
                        .map_or(0, |e| {
                            if e.alive {
                                e.hp.ceil().max(1.0) as i32
                            } else {
                                0
                            }
                        });
                    if let Some(t) = self
                        .gameplay_tick
                        .combat_targets
                        .iter_mut()
                        .find(|t| t.id == prev_target_id)
                    {
                        t.health = orig_hp;
                    }
                    if out.enemy_defeated {
                        self.gameplay_tick.combat.enemies_defeated =
                            self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                        out.enemy_defeated = false;
                    }
                }
            }

            let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + enemy_idx as u32;
            let gy = self
                .gameplay_tick
                .combat_target_y
                .get(&target_id)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or_else(|| {
                    self.query_ground_height([enemy_xz[0], player_pos[1], enemy_xz[1]])
                });
            // Derive hit body part from the actual 3D ray-vs-cylinder intersection height
            // (`last_shot_hit_zone`), falling back to 3D ray elevation for non-gunshot calls.
            let hit_part = if let Some(zone) = self.gameplay_tick.last_shot_hit_zone.take() {
                zone.to_body_part()
            } else {
                let aim_eye_y = 1.35
                    + if self.gameplay_tick.crouching {
                        CROUCH_CAMERA_Y_OFFSET_M
                    } else {
                        0.0
                    };
                let aim_pitch = finite_or_zero(self.gameplay_tick.camera_pitch)
                    .clamp(CAMERA_PITCH_MIN, CAMERA_PITCH_MAX);
                let dir = crate::combat_gameplay::cam_dir_from_yaw_pitch(0.0, aim_pitch);
                let horiz = dir[2].abs().max(1e-4);
                let ray_y = player_pos[1] + aim_eye_y + dir[1] * (hit_dist / horiz);
                crate::combat_gameplay::classify_hit_zone_3d(
                    ray_y,
                    gy,
                    crate::combat_gameplay::DEFAULT_TARGET_HEIGHT_M,
                )
                .map_or(crate::combat_gameplay::HitBodyPart::Body, |z| {
                    z.to_body_part()
                })
            };
            let active_item_id = self.gameplay_tick.weapons.active_item_id();
            let (authentic_dmg, _knockdown) =
                if crate::combat_gameplay::weapon_spec_for_item_id(active_item_id).slot_index
                    == weapon_slot
                {
                    crate::combat_gameplay::compute_authentic_shot_damage_for_item(
                        active_item_id,
                        base_damage,
                        hit_part,
                        hit_dist,
                    )
                } else {
                    crate::combat_gameplay::compute_authentic_shot_damage(
                        weapon_slot,
                        base_damage,
                        hit_part,
                        hit_dist,
                    )
                };
            let kills = self
                .gameplay_tick
                .campaign_chapter
                .apply_player_attack_to_enemy(enemy_idx, player_pos, authentic_dmg);

            // Keep the mirrored CombatTarget health in lockstep.
            let remaining_hp = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .get(enemy_idx)
                .map_or(0, |e| {
                    if e.alive {
                        e.hp.ceil().max(1.0) as i32
                    } else {
                        0
                    }
                });
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == target_id)
            {
                t.health = remaining_hp;
            }

            if out.hit_target_id.is_none() {
                self.gameplay_tick.combat.hits_landed =
                    self.gameplay_tick.combat.hits_landed.saturating_add(1);
            }
            out.hit_target_id = Some(target_id);
            self.gameplay_tick.crosshair_hit_flash_ms = 220;

            let step_already_killed_same =
                step_hit_chapter_idx == Some(enemy_idx) && out.enemy_defeated;
            if kills > 0 {
                if !step_already_killed_same {
                    self.gameplay_tick.combat.enemies_defeated = self
                        .gameplay_tick
                        .combat
                        .enemies_defeated
                        .saturating_add(kills as u32);
                }
                out.enemy_defeated = true;
            } else if step_already_killed_same {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }

            Some([
                flush_pc24(enemy_xz[0]),
                flush_pc24(gy + 1.25),
                flush_pc24(enemy_xz[1]),
            ])
        } else if let Some(idx) = step_hit_chapter_idx {
            // `step_combat` / `step_unarmed_punch` hit a chapter enemy that was occluded
            // by a static wall: revert it.
            let target_id = CHAPTER_ENEMY_TARGET_ID_BASE + idx as u32;
            let orig_hp = self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .get(idx)
                .map_or(0, |e| {
                    if e.alive {
                        e.hp.ceil().max(1.0) as i32
                    } else {
                        0
                    }
                });
            if let Some(t) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == target_id)
            {
                t.health = orig_hp;
            }
            self.gameplay_tick.combat.hits_landed =
                self.gameplay_tick.combat.hits_landed.saturating_sub(1);
            if out.enemy_defeated {
                self.gameplay_tick.combat.enemies_defeated =
                    self.gameplay_tick.combat.enemies_defeated.saturating_sub(1);
                out.enemy_defeated = false;
            }
            out.hit_target_id = None;
            None
        } else {
            None
        }
    }

    // A direct pedestrian hit must not refresh unrelated campaign or AI health.
    pub(in crate::mission_load_session) fn sync_pedestrian_combat_target(
        &mut self,
        index: usize,
    ) -> Option<&mut crate::combat_gameplay::CombatTarget> {
        let ped = self.gameplay_tick.city_tick.pedestrians.get(index)?;
        let pos_xz = [ped.pos[0], ped.pos[2]];
        let ped_y = ped.pos[1];
        if !pos_xz[0].is_finite() || !pos_xz[1].is_finite() {
            return None;
        }
        let id = PEDESTRIAN_TARGET_ID_BASE.saturating_add(ped.frame.0);
        if ped_y.is_finite() {
            self.gameplay_tick.combat_target_y.insert(id, ped_y);
        }
        let targets = &mut self.gameplay_tick.combat_targets;
        if let Some(slot) = targets.iter().position(|t| t.id == id) {
            targets[slot].pos_xz = pos_xz;
            return Some(&mut targets[slot]);
        }
        targets.push(crate::combat_gameplay::CombatTarget {
            id,
            pos_xz,
            radius_m: if self.traffic_generator.tick().all_visible() {
                PEDESTRIAN_TARGET_RADIUS_M
            } else {
                0.0
            },
            health: 100,
        });
        targets.last_mut()
    }

    /// Synchronize `combat_targets` with active city pedestrians, alive
    /// `campaign_chapter` and `hostile_ai` enemies while
    /// preserving per-target remaining `health` by `id`.
    pub(super) fn sync_combat_targets(&mut self) {
        for index in 0..self.gameplay_tick.city_tick.pedestrians.len() {
            let _ = self.sync_pedestrian_combat_target(index);
        }

        // Sync alive `campaign_chapter` enemies (`100..200`).
        let mut alive_chapter_ids: Vec<u32> = Vec::new();
        if self.gameplay_tick.campaign_chapter.active {
            for (idx, enemy) in self
                .gameplay_tick
                .campaign_chapter
                .enemies_slice()
                .iter()
                .enumerate()
            {
                if !enemy.alive || !enemy.pos_xz[0].is_finite() || !enemy.pos_xz[1].is_finite() {
                    continue;
                }
                let id = CHAPTER_ENEMY_TARGET_ID_BASE.saturating_add(idx as u32);
                let hp = enemy.hp.ceil().max(1.0) as i32;
                alive_chapter_ids.push(id);
                if let Some(shooter) = self
                    .gameplay_tick
                    .hostile_ai
                    .shooters()
                    .iter()
                    .find(|s| s.id == (idx + 1) as u32)
                {
                    if shooter.pos[1].is_finite() {
                        self.gameplay_tick
                            .combat_target_y
                            .insert(id, shooter.pos[1]);
                    }
                }
                if let Some(existing) = self
                    .gameplay_tick
                    .combat_targets
                    .iter_mut()
                    .find(|t| t.id == id)
                {
                    existing.pos_xz = enemy.pos_xz;
                    existing.health = hp;
                } else {
                    self.gameplay_tick
                        .combat_targets
                        .push(crate::combat_gameplay::CombatTarget {
                            id,
                            pos_xz: enemy.pos_xz,
                            radius_m: 1.0,
                            health: hp,
                        });
                }
            }
        }
        self.gameplay_tick.combat_targets.retain(|t| {
            !(CHAPTER_ENEMY_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_BASE).contains(&t.id)
                || alive_chapter_ids.contains(&t.id)
        });

        // Sync alive standalone `hostile_ai` shooters (`200..1000`) not mirrored by `campaign_chapter`.
        let chapter_count = if self.gameplay_tick.campaign_chapter.active {
            self.gameplay_tick.campaign_chapter.enemy_count as u32
        } else {
            0
        };
        let mut alive_hostile_ids: Vec<u32> = Vec::new();
        for shooter in self.gameplay_tick.hostile_ai.shooters() {
            if shooter.health <= 0
                || !shooter.pos[0].is_finite()
                || !shooter.pos[2].is_finite()
                || (chapter_count > 0 && shooter.id >= 1 && shooter.id <= chapter_count)
            {
                continue;
            }
            let id = HOSTILE_AI_TARGET_ID_BASE.saturating_add(shooter.id);
            if id >= HOSTILE_AI_TARGET_ID_END {
                continue;
            }
            let pos_xz = [shooter.pos[0], shooter.pos[2]];
            alive_hostile_ids.push(id);
            if shooter.pos[1].is_finite() {
                self.gameplay_tick
                    .combat_target_y
                    .insert(id, shooter.pos[1]);
            }
            if let Some(existing) = self
                .gameplay_tick
                .combat_targets
                .iter_mut()
                .find(|t| t.id == id)
            {
                existing.pos_xz = pos_xz;
                existing.health = shooter.health;
            } else {
                self.gameplay_tick
                    .combat_targets
                    .push(crate::combat_gameplay::CombatTarget {
                        id,
                        pos_xz,
                        radius_m: 1.0,
                        health: shooter.health,
                    });
            }
        }
        self.gameplay_tick.combat_targets.retain(|t| {
            !(HOSTILE_AI_TARGET_ID_BASE..HOSTILE_AI_TARGET_ID_END).contains(&t.id)
                || alive_hostile_ids.contains(&t.id)
        });
    }

    pub(super) fn spawn_dropped_weapon(
        &mut self,
        primary_sector: Option<FrameKey>,
        pos: [f32; 3],
        weapon_slot: usize,
        weapon_item_id: Option<u16>,
        ammo: u16,
    ) {
        // Enforce fixed cap (16) by cleanly releasing the oldest pickup first.
        while self.gameplay_tick.dropped_weapons.len() >= MAX_DROPPED_WEAPONS {
            let oldest = self.gameplay_tick.dropped_weapons.remove(0);
            if let Some(wf) = oldest.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let _ = self.arena.link_frame(wf, None, 0);
                    if self
                        .arena
                        .state(wf)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(ModelKey(wf));
                    }
                    let _ = self.arena.release(wf);
                }
            }
        }

        if !self.gameplay_tick.weapon_visual.items_loaded {
            self.gameplay_tick.weapon_visual.items_loaded = true;
            if let Ok(Some(bytes)) = self.installation.read_optional("tables/predmety.def") {
                self.gameplay_tick.weapon_visual.items = weapon_models::parse_predmety_def(&bytes);
            }
        }

        let ground_y = self.query_ground_height(pos);
        let drop_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];

        let candidates = weapon_models::resolve_weapon_model_candidates(
            &self.gameplay_tick.weapon_visual.items,
            weapon_slot,
        );
        let mut model_frame: Option<FrameKey> = None;
        for candidate in &candidates {
            if self
                .installation
                .read_optional(candidate)
                .ok()
                .flatten()
                .is_none()
            {
                continue;
            }
            let Ok(model) = self.arena.create_model() else {
                break;
            };
            let input_name = weapon_open_input_name(candidate);
            match self
                .arena
                .open_original_static_model(model, &self.installation, &input_name)
            {
                Ok(_content) => {
                    let root = model.root();
                    // NEVER call `scene_add_frame` — linking to `primary_sector` keeps refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(
                        root,
                        [drop_pos[0], flush_pc24(drop_pos[1] + 0.18), drop_pos[2]],
                    );
                    let _ = self.arena.set_frame_direction(root, [0.0, 0.0, 1.0], 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    model_frame = Some(root);
                    break;
                }
                Err(mut failure) => {
                    let _ = self
                        .arena
                        .transfer_shared_model_content(&mut failure.partial);
                    let _ = self.arena.close(model);
                    let _ = self.arena.release(model.root());
                }
            }
        }

        self.gameplay_tick
            .dropped_weapons
            .push(DroppedWeaponPickup {
                pos: drop_pos,
                weapon_slot,
                weapon_item_id,
                ammo,
                model_frame,
                phase: 0.0,
            });
    }

    pub(super) fn collect_dropped_weapon_at_index(&mut self, idx: usize) {
        if idx >= self.gameplay_tick.dropped_weapons.len() {
            return;
        }
        let pickup = self.gameplay_tick.dropped_weapons.remove(idx);
        if let Some(wf) = pickup.model_frame {
            if self.arena.frame(wf).is_ok() {
                let _ = self.arena.link_frame(wf, None, 0);
                if self
                    .arena
                    .state(wf)
                    .is_ok_and(|st| st.kind == FrameKind::Model)
                {
                    let _ = self.arena.close(ModelKey(wf));
                }
                let _ = self.arena.release(wf);
            }
        }
        if let Some(item_id) = pickup.weapon_item_id {
            self.gameplay_tick.weapons.unlocked_weapons_mask |=
                crate::combat_gameplay::weapon_unlock_bit(item_id);
        }
        let slot_idx = pickup
            .weapon_slot
            .min(self.gameplay_tick.weapons.slots.len() - 1);
        let slot = &mut self.gameplay_tick.weapons.slots[slot_idx];
        let label = pickup
            .weapon_item_id
            .and_then(crate::combat_gameplay::mafia_weapon_spec)
            .map_or(slot.label, |spec| spec.hud_label);
        if slot.is_throwable {
            slot.loaded = slot.loaded.saturating_add(pickup.ammo);
        } else if !crate::combat_gameplay::is_melee_slot(slot_idx) {
            slot.reserve = slot.reserve.saturating_add(pickup.ammo);
        }
        self.gameplay_tick
            .combat
            .set_toast(format!("SEBRÁNA ZBRAŇ: {label} (+{})", pickup.ammo), 2000);
    }

    pub(super) fn find_nearest_dropped_weapon(
        &self,
        player_pos: [f32; 3],
        max_dist_m: f32,
    ) -> Option<usize> {
        // Host drops carry a shortcut and an amount, not an inventory item.
        // Keep them in the world when only real player items can be collected.
        if !self.uses_host_weapons() {
            return None;
        }
        let mut best: Option<(usize, f32)> = None;
        for (idx, pickup) in self.gameplay_tick.dropped_weapons.iter().enumerate() {
            if let Some(d) = dist_xz_finite(
                [player_pos[0], player_pos[2]],
                [pickup.pos[0], pickup.pos[2]],
            ) {
                if d <= max_dist_m && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((idx, d));
                }
            }
        }
        best.map(|(idx, _)| idx)
    }

    pub(super) fn collect_nearest_dropped_weapon(
        &mut self,
        player_pos: [f32; 3],
        max_dist_m: f32,
    ) -> bool {
        if let Some(idx) = self.find_nearest_dropped_weapon(player_pos, max_dist_m) {
            self.collect_dropped_weapon_at_index(idx);
            true
        } else {
            false
        }
    }

    pub(super) fn tick_dropped_weapons(&mut self, player_pos: [f32; 3], dt_sec: f32) {
        let on_foot = self.gameplay_tick.in_car.is_none()
            && self.gameplay_tick.in_tram.is_none()
            && self.uses_host_weapons();
        let mut auto_collect_idx: Option<usize> = None;

        for (idx, pickup) in self.gameplay_tick.dropped_weapons.iter_mut().enumerate() {
            pickup.phase = wrap_angle(pickup.phase + dt_sec * 1.8);
            if let Some(wf) = pickup.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let bob_y = flush_pc24(pickup.pos[1] + 0.18 + 0.05 * pickup.phase.sin());
                    let _ = self
                        .arena
                        .set_frame_position(wf, [pickup.pos[0], bob_y, pickup.pos[2]]);
                    let _ =
                        self.arena
                            .set_frame_direction(wf, direction_from_yaw(pickup.phase), 0.0);
                    let _ = self.arena.update_frame(wf);
                }
            }
            if on_foot && auto_collect_idx.is_none() {
                if let Some(d) = dist_xz_finite(
                    [player_pos[0], player_pos[2]],
                    [pickup.pos[0], pickup.pos[2]],
                ) {
                    if d <= DROPPED_WEAPON_AUTO_PICKUP_DIST_M {
                        auto_collect_idx = Some(idx);
                    }
                }
            }
        }

        if let Some(idx) = auto_collect_idx {
            self.collect_dropped_weapon_at_index(idx);
        }
    }

    pub(super) fn release_dropped_weapons(&mut self) {
        for pickup in self.gameplay_tick.dropped_weapons.drain(..) {
            if let Some(wf) = pickup.model_frame {
                if self.arena.frame(wf).is_ok() {
                    let _ = self.arena.link_frame(wf, None, 0);
                    if self
                        .arena
                        .state(wf)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(ModelKey(wf));
                    }
                    let _ = self.arena.release(wf);
                }
            }
        }
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn claim_scene_hostile_actor(
        &mut self,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        primary_sector: Option<FrameKey>,
    ) -> Option<(ActorReferenceId, SavedFrameState, ([f32; 3], [f32; 3]))> {
        let mut best: Option<(u8, ActorReferenceId, FrameKey)> = None;

        if let Some(loader) = self.loader.as_ref() {
            let world = &loader.content.actors.world;
            for source in [
                ActorSource::Primary,
                ActorSource::Static,
                ActorSource::Active,
            ] {
                for slot in world.source(source) {
                    let Some(actor) = *slot else {
                        continue;
                    };
                    if player_actor == Some(actor) {
                        continue;
                    }
                    let Ok(st) = world.state(actor) else {
                        continue;
                    };
                    if !matches!(st.vtable, ActorVtable::Human | ActorVtable::Entity)
                        || st.actor_type() == ACTOR_PLAYER
                        || st.get_dead()
                        || self.reserved_for_mission_actor(actor)
                    {
                        continue;
                    }
                    let Some(frame) = self.resolve_live_actor_frame(actor) else {
                        continue;
                    };
                    if player_frame == Some(frame)
                        || self
                            .gameplay_tick
                            .city_tick
                            .pedestrians
                            .iter()
                            .any(|p| p.frame == frame)
                        || self
                            .gameplay_tick
                            .city_tick
                            .mission_humans
                            .iter()
                            .any(|h| h.frame == frame && h.is_player)
                        || self
                            .gameplay_tick
                            .hostile_visuals
                            .iter()
                            .any(|h| h.frame == frame)
                    {
                        continue;
                    }
                    let is_model = self
                        .arena
                        .state(frame)
                        .is_ok_and(|s| s.kind == FrameKind::Model)
                        && self.arena.model(ModelKey(frame)).is_ok();
                    let name = actor_frame_name(&self.arena, frame);
                    let keyword_match = HOSTILE_ACTOR_NAME_KEYWORDS
                        .iter()
                        .any(|kw| bytes_contain_ascii_ci(name, kw));
                    let prio: u8 = match (keyword_match, is_model) {
                        (true, true) => 0,
                        (false, true) => 1,
                        (true, false) => 2,
                        (false, false) => 3,
                    };
                    if best.is_none_or(|(bp, ..)| prio < bp) {
                        best = Some((prio, actor, frame));
                        if prio == 0 {
                            break;
                        }
                    }
                }
            }
        }

        let (_, actor, frame) = best?;
        let orig_on = u32::from(self.arena.graph.frame_is_on(frame).unwrap_or(false));
        let orig_parent = self.arena.links(frame).ok().and_then(|l| l.parent);
        let orig_pos = self
            .arena
            .graph
            .frame_local_position(frame)
            .ok()
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .map(flush_vec3)
            .unwrap_or([0.0, 0.0, 0.0]);
        let orig_dir = self
            .arena
            .frame_world_direction(frame)
            .map(sanitize_direction)
            .unwrap_or([0.0, 0.0, 1.0]);

        if orig_parent.is_none() {
            if let Some(primary) = primary_sector {
                let _ = self.arena.link_frame(frame, Some(primary), 0);
            }
        }
        let _ = self.arena.set_frame_on(frame, 1);

        Some((
            actor,
            SavedFrameState {
                frame,
                orig_on,
                orig_parent,
            },
            (orig_pos, orig_dir),
        ))
    }

    pub(super) fn spawn_owned_hostile_model(
        &mut self,
        hostile_id: u32,
        primary_sector: Option<FrameKey>,
        pos: [f32; 3],
    ) -> Option<ModelKey> {
        let candidates = if pursuit::is_police_officer(hostile_id) {
            POLICE_HOSTILE_MODEL_CANDIDATES
        } else {
            HOSTILE_MODEL_CANDIDATES
        };
        for &candidate in candidates {
            if self
                .installation
                .read_optional(candidate)
                .ok()
                .flatten()
                .is_none()
            {
                continue;
            }
            let Ok(model) = self.arena.create_model() else {
                break;
            };
            let input_name = weapon_open_input_name(candidate);
            match self
                .arena
                .open_original_static_model(model, &self.installation, &input_name)
            {
                Ok(_content) => {
                    let root = model.root();
                    // NEVER call `scene_add_frame` — linking to `primary_sector` keeps refcount = 1.
                    let _ = self.arena.link_frame(root, primary_sector, 0);
                    let _ = self.arena.set_frame_position(root, pos);
                    let _ = self.arena.set_frame_direction(root, [0.0, 0.0, 1.0], 0.0);
                    let _ = self.arena.set_frame_on(root, 1);
                    let _ = self.arena.update_frame(root);
                    return Some(model);
                }
                Err(mut failure) => {
                    let _ = self
                        .arena
                        .transfer_shared_model_content(&mut failure.partial);
                    let _ = self.arena.close(model);
                    let _ = self.arena.release(model.root());
                }
            }
        }
        None
    }

    pub(super) fn apply_hostile_blended_animation(
        &mut self,
        binding_idx: usize,
        key: HumanAnimKey,
        dt_ms: u32,
        instant: bool,
    ) -> Result<(), String> {
        let Some((actor, frame)) = self
            .gameplay_tick
            .hostile_visuals
            .get(binding_idx)
            .map(|b| (b.actor, b.frame))
        else {
            return Ok(());
        };
        if self.script_controls_animation(frame)
            || self
                .gameplay_tick
                .cutscene_host
                .advances_model_clock(&self.arena, frame)
        {
            self.gameplay_tick.hostile_visuals[binding_idx].blender = HumanAnimBlender::new();
            return Ok(());
        }
        if !self
            .arena
            .state(frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            return Ok(());
        }
        let model = ModelKey(frame);
        let Ok(model_frames) = self.arena.model(model).map(|m| m.frames.clone()) else {
            return Ok(());
        };
        let death_override = if key.loco == HumanLocomotionKind::Death {
            self.gameplay_tick
                .hostile_visuals
                .get(binding_idx)
                .and_then(|b| b.death_anim_code)
                .and_then(|code| self.resolve_player_anim_code(code))
        } else {
            None
        };
        let Some((key, set_key)) = death_override
            .map(|set| (key, set))
            .or_else(|| {
                self.gameplay_human_clip(actor, frame, key)
                    .ok()
                    .flatten()
                    .map(|set| (key, set))
            })
            .or_else(|| {
                self.running_human_clip(
                    model,
                    &self.gameplay_tick.hostile_visuals[binding_idx].blender,
                )
            })
        else {
            return Ok(());
        };

        for child in model_frames {
            if let Ok(state) = self.arena.state(child) {
                let bits = state.flags & UNOWNED_ANIM_CALLBACK_FLAGS;
                if bits != 0
                    && !self
                        .gameplay_tick
                        .saved_hostile_callback_flags
                        .iter()
                        .any(|&(f, _)| f == child)
                    && self.arena.graph.change_flags(child, bits, 0).is_ok()
                {
                    self.gameplay_tick
                        .saved_hostile_callback_flags
                        .push((child, bits));
                }
            }
        }

        let Some(binding) = self.gameplay_tick.hostile_visuals.get_mut(binding_idx) else {
            return Ok(());
        };
        let trans_cmd = binding.blender.request_transition(key, set_key, instant);
        if let Some(stop_slot) = trans_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        if let Some((slot, set, weight, op)) = trans_cmd.bind_slot {
            let _ = self
                .arena
                .set_model_animation_set_host(model, Some(set), slot, weight, op);
        }

        let adv_cmd = binding.blender.advance_blend(dt_ms);
        if let Some(stop_slot) = adv_cmd.stop_inactive_slot {
            let _ = self.arena.stop_original_model_animation(model, stop_slot);
            let _ = self
                .arena
                .set_model_animation_set_host(model, None, stop_slot, 0.0, 0);
        }
        for (slot, weight) in adv_cmd.set_blends {
            if binding.blender.slot_sets[slot as usize].is_some() {
                let _ = self
                    .arena
                    .set_original_model_animation_blend(model, slot, weight);
            }
        }

        let _ = self
            .arena
            .tick_blended_model_animation(model, dt_ms.max(1) as i32);
        Ok(())
    }

    pub(super) fn sync_and_tick_hostile_visuals(
        &mut self,
        primary_sector: Option<FrameKey>,
        player_actor: Option<ActorReferenceId>,
        player_frame: Option<FrameKey>,
        player_pos: [f32; 3],
        dt_ms: u32,
    ) -> Result<(), String> {
        #[derive(Clone, Copy)]
        struct HostileSyncSnapshot {
            id: u32,
            pos: [f32; 3],
            health: i32,
            alerted: bool,
            shots_fired: u32,
            crouching: bool,
            weapon_damage: u8,
            max_mag_ammo: u8,
        }

        // Snapshot current hostile combatants so we can bind/update without borrow conflicts.
        let shooters: Vec<HostileSyncSnapshot> = self
            .gameplay_tick
            .hostile_ai
            .shooters()
            .iter()
            .filter(|c| c.health > 0)
            .map(|c| HostileSyncSnapshot {
                id: c.id,
                pos: c.pos,
                health: c.health,
                alerted: c.alerted,
                shots_fired: c.shots_fired,
                crouching: c.crouching,
                weapon_damage: c.weapon_damage,
                max_mag_ammo: c.max_mag_ammo,
            })
            .collect();

        // Lazily bind any newly registered hostile combatant (capped at MAX_HOSTILE_SHOOTERS = 16).
        for &HostileSyncSnapshot {
            id,
            pos,
            health,
            shots_fired,
            crouching,
            weapon_damage,
            max_mag_ammo,
            ..
        } in &shooters
        {
            if self
                .gameplay_tick
                .hostile_visuals
                .iter()
                .any(|b| b.hostile_id == id)
            {
                continue;
            }
            if self.gameplay_tick.hostile_visuals.len() >= MAX_HOSTILE_SHOOTERS {
                break;
            }
            let ground_y = self.query_ground_height(pos);
            let world_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];

            let is_police_officer = pursuit::is_police_officer(id);
            if let Some((actor, saved_frame, saved_orig_pos_dir)) = (!is_police_officer)
                .then(|| self.claim_scene_hostile_actor(player_actor, player_frame, primary_sector))
                .flatten()
            {
                let weapon_item_id = self.resolve_hostile_equipped_weapon_id(
                    id,
                    Some(actor),
                    weapon_damage,
                    max_mag_ammo,
                );
                let frame = saved_frame.frame;
                let local_pos = self.world_pos_to_frame_local(frame, world_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                let _ = self.arena.update_frame(frame);
                self.gameplay_tick
                    .hostile_visuals
                    .push(HostileVisualBinding {
                        hostile_id: id,
                        actor: Some(actor),
                        frame,
                        owned_model: None,
                        blender: HumanAnimBlender::new(),
                        saved_frame: Some(saved_frame),
                        saved_orig_pos_dir: Some(saved_orig_pos_dir),
                        hit_anim_ms: 0,
                        fire_anim_ms: 0,
                        defeated: false,
                        last_health: health,
                        last_shots_fired: shots_fired,
                        last_pos: world_pos,
                        weapon_drop_spawned: false,
                        weapon_item_id: Some(weapon_item_id),
                        death_anim_code: None,
                        last_hit_zone: crate::combat_gameplay::HitZone::Body,
                        last_hit_from_front: true,
                        last_crouching: crouching,
                    });
            } else if let Some(model) =
                self.spawn_owned_hostile_model(id, primary_sector, world_pos)
            {
                let weapon_item_id =
                    self.resolve_hostile_equipped_weapon_id(id, None, weapon_damage, max_mag_ammo);
                self.gameplay_tick
                    .hostile_visuals
                    .push(HostileVisualBinding {
                        hostile_id: id,
                        actor: None,
                        frame: model.root(),
                        owned_model: Some(model),
                        blender: HumanAnimBlender::new(),
                        saved_frame: None,
                        saved_orig_pos_dir: None,
                        hit_anim_ms: 0,
                        fire_anim_ms: 0,
                        defeated: false,
                        last_health: health,
                        last_shots_fired: shots_fired,
                        last_pos: world_pos,
                        weapon_drop_spawned: false,
                        weapon_item_id: Some(weapon_item_id),
                        death_anim_code: None,
                        last_hit_zone: crate::combat_gameplay::HitZone::Body,
                        last_hit_from_front: true,
                        last_crouching: crouching,
                    });
            }
        }

        // Sync transforms, combat reaction timers, dropped weapon spawns, and 2-channel animations.
        let mut drops_to_spawn: Vec<([f32; 3], usize, Option<u16>, u16)> = Vec::new();
        let last_shot_zone = self
            .gameplay_tick
            .last_shot_hit_zone
            .unwrap_or(crate::combat_gameplay::HitZone::Body);
        let binding_len = self.gameplay_tick.hostile_visuals.len();
        for idx in 0..binding_len {
            let (hostile_id, frame, was_defeated) = {
                let b = &self.gameplay_tick.hostile_visuals[idx];
                (b.hostile_id, b.frame, b.defeated)
            };
            if self.arena.frame(frame).is_err() {
                continue;
            }
            let frame_dir = self
                .arena
                .frame_world_direction(frame)
                .unwrap_or([0.0, 0.0, 1.0]);

            if let Some(&HostileSyncSnapshot {
                pos,
                health,
                alerted,
                shots_fired,
                crouching,
                ..
            }) = shooters.iter().find(|s| s.id == hostile_id)
            {
                let ground_y = self.query_ground_height(pos);
                let world_pos = [flush_pc24(pos[0]), ground_y, flush_pc24(pos[2])];
                let (prev_health, weapon_item_id) = {
                    let b = &self.gameplay_tick.hostile_visuals[idx];
                    (
                        b.last_health,
                        b.weapon_item_id
                            .unwrap_or(crate::combat_gameplay::GAMEITEM_COLT_1911),
                    )
                };
                let siblings: Vec<(u32, [f32; 3])> = shooters
                    .iter()
                    .filter(|s| s.id != hostile_id)
                    .take(ai_entity_core::VISLOG_ENTRIES)
                    .map(|s| (s.id, s.pos))
                    .collect();
                let took_damage = health < prev_health;
                let damage_taken = prev_health.saturating_sub(health).max(0) as f32;
                let combat_eval = evaluate_hostile_entity_combat_state(
                    HostileCombatEvalInput {
                        hostile_id,
                        is_police: pursuit::is_police_officer(hostile_id),
                        world_pos,
                        frame_dir,
                        player_pos,
                        health,
                        alerted,
                        crouching,
                        took_damage,
                        damage_taken,
                        weapon_item_id,
                        now_ms: self.gameplay_tick.elapsed_ms as u32,
                    },
                    &siblings,
                );
                let hit_from_front = combat_eval.facing_player_dot >= 0.0;
                let posture_crouching = combat_eval.posture_crouching;
                let in_combat_state = matches!(
                    combat_eval.ai_state,
                    ai_entity_core::ENTITY_STATE_FIGHT | ai_entity_core::ENTITY_STATE_POLICE
                ) && combat_eval.fight_target.is_some();
                let can_fire_anim = combat_eval.can_safe_shoot
                    && !combat_eval.friendly_in_fire_line
                    && combat_eval.weapon_armed
                    && combat_eval.weapon_best_range > 0.0;
                let (anim_key, instant, run_direction) = {
                    let b = &mut self.gameplay_tick.hostile_visuals[idx];
                    if was_defeated {
                        b.weapon_drop_spawned = false;
                        b.death_anim_code = None;
                        b.last_shots_fired = shots_fired;
                        b.last_health = health;
                        b.hit_anim_ms = 0;
                        b.fire_anim_ms = 0;
                    }
                    b.defeated = false;
                    b.last_crouching = posture_crouching;
                    b.hit_anim_ms = b.hit_anim_ms.saturating_sub(dt_ms);
                    b.fire_anim_ms = b.fire_anim_ms.saturating_sub(dt_ms);
                    if shots_fired > b.last_shots_fired {
                        b.fire_anim_ms = HOSTILE_FIRE_ANIM_DURATION_MS;
                        b.last_shots_fired = shots_fired;
                    } else if shots_fired < b.last_shots_fired {
                        b.last_shots_fired = shots_fired;
                    }
                    if took_damage {
                        b.hit_anim_ms = HOSTILE_HIT_ANIM_DURATION_MS;
                        b.last_hit_zone = last_shot_zone;
                        b.last_hit_from_front = hit_from_front;
                    }
                    b.last_health = health;
                    let motion = [
                        world_pos[0] - b.last_pos[0],
                        0.0,
                        world_pos[2] - b.last_pos[2],
                    ];
                    let run_direction = (pursuit::is_patrol_officer(hostile_id)
                        && motion[0].hypot(motion[2]) > 0.001
                        && b.fire_anim_ms == 0)
                        .then_some(motion);
                    b.last_pos = world_pos;

                    let key = if b.hit_anim_ms > 0 {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::HitReaction,
                            posture_crouching,
                        )
                    } else if b.fire_anim_ms > 0 && can_fire_anim {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::Firing,
                            posture_crouching,
                        )
                    } else if run_direction.is_some() {
                        HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Run)
                    } else if pursuit::is_patrol_officer(hostile_id) && !alerted {
                        HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Idle)
                    } else if alerted || in_combat_state {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::AlertAim,
                            posture_crouching,
                        )
                    } else {
                        HumanAnimKey::new_crouched(
                            HumanWeaponStance::Pistol,
                            HumanLocomotionKind::Idle,
                            posture_crouching,
                        )
                    };
                    (key, was_defeated, run_direction)
                };

                if was_defeated {
                    let _ = self.arena.set_frame_on(frame, 1);
                }
                let local_pos = self.world_pos_to_frame_local(frame, world_pos);
                let _ = self.arena.set_frame_position(frame, local_pos);
                if alerted || pursuit::is_patrol_officer(hostile_id) {
                    let dir = sanitize_direction(run_direction.unwrap_or([
                        player_pos[0] - world_pos[0],
                        0.0,
                        player_pos[2] - world_pos[2],
                    ]));
                    let _ = self.arena.set_frame_direction(frame, dir, 0.0);
                }
                let _ = self.arena.update_frame(frame);
                self.apply_hostile_blended_animation(idx, anim_key, dt_ms, instant)?;
            } else {
                // Hostile has been defeated: select authentic directional Death clip via
                // `death_anim_id_for_hit` and drop the hostile's actual equipped `weapon_item_id`.
                let just_defeated = {
                    let b = &mut self.gameplay_tick.hostile_visuals[idx];
                    b.defeated = true;
                    b.fire_anim_ms = 0;
                    b.hit_anim_ms = 0;
                    if !was_defeated || b.death_anim_code.is_none() {
                        let from_front =
                            hostile_facing_target_dot(frame_dir, b.last_pos, player_pos) >= 0.0;
                        b.last_hit_zone = last_shot_zone;
                        b.last_hit_from_front = from_front;
                        b.death_anim_code = Some(crate::human_anim_blender::death_anim_id_for_hit(
                            b.last_hit_zone,
                            b.last_crouching,
                            b.last_hit_from_front,
                        ));
                    }
                    if !b.weapon_drop_spawned {
                        b.weapon_drop_spawned = true;
                        let item_id = b
                            .weapon_item_id
                            .unwrap_or(crate::combat_gameplay::GAMEITEM_COLT_1911);
                        let spec = crate::combat_gameplay::weapon_spec_for_item_id(item_id);
                        let drop_slot = spec.slot_index;
                        let drop_ammo: u16 = match spec.kind {
                            crate::combat_gameplay::MafiaWeaponKind::Pistol => {
                                (spec.mag_size.max(7) * 2).min(u32::from(u16::MAX)) as u16
                            }
                            crate::combat_gameplay::MafiaWeaponKind::Smg => {
                                spec.mag_size.clamp(20, 30) as u16
                            }
                            crate::combat_gameplay::MafiaWeaponKind::Shotgun
                            | crate::combat_gameplay::MafiaWeaponKind::Rifle => {
                                spec.mag_size.max(5).min(u32::from(u16::MAX)) as u16
                            }
                            _ => 1,
                        };
                        drops_to_spawn.push((b.last_pos, drop_slot, Some(item_id), drop_ammo));
                    }
                    !was_defeated
                };
                let death_key =
                    HumanAnimKey::new(HumanWeaponStance::Unarmed, HumanLocomotionKind::Death);
                self.apply_hostile_blended_animation(idx, death_key, dt_ms, just_defeated)?;
            }
        }

        for (drop_pos, slot, weapon_item_id, ammo) in drops_to_spawn {
            self.spawn_dropped_weapon(primary_sector, drop_pos, slot, weapon_item_id, ammo);
        }
        Ok(())
    }

    pub(super) fn release_hostile_visuals(&mut self) {
        let bindings = std::mem::take(&mut self.gameplay_tick.hostile_visuals);

        // 1. Stop & unbind BOTH animation slots (0 and 1) on every hostile model FIRST.
        for binding in &bindings {
            if self
                .arena
                .state(binding.frame)
                .is_ok_and(|st| st.kind == FrameKind::Model)
                && self.arena.model(ModelKey(binding.frame)).is_ok()
            {
                let model = ModelKey(binding.frame);
                for slot in [0u32, 1u32] {
                    let _ = self.arena.stop_original_model_animation(model, slot);
                    let _ = self
                        .arena
                        .set_model_animation_set_host(model, None, slot, 0.0, 0);
                }
            }
        }

        // 2. Restore masked `0x1200 | 0x800` callback bits BEFORE closing/releasing models.
        for (child, bits) in self.gameplay_tick.saved_hostile_callback_flags.drain(..) {
            if self.arena.frame(child).is_ok() {
                let _ = self.arena.graph.change_flags(child, 0, bits);
            }
        }

        // 3. Unlink+close+release owned `.4ds` models or restore Tier-A reused scene frames.
        for binding in bindings {
            if let Some(model) = binding.owned_model {
                let root = model.root();
                if self.arena.frame(root).is_ok() {
                    let _ = self.arena.link_frame(root, None, 0);
                    if self
                        .arena
                        .state(root)
                        .is_ok_and(|st| st.kind == FrameKind::Model)
                    {
                        let _ = self.arena.close(model);
                    }
                    let _ = self.arena.release(root);
                }
            } else if self.arena.frame(binding.frame).is_ok() {
                if let Some(saved) = binding.saved_frame {
                    let restore_parent = saved
                        .orig_parent
                        .filter(|&parent| self.arena.frame(parent).is_ok());
                    let current_parent = self.arena.links(saved.frame).ok().and_then(|l| l.parent);
                    if current_parent != restore_parent {
                        let _ = self.arena.link_frame(saved.frame, restore_parent, 0);
                    }
                    let _ = self.arena.set_frame_on(saved.frame, saved.orig_on);
                }
                if let Some((orig_pos, orig_dir)) = binding.saved_orig_pos_dir {
                    let _ = self.arena.set_frame_position(binding.frame, orig_pos);
                    let _ = self.arena.set_frame_direction(
                        binding.frame,
                        sanitize_direction(orig_dir),
                        0.0,
                    );
                }
                let _ = self.arena.update_frame(binding.frame);
            }
        }
    }

    /// Synchronizes a Yellow Pete's Gunshop (`F7`) purchase into the live VM actor's
    /// [`crate::inventory_system::InventorySystem`] and re-projects the HUD inventory
    /// when a VM-owned chapter controls the player's inventory.
    pub fn sync_gunshop_purchase_to_inventory(&mut self, item_id: u16) -> Result<(), String> {
        let Some(player) = self.gameplay_tick.weapon_visual.inventory_owner else {
            return Ok(());
        };
        if self.game_inline.get_player() != Some(player) {
            return Ok(());
        }
        let Ok(catalog) = self.definition_tables.weapon_catalog() else {
            return Ok(());
        };
        let defs = catalog.inventory_defs();
        let Some(def) = defs.get(usize::from(item_id)) else {
            return Ok(());
        };
        let spec = crate::combat_gameplay::mafia_weapon_spec(item_id);
        let (loaded, spare) = match spec.map(|s| s.kind) {
            Some(
                crate::combat_gameplay::MafiaWeaponKind::Melee
                | crate::combat_gameplay::MafiaWeaponKind::Thrown,
            ) => (0i32, 0i32),
            _ => (
                if def.ammo_max > 0 {
                    def.ammo_max as i32
                } else {
                    spec.map_or(0, |s| s.mag_size as i32)
                },
                if def.spare_max > 0 {
                    def.spare_max as i32
                } else {
                    spec.map_or(0, |s| s.max_reserve as i32)
                },
            ),
        };
        let Some(loader) = self.loader.as_mut() else {
            return Ok(());
        };
        let Ok(human) = loader.content.actors.world.human_mut(player) else {
            return Ok(());
        };
        let (inventory, drops) = human.inventory_mut().script_slots_and_drops();
        let mut item = crate::inventory_system::GameItem::new(item_id, loaded, spare);
        inventory.insert_new(&mut item, Some(drops), defs);
        inventory.select_by_id(u32::from(item_id), Some(drops), defs);
        if inventory.right_hand().id == item_id && loaded > 0 {
            let hand = inventory.right_hand_mut();
            hand.ammo_loaded = hand.ammo_loaded.max(loaded);
            hand.ammo_spare = hand.ammo_spare.max(spare);
        }
        self.project_player_inventory()?;
        let _ = self.refresh_gun_shop_weapon_model(player);
        Ok(())
    }

    /// Resolve a hostile combatant's actual equipped retail `GAMEITEM_*` weapon ID
    /// (from its live `ActorWorld` human hand item when borrowed, or its weapon profile).
    pub(super) fn resolve_hostile_equipped_weapon_id(
        &self,
        hostile_id: u32,
        actor: Option<ActorReferenceId>,
        weapon_damage: u8,
        max_mag_ammo: u8,
    ) -> u16 {
        if let (Some(actor), Some(loader)) = (actor, self.loader.as_ref()) {
            if let Ok(human) = loader.content.actors.world.human(actor) {
                let hand_id = human.inventory().right_hand().id;
                if hand_id != 0 && crate::combat_gameplay::mafia_weapon_spec(hand_id).is_some() {
                    return hand_id;
                }
            }
        }
        if pursuit::is_police_officer(hostile_id) {
            return if hostile_id == crate::police_pursuit::POLICE_HOSTILE_ID_BASE + 1 {
                crate::combat_gameplay::GAMEITEM_PUMP_SHOTGUN
            } else {
                crate::combat_gameplay::GAMEITEM_COLT_DETECTIVE
            };
        }
        if max_mag_ammo >= 20 {
            crate::combat_gameplay::GAMEITEM_THOMPSON_1928
        } else if weapon_damage >= 20 {
            crate::combat_gameplay::GAMEITEM_PUMP_SHOTGUN
        } else {
            crate::combat_gameplay::GAMEITEM_COLT_1911
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
    use super::*;
    use crate::combat_gameplay::{HostileCombatant, GAMEITEM_COLT_1911, GAMEITEM_THOMPSON_1928};
    use crate::mission_load_session::MissionOwnedCounts;

    #[test]
    fn hostile_facing_target_dot_uses_vc6_dot_product_sign() {
        let front = hostile_facing_target_dot([0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [0.0, 0.0, 8.0]);
        assert!(front > 0.0);
        let back = hostile_facing_target_dot([0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [0.0, 0.0, -8.0]);
        assert!(back < 0.0);
        let side = hostile_facing_target_dot([0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [5.0, 0.0, 0.0]);
        assert!(side.abs() < 1e-6);
    }

    #[test]
    fn hostile_entity_combat_bridge_switches_states_and_checks_fire_line() {
        let calm = evaluate_hostile_entity_combat_state(
            HostileCombatEvalInput {
                hostile_id: 1,
                is_police: false,
                world_pos: [0.0, 0.0, 10.0],
                frame_dir: [0.0, 0.0, -1.0],
                player_pos: [0.0, 0.0, 0.0],
                health: 100,
                alerted: false,
                crouching: false,
                took_damage: false,
                damage_taken: 0.0,
                weapon_item_id: GAMEITEM_COLT_1911,
                now_ms: 1_000,
            },
            &[],
        );
        assert_eq!(calm.ai_state, ai_entity_core::ENTITY_STATE_SCRIPT);
        assert!(calm.facing_player_dot > 0.0);
        assert!(calm.can_safe_shoot);
        assert!(calm.weapon_armed);

        let fighting = evaluate_hostile_entity_combat_state(
            HostileCombatEvalInput {
                hostile_id: 2,
                is_police: false,
                world_pos: [0.0, 0.0, 10.0],
                frame_dir: [0.0, 0.0, -1.0],
                player_pos: [0.0, 0.0, 0.0],
                health: 75,
                alerted: true,
                crouching: true,
                took_damage: true,
                damage_taken: 25.0,
                weapon_item_id: GAMEITEM_THOMPSON_1928,
                now_ms: 2_000,
            },
            &[],
        );
        assert_eq!(fighting.ai_state, ai_entity_core::ENTITY_STATE_FIGHT);
        assert_eq!(fighting.fight_target, Some(COMBAT_ENTITY_PLAYER_ID));
        assert!(fighting.posture_crouching);
        assert!(fighting.can_safe_shoot);
        assert!(!fighting.friendly_in_fire_line);

        // Friendly sibling standing directly between hostile and player blocks safe fire line.
        let blocked = evaluate_hostile_entity_combat_state(
            HostileCombatEvalInput {
                hostile_id: 2,
                is_police: false,
                world_pos: [0.0, 0.0, 10.0],
                frame_dir: [0.0, 0.0, -1.0],
                player_pos: [0.0, 0.0, 0.0],
                health: 75,
                alerted: true,
                crouching: false,
                took_damage: false,
                damage_taken: 0.0,
                weapon_item_id: GAMEITEM_COLT_1911,
                now_ms: 2_500,
            },
            &[(3, [0.0, 0.0, 5.0])],
        );
        assert!(!blocked.can_safe_shoot);
        assert!(blocked.friendly_in_fire_line);

        // Critically wounded mafioso shifts into VC6 panic state (`fear > anger`).
        let panicking = evaluate_hostile_entity_combat_state(
            HostileCombatEvalInput {
                hostile_id: 4,
                is_police: false,
                world_pos: [0.0, 0.0, 10.0],
                frame_dir: [0.0, 0.0, -1.0],
                player_pos: [0.0, 0.0, 0.0],
                health: 8,
                alerted: true,
                crouching: false,
                took_damage: false,
                damage_taken: 0.0,
                weapon_item_id: GAMEITEM_COLT_1911,
                now_ms: 3_000,
            },
            &[],
        );
        assert_eq!(panicking.ai_state, ai_entity_core::ENTITY_STATE_PANIC);
    }

    #[test]
    fn live_hostile_visual_sync_runs_ai_entity_and_dot_product_with_zero_leaks() {
        let fixture = TestFixture::new("combat-tick-ai-entity-bridge");
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let (player, player_frame) =
            spawn_dummy_actor(&mut session, scene, 2, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        session.game_inline.set_player(Some(player));
        let primary_sector = session
            .arena
            .scene_primary_sector(scene)
            .ok()
            .map(|s| s.frame());

        let (enemy_actor, enemy_frame) =
            spawn_dummy_actor(&mut session, scene, 27, [0.0, 0.0, 8.0], [0.0, 0.0, -1.0]);
        let mut shooter = HostileCombatant::new(11, [0.0, 0.0, 8.0], 80);
        shooter.alerted = true;
        shooter.crouching = true;
        assert!(session.gameplay_tick.hostile_ai.register_shooter(shooter));
        session
            .gameplay_tick
            .hostile_visuals
            .push(HostileVisualBinding {
                hostile_id: 11,
                actor: Some(enemy_actor),
                frame: enemy_frame,
                owned_model: None,
                blender: HumanAnimBlender::new(),
                saved_frame: None,
                saved_orig_pos_dir: None,
                hit_anim_ms: 0,
                fire_anim_ms: 0,
                defeated: false,
                last_health: 100,
                last_shots_fired: 0,
                last_pos: [0.0, 0.0, 8.0],
                weapon_drop_spawned: false,
                weapon_item_id: Some(GAMEITEM_COLT_1911),
                death_anim_code: None,
                last_hit_zone: crate::combat_gameplay::HitZone::Body,
                last_hit_from_front: false,
                last_crouching: false,
            });

        session
            .sync_and_tick_hostile_visuals(
                primary_sector,
                Some(player),
                Some(player_frame),
                [0.0, 0.0, 0.0],
                16,
            )
            .unwrap();
        let binding = &session.gameplay_tick.hostile_visuals[0];
        assert!(binding.last_hit_from_front);
        assert!(binding.last_crouching);
        assert!(binding.hit_anim_ms > 0);

        session.release_gameplay_tick_host().unwrap();
        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
