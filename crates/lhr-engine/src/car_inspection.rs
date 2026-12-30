//! Unlit inspection of the same live arena initialized by C_car. View-aware
//! callers select actual owned LODs; legacy wrappers explicitly select LOD0.
//! Geometry comes from owned CPU buffers, including object-private LOD data.
//! Live source material decisions are explicit; lighting/envmaps/fog and full
//! original renderer parity remain outside this unlit presentation bridge.
use crate::presentation_material::{source_ccw_cull_front_face, SourceIndexOrder};
use crate::{
    frame_transform::{FrameKey, FrameKind},
    loaded_visual_resources::CpuTexturePixels,
    model_loading::ModelArena,
};
use lhr_render::{Mesh, Scene, Texture, Vertex};
use std::{
    collections::{btree_map, BTreeMap, BTreeSet},
    sync::{Arc, Weak},
};

pub const CAR_INSPECTION_MAX_BYTES: usize = 256 * 1024 * 1024;
pub const CAR_INSPECTION_MAX_DRAWS: usize = 4096;

/// Detected planar reflection plane extracted from an active `I3D_mirror` frame in GPU RH space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectedMirrorPlane {
    pub normal: [f32; 3],
    pub d: f32,
    pub center: [f32; 3],
    pub range: f32,
    pub is_horizontal: bool,
}

pub struct CarInspectionScene {
    pub scene: Scene,
    /// Canonical frame identity for each materialized GPU draw.
    pub draw_frames: Vec<FrameKey>,
    pub lighting: Vec<Option<lhr_render::MeshLighting>>,
    /// Per-draw world-space smooth vertex normals (`[nx, ny, -nz]` in GPU presentation space)
    /// parallel to `scene.meshes`. `None` for meshes without source vertex normals (e.g. baked
    /// lightmaps).
    pub draw_normals: Vec<Option<Vec<[f32; 3]>>>,
    /// Per-draw Fresnel environment reflection `(strength, rgb_tint)` parallel to `scene.meshes`.
    pub reflections: Vec<(f32, [f32; 3])>,
    /// Per-draw real `4DS env_texture` binding parallel to `scene.meshes`.
    pub env_maps: Vec<Option<lhr_render::MeshEnvMap>>,
    /// Per-draw planar reflector flag (`true` for `I3D_mirror` and water surfaces, `false` for cars/chrome).
    pub planar_reflectors: Vec<bool>,
    /// Per-draw `VISF_NO_FOG` (`0x8000`) fog exemption flag parallel to `scene.meshes`.
    pub no_fog_flags: Vec<bool>,
    /// Detected elevation (`Y` in PC/RH world space) of horizontal water surfaces in this snapshot.
    pub detected_water_plane_y: Option<f32>,
    /// Detected planar reflection plane from visible `I3D_mirror` frames in GPU RH space.
    pub detected_mirror_plane: Option<DetectedMirrorPlane>,
    /// Active visible native `FrameKind::Projector` frames extracted in GPU RH space.
    pub projectors: Vec<(lhr_render::SceneProjector, Option<Arc<lhr_render::Texture>>)>,
    pub visited_frames: usize,
    pub visible_meshes: usize,
    pub omitted_material_effects: usize,
    pub unsupported_alpha_masks: usize,
    pub budgeted_bytes: usize,
    pub lod_culled_meshes: usize,
}
fn charge(total: &mut usize, bytes: usize) -> Result<(), String> {
    *total = total
        .checked_add(bytes)
        .filter(|n| *n <= CAR_INSPECTION_MAX_BYTES)
        .ok_or("Car inspection exceeds the geometry/texture budget")?;
    Ok(())
}
fn word(bytes: &[u8], offset: usize) -> Result<f32, String> {
    let bytes = bytes
        .get(offset..offset.checked_add(4).ok_or("Vertex offset overflow")?)
        .ok_or("Incomplete CPU vertex")?;
    let value = f32::from_bits(u32::from_le_bytes(bytes.try_into().unwrap()));
    value
        .is_finite()
        .then_some(value)
        .ok_or_else(|| "Nonfinite CPU vertex".into())
}
struct InspectionAlpha<'a> {
    mask: Option<&'a lhr_assets::Texture>,
    keyed: bool,
    omitted: bool,
}
impl<'a> InspectionAlpha<'a> {
    fn select(
        color: Option<&lhr_assets::Texture>,
        mask: Option<&'a lhr_assets::Texture>,
        keyed: bool,
    ) -> Result<Self, String> {
        let Some(mask) = mask else {
            return Ok(Self {
                mask: None,
                keyed,
                omitted: false,
            });
        };
        let color = color.ok_or("Car alpha image has no base image")?;
        let size = (color.width as usize)
            .checked_mul(color.height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("Car alpha image extent overflow")?;
        if (mask.width, mask.height) != (color.width, color.height) || mask.rgba.len() != size {
            return Err("Car alpha image extent is unavailable".into());
        }
        let gray = mask
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2]);
        // Unknown mask-channel semantics are an omitted presentation effect,
        // independent of whether the reconstructed car initialized correctly.
        Ok(Self {
            mask: gray.then_some(mask),
            keyed: false,
            omitted: !gray,
        })
    }
    fn alpha(&self, index: usize, color: &[u8; 4]) -> u8 {
        self.mask.map_or_else(
            || if self.keyed { color[3] } else { 255 },
            |mask| mask.rgba[index * 4],
        )
    }
}
/// An image is independent of the live material's tint, opacity and fade.
/// Those are evaluated for every draw, even when its pixels are unchanged.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ImageKey {
    source: Option<usize>,
    repeat: [bool; 2],
    lit: bool,
    keyed: bool,
}
#[derive(Clone)]
struct InspectionImage {
    // Reserve the allocation identity in ImageKey without retaining decoded
    // data. A reload or a copy-on-write mutation cannot reuse the address.
    _source: Option<Weak<CpuTexturePixels>>,
    texture: Arc<Texture>,
    omitted_mask: bool,
}
/// Only the last snapshot's admitted images stay resident between calls.
#[derive(Default)]
pub(crate) struct InspectionImages(BTreeMap<ImageKey, InspectionImage>);
impl std::fmt::Debug for InspectionImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("InspectionImages")
            .field(&self.0.len())
            .finish()
    }
}
type ImageSlot<'a> = btree_map::VacantEntry<'a, ImageKey, InspectionImage>;
enum SelectedImage<'a> {
    Current(&'a InspectionImage),
    Previous(ImageSlot<'a>, &'a InspectionImage),
    New {
        slot: ImageSlot<'a>,
        pixels: Option<&'a Arc<CpuTexturePixels>>,
        alpha: InspectionAlpha<'a>,
    },
}
impl SelectedImage<'_> {
    fn omitted_mask(&self) -> bool {
        match self {
            Self::Current(image) | Self::Previous(_, image) => image.omitted_mask,
            Self::New { alpha, .. } => alpha.omitted,
        }
    }

    /// Each distinct image counts against this snapshot's budget exactly
    /// once, whether its storage came from this frame or the previous one.
    fn admit(self, bytes: &mut usize) -> Result<Arc<Texture>, String> {
        let image: &InspectionImage = match self {
            Self::Current(image) => image,
            Self::Previous(slot, image) => {
                charge(bytes, image.texture.rgba.len())?;
                slot.insert(image.clone())
            }
            Self::New {
                slot,
                pixels,
                alpha,
            } => {
                let (width, height, source) = match pixels {
                    Some(pixels) => {
                        let color = &pixels.color;
                        (color.width, color.height, color.rgba.as_slice())
                    }
                    None => (1, 1, &[255, 255, 255, 255][..]),
                };
                let size = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|n| n.checked_mul(4))
                    .ok_or("Car texture size overflow")?;
                if source.len() != size || width == 0 || height == 0 {
                    return Err("Car CPU texture is incomplete".into());
                }
                charge(bytes, size)?;
                let mut rgba = Vec::new();
                rgba.try_reserve_exact(size)
                    .map_err(|_| "Car texture allocation unavailable")?;
                rgba.extend_from_slice(source);
                let key = *slot.key();
                if !key.lit && !alpha.keyed {
                    for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        pixel[3] = alpha.alpha(index, pixel);
                    }
                }
                slot.insert(InspectionImage {
                    _source: pixels.map(Arc::downgrade),
                    texture: Arc::new(Texture {
                        width,
                        height,
                        rgba,
                        repeat: key.repeat,
                    }),
                    omitted_mask: alpha.omitted,
                })
            }
        };
        Ok(Arc::clone(&image.texture))
    }
}
impl InspectionImages {
    /// Keep an existing `Arc<Texture>` entry alive from `previous` into `self`
    /// without allocating or scanning pixels, so cache-missing sibling draws
    /// sharing the same texture continue deduplicating GPU texture uploads.
    fn touch_previous(
        &mut self,
        previous: &Self,
        pixels: Option<&Arc<CpuTexturePixels>>,
        flags: u32,
        lit: bool,
        keyed: bool,
    ) {
        let key = ImageKey {
            source: pixels.map(|source| Arc::as_ptr(source) as usize),
            repeat: [flags & 0x10000 == 0, flags & 0x20000 == 0],
            lit,
            keyed,
        };
        if let btree_map::Entry::Vacant(slot) = self.0.entry(key) {
            if let Some(image) = previous.0.get(&key) {
                slot.insert(image.clone());
            }
        }
    }

    /// Validate optional masks at the original point before material policy.
    /// Rescanning a mask is unnecessary for the same immutable generation.
    fn select<'a>(
        &'a mut self,
        previous: &'a Self,
        pixels: Option<&'a Arc<CpuTexturePixels>>,
        flags: u32,
        lit: bool,
        keyed: bool,
    ) -> Result<SelectedImage<'a>, String> {
        let key = ImageKey {
            source: pixels.map(|source| Arc::as_ptr(source) as usize),
            repeat: [flags & 0x10000 == 0, flags & 0x20000 == 0],
            lit,
            keyed,
        };
        match self.0.entry(key) {
            btree_map::Entry::Occupied(entry) => Ok(SelectedImage::Current(entry.into_mut())),
            btree_map::Entry::Vacant(slot) => match previous.0.get(&key) {
                Some(image) => Ok(SelectedImage::Previous(slot, image)),
                None => Ok(SelectedImage::New {
                    slot,
                    pixels,
                    alpha: InspectionAlpha::select(
                        pixels.map(|source| &source.color),
                        pixels.and_then(|source| source.alpha.as_ref()),
                        keyed,
                    )?,
                }),
            },
        }
    }
}
/// Captures live buffer data and current world transforms without constructing
/// a second model graph. The original CPU owner must stay alive until capture
/// or presentation completes; this result owns only renderer upload data.
pub fn snapshot_car_arena(
    arena: &mut ModelArena,
    root: FrameKey,
) -> Result<CarInspectionScene, String> {
    if arena.state(root).map_err(|e| e.to_string())?.kind != FrameKind::Model {
        return Err("Car inspection requires its initialized model root".into());
    }
    let snapshot = snapshot_arena_tree(arena, root)?;
    if snapshot.scene.meshes.is_empty() {
        return Err("Initialized car has no supported visible CPU geometry".into());
    }
    Ok(snapshot)
}
/// Bootstrap the host camera from the actual PC hierarchy bounds. This
/// performs the same Z reflection as geometry intake, including min/max swap.
pub fn camera_from_arena_bounds(
    arena: &mut ModelArena,
    root: FrameKey,
) -> Result<lhr_render::Camera, String> {
    let bound = arena.hr_bound_volume_w(root).map_err(|e| e.to_string())?;
    lhr_render::Camera::fit_bounds(
        [bound.bbox[0][0], bound.bbox[0][1], -bound.bbox[1][2]],
        [bound.bbox[1][0], bound.bbox[1][1], -bound.bbox[0][2]],
    )
}

/// Camera-driven ordinary live LOD snapshot. A model whose meshes are all
/// source-distance-culled is a valid empty draw set, distinct from no CPU mesh.
pub fn snapshot_car_arena_with_view(
    arena: &mut ModelArena,
    root: FrameKey,
    view: crate::inspection_lod::InspectionLodView,
) -> Result<CarInspectionScene, String> {
    if arena.state(root).map_err(|e| e.to_string())?.kind != FrameKind::Model {
        return Err("Car inspection requires its initialized model root".into());
    }
    let snapshot = snapshot_arena_tree_with_view(arena, root, view)?;
    if snapshot.scene.meshes.is_empty() && snapshot.lod_culled_meshes == 0 {
        return Err("Initialized car has no admitted drawable CPU geometry".into());
    }
    Ok(snapshot)
}
pub fn snapshot_arena_tree_with_view(
    arena: &mut ModelArena,
    root: FrameKey,
    view: crate::inspection_lod::InspectionLodView,
) -> Result<CarInspectionScene, String> {
    snapshot_arena_tree_inner(arena, &[root], true, Some(view), None)
}

