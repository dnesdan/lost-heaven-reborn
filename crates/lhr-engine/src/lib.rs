//! Reusable engine components for the Rust rewrite.
// Tests build exact native flag words as all-ones masks (`u32::MAX & !FLAG`)
// so each cleared bit stays visible; production code keeps the lint.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::identity_op))]

pub use lhr_decomp_parity::vc6_ijoy_parity;
pub use lhr_ls3df::{
    animation_set_keys, billboard_state, buffer_managers, driver_state, driver_strings,
    driver_visual_factory, frame_delta, frame_dispatch, frame_name_comparison, frame_user,
    frame_volume, i3d_object, interpolator, ishow_renderer, itexture, managed_visual_resources,
    mesh_bounds, model_tick, presentation_material, projector_pass, render_clip, render_core,
    render_ib, render_lod, render_state, render_vb, rotation_animation, scene_file_load,
    scene_tick, shadow_pass, singlemesh_bounds, singlemesh_deformation, singlemorph_state,
    singlemorph_visual, target_direction, texture_manager, visual_resources,
};
pub use lhr_math_native::{c_str, cpu_info, native_matrix, native_precision, native_transform};
pub use lhr_script_vm::{
    named_script, program_compiler, program_entity_parameters, program_instructions,
    program_parameters, program_parser, program_zero_parameters,
};
pub use lhr_ui_hud::{
    game_options, load_save_ui, mafia_hud_assets, main_menu, menu, menu_draw_resources,
    menu_gpu_widgets, menu_native_drawing, menu_rendering, menu_text_drawing, original_config,
    original_language, text_database,
};

