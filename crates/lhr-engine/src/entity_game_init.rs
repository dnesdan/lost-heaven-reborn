//! `C_entity` AI substructures and `GameInit` / `GameDone` lifecycle state.
//!
//! Game.exe SHA-256 `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`
//! (base `0x400000`), mafia-re `c894500` (`game/ai/jp_ai_entity.h`,
//! `game/ai/jp_ai_entity.cpp`, `game/ai/jp_ai_actor_history.cpp`):
//! - `C_entity::GameInit` GAME `0x5074d0` (faction switch `0x507aa4`/`0x507ac4`)
//! - `C_entity::GameDone` GAME `0x507d30`
//! - `ai_vis_logs::Init` GAME `0x506340`
//! - `ai_sensors::Init` GAME `0x505d20`, `ai_sensors::Destroy` GAME `0x505dc0`
//! - `ai_character::Init` GAME `0x527bf0`
//! - `ai_logs::Init` GAME `0x4f6ac0`, `ai_logs::Clear` GAME `0x47ba20`
//! - `ai_action_manager::Clear` GAME `0x524650`, `GenUID` GAME `0x524740`
//! - `ai_modifier::Tick` GAME `0x51afc0`
//! - `ai_fight_modes::Init` GAME `0x52ea10`, `Destroy` GAME `0x52eb50`,
//!   `Invalidate` GAME `0x52ebc0`
//! - `ai_talkman::Init` GAME `0x52f600`
//! - `ai_ghost::Init` GAME `0x52fe30`, `Reset` GAME `0x52fe70`
//!
//! Single-source-of-truth fields shared with `C_program` execution stay in
//! [`super::EntityProcessState`] (`script_flags` = `process_flags` at `+0xf08`,
//! `ai_flags` = `visibility_bits` at `+0xf50`, `talkman.enabled` = `shut_up` at
//! `+0x10cc`) and are NEVER duplicated here.
#![forbid(unsafe_code)]

use crate::frame_transform::FrameKey;
use crate::human_actor::AiBlob;
use crate::script_scheduler::ActorReferenceId;

/// `C_human::human_type` values switched by `C_entity::GameInit` (`C_human.h:39-49`).
pub const HUMAN_TYPE_FRIEND: u32 = 0x2;
pub const HUMAN_TYPE_POLICE: u32 = 0x4;
pub const HUMAN_TYPE_UNKNOWN_8: u32 = 0x8;
pub const HUMAN_TYPE_MAFIA: u32 = 0x10;
pub const HUMAN_TYPE_UNKNOWN_20: u32 = 0x20;
pub const HUMAN_TYPE_CIVILIAN_ARMED: u32 = 0x40;
pub const HUMAN_TYPE_CIVILIAN: u32 = 0x80;

/// `C_entity::faction` values (`jp_ai_entity.h:1506-1512`).
pub const ENTITY_FACTION_FRIEND: u32 = 0;
pub const ENTITY_FACTION_DEFAULT: u32 = 1;
pub const ENTITY_FACTION_POLICE: u32 = 2;
pub const ENTITY_FACTION_3: u32 = 3;
pub const ENTITY_FACTION_MAFIOSO: u32 = 4;
pub const ENTITY_FACTION_5: u32 = 5;
pub const ENTITY_FACTION_ARMED_DRIVER: u32 = 6;

/// `C_entity::ai_state` / `ai_substate` / `locked_state` values (`jp_ai_entity.h:1491-1502, 1656`).
pub const ENTITY_STATE_SCRIPT: u32 = 0;
pub const ENTITY_SUB_SCRIPT: i32 = 0;
pub const ENTITY_STATE_NONE: u32 = 666;

/// `C_entity::script_flags` bit set by `GameInit` (`jp_ai_entity.h:116`, stored in `process.process_flags`).
pub const ESCRIPTF_STOPPED: u32 = 0x10;
/// `C_entity::ai_flags` bit set by `GameInit` (`jp_ai_entity.h:1469`, stored in `process.visibility_bits`).
pub const ENTITYF_NORETURNFROMPANIC: u32 = 0x1;
/// `C_entity::ai_flags` bit (`jp_ai_entity.h:1470`).
pub const ENTITYF_NOSTATESWITCH: u32 = 0x2;

/// `C_entity::GameInit` using-object defaults (`jp_ai_entity.cpp:914-915`, `0.7f` = `0x3f333333` at `0x507835`).
pub const ENTITY_USE_AB_POS: [f32; 3] = [0.0, 1.0, 0.0];
pub const ENTITY_USE_AB_RADIUS_SQ: f32 = 0.7;

/// `C_entity::GameInit` weapon burst/pause timing defaults (`jp_ai_entity.cpp:937-940`, `0x507913`/`0x507918`).
pub const ENTITY_BURST_DURATION_MS: i32 = 2000;
pub const ENTITY_BURST_DURATION_RANGE_MS: i32 = 2000;
pub const ENTITY_PAUSE_DURATION_MS: i32 = 1000;
pub const ENTITY_PAUSE_DURATION_RANGE_MS: i32 = 1000;

/// `ai_vis_logs` constants (`jp_ai_entity.h:1064-1066`).
pub const VISLOG_NONE: i32 = 666;
pub const VISLOG_NONE_DISTANCE: f32 = 666.0;
pub const VISLOG_ENTRIES: usize = 8;
pub const VISLOG_BONES: u32 = 6;

/// `ai_sensors` contact slot count per sense (`jp_ai_entity.h:986`).
pub const SENSE_NUM_CONTACTS: usize = 8;

/// `ai_fight_modes` mode indices (`jp_ai_entity.h:1252-1258`).
pub const FIGHTMODE_NORMAL: u32 = 0;
pub const FIGHTMODE_CROUCH: u32 = 1;
pub const FIGHTMODE_CORNER: u32 = 2;
pub const FIGHTMODE_UNKNOWN_3: u32 = 3;
pub const FIGHTMODE_UNKNOWN_4: u32 = 4;
pub const FIGHTMODE_NONE: u32 = 5;
pub const FIGHTMODES: usize = 6;

/// Exact 6 weight vectors written by `ai_fight_modes::Init` (GAME `0x52ea10`,
/// `jp_ai_entity.cpp:16078-16126`, IEEE-754 bits verified against `Game.exe`).
pub const FIGHT_MODE_WEIGHTS: [[f32; 5]; FIGHTMODES] = [
    [0.5, 0.1, 0.5, 0.1, -0.5],       // FIGHTMODE_NORMAL
    [0.35, 0.35, 0.5, 0.75, -0.5],    // FIGHTMODE_CROUCH
    [0.4, 0.9, 0.9, 1.0, -0.45],      // FIGHTMODE_CORNER
    [-0.5, -1.0, 0.5, 1.0, -0.5],     // FIGHTMODE_UNKNOWN_3
    [0.0, 0.0, -100.0, -1000.0, 0.0], // FIGHTMODE_UNKNOWN_4
    [0.1, 0.1, 0.1, 0.0, 0.0],        // FIGHTMODE_NONE
];