/// Snapshot the actual visible subtree, including sector-owned car effects.
/// Unlike car inspection, an empty visible tree is a valid presentation state.
/// This legacy diagnostic wrapper explicitly chooses LOD0. Main presentation
/// uses the view-aware entry point for selected buffers and source fade.
pub fn snapshot_arena_tree(
    arena: &mut ModelArena,
    root: FrameKey,
) -> Result<CarInspectionScene, String> {
    snapshot_arena_tree_inner(arena, &[root], true, None, None)
}
/// Materialize only the visual frames selected by canonical Scene visibility.
/// Descendants are not implicitly included; each input has already passed the
/// source sector, frustum and occlusion decisions.
pub fn snapshot_selected_frames_with_view(
    arena: &mut ModelArena,
    frames: &[FrameKey],
    view: crate::inspection_lod::InspectionLodView,
) -> Result<CarInspectionScene, String> {
    snapshot_arena_tree_inner(arena, frames, false, Some(view), None)
}
/// Canonical Scene presentation borrows its active Camera owner for each
/// billboard matrix. Standalone inspection has no camera owner and stops when
/// it reaches a billboard instead of presenting it as an ordinary object.
pub fn snapshot_selected_frames_with_view_and_camera(
    arena: &mut ModelArena,
    frames: &[FrameKey],
    view: crate::inspection_lod::InspectionLodView,
    camera: crate::frame_camera::CameraKey,
) -> Result<CarInspectionScene, String> {
    snapshot_arena_tree_inner(arena, frames, false, Some(view), Some(camera))
}
fn snapshot_arena_tree_inner(
    arena: &mut ModelArena,
    roots: &[FrameKey],
    recursive: bool,
    view: Option<crate::inspection_lod::InspectionLodView>,
    camera: Option<crate::frame_camera::CameraKey>,
) -> Result<CarInspectionScene, String> {
    let presentation = arena.presentation_lighting.get_mut();
    presentation.prune();
    let previous_images = std::mem::take(&mut presentation.color_images);
    let mut lod_culled_meshes = 0;
    let mut pending: Vec<_> = roots.iter().copied().rev().collect();
    let mut seen = BTreeSet::new();
    let mut frames = Vec::new();
    let mut mirror_frames = Vec::new();
    let mut projector_frames = Vec::new();
    while let Some(frame) = pending.pop() {
        if !seen.insert(frame.0) || seen.len() > 65536 {
            return Err("Car inspection hierarchy is cyclic or exceeds its frame budget".into());
        }
        let state = *arena.state(frame).map_err(|e| e.to_string())?;
        if state.flags & 1 == 0 {
            continue;
        }
        let mut child = if recursive {
            arena.links(frame).map_err(|e| e.to_string())?.child
        } else {
            None
        };
        let mut siblings = BTreeSet::new();
        while let Some(key) = child {
            if !siblings.insert(key.0) || siblings.len() > 65536 {
                return Err("Car inspection child links are cyclic".into());
            }
            child = arena.links(key).map_err(|e| e.to_string())?.next;
            pending.push(key);
        }
        if matches!(state.kind, FrameKind::Mesh | FrameKind::Singlemesh) {
            if view.is_some()
                && (state.flags & 0x400 != 0 || state.visual_flags & (0x10 | 0x10000) != 0)
            {
                return Err("Camera LOD callback/texture-driven/proxy domain unavailable".into());
            }
            let object = arena
                .frame_object_resources(frame)
                .map_err(|e| e.to_string())?
                .ok_or("Car mesh has no owned CPU resources")?;
            let visual_type = arena
                .loaded_visual_resources()
                .ok_or("Car CPU resource owner unavailable")?
                .objects()
                .object(object)
                .map_err(|e| format!("Live visual class frame {frame:?}: {e:?}"))?
                .visual_type();
            let billboard = visual_type == crate::i3d_object::ObjectVisualType::Billboard;
            // VISF_WORLD_SPACE (0x40, SetSpace(true)) vertices are already in
            // world space. Only the plain and lit objects' m_AddFGroups
            // (LS3DF 0x10038020, 0x10027880) are admitted: both draw with
            // GetRenderMatrix (0x1002ad00, identity for 0x40) and light with
            // the inline GetInvMatrix (identity for 0x40, e.g. 0x10038759).
            // Billboard, morph and skinned world-space arms differ natively.
            if state.visual_flags & 0x40 != 0
                && !matches!(
                    visual_type,
                    crate::i3d_object::ObjectVisualType::Plain
                        | crate::i3d_object::ObjectVisualType::LitUnconstructed
                )
            {
                return Err(format!(
                    "World-space {visual_type:?} presentation unavailable frame {frame:?}"
                ));
            }
            // Ordinary presentation reads GetRenderMatrix here: identity for a
            // world-space visual, without a frame-matrix read. Billboard
            // bounds/LOD may return early; its render matrix is read only at
            // ProductBillMatrix after a drawable LOD is prepared.
            let ordinary_world = if billboard {
                None
            } else {
                Some(
                    arena
                        .visual_render_matrix(frame)
                        .map_err(|e| e.to_string())?,
                )
            };
            let bound = arena.hr_bound_volume_w(frame).map_err(|e| e.to_string())?;
            let center = [bound.center[0], bound.center[1], -bound.center[2]];
            let (lod_index, fade) = if let Some(view) = view {
                let own = arena
                    .visual_world_bounds(frame)
                    .map_err(|e| e.to_string())?;
                let distance_squared = view.distance_squared(own.center)?;
                let world_scale = arena.state(frame).map_err(|e| e.to_string())?.world_scale;
                let resources = arena
                    .loaded_visual_resources_mut()
                    .ok_or("LOD CPU resource owner absent")?;
                let selected = if billboard {
                    resources.select_billboard_render_lod(
                        object,
                        distance_squared,
                        view.rs_lod_quality,
                        world_scale,
                        state.flags,
                        state.visual_flags,
                    )
                } else {
                    resources.select_render_lod(
                        object,
                        distance_squared,
                        view.rs_lod_quality,
                        world_scale,
                        state.flags,
                        state.visual_flags,
                    )
                }
                .map_err(|e| format!("Live visual LOD frame {frame:?}: {e:?}"))?;
                match selected {
                    crate::loaded_visual_resources::RenderLodSelection::Selected {
                        index,
                        fade,
                    } => (index, fade),
                    crate::loaded_visual_resources::RenderLodSelection::Culled { .. } => {
                        lod_culled_meshes += 1;
                        continue;
                    }
                    crate::loaded_visual_resources::RenderLodSelection::Missing { .. } => continue,
                }
            } else {
                (0, 1.)
            };
            if state.kind == FrameKind::Singlemesh {
                arena
                    .prepare_owned_selected_singlemesh_lod(frame, lod_index)
                    .map_err(|e| format!("Selected singlemesh pose frame {frame:?}: {e:?}"))?;
            }
            arena
                .prepare_owned_selected_morph_lod(frame, lod_index)
                .map_err(|e| format!("Selected morph geometry frame {frame:?}: {e:?}"))?;
            arena
                .loaded_visual_resources_mut()
                .ok_or("Saved lighting resource owner unavailable")?
                .prepare_saved_lit_storage(object, lod_index)
                .map_err(|e| {
                    format!(
                        "Selected saved lighting preparation frame {frame:?} LOD{lod_index}: {e:?}"
                    )
                })?;
            // Source UVs in this admitted static subset are already installed
            // in the selected LOD. ProductBillMatrix uses the current Camera
            // after LOD/storage preparation and before any lighting or vertex
            // transform; the canonical world matrix remains owned by the frame.
            let matrix = if billboard {
                let camera = camera.ok_or("Billboard requires active Scene camera")?;
                arena
                    .billboard_render_matrix(frame, camera)
                    .map_err(|e| format!("Billboard render matrix frame {frame:?}: {e:?}"))?
            } else {
                ordinary_world.ok_or("Ordinary visual world matrix absent")?
            };
            let (no_dynamic_lm, null_colors, billboard_colors) = if billboard {
                // The selected source vertex records already own static UVs.
                // Borrow only their local position/normal words, then release
                // that borrow before PrepareLights reads live Scene light owners.
                let (positions, normals) = {
                    let resources = arena
                        .loaded_visual_resources()
                        .ok_or("Billboard selected resource owner unavailable")?;
                    let view = resources
                        .inspection_mesh_at_lod(object, lod_index, CAR_INSPECTION_MAX_DRAWS)
                        .map_err(|e| format!("Billboard selected geometry: {e:?}"))?
                        .ok_or("Billboard selected LOD has no geometry")?;
                    let mut positions = Vec::new();
                    let mut normals = Vec::new();
                    for vertex in view.vertex_bytes.chunks_exact(view.vertex_stride) {
                        positions.push([word(vertex, 0)?, word(vertex, 4)?, word(vertex, 8)?]);
                        normals.push([word(vertex, 12)?, word(vertex, 16)?, word(vertex, 20)?]);
                    }
                    if positions.len() != view.vertex_count as usize {
                        return Err("Billboard selected vertex extent unavailable".into());
                    }
                    (positions, normals)
                };
                let sector = containing_lighting_sector(arena, frame)?
                    .ok_or("Billboard lighting sector unavailable")?;
                let colors = crate::null_material_lighting::billboard_vertex_lighting(
                    arena, frame, sector, matrix, &positions, &normals, fade,
                )
                .map_err(|e| format!("Billboard draw-matrix lighting: {e}"))?;
                (true, None, Some(colors))
            } else {
                (
                    no_dynamic_lm_lights(arena, frame)?,
                    prepare_null_colors(arena, frame, object, lod_index, fade)?,
                    None,
                )
            };
            frames.push((
                frame,
                object,
                matrix,
                center,
                lod_index,
                fade,
                no_dynamic_lm,
                null_colors,
                billboard_colors,
            ));
        } else if state.kind == FrameKind::Projector {
            projector_frames.push(frame);
        } else if arena
            .frame(frame)
            .map_err(|e| e.to_string())?
            .mirror
            .is_some()
        {
            mirror_frames.push(frame);
        }
    }
    if frames.is_empty() && mirror_frames.is_empty() && projector_frames.is_empty() {
        return Ok(CarInspectionScene {
            scene: Scene { meshes: Vec::new() },
            draw_frames: Vec::new(),
            lighting: Vec::new(),
            draw_normals: Vec::new(),
            reflections: Vec::new(),
            env_maps: Vec::new(),
            planar_reflectors: Vec::new(),
            no_fog_flags: Vec::new(),
            detected_water_plane_y: None,
            detected_mirror_plane: None,
            projectors: Vec::new(),
            visited_frames: seen.len(),
            visible_meshes: 0,
            omitted_material_effects: 0,
            unsupported_alpha_masks: 0,
            budgeted_bytes: 0,
            lod_culled_meshes,
        });
    }
    let mut bytes = 0usize;
    let mut meshes = Vec::new();
    let mut draw_frames = Vec::new();
    let mut lighting = Vec::new();
    let mut draw_normals = Vec::new();
    let mut reflections = Vec::new();
    let mut env_maps = Vec::new();
    let mut planar_reflectors = Vec::new();
    let mut no_fog_flags = Vec::new();
    let mut water_plane_ys = Vec::new();
    let mut mirror_planes = Vec::new();
    let mut projectors = Vec::new();
    let mut atlas_textures = BTreeMap::<(usize, u64), Arc<Texture>>::new();
    let mut textures = InspectionImages::default();
    let mut omitted = 0usize;
    let mut unsupported_alpha_masks = 0usize;
    for (
        frame,
        object,
        world,
        center,
        lod_index,
        fade,
        no_dynamic_lm,
        null_colors,
        billboard_colors,
    ) in &frames
    {
        // Render's per-group state uses the current live visual, even
        // when the face-group material is null.
        let visual_flags = arena.state(*frame).map_err(|e| e.to_string())?.visual_flags;
        let visual_z_bias = visual_flags & 0x100 != 0;
        let no_fog = visual_flags & crate::frame_mirror::VISF_NO_FOG != 0;
        let frame_is_water = arena
            .frame_name_or_empty(*frame)
            .ok()
            .is_some_and(is_water_name_bytes);
        let (
            material_accesses,
            billboard,
            lit,
            vertex_count,
            object_vertex_alpha,
            mut managed_colors,
            mut managed_uv2,
            mut mesh_vertices,
            mut mesh_normals,
        ) = {
            let permissive = arena.permissive_original_data();
            let resources = arena
                .loaded_visual_resources()
                .ok_or("Car CPU resource owner unavailable")?;
            let view = match resources.inspection_mesh_at_lod_for_group(
                *object,
                *lod_index,
                CAR_INSPECTION_MAX_DRAWS - meshes.len(),
                usize::MAX,
            ) {
                Ok(Some(view)) => view,
                Ok(None) => continue,
                Err(crate::loaded_visual_resources::LoadedVisualError::Backend(
                    "inspection UV-only or unknown vertex layout",
                )) if permissive => continue,
                Err(e) => {
                    return Err(format!(
                        "Canonical CPU geometry frame {frame:?} LOD{lod_index}: {e:?}"
                    ));
                }
            };
            let material_accesses = view
                .groups
                .iter()
                .map(|group| {
                    let base = group
                        .material_key
                        .filter(|_| group.material.is_some_and(|m| m.flags & 0x40000 != 0));
                    let env = group.material_key.filter(|_| {
                        group.material.is_some_and(|m| {
                            m.flags & 0x0400_0000 != 0
                                && m.animation.as_ref().is_some_and(|anim| {
                                    anim.env_textures.len() >= 2
                                        && anim.env_textures.iter().any(Option::is_some)
                                })
                        })
                    });
                    (base, env)
                })
                .collect::<Vec<_>>();
            if material_accesses.is_empty() {
                continue;
            }
            let billboard = view.visual_type == crate::i3d_object::ObjectVisualType::Billboard;
            let lit = view.visual_type == crate::i3d_object::ObjectVisualType::LitUnconstructed;
            let vertex_count = view.vertex_count as usize;
            let pose = if matches!(
                view.visual_type,
                crate::i3d_object::ObjectVisualType::Singlemesh
                    | crate::i3d_object::ObjectVisualType::Singlemorph
            ) {
                let pose = arena
                    .owned_singlemesh_selected_vertices(*frame, *lod_index)
                    .map_err(|e| format!("Selected singlemesh pose frame {frame:?}: {e:?}"))?;
                if pose.len() != vertex_count {
                    return Err(format!(
                        "Selected singlemesh pose/geometry extent frame {frame:?}"
                    ));
                }
                Some(pose)
            } else {
                None
            };
            let morph_positions = if view.visual_type == crate::i3d_object::ObjectVisualType::Morph
            {
                let positions = resources
                    .morph_render_positions(*object, *lod_index)
                    .map_err(|e| {
                        format!("Selected morph render positions frame {frame:?}: {e:?}")
                    })?;
                if positions.len() != vertex_count {
                    return Err("Selected morph render position extent unavailable".into());
                }
                Some(positions)
            } else {
                None
            };
            let managed_colors = view
                .color_byte_offset
                .map(|offset| {
                    view.vertex_bytes
                        .chunks_exact(view.vertex_stride)
                        .map(|v| {
                            let raw = v
                                .get(offset..offset + 4)
                                .ok_or("Incomplete managed diffuse")?;
                            let c = u32::from_le_bytes(raw.try_into().unwrap());
                            Ok([
                                ((c >> 16) & 255) as f32 / 255.,
                                ((c >> 8) & 255) as f32 / 255.,
                                (c & 255) as f32 / 255.,
                                ((c >> 24) & 255) as f32 / 255.,
                            ])
                        })
                        .collect::<Result<Vec<_>, String>>()
                })
                .transpose()?;
            let managed_uv2 = view
                .lightmap_uv_byte_offset
                .map(|offset| {
                    view.vertex_bytes
                        .chunks_exact(view.vertex_stride)
                        .map(|v| Ok([word(v, offset)?, word(v, offset + 4)?]))
                        .collect::<Result<Vec<_>, String>>()
                })
                .transpose()?;
            let object_vertex_alpha = if !billboard && !lit {
                Some(crate::presentation_material::packed_object_vertex_alpha(
                    view.groups.first().and_then(|group| group.material),
                    *fade,
                )?)
            } else {
                None
            };
            if !view.uv_offset.into_iter().all(f32::is_finite) {
                return Err("Car material or UV offset is nonfinite".into());
            }
            let has_source_normals = pose.is_some()
                || (!lit
                    && view.color_byte_offset.is_none()
                    && view.lightmap_uv_byte_offset.is_none()
                    && view.vertex_stride >= 32
                    && view.uv_byte_offset >= 24);
            let normal_matrix = has_source_normals.then(|| compute_world_normal_matrix(world));
            let mut vertices = Vec::new();
            vertices
                .try_reserve_exact(vertex_count)
                .map_err(|_| "Car vertex allocation unavailable")?;
            let mut normals = if has_source_normals {
                let mut n = Vec::new();
                n.try_reserve_exact(vertex_count)
                    .map_err(|_| "Car vertex normal allocation unavailable")?;
                Some(n)
            } else {
                None
            };
            for (index, vertex) in view
                .vertex_bytes
                .chunks_exact(view.vertex_stride)
                .enumerate()
            {
                let point = if let Some(positions) = &morph_positions {
                    positions
                        .position(index)
                        .map_err(|e| format!("Morph draw position: {e:?}"))?
                } else if let Some(pose) = pose {
                    let point = pose[index].position;
                    if !point.into_iter().all(f32::is_finite) {
                        return Err("Nonfinite live singlemesh pose".into());
                    }
                    point
                } else {
                    [word(vertex, 0)?, word(vertex, 4)?, word(vertex, 8)?]
                };
                let [x, y, z] = world
                    .try_transform_point(point)
                    .map_err(|_| "Car world transform outside verified arithmetic domain")?;
                let uv = [
                    word(vertex, view.uv_byte_offset)? + view.uv_offset[0],
                    word(vertex, view.uv_byte_offset + 4)? + view.uv_offset[1],
                ];
                if !uv.into_iter().all(f32::is_finite) {
                    return Err("Car UV transform overflow".into());
                }
                vertices.push(Vertex {
                    position: [x, y, -z],
                    uv,
                });
                if let (Some(normals_out), Some(nmat)) = (normals.as_mut(), normal_matrix.as_ref())
                {
                    let local_normal = if let Some(pose) = pose {
                        pose[index].normal
                    } else {
                        match (
                            read_normal_word(vertex, 12),
                            read_normal_word(vertex, 16),
                            read_normal_word(vertex, 20),
                        ) {
                            (Some(nx), Some(ny), Some(nz)) => [nx, ny, nz],
                            _ => [0.0, 1.0, 0.0],
                        }
                    };
                    normals_out.push(transform_normal_to_gpu(nmat, local_normal));
                }
            }
            (
                material_accesses,
                billboard,
                lit,
                vertex_count,
                object_vertex_alpha,
                managed_colors,
                managed_uv2,
                Some(vertices),
                normals,
            )
        };
        let group_count = material_accesses.len();
        for (group_number, (material_key, env_material_key)) in
            material_accesses.into_iter().enumerate()
        {
            let is_last_group = group_number + 1 == group_count;
            if let Some(key) = material_key {
                arena.access_material_texture(key).map_err(|e| {
                    format!("Live material GetTexture frame {frame:?} group {group_number}: {e:?}")
                })?;
            }
            if let Some(key) = env_material_key {
                let resources = arena
                    .loaded_visual_resources
                    .as_mut()
                    .ok_or("Car CPU resource owner unavailable")?;
                resources
                    .access_material_env_texture(key, &mut arena.light_random)
                    .map_err(|e| {
                        format!(
                            "Live material GetEnvTexture frame {frame:?} group {group_number}: {e:?}"
                        )
                    })?;
            }
            let resources = arena
                .loaded_visual_resources()
                .ok_or("Car CPU resource owner unavailable")?;
            let view = resources
                .inspection_mesh_at_lod_for_group(
                    *object,
                    *lod_index,
                    CAR_INSPECTION_MAX_DRAWS,
                    group_number,
                )
                .map_err(|e| format!("Live material geometry frame {frame:?}: {e:?}"))?
                .ok_or("Live selected geometry disappeared")?;
            let saved = resources
                .saved_lit_lod(*object, *lod_index)
                .map_err(|e| format!("Saved lighting view: {e:?}"))?;
            let group = &view.groups[group_number];
            if meshes.len() >= CAR_INSPECTION_MAX_DRAWS {
                return Err("Car inspection exceeds its draw budget".into());
            }
            let index_count = group.index_bytes.len() / 2;
            charge(
                &mut bytes,
                vertex_count
                    .checked_mul(std::mem::size_of::<Vertex>())
                    .and_then(|n| index_count.checked_mul(4).and_then(|i| n.checked_add(i)))
                    .ok_or("Car geometry size overflow")?,
            )?;
            let material = group.material;
            let flags = material.map_or(0, |m| m.flags);
            let has_texture = flags & 0x40000 != 0 && group.texture.is_some();
            let pixels = group
                .texture_identity
                .filter(|_| has_texture)
                .map(|key| resources.inspection_texture_pixels(key))
                .transpose()
                .map_err(|e| format!("Live material geometry frame {frame:?}: {e:?}"))?;
            let image = textures.select(
                &previous_images,
                pixels,
                flags,
                lit,
                has_texture && group.inspection_rgba8_color_key,
            )?;
            let mut policy = if let Some(material) = material {
                if saved.is_some() {
                    constructed_lit_material(material, has_texture, *center)?
                } else if lit {
                    crate::presentation_material::unconstructed_lit_material(
                        material,
                        has_texture,
                        *center,
                        source_ccw_cull_front_face(SourceIndexOrder::Retained),
                    )?
                } else {
                    crate::presentation_material::live_material_with_fade(
                        material,
                        has_texture,
                        *center,
                        source_ccw_cull_front_face(SourceIndexOrder::Retained),
                        *fade,
                    )?
                }
            } else {
                let color = if saved.is_some() {
                    [1.; 4]
                } else if lit {
                    [0., 1., 1., 1.]
                } else if billboard {
                    [
                        1.,
                        1.,
                        1.,
                        billboard_colors
                            .as_ref()
                            .and_then(|colors| colors.first())
                            .ok_or("Billboard first vertex lighting unavailable")?[3],
                    ]
                } else {
                    [
                        1.,
                        1.,
                        1.,
                        null_colors
                            .as_ref()
                            .and_then(|c| c.first())
                            .ok_or("Null material lighting unavailable")?[3],
                    ]
                };
                lhr_render::RenderMaterial::OriginalNull {
                    color,
                    sort_center: *center,
                    visual_z_bias: false,
                }
            };
            match &mut policy {
                lhr_render::RenderMaterial::Original(material) => {
                    material.visual_z_bias = visual_z_bias
                }
                lhr_render::RenderMaterial::OriginalNull {
                    visual_z_bias: value,
                    ..
                } => *value = visual_z_bias,
                lhr_render::RenderMaterial::Legacy => unreachable!(),
            }
            if let Some(alpha) = object_vertex_alpha {
                match &mut policy {
                    lhr_render::RenderMaterial::Original(material) => material.color[3] = alpha,
                    lhr_render::RenderMaterial::OriginalNull { color, .. } => color[3] = alpha,
                    lhr_render::RenderMaterial::Legacy => unreachable!(),
                }
            }
            if billboard {
                // VertexColors supplies native first-material RGB. The shader
                // reads alpha from the material policy, not the sidecar, so
                // carry the helper's packed TempAlpha byte into that policy.
                // Preserve the float-based queue, but apply Billboard's own
                // per-face-group alpha blend rule. PrepareLights uses the
                // first group's material for vertex colors, whereas this
                // decision reads the material of the current draw group.
                if let lhr_render::RenderMaterial::Original(render) = &mut policy {
                    render.color[..3].fill(1.);
                    render.color[3] = billboard_colors
                        .as_ref()
                        .and_then(|colors| colors.first())
                        .ok_or("Billboard first vertex lighting unavailable")?[3];
                    if let Some(source) = material {
                        if source.flags & 0x80000000 == 0
                            && matches!(
                                render.alpha,
                                lhr_render::AlphaMode::Blend | lhr_render::AlphaMode::Additive
                            )
                        {
                            let emissive = source.emissive.iter().any(|v| v.to_bits() != 0);
                            let diffuse = source.diffuse.iter().all(|v| v.to_bits() != 0);
                            render.alpha = if emissive && diffuse {
                                lhr_render::AlphaMode::Additive
                            } else {
                                lhr_render::AlphaMode::Blend
                            };
                        }
                    }
                }
            }
            if image.omitted_mask() {
                unsupported_alpha_masks += 1;
            }
            if !lit
                && (image.omitted_mask()
                    || (material.is_some_and(|m| m.env_texture.is_some())
                        && group.env_texture_identity.is_none())
                    || (!billboard && material.is_some_and(|m| m.emissive != [0.; 3]))
                    || (flags & (0x80000 | 0x01000000) != 0
                        && group.env_texture_identity.is_none()))
            {
                omitted += 1;
            }
            if material.is_some_and(|m| !m.diffuse.into_iter().all(f32::is_finite)) {
                return Err("Car material or UV offset is nonfinite".into());
            }
            let texture = image.admit(&mut bytes)?;
            let vertices = if is_last_group {
                mesh_vertices
                    .take()
                    .ok_or("Car vertex storage already consumed")?
            } else {
                mesh_vertices
                    .as_ref()
                    .ok_or("Car vertex storage unavailable")?
                    .clone()
            };
            let normals = if is_last_group {
                mesh_normals.take()
            } else {
                mesh_normals.clone()
            };
            let mut indices = Vec::new();
            indices
                .try_reserve_exact(index_count)
                .map_err(|_| "Car index allocation unavailable")?;
            for index in group.index_bytes.as_chunks::<2>().0 {
                let index = u16::from_le_bytes(*index) as u32;
                if index >= view.vertex_count {
                    return Err("Car index exceeds live vertex storage".into());
                }
                indices.push(index);
            }
            let saved_lighting = if billboard {
                let colors = billboard_colors
                    .as_ref()
                    .ok_or("Billboard draw-matrix colors unavailable")?;
                if colors.len() != vertices.len() {
                    return Err("Billboard vertex lighting extent unavailable".into());
                }
                charge(
                    &mut bytes,
                    vertices
                        .len()
                        .checked_mul(24)
                        .ok_or("Billboard vertex lighting extent overflow")?,
                )?;
                Some(lhr_render::MeshLighting {
                    uv2: vec![[0.; 2]; vertices.len()],
                    colors: colors.clone(),
                    atlas: None,
                    mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                })
            } else {
                match saved {
                    None if material.is_none() && !lit => {
                        let colors = null_colors
                            .as_ref()
                            .ok_or("Null material vertex colors unavailable")?;
                        if colors.len() != vertices.len() {
                            return Err("Null material vertex color extent unavailable".into());
                        }
                        charge(
                            &mut bytes,
                            vertices
                                .len()
                                .checked_mul(24)
                                .ok_or("Null vertex lighting extent overflow")?,
                        )?;
                        Some(lhr_render::MeshLighting {
                            uv2: vec![[0.; 2]; vertices.len()],
                            colors: colors.clone(),
                            atlas: None,
                            mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                        })
                    }
                    None => None,
                    Some(crate::i3d_object::saved_lightmaps::SavedLitLod::Lightmap(lod)) => {
                        if !arena.permissive_original_data()
                            && (!no_dynamic_lm || material.is_some_and(|m| m.emissive != [0.; 3]))
                        {
                            return Err(
                                "Saved lightmap dynamic light/emissive evaluation is unavailable"
                                    .into(),
                            );
                        }
                        let faces = lod
                            .face_rectangles
                            .get(group_number)
                            .ok_or("Saved lightmap face-group ownership unavailable")?
                            .len();
                        if group.index_bytes.len()
                            != faces
                                .checked_mul(6)
                                .ok_or("Saved lightmap index extent overflow")?
                            || lod.vertices.len() != vertices.len()
                        {
                            return Err("Saved lightmap managed extent unavailable".into());
                        }
                        charge(
                            &mut bytes,
                            vertices
                                .len()
                                .checked_mul(24)
                                .ok_or("Saved lighting extent overflow")?,
                        )?;
                        let atlas = lod
                            .atlas
                            .read()
                            .map_err(|_| "Saved lightmap atlas lock poisoned")?;
                        let key = (Arc::as_ptr(&lod.atlas) as usize, atlas.revision);
                        let texture = if let Some(texture) = atlas_textures.get(&key) {
                            texture.clone()
                        } else {
                            charge(&mut bytes, atlas.rgba.len())?;
                            let texture = arena
                                .presentation_lighting
                                .borrow_mut()
                                .atlas_image(&lod.atlas, &atlas)?;
                            atlas_textures.insert(key, texture.clone());
                            texture
                        };
                        Some(lhr_render::MeshLighting {
                            uv2: if is_last_group {
                                managed_uv2.take().ok_or("Managed atlas UV unavailable")?
                            } else {
                                managed_uv2
                                    .as_ref()
                                    .ok_or("Managed atlas UV unavailable")?
                                    .clone()
                            },
                            colors: if is_last_group {
                                managed_colors
                                    .take()
                                    .ok_or("Managed lightmap diffuse unavailable")?
                            } else {
                                managed_colors
                                    .as_ref()
                                    .ok_or("Managed lightmap diffuse unavailable")?
                                    .clone()
                            },
                            atlas: Some(texture),
                            mode: lhr_render::LightingMode::LightMap {
                                base_texture: has_texture,
                                modulate_2x: true,
                            },
                        })
                    }
                    Some(crate::i3d_object::saved_lightmaps::SavedLitLod::VertexColors {
                        colors,
                        ..
                    }) => {
                        if colors.len() != vertices.len() {
                            return Err("Saved vertex color extent unavailable".into());
                        }
                        charge(
                            &mut bytes,
                            vertices
                                .len()
                                .checked_mul(24)
                                .ok_or("Saved vertex color sidecar extent overflow")?,
                        )?;
                        Some(lhr_render::MeshLighting {
                            uv2: vec![[0.; 2]; vertices.len()],
                            colors: if is_last_group {
                                managed_colors
                                    .take()
                                    .ok_or("Managed saved vertex diffuse unavailable")?
                            } else {
                                managed_colors
                                    .as_ref()
                                    .ok_or("Managed saved vertex diffuse unavailable")?
                                    .clone()
                            },
                            atlas: None,
                            mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                        })
                    }
                }
            };
            let is_water_surface = frame_is_water
                || resources
                    .source_materials(*object)
                    .ok()
                    .and_then(|mats| {
                        mats.get(group_number)
                            .or_else(|| (mats.len() == 1).then(|| &mats[0]))
                    })
                    .is_some_and(|m| is_water_name_bytes(m.texture.as_bytes()));
            let env_pixels = group
                .env_texture_identity
                .filter(|_| !is_water_surface)
                .map(|key| resources.inspection_texture_pixels(key))
                .transpose()
                .map_err(|e| format!("Live material env geometry frame {frame:?}: {e:?}"))?;
            let env_map = match (material, env_pixels) {
                (Some(m), Some(ep)) => {
                    let env_tex = textures
                        .select(&previous_images, Some(ep), 0, false, false)?
                        .admit(&mut bytes)?;
                    Some(build_mesh_env_map(m, env_tex))
                }
                _ => None,
            };
            let reflection = if is_water_surface {
                collect_horizontal_water_ys(&vertices, &indices, &mut water_plane_ys);
                (0.72, [0.78, 0.88, 0.94])
            } else if let Some(ref env) = env_map {
                (env.alpha, [1.0, 1.0, 1.0])
            } else {
                match material {
                    Some(m)
                        if m.env_texture.is_some() || (m.flags & (0x80000 | 0x01000000)) != 0 =>
                    {
                        let strength = if m.env_alpha.is_finite() {
                            m.env_alpha.clamp(0.18, 0.72)
                        } else {
                            0.35
                        };
                        (strength, [1.0, 1.0, 1.0])
                    }
                    _ => (0.0, [1.0, 1.0, 1.0]),
                }
            };
            lighting.push(saved_lighting);
            draw_normals.push(normals);
            reflections.push(reflection);
            env_maps.push(env_map);
            planar_reflectors.push(is_water_surface);
            no_fog_flags.push(no_fog);
            draw_frames.push(*frame);
            meshes.push(Mesh {
                material: policy,
                vertices,
                indices,
                texture: Some(texture),
            });
        }
    }
    let mut materialized_mirrors = 0usize;
    for frame in mirror_frames {
        if meshes.len() >= CAR_INSPECTION_MAX_DRAWS {
            break;
        }
        let Some(mirror) = arena
            .frame(frame)
            .map_err(|e| e.to_string())?
            .mirror
            .clone()
        else {
            continue;
        };
        if mirror.verts.len() < 3 || mirror.faces.is_empty() {
            continue;
        }
        if !mirror
            .verts
            .iter()
            .all(|v| v.iter().copied().all(f32::is_finite))
            || !mirror.faces.iter().all(|f| {
                f.iter()
                    .copied()
                    .all(|idx| (idx as usize) < mirror.verts.len())
            })
        {
            continue;
        }
        let Ok(world) = arena.world_matrix(frame) else {
            continue;
        };
        let mut vertices = Vec::with_capacity(mirror.verts.len());
        let mut positions_gpu = Vec::with_capacity(mirror.verts.len());
        let mut sum = [0.0_f64; 3];
        let mut valid = true;
        for &point in &mirror.verts {
            let Ok([x, y, z]) = world.try_transform_point(point) else {
                valid = false;
                break;
            };
            let pos = [x, y, -z];
            if !pos.into_iter().all(f32::is_finite) {
                valid = false;
                break;
            }
            sum[0] += f64::from(pos[0]);
            sum[1] += f64::from(pos[1]);
            sum[2] += f64::from(pos[2]);
            positions_gpu.push(pos);
            vertices.push(Vertex {
                position: pos,
                uv: [0.0, 0.0],
            });
        }
        if !valid || vertices.len() < 3 {
            continue;
        }
        let inv_n = 1.0 / (vertices.len() as f64);
        let center = [
            (sum[0] * inv_n) as f32,
            (sum[1] * inv_n) as f32,
            (sum[2] * inv_n) as f32,
        ];
        if !center.into_iter().all(f32::is_finite) {
            continue;
        }
        let mirror_normal = compute_mirror_plane_normal_gpu(&positions_gpu, &mirror.faces);
        mirror_planes.push(build_detected_mirror_plane(
            mirror_normal,
            center,
            mirror.range,
        ));
        let no_fog = arena
            .state(frame)
            .map(|s| s.visual_flags & crate::frame_mirror::VISF_NO_FOG != 0)
            .unwrap_or(false);
        let mut indices = Vec::with_capacity(mirror.faces.len() * 3);
        for face in &mirror.faces {
            indices.push(face[0] as u32);
            indices.push(face[1] as u32);
            indices.push(face[2] as u32);
        }
        let geom_bytes = vertices
            .len()
            .checked_mul(std::mem::size_of::<Vertex>())
            .and_then(|n| indices.len().checked_mul(4).and_then(|i| n.checked_add(i)))
            .ok_or("Mirror geometry size overflow")?;
        charge(&mut bytes, geom_bytes)?;
        let sanitized_rgb = sanitize_mirror_rgb(mirror.color);
        let base_rgb = [
            sanitized_rgb[0].min(1.0) * 0.28,
            sanitized_rgb[1].min(1.0) * 0.30,
            sanitized_rgb[2].min(1.0) * 0.34,
            1.0,
        ];
        let texture = textures
            .select(&previous_images, None, 0, false, false)?
            .admit(&mut bytes)?;
        let policy = lhr_render::RenderMaterial::Original(lhr_render::OriginalMaterial {
            color: base_rgb,
            alpha: lhr_render::AlphaMode::Opaque,
            queue: lhr_render::MaterialQueue::Opaque,
            has_texture: false,
            color_key_reference: 0,
            two_sided: true,
            front_face: source_ccw_cull_front_face(SourceIndexOrder::Retained),
            visual_z_bias: false,
            sort_center: center,
        });
        lighting.push(None);
        draw_normals.push(Some(vec![mirror_normal; vertices.len()]));
        reflections.push((0.88, sanitized_rgb));
        env_maps.push(None);
        planar_reflectors.push(true);
        no_fog_flags.push(no_fog);
        draw_frames.push(frame);
        meshes.push(Mesh {
            material: policy,
            vertices,
            indices,
            texture: Some(texture),
        });
        materialized_mirrors += 1;
    }
    for frame in projector_frames {
        if let Some(extracted) =
            extract_scene_projector(arena, frame, &previous_images, &mut textures, &mut bytes)?
        {
            projectors.push(extracted);
        }
    }
    arena.presentation_lighting.get_mut().color_images = textures;
    Ok(CarInspectionScene {
        scene: Scene { meshes },
        draw_frames,
        lighting,
        draw_normals,
        reflections,
        env_maps,
        planar_reflectors,
        no_fog_flags,
        detected_water_plane_y: median_water_plane_y(&mut water_plane_ys),
        detected_mirror_plane: select_best_mirror_plane(&mirror_planes, view),
        projectors,
        visited_frames: seen.len(),
        visible_meshes: frames.len() + materialized_mirrors,
        omitted_material_effects: omitted,
        unsupported_alpha_masks,
        budgeted_bytes: bytes,
        lod_culled_meshes,
    })
}

fn build_mesh_env_map(
    material: &crate::visual_resources::I3dMaterial,
    texture: Arc<Texture>,
) -> lhr_render::MeshEnvMap {
    let env_scale = 2.0 * std::f32::consts::SQRT_2 / ((material.flags & 0xff).max(1) as f32);
    let env_blend = ((material.flags >> 8) & 0x7) as u8;
    let env_mode = ((material.flags >> 12) & 0x7) as u8;
    let env_alpha = if material.env_alpha.is_finite() {
        material.env_alpha.clamp(0.0, 1.0)
    } else {
        0.35
    };
    lhr_render::MeshEnvMap {
        texture,
        mode: env_mode,
        blend: env_blend,
        scale: env_scale,
        alpha: env_alpha,
        uv_offset: [0.0, 0.0],
    }
}

fn compute_mirror_plane_normal_gpu(positions_gpu: &[[f32; 3]], faces: &[[u16; 3]]) -> [f32; 3] {
    for face in faces {
        let (Some(&p0), Some(&p1), Some(&p2)) = (
            positions_gpu.get(face[0] as usize),
            positions_gpu.get(face[1] as usize),
            positions_gpu.get(face[2] as usize),
        ) else {
            continue;
        };
        let v0 = glam::Vec3::from_array(p0);
        let v1 = glam::Vec3::from_array(p1);
        let v2 = glam::Vec3::from_array(p2);
        // `positions_gpu` are Z-reflected from PC LH clockwise faces (`det(R_z) = -1`),
        // so reverse the cross-product operand order to match `transform_normal_to_gpu`.
        let cross = (v2 - v0).cross(v1 - v0);
        let len_sq = cross.length_squared();
        if len_sq.is_finite() && len_sq > 1e-10 {
            let unit = cross / len_sq.sqrt();
            if unit.is_finite() {
                let sanitize_zero = |v: f32| if v == 0.0 { 0.0 } else { v };
                return [
                    sanitize_zero(unit.x),
                    sanitize_zero(unit.y),
                    sanitize_zero(unit.z),
                ];
            }
        }
    }
    [0.0, 0.0, 1.0]
}

fn build_detected_mirror_plane(
    normal: [f32; 3],
    center: [f32; 3],
    raw_range: f32,
) -> DetectedMirrorPlane {
    let d_raw = -(normal[0] * center[0] + normal[1] * center[1] + normal[2] * center[2]);
    let d = if d_raw.is_finite() {
        if d_raw == 0.0 {
            0.0
        } else {
            d_raw
        }
    } else {
        0.0
    };
    let range = if raw_range.is_finite() && raw_range > 0.0 {
        raw_range
    } else {
        100.0
    };
    DetectedMirrorPlane {
        normal,
        d,
        center,
        range,
        is_horizontal: normal[1].abs() >= 0.7,
    }
}