pub mod actor_animation;
pub mod actor_frames;
pub mod actor_registry;
pub mod actor_shot;
pub mod actor_tick;
pub mod actor_world;
pub mod ai_action_combat;
pub mod ai_action_core;
pub mod ai_driver_tick;
pub mod ai_manager;
pub mod ai_path_follower;
pub mod airplane_actor;
pub mod animation_binding;
pub mod animation_blending;
pub mod animation_catalog;
pub mod animation_controller;
pub mod animation_index;
pub mod animation_pose;
pub mod animation_set_store;
mod arena_frame_names;
pub mod ballistics_fx;
pub mod binary_savegame;
pub mod box_new_actor;
pub mod break_plain_glass;
pub mod break_plain_glass_lifecycle;
pub mod break_plain_glass_merge;
pub mod break_plain_glass_update;
pub mod bridge_actor;
pub mod campaign_missions;
pub mod canonical_city_cache;
mod canonical_scene2_models;
pub mod car_actor;
pub(crate) mod car_actor_tables;
pub mod car_ai_position;
pub mod car_database;
pub mod car_effects;
pub mod car_ex_actor;
pub mod car_inspection;
mod car_particles;
pub mod car_runtime;
pub mod car_state_source;
pub mod cheat_detector;
pub mod city_base_cache;
pub mod city_services;
pub mod clock;
pub mod clock_actor;
pub mod collision_dispatch;
pub mod collision_line;
pub mod collision_links;
pub mod collision_prepare;
pub mod collision_query;
pub mod collision_scene;
pub mod collision_swept;
pub mod collision_swept_aabox;
pub mod collision_swept_box;
pub mod collision_swept_capsule;
pub mod collision_swept_volumes;
pub mod collision_swept_world;
pub mod collision_volumes;
pub mod collision_world;
pub mod collision_world_driving;
pub mod collision_world_driving_contacts;
pub mod combat_gameplay;
pub mod crash_actor;
pub mod crash_actors;
pub mod cutscene_camera;
pub mod cutscene_owner;
pub mod cutscene_recorder;
pub mod cutscene_records;
pub mod cutscene_source;
pub mod dabing;
pub mod debris;
pub mod derived_scene_actors;
pub mod dog_actor;
pub mod door_actor;
pub mod driver_lifecycle;
pub mod driver_scene;
pub mod driving_vehicle_tables;
pub mod driving_world_assets;
pub mod dyn_object_actor;
pub mod dynamic_collision_manager;
pub mod dynamic_collision_queries;
pub mod effects_table;
pub mod entity_actor;
pub mod force_feedback;
pub mod frame_area;
pub mod frame_callback;
pub mod frame_camera;
pub mod frame_dummy;
pub mod frame_emitor;
pub mod frame_fast_lookup;
pub mod frame_hierarchy_bounds;
pub mod frame_light;
pub mod frame_lookup;
pub mod frame_mirror;
pub mod frame_occluder;
pub mod frame_portal;
pub mod frame_projector;
pub mod frame_sector;
pub mod frame_shadow;
pub mod frame_sound;
pub mod frame_transform;
pub mod freeride_gameplay;
pub mod game_actor_lists;
pub mod game_ai_segments;
pub mod game_ai_segments_io;
pub mod game_camera_begin;
pub mod game_camera_projection;
pub mod game_camera_reset;
pub mod game_camera_runtime;
pub mod game_camera_tick_prologue;
pub mod game_collision;
pub mod game_controls;
pub mod game_crash_registry;
pub mod game_definition_tables;
pub mod game_housekeeping;
pub mod game_init_car_tables;
pub mod game_init_consoles;
pub mod game_init_order;
pub mod game_inter_city;
pub mod game_loadsave_controls;
pub mod game_loadsave_lifecycle;
pub mod game_mission_systems;
pub mod game_spatial_sound;
pub mod game_track_resources;
pub mod game_weather_apply;
pub mod glass_subdivision;
pub mod grenade_explosions;
pub mod host_message_pump;
pub mod host_scene_adapters;
pub mod human_actor;
pub mod human_anim_blender;
pub mod human_move_coll;
pub mod indexed_sound_manager;
pub mod indicators;
pub mod input_keyboard;
pub mod inspection_lod;
pub mod inventory_system;
pub mod joint_state;
pub mod landscape_roam;
pub mod load_scene_callback;
pub mod loaded_visual_resources;
pub mod maps_dirs;
pub mod menu_session_resources;
pub mod menu_shared_resources;
pub mod menu_startup_language;
pub mod mise01_mission;
pub mod mission_actor_lists;
pub mod mission_actor_stream;
pub mod mission_components;
pub mod mission_content_loading;
pub mod mission_effects;
pub mod mission_lifecycle;
pub mod mission_load_session;
pub mod mission_navigation_input;
pub mod mission_new_game_order;
pub mod mission_open_order;
pub mod mission_options;
pub mod mission_play;
pub mod mission_resources;
pub mod mission_scene_loading;
pub mod mission_scene_stream;
pub mod mission_session_navigation;
pub mod mission_session_roads;
pub mod mission_world_completeness;
pub mod model_animation_runtime;
pub mod model_loading;
pub mod null_material_lighting;
mod occluder_visibility;
mod original_data_chunk;
pub mod original_logo;
pub mod original_program;
pub mod original_system;
pub mod original_windows;
pub mod particle_emitor_elements;
pub mod ph_thing_ai;
pub mod ph_thing_response;
pub mod ph_thing_state;
pub mod ph_thing_update;
pub mod player_actor;
pub mod player_control;
pub mod police_bulletin;
pub mod police_pursuit;
pub mod police_state;
mod portal_visibility;
mod presentation_lighting;
pub mod program_patch;
pub mod pumper_actor;
mod race_course;
pub mod race_opponent;
pub mod racecam;
pub mod racing_championship;
pub mod racing_manager;
pub mod racing_ui_camera;
pub mod rail_generator;
pub mod railway_actor;
pub mod replay_state;
pub mod rmorf;
pub mod road_network;
pub mod runtime;
pub mod runtime_audio;
pub mod save_profile;
pub mod scene_animation_runtime;
pub mod scene_lightness;
pub mod scene_ownership;
pub mod scene_projection;
pub mod scene_render;
pub mod scene_resources;
pub mod scene_visibility;
pub mod scene_weather;
pub mod scene_weather_dummy;
pub mod script_lookup;
pub mod script_scheduler;
pub mod sector_sound_data;
pub mod selected_loop;
pub use mission_load_session::city_tick as session_city_tick;
pub mod session_cutscene_host;
pub mod session_effects;
pub mod session_hud_overlay;
pub mod session_input;
pub mod session_vehicle_audio_bridge;
pub mod session_vehicle_native_sim;
pub mod session_world_fx;
pub mod shadow_def_store;
pub mod singlemesh_binding;
pub mod singlemesh_lifecycle;
pub mod singlemesh_pose;
pub mod sledovacka;
pub mod startup_asset_backend;
pub mod traffic_car_actor;
pub mod traffic_generator;
pub mod turnout_actor;
pub mod using_object;
#[path = "car_runtime_simulation_effects.rs"]
pub mod vehicle_runtime_effects;