/// `ai_talkman` slot count and default probability (`jp_ai_entity.h:1348`, `jp_ai_entity.cpp:16494`).
pub const AITALK_SLOTS: usize = 4;
pub const AITALK_DEFAULT_PROBABILITY: u32 = 100;

/// GAME `0x50750d..0x50755b` (jump table `0x507aa4`, index table `0x507ac4`),
/// `C_entity::GameInit` (`jp_ai_entity.cpp:865-890`): maps `C_human::human_type`
/// to `C_entity::faction`.
pub fn entity_faction_from_human_type(human_type: u32) -> u32 {
    match human_type {
        HUMAN_TYPE_FRIEND => ENTITY_FACTION_FRIEND,
        HUMAN_TYPE_POLICE => ENTITY_FACTION_POLICE,
        HUMAN_TYPE_UNKNOWN_8 => ENTITY_FACTION_3,
        HUMAN_TYPE_MAFIA => ENTITY_FACTION_MAFIOSO,
        HUMAN_TYPE_UNKNOWN_20 => ENTITY_FACTION_5,
        HUMAN_TYPE_CIVILIAN_ARMED => ENTITY_FACTION_ARMED_DRIVER,
        HUMAN_TYPE_CIVILIAN => ENTITY_FACTION_DEFAULT,
        _ => ENTITY_FACTION_DEFAULT,
    }
}

/// One watched character slot in `ai_vis_logs` (`jp_ai_entity.h:1069-1076`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiVisEntry {
    pub next_time: u32,
    pub distance: f32,
    pub visible_bits: u32,
    pub bone: u32,
    pub actor: Option<ActorReferenceId>,
}

/// `ai_vis_logs` (`C_entity +0xb04`, `jp_ai_entity.h:1078-1103`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiVisLogs {
    pub entries: [AiVisEntry; VISLOG_ENTRIES],
    pub tick_time: u32,
    pub corpse_time: u32,
    pub locked_entry: i32,
    pub owner: Option<ActorReferenceId>,
}

impl AiVisLogs {
    /// GAME `0x506340` (RVA `0x106340`) `ai_vis_logs::Init(void *owner)`
    /// (`jp_ai_entity.cpp:547-560`): sets `owner`, clears all 8 entries with
    /// `distance = 666.0`, `bone = 5`, `actor = None`, and sets
    /// `locked_entry = 666`, `tick_time = 0`, `corpse_time = 0`.
    pub fn init(&mut self, owner: Option<ActorReferenceId>) {
        self.owner = owner;
        for entry in &mut self.entries {
            entry.next_time = 0;
            entry.distance = VISLOG_NONE_DISTANCE;
            entry.visible_bits = 0;
            entry.bone = VISLOG_BONES - 1;
            entry.actor = None;
        }
        self.locked_entry = VISLOG_NONE;
        self.tick_time = 0;
        self.corpse_time = 0;
    }
}

/// `ai_visual_contact` (`jp_ai_entity.h:937-945`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiVisualContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub actor: Option<ActorReferenceId>,
    pub level: f32,
    pub level_change: f32,
}

/// `ai_sound_contact` (`jp_ai_entity.h:962-970`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSoundContact {
    pub pos: [f32; 3],
    pub time: u32,
    pub id: u32,
    pub actor: Option<ActorReferenceId>,
    pub level: f32,
    pub level_change: f32,
}

/// `ai_smell_contact` (`jp_ai_entity.h:974-983`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiSmellContact {
    pub first_time: u32,
    pub time: u32,
    pub state: i32,
    pub blob: Option<Box<AiBlob>>,
    pub actor: Option<ActorReferenceId>,
    pub level: f32,
    pub level_change: f32,
}

/// `ai_sensors` (`C_entity +0xbb4`, `jp_ai_entity.h:996-1059`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiSensors {
    pub visual: [AiVisualContact; SENSE_NUM_CONTACTS],
    pub sound: [AiSoundContact; SENSE_NUM_CONTACTS],
    pub smell: [AiSmellContact; SENSE_NUM_CONTACTS],
    pub owner: Option<ActorReferenceId>,
    pub visual_min: f32,
    pub sound_min: f32,
    pub smell_min: f32,
    pub visual_max: f32,
    pub sound_max: f32,
    pub smell_max: f32,
    pub visual_min_i: u32,
    pub sound_min_i: u32,
    pub smell_min_i: u32,
    pub visual_max_i: u32,
    pub sound_max_i: u32,
    pub smell_max_i: u32,
}

impl AiSensors {
    /// GAME `0x505d20` (RVA `0x105d20`) `ai_sensors::Init(void *ent)`
    /// (`jp_ai_entity.cpp:403-424`): sets `owner`, clears all 8 visual, sound,
    /// and smell contact slots, and zeroes all min/max levels and indices.
    pub fn init(&mut self, owner: Option<ActorReferenceId>) {
        self.owner = owner;
        self.clear_slots_and_extrema();
    }

    /// GAME `0x505dc0` (RVA `0x105dc0`) `ai_sensors::Destroy()`
    /// (`jp_ai_entity.cpp:428-452`): clears all 8 visual, sound, and smell
    /// slots, drops any owned `smell[i].blob` allocations, and zeroes all
    /// min/max levels and indices without modifying `owner`.
    pub fn destroy(&mut self) {
        self.clear_slots_and_extrema();
    }

    /// Whether any smell contact currently owns a live `AiBlob` allocation.
    pub fn has_live_blobs(&self) -> bool {
        self.smell.iter().any(|s| s.blob.is_some())
    }

