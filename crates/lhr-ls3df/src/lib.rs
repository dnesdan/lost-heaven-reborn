//! LS3DF visual, texture, mesh, render-pipeline, and leaf animation/driver
//! primitives extracted from `lhr-engine`.
// Tests build exact native flag words as all-ones masks (`u32::MAX & !FLAG`)
// so each cleared bit stays visible; production code keeps the lint.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::identity_op))]

pub mod animation_set_keys;
pub mod billboard_state;
pub mod buffer_managers;
pub mod driver_state;
pub mod driver_strings;
pub mod driver_visual_factory;
pub mod frame_delta;
pub mod frame_dispatch;
pub mod frame_name_comparison;
pub mod frame_user;
pub mod frame_volume;
pub mod i3d_object;
pub mod interpolator;
pub mod ishow_renderer;
pub mod itexture;
pub mod managed_visual_resources;
pub mod mesh_bounds;
pub mod model_tick;
pub mod presentation_material;
pub mod projector_pass;
pub mod render_clip;
pub mod render_core;
pub mod render_ib;
pub mod render_lod;
pub mod render_state;
pub mod render_vb;
pub mod rotation_animation;
pub mod scene_file_load;
pub mod scene_tick;
pub mod shadow_pass;
pub mod singlemesh_bounds;
pub mod singlemesh_deformation;
pub mod singlemorph_state;
pub mod singlemorph_visual;
pub mod target_direction;
pub mod texture_manager;
pub mod visual_resources;
