#![forbid(unsafe_code)]
//! Authentic retail `tables/menu/*.mnu` GPU widget emitter producing batched
//! [`lhr_render::HudSpriteBatch`] draw lists for zero-allocation GPU compositing.
//!
//! Loads retail `.mnu` layout definitions (`gamemenu`, `optionsb`, `optionsa`,
//! `optionsc1..c3`, `waitforvid`, `setcontroltovid`, `loadgame`, `profileselect`,
//! `profilecreate`, `profiledelete`, `carcyclopedia`) and pre-converts
//! [`MafiaHudAssets`] textures (`papir3.tga`, `papir5a.tga`, `1int.tga`,
//! `0textura.tga`, white-RGB+alpha `font0..2.tga`) plus built-in `1x1` white
//! and `128x64` 5x7 fallback font atlases into immutable `Arc<lhr_render::Texture>`
//! handles ONCE inside [`RetailMenuCatalog`].
//!
//! When retail installation files or textures are unavailable, every builder
//! degrades gracefully via [`RetailMenuCatalog::fallback`] using deterministic
//! 800x600 design-space geometry matching the retail `.mnu` rectangles, Art Deco
//! parchment/brass styling, and the built-in 5x7 glyph atlas with Czech folding.

use crate::bitmap_atlas::*;
use crate::game_options::{display_key_token, BindableAction, GameOptions, KeyBindings};
use crate::load_save_ui::{
    CREDIT_HEADING, CREDIT_HEADING_LINE, CREDIT_NAME, CREDIT_TITLE, CREDIT_TITLE_BESIDE,
    CREDIT_TITLE_NAME, CREDIT_TWO_NAMES,
};
use crate::mafia_hud_assets::{MafiaBitmapFont, MafiaHudAssets};
use crate::original_language::language_code_from_version;
use lhr_assets::{parse_menu_definition, FontMetrics, Installation, MenuDefinition};
use lhr_render::{HudFilterMode, HudSpriteBatch};
use std::fmt;
use std::sync::Arc;

/// Original Mafia 1 menu design-space width (`800x600`).
pub const MENU_DESIGN_WIDTH: f32 = 800.0;
/// Original Mafia 1 menu design-space height (`800x600`).
pub const MENU_DESIGN_HEIGHT: f32 = 600.0;
/// Authentic `GM_Window` header bar height in 800x600 design pixels (`papir5a.tga`).
pub const MENU_WINDOW_TITLE_HEIGHT: f32 = 40.0;
/// Authentic `GM_WindowScroll` scrollbar width in 800x600 design pixels.
pub const MENU_SCROLLBAR_WIDTH: f32 = 18.0;

// 1930s Mafia parchment / crimson / brass palette (normalized RGBA).
const COL_SCRIM_MENU: [f32; 4] = [0.03, 0.024, 0.02, 0.62];
const COL_SCRIM_MODAL: [f32; 4] = [0.02, 0.015, 0.012, 0.52];
const COL_SCRIM_CREDITS: [f32; 4] = [0.03, 0.026, 0.022, 0.88];
const COL_DROP_SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.58];
const COL_PARCHMENT_BG: [f32; 4] = [0.855, 0.776, 0.635, 0.96];
/// Warm 1930s aged-sepia parchment tint applied to `papir3.tga` sheets.
pub const COL_PARCHMENT_PAPER_TINT: [f32; 4] = [0.95, 0.90, 0.80, 0.96];
const COL_PARCHMENT_HEADER_BG: [f32; 4] = [0.36, 0.09, 0.07, 0.96];
const COL_PARCHMENT_BORDER_OUTER: [f32; 4] = [0.376, 0.259, 0.141, 0.96];
const COL_PARCHMENT_BORDER_INNER: [f32; 4] = [0.533, 0.384, 0.212, 0.90];
const COL_BRASS_HIGHLIGHT: [f32; 4] = [0.855, 0.690, 0.345, 1.0];
const COL_BRASS_OUTER: [f32; 4] = [0.643, 0.494, 0.235, 0.95];
const COL_BRASS_SHADOW: [f32; 4] = [0.32, 0.24, 0.13, 0.85];
const COL_CRIMSON: [f32; 4] = [0.745, 0.0, 0.173, 1.0]; // Authentic 0xffbe002c
const COL_CRIMSON_UNDERLINE: [f32; 4] = [0.627, 0.0, 0.0, 1.0]; // Authentic [160, 0, 0, 255]
const COL_CRIMSON_SELECT_FILL: [f32; 4] = [0.565, 0.102, 0.078, 0.24];
const COL_CRIMSON_SELECT_STRONG: [f32; 4] = [0.565, 0.102, 0.078, 0.88];
const COL_INK_DARK: [f32; 4] = [0.06, 0.04, 0.03, 1.0];
const COL_INK_MUTED: [f32; 4] = [0.34, 0.26, 0.18, 1.0];
const COL_INK_DISABLED: [f32; 4] = [0.498, 0.498, 0.498, 1.0];
const COL_INK_CRIMSON: [f32; 4] = [0.54, 0.06, 0.05, 1.0];
const COL_WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const COL_IVORY: [f32; 4] = [0.94, 0.89, 0.78, 1.0];
const COL_IVORY_BRIGHT: [f32; 4] = [0.98, 0.95, 0.88, 1.0];
const COL_CREAM_MUTED: [f32; 4] = [0.76, 0.69, 0.56, 1.0];
const COL_RECESS_LIGHT: [f32; 4] = [0.78, 0.70, 0.55, 0.65];
const COL_RECESS_DARK: [f32; 4] = [0.10, 0.08, 0.06, 0.85];
const COL_NOIR_FRAME: [f32; 4] = [0.086, 0.067, 0.055, 0.96];
const COL_CELL_BG: [f32; 4] = [0.92, 0.86, 0.74, 0.78];
const COL_CELL_ACTIVE_BG: [f32; 4] = [0.96, 0.88, 0.76, 0.94];
const COL_HEALTH_GREEN: [f32; 4] = [0.18, 0.58, 0.22, 0.95];
const COL_HEALTH_RED: [f32; 4] = [0.72, 0.14, 0.12, 0.95];

/// Retail `.mnu` file stems pre-loaded by [`RetailMenuCatalog`].
pub const RETAIL_MENU_STEMS: [&str; 13] = [
    "gamemenu",
    "optionsb",
    "optionsa",
    "optionsc1",
    "optionsc2",
    "optionsc3",
    "waitforvid",
    "setcontroltovid",
    "loadgame",
    "profileselect",
    "profilecreate",
    "profiledelete",
    "carcyclopedia",
];

/// Pre-baked GPU bitmap font combining retail `GFnt` glyph metrics, CP1250
/// language mapping (`lang_cz.def`), and a white-RGB+alpha GPU texture atlas
/// (`[255, 255, 255, src_a]`) ready for vertex-color tinting.
#[derive(Clone)]
pub struct GpuBitmapFont {
    pub metrics: FontMetrics,
    pub language_map: [u16; 256],
    pub atlas: Arc<lhr_render::Texture>,
}

impl fmt::Debug for GpuBitmapFont {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuBitmapFont")
            .field("glyph_count", &self.metrics.glyphs.len())
            .field("atlas_dims", &(self.atlas.width, self.atlas.height))
            .finish()
    }
}

impl GpuBitmapFont {
    /// Converts a loaded CPU [`MafiaBitmapFont`] into an immutable GPU-ready
    /// font atlas with white RGB + preserved source alpha.
    #[must_use]
    pub fn from_mafia_font(font: &MafiaBitmapFont) -> Option<Self> {
        if font.metrics.glyphs.len() < 256
            || !font.metrics.height_scale.is_finite()
            || !font.metrics.width_scale.is_finite()
            || !font.metrics.uv_height.is_finite()
            || !font.metrics.tracking.is_finite()
            || !font.metrics.baseline.is_finite()
            || font.metrics.height_scale <= 0.0
            || font.metrics.width_scale <= 0.0
            || font.metrics.uv_height <= 0.0
        {
            return None;
        }
        let atlas = bake_font_alpha_mask_texture(&font.atlas)?;
        Some(Self {
            metrics: font.metrics.clone(),
            language_map: font.language_map,
            atlas,
        })
    }

    /// Measures the rendered pixel width of `text` at `line_height_px`,
    /// matching [`MafiaBitmapFont::measure_width_px`].
    #[must_use]
    pub fn measure_width_px(&self, text: &str, line_height_px: f32) -> f32 {
        if text.is_empty() || !line_height_px.is_finite() || line_height_px <= 0.0 {
            return 0.0;
        }
        let h = line_height_px * self.metrics.height_scale;
        if !h.is_finite() || h <= 0.0 {
            return 0.0;
        }
        let tracking = h * self.metrics.tracking;
        let encoded = MafiaBitmapFont::encode_utf8_to_cp1250(text);
        let mut max_width = 0.0f32;
        for line in encoded.split(|&b| b == b'\n') {
            if line.is_empty() {
                continue;
            }
            let width: f32 = line
                .iter()
                .map(|&byte| self.glyph_advance(self.language_map[byte as usize], h, tracking))
                .sum::<f32>()
                + tracking;
            max_width = max_width.max(width.max(0.0));
        }
        max_width
    }

    fn glyph_advance(&self, packed: u16, h: f32, tracking: f32) -> f32 {
        let base_idx = (packed & 0xff) as usize;
        let width = self.metrics.glyphs.get(base_idx).map_or(0.0, |g| g.width);
        if width < 0.001 {
            h * self.metrics.width_scale * 0.3
        } else {
            h * self.metrics.width_scale * width - tracking
        }
    }
}

/// Pre-loaded catalog of retail `tables/menu/*.mnu` definitions and immutable
/// GPU texture handles converted once from [`MafiaHudAssets`].
#[derive(Clone)]
pub struct RetailMenuCatalog {
    pub gamemenu: Option<MenuDefinition>,
    pub optionsb: Option<MenuDefinition>,
    pub optionsa: Option<MenuDefinition>,
    pub optionsc1: Option<MenuDefinition>,
    pub optionsc2: Option<MenuDefinition>,
    pub optionsc3: Option<MenuDefinition>,
    pub waitforvid: Option<MenuDefinition>,
    pub setcontroltovid: Option<MenuDefinition>,
    pub loadgame: Option<MenuDefinition>,
    pub profileselect: Option<MenuDefinition>,
    pub profilecreate: Option<MenuDefinition>,
    pub profiledelete: Option<MenuDefinition>,
    pub carcyclopedia: Option<MenuDefinition>,
    pub freeride: Option<MenuDefinition>,

    /// Built-in 1x1 opaque white texture (`[255, 255, 255, 255]`).
    pub white_1x1: Arc<lhr_render::Texture>,
    /// Built-in 128x64 5x7 ASCII fallback font atlas (white RGB + alpha).
    pub fallback_font_5x7: Arc<lhr_render::Texture>,

    /// `maps/papir3.tga` parchment body texture.
    pub menu_paper: Option<Arc<lhr_render::Texture>>,
    /// `maps/papir5a.tga` parchment header texture.
    pub menu_header: Option<Arc<lhr_render::Texture>>,
    /// `maps/1int.tga` color-keyed HUD texture.
    pub int_hud: Option<Arc<lhr_render::Texture>>,
    /// `maps/0textura.tga` police alert icons texture.
    pub police_icons: Option<Arc<lhr_render::Texture>>,

    /// White-RGB+alpha `font0` GPU bitmap font.
    pub font_hud: Option<GpuBitmapFont>,
    /// White-RGB+alpha `font1` GPU bitmap font.
    pub font_menu: Option<GpuBitmapFont>,
    /// White-RGB+alpha `font2` GPU bitmap font.
    pub font_title: Option<GpuBitmapFont>,
}

impl fmt::Debug for RetailMenuCatalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dims = |t: &Option<Arc<lhr_render::Texture>>| t.as_ref().map(|x| (x.width, x.height));
        f.debug_struct("RetailMenuCatalog")
            .field("loaded_menus", &self.loaded_menu_count())
            .field("menu_paper", &dims(&self.menu_paper))
            .field("menu_header", &dims(&self.menu_header))
            .field("int_hud", &dims(&self.int_hud))
            .field("police_icons", &dims(&self.police_icons))
            .field("font_hud", &self.font_hud)
            .field("font_menu", &self.font_menu)
            .field("font_title", &self.font_title)
            .finish()
    }
}

impl Default for RetailMenuCatalog {
    fn default() -> Self {
        Self::fallback()
    }
}

impl RetailMenuCatalog {
    /// Deterministic fallback catalog with no retail `.mnu` or TGA assets,
    /// retaining `white_1x1` and the built-in `128x64` 5x7 fallback font atlas.
    #[must_use]
    pub fn fallback() -> Self {
        Self::from_assets(None)
    }

    /// Builds a catalog with pre-converted GPU textures from optional
    /// [`MafiaHudAssets`] and empty `.mnu` slots (useful for tests or asset-only
    /// rendering).
    #[must_use]
    pub fn from_assets(assets: Option<&MafiaHudAssets>) -> Self {
        let white_1x1 = Arc::new(lhr_render::Texture {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
            repeat: [false, false],
        });
        let fallback_font_5x7 = Arc::new(bake_fallback_font_5x7_atlas());
        Self {
            gamemenu: None,
            optionsb: None,
            optionsa: None,
            optionsc1: None,
            optionsc2: None,
            optionsc3: None,
            waitforvid: None,
            setcontroltovid: None,
            loadgame: None,
            profileselect: None,
            profilecreate: None,
            profiledelete: None,
            carcyclopedia: None,
            freeride: None,
            white_1x1,
            fallback_font_5x7,
            menu_paper: assets
                .and_then(|a| a.menu_paper.as_ref())
                .and_then(bake_alpha_texture),
            menu_header: assets
                .and_then(|a| a.menu_header.as_ref())
                .and_then(bake_alpha_texture),
            int_hud: assets
                .and_then(|a| a.int_hud.as_ref())
                .and_then(bake_colorkey_texture),
            police_icons: assets
                .and_then(|a| a.police_icons.as_ref())
                .and_then(bake_alpha_texture),
            font_hud: assets
                .and_then(|a| a.font_hud.as_ref())
                .and_then(GpuBitmapFont::from_mafia_font),
            font_menu: assets
                .and_then(|a| a.font_menu.as_ref())
                .and_then(GpuBitmapFont::from_mafia_font),
            font_title: assets
                .and_then(|a| a.font_title.as_ref())
                .and_then(GpuBitmapFont::from_mafia_font),
        }
    }

    /// Best-effort load of all 13 retail `.mnu` definitions from `installation`,
    /// reusing pre-loaded [`MafiaHudAssets`] textures when provided.
    #[must_use]
    pub fn load_with_assets(installation: &Installation, assets: Option<&MafiaHudAssets>) -> Self {
        let mut catalog = Self::from_assets(assets);
        let version = installation
            .read_optional("tables/version.txt")
            .ok()
            .flatten();
        let lang_code = language_code_from_version(version.as_deref().unwrap_or_default());

        catalog.gamemenu = load_menu_def(installation, "gamemenu", lang_code);
        catalog.optionsb = load_menu_def(installation, "optionsb", lang_code);
        catalog.optionsa = load_menu_def(installation, "optionsa", lang_code);
        catalog.optionsc1 = load_menu_def(installation, "optionsc1", lang_code);
        catalog.optionsc2 = load_menu_def(installation, "optionsc2", lang_code);
        catalog.optionsc3 = load_menu_def(installation, "optionsc3", lang_code);
        catalog.waitforvid = load_menu_def(installation, "waitforvid", lang_code);
        catalog.setcontroltovid = load_menu_def(installation, "setcontroltovid", lang_code);
        catalog.loadgame = load_menu_def(installation, "loadgame", lang_code);
        catalog.profileselect = load_menu_def(installation, "profileselect", lang_code);
        catalog.profilecreate = load_menu_def(installation, "profilecreate", lang_code);
        catalog.profiledelete = load_menu_def(installation, "profiledelete", lang_code);
        catalog.carcyclopedia = load_menu_def(installation, "carcyclopedia", lang_code);
        catalog.freeride = load_menu_def(installation, "freeride", lang_code);
        catalog
    }

    /// Best-effort load of both [`MafiaHudAssets`] and all 13 retail `.mnu`
    /// definitions directly from `installation`.
    #[must_use]
    pub fn load(installation: &Installation) -> Self {
        let assets = MafiaHudAssets::load(installation);
        Self::load_with_assets(installation, Some(&assets))
    }

    /// Looks up a loaded [`MenuDefinition`] by stem name (e.g. `"loadgame"`).
    #[must_use]
    pub fn definition(&self, stem: &str) -> Option<&MenuDefinition> {
        match stem {
            "gamemenu" => self.gamemenu.as_ref(),
            "optionsb" => self.optionsb.as_ref(),
            "optionsa" => self.optionsa.as_ref(),
            "optionsc1" => self.optionsc1.as_ref(),
            "optionsc2" => self.optionsc2.as_ref(),
            "optionsc3" => self.optionsc3.as_ref(),
            "waitforvid" => self.waitforvid.as_ref(),
            "setcontroltovid" => self.setcontroltovid.as_ref(),
            "loadgame" => self.loadgame.as_ref(),
            "profileselect" => self.profileselect.as_ref(),
            "profilecreate" => self.profilecreate.as_ref(),
            "profiledelete" => self.profiledelete.as_ref(),
            "carcyclopedia" => self.carcyclopedia.as_ref(),
            "freeride" => self.freeride.as_ref(),
            _ => None,
        }
    }

    /// Number of retail `.mnu` definitions successfully loaded (`0..=13`).
    #[must_use]
    pub fn loaded_menu_count(&self) -> usize {
        [
            self.gamemenu.is_some(),
            self.optionsb.is_some(),
            self.optionsa.is_some(),
            self.optionsc1.is_some(),
            self.optionsc2.is_some(),
            self.optionsc3.is_some(),
            self.waitforvid.is_some(),
            self.setcontroltovid.is_some(),
            self.loadgame.is_some(),
            self.profileselect.is_some(),
            self.profilecreate.is_some(),
            self.profiledelete.is_some(),
            self.carcyclopedia.is_some(),
            self.freeride.is_some(),
        ]
        .into_iter()
        .filter(|&present| present)
        .count()
    }

    /// Preferred title font (`font2` -> `font1` -> `font0`).
    #[must_use]
    pub fn resolved_title_font(&self) -> Option<&GpuBitmapFont> {
        self.font_title
            .as_ref()
            .or(self.font_menu.as_ref())
            .or(self.font_hud.as_ref())
    }

    /// Preferred menu item font (`font1` -> `font0` -> `font2`).
    #[must_use]
    pub fn resolved_menu_font(&self) -> Option<&GpuBitmapFont> {
        self.font_menu
            .as_ref()
            .or(self.font_hud.as_ref())
            .or(self.font_title.as_ref())
    }

    /// Preferred compact HUD/table font (`font0` -> `font1` -> `font2`).
    #[must_use]
    pub fn resolved_hud_font(&self) -> Option<&GpuBitmapFont> {
        self.font_hud
            .as_ref()
            .or(self.font_menu.as_ref())
            .or(self.font_title.as_ref())
    }
}

fn load_menu_def(
    installation: &Installation,
    stem: &str,
    lang_code: u32,
) -> Option<MenuDefinition> {
    let candidates = MenuDefinition::menu_file_candidates(stem, lang_code)?;
    for path in candidates {
        if let Ok(Some(bytes)) = installation.read_optional(&path) {
            if let Ok(def) = parse_menu_definition(&bytes) {
                return Some(def);
            }
        }
    }
    None
}

// ============================================================================
// Decoupled Data-Transfer View Structs
// ============================================================================

/// View model for the in-game pause menu (`tables/menu/gamemenu.mnu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuPauseView {
    pub title: String,
    pub items: Vec<String>,
    pub disabled_indices: Vec<usize>,
    pub selected_index: usize,
    pub footer_hint: String,
}

impl MenuPauseView {
    /// Standard 7-item Czech Mafia pause menu view.
    #[must_use]
    pub fn czech_default(selected_index: usize) -> Self {
        let items = vec![
            "Pokračovat".to_string(),
            "Uložit hru".to_string(),
            "Načíst hru".to_string(),
            "Nastavení".to_string(),
            "Restartovat misi".to_string(),
            "Hlavní menu".to_string(),
            "Konec".to_string(),
        ];
        Self {
            title: "HRA POZASTAVENA".to_string(),
            selected_index: selected_index.min(items.len().saturating_sub(1)),
            items,
            disabled_indices: Vec::new(),
            footer_hint: "Šipky: Výběr  |  Enter: Potvrdit  |  Esc: Zpět".to_string(),
        }
    }
}

/// Widget style for a single row inside [`MenuOptionsView`].
#[derive(Clone, Debug, PartialEq)]
pub enum MenuOptionWidgetKind {
    /// Authentic `dils` horizontal slider bar (`value` clamped to `0.0..=1.0`)
    /// with optional formatted right-side readout (e.g. `"75 %"`).
    Slider { value: f32, value_label: String },
    /// Authentic `lesb`/`blsb` value cycler (e.g. `"< 1920x1080 >"`).
    Selector { value_label: String },
    /// Clickable `ttub` action button (e.g. `"Nastavení kláves..."`, `"Zpět"`).
    Action,
}

/// Single option row inside [`MenuOptionsView`].
#[derive(Clone, Debug, PartialEq)]
pub struct MenuOptionRowView {
    pub label: String,
    pub widget: MenuOptionWidgetKind,
    pub enabled: bool,
}

/// View model for the unified Options screen (`optionsa.mnu` / `optionsb.mnu`)
/// with optional layered Controls (`optionsc1.mnu`), Rebind (`waitforvid.mnu`),
/// and Conflict (`setcontroltovid.mnu`) modals.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuOptionsView {
    pub title: String,
    pub rows: Vec<MenuOptionRowView>,
    pub selected_index: usize,
    pub scroll_offset: usize,
    pub footer_hint: String,
    pub controls_submenu: Option<MenuControlsView>,
    pub rebind_prompt: Option<MenuRebindPromptView>,
    pub conflict_prompt: Option<MenuConflictPromptView>,
}

impl MenuOptionsView {
    /// Builds a rich retail-widget [`MenuOptionsView`] directly from [`GameOptions`].
    #[must_use]
    pub fn from_game_options(
        options: &GameOptions,
        selected_index: usize,
        include_controls_row: bool,
    ) -> Self {
        let music = sanitize_unit(options.music_volume);
        let sfx = sanitize_unit(options.sfx_volume);
        let draw_dist = if options.draw_distance_multiplier.is_finite() {
            options.draw_distance_multiplier.clamp(0.75, 1.5)
        } else {
            1.0
        };
        let draw_norm = ((draw_dist - 0.75) / 0.75).clamp(0.0, 1.0);
        let sens = if options.mouse_sensitivity.is_finite() {
            options.mouse_sensitivity.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let sens_norm = ((sens - 0.5) / 1.5).clamp(0.0, 1.0);

        let mut rows = vec![
            MenuOptionRowView {
                label: "Hlasitost hudby".to_string(),
                widget: MenuOptionWidgetKind::Slider {
                    value: music,
                    value_label: format!("{} %", (music * 100.0).round() as u32),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Hlasitost zvuků".to_string(),
                widget: MenuOptionWidgetKind::Slider {
                    value: sfx,
                    value_label: format!("{} %", (sfx * 100.0).round() as u32),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Jednotky rychlosti".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: if options.speedometer_mph {
                        "MPH".to_string()
                    } else {
                        "KM/H".to_string()
                    },
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Omezovač rychlosti (F5)".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label_upper(options.speed_limiter_default),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Efekty počasí a částic".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label_upper(options.rain_effects_enabled),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Vyhlazování (MSAA)".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: if options.msaa_samples == 4 {
                        "4x".to_string()
                    } else {
                        "VYPNUTO".to_string()
                    },
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Anizotropní filtrování".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: match options.anisotropy {
                        16 => "16x".to_string(),
                        4 => "4x".to_string(),
                        _ => "VYPNUTO".to_string(),
                    },
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Dohlednost".to_string(),
                widget: MenuOptionWidgetKind::Slider {
                    value: draw_norm,
                    value_label: format!("{} %", (draw_dist * 100.0).round() as u32),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Citlivost myši".to_string(),
                widget: MenuOptionWidgetKind::Slider {
                    value: sens_norm,
                    value_label: format!("{} %", (sens * 100.0).round() as u32),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Invertovat osu Y".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label(options.invert_mouse_y),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Převodovka".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: if options.manual_transmission {
                        "Manuální".to_string()
                    } else {
                        "Automatická".to_string()
                    },
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Sluneční stíny".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label(options.sun_shadows),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Odrazy vody/zrcadel".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label(options.planar_reflections),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Režim zobrazení".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: options.display_mode.label().to_string(),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Rozlišení".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: options.resolution_preset.label().to_string(),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "VSync".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label(options.vsync),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Rozložení kláves".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: options.key_bindings.preset_label().to_string(),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Zvuk".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label(options.audio_enabled),
                },
                enabled: true,
            },
            MenuOptionRowView {
                label: "Pozastavit na pozadí".to_string(),
                widget: MenuOptionWidgetKind::Selector {
                    value_label: bool_label(options.suspend_when_inactive),
                },
                enabled: true,
            },
        ];

        if include_controls_row {
            rows.push(MenuOptionRowView {
                label: "Nastavení kláves...".to_string(),
                widget: MenuOptionWidgetKind::Action,
                enabled: true,
            });
        }
        rows.push(MenuOptionRowView {
            label: "Zpět".to_string(),
            widget: MenuOptionWidgetKind::Action,
            enabled: true,
        });

        let selected = selected_index.min(rows.len().saturating_sub(1));
        Self {
            title: "NASTAVENÍ".to_string(),
            rows,
            selected_index: selected,
            scroll_offset: 0,
            footer_hint: "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět"
                .to_string(),
            controls_submenu: None,
            rebind_prompt: None,
            conflict_prompt: None,
        }
    }
}

/// Single keybinding table row inside [`MenuControlsView`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuControlBindingRow {
    pub action: BindableAction,
    pub action_label: String,
    pub key_token: String,
    pub key_display: String,
    pub context_label: String,
}

