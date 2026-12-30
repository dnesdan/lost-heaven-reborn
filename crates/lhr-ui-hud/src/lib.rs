//! UI, HUD assets, text database, original config/language, native `menu.def`,
//! and load/save UI modules extracted from `lhr-engine`.
// Tests build exact native flag words as all-ones masks (`u32::MAX & !FLAG`)
// so each cleared bit stays visible; production code keeps the lint.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::identity_op))]

pub mod bitmap_atlas;
pub mod game_options;
pub mod load_save_types;
pub mod load_save_ui;
pub mod mafia_hud_assets;
pub mod main_menu;
pub mod menu;
pub mod menu_draw_resources;
pub mod menu_gpu_widgets;
pub mod menu_native_drawing;
pub mod menu_rendering;
pub mod menu_text_drawing;
pub mod original_config;
pub mod original_language;
pub mod text_database;