fn select_best_mirror_plane(
    planes: &[DetectedMirrorPlane],
    view: Option<crate::inspection_lod::InspectionLodView>,
) -> Option<DetectedMirrorPlane> {
    if planes.is_empty() {
        return None;
    }
    if planes.len() == 1 {
        return Some(planes[0]);
    }
    let Some(v) = view else {
        return Some(planes[0]);
    };
    let cam = glam::Vec3::new(v.camera_pc[0], v.camera_pc[1], -v.camera_pc[2]);
    if !cam.is_finite() {
        return Some(planes[0]);
    }
    planes.iter().copied().min_by(|a, b| {
        let da = glam::Vec3::from_array(a.center).distance_squared(cam);
        let db = glam::Vec3::from_array(b.center).distance_squared(cam);
        let a_in = da <= a.range * a.range;
        let b_in = db <= b.range * b.range;
        b_in.cmp(&a_in).then_with(|| da.total_cmp(&db))
    })
}

fn map_projector_mode(mode: u32) -> lhr_render::ProjectorMode {
    match mode {
        1 => lhr_render::ProjectorMode::Blend,
        4 => lhr_render::ProjectorMode::AddFade,
        5 => lhr_render::ProjectorMode::BlendFade,
        8 => lhr_render::ProjectorMode::AddFadeMid,
        9 => lhr_render::ProjectorMode::BlendFadeMid,
        _ if (mode & 1) != 0 => lhr_render::ProjectorMode::Blend,
        _ => lhr_render::ProjectorMode::Add,
    }
}

type ExtractedProjector = (lhr_render::SceneProjector, Option<Arc<Texture>>);

fn extract_scene_projector(
    arena: &mut ModelArena,
    frame: FrameKey,
    previous_images: &InspectionImages,
    current_images: &mut InspectionImages,
    bytes: &mut usize,
) -> Result<Option<ExtractedProjector>, String> {
    let state = *arena.state(frame).map_err(|e| e.to_string())?;
    if state.flags & 1 == 0 {
        return Ok(None);
    }
    let Ok(proj) = arena.projector(frame).cloned() else {
        return Ok(None);
    };
    if !proj.alpha.is_finite() || proj.alpha <= 0.0 || !proj.range.is_finite() || proj.range <= 0.0
    {
        return Ok(None);
    }
    let Ok(world) = arena.world_matrix(frame) else {
        return Ok(None);
    };
    let e = &world.elements;
    let m_pc = glam::Mat4::from_cols(
        glam::Vec4::new(e[0], e[1], e[2], 0.0),
        glam::Vec4::new(e[4], e[5], e[6], 0.0),
        glam::Vec4::new(e[8], e[9], e[10], 0.0),
        glam::Vec4::new(e[12], e[13], e[14], 1.0),
    );
    if !m_pc.is_finite() {
        return Ok(None);
    }
    let det = m_pc.determinant();
    if !det.is_finite() || det.abs() <= 1e-12 {
        return Ok(None);
    }
    let r_z = glam::Mat4::from_scale(glam::Vec3::new(1.0, 1.0, -1.0));
    let inv_world_gpu = m_pc.inverse() * r_z;
    if !inv_world_gpu.is_finite() {
        return Ok(None);
    }
    let dir_raw = r_z * (m_pc * glam::Vec4::new(0.0, 0.0, 1.0, 0.0));
    let Some(dir_gpu) = dir_raw.truncate().try_normalize() else {
        return Ok(None);
    };
    if !dir_gpu.is_finite() {
        return Ok(None);
    }
    let mode = map_projector_mode(proj.mode);
    let color = proj.color.map(|c| {
        if c.is_finite() {
            c.clamp(0.0, 4.0)
        } else {
            0.0
        }
    });
    let alpha = proj.alpha.clamp(0.0, 4.0);
    let reverse = if proj.reverse.is_finite() {
        proj.reverse.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let orthogonal = proj.orthogonal != 0;
    let texture = if let Some(tex_key) = proj.texture() {
        if let Some(pixels) = arena
            .loaded_visual_resources()
            .and_then(|res| res.inspection_texture_pixels(tex_key).ok())
        {
            Some(
                current_images
                    .select(previous_images, Some(pixels), 0x30000, false, true)?
                    .admit(bytes)?,
            )
        } else {
            None
        }
    } else {
        None
    };
    let is_blend = matches!(
        mode,
        lhr_render::ProjectorMode::Blend
            | lhr_render::ProjectorMode::BlendFade
            | lhr_render::ProjectorMode::BlendFadeMid
    );
    let analytic_shape = if is_blend { 2 } else { 1 };
    Ok(Some((
        lhr_render::SceneProjector {
            inv_world: inv_world_gpu.to_cols_array_2d(),
            direction: dir_gpu.to_array(),
            reverse,
            color,
            alpha,
            mode,
            orthogonal,
            texture_layer: None,
            analytic_shape,
        },
        texture,
    )))
}

fn read_normal_word(bytes: &[u8], offset: usize) -> Option<f32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    let value = f32::from_bits(u32::from_le_bytes(slice.try_into().ok()?));
    value.is_finite().then_some(value)
}

fn compute_world_normal_matrix(world: &crate::native_transform::SMatrix) -> glam::Mat3 {
    // SMatrix uses row-vector multiplication (`p_world = p_local * M`), so the
    // equivalent column-vector linear transform `A` has columns equal to the
    // upper-left 3x3 rows of `SMatrix`. Normals transform by `(A^-1)^T`.
    let e = &world.elements;
    let a = glam::Mat3::from_cols(
        glam::Vec3::new(e[0], e[1], e[2]),
        glam::Vec3::new(e[4], e[5], e[6]),
        glam::Vec3::new(e[8], e[9], e[10]),
    );
    let det = a.determinant();
    if det.is_finite() && det.abs() > 1e-12 {
        let inv_t = a.inverse().transpose();
        if inv_t.is_finite() {
            return inv_t;
        }
    }
    let norm_col = |v: glam::Vec3, fallback: glam::Vec3| {
        if v.is_finite() {
            v.try_normalize().unwrap_or(fallback)
        } else {
            fallback
        }
    };
    glam::Mat3::from_cols(
        norm_col(a.x_axis, glam::Vec3::X),
        norm_col(a.y_axis, glam::Vec3::Y),
        norm_col(a.z_axis, glam::Vec3::Z),
    )
}

fn transform_normal_to_gpu(normal_matrix: &glam::Mat3, local_normal: [f32; 3]) -> [f32; 3] {
    if !local_normal.into_iter().all(f32::is_finite) {
        return [0.0, 1.0, 0.0];
    }
    let world_pc = *normal_matrix * glam::Vec3::from_array(local_normal);
    if !world_pc.is_finite() {
        return [0.0, 1.0, 0.0];
    }
    let len_sq = world_pc.length_squared();
    if !len_sq.is_finite() || len_sq <= 1e-12 {
        return [0.0, 1.0, 0.0];
    }
    let unit = world_pc / len_sq.sqrt();
    if !unit.is_finite() {
        return [0.0, 1.0, 0.0];
    }
    let sanitize_zero = |v: f32| if v == 0.0 { 0.0 } else { v };
    // Reflect Z from PC source space into GPU presentation space ([x, y, -z]).
    [
        sanitize_zero(unit.x),
        sanitize_zero(unit.y),
        sanitize_zero(-unit.z),
    ]
}

fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn is_water_name_bytes(raw: &[u8]) -> bool {
    let trimmed = match raw.iter().position(|&b| b == 0) {
        Some(end) => &raw[..end],
        None => raw,
    };
    if trimmed.len() < 4 {
        return false;
    }
    contains_ascii_case_insensitive(trimmed, b"voda")
        || contains_ascii_case_insensitive(trimmed, b"water")
        || contains_ascii_case_insensitive(trimmed, b"reka")
        || contains_ascii_case_insensitive(trimmed, b"river")
}

fn collect_horizontal_water_ys(vertices: &[Vertex], indices: &[u32], out_ys: &mut Vec<f32>) {
    for tri in indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            vertices.get(tri[0] as usize),
            vertices.get(tri[1] as usize),
            vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        let p0 = v0.position;
        let p1 = v1.position;
        let p2 = v2.position;
        let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let nx = e1[1] * e2[2] - e1[2] * e2[1];
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        let nz = e1[0] * e2[1] - e1[1] * e2[0];
        let len_sq = nx * nx + ny * ny + nz * nz;
        if !len_sq.is_finite() || len_sq <= 1e-10 {
            continue;
        }
        if (ny.abs() / len_sq.sqrt()) > 0.85 {
            let mean_y = (p0[1] + p1[1] + p2[1]) / 3.0;
            if mean_y.is_finite() {
                out_ys.push(mean_y);
            }
        }
    }
}

fn median_water_plane_y(water_ys: &mut [f32]) -> Option<f32> {
    if water_ys.is_empty() {
        return None;
    }
    water_ys.sort_by(f32::total_cmp);
    let mid = water_ys.len() / 2;
    let y = if water_ys.len() % 2 == 1 {
        water_ys[mid]
    } else {
        0.5 * (water_ys[mid - 1] + water_ys[mid])
    };
    y.is_finite().then_some(y)
}

fn sanitize_mirror_rgb(raw: [f32; 3]) -> [f32; 3] {
    let cleaned = raw.map(|v| {
        if v.is_finite() {
            v.clamp(0.0, 2.0)
        } else {
            0.0
        }
    });
    if cleaned[0].max(cleaned[1]).max(cleaned[2]) <= 0.001 {
        [0.92, 0.96, 1.0]
    } else {
        cleaned
    }
}

fn prepare_null_colors(
    arena: &mut ModelArena,
    frame: FrameKey,
    object: crate::i3d_object::ObjectResourceKey,
    lod: u32,
    fade: f32,
) -> Result<Option<Vec<[f32; 4]>>, String> {
    let input = {
        let permissive = arena.permissive_original_data();
        let resources = arena
            .loaded_visual_resources()
            .ok_or("Null material resource owner absent")?;
        let view = match resources.inspection_mesh_at_lod(object, lod, CAR_INSPECTION_MAX_DRAWS) {
            Ok(Some(view)) => view,
            Ok(None) => return Ok(None),
            Err(crate::loaded_visual_resources::LoadedVisualError::Backend(
                "inspection UV-only or unknown vertex layout",
            )) if permissive => return Ok(None),
            Err(e) => {
                return Err(format!("Null material frame {frame:?} geometry: {e:?}"));
            }
        };
        let skinned = matches!(
            view.visual_type,
            crate::i3d_object::ObjectVisualType::Singlemesh
                | crate::i3d_object::ObjectVisualType::Singlemorph
        );
        if !(matches!(
            view.visual_type,
            crate::i3d_object::ObjectVisualType::Plain | crate::i3d_object::ObjectVisualType::Morph
        ) || skinned)
            || !view.groups.iter().any(|g| g.material.is_none())
        {
            return Ok(None);
        }
        if view.groups.first().is_none_or(|g| g.material.is_some()) {
            return Err(format!(
                "Null material frame {frame:?} needs first-material lighting evaluation"
            ));
        }
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        if skinned {
            let pose = arena
                .owned_singlemesh_selected_vertices(frame, lod)
                .map_err(|e| format!("Null material pose frame {frame:?}: {e:?}"))?;
            if pose.len() != view.vertex_count as usize {
                return Err(format!(
                    "Null material pose/geometry extent frame {frame:?}"
                ));
            }
            for vertex in pose {
                if !vertex
                    .position
                    .into_iter()
                    .chain(vertex.normal)
                    .all(f32::is_finite)
                {
                    return Err("Nonfinite null material singlemesh pose".into());
                }
                positions.push(vertex.position);
                normals.push(vertex.normal);
            }
        } else {
            for vertex in view.vertex_bytes.as_chunks::<32>().0 {
                positions.push([word(vertex, 0)?, word(vertex, 4)?, word(vertex, 8)?]);
                normals.push([word(vertex, 12)?, word(vertex, 16)?, word(vertex, 20)?]);
            }
        }
        (positions, normals)
    };
    let sector = containing_lighting_sector(arena, frame)?
        .ok_or("Null material requires its actual containing sector")?;
    crate::null_material_lighting::null_material_vertex_lighting(
        arena,
        frame,
        sector,
        &input.0,
        &input.1,
        crate::null_material_lighting::NullMaterialLightingContext {
            fade,
            lightness: 1.,
            transparency: 1.,
            modulate_2x: true,
        },
    )
    .map(Some)
    .map_err(|e| format!("Null material frame {frame:?}: {e}"))
}
fn containing_lighting_sector(
    arena: &ModelArena,
    frame: FrameKey,
) -> Result<Option<crate::scene_ownership::SectorKey>, String> {
    let mut at = Some(frame);
    let mut seen = BTreeSet::new();
    while let Some(key) = at {
        if !seen.insert(key.0) {
            return Err("Lighting parent hierarchy is cyclic".into());
        }
        if arena.state(key).map_err(|e| e.to_string())?.kind == FrameKind::Sector {
            let sector = crate::scene_ownership::SectorKey(key);
            if let Some(scene) = arena.sector(sector).map_err(|e| e.to_string())?.scene {
                let special = arena.scene(scene).map_err(|e| e.to_string())?.sectors;
                if sector == special[3] {
                    let camera = arena
                        .scene_active_camera(scene)
                        .map_err(|e| e.to_string())?
                        .ok_or("Lighting camera absent")?;
                    return Ok(Some(
                        arena
                            .camera(camera)
                            .map_err(|e| e.to_string())?
                            .sector
                            .ok_or("Lighting camera sector absent")?,
                    ));
                }
            }
            return Ok(Some(sector));
        }
        at = arena.links(key).map_err(|e| e.to_string())?.parent;
    }
    Ok(None)
}

/// Lit m_AddFGroups/m_RenderFGroup (LS3DF62030 caller,28d40 draw) use
/// material texture flags for queue/blend/cull but never ordinary diffuse or
/// opacity multiplication. Stage alpha SELECTARG1 takes the base texture.
fn constructed_lit_material(
    material: &crate::visual_resources::I3dMaterial,
    has_texture: bool,
    center: [f32; 3],
) -> Result<lhr_render::RenderMaterial, String> {
    use lhr_render::{AlphaMode, MaterialQueue, OriginalMaterial, RenderMaterial};
    if !center.into_iter().all(f32::is_finite) {
        return Err("Constructed lit sort center is nonfinite".into());
    }
    let flags = material.flags;
    let alpha = if flags & 0x80000000 != 0 {
        AlphaMode::Additive
    } else if flags & 0x40000000 != 0 {
        if material.emissive.iter().any(|v| v.to_bits() != 0) {
            AlphaMode::Additive
        } else {
            AlphaMode::Blend
        }
    } else if flags & 0x20000000 != 0 {
        AlphaMode::ColorKey
    } else {
        AlphaMode::Opaque
    };
    let queue = if !has_texture {
        MaterialQueue::Opaque
    } else if flags & 0xc0000000 != 0 {
        MaterialQueue::Transparent
    } else if flags & 0x20000000 != 0 {
        MaterialQueue::ColorKey
    } else {
        MaterialQueue::Opaque
    };
    Ok(RenderMaterial::Original(OriginalMaterial {
        color: [1.; 4],
        alpha,
        queue,
        has_texture,
        color_key_reference: 200,
        two_sided: flags & 0x10000000 != 0,
        front_face: source_ccw_cull_front_face(SourceIndexOrder::Retained),
        visual_z_bias: false,
        sort_center: center,
    }))
}

/// The admitted static branch is witnessed from the actual containing sector's
/// light list. Any enabled dynamic-LM light requires real PrepareLights support.
fn no_dynamic_lm_lights(arena: &ModelArena, frame: FrameKey) -> Result<bool, String> {
    let mut at = Some(frame);
    let mut seen = BTreeSet::new();
    while let Some(key) = at {
        if !seen.insert(key.0) {
            return Err("Lighting parent hierarchy is cyclic".into());
        }
        if arena.state(key).map_err(|e| e.to_string())?.kind == FrameKind::Sector {
            let mut sector = crate::scene_ownership::SectorKey(key);
            let s = arena.sector(sector).map_err(|e| e.to_string())?;
            if let Some(scene) = s.scene {
                if arena.scene(scene).map_err(|e| e.to_string())?.sectors[3] == sector {
                    let camera = arena
                        .scene_active_camera(scene)
                        .map_err(|e| e.to_string())?
                        .ok_or("Near lighting camera absent")?;
                    sector = arena
                        .camera(camera)
                        .map_err(|e| e.to_string())?
                        .sector
                        .ok_or("Near lighting camera sector absent")?;
                }
            }
            for &light in &arena.sector(sector).map_err(|e| e.to_string())?.lights {
                let state = arena.light(light).map_err(|e| e.to_string())?;
                if !state.intensity.is_finite() {
                    return Err("Sector dynamic light intensity is nonfinite".into());
                }
                if state.mode & 0x10 != 0
                    && arena.state(light).map_err(|e| e.to_string())?.flags & 1 != 0
                    && state.intensity.to_bits() & 0x7fff_ffff >= 0x322bcc77
                    && matches!(state.light_type, 1..=4)
                {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        at = arena.links(key).map_err(|e| e.to_string())?.parent;
    }
    // Explicit standalone model inspection has no sector lights.
    Ok(true)
}

/// Stable cache key identifying a GPU-resident static/skinned mesh group or mirror
/// quad across frames and frustum culling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StaticMeshKey {
    VisualGroup {
        vb_handle: u64,
        vb_base: u32,
        vb_revision: u64,
        vertex_count: u32,
        ib_handle: u64,
        ib_base: u32,
        ib_revision: u64,
        index_count: u32,
        uv_offset_bits: [u32; 2],
        texture_ptr: u64,
        lighting_revision: u64,
        skin_source_id: u64,
    },
    Mirror {
        frame_id: u32,
        texture_ptr: u64,
    },
}

/// One-time local-space mesh upload payload emitted only on a resident cache miss.
pub struct ResidentMeshPayload {
    pub vertices: Vec<lhr_render::Vertex>,
    pub indices: Vec<u32>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub skin_weights: Option<Vec<lhr_render::SkinWeightVertex>>,
    pub texture: Option<Arc<lhr_render::Texture>>,
    pub lighting: Option<lhr_render::MeshLighting>,
    pub water_local_y: Option<f32>,
    pub env_map: Option<lhr_render::MeshEnvMap>,
}

/// Per-frame GPU-resident draw item. On cache hits (`payload == None`), no CPU
/// vertex unpacking, index unpacking, normal transforms, or vertex allocations occur.
pub struct ResidentDrawItem {
    pub key: StaticMeshKey,
    pub payload: Option<ResidentMeshPayload>,
    pub dynamic_vertices: Option<Vec<lhr_render::Vertex>>,
    pub dynamic_lighting: Option<lhr_render::MeshLighting>,
    pub model: glam::Mat4,
    pub normal_matrix: glam::Mat4,
    pub bone_offset: u32,
    pub bone_count: u32,
    pub material: lhr_render::RenderMaterial,
    pub reflection: (f32, [f32; 3]),
    pub suppress_baked_lighting: bool,
    pub world_bounding_sphere: Option<[f32; 4]>,
    pub frame: FrameKey,
    pub is_water_candidate: bool,
    pub is_planar_reflector: bool,
    pub no_fog: bool,
}

impl ResidentDrawItem {
    /// Convert this draw item into an [`lhr_render::DrawInstance`] once its
    /// [`StaticMeshKey`] has been resolved to a GPU [`lhr_render::ResidentMeshId`].
    pub fn to_draw_instance(&self, mesh: lhr_render::ResidentMeshId) -> lhr_render::DrawInstance {
        let (strength, tint) = self.reflection;
        let strength = if strength.is_finite() {
            strength.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tint = tint.map(|c| {
            if c.is_finite() {
                c.clamp(0.0, 2.0)
            } else {
                1.0
            }
        });
        lhr_render::DrawInstance {
            mesh,
            model: self.model,
            normal_matrix: Some(self.normal_matrix),
            material: self.material,
            reflection: [tint[0], tint[1], tint[2], strength],
            bone_offset: self.bone_offset,
            bone_count: self.bone_count,
            suppress_baked_lighting: self.suppress_baked_lighting,
            world_bounding_sphere: self.world_bounding_sphere,
            is_planar_reflector: self.is_planar_reflector,
            no_fog: self.no_fog,
        }
    }
}

/// Full 3-pass GPU-resident scene snapshot with shared bone palette and O(N_draws)
/// world bounds. Each pass (`backdrop`, `main`, `near`) carries its GPU view-projection
/// matrix and indices into [`Self::draws`].
pub struct ResidentSceneSnapshot {
    pub viewport: [u32; 4],
    pub initial_cull: Option<lhr_render::FrontFace>,
    pub draws: Vec<ResidentDrawItem>,
    pub bone_palette: Vec<lhr_render::GpuBoneMatrixPair>,
    pub backdrop: lhr_render::SceneRenderPass,
    pub main: lhr_render::SceneRenderPass,
    pub near: lhr_render::SceneRenderPass,
    pub world_bounds_gpu: Option<([f32; 3], [f32; 3])>,
    pub detected_water_plane_y: Option<f32>,
    pub detected_mirror_plane: Option<DetectedMirrorPlane>,
    pub projectors: Vec<(lhr_render::SceneProjector, Option<Arc<lhr_render::Texture>>)>,
    pub draw_frames: Vec<FrameKey>,
}

impl ResidentSceneSnapshot {
    /// Materialize a ready-to-render [`lhr_render::ResidentSceneFrame`] once the
    /// host cache has resolved each draw's [`StaticMeshKey`] into a
    /// [`lhr_render::ResidentMeshId`], moving `bone_palette` without cloning.
    pub fn into_resident_scene_frame(
        self,
        mesh_ids: &[lhr_render::ResidentMeshId],
    ) -> Result<lhr_render::ResidentSceneFrame, String> {
        if mesh_ids.len() != self.draws.len() {
            return Err(format!(
                "Resident mesh id count {} does not match draw count {}",
                mesh_ids.len(),
                self.draws.len()
            ));
        }
        let build_pass =
            |pass: &lhr_render::SceneRenderPass| -> Result<lhr_render::ResidentScenePass, String> {
                let mut instances = Vec::with_capacity(pass.draws.len());
                for &idx in &pass.draws {
                    let draw = self
                        .draws
                        .get(idx)
                        .ok_or("Resident scene pass draw index out of range")?;
                    instances.push(draw.to_draw_instance(mesh_ids[idx]));
                }
                Ok(lhr_render::ResidentScenePass {
                    view_projection: pass.view_projection,
                    draws: instances,
                })
            };
        Ok(lhr_render::ResidentSceneFrame {
            viewport: self.viewport,
            initial_cull: self.initial_cull,
            backdrop: build_pass(&self.backdrop)?,
            main: build_pass(&self.main)?,
            near: build_pass(&self.near)?,
            bones: self.bone_palette,
        })
    }

    /// Borrowed counterpart of [`Self::into_resident_scene_frame`].
    pub fn to_resident_scene_frame(
        &self,
        mesh_ids: &[lhr_render::ResidentMeshId],
    ) -> Result<lhr_render::ResidentSceneFrame, String> {
        if mesh_ids.len() != self.draws.len() {
            return Err(format!(
                "Resident mesh id count {} does not match draw count {}",
                mesh_ids.len(),
                self.draws.len()
            ));
        }
        let build_pass =
            |pass: &lhr_render::SceneRenderPass| -> Result<lhr_render::ResidentScenePass, String> {
                let mut instances = Vec::with_capacity(pass.draws.len());
                for &idx in &pass.draws {
                    let draw = self
                        .draws
                        .get(idx)
                        .ok_or("Resident scene pass draw index out of range")?;
                    instances.push(draw.to_draw_instance(mesh_ids[idx]));
                }
                Ok(lhr_render::ResidentScenePass {
                    view_projection: pass.view_projection,
                    draws: instances,
                })
            };
        Ok(lhr_render::ResidentSceneFrame {
            viewport: self.viewport,
            initial_cull: self.initial_cull,
            backdrop: build_pass(&self.backdrop)?,
            main: build_pass(&self.main)?,
            near: build_pass(&self.near)?,
            bones: self.bone_palette.clone(),
        })
    }
}

pub(crate) struct ResidentSnapshotShared<'a> {
    pub(crate) previous_images: &'a InspectionImages,
    pub(crate) current_images: &'a mut InspectionImages,
    pub(crate) atlas_textures: &'a mut BTreeMap<(usize, u64), Arc<Texture>>,
    pub(crate) bone_palette: &'a mut Vec<lhr_render::GpuBoneMatrixPair>,
    pub(crate) bytes: &'a mut usize,
}

pub(crate) struct ResidentPassCapture {
    pub(crate) draws: Vec<ResidentDrawItem>,
    pub(crate) draw_frames: Vec<FrameKey>,
    pub(crate) world_bounds_gpu: Option<([f32; 3], [f32; 3])>,
    pub(crate) detected_water_plane_y: Option<f32>,
    pub(crate) detected_mirror_plane: Option<DetectedMirrorPlane>,
    pub(crate) projectors: Vec<(lhr_render::SceneProjector, Option<Arc<lhr_render::Texture>>)>,
}

enum ResidentSkinMode {
    None,
    Gpu {
        bone_offset: u32,
        bone_count: u32,
        world_bounding_sphere: Option<[f32; 4]>,
        morphed_vertices: Option<Vec<lhr_assets::Vertex>>,
        is_singlemorph: bool,
    },
    CpuFallback,
}

struct PreparedResidentFrame {
    frame: FrameKey,
    object: crate::i3d_object::ObjectResourceKey,
    model: glam::Mat4,
    normal_matrix: glam::Mat4,
    center: [f32; 3],
    bound_bbox_pc: [[f32; 3]; 2],
    lod_index: u32,
    fade: f32,
    no_dynamic_lm: bool,
    null_colors: Option<Vec<[f32; 4]>>,
    billboard_colors: Option<Vec<[f32; 4]>>,
    skin_mode: ResidentSkinMode,
}

fn world_smatrix_to_gpu_model(world: &crate::native_transform::SMatrix) -> glam::Mat4 {
    let e = &world.elements;
    let m = glam::Mat4::from_cols(
        glam::Vec4::new(e[0], e[1], e[2], 0.0),
        glam::Vec4::new(e[4], e[5], e[6], 0.0),
        glam::Vec4::new(e[8], e[9], e[10], 0.0),
        glam::Vec4::new(e[12], e[13], e[14], 1.0),
    );
    glam::Mat4::from_scale(glam::Vec3::new(1.0, 1.0, -1.0)) * m
}

fn sanitize_local_normal(raw: [f32; 3]) -> [f32; 3] {
    if !raw.into_iter().all(f32::is_finite) {
        return [0.0, 1.0, 0.0];
    }
    let v = glam::Vec3::from_array(raw);
    let len_sq = v.length_squared();
    if !len_sq.is_finite() || len_sq <= 1e-12 {
        return [0.0, 1.0, 0.0];
    }
    let unit = v / len_sq.sqrt();
    if !unit.is_finite() {
        [0.0, 1.0, 0.0]
    } else {
        unit.to_array()
    }
}

fn normalize_f32_bits(value: f32) -> u32 {
    if value == 0.0 {
        0.0_f32.to_bits()
    } else {
        value.to_bits()
    }
}

fn mix64(mut h: u64, values: &[u64]) -> u64 {
    for &v in values {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    h
}

#[allow(clippy::too_many_arguments)]
fn resident_texture_identity(
    texture_identity: Option<crate::visual_resources::TextureKey>,
    pixels: Option<&Arc<CpuTexturePixels>>,
    flags: u32,
    lit: bool,
    keyed: bool,
    env_texture_identity: Option<crate::visual_resources::TextureKey>,
    env_pixels: Option<&Arc<CpuTexturePixels>>,
    env_alpha_bits: u32,
) -> u64 {
    let repeat_u = flags & 0x10000 == 0;
    let repeat_v = flags & 0x20000 == 0;
    let mode_bits = u64::from(repeat_u)
        | (u64::from(repeat_v) << 1)
        | (u64::from(lit) << 2)
        | (u64::from(keyed) << 3)
        | (u64::from(flags & 0x77ff) << 4);
    mix64(
        0xcbf2_9ce4_8422_2325,
        &[
            texture_identity.map_or(0, |k| k.0),
            pixels.map_or(0, |p| Arc::as_ptr(p) as u64),
            mode_bits,
            env_texture_identity.map_or(0, |k| k.0),
            env_pixels.map_or(0, |p| Arc::as_ptr(p) as u64),
            u64::from(env_alpha_bits),
        ],
    )
}

fn lightmap_lighting_revision(atlas_ptr: u64, atlas_rev: u64, has_texture: bool) -> u64 {
    let h = mix64(
        0xcbf2_9ce4_8422_2325,
        &[atlas_ptr, atlas_rev, u64::from(has_texture)],
    );
    // Tag top 2 bits = 0b11, bit 0 = 0 so it never collides with unlit (0),
    // billboard (1<<62), null-material (2<<62), or static saved vertex colors ((3<<62)|1).
    (3u64 << 62) | (h & 0x3fff_ffff_ffff_fffe)
}

fn shared_skin_source_id(arena: &ModelArena, frame: FrameKey, lod_index: u32) -> u64 {
    let (source_ptr, source_idx) = arena
        .frame(frame)
        .ok()
        .map(|f| {
            (
                f.source.as_ref().map_or(0u64, |s| Arc::as_ptr(s) as u64),
                f.source_index.unwrap_or(usize::MAX) as u64,
            )
        })
        .unwrap_or((0, u64::from(frame.0)));
    let h = mix64(
        0xcbf2_9ce4_8422_2325,
        &[source_ptr, source_idx, u64::from(lod_index)],
    );
    // Bit 63 = 0 (shared skin namespace), bit 0 = 1 (never 0 / unskinned).
    (h & 0x7fff_ffff_ffff_fffe) | 1
}

fn accumulate_pc_bbox_into_gpu(
    gpu_min: &mut glam::Vec3,
    gpu_max: &mut glam::Vec3,
    pc_min: [f32; 3],
    pc_max: [f32; 3],
) {
    if !pc_min.into_iter().chain(pc_max).all(f32::is_finite) {
        return;
    }
    if pc_min[0] > pc_max[0] || pc_min[1] > pc_max[1] || pc_min[2] > pc_max[2] {
        return;
    }
    let g_min = glam::Vec3::new(pc_min[0], pc_min[1], -pc_max[2]);
    let g_max = glam::Vec3::new(pc_max[0], pc_max[1], -pc_min[2]);
    *gpu_min = gpu_min.min(g_min);
    *gpu_max = gpu_max.max(g_max);
}

fn pc_bbox_to_gpu_bounding_sphere(pc_min: [f32; 3], pc_max: [f32; 3]) -> Option<[f32; 4]> {
    if !pc_min.into_iter().chain(pc_max).all(f32::is_finite) {
        return None;
    }
    if pc_min[0] > pc_max[0] || pc_min[1] > pc_max[1] || pc_min[2] > pc_max[2] {
        return None;
    }
    let cx = 0.5 * (pc_min[0] + pc_max[0]);
    let cy = 0.5 * (pc_min[1] + pc_max[1]);
    let cz = -0.5 * (pc_min[2] + pc_max[2]);
    let dx = pc_max[0] - pc_min[0];
    let dy = pc_max[1] - pc_min[1];
    let dz = pc_max[2] - pc_min[2];
    let radius = 0.5 * (dx * dx + dy * dy + dz * dz).sqrt();
    ([cx, cy, cz, radius].into_iter().all(f32::is_finite) && radius >= 0.0)
        .then_some([cx, cy, cz, radius])
}

fn collect_horizontal_water_ys_local_and_world(
    vertices: &[Vertex],
    indices: &[u32],
    model: glam::Mat4,
    out_world_ys: &mut Vec<f32>,
) -> Option<f32> {
    let mut local_ys = Vec::new();
    for tri in indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            vertices.get(tri[0] as usize),
            vertices.get(tri[1] as usize),
            vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        let lp0 = v0.position;
        let lp1 = v1.position;
        let lp2 = v2.position;
        let le1 = [lp1[0] - lp0[0], lp1[1] - lp0[1], lp1[2] - lp0[2]];
        let le2 = [lp2[0] - lp0[0], lp2[1] - lp0[1], lp2[2] - lp0[2]];
        let lnx = le1[1] * le2[2] - le1[2] * le2[1];
        let lny = le1[2] * le2[0] - le1[0] * le2[2];
        let lnz = le1[0] * le2[1] - le1[1] * le2[0];
        let llen_sq = lnx * lnx + lny * lny + lnz * lnz;
        if llen_sq.is_finite() && llen_sq > 1e-10 && (lny.abs() / llen_sq.sqrt()) > 0.85 {
            let mean_ly = (lp0[1] + lp1[1] + lp2[1]) / 3.0;
            if mean_ly.is_finite() {
                local_ys.push(mean_ly);
            }
        }
        let wp0 = model.transform_point3(glam::Vec3::from_array(lp0));
        let wp1 = model.transform_point3(glam::Vec3::from_array(lp1));
        let wp2 = model.transform_point3(glam::Vec3::from_array(lp2));
        let we1 = wp1 - wp0;
        let we2 = wp2 - wp0;
        let wn = we1.cross(we2);
        let wlen_sq = wn.length_squared();
        if wlen_sq.is_finite() && wlen_sq > 1e-10 && (wn.y.abs() / wlen_sq.sqrt()) > 0.85 {
            let mean_wy = (wp0.y + wp1.y + wp2.y) / 3.0;
            if mean_wy.is_finite() {
                out_world_ys.push(mean_wy);
            }
        }
    }
    median_water_plane_y(&mut local_ys)
}

fn push_cached_water_bound_y(bbox_pc: [[f32; 3]; 2], out_world_ys: &mut Vec<f32>) {
    let [lo, hi] = bbox_pc;
    if !lo.into_iter().chain(hi).all(f32::is_finite) {
        return;
    }
    let dx = (hi[0] - lo[0]).abs();
    let dy = (hi[1] - lo[1]).abs();
    let dz = (hi[2] - lo[2]).abs();
    if dy <= 1.5 || dy <= 0.25 * dx.max(dz) {
        let mid_y = 0.5 * (lo[1] + hi[1]);
        if mid_y.is_finite() {
            out_world_ys.push(mid_y);
        }
    }
}

/// Snapshot a visible subtree into GPU-resident draw items (LOD0, standalone/test entry point).
pub fn snapshot_resident_arena_tree(
    arena: &mut ModelArena,
    root: FrameKey,
    is_resident: &mut impl FnMut(StaticMeshKey) -> bool,
) -> Result<ResidentSceneSnapshot, String> {
    let presentation = arena.presentation_lighting.get_mut();
    presentation.prune();
    let previous_images = std::mem::take(&mut presentation.color_images);
    let mut current_images = InspectionImages::default();
    let mut atlas_textures = BTreeMap::new();
    let mut bone_palette = Vec::new();
    let mut bytes = 0usize;
    let capture = {
        let mut shared = ResidentSnapshotShared {
            previous_images: &previous_images,
            current_images: &mut current_images,
            atlas_textures: &mut atlas_textures,
            bone_palette: &mut bone_palette,
            bytes: &mut bytes,
        };
        snapshot_resident_frames_into(arena, &[root], true, None, None, is_resident, &mut shared)?
    };
    arena.presentation_lighting.get_mut().color_images = current_images;
    let draw_count = capture.draws.len();
    Ok(ResidentSceneSnapshot {
        viewport: [0; 4],
        initial_cull: None,
        draws: capture.draws,
        bone_palette,
        backdrop: lhr_render::SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: Vec::new(),
        },
        main: lhr_render::SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: (0..draw_count).collect(),
        },
        near: lhr_render::SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: Vec::new(),
        },
        world_bounds_gpu: capture.world_bounds_gpu,
        detected_water_plane_y: capture.detected_water_plane_y,
        detected_mirror_plane: capture.detected_mirror_plane,
        projectors: capture.projectors,
        draw_frames: capture.draw_frames,
    })
}