/// View model for the interactive 19-action Controls rebinding table
/// (`tables/menu/optionsc1.mnu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuControlsView {
    pub title: String,
    pub preset_label: String,
    /// `0 = Vše`, `1 = Pěšky`, `2 = Vozidlo` (cosmetic tab indicator).
    pub active_tab: usize,
    pub rows: Vec<MenuControlBindingRow>,
    pub selected_index: usize,
    /// Optional focused bottom action button (`0 = Výchozí`, `1 = Zpět`).
    pub selected_footer_button: Option<usize>,
    pub footer_hint: String,
}

impl MenuControlsView {
    /// Populates all 19 [`BindableAction::ALL`] rows from `bindings`.
    #[must_use]
    pub fn from_key_bindings(bindings: &KeyBindings, selected_index: usize) -> Self {
        let rows: Vec<MenuControlBindingRow> = BindableAction::ALL
            .iter()
            .map(|&action| {
                let token = bindings.key_for(action).to_string();
                let display = display_key_token(&token);
                MenuControlBindingRow {
                    action,
                    action_label: action.czech_label().to_string(),
                    key_token: token,
                    key_display: display,
                    context_label: action.context_group().czech_label().to_string(),
                }
            })
            .collect();
        Self {
            title: "NASTAVENÍ KLÁVES".to_string(),
            preset_label: bindings.preset_label().to_string(),
            active_tab: 0,
            selected_index: selected_index.min(rows.len().saturating_sub(1)),
            rows,
            selected_footer_button: None,
            footer_hint: "Enter: Změnit klávesu  |  R: Výchozí  |  Esc: Zpět".to_string(),
        }
    }
}

/// View model for the key/mouse capture modal (`tables/menu/waitforvid.mnu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRebindPromptView {
    pub title: String,
    pub prompt_text: String,
    pub action_label: String,
    pub current_key_label: String,
    pub cancel_hint: String,
}

impl MenuRebindPromptView {
    /// Creates a localized Czech rebind prompt for `action`.
    #[must_use]
    pub fn for_action(action: BindableAction, current_token: &str) -> Self {
        Self {
            title: "PŘIŘAZENÍ KLÁVESY".to_string(),
            prompt_text: "Stiskněte novou klávesu nebo tlačítko myši:".to_string(),
            action_label: action.czech_label().to_string(),
            current_key_label: display_key_token(current_token),
            cancel_hint: "[Esc] Zrušit".to_string(),
        }
    }
}

/// View model for the key-conflict confirmation modal
/// (`tables/menu/setcontroltovid.mnu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuConflictPromptView {
    pub title: String,
    pub key_label: String,
    pub conflicting_action_label: String,
    pub target_action_label: String,
    pub question_text: String,
    pub yes_label: String,
    pub no_label: String,
    pub confirm_selected: bool,
}

impl MenuConflictPromptView {
    /// Creates a localized Czech conflict prompt when `token` is already bound
    /// to `conflicting_action`.
    #[must_use]
    pub fn for_conflict(
        target_action: BindableAction,
        conflicting_action: BindableAction,
        token: &str,
        confirm_selected: bool,
    ) -> Self {
        Self {
            title: "KONFLIKT KLÁVESY".to_string(),
            key_label: display_key_token(token),
            conflicting_action_label: conflicting_action.czech_label().to_string(),
            target_action_label: target_action.czech_label().to_string(),
            question_text: "Prohodit přiřazení kláves?".to_string(),
            yes_label: "Ano".to_string(),
            no_label: "Ne".to_string(),
            confirm_selected,
        }
    }
}

/// Single save-slot entry in [`MenuLoadGameView`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuLoadGameSlotView {
    pub label: String,
    pub mission_name: String,
    pub occupied: bool,
    pub health_pct: Option<u32>,
    pub cash_usd: Option<i32>,
    pub timestamp_label: String,
    pub play_time_label: String,
}

/// View model for the Load Game screen (`tables/menu/loadgame.mnu`),
/// pairing the right-hand slot list (`dniw` id=2) with the bottom-left
/// metadata preview panel (`dniw` id=1001 after `pupu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuLoadGameView {
    pub title: String,
    pub profile_name: String,
    pub slots: Vec<MenuLoadGameSlotView>,
    pub include_back_row: bool,
    pub selected_index: usize,
    pub status_message: Option<String>,
    pub footer_hint: String,
}

/// Active child dialog opened over [`MenuProfileSelectView`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuProfileModalView {
    /// `profilecreate.mnu` create or rename modal with `tide` text input box.
    CreateOrRename {
        title: String,
        input_buffer: String,
        caret_visible: bool,
        confirm_label: String,
        cancel_label: String,
        selected_button: usize,
    },
    /// `profiledelete.mnu` confirmation dialog.
    ConfirmDelete {
        title: String,
        target_profile_name: String,
        prompt_text: String,
        confirm_selected: bool,
    },
}

/// View model for the Profile Selector (`profileselect.mnu` /
/// `profilecreate.mnu` / `profiledelete.mnu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuProfileSelectView {
    pub title: String,
    pub profiles: Vec<String>,
    pub active_profile_index: Option<usize>,
    pub selected_index: usize,
    pub include_create_row: bool,
    pub modal: Option<MenuProfileModalView>,
    pub status_message: Option<String>,
    pub footer_hint: String,
}

/// Single parsed technical specification row for the Carcyclopedia card
/// (e.g. `Hmotnost`, `Výkon`, `Max. rychlost`, `Motor`, `Zdvihový objem`, `Převodovka`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarcyclopediaSpecRow {
    pub label: String,
    pub value: String,
}

/// Structured Carcyclopedia technical specification rows separated from
/// free-form Czech narrative description lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CarcyclopediaParsedSpecs {
    pub specs: Vec<CarcyclopediaSpecRow>,
    pub narrative_lines: Vec<String>,
}

/// Interactive button IDs rendered in the Carcyclopedia parchment control grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarcyclopediaButton {
    PrevCar,
    NextCar,
    ToggleRotate,
    Back,
}

/// Viewport-pixel rectangles of the Carcyclopedia right-hand parchment card
/// and its 2x2 interactive button grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarcyclopediaButtonRects {
    pub plate: [f32; 4],
    pub prev: [f32; 4],
    pub next: [f32; 4],
    pub rotate: [f32; 4],
    pub back: [f32; 4],
    pub footer: [f32; 4],
}

/// Computes a clean font height that starts at `base_font_h` and scales down
/// proportionally whenever `measured_at_base` would exceed `avail_w`.
#[must_use]
pub fn compute_fitted_text_font_height(
    measured_at_base: f32,
    base_font_h: f32,
    avail_w: f32,
) -> f32 {
    if !base_font_h.is_finite() || base_font_h <= 0.0 {
        return 8.0;
    }
    if !measured_at_base.is_finite()
        || !avail_w.is_finite()
        || measured_at_base <= 0.0
        || avail_w <= 0.0
        || measured_at_base <= avail_w
    {
        return base_font_h;
    }
    (base_font_h * (avail_w / measured_at_base)).clamp(7.5_f32.min(base_font_h), base_font_h)
}

/// Polished 1930s aged-sepia parchment renderer for `00menu` (`mainmenu.mnu`).
///
/// Preserves the exact `mainmenu.mnu` window and item hit-test rectangles
/// (`800x600` design canvas) while tinting `papir3.tga` with warm aged-sepia
/// (`[0.95, 0.90, 0.80, 0.96]`), framing `"Hlavni menu:"` cleanly inside the
/// header bar, and padding/sizing menu labels so long Czech items such as
/// `"Auto encyklopedie"` never crowd the left or right parchment edges.
#[derive(Clone, Debug)]
pub struct MainMenuParchmentRenderer {
    definition: MenuDefinition,
    labels: Vec<String>,
    header: Option<lhr_assets::Texture>,
    paper: Option<lhr_assets::Texture>,
    font_menu: Option<MafiaBitmapFont>,
    font_title: Option<MafiaBitmapFont>,
}

impl MainMenuParchmentRenderer {
    /// Loads `tables/menu/mainmenu.mnu`, localized labels, and parchment/font
    /// assets from `installation`, reusing already-loaded [`MafiaHudAssets`]
    /// when supplied.
    #[must_use]
    pub fn load(installation: &Installation, assets: Option<&MafiaHudAssets>) -> Option<Self> {
        let mnu_bytes = installation.read("tables/menu/mainmenu.mnu").ok()?;
        let definition = parse_menu_definition(&mnu_bytes).ok()?;
        if definition
            .items
            .first()
            .is_none_or(|item| item.kind != *b"dniw")
        {
            return None;
        }
        let version = installation
            .read_optional("tables/version.txt")
            .ok()
            .flatten();
        let lang_code = language_code_from_version(version.as_deref().unwrap_or_default());
        let paths = crate::original_language::language_resource_paths(lang_code).ok()?;
        let text_bytes = installation.read(&paths.text_database).ok()?;
        let text_db = lhr_assets::parse_raw_text_db(&text_bytes).ok()?;
        let labels = definition
            .items
            .iter()
            .map(|item| {
                text_db
                    .get(item.text_id)
                    .map(|raw| {
                        lhr_assets::decode_windows1250(raw)
                            .unwrap_or_else(|_| String::from_utf8_lossy(raw).into_owned())
                    })
                    .unwrap_or_default()
            })
            .collect();

        let owned_assets;
        let resolved_assets = match assets {
            Some(existing) => existing,
            None => {
                owned_assets = MafiaHudAssets::load(installation);
                &owned_assets
            }
        };

        Some(Self {
            definition,
            labels,
            header: resolved_assets.menu_header.clone(),
            paper: resolved_assets.menu_paper.clone(),
            font_menu: resolved_assets.font_menu.clone(),
            font_title: resolved_assets.font_title.clone(),
        })
    }

    /// Constructs a synthetic renderer for deterministic unit testing.
    #[cfg(test)]
    fn from_parts(
        definition: MenuDefinition,
        labels: Vec<String>,
        header: Option<lhr_assets::Texture>,
        paper: Option<lhr_assets::Texture>,
        font_menu: Option<MafiaBitmapFont>,
        font_title: Option<MafiaBitmapFont>,
    ) -> Self {
        Self {
            definition,
            labels,
            header,
            paper,
            font_menu,
            font_title,
        }
    }

    fn is_item_enabled(id: u32, extreme_enabled: bool) -> bool {
        use crate::main_menu;
        matches!(
            id,
            main_menu::MAINMENU_ITEM_TUTORIAL
                | main_menu::MAINMENU_ITEM_NEW_GAME
                | main_menu::MAINMENU_ITEM_LOAD_GAME
                | main_menu::MAINMENU_ITEM_FREE_RIDE
                | main_menu::MAINMENU_ITEM_RACING
                | main_menu::MAINMENU_ITEM_CARCYCLOPEDIA
                | main_menu::MAINMENU_ITEM_OPTIONS
                | main_menu::MAINMENU_ITEM_CREDITS
                | main_menu::MAINMENU_ITEM_CHANGE_PROFILE
                | main_menu::MAINMENU_ITEM_QUIT
        ) || (extreme_enabled && id == main_menu::MAINMENU_ITEM_FREE_RIDE_EXTREME)
    }

    /// Renders the polished `800x600` RGBA8 parchment overlay texture for the
    /// currently highlighted `focus_id`.
    #[must_use]
    pub fn render(&self, focus_id: u32, extreme_enabled: bool) -> lhr_render::Texture {
        const W: u32 = 800;
        const H: u32 = 600;
        let mut rgba = vec![0u8; (W as usize) * (H as usize) * 4];
        let Some(root) = self.definition.items.first() else {
            return lhr_render::Texture {
                width: W,
                height: H,
                rgba,
                repeat: [false; 2],
            };
        };
        let [x, y, w, h] = root.rect;
        let header_h = MENU_WINDOW_TITLE_HEIGHT;

        // 1. Subtle exterior drop shadow along right and bottom edges (does not darken parchment).
        cpu_fill_rect(&mut rgba, W, H, [x + w, y + 6.0, 5.0, h], [0, 0, 0, 128]);
        cpu_fill_rect(
            &mut rgba,
            W,
            H,
            [x + 5.0, y + h, (w - 5.0).max(0.0), 6.0],
            [0, 0, 0, 128],
        );

        // 2. Warm aged-sepia parchment body (`papir3.tga` tinted by [0.95, 0.90, 0.80, 0.96]).
        let body_rect = [x, y + header_h - 1.0, w, (h - header_h + 1.0).max(1.0)];
        if let Some(ref paper) = self.paper {
            cpu_blit_tinted(&mut rgba, W, H, paper, body_rect, COL_PARCHMENT_PAPER_TINT);
        } else {
            cpu_fill_rect(&mut rgba, W, H, body_rect, [218, 198, 162, 245]);
        }

        // 3. Header bar (`papir5a.tga` with gentle warm tint).
        let header_rect = [x, y, w, header_h];
        if let Some(ref header) = self.header {
            cpu_blit_tinted(
                &mut rgba,
                W,
                H,
                header,
                header_rect,
                [0.98, 0.95, 0.89, 0.98],
            );
        } else {
            cpu_fill_rect(&mut rgba, W, H, header_rect, [92, 23, 18, 245]);
        }

        // 4. Double sepia Art Deco borders framing the parchment sheet.
        cpu_stroke_rect(&mut rgba, W, H, [x, y, w, h], 1.5, [96, 66, 36, 235]);
        if w > 12.0 && h > 12.0 {
            cpu_stroke_rect(
                &mut rgba,
                W,
                H,
                [x + 3.0, y + 3.0, w - 6.0, h - 6.0],
                1.0,
                [136, 98, 54, 175],
            );
        }

        // 5. Header text (`Hlavni menu:`) with comfortable horizontal padding & clean sizing.
        if let Some(title) = self
            .labels
            .first()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            let title_pad_x = 16.0_f32.min(w * 0.14);
            let avail_w = (w - 2.0 * title_pad_x).max(20.0);
            let base_h = 21.0_f32;
            if let Some(font) = self.font_title.as_ref().or(self.font_menu.as_ref()) {
                let measured_base = font.measure_width_px(title, base_h);
                let font_h = compute_fitted_text_font_height(measured_base, base_h, avail_w);
                let text_w = font.measure_width_px(title, font_h);
                let tx = x + title_pad_x + ((avail_w - text_w) * 0.5).max(0.0);
                let ty = y + (header_h - font_h) * 0.5 - font.metrics.baseline * font_h * 0.35;
                font.draw_text_rgba8(
                    &mut rgba,
                    W,
                    H,
                    tx,
                    ty,
                    font_h,
                    [252, 246, 234, 255],
                    true,
                    title,
                );
            }
        }

        // 6. Menu items with generous horizontal padding and shrink-to-fit font sizing.
        let item_font = self.font_menu.as_ref().or(self.font_title.as_ref());
        for (idx, item) in self.definition.items.iter().enumerate() {
            if item.kind != *b"ttub" {
                continue;
            }
            let Some(label) = self.labels.get(idx).map(|s| s.trim()) else {
                continue;
            };
            if label.is_empty() {
                continue;
            }
            let [rx, ry, rw, rh] = item.rect;
            let rect_x = x + rx;
            let rect_y = y + header_h + ry;
            let enabled = Self::is_item_enabled(item.id, extreme_enabled);
            let selected = enabled && item.id == focus_id;

            // Keep horizontal padding anchored to both the item rect and outer sheet edges.
            let sheet_left = x + 16.0;
            let sheet_right = x + w - 16.0;
            let pad_left = (rect_x + 12.0).max(sheet_left);
            let pad_right = (rect_x + rw - 12.0).min(sheet_right);
            let avail_w = (pad_right - pad_left).max(20.0);

            if selected {
                let hl_x = x + 8.0;
                let hl_w = (w - 16.0).max(16.0);
                let hl_y = rect_y + 1.0;
                let hl_h = (rh - 2.0).max(2.0);
                cpu_fill_rect(&mut rgba, W, H, [hl_x, hl_y, hl_w, hl_h], [144, 26, 20, 44]);
                cpu_fill_rect(&mut rgba, W, H, [hl_x, hl_y, 3.0, hl_h], [190, 0, 44, 232]);
            }

            let ink_color = if !enabled {
                [126, 116, 104, 255]
            } else if selected {
                [138, 15, 13, 255]
            } else {
                [20, 14, 10, 255]
            };

            if let Some(font) = item_font {
                let base_h = (rh * 0.78).clamp(11.0, 19.0);
                let measured_base = font.measure_width_px(label, base_h);
                let font_h = compute_fitted_text_font_height(measured_base, base_h, avail_w);
                let text_w = font.measure_width_px(label, font_h);
                let tx = pad_left + ((avail_w - text_w) * 0.5).max(0.0);
                let ty = rect_y + (rh - font_h) * 0.5 - font.metrics.baseline * font_h * 0.35;
                font.draw_text_rgba8(&mut rgba, W, H, tx, ty, font_h, ink_color, false, label);
                if selected {
                    let uw = text_w.min(avail_w);
                    let ux = pad_left + ((avail_w - uw) * 0.5).max(0.0);
                    cpu_fill_rect(
                        &mut rgba,
                        W,
                        H,
                        [ux, rect_y + rh - 3.0, uw, 1.5],
                        [160, 0, 0, 255],
                    );
                }
            }
        }

        lhr_render::Texture {
            width: W,
            height: H,
            rgba,
            repeat: [false; 2],
        }
    }
}

fn cpu_blend_pixel(canvas: &mut [u8], w: u32, x: usize, y: usize, src: [u8; 4]) {
    let idx = (y * (w as usize) + x) * 4;
    let alpha = u32::from(src[3]);
    if alpha == 0 {
        return;
    }
    let dst_a = u32::from(canvas[idx + 3]);
    let inv = 255 - alpha;
    let out_a = alpha + (dst_a * inv) / 255;
    if out_a == 0 {
        return;
    }
    for c in 0..3 {
        let s = u32::from(src[c]) * alpha;
        let d = u32::from(canvas[idx + c]) * dst_a * inv / 255;
        canvas[idx + c] = ((s + d) / out_a).min(255) as u8;
    }
    canvas[idx + 3] = out_a.min(255) as u8;
}

fn cpu_fill_rect(canvas: &mut [u8], w: u32, h: u32, rect: [f32; 4], color: [u8; 4]) {
    if !rect.iter().all(|v| v.is_finite()) || rect[2] <= 0.0 || rect[3] <= 0.0 {
        return;
    }
    let x0 = rect[0].max(0.0).floor() as usize;
    let y0 = rect[1].max(0.0).floor() as usize;
    let x1 = (rect[0] + rect[2]).ceil().clamp(0.0, w as f32) as usize;
    let y1 = (rect[1] + rect[3]).ceil().clamp(0.0, h as f32) as usize;
    for py in y0..y1 {
        for px in x0..x1 {
            cpu_blend_pixel(canvas, w, px, py, color);
        }
    }
}

fn cpu_stroke_rect(
    canvas: &mut [u8],
    w: u32,
    h: u32,
    rect: [f32; 4],
    thickness: f32,
    color: [u8; 4],
) {
    let [x, y, rw, rh] = rect;
    let t = thickness.max(1.0).min(rw * 0.5).min(rh * 0.5);
    cpu_fill_rect(canvas, w, h, [x, y, rw, t], color);
    cpu_fill_rect(canvas, w, h, [x, y + rh - t, rw, t], color);
    let inner_h = (rh - 2.0 * t).max(0.0);
    if inner_h > 0.0 {
        cpu_fill_rect(canvas, w, h, [x, y + t, t, inner_h], color);
        cpu_fill_rect(canvas, w, h, [x + rw - t, y + t, t, inner_h], color);
    }
}

fn cpu_blit_tinted(
    canvas: &mut [u8],
    w: u32,
    h: u32,
    src: &lhr_assets::Texture,
    rect: [f32; 4],
    tint: [f32; 4],
) {
    if src.width == 0
        || src.height == 0
        || !rect.iter().all(|v| v.is_finite())
        || rect[2] <= 0.0
        || rect[3] <= 0.0
        || src.rgba.len() < (src.width as usize) * (src.height as usize) * 4
    {
        return;
    }
    let x0 = rect[0].max(0.0).floor() as usize;
    let y0 = rect[1].max(0.0).floor() as usize;
    let x1 = (rect[0] + rect[2]).ceil().clamp(0.0, w as f32) as usize;
    let y1 = (rect[1] + rect[3]).ceil().clamp(0.0, h as f32) as usize;
    for py in y0..y1 {
        let v = ((py as f32 - rect[1]) / rect[3]).clamp(0.0, 1.0);
        let sy = (v * src.height as f32).clamp(0.0, src.height as f32 - 1.0) as usize;
        for px in x0..x1 {
            let u = ((px as f32 - rect[0]) / rect[2]).clamp(0.0, 1.0);
            let sx = (u * src.width as f32).clamp(0.0, src.width as f32 - 1.0) as usize;
            let off = (sy * (src.width as usize) + sx) * 4;
            let r = (f32::from(src.rgba[off]) * tint[0])
                .round()
                .clamp(0.0, 255.0) as u8;
            let g = (f32::from(src.rgba[off + 1]) * tint[1])
                .round()
                .clamp(0.0, 255.0) as u8;
            let b = (f32::from(src.rgba[off + 2]) * tint[2])
                .round()
                .clamp(0.0, 255.0) as u8;
            let a = (f32::from(src.rgba[off + 3]) * tint[3])
                .round()
                .clamp(0.0, 255.0) as u8;
            cpu_blend_pixel(canvas, w, px, py, [r, g, b, a]);
        }
    }
}

/// View model for the Carcyclopedia showroom specification plate
/// (`tables/menu/carcyclopedia.mnu`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuCarcyclopediaView {
    pub car_name: String,
    pub manufacturer_class: String,
    pub index_label: String,
    pub color_count: u32,
    pub description_lines: Vec<String>,
    pub auto_rotate: bool,
    pub footer_hint: String,
}

/// Single formatted credit record from `tables/credits.def`.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuCreditsLineView {
    pub credit_type: u32,
    pub y: f32,
    pub title: String,
    pub text: String,
    pub text2: String,
}

/// View model for the scrolling 1930s Credits screen (`tables/credits.def`).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuCreditsView {
    pub header: String,
    pub lines: Vec<MenuCreditsLineView>,
    pub scroll_y: f32,
    pub total_height: f32,
    pub footer_hint: String,
}

/// View model for the interactive Czech Freeride Setup modal
/// (`GM_FreeRide` / `tables/menu/freeride.mnu`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuFreerideSetupView<'a> {
    pub map_label: &'a str,
    pub car_label: &'a str,
    pub location_label: &'a str,
    pub traffic_pct: u8,
    pub pedestrians_pct: u8,
    pub police_pct: u8,
    pub selected_index: usize,
}

// ============================================================================
// Public GPU Batch Builders
// ============================================================================

/// Builds a batched GPU [`HudSpriteBatch`] for the in-game pause menu anchored
/// to retail `tables/menu/gamemenu.mnu` (`dniw` window + `papir5a`/`papir3`).
#[must_use]
pub fn build_pause_menu_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuPauseView,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MENU);

    let retail_root = find_window_rect(
        catalog.gamemenu.as_ref(),
        Some(1),
        [55.0, 60.0, 217.0, 190.0],
    );
    let item_count = view.items.len();
    let row_h_design = 28.0f32;
    let footer_h_design = 30.0f32;
    let pad_y_design = 14.0f32;
    let needed_h = MENU_WINDOW_TITLE_HEIGHT
        + pad_y_design * 2.0
        + (item_count.max(1) as f32) * row_h_design
        + footer_h_design;
    let win_w = retail_root[2].clamp(270.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_root[3].max(needed_h).min(MENU_DESIGN_HEIGHT - 40.0);
    let win_x = retail_root[0].clamp(20.0, (MENU_DESIGN_WIDTH - win_w - 20.0).max(20.0));
    let win_y = retail_root[1].clamp(20.0, (MENU_DESIGN_HEIGHT - win_h - 20.0).max(20.0));

    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = emit_menu_window(&mut batch, catalog, &xf, win, &view.title, true);

    let pad_x = 14.0 * xf.scale;
    let footer_h = (footer_h_design * xf.scale).min((win[3] - header_h) * 0.25);
    let footer_y = win[1] + win[3] - footer_h;
    let list_top = win[1] + header_h + 10.0 * xf.scale;
    let list_avail_h = (footer_y - list_top - 8.0 * xf.scale).max(12.0);
    let row_h = (row_h_design * xf.scale).min(list_avail_h / (item_count.max(1) as f32));
    let selected = view.selected_index.min(item_count.saturating_sub(1));
    let font_h = (row_h * 0.68).clamp(9.0, 22.0);

    for (idx, label) in view.items.iter().enumerate() {
        let ry = list_top + idx as f32 * row_h;
        if ry + row_h > footer_y + 1.0 {
            break;
        }
        let disabled = view.disabled_indices.contains(&idx);
        let is_selected = idx == selected && !disabled;
        let row_rect = [win[0] + pad_x, ry, (win[2] - 2.0 * pad_x).max(8.0), row_h];
        emit_selectable_row(
            &mut batch,
            catalog,
            &xf,
            row_rect,
            label,
            font_h,
            TextAlign::Center,
            is_selected,
            !disabled,
        );
    }

    // Bottom divider + footer hint.
    emit_divider_line(
        &mut batch,
        &xf,
        [
            win[0] + pad_x,
            footer_y,
            (win[2] - 2.0 * pad_x).max(4.0),
            0.0,
        ],
        false,
    );
    if !view.footer_hint.trim().is_empty() {
        let fh = (10.5 * xf.scale).clamp(7.5, 13.5);
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_hud_font(),
            &xf,
            [
                win[0] + pad_x,
                footer_y,
                (win[2] - 2.0 * pad_x).max(8.0),
                footer_h,
            ],
            &view.footer_hint,
            fh,
            TextAlign::Center,
            COL_INK_MUTED,
            false,
            xf.viewport_clip(),
        );
    }

    batch
}

/// Builds a batched GPU [`HudSpriteBatch`] for the unified Options menu
/// (`optionsa.mnu` / `optionsb.mnu`), optionally layered with the 19-action
/// Controls table (`optionsc1.mnu`), key capture modal (`waitforvid.mnu`),
/// and conflict confirmation modal (`setcontroltovid.mnu`).
#[must_use]
pub fn build_options_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuOptionsView,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MENU);

    if let Some(ref controls) = view.controls_submenu {
        emit_controls_table(&mut batch, catalog, &xf, controls);
    } else {
        emit_options_main_panel(&mut batch, catalog, &xf, view);
    }

    if let Some(ref rebind) = view.rebind_prompt {
        emit_rebind_prompt_modal(&mut batch, catalog, &xf, rebind);
    }
    if let Some(ref conflict) = view.conflict_prompt {
        emit_conflict_prompt_modal(&mut batch, catalog, &xf, conflict);
    }

    batch
}

