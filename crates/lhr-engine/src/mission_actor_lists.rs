//! Small C_mission actor/animg-model list operations and C_game startup/tick
//! slices, ported from mafia-re pin 113b5b6 (`game/mission/Mission.cpp` and
//! `game/mission/game.cpp`).
//!
//! Game.exe SHA-256
//! `08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`;
//! RVAs below are Game base-relative (`VA - 0x400000`). Native actor release
//! counting, frame-detach plumbing (`GetFrameActor`/`SetFrameActor`), device,
//! scene and program owners stay with their callers and are DEFERRED with
//! explicit markers; list order and traversal direction are preserved exactly.
#![forbid(unsafe_code)]

/// Opaque actor handle. Native `C_actor*` identity is the caller's concern.
pub type ActorId = u32;
/// Opaque model handle. Native `I3D_model*` identity is the caller's concern.
pub type ModelId = u32;
/// Opaque frame handle. Native `I3D_frame*` identity is the caller's concern.
pub type FrameId = u32;

/// Entry of `C_mission::anim_models` (mafia-re `game/mission/Mission.h`).
/// Only the compared `model` member and the `game_model` flag participate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AnimModel {
    pub model: ModelId,
    pub game_model: bool,
}

/// FUNCTION: GAME RVA 0x13efb0, VA 0x53efb0 (`Mission.cpp:66-69`,
/// `operator<(const C_str&, const C_str&)`).
/// Unsigned-byte `strcmp` ordering: true when `left` sorts before `right`.
/// Slice ends stand in for the NUL terminator of the native `C_str` buffer.
pub fn c_str_less(left: &[u8], right: &[u8]) -> bool {
    let mut index = 0;
    loop {
        let a = if index < left.len() { left[index] } else { 0 };
        let b = if index < right.len() { right[index] } else { 0 };
        if a != b {
            return a < b;
        }
        if a == 0 {
            return false;
        }
        index += 1;
    }
}

/// FUNCTION: GAME RVA 0x13f520, VA 0x53f520 (`Mission.cpp:161-174`,
/// `C_mission::AddAnimModel`).
/// Searched from the last entry; a duplicate model or a model without an
/// animation set is refused. Returns whether the entry was pushed.
pub fn add_anim_model(
    models: &mut Vec<AnimModel>,
    model: ModelId,
    has_animation_set: bool,
) -> bool {
    for index in (0..models.len()).rev() {
        if models[index].model == model {
            return false;
        }
    }
    if !has_animation_set {
        return false;
    }
    models.push(AnimModel {
        model,
        game_model: false,
    });
    true
}

/// FUNCTION: GAME RVA 0x13f710, VA 0x53f710 (`Mission.cpp:178-188`,
/// `C_mission::DelAnimModel`).
/// Searched from the last entry; the ordered `erase` keeps the survivors'
/// relative order. Returns whether an entry was removed.
pub fn del_anim_model(models: &mut Vec<AnimModel>, model: ModelId) -> bool {
    for index in (0..models.len()).rev() {
        if models[index].model == model {
            models.remove(index);
            return true;
        }
    }
    false
}

/// FUNCTION: GAME RVA 0x13f770, VA 0x53f770 (`Mission.cpp:192-204`,
/// `C_mission::ClearGameAnimModels`).
/// Flagged entries leave by moving the last one into their place
/// (`pop_back` tail), so the survivors' order is not preserved.
pub fn clear_game_anim_models(models: &mut Vec<AnimModel>) {
    let mut index = 0;
    while index < models.len() {
        if models[index].game_model {
            models.swap_remove(index);
        } else {
            index += 1;
        }
    }
}

/// Report of `add_actor`: each list admits the actor at most once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActorAddReport {
    pub actor_added: bool,
    pub not_me_added: bool,
}

/// FUNCTION: GAME RVA 0x13fea0, VA 0x53fea0 (`Mission.cpp:303-325`,
/// `C_mission::AddActor`).
/// Each list is searched from its last actor; `not_me` is only consulted
/// when `not_me_actor` is set.
pub fn add_actor(
    actors: &mut Vec<ActorId>,
    not_me_actors: &mut Vec<ActorId>,
    actor: ActorId,
    not_me_actor: bool,
) -> ActorAddReport {
    for index in (0..actors.len()).rev() {
        if actors[index] == actor {
            return ActorAddReport {
                actor_added: false,
                not_me_added: false,
            };
        }
    }
    actors.push(actor);
    if !not_me_actor {
        return ActorAddReport {
            actor_added: true,
            not_me_added: false,
        };
    }
    for index in (0..not_me_actors.len()).rev() {
        if not_me_actors[index] == actor {
            return ActorAddReport {
                actor_added: true,
                not_me_added: false,
            };
        }
    }
    not_me_actors.push(actor);
    ActorAddReport {
        actor_added: true,
        not_me_added: true,
    }
}

/// FUNCTION: GAME RVA 0x140080, VA 0x540080 (`Mission.cpp:329-351`,
/// `C_mission::UnloadActor`).
/// Ordered `erase` (one `break` per list) from both lists. Returns whether
/// the actor was a mission member; the `not_me_actors` removal is silent.
pub fn unload_actor(
    actors: &mut Vec<ActorId>,
    not_me_actors: &mut Vec<ActorId>,
    actor: ActorId,
) -> bool {
    let mut found = false;
    for index in (0..actors.len()).rev() {
        if actors[index] == actor {
            found = true;
            actors.remove(index);
            break;
        }
    }
    for index in (0..not_me_actors.len()).rev() {
        if not_me_actors[index] == actor {
            not_me_actors.remove(index);
            break;
        }
    }
    found
}

/// Outcome of `del_actor`. The frame is reported so the caller can run the
/// deferred `GetFrameActor`/`SetFrameActor` detach and the `Release`; neither
/// is performed here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DelActorOutcome {
    Removed { frame: Option<FrameId> },
    NotFound,
}

/// FUNCTION: GAME RVA 0x140130, VA 0x540130 (`Mission.cpp:355-385`,
/// `C_mission::DelActor`).
/// Searched from the last actor; the `not_me_actors` occurrence is erased
/// first (ordered, single `break`). The actor's own `Release` and the frame
/// detach stay with the caller (DEFERRED).
pub fn del_actor(
    actors: &mut Vec<ActorId>,
    not_me_actors: &mut Vec<ActorId>,
    actor: ActorId,
    frame_of: impl Fn(ActorId) -> Option<FrameId>,
) -> DelActorOutcome {
    for index in (0..actors.len()).rev() {
        if actors[index] == actor {
            for other in (0..not_me_actors.len()).rev() {
                if not_me_actors[other] == actor {
                    not_me_actors.remove(other);
                    break;
                }
            }
            let frame = frame_of(actor);
            actors.remove(index);
            return DelActorOutcome::Removed { frame };
        }
    }
    DelActorOutcome::NotFound
}

/// FUNCTION: GAME RVA 0x140240, VA 0x540240 (`Mission.cpp:389-407`,
/// `C_mission::DelActors`).
/// Every actor leaves from the last one; both lists end up clear. Returns
/// the detached frames (only actors that report one) in native traversal
/// order so the caller can run the deferred detach and `Release` per actor.
pub fn del_actors(
    actors: &mut Vec<ActorId>,
    not_me_actors: &mut Vec<ActorId>,
    frame_of: impl Fn(ActorId) -> Option<FrameId>,
) -> Vec<FrameId> {
    let mut frames = Vec::new();
    for index in (0..actors.len()).rev() {
        if let Some(frame) = frame_of(actors[index]) {
            frames.push(frame);
        }
    }
    actors.clear();
    not_me_actors.clear();
    frames
}

/// FUNCTION: GAME RVA 0x140300, VA 0x540300 (`Mission.cpp:411-436`,
/// `C_mission::DelNotMeActors`).
/// Each `not_me_actors` entry (from the last one) is looked up from the
/// last actor and erased ordered on match. Returns the detached frames in
/// native traversal order; the `not_me_actors` list ends up clear while
/// unrelated actors stay. Detach and `Release` stay with the caller.
pub fn del_not_me_actors(
    actors: &mut Vec<ActorId>,
    not_me_actors: &mut Vec<ActorId>,
    frame_of: impl Fn(ActorId) -> Option<FrameId>,
) -> Vec<FrameId> {
    let mut frames = Vec::new();
    for index in (0..not_me_actors.len()).rev() {
        let actor = not_me_actors[index];
        for other in (0..actors.len()).rev() {
            if actors[other] == actor {
                if let Some(frame) = frame_of(actor) {
                    frames.push(frame);
                }
                actors.remove(other);
                break;
            }
        }
    }
    not_me_actors.clear();
    frames
}

/// FUNCTION: GAME RVA 0x140420, VA 0x540420 (`Mission.cpp:440-459`,
/// `C_mission::IsOwnActor`).
/// Each list is searched from its last actor: a member that is also listed
/// in `not_me_actors` is not owned.
pub fn is_own_actor(actors: &[ActorId], not_me_actors: &[ActorId], actor: ActorId) -> bool {
    for index in (0..actors.len()).rev() {
        if actors[index] == actor {
            for other in (0..not_me_actors.len()).rev() {
                if not_me_actors[other] == actor {
                    return false;
                }
            }
            return true;
        }
    }
    false
}

