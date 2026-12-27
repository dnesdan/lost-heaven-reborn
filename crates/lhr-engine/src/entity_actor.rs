//! C_entity secondary C_program and constructor-empty resource ownership.
//! Game08398317... ctor5071a0, destructor507310, Init507470, LoadData507e20.
//! PS2 names corroborate character-log/substate-lock and unsigned collections;
//! member names here are descriptive, not original layout/member assertions.
#![forbid(unsafe_code)]

#[path = "entity_game_init.rs"]
pub mod game_init;

use crate::human_actor::{EmptyHumanCollection, HumanSeed};
use crate::original_program::{CProgram, ProgramSeed};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntitySeed {
    pub human: HumanSeed,
    pub program: ProgramSeed,
    pub allocator_tag_a: u8,
    pub allocator_tag_b: u8,
    pub untouched_word: u32,
    pub untouched_padding: [u8; 3],
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityResourceSlot {
    Last,
    Auxiliary,
    ThirdUnsigned,
    SecondUnsigned,
    FirstUnsigned,
    SubstateLocks,
    CharacterLogs,
}
#[derive(Debug)]
pub struct EntityState {
    pub(crate) program: Option<CProgram>,
    character_logs: EmptyHumanCollection,
    substate_locks: EmptyHumanCollection,
    unsigned: [EmptyHumanCollection; 3],
    auxiliary: EmptyHumanCollection,
    last: EmptyHumanCollection,
    constructor_words: [u32; 8],
    untouched_word: u32,
    constructor_byte: u8,
    untouched_padding: [u8; 3],
    process: EntityProcessState,
    game_init: game_init::EntityGameInitState,
}
/// Live C_entity Process scratch mirrored from the native per-actor words.
/// The authoritative owner is the actor: programs only borrow this through
/// the lookup backend, and every value round-trips back after each command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityProcessState {
    /// C_entity +0x46c low protocol word: 0x10/0x20 wait protocol, 0x200/0x2000
    /// advance protocol, 0x8000 naprdelivaute, 0x10000 followplayer, higher
    /// event bits owned by future commands.
    pub process_flags: u32,
    /// C_entity +0x4b4 word: bit 1 is the VIDIM blind flag.
    pub visibility_bits: u32,
    /// C_entity +0x630 byte: SHUT_UP stores 1 for a decoded 0, else 0.
    pub shut_up: u8,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EntityCallback {
    EventBegin,
    EventEnd,
}

impl EntityProcessState {
    /// C_entity::CallBack, Game.exe RVA 0x124070. See mafia-re 2a0d9f5
    /// game/ai/jp_ai_entity.cpp:12008-12019 and game/mission/C_program.h:687-691.
    pub(crate) fn call_back(&mut self, action: EntityCallback) {
        use crate::ai_entity_core::{ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_STATE};
        match action {
            EntityCallback::EventBegin => self.process_flags |= ESCRIPTF_JOB_DONE,
            EntityCallback::EventEnd => self.process_flags &= !ESCRIPTF_JOB_STATE,
        }
    }
}

impl EntityState {
    pub(crate) fn construct(seed: EntitySeed) -> Self {
        let mut program = CProgram::construct(seed.program);
        program.set_entity_vtable();
        Self {
            program: Some(program),
            character_logs: EmptyHumanCollection::construct(seed.allocator_tag_a),
            substate_locks: EmptyHumanCollection::construct(seed.allocator_tag_a),
            unsigned: [
                EmptyHumanCollection::construct(seed.allocator_tag_a),
                EmptyHumanCollection::construct(seed.allocator_tag_a),
                EmptyHumanCollection::construct(seed.allocator_tag_b),
            ],
            auxiliary: EmptyHumanCollection::construct(seed.allocator_tag_b),
            last: EmptyHumanCollection::construct(seed.allocator_tag_b),
            constructor_words: [0; 8],
            untouched_word: seed.untouched_word,
            constructor_byte: 0,
            untouched_padding: seed.untouched_padding,
            process: EntityProcessState::default(),
            game_init: game_init::EntityGameInitState::default(),
        }
    }
    pub fn process_state(&self) -> EntityProcessState {
        self.process
    }
    /// SetEvent changes the entity's flags before pushing the return command.
    /// During its own dispatch the caller already holds the program half.
    pub(crate) fn program_and_process_mut(
        &mut self,
    ) -> (Option<&mut CProgram>, &mut EntityProcessState) {
        (self.program.as_mut(), &mut self.process)
    }
    pub(crate) fn store_process_state(&mut self, state: &EntityProcessState) {
        self.process = *state;
    }

    /// Only a job actually admitted by this command can hold an event.
    /// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:9871-9905,10144-10159,
    /// 10375-10399,10572-10588,10729-10744.
    pub(crate) fn bind_event_job(&mut self, job: game_init::ScriptActionJob) {
        use crate::ai_entity_core::{ESCRIPTF_JOB_DONE, ESCRIPTF_JOB_DONE2};
        use crate::original_program::ScriptEntityAction as Action;
        if self.process.process_flags & ESCRIPTF_JOB_DONE == 0
            || !matches!(
                job.action,
                Action::Move { .. }
                    | Action::ApproachCar { .. }
                    | Action::Follow { .. }
                    | Action::Fire { .. }
                    | Action::RunAway { .. }
            )
        {
            return;
        }
        self.game_init.action_manager.event_job = Some(job.key());
        self.game_init.command_state = 1;
        self.process.process_flags &= !ESCRIPTF_JOB_DONE2;
    }

    /// Consume the AI return once. JOB_DONE itself belongs to EventEnd.
    /// Game.exe RVAs 0x11ff37-0x11ff5a,0x12314e-0x12317b (REA ev_de8ea02106).
    pub(crate) fn poll_event_job(
        &mut self,
        pc: u32,
    ) -> Result<crate::original_program::ScriptJobPoll, &'static str> {
        use crate::ai_entity_core::{ESCRIPTF_JOB_DONE2, ESCRIPTF_JOB_RUNNING};
        use crate::original_program::ScriptJobPoll;
        let manager = &mut self.game_init.action_manager;
        let Some(key) = manager.event_job else {
            return Ok(ScriptJobPoll::Issue);
        };
        if key.program_counter != pc || self.game_init.command_state != 1 {
            return Err("event job lost its issuing command");
        }
        match manager.script_job {
            Some(job) if job.key() == key => return Ok(ScriptJobPoll::Pending),
            None if self.process.process_flags & ESCRIPTF_JOB_DONE2 != 0 => {}
            _ => return Err("event job lost its AI owner"),
        }
        self.process.process_flags &= !(ESCRIPTF_JOB_DONE2 | ESCRIPTF_JOB_RUNNING);
        self.game_init.command_state = 0;
        manager.event_job = None;
        Ok(ScriptJobPoll::Complete)
    }

    /// Single-source-of-truth `C_entity::script_flags` (`+0xf08`, `process.process_flags`).
    pub fn script_flags(&self) -> u32 {
        self.process.process_flags
    }
    /// Single-source-of-truth `C_entity::ai_flags` (`+0xf50`, `process.visibility_bits`).
    pub fn ai_flags(&self) -> u32 {
        self.process.visibility_bits
    }
    /// Single-source-of-truth `C_entity::talkman.enabled` (`+0x10cc`, `process.shut_up != 0`).
    pub fn talkman_enabled(&self) -> bool {
        self.process.shut_up != 0
    }
    /// The script getter removes a block level. Scheduling checks the raw
    /// owner instead (mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:1175-1179).
    /// Game.exe 08398317 RVAs 0x108347 / 0x108351 branch unsigned to the
    /// return at 0x10a1ed (REA ev_74714db0f9, ev_c7453193c1, ev_14ee1ed93f).
    pub fn is_ai_blocked(&self) -> bool {
        self.game_init.ai_state >= crate::ai_entity_core::ENTITY_STATE_BLOCKED
    }
    // mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:16962-16991. GAME
    // RVAs 0x12ff59 / 0x12ffe9 use a 32-bit add and unsigned comparison.
    pub(crate) fn block_ai(&mut self) {
        self.game_init.ai_state = self
            .game_init
            .ai_state
            .wrapping_add(crate::ai_entity_core::ENTITY_STATE_BLOCKED);
    }
    pub(crate) fn unblock_ai(&mut self) {
        if self.is_ai_blocked() {
            self.game_init.ai_state -= crate::ai_entity_core::ENTITY_STATE_BLOCKED;
        }
    }
    pub(crate) fn set_hidden_by_block(&mut self, hidden: bool) {
        if hidden {
            self.process.process_flags |= crate::ai_entity_core::ESCRIPTF_HIDDEN;
        } else {
            self.process.process_flags &= !crate::ai_entity_core::ESCRIPTF_HIDDEN;
        }
    }
    pub fn game_init_state(&self) -> &game_init::EntityGameInitState {
        &self.game_init
    }
    pub fn game_init_state_mut(&mut self) -> &mut game_init::EntityGameInitState {
        &mut self.game_init
    }
    /// Whether this entity currently holds any live `GameInit` runtime resources
    /// that `GameDone` must tear down before actor destruction.
    pub fn holds_game_init_state(&self) -> bool {
        self.game_init.game_init_entered
            || self.game_init.neck.is_some()
            || self.game_init.fight_modes.has_corner_hide_info()
            || self.game_init.sensors.has_live_blobs()
            || !self.game_init.action_manager.is_empty()
            || !self.game_init.blocked_cons.is_empty()
    }
    /// Steps 3–24 of `C_entity::GameInit` (GAME `0x5074d0`, mafia-re `c894500`
    /// `game/ai/jp_ai_entity.cpp:865-961`).
    ///
    /// Runs after the caller has completed `C_human::GameInit` (step 1) and
    /// `C_program::Init` (step 2). Calls `rnd(2000)` then `rnd(1000)` in exact
    /// native order for weapon burst/pause deadlines, writes `script_flags`,
    /// `ai_flags`, and `talkman.enabled` into `self.process` as the single
    /// source of truth, and returns [`game_init::EntityGameInitReport`] carrying
    /// `use_ab_param` and `has_hit_from_player` so the session caller can
    /// register the using-object and apply the `HumanState` effects
    /// (`HUMANF_EVENT_HIT_FROM_PLAYER`, `pose_null_rotate`,
    /// `set_can_have_big_weapon_true`, `empty_ghost_colls`).
    pub fn apply_game_init_tail(
        &mut self,
        input: game_init::EntityGameInitTailInput,
        rnd: &mut dyn FnMut(u32) -> u32,
    ) -> game_init::EntityGameInitReport {
        let owner = Some(input.actor);

        // Step 3: faction from human_type (jump table 0x507aa4 / 0x507ac4).
        let faction = game_init::entity_faction_from_human_type(input.human_type);
        self.game_init.faction = faction;

        // Steps 4–8: logs, vis_logs, sensors, character, logs.Init.
        self.game_init.logs.clear();
        self.game_init.vis_logs.init(owner);
        self.game_init.sensors.init(owner);
        self.game_init.character.init(owner);
        self.game_init.logs.init(owner);

        // Step 9: script/AI state defaults (single source of truth in self.process).
        self.game_init.walk_dir = [0.0; 3];
        self.process.process_flags = game_init::ESCRIPTF_STOPPED;
        self.game_init.command_state = 0;
        self.game_init.script_walking = 0;
        self.game_init.walk_retry_time = 0;
        self.game_init.walk_target = [0.0; 3];
        self.game_init.used_railway = None;
        self.game_init.ai_state = game_init::ENTITY_STATE_SCRIPT;
        self.game_init.ai_substate = game_init::ENTITY_SUB_SCRIPT;
        self.game_init.ai_state_flags = 0;
        self.process.visibility_bits = game_init::ENTITYF_NORETURNFROMPANIC;
        self.game_init.police_action_id = 0;
        self.game_init.ai_state_priority = 0.0;
        self.game_init.ai_state_param = 0.0;
        self.game_init.path_active = false;
        self.game_init.look_pos = input.frame_dir;

        // Step 10: action_manager.Clear(true).
        self.game_init.action_manager.clear(true);
        self.game_init.script_passenger = None;
        self.game_init.script_speech = None;

        // Steps 11–12: EVENT_USE_AB & EVENT_HIT_FROM_PLAYER reported for caller.
        // Step 13: "Neck" (fallback "neck") frame handle.
        self.game_init.neck = input.neck_frame;

        // Step 14: Event(this, ENTITY_EVENT_INIT, NULL) is a native no-op.
        // Step 15–16: action_flags & fight_modes.Init(this).
        self.game_init.action_flags = 0;
        self.game_init.fight_modes.init(owner);

        // Step 17: weapon AI state.
        self.game_init.weapon_ready = 0.0;
        self.game_init.weapon_armed = false;
        self.game_init.weapon_state = 0;
        self.game_init.weapon_check = 0;

        // Step 18: burst/pause timing (rnd(2000) then rnd(1000)).
        self.game_init.burst_duration = game_init::ENTITY_BURST_DURATION_MS;
        self.game_init.pause_duration_range = game_init::ENTITY_PAUSE_DURATION_RANGE_MS;
        self.game_init.pause_duration = game_init::ENTITY_PAUSE_DURATION_MS;
        self.game_init.burst_duration_range = game_init::ENTITY_BURST_DURATION_RANGE_MS;
        let burst_end = rnd(self.game_init.burst_duration_range as u32)
            .wrapping_add(input.game_time)
            .wrapping_add(self.game_init.burst_duration as u32);
        let pause_end = rnd(self.game_init.pause_duration_range as u32)
            .wrapping_add(burst_end)
            .wrapping_add(self.game_init.pause_duration as u32);
        self.game_init.burst_end_time = burst_end;
        self.game_init.pause_end_time = pause_end;

        // Step 19: substate locks.
        self.game_init.locked_state = game_init::ENTITY_STATE_NONE;
        self.game_init.locked_substate = 0;
        self.game_init.substate_locks.clear();
        self.substate_locks.clear();

        // Step 20: attitude scale modifiers.
        self.game_init.anger_scale.init();
        self.game_init.fear_scale.init();
        self.game_init.ohrozeni_scale.init();

        // Step 21: talkman.Init(this) sets self.process.shut_up = 1.
        self.game_init
            .talkman
            .init(owner, &mut self.process.shut_up);

        // Step 22: PoseNullRotate + inventory.SetCanHaveBigWeapon(true, NULL)
        // are applied on the paired HumanState by the session caller.
        // Step 23: group/party state.
        self.game_init.group_id = 0;
        self.game_init.party_target = None;
        self.game_init.party_time = input.game_time;

        // Step 24: ghost.Init() + beware/flee/fight_target.
        self.game_init.ghost.init();
        self.game_init.beware_time = 0;
        self.game_init.flee_from = None;
        self.game_init.fight_target = None;
        self.game_init.game_init_entered = true;

        game_init::EntityGameInitReport {
            faction,
            use_ab_param: input.use_ab_param,
            has_hit_from_player: input.has_hit_from_player,
            neck_found: self.game_init.neck.is_some(),
            burst_end_time: burst_end,
            pause_end_time: pause_end,
            party_time: input.game_time,
            corner_hide_allocated: self.game_init.fight_modes.has_corner_hide_info(),
        }
    }
    /// Steps 1–4 of `C_entity::GameDone` (GAME `0x507d30`, mafia-re `c894500`
    /// `game/ai/jp_ai_entity.cpp:1016-1025`): clears `action_manager` with
    /// `reset_uid = false`, clears `blocked_cons`, destroys `fight_modes`
    /// (freeing `modes[2].corner_info`), and destroys `sensors` (freeing smell
    /// blobs). Callers then run `C_human::GameDone`, `C_program::Done`, and
    /// `UsingObjects::del_object`.
    pub fn apply_game_done_head(&mut self) {
        self.game_init.action_manager.clear(false);
        self.game_init.script_passenger = None;
        self.game_init.script_speech = None;
        self.game_init.blocked_cons.clear();
        self.game_init.fight_modes.destroy();
        self.game_init.sensors.destroy();
        self.game_init.neck = None;
        self.game_init.game_init_entered = false;
    }
    pub fn program(&self) -> Option<&CProgram> {
        self.program.as_ref()
    }
    pub fn constructor_words(&self) -> &[u32; 8] {
        &self.constructor_words
    }
    pub fn untouched_word(&self) -> u32 {
        self.untouched_word
    }
    pub fn constructor_byte(&self) -> u8 {
        self.constructor_byte
    }
    pub fn untouched_padding(&self) -> &[u8; 3] {
        &self.untouched_padding
    }
    fn resource(&self, slot: EntityResourceSlot) -> &EmptyHumanCollection {
        match slot {
            EntityResourceSlot::Last => &self.last,
            EntityResourceSlot::Auxiliary => &self.auxiliary,
            EntityResourceSlot::ThirdUnsigned => &self.unsigned[2],
            EntityResourceSlot::SecondUnsigned => &self.unsigned[1],
            EntityResourceSlot::FirstUnsigned => &self.unsigned[0],
            EntityResourceSlot::SubstateLocks => &self.substate_locks,
            EntityResourceSlot::CharacterLogs => &self.character_logs,
        }
    }
    pub fn allocator_tag(&self, slot: EntityResourceSlot) -> u8 {
        self.resource(slot).allocator_tag
    }
    pub fn collection_is_empty(&self, slot: EntityResourceSlot) -> bool {
        self.resource(slot).is_empty()
    }
    pub(crate) fn clear_resource(&mut self, slot: EntityResourceSlot) {
        match slot {
            EntityResourceSlot::Last => self.last.clear(),
            EntityResourceSlot::Auxiliary => self.auxiliary.clear(),
            EntityResourceSlot::ThirdUnsigned => self.unsigned[2].clear(),
            EntityResourceSlot::SecondUnsigned => self.unsigned[1].clear(),
            EntityResourceSlot::FirstUnsigned => self.unsigned[0].clear(),
            EntityResourceSlot::SubstateLocks => self.substate_locks.clear(),
            EntityResourceSlot::CharacterLogs => self.character_logs.clear(),
        }
    }
}