/// Builds a standalone GPU [`HudSpriteBatch`] for the 19-action Controls
/// rebinding table (`optionsc1.mnu`), optionally overlaid with `waitforvid.mnu`
/// or `setcontroltovid.mnu`.
#[must_use]
pub fn build_controls_gpu_batch(
    catalog: &RetailMenuCatalog,
    controls: &MenuControlsView,
    rebind_prompt: Option<&MenuRebindPromptView>,
    conflict_prompt: Option<&MenuConflictPromptView>,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };
    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MENU);
    emit_controls_table(&mut batch, catalog, &xf, controls);
    if let Some(rebind) = rebind_prompt {
        emit_rebind_prompt_modal(&mut batch, catalog, &xf, rebind);
    }
    if let Some(conflict) = conflict_prompt {
        emit_conflict_prompt_modal(&mut batch, catalog, &xf, conflict);
    }
    batch
}

/// Builds a batched GPU [`HudSpriteBatch`] for the Load Game screen anchored
/// to retail `tables/menu/loadgame.mnu` (main right-hand scroll window +
/// bottom-left metadata preview panel after the `pupu` separator).
#[must_use]
pub fn build_load_game_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuLoadGameView,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MENU);

    // 1. Primary right-hand slot list panel (`loadgame.mnu` dniw id=2).
    let main_design = find_window_rect(
        catalog.loadgame.as_ref(),
        Some(2),
        [307.0, 40.0, 450.0, 519.0],
    );
    let main_win = xf.rect(main_design);
    let main_hdr_h = emit_menu_window_with_title_right_reserve(
        &mut batch,
        catalog,
        &xf,
        main_win,
        &view.title,
        false,
        main_win[2] * 0.44,
    );

    // Occupied counter badge in the header bar (`id=10` in retail loadgame.mnu).
    let occupied_count = view.slots.iter().filter(|s| s.occupied).count();
    let count_label = format!("Uloženo: {occupied_count}/{}", view.slots.len());
    let count_h = (12.0 * xf.scale).clamp(8.0, 16.0);
    let hdr_pad_x = (14.0 * xf.scale).max(4.0);
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_hud_font(),
        &xf,
        [
            main_win[0] + main_win[2] * 0.56,
            main_win[1],
            (main_win[2] * 0.44 - hdr_pad_x).max(8.0),
            main_hdr_h,
        ],
        &count_label,
        count_h,
        TextAlign::Right,
        COL_IVORY_BRIGHT,
        true,
        xf.viewport_clip(),
    );

    // Scroll region (`sniw` id=4 `[10, 17, 431, 422]` relative to client origin).
    let list_rel = find_child_rect(
        catalog.loadgame.as_ref(),
        4,
        *b"sniw",
        [10.0, 17.0, 431.0, 422.0],
    );
    let client_x = main_win[0];
    let client_y = main_win[1] + main_hdr_h;
    let list_x = client_x + list_rel[0] * xf.scale;
    let list_y = client_y + list_rel[1] * xf.scale;
    let max_list_w = (main_win[0] + main_win[2] - 10.0 * xf.scale - list_x).max(16.0);
    let list_w = (list_rel[2] * xf.scale).min(max_list_w);
    let footer_h = 34.0 * xf.scale;
    let max_list_h = (main_win[1] + main_win[3] - footer_h - list_y - 8.0 * xf.scale).max(20.0);
    let list_h = (list_rel[3] * xf.scale).min(max_list_h);

    let total_rows = view.slots.len() + usize::from(view.include_back_row);
    let row_h = (28.0 * xf.scale).max(12.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = view.selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);
    let scrollable = total_rows > visible_rows;
    let sb_w = if scrollable {
        MENU_SCROLLBAR_WIDTH * xf.scale
    } else {
        0.0
    };
    let row_w = (list_w - sb_w - 4.0 * xf.scale).max(12.0);
    let row_font_h = (14.0 * xf.scale).clamp(9.0, 18.0);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        if row_idx >= total_rows {
            break;
        }
        let ry = list_y + vis_idx as f32 * row_h;
        let is_selected = row_idx == selected;
        let row_rect = [list_x, ry, row_w, row_h];
        if let Some(slot) = view.slots.get(row_idx) {
            let text = if slot.occupied {
                if let Some(cash) = slot.cash_usd.filter(|&c| c > 0) {
                    format!("{}  |  ${cash}", slot.label)
                } else {
                    slot.label.clone()
                }
            } else {
                slot.label.clone()
            };
            emit_selectable_row(
                &mut batch,
                catalog,
                &xf,
                row_rect,
                &text,
                row_font_h,
                TextAlign::Left,
                is_selected,
                slot.occupied || is_selected,
            );
        } else {
            emit_selectable_row(
                &mut batch,
                catalog,
                &xf,
                row_rect,
                "Zpět",
                row_font_h,
                TextAlign::Center,
                is_selected,
                true,
            );
        }
    }

    if scrollable {
        emit_scrollbar(
            &mut batch,
            &xf,
            [list_x + row_w + 4.0 * xf.scale, list_y, sb_w, list_h],
            scroll_start,
            visible_rows,
            total_rows,
            true,
        );
    }

    // Bottom divider (`enil` id=1006) + status / footer hint (`txts` id=1010).
    let divider_y = main_win[1] + main_win[3] - footer_h;
    emit_divider_line(
        &mut batch,
        &xf,
        [
            main_win[0] + 10.0 * xf.scale,
            divider_y,
            main_win[2] - 20.0 * xf.scale,
            0.0,
        ],
        false,
    );
    let footer_text = match &view.status_message {
        Some(msg) if !msg.trim().is_empty() => format!("{msg}  |  {}", view.footer_hint),
        _ => view.footer_hint.clone(),
    };
    let footer_font_h = (11.0 * xf.scale).clamp(8.0, 14.0);
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_hud_font(),
        &xf,
        [
            main_win[0] + 12.0 * xf.scale,
            divider_y + 2.0 * xf.scale,
            (main_win[2] - 24.0 * xf.scale).max(8.0),
            (footer_h - 4.0 * xf.scale).max(8.0),
        ],
        &footer_text,
        footer_font_h,
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        xf.viewport_clip(),
    );

    // 2. Bottom-left metadata preview panel (`loadgame.mnu` dniw id=1001 after `pupu`).
    let preview_design =
        find_secondary_window_after_upup(catalog.loadgame.as_ref(), [40.0, 397.0, 217.0, 163.0]);
    let preview_win = xf.rect(preview_design);
    let prev_hdr_h = emit_menu_window(&mut batch, catalog, &xf, preview_win, "NÁHLED POZICE", true);

    let px = preview_win[0] + 10.0 * xf.scale;
    let pw = (preview_win[2] - 20.0 * xf.scale).max(8.0);
    let mut py = preview_win[1] + prev_hdr_h + 8.0 * xf.scale;
    let p_bottom = preview_win[1] + preview_win[3] - 8.0 * xf.scale;
    let meta_h = (12.0 * xf.scale).clamp(8.0, 15.0);
    let line_gap = (meta_h + 4.0 * xf.scale).max(10.0);

    if let Some(slot) = view.slots.get(selected) {
        if slot.occupied {
            let mission = if slot.mission_name.trim().is_empty() {
                slot.label.as_str()
            } else {
                slot.mission_name.as_str()
            };
            emit_gpu_text(
                &mut batch,
                catalog,
                catalog.resolved_menu_font(),
                &xf,
                [px, py, pw, line_gap],
                mission,
                meta_h,
                TextAlign::Left,
                COL_INK_CRIMSON,
                false,
                xf.viewport_clip(),
            );
            py += line_gap + 2.0 * xf.scale;

            if let Some(hp) = slot.health_pct {
                let hp_clamped = hp.min(100);
                let hp_frac = hp_clamped as f32 / 100.0;
                let hp_label = format!("Zdraví: {hp_clamped} %");
                if py + line_gap <= p_bottom {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_hud_font(),
                        &xf,
                        [px, py, pw, line_gap],
                        &hp_label,
                        meta_h * 0.92,
                        TextAlign::Left,
                        COL_INK_DARK,
                        false,
                        xf.viewport_clip(),
                    );
                    py += line_gap;
                }
                let bar_h = (7.0 * xf.scale).max(3.0);
                if py + bar_h <= p_bottom {
                    push_solid_clipped(
                        &mut batch,
                        [px, py, pw, bar_h],
                        COL_RECESS_DARK,
                        xf.viewport_clip(),
                    );
                    let fill_col = if hp_clamped > 35 {
                        COL_HEALTH_GREEN
                    } else {
                        COL_HEALTH_RED
                    };
                    push_solid_clipped(
                        &mut batch,
                        [
                            px + 1.0,
                            py + 1.0,
                            ((pw - 2.0) * hp_frac).max(0.0),
                            (bar_h - 2.0).max(1.0),
                        ],
                        fill_col,
                        xf.viewport_clip(),
                    );
                    stroke_rect_clipped(
                        &mut batch,
                        [px, py, pw, bar_h],
                        1.0,
                        COL_PARCHMENT_BORDER_OUTER,
                        xf.viewport_clip(),
                    );
                    py += bar_h + 6.0 * xf.scale;
                }
            }

            if !slot.timestamp_label.trim().is_empty() && py + line_gap <= p_bottom {
                emit_gpu_text(
                    &mut batch,
                    catalog,
                    catalog.resolved_hud_font(),
                    &xf,
                    [px, py, pw, line_gap],
                    &slot.timestamp_label,
                    meta_h * 0.9,
                    TextAlign::Left,
                    COL_INK_MUTED,
                    false,
                    xf.viewport_clip(),
                );
                py += line_gap;
            }
            if !slot.play_time_label.trim().is_empty() && py + line_gap <= p_bottom {
                emit_gpu_text(
                    &mut batch,
                    catalog,
                    catalog.resolved_hud_font(),
                    &xf,
                    [px, py, pw, line_gap],
                    &slot.play_time_label,
                    meta_h * 0.9,
                    TextAlign::Left,
                    COL_INK_MUTED,
                    false,
                    xf.viewport_clip(),
                );
            }
        } else {
            emit_gpu_text(
                &mut batch,
                catalog,
                catalog.resolved_menu_font(),
                &xf,
                [px, py, pw, (p_bottom - py).max(line_gap)],
                "Prázdná pozice",
                meta_h,
                TextAlign::Center,
                COL_INK_MUTED,
                false,
                xf.viewport_clip(),
            );
        }
    } else {
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_hud_font(),
            &xf,
            [px, py, pw, (p_bottom - py).max(line_gap)],
            &format!("Profil: {}", view.profile_name),
            meta_h,
            TextAlign::Center,
            COL_INK_MUTED,
            false,
            xf.viewport_clip(),
        );
    }

    batch
}

/// Builds a batched GPU [`HudSpriteBatch`] for the Profile Selector anchored
/// to retail `profileselect.mnu`, with optional layered `profilecreate.mnu`
/// (`tide` text edit + blinking caret) or `profiledelete.mnu` modals.
#[must_use]
pub fn build_profile_select_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuProfileSelectView,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MENU);

    let retail_win = find_window_rect(
        catalog.profileselect.as_ref(),
        Some(3),
        [285.0, 170.0, 230.0, 180.0],
    );
    let win_w = retail_win[2].clamp(380.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_win[3].clamp(340.0, MENU_DESIGN_HEIGHT - 40.0);
    let win_x = ((MENU_DESIGN_WIDTH - win_w) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - win_w - 20.0);
    let win_y = ((MENU_DESIGN_HEIGHT - win_h) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - win_h - 20.0);

    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = emit_menu_window(&mut batch, catalog, &xf, win, &view.title, true);

    let pad_x = 16.0 * xf.scale;
    let inner_w = (win[2] - 2.0 * pad_x).max(12.0);
    let footer_h = 34.0 * xf.scale;
    let footer_y = win[1] + win[3] - footer_h;

    // Active profile highlight box (`tcer` id=10 in retail profileselect.mnu).
    let active_box_h = 34.0 * xf.scale;
    let active_box_y = win[1] + header_h + 10.0 * xf.scale;
    let active_box = [win[0] + pad_x, active_box_y, inner_w, active_box_h];
    push_solid_clipped(&mut batch, active_box, COL_RECESS_LIGHT, xf.viewport_clip());
    stroke_rect_clipped(
        &mut batch,
        active_box,
        (1.2 * xf.scale).max(1.0),
        COL_PARCHMENT_BORDER_OUTER,
        xf.viewport_clip(),
    );
    let active_name = view
        .active_profile_index
        .and_then(|i| view.profiles.get(i))
        .map(String::as_str)
        .unwrap_or("—");
    let active_text_pad = (8.0 * xf.scale).max(3.0);
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_menu_font(),
        &xf,
        [
            active_box[0] + active_text_pad,
            active_box[1],
            (active_box[2] - 2.0 * active_text_pad).max(8.0),
            active_box[3],
        ],
        &format!("Aktivní profil: {active_name}"),
        (13.5 * xf.scale).clamp(9.0, 18.0),
        TextAlign::Center,
        COL_INK_CRIMSON,
        false,
        xf.viewport_clip(),
    );

    // Scrollable profile rows + optional "+ Nový profil..." row.
    let list_y = active_box_y + active_box_h + 10.0 * xf.scale;
    let list_h = (footer_y - list_y - 8.0 * xf.scale).max(16.0);
    let total_rows = view.profiles.len() + usize::from(view.include_create_row);
    let row_h = (26.0 * xf.scale).max(12.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = view.selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);
    let scrollable = total_rows > visible_rows;
    let sb_w = if scrollable {
        MENU_SCROLLBAR_WIDTH * xf.scale
    } else {
        0.0
    };
    let row_w = (inner_w - sb_w - if scrollable { 4.0 * xf.scale } else { 0.0 }).max(12.0);
    let row_font_h = (14.0 * xf.scale).clamp(9.0, 18.0);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        if row_idx >= total_rows {
            break;
        }
        let ry = list_y + vis_idx as f32 * row_h;
        let is_selected = row_idx == selected;
        let row_rect = [win[0] + pad_x, ry, row_w, row_h];
        if let Some(name) = view.profiles.get(row_idx) {
            let is_active = view.active_profile_index == Some(row_idx);
            let label = if is_active {
                format!("{name}  [AKTIVNÍ]")
            } else {
                name.clone()
            };
            emit_selectable_row(
                &mut batch,
                catalog,
                &xf,
                row_rect,
                &label,
                row_font_h,
                TextAlign::Left,
                is_selected,
                true,
            );
        } else {
            emit_selectable_row(
                &mut batch,
                catalog,
                &xf,
                row_rect,
                "+ Nový profil...",
                row_font_h,
                TextAlign::Center,
                is_selected,
                true,
            );
        }
    }

    if scrollable {
        emit_scrollbar(
            &mut batch,
            &xf,
            [
                win[0] + pad_x + row_w + 4.0 * xf.scale,
                list_y,
                sb_w,
                list_h,
            ],
            scroll_start,
            visible_rows,
            total_rows,
            true,
        );
    }

    // Bottom divider + status/footer hint.
    emit_divider_line(
        &mut batch,
        &xf,
        [win[0] + pad_x, footer_y, inner_w, 0.0],
        false,
    );
    let footer_text = match &view.status_message {
        Some(msg) if !msg.trim().is_empty() => msg.as_str(),
        _ => view.footer_hint.as_str(),
    };
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_hud_font(),
        &xf,
        [
            win[0] + pad_x,
            footer_y + 2.0 * xf.scale,
            inner_w,
            (footer_h - 4.0 * xf.scale).max(8.0),
        ],
        footer_text,
        (11.0 * xf.scale).clamp(8.0, 14.0),
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        xf.viewport_clip(),
    );

    // Optional child modal (`profilecreate.mnu` or `profiledelete.mnu`).
    if let Some(ref modal) = view.modal {
        emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MODAL);
        match modal {
            MenuProfileModalView::CreateOrRename {
                title,
                input_buffer,
                caret_visible,
                confirm_label,
                cancel_label,
                selected_button,
            } => {
                let modal_design = find_window_rect(
                    catalog.profilecreate.as_ref(),
                    Some(1),
                    [260.0, 220.0, 280.0, 160.0],
                );
                let mw = modal_design[2].max(320.0);
                let mh = modal_design[3].max(176.0);
                let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).max(20.0);
                let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).max(20.0);
                let mwin = xf.rect([mx, my, mw, mh]);
                let mhdr = emit_menu_window(&mut batch, catalog, &xf, mwin, title, true);

                // `tide` text edit widget (`id=11` in retail profilecreate.mnu).
                let edit_rel = find_child_rect(
                    catalog.profilecreate.as_ref(),
                    11,
                    *b"tide",
                    [15.0, 15.0, 250.0, 35.0],
                );
                let edit_w = (mwin[2] - 32.0 * xf.scale).max(24.0);
                let edit_h = (edit_rel[3] * xf.scale).clamp(20.0, 44.0);
                let edit_rect = [
                    mwin[0] + 16.0 * xf.scale,
                    mwin[1] + mhdr + 14.0 * xf.scale,
                    edit_w,
                    edit_h,
                ];
                emit_text_edit_box(
                    &mut batch,
                    catalog,
                    &xf,
                    edit_rect,
                    input_buffer,
                    *caret_visible,
                );

                // Confirm / Cancel buttons (`id=101`/`102` in profilecreate.mnu).
                let btn_y = edit_rect[1] + edit_rect[3] + 16.0 * xf.scale;
                let btn_h = (26.0 * xf.scale).max(12.0);
                let half_w = (edit_w * 0.5 - 6.0 * xf.scale).max(12.0);
                let btn_font_h = (13.5 * xf.scale).clamp(9.0, 18.0);
                emit_selectable_row(
                    &mut batch,
                    catalog,
                    &xf,
                    [edit_rect[0], btn_y, half_w, btn_h],
                    confirm_label,
                    btn_font_h,
                    TextAlign::Center,
                    *selected_button == 0,
                    true,
                );
                emit_selectable_row(
                    &mut batch,
                    catalog,
                    &xf,
                    [
                        edit_rect[0] + half_w + 12.0 * xf.scale,
                        btn_y,
                        half_w,
                        btn_h,
                    ],
                    cancel_label,
                    btn_font_h,
                    TextAlign::Center,
                    *selected_button != 0,
                    true,
                );
            }
            MenuProfileModalView::ConfirmDelete {
                title,
                target_profile_name,
                prompt_text,
                confirm_selected,
            } => {
                let modal_design = find_window_rect(
                    catalog.profiledelete.as_ref(),
                    Some(3),
                    [285.0, 170.0, 230.0, 180.0],
                );
                let mw = modal_design[2].max(320.0);
                let mh = modal_design[3].max(185.0);
                let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).max(20.0);
                let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).max(20.0);
                let mwin = xf.rect([mx, my, mw, mh]);
                let mhdr = emit_menu_window(&mut batch, catalog, &xf, mwin, title, true);
                let inner_x = mwin[0] + 16.0 * xf.scale;
                let inner_w = (mwin[2] - 32.0 * xf.scale).max(20.0);

                // `tcer` highlighted profile box (`id=10` in profiledelete.mnu).
                let name_box = [
                    inner_x,
                    mwin[1] + mhdr + 12.0 * xf.scale,
                    inner_w,
                    32.0 * xf.scale,
                ];
                push_solid_clipped(&mut batch, name_box, COL_CELL_ACTIVE_BG, xf.viewport_clip());
                stroke_rect_clipped(
                    &mut batch,
                    name_box,
                    (1.2 * xf.scale).max(1.0),
                    COL_CRIMSON,
                    xf.viewport_clip(),
                );
                let name_box_pad = (8.0 * xf.scale).max(3.0);
                emit_gpu_text(
                    &mut batch,
                    catalog,
                    catalog.resolved_menu_font(),
                    &xf,
                    [
                        name_box[0] + name_box_pad,
                        name_box[1],
                        (name_box[2] - 2.0 * name_box_pad).max(8.0),
                        name_box[3],
                    ],
                    target_profile_name,
                    (15.0 * xf.scale).clamp(10.0, 19.0),
                    TextAlign::Center,
                    COL_INK_CRIMSON,
                    false,
                    xf.viewport_clip(),
                );

                let msg_y = name_box[1] + name_box[3] + 8.0 * xf.scale;
                emit_gpu_text(
                    &mut batch,
                    catalog,
                    catalog.resolved_hud_font(),
                    &xf,
                    [inner_x, msg_y, inner_w, 22.0 * xf.scale],
                    prompt_text,
                    (12.0 * xf.scale).clamp(8.5, 15.0),
                    TextAlign::Center,
                    COL_INK_DARK,
                    false,
                    xf.viewport_clip(),
                );

                let btn_y = msg_y + 28.0 * xf.scale;
                let btn_h = (26.0 * xf.scale).max(12.0);
                let half_w = (inner_w * 0.5 - 6.0 * xf.scale).max(12.0);
                let btn_font_h = (13.5 * xf.scale).clamp(9.0, 18.0);
                emit_selectable_row(
                    &mut batch,
                    catalog,
                    &xf,
                    [inner_x, btn_y, half_w, btn_h],
                    "Ano (Smazat)",
                    btn_font_h,
                    TextAlign::Center,
                    *confirm_selected,
                    true,
                );
                emit_selectable_row(
                    &mut batch,
                    catalog,
                    &xf,
                    [inner_x + half_w + 12.0 * xf.scale, btn_y, half_w, btn_h],
                    "Ne (Zrušit)",
                    btn_font_h,
                    TextAlign::Center,
                    !*confirm_selected,
                    true,
                );
            }
        }
    }

    batch
}

/// Parses structured Mafia 1 Carcyclopedia technical specification rows
/// (`Hmotnost`, `Výkon`, `Max. rychlost`, `Motor`, `Zdvihový objem`,
/// `Převodovka`, etc.) from description text while preserving any remaining
fn split_inline_carcyclopedia_segments(text: &str) -> Vec<String> {
    const INLINE_SPEC_MARKERS: &[&str] = &[
        "Hmotnost:",
        "Váha:",
        "Výkon:",
        "Výkon motoru:",
        "Max. rychlost:",
        "Max.rychlost:",
        "Maximální rychlost:",
        "Rychlost:",
        "Motor:",
        "Typ motoru:",
        "Zdvihový objem:",
        "Objem motoru:",
        "Objem:",
        "Obsah:",
        "Převodovka:",
        "Počet rychlostí:",
        "Počet válců:",
        "Pohon:",
        "Náhon:",
        "Weight:",
        "Power:",
        "Max. speed:",
        "Top speed:",
        "Engine:",
        "Gearbox:",
        "Transmission:",
    ];
    let mut out = Vec::new();
    for raw_seg in text.split(['\n', '~']) {
        let s = raw_seg.trim();
        if s.is_empty() {
            continue;
        }
        let mut cuts = Vec::new();
        for marker in INLINE_SPEC_MARKERS {
            let mut search_from = 0usize;
            while let Some(rel) = s[search_from..].find(marker) {
                let idx = search_from + rel;
                if idx > 0 {
                    cuts.push(idx);
                }
                search_from = idx + marker.len();
            }
        }
        if cuts.is_empty() {
            out.push(s.to_string());
        } else {
            cuts.sort_unstable();
            cuts.dedup();
            let mut prev = 0usize;
            for cut in cuts {
                let part = s[prev..cut].trim();
                if !part.is_empty() {
                    out.push(part.to_string());
                }
                prev = cut;
            }
            let tail = s[prev..].trim();
            if !tail.is_empty() {
                out.push(tail.to_string());
            }
        }
    }
    out
}

/// Czech narrative sentences separately.
#[must_use]
pub fn parse_carcyclopedia_specs(lines: &[String]) -> CarcyclopediaParsedSpecs {
    let mut parsed = CarcyclopediaParsedSpecs::default();
    for raw_line in lines {
        for segment in split_inline_carcyclopedia_segments(raw_line) {
            let trimmed = segment.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((raw_key, raw_val)) = trimmed.split_once(':') {
                let key_trimmed = raw_key.trim();
                let val_trimmed = raw_val.trim();
                if !key_trimmed.is_empty() && !val_trimmed.is_empty() {
                    if let Some(canonical_label) = canonical_carcyclopedia_spec_label(key_trimmed) {
                        parsed.specs.push(CarcyclopediaSpecRow {
                            label: canonical_label.to_string(),
                            value: val_trimmed.to_string(),
                        });
                        continue;
                    }
                    if key_trimmed.chars().count() <= 22 && val_trimmed.chars().count() <= 48 {
                        parsed.specs.push(CarcyclopediaSpecRow {
                            label: key_trimmed.to_string(),
                            value: val_trimmed.to_string(),
                        });
                        continue;
                    }
                }
            }
            parsed.narrative_lines.push(trimmed.to_string());
        }
    }
    parsed
}

fn canonical_carcyclopedia_spec_label(raw_key: &str) -> Option<&'static str> {
    let folded = fold_ascii_lowercase(raw_key);
    let key = folded.trim().trim_end_matches('.');
    match key {
        "hmotnost" | "vaha" | "weight" => Some("Hmotnost"),
        "vykon" | "vykon motoru" | "power" | "engine power" => Some("Výkon"),
        "max rychlost" | "max. rychlost" | "maximalni rychlost" | "rychlost" | "max speed"
        | "top speed" => Some("Max. rychlost"),
        "motor" | "typ motoru" | "engine" => Some("Motor"),
        "zdvihovy objem" | "objem" | "objem motoru" | "obsah" | "displacement" | "capacity" => {
            Some("Zdvihový objem")
        }
        "prevodovka" | "pocet rychlosti" | "rychlosti" | "gearbox" | "transmission" => {
            Some("Převodovka")
        }
        _ => None,
    }
}

