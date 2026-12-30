//! Session-level `C_railway::GameInit` (`0x48a390`), `C_railway::GameDone`
//! (`0x48cfa0`), and leak-free host teardown (`release_railways_host`).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and corroborated by `mafia-re` (`c894500`,
//! `game/vehicles/C_railway.cpp`).

#![forbid(unsafe_code)]

use super::MissionLoadSession;
use crate::actor_world::{
    debustize_frame, get_frame_actor, set_frame_actor, ActorSource, ActorVtable,
};
use crate::animation_blending::{
    init_model_machine, is_active as anim_machine_is_active, set_anim, AnimationMachine,
    AnimationTracks, SetAnimBackend, SetAnimParams,
};
use crate::animation_set_store::AnimationSetKey;
use crate::frame_lookup::{find_child_frame, MAX_LOOKUP_VISITS};
use crate::frame_sound::SoundKey;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{
    DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject, DynamicCollisionResolver,
    DYNCOLLF_RAIL, DYNCOLLF_UPPER, DYNCOLL_OBB,
};
use crate::game_housekeeping::{rnd_mod, rnd_unit};
use crate::mesh_bounds::MeshBoundVolume;
use crate::mission_scene_loading::frm_act_buff_get_model;
use crate::mission_session_navigation::{
    WEBF_ONEWAY, WEBF_RAIL, WEBF_SEMAPHORE, WEBF_SEMA_SEARCHED, WEBF_STOP,
};
use crate::model_loading::{ModelArena, ModelKey};
use crate::native_transform::{vector_length, SMatrix, SQuat};
use crate::railway_actor::game_init::{
    should_skip_passenger_model_property, RailAnimDef, RailGlassBackend, RailHuman,
    RailHumanAnimBackend, RailLight, RailMaterialId, RailMeshId, RailSemaphore, RailWindow,
    RailwayRuntimeState, SeatOccupant, RAILSND_ENGINE, RAILVIS_SHOWN, RAIL_GLASS_CRACKED_ALPHA,
    RAIL_GLASS_CRACKED_DIFFUSE, RAIL_GLASS_TEXTURE_FLAGS, RANIM_SALINDRIVER, RANIM_SED,
    RANIM_ZEN_SALSEZ, RH_DRIVER, RH_SITTING, RLW_DRIVE, RSEAT_NONE, RWINDOW_BROKEN,
    RWINDOW_CRACKED, RWINDOW_WHOLE,
};
use crate::road_network::{ROAD_INVALID_NODE, ROAD_LANES, ROAD_ZONE_BIT};
use crate::scene_ownership::SceneKey;
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::traffic_generator::TrafficRecordSlot;

const ENUMF_ALL: u32 = 0xffff;
const ENUMF_DUMMY: u32 = 0x20;
const ENUMF_TARGET: u32 = 0x40;
const I3DLIGHT_POINT: u32 = 1;
const LIGHTMODE_VERTEX: u32 = 0x1;
const RAILWAY_RADAR_COLOR: u32 = 0xffff_ff00;

/// Diagnostic summary of one `C_railway::GameInit` (`0x48a390`) execution on a
/// live [`MissionLoadSession`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RailwayGameInitSessionReport {
    pub actor: ActorReferenceId,
    pub wagon_count: usize,
    pub seat_rows: usize,
    pub door_frames: usize,
    pub window_frames: usize,
    pub dyn_colls_inserted: usize,
    pub using_objects_added: usize,
    pub placed_on_web: bool,
    pub rlw_state: u32,
    pub rain_dummies_overwritten: usize,
}

impl Default for RailwayGameInitSessionReport {
    fn default() -> Self {
        Self {
            actor: ActorReferenceId::from_existing(0),
            wagon_count: 0,
            seat_rows: 0,
            door_frames: 0,
            window_frames: 0,
            dyn_colls_inserted: 0,
            using_objects_added: 0,
            placed_on_web: false,
            rlw_state: 0,
            rain_dummies_overwritten: 0,
        }
    }
}

fn vec_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn vec_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec_normalize(v: [f32; 3]) -> [f32; 3] {
    let len = vector_length(v);
    if len > 0.0 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0; 3]
    }
}

fn vec_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = vector_length(a) * vector_length(b);
    if denom <= 1.0e-8_f32 {
        return 0.0;
    }
    (vec_dot(a, b) / denom).clamp(-1.0, 1.0).acos()
}

fn vec_mul_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8] + e[12],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9] + e[13],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10] + e[14],
    ]
}

fn basename_after_backslash(bytes: &[u8]) -> &[u8] {
    let trimmed = match bytes.iter().position(|&b| b == 0) {
        Some(nul) => &bytes[..nul],
        None => bytes,
    };
    match trimmed.iter().rposition(|&b| b == b'\\') {
        Some(pos) => &trimmed[pos + 1..],
        None => trimmed,
    }
}

fn extract_traffic_generator_model_name(slot: &TrafficRecordSlot) -> Option<Vec<u8>> {
    let TrafficRecordSlot::Owned(record) = slot else {
        return None;
    };
    let mut name = Vec::new();
    for &byte in record.bytes() {
        match byte {
            Some(0) | None => break,
            Some(b) => name.push(b),
        }
    }
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// CPU-session `RailGlassBackend`: wires tram window cracked-glass material
/// creation (`2ft19r.bmp` / `2ft19r+.bmp`, flags `4`), isolated `RWINDOW_CRACKED`
/// mesh cloning, and leak-free restoration onto `LoadedVisualResources`.
struct SessionRailGlassBackend<'a> {
    arena: &'a mut ModelArena,
    installation: &'a lhr_assets::Installation,
}

impl SessionRailGlassBackend<'_> {
    /// Transitions one tram window through `RWINDOW_WHOLE -> RWINDOW_CRACKED -> RWINDOW_BROKEN`
    /// with isolated mesh cloning so sibling windows sharing the original model mesh stay intact.
    fn hit_window(
        &mut self,
        window: &mut RailWindow,
        glass_material: Option<RailMaterialId>,
    ) -> Result<i32, String> {
        let Some(frame) = window.frame else {
            return Ok(window.state);
        };
        match window.state {
            RWINDOW_CRACKED => {
                window.state = RWINDOW_BROKEN;
                self.set_frame_on(frame, false)?;
                Ok(RWINDOW_BROKEN)
            }
            RWINDOW_WHOLE => {
                if let Some(glass_mat_id) = glass_material {
                    if let Some((own_mesh, cracked_mesh)) =
                        self.try_isolate_cracked_window_mesh(frame, glass_mat_id)?
                    {
                        window.own_mesh = Some(RailMeshId(own_mesh.slot()));
                        window.cracked_mesh = Some(RailMeshId(cracked_mesh.slot()));
                        window.state = RWINDOW_CRACKED;
                        self.set_frame_on(frame, true)?;
                        return Ok(RWINDOW_CRACKED);
                    }
                }
                window.state = RWINDOW_BROKEN;
                self.set_frame_on(frame, false)?;
                Ok(RWINDOW_BROKEN)
            }
            _ => Ok(window.state),
        }
    }

    fn try_isolate_cracked_window_mesh(
        &mut self,
        frame: FrameKey,
        glass_mat_id: RailMaterialId,
    ) -> Result<
        Option<(
            crate::visual_resources::MeshObjectKey,
            crate::visual_resources::MeshObjectKey,
        )>,
        String,
    > {
        let Some(object) = self.arena.frame_object_resources(frame).ok().flatten() else {
            return Ok(None);
        };
        let preflight = {
            let Some(res) = self.arena.loaded_visual_resources() else {
                return Ok(None);
            };
            if res.has_incomplete_admission() {
                return Ok(None);
            }
            let Ok(obj) = res.objects().object(object) else {
                return Ok(None);
            };
            if !matches!(
                obj.visual_type(),
                crate::i3d_object::ObjectVisualType::Plain
                    | crate::i3d_object::ObjectVisualType::Billboard
            ) {
                return Ok(None);
            }
            let Some(own_mesh) = obj.mesh else {
                return Ok(None);
            };
            let Ok(glass_mat) = res.lookup_material(glass_mat_id.0) else {
                return Ok(None);
            };
            if res.mesh_bounds(own_mesh).is_err() {
                return Ok(None);
            }
            let Ok(mesh_obj) = res.objects().managed().resources().mesh_object(own_mesh) else {
                return Ok(None);
            };
            let Some(level0_key) = mesh_obj.levels[0] else {
                return Ok(None);
            };
            if res
                .deform_lod_face_group(level0_key, 0)
                .ok()
                .flatten()
                .is_none()
            {
                return Ok(None);
            }
            for lod_key in mesh_obj.levels.iter().flatten().copied() {
                let Ok(lod) = res.objects().managed().resources().mesh_level(lod_key) else {
                    return Ok(None);
                };
                if lod.num_vertices != 0 && res.game_level_vertex_window(lod_key).is_err() {
                    return Ok(None);
                }
                let mut next_fg = lod.fgroups;
                while let Some(fg_key) = next_fg {
                    let Ok(fg) = res.objects().managed().resources().face_group(fg_key) else {
                        return Ok(None);
                    };
                    if fg.num_faces != 0 && fg.index_buffer.graphics.is_none() {
                        return Ok(None);
                    }
                    next_fg = fg.next;
                }
            }
            Some((own_mesh, glass_mat))
        };
        let Some((own_mesh, glass_mat)) = preflight else {
            return Ok(None);
        };

        let cracked_mesh = {
            let Some(res) = self.arena.loaded_visual_resources_mut() else {
                return Ok(None);
            };
            let cracked = res
                .deform_create_empty_mesh()
                .map_err(|error| format!("rail_window::Hit CreateMesh: {error:?}"))?;
            if let Err(error) = res.deform_duplicate_mesh(cracked, Some(own_mesh)) {
                let _ = res.deform_release_mesh(cracked);
                return Err(format!("rail_window::Hit DuplicateMesh: {error:?}"));
            }
            let cracked_fg = res
                .deform_mesh_lod(cracked, 0, 0)
                .ok()
                .flatten()
                .and_then(|lvl| res.deform_lod_face_group(lvl, 0).ok().flatten());
            let Some(cracked_fg) = cracked_fg else {
                let _ = res.deform_release_mesh(cracked);
                return Ok(None);
            };
            if let Err(error) = res.game_set_group_material(cracked_fg, Some(glass_mat)) {
                let _ = res.deform_release_mesh(cracked);
                return Err(format!("rail_window::Hit SetMaterial: {error:?}"));
            }
            if let Err(error) = res.retain_mesh_object(own_mesh) {
                let _ = res.deform_release_mesh(cracked);
                return Err(format!("rail_window::Hit Retain(own_mesh): {error:?}"));
            }
            cracked
        };

        if let Err(error) = self.arena.set_frame_mesh(frame, Some(cracked_mesh), false) {
            if let Some(res) = self.arena.loaded_visual_resources_mut() {
                let _ = res.release_mesh_object(own_mesh);
                let _ = res.deform_release_mesh(cracked_mesh);
            }
            return Err(format!("rail_window::Hit SetMesh(cracked): {error:?}"));
        }

        Ok(Some((own_mesh, cracked_mesh)))
    }
}

