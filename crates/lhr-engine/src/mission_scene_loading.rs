//! Original scene2 loader's local name-map initialization, Game RVA 0x14120a.
//! PC SHA256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! This borrows an existing scene and executes its ordered camera/header/sector
//! prefix, admitted occluders/lights and fresh model construction. Original
//! static model-cache loading and ordered source-only actor/program installation.
//! World SceneOpen and gameplay initialization remain
//! explicit boundaries; a constructor-empty scene is not native mission context.
use crate::driver_scene::DriverSceneOwner;
use crate::frame_camera::CameraKey;
use crate::frame_transform::FrameKey;
use crate::frame_transform::FrameKind;
use crate::game_camera_projection::GameCameraProjection;
use crate::mission_actor_stream::OriginalLoadMap;
use crate::mission_scene_stream::MissionSceneInput;
use crate::model_loading::ModelArena;
use crate::native_transform::SQuat;
use crate::program_patch::ProgramPatchTable;
use crate::scene_ownership::SceneKey;
use crate::scene_resources::{SceneResources, SceneScreen};
use crate::script_scheduler::FrameReferenceId;
use crate::sector_sound_data::SectorSoundInput;
use std::collections::HashSet;
#[path = "mission_scene_lensflare.rs"]
mod lensflare;

#[derive(Clone, Copy)]
enum ResourceOpenKind {
    Model,
    Sound,
}
type ResourceOpenAdapter<'a> =
    dyn FnMut(&mut ModelArena, FrameKey, &[u8], ResourceOpenKind) -> Result<i32, String> + 'a;
type FactoryNameAllocator =
    Box<dyn FnMut(usize) -> Result<Vec<u8>, crate::frame_fast_lookup::FastFrameError>>;

/// Publication order is retained separately from the logical map's key order.
#[derive(Debug, PartialEq, Eq)]
pub struct LoadMapPublication {
    pub name: Vec<u8>,
    pub frame: FrameReferenceId,
}
pub struct SceneLoadMapPrefix {
    pub map: OriginalLoadMap,
    pub publications: Vec<LoadMapPublication>,
}
pub struct SceneLoadMapError {
    pub prefix: SceneLoadMapPrefix,
    pub detail: String,
}

/// Executes the fixed no-mask EnumFrames(0x4ffff, 5455e0) projection, then
/// explicitly publishes primary, backdrop and omni sectors (541315..5414db).
/// Enumeration excludes sector roots and visits primary children followed by
/// backdrop children in native child/next order. All low sixteen type bits are
/// enabled; omni and near subtree flags are absent. Callback5455e0 copies the
/// current full name (+100), mapping a null name pointer to an empty key.
/// Native C_str allocation/refcounts and map balancing remain host projections.
/// The host map preserves non-NUL name bytes in native unsigned strcmp order;
/// invalid names retain the already-published prefix without further traversal.
pub fn initialize_scene_load_map(
    arena: &ModelArena,
    scene: SceneKey,
) -> Result<SceneLoadMapPrefix, SceneLoadMapError> {
    let mut prefix = SceneLoadMapPrefix {
        map: OriginalLoadMap::for_preceding_loader(),
        publications: Vec::new(),
    };
    let result = (|| -> Result<(), String> {
        let sectors = arena.scene(scene).map_err(|e| format!("{e:?}"))?.sectors;
        for sector in &sectors[..2] {
            // A read-only callback never destroys or relinks frames, so the
            // original saved-next and lastDestroyedFrame branches cannot fire.
            let mut stack = Vec::new();
            if let Some(child) = arena
                .links(sector.frame())
                .map_err(|e| format!("{e:?}"))?
                .child
            {
                stack.push(child);
            }
            let mut visited = HashSet::new();
            while let Some(key) = stack.pop() {
                if !visited.insert(key.0) || visited.len() > 65_536 {
                    return Err("invalid or over-budget original enumeration hierarchy".into());
                }
                let links = arena.links(key).map_err(|e| format!("{e:?}"))?;
                publish(arena, key, &mut prefix)?;
                if let Some(next) = links.next {
                    stack.push(next);
                }
                if let Some(child) = links.child {
                    stack.push(child);
                }
            }
        }
        for sector in &sectors[..3] {
            publish(arena, sector.frame(), &mut prefix)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(prefix),
        Err(detail) => Err(SceneLoadMapError { prefix, detail }),
    }
}

fn publish(
    arena: &ModelArena,
    key: FrameKey,
    prefix: &mut SceneLoadMapPrefix,
) -> Result<(), String> {
    let loaded = arena.frame(key).map_err(|e| format!("{e:?}"))?;
    let name = if loaded.name_is_null {
        &[][..]
    } else {
        loaded.name_bytes.as_slice()
    };
    let frame = arena.lookup_reference(key);
    prefix.map.publish_loaded_frame(arena, name, frame)?;
    prefix.publications.push(LoadMapPublication {
        name: name.to_vec(),
        frame,
    });
    Ok(())
}

/// Fades below this length are left out (GAME 0x5457a0, mafia-re
/// `game/mission/Mission.cpp:1711`).
pub const TIME_TRANSPARENT_MIN_FADE: i16 = 83;

/// Deferred `C_mission` owners around this slice (marker-only, no credit):
/// the whole `Open`/`CreateActor`/`Tick` bodies. `FrmActBuff_StoreActor`,
/// `FrmActBuff_GetActor` (GAME 0x546280) and the rest of the `FrmActBuff`
/// family are ported below; only actor/car/scene effects stay behind caller
/// backends.
/// `FrmActBuff_GetActor` (GAME 0x546280, mafia-re
/// `game/mission/Mission.cpp:1932-1961`) is ported below.
pub const FRM_ACT_BUFF_GET_ACTOR_DEFERRED: bool = false;
/// Deferred mission open path; settings application stays host-callback only.
pub const MISSION_OPEN_DEFERRED: bool = true;
/// Deferred actor factory path.
pub const MISSION_CREATE_ACTOR_DEFERRED: bool = true;
/// Deferred per-frame path (fade stepping and release live there).
pub const MISSION_TICK_DEFERRED: bool = true;

/// `S_t_transparent` entry (mafia-re `game/mission/Mission.h:91-96`): the
/// fading object, the elapsed time (0 when added) and the
/// `AddTimeTransparentObject` fade time. Host identity is the owning frame;
/// refcount/transparency effects run through `TimeTransparentBackend`, so this
/// slice owns no I3D/camera/weather/device state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeTransparentEntry {
    pub object: FrameKey,
    pub time: i16,
    pub fade_time: i16,
}

/// Host effects for the transparent-object slice. `retain` mirrors the
/// `m_RefCount++` add, `set_transparency` mirrors `SetTransparency`, and
/// `release` mirrors `Release`; ordering (including the reverse finish walk)
/// is observable by the host.
pub trait TimeTransparentBackend {
    fn retain_transparent_object(&mut self, object: FrameKey);
    fn set_transparent_object_transparency(&mut self, object: FrameKey, transparency: f32);
    fn release_transparent_object(&mut self, object: FrameKey);
}

/// EnumFrames callback (GAME 0x5455e0, mafia-re
/// `game/mission/Mission.cpp:1697-1703`): `map[name] = frm`. The name is the
/// frame's own full name bytes; native `C_str` allocation and map balancing
/// stay host projections inside `OriginalLoadMap`.
pub fn cb_frame_map(
    map: &mut crate::mission_actor_stream::OriginalLoadMap,
    arena: &ModelArena,
    name: &[u8],
    frame: FrameReferenceId,
) -> Result<(), String> {
    map.publish_loaded_frame(arena, name, frame)
}

/// Keep an object until its fade ends (GAME 0x5457a0, mafia-re
/// `game/mission/Mission.cpp:1705-1720`): a null object or a fade below 83
/// returns early; otherwise the host retains, the transparency drops to 0.0,
/// and `{object, time: 0, fade_time}` is pushed.
pub fn add_time_transparent_object<B: TimeTransparentBackend>(
    transparent: &mut Vec<TimeTransparentEntry>,
    backend: &mut B,
    object: Option<FrameKey>,
    fade_time: i16,
) {
    let Some(object) = object else {
        return;
    };
    if fade_time < TIME_TRANSPARENT_MIN_FADE {
        return;
    }
    backend.retain_transparent_object(object);
    backend.set_transparent_object_transparency(object, 0.0);
    transparent.push(TimeTransparentEntry {
        object,
        time: 0,
        fade_time,
    });
}

/// End every fade from the last entry (GAME 0x5459b0, mafia-re
/// `game/mission/Mission.cpp:1722-1732`): each object returns to transparency
/// 1.0 and is released, then the vector is cleared.
pub fn finish_time_transparent_objects<B: TimeTransparentBackend>(
    transparent: &mut Vec<TimeTransparentEntry>,
    backend: &mut B,
) {
    for entry in transparent.iter().rev() {
        backend.set_transparent_object_transparency(entry.object, 1.0);
        backend.release_transparent_object(entry.object);
    }
    transparent.clear();
}

/// `S_frame_actor_buffer` entry (mafia-re `game/mission/Mission.h:97-107`):
/// the kept actor (none for a stored model), its frame or the model, the file
/// name without folders, and the `StoreActor` release flag (always false for a
/// stored model).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameActorBufferEntry {
    pub actor: Option<FrameKey>,
    pub frame: FrameKey,
    pub name: Vec<u8>,
    pub release_frame: bool,
}

/// Owned wrapper around `C_mission::frame_actor_buffer` providing method-form
/// access to the `FrmActBuff` store/get family.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameActorBuffer {
    pub entries: Vec<FrameActorBufferEntry>,
}

impl FrameActorBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[FrameActorBufferEntry] {
        &self.entries
    }

    pub fn entries_mut(&mut self) -> &mut Vec<FrameActorBufferEntry> {
        &mut self.entries
    }

    pub fn store_model(&mut self, model: Option<FrameKey>, file_name: &[u8]) {
        frm_act_buff_store_model(&mut self.entries, model, file_name);
    }

    pub fn find_model(&self, name: &[u8]) -> Option<usize> {
        frm_act_buff_find_model(&self.entries, name)
    }

    pub fn get_model(&mut self, name: &[u8]) -> Option<FrameKey> {
        frm_act_buff_get_model(&mut self.entries, name)
    }

    pub fn store_actor<B: FrmActBuffStoreBackend>(
        &mut self,
        backend: &mut B,
        actor: Option<FrameKey>,
        keep: [Option<FrameKey>; 2],
        release_frame: bool,
    ) -> bool {
        frm_act_buff_store_actor(&mut self.entries, backend, actor, keep, release_frame)
    }

    pub fn find_actor<F: Fn(FrameKey) -> i32>(
        &self,
        name: &[u8],
        actor_type: i32,
        actor_type_of: F,
    ) -> Option<usize> {
        frm_act_buff_find_actor(&self.entries, name, actor_type, actor_type_of)
    }

    pub fn take_actor<F: Fn(FrameKey) -> i32>(
        &mut self,
        name: &[u8],
        actor_type: i32,
        actor_type_of: F,
    ) -> Option<FrameActorBufferEntry> {
        frm_act_buff_take_actor(&mut self.entries, name, actor_type, actor_type_of)
    }

    /// Take back a buffered actor matching model filename `name` and
    /// `actor_type` (GAME `0x546280`, `C_mission::FrmActBuff_GetActor`).
    pub fn get_actor<B: FrmActBuffGetActorBackend>(
        &mut self,
        backend: &mut B,
        name: &[u8],
        actor_type: i32,
    ) -> Option<FrameKey> {
        frm_act_buff_get_actor(&mut self.entries, backend, name, actor_type)
    }
}

/// File-name tail after the last `\`, else the whole name (mafia-re
/// `game/mission/Mission.cpp:1884-1888,1911-1915`).
fn frame_actor_buffer_basename(file_name: &[u8]) -> &[u8] {
    match file_name.iter().rposition(|byte| *byte == b'\\') {
        Some(index) => &file_name[index + 1..],
        None => file_name,
    }
}

/// Keep a model between missions unless its pointer is kept already (GAME
/// 0x546010, mafia-re `game/mission/Mission.cpp:1895-1919`): a null model
/// returns early, a duplicate frame pointer returns early, otherwise a
/// model-only entry (`actor: None`, `release_frame: false`) is pushed under
/// the file-name tail.
pub fn frm_act_buff_store_model(
    buffer: &mut Vec<FrameActorBufferEntry>,
    model: Option<FrameKey>,
    file_name: &[u8],
) {
    let Some(model) = model else {
        return;
    };
    for entry in buffer.iter().rev() {
        if entry.frame == model {
            return;
        }
    }
    buffer.push(FrameActorBufferEntry {
        actor: None,
        frame: model,
        name: frame_actor_buffer_basename(file_name).to_vec(),
        release_frame: false,
    });
}

/// FUNCTION: GAME RVA 0x1463d0, VA 0x5463d0 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:1956-1970`, `C_mission::FrmActBuff_GetModel`).
/// Already ported in the frozen ledger as `ActorRegistry::take_frame`,
/// so this spelling carries no new function credit: same native, second
/// host spelling. Take back a stored model by file name. The buffer is searched from its
/// last entry; the first model-only entry (no actor) whose stored name
/// matches case-insensitively is unlinked with a back-swap and its model
/// returned. Actor entries never match. The native NULL-frame guard holds by
/// construction: [`frm_act_buff_store_model`] only admits `Some` models.
pub fn frm_act_buff_get_model(
    buffer: &mut Vec<FrameActorBufferEntry>,
    name: &[u8],
) -> Option<FrameKey> {
    frm_act_buff_find_model(buffer, name).map(|index| buffer.swap_remove(index).frame)
}

/// The entry [`frm_act_buff_get_model`] would take for `name`, with no
/// effect: the last model-only entry whose name matches case-insensitively.
pub fn frm_act_buff_find_model(buffer: &[FrameActorBufferEntry], name: &[u8]) -> Option<usize> {
    (0..buffer.len()).rev().find(|&index| {
        buffer[index].actor.is_none() && buffer[index].name.eq_ignore_ascii_case(name)
    })
}

/// Entry point of `C_mission::FrmActBuff_GetActor` (GAME VA `0x546280`,
/// RVA `0x146280`).
pub const FRM_ACT_BUFF_GET_ACTOR_ENTRY: u32 = 0x546280;
/// Native `ACTOR_PLAYER` type word (`2`, tested at Game.exe `0x546383`).
pub const BUFFERED_ACTOR_TYPE_PLAYER: i32 = 2;
/// Native `ACTOR_CAR` type word (`4`, tested at Game.exe `0x546388`).
pub const BUFFERED_ACTOR_TYPE_CAR: i32 = 4;
/// Native `ACTOR_ENTITY` type word (`27` = `0x1b`, tested at Game.exe `0x54638d`).
pub const BUFFERED_ACTOR_TYPE_ENTITY: i32 = 27;

/// Host effects for [`frm_act_buff_get_actor`] (GAME `0x546280`): reading the
/// actor's type word (`[actor + 0x10]`), calling `C_actor::Rebirth`
/// (`0x406dd0`), and dispatching the post-unlink type-specific revival
/// (`C_entity::ResetState` `0x507c80` -> `C_human::Activate` `0x58ac90` for
/// entities, `C_human::Activate` for players, `C_car::Reset(0.0f, true)`
/// `0x422be0` + `C_car::SetFuel(GetTankSize())` `0x4cb6e0` for cars).
pub trait FrmActBuffGetActorBackend {
    fn buffered_actor_type(&self, actor: FrameKey) -> i32;
    fn rebirth_buffered_actor(&mut self, actor: FrameKey);
    fn reset_buffered_entity_state(&mut self, actor: FrameKey);
    fn activate_buffered_human(&mut self, actor: FrameKey);
    fn reset_buffered_car_full_tank(&mut self, car: FrameKey);
}

/// Pure reverse search matching `C_mission::FrmActBuff_GetActor` (GAME
/// `0x546280`, `0x5462a6..0x5462dc`): returns the last buffer index whose
/// stored filename matches `name` case-insensitively (`_stricmp`), carries an
/// actor (`Some`), and has `actor_type_of(actor) == actor_type`.
pub fn frm_act_buff_find_actor<F: Fn(FrameKey) -> i32>(
    buffer: &[FrameActorBufferEntry],
    name: &[u8],
    actor_type: i32,
    actor_type_of: F,
) -> Option<usize> {
    (0..buffer.len()).rev().find(|&index| {
        let entry = &buffer[index];
        entry.name.eq_ignore_ascii_case(name)
            && entry
                .actor
                .is_some_and(|actor| actor_type_of(actor) == actor_type)
    })
}

/// Pure entry transfer for `C_mission::FrmActBuff_GetActor`: unlinks the last
/// matching buffered actor entry via native back-swap (`swap_remove`) and
/// returns the removed entry (actor + frame + name + release flag) without
/// running actor revival callbacks.
pub fn frm_act_buff_take_actor<F: Fn(FrameKey) -> i32>(
    buffer: &mut Vec<FrameActorBufferEntry>,
    name: &[u8],
    actor_type: i32,
    actor_type_of: F,
) -> Option<FrameActorBufferEntry> {
    let index = frm_act_buff_find_actor(buffer, name, actor_type, actor_type_of)?;
    Some(buffer.swap_remove(index))
}

/// FUNCTION: GAME RVA 0x146280, VA 0x546280 (mafia-re c894500,
/// `game/mission/Mission.cpp:1932-1961`, `C_mission::FrmActBuff_GetActor`):
/// searches `buffer` from back to front for an actor entry whose basename
/// matches `name` case-insensitively and whose actor type equals `actor_type`.
/// On a match: runs `Rebirth`, unlinks the entry with a back-swap
/// (`swap_remove`), then runs the type-specific revival (`ACTOR_ENTITY`:
/// `ResetState` + `Activate`; `ACTOR_PLAYER`: `Activate`; `ACTOR_CAR`:
/// `Reset(0.0f, true)` + `SetFuel(GetTankSize())`) and returns the actor.
pub fn frm_act_buff_get_actor<B: FrmActBuffGetActorBackend>(
    buffer: &mut Vec<FrameActorBufferEntry>,
    backend: &mut B,
    name: &[u8],
    actor_type: i32,
) -> Option<FrameKey> {
    let index = frm_act_buff_find_actor(buffer, name, actor_type, |actor| {
        backend.buffered_actor_type(actor)
    })?;
    let actor = buffer[index].actor?;
    backend.rebirth_buffered_actor(actor);
    let _removed = buffer.swap_remove(index);
    match backend.buffered_actor_type(actor) {
        BUFFERED_ACTOR_TYPE_ENTITY => {
            backend.reset_buffered_entity_state(actor);
            backend.activate_buffered_human(actor);
        }
        BUFFERED_ACTOR_TYPE_PLAYER => {
            backend.activate_buffered_human(actor);
        }
        BUFFERED_ACTOR_TYPE_CAR => {
            backend.reset_buffered_car_full_tank(actor);
        }
        _ => {}
    }
    Some(actor)
}

/// Actor-kind dispatch shared by the `FrmActBuff` store/take-back ports
/// (mafia-re pin 113b5b6, `game/mission/Mission.cpp:1867-1877,1973-1981,
/// 2010-2031`): `ACTOR_PLAYER`/`ACTOR_ENTITY` share the human arm,
/// `ACTOR_CAR` the car arm; every other kind skips deactivation but still
/// resets placement and stages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BufferedActorKind {
    Human,
    Car,
    Other,
}

/// Host effects for [`frm_act_buff_store_actor`]: the actor's frame (native
/// `actor->frame`, `None` is the native NULL), the model-type probe (native
/// `GetType() != FRAME_MODEL` refuses), the kind switch, the human/car
/// deactivation, the seat clearing, the placement reset and the model file
/// name whose tail becomes the entry name. Actor, car and model owners stay
/// behind the backend (DEFERRED).
pub trait FrmActBuffStoreBackend {
    fn buffered_actor_frame(&self, actor: FrameKey) -> Option<FrameKey>;
    fn buffered_frame_is_model(&self, frame: FrameKey) -> bool;
    fn buffered_actor_kind(&self, actor: FrameKey) -> BufferedActorKind;
    fn deactivate_buffered_human(&mut self, actor: FrameKey);
    fn deactivate_buffered_car(&mut self, car: FrameKey);
    fn clear_buffered_car_seats(&mut self, car: FrameKey);
    fn reset_buffered_placement(&mut self, actor: FrameKey);
    fn buffered_frame_file_name(&self, frame: FrameKey) -> Vec<u8>;
}

/// FUNCTION: GAME RVA 0x145ce0, VA 0x545ce0 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:1852-1893`, `C_mission::FrmActBuff_StoreActor`):
/// takes the actor out of the game first: a null actor, a null or non-model
/// frame, or one of the next mission's two reserved actors (`keep`) refuses;
/// an already buffered actor refuses. A human deactivates, a car deactivates
/// first and then empties its seats, every other kind only resets placement;
/// the entry keeps the actor, its frame, the file-name tail and the
/// `release_frame` flag. Returns whether the entry was pushed.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x145ce0`.
pub fn frm_act_buff_store_actor<B: FrmActBuffStoreBackend>(
    buffer: &mut Vec<FrameActorBufferEntry>,
    backend: &mut B,
    actor: Option<FrameKey>,
    keep: [Option<FrameKey>; 2],
    release_frame: bool,
) -> bool {
    let Some(actor) = actor else {
        return false;
    };
    let Some(frame) = backend.buffered_actor_frame(actor) else {
        return false;
    };
    if !backend.buffered_frame_is_model(frame) || keep.contains(&Some(actor)) {
        return false;
    }
    for entry in buffer.iter().rev() {
        if entry.actor == Some(actor) {
            return false;
        }
    }
    match backend.buffered_actor_kind(actor) {
        BufferedActorKind::Human => backend.deactivate_buffered_human(actor),
        BufferedActorKind::Car => {
            backend.deactivate_buffered_car(actor);
            backend.clear_buffered_car_seats(actor);
        }
        BufferedActorKind::Other => {}
    }
    backend.reset_buffered_placement(actor);
    let file_name = backend.buffered_frame_file_name(frame);
    buffer.push(FrameActorBufferEntry {
        actor: Some(actor),
        frame,
        name: frame_actor_buffer_basename(&file_name).to_vec(),
        release_frame,
    });
    true
}

/// Host effects for [`frm_act_buff_store_active_actor`]: the kind switch
/// (only cars need seat clearing plus deactivation) and the placement reset.
/// Actor and car owners stay behind the backend (DEFERRED).
pub trait FrmActBuffStoreActiveBackend {
    fn buffered_actor_kind(&self, actor: FrameKey) -> BufferedActorKind;
    fn clear_buffered_car_seats(&mut self, car: FrameKey);
    fn deactivate_buffered_car(&mut self, car: FrameKey);
    fn reset_buffered_placement(&mut self, actor: FrameKey);
}

/// FUNCTION: GAME RVA 0x1464d0, VA 0x5464d0 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:1972-1991`,
/// `C_mission::FrmActBuff_StoreActiveActor`): taken out of the game, as
/// `StoreActor` takes its actor: one of the next mission's two reserved
/// actors (`keep`) or an already active actor refuses. A car empties its
/// seats before it is deactivated; every actor resets placement and joins
/// the active list. Returns whether the actor was stored.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x1464d0`.
pub fn frm_act_buff_store_active_actor<B: FrmActBuffStoreActiveBackend>(
    active: &mut Vec<FrameKey>,
    backend: &mut B,
    actor: FrameKey,
    keep: [Option<FrameKey>; 2],
) -> bool {
    if keep.contains(&Some(actor)) {
        return false;
    }
    for entry in active.iter().rev() {
        if *entry == actor {
            return false;
        }
    }
    if backend.buffered_actor_kind(actor) == BufferedActorKind::Car {
        backend.clear_buffered_car_seats(actor);
        backend.deactivate_buffered_car(actor);
    }
    backend.reset_buffered_placement(actor);
    active.push(actor);
    true
}

/// Native `C_actor::GameDone` sink for [`frm_act_buff_remove_active_actor`].
/// The actor's own release stays with the mission owner (DEFERRED).
pub trait FrmActBuffRemoveActiveBackend {
    fn finish_buffered_active_actor(&mut self, actor: FrameKey);
}