    /// SNIFF from a script supplies an owned, full-strength contact. Only
    /// NEW and CHANGED are reachable here. See mafia-re 2a0d9f5
    /// game/ai/jp_ai_entity.cpp:98-105,305-338,355-399,12060-12073.
    pub(crate) fn sniff_script_blob(
        &mut self,
        actor: ActorReferenceId,
        blob: AiBlob,
        now: u32,
    ) -> Result<(), &'static str> {
        let previous = self
            .smell
            .iter_mut()
            .find(|c| c.state != 0 && c.actor == Some(actor));
        if let Some(slot) = previous {
            // CHANGED retains both the first observation and the current
            // level. The change filter uses binary32 operations in order.
            slot.level_change = (slot.level_change * 3.0 + (1.0 - slot.level)) * 0.25;
            slot.time = now;
            slot.blob = Some(Box::new(blob));
            self.smell_min = 0.0;
            self.smell_max = 0.0;
            for (index, contact) in self.smell.iter().enumerate() {
                if contact.level >= self.smell_max {
                    self.smell_max = contact.level;
                    self.smell_max_i = index as u32;
                }
            }
        } else {
            let index = self.smell_min_i;
            let slot = self
                .smell
                .get_mut(index as usize)
                .ok_or("invalid smell slot")?;
            *slot = AiSmellContact {
                actor: Some(actor),
                first_time: now,
                time: now,
                state: 1,
                level: 1.0,
                level_change: 0.0,
                blob: Some(Box::new(blob)),
            };
            self.smell_min = 1.0;
            if self.smell_max <= 1.0 {
                self.smell_max = 1.0;
                self.smell_max_i = index;
            }
        }
        // Last equal slot wins. CHANGED deliberately starts the minimum at
        // zero, leaving its index untouched if every contact has a level.
        for (index, contact) in self.smell.iter().enumerate() {
            if contact.level <= self.smell_min {
                self.smell_min = contact.level;
                self.smell_min_i = index as u32;
            }
        }
        Ok(())
    }

    fn clear_slots_and_extrema(&mut self) {
        for i in 0..SENSE_NUM_CONTACTS {
            self.visual[i].actor = None;
            self.visual[i].state = 0;
            self.visual[i].first_time = 0;
            self.visual[i].time = 0;
            self.sound[i].actor = None;
            self.sound[i].id = 0;
            self.sound[i].time = 0;
            self.smell[i].actor = None;
            self.smell[i].state = 0;
            self.smell[i].first_time = 0;
            self.smell[i].time = 0;
            let _ = self.smell[i].blob.take();
        }
        self.visual_min = 0.0;
        self.sound_min = 0.0;
        self.smell_min = 0.0;
        self.visual_max = 0.0;
        self.sound_max = 0.0;
        self.smell_max = 0.0;
        self.visual_min_i = 0;
        self.sound_min_i = 0;
        self.smell_min_i = 0;
        self.visual_max_i = 0;
        self.sound_max_i = 0;
        self.smell_max_i = 0;
    }
}

/// `ai_character` (`C_entity +0xebc`, `jp_ai_entity.h:1226-1249`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCharacter {
    pub unknown_0: i32,
    pub intelligence_bonus: f32,
    pub morale_bonus: f32,
    pub unknown_c: i32,
    pub aggresivity_bonus: f32,
    pub sight_bonus: f32,
    pub hearing_bonus: f32,
    pub unknown_1c: i32,
    pub unknown_20: i32,
    pub owner: Option<ActorReferenceId>,
}

impl AiCharacter {
    /// GAME `0x527bf0` (RVA `0x127bf0`) `ai_character::Init(void *owner)`
    /// (`jp_ai_entity.cpp:13417-13429`): zeroes all 9 bonus/scratch words and
    /// records `owner`.
    pub fn init(&mut self, owner: Option<ActorReferenceId>) {
        self.unknown_0 = 0;
        self.intelligence_bonus = 0.0;
        self.morale_bonus = 0.0;
        self.unknown_c = 0;
        self.aggresivity_bonus = 0.0;
        self.sight_bonus = 0.0;
        self.hearing_bonus = 0.0;
        self.unknown_1c = 0;
        self.unknown_20 = 0;
        self.owner = owner;
    }
}

/// `ai_character_log` (`jp_ai_entity.h:1127-1166`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCharacterLog {
    pub character: Option<ActorReferenceId>,
    pub encounters: u32,
    pub relation: u32,
    pub damage_dealt: f32,
    pub damage_taken: f32,
    pub provocation: f32,
    pub contact_time: u32,
    pub contact_end: u32,
    pub event_time: u32,
    pub seen_time: u32,
    pub heard_time: u32,
    pub smelled_time: u32,
    pub armed_time: u32,
    pub shot_time: u32,
    pub tick_time: u32,
    pub damage_rate: f32,
    pub damage_rate_avg: f32,
    pub hostility: f32,
    pub ohrozeni: f32,
    pub anger: f32,
    pub fear: f32,
}

/// `ai_logs` (`C_entity +0xe88`, `jp_ai_entity.h:1180-1222`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiLogs {
    pub unknown_0: [u8; 0x20],
    pub logs: Vec<AiCharacterLog>,
    pub owner: Option<ActorReferenceId>,
}

impl AiLogs {
    /// Only the UNDER_ATTACK branch used by NASERSE, on the entity's live
    /// scoped history. A new non-human contact has no defined faction in
    /// the original PC program. Preserve that boundary explicitly.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_actor_history.cpp:19-43,124-274,438-459.
    pub(crate) fn note_script_attack(
        &mut self,
        actor: ActorReferenceId,
        faction: u32,
        other_faction: Option<u32>,
        damage: f32,
        now: u32,
    ) -> Result<(), &'static str> {
        use crate::ai_logs_fight_police::{
            AiLogs as Relations, LOGREL_ENEMY, LOGREL_NEUTRAL, LOGREL_SUSPECT,
        };
        let index = match self
            .logs
            .iter()
            .position(|log| log.character == Some(actor))
        {
            Some(index) => index,
            None => {
                let other = other_faction.ok_or("NASERSE: new contact has no human faction")?;
                self.logs.push(AiCharacterLog {
                    character: Some(actor),
                    relation: Relations::initial_relation(faction, other),
                    tick_time: now,
                    ..AiCharacterLog::default()
                });
                self.logs.len() - 1
            }
        };
        let entry = &mut self.logs[index];
        entry.event_time = now;
        entry.contact_end = now.wrapping_add(30_000);
        if entry.contact_time == 0 {
            entry.contact_time = now;
            entry.encounters = entry.encounters.wrapping_add(1);
            entry.damage_taken = 0.0;
            entry.damage_dealt = 0.0;
            entry.provocation = damage;
        } else {
            entry.provocation += damage;
        }
        if matches!(entry.relation, LOGREL_NEUTRAL | LOGREL_SUSPECT) {
            entry.relation = LOGREL_ENEMY;
        }
        Ok(())
    }

    /// GAME `0x47ba20` (RVA `0x7ba20`) `ai_logs::Clear()` (`jp_ai_entity.h:1212-1215`).
    pub fn clear(&mut self) {
        self.logs.clear();
    }

    /// GAME `0x4f6ac0` (RVA `0xf6ac0`) `ai_logs::Init(void *owner)`
    /// (`jp_ai_actor_history.cpp:46-51`): stores `owner`, clears `logs`, and
    /// zeroes the 0x20-byte `unknown_0` prefix.
    pub fn init(&mut self, owner: Option<ActorReferenceId>) {
        self.owner = owner;
        self.logs.clear();
        self.unknown_0 = [0; 0x20];
    }
}