impl RailGlassBackend for SessionRailGlassBackend<'_> {
    type Error = String;

    fn first_window_material(&mut self, frame: FrameKey) -> Result<Option<RailMaterialId>, String> {
        let Some(object) = self.arena.frame_object_resources(frame).ok().flatten() else {
            return Ok(None);
        };
        let Some(res) = self.arena.loaded_visual_resources() else {
            return Ok(None);
        };
        if res.has_incomplete_admission() {
            return Ok(None);
        }
        let Ok(Some(mesh)) = res.object_mesh(object) else {
            return Ok(None);
        };
        let Ok(Some(level0)) = res.deform_mesh_lod(mesh, 0, 0) else {
            return Ok(None);
        };
        let Ok(Some(fg0)) = res.deform_lod_face_group(level0, 0) else {
            return Ok(None);
        };
        let Ok(Some(mat)) = res.deform_face_group_material(fg0) else {
            return Ok(None);
        };
        Ok(Some(RailMaterialId(mat.slot())))
    }

    fn create_cracked_glass_material(
        &mut self,
        orig: RailMaterialId,
    ) -> Result<Option<RailMaterialId>, String> {
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return Ok(None);
        };
        if res.has_incomplete_admission() {
            return Ok(None);
        }
        let Ok(orig_mat) = res.lookup_material(orig.0) else {
            return Ok(None);
        };
        if res
            .objects()
            .managed()
            .resources()
            .material(orig_mat)
            .ok()
            .is_none_or(|m| m.animation.is_some())
        {
            return Ok(None);
        }
        let Ok(tex) = res.game_load_glass_texture(
            self.installation,
            RAIL_GLASS_CRACKED_DIFFUSE,
            RAIL_GLASS_CRACKED_ALPHA,
            RAIL_GLASS_TEXTURE_FLAGS,
        ) else {
            return Ok(None);
        };
        let cracked_mat = match res.deform_create_material() {
            Ok(mat) => mat,
            Err(error) => {
                let _ = res.release_cpu_texture(tex);
                return Err(format!("rail_glass CreateMaterial: {error:?}"));
            }
        };
        if let Err(error) = res.deform_set_material_copy(cracked_mat, Some(orig_mat)) {
            let _ = res.release_cpu_texture(tex);
            let _ = res.deform_release_material(cracked_mat);
            return Err(format!("rail_glass CopyMaterial: {error:?}"));
        }
        if let Err(error) = res.game_set_material_texture(cracked_mat, Some(tex)) {
            let _ = res.release_cpu_texture(tex);
            let _ = res.deform_release_material(cracked_mat);
            return Err(format!("rail_glass SetTexture: {error:?}"));
        }
        // Transfer sole texture ownership to `cracked_mat` so `release_material`
        // drops `live_textures()` cleanly to 0 on teardown.
        res.release_cpu_texture(tex)
            .map_err(|error| format!("rail_glass release temp texture ref: {error:?}"))?;
        Ok(Some(RailMaterialId(cracked_mat.slot())))
    }

    fn release_material(&mut self, mat: RailMaterialId) -> Result<(), String> {
        let Some(res) = self.arena.loaded_visual_resources_mut() else {
            return Ok(());
        };
        let Ok(key) = res.lookup_material(mat.0) else {
            return Ok(());
        };
        res.deform_release_material(key)
            .map(|_| ())
            .map_err(|error| format!("rail_glass ReleaseMaterial({}): {error:?}", mat.0))
    }

    fn restore_window_mesh(
        &mut self,
        frame: FrameKey,
        own_mesh: Option<RailMeshId>,
        cracked_mesh: RailMeshId,
        orig_material: Option<RailMaterialId>,
    ) -> Result<(), String> {
        let frame_alive = self.arena.frame(frame).is_ok()
            && self
                .arena
                .frame_object_resources(frame)
                .ok()
                .flatten()
                .is_some();

        let (own_key, cracked_key, orig_mat_key) = {
            let Some(res) = self.arena.loaded_visual_resources() else {
                return Ok(());
            };
            (
                own_mesh.and_then(|id| res.lookup_mesh(id.0).ok()),
                res.lookup_mesh(cracked_mesh.0).ok(),
                orig_material.and_then(|id| res.lookup_material(id.0).ok()),
            )
        };

        if let Some(own) = own_key.filter(|_| frame_alive) {
            self.arena
                .set_frame_mesh(frame, Some(own), false)
                .map_err(|error| format!("rail_window::Restore SetMesh(own): {error:?}"))?;
        }

        if let Some(res) = self.arena.loaded_visual_resources_mut() {
            if let Some(own) = own_key {
                res.release_mesh_object(own).map_err(|error| {
                    format!("rail_window::Restore Release(own_mesh): {error:?}")
                })?;
            }
            if let Some(cracked) = cracked_key {
                if let Some(orig_mat) = orig_mat_key {
                    if let Some(fg0) = res
                        .deform_mesh_lod(cracked, 0, 0)
                        .ok()
                        .flatten()
                        .and_then(|level0| res.deform_lod_face_group(level0, 0).ok().flatten())
                    {
                        let _ = res.game_set_group_material(fg0, Some(orig_mat));
                    }
                }
                res.deform_release_mesh(cracked).map_err(|error| {
                    format!("rail_window::Restore Release(cracked_mesh): {error:?}")
                })?;
            }
        }
        Ok(())
    }

    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), String> {
        self.arena
            .set_frame_on(frame, u32::from(on))
            .map_err(|error| format!("rail_window::Restore SetOn({on}): {error:?}"))
    }
}

/// Local `DynamicCollisionResolver` for `C_railway::GameInit`'s floor raycast
/// (`TestLineInVehicle`) over the newly enumerated `dummy_colls`.
struct RailwayFloorResolver<'a> {
    actor: ActorReferenceId,
    rt: &'a RailwayRuntimeState,
}

impl DynamicCollisionResolver for RailwayFloorResolver<'_> {
    type Error = String;

    fn dynamic_object(
        &self,
        key: DynamicCollisionKey,
    ) -> Result<Option<&DynamicCollisionObject>, String> {
        let DynamicCollisionKey::Actor { actor, slot } = key else {
            return Ok(None);
        };
        if actor == self.actor && slot >= 1000 {
            let idx = (slot - 1000) as usize;
            return Ok(self.rt.dummy_colls.get(idx).map(|d| &d.coll));
        }
        Ok(None)
    }

    fn resolve_matrix(&mut self, matrix: DynamicCollisionMatrix) -> Result<[f32; 16], String> {
        match matrix {
            DynamicCollisionMatrix::RailwayDummyMatrix { actor, index } if actor == self.actor => {
                self.rt
                    .dummy_colls
                    .get(index)
                    .map(|d| d.matrix.elements)
                    .ok_or_else(|| format!("RailwayDummyMatrix index {index} out of range"))
            }
            DynamicCollisionMatrix::RailwayDummyInvMatrix { actor, index }
                if actor == self.actor =>
            {
                self.rt
                    .dummy_colls
                    .get(index)
                    .map(|d| d.inv_matrix.elements)
                    .ok_or_else(|| format!("RailwayDummyInvMatrix index {index} out of range"))
            }
            other => Err(format!("RailwayFloorResolver unexpected matrix {other:?}")),
        }
    }
}

/// Local `SetAnimBackend` mirroring `SessionSetAnimBackend` for passenger and
/// driver animations (`S_rail_human::SetAnim`).
struct RailwaySetAnimBackend<'a> {
    model: ModelKey,
    arena: &'a mut ModelArena,
    caches: &'a mut crate::mission_resources::MissionCaches,
    cache_memory: &'a mut crate::mission_resources::CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    ls3df_loading_anim: &'a mut bool,
    host_message_pump: &'a mut crate::host_message_pump::HostMessagePump,
}

impl SetAnimBackend for RailwaySetAnimBackend<'_> {
    type Set = AnimationSetKey;
    type Error = String;

    fn model_pos(&mut self) -> Result<[f32; 3], String> {
        self.arena
            .frame_local_position(self.model.root())
            .map_err(|error| format!("I3D_model::GetPos: {error:?}"))
    }

    fn model_local_matrix(&mut self) -> Result<[[f32; 4]; 4], String> {
        self.arena
            .frame_local_matrix(self.model.root())
            .map_err(|error| format!("I3D_model::GetLocalMatrix: {error:?}"))
    }

    fn create_anim_set(&mut self, name: &[u8]) -> Result<Option<AnimationSetKey>, String> {
        if self.host_message_pump.mode().is_none() {
            return Ok(None);
        }
        let installation = self.installation;
        let loading_anim = &mut *self.ls3df_loading_anim;
        let pump = &mut *self.host_message_pump;
        let created = self
            .caches
            .create_animation_set(self.arena, name, self.cache_memory, &mut |set, path| {
                let path = std::str::from_utf8(path)
                    .map_err(|_| "animation path outside ASCII admission".to_string())?;
                crate::animation_set_store::open_animation_set_from_installation(
                    set,
                    path,
                    0,
                    installation,
                    loading_anim,
                    pump,
                )
            })
            .map_err(|error| {
                format!(
                    "C_railway anim_cache.Create({}): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })?;
        Ok(created.set)
    }

    fn release_anim_set(&mut self, set: AnimationSetKey) -> Result<(), String> {
        self.arena
            .animation_sets_mut()
            .release(set)
            .map(|_| ())
            .map_err(|error| format!("I3D_animation_set::Release: {error:?}"))
    }

    fn set_anim_options(&mut self, set: AnimationSetKey, options: u32) -> Result<(), String> {
        self.arena
            .animation_sets_mut()
            .get_mut(set)
            .map(|owner| owner.set_options(options))
            .map_err(|error| format!("I3D_animation_set::SetOptions: {error:?}"))
    }

    fn anim_set_end_time(&self, set: AnimationSetKey) -> Result<i32, String> {
        self.arena
            .animation_sets()
            .get(set)
            .map(|owner| owner.end_time_ms())
            .map_err(|error| format!("I3D_animation_set::GetEndTime: {error:?}"))
    }

    fn anim_base_delta(&self, set: AnimationSetKey) -> Result<[f32; 3], String> {
        self.arena
            .animation_sets()
            .get(set)
            .map(crate::animation_blending::anim_base_delta_from_owner)
            .map_err(|error| format!("GetAnimBaseDelta: {error:?}"))
    }

    fn model_set_animation(
        &mut self,
        set: AnimationSetKey,
        slot: u32,
        weight: f32,
        mode: i32,
    ) -> Result<(), String> {
        self.arena
            .set_model_animation_set_host(self.model, Some(set), slot, weight, mode)
            .map(|_| ())
            .map_err(|error| format!("I3D_model::SetAnimation: {error:?}"))
    }

    fn model_set_anim_blend(&mut self, slot: u32, blend: f32) -> Result<(), String> {
        self.arena
            .set_original_model_animation_blend(self.model, slot, blend)
            .map_err(|error| format!("I3D_model::SetAnimBlend: {error:?}"))
    }

    fn model_stop_animation(&mut self, slot: u32) -> Result<(), String> {
        self.arena
            .stop_original_model_animation(self.model, slot)
            .map_err(|error| format!("I3D_model::StopAnimation: {error:?}"))
    }

    fn model_animation_set_end_time(&self, slot: u32) -> Result<Option<i32>, String> {
        if let Some(key) = self
            .arena
            .original_model_driver_animation_set(self.model, slot)
            .map_err(|error| format!("I3D_model::GetAnimationSet: {error:?}"))?
        {
            let end = self
                .arena
                .animation_sets()
                .get(key)
                .map(|owner| owner.end_time_ms())
                .map_err(|error| format!("I3D_animation_set::GetEndTime: {error:?}"))?;
            return Ok(Some(end));
        }
        if let Some(live) = self
            .arena
            .original_model_controller(self.model)
            .map_err(|error| format!("I3D_model::GetAnimationSet: {error:?}"))?
            .and_then(|controller| controller.live_animation(slot as usize))
        {
            return Ok(Some(live.source().duration_ms() as i32));
        }
        Ok(None)
    }

    fn model_anim_time(&self, slot: u32) -> Result<i32, String> {
        self.arena
            .original_model_animation_time(self.model, slot)
            .map_err(|error| format!("I3D_model::GetAnimTime: {error:?}"))
    }

    fn model_set_anim_time(&mut self, slot: u32, time: i32) -> Result<(), String> {
        self.arena
            .set_original_model_animation_time(self.model, slot, time)
            .map_err(|error| format!("I3D_model::SetAnimTime: {error:?}"))
    }

    fn model_tick(&mut self, delta: i32) -> Result<(), String> {
        self.arena
            .tick_original_model_animation(self.model, delta)
            .map(|_| ())
            .map_err(|error| format!("I3D_model::Tick({delta}): {error:?}"))
    }
}

/// `RailHumanAnimBackend` wiring `S_rail_human::SetAnim` (`0x4841a0`) onto the
/// session's animation cache, tracks, and `ModelArena`.
struct SessionRailHumanAnimBackend<'a> {
    model: ModelKey,
    arena: &'a mut ModelArena,
    caches: &'a mut crate::mission_resources::MissionCaches,
    cache_memory: &'a mut crate::mission_resources::CpuMissionCacheMemory,
    installation: &'a lhr_assets::Installation,
    ls3df_loading_anim: &'a mut bool,
    host_message_pump: &'a mut crate::host_message_pump::HostMessagePump,
    animation_tracks: &'a mut AnimationTracks,
}

impl RailHumanAnimBackend for SessionRailHumanAnimBackend<'_> {
    type Error = String;

    fn set_anim(
        &mut self,
        machine: &mut AnimationMachine,
        def: &RailAnimDef,
    ) -> Result<(), String> {
        if self.host_message_pump.mode().is_none() {
            return Ok(());
        }
        let installation = self.installation;
        let mut open_track = |path: &str| {
            installation
                .read_optional_original_path(path)
                .map_err(|error| format!("{path}: {error:?}"))
        };
        let mut backend = RailwaySetAnimBackend {
            model: self.model,
            arena: self.arena,
            caches: self.caches,
            cache_memory: self.cache_memory,
            installation: self.installation,
            ls3df_loading_anim: self.ls3df_loading_anim,
            host_message_pump: self.host_message_pump,
        };
        let params = SetAnimParams {
            stop_blended: false,
            equal_time: false,
            once: def.once,
            speed: 4.0,
            start: 0.0,
            use_track: def.use_track,
            load_track: def.use_track,
            scale: None,
            keep_track: true,
            id: u32::MAX,
        };
        set_anim(
            machine,
            def.file.as_bytes(),
            params,
            self.animation_tracks,
            &mut open_track,
            &mut backend,
        )
        .map_err(|error| format!("S_rail_human::SetAnim({}): {error:?}", def.file))
    }

    fn tick_anim(&mut self, machine: &mut AnimationMachine, _time: u32) -> Result<u32, String> {
        if !anim_machine_is_active(machine) {
            return Ok(0);
        }
        Ok(0)
    }

    fn tick_and_update_frame(&mut self, frame: FrameKey, time: u32) -> Result<(), String> {
        if self
            .arena
            .state(frame)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            let _ = self
                .arena
                .tick_original_model_animation(ModelKey(frame), time as i32);
        }
        self.arena
            .update_frame(frame)
            .map_err(|error| format!("S_rail_human frame Update: {error:?}"))
    }
}