/// FUNCTION: GAME RVA 0x1466e0, VA 0x5466e0 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:1993-2008`,
/// `C_mission::FrmActBuff_RemoveActiveActor`): the actor's `GameDone` first,
/// then it leaves the active list with the last one taking its place.
/// Returns whether the actor was active.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x1466e0`.
pub fn frm_act_buff_remove_active_actor<B: FrmActBuffRemoveActiveBackend>(
    active: &mut Vec<FrameKey>,
    backend: &mut B,
    actor: FrameKey,
) -> bool {
    for index in (0..active.len()).rev() {
        if active[index] == actor {
            backend.finish_buffered_active_actor(actor);
            active.swap_remove(index);
            return true;
        }
    }
    false
}

/// Host effects for [`frm_act_buff_is_active_actor`]: the car reset with a
/// full tank first (`Reset(0.0f, true)` plus `SetFuel(GetTankSize())`) and
/// the rebirth of every taken-back actor. Actor and car owners stay behind
/// the backend (DEFERRED).
pub trait FrmActBuffTakebackBackend {
    fn buffered_actor_kind(&self, actor: FrameKey) -> BufferedActorKind;
    fn reset_buffered_car(&mut self, car: FrameKey);
    fn rebirth_buffered_actor(&mut self, actor: FrameKey);
}

/// FUNCTION: GAME RVA 0x146770, VA 0x546770 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:2010-2031`,
/// `C_mission::FrmActBuff_IsActiveActor`): whether the actor was kept active
/// between missions: it leaves the list (the last one taking its place) and
/// is reborn, a car reset with its tank full first. Returns whether the
/// actor was active.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x146770`.
pub fn frm_act_buff_is_active_actor<B: FrmActBuffTakebackBackend>(
    active: &mut Vec<FrameKey>,
    backend: &mut B,
    actor: FrameKey,
) -> bool {
    for index in (0..active.len()).rev() {
        if active[index] == actor {
            if backend.buffered_actor_kind(actor) == BufferedActorKind::Car {
                backend.reset_buffered_car(actor);
            }
            backend.rebirth_buffered_actor(actor);
            active.swap_remove(index);
            return true;
        }
    }
    false
}

/// `S_actor_sound_buffer` entry (mafia-re pin 113b5b6,
/// `game/mission/Mission.h:108-115`): the kept actor, the sound's number and
/// the sound handle. Only the compared members participate; the actor's
/// takeover and the sound's release stay with their owners (DEFERRED).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActorSoundBufferEntry {
    pub actor: FrameKey,
    pub number: i32,
    pub sound: u32,
}

/// FUNCTION: GAME RVA 0x146830, VA 0x546830 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:2033-2047`,
/// `C_mission::FrmActBuff_StoreActorSound`): unless the actor has a sound of
/// that number kept already, the triple joins the buffer. Pure list
/// mechanics; no owner effects.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x146830`.
pub fn frm_act_buff_store_actor_sound(
    buffer: &mut Vec<ActorSoundBufferEntry>,
    actor: FrameKey,
    number: i32,
    sound: u32,
) {
    for entry in buffer.iter().rev() {
        if entry.actor == actor && entry.number == number {
            return;
        }
    }
    buffer.push(ActorSoundBufferEntry {
        actor,
        number,
        sound,
    });
}

/// FUNCTION: GAME RVA 0x146aa0, VA 0x546aa0 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:2049-2064`,
/// `C_mission::FrmActBuff_GetActorSound`): the entry leaves the buffer, the
/// last one taking its place. Returns the taken sound, `None` for no entry.
/// Pure list mechanics; no owner effects.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x146aa0`.
pub fn frm_act_buff_get_actor_sound(
    buffer: &mut Vec<ActorSoundBufferEntry>,
    actor: FrameKey,
    number: i32,
) -> Option<u32> {
    for index in (0..buffer.len()).rev() {
        if buffer[index].actor == actor && buffer[index].number == number {
            return Some(buffer.swap_remove(index).sound);
        }
    }
    None
}

/// Host effects for [`frm_act_buff_clear_all`]: the buffered entry's
/// teardown (the actor's `GameDone` plus `Release`, and the frame's
/// `Release` where the entry releases it), the model-only frame's release,
/// the active actor's `GameDone` and the buffered sound's release, each in
/// native order from the back of its list. Owners stay with the mission
/// (DEFERRED).
pub trait FrmActBuffClearBackend {
    fn teardown_buffered_entry(&mut self, actor: FrameKey, release_frame: bool, frame: FrameKey);
    fn release_buffered_frame(&mut self, frame: FrameKey);
    fn finish_buffered_active_actor(&mut self, actor: FrameKey);
    fn release_buffered_sound(&mut self, sound: u32);
}

/// FUNCTION: GAME RVA 0x146b70, VA 0x546b70 (mafia-re pin 113b5b6,
/// `game/mission/Mission.cpp:2066-2093`, `C_mission::FrmActBuff_ClearAll`):
/// each buffer from its last entry: the frame/actor buffer's names drop
/// with their entries (native `delete[]`), the active actors end and the
/// sounds release; every list ends up clear.
/// Reference-verified Game.exe code entry (explicit `FUNCTION: GAME` in
/// mafia-re pin 113b5b6); VA `0x400000 + 0x146b70`.
pub fn frm_act_buff_clear_all<B: FrmActBuffClearBackend>(
    buffer: &mut Vec<FrameActorBufferEntry>,
    active: &mut Vec<FrameKey>,
    sounds: &mut Vec<ActorSoundBufferEntry>,
    backend: &mut B,
) {
    while let Some(entry) = buffer.pop() {
        if let Some(actor) = entry.actor {
            backend.teardown_buffered_entry(actor, entry.release_frame, entry.frame);
        } else {
            backend.release_buffered_frame(entry.frame);
        }
    }
    while let Some(actor) = active.pop() {
        backend.finish_buffered_active_actor(actor);
    }
    while let Some(entry) = sounds.pop() {
        backend.release_buffered_sound(entry.sound);
    }
}

/// Native `C_car::SetOwner(NULL, seat, 0.0f)` sink for
/// [`frm_act_buff_clear_car_seats`]. Seat storage stays with the car owner
/// (DEFERRED).
pub trait ClearCarSeatsBackend {
    fn car_seat_count(&self, car: FrameKey) -> usize;
    fn clear_car_seat(&mut self, car: FrameKey, seat: usize);
}

/// Working name (no outline Game.exe entry is claimed; static helper,
/// mafia-re pin 113b5b6, `game/mission/Mission.cpp:1844-1850`,
/// `ClearCarSeats`): the car's seats emptied, from the last one. The
/// original is a static defined before its first caller (VC6 emits it after
/// `StoreActor`), so no Game.exe function entry is claimed here.
pub fn frm_act_buff_clear_car_seats<B: ClearCarSeatsBackend>(backend: &mut B, car: FrameKey) {
    let seats = backend.car_seat_count(car);
    for seat in (0..seats).rev() {
        backend.clear_car_seat(car, seat);
    }
}

/// `C_mission::__SceneErrFnc` routing contract (GAME 0x540fd0, mafia-re
/// `game/mission/Mission.cpp:694-701`). Marker-only: the load-screen
/// `cbLoadScene` owner stays deferred; only the pure filter is owned here.
///
/// Filtered loader messages (mafia-re `ls3df/I3D/I3D.h:294-298`): the game's
/// scene loader ignores both, and no loader of LS3DF sends them.
pub const SCENE_CALLBACK_ERROR: i32 = 0x10;
pub const SCENE_CALLBACK_LOG: i32 = 0x20;

/// Pure `__SceneErrFnc` predicate: every scene-loader message forwards to
/// `cbLoadScene` except `CBM_ERROR` and `CBM_LOG`.
pub fn scene_error_callback_forwards(message: i32) -> bool {
    message != SCENE_CALLBACK_ERROR && message != SCENE_CALLBACK_LOG
}

/// Host effect for the forwarded `cbLoadScene(msg, prm1, prm2, context)` call
/// (mafia-re `game/mission/Mission.cpp:700`, `game/ui/Load_progress.cpp:17-19`).
/// The load-screen owner stays with the caller.
pub trait SceneLoadCallbackSink {
    fn report_scene_callback(&mut self, message: i32, param1: u32, param2: u32);
}

/// Route one scene-loader callback through the `__SceneErrFnc` filter.
/// Returns whether the message reached the sink, with parameters unchanged.
pub fn forward_scene_callback<S: SceneLoadCallbackSink>(
    sink: &mut S,
    message: i32,
    param1: u32,
    param2: u32,
) -> bool {
    if scene_error_callback_forwards(message) {
        sink.report_scene_callback(message, param1, param2);
        true
    } else {
        false
    }
}