/// The live parameters used by SpawnPolice and the host pursuit controller.
/// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:13143-13172,13276-13291.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum OfficerOrder {
    #[default]
    None,
    PoliceAction {
        target: ActorReferenceId,
        mode: u32,
        target_pos: [f32; 3],
        path_range: f32,
        way_mode: u32,
        start_time: u32,
        look_delay: u32,
    },
    CarJump {
        flags: u32,
    },
    /// Active `AIACTION_NORMALFIGHT` substate (`NORMALFIGHT_STATE_*`), read by
    /// `CMD_ENEMY_GETHOSTILESTATE` (`382`, `C_program.cpp:8400-8417`).
    NormalFight {
        state: i32,
    },
}

/// One queued AI job/idle/modifier record inside [`AiActionManager`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiActionRecord {
    pub action_type: u32,
    pub uid: u32,
    pub parent_uid: u32,
    pub flags: u32,
    pub officer_order: OfficerOrder,
}

/// Host execution state for the currently selected script action. The manager
/// owns the action and its lifetime alongside its existing native queues.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScriptActionJob {
    pub uid: u32,
    pub program_counter: u32,
    pub action: crate::original_program::ScriptEntityAction,
    pub(crate) restore_crouch: bool,
    pub(crate) approach_run: Option<bool>,
    pub(crate) cooldown_ms: u32,
    pub(crate) reload_weapon: Option<u16>,
}

/// One host AI handoff. The VM keeps the issuing command live, and a
/// different order finishing on this entity cannot acknowledge that command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ScriptJobKey {
    pub(crate) program_counter: u32,
    pub(crate) uid: u32,
}

impl ScriptActionJob {
    pub(crate) fn key(self) -> ScriptJobKey {
        ScriptJobKey {
            program_counter: self.program_counter,
            uid: self.uid,
        }
    }
}

/// Only a passenger placed by the host USECAR path owns a saved frame link.
/// The live human and car remain authoritative for seat ownership.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ScriptPassenger {
    pub car: ActorReferenceId,
    pub car_frame: crate::script_scheduler::FrameReferenceId,
    pub rider_frame: crate::script_scheduler::FrameReferenceId,
    pub parent: Option<crate::script_scheduler::FrameReferenceId>,
}

/// Host path for one script order. A failed directed leg is rechecked on
/// the next search without changing shared web flags or the native AI list.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ScriptWalkRoute {
    /// Ordered back to front, with the next node at the end.
    pub(crate) nodes: Vec<usize>,
    pub(crate) previous: Option<usize>,
    pub(crate) blocked: Vec<(usize, usize)>,
    pub(crate) no_detour: bool,
}

impl ScriptWalkRoute {
    pub(crate) fn next(&self) -> Option<usize> {
        self.nodes.last().copied()
    }

    pub(crate) fn advance(&mut self) {
        self.previous = self.nodes.pop();
        self.no_detour = false;
        if self.nodes.is_empty() {
            self.clear();
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// `ai_action_manager` (`C_entity +0x1164`, `jp_ai_entity.h:803-894`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiActionManager {
    pub script_job: Option<ScriptActionJob>,
    /// Retained through the AI completion until Process consumes JOB_DONE2.
    pub(crate) event_job: Option<ScriptJobKey>,
    pub(crate) script_route: ScriptWalkRoute,
    /// A LOOKTO issued without waiting for MOVE must face from the destination.
    pub(crate) turn_after_move: Option<ScriptActionJob>,
    pub jobs: Vec<AiActionRecord>,
    pub idles: Vec<AiActionRecord>,
    pub modifiers: Vec<AiActionRecord>,
    pub uid: u32,
}

impl AiActionManager {
    /// GetBaseJob searches backwards for the last root, ignoring any
    /// subtasks. Only a matching police action can be reused by SpawnPolice.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:13520-13532,14445-14453.
    pub(crate) fn arrest_range(&self, suspect: ActorReferenceId) -> Option<f32> {
        use crate::ai_entity_core::AIACTION_POLICEACTION;
        use crate::police_bulletin::POLICEACTION_MODE_ARREST;
        let job = self.jobs.iter().rev().find(|job| job.parent_uid == 0)?;
        match job.officer_order {
            OfficerOrder::PoliceAction {
                target,
                mode: POLICEACTION_MODE_ARREST,
                path_range,
                ..
            } if job.action_type == AIACTION_POLICEACTION && target == suspect => Some(path_range),
            _ => None,
        }
    }

    /// `CMD_ENEMY_GETHOSTILESTATE` (`382`, `C_program.cpp:8400-8417`): scans
    /// `jobs` backwards for the last root job (`parent_uid == 0`) and returns
    /// `true` iff it is `AIACTION_NORMALFIGHT` in `NORMALFIGHT_STATE_WATCH`.
    pub fn is_normal_fight_watching(&self) -> bool {
        use crate::ai_entity_core::{AIACTION_NORMALFIGHT, NORMALFIGHT_STATE_WATCH};
        let Some(job) = self.jobs.iter().rev().find(|job| job.parent_uid == 0) else {
            return false;
        };
        job.action_type == AIACTION_NORMALFIGHT
            && matches!(
                job.officer_order,
                OfficerOrder::NormalFight {
                    state: NORMALFIGHT_STATE_WATCH
                }
            )
    }

    /// GAME `0x524650` (RVA `0x124650`) `ai_action_manager::Clear(bool reset_uid)`
    /// (`jp_ai_entity.cpp:11916-11930`): tears down `jobs`, `idles`, and
    /// `modifiers` from back to front, clearing all three vectors, and resets
    /// `uid = 0` only when `reset_uid` is `true`.
    pub fn clear(&mut self, reset_uid: bool) {
        self.script_job = None;
        self.event_job = None;
        self.script_route.clear();
        self.turn_after_move = None;
        while self.jobs.pop().is_some() {}
        while self.idles.pop().is_some() {}
        while self.modifiers.pop().is_some() {}
        if reset_uid {
            self.uid = 0;
        }
    }

    /// GAME `0x524740` (RVA `0x124740`) `ai_action_manager::GenUID()`
    /// (`jp_ai_entity.cpp:11934-11937`).
    pub fn gen_uid(&mut self) -> u32 {
        self.uid = self.uid.wrapping_add(1);
        self.uid
    }

    /// Whether the manager holds any live work.
    pub fn is_empty(&self) -> bool {
        self.script_job.is_none()
            && self.event_job.is_none()
            && self.script_route.is_empty()
            && self.turn_after_move.is_none()
            && self.jobs.is_empty()
            && self.idles.is_empty()
            && self.modifiers.is_empty()
    }
}

/// `ai_modifier` (`C_entity +0xf1c/+0xf28/+0xf34`, `jp_ai_entity.h:898-933`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiModifier {
    pub value: f32,
    pub rate: f32,
    pub time: u32,
}

impl Default for AiModifier {
    fn default() -> Self {
        Self {
            value: 1.0,
            rate: 0.0,
            time: 0,
        }
    }
}

impl AiModifier {
    /// `ai_modifier::Init()` (`jp_ai_entity.h:911-916`): `value = 1.0`,
    /// `rate = 0.0`, `time = 0`.
    pub fn init(&mut self) {
        *self = Self::default();
    }