fn fold_ascii_lowercase(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            'á' | 'Á' | 'ä' | 'Ä' => 'a',
            'č' | 'Č' => 'c',
            'ď' | 'Ď' => 'd',
            'é' | 'É' | 'ě' | 'Ě' => 'e',
            'í' | 'Í' => 'i',
            'ň' | 'Ň' => 'n',
            'ó' | 'Ó' | 'ö' | 'Ö' => 'o',
            'ř' | 'Ř' => 'r',
            'š' | 'Š' => 's',
            'ť' | 'Ť' => 't',
            'ú' | 'Ú' | 'ů' | 'Ů' | 'ü' | 'Ü' => 'u',
            'ý' | 'Ý' => 'y',
            'ž' | 'Ž' => 'z',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}

struct CarcyclopediaCardLayout {
    plate: [f32; 4],
    inner_x: f32,
    inner_w: f32,
    name_h: f32,
    body_h: f32,
    spec_row_h: f32,
    line_step: f32,
    btn_area_y: f32,
    footer_y: f32,
    footer_h: f32,
    specs: Vec<CarcyclopediaSpecRow>,
    narrative_wrapped: Vec<String>,
    buttons: CarcyclopediaButtonRects,
}

fn build_carcyclopedia_spec_rows(
    view: &MenuCarcyclopediaView,
) -> (Vec<CarcyclopediaSpecRow>, Vec<String>) {
    let parsed = parse_carcyclopedia_specs(&view.description_lines);
    let mut specs = parsed.specs;
    if specs.is_empty() {
        let mut parts = view.manufacturer_class.split('|').map(str::trim);
        if let Some(mfg) = parts.next().filter(|s| !s.is_empty()) {
            specs.push(CarcyclopediaSpecRow {
                label: "Výrobce".to_string(),
                value: mfg.to_string(),
            });
        }
        if let Some(class_name) = parts.next().filter(|s| !s.is_empty()) {
            specs.push(CarcyclopediaSpecRow {
                label: "Kategorie".to_string(),
                value: class_name.to_string(),
            });
        }
        specs.push(CarcyclopediaSpecRow {
            label: "Barevné varianty".to_string(),
            value: format!("{}", view.color_count.max(1)),
        });
        specs.push(CarcyclopediaSpecRow {
            label: "Otáčení točny".to_string(),
            value: if view.auto_rotate {
                "Zapnuto".to_string()
            } else {
                "Pozastaveno".to_string()
            },
        });
    }
    (specs, parsed.narrative_lines)
}

fn compute_carcyclopedia_layout(
    view: &MenuCarcyclopediaView,
    xf: &DesignTransform,
) -> CarcyclopediaCardLayout {
    let max_plate_w = (xf.vp_w - 16.0).max(8.0);
    let plate_w = (xf.vp_w * 0.34).clamp(80.0_f32.min(max_plate_w), max_plate_w);
    let margin_x = (20.0 * xf.scale).min(xf.vp_w * 0.05);
    let margin_y = (22.0 * xf.scale).min(xf.vp_h * 0.05);
    let max_plate_h = (xf.vp_h - 2.0 * margin_y).max(40.0_f32.min(xf.vp_h));

    let pad_x = (14.0 * xf.scale).min(plate_w * 0.10).max(4.0);
    let inner_w = (plate_w - 2.0 * pad_x).max(8.0);

    let header_h_est = (MENU_WINDOW_TITLE_HEIGHT * xf.scale)
        .min(max_plate_h * 0.25)
        .max(12.0);
    let name_h = (19.0 * xf.scale).clamp(11.0, 24.0);
    let body_h = (12.5 * xf.scale).clamp(8.5, 16.0);
    let spec_row_h = (20.5 * xf.scale).clamp(12.0, 25.0);
    let line_step = (body_h + 4.5 * xf.scale).max(10.0);
    let btn_row_h = (26.0 * xf.scale).clamp(14.0, 32.0);
    let btn_gap_x = (8.0 * xf.scale).max(4.0);
    let btn_gap_y = (7.0 * xf.scale).max(4.0);
    let footer_pad_bottom = (9.0 * xf.scale).min(max_plate_h * 0.06).max(3.0);
    let footer_h = (24.0 * xf.scale).min(max_plate_h * 0.14).max(10.0);

    let (mut specs, narrative_lines) = build_carcyclopedia_spec_rows(view);
    if specs.len() > 6 {
        specs.truncate(6);
    }

    let avg_char_w = (body_h * 0.56).max(5.5);
    let max_chars = ((inner_w / avg_char_w).floor() as usize).max(10);
    let joined_narrative = narrative_lines
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let narrative_wrapped = if joined_narrative.is_empty() {
        Vec::new()
    } else {
        wrap_text_lines(&joined_narrative, max_chars, 6)
    };

    // Content-driven height so the parchment card fits its sections crisply
    // instead of leaving a 75% blank void on tall viewports.
    let top_identity_h = 10.0 * xf.scale
        + (name_h + 6.0 * xf.scale)
        + if view.manufacturer_class.trim().is_empty() {
            0.0
        } else {
            body_h + 5.0 * xf.scale
        }
        + (body_h + 8.0 * xf.scale)
        + 10.0 * xf.scale;
    let specs_box_h = if specs.is_empty() {
        0.0
    } else {
        (specs.len() as f32) * spec_row_h + 10.0 * xf.scale + 10.0 * xf.scale
    };
    let narrative_h = if narrative_wrapped.is_empty() {
        0.0
    } else {
        (narrative_wrapped.len() as f32) * line_step + 10.0 * xf.scale
    };
    let buttons_block_h = 10.0 * xf.scale + 2.0 * btn_row_h + btn_gap_y + 10.0 * xf.scale;
    let bottom_block_h = footer_h + footer_pad_bottom + 4.0 * xf.scale;

    let desired_h = header_h_est
        + top_identity_h
        + specs_box_h
        + narrative_h
        + buttons_block_h
        + bottom_block_h;
    let min_plate_h = (xf.vp_h * 0.46)
        .min(max_plate_h)
        .max(40.0_f32.min(max_plate_h));
    let cap_plate_h = (xf.vp_h * 0.78).min(max_plate_h).max(min_plate_h);
    let plate_h = desired_h.clamp(min_plate_h, cap_plate_h);
    let plate_x = (xf.vp_w - margin_x - plate_w).max(0.0);
    let plate_y = ((xf.vp_h - plate_h) * 0.5).max(margin_y.min((xf.vp_h - plate_h).max(0.0)));
    let plate = [plate_x, plate_y, plate_w, plate_h];
    let inner_x = plate_x + pad_x;

    let footer_y = plate_y + plate_h - footer_pad_bottom - footer_h;
    let btn_grid_h = 2.0 * btn_row_h + btn_gap_y;
    let btn_area_y = (footer_y - 10.0 * xf.scale - btn_grid_h).max(plate_y + header_h_est + 4.0);
    let half_btn_w = ((inner_w - btn_gap_x) * 0.5).max(12.0);
    let col2_x = inner_x + half_btn_w + btn_gap_x;
    let row2_y = btn_area_y + btn_row_h + btn_gap_y;

    let buttons = CarcyclopediaButtonRects {
        plate,
        prev: [inner_x, btn_area_y, half_btn_w, btn_row_h],
        next: [col2_x, btn_area_y, half_btn_w, btn_row_h],
        rotate: [inner_x, row2_y, half_btn_w, btn_row_h],
        back: [col2_x, row2_y, half_btn_w, btn_row_h],
        footer: [inner_x, footer_y, inner_w, footer_h],
    };

    CarcyclopediaCardLayout {
        plate,
        inner_x,
        inner_w,
        name_h,
        body_h,
        spec_row_h,
        line_step,
        btn_area_y,
        footer_y,
        footer_h,
        specs,
        narrative_wrapped,
        buttons,
    }
}

/// Computes viewport-pixel rectangles for the Carcyclopedia right-hand
/// parchment card and its 4 interactive buttons (`< Předchozí`, `Další >`,
/// `Otáčení (R)`, `Zpět (Esc)`).
#[must_use]
pub fn compute_carcyclopedia_button_rects(
    view: &MenuCarcyclopediaView,
    viewport: [u32; 2],
) -> Option<CarcyclopediaButtonRects> {
    let xf = DesignTransform::new(viewport)?;
    Some(compute_carcyclopedia_layout(view, &xf).buttons)
}

/// Hit-tests a physical viewport cursor coordinate against the 4 interactive
/// Carcyclopedia parchment buttons.
#[must_use]
pub fn hit_test_carcyclopedia_button(
    view: &MenuCarcyclopediaView,
    pos: [f32; 2],
    viewport: [u32; 2],
) -> Option<CarcyclopediaButton> {
    if !pos[0].is_finite() || !pos[1].is_finite() {
        return None;
    }
    let rects = compute_carcyclopedia_button_rects(view, viewport)?;
    let contains = |r: [f32; 4]| {
        pos[0] >= r[0] && pos[0] <= r[0] + r[2] && pos[1] >= r[1] && pos[1] <= r[1] + r[3]
    };
    if contains(rects.prev) {
        Some(CarcyclopediaButton::PrevCar)
    } else if contains(rects.next) {
        Some(CarcyclopediaButton::NextCar)
    } else if contains(rects.rotate) {
        Some(CarcyclopediaButton::ToggleRotate)
    } else if contains(rects.back) {
        Some(CarcyclopediaButton::Back)
    } else {
        None
    }
}

fn emit_carcyclopedia_button(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rect: [f32; 4],
    label: &str,
    active: bool,
) {
    let clip = xf.viewport_clip();
    let fill = if active {
        COL_CELL_ACTIVE_BG
    } else {
        COL_CELL_BG
    };
    let border = if active {
        COL_CRIMSON
    } else {
        COL_PARCHMENT_BORDER_OUTER
    };
    let text_col = if active {
        COL_INK_CRIMSON
    } else {
        COL_INK_DARK
    };
    push_solid_clipped(batch, rect, fill, clip);
    if active {
        push_solid_clipped(
            batch,
            [rect[0], rect[1], (3.0 * xf.scale).max(2.0), rect[3]],
            COL_CRIMSON,
            clip,
        );
    }
    stroke_rect_clipped(batch, rect, (1.15 * xf.scale).max(1.0), border, clip);
    let pad = (6.0 * xf.scale).max(3.0);
    let text_rect = [
        rect[0] + pad,
        rect[1],
        (rect[2] - 2.0 * pad).max(4.0),
        rect[3],
    ];
    let font_h = (rect[3] * 0.50).clamp(8.5, 14.5);
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_menu_font(),
        xf,
        text_rect,
        label,
        font_h,
        TextAlign::Center,
        text_col,
        false,
        clip,
    );
}

/// Builds a batched GPU [`HudSpriteBatch`] for the Carcyclopedia 1930s
/// parchment plate (`tables/menu/carcyclopedia.mnu`), positioned cleanly along
/// the right margin so the center 3D showroom turntable stays unobstructed.
#[must_use]
pub fn build_carcyclopedia_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuCarcyclopediaView,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    // Optional top-left retail nameplate (`txts` id=5 + `enil` id=6 before `pupu` in carcyclopedia.mnu).
    if let Some(def) = catalog.carcyclopedia.as_ref() {
        let title_rel = find_child_rect(Some(def), 5, *b"txts", [30.0, 30.0, 200.0, 30.0]);
        let div_rel = find_child_rect(Some(def), 6, *b"enil", [30.0, 65.0, 300.0, 0.0]);
        let badge_rect = xf.rect([
            title_rel[0],
            title_rel[1],
            title_rel[2].max(240.0),
            title_rel[3].max(28.0),
        ]);
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_title_font(),
            &xf,
            badge_rect,
            &view.car_name,
            (19.0 * xf.scale).clamp(11.0, 26.0),
            TextAlign::Left,
            COL_BRASS_HIGHLIGHT,
            true,
            xf.viewport_clip(),
        );
        emit_divider_line(&mut batch, &xf, xf.rect(div_rel), true);
    }

    let layout = compute_carcyclopedia_layout(view, &xf);
    let [plate_x, plate_y, plate_w, _plate_h] = layout.plate;
    let clip = xf.viewport_clip();

    let index_reserve = if view.index_label.trim().is_empty() {
        0.0
    } else {
        plate_w * 0.32
    };
    let header_h = emit_menu_window_with_title_right_reserve(
        &mut batch,
        catalog,
        &xf,
        layout.plate,
        "ENCYKLOPEDIE AUT",
        false,
        index_reserve,
    );

    // Index counter ("2 / 62") right-aligned inside header without touching title.
    if !view.index_label.trim().is_empty() {
        let hdr_pad = (14.0 * xf.scale).max(4.0);
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_menu_font(),
            &xf,
            [
                plate_x + plate_w * 0.68,
                plate_y,
                (plate_w * 0.32 - hdr_pad).max(8.0),
                header_h,
            ],
            &view.index_label,
            (13.0 * xf.scale).clamp(8.5, 17.0),
            TextAlign::Right,
            COL_IVORY_BRIGHT,
            true,
            clip,
        );
    }

    let inner_x = layout.inner_x;
    let inner_w = layout.inner_w;
    let content_bottom = (layout.btn_area_y - 8.0 * xf.scale).max(plate_y + header_h + 4.0);
    let mut cur_y = plate_y + header_h + 10.0 * xf.scale;

    // 1. Car name in crimson `font2`.
    if cur_y + layout.name_h <= content_bottom {
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_title_font(),
            &xf,
            [inner_x, cur_y, inner_w, layout.name_h + 4.0 * xf.scale],
            &view.car_name,
            layout.name_h,
            TextAlign::Left,
            COL_INK_CRIMSON,
            false,
            clip,
        );
        cur_y += layout.name_h + 6.0 * xf.scale;
    }

    // 2. Manufacturer & class.
    if !view.manufacturer_class.trim().is_empty() && cur_y + layout.body_h <= content_bottom {
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_menu_font(),
            &xf,
            [inner_x, cur_y, inner_w, layout.body_h + 3.0 * xf.scale],
            &view.manufacturer_class,
            layout.body_h,
            TextAlign::Left,
            COL_INK_MUTED,
            false,
            clip,
        );
        cur_y += layout.body_h + 5.0 * xf.scale;
    }

    // 3. Color count & turntable status metadata line.
    if cur_y + layout.body_h <= content_bottom {
        let meta = format!(
            "Barvy: {}   |   Otáčení: {}",
            view.color_count.max(1),
            if view.auto_rotate { "ZAP" } else { "VYP" }
        );
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_hud_font(),
            &xf,
            [inner_x, cur_y, inner_w, layout.body_h + 3.0 * xf.scale],
            &meta,
            layout.body_h,
            TextAlign::Left,
            COL_INK_DARK,
            false,
            clip,
        );
        cur_y += layout.body_h + 8.0 * xf.scale;
    }

    // 4. Decorative divider above structured technical specs.
    if cur_y + 4.0 <= content_bottom {
        emit_divider_line(&mut batch, &xf, [inner_x, cur_y, inner_w, 0.0], false);
        cur_y += 8.0 * xf.scale;
    }

    // 5. Structured key/value technical specification rows inside recessed parchment panel.
    if !layout.specs.is_empty() && cur_y + layout.spec_row_h <= content_bottom {
        let max_rows = (((content_bottom - cur_y - 8.0 * xf.scale).max(0.0)) / layout.spec_row_h)
            .floor() as usize;
        let visible_specs = layout.specs.len().min(max_rows);
        if visible_specs > 0 {
            let box_pad_y = 4.0 * xf.scale;
            let box_h = visible_specs as f32 * layout.spec_row_h + 2.0 * box_pad_y;
            let spec_box = [inner_x, cur_y, inner_w, box_h];
            push_solid_clipped(&mut batch, spec_box, COL_CELL_BG, clip);
            stroke_rect_clipped(
                &mut batch,
                spec_box,
                (1.0 * xf.scale).max(0.9),
                COL_PARCHMENT_BORDER_INNER,
                clip,
            );
            let label_w = inner_w * 0.44;
            let val_x = inner_x + label_w + 4.0 * xf.scale;
            let val_w = (inner_w - label_w - 10.0 * xf.scale).max(8.0);
            let spec_font_h = (layout.body_h * 0.94).clamp(8.0, 14.5);

            for (row_idx, spec) in layout.specs.iter().take(visible_specs).enumerate() {
                let ry = cur_y + box_pad_y + row_idx as f32 * layout.spec_row_h;
                if row_idx % 2 == 1 {
                    push_solid_clipped(
                        &mut batch,
                        [
                            inner_x + 2.0,
                            ry,
                            (inner_w - 4.0).max(2.0),
                            layout.spec_row_h,
                        ],
                        [0.86, 0.78, 0.64, 0.36],
                        clip,
                    );
                }
                emit_gpu_text(
                    &mut batch,
                    catalog,
                    catalog.resolved_hud_font(),
                    &xf,
                    [
                        inner_x + 6.0 * xf.scale,
                        ry,
                        (label_w - 8.0 * xf.scale).max(6.0),
                        layout.spec_row_h,
                    ],
                    &spec.label,
                    spec_font_h,
                    TextAlign::Left,
                    COL_INK_MUTED,
                    false,
                    clip,
                );
                emit_gpu_text(
                    &mut batch,
                    catalog,
                    catalog.resolved_menu_font(),
                    &xf,
                    [val_x, ry, val_w, layout.spec_row_h],
                    &spec.value,
                    spec_font_h,
                    TextAlign::Right,
                    COL_INK_DARK,
                    false,
                    clip,
                );
            }
            cur_y += box_h + 8.0 * xf.scale;
        }
    }

    // 6. Remaining Czech narrative lines cleanly clipped above the interactive button grid.
    if !layout.narrative_wrapped.is_empty() && cur_y + layout.body_h <= content_bottom {
        let desc_clip = [inner_x, cur_y, inner_x + inner_w, content_bottom];
        for line in &layout.narrative_wrapped {
            if cur_y + layout.body_h * 0.85 > content_bottom {
                break;
            }
            emit_gpu_text(
                &mut batch,
                catalog,
                catalog.resolved_menu_font(),
                &xf,
                [inner_x, cur_y, inner_w, layout.line_step],
                line,
                layout.body_h,
                TextAlign::Left,
                COL_INK_DARK,
                false,
                desc_clip,
            );
            cur_y += layout.line_step;
        }
    }

    // 7. Interactive 2x2 parchment button grid above the footer.
    let buttons_top_div = layout.btn_area_y - 5.0 * xf.scale;
    if buttons_top_div > plate_y + header_h + 4.0 {
        emit_divider_line(
            &mut batch,
            &xf,
            [inner_x, buttons_top_div, inner_w, 0.0],
            false,
        );
    }
    emit_carcyclopedia_button(
        &mut batch,
        catalog,
        &xf,
        layout.buttons.prev,
        "< Předchozí",
        false,
    );
    emit_carcyclopedia_button(
        &mut batch,
        catalog,
        &xf,
        layout.buttons.next,
        "Další >",
        false,
    );
    emit_carcyclopedia_button(
        &mut batch,
        catalog,
        &xf,
        layout.buttons.rotate,
        "Otáčení (R)",
        view.auto_rotate,
    );
    emit_carcyclopedia_button(
        &mut batch,
        catalog,
        &xf,
        layout.buttons.back,
        "Zpět (Esc)",
        false,
    );

    // 8. Footer divider & comfortably padded showroom control hint (shrink-to-fit, zero clipping).
    emit_divider_line(
        &mut batch,
        &xf,
        [inner_x, layout.footer_y - 3.0 * xf.scale, inner_w, 0.0],
        false,
    );
    let hint = if view.footer_hint.trim().is_empty() {
        "Šipky: Vůz  |  Kolečko: Zoom  |  R: Otáčení  |  Esc: Zpět"
    } else {
        view.footer_hint.as_str()
    };
    let footer_pad_x = (4.0 * xf.scale).min(inner_w * 0.10);
    let footer_font_h = (10.5 * xf.scale).clamp(7.5, 13.0);
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_hud_font(),
        &xf,
        [
            inner_x + footer_pad_x,
            layout.footer_y,
            (inner_w - 2.0 * footer_pad_x).max(8.0),
            layout.footer_h.max(8.0),
        ],
        hint,
        footer_font_h,
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        clip,
    );

    batch
}

/// Builds a batched GPU [`HudSpriteBatch`] for the scrolling 1930s Mafia
/// Credits screen (`tables/credits.def`) with strict viewport clipping inside
/// the body band over dark cinema scrim + `papir3.tga`.
#[must_use]
pub fn build_credits_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuCreditsView,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    // 1. Noir fullscreen scrim + centered frame with subtle `papir3.tga` wash.
    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_CREDITS);

    let pad_x = (xf.vp_w * 0.07).clamp(4.0, 68.0);
    let pad_y = (xf.vp_h * 0.05).clamp(4.0, 44.0);
    let px = pad_x;
    let py = pad_y;
    let pw = (xf.vp_w - 2.0 * pad_x).max(16.0);
    let ph = (xf.vp_h - 2.0 * pad_y).max(16.0);
    let header_h = (44.0 * xf.scale).min(ph * 0.22).max(12.0);
    let footer_h = (32.0 * xf.scale).min(ph * 0.18).max(10.0);
    let vp_clip = xf.viewport_clip();

    push_solid_clipped(&mut batch, [px, py, pw, ph], COL_NOIR_FRAME, vp_clip);
    if let Some(ref paper) = catalog.menu_paper {
        push_textured_clipped(
            &mut batch,
            [px, py, pw, ph],
            [0.0, 0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0, 0.22],
            Arc::clone(paper),
            HudFilterMode::Linear,
            vp_clip,
        );
    }
    if let Some(ref header) = catalog.menu_header {
        push_textured_clipped(
            &mut batch,
            [px, py, pw, header_h],
            [0.0, 0.0, 1.0, 1.0],
            [0.72, 0.56, 0.48, 0.92],
            Arc::clone(header),
            HudFilterMode::Linear,
            vp_clip,
        );
    } else {
        push_solid_clipped(
            &mut batch,
            [px, py, pw, header_h],
            COL_PARCHMENT_HEADER_BG,
            vp_clip,
        );
    }

    // Double antique-gold Art Deco borders.
    let outer_t = (2.0 * xf.scale).clamp(1.0, 3.0);
    stroke_rect_clipped(
        &mut batch,
        [px, py, pw, ph],
        outer_t,
        COL_BRASS_HIGHLIGHT,
        vp_clip,
    );
    if pw > 18.0 && ph > 18.0 {
        let inset = outer_t + (3.0 * xf.scale).max(1.5);
        stroke_rect_clipped(
            &mut batch,
            [
                px + inset,
                py + inset,
                (pw - 2.0 * inset).max(1.0),
                (ph - 2.0 * inset).max(1.0),
            ],
            (1.0 * xf.scale).max(0.8),
            COL_BRASS_OUTER,
            vp_clip,
        );
    }

    let body_top = py + header_h + (4.0 * xf.scale).max(2.0);
    let footer_y = py + ph - footer_h;
    let body_bottom = (footer_y - (4.0 * xf.scale).max(2.0)).max(body_top);
    push_solid_clipped(
        &mut batch,
        [
            px + outer_t,
            py + header_h,
            (pw - 2.0 * outer_t).max(1.0),
            (1.4 * xf.scale).max(1.0),
        ],
        COL_BRASS_OUTER,
        vp_clip,
    );
    push_solid_clipped(
        &mut batch,
        [
            px + outer_t,
            footer_y,
            (pw - 2.0 * outer_t).max(1.0),
            (1.0 * xf.scale).max(1.0),
        ],
        COL_BRASS_SHADOW,
        vp_clip,
    );

    // 2. Header title.
    let header_font_h = (20.0 * xf.scale).clamp(11.0, 26.0);
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_title_font(),
        &xf,
        [
            px + 12.0 * xf.scale,
            py,
            (pw - 24.0 * xf.scale).max(8.0),
            header_h,
        ],
        &view.header,
        header_font_h,
        TextAlign::Center,
        COL_BRASS_HIGHLIGHT,
        true,
        vp_clip,
    );

    // 3. Scrolling `tables/credits.def` lines strictly clipped to `body_clip`.
    let scroll_y = if view.scroll_y.is_finite() {
        view.scroll_y.max(0.0)
    } else {
        0.0
    };
    let body_h = (body_bottom - body_top).max(1.0);
    let y_scale = body_h / MENU_DESIGN_HEIGHT;
    let heading_h = (17.5 * xf.scale).clamp(10.0, 22.0);
    let body_font_h = (13.5 * xf.scale).clamp(8.5, 17.0);
    let body_clip = [
        px + 8.0 * xf.scale,
        body_top,
        px + pw - 8.0 * xf.scale,
        body_bottom,
    ];
    let half_w = (pw * 0.5 - 18.0 * xf.scale).max(12.0);
    let center_x = px + pw * 0.5;
    let col_gap = 10.0 * xf.scale;

    for line in &view.lines {
        if !line.y.is_finite() {
            continue;
        }
        let screen_y = body_top + (line.y - scroll_y) * y_scale;
        let line_box_h = (body_font_h * 1.45).max(14.0);
        if screen_y + line_box_h * 2.0 < body_top || screen_y > body_bottom {
            continue;
        }
        match line.credit_type {
            CREDIT_HEADING | CREDIT_HEADING_LINE => {
                let text = if !line.title.trim().is_empty() {
                    line.title.as_str()
                } else {
                    line.text.as_str()
                };
                if !text.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_title_font(),
                        &xf,
                        [
                            body_clip[0],
                            screen_y,
                            (body_clip[2] - body_clip[0]).max(8.0),
                            heading_h * 1.3,
                        ],
                        text,
                        heading_h,
                        TextAlign::Center,
                        COL_BRASS_HIGHLIGHT,
                        true,
                        body_clip,
                    );
                }
            }
            CREDIT_TITLE_NAME => {
                if !line.title.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_title_font(),
                        &xf,
                        [
                            body_clip[0],
                            screen_y,
                            (body_clip[2] - body_clip[0]).max(8.0),
                            heading_h * 1.3,
                        ],
                        &line.title,
                        heading_h,
                        TextAlign::Center,
                        COL_BRASS_HIGHLIGHT,
                        true,
                        body_clip,
                    );
                }
                let name_y = screen_y + (24.0 * y_scale).max(body_font_h * 1.05);
                if !line.text.trim().is_empty() && name_y < body_bottom {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [
                            body_clip[0],
                            name_y,
                            (body_clip[2] - body_clip[0]).max(8.0),
                            line_box_h,
                        ],
                        &line.text,
                        body_font_h,
                        TextAlign::Center,
                        COL_IVORY_BRIGHT,
                        true,
                        body_clip,
                    );
                }
            }
            CREDIT_TITLE_BESIDE => {
                if !line.title.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [px + 8.0 * xf.scale, screen_y, half_w, line_box_h],
                        &line.title,
                        body_font_h,
                        TextAlign::Right,
                        COL_BRASS_OUTER,
                        true,
                        body_clip,
                    );
                }
                if !line.text.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [center_x + col_gap, screen_y, half_w, line_box_h],
                        &line.text,
                        body_font_h,
                        TextAlign::Left,
                        COL_IVORY,
                        true,
                        body_clip,
                    );
                }
            }
            CREDIT_TWO_NAMES => {
                if !line.text.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [px + 8.0 * xf.scale, screen_y, half_w, line_box_h],
                        &line.text,
                        body_font_h,
                        TextAlign::Center,
                        COL_IVORY,
                        true,
                        body_clip,
                    );
                }
                if !line.text2.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [center_x + col_gap, screen_y, half_w, line_box_h],
                        &line.text2,
                        body_font_h,
                        TextAlign::Center,
                        COL_IVORY,
                        true,
                        body_clip,
                    );
                }
            }
            CREDIT_TITLE => {
                if !line.title.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_title_font(),
                        &xf,
                        [
                            body_clip[0],
                            screen_y,
                            (body_clip[2] - body_clip[0]).max(8.0),
                            line_box_h,
                        ],
                        &line.title,
                        body_font_h,
                        TextAlign::Center,
                        COL_BRASS_HIGHLIGHT,
                        true,
                        body_clip,
                    );
                }
            }
            CREDIT_NAME => {
                if !line.text.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [
                            body_clip[0],
                            screen_y,
                            (body_clip[2] - body_clip[0]).max(8.0),
                            line_box_h,
                        ],
                        &line.text,
                        body_font_h,
                        TextAlign::Center,
                        COL_IVORY,
                        true,
                        body_clip,
                    );
                }
            }
            _ => {
                if !line.text.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [px + 8.0 * xf.scale, screen_y, half_w, line_box_h],
                        &line.text,
                        body_font_h,
                        TextAlign::Right,
                        COL_CREAM_MUTED,
                        true,
                        body_clip,
                    );
                }
                if !line.text2.trim().is_empty() {
                    emit_gpu_text(
                        &mut batch,
                        catalog,
                        catalog.resolved_menu_font(),
                        &xf,
                        [center_x + col_gap, screen_y, half_w, line_box_h],
                        &line.text2,
                        body_font_h,
                        TextAlign::Left,
                        COL_IVORY,
                        true,
                        body_clip,
                    );
                }
            }
        }
    }

    // 4. Footer hint.
    if !view.footer_hint.trim().is_empty() {
        let footer_font_h = (11.0 * xf.scale).clamp(8.0, 14.0);
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_hud_font(),
            &xf,
            [
                px + 12.0 * xf.scale,
                footer_y + 2.0 * xf.scale,
                (pw - 24.0 * xf.scale).max(8.0),
                (footer_h - 4.0 * xf.scale).max(8.0),
            ],
            &view.footer_hint,
            footer_font_h,
            TextAlign::Center,
            COL_CREAM_MUTED,
            true,
            vp_clip,
        );
    }

    batch
}