pub mod skeletal_animation;
pub mod skeletal_playback;
pub mod target_state;
pub mod vehicle_bodycol;
pub mod vehicle_bodycol_records;
pub mod vehicle_car_body_dynamic;
pub mod vehicle_car_contacts;
pub mod vehicle_component_records;
pub mod vehicle_contacts;
pub mod vehicle_controls;
pub mod vehicle_damage;
pub mod vehicle_damage_glass;
pub mod vehicle_drivetrain;
pub mod vehicle_dynamics;
pub mod vehicle_dynamics_body;
pub mod vehicle_dynamics_body_collision;
pub mod vehicle_dynamics_body_response;
pub mod vehicle_dynamics_forces;
pub mod vehicle_dynamics_move;
pub mod vehicle_dynamics_prepare;
pub mod vehicle_dynamics_tail;
pub mod vehicle_dynamics_tick;
pub mod vehicle_dynamics_update;
pub mod vehicle_dynamics_wheel_forces;
pub mod vehicle_engine_state;
pub mod vehicle_frame_backend;
pub mod vehicle_init;
pub mod vehicle_layout;
pub mod vehicle_owner;
pub mod vehicle_small_accessors;
pub mod vehicle_sound;
pub mod vehicle_wheel_pose;
pub mod video_player;

pub mod wagon_actor;
pub mod weapon_catalog;
pub mod weapon_models;
pub mod weather_particles;
pub mod web_path_graph;

pub mod visual_replacement;

// Wave 11–14 modules (39 pure-std modules extracted to lhr-decomp-parity;
// load_save_ui extracted to lhr-ui-hud).
pub use lhr_decomp_parity::{
    ai_driver_ops, ai_entity_combat, ai_entity_core, ai_groups_follow, ai_logs_fight_police,
    ai_sensors_wayfind, cache_chunk_i3d_helpers, camera_controller, car_actor_methods,
    collision_queries, game_actors_combat_a, game_actors_combat_b, game_actors_misc,
    game_ai_fight_police, game_ai_roads_web, game_final_parity, game_free_helpers_a,
    game_free_helpers_b, game_i3d_caches_core, game_mission_core, game_mission_misc,
    game_mission_particles, game_mission_world, game_rail_glass_veh, game_str_math_core,
    game_tail_helpers, game_ui_championship, game_ui_menu_misc, ls3df_ishow_igraph,
    ls3df_mesh_list_ops, ls3df_scene_visual_ops, menu_stream_circuit, ph_things_wagon_seats,
    player_pumper_using, program_cutscene_effects, setup_czech_parity, traffic_ped_ops,
    vehicle_effects_sounds, vehicle_runtime_ops,
};

/// Original engine-library namespace, without moving existing modules or
/// claiming an additional DLL/Cargo package or a complete LS3DF reconstruction.
pub mod ls3df {
    pub use crate::{
        c_str, driver_lifecycle, driver_scene, driver_strings, driver_visual_factory, frame_camera,
        frame_fast_lookup, frame_hierarchy_bounds, frame_light, frame_lookup, frame_occluder,
        frame_portal, frame_projector, frame_sector, i3d_object, itexture, loaded_visual_resources,
        scene_animation_runtime, scene_ownership, scene_projection, scene_resources, scene_weather,
        scene_weather_dummy, sector_sound_data, texture_manager,
    };
}

/// Original game executable boundary; replay helper names remain descriptive.
pub mod game {
    pub use crate::{
        actor_world, ai_driver_tick, car_ai_position, car_effects, car_runtime, city_base_cache,
        collision_dispatch, collision_line, collision_links, collision_prepare, collision_query,
        collision_swept, collision_swept_aabox, collision_swept_box, collision_swept_capsule,
        collision_swept_volumes, collision_swept_world, collision_volumes, collision_world,
        collision_world_driving, collision_world_driving_contacts, game_camera_projection,
        game_init_order, mission_actor_stream, mission_components, mission_lifecycle,
        mission_resources, mission_scene_loading, mission_scene_stream, mission_session_navigation,
        mission_session_roads, mission_world_completeness, original_logo, original_program,
        original_system, original_windows, police_state, program_entity_parameters,
        program_instructions, program_parser, railway_actor, replay_state, road_network,
        script_lookup, script_scheduler, traffic_car_actor, vehicle_bodycol,
        vehicle_bodycol_records, vehicle_component_records, vehicle_contacts, vehicle_controls,
        vehicle_drivetrain, vehicle_dynamics, vehicle_dynamics_body,
        vehicle_dynamics_body_collision, vehicle_dynamics_body_response, vehicle_dynamics_forces,
        vehicle_dynamics_move, vehicle_dynamics_prepare, vehicle_dynamics_tail,
        vehicle_dynamics_tick, vehicle_dynamics_update, vehicle_dynamics_wheel_forces,
        vehicle_frame_backend, vehicle_init, vehicle_owner, vehicle_sound, vehicle_wheel_pose,
    };
}

#[cfg(test)]
mod live_lod_tests;

#[cfg(test)]
mod lit_object_tests;