#[derive(Debug)]
pub struct MissionSceneLoadError {
    pub cursor: usize,
    /// Reached original instruction, not a standalone reconstructed function.
    pub entry: u32,
    pub detail: String,
    /// A header read that native `RAscend` also fails, which makes
    /// `C_mission::OpenBin` return OPENBIN_CORRUPTED (mafia-re
    /// Mission.cpp:901-908, `fail:` 1685-1694). Every other error is a host
    /// validation or unavailable-operation stop, not a native result.
    pub native_open_bin_corrupted: bool,
}
/// Raw scratch fields staged by this original object record. Option marks
/// an unwritten native stack value, not a fabricated zero initializer.
#[derive(Debug)]
pub struct MissionObjectFields {
    pub flags: u32,
    pub position: Option<[u32; 3]>,
    pub rotation: Option<[u32; 4]>,
    pub scale: [u32; 3],
    pub fallback_position: Option<[u32; 3]>,
    pub parent: Option<FrameReferenceId>,
    pub parent_name: Option<Vec<u8>>,
    pub geometry_build_result: Option<u32>,
    pub visual_subtype_request: Option<u32>,
    pub visual_subtype_current: Option<u32>,
    pub saved_lightmap_consumed: Option<usize>,
    pub saved_lightmap_result: Option<u32>,
}
impl Default for MissionObjectFields {
    fn default() -> Self {
        Self {
            flags: 0,
            position: None,
            rotation: None,
            scale: [1f32.to_bits(); 3],
            fallback_position: None,
            parent: None,
            parent_name: None,
            geometry_build_result: None,
            visual_subtype_request: None,
            visual_subtype_current: None,
            saved_lightmap_consumed: None,
            saved_lightmap_result: None,
        }
    }
}
/// Game-owned temporary geometry survives an unavailable reached read/Build.
/// Unwritten heap bytes are not exposed as invented initialized vertices.
#[derive(Debug)]
pub struct MissionOccluderGeometry {
    pub vertex_count: u32,
    pub vertices: Option<Vec<[u32; 3]>>,
    pub face_count: Option<u32>,
    pub faces: Option<Vec<[u16; 3]>>,
}
/// Actual Game-owned temporary arrays for the AREA Build caller. None in an
/// allocated element denotes bytes the original default constructor never wrote.
#[derive(Debug)]
pub struct MissionAreaGeometry {
    pub vertex_count: u32,
    pub vertices: Option<Vec<Option<[u32; 3]>>>,
    pub face_count: Option<u32>,
    pub faces: Option<Vec<Option<[u16; 3]>>>,
}
#[derive(Debug)]
pub struct MissionModelOpenRequest {
    pub model: FrameReferenceId,
    pub input_name: Vec<u8>,
    pub cache_name: Vec<u8>,
}
#[derive(Debug)]
pub struct PendingLightSectorLink {
    pub light: FrameReferenceId,
    pub name: Vec<u8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundLinkKind {
    Sector,
    Area,
}
#[derive(Debug)]
pub struct PendingSoundLink {
    pub sound: FrameReferenceId,
    pub name: Vec<u8>,
    pub kind: SoundLinkKind,
}
/// Completed object record provenance; independent of ambiguous frame names.
#[derive(Clone, Copy, Debug)]
pub struct LoadedSceneObject {
    pub model_epoch: Option<u64>,
    pub source_offset: usize,
    pub frame: Option<FrameReferenceId>,
}
/// `S_anim_model` entry (mafia-re `game/mission/Mission.cpp:1491-1497`,
/// GAME `0x546d30`): a scene model carrying an animation set at slot 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimatedSceneModel {
    pub model: FrameKey,
    pub game_model: bool,
}
/// `CT_TSHIFT` (`0xae03`) entry inside `CT_TSHIFTS` (`0xae02`)
/// (mafia-re `game/mission/Mission.cpp:1506-1542`): UV-scrolling mesh time
/// shift parameters and target frame name.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneTimeShift {
    pub flags: u16,
    pub u_speed: f32,
    pub v_speed: f32,
    pub frame_name: Vec<u8>,
}
/// `CT_WEATHER_PARAMS` (`0xaef0`) entry
/// (mafia-re `game/mission/Mission.cpp:1608-1617`): `(WS_PARAM, value)` pair
/// passed to `I3D_scene::SetWeatherSystemParam`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneWeatherParam {
    pub param: i32,
    pub value: u32,
}
/// State of one original scene2 invocation. The caller retains its real scene,
/// driver and resources; an error leaves their executed effects in place.
pub struct MissionSceneLoader {
    /// Host provenance for completed object records; this owns no frames.
    pub loaded_objects: Vec<LoadedSceneObject>,
    /// Scene models with an animation set at slot 0 (`C_mission::anim_models`).
    pub anim_models: Vec<AnimatedSceneModel>,
    /// Parsed `CT_TSHIFTS` (`0xae02`) / `CT_TSHIFT` (`0xae03`) entries.
    pub time_shifts: Vec<SceneTimeShift>,
    /// Parsed `CT_WEATHER_PARAMS` (`0xaef0`) `(param, value)` pairs.
    pub weather_params: Vec<SceneWeatherParam>,
    /// Parsed `CT_WEATHER_DUMMIES` (`0xaef1`) dummy frame names.
    pub weather_dummies: Vec<Vec<u8>>,
    pub scene: SceneKey,
    /// Source-only actors/programs use this loader's live map and arena.
    pub content: crate::mission_content_loading::MissionContentOwner,
    pub load_map: SceneLoadMapPrefix,
    pub camera: Option<CameraKey>,
    pub version: [Option<u16>; 2],
    /// Raw mission+0/+4 fields written by afff; no guessed semantic names.
    pub mission_words: [Option<u32>; 2],
    pub mission_far_range: Option<u32>,
    pub current_kind: u32,
    pub current_name: Vec<u8>,
    pub current_frame: Option<FrameReferenceId>,
    pub finished_objects: usize,
    pub cursor: usize,
    pub object_fields: MissionObjectFields,
    /// Host retention of a genuine unfinished factory creator reference.
    pub pending_factory_creator: Option<FrameReferenceId>,
    pub pending_occluder_geometry: Option<MissionOccluderGeometry>,
    pub pending_area_geometry: Option<MissionAreaGeometry>,
    pub pending_model_open: Option<MissionModelOpenRequest>,
    pub pending_light_sector_link: Option<PendingLightSectorLink>,
    /// Game's two temporary request arrays at stack +0x60 and +0x84.
    /// Their entries remain in insertion order until the final reverse walk.
    pub pending_sound_sector_links: Vec<PendingSoundLink>,
    pub pending_sound_area_links: Vec<PendingSoundLink>,
    pub pending_visual_replacement: Option<crate::visual_replacement::PendingVisualReplacement>,
    /// Optional host allocator for the reached object-factory SetName call.
    /// The default uses ModelArena's normal allocator. A failing allocator
    /// retains the native creator reference and the executed name prefix.
    factory_name_allocator: Option<FactoryNameAllocator>,
    entered: bool,
}
impl MissionSceneLoader {
    pub fn new(arena: &ModelArena, scene: SceneKey) -> Result<Self, SceneLoadMapError> {
        Ok(Self {
            scene,
            loaded_objects: Vec::new(),
            anim_models: Vec::new(),
            time_shifts: Vec::new(),
            weather_params: Vec::new(),
            weather_dummies: Vec::new(),
            content: crate::mission_content_loading::MissionContentOwner::default(),
            load_map: initialize_scene_load_map(arena, scene)?,
            camera: None,
            version: [None; 2],
            mission_words: [None; 2],
            mission_far_range: None,
            current_kind: 0,
            current_name: Vec::new(),
            current_frame: None,
            finished_objects: 0,
            cursor: 0,
            object_fields: MissionObjectFields::default(),
            pending_factory_creator: None,
            pending_occluder_geometry: None,
            pending_area_geometry: None,
            pending_model_open: None,
            pending_light_sector_link: None,
            pending_sound_sector_links: Vec::new(),
            pending_sound_area_links: Vec::new(),
            pending_visual_replacement: None,
            factory_name_allocator: None,
            entered: false,
        })
    }
    pub fn anim_models(&self) -> &[AnimatedSceneModel] {
        &self.anim_models
    }
    pub fn time_shifts(&self) -> &[SceneTimeShift] {
        &self.time_shifts
    }
    pub fn weather_params(&self) -> &[SceneWeatherParam] {
        &self.weather_params
    }
    pub fn weather_dummies(&self) -> &[Vec<u8>] {
        &self.weather_dummies
    }
    pub fn set_factory_name_allocator(
        &mut self,
        allocate: impl FnMut(usize) -> Result<Vec<u8>, crate::frame_fast_lookup::FastFrameError>
            + 'static,
    ) {
        self.factory_name_allocator = Some(Box::new(allocate));
    }
    fn error(&self, entry: u32, detail: impl Into<String>) -> MissionSceneLoadError {
        MissionSceneLoadError {
            cursor: self.cursor,
            entry,
            detail: detail.into(),
            native_open_bin_corrupted: false,
        }
    }
    /// Terminal host shutdown: dispose source actor/program owners and release
    /// outstanding visual creator references before scene/cache teardown.
    /// Non-owning map/current diagnostics may then be stale and cannot resume
    /// this invocation. An unavailable destructor retains the pending owner.
    pub fn release_pending_visual_replacement(
        &mut self,
        arena: &mut ModelArena,
    ) -> Result<(), crate::model_loading::ModelError> {
        self.entered = true;
        // Every caller already performs this terminal step before releasing the
        // scene. Source actors/programs must die while their real frames live.
        self.content
            .discard_terminal(arena)
            .map_err(crate::model_loading::ModelError::Asset)?;
        if let Some(pending) = self.pending_factory_creator {
            let key = FrameKey(pending.identity());
            if arena.lookup_reference(key) != pending {
                return Err(crate::model_loading::ModelError::UnknownFrame(key));
            }
            arena.release(key)?;
            self.pending_factory_creator = None;
        }
        if let Some(pending) = self.pending_visual_replacement {
            arena.release(pending.new)?;
            self.pending_visual_replacement = None;
        }
        self.anim_models.clear();
        self.time_shifts.clear();
        self.weather_params.clear();
        self.weather_dummies.clear();
        Ok(())
    }
    /// Executes camera setup before reading the LS header, then consumes fields
    /// in actual order. This currently stops at the first unavailable reached
    /// factory/field; it never jumps over objects to reach actor installation.
    pub fn load_prefix<S: SceneScreen>(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
        bytes: &[u8],
    ) -> Result<(), MissionSceneLoadError>
    where
        S::Error: std::fmt::Debug,
    {
        self.load_prefix_inner(
            driver,
            arena,
            resources,
            screen,
            projection,
            bytes,
            &mut None,
            &ProgramPatchTable::default(),
            None,
        )
    }
    /// Use the same cache owner/directories as startup and mission UnInit.
    pub fn load_prefix_with_model_cache<
        S: SceneScreen,
        B: crate::mission_resources::MissionCacheAllocator,
    >(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
        bytes: &[u8],
        caches: &mut crate::mission_resources::MissionCaches,
        installation: &lhr_assets::Installation,
        memory: &mut B,
    ) -> Result<(), MissionSceneLoadError>
    where
        S::Error: std::fmt::Debug,
        B::Error: std::fmt::Debug,
    {
        let mut open = |arena: &mut ModelArena, frame, name: &[u8], kind| match kind {
            ResourceOpenKind::Model => caches
                .open_static_model(
                    arena,
                    installation,
                    crate::model_loading::ModelKey(frame),
                    name,
                    memory,
                )
                .map_err(|e| format!("{e:?}")),
            ResourceOpenKind::Sound => {
                Err("sound cache owner is absent from this legacy model-only invocation".into())
            }
        };
        self.load_prefix_inner(
            driver,
            arena,
            resources,
            screen,
            projection,
            bytes,
            &mut Some(&mut open),
            &ProgramPatchTable::default(),
            Some(installation),
        )
    }
    /// Ordered static scene ingestion with the real model and sound cache
    /// owners. Both cache calls borrow the same MissionCaches and allocator.
    pub fn load_prefix_with_resource_cache<
        S: SceneScreen,
        B: crate::mission_resources::MissionCacheAllocator,
    >(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
        bytes: &[u8],
        caches: &mut crate::mission_resources::MissionCaches,
        installation: &lhr_assets::Installation,
        memory: &mut B,
    ) -> Result<(), MissionSceneLoadError>
    where
        S::Error: std::fmt::Debug,
        B::Error: std::fmt::Debug,
    {
        self.load_prefix_with_resource_cache_and_patches(
            driver,
            arena,
            resources,
            screen,
            projection,
            bytes,
            caches,
            installation,
            memory,
            &ProgramPatchTable::default(),
        )
    }
    /// Borrow the actual startup table for this entire ordered input. Mission
    /// content stores no table snapshot; each reached root reads this owner.
    pub fn load_prefix_with_resource_cache_and_patches<
        S: SceneScreen,
        B: crate::mission_resources::MissionCacheAllocator,
    >(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
        bytes: &[u8],
        caches: &mut crate::mission_resources::MissionCaches,
        installation: &lhr_assets::Installation,
        memory: &mut B,
        patches: &ProgramPatchTable,
    ) -> Result<(), MissionSceneLoadError>
    where
        S::Error: std::fmt::Debug,
        B::Error: std::fmt::Debug,
    {
        let mut open = |arena: &mut ModelArena, frame, name: &[u8], kind| match kind {
            ResourceOpenKind::Model => caches
                .open_static_model(
                    arena,
                    installation,
                    crate::model_loading::ModelKey(frame),
                    name,
                    memory,
                )
                .map_err(|e| format!("{e:?}")),
            ResourceOpenKind::Sound => {
                let sound = arena.sound_key(frame).map_err(|e| format!("{e:?}"))?;
                caches
                    .open_static_sound(arena, installation, sound, name, memory)
                    .map_err(|e| format!("{e:?}"))
            }
        };
        self.load_prefix_inner(
            driver,
            arena,
            resources,
            screen,
            projection,
            bytes,
            &mut Some(&mut open),
            patches,
            Some(installation),
        )
    }
    fn load_prefix_inner<S: SceneScreen>(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
        bytes: &[u8],
        resource_open: &mut Option<&mut ResourceOpenAdapter<'_>>,
        patches: &ProgramPatchTable,
        car_installation: Option<&lhr_assets::Installation>,
    ) -> Result<(), MissionSceneLoadError>
    where
        S::Error: std::fmt::Debug,
    {
        if self.entered {
            return Err(self.error(0x5414fa, "scene2 invocation already entered"));
        }
        self.entered = true;
        driver
            .validate_scene_domain(arena, resources, self.scene)
            .map_err(|e| self.error(0x5414fa, format!("{e:?}")))?;
        self.prepare_camera(driver, arena, resources, screen, projection)?;
        let mut input = MissionSceneInput::new(bytes).map_err(|e| {
            let mut error = self.error(0x54163b, e);
            error.native_open_bin_corrupted = MissionSceneInput::root_header_at_eof(bytes);
            error
        })?;
        self.cursor = input.cursor();
        let result = self.read_root(
            driver,
            arena,
            resources,
            screen,
            projection,
            &mut input,
            resource_open,
            patches,
            car_installation,
        );
        self.cursor = input.cursor();
        result.map_err(|(entry, detail)| {
            let mut error = self.error(entry, detail);
            error.native_open_bin_corrupted = input.native_header_eof();
            error
        })
    }
    fn prepare_camera<S: SceneScreen>(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
    ) -> Result<(), MissionSceneLoadError>
    where
        S::Error: std::fmt::Debug,
    {
        self.camera = arena
            .scene_active_camera(self.scene)
            .map_err(|e| self.error(0x541502, format!("{e:?}")))?;
        if self.camera.is_none() {
            let camera = match driver.create_camera_frame(arena, resources, self.scene, screen) {
                Ok(camera) => camera,
                Err(failure) => {
                    self.camera = failure.camera;
                    return Err(self.error(0x54151e, format!("{:?}", failure.error)));
                }
            };
            self.camera = Some(camera);
            arena
                .set_frame_name(camera.frame(), Some(b"GameCamera"))
                .map_err(|e| self.error(0x54152f, format!("{e:?}")))?;
            arena
                .scene_set_active_camera(self.scene, Some(camera))
                .map_err(|e| self.error(0x541539, format!("{e:?}")))?;
            arena
                .camera_set_direction(camera, [-1., f32::from_bits(0xbdcccccd), -1.], 0.)
                .map_err(|e| self.error(0x541569, format!("{e:?}")))?;
            arena
                .camera_set_position(camera, [10., 5., 10.])
                .map_err(|e| self.error(0x541595, format!("{e:?}")))?;
            arena
                .camera_set_range(camera, f32::from_bits(0x3d4ccccd), 250.)
                .map_err(|e| self.error(0x5415dd, format!("{e:?}")))?;
            self.mission_far_range = Some(250f32.to_bits());
            arena
                .camera_update(camera)
                .map_err(|e| self.error(0x5415e9, format!("{e:?}")))?;
            arena
                .release(camera.frame())
                .map_err(|e| self.error(0x5415ef, format!("{e:?}")))?;
        }
        let Some(camera) = self.camera else {
            return Err(self.error(0x5415f5, "missing active scene camera"));
        };
        arena
            .camera_set_orthographic(camera, false)
            .map_err(|e| self.error(0x5415f5, format!("{e:?}")))?;
        arena
            .camera_set_range(camera, f32::from_bits(0x3d4ccccd), 250.)
            .map_err(|e| self.error(0x541601, format!("{e:?}")))?;
        self.mission_far_range = Some(250f32.to_bits());
        game_camera_projection(
            arena,
            camera,
            screen,
            projection,
            f32::from_bits(0x3fc90fdb),
        )
        .map_err(|e| self.error(0x541615, e))?;
        arena
            .camera_update(camera)
            .map_err(|e| self.error(0x54161d, format!("{e:?}")))?;
        Ok(())
    }
    fn read_root<S: SceneScreen>(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        projection: GameCameraProjection,
        input: &mut MissionSceneInput<'_>,
        resource_open: &mut Option<&mut ResourceOpenAdapter<'_>>,
        patches: &ProgramPatchTable,
        car_installation: Option<&lhr_assets::Installation>,
    ) -> Result<(), (u32, String)>
    where
        S::Error: std::fmt::Debug,
    {
        while let Some(chunk) = input.next_chunk().map_err(|e| (0x5416df, e))? {
            match chunk.kind {
                1 => {
                    self.version[0] = Some(input.read_u16().map_err(|e| (0x5417e7, e))?);
                    self.version[1] = Some(input.read_u16().map_err(|e| (0x541859, e))?);
                }
                0xafff => {
                    let bytes = input.read(8).map_err(|e| (0x544cc3, e))?;
                    let [a0, a1, a2, a3, b0, b1, b2, b3]: [u8; 8] = bytes
                        .try_into()
                        .map_err(|_| (0x544cc3, "short 0xafff payload".to_string()))?;
                    self.mission_words = [
                        Some(u32::from_le_bytes([a0, a1, a2, a3])),
                        Some(u32::from_le_bytes([b0, b1, b2, b3])),
                    ];
                }
                0x3200 => {
                    input.read(12).map_err(|e| (0x5447c4, e))?;
                    arena
                        .scene_set_zero_field_220(self.scene)
                        .map_err(|e| (0x54481d, format!("{e:?}")))?;
                }
                0x3010..=0x3013 => {
                    let camera = self
                        .camera
                        .ok_or_else(|| (0x54187c, "missing active scene camera".into()))?;
                    match chunk.kind {
                        0x3012 => arena
                            .camera_set_orthographic(camera, true)
                            .map_err(|e| (0x54187c, format!("{e:?}")))?,
                        _ => {
                            let word = input.read_u32().map_err(|e| (0x5418ee, e))?;
                            let value = f32::from_bits(word);
                            match chunk.kind {
                                0x3010 => {
                                    game_camera_projection(arena, camera, screen, projection, value)
                                        .map_err(|e| (0x54196a, e))?
                                }
                                0x3011 => {
                                    arena
                                        .camera_set_range(camera, f32::from_bits(0x3d4ccccd), value)
                                        .map_err(|e| (0x54193e, format!("{e:?}")))?;
                                    self.mission_far_range = Some(word);
                                }
                                _ => arena
                                    .camera_set_ortho_scale(camera, value)
                                    .map_err(|e| (0x54191d, format!("{e:?}")))?,
                            }
                        }
                    }
                }
                0x3211 => {
                    let data = input.read(8).map_err(|e| (0x544715, e))?;
                    let [n0, n1, n2, n3, f0, f1, f2, f3]: [u8; 8] = data
                        .try_into()
                        .map_err(|_| (0x544715, "short 0x3211 backdrop range".to_string()))?;
                    let near = f32::from_bits(u32::from_le_bytes([n0, n1, n2, n3]));
                    let far = f32::from_bits(u32::from_le_bytes([f0, f1, f2, f3]));
                    let far = if far < 3000. { 3000. } else { far };
                    arena
                        .scene_set_backdrop_range(self.scene, near, far)
                        .map_err(|e| (0x54474f, format!("{e:?}")))?;
                }
                0x4000 => {
                    input.enter_current().map_err(|e| (0x54199c, e))?;
                    self.read_objects(driver, arena, resources, screen, input, resource_open)?;
                    input.leave_container().map_err(|e| (0x5446aa, e))?;
                    continue;
                }
                0xae02 => {
                    input.enter_current().map_err(|e| (0x544760, e))?;
                    self.read_time_shifts(input)?;
                    input.leave_container().map_err(|e| (0x544760, e))?;
                    continue;
                }
                0xae20 => {
                    let result = self.content.load_actors_with_car_resources(
                        chunk,
                        arena,
                        &mut self.load_map.map,
                        patches,
                        car_installation,
                    );
                    input
                        .advance_current_to(self.content.cursor)
                        .map_err(|e| (0x544a16, e))?;
                    result.map_err(|detail| (0x544a16, detail))?;
                }
                0xae50 => {
                    let result = self.content.load_programs(chunk, arena, patches);
                    input
                        .advance_current_to(self.content.cursor)
                        .map_err(|e| (0x544b92, e))?;
                    result.map_err(|detail| (0x544b92, detail))?;
                }
                0xaef0 => {
                    // Mission.cpp:1608-1617 (`CT_WEATHER_PARAMS` 0xaef0):
                    // reads `(i32 param, u32 value)` pairs while chunk.Size() > 0.
                    let end = chunk.offset + chunk.raw.len();
                    while input.cursor() < end {
                        let param = input.read_u32().map_err(|e| (0x544b92, e))? as i32;
                        let value = input.read_u32().map_err(|e| (0x544b92, e))?;
                        self.weather_params.push(SceneWeatherParam { param, value });
                    }
                }
                0xaef1 => {
                    // Mission.cpp:1618-1635 (`CT_WEATHER_DUMMIES` 0xaef1):
                    // reads i32 count, then `count` length-prefixed dummy frame names.
                    let count = input.read_u32().map_err(|e| (0x544b92, e))? as i32;
                    if count < 0 {
                        return Err((
                            0x544b92,
                            format!("CT_WEATHER_DUMMIES count {count} is negative"),
                        ));
                    }
                    for _ in 0..count {
                        let len = input.read_u32().map_err(|e| (0x544b92, e))? as i32;
                        if len < 0 {
                            return Err((
                                0x544b92,
                                format!("CT_WEATHER_DUMMIES name length {len} is negative"),
                            ));
                        }
                        if len == 0 {
                            continue;
                        }
                        let name = input
                            .read(len as usize)
                            .map_err(|e| (0x544b92, e))?
                            .to_vec();
                        self.weather_dummies.push(name);
                    }
                }
                _ => {
                    return Err((
                        0x541743,
                        format!("unavailable reached scene2 root arm {:04x}", chunk.kind),
                    ));
                }
            }
            input.close_current().map_err(|e| (0x404ce0, e))?;
        }
        self.resolve_deferred_sound_links(arena)?;
        Ok(())
    }
    fn read_time_shifts(&mut self, input: &mut MissionSceneInput<'_>) -> Result<(), (u32, String)> {
        // Mission.cpp:1506-1542 (`CT_TSHIFTS` 0xae02 / `CT_TSHIFT` 0xae03):
        // loops while chunk.Size() > 0, ascends each subchunk, reads u16 flags,
        // f32 u_speed, f32 v_speed, i32 len (0..=255), len bytes frame_name,
        // and descends every subchunk.
        while let Some(sub) = input.next_chunk().map_err(|e| (0x544760, e))? {
            if sub.kind == 0xae03 {
                let flags = input.read_u16().map_err(|e| (0x544760, e))?;
                let u_speed = f32::from_bits(input.read_u32().map_err(|e| (0x544760, e))?);
                let v_speed = f32::from_bits(input.read_u32().map_err(|e| (0x544760, e))?);
                let raw_len = input.read_u32().map_err(|e| (0x544760, e))? as i32;
                if !(0..=255).contains(&raw_len) {
                    return Err((
                        0x544760,
                        format!("CT_TSHIFT frame name length {raw_len} out of 0..=255 bounds"),
                    ));
                }
                let frame_name = input
                    .read(raw_len as usize)
                    .map_err(|e| (0x544760, e))?
                    .to_vec();
                self.time_shifts.push(SceneTimeShift {
                    flags,
                    u_speed,
                    v_speed,
                    frame_name,
                });
            }
            input.close_current().map_err(|e| (0x404ce0, e))?;
        }
        Ok(())
    }
    fn resolve_deferred_sound_links(
        &mut self,
        arena: &mut ModelArena,
    ) -> Result<(), (u32, String)> {
        // Game 0x544efb and 0x545030 walk separate vectors backwards after
        // scene object input. Missing/wrong-type targets are ignored there.
        for (kind, links) in [
            (SoundLinkKind::Sector, &self.pending_sound_sector_links),
            (SoundLinkKind::Area, &self.pending_sound_area_links),
        ] {
            for pending in links.iter().rev() {
                let sound_frame = FrameKey(pending.sound.identity());
                if arena.lookup_reference(sound_frame) != pending.sound {
                    return Err((0x544f9a, "stale deferred sound frame".into()));
                }
                let sound = arena
                    .sound_key(sound_frame)
                    .map_err(|e| (0x544f9a, format!("{e:?}")))?;
                let Some(target) = self.load_map.map.slot(&pending.name).flatten() else {
                    continue;
                };
                let frame = FrameKey(target.identity());
                if arena.lookup_reference(frame) != target {
                    return Err((0x544f81, "stale deferred sound target".into()));
                }
                let expected = if kind == SoundLinkKind::Sector {
                    FrameKind::Sector
                } else {
                    FrameKind::Area
                };
                if arena
                    .state(frame)
                    .map_err(|e| (0x544f81, format!("{e:?}")))?
                    .kind
                    != expected
                {
                    continue;
                }
                match kind {
                    SoundLinkKind::Sector => {
                        arena.add_sound_to_sector(crate::scene_ownership::SectorKey(frame), sound)
                    }
                    SoundLinkKind::Area => arena.add_sound_to_area(
                        arena
                            .area_key(frame)
                            .map_err(|e| (0x5450ca, format!("{e:?}")))?,
                        sound,
                    ),
                }
                .map_err(|e| {
                    (
                        if kind == SoundLinkKind::Sector {
                            0x54500f
                        } else {
                            0x5450c0
                        },
                        format!("{e:?}"),
                    )
                })?;
            }
        }
        self.pending_sound_sector_links.clear();
        self.pending_sound_area_links.clear();
        Ok(())
    }
    fn read_objects<S: SceneScreen>(
        &mut self,
        driver: &mut DriverSceneOwner,
        arena: &mut ModelArena,
        resources: &SceneResources,
        screen: &mut S,
        input: &mut MissionSceneInput<'_>,
        resource_open: &mut Option<&mut ResourceOpenAdapter<'_>>,
    ) -> Result<(), (u32, String)>
    where
        S::Error: std::fmt::Debug,
    {
        while let Some(chunk) = input.next_chunk().map_err(|e| (0x541a22, e))? {
            if chunk.kind != 0x4010 {
                return Err((
                    0x541a7b,
                    format!("unavailable object record {:04x}", chunk.kind),
                ));
            }
            self.current_kind = 0;
            self.current_frame = None;
            self.object_fields = MissionObjectFields::default();
            self.pending_occluder_geometry = None;
            input.enter_current().map_err(|e| (0x541ae4, e))?;
            while let Some(field) = input.next_chunk().map_err(|e| (0x541b36, e))? {
                match field.kind {
                    0x4011 => self.current_kind = input.read_u32().map_err(|e| (0x54225f, e))?,
                    0x10 => {
                        let bytes = input
                            .read(field.payload.len().min(999))
                            .map_err(|e| (0x541c0f, e))?;
                        let end = bytes.iter().position(|b| *b == 0).ok_or_else(|| {
                            (
                                0x541c20,
                                "unterminated object name beyond admitted stack-buffer domain"
                                    .into(),
                            )
                        })?;
                        self.current_name = bytes[..end].to_vec();
                        input.close_current().map_err(|e| (0x541c29, e))?;
                        let frame = self
                            .load_map
                            .map
                            .lookup_or_insert_null(&self.current_name)
                            .map_err(|e| {
                                (
                                    if self.current_kind == 0 {
                                        0x541c6b
                                    } else {
                                        0x541cc1
                                    },
                                    e,
                                )
                            })?;
                        if self.current_kind == 0 {
                            self.current_frame = frame;
                        } else if frame.is_none() {
                            let key = match self.current_kind {
                                12 => driver
                                    .create_occluder_frame(arena, resources, self.scene)
                                    .map_err(|e| (0x541d05, format!("{e:?}")))?
                                    .frame(),
                                3 => match driver
                                    .create_camera_frame(arena, resources, self.scene, screen)
                                {
                                    Ok(camera) => camera.frame(),
                                    Err(failure) => {
                                        self.pending_factory_creator = failure
                                            .camera
                                            .map(|camera| arena.lookup_reference(camera.frame()));
                                        return Err((0x541d05, format!("{:?}", failure.error)));
                                    }
                                },
                                4 => {
                                    match driver.create_sound_frame(arena, resources, self.scene) {
                                        Ok(sound) => sound.frame(),
                                        Err(failure) => {
                                            self.pending_factory_creator = failure
                                                .frame
                                                .map(|sound| arena.lookup_reference(sound.frame()));
                                            return Err((0x541d05, format!("{:?}", failure.error)));
                                        }
                                    }
                                }
                                14 => driver
                                    .create_area_frame(arena, resources, self.scene)
                                    .map_err(|e| (0x541d05, format!("{e:?}")))?
                                    .frame(),
                                6 => driver
                                    .create_dummy_frame(arena, resources, self.scene)
                                    .map_err(|e| (0x541d05, format!("{e:?}")))?,
                                2 => driver
                                    .create_light_frame(arena, resources, self.scene)
                                    .map_err(|e| (0x541d05, format!("{e:?}")))?,
                                9 => driver
                                    .create_model_frame(arena, resources, self.scene)
                                    .map_err(|e| (0x541d05, format!("{e:?}")))?
                                    .root(),
                                _ => {
                                    return Err((
                                        if self.current_kind == 1 {
                                            0x541cfe
                                        } else {
                                            0x541d05
                                        },
                                        format!(
                                            "unavailable original driver frame factory kind {}; null map slot retained",
                                            self.current_kind
                                        ),
                                    ));
                                }
                            };
                            self.pending_factory_creator = Some(arena.lookup_reference(key));
                            self.current_frame = Some(arena.lookup_reference(key));
                            if let Some(allocate) = self.factory_name_allocator.as_mut() {
                                arena
                                    .set_frame_name_with_allocator(
                                        key,
                                        Some(&self.current_name),
                                        allocate,
                                    )
                                    .map_err(|e| (0x541d2c, format!("{e:?}")))?;
                            } else {
                                arena
                                    .set_frame_name(key, Some(&self.current_name))
                                    .map_err(|e| (0x541d2c, format!("{e:?}")))?;
                            }
                            self.object_fields.flags |= 0x20000;
                            arena
                                .scene_add_frame(self.scene, key)
                                .map_err(|e| (0x541d47, format!("{e:?}")))?;
                            arena
                                .release(key)
                                .map_err(|e| (0x541d4e, format!("{e:?}")))?;
                            self.pending_factory_creator = None;
                            publish(arena, key, &mut self.load_map).map_err(|e| (0x541e0d, e))?;
                        }
                        continue;
                    }
                    0x20 | 0x2c | 0x2d => {
                        let raw = input.read(12).map_err(|e| {
                            (
                                match field.kind {
                                    0x20 => 0x541e52,
                                    0x2c => 0x541ea7,
                                    _ => 0x541f5a,
                                },
                                e,
                            )
                        })?;
                        let raw: [u8; 12] = raw
                            .try_into()
                            .map_err(|_| (0x541e52, "short object vector payload".to_string()))?;
                        let words = [
                            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                            u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                            u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
                        ];
                        input.close_current().map_err(|e| (0x404ce0, e))?;
                        match field.kind {
                            0x20 => {
                                self.object_fields.position = Some(words);
                                self.object_fields.flags |= 1;
                            }
                            0x2c => self.object_fields.fallback_position = Some(words),
                            _ => {
                                self.object_fields.scale = words;
                                self.object_fields.flags |= 4;
                            }
                        }
                        continue;
                    }
                    0x22 => {
                        let raw = input.read(16).map_err(|e| (0x541ef7, e))?;
                        let raw: [u8; 16] = raw
                            .try_into()
                            .map_err(|_| (0x541ef7, "short object rotation payload".to_string()))?;
                        let words = [
                            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                            u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                            u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
                            u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]),
                        ];
                        input.close_current().map_err(|e| (0x541f00, e))?;
                        self.object_fields.rotation = Some(words);
                        self.object_fields.flags |= 2;
                        continue;
                    }
                    0x4020 => {
                        self.read_parent(arena, input)?;
                        if input.current().is_none() {
                            continue;
                        }
                    }
                    0x4040 => {
                        self.read_light(arena, input)?;
                        if input.current().is_none() {
                            continue;
                        }
                    }
                    0x4050 => {
                        self.read_dummy_bound_box(arena, input)?;
                        continue;
                    }
                    0x4060 => {
                        self.read_sound(arena, input, resource_open)?;
                        if input.current().is_none() {
                            continue;
                        }
                    }
                    0x2012 => {
                        self.read_model_open(arena, input, resource_open)?;
                        if input.current().is_none() {
                            continue;
                        }
                    }
                    0xb151 => {
                        self.read_area_geometry(arena, input)?;
                        continue;
                    }
                    0xb110 => {
                        self.read_lensflare_parameters(arena, input)?;
                        continue;
                    }
                    0x4083 => self.read_occluder_geometry(arena, input)?,
                    0x4090 => {
                        self.read_visual_subtype(arena, input)?;
                        continue;
                    }
                    0x40a0 => {
                        self.read_saved_lightmaps(arena, input)?;
                        continue;
                    }
                    0xb401 => {
                        self.read_sector_sound(arena, input)?;
                        if input.current().is_none() {
                            continue;
                        }
                    }
                    0x4033 => {
                        let is_sound = match self.current_frame {
                            Some(frame) => {
                                let key = FrameKey(frame.identity());
                                if arena.lookup_reference(key) != frame {
                                    return Err((0x5445b4, "stale original object frame".into()));
                                }
                                arena
                                    .state(key)
                                    .map_err(|e| (0x5445b4, format!("{e:?}")))?
                                    .kind
                                    == FrameKind::Sound
                            }
                            None => false,
                        };
                        if !is_sound {
                            self.object_fields.flags |= 0x10000;
                        }
                    }
                    0xb100 => {}
                    _ => {
                        return Err((
                            0x541b89,
                            format!("unavailable reached object field {:04x}", field.kind),
                        ));
                    }
                }
                input.close_current().map_err(|e| (0x404ce0, e))?;
            }
            if let Some(frame) = self.current_frame {
                let key = FrameKey(frame.identity());
                if arena.lookup_reference(key) != frame {
                    return Err((0x54462d, "stale original object frame".into()));
                }
                if self.object_fields.flags & 0x10 != 0 {
                    if let Some(parent) = self.object_fields.parent {
                        let parent_key = FrameKey(parent.identity());
                        if arena.lookup_reference(parent_key) != parent {
                            return Err((0x5445de, "stale original parent frame".into()));
                        }
                        let _native_hresult = arena
                            .link_frame(key, Some(parent_key), 0)
                            .map_err(|e| (0x5445de, format!("{e:?}")))?;
                    }
                }
                if self.object_fields.flags & 1 != 0 {
                    let position = self
                        .object_fields
                        .position
                        .ok_or((0x5445f0, "position flag without initialized input".into()))?;
                    arena
                        .graph
                        .assign_position(key, position.map(f32::from_bits))
                        .map_err(|e| (0x5445f0, format!("{e:?}")))?;
                }
                if self.object_fields.flags & 2 != 0 {
                    let rotation = self
                        .object_fields
                        .rotation
                        .ok_or((0x544604, "rotation flag without initialized input".into()))?;
                    arena
                        .graph
                        .assign_rotation(
                            key,
                            SQuat {
                                wxyz: rotation.map(f32::from_bits),
                            },
                        )
                        .map_err(|e| (0x544604, format!("{e:?}")))?;
                }
                if self.object_fields.flags & 4 != 0 {
                    arena
                        .graph
                        .assign_scale(key, self.object_fields.scale.map(f32::from_bits))
                        .map_err(|e| (0x544618, format!("{e:?}")))?;
                }
                if self.object_fields.flags & 0x10000 != 0 {
                    arena
                        .set_frame_on(key, 0)
                        .map_err(|e| (0x54462a, format!("{e:?}")))?;
                }
                arena
                    .update_frame(key)
                    .map_err(|e| (0x544631, format!("{e:?}")))?;
                if arena
                    .state(key)
                    .map_err(|e| (0x544636, format!("{e:?}")))?
                    .kind
                    == FrameKind::Model
                {
                    let set = arena
                        .original_model_animation_set(crate::model_loading::ModelKey(key), 0)
                        .map_err(|e| (0x544645, format!("{e:?}")))?;
                    if set.is_some() {
                        self.anim_models.push(AnimatedSceneModel {
                            model: key,
                            game_model: false,
                        });
                    }
                }
            }
            if self.object_fields.flags & 0x20000 != 0 && self.object_fields.flags & 0x10 == 0 {
                if let Some(frame) = self.current_frame {
                    let key = FrameKey(frame.identity());
                    let world = arena
                        .graph
                        .world_matrix(key)
                        .map_err(|e| (0x544683, format!("{e:?}")))?;
                    let position = [world.elements[12], world.elements[13], world.elements[14]];
                    let _native_hresult = arena
                        .set_frame_sector_pos(self.scene, key, position)
                        .map_err(|e| (0x544683, format!("{e:?}")))?;
                }
            }
            self.loaded_objects.push(LoadedSceneObject {
                model_epoch: self.current_frame.and_then(|reference| {
                    arena
                        .lifecycle_epoch(crate::model_loading::ModelKey(FrameKey(
                            reference.identity(),
                        )))
                        .ok()
                }),
                source_offset: chunk.offset,
                frame: self.current_frame,
            });
            self.finished_objects += 1;
            input.leave_container().map_err(|e| (0x5446aa, e))?;
        }
        Ok(())
    }
    fn read_sound(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
        resource_open: &mut Option<&mut ResourceOpenAdapter<'_>>,
    ) -> Result<(), (u32, String)> {
        let Some(frame) = self.current_frame else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if arena.lookup_reference(key) != frame {
            return Err((0x542c55, "stale sound object frame".into()));
        }
        if arena
            .state(key)
            .map_err(|e| (0x542c5d, format!("{e:?}")))?
            .kind
            != FrameKind::Sound
        {
            return Ok(());
        }
        let sound = arena
            .sound_key(key)
            .map_err(|e| (0x542c5d, format!("{e:?}")))?;
        let audio = arena
            .host_sound_backend()
            .map_err(|e| (0x542c6f, format!("{e:?}")))?
            .audio
            .clone();
        // Keep the factory-issued incarnation across resource callbacks. Never
        // rebind an old frame number to a replacement sound in the mixer.
        let audio_id = arena
            .sound(sound)
            .map_err(|e| (0x542c6f, format!("{e:?}")))?
            .audio_id()
            .clone();
        audio
            .set_sound_enabled(&audio_id, false)
            .map_err(|e| (0x542c6f, e.to_string()))?;
        audio
            .set_sound_looping(&audio_id, false)
            .map_err(|e| (0x542c77, e.to_string()))?;
        input.enter_current().map_err(|e| (0x542c80, e))?;
        while let Some(field) = input.next_chunk().map_err(|e| (0x542c80, e))? {
            match field.kind {
                0x10 => {
                    let bytes = input
                        .read(field.payload.len().min(999))
                        .map_err(|e| (0x542dfb, e))?;
                    let end = bytes.iter().position(|&b| b == 0).ok_or((
                        0x542e0c,
                        "unterminated sound filename outside original buffer".into(),
                    ))?;
                    let name = bytes[..end].to_vec();
                    input.close_current().map_err(|e| (0x542e16, e))?;
                    if name.is_empty() {
                        continue;
                    }
                    let Some(open) = resource_open.as_mut() else {
                        return Err((
                            0x542e9a,
                            "original sound cache Open requires initialized host resource owner"
                                .into(),
                        ));
                    };
                    open(arena, key, &name, ResourceOpenKind::Sound).map_err(|e| (0x542e9a, e))?;
                    continue;
                }
                0x4061 | 0x4062 | 0x4063 | 0xb800 => {
                    let word = input.read_u32().map_err(|e| (0x542d95, e))?;
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    match field.kind {
                        0x4061 => audio.set_sound_kind_from_record(&audio_id, word),
                        0x4062 => audio.set_sound_volume(&audio_id, f32::from_bits(word)),
                        0x4063 => audio.set_sound_outside_volume(&audio_id, f32::from_bits(word)),
                        _ => audio.set_sound_frequency(&audio_id, f32::from_bits(word)),
                    }
                    .map_err(|e| (0x542dad, e.to_string()))?;
                    continue;
                }
                0x4064 => {
                    let raw = input.read(8).map_err(|e| (0x5432c4, e))?;
                    let raw: [u8; 8] = raw
                        .try_into()
                        .map_err(|_| (0x5432c4, "short sound cone payload".to_string()))?;
                    let args = [
                        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                        u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                    ];
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    audio
                        .set_sound_cone(&audio_id, args.map(f32::from_bits))
                        .map_err(|e| (0x5432c4, e.to_string()))?;
                    continue;
                }
                0x4065 => {
                    let raw = input.read(12).map_err(|e| (0x543111, e))?;
                    let raw: [u8; 12] = raw
                        .try_into()
                        .map_err(|_| (0x543111, "short sound range payload".to_string()))?;
                    let args = [
                        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                        u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                        u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
                        1.0f32.to_bits(),
                    ];
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    audio
                        .set_sound_range(&audio_id, args.map(f32::from_bits))
                        .map_err(|e| (0x5431c6, e.to_string()))?;
                    continue;
                }
                0x4068 => {
                    let raw = input.read(16).map_err(|e| (0x5435ac, e))?;
                    let raw: [u8; 16] = raw
                        .try_into()
                        .map_err(|_| (0x5435ac, "short sound extended range payload".to_string()))?;
                    let args = [
                        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                        u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                        u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
                        u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]),
                    ];
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    audio
                        .set_sound_range(&audio_id, args.map(f32::from_bits))
                        .map_err(|e| (0x5435ad, e.to_string()))?;
                    continue;
                }
                0x4066 => {
                    audio
                        .set_sound_looping(&audio_id, true)
                        .map_err(|e| (0x5432d1, e.to_string()))?;
                }
                0xb200 | 0xb201 => {
                    let bytes = input
                        .read(field.payload.len().min(999))
                        .map_err(|e| (0x54365d, e))?;
                    let end = bytes.iter().position(|&b| b == 0).ok_or((
                        0x543671,
                        "unterminated sound link name outside original buffer".into(),
                    ))?;
                    let name = bytes[..end].to_vec();
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    let kind = if field.kind == 0xb200 {
                        SoundLinkKind::Sector
                    } else {
                        SoundLinkKind::Area
                    };
                    self.link_sound_or_defer(arena, sound, frame, name, kind)?;
                    continue;
                }
                _ => {} // 0x4067 and other tags take the original close/skip arm.
            }
            input.close_current().map_err(|e| (0x404ce0, e))?;
        }
        input.leave_container().map_err(|e| (0x54393f, e))?;
        self.object_fields.flags |= 0x40;
        audio
            .set_sound_enabled(&audio_id, true)
            .map_err(|e| (0x54394f, e.to_string()))?;
        Ok(())
    }

    fn link_sound_or_defer(
        &mut self,
        arena: &mut ModelArena,
        sound: crate::frame_sound::SoundKey,
        reference: FrameReferenceId,
        name: Vec<u8>,
        kind: SoundLinkKind,
    ) -> Result<(), (u32, String)> {
        let target = self.load_map.map.slot(&name).flatten();
        if let Some(target) = target {
            let frame = FrameKey(target.identity());
            if arena.lookup_reference(frame) != target {
                return Err((0x5436d5, "stale sound link map frame".into()));
            }
            let type_matches = arena
                .state(frame)
                .map_err(|e| (0x5436d5, format!("{e:?}")))?
                .kind
                == match kind {
                    SoundLinkKind::Sector => FrameKind::Sector,
                    SoundLinkKind::Area => FrameKind::Area,
                };
            if type_matches {
                match kind {
                    SoundLinkKind::Sector => {
                        arena.add_sound_to_sector(crate::scene_ownership::SectorKey(frame), sound)
                    }
                    SoundLinkKind::Area => arena.add_sound_to_area(
                        arena
                            .area_key(frame)
                            .map_err(|e| (0x5438c6, format!("{e:?}")))?,
                        sound,
                    ),
                }
                .map_err(|e| {
                    (
                        if kind == SoundLinkKind::Sector {
                            0x5436e2
                        } else {
                            0x5438c6
                        },
                        format!("{e:?}"),
                    )
                })?;
                return Ok(());
            }
        }
        let pending = PendingSoundLink {
            sound: reference,
            name,
            kind,
        };
        let list = if kind == SoundLinkKind::Sector {
            &mut self.pending_sound_sector_links
        } else {
            &mut self.pending_sound_area_links
        };
        list.try_reserve(1)
            .map_err(|_| (0x548040, "sound link request allocation failed".into()))?;
        list.push(pending);
        Ok(())
    }

    fn read_parent(
        &mut self,
        arena: &ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        if self.current_frame.is_none() {
            return Ok(());
        }
        input.enter_current().map_err(|e| (0x54230d, e))?;
        let child = input
            .next_chunk()
            .map_err(|e| (0x5422cf, e))?
            .ok_or((0x5422cf, "short original parent nested header".into()))?;
        if child.kind == 0x10 {
            let bytes = input
                .read(child.payload.len().min(999))
                .map_err(|e| (0x542376, e))?;
            let end = bytes.iter().position(|&x| x == 0).ok_or((
                0x542387,
                "unterminated parent name outside admitted buffer domain".into(),
            ))?;
            let name = bytes[..end].to_vec();
            input.close_current().map_err(|e| (0x542390, e))?;
            self.object_fields.parent_name = Some(name.clone());
            let parent = self
                .load_map
                .map
                .lookup_or_insert_null(&name)
                .map_err(|e| (0x5423c4, e))?;
            if let Some(parent) = parent {
                let key = FrameKey(parent.identity());
                if arena.lookup_reference(key) != parent || arena.frame(key).is_err() {
                    return Err((0x5423e3, "stale parent map frame".into()));
                }
                self.object_fields.parent = Some(parent);
                self.object_fields.flags |= 0x10;
            } else if let Some(position) = self.object_fields.fallback_position {
                self.object_fields.position = Some(position);
            }
        } else {
            input.close_current().map_err(|e| (0x5424bb, e))?;
        }
        input.close_container().map_err(|e| (0x5424c0, e))?;
        Ok(())
    }
    fn read_dummy_bound_box(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        // Game5439bc reads+closes even when there is no frame or its type is
        // not DUMMY. Only the later Game546d10 helper writes the derived box.
        let raw = input.read(24).map_err(|e| (0x5439d6, e))?;
        let raw: [u8; 24] = raw
            .try_into()
            .map_err(|_| (0x5439d6, "short dummy bound box payload".to_string()))?;
        let bounds = std::array::from_fn(|row| {
            std::array::from_fn(|axis| {
                let at = (row * 3 + axis) * 4;
                f32::from_bits(u32::from_le_bytes([
                    raw[at],
                    raw[at + 1],
                    raw[at + 2],
                    raw[at + 3],
                ]))
            })
        });
        input.close_current().map_err(|e| (0x5439df, e))?;
        if let Some(frame) = self.current_frame {
            let key = FrameKey(frame.identity());
            if arena.lookup_reference(key) != frame {
                return Err((0x5439e4, "stale dummy box frame".into()));
            }
            if arena
                .state(key)
                .map_err(|e| (0x5439f6, format!("{e:?}")))?
                .kind
                == FrameKind::Dummy
            {
                arena
                    .set_dummy_bound_box(key, bounds)
                    .map_err(|e| (0x543a06, format!("{e:?}")))?;
            }
        }
        Ok(())
    }
    fn read_area_geometry(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        if let Some(frame) = self.current_frame {
            let key = FrameKey(frame.identity());
            if arena.lookup_reference(key) != frame {
                return Err((0x543d4d, "stale AREA geometry frame".into()));
            }
            if arena
                .state(key)
                .map_err(|e| (0x543d4d, format!("{e:?}")))?
                .kind
                == FrameKind::Area
            {
                let count = input.read_u32().map_err(|e| (0x543d6c, e))?;
                self.pending_area_geometry = Some(MissionAreaGeometry {
                    vertex_count: count,
                    vertices: None,
                    face_count: None,
                    faces: None,
                });
                // Explicit host allocation quota, not a native count rejection.
                if count > 1_000_000 {
                    return Err((
                        0x543d7e,
                        "AREA temporary vertex allocation outside host quota".into(),
                    ));
                }
                let mut vertices = Vec::new();
                vertices.try_reserve_exact(count as usize).map_err(|_| {
                    (
                        0x543d7e,
                        "AREA temporary vertex allocation unavailable".into(),
                    )
                })?;
                vertices.resize(count as usize, None);
                self.pending_area_geometry
                    .as_mut()
                    .ok_or_else(|| (0x543d7e, "missing pending AREA geometry".into()))?
                    .vertices = Some(vertices);
                let bytes = (count as usize)
                    .checked_mul(12)
                    .ok_or((0x543dc2, "AREA vertex read extent".into()))?;
                let raw = input.read(bytes).map_err(|e| (0x543dc2, e))?;
                for (destination, raw) in self
                    .pending_area_geometry
                    .as_mut()
                    .ok_or_else(|| (0x543dc2, "missing pending AREA geometry".into()))?
                    .vertices
                    .as_mut()
                    .ok_or_else(|| (0x543dc2, "missing pending AREA vertices".into()))?
                    .iter_mut()
                    .zip(raw.as_chunks::<12>().0)
                {
                    *destination = Some([
                        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                        u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                        u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
                    ]);
                }
                let count = input.read_u32().map_err(|e| (0x543ddc, e))?;
                self.pending_area_geometry
                    .as_mut()
                    .ok_or_else(|| (0x543ddc, "missing pending AREA geometry".into()))?
                    .face_count = Some(count);
                if count > 1_000_000 {
                    return Err((
                        0x543dee,
                        "AREA temporary face allocation outside host quota".into(),
                    ));
                }
                let mut faces = Vec::new();
                faces.try_reserve_exact(count as usize).map_err(|_| {
                    (
                        0x543dee,
                        "AREA temporary face allocation unavailable".into(),
                    )
                })?;
                faces.resize(count as usize, None);
                self.pending_area_geometry
                    .as_mut()
                    .ok_or_else(|| (0x543dee, "missing pending AREA geometry".into()))?
                    .faces = Some(faces);
                let bytes = (count as usize)
                    .checked_mul(6)
                    .ok_or((0x543e0a, "AREA face read extent".into()))?;
                let raw = input.read(bytes).map_err(|e| (0x543e0a, e))?;
                for (destination, raw) in self
                    .pending_area_geometry
                    .as_mut()
                    .ok_or_else(|| (0x543e0a, "missing pending AREA geometry".into()))?
                    .faces
                    .as_mut()
                    .ok_or_else(|| (0x543e0a, "missing pending AREA faces".into()))?
                    .iter_mut()
                    .zip(raw.as_chunks::<6>().0)
                {
                    *destination = Some([
                        u16::from_le_bytes([raw[0], raw[1]]),
                        u16::from_le_bytes([raw[2], raw[3]]),
                        u16::from_le_bytes([raw[4], raw[5]]),
                    ]);
                }
                let pending = self
                    .pending_area_geometry
                    .as_ref()
                    .ok_or_else(|| (0x543e24, "missing pending AREA geometry".into()))?;
                let vertices = pending
                    .vertices
                    .as_ref()
                    .ok_or_else(|| (0x543e24, "missing pending AREA vertices".into()))?
                    .iter()
                    .map(|v| {
                        v.ok_or_else(|| (0x543e24, "incomplete AREA vertex data".into()))
                            .map(|coords| coords.map(f32::from_bits))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let faces = pending
                    .faces
                    .as_ref()
                    .ok_or_else(|| (0x543e24, "missing pending AREA faces".into()))?
                    .iter()
                    .map(|f| f.ok_or_else(|| (0x543e24, "incomplete AREA face data".into())))
                    .collect::<Result<Vec<_>, _>>()?;
                let area = arena
                    .area_key(key)
                    .map_err(|e| (0x543e24, format!("{e:?}")))?;
                let result = arena
                    .area_build(area, &vertices, &faces)
                    .map_err(|e| (0x543e24, format!("{e:?}")))?;
                self.object_fields.geometry_build_result = Some(result as u32);
                // Deleting the temporary vertices precedes deleting the faces.
                self.pending_area_geometry = None;
                self.object_fields.flags |= 0x100000;
            }
        }
        input.close_current().map_err(|e| (0x543e47, e))?;
        Ok(())
    }
    fn read_occluder_geometry(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        let Some(frame) = self.current_frame else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if arena.lookup_reference(key) != frame {
            return Err((0x543bb6, "stale occluder geometry frame".into()));
        }
        if arena
            .state(key)
            .map_err(|e| (0x543bb6, format!("{e:?}")))?
            .kind
            != FrameKind::Occluder
        {
            return Ok(());
        }
        let count = input.read_u32().map_err(|e| (0x543bd5, e))?;
        self.pending_occluder_geometry = Some(MissionOccluderGeometry {
            vertex_count: count,
            vertices: None,
            face_count: None,
            faces: None,
        });
        let bytes = usize::try_from(count)
            .ok()
            .and_then(|n| n.checked_mul(12))
            .ok_or((
                0x543be7,
                "occluder vertex extent outside host domain".into(),
            ))?;
        let raw = input.read(bytes).map_err(|e| (0x543c2b, e))?;
        let vertices = raw
            .as_chunks::<12>()
            .0
            .iter()
            .map(|raw| {
                [
                    u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]),
                    u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]),
                    u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]),
                ]
            })
            .collect::<Vec<_>>();
        self.pending_occluder_geometry
            .as_mut()
            .ok_or_else(|| (0x543c2b, "missing pending occluder geometry".into()))?
            .vertices = Some(vertices);
        let count = input.read_u32().map_err(|e| (0x543c45, e))?;
        self.pending_occluder_geometry
            .as_mut()
            .ok_or_else(|| (0x543c45, "missing pending occluder geometry".into()))?
            .face_count = Some(count);
        let bytes = usize::try_from(count)
            .ok()
            .and_then(|n| n.checked_mul(6))
            .ok_or((0x543c57, "occluder face extent outside host domain".into()))?;
        let raw = input.read(bytes).map_err(|e| (0x543c73, e))?;
        let faces = raw
            .as_chunks::<6>()
            .0
            .iter()
            .map(|raw| {
                [
                    u16::from_le_bytes([raw[0], raw[1]]),
                    u16::from_le_bytes([raw[2], raw[3]]),
                    u16::from_le_bytes([raw[4], raw[5]]),
                ]
            })
            .collect::<Vec<_>>();
        self.pending_occluder_geometry
            .as_mut()
            .ok_or_else(|| (0x543c73, "missing pending occluder geometry".into()))?
            .faces = Some(faces);
        let pending = self
            .pending_occluder_geometry
            .as_ref()
            .ok_or_else(|| (0x543c8d, "missing pending occluder geometry".into()))?;
        let vertices = pending
            .vertices
            .as_ref()
            .ok_or_else(|| (0x543c8d, "missing pending occluder vertices".into()))?
            .iter()
            .map(|value| value.map(f32::from_bits))
            .collect::<Vec<_>>();
        let faces = pending
            .faces
            .as_ref()
            .ok_or_else(|| (0x543c8d, "missing pending occluder faces".into()))?;
        let occluder = arena
            .occluder_key(key)
            .map_err(|e| (0x543c8d, format!("{e:?}")))?;
        let result = arena
            .occluder_build(occluder, &vertices, faces)
            .map_err(|e| (0x543c8d, format!("{e:?}")))?;
        self.object_fields.geometry_build_result = Some(result);
        self.pending_occluder_geometry = None;
        self.object_fields.flags |= 0x200;
        Ok(())
    }
    /// Game543a10 first reads/closes the DWORD chunk through548490, before
    /// checking the current frame. A null/nonvisual frame takes its real skip.
    fn read_visual_subtype(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        let requested = input.read_u32().map_err(|e| (0x548490, e))?;
        self.object_fields.visual_subtype_request = Some(requested);
        input.close_current().map_err(|e| (0x54855d, e))?;
        let Some(frame) = self.current_frame else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if arena.lookup_reference(key) != frame {
            return Err((0x543a25, "stale original visual frame".into()));
        }
        let kind = arena
            .state(key)
            .map_err(|e| (0x543a25, format!("{e:?}")))?
            .kind;
        if !matches!(
            kind,
            FrameKind::Mesh | FrameKind::Projector | FrameKind::Singlemesh
        ) {
            return Ok(());
        }
        let current = arena
            .owned_object_visual_type(key)
            .map_err(|e| (0x543a35, format!("{e:?}")))?;
        self.object_fields.visual_subtype_current = Some(current);
        if current == requested {
            return Ok(());
        }
        let new = match arena
            .create_owned_object_visual_with_permissive(requested, arena.permissive_original_data())
        {
            Ok(Some(new)) => new,
            Ok(None) => return Ok(()),
            Err(error) => {
                self.pending_visual_replacement =
                    error
                        .created
                        .map(|new| crate::visual_replacement::PendingVisualReplacement {
                            old: key,
                            new,
                            entry: 0x543a4b,
                        });
                return Err((0x543a4b, format!("{:?}", error.error)));
            }
        };
        self.pending_visual_replacement =
            Some(crate::visual_replacement::PendingVisualReplacement {
                old: key,
                new,
                entry: 0x543a5c,
            });
        // Host availability errors retain the real new allocation and creator
        // reference. They are not an invented negative native Duplicate result.
        arena
            .duplicate_owned_object_visual(new, key)
            .map_err(|e| (0x543a5c, format!("{e:?}")))?;
        if let Some(pending) = self.pending_visual_replacement.as_mut() {
            pending.entry = 0x543a76;
        }
        let parent = arena
            .links(key)
            .map_err(|e| (0x543a69, format!("{e:?}")))?
            .parent;
        arena
            .link_frame(new, parent, 0)
            .map_err(|e| (0x543a76, format!("{e:?}")))?;
        if let Some(pending) = self.pending_visual_replacement.as_mut() {
            pending.entry = 0x543a94;
        }
        while let Some(child) = arena
            .links(key)
            .map_err(|e| (0x543a7b, format!("{e:?}")))?
            .child
        {
            arena
                .link_frame(child, Some(new), 0)
                .map_err(|e| (0x543a94, format!("{e:?}")))?;
        }
        if let Some(pending) = self.pending_visual_replacement.as_mut() {
            pending.entry = 0x543aa6;
        }
        arena
            .update_frame(new)
            .map_err(|e| (0x543aa6, format!("{e:?}")))?;
        if let Some(pending) = self.pending_visual_replacement.as_mut() {
            pending.entry = 0x543ab1;
        }
        arena
            .link_frame(key, None, 0)
            .map_err(|e| (0x543ab1, format!("{e:?}")))?;
        if let Some(pending) = self.pending_visual_replacement.as_mut() {
            pending.entry = 0x543adc;
        }
        let name = arena.frame(key).map_err(|e| (0x543ab6, format!("{e:?}")))?;
        let name = if name.name_is_null {
            Vec::new()
        } else {
            name.name_bytes.clone()
        };
        let reference = arena.lookup_reference(new);
        self.load_map
            .map
            .publish_loaded_frame(arena, &name, reference)
            .map_err(|e| (0x543adc, e))?;
        self.load_map.publications.push(LoadMapPublication {
            name,
            frame: reference,
        });
        let mut parent = arena
            .links(new)
            .map_err(|e| (0x543afb, format!("{e:?}")))?
            .parent;
        let mut owner = None;
        while let Some(ancestor) = parent {
            if arena
                .state(ancestor)
                .map_err(|e| (0x543b08, format!("{e:?}")))?
                .kind
                == FrameKind::Model
            {
                owner = Some(crate::model_loading::ModelKey(ancestor));
                break;
            }
            parent = arena
                .links(ancestor)
                .map_err(|e| (0x543afb, format!("{e:?}")))?
                .parent;
        }
        if let Some(model) = owner {
            if let Some(pending) = self.pending_visual_replacement.as_mut() {
                pending.entry = 0x543b16;
            }
            arena
                .delete_frame(model, key)
                .map_err(|e| (0x543b16, format!("{e:?}")))?;
            if let Some(pending) = self.pending_visual_replacement.as_mut() {
                pending.entry = 0x543b1d;
            }
            arena
                .add_frame(model, new)
                .map_err(|e| (0x543b1d, format!("{e:?}")))?;
        } else {
            if let Some(pending) = self.pending_visual_replacement.as_mut() {
                pending.entry = 0x543b2d;
            }
            arena
                .scene_delete_frame(self.scene, key)
                .map_err(|e| (0x543b2d, format!("{e:?}")))?;
            if let Some(pending) = self.pending_visual_replacement.as_mut() {
                pending.entry = 0x543b37;
            }
            arena
                .scene_add_frame(self.scene, new)
                .map_err(|e| (0x543b37, format!("{e:?}")))?;
        }
        self.current_frame = Some(reference);
        self.object_fields.flags |= 0x400;
        if let Some(pending) = self.pending_visual_replacement.as_mut() {
            pending.entry = 0x543b4e;
        }
        arena
            .release(new)
            .map_err(|e| (0x543b4e, format!("{e:?}")))?;
        self.pending_visual_replacement = None;
        Ok(())
    }
    /// Game543b55..543ba7 ignores the native Load return and sets bit0x400.
    /// Host availability failures retain the consumed input/resource prefix and
    /// remain explicit; they do not become invented native negative results.
    fn read_saved_lightmaps(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        let version = self.version[0].ok_or((
            0x543b55,
            "saved lighting requires original version header".into(),
        ))?;
        if version as i16 >= 3 {
            if let Some(frame) = self.current_frame {
                let key = FrameKey(frame.identity());
                if arena.lookup_reference(key) != frame {
                    return Err((0x543b66, "stale saved-lighting frame".into()));
                }
                let kind = arena
                    .state(key)
                    .map_err(|e| (0x543b66, format!("{e:?}")))?
                    .kind;
                if matches!(
                    kind,
                    FrameKind::Mesh | FrameKind::Projector | FrameKind::Singlemesh
                ) && arena
                    .owned_object_visual_type(key)
                    .map_err(|e| (0x543b72, format!("{e:?}")))?
                    == crate::visual_replacement::LIT_OBJECT_VISUAL
                {
                    let object = arena
                        .frame_object_resources(key)
                        .map_err(|e| (0x543b8d, format!("{e:?}")))?
                        .ok_or((0x543b8d, "missing saved-lighting resource owner".into()))?;
                    let field = input
                        .current()
                        .ok_or((0x543b86, "missing saved-lighting field".into()))?;
                    let permissive = arena.permissive_original_data();
                    let result = arena.visual_resource_owner_mut().map_err(|e| (0x543b8d, format!("{e:?}")))?
                        .load_saved_lightmaps_native(object, field.payload,
                            crate::loaded_visual_resources::SavedLightmapLoadContext::TrueColorRgba8);
                    let consumed = match &result {
                        Ok(outcome) => outcome.consumed,
                        Err(failure) => failure.consumed,
                    };
                    self.object_fields.saved_lightmap_consumed = Some(consumed);
                    input.read(consumed).map_err(|e| (0x543b8d, e))?;
                    match result {
                        Ok(outcome) => {
                            self.object_fields.saved_lightmap_result =
                                Some(outcome.native_result as u32);
                            self.object_fields.flags |= 0x400;
                        }
                        Err(failure)
                            if permissive
                                && matches!(
                                    failure.error,
                                    crate::loaded_visual_resources::LoadedVisualError::SavedLighting(
                                        _
                                    )
                                ) =>
                        {
                            // Match original Game.exe (Mission.cpp:1424-1431),
                            // which ignores I3D_lit_object::Load's return code,
                            // sets bit 0x400, and descends out of CT_LIGHTMAP.
                            self.object_fields.flags |= 0x400;
                        }
                        Err(failure) => return Err((0x543b8d, format!("{:?}", failure.error))),
                    }
                }
            }
        }
        input.close_current().map_err(|e| (0x543ba2, e))?;
        Ok(())
    }

    fn read_model_open(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
        resource_open: &mut Option<&mut ResourceOpenAdapter<'_>>,
    ) -> Result<(), (u32, String)> {
        let Some(frame) = self.current_frame else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if arena.lookup_reference(key) != frame {
            return Err((0x541fa1, "stale original model frame".into()));
        }
        if arena
            .state(key)
            .map_err(|e| (0x541fa9, format!("{e:?}")))?
            .kind
            != FrameKind::Model
        {
            return Ok(());
        }
        let field = input
            .current()
            .ok_or((0x541fff, "missing current model filename field".into()))?;
        let bytes = input
            .read(field.payload.len().min(999))
            .map_err(|e| (0x541fff, e))?;
        let end = bytes.iter().position(|&x| x == 0).ok_or((
            0x542010,
            "unterminated model name outside admitted buffer domain".into(),
        ))?;
        let name = bytes[..end].to_vec();
        input.close_current().map_err(|e| (0x542019, e))?;
        if name.is_empty() {
            return Err((
                0x542081,
                "original empty-model SceneRemoveFrame/refcount branch unavailable".into(),
            ));
        }
        let mut cache_name = name.clone();
        if let Some(dot) = cache_name.iter().rposition(|&x| x == b'.') {
            cache_name.truncate(dot);
        }
        cache_name.extend_from_slice(b".i3d");
        self.pending_model_open = Some(MissionModelOpenRequest {
            model: frame,
            input_name: name,
            cache_name,
        });
        let Some(open) = resource_open.as_mut() else {
            return Err((
                0x54220a,
                "original C_I3D_model_cache::Open4087e0 resource loading unavailable".into(),
            ));
        };
        let model = crate::model_loading::ModelKey(key);
        let requested = &self
            .pending_model_open
            .as_ref()
            .ok_or_else(|| (0x54220a, "missing pending model open request".into()))?
            .cache_name;
        let result = open(arena, model.root(), requested, ResourceOpenKind::Model)
            .map_err(|e| (0x54220a, e))?;
        if result >= 0 {
            let mut stack = Vec::new();
            if let Some(child) = arena
                .links(key)
                .map_err(|e| (0x54222c, format!("{e:?}")))?
                .child
            {
                stack.push(child);
            }
            let mut visited = HashSet::new();
            while let Some(frame) = stack.pop() {
                if !visited.insert(frame.0) || visited.len() > 65_536 {
                    return Err((0x54222c, "invalid model enumeration hierarchy".into()));
                }
                let links = arena
                    .links(frame)
                    .map_err(|e| (0x54222c, format!("{e:?}")))?;
                publish(arena, frame, &mut self.load_map).map_err(|e| (0x5455e0, e))?;
                if let Some(next) = links.next {
                    stack.push(next);
                }
                if let Some(child) = links.child {
                    stack.push(child);
                }
            }
        }
        self.pending_model_open = None;
        Ok(())
    }
    fn read_light(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        let Some(frame) = self.current_frame else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if arena.lookup_reference(key) != frame {
            return Err((0x542554, "stale original light frame".into()));
        }
        if arena
            .state(key)
            .map_err(|e| (0x542554, format!("{e:?}")))?
            .kind
            != FrameKind::Light
        {
            return Ok(());
        }
        arena
            .release_light_sectors(key)
            .map_err(|e| (0x542579, format!("{e:?}")))?;
        input.enter_current().map_err(|e| (0x54254c, e))?;
        while let Some(field) = input.next_chunk().map_err(|e| (0x5425d4, e))? {
            match field.kind {
                0x4041 | 0x4042 | 0x4045 => {
                    let entry = match field.kind {
                        0x4041 => 0x542689,
                        0x4042 => 0x542659,
                        _ => 0x5429fa,
                    };
                    let mut word = input.read_u32().map_err(|e| (entry, e))?;
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    match field.kind {
                        0x4041 => arena
                            .graph
                            .set_light_type(key, word)
                            .map_err(|e| (0x5426a3, format!("{e:?}")))?,
                        0x4042 => arena
                            .graph
                            .set_light_diffuse_power(key, f32::from_bits(word))
                            .map_err(|e| (0x542673, format!("{e:?}")))?,
                        _ => {
                            let major = self.version[0].ok_or((
                                0x542a08,
                                "light mode requires original version header".into(),
                            ))? as i16;
                            let minor = self.version[1].ok_or((
                                0x542a1d,
                                "light mode requires original version header".into(),
                            ))? as i16;
                            if i32::from(major)
                                .wrapping_mul(100)
                                .wrapping_add(i32::from(minor))
                                < 510
                            {
                                word |= 0x40;
                            }
                            arena
                                .graph
                                .set_light_mode(key, word)
                                .map_err(|e| (0x542a38, format!("{e:?}")))?;
                        }
                    }
                    continue;
                }
                0x26 => {
                    let bytes = input.read(12).map_err(|e| (0x5426b9, e))?;
                    let bytes: [u8; 12] = bytes
                        .try_into()
                        .map_err(|_| (0x5426b9, "short light diffuse payload".to_string()))?;
                    let color = std::array::from_fn(|n| {
                        f32::from_bits(u32::from_le_bytes([
                            bytes[n * 4],
                            bytes[n * 4 + 1],
                            bytes[n * 4 + 2],
                            bytes[n * 4 + 3],
                        ]))
                    });
                    input.close_current().map_err(|e| (0x5426c2, e))?;
                    arena
                        .graph
                        .set_light_diffuse(key, color)
                        .map_err(|e| (0x5426fd, format!("{e:?}")))?;
                    continue;
                }
                0x4043 | 0x4044 => {
                    let bytes = input.read(8).map_err(|e| {
                        (
                            if field.kind == 0x4043 {
                                0x54276a
                            } else {
                                0x542aa5
                            },
                            e,
                        )
                    })?;
                    let bytes: [u8; 8] = bytes.try_into().map_err(|_| {
                        (
                            if field.kind == 0x4043 {
                                0x54276a
                            } else {
                                0x542aa5
                            },
                            "short light cone/range payload".to_string(),
                        )
                    })?;
                    let mut values: [f32; 2] = std::array::from_fn(|n| {
                        f32::from_bits(u32::from_le_bytes([
                            bytes[n * 4],
                            bytes[n * 4 + 1],
                            bytes[n * 4 + 2],
                            bytes[n * 4 + 3],
                        ]))
                    });
                    input.close_current().map_err(|e| (0x404ce0, e))?;
                    if field.kind == 0x4043 {
                        arena
                            .graph
                            .set_light_cone(key, values[0], values[1])
                            .map_err(|e| (0x542804, format!("{e:?}")))?;
                    } else {
                        if values[0] <= f32::from_bits(0x322bcc77) {
                            values[0] = f32::from_bits(0x3dcccccd);
                        }
                        if values[1] <= values[0] {
                            values[1] = crate::native_matrix::checked_f32_add(
                                values[0],
                                f32::from_bits(0x3dcccccd),
                            )
                            .map_err(|e| (0x542b66, format!("{e:?}")))?;
                        }
                        arena
                            .graph
                            .set_light_range(key, values[0], values[1])
                            .map_err(|e| (0x542b87, format!("{e:?}")))?;
                    }
                    continue;
                }
                0x4046 => {
                    let bytes = input
                        .read(field.payload.len().min(999))
                        .map_err(|e| (0x5428f8, e))?;
                    let end = bytes.iter().position(|&x| x == 0).ok_or((
                        0x542909,
                        "unterminated light sector name outside admitted buffer domain".into(),
                    ))?;
                    let name = bytes[..end].to_vec();
                    input.close_current().map_err(|e| (0x542912, e))?;
                    let target = self
                        .load_map
                        .map
                        .lookup_or_insert_null(&name)
                        .map_err(|e| (0x542946, e))?;
                    let sector = if let Some(target) = target {
                        let sector = FrameKey(target.identity());
                        if arena.lookup_reference(sector) != target {
                            return Err((0x542965, "stale original light sector reference".into()));
                        }
                        (arena
                            .state(sector)
                            .map_err(|e| (0x54296c, format!("{e:?}")))?
                            .kind
                            == FrameKind::Sector)
                            .then_some(sector)
                    } else {
                        None
                    };
                    if let Some(sector) = sector {
                        arena
                            .sector_add_light(crate::scene_ownership::SectorKey(sector), key)
                            .map_err(|e| (0x542979, format!("{e:?}")))?;
                    } else {
                        let mut name = name;
                        name.push(0);
                        self.pending_light_sector_link =
                            Some(PendingLightSectorLink { light: frame, name });
                        return Err((
                            0x5429e0,
                            "original deferred light-sector request collection unavailable".into(),
                        ));
                    }
                    continue;
                }
                _ => {} // Original default closes this unknown nested field.
            }
            input.close_current().map_err(|e| (0x5428a5, e))?;
        }
        input.leave_container().map_err(|e| (0x542b99, e))?;
        self.object_fields.flags |= 0x20;
        Ok(())
    }
    fn read_sector_sound(
        &mut self,
        arena: &mut ModelArena,
        input: &mut MissionSceneInput<'_>,
    ) -> Result<(), (u32, String)> {
        let Some(frame) = self.current_frame else {
            return Ok(());
        };
        let key = FrameKey(frame.identity());
        if arena.lookup_reference(key) != frame {
            return Err((0x54431e, "stale sector sound frame".into()));
        }
        if arena
            .state(key)
            .map_err(|e| (0x54431e, format!("{e:?}")))?
            .kind
            != FrameKind::Sector
        {
            return Ok(());
        }
        input.enter_current().map_err(|e| (0x54432b, e))?;
        while let Some(field) = input
            .next_chunk_ascend_unchecked()
            .map_err(|e| (0x544378, e))?
        {
            let data = if matches!(field.kind, 20 | 21) {
                {
                    let data = input.read(12).map_err(|e| (0x54443b, e))?;
                    let data: [u8; 12] = data
                        .try_into()
                        .map_err(|_| (0x54443b, "short sector sound pan payload".to_string()))?;
                    SectorSoundInput::Pan([
                        u32::from_le_bytes([data[0], data[1], data[2], data[3]]),
                        u32::from_le_bytes([data[4], data[5], data[6], data[7]]),
                        u32::from_le_bytes([data[8], data[9], data[10], data[11]]),
                    ])
                }
            } else {
                SectorSoundInput::Scalar(input.read_u32().map_err(|e| (0x5444a7, e))?)
            };
            let _native_hresult = arena
                .set_sector_sound_data(
                    crate::scene_ownership::SectorKey(key),
                    i32::from(field.kind),
                    data,
                )
                .map_err(|e| (0x5444b9, format!("{e:?}")))?;
            input.close_current().map_err(|e| (0x544540, e))?;
        }
        input.leave_container().map_err(|e| (0x54454a, e))?;
        // The caller's enclosing close_current is not needed after entering a
        // container: its actual extent has already been consumed and closed.
        Ok(())
    }
}