/// Builds a batched GPU [`HudSpriteBatch`] for the interactive Czech Freeride
/// Setup modal (`GM_FreeRide` / `freeride.mnu`), with 6 adjustable rows
/// (`Mapa`, `Auto`, `Lokace`, `Provoz`, `Chodci`, `Policie`) and 2 action rows
/// (`Spustit Volnou jízdu`, `Zpět`).
#[must_use]
pub fn build_freeride_setup_gpu_batch(
    catalog: &RetailMenuCatalog,
    view: &MenuFreerideSetupView<'_>,
    viewport: [u32; 2],
) -> HudSpriteBatch {
    let mut batch = HudSpriteBatch::new();
    let Some(xf) = DesignTransform::new(viewport) else {
        return batch;
    };

    emit_fullscreen_scrim(&mut batch, &xf, COL_SCRIM_MENU);

    let retail_win = find_window_rect(
        catalog.freeride.as_ref(),
        Some(1),
        [170.0, 80.0, 460.0, 440.0],
    );
    let win_w = retail_win[2].clamp(460.0, MENU_DESIGN_WIDTH - 40.0);
    let win_h = retail_win[3].clamp(380.0, MENU_DESIGN_HEIGHT - 40.0);
    let win_x = ((MENU_DESIGN_WIDTH - win_w) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - win_w - 20.0);
    let win_y = ((MENU_DESIGN_HEIGHT - win_h) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - win_h - 20.0);

    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = emit_menu_window(
        &mut batch,
        catalog,
        &xf,
        win,
        "VOLNÁ JÍZDA — NASTAVENÍ",
        true,
    );

    let pad_x = 18.0 * xf.scale;
    let footer_h = 34.0 * xf.scale;
    let footer_y = win[1] + win[3] - footer_h;
    let list_y = win[1] + header_h + 14.0 * xf.scale;
    let list_avail_h = (footer_y - list_y - 12.0 * xf.scale).max(24.0);
    let action_gap = 12.0 * xf.scale;
    let row_h = (34.0 * xf.scale).min(((list_avail_h - action_gap).max(16.0)) / 8.0);
    let row_x = win[0] + pad_x;
    let row_w = (win[2] - 2.0 * pad_x).max(24.0);
    let selected = view.selected_index.min(7);
    let font_h = (13.5 * xf.scale).clamp(8.5, 17.0);

    // Rows 0..=2: Czech selector rows (Mapa, Auto, Lokace).
    let selector_rows = [
        (0usize, "Mapa", view.map_label),
        (1usize, "Auto", view.car_label),
        (2usize, "Lokace", view.location_label),
    ];
    for (idx, label, value) in selector_rows {
        let ry = list_y + (idx as f32) * row_h;
        let is_selected = idx == selected;
        if is_selected {
            push_solid_clipped(
                &mut batch,
                [row_x, ry + 1.0, row_w, (row_h - 2.0).max(2.0)],
                COL_CRIMSON_SELECT_FILL,
                xf.viewport_clip(),
            );
            push_solid_clipped(
                &mut batch,
                [
                    row_x,
                    ry + 1.0,
                    (3.0 * xf.scale).max(2.0),
                    (row_h - 2.0).max(2.0),
                ],
                COL_CRIMSON,
                xf.viewport_clip(),
            );
        }
        let label_w = row_w * 0.42;
        let text_col = row_text_color(is_selected, true);
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_menu_font(),
            &xf,
            [
                row_x + 8.0 * xf.scale,
                ry,
                (label_w - 10.0 * xf.scale).max(8.0),
                row_h,
            ],
            label,
            font_h,
            TextAlign::Left,
            text_col,
            false,
            xf.viewport_clip(),
        );
        let sel_text = if is_selected {
            format!("< {value} >")
        } else {
            value.to_string()
        };
        let val_x = row_x + label_w + 4.0 * xf.scale;
        let val_w = (row_w - label_w - 10.0 * xf.scale).max(16.0);
        let measured = emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_menu_font(),
            &xf,
            [val_x, ry, val_w, row_h],
            &sel_text,
            font_h,
            TextAlign::Right,
            if is_selected {
                COL_INK_CRIMSON
            } else {
                text_col
            },
            false,
            xf.viewport_clip(),
        );
        if is_selected && measured > 0.0 {
            let uw = measured.min(val_w);
            emit_underline(
                &mut batch,
                &xf,
                val_x + val_w - uw,
                ry + row_h - 2.5 * xf.scale,
                uw,
            );
        }
    }

    // Rows 3..=5: Density sliders (Provoz, Chodci, Policie).
    let slider_rows = [
        (3usize, "Provoz", view.traffic_pct.min(100)),
        (4usize, "Chodci", view.pedestrians_pct.min(100)),
        (5usize, "Policie", view.police_pct.min(100)),
    ];
    for (idx, label, pct) in slider_rows {
        let ry = list_y + (idx as f32) * row_h;
        let is_selected = idx == selected;
        if is_selected {
            push_solid_clipped(
                &mut batch,
                [row_x, ry + 1.0, row_w, (row_h - 2.0).max(2.0)],
                COL_CRIMSON_SELECT_FILL,
                xf.viewport_clip(),
            );
            push_solid_clipped(
                &mut batch,
                [
                    row_x,
                    ry + 1.0,
                    (3.0 * xf.scale).max(2.0),
                    (row_h - 2.0).max(2.0),
                ],
                COL_CRIMSON,
                xf.viewport_clip(),
            );
        }
        let label_w = row_w * 0.42;
        let text_col = row_text_color(is_selected, true);
        let measured = emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_menu_font(),
            &xf,
            [
                row_x + 8.0 * xf.scale,
                ry,
                (label_w - 10.0 * xf.scale).max(8.0),
                row_h,
            ],
            label,
            font_h,
            TextAlign::Left,
            text_col,
            false,
            xf.viewport_clip(),
        );
        if is_selected && measured > 0.0 {
            emit_underline(
                &mut batch,
                &xf,
                row_x + 8.0 * xf.scale,
                ry + row_h - 2.5 * xf.scale,
                measured.min(label_w - 10.0 * xf.scale),
            );
        }
        let val_w = 54.0 * xf.scale;
        let slider_x = row_x + label_w + 4.0 * xf.scale;
        let slider_w = (row_w - label_w - val_w - 12.0 * xf.scale).max(28.0);
        let slider_h = (row_h * 0.56).clamp(9.0, 18.0);
        let slider_y = ry + (row_h - slider_h) * 0.5;
        emit_slider_widget(
            &mut batch,
            &xf,
            [slider_x, slider_y, slider_w, slider_h],
            f32::from(pct) / 100.0,
            is_selected,
            true,
        );
        emit_gpu_text(
            &mut batch,
            catalog,
            catalog.resolved_hud_font(),
            &xf,
            [slider_x + slider_w + 4.0 * xf.scale, ry, val_w, row_h],
            &format!("{pct} %"),
            font_h * 0.92,
            TextAlign::Right,
            text_col,
            false,
            xf.viewport_clip(),
        );
    }

    // Subtle divider separating settings from Launch / Back action buttons.
    emit_divider_line(
        &mut batch,
        &xf,
        [row_x, list_y + 6.0 * row_h + action_gap * 0.5, row_w, 0.0],
        false,
    );

    // Rows 6..=7: Action buttons.
    let action_rows = [(6usize, "Spustit Volnou jízdu"), (7usize, "Zpět")];
    for (idx, label) in action_rows {
        let ry = list_y + (idx as f32) * row_h + action_gap;
        emit_selectable_row(
            &mut batch,
            catalog,
            &xf,
            [row_x, ry, row_w, row_h],
            label,
            font_h,
            TextAlign::Center,
            idx == selected,
            true,
        );
    }

    // Bottom divider + Czech footer hint.
    emit_divider_line(&mut batch, &xf, [row_x, footer_y, row_w, 0.0], false);
    emit_gpu_text(
        &mut batch,
        catalog,
        catalog.resolved_hud_font(),
        &xf,
        [
            row_x,
            footer_y + 2.0 * xf.scale,
            row_w,
            (footer_h - 4.0 * xf.scale).max(8.0),
        ],
        "[Šipky/Myš] Upravit  [Enter/Klik] Spustit  [Esc] Zpět",
        (10.5 * xf.scale).clamp(7.5, 13.5),
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        xf.viewport_clip(),
    );

    batch
}

// ============================================================================
// Internal Options / Controls / Rebind / Conflict Emitters
// ============================================================================

fn emit_options_main_panel(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    view: &MenuOptionsView,
) {
    let retail_win = if view.rows.len() <= 4 && catalog.optionsb.is_some() {
        find_window_rect(
            catalog.optionsb.as_ref(),
            Some(2),
            [40.0, 180.0, 217.0, 170.0],
        )
    } else {
        find_window_rect(
            catalog.optionsa.as_ref().or(catalog.optionsb.as_ref()),
            Some(2),
            [170.0, 20.0, 460.0, 540.0],
        )
    };
    let (win_w, win_h) = if view.rows.len() <= 4 && catalog.optionsb.is_some() {
        (
            retail_win[2].clamp(260.0, MENU_DESIGN_WIDTH - 40.0),
            retail_win[3].clamp(180.0, MENU_DESIGN_HEIGHT - 30.0),
        )
    } else {
        (
            retail_win[2].clamp(520.0, MENU_DESIGN_WIDTH - 40.0),
            retail_win[3].clamp(500.0, MENU_DESIGN_HEIGHT - 30.0),
        )
    };
    let win_x = ((MENU_DESIGN_WIDTH - win_w) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - win_w - 20.0);
    let win_y = ((MENU_DESIGN_HEIGHT - win_h) * 0.5).clamp(15.0, MENU_DESIGN_HEIGHT - win_h - 15.0);
    let win = xf.rect([win_x, win_y, win_w, win_h]);
    let header_h = emit_menu_window(batch, catalog, xf, win, &view.title, true);

    let pad_x = 18.0 * xf.scale;
    let footer_h = 34.0 * xf.scale;
    let footer_y = win[1] + win[3] - footer_h;
    let list_y = win[1] + header_h + 10.0 * xf.scale;
    let list_h = (footer_y - list_y - 10.0 * xf.scale).max(20.0);

    let total_rows = view.rows.len();
    let row_h = (26.0 * xf.scale).max(13.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = view.selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = if total_rows <= visible_rows {
        0
    } else if view.scroll_offset <= selected
        && selected < view.scroll_offset + visible_rows
        && view.scroll_offset + visible_rows <= total_rows
    {
        view.scroll_offset
    } else {
        compute_scroll_window(selected, total_rows, visible_rows)
    };
    let scrollable = total_rows > visible_rows;
    let sb_w = if scrollable {
        MENU_SCROLLBAR_WIDTH * xf.scale
    } else {
        0.0
    };
    let row_w =
        (win[2] - 2.0 * pad_x - sb_w - if scrollable { 6.0 * xf.scale } else { 0.0 }).max(24.0);
    let row_x = win[0] + pad_x;
    let font_h = (13.0 * xf.scale).clamp(8.5, 16.5);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        let Some(row) = view.rows.get(row_idx) else {
            break;
        };
        let ry = list_y + vis_idx as f32 * row_h;
        let is_selected = row_idx == selected;
        let row_rect = [row_x, ry, row_w, row_h];

        if is_selected {
            push_solid_clipped(
                batch,
                [row_x, ry + 1.0, row_w, (row_h - 2.0).max(2.0)],
                COL_CRIMSON_SELECT_FILL,
                xf.viewport_clip(),
            );
            push_solid_clipped(
                batch,
                [
                    row_x,
                    ry + 1.0,
                    (3.0 * xf.scale).max(2.0),
                    (row_h - 2.0).max(2.0),
                ],
                COL_CRIMSON,
                xf.viewport_clip(),
            );
        }

        match &row.widget {
            MenuOptionWidgetKind::Slider { value, value_label } => {
                let label_w = row_w * 0.48;
                let text_col = row_text_color(is_selected, row.enabled);
                let measured = emit_gpu_text(
                    batch,
                    catalog,
                    catalog.resolved_menu_font(),
                    xf,
                    [
                        row_x + 8.0 * xf.scale,
                        ry,
                        (label_w - 10.0 * xf.scale).max(8.0),
                        row_h,
                    ],
                    &row.label,
                    font_h,
                    TextAlign::Left,
                    text_col,
                    false,
                    xf.viewport_clip(),
                );
                if is_selected && measured > 0.0 {
                    emit_underline(
                        batch,
                        xf,
                        row_x + 8.0 * xf.scale,
                        ry + row_h - 2.5 * xf.scale,
                        measured.min(label_w - 10.0 * xf.scale),
                    );
                }

                let val_w = 56.0 * xf.scale;
                let slider_x = row_x + label_w + 4.0 * xf.scale;
                let slider_w = (row_w - label_w - val_w - 12.0 * xf.scale).max(28.0);
                let slider_h = (row_h * 0.64).clamp(9.0, 18.0);
                let slider_y = ry + (row_h - slider_h) * 0.5;
                emit_slider_widget(
                    batch,
                    xf,
                    [slider_x, slider_y, slider_w, slider_h],
                    sanitize_unit(*value),
                    is_selected,
                    row.enabled,
                );
                emit_gpu_text(
                    batch,
                    catalog,
                    catalog.resolved_hud_font(),
                    xf,
                    [slider_x + slider_w + 4.0 * xf.scale, ry, val_w, row_h],
                    value_label,
                    font_h * 0.92,
                    TextAlign::Right,
                    text_col,
                    false,
                    xf.viewport_clip(),
                );
            }
            MenuOptionWidgetKind::Selector { value_label } => {
                let label_w = row_w * 0.54;
                let text_col = row_text_color(is_selected, row.enabled);
                emit_gpu_text(
                    batch,
                    catalog,
                    catalog.resolved_menu_font(),
                    xf,
                    [
                        row_x + 8.0 * xf.scale,
                        ry,
                        (label_w - 10.0 * xf.scale).max(8.0),
                        row_h,
                    ],
                    &row.label,
                    font_h,
                    TextAlign::Left,
                    text_col,
                    false,
                    xf.viewport_clip(),
                );

                let sel_text = if is_selected {
                    format!("< {value_label} >")
                } else {
                    value_label.clone()
                };
                let val_x = row_x + label_w + 4.0 * xf.scale;
                let val_w = (row_w - label_w - 10.0 * xf.scale).max(16.0);
                let measured = emit_gpu_text(
                    batch,
                    catalog,
                    catalog.resolved_menu_font(),
                    xf,
                    [val_x, ry, val_w, row_h],
                    &sel_text,
                    font_h,
                    TextAlign::Right,
                    if is_selected {
                        COL_INK_CRIMSON
                    } else {
                        text_col
                    },
                    false,
                    xf.viewport_clip(),
                );
                if is_selected && measured > 0.0 {
                    let uw = measured.min(val_w);
                    emit_underline(
                        batch,
                        xf,
                        val_x + val_w - uw,
                        ry + row_h - 2.5 * xf.scale,
                        uw,
                    );
                }
            }
            MenuOptionWidgetKind::Action => {
                emit_selectable_row(
                    batch,
                    catalog,
                    xf,
                    row_rect,
                    &row.label,
                    font_h,
                    TextAlign::Center,
                    is_selected,
                    row.enabled,
                );
            }
        }
    }

    if scrollable {
        emit_scrollbar(
            batch,
            xf,
            [row_x + row_w + 6.0 * xf.scale, list_y, sb_w, list_h],
            scroll_start,
            visible_rows,
            total_rows,
            true,
        );
    }

    // Retail `enil` horizontal rules + footer hint.
    emit_divider_line(
        batch,
        xf,
        [
            win[0] + pad_x,
            footer_y,
            (win[2] - 2.0 * pad_x).max(8.0),
            0.0,
        ],
        false,
    );
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [
            win[0] + pad_x,
            footer_y + 2.0 * xf.scale,
            (win[2] - 2.0 * pad_x).max(8.0),
            (footer_h - 4.0 * xf.scale).max(8.0),
        ],
        &view.footer_hint,
        (10.5 * xf.scale).clamp(7.5, 13.5),
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        xf.viewport_clip(),
    );
}

fn emit_controls_table(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    controls: &MenuControlsView,
) {
    // Retail `optionsc1.mnu` dniw id=2: `[125.0, 20.0, 550.0, 550.0]`.
    let retail_win = find_window_rect(
        catalog.optionsc1.as_ref(),
        Some(2),
        [125.0, 20.0, 550.0, 550.0],
    );
    let win = xf.rect(retail_win);
    let header_h = emit_menu_window_with_title_right_reserve(
        batch,
        catalog,
        xf,
        win,
        &controls.title,
        false,
        win[2] * 0.46,
    );

    // Preset readout right-aligned in header without touching title.
    let hdr_pad = (14.0 * xf.scale).max(4.0);
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [
            win[0] + win[2] * 0.54,
            win[1],
            (win[2] * 0.46 - hdr_pad).max(8.0),
            header_h,
        ],
        &format!("Profil: {}", controls.preset_label),
        (12.0 * xf.scale).clamp(8.0, 15.5),
        TextAlign::Right,
        COL_IVORY_BRIGHT,
        true,
        xf.viewport_clip(),
    );

    let pad_x = 18.0 * xf.scale;
    let inner_x = win[0] + pad_x;
    let inner_w = (win[2] - 2.0 * pad_x).max(24.0);
    let col_hdr_y = win[1] + header_h + 8.0 * xf.scale;
    let col_hdr_h = 20.0 * xf.scale;
    let hdr_font_h = (11.5 * xf.scale).clamp(8.0, 14.5);

    // Column proportions anchored to retail `optionsc1.mnu` (`x=20`, `x=165`, `x=350` in 550w).
    let sb_reserve = (MENU_SCROLLBAR_WIDTH + 6.0) * xf.scale;
    let table_w = (inner_w - sb_reserve).max(24.0);
    let col_action_w = table_w * 0.44;
    let col_bind_x = inner_x + col_action_w + 6.0 * xf.scale;
    let col_bind_w = table_w * 0.36;
    let col_ctx_x = col_bind_x + col_bind_w + 6.0 * xf.scale;
    let col_ctx_w = (inner_x + table_w - col_ctx_x).max(16.0);

    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [inner_x, col_hdr_y, col_action_w, col_hdr_h],
        "Akce",
        hdr_font_h,
        TextAlign::Left,
        COL_INK_CRIMSON,
        false,
        xf.viewport_clip(),
    );
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [col_bind_x, col_hdr_y, col_bind_w, col_hdr_h],
        "Klávesa / Myš",
        hdr_font_h,
        TextAlign::Center,
        COL_INK_CRIMSON,
        false,
        xf.viewport_clip(),
    );
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [col_ctx_x, col_hdr_y, col_ctx_w, col_hdr_h],
        "Kontext",
        hdr_font_h,
        TextAlign::Center,
        COL_INK_CRIMSON,
        false,
        xf.viewport_clip(),
    );

    let rule_y = col_hdr_y + col_hdr_h + 2.0 * xf.scale;
    emit_divider_line(batch, xf, [inner_x, rule_y, inner_w, 0.0], false);

    // Bottom retail tab/action bar (`y=470` in 550h window -> 62 design px from bottom).
    let footer_bar_h = 56.0 * xf.scale;
    let footer_bar_y = win[1] + win[3] - footer_bar_h;
    let list_y = rule_y + 6.0 * xf.scale;
    let list_h = (footer_bar_y - list_y - 8.0 * xf.scale).max(20.0);

    let total_rows = controls.rows.len();
    let row_h = (22.0 * xf.scale).max(12.0);
    let visible_rows = ((list_h / row_h).floor() as usize).max(1);
    let selected = controls.selected_index.min(total_rows.saturating_sub(1));
    let scroll_start = compute_scroll_window(selected, total_rows, visible_rows);
    let scrollable = total_rows > visible_rows;
    let font_h = (12.0 * xf.scale).clamp(8.0, 15.0);

    for vis_idx in 0..visible_rows {
        let row_idx = scroll_start + vis_idx;
        let Some(row) = controls.rows.get(row_idx) else {
            break;
        };
        let ry = list_y + vis_idx as f32 * row_h;
        let is_selected = controls.selected_footer_button.is_none() && row_idx == selected;

        if is_selected {
            push_solid_clipped(
                batch,
                [inner_x, ry + 1.0, table_w, (row_h - 2.0).max(2.0)],
                COL_CRIMSON_SELECT_FILL,
                xf.viewport_clip(),
            );
        }

        // Action label (`txts`).
        emit_gpu_text(
            batch,
            catalog,
            catalog.resolved_menu_font(),
            xf,
            [
                inner_x + 4.0 * xf.scale,
                ry,
                (col_action_w - 6.0 * xf.scale).max(8.0),
                row_h,
            ],
            &row.action_label,
            font_h,
            TextAlign::Left,
            if is_selected {
                COL_INK_CRIMSON
            } else {
                COL_INK_DARK
            },
            false,
            xf.viewport_clip(),
        );

        // Authentic `cdiv` (`GM_Vidc`) keybind cell.
        let cell_h = (row_h - 3.0 * xf.scale).max(10.0);
        let cell_y = ry + (row_h - cell_h) * 0.5;
        emit_keybind_cell(
            batch,
            catalog,
            xf,
            [col_bind_x, cell_y, col_bind_w, cell_h],
            &row.key_display,
            is_selected,
        );

        // Context tag (`Společné` / `Pěšky` / `Vozidlo`).
        emit_gpu_text(
            batch,
            catalog,
            catalog.resolved_hud_font(),
            xf,
            [col_ctx_x, ry, col_ctx_w, row_h],
            &row.context_label,
            font_h * 0.88,
            TextAlign::Center,
            COL_INK_MUTED,
            false,
            xf.viewport_clip(),
        );
    }

    if scrollable {
        emit_scrollbar(
            batch,
            xf,
            [
                inner_x + table_w + 6.0 * xf.scale,
                list_y,
                MENU_SCROLLBAR_WIDTH * xf.scale,
                list_h,
            ],
            scroll_start,
            visible_rows,
            total_rows,
            true,
        );
    }

    // Bottom divider + retail `optionsc1.mnu` tab/action buttons (`Výchozí`, `Zpět`) + hint.
    emit_divider_line(batch, xf, [inner_x, footer_bar_y, inner_w, 0.0], false);
    let btn_y = footer_bar_y + 4.0 * xf.scale;
    let btn_h = 22.0 * xf.scale;
    let tab_labels = ["Vše", "Pěšky", "Vozidlo"];
    let tab_gap = (4.0 * xf.scale).min(inner_w * 0.02);
    let tab_w = (inner_w * 0.16).min((inner_w * 0.50 - 2.0 * tab_gap) / 3.0).max(8.0);
    for (idx, tab) in tab_labels.iter().enumerate() {
        let tx = inner_x + idx as f32 * (tab_w + tab_gap);
        let active_tab = controls.active_tab == idx;
        let measured = emit_gpu_text(
            batch,
            catalog,
            catalog.resolved_hud_font(),
            xf,
            [tx, btn_y, tab_w, btn_h],
            tab,
            font_h,
            TextAlign::Center,
            if active_tab {
                COL_INK_CRIMSON
            } else {
                COL_INK_MUTED
            },
            false,
            xf.viewport_clip(),
        );
        if active_tab && measured > 0.0 {
            let uw = measured.min(tab_w);
            emit_underline(batch, xf, tx + (tab_w - uw) * 0.5, btn_y + btn_h - 2.0, uw);
        }
    }

    let action_gap = (8.0 * xf.scale).min(inner_w * 0.04);
    let action_w = (inner_w * 0.19).min((inner_w * 0.44 - action_gap) * 0.5).max(12.0);
    let back_x = inner_x + inner_w - action_w;
    let reset_x = back_x - action_w - action_gap;
    emit_selectable_row(
        batch,
        catalog,
        xf,
        [reset_x, btn_y, action_w, btn_h],
        "Výchozí",
        font_h,
        TextAlign::Center,
        controls.selected_footer_button == Some(0),
        true,
    );
    emit_selectable_row(
        batch,
        catalog,
        xf,
        [back_x, btn_y, action_w, btn_h],
        "Zpět",
        font_h,
        TextAlign::Center,
        controls.selected_footer_button == Some(1),
        true,
    );

    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [
            inner_x,
            btn_y + btn_h + 4.0 * xf.scale,
            inner_w,
            20.0 * xf.scale,
        ],
        &controls.footer_hint,
        (10.0 * xf.scale).clamp(7.5, 13.0),
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        xf.viewport_clip(),
    );
}

