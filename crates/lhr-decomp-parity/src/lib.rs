//! Pure-std Wave 11–14 decompilation parity ports across Game.exe, LS3DF.dll, and Setup.exe.
// Tests build exact native flag words as all-ones masks (`u32::MAX & !FLAG`)
// so each cleared bit stays visible; production code keeps the lint.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::identity_op))]

pub mod ai_driver_ops;
pub mod ai_entity_combat;
pub mod ai_entity_core;
pub mod ai_groups_follow;
pub mod ai_logs_fight_police;
pub mod ai_sensors_wayfind;
pub mod cache_chunk_i3d_helpers;
pub mod camera_controller;
pub mod car_actor_methods;
pub mod collision_queries;
pub mod game_actors_combat_a;
pub mod game_actors_combat_b;
pub mod game_actors_misc;
pub mod game_ai_fight_police;
pub mod game_ai_roads_web;
pub mod game_final_parity;
pub mod game_free_helpers_a;
pub mod game_free_helpers_b;
pub mod game_i3d_caches_core;
pub mod game_mission_core;
pub mod game_mission_misc;
pub mod game_mission_particles;
pub mod game_mission_world;
pub mod game_rail_glass_veh;
pub mod game_str_math_core;
pub mod game_tail_helpers;
pub mod game_ui_championship;
pub mod game_ui_menu_misc;
pub mod ls3df_ishow_igraph;
pub mod ls3df_mesh_list_ops;
pub mod ls3df_scene_visual_ops;
pub mod menu_stream_circuit;
pub mod ph_things_wagon_seats;
pub mod player_pumper_using;
pub mod program_cutscene_effects;
pub mod setup_czech_parity;
pub mod traffic_ped_ops;
pub mod vc6_ai_pathweb_parity;
pub mod vc6_airplane_physics_parity;
pub mod vc6_dog_dynobj_door_parity;
pub mod vc6_ijoy_parity;
pub mod vc6_ls3df_igraph_a_parity;
pub mod vc6_ls3df_igraph_ishow_parity;
pub mod vc6_menu_comps2_parity;
pub mod vc6_menu_comps_a_parity;
pub mod vc6_menu_comps_b_parity;
pub mod vc6_menu_func_start_parity;
pub mod vc6_misc_actors_ff_parity;
pub mod vc6_player_grenade_bridge_parity;
pub mod vc6_racecam_carc_parity;
pub mod vc6_racing_menu_parity;
pub mod vc6_railway_wagon_parity;
pub mod vc6_recorder_parity;
pub mod vc6_tools_cache_main_parity;
pub mod vc6_vehicle_car_parity;
pub mod vc6_world_fx_actors_parity;
pub mod vehicle_effects_sounds;
pub mod vehicle_runtime_ops;