    /// GAME `0x51afc0` (RVA `0x11afc0`) `ai_modifier::Tick(uint dt)`
    /// (`jp_ai_entity.h:921-932`).
    pub fn tick(&mut self, dt: u32) {
        if self.time != 0 {
            if self.time <= dt {
                self.value += (self.time as f32) * self.rate;
                self.time = 0;
            } else {
                self.value += (dt as f32) * self.rate;
                self.time -= dt;
            }
        }
    }
}

/// `ai_corner_hide_info` (`jp_ai_entity.h:481-489`, 0x24 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiCornerHideInfo {
    pub pos: [f32; 3],
    pub dir: [f32; 3],
    pub corner_id: Option<u32>,
    pub side: u32,
    pub distance: f32,
}

/// One fighting mode entry (`ai_fight_mode`, `jp_ai_entity.h:1261-1274`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiFightMode {
    pub weight: [f32; 5],
    pub score: f32,
    pub hit_stat: f32,
    pub priority: f32,
    pub last_time: u32,
    pub preffer: f32,
    pub preffer_time: u32,
    pub finish_requested: bool,
    pub corner_info: Option<Box<AiCornerHideInfo>>,
}

/// `ai_fight_modes` (`C_entity +0xf64`, `jp_ai_entity.h:1278-1311`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiFightModes {
    pub modes: [AiFightMode; FIGHTMODES],
    pub mode: u32,
    pub prev_mode: u32,
    pub cycle: u32,
    pub next_time: u32,
    pub enemy: Option<ActorReferenceId>,
    pub owner: Option<ActorReferenceId>,
}

impl AiFightModes {
    /// GAME `0x52ebc0` (RVA `0x12ebc0`) `ai_fight_modes::Invalidate()`
    /// (`jp_ai_entity.cpp:16150-16162`).
    pub fn invalidate(&mut self) {
        for mode in &mut self.modes {
            mode.hit_stat = 0.0;
            mode.priority = 0.0;
            mode.score = 0.0;
        }
        self.enemy = None;
        self.prev_mode = FIGHTMODE_NONE;
        self.cycle = FIGHTMODE_NONE;
        self.mode = FIGHTMODE_NONE;
        self.next_time = 0;
    }

    /// GAME `0x52ea10` (RVA `0x12ea10`) `ai_fight_modes::Init(void *owner)`
    /// (`jp_ai_entity.cpp:16064-16128`): stores `owner`, calls `invalidate()`,
    /// initializes all 6 mode entries with their binary-verified weight vectors
    /// and `priority = 1.0`, and allocates `Box<AiCornerHideInfo>` for
    /// `FIGHTMODE_CORNER` (mode 2).
    pub fn init(&mut self, owner: Option<ActorReferenceId>) {
        self.owner = owner;
        self.invalidate();
        for (index, mode) in self.modes.iter_mut().enumerate() {
            mode.last_time = 0;
            mode.preffer_time = 0;
            mode.preffer = 0.0;
            mode.finish_requested = false;
            mode.score = 0.0;
            mode.hit_stat = 0.0;
            mode.priority = 1.0;
            mode.weight = FIGHT_MODE_WEIGHTS[index];
            mode.corner_info = if index == FIGHTMODE_CORNER as usize {
                Some(Box::new(AiCornerHideInfo::default()))
            } else {
                None
            };
        }
    }

    /// GAME `0x52eb50` (RVA `0x12eb50`) `ai_fight_modes::Destroy()`
    /// (`jp_ai_entity.cpp:16131-16136`): releases `modes[FIGHTMODE_CORNER].corner_info`.
    pub fn destroy(&mut self) {
        self.modes[FIGHTMODE_CORNER as usize].corner_info = None;
    }

    /// Whether mode 2 (`FIGHTMODE_CORNER`) currently holds a live `AiCornerHideInfo`.
    pub fn has_corner_hide_info(&self) -> bool {
        self.modes[FIGHTMODE_CORNER as usize].corner_info.is_some()
    }
}

/// One speech slot in `ai_talkman` (`ai_talk_slot`, `jp_ai_entity.h:1336-1347`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiTalkSlot {
    pub flags: u32,
    pub speech_type: u32,
    pub last_sound: u32,
    pub delay: i32,
    pub delay_range: u32,
    pub last_time: u32,
    pub next_time: u32,
    pub probability: u32,
    pub priority: i32,
}

/// `ai_talkman` (`C_entity +0x10cc`, `jp_ai_entity.h:1350-1371`).
///
/// NOTE: `enabled` (`+0x0`, `C_entity +0x10cc` = `C_program +0x630`) is stored
/// solely in `EntityState::process.shut_up` as single source of truth.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AiTalkman {
    pub slots: [AiTalkSlot; AITALK_SLOTS],
    pub owner: Option<ActorReferenceId>,
}

impl AiTalkman {
    /// GAME `0x52f600` (RVA `0x12f600`) `ai_talkman::Init(void *owner)`
    /// (`jp_ai_entity.cpp:16484-16498`): sets `*enabled_byte = 1` (`enabled = true`),
    /// stores `owner`, and resets all 4 slots with `probability = 100`
    /// (preserving `last_sound`, which native `Init` leaves untouched).
    pub fn init(&mut self, owner: Option<ActorReferenceId>, enabled_byte: &mut u8) {
        *enabled_byte = 1;
        self.owner = owner;
        for slot in &mut self.slots {
            slot.flags = 0;
            slot.delay = 0;
            slot.delay_range = 0;
            slot.speech_type = 0;
            slot.priority = 0;
            slot.probability = AITALK_DEFAULT_PROBABILITY;
            slot.next_time = 0;
            slot.last_time = 0;
        }
    }
}

/// `ai_ghost_actor` (`jp_ai_entity.h:1416-1423`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiGhostActor {
    pub pos: [f32; 3],
    pub time: u32,
    pub radius_sq: f32,
    pub actor: Option<ActorReferenceId>,
    pub coll_slot: Option<u32>,
}

/// `ai_ghost` (`C_entity +0x1268`, `jp_ai_entity.h:1427-1447`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiGhost {
    pub actors: Vec<AiGhostActor>,
    pub changed: bool,
}

impl AiGhost {
    /// GAME `0x52fe30` (RVA `0x12fe30`) `ai_ghost::Init()`
    /// (`jp_ai_entity.cpp:16666-16670`): clears `changed = false` and empties `actors`.
    pub fn init(&mut self) {
        self.changed = false;
        self.actors.clear();
    }