fn emit_rebind_prompt_modal(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rebind: &MenuRebindPromptView,
) {
    emit_fullscreen_scrim(batch, xf, COL_SCRIM_MODAL);
    // Retail `waitforvid.mnu` dniw id=1: `[270.0, 100.0, 360.0, 190.0]`.
    let retail = find_window_rect(
        catalog.waitforvid.as_ref(),
        Some(1),
        [220.0, 195.0, 360.0, 190.0],
    );
    let mw = retail[2].max(360.0);
    let mh = retail[3].max(190.0);
    let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - mw - 20.0);
    let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - mh - 20.0);
    let win = xf.rect([mx, my, mw, mh]);
    let hdr_h = emit_menu_window(batch, catalog, xf, win, &rebind.title, true);

    let pad_x = 18.0 * xf.scale;
    let inner_w = (win[2] - 2.0 * pad_x).max(20.0);
    let cy = win[1] + hdr_h;

    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_menu_font(),
        xf,
        [
            win[0] + pad_x,
            cy + 14.0 * xf.scale,
            inner_w,
            24.0 * xf.scale,
        ],
        &rebind.prompt_text,
        (12.5 * xf.scale).clamp(8.5, 16.0),
        TextAlign::Center,
        COL_INK_DARK,
        false,
        xf.viewport_clip(),
    );

    let action_box = [
        win[0] + pad_x,
        cy + 44.0 * xf.scale,
        inner_w,
        34.0 * xf.scale,
    ];
    push_solid_clipped(batch, action_box, COL_CELL_ACTIVE_BG, xf.viewport_clip());
    stroke_rect_clipped(
        batch,
        action_box,
        (1.4 * xf.scale).max(1.0),
        COL_CRIMSON,
        xf.viewport_clip(),
    );
    let action_text_pad = (8.0 * xf.scale).max(3.0);
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_title_font(),
        xf,
        [
            action_box[0] + action_text_pad,
            action_box[1],
            (action_box[2] - 2.0 * action_text_pad).max(8.0),
            action_box[3],
        ],
        &format!("{}  [{}]", rebind.action_label, rebind.current_key_label),
        (15.0 * xf.scale).clamp(9.5, 19.0),
        TextAlign::Center,
        COL_INK_CRIMSON,
        false,
        xf.viewport_clip(),
    );

    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [
            win[0] + pad_x,
            cy + 96.0 * xf.scale,
            inner_w,
            24.0 * xf.scale,
        ],
        &rebind.cancel_hint,
        (11.5 * xf.scale).clamp(8.0, 14.5),
        TextAlign::Center,
        COL_INK_MUTED,
        false,
        xf.viewport_clip(),
    );
}

fn emit_conflict_prompt_modal(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    conflict: &MenuConflictPromptView,
) {
    emit_fullscreen_scrim(batch, xf, COL_SCRIM_MODAL);
    // Retail `setcontroltovid.mnu` dniw id=1: `[270.0, 100.0, 360.0, 190.0]`.
    let retail = find_window_rect(
        catalog.setcontroltovid.as_ref(),
        Some(1),
        [220.0, 195.0, 360.0, 195.0],
    );
    let mw = retail[2].max(380.0);
    let mh = retail[3].max(198.0);
    let mx = ((MENU_DESIGN_WIDTH - mw) * 0.5).clamp(20.0, MENU_DESIGN_WIDTH - mw - 20.0);
    let my = ((MENU_DESIGN_HEIGHT - mh) * 0.5).clamp(20.0, MENU_DESIGN_HEIGHT - mh - 20.0);
    let win = xf.rect([mx, my, mw, mh]);
    let hdr_h = emit_menu_window(batch, catalog, xf, win, &conflict.title, true);

    let pad_x = 18.0 * xf.scale;
    let inner_w = (win[2] - 2.0 * pad_x).max(20.0);
    let cy = win[1] + hdr_h;

    let info_line = format!("Klávesa [{}] je již přiřazena:", conflict.key_label);
    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        [
            win[0] + pad_x,
            cy + 12.0 * xf.scale,
            inner_w,
            20.0 * xf.scale,
        ],
        &info_line,
        (12.0 * xf.scale).clamp(8.5, 15.0),
        TextAlign::Center,
        COL_INK_DARK,
        false,
        xf.viewport_clip(),
    );

    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_title_font(),
        xf,
        [
            win[0] + pad_x,
            cy + 36.0 * xf.scale,
            inner_w,
            26.0 * xf.scale,
        ],
        &format!(
            "{}  <->  {}",
            conflict.conflicting_action_label, conflict.target_action_label
        ),
        (14.5 * xf.scale).clamp(9.0, 18.0),
        TextAlign::Center,
        COL_INK_CRIMSON,
        false,
        xf.viewport_clip(),
    );

    emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_menu_font(),
        xf,
        [
            win[0] + pad_x,
            cy + 70.0 * xf.scale,
            inner_w,
            22.0 * xf.scale,
        ],
        &conflict.question_text,
        (12.5 * xf.scale).clamp(8.5, 16.0),
        TextAlign::Center,
        COL_INK_DARK,
        false,
        xf.viewport_clip(),
    );

    let btn_y = cy + 104.0 * xf.scale;
    let btn_h = (28.0 * xf.scale).max(14.0);
    let half_w = (inner_w * 0.5 - 8.0 * xf.scale).max(16.0);
    let btn_font_h = (13.5 * xf.scale).clamp(9.0, 18.0);
    // Retail `setcontroltovid.mnu` places No on left (`id=101`), Yes on right (`id=100`).
    emit_selectable_row(
        batch,
        catalog,
        xf,
        [win[0] + pad_x, btn_y, half_w, btn_h],
        &conflict.no_label,
        btn_font_h,
        TextAlign::Center,
        !conflict.confirm_selected,
        true,
    );
    emit_selectable_row(
        batch,
        catalog,
        xf,
        [
            win[0] + pad_x + half_w + 16.0 * xf.scale,
            btn_y,
            half_w,
            btn_h,
        ],
        &conflict.yes_label,
        btn_font_h,
        TextAlign::Center,
        conflict.confirm_selected,
        true,
    );
}

// ============================================================================
// Authentic Retail `.mnu` Widget Primitives
// ============================================================================

#[derive(Clone, Copy, Debug)]
struct DesignTransform {
    vp_w: f32,
    vp_h: f32,
    scale: f32,
    offset_x: f32,
    offset_y: f32,
}

impl DesignTransform {
    fn new(viewport: [u32; 2]) -> Option<Self> {
        if viewport[0] == 0 || viewport[1] == 0 {
            return None;
        }
        let vp_w = viewport[0] as f32;
        let vp_h = viewport[1] as f32;
        let scale = (vp_w / MENU_DESIGN_WIDTH).min(vp_h / MENU_DESIGN_HEIGHT);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let offset_x = (vp_w - MENU_DESIGN_WIDTH * scale) * 0.5;
        let offset_y = (vp_h - MENU_DESIGN_HEIGHT * scale) * 0.5;
        Some(Self {
            vp_w,
            vp_h,
            scale,
            offset_x,
            offset_y,
        })
    }

    fn rect(&self, design: [f32; 4]) -> [f32; 4] {
        [
            self.offset_x + design[0] * self.scale,
            self.offset_y + design[1] * self.scale,
            design[2] * self.scale,
            design[3] * self.scale,
        ]
    }

    fn viewport_clip(&self) -> [f32; 4] {
        [0.0, 0.0, self.vp_w, self.vp_h]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextAlign {
    Left,
    Center,
    Right,
}

fn emit_fullscreen_scrim(batch: &mut HudSpriteBatch, xf: &DesignTransform, color: [f32; 4]) {
    push_solid_clipped(
        batch,
        [0.0, 0.0, xf.vp_w, xf.vp_h],
        color,
        xf.viewport_clip(),
    );
}

/// Emits a retail `dniw` (`GM_Window`) parchment window with `papir5a.tga`
/// header, `papir3.tga` body, Art Deco border, and `font2` title text.
/// Returns the rendered header bar height in viewport pixels.
fn emit_menu_window(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rect: [f32; 4],
    title: &str,
    center_title: bool,
) -> f32 {
    emit_menu_window_with_title_right_reserve(batch, catalog, xf, rect, title, center_title, 0.0)
}

/// Same as [`emit_menu_window`], reserving `title_right_reserve` pixels on the
/// right side of the header bar (e.g. for an index counter or profile label) so
/// left-aligned titles never collide with right-aligned header badges.
fn emit_menu_window_with_title_right_reserve(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rect: [f32; 4],
    title: &str,
    center_title: bool,
    title_right_reserve: f32,
) -> f32 {
    let [x, y, w, h] = rect;
    let clip = xf.viewport_clip();
    let header_h = (MENU_WINDOW_TITLE_HEIGHT * xf.scale)
        .min(h * 0.32)
        .max(12.0);
    let overlap = xf.scale.clamp(0.5, 1.5);
    let body_y = y + header_h - overlap;
    let body_h = (h - header_h + overlap).max(1.0);

    // Drop shadow.
    push_solid_clipped(
        batch,
        [x + 5.0 * xf.scale, y + 6.0 * xf.scale, w, h],
        COL_DROP_SHADOW,
        clip,
    );

    // Parchment body (`papir3.tga` tinted warm aged-sepia when loaded, else warm 1930s fill).
    if let Some(ref paper) = catalog.menu_paper {
        push_textured_clipped(
            batch,
            [x, body_y, w, body_h],
            [0.0, 0.0, 1.0, 1.0],
            COL_PARCHMENT_PAPER_TINT,
            Arc::clone(paper),
            HudFilterMode::Linear,
            clip,
        );
    } else {
        push_solid_clipped(batch, [x, body_y, w, body_h], COL_PARCHMENT_BG, clip);
    }

    // Header strip (`papir5a.tga` when loaded, else crimson Art Deco header).
    if let Some(ref header) = catalog.menu_header {
        push_textured_clipped(
            batch,
            [x, y, w, header_h],
            [0.0, 0.0, 1.0, 1.0],
            COL_WHITE,
            Arc::clone(header),
            HudFilterMode::Linear,
            clip,
        );
    } else {
        push_solid_clipped(batch, [x, y, w, header_h], COL_PARCHMENT_HEADER_BG, clip);
    }

    // Double sepia/brass Art Deco borders + corner accents.
    let outer_t = (2.0 * xf.scale).clamp(1.0, 3.0);
    stroke_rect_clipped(batch, rect, outer_t, COL_PARCHMENT_BORDER_OUTER, clip);
    if w > 18.0 && h > 18.0 {
        let inset = outer_t + (2.5 * xf.scale).max(1.2);
        stroke_rect_clipped(
            batch,
            [
                x + inset,
                y + inset,
                (w - 2.0 * inset).max(1.0),
                (h - 2.0 * inset).max(1.0),
            ],
            (1.0 * xf.scale).max(0.8),
            COL_PARCHMENT_BORDER_INNER,
            clip,
        );
        let cs = (4.0 * xf.scale).clamp(2.0, 6.0);
        for [cx, cy] in [
            [x + inset, y + inset],
            [x + w - inset - cs, y + inset],
            [x + inset, y + h - inset - cs],
            [x + w - inset - cs, y + h - inset - cs],
        ] {
            push_solid_clipped(batch, [cx, cy, cs, cs], COL_BRASS_HIGHLIGHT, clip);
        }
    }

    // Header title in `font2` (`font_title`) with comfortable horizontal padding.
    if !title.trim().is_empty() {
        let title_h = (header_h * 0.52).clamp(10.0, 24.0);
        let pad_x = (14.0 * xf.scale).max(4.0);
        let right_reserve = if center_title {
            0.0
        } else {
            title_right_reserve.max(0.0)
        };
        let title_w = (w - 2.0 * pad_x - right_reserve).max(8.0);
        emit_gpu_text(
            batch,
            catalog,
            catalog.resolved_title_font(),
            xf,
            [x + pad_x, y, title_w, header_h],
            title,
            title_h,
            if center_title {
                TextAlign::Center
            } else {
                TextAlign::Left
            },
            COL_WHITE,
            true,
            clip,
        );
    }

    header_h
}

/// Emits a selectable retail `ttub` / `meti` row with crimson highlight bar
/// and authentic `1.5px` crimson underline when active.
fn emit_selectable_row(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rect: [f32; 4],
    label: &str,
    font_h: f32,
    align: TextAlign,
    selected: bool,
    enabled: bool,
) {
    let [x, y, w, h] = rect;
    let clip = xf.viewport_clip();
    if selected {
        push_solid_clipped(
            batch,
            [x, y + 1.0, w, (h - 2.0).max(2.0)],
            COL_CRIMSON_SELECT_FILL,
            clip,
        );
        push_solid_clipped(
            batch,
            [x, y + 1.0, (3.0 * xf.scale).max(2.0), (h - 2.0).max(2.0)],
            COL_CRIMSON,
            clip,
        );
    }

    let pad_x = (8.0 * xf.scale).max(3.0);
    let text_rect = [x + pad_x, y, (w - 2.0 * pad_x).max(4.0), h];
    let text_color = row_text_color(selected, enabled);
    let width = emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_menu_font(),
        xf,
        text_rect,
        label,
        font_h,
        align,
        text_color,
        false,
        clip,
    );

    if selected && width > 0.0 {
        let uw = width.min(text_rect[2]);
        let ux = match align {
            TextAlign::Left => text_rect[0],
            TextAlign::Center => text_rect[0] + (text_rect[2] - uw) * 0.5,
            TextAlign::Right => text_rect[0] + (text_rect[2] - uw),
        };
        emit_underline(batch, xf, ux, y + h - (2.5 * xf.scale).max(1.5), uw);
    }
}

/// Emits an authentic Mafia 1 `1.5px` crimson selection underline.
fn emit_underline(batch: &mut HudSpriteBatch, xf: &DesignTransform, x: f32, y: f32, w: f32) {
    let thickness = (1.5 * xf.scale).max(1.5);
    push_solid_clipped(
        batch,
        [x, y, w.max(0.0), thickness],
        COL_CRIMSON_UNDERLINE,
        xf.viewport_clip(),
    );
}

/// Emits a retail `dils` (`GM_Slider`) crimson fill bar between square left
/// and right arrow endcaps (`0xffbe002c` when active/enabled).
fn emit_slider_widget(
    batch: &mut HudSpriteBatch,
    xf: &DesignTransform,
    rect: [f32; 4],
    value: f32,
    active: bool,
    enabled: bool,
) {
    let [x, y, w, h] = rect;
    let clip = xf.viewport_clip();
    if w <= 4.0 || h <= 2.0 {
        return;
    }
    let cap = h.min(w * 0.25);
    let inner_x = x + cap;
    let inner_w = (w - 2.0 * cap).max(1.0);
    let bar_w = inner_w * sanitize_unit(value);
    let fill_col = if enabled {
        COL_CRIMSON
    } else {
        [0.44, 0.44, 0.44, 0.55]
    };
    let border_col = if enabled {
        COL_INK_DARK
    } else {
        COL_INK_DISABLED
    };
    let arrow_col = if !enabled {
        COL_INK_DISABLED
    } else if active {
        COL_CRIMSON
    } else {
        COL_INK_DARK
    };

    // Subtle track recess + crimson fill.
    push_solid_clipped(batch, [inner_x, y, inner_w, h], COL_RECESS_LIGHT, clip);
    if bar_w > 0.25 {
        push_solid_clipped(batch, [inner_x, y, bar_w, h], fill_col, clip);
    }

    // Full box + inner track borders.
    let bt = (1.0 * xf.scale).max(1.0);
    stroke_rect_clipped(batch, [x, y, w, h], bt, border_col, clip);
    stroke_rect_clipped(batch, [inner_x, y, inner_w, h], bt, border_col, clip);

    // Left and right directional arrows matching `GM_Slider::Draw`.
    let ao = cap * 0.25;
    let asz = cap * 0.5;
    emit_triangle_left(batch, [x + ao, y + ao, asz, asz], arrow_col, clip);
    emit_triangle_right(batch, [x + w - cap + ao, y + ao, asz, asz], arrow_col, clip);
}

/// Emits a retail `cdiv` (`GM_Vidc`) outlined keybind cell with crimson active
/// indicator triangle and `1.5px` underline.
fn emit_keybind_cell(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rect: [f32; 4],
    key_label: &str,
    active: bool,
) {
    let [x, y, w, h] = rect;
    let clip = xf.viewport_clip();
    push_solid_clipped(
        batch,
        rect,
        if active {
            COL_CELL_ACTIVE_BG
        } else {
            COL_CELL_BG
        },
        clip,
    );
    stroke_rect_clipped(
        batch,
        rect,
        (1.0 * xf.scale).max(1.0),
        if active { COL_CRIMSON } else { COL_INK_DARK },
        clip,
    );

    let arrow_pad = if active {
        let ax = x + h * 0.14;
        let ay = y + h * 0.20;
        let aw = (h * 0.34).max(3.0);
        let ah = (h * 0.60).max(4.0);
        emit_triangle_right(batch, [ax, ay, aw, ah], COL_CRIMSON, clip);
        h * 0.62
    } else {
        6.0 * xf.scale
    };

    let text_rect = [
        x + arrow_pad,
        y,
        (w - arrow_pad - 5.0 * xf.scale).max(4.0),
        h,
    ];
    let font_h = (h * 0.68).clamp(8.0, 15.0);
    let width = emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_hud_font(),
        xf,
        text_rect,
        key_label,
        font_h,
        TextAlign::Left,
        if active {
            COL_INK_CRIMSON
        } else {
            COL_INK_DARK
        },
        false,
        clip,
    );
    if active && width > 0.0 {
        emit_underline(
            batch,
            xf,
            text_rect[0],
            y + h - 2.0,
            width.min(text_rect[2]),
        );
    }
}

/// Emits a retail `enil` (`GM_Line`) horizontal or vertical divider rule.
fn emit_divider_line(
    batch: &mut HudSpriteBatch,
    xf: &DesignTransform,
    rect: [f32; 4],
    crimson: bool,
) {
    let [x, y, w, h] = rect;
    let thickness = (1.3 * xf.scale).max(1.0);
    let lw = w.max(thickness);
    let lh = h.max(thickness);
    let color = if crimson {
        COL_CRIMSON
    } else {
        COL_PARCHMENT_BORDER_INNER
    };
    push_solid_clipped(batch, [x, y, lw, lh], color, xf.viewport_clip());
}

/// Emits a retail `sniw` (`GM_WindowScroll`) right-edge scrollbar with up/down
/// arrow endcaps and proportional thumb.
fn emit_scrollbar(
    batch: &mut HudSpriteBatch,
    xf: &DesignTransform,
    rect: [f32; 4],
    scroll_start: usize,
    visible_rows: usize,
    total_rows: usize,
    active: bool,
) {
    let [x, y, w, h] = rect;
    let clip = xf.viewport_clip();
    if w < 3.0 || h < 12.0 || total_rows <= visible_rows || visible_rows == 0 {
        return;
    }
    let bt = (1.0 * xf.scale).max(1.0);
    let cap = w.min(h * 0.22);
    let arrow_col = if active { COL_CRIMSON } else { COL_INK_DARK };

    push_solid_clipped(batch, rect, COL_RECESS_LIGHT, clip);
    stroke_rect_clipped(batch, rect, bt, COL_PARCHMENT_BORDER_OUTER, clip);

    // Up/Down arrow boxes at top and bottom.
    stroke_rect_clipped(batch, [x, y, w, cap], bt, COL_PARCHMENT_BORDER_OUTER, clip);
    stroke_rect_clipped(
        batch,
        [x, y + h - cap, w, cap],
        bt,
        COL_PARCHMENT_BORDER_OUTER,
        clip,
    );
    let ao = cap * 0.24;
    let asz = (cap - 2.0 * ao).max(2.0);
    emit_triangle_up(batch, [x + ao, y + ao, asz, asz], arrow_col, clip);
    emit_triangle_down(batch, [x + ao, y + h - cap + ao, asz, asz], arrow_col, clip);

    // Proportional thumb inside track.
    let track_y = y + cap + 2.0;
    let track_h = (h - 2.0 * cap - 4.0).max(6.0);
    let thumb_frac = (visible_rows as f32 / total_rows as f32).clamp(0.14, 1.0);
    let thumb_h = (track_h * thumb_frac).max(8.0).min(track_h);
    let max_scroll = total_rows.saturating_sub(visible_rows).max(1);
    let frac = (scroll_start as f32 / max_scroll as f32).clamp(0.0, 1.0);
    let thumb_y = track_y + (track_h - thumb_h) * frac;
    push_solid_clipped(
        batch,
        [x + 2.0, thumb_y, (w - 4.0).max(2.0), thumb_h],
        if active {
            COL_CRIMSON_SELECT_STRONG
        } else {
            COL_BRASS_OUTER
        },
        clip,
    );
}

/// Emits a retail `tide` (`GM_TextEdit`) input field with centered text and
/// blinking caret (`_` / `|`) matching `GM_TextEdit::Draw`.
fn emit_text_edit_box(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    xf: &DesignTransform,
    rect: [f32; 4],
    text: &str,
    caret_visible: bool,
) {
    let [x, y, w, h] = rect;
    let clip = xf.viewport_clip();
    push_solid_clipped(batch, rect, COL_CELL_ACTIVE_BG, clip);
    stroke_rect_clipped(batch, rect, (1.4 * xf.scale).max(1.0), COL_INK_DARK, clip);

    let pad_x = (8.0 * xf.scale).max(4.0);
    let text_rect = [x + pad_x, y, (w - 2.0 * pad_x).max(4.0), h];
    let font_h = (h * 0.58).clamp(10.0, 20.0);
    let width = emit_gpu_text(
        batch,
        catalog,
        catalog.resolved_menu_font(),
        xf,
        text_rect,
        text,
        font_h,
        TextAlign::Center,
        COL_INK_DARK,
        false,
        clip,
    );

    if caret_visible {
        let caret_x = (text_rect[0] + (text_rect[2] + width) * 0.5 + 2.0 * xf.scale)
            .min(text_rect[0] + text_rect[2] - 2.0);
        let caret_h = (font_h * 0.95).min(h - 6.0).max(6.0);
        let caret_y = y + (h - caret_h) * 0.5;
        push_solid_clipped(
            batch,
            [caret_x, caret_y, (2.0 * xf.scale).max(1.5), caret_h],
            COL_CRIMSON,
            clip,
        );
    }
}

// ============================================================================
// Batched GPU Text Emission (`font0..2` CP1250 + Combining Accents / 5x7 Atlas)
// ============================================================================

fn emit_gpu_text(
    batch: &mut HudSpriteBatch,
    catalog: &RetailMenuCatalog,
    font: Option<&GpuBitmapFont>,
    xf: &DesignTransform,
    rect: [f32; 4],
    raw_text: &str,
    line_height_px: f32,
    align: TextAlign,
    color: [f32; 4],
    shadow: bool,
    clip: [f32; 4],
) -> f32 {
    let cleaned = clean_menu_text(raw_text);
    if cleaned.is_empty()
        || !line_height_px.is_finite()
        || line_height_px <= 0.0
        || !rect.iter().all(|v| v.is_finite())
        || !clip.iter().all(|v| v.is_finite())
        || rect[2] <= 1.0
        || rect[3] <= 1.0
        || color[3] <= 0.001
    {
        return 0.0;
    }

    // Intersect caller clip `[x0, y0, x1, y1]` with `rect` padded by 2 px on
    // each side (`[rect[0] - 2.0, rect[1] - 2.0, rect[2] + 4.0, rect[3] + 4.0]`)
    // so long labels never spill outside narrow cell borders while keeping
    // 1..=2 px drop-shadows unclipped.
    let text_clip = [
        clip[0].max(rect[0] - 2.0),
        clip[1].max(rect[1] - 2.0),
        clip[2].min(rect[0] + rect[2] + 2.0),
        clip[3].min(rect[1] + rect[3] + 2.0),
    ];
    if text_clip[2] <= text_clip[0] || text_clip[3] <= text_clip[1] {
        return 0.0;
    }

    if let Some(gpu_font) = font {
        let measured_base = gpu_font.measure_width_px(&cleaned, line_height_px);
        let effective_h = if measured_base > rect[2] {
            compute_fitted_text_font_height(measured_base, line_height_px, rect[2])
        } else {
            line_height_px
        };
        let fitted = fit_text_to_width(&cleaned, rect[2], |s| {
            gpu_font.measure_width_px(s, effective_h)
        });
        let width = gpu_font.measure_width_px(&fitted, effective_h);
        let origin_x = aligned_x(rect[0], rect[2], width, align);
        let glyph_h = effective_h * gpu_font.metrics.height_scale;
        let origin_y = rect[1] + (rect[3] - glyph_h) * 0.5;

        if shadow {
            let off = (effective_h * 0.06).clamp(1.0, 2.0);
            emit_mafia_font_pass(
                batch,
                gpu_font,
                origin_x + off,
                origin_y + off,
                effective_h,
                [0.0, 0.0, 0.0, (color[3] * 0.78).clamp(0.0, 1.0)],
                &fitted,
                text_clip,
            );
        }
        emit_mafia_font_pass(
            batch,
            gpu_font,
            origin_x,
            origin_y,
            effective_h,
            color,
            &fitted,
            text_clip,
        );
        width
    } else {
        let mut fallback_scale = (line_height_px / 9.0).round().clamp(1.0, 3.0) as i32;
        while fallback_scale > 1 && fallback_text_width_px(&cleaned, fallback_scale) > rect[2] {
            fallback_scale -= 1;
        }
        let _ = xf;
        let fitted = fit_text_to_width(&cleaned, rect[2], |s| {
            fallback_text_width_px(s, fallback_scale)
        });
        let width = fallback_text_width_px(&fitted, fallback_scale);
        let glyph_h = (FALLBACK_GLYPH_H as i32 * fallback_scale) as f32;
        let origin_x = aligned_x(rect[0], rect[2], width, align);
        let origin_y = rect[1] + (rect[3] - glyph_h) * 0.5;

        if shadow {
            let off = (fallback_scale as f32).clamp(1.0, 2.0);
            emit_fallback_5x7_pass(
                batch,
                &catalog.fallback_font_5x7,
                origin_x + off,
                origin_y + off,
                fallback_scale,
                [0.0, 0.0, 0.0, (color[3] * 0.78).clamp(0.0, 1.0)],
                &fitted,
                text_clip,
            );
        }
        emit_fallback_5x7_pass(
            batch,
            &catalog.fallback_font_5x7,
            origin_x,
            origin_y,
            fallback_scale,
            color,
            &fitted,
            text_clip,
        );
        width
    }
}