impl MissionLoadSession {
    /// GAME `0x48a390` `C_railway::GameInit` over this session's actors, arena,
    /// driver, collision grid, navigation web, road network, sound table, model
    /// cache, weather system, and HUD radar.
    #[allow(clippy::too_many_lines)]
    pub fn railway_game_init_in_session(
        &mut self,
        scene: SceneKey,
        actor: ActorReferenceId,
    ) -> Result<RailwayGameInitSessionReport, String> {
        // Pre-validate actor and frame liveness before mutating state.
        let (actor_frame_ref, actor_frame) = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_railway::GameInit: no loaded mission actors")?
                .content
                .actors
                .world;
            let rlw = world
                .railway(actor)
                .map_err(|error| format!("C_railway::GameInit: {error:?}"))?;
            if rlw.runtime().is_some() {
                return Err(format!(
                    "C_railway::GameInit: actor {actor:?} already initialized"
                ));
            }
            world.base_game_init_admission(&self.arena, actor)?;
            let frame_ref = world
                .state(actor)
                .map_err(|error| format!("C_railway::GameInit actor state: {error:?}"))?
                .frame
                .ok_or("C_railway::GameInit: missing actor frame")?;
            let frame = FrameKey(frame_ref.identity());
            if self.arena.lookup_reference(frame) != frame_ref || self.arena.frame(frame).is_err() {
                return Err(format!(
                    "C_railway::GameInit: actor frame {frame_ref:?} is not live"
                ));
            }
            (frame_ref, frame)
        };

        // 1. Base C_actor::GameInit & global salina_v_kine reset (`C_railway.cpp:2030-2032`).
        self.railway_globals.salina_v_kine = false;
        self.loader
            .as_mut()
            .ok_or("C_railway: no loaded mission actors")?
            .content
            .actors
            .world
            .base_game_init(&mut self.arena, scene, actor)?;

        let (actor_pos, actor_dir_raw, num_wagons) = {
            let world = &mut self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world;
            let st = world
                .state(actor)
                .map_err(|error| format!("C_railway::GameInit state: {error:?}"))?;
            let pos = st.pos();
            let dir = st.dir();
            let rt = world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .init_runtime_from_loaded();
            rt.collided = false;
            rt.pos = pos;
            rt.dir = dir;
            (pos, dir, rt.num_wagons.max(0) as usize)
        };

        // 2. Detect metro vs tram from the model filename (`C_railway.cpp:2033-2042`).
        let model_basename: Vec<u8> = if self
            .arena
            .state(actor_frame)
            .map_err(|error| format!("C_railway::GameInit frame state: {error:?}"))?
            .kind
            == FrameKind::Model
        {
            let file_name = self
                .arena
                .model_file_name_or_empty(ModelKey(actor_frame))
                .map_err(|error| format!("C_railway::GameInit GetFileName: {error:?}"))?;
            basename_after_backslash(file_name).to_vec()
        } else {
            Vec::new()
        };
        let is_metro = model_basename == b"metro.i3d";
        let vehicle_name = self
            .arena
            .frame_name_or_empty(actor_frame)
            .map_err(|error| format!("C_railway::GameInit GetName: {error:?}"))?
            .to_vec();
        let vehicle_name_str =
            String::from_utf8_lossy(match vehicle_name.iter().position(|&b| b == 0) {
                Some(nul) => &vehicle_name[..nul],
                None => &vehicle_name,
            })
            .into_owned();

        // 3. Allocate wagon arrays and spawn wagon models (`C_railway.cpp:2043-2098`).
        // Pre-size `rt.wagon_frames` so every acquired wagon frame is tracked immediately
        // for leak-free cleanup by `release_railways_host` on partial failure.
        let mut wagon_angles = vec![0.0_f32; num_wagons + 1];
        wagon_angles[0] = self.railway_rnd_unit()? * core::f32::consts::PI;
        let mut wagon_frames: Vec<Option<FrameKey>> = vec![None; num_wagons];
        let mut wagon_pos: Vec<[f32; 3]> = vec![[0.0; 3]; num_wagons];
        let mut wagon_dirs: Vec<[f32; 3]> = vec![[0.0, 0.0, 1.0]; num_wagons];
        if let Some(rt) = self
            .loader
            .as_mut()
            .ok_or("C_railway: no loaded mission actors")?
            .content
            .actors
            .world
            .railway_mut(actor)
            .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
            .runtime_mut()
        {
            rt.wagon_frames = vec![None; num_wagons];
        }

        let has_primary_sector = self.arena.scene_primary_sector(scene).is_ok();