    /// GAME `0x52fe70` (RVA `0x12fe70`) `ai_ghost::Reset()`
    /// (`jp_ai_entity.cpp:16673-16677`): sets `changed = true` and empties `actors`.
    pub fn reset(&mut self) {
        self.changed = true;
        self.actors.clear();
    }
}

/// `ai_substate_lock` (`C_entity +0x10b4`, `jp_ai_entity.h:1450-1455`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiSubstateLock {
    pub state: u32,
    pub substate: u32,
    pub time: f32,
}

/// `blocked_con` (`C_entity +0x1198`, `jp_ai_entity.h:2072`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AiBlockedCon {
    pub node: u32,
    pub conn: u32,
    pub until: u32,
}

/// Live `C_entity` AI runtime state owned by [`super::EntityState`].
///
/// `script_flags` (`+0xf08`), `ai_flags` (`+0xf50`), and `talkman.enabled`
/// (`+0x10cc`) live exclusively in `EntityState::process` (`process_flags`,
/// `visibility_bits`, and `shut_up`) and are NOT duplicated here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityGameInitState {
    pub game_init_entered: bool,
    /// Embedded action button. Removal from C_using_object leaves this
    /// record in the entity for the next ChangeState or HUMAN_CREATEAB.
    pub using_object: Option<crate::using_object::UsingObjectRecord>,
    pub vis_logs: AiVisLogs,
    pub sensors: AiSensors,
    pub logs: AiLogs,
    pub character: AiCharacter,
    pub look_pos: [f32; 3],
    pub walk_target: [f32; 3],
    pub walk_dir: [f32; 3],
    pub command_state: i32,
    pub script_walking: i32,
    pub walk_retry_time: u32,
    pub used_railway: Option<ActorReferenceId>,
    pub anger_scale: AiModifier,
    pub fear_scale: AiModifier,
    pub ohrozeni_scale: AiModifier,
    pub ai_state: u32,
    pub ai_substate: i32,
    pub ai_state_flags: u32,
    pub faction: u32,
    pub police_action_id: u32,
    pub ai_state_priority: f32,
    pub ai_state_param: f32,
    pub beware_time: i32,
    pub fight_modes: AiFightModes,
    pub substate_locks: Vec<AiSubstateLock>,
    pub locked_state: u32,
    pub locked_substate: i32,
    pub talkman: AiTalkman,
    pub action_manager: AiActionManager,
    pub(crate) script_passenger: Option<ScriptPassenger>,
    pub(crate) script_speech: Option<(ActorReferenceId, u32)>,
    pub blocked_cons: Vec<AiBlockedCon>,
    pub action_flags: u32,
    pub group_id: u32,
    pub path_active: bool,
    pub neck: Option<FrameKey>,
    pub weapon_ready: f32,
    pub weapon_check: u32,
    pub weapon_state: i32,
    pub weapon_armed: bool,
    pub burst_duration: i32,
    pub pause_duration_range: i32,
    pub pause_duration: i32,
    pub burst_duration_range: i32,
    pub burst_end_time: u32,
    pub pause_end_time: u32,
    pub ghost: AiGhost,
    pub flee_from: Option<ActorReferenceId>,
    pub fight_target: Option<ActorReferenceId>,
    pub party_target: Option<ActorReferenceId>,
    pub party_time: u32,
}

impl EntityGameInitState {
    /// These AI branches return without CallProcess, even during an event.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:1567-1578,1641-1682,1789-1798.
    /// REA ev_57d105ea74da, GAME RVAs 0x1083eb, 0x10937a, 0x1093a9,
    /// 0x109637-0x1096e4, 0x109ad3-0x109b69, tables 0x10a1f8 and 0x10a260.
    pub(crate) fn police_owns_tick(&self) -> bool {
        use crate::ai_entity_core::{
            ENTITY_STATE_POLICE, ENTITY_SUB_POLICE_ACTION, ENTITY_SUB_POLICE_GET_OUT,
            ENTITY_SUB_POLICE_IDLE, ENTITY_SUB_POLICE_IN_CAR,
        };
        self.ai_state == ENTITY_STATE_POLICE
            && matches!(
                self.ai_substate,
                ENTITY_SUB_POLICE_IDLE
                    | ENTITY_SUB_POLICE_IN_CAR
                    | ENTITY_SUB_POLICE_GET_OUT
                    | ENTITY_SUB_POLICE_ACTION
            )
    }
}

/// Inputs supplied by the session orchestrator for steps 3–24 of
/// `C_entity::GameInit` (GAME `0x5074d0`, `jp_ai_entity.cpp:865-961`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityGameInitTailInput {
    pub actor: ActorReferenceId,
    pub human_type: u32,
    pub frame_dir: [f32; 3],
    pub game_time: u32,
    /// Parameter decoded from `IsEventID(EVENT_USE_AB, &param)` if present.
    pub use_ab_param: Option<u32>,
    /// Result of `IsEventID(EVENT_HIT_FROM_PLAYER, NULL)`.
    pub has_hit_from_player: bool,
    /// Resolved `"Neck"` (fallback `"neck"`) child frame handle, if found.
    pub neck_frame: Option<FrameKey>,
}