/// Emits glyph quads for `text` using `font`, where `origin_y` is the top edge
/// of the glyph box (already vertically centered inside the target widget rect
/// by [`emit_gpu_text`], so `font.metrics.baseline` is not re-added here).
fn emit_mafia_font_pass(
    batch: &mut HudSpriteBatch,
    font: &GpuBitmapFont,
    origin_x: f32,
    origin_y: f32,
    line_height_px: f32,
    color: [f32; 4],
    text: &str,
    clip: [f32; 4],
) {
    let h = line_height_px * font.metrics.height_scale;
    if !h.is_finite() || h <= 0.0 {
        return;
    }
    let tracking = h * font.metrics.tracking;
    let encoded = MafiaBitmapFont::encode_utf8_to_cp1250(text);
    let mut cursor_x = origin_x;
    let mut cursor_y = origin_y;

    for &byte in &encoded {
        if byte == b'\n' {
            cursor_x = origin_x;
            cursor_y += line_height_px;
            continue;
        }
        let packed = font.language_map[byte as usize];
        let base_idx = (packed & 0xff) as usize;
        let Some(&base) = font.metrics.glyphs.get(base_idx) else {
            cursor_x += h * font.metrics.width_scale * 0.3;
            continue;
        };
        if base.width >= 0.001 {
            let gw = h * font.metrics.width_scale * base.width;
            if gw > 0.0 {
                push_textured_clipped(
                    batch,
                    [cursor_x, cursor_y, gw, h],
                    [
                        base.u_left,
                        base.v_top,
                        base.u_right,
                        base.v_top + font.metrics.uv_height,
                    ],
                    color,
                    Arc::clone(&font.atlas),
                    HudFilterMode::Linear,
                    clip,
                );
            }
        }
        let accent_idx = ((packed >> 8) & 0x7f) as usize;
        if accent_idx != 0 {
            if let Some(&mark) = font.metrics.glyphs.get(accent_idx) {
                if mark.width >= 0.001 {
                    let mw = h * font.metrics.width_scale * mark.width;
                    if mw > 0.0 {
                        let accent_x = cursor_x
                            + h * font.metrics.width_scale * (base.width - mark.width) * 0.5;
                        let lift = if packed & 0x8000 != 0 && base.width >= 0.001 {
                            h * 0.12
                        } else {
                            0.0
                        };
                        push_textured_clipped(
                            batch,
                            [accent_x, cursor_y - lift, mw, h],
                            [
                                mark.u_left,
                                mark.v_top,
                                mark.u_right,
                                mark.v_top + font.metrics.uv_height,
                            ],
                            color,
                            Arc::clone(&font.atlas),
                            HudFilterMode::Linear,
                            clip,
                        );
                    }
                }
            }
        }
        cursor_x += font.glyph_advance(packed, h, tracking);
    }
}

fn emit_fallback_5x7_pass(
    batch: &mut HudSpriteBatch,
    atlas: &Arc<lhr_render::Texture>,
    origin_x: f32,
    origin_y: f32,
    pixel_scale: i32,
    color: [f32; 4],
    text: &str,
    clip: [f32; 4],
) {
    let s = pixel_scale.max(1) as f32;
    let advance = 6.0 * s;
    let line_step = 9.0 * s;
    let gw = FALLBACK_GLYPH_W as f32 * s;
    let gh = FALLBACK_GLYPH_H as f32 * s;
    let mut cursor_x = origin_x;
    let mut cursor_y = origin_y;

    for ch in text.chars() {
        if ch == '\n' {
            cursor_x = origin_x;
            cursor_y += line_step;
            continue;
        }
        if ch != ' ' {
            if let Some(uv) = fallback_glyph_uv(ch) {
                push_textured_clipped(
                    batch,
                    [cursor_x, cursor_y, gw, gh],
                    uv,
                    color,
                    Arc::clone(atlas),
                    HudFilterMode::Nearest,
                    clip,
                );
            }
        }
        cursor_x += advance;
    }
}

// ============================================================================
// Clipped Low-Level Quad / Border / Triangle Helpers
// ============================================================================

fn push_solid_clipped(batch: &mut HudSpriteBatch, rect: [f32; 4], color: [f32; 4], clip: [f32; 4]) {
    let [x, y, w, h] = rect;
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0
    {
        return;
    }
    let x0 = x.max(clip[0]);
    let y0 = y.max(clip[1]);
    let x1 = (x + w).min(clip[2]);
    let y1 = (y + h).min(clip[3]);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    batch.push_colored_quad(x0, y0, x1 - x0, y1 - y0, color);
}

fn push_textured_clipped(
    batch: &mut HudSpriteBatch,
    rect: [f32; 4],
    uv: [f32; 4],
    color: [f32; 4],
    texture: Arc<lhr_render::Texture>,
    filter: HudFilterMode,
    clip: [f32; 4],
) {
    let [x, y, w, h] = rect;
    if !x.is_finite()
        || !y.is_finite()
        || !w.is_finite()
        || !h.is_finite()
        || w <= 0.0
        || h <= 0.0
        || uv.iter().any(|v| !v.is_finite())
    {
        return;
    }
    let x0 = x.max(clip[0]);
    let y0 = y.max(clip[1]);
    let x1 = (x + w).min(clip[2]);
    let y1 = (y + h).min(clip[3]);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let tx0 = (x0 - x) / w;
    let ty0 = (y0 - y) / h;
    let tx1 = (x1 - x) / w;
    let ty1 = (y1 - y) / h;
    let u0 = uv[0] + (uv[2] - uv[0]) * tx0;
    let v0 = uv[1] + (uv[3] - uv[1]) * ty0;
    let u1 = uv[0] + (uv[2] - uv[0]) * tx1;
    let v1 = uv[1] + (uv[3] - uv[1]) * ty1;
    batch.push_textured_quad(
        x0,
        y0,
        x1 - x0,
        y1 - y0,
        [u0, v0],
        [u1, v1],
        color,
        texture,
        filter,
    );
}

fn stroke_rect_clipped(
    batch: &mut HudSpriteBatch,
    rect: [f32; 4],
    thickness: f32,
    color: [f32; 4],
    clip: [f32; 4],
) {
    let [x, y, w, h] = rect;
    let t = thickness.max(1.0).min(w * 0.5).min(h * 0.5);
    if w <= 0.0 || h <= 0.0 || !t.is_finite() {
        return;
    }
    push_solid_clipped(batch, [x, y, w, t], color, clip);
    push_solid_clipped(batch, [x, y + h - t, w, t], color, clip);
    let inner_h = (h - 2.0 * t).max(0.0);
    if inner_h > 0.0 {
        push_solid_clipped(batch, [x, y + t, t, inner_h], color, clip);
        push_solid_clipped(batch, [x + w - t, y + t, t, inner_h], color, clip);
    }
}

fn emit_clipped_triangle(
    batch: &mut HudSpriteBatch,
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    color: [f32; 4],
    clip: [f32; 4],
) {
    let clamp_pt = |p: [f32; 2]| -> Option<[f32; 2]> {
        if !p[0].is_finite() || !p[1].is_finite() {
            return None;
        }
        Some([p[0].clamp(clip[0], clip[2]), p[1].clamp(clip[1], clip[3])])
    };
    let (Some(a), Some(b), Some(c)) = (clamp_pt(p0), clamp_pt(p1), clamp_pt(p2)) else {
        return;
    };
    let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if area2.abs() < 0.01 {
        return;
    }
    // Emit as a degenerate 4-corner quad (`a, b, c, c`) so triangle batches coalesce cleanly.
    batch.push_colored_corners([a, b, c, c], color);
}

fn emit_triangle_left(batch: &mut HudSpriteBatch, rect: [f32; 4], color: [f32; 4], clip: [f32; 4]) {
    let [x, y, w, h] = rect;
    emit_clipped_triangle(
        batch,
        [x, y + h * 0.5],
        [x + w, y],
        [x + w, y + h],
        color,
        clip,
    );
}

fn emit_triangle_right(
    batch: &mut HudSpriteBatch,
    rect: [f32; 4],
    color: [f32; 4],
    clip: [f32; 4],
) {
    let [x, y, w, h] = rect;
    emit_clipped_triangle(batch, [x, y], [x + w, y + h * 0.5], [x, y + h], color, clip);
}

fn emit_triangle_up(batch: &mut HudSpriteBatch, rect: [f32; 4], color: [f32; 4], clip: [f32; 4]) {
    let [x, y, w, h] = rect;
    emit_clipped_triangle(
        batch,
        [x + w * 0.5, y],
        [x + w, y + h],
        [x, y + h],
        color,
        clip,
    );
}

fn emit_triangle_down(batch: &mut HudSpriteBatch, rect: [f32; 4], color: [f32; 4], clip: [f32; 4]) {
    let [x, y, w, h] = rect;
    emit_clipped_triangle(batch, [x, y], [x + w, y], [x + w * 0.5, y + h], color, clip);
}

// ============================================================================
// Retail `.mnu` Layout Extraction & Text Utilities
// ============================================================================

fn valid_window_rect(rect: [f32; 4]) -> bool {
    rect.iter().all(|v| v.is_finite())
        && rect[2] >= 40.0
        && rect[3] >= 40.0
        && rect[2] <= MENU_DESIGN_WIDTH
        && rect[3] <= MENU_DESIGN_HEIGHT
}

fn valid_child_rect(rect: [f32; 4]) -> bool {
    rect.iter().all(|v| v.is_finite())
        && rect[2] >= 0.0
        && rect[3] >= 0.0
        && rect[2] <= MENU_DESIGN_WIDTH
        && rect[3] <= MENU_DESIGN_HEIGHT
}

fn find_window_rect(
    def: Option<&MenuDefinition>,
    target_id: Option<u32>,
    fallback: [f32; 4],
) -> [f32; 4] {
    let Some(def) = def else {
        return fallback;
    };
    if let Some(id) = target_id {
        if let Some(item) = def.items.iter().find(|it| {
            !it.is_upup() && it.kind == *b"dniw" && it.id == id && valid_window_rect(it.rect)
        }) {
            return item.rect;
        }
    }
    def.items
        .iter()
        .find(|it| !it.is_upup() && it.kind == *b"dniw" && valid_window_rect(it.rect))
        .map_or(fallback, |it| it.rect)
}

fn find_secondary_window_after_upup(def: Option<&MenuDefinition>, fallback: [f32; 4]) -> [f32; 4] {
    let Some(def) = def else {
        return fallback;
    };
    let mut after_upup = false;
    for item in &def.items {
        if item.is_upup() {
            after_upup = true;
            continue;
        }
        if after_upup && item.kind == *b"dniw" && valid_window_rect(item.rect) {
            return item.rect;
        }
    }
    fallback
}

fn find_child_rect(
    def: Option<&MenuDefinition>,
    id: u32,
    kind: [u8; 4],
    fallback: [f32; 4],
) -> [f32; 4] {
    let Some(def) = def else {
        return fallback;
    };
    def.items
        .iter()
        .find(|it| !it.is_upup() && it.id == id && it.kind == kind && valid_child_rect(it.rect))
        .map_or(fallback, |it| it.rect)
}

fn compute_scroll_window(selected: usize, total: usize, visible: usize) -> usize {
    if total <= visible || visible == 0 {
        return 0;
    }
    let half = visible / 2;
    selected
        .saturating_sub(half)
        .min(total.saturating_sub(visible))
}

fn row_text_color(selected: bool, enabled: bool) -> [f32; 4] {
    if !enabled {
        COL_INK_DISABLED
    } else if selected {
        COL_INK_CRIMSON
    } else {
        COL_INK_DARK
    }
}

fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn bool_label(value: bool) -> String {
    if value {
        "Zapnuto".to_string()
    } else {
        "Vypnuto".to_string()
    }
}

fn bool_label_upper(value: bool) -> String {
    if value {
        "ZAPNUTO".to_string()
    } else {
        "VYPNUTO".to_string()
    }
}

fn aligned_x(rect_x: f32, rect_w: f32, text_w: f32, align: TextAlign) -> f32 {
    match align {
        TextAlign::Left => rect_x,
        TextAlign::Center => rect_x + (rect_w - text_w) * 0.5,
        TextAlign::Right => rect_x + (rect_w - text_w),
    }
}

fn clean_menu_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;
    for ch in raw.chars() {
        if ch == '~' || ch == '\n' || ch == '\r' || ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
        } else if !ch.is_control() {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn fit_text_to_width<F>(text: &str, max_width: f32, measure: F) -> String
where
    F: Fn(&str) -> f32,
{
    if measure(text) <= max_width || text.is_empty() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= 3 {
        return text.to_string();
    }
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push_str("...");
        if measure(&candidate) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "...".to_string()
    } else {
        let mut out: String = chars[..lo].iter().collect();
        while out.ends_with(' ') {
            out.pop();
        }
        out.push_str("...");
        out
    }
}

fn wrap_text_lines(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    if max_chars == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for word in para.split_whitespace() {
            let cur_len = current.chars().count();
            let word_len = word.chars().count();
            if cur_len == 0 {
                current.push_str(word);
            } else if cur_len + 1 + word_len <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(current);
                if lines.len() >= max_lines {
                    return lines;
                }
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
            if lines.len() >= max_lines {
                return lines;
            }
        }
    }
    lines
}