        for i in 0..num_wagons {
            wagon_angles[i + 1] = self.railway_rnd_unit()? * core::f32::consts::PI;
            let mut wframe = if !model_basename.is_empty() {
                frm_act_buff_get_model(&mut self.frame_actor_buffer, &model_basename)
            } else {
                None
            };
            if wframe.is_none() && !model_basename.is_empty() {
                let model = self
                    .driver
                    .create_model_frame(&mut self.arena, &self.resources, scene)
                    .map_err(|error| {
                        format!("C_railway::GameInit CreateFrame(wagon {i}): {error:?}")
                    })?;
                let open_res = self.caches.open_static_model(
                    &mut self.arena,
                    &self.installation,
                    model,
                    &model_basename,
                    &mut self.cache_memory,
                );
                match open_res {
                    Ok(0) => {
                        wframe = Some(model.root());
                    }
                    Ok(_) | Err(_) => {
                        self.arena.release(model.root()).map_err(|error| {
                            format!("C_railway::GameInit release failed wagon {i}: {error:?}")
                        })?;
                    }
                }
            }
            if let Some(wf) = wframe {
                wagon_frames[i] = Some(wf);
                if let Some(rt) = self
                    .loader
                    .as_mut()
                    .ok_or("C_railway: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .railway_mut(actor)
                    .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                    .runtime_mut()
                {
                    rt.wagon_frames[i] = Some(wf);
                }
                wagon_pos[i] = [
                    actor_pos[0],
                    actor_pos[1] + ((i + 1) * 5) as f32,
                    actor_pos[2],
                ];
                wagon_dirs[i] = actor_dir_raw;
                self.arena
                    .set_frame_position(wf, actor_pos)
                    .map_err(|error| format!("C_railway::GameInit wagon[{i}] SetPos: {error:?}"))?;
                self.arena
                    .set_frame_direction(wf, actor_dir_raw, 0.0)
                    .map_err(|error| format!("C_railway::GameInit wagon[{i}] SetDir: {error:?}"))?;
                self.arena
                    .update_frame(wf)
                    .map_err(|error| format!("C_railway::GameInit wagon[{i}] Update: {error:?}"))?;
                let wname = format!("{vehicle_name_str}_vagon{i}");
                self.arena
                    .set_frame_name(wf, Some(wname.as_bytes()))
                    .map_err(|error| {
                        format!("C_railway::GameInit wagon[{i}] SetName: {error:?}")
                    })?;
                if has_primary_sector {
                    self.arena
                        .scene_set_frame_sector(scene, wf)
                        .map_err(|error| {
                            format!("C_railway::GameInit wagon[{i}] SetFrameSector: {error:?}")
                        })?;
                }
                let record = self
                    .arena
                    .create_actor_data_record(Some(actor))
                    .map_err(|error| {
                        format!("C_railway::GameInit wagon[{i}] actor slot: {error:?}")
                    })?;
                if let Err(error) = set_frame_actor(&mut self.arena, wf, Some(record)) {
                    let _ = self.arena.set_actor_data_record(record, None);
                    return Err(error);
                }
            }
        }

        // 4. Kinematics & sounds (`C_railway.cpp:2099-2140`).
        let norm_dir = {
            let n = vec_normalize(actor_dir_raw);
            if vector_length(n) > 0.0 {
                n
            } else {
                [0.0, 0.0, 1.0]
            }
        };
        let sound_ids: [i32; 3] = [
            if is_metro { 0x9d } else { 0x9e },
            if is_metro { 0x123 } else { 0xa0 },
            0xa1,
        ];

        {
            let rt = self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .runtime_mut()
                .ok_or("C_railway::GameInit: missing runtime")?;
            rt.metro = is_metro;
            rt.node_dir = [0.0; 3];
            rt.wagon_angles = wagon_angles;
            rt.pos_deltas = vec![[0.0; 3]; num_wagons + 1];
            rt.dir_deltas = vec![[0.0; 3]; num_wagons + 1];
            rt.wagon_frames = wagon_frames.clone();
            rt.wagon_pos = wagon_pos;
            rt.wagon_dirs = wagon_dirs;
            rt.drive_speed = 0.0;
            rt.safe_speed = rt.max_speed;
            rt.state_time = 10_000;
            rt.back_dist = (num_wagons + 1) as f32 * rt.wagon_length + 30.0;
            rt.dir = norm_dir;
            rt.front_pos = vec_add(actor_pos, vec_scale(norm_dir, rt.vehicle_length * 0.5));
            rt.back_pos = vec_sub(actor_pos, vec_scale(norm_dir, rt.vehicle_length * 0.5));
            rt.back_nodes.clear();
            rt.forward_nodes.clear();
            rt.sound_ids = sound_ids;
            rt.extra_sound = None;
        }

        if self.arena.host_sound_backend().is_ok() {
            for (slot, &sid) in sound_ids.iter().enumerate() {
                let mut snd = self.railway_pop_buffered_sound(actor, slot as i32);
                if snd.is_none() {
                    let created = self
                        .driver
                        .create_sound_frame(&mut self.arena, &self.resources, scene)
                        .map_err(|failure| {
                            let mut detail = format!(
                                "C_railway::GameInit CreateFrame(FRAME_SOUND[{slot}]): {:?}",
                                failure.error
                            );
                            if let Some(frame) = failure.frame {
                                if let Err(error) = self.arena.release(frame.frame()) {
                                    detail.push_str(&format!("; releasing frame: {error:?}"));
                                }
                            }
                            detail
                        })?;
                    match self.construct_sound_in_session(created, sid as u32) {
                        Ok(true) => {
                            snd = Some(created);
                        }
                        Ok(false) | Err(_) => {
                            self.arena.release(created.frame()).map_err(|error| {
                                format!("C_railway::GameInit release sound[{slot}]: {error:?}")
                            })?;
                        }
                    }
                }
                if let Some(sound) = snd {
                    if let Some(rt) = self
                        .loader
                        .as_mut()
                        .ok_or("C_railway: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .railway_mut(actor)
                        .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                        .runtime_mut()
                    {
                        rt.sounds[slot] = Some(sound);
                    }
                    self.railway_set_sound_loop(sound, false)?;
                    self.arena
                        .link_frame(sound.frame(), Some(actor_frame), 0)
                        .map_err(|error| {
                            format!("C_railway::GameInit sound[{slot}] LinkTo: {error:?}")
                        })?;
                    self.railway_set_sound_on(sound, true)?;
                    self.railway_update_sound(sound)?;
                }
            }
            let engine = self
                .loader
                .as_ref()
                .and_then(|l| l.content.actors.world.railway(actor).ok())
                .and_then(|r| r.runtime())
                .and_then(|rt| rt.sounds[RAILSND_ENGINE]);
            if let Some(engine) = engine {
                self.railway_set_sound_loop(engine, true)?;
                self.railway_update_sound(engine)?;
            }
        }

        let mut engine_to_turn_on: Option<SoundKey> = None;
        {
            let rt = self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .runtime_mut()
                .ok_or("C_railway::GameInit: missing runtime")?;
            rt.set_rlw_state(RLW_DRIVE, |sound| {
                engine_to_turn_on = Some(sound);
            });
        }
        if let Some(engine) = engine_to_turn_on {
            self.railway_set_sound_on(engine, true)?;
        }

        // 5. Dynamic collisions (main car + wagons) & HUD radar (`C_railway.cpp:2141-2211`).
        let mut inv_matrices: Vec<SMatrix> = vec![SMatrix::identity(); num_wagons + 1];
        let mut dyn_colls_inserted = 0usize;

        let coll_frame = find_child_frame(
            &self.arena,
            actor_frame,
            Some(b"DUMMY_COL"),
            ENUMF_DUMMY,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("C_railway::GameInit FindChildFrame(DUMMY_COL): {error:?}"))?;

        let main_wm = {
            let wm = self
                .arena
                .world_matrix(actor_frame)
                .map_err(|error| format!("C_railway::GameInit main GetMatrix: {error:?}"))?;
            SMatrix {
                elements: wm.elements,
            }
        };

        let mut coll_matrix = SMatrix::identity();
        let mut coll0 =
            DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor { actor, slot: 0 });
        coll0.kind = DYNCOLL_OBB;
        coll0.frame = Some(actor_frame_ref);
        coll0.owner = Some(actor);
        coll0.flags = DYNCOLLF_RAIL;
        if let Some(cf) = coll_frame {
            let cf_wm = self
                .arena
                .world_matrix(cf)
                .map_err(|error| format!("C_railway::GameInit DUMMY_COL GetMatrix: {error:?}"))?;
            let ws = self.arena.graph.frame_world_scale(cf).map_err(|error| {
                format!("C_railway::GameInit DUMMY_COL GetWorldScale: {error:?}")
            })?;
            let mut m = SMatrix {
                elements: cf_wm.elements,
            };
            if ws[0] != 0.0 {
                m.elements[0] /= ws[0];
                m.elements[1] /= ws[0];
                m.elements[2] /= ws[0];
            }
            if ws[1] != 0.0 {
                m.elements[4] /= ws[1];
                m.elements[5] /= ws[1];
                m.elements[6] /= ws[1];
            }
            if ws[2] != 0.0 {
                m.elements[8] /= ws[2];
                m.elements[9] /= ws[2];
                m.elements[10] /= ws[2];
            }
            coll_matrix = m;
            inv_matrices[0] = m
                .inverse()
                .map(|(inv, _)| inv)
                .unwrap_or_else(|_| SMatrix::identity());
            let mut bbox = self
                .arena
                .dummy_bound_box(cf)
                .map_err(|error| format!("C_railway::GameInit DUMMY_COL bbox: {error:?}"))?;
            let ext = [
                (bbox[1][0] - bbox[0][0]) * ws[0],
                (bbox[1][1] - bbox[0][1]) * ws[1],
                (bbox[1][2] - bbox[0][2]) * ws[2],
            ];
            bbox[0] = [bbox[0][0] * ws[0], bbox[0][1] * ws[1], bbox[0][2] * ws[2]];
            bbox[1] = [bbox[1][0] * ws[0], bbox[1][1] * ws[1], bbox[1][2] * ws[2]];
            coll0.sphere_radius = vector_length(ext) * 0.5;
            coll0.bbox = bbox;
            coll0.sphere_pos = self
                .arena
                .frame_world_position(cf)
                .map_err(|error| format!("C_railway::GameInit DUMMY_COL GetWorldPos: {error:?}"))?;
            coll0.matrix = Some(DynamicCollisionMatrix::RailwayCollMatrix { actor, index: 0 });
        } else {
            let bvol = self
                .arena
                .hr_bound_volume(actor_frame)
                .unwrap_or(MeshBoundVolume::CONSTRUCTOR);
            let ext = self
                .arena
                .graph
                .frame_world_scale(actor_frame)
                .map_err(|error| format!("C_railway::GameInit main GetWorldScale: {error:?}"))?;
            let mx = ext[0].max(ext[1].max(ext[2]));
            coll0.bbox = bvol.bbox;
            coll0.sphere_radius = mx * bvol.radius;
            coll0.sphere_pos = vec_mul_matrix(bvol.center, &main_wm);
            coll0.matrix = Some(DynamicCollisionMatrix::FrameWorld(actor_frame_ref));
            inv_matrices[0] = main_wm
                .inverse()
                .map(|(inv, _)| inv)
                .unwrap_or_else(|_| SMatrix::identity());
        }
        // Track each collision object and inverse matrix on `rt` immediately as it is
        // inserted so a later wagon failure leaves earlier collisions/radar blips tracked.
        {
            let rt = self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .runtime_mut()
                .ok_or("C_railway::GameInit: missing runtime")?;
            rt.coll_frame = coll_frame;
            rt.coll_matrix = coll_matrix;
            rt.colls.clear();
            rt.inv_matrices = inv_matrices;
            rt.dyn_colls = vec![Vec::new(); num_wagons + 1];
        }

        coll0.inv_matrix = Some(DynamicCollisionMatrix::RailwayInvMatrix { actor, index: 0 });
        self.collision
            .dyn_insert(&mut coll0)
            .map_err(|error| format!("C_railway::GameInit DynInsert(colls[0]): {error:?}"))?;
        if !is_metro {
            if let Some(indicators) = self.indicators.as_mut() {
                indicators.radar_add_object(Some(coll0.key()), RAILWAY_RADAR_COLOR);
            }
        }
        if coll0.in_cell() {
            dyn_colls_inserted += 1;
        }
        if let Some(rt) = self
            .loader
            .as_mut()
            .ok_or("C_railway: no loaded mission actors")?
            .content
            .actors
            .world
            .railway_mut(actor)
            .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
            .runtime_mut()
        {
            rt.colls.push(coll0);
        }

        for i in 1..=num_wagons {
            let mut coll = DynamicCollisionObject::zeroed(DynamicCollisionKey::Actor {
                actor,
                slot: i as u32,
            });
            coll.kind = DYNCOLL_OBB;
            coll.owner = Some(actor);
            coll.flags = DYNCOLLF_RAIL;
            if let Some(wf) = wagon_frames[i - 1] {
                let wref = self.arena.lookup_reference(wf);
                coll.frame = Some(wref);
                let bvol = self
                    .arena
                    .hr_bound_volume(wf)
                    .unwrap_or(MeshBoundVolume::CONSTRUCTOR);
                let ext = self.arena.graph.frame_world_scale(wf).map_err(|error| {
                    format!("C_railway::GameInit wagon[{i}] GetWorldScale: {error:?}")
                })?;
                let mx = ext[0].max(ext[1].max(ext[2]));
                coll.bbox = bvol.bbox;
                coll.sphere_radius = mx * bvol.radius;
                // Preserves exact native `bvol.bsphere.pos * frame->GetMatrix()` (`C_railway.cpp:2201`).
                coll.sphere_pos = vec_mul_matrix(bvol.center, &main_wm);
                coll.matrix = Some(DynamicCollisionMatrix::FrameWorld(wref));
                let w_wm = self.arena.world_matrix(wf).map_err(|error| {
                    format!("C_railway::GameInit wagon[{i}] GetMatrix: {error:?}")
                })?;
                let w_mat = SMatrix {
                    elements: w_wm.elements,
                };
                let w_inv = w_mat
                    .inverse()
                    .map(|(inv, _)| inv)
                    .unwrap_or_else(|_| SMatrix::identity());
                if let Some(rt) = self
                    .loader
                    .as_mut()
                    .ok_or("C_railway: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .railway_mut(actor)
                    .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                    .runtime_mut()
                {
                    rt.inv_matrices[i] = w_inv;
                }
                coll.inv_matrix =
                    Some(DynamicCollisionMatrix::RailwayInvMatrix { actor, index: i });
                self.collision.dyn_insert(&mut coll).map_err(|error| {
                    format!("C_railway::GameInit DynInsert(colls[{i}]): {error:?}")
                })?;
                if !is_metro {
                    if let Some(indicators) = self.indicators.as_mut() {
                        indicators.radar_add_object(Some(coll.key()), RAILWAY_RADAR_COLOR);
                    }
                }
                if coll.in_cell() {
                    dyn_colls_inserted += 1;
                }
            }
            if let Some(rt) = self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .runtime_mut()
            {
                rt.colls.push(coll);
            }
        }

        // 6. Place on rail navigation web (`C_railway.cpp:2212-2221`).
        let mut placed_on_web = false;
        let car_matrices: Vec<SMatrix> = {
            let mut mats = Vec::with_capacity(num_wagons + 1);
            mats.push(main_wm);
            for wf in &wagon_frames {
                let m = match wf {
                    Some(f) => self
                        .arena
                        .world_matrix(*f)
                        .map(|wm| SMatrix {
                            elements: wm.elements,
                        })
                        .unwrap_or_else(|_| SMatrix::identity()),
                    None => SMatrix::identity(),
                };
                mats.push(m);
            }
            mats
        };
        let frame_dir = self
            .arena
            .frame_local_direction(actor_frame)
            .unwrap_or(norm_dir);
        let phase_x = self.game_inline.semaphore_phase_x().max(0) as usize;
        let phase_z = self.game_inline.semaphore_phase_z().max(0) as usize;

        if let Some(web) = self.navigation.web_path() {
            let near = web.get_near_node(actor_pos, -1.0, WEBF_RAIL | WEBF_STOP)?;
            if near >= 0 {
                let rt = self
                    .loader
                    .as_mut()
                    .ok_or("C_railway: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .railway_mut(actor)
                    .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                    .runtime_mut()
                    .ok_or("C_railway::GameInit: missing runtime")?;
                rt.back_nodes.push(near as u32);
                if let Some(n) = web.node(near as usize) {
                    let d = vec_sub(n.pos(), rt.front_pos);
                    rt.front_pos = vec_add(rt.front_pos, d);
                    rt.back_pos = vec_add(rt.back_pos, d);
                }
                let front_snap = rt.front_pos;
                rt.create_back_vector(&web, front_snap)?;
                rt.place(
                    1,
                    &web,
                    &self.railway_globals,
                    &car_matrices,
                    frame_dir,
                    phase_x,
                    phase_z,
                )?;
                let new_pos = rt.pos;
                let new_dir = rt.dir;
                let world_state = self
                    .loader
                    .as_mut()
                    .ok_or("C_railway: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .state_mut_inner(actor)
                    .map_err(|error| format!("C_railway::GameInit state_mut: {error:?}"))?;
                world_state.set_pos(new_pos);
                world_state.set_dir(new_dir);
                placed_on_web = true;
            }
        }

        // 7. Bound volume, center_z, inv_inertia, Enumerate, seats, entries, glass (`C_railway.cpp:2222-2237`).
        let main_bvol = self
            .arena
            .hr_bound_volume(actor_frame)
            .unwrap_or(MeshBoundVolume::CONSTRUCTOR);
        let center_z = (main_bvol.bbox[1][2] - main_bvol.bbox[0][2]) * 0.5 + main_bvol.bbox[0][2];
        let mean_extent = ((main_bvol.bbox[1][0] - main_bvol.bbox[0][0])
            + (main_bvol.bbox[1][1] - main_bvol.bbox[0][1])
            + (main_bvol.bbox[1][2] - main_bvol.bbox[0][2]))
            / 3.0;
        let wagon_frame_refs: Vec<FrameReferenceId> = wagon_frames
            .iter()
            .map(|wf| match wf {
                Some(f) => self.arena.lookup_reference(*f),
                None => actor_frame_ref,
            })
            .collect();

        let (seat_rows, door_frames, window_frames) = {
            let rt = self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .runtime_mut()
                .ok_or("C_railway::GameInit: missing runtime")?;
            rt.center_z = center_z;
            let inertia_denom = mean_extent * mean_extent * rt.vehicle_mass / 4.0;
            rt.inv_inertia = if inertia_denom != 0.0 {
                1.0 / inertia_denom
            } else {
                0.0
            };
            rt.enumerate(actor, actor_frame, &mut self.arena, &mut self.collision)?;
            rt.seats.init(num_wagons as u32);
            rt.gen_entries(actor, actor_frame_ref, &wagon_frame_refs);
            let mut glass_backend = SessionRailGlassBackend {
                arena: &mut self.arena,
                installation: &self.installation,
            };
            rt.glass.game_init(&mut glass_backend)?;
            rt.lock_count = 0;
            rt.visibility = RAILVIS_SHOWN;
            rt.lights.clear();
            (
                rt.seats.rows.len(),
                rt.doors.leaves_left.len() + rt.doors.leaves_right.len(),
                rt.glass.windows.len(),
            )
        };

        // Native C_railway::GameInit generates inner/outer using-object records
        // via GenEntries(); AddOuterEntries/AddInnerEntries run later when the
        // train stops at a station.
        let using_objects_added = 0usize;

        debustize_frame(&mut self.arena, Some(actor_frame))?;
        for wf in wagon_frames.iter().flatten() {
            debustize_frame(&mut self.arena, Some(*wf))?;
        }

        // 8. Night-mission interior point lights (`C_railway.cpp:2238-2288`).
        if self.game_inline.night_mission() {
            if let Ok(primary_sector) = self.arena.scene_primary_sector(scene) {
                let mut lp = [
                    (main_bvol.bbox[0][0] + main_bvol.bbox[1][0]) * 0.5,
                    (main_bvol.bbox[0][1] + main_bvol.bbox[1][1]) * 0.5,
                    (main_bvol.bbox[0][2] + main_bvol.bbox[1][2]) * 0.5,
                ];
                if !is_metro {
                    lp[1] -= 0.5;
                }
                let mut light_parents = Vec::with_capacity(num_wagons + 1);
                light_parents.push(actor_frame);
                for wf in wagon_frames.iter().flatten() {
                    light_parents.push(*wf);
                }
                for parent in light_parents {
                    let light = self
                        .driver
                        .create_light_frame(&mut self.arena, &self.resources, scene)
                        .map_err(|error| {
                            format!("C_railway::GameInit CreateFrame(FRAME_LIGHT): {error:?}")
                        })?;
                    let setup = (|| -> Result<(), String> {
                        self.arena
                            .set_frame_position(light, lp)
                            .map_err(|error| format!("C_railway light SetPos: {error:?}"))?;
                        self.arena
                            .graph
                            .set_light_type(light, I3DLIGHT_POINT)
                            .map_err(|error| format!("C_railway light SetLightType: {error:?}"))?;
                        self.arena
                            .graph
                            .set_light_diffuse(light, [0.839, 0.757, 0.588])
                            .map_err(|error| format!("C_railway light SetDiffuse: {error:?}"))?;
                        self.arena
                            .graph
                            .set_light_diffuse_power(light, 3.0)
                            .map_err(|error| {
                                format!("C_railway light SetDiffusePower: {error:?}")
                            })?;
                        self.arena
                            .graph
                            .set_light_range(light, 1.0, 10.0)
                            .map_err(|error| format!("C_railway light SetRange: {error:?}"))?;
                        self.arena
                            .graph
                            .set_light_mode(light, LIGHTMODE_VERTEX)
                            .map_err(|error| format!("C_railway light SetMode: {error:?}"))?;
                        self.arena
                            .set_frame_on(light, 1)
                            .map_err(|error| format!("C_railway light SetOn: {error:?}"))?;
                        self.arena
                            .link_frame(light, Some(parent), 0)
                            .map_err(|error| format!("C_railway light LinkTo: {error:?}"))?;
                        self.arena
                            .update_frame(light)
                            .map_err(|error| format!("C_railway light Update: {error:?}"))?;
                        self.arena
                            .sector_add_light(primary_sector, light)
                            .map_err(|error| format!("C_railway light AddLight: {error:?}"))?;
                        Ok(())
                    })();
                    if let Err(error) = setup {
                        let _ = self.arena.link_frame(light, None, 0);
                        let _ = self.arena.release(light);
                        return Err(error);
                    }
                    if let Some(rt) = self
                        .loader
                        .as_mut()
                        .ok_or("C_railway: no loaded mission actors")?
                        .content
                        .actors
                        .world
                        .railway_mut(actor)
                        .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                        .runtime_mut()
                    {
                        rt.lights.push(RailLight {
                            pos: lp,
                            rot: SQuat {
                                wxyz: [1.0, 0.0, 0.0, 0.0],
                            },
                            frame: light,
                            parent,
                        });
                    }
                }
            }
        }

        // 9. Driver at `"ridic"` dummy (`C_railway.cpp:2289-2327`).
        let driver_seat = find_child_frame(
            &self.arena,
            actor_frame,
            Some(b"ridic"),
            ENUMF_DUMMY,
            MAX_LOOKUP_VISITS,
        )
        .map_err(|error| format!("C_railway::GameInit FindChildFrame(ridic): {error:?}"))?;
        if let Some(seat) = driver_seat {
            let mut driver_model =
                frm_act_buff_get_model(&mut self.frame_actor_buffer, b"pumpar01.I3D");
            if driver_model.is_none() {
                let created = self
                    .driver
                    .create_model_frame(&mut self.arena, &self.resources, scene)
                    .map_err(|error| {
                        format!("C_railway::GameInit CreateFrame(driver): {error:?}")
                    })?;
                match self.caches.open_static_model(
                    &mut self.arena,
                    &self.installation,
                    created,
                    b"pumpar01.I3D",
                    &mut self.cache_memory,
                ) {
                    Ok(0) => driver_model = Some(created.root()),
                    Ok(_) | Err(_) => {
                        self.arena.release(created.root()).map_err(|error| {
                            format!("C_railway::GameInit release failed driver: {error:?}")
                        })?;
                    }
                }
            }
            if let Some(model) = driver_model {
                let setup_driver = (|| -> Result<(), String> {
                    let seat_pos = self
                        .arena
                        .frame_local_position(seat)
                        .map_err(|error| format!("C_railway driver seat GetPos: {error:?}"))?;
                    let seat_rot = self
                        .arena
                        .graph
                        .frame_rotation(seat)
                        .map_err(|error| format!("C_railway driver seat GetRot: {error:?}"))?;
                    self.arena
                        .link_frame(model, Some(actor_frame), 0)
                        .map_err(|error| format!("C_railway driver LinkTo: {error:?}"))?;
                    self.arena
                        .set_frame_position(model, seat_pos)
                        .map_err(|error| format!("C_railway driver SetPos: {error:?}"))?;
                    self.arena
                        .graph
                        .assign_rotation(model, seat_rot)
                        .map_err(|error| format!("C_railway driver SetRot: {error:?}"))?;
                    self.arena
                        .update_frame(model)
                        .map_err(|error| format!("C_railway driver Update: {error:?}"))?;
                    self.railway_hide_target_children(model)?;
                    Ok(())
                })();
                if let Err(error) = setup_driver {
                    let _ = self.arena.link_frame(model, None, 0);
                    let _ = self.arena.release(model);
                    return Err(error);
                }

                let mut driver = RailHuman::new();
                driver.frame_model = Some(model);
                driver.should_keep_sitting = -1;
                driver.wagon_index = 0;
                driver.state = RH_DRIVER;
                driver.anim_container = Some(init_model_machine(Some(model.0)));
                driver.animation_number = -1;
                driver.new_animation_number = RANIM_SALINDRIVER;
                let mut anim_backend = SessionRailHumanAnimBackend {
                    model: ModelKey(model),
                    arena: &mut self.arena,
                    caches: &mut self.caches,
                    cache_memory: &mut self.cache_memory,
                    installation: &self.installation,
                    ls3df_loading_anim: &mut self.ls3df_loading_anim,
                    host_message_pump: &mut self.host_message_pump,
                    animation_tracks: &mut self.animation_tracks,
                };
                let _ = driver.set_anim(1, &mut anim_backend);
                if let Some(rt) = self
                    .loader
                    .as_mut()
                    .ok_or("C_railway: no loaded mission actors")?
                    .content
                    .actors
                    .world
                    .railway_mut(actor)
                    .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                    .runtime_mut()
                {
                    rt.driver = driver;
                    rt.driver_in_persons = true;
                }
            }
        }

        // 10. Seated passengers from nearby `C_traffic_generator` (`C_railway.cpp:2328-2420`).
        let generator_models = self.railway_collect_nearby_generator_models(actor_pos);
        if !generator_models.is_empty() {
            let hit_y = {
                let world = &self
                    .loader
                    .as_ref()
                    .ok_or("C_railway: no loaded mission actors")?
                    .content
                    .actors
                    .world;
                let rt = world
                    .railway(actor)
                    .map_err(|error| format!("C_railway::GameInit railway: {error:?}"))?
                    .runtime()
                    .ok_or("C_railway::GameInit: missing runtime")?;
                if let Some(car0_colls) = rt.dyn_colls.first() {
                    let mut resolver = RailwayFloorResolver { actor, rt };
                    self.collision
                        .test_line_in_vehicle(
                            car0_colls,
                            [0.0, 0.8, 0.0],
                            [0.0, -1.6, 0.0],
                            DYNCOLLF_UPPER,
                            &mut resolver,
                        )
                        .ok()
                        .flatten()
                        .map_or(0.0, |hit| hit.pos[1])
                } else {
                    0.0
                }
            };

            let r1 = self.railway_rnd_raw()?;
            let r2 = self.railway_rnd_raw()?;
            let count = (rnd_mod(r1, num_wagons as i32) + 1) * rnd_mod(r2, 5) + 3;
            let num_models = generator_models.len() as i32;

            for _ in 0..count.max(0) {
                let r_mdl = self.railway_rnd_raw()?;
                let model_idx = rnd_mod(r_mdl, num_models) as usize;
                let model_name = &generator_models[model_idx];

                let mut mdl = frm_act_buff_get_model(&mut self.frame_actor_buffer, model_name);
                if mdl.is_none() {
                    let created = self
                        .driver
                        .create_model_frame(&mut self.arena, &self.resources, scene)
                        .map_err(|error| {
                            format!("C_railway::GameInit CreateFrame(passenger): {error:?}")
                        })?;
                    match self.caches.open_static_model(
                        &mut self.arena,
                        &self.installation,
                        created,
                        model_name,
                        &mut self.cache_memory,
                    ) {
                        Ok(0) => mdl = Some(created.root()),
                        Ok(_) | Err(_) => {
                            self.arena.release(created.root()).map_err(|error| {
                                format!("C_railway::GameInit release failed passenger: {error:?}")
                            })?;
                        }
                    }
                }
                let Some(mdl) = mdl else {
                    continue;
                };

                let setup_passenger = (|| -> Result<Option<RailHuman>, String> {
                    // Skip police/gangster/special models via `"back1"` property (`C_railway.cpp:2362-2376`).
                    if let Some(back) = find_child_frame(
                        &self.arena,
                        mdl,
                        Some(b"back1"),
                        ENUMF_ALL,
                        MAX_LOOKUP_VISITS,
                    )
                    .map_err(|error| {
                        format!("C_railway passenger FindChildFrame(back1): {error:?}")
                    })? {
                        let prop = self.arena.frame_property_or_empty(back).map_err(|error| {
                            format!("C_railway passenger GetProperty: {error:?}")
                        })?;
                        if should_skip_passenger_model_property(prop) {
                            return Ok(None);
                        }
                    }

                    // Preserve the exact PC CRT RNG stream: native draws `rnd(200) + 5`
                    // before `FindFreeSeat` (`C_railway.cpp:2379`), then overwrites it
                    // with `rnd(5) + 3` if seated (`C_railway.cpp:2385`).
                    let _ = self.railway_rnd_raw()?;
                    let r_wag = self.railway_rnd_raw()?;
                    let wagon_index = rnd_mod(r_wag, (num_wagons + 1) as i32) as u32;

                    let seat_alloc = {
                        let rt = self
                            .loader
                            .as_mut()
                            .ok_or("C_railway: no loaded mission actors")?
                            .content
                            .actors
                            .world
                            .railway_mut(actor)
                            .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                            .runtime_mut()
                            .ok_or("C_railway::GameInit: missing runtime")?;
                        let seat = rt.seats.find_free_seat(
                            &mut self.railway_globals.seat_counter,
                            wagon_index,
                            None,
                            0.0,
                        );
                        if seat != RSEAT_NONE {
                            let person_idx = rt.persons.len();
                            rt.seats
                                .reserve_seat(seat, SeatOccupant::Passenger(person_idx));
                            let sp = rt.seats.get_seat_pos(seat);
                            let sd = rt.seats.get_seat_dir(seat);
                            let parent = if wagon_index > 0 {
                                rt.wagon_frames
                                    .get((wagon_index - 1) as usize)
                                    .copied()
                                    .flatten()
                                    .unwrap_or(actor_frame)
                            } else {
                                actor_frame
                            };
                            Some((seat, sp, sd, parent))
                        } else {
                            None
                        }
                    };

                    let Some((seat, mut sp, sd, parent)) = seat_alloc else {
                        return Ok(None);
                    };

                    let mut person = RailHuman::new();
                    person.frame_model = Some(mdl);
                    person.wagon_index = wagon_index;
                    person.seat_index = seat as i32;
                    let r_sit2 = self.railway_rnd_raw()?;
                    person.should_keep_sitting = rnd_mod(r_sit2, 5) + 3;
                    person.state = RH_SITTING;

                    sp[0] = if sp[0] < 0.0 { -0.5 } else { 0.5 };
                    sp[1] = hit_y;
                    self.arena
                        .link_frame(mdl, Some(parent), 0)
                        .map_err(|error| format!("C_railway passenger LinkTo: {error:?}"))?;
                    self.arena
                        .set_frame_position(mdl, sp)
                        .map_err(|error| format!("C_railway passenger SetPos: {error:?}"))?;
                    self.arena
                        .set_frame_direction(mdl, sd, 0.0)
                        .map_err(|error| format!("C_railway passenger SetDir: {error:?}"))?;
                    self.arena
                        .update_frame(mdl)
                        .map_err(|error| format!("C_railway passenger Update: {error:?}"))?;
                    self.railway_hide_target_children(mdl)?;

                    person.anim_container = Some(init_model_machine(Some(mdl.0)));
                    person.animation_number = -1;
                    if person.is_woman(&self.arena)? {
                        let r_w = self.railway_rnd_raw()?;
                        person.new_animation_number = RANIM_ZEN_SALSEZ + rnd_mod(r_w, 2);
                    } else {
                        person.new_animation_number = RANIM_SED;
                    }
                    let mut anim_backend = SessionRailHumanAnimBackend {
                        model: ModelKey(mdl),
                        arena: &mut self.arena,
                        caches: &mut self.caches,
                        cache_memory: &mut self.cache_memory,
                        installation: &self.installation,
                        ls3df_loading_anim: &mut self.ls3df_loading_anim,
                        host_message_pump: &mut self.host_message_pump,
                        animation_tracks: &mut self.animation_tracks,
                    };
                    let _ = person.set_anim(500, &mut anim_backend);
                    Ok(Some(person))
                })();

                match setup_passenger {
                    Ok(Some(person)) => {
                        if let Some(rt) = self
                            .loader
                            .as_mut()
                            .ok_or("C_railway: no loaded mission actors")?
                            .content
                            .actors
                            .world
                            .railway_mut(actor)
                            .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                            .runtime_mut()
                        {
                            rt.persons.push(person);
                        }
                    }
                    Ok(None) => {
                        self.arena.release(mdl).map_err(|error| {
                            format!("C_railway passenger release skipped/unseated model: {error:?}")
                        })?;
                    }
                    Err(error) => {
                        let _ = self.arena.link_frame(mdl, None, 0);
                        let _ = self.arena.release(mdl);
                        return Err(error);
                    }
                }
            }
        }

        // 11. Semaphore discovery along the rail loop (`C_railway.cpp:2421-2500`).
        self.railway_discover_semaphores(actor)?;

        // 12. Bound volume, global registration, and static rain_dummy (`C_railway.cpp:2501-2504`).
        let final_bound = self
            .arena
            .hr_bound_volume(actor_frame)
            .unwrap_or(MeshBoundVolume::CONSTRUCTOR);
        let rlw_state = {
            let rt = self
                .loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .railway_mut(actor)
                .map_err(|error| format!("C_railway::GameInit railway_mut: {error:?}"))?
                .runtime_mut()
                .ok_or("C_railway::GameInit: missing runtime")?;
            rt.bound = final_bound;
            rt.rlw_state
        };

        self.railway_globals.rlws.push(actor);

        // Native overwrites static `rain_dummy` on every railway without
        // releasing the prior dummy. On the host, remove from weather and
        // release the previous dummy first so zero frames/weather refs leak.
        let mut rain_dummies_overwritten = 0usize;
        if let Some(prev_dummy) = self.railway_globals.rain_dummy.take() {
            let _ = self.arena.link_frame(prev_dummy, None, 0);
            let _ = self.arena.weather_del_dummy(scene, prev_dummy);
            self.arena.release(prev_dummy).map_err(|error| {
                format!("C_railway::GameInit release overwritten rain_dummy: {error:?}")
            })?;
            rain_dummies_overwritten = 1;
        }
        let rain_dummy = self
            .driver
            .create_dummy_frame(&mut self.arena, &self.resources, scene)
            .map_err(|error| {
                format!("C_railway::GameInit CreateFrame(FRAME_DUMMY rain_dummy): {error:?}")
            })?;
        self.railway_globals.rain_dummy = Some(rain_dummy);

        Ok(RailwayGameInitSessionReport {
            actor,
            wagon_count: num_wagons,
            seat_rows,
            door_frames,
            window_frames,
            dyn_colls_inserted,
            using_objects_added,
            placed_on_web,
            rlw_state,
            rain_dummies_overwritten,
        })
    }

    /// GAME `0x48cfa0` `C_railway::GameDone` over this session's owners,
    /// releasing every frame, sound, dynamic collision, using-object, radar
    /// row, light, passenger model, and static rain dummy cleanly with zero
    /// leaks.
    pub fn railway_game_done_in_session(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let Some(mut rt) = self
            .loader
            .as_mut()
            .ok_or("C_railway::GameDone: no loaded mission actors")?
            .content
            .actors
            .world
            .railway_mut(actor)
            .map_err(|error| format!("C_railway::GameDone: {error:?}"))?
            .runtime_mut()
            .map(core::mem::take)
        else {
            return Ok(());
        };
        // Clear `runtime` on the actor immediately so re-entrant lookups never
        // see half-torn-down state.
        self.loader
            .as_mut()
            .ok_or("C_railway: no loaded mission actors")?
            .content
            .actors
            .world
            .railway_mut(actor)
            .map_err(|error| format!("C_railway::GameDone: {error:?}"))?
            .set_runtime(None);

        let scene = self.scene().ok().flatten();

        let teardown = (|| -> Result<(), String> {
            // 1. Sounds (`sounds[0..3]` and `extra_sound`).
            for slot in 0..rt.sounds.len() {
                if let Some(sound) = rt.sounds[slot].take() {
                    let _ = self.arena.link_frame(sound.frame(), None, 0);
                    let _ = self.railway_set_sound_on(sound, false);
                    if let Err(error) = self.arena.release(sound.frame()) {
                        rt.sounds[slot] = Some(sound);
                        return Err(format!("C_railway::GameDone sound Release: {error:?}"));
                    }
                }
            }
            if let Some(extra) = rt.extra_sound.take() {
                let _ = self.arena.link_frame(extra, None, 0);
                let _ = self.arena.set_frame_on(extra, 0);
                if let Err(error) = self.arena.release(extra) {
                    rt.extra_sound = Some(extra);
                    return Err(format!(
                        "C_railway::GameDone extra_sound Release: {error:?}"
                    ));
                }
            }

            // 2. Glass restore (`C_railway.cpp:2532`).
            {
                let mut glass_backend = SessionRailGlassBackend {
                    arena: &mut self.arena,
                    installation: &self.installation,
                };
                rt.glass.game_done(&mut glass_backend)?;
            }

            // 3. Night-mission lights (`C_railway.cpp:2533-2538`).
            let primary_sector = scene.and_then(|s| self.arena.scene_primary_sector(s).ok());
            while let Some(rl) = rt.lights.pop() {
                if let Some(sector) = primary_sector {
                    let _ = self.arena.sector_delete_light(sector, rl.frame);
                }
                let _ = self.arena.link_frame(rl.frame, None, 0);
                if let Err(error) = self.arena.release(rl.frame) {
                    rt.lights.push(rl);
                    return Err(format!("C_railway::GameDone light Release: {error:?}"));
                }
            }

            // 4. Passenger & driver models and collisions (`C_railway.cpp:2578-2592`).
            if let Some(model) = rt.driver.frame_model.take() {
                if let Err(error) = self.railway_release_human_model(model) {
                    rt.driver.frame_model = Some(model);
                    return Err(error);
                }
            }
            rt.driver
                .done(&mut self.collision)
                .map_err(|error| format!("C_railway::GameDone driver.Done: {error:?}"))?;
            rt.driver_in_persons = false;

            while let Some(mut person) = rt.persons.pop() {
                if let Some(model) = person.frame_model.take() {
                    if let Err(error) = self.railway_release_human_model(model) {
                        person.frame_model = Some(model);
                        rt.persons.push(person);
                        return Err(error);
                    }
                }
                if let Err(error) = person.done(&mut self.collision) {
                    rt.persons.push(person);
                    return Err(format!("C_railway::GameDone person.Done: {error:?}"));
                }
            }
            while let Some(mut pcoll) = rt.person_colls.pop() {
                if let Err(error) = self.collision.dyn_erase(&mut pcoll) {
                    rt.person_colls.push(pcoll);
                    return Err(format!(
                        "C_railway::GameDone person_coll DynErase: {error:?}"
                    ));
                }
            }

            // 5. Dynamic collisions & radar objects (`C_railway.cpp:2562-2577`).
            while let Some(mut coll) = rt.colls.pop() {
                if let Err(error) = self.collision.dyn_erase(&mut coll) {
                    rt.colls.push(coll);
                    return Err(format!("C_railway::GameDone coll DynErase: {error:?}"));
                }
                if !rt.metro {
                    if let Some(indicators) = self.indicators.as_mut() {
                        indicators.radar_remove_object(coll.key());
                    }
                }
            }
            while let Some(mut dcoll) = rt.dummy_colls.pop() {
                if let Err(error) = self.collision.dyn_erase(&mut dcoll.coll) {
                    rt.dummy_colls.push(dcoll);
                    return Err(format!(
                        "C_railway::GameDone dummy_coll DynErase: {error:?}"
                    ));
                }
            }
            rt.dyn_colls.clear();

            // 6. Using-objects, entries, seats, doors (`C_railway.cpp:2598-2601`).
            rt.remove_outer_entries(actor, &mut self.using_object)?;
            rt.remove_inner_entries(actor, &mut self.using_object)?;
            rt.destroy_entries();
            rt.seats.destroy();
            rt.entries.destroy();
            rt.doors.destroy();

            // 7. Wagon frames (`C_railway.cpp:2542-2560`): clear actor slot, unlink, release.
            while let Some(slot) = rt.wagon_frames.pop() {
                if let Some(wf) = slot {
                    let release_wagon = (|| -> Result<(), String> {
                        if let Some(record) = get_frame_actor(&self.arena, wf)? {
                            self.arena
                                .set_actor_data_record(record, None)
                                .map_err(|error| {
                                    format!("C_railway::GameDone wagon *p = NULL: {error:?}")
                                })?;
                            set_frame_actor(&mut self.arena, wf, Some(record))?;
                        }
                        let _ = self.arena.link_frame(wf, None, 0);
                        self.arena.release(wf).map_err(|error| {
                            format!("C_railway::GameDone wagon Release: {error:?}")
                        })
                    })();
                    if let Err(error) = release_wagon {
                        rt.wagon_frames.push(Some(wf));
                        return Err(error);
                    }
                }
            }

            // 8. Base `C_actor::GameDone` (`C_railway.cpp:2561`).
            self.loader
                .as_mut()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world
                .base_game_done(&mut self.arena, actor)?;

            // 9. Remove from global railway list; on last railway, clean up static
            // `rain_dummy` (removing from weather BEFORE releasing!) and globals.
            self.railway_globals.rlws.retain(|&id| id != actor);
            if self.railway_globals.rlws.is_empty() {
                self.railway_release_rain_dummy(scene)?;
                self.railway_globals.clear_mission_statics();
            }
            Ok(())
        })();
        if let Err(error) = teardown {
            if let Some(loader) = self.loader.as_mut() {
                if let Ok(rlw) = loader.content.actors.world.railway_mut(actor) {
                    rlw.set_runtime(Some(rt));
                }
            }
            return Err(error);
        }
        Ok(())
    }

    /// Host disposal helper: runs `railway_game_done_in_session` on every
    /// initialized `C_railway` actor and clears `self.railway_globals` so zero
    /// frames, sounds, dynamic collisions, using-objects, weather dummies, or
    /// radar items leak on terminal session disposal.
    pub(crate) fn release_railways_host(&mut self) -> Result<(), String> {
        let actors: Vec<ActorReferenceId> = match self.loader.as_ref() {
            Some(loader) => {
                let world = &loader.content.actors.world;
                world
                    .owned_actor_references()
                    .filter(|&actor| {
                        world
                            .inspect_railway(actor)
                            .and_then(|r| r.runtime())
                            .is_some()
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        for actor in actors {
            self.railway_game_done_in_session(actor)?;
        }
        let scene = self.scene().ok().flatten();
        self.railway_release_rain_dummy(scene)?;
        self.railway_globals.clear_mission_statics();
        Ok(())
    }

    fn railway_release_rain_dummy(&mut self, scene: Option<SceneKey>) -> Result<(), String> {
        if let Some(dummy) = self.railway_globals.rain_dummy.take() {
            let _ = self.arena.link_frame(dummy, None, 0);
            if let Some(scene) = scene {
                let _ = self.arena.weather_del_dummy(scene, dummy);
            }
            if let Err(error) = self.arena.release(dummy) {
                self.railway_globals.rain_dummy = Some(dummy);
                return Err(format!("C_railway rain_dummy Release: {error:?}"));
            }
        }
        Ok(())
    }

    fn railway_release_human_model(&mut self, model: FrameKey) -> Result<(), String> {
        if self
            .arena
            .state(model)
            .is_ok_and(|st| st.kind == FrameKind::Model)
        {
            let mkey = ModelKey(model);
            let _ = self.arena.stop_original_model_animation(mkey, 0);
            let _ = self.arena.stop_original_model_animation(mkey, 1);
        }
        let _ = self.arena.link_frame(model, None, 0);
        self.arena
            .release(model)
            .map_err(|error| format!("C_railway human model Release: {error:?}"))?;
        Ok(())
    }

    fn railway_hide_target_children(&mut self, root: FrameKey) -> Result<(), String> {
        for name in [b"targetE".as_slice(), b"targetN".as_slice()] {
            if let Some(target) = find_child_frame(
                &self.arena,
                root,
                Some(name),
                ENUMF_TARGET,
                MAX_LOOKUP_VISITS,
            )
            .map_err(|error| {
                format!(
                    "C_railway FindChildFrame({}): {error:?}",
                    String::from_utf8_lossy(name)
                )
            })? {
                self.arena
                    .set_frame_on(target, 0)
                    .map_err(|error| format!("C_railway target SetOn(0): {error:?}"))?;
            }
        }
        Ok(())
    }

    fn railway_collect_nearby_generator_models(&self, pos: [f32; 3]) -> Vec<Vec<u8>> {
        let Some(loader) = self.loader.as_ref() else {
            return Vec::new();
        };
        let world = &loader.content.actors.world;
        let mut selected: Option<ActorReferenceId> = None;
        for actor in world.source(ActorSource::Primary).iter().flatten().copied() {
            let Ok(st) = world.state(actor) else {
                continue;
            };
            if st.vtable != ActorVtable::TrafficGenerator {
                continue;
            }
            if vector_length(vec_sub(st.pos(), pos)) < 1_000_000.0 {
                selected = Some(actor);
            }
        }
        let Some(gen_actor) = selected else {
            return Vec::new();
        };
        let Ok(tg) = world.traffic_generator(gen_actor) else {
            return Vec::new();
        };
        let Some(records) = tg.records() else {
            return Vec::new();
        };
        records
            .records()
            .iter()
            .filter_map(extract_traffic_generator_model_name)
            .collect()
    }

    fn railway_discover_semaphores(&mut self, actor: ActorReferenceId) -> Result<(), String> {
        let start_idx = {
            let world = &self
                .loader
                .as_ref()
                .ok_or("C_railway: no loaded mission actors")?
                .content
                .actors
                .world;
            let Some(rt) = world.railway(actor).ok().and_then(|r| r.runtime()) else {
                return Ok(());
            };
            let Some(&first) = rt.back_nodes.first() else {
                return Ok(());
            };
            first as usize
        };
        let Some(start_flags) = self.navigation.node_flags(start_idx) else {
            return Ok(());
        };
        if start_flags & WEBF_SEMA_SEARCHED != 0 {
            return Ok(());
        }
        let Some(roads) = self.roads.network() else {
            return Ok(());
        };

        // Snapshot rail-loop discovery data from immutable `web_path()` + `roads`
        // before mutating node flags via `self.navigation.or_node_flags(...)`.
        let mut nodes_to_mark_searched: Vec<usize> = Vec::new();
        let mut semaphore_hits: Vec<RailSemaphore> = Vec::new();
        {
            let Some(web) = self.navigation.web_path() else {
                return Ok(());
            };
            let Some(start_node) = web.node(start_idx) else {
                return Ok(());
            };
            let start_pos = start_node.pos();
            let start_num_conns = usize::from(start_node.connection_count());
            let node_cap = usize::try_from(web.node_count()).unwrap_or(0).max(1);

            for (crossing_idx, crossing) in roads.nodes.iter().enumerate() {
                if !crossing.semaphore() {
                    continue;
                }
                let crossing_pos = crossing.position();
                for lane in 0..ROAD_LANES {
                    let cn = crossing.lane_flag(lane);
                    if cn == ROAD_INVALID_NODE {
                        continue;
                    }
                    let link_idx = usize::from(cn & !ROAD_ZONE_BIT);
                    let Some(road_link) = roads.links.get(link_idx) else {
                        continue;
                    };
                    let rn_pos = road_link.position();

                    nodes_to_mark_searched.push(start_idx);
                    let mut best_idx = start_idx;
                    let mut best_len = vector_length(vec_sub(rn_pos, start_pos));

                    let mut cur_idx: Option<usize> = None;
                    for j in 0..start_num_conns {
                        if let Some(conn) = start_node.connection(j) {
                            if conn.flags() & WEBF_ONEWAY == 0 {
                                cur_idx = Some(usize::from(conn.node_index));
                                break;
                            }
                        }
                    }

                    let mut steps = 0usize;
                    while let Some(ci) = cur_idx {
                        if ci == start_idx || steps >= node_cap {
                            break;
                        }
                        steps += 1;
                        nodes_to_mark_searched.push(ci);
                        let Some(cur_node) = web.node(ci) else {
                            break;
                        };
                        let len = vector_length(vec_sub(rn_pos, cur_node.pos()));
                        if best_len > len {
                            best_len = len;
                            best_idx = ci;
                        }
                        // Exact PC loop bound: uses `start_num_conns` capped to `cur_node`'s connections.
                        let limit = start_num_conns.min(usize::from(cur_node.connection_count()));
                        let mut next_idx = None;
                        for j in 0..limit {
                            if let Some(conn) = cur_node.connection(j) {
                                if conn.flags() & WEBF_ONEWAY == 0 {
                                    next_idx = Some(usize::from(conn.node_index));
                                    break;
                                }
                            }
                        }
                        cur_idx = next_idx;
                    }

                    let Some(best_node) = web.node(best_idx) else {
                        continue;
                    };
                    let mut prev_pos: Option<[f32; 3]> = None;
                    for j in 0..usize::from(best_node.connection_count()) {
                        if let Some(conn) = best_node.connection(j) {
                            if conn.flags() & WEBF_ONEWAY != 0 {
                                if let Some(prev_node) = web.node(usize::from(conn.node_index)) {
                                    prev_pos = Some(prev_node.pos());
                                }
                                break;
                            }
                        }
                    }
                    if let Some(prev_pos) = prev_pos {
                        let along = vec_sub(best_node.pos(), prev_pos);
                        let across = vec_sub(crossing_pos, rn_pos);
                        let angle = vec_angle_to(across, along);
                        if best_len < 6.0 && angle > -0.5 && angle < 0.5 {
                            semaphore_hits.push(RailSemaphore {
                                crossing_index: crossing_idx,
                                node_index: best_idx,
                            });
                        }
                    }
                }
            }
        }

        for idx in nodes_to_mark_searched {
            self.navigation
                .or_node_flags(idx, u32::from(WEBF_SEMA_SEARCHED))?;
        }
        for sema in semaphore_hits {
            self.navigation
                .or_node_flags(sema.node_index, u32::from(WEBF_SEMAPHORE))?;
            self.railway_globals.semaphores.push(sema);
        }
        Ok(())
    }

    fn railway_rnd_raw(&mut self) -> Result<u32, String> {
        self.game_inline
            .random_source()
            .next_raw()
            .ok_or_else(|| "C_railway::GameInit: CRT random stream is gone".to_string())
    }

    fn railway_rnd_unit(&mut self) -> Result<f32, String> {
        let raw = self.railway_rnd_raw()?;
        Ok(rnd_unit(raw))
    }

    fn railway_pop_buffered_sound(
        &mut self,
        actor: ActorReferenceId,
        number: i32,
    ) -> Option<SoundKey> {
        for idx in (0..self.actor_sound_buffer.len()).rev() {
            if self.actor_sound_buffer[idx].actor == actor
                && self.actor_sound_buffer[idx].number == number
            {
                return Some(self.actor_sound_buffer.swap_remove(idx).sound);
            }
        }
        None
    }

    fn railway_set_sound_on(&mut self, sound: SoundKey, on: bool) -> Result<(), String> {
        self.arena
            .set_frame_on(sound.frame(), u32::from(on))
            .map_err(|error| format!("C_railway sound SetOn({on}): {error:?}"))?;
        if let Ok(backend) = self.arena.host_sound_backend() {
            let audio = backend.audio.clone();
            let id = self
                .arena
                .sound(sound)
                .map_err(|error| format!("C_railway sound frame: {error:?}"))?
                .audio_id()
                .clone();
            audio
                .set_sound_enabled(&id, on)
                .map_err(|error| format!("C_railway I3D_sound::SetOn({on}): {error}"))?;
        }
        Ok(())
    }

    fn railway_set_sound_loop(&mut self, sound: SoundKey, looping: bool) -> Result<(), String> {
        if let Ok(backend) = self.arena.host_sound_backend() {
            let audio = backend.audio.clone();
            let id = self
                .arena
                .sound(sound)
                .map_err(|error| format!("C_railway sound frame: {error:?}"))?
                .audio_id()
                .clone();
            audio
                .set_sound_looping(&id, looping)
                .map_err(|error| format!("C_railway I3D_sound::SetLoop({looping}): {error}"))?;
        }
        Ok(())
    }

    /// Apply a damage hit to one enumerated `C_railway` window, transitioning
    /// `RWINDOW_WHOLE -> RWINDOW_CRACKED -> RWINDOW_BROKEN` through
    /// `SessionRailGlassBackend`.
    pub fn hit_railway_window_in_session(
        &mut self,
        actor: ActorReferenceId,
        window_index: usize,
    ) -> Result<i32, String> {
        let rt = self
            .loader
            .as_mut()
            .ok_or("C_railway::HitWindow: no loaded mission actors")?
            .content
            .actors
            .world
            .railway_mut(actor)
            .map_err(|error| format!("C_railway::HitWindow: {error:?}"))?
            .runtime_mut()
            .ok_or("C_railway::HitWindow: railway not initialized")?;
        let glass_mat = rt.glass.glass_material;
        let window =
            rt.glass.windows.get_mut(window_index).ok_or_else(|| {
                format!("C_railway::HitWindow: window {window_index} out of range")
            })?;
        let mut glass_backend = SessionRailGlassBackend {
            arena: &mut self.arena,
            installation: &self.installation,
        };
        glass_backend.hit_window(window, glass_mat)
    }

    fn railway_update_sound(&mut self, sound: SoundKey) -> Result<(), String> {
        self.arena
            .update_frame(sound.frame())
            .map_err(|error| format!("C_railway sound Update(frame): {error:?}"))?;
        if let Ok(backend) = self.arena.host_sound_backend() {
            let audio = backend.audio.clone();
            let id = self
                .arena
                .sound(sound)
                .map_err(|error| format!("C_railway sound frame: {error:?}"))?
                .audio_id()
                .clone();
            audio
                .update_sound(&id)
                .map_err(|error| format!("C_railway I3D_sound::Update(audio): {error}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::game_tick::tests::four_ds_with_material;
    use super::super::MissionOwnedCounts;
    use super::*;
    use crate::game_camera_projection::GameCameraProjection;
    use crate::host_scene_adapters::InspectionScreen;
    use crate::indicators::{IndicatorsState, TimerClock};
    use crate::load_scene_callback::{LoadingScreenDevice, LoadingScreenFrame};
    use crate::mission_open_order::{OpenAttempt, OpenResult};
    use crate::model_loading::ModelError;
    use crate::native_precision::Pc24PrecisionState;
    use crate::scene_projection::SceneRenderBackend;

    struct RailTestFixture(std::path::PathBuf);

    impl RailTestFixture {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "lhr-rail-glass-{tag}-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir_all(path.join("missions/mise01")).unwrap();
            std::fs::create_dir_all(path.join("Models")).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let full = self.0.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(full, bytes).unwrap();
        }
    }

    impl Drop for RailTestFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct RailDummyDevice;

    impl SceneRenderBackend for RailDummyDevice {
        fn render_scene(
            &mut self,
            _arena: &ModelArena,
            _scene: SceneKey,
        ) -> Result<u32, ModelError> {
            Ok(0)
        }
    }

    impl LoadingScreenDevice for RailDummyDevice {
        fn set_alpha_blend_state(&mut self) -> Result<(), String> {
            Ok(())
        }

        fn present_loading_screen(&mut self, _frame: LoadingScreenFrame<'_>) -> Result<(), String> {
            Ok(())
        }
    }

    fn make_test_bmp(value: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 58];
        bytes[..2].copy_from_slice(b"BM");
        bytes[2..6].copy_from_slice(&58u32.to_le_bytes());
        bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bytes[18..22].copy_from_slice(&1u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&1u32.to_le_bytes());
        bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        bytes[54..57].fill(value);
        bytes
    }

    fn minimal_scene2() -> Vec<u8> {
        fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
            [
                kind.to_le_bytes().as_slice(),
                &u32::try_from(payload.len() + 6).unwrap().to_le_bytes(),
                payload,
            ]
            .concat()
        }
        chunk(0x4c53, &chunk(1, &[5, 0, 1, 0]))
    }

    fn empty_four_ds() -> Vec<u8> {
        let mut bytes = b"4DS\0".to_vec();
        bytes.extend(29u16.to_le_bytes());
        bytes.extend([0u8; 8]);
        bytes.extend(0u16.to_le_bytes());
        bytes.extend(0u16.to_le_bytes());
        bytes.push(0);
        bytes
    }

    fn rail_glass_frame_bytes(
        pos: [f32; 3],
        name: &[u8],
        prop: &[u8],
        instance_id: u16,
    ) -> Vec<u8> {
        let mut b = vec![1u8, 0u8, 0u8, 0u8]; // kind=1 (Mesh), visual=0 (Plain)
        b.extend(0u16.to_le_bytes()); // parent = root
        for v in [pos[0], pos[1], pos[2], 1.0f32, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            b.extend(v.to_le_bytes());
        }
        b.push(0x11); // visible/on
        b.push(u8::try_from(name.len()).unwrap());
        b.extend(name);
        b.push(u8::try_from(prop.len()).unwrap());
        b.extend(prop);
        b.extend(instance_id.to_le_bytes());
        if instance_id == 0 {
            b.push(1); // 1 LOD
            b.extend(0.0f32.to_le_bytes());
            let verts = [[-0.4f32, 0.0, 0.0], [0.4, 0.0, 0.0], [0.0, 0.5, 0.0]];
            b.extend(3u16.to_le_bytes());
            for v in verts {
                for c in [v[0], v[1], v[2], 0.0, 0.0, 1.0, 0.0, 0.0] {
                    b.extend(c.to_le_bytes());
                }
            }
            b.push(1); // 1 face group
            b.extend(1u16.to_le_bytes()); // 1 triangle
            for idx in [0u16, 1, 2] {
                b.extend(idx.to_le_bytes());
            }
            b.extend(1u16.to_le_bytes()); // 1-based material index 1
        }
        b
    }

    fn open_rail_test_session(fixture: &RailTestFixture) -> (MissionLoadSession, SceneKey) {
        fixture.write("tables/version.txt", b"en");
        let mut language = vec![0; 56 + 256 * 2];
        language[..4].copy_from_slice(b"Lang");
        language[4..6].copy_from_slice(b"en");
        fixture.write("tables/lang_en.def", &language);
        fixture.write("missions/mise01/scene.4ds", &empty_four_ds());
        fixture.write("missions/mise01/scene2.bin", &minimal_scene2());
        let installation = lhr_assets::Installation::open(&fixture.0).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        session
            .install_indicators(IndicatorsState::constructed(TimerClock {
                hour: 9,
                minute: 0,
                second: 0,
            }))
            .unwrap();
        session.select_loading_menu_startup_language().unwrap();
        session.create_loading_indicator_assets().unwrap();
        let mut screen = InspectionScreen {
            size: [800, 600],
            viewport: [0, 0, 800, 600],
        };
        assert_eq!(
            session.open_source_in_order(
                &mut OpenAttempt::default(),
                "mise01",
                false,
                &[b"Models"],
                GameCameraProjection {
                    global_mode: 0,
                    screen_flag_46f4: false,
                },
                &mut screen,
                &mut RailDummyDevice,
            ),
            Ok(OpenResult::Opened)
        );
        let scene = session.scene().unwrap().unwrap();
        (session, scene)
    }

    fn window_lod0_mesh_and_mat(
        session: &MissionLoadSession,
        frame: FrameKey,
    ) -> (
        crate::visual_resources::MeshObjectKey,
        crate::visual_resources::MaterialKey,
    ) {
        let object = session
            .arena
            .frame_object_resources(frame)
            .unwrap()
            .unwrap();
        let res = session.arena.loaded_visual_resources().unwrap();
        let mesh = res.object_mesh(object).unwrap().unwrap();
        let level = res.deform_mesh_lod(mesh, 0, 0).unwrap().unwrap();
        let group = res.deform_lod_face_group(level, 0).unwrap().unwrap();
        let mat = res.deform_face_group_material(group).unwrap().unwrap();
        (mesh, mat)
    }

    #[test]
    fn m67_rail_glass_backend_transitions_whole_cracked_broken_and_restores_zero_leaks() {
        let fixture = RailTestFixture::new("m67-rwindow-cracked");
        let tram_4ds = four_ds_with_material(&[
            rail_glass_frame_bytes([-1.0, 1.5, 0.0], b"TRAM_WIN0", b"[DEFORM GLASS]", 0),
            // Frame 2 instances Frame 1 (1-based index 1) to exercise shared-mesh isolation.
            rail_glass_frame_bytes([1.0, 1.5, 0.0], b"TRAM_WIN1", b"[DEFORM GLASS]", 1),
        ]);
        fixture.write("Models/TestTramGlass.4ds", &tram_4ds);
        fixture.write("maps/2ft19r.bmp", &make_test_bmp(220));
        fixture.write("maps/2ft19r+.bmp", &make_test_bmp(140));

        let (mut session, scene) = open_rail_test_session(&fixture);
        let sector = session.arena.scene_primary_sector(scene).unwrap().frame();
        let model = session.arena.create_model().unwrap();
        let _ = session
            .arena
            .open_original_static_model(model, &session.installation, "Models/TestTramGlass.i3d")
            .unwrap();
        session
            .arena
            .load_plain_visual_resources(model, &session.installation)
            .unwrap();
        let tram_frame = model.root();
        session
            .arena
            .link_frame(tram_frame, Some(sector), 0)
            .unwrap();
        session
            .arena
            .set_frame_position(tram_frame, [0.0, 0.0, 10.0])
            .unwrap();
        session
            .arena
            .set_frame_direction(tram_frame, [0.0, 0.0, 1.0], 0.0)
            .unwrap();
        session.arena.set_frame_on(tram_frame, 1).unwrap();
        session.arena.update_frame(tram_frame).unwrap();
        session.arena.scene_add_frame(scene, tram_frame).unwrap();
        session.arena.release(tram_frame).unwrap();

        let tram_actor = session
            .loader
            .as_mut()
            .unwrap()
            .content
            .create_mission_actor_for_test(8);
        {
            let world = &mut session.loader.as_mut().unwrap().content.actors.world;
            // Set num_wagons = 0 so this test checks the exact two enumerated tram windows.
            world
                .load_railway_data(tram_actor, &[0u8, 0, 0, 0, 0])
                .unwrap();
            let base = world.base_state_mut_for_test(tram_actor);
            base.frame = Some(session.arena.lookup_reference(tram_frame));
            base.set_pos([0.0, 0.0, 10.0]);
            base.set_dir([0.0, 0.0, 1.0]);
        }

        let report = session
            .railway_game_init_in_session(scene, tram_actor)
            .unwrap();
        assert_eq!(report.window_frames, 2);

        let (win0, win1, orig_mat_id, glass_mat_id) = {
            let rt = session
                .loader
                .as_ref()
                .unwrap()
                .content
                .actors
                .world
                .railway(tram_actor)
                .unwrap()
                .runtime()
                .unwrap();
            assert_eq!(rt.glass.windows.len(), 2);
            assert_eq!(rt.glass.windows[0].state, RWINDOW_WHOLE);
            assert_eq!(rt.glass.windows[1].state, RWINDOW_WHOLE);
            (
                rt.glass.windows[0].frame.unwrap(),
                rt.glass.windows[1].frame.unwrap(),
                rt.glass
                    .orig_material
                    .expect("first_window_material must resolve orig_material"),
                rt.glass
                    .glass_material
                    .expect("create_cracked_glass_material must allocate cracked glass material"),
            )
        };
        assert_ne!(orig_mat_id, glass_mat_id);

        let (orig_mesh0, orig_mat0) = window_lod0_mesh_and_mat(&session, win0);
        let (orig_mesh1, orig_mat1) = window_lod0_mesh_and_mat(&session, win1);
        assert_eq!(orig_mesh0, orig_mesh1);
        assert_eq!(orig_mat0.slot(), orig_mat_id.0);
        assert_eq!(orig_mat1, orig_mat0);
        {
            let res = session.arena.loaded_visual_resources().unwrap();
            let gm_key = res.lookup_material(glass_mat_id.0).unwrap();
            let gm = res
                .objects()
                .managed()
                .resources()
                .material(gm_key)
                .unwrap();
            assert!(gm.texture.is_some());
            assert_ne!(gm.flags & 0x4000_0000, 0);
        }

        // 1st hit: RWINDOW_WHOLE -> RWINDOW_CRACKED (frame ON, isolated cracked mesh, sibling intact).
        assert_eq!(
            session
                .hit_railway_window_in_session(tram_actor, 0)
                .unwrap(),
            RWINDOW_CRACKED
        );
        assert!(session.arena.graph.frame_is_on(win0).unwrap());
        let (cracked_mesh0, cracked_mat0) = window_lod0_mesh_and_mat(&session, win0);
        assert_ne!(cracked_mesh0, orig_mesh0);
        assert_eq!(cracked_mat0.slot(), glass_mat_id.0);
        assert_eq!(
            window_lod0_mesh_and_mat(&session, win1),
            (orig_mesh1, orig_mat1),
            "sibling tram window sharing original mesh must remain intact"
        );

        // 2nd hit: RWINDOW_CRACKED -> RWINDOW_BROKEN (frame hidden).
        assert_eq!(
            session
                .hit_railway_window_in_session(tram_actor, 0)
                .unwrap(),
            RWINDOW_BROKEN
        );
        assert!(!session.arena.graph.frame_is_on(win0).unwrap());
        assert_eq!(
            session
                .hit_railway_window_in_session(tram_actor, 0)
                .unwrap(),
            RWINDOW_BROKEN
        );

        // GameDone restores original mesh/material, re-enables window, and frees cracked texture.
        session.railway_game_done_in_session(tram_actor).unwrap();
        assert!(session.arena.graph.frame_is_on(win0).unwrap());
        assert_eq!(
            window_lod0_mesh_and_mat(&session, win0),
            (orig_mesh0, orig_mat0)
        );
        assert_eq!(
            session
                .arena
                .loaded_visual_resources()
                .unwrap()
                .backend()
                .live_textures(),
            0,
            "railway_game_done_in_session must release cracked glass texture with zero leaks"
        );

        session.discard_terminal().unwrap();
        assert_eq!(
            session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}