/// FUNCTION: GAME RVA 0x140490, VA 0x540490 (`Mission.cpp:463-473`,
/// `C_mission::FindActorByName`).
/// A null name finds nothing; otherwise the last actor whose frame name
/// compares equal (`strcmp`) wins. Frame-name lookup stays with the caller.
pub fn find_actor_by_name<'a>(
    actors: &[ActorId],
    name: Option<&'a str>,
    name_of: impl Fn(ActorId) -> Option<&'a str>,
) -> Option<ActorId> {
    let wanted = name?;
    for index in (0..actors.len()).rev() {
        let actor = actors[index];
        if name_of(actor).is_some_and(|candidate| candidate == wanted) {
            return Some(actor);
        }
    }
    None
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:124` at pin 113b5b6, `anim_models` at
/// +0x14): reads the staged animation-model count. The native size is read
/// inline at each loop bound (`Mission.cpp:163,180,193,564`) with no
/// dedicated getter, so no RVA is claimed.
pub fn anim_model_count(models: &[AnimModel]) -> usize {
    models.len()
}

/// Working name (no outline Game.exe entry is claimed; inline membership
/// test, mafia-re `game/mission/Mission.cpp:163-166,180-183` at pin 113b5b6,
/// `AddAnimModel`/`DelAnimModel` guards): reports whether the model is
/// staged. The native guards scan back to front and stop at the first match,
/// so this follows the same direction with no RVA claimed.
pub fn has_anim_model(models: &[AnimModel], model: ModelId) -> bool {
    for index in (0..models.len()).rev() {
        if models[index].model == model {
            return true;
        }
    }
    false
}

/// Working name (no outline Game.exe entry is claimed; inline flag count,
/// mafia-re `game/mission/Mission.cpp:192-204` at pin 113b5b6,
/// `ClearGameAnimModels` scan): counts staged entries flagged as game models.
/// The native clear scans forward testing `game_model`; only the count is
/// owned here, so no RVA is claimed.
pub fn count_game_anim_models(models: &[AnimModel]) -> usize {
    models.iter().filter(|entry| entry.game_model).count()
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:129` at pin 113b5b6, `actors` at +0x34):
/// reads the staged actor count. The native size is read inline at each loop
/// bound (`Mission.cpp:305,333,357,391,415,442,467`) with no dedicated
/// getter, so no RVA is claimed.
pub fn actor_count(actors: &[ActorId]) -> usize {
    actors.len()
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:132` at pin 113b5b6, `not_me_actors` at
/// +0x44): reads the staged not-me actor count. The native size is read
/// inline (`Mission.cpp:313,361,415,447`) with no dedicated getter, so no RVA
/// is claimed.
pub fn not_me_actor_count(not_me_actors: &[ActorId]) -> usize {
    not_me_actors.len()
}

/// Working name (no outline Game.exe entry is claimed; inline membership
/// test, mafia-re `game/mission/Mission.cpp:303-325` at pin 113b5b6,
/// `AddActor` guard): reports whether the actor is staged. The native guard
/// scans back to front, so this follows the same direction with no RVA
/// claimed.
pub fn has_actor(actors: &[ActorId], actor: ActorId) -> bool {
    for index in (0..actors.len()).rev() {
        if actors[index] == actor {
            return true;
        }
    }
    false
}

/// Working name (no outline Game.exe entry is claimed; inline membership
/// test, mafia-re `game/mission/Mission.cpp:303-325,355-385` at pin 113b5b6,
/// `AddActor`/`DelActor` not-me scans): reports whether the actor is staged
/// in the not-me list. The native scans run back to front, so this follows
/// the same direction with no RVA claimed.
pub fn has_not_me_actor(not_me_actors: &[ActorId], actor: ActorId) -> bool {
    for index in (0..not_me_actors.len()).rev() {
        if not_me_actors[index] == actor {
            return true;
        }
    }
    false
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:134` at pin 113b5b6, `programs` at
/// +0x54): reads the staged whole-game script count. The native size is read
/// inline at each loop bound (`Mission.cpp:479,487,496`) with no dedicated
/// getter, so no RVA is claimed.
pub fn program_count<P>(programs: &[P]) -> usize {
    programs.len()
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:153` at pin 113b5b6, `t_transparent` at
/// +0x80): reads the staged fade-object count. The native size is read
/// inline (`Mission.cpp:568,726`) with no dedicated getter, so no RVA is
/// claimed.
pub fn transparent_entry_count(entries: &[TransparentEntry]) -> usize {
    entries.len()
}

/// Working name (no outline Game.exe entry is claimed; inline membership
/// test, mafia-re `game/mission/Mission.cpp:1726-1730` at pin 113b5b6,
/// `FinishTimeTransparentObjects` scan): reports whether the object is staged
/// for fading. The native finish scan runs back to front, so this follows the
/// same direction with no RVA claimed.
pub fn has_transparent_object(entries: &[TransparentEntry], object: u32) -> bool {
    for index in (0..entries.len()).rev() {
        if entries[index].object == object {
            return true;
        }
    }
    false
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:156` at pin 113b5b6, `active_actors` at
/// +0xbc): reads the staged stay-in-game actor count. The native size is read
/// inline at each loop bound with no dedicated getter, so no RVA is claimed.
pub fn active_actor_count<P>(active_actors: &[P]) -> usize {
    active_actors.len()
}

/// Working name (no outline Game.exe entry is claimed; inline membership
/// test, mafia-re `game/mission/Mission.h:156` at pin 113b5b6,
/// `active_actors` at +0xbc, `StoreActiveActor`/`RemoveActiveActor` guards):
/// reports whether the actor stays staged in the game. The native guards scan
/// back to front, so this follows the same direction with no RVA claimed.
pub fn has_active_actor(active_actors: &[ActorId], actor: ActorId) -> bool {
    for index in (0..active_actors.len()).rev() {
        if active_actors[index] == actor {
            return true;
        }
    }
    false
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:155` at pin 113b5b6,
/// `frame_actor_buffer` at +0xac, `S_frame_actor_buffer` 0x10 bytes): reads
/// the staged kept-between-missions entry count. The native size is read
/// inline at each loop bound with no dedicated getter, so no RVA is claimed.
pub fn frame_actor_buffer_count<P>(entries: &[P]) -> usize {
    entries.len()
}

/// Working name (no outline Game.exe entry is claimed; inline size read,
/// mafia-re `game/mission/Mission.h:157` at pin 113b5b6,
/// `actor_sound_buffer` at +0xcc, `S_actor_sound_buffer` 0xc bytes): reads the
/// staged kept actor-sound count. The native size is read inline at each loop
/// bound with no dedicated getter, so no RVA is claimed.
pub fn actor_sound_buffer_count<P>(entries: &[P]) -> usize {
    entries.len()
}

/// Opaque effects-manager handle. Native `C_effects*` identity is the
/// caller's concern; `None` is the native NULL.
pub type EffectsHandle = u32;

/// FUNCTION: GAME RVA 0x7ae40, VA 0x47ae40 (mafia-re
/// `game/mission/Mission.h:224-228`, `C_mission::GetActors`): reads the
/// mission's actor list. The native body returns the owned vector reference;
/// only list membership participates here.
pub fn get_actors(actors: &[ActorId]) -> &[ActorId] {
    actors
}

/// FUNCTION: GAME RVA 0x7ae60, VA 0x47ae60 (mafia-re
/// `game/mission/Mission.h:234-238`, `C_mission::GetEffects`): reads the
/// staged effects-manager handle. The effects object stays with its owner
/// (DEFERRED); `None` is the native NULL.
pub fn get_effects(effects: Option<EffectsHandle>) -> Option<EffectsHandle> {
    effects
}

/// Opaque game-manager handle. Native `C_game*` identity is the caller's
/// concern; `None` is the native NULL.
pub type GameHandle = u32;

/// Working name (no outline RVA is claimed): reads the staged game-manager
/// handle (`C_mission::GetGame`, mafia-re `game/mission/Mission.h:230-233`
/// at pin 113b5b6). The header only notes the outline copy is "most likely"
/// the getter at 0x47ae50, which does not verify an entry, so no RVA is
/// claimed. The game object stays with its owner (DEFERRED).
pub fn get_game(game: Option<GameHandle>) -> Option<GameHandle> {
    game
}

/// Opaque scene handle. Native `I3D_scene*` identity is the caller's
/// concern; `None` is the native NULL.
pub type SceneHandle = u32;

/// Working name (no outline RVA is claimed): reads the staged scene handle
/// (`C_mission::GetScene`, mafia-re `game/mission/Mission.h:279-281` at pin
/// 113b5b6). The header carries no `FUNCTION` marker for it, so no outline
/// entry exists to claim. The scene stays with its owner (DEFERRED).
pub fn get_scene(scene: Option<SceneHandle>) -> Option<SceneHandle> {
    scene
}

/// FUNCTION: GAME RVA 0x140520, VA 0x540520 (mafia-re
/// `game/mission/Mission.cpp:476-481`, `C_mission::GlobalProgramGameInit`):
/// inits every staged whole-game script, from the last one to the first.
/// The program objects and their `Init` stay with the caller behind `init`.
pub fn global_program_game_init<P>(programs: &mut [P], mut init: impl FnMut(&mut P)) {
    for index in (0..programs.len()).rev() {
        init(&mut programs[index]);
    }
}

/// FUNCTION: GAME RVA 0x140550, VA 0x540550 (mafia-re
/// `game/mission/Mission.cpp:483-488`, `C_mission::GlobalProgramGameDone`):
/// runs `Done` on every staged whole-game script, from the last one to the
/// first. The program objects and their `Done` stay with the caller behind
/// `done`.
pub fn global_program_game_done<P>(programs: &mut [P], mut done: impl FnMut(&mut P)) {
    for index in (0..programs.len()).rev() {
        done(&mut programs[index]);
    }
}

/// Scalar actor-numbering counter behind `C_mission::last_actor_number`
/// (mafia-re `game/mission/Mission.h:119-121` at pin 113b5b6): the last
/// number `C_actor::Init` gave an actor, which `Open`
/// (`Mission.cpp:626`) clears. Only the clear and the read are owned here;
/// the numbering itself stays with the actor owner (DEFERRED).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MissionActorNumberState {
    last_actor_number: i32,
}

impl MissionActorNumberState {
    /// Working name (no outline RVA; inline store, mafia-re
    /// `game/mission/Mission.cpp:626`, `C_mission::Open`): clears the last
    /// actor number, as `Open` does before `Close`. No Game.exe function
    /// entry is claimed.
    pub fn reset_last_actor_number(&mut self) {
        self.last_actor_number = 0;
    }

    /// Working name (no outline RVA; counter read, mafia-re
    /// `game/mission/Mission.h:119-121`): reads the last number an actor
    /// was given. No Game.exe function entry is claimed.
    pub fn last_actor_number(&self) -> i32 {
        self.last_actor_number
    }

    /// Working name (no outline RVA; counter stage, mafia-re
    /// `game/mission/Mission.h:119-121` at pin 113b5b6,
    /// `C_mission::last_actor_number` at +0x8): stages the number
    /// `C_actor::Init` assigns. The numbering itself stays with the actor
    /// owner (DEFERRED); `Open` (`Mission.cpp:626`) only clears it via
    /// `reset_last_actor_number`. No dedicated mission setter exists, so no
    /// Game.exe function entry is claimed.
    pub fn set_last_actor_number(&mut self, value: i32) {
        self.last_actor_number = value;
    }

    /// Working name (no outline RVA; flag read, mafia-re
    /// `game/mission/Mission.h:119-121`): whether any actor number has been
    /// staged (nonzero). The native word is tested inline where the actor
    /// registry consumes it, with no dedicated flag getter, so no Game.exe
    /// function entry is claimed.
    pub fn has_last_actor_number(&self) -> bool {
        self.last_actor_number != 0
    }
}

/// Cutscene flag bits of `C_actor::act_flags` (mafia-re pin 113b5b6,
/// `game/actors/C_actor.h:81-90`).
pub const ACTF_CUTSCENE_PLAYED: i32 = 0x1;
pub const ACTF_CUTSCENE_RECORDED: i32 = 0x2;
pub const ACTF_CUTSCENE_PLAY: i32 = 0x4;
pub const ACTF_CUTSCENE_RECORD: i32 = 0x8;
pub const ACTF_CUTSCENE: i32 = 0x10;

/// FUNCTION: GAME RVA 0x1c27b0, VA 0x5c27b0 (mafia-re pin 113b5b6,
/// `game/mission/C_cutscene_records.cpp:122-133`,
/// `C_actor::SetCutsceneRecord`).
/// Asks for the recording unless the actor is recorded already, or takes both
/// the request and the recorded mark back. Only the flag word is owned here.
pub fn set_cutscene_record(flags: &mut i32, on: bool) {
    if on {
        if (*flags & ACTF_CUTSCENE_RECORDED) == 0 {
            *flags |= ACTF_CUTSCENE_RECORD;
        }
    } else {
        *flags &= !(ACTF_CUTSCENE_RECORD | ACTF_CUTSCENE_RECORDED);
    }
}

/// FUNCTION: GAME RVA 0x1c27d0, VA 0x5c27d0 (mafia-re pin 113b5b6,
/// `game/mission/C_cutscene_records.cpp:135-146`, `C_actor::SetCutscenePlay`).
/// Asks for the playing unless the actor is played already, or takes both
/// the request and the played mark back. Only the flag word is owned here.
pub fn set_cutscene_play(flags: &mut i32, on: bool) {
    if on {
        if (*flags & ACTF_CUTSCENE_PLAYED) == 0 {
            *flags |= ACTF_CUTSCENE_PLAY;
        }
    } else {
        *flags &= !(ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED);
    }
}

/// FUNCTION: GAME RVA 0x1c27f0, VA 0x5c27f0 (mafia-re pin 113b5b6,
/// `game/mission/C_cutscene_records.cpp:148-155`,
/// `C_actor::UpdateCutsceneFlags`).
/// Turns each asked request into its mark, in record then play order. Only
/// the flag word is owned here.
pub fn update_cutscene_flags(flags: &mut i32) {
    if (*flags & ACTF_CUTSCENE_RECORD) != 0 {
        *flags = *flags & !ACTF_CUTSCENE_RECORD | ACTF_CUTSCENE_RECORDED;
    }
    if (*flags & ACTF_CUTSCENE_PLAY) != 0 {
        *flags = *flags & !ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED;
    }
}

/// End-of-block marker of the cutscene record walks (mafia-re pin 113b5b6,
/// `game/mission/C_recorder.h:81`: `RECORDS_BLOCK_END 0xeeeeeeee`).
pub const RECORDS_BLOCK_END: i32 = 0xeeee_eeeeu32 as i32;

/// One staged cutscene record for the `C_actor::GetRecordsSize` walks
/// (mafia-re pin 113b5b6, `game/mission/C_recorder.h:83-87`:
/// `S_cutscene_record` with `time` at +0x0 and `type` at +0x4).
/// `size_bytes` is the `C_cutscene_records::record_sizes[type]` entry the
/// native walk adds per record; the table lookup itself is staged by the
/// caller (the records owner keeps the table), so the walks below only add
/// staged sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StagedCutsceneRecord {
    pub time: i32,
    pub size_bytes: u32,
}

/// FUNCTION: GAME RVA 0x1c2650, VA 0x5c2650 (mafia-re pin 113b5b6,
/// `game/mission/C_cutscene_records.cpp:43-55`,
/// `C_actor::GetBlockRecordsSize`).
/// Byte size of one record block up to the last key, the stop entry
/// included: walk while `time < last_key_time`, stop at the
/// `RECORDS_BLOCK_END` marker, then add the stop entry's size to the walked
/// bytes. The marker's staged `size_bytes` is the `record_sizes[]` word past
/// its time stamp (uninitialized block tail in the original; the caller
/// stages it, the raw-bytes owner stays DEFERRED). A block slice that ends
/// before any stop entry is a staged-model boundary (the native keeps
/// reading raw block memory); the walked bytes are returned.
pub fn block_records_size(block: &[StagedCutsceneRecord], last_key_time: i32) -> u32 {
    let mut bytes = 0u32;
    let mut index = 0usize;
    while index < block.len() && block[index].time < last_key_time {
        bytes += block[index].size_bytes;
        index += 1;
        if index < block.len() && block[index].time == RECORDS_BLOCK_END {
            break;
        }
    }
    if index < block.len() {
        bytes += block[index].size_bytes;
    }
    bytes
}

/// FUNCTION: GAME RVA 0x1c26a0, VA 0x5c26a0 (mafia-re pin 113b5b6,
/// `game/mission/C_cutscene_records.cpp:57-80`, `C_actor::GetRecordsSize`).
/// Byte size of the records up to the last key over all blocks: per block
/// walk while `time < last_key_time`; a `RECORDS_BLOCK_END` marker closes
/// the block without contributing (only the bytes walked so far count) and
/// the walk continues with the next block; the first entry whose time
/// equals the last key ends the walk with its size added. Empty input
/// reports zero (the native `!first_block` early return). A block slice
/// that ends before any stop entry is a staged-model boundary (see
/// [`block_records_size`]); the walked bytes are returned.
pub fn total_records_size(blocks: &[&[StagedCutsceneRecord]], last_key_time: i32) -> u32 {
    let mut total = 0u32;
    for block in blocks {
        let mut index = 0usize;
        while index < block.len() && block[index].time < last_key_time {
            total += block[index].size_bytes;
            index += 1;
            if index < block.len() && block[index].time == RECORDS_BLOCK_END {
                index = block.len();
            }
        }
        if index < block.len() && block[index].time == last_key_time {
            total += block[index].size_bytes;
            return total;
        }
    }
    total
}

/// Entry of `C_mission::t_transparent` (mafia-re `game/mission/Mission.h`).
/// Only the compared `time`/`fade_time` members and the object identity
/// participate; transparency application and release stay with the caller.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransparentEntry {
    pub object: u32,
    pub time: u32,
    pub fade_time: u32,
}

/// Per-object transparency effect the caller must apply for one tick step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransparentEffect {
    pub object: u32,
    pub alpha: f32,
    pub released: bool,
}

/// Subset of `C_mission::Tick`: GAME RVA 0x1407e0, VA 0x5407e0
/// (`Mission.cpp:568-583`, the `t_transparent` fade loop).
/// Time accumulates with `uint` wrapping; a finished object reports alpha
/// `1.0` with `released` set and leaves by swap-with-back plus `pop_back`,
/// while the survivors keep their relative scan order for this step.
/// A zero `fade_time` finishes immediately, so the division below never
/// divides by zero.
pub fn tick_transparent(entries: &mut Vec<TransparentEntry>, time: u32) -> Vec<TransparentEffect> {
    let mut effects = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        entries[index].time = entries[index].time.wrapping_add(time);
        if entries[index].time >= entries[index].fade_time {
            let object = entries[index].object;
            entries.swap_remove(index);
            effects.push(TransparentEffect {
                object,
                alpha: 1.0,
                released: true,
            });
        } else {
            let entry = entries[index];
            effects.push(TransparentEffect {
                object: entry.object,
                alpha: entry.time as f32 / entry.fade_time as f32,
                released: false,
            });
            index += 1;
        }
    }
    effects
}

/// Subset of `C_mission::Tick`: GAME RVA 0x1407e0, VA 0x5407e0
/// (`Mission.cpp:553-558`, the restore-volume head).
/// Consumes the pending restore when no frame has been skipped yet and
/// reports whether it fired; the device `SetVolume` stays with the sound
/// owner (DEFERRED).
pub fn tick_consume_restore_volume(restore: &mut bool, skip_frames: i32) -> bool {
    if *restore && skip_frames < 1 {
        *restore = false;
        true
    } else {
        false
    }
}

/// Classified act-state word for `change_act_state`.
/// Native values from mafia-re `game/actors/C_actor.h:61-63`:
/// `ACTSTATE_ACTIVE 0`, `ACTSTATE_INACTIVE 1`, `ACTSTATE_NONE 2`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActStateClass {
    Active,
    Inactive,
    None,
    Other(u32),
}

/// Live actor participant for `change_act_state`. Both words are reread
/// after every mutating `ChangeState`, as the original does.
pub trait ActStateParticipant {
    fn act_state(&self) -> ActStateClass;
    fn change_state(&mut self);
}

/// FUNCTION: GAME RVA 0x1a5070, VA 0x5a5070 (`game.cpp:1817-1847`,
/// `C_game::ChangeActState`).
/// Clears the pending flag, then moves every actor whose state left its
/// list's class to the other list (an actor that reached `None` leaves both
/// lists). Removals are swap-with-back plus `pop_back` with no index advance;
/// `ChangeState` side effects stay behind the trait (DEFERRED owner).
pub fn change_act_state<A: ActStateParticipant>(
    changed: &mut bool,
    active: &mut Vec<A>,
    inactive: &mut Vec<A>,
) {
    *changed = false;
    let mut index = 0;
    while index < active.len() {
        if active[index].act_state() != ActStateClass::Active {
            active[index].change_state();
            let keep = active[index].act_state() != ActStateClass::None;
            let actor = active.swap_remove(index);
            if keep {
                inactive.push(actor);
            }
        } else {
            index += 1;
        }
    }
    let mut index = 0;
    while index < inactive.len() {
        if inactive[index].act_state() != ActStateClass::Inactive {
            inactive[index].change_state();
            let keep = inactive[index].act_state() != ActStateClass::None;
            let actor = inactive.swap_remove(index);
            if keep {
                active.push(actor);
            }
        } else {
            index += 1;
        }
    }
}

/// Player-control sink for `update_controls_players`: classification stays
/// with the actor owner, the control refresh with the player owner.
pub trait PlayerControlsBackend<A> {
    fn is_player(&self, actor: &A) -> bool;
    fn update_controls(&mut self, actor: &A);
}

/// FUNCTION: GAME RVA 0x1a7ff0, VA 0x5a7ff0 (`game.cpp:2500-2509`,
/// `C_game::UpdateControls`).
/// While initialized, every player actor (scanned from the last one)
/// refreshes its controls through the backend.
pub fn update_controls_players<A>(
    initialized: bool,
    actors: &[A],
    backend: &mut impl PlayerControlsBackend<A>,
) {
    if !initialized {
        return;
    }
    for index in (0..actors.len()).rev() {
        if backend.is_player(&actors[index]) {
            backend.update_controls(&actors[index]);
        }
    }
}

/// FUNCTION: GAME RVA 0x1a3960, VA 0x5a3960 (`game.cpp:1029-1036`,
/// `_show_progress_`).
/// The whole contract is the null gate: with no loading screen there is
/// nothing to drive. Returns whether the caller must run
/// `SetProgressGameInit(fraction)` followed by `Present()`; the device
/// calls stay with the load-save owner (DEFERRED).
pub fn show_progress_gate(has_progress_screen: bool) -> bool {
    has_progress_screen
}

/// Bounding-box corners of the city cheat-car detector (`AddCheatCarDetector`,
/// GAME RVA `0x1a3990`, VA `0x5a3990`, `game.cpp:1058`).
pub const CHEAT_CAR_DETECTOR_BBOX_MIN: [f32; 3] = [-0.5, -0.5, -0.5];
pub const CHEAT_CAR_DETECTOR_BBOX_MAX: [f32; 3] = [0.5, 0.5, 0.5];
/// World position of the city cheat-car detector (`game.cpp:1059`).
pub const CHEAT_CAR_DETECTOR_POS: [f32; 3] = [-1517.0, 9.5, -294.7];
/// Forward direction and roll of the city cheat-car detector (`game.cpp:1060`).
pub const CHEAT_CAR_DETECTOR_DIR: [f32; 3] = [0.0, 0.0, 1.0];
pub const CHEAT_CAR_DETECTOR_ROLL: f32 = 0.0;
/// Scale of the city cheat-car detector (`game.cpp:1061`).
pub const CHEAT_CAR_DETECTOR_SCALE: [f32; 3] = [1.0, 1.0, 1.0];
/// Embedded script source of the city cheat-car detector (`STRING: GAME 0x6376f0`,
/// `game.cpp:1065`).
pub const CHEAT_CAR_DETECTOR_SCRIPT: &str =
    "Detector_WaitForHit\r\nZatmySe 0, 500\r\nDan_Internal_1\r\nEnd\r\n";

/// Result of [`add_cheat_car_detector`] (`GAME RVA 0x1a3990`, `VA 0x5a3990`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheatCarDetectorOutcome {
    /// `driver->CreateFrame(FRAME_DUMMY)` returned `NULL`.
    FrameCreationFailed,
    /// `new C_detector` returned `NULL`; the created dummy frame was released.
    DetectorAllocationFailed { released_frame: FrameId },
    /// Dummy frame configured, detector initialized with script and registered
    /// via `act_mission->GetGame()->InternTempActAdd(det)`.
    Added { frame: FrameId, detector: ActorId },
}

/// Driver, dummy-frame, detector, and temporary-actor operations reached by
/// `AddCheatCarDetector` (GAME RVA `0x1a3990`, VA `0x5a3990`,
/// `game/mission/game.cpp:1046-1069`).
pub trait CheatCarDetectorBackend {
    fn create_dummy_frame(&mut self) -> Option<FrameId>;
    fn release_frame(&mut self, frame: FrameId);
    fn allocate_detector(&mut self) -> Option<ActorId>;
    fn set_dummy_bbox(&mut self, frame: FrameId, min: [f32; 3], max: [f32; 3]);
    fn set_frame_pos(&mut self, frame: FrameId, pos: [f32; 3]);
    fn set_frame_dir(&mut self, frame: FrameId, dir: [f32; 3], roll: f32);
    fn set_frame_scale(&mut self, frame: FrameId, scale: [f32; 3]);
    fn update_frame(&mut self, frame: FrameId);
    fn detector_init(&mut self, detector: ActorId, frame: FrameId);
    fn detector_set_source_code(&mut self, detector: ActorId, source: &str);
    fn detector_game_init(&mut self, detector: ActorId);
    fn detector_set_own_frame(&mut self, detector: ActorId, own_frame: bool);
    fn intern_temp_act_add(&mut self, detector: ActorId);
}

/// FUNCTION: GAME RVA 0x1a3990, VA 0x5a3990 (`game/mission/game.cpp:1046-1069`,
/// `AddCheatCarDetector`; formerly placeholder-named `C_game::PrepareBaseBlocks`
/// in older reverse-engineering pins).
///
/// Creates a `FRAME_DUMMY` box of 1x1x1 centered at `[-1517.0, 9.5, -294.7]`,
/// attaches a newly allocated `C_detector` whose script runs
/// `Detector_WaitForHit` / `ZatmySe 0, 500` / `Dan_Internal_1` / `End`, marks
/// the detector as owning its frame, and registers it with
/// `InternTempActAdd`. Releases the frame if detector allocation fails.
pub fn add_cheat_car_detector(
    backend: &mut impl CheatCarDetectorBackend,
) -> CheatCarDetectorOutcome {
    let Some(frame) = backend.create_dummy_frame() else {
        return CheatCarDetectorOutcome::FrameCreationFailed;
    };
    let Some(detector) = backend.allocate_detector() else {
        backend.release_frame(frame);
        return CheatCarDetectorOutcome::DetectorAllocationFailed {
            released_frame: frame,
        };
    };
    backend.set_dummy_bbox(
        frame,
        CHEAT_CAR_DETECTOR_BBOX_MIN,
        CHEAT_CAR_DETECTOR_BBOX_MAX,
    );
    backend.set_frame_pos(frame, CHEAT_CAR_DETECTOR_POS);
    backend.set_frame_dir(frame, CHEAT_CAR_DETECTOR_DIR, CHEAT_CAR_DETECTOR_ROLL);
    backend.set_frame_scale(frame, CHEAT_CAR_DETECTOR_SCALE);
    backend.update_frame(frame);
    backend.detector_init(detector, frame);
    backend.detector_set_source_code(detector, CHEAT_CAR_DETECTOR_SCRIPT);
    backend.detector_game_init(detector);
    backend.detector_set_own_frame(detector, true);
    backend.intern_temp_act_add(detector);
    CheatCarDetectorOutcome::Added { frame, detector }
}

/// Scalar mission counters behind the `C_mission` inline accessors
/// (`Mission.h:239-266` at pin 113b5b6) plus the render-number latch
/// (`Mission.h:123-124`). The scene, actors, scripts and game
/// objects stay with their owners; only the mission-number pair, the
/// skip-frames count these inlines read or write, and the render-number
/// latch `Tick` copies each frame are owned here.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MissionCounterState {
    next_mission_number: i32,
    mission_number: i32,
    skip_frames: i32,
    render_number: i32,
}

impl MissionCounterState {
    /// FUNCTION: GAME 0x47ae70 (RVA 0x7ae70, VA 0x47ae70,
    /// `Mission.h:241-245`, `C_mission::SetMissionNumber`): stores the next
    /// mission number (`SETMISSIONNUMBER`'s).
    pub fn set_mission_number(&mut self, n: i32) {
        self.next_mission_number = n;
    }

    /// Reads the pending value written by
    /// [`MissionCounterState::set_mission_number`].
    pub fn next_mission_number(&self) -> i32 {
        self.next_mission_number
    }

    /// FUNCTION: GAME 0x47ae80 (RVA 0x7ae80, VA 0x47ae80,
    /// `Mission.h:246-250`, `C_mission::GetMissionNumber`): reads the current
    /// mission number (`GETMISSIONNUMBER`'s).
    pub fn get_mission_number(&self) -> i32 {
        self.mission_number
    }

    /// FUNCTION: GAME 0x47ae90 (RVA 0x7ae90, VA 0x47ae90,
    /// `Mission.h:251-256`, `C_mission::KeepMissionNumber`): the pending
    /// number becomes the current one (`CHANGE_MISSION`'s) and the pending
    /// slot is cleared.
    pub fn keep_mission_number(&mut self) {
        self.mission_number = self.next_mission_number;
        self.next_mission_number = 0;
    }

    /// FUNCTION: GAME 0x47aea0 (RVA 0x7aea0, VA 0x47aea0,
    /// `Mission.h:257-261`, `C_mission::SetSkipFrames`): stores the count of
    /// frames `Tick` runs without presenting.
    pub fn set_skip_frames(&mut self, value: i32) {
        self.skip_frames = value;
    }

    /// FUNCTION: GAME 0x47aeb0 (RVA 0x7aeb0, VA 0x47aeb0,
    /// `Mission.h:262-266`, `C_mission::GetSkipFrames`): reads the count
    /// written by [`MissionCounterState::set_skip_frames`].
    pub fn get_skip_frames(&self) -> i32 {
        self.skip_frames
    }

    /// Working name for the inline presentation check. The scene and its
    /// scripts still run on a hidden frame. Only the presentation consumes
    /// a positive count (mafia-re 2a0d9f5 game/mission/Mission.h:309-319,
    /// game/Main.cpp:601-604, GameLoopSingle GAME RVA 0x1be750).
    pub fn present_frame(&mut self) -> bool {
        if self.skip_frames <= 0 {
            return true;
        }
        self.skip_frames -= 1;
        false
    }

    /// Working name (no outline RVA; inline, mafia-re
    /// `game/mission/Mission.h:290-294`, `C_mission::ResetMissionNumbers`):
    /// clears both the pending and the current mission number. `main` runs
    /// this for each main-menu choice; the native body is inlined, so no
    /// Game.exe function entry is claimed.
    pub fn reset_mission_numbers(&mut self) {
        self.next_mission_number = 0;
        self.mission_number = 0;
    }

    /// Working name (no outline RVA; latch write, mafia-re
    /// `game/mission/Mission.h:123-124`, `C_mission::render_number` at
    /// +0x64): stages the scene render number `Tick` copies each frame.
    /// The native copy is inline in `Tick` with no dedicated function, so
    /// no Game.exe function entry is claimed.
    pub fn set_render_number(&mut self, value: i32) {
        self.render_number = value;
    }

    /// Working name (no outline RVA; latch read, mafia-re
    /// `game/mission/Mission.h:123-124`): reads the staged render number.
    /// No dedicated native function exists, so no RVA is claimed.
    pub fn get_render_number(&self) -> i32 {
        self.render_number
    }

    /// Working name (no outline RVA; flag read, mafia-re
    /// `game/mission/Mission.h:141-144`, `next_mission_number` at +0x70):
    /// whether a next-mission number is pending (`SETMISSIONNUMBER` wrote a
    /// nonzero value). The native pending slot is tested inline where
    /// `KeepMissionNumber`/`CHANGE_MISSION` consumes it, with no dedicated
    /// flag getter, so no Game.exe function entry is claimed.
    pub fn has_pending_mission_number(&self) -> bool {
        self.next_mission_number != 0
    }

    /// Raw nonzero status. Presentation only decrements positive counts.
    /// See [`Self::present_frame`].
    pub fn has_skip_frames(&self) -> bool {
        self.skip_frames != 0
    }

    /// Working name (no outline RVA; flag read, mafia-re
    /// `game/mission/Mission.h:123-124`, `C_mission::render_number` at
    /// +0x64): whether a render number is staged (nonzero). `Tick` copies
    /// the scene number each frame and tests it inline with no dedicated
    /// flag getter, so no Game.exe function entry is claimed.
    pub fn has_render_number(&self) -> bool {
        self.render_number != 0
    }

    /// Working name (no outline RVA; flag read, mafia-re
    /// `game/mission/Mission.h:140-143`, `C_mission::mission_number` at +0x74):
    /// whether a current mission number is staged (nonzero). The native word
    /// is read by `GetMissionNumber` and consumed where `CHANGE_MISSION`
    /// applies it, with no dedicated nonzero getter, so no Game.exe function
    /// entry is claimed.
    pub fn has_mission_number(&self) -> bool {
        self.mission_number != 0
    }
}

/// Presence flag behind `C_mission::opened` (mafia-re
/// `game/mission/Mission.h:119-122`) plus the restore-volume latch
/// (`Mission.h:149-153`). The scene, actors, scripts and game
/// objects stay with their owners; only the flag `Open` sets and `Close`
/// checks-then-clears (`Mission.cpp:512-513`) and the volume latch `Open`
/// sets and `Tick` consumes are owned here.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MissionPresenceState {
    opened: bool,
    mission_name: Option<String>,
    restore_volume: bool,
}

impl MissionPresenceState {
    /// Working name (no outline RVA; flag read, mafia-re
    /// `game/mission/Mission.h:122`): whether a mission is open. No outline
    /// accessor exists in the reference; `Close` early-outs while this is
    /// clear, so no Game.exe function entry is claimed.
    pub fn is_opened(&self) -> bool {
        self.opened
    }

    /// Working name (no outline RVA; flag write, mafia-re
    /// `game/mission/Mission.h:122`): stages the flag `Open` sets and `Close`
    /// clears. The open/close sequencing itself stays with the mission
    /// owner.
    pub fn set_opened(&mut self, opened: bool) {
        self.opened = opened;
    }

    /// Working name (no outline RVA; name read, mafia-re
    /// `game/mission/Mission.h:275-277`, `C_mission::GetMissionName`): the
    /// open mission's name. The reference marks `FUNCTION: GAME 0x47afb0
    /// FOLDED`: the body is shared with `C_actor::GetFrame` (already ported
    /// at RVA 0x7afb0), so no unique Game.exe function entry is claimed
    /// here. `None` is the native NULL. `Open` (`Mission.cpp:638-639`)
    /// stores a copy of the name, `UnInit` (`Mission.cpp:152-156`) deletes
    /// it; allocation stays with the caller staging the value.
    pub fn mission_name(&self) -> Option<&str> {
        self.mission_name.as_deref()
    }

    /// Staging for [`MissionPresenceState::mission_name`]; the `Open`
    /// copy and the `UnInit` delete stay with the mission owner.
    pub fn stage_mission_name(&mut self, name: Option<String>) {
        self.mission_name = name;
    }

    /// Working name (no outline RVA; latch read, mafia-re
    /// `game/mission/Mission.h:149-153`, `C_mission::restore_volume` at
    /// +0x7c): whether `Tick` still owes the post-load volume restore.
    /// `Open` sets it while muting, `Tick` consumes it once `skip_frames`
    /// drops below 1 (see `tick_consume_restore_volume`); no dedicated
    /// native getter exists, so no RVA is claimed.
    pub fn restore_volume(&self) -> bool {
        self.restore_volume
    }

    /// Working name (no outline RVA; latch write, mafia-re
    /// `game/mission/Mission.h:149-153`): stages the volume-restore latch.
    /// The mute/apply sequencing stays with the sound owner.
    pub fn set_restore_volume(&mut self, restore: bool) {
        self.restore_volume = restore;
    }

    /// Working name (no outline RVA; null check, mafia-re
    /// `game/mission/Mission.h:137-138`, `mission_name` at +0x68): whether an
    /// open-mission name is staged. `Open` (`Mission.cpp:638-639`) stores a
    /// copy and `UnInit` (`Mission.cpp:152-156`) deletes a non-null name; the
    /// null test is inline with no dedicated getter, so no Game.exe function
    /// entry is claimed.
    pub fn has_mission_name(&self) -> bool {
        self.mission_name.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_str_less_rva_13efb0_matches_strcmp_ordering() {
        assert!(c_str_less(b"a", b"b"));
        assert!(!c_str_less(b"b", b"a"));
        assert!(!c_str_less(b"same", b"same"));
        assert!(c_str_less(b"prefix", b"prefix-long"));
        assert!(!c_str_less(b"", b""));
        assert!(c_str_less(b"", b"x"));
        // Unsigned bytes: 0xFF sorts after ASCII, unlike a signed-char build.
        assert!(!c_str_less(&[0xff], b"a"));
        assert!(c_str_less(b"mission", b"missions"));
    }

    #[test]
    fn add_anim_model_rva_13f520_dedups_and_gates_on_animation_set() {
        let mut models = Vec::new();
        assert!(add_anim_model(&mut models, 7, true));
        assert!(!add_anim_model(&mut models, 7, true));
        assert!(!add_anim_model(&mut models, 9, false));
        assert_eq!(
            models,
            vec![AnimModel {
                model: 7,
                game_model: false
            }]
        );
    }

    #[test]
    fn del_anim_model_rva_13f710_removes_ordered_and_reports() {
        let mut models = vec![
            AnimModel {
                model: 1,
                game_model: false,
            },
            AnimModel {
                model: 2,
                game_model: true,
            },
            AnimModel {
                model: 3,
                game_model: false,
            },
        ];
        assert!(del_anim_model(&mut models, 2));
        assert_eq!(
            models.iter().map(|entry| entry.model).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert!(!del_anim_model(&mut models, 2));
        assert!(!del_anim_model(&mut Vec::new(), 1));
    }

    #[test]
    fn clear_game_anim_models_rva_13f770_swap_removes_flagged() {
        let mut models = vec![
            AnimModel {
                model: 1,
                game_model: false,
            },
            AnimModel {
                model: 2,
                game_model: true,
            },
            AnimModel {
                model: 3,
                game_model: true,
            },
            AnimModel {
                model: 4,
                game_model: false,
            },
        ];
        clear_game_anim_models(&mut models);
        let mut kept: Vec<ModelId> = models.iter().map(|entry| entry.model).collect();
        kept.sort_unstable();
        assert_eq!(kept, vec![1, 4]);
        assert!(models.iter().all(|entry| !entry.game_model));
    }

    #[test]
    fn add_actor_rva_13fea0_dedups_both_lists() {
        let (mut actors, mut not_me) = (Vec::new(), Vec::new());
        assert_eq!(
            add_actor(&mut actors, &mut not_me, 5, true),
            ActorAddReport {
                actor_added: true,
                not_me_added: true
            }
        );
        assert_eq!(
            add_actor(&mut actors, &mut not_me, 5, true),
            ActorAddReport {
                actor_added: false,
                not_me_added: false
            }
        );
        assert_eq!(
            add_actor(&mut actors, &mut not_me, 6, false),
            ActorAddReport {
                actor_added: true,
                not_me_added: false
            }
        );
        assert_eq!(actors, vec![5, 6]);
        assert_eq!(not_me, vec![5]);
    }

    #[test]
    fn unload_actor_rva_140080_erases_ordered_and_reports_membership() {
        let (mut actors, mut not_me) = (vec![1, 2, 3], vec![2, 9]);
        assert!(unload_actor(&mut actors, &mut not_me, 2));
        assert_eq!(actors, vec![1, 3]);
        assert_eq!(not_me, vec![9]);
        assert!(!unload_actor(&mut actors, &mut not_me, 2));
        assert!(!unload_actor(&mut actors, &mut not_me, 42));
    }

    #[test]
    fn del_actor_rva_140130_reports_frame_and_erases_not_me_first() {
        let (mut actors, mut not_me) = (vec![1, 2, 3], vec![2]);
        let outcome = del_actor(&mut actors, &mut not_me, 2, |actor| {
            (actor == 2).then_some(20)
        });
        assert_eq!(outcome, DelActorOutcome::Removed { frame: Some(20) });
        assert_eq!(actors, vec![1, 3]);
        assert!(not_me.is_empty());
        assert_eq!(
            del_actor(&mut actors, &mut not_me, 9, |_| None),
            DelActorOutcome::NotFound
        );
        // An actor without a frame still leaves the lists; detach is skipped.
        assert_eq!(
            del_actor(&mut actors, &mut not_me, 1, |_| None),
            DelActorOutcome::Removed { frame: None }
        );
        assert_eq!(actors, vec![3]);
    }

    #[test]
    fn del_actors_rva_140240_clears_both_lists_in_reverse_order() {
        let (mut actors, mut not_me) = (vec![1, 2, 3], vec![2]);
        let frames = del_actors(&mut actors, &mut not_me, |actor| {
            (actor != 2).then_some(actor + 100)
        });
        assert_eq!(frames, vec![103, 101]);
        assert!(actors.is_empty());
        assert!(not_me.is_empty());
    }

    #[test]
    fn del_not_me_actors_rva_140300_keeps_unrelated_actors() {
        let (mut actors, mut not_me) = (vec![1, 2, 3, 4], vec![4, 2]);
        let frames = del_not_me_actors(&mut actors, &mut not_me, |actor| Some(actor + 100));
        assert_eq!(frames, vec![102, 104]);
        assert_eq!(actors, vec![1, 3]);
        assert!(not_me.is_empty());
    }

    #[test]
    fn is_own_actor_rva_140420_excludes_not_me_members() {
        let (actors, not_me) = (vec![1, 2], vec![2]);
        assert!(is_own_actor(&actors, &not_me, 1));
        assert!(!is_own_actor(&actors, &not_me, 2));
        assert!(!is_own_actor(&actors, &not_me, 9));
        assert!(!is_own_actor(&[], &[], 1));
    }

    #[test]
    fn find_actor_by_name_rva_140490_prefers_last_match_and_null() {
        let actors = vec![1, 2, 3];
        let name_of = |actor: ActorId| match actor {
            1 => Some("alpha"),
            2 => Some("beta"),
            3 => Some("beta"),
            _ => None,
        };
        assert_eq!(find_actor_by_name(&actors, Some("beta"), name_of), Some(3));
        assert_eq!(find_actor_by_name(&actors, Some("alpha"), name_of), Some(1));
        assert_eq!(find_actor_by_name(&actors, Some("gamma"), name_of), None);
        assert_eq!(find_actor_by_name(&actors, None, name_of), None);
        assert_eq!(find_actor_by_name(&[], Some("beta"), name_of), None);
    }

    #[test]
    fn tick_transparent_rva_1407e0_fades_and_swap_removes_finished() {
        let mut entries = vec![
            TransparentEntry {
                object: 1,
                time: 0,
                fade_time: 10,
            },
            TransparentEntry {
                object: 2,
                time: 9,
                fade_time: 10,
            },
        ];
        let effects = tick_transparent(&mut entries, 1);
        assert_eq!(
            effects,
            vec![
                TransparentEffect {
                    object: 1,
                    alpha: 0.1,
                    released: false
                },
                TransparentEffect {
                    object: 2,
                    alpha: 1.0,
                    released: true
                },
            ]
        );
        assert_eq!(
            entries,
            vec![TransparentEntry {
                object: 1,
                time: 1,
                fade_time: 10
            }]
        );
        // A zero fade finishes immediately without dividing.
        let mut zero = vec![TransparentEntry {
            object: 3,
            time: 0,
            fade_time: 0,
        }];
        let effects = tick_transparent(&mut zero, 0);
        assert_eq!(
            effects,
            vec![TransparentEffect {
                object: 3,
                alpha: 1.0,
                released: true
            }]
        );
        assert!(zero.is_empty());
    }

    #[test]
    fn tick_consume_restore_volume_rva_1407e0_fires_once_before_first_frame() {
        let mut restore = true;
        assert!(tick_consume_restore_volume(&mut restore, 0));
        assert!(!restore);
        assert!(!tick_consume_restore_volume(&mut restore, 0));
        let mut skipped = true;
        assert!(!tick_consume_restore_volume(&mut skipped, 1));
        assert!(skipped);
    }

    struct ScriptedActor {
        state: ActStateClass,
        after_change: ActStateClass,
        changes: usize,
    }

    impl ActStateParticipant for ScriptedActor {
        fn act_state(&self) -> ActStateClass {
            self.state
        }
        fn change_state(&mut self) {
            self.changes += 1;
            self.state = self.after_change;
        }
    }

    #[test]
    fn change_act_state_rva_1a5070_moves_stale_actors_and_clears_flag() {
        let mut changed = true;
        let mut active = vec![
            ScriptedActor {
                state: ActStateClass::Active,
                after_change: ActStateClass::Active,
                changes: 0,
            },
            ScriptedActor {
                state: ActStateClass::Inactive,
                after_change: ActStateClass::Inactive,
                changes: 0,
            },
            ScriptedActor {
                state: ActStateClass::Inactive,
                after_change: ActStateClass::None,
                changes: 0,
            },
        ];
        let mut inactive = vec![ScriptedActor {
            state: ActStateClass::Active,
            after_change: ActStateClass::Active,
            changes: 0,
        }];
        change_act_state(&mut changed, &mut active, &mut inactive);
        assert!(!changed);
        // One stayed active, one arrived from the inactive list; the
        // NONE-bound actor left both lists without a push.
        assert_eq!(active.len(), 2);
        assert!(active
            .iter()
            .all(|actor| actor.state == ActStateClass::Active));
        assert_eq!(inactive.len(), 1);
        assert_eq!(inactive[0].state, ActStateClass::Inactive);
        assert_eq!(inactive[0].changes, 1);
    }

    struct ControlProbe {
        players: Vec<u32>,
        refreshed: Vec<u32>,
    }

    impl PlayerControlsBackend<u32> for ControlProbe {
        fn is_player(&self, actor: &u32) -> bool {
            self.players.contains(actor)
        }
        fn update_controls(&mut self, actor: &u32) {
            self.refreshed.push(*actor);
        }
    }

    #[test]
    fn update_controls_players_rva_1a7ff0_scans_backwards_while_initialized() {
        let actors = vec![1, 2, 3];
        let mut probe = ControlProbe {
            players: vec![1, 3],
            refreshed: Vec::new(),
        };
        update_controls_players(true, &actors, &mut probe);
        assert_eq!(probe.refreshed, vec![3, 1]);
        probe.refreshed.clear();
        update_controls_players(false, &actors, &mut probe);
        assert!(probe.refreshed.is_empty());
    }

    #[test]
    fn show_progress_gate_rva_1a3960_reports_screen_presence() {
        assert!(show_progress_gate(true));
        assert!(!show_progress_gate(false));
    }

    #[test]
    fn add_cheat_car_detector_rva_1a3990_configures_dummy_and_registers_detector() {
        // GAME RVA 0x1a3990, VA 0x5a3990 (AddCheatCarDetector).
        struct Probe {
            frame: Option<FrameId>,
            detector: Option<ActorId>,
            events: Vec<String>,
        }
        impl CheatCarDetectorBackend for Probe {
            fn create_dummy_frame(&mut self) -> Option<FrameId> {
                self.events.push("create_dummy".to_string());
                self.frame
            }
            fn release_frame(&mut self, frame: FrameId) {
                self.events.push(format!("release_frame({frame})"));
            }
            fn allocate_detector(&mut self) -> Option<ActorId> {
                self.events.push("alloc_detector".to_string());
                self.detector
            }
            fn set_dummy_bbox(&mut self, frame: FrameId, min: [f32; 3], max: [f32; 3]) {
                self.events.push(format!("bbox({frame},{min:?},{max:?})"));
            }
            fn set_frame_pos(&mut self, frame: FrameId, pos: [f32; 3]) {
                self.events.push(format!("pos({frame},{pos:?})"));
            }
            fn set_frame_dir(&mut self, frame: FrameId, dir: [f32; 3], roll: f32) {
                self.events.push(format!("dir({frame},{dir:?},{roll})"));
            }
            fn set_frame_scale(&mut self, frame: FrameId, scale: [f32; 3]) {
                self.events.push(format!("scale({frame},{scale:?})"));
            }
            fn update_frame(&mut self, frame: FrameId) {
                self.events.push(format!("update({frame})"));
            }
            fn detector_init(&mut self, detector: ActorId, frame: FrameId) {
                self.events.push(format!("init({detector},{frame})"));
            }
            fn detector_set_source_code(&mut self, detector: ActorId, source: &str) {
                self.events.push(format!("source({detector},{source:?})"));
            }
            fn detector_game_init(&mut self, detector: ActorId) {
                self.events.push(format!("game_init({detector})"));
            }
            fn detector_set_own_frame(&mut self, detector: ActorId, own_frame: bool) {
                self.events
                    .push(format!("own_frame({detector},{own_frame})"));
            }
            fn intern_temp_act_add(&mut self, detector: ActorId) {
                self.events.push(format!("temp_add({detector})"));
            }
        }

        // 1. Frame creation failure returns immediately without allocating detector.
        let mut no_frame = Probe {
            frame: None,
            detector: Some(9),
            events: Vec::new(),
        };
        assert_eq!(
            add_cheat_car_detector(&mut no_frame),
            CheatCarDetectorOutcome::FrameCreationFailed
        );
        assert_eq!(no_frame.events, vec!["create_dummy"]);

        // 2. Detector allocation failure releases the dummy frame and returns.
        let mut no_det = Probe {
            frame: Some(11),
            detector: None,
            events: Vec::new(),
        };
        assert_eq!(
            add_cheat_car_detector(&mut no_det),
            CheatCarDetectorOutcome::DetectorAllocationFailed { released_frame: 11 }
        );
        assert_eq!(
            no_det.events,
            vec!["create_dummy", "alloc_detector", "release_frame(11)"]
        );

        // 3. Full success executes every setup step in exact Game.exe order.
        let mut ok = Probe {
            frame: Some(21),
            detector: Some(33),
            events: Vec::new(),
        };
        assert_eq!(
            add_cheat_car_detector(&mut ok),
            CheatCarDetectorOutcome::Added {
                frame: 21,
                detector: 33
            }
        );
        assert_eq!(
            ok.events,
            vec![
                "create_dummy",
                "alloc_detector",
                "bbox(21,[-0.5, -0.5, -0.5],[0.5, 0.5, 0.5])",
                "pos(21,[-1517.0, 9.5, -294.7])",
                "dir(21,[0.0, 0.0, 1.0],0)",
                "scale(21,[1.0, 1.0, 1.0])",
                "update(21)",
                "init(33,21)",
                "source(33,\"Detector_WaitForHit\\r\\nZatmySe 0, 500\\r\\nDan_Internal_1\\r\\nEnd\\r\\n\")",
                "game_init(33)",
                "own_frame(33,true)",
                "temp_add(33)",
            ]
        );
    }

    #[test]
    fn set_cutscene_record_rva_1c27b0_asks_once_and_takes_both_back() {
        // GAME RVA 0x1c27b0, VA 0x5c27b0.
        let mut flags = 0;
        set_cutscene_record(&mut flags, true);
        assert_eq!(flags, ACTF_CUTSCENE_RECORD);
        // An already recorded actor is not asked again.
        flags = ACTF_CUTSCENE_RECORDED;
        set_cutscene_record(&mut flags, true);
        assert_eq!(flags, ACTF_CUTSCENE_RECORDED);
        // Taking back clears both the request and the mark.
        flags = ACTF_CUTSCENE_RECORD | ACTF_CUTSCENE_RECORDED | ACTF_CUTSCENE_PLAY;
        set_cutscene_record(&mut flags, false);
        assert_eq!(flags, ACTF_CUTSCENE_PLAY);
    }

    #[test]
    fn set_cutscene_play_rva_1c27d0_asks_once_and_takes_both_back() {
        // GAME RVA 0x1c27d0, VA 0x5c27d0.
        let mut flags = 0;
        set_cutscene_play(&mut flags, true);
        assert_eq!(flags, ACTF_CUTSCENE_PLAY);
        flags = ACTF_CUTSCENE_PLAYED;
        set_cutscene_play(&mut flags, true);
        assert_eq!(flags, ACTF_CUTSCENE_PLAYED);
        flags = ACTF_CUTSCENE_PLAY | ACTF_CUTSCENE_PLAYED | ACTF_CUTSCENE_RECORD;
        set_cutscene_play(&mut flags, false);
        assert_eq!(flags, ACTF_CUTSCENE_RECORD);
    }

    #[test]
    fn update_cutscene_flags_rva_1c27f0_turns_requests_into_marks() {
        // GAME RVA 0x1c27f0, VA 0x5c27f0.
        let mut flags = ACTF_CUTSCENE_RECORD | ACTF_CUTSCENE_PLAY;
        update_cutscene_flags(&mut flags);
        assert_eq!(flags, ACTF_CUTSCENE_RECORDED | ACTF_CUTSCENE_PLAYED);
        // Marks without requests are left alone.
        update_cutscene_flags(&mut flags);
        assert_eq!(flags, ACTF_CUTSCENE_RECORDED | ACTF_CUTSCENE_PLAYED);
        let mut idle = 0;
        update_cutscene_flags(&mut idle);
        assert_eq!(idle, 0);
    }

    fn staged(time: i32, size_bytes: u32) -> StagedCutsceneRecord {
        StagedCutsceneRecord { time, size_bytes }
    }

    #[test]
    // GAME 0x5c2650 (RVA 0x1c2650) C_actor::GetBlockRecordsSize (mafia-re
    // 113b5b6 game/mission/C_cutscene_records.cpp:43-55): walk while time
    // is below the last key, then add the stop entry.
    fn block_records_size_rva_1c2650_walks_to_stop_entry() {
        // Stops at the entry whose time reaches the last key, included.
        let block = [staged(0, 8), staged(40, 12), staged(100, 16)];
        assert_eq!(block_records_size(&block, 100), 36);
        // Stops at the block-end marker, adding the staged marker tail.
        let marked = [staged(0, 8), staged(40, 12), staged(RECORDS_BLOCK_END, 4)];
        assert_eq!(block_records_size(&marked, 100), 24);
        // A first entry at or past the last key contributes alone.
        let head = [staged(100, 16), staged(140, 16)];
        assert_eq!(block_records_size(&head, 100), 16);
        // No entries: nothing walked.
        assert_eq!(block_records_size(&[], 100), 0);
    }

    #[test]
    // GAME 0x5c26a0 (RVA 0x1c26a0) C_actor::GetRecordsSize (mafia-re 113b5b6
    // game/mission/C_cutscene_records.cpp:57-80): markers close their block
    // without contributing; the last-key entry ends the walk.
    fn total_records_size_rva_1c26a0_sums_blocks_to_last_key() {
        let first: &[StagedCutsceneRecord] =
            &[staged(0, 8), staged(40, 12), staged(RECORDS_BLOCK_END, 0)];
        let second: &[StagedCutsceneRecord] = &[staged(80, 12), staged(100, 16)];
        assert_eq!(total_records_size(&[first, second], 100), 48);
        // Single block ending exactly at the last key.
        let single: &[StagedCutsceneRecord] = &[staged(0, 8), staged(100, 16)];
        assert_eq!(total_records_size(&[single], 100), 24);
        // No blocks: the native !first_block early zero.
        assert_eq!(total_records_size(&[], 100), 0);
        // Truncated staging (no last-key entry): walked bytes only.
        let partial: &[StagedCutsceneRecord] = &[staged(0, 8), staged(40, 12)];
        assert_eq!(total_records_size(&[partial], 100), 20);
    }

    #[test]
    fn set_mission_number_rva_7ae70_stores_pending_number() {
        // C_mission::SetMissionNumber GAME RVA 0x7ae70 (VA 0x47ae70).
        let mut state = MissionCounterState::default();
        assert_eq!(state.next_mission_number(), 0);
        state.set_mission_number(4);
        assert_eq!(state.next_mission_number(), 4);
        // The current number is untouched until kept.
        assert_eq!(state.get_mission_number(), 0);
        state.set_mission_number(-1);
        assert_eq!(state.next_mission_number(), -1);
    }

    #[test]
    fn get_mission_number_rva_7ae80_reads_current_number() {
        // C_mission::GetMissionNumber GAME RVA 0x7ae80 (VA 0x47ae80).
        let mut state = MissionCounterState::default();
        assert_eq!(state.get_mission_number(), 0);
        state.set_mission_number(6);
        state.keep_mission_number();
        assert_eq!(state.get_mission_number(), 6);
    }

    #[test]
    fn keep_mission_number_rva_7ae90_moves_pending_and_clears() {
        // C_mission::KeepMissionNumber GAME RVA 0x7ae90 (VA 0x47ae90).
        let mut state = MissionCounterState::default();
        state.set_mission_number(9);
        state.keep_mission_number();
        assert_eq!(state.get_mission_number(), 9);
        assert_eq!(state.next_mission_number(), 0);
        // Keeping an empty pending slot clears the current number.
        state.keep_mission_number();
        assert_eq!(state.get_mission_number(), 0);
        assert_eq!(state.next_mission_number(), 0);
    }

    #[test]
    fn set_skip_frames_rva_7aea0_stores_count() {
        // C_mission::SetSkipFrames GAME RVA 0x7aea0 (VA 0x47aea0).
        let mut state = MissionCounterState::default();
        assert_eq!(state.get_skip_frames(), 0);
        state.set_skip_frames(10);
        assert_eq!(state.get_skip_frames(), 10);
        state.set_skip_frames(i32::MIN);
        assert_eq!(state.get_skip_frames(), i32::MIN);
    }

    #[test]
    fn get_skip_frames_rva_7aeb0_reads_stored_count() {
        // C_mission::GetSkipFrames GAME RVA 0x7aeb0 (VA 0x47aeb0).
        let mut state = MissionCounterState::default();
        state.set_skip_frames(2);
        assert_eq!(state.get_skip_frames(), 2);
        state.set_skip_frames(0);
        assert_eq!(state.get_skip_frames(), 0);
    }

    #[test]
    fn get_actors_rva_7ae40_reads_actor_list() {
        // C_mission::GetActors GAME RVA 0x7ae40 (VA 0x47ae40).
        let actors = vec![1, 2, 3];
        assert_eq!(get_actors(&actors), &[1, 2, 3]);
        let empty: Vec<ActorId> = Vec::new();
        assert!(get_actors(&empty).is_empty());
    }

    #[test]
    fn get_effects_rva_7ae60_reads_staged_handle() {
        // C_mission::GetEffects GAME RVA 0x7ae60 (VA 0x47ae60).
        assert_eq!(get_effects(Some(9)), Some(9));
        assert_eq!(get_effects(None), None);
    }

    #[test]
    fn reset_mission_numbers_working_name_clears_both_numbers() {
        // Inline C_mission::ResetMissionNumbers (Mission.h:290-294); no
        // outline RVA is claimed.
        let mut state = MissionCounterState::default();
        state.set_mission_number(4);
        state.keep_mission_number();
        assert_eq!(state.get_mission_number(), 4);
        state.reset_mission_numbers();
        assert_eq!(state.get_mission_number(), 0);
        assert_eq!(state.next_mission_number(), 0);
    }

    #[test]
    fn presence_working_name_tracks_open_flag() {
        // C_mission::opened flag (Mission.h:122); no outline accessor.
        let mut presence = MissionPresenceState::default();
        assert!(!presence.is_opened());
        presence.set_opened(true);
        assert!(presence.is_opened());
        presence.set_opened(false);
        assert!(!presence.is_opened());
    }

    #[test]
    fn presence_working_name_stages_mission_name() {
        // C_mission::GetMissionName (Mission.h:275-277) is FOLDED with
        // C_actor::GetFrame at RVA 0x7afb0; no unique entry is claimed.
        let mut presence = MissionPresenceState::default();
        assert_eq!(presence.mission_name(), None);
        presence.stage_mission_name(Some("mise01".to_owned()));
        assert_eq!(presence.mission_name(), Some("mise01"));
        presence.stage_mission_name(None);
        assert_eq!(presence.mission_name(), None);
    }

    #[test]
    fn global_program_game_init_rva_140520_inits_from_last() {
        // C_mission::GlobalProgramGameInit GAME RVA 0x140520 (VA 0x540520).
        let mut programs = vec![1u32, 2, 3];
        let mut order = Vec::new();
        global_program_game_init(&mut programs, |program| order.push(*program));
        assert_eq!(order, vec![3, 2, 1]);
        let mut empty: Vec<u32> = Vec::new();
        global_program_game_init(&mut empty, |_| panic!("no program to init"));
    }

    #[test]
    fn global_program_game_done_rva_140550_dones_from_last() {
        // C_mission::GlobalProgramGameDone GAME RVA 0x140550 (VA 0x540550).
        let mut programs = vec![7u32, 9];
        let mut order = Vec::new();
        global_program_game_done(&mut programs, |program| order.push(*program));
        assert_eq!(order, vec![9, 7]);
        let mut empty: Vec<u32> = Vec::new();
        global_program_game_done(&mut empty, |_| panic!("no program to done"));
    }

    #[test]
    fn game_and_scene_working_name_round_trip_handles() {
        // C_mission::GetGame (Mission.h:230-233, outline copy only "most
        // likely" at 0x47ae50) and C_mission::GetScene (Mission.h:279-281,
        // no FUNCTION marker): no outline RVA is claimed for either.
        assert_eq!(get_game(Some(11)), Some(11));
        assert_eq!(get_game(None), None);
        assert_eq!(get_scene(Some(13)), Some(13));
        assert_eq!(get_scene(None), None);
    }

    #[test]
    fn actor_number_working_name_reset_and_read() {
        // C_mission::last_actor_number (Mission.h:119-121), cleared by Open
        // (Mission.cpp:626): no outline RVA is claimed.
        let mut state = MissionActorNumberState::default();
        assert_eq!(state.last_actor_number(), 0);
        state.reset_last_actor_number();
        assert_eq!(state.last_actor_number(), 0);
    }

    #[test]
    fn render_number_working_name_stages_tick_latch() {
        // C_mission::render_number (Mission.h:123-124, +0x64); Tick copies
        // the scene number inline, no outline RVA is claimed.
        let mut state = MissionCounterState::default();
        assert_eq!(state.get_render_number(), 0);
        state.set_render_number(44);
        assert_eq!(state.get_render_number(), 44);
        state.set_render_number(-1);
        assert_eq!(state.get_render_number(), -1);
        // Other counters are untouched.
        assert_eq!(state.get_mission_number(), 0);
        assert_eq!(state.get_skip_frames(), 0);
    }

    #[test]
    fn restore_volume_working_name_stages_latch() {
        // C_mission::restore_volume (Mission.h:149-153, +0x7c); Open sets,
        // Tick consumes, no outline RVA is claimed.
        let mut presence = MissionPresenceState::default();
        assert!(!presence.restore_volume());
        presence.set_restore_volume(true);
        assert!(presence.restore_volume());
        presence.set_restore_volume(false);
        assert!(!presence.restore_volume());
        // Presence flag and name staging are untouched.
        assert!(!presence.is_opened());
        assert_eq!(presence.mission_name(), None);
    }

    #[test]
    fn anim_model_count_working_name_reports_length() {
        // Inline anim_models size (Mission.h:124); no outline RVA is claimed.
        let empty: Vec<AnimModel> = Vec::new();
        assert_eq!(anim_model_count(&empty), 0);
        let models = vec![
            AnimModel {
                model: 1,
                game_model: false,
            },
            AnimModel {
                model: 2,
                game_model: true,
            },
        ];
        assert_eq!(anim_model_count(&models), 2);
    }

    #[test]
    fn has_anim_model_working_name_scans_back_to_front() {
        // AddAnimModel/DelAnimModel guards (Mission.cpp:163-166,180-183).
        let models = vec![
            AnimModel {
                model: 1,
                game_model: false,
            },
            AnimModel {
                model: 2,
                game_model: true,
            },
            AnimModel {
                model: 3,
                game_model: false,
            },
        ];
        assert!(has_anim_model(&models, 1));
        assert!(has_anim_model(&models, 3));
        assert!(!has_anim_model(&models, 9));
        let empty: Vec<AnimModel> = Vec::new();
        assert!(!has_anim_model(&empty, 1));
    }

    #[test]
    fn count_game_anim_models_working_name_counts_flagged() {
        // ClearGameAnimModels scan (Mission.cpp:192-204).
        let models = vec![
            AnimModel {
                model: 1,
                game_model: false,
            },
            AnimModel {
                model: 2,
                game_model: true,
            },
            AnimModel {
                model: 3,
                game_model: true,
            },
        ];
        assert_eq!(count_game_anim_models(&models), 2);
        let empty: Vec<AnimModel> = Vec::new();
        assert_eq!(count_game_anim_models(&empty), 0);
        assert_eq!(count_game_anim_models(&models[0..1]), 0);
    }

    #[test]
    fn actor_count_working_name_reports_length() {
        // Inline actors size (Mission.h:129, +0x34).
        let actors = vec![1u32, 2, 3];
        assert_eq!(actor_count(&actors), 3);
        let empty: Vec<ActorId> = Vec::new();
        assert_eq!(actor_count(&empty), 0);
    }

    #[test]
    fn not_me_actor_count_working_name_reports_length() {
        // Inline not_me_actors size (Mission.h:132, +0x44).
        let not_me = vec![2u32];
        assert_eq!(not_me_actor_count(&not_me), 1);
        let empty: Vec<ActorId> = Vec::new();
        assert_eq!(not_me_actor_count(&empty), 0);
    }

    #[test]
    fn has_actor_working_name_matches_add_guard() {
        // AddActor guard (Mission.cpp:303-325), back to front.
        let actors = vec![4u32, 5, 6];
        assert!(has_actor(&actors, 4));
        assert!(has_actor(&actors, 6));
        assert!(!has_actor(&actors, 9));
        let empty: Vec<ActorId> = Vec::new();
        assert!(!has_actor(&empty, 4));
    }

    #[test]
    fn has_not_me_actor_working_name_matches_lists() {
        // AddActor/DelActor not-me scans (Mission.cpp:303-325,355-385).
        let not_me = vec![7u32, 8];
        assert!(has_not_me_actor(&not_me, 7));
        assert!(has_not_me_actor(&not_me, 8));
        assert!(!has_not_me_actor(&not_me, 9));
        let empty: Vec<ActorId> = Vec::new();
        assert!(!has_not_me_actor(&empty, 7));
    }

    #[test]
    fn program_count_working_name_reports_length() {
        // Inline programs size (Mission.h:134; Mission.cpp:479,487,496).
        let programs = vec![10u32, 11, 12];
        assert_eq!(program_count(&programs), 3);
        let empty: Vec<u32> = Vec::new();
        assert_eq!(program_count(&empty), 0);
    }

    #[test]
    fn transparent_entry_count_working_name_reports_length() {
        // Inline t_transparent size (Mission.h:153; Mission.cpp:568,726).
        let entries = vec![
            TransparentEntry {
                object: 21,
                time: 0,
                fade_time: 10,
            },
            TransparentEntry {
                object: 22,
                time: 5,
                fade_time: 10,
            },
        ];
        assert_eq!(transparent_entry_count(&entries), 2);
        let empty: Vec<TransparentEntry> = Vec::new();
        assert_eq!(transparent_entry_count(&empty), 0);
    }

    #[test]
    fn has_transparent_object_working_name_scans_back_to_front() {
        // FinishTimeTransparentObjects scan (Mission.cpp:1726-1730).
        let entries = vec![
            TransparentEntry {
                object: 31,
                time: 0,
                fade_time: 10,
            },
            TransparentEntry {
                object: 32,
                time: 1,
                fade_time: 10,
            },
        ];
        assert!(has_transparent_object(&entries, 31));
        assert!(has_transparent_object(&entries, 32));
        assert!(!has_transparent_object(&entries, 99));
        let empty: Vec<TransparentEntry> = Vec::new();
        assert!(!has_transparent_object(&empty, 31));
    }

    #[test]
    fn has_pending_mission_number_working_name_tracks_pending_slot() {
        // next_mission_number at +0x70 (Mission.h:141-144).
        let mut state = MissionCounterState::default();
        assert!(!state.has_pending_mission_number());
        state.set_mission_number(5);
        assert!(state.has_pending_mission_number());
        state.keep_mission_number();
        assert!(!state.has_pending_mission_number());
        assert_eq!(state.get_mission_number(), 5);
        state.reset_mission_numbers();
        assert!(!state.has_pending_mission_number());
    }

    #[test]
    fn presentation_consumes_positive_frames_once_and_preserves_a_negative_count() {
        let mut state = MissionCounterState::default();
        state.set_skip_frames(10);
        for remaining in (0..10).rev() {
            assert!(!state.present_frame());
            assert_eq!(state.get_skip_frames(), remaining);
        }
        assert!(state.present_frame());
        assert_eq!(state.get_skip_frames(), 0);
        state.set_skip_frames(i32::MIN);
        assert!(state.present_frame());
        assert_eq!(state.get_skip_frames(), i32::MIN);
    }

    #[test]
    fn has_skip_frames_working_name_tracks_count() {
        // skip_frames at +0x78 (Mission.h:145-148; Mission.cpp:553,628).
        let mut state = MissionCounterState::default();
        assert!(!state.has_skip_frames());
        state.set_skip_frames(10);
        assert!(state.has_skip_frames());
        assert_eq!(state.get_skip_frames(), 10);
        state.set_skip_frames(0);
        assert!(!state.has_skip_frames());
    }

    #[test]
    fn actor_number_stage_working_name_stores_number() {
        // last_actor_number at +0x8 (Mission.h:119-121); C_actor::Init
        // stages it, Open clears it (Mission.cpp:626). No outline RVA.
        let mut state = MissionActorNumberState::default();
        assert_eq!(state.last_actor_number(), 0);
        state.set_last_actor_number(41);
        assert_eq!(state.last_actor_number(), 41);
        state.reset_last_actor_number();
        assert_eq!(state.last_actor_number(), 0);
    }

    #[test]
    fn has_last_actor_number_working_name_tracks_presence() {
        // Nonzero test of last_actor_number; no dedicated getter in the
        // reference, so no RVA is claimed.
        let mut state = MissionActorNumberState::default();
        assert!(!state.has_last_actor_number());
        state.set_last_actor_number(7);
        assert!(state.has_last_actor_number());
        state.set_last_actor_number(0);
        assert!(!state.has_last_actor_number());
    }

    #[test]
    fn has_render_number_working_name_tracks_staged_latch() {
        // render_number at +0x64 (Mission.h:123-124); Tick copies it.
        // No dedicated flag getter, so no RVA is claimed.
        let mut state = MissionCounterState::default();
        assert!(!state.has_render_number());
        state.set_render_number(44);
        assert!(state.has_render_number());
        assert_eq!(state.get_render_number(), 44);
        state.set_render_number(0);
        assert!(!state.has_render_number());
    }

    #[test]
    fn has_mission_number_working_name_tracks_current_slot() {
        // mission_number at +0x74 (Mission.h:140-143); KeepMissionNumber
        // writes it. No dedicated nonzero getter, so no RVA is claimed.
        let mut state = MissionCounterState::default();
        assert!(!state.has_mission_number());
        state.set_mission_number(6);
        state.keep_mission_number();
        assert!(state.has_mission_number());
        assert_eq!(state.get_mission_number(), 6);
        state.reset_mission_numbers();
        assert!(!state.has_mission_number());
    }

    #[test]
    fn has_mission_name_working_name_tracks_staged_name() {
        // mission_name at +0x68 (Mission.h:137-138; Mission.cpp:638-639).
        let mut presence = MissionPresenceState::default();
        assert!(!presence.has_mission_name());
        presence.stage_mission_name(Some("mise01".to_owned()));
        assert!(presence.has_mission_name());
        assert_eq!(presence.mission_name(), Some("mise01"));
        presence.stage_mission_name(None);
        assert!(!presence.has_mission_name());
    }

    #[test]
    fn active_actor_count_working_name_reports_length() {
        // Inline active_actors size (Mission.h:156, +0xbc).
        let active = vec![4u32, 5, 6];
        assert_eq!(active_actor_count(&active), 3);
        let empty: Vec<ActorId> = Vec::new();
        assert_eq!(active_actor_count(&empty), 0);
    }

    #[test]
    fn has_active_actor_working_name_matches_stay_in_game_list() {
        // Stay-in-game list (Mission.h:156, Store/RemoveActiveActor guards).
        let active = vec![7u32, 8];
        assert!(has_active_actor(&active, 7));
        assert!(has_active_actor(&active, 8));
        assert!(!has_active_actor(&active, 9));
        let empty: Vec<ActorId> = Vec::new();
        assert!(!has_active_actor(&empty, 7));
    }

    #[test]
    fn frame_actor_buffer_count_working_name_reports_length() {
        // Inline frame_actor_buffer size (Mission.h:155, +0xac).
        let entries = vec![1u32, 2, 3, 4];
        assert_eq!(frame_actor_buffer_count(&entries), 4);
        let empty: Vec<u32> = Vec::new();
        assert_eq!(frame_actor_buffer_count(&empty), 0);
    }

    #[test]
    fn actor_sound_buffer_count_working_name_reports_length() {
        // Inline actor_sound_buffer size (Mission.h:157, +0xcc).
        let entries = vec![11u32, 12];
        assert_eq!(actor_sound_buffer_count(&entries), 2);
        let empty: Vec<u32> = Vec::new();
        assert_eq!(actor_sound_buffer_count(&empty), 0);
    }
}