/// Snapshot visibility-selected frames into GPU-resident draw items using the
/// active LOD view and camera (for billboards). On cache hits (`is_resident(key) == true`),
/// static geometry skips CPU vertex unpacking, index unpacking, and vertex transforms.
pub fn snapshot_resident_frames_with_view_and_camera(
    arena: &mut ModelArena,
    frames: &[FrameKey],
    view: crate::inspection_lod::InspectionLodView,
    camera: crate::frame_camera::CameraKey,
    is_resident: &mut impl FnMut(StaticMeshKey) -> bool,
) -> Result<ResidentSceneSnapshot, String> {
    let presentation = arena.presentation_lighting.get_mut();
    presentation.prune();
    let previous_images = std::mem::take(&mut presentation.color_images);
    let mut current_images = InspectionImages::default();
    let mut atlas_textures = BTreeMap::new();
    let mut bone_palette = Vec::new();
    let mut bytes = 0usize;
    let capture = {
        let mut shared = ResidentSnapshotShared {
            previous_images: &previous_images,
            current_images: &mut current_images,
            atlas_textures: &mut atlas_textures,
            bone_palette: &mut bone_palette,
            bytes: &mut bytes,
        };
        snapshot_resident_frames_into(
            arena,
            frames,
            false,
            Some(view),
            Some(camera),
            is_resident,
            &mut shared,
        )?
    };
    arena.presentation_lighting.get_mut().color_images = current_images;
    let draw_count = capture.draws.len();
    Ok(ResidentSceneSnapshot {
        viewport: [0; 4],
        initial_cull: None,
        draws: capture.draws,
        bone_palette,
        backdrop: lhr_render::SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: Vec::new(),
        },
        main: lhr_render::SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: (0..draw_count).collect(),
        },
        near: lhr_render::SceneRenderPass {
            view_projection: glam::Mat4::IDENTITY,
            draws: Vec::new(),
        },
        world_bounds_gpu: capture.world_bounds_gpu,
        detected_water_plane_y: capture.detected_water_plane_y,
        detected_mirror_plane: capture.detected_mirror_plane,
        projectors: capture.projectors,
        draw_frames: capture.draw_frames,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn snapshot_resident_frames_into(
    arena: &mut ModelArena,
    roots: &[FrameKey],
    recursive: bool,
    view: Option<crate::inspection_lod::InspectionLodView>,
    camera: Option<crate::frame_camera::CameraKey>,
    is_resident: &mut impl FnMut(StaticMeshKey) -> bool,
    shared: &mut ResidentSnapshotShared<'_>,
) -> Result<ResidentPassCapture, String> {
    let mut pending: Vec<_> = roots.iter().copied().rev().collect();
    let mut seen = BTreeSet::new();
    let mut frames = Vec::new();
    let mut mirror_frames = Vec::new();
    let mut projector_frames = Vec::new();
    let mut world_bounds_min = glam::Vec3::splat(f32::INFINITY);
    let mut world_bounds_max = glam::Vec3::splat(f32::NEG_INFINITY);
    let r_z = glam::Mat4::from_scale(glam::Vec3::new(1.0, 1.0, -1.0));

    while let Some(frame) = pending.pop() {
        if !seen.insert(frame.0) || seen.len() > 65536 {
            return Err("Car inspection hierarchy is cyclic or exceeds its frame budget".into());
        }
        let state = *arena.state(frame).map_err(|e| e.to_string())?;
        if state.flags & 1 == 0 {
            continue;
        }
        let mut child = if recursive {
            arena.links(frame).map_err(|e| e.to_string())?.child
        } else {
            None
        };
        let mut siblings = BTreeSet::new();
        while let Some(key) = child {
            if !siblings.insert(key.0) || siblings.len() > 65536 {
                return Err("Car inspection child links are cyclic".into());
            }
            child = arena.links(key).map_err(|e| e.to_string())?.next;
            pending.push(key);
        }
        if matches!(state.kind, FrameKind::Mesh | FrameKind::Singlemesh) {
            if view.is_some()
                && (state.flags & 0x400 != 0 || state.visual_flags & (0x10 | 0x10000) != 0)
            {
                return Err("Camera LOD callback/texture-driven/proxy domain unavailable".into());
            }
            let object = arena
                .frame_object_resources(frame)
                .map_err(|e| e.to_string())?
                .ok_or("Car mesh has no owned CPU resources")?;
            let visual_type = arena
                .loaded_visual_resources()
                .ok_or("Car CPU resource owner unavailable")?
                .objects()
                .object(object)
                .map_err(|e| format!("Live visual class frame {frame:?}: {e:?}"))?
                .visual_type();
            let billboard = visual_type == crate::i3d_object::ObjectVisualType::Billboard;
            let is_world_space = state.visual_flags & 0x40 != 0;
            if is_world_space
                && !matches!(
                    visual_type,
                    crate::i3d_object::ObjectVisualType::Plain
                        | crate::i3d_object::ObjectVisualType::LitUnconstructed
                )
            {
                return Err(format!(
                    "World-space {visual_type:?} presentation unavailable frame {frame:?}"
                ));
            }
            let ordinary_world = if billboard {
                None
            } else {
                Some(
                    arena
                        .visual_render_matrix(frame)
                        .map_err(|e| e.to_string())?,
                )
            };
            let bound = arena.hr_bound_volume_w(frame).map_err(|e| e.to_string())?;
            let center = [bound.center[0], bound.center[1], -bound.center[2]];
            let (lod_index, fade) = if let Some(view) = view {
                let own = arena
                    .visual_world_bounds(frame)
                    .map_err(|e| e.to_string())?;
                let distance_squared = view.distance_squared(own.center)?;
                let world_scale = arena.state(frame).map_err(|e| e.to_string())?.world_scale;
                let resources = arena
                    .loaded_visual_resources_mut()
                    .ok_or("LOD CPU resource owner absent")?;
                let selected = if billboard {
                    resources.select_billboard_render_lod(
                        object,
                        distance_squared,
                        view.rs_lod_quality,
                        world_scale,
                        state.flags,
                        state.visual_flags,
                    )
                } else {
                    resources.select_render_lod(
                        object,
                        distance_squared,
                        view.rs_lod_quality,
                        world_scale,
                        state.flags,
                        state.visual_flags,
                    )
                }
                .map_err(|e| format!("Live visual LOD frame {frame:?}: {e:?}"))?;
                match selected {
                    crate::loaded_visual_resources::RenderLodSelection::Selected {
                        index,
                        fade,
                    } => (index, fade),
                    crate::loaded_visual_resources::RenderLodSelection::Culled { .. } => continue,
                    crate::loaded_visual_resources::RenderLodSelection::Missing { .. } => continue,
                }
            } else {
                (0, 1.)
            };
            let mut accumulated_from_skin = false;
            let skin_mode = if state.kind == FrameKind::Singlemesh {
                let permissive = arena.permissive_original_data();
                let (should_skip, use_gpu_skin, is_singlemorph) = {
                    let resources = arena
                        .loaded_visual_resources()
                        .ok_or("Car CPU resource owner unavailable")?;
                    match resources.inspection_mesh_at_lod_for_group(
                        object,
                        lod_index,
                        CAR_INSPECTION_MAX_DRAWS,
                        usize::MAX,
                    ) {
                        Ok(Some(v)) => {
                            let has_null_mat = v.groups.iter().any(|g| g.material.is_none());
                            let is_sm =
                                v.visual_type == crate::i3d_object::ObjectVisualType::Singlemorph;
                            let is_skinned_type = matches!(
                                v.visual_type,
                                crate::i3d_object::ObjectVisualType::Singlemesh
                                    | crate::i3d_object::ObjectVisualType::Singlemorph
                            );
                            (v.groups.is_empty(), is_skinned_type && !has_null_mat, is_sm)
                        }
                        Ok(None) => (true, false, false),
                        Err(crate::loaded_visual_resources::LoadedVisualError::Backend(
                            "inspection UV-only or unknown vertex layout",
                        )) if permissive => (true, false, false),
                        Err(e) => {
                            return Err(format!(
                                "Canonical CPU geometry frame {frame:?} LOD{lod_index}: {e:?}"
                            ));
                        }
                    }
                };
                if should_skip {
                    continue;
                }
                if use_gpu_skin {
                    let palette = arena
                        .prepare_singlemesh_gpu_palette(frame, lod_index)
                        .map_err(|e| {
                            format!("Selected singlemesh GPU palette frame {frame:?}: {e:?}")
                        })?;
                    let bone_offset = u32::try_from(shared.bone_palette.len())
                        .map_err(|_| "Resident bone palette offset overflow")?;
                    let bone_count = u32::try_from(palette.bones.len())
                        .map_err(|_| "Resident bone palette count overflow")?;
                    shared.bone_palette.reserve(palette.bones.len());
                    for b in &palette.bones {
                        shared
                            .bone_palette
                            .push(lhr_render::GpuBoneMatrixPair::from_pos_and_norm(
                                glam::Mat4::from_cols_array_2d(&b.pos_mat),
                                glam::Mat4::from_cols_array_2d(&b.norm_mat),
                            ));
                    }
                    let world_bounding_sphere = palette.world_bounds_pc.and_then(|(wmin, wmax)| {
                        accumulate_pc_bbox_into_gpu(
                            &mut world_bounds_min,
                            &mut world_bounds_max,
                            wmin,
                            wmax,
                        );
                        accumulated_from_skin = true;
                        pc_bbox_to_gpu_bounding_sphere(wmin, wmax)
                    });
                    ResidentSkinMode::Gpu {
                        bone_offset,
                        bone_count,
                        world_bounding_sphere,
                        morphed_vertices: palette.morphed_vertices,
                        is_singlemorph,
                    }
                } else {
                    arena
                        .prepare_owned_selected_singlemesh_lod(frame, lod_index)
                        .map_err(|e| format!("Selected singlemesh pose frame {frame:?}: {e:?}"))?;
                    ResidentSkinMode::CpuFallback
                }
            } else {
                ResidentSkinMode::None
            };
            if !accumulated_from_skin {
                accumulate_pc_bbox_into_gpu(
                    &mut world_bounds_min,
                    &mut world_bounds_max,
                    bound.bbox[0],
                    bound.bbox[1],
                );
            }
            arena
                .prepare_owned_selected_morph_lod(frame, lod_index)
                .map_err(|e| format!("Selected morph geometry frame {frame:?}: {e:?}"))?;
            arena
                .loaded_visual_resources_mut()
                .ok_or("Saved lighting resource owner unavailable")?
                .prepare_saved_lit_storage(object, lod_index)
                .map_err(|e| {
                    format!(
                        "Selected saved lighting preparation frame {frame:?} LOD{lod_index}: {e:?}"
                    )
                })?;
            let matrix = if billboard {
                let camera = camera.ok_or("Billboard requires active Scene camera")?;
                arena
                    .billboard_render_matrix(frame, camera)
                    .map_err(|e| format!("Billboard render matrix frame {frame:?}: {e:?}"))?
            } else {
                ordinary_world.ok_or("Ordinary visual world matrix absent")?
            };
            let (model, normal_matrix) = if is_world_space {
                (r_z, r_z)
            } else {
                let model = world_smatrix_to_gpu_model(&matrix);
                if !model.is_finite() {
                    return Err("Car world transform outside verified arithmetic domain".into());
                }
                let nmat = r_z * glam::Mat4::from_mat3(compute_world_normal_matrix(&matrix));
                let normal_matrix = if nmat.is_finite() { nmat } else { r_z };
                (model, normal_matrix)
            };
            let (no_dynamic_lm, null_colors, billboard_colors) = if billboard {
                let (positions, normals) = {
                    let resources = arena
                        .loaded_visual_resources()
                        .ok_or("Billboard selected resource owner unavailable")?;
                    let view = resources
                        .inspection_mesh_at_lod(object, lod_index, CAR_INSPECTION_MAX_DRAWS)
                        .map_err(|e| format!("Billboard selected geometry: {e:?}"))?
                        .ok_or("Billboard selected LOD has no geometry")?;
                    let mut positions = Vec::new();
                    let mut normals = Vec::new();
                    for vertex in view.vertex_bytes.chunks_exact(view.vertex_stride) {
                        positions.push([word(vertex, 0)?, word(vertex, 4)?, word(vertex, 8)?]);
                        normals.push([word(vertex, 12)?, word(vertex, 16)?, word(vertex, 20)?]);
                    }
                    if positions.len() != view.vertex_count as usize {
                        return Err("Billboard selected vertex extent unavailable".into());
                    }
                    (positions, normals)
                };
                let sector = containing_lighting_sector(arena, frame)?
                    .ok_or("Billboard lighting sector unavailable")?;
                let colors = crate::null_material_lighting::billboard_vertex_lighting(
                    arena, frame, sector, matrix, &positions, &normals, fade,
                )
                .map_err(|e| format!("Billboard draw-matrix lighting: {e}"))?;
                (true, None, Some(colors))
            } else {
                let null_colors = if matches!(skin_mode, ResidentSkinMode::Gpu { .. }) {
                    None
                } else {
                    prepare_null_colors(arena, frame, object, lod_index, fade)?
                };
                (no_dynamic_lm_lights(arena, frame)?, null_colors, None)
            };
            frames.push(PreparedResidentFrame {
                frame,
                object,
                model,
                normal_matrix,
                center,
                bound_bbox_pc: bound.bbox,
                lod_index,
                fade,
                no_dynamic_lm,
                null_colors,
                billboard_colors,
                skin_mode,
            });
        } else if state.kind == FrameKind::Projector {
            projector_frames.push(frame);
        } else if arena
            .frame(frame)
            .map_err(|e| e.to_string())?
            .mirror
            .is_some()
        {
            mirror_frames.push(frame);
        }
    }

    if frames.is_empty() && mirror_frames.is_empty() && projector_frames.is_empty() {
        return Ok(ResidentPassCapture {
            draws: Vec::new(),
            draw_frames: Vec::new(),
            world_bounds_gpu: None,
            detected_water_plane_y: None,
            detected_mirror_plane: None,
            projectors: Vec::new(),
        });
    }

    let mut draws = Vec::new();
    let mut draw_frames = Vec::new();
    let mut water_plane_ys = Vec::new();
    let mut mirror_planes = Vec::new();
    let mut projectors = Vec::new();

    for mut prepared in frames {
        let frame = prepared.frame;
        let object = prepared.object;
        let lod_index = prepared.lod_index;
        let visual_flags = arena.state(frame).map_err(|e| e.to_string())?.visual_flags;
        let visual_z_bias = visual_flags & 0x100 != 0;
        let no_fog = visual_flags & crate::frame_mirror::VISF_NO_FOG != 0;
        let frame_is_water = arena
            .frame_name_or_empty(frame)
            .ok()
            .is_some_and(is_water_name_bytes);

        let (material_accesses, visual_type, billboard, lit, vertex_count, object_vertex_alpha) = {
            let permissive = arena.permissive_original_data();
            let resources = arena
                .loaded_visual_resources()
                .ok_or("Car CPU resource owner unavailable")?;
            let view = match resources.inspection_mesh_at_lod_for_group(
                object,
                lod_index,
                CAR_INSPECTION_MAX_DRAWS - draws.len(),
                usize::MAX,
            ) {
                Ok(Some(view)) => view,
                Ok(None) => continue,
                Err(crate::loaded_visual_resources::LoadedVisualError::Backend(
                    "inspection UV-only or unknown vertex layout",
                )) if permissive => continue,
                Err(e) => {
                    return Err(format!(
                        "Canonical CPU geometry frame {frame:?} LOD{lod_index}: {e:?}"
                    ));
                }
            };
            let material_accesses = view
                .groups
                .iter()
                .map(|group| {
                    let base = group
                        .material_key
                        .filter(|_| group.material.is_some_and(|m| m.flags & 0x40000 != 0));
                    let env = group.material_key.filter(|_| {
                        group.material.is_some_and(|m| {
                            m.flags & 0x0400_0000 != 0
                                && m.animation.as_ref().is_some_and(|anim| {
                                    anim.env_textures.len() >= 2
                                        && anim.env_textures.iter().any(Option::is_some)
                                })
                        })
                    });
                    (base, env)
                })
                .collect::<Vec<_>>();
            if material_accesses.is_empty() {
                continue;
            }
            if !view.uv_offset.into_iter().all(f32::is_finite) {
                return Err("Car material or UV offset is nonfinite".into());
            }
            let billboard = view.visual_type == crate::i3d_object::ObjectVisualType::Billboard;
            let lit = view.visual_type == crate::i3d_object::ObjectVisualType::LitUnconstructed;
            let object_vertex_alpha = if !billboard && !lit {
                Some(crate::presentation_material::packed_object_vertex_alpha(
                    view.groups.first().and_then(|group| group.material),
                    prepared.fade,
                )?)
            } else {
                None
            };
            (
                material_accesses,
                view.visual_type,
                billboard,
                lit,
                view.vertex_count as usize,
                object_vertex_alpha,
            )
        };

        let skin_source_id = match &prepared.skin_mode {
            ResidentSkinMode::Gpu {
                is_singlemorph: false,
                ..
            } => shared_skin_source_id(arena, frame, lod_index),
            ResidentSkinMode::Gpu {
                is_singlemorph: true,
                ..
            } => (1u64 << 63) | (u64::from(lod_index) << 32) | u64::from(frame.0),
            ResidentSkinMode::CpuFallback => {
                (1u64 << 63) | (2u64 << 61) | (u64::from(lod_index) << 32) | u64::from(frame.0)
            }
            ResidentSkinMode::None if visual_type == crate::i3d_object::ObjectVisualType::Morph => {
                (1u64 << 63) | (1u64 << 61) | (u64::from(lod_index) << 32) | u64::from(frame.0)
            }
            ResidentSkinMode::None => 0,
        };

        let (bone_offset, bone_count, world_bounding_sphere) = match &prepared.skin_mode {
            ResidentSkinMode::Gpu {
                bone_offset,
                bone_count,
                world_bounding_sphere,
                ..
            } => (*bone_offset, *bone_count, *world_bounding_sphere),
            ResidentSkinMode::None | ResidentSkinMode::CpuFallback => (0, 0, None),
        };

        // Lazy per-frame unpacked storage: NEVER populated if all groups hit the cache.
        let mut lazy_local_vertices: Option<Vec<Vertex>> = None;
        let mut lazy_local_normals: Option<Option<Vec<[f32; 3]>>> = None;
        let mut lazy_skin_weights: Option<Option<Vec<lhr_render::SkinWeightVertex>>> = None;
        let mut lazy_managed_colors: Option<Option<Vec<[f32; 4]>>> = None;
        let mut lazy_managed_uv2: Option<Option<Vec<[f32; 2]>>> = None;
        let mut lazy_dynamic_vertices: Option<Vec<Vertex>> = None;

        let group_count = material_accesses.len();
        for (group_number, (material_key, env_material_key)) in
            material_accesses.into_iter().enumerate()
        {
            let is_last_group = group_number + 1 == group_count;
            if let Some(key) = material_key {
                arena.access_material_texture(key).map_err(|e| {
                    format!("Live material GetTexture frame {frame:?} group {group_number}: {e:?}")
                })?;
            }
            if let Some(key) = env_material_key {
                let resources = arena
                    .loaded_visual_resources
                    .as_mut()
                    .ok_or("Car CPU resource owner unavailable")?;
                resources
                    .access_material_env_texture(key, &mut arena.light_random)
                    .map_err(|e| {
                        format!(
                            "Live material GetEnvTexture frame {frame:?} group {group_number}: {e:?}"
                        )
                    })?;
            }
            let resources = arena
                .loaded_visual_resources()
                .ok_or("Car CPU resource owner unavailable")?;
            let view = resources
                .inspection_mesh_at_lod_for_group(
                    object,
                    lod_index,
                    CAR_INSPECTION_MAX_DRAWS,
                    group_number,
                )
                .map_err(|e| format!("Live material geometry frame {frame:?}: {e:?}"))?
                .ok_or("Live selected geometry disappeared")?;
            let saved = resources
                .saved_lit_lod(object, lod_index)
                .map_err(|e| format!("Saved lighting view: {e:?}"))?;
            let group = &view.groups[group_number];
            if draws.len() >= CAR_INSPECTION_MAX_DRAWS {
                return Err("Car inspection exceeds its draw budget".into());
            }
            let material = group.material;
            let flags = material.map_or(0, |m| m.flags);
            let has_texture = flags & 0x40000 != 0 && group.texture.is_some();
            let pixels = group
                .texture_identity
                .filter(|_| has_texture)
                .map(|key| resources.inspection_texture_pixels(key))
                .transpose()
                .map_err(|e| format!("Live material geometry frame {frame:?}: {e:?}"))?;
            let keyed = has_texture && group.inspection_rgba8_color_key;

            let mut policy = if let Some(material) = material {
                if saved.is_some() {
                    constructed_lit_material(material, has_texture, prepared.center)?
                } else if lit {
                    crate::presentation_material::unconstructed_lit_material(
                        material,
                        has_texture,
                        prepared.center,
                        source_ccw_cull_front_face(SourceIndexOrder::Retained),
                    )?
                } else {
                    crate::presentation_material::live_material_with_fade(
                        material,
                        has_texture,
                        prepared.center,
                        source_ccw_cull_front_face(SourceIndexOrder::Retained),
                        prepared.fade,
                    )?
                }
            } else {
                let color = if saved.is_some() {
                    [1.; 4]
                } else if lit {
                    [0., 1., 1., 1.]
                } else if billboard {
                    [
                        1.,
                        1.,
                        1.,
                        prepared
                            .billboard_colors
                            .as_ref()
                            .and_then(|colors| colors.first())
                            .ok_or("Billboard first vertex lighting unavailable")?[3],
                    ]
                } else {
                    [
                        1.,
                        1.,
                        1.,
                        prepared
                            .null_colors
                            .as_ref()
                            .and_then(|c| c.first())
                            .ok_or("Null material lighting unavailable")?[3],
                    ]
                };
                lhr_render::RenderMaterial::OriginalNull {
                    color,
                    sort_center: prepared.center,
                    visual_z_bias: false,
                }
            };
            match &mut policy {
                lhr_render::RenderMaterial::Original(material) => {
                    material.visual_z_bias = visual_z_bias
                }
                lhr_render::RenderMaterial::OriginalNull {
                    visual_z_bias: value,
                    ..
                } => *value = visual_z_bias,
                lhr_render::RenderMaterial::Legacy => unreachable!(),
            }
            if let Some(alpha) = object_vertex_alpha {
                match &mut policy {
                    lhr_render::RenderMaterial::Original(material) => material.color[3] = alpha,
                    lhr_render::RenderMaterial::OriginalNull { color, .. } => color[3] = alpha,
                    lhr_render::RenderMaterial::Legacy => unreachable!(),
                }
            }
            if billboard {
                if let lhr_render::RenderMaterial::Original(render) = &mut policy {
                    render.color[..3].fill(1.);
                    render.color[3] = prepared
                        .billboard_colors
                        .as_ref()
                        .and_then(|colors| colors.first())
                        .ok_or("Billboard first vertex lighting unavailable")?[3];
                    if let Some(source) = material {
                        if source.flags & 0x80000000 == 0
                            && matches!(
                                render.alpha,
                                lhr_render::AlphaMode::Blend | lhr_render::AlphaMode::Additive
                            )
                        {
                            let emissive = source.emissive.iter().any(|v| v.to_bits() != 0);
                            let diffuse = source.diffuse.iter().all(|v| v.to_bits() != 0);
                            render.alpha = if emissive && diffuse {
                                lhr_render::AlphaMode::Additive
                            } else {
                                lhr_render::AlphaMode::Blend
                            };
                        }
                    }
                }
            }
            if material.is_some_and(|m| !m.diffuse.into_iter().all(f32::is_finite)) {
                return Err("Car material or UV offset is nonfinite".into());
            }

            let lighting_revision = if billboard {
                (1u64 << 62) | u64::from(frame.0)
            } else {
                match saved {
                    None if material.is_none() && !lit => (2u64 << 62) | u64::from(frame.0),
                    None => 0,
                    Some(crate::i3d_object::saved_lightmaps::SavedLitLod::Lightmap(lod)) => {
                        if !arena.permissive_original_data()
                            && (!prepared.no_dynamic_lm
                                || material.is_some_and(|m| m.emissive != [0.; 3]))
                        {
                            return Err(
                                "Saved lightmap dynamic light/emissive evaluation is unavailable"
                                    .into(),
                            );
                        }
                        let faces = lod
                            .face_rectangles
                            .get(group_number)
                            .ok_or("Saved lightmap face-group ownership unavailable")?
                            .len();
                        if group.index_bytes.len()
                            != faces
                                .checked_mul(6)
                                .ok_or("Saved lightmap index extent overflow")?
                            || lod.vertices.len() != vertex_count
                        {
                            return Err("Saved lightmap managed extent unavailable".into());
                        }
                        let atlas = lod
                            .atlas
                            .read()
                            .map_err(|_| "Saved lightmap atlas lock poisoned")?;
                        lightmap_lighting_revision(
                            Arc::as_ptr(&lod.atlas) as u64,
                            atlas.revision,
                            has_texture,
                        )
                    }
                    Some(crate::i3d_object::saved_lightmaps::SavedLitLod::VertexColors {
                        colors,
                        ..
                    }) => {
                        if colors.len() != vertex_count {
                            return Err("Saved vertex color extent unavailable".into());
                        }
                        (3u64 << 62) | 1
                    }
                }
            };

            let is_water_surface = frame_is_water
                || resources
                    .source_materials(object)
                    .ok()
                    .and_then(|mats| {
                        mats.get(group_number)
                            .or_else(|| (mats.len() == 1).then(|| &mats[0]))
                    })
                    .is_some_and(|m| is_water_name_bytes(m.texture.as_bytes()));
            let env_texture_id = group.env_texture_identity.filter(|_| !is_water_surface);
            let env_pixels = env_texture_id
                .map(|key| resources.inspection_texture_pixels(key))
                .transpose()
                .map_err(|e| format!("Live material env geometry frame {frame:?}: {e:?}"))?;
            let env_alpha_clamped = material.filter(|_| env_pixels.is_some()).map(|m| {
                if m.env_alpha.is_finite() {
                    m.env_alpha.clamp(0.0, 1.0)
                } else {
                    0.35
                }
            });
            let env_alpha_bits = env_alpha_clamped.map_or(0, normalize_f32_bits);
            let texture_ptr = resident_texture_identity(
                group.texture_identity.filter(|_| has_texture),
                pixels,
                flags,
                lit,
                keyed,
                env_texture_id,
                env_pixels,
                env_alpha_bits,
            );
            let uv_offset_bits = [
                normalize_f32_bits(view.uv_offset[0]),
                normalize_f32_bits(view.uv_offset[1]),
            ];
            let key = StaticMeshKey::VisualGroup {
                vb_handle: view.vb_handle,
                vb_base: view.vb_base,
                vb_revision: view.vb_revision,
                vertex_count: view.vertex_count,
                ib_handle: group.ib_handle,
                ib_base: group.ib_base,
                ib_revision: group.ib_revision,
                index_count: group.index_count,
                uv_offset_bits,
                texture_ptr,
                lighting_revision,
                skin_source_id,
            };

            let reflection = if is_water_surface {
                (0.72, [0.78, 0.88, 0.94])
            } else if let Some(env_alpha) = env_alpha_clamped {
                (env_alpha, [1.0, 1.0, 1.0])
            } else {
                match material {
                    Some(m)
                        if m.env_texture.is_some() || (m.flags & (0x80000 | 0x01000000)) != 0 =>
                    {
                        let strength = if m.env_alpha.is_finite() {
                            m.env_alpha.clamp(0.18, 0.72)
                        } else {
                            0.35
                        };
                        (strength, [1.0, 1.0, 1.0])
                    }
                    _ => (0.0, [1.0, 1.0, 1.0]),
                }
            };

            let resident = is_resident(key);
            if resident {
                shared.current_images.touch_previous(
                    shared.previous_images,
                    pixels,
                    flags,
                    lit,
                    keyed,
                );
                if env_pixels.is_some() {
                    shared.current_images.touch_previous(
                        shared.previous_images,
                        env_pixels,
                        0,
                        false,
                        false,
                    );
                }
                let dynamic_vertices = match &prepared.skin_mode {
                    ResidentSkinMode::Gpu {
                        morphed_vertices: Some(mverts),
                        ..
                    } => {
                        if lazy_dynamic_vertices.is_none() {
                            if mverts.len() != vertex_count {
                                return Err(format!(
                                    "Selected singlemorph vertex extent frame {frame:?}"
                                ));
                            }
                            let mut verts = Vec::new();
                            verts
                                .try_reserve_exact(vertex_count)
                                .map_err(|_| "Car vertex allocation unavailable")?;
                            for v in mverts {
                                if !v.position.into_iter().all(f32::is_finite) {
                                    return Err("Nonfinite live singlemorph vertex".into());
                                }
                                let uv = [v.uv[0] + view.uv_offset[0], v.uv[1] + view.uv_offset[1]];
                                if !uv.into_iter().all(f32::is_finite) {
                                    return Err("Car UV transform overflow".into());
                                }
                                verts.push(Vertex {
                                    position: v.position,
                                    uv,
                                });
                            }
                            lazy_dynamic_vertices = Some(verts);
                        }
                        if is_last_group {
                            lazy_dynamic_vertices.take()
                        } else {
                            lazy_dynamic_vertices.clone()
                        }
                    }
                    ResidentSkinMode::CpuFallback => {
                        if lazy_dynamic_vertices.is_none() {
                            let pose = arena
                                .owned_singlemesh_selected_vertices(frame, lod_index)
                                .map_err(|e| {
                                format!("Selected singlemesh pose frame {frame:?}: {e:?}")
                            })?;
                            if pose.len() != vertex_count {
                                return Err(format!(
                                    "Selected singlemesh pose/geometry extent frame {frame:?}"
                                ));
                            }
                            let mut verts = Vec::new();
                            verts
                                .try_reserve_exact(vertex_count)
                                .map_err(|_| "Car vertex allocation unavailable")?;
                            for (index, vertex) in view
                                .vertex_bytes
                                .chunks_exact(view.vertex_stride)
                                .enumerate()
                            {
                                let point = pose[index].position;
                                if !point.into_iter().all(f32::is_finite) {
                                    return Err("Nonfinite live singlemesh pose".into());
                                }
                                let uv = [
                                    word(vertex, view.uv_byte_offset)? + view.uv_offset[0],
                                    word(vertex, view.uv_byte_offset + 4)? + view.uv_offset[1],
                                ];
                                if !uv.into_iter().all(f32::is_finite) {
                                    return Err("Car UV transform overflow".into());
                                }
                                verts.push(Vertex {
                                    position: point,
                                    uv,
                                });
                            }
                            lazy_dynamic_vertices = Some(verts);
                        }
                        if is_last_group {
                            lazy_dynamic_vertices.take()
                        } else {
                            lazy_dynamic_vertices.clone()
                        }
                    }
                    ResidentSkinMode::None
                        if visual_type == crate::i3d_object::ObjectVisualType::Morph =>
                    {
                        if lazy_dynamic_vertices.is_none() {
                            let positions = resources
                                .morph_render_positions(object, lod_index)
                                .map_err(|e| {
                                    format!(
                                        "Selected morph render positions frame {frame:?}: {e:?}"
                                    )
                                })?;
                            if positions.len() != vertex_count {
                                return Err(
                                    "Selected morph render position extent unavailable".into()
                                );
                            }
                            let mut verts = Vec::new();
                            verts
                                .try_reserve_exact(vertex_count)
                                .map_err(|_| "Car vertex allocation unavailable")?;
                            for (index, vertex) in view
                                .vertex_bytes
                                .chunks_exact(view.vertex_stride)
                                .enumerate()
                            {
                                let point = positions
                                    .position(index)
                                    .map_err(|e| format!("Morph draw position: {e:?}"))?;
                                if !point.into_iter().all(f32::is_finite) {
                                    return Err("Nonfinite morph position".into());
                                }
                                let uv = [
                                    word(vertex, view.uv_byte_offset)? + view.uv_offset[0],
                                    word(vertex, view.uv_byte_offset + 4)? + view.uv_offset[1],
                                ];
                                if !uv.into_iter().all(f32::is_finite) {
                                    return Err("Car UV transform overflow".into());
                                }
                                verts.push(Vertex {
                                    position: point,
                                    uv,
                                });
                            }
                            lazy_dynamic_vertices = Some(verts);
                        }
                        if is_last_group {
                            lazy_dynamic_vertices.take()
                        } else {
                            lazy_dynamic_vertices.clone()
                        }
                    }
                    _ => None,
                };

                let dynamic_lighting = if billboard {
                    let colors = if is_last_group {
                        prepared
                            .billboard_colors
                            .take()
                            .ok_or("Billboard draw-matrix colors unavailable")?
                    } else {
                        prepared
                            .billboard_colors
                            .as_ref()
                            .ok_or("Billboard draw-matrix colors unavailable")?
                            .clone()
                    };
                    if colors.len() != vertex_count {
                        return Err("Billboard vertex lighting extent unavailable".into());
                    }
                    charge(
                        shared.bytes,
                        vertex_count
                            .checked_mul(24)
                            .ok_or("Billboard vertex lighting extent overflow")?,
                    )?;
                    Some(lhr_render::MeshLighting {
                        uv2: vec![[0.; 2]; vertex_count],
                        colors,
                        atlas: None,
                        mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                    })
                } else if saved.is_none() && material.is_none() && !lit {
                    let colors = if is_last_group {
                        prepared
                            .null_colors
                            .take()
                            .ok_or("Null material vertex colors unavailable")?
                    } else {
                        prepared
                            .null_colors
                            .as_ref()
                            .ok_or("Null material vertex colors unavailable")?
                            .clone()
                    };
                    if colors.len() != vertex_count {
                        return Err("Null material vertex color extent unavailable".into());
                    }
                    charge(
                        shared.bytes,
                        vertex_count
                            .checked_mul(24)
                            .ok_or("Null vertex lighting extent overflow")?,
                    )?;
                    Some(lhr_render::MeshLighting {
                        uv2: vec![[0.; 2]; vertex_count],
                        colors,
                        atlas: None,
                        mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                    })
                } else {
                    None
                };

                if is_water_surface {
                    push_cached_water_bound_y(prepared.bound_bbox_pc, &mut water_plane_ys);
                }

                draw_frames.push(frame);
                draws.push(ResidentDrawItem {
                    key,
                    payload: None,
                    dynamic_vertices,
                    dynamic_lighting,
                    model: prepared.model,
                    normal_matrix: prepared.normal_matrix,
                    bone_offset,
                    bone_count,
                    material: policy,
                    reflection,
                    suppress_baked_lighting: false,
                    world_bounding_sphere,
                    frame,
                    is_water_candidate: is_water_surface,
                    is_planar_reflector: is_water_surface,
                    no_fog,
                });
            } else {
                // Cache miss: unpack local-space geometry, normals, skin weights, indices, texture, lighting.
                let index_count = group.index_bytes.len() / 2;
                charge(
                    shared.bytes,
                    vertex_count
                        .checked_mul(std::mem::size_of::<Vertex>())
                        .and_then(|n| index_count.checked_mul(4).and_then(|i| n.checked_add(i)))
                        .ok_or("Car geometry size overflow")?,
                )?;
                let texture = shared
                    .current_images
                    .select(shared.previous_images, pixels, flags, lit, keyed)?
                    .admit(shared.bytes)?;
                let env_map = match (material, env_pixels) {
                    (Some(m), Some(ep)) => {
                        let env_tex = shared
                            .current_images
                            .select(shared.previous_images, Some(ep), 0, false, false)?
                            .admit(shared.bytes)?;
                        Some(build_mesh_env_map(m, env_tex))
                    }
                    _ => None,
                };

                if lazy_local_vertices.is_none() {
                    let has_source_normals = !matches!(prepared.skin_mode, ResidentSkinMode::None)
                        || (!lit
                            && view.color_byte_offset.is_none()
                            && view.lightmap_uv_byte_offset.is_none()
                            && view.vertex_stride >= 32
                            && view.uv_byte_offset >= 24);
                    let morph_positions = if visual_type
                        == crate::i3d_object::ObjectVisualType::Morph
                    {
                        let positions = resources
                            .morph_render_positions(object, lod_index)
                            .map_err(|e| {
                                format!("Selected morph render positions frame {frame:?}: {e:?}")
                            })?;
                        if positions.len() != vertex_count {
                            return Err("Selected morph render position extent unavailable".into());
                        }
                        Some(positions)
                    } else {
                        None
                    };
                    let cpu_pose = if matches!(prepared.skin_mode, ResidentSkinMode::CpuFallback) {
                        let pose = arena
                            .owned_singlemesh_selected_vertices(frame, lod_index)
                            .map_err(|e| {
                                format!("Selected singlemesh pose frame {frame:?}: {e:?}")
                            })?;
                        if pose.len() != vertex_count {
                            return Err(format!(
                                "Selected singlemesh pose/geometry extent frame {frame:?}"
                            ));
                        }
                        Some(pose)
                    } else {
                        None
                    };
                    let singlemorph_verts = match &prepared.skin_mode {
                        ResidentSkinMode::Gpu {
                            morphed_vertices,
                            is_singlemorph: true,
                            ..
                        } => {
                            let verts = morphed_vertices.as_deref().or_else(|| {
                                arena.singlemesh_cached_morphed_vertices(frame, lod_index)
                            });
                            if let Some(verts) = verts {
                                if verts.len() != vertex_count {
                                    return Err(format!(
                                        "Selected singlemorph vertex extent frame {frame:?}"
                                    ));
                                }
                            }
                            verts
                        }
                        _ => None,
                    };

                    let mut vertices = Vec::new();
                    vertices
                        .try_reserve_exact(vertex_count)
                        .map_err(|_| "Car vertex allocation unavailable")?;
                    let mut normals = if has_source_normals {
                        let mut n = Vec::new();
                        n.try_reserve_exact(vertex_count)
                            .map_err(|_| "Car vertex normal allocation unavailable")?;
                        Some(n)
                    } else {
                        None
                    };
                    for (index, vertex) in view
                        .vertex_bytes
                        .chunks_exact(view.vertex_stride)
                        .enumerate()
                    {
                        let point = if let Some(positions) = &morph_positions {
                            let p = positions
                                .position(index)
                                .map_err(|e| format!("Morph draw position: {e:?}"))?;
                            if !p.into_iter().all(f32::is_finite) {
                                return Err("Nonfinite morph position".into());
                            }
                            p
                        } else if let Some(pose) = cpu_pose {
                            let p = pose[index].position;
                            if !p.into_iter().all(f32::is_finite) {
                                return Err("Nonfinite live singlemesh pose".into());
                            }
                            p
                        } else if let Some(mverts) = singlemorph_verts {
                            let p = mverts[index].position;
                            if !p.into_iter().all(f32::is_finite) {
                                return Err("Nonfinite live singlemorph vertex".into());
                            }
                            p
                        } else {
                            [word(vertex, 0)?, word(vertex, 4)?, word(vertex, 8)?]
                        };
                        let uv = [
                            word(vertex, view.uv_byte_offset)? + view.uv_offset[0],
                            word(vertex, view.uv_byte_offset + 4)? + view.uv_offset[1],
                        ];
                        if !uv.into_iter().all(f32::is_finite) {
                            return Err("Car UV transform overflow".into());
                        }
                        vertices.push(Vertex {
                            position: point,
                            uv,
                        });
                        if let Some(normals_out) = normals.as_mut() {
                            let local_normal = if let Some(pose) = cpu_pose {
                                pose[index].normal
                            } else if let Some(mverts) = singlemorph_verts {
                                mverts[index].normal
                            } else {
                                match (
                                    read_normal_word(vertex, 12),
                                    read_normal_word(vertex, 16),
                                    read_normal_word(vertex, 20),
                                ) {
                                    (Some(nx), Some(ny), Some(nz)) => [nx, ny, nz],
                                    _ => [0.0, 1.0, 0.0],
                                }
                            };
                            normals_out.push(sanitize_local_normal(local_normal));
                        }
                    }
                    lazy_local_vertices = Some(vertices);
                    lazy_local_normals = Some(normals);
                }

                if lazy_skin_weights.is_none() {
                    let weights = if matches!(prepared.skin_mode, ResidentSkinMode::Gpu { .. }) {
                        let raw = arena
                            .extract_singlemesh_rest_weights(frame, lod_index)
                            .map_err(|e| {
                                format!("Singlemesh GPU rest weights frame {frame:?}: {e:?}")
                            })?;
                        if raw.len() != vertex_count {
                            return Err(format!(
                                "Singlemesh rest weight extent mismatch frame {frame:?}"
                            ));
                        }
                        let mut converted = Vec::new();
                        converted
                            .try_reserve_exact(raw.len())
                            .map_err(|_| "Skin weight allocation unavailable")?;
                        for w in raw {
                            converted.push(lhr_render::SkinWeightVertex {
                                joints: w.joints,
                                weight: w.weight,
                            });
                        }
                        Some(converted)
                    } else {
                        None
                    };
                    lazy_skin_weights = Some(weights);
                }

                let vertices = if is_last_group {
                    lazy_local_vertices
                        .take()
                        .ok_or("Car vertex storage already consumed")?
                } else {
                    lazy_local_vertices
                        .as_ref()
                        .ok_or("Car vertex storage unavailable")?
                        .clone()
                };
                let normals = if is_last_group {
                    lazy_local_normals.take().flatten()
                } else {
                    lazy_local_normals.as_ref().and_then(|n| n.clone())
                };
                let skin_weights = if is_last_group {
                    lazy_skin_weights.take().flatten()
                } else {
                    lazy_skin_weights.as_ref().and_then(|w| w.clone())
                };

                let mut indices = Vec::new();
                indices
                    .try_reserve_exact(index_count)
                    .map_err(|_| "Car index allocation unavailable")?;
                for index in group.index_bytes.as_chunks::<2>().0 {
                    let index = u16::from_le_bytes(*index) as u32;
                    if index >= view.vertex_count {
                        return Err("Car index exceeds live vertex storage".into());
                    }
                    indices.push(index);
                }

                let saved_lighting = if billboard {
                    let colors = if is_last_group {
                        prepared
                            .billboard_colors
                            .take()
                            .ok_or("Billboard draw-matrix colors unavailable")?
                    } else {
                        prepared
                            .billboard_colors
                            .as_ref()
                            .ok_or("Billboard draw-matrix colors unavailable")?
                            .clone()
                    };
                    if colors.len() != vertices.len() {
                        return Err("Billboard vertex lighting extent unavailable".into());
                    }
                    charge(
                        shared.bytes,
                        vertices
                            .len()
                            .checked_mul(24)
                            .ok_or("Billboard vertex lighting extent overflow")?,
                    )?;
                    Some(lhr_render::MeshLighting {
                        uv2: vec![[0.; 2]; vertices.len()],
                        colors,
                        atlas: None,
                        mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                    })
                } else {
                    match saved {
                        None if material.is_none() && !lit => {
                            let colors = if is_last_group {
                                prepared
                                    .null_colors
                                    .take()
                                    .ok_or("Null material vertex colors unavailable")?
                            } else {
                                prepared
                                    .null_colors
                                    .as_ref()
                                    .ok_or("Null material vertex colors unavailable")?
                                    .clone()
                            };
                            if colors.len() != vertices.len() {
                                return Err("Null material vertex color extent unavailable".into());
                            }
                            charge(
                                shared.bytes,
                                vertices
                                    .len()
                                    .checked_mul(24)
                                    .ok_or("Null vertex lighting extent overflow")?,
                            )?;
                            Some(lhr_render::MeshLighting {
                                uv2: vec![[0.; 2]; vertices.len()],
                                colors,
                                atlas: None,
                                mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                            })
                        }
                        None => None,
                        Some(crate::i3d_object::saved_lightmaps::SavedLitLod::Lightmap(lod)) => {
                            if lazy_managed_colors.is_none() {
                                let colors = view
                                    .color_byte_offset
                                    .map(|offset| {
                                        view.vertex_bytes
                                            .chunks_exact(view.vertex_stride)
                                            .map(|v| {
                                                let raw = v
                                                    .get(offset..offset + 4)
                                                    .ok_or("Incomplete managed diffuse")?;
                                                let c = u32::from_le_bytes(raw.try_into().unwrap());
                                                Ok([
                                                    ((c >> 16) & 255) as f32 / 255.,
                                                    ((c >> 8) & 255) as f32 / 255.,
                                                    (c & 255) as f32 / 255.,
                                                    ((c >> 24) & 255) as f32 / 255.,
                                                ])
                                            })
                                            .collect::<Result<Vec<_>, String>>()
                                    })
                                    .transpose()?;
                                lazy_managed_colors = Some(colors);
                            }
                            if lazy_managed_uv2.is_none() {
                                let uv2 = view
                                    .lightmap_uv_byte_offset
                                    .map(|offset| {
                                        view.vertex_bytes
                                            .chunks_exact(view.vertex_stride)
                                            .map(|v| Ok([word(v, offset)?, word(v, offset + 4)?]))
                                            .collect::<Result<Vec<_>, String>>()
                                    })
                                    .transpose()?;
                                lazy_managed_uv2 = Some(uv2);
                            }
                            charge(
                                shared.bytes,
                                vertices
                                    .len()
                                    .checked_mul(24)
                                    .ok_or("Saved lighting extent overflow")?,
                            )?;
                            let atlas = lod
                                .atlas
                                .read()
                                .map_err(|_| "Saved lightmap atlas lock poisoned")?;
                            let atlas_key = (Arc::as_ptr(&lod.atlas) as usize, atlas.revision);
                            let atlas_tex = if let Some(tex) = shared.atlas_textures.get(&atlas_key)
                            {
                                tex.clone()
                            } else {
                                charge(shared.bytes, atlas.rgba.len())?;
                                let tex = arena
                                    .presentation_lighting
                                    .borrow_mut()
                                    .atlas_image(&lod.atlas, &atlas)?;
                                shared.atlas_textures.insert(atlas_key, tex.clone());
                                tex
                            };
                            let uv2 = if is_last_group {
                                lazy_managed_uv2
                                    .take()
                                    .flatten()
                                    .ok_or("Managed atlas UV unavailable")?
                            } else {
                                lazy_managed_uv2
                                    .as_ref()
                                    .and_then(|u| u.clone())
                                    .ok_or("Managed atlas UV unavailable")?
                            };
                            let colors = if is_last_group {
                                lazy_managed_colors
                                    .take()
                                    .flatten()
                                    .ok_or("Managed lightmap diffuse unavailable")?
                            } else {
                                lazy_managed_colors
                                    .as_ref()
                                    .and_then(|c| c.clone())
                                    .ok_or("Managed lightmap diffuse unavailable")?
                            };
                            Some(lhr_render::MeshLighting {
                                uv2,
                                colors,
                                atlas: Some(atlas_tex),
                                mode: lhr_render::LightingMode::LightMap {
                                    base_texture: has_texture,
                                    modulate_2x: true,
                                },
                            })
                        }
                        Some(crate::i3d_object::saved_lightmaps::SavedLitLod::VertexColors {
                            ..
                        }) => {
                            if lazy_managed_colors.is_none() {
                                let colors = view
                                    .color_byte_offset
                                    .map(|offset| {
                                        view.vertex_bytes
                                            .chunks_exact(view.vertex_stride)
                                            .map(|v| {
                                                let raw = v
                                                    .get(offset..offset + 4)
                                                    .ok_or("Incomplete managed diffuse")?;
                                                let c = u32::from_le_bytes(raw.try_into().unwrap());
                                                Ok([
                                                    ((c >> 16) & 255) as f32 / 255.,
                                                    ((c >> 8) & 255) as f32 / 255.,
                                                    (c & 255) as f32 / 255.,
                                                    ((c >> 24) & 255) as f32 / 255.,
                                                ])
                                            })
                                            .collect::<Result<Vec<_>, String>>()
                                    })
                                    .transpose()?;
                                lazy_managed_colors = Some(colors);
                            }
                            charge(
                                shared.bytes,
                                vertices
                                    .len()
                                    .checked_mul(24)
                                    .ok_or("Saved vertex color sidecar extent overflow")?,
                            )?;
                            let colors = if is_last_group {
                                lazy_managed_colors
                                    .take()
                                    .flatten()
                                    .ok_or("Managed saved vertex diffuse unavailable")?
                            } else {
                                lazy_managed_colors
                                    .as_ref()
                                    .and_then(|c| c.clone())
                                    .ok_or("Managed saved vertex diffuse unavailable")?
                            };
                            Some(lhr_render::MeshLighting {
                                uv2: vec![[0.; 2]; vertices.len()],
                                colors,
                                atlas: None,
                                mode: lhr_render::LightingMode::VertexColors { modulate_2x: true },
                            })
                        }
                    }
                };

                let water_local_y = if is_water_surface {
                    collect_horizontal_water_ys_local_and_world(
                        &vertices,
                        &indices,
                        prepared.model,
                        &mut water_plane_ys,
                    )
                } else {
                    None
                };

                draw_frames.push(frame);
                draws.push(ResidentDrawItem {
                    key,
                    payload: Some(ResidentMeshPayload {
                        vertices,
                        indices,
                        normals,
                        skin_weights,
                        texture: Some(texture),
                        lighting: saved_lighting,
                        water_local_y,
                        env_map,
                    }),
                    dynamic_vertices: None,
                    dynamic_lighting: None,
                    model: prepared.model,
                    normal_matrix: prepared.normal_matrix,
                    bone_offset,
                    bone_count,
                    material: policy,
                    reflection,
                    suppress_baked_lighting: false,
                    world_bounding_sphere,
                    frame,
                    is_water_candidate: is_water_surface,
                    is_planar_reflector: is_water_surface,
                    no_fog,
                });
            }
        }
    }

    for frame in mirror_frames {
        if draws.len() >= CAR_INSPECTION_MAX_DRAWS {
            break;
        }
        let Some(mirror) = arena
            .frame(frame)
            .map_err(|e| e.to_string())?
            .mirror
            .clone()
        else {
            continue;
        };
        if mirror.verts.len() < 3 || mirror.faces.is_empty() {
            continue;
        }
        if !mirror
            .verts
            .iter()
            .all(|v| v.iter().copied().all(f32::is_finite))
            || !mirror.faces.iter().all(|f| {
                f.iter()
                    .copied()
                    .all(|idx| (idx as usize) < mirror.verts.len())
            })
        {
            continue;
        }
        let Ok(world) = arena.world_matrix(frame) else {
            continue;
        };
        let model = world_smatrix_to_gpu_model(&world);
        if !model.is_finite() {
            continue;
        }
        let nmat = r_z * glam::Mat4::from_mat3(compute_world_normal_matrix(&world));
        let normal_matrix = if nmat.is_finite() { nmat } else { r_z };
        let mut sum = [0.0_f64; 3];
        let mut gpu_positions = Vec::with_capacity(mirror.verts.len());
        let mut mirror_min = glam::Vec3::splat(f32::INFINITY);
        let mut mirror_max = glam::Vec3::splat(f32::NEG_INFINITY);
        let mut valid = true;
        for &point in &mirror.verts {
            let p = model.transform_point3(glam::Vec3::from_array(point));
            if !p.is_finite() {
                valid = false;
                break;
            }
            sum[0] += f64::from(p.x);
            sum[1] += f64::from(p.y);
            sum[2] += f64::from(p.z);
            gpu_positions.push(p.to_array());
            mirror_min = mirror_min.min(p);
            mirror_max = mirror_max.max(p);
        }
        if !valid {
            continue;
        }
        let inv_n = 1.0 / (mirror.verts.len() as f64);
        let center = [
            (sum[0] * inv_n) as f32,
            (sum[1] * inv_n) as f32,
            (sum[2] * inv_n) as f32,
        ];
        if !center.into_iter().all(f32::is_finite) {
            continue;
        }
        world_bounds_min = world_bounds_min.min(mirror_min);
        world_bounds_max = world_bounds_max.max(mirror_max);

        let mirror_normal_gpu = compute_mirror_plane_normal_gpu(&gpu_positions, &mirror.faces);
        mirror_planes.push(build_detected_mirror_plane(
            mirror_normal_gpu,
            center,
            mirror.range,
        ));
        let no_fog = arena
            .state(frame)
            .map(|s| s.visual_flags & crate::frame_mirror::VISF_NO_FOG != 0)
            .unwrap_or(false);
        let mirror_normal_local = {
            let inv_nmat = if normal_matrix.determinant().is_finite()
                && normal_matrix.determinant().abs() > 1e-12
            {
                normal_matrix.inverse()
            } else {
                r_z
            };
            (inv_nmat * glam::Vec3::from_array(mirror_normal_gpu).extend(0.0))
                .truncate()
                .try_normalize()
                .map(|n| {
                    let sanitize_zero = |v: f32| if v == 0.0 { 0.0 } else { v };
                    [sanitize_zero(n.x), sanitize_zero(n.y), sanitize_zero(n.z)]
                })
                .unwrap_or(mirror_normal_gpu)
        };

        let sanitized_rgb = sanitize_mirror_rgb(mirror.color);
        let base_rgb = [
            sanitized_rgb[0].min(1.0) * 0.28,
            sanitized_rgb[1].min(1.0) * 0.30,
            sanitized_rgb[2].min(1.0) * 0.34,
            1.0,
        ];
        let policy = lhr_render::RenderMaterial::Original(lhr_render::OriginalMaterial {
            color: base_rgb,
            alpha: lhr_render::AlphaMode::Opaque,
            queue: lhr_render::MaterialQueue::Opaque,
            has_texture: false,
            color_key_reference: 0,
            two_sided: true,
            front_face: source_ccw_cull_front_face(SourceIndexOrder::Retained),
            visual_z_bias: false,
            sort_center: center,
        });
        let texture_ptr = resident_texture_identity(None, None, 0, false, false, None, None, 0);
        let key = StaticMeshKey::Mirror {
            frame_id: frame.0,
            texture_ptr,
        };

        let payload = if is_resident(key) {
            shared
                .current_images
                .touch_previous(shared.previous_images, None, 0, false, false);
            None
        } else {
            let geom_bytes = mirror
                .verts
                .len()
                .checked_mul(std::mem::size_of::<Vertex>())
                .and_then(|n| {
                    mirror
                        .faces
                        .len()
                        .checked_mul(12)
                        .and_then(|i| n.checked_add(i))
                })
                .ok_or("Mirror geometry size overflow")?;
            charge(shared.bytes, geom_bytes)?;
            let vertices: Vec<Vertex> = mirror
                .verts
                .iter()
                .map(|&position| Vertex {
                    position,
                    uv: [0.0, 0.0],
                })
                .collect();
            let mut indices = Vec::with_capacity(mirror.faces.len() * 3);
            for face in &mirror.faces {
                indices.push(face[0] as u32);
                indices.push(face[1] as u32);
                indices.push(face[2] as u32);
            }
            let texture = shared
                .current_images
                .select(shared.previous_images, None, 0, false, false)?
                .admit(shared.bytes)?;
            Some(ResidentMeshPayload {
                vertices,
                indices,
                normals: Some(vec![mirror_normal_local; mirror.verts.len()]),
                skin_weights: None,
                texture: Some(texture),
                lighting: None,
                water_local_y: None,
                env_map: None,
            })
        };

        draw_frames.push(frame);
        draws.push(ResidentDrawItem {
            key,
            payload,
            dynamic_vertices: None,
            dynamic_lighting: None,
            model,
            normal_matrix,
            bone_offset: 0,
            bone_count: 0,
            material: policy,
            reflection: (0.88, sanitized_rgb),
            suppress_baked_lighting: false,
            world_bounding_sphere: None,
            frame,
            is_water_candidate: false,
            is_planar_reflector: true,
            no_fog,
        });
    }

    for frame in projector_frames {
        if let Some(extracted) = extract_scene_projector(
            arena,
            frame,
            shared.previous_images,
            shared.current_images,
            shared.bytes,
        )? {
            projectors.push(extracted);
        }
    }

    let world_bounds_gpu = (world_bounds_min.is_finite()
        && world_bounds_max.is_finite()
        && world_bounds_min.cmple(world_bounds_max).all())
    .then_some((world_bounds_min.to_array(), world_bounds_max.to_array()));

    Ok(ResidentPassCapture {
        draws,
        draw_frames,
        world_bounds_gpu,
        detected_water_plane_y: median_water_plane_y(&mut water_plane_ys),
        detected_mirror_plane: select_best_mirror_plane(&mirror_planes, view),
        projectors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertex_word_preserves_valid_bits_and_rejects_malformed_input() {
        for value in [0.0, -0.0, f32::from_bits(1), f32::MIN, f32::MAX] {
            let mut input = vec![0xff];
            input.extend_from_slice(&value.to_le_bytes());
            assert_eq!(word(&input, 1).unwrap().to_bits(), value.to_bits());
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                word(&value.to_le_bytes(), 0).unwrap_err(),
                "Nonfinite CPU vertex"
            );
        }
        assert_eq!(word(&[0; 3], 0).unwrap_err(), "Incomplete CPU vertex");
        assert_eq!(word(&[], usize::MAX).unwrap_err(), "Vertex offset overflow");
    }

    fn image_pixel(rgba: [u8; 4]) -> lhr_assets::Texture {
        lhr_assets::Texture {
            width: 1,
            height: 1,
            rgba: rgba.to_vec(),
        }
    }

    #[test]
    fn inspection_images_share_exact_variants_and_charge_each_snapshot() {
        let pixels = Arc::new(CpuTexturePixels {
            color: image_pixel([1, 2, 3, 17]),
            alpha: None,
        });
        let mut previous = InspectionImages::default();
        let mut first = Vec::new();
        for frame in 0..2 {
            let mut current = InspectionImages::default();
            let mut bytes = 0;
            for (index, (flags, lit, keyed, alpha, repeat)) in [
                (0, false, false, 255, [true, true]),
                (0x10000, false, false, 255, [false, true]),
                (0x20000, false, false, 255, [true, false]),
                (0, true, false, 17, [true, true]),
                (0, false, true, 17, [true, true]),
            ]
            .into_iter()
            .enumerate()
            {
                let texture = current
                    .select(&previous, Some(&pixels), flags, lit, keyed)
                    .unwrap()
                    .admit(&mut bytes)
                    .unwrap();
                assert_eq!(texture.rgba, [1, 2, 3, alpha]);
                assert_eq!(texture.repeat, repeat);
                let shared = current
                    .select(&previous, Some(&pixels), flags | 0x80000, lit, keyed)
                    .unwrap()
                    .admit(&mut bytes)
                    .unwrap();
                assert!(Arc::ptr_eq(&texture, &shared));
                if frame == 0 {
                    first.push(texture);
                } else {
                    assert!(Arc::ptr_eq(&first[index], &texture));
                }
                assert_eq!(bytes, (index + 1) * 4);
            }
            previous = current;
        }
        let mut current = InspectionImages::default();
        let mut full = CAR_INSPECTION_MAX_BYTES - 3;
        let result = current
            .select(&previous, Some(&pixels), 0, false, false)
            .unwrap()
            .admit(&mut full);
        assert!(
            matches!(result, Err(error) if error == "Car inspection exceeds the geometry/texture budget")
        );
        assert_eq!(full, CAR_INSPECTION_MAX_BYTES - 3);
        assert!(current.0.is_empty());
    }

    #[test]
    fn inspection_images_follow_color_and_mask_mutation_without_changing_old_draws() {
        let mut pixels = Arc::new(CpuTexturePixels {
            color: image_pixel([4, 5, 6, 12]),
            alpha: Some(image_pixel([71, 71, 71, 255])),
        });
        let mut previous = InspectionImages::default();
        let mut capture = |pixels: &Arc<CpuTexturePixels>| {
            let mut current = InspectionImages::default();
            let selected = current
                .select(&previous, Some(pixels), 0, false, true)
                .unwrap();
            let omitted = selected.omitted_mask();
            let texture = selected.admit(&mut 0).unwrap();
            previous = current;
            (texture, omitted)
        };
        let (initial, omitted) = capture(&pixels);
        assert!(!omitted);
        assert_eq!(initial.rgba, [4, 5, 6, 71]);
        Arc::make_mut(&mut pixels).color.rgba[1] = 92;
        let (changed, omitted) = capture(&pixels);
        assert!(!omitted);
        assert!(!Arc::ptr_eq(&initial, &changed));
        assert_eq!(changed.rgba, [4, 92, 6, 71]);
        Arc::make_mut(&mut pixels).alpha = Some(image_pixel([100, 100, 100, 0]));
        let (masked, omitted) = capture(&pixels);
        assert!(!omitted);
        assert_eq!(masked.rgba, [4, 92, 6, 100]);
        Arc::make_mut(&mut pixels).alpha.as_mut().unwrap().rgba[2] = 0;
        let (opaque, omitted) = capture(&pixels);
        assert!(omitted);
        assert_eq!(opaque.rgba, [4, 92, 6, 255]);
        let (again, omitted) = capture(&pixels);
        assert!(omitted);
        assert!(Arc::ptr_eq(&opaque, &again));
        assert_eq!(initial.rgba, [4, 5, 6, 71]);
        Arc::make_mut(&mut pixels)
            .alpha
            .as_mut()
            .unwrap()
            .rgba
            .clear();
        let mut current = InspectionImages::default();
        let result = current.select(&previous, Some(&pixels), 0, false, true);
        assert!(matches!(result, Err(error) if error == "Car alpha image extent is unavailable"));
    }

    #[test]
    fn live_singlemesh_draw_uses_owned_deformed_vertices_after_joint_update() {
        let path = std::env::temp_dir().join(format!(
            "lhr-inspection-skin-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();
        let mut source = (*crate::model_loading::tests::skinned_source()).clone();
        let visual = &mut source.frames[0];
        visual.lods[0].vertices.push(lhr_assets::Vertex {
            position: [0., 0., 0.],
            normal: [0., 0., 1.],
            uv: [0., 1.],
        });
        visual.lods[0].groups.push(lhr_assets::FaceGroup {
            material: 0,
            indices: vec![0, 1, 2],
        });
        visual.skin.as_mut().unwrap().lods[0]
            .definition
            .as_mut()
            .unwrap()
            .root_vertex_count = 2;
        source.materials.push(lhr_assets::Material {
            flags: 0,
            ambient: [1.; 3],
            diffuse: [1.; 3],
            texture: String::new(),
            emission: [0.; 3],
            opacity: 1.,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        });
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena
            .load_parsed_into_model(model, Arc::new(source))
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let visual = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&key| arena.frame(key).unwrap().source_index == Some(0))
            .unwrap();
        let joint = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&key| arena.frame(key).unwrap().source_index == Some(1))
            .unwrap();
        arena
            .graph
            .assign_position(model.root(), [11., -3., 5.])
            .unwrap();
        arena.update_frame(model.root()).unwrap();
        let first = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        assert_eq!(first.scene.meshes.len(), 1);
        let posed_position = arena.owned_singlemesh_lod0_vertices(visual, 0).unwrap()[0].position;
        let world = arena.world_matrix(visual).unwrap();
        let once = world.try_transform_point(posed_position).unwrap();
        let twice = world.try_transform_point(once).unwrap();
        assert_eq!(
            first.scene.meshes[0].vertices[0].position,
            [once[0], once[1], -once[2]]
        );
        assert_ne!(
            first.scene.meshes[0].vertices[0].position,
            [twice[0], twice[1], -twice[2]]
        );
        let old = first.scene.meshes[0].vertices[0].position;
        arena.graph.assign_position(joint, [6., 0., 0.]).unwrap();
        arena.update_frame(model.root()).unwrap();
        let second = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        let posed_position = arena.owned_singlemesh_lod0_vertices(visual, 0).unwrap()[0].position;
        let once = arena
            .world_matrix(visual)
            .unwrap()
            .try_transform_point(posed_position)
            .unwrap();
        assert_eq!(
            second.scene.meshes[0].vertices[0].position,
            [once[0], once[1], -once[2]]
        );
        assert_ne!(old, second.scene.meshes[0].vertices[0].position);
        arena.close(model).unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn ordinary_and_skinned_lod_share_first_group_alpha_across_group_order_and_fade() {
        crate::native_precision::Pc24PrecisionState::default().run(|| {
            use lhr_render::{AlphaMode, MaterialQueue, RenderMaterial};
            let path = std::env::temp_dir().join(format!(
                "lhr-first-group-alpha-{}-{}",
                std::process::id(),
                crate::frame_lookup::incarnation()
            ));
            std::fs::create_dir(&path).unwrap();
            let installation = lhr_assets::Installation::open(&path).unwrap();
            for skinned in [false, true] {
                for order in [[0, 1], [1, 0]] {
                    let mut source = (*crate::model_loading::tests::skinned_source()).clone();
                    let visual = &mut source.frames[0];
                    visual.lods[0].distance = 400.;
                    visual.lods[0].vertices.push(lhr_assets::Vertex {
                        position: [0.; 3],
                        normal: [0., 0., 1.],
                        uv: [0.; 2],
                    });
                    visual.lods[0].groups = order
                        .map(|material| lhr_assets::FaceGroup {
                            material,
                            indices: vec![0, 1, 2],
                        })
                        .to_vec();
                    if skinned {
                        visual.skin.as_mut().unwrap().lods[0]
                            .definition
                            .as_mut()
                            .unwrap()
                            .root_vertex_count = 2;
                    } else {
                        visual.visual = Some(0);
                        visual.skin = None;
                        source.frames.truncate(1);
                    }
                    source.materials = [0.5, 1.]
                        .map(|opacity| lhr_assets::Material {
                            flags: 0,
                            ambient: [0.; 3],
                            diffuse: [1.; 3],
                            texture: String::new(),
                            emission: [0.; 3],
                            opacity,
                            alpha_texture: None,
                            reflection: None,
                            environment_texture: None,
                            animation: None,
                        })
                        .to_vec();
                    let mut arena = ModelArena::default();
                    let scene = arena.construct_scene_owner_prefix().unwrap();
                    let model = arena.create_model().unwrap();
                    arena.scene_add_frame(scene, model.root()).unwrap();
                    let loaded = arena
                        .load_parsed_into_model(model, Arc::new(source))
                        .unwrap();
                    let frame = loaded.frames()[0];
                    arena
                        .load_plain_visual_resources(model, &installation)
                        .unwrap();
                    arena.graph.projected_state_mut(frame).unwrap().visual_flags &= !0x100;
                    let unfaded = snapshot_arena_tree(&mut arena, model.root()).unwrap();
                    arena.graph.projected_state_mut(frame).unwrap().visual_flags |= 0x100;
                    let center = arena.visual_world_bounds(frame).unwrap().center;
                    // Three exact offsets produce dist²=300 and fade=.5 for
                    // this one-level LOD (limit=400, fade starts at 200).
                    let faded = snapshot_selected_frames_with_view(
                        &mut arena,
                        &[frame],
                        crate::inspection_lod::InspectionLodView {
                            camera_pc: center.map(|v| v + 10.),
                            rs_lod_quality: 1.,
                        },
                    )
                    .unwrap();
                    assert!(Arc::ptr_eq(
                        unfaded.scene.meshes[0].texture.as_ref().unwrap(),
                        faded.scene.meshes[0].texture.as_ref().unwrap(),
                    ));
                    for (snapshot, fade) in [(&unfaded, 1.), (&faded, 0.5)] {
                        assert_eq!(snapshot.scene.meshes.len(), 2);
                        let first_alpha = if order[0] == 0 { 0.5 } else { 1. };
                        let packed = (first_alpha * fade * 255_f32).round_ties_even() / 255.;
                        for (draw, material_index) in snapshot.scene.meshes.iter().zip(order) {
                            let RenderMaterial::Original(material) = draw.material else {
                                panic!()
                            };
                            assert_eq!(material.visual_z_bias, fade < 1.);
                            assert_eq!(
                                material.color[3], packed,
                                "skinned={skinned}, order={order:?}, fade={fade}"
                            );
                            // Current-group float alpha still determines its
                            // draw blend and queue, before shared alpha packing.
                            let transparent = material_index == 0 || fade < 1.;
                            assert_eq!(
                                material.queue,
                                if transparent {
                                    MaterialQueue::Transparent
                                } else {
                                    MaterialQueue::Opaque
                                }
                            );
                            assert_eq!(
                                material.alpha,
                                if transparent {
                                    AlphaMode::Blend
                                } else {
                                    AlphaMode::Opaque
                                }
                            );
                        }
                    }
                    arena.close(model).unwrap();
                }
            }
            std::fs::remove_dir_all(path).unwrap();
        });
    }
    #[test]
    fn live_arena_materials_share_pixels_and_preserve_diffuse_opacity_and_world_center() {
        use crate::model_loading::tests::frame;
        use lhr_render::{AlphaMode, MaterialQueue, RenderMaterial};
        let path = std::env::temp_dir().join(format!(
            "lhr-material-bridge-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::create_dir(path.join("maps")).unwrap();
        let mut bmp = vec![0u8; 58];
        bmp[..2].copy_from_slice(b"BM");
        bmp[2..6].copy_from_slice(&58u32.to_le_bytes());
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&1i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        bmp[54..57].fill(255);
        std::fs::write(path.join("maps/white.bmp"), &bmp).unwrap();
        let material = |flags, opacity| lhr_assets::Material {
            flags,
            ambient: [0.; 3],
            diffuse: [0.25, 0.5, 1.],
            texture: "white.bmp".into(),
            emission: [0.; 3],
            opacity,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        };
        let mut visual = frame(1, None, [10., 20., 30.]);
        visual.render_flags = 0;
        visual.logic_flags = 0;
        visual.lods.push(lhr_assets::Lod {
            distance: 0.,
            uv_only: None,
            vertices: [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0., 0., -1.],
                    uv: [0.; 2],
                })
                .to_vec(),
            groups: vec![
                lhr_assets::FaceGroup {
                    material: 0,
                    indices: vec![0, 1, 2],
                },
                lhr_assets::FaceGroup {
                    material: 1,
                    indices: vec![0, 1, 2],
                },
            ],
        });
        let source = Arc::new(lhr_assets::Model {
            // Stage 1's KEEP_PIXELS storage flag remains compatible with the
            // live material path and must not count as an omitted draw effect.
            materials: vec![material(0x48000, 1.), material(0x08048000, 0.5)],
            frames: vec![visual],
        });
        let installation = lhr_assets::Installation::open(&path).unwrap();
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena
            .load_parsed_into_model(model, Arc::clone(&source))
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let camera = camera_from_arena_bounds(&mut arena, model.root()).unwrap();
        assert_eq!(camera.target.to_array(), [10., 20., -30.]);
        assert!(camera.eye.z > -30.);
        let snapshot = snapshot_car_arena(&mut arena, model.root()).unwrap();
        assert_eq!(snapshot.scene.meshes.len(), 2);
        let [a, b] = &snapshot.scene.meshes[..] else {
            panic!()
        };
        assert!(Arc::ptr_eq(
            a.texture.as_ref().unwrap(),
            b.texture.as_ref().unwrap()
        ));
        assert_eq!(a.texture.as_ref().unwrap().rgba, [255; 4]); // diffuse never baked into texture storage
        let RenderMaterial::Original(a) = a.material else {
            panic!()
        };
        let RenderMaterial::Original(b) = b.material else {
            panic!()
        };
        assert_eq!(a.color, [1.; 4]);
        assert_eq!(b.color, [0.25, 0.5, 1., 1.]);
        assert_eq!(b.sort_center, [10., 20., -30.]);
        assert_eq!(
            (b.alpha, b.queue),
            (AlphaMode::Blend, MaterialQueue::Transparent)
        );
        assert_eq!(snapshot.omitted_material_effects, 0);
        let texture = snapshot.scene.meshes[0].texture.as_ref().unwrap();
        let repeated = snapshot_car_arena(&mut arena, model.root()).unwrap();
        assert_eq!(snapshot.budgeted_bytes, repeated.budgeted_bytes);
        assert!(repeated
            .scene
            .meshes
            .iter()
            .all(|draw| Arc::ptr_eq(texture, draw.texture.as_ref().unwrap())));
        let owner = arena.loaded_visual_resources().unwrap();
        let object = arena
            .frame_object_resources(snapshot.draw_frames[0])
            .unwrap()
            .unwrap();
        let view = owner.inspection_mesh(object, 2).unwrap().unwrap();
        let key = view.groups[0].texture_identity.unwrap();
        let decoded = Arc::downgrade(owner.inspection_texture_pixels(key).unwrap());
        drop(view);
        arena.close(model).unwrap();
        assert!(decoded.upgrade().is_none());
        assert!(arena
            .loaded_visual_resources()
            .unwrap()
            .cpu_texture(key)
            .is_err());
        // The same path and model can acquire new contents while a previous
        // snapshot still owns its immutable renderer image.
        bmp[54..57].copy_from_slice(&[30, 20, 10]);
        std::fs::write(path.join("maps/white.bmp"), bmp).unwrap();
        arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let reloaded = snapshot_car_arena(&mut arena, model.root()).unwrap();
        let next = reloaded.scene.meshes[0].texture.as_ref().unwrap();
        assert!(!Arc::ptr_eq(texture, next));
        assert_eq!(texture.rgba, [255; 4]);
        assert_eq!(next.rgba, [10, 20, 30, 255]);
        let next = Arc::downgrade(next);
        drop(reloaded);
        arena.close(model).unwrap();
        assert!(snapshot_arena_tree(&mut arena, model.root())
            .unwrap()
            .scene
            .meshes
            .is_empty());
        assert!(next.upgrade().is_none());
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn canonical_snapshot_uses_owned_animated_frames_lazily_in_group_order() {
        canonical_animated_snapshot_fixture(false);
    }
    #[test]
    #[ignore = "requires a Vulkan or Metal adapter; run with --ignored"]
    fn gpu_canonical_animated_frames_change_rendered_pixels() {
        canonical_animated_snapshot_fixture(true);
    }
    fn canonical_animated_snapshot_fixture(check_gpu: bool) {
        use crate::model_loading::tests::frame;
        let path = std::env::temp_dir().join(format!(
            "lhr-material-playback-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::create_dir(path.join("maps")).unwrap();
        for (index, rgb) in [[255, 0, 0], [0, 255, 0], [0, 0, 255]]
            .into_iter()
            .enumerate()
        {
            let mut bmp = vec![0u8; 58];
            bmp[..2].copy_from_slice(b"BM");
            bmp[2..6].copy_from_slice(&58u32.to_le_bytes());
            bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
            bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
            bmp[18..22].copy_from_slice(&1i32.to_le_bytes());
            bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
            bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
            bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
            bmp[54..57].copy_from_slice(&[rgb[2], rgb[1], rgb[0]]);
            std::fs::write(path.join(format!("maps/fx{index:02}.bmp")), bmp).unwrap();
        }
        let material = lhr_assets::Material {
            flags: 0x14048000,
            ambient: [0.; 3],
            diffuse: [1.; 3],
            texture: "fx00.bmp".into(),
            emission: [0.; 3],
            opacity: 1.,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: Some(lhr_assets::TextureAnimation {
                num_frames: 3,
                env_num_frames: 0,
                loop_frame: -1,
                frame_delay: 10,
                env_loop_frame: -1,
                env_frame_delay: 10,
            }),
        };
        let mut visual = frame(1, None, [0.; 3]);
        visual.render_flags = 0;
        visual.logic_flags = 0;
        visual.lods.push(lhr_assets::Lod {
            distance: 0.,
            uv_only: None,
            vertices: [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0., 0., -1.],
                    uv: [0.; 2],
                })
                .to_vec(),
            groups: [0, 1, 0]
                .map(|material| lhr_assets::FaceGroup {
                    material,
                    indices: vec![0, 1, 2],
                })
                .to_vec(),
        });
        let installation = lhr_assets::Installation::open(&path).unwrap();
        let mut arena = ModelArena::default();
        arena.set_material_driver_time(100).unwrap();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena
            .load_parsed_into_model(
                model,
                Arc::new(lhr_assets::Model {
                    materials: vec![material.clone(), material],
                    frames: vec![visual],
                }),
            )
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        arena.light_random_state().seed(1);
        let first = snapshot_car_arena(&mut arena, model.root()).unwrap();
        assert_eq!(first.scene.meshes.len(), 3);
        assert!(first
            .scene
            .meshes
            .iter()
            .all(|mesh| mesh.texture.as_ref().unwrap().rgba == [255, 0, 0, 255]));
        assert_eq!(arena.light_random_state().state(), 1);
        let camera = camera_from_arena_bounds(&mut arena, model.root()).unwrap();
        let mut renderer = check_gpu.then(|| {
            let instance = lhr_render::instance();
            let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
                .expect("animated material GPU fixture requires adapter");
            let renderer = pollster::block_on(lhr_render::Renderer::with_adapter(
                &adapter,
                &first.scene,
                wgpu::TextureFormat::Rgba8Unorm,
                false,
            ))
            .unwrap();
            let pixels = renderer.readback(64, 64, &camera).unwrap();
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] > 200 && p[1] < 40 && p[2] < 40),
                "first owned frame must render red pixels"
            );
            renderer
        });
        arena.set_material_driver_time(110).unwrap();
        let second = snapshot_car_arena(&mut arena, model.root()).unwrap();
        assert!(second
            .scene
            .meshes
            .iter()
            .all(|mesh| mesh.texture.as_ref().unwrap().rgba == [0, 0, 255, 255]));
        // Two distinct materials consume rand41/rand18467; the third group
        // shares the first material and cannot consume again at the same tick.
        assert_eq!(arena.light_random_state().state(), 3357800067);
        assert_eq!(second.omitted_material_effects, 0);
        if let Some(renderer) = renderer.as_mut() {
            renderer.replace_meshes(0..3, &second.scene.meshes).unwrap();
            let pixels = renderer.readback(64, 64, &camera).unwrap();
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[2] > 200 && p[0] < 40 && p[1] < 40),
                "new owned frame must render blue pixels after mesh replacement"
            );
            assert!(!pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 200 && p[1] < 40 && p[2] < 40));
        }
        let repeated = snapshot_car_arena(&mut arena, model.root()).unwrap();
        assert_eq!(arena.light_random_state().state(), 3357800067);
        assert!(!Arc::ptr_eq(
            first.scene.meshes[0].texture.as_ref().unwrap(),
            second.scene.meshes[0].texture.as_ref().unwrap(),
        ));
        assert!(Arc::ptr_eq(
            second.scene.meshes[0].texture.as_ref().unwrap(),
            repeated.scene.meshes[0].texture.as_ref().unwrap(),
        ));
        assert_eq!(
            repeated.scene.meshes[0].texture.as_ref().unwrap().rgba,
            [0, 0, 255, 255]
        );
        arena.close(model).unwrap();
        arena
            .loaded_visual_resources_mut()
            .unwrap()
            .reclaim_unused_buffers()
            .unwrap();
        let owner = arena.loaded_visual_resources().unwrap();
        assert_eq!(owner.backend().live_textures(), 0);
        assert_eq!(owner.backend().live_graphics(), 0);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn empty_visible_trees_are_valid_while_car_inspection_keeps_its_model_gate() {
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let snapshot = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        assert_eq!(snapshot.visited_frames, 1);
        assert!(snapshot.scene.meshes.is_empty());
        assert!(snapshot_car_arena(&mut arena, model.root()).is_err());
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let primary = arena.scene(scene).unwrap().sectors[0].frame();
        assert!(snapshot_arena_tree(&mut arena, primary)
            .unwrap()
            .scene
            .meshes
            .is_empty());
        assert!(snapshot_car_arena(&mut arena, primary).is_err());
    }
    #[test]
    fn non_gray_optional_mask_is_opaque_and_reported_without_guessing_a_channel() {
        let color = lhr_assets::Texture {
            width: 2,
            height: 1,
            rgba: vec![40, 80, 120, 0, 100, 150, 200, 0],
        };
        let mask = lhr_assets::Texture {
            width: 2,
            height: 1,
            rgba: vec![0, 255, 0, 255, 255, 0, 255, 0],
        };
        let policy = InspectionAlpha::select(Some(&color), Some(&mask), false).unwrap();
        assert!(policy.omitted);
        assert_eq!(
            color
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .map(|(i, pixel)| policy.alpha(i, pixel))
                .collect::<Vec<_>>(),
            [255, 255]
        );
        let gray = lhr_assets::Texture {
            width: 2,
            height: 1,
            rgba: vec![0, 0, 0, 255, 255, 255, 255, 0],
        };
        let policy = InspectionAlpha::select(Some(&color), Some(&gray), false).unwrap();
        assert!(!policy.omitted);
        assert_eq!(
            [
                policy.alpha(0, &[40, 80, 120, 255]),
                policy.alpha(1, &[100, 150, 200, 255])
            ],
            [0, 255]
        );
    }

    #[test]
    fn mirror_frames_and_env_materials_emit_parallel_reflections() {
        use crate::model_loading::tests::frame;
        use lhr_render::{AlphaMode, RenderMaterial};

        let path = std::env::temp_dir().join(format!(
            "lhr-mirror-refl-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();

        let mut mirror_frame = frame(1, None, [2.0, 3.0, 4.0]);
        mirror_frame.visual = Some(8);
        mirror_frame.render_flags = 0x10;
        mirror_frame.logic_flags = 0x00;
        mirror_frame.mirror = Some(lhr_assets::MirrorRecord {
            bbox_min: [-1.0, -1.0, 0.0],
            bbox_max: [1.0, 1.0, 0.0],
            bsphere_pos: [0.0; 3],
            bsphere_radius: 1.5,
            view_box: [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
            ],
            color: [0.85, 0.90, 1.0],
            range: 50.0,
            vertices: vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]],
            faces: vec![[0, 1, 2]],
        });

        let mut chrome_visual = frame(1, None, [0.0, 0.0, 0.0]);
        chrome_visual.visual = Some(0);
        chrome_visual.render_flags = 0;
        chrome_visual.logic_flags = 0;
        chrome_visual.lods.push(lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [[-1., -1., -0.5], [1., -1., 0.5], [0., 1., 0.25]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0., 0., -1.],
                    uv: [0.; 2],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 0,
                indices: vec![0, 1, 2],
            }],
        });

        let source = Arc::new(lhr_assets::Model {
            materials: vec![lhr_assets::Material {
                flags: 0x80040,
                ambient: [0.; 3],
                diffuse: [1.; 3],
                texture: String::new(),
                emission: [0.; 3],
                opacity: 1.0,
                alpha_texture: None,
                reflection: Some(0.55),
                environment_texture: None,
                animation: None,
            }],
            frames: vec![mirror_frame, chrome_visual],
        });

        let installation = lhr_assets::Installation::open(&path).unwrap();
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();

        let snapshot = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        assert_eq!(snapshot.scene.meshes.len(), 2);
        assert_eq!(snapshot.reflections.len(), snapshot.scene.meshes.len());

        // Chrome/env material draw emits clamped env reflection with white tint.
        assert!((snapshot.reflections[0].0 - 0.55).abs() < 1e-3);
        assert_eq!(snapshot.reflections[0].1, [1.0, 1.0, 1.0]);

        // MIRR mirror draw emits Opaque, two_sided=true, Z-reflected mesh, and reflection (0.88, color).
        assert_eq!(snapshot.reflections[1].0, 0.88);
        assert_eq!(snapshot.reflections[1].1, [0.85, 0.90, 1.0]);
        let RenderMaterial::Original(mirror_mat) = snapshot.scene.meshes[1].material else {
            panic!("expected Original material for mirror mesh");
        };
        assert_eq!(mirror_mat.alpha, AlphaMode::Opaque);
        assert!(mirror_mat.two_sided);
        // Vertex 0: local [-1, -1, 0] + world [2, 3, 4] -> PC [1, 2, 4] -> RH [1, 2, -4].
        assert_eq!(
            snapshot.scene.meshes[1].vertices[0].position,
            [1.0, 2.0, -4.0]
        );

        arena.close(model).unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn detected_water_plane_y_extracts_horizontal_water_elevation_and_none_without_water() {
        use crate::model_loading::tests::frame;

        let path = std::env::temp_dir().join(format!(
            "lhr-water-plane-y-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();

        let make_quad = |name: &str, y: f32| {
            let mut visual = frame(1, None, [0.0, 0.0, 0.0]);
            visual.name = name.into();
            visual.name_bytes = name.as_bytes().to_vec();
            visual.visual = Some(0);
            visual.render_flags = 0;
            visual.logic_flags = 0;
            visual.lods.push(lhr_assets::Lod {
                distance: 0.0,
                uv_only: None,
                vertices: [
                    [-10.0, y, -10.0],
                    [10.0, y, -10.0],
                    [10.0, y, 10.0],
                    [-10.0, y, 10.0],
                ]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0.0, 1.0, 0.0],
                    uv: [0.0, 0.0],
                })
                .to_vec(),
                groups: vec![lhr_assets::FaceGroup {
                    material: 0,
                    indices: vec![0, 1, 2, 0, 2, 3],
                }],
            });
            visual
        };
        let plain_mat = lhr_assets::Material {
            flags: 0,
            ambient: [0.; 3],
            diffuse: [1.; 3],
            texture: String::new(),
            emission: [0.; 3],
            opacity: 1.0,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        };

        // 1. Horizontal water quad at y = 3.25 -> detected_water_plane_y == Some(3.25).
        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let water_model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, water_model.root()).unwrap();
        arena
            .load_parsed_into_model(
                water_model,
                Arc::new(lhr_assets::Model {
                    materials: vec![plain_mat.clone()],
                    frames: vec![make_quad("reka_surface", 3.25)],
                }),
            )
            .unwrap();
        arena
            .load_plain_visual_resources(water_model, &installation)
            .unwrap();
        let water_snapshot = snapshot_arena_tree(&mut arena, water_model.root()).unwrap();
        let detected = water_snapshot
            .detected_water_plane_y
            .expect("expected horizontal water quad elevation");
        assert!(
            (detected - 3.25).abs() < 1e-5,
            "expected detected_water_plane_y == 3.25, got {detected}"
        );
        arena.close(water_model).unwrap();

        // 2. Non-water horizontal quad -> detected_water_plane_y == None.
        let dry_model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, dry_model.root()).unwrap();
        arena
            .load_parsed_into_model(
                dry_model,
                Arc::new(lhr_assets::Model {
                    materials: vec![plain_mat],
                    frames: vec![make_quad("asphalt_road", 0.0)],
                }),
            )
            .unwrap();
        arena
            .load_plain_visual_resources(dry_model, &installation)
            .unwrap();
        let dry_snapshot = snapshot_arena_tree(&mut arena, dry_model.root()).unwrap();
        assert_eq!(dry_snapshot.detected_water_plane_y, None);
        arena.close(dry_model).unwrap();

        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn is_water_name_bytes_matches_ascii_case_variants_without_allocation() {
        for water in [
            b"voda".as_slice(),
            b"VODA",
            b"VoDa",
            b"p_voda_hladina.bmp",
            b"water",
            b"WATER",
            b"WaTeR_01",
            b"reka",
            b"REKA_SURFACE",
            b"ReKa",
            b"river",
            b"RIVER",
            b"RiVeR_bank.tga",
            b"VODA\0asphalt",
            b"\xf8eka_voda.bmp",
        ] {
            assert!(
                is_water_name_bytes(water),
                "expected water match for {:?}",
                String::from_utf8_lossy(water)
            );
        }
        for dry in [
            b"".as_slice(),
            b"vod",
            b"wat",
            b"asphalt_road",
            b"vodka.bmp",
            b"car_body",
            b"asphalt\0voda",
            b"\0water",
        ] {
            assert!(
                !is_water_name_bytes(dry),
                "expected non-water for {:?}",
                String::from_utf8_lossy(dry)
            );
        }
    }

    #[test]
    fn world_normal_transform_handles_rotation_nonuniform_scale_and_degenerate_fallback() {
        // 1. Identity reflects Z into GPU presentation space.
        let id = compute_world_normal_matrix(&crate::native_transform::SMatrix::identity());
        assert_eq!(
            transform_normal_to_gpu(&id, [0.0, 1.0, 0.0]),
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            transform_normal_to_gpu(&id, [0.0, 0.0, 1.0]),
            [0.0, 0.0, -1.0]
        );

        // 2. Non-uniform scale (2, 1, 1) transforms normals via inverse-transpose (0.5, 1, 1).
        let mut scaled = crate::native_transform::SMatrix::identity();
        scaled.elements[0] = 2.0;
        let scaled_nmat = compute_world_normal_matrix(&scaled);
        let transformed = transform_normal_to_gpu(&scaled_nmat, [1.0, 1.0, 0.0]);
        let expected_len = (0.25_f32 + 1.0_f32).sqrt();
        assert!((transformed[0] - 0.5 / expected_len).abs() < 1e-5);
        assert!((transformed[1] - 1.0 / expected_len).abs() < 1e-5);
        assert_eq!(transformed[2], 0.0);

        // 3. Negative X scale (mirror) preserves outward normal sign.
        let mut mirrored = crate::native_transform::SMatrix::identity();
        mirrored.elements[0] = -1.0;
        let mirrored_nmat = compute_world_normal_matrix(&mirrored);
        assert_eq!(
            transform_normal_to_gpu(&mirrored_nmat, [1.0, 0.0, 0.0]),
            [-1.0, 0.0, 0.0]
        );

        // 4. Degenerate / non-finite normals safely fall back to [0.0, 1.0, 0.0].
        assert_eq!(
            transform_normal_to_gpu(&id, [0.0, 0.0, 0.0]),
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            transform_normal_to_gpu(&id, [f32::NAN, 0.0, 1.0]),
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            transform_normal_to_gpu(&id, [f32::INFINITY, 0.0, 0.0]),
            [0.0, 1.0, 0.0]
        );
    }

    #[test]
    fn resident_model_matrix_matches_legacy_cpu_world_transform_and_hits_cache_on_second_frame() {
        use crate::model_loading::tests::frame;
        use std::collections::HashSet;

        let path = std::env::temp_dir().join(format!(
            "lhr-resident-static-cache-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();

        let mut visual = frame(1, None, [12.5, -4.25, 19.75]);
        visual.visual = Some(0);
        visual.render_flags = 0;
        visual.logic_flags = 0;
        visual.scale = [2.0, 0.5, 1.5];
        // 60-degree rotation around normalized [0.3, 0.7, -0.6] axis.
        let axis = glam::Vec3::new(0.3, 0.7, -0.6).normalize();
        let q = glam::Quat::from_axis_angle(axis, 60_f32.to_radians());
        visual.rotation_wxyz = [q.w, q.x, q.y, q.z];
        visual.lods.push(lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [
                ([-1.5, -0.75, 0.25], [0.0, 1.0, 0.0]),
                ([2.25, -1.0, -0.5], [1.0, 0.5, 0.0]),
                ([0.5, 1.75, 1.25], [0.0, 0.0, 1.0]),
            ]
            .map(|(position, normal)| lhr_assets::Vertex {
                position,
                normal,
                uv: [0.25, 0.75],
            })
            .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 0,
                indices: vec![0, 1, 2],
            }],
        });

        let source = Arc::new(lhr_assets::Model {
            materials: vec![lhr_assets::Material {
                flags: 0,
                ambient: [0.; 3],
                diffuse: [1.; 3],
                texture: String::new(),
                emission: [0.; 3],
                opacity: 1.0,
                alpha_texture: None,
                reflection: None,
                environment_texture: None,
                animation: None,
            }],
            frames: vec![visual],
        });

        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        arena.update_frame(model.root()).unwrap();

        let legacy = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        assert_eq!(legacy.scene.meshes.len(), 1);

        let mut resident_cache = HashSet::<StaticMeshKey>::new();
        let first = snapshot_resident_arena_tree(&mut arena, model.root(), &mut |key| {
            resident_cache.contains(&key)
        })
        .unwrap();
        assert_eq!(first.draws.len(), 1);
        assert_eq!(first.bone_palette.len(), 0);
        let draw1 = &first.draws[0];
        assert_eq!(draw1.bone_offset, 0);
        assert_eq!(draw1.bone_count, 0);
        assert!(draw1.dynamic_vertices.is_none());
        assert!(draw1.dynamic_lighting.is_none());
        let payload1 = draw1
            .payload
            .as_ref()
            .expect("first frame must emit upload payload on cache miss");
        assert!(payload1.skin_weights.is_none());
        assert_eq!(payload1.vertices.len(), 3);
        assert_eq!(payload1.indices, vec![0, 1, 2]);

        // Verify `model * [x_l, y_l, z_l, 1]^T` matches legacy CPU `world.try_transform_point`
        // reflected to `[x, y, -z]` within 1e-5, and `normal_matrix` matches legacy GPU normals.
        let legacy_mesh = &legacy.scene.meshes[0];
        let legacy_normals = legacy.draw_normals[0].as_ref().unwrap();
        let payload_normals = payload1.normals.as_ref().unwrap();
        for i in 0..3 {
            let local_v = payload1.vertices[i].position;
            let gpu_v =
                (draw1.model * glam::Vec4::new(local_v[0], local_v[1], local_v[2], 1.0)).truncate();
            let leg_v = glam::Vec3::from_array(legacy_mesh.vertices[i].position);
            assert!(
                (gpu_v - leg_v).length() < 1e-5,
                "vertex {i} mismatch: gpu={gpu_v:?} legacy={leg_v:?}"
            );

            let local_n = payload_normals[i];
            let gpu_n = (draw1.normal_matrix
                * glam::Vec4::new(local_n[0], local_n[1], local_n[2], 0.0))
            .truncate()
            .normalize();
            let leg_n = glam::Vec3::from_array(legacy_normals[i]);
            assert!(
                (gpu_n - leg_n).length() < 1e-5,
                "normal {i} mismatch: gpu={gpu_n:?} legacy={leg_n:?}"
            );
        }
        assert!(first.world_bounds_gpu.is_some());

        // Populate cache and run second frame: must be a zero-payload cache hit!
        resident_cache.insert(draw1.key);
        let second = snapshot_resident_arena_tree(&mut arena, model.root(), &mut |key| {
            resident_cache.contains(&key)
        })
        .unwrap();
        assert_eq!(second.draws.len(), 1);
        let draw2 = &second.draws[0];
        assert_eq!(draw2.key, draw1.key);
        assert!(
            draw2.payload.is_none(),
            "second frame must skip payload emission on resident cache hit"
        );
        assert!(draw2.dynamic_vertices.is_none());
        assert!(draw2.dynamic_lighting.is_none());
        assert_eq!(draw2.model, draw1.model);
        assert_eq!(draw2.normal_matrix, draw1.normal_matrix);
        assert_eq!(second.world_bounds_gpu, first.world_bounds_gpu);

        arena.close(model).unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn resident_gpu_skinning_populates_bone_palette_weights_and_matches_legacy_cpu_skinning() {
        use std::collections::HashSet;

        let path = std::env::temp_dir().join(format!(
            "lhr-resident-gpu-skin-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();

        let mut source = (*crate::model_loading::tests::skinned_source()).clone();
        let visual = &mut source.frames[0];
        visual.lods[0].vertices.push(lhr_assets::Vertex {
            position: [0., 0., 0.],
            normal: [0., 0., 1.],
            uv: [0., 1.],
        });
        visual.lods[0].groups.push(lhr_assets::FaceGroup {
            material: 0,
            indices: vec![0, 1, 2],
        });
        visual.skin.as_mut().unwrap().lods[0]
            .definition
            .as_mut()
            .unwrap()
            .root_vertex_count = 2;
        source.materials.push(lhr_assets::Material {
            flags: 0,
            ambient: [1.; 3],
            diffuse: [1.; 3],
            texture: String::new(),
            emission: [0.; 3],
            opacity: 1.,
            alpha_texture: None,
            reflection: None,
            environment_texture: None,
            animation: None,
        });

        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena
            .load_parsed_into_model(model, Arc::new(source))
            .unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        let joint = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&key| arena.frame(key).unwrap().source_index == Some(1))
            .unwrap();
        arena
            .graph
            .assign_position(model.root(), [11., -3., 5.])
            .unwrap();
        arena.update_frame(model.root()).unwrap();

        let eval_gpu_skinned = |rest_pos: [f32; 3],
                                weight: lhr_render::SkinWeightVertex,
                                draw: &ResidentDrawItem,
                                bones: &[lhr_render::GpuBoneMatrixPair]|
         -> glam::Vec3 {
            let off = draw.bone_offset as usize;
            let b0 =
                glam::Mat4::from_cols_array_2d(&bones[off + weight.joints[0] as usize].pos_mat);
            let p0 = b0.transform_point3(glam::Vec3::from_array(rest_pos));
            let skinned = if weight.joints[0] == weight.joints[1] || weight.weight == 1.0 {
                p0
            } else {
                let b1 =
                    glam::Mat4::from_cols_array_2d(&bones[off + weight.joints[1] as usize].pos_mat);
                let p1 = b1.transform_point3(glam::Vec3::from_array(rest_pos));
                p0 * weight.weight + p1 * (1.0 - weight.weight)
            };
            draw.model.transform_point3(skinned)
        };

        let legacy1 = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        let mut cache = HashSet::<StaticMeshKey>::new();
        let res1 =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(res1.draws.len(), 1);
        let draw1 = &res1.draws[0];
        assert_eq!(draw1.bone_offset, 0);
        assert!(draw1.bone_count > 0);
        assert_eq!(res1.bone_palette.len(), draw1.bone_count as usize);
        let payload1 = draw1.payload.as_ref().expect("initial skinned cache miss");
        let weights = payload1
            .skin_weights
            .as_ref()
            .expect("skinned payload must carry SkinWeightVertex weights")
            .clone();
        assert_eq!(weights.len(), payload1.vertices.len());
        let rest_vertices = payload1.vertices.clone();
        for i in 0..rest_vertices.len() {
            let gpu_pos = eval_gpu_skinned(
                rest_vertices[i].position,
                weights[i],
                draw1,
                &res1.bone_palette,
            );
            let legacy_pos = glam::Vec3::from_array(legacy1.scene.meshes[0].vertices[i].position);
            assert!(
                (gpu_pos - legacy_pos).length() < 1e-5,
                "initial skinned vertex {i} mismatch: gpu={gpu_pos:?} legacy={legacy_pos:?}"
            );
        }

        // Move joint and re-snapshot with cache populated: payload must be None,
        // bone palette must update, and GPU skinning must match legacy CPU pose.
        cache.insert(draw1.key);
        arena.graph.assign_position(joint, [6., 0., 0.]).unwrap();
        arena.update_frame(model.root()).unwrap();

        let legacy2 = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        let res2 =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(res2.draws.len(), 1);
        let draw2 = &res2.draws[0];
        assert_eq!(draw2.key, draw1.key);
        assert!(draw2.payload.is_none());
        assert!(draw2.dynamic_vertices.is_none());
        assert!(draw2.bone_count > 0);
        assert_eq!(res2.bone_palette.len(), draw2.bone_count as usize);
        for i in 0..rest_vertices.len() {
            let gpu_pos = eval_gpu_skinned(
                rest_vertices[i].position,
                weights[i],
                draw2,
                &res2.bone_palette,
            );
            let legacy_pos = glam::Vec3::from_array(legacy2.scene.meshes[0].vertices[i].position);
            assert!(
                (gpu_pos - legacy_pos).length() < 1e-5,
                "animated skinned vertex {i} mismatch: gpu={gpu_pos:?} legacy={legacy_pos:?}"
            );
        }

        arena.close(model).unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn resident_water_plane_y_and_mirror_preserve_parity_across_cache_hits() {
        use crate::model_loading::tests::frame;
        use std::collections::HashSet;

        let path = std::env::temp_dir().join(format!(
            "lhr-resident-water-mirror-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();

        let mut water = frame(1, None, [0.0, 0.0, 0.0]);
        water.name = "reka_surface".into();
        water.name_bytes = b"reka_surface".to_vec();
        water.visual = Some(0);
        water.render_flags = 0;
        water.logic_flags = 0;
        water.lods.push(lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [
                [-10.0, 3.25, -10.0],
                [10.0, 3.25, -10.0],
                [10.0, 3.25, 10.0],
                [-10.0, 3.25, 10.0],
            ]
            .map(|position| lhr_assets::Vertex {
                position,
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
            })
            .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 0,
                indices: vec![0, 1, 2, 0, 2, 3],
            }],
        });

        let mut mirror_frame = frame(1, None, [2.0, 3.0, 4.0]);
        mirror_frame.visual = Some(8);
        mirror_frame.render_flags = 0x10;
        mirror_frame.logic_flags = 0x00;
        mirror_frame.mirror = Some(lhr_assets::MirrorRecord {
            bbox_min: [-1.0, -1.0, 0.0],
            bbox_max: [1.0, 1.0, 0.0],
            bsphere_pos: [0.0; 3],
            bsphere_radius: 1.5,
            view_box: [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
            ],
            color: [0.85, 0.90, 1.0],
            range: 50.0,
            vertices: vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]],
            faces: vec![[0, 1, 2]],
        });

        let source = Arc::new(lhr_assets::Model {
            materials: vec![lhr_assets::Material {
                flags: 0,
                ambient: [0.; 3],
                diffuse: [1.; 3],
                texture: String::new(),
                emission: [0.; 3],
                opacity: 1.0,
                alpha_texture: None,
                reflection: None,
                environment_texture: None,
                animation: None,
            }],
            frames: vec![water, mirror_frame],
        });

        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();

        let mut cache = HashSet::<StaticMeshKey>::new();
        let first =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(first.draws.len(), 2);
        assert!(first.draws[0].is_water_candidate);
        assert!(
            (first.draws[0]
                .payload
                .as_ref()
                .unwrap()
                .water_local_y
                .unwrap()
                - 3.25)
                .abs()
                < 1e-5
        );
        assert!((first.detected_water_plane_y.unwrap() - 3.25).abs() < 1e-5);
        assert!(matches!(first.draws[1].key, StaticMeshKey::Mirror { .. }));
        let mirror_local_v0 = first.draws[1].payload.as_ref().unwrap().vertices[0].position;
        let mirror_world_v0 = first.draws[1]
            .model
            .transform_point3(glam::Vec3::from_array(mirror_local_v0));
        assert!((mirror_world_v0 - glam::Vec3::new(1.0, 2.0, -4.0)).length() < 1e-5);

        for d in &first.draws {
            cache.insert(d.key);
        }
        let second =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(second.draws.len(), 2);
        assert!(second.draws.iter().all(|d| d.payload.is_none()));
        assert!((second.detected_water_plane_y.unwrap() - 3.25).abs() < 1e-5);

        arena.close(model).unwrap();
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn m67_env_texture_vertical_mirror_no_fog_and_native_projector_parity() {
        use crate::model_loading::tests::frame;
        use std::collections::HashSet;

        let path = std::env::temp_dir().join(format!(
            "lhr-m67-env-mirror-nofog-proj-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("maps")).unwrap();

        // Write a tiny 2x2 24-bit BMP environment texture into `maps/env_chrome.bmp`.
        let mut bmp = vec![0u8; 70];
        bmp[..2].copy_from_slice(b"BM");
        bmp[2..6].copy_from_slice(&70u32.to_le_bytes());
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&2i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&2i32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        for row in 0..2 {
            let base = 54 + row * 8;
            bmp[base..base + 3].copy_from_slice(&[240, 180, 120]); // BGR -> RGB(120, 180, 240)
            bmp[base + 3..base + 6].copy_from_slice(&[240, 180, 120]);
        }
        std::fs::write(path.join("maps/env_chrome.bmp"), &bmp).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();

        // 1. Env-mapped car chrome mesh (will also receive VISF_NO_FOG).
        let mut chrome = frame(1, None, [0.0, 0.0, 0.0]);
        chrome.name = "chrome_bumper".into();
        chrome.name_bytes = b"chrome_bumper".to_vec();
        chrome.visual = Some(0);
        chrome.render_flags = 0;
        chrome.logic_flags = 0;
        chrome.lods.push(lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0.0, 0.0, 1.0],
                    uv: [0.0, 0.0],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 0,
                indices: vec![0, 1, 2],
            }],
        });

        // 2. Vertical wall `I3D_mirror` at z = 5.0 (normal along GPU Z, `is_horizontal == false`).
        let mut mirror_frame = frame(1, None, [0.0, 2.0, 5.0]);
        mirror_frame.visual = Some(8);
        mirror_frame.render_flags = 0x10;
        mirror_frame.logic_flags = 0x00;
        mirror_frame.mirror = Some(lhr_assets::MirrorRecord {
            bbox_min: [-2.0, -1.0, 0.0],
            bbox_max: [2.0, 1.0, 0.0],
            bsphere_pos: [0.0; 3],
            bsphere_radius: 2.5,
            view_box: [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
            ],
            color: [0.9, 0.95, 1.0],
            range: 35.0,
            vertices: vec![[-2.0, -1.0, 0.0], [2.0, -1.0, 0.0], [0.0, 1.0, 0.0]],
            faces: vec![[0, 1, 2]],
        });

        // 3. Horizontal water mesh (`is_planar_reflector == true`, no env_map).
        let mut water = frame(1, None, [0.0, 0.0, 0.0]);
        water.name = "reka_surface".into();
        water.name_bytes = b"reka_surface".to_vec();
        water.visual = Some(0);
        water.render_flags = 0;
        water.logic_flags = 0;
        water.lods.push(lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [
                [-5.0, 1.0, -5.0],
                [5.0, 1.0, -5.0],
                [5.0, 1.0, 5.0],
                [-5.0, 1.0, 5.0],
            ]
            .map(|position| lhr_assets::Vertex {
                position,
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
            })
            .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 1,
                indices: vec![0, 1, 2, 0, 2, 3],
            }],
        });

        // `flags` encodes MATF_ENV_MAP (0x80000), env_mode = 1 (<< 12), env_blend = 2 (<< 8), scale byte = 0x40 (64).
        let env_flags = 0x0008_0000 | (1 << 12) | (2 << 8) | 0x40;
        let source = Arc::new(lhr_assets::Model {
            materials: vec![
                lhr_assets::Material {
                    flags: env_flags,
                    ambient: [0.2; 3],
                    diffuse: [0.9; 3],
                    texture: String::new(),
                    emission: [0.0; 3],
                    opacity: 1.0,
                    alpha_texture: None,
                    reflection: Some(0.6),
                    environment_texture: Some("env_chrome.bmp".into()),
                    animation: None,
                },
                lhr_assets::Material {
                    flags: 0,
                    ambient: [0.0; 3],
                    diffuse: [1.0; 3],
                    texture: String::new(),
                    emission: [0.0; 3],
                    opacity: 1.0,
                    alpha_texture: None,
                    reflection: None,
                    environment_texture: None,
                    animation: None,
                },
            ],
            frames: vec![chrome, mirror_frame, water],
        });

        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();

        let chrome_key = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&k| arena.frame(k).unwrap().source_index == Some(0))
            .unwrap();
        let mirror_key = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&k| arena.frame(k).unwrap().source_index == Some(1))
            .unwrap();
        let water_key = arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&k| arena.frame(k).unwrap().source_index == Some(2))
            .unwrap();
        arena
            .graph
            .projected_state_mut(chrome_key)
            .unwrap()
            .visual_flags |= crate::frame_mirror::VISF_NO_FOG;

        // Add two native `FrameKind::Projector` frames under `model.root()`: one active (mode=4 AddFade),
        // one disabled (must be skipped).
        let proj_on = arena.create_projector().unwrap();
        arena
            .link_frame_to_safe(proj_on, Some(model.root()))
            .unwrap();
        arena.set_frame_on(proj_on, 1).unwrap();
        arena.set_frame_position(proj_on, [2.0, 4.0, 6.0]).unwrap();
        arena.graph.assign_scale(proj_on, [3.0, 2.0, 20.0]).unwrap();
        arena.set_projector_orthogonal(proj_on, 0).unwrap();
        arena.set_projector_color(proj_on, [1.0, 0.9, 0.7]).unwrap();
        arena.set_projector_alpha(proj_on, 0.75).unwrap();
        arena.set_projector_mode(proj_on, 4).unwrap(); // AddFade

        let proj_off = arena.create_projector().unwrap();
        arena
            .link_frame_to_safe(proj_off, Some(model.root()))
            .unwrap();
        arena.set_frame_on(proj_off, 0).unwrap();
        arena.set_projector_alpha(proj_off, 0.9).unwrap();

        arena.update_frame(model.root()).unwrap();

        // Legacy snapshot checks.
        let legacy = snapshot_arena_tree(&mut arena, model.root()).unwrap();
        assert_eq!(legacy.scene.meshes.len(), 3);
        assert_eq!(legacy.env_maps.len(), 3);
        assert_eq!(legacy.planar_reflectors.len(), 3);
        assert_eq!(legacy.no_fog_flags.len(), 3);
        let leg_chrome = legacy
            .draw_frames
            .iter()
            .position(|&f| f == chrome_key)
            .unwrap();
        let leg_water = legacy
            .draw_frames
            .iter()
            .position(|&f| f == water_key)
            .unwrap();
        let leg_mirror = legacy
            .draw_frames
            .iter()
            .position(|&f| f == mirror_key)
            .unwrap();

        let expected_scale = 2.0 * std::f32::consts::SQRT_2 / 64.0;
        let chrome_env = legacy.env_maps[leg_chrome]
            .as_ref()
            .expect("chrome draw must carry real MeshEnvMap");
        assert_eq!(chrome_env.mode, 1);
        assert_eq!(chrome_env.blend, 2);
        assert!((chrome_env.scale - expected_scale).abs() < 1e-5);
        assert!((chrome_env.alpha - 0.6).abs() < 1e-5);
        assert_eq!(chrome_env.texture.repeat, [true, true]);
        assert_eq!(&chrome_env.texture.rgba[..4], &[120, 180, 240, 255]);
        assert!(
            !legacy.planar_reflectors[leg_chrome],
            "env-mapped car chrome must NOT be marked as a planar reflector"
        );
        assert!(
            legacy.no_fog_flags[leg_chrome],
            "VISF_NO_FOG must propagate to chrome draw"
        );

        // Water draw & mirror draw: both planar reflectors, no env_map, no_fog = false.
        assert!(legacy.env_maps[leg_water].is_none());
        assert!(legacy.planar_reflectors[leg_water]);
        assert!(!legacy.no_fog_flags[leg_water]);
        assert!(legacy.env_maps[leg_mirror].is_none());
        assert!(legacy.planar_reflectors[leg_mirror]);
        assert!(!legacy.no_fog_flags[leg_mirror]);

        let mirror_plane = legacy
            .detected_mirror_plane
            .expect("vertical I3D_mirror must emit DetectedMirrorPlane");
        assert!(!mirror_plane.is_horizontal);
        assert!(mirror_plane.normal[2].abs() > 0.99);
        assert!((mirror_plane.range - 35.0).abs() < 1e-5);
        let plane_eval = mirror_plane.normal[0] * mirror_plane.center[0]
            + mirror_plane.normal[1] * mirror_plane.center[1]
            + mirror_plane.normal[2] * mirror_plane.center[2]
            + mirror_plane.d;
        assert!(plane_eval.abs() < 1e-4);
        let mirror_normals = legacy.draw_normals[leg_mirror]
            .as_ref()
            .expect("mirror must emit smooth per-vertex normals");
        assert_eq!(mirror_normals.len(), 3);
        assert!(mirror_normals.iter().all(|&n| n == mirror_plane.normal));

        // Native projector checks (legacy).
        assert_eq!(
            legacy.projectors.len(),
            1,
            "disabled projector must be skipped"
        );
        let (leg_proj, leg_proj_tex) = &legacy.projectors[0];
        assert!(leg_proj_tex.is_none());
        assert_eq!(leg_proj.mode, lhr_render::ProjectorMode::AddFade);
        assert!(!leg_proj.orthogonal);
        assert!((leg_proj.alpha - 0.75).abs() < 1e-5);
        assert_eq!(leg_proj.color, [1.0, 0.9, 0.7]);
        assert!(
            (glam::Vec3::from_array(leg_proj.direction) - glam::Vec3::NEG_Z).length() < 1e-5,
            "PC +Z projector must face GPU -Z, got {:?}",
            leg_proj.direction
        );
        // Verify inv_world_gpu * p_gpu == p_local_pc:
        // p_local_pc = (0.5, -0.5, 0.5) => p_pc = (2 + 1.5, 4 - 1.0, 6 + 10.0) = (3.5, 3.0, 16.0)
        // => p_gpu = (3.5, 3.0, -16.0).
        let inv_m = glam::Mat4::from_cols_array_2d(&leg_proj.inv_world);
        let p_local = inv_m.transform_point3(glam::Vec3::new(3.5, 3.0, -16.0));
        assert!(
            (p_local - glam::Vec3::new(0.5, -0.5, 0.5)).length() < 1e-4,
            "expected local PC (0.5, -0.5, 0.5), got {p_local:?}"
        );

        // Resident snapshot checks (miss + cache hit + DrawInstance propagation).
        let mut cache = HashSet::<StaticMeshKey>::new();
        let res1 =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(res1.draws.len(), 3);
        let res_chrome_idx = res1
            .draw_frames
            .iter()
            .position(|&f| f == chrome_key)
            .unwrap();
        let res_water_idx = res1
            .draw_frames
            .iter()
            .position(|&f| f == water_key)
            .unwrap();
        let res_mirror_idx = res1
            .draw_frames
            .iter()
            .position(|&f| f == mirror_key)
            .unwrap();
        let res_chrome = &res1.draws[res_chrome_idx];
        let res_water = &res1.draws[res_water_idx];
        let res_mirror = &res1.draws[res_mirror_idx];

        let res_env = res_chrome
            .payload
            .as_ref()
            .unwrap()
            .env_map
            .as_ref()
            .expect("resident chrome payload must carry MeshEnvMap");
        assert_eq!(res_env.mode, chrome_env.mode);
        assert_eq!(res_env.blend, chrome_env.blend);
        assert!((res_env.scale - chrome_env.scale).abs() < 1e-5);
        assert!((res_env.alpha - chrome_env.alpha).abs() < 1e-5);
        assert_eq!(res_env.texture.repeat, [true, true]);

        assert!(!res_chrome.is_planar_reflector);
        assert!(res_chrome.no_fog);
        let chrome_inst = res_chrome.to_draw_instance(lhr_render::ResidentMeshId(0));
        assert!(!chrome_inst.is_planar_reflector);
        assert!(chrome_inst.no_fog);

        assert!(res_water.is_planar_reflector);
        assert!(!res_water.no_fog);
        assert!(res_mirror.is_planar_reflector);
        assert!(!res_mirror.no_fog);
        let mirror_inst = res_mirror.to_draw_instance(lhr_render::ResidentMeshId(2));
        assert!(mirror_inst.is_planar_reflector);
        assert!(!mirror_inst.no_fog);

        assert_eq!(res1.detected_mirror_plane, legacy.detected_mirror_plane);
        let res_mirror_normals = res_mirror
            .payload
            .as_ref()
            .unwrap()
            .normals
            .as_ref()
            .unwrap();
        let transformed_mirror_n = (res_mirror.normal_matrix
            * glam::Vec3::from_array(res_mirror_normals[0]).extend(0.0))
        .truncate()
        .normalize();
        assert!(
            (transformed_mirror_n - glam::Vec3::from_array(mirror_plane.normal)).length() < 1e-5,
            "resident mirror normal must transform to world GPU mirror plane normal"
        );
        assert_eq!(res1.projectors.len(), 1);
        assert_eq!(res1.projectors[0].0, legacy.projectors[0].0);

        // Cache hit preserves detected_mirror_plane, projectors, no_fog, and is_planar_reflector.
        for d in &res1.draws {
            cache.insert(d.key);
        }
        let res2 =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert!(res2.draws.iter().all(|d| d.payload.is_none()));
        assert!(
            res2.draws[res_chrome_idx].no_fog && !res2.draws[res_chrome_idx].is_planar_reflector
        );
        assert!(
            res2.draws[res_water_idx].is_planar_reflector
                && res2.draws[res_mirror_idx].is_planar_reflector
        );
        assert_eq!(res2.detected_mirror_plane, legacy.detected_mirror_plane);
        assert_eq!(res2.projectors.len(), 1);

        arena.link_frame_to_safe(proj_on, None).unwrap();
        arena.link_frame_to_safe(proj_off, None).unwrap();
        arena.close(model).unwrap();
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn resident_visual_group_key_tracks_vb_revision_after_vertex_mutation() {
        use crate::model_loading::tests::frame;
        use std::collections::HashSet;

        let path = std::env::temp_dir().join(format!(
            "lhr-resident-vb-revision-{}-{}",
            std::process::id(),
            crate::frame_lookup::incarnation()
        ));
        std::fs::create_dir(&path).unwrap();
        let installation = lhr_assets::Installation::open(&path).unwrap();

        let mut visual = frame(1, None, [0.0, 0.0, 0.0]);
        visual.visual = Some(0);
        visual.render_flags = 0;
        visual.logic_flags = 0;
        visual.lods.push(lhr_assets::Lod {
            distance: 0.0,
            uv_only: None,
            vertices: [[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
                .map(|position| lhr_assets::Vertex {
                    position,
                    normal: [0.0, 0.0, 1.0],
                    uv: [0.0, 0.0],
                })
                .to_vec(),
            groups: vec![lhr_assets::FaceGroup {
                material: 0,
                indices: vec![0, 1, 2],
            }],
        });
        let source = Arc::new(lhr_assets::Model {
            materials: vec![lhr_assets::Material {
                flags: 0,
                ambient: [0.0; 3],
                diffuse: [1.0; 3],
                texture: String::new(),
                emission: [0.0; 3],
                opacity: 1.0,
                alpha_texture: None,
                reflection: None,
                environment_texture: None,
                animation: None,
            }],
            frames: vec![visual],
        });

        let mut arena = ModelArena::default();
        let scene = arena.construct_scene_owner_prefix().unwrap();
        let model = arena.create_model().unwrap();
        arena.scene_add_frame(scene, model.root()).unwrap();
        arena.load_parsed_into_model(model, source).unwrap();
        arena
            .load_plain_visual_resources(model, &installation)
            .unwrap();
        arena.update_frame(model.root()).unwrap();

        let visual_key = arena.model(model).unwrap().frames[0];
        let mut cache = HashSet::<StaticMeshKey>::new();
        let before =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(before.draws.len(), 1);
        let key_before = before.draws[0].key;
        let rev_before = match key_before {
            StaticMeshKey::VisualGroup { vb_revision, .. } => vb_revision,
            other => panic!("expected VisualGroup key, got {other:?}"),
        };
        cache.insert(key_before);

        // Mutate vertex 0 X coordinate in-place (simulating vehicle hull deformation/repair).
        let object = arena
            .frame_object_resources(visual_key)
            .unwrap()
            .expect("visual object resources");
        {
            let resources = arena.loaded_visual_resources_mut().unwrap();
            let mesh = resources.object_mesh(object).unwrap().unwrap();
            let level = resources.deform_mesh_lod(mesh, 0, 0).unwrap().unwrap();
            assert!(resources.game_lock_level_vertices(level, 0).unwrap());
            let window = resources.game_level_vertex_window(level).unwrap();
            resources
                .game_write_vertex_word(window, 0, 0, -2.5)
                .unwrap();
            resources.game_unlock_frame_buffers().unwrap();
        }

        let after =
            snapshot_resident_arena_tree(&mut arena, model.root(), &mut |k| cache.contains(&k))
                .unwrap();
        assert_eq!(after.draws.len(), 1);
        let key_after = after.draws[0].key;
        let rev_after = match key_after {
            StaticMeshKey::VisualGroup { vb_revision, .. } => vb_revision,
            other => panic!("expected VisualGroup key, got {other:?}"),
        };
        assert_eq!(
            rev_after,
            rev_before + 1,
            "mutating a vertex word must advance StaticMeshKey::VisualGroup.vb_revision"
        );
        assert_ne!(key_after, key_before);
        let payload = after.draws[0].payload.as_ref().expect(
            "changed vb_revision must cause a resident cache miss and emit updated payload",
        );
        assert_eq!(payload.vertices[0].position[0], -2.5);

        arena.close(model).unwrap();
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn mirror_plane_normal_gpu_faces_viewer_under_z_reflection() {
        let id = glam::Mat3::IDENTITY;

        // Vertical wall mirror at PC z = +5 facing viewer at origin along PC -Z:
        // CW when viewed from z = 0 looking +Z: bottom-left -> top-center -> bottom-right.
        let pc_wall = [[-1.0_f32, -1.0, 5.0], [0.0, 1.0, 5.0], [1.0, -1.0, 5.0]];
        let gpu_wall = pc_wall.map(|[x, y, z]| [x, y, -z]);
        let wall_normal = compute_mirror_plane_normal_gpu(&gpu_wall, &[[0, 1, 2]]);
        let expected_wall = transform_normal_to_gpu(&id, [0.0, 0.0, -1.0]);
        assert_eq!(
            wall_normal,
            [0.0, 0.0, 1.0],
            "vertical mirror front normal in GPU RH space must point +Z toward viewer"
        );
        assert_eq!(wall_normal, expected_wall);

        // Horizontal floor mirror at y = 0 facing up (+Y) in PC LH space:
        // CW when viewed from above looking -Y (with +X right, +Z up): (-1,0,-1)->(-1,0,+1)->(+1,0,+1).
        let pc_floor = [[-1.0_f32, 0.0, -1.0], [-1.0, 0.0, 1.0], [1.0, 0.0, 1.0]];
        let gpu_floor = pc_floor.map(|[x, y, z]| [x, y, -z]);
        let floor_normal = compute_mirror_plane_normal_gpu(&gpu_floor, &[[0, 1, 2]]);
        let expected_floor = transform_normal_to_gpu(&id, [0.0, 1.0, 0.0]);
        assert_eq!(
            floor_normal,
            [0.0, 1.0, 0.0],
            "horizontal floor mirror front normal in GPU RH space must point +Y upward"
        );
        assert_eq!(floor_normal, expected_floor);
    }
}

#[cfg(test)]
#[path = "scene_render_lighting_tests.rs"]
mod lighting_tests;