fn game_camera_projection<S: SceneScreen>(
    arena: &mut ModelArena,
    camera: CameraKey,
    screen: &mut S,
    projection: GameCameraProjection,
    input: f32,
) -> Result<(), String>
where
    S::Error: std::fmt::Debug,
{
    let fov = projection.fov(input)?;
    arena
        .camera_set_fov(camera, fov)
        .map_err(|e| format!("{e:?}"))?;
    let width = screen.screen_sx().map_err(|e| format!("{e:?}"))?;
    let width = GameCameraProjection::width_single(width);
    let height = screen.screen_sy().map_err(|e| format!("{e:?}"))?;
    let aspect = projection.aspect(width, height);
    arena
        .camera_set_aspect_ratio(camera, aspect)
        .map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver_scene::{DriverSceneContext, DriverSceneScreen, NativeSceneSoundDriver};
    use crate::itexture::{
        CpuTextureStorage, TextureImageError, TextureImageSource, TextureResources,
    };
    struct Screen {
        calls: Vec<&'static str>,
    }
    impl SceneScreen for Screen {
        type Error = ();
        fn screen_sy(&mut self) -> Result<i32, ()> {
            self.calls.push("sy");
            Ok(600)
        }
        fn screen_sx(&mut self) -> Result<i32, ()> {
            self.calls.push("sx");
            Ok(800)
        }
    }
    impl DriverSceneScreen for Screen {
        fn viewport_rectangle(&mut self) -> Result<[i32; 4], ()> {
            Ok([0, 0, 800, 600])
        }
    }
    struct MissingImages;
    impl TextureImageSource for MissingImages {
        fn read_image(&mut self, _: &[u8]) -> Result<Vec<u8>, TextureImageError> {
            Err(TextureImageError::Missing)
        }
    }
    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &((payload.len() + 6) as u32).to_le_bytes(),
            payload,
        ]
        .concat()
    }
    fn lensflare_fixture(arena: &mut ModelArena) -> (crate::model_loading::ModelKey, FrameKey) {
        let mut frame = crate::model_loading::tests::frame(1, None, [0.; 3]);
        frame.visual = Some(6);
        frame.lensflare = Some(lhr_assets::LensflareRecord { glows: vec![] });
        let model = arena.create_model().unwrap();
        let source = std::sync::Arc::new(lhr_assets::Model {
            materials: vec![],
            frames: vec![frame],
        });
        let key = arena
            .load_parsed_into_model(model, source)
            .unwrap()
            .frames()[0];
        static NEXT_DIRECTORY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "lhr-lens-scalars-{}-{}",
            std::process::id(),
            NEXT_DIRECTORY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let installation = lhr_assets::Installation::open(&directory).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        std::fs::remove_dir(&directory).unwrap();
        (model, key)
    }
    #[test]
    fn lensflare_fields_apply_ordered_live_stores_and_duplicate_excludes_intensity() {
        with_scene(|_, arena, _, _, scene| {
            let (model, key) = lensflare_fixture(arena);
            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader.version[0] = Some(5);
            loader.current_frame = Some(arena.lookup_reference(key));
            let fields = [
                (0xb112, 2.),
                (0xb113, 0.25),
                (0xb114, -1.75),
                (0xb115, 3.),
                (0xb116, 4.),
                (0xb117, 5.),
                (0xb112, -0.),
            ];
            let children = fields
                .into_iter()
                .flat_map(|(k, v): (u16, f32)| chunk(k, &v.to_le_bytes()))
                .collect::<Vec<_>>();
            let bytes = chunk(0x4c53, &chunk(0xb110, &children));
            let mut input = MissionSceneInput::new(&bytes).unwrap();
            input.next_chunk().unwrap();
            loader.read_lensflare_parameters(arena, &mut input).unwrap();
            assert_eq!(input.cursor(), bytes.len());
            assert!(input.current().is_none());
            assert_eq!(loader.object_fields.flags & 0x400, 0x400);
            let parameters = arena.state(key).unwrap().lensflare_parameters.unwrap();
            assert_eq!(parameters.size.to_bits(), (-0.0f32).to_bits());
            assert_eq!(parameters.intensity, 0.25);
            assert_eq!(parameters.test_interval, u32::MAX);
            assert_eq!(
                (parameters.fade_in, parameters.fade_out, parameters.range),
                (3., 4., 5.)
            );
            let destination = arena.create_model().unwrap();
            arena
                .duplicate_pristine_cache_model(destination, model)
                .unwrap();
            let copy = arena.model(destination).unwrap().frames[0];
            let copied = arena.state(copy).unwrap().lensflare_parameters.unwrap();
            assert_eq!(copied.intensity, 1.);
            assert_eq!(copied.size.to_bits(), parameters.size.to_bits());
            assert_eq!(
                (
                    copied.test_interval,
                    copied.fade_in,
                    copied.fade_out,
                    copied.range
                ),
                (u32::MAX, 3., 4., 5.)
            );
            arena.release(destination.root()).unwrap();
            arena.release(model.root()).unwrap();
        });
    }
    /// A child header cut off at end of file inside a loop whose native
    /// RAscend result is ignored (Mission.cpp:1278) is a host decode stop,
    /// never OPENBIN_CORRUPTED; the same bytes through the checked reader are.
    #[test]
    fn lensflare_header_eof_is_not_native_open_bin_corruption() {
        with_scene(|_, arena, _, _, scene| {
            let (model, key) = lensflare_fixture(arena);
            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader.version[0] = Some(5);
            loader.current_frame = Some(arena.lookup_reference(key));
            let mut children = chunk(0xb112, &7f32.to_le_bytes());
            children.extend([1, 2, 3]);
            let bytes = chunk(0x4c53, &chunk(0xb110, &children));
            let mut input = MissionSceneInput::new(&bytes).unwrap();
            input.next_chunk().unwrap();
            let (entry, _) = loader
                .read_lensflare_parameters(arena, &mut input)
                .unwrap_err();
            assert_eq!(entry, 0x543ec7);
            assert!(!input.native_header_eof());
            let mut checked = MissionSceneInput::new(&bytes).unwrap();
            checked.next_chunk().unwrap();
            checked.enter_current().unwrap();
            checked.next_chunk().unwrap();
            checked.close_current().unwrap();
            assert!(checked.next_chunk().is_err());
            assert!(checked.native_header_eof());
            arena.release(model.root()).unwrap();
        });
    }
    /// The sector sound-data loops ignore RAscend's result natively
    /// (Mission.cpp:1224, 1244), so a header cut off at end of file stays a
    /// host decode stop.
    #[test]
    fn sector_sound_header_eof_is_not_native_open_bin_corruption() {
        with_scene(|_, arena, _, _, scene| {
            let primary = arena.scene(scene).unwrap().sectors[0];
            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader.current_frame = Some(arena.lookup_reference(primary.0));
            let bytes = chunk(0x4c53, &chunk(0xb200, &[1, 2, 3]));
            let mut input = MissionSceneInput::new(&bytes).unwrap();
            input.next_chunk().unwrap();
            let (entry, _) = loader.read_sector_sound(arena, &mut input).unwrap_err();
            assert_eq!(entry, 0x544378);
            assert!(!input.native_header_eof());
        });
    }
    #[test]
    fn lensflare_short_fields_keep_prior_writes_and_exact_cursor() {
        with_scene(|_, arena, _, _, scene| {
            let (model, key) = lensflare_fixture(arena);
            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader.version[0] = Some(5);
            loader.current_frame = Some(arena.lookup_reference(key));
            let entries = [0x543f3f, 0x543f6d, 0x543f9b, 0x543fce, 0x544008, 0x544042];
            for (index, entry) in entries.into_iter().enumerate() {
                for length in 0..4 {
                    let children = [
                        chunk(0xb112, &7f32.to_le_bytes()),
                        chunk(0xb112 + index as u16, &[0; 4][..length]),
                    ]
                    .concat();
                    let bytes = chunk(0x4c53, &chunk(0xb110, &children));
                    let mut input = MissionSceneInput::new(&bytes).unwrap();
                    input.next_chunk().unwrap();
                    let error = loader
                        .read_lensflare_parameters(arena, &mut input)
                        .unwrap_err();
                    assert_eq!(error.0, entry);
                    assert_eq!(input.cursor(), 28);
                    assert_eq!(input.current().unwrap().kind, 0xb112 + index as u16);
                    assert_eq!(
                        arena.state(key).unwrap().lensflare_parameters.unwrap().size,
                        7.
                    );
                    assert_eq!(loader.object_fields.flags & 0x400, 0x400);
                }
            }
            arena.release(model.root()).unwrap();
        });
    }
    #[test]
    fn lensflare_skip_guards_and_unknown_or_numeric_failures_preserve_prefix() {
        with_scene(|_, arena, _, _, scene| {
            let (model, key) = lensflare_fixture(arena);
            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            for (frame, version) in [
                (None, None),
                (Some(arena.lookup_reference(key)), Some(4)),
                (Some(arena.lookup_reference(key)), Some(0x8000)),
            ] {
                loader.current_frame = frame;
                loader.version[0] = version;
                let bytes = chunk(0x4c53, &chunk(0xb110, &[1, 2, 3]));
                let mut input = MissionSceneInput::new(&bytes).unwrap();
                input.next_chunk().unwrap();
                loader.read_lensflare_parameters(arena, &mut input).unwrap();
                assert_eq!(input.cursor(), bytes.len());
                assert_eq!(loader.object_fields.flags, 0);
            }
            loader.current_frame = Some(arena.lookup_reference(key));
            loader.version[0] = Some(5);
            for (kind, value, entry) in [(0xb118, 1f32, 0x543f24), (0xb117, f32::NAN, 0x544050)] {
                let children = [
                    chunk(0xb112, &9f32.to_le_bytes()),
                    chunk(kind, &value.to_le_bytes()),
                ]
                .concat();
                let bytes = chunk(0x4c53, &chunk(0xb110, &children));
                let mut input = MissionSceneInput::new(&bytes).unwrap();
                input.next_chunk().unwrap();
                assert_eq!(
                    loader
                        .read_lensflare_parameters(arena, &mut input)
                        .unwrap_err()
                        .0,
                    entry
                );
                assert_eq!(input.cursor(), if kind == 0xb118 { 28 } else { 32 });
                assert_eq!(input.current().is_some(), kind == 0xb118);
                assert_eq!(
                    arena.state(key).unwrap().lensflare_parameters.unwrap().size,
                    9.
                );
                assert_eq!(
                    arena
                        .state(key)
                        .unwrap()
                        .lensflare_parameters
                        .unwrap()
                        .range,
                    300.
                );
            }
            arena.release(model.root()).unwrap();
        });
    }
    fn prefix_input() -> Vec<u8> {
        let sector = chunk(
            0x4010,
            &[
                chunk(0x10, b"Primary sector\0"),
                chunk(
                    0xb401,
                    &[
                        chunk(0, &0.5f32.to_bits().to_le_bytes()),
                        chunk(22, &0x12345678u32.to_le_bytes()),
                        chunk(
                            20,
                            &[
                                1f32.to_bits().to_le_bytes(),
                                2f32.to_bits().to_le_bytes(),
                                3f32.to_bits().to_le_bytes(),
                            ]
                            .concat(),
                        ),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let blocked = chunk(
            0x4010,
            &[
                chunk(0x4011, &10u32.to_le_bytes()),
                chunk(0x10, b"blocked\0"),
                chunk(0x20, &[0; 12]),
            ]
            .concat(),
        );
        chunk(
            0x4c53,
            &[
                chunk(1, &[5u16.to_le_bytes(), 1u16.to_le_bytes()].concat()),
                chunk(
                    0xafff,
                    &[0x11223344u32.to_le_bytes(), 0x55667788u32.to_le_bytes()].concat(),
                ),
                chunk(0x3200, &[1; 12]),
                chunk(0x3010, &1f32.to_bits().to_le_bytes()),
                chunk(0x3011, &500f32.to_bits().to_le_bytes()),
                chunk(
                    0x3211,
                    &[
                        0.1f32.to_bits().to_le_bytes(),
                        1000f32.to_bits().to_le_bytes(),
                    ]
                    .concat(),
                ),
                chunk(0x4000, &[sector, blocked].concat()),
            ]
            .concat(),
        )
    }
    #[test]
    fn ordered_prefix_uses_live_driver_camera_sector_and_retains_factory_boundary() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Absent,
                )
                .unwrap();
            screen.calls.clear();
            let mut loader = match MissionSceneLoader::new(&arena, scene) {
                Ok(x) => x,
                Err(e) => panic!("{}", e.detail),
            };
            let bytes = prefix_input();
            let error = loader
                .load_prefix(
                    &mut driver,
                    &mut arena,
                    &resources,
                    &mut screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            let end_name = bytes.windows(8).position(|v| v == b"blocked\0").unwrap() + 8;
            assert_eq!(error.cursor, end_name, "{error:?}");
            assert_eq!(error.entry, 0x541d05);
            assert_eq!(loader.current_kind, 10);
            assert_eq!(loader.current_name, b"blocked");
            assert_eq!(loader.load_map.map.slot(b"blocked"), Some(None));
            assert_eq!(loader.finished_objects, 1);
            assert_eq!(loader.version, [Some(5), Some(1)]);
            assert_eq!(loader.mission_words, [Some(0x11223344), Some(0x55667788)]);
            assert_eq!(loader.mission_far_range, Some(500f32.to_bits()));
            assert_eq!(arena.scene_field_220(scene).unwrap(), [0; 3]);
            assert_eq!(arena.scene_backdrop_range(scene).unwrap(), [0.1, 3000.]);
            let primary = arena.scene(scene).unwrap().sectors[0];
            assert_eq!(
                arena.sector(primary).unwrap().sound_properties[0],
                0.5f32.to_bits()
            );
            assert_ne!(arena.sector(primary).unwrap().sector_flags & 0x800, 0);
            let camera = loader.camera.unwrap();
            assert_eq!(arena.scene_active_camera(scene).unwrap(), Some(camera));
            assert_eq!(arena.frame(camera.frame()).unwrap().references, 1);
            assert_eq!(
                arena.frame(camera.frame()).unwrap().name_bytes,
                b"GameCamera"
            );
            assert_eq!(loader.load_map.map.slot(b"GameCamera"), None);
            assert_eq!(screen.calls, ["sx", "sy", "sx", "sy", "sx", "sy"]);
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            assert_eq!(arena.frame(camera.frame()).unwrap().references, 1);
            assert_eq!(arena.scene_active_camera(scene).unwrap(), Some(camera));
            assert_eq!(driver.scenes(), [scene]);
            assert_eq!(resources.ws_ref_count(), 1);
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
            assert!(driver.scenes().is_empty());
            assert!(arena.frame(camera.frame()).is_err());
            assert_eq!(resources.ws_ref_count(), 0);
            driver.release_empty_registry_storage().unwrap();
        });
    }
    #[test]
    fn short_pan_and_backdrop_keep_the_original_atomic_read_cursor() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            for pan in [false, true] {
                let mut arena = ModelArena::default();
                let mut resources = SceneResources::default();
                let mut textures = TextureResources::new().unwrap();
                let mut storage = CpuTextureStorage::default();
                let mut driver = DriverSceneOwner::default();
                let mut screen = Screen { calls: vec![] };
                let scene = driver
                    .create_scene(
                        &mut DriverSceneContext {
                            arena: &mut arena,
                            resources: &mut resources,
                            textures: &mut textures,
                            storage: &mut storage,
                        },
                        &mut screen,
                        &mut MissingImages,
                        NativeSceneSoundDriver::Absent,
                    )
                    .unwrap();
                let primary = arena.scene(scene).unwrap().sectors[0];
                let before = arena.sector(primary).unwrap().sound_properties;
                let payload = if pan {
                    chunk(
                        0x4000,
                        &chunk(
                            0x4010,
                            &[
                                chunk(0x10, b"Primary sector\0"),
                                chunk(0xb401, &chunk(20, &[0; 8])),
                            ]
                            .concat(),
                        ),
                    )
                } else {
                    chunk(0x3211, &[0; 4])
                };
                let bytes = chunk(0x4c53, &payload);
                let mut loader = match MissionSceneLoader::new(&arena, scene) {
                    Ok(x) => x,
                    Err(e) => panic!("{}", e.detail),
                };
                let error = loader
                    .load_prefix(
                        &mut driver,
                        &mut arena,
                        &resources,
                        &mut screen,
                        GameCameraProjection {
                            global_mode: 0,
                            screen_flag_46f4: false,
                        },
                        &bytes,
                    )
                    .unwrap_err();
                assert_eq!(error.cursor, bytes.len() - if pan { 8 } else { 4 });
                assert_eq!(error.entry, if pan { 0x54443b } else { 0x544715 });
                assert_eq!(arena.sector(primary).unwrap().sound_properties, before);
                resources
                    .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                    .unwrap();
                driver
                    .release_scene(
                        &mut DriverSceneContext {
                            arena: &mut arena,
                            resources: &mut resources,
                            textures: &mut textures,
                            storage: &mut storage,
                        },
                        scene,
                    )
                    .unwrap();
                driver.release_empty_registry_storage().unwrap();
            }
        });
    }

    #[test]
    fn original_initializer_and_callback_eight_native_schedules() {
        // Synthetic normalized identities from unchanged native block/callback
        // execution, including actual scene/frame/subtree enumeration at fixed
        // flags4ffff. Native allocation and tree insertion were controlled.
        let expected: [&[(usize, &[u8])]; 8] = [
            &[
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (3, b"duplicate"),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (4, b"duplicate"),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (3, b"duplicate"),
                (4, b"duplicate"),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (5, b""),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (3, b"Primary sector"),
                (5, b""),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (4, b"duplicate"),
                (5, b""),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
            &[
                (3, b"Primary sector"),
                (4, b"duplicate"),
                (5, b""),
                (0, b"Primary sector"),
                (1, b"Backdrop sector"),
                (2, b"Omni sector"),
            ],
        ];
        for (case, expected) in expected.iter().enumerate() {
            let mut arena = ModelArena::default();
            let scene = arena.construct_scene_owner_prefix().unwrap();
            let sectors = arena.scene(scene).unwrap().sectors;
            let frames = [
                sectors[0].frame(),
                sectors[1].frame(),
                sectors[2].frame(),
                arena.create_model().unwrap().root(),
                arena.create_model().unwrap().root(),
                arena.create_model().unwrap().root(),
            ];
            arena
                .set_frame_name(
                    frames[3],
                    Some(if case >= 4 {
                        b"Primary sector"
                    } else {
                        b"duplicate"
                    }),
                )
                .unwrap();
            arena.set_frame_name(frames[4], Some(b"duplicate")).unwrap();
            arena
                .set_frame_name(frames[5], if case % 2 == 1 { None } else { Some(b"") })
                .unwrap();
            for index in (0..3).rev() {
                if case & (1 << index) != 0 {
                    arena
                        .link_frame(
                            frames[index + 3],
                            Some(sectors[usize::from(index == 2)].frame()),
                            0,
                        )
                        .unwrap();
                }
            }
            let result = match initialize_scene_load_map(&arena, scene) {
                Ok(x) => x,
                Err(e) => panic!("{}", e.detail),
            };
            let actual = result
                .publications
                .iter()
                .map(|p| (p.frame, p.name.as_slice()))
                .collect::<Vec<_>>();
            let expected = expected
                .iter()
                .map(|(id, name)| (arena.lookup_reference(frames[*id]), *name))
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "native schedule {case}");
            for (_, name) in expected.iter().rev() {
                let last = expected
                    .iter()
                    .rev()
                    .find(|(_, key)| key == name)
                    .unwrap()
                    .0;
                assert_eq!(result.map.slot(name), Some(Some(last)));
            }
        }
    }

    #[test]
    fn existing_scene_hierarchy_publication_and_sector_overwrite() {
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let sectors = arena.scene(scene).unwrap().sectors;
        let a = arena.create_model().unwrap().root();
        let b = arena.create_model().unwrap().root();
        let c = arena.create_model().unwrap().root();
        let omitted = arena.create_model().unwrap().root();
        arena.set_frame_name(a, Some(b"Primary sector")).unwrap();
        arena.set_frame_name(b, Some(b"duplicate")).unwrap();
        arena.set_frame_name(c, Some(b"duplicate")).unwrap();
        arena.set_frame_name(omitted, Some(b"omitted")).unwrap();
        arena.link_frame(a, Some(sectors[0].frame()), 0).unwrap();
        arena.link_frame(b, Some(a), 0).unwrap();
        arena.link_frame(c, Some(sectors[1].frame()), 0).unwrap();
        arena
            .link_frame(omitted, Some(sectors[2].frame()), 0)
            .unwrap();
        let result = match initialize_scene_load_map(&arena, scene) {
            Ok(result) => result,
            Err(error) => panic!("{}", error.detail),
        };
        assert_eq!(
            result
                .publications
                .iter()
                .map(|x| x.name.as_slice())
                .collect::<Vec<_>>(),
            [
                b"Primary sector".as_slice(),
                b"duplicate",
                b"duplicate",
                b"Primary sector",
                b"Backdrop sector",
                b"Omni sector"
            ]
        );
        assert_eq!(
            result.map.slot(b"duplicate"),
            Some(Some(arena.lookup_reference(c)))
        );
        assert_eq!(
            result.map.slot(b"Primary sector"),
            Some(Some(arena.lookup_reference(sectors[0].frame())))
        );
        assert_eq!(result.map.slot(b"omitted"), None);
        assert_eq!(result.map.slot(b"Near sector"), None);
    }

    #[test]
    fn null_and_allocated_empty_full_names_share_the_empty_key() {
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let sectors = arena.scene(scene).unwrap().sectors;
        let null = arena.create_model().unwrap().root();
        let empty = arena.create_model().unwrap().root();
        arena.set_frame_name(empty, Some(b"")).unwrap();
        arena.link_frame(null, Some(sectors[0].frame()), 0).unwrap();
        arena
            .link_frame(empty, Some(sectors[1].frame()), 0)
            .unwrap();
        let result = match initialize_scene_load_map(&arena, scene) {
            Ok(result) => result,
            Err(error) => panic!("{}", error.detail),
        };
        assert_eq!(result.publications[0].name, b"");
        assert_eq!(result.publications[1].name, b"");
        assert_eq!(
            result.map.slot(b""),
            Some(Some(arena.lookup_reference(empty)))
        );
    }

    #[test]
    fn high_byte_names_preserve_scene_publication_order_and_identity() {
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let sectors = arena.scene(scene).unwrap().sectors;
        let ascii = arena.create_model().unwrap().root();
        let high_byte = arena.create_model().unwrap().root();
        let name = b"fixture.\xe8\x81\xff";
        arena.set_frame_name(ascii, Some(b"retained")).unwrap();
        arena.set_frame_name(high_byte, Some(name)).unwrap();
        arena
            .link_frame(ascii, Some(sectors[0].frame()), 0)
            .unwrap();
        arena
            .link_frame(high_byte, Some(sectors[1].frame()), 0)
            .unwrap();
        let result = initialize_scene_load_map(&arena, scene)
            .unwrap_or_else(|error| panic!("{}", error.detail));
        let expected = [
            (ascii, b"retained".as_slice()),
            (high_byte, name.as_slice()),
            (sectors[0].frame(), b"Primary sector".as_slice()),
            (sectors[1].frame(), b"Backdrop sector".as_slice()),
            (sectors[2].frame(), b"Omni sector".as_slice()),
        ];
        assert_eq!(result.publications.len(), expected.len());
        for (publication, (key, name)) in result.publications.iter().zip(expected) {
            let reference = arena.lookup_reference(key);
            assert_eq!(publication.name, name);
            assert_eq!(publication.frame, reference);
            assert_eq!(result.map.slot(name), Some(Some(reference)));
        }
        assert_eq!(result.map.slot(b"fixture.\xe8\xff\x81"), None);
    }
    fn with_scene(
        test: impl FnOnce(
            &mut DriverSceneOwner,
            &mut ModelArena,
            &SceneResources,
            &mut Screen,
            SceneKey,
        ),
    ) {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Absent,
                )
                .unwrap();
            test(&mut driver, &mut arena, &resources, &mut screen, scene);
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
            assert!(driver.scenes().is_empty());
            assert_eq!(resources.ws_ref_count(), 0);
        });
    }
    fn words(values: &[f32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|x| x.to_bits().to_le_bytes())
            .collect()
    }
    fn tetrahedron() -> Vec<u8> {
        let vertices = words(&[0., 0., 0., 2., 0., 0., 0., 3., 0., 0., 0., 4.]);
        let faces = [0u16, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect::<Vec<_>>();
        [
            4u32.to_le_bytes().as_slice(),
            &vertices,
            4u32.to_le_bytes().as_slice(),
            &faces,
        ]
        .concat()
    }
    fn new_object(kind: u32, name: &[u8], fields: &[u8]) -> Vec<u8> {
        chunk(
            0x4010,
            &[
                chunk(0x4011, &kind.to_le_bytes()),
                chunk(0x10, name),
                fields.to_vec(),
            ]
            .concat(),
        )
    }
    fn input_objects(objects: &[u8]) -> Vec<u8> {
        chunk(
            0x4c53,
            &[
                chunk(1, &[5u16.to_le_bytes(), 1u16.to_le_bytes()].concat()),
                chunk(0x4000, objects),
            ]
            .concat(),
        )
    }
    #[test]
    fn sound_fields_and_forward_area_link_use_live_owners_in_file_order() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let audio = crate::runtime_audio::RuntimeAudio::default();
            driver.bind_host_sound_backend(&mut arena, &audio).unwrap();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Initialized,
                )
                .unwrap();
            let nested = chunk(
                0x4060,
                &[
                    chunk(0x4061, &1u32.to_le_bytes()),
                    chunk(0x4062, &0.75f32.to_bits().to_le_bytes()),
                    chunk(0x4065, &words(&[2.0, 30.0, 0.5])),
                    chunk(0x4066, &[]),
                    chunk(0xb200, b"Primary sector\0"),
                    chunk(0xb201, b"future\0"),
                    chunk(0x4067, &[]),
                ]
                .concat(),
            );
            let bytes = input_objects(
                &[
                    new_object(4, b"source sound\0", &nested),
                    new_object(14, b"future\0", &[]),
                ]
                .concat(),
            );
            let mut loader = MissionSceneLoader::new(&arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            loader
                .load_prefix(
                    &mut driver,
                    &mut arena,
                    &resources,
                    &mut screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();
            assert_eq!(loader.finished_objects, 2);
            assert!(loader.pending_sound_area_links.is_empty());
            let sound_frame = FrameKey(
                loader
                    .load_map
                    .map
                    .slot(b"source sound")
                    .flatten()
                    .unwrap()
                    .identity(),
            );
            let area_frame = FrameKey(
                loader
                    .load_map
                    .map
                    .slot(b"future")
                    .flatten()
                    .unwrap()
                    .identity(),
            );
            let sound = arena.sound_key(sound_frame).unwrap();
            let area = arena.area_key(area_frame).unwrap();
            assert_eq!(arena.sound(sound).unwrap().areas(), &[area]);
            assert_eq!(arena.area(area).unwrap().sounds, [sound_frame]);
            assert_eq!(audio.sound(sound_frame.0).unwrap().volume, 0.75);
            assert_eq!(
                audio.sound(sound_frame.0).unwrap().range,
                [2.0, 30.0, 0.5, 1.0]
            );
            assert!(audio.sound(sound_frame.0).unwrap().looping);
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
            assert_eq!(audio.live_sound_count().unwrap(), 0);
        });
    }
    #[test]
    fn actor_boundary_retains_unresolved_sound_requests_without_early_link_pass() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let audio = crate::runtime_audio::RuntimeAudio::default();
            driver.bind_host_sound_backend(&mut arena, &audio).unwrap();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Initialized,
                )
                .unwrap();
            let sound = new_object(
                4,
                b"pending sound\0",
                &chunk(0x4060, &chunk(0xb201, b"future area\0")),
            );
            let bytes = chunk(
                0x4c53,
                &[
                    chunk(1, &[5u16.to_le_bytes(), 1u16.to_le_bytes()].concat()),
                    chunk(0x4000, &sound),
                    chunk(
                        0xae20,
                        &chunk(
                            0xae21,
                            &[chunk(0xae23, b"pending sound\0"), chunk(0xae22, &[9u8, 0])].concat(),
                        ),
                    ),
                ]
                .concat(),
            );
            let mut loader = MissionSceneLoader::new(&arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            let error = loader
                .load_prefix(
                    &mut driver,
                    &mut arena,
                    &resources,
                    &mut screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            assert_eq!(error.entry, 0x544a16);
            assert_eq!(loader.finished_objects, 1);
            assert_eq!(loader.pending_sound_area_links.len(), 1);
            assert_eq!(loader.pending_sound_area_links[0].name, b"future area");
            let frame = FrameKey(
                loader
                    .load_map
                    .map
                    .slot(b"pending sound")
                    .flatten()
                    .unwrap()
                    .identity(),
            );
            assert!(arena
                .sound(arena.sound_key(frame).unwrap())
                .unwrap()
                .areas()
                .is_empty());
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
            assert_eq!(audio.live_sound_count().unwrap(), 0);
        });
    }
    #[test]
    fn dummy_and_camera_use_real_factory_owners_and_derived_box() {
        with_scene(|driver, arena, resources, screen, scene| {
            let parent = chunk(0x4020, &chunk(0x10, b"Primary sector\0"));
            let box_words = [[-2., -3., -4.], [2., 3., 4.]];
            let objects = [
                new_object(
                    6,
                    b"fixture dummy\0",
                    &[
                        parent.clone(),
                        chunk(0x4050, &words(&box_words.concat())),
                        chunk(0x20, &words(&[7., 8., 9.])),
                    ]
                    .concat(),
                ),
                new_object(3, b"fixture camera\0", &parent),
            ]
            .concat();
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &input_objects(&objects),
                )
                .unwrap();
            assert_eq!(loader.finished_objects, 2);
            assert_eq!(loader.pending_factory_creator, None);
            let dummy = FrameKey(
                loader
                    .load_map
                    .map
                    .slot(b"fixture dummy")
                    .unwrap()
                    .unwrap()
                    .identity(),
            );
            assert_eq!(arena.state(dummy).unwrap().kind, FrameKind::Dummy);
            assert_eq!(arena.dummy_bound_box(dummy).unwrap(), box_words);
            assert_eq!(arena.frame(dummy).unwrap().references, 1);
            assert_eq!(
                arena.frame(dummy).unwrap().owner,
                Some(crate::scene_ownership::FrameOwner::Scene(scene))
            );
            assert_eq!(
                &arena.graph.world_matrix(dummy).unwrap().elements[12..15],
                &[7., 8., 9.]
            );
            let camera = FrameKey(
                loader
                    .load_map
                    .map
                    .slot(b"fixture camera")
                    .unwrap()
                    .unwrap()
                    .identity(),
            );
            assert_eq!(arena.state(camera).unwrap().kind, FrameKind::Camera);
            assert_eq!(arena.frame(camera).unwrap().references, 1);
            assert_ne!(camera, loader.camera.unwrap().frame());
        });
    }
    #[test]
    fn dummy_box_reads_and_closes_before_null_or_wrong_class_guard() {
        for with_frame in [false, true] {
            with_scene(|driver, arena, resources, screen, scene| {
                let name = if with_frame {
                    b"Primary sector\0".as_slice()
                } else {
                    b"missing\0".as_slice()
                };
                let before = *arena
                    .state(arena.scene(scene).unwrap().sectors[0].frame())
                    .unwrap();
                let objects = new_object(
                    0,
                    name,
                    &[
                        chunk(0x4050, &words(&[-2., -3., -4., 2., 3., 4.])),
                        chunk(0xf123, &[9, 8, 7]),
                    ]
                    .concat(),
                );
                let bytes = input_objects(&objects);
                let mut loader = MissionSceneLoader::new(arena, scene)
                    .map_err(|e| e.detail)
                    .unwrap();
                let error = loader
                    .load_prefix(
                        driver,
                        arena,
                        resources,
                        screen,
                        GameCameraProjection {
                            global_mode: 0,
                            screen_flag_46f4: false,
                        },
                        &bytes,
                    )
                    .unwrap_err();
                assert_eq!(error.entry, 0x541b89);
                assert_eq!(error.cursor, bytes.len() - 3);
                assert_eq!(loader.finished_objects, 0);
                // Type guard does not call the Dummy setter on a real Sector.
                let after = arena
                    .state(arena.scene(scene).unwrap().sectors[0].frame())
                    .unwrap();
                assert_eq!(after.kind, before.kind);
                assert_eq!(after.local, before.local);
            });
        }
    }
    #[test]
    fn short_dummy_box_preserves_factory_owner_and_exact_read_cursor() {
        with_scene(|driver, arena, resources, screen, scene| {
            let bytes = input_objects(&new_object(6, b"short dummy\0", &chunk(0x4050, &[1, 2, 3])));
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            let error = loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            assert_eq!(error.entry, 0x5439d6);
            assert_eq!(error.cursor, bytes.len() - 3);
            let key = FrameKey(loader.current_frame.unwrap().identity());
            assert_eq!(arena.frame(key).unwrap().references, 1);
            assert_eq!(
                arena.dummy_bound_box(key).unwrap(),
                crate::mesh_bounds::MeshBoundVolume::CONSTRUCTOR.bbox
            );
            assert_eq!(loader.pending_factory_creator, None);
            assert_eq!(loader.finished_objects, 0);
        });
    }
    #[test]
    fn interrupted_camera_constructor_retains_actual_creator_and_null_map_slot() {
        struct FailingScreen {
            calls: usize,
        }
        impl SceneScreen for FailingScreen {
            type Error = &'static str;
            fn screen_sx(&mut self) -> Result<i32, Self::Error> {
                self.calls += 1;
                if self.calls > 2 {
                    Err("screen interrupted")
                } else {
                    Ok(800)
                }
            }
            fn screen_sy(&mut self) -> Result<i32, Self::Error> {
                self.calls += 1;
                if self.calls > 2 {
                    Err("screen interrupted")
                } else {
                    Ok(600)
                }
            }
        }
        with_scene(|driver, arena, resources, screen, scene| {
            let active = driver
                .create_camera_frame(arena, resources, scene, screen)
                .unwrap();
            arena.scene_set_active_camera(scene, Some(active)).unwrap();
            arena.release(active.frame()).unwrap();
            let bytes = input_objects(&new_object(3, b"partial camera\0", &[]));
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            let error = loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    &mut FailingScreen { calls: 0 },
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            assert_eq!(error.entry, 0x541d05);
            assert_eq!(error.cursor, bytes.len());
            assert_eq!(loader.current_frame, None);
            assert_eq!(loader.load_map.map.slot(b"partial camera"), Some(None));
            let partial = loader.pending_factory_creator.unwrap();
            let key = FrameKey(partial.identity());
            assert_eq!(arena.state(key).unwrap().kind, FrameKind::Camera);
            assert_eq!(arena.frame(key).unwrap().owner, None);
            assert_eq!(arena.frame(key).unwrap().references, 1);
            assert!(loader.release_pending_visual_replacement(arena).is_err());
            assert_eq!(loader.pending_factory_creator, Some(partial));
            assert_eq!(arena.frame(key).unwrap().references, 1);
        });
    }
    #[test]
    fn factory_set_name_allocation_failure_keeps_creator_until_explicit_cleanup() {
        with_scene(|driver, arena, resources, screen, scene| {
            let bytes = input_objects(&new_object(6, b"name allocation failure\0", &[]));
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            loader.set_factory_name_allocator(|_| {
                Err(crate::frame_fast_lookup::FastFrameError::AllocationFailed)
            });
            let error = loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            assert_eq!(error.entry, 0x541d2c);
            assert_eq!(loader.finished_objects, 0);
            assert_eq!(
                loader.load_map.map.slot(b"name allocation failure"),
                Some(None)
            );
            let creator = loader.pending_factory_creator.unwrap();
            assert_eq!(loader.current_frame, Some(creator));
            let key = FrameKey(creator.identity());
            let frame = arena.frame(key).unwrap();
            assert_eq!(frame.references, 1);
            assert_eq!(frame.owner, None);
            assert!(frame.name_is_null);
            assert_eq!(arena.state(key).unwrap().kind, FrameKind::Dummy);
            assert_eq!(
                loader
                    .load_prefix(
                        driver,
                        arena,
                        resources,
                        screen,
                        GameCameraProjection {
                            global_mode: 0,
                            screen_flag_46f4: false,
                        },
                        &bytes,
                    )
                    .unwrap_err()
                    .entry,
                0x5414fa
            );
            loader.release_pending_visual_replacement(arena).unwrap();
            assert_eq!(loader.pending_factory_creator, None);
            assert!(arena.frame(key).is_err());
        });
    }
    #[test]
    fn geometry_and_light_execute_before_real_named_model_cache_boundary() {
        with_scene(|driver, arena, resources, screen, scene| {
            let parent = chunk(
                0x4020,
                &[chunk(0x10, b"Primary sector\0"), vec![1, 2, 3]].concat(),
            );
            let occluder = new_object(
                12,
                b"fixture occluder\0",
                &[
                    chunk(0x20, &words(&[2., 3., 4.])),
                    chunk(0x22, &words(&[2., 0., 0., 0.])),
                    chunk(0x2d, &words(&[1.; 3])),
                    parent.clone(),
                    chunk(0x4083, &tetrahedron()),
                ]
                .concat(),
            );
            let light = new_object(
                2,
                b"fixture light\0",
                &[
                    chunk(0x20, &words(&[5., 6., 7.])),
                    chunk(0x22, &words(&[1., 0., 0., 0.])),
                    parent,
                    chunk(
                        0x4040,
                        &[
                            chunk(0x4041, &1u32.to_le_bytes()),
                            chunk(0x26, &words(&[0.25, 0.5, 0.75])),
                            chunk(0x4042, &words(&[3.])),
                            chunk(0x4043, &words(&[0.3, 0.6])),
                            chunk(0x4044, &words(&[1., 25.])),
                            chunk(0x4045, &0u32.to_le_bytes()),
                            chunk(0x4046, b"Primary sector\0"),
                        ]
                        .concat(),
                    ),
                ]
                .concat(),
            );
            let model = new_object(
                9,
                b"fixture model\0",
                &[
                    chunk(0x20, &words(&[99.; 3])),
                    chunk(0x2012, b"fixture.name.ext\0"),
                ]
                .concat(),
            );
            let bytes = input_objects(&[occluder, light, model].concat());
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            let error = loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            assert_eq!(error.entry, 0x54220a, "{error:?}");
            assert_eq!(loader.finished_objects, 2);
            assert_eq!(
                loader.pending_model_open.as_ref().unwrap().cache_name,
                b"fixture.name.i3d"
            );
            let frame = loader.current_frame.unwrap();
            let model = FrameKey(frame.identity());
            assert_eq!(arena.frame(model).unwrap().references, 1);
            assert_eq!(
                &arena.state(model).unwrap().local.elements[12..15],
                &[0.; 3]
            );
            let occluder = loader
                .load_map
                .map
                .slot(b"fixture occluder")
                .unwrap()
                .unwrap();
            let occluder = FrameKey(occluder.identity());
            assert_eq!(arena.frame(occluder).unwrap().references, 1);
            assert_eq!(
                &arena.state(occluder).unwrap().local.elements[12..15],
                &[2., 3., 4.]
            );
            assert_eq!(
                arena.state(occluder).unwrap().rotation.wxyz,
                [1., 0., 0., 0.]
            );
            let light = loader.load_map.map.slot(b"fixture light").unwrap().unwrap();
            let light = FrameKey(light.identity());
            assert_eq!(arena.light(light).unwrap().mode, 0x40);
            assert_eq!(arena.light(light).unwrap().color, [0.25, 0.5, 0.75]);
            assert_eq!(
                arena.light(light).unwrap().sectors,
                vec![arena.scene(scene).unwrap().sectors[0].frame()]
            );
        });
    }
    #[test]
    fn scene2_fog_light_owns_primary_membership_and_closes_with_scene() {
        with_scene(|driver, arena, resources, screen, scene| {
            // MISE01's `mlha` uses this field order: type 5, color, power,
            // cone, percent range, mode, then its Primary-sector name.
            let fog = new_object(
                2,
                b"mlha\0",
                &chunk(
                    0x4040,
                    &[
                        chunk(0x4041, &5u32.to_le_bytes()),
                        chunk(0x26, &words(&[0.067, 0.086, 0.141])),
                        chunk(0x4042, &words(&[1.])),
                        chunk(0x4043, &words(&[0.35, 0.7])),
                        chunk(0x4044, &words(&[20., 90.])),
                        chunk(0x4045, &99u32.to_le_bytes()),
                        chunk(0x4046, b"Primary sector\0"),
                    ]
                    .concat(),
                ),
            );
            let blocked = new_object(10, b"next factory\0", &[]);
            let bytes = input_objects(&[fog, blocked].concat());
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|error| error.detail)
                .unwrap();
            let error = loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap_err();
            assert_eq!(error.entry, 0x541d05, "{error:?}");
            assert_eq!(loader.finished_objects, 1);
            let light = FrameKey(
                loader
                    .load_map
                    .map
                    .slot(b"mlha")
                    .unwrap()
                    .unwrap()
                    .identity(),
            );
            let primary = arena.scene(scene).unwrap().sectors[0];
            let fog = arena.light(light).unwrap();
            assert_eq!(fog.light_type, 5);
            assert_eq!(fog.near_scaled.to_bits(), (20f32 * 0.01).to_bits());
            assert_eq!(fog.far_scaled.to_bits(), (90f32 * 0.01).to_bits());
            assert_eq!(fog.sectors, [primary.frame()]);
            let sector = arena.sector(primary).unwrap();
            assert_eq!(sector.lights, [light]);
            assert_eq!(sector.num_fog_lights, 1);
            assert_eq!(sector.fog_light, Some(light));
        });
    }
    #[test]
    fn short_geometry_reads_retain_exact_ordered_frame_and_temporary_prefix() {
        for stage in 0..4 {
            with_scene(|driver, arena, resources, screen, scene| {
                let mut geometry = Vec::new();
                if stage > 0 {
                    geometry.extend_from_slice(&1u32.to_le_bytes());
                }
                if stage > 1 {
                    geometry.extend_from_slice(&words(&[1., 2., 3.]));
                }
                if stage > 2 {
                    geometry.extend_from_slice(&1u32.to_le_bytes());
                }
                let bytes = input_objects(&new_object(
                    12,
                    b"partial occluder\0",
                    &chunk(0x4083, &geometry),
                ));
                let mut loader = MissionSceneLoader::new(arena, scene)
                    .map_err(|e| e.detail)
                    .unwrap();
                let error = loader
                    .load_prefix(
                        driver,
                        arena,
                        resources,
                        screen,
                        GameCameraProjection {
                            global_mode: 0,
                            screen_flag_46f4: false,
                        },
                        &bytes,
                    )
                    .unwrap_err();
                assert_eq!(
                    error.entry,
                    [0x543bd5, 0x543c2b, 0x543c45, 0x543c73][stage],
                    "{error:?}"
                );
                let payload = bytes
                    .windows(2)
                    .position(|word| word == [0x83, 0x40])
                    .unwrap()
                    + 6;
                assert_eq!(error.cursor, payload + [0, 4, 16, 20][stage]);
                assert_eq!(loader.finished_objects, 0);
                let frame = loader.current_frame.unwrap();
                assert_eq!(
                    loader.load_map.map.slot(b"partial occluder"),
                    Some(Some(frame))
                );
                assert_eq!(
                    arena.frame(FrameKey(frame.identity())).unwrap().references,
                    1
                );
                if stage == 0 {
                    assert!(loader.pending_occluder_geometry.is_none());
                } else {
                    let pending = loader.pending_occluder_geometry.as_ref().unwrap();
                    assert_eq!(pending.vertex_count, 1);
                    assert_eq!(pending.vertices.is_some(), stage > 1);
                    assert_eq!(pending.face_count.is_some(), stage > 2);
                    assert!(pending.faces.is_none());
                }
            });
        }
    }
    #[test]
    fn absent_parent_uses_deferred_position_then_actual_sector_fallback() {
        with_scene(|driver, arena, resources, screen, scene| {
            let occluder = new_object(
                12,
                b"fallback occluder\0",
                &[
                    chunk(0x20, &words(&[1., 2., 3.])),
                    chunk(0x22, &words(&[1., 0., 0., 0.])),
                    chunk(0x2c, &words(&[7., 8., 9.])),
                    chunk(0x4020, &chunk(0x10, b"not-yet-a-sector\0")),
                    chunk(0x4083, &tetrahedron()),
                ]
                .concat(),
            );
            let bytes = input_objects(&occluder);
            let mut loader = MissionSceneLoader::new(arena, scene)
                .map_err(|e| e.detail)
                .unwrap();
            loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();
            assert_eq!(loader.finished_objects, 1);
            assert_eq!(loader.load_map.map.slot(b"not-yet-a-sector"), Some(None));
            let frame = FrameKey(loader.current_frame.unwrap().identity());
            assert_eq!(
                arena.links(frame).unwrap().parent,
                Some(arena.scene(scene).unwrap().sectors[0].frame())
            );
            assert_eq!(
                &arena.state(frame).unwrap().local.elements[12..15],
                &[7., 8., 9.]
            );
        });
    }
    #[test]
    fn visual_subtype_reads_before_null_or_nonvisual_guard_and_short_read_keeps_cursor() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Absent,
                )
                .unwrap();
            let mut loader =
                MissionSceneLoader::new(&arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            for length in 0..4 {
                let data = chunk(0x4c53, &chunk(0x4090, &[0x41; 4][..length]));
                let mut input = MissionSceneInput::new(&data).unwrap();
                input.next_chunk().unwrap();
                assert_eq!(
                    loader
                        .read_visual_subtype(&mut arena, &mut input)
                        .unwrap_err()
                        .0,
                    0x548490
                );
                assert_eq!(input.cursor(), 12);
                assert!(input.current().is_some());
            }
            let model = arena.create_model().unwrap();
            for frame in [None, Some(arena.lookup_reference(model.root()))] {
                loader.current_frame = frame;
                let data = chunk(0x4c53, &chunk(0x4090, &0x12345678u32.to_le_bytes()));
                let mut input = MissionSceneInput::new(&data).unwrap();
                input.next_chunk().unwrap();
                loader.read_visual_subtype(&mut arena, &mut input).unwrap();
                assert_eq!(input.cursor(), data.len());
                assert!(input.current().is_none());
                assert_eq!(
                    loader.object_fields.visual_subtype_request,
                    Some(0x12345678)
                );
            }
            arena.release(model.root()).unwrap();
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
            driver.release_empty_registry_storage().unwrap();
            assert_eq!(arena.live_frame_count(), 0);
        });
    }
    struct FakeTransparentBackend {
        retained: Vec<FrameKey>,
        transparencies: Vec<(FrameKey, u32)>,
        released: Vec<FrameKey>,
    }
    impl TimeTransparentBackend for FakeTransparentBackend {
        fn retain_transparent_object(&mut self, object: FrameKey) {
            self.retained.push(object);
        }
        fn set_transparent_object_transparency(&mut self, object: FrameKey, transparency: f32) {
            self.transparencies.push((object, transparency.to_bits()));
        }
        fn release_transparent_object(&mut self, object: FrameKey) {
            self.released.push(object);
        }
    }
    #[test]
    fn cb_frame_map_publishes_single_frame_slot() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let frame = arena.lookup_reference(model.root());
        let mut map = crate::mission_actor_stream::OriginalLoadMap::for_preceding_loader();
        cb_frame_map(&mut map, &arena, b"only", frame).unwrap();
        assert_eq!(map.slot(b"only"), Some(Some(frame)));
        arena.release(model.root()).unwrap();
    }
    #[test]
    fn time_transparent_fade_guards_keep_83_and_100() {
        let mut transparent = Vec::new();
        let mut backend = FakeTransparentBackend {
            retained: Vec::new(),
            transparencies: Vec::new(),
            released: Vec::new(),
        };
        add_time_transparent_object(&mut transparent, &mut backend, None, 100);
        add_time_transparent_object(&mut transparent, &mut backend, Some(FrameKey(7)), 82);
        assert!(transparent.is_empty());
        assert!(backend.retained.is_empty());
        add_time_transparent_object(&mut transparent, &mut backend, Some(FrameKey(7)), 83);
        add_time_transparent_object(&mut transparent, &mut backend, Some(FrameKey(9)), 100);
        assert_eq!(
            transparent,
            vec![
                TimeTransparentEntry {
                    object: FrameKey(7),
                    time: 0,
                    fade_time: 83,
                },
                TimeTransparentEntry {
                    object: FrameKey(9),
                    time: 0,
                    fade_time: 100,
                },
            ]
        );
        assert_eq!(backend.retained, vec![FrameKey(7), FrameKey(9)]);
        assert_eq!(
            backend.transparencies,
            vec![
                (FrameKey(7), 0.0f32.to_bits()),
                (FrameKey(9), 0.0f32.to_bits()),
            ]
        );
        finish_time_transparent_objects(&mut transparent, &mut backend);
        assert!(transparent.is_empty());
        assert_eq!(
            backend.transparencies[2..].to_vec(),
            vec![
                (FrameKey(9), 1.0f32.to_bits()),
                (FrameKey(7), 1.0f32.to_bits()),
            ]
        );
        assert_eq!(backend.released, vec![FrameKey(9), FrameKey(7)]);
    }
    #[test]
    fn frame_actor_buffer_store_model_dedups_by_pointer() {
        let mut buffer = Vec::new();
        frm_act_buff_store_model(&mut buffer, None, b"models\\car.i3d");
        assert!(buffer.is_empty());
        frm_act_buff_store_model(&mut buffer, Some(FrameKey(11)), b"models\\car.i3d");
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer[0].actor, None);
        assert_eq!(buffer[0].frame, FrameKey(11));
        assert_eq!(buffer[0].name, b"car.i3d".to_vec());
        assert!(!buffer[0].release_frame);
        frm_act_buff_store_model(&mut buffer, Some(FrameKey(11)), b"models\\car.i3d");
        assert_eq!(buffer.len(), 1);
        frm_act_buff_store_model(&mut buffer, Some(FrameKey(12)), b"plain.i3d");
        assert_eq!(buffer.len(), 2);
        assert_eq!(buffer[1].name, b"plain.i3d".to_vec());
        const { assert!(!FRM_ACT_BUFF_GET_ACTOR_DEFERRED) };
        const { assert!(MISSION_OPEN_DEFERRED) };
        const { assert!(MISSION_CREATE_ACTOR_DEFERRED) };
        const { assert!(MISSION_TICK_DEFERRED) };
    }
    #[test]
    fn frm_act_buff_get_model_takes_model_only_entries() {
        // Same native as ledger-ported take_frame (RVA 0x1463d0): no credit.
        let mut buffer = Vec::new();
        frm_act_buff_store_model(&mut buffer, Some(FrameKey(11)), b"models\\car.i3d");
        frm_act_buff_store_model(&mut buffer, Some(FrameKey(12)), b"plain.i3d");
        // Actor entries never match, even under a stored model name.
        buffer.push(FrameActorBufferEntry {
            actor: Some(FrameKey(3)),
            frame: FrameKey(13),
            name: b"car.i3d".to_vec(),
            release_frame: false,
        });
        assert_eq!(
            frm_act_buff_get_model(&mut buffer, b"CAR.I3D"),
            Some(FrameKey(11))
        );
        // Native back-swap unlink order: the last entry moves into the gap.
        assert_eq!(buffer.len(), 2);
        assert_eq!(buffer[0].frame, FrameKey(13));
        assert_eq!(buffer[1].frame, FrameKey(12));
        assert_eq!(frm_act_buff_get_model(&mut buffer, b"car.i3d"), None);
        assert_eq!(
            frm_act_buff_get_model(&mut buffer, b"plain.i3d"),
            Some(FrameKey(12))
        );
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer[0].frame, FrameKey(13));
    }
    struct GetActorFake {
        types: Vec<(FrameKey, i32)>,
        calls: Vec<(&'static str, FrameKey)>,
    }
    impl FrmActBuffGetActorBackend for GetActorFake {
        fn buffered_actor_type(&self, actor: FrameKey) -> i32 {
            self.types
                .iter()
                .find_map(|&(key, ty)| (key == actor).then_some(ty))
                .unwrap_or(-1)
        }
        fn rebirth_buffered_actor(&mut self, actor: FrameKey) {
            self.calls.push(("rebirth", actor));
        }
        fn reset_buffered_entity_state(&mut self, actor: FrameKey) {
            self.calls.push(("reset_entity_state", actor));
        }
        fn activate_buffered_human(&mut self, actor: FrameKey) {
            self.calls.push(("activate_human", actor));
        }
        fn reset_buffered_car_full_tank(&mut self, car: FrameKey) {
            self.calls.push(("reset_car_full_tank", car));
        }
    }
    #[test]
    fn frm_act_buff_get_actor_rva_146280_reverse_search_swap_remove_and_dispatch() {
        // GAME 0x546280, mafia-re `game/mission/Mission.cpp:1932-1961`.
        assert_eq!(FRM_ACT_BUFF_GET_ACTOR_ENTRY, 0x546280);
        let mut buf = FrameActorBuffer::new();
        buf.store_model(Some(FrameKey(10)), b"models\\taxi10.i3d");
        buf.entries_mut().push(FrameActorBufferEntry {
            actor: Some(FrameKey(1)),
            frame: FrameKey(101),
            name: b"taxi10.i3d".to_vec(),
            release_frame: true,
        });
        buf.entries_mut().push(FrameActorBufferEntry {
            actor: Some(FrameKey(2)),
            frame: FrameKey(102),
            name: b"taxi10.i3d".to_vec(),
            release_frame: true,
        });
        buf.entries_mut().push(FrameActorBufferEntry {
            actor: Some(FrameKey(3)),
            frame: FrameKey(103),
            name: b"tommy.i3d".to_vec(),
            release_frame: false,
        });
        buf.entries_mut().push(FrameActorBufferEntry {
            actor: Some(FrameKey(4)),
            frame: FrameKey(104),
            name: b"ped.i3d".to_vec(),
            release_frame: false,
        });
        buf.entries_mut().push(FrameActorBufferEntry {
            actor: Some(FrameKey(5)),
            frame: FrameKey(105),
            name: b"misc.i3d".to_vec(),
            release_frame: false,
        });
        let mut backend = GetActorFake {
            types: vec![
                (FrameKey(1), BUFFERED_ACTOR_TYPE_CAR),
                (FrameKey(2), BUFFERED_ACTOR_TYPE_CAR),
                (FrameKey(3), BUFFERED_ACTOR_TYPE_PLAYER),
                (FrameKey(4), BUFFERED_ACTOR_TYPE_ENTITY),
                (FrameKey(5), 99),
            ],
            calls: Vec::new(),
        };

        // Wrong type misses without mutating buffer or invoking callbacks.
        assert_eq!(
            buf.get_actor(&mut backend, b"taxi10.i3d", BUFFERED_ACTOR_TYPE_PLAYER),
            None
        );
        assert!(backend.calls.is_empty());
        assert_eq!(buf.entries().len(), 6);

        // Reverse search picks the LAST matching car (FrameKey(2)), case-insensitively.
        assert_eq!(
            buf.get_actor(&mut backend, b"TAXI10.I3D", BUFFERED_ACTOR_TYPE_CAR),
            Some(FrameKey(2))
        );
        assert_eq!(
            backend.calls,
            vec![
                ("rebirth", FrameKey(2)),
                ("reset_car_full_tank", FrameKey(2)),
            ]
        );
        // Back-swap moved last entry (FrameKey(5)) into slot 2.
        assert_eq!(buf.entries().len(), 5);
        assert_eq!(buf.entries()[2].actor, Some(FrameKey(5)));

        // Entity falls through from ResetState into Activate.
        backend.calls.clear();
        assert_eq!(
            buf.get_actor(&mut backend, b"PED.I3D", BUFFERED_ACTOR_TYPE_ENTITY),
            Some(FrameKey(4))
        );
        assert_eq!(
            backend.calls,
            vec![
                ("rebirth", FrameKey(4)),
                ("reset_entity_state", FrameKey(4)),
                ("activate_human", FrameKey(4)),
            ]
        );

        // Player activates without entity ResetState.
        backend.calls.clear();
        assert_eq!(
            buf.get_actor(&mut backend, b"tommy.i3d", BUFFERED_ACTOR_TYPE_PLAYER),
            Some(FrameKey(3))
        );
        assert_eq!(
            backend.calls,
            vec![("rebirth", FrameKey(3)), ("activate_human", FrameKey(3))]
        );

        // Other actor types run only Rebirth.
        backend.calls.clear();
        assert_eq!(
            buf.get_actor(&mut backend, b"misc.i3d", 99),
            Some(FrameKey(5))
        );
        assert_eq!(backend.calls, vec![("rebirth", FrameKey(5))]);

        // Pure take_actor transfers the full entry (actor + frame) cleanly, leaving
        // model-only entry untouched.
        let taken = buf.take_actor(b"taxi10.i3d", BUFFERED_ACTOR_TYPE_CAR, |_| {
            BUFFERED_ACTOR_TYPE_CAR
        });
        assert_eq!(
            taken,
            Some(FrameActorBufferEntry {
                actor: Some(FrameKey(1)),
                frame: FrameKey(101),
                name: b"taxi10.i3d".to_vec(),
                release_frame: true,
            })
        );
        // Only the model-only entry remains; get_actor never matches model-only entries.
        assert_eq!(buf.entries().len(), 1);
        assert_eq!(
            buf.get_actor(&mut backend, b"taxi10.i3d", BUFFERED_ACTOR_TYPE_CAR),
            None
        );
        assert_eq!(buf.get_model(b"taxi10.i3d"), Some(FrameKey(10)));
        assert!(buf.entries().is_empty());
    }
    struct StoreActorFake {
        frame: Option<FrameKey>,
        model: bool,
        kind: BufferedActorKind,
        file_name: Vec<u8>,
        calls: Vec<&'static str>,
    }
    impl FrmActBuffStoreBackend for StoreActorFake {
        fn buffered_actor_frame(&self, _: FrameKey) -> Option<FrameKey> {
            self.frame
        }
        fn buffered_frame_is_model(&self, _: FrameKey) -> bool {
            self.model
        }
        fn buffered_actor_kind(&self, _: FrameKey) -> BufferedActorKind {
            self.kind
        }
        fn deactivate_buffered_human(&mut self, _: FrameKey) {
            self.calls.push("deactivate_human");
        }
        fn deactivate_buffered_car(&mut self, _: FrameKey) {
            self.calls.push("deactivate_car");
        }
        fn clear_buffered_car_seats(&mut self, _: FrameKey) {
            self.calls.push("clear_seats");
        }
        fn reset_buffered_placement(&mut self, _: FrameKey) {
            self.calls.push("reset");
        }
        fn buffered_frame_file_name(&self, _: FrameKey) -> Vec<u8> {
            self.file_name.clone()
        }
    }
    fn store_actor_fake(kind: BufferedActorKind) -> StoreActorFake {
        StoreActorFake {
            frame: Some(FrameKey(3)),
            model: true,
            kind,
            file_name: b"models\\alarm01.i3d".to_vec(),
            calls: Vec::new(),
        }
    }
    #[test]
    fn frm_act_buff_store_actor_rva_145ce0_guards_and_pushes() {
        // GAME 0x545ce0, mafia-re `game/mission/Mission.cpp:1857-1892`:
        // null actors, null/non-model frames, reserved and duplicate actors
        // refuse; a car deactivates before it empties its seats.
        let mut buffer = Vec::new();
        let mut backend = store_actor_fake(BufferedActorKind::Car);
        assert!(!frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            None,
            [None, None],
            true
        ));
        backend.frame = None;
        assert!(!frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            Some(FrameKey(3)),
            [None, None],
            true
        ));
        backend.frame = Some(FrameKey(3));
        backend.model = false;
        assert!(!frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            Some(FrameKey(3)),
            [None, None],
            true
        ));
        backend.model = true;
        assert!(!frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            Some(FrameKey(3)),
            [Some(FrameKey(3)), None],
            true
        ));
        assert!(buffer.is_empty());
        assert!(frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            Some(FrameKey(3)),
            [None, Some(FrameKey(9))],
            true
        ));
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer[0].actor, Some(FrameKey(3)));
        assert_eq!(buffer[0].frame, FrameKey(3));
        assert_eq!(buffer[0].name, b"alarm01.i3d".to_vec());
        assert!(buffer[0].release_frame);
        assert_eq!(
            backend.calls,
            vec!["deactivate_car", "clear_seats", "reset"]
        );
        assert!(!frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            Some(FrameKey(3)),
            [None, None],
            false
        ));
    }
    #[test]
    fn frm_act_buff_store_actor_rva_145ce0_human_arm_skips_seats() {
        // GAME 0x545ce0, mafia-re `game/mission/Mission.cpp:1869-1872`: a
        // human deactivates without seat clearing.
        let mut buffer = Vec::new();
        let mut backend = store_actor_fake(BufferedActorKind::Human);
        assert!(frm_act_buff_store_actor(
            &mut buffer,
            &mut backend,
            Some(FrameKey(4)),
            [None, None],
            false
        ));
        assert_eq!(backend.calls, vec!["deactivate_human", "reset"]);
        let mut other = store_actor_fake(BufferedActorKind::Other);
        assert!(frm_act_buff_store_actor(
            &mut buffer,
            &mut other,
            Some(FrameKey(5)),
            [None, None],
            false
        ));
        assert_eq!(other.calls, vec!["reset"]);
    }
    struct StoreActiveFake {
        kind: BufferedActorKind,
        calls: Vec<&'static str>,
    }
    impl FrmActBuffStoreActiveBackend for StoreActiveFake {
        fn buffered_actor_kind(&self, _: FrameKey) -> BufferedActorKind {
            self.kind
        }
        fn clear_buffered_car_seats(&mut self, _: FrameKey) {
            self.calls.push("clear_seats");
        }
        fn deactivate_buffered_car(&mut self, _: FrameKey) {
            self.calls.push("deactivate_car");
        }
        fn reset_buffered_placement(&mut self, _: FrameKey) {
            self.calls.push("reset");
        }
    }
    #[test]
    fn frm_act_buff_store_active_actor_rva_1464d0_guards_and_pushes() {
        // GAME 0x5464d0, mafia-re `game/mission/Mission.cpp:1976-1991`:
        // reserved and duplicate actors refuse; a car empties its seats
        // before it is deactivated.
        let mut active = vec![FrameKey(1)];
        let mut backend = StoreActiveFake {
            kind: BufferedActorKind::Car,
            calls: Vec::new(),
        };
        assert!(!frm_act_buff_store_active_actor(
            &mut active,
            &mut backend,
            FrameKey(1),
            [None, None]
        ));
        assert!(!frm_act_buff_store_active_actor(
            &mut active,
            &mut backend,
            FrameKey(2),
            [Some(FrameKey(2)), None]
        ));
        assert_eq!(active, vec![FrameKey(1)]);
        assert!(frm_act_buff_store_active_actor(
            &mut active,
            &mut backend,
            FrameKey(2),
            [None, None]
        ));
        assert_eq!(active, vec![FrameKey(1), FrameKey(2)]);
        assert_eq!(
            backend.calls,
            vec!["clear_seats", "deactivate_car", "reset"]
        );
    }
    struct FinishFake {
        finished: Vec<FrameKey>,
    }
    impl FrmActBuffRemoveActiveBackend for FinishFake {
        fn finish_buffered_active_actor(&mut self, actor: FrameKey) {
            self.finished.push(actor);
        }
    }
    #[test]
    fn frm_act_buff_remove_active_actor_rva_1466e0_takes_last_match() {
        // GAME 0x5466e0, mafia-re `game/mission/Mission.cpp:1995-2008`: the
        // match ends first, then the last one takes its place.
        let mut active = vec![FrameKey(1), FrameKey(2), FrameKey(2)];
        let mut backend = FinishFake {
            finished: Vec::new(),
        };
        assert!(frm_act_buff_remove_active_actor(
            &mut active,
            &mut backend,
            FrameKey(2)
        ));
        assert_eq!(backend.finished, vec![FrameKey(2)]);
        assert_eq!(active, vec![FrameKey(1), FrameKey(2)]);
        assert!(!frm_act_buff_remove_active_actor(
            &mut active,
            &mut backend,
            FrameKey(7)
        ));
        assert_eq!(active, vec![FrameKey(1), FrameKey(2)]);
    }
    struct TakebackFake {
        kind: BufferedActorKind,
        calls: Vec<&'static str>,
    }
    impl FrmActBuffTakebackBackend for TakebackFake {
        fn buffered_actor_kind(&self, _: FrameKey) -> BufferedActorKind {
            self.kind
        }
        fn reset_buffered_car(&mut self, _: FrameKey) {
            self.calls.push("reset_car");
        }
        fn rebirth_buffered_actor(&mut self, _: FrameKey) {
            self.calls.push("rebirth");
        }
    }
    #[test]
    fn frm_act_buff_is_active_actor_rva_146770_rebirths_and_takes() {
        // GAME 0x546770, mafia-re `game/mission/Mission.cpp:2015-2030`: a
        // car resets with a full tank before the shared rebirth, then the
        // last one takes the match's place.
        let mut active = vec![FrameKey(1), FrameKey(2), FrameKey(3)];
        let mut car = TakebackFake {
            kind: BufferedActorKind::Car,
            calls: Vec::new(),
        };
        assert!(frm_act_buff_is_active_actor(
            &mut active,
            &mut car,
            FrameKey(2)
        ));
        assert_eq!(car.calls, vec!["reset_car", "rebirth"]);
        assert_eq!(active, vec![FrameKey(1), FrameKey(3)]);
        let mut human = TakebackFake {
            kind: BufferedActorKind::Human,
            calls: Vec::new(),
        };
        assert!(frm_act_buff_is_active_actor(
            &mut active,
            &mut human,
            FrameKey(1)
        ));
        assert_eq!(human.calls, vec!["rebirth"]);
        assert!(!frm_act_buff_is_active_actor(
            &mut active,
            &mut human,
            FrameKey(9)
        ));
    }
    #[test]
    fn frm_act_buff_store_actor_sound_rva_146830_dedups_by_pair() {
        // GAME 0x546830, mafia-re `game/mission/Mission.cpp:2037-2047`: an
        // actor/number pair is kept at most once; the sound never updates.
        let mut buffer = Vec::new();
        frm_act_buff_store_actor_sound(&mut buffer, FrameKey(1), 4, 40);
        frm_act_buff_store_actor_sound(&mut buffer, FrameKey(1), 4, 41);
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer[0].sound, 40);
        frm_act_buff_store_actor_sound(&mut buffer, FrameKey(1), 5, 42);
        frm_act_buff_store_actor_sound(&mut buffer, FrameKey(2), 4, 43);
        assert_eq!(buffer.len(), 3);
    }
    #[test]
    fn frm_act_buff_get_actor_sound_rva_146aa0_takes_last_match() {
        // GAME 0x546aa0, mafia-re `game/mission/Mission.cpp:2053-2064`: the
        // match leaves with the last one taking its place; misses yield none.
        let mut buffer = vec![
            ActorSoundBufferEntry {
                actor: FrameKey(1),
                number: 4,
                sound: 40,
            },
            ActorSoundBufferEntry {
                actor: FrameKey(1),
                number: 5,
                sound: 41,
            },
        ];
        assert_eq!(
            frm_act_buff_get_actor_sound(&mut buffer, FrameKey(1), 4),
            Some(40)
        );
        assert_eq!(
            buffer,
            vec![ActorSoundBufferEntry {
                actor: FrameKey(1),
                number: 5,
                sound: 41,
            }]
        );
        assert_eq!(
            frm_act_buff_get_actor_sound(&mut buffer, FrameKey(1), 4),
            None
        );
    }
    struct ClearFake {
        calls: Vec<(u32, FrameKey, bool, FrameKey)>,
    }
    impl FrmActBuffClearBackend for ClearFake {
        fn teardown_buffered_entry(
            &mut self,
            actor: FrameKey,
            release_frame: bool,
            frame: FrameKey,
        ) {
            self.calls.push((0, actor, release_frame, frame));
        }
        fn release_buffered_frame(&mut self, frame: FrameKey) {
            self.calls.push((1, FrameKey(0), false, frame));
        }
        fn finish_buffered_active_actor(&mut self, actor: FrameKey) {
            self.calls.push((2, actor, false, FrameKey(0)));
        }
        fn release_buffered_sound(&mut self, sound: u32) {
            self.calls.push((3, FrameKey(sound), false, FrameKey(0)));
        }
    }
    #[test]
    fn frm_act_buff_clear_all_rva_146b70_drains_back_to_front() {
        // GAME 0x546b70, mafia-re `game/mission/Mission.cpp:2071-2092`: each
        // buffer drains from its last entry in native order, then stays empty.
        let mut buffer = vec![
            FrameActorBufferEntry {
                actor: Some(FrameKey(1)),
                frame: FrameKey(11),
                name: b"a.i3d".to_vec(),
                release_frame: true,
            },
            FrameActorBufferEntry {
                actor: None,
                frame: FrameKey(12),
                name: b"b.i3d".to_vec(),
                release_frame: false,
            },
        ];
        let mut active = vec![FrameKey(2)];
        let mut sounds = vec![ActorSoundBufferEntry {
            actor: FrameKey(2),
            number: 4,
            sound: 40,
        }];
        let mut backend = ClearFake { calls: Vec::new() };
        frm_act_buff_clear_all(&mut buffer, &mut active, &mut sounds, &mut backend);
        assert!(buffer.is_empty());
        assert!(active.is_empty());
        assert!(sounds.is_empty());
        assert_eq!(
            backend.calls,
            vec![
                (1, FrameKey(0), false, FrameKey(12)),
                (0, FrameKey(1), true, FrameKey(11)),
                (2, FrameKey(2), false, FrameKey(0)),
                (3, FrameKey(40), false, FrameKey(0)),
            ]
        );
    }
    struct SeatsFake {
        count: usize,
        cleared: Vec<(FrameKey, usize)>,
    }
    impl ClearCarSeatsBackend for SeatsFake {
        fn car_seat_count(&self, _: FrameKey) -> usize {
            self.count
        }
        fn clear_car_seat(&mut self, car: FrameKey, seat: usize) {
            self.cleared.push((car, seat));
        }
    }
    #[test]
    fn frm_act_buff_clear_car_seats_empties_back_to_front() {
        // Working name, mafia-re `game/mission/Mission.cpp:1848-1849`: the
        // static helper walks the seats from the last one; no outline entry
        // exists, so no RVA is claimed here.
        let mut backend = SeatsFake {
            count: 3,
            cleared: Vec::new(),
        };
        frm_act_buff_clear_car_seats(&mut backend, FrameKey(7));
        assert_eq!(
            backend.cleared,
            vec![(FrameKey(7), 2), (FrameKey(7), 1), (FrameKey(7), 0)]
        );
    }
    #[test]
    fn scene_error_callback_filters_error_and_log() {
        // GAME 0x540fd0, mafia-re `game/mission/Mission.cpp:699`: neither
        // CBM_ERROR (0x10) nor CBM_LOG (0x20) reaches `cbLoadScene`.
        assert_eq!(SCENE_CALLBACK_ERROR, 0x10);
        assert_eq!(SCENE_CALLBACK_LOG, 0x20);
        assert!(!scene_error_callback_forwards(SCENE_CALLBACK_ERROR));
        assert!(!scene_error_callback_forwards(SCENE_CALLBACK_LOG));
    }
    #[test]
    fn scene_error_callback_forwards_loader_traffic() {
        // Every other message, including the progress traffic the loading bar
        // needs (CBM_PROGRESS = 8, CBM_MISSION_PROGRESS = 10000), forwards.
        for message in [0, 8, 10000, 0x200, 0x400, -1] {
            assert!(scene_error_callback_forwards(message), "message {message}");
        }
    }
    #[test]
    fn scene_error_callback_sink_round_trips_params() {
        struct Sink {
            calls: Vec<(i32, u32, u32)>,
        }
        impl SceneLoadCallbackSink for Sink {
            fn report_scene_callback(&mut self, message: i32, param1: u32, param2: u32) {
                self.calls.push((message, param1, param2));
            }
        }
        let mut sink = Sink { calls: Vec::new() };
        assert!(forward_scene_callback(&mut sink, 8, 0x3f80_0000, 1));
        assert!(!forward_scene_callback(
            &mut sink,
            SCENE_CALLBACK_ERROR,
            1,
            2
        ));
        assert!(!forward_scene_callback(&mut sink, SCENE_CALLBACK_LOG, 3, 4));
        assert!(forward_scene_callback(&mut sink, 10000, 7, 1));
        assert_eq!(sink.calls, vec![(8, 0x3f80_0000, 1), (10000, 7, 1)]);
    }
    #[test]
    fn ct_hidden_4033_hides_non_sound_and_skips_sound_frames() {
        // Mission.cpp:1469-1476: CT_HIDDEN sets OBJF_HIDDEN (0x10000) unless
        // the current frame is FRAME_SOUND, and CT_UNKNOWN_B100 is skipped.
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let audio = crate::runtime_audio::RuntimeAudio::default();
            driver.bind_host_sound_backend(&mut arena, &audio).unwrap();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Initialized,
                )
                .unwrap();

            let primary = arena.scene(scene).unwrap().sectors[0].frame();
            let dummy = driver
                .create_dummy_frame(&mut arena, &resources, scene)
                .unwrap();
            arena.set_frame_name(dummy, Some(b"hidden_dummy")).unwrap();
            arena.scene_add_frame(scene, dummy).unwrap();
            arena.link_frame(dummy, Some(primary), 0).unwrap();
            arena.release(dummy).unwrap();

            let sound = driver
                .create_sound_frame(&mut arena, &resources, scene)
                .unwrap()
                .frame();
            arena.set_frame_name(sound, Some(b"hidden_sound")).unwrap();
            arena.scene_add_frame(scene, sound).unwrap();
            arena.link_frame(sound, Some(primary), 0).unwrap();
            arena.release(sound).unwrap();

            assert_ne!(arena.state(dummy).unwrap().flags & 1, 0);
            assert_ne!(arena.state(sound).unwrap().flags & 1, 0);

            let dummy_obj = chunk(
                0x4010,
                &[
                    chunk(0x10, b"hidden_dummy\0"),
                    chunk(0x4033, &[]),
                    chunk(0xb100, &[1, 2, 3, 4]),
                ]
                .concat(),
            );
            let sound_obj = chunk(
                0x4010,
                &[chunk(0x10, b"hidden_sound\0"), chunk(0x4033, &[])].concat(),
            );
            let bytes = chunk(0x4c53, &chunk(0x4000, &[dummy_obj, sound_obj].concat()));

            let mut loader =
                MissionSceneLoader::new(&arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader
                .load_prefix(
                    &mut driver,
                    &mut arena,
                    &resources,
                    &mut screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();

            assert_eq!(loader.finished_objects, 2);
            assert_eq!(arena.state(dummy).unwrap().flags & 1, 0);
            assert_ne!(arena.state(sound).unwrap().flags & 1, 0);
            loader
                .release_pending_visual_replacement(&mut arena)
                .unwrap();
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
        });
    }
    #[test]
    fn animated_model_list_insertion_records_animated_models_and_clears_on_teardown() {
        // Mission.cpp:1491-1497 (GAME 0x546d30): models with an animation set
        // at slot 0 are pushed to `anim_models` with `game_model: false`.
        struct TestControllerFactory;
        impl crate::model_animation_runtime::ModelControllerFactory for TestControllerFactory {
            type Error = std::convert::Infallible;
            fn allocate(
                &mut self,
                owner: crate::model_animation_runtime::ModelAnimationDestination,
            ) -> Result<
                Option<crate::model_animation_runtime::ModelControllerAllocation>,
                Self::Error,
            > {
                Ok(Some(
                    crate::model_animation_runtime::ModelControllerAllocation::new(owner, false),
                ))
            }
            fn allocation_failed(
                &mut self,
                _: crate::model_animation_runtime::ModelControllerAllocationFailure,
            ) -> Result<(), Self::Error> {
                Ok(())
            }
        }

        with_scene(|driver, arena, resources, screen, scene| {
            let primary = arena.scene(scene).unwrap().sectors[0].frame();
            let animated = driver.create_model_frame(arena, resources, scene).unwrap();
            let anim_root = animated.root();
            arena
                .set_frame_name(anim_root, Some(b"anim_model"))
                .unwrap();
            arena.scene_add_frame(scene, anim_root).unwrap();
            arena.link_frame(anim_root, Some(primary), 0).unwrap();
            arena.release(anim_root).unwrap();

            let set = arena.animation_sets_mut().create();
            arena
                .set_original_model_animation_set(
                    animated,
                    Some(set),
                    0,
                    1.0,
                    0,
                    &mut TestControllerFactory,
                )
                .unwrap();
            assert!(arena
                .original_model_animation_set(animated, 0)
                .unwrap()
                .is_some());

            let static_model = driver.create_model_frame(arena, resources, scene).unwrap();
            let static_root = static_model.root();
            arena
                .set_frame_name(static_root, Some(b"static_model"))
                .unwrap();
            arena.scene_add_frame(scene, static_root).unwrap();
            arena.link_frame(static_root, Some(primary), 0).unwrap();
            arena.release(static_root).unwrap();

            let obj1 = chunk(0x4010, &chunk(0x10, b"anim_model\0"));
            let obj2 = chunk(0x4010, &chunk(0x10, b"static_model\0"));
            let bytes = chunk(0x4c53, &chunk(0x4000, &[obj1, obj2].concat()));

            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();

            assert_eq!(loader.finished_objects, 2);
            assert_eq!(
                loader.anim_models(),
                &[AnimatedSceneModel {
                    model: anim_root,
                    game_model: false,
                }]
            );
            loader.release_pending_visual_replacement(arena).unwrap();
            assert!(loader.anim_models().is_empty());
        });
    }
    #[test]
    fn time_shifts_chunk_parses_entries_skips_unknown_and_clears_on_teardown() {
        let make_tshift = |flags: u16, u_speed: f32, v_speed: f32, name: &[u8]| -> Vec<u8> {
            let mut payload = Vec::new();
            payload.extend_from_slice(&flags.to_le_bytes());
            payload.extend_from_slice(&u_speed.to_le_bytes());
            payload.extend_from_slice(&v_speed.to_le_bytes());
            payload.extend_from_slice(&(name.len() as i32).to_le_bytes());
            payload.extend_from_slice(name);
            chunk(0xae03, &payload)
        };

        with_scene(|driver, arena, resources, screen, scene| {
            let tshifts = chunk(
                0xae02,
                &[
                    make_tshift(0x0001, 0.25, -0.5, b"water_mesh"),
                    chunk(0xae99, &[1, 2, 3, 4]),
                    make_tshift(0x0003, 1.5, 0.0, b"sky_clouds"),
                ]
                .concat(),
            );
            let bytes = chunk(0x4c53, &tshifts);

            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();

            assert_eq!(
                loader.time_shifts(),
                &[
                    SceneTimeShift {
                        flags: 0x0001,
                        u_speed: 0.25,
                        v_speed: -0.5,
                        frame_name: b"water_mesh".to_vec(),
                    },
                    SceneTimeShift {
                        flags: 0x0003,
                        u_speed: 1.5,
                        v_speed: 0.0,
                        frame_name: b"sky_clouds".to_vec(),
                    },
                ]
            );
            loader.release_pending_visual_replacement(arena).unwrap();
            assert!(loader.time_shifts().is_empty());
        });
    }
    #[test]
    fn weather_params_and_dummies_chunks_parse_and_clear_on_teardown() {
        with_scene(|driver, arena, resources, screen, scene| {
            let mut params_payload = Vec::new();
            for (param, value) in [(0i32, 1u32), (10i32, 500u32)] {
                params_payload.extend_from_slice(&param.to_le_bytes());
                params_payload.extend_from_slice(&value.to_le_bytes());
            }
            let mut dummies_payload = Vec::new();
            dummies_payload.extend_from_slice(&3i32.to_le_bytes());
            let d1 = b"rain_box_01\0";
            dummies_payload.extend_from_slice(&(d1.len() as i32).to_le_bytes());
            dummies_payload.extend_from_slice(d1);
            dummies_payload.extend_from_slice(&0i32.to_le_bytes());
            let d2 = b"rain_box_02\0";
            dummies_payload.extend_from_slice(&(d2.len() as i32).to_le_bytes());
            dummies_payload.extend_from_slice(d2);

            let bytes = chunk(
                0x4c53,
                &[
                    chunk(0xaef0, &params_payload),
                    chunk(0xaef1, &dummies_payload),
                ]
                .concat(),
            );

            let mut loader =
                MissionSceneLoader::new(arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader
                .load_prefix(
                    driver,
                    arena,
                    resources,
                    screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();

            assert_eq!(
                loader.weather_params(),
                &[
                    SceneWeatherParam { param: 0, value: 1 },
                    SceneWeatherParam {
                        param: 10,
                        value: 500,
                    },
                ]
            );
            assert_eq!(loader.weather_dummies(), &[d1.to_vec(), d2.to_vec()]);
            loader.release_pending_visual_replacement(arena).unwrap();
            assert!(loader.weather_params().is_empty());
            assert!(loader.weather_dummies().is_empty());
        });
    }
    #[test]
    fn time_shifts_chunk_rejects_out_of_bounds_frame_name_length() {
        for bad_len in [256i32, -1i32] {
            with_scene(|driver, arena, resources, screen, scene| {
                let mut payload = Vec::new();
                payload.extend_from_slice(&0u16.to_le_bytes());
                payload.extend_from_slice(&0.0f32.to_le_bytes());
                payload.extend_from_slice(&0.0f32.to_le_bytes());
                payload.extend_from_slice(&bad_len.to_le_bytes());
                let bytes = chunk(0x4c53, &chunk(0xae02, &chunk(0xae03, &payload)));

                let mut loader = MissionSceneLoader::new(arena, scene)
                    .unwrap_or_else(|e| panic!("{}", e.detail));
                let err = loader
                    .load_prefix(
                        driver,
                        arena,
                        resources,
                        screen,
                        GameCameraProjection {
                            global_mode: 0,
                            screen_flag_46f4: false,
                        },
                        &bytes,
                    )
                    .unwrap_err();
                assert!(
                    err.detail.contains("out of 0..=255 bounds"),
                    "unexpected error for len {bad_len}: {}",
                    err.detail
                );
                loader.release_pending_visual_replacement(arena).unwrap();
            });
        }
    }
    #[test]
    fn empty_sound_filename_skips_opening_without_error() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            let mut arena = ModelArena::default();
            let mut resources = SceneResources::default();
            let mut textures = TextureResources::new().unwrap();
            let mut storage = CpuTextureStorage::default();
            let mut driver = DriverSceneOwner::default();
            let audio = crate::runtime_audio::RuntimeAudio::default();
            driver.bind_host_sound_backend(&mut arena, &audio).unwrap();
            let mut screen = Screen { calls: Vec::new() };
            let scene = driver
                .create_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    &mut screen,
                    &mut MissingImages,
                    NativeSceneSoundDriver::Initialized,
                )
                .unwrap();
            let sound_obj = chunk(
                0x4010,
                &[
                    chunk(0x4011, &4u32.to_le_bytes()),
                    chunk(0x10, b"silent_sound\0"),
                    chunk(0x4060, &chunk(0x10, b"\0")),
                ]
                .concat(),
            );
            let bytes = chunk(0x4c53, &chunk(0x4000, &sound_obj));

            let mut loader =
                MissionSceneLoader::new(&arena, scene).unwrap_or_else(|e| panic!("{}", e.detail));
            loader
                .load_prefix(
                    &mut driver,
                    &mut arena,
                    &resources,
                    &mut screen,
                    GameCameraProjection {
                        global_mode: 0,
                        screen_flag_46f4: false,
                    },
                    &bytes,
                )
                .unwrap();

            assert_eq!(loader.finished_objects, 1);
            loader
                .release_pending_visual_replacement(&mut arena)
                .unwrap();
            resources
                .close_constructed_scene(&mut arena, scene, &mut textures, &mut storage)
                .unwrap();
            driver
                .release_scene(
                    &mut DriverSceneContext {
                        arena: &mut arena,
                        resources: &mut resources,
                        textures: &mut textures,
                        storage: &mut storage,
                    },
                    scene,
                )
                .unwrap();
        });
    }
    include!("mission_visual_replacement_tests.rs");
}

#[cfg(test)]
#[path = "mission_scene_sound_identity_tests.rs"]
mod sound_identity_tests;