/// Summary returned by [`super::EntityState::apply_game_init_tail`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EntityGameInitReport {
    pub faction: u32,
    pub use_ab_param: Option<u32>,
    pub has_hit_from_player: bool,
    pub neck_found: bool,
    pub burst_end_time: u32,
    pub pause_end_time: u32,
    pub party_time: u32,
    pub corner_hide_allocated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity_actor::{EntitySeed, EntityState};
    use crate::human_actor::{
        HumanAnimationMachineSeed, HumanAuxiliarySeed, HumanProperties, HumanSeed,
    };
    use crate::original_program::ProgramSeed;

    fn entity_seed() -> EntitySeed {
        EntitySeed {
            human: HumanSeed {
                allocator_tag: 0x11,
                animation_machine: HumanAnimationMachineSeed {
                    untouched_word: 0xdead_beef,
                },
                previous_animation_code: 0,
                requested_animation_code: 0,
                human_type_mask: 0,
                current_properties: HumanProperties::from_record([0; 64]),
                target_e: None,
                target_n: None,
                base_frame: None,
                auxiliary: std::array::from_fn(|_| HumanAuxiliarySeed {
                    untouched_word: 0,
                    padding: [0; 3],
                    untouched_tail: [0; 16],
                }),
            },
            program: ProgramSeed {
                address_high_byte: 0x42,
                padding_0d: [0; 3],
                words_1c_2c: [0; 5],
                padding_31: [0; 3],
                word_40: 0,
                bytes_64: [0; 4],
            },
            allocator_tag_a: 0x22,
            allocator_tag_b: 0x33,
            untouched_word: 0,
            untouched_padding: [0; 3],
        }
    }

    #[test]
    // GAME 0x507aa4 / 0x507ac4 C_entity::GameInit faction switch.
    fn faction_mapping_matches_game_exe_switch_table() {
        assert_eq!(entity_faction_from_human_type(0x2), ENTITY_FACTION_FRIEND);
        assert_eq!(entity_faction_from_human_type(0x4), ENTITY_FACTION_POLICE);
        assert_eq!(entity_faction_from_human_type(0x8), ENTITY_FACTION_3);
        assert_eq!(entity_faction_from_human_type(0x10), ENTITY_FACTION_MAFIOSO);
        assert_eq!(entity_faction_from_human_type(0x20), ENTITY_FACTION_5);
        assert_eq!(
            entity_faction_from_human_type(0x40),
            ENTITY_FACTION_ARMED_DRIVER
        );
        assert_eq!(entity_faction_from_human_type(0x80), ENTITY_FACTION_DEFAULT);
        for unknown in [0, 1, 3, 5, 0x100, u32::MAX] {
            assert_eq!(
                entity_faction_from_human_type(unknown),
                ENTITY_FACTION_DEFAULT
            );
        }
    }

    #[test]
    // GAME 0x506340 ai_vis_logs::Init.
    fn vis_logs_init_populates_all_eight_entries_with_666_and_bone_5() {
        let owner = ActorReferenceId::from_existing(7);
        let mut vis = AiVisLogs {
            tick_time: 999,
            corpse_time: 888,
            locked_entry: 3,
            ..AiVisLogs::default()
        };
        vis.entries[2].actor = Some(ActorReferenceId::from_existing(99));
        vis.init(Some(owner));

        assert_eq!(vis.owner, Some(owner));
        assert_eq!(vis.locked_entry, 666);
        assert_eq!(vis.tick_time, 0);
        assert_eq!(vis.corpse_time, 0);
        for entry in &vis.entries {
            assert_eq!(entry.next_time, 0);
            assert_eq!(entry.distance, 666.0);
            assert_eq!(entry.visible_bits, 0);
            assert_eq!(entry.bone, 5);
            assert_eq!(entry.actor, None);
        }
    }

    #[test]
    // GAME 0x505d20 ai_sensors::Init & 0x505dc0 ai_sensors::Destroy.
    fn sensors_init_and_destroy_clear_contacts_and_release_blobs() {
        let owner = ActorReferenceId::from_existing(11);
        let mut sensors = AiSensors::default();
        sensors.init(Some(owner));
        assert_eq!(sensors.owner, Some(owner));
        assert!(!sensors.has_live_blobs());

        sensors.visual[0].state = 2;
        sensors.visual[0].actor = Some(ActorReferenceId::from_existing(2));
        sensors.sound[1].id = 2;
        sensors.smell[3].state = 1;
        sensors.smell[3].blob = Some(Box::new(AiBlob::default()));
        sensors.visual_max = 1.0;
        sensors.smell_max_i = 3;
        assert!(sensors.has_live_blobs());

        sensors.destroy();
        // Destroy preserves owner while dropping blobs and clearing slots/extrema.
        assert_eq!(sensors.owner, Some(owner));
        assert!(!sensors.has_live_blobs());
        assert_eq!(sensors.visual[0].actor, None);
        assert_eq!(sensors.visual[0].state, 0);
        assert_eq!(sensors.sound[1].id, 0);
        assert_eq!(sensors.smell[3].state, 0);
        assert_eq!(sensors.visual_max, 0.0);
        assert_eq!(sensors.smell_max_i, 0);
    }

    #[test]
    // GAME 0x527bf0 ai_character::Init & 0x4f6ac0 ai_logs::Init.
    fn character_and_logs_init_zero_all_fields() {
        let owner = ActorReferenceId::from_existing(13);
        let mut ch = AiCharacter {
            unknown_0: 5,
            intelligence_bonus: 1.0,
            morale_bonus: 2.0,
            unknown_c: 6,
            aggresivity_bonus: 3.0,
            sight_bonus: 4.0,
            hearing_bonus: 5.0,
            unknown_1c: 7,
            unknown_20: 8,
            owner: None,
        };
        ch.init(Some(owner));
        assert_eq!(ch.owner, Some(owner));
        assert_eq!(ch.unknown_0, 0);
        assert_eq!(ch.intelligence_bonus, 0.0);
        assert_eq!(ch.morale_bonus, 0.0);
        assert_eq!(ch.aggresivity_bonus, 0.0);
        assert_eq!(ch.sight_bonus, 0.0);
        assert_eq!(ch.hearing_bonus, 0.0);

        let mut logs = AiLogs {
            unknown_0: [0xaa; 0x20],
            logs: vec![AiCharacterLog::default()],
            owner: None,
        };
        logs.init(Some(owner));
        assert_eq!(logs.owner, Some(owner));
        assert!(logs.logs.is_empty());
        assert_eq!(logs.unknown_0, [0; 0x20]);
    }

    #[test]
    // GAME 0x524650 ai_action_manager::Clear(reset_uid) & 0x51afc0 ai_modifier::Tick.
    fn action_manager_clear_respects_reset_uid_and_modifier_ticks() {
        let mut mgr = AiActionManager::default();
        assert_eq!(mgr.gen_uid(), 1);
        assert_eq!(mgr.gen_uid(), 2);
        mgr.jobs.push(AiActionRecord {
            action_type: 1,
            uid: 1,
            parent_uid: 0,
            flags: 0,
            officer_order: OfficerOrder::None,
        });
        mgr.idles.push(AiActionRecord::default());
        mgr.modifiers.push(AiActionRecord::default());

        mgr.clear(false);
        assert!(mgr.is_empty());
        assert_eq!(mgr.uid, 2);

        mgr.clear(true);
        assert_eq!(mgr.uid, 0);

        let mut m = AiModifier::default();
        assert_eq!((m.value, m.rate, m.time), (1.0, 0.0, 0));
        m.value = 2.0;
        m.rate = -0.1;
        m.time = 10;
        m.tick(4);
        assert_eq!(m.time, 6);
        assert!((m.value - 1.6).abs() < 1e-6);
        m.tick(100);
        assert_eq!(m.time, 0);
        assert!((m.value - 1.0).abs() < 1e-6);
    }

    #[test]
    // GAME 0x52ea10 ai_fight_modes::Init, 0x52ebc0 Invalidate, 0x52eb50 Destroy.
    fn fight_modes_init_sets_exact_weights_and_corner_box_and_destroy_frees_it() {
        let owner = ActorReferenceId::from_existing(21);
        let mut fm = AiFightModes::default();
        fm.init(Some(owner));
        assert_eq!(fm.owner, Some(owner));
        assert_eq!(fm.mode, FIGHTMODE_NONE);
        assert_eq!(fm.prev_mode, FIGHTMODE_NONE);
        assert_eq!(fm.cycle, FIGHTMODE_NONE);
        assert_eq!(fm.next_time, 0);
        assert_eq!(fm.enemy, None);

        for (i, (mode, &expected_weight)) in
            fm.modes.iter().zip(FIGHT_MODE_WEIGHTS.iter()).enumerate()
        {
            assert_eq!(mode.weight, expected_weight);
            assert_eq!(mode.priority, 1.0);
            assert_eq!(mode.score, 0.0);
            assert_eq!(mode.hit_stat, 0.0);
            assert_eq!(mode.corner_info.is_some(), i == FIGHTMODE_CORNER as usize);
        }
        assert!(fm.has_corner_hide_info());

        fm.invalidate();
        for mode in &fm.modes {
            assert_eq!(mode.priority, 0.0);
        }

        fm.destroy();
        assert!(!fm.has_corner_hide_info());
    }

    #[test]
    // GAME 0x52f600 ai_talkman::Init & 0x52fe30 ai_ghost::Init.
    fn talkman_and_ghost_init_match_native_defaults() {
        let owner = ActorReferenceId::from_existing(22);
        let mut enabled_byte = 0u8;
        let mut talkman = AiTalkman::default();
        talkman.slots[0].last_sound = 77;
        talkman.slots[0].probability = 15;
        talkman.init(Some(owner), &mut enabled_byte);

        assert_eq!(enabled_byte, 1);
        assert_eq!(talkman.owner, Some(owner));
        assert_eq!(talkman.slots[0].last_sound, 77);
        for slot in &talkman.slots {
            assert_eq!(slot.flags, 0);
            assert_eq!(slot.probability, 100);
            assert_eq!(slot.delay, 0);
            assert_eq!(slot.next_time, 0);
        }

        let mut ghost = AiGhost {
            actors: vec![AiGhostActor::default()],
            changed: true,
        };
        ghost.init();
        assert!(!ghost.changed);
        assert!(ghost.actors.is_empty());
        ghost.reset();
        assert!(ghost.changed);
    }

    #[test]
    // GAME 0x5074d0 C_entity::GameInit steps 3-24 & 0x507d30 GameDone steps 1-4.
    fn entity_game_init_tail_and_game_done_head_preserve_single_source_of_truth() {
        let mut entity = EntityState::construct(entity_seed());
        assert!(!entity.holds_game_init_state());

        let actor = ActorReferenceId::from_existing(55);
        let mut rnd_calls = Vec::new();
        let mut rnd = |range: u32| -> u32 {
            rnd_calls.push(range);
            match range {
                2000 => 321,
                1000 => 456,
                _ => 0,
            }
        };

        let report = entity.apply_game_init_tail(
            EntityGameInitTailInput {
                actor,
                human_type: HUMAN_TYPE_MAFIA,
                frame_dir: [0.0, 0.0, -1.0],
                game_time: 10_000,
                use_ab_param: Some(2014),
                has_hit_from_player: true,
                neck_frame: Some(FrameKey(88)),
            },
            &mut rnd,
        );

        assert_eq!(rnd_calls, vec![2000, 1000]);
        assert_eq!(
            report,
            EntityGameInitReport {
                faction: ENTITY_FACTION_MAFIOSO,
                use_ab_param: Some(2014),
                has_hit_from_player: true,
                neck_found: true,
                burst_end_time: 10_000 + 2000 + 321,
                pause_end_time: 10_000 + 2000 + 321 + 1000 + 456,
                party_time: 10_000,
                corner_hide_allocated: true,
            }
        );

        // Single source of truth in EntityProcessState!
        let proc_state = entity.process_state();
        assert_eq!(proc_state.process_flags, ESCRIPTF_STOPPED);
        assert_eq!(proc_state.visibility_bits, ENTITYF_NORETURNFROMPANIC);
        assert_eq!(proc_state.shut_up, 1);
        assert_eq!(entity.script_flags(), ESCRIPTF_STOPPED);
        assert_eq!(entity.ai_flags(), ENTITYF_NORETURNFROMPANIC);
        assert!(entity.talkman_enabled());

        // Core AI fields populated by steps 3-24.
        let gi = entity.game_init_state();
        assert!(gi.game_init_entered);
        assert_eq!(gi.faction, ENTITY_FACTION_MAFIOSO);
        assert_eq!(gi.look_pos, [0.0, 0.0, -1.0]);
        assert_eq!(gi.walk_dir, [0.0; 3]);
        assert_eq!(gi.walk_target, [0.0; 3]);
        assert_eq!(gi.ai_state, ENTITY_STATE_SCRIPT);
        assert_eq!(gi.ai_substate, ENTITY_SUB_SCRIPT);
        assert_eq!(gi.locked_state, ENTITY_STATE_NONE);
        assert_eq!(gi.locked_substate, 0);
        assert_eq!(gi.neck, Some(FrameKey(88)));
        assert_eq!(gi.burst_duration, 2000);
        assert_eq!(gi.burst_duration_range, 2000);
        assert_eq!(gi.pause_duration, 1000);
        assert_eq!(gi.pause_duration_range, 1000);
        assert_eq!(gi.burst_end_time, 12_321);
        assert_eq!(gi.pause_end_time, 13_777);
        assert_eq!(gi.anger_scale, AiModifier::default());
        assert_eq!(gi.fear_scale, AiModifier::default());
        assert_eq!(gi.ohrozeni_scale, AiModifier::default());
        assert_eq!(gi.group_id, 0);
        assert_eq!(gi.party_target, None);
        assert_eq!(gi.party_time, 10_000);
        assert_eq!(gi.beware_time, 0);
        assert_eq!(gi.flee_from, None);
        assert_eq!(gi.fight_target, None);
        assert!(entity.holds_game_init_state());

        // Mutate live resources and run GameDone head (steps 1-4).
        let gi_mut = entity.game_init_state_mut();
        let uid = gi_mut.action_manager.gen_uid();
        gi_mut.action_manager.jobs.push(AiActionRecord {
            action_type: 1,
            uid,
            parent_uid: 0,
            flags: 0,
            officer_order: OfficerOrder::None,
        });
        gi_mut.blocked_cons.push(AiBlockedCon {
            node: 1,
            conn: 2,
            until: 500,
        });
        gi_mut.sensors.smell[0].blob = Some(Box::new(AiBlob::default()));

        entity.apply_game_done_head();
        let gi = entity.game_init_state();
        assert!(!gi.game_init_entered);
        assert!(gi.action_manager.is_empty());
        assert_eq!(gi.action_manager.uid, uid); // GameDone passes reset_uid = false!
        assert!(gi.blocked_cons.is_empty());
        assert!(!gi.fight_modes.has_corner_hide_info());
        assert!(!gi.sensors.has_live_blobs());
        assert_eq!(gi.neck, None);
        assert!(!entity.holds_game_init_state());
    }
}