fn fallback_text_width_px(text: &str, pixel_scale: i32) -> f32 {
    let count = text.chars().count() as i32;
    if count <= 0 {
        return 0.0;
    }
    let s = pixel_scale.max(1);
    (count * 6 * s - s) as f32
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use lhr_assets::{FontGlyph, MenuItem};

    fn assert_valid_gpu_batch(batch: &HudSpriteBatch, viewport: [u32; 2]) {
        assert!(!batch.is_empty(), "expected non-empty HudSpriteBatch");
        assert!(batch.quad_count() > 0, "expected at least one quad");
        assert!(batch.run_count() > 0, "expected at least one sprite run");

        let vp_w = viewport[0] as f32;
        let vp_h = viewport[1] as f32;
        for (i, v) in batch.vertices.iter().enumerate() {
            assert!(
                v.position
                    .iter()
                    .chain(&v.uv)
                    .chain(&v.color)
                    .chain(&v.clip_circle)
                    .all(|x| x.is_finite()),
                "vertex {i} has non-finite field: {v:?}"
            );
            assert!(
                v.position[0] >= -0.01
                    && v.position[0] <= vp_w + 0.01
                    && v.position[1] >= -0.01
                    && v.position[1] <= vp_h + 0.01,
                "vertex {i} escaped viewport {:?}: {:?}",
                viewport,
                v.position
            );
        }
        for &idx in &batch.indices {
            assert!(
                (idx as usize) < batch.vertices.len(),
                "index {idx} out of bounds ({})",
                batch.vertices.len()
            );
        }
        for run in &batch.runs {
            assert!(
                run.index_range.start < run.index_range.end
                    && (run.index_range.end as usize) <= batch.indices.len(),
                "invalid run range {:?} for {} indices",
                run.index_range,
                batch.indices.len()
            );
            if let Some(ref tex) = run.texture {
                assert!(tex.width > 0 && tex.width <= 8192);
                assert!(tex.height > 0 && tex.height <= 8192);
                assert_eq!(tex.rgba.len(), (tex.width * tex.height * 4) as usize);
            }
        }
    }

    fn synthetic_asset_texture(w: u32, h: u32, rgba_pixel: [u8; 4]) -> lhr_assets::Texture {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            rgba.extend_from_slice(&rgba_pixel);
        }
        lhr_assets::Texture {
            width: w,
            height: h,
            rgba,
        }
    }

    fn synthetic_bitmap_font() -> MafiaBitmapFont {
        let mut glyphs = Vec::with_capacity(256);
        for i in 0..256u32 {
            let col = i % 16;
            let row = i / 16;
            glyphs.push(FontGlyph {
                u_left: col as f32 / 16.0,
                v_top: row as f32 / 16.0,
                u_right: (col as f32 + 0.75) / 16.0,
                width: if i == 32 { 0.0 } else { 0.6 },
            });
        }
        let metrics = FontMetrics {
            raw_header: [0; 28],
            height_scale: 1.0,
            width_scale: 1.0,
            uv_height: 1.0 / 16.0,
            tracking: 0.05,
            baseline: 0.0,
            glyphs,
        };
        let mut language_map = std::array::from_fn(|i| i as u16);
        // Simulate a Czech combining accent (e.g. 'ě' -> base 'e' + accent slot 94 + capital lift bit).
        language_map[0xEC] = (b'e' as u16) | (94u16 << 8);
        language_map[0xCC] = (b'E' as u16) | (94u16 << 8) | 0x8000;
        MafiaBitmapFont {
            metrics,
            atlas: synthetic_asset_texture(64, 64, [20, 40, 80, 220]),
            language_map,
        }
    }

    type MenuItemSpec = (u32, [u8; 4], [f32; 4], u32, u32);

    fn make_menu_def(items: Vec<MenuItemSpec>) -> MenuDefinition {
        MenuDefinition {
            version: 1,
            reserved: 0,
            items: items
                .into_iter()
                .map(|(id, kind, rect, text_id, style)| MenuItem {
                    id,
                    kind,
                    rect,
                    text_id,
                    style,
                })
                .collect(),
        }
    }

    fn synthetic_retail_catalog() -> RetailMenuCatalog {
        let font = synthetic_bitmap_font();
        let assets = MafiaHudAssets {
            int_hud: Some(synthetic_asset_texture(16, 16, [200, 120, 60, 255])),
            police_icons: Some(synthetic_asset_texture(16, 16, [180, 160, 40, 255])),
            menu_paper: Some(synthetic_asset_texture(32, 32, [224, 206, 170, 255])),
            menu_header: Some(synthetic_asset_texture(32, 16, [120, 28, 22, 255])),
            font_hud: Some(font.clone()),
            font_menu: Some(font.clone()),
            font_title: Some(font),
            ..MafiaHudAssets::default()
        };
        let mut catalog = RetailMenuCatalog::from_assets(Some(&assets));
        catalog.gamemenu = Some(make_menu_def(vec![
            (1, *b"dniw", [55.0, 60.0, 217.0, 190.0], 140, 0x0f00_00b2),
            (102, *b"meti", [0.0, 10.0, 217.0, 30.0], 141, 0x0f00_00b1),
        ]));
        catalog.optionsa = Some(make_menu_def(vec![
            (2, *b"dniw", [170.0, 20.0, 460.0, 540.0], 205, 0x001f_0032),
            (6, *b"enil", [10.0, 55.0, 440.0, 0.0], 0, 0x00ff_0030),
        ]));
        catalog.optionsc1 = Some(make_menu_def(vec![
            (2, *b"dniw", [125.0, 20.0, 550.0, 550.0], 215, 0x00ff_0032),
            (201, *b"cdiv", [165.0, 50.0, 180.0, 18.0], 0, 0x00ff_0030),
        ]));
        catalog.waitforvid = Some(make_menu_def(vec![(
            1,
            *b"dniw",
            [270.0, 100.0, 360.0, 190.0],
            180,
            0x00ff_00b2,
        )]));
        catalog.setcontroltovid = Some(make_menu_def(vec![(
            1,
            *b"dniw",
            [270.0, 100.0, 360.0, 190.0],
            185,
            0x00ff_00b2,
        )]));
        catalog.loadgame = Some(make_menu_def(vec![
            (3, *b"cniw", [0.0, 0.0, 800.0, 600.0], 172, 0x0f00_0032),
            (2, *b"dniw", [307.0, 40.0, 450.0, 519.0], 171, 0x0f00_0032),
            (4, *b"sniw", [10.0, 17.0, 431.0, 422.0], 0, 0x0f00_0030),
            (5, *b"pupu", [0.0, 600.0, 800.0, 600.0], 173, 0x0f00_0032),
            (1001, *b"dniw", [40.0, 397.0, 217.0, 163.0], 0, 0x0f00_0030),
        ]));
        catalog.profileselect = Some(make_menu_def(vec![(
            3,
            *b"dniw",
            [285.0, 170.0, 230.0, 180.0],
            120,
            0x0f00_00b2,
        )]));
        catalog.profilecreate = Some(make_menu_def(vec![
            (1, *b"dniw", [260.0, 220.0, 280.0, 160.0], 127, 0x0f00_00b2),
            (11, *b"tide", [15.0, 15.0, 250.0, 35.0], 100, 0x0f00_0030),
        ]));
        catalog.profiledelete = Some(make_menu_def(vec![(
            3,
            *b"dniw",
            [285.0, 170.0, 230.0, 180.0],
            125,
            0x0f00_00b2,
        )]));
        catalog.carcyclopedia = Some(make_menu_def(vec![
            (123, *b"cniw", [0.0, 0.0, 800.0, 600.0], 0, 0x0f00_0030),
            (5, *b"txts", [30.0, 30.0, 200.0, 30.0], 550, 0x0f00_0131),
            (6, *b"enil", [30.0, 65.0, 300.0, 0.0], 0, 0x0f00_0330),
            (21, *b"pupu", [0.0, 0.0, 100.0, 100.0], 1, 0x0f00_0030),
        ]));
        catalog
    }

    #[test]
    fn catalog_fallback_and_synthetic_font_mask_conversion() {
        let fb = RetailMenuCatalog::fallback();
        assert_eq!(fb.loaded_menu_count(), 0);
        assert_eq!(fb.white_1x1.rgba, [255, 255, 255, 255]);
        assert_eq!(fb.fallback_font_5x7.width, FALLBACK_FONT_ATLAS_WIDTH);
        assert_eq!(fb.fallback_font_5x7.height, FALLBACK_FONT_ATLAS_HEIGHT);
        assert!(fb.menu_paper.is_none());
        assert!(fb.resolved_menu_font().is_none());

        let retail = synthetic_retail_catalog();
        assert_eq!(retail.loaded_menu_count(), 10);
        assert!(retail.definition("loadgame").is_some());
        assert!(retail.menu_paper.is_some());
        assert!(retail.menu_header.is_some());
        // White-RGB+alpha conversion strips source tint RGB while keeping alpha intact.
        let font = retail.resolved_title_font().expect("font_title present");
        assert_eq!(&font.atlas.rgba[0..4], &[255, 255, 255, 220]);
    }

    #[test]
    fn all_six_builders_emit_valid_clipped_batches_for_retail_and_fallback() {
        let catalogs = [
            ("fallback", RetailMenuCatalog::fallback()),
            ("retail", synthetic_retail_catalog()),
        ];
        let viewports = [[1280, 720], [800, 600], [64, 64]];

        let pause_view = MenuPauseView {
            disabled_indices: vec![4],
            ..MenuPauseView::czech_default(1)
        };
        let options = GameOptions::default();
        let options_main = MenuOptionsView::from_game_options(&options, 0, true);
        assert_eq!(
            options_main.rows.len(),
            crate::game_options::OPTIONS_MENU_EXTENDED_ITEM_COUNT
        );
        let mut options_controls = MenuOptionsView::from_game_options(
            &options,
            crate::game_options::OPTIONS_ROW_CONTROLS_SUBMENU,
            true,
        );
        options_controls.controls_submenu = Some(MenuControlsView::from_key_bindings(
            &options.key_bindings,
            4,
        ));
        options_controls.rebind_prompt = Some(MenuRebindPromptView::for_action(
            BindableAction::Fire,
            "MouseLeft",
        ));
        let mut options_conflict = MenuOptionsView::from_game_options(
            &options,
            crate::game_options::OPTIONS_ROW_CONTROLS_SUBMENU,
            true,
        );
        options_conflict.controls_submenu = Some(MenuControlsView::from_key_bindings(
            &options.key_bindings,
            6,
        ));
        options_conflict.conflict_prompt = Some(MenuConflictPromptView::for_conflict(
            BindableAction::Interact,
            BindableAction::Reload,
            "KeyR",
            true,
        ));

        let load_view = MenuLoadGameView {
            title: "NAHRÁT HRU — Tommy".to_string(),
            profile_name: "Tommy".to_string(),
            slots: vec![
                MenuLoadGameSlotView {
                    label: "Autosave — Běžná rutina".to_string(),
                    mission_name: "Mise 04: Běžná rutina".to_string(),
                    occupied: true,
                    health_pct: Some(85),
                    cash_usd: Some(500),
                    timestamp_label: "12.05.1932 14:20".to_string(),
                    play_time_label: "1h 12m".to_string(),
                },
                MenuLoadGameSlotView {
                    label: "Slot 1 — Prázdný".to_string(),
                    mission_name: String::new(),
                    occupied: false,
                    health_pct: None,
                    cash_usd: None,
                    timestamp_label: String::new(),
                    play_time_label: String::new(),
                },
            ],
            include_back_row: true,
            selected_index: 0,
            status_message: Some("Vybrán Autosave".to_string()),
            footer_hint: "Enter: Načíst  |  Del: Smazat  |  Esc: Zpět".to_string(),
        };

        let profile_create_view = MenuProfileSelectView {
            title: "VÝBĚR PROFILU".to_string(),
            profiles: vec!["Tommy".to_string(), "Paulie".to_string(), "Sam".to_string()],
            active_profile_index: Some(0),
            selected_index: 1,
            include_create_row: true,
            modal: Some(MenuProfileModalView::CreateOrRename {
                title: "NOVÝ PROFIL".to_string(),
                input_buffer: "Vincenzo".to_string(),
                caret_visible: true,
                confirm_label: "Vytvořit".to_string(),
                cancel_label: "Zrušit".to_string(),
                selected_button: 0,
            }),
            status_message: None,
            footer_hint: "Enter: Vybrat  |  N: Nový  |  Del: Smazat".to_string(),
        };
        let profile_delete_view = MenuProfileSelectView {
            modal: Some(MenuProfileModalView::ConfirmDelete {
                title: "SMAZAT PROFIL".to_string(),
                target_profile_name: "Paulie".to_string(),
                prompt_text: "Opravdu smazat tento profil?".to_string(),
                confirm_selected: false,
            }),
            ..profile_create_view.clone()
        };

        let carc_view = MenuCarcyclopediaView {
            car_name: "Bolt Ace Tudor".to_string(),
            manufacturer_class: "Bolt  |  Lidový vůz".to_string(),
            index_label: "1 / 83".to_string(),
            color_count: 5,
            description_lines: vec![
                "Kultovní dvoudveřový vůz konce dvacátých let v ulicích Lost Heaven.".to_string(),
            ],
            auto_rotate: true,
            footer_hint: "[<- / ->] Další vůz   [R] Otáčení   [Esc] Zpět".to_string(),
        };

        let credits_view = MenuCreditsView {
            header: "AUTOŘI — MAFIA".to_string(),
            lines: vec![
                MenuCreditsLineView {
                    credit_type: CREDIT_HEADING,
                    y: 40.0,
                    title: "MAFIA — THE CITY OF LOST HEAVEN".to_string(),
                    text: String::new(),
                    text2: String::new(),
                },
                MenuCreditsLineView {
                    credit_type: CREDIT_TITLE_BESIDE,
                    y: 120.0,
                    title: "REŽIE".to_string(),
                    text: "Daniel Vávra".to_string(),
                    text2: String::new(),
                },
                MenuCreditsLineView {
                    credit_type: CREDIT_TWO_NAMES,
                    y: 180.0,
                    title: String::new(),
                    text: "Tommy Angelo".to_string(),
                    text2: "Paulie Lombardo".to_string(),
                },
                MenuCreditsLineView {
                    credit_type: CREDIT_TITLE_NAME,
                    y: 250.0,
                    title: "HUDBA".to_string(),
                    text: "Vladimír Šimůnek".to_string(),
                    text2: String::new(),
                },
                MenuCreditsLineView {
                    credit_type: CREDIT_NAME,
                    y: 950.0, // Off-screen below clip region; must be culled cleanly.
                    title: String::new(),
                    text: "Mimo obrazovku".to_string(),
                    text2: String::new(),
                },
            ],
            scroll_y: 0.0,
            total_height: 1100.0,
            footer_hint: "[Šipky] Posun   [Esc / Enter] Zpět".to_string(),
        };

        for (label, catalog) in &catalogs {
            for vp in viewports {
                let b_pause = build_pause_menu_gpu_batch(catalog, &pause_view, vp);
                assert_valid_gpu_batch(&b_pause, vp);

                let b_opts = build_options_gpu_batch(catalog, &options_main, vp);
                assert_valid_gpu_batch(&b_opts, vp);

                let b_ctrl = build_options_gpu_batch(catalog, &options_controls, vp);
                assert_valid_gpu_batch(&b_ctrl, vp);

                let b_conf = build_options_gpu_batch(catalog, &options_conflict, vp);
                assert_valid_gpu_batch(&b_conf, vp);

                let b_load = build_load_game_gpu_batch(catalog, &load_view, vp);
                assert_valid_gpu_batch(&b_load, vp);

                let b_prof_create =
                    build_profile_select_gpu_batch(catalog, &profile_create_view, vp);
                assert_valid_gpu_batch(&b_prof_create, vp);

                let b_prof_delete =
                    build_profile_select_gpu_batch(catalog, &profile_delete_view, vp);
                assert_valid_gpu_batch(&b_prof_delete, vp);

                let b_carc = build_carcyclopedia_gpu_batch(catalog, &carc_view, vp);
                assert_valid_gpu_batch(&b_carc, vp);

                let b_cred = build_credits_gpu_batch(catalog, &credits_view, vp);
                assert_valid_gpu_batch(&b_cred, vp);

                if *label == "retail" && vp == [1280, 720] {
                    // Retail builds must bind the pre-converted paper/header/font Arc textures.
                    let has_paper = b_pause.runs.iter().any(|r| {
                        r.texture
                            .as_ref()
                            .zip(catalog.menu_paper.as_ref())
                            .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
                    });
                    let has_header = b_pause.runs.iter().any(|r| {
                        r.texture
                            .as_ref()
                            .zip(catalog.menu_header.as_ref())
                            .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
                    });
                    assert!(has_paper, "retail pause menu must emit papir3.tga run");
                    assert!(has_header, "retail pause menu must emit papir5a.tga run");
                }
            }
        }
    }

    #[test]
    fn degenerate_viewports_and_nonfinite_inputs_stay_safe() {
        let catalog = RetailMenuCatalog::fallback();
        let pause = MenuPauseView::czech_default(999);
        assert!(build_pause_menu_gpu_batch(&catalog, &pause, [0, 720]).is_empty());
        assert!(build_pause_menu_gpu_batch(&catalog, &pause, [1280, 0]).is_empty());

        let opts = GameOptions {
            music_volume: f32::NAN,
            sfx_volume: f32::INFINITY,
            ..GameOptions::default()
        };
        let opts_view = MenuOptionsView::from_game_options(&opts, 999, true);
        let b_opts = build_options_gpu_batch(&catalog, &opts_view, [1280, 720]);
        assert_valid_gpu_batch(&b_opts, [1280, 720]);

        let controls = MenuControlsView::from_key_bindings(&opts.key_bindings, 0);
        let b_ctrl = build_controls_gpu_batch(&catalog, &controls, None, None, [1280, 720]);
        assert_valid_gpu_batch(&b_ctrl, [1280, 720]);

        let credits_nan = MenuCreditsView {
            header: "AUTOŘI".to_string(),
            lines: vec![
                MenuCreditsLineView {
                    credit_type: CREDIT_HEADING,
                    y: f32::NAN,
                    title: "Bad".to_string(),
                    text: String::new(),
                    text2: String::new(),
                },
                MenuCreditsLineView {
                    credit_type: CREDIT_NAME,
                    y: 100.0,
                    title: String::new(),
                    text: "Good".to_string(),
                    text2: String::new(),
                },
            ],
            scroll_y: f32::NAN,
            total_height: f32::INFINITY,
            footer_hint: "Esc".to_string(),
        };
        let b_cred = build_credits_gpu_batch(&catalog, &credits_nan, [1280, 720]);
        assert_valid_gpu_batch(&b_cred, [1280, 720]);
    }

    #[test]
    fn loadgame_pupu_separator_anchors_secondary_preview_window() {
        let retail = synthetic_retail_catalog();
        let preview =
            find_secondary_window_after_upup(retail.loadgame.as_ref(), [0.0, 0.0, 100.0, 100.0]);
        assert_eq!(preview, [40.0, 397.0, 217.0, 163.0]);
    }

    #[test]
    fn credits_scrolling_shifts_and_clips_lines_inside_body() {
        let catalog = RetailMenuCatalog::fallback();
        let mut view = MenuCreditsView {
            header: "AUTOŘI".to_string(),
            lines: vec![MenuCreditsLineView {
                credit_type: CREDIT_HEADING,
                y: 220.0,
                title: "LOST HEAVEN".to_string(),
                text: String::new(),
                text2: String::new(),
            }],
            scroll_y: 0.0,
            total_height: 800.0,
            footer_hint: "Esc".to_string(),
        };
        let b0 = build_credits_gpu_batch(&catalog, &view, [800, 600]);
        view.scroll_y = 60.0;
        let b1 = build_credits_gpu_batch(&catalog, &view, [800, 600]);
        view.scroll_y = 900.0; // Scrolled completely above the body viewport.
        let b_culled = build_credits_gpu_batch(&catalog, &view, [800, 600]);

        assert_valid_gpu_batch(&b0, [800, 600]);
        assert_valid_gpu_batch(&b1, [800, 600]);
        assert_valid_gpu_batch(&b_culled, [800, 600]);
        assert_ne!(b0.vertices, b1.vertices);
        assert!(
            b_culled.quad_count() < b0.quad_count(),
            "off-screen scrolled credit line should be culled ({} vs {})",
            b_culled.quad_count(),
            b0.quad_count()
        );
    }

    #[test]
    fn fallback_5x7_glyphs_include_equals_asterisk_backslash_and_backquote() {
        let atlas = bake_fallback_font_5x7_atlas();
        for ch in ['=', '*', '\\', '`'] {
            let bitmap = glyph_5x7(ch);
            assert!(
                bitmap.iter().any(|&row| row != 0),
                "5x7 fallback bitmap for '{ch}' must be non-empty"
            );
            assert!(
                fallback_glyph_uv(ch).is_some(),
                "5x7 fallback UV for '{ch}' must resolve"
            );
            let idx = (ch as u32) - 32;
            let col = idx % FALLBACK_CELL_COLS;
            let row = idx / FALLBACK_CELL_COLS;
            let cell_x = col * FALLBACK_CELL_W + FALLBACK_GLYPH_PAD_X;
            let cell_y = row * FALLBACK_CELL_H + FALLBACK_GLYPH_PAD_Y;
            let mut lit_pixels = 0usize;
            for ry in 0..FALLBACK_GLYPH_H {
                for cx in 0..FALLBACK_GLYPH_W {
                    let offset = (((cell_y + ry) * atlas.width + (cell_x + cx)) as usize) * 4;
                    if atlas.rgba[offset + 3] == 255 {
                        lit_pixels += 1;
                    }
                }
            }
            assert!(
                lit_pixels > 0,
                "baked 5x7 atlas cell for '{ch}' must contain opaque pixels"
            );
        }
        assert_ne!(glyph_5x7('`'), glyph_5x7('\''));
        assert_ne!(glyph_5x7('\\'), glyph_5x7('/'));
    }

    #[test]
    fn emit_gpu_text_clips_to_padded_rect_and_centers_nonzero_baseline_font() {
        let xf = DesignTransform::new([800, 600]).expect("valid viewport");
        let catalog = RetailMenuCatalog::fallback();
        let mut raw_font = synthetic_bitmap_font();
        raw_font.metrics.baseline = 0.35;
        let gpu_font = GpuBitmapFont::from_mafia_font(&raw_font).expect("valid synthetic font");

        // Nonzero metrics.baseline must not shift vertically centered glyph quads off-center.
        let mut centered_batch = HudSpriteBatch::new();
        let rect = [40.0, 50.0, 120.0, 32.0];
        let _ = emit_gpu_text(
            &mut centered_batch,
            &catalog,
            Some(&gpu_font),
            &xf,
            rect,
            "A",
            16.0,
            TextAlign::Center,
            COL_INK_DARK,
            false,
            xf.viewport_clip(),
        );
        assert!(!centered_batch.vertices.is_empty());
        let min_y = centered_batch
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::INFINITY, f32::min);
        let max_y = centered_batch
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((min_y - 58.0).abs() < 1e-3, "min_y={min_y}");
        assert!((max_y - 74.0).abs() < 1e-3, "max_y={max_y}");

        // Narrow cell labels (with drop shadow) stay clipped inside rect padded by 2 px.
        let narrow = [100.0, 40.0, 10.0, 20.0];
        for font_opt in [Some(&gpu_font), None] {
            let mut narrow_batch = HudSpriteBatch::new();
            let _ = emit_gpu_text(
                &mut narrow_batch,
                &catalog,
                font_opt,
                &xf,
                narrow,
                "Velmi dlouhý název klávesy",
                14.0,
                TextAlign::Left,
                COL_INK_DARK,
                true,
                xf.viewport_clip(),
            );
            assert!(!narrow_batch.vertices.is_empty());
            for v in &narrow_batch.vertices {
                assert!(
                    v.position[0] >= narrow[0] - 2.0 - 1e-3
                        && v.position[0] <= narrow[0] + narrow[2] + 2.0 + 1e-3,
                    "x escaped padded cell: {:?}",
                    v.position
                );
                assert!(
                    v.position[1] >= narrow[1] - 2.0 - 1e-3
                        && v.position[1] <= narrow[1] + narrow[3] + 2.0 + 1e-3,
                    "y escaped padded cell: {:?}",
                    v.position
                );
            }
        }
    }

    #[test]
    fn freeride_setup_gpu_batch_emits_valid_nonempty_sprites() {
        let view = MenuFreerideSetupView {
            map_label: "Město — Den",
            car_label: "Bolt Ace",
            location_label: "Malá Itálie",
            traffic_pct: 80,
            pedestrians_pct: 60,
            police_pct: 40,
            selected_index: 6,
        };
        for catalog in [RetailMenuCatalog::fallback(), synthetic_retail_catalog()] {
            for vp in [[1280, 720], [800, 600], [64, 64]] {
                let batch = build_freeride_setup_gpu_batch(&catalog, &view, vp);
                assert!(!batch.is_empty());
                assert_valid_gpu_batch(&batch, vp);
            }
            assert!(build_freeride_setup_gpu_batch(&catalog, &view, [0, 600]).is_empty());
        }
    }

    #[test]
    fn parchment_paper_uses_warm_sepia_tint_and_main_menu_renderer_pads_long_labels() {
        let retail = synthetic_retail_catalog();
        let pause = MenuPauseView::czech_default(0);
        let batch = build_pause_menu_gpu_batch(&retail, &pause, [1280, 720]);
        let paper_run = batch
            .runs
            .iter()
            .find(|r| {
                r.texture
                    .as_ref()
                    .zip(retail.menu_paper.as_ref())
                    .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
            })
            .expect("papir3.tga run present");
        let first_idx = batch.indices[paper_run.index_range.start as usize] as usize;
        let first_vert = batch.vertices[first_idx];
        assert_eq!(first_vert.color, COL_PARCHMENT_PAPER_TINT);

        // Shrink-to-fit font sizing keeps long labels comfortably within padded bounds.
        assert!((compute_fitted_text_font_height(120.0, 20.0, 180.0) - 20.0).abs() < 1e-5);
        let shrunk = compute_fitted_text_font_height(240.0, 20.0, 180.0);
        assert!((shrunk - 15.0).abs() < 1e-4, "shrunk={shrunk}");

        // MainMenuParchmentRenderer tints white papir3 pixels warm sepia [0.95, 0.90, 0.80, 0.96].
        let def = make_menu_def(vec![
            (1, *b"dniw", [40.0, 40.0, 217.0, 353.0], 1, 0),
            (
                crate::main_menu::MAINMENU_ITEM_NEW_GAME,
                *b"ttub",
                [0.0, 10.0, 217.0, 26.0],
                2,
                0,
            ),
            (
                crate::main_menu::MAINMENU_ITEM_CARCYCLOPEDIA,
                *b"ttub",
                [0.0, 42.0, 217.0, 26.0],
                3,
                0,
            ),
        ]);
        let white_paper = lhr_assets::Texture {
            width: 4,
            height: 4,
            rgba: vec![255; 4 * 4 * 4],
        };
        let renderer = MainMenuParchmentRenderer::from_parts(
            def,
            vec![
                "Hlavní menu:".to_string(),
                "Nová hra".to_string(),
                "Auto encyklopedie".to_string(),
            ],
            Some(white_paper.clone()),
            Some(white_paper),
            Some(synthetic_bitmap_font()),
            Some(synthetic_bitmap_font()),
        );
        let tex = renderer.render(crate::main_menu::MAINMENU_ITEM_NEW_GAME, true);
        assert_eq!((tex.width, tex.height), (800, 600));
        // Sample interior of parchment body far below items (x=150, y=300).
        let idx = (300 * 800 + 150) * 4;
        let [r, g, b, a] = [
            tex.rgba[idx],
            tex.rgba[idx + 1],
            tex.rgba[idx + 2],
            tex.rgba[idx + 3],
        ];
        assert!(
            r > g && g > b,
            "parchment must be warm sepia, got [{r},{g},{b},{a}]"
        );
        assert!((r as i32 - 242).abs() <= 2, "expected ~242 R, got {r}");
        assert!((g as i32 - 230).abs() <= 2, "expected ~230 G, got {g}");
        assert!((b as i32 - 204).abs() <= 2, "expected ~204 B, got {b}");
        assert!(a >= 240, "expected ~245 A, got {a}");
    }

    #[test]
    fn carcyclopedia_specs_parser_and_compact_button_layout() {
        let lines = vec![
            "Hmotnost: 980 kg~Výkon: 45 k~Max. rychlost: 112 km/h".to_string(),
            "Motor: řadový 4-válec".to_string(),
            "Zdvihový objem: 3285 ccm".to_string(),
            "Převodovka: 3-stupňová".to_string(),
            "Kultovní vůz konce dvacátých let v ulicích Lost Heaven.".to_string(),
        ];
        let parsed = parse_carcyclopedia_specs(&lines);
        assert_eq!(parsed.specs.len(), 6);
        assert_eq!(parsed.specs[0].label, "Hmotnost");
        assert_eq!(parsed.specs[0].value, "980 kg");
        assert_eq!(parsed.specs[2].label, "Max. rychlost");
        assert_eq!(parsed.specs[4].label, "Zdvihový objem");
        assert_eq!(parsed.specs[5].label, "Převodovka");
        assert_eq!(parsed.narrative_lines.len(), 1);

        let view = MenuCarcyclopediaView {
            car_name: "Bolt Ace Tudor".to_string(),
            manufacturer_class: "Bolt  |  Lidový vůz".to_string(),
            index_label: "2 / 62".to_string(),
            color_count: 5,
            description_lines: lines,
            auto_rotate: true,
            footer_hint: "Šipky: Vůz  |  Kolečko: Zoom  |  Esc: Zpět".to_string(),
        };

        let vp = [1280, 720];
        let rects = compute_carcyclopedia_button_rects(&view, vp).expect("valid layout");
        let [px, py, pw, ph] = rects.plate;
        // Compact structured card avoids stretching across the entire height needlessly.
        assert!(ph < vp[1] as f32 * 0.92, "plate_h={ph}");
        // All 4 buttons lie strictly inside plate and above the footer, non-overlapping.
        for btn in [rects.prev, rects.next, rects.rotate, rects.back] {
            assert!(btn[0] >= px && btn[0] + btn[2] <= px + pw);
            assert!(btn[1] >= py && btn[1] + btn[3] < rects.footer[1]);
        }
        assert!(rects.prev[0] + rects.prev[2] < rects.next[0]);
        assert!(rects.prev[1] + rects.prev[3] < rects.rotate[1]);
        // Footer is comfortably padded above bottom border (zero clipping).
        assert!(
            rects.footer[1] + rects.footer[3] <= py + ph - 4.0,
            "footer must sit comfortably above bottom border"
        );

        let center = |r: [f32; 4]| [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5];
        assert_eq!(
            hit_test_carcyclopedia_button(&view, center(rects.prev), vp),
            Some(CarcyclopediaButton::PrevCar)
        );
        assert_eq!(
            hit_test_carcyclopedia_button(&view, center(rects.next), vp),
            Some(CarcyclopediaButton::NextCar)
        );
        assert_eq!(
            hit_test_carcyclopedia_button(&view, center(rects.rotate), vp),
            Some(CarcyclopediaButton::ToggleRotate)
        );
        assert_eq!(
            hit_test_carcyclopedia_button(&view, center(rects.back), vp),
            Some(CarcyclopediaButton::Back)
        );
        assert_eq!(hit_test_carcyclopedia_button(&view, [5.0, 5.0], vp), None);

        let catalog = synthetic_retail_catalog();
        let batch = build_carcyclopedia_gpu_batch(&catalog, &view, vp);
        assert_valid_gpu_batch(&batch, vp);
    }

    #[test]
    fn all_czech_submenu_builders_stay_in_bounds_with_sepia_tint_and_shrink_to_fit_footer() {
        let catalog = synthetic_retail_catalog();
        let options = GameOptions::default();
        let options_view = MenuOptionsView::from_game_options(&options, 3, true);
        let controls_view = MenuControlsView::from_key_bindings(&options.key_bindings, 4);
        let rebind_view = MenuRebindPromptView::for_action(BindableAction::Interact, "E");
        let conflict_view = MenuConflictPromptView::for_conflict(
            BindableAction::Reload,
            BindableAction::Interact,
            "E",
            true,
        );
        let load_view = MenuLoadGameView {
            title: "NAČÍST ULOŽENOU POZICI".to_string(),
            profile_name: "Tommy Angelo".to_string(),
            slots: vec![
                MenuLoadGameSlotView {
                    label: "01 — Nabídka, která se neodmítá".to_string(),
                    occupied: true,
                    mission_name: "Nabídka, která se neodmítá".to_string(),
                    timestamp_label: "12.05.1930  21:40".to_string(),
                    play_time_label: "Herní čas: 02:14".to_string(),
                    health_pct: Some(85),
                    cash_usd: Some(450),
                },
                MenuLoadGameSlotView {
                    label: "02 — Prázdná pozice".to_string(),
                    occupied: false,
                    mission_name: String::new(),
                    timestamp_label: String::new(),
                    play_time_label: String::new(),
                    health_pct: None,
                    cash_usd: None,
                },
            ],
            selected_index: 0,
            include_back_row: true,
            status_message: Some("Vyberte uloženou pozici".to_string()),
            footer_hint: "Enter: Načíst  |  Del: Smazat  |  Esc: Zpět".to_string(),
        };
        let profile_view = MenuProfileSelectView {
            title: "SPRÁVA PROFILŮ HRÁČE".to_string(),
            profiles: vec![
                "Tommy Angelo — Lost Heaven".to_string(),
                "Paulie Lombardo".to_string(),
            ],
            active_profile_index: Some(0),
            selected_index: 0,
            include_create_row: true,
            status_message: None,
            footer_hint: "Enter: Aktivovat  |  N: Nový  |  Del: Smazat  |  Esc: Zpět".to_string(),
            modal: None,
        };
        let freeride_view = MenuFreerideSetupView {
            map_label: "Město — Den (Malá Itálie)",
            car_label: "Trautenberg Model J Cabrio",
            location_label: "Salieriho bar — Malá Itálie",
            traffic_pct: 75,
            pedestrians_pct: 60,
            police_pct: 50,
            selected_index: 1,
        };
        let carc_view = MenuCarcyclopediaView {
            car_name: "Trautenberg Model J".to_string(),
            manufacturer_class: "Trautenberg  |  Luxusní limuzína".to_string(),
            index_label: "14 / 62".to_string(),
            color_count: 6,
            description_lines: vec![
                "Hmotnost: 1980 kg".to_string(),
                "Výkon: 120 k".to_string(),
                "Max. rychlost: 145 km/h".to_string(),
                "Motor: řadový 8-válec".to_string(),
                "Zdvihový objem: 5400 ccm".to_string(),
                "Převodovka: 3-stupňová".to_string(),
            ],
            auto_rotate: true,
            footer_hint:
                "Šipky / A-D: Vůz | LMB tažení: Otáčení | Kolečko: Zoom | R: Auto | Esc: Zpět"
                    .to_string(),
        };

        let paper_tex = catalog.menu_paper.as_ref().expect("paper tex");
        for vp in [[1280, 720], [1024, 768]] {
            let batches = [
                ("pause", build_pause_menu_gpu_batch(&catalog, &MenuPauseView::czech_default(1), vp)),
                ("options", build_options_gpu_batch(&catalog, &options_view, vp)),
                (
                    "controls",
                    build_controls_gpu_batch(
                        &catalog,
                        &controls_view,
                        Some(&rebind_view),
                        Some(&conflict_view),
                        vp,
                    ),
                ),
                ("load_game", build_load_game_gpu_batch(&catalog, &load_view, vp)),
                ("profile_select", build_profile_select_gpu_batch(&catalog, &profile_view, vp)),
                ("freeride", build_freeride_setup_gpu_batch(&catalog, &freeride_view, vp)),
                ("carcyclopedia", build_carcyclopedia_gpu_batch(&catalog, &carc_view, vp)),
            ];
            for (name, batch) in batches {
                assert!(!batch.is_empty(), "{name} at {vp:?} must emit sprites");
                assert_valid_gpu_batch(&batch, vp);
                // Every papir3.tga panel must carry the consistent warm sepia tint.
                let mut found_paper = false;
                for run in &batch.runs {
                    if run.texture.as_ref().is_some_and(|t| Arc::ptr_eq(t, paper_tex)) {
                        found_paper = true;
                        let vidx = batch.indices[run.index_range.start as usize] as usize;
                        assert_eq!(
                            batch.vertices[vidx].color, COL_PARCHMENT_PAPER_TINT,
                            "{name} at {vp:?}: papir3.tga must use COL_PARCHMENT_PAPER_TINT"
                        );
                    }
                }
                assert!(found_paper, "{name} at {vp:?} must render papir3.tga panel");
            }

            // Carcyclopedia compact height fits 6 specs + 2x2 buttons tightly within 46%..=78% viewport height.
            let rects = compute_carcyclopedia_button_rects(&carc_view, vp).expect("carc rects");
            let plate_h = rects.plate[3];
            assert!(
                plate_h >= vp[1] as f32 * 0.45 && plate_h <= vp[1] as f32 * 0.785,
                "carcyclopedia plate_h={plate_h} out of compact 46%..=78% band at {vp:?}"
            );
            // Long Czech footer fits inside footer width via shrink-to-fit with zero ellipsis.
            let hud_font = catalog.resolved_hud_font().expect("hud font");
            let footer_avail_w = (rects.footer[2] - 8.0).max(8.0);
            let base_fh = 12.5;
            let fitted_fh = compute_fitted_text_font_height(
                hud_font.measure_width_px(&carc_view.footer_hint, base_fh),
                base_fh,
                footer_avail_w,
            );
            assert!(
                hud_font.measure_width_px(&carc_view.footer_hint, fitted_fh) <= footer_avail_w + 1.0,
                "long Czech Carcyclopedia footer must shrink to fit cleanly at {vp:?}"
            );
        }
    }
}
