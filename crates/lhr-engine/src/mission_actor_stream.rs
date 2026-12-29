//! Ordered actor arm of Game.exe scene2 loader RVA0x141030 (544a16..544b8d).
//! PC SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27.
//! This requires the preceding loader's actual name map and materialized frames.
//! It is not MissionOpen, GameInit, a scene constructor or a running mission.
use crate::actor_frames::{FrameUserData, ModelActorFrames};
use crate::actor_world::*;
use crate::bridge_actor::{derive_sibling_name, model_name_starts_with_l};
use crate::frame_lookup::ModelFrameLookup;
use crate::frame_transform::FrameKey;
use crate::human_actor::ActorDataReader;
use crate::model_loading::ModelArena;
use crate::original_program::{ProgramBackend, ProgramReplacement, ProgramSliceReader};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::traffic_generator::TrafficChunkReader;
use lhr_assets::scene_actor_stream::{scene2_root, Chunk};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct MissionActorError {
    pub offset: usize,
    pub actor: Option<ActorReferenceId>,
    pub detail: String,
}
/// The map is populated only by explicit preceding-loader publication, in that
/// caller's actual order. An absent lookup inserts a null slot, as547170 does.
/// It never enumerates a scene or manufactures frames from inspection metadata.
/// This is a logical host map projection; native C_str/map allocation, reference
/// counting and tree balancing are not claimed as reconstructed functions.
/// Keys preserve every non-NUL source byte. Game's comparator at 53efb0 uses
/// unsigned-byte strcmp ordering, which matches Vec<u8>'s lexicographic order.
pub struct OriginalLoadMap {
    slots: BTreeMap<Vec<u8>, Option<FrameReferenceId>>,
}
impl OriginalLoadMap {
    /// Begin the actual preceding loader's empty local map. This does not assert
    /// that its scene/model construction phase has been implemented or finished.
    pub fn for_preceding_loader() -> Self {
        Self {
            slots: BTreeMap::new(),
        }
    }
    pub fn publish_loaded_frame(
        &mut self,
        arena: &ModelArena,
        name: &[u8],
        frame: FrameReferenceId,
    ) -> Result<(), String> {
        valid_name(name)?;
        validate_frame(arena, frame)?;
        self.slots.insert(name.to_vec(), Some(frame));
        Ok(())
    }
    pub fn slot(&self, name: &[u8]) -> Option<Option<FrameReferenceId>> {
        self.slots.get(name).copied()
    }
    /// Original object/actor loader lookup: a missing key acquires a null slot
    /// before a later factory call. No frame is manufactured by the map.
    pub fn lookup_or_insert_null(
        &mut self,
        name: &[u8],
    ) -> Result<Option<FrameReferenceId>, String> {
        valid_name(name)?;
        Ok(*self.slots.entry(name.to_vec()).or_insert(None))
    }
}
pub struct MissionActorLoader {
    pub world: ActorWorld,
    load_map: Option<OriginalLoadMap>,
    pub current_actor: Option<ActorReferenceId>,
    pub current_frame: Option<FrameReferenceId>,
    current_kind: Option<u32>,
    pub interrupted_offset: Option<usize>,
    /// Absolute byte position reached by the current bounded read.
    pub cursor: usize,
    /// Exact current ae21 bytes survive an interrupted Installation call.
    pub current_record: Vec<u8>,
    pub pending_load_data: Option<Vec<u8>>,
}
impl MissionActorLoader {
    pub fn new(world: ActorWorld, load_map: OriginalLoadMap) -> Self {
        Self {
            world,
            load_map: Some(load_map),
            current_actor: None,
            current_frame: None,
            current_kind: None,
            interrupted_offset: None,
            cursor: 0,
            current_record: Vec::new(),
            pending_load_data: None,
        }
    }
    /// An enclosing scene loader supplies its actual map at each root. No
    /// independent map or scene snapshot is constructed by this owner.
    pub fn borrowing_scene_map(world: ActorWorld) -> Self {
        Self {
            world,
            load_map: None,
            current_actor: None,
            current_frame: None,
            current_kind: None,
            interrupted_offset: None,
            cursor: 0,
            current_record: Vec::new(),
            pending_load_data: None,
        }
    }
    /// Publish the slot assignment performed by the preceding original loader
    /// after it has created/loaded this frame. The live arena identity is checked.
    pub fn publish_loaded_frame(
        &mut self,
        arena: &ModelArena,
        name: &[u8],
        frame: FrameReferenceId,
    ) -> Result<(), String> {
        self.load_map
            .as_mut()
            .ok_or("actor loader borrows the enclosing scene map")?
            .publish_loaded_frame(arena, name, frame)
    }
    pub fn load_map_slot(&self, name: &[u8]) -> Option<Option<FrameReferenceId>> {
        self.load_map.as_ref().and_then(|map| map.slot(name))
    }
    /// Original C_bridge::Init tail for kind 20 after the base init: derive
    /// the sibling flap name from the actor frame's own name, resolve it
    /// through the enclosing scene map, and record the handle, L-flag and
    /// shared sector refresh. A missing sibling fails closed like the native
    /// null FindFrame result. Arena names stand in for the native
    /// model.frame composition; both spell the frame's own name here.
    fn link_bridge_actor(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameReferenceId,
        arena: &ModelArena,
        map: &OriginalLoadMap,
    ) -> Result<bool, String> {
        let key = crate::frame_transform::FrameKey(frame.identity());
        let name = arena
            .frame(key)
            .map_err(|e| format!("{e:?}"))?
            .name_bytes
            .clone();
        let sibling = match derive_sibling_name(&name) {
            Some(derived) => map.slot(&derived).flatten(),
            None => None,
        };
        let starts_with_l = model_name_starts_with_l(&name);
        self.world
            .init_bridge_linked(actor, sibling, starts_with_l)
            .map_err(|e| format!("{e:?}"))
    }
    /// Original C_box_new::Init (GAME 0x567540) for kind 35 after the base
    /// init: `C_PhThing::Init`'s tail (GAME 0x459fd0: the position, the
    /// matrices and the direction from the world matrix, then
    /// `DebustizeFrame`), then the box defaults and the weight from the
    /// refreshed frame hierarchy volume (the native 0x40-flag
    /// UpdateHRBoundVol plus error propagation, mirrored by the shared
    /// helper). Unresolvable bounds fail closed (a host refusal: native
    /// GetHRBoundVolume has no failure), and the six defaults are stored
    /// only once the bounds are read, where native code stores them first.
    /// The GetScale refresh feeds no stored member and has no equivalent
    /// call here.
    fn link_box_actor(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameReferenceId,
        arena: &mut ModelArena,
    ) -> Result<bool, String> {
        self.world.ph_thing_init(arena, actor)?;
        let key = FrameKey(frame.identity());
        let bounds = arena
            .hr_bound_volume(key)
            .map_err(|e| format!("{e:?}"))?
            .bbox;
        let volume = crate::box_new_actor::box_init_volume(bounds);
        self.world
            .init_box_volume(actor, volume)
            .map_err(|e| format!("{e:?}"))
    }
    /// Original C_clock::Init tail for kind 34 after the base init: resolve
    /// the Mala/Velka/Sekundova visual hand frames and record the handles. A
    /// missing hour or minute hand fails closed like the native refused init;
    /// a missing second hand stays admitted with a zero word, since the clock
    /// may lack one. ENUMF_VISUAL is 0x1 (mafia-re ls3df/I3D/I3D.h:211).
    fn link_clock_actor(
        &mut self,
        actor: ActorReferenceId,
        frame: FrameReferenceId,
        arena: &mut ModelArena,
    ) -> Result<bool, String> {
        let mut frames = ModelActorFrames::borrow(arena, true);
        let hour = frames
            .find_child(&mut self.world, frame, b"Mala", 0x1)
            .map_err(|e| format!("{e:?}"))?;
        let minute = frames
            .find_child(&mut self.world, frame, b"Velka", 0x1)
            .map_err(|e| format!("{e:?}"))?;
        let second = frames
            .find_child(&mut self.world, frame, b"Sekundova", 0x1)
            .map_err(|e| format!("{e:?}"))?;
        self.world
            .init_clock_linked(actor, hour, minute, second)
            .map_err(|e| format!("{e:?}"))
    }
    /// Actual installation bytes feed the same ordered executor used by an
    /// enclosing scene loader. Non-actor phases must already have been loaded
    /// by the caller; this method supplies no substitute implementation for them.
    pub fn load_from_installation<
        B: ActorAllocationBackend + ActorCollectionBackend + ActorDeallocationBackend + ProgramBackend,
    >(
        &mut self,
        installation: &lhr_assets::Installation,
        mission: &str,
        arena: &mut ModelArena,
        replacements: &[ProgramReplacement],
        backend: &mut B,
    ) -> Result<(), MissionActorError> {
        let path = format!("missions/{mission}/scene2.bin");
        let bytes = installation
            .read(&path)
            .map_err(|e| self.error(0, e.to_string()))?;
        let native_mission_path = format!("missions\\{mission}");
        let root = scene2_root(&bytes).map_err(|e| self.error(0, e.to_string()))?;
        for chunk in root.children() {
            let chunk = chunk.map_err(|e| self.error(0, e.to_string()))?;
            if chunk.kind == 0xae20 {
                self.load_collection(
                    chunk,
                    arena,
                    Some(native_mission_path.as_bytes()),
                    replacements,
                    backend,
                )?;
            }
        }
        Ok(())
    }
    fn error(&mut self, offset: usize, detail: String) -> MissionActorError {
        if self.interrupted_offset.is_none() {
            self.interrupted_offset = Some(offset);
        }
        MissionActorError {
            offset,
            actor: self.current_actor,
            detail,
        }
    }
    pub fn load_collection<
        B: ActorAllocationBackend + ActorCollectionBackend + ActorDeallocationBackend + ProgramBackend,
    >(
        &mut self,
        collection: Chunk<'_>,
        arena: &mut ModelArena,
        mission_path: Option<&[u8]>,
        replacements: &[ProgramReplacement],
        backend: &mut B,
    ) -> Result<(), MissionActorError> {
        let Some(mut map) = self.load_map.take() else {
            return Err(self.error(
                collection.offset,
                "actor loader requires the enclosing scene map".into(),
            ));
        };
        // Move, rather than copy, the original map. Restore it on every result.
        let result = self.load_collection_with_map(
            collection,
            arena,
            &mut map,
            mission_path,
            replacements,
            backend,
        );
        self.load_map = Some(map);
        result
    }
    pub fn load_collection_with_map<
        B: ActorAllocationBackend + ActorCollectionBackend + ActorDeallocationBackend + ProgramBackend,
    >(
        &mut self,
        collection: Chunk<'_>,
        arena: &mut ModelArena,
        map: &mut OriginalLoadMap,
        mission_path: Option<&[u8]>,
        replacements: &[ProgramReplacement],
        backend: &mut B,
    ) -> Result<(), MissionActorError> {
        self.load_collection_with_car_resources(
            collection,
            arena,
            map,
            mission_path,
            replacements,
            backend,
            None,
        )
    }
    #[allow(clippy::too_many_arguments)] // Existing source owners plus borrowed original car resources.
    pub fn load_collection_with_car_resources<
        B: ActorAllocationBackend + ActorCollectionBackend + ActorDeallocationBackend + ProgramBackend,
    >(
        &mut self,
        collection: Chunk<'_>,
        arena: &mut ModelArena,
        map: &mut OriginalLoadMap,
        mission_path: Option<&[u8]>,
        replacements: &[ProgramReplacement],
        backend: &mut B,
        installation: Option<&lhr_assets::Installation>,
    ) -> Result<(), MissionActorError> {
        if self.interrupted_offset.is_some() {
            return Err(self.error(
                collection.offset,
                "mission actor loading is interrupted".into(),
            ));
        }
        if collection.kind != 0xae20 {
            return Err(self.error(
                collection.offset,
                "expected original actor collection ae20".into(),
            ));
        }
        self.cursor = collection.offset + 6;
        for record in collection.children() {
            let record = record.map_err(|e| self.error(collection.offset, e.to_string()))?;
            self.cursor = record.offset + 6;
            if record.kind != 0xae21 {
                self.cursor = record.offset + record.raw.len();
                continue;
            }
            self.current_record = record.raw.to_vec();
            self.pending_load_data = None;
            self.current_actor = None;
            self.current_frame = None;
            self.current_kind = None;
            for field in record.children() {
                let field = field.map_err(|e| self.error(record.offset, e.to_string()))?;
                self.cursor = field.offset + 6;
                if let Err(detail) = self.field(
                    field,
                    arena,
                    map,
                    mission_path,
                    replacements,
                    backend,
                    installation,
                ) {
                    return Err(self.error(field.offset, detail));
                }
                self.cursor = field.offset + field.raw.len();
            }
            self.cursor = record.offset + record.raw.len();
        }
        self.cursor = collection.offset + collection.raw.len();
        Ok(())
    }
    #[allow(clippy::too_many_arguments)] // Ordered source field dispatch borrows the same live owners.
    fn field<
        B: ActorAllocationBackend + ActorCollectionBackend + ActorDeallocationBackend + ProgramBackend,
    >(
        &mut self,
        field: Chunk<'_>,
        arena: &mut ModelArena,
        map: &mut OriginalLoadMap,
        mission_path: Option<&[u8]>,
        replacements: &[ProgramReplacement],
        backend: &mut B,
        installation: Option<&lhr_assets::Installation>,
    ) -> Result<(), String> {
        match field.kind {
            0xae23 => {
                let end = field
                    .payload
                    .iter()
                    .position(|x| *x == 0)
                    .ok_or("unterminated actor frame name")?;
                // C_chunk::ReadString descends to the declared field end
                // before returning to the map/frame effects, including padding.
                self.cursor = field.offset + field.raw.len();
                let name = &field.payload[..end];
                self.current_frame = map.lookup_or_insert_null(name)?;
                self.current_actor = None;
                self.current_kind = None;
                if let Some(frame) = self.current_frame {
                    validate_frame(arena, frame)?;
                    let frames = ModelActorFrames::borrow(arena, true);
                    if matches!(
                        frames.actor_data(frame).map_err(|e| format!("{e:?}"))?,
                        FrameActorData::Present(Some(_))
                    ) {
                        self.current_frame = None;
                    }
                }
            }
            0xae22 => {
                let raw = field.payload.get(..4).ok_or("truncated actor kind")?;
                let kind = u32::from_le_bytes(raw.try_into().unwrap());
                // C_chunk::ReadDword descends before CreateActor/Init. Keep
                // that reached input prefix even when a later effect fails.
                self.cursor = field.offset + field.raw.len();
                if let Some(frame) = self.current_frame {
                    self.current_actor = match self.world.create_actor(kind, backend) {
                        Ok(actor) => actor,
                        Err(error) => {
                            self.current_actor = error.actor;
                            return Err(format!("{error:?}"));
                        }
                    };
                    self.current_kind = Some(kind);
                    if let Some(actor) = self.current_actor {
                        if kind == 12 {
                            // Original C_traffic_car::Init global refresh
                            // precedes the base init and persists even when
                            // the base init refuses the frame.
                            self.world.refresh_traffic_tuning();
                        }
                        // The frames borrow ends before the linked bridge tail
                        // borrows the arena; both observe the same owners.
                        let mut admitted = {
                            let mut frames = ModelActorFrames::borrow(arena, true)
                                .with_car_resources(installation);
                            self.world
                                .init(actor, Some(frame), &mut frames)
                                .map_err(|e| format!("{e:?}"))?
                        };
                        if admitted && kind == 10 {
                            // Original C_bottle::Init (GAME 0x4123c0) runs
                            // DebustizeFrame(frm) after C_actor::Init(frm).
                            let key = validate_frame(arena, frame)?;
                            debustize_frame(arena, Some(key))?;
                        }
                        if admitted && kind == 32 {
                            // Original C_public_physics::Init (GAME 0x443850)
                            // delegates to C_PhThing::Init (GAME 0x459fd0).
                            self.world.ph_thing_init(arena, actor)?;
                        }
                        if admitted && kind == 20 {
                            // Original C_bridge::Init tail after the base
                            // init: the sibling flap frame resolves through
                            // the enclosing scene map for the +0x90 handle.
                            admitted = self.link_bridge_actor(actor, frame, arena, map)?;
                        }
                        if admitted && kind == 35 {
                            // Original C_box_new::Init tail after the base
                            // init: C_PhThing::Init's matrices and
                            // DebustizeFrame, then the box defaults and the
                            // weight from the frame hierarchy volume.
                            // Unresolvable bounds fail closed like a refused
                            // base init.
                            admitted = self.link_box_actor(actor, frame, arena)?;
                        }
                        if admitted && kind == 34 {
                            // Original C_clock::Init tail after the base
                            // init: the Mala/Velka/Sekundova visual hand
                            // frames. Missing hour/minute hands fail closed
                            // like a refused base init.
                            admitted = self.link_clock_actor(actor, frame, arena)?;
                        }
                        if admitted {
                            //547220, then53fea0(actor,false), before frame userdata publication.
                            self.world
                                .mark_scene_loaded(actor)
                                .map_err(|e| format!("{e:?}"))?;
                            self.world
                                .add_actor(Some(actor), false, backend)
                                .map_err(|e| format!("{e:?}"))?;
                            let key = validate_frame(arena, frame)?;
                            publish_actor_data(arena, key, actor)?;
                        } else {
                            let mut frames = ModelActorFrames::borrow(arena, true)
                                .with_car_resources(installation);
                            if kind == 18 {
                                self.world
                                    .release_traffic_generator(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 4 {
                                self.world
                                    .release_car(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 2 {
                                self.world
                                    .release_player(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 27 {
                                self.world
                                    .release_entity(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 8 {
                                self.world
                                    .release_railway(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 5 {
                                self.world
                                    .release_detector(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 20 {
                                self.world
                                    .release_bridge(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 6 {
                                self.world
                                    .release_door(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 12 {
                                self.world
                                    .release_traffic_car(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 25 {
                                self.world
                                    .release_pumper(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 35 {
                                self.world
                                    .release_box_new(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 34 {
                                self.world
                                    .release_clock(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 33 {
                                self.world
                                    .release_actor_shot(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 38 {
                                self.world
                                    .release_rail_generator(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 36 {
                                self.world
                                    .release_car(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 28 {
                                self.world
                                    .release_racecam(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 9 {
                                self.world
                                    .release_dyn_object(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 10 {
                                self.world
                                    .release_bottle(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 21 {
                                self.world
                                    .release_dog(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 22 {
                                self.world
                                    .release_airplane(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 23 {
                                self.world
                                    .release_seagull(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 24 {
                                self.world
                                    .release_turnout(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 29 {
                                self.world
                                    .release_scatter(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 30 {
                                self.world
                                    .release_wagon(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 31 {
                                self.world
                                    .release_irenka(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else if kind == 32 {
                                self.world
                                    .release_public_physics_actor(actor, &mut frames, backend)
                                    .map_err(|e| format!("{e:?}"))?;
                            } else {
                                self.world
                                    .release(actor, &mut ReleaseFrames { frames, backend })
                                    .map_err(|e| format!("{e:?}"))?;
                            }
                            self.current_actor = None;
                        }
                    }
                }
            }
            0xae24 => {
                if let Some(actor) = self.current_actor {
                    if !field.payload.is_empty()
                        || self.current_kind == Some(18)
                        || self.current_kind == Some(20)
                    {
                        self.pending_load_data = Some(field.payload.to_vec());
                        if self.current_kind == Some(18) {
                            let mut reader = TrafficChunkReader::new(field.payload);
                            let result =
                                self.world
                                    .load_traffic_generator_data(actor, &mut reader, backend);
                            self.cursor = field.offset + 6 + reader.position();
                            result.map_err(|e| format!("{e:?}"))?;
                            self.pending_load_data = None;
                            return Ok(());
                        }
                        if self.current_kind == Some(4) || self.current_kind == Some(36) {
                            // C_car_ex::LoadData (STUB 0x42f110) falls through
                            // to the C_car::LoadData stub (mafia-re C_car.cpp
                            // :523-526, parses nothing, base true); kind 36
                            // therefore skips inside load_car_data while kind
                            // 4 runs the deep source conversion.
                            let mut reader = ActorDataReader::new(field.payload);
                            let result = self.world.load_car_data(actor, &mut reader, arena);
                            self.cursor = field.offset + 6 + reader.position();
                            result.map_err(|e| format!("{e:?}"))?;
                            self.pending_load_data = None;
                            return Ok(());
                        }
                        if matches!(self.current_kind, Some(2 | 27)) {
                            let mut reader = ActorDataReader::new(field.payload);
                            let result = if self.current_kind == Some(27) {
                                let frames = ModelFrameLookup::borrow(arena, true);
                                self.world.load_entity_data(
                                    actor,
                                    &mut reader,
                                    replacements,
                                    mission_path,
                                    &frames,
                                    backend,
                                )
                            } else {
                                self.world.load_human_data(actor, &mut reader)
                            };
                            self.cursor = field.offset + 6 + reader.position();
                            result.map_err(|e| format!("{e:?}"))?;
                            self.pending_load_data = None;
                            return Ok(());
                        }
                        if self.current_kind == Some(1) {
                            // Base vtable623248+50 ->4aa490: MOV AL,1;RET4.
                            // This actual literal-success leaf reads no payload.
                            // The outer chunk reader skips its remaining bytes.
                            self.pending_load_data = None;
                            return Ok(());
                        }
                        if self.current_kind == Some(8) {
                            self.world
                                .load_railway_data(actor, field.payload)
                                .map_err(|e| format!("{e:?}"))?;
                            self.pending_load_data = None;
                            return Ok(());
                        }
                        if self.current_kind == Some(20) {
                            // Original C_bridge::LoadData reads no scene2
                            // payload: it opens tables\parnik.def into shared
                            // storage. The record is skipped by its declared
                            // extent after this zero-consumption load, as for
                            // kind 1.
                            let installation =
                                installation.ok_or("bridge table source unavailable")?;
                            let bytes = installation
                                .read("tables/parnik.def")
                                .map_err(|e| format!("{e:?}"))?;
                            self.world.configure_bridge_table(Some(bytes));
                            let result = self.world.load_bridge_data(actor);
                            self.cursor = field.offset + 6;
                            result.map_err(|e| format!("{e:?}"))?;
                            self.pending_load_data = None;
                            return Ok(());
                        }
                        if self.current_kind != Some(5) {
                            if self.current_kind == Some(35) {
                                // Original C_box_new::LoadData flag dispatch
                                // over the record payload, with the trailing
                                // density clamp on every path.
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_box_new_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(25) {
                                // Original C_pumper::LoadData over the record
                                // payload: one ignored flag byte, the
                                // counter/mode/price words and the indexed
                                // slot block, each read individually guarded.
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_pumper_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(12) {
                                // Original C_traffic_car::LoadData version
                                // dispatch over the record payload: versions 4
                                // and 5 share the four-word header plus the
                                // counted element array; other versions
                                // consume only the version word.
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_traffic_car_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(6) {
                                // Original C_door::LoadData version dispatch
                                // over the record payload: versions 5-8
                                // populate ascending field prefixes, version 8
                                // the full set; other versions consume only
                                // the version word. Truncated tails keep
                                // constructor values field by field.
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_door_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(34) {
                                // C_clock has no scene2 LoadData override: it
                                // reads no payload and reports native success.
                                // The record is skipped by its declared extent
                                // after this zero-consumption load, as for
                                // kind 1.
                                let result = self.world.load_clock_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(33) {
                                // C_actor_shot has no scene2 LoadData override:
                                // it reads no payload and reports native
                                // success. The record is skipped by its
                                // declared extent after this zero-consumption
                                // load, as for kind 1.
                                let result = self.world.load_actor_shot_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(38) {
                                // Original C_rail_generator::LoadData (STUB
                                // 0x596710) delegates to C_actor::LoadData: it
                                // reads no payload and reports native success.
                                // The record is skipped by its declared extent
                                // after this zero-consumption load, as for
                                // kind 1.
                                let result = self.world.load_rail_generator_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(28) {
                                // Original C_racecam::LoadData (STUB 0x5962e0)
                                // delegates to C_actor::LoadData: it reads no
                                // payload and reports native success. The
                                // record is skipped by its declared extent
                                // after this zero-consumption load, as for
                                // kind 1.
                                let result = self.world.load_racecam_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(9) {
                                // Original C_dyn_object::LoadData (GAME 0x419b80):
                                // 24-byte payload (`version == 0x11`, density,
                                // friction, side_friction, restitution,
                                // is_cylinder, 3B padding).
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_dyn_object_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(10) {
                                // Original C_bottle::LoadData (0x4aa490): 0-byte no-op.
                                let result = self.world.load_bottle_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(21) {
                                // Original C_dog::LoadData (GAME 0x434410):
                                // 46-byte payload.
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_dog_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(22) {
                                // Original C_airplane::LoadData (GAME 0x4097c0):
                                // 69-byte payload (preserving subnormal f32s).
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_airplane_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(23) {
                                // Original C_seagull::LoadData (0x4aa440): 0-byte no-op.
                                let result = self.world.load_seagull_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(24) {
                                // Original C_turnout::LoadData (GAME 0x4bc600):
                                // 90-byte payload.
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_turnout_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(29) {
                                // Original C_scatter::LoadData (GAME 0x58e470):
                                // 32-byte payload (no version byte).
                                let mut reader = ActorDataReader::new(field.payload);
                                let result = self.world.load_scatter_data(actor, &mut reader);
                                self.cursor = field.offset + 6 + reader.position();
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(30) {
                                // Original C_wagon::LoadData (0x4aa440): 0-byte no-op.
                                let result = self.world.load_wagon_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(31) {
                                // Original C_irenka::LoadData (0x4aa490): 0-byte no-op.
                                let result = self.world.load_irenka_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            if self.current_kind == Some(32) {
                                // Original C_public_physics::LoadData (0x4aa490): 0-byte no-op.
                                let result = self.world.load_public_physics_data(actor);
                                self.cursor = field.offset + 6;
                                result.map_err(|e| format!("{e:?}"))?;
                                self.pending_load_data = None;
                                return Ok(());
                            }
                            return Err(format!(
                                "unimplemented actor kind {:?} virtual LoadData+50; actor prefix retained",
                                self.current_kind
                            ));
                        }
                        let frames = ModelFrameLookup::borrow(arena, true);
                        let mut reader = ProgramSliceReader::new(field.payload);
                        let result = self.world.load_detector_data(
                            actor,
                            &mut reader,
                            replacements,
                            mission_path,
                            &frames,
                            backend,
                        );
                        self.cursor = field.offset + 6 + reader.position();
                        result.map_err(|e| format!("{e:?}"))?;
                        self.pending_load_data = None;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
///544b2c..544b45 rereads current userdata after Init and AddActor. Existing
/// records are reused;547130 receives that same record and does not free it.
fn publish_actor_data(
    arena: &mut ModelArena,
    key: FrameKey,
    actor: ActorReferenceId,
) -> Result<(), String> {
    let record = match arena.user_data(key).map_err(|e| format!("{e:?}"))? {
        FrameUserData::Null => arena
            .create_actor_data_record(Some(actor))
            .map_err(|e| format!("{e:?}"))?,
        FrameUserData::ActorRecord(record) => {
            arena
                .set_actor_data_record(record, Some(actor))
                .map_err(|e| format!("{e:?}"))?;
            record
        }
        FrameUserData::Opaque | FrameUserData::ExternalRecord(_) => {
            return Err("unsupported mission frame userdata owner".into());
        }
    };
    arena
        .set_user_data(key, FrameUserData::ActorRecord(record))
        .map_err(|e| format!("{e:?}"))
}
fn valid_name(name: &[u8]) -> Result<(), String> {
    if !name.contains(&0) {
        Ok(())
    } else {
        Err("unsupported actor map name domain".into())
    }
}
fn validate_frame(arena: &ModelArena, frame: FrameReferenceId) -> Result<FrameKey, String> {
    let key = FrameKey(frame.identity());
    if arena.lookup_reference(key) != frame {
        return Err("stale actor load-map frame".into());
    }
    arena.frame(key).map_err(|e| format!("{e:?}"))?;
    Ok(key)
}
struct ReleaseFrames<'a, 'b, B> {
    frames: ModelActorFrames<'a>,
    backend: &'b mut B,
}
impl<B: ActorDeallocationBackend> ActorDeallocationBackend for ReleaseFrames<'_, '_, B> {
    fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String> {
        self.backend.free_actor(world, identity)
    }
}
impl<B> ActorFrameBackend for ReleaseFrames<'_, '_, B> {
    fn actor_data(
        &mut self,
        w: &mut ActorWorld,
        f: FrameReferenceId,
    ) -> Result<FrameActorData, String> {
        ActorFrameBackend::actor_data(&mut self.frames, w, f)
    }
    fn clear_actor_data(&mut self, w: &mut ActorWorld, f: FrameReferenceId) -> Result<(), String> {
        ActorFrameBackend::clear_actor_data(&mut self.frames, w, f)
    }
    fn find_child(
        &mut self,
        w: &mut ActorWorld,
        f: FrameReferenceId,
        n: &[u8],
        flags: u32,
    ) -> Result<Option<FrameReferenceId>, String> {
        ActorFrameBackend::find_child(&mut self.frames, w, f, n, flags)
    }
    fn set_child_enabled(
        &mut self,
        w: &mut ActorWorld,
        f: FrameReferenceId,
        e: u32,
    ) -> Result<(), String> {
        ActorFrameBackend::set_child_enabled(&mut self.frames, w, f, e)
    }
    fn release_frame(&mut self, w: &mut ActorWorld, f: FrameReferenceId) -> Result<(), String> {
        ActorFrameBackend::release_frame(&mut self.frames, w, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_loading::{tests::frame, MaterializedModel};
    use crate::original_program::{CProgram, ProgramAllocation, ProgramBuffer, ProgramSeed};
    use std::sync::Arc;
    #[derive(Default)]
    struct Storage {
        next: u32,
        railway_frees: usize,
    }
    fn seed() -> BaseActorSeed {
        BaseActorSeed {
            word_0e: 0,
            actor_id: 99,
            state_1c: 1,
            bytes_21_5f: [7; 63],
            bytes_64_65: [0; 2],
            byte_67: 0,
            release_frame: 1,
            bytes_6d_6f: [0; 3],
        }
    }
    impl ActorAllocationBackend for Storage {
        fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            assert_eq!(bytes, 0x70);
            self.next += 1;
            Ok(Some((self.next, seed())))
        }
        fn allocate_railway(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, crate::railway_actor::RailwaySeed)>, String>
        {
            assert_eq!(bytes, 0x370);
            self.next += 1;
            Ok(Some((
                self.next,
                seed(),
                crate::railway_actor::RailwaySeed {
                    bytes_70_36f: [0xa5; 0x300],
                },
            )))
        }
        fn allocate_detector(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
            assert_eq!(bytes, 0x128);
            self.next += 1;
            Ok(Some((
                self.next,
                seed(),
                DetectorSeed {
                    program: ProgramSeed {
                        address_high_byte: 0,
                        padding_0d: [0; 3],
                        words_1c_2c: [0; 5],
                        padding_31: [0; 3],
                        word_40: 0,
                        bytes_64: [0; 4],
                    },
                    bytes_d8_ef: [0; 24],
                    word_f4: 0,
                    bytes_105_107: [0; 3],
                    bytes_118_127: [0; 16],
                },
            )))
        }
    }
    impl ActorCollectionBackend for Storage {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            panic!("source preallocated")
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            panic!("source preallocated")
        }
    }
    impl ActorDeallocationBackend for Storage {
        fn free_railway_allocation(
            &mut self,
            _: &ActorWorld,
            _: ActorReferenceId,
            _: crate::railway_actor::RailwayVectorSlot,
            allocation: Option<crate::railway_actor::RailwayAllocation>,
        ) -> Result<(), String> {
            assert_eq!(allocation, None);
            self.railway_frees += 1;
            Ok(())
        }
        fn free_actor(&mut self, _: &ActorWorld, _: u32) -> Result<(), String> {
            Ok(())
        }
    }
    impl ProgramBackend for Storage {
        fn allocate(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: u32,
        ) -> Result<ProgramAllocation, String> {
            self.next += 1;
            Ok(ProgramAllocation(self.next as u64))
        }
        fn free(
            &mut self,
            _: &CProgram,
            _: ProgramBuffer,
            _: Option<ProgramAllocation>,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    fn chunk(kind: u16, b: &[u8]) -> Vec<u8> {
        [
            kind.to_le_bytes().as_slice(),
            &((b.len() + 6) as u32).to_le_bytes(),
            b,
        ]
        .concat()
    }
    fn input(fields: &[u8]) -> Vec<u8> {
        chunk(0x4c53, &chunk(0xae20, &chunk(0xae21, fields)))
    }
    fn collection(bytes: &[u8]) -> Chunk<'_> {
        scene2_root(bytes)
            .unwrap()
            .children()
            .next()
            .unwrap()
            .unwrap()
    }
    fn setup() -> (MissionActorLoader, MaterializedModel, FrameReferenceId) {
        let backing = SourceBacking {
            storage: Some(ActorStorageId(9)),
            capacity: 8,
        };
        let world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
        let mut f = frame(1, None, [0.; 3]);
        f.name_bytes = b"actual".to_vec();
        let model = MaterializedModel::from_parsed(Arc::new(lhr_assets::Model {
            materials: vec![],
            frames: vec![f],
        }))
        .unwrap();
        let r = ModelFrameLookup::borrow(model.arena(), true)
            .reference(model.source_frame_keys()[0])
            .unwrap();
        (
            MissionActorLoader::new(world, OriginalLoadMap::for_preceding_loader()),
            model,
            r,
        )
    }
    #[test]
    fn load_map_preserves_all_non_nul_bytes_unsigned_order_and_slot_effects() {
        let (_, model, frame) = setup();
        let mut map = OriginalLoadMap::for_preceding_loader();
        // These generated keys include invalid UTF-8 and undefined code-page
        // bytes: native strcmp compares bytes, without decoding a character set.
        for byte in (1..=255).rev() {
            let name = [b'k', byte];
            assert_eq!(map.lookup_or_insert_null(&name).unwrap(), None);
            assert_eq!(map.slot(&name), Some(None));
            map.publish_loaded_frame(model.arena(), &name, frame)
                .unwrap();
            assert_eq!(map.lookup_or_insert_null(&name).unwrap(), Some(frame));
        }
        map.publish_loaded_frame(model.arena(), b"", frame).unwrap();
        map.publish_loaded_frame(model.arena(), b"k", frame)
            .unwrap();
        let expected = [vec![], b"k".to_vec()]
            .into_iter()
            .chain((1..=255).map(|byte| vec![b'k', byte]))
            .collect::<Vec<_>>();
        assert_eq!(map.slots.keys().cloned().collect::<Vec<_>>(), expected);

        // A duplicate publication overwrites the actual slot. Invalid names do
        // not insert a new slot or disturb the already-published prefix.
        let replacement = model.arena().lookup_reference(model.root());
        map.publish_loaded_frame(model.arena(), b"k\xff", replacement)
            .unwrap();
        assert_eq!(map.slot(b"k\xff"), Some(Some(replacement)));
        let before = map.slots.clone();
        assert!(map
            .publish_loaded_frame(model.arena(), b"k\0\xff", frame)
            .is_err());
        assert!(map.lookup_or_insert_null(b"missing\0suffix").is_err());
        assert_eq!(map.slots, before);
    }
    #[test]
    fn actor_collection_resolves_exact_high_byte_name_before_factory() {
        let (mut loader, mut model, frame) = setup();
        let name = b"fixture.\x81\x80\xff";
        loader
            .publish_loaded_frame(model.arena(), name, frame)
            .unwrap();
        let mut terminated = name.to_vec();
        terminated.extend_from_slice(b"\0ignored field padding");
        let bytes = input(
            &[
                chunk(0xae23, &terminated),
                chunk(0xae22, &1u32.to_le_bytes()),
            ]
            .concat(),
        );
        loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                None,
                &[],
                &mut Storage::default(),
            )
            .unwrap();
        let actor = loader.current_actor.unwrap();
        assert_eq!(loader.world.state(actor).unwrap().frame, Some(frame));
        assert_eq!(loader.world.source(ActorSource::Primary), [Some(actor)]);
        assert_eq!(loader.load_map_slot(name), Some(Some(frame)));
        assert_eq!(loader.load_map_slot(b"fixture.\x80\x81\xff"), None);
        assert_eq!(loader.cursor, bytes.len());
        assert_eq!(
            ModelActorFrames::borrow(model.arena_mut(), true)
                .actor_data(frame)
                .unwrap(),
            FrameActorData::Present(Some(actor))
        );
    }
    #[test]
    fn truncated_detector_payload_retains_registered_actor_and_real_frame() {
        let (mut loader, mut model, r) = setup();
        loader
            .publish_loaded_frame(model.arena(), b"actual", r)
            .unwrap();
        let bytes = input(
            &[
                chunk(0xae23, b"actual\0"),
                chunk(0xae22, &5u32.to_le_bytes()),
                chunk(0xae24, &[9, 8, 7]),
            ]
            .concat(),
        );
        let error = loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                Some(b"missions/test"),
                &[],
                &mut Storage::default(),
            )
            .unwrap_err();
        let a = error.actor.unwrap();
        assert!(error.detail.contains("detector_read"));
        assert_eq!(loader.world.source(ActorSource::Primary), [Some(a)]);
        assert!(loader.world.source(ActorSource::Active).is_empty());
        assert_eq!(loader.world.state(a).unwrap().byte_66, 1);
        assert_eq!(loader.world.state(a).unwrap().frame, Some(r));
        assert_eq!(
            ModelActorFrames::borrow(model.arena_mut(), true)
                .actor_data(r)
                .unwrap(),
            FrameActorData::Present(Some(a))
        );
        assert_eq!(loader.pending_load_data, Some(vec![9, 8, 7]));
        assert_eq!(
            loader.current_record,
            collection(&bytes).children().next().unwrap().unwrap().raw
        );
    }
    #[test]
    fn default_factory_hole_does_not_hide_following_supported_actor_record() {
        let (mut loader, mut model, frame) = setup();
        loader
            .publish_loaded_frame(model.arena(), b"actual", frame)
            .unwrap();
        let record = |kind: u32| {
            chunk(
                0xae21,
                &[
                    chunk(0xae23, b"actual\0"),
                    chunk(0xae22, &kind.to_le_bytes()),
                    chunk(0xae24, b"ignored base payload"),
                ]
                .concat(),
            )
        };
        let bytes = chunk(0x4c53, &chunk(0xae20, &[record(3), record(1)].concat()));
        let mut storage = Storage::default();
        loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                None,
                &[],
                &mut storage,
            )
            .unwrap();
        let actor = loader.current_actor.unwrap();
        assert_eq!(storage.next, 1);
        assert_eq!(loader.world.actor_count, 1);
        assert_eq!(loader.world.source(ActorSource::Primary), [Some(actor)]);
        assert_eq!(loader.world.state(actor).unwrap().frame, Some(frame));
        assert_eq!(
            ModelActorFrames::borrow(model.arena_mut(), true)
                .actor_data(frame)
                .unwrap(),
            FrameActorData::Present(Some(actor))
        );
        assert!(loader.interrupted_offset.is_none());
    }
    #[test]
    fn original_base_literal_load_data_leaves_opaque_payload_uninterpreted() {
        let (mut loader, mut model, r) = setup();
        loader
            .publish_loaded_frame(model.arena(), b"actual", r)
            .unwrap();
        let bytes = input(
            &[
                chunk(0xae23, b"actual\0"),
                chunk(0xae22, &1u32.to_le_bytes()),
                chunk(0xae24, &[255, 0, 9, 1, 8]),
            ]
            .concat(),
        );
        loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                None,
                &[],
                &mut Storage::default(),
            )
            .unwrap();
        let a = loader.current_actor.unwrap();
        assert_eq!(loader.world.state(a).unwrap().byte_66, 1);
        assert_eq!(loader.world.state(a).unwrap().word_10, 1);
        assert_eq!(loader.world.state(a).unwrap().frame, Some(r));
        assert!(loader.pending_load_data.is_none());
        assert_eq!(
            loader.current_record,
            collection(&bytes).children().next().unwrap().unwrap().raw
        );
    }
    #[test]
    fn userdata_publication_reuses_live_null_record_and_aliases() {
        let (mut loader, mut model, r) = setup();
        let a = loader
            .world
            .create_actor(1, &mut Storage::default())
            .unwrap()
            .unwrap();
        let key = validate_frame(model.arena(), r).unwrap();
        let record = model.arena_mut().create_actor_data_record(None).unwrap();
        model
            .arena_mut()
            .set_user_data(key, FrameUserData::ActorRecord(record))
            .unwrap();
        publish_actor_data(model.arena_mut(), key, a).unwrap();
        assert_eq!(
            model.arena().user_data(key).unwrap(),
            FrameUserData::ActorRecord(record)
        );
        assert_eq!(model.arena().actor_data_record(record).unwrap(), Some(a));
        model
            .arena_mut()
            .set_user_data(key, FrameUserData::Opaque)
            .unwrap();
        assert!(publish_actor_data(model.arena_mut(), key, a).is_err());
    }
    #[test]
    fn railway_record_uses_real_model_then_payload_and_derived_cleanup() {
        let backing = SourceBacking {
            storage: Some(ActorStorageId(1)),
            capacity: 8,
        };
        let world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let frame = ModelFrameLookup::borrow(&arena, true)
            .reference(model.root())
            .unwrap();
        let mut map = OriginalLoadMap::for_preceding_loader();
        map.publish_loaded_frame(&arena, b"vehicle", frame).unwrap();
        let mut loader = MissionActorLoader::new(world, map);
        let mut storage = Storage::default();
        let mut payload = vec![0];
        for value in [
            3u32, 0x41200000, 0x40c00000, 0x3fc00000, 0x3f400000, 0x40000000,
        ] {
            payload.extend(value.to_le_bytes());
        }
        let bytes = input(
            &[
                chunk(0xae23, b"vehicle\0"),
                chunk(0xae22, &8u32.to_le_bytes()),
                chunk(0xae24, &payload),
            ]
            .concat(),
        );
        loader
            .load_collection(
                collection(&bytes),
                &mut arena,
                Some(b"missions\\fixture"),
                &[],
                &mut storage,
            )
            .unwrap();
        let actor = loader.current_actor.unwrap();
        assert_eq!(
            loader.world.state(actor).unwrap().vtable,
            ActorVtable::Railway
        );
        assert_eq!(loader.world.state(actor).unwrap().frame, Some(frame));
        assert_eq!(loader.world.source(ActorSource::Primary), [Some(actor)]);
        assert_eq!(
            loader.world.railway(actor).unwrap().bytes()[0x1a8 - 0x70..0x1ac - 0x70],
            3u32.to_le_bytes()
        );
        assert_eq!(
            ModelActorFrames::borrow(&mut arena, true)
                .actor_data(frame)
                .unwrap(),
            FrameActorData::Present(Some(actor))
        );
        loader.world.unload_actor(Some(actor));
        loader
            .world
            .release_railway(
                actor,
                &mut ModelActorFrames::borrow(&mut arena, true),
                &mut storage,
            )
            .unwrap();
        assert_eq!(storage.railway_frees, 7);
        assert_eq!(loader.world.inspect(actor).unwrap().0, ActorPhase::Dead);
        assert_eq!(loader.world.actor_count, 0);
    }
    #[test]
    fn railway_wrong_frame_runs_derived_release_before_discarding_payload() {
        let (mut loader, mut model, frame) = setup();
        loader
            .publish_loaded_frame(model.arena(), b"actual", frame)
            .unwrap();
        let bytes = input(
            &[
                chunk(0xae23, b"actual\0"),
                chunk(0xae22, &8u32.to_le_bytes()),
                chunk(0xae24, b"not consumed"),
            ]
            .concat(),
        );
        let mut storage = Storage::default();
        loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                None,
                &[],
                &mut storage,
            )
            .unwrap();
        assert_eq!(storage.railway_frees, 7);
        assert!(loader.current_actor.is_none());
        assert_eq!(loader.world.actor_count, 0);
        assert!(loader.world.source(ActorSource::Primary).is_empty());
        assert!(loader.world.source(ActorSource::Static).is_empty());
        assert_eq!(
            ModelActorFrames::borrow(model.arena_mut(), true)
                .actor_data(frame)
                .unwrap(),
            FrameActorData::Null
        );
    }
    #[test]
    fn dyn_object_and_scatter_wrong_frame_run_derived_release_before_discarding_payload() {
        for kind in [9u32, 29u32] {
            let (mut loader, mut model, frame) = setup();
            loader
                .publish_loaded_frame(model.arena(), b"actual", frame)
                .unwrap();
            let bytes = input(
                &[
                    chunk(0xae23, b"actual\0"),
                    chunk(0xae22, &kind.to_le_bytes()),
                    chunk(0xae24, b"not consumed"),
                ]
                .concat(),
            );
            let mut storage = Storage::default();
            loader
                .load_collection(
                    collection(&bytes),
                    model.arena_mut(),
                    None,
                    &[],
                    &mut storage,
                )
                .unwrap();
            assert_eq!(storage.next, 1);
            assert!(loader.current_actor.is_none());
            assert_eq!(loader.world.actor_count, 0);
            assert!(loader.world.source(ActorSource::Primary).is_empty());
            assert!(loader.world.source(ActorSource::Static).is_empty());
            assert_eq!(
                ModelActorFrames::borrow(model.arena_mut(), true)
                    .actor_data(frame)
                    .unwrap(),
                FrameActorData::Null
            );
        }
    }
    #[test]
    fn padded_frame_field_is_closed_before_live_userdata_admission_fails() {
        let (mut loader, mut model, frame) = setup();
        loader
            .publish_loaded_frame(model.arena(), b"actual", frame)
            .unwrap();
        let key = FrameKey(frame.identity());
        model
            .arena_mut()
            .set_user_data(key, FrameUserData::Opaque)
            .unwrap();
        let bytes = input(
            &[
                chunk(0xae23, b"actual\0unread padding"),
                chunk(0xae22, &1u32.to_le_bytes()),
            ]
            .concat(),
        );
        let record = collection(&bytes).children().next().unwrap().unwrap();
        let name = record.children().next().unwrap().unwrap();
        let mut storage = Storage::default();
        let error = loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                None,
                &[],
                &mut storage,
            )
            .unwrap_err();
        assert!(error.detail.contains("UnsupportedUserData"));
        assert_eq!(error.offset, name.offset);
        assert_eq!(loader.cursor, name.offset + name.raw.len());
        assert_eq!(loader.current_frame, Some(frame));
        assert_eq!(loader.interrupted_offset, Some(name.offset));
        assert_eq!(storage.next, 0);
        assert_eq!(loader.world.actor_count, 0);
        assert_eq!(model.arena().user_data(key).unwrap(), FrameUserData::Opaque);
        assert!(loader.current_actor.is_none());
        assert!(loader.current_kind.is_none());
    }
    #[test]
    fn missing_name_map_slot_never_constructs_metadata_actor() {
        let (mut loader, mut model, _) = setup();
        let bytes = input(
            &[
                chunk(0xae23, b"actual\0"),
                chunk(0xae22, &1u32.to_le_bytes()),
            ]
            .concat(),
        );
        let mut storage = Storage::default();
        loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                None,
                &[],
                &mut storage,
            )
            .unwrap();
        assert_eq!(storage.next, 0);
        assert!(loader.world.source(ActorSource::Primary).is_empty());
        assert_eq!(loader.load_map_slot(b"actual"), Some(None));
    }
    #[test]
    fn source_fields_are_executed_in_order_and_detector_owns_payload() {
        let (mut loader, mut model, r) = setup();
        loader
            .publish_loaded_frame(model.arena(), b"actual", r)
            .unwrap();
        // A kind before name has no frame and cannot allocate an actor. Payload
        // before construction has no actor. The later kind performs real Init.
        let mut payload = vec![1];
        payload.extend(0x12345678u32.to_le_bytes());
        payload.push(1);
        payload.extend(0u32.to_le_bytes());
        payload.extend(4u32.to_le_bytes());
        payload.extend(b"end\n");
        let bytes = input(
            &[
                chunk(0xae22, &5u32.to_le_bytes()),
                chunk(0xae24, b"ignored"),
                chunk(0xae23, b"actual\0"),
                chunk(0xae22, &5u32.to_le_bytes()),
                chunk(0xae24, &payload),
            ]
            .concat(),
        );
        loader
            .load_collection(
                collection(&bytes),
                model.arena_mut(),
                Some(b"missions/test"),
                &[],
                &mut Storage::default(),
            )
            .unwrap();
        let a = loader.current_actor.unwrap();
        let d = loader.world.detector(a).unwrap();
        assert_eq!(d.data_d8(), 0x12345678);
        assert_eq!(d.program().unwrap().owner(), Some(a));
        assert_eq!(
            d.program().unwrap().source().unwrap().c_bytes(),
            Some(&b"end\n"[..])
        );
        assert_eq!(loader.world.state(a).unwrap().byte_66, 1);
        assert!(loader.pending_load_data.is_none());
    }
    #[test]
    fn all_ten_graduated_actor_kinds_load_derived_states_and_release_with_zero_leaks() {
        let backing = SourceBacking {
            storage: Some(ActorStorageId(9)),
            capacity: 16,
        };
        let world = ActorWorld::new(0, 0, backing, backing, backing).unwrap();
        let mut arena = ModelArena::default();
        let mut map = OriginalLoadMap::for_preceding_loader();
        let expected = [
            (9u32, ActorVtable::DynObject),
            (10, ActorVtable::Bottle),
            (21, ActorVtable::Dog),
            (22, ActorVtable::Airplane),
            (23, ActorVtable::Seagull),
            (24, ActorVtable::Turnout),
            (29, ActorVtable::Scatter),
            (30, ActorVtable::Wagon),
            (31, ActorVtable::Irenka),
            (32, ActorVtable::PublicPhysics),
        ];
        let mut published = Vec::new();
        for &(kind, vtable) in &expected {
            let m = arena.create_model().unwrap();
            let name = format!("grad_{kind}");
            let r = ModelFrameLookup::borrow(&arena, true)
                .reference(m.root())
                .unwrap();
            map.publish_loaded_frame(&arena, name.as_bytes(), r)
                .unwrap();
            published.push((kind, vtable, r));
        }

        let mut dyn_payload = crate::derived_scene_actors::DynObjectActorState::new();
        dyn_payload.density = 40.0;
        dyn_payload.friction = 0.6;
        let mut dog_payload = crate::derived_scene_actors::DogActorState::new();
        dog_payload.max_energy = 50.0;
        let mut plane_payload = crate::derived_scene_actors::AirplaneActorState::new();
        plane_payload.propeller_turn_start = f32::from_bits(0x0000_0002);
        plane_payload.propeller_turn_max = f32::from_bits(0x0000_0001);
        let mut turnout_payload = crate::derived_scene_actors::TurnoutActorState::new();
        turnout_payload.switched = true;
        turnout_payload.max_angle = 1.2;
        let mut scatter_payload = crate::derived_scene_actors::ScatterActorState::new();
        scatter_payload.radius = 6.5;
        scatter_payload.counts = [3, 0, 2, 0, 1, 0, 0];

        let mut records = Vec::new();
        for &(kind, _) in &expected {
            let mut name_nul = format!("grad_{kind}").into_bytes();
            name_nul.push(0);
            let payload: Vec<u8> = match kind {
                9 => dyn_payload.save_data_bytes().to_vec(),
                21 => dog_payload.save_data_bytes().to_vec(),
                22 => plane_payload.save_data_bytes().to_vec(),
                24 => turnout_payload.save_data_bytes().to_vec(),
                29 => scatter_payload.save_data_bytes().to_vec(),
                _ => Vec::new(),
            };
            let mut fields = vec![chunk(0xae23, &name_nul), chunk(0xae22, &kind.to_le_bytes())];
            if !payload.is_empty() {
                fields.push(chunk(0xae24, &payload));
            }
            records.extend(chunk(0xae21, &fields.concat()));
        }
        let bytes = chunk(0x4c53, &chunk(0xae20, &records));
        let mut loader = MissionActorLoader::new(world, map);
        let mut storage = Storage::default();
        loader
            .load_collection(collection(&bytes), &mut arena, None, &[], &mut storage)
            .unwrap();
        assert_eq!(storage.next, 10);
        assert_eq!(loader.cursor, bytes.len());
        assert!(loader.pending_load_data.is_none());
        assert!(loader.interrupted_offset.is_none());
        let primary = loader.world.source(ActorSource::Primary).to_vec();
        assert_eq!(primary.len(), 10);
        for ((kind, vtable, frame_ref), slot) in published.into_iter().zip(primary.iter()) {
            let actor = slot.unwrap();
            let state = loader.world.state(actor).unwrap();
            assert_eq!(state.vtable, vtable);
            assert_eq!(state.actor_type(), kind);
            assert_eq!(state.frame, Some(frame_ref));
            assert_eq!(state.byte_66, 1);
            assert_eq!(
                ModelActorFrames::borrow(&mut arena, true)
                    .actor_data(frame_ref)
                    .unwrap(),
                FrameActorData::Present(Some(actor))
            );
            match kind {
                9 => assert_eq!(loader.world.dyn_object(actor).unwrap().density, 40.0),
                21 => assert_eq!(loader.world.dog(actor).unwrap().max_energy, 50.0),
                22 => {
                    let plane = loader.world.airplane(actor).unwrap();
                    assert_eq!(plane.propeller_turn_start.to_bits(), 0x0000_0002);
                    assert_eq!(plane.propeller_turn_max.to_bits(), 0x0000_0001);
                }
                24 => assert!(loader.world.turnout(actor).unwrap().switched),
                29 => assert_eq!(loader.world.scatter(actor).unwrap().radius, 6.5),
                32 => assert!(loader.world.public_physics(actor).is_ok()),
                _ => {}
            }
        }
        for (&(kind, _), slot) in expected.iter().zip(primary.iter()).rev() {
            let actor = slot.unwrap();
            loader.world.unload_actor(Some(actor));
            let mut frames = ModelActorFrames::borrow(&mut arena, true);
            let remaining = match kind {
                9 => loader
                    .world
                    .release_dyn_object(actor, &mut frames, &mut storage)
                    .unwrap(),
                10 => loader
                    .world
                    .release_bottle(actor, &mut frames, &mut storage)
                    .unwrap(),
                21 => loader
                    .world
                    .release_dog(actor, &mut frames, &mut storage)
                    .unwrap(),
                22 => loader
                    .world
                    .release_airplane(actor, &mut frames, &mut storage)
                    .unwrap(),
                23 => loader
                    .world
                    .release_seagull(actor, &mut frames, &mut storage)
                    .unwrap(),
                24 => loader
                    .world
                    .release_turnout(actor, &mut frames, &mut storage)
                    .unwrap(),
                29 => loader
                    .world
                    .release_scatter(actor, &mut frames, &mut storage)
                    .unwrap(),
                30 => loader
                    .world
                    .release_wagon(actor, &mut frames, &mut storage)
                    .unwrap(),
                31 => loader
                    .world
                    .release_irenka(actor, &mut frames, &mut storage)
                    .unwrap(),
                32 => loader
                    .world
                    .release_public_physics_actor(actor, &mut frames, &mut storage)
                    .unwrap(),
                _ => unreachable!(),
            };
            assert_eq!(remaining, 0);
        }
        assert_eq!(loader.world.actor_count, 0);
        assert!(loader.world.source(ActorSource::Primary).is_empty());
        assert!(loader.world.source(ActorSource::Static).is_empty());
    }
}
