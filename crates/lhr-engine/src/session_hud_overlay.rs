//! Live 1930s Mafia HUD overlay renderer and session telemetry bridge.
//!
//! Provides two complementary `#![forbid(unsafe_code)]` rendering paths:
//! 1. **GPU 2D overlay builder**: [`build_hud_overlay_vertices`],
//!    [`hud_quad_to_render_mesh`], [`push_hud_overlay_to_batch`] (for
//!    [`lhr_render::OrderedScreenBatch`]), plus [`build_hud_overlay_texture`] /
//!    [`build_hud_overlay_mesh`] for uploading a single fullscreen RGBA8 overlay
//!    texture via `Renderer::update_texture` + `render_scene_frame_with_overlay`.
//! 2. **Direct RGBA8 software HUD compositor**: [`composite_hud_rgba8`] and
//!    [`composite_hud_on_png`] for compositing the 1930s brass/cream/crimson
//!    Mafia HUD directly onto RGBA8 framebuffers or PNG screenshots with zero
//!    external crate additions.

#![forbid(unsafe_code)]

mod objectives;
mod race;

use crate::actor_world::{ActorSource, ActorVtable};
use crate::frame_lookup::ModelFrameLookup;
use crate::frame_transform::{frm_wmat_valid, FrameKey};
use crate::game_housekeeping::StagedSubtitle;
use crate::mafia_hud_assets::{
    blit_rotated_map_disc, blit_texture_region, MafiaBitmapFont, MafiaHudAssets,
};
use crate::mission_load_session::MissionLoadSession;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

/// Default world radius (in meters) mapped onto the circular mini-radar disc.
pub const RADAR_WORLD_RANGE_METERS: f32 = 120.0;

/// Visual classification for a world-space contact drawn on the circular
/// mini-radar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadarBlipKind {
    /// Mission-tracked vehicle (`IndicatorsState::radar_cars`).
    MissionCar,
    /// Ambient living-city traffic vehicle (`CityTickState::traffic_cars`).
    TrafficCar,
    /// Living-city streetcar / railway tram moving along Lost Heaven's rails.
    RailwayTram,
    /// Mission waypoint / destination objective (e.g., Salieri's Bar / taxi target),
    /// rendered as a distinct antique-gold diamond on the mini-radar.
    Objective,
    /// Hostile pursuer vehicle (e.g., Morello's gangster car),
    /// rendered as a bright pulsing/ringed crimson dot on the mini-radar.
    Pursuer,
    /// Retail Lost Heaven gas station (`C_pumper`), rendered as a crisp
    /// emerald-green diamond on both mini-radar and full city map.
    GasStation,
    /// Salieri's Bar courtyard garage, rendered as a steel-blue square on
    /// both mini-radar and full city map.
    Garage,
    /// Yellow Pete's Gunshop (Hoboken Cinema basement), rendered as a
    /// crimson-gold diamond on both mini-radar and full city map.
    Gunshop,
}

/// Active 1930s Lost Heaven Police alert level rendered in the top-center HUD
/// badge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PoliceAlertKind {
    #[default]
    None,
    Speeding,
    Wanted,
}

/// World-space `[x, z]` radar contact rendered on the circular mini-radar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadarBlip {
    pub world_xz: [f32; 2],
    pub kind: RadarBlipKind,
}

/// Read-only localized text lookup abstraction for HUD subtitles and mission
/// objectives (`G_TextDatabase` / `MenuTextDatabase` / `lhr_assets::TextDb`).
pub trait HudTextLookup {
    /// Resolve a localized Mafia text ID into clean display text, or `None`
    /// when absent or blank.
    fn lookup_hud_text(&self, id: u32) -> Option<String>;
}

impl HudTextLookup for lhr_assets::TextDb {
    fn lookup_hud_text(&self, id: u32) -> Option<String> {
        if id == 0 {
            return None;
        }
        let cleaned = clean_hud_localized_text(self.get(id)?);
        (!cleaned.is_empty()).then_some(cleaned)
    }
}

impl HudTextLookup for crate::text_database::TextDatabase {
    fn lookup_hud_text(&self, id: u32) -> Option<String> {
        if id == 0 {
            return None;
        }
        let cleaned = clean_hud_localized_text(self.get_text_or_null(id)?);
        (!cleaned.is_empty()).then_some(cleaned)
    }
}

impl HudTextLookup for crate::menu_draw_resources::MenuTextDatabase {
    fn lookup_hud_text(&self, id: u32) -> Option<String> {
        if id == 0 || !self.is_loaded() {
            return None;
        }
        let bytes = self.get_text(id).ok()?;
        let decoded = lhr_assets::decode_windows1250(&bytes).ok()?;
        let cleaned = clean_hud_localized_text(&decoded);
        (!cleaned.is_empty()).then_some(cleaned)
    }
}

/// Load the installation's localized `tables/textdb_<lang>.def` database using
/// Mafia's `tables/version.txt` language routing (with Czech/English fallbacks),
/// returning `None` if absent or malformed.
pub fn load_localized_text_db(
    installation: &lhr_assets::Installation,
) -> Option<lhr_assets::TextDb> {
    let version = installation
        .read_optional("tables/version.txt")
        .ok()
        .flatten();
    let lang_code = crate::original_language::language_code_from_version(
        version.as_deref().unwrap_or_default(),
    );
    let mut candidates = Vec::with_capacity(3);
    if let Ok(paths) = crate::original_language::language_resource_paths(lang_code) {
        candidates.push(paths.text_database);
    }
    for fallback in ["tables/textdb_cz.def", "tables/textdb_en.def"] {
        if !candidates
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(fallback))
        {
            candidates.push(fallback.to_string());
        }
    }
    for path in candidates {
        if let Ok(Some(bytes)) = installation.read_optional(&path) {
            if let Ok(db) = lhr_assets::parse_text_db(&bytes) {
                return Some(db);
            }
        }
    }
    None
}

/// Resolve the most recent staged subtitle in `subtitles` using `text_db`,
/// falling back cleanly to `None` when empty or unresolved.
pub fn resolve_staged_subtitle(
    subtitles: &[StagedSubtitle],
    text_db: Option<&dyn HudTextLookup>,
) -> Option<String> {
    let db = text_db?;
    for subtitle in subtitles.iter().rev() {
        let resolved = match *subtitle {
            StagedSubtitle::Simple(id) => db.lookup_hud_text(id),
            StagedSubtitle::Intro(first, _second) => db.lookup_hud_text(first),
        };
        if let Some(text) = resolved {
            return Some(text);
        }
    }
    None
}

/// Preserve the VM's display order. A blank line separates objectives from
/// each other, while single line breaks belong to one localized entry.
pub fn resolve_staged_objective(
    objectives: &[u32],
    text_db: Option<&dyn HudTextLookup>,
) -> Option<String> {
    let db = text_db?;
    objectives
        .iter()
        .filter_map(|&id| db.lookup_hud_text(id))
        .filter(|text| !text.trim().is_empty())
        .reduce(|mut list, text| {
            list.push_str("\n\n");
            list.push_str(&text);
            list
        })
}

/// Canonical 7-item Czech 1930s Mafia pause menu entries.
pub const PAUSE_MENU_ITEMS: [&str; 7] = [
    "Pokračovat",
    "Uložit hru",
    "Načíst hru",
    "Nastavení",
    "Restartovat misi",
    "Hlavní menu",
    "Konec",
];

/// 1930s Mafia pause menu modal overlay rendered centered over the HUD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PauseMenuOverlay {
    pub title: String,
    pub items: Vec<String>,
    pub selected_index: usize,
    pub footer_hint: String,
}

impl PauseMenuOverlay {
    /// Standard 7-item Czech 1930s Mafia pause menu labels.
    pub fn default_pause_items() -> Vec<String> {
        PAUSE_MENU_ITEMS
            .iter()
            .map(|&item| item.to_string())
            .collect()
    }

    /// Standard Czech 1930s Mafia pause menu with `selected_index` highlighted.
    pub fn czech_default(selected_index: usize) -> Self {
        let items = Self::default_pause_items();
        Self {
            title: "HRA POZASTAVENA".to_string(),
            selected_index: selected_index.min(items.len().saturating_sub(1)),
            items,
            footer_hint: "SIPKY: VYBER  |  ENTER: POTVRDIT  |  ESC: ZPET".to_string(),
        }
    }
}

/// 1930s Mafia scene / mission selector modal overlay rendered centered over the HUD.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneSelectorOverlay {
    pub title: String,
    pub items: Vec<String>,
    pub selected_index: usize,
    pub footer_hint: String,
}

/// 1930s parchment Carcyclopedia info plate displayed during `autosalon`
/// (`GM_Carcyclopedia`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarcyclopediaHudCard {
    pub car_name: String,
    pub manufacturer_class: String,
    pub index_label: String,
    pub color_count: u32,
    pub description_lines: Vec<String>,
    pub auto_rotate: bool,
    pub footer_hint: String,
}

impl CarcyclopediaHudCard {
    /// Canonical Czech showroom control hint for the Carcyclopedia plate.
    pub const DEFAULT_FOOTER_HINT: &'static str = "[<- / ->] Další vůz   [R] Otáčení   [Esc] Zpět";
}

/// Single formatted entry in the 1930s Mafia Credits screen (`tables/credits.def`).
#[derive(Clone, Debug, PartialEq)]
pub struct CreditsOverlayLine {
    pub credit_type: u32,
    pub y: f32,
    pub title: String,
    pub text: String,
    pub text2: String,
}

/// Full-screen 1930s Mafia parchment/noir Credits screen overlay (`tables/credits.def`).
#[derive(Clone, Debug, PartialEq)]
pub struct CreditsOverlay {
    pub header: String,
    pub lines: Vec<CreditsOverlayLine>,
    pub scroll_y: f32,
    pub total_height: f32,
    pub footer_hint: String,
}

/// 1930s Lost Heaven Grand Prix Racing Championship HUD & modal overlay state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChampionshipHudOverlay {
    /// Live timing and position. Standings are series points, not race order.
    pub progress: Option<ChampionshipProgress>,
    pub phase_label: String,
    pub round_label: String,
    pub difficulty_label: String,
    pub car_label: String,
    pub best_lap_label: String,
    pub trophy_banner: Option<String>,
    /// Sorted standings rows `(driver_name, total_points, formatted_best_lap)`.
    pub standings: Vec<(String, u32, String)>,
    pub show_modal: bool,
    pub footer_hint: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChampionshipProgress {
    pub round: usize,
    pub lap: u32,
    pub laps: u32,
    pub position: u32,
    pub lap_ms: u32,
}

fn format_championship_lap_ms(ms: Option<u32>) -> String {
    match ms {
        Some(total_ms) => {
            let mins = total_ms / 60_000;
            let secs = (total_ms % 60_000) / 1_000;
            let hundredths = (total_ms % 1_000) / 10;
            format!("{mins:02}:{secs:02}.{hundredths:02}")
        }
        None => "--:--.--".to_string(),
    }
}

/// Screen-projected thrown Molotov cocktail or Frag Grenade projectile for HUD FX rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ThrownProjectileHudFx {
    pub screen_x_norm: f32,
    pub screen_y_norm: f32,
    pub scale: f32,
    pub is_molotov: bool,
    pub spin_rad: f32,
}

/// Screen-projected burning Molotov fire pool for HUD FX rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FireZoneHudFx {
    pub screen_x_norm: f32,
    pub screen_y_norm: f32,
    pub radius_norm: f32,
    pub intensity: f32,
    pub phase: f32,
}

/// Screen-projected expanding `NewExplosion` fireball & blast smoke halo for HUD FX rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExplosionHudFx {
    pub screen_x_norm: f32,
    pub screen_y_norm: f32,
    pub radius_norm: f32,
    pub progress: f32,
}

/// Canonical 1930s Czech HUD weapon plate label for 1-based slots `1..=6`
/// (`1` = Colt 1911, `2` = Thompson 1928, `3` = Pump Shotgun,
/// `4` = Baseballka, `5` = Molotov, `6` = Granát).
pub fn weapon_slot_label(slot_1based: usize) -> Option<&'static str> {
    match slot_1based {
        1 => Some("COLT 1911"),
        2 => Some("THOMPSON 1928"),
        3 => Some("PUMP SHOTGUN"),
        4 => Some("BASEBALLKA"),
        5 => Some("MOLOTOV"),
        6 => Some("GRANÁT"),
        _ => None,
    }
}

/// Type alias for [`LiveHudTelemetry`].
pub type HudState = LiveHudTelemetry;
/// Type alias for [`LiveHudTelemetry`].
pub type HudTelemetry = LiveHudTelemetry;

/// Live per-frame gameplay HUD telemetry snapshot.
#[derive(Clone, Debug)]
pub struct LiveHudTelemetry {
    /// Current player health (`0..=100`).
    pub health: i32,
    /// Maximum player health (typically `100`).
    pub max_health: i32,
    /// Whether the player is currently driving / seated in a vehicle.
    pub in_car: bool,
    /// Seated without ownership of the vehicle controls.
    pub passenger: bool,
    /// Current vehicle forward speed in km/h.
    pub speed_kmh: f32,
    /// `true` to display MPH, `false` to display KM/H.
    pub speedometer_mph: bool,
    /// Active gearbox selection (`-1` = R, `0` = N, `1..=5` = forward gears).
    pub car_gear: i32,
    /// Normalized engine RPM (`0.0..=1.0`).
    pub car_rpm_norm: f32,
    /// Player world position `[x, y, z]`.
    pub player_pos: [f32; 3],
    /// Player heading yaw in radians (`0.0` = facing world `+Z` / North,
    /// `+PI/2` = facing world `+X` / East).
    pub player_yaw_rad: f32,
    /// World `[x, z]` coordinates of nearby radar-tracked mission cars.
    pub radar_cars: Vec<[f32; 2]>,
    /// Nearby active living-city traffic blips rendered as subtle warm-amber
    /// dots on the circular mini-radar alongside mission `radar_cars`.
    pub traffic_blips: Vec<RadarBlip>,
    /// Active localized subtitle text (bottom-center gold-bordered bar), if any.
    pub subtitle_text: Option<String>,
    /// Localized objectives in display order, separated by a blank line.
    pub objective_text: Option<String>,
    /// Active mission / mode label (e.g. `"MISE01"`, `"FREERIDE"`).
    pub mission_label: String,
    /// Active camera mode label (e.g. `"CHASE"`, `"FAR"`, `"HOOD"`).
    pub camera_mode_label: &'static str,
    /// Frame counter, FPS readout, or simulation tick.
    pub fps_or_tick: u64,
    /// Active 1930s Lost Heaven Police alert badge (`None`, `Speeding`, `Wanted`).
    pub police_alert: PoliceAlertKind,
    /// Normalized police alert / chase progress (`0.0..=1.0`, finite-clamped).
    pub police_progress: f32,
    /// Equipped weapon display name (e.g. `"COLT 1911"`, `"THOMPSON 1928"`),
    /// rendered in the bottom-left dark-amber weapon panel when `Some`.
    pub weapon_label: Option<String>,
    /// Equipped weapon ammunition `(loaded, reserve)` shown when drawn.
    pub weapon_ammo: Option<(u16, u16)>,
    /// `true` when the equipped weapon is holstered (`"POUZDRO"`), `false` when drawn.
    pub weapon_holstered: bool,
    /// `true` when vehicle headlights are switched on (shows `"SVETLA"` pill beside dial).
    pub headlights_on: bool,
    /// `true` during night missions (selects illuminated `2intnoc.tga` speedometer and bright red needle).
    pub is_night_mission: bool,
    /// `true` when the 60 km/h city speed limiter is engaged (shows amber `"OMEZOVAČ 60"` indicator).
    pub speed_limiter_on: bool,
    /// Optional top-center 1930s crimson/gold mission banner (e.g. `"MISE SPLNENA"`).
    pub mission_banner: Option<String>,
    /// Optional distance in meters appended neatly to the objective box (e.g. `"(142 m)"`).
    pub objective_distance_m: Option<f32>,
    /// Optional 1930s Mafia pause menu modal overlay.
    pub pause_menu: Option<PauseMenuOverlay>,
    /// Optional 1930s Mafia options submenu modal overlay (takes priority over `pause_menu`).
    pub options_menu: Option<PauseMenuOverlay>,
    /// Optional 1930s Mafia scene selector modal overlay.
    pub scene_selector: Option<SceneSelectorOverlay>,
    /// `true` when Mafia 1's full-screen Lost Heaven city map overlay (`M` / `Tab`) is open.
    pub full_map_open: bool,
    /// Current vehicle structural health (`0.0..=100.0`, default `100.0`).
    pub car_health: f32,
    /// INDF_CAR_DAMAGE shows the selected component's lost energy. A struck
    /// car can be watched while the player is on foot.
    pub car_damage_bar: Option<f32>,
    /// Current vehicle fuel level (`0.0..=1.0`, default `0.85`).
    pub car_fuel: f32,
    /// Player cash in 1930s USD (rendered as antique-gold `$500` badge when `Some`).
    pub cash_usd: Option<i32>,
    /// Screen-space muzzle flash glow intensity (`0.0..=1.0`, blended when `> 0.01`).
    pub muzzle_flash_alpha: f32,
    /// Screen-space crimson damage vignette intensity (`0.0..=1.0`, blended when `> 0.01`).
    pub damage_flash_alpha: f32,
    /// `true` while the drawn weapon is actively reloading (`"PŘEBÍJENÍ..."`).
    pub reloading: bool,
    /// Death, arrest or script-driven mission failure.
    pub game_over: bool,
    /// The campaign window can leave or reload the complete scene.
    pub campaign_failed: bool,
    /// Localized ENDOFMISSION reason, when present in the installed text table.
    pub mission_failure_text: Option<String>,
    /// Optional centered top status toast notification pill.
    pub status_toast: Option<String>,
    /// `true` during in-engine cutscenes to render 1930s widescreen cinema black
    /// letterbox bars while suppressing combat/driving HUD widgets.
    pub cutscene_letterbox: bool,
    /// Full-screen cutscene fade overlay alpha (`0.0..=1.0`, from `C_recorder` overlay track).
    pub cutscene_fade_alpha: f32,
    /// Full-screen cutscene fade overlay RGB color (`0x00RRGGBB` / `0xAARRGGBB`).
    pub cutscene_fade_color: u32,
    /// Full-screen `.rep` cutscene overlay texture (`S_cutscene_overlay_key::texture`).
    pub cutscene_overlay_texture: Option<Arc<lhr_assets::Texture>>,
    /// When `true` (`OVERLAYF_OPAQUE`), renders `cutscene_overlay_texture` at full
    /// opacity beneath the fade tint; when `false`, modulates it by `cutscene_fade_alpha`.
    pub cutscene_overlay_opaque: bool,
    /// Atmospheric rain streak intensity (`0.0..=1.0`, rendered when `> 0.01`).
    pub rain_intensity: f32,
    /// Vehicle exhaust smoke wisp alpha (`0.0..=1.0`, rendered when `in_car && > 0.01`).
    pub exhaust_smoke_alpha: f32,
    /// Animation tick counter for atmospheric rain and vehicle exhaust particles.
    pub particle_tick: u64,
    /// Dynamic aim crosshair spread bloom (`0.0..=1.0`, from recoil/movement).
    pub crosshair_spread: f32,
    /// Crimson hit-marker flash intensity (`0.0..=1.0`, triggered when a shot hits).
    pub crosshair_hit_flash: f32,
    /// Dark hood engine damage smoke alpha (`0.0..=1.0`, rendered when `car_health < 45%`).
    pub engine_smoke_alpha: f32,
    /// Live screen-space gunfire ballistics FX state (muzzle star, tracers, casings, sparks).
    pub ballistics_fx: crate::ballistics_fx::BallisticsFxState,
    /// Screen-projected thrown Molotov bottles & Frag Grenades in flight.
    pub thrown_projectiles: Vec<ThrownProjectileHudFx>,
    /// Screen-projected burning Molotov fire pools.
    pub fire_zones: Vec<FireZoneHudFx>,
    /// Screen-projected expanding `NewExplosion` fireballs & blast halos.
    pub explosions: Vec<ExplosionHudFx>,
    /// Authentic `C_human.cpp:3897` crimson blood droplet intensity on screen (`0.0..=1.0`).
    pub blood_splash_alpha: f32,
    /// World `[x, z]` positions of hostile gangsters/enemies rendered as crimson diamonds on radar.
    pub hostile_blips: Vec<[f32; 2]>,
    /// Optional world `[x, z]` position of a nearby wall Medkit rendered as an emerald cross on radar.
    pub medkit_blip: Option<[f32; 2]>,
    /// Optional contextual interaction prompt pill rendered cleanly above the subtitle bar
    /// (e.g. `"[G] Lékárnička (+50 HP)"` or `"[Enter] Další kapitola -> ..."`).
    pub interaction_prompt: Option<String>,
    /// Authentic Mafia 1 `INDF_THIEF` lockpick progress (`Some(0.0..=1.0)`) while
    /// picking a locked vehicle door.
    pub lockpick_progress: Option<f32>,
    /// `true` while Tommy is crouching (tightens dynamic crosshair & shows `"KRČENÍ"` badge).
    pub crouching: bool,
    /// `true` while Tommy is riding a Lost Heaven streetcar / tram (shows `"TRAMVAJ  [E] Vystoupit"`).
    pub in_tram: bool,
    /// Optional 1930s Mafia chapter title or chapter-complete banner
    /// (e.g. `"KAPITOLA 8 — KNĚZ (HOTEL CORLEONE)"`).
    pub chapter_banner: Option<String>,
    /// When `true`, suppresses the 5 legacy 2D software world-FX draw calls
    /// (`draw_exhaust_smoke`, `draw_engine_damage_smoke`, `draw_muzzle_flash`,
    /// `draw_ballistics_fx`, `draw_explosions_and_fire_fx`) so Z-buffered 3D
    /// GPU world FX render without flat 2D double-draw overlap.
    pub suppress_2d_world_fx: bool,
    /// Optional 1930s parchment Carcyclopedia info plate (`autosalon` / `GM_Carcyclopedia`).
    pub carcyclopedia: Option<CarcyclopediaHudCard>,
    /// Optional 1930s Mafia parchment/noir Credits screen (`tables/credits.def`).
    pub credits_screen: Option<CreditsOverlay>,
    /// Active 3-tier Lost Heaven Police pursuit tier (`0=Clear, 1=Ticket, 2=Arrest, 3=Shootout`).
    pub police_tier: u8,
    /// Active localized Czech police prompt pill (e.g. `"POLICIE — ZASTAVTE A ZAPLAŤTE POKUTU ($20)"`).
    pub police_prompt: Option<String>,
    /// Normalized Tier 2 arrest meter progress (`0.0..=1.0`, rendered when `> 0.01`).
    pub arrest_progress: f32,
    /// `true` when Tommy has been busted (`"ZATČEN"` banner instead of `"KONEC HRY"`).
    pub busted: bool,
    /// Optional 1930s Lost Heaven Grand Prix Racing Championship HUD strip & setup/standings/podium modal.
    pub championship_hud: Option<ChampionshipHudOverlay>,
    /// Closed circuit centerline in world [x, z] coordinates, when available.
    pub race_route: Option<Vec<[f32; 2]>>,
    /// Time left to exit the burning vehicle, provided by the damage owner.
    pub vehicle_fire_warning_ms: Option<u32>,
    /// `true` while aiming through a 1930s telescopic sniper rifle scope.
    pub sniper_scope_active: bool,
    /// Optional bottom-center city service interaction prompt (e.g.
    /// `"[E] Natankovat plnou nádrž ($25)"`, `"[G] Salieriho garáž"`,
    /// `"[B] Zbrojnice Yellow Pete"`).
    pub city_service_prompt: Option<String>,
}

impl LiveHudTelemetry {
    /// Only the driver sees the dial and related instruments. Camera, combat
    /// and environmental effects still use occupancy for both seat types.
    pub fn show_vehicle_instruments(&self) -> bool {
        self.in_car && !self.passenger
    }
}

fn opt_asset_texture_eq(
    a: Option<&Arc<lhr_assets::Texture>>,
    b: Option<&Arc<lhr_assets::Texture>>,
) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => {
            Arc::ptr_eq(x, y) || (x.width == y.width && x.height == y.height && x.rgba == y.rgba)
        }
        _ => false,
    }
}

impl PartialEq for LiveHudTelemetry {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            health,
            max_health,
            in_car,
            passenger,
            speed_kmh,
            speedometer_mph,
            car_gear,
            car_rpm_norm,
            player_pos,
            player_yaw_rad,
            radar_cars,
            traffic_blips,
            subtitle_text,
            objective_text,
            mission_label,
            camera_mode_label,
            fps_or_tick,
            police_alert,
            police_progress,
            weapon_label,
            weapon_ammo,
            weapon_holstered,
            headlights_on,
            is_night_mission,
            speed_limiter_on,
            mission_banner,
            objective_distance_m,
            pause_menu,
            options_menu,
            scene_selector,
            full_map_open,
            car_health,
            car_damage_bar,
            car_fuel,
            cash_usd,
            muzzle_flash_alpha,
            damage_flash_alpha,
            reloading,
            game_over,
            campaign_failed,
            mission_failure_text,
            status_toast,
            cutscene_letterbox,
            cutscene_fade_alpha,
            cutscene_fade_color,
            cutscene_overlay_texture,
            cutscene_overlay_opaque,
            rain_intensity,
            exhaust_smoke_alpha,
            particle_tick,
            crosshair_spread,
            crosshair_hit_flash,
            engine_smoke_alpha,
            ballistics_fx,
            thrown_projectiles,
            fire_zones,
            explosions,
            blood_splash_alpha,
            hostile_blips,
            medkit_blip,
            interaction_prompt,
            lockpick_progress,
            crouching,
            in_tram,
            chapter_banner,
            suppress_2d_world_fx,
            carcyclopedia,
            credits_screen,
            police_tier,
            police_prompt,
            arrest_progress,
            busted,
            championship_hud,
            race_route,
            vehicle_fire_warning_ms,
            sniper_scope_active,
            city_service_prompt,
        } = self;
        *health == other.health
            && *max_health == other.max_health
            && *in_car == other.in_car
            && *passenger == other.passenger
            && *speed_kmh == other.speed_kmh
            && *speedometer_mph == other.speedometer_mph
            && *car_gear == other.car_gear
            && *car_rpm_norm == other.car_rpm_norm
            && *player_pos == other.player_pos
            && *player_yaw_rad == other.player_yaw_rad
            && *radar_cars == other.radar_cars
            && *traffic_blips == other.traffic_blips
            && *subtitle_text == other.subtitle_text
            && *objective_text == other.objective_text
            && *mission_label == other.mission_label
            && *camera_mode_label == other.camera_mode_label
            && *fps_or_tick == other.fps_or_tick
            && *police_alert == other.police_alert
            && *police_progress == other.police_progress
            && *weapon_label == other.weapon_label
            && *weapon_ammo == other.weapon_ammo
            && *weapon_holstered == other.weapon_holstered
            && *headlights_on == other.headlights_on
            && *is_night_mission == other.is_night_mission
            && *speed_limiter_on == other.speed_limiter_on
            && *mission_banner == other.mission_banner
            && *objective_distance_m == other.objective_distance_m
            && *pause_menu == other.pause_menu
            && *options_menu == other.options_menu
            && *scene_selector == other.scene_selector
            && *full_map_open == other.full_map_open
            && *car_health == other.car_health
            && *car_damage_bar == other.car_damage_bar
            && *car_fuel == other.car_fuel
            && *cash_usd == other.cash_usd
            && *muzzle_flash_alpha == other.muzzle_flash_alpha
            && *damage_flash_alpha == other.damage_flash_alpha
            && *reloading == other.reloading
            && *game_over == other.game_over
            && *campaign_failed == other.campaign_failed
            && *mission_failure_text == other.mission_failure_text
            && *status_toast == other.status_toast
            && *cutscene_letterbox == other.cutscene_letterbox
            && *cutscene_fade_alpha == other.cutscene_fade_alpha
            && *cutscene_fade_color == other.cutscene_fade_color
            && opt_asset_texture_eq(
                cutscene_overlay_texture.as_ref(),
                other.cutscene_overlay_texture.as_ref(),
            )
            && *cutscene_overlay_opaque == other.cutscene_overlay_opaque
            && *rain_intensity == other.rain_intensity
            && *exhaust_smoke_alpha == other.exhaust_smoke_alpha
            && *particle_tick == other.particle_tick
            && *crosshair_spread == other.crosshair_spread
            && *crosshair_hit_flash == other.crosshair_hit_flash
            && *engine_smoke_alpha == other.engine_smoke_alpha
            && *ballistics_fx == other.ballistics_fx
            && *thrown_projectiles == other.thrown_projectiles
            && *fire_zones == other.fire_zones
            && *explosions == other.explosions
            && *blood_splash_alpha == other.blood_splash_alpha
            && *hostile_blips == other.hostile_blips
            && *medkit_blip == other.medkit_blip
            && *interaction_prompt == other.interaction_prompt
            && *lockpick_progress == other.lockpick_progress
            && *crouching == other.crouching
            && *in_tram == other.in_tram
            && *chapter_banner == other.chapter_banner
            && *suppress_2d_world_fx == other.suppress_2d_world_fx
            && *carcyclopedia == other.carcyclopedia
            && *credits_screen == other.credits_screen
            && *police_tier == other.police_tier
            && *police_prompt == other.police_prompt
            && *arrest_progress == other.arrest_progress
            && *busted == other.busted
            && *championship_hud == other.championship_hud
            && *race_route == other.race_route
            && *vehicle_fire_warning_ms == other.vehicle_fire_warning_ms
            && *sniper_scope_active == other.sniper_scope_active
            && *city_service_prompt == other.city_service_prompt
    }
}

impl Default for LiveHudTelemetry {
    fn default() -> Self {
        Self {
            health: 100,
            max_health: 100,
            in_car: false,
            passenger: false,
            speed_kmh: 0.0,
            speedometer_mph: true,
            car_gear: 0,
            car_rpm_norm: 0.0,
            player_pos: [0.0; 3],
            player_yaw_rad: 0.0,
            radar_cars: Vec::new(),
            traffic_blips: Vec::new(),
            subtitle_text: None,
            objective_text: None,
            mission_label: String::new(),
            camera_mode_label: "",
            fps_or_tick: 0,
            police_alert: PoliceAlertKind::None,
            police_progress: 0.0,
            weapon_label: None,
            weapon_ammo: None,
            weapon_holstered: true,
            headlights_on: false,
            is_night_mission: false,
            speed_limiter_on: false,
            mission_banner: None,
            objective_distance_m: None,
            pause_menu: None,
            options_menu: None,
            scene_selector: None,
            full_map_open: false,
            car_health: 100.0,
            car_damage_bar: None,
            car_fuel: 0.85,
            cash_usd: None,
            muzzle_flash_alpha: 0.0,
            damage_flash_alpha: 0.0,
            reloading: false,
            game_over: false,
            campaign_failed: false,
            mission_failure_text: None,
            status_toast: None,
            cutscene_letterbox: false,
            cutscene_fade_alpha: 0.0,
            cutscene_fade_color: 0,
            cutscene_overlay_texture: None,
            cutscene_overlay_opaque: false,
            rain_intensity: 0.0,
            exhaust_smoke_alpha: 0.0,
            particle_tick: 0,
            crosshair_spread: 0.0,
            crosshair_hit_flash: 0.0,
            engine_smoke_alpha: 0.0,
            ballistics_fx: crate::ballistics_fx::BallisticsFxState::default(),
            thrown_projectiles: Vec::new(),
            fire_zones: Vec::new(),
            explosions: Vec::new(),
            blood_splash_alpha: 0.0,
            hostile_blips: Vec::new(),
            medkit_blip: None,
            interaction_prompt: None,
            lockpick_progress: None,
            crouching: false,
            in_tram: false,
            chapter_banner: None,
            suppress_2d_world_fx: false,
            carcyclopedia: None,
            credits_screen: None,
            police_tier: 0,
            police_prompt: None,
            arrest_progress: 0.0,
            busted: false,
            championship_hud: None,
            race_route: None,
            vehicle_fire_warning_ms: None,
            sniper_scope_active: false,
            city_service_prompt: None,
        }
    }
}

/// A single screen-space solid-color quad produced by
/// [`build_hud_overlay_vertices`].
///
/// Vertices are ordered `[top_left, top_right, bottom_right, bottom_left]`
/// (for rotated shapes, the 4 corners of an oriented quad) so triangles
/// `[0, 1, 2]` and `[0, 2, 3]` triangulate cleanly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudQuad {
    /// Four quad corners in top-left-origin viewport pixels.
    pub pixel_positions: [[f32; 2]; 4],
    /// Corresponding four quad corners in Normalized Device Coordinates
    /// (`x in [-1, 1]` left-to-right, `y in [-1, 1]` bottom-to-top).
    pub ndc_positions: [[f32; 2]; 4],
    /// Normalized RGBA color (`0.0..=1.0`).
    pub color: [f32; 4],
}

/// Default vertical field of view (radians) used for 3D->2D world FX HUD projection (~50°).
const HUD_PROJECTION_VFOV_RAD: f32 = 50.0_f32 * std::f32::consts::PI / 180.0;
/// Default aspect ratio used for 3D->2D world FX HUD projection (16:9).
const HUD_PROJECTION_ASPECT: f32 = 16.0 / 9.0;
/// Minimum camera-forward depth (in meters) required to project a 3D world point onto the HUD.
const HUD_PROJECTION_NEAR_Z: f32 = 0.2;

/// Orthonormal left-handed PC world camera basis used to project 3D throwables,
/// Molotov fire pools, and `NewExplosion` fireballs into normalized `[0, 1]` screen coords.
#[derive(Clone, Copy, Debug)]
struct CameraProjectionBasis {
    pos: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    fwd: [f32; 3],
    tan_half_x: f32,
    tan_half_y: f32,
}

impl CameraProjectionBasis {
    fn from_look_at(
        camera_pos: [f32; 3],
        camera_target: [f32; 3],
        vfov_rad: f32,
        aspect: f32,
    ) -> Option<Self> {
        if !camera_pos.iter().all(|c| c.is_finite())
            || !camera_target.iter().all(|c| c.is_finite())
            || !vfov_rad.is_finite()
            || !aspect.is_finite()
            || vfov_rad <= 0.05
            || vfov_rad >= std::f32::consts::PI - 0.05
            || aspect <= 0.1
        {
            return None;
        }
        let dx = camera_target[0] - camera_pos[0];
        let dy = camera_target[1] - camera_pos[1];
        let dz = camera_target[2] - camera_pos[2];
        let len_sq = dx * dx + dy * dy + dz * dz;
        if !len_sq.is_finite() || len_sq < 1e-8 {
            return None;
        }
        let inv_len = len_sq.sqrt().recip();
        let fwd = [dx * inv_len, dy * inv_len, dz * inv_len];

        // PC source space is left-handed (+X right, +Y up, +Z forward):
        // right = normalize(world_up x fwd), up = normalize(fwd x right).
        let world_up = if fwd[1].abs() < 0.99 {
            [0.0_f32, 1.0, 0.0]
        } else {
            [0.0_f32, 0.0, 1.0]
        };
        let rx = world_up[1] * fwd[2] - world_up[2] * fwd[1];
        let ry = world_up[2] * fwd[0] - world_up[0] * fwd[2];
        let rz = world_up[0] * fwd[1] - world_up[1] * fwd[0];
        let r_len_sq = rx * rx + ry * ry + rz * rz;
        if !r_len_sq.is_finite() || r_len_sq < 1e-8 {
            return None;
        }
        let r_inv = r_len_sq.sqrt().recip();
        let right = [rx * r_inv, ry * r_inv, rz * r_inv];

        let ux = fwd[1] * right[2] - fwd[2] * right[1];
        let uy = fwd[2] * right[0] - fwd[0] * right[2];
        let uz = fwd[0] * right[1] - fwd[1] * right[0];
        let u_len_sq = ux * ux + uy * uy + uz * uz;
        if !u_len_sq.is_finite() || u_len_sq < 1e-8 {
            return None;
        }
        let u_inv = u_len_sq.sqrt().recip();
        let up = [ux * u_inv, uy * u_inv, uz * u_inv];

        let tan_half_y = (vfov_rad * 0.5).tan();
        let tan_half_x = tan_half_y * aspect;
        if !tan_half_y.is_finite()
            || !tan_half_x.is_finite()
            || tan_half_y <= 1e-5
            || tan_half_x <= 1e-5
        {
            return None;
        }

        Some(Self {
            pos: camera_pos,
            right,
            up,
            fwd,
            tan_half_x,
            tan_half_y,
        })
    }

    fn project_point(&self, world_pos: [f32; 3]) -> Option<(f32, f32, f32)> {
        if !world_pos.iter().all(|c| c.is_finite()) {
            return None;
        }
        let dx = world_pos[0] - self.pos[0];
        let dy = world_pos[1] - self.pos[1];
        let dz = world_pos[2] - self.pos[2];
        let z_cam = dx * self.fwd[0] + dy * self.fwd[1] + dz * self.fwd[2];
        if !z_cam.is_finite() || z_cam <= HUD_PROJECTION_NEAR_Z {
            return None;
        }
        let x_cam = dx * self.right[0] + dy * self.right[1] + dz * self.right[2];
        let y_cam = dx * self.up[0] + dy * self.up[1] + dz * self.up[2];
        let ndc_x = x_cam / (z_cam * self.tan_half_x);
        let ndc_y = y_cam / (z_cam * self.tan_half_y);
        let sx = 0.5 + 0.5 * ndc_x;
        let sy = 0.5 - 0.5 * ndc_y;
        if sx.is_finite() && sy.is_finite() {
            Some((sx, sy, z_cam))
        } else {
            None
        }
    }
}

/// Project active 3D thrown projectiles, Molotov fire zones, and `NewExplosion`
/// fireballs from `gs.grenade_explosions` into screen-normalized HUD FX lists
/// using the supplied `(camera_pos, camera_target)` basis (~50° vertical FOV).
///
/// Performs zero heap allocations when all three source buffers are empty.
pub fn project_world_fx_with_camera(
    gs: &crate::mission_load_session::GameplaySessionState,
    camera_pos: [f32; 3],
    camera_target: [f32; 3],
    aspect: f32,
    telemetry: &mut LiveHudTelemetry,
) {
    if !telemetry.thrown_projectiles.is_empty() {
        telemetry.thrown_projectiles.clear();
    }
    if !telemetry.fire_zones.is_empty() {
        telemetry.fire_zones.clear();
    }
    if !telemetry.explosions.is_empty() {
        telemetry.explosions.clear();
    }

    let ge = &gs.grenade_explosions;
    if ge.projectiles.is_empty() && ge.fire_zones.is_empty() && ge.explosions.is_empty() {
        return;
    }
    let Some(basis) = CameraProjectionBasis::from_look_at(
        camera_pos,
        camera_target,
        HUD_PROJECTION_VFOV_RAD,
        aspect,
    ) else {
        return;
    };

    for proj in &ge.projectiles {
        let Some((sx, sy, z_cam)) = basis.project_point(proj.pos) else {
            continue;
        };
        if !(-0.25..=1.25).contains(&sx) || !(-0.25..=1.25).contains(&sy) {
            continue;
        }
        let scale = (5.0 / z_cam).clamp(0.25, 2.5);
        telemetry.thrown_projectiles.push(ThrownProjectileHudFx {
            screen_x_norm: sx,
            screen_y_norm: sy,
            scale,
            is_molotov: proj.kind == crate::grenade_explosions::ThrowableKind::Molotov,
            spin_rad: sanitize_finite(proj.spin_angle_rad),
        });
    }

    for zone in &ge.fire_zones {
        let intensity = sanitize_unit(zone.intensity());
        if intensity <= 0.01 || !zone.radius_m.is_finite() || zone.radius_m <= 0.0 {
            continue;
        }
        let Some((sx, sy, z_cam)) = basis.project_point(zone.pos) else {
            continue;
        };
        if !(-0.5..=1.5).contains(&sx) || !(-0.5..=1.5).contains(&sy) {
            continue;
        }
        let radius_norm = (zone.radius_m / (2.0 * z_cam * basis.tan_half_y)).clamp(0.012, 0.55);
        telemetry.fire_zones.push(FireZoneHudFx {
            screen_x_norm: sx,
            screen_y_norm: sy,
            radius_norm,
            intensity,
            phase: sanitize_finite(zone.flicker_phase),
        });
    }

    for exp in &ge.explosions {
        let progress = exp.fireball_progress();
        if !progress.is_finite()
            || progress < 0.0
            || progress >= 1.0
            || !exp.radius_m.is_finite()
            || exp.radius_m <= 0.0
        {
            continue;
        }
        let Some((sx, sy, z_cam)) = basis.project_point(exp.pos) else {
            continue;
        };
        if !(-0.5..=1.5).contains(&sx) || !(-0.5..=1.5).contains(&sy) {
            continue;
        }
        let radius_norm = (exp.radius_m / (2.0 * z_cam * basis.tan_half_y)).clamp(0.02, 0.65);
        telemetry.explosions.push(ExplosionHudFx {
            screen_x_norm: sx,
            screen_y_norm: sy,
            radius_norm,
            progress,
        });
    }
}

fn resolve_session_camera_pose(
    session: &MissionLoadSession,
    in_car: bool,
    player_pos: [f32; 3],
    player_yaw_rad: f32,
) -> ([f32; 3], [f32; 3]) {
    if let Ok(Some(scene_key)) = session.scene() {
        let arena = session.arena();
        if let Ok(Some(cam_key)) = arena.scene_active_camera(scene_key) {
            if let Ok(state) = arena.state(cam_key.frame()) {
                let m = if frm_wmat_valid(state.flags) {
                    state.world.elements
                } else {
                    state.local.elements
                };
                let cam_pos = [m[12], m[13], m[14]];
                let fwd = [m[8], m[9], m[10]];
                let fwd_len_sq = fwd[0] * fwd[0] + fwd[1] * fwd[1] + fwd[2] * fwd[2];
                if cam_pos.iter().all(|c| c.is_finite())
                    && fwd.iter().all(|c| c.is_finite())
                    && fwd_len_sq > 1e-6
                {
                    let inv = fwd_len_sq.sqrt().recip();
                    let cam_target = [
                        cam_pos[0] + fwd[0] * inv * 10.0,
                        cam_pos[1] + fwd[1] * inv * 10.0,
                        cam_pos[2] + fwd[2] * inv * 10.0,
                    ];
                    return (cam_pos, cam_target);
                }
            }
        }
    }

    let gs = session.gameplay_tick_state();
    let px = sanitize_finite(player_pos[0]);
    let py = sanitize_finite(player_pos[1]);
    let pz = sanitize_finite(player_pos[2]);
    let orbit_yaw = sanitize_finite(player_yaw_rad + gs.camera_yaw_offset);
    let pitch = sanitize_finite(gs.camera_pitch).clamp(-0.6, 0.6);
    let (sin_y, cos_y) = orbit_yaw.sin_cos();
    let (sin_p, cos_p) = pitch.sin_cos();

    if gs.camera_distance_mode == 2 {
        let (fwd_offset, eye_height) = if in_car { (0.45, 1.45) } else { (0.15, 1.65) };
        let cam_pos = [
            px + sin_y * fwd_offset,
            py + eye_height,
            pz + cos_y * fwd_offset,
        ];
        let cam_target = [
            cam_pos[0] + sin_y * cos_p * 10.0,
            cam_pos[1] - sin_p * 10.0,
            cam_pos[2] + cos_y * cos_p * 10.0,
        ];
        (cam_pos, cam_target)
    } else {
        let (dist, height, target_height) = match (in_car, gs.camera_distance_mode) {
            (true, 1) => (7.8_f32, 2.8_f32, 1.35_f32),
            (true, _) => (5.8_f32, 2.15_f32, 1.25_f32),
            (false, 1) => (5.2_f32, 2.2_f32, 1.50_f32),
            (false, _) => (3.6_f32, 1.85_f32, 1.45_f32),
        };
        let horiz = dist * cos_p.max(0.25);
        let cam_pos = [
            px - sin_y * horiz,
            py + height + dist * sin_p,
            pz - cos_y * horiz,
        ];
        let cam_target = [px, py + target_height, pz];
        (cam_pos, cam_target)
    }
}

/// Build a [`LiveHudTelemetry`] snapshot from a live [`MissionLoadSession`],
/// pulling real health, speedometer unit preference, radar-tracked mission car
/// positions, and active living-city traffic blips from `IndicatorsState`,
/// `ActorWorld`, and `CityTickState`.
#[allow(clippy::too_many_arguments)]
pub fn telemetry_from_session(
    session: &MissionLoadSession,
    in_car: bool,
    speed_kmh: f32,
    gear: i32,
    rpm_norm: f32,
    player_pos: [f32; 3],
    player_yaw_rad: f32,
    mission_label: &str,
    camera_mode_label: &'static str,
    tick: u64,
) -> LiveHudTelemetry {
    telemetry_from_session_with_text(
        session,
        None,
        in_car,
        speed_kmh,
        gear,
        rpm_norm,
        player_pos,
        player_yaw_rad,
        mission_label,
        camera_mode_label,
        tick,
    )
}

/// Build a [`LiveHudTelemetry`] snapshot from a live [`MissionLoadSession`]
/// with optional localized text database lookup for active subtitles
/// (`session.game_state().subtitles()`) and mission objectives
/// (`session.game_state().objectives()`).
#[allow(clippy::too_many_arguments)]
pub fn telemetry_from_session_with_text(
    session: &MissionLoadSession,
    text_db: Option<&dyn HudTextLookup>,
    in_car: bool,
    speed_kmh: f32,
    gear: i32,
    rpm_norm: f32,
    player_pos: [f32; 3],
    player_yaw_rad: f32,
    mission_label: &str,
    camera_mode_label: &'static str,
    tick: u64,
) -> LiveHudTelemetry {
    let indicators = session.indicators();

    let speedometer_mph = if let Some(settings) = session.load_save_progress().settings {
        settings.speedometer_mph
    } else if let Some(ind) = indicators {
        match ind.dial_asset() {
            Some(asset) => asset.contains("mph"),
            None => true,
        }
    } else {
        true
    };

    let mut radar_cars = Vec::new();
    let mut traffic_blips = Vec::new();
    if let Some(ind) = indicators {
        if let Some(loader) = session.loader() {
            let world = &loader.content.actors.world;
            let arena = session.arena();
            let lookup = ModelFrameLookup::borrow(arena, true);
            for entry in ind.radar_cars() {
                if !session.city_traffic_visible()
                    && session
                        .gameplay_tick_state()
                        .city_tick
                        .traffic_cars
                        .iter()
                        .any(|active| active.car_actor == Some(entry.car))
                {
                    continue;
                }
                if let Ok(base) = world.state(entry.car) {
                    let mut xz = None;
                    if let Some(frame_ref) = base.frame_id() {
                        let key = FrameKey(frame_ref.identity());
                        if let Ok(live_ref) = lookup.reference(key) {
                            if live_ref == frame_ref {
                                if let Ok(frame_state) = arena.state(key) {
                                    let pos = if frm_wmat_valid(frame_state.flags) {
                                        [
                                            frame_state.world.elements[12],
                                            frame_state.world.elements[14],
                                        ]
                                    } else {
                                        [
                                            frame_state.local.elements[12],
                                            frame_state.local.elements[14],
                                        ]
                                    };
                                    if pos[0].is_finite() && pos[1].is_finite() {
                                        xz = Some(pos);
                                    }
                                }
                            }
                        }
                    }
                    let fallback = base.pos();
                    let chosen = match xz {
                        Some(p) => p,
                        None => [fallback[0], fallback[2]],
                    };
                    if chosen[0].is_finite() && chosen[1].is_finite() {
                        if session.is_player_pursuer(entry.car) {
                            traffic_blips.push(RadarBlip {
                                world_xz: chosen,
                                kind: RadarBlipKind::Pursuer,
                            });
                        } else {
                            radar_cars.push(chosen);
                        }
                    }
                }
            }
        }
    }

    for car in session.visible_traffic_cars() {
        let xz = [car.pos[0], car.pos[2]];
        if xz[0].is_finite() && xz[1].is_finite() {
            traffic_blips.push(RadarBlip {
                world_xz: xz,
                kind: RadarBlipKind::TrafficCar,
            });
        }
    }
    if let Some(loader) = session.loader() {
        let world = &loader.content.actors.world;
        let arena = session.arena();
        let lookup = ModelFrameLookup::borrow(arena, true);
        let mut seen_railways = std::collections::HashSet::new();
        for source in [ActorSource::Primary, ActorSource::Static] {
            for slot in world.source(source) {
                let Some(actor) = *slot else {
                    continue;
                };
                let Ok(base) = world.state(actor) else {
                    continue;
                };
                if base.vtable != ActorVtable::Railway {
                    continue;
                }
                if !seen_railways.insert(actor) {
                    continue;
                }
                let mut xz = None;
                if let Some(frame_ref) = base.frame_id() {
                    let key = FrameKey(frame_ref.identity());
                    if let Ok(live_ref) = lookup.reference(key) {
                        if live_ref == frame_ref {
                            if let Ok(frame_state) = arena.state(key) {
                                let pos = if frm_wmat_valid(frame_state.flags) {
                                    [
                                        frame_state.world.elements[12],
                                        frame_state.world.elements[14],
                                    ]
                                } else {
                                    [
                                        frame_state.local.elements[12],
                                        frame_state.local.elements[14],
                                    ]
                                };
                                if pos[0].is_finite() && pos[1].is_finite() {
                                    xz = Some(pos);
                                }
                            }
                        }
                    }
                }
                let chosen = xz
                    .or_else(|| {
                        world
                            .railway(actor)
                            .ok()
                            .and_then(|r| r.runtime())
                            .map(|rt| [rt.pos[0], rt.pos[2]])
                            .filter(|p| p[0].is_finite() && p[1].is_finite())
                    })
                    .unwrap_or_else(|| {
                        let fallback = base.pos();
                        [fallback[0], fallback[2]]
                    });
                if chosen[0].is_finite() && chosen[1].is_finite() {
                    traffic_blips.push(RadarBlip {
                        world_xz: chosen,
                        kind: RadarBlipKind::RailwayTram,
                    });
                }
            }
        }
    }

    let game_state = session.game_state();
    let tick_state = session.gameplay_tick_state();
    let cutscene_host = &tick_state.cutscene_host;
    let mut subtitle_text = cutscene_host
        .active_subtitle_id
        .and_then(|id| text_db.and_then(|db| db.lookup_hud_text(id)))
        .or_else(|| resolve_staged_subtitle(game_state.subtitles(), text_db));
    let mut objective_text = resolve_staged_objective(game_state.objectives(), text_db);
    let mut objective_distance_m = None;
    let mut mission_banner = None;

    let cutscene_letterbox = cutscene_host.is_playing() || cutscene_host.dialog_active;
    let (cutscene_fade_alpha, cutscene_fade_color) =
        if let Some(hud) = indicators.filter(|hud| hud.fade_in_out_is_dark()) {
            let color = hud.fade_color();
            ((color >> 24) as f32 / 255.0, color)
        } else {
            (
                sanitize_unit(cutscene_host.overlay_fade_alpha),
                cutscene_host.overlay_fade_color,
            )
        };

    let active_weapon = tick_state.weapons.active();
    let headlights_on = session.headlights_active();
    let police_alert = tick_state.police_alert;
    let police_progress = sanitize_unit(tick_state.police_progress);

    let combat = &tick_state.combat;
    let economy = &tick_state.freeride_economy;
    let max_health = combat.player_max_health.max(1);
    let health = combat.player_health.clamp(0, max_health);
    let cash_usd = if economy.active || economy.fines_paid > 0 {
        Some(economy.cash_usd)
    } else {
        None
    };
    let mut status_toast = combat
        .active_toast()
        .or_else(|| economy.active_toast())
        .map(str::to_string)
        .or_else(|| {
            tick_state
                .mission_scripts
                .active_console_toast_text()
                .map(str::to_string)
        })
        .or_else(|| {
            tick_state
                .mission_scripts
                .active_console_toast_id()
                .and_then(|id| text_db.and_then(|db| db.lookup_hud_text(id)))
        });

    if economy.active {
        if objective_text.is_none() {
            objective_text = economy.objective_text().map(str::to_string);
        }
        if objective_distance_m.is_none() {
            objective_distance_m = Some(economy.distance_to_waypoint_m);
        }
        if let Some(world_xz) = economy.objective_waypoint_xz() {
            if world_xz[0].is_finite() && world_xz[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
    }

    if tick_state.autodrom_race.active && !tick_state.championship.active {
        let race = &tick_state.autodrom_race;
        if let Some(obj) = race::race_objective(tick_state) {
            objective_text = Some(obj);
        }
        objective_distance_m = (!race.finished).then_some(race.distance_to_checkpoint_m);
        if subtitle_text.is_none()
            && (race.current_lap < 3 || race.current_lap == tick_state.race_total_laps())
        {
            subtitle_text = race.subtitle_text().map(str::to_string);
        }
        if mission_banner.is_none() {
            mission_banner = race.active_banner().map(str::to_string);
        }
        if let Some(cp) = race.next_checkpoint_xz() {
            if cp[0].is_finite() && cp[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz: cp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
        for rival in tick_state.race_rival_positions() {
            if rival[0].is_finite() && rival[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz: rival,
                    kind: RadarBlipKind::Pursuer,
                });
            }
        }
    } else if tick_state.mise14_parnik.active {
        let parnik = &tick_state.mise14_parnik;
        objective_text = objective_text.or_else(|| parnik.objective_text());
        objective_distance_m = (parnik.phase
            != crate::campaign_missions::ParnikPhase::MissionComplete)
            .then_some(parnik.distance_to_target_m);
        if subtitle_text.is_none() {
            subtitle_text = parnik.subtitle_text().map(str::to_string);
        }
        if mission_banner.is_none() {
            mission_banner = parnik.mission_banner().map(str::to_string);
        }
        if status_toast.is_none() {
            status_toast = parnik.active_toast().map(str::to_string);
        }
        if let Some(wp) = parnik.active_waypoint_xz() {
            if wp[0].is_finite() && wp[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz: wp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
    } else if !tick_state.mise01.active && tick_state.campaign_chapter.active {
        let chapter = &tick_state.campaign_chapter;
        objective_text = objective_text.or_else(|| chapter.objective_text());
        objective_distance_m = (chapter.phase != crate::campaign_missions::ChapterPhase::Complete)
            .then_some(chapter.distance_to_target_m);
        if subtitle_text.is_none() {
            subtitle_text = chapter.subtitle_text().map(str::to_string);
        }
        if mission_banner.is_none() {
            mission_banner = chapter.mission_banner().map(str::to_string);
        }
        if status_toast.is_none() {
            status_toast = chapter.active_toast().map(str::to_string);
        }
        if let Some(wp) = chapter.target_blip() {
            if wp[0].is_finite() && wp[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz: wp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
    }

    let blood_splash_alpha = (combat.blood_splash_ms as f32 / 360.0)
        .clamp(0.0, 1.0)
        .max(tick_state.hostile_ai.blood_splash_alpha());

    let mut hostile_blips = Vec::new();
    if tick_state.campaign_chapter.active {
        for xz in tick_state.campaign_chapter.enemy_blips() {
            if xz[0].is_finite() && xz[1].is_finite() {
                hostile_blips.push(xz);
            }
        }
    }
    for shooter in tick_state.hostile_ai.shooters() {
        if shooter.health <= 0 {
            continue;
        }
        let xz = [shooter.pos[0], shooter.pos[2]];
        if !xz[0].is_finite() || !xz[1].is_finite() {
            continue;
        }
        let duplicate = hostile_blips.iter().any(|existing| {
            let dx = existing[0] - xz[0];
            let dz = existing[1] - xz[1];
            dx * dx + dz * dz <= 0.04
        });
        if !duplicate {
            hostile_blips.push(xz);
        }
    }

    let medkit_blip = tick_state
        .campaign_chapter
        .medkit_blip()
        .filter(|xz| xz[0].is_finite() && xz[1].is_finite());

    // SETCOMPASS can move with a frame. Show only the current destination,
    // never a second host waypoint projected from the scene's starting pose.
    if !tick_state.autodrom_race.active && !tick_state.championship.active {
        if let Some(world_xz) = tick_state.script_waypoint {
            traffic_blips.retain(|b| b.kind != RadarBlipKind::Objective);
            traffic_blips.push(RadarBlip {
                world_xz,
                kind: RadarBlipKind::Objective,
            });
            let distance = (world_xz[0] - player_pos[0]).hypot(world_xz[1] - player_pos[2]);
            objective_distance_m = distance.is_finite().then_some(distance);
        }
    }
    let next_transition_target = session.manual_campaign_transition_target();

    let script_scene =
        crate::campaign_missions::script_owns_chapter(&tick_state.active_mission_name);
    let chapter_banner = if tick_state.championship.active
        || (script_scene
            && !tick_state.campaign_chapter.active
            && (!tick_state.autodrom_race.active || tick_state.story_race()))
    {
        None
    } else if next_transition_target.is_some() {
        Some("MISE SPLNĚNA — STISKNI ENTER PRO DALŠÍ KAPITOLU".to_string())
    } else if tick_state.elapsed_ms < 4000 {
        let lookup_name = if !tick_state.active_mission_name.is_empty() {
            tick_state.active_mission_name.as_str()
        } else {
            mission_label
        };
        crate::campaign_missions::chapter_descriptor_for_mission(lookup_name).map(|desc| {
            if (1..=20).contains(&desc.chapter_number) {
                format!("KAPITOLA {} — {}", desc.chapter_number, desc.czech_title)
            } else {
                desc.czech_title.to_string()
            }
        })
    } else {
        None
    };

    let lockpick_progress = tick_state
        .lockpick_progress()
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(0.0, 1.0));
    let crouching = tick_state.is_crouching();
    let in_tram = tick_state.is_in_tram();

    // PICKUP_TEXT stores the localized action id in ammo_loaded
    // (mafia-re 2a0d9f5 game/ui/g_m_func.h:215-218).
    let session_prompt = tick_state
        .detector_action_id()
        .and_then(|id| text_db?.lookup_hud_text(id))
        .map(|action| format!("[E] {action}"))
        .or_else(|| session.weapon_pickup_prompt(text_db))
        .or_else(|| {
            tick_state
                .interaction_prompt()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });

    let interaction_prompt = if let Some(next_scene) = next_transition_target {
        Some(format!("[Enter] Další kapitola -> {next_scene}"))
    } else if let Some(medkit_xz) = medkit_blip {
        if player_pos[0].is_finite()
            && player_pos[2].is_finite()
            && (medkit_xz[0] - player_pos[0]).hypot(medkit_xz[1] - player_pos[2])
                <= crate::campaign_missions::CHAPTER_MEDKIT_RADIUS_M
        {
            Some("[G] Lékárnička (+50 HP)".to_string())
        } else {
            session_prompt
        }
    } else {
        session_prompt
    };

    let weapon_label = if !session.uses_host_weapons() {
        session.player_quick_weapon().map(|weapon| {
            text_db
                .and_then(|db| db.lookup_hud_text(weapon.weapon_text_id()))
                .unwrap_or_else(|| weapon.name.trim().to_owned())
        })
    } else {
        Some(
            weapon_slot_label(tick_state.weapons.active_slot + 1)
                .unwrap_or(active_weapon.label)
                .to_string(),
        )
    };
    let weapon_ammo = (weapon_label.is_some()
        && (active_weapon.mag_size > 0 || active_weapon.is_throwable))
        .then_some((active_weapon.loaded, active_weapon.reserve));

    let police_tier = tick_state.police_tier();
    let police_prompt = tick_state.police_prompt().map(str::to_string);
    let arrest_progress = sanitize_unit(tick_state.police_arrest_progress());
    let busted = tick_state.is_busted();
    if let Some(roadblock_pos) = tick_state.police_roadblock_pos() {
        if roadblock_pos[0].is_finite() && roadblock_pos[2].is_finite() {
            traffic_blips.push(RadarBlip {
                world_xz: [roadblock_pos[0], roadblock_pos[2]],
                kind: RadarBlipKind::Pursuer,
            });
        }
    }

    let championship_hud = if tick_state.championship.active {
        let champ = &tick_state.championship;
        let spec = champ.current_round_spec();
        let show_modal = champ.phase != crate::racing_championship::ChampionshipPhase::Racing;
        let phase_label = match champ.phase {
            crate::racing_championship::ChampionshipPhase::PreRaceSetup => {
                "PŘÍPRAVA ZÁVODU".to_string()
            }
            crate::racing_championship::ChampionshipPhase::Racing => format!(
                "KOLO {}/{}  |  POZICE {}/{}",
                champ.current_lap.min(spec.laps),
                spec.laps,
                champ.live_position,
                crate::racing_championship::CHAMPIONSHIP_COMPETITOR_COUNT
            ),
            crate::racing_championship::ChampionshipPhase::RoundStandings => format!(
                "POŘADÍ PO ZÁVODĚ {}/{}",
                champ.round_index + 1,
                crate::racing_championship::CHAMPIONSHIP_ROUND_COUNT
            ),
            crate::racing_championship::ChampionshipPhase::PodiumFinish => {
                "KONEČNÉ POŘADÍ — STUPNĚ VÍTĚZŮ".to_string()
            }
        };
        let round_label = format!(
            "ZÁVOD {}/{}: {} ({} KOL)",
            champ.round_index + 1,
            crate::racing_championship::CHAMPIONSHIP_ROUND_COUNT,
            spec.czech_name,
            spec.laps
        );
        let difficulty_label = champ.difficulty.czech_name().to_string();
        let car_label = champ.car_class.czech_name().to_string();
        let best_lap_label = format_championship_lap_ms(champ.best_lap_ms);
        let trophy_banner = champ.podium_trophy().map(str::to_string);
        let standings = champ
            .standings()
            .into_iter()
            .map(|row| {
                (
                    row.name,
                    row.points,
                    format_championship_lap_ms(row.best_lap_ms),
                )
            })
            .collect();
        let footer_hint = match champ.phase {
            crate::racing_championship::ChampionshipPhase::PreRaceSetup => {
                "[<- / ->] Vůz   [Nahoru / Dolů] Obtížnost   [Enter] Start".to_string()
            }
            crate::racing_championship::ChampionshipPhase::Racing => {
                "Velká cena Lost Heaven".to_string()
            }
            crate::racing_championship::ChampionshipPhase::RoundStandings => {
                "[Enter] Další závod šampionátu".to_string()
            }
            crate::racing_championship::ChampionshipPhase::PodiumFinish => {
                "[Enter] Nový šampionát   [Esc] Menu".to_string()
            }
        };

        // The championship owns the circuit, its contacts and timed messages.
        // A story chapter sharing the scene must not supply a second target.
        objective_text = None;
        objective_distance_m = (!show_modal).then_some(champ.distance_to_checkpoint_m);
        mission_banner = champ.active_banner().map(str::to_string);
        traffic_blips.clear();
        if let Some(cp) = champ.next_checkpoint_xz() {
            if cp[0].is_finite() && cp[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz: cp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
        for &rival in champ.rival_positions_xz() {
            if rival[0].is_finite() && rival[1].is_finite() {
                traffic_blips.push(RadarBlip {
                    world_xz: rival,
                    kind: RadarBlipKind::Pursuer,
                });
            }
        }

        Some(ChampionshipHudOverlay {
            progress: (!show_modal).then_some(ChampionshipProgress {
                round: champ.round_index + 1,
                lap: champ.current_lap.min(spec.laps),
                laps: spec.laps,
                position: champ.live_position,
                lap_ms: champ.current_lap_ms,
            }),
            phase_label,
            round_label,
            difficulty_label,
            car_label,
            best_lap_label,
            trophy_banner,
            standings,
            show_modal,
            footer_hint,
        })
    } else {
        None
    };

    if tick_state.race_retry_available()
        && !combat.game_over
        && tick_state.vehicle_fire_warning_ms().is_none()
        && mission_banner.is_none()
    {
        mission_banner = Some(
            if tick_state.autodrom_race.finished {
                "K POSTUPU MUSÍŠ VYHRÁT — [R] OPAKOVAT ZÁVOD"
            } else {
                "POŠKOZENÝ VŮZ — [R] OPAKOVAT ZÁVOD"
            }
            .into(),
        );
    }
    if !cutscene_letterbox && championship_hud.is_none() {
        if let Some(clock) = indicators.filter(|hud| hud.is_shown(crate::indicators::INDF_TIMER)) {
            // The host objective card displays the authoritative countdown.
            // Keep the last partial second visible until the event fires.
            let seconds = clock.timer_interval_ms().div_ceil(1000);
            let remaining = format!("{:02}:{:02}", seconds / 60, seconds % 60);
            objective_text = Some(match objective_text {
                Some(text) => format!("{remaining}  {text}"),
                None => remaining,
            });
        }
    }

    let active_city_name = if !tick_state.active_mission_name.is_empty() {
        tick_state.active_mission_name.as_str()
    } else {
        mission_label
    };
    if !tick_state.championship.active
        && !tick_state.autodrom_race.active
        && (economy.active || is_city_service_map(active_city_name))
    {
        for station in &crate::city_services::RETAIL_GAS_STATIONS {
            traffic_blips.push(RadarBlip {
                world_xz: [station.pos[0], station.pos[2]],
                kind: RadarBlipKind::GasStation,
            });
        }
        traffic_blips.push(RadarBlip {
            world_xz: [
                crate::city_services::SALIERI_GARAGE_ANCHOR[0],
                crate::city_services::SALIERI_GARAGE_ANCHOR[2],
            ],
            kind: RadarBlipKind::Garage,
        });
        traffic_blips.push(RadarBlip {
            world_xz: [
                crate::city_services::YELLOW_PETE_ANCHOR[0],
                crate::city_services::YELLOW_PETE_ANCHOR[2],
            ],
            kind: RadarBlipKind::Gunshop,
        });
    }

    let mut telemetry = LiveHudTelemetry {
        health,
        max_health,
        in_car,
        passenger: in_car && session.player_driven_car().is_none(),
        speed_kmh: sanitize_non_negative(speed_kmh),
        speedometer_mph,
        car_gear: gear.clamp(-1, 5),
        car_rpm_norm: sanitize_unit(rpm_norm),
        player_pos: [
            sanitize_finite(player_pos[0]),
            sanitize_finite(player_pos[1]),
            sanitize_finite(player_pos[2]),
        ],
        player_yaw_rad: sanitize_finite(player_yaw_rad),
        radar_cars,
        traffic_blips,
        subtitle_text,
        objective_text,
        mission_label: mission_label.to_string(),
        camera_mode_label,
        fps_or_tick: tick,
        police_alert,
        police_progress,
        weapon_label: weapon_label.filter(|_| championship_hud.is_none()),
        weapon_ammo: weapon_ammo.filter(|_| championship_hud.is_none()),
        weapon_holstered: tick_state.weapons.holstered,
        headlights_on,
        is_night_mission: false,
        speed_limiter_on: false,
        mission_banner,
        objective_distance_m,
        pause_menu: None,
        options_menu: None,
        scene_selector: None,
        full_map_open: false,
        car_health: combat.car_health,
        car_damage_bar: indicators
            .filter(|hud| hud.is_shown(crate::indicators::INDF_CAR_DAMAGE))
            .map(|hud| hud.car_damage()),
        car_fuel: combat.car_fuel,
        cash_usd,
        muzzle_flash_alpha: combat.muzzle_flash_alpha(),
        damage_flash_alpha: combat.damage_flash_alpha(),
        reloading: combat.is_reloading(),
        game_over: combat.game_over || busted || session.mission_failure().is_some(),
        campaign_failed: session.campaign_failed(),
        mission_failure_text: session
            .mission_failure()
            .and_then(|id| u32::try_from(id).ok())
            .and_then(|id| text_db?.lookup_hud_text(id)),
        status_toast,
        cutscene_letterbox,
        cutscene_fade_alpha,
        cutscene_fade_color,
        cutscene_overlay_texture: None,
        cutscene_overlay_opaque: cutscene_host.overlay_is_opaque(),
        rain_intensity: sanitize_unit(tick_state.weather_particles.rain_intensity),
        exhaust_smoke_alpha: 0.0,
        particle_tick: 0,
        crosshair_spread: 0.0,
        crosshair_hit_flash: 0.0,
        engine_smoke_alpha: 0.0,
        ballistics_fx: tick_state.ballistics_fx.clone(),
        thrown_projectiles: Vec::new(),
        fire_zones: Vec::new(),
        explosions: Vec::new(),
        blood_splash_alpha,
        hostile_blips,
        medkit_blip,
        interaction_prompt,
        lockpick_progress,
        crouching,
        in_tram,
        chapter_banner,
        suppress_2d_world_fx: false,
        carcyclopedia: None,
        credits_screen: None,
        police_tier,
        police_prompt,
        arrest_progress,
        busted,
        championship_hud,
        race_route: tick_state.race_route(),
        vehicle_fire_warning_ms: tick_state.vehicle_fire_warning_ms(),
        sniper_scope_active: tick_state.sniper_scope_active,
        city_service_prompt: tick_state.city_service_prompt.clone(),
    };

    if !tick_state.grenade_explosions.projectiles.is_empty()
        || !tick_state.grenade_explosions.fire_zones.is_empty()
        || !tick_state.grenade_explosions.explosions.is_empty()
    {
        let (camera_pos, camera_target) =
            resolve_session_camera_pose(session, in_car, player_pos, player_yaw_rad);
        project_world_fx_with_camera(
            tick_state,
            camera_pos,
            camera_target,
            HUD_PROJECTION_ASPECT,
            &mut telemetry,
        );
    }

    telemetry
}

/// Convert a [`HudQuad`] into an untextured solid-color [`lhr_render::Mesh`]
/// suitable for [`lhr_render::OrderedScreenBatch::push`].
pub fn hud_quad_to_render_mesh(quad: &HudQuad) -> lhr_render::Mesh {
    let vertices = [
        lhr_render::Vertex {
            position: [quad.pixel_positions[0][0], quad.pixel_positions[0][1], 0.0],
            uv: [0.0, 0.0],
        },
        lhr_render::Vertex {
            position: [quad.pixel_positions[1][0], quad.pixel_positions[1][1], 0.0],
            uv: [1.0, 0.0],
        },
        lhr_render::Vertex {
            position: [quad.pixel_positions[2][0], quad.pixel_positions[2][1], 0.0],
            uv: [1.0, 1.0],
        },
        lhr_render::Vertex {
            position: [quad.pixel_positions[3][0], quad.pixel_positions[3][1], 0.0],
            uv: [0.0, 1.0],
        },
    ]
    .to_vec();

    lhr_render::Mesh {
        vertices,
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: None,
        material: lhr_render::RenderMaterial::OriginalNull {
            color: [
                sanitize_unit(quad.color[0]),
                sanitize_unit(quad.color[1]),
                sanitize_unit(quad.color[2]),
                sanitize_unit(quad.color[3]),
            ],
            sort_center: [0.0, 0.0, 0.0],
            visual_z_bias: false,
        },
    }
}

/// Build solid-color screen-space HUD quads with finite NDC and pixel
/// coordinates for GPU overlay rendering.
pub fn build_hud_overlay_vertices(
    telemetry: &LiveHudTelemetry,
    viewport: [u32; 2],
) -> Vec<HudQuad> {
    if viewport[0] == 0 || viewport[1] == 0 {
        return Vec::new();
    }
    let layout = HudLayout::for_telemetry(viewport[0], viewport[1], telemetry);
    let w = viewport[0] as f32;
    let h = viewport[1] as f32;
    let mut quads = Vec::with_capacity(96);

    if telemetry.credits_screen.is_some() {
        let pad_x = (w * 0.06).clamp(4.0, 64.0);
        let pad_y = (h * 0.05).clamp(4.0, 48.0);
        let cw = (w - 2.0 * pad_x).max(1.0);
        let ch = (h - 2.0 * pad_y).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            0.0,
            0.0,
            w,
            h,
            rgba_u8_to_f32(COL_MODAL_SCRIM),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            pad_x,
            pad_y,
            cw,
            ch,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        let bw = (2.0 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            pad_x + bw,
            pad_y + bw,
            (cw - 2.0 * bw).max(1.0),
            (ch - 2.0 * bw).max(1.0),
            rgba_u8_to_f32(COL_MODAL_BG),
        );
        return quads;
    }

    if telemetry.carcyclopedia.is_some() {
        let geom = carcyclopedia_plate_geometry(viewport[0], viewport[1]);
        let bw = (2.0 * geom.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            geom.x,
            geom.y,
            geom.w,
            geom.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            geom.x + bw,
            geom.y + bw,
            (geom.w - 2.0 * bw).max(1.0),
            (geom.h - 2.0 * bw).max(1.0),
            rgba_u8_to_f32(COL_PARCHMENT_BG),
        );
        return quads;
    }

    // 1. Top-left circular brass-rimmed mini-radar.
    push_polygon_disc_quads(
        &mut quads,
        w,
        h,
        layout.radar_cx,
        layout.radar_cy,
        layout.radar_outer_r,
        16,
        rgba_u8_to_f32(COL_BRASS_OUTER),
    );
    push_polygon_disc_quads(
        &mut quads,
        w,
        h,
        layout.radar_cx,
        layout.radar_cy,
        layout.radar_inner_r,
        16,
        rgba_u8_to_f32(COL_RADAR_DISC),
    );
    // Subtle crosshairs.
    let cross_t = (1.0 * layout.scale).max(0.75);
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.radar_cx - layout.radar_inner_r + 2.0 * layout.scale,
        layout.radar_cy - cross_t * 0.5,
        (layout.radar_inner_r - 2.0 * layout.scale).max(1.0) * 2.0,
        cross_t,
        rgba_u8_to_f32(COL_RADAR_CROSSHAIR),
    );
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.radar_cx - cross_t * 0.5,
        layout.radar_cy - layout.radar_inner_r + 2.0 * layout.scale,
        cross_t,
        (layout.radar_inner_r - 2.0 * layout.scale).max(1.0) * 2.0,
        rgba_u8_to_f32(COL_RADAR_CROSSHAIR),
    );
    // North marker rotated by player yaw.
    let yaw = sanitize_finite(telemetry.player_yaw_rad);
    let (sy, cy) = yaw.sin_cos();
    let north_r = layout.radar_outer_r;
    let nx = layout.radar_cx + (-sy) * north_r;
    let ny = layout.radar_cy + (-cy) * north_r;
    let n_half = (3.5 * layout.scale).max(1.0);
    push_rect_quad(
        &mut quads,
        w,
        h,
        nx - n_half,
        ny - n_half,
        n_half * 2.0,
        n_half * 2.0,
        rgba_u8_to_f32(COL_CRIMSON_BRIGHT),
    );
    // Ambient living-city traffic & railway tram blips (drawn under mission cars, clipped inside radar circle).
    let traffic_half = (1.8 * layout.scale).max(0.8);
    let tram_half = (2.5 * layout.scale).max(1.1);
    let blip_half = (2.6 * layout.scale).max(1.0);
    for blip in &telemetry.traffic_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            blip.world_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let bx = layout.radar_cx + ox;
            let by = layout.radar_cy + oy;
            match blip.kind {
                RadarBlipKind::TrafficCar => {
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - traffic_half,
                        by - traffic_half,
                        traffic_half * 2.0,
                        traffic_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_TRAFFIC_AMBER),
                    );
                }
                RadarBlipKind::MissionCar => {
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - blip_half,
                        by - blip_half,
                        blip_half * 2.0,
                        blip_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_CAR_GOLD),
                    );
                }
                RadarBlipKind::RailwayTram => {
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        tram_half + (0.9 * layout.scale).max(0.5),
                        rgba_u8_to_f32(COL_RADAR_TRAM_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        tram_half,
                        rgba_u8_to_f32(COL_RADAR_TRAM_STEEL_BLUE),
                    );
                }
                RadarBlipKind::Objective => {
                    let obj_half = (3.4 * layout.scale).max(1.4);
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        obj_half + (1.0 * layout.scale).max(0.6),
                        rgba_u8_to_f32(COL_RADAR_OBJECTIVE_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        obj_half,
                        rgba_u8_to_f32(COL_RADAR_OBJECTIVE_GOLD),
                    );
                }
                RadarBlipKind::Pursuer => {
                    let pulse = if (telemetry.fps_or_tick / 10).is_multiple_of(2) {
                        1.2
                    } else {
                        0.9
                    };
                    let ring_half = (3.6 * layout.scale * pulse).max(1.5);
                    let dot_half = (2.8 * layout.scale).max(1.1);
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - ring_half,
                        by - ring_half,
                        ring_half * 2.0,
                        ring_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_PURSUER_RING),
                    );
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - dot_half,
                        by - dot_half,
                        dot_half * 2.0,
                        dot_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_PURSUER_CRIMSON),
                    );
                }
                RadarBlipKind::GasStation => {
                    let svc_half = (3.0 * layout.scale).max(1.2);
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half + (0.9 * layout.scale).max(0.5),
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half,
                        rgba_u8_to_f32(COL_RADAR_GAS_STATION_GREEN),
                    );
                }
                RadarBlipKind::Garage => {
                    let svc_half = (2.8 * layout.scale).max(1.2);
                    let border_half = svc_half + (0.9 * layout.scale).max(0.5);
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - border_half,
                        by - border_half,
                        border_half * 2.0,
                        border_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                    );
                    push_rect_quad(
                        &mut quads,
                        w,
                        h,
                        bx - svc_half,
                        by - svc_half,
                        svc_half * 2.0,
                        svc_half * 2.0,
                        rgba_u8_to_f32(COL_RADAR_GARAGE_BLUE),
                    );
                }
                RadarBlipKind::Gunshop => {
                    let svc_half = (3.1 * layout.scale).max(1.3);
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half + (0.9 * layout.scale).max(0.5),
                        rgba_u8_to_f32(COL_RADAR_SERVICE_BORDER),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        svc_half,
                        rgba_u8_to_f32(COL_RADAR_GUNSHOP_CRIMSON),
                    );
                    push_diamond_quad(
                        &mut quads,
                        w,
                        h,
                        bx,
                        by,
                        (svc_half * 0.42).max(0.6),
                        rgba_u8_to_f32(COL_RADAR_OBJECTIVE_GOLD),
                    );
                }
            }
        }
    }
    // Radar mission car blips (clipped strictly inside radar circle).
    for (idx, &car_xz) in telemetry.radar_cars.iter().enumerate() {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            car_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let color = if idx % 2 == 0 {
                COL_RADAR_CAR_CYAN
            } else {
                COL_RADAR_CAR_GOLD
            };
            push_rect_quad(
                &mut quads,
                w,
                h,
                layout.radar_cx + ox - blip_half,
                layout.radar_cy + oy - blip_half,
                blip_half * 2.0,
                blip_half * 2.0,
                rgba_u8_to_f32(color),
            );
        }
    }
    // Hostile gangster/enemy crimson diamond blips (clipped strictly inside radar circle).
    let hostile_half = (3.3 * layout.scale).max(1.3);
    for &hostile_xz in &telemetry.hostile_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            hostile_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let bx = layout.radar_cx + ox;
            let by = layout.radar_cy + oy;
            push_diamond_quad(
                &mut quads,
                w,
                h,
                bx,
                by,
                hostile_half + (0.9 * layout.scale).max(0.5),
                rgba_u8_to_f32([18, 4, 4, 235]),
            );
            push_diamond_quad(
                &mut quads,
                w,
                h,
                bx,
                by,
                hostile_half,
                rgba_u8_to_f32(COL_RADAR_HOSTILE_CRIMSON),
            );
        }
    }
    // Nearby wall Medkit bright emerald green cross blip.
    if let Some(medkit_xz) = telemetry.medkit_blip {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            medkit_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        ) {
            let bx = layout.radar_cx + ox;
            let by = layout.radar_cy + oy;
            let arm = (3.6 * layout.scale).max(1.4);
            let thick = (1.6 * layout.scale).max(0.8);
            push_rect_quad(
                &mut quads,
                w,
                h,
                bx - arm,
                by - thick * 0.5,
                arm * 2.0,
                thick,
                rgba_u8_to_f32(COL_RADAR_MEDKIT_EMERALD),
            );
            push_rect_quad(
                &mut quads,
                w,
                h,
                bx - thick * 0.5,
                by - arm,
                thick,
                arm * 2.0,
                rgba_u8_to_f32(COL_RADAR_MEDKIT_EMERALD),
            );
        }
    }
    objectives::draw_compass(&layout, telemetry, |tip, end, radius, color| {
        push_segment_quad(
            &mut quads,
            w,
            h,
            tip,
            end,
            2.0 * radius,
            rgba_u8_to_f32(color),
        );
    });
    // Player chevron at center (two angled segments forming upward '^').
    let chev_len = (7.0 * layout.scale).max(2.0);
    let chev_w = (2.0 * layout.scale).max(0.9);
    push_segment_quad(
        &mut quads,
        w,
        h,
        [layout.radar_cx, layout.radar_cy - chev_len * 0.7],
        [
            layout.radar_cx - chev_len * 0.65,
            layout.radar_cy + chev_len * 0.55,
        ],
        chev_w,
        rgba_u8_to_f32(COL_IVORY_BRIGHT),
    );
    push_segment_quad(
        &mut quads,
        w,
        h,
        [layout.radar_cx, layout.radar_cy - chev_len * 0.7],
        [
            layout.radar_cx + chev_len * 0.65,
            layout.radar_cy + chev_len * 0.55,
        ],
        chev_w,
        rgba_u8_to_f32(COL_IVORY_BRIGHT),
    );

    // 2. Bottom-left health & status card.
    let bw = (2.0 * layout.scale).max(1.0);
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.card_x,
        layout.card_y,
        layout.card_w,
        layout.card_h,
        rgba_u8_to_f32(COL_BRASS_OUTER),
    );
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.card_x + bw,
        layout.card_y + bw,
        (layout.card_w - 2.0 * bw).max(1.0),
        (layout.card_h - 2.0 * bw).max(1.0),
        rgba_u8_to_f32(COL_PANEL_BG),
    );
    // Health bar track.
    push_rect_quad(
        &mut quads,
        w,
        h,
        layout.bar_x,
        layout.bar_y,
        layout.bar_w,
        layout.bar_h,
        rgba_u8_to_f32(COL_PANEL_RECESS),
    );
    let health_frac = health_fraction(telemetry.health, telemetry.max_health);
    if health_frac > 0.0 {
        let fill_w = (layout.bar_w * health_frac).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            layout.bar_x,
            layout.bar_y,
            fill_w,
            layout.bar_h,
            rgba_u8_to_f32(health_bar_color(health_frac)),
        );
    }

    // 3. Bottom-right analog speedometer dial for the driver.
    if telemetry.show_vehicle_instruments() {
        push_polygon_disc_quads(
            &mut quads,
            w,
            h,
            layout.speedo_cx,
            layout.speedo_cy,
            layout.speedo_outer_r,
            20,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_polygon_disc_quads(
            &mut quads,
            w,
            h,
            layout.speedo_cx,
            layout.speedo_cy,
            layout.speedo_inner_r,
            20,
            rgba_u8_to_f32(COL_DIAL_FACE),
        );
        // 13 major tick marks (0..=120).
        for step in 0..=12 {
            let t = step as f32 / 12.0;
            let angle = dial_angle_for_norm(t);
            let (dx, dy) = dial_dir(angle);
            let r_out = layout.speedo_inner_r - 2.5 * layout.scale;
            let r_in = layout.speedo_inner_r - 9.5 * layout.scale;
            let color = if step >= 10 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_IVORY
            };
            push_segment_quad(
                &mut quads,
                w,
                h,
                [layout.speedo_cx + dx * r_in, layout.speedo_cy + dy * r_in],
                [layout.speedo_cx + dx * r_out, layout.speedo_cy + dy * r_out],
                (1.6 * layout.scale).max(0.8),
                rgba_u8_to_f32(color),
            );
        }
        // Redline arc segments (75%..100%).
        let redline_color = if sanitize_unit(telemetry.car_rpm_norm) > 0.78 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_CRIMSON
        };
        let r_arc = layout.speedo_inner_r - 4.0 * layout.scale;
        for seg in 0..6 {
            let t0 = 0.75 + 0.25 * (seg as f32 / 6.0);
            let t1 = 0.75 + 0.25 * ((seg + 1) as f32 / 6.0);
            let (x0, y0) = dial_dir(dial_angle_for_norm(t0));
            let (x1, y1) = dial_dir(dial_angle_for_norm(t1));
            push_segment_quad(
                &mut quads,
                w,
                h,
                [layout.speedo_cx + x0 * r_arc, layout.speedo_cy + y0 * r_arc],
                [layout.speedo_cx + x1 * r_arc, layout.speedo_cy + y1 * r_arc],
                (2.4 * layout.scale).max(1.0),
                rgba_u8_to_f32(redline_color),
            );
        }
        // Crimson speedometer needle.
        let speed_norm = speed_dial_norm(telemetry.speed_kmh, telemetry.speedometer_mph);
        let needle_angle = dial_angle_for_norm(speed_norm);
        let (nx, ny) = dial_dir(needle_angle);
        let tip_r = layout.speedo_inner_r - 11.0 * layout.scale;
        let tail_r = 9.0 * layout.scale;
        push_segment_quad(
            &mut quads,
            w,
            h,
            [
                layout.speedo_cx - nx * tail_r,
                layout.speedo_cy - ny * tail_r,
            ],
            [layout.speedo_cx + nx * tip_r, layout.speedo_cy + ny * tip_r],
            (2.8 * layout.scale).max(1.0),
            rgba_u8_to_f32(COL_CRIMSON_BRIGHT),
        );
        // Brass center cap.
        let cap_r = (4.5 * layout.scale).max(1.5);
        push_rect_quad(
            &mut quads,
            w,
            h,
            layout.speedo_cx - cap_r,
            layout.speedo_cy - cap_r,
            cap_r * 2.0,
            cap_r * 2.0,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        // Gear badge frame.
        let gb_w = (20.0 * layout.scale).max(5.0);
        let gb_h = (14.0 * layout.scale).max(4.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            layout.speedo_cx - gb_w * 0.5,
            layout.speedo_cy + 14.0 * layout.scale,
            gb_w,
            gb_h,
            rgba_u8_to_f32(COL_BRASS_SHADOW),
        );
    }

    // 4. Bottom-center gold-bordered subtitle bar (only when subtitle_text is non-empty).
    if let Some(sub_rect) = subtitle_bar_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let sb_bw = (1.5 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            sub_rect.x,
            sub_rect.y,
            sub_rect.w,
            sub_rect.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            sub_rect.x + sb_bw,
            sub_rect.y + sb_bw,
            (sub_rect.w - 2.0 * sb_bw).max(1.0),
            (sub_rect.h - 2.0 * sb_bw).max(1.0),
            rgba_u8_to_f32(COL_SUBTITLE_BG),
        );
    }

    // 5. Top-right compact Mission Objective card (only when objective_text is non-empty).
    if let Some(obj_rect) =
        objective_card_geometry(viewport[0], viewport[1], &layout, telemetry, None)
    {
        let obj_bw = (1.5 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            obj_rect.x,
            obj_rect.y,
            obj_rect.w,
            obj_rect.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            obj_rect.x + obj_bw,
            obj_rect.y + obj_bw,
            (obj_rect.w - 2.0 * obj_bw).max(1.0),
            (obj_rect.h - 2.0 * obj_bw).max(1.0),
            rgba_u8_to_f32(COL_PANEL_BG),
        );
        let rule_y = obj_rect.y + obj_rect.header_h;
        if rule_y + 1.0 < obj_rect.y + obj_rect.h {
            push_rect_quad(
                &mut quads,
                w,
                h,
                obj_rect.x + (8.0 * layout.scale).max(2.0),
                rule_y,
                (obj_rect.w - (16.0 * layout.scale).max(4.0)).max(1.0),
                (1.0 * layout.scale).max(0.8),
                rgba_u8_to_f32(COL_BRASS_SHADOW),
            );
        }
    }

    // 6. Top-center 1930s Police alert badge (Speeding / Wanted).
    if let Some(pol_rect) = police_alert_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let pol_bw = (1.5 * layout.scale).max(1.0);
        let (border_col, bg_col) = match pol_rect.kind {
            PoliceAlertKind::Wanted => (COL_BRASS_HIGHLIGHT, COL_POLICE_NAVY_WANTED_BG),
            PoliceAlertKind::Speeding | PoliceAlertKind::None => {
                (COL_BRASS_OUTER, COL_POLICE_NAVY_BG)
            }
        };
        push_rect_quad(
            &mut quads,
            w,
            h,
            pol_rect.x,
            pol_rect.y,
            pol_rect.w,
            pol_rect.h,
            rgba_u8_to_f32(border_col),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            pol_rect.x + pol_bw,
            pol_rect.y + pol_bw,
            (pol_rect.w - 2.0 * pol_bw).max(1.0),
            (pol_rect.h - 2.0 * pol_bw).max(1.0),
            rgba_u8_to_f32(bg_col),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            pol_rect.bar_x,
            pol_rect.bar_y,
            pol_rect.bar_w,
            pol_rect.bar_h,
            rgba_u8_to_f32(COL_PANEL_RECESS),
        );
        if pol_rect.progress > 0.0 {
            let fill_w = (pol_rect.bar_w * pol_rect.progress).max(1.0);
            let siren_flip = (telemetry.fps_or_tick / 12).is_multiple_of(2);
            let (first_col, second_col) = if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            };
            let split_w = fill_w * 0.5;
            push_rect_quad(
                &mut quads,
                w,
                h,
                pol_rect.bar_x,
                pol_rect.bar_y,
                split_w.max(0.5),
                pol_rect.bar_h,
                rgba_u8_to_f32(first_col),
            );
            if fill_w > split_w {
                push_rect_quad(
                    &mut quads,
                    w,
                    h,
                    pol_rect.bar_x + split_w,
                    pol_rect.bar_y,
                    (fill_w - split_w).max(0.5),
                    pol_rect.bar_h,
                    rgba_u8_to_f32(second_col),
                );
            }
        }
    }

    // 7. Bottom-left dark-amber weapon / holster & ammo card.
    if let Some(wpn_rect) = weapon_card_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let wpn_bw = (1.5 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            wpn_rect.x,
            wpn_rect.y,
            wpn_rect.w,
            wpn_rect.h,
            rgba_u8_to_f32(COL_BRASS_OUTER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            wpn_rect.x + wpn_bw,
            wpn_rect.y + wpn_bw,
            (wpn_rect.w - 2.0 * wpn_bw).max(1.0),
            (wpn_rect.h - 2.0 * wpn_bw).max(1.0),
            rgba_u8_to_f32(COL_WEAPON_PANEL_BG),
        );
        let stripe_col = if wpn_rect.holstered {
            COL_WEAPON_AMBER_ACCENT
        } else if matches!(telemetry.weapon_ammo, Some((0, _))) {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        push_rect_quad(
            &mut quads,
            w,
            h,
            wpn_rect.x + wpn_bw + (2.0 * layout.scale).max(1.0),
            wpn_rect.y + wpn_bw + (2.0 * layout.scale).max(1.0),
            (3.0 * layout.scale).max(1.0),
            (wpn_rect.h - 2.0 * wpn_bw - (4.0 * layout.scale).max(2.0)).max(1.0),
            rgba_u8_to_f32(stripe_col),
        );
    }

    // 8. Warm-ivory headlights indicator pill beside the driver's speedometer.
    if let Some(hl_rect) = headlights_pill_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let hl_bw = (1.2 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            hl_rect.x,
            hl_rect.y,
            hl_rect.w,
            hl_rect.h,
            rgba_u8_to_f32(COL_HEADLIGHT_IVORY_BORDER),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            hl_rect.x + hl_bw,
            hl_rect.y + hl_bw,
            (hl_rect.w - 2.0 * hl_bw).max(1.0),
            (hl_rect.h - 2.0 * hl_bw).max(1.0),
            rgba_u8_to_f32(COL_HEADLIGHT_PILL_BG),
        );
        let lamp_s = (4.5 * layout.scale)
            .max(1.5)
            .min((hl_rect.h - 2.0 * hl_bw).max(1.0));
        push_rect_quad(
            &mut quads,
            w,
            h,
            hl_rect.x + hl_bw + (3.5 * layout.scale).max(1.0),
            hl_rect.y + (hl_rect.h - lamp_s) * 0.5,
            lamp_s,
            lamp_s,
            rgba_u8_to_f32(COL_HEADLIGHT_IVORY_GLOW),
        );
    }

    // 9. Top-center 1930s crimson/gold mission banner (when mission_banner is non-empty).
    if let Some(banner) = mission_banner_geometry(viewport[0], viewport[1], &layout, telemetry) {
        let bn_bw = (1.8 * layout.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            banner.x,
            banner.y,
            banner.w,
            banner.h,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            banner.x + bn_bw,
            banner.y + bn_bw,
            (banner.w - 2.0 * bn_bw).max(1.0),
            (banner.h - 2.0 * bn_bw).max(1.0),
            rgba_u8_to_f32(COL_MISSION_BANNER_BG),
        );
    }

    // 10. Centered 1930s modal overlay (scene selector, options submenu, or pause menu).
    let active_modal = telemetry
        .scene_selector
        .as_ref()
        .map(|s| {
            modal_menu_geometry(
                viewport[0],
                viewport[1],
                &s.title,
                &s.items,
                s.selected_index,
                &s.footer_hint,
            )
        })
        .or_else(|| {
            telemetry.options_menu.as_ref().map(|o| {
                modal_menu_geometry(
                    viewport[0],
                    viewport[1],
                    &o.title,
                    &o.items,
                    o.selected_index,
                    &o.footer_hint,
                )
            })
        })
        .or_else(|| {
            telemetry.pause_menu.as_ref().map(|p| {
                modal_menu_geometry(
                    viewport[0],
                    viewport[1],
                    &p.title,
                    &p.items,
                    p.selected_index,
                    &p.footer_hint,
                )
            })
        });
    if let Some(modal) = active_modal {
        push_rect_quad(
            &mut quads,
            w,
            h,
            0.0,
            0.0,
            w,
            h,
            rgba_u8_to_f32(COL_MODAL_SCRIM),
        );
        let mbw = (2.0 * modal.scale).max(1.0);
        push_rect_quad(
            &mut quads,
            w,
            h,
            modal.x,
            modal.y,
            modal.w,
            modal.h,
            rgba_u8_to_f32(COL_BRASS_HIGHLIGHT),
        );
        push_rect_quad(
            &mut quads,
            w,
            h,
            modal.x + mbw,
            modal.y + mbw,
            (modal.w - 2.0 * mbw).max(1.0),
            (modal.h - 2.0 * mbw).max(1.0),
            rgba_u8_to_f32(COL_MODAL_BG),
        );
    }

    quads
}

/// Push all GPU overlay quads for `telemetry` into an existing
/// [`lhr_render::OrderedScreenBatch`].
pub fn push_hud_overlay_to_batch(
    batch: &mut lhr_render::OrderedScreenBatch<'_>,
    telemetry: &LiveHudTelemetry,
    viewport: [u32; 2],
) -> Result<(), String> {
    for quad in build_hud_overlay_vertices(telemetry, viewport) {
        batch.push(hud_quad_to_render_mesh(&quad))?;
    }
    Ok(())
}

/// Render the full 1930s Mafia HUD (including crisp 5x7 bitmap typography and
/// anti-aliased speedometer needle) into a transparent RGBA8
/// [`lhr_render::Texture`] ready for `Renderer::update_texture` +
/// `Renderer::render_scene_frame_with_overlay`.
pub fn build_hud_overlay_texture(
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
) -> lhr_render::Texture {
    build_hud_overlay_texture_with_assets(width, height, telemetry, None)
}

/// Render the full Mafia 1 HUD into a transparent RGBA8 [`lhr_render::Texture`],
/// using real PC Mafia 1 HUD textures and Czech bitmap fonts when `assets` is
/// `Some`, or falling back cleanly to procedural 1930s graphics when `None`.
pub fn build_hud_overlay_texture_with_assets(
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
) -> lhr_render::Texture {
    let mut rgba = Vec::new();
    let [width, height] =
        build_hud_overlay_texture_with_assets_into(width, height, telemetry, assets, &mut rgba);
    lhr_render::Texture {
        width,
        height,
        rgba,
        repeat: [false, false],
    }
}

/// Render the full Mafia 1 HUD into a caller-owned RGBA8 scratch buffer,
/// clearing and reusing its existing heap capacity instead of allocating a
/// fresh multi-megabyte buffer on every frame.
///
/// Returns the clamped `[width, height]` dimensions actually rasterized into
/// `rgba_scratch` (whose length is set to `width * height * 4`).
pub fn build_hud_overlay_texture_with_assets_into(
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
    rgba_scratch: &mut Vec<u8>,
) -> [u32; 2] {
    let width = width.max(1);
    let height = height.max(1);
    let byte_len = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    rgba_scratch.clear();
    rgba_scratch.resize(byte_len, 0);
    composite_hud_rgba8_with_assets(rgba_scratch, width, height, telemetry, assets);
    [width, height]
}

struct HudFingerprintHasher(u64);

impl HudFingerprintHasher {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.0 ^= value;
        self.0 = self.0.wrapping_mul(Self::PRIME);
    }

    #[inline]
    fn write_bool(&mut self, value: bool) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_i32(&mut self, value: i32) {
        self.write_u64(value as i64 as u64);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_quantized_f32(&mut self, value: f32, scale: f32) {
        let q = if value.is_finite() {
            (value * scale).round().clamp(-1.0e12, 1.0e12) as i64
        } else {
            i64::MIN
        };
        self.write_u64(q as u64);
    }

    #[inline]
    fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        let bytes = s.as_bytes();
        let (chunks, rem) = bytes.as_chunks::<8>();
        for &chunk in chunks {
            self.write_u64(u64::from_le_bytes(chunk));
        }
        if !rem.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rem.len()].copy_from_slice(rem);
            self.write_u64(u64::from_le_bytes(tail));
        }
    }

    #[inline]
    fn write_opt_str(&mut self, value: Option<&str>) {
        match value {
            Some(s) => {
                self.write_u64(1);
                self.write_str(s);
            }
            None => self.write_u64(0),
        }
    }

    fn write_pause_overlay(&mut self, overlay: Option<&PauseMenuOverlay>) {
        match overlay {
            Some(menu) => {
                self.write_u64(1);
                self.write_str(&menu.title);
                self.write_u64(menu.selected_index as u64);
                self.write_str(&menu.footer_hint);
                self.write_u64(menu.items.len() as u64);
                for item in &menu.items {
                    self.write_str(item);
                }
            }
            None => self.write_u64(0),
        }
    }

    #[inline]
    fn finish(self) -> u64 {
        // SplitMix64 avalanche finalizer for uniform 64-bit mixing.
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Compute a deterministic 64-bit dirty-fingerprint over the visually relevant
/// quantized [`LiveHudTelemetry`], raster viewport, asset presence, and active
/// HUD overlays (pause, options, city map, garage/gunshop, Carcyclopedia,
/// credits, championship, subtitles, objectives, weapons, police).
///
/// Unrelated per-tick counters (`fps_or_tick`, `particle_tick`) only enter the
/// fingerprint through the specific animation phase buckets that are currently
/// visible on screen, so unchanged HUD frames hash identically and can skip
/// both CPU rasterization and GPU `update_texture` uploads.
pub fn hud_overlay_fingerprint(
    viewport: [u32; 2],
    telemetry: &LiveHudTelemetry,
    has_assets: bool,
) -> u64 {
    let mut h = HudFingerprintHasher::new();
    h.write_u32(viewport[0].max(1));
    h.write_u32(viewport[1].max(1));
    h.write_bool(has_assets);

    h.write_i32(telemetry.health);
    h.write_i32(telemetry.max_health);
    h.write_bool(telemetry.in_car);
    h.write_bool(telemetry.passenger);
    h.write_quantized_f32(sanitize_non_negative(telemetry.speed_kmh), 10.0);
    h.write_bool(telemetry.speedometer_mph);
    h.write_i32(telemetry.car_gear);
    h.write_quantized_f32(sanitize_unit(telemetry.car_rpm_norm), 200.0);

    for c in telemetry.player_pos {
        h.write_quantized_f32(sanitize_finite(c), 10.0);
    }
    let norm_yaw = sanitize_finite(telemetry.player_yaw_rad).rem_euclid(TAU);
    h.write_quantized_f32(norm_yaw, 200.0);

    h.write_u64(telemetry.radar_cars.len() as u64);
    for &[x, z] in &telemetry.radar_cars {
        h.write_quantized_f32(sanitize_finite(x), 4.0);
        h.write_quantized_f32(sanitize_finite(z), 4.0);
    }

    let mut has_pursuer = false;
    h.write_u64(telemetry.traffic_blips.len() as u64);
    for blip in &telemetry.traffic_blips {
        if blip.kind == RadarBlipKind::Pursuer {
            has_pursuer = true;
        }
        h.write_u32(blip.kind as u32);
        h.write_quantized_f32(sanitize_finite(blip.world_xz[0]), 4.0);
        h.write_quantized_f32(sanitize_finite(blip.world_xz[1]), 4.0);
    }

    h.write_opt_str(telemetry.subtitle_text.as_deref());
    h.write_opt_str(telemetry.objective_text.as_deref());
    h.write_str(&telemetry.mission_label);
    h.write_str(telemetry.camera_mode_label);

    h.write_u32(telemetry.police_alert as u32);
    let police_progress = sanitize_unit(telemetry.police_progress);
    h.write_quantized_f32(police_progress, 200.0);
    h.write_opt_str(telemetry.weapon_label.as_deref());
    match telemetry.weapon_ammo {
        Some((loaded, reserve)) => {
            h.write_u64(1);
            h.write_u32(u32::from(loaded));
            h.write_u32(u32::from(reserve));
        }
        None => h.write_u64(0),
    }
    h.write_bool(telemetry.weapon_holstered);
    h.write_bool(telemetry.headlights_on);
    h.write_bool(telemetry.is_night_mission);
    h.write_bool(telemetry.speed_limiter_on);
    h.write_opt_str(telemetry.mission_banner.as_deref());
    match telemetry.objective_distance_m {
        Some(dist) => {
            h.write_u64(1);
            h.write_quantized_f32(sanitize_non_negative(dist), 2.0);
        }
        None => h.write_u64(0),
    }

    h.write_pause_overlay(telemetry.pause_menu.as_ref());
    h.write_pause_overlay(telemetry.options_menu.as_ref());
    match telemetry.scene_selector.as_ref() {
        Some(sel) => {
            h.write_u64(1);
            h.write_str(&sel.title);
            h.write_u64(sel.selected_index as u64);
            h.write_str(&sel.footer_hint);
            h.write_u64(sel.items.len() as u64);
            for item in &sel.items {
                h.write_str(item);
            }
        }
        None => h.write_u64(0),
    }
    h.write_bool(telemetry.full_map_open);

    h.write_quantized_f32(sanitize_finite(telemetry.car_health).clamp(0.0, 100.0), 2.0);
    match telemetry.car_damage_bar {
        Some(v) => {
            h.write_u64(1);
            h.write_quantized_f32(sanitize_unit(v), 200.0);
        }
        None => h.write_u64(0),
    }
    let fuel = sanitize_unit(telemetry.car_fuel);
    h.write_quantized_f32(fuel, 200.0);
    match telemetry.cash_usd {
        Some(cash) => {
            h.write_u64(1);
            h.write_i32(cash);
        }
        None => h.write_u64(0),
    }

    let damage_flash = sanitize_unit(telemetry.damage_flash_alpha);
    h.write_quantized_f32(
        if damage_flash > 0.01 {
            damage_flash
        } else {
            0.0
        },
        200.0,
    );
    let blood_splash = sanitize_unit(telemetry.blood_splash_alpha);
    h.write_quantized_f32(
        if blood_splash > 0.01 {
            blood_splash
        } else {
            0.0
        },
        200.0,
    );
    h.write_bool(telemetry.reloading);
    h.write_bool(telemetry.game_over);
    h.write_bool(telemetry.campaign_failed);
    h.write_opt_str(telemetry.mission_failure_text.as_deref());
    h.write_opt_str(telemetry.status_toast.as_deref());

    h.write_bool(telemetry.cutscene_letterbox);
    h.write_quantized_f32(sanitize_unit(telemetry.cutscene_fade_alpha), 255.0);
    h.write_u32(telemetry.cutscene_fade_color);
    h.write_bool(telemetry.cutscene_overlay_opaque);
    match telemetry.cutscene_overlay_texture.as_ref() {
        Some(tex) => {
            h.write_u64(1);
            h.write_u32(tex.width);
            h.write_u32(tex.height);
            let bytes = tex.rgba.as_slice();
            h.write_u64(bytes.len() as u64);
            if bytes.len() <= 16_384 {
                let (chunks, rem) = bytes.as_chunks::<8>();
                for &chunk in chunks {
                    h.write_u64(u64::from_le_bytes(chunk));
                }
                if !rem.is_empty() {
                    let mut tail = [0u8; 8];
                    tail[..rem.len()].copy_from_slice(rem);
                    h.write_u64(u64::from_le_bytes(tail));
                }
            } else {
                // Deterministic strided content hash for large fullscreen textures.
                let samples = 512usize;
                let max_off = bytes.len() - 8;
                for i in 0..samples {
                    let off = (i * max_off) / (samples - 1);
                    let word = u64::from_le_bytes(bytes[off..off + 8].try_into().unwrap());
                    h.write_u64(word);
                }
            }
        }
        None => h.write_u64(0),
    }

    let rain = sanitize_unit(telemetry.rain_intensity);
    h.write_quantized_f32(if rain > 0.01 { rain } else { 0.0 }, 200.0);
    h.write_bool(telemetry.suppress_2d_world_fx);
    let mut animate_particles = rain > 0.01;
    if !telemetry.suppress_2d_world_fx {
        let muzzle = sanitize_unit(telemetry.muzzle_flash_alpha);
        h.write_quantized_f32(if muzzle > 0.01 { muzzle } else { 0.0 }, 200.0);
        let exhaust = sanitize_unit(telemetry.exhaust_smoke_alpha);
        let engine_smoke = sanitize_unit(telemetry.engine_smoke_alpha);
        if telemetry.in_car {
            h.write_quantized_f32(if exhaust > 0.01 { exhaust } else { 0.0 }, 200.0);
            h.write_quantized_f32(
                if engine_smoke > 0.01 {
                    engine_smoke
                } else {
                    0.0
                },
                200.0,
            );
            if exhaust > 0.01 || engine_smoke > 0.01 {
                animate_particles = true;
            }
        }
        let bfx = &telemetry.ballistics_fx;
        h.write_u32(bfx.muzzle_star_ms);
        if bfx.muzzle_star_ms > 0 {
            h.write_quantized_f32(bfx.muzzle_star_scale, 100.0);
        }
        h.write_u64(bfx.casings.len() as u64);
        for c in &bfx.casings {
            h.write_quantized_f32(c.x_norm, 500.0);
            h.write_quantized_f32(c.y_norm, 500.0);
            h.write_u32(c.age_ms / 16);
            h.write_bool(c.is_shotgun_hull);
        }
        h.write_u64(bfx.tracers.len() as u64);
        for t in &bfx.tracers {
            h.write_quantized_f32(t.start_x, 500.0);
            h.write_quantized_f32(t.start_y, 500.0);
            h.write_quantized_f32(t.end_x, 500.0);
            h.write_quantized_f32(t.end_y, 500.0);
            h.write_u32(t.age_ms / 16);
            h.write_bool(t.is_pellet);
            h.write_bool(t.is_enemy);
        }
        h.write_u64(bfx.sparks.len() as u64);
        for s in &bfx.sparks {
            h.write_quantized_f32(s.x_norm, 500.0);
            h.write_quantized_f32(s.y_norm, 500.0);
            h.write_u32(s.age_ms / 16);
        }
        h.write_u64(telemetry.thrown_projectiles.len() as u64);
        for p in &telemetry.thrown_projectiles {
            h.write_quantized_f32(p.screen_x_norm, 500.0);
            h.write_quantized_f32(p.screen_y_norm, 500.0);
            h.write_quantized_f32(p.scale, 100.0);
            h.write_bool(p.is_molotov);
            h.write_quantized_f32(p.spin_rad, 50.0);
        }
        h.write_u64(telemetry.fire_zones.len() as u64);
        for fz in &telemetry.fire_zones {
            h.write_quantized_f32(fz.screen_x_norm, 500.0);
            h.write_quantized_f32(fz.screen_y_norm, 500.0);
            h.write_quantized_f32(fz.radius_norm, 200.0);
            h.write_quantized_f32(fz.intensity, 100.0);
            h.write_quantized_f32(fz.phase, 20.0);
        }
        h.write_u64(telemetry.explosions.len() as u64);
        for ex in &telemetry.explosions {
            h.write_quantized_f32(ex.screen_x_norm, 500.0);
            h.write_quantized_f32(ex.screen_y_norm, 500.0);
            h.write_quantized_f32(ex.radius_norm, 200.0);
            h.write_quantized_f32(ex.progress, 200.0);
        }
    }
    if animate_particles {
        h.write_u64(telemetry.particle_tick % 100_000);
    }

    h.write_quantized_f32(sanitize_unit(telemetry.crosshair_spread), 200.0);
    h.write_quantized_f32(sanitize_unit(telemetry.crosshair_hit_flash), 200.0);

    h.write_u64(telemetry.hostile_blips.len() as u64);
    for &[x, z] in &telemetry.hostile_blips {
        h.write_quantized_f32(sanitize_finite(x), 4.0);
        h.write_quantized_f32(sanitize_finite(z), 4.0);
    }
    match telemetry.medkit_blip {
        Some([x, z]) => {
            h.write_u64(1);
            h.write_quantized_f32(sanitize_finite(x), 4.0);
            h.write_quantized_f32(sanitize_finite(z), 4.0);
        }
        None => h.write_u64(0),
    }

    h.write_opt_str(telemetry.interaction_prompt.as_deref());
    match telemetry.lockpick_progress {
        Some(p) => {
            h.write_u64(1);
            h.write_quantized_f32(sanitize_unit(p), 200.0);
        }
        None => h.write_u64(0),
    }
    h.write_bool(telemetry.crouching);
    h.write_bool(telemetry.in_tram);
    h.write_opt_str(telemetry.chapter_banner.as_deref());

    match telemetry.carcyclopedia.as_ref() {
        Some(card) => {
            h.write_u64(1);
            h.write_str(&card.car_name);
            h.write_str(&card.manufacturer_class);
            h.write_str(&card.index_label);
            h.write_u32(card.color_count);
            h.write_bool(card.auto_rotate);
            h.write_str(&card.footer_hint);
            h.write_u64(card.description_lines.len() as u64);
            for line in &card.description_lines {
                h.write_str(line);
            }
        }
        None => h.write_u64(0),
    }

    match telemetry.credits_screen.as_ref() {
        Some(credits) => {
            h.write_u64(1);
            h.write_str(&credits.header);
            h.write_quantized_f32(credits.scroll_y, 4.0);
            h.write_quantized_f32(credits.total_height, 4.0);
            h.write_str(&credits.footer_hint);
            h.write_u64(credits.lines.len() as u64);
            for line in &credits.lines {
                h.write_u32(line.credit_type);
                h.write_quantized_f32(line.y, 4.0);
                h.write_str(&line.title);
                h.write_str(&line.text);
                h.write_str(&line.text2);
            }
        }
        None => h.write_u64(0),
    }

    h.write_u32(u32::from(telemetry.police_tier));
    h.write_opt_str(telemetry.police_prompt.as_deref());
    let arrest = sanitize_unit(telemetry.arrest_progress);
    h.write_quantized_f32(if arrest > 0.01 { arrest } else { 0.0 }, 200.0);
    h.write_bool(telemetry.busted);

    match telemetry.championship_hud.as_ref() {
        Some(champ) => {
            h.write_u64(1);
            match champ.progress {
                Some(p) => {
                    h.write_u64(1);
                    h.write_u64(p.round as u64);
                    h.write_u32(p.lap);
                    h.write_u32(p.laps);
                    h.write_u32(p.position);
                    h.write_u32(p.lap_ms / 10);
                }
                None => h.write_u64(0),
            }
            h.write_str(&champ.phase_label);
            h.write_str(&champ.round_label);
            h.write_str(&champ.difficulty_label);
            h.write_str(&champ.car_label);
            h.write_str(&champ.best_lap_label);
            h.write_opt_str(champ.trophy_banner.as_deref());
            h.write_bool(champ.show_modal);
            h.write_str(&champ.footer_hint);
            h.write_u64(champ.standings.len() as u64);
            for (name, pts, best) in &champ.standings {
                h.write_str(name);
                h.write_u32(*pts);
                h.write_str(best);
            }
        }
        None => h.write_u64(0),
    }

    match telemetry.race_route.as_ref() {
        Some(route) => {
            h.write_u64(1);
            h.write_u64(route.len() as u64);
            for &[x, z] in route {
                h.write_quantized_f32(sanitize_finite(x), 2.0);
                h.write_quantized_f32(sanitize_finite(z), 2.0);
            }
        }
        None => h.write_u64(0),
    }

    match telemetry.vehicle_fire_warning_ms {
        Some(ms) => {
            h.write_u64(1);
            h.write_u32(ms / 50);
        }
        None => h.write_u64(0),
    }
    h.write_bool(telemetry.sniper_scope_active);
    h.write_opt_str(telemetry.city_service_prompt.as_deref());

    // Only hash animation phase buckets from `fps_or_tick` for active animated widgets.
    if has_pursuer {
        h.write_bool((telemetry.fps_or_tick / 10).is_multiple_of(2));
    }
    if telemetry.show_vehicle_instruments() && fuel <= 0.15 {
        h.write_bool((telemetry.fps_or_tick / 15).is_multiple_of(2));
    }
    if telemetry.police_alert != PoliceAlertKind::None {
        h.write_bool((telemetry.fps_or_tick / 12).is_multiple_of(2));
        if police_progress > 0.0 {
            h.write_u64((telemetry.fps_or_tick / 2) % 16);
        }
    }
    if !telemetry.busted {
        if telemetry.police_prompt.is_some() {
            h.write_bool((telemetry.fps_or_tick / 10).is_multiple_of(2));
        }
        if arrest > 0.01 {
            h.write_u64((telemetry.fps_or_tick / 2) % 14);
        }
    }
    if telemetry.full_map_open && telemetry.objective_text.is_some() {
        h.write_u64(telemetry.fps_or_tick / 500);
    }

    h.finish()
}

fn transparent_hud_texture([width, height]: [u32; 2]) -> lhr_render::Texture {
    let width = width.max(1);
    let height = height.max(1);
    lhr_render::Texture {
        width,
        height,
        rgba: vec![
            0;
            (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4)
        ],
        repeat: [false, false],
    }
}

impl PauseMenuOverlay {
    /// A script dialog owns the entire foreground. Leave the game scene
    /// visible under the scrim without adding the player HUD or radar.
    pub fn build_texture(
        &self,
        viewport: [u32; 2],
        assets: Option<&MafiaHudAssets>,
    ) -> lhr_render::Texture {
        let mut texture = transparent_hud_texture(viewport);
        let mut canvas = Canvas {
            rgba: &mut texture.rgba,
            width: texture.width as i32,
            height: texture.height as i32,
        };
        draw_pause_menu_overlay(&mut canvas, self, assets);
        texture
    }
}

/// Create a fullscreen design-canvas overlay [`lhr_render::Mesh`] carrying a
/// HUD [`lhr_render::Texture`] for `Renderer::render_scene_frame_with_overlay`.
pub fn build_hud_overlay_mesh(
    design: [f32; 2],
    texture: Arc<lhr_render::Texture>,
) -> lhr_render::Mesh {
    let dw = if design[0].is_finite() && design[0] > 0.0 {
        design[0]
    } else {
        texture.width as f32
    };
    let dh = if design[1].is_finite() && design[1] > 0.0 {
        design[1]
    } else {
        texture.height as f32
    };
    lhr_render::Mesh {
        vertices: vec![
            lhr_render::Vertex {
                position: [0.0, 0.0, 0.0],
                uv: [0.0, 0.0],
            },
            lhr_render::Vertex {
                position: [dw, 0.0, 0.0],
                uv: [1.0, 0.0],
            },
            lhr_render::Vertex {
                position: [dw, dh, 0.0],
                uv: [1.0, 1.0],
            },
            lhr_render::Vertex {
                position: [0.0, dh, 0.0],
                uv: [0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: Some(texture),
        material: lhr_render::RenderMaterial::Legacy,
    }
}

/// Alpha-composite the 1930s Mafia HUD directly onto an RGBA8 framebuffer.
///
/// Safely handles arbitrary viewport sizes (including tiny `64x64` targets and
/// degenerate zero-sized or short buffers) without out-of-bounds panics.
pub fn composite_hud_rgba8(rgba: &mut [u8], width: u32, height: u32, telemetry: &LiveHudTelemetry) {
    composite_hud_rgba8_with_assets(rgba, width, height, telemetry, None);
}

/// Alpha-composite the Mafia 1 HUD directly onto an RGBA8 framebuffer, using
/// original PC Mafia 1 HUD textures (`2int.tga`, `2intnoc.tga`, `0mapar.bmp`,
/// `0textura.tga`, `papir3.tga`) and Czech `MafiaBitmapFont` (`font0..2.gmf` +
/// `lang_cz.def`) when `assets` is `Some`.
///
/// Safely handles arbitrary viewport sizes (including tiny `64x64` targets and
/// degenerate zero-sized or short buffers) without out-of-bounds panics.
pub fn composite_hud_rgba8_with_assets(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
) {
    if width == 0 || height == 0 {
        return;
    }
    let Some(pixel_count) = (width as usize).checked_mul(height as usize) else {
        return;
    };
    let Some(byte_len) = pixel_count.checked_mul(4) else {
        return;
    };
    if rgba.len() < byte_len {
        return;
    }

    let layout = HudLayout::for_telemetry(width, height, telemetry);
    let mut canvas = Canvas {
        rgba: &mut rgba[..byte_len],
        width: width as i32,
        height: height as i32,
    };

    if let Some(ref credits) = telemetry.credits_screen {
        draw_credits_screen_overlay(&mut canvas, credits, assets);
        return;
    }

    if let Some(ref card) = telemetry.carcyclopedia {
        draw_carcyclopedia_info_plate(&mut canvas, card, assets);
        if let Some(ref selector) = telemetry.scene_selector {
            draw_scene_selector_overlay(&mut canvas, selector, assets);
        } else if let Some(ref options) = telemetry.options_menu {
            draw_pause_menu_overlay(&mut canvas, options, assets);
        } else if let Some(ref pause) = telemetry.pause_menu {
            draw_pause_menu_overlay(&mut canvas, pause, assets);
        }
        return;
    }

    // Campaign failure stops simulation, so neither the dialog nor an opaque
    // fade can be relied on to finish before the retry prompt is shown.
    if telemetry.cutscene_letterbox || telemetry.campaign_failed {
        if telemetry.cutscene_letterbox {
            draw_cutscene_letterbox(&mut canvas, &layout, telemetry, assets);
        }
        draw_cutscene_fade_overlay(&mut canvas, telemetry);
        if telemetry.campaign_failed || telemetry.game_over || telemetry.busted {
            draw_game_over_banner(&mut canvas, &layout, telemetry, assets);
        } else if let Some(ref selector) = telemetry.scene_selector {
            draw_scene_selector_overlay(&mut canvas, selector, assets);
        } else if let Some(ref options) = telemetry.options_menu {
            draw_pause_menu_overlay(&mut canvas, options, assets);
        } else if let Some(ref pause) = telemetry.pause_menu {
            draw_pause_menu_overlay(&mut canvas, pause, assets);
        }
        return;
    }

    draw_rain_streaks(&mut canvas, telemetry);
    if !telemetry.suppress_2d_world_fx {
        draw_exhaust_smoke(&mut canvas, telemetry);
        draw_engine_damage_smoke(&mut canvas, telemetry);
        draw_muzzle_flash(&mut canvas, telemetry);
        draw_ballistics_fx(&mut canvas, &layout, telemetry);
        draw_explosions_and_fire_fx(&mut canvas, &layout, telemetry);
    }
    draw_damage_flash(&mut canvas, telemetry);
    draw_blood_splash(&mut canvas, &layout, telemetry);
    let championship = telemetry.championship_hud.as_ref();
    let in_setup = championship.is_some_and(|c| c.show_modal);
    if telemetry.sniper_scope_active
        && !is_modal_or_map_open(telemetry)
        && !telemetry.game_over
        && !telemetry.busted
        && !in_setup
    {
        draw_sniper_scope_overlay(canvas.rgba, width, height);
    }
    if !in_setup {
        draw_radar_widget(&mut canvas, &layout, telemetry, assets);
    }
    if championship.is_none() {
        draw_cash_badge(&mut canvas, &layout, telemetry, assets);
        if !telemetry.full_map_open {
            draw_compass_dial(&mut canvas, &layout, telemetry, assets);
        }
        draw_health_card(&mut canvas, &layout, telemetry, assets);
        draw_weapon_card(&mut canvas, &layout, telemetry, assets);
        draw_crouch_stance_badge(&mut canvas, &layout, telemetry, assets);
        draw_aim_crosshair(&mut canvas, &layout, telemetry);
        if let Some(damage) = telemetry
            .car_damage_bar
            .filter(|_| !telemetry.full_map_open)
        {
            draw_car_damage_bar(&mut canvas, damage, assets);
        }
    }
    if telemetry.show_vehicle_instruments() && !in_setup {
        draw_speedometer_dial(&mut canvas, &layout, telemetry, assets);
        draw_headlights_pill(&mut canvas, &layout, telemetry, assets);
        draw_speed_limiter_pill(&mut canvas, &layout, telemetry, assets);
        if !telemetry.full_map_open {
            draw_vehicle_gauges(&mut canvas, &layout, telemetry, assets);
        }
    }
    if let Some(champ) = championship {
        if !champ.show_modal {
            race::draw_strip(&mut canvas, &layout, telemetry, champ, assets);
        }
    } else {
        draw_session_messages(&mut canvas, &layout, telemetry, assets);
    }
    draw_cutscene_fade_overlay(&mut canvas, telemetry);
    if let Some(ref selector) = telemetry.scene_selector {
        draw_scene_selector_overlay(&mut canvas, selector, assets);
    } else if let Some(ref options) = telemetry.options_menu {
        draw_pause_menu_overlay(&mut canvas, options, assets);
    } else if let Some(ref pause) = telemetry.pause_menu {
        draw_pause_menu_overlay(&mut canvas, pause, assets);
    } else if let Some(champ) = championship.filter(|c| c.show_modal) {
        draw_championship_modal_overlay(&mut canvas, champ, assets);
        draw_status_toast(&mut canvas, &layout, telemetry, assets);
    } else if telemetry.full_map_open {
        if telemetry.race_route.is_some() {
            race::draw_map(&mut canvas, &layout, telemetry, true);
        } else if championship.is_none() {
            draw_full_city_map_overlay(&mut canvas, telemetry, assets);
        }
    } else if telemetry.game_over || telemetry.busted {
        draw_game_over_banner(&mut canvas, &layout, telemetry, assets);
    }
}

fn draw_session_messages(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    draw_police_alert_badge(canvas, layout, telemetry, assets);
    draw_police_pursuit_overlay(canvas, layout, telemetry, assets);
    let active_mission_banner = telemetry
        .mission_banner
        .as_deref()
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty());
    let active_chapter_banner = telemetry
        .chapter_banner
        .as_deref()
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty());
    if active_mission_banner.is_some() {
        draw_mission_banner(canvas, layout, telemetry, assets);
    } else if active_chapter_banner.is_some() {
        draw_chapter_banner(canvas, layout, telemetry, assets);
    }
    let active_police_prompt = (!telemetry.busted)
        .then(|| {
            telemetry
                .police_prompt
                .as_deref()
                .map(clean_hud_localized_text)
                .filter(|s| !s.is_empty())
        })
        .flatten();
    let toast_duplicates_banner = telemetry
        .status_toast
        .as_deref()
        .map(clean_hud_localized_text)
        .filter(|s| !s.is_empty())
        .is_some_and(|toast| {
            let toast_lower = toast.to_lowercase();
            active_mission_banner
                .as_deref()
                .is_some_and(|b| b.to_lowercase() == toast_lower)
                || active_chapter_banner
                    .as_deref()
                    .is_some_and(|b| b.to_lowercase() == toast_lower)
                || active_police_prompt.as_deref().is_some_and(|p| {
                    let p_lower = p.to_lowercase();
                    p_lower == toast_lower
                        || (p_lower.starts_with("policie") && toast_lower.starts_with("policie"))
                })
        });
    if let Some(ms) = telemetry.vehicle_fire_warning_ms {
        race::draw_fire_warning(canvas, layout, telemetry, ms, assets);
    } else if !toast_duplicates_banner {
        draw_status_toast(canvas, layout, telemetry, assets);
    }
    draw_tram_riding_badge(canvas, layout, telemetry, assets);
    draw_lockpick_progress_bar(canvas, layout, telemetry, assets);
    draw_interaction_prompt(canvas, layout, telemetry, assets);
    draw_city_service_prompt(canvas, layout, telemetry, assets);
    draw_subtitle_bar(canvas, layout, telemetry, assets);
    draw_objective_card(canvas, layout, telemetry, assets);
}

/// Load a PNG from `png_path`, alpha-composite the 1930s Mafia HUD onto its
/// RGBA8 pixels, and write the updated PNG back to `png_path`.
pub fn composite_hud_on_png(png_path: &Path, telemetry: &LiveHudTelemetry) -> Result<(), String> {
    composite_hud_on_png_with_assets(png_path, telemetry, None)
}

/// Load a PNG from `png_path`, alpha-composite the Mafia 1 HUD (optionally
/// backed by real PC Mafia 1 HUD textures and Czech bitmap fonts) onto its
/// RGBA8 pixels, and write the updated PNG back to `png_path`.
pub fn composite_hud_on_png_with_assets(
    png_path: &Path,
    telemetry: &LiveHudTelemetry,
    assets: Option<&crate::mafia_hud_assets::MafiaHudAssets>,
) -> Result<(), String> {
    let bytes = std::fs::read(png_path)
        .map_err(|e| format!("Cannot read PNG '{}': {e}", png_path.display()))?;
    let (width, height, mut rgba) = decode_png_to_rgba8(&bytes)?;
    composite_hud_rgba8_with_assets(&mut rgba, width, height, telemetry, assets);
    let encoded = encode_rgba8_to_png_bytes(width, height, &rgba)?;
    std::fs::write(png_path, encoded)
        .map_err(|e| format!("Cannot write PNG '{}': {e}", png_path.display()))?;
    Ok(())
}

/// Encode an RGBA8 pixel buffer into standard PNG bytes (pure safe Rust, zero
/// external dependencies).
pub fn encode_rgba8_to_png_bytes(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    png_codec::encode_png_rgba8(width, height, rgba)
}

/// Decode a standard non-interlaced 8-bit PNG into `(width, height, rgba8)`
/// (pure safe Rust, zero external dependencies).
pub fn decode_png_to_rgba8(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    png_codec::decode_png_rgba8(bytes)
}

// ============================================================================
// 1930s Mafia Color Palette
// ============================================================================

const COL_PANEL_BG: [u8; 4] = [18, 15, 13, 212];
const COL_PANEL_RECESS: [u8; 4] = [9, 8, 7, 232];
const COL_BRASS_OUTER: [u8; 4] = [186, 146, 74, 245];
const COL_BRASS_HIGHLIGHT: [u8; 4] = [228, 194, 120, 250];
const COL_BRASS_SHADOW: [u8; 4] = [92, 68, 32, 240];
const COL_IVORY: [u8; 4] = [240, 230, 204, 255];
const COL_IVORY_BRIGHT: [u8; 4] = [252, 249, 240, 255];
const COL_CREAM_MUTED: [u8; 4] = [196, 182, 152, 235];
const COL_CRIMSON: [u8; 4] = [166, 26, 22, 255];
const COL_CRIMSON_BRIGHT: [u8; 4] = [224, 42, 32, 255];
const COL_RADAR_DISC: [u8; 4] = [14, 21, 18, 208];
const COL_RADAR_CROSSHAIR: [u8; 4] = [146, 126, 84, 96];
const COL_RADAR_RING: [u8; 4] = [146, 126, 84, 76];
const COL_RADAR_CAR_CYAN: [u8; 4] = [84, 220, 236, 255];
const COL_RADAR_CAR_GOLD: [u8; 4] = [246, 204, 86, 255];
const COL_RADAR_TRAFFIC_AMBER: [u8; 4] = [218, 152, 64, 215];
const COL_RADAR_TRAM_STEEL_BLUE: [u8; 4] = [90, 175, 245, 255];
const COL_RADAR_TRAM_BORDER: [u8; 4] = [10, 18, 28, 235];
const COL_RADAR_OBJECTIVE_GOLD: [u8; 4] = [255, 212, 64, 255];
const COL_RADAR_OBJECTIVE_BORDER: [u8; 4] = [44, 28, 8, 245];
const COL_RADAR_PURSUER_CRIMSON: [u8; 4] = [238, 28, 28, 255];
const COL_RADAR_PURSUER_RING: [u8; 4] = [255, 118, 96, 235];
const COL_RADAR_HOSTILE_CRIMSON: [u8; 4] = [232, 26, 26, 255];
const COL_RADAR_MEDKIT_EMERALD: [u8; 4] = [44, 232, 108, 255];
const COL_RADAR_GAS_STATION_GREEN: [u8; 4] = [46, 204, 113, 255];
const COL_RADAR_GARAGE_BLUE: [u8; 4] = [52, 152, 219, 255];
const COL_RADAR_GUNSHOP_CRIMSON: [u8; 4] = [231, 76, 60, 255];
const COL_RADAR_SERVICE_BORDER: [u8; 4] = [14, 12, 10, 235];

/// Returns `true` when `mission_name` identifies an open Lost Heaven city map
/// where retail gas stations, Salieri's Garage, and Yellow Pete's Gunshop
/// should appear on the mini-radar and full city map.
fn is_city_service_map(mission_name: &str) -> bool {
    let lower = mission_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if matches!(
        lower.as_str(),
        "freeride"
            | "freeridenoc"
            | "freeitaly"
            | "extreme"
            | "mesto"
            | "city"
            | "mise01"
            | "mise02"
            | "mise03"
            | "mise04"
            | "mise05"
            | "mise07"
            | "mise08"
            | "mise09"
            | "mise10"
            | "mise11"
            | "mise12"
            | "mise13"
            | "mise15"
            | "mise17"
            | "mise18"
            | "mise19"
            | "mise20"
    ) {
        return true;
    }
    lower.starts_with("free") || lower.ends_with("-mesto") || lower.contains("freeride")
}
const COL_MISSION_BANNER_BG: [u8; 4] = [84, 14, 14, 236];
const COL_MISSION_BANNER_INNER: [u8; 4] = [56, 10, 10, 224];
const COL_CHAPTER_BANNER_BG: [u8; 4] = [26, 15, 13, 238];
const COL_CHAPTER_BANNER_INNER: [u8; 4] = [44, 19, 15, 228];
const COL_PROMPT_PILL_BG: [u8; 4] = [18, 22, 18, 228];
const COL_WEAPON_MOLOTOV_ORANGE: [u8; 4] = [244, 118, 32, 255];
const COL_WEAPON_GRENADE_OLIVE: [u8; 4] = [136, 168, 76, 255];
const COL_MODAL_SCRIM: [u8; 4] = [8, 7, 6, 178];
const COL_MODAL_BG: [u8; 4] = [18, 15, 13, 242];
const COL_MODAL_HEADER_BG: [u8; 4] = [44, 14, 14, 244];
const COL_MODAL_ACTIVE_ROW: [u8; 4] = [138, 24, 20, 234];
const COL_PARCHMENT_BG: [u8; 4] = [226, 208, 174, 240];
const COL_PARCHMENT_HEADER_BG: [u8; 4] = [88, 22, 18, 238];
const COL_PARCHMENT_INK: [u8; 4] = [34, 22, 14, 255];
const COL_PARCHMENT_MUTED_INK: [u8; 4] = [78, 54, 34, 255];
const COL_PARCHMENT_BORDER_OUTER: [u8; 4] = [96, 66, 36, 248];
const COL_PARCHMENT_BORDER_INNER: [u8; 4] = [148, 108, 58, 232];
const COL_MODAL_ROW_ALT: [u8; 4] = [28, 24, 20, 110];
const COL_POLICE_NAVY_BG: [u8; 4] = [14, 24, 48, 232];
const COL_POLICE_NAVY_WANTED_BG: [u8; 4] = [20, 18, 42, 238];
const COL_POLICE_SIREN_RED: [u8; 4] = [226, 44, 38, 255];
const COL_POLICE_SIREN_BLUE: [u8; 4] = [48, 128, 240, 255];
const COL_WEAPON_PANEL_BG: [u8; 4] = [30, 20, 12, 224];
const COL_WEAPON_AMBER_ACCENT: [u8; 4] = [206, 144, 52, 235];
const COL_WEAPON_HOLSTER_MUTED: [u8; 4] = [210, 172, 114, 240];
const COL_HEADLIGHT_PILL_BG: [u8; 4] = [28, 25, 19, 226];
const COL_HEADLIGHT_IVORY_BORDER: [u8; 4] = [238, 226, 190, 245];
const COL_HEADLIGHT_IVORY_GLOW: [u8; 4] = [252, 245, 214, 255];
const COL_SUBTITLE_BG: [u8; 4] = [16, 13, 11, 218];
const COL_DIAL_FACE: [u8; 4] = [14, 12, 11, 232];
const COL_SHADOW: [u8; 4] = [0, 0, 0, 165];
const COL_CASH_GOLD: [u8; 4] = [248, 212, 92, 255];
const COL_RELOAD_AMBER: [u8; 4] = [248, 186, 62, 255];
const COL_FUEL_GOLD: [u8; 4] = [238, 178, 54, 250];
const COL_TOAST_MAHOGANY: [u8; 4] = [42, 16, 14, 222];

// ============================================================================
// Shared HUD Layout & Math Helpers
// ============================================================================

#[derive(Clone, Copy, Debug)]
struct HudLayout {
    scale: f32,
    safe_x: f32,
    radar_cx: f32,
    radar_cy: f32,
    radar_outer_r: f32,
    radar_inner_r: f32,
    card_x: f32,
    card_y: f32,
    card_w: f32,
    card_h: f32,
    bar_x: f32,
    bar_y: f32,
    bar_w: f32,
    bar_h: f32,
    speedo_cx: f32,
    speedo_cy: f32,
    speedo_outer_r: f32,
    speedo_inner_r: f32,
}

/// Integer bitmap text scale factor for fallback 5x7 HUD typography:
/// returns `1` below 960 px width, else `(sc * 2.0).round().clamp(1.0, 6.0) as i32`
/// (`2` at 720p, `3` at 1080p, `4` at 1440p, `6` at 4K).
fn hud_bitmap_text_scale(width: u32, sc: f32) -> i32 {
    if width < 960 {
        1
    } else {
        (sc * 2.0).round().clamp(1.0, 6.0) as i32
    }
}

impl HudLayout {
    fn for_telemetry(width: u32, height: u32, telemetry: &LiveHudTelemetry) -> Self {
        if telemetry.championship_hud.is_none() {
            return Self::for_viewport(width, height);
        }
        let sc = race::scale(width as f32, height as f32);
        let mut layout = Self::at_scale(width, height, sc);
        layout.radar_outer_r = 76.0 * sc;
        layout.radar_inner_r = 71.0 * sc;
        layout.radar_cx = layout.safe_x + 16.0 * sc + layout.radar_outer_r;
        layout.radar_cy = 16.0 * sc + layout.radar_outer_r;
        layout
    }

    fn for_viewport(width: u32, height: u32) -> Self {
        let w = width as f32;
        let h = height as f32;
        let hi_scale = (w / 1280.0).min(h / 720.0);
        let scale = if hi_scale >= 1.0 {
            hi_scale.clamp(1.0, 3.0)
        } else {
            // Scale uniformly down below 640x360 while preserving exact 1.0 proportions
            // across 640x360..1280x720 (4:3 800x600 / 1024x768 and 16:9 1280x720).
            (w / 640.0).min(h / 360.0).clamp(0.14, 1.0)
        };
        Self::at_scale(width, height, scale)
    }

    fn at_scale(width: u32, height: u32, scale: f32) -> Self {
        let w = width as f32;
        let h = height as f32;
        let safe_x = ((w - h * (16.0 / 9.0)).max(0.0) * 0.5).min(w * 0.12);
        // Top-left 112x112 circular radar at scale = 1.0 (radius 56, margin 16).
        let radar_outer_r = (56.0 * scale).max(4.0);
        let radar_bezel = (5.5 * scale).max(1.2);
        let radar_inner_r = (radar_outer_r - radar_bezel).max(2.0);
        let radar_margin = (16.0 * scale).max(2.0);
        let radar_cx = safe_x + radar_margin + radar_outer_r;
        let radar_cy = radar_margin + radar_outer_r;

        // Bottom-left health & status card (216x72 at scale = 1.0).
        let card_margin = (16.0 * scale).max(2.0);
        let card_w = (216.0 * scale).min((w * 0.48).max(12.0));
        let card_h = (72.0 * scale).min((h * 0.36).max(10.0));
        let card_x = safe_x + card_margin;
        let card_y = (h - card_margin - card_h).max(0.0);

        let pad_x = (12.0 * scale).max(2.0);
        let bar_x = card_x + pad_x;
        let bar_y = card_y + card_h * 0.38;
        let bar_w = (card_w - 2.0 * pad_x).max(4.0);
        let bar_h = (15.0 * scale).max(3.0);

        // Bottom-right analog speedometer dial (radius 64 at scale = 1.0).
        let speedo_outer_r = (64.0 * scale).max(5.0);
        let speedo_bezel = (6.5 * scale).max(1.4);
        let speedo_inner_r = (speedo_outer_r - speedo_bezel).max(2.5);
        let speedo_margin = (18.0 * scale).max(2.0);
        let speedo_cx = (w - safe_x - speedo_margin - speedo_outer_r).max(speedo_outer_r);
        let speedo_cy = (h - speedo_margin - speedo_outer_r).max(speedo_outer_r);

        Self {
            scale,
            safe_x,
            radar_cx,
            radar_cy,
            radar_outer_r,
            radar_inner_r,
            card_x,
            card_y,
            card_w,
            card_h,
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            speedo_cx,
            speedo_cy,
            speedo_outer_r,
            speedo_inner_r,
        }
    }
}

fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn sanitize_non_negative(v: f32) -> f32 {
    let f = sanitize_finite(v);
    if f < 0.0 {
        0.0
    } else {
        f
    }
}

fn sanitize_unit(v: f32) -> f32 {
    sanitize_finite(v).clamp(0.0, 1.0)
}

fn health_fraction(health: i32, max_health: i32) -> f32 {
    if max_health <= 0 {
        return 0.0;
    }
    (health.clamp(0, max_health) as f32 / max_health as f32).clamp(0.0, 1.0)
}

/// Crimson-to-gold gradient across normalized health `0.0..=1.0`.
fn health_bar_color(t: f32) -> [u8; 4] {
    let t = sanitize_unit(t);
    let r = lerp_u8(184, 224, t);
    let g = lerp_u8(30, 174, t);
    let b = lerp_u8(26, 62, t);
    [r, g, b, 248]
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    let v = a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0);
    v.round().clamp(0.0, 255.0) as u8
}

fn rgba_u8_to_f32(c: [u8; 4]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        c[3] as f32 / 255.0,
    ]
}

fn radar_vector(dx: f32, dz: f32, yaw: f32) -> glam::Vec2 {
    let (sy, cy) = yaw.sin_cos();
    glam::Vec2::new(dx * cy - dz * sy, -(dx * sy + dz * cy))
}

/// Project a world `[x, z]` point into the radar's local pixel offset
/// `[ox, oy]` (`+X` right, `-Y` forward/up), returning `None` if outside the
/// radar range.
fn world_to_radar_offset(
    player_pos: [f32; 3],
    player_yaw_rad: f32,
    car_xz: [f32; 2],
    max_range_m: f32,
    inner_radius: f32,
    scale: f32,
) -> Option<[f32; 2]> {
    if !car_xz[0].is_finite()
        || !car_xz[1].is_finite()
        || !player_pos[0].is_finite()
        || !player_pos[2].is_finite()
        || !player_yaw_rad.is_finite()
        || max_range_m <= 0.0
    {
        return None;
    }
    let dx = car_xz[0] - player_pos[0];
    let dz = car_xz[1] - player_pos[2];
    let dist_sq = dx * dx + dz * dz;
    if !dist_sq.is_finite() || dist_sq > max_range_m * max_range_m {
        return None;
    }
    let usable_r = (inner_radius - 3.5 * scale).max(1.0);
    let offset = radar_vector(dx, dz, player_yaw_rad) / max_range_m * usable_r;
    Some(offset.to_array())
}

/// Speedometer sweep angle (radians from 12-o'clock, clockwise positive):
/// spans `-135 deg` (7:30) through `0 deg` (12:00) to `+135 deg` (4:30).
fn dial_angle_for_norm(t: f32) -> f32 {
    let clamped = sanitize_unit(t);
    (-135.0_f32 + clamped * 270.0_f32).to_radians()
}

/// Unit direction vector in screen space (`+X` right, `+Y` down) for a
/// clockwise-from-up dial angle.
fn dial_dir(angle_rad: f32) -> (f32, f32) {
    let (s, c) = angle_rad.sin_cos();
    (s, -c)
}

fn displayed_speed(speed_kmh: f32, mph: bool) -> f32 {
    let kmh = sanitize_non_negative(speed_kmh);
    if mph {
        kmh * 0.621_371_2
    } else {
        kmh
    }
}

fn speed_dial_norm(speed_kmh: f32, mph: bool) -> f32 {
    let val = displayed_speed(speed_kmh, mph);
    let max_dial = if mph { 120.0 } else { 200.0 };
    (val / max_dial).clamp(0.0, 1.0)
}

fn format_gear_badge(gear: i32) -> &'static str {
    match gear {
        g if g < 0 => "R",
        0 => "N",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        _ => "5",
    }
}

fn format_speed_readout(speed_kmh: f32, mph: bool) -> String {
    let val = displayed_speed(speed_kmh, mph).round().clamp(0.0, 999.0) as u32;
    if mph {
        format!("{val} MPH")
    } else {
        format!("{val} KM/H")
    }
}

// ============================================================================
// GPU Quad Helpers
// ============================================================================

fn pixel_to_ndc(px: f32, py: f32, vw: f32, vh: f32) -> [f32; 2] {
    let x = ((sanitize_finite(px) / vw) * 2.0 - 1.0).clamp(-2.0, 2.0);
    let y = (1.0 - (sanitize_finite(py) / vh) * 2.0).clamp(-2.0, 2.0);
    [x, y]
}

fn make_hud_quad(corners: [[f32; 2]; 4], vw: f32, vh: f32, color: [f32; 4]) -> HudQuad {
    let pixel_positions = [
        [
            sanitize_finite(corners[0][0]),
            sanitize_finite(corners[0][1]),
        ],
        [
            sanitize_finite(corners[1][0]),
            sanitize_finite(corners[1][1]),
        ],
        [
            sanitize_finite(corners[2][0]),
            sanitize_finite(corners[2][1]),
        ],
        [
            sanitize_finite(corners[3][0]),
            sanitize_finite(corners[3][1]),
        ],
    ];
    let ndc_positions = [
        pixel_to_ndc(pixel_positions[0][0], pixel_positions[0][1], vw, vh),
        pixel_to_ndc(pixel_positions[1][0], pixel_positions[1][1], vw, vh),
        pixel_to_ndc(pixel_positions[2][0], pixel_positions[2][1], vw, vh),
        pixel_to_ndc(pixel_positions[3][0], pixel_positions[3][1], vw, vh),
    ];
    HudQuad {
        pixel_positions,
        ndc_positions,
        color: [
            sanitize_unit(color[0]),
            sanitize_unit(color[1]),
            sanitize_unit(color[2]),
            sanitize_unit(color[3]),
        ],
    }
}

fn push_rect_quad(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    out.push(make_hud_quad(
        [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
        vw,
        vh,
        color,
    ));
}

fn push_diamond_quad(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    cx: f32,
    cy: f32,
    half_radius: f32,
    color: [f32; 4],
) {
    if !cx.is_finite() || !cy.is_finite() || !half_radius.is_finite() || half_radius <= 0.0 {
        return;
    }
    out.push(make_hud_quad(
        [
            [cx, cy - half_radius],
            [cx + half_radius, cy],
            [cx, cy + half_radius],
            [cx - half_radius, cy],
        ],
        vw,
        vh,
        color,
    ));
}

fn push_segment_quad(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    p0: [f32; 2],
    p1: [f32; 2],
    thickness: f32,
    color: [f32; 4],
) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let len = (dx * dx + dy * dy).sqrt();
    if !len.is_finite() || len < 1e-4 {
        return;
    }
    let half = (thickness * 0.5).max(0.4);
    let nx = -dy / len * half;
    let ny = dx / len * half;
    out.push(make_hud_quad(
        [
            [p0[0] + nx, p0[1] + ny],
            [p1[0] + nx, p1[1] + ny],
            [p1[0] - nx, p1[1] - ny],
            [p0[0] - nx, p0[1] - ny],
        ],
        vw,
        vh,
        color,
    ));
}

/// Approximate a filled disc as radial trapezoid/triangle-pair quads around
/// `(cx, cy)`.
fn push_polygon_disc_quads(
    out: &mut Vec<HudQuad>,
    vw: f32,
    vh: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    segments: usize,
    color: [f32; 4],
) {
    if radius <= 0.0 || segments < 4 {
        return;
    }
    // Pair adjacent wedges into quads `[center, v0, v1, v2]`.
    let pairs = (segments / 2).max(2);
    let total = pairs * 2;
    for i in 0..pairs {
        let a0 = (i * 2) as f32 / total as f32 * TAU;
        let a1 = (i * 2 + 1) as f32 / total as f32 * TAU;
        let a2 = (i * 2 + 2) as f32 / total as f32 * TAU;
        let v0 = [cx + a0.cos() * radius, cy + a0.sin() * radius];
        let v1 = [cx + a1.cos() * radius, cy + a1.sin() * radius];
        let v2 = [cx + a2.cos() * radius, cy + a2.sin() * radius];
        out.push(make_hud_quad([[cx, cy], v0, v1, v2], vw, vh, color));
    }
}

// ============================================================================
// Software RGBA8 Canvas & Anti-Aliased Primitives
// ============================================================================

struct Canvas<'a> {
    rgba: &'a mut [u8],
    width: i32,
    height: i32,
}

impl Canvas<'_> {
    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, color: [u8; 4], coverage: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let cov = coverage.clamp(0.0, 1.0);
        if cov <= 0.0 || color[3] == 0 {
            return;
        }
        let src_a = (color[3] as f32 / 255.0) * cov;
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let dst = &mut self.rgba[idx..idx + 4];
        let dst_a = dst[3] as f32 / 255.0;
        let out_a = src_a + dst_a * (1.0 - src_a);
        if out_a <= 1e-6 {
            return;
        }
        let inv_out_a = 1.0 / out_a;
        for ch in 0..3 {
            let s = color[ch] as f32;
            let d = dst[ch] as f32;
            let blended = (s * src_a + d * dst_a * (1.0 - src_a)) * inv_out_a;
            dst[ch] = blended.round().clamp(0.0, 255.0) as u8;
        }
        dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    fn fill_rect(&mut self, x0: f32, y0: f32, w: f32, h: f32, color: [u8; 4]) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let ix0 = (x0.floor() as i32).max(0);
        let iy0 = (y0.floor() as i32).max(0);
        let ix1 = ((x0 + w).ceil() as i32).min(self.width);
        let iy1 = ((y0 + h).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let cy = ((y as f32 + 1.0).min(y0 + h) - (y as f32).max(y0)).clamp(0.0, 1.0);
            for x in ix0..ix1 {
                let cx = ((x as f32 + 1.0).min(x0 + w) - (x as f32).max(x0)).clamp(0.0, 1.0);
                self.blend_pixel(x, y, color, cx * cy);
            }
        }
    }

    fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, thickness: f32, color: [u8; 4]) {
        let t = thickness.max(1.0).min(w * 0.5).min(h * 0.5);
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h - t, w, t, color);
        self.fill_rect(x, y + t, t, (h - 2.0 * t).max(0.0), color);
        self.fill_rect(x + w - t, y + t, t, (h - 2.0 * t).max(0.0), color);
    }

    fn fill_circle_aa(&mut self, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
        if radius <= 0.0 {
            return;
        }
        let ix0 = ((cx - radius - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - radius - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + radius + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + radius + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let dy = (y as f32 + 0.5) - cy;
            for x in ix0..ix1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Soft radial-falloff disc for smoke plumes, embers, and explosion halos.
    fn fill_soft_disc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: [u8; 4],
        peak_alpha: f32,
    ) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !rx.is_finite()
            || !ry.is_finite()
            || !peak_alpha.is_finite()
            || rx <= 0.25
            || ry <= 0.25
            || peak_alpha <= 0.002
        {
            return;
        }
        let peak = peak_alpha.clamp(0.0, 1.0);
        let ix0 = ((cx - rx).floor() as i32).max(0);
        let iy0 = ((cy - ry).floor() as i32).max(0);
        let ix1 = ((cx + rx).ceil() as i32).min(self.width);
        let iy1 = ((cy + ry).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let ny = ((y as f32 + 0.5) - cy) / ry;
            let ny2 = ny * ny;
            for x in ix0..ix1 {
                let nx = ((x as f32 + 0.5) - cx) / rx;
                let dist_sq = nx * nx + ny2;
                if dist_sq >= 1.0 {
                    continue;
                }
                let falloff = 1.0 - dist_sq.sqrt();
                let cov = falloff * falloff * peak;
                if cov > 0.002 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    fn stroke_ring_aa(&mut self, cx: f32, cy: f32, r_inner: f32, r_outer: f32, color: [u8; 4]) {
        if r_outer <= r_inner || r_outer <= 0.0 {
            return;
        }
        let ix0 = ((cx - r_outer - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - r_outer - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + r_outer + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + r_outer + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let dy = (y as f32 + 0.5) - cy;
            for x in ix0..ix1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov_out = (r_outer + 0.5 - dist).clamp(0.0, 1.0);
                let cov_in = (dist - (r_inner - 0.5)).clamp(0.0, 1.0);
                let cov = cov_out.min(cov_in);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased dial arc from `norm_start` to `norm_end` along the 270-deg
    /// speedometer sweep.
    fn stroke_dial_arc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        r_inner: f32,
        r_outer: f32,
        norm_start: f32,
        norm_end: f32,
        color: [u8; 4],
    ) {
        if r_outer <= r_inner || norm_end <= norm_start {
            return;
        }
        let a_start = dial_angle_for_norm(norm_start);
        let a_end = dial_angle_for_norm(norm_end);
        let ix0 = ((cx - r_outer - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - r_outer - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + r_outer + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + r_outer + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let dy = (y as f32 + 0.5) - cy;
            for x in ix0..ix1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist < r_inner - 1.0 || dist > r_outer + 1.0 {
                    continue;
                }
                // Angle clockwise from up: atan2(dx, -dy) in [-PI, PI].
                let angle = dx.atan2(-dy);
                if angle < a_start || angle > a_end {
                    continue;
                }
                let cov_out = (r_outer + 0.5 - dist).clamp(0.0, 1.0);
                let cov_in = (dist - (r_inner - 0.5)).clamp(0.0, 1.0);
                let cov = cov_out.min(cov_in);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased tapered capsule segment (for speedometer needle, dial ticks,
    /// and player chevron).
    fn draw_tapered_segment_aa(
        &mut self,
        p0: [f32; 2],
        p1: [f32; 2],
        r0: f32,
        r1: f32,
        color: [u8; 4],
        clip_circle: Option<(f32, f32, f32)>,
    ) {
        let vx = p1[0] - p0[0];
        let vy = p1[1] - p0[1];
        let len_sq = vx * vx + vy * vy;
        let max_r = r0.max(r1).max(0.5);
        let min_x = p0[0].min(p1[0]) - max_r - 1.5;
        let max_x = p0[0].max(p1[0]) + max_r + 1.5;
        let min_y = p0[1].min(p1[1]) - max_r - 1.5;
        let max_y = p0[1].max(p1[1]) + max_r + 1.5;
        let ix0 = (min_x.floor() as i32).max(0);
        let iy0 = (min_y.floor() as i32).max(0);
        let ix1 = (max_x.ceil() as i32).min(self.width);
        let iy1 = (max_y.ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                if let Some((ccx, ccy, cr)) = clip_circle {
                    let cdx = px - ccx;
                    let cdy = py - ccy;
                    if cdx * cdx + cdy * cdy > cr * cr {
                        continue;
                    }
                }
                let t = if len_sq > 1e-6 {
                    (((px - p0[0]) * vx + (py - p0[1]) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = p0[0] + vx * t;
                let cy = p0[1] + vy * t;
                let dx = px - cx;
                let dy = py - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let rad = r0 + (r1 - r0) * t;
                let cov = (rad + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    fn fill_circle_clipped_aa(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        color: [u8; 4],
        clip_cx: f32,
        clip_cy: f32,
        clip_r: f32,
    ) {
        let ix0 = ((cx - radius - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - radius - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + radius + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + radius + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let cdx = px - clip_cx;
                let cdy = py - clip_cy;
                let clip_cov = (clip_r + 0.5 - (cdx * cdx + cdy * cdy).sqrt()).clamp(0.0, 1.0);
                if clip_cov <= 0.0 {
                    continue;
                }
                let dx = px - cx;
                let dy = py - cy;
                let cov = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) * clip_cov;
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased 45-degree diamond clipped strictly inside a circular region
    /// (used for steel-blue railway tram blips on the mini-radar).
    #[allow(clippy::too_many_arguments)]
    fn fill_diamond_clipped_aa(
        &mut self,
        cx: f32,
        cy: f32,
        half_radius: f32,
        color: [u8; 4],
        clip_cx: f32,
        clip_cy: f32,
        clip_r: f32,
    ) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !half_radius.is_finite()
            || half_radius <= 0.0
            || !clip_cx.is_finite()
            || !clip_cy.is_finite()
            || !clip_r.is_finite()
            || clip_r <= 0.0
        {
            return;
        }
        let ix0 = ((cx - half_radius - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - half_radius - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + half_radius + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + half_radius + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let cdx = px - clip_cx;
                let cdy = py - clip_cy;
                let clip_cov = (clip_r + 0.5 - (cdx * cdx + cdy * cdy).sqrt()).clamp(0.0, 1.0);
                if clip_cov <= 0.0 {
                    continue;
                }
                let manhattan = (px - cx).abs() + (py - cy).abs();
                let cov = (half_radius + 0.5 - manhattan).clamp(0.0, 1.0) * clip_cov;
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Anti-aliased axis-aligned square clipped strictly inside a circular region
    /// (used for steel-blue garage blips on the mini-radar).
    #[allow(clippy::too_many_arguments)]
    fn fill_square_clipped_aa(
        &mut self,
        cx: f32,
        cy: f32,
        half_extent: f32,
        color: [u8; 4],
        clip_cx: f32,
        clip_cy: f32,
        clip_r: f32,
    ) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !half_extent.is_finite()
            || half_extent <= 0.0
            || !clip_cx.is_finite()
            || !clip_cy.is_finite()
            || !clip_r.is_finite()
            || clip_r <= 0.0
        {
            return;
        }
        let ix0 = ((cx - half_extent - 1.5).floor() as i32).max(0);
        let iy0 = ((cy - half_extent - 1.5).floor() as i32).max(0);
        let ix1 = ((cx + half_extent + 1.5).ceil() as i32).min(self.width);
        let iy1 = ((cy + half_extent + 1.5).ceil() as i32).min(self.height);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let cdx = px - clip_cx;
                let cdy = py - clip_cy;
                let clip_cov = (clip_r + 0.5 - (cdx * cdx + cdy * cdy).sqrt()).clamp(0.0, 1.0);
                if clip_cov <= 0.0 {
                    continue;
                }
                let chebyshev = (px - cx).abs().max((py - cy).abs());
                let cov = (half_extent + 0.5 - chebyshev).clamp(0.0, 1.0) * clip_cov;
                if cov > 0.0 {
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    /// Render a crisp 5x7 ASCII bitmap string with a 1px dark drop shadow.
    fn draw_text(
        &mut self,
        x: i32,
        y: i32,
        text: &str,
        pixel_scale: i32,
        color: [u8; 4],
        shadow: bool,
    ) {
        let s = pixel_scale.max(1);
        let advance = 6 * s;
        let mut cursor_x = x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row_idx, &row_bits) in glyph.iter().enumerate() {
                for col_idx in 0..5 {
                    if (row_bits & (1 << (4 - col_idx))) != 0 {
                        let gx = cursor_x + col_idx * s;
                        let gy = y + (row_idx as i32) * s;
                        if shadow {
                            for sy in 0..s {
                                for sx in 0..s {
                                    self.blend_pixel(gx + sx + 1, gy + sy + 1, COL_SHADOW, 1.0);
                                }
                            }
                        }
                        for sy in 0..s {
                            for sx in 0..s {
                                self.blend_pixel(gx + sx, gy + sy, color, 1.0);
                            }
                        }
                    }
                }
            }
            cursor_x += advance;
        }
    }
    /// Render text using a real PC Mafia 1 Czech [`MafiaBitmapFont`] when
    /// available, falling back cleanly to the built-in 5x7 ASCII bitmap font.
    #[allow(clippy::too_many_arguments)]
    fn draw_hud_text(
        &mut self,
        x: f32,
        y: f32,
        text: &str,
        font: Option<&MafiaBitmapFont>,
        line_height_px: f32,
        fallback_scale: i32,
        color: [u8; 4],
        shadow: bool,
    ) {
        if let Some(f) = font {
            f.draw_text_rgba8(
                self.rgba,
                self.width as u32,
                self.height as u32,
                x,
                y,
                line_height_px,
                color,
                shadow,
                text,
            );
        } else {
            self.draw_text(
                x.round() as i32,
                y.round() as i32,
                text,
                fallback_scale,
                color,
                shadow,
            );
        }
    }
}

fn hud_font(assets: Option<&MafiaHudAssets>) -> Option<&MafiaBitmapFont> {
    assets.and_then(|a| a.font_hud.as_ref().or(a.font_menu.as_ref()))
}

fn menu_font(assets: Option<&MafiaHudAssets>) -> Option<&MafiaBitmapFont> {
    assets.and_then(|a| a.font_menu.as_ref().or(a.font_hud.as_ref()))
}

fn title_font(assets: Option<&MafiaHudAssets>) -> Option<&MafiaBitmapFont> {
    assets.and_then(|a| {
        a.font_title
            .as_ref()
            .or(a.font_menu.as_ref())
            .or(a.font_hud.as_ref())
    })
}

fn measure_hud_text(
    text: &str,
    font: Option<&MafiaBitmapFont>,
    line_height_px: f32,
    fallback_scale: i32,
) -> f32 {
    if let Some(f) = font {
        f.measure_width_px(text, line_height_px)
    } else {
        text_width_px(text, fallback_scale) as f32
    }
}

fn text_width_px(text: &str, pixel_scale: i32) -> i32 {
    let count = text.chars().count() as i32;
    if count <= 0 {
        return 0;
    }
    let s = pixel_scale.max(1);
    count * 6 * s - s
}

// ============================================================================
// HUD Widgets (Software Compositor)
// ============================================================================

fn draw_radar_widget(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if race::draw_map(canvas, layout, telemetry, false) {
        return;
    }
    // Missing course geometry still permits a local contact radar, never city streets.
    let assets =
        assets.filter(|_| telemetry.championship_hud.is_none() && telemetry.race_route.is_none());
    let cx = layout.radar_cx;
    let cy = layout.radar_cy;
    let r_out = layout.radar_outer_r;
    let r_in = layout.radar_inner_r;
    let sc = layout.scale;
    let yaw = sanitize_finite(telemetry.player_yaw_rad);

    // Soft drop shadow halo.
    canvas.fill_circle_aa(
        cx + 1.5 * sc,
        cy + 2.0 * sc,
        r_out + 1.5 * sc,
        [0, 0, 0, 110],
    );
    // Real Lost Heaven street map disc (`maps/0mapar.bmp`) rotated by player yaw,
    // or dark translucent procedural radar disc when assets are absent.
    if let Some(city_map) = assets.and_then(|a| a.city_map.as_ref()) {
        canvas.fill_circle_aa(cx, cy, r_in + 0.5, [14, 18, 16, 224]);
        let map_u = 0.5 + sanitize_finite(telemetry.player_pos[0]) / 4400.0;
        let map_v = 0.5 - sanitize_finite(telemetry.player_pos[2]) / 4400.0;
        blit_rotated_map_disc(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            city_map,
            cx.round() as i32,
            cy.round() as i32,
            r_in.round().max(1.0) as i32,
            map_u,
            map_v,
            0.085,
            yaw,
            0.92,
        );
    } else {
        canvas.fill_circle_aa(cx, cy, r_in + 0.5, COL_RADAR_DISC);
    }

    // Subtle concentric range ring and crosshairs inside the disc.
    canvas.stroke_ring_aa(
        cx,
        cy,
        (r_in * 0.5 - 0.6 * sc).max(0.5),
        r_in * 0.5 + 0.6 * sc,
        COL_RADAR_RING,
    );
    canvas.draw_tapered_segment_aa(
        [cx - r_in + 1.5 * sc, cy],
        [cx + r_in - 1.5 * sc, cy],
        (0.5 * sc).max(0.35),
        (0.5 * sc).max(0.35),
        COL_RADAR_CROSSHAIR,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        [cx, cy - r_in + 1.5 * sc],
        [cx, cy + r_in - 1.5 * sc],
        (0.5 * sc).max(0.35),
        (0.5 * sc).max(0.35),
        COL_RADAR_CROSSHAIR,
        Some((cx, cy, r_in)),
    );

    // Brass Art-Deco multi-stepped bezel.
    let mid_r = r_in + (r_out - r_in) * 0.35;
    let hi_r = r_in + (r_out - r_in) * 0.72;
    canvas.stroke_ring_aa(cx, cy, r_in, mid_r, COL_BRASS_SHADOW);
    canvas.stroke_ring_aa(cx, cy, mid_r, hi_r, COL_BRASS_OUTER);
    canvas.stroke_ring_aa(cx, cy, hi_r, r_out, COL_BRASS_HIGHLIGHT);

    // Ambient living-city traffic & railway tram blips (drawn under mission cars, strictly clipped inside r_in).
    let traffic_r = (2.0 * sc).max(0.9);
    let tram_half = (2.75 * sc).max(1.25);
    let blip_r = (3.0 * sc).max(1.2);
    for blip in &telemetry.traffic_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            blip.world_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            match blip.kind {
                RadarBlipKind::TrafficCar => {
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        traffic_r + 0.75 * sc,
                        [8, 8, 8, 190],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        traffic_r,
                        COL_RADAR_TRAFFIC_AMBER,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::MissionCar => {
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        blip_r + 0.75 * sc,
                        [8, 8, 8, 190],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(bx, by, blip_r, COL_RADAR_CAR_GOLD, cx, cy, r_in);
                }
                RadarBlipKind::RailwayTram => {
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        tram_half + (1.0 * sc).max(0.6),
                        COL_RADAR_TRAM_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        tram_half,
                        COL_RADAR_TRAM_STEEL_BLUE,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::GasStation => {
                    let svc_half = (3.1 * sc).max(1.3);
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GAS_STATION_GREEN,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Garage => {
                    let svc_half = (2.8 * sc).max(1.2);
                    canvas.fill_square_clipped_aa(
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_square_clipped_aa(
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GARAGE_BLUE,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Gunshop => {
                    let svc_half = (3.2 * sc).max(1.3);
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half + (1.0 * sc).max(0.6),
                        COL_RADAR_SERVICE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        svc_half,
                        COL_RADAR_GUNSHOP_CRIMSON,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        (svc_half * 0.42).max(0.6),
                        COL_RADAR_OBJECTIVE_GOLD,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Objective | RadarBlipKind::Pursuer => {
                    // Rendered in the priority mission-contact pass above ambient traffic.
                }
            }
        }
    }

    // Radar mission car blips rotated by player_yaw_rad and strictly clipped inside r_in.
    for (idx, &car_xz) in telemetry.radar_cars.iter().enumerate() {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            car_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            let blip_color = if idx % 2 == 0 {
                COL_RADAR_CAR_CYAN
            } else {
                COL_RADAR_CAR_GOLD
            };
            canvas.fill_circle_clipped_aa(bx, by, blip_r + 1.0 * sc, [8, 8, 8, 220], cx, cy, r_in);
            canvas.fill_circle_clipped_aa(bx, by, blip_r, blip_color, cx, cy, r_in);
        }
    }

    // Priority mission contacts: Objective (gold diamond) & Pursuer (pulsing ringed crimson dot).
    let obj_half = (3.6 * sc).max(1.5);
    let pursuer_r = (3.2 * sc).max(1.3);
    let pursuer_pulse = if (telemetry.fps_or_tick / 10).is_multiple_of(2) {
        1.25
    } else {
        0.92
    };
    for blip in &telemetry.traffic_blips {
        if !matches!(blip.kind, RadarBlipKind::Objective | RadarBlipKind::Pursuer) {
            continue;
        }
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            blip.world_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            match blip.kind {
                RadarBlipKind::Objective => {
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        obj_half + (1.2 * sc).max(0.7),
                        COL_RADAR_OBJECTIVE_BORDER,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        obj_half,
                        COL_RADAR_OBJECTIVE_GOLD,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_diamond_clipped_aa(
                        bx,
                        by,
                        (obj_half * 0.35).max(0.6),
                        COL_IVORY_BRIGHT,
                        cx,
                        cy,
                        r_in,
                    );
                }
                RadarBlipKind::Pursuer => {
                    let ring_r = pursuer_r * pursuer_pulse + (1.5 * sc).max(0.7);
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        ring_r + (0.9 * sc).max(0.5),
                        [12, 4, 4, 210],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        ring_r,
                        COL_RADAR_PURSUER_RING,
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        pursuer_r + (0.6 * sc).max(0.35),
                        [24, 6, 6, 225],
                        cx,
                        cy,
                        r_in,
                    );
                    canvas.fill_circle_clipped_aa(
                        bx,
                        by,
                        pursuer_r,
                        COL_RADAR_PURSUER_CRIMSON,
                        cx,
                        cy,
                        r_in,
                    );
                }
                _ => {}
            }
        }
    }

    // Hostile gangster/enemy blips: crisp crimson diamonds strictly clipped inside r_in.
    let hostile_half = (3.3 * sc).max(1.3);
    for &hostile_xz in &telemetry.hostile_blips {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            hostile_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            canvas.fill_diamond_clipped_aa(
                bx,
                by,
                hostile_half + (1.0 * sc).max(0.6),
                [18, 4, 4, 235],
                cx,
                cy,
                r_in,
            );
            canvas.fill_diamond_clipped_aa(
                bx,
                by,
                hostile_half,
                COL_RADAR_HOSTILE_CRIMSON,
                cx,
                cy,
                r_in,
            );
            canvas.fill_diamond_clipped_aa(
                bx,
                by,
                (hostile_half * 0.35).max(0.5),
                [255, 112, 96, 240],
                cx,
                cy,
                r_in,
            );
        }
    }

    // Nearby wall Medkit blip: bright emerald green cross (+) strictly clipped inside r_in.
    if let Some(medkit_xz) = telemetry.medkit_blip {
        if let Some([ox, oy]) = world_to_radar_offset(
            telemetry.player_pos,
            yaw,
            medkit_xz,
            RADAR_WORLD_RANGE_METERS,
            r_in,
            sc,
        ) {
            let bx = cx + ox;
            let by = cy + oy;
            let arm = (3.8 * sc).max(1.5);
            let thick = (1.3 * sc).max(0.6);
            canvas.fill_circle_clipped_aa(
                bx,
                by,
                arm + (1.2 * sc).max(0.6),
                [8, 22, 12, 225],
                cx,
                cy,
                r_in,
            );
            canvas.draw_tapered_segment_aa(
                [bx - arm, by],
                [bx + arm, by],
                thick,
                thick,
                COL_RADAR_MEDKIT_EMERALD,
                Some((cx, cy, r_in)),
            );
            canvas.draw_tapered_segment_aa(
                [bx, by - arm],
                [bx, by + arm],
                thick,
                thick,
                COL_RADAR_MEDKIT_EMERALD,
                Some((cx, cy, r_in)),
            );
            canvas.fill_circle_clipped_aa(
                bx,
                by,
                (thick * 0.72).max(0.45),
                [196, 255, 214, 245],
                cx,
                cy,
                r_in,
            );
        }
    }

    // Keep north on the outer bezel, clear of the objective at the inner edge.
    let (sy, cy_yaw) = yaw.sin_cos();
    let north_r = r_out;
    let nx = cx + (-sy) * north_r;
    let ny = cy + (-cy_yaw) * north_r;
    let badge_r = (6.5 * sc).max(1.8);
    canvas.fill_circle_aa(nx, ny, badge_r, COL_CRIMSON);
    canvas.stroke_ring_aa(
        nx,
        ny,
        (badge_r - 1.0 * sc).max(0.5),
        badge_r,
        COL_BRASS_HIGHLIGHT,
    );
    if sc >= 0.55 {
        let tx = (nx - 2.5).round() as i32;
        let ty = (ny - 3.5).round() as i32;
        canvas.draw_text(tx, ty, "N", 1, COL_IVORY_BRIGHT, true);
    }

    // Keep an off-radar destination visible even if it is due north.
    objectives::draw_compass(layout, telemetry, |tip, end, radius, color| {
        canvas.draw_tapered_segment_aa(tip, end, radius, radius, color, Some((cx, cy, r_in)));
    });

    // Bright ivory player chevron pointing UP at radar center.
    let tip = [cx, cy - 6.5 * sc];
    let left_wing = [cx - 5.2 * sc, cy + 4.8 * sc];
    let right_wing = [cx + 5.2 * sc, cy + 4.8 * sc];
    let notch = [cx, cy + 1.8 * sc];
    let shadow_w = (2.1 * sc).max(0.8);
    let chev_w = (1.3 * sc).max(0.6);
    canvas.draw_tapered_segment_aa(
        tip,
        left_wing,
        shadow_w,
        shadow_w,
        COL_SHADOW,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        tip,
        right_wing,
        shadow_w,
        shadow_w,
        COL_SHADOW,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        tip,
        left_wing,
        chev_w,
        chev_w,
        COL_IVORY_BRIGHT,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        tip,
        right_wing,
        chev_w,
        chev_w,
        COL_IVORY_BRIGHT,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        left_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        right_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        Some((cx, cy, r_in)),
    );
}

/// Exact Tommy health plate sub-rect from `maps/1int.tga`
/// (`G_IndicatorsClass::_PridejWingPodklad`, `g_indicators.cpp:526-548`:
/// `u = 0..204/256`, `v = 73/256..96/256`).
///
/// On retail `64×256` `1int.tga` this slices `[0, 73, 51, 23]` (Tommy's portrait
/// and crimson health bar without bleeding into wingmen or gear digits); on a
/// synthetic `256×256` atlas it slices `[0, 73, 204, 23]`. Smaller placeholder
/// textures fall back to the full texture.
fn int_hud_health_src_rect(int_hud: &lhr_assets::Texture) -> [u32; 4] {
    if int_hud.width >= 64 && int_hud.height >= 256 {
        let sy = (int_hud.height as f32 * (73.0 / 256.0)).round() as u32;
        let sw = (int_hud.width as f32 * (204.0 / 256.0)).round().max(1.0) as u32;
        let sh = (int_hud.height as f32 * (23.0 / 256.0)).round().max(1.0) as u32;
        [
            0,
            sy.min(int_hud.height.saturating_sub(1)),
            sw.min(int_hud.width),
            sh.min(int_hud.height.saturating_sub(sy)).max(1),
        ]
    } else {
        [0, 0, int_hud.width, int_hud.height]
    }
}

/// Exact ammo/weapon plate sub-rect from `maps/1int.tga`
/// (`G_IndicatorsClass::_PridejAmmoPodklad`, `g_indicators.cpp:551-573`:
/// `u = 0..252/256`, `v = 1/256..24/256`).
///
/// On retail `64×256` `1int.tga` this slices `[0, 1, 63, 23]`; on a synthetic
/// `256×256` atlas it slices `[0, 1, 252, 23]`. Smaller placeholder textures
/// fall back to the full texture.
fn int_hud_ammo_src_rect(int_hud: &lhr_assets::Texture) -> [u32; 4] {
    if int_hud.width >= 64 && int_hud.height >= 256 {
        let sy = (int_hud.height as f32 * (1.0 / 256.0)).round() as u32;
        let sw = (int_hud.width as f32 * (252.0 / 256.0)).round().max(1.0) as u32;
        let sh = (int_hud.height as f32 * (23.0 / 256.0)).round().max(1.0) as u32;
        [
            0,
            sy.min(int_hud.height.saturating_sub(1)),
            sw.min(int_hud.width),
            sh.min(int_hud.height.saturating_sub(sy)).max(1),
        ]
    } else {
        [0, 0, int_hud.width, int_hud.height]
    }
}

fn draw_health_card(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let sc = layout.scale;

    // Real Mafia 1 bottom-left health plate (`maps/1int.tga`, normalized
    // `u = 0..204/256, v = 73/256..96/256` -> `[0, 73, 51, 23]` on retail `64x256`)
    // + authentic `maps/1numbers.tga` health digits (`digit * 11, 0, 11, 16`, ITC_ALPHA).
    if let Some(int_hud) = assets.and_then(|a| a.int_hud.as_ref()) {
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let margin = (16.0 * sc).max(2.0);
        let plate_w = (204.0 * sc).min((w * 0.46).max(12.0));
        let plate_h = (42.0 * sc).min((h * 0.20).max(10.0));
        let px = layout.card_x.clamp(0.0, (w - plate_w).max(0.0));
        let py = (h - margin - plate_h).max(0.0);

        // Subtle drop shadow + dark translucent backing for clean contrast over bright scenes.
        canvas.fill_rect(
            px + 2.0 * sc,
            py + 2.0 * sc,
            plate_w,
            plate_h,
            [0, 0, 0, 125],
        );
        canvas.fill_rect(px, py, plate_w, plate_h, [14, 11, 9, 172]);

        let health_src = int_hud_health_src_rect(int_hud);
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            int_hud,
            health_src,
            [
                px.round() as i32,
                py.round() as i32,
                plate_w.round().max(1.0) as i32,
                plate_h.round().max(1.0) as i32,
            ],
            true,
            0.96,
        );

        // Red health fill bar positioned to the right of Tommy's portrait and left of the digits.
        let frac = health_fraction(telemetry.health, telemetry.max_health);
        let bar_x = px + plate_w * 0.30;
        let bar_y = py + plate_h * 0.66;
        let bar_w = (plate_w * 0.44).max(4.0);
        let bar_h = (plate_h * 0.22).max(2.5);
        canvas.fill_rect(bar_x, bar_y, bar_w, bar_h, [18, 8, 8, 215]);
        canvas.stroke_rect(
            bar_x - 1.0,
            bar_y - 1.0,
            bar_w + 2.0,
            bar_h + 2.0,
            1.0,
            COL_BRASS_SHADOW,
        );
        if frac > 0.0 {
            let fill_w = (bar_w * frac).max(1.0);
            canvas.fill_rect(bar_x, bar_y, fill_w, bar_h, COL_CRIMSON_BRIGHT);
            let hi_h = (2.0 * sc).max(1.0).min(bar_h * 0.35);
            canvas.fill_rect(bar_x, bar_y, fill_w, hi_h, [255, 190, 170, 90]);
        }

        // Authentic `maps/1numbers.tga` health digits right-aligned on the plate
        // (`G_IndicatorsClass::_PridejWingLives`: 11x16 texels per digit, ITC_ALPHA).
        let health_val = telemetry.health.clamp(0, telemetry.max_health.max(0)) as u32;
        if let Some(numbers_tex) = assets.and_then(|a| a.numbers.as_ref()) {
            let digit_w = (14.0 * sc).max(3.0).min(plate_w * 0.14);
            let digit_h = (22.0 * sc).max(4.0).min(plate_h * 0.62);
            let mut cursor_x = px + plate_w - (6.0 * sc).max(2.0) - digit_w;
            let digit_y = py + (plate_h - digit_h) * 0.5;
            let mut rem = health_val;
            for _ in 0..3 {
                let d = rem % 10;
                let src_rect = if numbers_tex.width >= 110 && numbers_tex.height >= 16 {
                    [d * 11, 0, 11, 16]
                } else {
                    let cell_w = (numbers_tex.width / 10).max(1);
                    [
                        (d * cell_w).min(numbers_tex.width.saturating_sub(1)),
                        0,
                        cell_w,
                        numbers_tex.height.max(1),
                    ]
                };
                blit_texture_region(
                    canvas.rgba,
                    canvas.width as u32,
                    canvas.height as u32,
                    numbers_tex,
                    src_rect,
                    [
                        cursor_x.round() as i32,
                        digit_y.round() as i32,
                        digit_w.round().max(1.0) as i32,
                        digit_h.round().max(1.0) as i32,
                    ],
                    false,
                    0.98,
                );
                rem /= 10;
                if rem == 0 {
                    break;
                }
                cursor_x -= if d == 1 {
                    digit_w * 0.55
                } else {
                    digit_w * 0.90
                };
            }
        } else if sc >= 0.55 {
            let font = hud_font(assets);
            let line_h = (15.0 * sc).clamp(10.0, 48.0);
            let health_str = format!("{health_val}");
            let hw = measure_hud_text(&health_str, font, line_h, 1);
            let rx = (px + plate_w - hw - 6.0 * sc).max(px + 4.0);
            let ry = py + (plate_h - line_h) * 0.5;
            let num_color = if frac < 0.28 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_BRASS_HIGHLIGHT
            };
            canvas.draw_hud_text(rx, ry, &health_str, font, line_h, 1, num_color, true);
        }
        return;
    }

    let x = layout.card_x;
    let y = layout.card_y;
    let w = layout.card_w;
    let h = layout.card_h;

    // Shadow + dark translucent card interior.
    canvas.fill_rect(x + 2.0 * sc, y + 2.0 * sc, w, h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, w, h, COL_PANEL_BG);

    // Double brass Art-Deco border.
    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(x, y, w, h, outer_t, COL_BRASS_OUTER);
    if w > 12.0 && h > 10.0 {
        let inset = outer_t + (1.5 * sc).max(1.0);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (w - 2.0 * inset).max(1.0),
            (h - 2.0 * inset).max(1.0),
            (1.0 * sc).max(0.7),
            COL_BRASS_SHADOW,
        );
    }

    // Recessed health bar track.
    canvas.fill_rect(
        layout.bar_x,
        layout.bar_y,
        layout.bar_w,
        layout.bar_h,
        COL_PANEL_RECESS,
    );
    canvas.stroke_rect(
        layout.bar_x - 1.0,
        layout.bar_y - 1.0,
        layout.bar_w + 2.0,
        layout.bar_h + 2.0,
        1.0,
        COL_BRASS_SHADOW,
    );

    // Crimson-to-gold gradient fill across health bar.
    let frac = health_fraction(telemetry.health, telemetry.max_health);
    if frac > 0.0 {
        let fill_w = (layout.bar_w * frac).max(1.0);
        let ix0 = layout.bar_x.floor() as i32;
        let ix1 = (layout.bar_x + fill_w).ceil() as i32;
        let span = layout.bar_w.max(1.0);
        for px in ix0..ix1 {
            let local_t = ((px as f32 - layout.bar_x) / span).clamp(0.0, 1.0);
            let col = health_bar_color(local_t);
            canvas.fill_rect(px as f32, layout.bar_y, 1.0, layout.bar_h, col);
        }
        // Subtle top highlight strip along the filled bar.
        let hi_h = (2.5 * sc).max(1.0).min(layout.bar_h * 0.35);
        canvas.fill_rect(
            layout.bar_x,
            layout.bar_y,
            fill_w,
            hi_h,
            [255, 244, 212, 72],
        );
    }
    // Quarter tick dividers (25%, 50%, 75%) across the health bar.
    if layout.bar_w >= 24.0 {
        for q in 1..4 {
            let qx = layout.bar_x + layout.bar_w * (q as f32 * 0.25);
            canvas.fill_rect(qx, layout.bar_y, 1.0, layout.bar_h, [18, 14, 12, 130]);
        }
    }

    // Crisp typography when panel is large enough to host readable text.
    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let label_x = layout.bar_x;
        let top_y = if font.is_some() {
            y + 5.0 * sc
        } else {
            y + 9.0 * sc
        };
        let health_label = if font.is_some() { "ZDRAVÍ" } else { "HEALTH" };
        canvas.draw_hud_text(
            label_x,
            top_y,
            health_label,
            font,
            line_h,
            1,
            COL_IVORY,
            true,
        );

        let health_val = telemetry.health.clamp(0, telemetry.max_health.max(0));
        let health_str = format!("{health_val}");
        let hw = measure_hud_text(&health_str, font, line_h, 1);
        let right_x = (layout.bar_x + layout.bar_w - hw).max(label_x);
        let num_color = if frac < 0.28 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        canvas.draw_hud_text(
            right_x,
            top_y,
            &health_str,
            font,
            line_h,
            1,
            num_color,
            true,
        );

        // Bottom row: mission label + ON FOOT / DRIVING + camera mode.
        let bot_h = (11.5 * sc).clamp(8.5, 13.0);
        let bot_y = if font.is_some() {
            layout.bar_y + layout.bar_h + 4.0 * sc
        } else {
            layout.bar_y + layout.bar_h + 7.0 * sc
        };
        let mission_clean: String = telemetry.mission_label.chars().take(10).collect();
        let mode_tag = if telemetry.in_car {
            "DRIVING"
        } else {
            "ON FOOT"
        };
        let cam_clean: String = telemetry.camera_mode_label.chars().take(6).collect();
        let status_left = if mission_clean.is_empty() {
            mode_tag.to_string()
        } else {
            format!("{mission_clean} {mode_tag}")
        };
        canvas.draw_hud_text(
            label_x,
            bot_y,
            &status_left,
            font,
            bot_h,
            1,
            COL_CREAM_MUTED,
            true,
        );

        if !cam_clean.is_empty() {
            let cw = measure_hud_text(&cam_clean, font, bot_h, 1);
            let cam_x = layout.bar_x + layout.bar_w - cw;
            let left_end = label_x + measure_hud_text(&status_left, font, bot_h, 1) + 4.0;
            if cam_x > left_end {
                canvas.draw_hud_text(
                    cam_x,
                    bot_y,
                    &cam_clean,
                    font,
                    bot_h,
                    1,
                    COL_BRASS_OUTER,
                    true,
                );
            }
        }
    }
}

/// Select the best available retail speedometer texture (`2int*.tga`) for the
/// current day/night lighting and KM/H vs MPH unit setting, returning
/// `(texture, using_mph_dial)` where `using_mph_dial` is `true` iff an MPH dial
/// (`0..160 mph`) texture was selected.
fn select_speedometer_dial(
    assets: Option<&MafiaHudAssets>,
    is_night_mission: bool,
    speedometer_mph: bool,
) -> Option<(&lhr_assets::Texture, bool)> {
    let a = assets?;
    match (is_night_mission, speedometer_mph) {
        (true, true) => a
            .tachometer_night_mph
            .as_ref()
            .map(|t| (t, true))
            .or_else(|| a.tachometer_day_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_night.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_day.as_ref().map(|t| (t, false))),
        (false, true) => a
            .tachometer_day_mph
            .as_ref()
            .map(|t| (t, true))
            .or_else(|| a.tachometer_night_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_day.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_night.as_ref().map(|t| (t, false))),
        (true, false) => a
            .tachometer_night
            .as_ref()
            .map(|t| (t, false))
            .or_else(|| a.tachometer_day.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_night_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_day_mph.as_ref().map(|t| (t, true))),
        (false, false) => a
            .tachometer_day
            .as_ref()
            .map(|t| (t, false))
            .or_else(|| a.tachometer_night.as_ref().map(|t| (t, false)))
            .or_else(|| a.tachometer_day_mph.as_ref().map(|t| (t, true)))
            .or_else(|| a.tachometer_night_mph.as_ref().map(|t| (t, true))),
    }
}

fn draw_speedometer_dial(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let cx = layout.speedo_cx;
    let cy = layout.speedo_cy;
    let r_out = layout.speedo_outer_r;
    let r_in = layout.speedo_inner_r;
    let sc = layout.scale;
    let px = sc.round().max(1.0) as i32;

    // Real Mafia 1 speedometer (`maps/2int.tga`, `2intnoc.tga`, `2intmph.tga`, `2intnocmph.tga`).
    if let Some((dial, using_mph_dial)) = select_speedometer_dial(
        assets,
        telemetry.is_night_mission,
        telemetry.speedometer_mph,
    ) {
        let vw = canvas.width as f32;
        let vh = canvas.height as f32;
        let dx0 = (cx - r_out).round() as i32;
        let dy0 = (cy - r_out).round() as i32;
        let dw = (r_out * 2.0).round().max(1.0) as i32;
        let dh = dw;
        let dial_src = if dial.width >= 256 && dial.height >= 256 {
            // Same UV bounds as IndicatorsState's tachometr_ciselnik_verts.
            // 180 is the instrument's layout size. The atlas cell is only
            // 160 texels wide, with other dials immediately left and below it.
            [95, 2, 160, 160]
        } else {
            [0, 0, dial.width, dial.height]
        };
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            dial,
            dial_src,
            [dx0, dy0, dw, dh],
            true,
            0.96,
        );

        // Use the same pivot and full sweep as the scene instruments.
        // Retail `2intmph.tga` / `2intnocmph.tga` print `0..160 MPH` across the same
        // 306° sweep as `2int.tga` / `2intnoc.tga` (`0..240 KM/H`).
        let unit = dw as f32 / 180.0;
        let (speed_def, speed_val) = if using_mph_dial {
            (
                crate::indicators::NeedleDef {
                    range: 160.0,
                    ..crate::indicators::TACHOMETER_DEF_SPEED
                },
                displayed_speed(telemetry.speed_kmh, true),
            )
        } else {
            (
                crate::indicators::TACHOMETER_DEF_SPEED,
                sanitize_non_negative(telemetry.speed_kmh),
            )
        };
        let speed_cx = dx0 as f32 + speed_def.x * unit;
        let speed_cy = dy0 as f32 + speed_def.y * unit;
        let needle = crate::indicators::compute_needle_corners(
            &speed_def,
            speed_val,
            [dx0 as f32, dy0 as f32],
            [unit; 2],
        );
        let midpoint = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let tail = midpoint(needle.tail_left, needle.tail_right);
        let tip = midpoint(needle.tip_left, needle.tip_right);
        let tail_r = (2.2 * sc).max(0.8);
        let tip_r = (0.8 * sc).max(0.4);
        let needle_col = if telemetry.is_night_mission {
            [220, 42, 32, 255]
        } else {
            [116, 19, 13, 255]
        };
        canvas.draw_tapered_segment_aa(
            [tail[0] + 1.2 * sc, tail[1] + 1.5 * sc],
            [tip[0] + 1.2 * sc, tip[1] + 1.5 * sc],
            tail_r + 0.3,
            tip_r + 0.2,
            [0, 0, 0, 145],
            Some((speed_cx, speed_cy, r_out)),
        );
        canvas.draw_tapered_segment_aa(
            tail,
            tip,
            tail_r,
            tip_r,
            needle_col,
            Some((speed_cx, speed_cy, r_out)),
        );
        let cap_r = (4.5 * sc).max(1.5);
        canvas.fill_circle_aa(speed_cx, speed_cy, cap_r, COL_BRASS_SHADOW);
        canvas.fill_circle_aa(speed_cx, speed_cy, cap_r * 0.68, COL_BRASS_HIGHLIGHT);

        // Analog Fuel needle inside the bottom `1/4  1/2  3/4` fuel arc of `2int.tga`
        // (`TACHOMETER_DEF_FUEL`: pivot `(90.5, 163.5)` in 180-unit dial coords, -45°..+45°).
        let fuel_norm = sanitize_unit(telemetry.car_fuel);
        let fuel_def = &crate::indicators::TACHOMETER_DEF_FUEL;
        let fuel_needle = crate::indicators::compute_needle_corners(
            fuel_def,
            fuel_norm,
            [dx0 as f32, dy0 as f32],
            [unit; 2],
        );
        let fuel_tail = midpoint(fuel_needle.tail_left, fuel_needle.tail_right);
        let fuel_tip = midpoint(fuel_needle.tip_left, fuel_needle.tip_right);
        let fuel_tail_r = (1.5 * sc).max(0.6);
        let fuel_tip_r = (0.65 * sc).max(0.35);
        canvas.draw_tapered_segment_aa(
            [fuel_tail[0] + 0.8 * sc, fuel_tail[1] + 1.0 * sc],
            [fuel_tip[0] + 0.8 * sc, fuel_tip[1] + 1.0 * sc],
            fuel_tail_r + 0.2,
            fuel_tip_r + 0.15,
            [0, 0, 0, 130],
            Some((speed_cx, speed_cy, r_out)),
        );
        canvas.draw_tapered_segment_aa(
            fuel_tail,
            fuel_tip,
            fuel_tail_r,
            fuel_tip_r,
            needle_col,
            Some((speed_cx, speed_cy, r_out)),
        );
        let fuel_cap_x = dx0 as f32 + fuel_def.x * unit;
        let fuel_cap_y = dy0 as f32 + fuel_def.y * unit;
        let fuel_cap_r = (2.3 * sc).max(1.0);
        canvas.fill_circle_aa(fuel_cap_x, fuel_cap_y, fuel_cap_r, COL_BRASS_SHADOW);
        canvas.fill_circle_aa(
            fuel_cap_x,
            fuel_cap_y,
            fuel_cap_r * 0.65,
            COL_BRASS_HIGHLIGHT,
        );

        // Low-fuel warning lamp when fuel <= 15% (`maps/2intbenal.tga` or glowing crimson fallback).
        if fuel_norm <= 0.15 {
            let warn_size = (16.0 * unit).max(4.0);
            let warn_x = (dx0 as f32 + 57.0 * unit).clamp(0.0, (vw - warn_size).max(0.0));
            let warn_y = (dy0 as f32 + 148.0 * unit).clamp(0.0, (vh - warn_size).max(0.0));
            let pulse_alpha = if (telemetry.fps_or_tick / 15).is_multiple_of(2) {
                1.0_f32
            } else {
                0.72_f32
            };
            if let Some(fuel_lamp) = assets.and_then(|a| a.fuel_warning.as_ref()) {
                blit_texture_region(
                    canvas.rgba,
                    canvas.width as u32,
                    canvas.height as u32,
                    fuel_lamp,
                    [0, 0, fuel_lamp.width, fuel_lamp.height],
                    [
                        warn_x.round() as i32,
                        warn_y.round() as i32,
                        warn_size.round().max(1.0) as i32,
                        warn_size.round().max(1.0) as i32,
                    ],
                    true,
                    pulse_alpha,
                );
            } else {
                let lcx = warn_x + warn_size * 0.5;
                let lcy = warn_y + warn_size * 0.5;
                let lr = (warn_size * 0.42).max(1.5);
                let a_halo = (110.0 * pulse_alpha).round() as u8;
                let a_core = (248.0 * pulse_alpha).round() as u8;
                canvas.fill_circle_aa(lcx, lcy, lr * 1.45, [224, 34, 24, a_halo]);
                canvas.fill_circle_aa(lcx, lcy, lr, [242, 46, 32, a_core]);
                canvas.fill_circle_aa(lcx, lcy, lr * 0.45, [255, 198, 130, a_core]);
            }
        }

        // Analog RPM tachometer sub-dial cleanly docked above-left of the main speedometer
        // (`TACHOMETER_DEF_REVS`: 200°..520° sweep, zero overlap with left pills or main dial).
        let rpm_r_out = (26.0 * sc).max(4.0);
        let rpm_bezel = (2.8 * sc).max(0.8);
        let rpm_r_in = (rpm_r_out - rpm_bezel).max(2.0);
        let rpm_cx = cx - r_out * 0.44;
        let rpm_cy = cy - r_out - rpm_r_out - 6.0 * sc;
        if rpm_cx - rpm_r_out >= 0.0
            && rpm_cx + rpm_r_out <= vw
            && rpm_cy - rpm_r_out >= 0.0
            && rpm_cy + rpm_r_out <= cy - r_out
        {
            let rpm_norm = sanitize_unit(telemetry.car_rpm_norm);
            let rpm_face_col = if telemetry.is_night_mission {
                [30, 26, 17, 238]
            } else {
                [22, 20, 17, 232]
            };
            canvas.fill_circle_aa(
                rpm_cx + 1.5 * sc,
                rpm_cy + 1.8 * sc,
                rpm_r_out + 1.0 * sc,
                [0, 0, 0, 120],
            );
            canvas.fill_circle_aa(rpm_cx, rpm_cy, rpm_r_in + 0.5, rpm_face_col);
            let rpm_mid_r = rpm_r_in + rpm_bezel * 0.42;
            canvas.stroke_ring_aa(rpm_cx, rpm_cy, rpm_r_in, rpm_mid_r, COL_BRASS_SHADOW);
            canvas.stroke_ring_aa(rpm_cx, rpm_cy, rpm_mid_r, rpm_r_out, COL_BRASS_OUTER);

            // 9 radial RPM tick marks across TACHOMETER_DEF_REVS sweep (redline >= 75%).
            let revs_def = &crate::indicators::TACHOMETER_DEF_REVS;
            for step in 0..=8 {
                let t = step as f32 / 8.0;
                let angle = revs_def.angle + t * revs_def.angle_range;
                let (dx, dy) = dial_dir(angle);
                let t_out = rpm_r_in - 1.5 * sc;
                let t_in = rpm_r_in - if step % 2 == 0 { 5.2 * sc } else { 3.5 * sc };
                let t_col = if step >= 6 {
                    COL_CRIMSON_BRIGHT
                } else {
                    COL_IVORY
                };
                canvas.draw_tapered_segment_aa(
                    [rpm_cx + dx * t_in, rpm_cy + dy * t_in],
                    [rpm_cx + dx * t_out, rpm_cy + dy * t_out],
                    (0.75 * sc).max(0.4),
                    (0.75 * sc).max(0.4),
                    t_col,
                    Some((rpm_cx, rpm_cy, rpm_r_in)),
                );
            }

            let rpm_x0 = rpm_cx - rpm_r_out;
            let rpm_y0 = rpm_cy - rpm_r_out;
            let rpm_unit = (rpm_r_out * 2.0) / 76.0;
            let rpm_needle = crate::indicators::compute_needle_corners(
                revs_def,
                rpm_norm,
                [rpm_x0, rpm_y0],
                [rpm_unit; 2],
            );
            let rpm_tail = midpoint(rpm_needle.tail_left, rpm_needle.tail_right);
            let rpm_tip = midpoint(rpm_needle.tip_left, rpm_needle.tip_right);
            let rpm_needle_col = if rpm_norm >= 0.78 || telemetry.car_gear < 0 {
                COL_CRIMSON_BRIGHT
            } else {
                needle_col
            };
            canvas.draw_tapered_segment_aa(
                [rpm_tail[0] + 0.9 * sc, rpm_tail[1] + 1.1 * sc],
                [rpm_tip[0] + 0.9 * sc, rpm_tip[1] + 1.1 * sc],
                (1.5 * sc).max(0.6),
                (0.65 * sc).max(0.35),
                [0, 0, 0, 130],
                Some((rpm_cx, rpm_cy, rpm_r_in)),
            );
            canvas.draw_tapered_segment_aa(
                rpm_tail,
                rpm_tip,
                (1.4 * sc).max(0.6),
                (0.6 * sc).max(0.35),
                rpm_needle_col,
                Some((rpm_cx, rpm_cy, rpm_r_in)),
            );
            let rpm_cap_r = (2.6 * sc).max(1.0);
            canvas.fill_circle_aa(rpm_cx, rpm_cy, rpm_cap_r, COL_BRASS_SHADOW);
            canvas.fill_circle_aa(rpm_cx, rpm_cy, rpm_cap_r * 0.68, COL_BRASS_HIGHLIGHT);
        }

        // Authentic Mafia 1 top-right amber diamond speed-limiter lamp (`60` km/h / `40` mph)
        // when the speed limiter is engaged (`INDF_SPEED_LIMITER`, `g_indicators.cpp:3588`).
        if telemetry.speed_limiter_on {
            let lim_r = (13.5 * sc).max(3.0);
            let lim_cx = cx + r_out * 0.54;
            let lim_cy = cy - r_out - lim_r - 7.0 * sc;
            if lim_cx - lim_r >= 0.0
                && lim_cx + lim_r <= vw
                && lim_cy - lim_r >= 0.0
                && lim_cy + lim_r <= cy - r_out
            {
                canvas.fill_diamond_clipped_aa(
                    lim_cx + 1.2 * sc,
                    lim_cy + 1.5 * sc,
                    lim_r + 1.2 * sc,
                    [0, 0, 0, 125],
                    lim_cx + 1.2 * sc,
                    lim_cy + 1.5 * sc,
                    lim_r + 4.0 * sc,
                );
                canvas.fill_circle_aa(lim_cx, lim_cy, lim_r * 1.12, [244, 176, 44, 62]);
                canvas.fill_diamond_clipped_aa(
                    lim_cx,
                    lim_cy,
                    lim_r,
                    [44, 30, 10, 245],
                    lim_cx,
                    lim_cy,
                    lim_r + 2.0 * sc,
                );
                canvas.fill_diamond_clipped_aa(
                    lim_cx,
                    lim_cy,
                    (lim_r - (1.8 * sc).max(0.8)).max(1.0),
                    [232, 166, 46, 250],
                    lim_cx,
                    lim_cy,
                    lim_r + 2.0 * sc,
                );
                if sc >= 0.55 {
                    let lim_label = if telemetry.speedometer_mph {
                        "40"
                    } else {
                        "60"
                    };
                    let font = hud_font(assets);
                    let lim_line_h = (10.5 * sc).max(7.5);
                    let lw = measure_hud_text(lim_label, font, lim_line_h, 1);
                    let lx = lim_cx - lw * 0.5;
                    let ly = if font.is_some() {
                        lim_cy - lim_line_h * 0.5
                    } else {
                        lim_cy - 3.5
                    };
                    canvas.draw_hud_text(
                        lx,
                        ly,
                        lim_label,
                        font,
                        lim_line_h,
                        1,
                        [24, 16, 8, 255],
                        false,
                    );
                }
            }
        }

        if sc >= 0.55 {
            let font = hud_font(assets);
            // Draw only the compact gear letter (`1`, `2`, `3`, `R`, `N`) cleanly inside
            // the small center window of the dial — never overlap the `225 240` markings.
            let gear_h = (14.0 * unit).max(7.0);
            let gear_str = format_gear_badge(telemetry.car_gear);
            let gw = measure_hud_text(gear_str, font, gear_h, px);
            let gx = speed_cx - gw * 0.5;
            let glyph_h = if font.is_some() {
                gear_h
            } else {
                (7 * px) as f32
            };
            let gy = dy0 as f32 + 70.0 * unit - glyph_h * 0.5;
            let gear_col = if telemetry.car_gear < 0 {
                COL_CRIMSON_BRIGHT
            } else {
                COL_BRASS_HIGHLIGHT
            };
            canvas.draw_hud_text(gx, gy, gear_str, font, gear_h, px, gear_col, true);

            // Sleek Czech `KM/H` or `MPH` readout pill cleanly to the left of the dial (no overlap).
            let pill_w = (84.0 * sc).min((vw * 0.26).max(12.0)).max(8.0);
            let pill_h = (20.0 * sc).min((vh * 0.14).max(6.0)).max(4.0);
            let gap = (8.0 * sc).max(2.0);
            let pill_x = (cx - r_out - gap - pill_w).clamp(0.0, (vw - pill_w).max(0.0));
            let py = (cy + 16.0 * sc).clamp(0.0, (vh - pill_h).max(0.0));

            canvas.fill_rect(
                pill_x + 1.5 * sc,
                py + 1.5 * sc,
                pill_w,
                pill_h,
                [0, 0, 0, 120],
            );
            canvas.fill_rect(pill_x, py, pill_w, pill_h, COL_PANEL_BG);
            canvas.stroke_rect(
                pill_x,
                py,
                pill_w,
                pill_h,
                (1.3 * sc).max(1.0),
                COL_BRASS_OUTER,
            );

            let speed_str = format_speed_readout(telemetry.speed_kmh, telemetry.speedometer_mph);
            let line_h = (11.5 * sc).max(8.5);
            let sw = measure_hud_text(&speed_str, font, line_h, px);
            let sx = pill_x + (pill_w - sw) * 0.5;
            let sy = if font.is_some() {
                py + (pill_h - line_h) * 0.5
            } else {
                py + (pill_h - (7 * px) as f32) * 0.5
            };
            canvas.draw_hud_text(sx, sy, &speed_str, font, line_h, px, COL_IVORY_BRIGHT, true);
        }
        return;
    }

    // Drop shadow + dark vintage dial face.
    canvas.fill_circle_aa(
        cx + 2.0 * sc,
        cy + 2.5 * sc,
        r_out + 1.5 * sc,
        [0, 0, 0, 125],
    );
    canvas.fill_circle_aa(cx, cy, r_in + 0.5, COL_DIAL_FACE);

    // Subtle inner decorative brass hairline ring.
    canvas.stroke_ring_aa(
        cx,
        cy,
        (r_in * 0.62 - 0.6 * sc).max(0.5),
        r_in * 0.62 + 0.6 * sc,
        [140, 110, 58, 72],
    );

    // RPM live sweep arc + redline arc zone (0.75..=1.0).
    let rpm_norm = sanitize_unit(telemetry.car_rpm_norm);
    let rpm_r_in = (r_in - 6.5 * sc).max(1.0);
    let rpm_r_out = (r_in - 2.0 * sc).max(rpm_r_in + 0.8);
    // Static dark-crimson redline track.
    canvas.stroke_dial_arc_aa(cx, cy, rpm_r_in, rpm_r_out, 0.75, 1.0, [130, 22, 20, 185]);
    // Live RPM glow arc.
    if rpm_norm > 0.02 {
        let live_col = if rpm_norm >= 0.78 {
            COL_CRIMSON_BRIGHT
        } else {
            [208, 162, 70, 170]
        };
        canvas.stroke_dial_arc_aa(
            cx,
            cy,
            (rpm_r_in - 2.5 * sc).max(0.8),
            rpm_r_in,
            0.0,
            rpm_norm,
            live_col,
        );
    }

    // Stepped 1930s brass bezel.
    let mid_r = r_in + (r_out - r_in) * 0.35;
    let hi_r = r_in + (r_out - r_in) * 0.72;
    canvas.stroke_ring_aa(cx, cy, r_in, mid_r, COL_BRASS_SHADOW);
    canvas.stroke_ring_aa(cx, cy, mid_r, hi_r, COL_BRASS_OUTER);
    canvas.stroke_ring_aa(cx, cy, hi_r, r_out, COL_BRASS_HIGHLIGHT);

    // 13 major ivory tick marks (0..=120) + 12 minor ticks.
    for step in 0..=24 {
        let t = step as f32 / 24.0;
        let is_major = step % 2 == 0;
        let angle = dial_angle_for_norm(t);
        let (dx, dy) = dial_dir(angle);
        let tick_out = r_in - 2.0 * sc;
        let tick_in = if is_major {
            r_in - 10.0 * sc
        } else {
            r_in - 6.0 * sc
        };
        let tick_r = if is_major {
            (0.95 * sc).max(0.45)
        } else {
            (0.55 * sc).max(0.35)
        };
        let tick_col = if step >= 18 {
            COL_CRIMSON_BRIGHT
        } else if is_major {
            COL_IVORY
        } else {
            COL_CREAM_MUTED
        };
        canvas.draw_tapered_segment_aa(
            [cx + dx * tick_in, cy + dy * tick_in],
            [cx + dx * tick_out, cy + dy * tick_out],
            tick_r,
            tick_r,
            tick_col,
            Some((cx, cy, r_in)),
        );
    }

    // Dial numerals (0, 60, 120) at normal viewport scales.
    if sc >= 0.75 {
        let labels = [
            (0.0_f32, "0"),
            (
                0.5_f32,
                if telemetry.speedometer_mph {
                    "60"
                } else {
                    "100"
                },
            ),
            (
                1.0_f32,
                if telemetry.speedometer_mph {
                    "120"
                } else {
                    "200"
                },
            ),
        ];
        let num_r = r_in - 17.5 * sc;
        for (norm, label) in labels {
            let (dx, dy) = dial_dir(dial_angle_for_norm(norm));
            let lw = text_width_px(label, px) as f32;
            let tx = (cx + dx * num_r - lw * 0.5).round() as i32;
            let ty = (cy + dy * num_r - 3.5 * px as f32).round() as i32;
            canvas.draw_text(tx, ty, label, px, COL_CREAM_MUTED, true);
        }
    }

    // Digital speed readout & gear badge in the lower half of the dial.
    let badge_w = (18.0 * sc).max(5.0);
    let badge_h = (13.0 * sc).max(4.0);
    let badge_x = cx - badge_w * 0.5;
    let badge_y = cy + 12.0 * sc;
    canvas.fill_rect(badge_x, badge_y, badge_w, badge_h, COL_PANEL_RECESS);
    canvas.stroke_rect(
        badge_x,
        badge_y,
        badge_w,
        badge_h,
        (1.0 * sc).max(0.75),
        COL_BRASS_OUTER,
    );

    if sc >= 0.55 {
        let gear_str = format_gear_badge(telemetry.car_gear);
        let gw = text_width_px(gear_str, px) as f32;
        let gx = (cx - gw * 0.5).round() as i32;
        let gy = (badge_y + (badge_h - (7 * px) as f32) * 0.5).round() as i32;
        let gear_col = if telemetry.car_gear < 0 {
            COL_CRIMSON_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        canvas.draw_text(gx, gy, gear_str, px, gear_col, true);

        let speed_str = format_speed_readout(telemetry.speed_kmh, telemetry.speedometer_mph);
        let sw = text_width_px(&speed_str, px) as f32;
        let sx = (cx - sw * 0.5).round() as i32;
        let sy = (badge_y + badge_h + 5.0 * sc).round() as i32;
        canvas.draw_text(sx, sy, &speed_str, px, COL_IVORY_BRIGHT, true);
    }

    // Anti-aliased tapered crimson speedometer needle (drawn above markings).
    let speed_norm = speed_dial_norm(telemetry.speed_kmh, telemetry.speedometer_mph);
    let angle = dial_angle_for_norm(speed_norm);
    let (dx, dy) = dial_dir(angle);
    let tail = [cx - dx * 10.0 * sc, cy - dy * 10.0 * sc];
    let tip = [cx + dx * (r_in - 11.5 * sc), cy + dy * (r_in - 11.5 * sc)];
    let tail_r = (2.1 * sc).max(0.8);
    let tip_r = (0.75 * sc).max(0.4);
    // Needle drop shadow.
    canvas.draw_tapered_segment_aa(
        [tail[0] + 1.2 * sc, tail[1] + 1.5 * sc],
        [tip[0] + 1.2 * sc, tip[1] + 1.5 * sc],
        tail_r + 0.3,
        tip_r + 0.2,
        [0, 0, 0, 140],
        Some((cx, cy, r_in)),
    );
    // Crimson needle body.
    canvas.draw_tapered_segment_aa(
        tail,
        tip,
        tail_r,
        tip_r,
        COL_CRIMSON_BRIGHT,
        Some((cx, cy, r_in)),
    );

    // Burnished brass center pivot cap.
    let cap_r = (5.0 * sc).max(1.6);
    canvas.fill_circle_aa(cx, cy, cap_r, COL_BRASS_SHADOW);
    canvas.fill_circle_aa(cx, cy, cap_r * 0.72, COL_BRASS_HIGHLIGHT);
}

#[derive(Clone, Debug)]
struct SubtitleBarGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad_y: f32,
    text_scale: i32,
    line_step: i32,
    lines: Vec<String>,
}

#[derive(Clone, Debug)]
struct ObjectiveCardGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad_x: f32,
    header_h: f32,
    line_step: f32,
    lines: Vec<String>,
    label: String,
    map_keys: &'static str,
    sc: f32,
}

fn clean_hud_localized_text(raw: &str) -> String {
    let normalized = if raw.contains('~') {
        std::borrow::Cow::Owned(raw.replace("~~", "\n").replace('~', " "))
    } else {
        std::borrow::Cow::Borrowed(raw)
    };
    let mut out = String::with_capacity(normalized.len());
    let mut pending_space = false;
    for ch in normalized.chars() {
        if ch == '\n' || ch == '\r' || ch == '$' {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            pending_space = false;
        } else if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with('\n') {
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
    out.trim().to_string()
}

fn truncate_with_ellipsis(line: &str, max_chars: usize) -> String {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= max_chars {
        return line.to_string();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let keep = max_chars - 3;
    let mut s: String = chars[..keep].iter().collect();
    while s.ends_with(' ') {
        s.pop();
    }
    s.push_str("...");
    s
}

fn force_append_ellipsis(line: &str, max_chars: usize) -> String {
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let chars: Vec<char> = line.chars().collect();
    let keep = chars.len().min(max_chars - 3);
    let mut s: String = chars[..keep].iter().collect();
    while s.ends_with(' ') {
        s.pop();
    }
    s.push_str("...");
    s
}

/// Word-wrap `text` into at most `max_lines` lines of at most `max_chars`
/// characters each, honoring explicit newlines and adding `"..."` on overflow.
fn wrap_hud_lines(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    if max_chars == 0 || max_lines == 0 {
        return Vec::new();
    }
    let cleaned = clean_hud_localized_text(text);
    if cleaned.is_empty() {
        return Vec::new();
    }

    let mut lines: Vec<String> = Vec::new();
    let mut overflowed = false;

    'paragraphs: for paragraph in cleaned.split('\n') {
        let trimmed = paragraph.trim();
        if trimmed.is_empty() {
            continue;
        }
        if lines.len() >= max_lines {
            overflowed = true;
            break 'paragraphs;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            let word_len = word.chars().count();
            let cur_len = current.chars().count();
            if cur_len == 0 {
                if word_len <= max_chars {
                    current.push_str(word);
                } else {
                    let mut chars = word.chars();
                    while !chars.as_str().is_empty() {
                        if lines.len() + 1 >= max_lines {
                            overflowed = chars.as_str().chars().count() > max_chars;
                            lines.push(truncate_with_ellipsis(chars.as_str(), max_chars));
                            break 'paragraphs;
                        }
                        let chunk: String = chars.by_ref().take(max_chars).collect();
                        lines.push(chunk);
                    }
                }
            } else if cur_len + 1 + word_len <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else if lines.len() + 1 >= max_lines {
                let mut combined = current;
                combined.push(' ');
                combined.push_str(word);
                lines.push(truncate_with_ellipsis(&combined, max_chars));
                overflowed = true;
                break 'paragraphs;
            } else {
                lines.push(current);
                if word_len <= max_chars {
                    current = word.to_string();
                } else {
                    let mut chars = word.chars();
                    let first: String = chars.by_ref().take(max_chars).collect();
                    if !chars.as_str().is_empty() {
                        if lines.len() + 1 >= max_lines {
                            lines.push(truncate_with_ellipsis(word, max_chars));
                            overflowed = true;
                            break 'paragraphs;
                        }
                        lines.push(first);
                        current = truncate_with_ellipsis(chars.as_str(), max_chars);
                    } else {
                        current = first;
                    }
                }
            }
        }
        if !current.is_empty() {
            if lines.len() >= max_lines {
                overflowed = true;
                break 'paragraphs;
            }
            lines.push(current);
        }
    }

    if overflowed && lines.len() == max_lines {
        if let Some(last) = lines.last_mut() {
            if !last.ends_with("...") {
                *last = force_append_ellipsis(last, max_chars);
            }
        }
    }
    lines
}

fn subtitle_bar_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<SubtitleBarGeometry> {
    let raw = telemetry.subtitle_text.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let max_bar_w = (w * 0.52)
        .min(620.0 * sc)
        .max(24.0)
        .min((w - 2.0 * margin).max(12.0));
    let pad_x = (14.0 * sc).max(3.0);
    let pad_y = (8.0 * sc).max(2.0);
    let text_scale = if sc >= 0.85 {
        hud_bitmap_text_scale(width, sc)
    } else {
        1
    };
    let char_adv = (6 * text_scale) as f32;
    let inner_w = (max_bar_w - 2.0 * pad_x).max(char_adv);
    let max_chars = ((inner_w / char_adv).floor() as usize).max(6);
    let lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return None;
    }

    let max_line_px = lines
        .iter()
        .map(|line| text_width_px(line, text_scale) as f32)
        .fold(0.0_f32, f32::max);
    let bar_w = if sc >= 0.55 {
        (max_line_px + 2.0 * pad_x)
            .max((140.0 * sc).min(max_bar_w))
            .min(max_bar_w)
    } else {
        max_bar_w
    };
    let line_h = (7 * text_scale) as f32;
    let line_gap = (4.0 * sc).max(2.0);
    let line_step = (line_h + line_gap).round() as i32;
    let text_block_h = if sc >= 0.55 {
        line_h * (lines.len() as f32) + line_gap * ((lines.len().saturating_sub(1)) as f32)
    } else {
        (8.0 * sc).max(4.0)
    };
    let bar_h = (text_block_h + 2.0 * pad_y).min((h * 0.25).max(8.0));
    let x = ((w - bar_w) * 0.5).clamp(0.0, (w - bar_w).max(0.0));
    let y = (h - margin - bar_h).max(0.0);

    Some(SubtitleBarGeometry {
        x,
        y,
        w: bar_w,
        h: bar_h,
        pad_y,
        text_scale,
        line_step,
        lines,
    })
}

fn blit_cutscene_overlay_texture(
    canvas: &mut Canvas<'_>,
    tex: &lhr_assets::Texture,
    alpha_scale: f32,
    force_opaque: bool,
) {
    if canvas.width <= 0 || canvas.height <= 0 || tex.width == 0 || tex.height == 0 {
        return;
    }
    let Some(required) = (tex.width as usize)
        .checked_mul(tex.height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if tex.rgba.len() < required {
        return;
    }
    let scale = if force_opaque {
        1.0
    } else {
        sanitize_unit(alpha_scale)
    };
    if scale <= 0.004 {
        return;
    }

    let dw = canvas.width;
    let dh = canvas.height;
    let sw = tex.width as usize;
    let sh = tex.height as usize;
    let inv_dw = 1.0 / (dw as f32);
    let inv_dh = 1.0 / (dh as f32);
    let max_sx = (sw - 1) as f32;
    let max_sy = (sh - 1) as f32;

    for py in 0..dh {
        let v = ((py as f32 + 0.5) * inv_dh * (sh as f32) - 0.5).clamp(0.0, max_sy);
        let y0 = (v.floor() as usize).min(sh - 1);
        let y1 = (y0 + 1).min(sh - 1);
        let fy = v - (y0 as f32);
        let row0 = y0 * sw;
        let row1 = y1 * sw;
        for px in 0..dw {
            let u = ((px as f32 + 0.5) * inv_dw * (sw as f32) - 0.5).clamp(0.0, max_sx);
            let x0 = (u.floor() as usize).min(sw - 1);
            let x1 = (x0 + 1).min(sw - 1);
            let fx = u - (x0 as f32);

            let i00 = (row0 + x0) * 4;
            let i10 = (row0 + x1) * 4;
            let i01 = (row1 + x0) * 4;
            let i11 = (row1 + x1) * 4;
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let sample = |ch: usize| -> u8 {
                let val = f32::from(tex.rgba[i00 + ch]) * w00
                    + f32::from(tex.rgba[i10 + ch]) * w10
                    + f32::from(tex.rgba[i01 + ch]) * w01
                    + f32::from(tex.rgba[i11 + ch]) * w11;
                val.round().clamp(0.0, 255.0) as u8
            };
            let r = sample(0);
            let g = sample(1);
            let b = sample(2);
            let a = if force_opaque { 255 } else { sample(3) };
            canvas.blend_pixel(px, py, [r, g, b, a], scale);
        }
    }
}

fn draw_cutscene_fade_overlay(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let alpha = sanitize_unit(telemetry.cutscene_fade_alpha);
    let draw_solid_fade = |canvas: &mut Canvas<'_>, alpha: f32| {
        if alpha <= 0.004 {
            return;
        }
        let color = telemetry.cutscene_fade_color;
        let r = ((color >> 16) & 0xff) as u8;
        let g = ((color >> 8) & 0xff) as u8;
        let b = (color & 0xff) as u8;
        let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        if a == 0 {
            return;
        }
        canvas.fill_rect(
            0.0,
            0.0,
            canvas.width as f32,
            canvas.height as f32,
            [r, g, b, a],
        );
    };

    if let Some(tex) = telemetry.cutscene_overlay_texture.as_deref() {
        // mafia-re game/ui/g_indicators.cpp:1895-1988 (`DrawAll`):
        // opaque mode blits the fullscreen overlay texture at 100% opacity beneath
        // any fade tint; translucent mode modulates the overlay texture by fade alpha.
        if telemetry.cutscene_overlay_opaque {
            blit_cutscene_overlay_texture(canvas, tex, 1.0, true);
            draw_solid_fade(canvas, alpha);
        } else {
            blit_cutscene_overlay_texture(canvas, tex, alpha, false);
        }
        return;
    }

    draw_solid_fade(canvas, alpha);
}

fn draw_cutscene_letterbox(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let bar_h = ((h * 0.11).round().max(1.0)).min((h * 0.5).floor().max(1.0));
    let bottom_y = (h - bar_h).max(0.0);

    // Authentic 1930s widescreen cinema black letterbox bars (top and bottom).
    let black = [0, 0, 0, 255];
    canvas.fill_rect(0.0, 0.0, w, bar_h, black);
    canvas.fill_rect(0.0, bottom_y, w, bar_h, black);

    // Subtle 1 px dark-brass inner hairline along each bar's cinema-frame edge.
    if bar_h >= 2.0 && h >= 4.0 {
        let hairline = [92, 68, 32, 200];
        canvas.fill_rect(0.0, bar_h - 1.0, w, 1.0, hairline);
        canvas.fill_rect(0.0, bottom_y, w, 1.0, hairline);
    }

    // Render active subtitle cleanly centered inside the bottom letterbox bar.
    let Some(raw) = telemetry.subtitle_text.as_deref() else {
        return;
    };
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() {
        return;
    }

    let sc = layout.scale;
    if sc < 0.45 {
        return;
    }

    let sub_col = [245, 240, 224, 255];
    if let Some(font) = hud_font(assets) {
        let mut line_h = (20.0 * sc).clamp(11.0, 72.0);
        let line_gap = (4.0 * sc).max(2.0);
        let max_chars = ((w * 0.78) / (line_h * 0.55).max(4.0)).floor() as usize;
        let lines = wrap_hud_lines(&cleaned, max_chars.max(8), 2);
        if lines.is_empty() {
            return;
        }
        let max_block_h = (bar_h - 6.0).max(10.0);
        let mut total_h =
            line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
        if total_h > max_block_h {
            line_h = ((max_block_h - line_gap * (lines.len().saturating_sub(1) as f32))
                / (lines.len() as f32))
                .max(9.0);
            total_h =
                line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
        }
        let start_y = bottom_y + ((bar_h - total_h) * 0.5).max(2.0);
        for (idx, line) in lines.iter().enumerate() {
            let lw = font.measure_width_px(line, line_h);
            let tx = ((w - lw) * 0.5).max(4.0);
            let ty = start_y + (idx as f32) * (line_h + line_gap);
            font.draw_text_rgba8(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                tx,
                ty,
                line_h,
                sub_col,
                true,
                line,
            );
        }
        return;
    }

    let mut text_scale = if sc >= 0.85 {
        hud_bitmap_text_scale(canvas.width as u32, sc)
    } else {
        1
    };
    let line_gap = (4.0 * sc).max(2.0);
    let max_chars = (((w * 0.80) / ((6 * text_scale) as f32)).floor() as usize).max(8);
    let mut lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return;
    }
    let mut line_h = (7 * text_scale) as f32;
    let mut total_h =
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
    if text_scale > 1 && total_h > (bar_h - 4.0) {
        text_scale = 1;
        let max_chars_1x = (((w * 0.80) / 6.0).floor() as usize).max(8);
        lines = wrap_hud_lines(&cleaned, max_chars_1x, 2);
        line_h = 7.0;
        total_h = line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32);
    }
    let line_step = (line_h + line_gap).round() as i32;
    let start_y = (bottom_y + ((bar_h - total_h) * 0.5).max(2.0)).round() as i32;
    for (idx, line) in lines.iter().enumerate() {
        let lw = text_width_px(line, text_scale) as f32;
        let tx = ((w - lw) * 0.5).round() as i32;
        let ty = start_y + (idx as i32) * line_step;
        canvas.draw_text(tx, ty, line, text_scale, COL_IVORY_BRIGHT, true);
    }
}

fn draw_subtitle_bar(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        subtitle_bar_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Authentic Mafia 1 movie-style subtitles when Czech MafiaBitmapFont is loaded:
    // warm cream-white text with crisp drop shadow, NO bulky dark box.
    if let Some(font) = hud_font(assets) {
        if sc < 0.45 {
            return;
        }
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let line_h = (20.0 * sc).clamp(11.0, 72.0);
        let line_gap = (4.0 * sc).max(2.0);
        let total_h = line_h * (geom.lines.len() as f32)
            + line_gap * (geom.lines.len().saturating_sub(1) as f32);
        let margin_bottom = (20.0 * sc).max(4.0);
        let start_y = (h - margin_bottom - total_h).max(0.0);
        let sub_col = [245, 240, 224, 255];

        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = font.measure_width_px(line, line_h);
            let tx = ((w - lw) * 0.5).max(4.0);
            let ty = start_y + (idx as f32) * (line_h + line_gap);
            font.draw_text_rgba8(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                tx,
                ty,
                line_h,
                sub_col,
                true,
                line,
            );
        }
        return;
    }

    // Soft drop shadow + translucent dark parchment/charcoal backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 120],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_SUBTITLE_BG);

    // Gold hairline frame + subtle inner brass accent.
    let outer_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let start_y = (geom.y + geom.pad_y).round() as i32;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = text_width_px(line, geom.text_scale) as f32;
            let tx = (geom.x + (geom.w - lw) * 0.5).round() as i32;
            let ty = start_y + (idx as i32) * geom.line_step;
            canvas.draw_text(tx, ty, line, geom.text_scale, COL_IVORY_BRIGHT, true);
        }
    }
}

fn objective_card_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    font: Option<&MafiaBitmapFont>,
) -> Option<ObjectiveCardGeometry> {
    objectives::card_geometry(width, height, layout, telemetry, font)
}

fn draw_objective_card(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = objective_card_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        hud_font(assets),
    ) else {
        return;
    };
    let sc = geom.sc;

    // Soft drop shadow + dark translucent card backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 115],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PANEL_BG);

    // Gold hairline frame + inner shadow hairline.
    let outer_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );
    }

    // Horizontal gold hairline rule below header.
    let rule_y = geom.y + geom.header_h;
    if rule_y + 1.0 < geom.y + geom.h {
        canvas.fill_rect(
            geom.x + geom.pad_x,
            rule_y,
            (geom.w - 2.0 * geom.pad_x).max(1.0),
            (1.0 * sc).max(0.8),
            COL_BRASS_SHADOW,
        );
    }

    objectives::draw_card_text(canvas, &geom, hud_font(assets));
}

#[derive(Clone, Debug)]
struct PoliceAlertGeometry {
    kind: PoliceAlertKind,
    label: &'static str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad_x: f32,
    pad_y: f32,
    bar_x: f32,
    bar_y: f32,
    bar_w: f32,
    bar_h: f32,
    progress: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThrowableWeaponKind {
    Molotov,
    Grenade,
}

fn classify_throwable_weapon(label: &str) -> Option<ThrowableWeaponKind> {
    let folded: String = label.chars().map(fold_hud_char).collect();
    if folded.contains("MOLOTOV") {
        Some(ThrowableWeaponKind::Molotov)
    } else if folded.contains("GRANAT") || folded.contains("GRENADE") {
        Some(ThrowableWeaponKind::Grenade)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
struct WeaponCardGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad_x: f32,
    pad_y: f32,
    weapon_name: String,
    status_text: String,
    holstered: bool,
    empty_mag: bool,
    throwable: Option<ThrowableWeaponKind>,
}

#[derive(Clone, Copy, Debug)]
struct HeadlightsPillGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn police_alert_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<PoliceAlertGeometry> {
    let label = match telemetry.police_alert {
        PoliceAlertKind::None => return None,
        PoliceAlertKind::Speeding => "POLICIE - RYCHLOST",
        PoliceAlertKind::Wanted => "POLICIE - HLEDANY",
    };
    if width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (10.0 * sc).max(2.0);
    let pad_y = (6.0 * sc).max(2.0);
    let badge_w = (176.0 * sc)
        .min((w * 0.44).max(14.0))
        .min((w - 2.0 * margin).max(8.0));
    let badge_h = (34.0 * sc).min((h * 0.22).max(8.0));
    let x = ((w - badge_w) * 0.5).clamp(0.0, (w - badge_w).max(0.0));
    let y = margin.clamp(0.0, (h - badge_h).max(0.0));

    let bar_x = (x + pad_x).min(x + badge_w);
    let bar_w = (badge_w - 2.0 * pad_x).max(2.0);
    let bar_h = (5.0 * sc).max(2.0).min((badge_h * 0.28).max(1.0));
    let bar_y = (y + badge_h - pad_y - bar_h).clamp(y + 1.0, (y + badge_h - bar_h).max(y));
    let progress = sanitize_unit(telemetry.police_progress);

    Some(PoliceAlertGeometry {
        kind: telemetry.police_alert,
        label,
        x,
        y,
        w: badge_w,
        h: badge_h,
        pad_x,
        pad_y,
        bar_x,
        bar_y,
        bar_w,
        bar_h,
        progress,
    })
}

/// Exact police alert icon sub-rect from `maps/0textura.tga`
/// (`G_IndicatorsClass::DrawAll` `INDF_SYMBOL`, `g_indicators.cpp:2138-2258` and
/// `C_shvestky.cpp:715-745`):
/// - Speeding / Ticket (`symbol 1`): `u = 48/256..206/256`, `v = 149/256..219/256`
///   (`128×256` retail: `[24, 149, 79, 70]`).
/// - Wanted / Arrest / Handcuffs (`symbol 2`): `u = 0..234/256`, `v = 0..59/256`
///   (`128×256` retail: `[0, 0, 117, 59]`).
/// - Shootout / Gun (`symbol 3`): `u = 0..128/256`, `v = 61/256..132/256`
///   (`128×256` retail: `[0, 61, 64, 71]`).
///
/// Smaller placeholder textures fall back to the full texture.
fn police_icon_src_rect(
    police_tex: &lhr_assets::Texture,
    alert: PoliceAlertKind,
    police_tier: u8,
) -> [u32; 4] {
    if police_tex.width < 128 || police_tex.height < 256 {
        return [0, 0, police_tex.width, police_tex.height];
    }
    let (u0, v0, u1, v1) = if police_tier >= 3 {
        // Symbol 3: Colt 1911 pistol (Shootout / Kill)
        (0.0_f32, 61.0 / 256.0, 128.0 / 256.0, 132.0 / 256.0)
    } else if police_tier == 2 || alert == PoliceAlertKind::Wanted {
        // Symbol 2: Handcuffs (Wanted / Arrest)
        (0.0_f32, 0.0_f32, 234.0 / 256.0, 59.0 / 256.0)
    } else {
        // Symbol 1: Citation ticket pad (Speeding / Fine)
        (48.0 / 256.0, 149.0 / 256.0, 206.0 / 256.0, 219.0 / 256.0)
    };
    let w = police_tex.width as f32;
    let h = police_tex.height as f32;
    let sx = (u0 * w).round() as u32;
    let sy = (v0 * h).round() as u32;
    let ex = (u1 * w).round() as u32;
    let ey = (v1 * h).round() as u32;
    let sw = ex
        .saturating_sub(sx)
        .max(1)
        .min(police_tex.width.saturating_sub(sx));
    let sh = ey
        .saturating_sub(sy)
        .max(1)
        .min(police_tex.height.saturating_sub(sy));
    [sx, sy, sw, sh]
}

fn draw_police_alert_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        police_alert_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;
    let is_wanted = geom.kind == PoliceAlertKind::Wanted;
    let siren_flip = (telemetry.fps_or_tick / 12).is_multiple_of(2);

    // Soft drop shadow + 1930s dark-navy police badge backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 130],
    );
    let bg_col = if is_wanted {
        COL_POLICE_NAVY_WANTED_BG
    } else {
        COL_POLICE_NAVY_BG
    };
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, bg_col);

    // Gold brass Art-Deco outer frame + inner accent hairline.
    let outer_t = (1.8 * sc).max(1.0);
    let outer_col = if is_wanted {
        COL_BRASS_HIGHLIGHT
    } else {
        COL_BRASS_OUTER
    };
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, outer_col);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        let inner_col = if is_wanted {
            COL_CRIMSON
        } else {
            COL_BRASS_SHADOW
        };
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            inner_col,
        );
    }

    // Authentic PC Mafia 1 police badge icon (`maps/0textura.tga`, ITC_ALPHA)
    // sliced to the active pursuit symbol (Ticket / Handcuffs / Gun).
    if let Some(police_tex) = assets.and_then(|a| a.police_icons.as_ref()) {
        let src_rect = police_icon_src_rect(police_tex, geom.kind, telemetry.police_tier);
        let max_h = (26.0 * sc).max(1.0);
        let icon_h = (geom.h - 4.0 * sc).clamp(max_h.min(8.0), max_h);
        let aspect = (src_rect[2] as f32 / src_rect[3].max(1) as f32).clamp(0.5, 2.2);
        let radar_right = layout.radar_cx + layout.radar_outer_r;
        let max_w = (geom.x - radar_right - 8.0 * sc).max(icon_h).min(54.0 * sc);
        let icon_w = (icon_h * aspect).clamp(1.0, max_w.max(1.0));
        let icon_w_i = icon_w.round().max(1.0) as i32;
        let icon_h_i = icon_h.round().max(1.0) as i32;
        let icon_x = (geom.x - icon_w - 4.0 * sc).max(2.0).round() as i32;
        let icon_y = (geom.y + (geom.h - icon_h) * 0.5).round() as i32;
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            police_tex,
            src_rect,
            [icon_x, icon_y, icon_w_i, icon_h_i],
            false,
            0.96,
        );
    }

    // Flanking police siren indicator pips in the header row.
    let pip_r = (2.6 * sc).max(1.1);
    if geom.w >= 48.0 * sc && geom.h >= 14.0 * sc {
        let pip_y = geom.y + geom.pad_y + (3.5 * sc).max(1.5);
        let left_pip_x = geom.x + geom.pad_x + pip_r;
        let right_pip_x = geom.x + geom.w - geom.pad_x - pip_r;
        let (left_col, right_col) = if is_wanted {
            if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            }
        } else if siren_flip {
            (COL_BRASS_HIGHLIGHT, COL_POLICE_SIREN_BLUE)
        } else {
            (COL_POLICE_SIREN_BLUE, COL_BRASS_HIGHLIGHT)
        };
        canvas.fill_circle_aa(left_pip_x, pip_y, pip_r, left_col);
        canvas.fill_circle_aa(right_pip_x, pip_y, pip_r, right_col);
    }

    // Crisp Czech Mafia police banner text.
    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (12.5 * sc).clamp(9.0, 42.0);
        let label = if font.is_some() {
            match geom.kind {
                PoliceAlertKind::Wanted => "POLICIE - HLEDANÝ",
                PoliceAlertKind::Speeding | PoliceAlertKind::None => "POLICIE - RYCHLOST",
            }
        } else {
            geom.label
        };
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.pad_y - 2.0 * sc).max(1.0)
        } else {
            geom.y + geom.pad_y
        };
        let text_col = if is_wanted {
            COL_IVORY_BRIGHT
        } else {
            COL_BRASS_HIGHLIGHT
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, text_col, true);
    }

    // Thin animated red/blue police progress bar underneath.
    canvas.fill_rect(
        geom.bar_x,
        geom.bar_y,
        geom.bar_w,
        geom.bar_h,
        COL_PANEL_RECESS,
    );
    canvas.stroke_rect(
        geom.bar_x - 1.0,
        geom.bar_y - 1.0,
        geom.bar_w + 2.0,
        geom.bar_h + 2.0,
        1.0,
        COL_BRASS_SHADOW,
    );
    if geom.progress > 0.0 {
        let fill_w = (geom.bar_w * geom.progress).max(1.0);
        let ix0 = geom.bar_x.floor() as i32;
        let ix1 = (geom.bar_x + fill_w).ceil() as i32;
        let scroll = (telemetry.fps_or_tick / 2) % 16;
        for px in ix0..ix1 {
            let local = ((px - ix0).max(0) as u64 + scroll) % 16;
            let bar_col = if is_wanted {
                if local < 8 {
                    COL_POLICE_SIREN_RED
                } else {
                    COL_POLICE_SIREN_BLUE
                }
            } else if local < 10 {
                COL_POLICE_SIREN_BLUE
            } else {
                COL_POLICE_SIREN_RED
            };
            canvas.fill_rect(px as f32, geom.bar_y, 1.0, geom.bar_h, bar_col);
        }
        let hi_h = (1.5 * sc).max(1.0).min(geom.bar_h * 0.4);
        canvas.fill_rect(geom.bar_x, geom.bar_y, fill_w, hi_h, [255, 255, 255, 58]);
    }
}

/// Draw crisp crimson-blue brass-framed police prompt pill (Tier 1/2/3) and
/// prominent `"ZATČENÍ..."` Tier 2 arrest progress bar cleanly below the
/// top-center police badge.
fn draw_police_pursuit_overlay(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 || telemetry.busted {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let gap = (6.0 * sc).max(2.0);
    let badge_bottom =
        police_alert_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
            .map_or((16.0 * sc).max(2.0), |g| g.y + g.h + gap);
    let mut next_y = badge_bottom;
    let siren_flip = (telemetry.fps_or_tick / 10).is_multiple_of(2);

    // 1. Police prompt pill (e.g. "POLICIE — ZASTAVTE A ZAPLAŤTE POKUTU ($20)").
    if let Some(prompt_raw) = telemetry.police_prompt.as_deref() {
        let prompt = clean_hud_localized_text(prompt_raw);
        if !prompt.is_empty() {
            let font = hud_font(assets);
            let line_h = (12.5 * sc).clamp(8.5, 42.0);
            let pad_x = (14.0 * sc).max(4.0);
            let pad_y = (6.0 * sc).max(2.0);
            let radar_right = layout.radar_cx + layout.radar_outer_r + (10.0 * sc).max(2.0);
            let max_pill_w = ((w - 2.0 * radar_right).max(w * 0.52))
                .min((w - (12.0 * sc).max(4.0)).max(12.0))
                .max(12.0);
            let inner_w = (max_pill_w - 2.0 * pad_x).max(6.0);
            let max_chars = ((inner_w / 6.0).floor() as usize).max(8);
            let label = truncate_with_ellipsis(&prompt, max_chars);
            let tw = measure_hud_text(&label, font, line_h, 1);
            let pill_w = (tw + 2.0 * pad_x + (12.0 * sc).max(4.0))
                .clamp((48.0 * sc).min(max_pill_w), max_pill_w);
            let pill_h = (line_h + 2.0 * pad_y).min((h * 0.16).max(6.0)).max(6.0);
            let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));
            let y = next_y.clamp(0.0, (h - pill_h).max(0.0));

            let bg_col = if telemetry.police_tier >= 3 {
                [56, 12, 18, 238]
            } else if telemetry.police_tier == 2 {
                [24, 18, 46, 236]
            } else {
                COL_POLICE_NAVY_BG
            };
            canvas.fill_rect(x + 2.0 * sc, y + 2.0 * sc, pill_w, pill_h, [0, 0, 0, 145]);
            canvas.fill_rect(x, y, pill_w, pill_h, bg_col);
            let border_t = (1.6 * sc).max(1.0);
            canvas.stroke_rect(x, y, pill_w, pill_h, border_t, COL_BRASS_HIGHLIGHT);

            // Flanking crimson & police-blue vertical accent strips.
            let accent_w = (3.5 * sc).max(1.5).min((pill_w * 0.12).max(1.0));
            let inner_h = (pill_h - 2.0 * border_t).max(1.0);
            let (left_col, right_col) = if siren_flip {
                (COL_POLICE_SIREN_RED, COL_POLICE_SIREN_BLUE)
            } else {
                (COL_POLICE_SIREN_BLUE, COL_POLICE_SIREN_RED)
            };
            canvas.fill_rect(x + border_t, y + border_t, accent_w, inner_h, left_col);
            canvas.fill_rect(
                (x + pill_w - border_t - accent_w).max(x),
                y + border_t,
                accent_w,
                inner_h,
                right_col,
            );

            if sc >= 0.45 {
                let tx = x + (pill_w - tw) * 0.5;
                let glyph_h = if font.is_some() { line_h } else { 7.0 };
                let ty = y + (pill_h - glyph_h) * 0.5;
                let text_col = if telemetry.police_tier >= 2 {
                    COL_IVORY_BRIGHT
                } else {
                    COL_BRASS_HIGHLIGHT
                };
                canvas.draw_hud_text(tx, ty, &label, font, line_h, 1, text_col, true);
            }
            next_y = y + pill_h + gap;
        }
    }

    // 2. Prominent Tier 2 "ZATČENÍ..." crimson/blue progress bar when arrest_progress > 0.01.
    let arrest = sanitize_unit(telemetry.arrest_progress);
    if arrest > 0.01 {
        let box_w = (240.0 * sc)
            .min((w * 0.62).max(16.0))
            .min((w - (12.0 * sc).max(4.0)).max(12.0))
            .max(12.0);
        let box_h = (34.0 * sc).min((h * 0.20).max(8.0)).max(8.0);
        let x = ((w - box_w) * 0.5).clamp(0.0, (w - box_w).max(0.0));
        let y = next_y.clamp(0.0, (h - box_h).max(0.0));
        let pad_x = (10.0 * sc).max(2.0);
        let pad_y = (5.0 * sc).max(1.5);

        canvas.fill_rect(x + 2.0 * sc, y + 2.5 * sc, box_w, box_h, [0, 0, 0, 155]);
        canvas.fill_rect(x, y, box_w, box_h, [34, 12, 24, 240]);
        let border_t = (1.8 * sc).max(1.0);
        canvas.stroke_rect(x, y, box_w, box_h, border_t, COL_CRIMSON_BRIGHT);
        if box_w > 12.0 && box_h > 10.0 {
            canvas.stroke_rect(
                x + border_t,
                y + border_t,
                (box_w - 2.0 * border_t).max(1.0),
                (box_h - 2.0 * border_t).max(1.0),
                (0.9 * sc).max(0.6),
                COL_BRASS_HIGHLIGHT,
            );
        }

        if sc >= 0.45 {
            let font = hud_font(assets);
            let label = "ZATČENÍ...";
            let line_h = (12.0 * sc).clamp(8.5, 42.0);
            let tw = measure_hud_text(label, font, line_h, 1);
            let tx = x + (box_w - tw) * 0.5;
            let ty = y + (pad_y * 0.65).max(1.0);
            canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_IVORY_BRIGHT, true);
        }

        let bar_x = (x + pad_x).min(x + box_w);
        let bar_w = (box_w - 2.0 * pad_x).max(2.0);
        let bar_h = (9.0 * sc).max(2.5).min((box_h * 0.36).max(2.0));
        let bar_y = (y + box_h - pad_y - bar_h).clamp(y + 1.0, (y + box_h - bar_h).max(y));
        canvas.fill_rect(bar_x, bar_y, bar_w, bar_h, COL_PANEL_RECESS);
        canvas.stroke_rect(
            bar_x - 1.0,
            bar_y - 1.0,
            bar_w + 2.0,
            bar_h + 2.0,
            1.0,
            COL_BRASS_OUTER,
        );

        let fill_w = (bar_w * arrest).max(1.0);
        let ix0 = bar_x.floor() as i32;
        let ix1 = (bar_x + fill_w).ceil() as i32;
        let scroll = (telemetry.fps_or_tick / 2) % 14;
        for px in ix0..ix1 {
            let local = ((px - ix0).max(0) as u64 + scroll) % 14;
            let stripe_col = if local < 7 {
                COL_POLICE_SIREN_RED
            } else {
                COL_POLICE_SIREN_BLUE
            };
            canvas.fill_rect(px as f32, bar_y, 1.0, bar_h, stripe_col);
        }
        let hi_h = (2.0 * sc).max(1.0).min(bar_h * 0.4);
        canvas.fill_rect(bar_x, bar_y, fill_w, hi_h, [255, 255, 255, 76]);
    }
}

/// 1930s parchment/crimson **Velká cena Lost Heaven** championship modal
/// rendered during `PreRaceSetup`, `RoundStandings`, and `PodiumFinish`.
fn draw_championship_modal_overlay(
    canvas: &mut Canvas<'_>,
    champ: &ChampionshipHudOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = (w / 800.0).min(h / 600.0).clamp(0.20, 3.6);
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());

    // 1. Dark cinema scrim.
    canvas.fill_rect(0.0, 0.0, w, h, COL_MODAL_SCRIM);

    // 2. Centered 1930s parchment panel.
    let modal_w = (580.0 * sc).min((w * 0.90).max(20.0)).max(16.0);
    let modal_h = (420.0 * sc).min((h * 0.88).max(20.0)).max(16.0);
    let x = ((w - modal_w) * 0.5).clamp(0.0, (w - modal_w).max(0.0));
    let y = ((h - modal_h) * 0.5).clamp(0.0, (h - modal_h).max(0.0));
    let pad_x = (22.0 * sc).max(4.0);

    canvas.fill_rect(x + 6.0 * sc, y + 7.0 * sc, modal_w, modal_h, [0, 0, 0, 180]);
    canvas.fill_rect(x, y, modal_w, modal_h, COL_PARCHMENT_BG);
    if let Some(paper) = paper_tex {
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            paper,
            [0, 0, paper.width, paper.height],
            [
                x.round() as i32,
                y.round() as i32,
                modal_w.round().max(1.0) as i32,
                modal_h.round().max(1.0) as i32,
            ],
            false,
            0.94,
        );
    }

    // 3. Crimson Art Deco header bar.
    let header_h = (64.0 * sc).min(modal_h * 0.24).max(8.0);
    canvas.fill_rect(x, y, modal_w, header_h, COL_PARCHMENT_HEADER_BG);

    // Double sepia/brass Art Deco borders + corner squares.
    let outer_t = (2.4 * sc.clamp(0.65, 1.2)).max(1.0);
    canvas.stroke_rect(x, y, modal_w, modal_h, outer_t, COL_PARCHMENT_BORDER_OUTER);
    if modal_w > 18.0 && modal_h > 18.0 {
        let inset = outer_t + (3.2 * sc.clamp(0.65, 1.2)).max(1.5);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (modal_w - 2.0 * inset).max(1.0),
            (modal_h - 2.0 * inset).max(1.0),
            (1.2 * sc.clamp(0.65, 1.2)).max(0.8),
            COL_BRASS_OUTER,
        );
        let cs = (5.0 * sc.clamp(0.65, 1.2)).max(2.0);
        canvas.fill_rect(x + inset, y + inset, cs, cs, COL_BRASS_HIGHLIGHT);
        canvas.fill_rect(
            (x + modal_w - inset - cs).max(x),
            y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            x + inset,
            (y + modal_h - inset - cs).max(y),
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            (x + modal_w - inset - cs).max(x),
            (y + modal_h - inset - cs).max(y),
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
    }

    let footer_h = (34.0 * sc).min(modal_h * 0.16).max(6.0);
    let footer_y = (y + modal_h - footer_h).max(y + header_h);
    canvas.fill_rect(
        x + pad_x,
        footer_y,
        (modal_w - 2.0 * pad_x).max(1.0),
        (1.2 * sc).max(0.8),
        COL_PARCHMENT_BORDER_INNER,
    );

    if sc < 0.35 {
        return;
    }

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let h_font = hud_font(assets);
    let inner_w = (modal_w - 2.0 * pad_x).max(12.0);
    let px = sc.floor().max(1.0) as i32;
    let fallback_h = (7 * px) as f32;
    let max_body_chars = ((inner_w / (6 * px) as f32).floor() as usize).max(12);

    // Header title + phase subtitle.
    let title = "VELKÁ CENA LOST HEAVEN";
    let title_h = (24.0 * sc).max(11.0);
    let title_scale = (2.0 * sc).round().max(1.0) as i32;
    let tw = measure_hud_text(title, t_font, title_h, title_scale);
    canvas.draw_hud_text(
        x + (modal_w - tw) * 0.5,
        y + (8.0 * sc).max(2.0),
        title,
        t_font,
        title_h,
        title_scale,
        COL_BRASS_HIGHLIGHT,
        true,
    );
    let sub_h = (14.0 * sc).max(8.5);
    let phase_clean = truncate_with_ellipsis(
        &clean_hud_localized_text(&champ.phase_label),
        max_body_chars,
    );
    let pw = measure_hud_text(&phase_clean, h_font, sub_h, px);
    canvas.draw_hud_text(
        x + (modal_w - pw) * 0.5,
        y + header_h - sub_h - (6.0 * sc).max(2.0),
        &phase_clean,
        h_font,
        sub_h,
        px,
        COL_IVORY_BRIGHT,
        true,
    );

    let mut cur_y = y + header_h + (12.0 * sc).max(3.0);

    // Optional gold/crimson trophy ribbon on PodiumFinish.
    if let Some(ref trophy_raw) = champ.trophy_banner {
        let trophy = truncate_with_ellipsis(&clean_hud_localized_text(trophy_raw), max_body_chars);
        if !trophy.is_empty() {
            let rib_h = (34.0 * sc)
                .min((footer_y - cur_y).max(8.0) * 0.30)
                .max(10.0);
            canvas.fill_rect(x + pad_x, cur_y, inner_w, rib_h, COL_CRIMSON);
            canvas.stroke_rect(
                x + pad_x,
                cur_y,
                inner_w,
                rib_h,
                (1.5 * sc).max(1.0),
                COL_BRASS_HIGHLIGHT,
            );
            let rib_text_h = (14.0 * sc).max(9.0);
            let rw = measure_hud_text(&trophy, m_font, rib_text_h, px);
            let glyph_h = if m_font.is_some() {
                rib_text_h
            } else {
                fallback_h
            };
            canvas.draw_hud_text(
                x + (modal_w - rw) * 0.5,
                cur_y + (rib_h - glyph_h) * 0.5,
                &trophy,
                m_font,
                rib_text_h,
                px,
                COL_BRASS_HIGHLIGHT,
                true,
            );
            cur_y += rib_h + (10.0 * sc).max(3.0);
        }
    }

    // Round / Car / Difficulty info strip.
    let info_h = (58.0 * sc)
        .min((footer_y - cur_y).max(12.0) * 0.42)
        .max(12.0);
    canvas.fill_rect(x + pad_x, cur_y, inner_w, info_h, [206, 184, 146, 210]);
    canvas.stroke_rect(
        x + pad_x,
        cur_y,
        inner_w,
        info_h,
        (1.0 * sc).max(0.8),
        COL_PARCHMENT_BORDER_INNER,
    );
    let info_line_h = (14.0 * sc).max(8.5);
    let round_line = truncate_with_ellipsis(
        &clean_hud_localized_text(&champ.round_label),
        max_body_chars,
    );
    canvas.draw_hud_text(
        x + pad_x + (10.0 * sc).max(3.0),
        cur_y + (6.0 * sc).max(2.0),
        &round_line,
        m_font,
        info_line_h,
        px,
        [124, 18, 14, 255],
        false,
    );
    let setup_line_raw = format!(
        "VŮZ: < {} >   |   OBTÍŽNOST: < {} >",
        champ.car_label, champ.difficulty_label
    );
    let setup_line =
        truncate_with_ellipsis(&clean_hud_localized_text(&setup_line_raw), max_body_chars);
    canvas.draw_hud_text(
        x + pad_x + (10.0 * sc).max(3.0),
        cur_y + info_h * 0.52,
        &setup_line,
        h_font,
        (13.0 * sc).max(8.5),
        px,
        COL_PARCHMENT_INK,
        false,
    );
    cur_y += info_h + (10.0 * sc).max(3.0);

    // 4-driver standings / starting grid table.
    let avail_table_h = (footer_y - cur_y - (8.0 * sc).max(2.0)).max(0.0);
    if !champ.standings.is_empty() && avail_table_h >= 16.0 {
        let header_row_h = (20.0 * sc).min(avail_table_h * 0.28).max(8.0);
        canvas.fill_rect(x + pad_x, cur_y, inner_w, header_row_h, [92, 62, 34, 215]);
        let col_h = (12.0 * sc).max(8.0);
        let col_ty =
            cur_y + (header_row_h - if h_font.is_some() { col_h } else { fallback_h }) * 0.5;
        canvas.draw_hud_text(
            x + pad_x + (10.0 * sc).max(3.0),
            col_ty,
            "POŘ.  JEZDEC",
            h_font,
            col_h,
            px,
            COL_IVORY_BRIGHT,
            true,
        );
        let right_hdr = "BODY   NEJ. KOLO";
        let rhw = measure_hud_text(right_hdr, h_font, col_h, px);
        canvas.draw_hud_text(
            (x + pad_x + inner_w - rhw - (10.0 * sc).max(3.0)).max(x + pad_x),
            col_ty,
            right_hdr,
            h_font,
            col_h,
            px,
            COL_IVORY_BRIGHT,
            true,
        );
        cur_y += header_row_h + (2.0 * sc).max(1.0);

        let rows_to_show = champ.standings.len().min(4);
        let rem_h = (footer_y - cur_y - (6.0 * sc).max(2.0)).max(8.0);
        let row_h = (rem_h / rows_to_show as f32).clamp(10.0, (32.0 * sc).max(12.0));
        let row_font_h = (15.0 * sc).max(8.5);
        for (idx, (name, pts, best_lap)) in champ.standings.iter().take(rows_to_show).enumerate() {
            let ry = cur_y + idx as f32 * row_h;
            if ry + row_h > footer_y {
                break;
            }
            let is_tommy = name.to_ascii_lowercase().contains("tommy");
            let row_bg = if is_tommy {
                [144, 26, 20, 224]
            } else if idx % 2 == 0 {
                [214, 194, 158, 190]
            } else {
                [198, 176, 138, 185]
            };
            canvas.fill_rect(x + pad_x, ry, inner_w, (row_h - 2.0).max(4.0), row_bg);
            if is_tommy {
                canvas.stroke_rect(
                    x + pad_x,
                    ry,
                    inner_w,
                    (row_h - 2.0).max(4.0),
                    1.0,
                    COL_BRASS_HIGHLIGHT,
                );
            }
            let text_col = if is_tommy {
                COL_IVORY_BRIGHT
            } else {
                COL_PARCHMENT_INK
            };
            let glyph_h = if h_font.is_some() {
                row_font_h
            } else {
                fallback_h
            };
            let rty = ry + ((row_h - 2.0).max(4.0) - glyph_h) * 0.5;
            let left_txt = truncate_with_ellipsis(
                &format!("{}.  {}", idx + 1, clean_hud_localized_text(name)),
                (max_body_chars * 2 / 3).max(8),
            );
            canvas.draw_hud_text(
                x + pad_x + (10.0 * sc).max(3.0),
                rty,
                &left_txt,
                h_font,
                row_font_h,
                px,
                text_col,
                is_tommy,
            );
            let right_txt = format!("{pts:>2} b.   {best_lap}");
            let rtw = measure_hud_text(&right_txt, h_font, row_font_h, px);
            canvas.draw_hud_text(
                (x + pad_x + inner_w - rtw - (10.0 * sc).max(3.0)).max(x + pad_x),
                rty,
                &right_txt,
                h_font,
                row_font_h,
                px,
                text_col,
                is_tommy,
            );
        }
    }

    // Footer control hint.
    let footer_clean = truncate_with_ellipsis(
        &clean_hud_localized_text(&champ.footer_hint),
        max_body_chars,
    );
    if !footer_clean.is_empty() {
        let fh = (13.0 * sc).max(8.0);
        let fw = measure_hud_text(&footer_clean, h_font, fh, px);
        let glyph_h = if h_font.is_some() { fh } else { fallback_h };
        canvas.draw_hud_text(
            x + (modal_w - fw) * 0.5,
            footer_y + (footer_h - glyph_h) * 0.5,
            &footer_clean,
            h_font,
            fh,
            px,
            COL_PARCHMENT_MUTED_INK,
            false,
        );
    }
}

fn weapon_card_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<WeaponCardGeometry> {
    if telemetry.championship_hud.is_some() {
        return None;
    }
    let raw = telemetry.weapon_label.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    let avail_h = (layout.card_y - radar_bottom - 2.0 * gap).max(0.0);
    let desired_h = (38.0 * sc).max(6.0);
    let card_h = if avail_h >= 6.0 {
        desired_h.min(avail_h)
    } else {
        desired_h.min((h * 0.22).max(4.0))
    };
    let card_w = layout.card_w.min((w - layout.card_x).max(6.0)).max(6.0);
    let x = layout.card_x.clamp(0.0, (w - card_w).max(0.0));
    let max_y = (layout.card_y - card_h).max(0.0);
    let y = (layout.card_y - gap - card_h)
        .max(radar_bottom + gap)
        .min(max_y)
        .clamp(0.0, (h - card_h).max(0.0));

    let pad_x = (12.0 * sc).max(3.0);
    let pad_y = (7.0 * sc).max(2.0);
    let inner_w = (card_w - pad_x - (10.0 * sc).max(2.0)).max(6.0);
    let max_chars = ((inner_w / 6.0).floor() as usize).max(6);
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let weapon_name = truncate_with_ellipsis(first_line, max_chars);
    let throwable = classify_throwable_weapon(&cleaned);

    let (status_text, empty_mag) = if telemetry.weapon_holstered {
        ("POUZDRO".to_string(), false)
    } else if let Some((loaded, reserve)) = telemetry.weapon_ammo {
        if throwable.is_some() && reserve == 0 {
            (format!("{loaded} KS"), loaded == 0)
        } else {
            (format!("{loaded} / {reserve}"), loaded == 0)
        }
    } else {
        ("PRIPRAVENO".to_string(), false)
    };

    Some(WeaponCardGeometry {
        x,
        y,
        w: card_w,
        h: card_h,
        pad_x,
        pad_y,
        weapon_name,
        status_text,
        holstered: telemetry.weapon_holstered,
        empty_mag,
        throwable,
    })
}

fn draw_weapon_card(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let sc = layout.scale;
    let is_reloading = telemetry.reloading && !telemetry.weapon_holstered;
    let Some(geom) =
        weapon_card_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        if is_reloading && canvas.width > 0 && canvas.height > 0 {
            draw_standalone_reload_pill(canvas, layout, assets);
        }
        return;
    };

    // Authentic Mafia 1 ammo/weapon plate (`maps/1int.tga`, `src_rect = [0, 1, 252, 23]`)
    // right above Tommy's health plate when `1int.tga` is loaded.
    if let Some(int_hud) = assets.and_then(|a| a.int_hud.as_ref()) {
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let margin = (16.0 * sc).max(2.0);
        let gap = (6.0 * sc).max(2.0);
        let health_plate_h = (42.0 * sc).min((h * 0.20).max(10.0));
        let health_plate_y = (h - margin - health_plate_h).max(0.0);
        let radar_bottom = layout.radar_cy + layout.radar_outer_r;

        let plate_w = (224.0 * sc).min((w * 0.48).max(14.0));
        let plate_h = (36.0 * sc).min((h * 0.18).max(10.0));
        let px = layout.card_x.clamp(0.0, (w - plate_w).max(0.0));
        let py = (health_plate_y - gap - plate_h)
            .max(radar_bottom + gap)
            .min((health_plate_y - plate_h).max(0.0))
            .clamp(0.0, (h - plate_h).max(0.0));

        // Drop shadow + dark backing strip so MafiaBitmapFont text stays crisp.
        canvas.fill_rect(
            px + 2.0 * sc,
            py + 2.0 * sc,
            plate_w,
            plate_h,
            [0, 0, 0, 125],
        );
        canvas.fill_rect(px, py, plate_w, plate_h, [18, 13, 10, 188]);

        let ammo_src = int_hud_ammo_src_rect(int_hud);
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            int_hud,
            ammo_src,
            [
                px.round() as i32,
                py.round() as i32,
                plate_w.round().max(1.0) as i32,
                plate_h.round().max(1.0) as i32,
            ],
            true,
            0.96,
        );

        if let Some(kind) = geom.throwable {
            if !geom.holstered && !geom.empty_mag {
                let accent = match kind {
                    ThrowableWeaponKind::Molotov => COL_WEAPON_MOLOTOV_ORANGE,
                    ThrowableWeaponKind::Grenade => COL_WEAPON_GRENADE_OLIVE,
                };
                let bar_w = (3.0 * sc).max(1.0);
                canvas.fill_rect(
                    px + (2.0 * sc).max(1.0),
                    py + (3.0 * sc).max(1.0),
                    bar_w,
                    (plate_h - (6.0 * sc).max(2.0)).max(1.0),
                    accent,
                );
            }
        }

        if sc >= 0.55 {
            let font = hud_font(assets);
            let line_h = (12.0 * sc).clamp(9.0, 42.0);
            let pad_x = (10.0 * sc).max(3.0);
            let text_y = if font.is_some() {
                py + (plate_h - line_h) * 0.5
            } else {
                py + (plate_h - 7.0) * 0.5
            };
            canvas.draw_hud_text(
                px + pad_x,
                text_y,
                &geom.weapon_name,
                font,
                line_h,
                1,
                COL_IVORY_BRIGHT,
                true,
            );

            let status_col = if geom.holstered {
                COL_WEAPON_HOLSTER_MUTED
            } else if is_reloading {
                COL_RELOAD_AMBER
            } else if geom.empty_mag {
                COL_CRIMSON_BRIGHT
            } else {
                match geom.throwable {
                    Some(ThrowableWeaponKind::Molotov) => COL_WEAPON_MOLOTOV_ORANGE,
                    Some(ThrowableWeaponKind::Grenade) => COL_WEAPON_GRENADE_OLIVE,
                    None => COL_BRASS_HIGHLIGHT,
                }
            };
            let status_str = if is_reloading {
                "PŘEBÍJENÍ..."
            } else if font.is_some() && !geom.holstered && telemetry.weapon_ammo.is_none() {
                "PŘIPRAVENO"
            } else {
                &geom.status_text
            };
            let sw = measure_hud_text(status_str, font, line_h, 1);
            let right_x = (px + plate_w - pad_x - sw).max(px + pad_x);
            let left_end = px + pad_x + measure_hud_text(&geom.weapon_name, font, line_h, 1) + 4.0;
            if right_x >= left_end {
                canvas.draw_hud_text(
                    right_x, text_y, status_str, font, line_h, 1, status_col, true,
                );
            }
        }
        return;
    }

    // Soft drop shadow + warm dark-amber 1930s card backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 120],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_WEAPON_PANEL_BG);

    // Double brass/amber Art-Deco frame.
    let outer_t = (1.6 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(1.0);
        let inner_col = if geom.holstered {
            COL_BRASS_SHADOW
        } else {
            COL_WEAPON_AMBER_ACCENT
        };
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            inner_col,
        );
    }

    // Left vertical status stripe (warm amber when holstered, bright gold/crimson when drawn).
    let stripe_w = (3.0 * sc).max(1.0);
    let stripe_x = geom.x + outer_t + (2.5 * sc).max(1.0);
    let stripe_y = geom.y + outer_t + (2.5 * sc).max(1.0);
    let stripe_h = (geom.h - 2.0 * outer_t - (5.0 * sc).max(2.0)).max(1.0);
    let stripe_col = if geom.holstered {
        COL_WEAPON_AMBER_ACCENT
    } else if is_reloading {
        COL_RELOAD_AMBER
    } else if geom.empty_mag {
        COL_CRIMSON_BRIGHT
    } else {
        match geom.throwable {
            Some(ThrowableWeaponKind::Molotov) => COL_WEAPON_MOLOTOV_ORANGE,
            Some(ThrowableWeaponKind::Grenade) => COL_WEAPON_GRENADE_OLIVE,
            None => COL_BRASS_HIGHLIGHT,
        }
    };
    canvas.fill_rect(stripe_x, stripe_y, stripe_w, stripe_h, stripe_col);

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (12.0 * sc).clamp(9.0, 42.0);
        let text_x = stripe_x + stripe_w + (6.0 * sc).max(2.0);
        let top_y = if font.is_some() {
            geom.y + (geom.pad_y - 2.0 * sc).max(1.0)
        } else {
            geom.y + geom.pad_y
        };
        canvas.draw_hud_text(
            text_x,
            top_y,
            &geom.weapon_name,
            font,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );

        let bot_y = if font.is_some() {
            (geom.y + geom.h - geom.pad_y - line_h).max(top_y + line_h * 0.85)
        } else {
            (geom.y + geom.h - geom.pad_y - 7.0).max(geom.y + geom.pad_y + 9.0)
        };
        let status_col = if geom.holstered {
            COL_WEAPON_HOLSTER_MUTED
        } else if is_reloading {
            COL_RELOAD_AMBER
        } else if geom.empty_mag {
            COL_CRIMSON_BRIGHT
        } else {
            match geom.throwable {
                Some(ThrowableWeaponKind::Molotov) => COL_WEAPON_MOLOTOV_ORANGE,
                Some(ThrowableWeaponKind::Grenade) => COL_WEAPON_GRENADE_OLIVE,
                None => COL_BRASS_HIGHLIGHT,
            }
        };
        let status_str = if is_reloading {
            "PŘEBÍJENÍ..."
        } else if font.is_some() && !geom.holstered && telemetry.weapon_ammo.is_none() {
            "PŘIPRAVENO"
        } else {
            &geom.status_text
        };
        canvas.draw_hud_text(text_x, bot_y, status_str, font, line_h, 1, status_col, true);

        if !geom.holstered && !is_reloading && telemetry.weapon_ammo.is_some() {
            let tag = match geom.throwable {
                Some(ThrowableWeaponKind::Molotov) => {
                    if font.is_some() {
                        "ZÁPALNÁ"
                    } else {
                        "ZAPALNA"
                    }
                }
                Some(ThrowableWeaponKind::Grenade) => "VRH",
                None => {
                    if font.is_some() {
                        "NÁBOJE"
                    } else {
                        "NABOJE"
                    }
                }
            };
            let tag_w = measure_hud_text(tag, font, line_h, 1);
            let right_edge = geom.x + geom.w - geom.pad_x;
            let tag_x = right_edge - tag_w;
            let left_end = text_x + measure_hud_text(status_str, font, line_h, 1) + 6.0;
            if tag_x > left_end {
                canvas.draw_hud_text(tag_x, bot_y, tag, font, line_h, 1, COL_CREAM_MUTED, true);
            }
        }
    }
}

fn draw_standalone_reload_pill(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    assets: Option<&MafiaHudAssets>,
) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let radar_bottom = layout.radar_cy + layout.radar_outer_r;
    let pill_w = (128.0 * sc).min((w - layout.card_x).max(8.0)).max(8.0);
    let pill_h = (24.0 * sc).min((h * 0.16).max(6.0)).max(4.0);
    let x = layout.card_x.clamp(0.0, (w - pill_w).max(0.0));
    let y = (layout.card_y - gap - pill_h)
        .max(radar_bottom + gap)
        .min((layout.card_y - pill_h).max(0.0))
        .clamp(0.0, (h - pill_h).max(0.0));

    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, pill_w, pill_h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, pill_w, pill_h, COL_WEAPON_PANEL_BG);
    let border_t = (1.3 * sc).max(1.0);
    canvas.stroke_rect(x, y, pill_w, pill_h, border_t, COL_RELOAD_AMBER);

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (11.5 * sc).clamp(8.5, 42.0);
        let label = "PŘEBÍJENÍ...";
        let lw = measure_hud_text(label, font, line_h, 1);
        let tx = x + (pill_w - lw) * 0.5;
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_RELOAD_AMBER, true);
    }
}

fn headlights_pill_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<HeadlightsPillGeometry> {
    if !telemetry.show_vehicle_instruments()
        || !telemetry.headlights_on
        || width == 0
        || height == 0
    {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let pill_w = (64.0 * sc).min((w * 0.24).max(10.0)).max(6.0);
    let pill_h = (20.0 * sc).min((h * 0.14).max(6.0)).max(4.0);
    let gap = (8.0 * sc).max(2.0);
    let x =
        (layout.speedo_cx - layout.speedo_outer_r - gap - pill_w).clamp(0.0, (w - pill_w).max(0.0));
    let y = (layout.speedo_cy - layout.speedo_outer_r * 0.55).clamp(0.0, (h - pill_h).max(0.0));

    Some(HeadlightsPillGeometry {
        x,
        y,
        w: pill_w,
        h: pill_h,
    })
}

fn draw_headlights_pill(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        headlights_pill_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Soft drop shadow + warm dark-charcoal pill backing.
    canvas.fill_rect(
        geom.x + 1.5 * sc,
        geom.y + 1.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 115],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_HEADLIGHT_PILL_BG);

    // Subtle warm-ivory hairline border.
    let border_t = (1.2 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_HEADLIGHT_IVORY_BORDER,
    );

    // Glowing warm-ivory headlamp icon + light beams on the left side of the pill.
    let bulb_r = (3.0 * sc).max(1.2).min((geom.h * 0.28).max(1.0));
    let bulb_cx = geom.x + border_t + (6.5 * sc).max(2.0);
    let bulb_cy = geom.y + geom.h * 0.5;
    canvas.fill_circle_aa(bulb_cx, bulb_cy, bulb_r + 1.0 * sc, [252, 245, 214, 72]);
    canvas.fill_circle_aa(bulb_cx, bulb_cy, bulb_r, COL_HEADLIGHT_IVORY_GLOW);
    if sc >= 0.55 {
        // Three subtle headlamp beam dashes to the left of the bulb.
        let ray_x = (bulb_cx - bulb_r - 3.5 * sc).max(geom.x + border_t + 1.0);
        let ray_w = (2.5 * sc).max(1.0);
        let ray_h = (1.0 * sc).max(1.0);
        for dy_off in [-2.5_f32, 0.0, 2.5] {
            canvas.fill_rect(
                ray_x,
                bulb_cy + dy_off * sc - ray_h * 0.5,
                ray_w,
                ray_h,
                COL_HEADLIGHT_IVORY_GLOW,
            );
        }

        let font = hud_font(assets);
        let line_h = (11.5 * sc).max(8.5);
        let label = if font.is_some() { "SVĚTLA" } else { "SVETLA" };
        let tx = bulb_cx + bulb_r + (5.0 * sc).max(2.0);
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            tx,
            ty,
            label,
            font,
            line_h,
            1,
            COL_HEADLIGHT_IVORY_GLOW,
            true,
        );
    }
}

fn draw_speed_limiter_pill(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if !telemetry.show_vehicle_instruments()
        || !telemetry.speed_limiter_on
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let pill_w = (96.0 * sc).min((w * 0.28).max(12.0)).max(8.0);
    let pill_h = (20.0 * sc).min((h * 0.14).max(6.0)).max(4.0);
    let gap = (8.0 * sc).max(2.0);
    let x =
        (layout.speedo_cx - layout.speedo_outer_r - gap - pill_w).clamp(0.0, (w - pill_w).max(0.0));
    let y = (layout.speedo_cy - 10.0 * sc).clamp(0.0, (h - pill_h).max(0.0));

    let border_col = [238, 174, 52, 245];
    let bg_col = [36, 24, 10, 230];
    let text_col = [252, 206, 92, 255];

    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, pill_w, pill_h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, pill_w, pill_h, bg_col);
    let border_t = (1.3 * sc).max(1.0);
    canvas.stroke_rect(x, y, pill_w, pill_h, border_t, border_col);

    // Amber indicator lamp dot on left side of the speed limiter badge.
    let dot_r = (2.8 * sc).max(1.1).min((pill_h * 0.26).max(1.0));
    let dot_cx = x + border_t + (6.0 * sc).max(2.0);
    let dot_cy = y + pill_h * 0.5;
    canvas.fill_circle_aa(dot_cx, dot_cy, dot_r + 1.0 * sc, [246, 178, 48, 80]);
    canvas.fill_circle_aa(dot_cx, dot_cy, dot_r, border_col);

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (11.5 * sc).max(8.5);
        let label = if telemetry.speedometer_mph {
            "OMEZOVAČ 40"
        } else {
            "OMEZOVAČ 60"
        };
        let tx = dot_cx + dot_r + (5.0 * sc).max(2.0);
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, text_col, true);
    }
}

/// Green -> warm amber -> crimson color ramp for normalized vehicle condition `0.0..=1.0`.
fn car_condition_color(norm: f32) -> [u8; 4] {
    let t = sanitize_unit(norm);
    if t >= 0.5 {
        let k = (t - 0.5) * 2.0;
        [
            lerp_u8(234, 74, k),
            lerp_u8(176, 198, k),
            lerp_u8(46, 86, k),
            250,
        ]
    } else {
        let k = t * 2.0;
        [
            lerp_u8(216, 234, k),
            lerp_u8(38, 176, k),
            lerp_u8(34, 46, k),
            250,
        ]
    }
}

/// Host rasterization of the two INDF_CAR_DAMAGE strips in
/// IndicatorsState::draw_all. Uses uniform scaling so 16:9 and ultrawide
/// viewports preserve the authentic 63:23 bar aspect ratio without stretching.
fn draw_car_damage_bar(canvas: &mut Canvas<'_>, damage: f32, assets: Option<&MafiaHudAssets>) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let screens = if w > h * 3.0 {
        3.0
    } else if w > h * 2.0 {
        2.0
    } else {
        1.0
    };
    let scale = (w / (800.0 * screens)).min(h / 600.0);
    let width = (scale * 63.0).round().max(1.0);
    let height = (scale * 23.0).round().max(1.0);
    let x = (w * 0.5 - scale * 32.0)
        .round()
        .clamp(0.0, (w - width).max(0.0));
    let y = (h - scale * 32.0).round().clamp(0.0, (h - height).max(0.0));
    let fill = crate::indicators::car_damage_bar_fraction(damage).clamp(0.0, 1.0);
    if let Some(atlas) = assets
        .and_then(|assets| assets.int_hud.as_ref())
        .filter(|atlas| atlas.width >= 64 && atlas.height >= 256)
    {
        // The installed 1int.tga is 64 x 256. DrawAll uses normalized
        // UVs, so the 63/64 crop also works on a wider replacement.
        let strip = atlas.width as f32 * (63.0 / 64.0);
        let rows = atlas.height as f32 * (24.0 / 256.0);
        for (row, fraction) in [(2.0, 1.0), (1.0, fill)] {
            blit_texture_region(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                atlas,
                [
                    0,
                    (row * rows).round() as u32,
                    (strip * fraction).round() as u32,
                    rows.round() as u32,
                ],
                [
                    x as i32,
                    y as i32,
                    (width * fraction).round() as i32,
                    height as i32,
                ],
                true,
                1.0,
            );
        }
    } else {
        canvas.fill_rect(x, y, width, height, COL_PANEL_RECESS);
        canvas.fill_rect(x, y, width * fill, height, COL_CRIMSON_BRIGHT);
        canvas.stroke_rect(x, y, width, height, scale.max(1.0), COL_BRASS_OUTER);
    }
}

/// Compact 1930s dark-brass bordered Vehicle Condition (`AUTO`) & Fuel (`PALIVO`)
/// bars neatly stacked to the left of the speedometer dial (below the KM/H badge).
fn draw_vehicle_gauges(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if !telemetry.show_vehicle_instruments()
        || telemetry.full_map_open
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let gap = (8.0 * sc).max(2.0);
    let panel_w = (114.0 * sc).min((w * 0.30).max(12.0)).max(8.0);
    let panel_h = (28.0 * sc).min((h * 0.16).max(8.0)).max(6.0);
    let x = (layout.speedo_cx - layout.speedo_outer_r - gap - panel_w)
        .clamp(0.0, (w - panel_w).max(0.0));
    let y = (layout.speedo_cy + 39.0 * sc).clamp(0.0, (h - panel_h).max(0.0));

    // Soft drop shadow + dark vintage panel backing + brass border.
    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, panel_w, panel_h, [0, 0, 0, 120]);
    canvas.fill_rect(x, y, panel_w, panel_h, COL_PANEL_BG);
    let border_t = (1.3 * sc).max(1.0);
    canvas.stroke_rect(x, y, panel_w, panel_h, border_t, COL_BRASS_OUTER);

    let pad_x = (5.0 * sc).max(1.5);
    let pad_y = (4.0 * sc).max(1.0);
    let row_gap = (3.5 * sc).max(1.0);
    let inner_h = (panel_h - 2.0 * pad_y - row_gap).max(2.0);
    let row_h = (inner_h * 0.5).max(1.5);

    let label_w = if sc >= 0.55 {
        (40.0 * sc).min(panel_w * 0.42)
    } else {
        0.0
    };
    let bar_x = x + pad_x + label_w;
    let bar_w = (x + panel_w - pad_x - bar_x).max(2.0);

    let health_norm = (sanitize_finite(telemetry.car_health) / 100.0).clamp(0.0, 1.0);
    let fuel_norm = sanitize_unit(telemetry.car_fuel);
    let rows = [
        ("AUTO", health_norm, car_condition_color(health_norm)),
        ("PALIVO", fuel_norm, COL_FUEL_GOLD),
    ];

    let font = hud_font(assets);
    let line_h = (9.5 * sc).max(7.5);

    for (idx, (label, frac, fill_col)) in rows.iter().enumerate() {
        let ry = y + pad_y + (idx as f32) * (row_h + row_gap);
        if sc >= 0.55 {
            let ty = if font.is_some() {
                ry + (row_h - line_h) * 0.5
            } else {
                ry + (row_h - 7.0) * 0.5
            };
            canvas.draw_hud_text(x + pad_x, ty, label, font, line_h, 1, COL_CREAM_MUTED, true);
        }

        // Recessed bar track + brass hairline frame.
        canvas.fill_rect(bar_x, ry, bar_w, row_h, COL_PANEL_RECESS);
        canvas.stroke_rect(
            bar_x,
            ry,
            bar_w,
            row_h,
            (0.9 * sc).max(0.6),
            COL_BRASS_SHADOW,
        );

        let inset = (1.0 * sc).max(0.5);
        let fill_max_w = (bar_w - 2.0 * inset).max(0.0);
        let fill_h = (row_h - 2.0 * inset).max(1.0);
        let fill_w = fill_max_w * (*frac);
        if fill_w > 0.25 {
            canvas.fill_rect(bar_x + inset, ry + inset, fill_w, fill_h, *fill_col);
            // Subtle warm top sheen for authentic 1930s enamel finish.
            if fill_h >= 3.0 {
                canvas.fill_rect(
                    bar_x + inset,
                    ry + inset,
                    fill_w,
                    (1.2 * sc).max(1.0),
                    [255, 248, 224, 70],
                );
            }
        }
    }
}

/// Antique-gold 1930s USD cash counter badge neatly below the top-left radar.
fn draw_cash_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(cash) = telemetry.cash_usd else {
        return;
    };
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let label = format!("${}", cash.max(0));
    let font = hud_font(assets);
    let line_h = (12.0 * sc).clamp(8.5, 14.0);
    let text_w = measure_hud_text(&label, font, line_h, 1);

    let pad_x = (10.0 * sc).max(2.0);
    let badge_w = (text_w + 2.0 * pad_x)
        .max(76.0 * sc)
        .min((w * 0.40).max(12.0))
        .max(8.0);
    let badge_h = (22.0 * sc).min((h * 0.14).max(6.0)).max(5.0);
    let gap = (7.0 * sc).max(2.0);
    let max_x = (w - badge_w).max(0.0);
    let min_x = (2.0 * sc).min(max_x);
    let x = (layout.radar_cx - badge_w * 0.5).clamp(min_x, max_x);
    let y = (layout.radar_cy + layout.radar_outer_r + gap).clamp(0.0, (h - badge_h).max(0.0));

    canvas.fill_rect(x + 1.5 * sc, y + 1.5 * sc, badge_w, badge_h, [0, 0, 0, 128]);
    canvas.fill_rect(x, y, badge_w, badge_h, [16, 12, 9, 232]);
    let border_t = (1.4 * sc).max(1.0);
    canvas.stroke_rect(x, y, badge_w, badge_h, border_t, COL_BRASS_OUTER);
    if badge_w > 12.0 && badge_h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (badge_w - 2.0 * inset).max(1.0),
            (badge_h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let tx = x + (badge_w - text_w) * 0.5;
        let ty = if font.is_some() {
            y + (badge_h - line_h) * 0.5
        } else {
            y + (badge_h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, &label, font, line_h, 1, COL_CASH_GOLD, true);
    }
}

/// Screen-space bounds for the dedicated 50×50 Mafia 1 compass dial (`g_indicators.cpp:3248-3315`).
#[derive(Clone, Copy, Debug)]
struct CompassDialGeometry {
    x: f32,
    y: f32,
    size: f32,
    cx: f32,
    cy: f32,
    outer_r: f32,
    inner_r: f32,
}

fn active_compass_target_xz(telemetry: &LiveHudTelemetry) -> Option<[f32; 2]> {
    telemetry
        .traffic_blips
        .iter()
        .find(|blip| {
            blip.kind == RadarBlipKind::Objective
                && blip.world_xz[0].is_finite()
                && blip.world_xz[1].is_finite()
        })
        .map(|blip| blip.world_xz)
}

fn compass_dial_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<CompassDialGeometry> {
    if width == 0 || height == 0 || telemetry.championship_hud.is_some() || telemetry.full_map_open
    {
        return None;
    }
    active_compass_target_xz(telemetry)?;
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let size = (50.0 * sc).min(w.min(h) * 0.45).max(8.0);
    let outer_r = size * 0.5;
    let bezel = (3.5 * sc).max(1.0).min(outer_r * 0.30);
    let inner_r = (outer_r - bezel).max(2.0);
    let gap = (8.0 * sc).max(2.0);
    let cash_offset = if telemetry.cash_usd.is_some() {
        let cash_gap = (7.0 * sc).max(2.0);
        let cash_h = (22.0 * sc).min((h * 0.14).max(6.0)).max(5.0);
        cash_gap + cash_h + gap
    } else {
        gap
    };
    let max_x = (w - size).max(0.0);
    let min_x = (2.0 * sc).min(max_x);
    let x = (layout.radar_cx - outer_r).clamp(min_x, max_x);
    let top_y = layout.radar_cy + layout.radar_outer_r + cash_offset;
    let max_y = (h - size).max(0.0);
    let y = top_y.clamp(0.0, max_y);
    Some(CompassDialGeometry {
        x,
        y,
        size,
        cx: x + outer_r,
        cy: y + outer_r,
        outer_r,
        inner_r,
    })
}

/// Exact Mafia 1 compass dial sub-rect from `maps/2int.tga` / `maps/2intnoc.tga`
/// (`G_IndicatorsClass::DrawAll` `INDF_COMPASS`, `g_indicators.cpp:3248-3288`:
/// `u = 187..255/256`, `v = 172..241/256` -> `[187, 172, 68, 69]` on a 256×256 atlas).
fn compass_dial_src_rect(dial: &lhr_assets::Texture) -> [u32; 4] {
    if dial.width >= 256 && dial.height >= 256 {
        let sx = (dial.width as f32 * (187.0 / 256.0)).round() as u32;
        let sy = (dial.height as f32 * (172.0 / 256.0)).round() as u32;
        let ex = (dial.width as f32 * (255.0 / 256.0)).round() as u32;
        let ey = (dial.height as f32 * (241.0 / 256.0)).round() as u32;
        let sx = sx.min(dial.width.saturating_sub(1));
        let sy = sy.min(dial.height.saturating_sub(1));
        let sw = ex.saturating_sub(sx).max(1).min(dial.width - sx);
        let sh = ey.saturating_sub(sy).max(1).min(dial.height - sy);
        [sx, sy, sw, sh]
    } else {
        [0, 0, dial.width, dial.height]
    }
}

fn select_compass_dial(
    assets: Option<&MafiaHudAssets>,
    is_night: bool,
) -> Option<&lhr_assets::Texture> {
    let a = assets?;
    if is_night {
        a.tachometer_night
            .as_ref()
            .or(a.tachometer_day.as_ref())
            .or(a.tachometer_night_mph.as_ref())
            .or(a.tachometer_day_mph.as_ref())
    } else {
        a.tachometer_day
            .as_ref()
            .or(a.tachometer_night.as_ref())
            .or(a.tachometer_day_mph.as_ref())
            .or(a.tachometer_night_mph.as_ref())
    }
}

/// Authentic dedicated 50×50 Mafia 1 Compass dial (`g_indicators.cpp:3248-3315`)
/// sliced from `2int.tga` / `2intnoc.tga` (`u = 187..255/256, v = 172..241/256`,
/// with procedural 1930s brass-bezel fallback) pointing toward the active
/// mission objective / taxi waypoint with a rotating crimson/gold needle and `N` tick.
fn draw_compass_dial(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let Some(target_xz) = active_compass_target_xz(telemetry) else {
        return;
    };
    let Some(geom) =
        compass_dial_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };

    let sc = layout.scale;
    let cx = geom.cx;
    let cy = geom.cy;
    let r_out = geom.outer_r;
    let r_in = geom.inner_r;
    let yaw = sanitize_finite(telemetry.player_yaw_rad);

    // 1. Compass face: authentic `2int.tga` / `2intnoc.tga` slice or procedural brass bezel.
    if let Some(dial) = select_compass_dial(assets, telemetry.is_night_mission) {
        let src_rect = compass_dial_src_rect(dial);
        let dx0 = geom.x.round() as i32;
        let dy0 = geom.y.round() as i32;
        let dim = geom.size.round().max(1.0) as i32;
        blit_texture_region(
            canvas.rgba,
            canvas.width as u32,
            canvas.height as u32,
            dial,
            src_rect,
            [dx0, dy0, dim, dim],
            true,
            0.96,
        );
    } else {
        canvas.fill_circle_aa(
            cx + 1.2 * sc,
            cy + 1.5 * sc,
            r_out + 1.0 * sc,
            [0, 0, 0, 118],
        );
        let face_col = if telemetry.is_night_mission {
            [28, 25, 17, 238]
        } else {
            [20, 18, 15, 234]
        };
        canvas.fill_circle_aa(cx, cy, r_in + 0.5, face_col);
        canvas.stroke_ring_aa(
            cx,
            cy,
            (r_in * 0.72 - 0.5 * sc).max(0.5),
            r_in * 0.72 + 0.5 * sc,
            COL_RADAR_RING,
        );
        for step in 0..8 {
            let tick_angle = -yaw + (step as f32) * std::f32::consts::FRAC_PI_4;
            let (tdx, tdy) = dial_dir(tick_angle);
            let is_cardinal = step % 2 == 0;
            let t_out = r_in - 1.2 * sc;
            let t_in = r_in - if is_cardinal { 4.8 * sc } else { 3.0 * sc };
            let t_col = if step == 0 {
                COL_CRIMSON_BRIGHT
            } else if is_cardinal {
                COL_BRASS_HIGHLIGHT
            } else {
                COL_CREAM_MUTED
            };
            canvas.draw_tapered_segment_aa(
                [cx + tdx * t_in, cy + tdy * t_in],
                [cx + tdx * t_out, cy + tdy * t_out],
                (0.75 * sc).max(0.4),
                (0.75 * sc).max(0.4),
                t_col,
                Some((cx, cy, r_in)),
            );
        }
        let mid_r = r_in + (r_out - r_in) * 0.40;
        let hi_r = r_in + (r_out - r_in) * 0.75;
        canvas.stroke_ring_aa(cx, cy, r_in, mid_r, COL_BRASS_SHADOW);
        canvas.stroke_ring_aa(cx, cy, mid_r, hi_r, COL_BRASS_OUTER);
        canvas.stroke_ring_aa(cx, cy, hi_r, r_out, COL_BRASS_HIGHLIGHT);
    }

    // 2. Tiny rotating North tick & "N" marker on the dial rim.
    let (n_dx, n_dy) = dial_dir(-yaw);
    let n_tick_in = (r_in * 0.74).max(1.0);
    let n_tick_out = (r_in * 0.98).max(1.5);
    canvas.draw_tapered_segment_aa(
        [cx + n_dx * n_tick_in, cy + n_dy * n_tick_in],
        [cx + n_dx * n_tick_out, cy + n_dy * n_tick_out],
        (1.05 * sc).max(0.45),
        (1.05 * sc).max(0.45),
        COL_CRIMSON_BRIGHT,
        Some((cx, cy, r_out)),
    );
    if sc >= 0.75 {
        let n_pos_r = (r_in * 0.58).max(2.0);
        let tx = (cx + n_dx * n_pos_r - 2.5).round() as i32;
        let ty = (cy + n_dy * n_pos_r - 3.5).round() as i32;
        canvas.draw_text(tx, ty, "N", 1, COL_IVORY_BRIGHT, true);
    }

    // 3. Rotating crimson/gold objective needle (`atan2(dx, dz) - player_yaw`).
    let dx = target_xz[0] - sanitize_finite(telemetry.player_pos[0]);
    let dz = target_xz[1] - sanitize_finite(telemetry.player_pos[2]);
    let rel_bearing = if dx * dx + dz * dz > 1e-6 {
        dx.atan2(dz) - yaw
    } else {
        0.0
    };
    let (dir_x, dir_y) = dial_dir(rel_bearing);
    let tip_len = (r_in * 0.84).max(3.0);
    let tail_len = (r_in * 0.56).max(2.0);
    let tip = [cx + dir_x * tip_len, cy + dir_y * tip_len];
    let tail = [cx - dir_x * tail_len, cy - dir_y * tail_len];
    let hub_r = (2.3 * sc).max(0.8);
    let tip_r = (0.65 * sc).max(0.35);
    let tail_r = (0.9 * sc).max(0.4);

    // Subtle shadow underneath the needle.
    canvas.draw_tapered_segment_aa(
        [tail[0] + 1.0 * sc, tail[1] + 1.2 * sc],
        [tip[0] + 1.0 * sc, tip[1] + 1.2 * sc],
        hub_r,
        tip_r + 0.2,
        [0, 0, 0, 140],
        Some((cx, cy, r_in)),
    );
    // Gold counterweight tail.
    canvas.draw_tapered_segment_aa(
        [cx, cy],
        tail,
        hub_r * 0.85,
        tail_r,
        COL_BRASS_HIGHLIGHT,
        Some((cx, cy, r_in)),
    );
    // Crimson pointer half with gold highlight spine.
    let needle_crimson = if telemetry.is_night_mission {
        [244, 52, 40, 255]
    } else {
        [224, 34, 26, 255]
    };
    canvas.draw_tapered_segment_aa(
        [cx, cy],
        tip,
        hub_r,
        tip_r,
        needle_crimson,
        Some((cx, cy, r_in)),
    );
    canvas.draw_tapered_segment_aa(
        [cx + dir_x * (hub_r * 0.5), cy + dir_y * (hub_r * 0.5)],
        [cx + dir_x * (tip_len * 0.70), cy + dir_y * (tip_len * 0.70)],
        (0.8 * sc).max(0.35),
        (0.4 * sc).max(0.25),
        COL_RADAR_OBJECTIVE_GOLD,
        Some((cx, cy, r_in)),
    );

    // Center brass pivot cap.
    let cap_r = (2.9 * sc).max(1.0);
    canvas.fill_circle_aa(cx, cy, cap_r, COL_BRASS_SHADOW);
    canvas.fill_circle_aa(cx, cy, cap_r * 0.65, COL_BRASS_HIGHLIGHT);
}

/// Compute the lowest occupied Y coordinate among top-center status widgets
/// (police alert badge, police pursuit prompt + arrest bar, and championship
/// racing strip) so banners, toasts, and tram badges stack cleanly underneath
/// without overlapping.
fn top_center_status_bottom(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<f32> {
    if width == 0 || height == 0 {
        return None;
    }
    let h = height as f32;
    let sc = layout.scale;
    let gap = (6.0 * sc).max(2.0);
    let badge_geom = police_alert_geometry(width, height, layout, telemetry);
    let mut bottom = badge_geom.as_ref().map(|g| g.y + g.h);

    if !telemetry.busted {
        let mut next_y = badge_geom
            .as_ref()
            .map_or((16.0 * sc).max(2.0), |g| g.y + g.h + gap);
        if telemetry
            .police_prompt
            .as_deref()
            .map(clean_hud_localized_text)
            .is_some_and(|p| !p.is_empty())
        {
            let line_h = (12.5 * sc).clamp(8.5, 42.0);
            let pad_y = (6.0 * sc).max(2.0);
            let pill_h = (line_h + 2.0 * pad_y).min((h * 0.16).max(6.0)).max(6.0);
            let y = next_y.clamp(0.0, (h - pill_h).max(0.0));
            let pill_bottom = y + pill_h;
            bottom = Some(bottom.map_or(pill_bottom, |b| b.max(pill_bottom)));
            next_y = pill_bottom + gap;
        }
        if sanitize_unit(telemetry.arrest_progress) > 0.01 {
            let box_h = (34.0 * sc).min((h * 0.20).max(8.0)).max(8.0);
            let y = next_y.clamp(0.0, (h - box_h).max(0.0));
            let box_bottom = y + box_h;
            bottom = Some(bottom.map_or(box_bottom, |b| b.max(box_bottom)));
        }
    }

    if telemetry
        .championship_hud
        .as_ref()
        .is_some_and(|c| !c.show_modal)
    {
        return Some(race::strip_bottom(layout));
    }

    bottom
}

/// Centered top status toast pill (dark mahogany + gold trim + warm cream text).
fn draw_status_toast(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(raw) = telemetry.status_toast.as_deref() else {
        return;
    };
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);

    let radar_right = layout.radar_cx + layout.radar_outer_r + (10.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).max(w * 0.46);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_w = corridor_w.min((w - 2.0 * margin).max(12.0));

    let font = hud_font(assets);
    let line_h = (12.5 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x)
        .max((120.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));
    let mut y = (78.0 * sc).clamp(0.0, (h - pill_h).max(0.0));
    if let Some(top_bottom) =
        top_center_status_bottom(canvas.width as u32, canvas.height as u32, layout, telemetry)
    {
        let below_status = top_bottom + (6.0 * sc).max(2.0);
        if below_status > y {
            y = below_status.clamp(0.0, (h - pill_h).max(0.0));
        }
    }
    if let Some(banner) =
        mission_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    {
        let below_banner = banner.y + banner.h + (6.0 * sc).max(2.0);
        if below_banner > y {
            y = below_banner.clamp(0.0, (h - pill_h).max(0.0));
        }
    } else if let Some(chapter) =
        chapter_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    {
        let below_chapter = chapter.y + chapter.h + (6.0 * sc).max(2.0);
        if below_chapter > y {
            y = below_chapter.clamp(0.0, (h - pill_h).max(0.0));
        }
    }

    // The setup/results panel takes the middle 70% of a normal viewport.
    // Keep timed save feedback in the free space above its heading.
    if telemetry
        .championship_hud
        .as_ref()
        .is_some_and(|c| c.show_modal)
    {
        y = ((h * 0.15 - pill_h) * 0.5).max(0.0);
    }
    canvas.fill_rect(x + 2.0 * sc, y + 2.0 * sc, pill_w, pill_h, [0, 0, 0, 128]);
    canvas.fill_rect(x, y, pill_w, pill_h, COL_TOAST_MAHOGANY);
    let border_t = (1.4 * sc).max(1.0);
    canvas.stroke_rect(x, y, pill_w, pill_h, border_t, COL_BRASS_OUTER);
    if pill_w > 12.0 && pill_h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            (pill_w - 2.0 * inset).max(1.0),
            (pill_h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.55 {
        let tx = x + (pill_w - text_w) * 0.5;
        let ty = if font.is_some() {
            y + (pill_h - line_h) * 0.5
        } else {
            y + (pill_h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, &display, font, line_h, 1, COL_IVORY_BRIGHT, true);
    }
}

/// Deterministic 1930s atmospheric diagonal silver-blue rain streaks across the
/// viewport, smoothly animated by `particle_tick` with zero heap allocations.
fn draw_rain_streaks(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let intensity = sanitize_finite(telemetry.rain_intensity).clamp(0.0, 1.0);
    if intensity <= 0.01 || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let streak_count = ((intensity * 140.0).round() as usize).clamp(4, 140);
    let tick_phase = (telemetry.particle_tick % 100_000) as f32;
    let thickness_scale = (w / 1280.0).min(h / 720.0).clamp(0.35, 1.25);

    for i in 0..streak_count {
        let mut hash = (i as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(0xBF58_476D_1CE4_E5B9);
        hash ^= hash >> 30;
        hash = hash.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        hash ^= hash >> 27;

        let u0 = ((hash & 0xFFFF) as f32) / 65535.0;
        let v0 = (((hash >> 16) & 0xFFFF) as f32) / 65535.0;
        let depth = (((hash >> 32) & 0xFFFF) as f32) / 65535.0;

        let speed_y = 0.018 + depth * 0.024;
        let wind_x = -0.0045 - depth * 0.0055;
        let x_frac = (u0 + tick_phase * wind_x).rem_euclid(1.0);
        let y_frac = (v0 + tick_phase * speed_y).rem_euclid(1.0);

        let x0 = x_frac * w;
        let y0 = y_frac * h;
        let len = (h * (0.028 + depth * 0.032)).clamp(1.0, 52.0);
        let slant = 0.22 + depth * 0.08;
        let x1 = x0 - len * slant;
        let y1 = y0 + len;

        let alpha = ((46.0 + depth * 72.0) * (0.45 + 0.55 * intensity))
            .round()
            .clamp(1.0, 165.0) as u8;
        let col = [
            lerp_u8(168, 206, depth),
            lerp_u8(192, 224, depth),
            lerp_u8(220, 248, depth),
            alpha,
        ];
        let r0 = (0.35 + depth * 0.30) * thickness_scale;
        let r1 = (0.55 + depth * 0.45) * thickness_scale;
        canvas.draw_tapered_segment_aa([x0, y0], [x1, y1], r0, r1, col, None);
    }
}

/// Soft translucent warm-grey exhaust smoke puffs rising gently near lower-center
/// behind the player's car tailpipe (`x ~ 0.48..0.52 * w`, `y ~ 0.72..0.82 * h`).
fn draw_exhaust_smoke(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    if !telemetry.in_car || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let alpha_in = sanitize_finite(telemetry.exhaust_smoke_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let tick = (telemetry.particle_tick % 100_000) as f32;
    let min_dim = w.min(h);

    for i in 0..4usize {
        let phase = (tick * 0.022 + (i as f32) * 0.25).fract();
        let env = (phase * 4.0).min(1.0) * (1.0 - phase).powf(0.85);
        let puff_alpha = alpha_in * env * 0.38;
        if puff_alpha <= 0.004 {
            continue;
        }

        let sway = (phase * TAU + (i as f32) * 1.7).sin() * 0.007 * w;
        let cx = w * (0.486 + 0.026 * phase) + sway;
        let cy = h * (0.815 - 0.090 * phase);
        let radius = (min_dim * (0.018 + 0.026 * phase)).clamp(1.0, 48.0);

        let smoke_col = [
            lerp_u8(168, 198, phase),
            lerp_u8(162, 192, phase),
            lerp_u8(152, 182, phase),
            255,
        ];

        let ix0 = ((cx - radius).floor() as i32).max(0);
        let iy0 = ((cy - radius).floor() as i32).max(0);
        let ix1 = ((cx + radius).ceil() as i32).min(canvas.width);
        let iy1 = ((cy + radius).ceil() as i32).min(canvas.height);

        for y in iy0..iy1 {
            let dy = ((y as f32 + 0.5) - cy) / radius;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = ((x as f32 + 0.5) - cx) / radius;
                let dist_sq = dx * dx + dy2;
                if dist_sq >= 1.0 {
                    continue;
                }
                let falloff = 1.0 - dist_sq.sqrt();
                let cov = falloff * falloff * puff_alpha;
                if cov > 0.002 {
                    canvas.blend_pixel(x, y, smoke_col, cov);
                }
            }
        }
    }
}

/// Dark charcoal-grey hood engine damage smoke wisps rising near the front car
/// hood (`x ~ 0.47..0.53 * w`, `y ~ 0.46..0.58 * h`), animated by
/// `telemetry.particle_tick` and distinct from lower tailpipe exhaust.
fn draw_engine_damage_smoke(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    if !telemetry.in_car
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }
    let alpha_in = sanitize_finite(telemetry.engine_smoke_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let tick = (telemetry.particle_tick % 100_000) as f32;
    let min_dim = w.min(h);

    for i in 0..4usize {
        let phase = (tick * 0.026 + (i as f32) * 0.25).fract();
        let env = (phase * 4.0).min(1.0) * (1.0 - phase).powf(0.80);
        let puff_alpha = alpha_in * env * 0.58;
        if puff_alpha <= 0.004 {
            continue;
        }

        let lane_offset = ((i as f32) - 1.5) * 0.0065 * w;
        let sway = (phase * TAU + (i as f32) * 1.45).sin() * 0.0085 * w;
        let cx = (w * 0.50 + lane_offset + sway).clamp(w * 0.47, w * 0.53);
        let cy = h * (0.58 - 0.12 * phase);
        let radius = (min_dim * (0.016 + 0.024 * phase)).clamp(1.0, 44.0);

        // Dark charcoal-grey engine smoke (thick soot near hood, softer grey as it rises).
        let smoke_col = [
            lerp_u8(28, 62, phase),
            lerp_u8(26, 58, phase),
            lerp_u8(24, 56, phase),
            255,
        ];

        let ix0 = ((cx - radius).floor() as i32).max(0);
        let iy0 = ((cy - radius).floor() as i32).max(0);
        let ix1 = ((cx + radius).ceil() as i32).min(canvas.width);
        let iy1 = ((cy + radius).ceil() as i32).min(canvas.height);

        for y in iy0..iy1 {
            let dy = ((y as f32 + 0.5) - cy) / radius;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = ((x as f32 + 0.5) - cx) / radius;
                let dist_sq = dx * dx + dy2;
                if dist_sq >= 1.0 {
                    continue;
                }
                let falloff = 1.0 - dist_sq.sqrt();
                let cov = falloff * falloff * puff_alpha;
                if cov > 0.002 {
                    canvas.blend_pixel(x, y, smoke_col, cov);
                }
            }
        }
    }
}

/// Authentic 1930s Mafia 1 dark circular telescopic sniper rifle scope overlay:
/// opaque dark matte outside radius `0.42 * min(w, h)`, thin aged brass/steel
/// bezel ring, fine horizontal + vertical black hairlines with mil-dot
/// rangefinder ticks along the lower vertical post, and crisp center aiming
/// intersection.
pub fn draw_sniper_scope_overlay(rgba: &mut [u8], width: u32, height: u32) {
    if width == 0 || height == 0 {
        return;
    }
    let Some(pixel_count) = (width as usize).checked_mul(height as usize) else {
        return;
    };
    let Some(byte_len) = pixel_count.checked_mul(4) else {
        return;
    };
    if rgba.len() < byte_len {
        return;
    }

    let w = width as f32;
    let h = height as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let min_dim = w.min(h);
    let r_aperture = (0.42 * min_dim).max(1.0);
    let bezel_w = (min_dim * 0.012).clamp(1.5, 10.0);
    let r_bezel_outer = r_aperture + bezel_w;
    let r_vignette_inner = r_aperture * 0.86;
    let r_vignette_inner_sq = r_vignette_inner * r_vignette_inner;
    let r_aperture_sq = r_aperture * r_aperture;
    let r_bezel_outer_sq = r_bezel_outer * r_bezel_outer;
    let r_bezel_inner_end = r_aperture + bezel_w * 0.25;
    let r_bezel_inner_end_sq = r_bezel_inner_end * r_bezel_inner_end;
    let r_bezel_brass_end = r_aperture + bezel_w * 0.72;
    let r_bezel_brass_end_sq = r_bezel_brass_end * r_bezel_brass_end;
    let inv_vignette_sq_span = 1.0 / (r_aperture_sq - r_vignette_inner_sq).max(1.0);

    let matte_outer: [u8; 4] = [6, 6, 8, 255];
    let bezel_steel: [u8; 4] = [32, 30, 28, 255];
    let bezel_brass: [u8; 4] = [132, 108, 66, 255];
    let bezel_inner: [u8; 4] = [16, 15, 14, 255];

    let buf = &mut rgba[..byte_len];
    for y in 0..height {
        let dy = (y as f32 + 0.5) - cy;
        let dy2 = dy * dy;
        let row_off = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let dx = (x as f32 + 0.5) - cx;
            let dist_sq = dx * dx + dy2;
            if dist_sq <= r_vignette_inner_sq {
                // Preserve clear center optical aperture untouched.
                continue;
            }
            let idx = row_off + (x as usize) * 4;
            if dist_sq >= r_bezel_outer_sq {
                buf[idx..idx + 4].copy_from_slice(&matte_outer);
            } else if dist_sq >= r_aperture_sq {
                let col = if dist_sq < r_bezel_inner_end_sq {
                    bezel_inner
                } else if dist_sq < r_bezel_brass_end_sq {
                    bezel_brass
                } else {
                    bezel_steel
                };
                buf[idx..idx + 4].copy_from_slice(&col);
            } else {
                // Subtle optical edge vignette just inside the bezel rim using
                // squared-distance ratio (zero per-pixel sqrt()).
                let edge_t =
                    ((dist_sq - r_vignette_inner_sq) * inv_vignette_sq_span).clamp(0.0, 1.0);
                let dark_a = edge_t * edge_t * 0.52;
                let keep = 1.0 - dark_a;
                buf[idx] = ((buf[idx] as f32) * keep).round().clamp(0.0, 255.0) as u8;
                buf[idx + 1] = ((buf[idx + 1] as f32) * keep).round().clamp(0.0, 255.0) as u8;
                buf[idx + 2] = ((buf[idx + 2] as f32) * keep).round().clamp(0.0, 255.0) as u8;
                buf[idx + 3] = buf[idx + 3].max((dark_a * 255.0).round() as u8);
            }
        }
    }

    // Fine black crosshairs, heavier 1930s outer stadia posts, and mil-dot
    // rangefinder ticks along the lower vertical post.
    let mut canvas = Canvas {
        rgba: buf,
        width: width as i32,
        height: height as i32,
    };
    let hairline_t = (min_dim * 0.0025).clamp(1.0, 3.0).ceil();
    let post_t = (min_dim * 0.0065).clamp(2.0, 8.0);
    let hairline_col: [u8; 4] = [8, 8, 8, 245];
    let post_col: [u8; 4] = [10, 10, 10, 252];

    // Pixel-aligned full-diameter horizontal & vertical hairlines meeting crisply at center.
    let hx = cx.floor() - ((hairline_t - 1.0) * 0.5).floor();
    let hy = cy.floor() - ((hairline_t - 1.0) * 0.5).floor();
    canvas.fill_rect(
        cx - r_aperture,
        hy,
        r_aperture * 2.0,
        hairline_t,
        hairline_col,
    );
    canvas.fill_rect(
        hx,
        cy - r_aperture,
        hairline_t,
        r_aperture * 2.0,
        hairline_col,
    );

    // Classic 1930s thicker outer stadia posts (left, right, bottom).
    let post_start = r_aperture * 0.52;
    let post_len = (r_aperture - post_start).max(1.0);
    canvas.fill_rect(
        cx - r_aperture,
        cy - post_t * 0.5,
        post_len,
        post_t,
        post_col,
    );
    canvas.fill_rect(
        cx + post_start,
        cy - post_t * 0.5,
        post_len,
        post_t,
        post_col,
    );
    canvas.fill_rect(
        cx - post_t * 0.5,
        cy + post_start,
        post_t,
        post_len,
        post_col,
    );

    // Mil-dot rangefinder ticks along the lower vertical post.
    let tick_t = (min_dim * 0.0020).clamp(1.0, 2.5);
    let dot_r = (min_dim * 0.0032).clamp(1.0, 3.5);
    for (idx, frac) in [0.12_f32, 0.24, 0.36, 0.48].iter().enumerate() {
        let ty = cy + r_aperture * *frac;
        let half_w = r_aperture * if idx % 2 == 1 { 0.036 } else { 0.022 };
        canvas.fill_rect(
            cx - half_w,
            ty - tick_t * 0.5,
            half_w * 2.0,
            tick_t,
            post_col,
        );
        canvas.fill_circle_aa(cx, ty, dot_r, post_col);
    }

    // Subtle horizontal windage ticks on either side of center.
    let wind_half_h = (r_aperture * 0.018).max(2.0);
    for frac in [0.15_f32, 0.30] {
        for sign in [-1.0_f32, 1.0] {
            let tx = cx + sign * r_aperture * frac;
            canvas.fill_rect(
                tx - tick_t * 0.5,
                cy - wind_half_h,
                tick_t,
                wind_half_h * 2.0,
                hairline_col,
            );
        }
    }
}

/// Authentic 1930s Mafia 1 dynamic on-foot aim crosshair centered on the
/// viewport with warm ivory/brass ticks, dark contrast outline, recoil/movement
/// spread bloom, and a crimson 4-diagonal X hit-marker flash.
fn draw_aim_crosshair(canvas: &mut Canvas<'_>, layout: &HudLayout, telemetry: &LiveHudTelemetry) {
    if telemetry.in_car
        || telemetry.weapon_holstered
        || telemetry.sniper_scope_active
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
        || canvas.width <= 0
        || canvas.height <= 0
    {
        return;
    }

    let sc = layout.scale;
    let cx = canvas.width as f32 * 0.5;
    let cy = canvas.height as f32 * 0.5;
    let spread = sanitize_unit(telemetry.crosshair_spread);
    let hit_flash = sanitize_unit(telemetry.crosshair_hit_flash);

    let base_gap = (4.0 + spread * 14.0) * sc;
    let gap = if telemetry.crouching {
        base_gap * 0.65
    } else {
        base_gap
    };
    let tick_len = (7.5 * sc).max(1.0);
    let tick_thick = (2.0 * sc).max(1.0);
    let outline_pad = 1.0;

    let base_col: [u8; 4] = [245, 232, 196, 225];
    let crimson_col: [u8; 4] = [238, 38, 30, 248];
    let tick_col = if hit_flash > 0.01 {
        let t = (0.35 + 0.65 * hit_flash).clamp(0.0, 1.0);
        [
            lerp_u8(base_col[0], crimson_col[0], t),
            lerp_u8(base_col[1], crimson_col[1], t),
            lerp_u8(base_col[2], crimson_col[2], t),
            lerp_u8(base_col[3], crimson_col[3], t),
        ]
    } else {
        base_col
    };
    let outline_col: [u8; 4] = [10, 8, 7, 210];

    let ticks = [
        // Left tick
        (
            cx - gap - tick_len,
            cy - tick_thick * 0.5,
            tick_len,
            tick_thick,
        ),
        // Right tick
        (cx + gap, cy - tick_thick * 0.5, tick_len, tick_thick),
        // Top tick
        (
            cx - tick_thick * 0.5,
            cy - gap - tick_len,
            tick_thick,
            tick_len,
        ),
        // Bottom tick
        (cx - tick_thick * 0.5, cy + gap, tick_thick, tick_len),
    ];

    for (rx, ry, rw, rh) in ticks {
        canvas.fill_rect(
            rx - outline_pad,
            ry - outline_pad,
            rw + 2.0 * outline_pad,
            rh + 2.0 * outline_pad,
            outline_col,
        );
        canvas.fill_rect(rx, ry, rw, rh, tick_col);
    }

    // Crisp center pip with 1 px dark outline.
    let pip_size = (2.0 * sc).max(1.0);
    let pip_x = cx - pip_size * 0.5;
    let pip_y = cy - pip_size * 0.5;
    canvas.fill_rect(
        pip_x - outline_pad,
        pip_y - outline_pad,
        pip_size + 2.0 * outline_pad,
        pip_size + 2.0 * outline_pad,
        outline_col,
    );
    canvas.fill_rect(pip_x, pip_y, pip_size, pip_size, tick_col);

    // Subtle crimson 4-diagonal X hit-marker around center on hit flash.
    if hit_flash > 0.01 {
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let diag_in = (3.0 * sc).max(1.0);
        let diag_out = diag_in + (5.5 * sc * (0.45 + 0.55 * hit_flash)).max(1.0);
        let hit_a = (245.0 * hit_flash).round().clamp(16.0, 248.0) as u8;
        let hit_outline_a = (180.0 * hit_flash).round().clamp(12.0, 200.0) as u8;
        let hit_col = [238, 38, 30, hit_a];
        let hit_outline = [12, 6, 6, hit_outline_a];
        let hit_r = (0.95 * sc).max(0.5);
        for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let p0 = [cx + sx * inv_sqrt2 * diag_in, cy + sy * inv_sqrt2 * diag_in];
            let p1 = [
                cx + sx * inv_sqrt2 * diag_out,
                cy + sy * inv_sqrt2 * diag_out,
            ];
            canvas.draw_tapered_segment_aa(p0, p1, hit_r + 0.9, hit_r + 0.9, hit_outline, None);
            canvas.draw_tapered_segment_aa(p0, p1, hit_r, hit_r, hit_col, None);
        }
    }
}

/// Subtle warm golden-orange radial muzzle flash glow near bottom-center/lower-right.
fn draw_muzzle_flash(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let alpha_in = sanitize_finite(telemetry.muzzle_flash_alpha);
    if alpha_in <= 0.01 || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let peak_a = alpha_in.clamp(0.0, 1.0) * 0.45;
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let cx = w * 0.58;
    let cy = h * 0.78;
    let rx = (w * 0.24).max(2.0);
    let ry = (h * 0.26).max(2.0);

    let ix0 = ((cx - rx).floor() as i32).max(0);
    let iy0 = ((cy - ry).floor() as i32).max(0);
    let ix1 = ((cx + rx).ceil() as i32).min(canvas.width);
    let iy1 = ((cy + ry).ceil() as i32).min(canvas.height);

    for y in iy0..iy1 {
        let ny = ((y as f32 + 0.5) - cy) / ry;
        let ny2 = ny * ny;
        for x in ix0..ix1 {
            let nx = ((x as f32 + 0.5) - cx) / rx;
            let dist_sq = nx * nx + ny2;
            if dist_sq >= 1.0 {
                continue;
            }
            let dist = dist_sq.sqrt();
            let falloff = (1.0 - dist) * (1.0 - dist);
            let cov = falloff * peak_a;
            if cov > 0.002 {
                let col = [
                    255,
                    lerp_u8(152, 226, falloff),
                    lerp_u8(36, 118, falloff * falloff),
                    255,
                ];
                canvas.blend_pixel(x, y, col, cov);
            }
        }
    }
}

/// Screen-space gunfire ballistics FX: 8-point star muzzle flash, bullet and
/// buckshot tracers, tumbling ejected brass casings / crimson shotgun hulls,
/// and glowing impact sparks.
fn draw_ballistics_fx(canvas: &mut Canvas<'_>, layout: &HudLayout, telemetry: &LiveHudTelemetry) {
    if canvas.width <= 0
        || canvas.height <= 0
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.in_car
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
    {
        return;
    }

    let fx = &telemetry.ballistics_fx;
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = if layout.scale.is_finite() {
        layout.scale.clamp(0.14, 3.0)
    } else {
        1.0
    };

    // 1. Player bullet & buckshot tracers (warm white-gold AA streaks;
    // incoming enemy tracers are rendered in hot crimson-orange by `draw_explosions_and_fire_fx`).
    for tracer in &fx.tracers {
        if tracer.is_enemy {
            continue;
        }
        if !tracer.start_x.is_finite()
            || !tracer.start_y.is_finite()
            || !tracer.end_x.is_finite()
            || !tracer.end_y.is_finite()
        {
            continue;
        }
        if !(-2.0..=3.0).contains(&tracer.start_x)
            || !(-2.0..=3.0).contains(&tracer.start_y)
            || !(-2.0..=3.0).contains(&tracer.end_x)
            || !(-2.0..=3.0).contains(&tracer.end_y)
        {
            continue;
        }
        let alpha = sanitize_unit(tracer.alpha());
        if alpha <= 0.01 {
            continue;
        }
        let p0 = [tracer.start_x * w, tracer.start_y * h];
        let p1 = [tracer.end_x * w, tracer.end_y * h];
        let core_a = (240.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let glow_a = (105.0 * alpha).round().clamp(1.0, 220.0) as u8;
        let (r0, r1) = if tracer.is_pellet {
            ((1.15 * sc).max(0.45), (0.55 * sc).max(0.30))
        } else {
            ((1.55 * sc).max(0.55), (0.75 * sc).max(0.35))
        };
        canvas.draw_tapered_segment_aa(p0, p1, r0 * 1.9, r1 * 1.7, [255, 198, 92, glow_a], None);
        canvas.draw_tapered_segment_aa(p0, p1, r0, r1, [255, 242, 185, core_a], None);
    }

    // 2. 8-point Star Muzzle Flash (4 primary cardinal + 4 secondary diagonal rays).
    let star_alpha = sanitize_unit(fx.muzzle_star_alpha());
    if star_alpha > 0.01 {
        let cx = 0.54 * w;
        let cy = 0.55 * h;
        let raw_scale = if fx.muzzle_star_scale.is_finite() {
            fx.muzzle_star_scale
        } else {
            1.0
        };
        let radius = raw_scale.clamp(0.5, 2.5) * sc * 18.0;
        let halo_a = (112.0 * star_alpha).round().clamp(1.0, 255.0) as u8;
        let outer_a = (225.0 * star_alpha).round().clamp(1.0, 255.0) as u8;
        let core_a = (252.0 * star_alpha).round().clamp(1.0, 255.0) as u8;

        canvas.fill_circle_aa(cx, cy, (radius * 0.55).max(0.8), [255, 152, 36, halo_a]);

        // 4 primary cardinal rays (0, 90, 180, 270 deg).
        let primary_base_r = (radius * 0.19).max(0.6);
        let primary_tip_r = (0.45 * sc).max(0.25);
        for (dx, dy) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let tip = [cx + dx * radius, cy + dy * radius];
            let inner_tip = [cx + dx * (radius * 0.84), cy + dy * (radius * 0.84)];
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                tip,
                primary_base_r * 1.25,
                primary_tip_r,
                [255, 174, 48, outer_a],
                None,
            );
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                inner_tip,
                primary_base_r * 0.72,
                primary_tip_r * 0.7,
                [255, 248, 214, core_a],
                None,
            );
        }

        // 4 secondary diagonal rays (45, 135, 225, 315 deg).
        let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let diag_len = radius * 0.72;
        let diag_base_r = (radius * 0.14).max(0.5);
        let diag_tip_r = (0.38 * sc).max(0.20);
        for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let dx = sx * inv_sqrt2;
            let dy = sy * inv_sqrt2;
            let tip = [cx + dx * diag_len, cy + dy * diag_len];
            let inner_tip = [cx + dx * (diag_len * 0.82), cy + dy * (diag_len * 0.82)];
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                tip,
                diag_base_r * 1.2,
                diag_tip_r,
                [255, 166, 44, outer_a],
                None,
            );
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                inner_tip,
                diag_base_r * 0.68,
                diag_tip_r * 0.65,
                [255, 244, 198, core_a],
                None,
            );
        }

        canvas.fill_circle_aa(cx, cy, (radius * 0.25).max(0.6), [255, 253, 236, core_a]);
    }

    // 3. Ejected brass shell casings & crimson 12-gauge shotgun hulls.
    for casing in &fx.casings {
        if !casing.x_norm.is_finite()
            || !casing.y_norm.is_finite()
            || !casing.vx_norm.is_finite()
            || !casing.vy_norm.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&casing.x_norm) || !(-0.5..=1.5).contains(&casing.y_norm) {
            continue;
        }
        let alpha = sanitize_unit(casing.alpha());
        if alpha <= 0.01 {
            continue;
        }
        let cx = casing.x_norm * w;
        let cy = casing.y_norm * h;
        let spin_rate = if casing.is_shotgun_hull {
            0.013_f32
        } else {
            0.022_f32
        };
        let vel_angle = casing.vy_norm.atan2(casing.vx_norm);
        let angle = if vel_angle.is_finite() {
            (casing.age_ms as f32) * spin_rate + vel_angle
        } else {
            (casing.age_ms as f32) * spin_rate
        };
        let (sin_a, cos_a) = angle.sin_cos();
        let body_a = (245.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let outline_a = (195.0 * alpha).round().clamp(1.0, 220.0) as u8;
        let glint_a = (165.0 * alpha).round().clamp(1.0, 230.0) as u8;

        if casing.is_shotgun_hull {
            let half_len = (4.6 * sc).max(1.2);
            let rad = (2.1 * sc).max(0.65);
            let p_back = [cx - cos_a * half_len, cy - sin_a * half_len];
            let p_front = [cx + cos_a * half_len, cy + sin_a * half_len];
            let p_mid = [
                cx - cos_a * (half_len * 0.28),
                cy - sin_a * (half_len * 0.28),
            ];
            canvas.draw_tapered_segment_aa(
                p_back,
                p_front,
                rad + 0.65,
                rad + 0.65,
                [22, 14, 10, outline_a],
                None,
            );
            // Crimson plastic hull body.
            canvas.draw_tapered_segment_aa(p_mid, p_front, rad, rad, [198, 44, 34, body_a], None);
            // Gleaming brass head/base.
            canvas.draw_tapered_segment_aa(p_back, p_mid, rad, rad, [236, 198, 88, body_a], None);
            canvas.draw_tapered_segment_aa(
                p_back,
                p_mid,
                rad * 0.42,
                rad * 0.42,
                [255, 236, 160, glint_a],
                None,
            );
        } else {
            let half_len = (3.4 * sc).max(1.0);
            let rad = (1.55 * sc).max(0.55);
            let p0 = [cx - cos_a * half_len, cy - sin_a * half_len];
            let p1 = [cx + cos_a * half_len, cy + sin_a * half_len];
            canvas.draw_tapered_segment_aa(
                p0,
                p1,
                rad + 0.6,
                rad + 0.6,
                [24, 18, 10, outline_a],
                None,
            );
            canvas.draw_tapered_segment_aa(p0, p1, rad, rad, [236, 198, 88, body_a], None);
            canvas.draw_tapered_segment_aa(
                p0,
                p1,
                rad * 0.45,
                rad * 0.45,
                [255, 236, 160, glint_a],
                None,
            );
        }
    }

    // 4. Glowing orange-gold impact sparks.
    for spark in &fx.sparks {
        if !spark.x_norm.is_finite()
            || !spark.y_norm.is_finite()
            || !spark.vx_norm.is_finite()
            || !spark.vy_norm.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&spark.x_norm) || !(-0.5..=1.5).contains(&spark.y_norm) {
            continue;
        }
        let alpha = sanitize_unit(spark.alpha());
        if alpha <= 0.01 {
            continue;
        }
        let cx = spark.x_norm * w;
        let cy = spark.y_norm * h;
        let max_tail = (14.0 * sc).max(2.0);
        let tail_dx = (-spark.vx_norm * 0.022 * w).clamp(-max_tail, max_tail);
        let tail_dy = (-spark.vy_norm * 0.022 * h).clamp(-max_tail, max_tail);
        let streak_a = (220.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let core_a = (250.0 * alpha).round().clamp(1.0, 255.0) as u8;
        canvas.draw_tapered_segment_aa(
            [cx, cy],
            [cx + tail_dx, cy + tail_dy],
            (1.4 * sc).max(0.5),
            (0.4 * sc).max(0.25),
            [255, 168, 42, streak_a],
            None,
        );
        canvas.fill_circle_aa(cx, cy, (1.8 * sc).max(0.6), [255, 232, 138, core_a]);
    }
}

/// Screen-projected combat pyrotechnics & incoming fire FX:
/// 1. Blazing Molotov fire pools (layered flickering gold/orange/crimson flame tongues
///    + rising dark charcoal smoke wisps).
/// 2. Expanding `NewExplosion` fireballs (blinding white-gold core -> fiery orange ring
///    -> dark billowing blast smoke halo).
/// 3. Flying Molotov bottles (amber glass silhouette + glowing burning rag tip) & dark
///    olive Frag Grenades.
/// 4. Incoming enemy tracers rendered in hot crimson-orange (distinct from Tommy's bright
///    golden tracers).
fn draw_explosions_and_fire_fx(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) {
    if canvas.width <= 0
        || canvas.height <= 0
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
    {
        return;
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let min_dim = w.min(h);
    let sc = if layout.scale.is_finite() {
        layout.scale.clamp(0.14, 3.0)
    } else {
        1.0
    };

    // 1. Blazing Molotov fire pools (rising dark charcoal smoke + flickering gold/orange/crimson flames).
    for zone in &telemetry.fire_zones {
        if !zone.screen_x_norm.is_finite()
            || !zone.screen_y_norm.is_finite()
            || !zone.radius_norm.is_finite()
            || !zone.intensity.is_finite()
            || !zone.phase.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&zone.screen_x_norm)
            || !(-0.5..=1.5).contains(&zone.screen_y_norm)
            || zone.radius_norm <= 0.001
        {
            continue;
        }
        let intensity = zone.intensity.clamp(0.0, 1.0);
        if intensity <= 0.01 {
            continue;
        }

        let cx = zone.screen_x_norm * w;
        let cy = zone.screen_y_norm * h;
        let max_pool_r = (min_dim * 0.55).max(0.5);
        let radius_px = (zone.radius_norm.clamp(0.002, 0.55) * min_dim).clamp(0.5, max_pool_r);
        let phase = zone.phase.rem_euclid(TAU * 64.0);

        // Rising dark charcoal smoke wisps above the burning pool.
        let max_smoke_r = (min_dim * 0.30).max(0.5);
        for i in 0..5usize {
            let p = ((phase * 0.18 + (i as f32) * 0.20).fract()).clamp(0.0, 1.0);
            let env = (p * 3.5).min(1.0) * (1.0 - p).powf(0.85);
            let smoke_a = intensity * env * 0.58;
            if smoke_a <= 0.01 {
                continue;
            }
            let spread = ((i as f32) - 2.0) * 0.24 * radius_px;
            let sway = (phase * 1.7 + (i as f32) * 1.45).sin() * radius_px * 0.16;
            let sx = cx + spread + sway;
            let sy = cy - radius_px * (0.28 + 1.18 * p);
            let sr = (radius_px * (0.22 + 0.34 * p)).clamp(0.5, max_smoke_r);
            let shade = lerp_u8(22, 48, p);
            canvas.fill_soft_disc_aa(
                sx,
                sy,
                sr,
                sr * 0.86,
                [shade, shade.saturating_sub(2), shade.saturating_sub(4), 255],
                smoke_a,
            );
        }

        // Ground molten heat bed (crimson-orange outer glow + hot orange-gold center).
        canvas.fill_soft_disc_aa(
            cx,
            cy,
            radius_px * 1.12,
            (radius_px * 0.46).max(1.2),
            [216, 48, 16, 255],
            intensity * 0.62,
        );
        canvas.fill_soft_disc_aa(
            cx,
            cy,
            radius_px * 0.72,
            (radius_px * 0.30).max(1.0),
            [255, 146, 28, 255],
            intensity * 0.78,
        );

        // 7 layered flickering flame tongues (crimson -> fiery orange -> bright gold core).
        for i in 0..7usize {
            let u = (i as f32 / 6.0) * 2.0 - 1.0;
            let arch = (1.0 - 0.42 * u * u).max(0.35);
            let flicker =
                0.72 + 0.28 * (phase * (3.1 + (i as f32) * 0.62) + (i as f32) * 1.85).sin();
            let sway = (phase * 2.4 + (i as f32) * 2.05).cos() * radius_px * 0.14;
            let bx = cx + u * radius_px * 0.74;
            let by = cy + radius_px * 0.06 * (1.0 - u.abs());
            let fh = radius_px * (0.72 + 0.56 * arch) * flicker * (0.55 + 0.45 * intensity);
            let base_r = (radius_px * 0.20 * arch).max(1.0);
            let tip_r = (radius_px * 0.045).max(0.45);

            let a_crimson = (212.0 * intensity).round().clamp(1.0, 255.0) as u8;
            let a_orange = (232.0 * intensity).round().clamp(1.0, 255.0) as u8;
            let a_gold = (242.0 * intensity).round().clamp(1.0, 255.0) as u8;

            // Outer crimson tongue.
            canvas.draw_tapered_segment_aa(
                [bx, by],
                [bx + sway, by - fh],
                base_r,
                tip_r,
                [226, 36, 18, a_crimson],
                None,
            );
            // Mid fiery orange tongue.
            canvas.draw_tapered_segment_aa(
                [bx, by],
                [bx + sway * 0.75, by - fh * 0.80],
                base_r * 0.74,
                tip_r * 0.8,
                [255, 132, 22, a_orange],
                None,
            );
            // Inner bright gold core tongue.
            canvas.draw_tapered_segment_aa(
                [bx, by],
                [bx + sway * 0.48, by - fh * 0.54],
                base_r * 0.46,
                tip_r * 0.6,
                [255, 232, 98, a_gold],
                None,
            );
        }
    }

    // 2. Expanding `NewExplosion` fireballs (dark smoke halo -> fiery orange ring -> white-gold core).
    for exp in &telemetry.explosions {
        if !exp.screen_x_norm.is_finite()
            || !exp.screen_y_norm.is_finite()
            || !exp.radius_norm.is_finite()
            || !exp.progress.is_finite()
        {
            continue;
        }
        if !(-0.5..=1.5).contains(&exp.screen_x_norm)
            || !(-0.5..=1.5).contains(&exp.screen_y_norm)
            || exp.radius_norm <= 0.001
            || exp.progress < 0.0
            || exp.progress >= 1.0
        {
            continue;
        }

        let p = exp.progress.clamp(0.0, 1.0);
        let cx = exp.screen_x_norm * w;
        let cy = exp.screen_y_norm * h;
        let max_exp_r = (min_dim * 0.70).max(0.5);
        let max_r = (exp.radius_norm.clamp(0.004, 0.70) * min_dim).clamp(0.5, max_exp_r);
        let expand = 0.28 + 0.72 * (1.0 - (1.0 - p) * (1.0 - p));
        let cur_r = (max_r * expand).max(2.0);

        // Outermost dark billowing blast smoke halo + 8 perimeter smoke billows.
        let smoke_a = ((0.42 + 0.58 * p) * (1.0 - p * 0.82)).clamp(0.0, 1.0) * 0.78;
        if smoke_a > 0.01 {
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 1.18,
                cur_r * 1.18,
                [28, 24, 22, 255],
                smoke_a * 0.75,
            );
            for i in 0..8usize {
                let ang = (i as f32) * (TAU / 8.0) + p * 0.55;
                let (sa, ca) = ang.sin_cos();
                let dist = cur_r * (0.68 + 0.14 * ((i % 2) as f32));
                let bx = cx + ca * dist;
                let by = cy + sa * dist - cur_r * 0.12 * p;
                let br = (cur_r * 0.38).max(1.5);
                let shade = if i % 2 == 0 { 26 } else { 42 };
                canvas.fill_soft_disc_aa(
                    bx,
                    by,
                    br,
                    br,
                    [shade, shade.saturating_sub(2), shade.saturating_sub(4), 255],
                    smoke_a * 0.72,
                );
            }
        }

        // Fiery orange-crimson blast body & expanding shockwave ring.
        let fire_a = ((1.0 - p / 0.86).clamp(0.0, 1.0)).powf(0.72);
        if fire_a > 0.01 {
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 0.88,
                cur_r * 0.88,
                [232, 54, 18, 255],
                fire_a * 0.82,
            );
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 0.70,
                cur_r * 0.70,
                [255, 134, 26, 255],
                fire_a * 0.90,
            );
            let ring_a = (232.0 * fire_a).round().clamp(1.0, 255.0) as u8;
            let ring_in = (cur_r * 0.66).max(0.5);
            let ring_out = (cur_r * 0.86).max(ring_in + 1.0);
            canvas.stroke_ring_aa(cx, cy, ring_in, ring_out, [255, 128, 24, ring_a]);
        }

        // Blinding white-gold blast core & outward incandescent sparks.
        let core_a = ((1.0 - p / 0.65).clamp(0.0, 1.0)).powf(0.58);
        if core_a > 0.01 {
            canvas.fill_soft_disc_aa(
                cx,
                cy,
                cur_r * 0.50,
                cur_r * 0.50,
                [255, 224, 102, 255],
                core_a * 0.95,
            );
            let core_u8 = (252.0 * core_a).round().clamp(1.0, 255.0) as u8;
            canvas.fill_circle_aa(cx, cy, (cur_r * 0.26).max(1.0), [255, 252, 224, core_u8]);

            let spark_a = (225.0 * core_a).round().clamp(1.0, 255.0) as u8;
            for i in 0..6usize {
                let ang = (i as f32) * (TAU / 6.0) + 0.35;
                let (sa, ca) = ang.sin_cos();
                let r0 = cur_r * 0.28;
                let r1 = cur_r * (0.78 + 0.25 * p);
                canvas.draw_tapered_segment_aa(
                    [cx + ca * r0, cy + sa * r0],
                    [cx + ca * r1, cy + sa * r1],
                    (1.6 * sc).max(0.6),
                    (0.45 * sc).max(0.25),
                    [255, 232, 132, spark_a],
                    None,
                );
            }
        }
    }

    // 3. Flying Molotov bottles (amber glass + glowing burning rag tip) & dark olive Frag Grenades.
    for proj in &telemetry.thrown_projectiles {
        if !proj.screen_x_norm.is_finite()
            || !proj.screen_y_norm.is_finite()
            || !proj.scale.is_finite()
            || !proj.spin_rad.is_finite()
        {
            continue;
        }
        if !(-0.25..=1.25).contains(&proj.screen_x_norm)
            || !(-0.25..=1.25).contains(&proj.screen_y_norm)
            || proj.scale <= 0.01
        {
            continue;
        }

        let cx = proj.screen_x_norm * w;
        let cy = proj.screen_y_norm * h;
        let s = (proj.scale.clamp(0.15, 3.0) * sc).max(0.28);
        let (sin_a, cos_a) = proj.spin_rad.rem_euclid(TAU).sin_cos();
        let ux = cos_a;
        let uy = sin_a;
        let px = -sin_a;
        let py = cos_a;

        if proj.is_molotov {
            let base = [cx - ux * 6.5 * s, cy - uy * 6.5 * s];
            let shoulder = [cx + ux * 2.5 * s, cy + uy * 2.5 * s];
            let mouth = [cx + ux * 7.6 * s, cy + uy * 7.6 * s];
            let rag_wave = (proj.spin_rad * 2.0).sin() * 2.2 * s;
            let flame_tip = [
                cx + ux * 11.8 * s + px * rag_wave,
                cy + uy * 11.8 * s + py * rag_wave,
            ];

            // Dark bottle outline.
            canvas.draw_tapered_segment_aa(
                base,
                shoulder,
                4.3 * s,
                4.0 * s,
                [22, 14, 8, 230],
                None,
            );
            canvas.draw_tapered_segment_aa(
                shoulder,
                mouth,
                2.5 * s,
                2.1 * s,
                [22, 14, 8, 230],
                None,
            );

            // Amber glass bottle silhouette + specular glass highlight.
            canvas.draw_tapered_segment_aa(
                base,
                shoulder,
                3.3 * s,
                3.0 * s,
                [182, 98, 24, 248],
                None,
            );
            canvas.draw_tapered_segment_aa(
                shoulder,
                mouth,
                1.7 * s,
                1.4 * s,
                [158, 82, 20, 246],
                None,
            );
            let glint_p0 = [base[0] + px * 1.1 * s, base[1] + py * 1.1 * s];
            let glint_p1 = [shoulder[0] + px * 1.0 * s, shoulder[1] + py * 1.0 * s];
            canvas.draw_tapered_segment_aa(
                glint_p0,
                glint_p1,
                0.85 * s,
                0.65 * s,
                [242, 184, 82, 210],
                None,
            );

            // Burning cloth rag + glowing fire tip.
            canvas.draw_tapered_segment_aa(
                mouth,
                flame_tip,
                1.2 * s,
                0.8 * s,
                [220, 202, 170, 235],
                None,
            );
            canvas.fill_soft_disc_aa(
                flame_tip[0],
                flame_tip[1],
                7.0 * s,
                7.0 * s,
                [255, 86, 18, 255],
                0.58,
            );
            canvas.fill_circle_aa(
                flame_tip[0],
                flame_tip[1],
                (3.4 * s).max(1.0),
                [255, 148, 24, 238],
            );
            canvas.fill_circle_aa(
                flame_tip[0],
                flame_tip[1],
                (1.8 * s).max(0.6),
                [255, 246, 178, 252],
            );
        } else {
            // Dark olive-drab segmented Frag Grenade + steel spoon & brass pull-ring.
            let bot = [cx - ux * 2.2 * s, cy - uy * 2.2 * s];
            let top = [cx + ux * 2.2 * s, cy + uy * 2.2 * s];
            let fuse = [cx + ux * 6.2 * s, cy + uy * 6.2 * s];
            let spoon = [
                cx + ux * 4.2 * s + px * 3.8 * s,
                cy + uy * 4.2 * s + py * 3.8 * s,
            ];
            let ring_c = [
                cx + ux * 6.8 * s - px * 2.6 * s,
                cy + uy * 6.8 * s - py * 2.6 * s,
            ];

            // Dark contrast outline + olive body.
            canvas.draw_tapered_segment_aa(bot, top, 5.5 * s, 5.5 * s, [14, 18, 10, 238], None);
            canvas.draw_tapered_segment_aa(bot, top, 4.4 * s, 4.4 * s, [76, 92, 48, 248], None);
            // Segmented pineapple-grenade olive highlights.
            let h0 = [cx - px * 2.6 * s, cy - py * 2.6 * s];
            let h1 = [cx + px * 2.6 * s, cy + py * 2.6 * s];
            canvas.draw_tapered_segment_aa(h0, h1, 0.7 * s, 0.7 * s, [114, 132, 74, 190], None);
            canvas.draw_tapered_segment_aa(bot, top, 0.85 * s, 0.85 * s, [114, 132, 74, 180], None);
            // Steel fuse neck & lever spoon.
            canvas.draw_tapered_segment_aa(top, fuse, 1.9 * s, 1.5 * s, [138, 144, 136, 245], None);
            canvas.draw_tapered_segment_aa(
                fuse,
                spoon,
                1.1 * s,
                0.85 * s,
                [156, 162, 152, 240],
                None,
            );
            // Brass safety pin ring.
            canvas.stroke_ring_aa(
                ring_c[0],
                ring_c[1],
                (0.9 * s).max(0.4),
                (1.9 * s).max(0.9),
                [218, 188, 92, 240],
            );
        }
    }

    // 4. Incoming enemy tracers rendered in hot crimson-orange (vs Tommy's warm white-gold).
    for tracer in &telemetry.ballistics_fx.tracers {
        if !tracer.is_enemy {
            continue;
        }
        if !tracer.start_x.is_finite()
            || !tracer.start_y.is_finite()
            || !tracer.end_x.is_finite()
            || !tracer.end_y.is_finite()
        {
            continue;
        }
        if !(-2.0..=3.0).contains(&tracer.start_x)
            || !(-2.0..=3.0).contains(&tracer.start_y)
            || !(-2.0..=3.0).contains(&tracer.end_x)
            || !(-2.0..=3.0).contains(&tracer.end_y)
        {
            continue;
        }
        let alpha = sanitize_unit(tracer.alpha());
        if alpha <= 0.01 {
            continue;
        }

        let p0 = [tracer.start_x * w, tracer.start_y * h];
        let p1 = [tracer.end_x * w, tracer.end_y * h];
        let glow_a = (135.0 * alpha).round().clamp(1.0, 235.0) as u8;
        let core_a = (248.0 * alpha).round().clamp(1.0, 255.0) as u8;
        let r0 = (1.65 * sc).max(0.6);
        let r1 = (0.85 * sc).max(0.4);

        canvas.draw_tapered_segment_aa(p0, p1, r0 * 2.1, r1 * 1.9, [232, 34, 18, glow_a], None);
        canvas.draw_tapered_segment_aa(p0, p1, r0, r1, [255, 92, 32, core_a], None);
        canvas.fill_circle_aa(p1[0], p1[1], (r0 * 1.15).max(0.7), [255, 162, 78, core_a]);
    }
}

/// Authentic Mafia 1 (`C_human.cpp:3897`) arterial crimson blood droplets splashed
/// around the viewport perimeter when Tommy takes damage, keeping the aiming center clear.
fn draw_blood_splash(canvas: &mut Canvas<'_>, layout: &HudLayout, telemetry: &LiveHudTelemetry) {
    let alpha_in = sanitize_finite(telemetry.blood_splash_alpha).clamp(0.0, 1.0);
    if alpha_in <= 0.01
        || canvas.width <= 0
        || canvas.height <= 0
        || telemetry.full_map_open
        || telemetry.cutscene_letterbox
        || telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
    {
        return;
    }

    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let min_dim = w.min(h);
    let _sc = layout.scale;

    // Deterministic perimeter blood droplets: (x_norm, y_norm, radius_frac, drip_len_frac).
    const DROPLETS: [(f32, f32, f32, f32); 18] = [
        (0.055, 0.120, 0.022, 0.036),
        (0.095, 0.245, 0.013, 0.018),
        (0.042, 0.440, 0.025, 0.042),
        (0.078, 0.675, 0.018, 0.028),
        (0.115, 0.865, 0.021, 0.024),
        (0.245, 0.055, 0.019, 0.032),
        (0.410, 0.042, 0.014, 0.020),
        (0.625, 0.052, 0.020, 0.034),
        (0.790, 0.075, 0.016, 0.024),
        (0.935, 0.135, 0.024, 0.040),
        (0.905, 0.290, 0.015, 0.022),
        (0.952, 0.485, 0.026, 0.044),
        (0.918, 0.690, 0.019, 0.030),
        (0.875, 0.870, 0.022, 0.026),
        (0.715, 0.935, 0.017, 0.018),
        (0.545, 0.948, 0.015, 0.016),
        (0.350, 0.932, 0.019, 0.020),
        (0.175, 0.092, 0.011, 0.014),
    ];

    let drip_progress = (1.0 - alpha_in * 0.65).clamp(0.15, 1.0);
    let rim_a = (210.0 * alpha_in).round().clamp(1.0, 230.0) as u8;
    let body_a = (232.0 * alpha_in).round().clamp(1.0, 245.0) as u8;
    let spec_a = (135.0 * alpha_in).round().clamp(1.0, 185.0) as u8;

    for (idx, &(nx, ny, r_frac, drip_frac)) in DROPLETS.iter().enumerate() {
        let cx = nx * w;
        let cy = ny * h;
        let r = (r_frac * min_dim).clamp(0.9, 28.0);
        let drip = drip_frac * min_dim * drip_progress;

        // Subtle gravity drip streak trailing below larger crimson droplets.
        if drip >= 1.5 {
            canvas.draw_tapered_segment_aa(
                [cx, cy],
                [cx, cy + drip],
                (r * 0.44).max(0.5),
                (r * 0.14).max(0.3),
                [124, 10, 12, rim_a],
                None,
            );
        }

        // Clotted dark arterial rim + rich Mafia 1 crimson droplet body + glossy specular glint.
        canvas.fill_circle_aa(cx, cy, r * 1.12, [96, 8, 10, rim_a]);
        canvas.fill_circle_aa(cx, cy, r, [172, 14, 16, body_a]);
        if r >= 2.2 {
            canvas.fill_circle_aa(
                cx - r * 0.28,
                cy - r * 0.28,
                (r * 0.28).max(0.5),
                [232, 74, 68, spec_a],
            );
            // Satellite micro-droplet beside alternating splatters.
            let side = if idx % 2 == 0 { 1.0 } else { -1.0 };
            canvas.fill_circle_aa(
                cx + side * r * 1.55,
                cy - r * 0.45,
                (r * 0.34).max(0.6),
                [154, 12, 14, body_a],
            );
        }
    }
}

/// Subtle crimson border vignette around the screen edges on player damage.
fn draw_damage_flash(canvas: &mut Canvas<'_>, telemetry: &LiveHudTelemetry) {
    let alpha_in = sanitize_finite(telemetry.damage_flash_alpha);
    if alpha_in <= 0.01 || canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let peak_a = alpha_in.clamp(0.0, 1.0) * 0.55;
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let edge_x = (w * 0.14).max(2.0);
    let edge_y = (h * 0.14).max(2.0);

    let inner_x0 = (edge_x.ceil() as i32).min(canvas.width);
    let inner_x1 = ((w - edge_x).floor() as i32).max(0);
    let inner_y0 = (edge_y.ceil() as i32).min(canvas.height);
    let inner_y1 = ((h - edge_y).floor() as i32).max(0);
    let crimson = [198, 22, 20, 255];

    for y in 0..canvas.height {
        let py = y as f32 + 0.5;
        let dy = py.min(h - py);
        let ty = (1.0 - dy / edge_y).clamp(0.0, 1.0);
        let in_mid_y = y >= inner_y0 && y < inner_y1;

        for x in 0..canvas.width {
            if in_mid_y && x >= inner_x0 && x < inner_x1 {
                continue;
            }
            let px = x as f32 + 0.5;
            let dx = px.min(w - px);
            let tx = (1.0 - dx / edge_x).clamp(0.0, 1.0);
            let edge_t = 1.0 - (1.0 - tx) * (1.0 - ty);
            let cov = edge_t * edge_t * peak_a;
            if cov > 0.002 {
                canvas.blend_pixel(x, y, crimson, cov);
            }
        }
    }
}

/// Dramatic 1930s Mafia dark-vignette `"KONEC HRY"` Game Over or `"ZATČEN"` Busted banner.
fn draw_game_over_banner(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let busted = telemetry.busted;
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let sc = layout.scale;

    // Dramatic dark-crimson (or police navy-crimson when busted) translucent scrim.
    let scrim_col = if busted {
        [8, 10, 22, 168]
    } else {
        [10, 5, 5, 162]
    };
    canvas.fill_rect(0.0, 0.0, w, h, scrim_col);

    // GM_GameFailed expands and re-centers its panel around the text
    // resolved from the mission. mafia-re 2a0d9f5 game/ui/g_m_func.cpp:1589-1614.
    let panel_width = if telemetry.campaign_failed {
        486.0
    } else {
        380.0
    };
    let banner_w = (panel_width * sc).min((w * 0.86).max(16.0)).max(10.0);
    let detail_font = hud_font(assets);
    let detail_h = (15.0 * sc).clamp(8.5, 28.0);
    let detail_scale = if sc >= 1.15 { 2 } else { 1 };
    let inner_w = (banner_w - 32.0 * sc).max(4.0);
    let mut lines = Vec::new();
    if let Some(reason) = telemetry.mission_failure_text.as_deref() {
        let max_chars = (inner_w / (6 * detail_scale) as f32).floor() as usize;
        for columns in (1..=max_chars).rev() {
            lines = wrap_hud_lines(reason, columns, 4);
            if lines
                .iter()
                .all(|line| measure_hud_text(line, detail_font, detail_h, detail_scale) <= inner_w)
            {
                break;
            }
        }
    }
    let row_height = detail_h + 4.0 * sc;
    let details_h = lines.len() as f32 * row_height;
    let banner_h = (98.0 * sc + details_h).min((h * 0.68).max(12.0)).max(8.0);
    let x = ((w - banner_w) * 0.5).clamp(0.0, (w - banner_w).max(0.0));
    let y = ((h - banner_h) * 0.5).clamp(0.0, (h - banner_h).max(0.0));

    // Drop shadow + deep crimson-mahogany (or police navy) banner body.
    canvas.fill_rect(
        x + 3.0 * sc,
        y + 3.5 * sc,
        banner_w,
        banner_h,
        [0, 0, 0, 175],
    );
    let body_bg = if busted {
        COL_POLICE_NAVY_WANTED_BG
    } else {
        COL_MISSION_BANNER_BG
    };
    canvas.fill_rect(x, y, banner_w, banner_h, body_bg);

    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(x, y, banner_w, banner_h, outer_t, COL_BRASS_OUTER);

    if banner_w > 18.0 && banner_h > 14.0 {
        let inset = outer_t + (2.5 * sc).max(1.0);
        let inner_w = (banner_w - 2.0 * inset).max(1.0);
        let inner_h = (banner_h - 2.0 * inset).max(1.0);
        let inner_bg = if busted {
            [36, 14, 34, 228]
        } else {
            COL_MISSION_BANNER_INNER
        };
        canvas.fill_rect(x + inset, y + inset, inner_w, inner_h, inner_bg);
        canvas.stroke_rect(
            x + inset,
            y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.8),
            COL_BRASS_HIGHLIGHT,
        );
    }

    // Center gold hairline rule separating title and restart hint.
    let rule_y = y + banner_h - (39.0 * sc).min(banner_h * 0.40);
    let title_bottom = (rule_y - details_h).max(y);
    let rule_pad = (22.0 * sc).min(banner_w * 0.20);
    if banner_w > 2.0 * rule_pad + 4.0 {
        canvas.fill_rect(
            x + rule_pad,
            rule_y,
            banner_w - 2.0 * rule_pad,
            (1.2 * sc).max(1.0),
            COL_BRASS_OUTER,
        );
    }

    if sc >= 0.40 {
        let t_font = title_font(assets);
        let h_font = hud_font(assets);
        let title = if busted { "ZATČEN" } else { "KONEC HRY" };
        let subtitle = if telemetry.campaign_failed {
            "[R] OPAKOVAT MISI     [ESC] HLAVNÍ MENU"
        } else {
            "STISKNI R PRO RESTART"
        };

        let title_scale = if canvas.width >= 960 {
            (hud_bitmap_text_scale(canvas.width as u32, sc) + 1).min(6)
        } else if canvas.width >= 520 {
            2
        } else {
            1
        };
        let title_h = (26.0 * sc).clamp(12.0, 78.0);
        let title_w = measure_hud_text(title, t_font, title_h, title_scale);
        let title_x = x + (banner_w - title_w) * 0.5;
        let title_y = if t_font.is_some() {
            y + (title_bottom - y - title_h) * 0.5
        } else {
            y + (title_bottom - y - (7 * title_scale) as f32) * 0.5
        };
        canvas.draw_hud_text(
            title_x,
            title_y,
            title,
            t_font,
            title_h,
            title_scale,
            COL_BRASS_HIGHLIGHT,
            true,
        );

        for (i, text) in lines.iter().enumerate() {
            let width = measure_hud_text(text, detail_font, detail_h, detail_scale);
            canvas.draw_hud_text(
                x + (banner_w - width) * 0.5,
                title_bottom + i as f32 * row_height,
                text,
                detail_font,
                detail_h,
                detail_scale,
                COL_IVORY_BRIGHT,
                true,
            );
        }
        let sub_h = (12.5 * sc).clamp(8.5, 20.0);
        let sub_w = measure_hud_text(subtitle, h_font, sub_h, 1);
        let sub_x = x + (banner_w - sub_w) * 0.5;
        let sub_y = if h_font.is_some() {
            rule_y + ((y + banner_h) - rule_y - sub_h) * 0.5
        } else {
            rule_y + ((y + banner_h) - rule_y - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            sub_x,
            sub_y,
            subtitle,
            h_font,
            sub_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

#[derive(Clone, Debug)]
struct MissionBannerGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad_y: f32,
    text_scale: i32,
    line_step: i32,
    lines: Vec<String>,
}

fn mission_banner_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<MissionBannerGeometry> {
    let raw = telemetry.mission_banner.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (16.0 * sc).max(4.0);
    let pad_y = (8.0 * sc).max(2.0);

    // Keep within the top-center corridor so we do not collide with the radar or objective card.
    let radar_right = layout.radar_cx + layout.radar_outer_r + (12.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).max(w * 0.44);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_banner_w = corridor_w.min((w - 2.0 * margin).max(16.0));
    let inner_w = (max_banner_w - 2.0 * pad_x).max(8.0);

    let target_scale = hud_bitmap_text_scale(width, sc);
    let single_w_scaled = text_width_px(&cleaned, target_scale) as f32;
    let text_scale = if target_scale > 1 && single_w_scaled <= inner_w {
        target_scale
    } else if width >= 960 && (text_width_px(&cleaned, 2) as f32) <= inner_w {
        2
    } else {
        1
    };
    let char_step = (6 * text_scale) as f32;
    let max_chars = ((inner_w / char_step).floor() as usize).max(6);
    let lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return None;
    }

    let max_line_w = lines
        .iter()
        .map(|l| text_width_px(l, text_scale) as f32)
        .fold(0.0f32, f32::max);
    let min_banner_w = (140.0 * sc).min(max_banner_w);
    let banner_w =
        (max_line_w + 2.0 * pad_x + (16.0 * sc).max(4.0)).clamp(min_banner_w, max_banner_w);

    let line_h = (7 * text_scale) as f32;
    let line_gap = (4.0 * sc).max(2.0);
    let line_step = (line_h + line_gap).round() as i32;
    let text_block_h = if sc >= 0.55 {
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32)
    } else {
        (8.0 * sc).max(4.0)
    };
    let banner_h = (text_block_h + 2.0 * pad_y).min((h * 0.24).max(10.0));

    let x = ((w - banner_w) * 0.5).clamp(0.0, (w - banner_w).max(0.0));
    let base_y =
        if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
            top_bottom + (8.0 * sc).max(2.0)
        } else {
            margin
        };
    let y = base_y.clamp(0.0, (h - banner_h).max(0.0));

    Some(MissionBannerGeometry {
        x,
        y,
        w: banner_w,
        h: banner_h,
        pad_y,
        text_scale,
        line_step,
        lines,
    })
}

fn draw_mission_banner(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        mission_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Soft drop shadow + 1930s crimson-mahogany banner backing.
    canvas.fill_rect(
        geom.x + 2.5 * sc,
        geom.y + 2.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 145],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_MISSION_BANNER_BG);

    // Double antique-gold Art Deco frame.
    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_HIGHLIGHT);
    if geom.w > 14.0 && geom.h > 12.0 {
        let inset = outer_t + (1.8 * sc).max(1.0);
        let inner_w = (geom.w - 2.0 * inset).max(1.0);
        let inner_h = (geom.h - 2.0 * inset).max(1.0);
        canvas.fill_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            COL_MISSION_BANNER_INNER,
        );
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.7),
            COL_BRASS_OUTER,
        );
    }

    // Flanking antique-gold Art Deco diamonds when banner is wide enough.
    if geom.w >= 80.0 * sc && geom.h >= 16.0 * sc {
        let diam_r = (3.2 * sc).max(1.4);
        let cy = geom.y + geom.h * 0.5;
        let left_x = geom.x + (11.0 * sc).max(5.0);
        let right_x = geom.x + geom.w - (11.0 * sc).max(5.0);
        canvas.fill_diamond_clipped_aa(
            left_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            left_x,
            cy,
            diam_r + 2.0,
        );
        canvas.fill_diamond_clipped_aa(
            right_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            right_x,
            cy,
            diam_r + 2.0,
        );
    }

    if sc >= 0.55 {
        let font = title_font(assets);
        let line_h = if geom.text_scale >= 2 {
            (18.0 * sc).clamp(11.0, 72.0)
        } else {
            (13.0 * sc).clamp(9.0, 42.0)
        };
        let step = if font.is_some() {
            line_h.max(geom.line_step as f32)
        } else {
            geom.line_step as f32
        };
        let start_y = geom.y + geom.pad_y;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = measure_hud_text(line, font, line_h, geom.text_scale);
            let tx = geom.x + (geom.w - lw) * 0.5;
            let ty = start_y + (idx as f32) * step;
            canvas.draw_hud_text(
                tx,
                ty,
                line,
                font,
                line_h,
                geom.text_scale,
                COL_IVORY_BRIGHT,
                true,
            );
        }
    }
}

#[derive(Clone, Debug)]
struct ChapterBannerGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pad_y: f32,
    text_scale: i32,
    line_step: i32,
    lines: Vec<String>,
}

fn chapter_banner_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<ChapterBannerGeometry> {
    let raw = telemetry.chapter_banner.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (18.0 * sc).max(4.0);
    let pad_y = (8.0 * sc).max(2.0);

    let radar_right = layout.radar_cx + layout.radar_outer_r + (12.0 * sc).max(2.0);
    let mut corridor_w = (w - 2.0 * radar_right).min(w * 0.46).max(w * 0.36);
    if layout.safe_x > 0.0 && telemetry.objective_text.is_some() {
        let obj_sc = race::scale(w, h);
        let obj_w = (310.0 * obj_sc).min(0.32 * w);
        let obj_left = (w - layout.safe_x - 16.0 * obj_sc - obj_w).max(0.0);
        let obj_corridor = ((obj_left - (8.0 * sc).max(2.0)) * 2.0 - w).max(w * 0.24);
        corridor_w = corridor_w.min(obj_corridor);
    }
    let max_banner_w = corridor_w.min((w - 2.0 * margin).max(16.0));
    let inner_w = (max_banner_w - 2.0 * pad_x).max(8.0);

    let target_scale = hud_bitmap_text_scale(width, sc);
    let single_w_scaled = text_width_px(&cleaned, target_scale) as f32;
    let text_scale = if target_scale > 1 && single_w_scaled <= inner_w {
        target_scale
    } else if width >= 960 && (text_width_px(&cleaned, 2) as f32) <= inner_w {
        2
    } else {
        1
    };
    let char_step = (6 * text_scale) as f32;
    let max_chars = ((inner_w / char_step).floor() as usize).max(6);
    let lines = wrap_hud_lines(&cleaned, max_chars, 2);
    if lines.is_empty() {
        return None;
    }

    let max_line_w = lines
        .iter()
        .map(|l| text_width_px(l, text_scale) as f32)
        .fold(0.0f32, f32::max);
    let min_banner_w = (160.0 * sc).min(max_banner_w);
    let banner_w =
        (max_line_w + 2.0 * pad_x + (18.0 * sc).max(4.0)).clamp(min_banner_w, max_banner_w);

    let line_h = (7 * text_scale) as f32;
    let line_gap = (4.0 * sc).max(2.0);
    let line_step = (line_h + line_gap).round() as i32;
    let text_block_h = if sc >= 0.55 {
        line_h * (lines.len() as f32) + line_gap * (lines.len().saturating_sub(1) as f32)
    } else {
        (8.0 * sc).max(4.0)
    };
    let banner_h = (text_block_h + 2.0 * pad_y).min((h * 0.24).max(10.0));

    let x = ((w - banner_w) * 0.5).clamp(0.0, (w - banner_w).max(0.0));
    let base_y = if let Some(mb) = mission_banner_geometry(width, height, layout, telemetry) {
        mb.y + mb.h + (8.0 * sc).max(2.0)
    } else if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
        top_bottom + (8.0 * sc).max(2.0)
    } else {
        margin + (4.0 * sc).max(1.0)
    };
    let y = base_y.clamp(0.0, (h - banner_h).max(0.0));

    Some(ChapterBannerGeometry {
        x,
        y,
        w: banner_w,
        h: banner_h,
        pad_y,
        text_scale,
        line_step,
        lines,
    })
}

/// Prestigious 1930s Mafia chapter title / chapter-complete banner plate.
fn draw_chapter_banner(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        chapter_banner_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.5 * sc,
        geom.y + 3.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 152],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_CHAPTER_BANNER_BG);

    let outer_t = (2.0 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_HIGHLIGHT);
    if geom.w > 14.0 && geom.h > 12.0 {
        let inset = outer_t + (2.0 * sc).max(1.0);
        let inner_w = (geom.w - 2.0 * inset).max(1.0);
        let inner_h = (geom.h - 2.0 * inset).max(1.0);
        canvas.fill_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            COL_CHAPTER_BANNER_INNER,
        );
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            inner_w,
            inner_h,
            (1.0 * sc).max(0.7),
            COL_BRASS_OUTER,
        );
    }

    // Flanking antique-gold Art Deco diamonds.
    if geom.w >= 84.0 * sc && geom.h >= 16.0 * sc {
        let diam_r = (3.4 * sc).max(1.4);
        let cy = geom.y + geom.h * 0.5;
        let left_x = geom.x + (12.0 * sc).max(5.0);
        let right_x = geom.x + geom.w - (12.0 * sc).max(5.0);
        canvas.fill_diamond_clipped_aa(
            left_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            left_x,
            cy,
            diam_r + 2.0,
        );
        canvas.fill_diamond_clipped_aa(
            right_x,
            cy,
            diam_r,
            COL_BRASS_HIGHLIGHT,
            right_x,
            cy,
            diam_r + 2.0,
        );
    }

    if sc >= 0.55 {
        let font = title_font(assets);
        let line_h = if geom.text_scale >= 2 {
            (17.0 * sc).clamp(11.0, 72.0)
        } else {
            (13.0 * sc).clamp(9.0, 42.0)
        };
        let step = if font.is_some() {
            line_h.max(geom.line_step as f32)
        } else {
            geom.line_step as f32
        };
        let start_y = geom.y + geom.pad_y;
        for (idx, line) in geom.lines.iter().enumerate() {
            let lw = measure_hud_text(line, font, line_h, geom.text_scale);
            let tx = geom.x + (geom.w - lw) * 0.5;
            let ty = start_y + (idx as f32) * step;
            canvas.draw_hud_text(
                tx,
                ty,
                line,
                font,
                line_h,
                geom.text_scale,
                COL_BRASS_HIGHLIGHT,
                true,
            );
        }
    }
}

#[derive(Clone, Debug)]
struct InteractionPromptGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    display: String,
}

fn is_modal_or_map_open(telemetry: &LiveHudTelemetry) -> bool {
    telemetry.pause_menu.is_some()
        || telemetry.options_menu.is_some()
        || telemetry.scene_selector.is_some()
        || telemetry.full_map_open
}

#[derive(Clone, Debug)]
struct LockpickBarGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    track_x: f32,
    track_y: f32,
    track_w: f32,
    track_h: f32,
    progress: f32,
}

fn lockpick_bar_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
) -> Option<LockpickBarGeometry> {
    let raw_progress = telemetry.lockpick_progress?;
    if width == 0
        || height == 0
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }

    let progress = sanitize_unit(raw_progress);
    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (12.0 * sc).max(2.0);
    let avail_w = (w - 2.0 * margin).max(8.0);
    let panel_w = (w * 0.32)
        .clamp((110.0 * sc).min(avail_w), avail_w)
        .max(8.0);
    let panel_h = (42.0 * sc).min((h * 0.18).max(8.0)).max(8.0);
    let x = ((w - panel_w) * 0.5).clamp(0.0, (w - panel_w).max(0.0));

    let gap = (8.0 * sc).max(2.0);
    let mut y = (h * 0.78 - panel_h * 0.5).clamp(0.0, (h - panel_h).max(0.0));
    if let Some(sub) = subtitle_bar_geometry(width, height, layout, telemetry) {
        let max_y = (sub.y - gap - panel_h).max(0.0);
        if y > max_y {
            y = max_y;
        }
    }

    let pad_x = (12.0 * sc).max(2.0).min(panel_w * 0.25);
    let track_x = x + pad_x;
    let track_w = (panel_w - 2.0 * pad_x).max(4.0);
    let track_h = (11.0 * sc).min(panel_h * 0.34).max(2.5);
    let track_y = (y + panel_h - (7.0 * sc).max(2.0) - track_h)
        .clamp(y + 1.0, (y + panel_h - track_h).max(y));

    Some(LockpickBarGeometry {
        x,
        y,
        w: panel_w,
        h: panel_h,
        track_x,
        track_y,
        track_w,
        track_h,
        progress,
    })
}

/// Authentic Mafia 1 `INDF_THIEF` lockpick progress bar centered above the
/// subtitle bar (`y ≈ 78%`, width `32%`) with dark 1930s parchment/charcoal
/// backing, double gold-brass border, smooth crimson-to-amber fill bar, and
/// Czech label `"PÁČENÍ ZÁMKU..."`.
fn draw_lockpick_progress_bar(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) =
        lockpick_bar_geometry(canvas.width as u32, canvas.height as u32, layout, telemetry)
    else {
        return;
    };
    let sc = layout.scale;

    // Soft drop shadow + dark 1930s parchment/charcoal backing.
    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 148],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, [26, 20, 15, 234]);

    // Double gold-brass Art-Deco border.
    let outer_t = (1.8 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, COL_BRASS_HIGHLIGHT);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = outer_t + (1.2 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.9 * sc).max(0.6),
            COL_BRASS_OUTER,
        );
    }

    // Czech label `"PÁČENÍ ZÁMKU..."` centered above the progress bar track.
    if sc >= 0.45 && geom.h >= 18.0 {
        let label = "PÁČENÍ ZÁMKU...";
        let font = hud_font(assets);
        let line_h = (12.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = (geom.x + (geom.w - tw) * 0.5)
            .clamp(geom.x + 2.0, (geom.x + geom.w - 2.0).max(geom.x + 2.0));
        let top_space = (geom.track_y - geom.y).max(line_h);
        let ty = if font.is_some() {
            geom.y + ((top_space - line_h) * 0.5).max(2.0 * sc)
        } else {
            geom.y + ((top_space - 7.0) * 0.5).max(2.0 * sc)
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_IVORY_BRIGHT, true);
    }

    // Recessed progress bar track + crimson-to-amber gradient fill.
    canvas.fill_rect(
        geom.track_x,
        geom.track_y,
        geom.track_w,
        geom.track_h,
        COL_PANEL_RECESS,
    );
    canvas.stroke_rect(
        geom.track_x - 1.0,
        geom.track_y - 1.0,
        geom.track_w + 2.0,
        geom.track_h + 2.0,
        (1.0 * sc).max(0.8),
        COL_BRASS_SHADOW,
    );

    if geom.progress > 0.001 {
        let fill_w = (geom.track_w * geom.progress).clamp(1.0, geom.track_w);
        let cols = (fill_w.ceil() as i32).max(1);
        let inv_track = geom.track_w.max(1.0).recip();
        for c in 0..cols {
            let cx = geom.track_x + c as f32;
            let sw = ((geom.track_x + fill_w) - cx).clamp(0.0, 1.0);
            if sw <= 0.0 {
                break;
            }
            let t = ((c as f32 + 0.5) * inv_track).clamp(0.0, 1.0);
            let col = [
                lerp_u8(186, 238, t),
                lerp_u8(28, 174, t),
                lerp_u8(22, 48, t),
                248,
            ];
            canvas.fill_rect(cx, geom.track_y, sw, geom.track_h, col);
        }
        // Subtle specular amber highlight along the top edge of the fill.
        let hi_h = (2.0 * sc).max(1.0).min(geom.track_h * 0.35);
        canvas.fill_rect(
            geom.track_x,
            geom.track_y,
            fill_w,
            hi_h,
            [255, 224, 152, 92],
        );
    }
}

#[derive(Clone, Copy, Debug)]
struct CrouchBadgeGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn crouch_badge_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<CrouchBadgeGeometry> {
    if !telemetry.crouching
        || telemetry.in_car
        || width == 0
        || height == 0
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let gap = (8.0 * sc).max(2.0);
    let font = hud_font(assets);
    let line_h = (11.5 * sc).clamp(8.5, 42.0);
    let tw = measure_hud_text("KRČENÍ", font, line_h, 1);
    let pad_x = (10.0 * sc).max(2.0);
    let badge_w = (tw + 2.0 * pad_x)
        .max(66.0 * sc)
        .min((w * 0.28).max(12.0))
        .max(8.0);
    let badge_h = (24.0 * sc).min((h * 0.14).max(6.0)).max(6.0);

    let health_right = if assets.and_then(|a| a.int_hud.as_ref()).is_some() {
        let plate_w = (204.0 * sc).min((w * 0.46).max(12.0));
        layout.card_x.clamp(0.0, (w - plate_w).max(0.0)) + plate_w
    } else {
        layout.card_x + layout.card_w
    };
    let x = (health_right + gap).clamp(0.0, (w - badge_w).max(0.0));
    let y = (h - margin - badge_h).clamp(0.0, (h - badge_h).max(0.0));

    Some(CrouchBadgeGeometry {
        x,
        y,
        w: badge_w,
        h: badge_h,
    })
}

/// Clean 1930s `"KRČENÍ"` stance badge rendered next to Tommy's bottom-left
/// health/weapon plate while crouching on foot.
fn draw_crouch_stance_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = crouch_badge_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 1.5 * sc,
        geom.y + 1.5 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 128],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PANEL_BG);

    let border_t = (1.4 * sc).max(1.0);
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, border_t, COL_BRASS_OUTER);
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if sc >= 0.50 {
        let label = "KRČENÍ";
        let font = hud_font(assets);
        let line_h = (11.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_BRASS_HIGHLIGHT, true);
    }
}

#[derive(Clone, Copy, Debug)]
struct TramBadgeGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn tram_badge_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<TramBadgeGeometry> {
    if !telemetry.in_tram
        || width == 0
        || height == 0
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let badge_h = (26.0 * sc).min((h * 0.14).max(6.0)).max(6.0);

    let label = "TRAMVAJ  [E] Vystoupit";
    let font = hud_font(assets);
    let line_h = (12.5 * sc).clamp(8.5, 42.0);
    let tw = measure_hud_text(label, font, line_h, 1);
    let max_w = (w - 2.0 * margin).max(12.0);
    let badge_w = (tw + 2.0 * pad_x + (10.0 * sc).max(2.0))
        .max((150.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - badge_w) * 0.5).clamp(0.0, (w - badge_w).max(0.0));

    let mut y = (18.0 * sc).clamp(0.0, (h - badge_h).max(0.0));
    if let Some(top_bottom) = top_center_status_bottom(width, height, layout, telemetry) {
        let below = top_bottom + (6.0 * sc).max(2.0);
        if below > y {
            y = below.clamp(0.0, (h - badge_h).max(0.0));
        }
    }
    if let Some(banner) = mission_banner_geometry(width, height, layout, telemetry) {
        let below = banner.y + banner.h + (6.0 * sc).max(2.0);
        if below > y {
            y = below.clamp(0.0, (h - badge_h).max(0.0));
        }
    }
    if let Some(chapter) = chapter_banner_geometry(width, height, layout, telemetry) {
        let below = chapter.y + chapter.h + (6.0 * sc).max(2.0);
        if below > y {
            y = below.clamp(0.0, (h - badge_h).max(0.0));
        }
    }

    Some(TramBadgeGeometry {
        x,
        y,
        w: badge_w,
        h: badge_h,
    })
}

/// Clean top-center `"TRAMVAJ  [E] Vystoupit"` indicator displayed while
/// riding a Lost Heaven streetcar.
fn draw_tram_riding_badge(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = tram_badge_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 136],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, [16, 22, 28, 232]);

    let border_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.2 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        canvas.fill_circle_aa(
            geom.x + (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_RADAR_TRAM_STEEL_BLUE,
        );
        canvas.fill_circle_aa(
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_RADAR_TRAM_STEEL_BLUE,
        );
    }

    if sc >= 0.50 {
        let label = "TRAMVAJ  [E] Vystoupit";
        let font = hud_font(assets);
        let line_h = (12.5 * sc).clamp(8.5, 42.0);
        let tw = measure_hud_text(label, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(tx, ty, label, font, line_h, 1, COL_IVORY_BRIGHT, true);
    }
}

fn interaction_prompt_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<InteractionPromptGeometry> {
    if telemetry.lockpick_progress.is_some()
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }
    let raw = telemetry.interaction_prompt.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let gap = (8.0 * sc).max(2.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);
    let max_w = (w * 0.54)
        .min(540.0 * sc)
        .max(16.0)
        .min((w - 2.0 * margin).max(12.0));

    let font = hud_font(assets);
    let line_h = (13.0 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x + (10.0 * sc).max(2.0))
        .max((136.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));

    // Anchor cleanly around y ≈ 83% above the subtitle bar (whether present or absent).
    let target_y = (h * 0.83 - pill_h * 0.5).clamp(0.0, (h - pill_h).max(0.0));
    let y = if let Some(sub) = subtitle_bar_geometry(width, height, layout, telemetry) {
        let mut sub_top = sub.y;
        if font.is_some() {
            let sub_line_h = (20.0 * sc).clamp(11.0, 72.0);
            let sub_gap = (4.0 * sc).max(2.0);
            let total_h = sub_line_h * (sub.lines.len() as f32)
                + sub_gap * (sub.lines.len().saturating_sub(1) as f32);
            let font_top = (h - (20.0 * sc).max(4.0) - total_h).max(0.0);
            sub_top = sub_top.min(font_top);
        }
        (sub_top - gap - pill_h)
            .min(target_y)
            .clamp(0.0, (h - pill_h).max(0.0))
    } else {
        target_y
    };

    Some(InteractionPromptGeometry {
        x,
        y,
        w: pill_w,
        h: pill_h,
        display,
    })
}

/// Contextual interaction prompt pill rendered cleanly above the subtitle bar
/// (e.g. `"[G] Lékárnička (+50 HP)"` or `"[Enter] Další kapitola -> ..."`).
fn draw_interaction_prompt(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = interaction_prompt_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 138],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PROMPT_PILL_BG);

    let border_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    // Subtle flanking gold pips when wide enough.
    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.0 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        canvas.fill_circle_aa(geom.x + (7.5 * sc).max(3.0), cy, pip_r, COL_BRASS_HIGHLIGHT);
        canvas.fill_circle_aa(
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_BRASS_HIGHLIGHT,
        );
    }

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let tw = measure_hud_text(&geom.display, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            tx,
            ty,
            &geom.display,
            font,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

fn city_service_prompt_geometry(
    width: u32,
    height: u32,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) -> Option<InteractionPromptGeometry> {
    if telemetry.lockpick_progress.is_some()
        || telemetry.cutscene_letterbox
        || telemetry.game_over
        || is_modal_or_map_open(telemetry)
    {
        return None;
    }
    let raw = telemetry.city_service_prompt.as_deref()?;
    let cleaned = clean_hud_localized_text(raw);
    if cleaned.is_empty() || width == 0 || height == 0 {
        return None;
    }

    let w = width as f32;
    let h = height as f32;
    let sc = layout.scale;
    let margin = (16.0 * sc).max(2.0);
    let pad_x = (14.0 * sc).max(3.0);
    let gap = (8.0 * sc).max(2.0);
    let pill_h = (26.0 * sc).min((h * 0.16).max(6.0)).max(6.0);
    let max_w = (w * 0.54)
        .min(540.0 * sc)
        .max(16.0)
        .min((w - 2.0 * margin).max(12.0));

    let font = hud_font(assets);
    let line_h = (13.0 * sc).clamp(9.0, 42.0);
    let max_chars = (((max_w - 2.0 * pad_x).max(6.0)) / 6.0).floor() as usize;
    let first_line = cleaned.lines().next().unwrap_or(&cleaned);
    let display = truncate_with_ellipsis(first_line, max_chars.max(6));
    let text_w = measure_hud_text(&display, font, line_h, 1);

    let pill_w = (text_w + 2.0 * pad_x + (10.0 * sc).max(2.0))
        .max((136.0 * sc).min(max_w))
        .min(max_w)
        .max(8.0);
    let x = ((w - pill_w) * 0.5).clamp(0.0, (w - pill_w).max(0.0));

    let y = if let Some(interact) =
        interaction_prompt_geometry(width, height, layout, telemetry, assets)
    {
        (interact.y - gap - pill_h).clamp(0.0, (h - pill_h).max(0.0))
    } else {
        let target_y = (h * 0.83 - pill_h * 0.5).clamp(0.0, (h - pill_h).max(0.0));
        if let Some(sub) = subtitle_bar_geometry(width, height, layout, telemetry) {
            let mut sub_top = sub.y;
            if font.is_some() {
                let sub_line_h = (20.0 * sc).clamp(11.0, 72.0);
                let sub_gap = (4.0 * sc).max(2.0);
                let total_h = sub_line_h * (sub.lines.len() as f32)
                    + sub_gap * (sub.lines.len().saturating_sub(1) as f32);
                let font_top = (h - (20.0 * sc).max(4.0) - total_h).max(0.0);
                sub_top = sub_top.min(font_top);
            }
            (sub_top - gap - pill_h)
                .min(target_y)
                .clamp(0.0, (h - pill_h).max(0.0))
        } else {
            target_y
        }
    };

    Some(InteractionPromptGeometry {
        x,
        y,
        w: pill_w,
        h: pill_h,
        display,
    })
}

/// 1930s Mafia city service interaction pill rendered in the bottom-center
/// prompt slot (just above `interaction_prompt`, or in its slot when absent),
/// for gas stations (`[E] Natankovat plnou nádrž ($25)`), Salieri's garage
/// (`[G] Salieriho garáž`), and Yellow Pete's armory (`[B] Zbrojnice Yellow Pete`).
fn draw_city_service_prompt(
    canvas: &mut Canvas<'_>,
    layout: &HudLayout,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    let Some(geom) = city_service_prompt_geometry(
        canvas.width as u32,
        canvas.height as u32,
        layout,
        telemetry,
        assets,
    ) else {
        return;
    };
    let sc = layout.scale;

    canvas.fill_rect(
        geom.x + 2.0 * sc,
        geom.y + 2.0 * sc,
        geom.w,
        geom.h,
        [0, 0, 0, 142],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PROMPT_PILL_BG);

    let border_t = (1.5 * sc).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        border_t,
        COL_BRASS_HIGHLIGHT,
    );
    if geom.w > 12.0 && geom.h > 10.0 {
        let inset = border_t + (1.0 * sc).max(0.8);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (0.8 * sc).max(0.5),
            COL_BRASS_SHADOW,
        );
    }

    if geom.w >= 54.0 * sc && geom.h >= 12.0 * sc {
        let pip_r = (2.0 * sc).max(0.9);
        let cy = geom.y + geom.h * 0.5;
        canvas.fill_circle_aa(geom.x + (7.5 * sc).max(3.0), cy, pip_r, COL_BRASS_HIGHLIGHT);
        canvas.fill_circle_aa(
            geom.x + geom.w - (7.5 * sc).max(3.0),
            cy,
            pip_r,
            COL_BRASS_HIGHLIGHT,
        );
    }

    if sc >= 0.55 {
        let font = hud_font(assets);
        let line_h = (13.0 * sc).clamp(9.0, 42.0);
        let tw = measure_hud_text(&geom.display, font, line_h, 1);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let ty = if font.is_some() {
            geom.y + (geom.h - line_h) * 0.5
        } else {
            geom.y + (geom.h - 7.0) * 0.5
        };
        canvas.draw_hud_text(
            tx,
            ty,
            &geom.display,
            font,
            line_h,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }
}

const MAX_VISIBLE_MODAL_ITEMS: usize = 10;

#[derive(Clone, Debug)]
struct ModalMenuGeometry {
    scale: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    header_h: f32,
    footer_h: f32,
    list_y: f32,
    row_h: f32,
    pad_x: f32,
    title_scale: i32,
    item_scale: i32,
    selected: usize,
    scroll_start: usize,
    visible_rows: usize,
    total_items: usize,
}

fn truncate_hud_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

fn modal_menu_geometry(
    width: u32,
    height: u32,
    title: &str,
    items: &[String],
    selected_index: usize,
    footer_hint: &str,
) -> ModalMenuGeometry {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let msc = (w / 640.0).min(h / 360.0).clamp(0.25, 1.35);

    let title_scale = if width >= 960 && height >= 540 { 2 } else { 1 };
    let item_scale = if width >= 1100 && height >= 620 && items.len() <= 6 {
        2
    } else {
        1
    };

    let pad_x = (20.0 * msc.clamp(0.6, 1.2)).max(4.0);
    let header_h = (if title_scale >= 2 { 44.0 } else { 26.0 } * msc.clamp(0.75, 1.15))
        .max(14.0)
        .min(h * 0.24);
    let footer_h = (26.0 * msc.clamp(0.75, 1.15)).max(12.0).min(h * 0.18);
    let list_pad_y = (10.0 * msc.clamp(0.6, 1.15)).max(3.0);
    let row_h = (if item_scale >= 2 { 30.0 } else { 20.0 } * msc.clamp(0.75, 1.15)).max(11.0);

    let max_panel_h = (h * 0.88).max(24.0);
    let avail_list_h = (max_panel_h - header_h - footer_h - 2.0 * list_pad_y).max(row_h);
    let max_rows_by_h = (avail_list_h / row_h).floor().max(1.0) as usize;
    let visible_rows = if items.is_empty() {
        0
    } else {
        items.len().min(MAX_VISIBLE_MODAL_ITEMS).min(max_rows_by_h)
    };

    let selected = if items.is_empty() {
        0
    } else {
        selected_index.min(items.len() - 1)
    };
    let scroll_start = if items.len() <= visible_rows || visible_rows == 0 {
        0
    } else {
        let half = visible_rows / 2;
        selected
            .saturating_sub(half)
            .min(items.len().saturating_sub(visible_rows))
    };

    let title_w = text_width_px(title, title_scale) as f32 + (48.0 * msc.clamp(0.6, 1.2));
    let footer_w = text_width_px(footer_hint, 1) as f32;
    let max_item_w = items
        .iter()
        .map(|it| text_width_px(it, item_scale) as f32 + (24.0 * item_scale as f32))
        .fold(0.0f32, f32::max);
    let desired_w = title_w.max(footer_w).max(max_item_w) + 2.0 * pad_x + 18.0;
    let max_panel_w = (w * 0.86).clamp(24.0, 760.0);
    let min_panel_w = (300.0 * msc.clamp(0.75, 1.2)).min(max_panel_w);
    let panel_w = desired_w.clamp(min_panel_w, max_panel_w);

    let list_block_h = if visible_rows == 0 {
        row_h
    } else {
        (visible_rows as f32) * row_h
    };
    let panel_h = (header_h + 2.0 * list_pad_y + list_block_h + footer_h).min(max_panel_h);
    let x = ((w - panel_w) * 0.5).clamp(0.0, (w - panel_w).max(0.0));
    let y = ((h - panel_h) * 0.5).clamp(0.0, (h - panel_h).max(0.0));
    let list_y = y + header_h + list_pad_y;

    ModalMenuGeometry {
        scale: msc,
        x,
        y,
        w: panel_w,
        h: panel_h,
        header_h,
        footer_h,
        list_y,
        row_h,
        pad_x,
        title_scale,
        item_scale,
        selected,
        scroll_start,
        visible_rows,
        total_items: items.len(),
    }
}

fn draw_modal_menu_overlay(
    canvas: &mut Canvas<'_>,
    title: &str,
    items: &[String],
    selected_index: usize,
    footer_hint: &str,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as u32;
    let h = canvas.height as u32;
    let geom = modal_menu_geometry(w, h, title, items, selected_index, footer_hint);
    let msc = geom.scale;
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());
    let has_paper = paper_tex.is_some();

    // 1. Fullscreen semi-transparent dark charcoal backdrop scrim.
    canvas.fill_rect(0.0, 0.0, w as f32, h as f32, COL_MODAL_SCRIM);

    // 2. Centered panel drop shadow + authentic Mafia 1 `papir3.tga` parchment
    //    artwork (when loaded) or dark charcoal Art Deco backing.
    canvas.fill_rect(
        geom.x + 5.0 * msc,
        geom.y + 6.0 * msc,
        geom.w,
        geom.h,
        [0, 0, 0, 170],
    );
    if let Some(paper) = paper_tex {
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, [218, 198, 162, 244]);
        blit_texture_region(
            canvas.rgba,
            w,
            h,
            paper,
            [0, 0, paper.width, paper.height],
            [
                geom.x.round() as i32,
                geom.y.round() as i32,
                geom.w.round().max(1.0) as i32,
                geom.h.round().max(1.0) as i32,
            ],
            false,
            0.96,
        );
        // Subtle warm parchment header wash so the crimson title stands out.
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.header_h, [72, 22, 16, 48]);
    } else {
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_MODAL_BG);
        // 3. Crisp crimson-tinted header bar.
        canvas.fill_rect(geom.x, geom.y, geom.w, geom.header_h, COL_MODAL_HEADER_BG);
    }

    // 4. Double antique-gold / dark-sepia 1930s Art Deco border + corner accents.
    let outer_t = (2.2 * msc.clamp(0.7, 1.2)).max(1.0);
    let outer_border_col = if has_paper {
        [96, 66, 36, 245]
    } else {
        COL_BRASS_HIGHLIGHT
    };
    let inner_border_col = if has_paper {
        [136, 98, 54, 225]
    } else {
        COL_BRASS_OUTER
    };
    canvas.stroke_rect(geom.x, geom.y, geom.w, geom.h, outer_t, outer_border_col);
    if geom.w > 18.0 && geom.h > 18.0 {
        let inset = outer_t + (3.0 * msc.clamp(0.7, 1.2)).max(1.5);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (1.1 * msc.clamp(0.7, 1.2)).max(0.8),
            inner_border_col,
        );
        // Subtle corner squares.
        let cs = (4.5 * msc.clamp(0.7, 1.2)).max(2.0);
        canvas.fill_rect(geom.x + inset, geom.y + inset, cs, cs, outer_border_col);
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + inset,
            cs,
            cs,
            outer_border_col,
        );
        canvas.fill_rect(
            geom.x + inset,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            outer_border_col,
        );
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            outer_border_col,
        );
    }

    // Horizontal rule below header.
    let header_rule_y = geom.y + geom.header_h;
    canvas.fill_rect(
        geom.x + outer_t,
        header_rule_y,
        (geom.w - 2.0 * outer_t).max(1.0),
        (1.4 * msc.clamp(0.7, 1.2)).max(1.0),
        inner_border_col,
    );

    // Horizontal rule above footer.
    let footer_y = geom.y + geom.h - geom.footer_h;
    canvas.fill_rect(
        geom.x + geom.pad_x,
        footer_y,
        (geom.w - 2.0 * geom.pad_x).max(1.0),
        (1.0 * msc.clamp(0.7, 1.2)).max(0.8),
        COL_BRASS_SHADOW,
    );

    let scrollable = geom.total_items > geom.visible_rows && geom.visible_rows > 0;
    let scrollbar_reserve = if scrollable {
        (12.0 * msc).max(6.0)
    } else {
        0.0
    };

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let title_h_px = if geom.title_scale >= 2 {
        (22.0 * msc.clamp(0.75, 1.2)).clamp(14.0, 28.0)
    } else {
        (15.0 * msc.clamp(0.75, 1.2)).clamp(10.0, 20.0)
    };
    let item_h_px = if geom.item_scale >= 2 {
        (18.0 * msc.clamp(0.75, 1.2)).clamp(12.0, 22.0)
    } else {
        (13.5 * msc.clamp(0.75, 1.2)).clamp(9.5, 16.0)
    };
    let footer_h_px = (11.5 * msc.clamp(0.75, 1.15)).clamp(8.5, 14.0);

    // 5. Header title text (+ scroll counter when scrollable).
    if msc >= 0.45 {
        let title_clean = clean_hud_localized_text(title);
        let max_title_chars =
            (((geom.w - 2.0 * geom.pad_x) / (6 * geom.title_scale) as f32).floor() as usize).max(4);
        let title_fit = truncate_hud_text(&title_clean, max_title_chars);
        let tw = measure_hud_text(&title_fit, t_font, title_h_px, geom.title_scale);
        let tx = geom.x + (geom.w - tw) * 0.5;
        let glyph_h = if t_font.is_some() {
            title_h_px
        } else {
            (7 * geom.title_scale) as f32
        };
        let ty = geom.y + (geom.header_h - glyph_h) * 0.5;
        let title_col = if has_paper {
            [128, 18, 14, 255]
        } else {
            COL_BRASS_HIGHLIGHT
        };
        canvas.draw_hud_text(
            tx,
            ty,
            &title_fit,
            t_font,
            title_h_px,
            geom.title_scale,
            title_col,
            !has_paper,
        );

        if scrollable {
            let counter = format!("{}/{}", geom.selected + 1, geom.total_items);
            let cw = measure_hud_text(&counter, m_font, footer_h_px, 1);
            let cx = geom.x + geom.w - geom.pad_x - cw;
            let ch_h = if m_font.is_some() { footer_h_px } else { 7.0 };
            let cy = geom.y + (geom.header_h - ch_h) * 0.5;
            if cx > tx + tw + 6.0 {
                let cnt_col = if has_paper {
                    [72, 48, 28, 255]
                } else {
                    COL_CREAM_MUTED
                };
                canvas.draw_hud_text(
                    cx,
                    cy,
                    &counter,
                    m_font,
                    footer_h_px,
                    1,
                    cnt_col,
                    !has_paper,
                );
            }
        }
    }

    // 6. Menu rows (scrollable window up to 10 visible items).
    let row_x = geom.x + geom.pad_x;
    let row_w = (geom.w - 2.0 * geom.pad_x - scrollbar_reserve).max(8.0);
    let text_inset_x = (10.0 * msc.clamp(0.7, 1.2)).max(4.0);
    let max_row_chars =
        (((row_w - 2.0 * text_inset_x) / (6 * geom.item_scale) as f32).floor() as usize).max(4);

    for vis_idx in 0..geom.visible_rows {
        let item_idx = geom.scroll_start + vis_idx;
        let Some(item_raw) = items.get(item_idx) else {
            break;
        };
        let ry = geom.list_y + (vis_idx as f32) * geom.row_h;
        let is_selected = item_idx == geom.selected;

        if is_selected {
            canvas.fill_rect(
                row_x,
                ry + 1.0,
                row_w,
                (geom.row_h - 2.0).max(2.0),
                COL_MODAL_ACTIVE_ROW,
            );
            canvas.stroke_rect(
                row_x,
                ry + 1.0,
                row_w,
                (geom.row_h - 2.0).max(2.0),
                (1.2 * msc.clamp(0.7, 1.2)).max(1.0),
                COL_BRASS_HIGHLIGHT,
            );
            // Left gold highlight bar.
            canvas.fill_rect(
                row_x + 1.0,
                ry + 2.0,
                (3.5 * msc.clamp(0.7, 1.2)).max(2.0),
                (geom.row_h - 4.0).max(1.0),
                COL_BRASS_HIGHLIGHT,
            );
        } else if vis_idx % 2 == 0 {
            let alt_col = if has_paper {
                [84, 58, 32, 34]
            } else {
                COL_MODAL_ROW_ALT
            };
            canvas.fill_rect(row_x, ry + 1.0, row_w, (geom.row_h - 2.0).max(2.0), alt_col);
        }

        if msc >= 0.45 {
            let item_clean = clean_hud_localized_text(item_raw);
            let label = if is_selected {
                format!("> {item_clean}")
            } else {
                format!("  {item_clean}")
            };
            let fitted = truncate_hud_text(&label, max_row_chars);
            let tx = row_x + text_inset_x;
            let glyph_h = if m_font.is_some() {
                item_h_px
            } else {
                (7 * geom.item_scale) as f32
            };
            let ty = ry + (geom.row_h - glyph_h) * 0.5;
            let color = if is_selected {
                COL_IVORY_BRIGHT
            } else if has_paper {
                [36, 22, 14, 255]
            } else {
                COL_CREAM_MUTED
            };
            canvas.draw_hud_text(
                tx,
                ty,
                &fitted,
                m_font,
                item_h_px,
                geom.item_scale,
                color,
                is_selected || !has_paper,
            );
        }
    }

    // 7. Gold scrollbar indicator when items exceed visible window.
    if scrollable {
        let track_x = row_x + row_w + (4.0 * msc).max(2.0);
        let track_w = (4.5 * msc).max(2.0);
        let track_y = geom.list_y + 2.0;
        let track_h = ((geom.visible_rows as f32) * geom.row_h - 4.0).max(8.0);
        canvas.fill_rect(track_x, track_y, track_w, track_h, COL_PANEL_RECESS);
        canvas.stroke_rect(track_x, track_y, track_w, track_h, 0.8, COL_BRASS_SHADOW);

        let thumb_frac = (geom.visible_rows as f32 / geom.total_items as f32).clamp(0.12, 1.0);
        let thumb_h = (track_h * thumb_frac).max(6.0).min(track_h);
        let max_scroll = geom.total_items.saturating_sub(geom.visible_rows).max(1);
        let scroll_frac = (geom.scroll_start as f32 / max_scroll as f32).clamp(0.0, 1.0);
        let thumb_y = track_y + (track_h - thumb_h) * scroll_frac;
        canvas.fill_rect(track_x, thumb_y, track_w, thumb_h, COL_BRASS_HIGHLIGHT);
    }

    // 8. Centered footer hint.
    if msc >= 0.45 && !footer_hint.trim().is_empty() {
        let footer_clean = clean_hud_localized_text(footer_hint);
        let max_footer_chars = (((geom.w - 2.0 * geom.pad_x) / 6.0).floor() as usize).max(6);
        let footer_fit = truncate_hud_text(&footer_clean, max_footer_chars);
        let fw = measure_hud_text(&footer_fit, m_font, footer_h_px, 1);
        let fx = geom.x + (geom.w - fw) * 0.5;
        let glyph_h = if m_font.is_some() { footer_h_px } else { 7.0 };
        let fy = footer_y + (geom.footer_h - glyph_h) * 0.5;
        let footer_col = if has_paper {
            [68, 44, 24, 255]
        } else {
            COL_CREAM_MUTED
        };
        canvas.draw_hud_text(
            fx,
            fy,
            &footer_fit,
            m_font,
            footer_h_px,
            1,
            footer_col,
            !has_paper,
        );
    }
}

fn draw_pause_menu_overlay(
    canvas: &mut Canvas<'_>,
    pause: &PauseMenuOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    draw_modal_menu_overlay(
        canvas,
        &pause.title,
        &pause.items,
        pause.selected_index,
        &pause.footer_hint,
        assets,
    );
}

fn draw_scene_selector_overlay(
    canvas: &mut Canvas<'_>,
    selector: &SceneSelectorOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    draw_modal_menu_overlay(
        canvas,
        &selector.title,
        &selector.items,
        selector.selected_index,
        &selector.footer_hint,
        assets,
    );
}

#[derive(Clone, Copy, Debug)]
struct CarcyclopediaPlateGeometry {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    header_h: f32,
    footer_h: f32,
    pad_x: f32,
    scale: f32,
}

fn carcyclopedia_plate_geometry(width: u32, height: u32) -> CarcyclopediaPlateGeometry {
    let wf = width.max(1) as f32;
    let hf = height.max(1) as f32;
    let scale = (wf / 1280.0).min(hf / 720.0).clamp(0.2, 3.0);
    let margin_x = (24.0 * scale).min(wf * 0.08).max(0.0);
    let margin_y = (28.0 * scale).min(hf * 0.08).max(0.0);
    let max_w = (wf - 2.0 * margin_x).max(1.0);
    let w = (wf * 0.36).clamp(48.0_f32.min(max_w), max_w);
    let h = (hf - 2.0 * margin_y).clamp(40.0_f32.min(hf), hf);
    let x = (wf - margin_x - w).max(0.0);
    let y = ((hf - h) * 0.5).max(0.0);
    let header_h = (46.0 * scale).min(h * 0.25).max(1.0);
    let footer_h = (36.0 * scale).min(h * 0.20).max(1.0);
    let pad_x = (16.0 * scale).min(w * 0.12).max(1.0);
    CarcyclopediaPlateGeometry {
        x,
        y,
        w,
        h,
        header_h,
        footer_h,
        pad_x,
        scale,
    }
}

/// Render the 1930s parchment Carcyclopedia Info Plate (`autosalon` / `GM_Carcyclopedia`).
fn draw_carcyclopedia_info_plate(
    canvas: &mut Canvas<'_>,
    card: &CarcyclopediaHudCard,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as u32;
    let h = canvas.height as u32;
    let geom = carcyclopedia_plate_geometry(w, h);
    let sc = geom.scale;
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());

    // 1. Subtle bottom-right drop shadow + 1930s parchment sheet (`papir3.tga` when loaded).
    canvas.fill_rect(
        geom.x + (5.0 * sc).max(1.0),
        geom.y + (6.0 * sc).max(1.0),
        geom.w,
        geom.h,
        [0, 0, 0, 155],
    );
    canvas.fill_rect(geom.x, geom.y, geom.w, geom.h, COL_PARCHMENT_BG);
    if let Some(paper) = paper_tex {
        blit_texture_region(
            canvas.rgba,
            w,
            h,
            paper,
            [0, 0, paper.width, paper.height],
            [
                geom.x.round() as i32,
                geom.y.round() as i32,
                geom.w.round().max(1.0) as i32,
                geom.h.round().max(1.0) as i32,
            ],
            false,
            0.94,
        );
    }

    // 2. Crimson/sepia header band ("ENCYKLOPEDIE AUT").
    canvas.fill_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.header_h,
        COL_PARCHMENT_HEADER_BG,
    );

    // 3. Double 1930s Art Deco border + corner accents.
    let outer_t = (2.2 * sc.clamp(0.6, 1.3)).max(1.0);
    canvas.stroke_rect(
        geom.x,
        geom.y,
        geom.w,
        geom.h,
        outer_t,
        COL_PARCHMENT_BORDER_OUTER,
    );
    if geom.w > 18.0 && geom.h > 18.0 {
        let inset = outer_t + (3.0 * sc.clamp(0.6, 1.2)).max(1.5);
        canvas.stroke_rect(
            geom.x + inset,
            geom.y + inset,
            (geom.w - 2.0 * inset).max(1.0),
            (geom.h - 2.0 * inset).max(1.0),
            (1.1 * sc.clamp(0.6, 1.2)).max(0.8),
            COL_PARCHMENT_BORDER_INNER,
        );
        let cs = (4.5 * sc.clamp(0.6, 1.2)).max(2.0);
        canvas.fill_rect(geom.x + inset, geom.y + inset, cs, cs, COL_BRASS_HIGHLIGHT);
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            geom.x + inset,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            COL_PARCHMENT_BORDER_OUTER,
        );
        canvas.fill_rect(
            geom.x + geom.w - inset - cs,
            geom.y + geom.h - inset - cs,
            cs,
            cs,
            COL_PARCHMENT_BORDER_OUTER,
        );
    }

    // Horizontal divider rules.
    let header_rule_y = geom.y + geom.header_h;
    canvas.fill_rect(
        geom.x + outer_t,
        header_rule_y,
        (geom.w - 2.0 * outer_t).max(1.0),
        (1.6 * sc.clamp(0.6, 1.2)).max(1.0),
        COL_BRASS_HIGHLIGHT,
    );
    let footer_y = geom.y + geom.h - geom.footer_h;
    canvas.fill_rect(
        geom.x + geom.pad_x,
        footer_y,
        (geom.w - 2.0 * geom.pad_x).max(1.0),
        (1.0 * sc.clamp(0.6, 1.2)).max(0.8),
        COL_PARCHMENT_BORDER_INNER,
    );

    if sc < 0.35 || geom.w < 96.0 || geom.h < 80.0 {
        return;
    }

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let header_scale: i32 = if sc >= 0.85 { 2 } else { 1 };
    let header_px = (20.0 * sc.clamp(0.7, 1.2)).clamp(12.0, 26.0);
    let name_scale: i32 = if sc >= 0.75 { 2 } else { 1 };
    let name_px = (21.0 * sc.clamp(0.7, 1.2)).clamp(13.0, 26.0);
    let body_px = (14.0 * sc.clamp(0.7, 1.15)).clamp(10.0, 18.0);
    let footer_px = (11.5 * sc.clamp(0.7, 1.15)).clamp(9.0, 14.0);
    let inner_w = (geom.w - 2.0 * geom.pad_x).max(16.0);
    let content_x = geom.x + geom.pad_x;

    // 4. Header text: "ENCYKLOPEDIE AUT" + right-aligned index ("1 / 83").
    let header_title = "ENCYKLOPEDIE AUT";
    let hdr_h = if t_font.is_some() {
        header_px
    } else {
        (7 * header_scale) as f32
    };
    let hdr_y = geom.y + (geom.header_h - hdr_h) * 0.5;
    canvas.draw_hud_text(
        content_x,
        hdr_y,
        header_title,
        t_font,
        header_px,
        header_scale,
        COL_BRASS_HIGHLIGHT,
        true,
    );

    let index_clean = clean_hud_localized_text(&card.index_label);
    if !index_clean.is_empty() {
        let idx_w = measure_hud_text(&index_clean, m_font, body_px, 1);
        let idx_x = (geom.x + geom.w - geom.pad_x - idx_w).max(content_x);
        let idx_h = if m_font.is_some() { body_px } else { 7.0 };
        let idx_y = geom.y + (geom.header_h - idx_h) * 0.5;
        canvas.draw_hud_text(
            idx_x,
            idx_y,
            &index_clean,
            m_font,
            body_px,
            1,
            COL_IVORY_BRIGHT,
            true,
        );
    }

    // 5. Car Name (prominent crimson ink) + Manufacturer/Class + Color count & Turntable pill.
    let mut cursor_y = header_rule_y + (14.0 * sc).max(6.0);
    let max_name_chars = ((inner_w / (6 * name_scale) as f32).floor() as usize).max(8);
    let car_name_fit = truncate_hud_text(&clean_hud_localized_text(&card.car_name), max_name_chars);
    let name_h = if t_font.is_some() {
        name_px
    } else {
        (7 * name_scale) as f32
    };
    canvas.draw_hud_text(
        content_x,
        cursor_y,
        &car_name_fit,
        t_font,
        name_px,
        name_scale,
        [136, 20, 16, 255],
        false,
    );
    cursor_y += name_h + (8.0 * sc).max(4.0);

    let max_body_chars = ((inner_w
        / (if m_font.is_some() {
            body_px * 0.52
        } else {
            6.0
        }))
    .floor() as usize)
        .max(12);
    let mfg_clean = clean_hud_localized_text(&card.manufacturer_class);
    if !mfg_clean.is_empty() {
        let mfg_fit = truncate_hud_text(&mfg_clean, max_body_chars);
        let mfg_h = if m_font.is_some() { body_px } else { 7.0 };
        canvas.draw_hud_text(
            content_x,
            cursor_y,
            &mfg_fit,
            m_font,
            body_px,
            1,
            COL_PARCHMENT_MUTED_INK,
            false,
        );
        cursor_y += mfg_h + (6.0 * sc).max(3.0);
    }

    let meta_line = format!(
        "Barvy: {}   |   Otáčení: {}",
        card.color_count.max(1),
        if card.auto_rotate { "ZAP" } else { "VYP" }
    );
    let meta_fit = truncate_hud_text(&meta_line, max_body_chars);
    let meta_h = if m_font.is_some() { body_px } else { 7.0 };
    canvas.draw_hud_text(
        content_x,
        cursor_y,
        &meta_fit,
        m_font,
        body_px,
        1,
        COL_PARCHMENT_INK,
        false,
    );
    cursor_y += meta_h + (10.0 * sc).max(5.0);

    // Thin decorative rule above Czech description block.
    canvas.fill_rect(
        content_x,
        cursor_y,
        inner_w,
        (1.0 * sc).max(1.0),
        COL_PARCHMENT_BORDER_INNER,
    );
    cursor_y += (10.0 * sc).max(5.0);

    // 6. Cleanly wrapped Czech description lines.
    let line_step =
        ((if m_font.is_some() { body_px } else { 7.0 }) + (6.0 * sc).max(3.0)).max(10.0);
    let available_h = (footer_y - (8.0 * sc).max(4.0) - cursor_y).max(0.0);
    let max_lines = (available_h / line_step).floor().max(0.0) as usize;
    if max_lines > 0 {
        let combined_desc = card
            .description_lines
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let wrapped = wrap_hud_lines(&combined_desc, max_body_chars, max_lines);
        for line in wrapped {
            if cursor_y + line_step * 0.6 > footer_y {
                break;
            }
            canvas.draw_hud_text(
                content_x,
                cursor_y,
                &line,
                m_font,
                body_px,
                1,
                COL_PARCHMENT_INK,
                false,
            );
            cursor_y += line_step;
        }
    }

    // 7. Bottom control hint bar.
    let hint_src = if card.footer_hint.trim().is_empty() {
        CarcyclopediaHudCard::DEFAULT_FOOTER_HINT
    } else {
        card.footer_hint.as_str()
    };
    let hint_clean = clean_hud_localized_text(hint_src);
    let max_hint_chars = ((inner_w
        / (if m_font.is_some() {
            footer_px * 0.52
        } else {
            6.0
        }))
    .floor() as usize)
        .max(10);
    let hint_fit = truncate_hud_text(&hint_clean, max_hint_chars);
    let hint_w = measure_hud_text(&hint_fit, m_font, footer_px, 1);
    let hint_x = geom.x + (geom.w - hint_w) * 0.5;
    let hint_h = if m_font.is_some() { footer_px } else { 7.0 };
    let hint_y = footer_y + (geom.footer_h - hint_h) * 0.5;
    canvas.draw_hud_text(
        hint_x,
        hint_y,
        &hint_fit,
        m_font,
        footer_px,
        1,
        COL_PARCHMENT_MUTED_INK,
        false,
    );
}

/// Render the full-screen 1930s Mafia parchment/noir Credits screen (`tables/credits.def`).
fn draw_credits_screen_overlay(
    canvas: &mut Canvas<'_>,
    credits: &CreditsOverlay,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as u32;
    let h = canvas.height as u32;
    let wf = w as f32;
    let hf = h as f32;
    let sc = (wf / 800.0).min(hf / 600.0).clamp(0.2, 2.0);
    let paper_tex = assets.and_then(|a| a.menu_paper.as_ref());

    // 1. Noir fullscreen scrim + centered 1930s parchment/noir frame.
    canvas.fill_rect(0.0, 0.0, wf, hf, [8, 7, 6, 224]);
    let pad_x = (wf * 0.07).clamp(0.0, 68.0);
    let pad_y = (hf * 0.05).clamp(0.0, 44.0);
    let px = pad_x;
    let py = pad_y;
    let pw = (wf - 2.0 * pad_x).max(1.0);
    let ph = (hf - 2.0 * pad_y).max(1.0);
    let header_h = (44.0 * sc).min(ph * 0.22).max(1.0);
    let footer_h = (32.0 * sc).min(ph * 0.18).max(1.0);

    canvas.fill_rect(px, py, pw, ph, [22, 17, 14, 244]);
    if let Some(paper) = paper_tex {
        blit_texture_region(
            canvas.rgba,
            w,
            h,
            paper,
            [0, 0, paper.width, paper.height],
            [
                px.round() as i32,
                py.round() as i32,
                pw.round().max(1.0) as i32,
                ph.round().max(1.0) as i32,
            ],
            false,
            0.22,
        );
    }
    canvas.fill_rect(px, py, pw, header_h, COL_MODAL_HEADER_BG);

    let outer_t = (2.0 * sc.clamp(0.6, 1.3)).max(1.0);
    canvas.stroke_rect(px, py, pw, ph, outer_t, COL_BRASS_HIGHLIGHT);
    if pw > 16.0 && ph > 16.0 {
        let inset = outer_t + (3.0 * sc.clamp(0.6, 1.2)).max(1.5);
        canvas.stroke_rect(
            px + inset,
            py + inset,
            (pw - 2.0 * inset).max(1.0),
            (ph - 2.0 * inset).max(1.0),
            (1.0 * sc.clamp(0.6, 1.2)).max(0.8),
            COL_BRASS_OUTER,
        );
    }

    let body_top = py + header_h + (4.0 * sc).max(2.0);
    let footer_y = py + ph - footer_h;
    let body_bottom = (footer_y - (4.0 * sc).max(2.0)).max(body_top);
    canvas.fill_rect(
        px + outer_t,
        py + header_h,
        (pw - 2.0 * outer_t).max(1.0),
        (1.4 * sc).max(1.0),
        COL_BRASS_OUTER,
    );
    canvas.fill_rect(
        px + outer_t,
        footer_y,
        (pw - 2.0 * outer_t).max(1.0),
        (1.0 * sc).max(1.0),
        COL_BRASS_SHADOW,
    );

    if sc < 0.35 || pw < 80.0 || ph < 64.0 {
        return;
    }

    let t_font = title_font(assets);
    let m_font = menu_font(assets);
    let header_scale: i32 = if sc >= 0.85 { 2 } else { 1 };
    let header_px = (20.0 * sc.clamp(0.7, 1.2)).clamp(12.0, 26.0);
    let heading_px = (18.0 * sc.clamp(0.7, 1.2)).clamp(11.0, 22.0);
    let body_px = (14.0 * sc.clamp(0.7, 1.15)).clamp(9.5, 17.0);
    let footer_px = (11.5 * sc.clamp(0.7, 1.15)).clamp(8.5, 14.0);

    // 2. Header title.
    let header_clean = clean_hud_localized_text(&credits.header);
    let hw = measure_hud_text(&header_clean, t_font, header_px, header_scale);
    let hh = if t_font.is_some() {
        header_px
    } else {
        (7 * header_scale) as f32
    };
    canvas.draw_hud_text(
        px + (pw - hw) * 0.5,
        py + (header_h - hh) * 0.5,
        &header_clean,
        t_font,
        header_px,
        header_scale,
        COL_BRASS_HIGHLIGHT,
        true,
    );

    // 3. Scrolling authentic `tables/credits.def` entries clipped strictly inside body_top..body_bottom.
    let scroll_y = sanitize_finite(credits.scroll_y).max(0.0);
    let body_h = (body_bottom - body_top).max(1.0);
    let y_scale = body_h / 600.0;
    let center_x = px + pw * 0.5;
    let max_full_chars = ((pw - 24.0 * sc) / (if m_font.is_some() { body_px * 0.5 } else { 6.0 }))
        .floor()
        .max(8.0) as usize;
    let max_half_chars = (max_full_chars / 2).max(6);

    for line in &credits.lines {
        if !line.y.is_finite() {
            continue;
        }
        let rel_design_y = line.y - scroll_y;
        let screen_y = body_top + rel_design_y * y_scale;
        if screen_y < body_top - 4.0 || screen_y > body_bottom - body_px * 0.9 {
            continue;
        }
        match line.credit_type {
            crate::load_save_ui::CREDIT_HEADING | crate::load_save_ui::CREDIT_HEADING_LINE => {
                let text = if !line.title.trim().is_empty() {
                    clean_hud_localized_text(&line.title)
                } else {
                    clean_hud_localized_text(&line.text)
                };
                if !text.is_empty() {
                    let fit = truncate_hud_text(&text, max_full_chars);
                    let tw = measure_hud_text(&fit, t_font, heading_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        t_font,
                        heading_px,
                        1,
                        COL_BRASS_HIGHLIGHT,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TITLE_NAME => {
                let title = clean_hud_localized_text(&line.title);
                let name = clean_hud_localized_text(&line.text);
                if !title.is_empty() {
                    let fit = truncate_hud_text(&title, max_full_chars);
                    let tw = measure_hud_text(&fit, t_font, heading_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        t_font,
                        heading_px,
                        1,
                        COL_BRASS_HIGHLIGHT,
                        true,
                    );
                }
                let name_y = screen_y + (24.0 * y_scale).max(body_px * 0.9);
                if !name.is_empty() && name_y <= body_bottom - body_px * 0.9 {
                    let fit = truncate_hud_text(&name, max_full_chars);
                    let tw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        name_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY_BRIGHT,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TITLE_BESIDE => {
                let left = clean_hud_localized_text(&line.title);
                let right = clean_hud_localized_text(&line.text);
                if !left.is_empty() {
                    let fit = truncate_hud_text(&left, max_half_chars);
                    let lw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        (center_x - 10.0 * sc - lw).max(px + 8.0 * sc),
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_BRASS_OUTER,
                        true,
                    );
                }
                if !right.is_empty() {
                    let fit = truncate_hud_text(&right, max_half_chars);
                    canvas.draw_hud_text(
                        center_x + 10.0 * sc,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TWO_NAMES => {
                let left = clean_hud_localized_text(&line.text);
                let right = clean_hud_localized_text(&line.text2);
                if !left.is_empty() {
                    let fit = truncate_hud_text(&left, max_half_chars);
                    let lw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        px + pw * 0.25 - lw * 0.5,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
                if !right.is_empty() {
                    let fit = truncate_hud_text(&right, max_half_chars);
                    let rw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        px + pw * 0.75 - rw * 0.5,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_TITLE => {
                let title = clean_hud_localized_text(&line.title);
                if !title.is_empty() {
                    let fit = truncate_hud_text(&title, max_full_chars);
                    let tw = measure_hud_text(&fit, t_font, body_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        t_font,
                        body_px,
                        1,
                        COL_BRASS_HIGHLIGHT,
                        true,
                    );
                }
            }
            crate::load_save_ui::CREDIT_NAME => {
                let name = clean_hud_localized_text(&line.text);
                if !name.is_empty() {
                    let fit = truncate_hud_text(&name, max_full_chars);
                    let tw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        center_x - tw * 0.5,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
            _ => {
                let left = clean_hud_localized_text(&line.text);
                let right = clean_hud_localized_text(&line.text2);
                if !left.is_empty() {
                    let fit = truncate_hud_text(&left, max_half_chars);
                    let lw = measure_hud_text(&fit, m_font, body_px, 1);
                    canvas.draw_hud_text(
                        (center_x - 10.0 * sc - lw).max(px + 8.0 * sc),
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_CREAM_MUTED,
                        true,
                    );
                }
                if !right.is_empty() {
                    let fit = truncate_hud_text(&right, max_half_chars);
                    canvas.draw_hud_text(
                        center_x + 10.0 * sc,
                        screen_y,
                        &fit,
                        m_font,
                        body_px,
                        1,
                        COL_IVORY,
                        true,
                    );
                }
            }
        }
    }

    // 4. Footer hint bar.
    let footer_clean = clean_hud_localized_text(&credits.footer_hint);
    if !footer_clean.is_empty() {
        let fit = truncate_hud_text(&footer_clean, max_full_chars);
        let fw = measure_hud_text(&fit, m_font, footer_px, 1);
        let fh = if m_font.is_some() { footer_px } else { 7.0 };
        canvas.draw_hud_text(
            px + (pw - fw) * 0.5,
            footer_y + (footer_h - fh) * 0.5,
            &fit,
            m_font,
            footer_px,
            1,
            COL_CREAM_MUTED,
            true,
        );
    }
}

/// Mafia 1's iconic full-screen Lost Heaven city map overlay (`M` / `Tab`),
/// centering `maps/0mapar.bmp` inside an ~82% viewport Art Deco frame with
/// Tommy's heading chevron and mission Objective / Pursuer markers.
fn draw_full_city_map_overlay(
    canvas: &mut Canvas<'_>,
    telemetry: &LiveHudTelemetry,
    assets: Option<&MafiaHudAssets>,
) {
    if canvas.width <= 0 || canvas.height <= 0 {
        return;
    }
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let msc = (w / 640.0).min(h / 360.0).clamp(0.18, 3.0);

    // 1. Fullscreen dark charcoal backdrop scrim.
    canvas.fill_rect(0.0, 0.0, w, h, COL_MODAL_SCRIM);

    // 2. Centered framed panel covering ~82% of the viewport.
    let panel_w = (w * 0.82).clamp(1.0, w);
    let panel_h = (h * 0.82).clamp(1.0, h);
    let panel_x = ((w - panel_w) * 0.5).max(0.0);
    let panel_y = ((h - panel_h) * 0.5).max(0.0);

    canvas.fill_rect(
        panel_x + 5.0 * msc,
        panel_y + 6.0 * msc,
        panel_w,
        panel_h,
        [0, 0, 0, 175],
    );
    canvas.fill_rect(panel_x, panel_y, panel_w, panel_h, COL_MODAL_BG);

    let header_h = (36.0 * msc).clamp(4.0, (panel_h * 0.16).max(4.0));
    let footer_h = (26.0 * msc).clamp(4.0, (panel_h * 0.12).max(4.0));
    canvas.fill_rect(panel_x, panel_y, panel_w, header_h, COL_MODAL_HEADER_BG);

    // Antique gold double border.
    let outer_t = (2.2 * msc.clamp(0.7, 1.2)).max(1.0);
    canvas.stroke_rect(
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        outer_t,
        COL_BRASS_HIGHLIGHT,
    );
    if panel_w > 18.0 && panel_h > 18.0 {
        let inset = outer_t + (3.0 * msc.clamp(0.7, 1.2)).max(1.5);
        canvas.stroke_rect(
            panel_x + inset,
            panel_y + inset,
            (panel_w - 2.0 * inset).max(1.0),
            (panel_h - 2.0 * inset).max(1.0),
            (1.1 * msc.clamp(0.7, 1.2)).max(0.8),
            COL_BRASS_OUTER,
        );
        let cs = (4.5 * msc.clamp(0.7, 1.2)).max(2.0);
        canvas.fill_rect(
            panel_x + inset,
            panel_y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            panel_x + panel_w - inset - cs,
            panel_y + inset,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            panel_x + inset,
            panel_y + panel_h - inset - cs,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
        canvas.fill_rect(
            panel_x + panel_w - inset - cs,
            panel_y + panel_h - inset - cs,
            cs,
            cs,
            COL_BRASS_HIGHLIGHT,
        );
    }

    // Header & footer separator hairlines.
    let header_rule_y = panel_y + header_h;
    let footer_y = (panel_y + panel_h - footer_h).max(header_rule_y);
    canvas.fill_rect(
        panel_x + outer_t,
        header_rule_y,
        (panel_w - 2.0 * outer_t).max(1.0),
        (1.4 * msc.clamp(0.7, 1.2)).max(1.0),
        COL_BRASS_OUTER,
    );
    canvas.fill_rect(
        panel_x + outer_t,
        footer_y,
        (panel_w - 2.0 * outer_t).max(1.0),
        (1.0 * msc.clamp(0.7, 1.2)).max(0.8),
        COL_BRASS_SHADOW,
    );

    // 3. Header title `"MAPA LOST HEAVEN"` in `font_title`.
    if panel_w >= 48.0 && panel_h >= 36.0 {
        let t_font = title_font(assets);
        let title_h = (20.0 * msc).clamp(10.0, 72.0);
        let title_scale = if canvas.height >= 540 {
            hud_bitmap_text_scale(canvas.width as u32, msc * 0.5)
        } else {
            1
        };
        let title = "MAPA LOST HEAVEN";
        let tw = measure_hud_text(title, t_font, title_h, title_scale);
        let tx = panel_x + (panel_w - tw) * 0.5;
        let glyph_h = if t_font.is_some() {
            title_h
        } else {
            (7 * title_scale) as f32
        };
        let ty = panel_y + (header_h - glyph_h) * 0.5;
        canvas.draw_hud_text(
            tx,
            ty,
            title,
            t_font,
            title_h,
            title_scale,
            COL_IVORY_BRIGHT,
            true,
        );
    }

    // 4. Centered Lost Heaven city map (`maps/0mapar.bmp`) inside the map frame.
    let map_pad = (10.0 * msc).max(2.0);
    let avail_x = panel_x + map_pad;
    let avail_y = header_rule_y + map_pad;
    let avail_w = (panel_w - 2.0 * map_pad).max(1.0);
    let avail_h = (footer_y - header_rule_y - 2.0 * map_pad).max(1.0);
    let avail_w = objectives::draw_map_list(
        canvas,
        telemetry,
        hud_font(assets),
        [avail_x, avail_y, avail_w, avail_h],
    );

    let (draw_x, draw_y, draw_w, draw_h) =
        if let Some(city_map) = assets.and_then(|a| a.city_map.as_ref()) {
            let tex_aspect = (city_map.width.max(1) as f32) / (city_map.height.max(1) as f32);
            let box_aspect = avail_w / avail_h.max(1.0);
            let (dw, dh) = if box_aspect > tex_aspect {
                ((avail_h * tex_aspect).min(avail_w), avail_h)
            } else {
                (avail_w, (avail_w / tex_aspect).min(avail_h))
            };
            let dx = avail_x + (avail_w - dw) * 0.5;
            let dy = avail_y + (avail_h - dh) * 0.5;
            blit_texture_region(
                canvas.rgba,
                canvas.width as u32,
                canvas.height as u32,
                city_map,
                [0, 0, city_map.width, city_map.height],
                [
                    dx.round() as i32,
                    dy.round() as i32,
                    dw.round().max(1.0) as i32,
                    dh.round().max(1.0) as i32,
                ],
                false,
                0.98,
            );
            (dx, dy, dw, dh)
        } else {
            let side = avail_w.min(avail_h).max(1.0);
            let dx = avail_x + (avail_w - side) * 0.5;
            let dy = avail_y + (avail_h - side) * 0.5;
            canvas.fill_rect(dx, dy, side, side, [20, 26, 22, 240]);
            if side >= 32.0 {
                for step in 1..4 {
                    let frac = step as f32 * 0.25;
                    canvas.fill_rect(dx + side * frac, dy, 1.0, side, COL_RADAR_CROSSHAIR);
                    canvas.fill_rect(dx, dy + side * frac, side, 1.0, COL_RADAR_CROSSHAIR);
                }
            }
            (dx, dy, side, side)
        };

    if draw_w >= 4.0 && draw_h >= 4.0 {
        canvas.stroke_rect(draw_x, draw_y, draw_w, draw_h, 1.0, COL_BRASS_OUTER);
    }

    // 5. Map markers mapped via `(0.5 + x / 4400.0, 0.5 - z / 4400.0)`.
    let map_point = |wx: f32, wz: f32| -> (f32, f32) {
        let u = (0.5 + sanitize_finite(wx) / 4400.0).clamp(0.02, 0.98);
        let v = (0.5 - sanitize_finite(wz) / 4400.0).clamp(0.02, 0.98);
        (draw_x + u * draw_w, draw_y + v * draw_h)
    };
    let clip_cx = draw_x + draw_w * 0.5;
    let clip_cy = draw_y + draw_h * 0.5;
    let clip_r = (draw_w.hypot(draw_h) * 0.5).max(1.0);

    let obj_half = (6.0 * msc).max(1.5);
    let pursuer_r = (5.0 * msc).max(1.3);
    for blip in &telemetry.traffic_blips {
        match blip.kind {
            RadarBlipKind::Objective => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    obj_half + (1.5 * msc).max(0.7),
                    COL_RADAR_OBJECTIVE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    obj_half,
                    COL_RADAR_OBJECTIVE_GOLD,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    (obj_half * 0.35).max(0.6),
                    COL_IVORY_BRIGHT,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            RadarBlipKind::Pursuer => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                canvas.fill_circle_aa(
                    bx,
                    by,
                    pursuer_r + (2.0 * msc).max(0.8),
                    COL_RADAR_PURSUER_RING,
                );
                canvas.fill_circle_aa(bx, by, pursuer_r, COL_RADAR_PURSUER_CRIMSON);
            }
            RadarBlipKind::GasStation => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                let svc_half = (5.2 * msc).max(1.4);
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half + (1.4 * msc).max(0.7),
                    COL_RADAR_SERVICE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half,
                    COL_RADAR_GAS_STATION_GREEN,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            RadarBlipKind::Garage => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                let svc_half = (4.8 * msc).max(1.3);
                canvas.fill_square_clipped_aa(
                    bx,
                    by,
                    svc_half + (1.4 * msc).max(0.7),
                    COL_RADAR_SERVICE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_square_clipped_aa(
                    bx,
                    by,
                    svc_half,
                    COL_RADAR_GARAGE_BLUE,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            RadarBlipKind::Gunshop => {
                let (bx, by) = map_point(blip.world_xz[0], blip.world_xz[1]);
                let svc_half = (5.4 * msc).max(1.4);
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half + (1.4 * msc).max(0.7),
                    COL_RADAR_SERVICE_BORDER,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    svc_half,
                    COL_RADAR_GUNSHOP_CRIMSON,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
                canvas.fill_diamond_clipped_aa(
                    bx,
                    by,
                    (svc_half * 0.42).max(0.6),
                    COL_RADAR_OBJECTIVE_GOLD,
                    clip_cx,
                    clip_cy,
                    clip_r,
                );
            }
            _ => {}
        }
    }

    // Tommy's position chevron rotated by player yaw (`0` = North / up).
    let (px, py) = map_point(telemetry.player_pos[0], telemetry.player_pos[2]);
    let yaw = sanitize_finite(telemetry.player_yaw_rad);
    let (sy, cy) = yaw.sin_cos();
    let fwd = [sy, -cy];
    let right = [cy, sy];
    let tip = [px + fwd[0] * 8.0 * msc, py + fwd[1] * 8.0 * msc];
    let left_wing = [
        px - fwd[0] * 5.5 * msc - right[0] * 5.8 * msc,
        py - fwd[1] * 5.5 * msc - right[1] * 5.8 * msc,
    ];
    let right_wing = [
        px - fwd[0] * 5.5 * msc + right[0] * 5.8 * msc,
        py - fwd[1] * 5.5 * msc + right[1] * 5.8 * msc,
    ];
    let notch = [px - fwd[0] * 2.0 * msc, py - fwd[1] * 2.0 * msc];
    let shadow_w = (2.4 * msc).max(0.9);
    let chev_w = (1.5 * msc).max(0.6);
    canvas.draw_tapered_segment_aa(tip, left_wing, shadow_w, shadow_w, COL_SHADOW, None);
    canvas.draw_tapered_segment_aa(tip, right_wing, shadow_w, shadow_w, COL_SHADOW, None);
    canvas.draw_tapered_segment_aa(tip, left_wing, chev_w, chev_w, COL_IVORY_BRIGHT, None);
    canvas.draw_tapered_segment_aa(tip, right_wing, chev_w, chev_w, COL_IVORY_BRIGHT, None);
    canvas.draw_tapered_segment_aa(
        left_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        None,
    );
    canvas.draw_tapered_segment_aa(
        right_wing,
        notch,
        chev_w * 0.85,
        chev_w * 0.85,
        COL_IVORY,
        None,
    );

    // 6. Centered footer hint `"TAB / M: ZAVŘÍT MAPU"`.
    if panel_w >= 48.0 && panel_h >= 36.0 {
        let h_font = hud_font(assets);
        let footer_h_px = (12.5 * msc).clamp(8.5, 15.0);
        let footer = if h_font.is_some() {
            "TAB / M: ZAVŘÍT MAPU"
        } else {
            "TAB / M: ZAVRIT MAPU"
        };
        let fw = measure_hud_text(footer, h_font, footer_h_px, 1);
        let fx = panel_x + (panel_w - fw) * 0.5;
        let glyph_h = if h_font.is_some() { footer_h_px } else { 7.0 };
        let fy = footer_y + (footer_h - glyph_h) * 0.5;
        canvas.draw_hud_text(
            fx,
            fy,
            footer,
            h_font,
            footer_h_px,
            1,
            COL_CREAM_MUTED,
            true,
        );
    }
}

// ============================================================================
// Built-in 5x7 Pixel ASCII Bitmap Font (with Latin-1 / Czech Diacritic Folding)
// ============================================================================

/// Fold Latin-1, Czech, Slovak, Polish, and Central/Western European accented
/// characters and typographic punctuation into uppercase ASCII for the built-in
/// 5x7 bitmap HUD font (e.g., `á->A`, `č->C`, `ď->D`, `é/ě->E`, `í->I`, `ň->N`,
/// `ó->O`, `ř->R`, `š->S`, `ť->T`, `ú/ů->U`, `ý->Y`, `ž->Z`).
pub fn fold_hud_char(ch: char) -> char {
    match ch {
        'a' | 'A' | 'á' | 'Á' | 'à' | 'À' | 'â' | 'Â' | 'ä' | 'Ä' | 'ã' | 'Ã' | 'å' | 'Å' | 'ă'
        | 'Ă' | 'ą' | 'Ą' | 'ā' | 'Ā' => 'A',
        'c' | 'C' | 'č' | 'Č' | 'ć' | 'Ć' | 'ç' | 'Ç' | 'ĉ' | 'Ĉ' => 'C',
        'd' | 'D' | 'ď' | 'Ď' | 'đ' | 'Đ' => 'D',
        'e' | 'E' | 'é' | 'É' | 'ě' | 'Ě' | 'è' | 'È' | 'ê' | 'Ê' | 'ë' | 'Ë' | 'ę' | 'Ę' | 'ē'
        | 'Ē' => 'E',
        'g' | 'G' | 'ğ' | 'Ğ' | 'ĝ' | 'Ĝ' => 'G',
        'i' | 'I' | 'í' | 'Í' | 'ì' | 'Ì' | 'î' | 'Î' | 'ï' | 'Ï' | 'ī' | 'Ī' | 'į' | 'Į' => {
            'I'
        }
        'l' | 'L' | 'ł' | 'Ł' | 'ľ' | 'Ľ' | 'ĺ' | 'Ĺ' => 'L',
        'n' | 'N' | 'ň' | 'Ň' | 'ń' | 'Ń' | 'ñ' | 'Ñ' => 'N',
        'o' | 'O' | 'ó' | 'Ó' | 'ò' | 'Ò' | 'ô' | 'Ô' | 'ö' | 'Ö' | 'õ' | 'Õ' | 'ő' | 'Ő' | 'ø'
        | 'Ø' => 'O',
        'r' | 'R' | 'ř' | 'Ř' | 'ŕ' | 'Ŕ' => 'R',
        's' | 'S' | 'š' | 'Š' | 'ś' | 'Ś' | 'ş' | 'Ş' | 'ș' | 'Ș' | 'ß' => 'S',
        't' | 'T' | 'ť' | 'Ť' | 'ţ' | 'Ţ' | 'ț' | 'Ț' => 'T',
        'u' | 'U' | 'ú' | 'Ú' | 'ů' | 'Ů' | 'ù' | 'Ù' | 'û' | 'Û' | 'ü' | 'Ü' | 'ű' | 'Ű' | 'ū'
        | 'Ū' => 'U',
        'y' | 'Y' | 'ý' | 'Ý' | 'ÿ' | 'Ÿ' => 'Y',
        'z' | 'Z' | 'ž' | 'Ž' | 'ź' | 'Ź' | 'ż' | 'Ż' => 'Z',
        '–' | '—' | '−' => '-',
        '→' => '>',
        '’' | '‘' | '`' => '\'',
        '„' | '“' | '”' => '"',
        other => other.to_ascii_uppercase(),
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match fold_hud_char(ch) {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '?' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
        ],
        '\'' => [
            0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '"' => [
            0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        ';' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '>' => [
            0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000,
        ],
        '<' => [
            0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010,
        ],
        '[' => [
            0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110,
        ],
        ']' => [
            0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110,
        ],
        '$' => [
            0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100,
        ],
        _ => [0; 7],
    }
}

// ============================================================================
// Pure-Rust PNG Encoder & Decoder (Zero Extra Dependencies)
// ============================================================================

mod png_codec {
    const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    const MAX_DIM: u32 = 16384;
    const MAX_BITS: usize = 15;

    pub fn encode_png_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
        if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
            return Err("PNG dimensions out of supported range".into());
        }
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or_else(|| "PNG buffer size overflow".to_string())?;
        if rgba.len() != expected_len {
            return Err(format!(
                "PNG RGBA buffer length {} does not match {}x{}x4 ({})",
                rgba.len(),
                width,
                height,
                expected_len
            ));
        }

        let row_bytes = (width as usize) * 4;
        let raw_len = (height as usize)
            .checked_mul(row_bytes + 1)
            .ok_or_else(|| "PNG scanline buffer overflow".to_string())?;
        let mut raw = Vec::with_capacity(raw_len);
        for y in 0..(height as usize) {
            raw.push(0u8); // Filter type 0 (None).
            let start = y * row_bytes;
            raw.extend_from_slice(&rgba[start..start + row_bytes]);
        }

        // Wrap raw scanlines in a valid RFC 1950 zlib stream using stored
        // DEFLATE blocks (RFC 1951 BTYPE=00).
        let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
        zlib.push(0x78); // CMF: deflate, 32K window
        zlib.push(0x01); // FLG: no dict, check bits ((0x7801 % 31) == 0)

        let mut offset = 0usize;
        if raw.is_empty() {
            zlib.push(0x01); // BFINAL=1, BTYPE=00
            zlib.extend_from_slice(&0u16.to_le_bytes());
            zlib.extend_from_slice(&(!0u16).to_le_bytes());
        } else {
            while offset < raw.len() {
                let remaining = raw.len() - offset;
                let chunk_len = remaining.min(65535);
                let is_final = offset + chunk_len == raw.len();
                zlib.push(if is_final { 0x01 } else { 0x00 });
                let len16 = chunk_len as u16;
                zlib.extend_from_slice(&len16.to_le_bytes());
                zlib.extend_from_slice(&(!len16).to_le_bytes());
                zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
                offset += chunk_len;
            }
        }
        let adler = adler32(&raw);
        zlib.extend_from_slice(&adler.to_be_bytes());

        let mut out = Vec::with_capacity(8 + 25 + 12 + zlib.len() + 12);
        out.extend_from_slice(&PNG_SIGNATURE);

        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&height.to_be_bytes());
        ihdr[8] = 8; // Bit depth 8
        ihdr[9] = 6; // Color type 6 (RGBA)
        ihdr[10] = 0; // Compression 0 (deflate)
        ihdr[11] = 0; // Filter 0
        ihdr[12] = 0; // Interlace 0 (none)
        write_chunk(&mut out, *b"IHDR", &ihdr);
        write_chunk(&mut out, *b"IDAT", &zlib);
        write_chunk(&mut out, *b"IEND", &[]);

        Ok(out)
    }

    pub fn decode_png_rgba8(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
        if bytes.len() < 8 || bytes[..8] != PNG_SIGNATURE {
            return Err("Invalid PNG signature".into());
        }
        let mut cursor = 8usize;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut color_type = 0u8;
        let mut saw_ihdr = false;
        let mut saw_iend = false;
        let mut idat = Vec::new();

        while cursor + 12 <= bytes.len() {
            let len = u32::from_be_bytes([
                bytes[cursor],
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
            ]) as usize;
            let chunk_type = [
                bytes[cursor + 4],
                bytes[cursor + 5],
                bytes[cursor + 6],
                bytes[cursor + 7],
            ];
            let data_start = cursor + 8;
            let data_end = data_start
                .checked_add(len)
                .ok_or_else(|| "PNG chunk length overflow".to_string())?;
            let crc_end = data_end
                .checked_add(4)
                .ok_or_else(|| "PNG chunk CRC overflow".to_string())?;
            if crc_end > bytes.len() {
                return Err("Truncated PNG chunk".into());
            }
            let data = &bytes[data_start..data_end];
            let stored_crc = u32::from_be_bytes([
                bytes[data_end],
                bytes[data_end + 1],
                bytes[data_end + 2],
                bytes[data_end + 3],
            ]);
            let computed_crc = crc32_chunk(chunk_type, data);
            if stored_crc != computed_crc {
                return Err("PNG chunk CRC mismatch".into());
            }
            cursor = crc_end;

            match &chunk_type {
                b"IHDR" => {
                    if saw_ihdr {
                        return Err("Duplicate PNG IHDR chunk".into());
                    }
                    if data.len() != 13 {
                        return Err("Invalid PNG IHDR length".into());
                    }
                    width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                    height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                    let bit_depth = data[8];
                    color_type = data[9];
                    let compression = data[10];
                    let filter = data[11];
                    let interlace = data[12];
                    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
                        return Err("Unsupported PNG dimensions".into());
                    }
                    if bit_depth != 8 {
                        return Err(format!("Unsupported PNG bit depth {bit_depth}"));
                    }
                    if !matches!(color_type, 0 | 2 | 4 | 6) {
                        return Err(format!("Unsupported PNG color type {color_type}"));
                    }
                    if compression != 0 || filter != 0 || interlace != 0 {
                        return Err("Unsupported PNG compression/filter/interlace mode".into());
                    }
                    saw_ihdr = true;
                }
                b"IDAT" => {
                    if !saw_ihdr {
                        return Err("PNG IDAT appeared before IHDR".into());
                    }
                    idat.extend_from_slice(data);
                }
                b"IEND" => {
                    saw_iend = true;
                    break;
                }
                _ => {}
            }
        }

        if !saw_ihdr || !saw_iend {
            return Err("PNG missing IHDR or IEND chunk".into());
        }

        let bpp: usize = match color_type {
            0 => 1,
            2 => 3,
            4 => 2,
            6 => 4,
            _ => return Err("Unsupported PNG color type".into()),
        };
        let stride = (width as usize)
            .checked_mul(bpp)
            .ok_or_else(|| "PNG stride overflow".to_string())?;
        let expected_raw = (height as usize)
            .checked_mul(stride + 1)
            .ok_or_else(|| "PNG decoded size overflow".to_string())?;

        let raw = inflate_zlib(&idat, expected_raw)?;
        if raw.len() != expected_raw {
            return Err(format!(
                "PNG inflated payload length {} != expected {}",
                raw.len(),
                expected_raw
            ));
        }

        let unfiltered_len = (height as usize)
            .checked_mul(stride)
            .ok_or_else(|| "PNG unfiltered size overflow".to_string())?;
        let rgba_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| "PNG RGBA size overflow".to_string())?;
        let mut unfiltered = vec![0u8; unfiltered_len];
        let mut prev_row = vec![0u8; stride];
        for y in 0..(height as usize) {
            let src_row_start = y * (stride + 1);
            let filter_type = raw[src_row_start];
            let src = &raw[src_row_start + 1..src_row_start + 1 + stride];
            let dst = &mut unfiltered[y * stride..(y + 1) * stride];
            match filter_type {
                0 => dst.copy_from_slice(src),
                1 => {
                    for i in 0..stride {
                        let a = if i >= bpp { dst[i - bpp] } else { 0 };
                        dst[i] = src[i].wrapping_add(a);
                    }
                }
                2 => {
                    for i in 0..stride {
                        dst[i] = src[i].wrapping_add(prev_row[i]);
                    }
                }
                3 => {
                    for i in 0..stride {
                        let a = if i >= bpp { dst[i - bpp] as u16 } else { 0 };
                        let b = prev_row[i] as u16;
                        dst[i] = src[i].wrapping_add(((a + b) >> 1) as u8);
                    }
                }
                4 => {
                    for i in 0..stride {
                        let a = if i >= bpp { dst[i - bpp] } else { 0 };
                        let b = prev_row[i];
                        let c = if i >= bpp { prev_row[i - bpp] } else { 0 };
                        dst[i] = src[i].wrapping_add(paeth_predictor(a, b, c));
                    }
                }
                other => return Err(format!("Unknown PNG scanline filter type {other}")),
            }
            prev_row.copy_from_slice(dst);
        }

        let rgba = match color_type {
            6 => unfiltered,
            2 => {
                let mut out = Vec::with_capacity(rgba_len);
                for rgb in unfiltered.as_chunks::<3>().0 {
                    out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
                out
            }
            4 => {
                let mut out = Vec::with_capacity(rgba_len);
                for ga in unfiltered.as_chunks::<2>().0 {
                    out.extend_from_slice(&[ga[0], ga[0], ga[0], ga[1]]);
                }
                out
            }
            0 => {
                let mut out = Vec::with_capacity(rgba_len);
                for &g in &unfiltered {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            _ => unreachable!(),
        };

        Ok((width, height, rgba))
    }

    fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
        let a = a as i32;
        let b = b as i32;
        let c = c as i32;
        let p = a + b - c;
        let pa = (p - a).abs();
        let pb = (p - b).abs();
        let pc = (p - c).abs();
        if pa <= pb && pa <= pc {
            a as u8
        } else if pb <= pc {
            b as u8
        } else {
            c as u8
        }
    }

    fn write_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(&chunk_type);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32_chunk(chunk_type, data).to_be_bytes());
    }

    fn crc32_chunk(chunk_type: [u8; 4], data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in chunk_type.iter().chain(data.iter()) {
            crc ^= byte as u32;
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0xedb8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }

    fn adler32(data: &[u8]) -> u32 {
        const MOD_ADLER: u32 = 65521;
        let mut s1: u32 = 1;
        let mut s2: u32 = 0;
        for &b in data {
            s1 = (s1 + b as u32) % MOD_ADLER;
            s2 = (s2 + s1) % MOD_ADLER;
        }
        (s2 << 16) | s1
    }

    struct BitReader<'a> {
        data: &'a [u8],
        byte_pos: usize,
        bit_buf: u64,
        bit_count: u32,
    }

    impl<'a> BitReader<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self {
                data,
                byte_pos: 0,
                bit_buf: 0,
                bit_count: 0,
            }
        }

        fn ensure_bits(&mut self, n: u32) -> Result<(), String> {
            while self.bit_count < n {
                if self.byte_pos >= self.data.len() {
                    return Err("Unexpected EOF in DEFLATE bitstream".into());
                }
                self.bit_buf |= (self.data[self.byte_pos] as u64) << self.bit_count;
                self.byte_pos += 1;
                self.bit_count += 8;
            }
            Ok(())
        }

        fn read_bits(&mut self, n: u32) -> Result<u32, String> {
            if n == 0 {
                return Ok(0);
            }
            self.ensure_bits(n)?;
            let mask = (1u64 << n) - 1;
            let val = (self.bit_buf & mask) as u32;
            self.bit_buf >>= n;
            self.bit_count -= n;
            Ok(val)
        }

        fn align_to_byte(&mut self) {
            let discard = self.bit_count % 8;
            self.bit_buf >>= discard;
            self.bit_count -= discard;
        }

        fn read_aligned_u16(&mut self) -> Result<u16, String> {
            let lo = self.read_bits(8)? as u16;
            let hi = self.read_bits(8)? as u16;
            Ok(lo | (hi << 8))
        }

        fn read_aligned_bytes(&mut self, len: usize, out: &mut Vec<u8>) -> Result<(), String> {
            // Drain any buffered full bytes first.
            let mut remaining = len;
            while remaining > 0 && self.bit_count >= 8 {
                let b = (self.bit_buf & 0xff) as u8;
                self.bit_buf >>= 8;
                self.bit_count -= 8;
                out.push(b);
                remaining -= 1;
            }
            if remaining > self.data.len().saturating_sub(self.byte_pos) {
                return Err("Truncated stored DEFLATE block".into());
            }
            out.extend_from_slice(&self.data[self.byte_pos..self.byte_pos + remaining]);
            self.byte_pos += remaining;
            Ok(())
        }

        fn remaining_aligned_slice(&mut self) -> &'a [u8] {
            self.align_to_byte();
            let buffered_bytes = (self.bit_count / 8) as usize;
            let start = self.byte_pos.saturating_sub(buffered_bytes);
            self.bit_buf = 0;
            self.bit_count = 0;
            self.byte_pos = start;
            &self.data[start..]
        }
    }

    struct HuffmanTree {
        first_code: [u32; MAX_BITS + 1],
        first_symbol: [usize; MAX_BITS + 1],
        count: [u16; MAX_BITS + 1],
        symbols: Vec<u16>,
    }

    impl HuffmanTree {
        fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
            let mut bl_count = [0u16; MAX_BITS + 1];
            for &len in lengths {
                if (len as usize) > MAX_BITS {
                    return Err("Invalid Huffman code length".into());
                }
                if len > 0 {
                    bl_count[len as usize] += 1;
                }
            }
            let mut first_code = [0u32; MAX_BITS + 1];
            let mut first_symbol = [0usize; MAX_BITS + 1];
            let mut symbols = Vec::with_capacity(lengths.len());
            let mut code = 0u32;
            for bits in 1..=MAX_BITS {
                first_code[bits] = code;
                first_symbol[bits] = symbols.len();
                for (sym, &len) in lengths.iter().enumerate() {
                    if len as usize == bits {
                        symbols.push(sym as u16);
                    }
                }
                code = (code + bl_count[bits] as u32) << 1;
            }
            Ok(Self {
                first_code,
                first_symbol,
                count: bl_count,
                symbols,
            })
        }

        fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, String> {
            let mut code = 0u32;
            for len in 1..=MAX_BITS {
                let bit = reader.read_bits(1)?;
                code = (code << 1) | bit;
                let count = self.count[len] as u32;
                let first = self.first_code[len];
                if code >= first && (code - first) < count {
                    let idx = self.first_symbol[len] + (code - first) as usize;
                    return Ok(self.symbols[idx]);
                }
            }
            Err("Invalid Huffman code in DEFLATE stream".into())
        }
    }

    pub(super) fn inflate_zlib(data: &[u8], expected_size: usize) -> Result<Vec<u8>, String> {
        if data.len() < 6 {
            return Err("Zlib stream too short".into());
        }
        let cmf = data[0];
        let flg = data[1];
        if (cmf & 0x0f) != 8 {
            return Err("Unsupported zlib compression method".into());
        }
        if !(((cmf as u16) << 8) | flg as u16).is_multiple_of(31) {
            return Err("Invalid zlib header check bits".into());
        }
        if (flg & 0x20) != 0 {
            return Err("Preset zlib dictionaries are not supported".into());
        }

        let mut reader = BitReader::new(&data[2..]);
        let mut out = Vec::with_capacity(expected_size.min(64 * 1024 * 1024));

        const LEN_BASE: [usize; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const LEN_EXTRA: [u32; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        const DIST_BASE: [usize; 30] = [
            1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
            1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
        ];
        const DIST_EXTRA: [u32; 30] = [
            0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12,
            12, 13, 13,
        ];
        const CL_ORDER: [usize; 19] = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];

        loop {
            let bfinal = reader.read_bits(1)?;
            let btype = reader.read_bits(2)?;
            match btype {
                0 => {
                    reader.align_to_byte();
                    let len = reader.read_aligned_u16()?;
                    let nlen = reader.read_aligned_u16()?;
                    if len != !nlen {
                        return Err("Corrupt stored DEFLATE block length".into());
                    }
                    if (len as usize) > expected_size.saturating_sub(out.len()) {
                        return Err("DEFLATE output exceeds expected PNG payload size".into());
                    }
                    reader.read_aligned_bytes(len as usize, &mut out)?;
                }
                1 | 2 => {
                    let (lit_tree, dist_tree) = if btype == 1 {
                        let mut lit_lens = [0u8; 288];
                        for l in &mut lit_lens[0..144] {
                            *l = 8;
                        }
                        for l in &mut lit_lens[144..256] {
                            *l = 9;
                        }
                        for l in &mut lit_lens[256..280] {
                            *l = 7;
                        }
                        for l in &mut lit_lens[280..288] {
                            *l = 8;
                        }
                        let dist_lens = [5u8; 32];
                        (
                            HuffmanTree::from_lengths(&lit_lens)?,
                            HuffmanTree::from_lengths(&dist_lens)?,
                        )
                    } else {
                        let hlit = reader.read_bits(5)? as usize + 257;
                        let hdist = reader.read_bits(5)? as usize + 1;
                        let hclen = reader.read_bits(4)? as usize + 4;
                        let mut cl_lens = [0u8; 19];
                        for &slot in CL_ORDER.iter().take(hclen) {
                            cl_lens[slot] = reader.read_bits(3)? as u8;
                        }
                        let cl_tree = HuffmanTree::from_lengths(&cl_lens)?;
                        let total = hlit + hdist;
                        let mut all_lens = Vec::with_capacity(total);
                        while all_lens.len() < total {
                            let sym = cl_tree.decode(&mut reader)?;
                            match sym {
                                0..=15 => all_lens.push(sym as u8),
                                16 => {
                                    let prev = *all_lens.last().ok_or_else(|| {
                                        "Invalid DEFLATE repeat code at start".to_string()
                                    })?;
                                    let repeat = reader.read_bits(2)? as usize + 3;
                                    for _ in 0..repeat {
                                        all_lens.push(prev);
                                    }
                                }
                                17 => {
                                    let repeat = reader.read_bits(3)? as usize + 3;
                                    all_lens.extend(std::iter::repeat_n(0, repeat));
                                }
                                18 => {
                                    let repeat = reader.read_bits(7)? as usize + 11;
                                    all_lens.extend(std::iter::repeat_n(0, repeat));
                                }
                                _ => return Err("Invalid DEFLATE code-length symbol".into()),
                            }
                        }
                        if all_lens.len() != total {
                            return Err("DEFLATE code-length table overflow".into());
                        }
                        (
                            HuffmanTree::from_lengths(&all_lens[..hlit])?,
                            HuffmanTree::from_lengths(&all_lens[hlit..])?,
                        )
                    };

                    loop {
                        let sym = lit_tree.decode(&mut reader)? as usize;
                        if sym < 256 {
                            if out.len() >= expected_size {
                                return Err(
                                    "DEFLATE output exceeds expected PNG payload size".into()
                                );
                            }
                            out.push(sym as u8);
                        } else if sym == 256 {
                            break;
                        } else if sym <= 285 {
                            let len_idx = sym - 257;
                            let length =
                                LEN_BASE[len_idx] + reader.read_bits(LEN_EXTRA[len_idx])? as usize;
                            let dist_sym = dist_tree.decode(&mut reader)? as usize;
                            if dist_sym >= DIST_BASE.len() {
                                return Err("Invalid DEFLATE distance symbol".into());
                            }
                            let dist = DIST_BASE[dist_sym]
                                + reader.read_bits(DIST_EXTRA[dist_sym])? as usize;
                            if dist == 0 || dist > out.len() {
                                return Err("DEFLATE back-reference out of range".into());
                            }
                            if length > expected_size.saturating_sub(out.len()) {
                                return Err(
                                    "DEFLATE output exceeds expected PNG payload size".into()
                                );
                            }
                            for _ in 0..length {
                                let b = out[out.len() - dist];
                                out.push(b);
                            }
                        } else {
                            return Err("Invalid DEFLATE literal/length symbol".into());
                        }
                    }
                }
                _ => return Err("Reserved DEFLATE block type".into()),
            }
            if bfinal != 0 {
                break;
            }
        }

        let tail = reader.remaining_aligned_slice();
        if tail.len() < 4 {
            return Err("Missing trailing zlib Adler-32 checksum".into());
        }
        let stored_adler = u32::from_be_bytes([tail[0], tail[1], tail[2], tail[3]]);
        let computed_adler = adler32(&out);
        if stored_adler != computed_adler {
            return Err("Zlib Adler-32 checksum mismatch".into());
        }
        Ok(out)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    fn sample_telemetry(in_car: bool) -> LiveHudTelemetry {
        LiveHudTelemetry {
            health: 78,
            max_health: 100,
            in_car,
            passenger: false,
            speed_kmh: 77.25,
            speedometer_mph: true,
            car_gear: 3,
            car_rpm_norm: 0.82,
            player_pos: [0.0, 0.0, 0.0],
            player_yaw_rad: 0.0,
            radar_cars: vec![[0.0, 45.0], [35.0, -20.0]],
            traffic_blips: Vec::new(),
            subtitle_text: None,
            objective_text: None,
            mission_label: "MISE01".to_string(),
            camera_mode_label: "CHASE",
            fps_or_tick: 120,
            police_alert: PoliceAlertKind::None,
            police_progress: 0.0,
            weapon_label: None,
            weapon_ammo: None,
            weapon_holstered: true,
            headlights_on: false,
            is_night_mission: false,
            speed_limiter_on: false,
            mission_banner: None,
            objective_distance_m: None,
            pause_menu: None,
            options_menu: None,
            scene_selector: None,
            full_map_open: false,
            car_health: 100.0,
            car_damage_bar: None,
            car_fuel: 0.85,
            cash_usd: None,
            muzzle_flash_alpha: 0.0,
            damage_flash_alpha: 0.0,
            reloading: false,
            game_over: false,
            campaign_failed: false,
            mission_failure_text: None,
            status_toast: None,
            cutscene_letterbox: false,
            cutscene_fade_alpha: 0.0,
            cutscene_fade_color: 0,
            cutscene_overlay_texture: None,
            cutscene_overlay_opaque: false,
            rain_intensity: 0.0,
            exhaust_smoke_alpha: 0.0,
            particle_tick: 0,
            crosshair_spread: 0.0,
            crosshair_hit_flash: 0.0,
            engine_smoke_alpha: 0.0,
            ballistics_fx: crate::ballistics_fx::BallisticsFxState::default(),
            thrown_projectiles: Vec::new(),
            fire_zones: Vec::new(),
            explosions: Vec::new(),
            blood_splash_alpha: 0.0,
            hostile_blips: Vec::new(),
            medkit_blip: None,
            interaction_prompt: None,
            lockpick_progress: None,
            crouching: false,
            in_tram: false,
            chapter_banner: None,
            suppress_2d_world_fx: false,
            carcyclopedia: None,
            credits_screen: None,
            police_tier: 0,
            police_prompt: None,
            arrest_progress: 0.0,
            busted: false,
            championship_hud: None,
            race_route: None,
            vehicle_fire_warning_ms: None,
            sniper_scope_active: false,
            city_service_prompt: None,
        }
    }

    fn count_nonzero_alpha(rgba: &[u8], width: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
        let mut count = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
                if rgba[idx + 3] > 0 {
                    count += 1;
                }
            }
        }
        count
    }

    #[test]
    fn composite_hud_draws_expected_quadrants_without_panics_across_viewports() {
        let telemetry = sample_telemetry(true);

        // Edge cases: zero-sized and undersized buffers must never panic.
        let mut empty = Vec::new();
        composite_hud_rgba8(&mut empty, 0, 0, &telemetry);
        composite_hud_rgba8(&mut empty, 800, 600, &telemetry);

        for (w, h) in [(800u32, 600u32), (1280, 720), (64, 64)] {
            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8(&mut rgba, w, h, &telemetry);

            let mid_x = w / 2;
            let mid_y = h / 2;
            let top_left = count_nonzero_alpha(&rgba, w, 0, 0, mid_x, mid_y);
            let bottom_left = count_nonzero_alpha(&rgba, w, 0, mid_y, mid_x, h);
            let bottom_right = count_nonzero_alpha(&rgba, w, mid_x, mid_y, w, h);

            assert!(top_left > 0, "radar missing in top-left for {w}x{h}");
            assert!(
                bottom_left > 0,
                "health card missing in bottom-left for {w}x{h}"
            );
            assert!(
                bottom_right > 0,
                "speedometer missing in bottom-right for {w}x{h}"
            );

            // On full-sized viewports, the center of the screen remains clear.
            if w >= 800 {
                let center =
                    count_nonzero_alpha(&rgba, w, mid_x - 40, mid_y - 40, mid_x + 40, mid_y + 40);
                assert_eq!(center, 0, "HUD leaked into screen center for {w}x{h}");
            }
        }
    }

    #[test]
    fn on_foot_omits_speedometer_while_in_car_draws_it() {
        let (w, h) = (800u32, 600u32);
        let mut on_foot_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut in_car_rgba = vec![0u8; (w as usize) * (h as usize) * 4];

        composite_hud_rgba8(&mut on_foot_rgba, w, h, &sample_telemetry(false));
        composite_hud_rgba8(&mut in_car_rgba, w, h, &sample_telemetry(true));

        let on_foot_br = count_nonzero_alpha(&on_foot_rgba, w, w / 2, h / 2, w, h);
        let in_car_br = count_nonzero_alpha(&in_car_rgba, w, w / 2, h / 2, w, h);

        assert_eq!(
            on_foot_br, 0,
            "on-foot HUD must omit bottom-right speedometer"
        );
        assert!(
            in_car_br > 5_000,
            "in-car HUD must render analog speedometer dial (got {in_car_br} px)"
        );
    }

    #[test]
    fn passenger_keeps_seated_hud_without_driver_instruments() {
        let (w, h) = (800, 600);
        let mut hud = sample_telemetry(true);
        hud.weapon_holstered = false;
        hud.headlights_on = true;
        hud.speed_limiter_on = true;
        assert!(hud.show_vehicle_instruments());
        let driver = build_hud_overlay_vertices(&hud, [w, h]);
        hud.passenger = true;
        assert!(hud.in_car && !hud.show_vehicle_instruments());
        let passenger = build_hud_overlay_vertices(&hud, [w, h]);
        let frame = build_hud_overlay_texture(w, h, &hud);
        assert_eq!(count_nonzero_alpha(&frame.rgba, w, 400, 300, w, h), 0);
        assert_eq!(count_nonzero_alpha(&frame.rgba, w, 370, 270, 430, 330), 0);
        assert!(headlights_pill_geometry(w, h, &HudLayout::for_viewport(w, h), &hud).is_none());
        assert!(passenger.len() < driver.len());
        hud.in_car = false;
        hud.passenger = false;
        assert_eq!(
            passenger.len(),
            build_hud_overlay_vertices(&hud, [w, h]).len()
        );
        let on_foot = build_hud_overlay_texture(w, h, &hud);
        assert!(count_nonzero_alpha(&on_foot.rgba, w, 370, 270, 430, 330) > 0);
    }

    #[test]
    fn radar_blips_rotate_with_yaw_and_clip_inside_radar_circle() {
        let (w, h) = (800u32, 600u32);
        let layout = HudLayout::for_viewport(w, h);

        // One car due North (60m), one far-away car (5000m) that must clip out.
        let mut t0 = sample_telemetry(false);
        t0.player_pos = [0.0, 0.0, 0.0];
        t0.player_yaw_rad = 0.0;
        t0.radar_cars = vec![[0.0, 60.0], [0.0, 5000.0]];

        let mut t90 = t0.clone();
        t90.player_yaw_rad = FRAC_PI_2; // Player turns 90 deg clockwise (faces East).

        // Verify pure math rotation and clipping.
        let off0 = world_to_radar_offset(
            t0.player_pos,
            t0.player_yaw_rad,
            [0.0, 60.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .expect("nearby car must appear inside radar");
        assert!(off0[0].abs() < 1e-3 && off0[1] < -10.0);

        let off90 = world_to_radar_offset(
            t90.player_pos,
            t90.player_yaw_rad,
            [0.0, 60.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .expect("rotated nearby car must appear inside radar");
        // Facing East, due-North car lies directly to the player's LEFT (-X).
        assert!(off90[0] < -10.0 && off90[1].abs() < 1e-3);

        // Far car must clip completely outside the radar range.
        assert!(world_to_radar_offset(
            t0.player_pos,
            t0.player_yaw_rad,
            [0.0, 5000.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .is_none());

        // Verify rendered cyan blip pixels move from top half to left half and
        // never leak outside the outer radar disc.
        let mut rgba0 = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba90 = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba0, w, h, &t0);
        composite_hud_rgba8(&mut rgba90, w, h, &t90);

        let is_cyan_blip = |rgba: &[u8], x: i32, y: i32| -> bool {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            rgba[idx + 2] > 180 && rgba[idx + 1] > 170 && rgba[idx] < 130
        };

        let bx0 = (layout.radar_cx + off0[0]).round() as i32;
        let by0 = (layout.radar_cy + off0[1]).round() as i32;
        let bx90 = (layout.radar_cx + off90[0]).round() as i32;
        let by90 = (layout.radar_cy + off90[1]).round() as i32;

        assert!(
            is_cyan_blip(&rgba0, bx0, by0),
            "cyan blip expected at top for yaw=0"
        );
        assert!(
            !is_cyan_blip(&rgba90, bx0, by0),
            "old top blip location should clear after yaw rotation"
        );
        assert!(
            is_cyan_blip(&rgba90, bx90, by90),
            "cyan blip expected at left after 90-deg yaw"
        );

        // No cyan blip pixels anywhere outside the radar outer circle.
        for y in 0..(h / 2) {
            for x in 0..(w / 2) {
                let dx = x as f32 + 0.5 - layout.radar_cx;
                let dy = y as f32 + 0.5 - layout.radar_cy;
                if dx * dx + dy * dy > (layout.radar_outer_r + 2.0).powi(2) {
                    assert!(
                        !is_cyan_blip(&rgba0, x as i32, y as i32),
                        "blip pixel leaked outside radar at ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn build_hud_overlay_vertices_produces_finite_ndc_coords_and_valid_meshes() {
        let mut adversarial = sample_telemetry(true);
        adversarial.speed_kmh = f32::NAN;
        adversarial.car_rpm_norm = f32::INFINITY;
        adversarial.player_yaw_rad = f32::NEG_INFINITY;
        adversarial.radar_cars.push([f32::NAN, 10.0]);

        let quads_car = build_hud_overlay_vertices(&adversarial, [1280, 720]);
        let quads_foot = build_hud_overlay_vertices(&sample_telemetry(false), [1280, 720]);

        assert!(!quads_foot.is_empty());
        assert!(quads_car.len() > quads_foot.len());

        for quad in &quads_car {
            for p in quad.ndc_positions {
                assert!(p[0].is_finite() && p[1].is_finite());
                assert!((-1.5..=1.5).contains(&p[0]) && (-1.5..=1.5).contains(&p[1]));
            }
            for p in quad.pixel_positions {
                assert!(p[0].is_finite() && p[1].is_finite());
            }
            for c in quad.color {
                assert!(c.is_finite() && (0.0..=1.0).contains(&c));
            }
            let mesh = hud_quad_to_render_mesh(quad);
            assert_eq!(mesh.vertices.len(), 4);
            assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
            assert!(mesh.texture.is_none());
        }

        // Zero viewport returns empty list cleanly.
        assert!(build_hud_overlay_vertices(&adversarial, [0, 720]).is_empty());
    }

    #[test]
    fn png_round_trip_and_composite_hud_on_png_updates_screenshot() {
        let (w, h) = (320u32, 240u32);
        let base_rgba = [24u8, 28, 34, 255].repeat((w * h) as usize);
        let png_bytes = encode_rgba8_to_png_bytes(w, h, &base_rgba).unwrap();
        assert_eq!(&png_bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

        let temp_path = std::env::temp_dir().join(format!(
            "lhr_hud_overlay_test_{}_{}.png",
            std::process::id(),
            PI.to_bits()
        ));
        std::fs::write(&temp_path, &png_bytes).unwrap();

        let telemetry = sample_telemetry(true);
        composite_hud_on_png(&temp_path, &telemetry).unwrap();

        let updated_bytes = std::fs::read(&temp_path).unwrap();
        let _ = std::fs::remove_file(&temp_path);

        let (dw, dh, decoded) = decode_png_to_rgba8(&updated_bytes).unwrap();
        assert_eq!((dw, dh), (w, h));
        assert_eq!(decoded.len(), base_rgba.len());
        assert_ne!(
            decoded, base_rgba,
            "HUD composite must modify screenshot pixels"
        );
        // Center pixel stays untouched from the base scene color.
        let center_idx = (((h / 2) as usize) * (w as usize) + ((w / 2) as usize)) * 4;
        assert_eq!(&decoded[center_idx..center_idx + 4], &[24, 28, 34, 255]);
    }

    #[test]
    fn inflate_zlib_decodes_fixed_and_dynamic_huffman_streams() {
        // Real RFC 1950/1951 fixed-Huffman (btype=1) zlib stream for "hello hello hello!".
        let fixed: &[u8] = &[
            0x78, 0x9c, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0x8a, 0x00, 0x40,
            0xcc, 0x06, 0x9e,
        ];
        let out_fixed = png_codec::inflate_zlib(fixed, 18).unwrap();
        assert_eq!(out_fixed, b"hello hello hello!");

        // Real RFC 1950/1951 dynamic-Huffman (btype=2) zlib stream.
        let dynamic: &[u8] = &[
            0x78, 0x01, 0x05, 0xc1, 0xb1, 0x0a, 0xc2, 0x50, 0x0c, 0x05, 0xd0, 0x5f, 0xb9, 0xee,
            0x19, 0x14, 0x27, 0xdd, 0xb4, 0x4b, 0x0b, 0x05, 0x29, 0x0a, 0xce, 0x91, 0x06, 0x7d,
            0xbc, 0x34, 0x81, 0xbc, 0x68, 0xe9, 0xdf, 0x7b, 0xce, 0xe8, 0x2d, 0xd1, 0x0b, 0xff,
            0xc4, 0x70, 0x38, 0x1d, 0xf7, 0x67, 0x3c, 0x7c, 0x59, 0x36, 0x5c, 0xec, 0x2d, 0xea,
            0x84, 0x3b, 0x6b, 0x91, 0x28, 0xb8, 0x72, 0x10, 0xc6, 0x92, 0xa9, 0x82, 0x21, 0x59,
            0x37, 0x42, 0xf7, 0x29, 0xc6, 0xe9, 0xab, 0x11, 0x3a, 0xb1, 0x0c, 0x56, 0x0c, 0x4d,
            0xd9, 0x66, 0xc2, 0xd3, 0xa3, 0x36, 0x4c, 0x5f, 0x8e, 0x94, 0x20, 0xdc, 0xb8, 0xae,
            0xee, 0x33, 0xa1, 0xf7, 0x97, 0x57, 0xb1, 0x1d, 0x46, 0x6f, 0x89, 0x5e, 0xf8, 0x27,
            0x86, 0xc3, 0xe9, 0xb8, 0x3f, 0xe3, 0xe1, 0xcb, 0xb2, 0xe1, 0x62, 0x6f, 0x51, 0x27,
            0xdc, 0x59, 0x8b, 0x44, 0xc1, 0x95, 0x83, 0x30, 0x96, 0x4c, 0x15, 0x0c, 0xc9, 0xba,
            0x11, 0xba, 0x4f, 0x31, 0x4e, 0x5f, 0x8d, 0xd0, 0x89, 0x65, 0xb0, 0x62, 0x68, 0xca,
            0x36, 0x13, 0x9e, 0x1e, 0xb5, 0x61, 0xfa, 0x72, 0xa4, 0x04, 0xe1, 0xc6, 0x75, 0x75,
            0x9f, 0x09, 0xbd, 0xbf, 0xbc, 0x8a, 0xed, 0x30, 0x7a, 0x4b, 0xf4, 0xc2, 0x3f, 0x31,
            0x1c, 0x4e, 0xc7, 0xfd, 0x19, 0x0f, 0x5f, 0x96, 0x0d, 0x17, 0x7b, 0x8b, 0x3a, 0xe1,
            0xce, 0x5a, 0x24, 0x0a, 0xae, 0x1c, 0x84, 0xb1, 0x64, 0xaa, 0x60, 0x48, 0xd6, 0x8d,
            0xd0, 0x7d, 0x8a, 0x71, 0xfa, 0x6a, 0x84, 0x4e, 0x2c, 0x83, 0x15, 0x43, 0x53, 0xb6,
            0x99, 0xf0, 0xf4, 0xa8, 0x0d, 0xd3, 0x97, 0x23, 0x25, 0x08, 0x37, 0xae, 0xab, 0xfb,
            0x4c, 0xe8, 0xfd, 0xe5, 0x55, 0x6c, 0x87, 0x3f, 0x8c, 0xd9, 0x79, 0x5a,
        ];
        let expected_dyn =
            b"Lost Heaven 1930: Tommy Angelo, Salieri Bar, Little Italy, Chinatown, Central Island, Works Quarter, Oakwood, Hoboken! "
                .repeat(3);
        let out_dyn = png_codec::inflate_zlib(dynamic, expected_dyn.len()).unwrap();
        assert_eq!(out_dyn, expected_dyn);
    }

    #[test]
    fn struck_car_bar_draws_atlas_rows_on_foot_and_hides_with_the_indicator() {
        let frame = [34, 84, 125, 255];
        let damage = [211, 59, 39, 255];
        let tip = [232, 161, 41, 255];
        for width in [64, 256] {
            let mut atlas = make_solid_texture(width, 256, frame);
            let stride = width as usize;
            let pixels = atlas.rgba.as_chunks_mut::<4>().0;
            for row in pixels[24 * stride..48 * stride].chunks_mut(stride) {
                row[..stride / 2].fill(damage);
                row[stride / 2..].fill(tip);
            }
            let assets = MafiaHudAssets {
                int_hud: Some(atlas),
                ..Default::default()
            };
            let mut hud = sample_telemetry(false);
            let render = |hud: &LiveHudTelemetry, x: usize| {
                let image = build_hud_overlay_texture_with_assets(800, 600, hud, Some(&assets));
                let i = (580 * 800 + x) * 4;
                <[u8; 4]>::try_from(&image.rgba[i..i + 4]).unwrap()
            };
            assert_eq!(render(&hud, 385)[3], 0);
            hud.car_damage_bar = Some(0.5);
            assert_eq!(render(&hud, 397), damage);
            assert_eq!(render(&hud, 415), frame);
            hud.car_damage_bar = Some(1.0);
            assert_eq!(render(&hud, 415), tip);
            hud.car_damage_bar = Some(f32::NAN);
            assert_eq!(render(&hud, 385), frame);
            hud.car_damage_bar = None;
            assert_eq!(render(&hud, 415)[3], 0);
        }
    }

    #[test]
    fn overlay_texture_and_mesh_helpers_produce_valid_render_inputs() {
        let telemetry = sample_telemetry(true);
        let tex = Arc::new(build_hud_overlay_texture(640, 480, &telemetry));
        assert_eq!(tex.width, 640);
        assert_eq!(tex.height, 480);
        assert_eq!(tex.rgba.len(), 640 * 480 * 4);
        assert!(count_nonzero_alpha(&tex.rgba, 640, 0, 0, 320, 240) > 0);

        let mesh = build_hud_overlay_mesh([640.0, 480.0], Arc::clone(&tex));
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
        assert!(mesh.texture.is_some());
    }

    #[test]
    fn inflate_zlib_rejects_oversized_deflate_bomb_before_allocating() {
        // Real fixed-Huffman stream for "hello hello hello!" (18 bytes) fed
        // with expected_size=8 must fail cleanly without growing past 8 bytes.
        let fixed: &[u8] = &[
            0x78, 0x9c, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x90, 0x8a, 0x00, 0x40,
            0xcc, 0x06, 0x9e,
        ];
        let err = png_codec::inflate_zlib(fixed, 8).unwrap_err();
        assert!(err.contains("exceeds expected PNG payload size"), "{err}");

        // Stored block claiming 32 bytes when expected_size=4 must also fail.
        let mut stored = vec![0x78, 0x01, 0x01, 32, 0, !32u8, !0u8];
        stored.extend([0u8; 36]);
        let err_stored = png_codec::inflate_zlib(&stored, 4).unwrap_err();
        assert!(
            err_stored.contains("exceeds expected PNG payload size"),
            "{err_stored}"
        );
    }

    #[test]
    fn czech_and_latin1_diacritics_fold_to_nonempty_5x7_glyphs() {
        let pairs = [
            ('á', 'A'),
            ('Á', 'A'),
            ('č', 'C'),
            ('Č', 'C'),
            ('ď', 'D'),
            ('Ď', 'D'),
            ('é', 'E'),
            ('É', 'E'),
            ('ě', 'E'),
            ('Ě', 'E'),
            ('í', 'I'),
            ('Í', 'I'),
            ('ň', 'N'),
            ('Ň', 'N'),
            ('ó', 'O'),
            ('Ó', 'O'),
            ('ř', 'R'),
            ('Ř', 'R'),
            ('š', 'S'),
            ('Š', 'S'),
            ('ť', 'T'),
            ('Ť', 'T'),
            ('ú', 'U'),
            ('Ú', 'U'),
            ('ů', 'U'),
            ('Ů', 'U'),
            ('ý', 'Y'),
            ('Ý', 'Y'),
            ('ž', 'Z'),
            ('Ž', 'Z'),
            ('ä', 'A'),
            ('ö', 'O'),
            ('ü', 'U'),
            ('ł', 'L'),
            ('ñ', 'N'),
        ];
        for (diacritic, expected) in pairs {
            assert_eq!(fold_hud_char(diacritic), expected);
            assert_eq!(glyph_5x7(diacritic), glyph_5x7(expected));
            assert_ne!(
                glyph_5x7(diacritic),
                [0; 7],
                "glyph for {diacritic} must not be blank"
            );
        }

        // Authentic Czech Mafia subtitles must produce glyphs for every non-space character.
        for sample in ["Podzim 1930", "Přijď k baru, Tommy!", "Co se děje?"] {
            for ch in sample.chars() {
                if !ch.is_whitespace() {
                    assert_ne!(
                        glyph_5x7(ch),
                        [0; 7],
                        "character '{ch}' in '{sample}' rendered as missing glyph"
                    );
                }
            }
        }
    }

    #[test]
    fn subtitle_bar_renders_bottom_center_and_wraps_two_lines() {
        let base = sample_telemetry(true);
        let mut with_sub = base.clone();
        with_sub.subtitle_text = Some(
            "Podzim 1930 — Přijď k baru u Salieriho, Tommy, čeká tě nová zakázka v Little Italy!"
                .into(),
        );

        let wrapped = wrap_hud_lines(with_sub.subtitle_text.as_deref().unwrap(), 32, 2);
        assert_eq!(wrapped.len(), 2);
        assert!(wrapped[0].chars().count() <= 32);
        assert!(wrapped[1].chars().count() <= 32);
        assert!(wrapped[1].ends_with("..."));

        for (w, h) in [(1280u32, 720u32), (800, 600), (64, 64)] {
            let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
            let mut rgba_sub = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8(&mut rgba_none, w, h, &base);
            composite_hud_rgba8(&mut rgba_sub, w, h, &with_sub);
            assert_ne!(rgba_none, rgba_sub, "subtitle bar missing at {w}x{h}");

            // Bottom-center band must have opaque pixels when subtitle is present
            // and remain clear when subtitle is absent on standard viewports.
            if w >= 800 {
                let cx0 = w / 2 - 40;
                let cx1 = w / 2 + 40;
                let by0 = h - 72;
                let by1 = h - 12;
                assert_eq!(
                    count_nonzero_alpha(&rgba_none, w, cx0, by0, cx1, by1),
                    0,
                    "bottom-center should stay empty without subtitle"
                );
                assert!(
                    count_nonzero_alpha(&rgba_sub, w, cx0, by0, cx1, by1) > 200,
                    "bottom-center subtitle bar should render visibly at {w}x{h}"
                );
            }
        }

        // GPU quad builder also emits subtitle bar quads only when present.
        let quads_none = build_hud_overlay_vertices(&base, [1280, 720]);
        let quads_sub = build_hud_overlay_vertices(&with_sub, [1280, 720]);
        assert_eq!(quads_sub.len(), quads_none.len() + 2);
    }

    #[test]
    fn objective_card_renders_top_right_only_when_present() {
        let base = sample_telemetry(false);
        let mut with_obj = base.clone();
        with_obj.objective_text = Some("Přijď k baru a promluv si se Salierim.".into());

        for (w, h) in [(1280u32, 720u32), (800, 600), (64, 64)] {
            let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
            let mut rgba_obj = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8(&mut rgba_none, w, h, &base);
            composite_hud_rgba8(&mut rgba_obj, w, h, &with_obj);

            let tr_none = count_nonzero_alpha(&rgba_none, w, w / 2, 0, w, h / 2);
            let tr_obj = count_nonzero_alpha(&rgba_obj, w, w / 2, 0, w, h / 2);
            assert_eq!(tr_none, 0, "top-right must stay clear without objective");
            assert!(
                tr_obj > 0,
                "top-right objective card must render at {w}x{h}"
            );
        }

        let quads_none = build_hud_overlay_vertices(&base, [1280, 720]);
        let quads_obj = build_hud_overlay_vertices(&with_obj, [1280, 720]);
        assert!(quads_obj.len() >= quads_none.len() + 2);
    }

    #[test]
    fn traffic_blips_render_warm_amber_inside_radar_and_clip_outside() {
        let (w, h) = (800u32, 600u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut base = sample_telemetry(false);
        base.radar_cars.clear();
        let mut with_traffic = base.clone();
        // One traffic car due East (60m) and one far away (4000m) that must clip.
        with_traffic.traffic_blips = vec![
            RadarBlip {
                world_xz: [60.0, 0.0],
                kind: RadarBlipKind::TrafficCar,
            },
            RadarBlip {
                world_xz: [4000.0, 0.0],
                kind: RadarBlipKind::TrafficCar,
            },
        ];

        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_traffic = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);
        composite_hud_rgba8(&mut rgba_traffic, w, h, &with_traffic);

        let off = world_to_radar_offset(
            with_traffic.player_pos,
            with_traffic.player_yaw_rad,
            [60.0, 0.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .expect("nearby traffic car must project inside radar");
        let bx = (layout.radar_cx + off[0]).round() as usize;
        let by = (layout.radar_cy + off[1]).round() as usize;
        let idx = (by * (w as usize) + bx) * 4;
        // Warm amber dot: strong red, medium green, lower blue.
        assert!(
            rgba_traffic[idx] > 160
                && rgba_traffic[idx + 1] > 100
                && rgba_traffic[idx] > rgba_traffic[idx + 2] + 80,
            "expected warm-amber traffic blip at ({bx}, {by}), got {:?}",
            &rgba_traffic[idx..idx + 4]
        );
        assert_ne!(
            &rgba_base[idx..idx + 4],
            &rgba_traffic[idx..idx + 4],
            "traffic blip must alter radar pixel"
        );

        // GPU quad builder emits exactly 1 quad for the in-range traffic blip (skipping the 4000m one).
        let quads_base = build_hud_overlay_vertices(&base, [w, h]);
        let quads_traffic = build_hud_overlay_vertices(&with_traffic, [w, h]);
        assert_eq!(quads_traffic.len(), quads_base.len() + 1);
    }

    #[test]
    fn resolve_staged_subtitles_and_objectives_decodes_czech_textdb() {
        // Build a valid binary Mafia textdb image containing Windows-1250 Czech strings:
        // - 7200: "Podzim 1930"
        // - 1960001: "Přijď k baru" (CP1250: ř=0xF8, ď=0xEF)
        let entry_7200: &[u8] = b"Podzim 1930\0";
        let entry_obj: &[u8] = &[
            b'P', 0xF8, b'i', b'j', 0xEF, b' ', b'k', b' ', b'b', b'a', b'r', b'u', 0,
        ];
        let count = 2u32;
        let table_end = 8 + (count as usize) * 8;
        let off_0 = table_end as u32;
        let off_1 = (table_end + entry_7200.len()) as u32;
        let mut raw = Vec::new();
        raw.extend_from_slice(&count.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&7200u32.to_le_bytes());
        raw.extend_from_slice(&off_0.to_le_bytes());
        raw.extend_from_slice(&1_960_001u32.to_le_bytes());
        raw.extend_from_slice(&off_1.to_le_bytes());
        raw.extend_from_slice(entry_7200);
        raw.extend_from_slice(entry_obj);

        let db = lhr_assets::parse_text_db(&raw).expect("parse Czech textdb");
        let lookup: &dyn HudTextLookup = &db;

        assert_eq!(
            resolve_staged_subtitle(&[StagedSubtitle::Simple(7200)], Some(lookup)),
            Some("Podzim 1930".to_string())
        );
        assert_eq!(
            resolve_staged_objective(&[1_960_001], Some(lookup)),
            Some("Přijď k baru".to_string())
        );
        assert_eq!(resolve_staged_subtitle(&[], Some(lookup)), None);
        assert_eq!(
            resolve_staged_subtitle(&[StagedSubtitle::Simple(7200)], None),
            None
        );
        assert_eq!(resolve_staged_objective(&[999_999], Some(lookup)), None);
    }

    #[test]
    fn wrap_hud_lines_caps_multi_paragraph_text_and_appends_ellipsis() {
        // 3+ `$`-delimited subtitle paragraphs must cap strictly at 2 lines with ellipsis.
        let sub_lines = wrap_hud_lines("First line$Second line$Third line$Fourth line", 28, 2);
        assert_eq!(sub_lines.len(), 2);
        assert_eq!(sub_lines[0], "First line");
        assert!(
            sub_lines[1].ends_with("...") && sub_lines[1].chars().count() <= 28,
            "expected ellipsis on capped subtitle line: {:?}",
            sub_lines
        );

        // 4+ `$`-delimited objective paragraphs (including a long final paragraph) must cap at 3 lines.
        let obj_lines = wrap_hud_lines(
            "Step one$Step two$Step three$VeryLongUnbrokenOverflowParagraphToken",
            20,
            3,
        );
        assert_eq!(obj_lines.len(), 3);
        assert_eq!(obj_lines[0], "Step one");
        assert_eq!(obj_lines[1], "Step two");
        assert!(
            obj_lines[2].ends_with("...") && obj_lines[2].chars().count() <= 20,
            "expected ellipsis on capped objective line: {:?}",
            obj_lines
        );
    }

    #[test]
    fn railway_tram_blips_render_steel_blue_diamonds_inside_radar_and_clip_outside() {
        let (w, h) = (800u32, 600u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut base = sample_telemetry(false);
        base.radar_cars.clear();

        let mut with_tram = base.clone();
        // One tram 55m due West (-X) inside range, one tram 5000m away that must clip.
        with_tram.traffic_blips = vec![
            RadarBlip {
                world_xz: [-55.0, 0.0],
                kind: RadarBlipKind::RailwayTram,
            },
            RadarBlip {
                world_xz: [-5000.0, 0.0],
                kind: RadarBlipKind::RailwayTram,
            },
        ];

        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_tram = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);
        composite_hud_rgba8(&mut rgba_tram, w, h, &with_tram);

        let off = world_to_radar_offset(
            with_tram.player_pos,
            with_tram.player_yaw_rad,
            [-55.0, 0.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .expect("nearby railway tram must project inside radar");
        let bx = (layout.radar_cx + off[0]).round() as usize;
        let by = (layout.radar_cy + off[1]).round() as usize;
        let idx = (by * (w as usize) + bx) * 4;

        // Crisp steel-blue [90, 175, 245]: strong blue > green > red.
        let px = &rgba_tram[idx..idx + 4];
        assert!(
            px[2] > 210 && px[1] > 140 && px[0] < 130 && px[2] > px[1] && px[1] > px[0],
            "expected steel-blue tram diamond pixel at ({bx}, {by}), got {px:?}"
        );
        assert_ne!(
            &rgba_base[idx..idx + 4],
            px,
            "railway tram blip must alter radar pixel"
        );

        // Diamond shape check: axial tip (+2, 0) stays visibly steel-blue while outer corner (+2, +2) stays dark.
        let axial_idx = (by * (w as usize) + (bx + 2)) * 4;
        let corner_idx = ((by + 2) * (w as usize) + (bx + 2)) * 4;
        let axial_px = &rgba_tram[axial_idx..axial_idx + 4];
        assert!(
            axial_px[2] > 140 && axial_px[2] > axial_px[1] && axial_px[1] > axial_px[0],
            "expected steel-blue diamond tip at (+2, 0), got {axial_px:?}"
        );
        assert!(
            rgba_tram[corner_idx + 2] < 80,
            "expected diamond corner (+2, +2) outside inner steel-blue fill, got {:?}",
            &rgba_tram[corner_idx..corner_idx + 4]
        );

        // GPU quad builder emits border + fill diamond quads for the in-range tram only.
        let quads_base = build_hud_overlay_vertices(&base, [w, h]);
        let quads_tram = build_hud_overlay_vertices(&with_tram, [w, h]);
        assert_eq!(quads_tram.len(), quads_base.len() + 2);
    }

    #[test]
    fn police_alert_speeding_and_wanted_render_distinct_top_center_badges() {
        let (w, h) = (800u32, 600u32);
        let base = sample_telemetry(true);

        let mut speeding = base.clone();
        speeding.police_alert = PoliceAlertKind::Speeding;
        speeding.police_progress = 0.65;

        let mut wanted = base.clone();
        wanted.police_alert = PoliceAlertKind::Wanted;
        wanted.police_progress = 0.85;

        let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_speed = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_wanted = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_none, w, h, &base);
        composite_hud_rgba8(&mut rgba_speed, w, h, &speeding);
        composite_hud_rgba8(&mut rgba_wanted, w, h, &wanted);

        // Top-center region must stay clear when PoliceAlertKind::None.
        let tc_x0 = w / 2 - 90;
        let tc_x1 = w / 2 + 90;
        let tc_y0 = 10;
        let tc_y1 = 60;
        assert_eq!(
            count_nonzero_alpha(&rgba_none, w, tc_x0, tc_y0, tc_x1, tc_y1),
            0,
            "top-center must stay clear when police_alert is None"
        );
        assert!(
            count_nonzero_alpha(&rgba_speed, w, tc_x0, tc_y0, tc_x1, tc_y1) > 2_000,
            "Speeding badge must render visibly in top-center"
        );
        assert!(
            count_nonzero_alpha(&rgba_wanted, w, tc_x0, tc_y0, tc_x1, tc_y1) > 2_000,
            "Wanted badge must render visibly in top-center"
        );
        assert_ne!(
            rgba_speed, rgba_wanted,
            "Speeding and Wanted badges must render distinct pixels"
        );

        // Adversarial non-finite police_progress and tiny viewports must never panic.
        let mut adversarial = wanted.clone();
        adversarial.police_progress = f32::NAN;
        for (vw, vh) in [(64u32, 64u32), (16, 16), (1, 1)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &adversarial);
            let quads = build_hud_overlay_vertices(&adversarial, [vw, vh]);
            for q in &quads {
                for p in q.ndc_positions {
                    assert!(p[0].is_finite() && p[1].is_finite());
                }
            }
        }

        // GPU quad builder emits additional quads for active police alert.
        let quads_none = build_hud_overlay_vertices(&base, [w, h]);
        let quads_wanted = build_hud_overlay_vertices(&wanted, [w, h]);
        assert!(quads_wanted.len() >= quads_none.len() + 4);
    }

    #[test]
    fn weapon_card_renders_drawn_ammo_vs_holstered_without_colliding_with_subtitles_or_radar() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut base = sample_telemetry(false);
        base.subtitle_text = Some("Podzim 1930 — Přijď k baru, Tommy!".into());

        let mut holstered = base.clone();
        holstered.weapon_label = Some("COLT 1911".into());
        holstered.weapon_ammo = Some((7, 42));
        holstered.weapon_holstered = true;

        let mut drawn = holstered.clone();
        drawn.weapon_label = Some("THOMPSON 1928".into());
        drawn.weapon_ammo = Some((50, 150));
        drawn.weapon_holstered = false;

        let wpn_geom = weapon_card_geometry(w, h, &layout, &drawn)
            .expect("weapon card geometry expected when weapon_label is Some");
        let sub_geom =
            subtitle_bar_geometry(w, h, &layout, &drawn).expect("subtitle bar geometry expected");

        assert_eq!(wpn_geom.status_text, "50 / 150");
        assert_eq!(
            weapon_card_geometry(w, h, &layout, &holstered)
                .unwrap()
                .status_text,
            "POUZDRO"
        );

        // Verify strict non-overlap with radar (above), health card (below), and subtitle bar.
        let radar_bottom = layout.radar_cy + layout.radar_outer_r;
        assert!(
            wpn_geom.y > radar_bottom,
            "weapon card ({}) must sit below radar bottom ({radar_bottom})",
            wpn_geom.y
        );
        assert!(
            wpn_geom.y + wpn_geom.h < layout.card_y,
            "weapon card bottom ({}) must sit above health card top ({})",
            wpn_geom.y + wpn_geom.h,
            layout.card_y
        );
        let overlaps_sub_x =
            wpn_geom.x < sub_geom.x + sub_geom.w && wpn_geom.x + wpn_geom.w > sub_geom.x;
        let overlaps_sub_y =
            wpn_geom.y < sub_geom.y + sub_geom.h && wpn_geom.y + wpn_geom.h > sub_geom.y;
        assert!(
            !(overlaps_sub_x && overlaps_sub_y),
            "weapon card must not overlap subtitle bar"
        );

        // Also check non-overlap on 800x600 viewport.
        let layout_800 = HudLayout::for_viewport(800, 600);
        let wpn_800 = weapon_card_geometry(800, 600, &layout_800, &drawn).unwrap();
        let sub_800 = subtitle_bar_geometry(800, 600, &layout_800, &drawn).unwrap();
        assert!(wpn_800.y > layout_800.radar_cy + layout_800.radar_outer_r);
        assert!(wpn_800.y + wpn_800.h < layout_800.card_y);
        assert!(
            !(wpn_800.x < sub_800.x + sub_800.w
                && wpn_800.x + wpn_800.w > sub_800.x
                && wpn_800.y < sub_800.y + sub_800.h
                && wpn_800.y + wpn_800.h > sub_800.y),
            "weapon card must not overlap subtitle bar at 800x600"
        );

        // Render and verify drawn vs holstered produce visibly distinct bottom-left pixels.
        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_holstered = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_drawn = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);
        composite_hud_rgba8(&mut rgba_holstered, w, h, &holstered);
        composite_hud_rgba8(&mut rgba_drawn, w, h, &drawn);

        let rx0 = wpn_geom.x.floor() as u32;
        let ry0 = wpn_geom.y.floor() as u32;
        let rx1 = (wpn_geom.x + wpn_geom.w).ceil() as u32;
        let ry1 = (wpn_geom.y + wpn_geom.h).ceil() as u32;
        assert_eq!(count_nonzero_alpha(&rgba_base, w, rx0, ry0, rx1, ry1), 0);
        assert!(count_nonzero_alpha(&rgba_holstered, w, rx0, ry0, rx1, ry1) > 4_000);
        assert!(count_nonzero_alpha(&rgba_drawn, w, rx0, ry0, rx1, ry1) > 4_000);
        assert_ne!(
            rgba_holstered, rgba_drawn,
            "drawn ammo card and holstered card must differ visually"
        );

        let quads_base = build_hud_overlay_vertices(&base, [w, h]);
        let quads_drawn = build_hud_overlay_vertices(&drawn, [w, h]);
        assert_eq!(quads_drawn.len(), quads_base.len() + 3);
    }

    #[test]
    fn headlights_pill_renders_beside_speedometer_only_when_in_car_and_on() {
        let (w, h) = (800u32, 600u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut car_off = sample_telemetry(true);
        car_off.headlights_on = false;

        let mut car_on = car_off.clone();
        car_on.headlights_on = true;

        let mut foot_on = sample_telemetry(false);
        foot_on.headlights_on = true;

        assert!(headlights_pill_geometry(w, h, &layout, &car_off).is_none());
        assert!(headlights_pill_geometry(w, h, &layout, &foot_on).is_none());
        let pill = headlights_pill_geometry(w, h, &layout, &car_on)
            .expect("headlights pill expected when in_car && headlights_on");

        // Positioned right beside (to the left of) the speedometer dial.
        assert!(
            pill.x + pill.w < layout.speedo_cx - layout.speedo_outer_r,
            "headlights pill must sit neatly to the left of the speedometer dial"
        );

        let mut rgba_off = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_on = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_foot = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_off, w, h, &car_off);
        composite_hud_rgba8(&mut rgba_on, w, h, &car_on);
        composite_hud_rgba8(&mut rgba_foot, w, h, &foot_on);

        let px0 = pill.x.floor() as u32;
        let py0 = pill.y.floor() as u32;
        let px1 = (pill.x + pill.w).ceil() as u32;
        let py1 = (pill.y + pill.h).ceil() as u32;
        assert_eq!(count_nonzero_alpha(&rgba_off, w, px0, py0, px1, py1), 0);
        assert_eq!(count_nonzero_alpha(&rgba_foot, w, px0, py0, px1, py1), 0);
        assert!(
            count_nonzero_alpha(&rgba_on, w, px0, py0, px1, py1) > 800,
            "headlights pill must render visibly beside speedometer"
        );

        let quads_off = build_hud_overlay_vertices(&car_off, [w, h]);
        let quads_on = build_hud_overlay_vertices(&car_on, [w, h]);
        assert_eq!(quads_on.len(), quads_off.len() + 3);
    }

    #[test]
    fn radar_objective_and_pursuer_blips_render_distinct_gold_and_crimson_pixels() {
        let (w, h) = (800u32, 600u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut base = sample_telemetry(true);
        base.radar_cars.clear();
        base.traffic_blips.clear();

        // Objective north-west of player, Pursuer south-east of player (both inside radar range).
        let obj_xz = [-45.0, 45.0];
        let pursuer_xz = [45.0, -45.0];

        let mut with_contacts = base.clone();
        with_contacts.traffic_blips = vec![
            RadarBlip {
                world_xz: obj_xz,
                kind: RadarBlipKind::Objective,
            },
            RadarBlip {
                world_xz: pursuer_xz,
                kind: RadarBlipKind::Pursuer,
            },
        ];

        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_contacts = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);
        composite_hud_rgba8(&mut rgba_contacts, w, h, &with_contacts);

        let [obj_ox, obj_oy] = world_to_radar_offset(
            with_contacts.player_pos,
            with_contacts.player_yaw_rad,
            obj_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .expect("objective blip should map inside radar");
        let [pur_ox, pur_oy] = world_to_radar_offset(
            with_contacts.player_pos,
            with_contacts.player_yaw_rad,
            pursuer_xz,
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .expect("pursuer blip should map inside radar");

        let obj_cx = (layout.radar_cx + obj_ox).round() as i32;
        let obj_cy = (layout.radar_cy + obj_oy).round() as i32;
        let pur_cx = (layout.radar_cx + pur_ox).round() as i32;
        let pur_cy = (layout.radar_cy + pur_oy).round() as i32;

        // Inspect patches around each blip center for distinct gold vs crimson pixels.
        let mut gold_pixels = 0usize;
        for dy in -4..=4 {
            for dx in -4..=4 {
                let px = (obj_cx + dx) as usize;
                let py = (obj_cy + dy) as usize;
                let idx = (py * (w as usize) + px) * 4;
                let [r, g, b, a] = [
                    rgba_contacts[idx],
                    rgba_contacts[idx + 1],
                    rgba_contacts[idx + 2],
                    rgba_contacts[idx + 3],
                ];
                if a > 200 && r >= 220 && g >= 180 && b <= 120 {
                    gold_pixels += 1;
                }
            }
        }

        let mut crimson_pixels = 0usize;
        for dy in -5..=5 {
            for dx in -5..=5 {
                let px = (pur_cx + dx) as usize;
                let py = (pur_cy + dy) as usize;
                let idx = (py * (w as usize) + px) * 4;
                let [r, g, b, a] = [
                    rgba_contacts[idx],
                    rgba_contacts[idx + 1],
                    rgba_contacts[idx + 2],
                    rgba_contacts[idx + 3],
                ];
                if a > 200 && r >= 200 && g <= 90 && b <= 90 {
                    crimson_pixels += 1;
                }
            }
        }

        assert!(
            gold_pixels >= 6,
            "expected distinct gold diamond pixels for Objective blip, got {gold_pixels}"
        );
        assert!(
            crimson_pixels >= 8,
            "expected distinct crimson dot pixels for Pursuer blip, got {crimson_pixels}"
        );

        let quads_base = build_hud_overlay_vertices(&base, [w, h]);
        let quads_contacts = build_hud_overlay_vertices(&with_contacts, [w, h]);
        assert_eq!(
            quads_contacts.len(),
            quads_base.len() + 4,
            "Objective (2 diamond quads) + Pursuer (2 ring/dot quads) should add 4 quads"
        );
    }

    #[test]
    fn mission_banner_and_objective_distance_render_cleanly() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut base = sample_telemetry(true);
        base.objective_text = Some("DOJED DO SALIERIHO BARU".to_string());
        base.objective_distance_m = None;
        base.mission_banner = None;

        let mut upgraded = base.clone();
        upgraded.objective_distance_m = Some(142.4);
        upgraded.mission_banner = Some("PRONASLEDOVANI MORELLOVYCH GANGSTERU".to_string());

        // Objective card geometry must append "(142 m)" cleanly.
        let obj_geom = objectives::card_geometry(w, h, &layout, &upgraded, None)
            .expect("objective card expected");
        let joined = obj_geom.lines.join(" ");
        assert!(
            joined.contains("(142 m)"),
            "expected '(142 m)' in objective card lines, got '{joined}'"
        );

        // Mission banner must sit in top-center without colliding with radar or objective card.
        let banner_geom =
            mission_banner_geometry(w, h, &layout, &upgraded).expect("mission banner expected");
        assert!(banner_geom.x > layout.radar_cx + layout.radar_outer_r);
        assert!(banner_geom.x + banner_geom.w < obj_geom.x);

        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_upgraded = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);
        composite_hud_rgba8(&mut rgba_upgraded, w, h, &upgraded);

        let bx0 = banner_geom.x.floor() as u32;
        let by0 = banner_geom.y.floor() as u32;
        let bx1 = (banner_geom.x + banner_geom.w).ceil() as u32;
        let by1 = (banner_geom.y + banner_geom.h).ceil() as u32;
        assert_eq!(count_nonzero_alpha(&rgba_base, w, bx0, by0, bx1, by1), 0);
        assert!(
            count_nonzero_alpha(&rgba_upgraded, w, bx0, by0, bx1, by1) > 4_000,
            "mission banner should render visibly in top-center"
        );
        assert_ne!(
            rgba_base, rgba_upgraded,
            "upgraded HUD with mission banner + distance must differ from baseline"
        );

        // GPU overlay texture path must also render cleanly.
        let tex = build_hud_overlay_texture(w, h, &upgraded);
        assert_eq!(tex.width, w);
        assert_eq!(tex.height, h);
        assert!(count_nonzero_alpha(&tex.rgba, w, bx0, by0, bx1, by1) > 4_000);
    }

    #[test]
    fn pause_menu_and_scene_selector_overlays_render_cleanly_at_hd_and_sd() {
        let pause = PauseMenuOverlay::czech_default(1);
        assert_eq!(pause.title, "HRA POZASTAVENA");
        assert_eq!(
            pause.items,
            vec![
                "Pokračovat",
                "Uložit hru",
                "Načíst hru",
                "Nastavení",
                "Restartovat misi",
                "Hlavní menu",
                "Konec"
            ]
        );
        assert_eq!(pause.selected_index, 1);
        assert_eq!(
            pause.footer_hint,
            "SIPKY: VYBER  |  ENTER: POTVRDIT  |  ESC: ZPET"
        );

        let scene_items: Vec<String> = (1..=18)
            .map(|i| format!("{i:02}. MISE {i:02} - LOST HEAVEN"))
            .collect();
        let selector = SceneSelectorOverlay {
            title: "VYBER SCENY".to_string(),
            items: scene_items,
            selected_index: 14,
            footer_hint: "SIPKY: VYBER  |  ENTER: SPUSTIT  |  ESC: ZPET".to_string(),
        };

        for (w, h) in [(1280u32, 720u32), (640, 360)] {
            let mut pause_hud = sample_telemetry(true);
            pause_hud.pause_menu = Some(pause.clone());
            let mut rgba_pause = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8(&mut rgba_pause, w, h, &pause_hud);

            // Center modal area must be solidly drawn.
            let center_alpha = count_nonzero_alpha(
                &rgba_pause,
                w,
                w / 2 - 40,
                h / 2 - 30,
                w / 2 + 40,
                h / 2 + 30,
            );
            assert!(
                center_alpha >= 4_800,
                "pause menu modal should cover screen center at {w}x{h}"
            );

            let mut selector_hud = sample_telemetry(false);
            selector_hud.scene_selector = Some(selector.clone());
            let geom = modal_menu_geometry(
                w,
                h,
                &selector.title,
                &selector.items,
                selector.selected_index,
                &selector.footer_hint,
            );
            assert!(
                geom.visible_rows <= MAX_VISIBLE_MODAL_ITEMS && geom.visible_rows >= 1,
                "18-item scene selector must use scrollable window (<=10 rows), got {}",
                geom.visible_rows
            );
            assert!(
                geom.scroll_start <= selector.selected_index
                    && selector.selected_index < geom.scroll_start + geom.visible_rows,
                "selected item {} must stay inside scroll window {}..{}",
                selector.selected_index,
                geom.scroll_start,
                geom.scroll_start + geom.visible_rows
            );
            assert!(
                geom.x >= 0.0
                    && geom.y >= 0.0
                    && geom.x + geom.w <= w as f32 + 0.5
                    && geom.y + geom.h <= h as f32 + 0.5,
                "scene selector modal must fit cleanly inside {w}x{h}"
            );

            let mut rgba_selector = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8(&mut rgba_selector, w, h, &selector_hud);
            let sel_center_alpha = count_nonzero_alpha(
                &rgba_selector,
                w,
                w / 2 - 40,
                h / 2 - 30,
                w / 2 + 40,
                h / 2 + 30,
            );
            assert!(
                sel_center_alpha >= 4_800,
                "scene selector modal should cover screen center at {w}x{h}"
            );
            assert_ne!(rgba_pause, rgba_selector);
        }
    }

    fn make_solid_texture(w: u32, h: u32, rgba_px: [u8; 4]) -> lhr_assets::Texture {
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            *px = rgba_px;
        }
        lhr_assets::Texture {
            width: w,
            height: h,
            rgba,
        }
    }

    fn synthetic_czech_bitmap_font() -> MafiaBitmapFont {
        // 16x16 white atlas: left half = base glyph (1), right half top = combining accent (2).
        let w = 16u32;
        let h = 16u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..8 {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        for y in 0..4 {
            for x in 8..16 {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let mut glyphs = vec![
            lhr_assets::FontGlyph {
                u_left: 0.0,
                v_top: 0.0,
                u_right: 0.0,
                width: 0.0,
            };
            256
        ];
        glyphs[1] = lhr_assets::FontGlyph {
            u_left: 0.0,
            v_top: 0.0,
            u_right: 0.5,
            width: 0.5,
        };
        glyphs[2] = lhr_assets::FontGlyph {
            u_left: 0.5,
            v_top: 0.0,
            u_right: 1.0,
            width: 0.5,
        };
        let mut language_map = [0u16; 256];
        for (byte, slot) in language_map.iter_mut().enumerate() {
            if (0x21..0x80).contains(&byte) {
                *slot = 1;
            } else if byte >= 0x80 {
                // All Windows-1250 Czech accented characters map to base glyph 1 + accent glyph 2.
                *slot = 1 | (2 << 8);
            }
        }
        MafiaBitmapFont {
            metrics: lhr_assets::FontMetrics {
                raw_header: [0; 28],
                height_scale: 1.0,
                width_scale: 1.0,
                uv_height: 1.0,
                tracking: 0.0,
                baseline: 0.0,
                glyphs,
            },
            atlas: lhr_assets::Texture {
                width: w,
                height: h,
                rgba,
            },
            language_map,
        }
    }

    pub(super) fn synthetic_hud_assets() -> MafiaHudAssets {
        let font = synthetic_czech_bitmap_font();
        MafiaHudAssets {
            int_hud: Some(make_solid_texture(16, 16, [180, 150, 90, 255])),
            tachometer_day: Some(make_solid_texture(32, 32, [214, 198, 164, 255])),
            tachometer_night: Some(make_solid_texture(32, 32, [34, 78, 56, 255])),
            tachometer_day_mph: None,
            tachometer_night_mph: None,
            fuel_warning: None,
            icons_day: None,
            icons_night: None,
            numbers: None,
            police_icons: Some(make_solid_texture(16, 16, [44, 118, 224, 255])),
            radar_clip: None,
            city_map: Some(make_solid_texture(32, 32, [186, 168, 132, 255])),
            menu_paper: Some(make_solid_texture(32, 32, [232, 214, 176, 255])),
            menu_header: None,
            font_hud: Some(font.clone()),
            font_menu: Some(font.clone()),
            font_title: Some(font),
        }
    }

    #[test]
    fn composite_hud_with_assets_renders_speedo_day_night_radar_map_police_and_czech_subtitles() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);
        let assets = synthetic_hud_assets();

        let mut day = sample_telemetry(true);
        day.speed_kmh = 84.0;
        day.speed_limiter_on = true;
        day.is_night_mission = false;
        day.police_alert = PoliceAlertKind::Wanted;
        day.police_progress = 0.65;
        day.subtitle_text = Some("Příliš žluťoučký kůň úpěl ďábelské ódy!".to_string());
        day.objective_text = Some("Dojeď do Salieriho baru přes Čínskou čtvrť".to_string());
        day.mission_banner = Some("ÚTĚK PŘED POLICIÍ".to_string());
        day.weapon_label = Some("Colt 1911".to_string());
        day.weapon_ammo = Some((7, 21));
        day.weapon_holstered = false;

        let mut night = day.clone();
        night.is_night_mission = true;

        let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_day = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_night = vec![0u8; (w as usize) * (h as usize) * 4];

        composite_hud_rgba8(&mut rgba_fallback, w, h, &day);
        composite_hud_rgba8_with_assets(&mut rgba_day, w, h, &day, Some(&assets));
        composite_hud_rgba8_with_assets(&mut rgba_night, w, h, &night, Some(&assets));

        // Real assets must visibly differ from procedural fallback, and day vs night dials must differ.
        assert_ne!(rgba_day, rgba_fallback);
        assert_ne!(rgba_day, rgba_night);

        // Radar disc center area should contain warm Lost Heaven map pixels from `city_map`.
        let rx = (layout.radar_cx + 12.0).round() as usize;
        let ry = (layout.radar_cy + 12.0).round() as usize;
        let r_idx = (ry * (w as usize) + rx) * 4;
        assert!(
            rgba_day[r_idx] > 120 && rgba_day[r_idx + 1] > 100 && rgba_day[r_idx + 3] > 200,
            "expected warm 0mapar.bmp street map pixel in radar disc, got {:?}",
            &rgba_day[r_idx..r_idx + 4]
        );

        // Speedometer day (ivory dial) vs night (green illuminated dial) should differ inside dial.
        let sx = (layout.speedo_cx + 16.0).round() as usize;
        let sy = (layout.speedo_cy - 16.0).round() as usize;
        let s_idx = (sy * (w as usize) + sx) * 4;
        assert!(
            rgba_day[s_idx] > rgba_night[s_idx] + 80,
            "expected brighter day dial pixel vs night dial pixel: day={:?}, night={:?}",
            &rgba_day[s_idx..s_idx + 4],
            &rgba_night[s_idx..s_idx + 4]
        );

        // Movie-style Czech subtitles with MafiaBitmapFont must NOT draw a bulky dark box:
        // verify top-left corner of the fallback subtitle box stays transparent while text pixels exist.
        let sub_geom =
            subtitle_bar_geometry(w, h, &layout, &day).expect("subtitle geometry expected");
        let box_corner_idx =
            ((sub_geom.y.round() as usize) * (w as usize) + (sub_geom.x.round() as usize)) * 4;
        assert!(
            rgba_fallback[box_corner_idx + 3] > 180,
            "fallback subtitle should have opaque gold border"
        );
        assert_eq!(
            rgba_day[box_corner_idx + 3],
            0,
            "asset-backed movie-style subtitle should not draw a bulky dark box border"
        );
        let sub_band_alpha = count_nonzero_alpha(&rgba_day, w, w / 4, h - 72, (w * 3) / 4, h - 8);
        assert!(
            sub_band_alpha > 400,
            "expected rendered Czech subtitle glyph pixels near bottom center, got {sub_band_alpha}"
        );

        // Build overlay texture helper with assets must match direct composite.
        let tex = build_hud_overlay_texture_with_assets(w, h, &day, Some(&assets));
        assert_eq!(tex.width, w);
        assert_eq!(tex.height, h);
        assert_eq!(tex.rgba, rgba_day);
    }

    #[test]
    fn composite_hud_with_assets_renders_parchment_pause_menu() {
        let (w, h) = (960u32, 540u32);
        let assets = synthetic_hud_assets();

        let mut hud = sample_telemetry(false);
        hud.pause_menu = Some(PauseMenuOverlay::czech_default(0));

        let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_parchment = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_fallback, w, h, &hud);
        composite_hud_rgba8_with_assets(&mut rgba_parchment, w, h, &hud, Some(&assets));

        assert_ne!(rgba_fallback, rgba_parchment);

        // Inside the pause modal body (near center-right below selected row 0), parchment is bright warm tan.
        let px = (w / 2 + 60) as usize;
        let py = (h / 2 + 40) as usize;
        let idx = (py * (w as usize) + px) * 4;
        assert!(
            rgba_parchment[idx] > 170
                && rgba_parchment[idx + 1] > 150
                && rgba_parchment[idx] > rgba_fallback[idx] + 100,
            "expected bright papir3.tga parchment pixel in pause menu, got parchment={:?}, fallback={:?}",
            &rgba_parchment[idx..idx + 4],
            &rgba_fallback[idx..idx + 4]
        );
    }

    #[test]
    fn composite_hud_with_assets_handles_tiny_and_standard_viewports_without_panic() {
        let assets = synthetic_hud_assets();
        let mut hud = sample_telemetry(true);
        hud.police_alert = PoliceAlertKind::Wanted;
        hud.speed_limiter_on = true;
        hud.mission_banner = Some("MISE SPLNĚNA".to_string());
        hud.objective_distance_m = Some(42.0);
        hud.pause_menu = Some(PauseMenuOverlay::czech_default(1));

        for (w, h) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360), (1280, 720)] {
            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8_with_assets(&mut rgba, w, h, &hud, Some(&assets));
        }
    }

    #[test]
    fn composite_hud_with_assets_renders_1int_health_weapon_plates_and_1numbers_digits() {
        let (w, h) = (1280u32, 720u32);
        let mut assets = synthetic_hud_assets();
        // Realistic 256x256 `1int.tga`: distinct warm bronze in ammo plate [0,1,252,23]
        // and distinct olive-gold in Tommy's health plate [0,73,204,23].
        let mut int_rgba = vec![0u8; 256 * 256 * 4];
        for y in 1..24 {
            for x in 0..252 {
                let idx = (y * 256 + x) * 4;
                int_rgba[idx..idx + 4].copy_from_slice(&[192, 138, 62, 255]);
            }
        }
        for y in 73..96 {
            for x in 0..204 {
                let idx = (y * 256 + x) * 4;
                int_rgba[idx..idx + 4].copy_from_slice(&[132, 168, 86, 255]);
            }
        }
        assets.int_hud = Some(lhr_assets::Texture {
            width: 256,
            height: 256,
            rgba: int_rgba,
        });
        // Realistic 128x16 `1numbers.tga` (ITC_ALPHA bright ivory digits).
        let mut num_rgba = vec![0u8; 128 * 16 * 4];
        for y in 2..14 {
            for d in 0..10 {
                for dx in 2..9 {
                    let x = d * 11 + dx;
                    let idx = (y * 128 + x) * 4;
                    num_rgba[idx..idx + 4].copy_from_slice(&[250, 242, 210, 255]);
                }
            }
        }
        assets.numbers = Some(lhr_assets::Texture {
            width: 128,
            height: 16,
            rgba: num_rgba,
        });

        let mut hud = sample_telemetry(false);
        hud.health = 100;
        hud.weapon_label = Some("COLT 1911".to_string());
        hud.weapon_ammo = Some((7, 21));
        hud.weapon_holstered = false;

        let mut rgba_fallback = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_assets = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_fallback, w, h, &hud);
        composite_hud_rgba8_with_assets(&mut rgba_assets, w, h, &hud, Some(&assets));

        assert_ne!(rgba_fallback, rgba_assets);

        // Bottom-left region must contain pixels from `1int.tga` health plate, red health fill,
        // `1numbers.tga` ivory digits, and `1int.tga` ammo/weapon plate above it.
        let mut red_bar_pixels = 0usize;
        let mut ivory_digit_pixels = 0usize;
        let mut ammo_plate_pixels = 0usize;
        for py in (h - 120)..(h - 12) {
            for px in 16..240 {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                let [r, g, b, a] = [
                    rgba_assets[idx],
                    rgba_assets[idx + 1],
                    rgba_assets[idx + 2],
                    rgba_assets[idx + 3],
                ];
                if a > 200 && r >= 200 && g <= 70 && b <= 70 {
                    red_bar_pixels += 1;
                }
                if a > 200 && r >= 235 && g >= 225 && b >= 190 {
                    ivory_digit_pixels += 1;
                }
                if py < h - 60 && a > 200 && r >= 165 && g >= 115 && b <= 90 {
                    ammo_plate_pixels += 1;
                }
            }
        }
        assert!(
            red_bar_pixels >= 120,
            "expected red health fill bar inside 1int.tga plate, got {red_bar_pixels}"
        );
        assert!(
            ivory_digit_pixels >= 80,
            "expected bright 1numbers.tga digit pixels, got {ivory_digit_pixels}"
        );
        assert!(
            ammo_plate_pixels >= 300,
            "expected 1int.tga ammo/weapon plate pixels above health plate, got {ammo_plate_pixels}"
        );
    }

    #[test]
    fn full_screen_city_map_overlay_renders_at_hd_and_handles_tiny_viewports_without_panic() {
        let assets = synthetic_hud_assets();
        let mut hud = sample_telemetry(true);
        hud.full_map_open = true;
        hud.player_pos = [0.0, 0.0, 0.0];
        hud.player_yaw_rad = 0.0;
        hud.traffic_blips = vec![
            RadarBlip {
                world_xz: [880.0, 880.0],
                kind: RadarBlipKind::Objective,
            },
            RadarBlip {
                world_xz: [-880.0, -880.0],
                kind: RadarBlipKind::Pursuer,
            },
        ];

        // 1. Standard 1280x720 rendering with `0mapar.bmp` + Objective + Pursuer markers.
        let (w, h) = (1280u32, 720u32);
        let mut rgba_closed = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_open = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut closed = hud.clone();
        closed.full_map_open = false;

        composite_hud_rgba8_with_assets(&mut rgba_closed, w, h, &closed, Some(&assets));
        composite_hud_rgba8_with_assets(&mut rgba_open, w, h, &hud, Some(&assets));
        assert_ne!(rgba_closed, rgba_open);

        // Center of viewport should show warm `0mapar.bmp` map pixels + markers.
        let center_alpha = count_nonzero_alpha(
            &rgba_open,
            w,
            w / 2 - 120,
            h / 2 - 120,
            w / 2 + 120,
            h / 2 + 120,
        );
        assert!(
            center_alpha >= 50_000,
            "full-screen city map should cover viewport center, got {center_alpha}"
        );

        let mut gold_obj_pixels = 0usize;
        let mut crimson_pursuer_pixels = 0usize;
        for py in (h / 6)..(h * 5 / 6) {
            for px in (w / 6)..(w * 5 / 6) {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                let [r, g, b, a] = [
                    rgba_open[idx],
                    rgba_open[idx + 1],
                    rgba_open[idx + 2],
                    rgba_open[idx + 3],
                ];
                if a > 200 && r >= 235 && g >= 195 && b <= 95 {
                    gold_obj_pixels += 1;
                }
                if a > 200 && r >= 215 && g <= 60 && b <= 60 {
                    crimson_pursuer_pixels += 1;
                }
            }
        }
        assert!(
            gold_obj_pixels >= 20,
            "expected gold Objective diamond on full city map, got {gold_obj_pixels}"
        );
        assert!(
            crimson_pursuer_pixels >= 20,
            "expected crimson Pursuer dot on full city map, got {crimson_pursuer_pixels}"
        );

        // 2. Tiny & standard viewports must never panic (with and without assets).
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360), (1280, 720)] {
            let mut rgba_a = vec![0u8; (vw as usize) * (vh as usize) * 4];
            let mut rgba_b = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut rgba_a, vw, vh, &hud, Some(&assets));
            composite_hud_rgba8_with_assets(&mut rgba_b, vw, vh, &hud, None);
        }
    }

    #[test]
    fn milestone26_vehicle_condition_and_fuel_bars_render_left_of_speedometer() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        let mut healthy = sample_telemetry(true);
        healthy.car_health = 100.0;
        healthy.car_fuel = 0.85;

        let mut damaged = healthy.clone();
        damaged.car_health = 15.0;
        damaged.car_fuel = 0.25;

        let mut rgba_healthy = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_damaged = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_healthy, w, h, &healthy);
        composite_hud_rgba8(&mut rgba_damaged, w, h, &damaged);

        assert_ne!(rgba_healthy, rgba_damaged);

        // Gauge panel sits left of speedometer dial and below KM/H badge.
        let gx0 = (layout.speedo_cx - layout.speedo_outer_r - 8.0 - 114.0).floor() as u32;
        let gx1 = (layout.speedo_cx - layout.speedo_outer_r - 8.0).ceil() as u32;
        let gy0 = (layout.speedo_cy + 39.0).floor() as u32;
        let gy1 = (layout.speedo_cy + 67.0).ceil() as u32;

        let mut green_px = 0usize;
        let mut gold_fuel_px = 0usize;
        let mut crimson_damaged_px = 0usize;
        for py in gy0..gy1 {
            for px in gx0..gx1 {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                let [r, g, b, a] = [
                    rgba_healthy[idx],
                    rgba_healthy[idx + 1],
                    rgba_healthy[idx + 2],
                    rgba_healthy[idx + 3],
                ];
                if a > 200 && g >= 165 && r <= 120 && b <= 120 {
                    green_px += 1;
                }
                if a > 200 && r >= 210 && g >= 150 && b <= 90 {
                    gold_fuel_px += 1;
                }
                let [dr, dg, db, da] = [
                    rgba_damaged[idx],
                    rgba_damaged[idx + 1],
                    rgba_damaged[idx + 2],
                    rgba_damaged[idx + 3],
                ];
                if da > 200 && dr >= 195 && dg <= 100 && db <= 65 {
                    crimson_damaged_px += 1;
                }
            }
        }
        assert!(
            green_px >= 100,
            "expected green car_health fill at 100%, got {green_px}"
        );
        assert!(
            gold_fuel_px >= 80,
            "expected warm amber-gold car_fuel fill at 85%, got {gold_fuel_px}"
        );
        assert!(
            crimson_damaged_px >= 10,
            "expected crimson car_health fill at 15%, got {crimson_damaged_px}"
        );
    }

    #[test]
    fn milestone26_cash_badge_renders_antique_gold_below_radar() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        let base = sample_telemetry(false);
        let mut with_cash = base.clone();
        with_cash.cash_usd = Some(500);

        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_cash = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);
        composite_hud_rgba8(&mut rgba_cash, w, h, &with_cash);

        let y0 = (layout.radar_cy + layout.radar_outer_r + 4.0).floor() as u32;
        let y1 = y0 + 30;
        let x0 = (layout.radar_cx - 50.0).max(0.0).floor() as u32;
        let x1 = (layout.radar_cx + 50.0).ceil() as u32;

        assert_eq!(count_nonzero_alpha(&rgba_base, w, x0, y0, x1, y1), 0);
        assert!(
            count_nonzero_alpha(&rgba_cash, w, x0, y0, x1, y1) >= 1200,
            "expected cash badge below top-left radar"
        );

        let mut gold_text_px = 0usize;
        for py in y0..y1 {
            for px in x0..x1 {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                if rgba_cash[idx + 3] > 220
                    && rgba_cash[idx] >= 235
                    && rgba_cash[idx + 1] >= 195
                    && rgba_cash[idx + 2] <= 115
                {
                    gold_text_px += 1;
                }
            }
        }
        assert!(
            gold_text_px >= 25,
            "expected antique-gold '$500' glyph pixels, got {gold_text_px}"
        );
    }

    #[test]
    fn milestone26_reloading_toast_flashes_and_game_over_render_cleanly() {
        let (w, h) = (1280u32, 720u32);
        let base = sample_telemetry(false);
        let mut rgba_base = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_base, w, h, &base);

        // 1. Reloading indicator (drawn weapon vs holstered).
        let mut reloading = base.clone();
        reloading.weapon_label = Some("COLT 1911".to_string());
        reloading.weapon_ammo = Some((0, 21));
        reloading.weapon_holstered = false;
        reloading.reloading = true;
        let mut not_reloading = reloading.clone();
        not_reloading.reloading = false;

        let mut rgba_reload = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_no_reload = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_reload, w, h, &reloading);
        composite_hud_rgba8(&mut rgba_no_reload, w, h, &not_reloading);
        assert_ne!(rgba_reload, rgba_no_reload);

        // Standalone reload pill when weapon_label is None.
        let mut standalone_reload = base.clone();
        standalone_reload.weapon_holstered = false;
        standalone_reload.reloading = true;
        let mut rgba_standalone = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_standalone, w, h, &standalone_reload);
        assert_ne!(rgba_standalone, rgba_base);

        // 2. Status toast pill near y = 78.
        let mut toast = base.clone();
        toast.status_toast = Some("VOZIDLO OPRAVENO".to_string());
        let mut rgba_toast = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_toast, w, h, &toast);
        let toast_px = count_nonzero_alpha(&rgba_toast, w, w / 2 - 120, 74, w / 2 + 120, 110);
        assert!(
            toast_px >= 2000,
            "expected centered status toast pill near y=78, got {toast_px} px"
        );

        // 3. Muzzle flash golden-orange radial glow near bottom-center/lower-right.
        let mut muzzle = base.clone();
        muzzle.muzzle_flash_alpha = 0.9;
        let mut rgba_muzzle = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_muzzle, w, h, &muzzle);
        let mx = (w as f32 * 0.58) as usize;
        let my = (h as f32 * 0.78) as usize;
        let midx = (my * (w as usize) + mx) * 4;
        assert!(
            rgba_muzzle[midx + 3] > 60 && rgba_muzzle[midx] >= 240 && rgba_muzzle[midx + 1] >= 150,
            "expected warm golden-orange muzzle flash glow at ({mx},{my}), got {:?}",
            &rgba_muzzle[midx..midx + 4]
        );

        // 4. Damage flash crimson border vignette (edges tinted, center untouched).
        let mut dmg = base.clone();
        dmg.damage_flash_alpha = 0.85;
        let mut rgba_dmg = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_dmg, w, h, &dmg);
        let top_edge_idx = (2 * (w as usize) + (w as usize / 2)) * 4;
        assert!(
            rgba_dmg[top_edge_idx + 3] > 60
                && rgba_dmg[top_edge_idx] >= 180
                && rgba_dmg[top_edge_idx + 1] <= 40,
            "expected crimson damage vignette at top edge, got {:?}",
            &rgba_dmg[top_edge_idx..top_edge_idx + 4]
        );
        let center_px =
            count_nonzero_alpha(&rgba_dmg, w, w / 2 - 40, h / 2 - 40, w / 2 + 40, h / 2 + 40);
        assert_eq!(
            center_px, 0,
            "damage vignette must not tint the screen center"
        );

        // 5. Game Over banner centered over dark vignette + tiny viewport safety.
        let mut over = base.clone();
        over.game_over = true;
        over.status_toast = Some("TEST".to_string());
        over.cash_usd = Some(1250);
        over.muzzle_flash_alpha = 0.5;
        over.damage_flash_alpha = 0.5;
        let mut rgba_over = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_over, w, h, &over);
        let center_over = count_nonzero_alpha(
            &rgba_over,
            w,
            w / 2 - 150,
            h / 2 - 40,
            w / 2 + 150,
            h / 2 + 40,
        );
        assert!(
            center_over >= 20_000,
            "expected centered KONEC HRY game-over banner, got {center_over} px"
        );

        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &over);
        }
    }

    #[test]
    fn campaign_failure_reason_and_retry_survive_dialog_and_opaque_fade() {
        let render = |hud: &LiveHudTelemetry| build_hud_overlay_texture(1024, 768, hud).rgba;
        let mut hud = LiveHudTelemetry {
            game_over: true,
            campaign_failed: true,
            mission_failure_text: Some("Úkol se nezdařil.".into()),
            subtitle_text: Some("Nedokončený rozhovor".into()),
            cutscene_fade_alpha: 1.0,
            ..Default::default()
        };
        let expected = render(&hud);
        hud.cutscene_letterbox = true;
        hud.full_map_open = true;
        let dialog = render(&hud);
        assert!(expected == dialog);
        let ivory = |rgba: &[u8], start: usize, end: usize| {
            rgba.as_chunks::<4>().0[start * 1024..end * 1024]
                .iter()
                .filter(|&&pixel| pixel == COL_IVORY_BRIGHT)
                .count()
        };
        // Distinct bands inside the modal, above and below its separator.
        assert!(ivory(&dialog, 383, 401) > 30, "failure reason");
        assert!(ivory(&dialog, 414, 434) > 100, "retry and main menu keys");
        hud.mission_failure_text = Some("Ztratil jsi stopu.".into());
        assert!(dialog != render(&hud));
        hud.mission_failure_text = None;
        let death = render(&hud);
        assert!(ivory(&death, 402, 425) > 100, "death still offers retry");
        hud.campaign_failed = false;
        assert!(death != render(&hud), "campaign-specific retry hint");
        hud.game_over = false;
        assert!(render(&hud)
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[..3] == [0; 3]));
    }

    #[test]
    fn milestone27_pause_menu_czech_default_includes_ulozit_hru_at_index_1() {
        let pause = PauseMenuOverlay::czech_default(1);
        assert_eq!(pause.items.len(), 7);
        assert_eq!(pause.items[0], "Pokračovat");
        assert_eq!(pause.items[1], "Uložit hru");
        assert_eq!(pause.items[2], "Načíst hru");
        assert_eq!(pause.items[3], "Nastavení");
        assert_eq!(pause.items[4], "Restartovat misi");
        assert_eq!(pause.items[5], "Hlavní menu");
        assert_eq!(pause.items[6], "Konec");
        assert_eq!(pause.selected_index, 1);

        // Clamping beyond last index stays at index 6 ("Konec").
        let clamped = PauseMenuOverlay::czech_default(99);
        assert_eq!(clamped.selected_index, 6);
    }

    #[test]
    fn milestone27_cutscene_letterbox_renders_cinema_bars_and_subtitles_while_suppressing_combat_hud(
    ) {
        let (w, h) = (1280u32, 720u32);
        let bar_h = ((h as f32) * 0.11).round() as u32; // 79 px

        let mut hud = sample_telemetry(true);
        hud.cutscene_letterbox = true;
        hud.weapon_label = Some("THOMPSON 1928".to_string());
        hud.weapon_ammo = Some((50, 150));
        hud.weapon_holstered = false;
        hud.cash_usd = Some(500);
        hud.objective_text = Some("Dojeď do baru Salieri".to_string());
        hud.subtitle_text = Some("Podzim 1930 — Vítej v Lost Heaven, Tommy!".to_string());

        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba, w, h, &hud);

        // 1. Top and bottom bars are solid cinema black with subtle dark-brass inner hairlines.
        let top_idx = (10 * (w as usize) + (w as usize / 2)) * 4;
        assert_eq!(
            &rgba[top_idx..top_idx + 4],
            &[0, 0, 0, 255],
            "top letterbox bar must be opaque black"
        );
        let bottom_corner_idx = (((h - 10) as usize) * (w as usize) + 20) * 4;
        assert_eq!(
            &rgba[bottom_corner_idx..bottom_corner_idx + 4],
            &[0, 0, 0, 255],
            "bottom letterbox bar must be opaque black"
        );
        let top_hairline_idx = (((bar_h - 1) as usize) * (w as usize) + (w as usize / 2)) * 4;
        assert!(
            rgba[top_hairline_idx] > 60 && rgba[top_hairline_idx + 3] > 150,
            "expected dark-brass inner hairline on top bar edge, got {:?}",
            &rgba[top_hairline_idx..top_hairline_idx + 4]
        );
        let bottom_hairline_idx = (((h - bar_h) as usize) * (w as usize) + (w as usize / 2)) * 4;
        assert!(
            rgba[bottom_hairline_idx] > 60 && rgba[bottom_hairline_idx + 3] > 150,
            "expected dark-brass inner hairline on bottom bar edge, got {:?}",
            &rgba[bottom_hairline_idx..bottom_hairline_idx + 4]
        );

        // 2. Subtitle text is rendered inside the bottom letterbox bar (bright ivory pixels).
        let mut bright_sub_px = 0usize;
        for y in (h - bar_h + 2)..(h - 2) {
            for x in (w / 4)..(3 * w / 4) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if rgba[idx] >= 220 && rgba[idx + 1] >= 220 && rgba[idx + 2] >= 200 {
                    bright_sub_px += 1;
                }
            }
        }
        assert!(
            bright_sub_px >= 80,
            "expected bright ivory subtitle text centered in bottom letterbox bar, got {bright_sub_px} px"
        );

        // 3. Combat/driving HUD (radar, speedometer, health/weapon cards, objective) is suppressed
        //    across the entire middle widescreen cinema viewport.
        let middle_alpha = count_nonzero_alpha(&rgba, w, 0, bar_h, w, h - bar_h);
        assert_eq!(
            middle_alpha, 0,
            "middle widescreen cinema frame must have zero combat/driving HUD pixels"
        );

        // 4. Pause menu still renders over letterbox when opened during a cutscene.
        let mut paused_cutscene = hud.clone();
        paused_cutscene.pause_menu = Some(PauseMenuOverlay::czech_default(1));
        let mut rgba_paused = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_paused, w, h, &paused_cutscene);
        let center_alpha = count_nonzero_alpha(
            &rgba_paused,
            w,
            w / 2 - 40,
            h / 2 - 30,
            w / 2 + 40,
            h / 2 + 30,
        );
        assert!(
            center_alpha >= 4_800,
            "pause menu must still render over cutscene letterbox"
        );

        // 5. Tiny and degenerate viewports never panic.
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (640, 360)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &hud);
        }
    }

    #[test]
    fn milestone28_rain_streaks_animate_deterministically_and_are_bounds_safe() {
        let (w, h) = (1280u32, 720u32);
        let dry = sample_telemetry(false);

        let mut light_rain = dry.clone();
        light_rain.rain_intensity = 0.25;
        light_rain.particle_tick = 10;

        let mut heavy_rain = dry.clone();
        heavy_rain.rain_intensity = 1.0;
        heavy_rain.particle_tick = 10;

        let mut heavy_rain_next = heavy_rain.clone();
        heavy_rain_next.particle_tick = 25;

        let mut rgba_dry = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_light = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_heavy = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_heavy_next = vec![0u8; (w as usize) * (h as usize) * 4];

        composite_hud_rgba8(&mut rgba_dry, w, h, &dry);
        composite_hud_rgba8(&mut rgba_light, w, h, &light_rain);
        composite_hud_rgba8(&mut rgba_heavy, w, h, &heavy_rain);
        composite_hud_rgba8(&mut rgba_heavy_next, w, h, &heavy_rain_next);

        // Screen center is empty when dry, but receives silver-blue rain streaks when raining.
        let dry_center = count_nonzero_alpha(&rgba_dry, w, 260, 120, 1020, 560);
        let light_center = count_nonzero_alpha(&rgba_light, w, 260, 120, 1020, 560);
        let heavy_center = count_nonzero_alpha(&rgba_heavy, w, 260, 120, 1020, 560);
        assert_eq!(dry_center, 0);
        assert!(
            light_center > 50,
            "expected rain streaks in viewport center at 0.25 intensity, got {light_center} px"
        );
        assert!(
            heavy_center > light_center * 2,
            "heavy rain ({heavy_center} px) should draw noticeably more streaks than light rain ({light_center} px)"
        );

        // Advancing particle_tick smoothly moves streaks.
        assert_ne!(rgba_heavy, rgba_heavy_next);

        // Non-finite / adversarial intensity and tiny viewports never panic.
        let mut nan_rain = heavy_rain.clone();
        nan_rain.rain_intensity = f32::NAN;
        let mut rgba_nan = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_nan, w, h, &nan_rain);
        assert_eq!(rgba_nan, rgba_dry);

        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &heavy_rain);
        }
    }

    #[test]
    fn milestone28_exhaust_smoke_wisps_render_only_in_car_and_handle_tiny_viewports() {
        let (w, h) = (1280u32, 720u32);

        let mut on_foot = sample_telemetry(false);
        on_foot.exhaust_smoke_alpha = 0.85;
        on_foot.particle_tick = 15;

        let mut in_car_dry = sample_telemetry(true);
        in_car_dry.exhaust_smoke_alpha = 0.0;
        in_car_dry.particle_tick = 15;

        let mut in_car_smoke = in_car_dry.clone();
        in_car_smoke.exhaust_smoke_alpha = 0.85;

        let mut in_car_smoke_later = in_car_smoke.clone();
        in_car_smoke_later.particle_tick = 32;

        let mut rgba_foot = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_dry = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_smoke = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_later = vec![0u8; (w as usize) * (h as usize) * 4];

        composite_hud_rgba8(&mut rgba_foot, w, h, &on_foot);
        composite_hud_rgba8(&mut rgba_dry, w, h, &in_car_dry);
        composite_hud_rgba8(&mut rgba_smoke, w, h, &in_car_smoke);
        composite_hud_rgba8(&mut rgba_later, w, h, &in_car_smoke_later);

        // Exhaust plume region around x ~ 0.45..0.55 * w, y ~ 0.68..0.86 * h.
        let x0 = (w as f32 * 0.45) as u32;
        let x1 = (w as f32 * 0.55) as u32;
        let y0 = (h as f32 * 0.68) as u32;
        let y1 = (h as f32 * 0.86) as u32;

        assert_eq!(
            count_nonzero_alpha(&rgba_foot, w, x0, y0, x1, y1),
            0,
            "exhaust smoke must not render on foot"
        );
        assert_eq!(
            count_nonzero_alpha(&rgba_dry, w, x0, y0, x1, y1),
            0,
            "exhaust smoke must not render when exhaust_smoke_alpha <= 0.01"
        );
        let smoke_px = count_nonzero_alpha(&rgba_smoke, w, x0, y0, x1, y1);
        assert!(
            smoke_px >= 400,
            "expected translucent warm-grey exhaust smoke puffs behind car tailpipe, got {smoke_px} px"
        );
        assert_ne!(rgba_smoke, rgba_later);

        // Tiny and HD viewports never panic.
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &in_car_smoke);
        }
    }

    #[test]
    fn milestone28_options_menu_takes_priority_over_pause_menu_with_parchment_style() {
        let assets = synthetic_hud_assets();
        let options = PauseMenuOverlay {
            title: "NASTAVENÍ".to_string(),
            items: vec![
                "Hlasitost hudby: 80%".to_string(),
                "Hlasitost efektů: 90%".to_string(),
                "Tachometr: KM/H".to_string(),
                "Zpět".to_string(),
            ],
            selected_index: 2,
            footer_hint: "SIPKY: VYBER  |  ENTER: ZMENIT  |  ESC: ZPET".to_string(),
        };

        let mut pause_only = sample_telemetry(false);
        pause_only.pause_menu = Some(PauseMenuOverlay::czech_default(0));

        let mut both_menus = pause_only.clone();
        both_menus.options_menu = Some(options.clone());

        let mut options_only = sample_telemetry(false);
        options_only.options_menu = Some(options);

        let (w, h) = (1280u32, 720u32);
        let mut rgba_pause = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_both = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_options = vec![0u8; (w as usize) * (h as usize) * 4];

        composite_hud_rgba8_with_assets(&mut rgba_pause, w, h, &pause_only, Some(&assets));
        composite_hud_rgba8_with_assets(&mut rgba_both, w, h, &both_menus, Some(&assets));
        composite_hud_rgba8_with_assets(&mut rgba_options, w, h, &options_only, Some(&assets));

        // When both options_menu and pause_menu are Some, options_menu takes modal priority.
        assert_eq!(rgba_both, rgba_options);
        assert_ne!(rgba_both, rgba_pause);

        // Parchment texture from `papir3.tga` should cover the options modal body.
        let mut parchment_px = 0usize;
        for py in (h / 2 - 80)..(h / 2 + 80) {
            for px in (w / 2 - 120)..(w / 2 + 120) {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                if rgba_options[idx] > 160
                    && rgba_options[idx + 1] > 140
                    && rgba_options[idx + 3] > 200
                {
                    parchment_px += 1;
                }
            }
        }
        assert!(
            parchment_px >= 10_000,
            "expected warm papir3.tga parchment pixels in options menu, got {parchment_px}"
        );

        // Tiny and HD viewports never panic (with and without assets).
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf_a = vec![0u8; (vw as usize) * (vh as usize) * 4];
            let mut buf_b = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut buf_a, vw, vh, &both_menus, Some(&assets));
            composite_hud_rgba8_with_assets(&mut buf_b, vw, vh, &both_menus, None);
        }
    }

    #[test]
    fn milestone30_aim_crosshair_renders_expands_and_flashes_crimson_on_hit() {
        let (w, h) = (1280u32, 720u32);
        let cx = w / 2;
        let cy = h / 2;

        // 1. Holstered on foot -> no crosshair at center.
        let holstered = sample_telemetry(false);
        let mut rgba_holstered = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_holstered, w, h, &holstered);
        assert_eq!(
            count_nonzero_alpha(&rgba_holstered, w, cx - 35, cy - 35, cx + 35, cy + 35),
            0,
            "crosshair must not render when weapon is holstered"
        );

        // 2. Drawn while in car -> no crosshair at center.
        let mut in_car_drawn = sample_telemetry(true);
        in_car_drawn.weapon_holstered = false;
        let mut rgba_in_car = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_in_car, w, h, &in_car_drawn);
        assert_eq!(
            count_nonzero_alpha(&rgba_in_car, w, cx - 35, cy - 35, cx + 35, cy + 35),
            0,
            "crosshair must not render while driving in car"
        );

        // 3. Drawn on foot with tight spread (0.0) -> crisp ivory ticks + center pip.
        let mut tight = sample_telemetry(false);
        tight.weapon_holstered = false;
        tight.crosshair_spread = 0.0;
        let mut rgba_tight = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_tight, w, h, &tight);

        let tight_px = count_nonzero_alpha(&rgba_tight, w, cx - 16, cy - 16, cx + 16, cy + 16);
        assert!(
            tight_px >= 60,
            "expected crosshair ticks and center pip when weapon is drawn on foot, got {tight_px} px"
        );
        // Tight right tick at x = cx + 7, y = cy is warm ivory; outer bloom region x = cx + 21 is empty.
        let tight_inner_idx = ((cy as usize) * (w as usize) + (cx as usize + 7)) * 4;
        let tight_outer_idx = ((cy as usize) * (w as usize) + (cx as usize + 21)) * 4;
        assert!(
            rgba_tight[tight_inner_idx] >= 205
                && rgba_tight[tight_inner_idx + 1] >= 195
                && rgba_tight[tight_inner_idx + 2] >= 160
                && rgba_tight[tight_inner_idx + 3] >= 200,
            "expected warm ivory/brass right tick at tight spread, got {:?}",
            &rgba_tight[tight_inner_idx..tight_inner_idx + 4]
        );
        assert_eq!(
            rgba_tight[tight_outer_idx + 3],
            0,
            "outer bloom position must be empty at spread = 0.0"
        );

        // 4. Expanded spread (1.0) -> ticks move outward from gap=4 to gap=18.
        let mut wide = tight.clone();
        wide.crosshair_spread = 1.0;
        let mut rgba_wide = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_wide, w, h, &wide);

        let wide_inner_idx = ((cy as usize) * (w as usize) + (cx as usize + 7)) * 4;
        let wide_outer_idx = ((cy as usize) * (w as usize) + (cx as usize + 21)) * 4;
        assert_eq!(
            rgba_wide[wide_inner_idx + 3],
            0,
            "inner tight-tick position must clear when spread expands to 1.0"
        );
        assert!(
            rgba_wide[wide_outer_idx] >= 205 && rgba_wide[wide_outer_idx + 3] >= 200,
            "expected right tick expanded outward at spread = 1.0, got {:?}",
            &rgba_wide[wide_outer_idx..wide_outer_idx + 4]
        );

        // 5. Hit flash (> 0.5) -> bright crimson ticks + 4-diagonal X hit-marker.
        let mut hit = tight.clone();
        hit.crosshair_hit_flash = 0.85;
        let mut rgba_hit = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_hit, w, h, &hit);

        let hit_tick_idx = ((cy as usize) * (w as usize) + (cx as usize + 7)) * 4;
        assert!(
            rgba_hit[hit_tick_idx] >= 205
                && rgba_hit[hit_tick_idx + 1] <= 90
                && rgba_hit[hit_tick_idx + 2] <= 80
                && rgba_hit[hit_tick_idx + 3] >= 200,
            "expected bright crimson tick on crosshair_hit_flash = 0.85, got {:?}",
            &rgba_hit[hit_tick_idx..hit_tick_idx + 4]
        );
        // Diagonal X hit-marker pixel at (cx + 4, cy + 4) is crimson on hit flash and empty otherwise.
        let diag_idx = (((cy + 4) as usize) * (w as usize) + (cx as usize + 4)) * 4;
        assert_eq!(
            rgba_tight[diag_idx + 3],
            0,
            "diagonal hit-marker must be absent when crosshair_hit_flash == 0"
        );
        assert!(
            rgba_hit[diag_idx] >= 180
                && rgba_hit[diag_idx + 1] <= 90
                && rgba_hit[diag_idx + 3] >= 120,
            "expected crimson diagonal X hit-marker pixel on hit flash, got {:?}",
            &rgba_hit[diag_idx..diag_idx + 4]
        );

        // 6. Suppressed during menus / full map / game over / cutscene and safe on tiny viewports.
        let mut suppressed_game_over = hit.clone();
        suppressed_game_over.game_over = true;
        let mut suppressed_map = hit.clone();
        suppressed_map.full_map_open = true;
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &hit);
            composite_hud_rgba8(&mut buf, vw, vh, &suppressed_game_over);
            composite_hud_rgba8(&mut buf, vw, vh, &suppressed_map);
        }
    }

    #[test]
    fn milestone30_engine_damage_smoke_renders_near_hood_and_handles_tiny_viewports() {
        let (w, h) = (1280u32, 720u32);

        let mut on_foot = sample_telemetry(false);
        on_foot.engine_smoke_alpha = 0.85;
        on_foot.particle_tick = 18;

        let mut in_car_healthy = sample_telemetry(true);
        in_car_healthy.engine_smoke_alpha = 0.0;
        in_car_healthy.particle_tick = 18;

        let mut in_car_smoking = in_car_healthy.clone();
        in_car_smoking.engine_smoke_alpha = 0.85;

        let mut in_car_smoking_later = in_car_smoking.clone();
        in_car_smoking_later.particle_tick = 35;

        let mut rgba_foot = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_healthy = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_smoking = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_later = vec![0u8; (w as usize) * (h as usize) * 4];

        composite_hud_rgba8(&mut rgba_foot, w, h, &on_foot);
        composite_hud_rgba8(&mut rgba_healthy, w, h, &in_car_healthy);
        composite_hud_rgba8(&mut rgba_smoking, w, h, &in_car_smoking);
        composite_hud_rgba8(&mut rgba_later, w, h, &in_car_smoking_later);

        // Hood engine smoke region: x ~ 0.44..0.56 * w, y ~ 0.42..0.62 * h (distinct from lower exhaust).
        let x0 = (w as f32 * 0.44) as u32;
        let x1 = (w as f32 * 0.56) as u32;
        let y0 = (h as f32 * 0.42) as u32;
        let y1 = (h as f32 * 0.62) as u32;

        assert_eq!(
            count_nonzero_alpha(&rgba_foot, w, x0, y0, x1, y1),
            0,
            "engine damage smoke must not render on foot"
        );
        assert_eq!(
            count_nonzero_alpha(&rgba_healthy, w, x0, y0, x1, y1),
            0,
            "engine damage smoke must not render when engine_smoke_alpha <= 0.01"
        );
        let smoke_px = count_nonzero_alpha(&rgba_smoking, w, x0, y0, x1, y1);
        assert!(
            smoke_px >= 400,
            "expected dark charcoal-grey hood engine smoke wisps, got {smoke_px} px"
        );

        // Verify pixels in hood region are dark charcoal-grey (not warm light-grey tailpipe exhaust).
        let mut dark_charcoal_px = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if rgba_smoking[idx + 3] > 20
                    && rgba_smoking[idx] <= 80
                    && rgba_smoking[idx + 1] <= 80
                    && rgba_smoking[idx + 2] <= 80
                {
                    dark_charcoal_px += 1;
                }
            }
        }
        assert!(
            dark_charcoal_px >= 300,
            "expected dark charcoal-grey smoke pixels near hood, got {dark_charcoal_px}"
        );

        // Tailpipe exhaust region (y ~ 0.68..0.86 * h) stays untouched by hood engine smoke.
        let ex_y0 = (h as f32 * 0.68) as u32;
        let ex_y1 = (h as f32 * 0.86) as u32;
        assert_eq!(
            count_nonzero_alpha(&rgba_smoking, w, x0, ex_y0, x1, ex_y1),
            0,
            "hood engine smoke must stay distinct from lower tailpipe exhaust region"
        );

        // Advancing particle_tick animates the rising wisps.
        assert_ne!(rgba_smoking, rgba_later);

        // Non-finite alpha and tiny/HD viewports never panic.
        let mut nan_smoke = in_car_smoking.clone();
        nan_smoke.engine_smoke_alpha = f32::NAN;
        let mut rgba_nan = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_nan, w, h, &nan_smoke);
        assert_eq!(rgba_nan, rgba_healthy);

        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &in_car_smoking);
        }
    }

    #[test]
    fn milestone33_ballistics_fx_renders_muzzle_star_tracers_casings_and_sparks() {
        let (w, h) = (1280u32, 720u32);
        let baseline_tel = sample_telemetry(false);
        let mut baseline_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut baseline_rgba, w, h, &baseline_tel);

        // 1. Colt 1911 shot: 8-point muzzle star + single tracer + ejected brass casing.
        let mut colt_tel = sample_telemetry(false);
        colt_tel.ballistics_fx.spawn_gunshot(0, false);
        assert_eq!(colt_tel.ballistics_fx.tracers.len(), 1);
        assert_eq!(colt_tel.ballistics_fx.casings.len(), 1);
        assert!(!colt_tel.ballistics_fx.casings[0].is_shotgun_hull);

        let mut colt_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut colt_rgba, w, h, &colt_tel);

        let star_cx = (0.54 * w as f32).round() as u32;
        let star_cy = (0.55 * h as f32).round() as u32;
        let star_center_idx = ((star_cy as usize) * (w as usize) + (star_cx as usize)) * 4;
        assert!(
            colt_rgba[star_center_idx] >= 240
                && colt_rgba[star_center_idx + 1] >= 230
                && colt_rgba[star_center_idx + 3] >= 200,
            "expected bright white-gold muzzle star core at ({star_cx}, {star_cy}), got {:?}",
            &colt_rgba[star_center_idx..star_center_idx + 4]
        );
        // Check cardinal arm (+12 px right) and diagonal arm (+7, +7) of 8-point star.
        let cardinal_idx = ((star_cy as usize) * (w as usize) + (star_cx as usize + 12)) * 4;
        let diag_idx = (((star_cy + 7) as usize) * (w as usize) + (star_cx as usize + 7)) * 4;
        assert!(
            colt_rgba[cardinal_idx + 3] > 60 && colt_rgba[cardinal_idx] >= 220,
            "expected bright cardinal ray on 8-point muzzle star, got {:?}",
            &colt_rgba[cardinal_idx..cardinal_idx + 4]
        );
        assert!(
            colt_rgba[diag_idx + 3] > 40 && colt_rgba[diag_idx] >= 200,
            "expected bright diagonal ray on 8-point muzzle star, got {:?}",
            &colt_rgba[diag_idx..diag_idx + 4]
        );

        // Verify Colt tracer draws warm white-gold pixels near midpoint between muzzle and crosshair.
        let t0 = colt_tel.ballistics_fx.tracers[0];
        let mid_x = (((t0.start_x + t0.end_x) * 0.5) * w as f32).round() as u32;
        let mid_y = (((t0.start_y + t0.end_y) * 0.5) * h as f32).round() as u32;
        let colt_tracer_px = count_nonzero_alpha(
            &colt_rgba,
            w,
            mid_x.saturating_sub(3),
            mid_y.saturating_sub(3),
            (mid_x + 4).min(w),
            (mid_y + 4).min(h),
        );
        assert!(
            colt_tracer_px > 0,
            "expected warm white-gold Colt tracer pixels near ({mid_x}, {mid_y})"
        );

        // Advance past muzzle star + tracer lifetime (120 ms) to inspect the arcing brass casing alone.
        let mut colt_casing_tel = colt_tel.clone();
        colt_casing_tel.ballistics_fx.tick(120);
        assert_eq!(colt_casing_tel.ballistics_fx.muzzle_star_alpha(), 0.0);
        assert!(colt_casing_tel.ballistics_fx.tracers.is_empty());
        assert_eq!(colt_casing_tel.ballistics_fx.casings.len(), 1);
        let mut colt_casing_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut colt_casing_rgba, w, h, &colt_casing_tel);

        let casing = colt_casing_tel.ballistics_fx.casings[0];
        let cas_x = (casing.x_norm * w as f32).round() as u32;
        let cas_y = (casing.y_norm * h as f32).round() as u32;
        let mut brass_px = 0usize;
        for y in cas_y.saturating_sub(8)..(cas_y + 9).min(h) {
            for x in cas_x.saturating_sub(8)..(cas_x + 9).min(w) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if colt_casing_rgba[idx + 3] > 150
                    && colt_casing_rgba[idx] >= 200
                    && colt_casing_rgba[idx + 1] >= 165
                    && colt_casing_rgba[idx + 2] <= 140
                {
                    brass_px += 1;
                }
            }
        }
        assert!(
            brass_px >= 6,
            "expected gleaming brass Colt casing pixels around ({cas_x}, {cas_y}), got {brass_px}"
        );

        // 2. Pump Shotgun shot: larger muzzle star, 5 simultaneous buckshot tracers, and crimson hull.
        let mut sg_tel = sample_telemetry(false);
        sg_tel.ballistics_fx.spawn_gunshot(2, false);
        assert_eq!(sg_tel.ballistics_fx.tracers.len(), 5);
        assert_eq!(sg_tel.ballistics_fx.casings.len(), 1);
        assert!(sg_tel.ballistics_fx.casings[0].is_shotgun_hull);

        let mut sg_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut sg_rgba, w, h, &sg_tel);

        // Shotgun muzzle star (scale 1.6) covers more area than Colt muzzle star (scale 1.0).
        let colt_star_px = count_nonzero_alpha(
            &colt_rgba,
            w,
            star_cx.saturating_sub(35),
            star_cy.saturating_sub(35),
            (star_cx + 36).min(w),
            (star_cy + 36).min(h),
        );
        let sg_star_px = count_nonzero_alpha(
            &sg_rgba,
            w,
            star_cx.saturating_sub(35),
            star_cy.saturating_sub(35),
            (star_cx + 36).min(w),
            (star_cy + 36).min(h),
        );
        assert!(
            sg_star_px > colt_star_px,
            "expected larger Pump Shotgun muzzle star ({sg_star_px}) > Colt ({colt_star_px})"
        );

        // Every single one of the 5 buckshot pellet tracers must draw lit pixels at its endpoint.
        for (i, pellet) in sg_tel.ballistics_fx.tracers.iter().enumerate() {
            let ex = (pellet.end_x * w as f32).round() as u32;
            let ey = (pellet.end_y * h as f32).round() as u32;
            let lit = count_nonzero_alpha(
                &sg_rgba,
                w,
                ex.saturating_sub(2),
                ey.saturating_sub(2),
                (ex + 3).min(w),
                (ey + 3).min(h),
            );
            assert!(
                lit > 0,
                "expected buckshot pellet tracer #{i} pixels at endpoint ({ex}, {ey})"
            );
        }

        // Advance past muzzle star + pellet tracers (140 ms) to inspect crimson shotgun hull + brass base.
        let mut sg_hull_tel = sg_tel.clone();
        sg_hull_tel.ballistics_fx.tick(140);
        assert_eq!(sg_hull_tel.ballistics_fx.muzzle_star_alpha(), 0.0);
        assert!(sg_hull_tel.ballistics_fx.tracers.is_empty());
        assert_eq!(sg_hull_tel.ballistics_fx.casings.len(), 1);
        let mut sg_hull_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut sg_hull_rgba, w, h, &sg_hull_tel);

        let hull = sg_hull_tel.ballistics_fx.casings[0];
        let hx = (hull.x_norm * w as f32).round() as u32;
        let hy = (hull.y_norm * h as f32).round() as u32;
        let mut crimson_px = 0usize;
        let mut hull_brass_px = 0usize;
        for y in hy.saturating_sub(10)..(hy + 11).min(h) {
            for x in hx.saturating_sub(10)..(hx + 11).min(w) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if sg_hull_rgba[idx + 3] > 140 {
                    if sg_hull_rgba[idx] >= 150
                        && sg_hull_rgba[idx + 1] <= 80
                        && sg_hull_rgba[idx + 2] <= 75
                    {
                        crimson_px += 1;
                    } else if sg_hull_rgba[idx] >= 190
                        && sg_hull_rgba[idx + 1] >= 155
                        && sg_hull_rgba[idx + 2] <= 140
                    {
                        hull_brass_px += 1;
                    }
                }
            }
        }
        assert!(
            crimson_px >= 6,
            "expected crimson red shotgun hull pixels around ({hx}, {hy}), got {crimson_px}"
        );
        assert!(
            hull_brass_px >= 3,
            "expected brass base pixels on shotgun hull around ({hx}, {hy}), got {hull_brass_px}"
        );

        // 3. Impact sparks burst outward and render glowing orange-gold dots/streaks.
        let mut spark_tel = sample_telemetry(false);
        spark_tel.ballistics_fx.spawn_gunshot(0, true);
        spark_tel.ballistics_fx.tick(120);
        assert_eq!(spark_tel.ballistics_fx.muzzle_star_alpha(), 0.0);
        assert!(spark_tel.ballistics_fx.tracers.is_empty());
        assert_eq!(spark_tel.ballistics_fx.sparks.len(), 5);

        let mut spark_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut spark_rgba, w, h, &spark_tel);

        for (i, spark) in spark_tel.ballistics_fx.sparks.iter().enumerate() {
            let sx = (spark.x_norm * w as f32).round() as u32;
            let sy = (spark.y_norm * h as f32).round() as u32;
            let mut glow_px = 0usize;
            for y in sy.saturating_sub(4)..(sy + 5).min(h) {
                for x in sx.saturating_sub(4)..(sx + 5).min(w) {
                    let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                    if spark_rgba[idx + 3] > 50
                        && spark_rgba[idx] >= 200
                        && spark_rgba[idx + 1] >= 120
                    {
                        glow_px += 1;
                    }
                }
            }
            assert!(
                glow_px > 0,
                "expected glowing orange-gold impact spark #{i} at ({sx}, {sy})"
            );
        }

        // 4. Suppressed in car, full map, cutscene, pause menu, and options menu.
        let mut in_car_tel = sample_telemetry(true);
        let mut in_car_base = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut in_car_base, w, h, &in_car_tel);
        in_car_tel.ballistics_fx.spawn_gunshot(2, true);
        let mut in_car_fx = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut in_car_fx, w, h, &in_car_tel);
        assert_eq!(
            in_car_base, in_car_fx,
            "ballistics FX must be suppressed while in_car"
        );

        let mut map_base_tel = sample_telemetry(false);
        map_base_tel.full_map_open = true;
        let mut map_base = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut map_base, w, h, &map_base_tel);
        let mut map_fx_tel = map_base_tel.clone();
        map_fx_tel.ballistics_fx.spawn_gunshot(2, true);
        let mut map_fx = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut map_fx, w, h, &map_fx_tel);
        assert_eq!(
            map_base, map_fx,
            "ballistics FX must be suppressed when full_map_open"
        );

        let mut pause_base_tel = sample_telemetry(false);
        pause_base_tel.pause_menu = Some(PauseMenuOverlay::czech_default(0));
        let mut pause_base = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut pause_base, w, h, &pause_base_tel);
        let mut pause_fx_tel = pause_base_tel.clone();
        pause_fx_tel.ballistics_fx.spawn_gunshot(2, true);
        let mut pause_fx = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut pause_fx, w, h, &pause_fx_tel);
        assert_eq!(
            pause_base, pause_fx,
            "ballistics FX must be suppressed when pause_menu is open"
        );

        let mut opt_base_tel = sample_telemetry(false);
        opt_base_tel.options_menu = Some(PauseMenuOverlay::czech_default(0));
        let mut opt_base = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut opt_base, w, h, &opt_base_tel);
        let mut opt_fx_tel = opt_base_tel.clone();
        opt_fx_tel.ballistics_fx.spawn_gunshot(2, true);
        let mut opt_fx = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut opt_fx, w, h, &opt_fx_tel);
        assert_eq!(
            opt_base, opt_fx,
            "ballistics FX must be suppressed when options_menu is open"
        );

        // 5. Non-finite particle values and tiny/HD viewports never panic.
        let mut nan_tel = sample_telemetry(false);
        nan_tel.ballistics_fx.muzzle_star_ms = 50;
        nan_tel.ballistics_fx.muzzle_star_scale = f32::NAN;
        nan_tel
            .ballistics_fx
            .casings
            .push(crate::ballistics_fx::ShellCasing {
                x_norm: f32::NAN,
                y_norm: 0.5,
                vx_norm: f32::INFINITY,
                vy_norm: 0.0,
                age_ms: 0,
                life_ms: 500,
                is_shotgun_hull: true,
                world_pos: None,
                world_vel: None,
            });
        nan_tel
            .ballistics_fx
            .tracers
            .push(crate::ballistics_fx::BulletTracer {
                start_x: 0.54,
                start_y: f32::NEG_INFINITY,
                end_x: 0.50,
                end_y: 0.50,
                age_ms: 0,
                life_ms: 80,
                is_pellet: false,
                is_enemy: false,
                world_start: None,
                world_end: None,
            });
        nan_tel
            .ballistics_fx
            .sparks
            .push(crate::ballistics_fx::ImpactSpark {
                x_norm: 0.50,
                y_norm: f32::NAN,
                vx_norm: 0.2,
                vy_norm: -0.2,
                age_ms: 0,
                life_ms: 200,
                world_pos: None,
                world_vel: None,
            });

        let mut active_all = sg_tel.clone();
        active_all.ballistics_fx.spawn_gunshot(0, true);
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &active_all);
            composite_hud_rgba8(&mut buf, vw, vh, &nan_tel);
        }

        // Empty baseline remains unaffected by default BallisticsFxState.
        assert_ne!(baseline_rgba, colt_rgba);
    }

    #[test]
    fn milestone35_wave1c_explosions_fire_projectiles_enemy_tracers_blood_radar_and_banners() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        // 1. Verify HudTelemetry alias & weapon_slot_label for slots 5 ("MOLOTOV") & 6 ("GRANÁT").
        let _alias_check: HudTelemetry = LiveHudTelemetry::default();
        assert_eq!(weapon_slot_label(5), Some("MOLOTOV"));
        assert_eq!(weapon_slot_label(6), Some("GRANÁT"));

        // 2. Blazing Molotov fire pool: flickering gold/orange/crimson flame + rising charcoal smoke.
        let mut fire_tel = sample_telemetry(false);
        fire_tel.fire_zones.push(FireZoneHudFx {
            screen_x_norm: 0.35,
            screen_y_norm: 0.62,
            radius_norm: 0.08,
            intensity: 1.0,
            phase: 1.2,
        });
        let mut fire_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut fire_rgba, w, h, &fire_tel);
        let fcx = (0.35 * w as f32).round() as u32;
        let fcy = (0.62 * h as f32).round() as u32;
        let mut flame_px = 0usize;
        let mut smoke_px = 0usize;
        for y in fcy.saturating_sub(70)..(fcy + 25).min(h) {
            for x in fcx.saturating_sub(65)..(fcx + 65).min(w) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if fire_rgba[idx + 3] > 60 {
                    if fire_rgba[idx] >= 200 && fire_rgba[idx + 1] >= 40 {
                        flame_px += 1;
                    } else if fire_rgba[idx] <= 80 && fire_rgba[idx + 1] <= 80 {
                        smoke_px += 1;
                    }
                }
            }
        }
        assert!(
            flame_px >= 80,
            "expected blazing Molotov flame pixels, got {flame_px}"
        );
        assert!(
            smoke_px >= 10,
            "expected dark rising charcoal smoke pixels above fire pool, got {smoke_px}"
        );

        // 3. Expanding NewExplosion fireball: white-gold core + fiery orange ring + dark smoke halo.
        let mut exp_tel = sample_telemetry(false);
        exp_tel.explosions.push(ExplosionHudFx {
            screen_x_norm: 0.65,
            screen_y_norm: 0.45,
            radius_norm: 0.14,
            progress: 0.25,
        });
        let mut exp_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut exp_rgba, w, h, &exp_tel);
        let ecx = (0.65 * w as f32).round() as u32;
        let ecy = (0.45 * h as f32).round() as u32;
        let core_idx = ((ecy as usize) * (w as usize) + (ecx as usize)) * 4;
        assert!(
            exp_rgba[core_idx] >= 240
                && exp_rgba[core_idx + 1] >= 230
                && exp_rgba[core_idx + 3] >= 200,
            "expected blinding white-gold explosion core at ({ecx}, {ecy}), got {:?}",
            &exp_rgba[core_idx..core_idx + 4]
        );
        let mut orange_ring_px = 0usize;
        let mut dark_halo_px = 0usize;
        for y in ecy.saturating_sub(110)..(ecy + 110).min(h) {
            for x in ecx.saturating_sub(110)..(ecx + 110).min(w) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if exp_rgba[idx + 3] > 35 {
                    if exp_rgba[idx] >= 210 && exp_rgba[idx + 1] >= 70 && exp_rgba[idx + 2] <= 70 {
                        orange_ring_px += 1;
                    } else if exp_rgba[idx] <= 75
                        && exp_rgba[idx + 1] <= 70
                        && exp_rgba[idx + 2] <= 70
                    {
                        dark_halo_px += 1;
                    }
                }
            }
        }
        assert!(
            orange_ring_px >= 100,
            "expected fiery orange explosion ring pixels, got {orange_ring_px}"
        );
        assert!(
            dark_halo_px >= 50,
            "expected dark billowing blast smoke halo pixels, got {dark_halo_px}"
        );

        // 4. Flying Molotov bottle (amber + burning rag) & dark olive Frag Grenade.
        let mut proj_tel = sample_telemetry(false);
        proj_tel.thrown_projectiles.push(ThrownProjectileHudFx {
            screen_x_norm: 0.40,
            screen_y_norm: 0.35,
            scale: 1.4,
            is_molotov: true,
            spin_rad: 0.6,
        });
        proj_tel.thrown_projectiles.push(ThrownProjectileHudFx {
            screen_x_norm: 0.60,
            screen_y_norm: 0.35,
            scale: 1.4,
            is_molotov: false,
            spin_rad: 1.1,
        });
        let mut proj_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut proj_rgba, w, h, &proj_tel);
        let mol_px = count_nonzero_alpha(&proj_rgba, w, 490, 230, 540, 280);
        let grn_px = count_nonzero_alpha(&proj_rgba, w, 745, 230, 795, 280);
        assert!(mol_px >= 40, "expected flying Molotov pixels, got {mol_px}");
        assert!(
            grn_px >= 40,
            "expected flying Frag Grenade pixels, got {grn_px}"
        );

        // 5. Enemy tracer renders in hot crimson-orange vs Tommy's bright golden tracer,
        // and enemy tracers remain visible while driving (`in_car == true`).
        let mut enemy_tracer_tel = sample_telemetry(true);
        enemy_tracer_tel
            .ballistics_fx
            .spawn_enemy_tracer([0.25, 0.30, 0.0], [0.45, 0.50, 0.0]);
        let mut enemy_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut enemy_rgba, w, h, &enemy_tracer_tel);
        let mid_x = (0.35 * w as f32).round() as u32;
        let mid_y = (0.40 * h as f32).round() as u32;
        let mut crimson_orange_px = 0usize;
        for y in mid_y.saturating_sub(4)..(mid_y + 5).min(h) {
            for x in mid_x.saturating_sub(4)..(mid_x + 5).min(w) {
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if enemy_rgba[idx + 3] > 80
                    && enemy_rgba[idx] >= 210
                    && enemy_rgba[idx + 1] <= 130
                    && enemy_rgba[idx + 2] <= 65
                {
                    crimson_orange_px += 1;
                }
            }
        }
        assert!(
            crimson_orange_px >= 4,
            "expected hot crimson-orange enemy tracer pixels near ({mid_x}, {mid_y}), got {crimson_orange_px}"
        );

        // 6. Blood splash renders crimson droplets on screen perimeter without blocking center.
        let mut blood_tel = sample_telemetry(false);
        blood_tel.blood_splash_alpha = 0.85;
        let mut blood_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut blood_rgba, w, h, &blood_tel);
        // Check perimeter droplet at (0.952 * w, 0.485 * h).
        let bx = (0.952 * w as f32).round() as u32;
        let by = (0.485 * h as f32).round() as u32;
        let b_idx = ((by as usize) * (w as usize) + (bx as usize)) * 4;
        assert!(
            blood_rgba[b_idx] >= 120 && blood_rgba[b_idx + 1] <= 45 && blood_rgba[b_idx + 3] >= 150,
            "expected arterial crimson blood droplet at ({bx}, {by}), got {:?}",
            &blood_rgba[b_idx..b_idx + 4]
        );

        // 7. Hostile crimson diamond blips & emerald Medkit cross on circular radar.
        let mut radar_tel = sample_telemetry(false);
        radar_tel.radar_cars.clear();
        radar_tel.hostile_blips = vec![[30.0, 0.0], [500.0, 500.0]]; // 2nd clips inside radar edge
        radar_tel.medkit_blip = Some([-30.0, 0.0]);
        let mut radar_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut radar_rgba, w, h, &radar_tel);
        let [h_ox, h_oy] = world_to_radar_offset(
            radar_tel.player_pos,
            0.0,
            [30.0, 0.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .unwrap();
        let hx = (layout.radar_cx + h_ox).round() as u32;
        let hy = (layout.radar_cy + h_oy).round() as u32;
        let h_idx = ((hy as usize) * (w as usize) + (hx as usize)) * 4;
        assert!(
            radar_rgba[h_idx] >= 200 && radar_rgba[h_idx + 1] <= 120,
            "expected crimson hostile diamond at ({hx}, {hy}), got {:?}",
            &radar_rgba[h_idx..h_idx + 4]
        );
        let [m_ox, m_oy] = world_to_radar_offset(
            radar_tel.player_pos,
            0.0,
            [-30.0, 0.0],
            RADAR_WORLD_RANGE_METERS,
            layout.radar_inner_r,
            layout.scale,
        )
        .unwrap();
        let mx = (layout.radar_cx + m_ox).round() as u32;
        let my = (layout.radar_cy + m_oy).round() as u32;
        let m_idx = ((my as usize) * (w as usize) + (mx as usize)) * 4;
        assert!(
            radar_rgba[m_idx + 1] >= 180 && radar_rgba[m_idx] <= 210,
            "expected bright emerald Medkit cross at ({mx}, {my}), got {:?}",
            &radar_rgba[m_idx..m_idx + 4]
        );

        // 8. Interaction prompt above subtitle bar + chapter banner + Molotov/Granát weapon plates.
        let mut ui_tel = sample_telemetry(false);
        ui_tel.subtitle_text = Some("Nalezl jsi lékárničku na chodbě hotelu.".into());
        ui_tel.interaction_prompt = Some("[G] Lékárnička (+50 HP)".into());
        ui_tel.chapter_banner = Some("KAPITOLA 8 — KNĚZ (HOTEL CORLEONE)".into());
        ui_tel.weapon_label = Some("MOLOTOV".into());
        ui_tel.weapon_ammo = Some((3, 0));
        ui_tel.weapon_holstered = false;

        let sub_g = subtitle_bar_geometry(w, h, &layout, &ui_tel).unwrap();
        let prompt_g = interaction_prompt_geometry(w, h, &layout, &ui_tel, None).unwrap();
        assert!(
            prompt_g.y + prompt_g.h < sub_g.y,
            "interaction prompt bottom ({}) must sit cleanly above subtitle top ({})",
            prompt_g.y + prompt_g.h,
            sub_g.y
        );
        let chapter_g = chapter_banner_geometry(w, h, &layout, &ui_tel).unwrap();
        let wpn_mol = weapon_card_geometry(w, h, &layout, &ui_tel).unwrap();
        assert_eq!(wpn_mol.weapon_name, "MOLOTOV");
        assert_eq!(wpn_mol.status_text, "3 KS");
        assert_eq!(wpn_mol.throwable, Some(ThrowableWeaponKind::Molotov));

        let mut granat_tel = ui_tel.clone();
        granat_tel.weapon_label = Some("GRANÁT".into());
        granat_tel.weapon_ammo = Some((2, 0));
        let wpn_grn = weapon_card_geometry(w, h, &layout, &granat_tel).unwrap();
        assert_eq!(wpn_grn.weapon_name, "GRANÁT");
        assert_eq!(wpn_grn.status_text, "2 KS");
        assert_eq!(wpn_grn.throwable, Some(ThrowableWeaponKind::Grenade));

        let mut ui_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut ui_rgba, w, h, &ui_tel);
        assert!(
            count_nonzero_alpha(
                &ui_rgba,
                w,
                prompt_g.x.floor() as u32,
                prompt_g.y.floor() as u32,
                (prompt_g.x + prompt_g.w).ceil() as u32,
                (prompt_g.y + prompt_g.h).ceil() as u32,
            ) > 1_000,
            "interaction prompt pill must draw visible pixels"
        );
        assert!(
            count_nonzero_alpha(
                &ui_rgba,
                w,
                chapter_g.x.floor() as u32,
                chapter_g.y.floor() as u32,
                (chapter_g.x + chapter_g.w).ceil() as u32,
                (chapter_g.y + chapter_g.h).ceil() as u32,
            ) > 1_000,
            "chapter banner must draw visible pixels"
        );

        // 9. Zero panics across 0x0, 1x1, 64x64, 1280x720 with EVERY Wave 1C feature active
        // (and also with MafiaHudAssets + non-finite NaN/Inf stress values!).
        let mut full_fx = ui_tel.clone();
        full_fx.mission_banner = Some("MISE SPLNĚNA".into());
        full_fx.chapter_banner = Some("MISE SPLNĚNA — STISKNI ENTER PRO DALŠÍ KAPITOLU".into());
        full_fx.interaction_prompt = Some("[Enter] Další kapitola -> Výlet do přírody".into());
        full_fx.fire_zones = fire_tel.fire_zones.clone();
        full_fx.explosions = exp_tel.explosions.clone();
        full_fx.thrown_projectiles = proj_tel.thrown_projectiles.clone();
        full_fx.blood_splash_alpha = 0.9;
        full_fx.hostile_blips = vec![[20.0, 15.0], [-18.0, 42.0]];
        full_fx.medkit_blip = Some([12.0, -24.0]);
        full_fx.ballistics_fx.spawn_gunshot(1, true);
        full_fx
            .ballistics_fx
            .spawn_enemy_tracer([14.0, 1.7, 22.0], [0.0, 1.5, 0.0]);

        let mut nan_fx = full_fx.clone();
        nan_fx.blood_splash_alpha = f32::NAN;
        nan_fx.fire_zones.push(FireZoneHudFx {
            screen_x_norm: f32::NAN,
            screen_y_norm: 0.5,
            radius_norm: f32::INFINITY,
            intensity: 1.0,
            phase: f32::NEG_INFINITY,
        });
        nan_fx.explosions.push(ExplosionHudFx {
            screen_x_norm: 0.5,
            screen_y_norm: f32::INFINITY,
            radius_norm: 0.2,
            progress: f32::NAN,
        });
        nan_fx.thrown_projectiles.push(ThrownProjectileHudFx {
            screen_x_norm: f32::NAN,
            screen_y_norm: 0.4,
            scale: f32::INFINITY,
            is_molotov: true,
            spin_rad: f32::NAN,
        });
        nan_fx.hostile_blips.push([f32::NAN, f32::INFINITY]);
        nan_fx.medkit_blip = Some([f32::NEG_INFINITY, 0.0]);

        let assets = synthetic_hud_assets();
        for (vw, vh) in [(0u32, 0u32), (1, 1), (64, 64), (1280, 720)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &full_fx);
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, &full_fx, Some(&assets));
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, &granat_tel, Some(&assets));
            composite_hud_rgba8(&mut buf, vw, vh, &nan_fx);
            let quads = build_hud_overlay_vertices(&full_fx, [vw, vh]);
            for q in &quads {
                for p in q.ndc_positions {
                    assert!(p[0].is_finite() && p[1].is_finite());
                }
            }
        }
    }

    #[test]
    fn milestone35_wave1d2_3d_projection_campaign_chapter_medkit_and_slots_5_6() {
        use crate::combat_gameplay::{HostileCombatant, SLOT_GRENADE, SLOT_MOLOTOV};
        use crate::grenade_explosions::ThrowableKind;
        use crate::native_precision::Pc24PrecisionState;

        // 1. Verify CameraProjectionBasis 3D->2D projection: center, right, up, behind-camera, NaN.
        let basis = CameraProjectionBasis::from_look_at(
            [0.0, 2.0, 0.0],
            [0.0, 2.0, 10.0],
            HUD_PROJECTION_VFOV_RAD,
            HUD_PROJECTION_ASPECT,
        )
        .expect("valid forward camera basis");
        let (cx, cy, cz) = basis.project_point([0.0, 2.0, 10.0]).expect("point ahead");
        assert!((cx - 0.5).abs() < 1e-4, "center x={cx}");
        assert!((cy - 0.5).abs() < 1e-4, "center y={cy}");
        assert!((cz - 10.0).abs() < 1e-4, "center z={cz}");

        let (rx, ry, _) = basis.project_point([2.0, 3.0, 10.0]).expect("right+up");
        assert!(rx > 0.5, "right point must project right of center: {rx}");
        assert!(ry < 0.5, "higher point must project above center: {ry}");

        assert!(
            basis.project_point([0.0, 2.0, 0.1]).is_none(),
            "near clip <= 0.2m"
        );
        assert!(
            basis.project_point([0.0, 2.0, -5.0]).is_none(),
            "behind camera"
        );
        assert!(
            basis.project_point([f32::NAN, 2.0, 10.0]).is_none(),
            "NaN rejected"
        );

        // 2. Verify zero-allocation empty path on project_world_fx_with_camera.
        let empty_gs = crate::mission_load_session::GameplaySessionState::default();
        let mut empty_tel = LiveHudTelemetry::default();
        project_world_fx_with_camera(
            &empty_gs,
            [0.0, 2.0, 0.0],
            [0.0, 2.0, 10.0],
            HUD_PROJECTION_ASPECT,
            &mut empty_tel,
        );
        assert_eq!(empty_tel.thrown_projectiles.capacity(), 0);
        assert_eq!(empty_tel.fire_zones.capacity(), 0);
        assert_eq!(empty_tel.explosions.capacity(), 0);

        // 3. Verify live session telemetry_from_session_with_text bridges Wave 1D-2 fields.
        let root =
            std::env::temp_dir().join(format!("lhr-hud-wave1d2-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();

        {
            let gs = session.gameplay_tick_state_mut();
            gs.enable_synthetic_chapter_fallback("TUTORIAL", [0.0, 0.0, 0.0], 0.0);
            gs.elapsed_ms = 1_500;
            gs.weapons.select_and_draw((SLOT_MOLOTOV + 1) as u8);
            gs.combat.blood_splash_ms = 180;
            gs.hostile_ai.blood_splash_ms = 300;
            gs.hostile_ai
                .register_shooter(HostileCombatant::new(9001, [5.0, 0.0, 12.0], 80));

            // Spawn active projectile, burning fire zone, and explosion ahead of player.
            assert!(gs.grenade_explosions.throw_projectile(
                ThrowableKind::Molotov,
                [0.0, 1.8, 6.0],
                [0.0, 0.0, 1.0],
                0.0,
            ));
            let _ = gs.grenade_explosions.trigger_molotov_fire([1.5, 0.2, 8.0]);
            let _ = gs
                .grenade_explosions
                .trigger_explosion([-1.0, 0.5, 9.0], 4.5, 90.0);
            // Advance explosion age slightly so progress is strictly inside (0, 1).
            for exp in &mut gs.grenade_explosions.explosions {
                exp.age_ms = exp.age_ms.max(80);
            }
        }

        let medkit_xz = session
            .gameplay_tick_state()
            .campaign_chapter
            .medkit_blip()
            .expect("TUTORIAL must have a medkit blip");

        let tel_open = telemetry_from_session_with_text(
            &session,
            None,
            false,
            0.0,
            0,
            0.0,
            [0.0, 0.0, 0.0],
            0.0,
            "TUTORIAL",
            "FOLLOW",
            10,
        );
        assert_eq!(tel_open.weapon_label.as_deref(), Some("MOLOTOV"));
        assert_eq!(tel_open.weapon_ammo, Some((4, 0)));
        assert!(!tel_open.weapon_holstered);
        assert!(!tel_open.thrown_projectiles.is_empty());
        assert!(tel_open.thrown_projectiles[0].is_molotov);
        assert!(!tel_open.fire_zones.is_empty());
        assert!(!tel_open.explosions.is_empty());
        assert!(
            (tel_open.blood_splash_alpha - (300.0 / 450.0)).abs() < 1e-4,
            "blood_splash_alpha should reflect max(combat=0.5, hostile_ai=2/3): {}",
            tel_open.blood_splash_alpha
        );
        assert!(
            tel_open.hostile_blips.len() >= 2,
            "hostile_blips must include chapter enemies + hostile_ai shooters"
        );
        assert_eq!(tel_open.medkit_blip, Some(medkit_xz));
        assert!(tel_open.objective_text.is_some());
        assert!(tel_open.subtitle_text.is_some());
        assert!(tel_open
            .traffic_blips
            .iter()
            .any(|b| b.kind == RadarBlipKind::Objective));
        assert!(
            tel_open
                .chapter_banner
                .as_deref()
                .is_some_and(|b| b.contains("Výuka")),
            "opening <4s must display chapter banner, got {:?}",
            tel_open.chapter_banner
        );

        // Move player within 4.0m of medkit and switch to slot 6 (GRANÁT) after >4s.
        {
            let gs = session.gameplay_tick_state_mut();
            gs.elapsed_ms = 5_000;
            gs.weapons.select_and_draw((SLOT_GRENADE + 1) as u8);
        }
        let tel_medkit = telemetry_from_session_with_text(
            &session,
            None,
            false,
            0.0,
            0,
            0.0,
            [medkit_xz[0] + 1.5, 0.0, medkit_xz[1]],
            0.0,
            "TUTORIAL",
            "FOLLOW",
            320,
        );
        assert_eq!(tel_medkit.weapon_label.as_deref(), Some("GRANÁT"));
        assert_eq!(tel_medkit.weapon_ammo, Some((3, 0)));
        assert_eq!(tel_medkit.chapter_banner, None);
        assert_eq!(
            tel_medkit.interaction_prompt.as_deref(),
            Some("[G] Lékárnička (+50 HP)")
        );

        // Complete chapter: retail TUTORIAL has no automatic next scene (`None`),
        // while a story chapter with a successor (`MISE01` -> `mise01-saliery`)
        // emits the completion banner & [Enter] next-chapter prompt.
        {
            let gs = session.gameplay_tick_state_mut();
            gs.campaign_chapter.phase = crate::campaign_missions::ChapterPhase::Complete;
        }
        assert_eq!(session.next_campaign_transition_target(), None);
        {
            let gs = session.gameplay_tick_state_mut();
            gs.active_mission_name = "MISE01".to_string();
        }
        let next_scene = session
            .next_campaign_transition_target()
            .expect("completed story chapter has a next scene");
        let tel_done = telemetry_from_session_with_text(
            &session,
            None,
            false,
            0.0,
            0,
            0.0,
            [0.0, 0.0, 0.0],
            0.0,
            "MISE01",
            "FOLLOW",
            400,
        );
        assert_eq!(
            tel_done.chapter_banner.as_deref(),
            Some("MISE SPLNĚNA — STISKNI ENTER PRO DALŠÍ KAPITOLU")
        );
        assert_eq!(
            tel_done.interaction_prompt.as_deref(),
            Some(format!("[Enter] Další kapitola -> {next_scene}").as_str())
        );
        assert_eq!(
            tel_done.mission_banner.as_deref(),
            Some("KAPITOLA DOKONČENA!")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn milestone37_lockpick_bar_crouch_crosshair_tram_badge_and_safety() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        // 1. Lockpick progress bar renders visibly at progress = 0.5 even with suppress_2d_world_fx = true,
        //    and suppresses the overlapping [E] interaction prompt while active.
        let mut lockpick_tel = sample_telemetry(false);
        lockpick_tel.suppress_2d_world_fx = true;
        lockpick_tel.lockpick_progress = Some(0.5);
        lockpick_tel.interaction_prompt = Some("[E] Nastoupit do auta".into());
        assert!(
            interaction_prompt_geometry(w, h, &layout, &lockpick_tel, None).is_none(),
            "interaction prompt must be suppressed while lockpicking"
        );
        let lp_geom = lockpick_bar_geometry(w, h, &layout, &lockpick_tel)
            .expect("lockpick bar geometry must exist at progress = 0.5");
        assert!((lp_geom.w - (w as f32 * 0.32)).abs() < 2.0);
        assert!(((lp_geom.y + lp_geom.h * 0.5) - (h as f32 * 0.78)).abs() < 2.0);

        let mut lp_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut lp_rgba, w, h, &lockpick_tel, None);
        let lp_pixels = count_nonzero_alpha(
            &lp_rgba,
            w,
            lp_geom.x.floor() as u32,
            lp_geom.y.floor() as u32,
            (lp_geom.x + lp_geom.w).ceil() as u32,
            (lp_geom.y + lp_geom.h).ceil() as u32,
        );
        assert!(
            lp_pixels > 4_000,
            "lockpick progress bar must render visibly at 0.5, got {lp_pixels} px"
        );
        // Filled left quarter of the track must show crimson/amber fill vs dark recessed right quarter.
        let fill_x = (lp_geom.track_x + lp_geom.track_w * 0.25).round() as u32;
        let empty_x = (lp_geom.track_x + lp_geom.track_w * 0.75).round() as u32;
        let track_mid_y = (lp_geom.track_y + lp_geom.track_h * 0.5).round() as u32;
        let fill_idx = ((track_mid_y as usize) * (w as usize) + (fill_x as usize)) * 4;
        let empty_idx = ((track_mid_y as usize) * (w as usize) + (empty_x as usize)) * 4;
        assert!(
            lp_rgba[fill_idx] >= 150
                && lp_rgba[fill_idx] > lp_rgba[fill_idx + 2].saturating_mul(3)
                && lp_rgba[fill_idx + 3] >= 220,
            "expected crimson-amber fill at 25% of 0.5 lockpick bar, got {:?}",
            &lp_rgba[fill_idx..fill_idx + 4]
        );
        assert!(
            lp_rgba[empty_idx] <= 40,
            "expected dark recessed empty track at 75% of 0.5 lockpick bar, got {:?}",
            &lp_rgba[empty_idx..empty_idx + 4]
        );

        // 2. Crouch tightens the dynamic crosshair gap (~35%) and draws the KRČENÍ badge.
        let cx = w / 2;
        let cy = h / 2;
        let mut standing = sample_telemetry(false);
        standing.suppress_2d_world_fx = true;
        standing.weapon_holstered = false;
        standing.crosshair_spread = 0.5; // standing gap = 11.0 px; crouching gap = 7.15 px
        let mut crouching = standing.clone();
        crouching.crouching = true;

        let mut stand_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut crouch_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut stand_rgba, w, h, &standing, None);
        composite_hud_rgba8_with_assets(&mut crouch_rgba, w, h, &crouching, None);

        // At x = cx + 8: standing (gap=11) is empty, crouching (gap=7.15..14.65) draws the ivory tick!
        let tightened_idx = ((cy as usize) * (w as usize) + (cx as usize + 8)) * 4;
        assert_eq!(
            stand_rgba[tightened_idx + 3],
            0,
            "standing crosshair at spread=0.5 must be empty at cx+8"
        );
        assert!(
            crouch_rgba[tightened_idx] >= 200 && crouch_rgba[tightened_idx + 3] >= 200,
            "crouching crosshair must tighten inward to cx+8, got {:?}",
            &crouch_rgba[tightened_idx..tightened_idx + 4]
        );

        let badge_g = crouch_badge_geometry(w, h, &layout, &crouching, None)
            .expect("crouch stance badge geometry must exist when crouching on foot");
        let badge_px = count_nonzero_alpha(
            &crouch_rgba,
            w,
            badge_g.x.floor() as u32,
            badge_g.y.floor() as u32,
            (badge_g.x + badge_g.w).ceil() as u32,
            (badge_g.y + badge_g.h).ceil() as u32,
        );
        assert!(
            badge_px > 500,
            "KRČENÍ badge must render visibly next to health plate, got {badge_px} px"
        );

        // 3. Tram riding badge & contextual [E] prompt render when active and suppress under pause/options/map.
        let mut tram_tel = sample_telemetry(false);
        tram_tel.suppress_2d_world_fx = true;
        tram_tel.in_tram = true;
        tram_tel.interaction_prompt = Some("[E] Nastoupit do tramvaje".into());
        let tram_g = tram_badge_geometry(w, h, &layout, &tram_tel, None)
            .expect("tram badge geometry must exist when in_tram");
        let prompt_g = interaction_prompt_geometry(w, h, &layout, &tram_tel, None)
            .expect("contextual prompt must render when not lockpicking");
        let mut tram_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut tram_rgba, w, h, &tram_tel, None);
        assert!(
            count_nonzero_alpha(
                &tram_rgba,
                w,
                tram_g.x.floor() as u32,
                tram_g.y.floor() as u32,
                (tram_g.x + tram_g.w).ceil() as u32,
                (tram_g.y + tram_g.h).ceil() as u32,
            ) > 1_000,
            "TRAMVAJ badge must render visibly"
        );
        assert!(
            count_nonzero_alpha(
                &tram_rgba,
                w,
                prompt_g.x.floor() as u32,
                prompt_g.y.floor() as u32,
                (prompt_g.x + prompt_g.w).ceil() as u32,
                (prompt_g.y + prompt_g.h).ceil() as u32,
            ) > 1_000,
            "contextual [E] prompt must render visibly"
        );

        // Suppressed when pause_menu, options_menu, or full_map_open is active.
        for mode in 0..3 {
            let mut suppressed = lockpick_tel.clone();
            suppressed.crouching = true;
            suppressed.in_tram = true;
            match mode {
                0 => suppressed.pause_menu = Some(PauseMenuOverlay::czech_default(0)),
                1 => suppressed.options_menu = Some(PauseMenuOverlay::czech_default(0)),
                _ => suppressed.full_map_open = true,
            }
            assert!(lockpick_bar_geometry(w, h, &layout, &suppressed).is_none());
            assert!(crouch_badge_geometry(w, h, &layout, &suppressed, None).is_none());
            assert!(tram_badge_geometry(w, h, &layout, &suppressed, None).is_none());
            assert!(interaction_prompt_geometry(w, h, &layout, &suppressed, None).is_none());
        }

        // 4. Non-finite lockpick_progress values & tiny/degenerate viewports must never panic.
        for bad_val in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 99.0] {
            let mut stress = crouching.clone();
            stress.lockpick_progress = Some(bad_val);
            stress.in_tram = true;
            stress.interaction_prompt = Some("[E] Sebrat Thompson".into());
            for (vw, vh) in [(0u32, 0u32), (1, 1), (8, 8), (32, 24), (64, 64), (320, 200)] {
                let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
                composite_hud_rgba8_with_assets(&mut buf, vw, vh, &stress, None);
            }
        }
    }

    #[test]
    fn carcyclopedia_info_plate_and_credits_screen_render_cleanly_and_survive_tiny_viewports() {
        let card = CarcyclopediaHudCard {
            car_name: "Bolt Ace Tudor".to_string(),
            manufacturer_class: "Bolt  |  Klasický sedan".to_string(),
            index_label: "1 / 83".to_string(),
            color_count: 5,
            description_lines: vec![
                "Spolehlivý lidový automobil z konce dvacátých let, ideální pro každodenní jízdu ulicemi Lost Heaven.".to_string(),
                "Vyniká jednoduchou údržbou a kultovním čtyřválcovým motorem.".to_string(),
            ],
            auto_rotate: true,
            footer_hint: CarcyclopediaHudCard::DEFAULT_FOOTER_HINT.to_string(),
        };

        let mut tel = LiveHudTelemetry {
            carcyclopedia: Some(card.clone()),
            ..LiveHudTelemetry::default()
        };

        let (w, h) = (1280u32, 720u32);
        let geom = carcyclopedia_plate_geometry(w, h);
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba, w, h, &tel);

        // Info plate must draw solid parchment & typography on the right side while leaving
        // the left showroom car display area transparent.
        let plate_px = count_nonzero_alpha(
            &rgba,
            w,
            geom.x.floor() as u32,
            geom.y.floor() as u32,
            (geom.x + geom.w).ceil().min(w as f32) as u32,
            (geom.y + geom.h).ceil().min(h as f32) as u32,
        );
        assert!(
            plate_px > 50_000,
            "Carcyclopedia plate must render visibly on right panel, got {plate_px} px"
        );
        let left_showroom_px =
            count_nonzero_alpha(&rgba, w, 0, 0, (geom.x.floor() as u32).min(w), h);
        assert_eq!(
            left_showroom_px, 0,
            "Showroom viewport outside Carcyclopedia plate must remain unobstructed"
        );

        // GPU overlay quads are finite and non-empty.
        let quads = build_hud_overlay_vertices(&tel, [w, h]);
        assert!(!quads.is_empty());
        for q in &quads {
            for p in q.ndc_positions {
                assert!(p[0].is_finite() && p[1].is_finite());
            }
        }

        // Also test with synthetic MafiaHudAssets and tiny/degenerate viewports (0x0 .. 320x200).
        let assets = synthetic_hud_assets();
        for (vw, vh) in [
            (0u32, 0u32),
            (1, 1),
            (8, 8),
            (32, 24),
            (64, 64),
            (320, 200),
            (800, 600),
        ] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, &tel, Some(&assets));
            composite_hud_rgba8(&mut buf, vw, vh, &tel);
        }

        // Credits screen rendering and NaN/Inf scroll safety across viewports.
        tel.carcyclopedia = None;
        tel.credits_screen = Some(CreditsOverlay {
            header: "AUTOŘI — MAFIA".to_string(),
            lines: vec![
                CreditsOverlayLine {
                    credit_type: crate::load_save_ui::CREDIT_HEADING,
                    y: 40.0,
                    title: "ILLUSION SOFTWORKS".to_string(),
                    text: String::new(),
                    text2: String::new(),
                },
                CreditsOverlayLine {
                    credit_type: crate::load_save_ui::CREDIT_TITLE_BESIDE,
                    y: 120.0,
                    title: "SCÉNÁŘ A REŽIE".to_string(),
                    text: "Daniel Vávra".to_string(),
                    text2: String::new(),
                },
                CreditsOverlayLine {
                    credit_type: crate::load_save_ui::CREDIT_TWO_NAMES,
                    y: 170.0,
                    title: String::new(),
                    text: "Petr Vochozka".to_string(),
                    text2: "Vladimír Šimůnek".to_string(),
                },
            ],
            scroll_y: 0.0,
            total_height: 400.0,
            footer_hint: "[Šipky] Posun   [Esc / Enter] Zpět".to_string(),
        });
        let mut cred_rgba = vec![0u8; 800 * 600 * 4];
        composite_hud_rgba8_with_assets(&mut cred_rgba, 800, 600, &tel, Some(&assets));
        assert!(count_nonzero_alpha(&cred_rgba, 800, 0, 0, 800, 600) > 100_000);

        if let Some(ref mut cr) = tel.credits_screen {
            cr.scroll_y = f32::NAN;
        }
        for (vw, vh) in [(0u32, 0u32), (1, 1), (32, 24), (64, 64), (320, 200)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, &tel, Some(&assets));
        }
    }

    #[test]
    fn milestone40_tilde_linebreaks_and_extreme_single_banner_dedup() {
        use crate::native_precision::Pc24PrecisionState;

        // 1. Verify "~~" line-breaks and stray single "~" normalization in clean_hud_localized_text.
        let raw_car_specs = "Hmotnost: 800kg~~Výkon: 22 HP~~Max. rychlost: 45 mph~~Klasický~vůz";
        let cleaned = clean_hud_localized_text(raw_car_specs);
        assert!(
            !cleaned.contains('~'),
            "normalized text must contain zero raw '~': {cleaned:?}"
        );
        assert_eq!(
            cleaned,
            "Hmotnost: 800kg\nVýkon: 22 HP\nMax. rychlost: 45 mph\nKlasický vůz"
        );

        // 2. Verify EXTREME (chapter_number == 99) does NOT receive "KAPITOLA 99 — " prefix.
        let root =
            std::env::temp_dir().join(format!("lhr-hud-m40-extreme-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let mut session =
            MissionLoadSession::new(installation, Pc24PrecisionState::new(false)).unwrap();
        {
            let gs = session.gameplay_tick_state_mut();
            gs.enable_synthetic_chapter_fallback("EXTREME", [0.0, 0.0, 0.0], 0.0);
            gs.elapsed_ms = 500;
        }
        let extreme_tel = telemetry_from_session_with_text(
            &session,
            None,
            false,
            0.0,
            0,
            0.0,
            [0.0, 0.0, 0.0],
            0.0,
            "EXTREME",
            "FOLLOW",
            10,
        );
        let extreme_banner = extreme_tel
            .chapter_banner
            .as_deref()
            .expect("EXTREME opening <4s should emit chapter_banner");
        assert!(
            !extreme_banner.contains("KAPITOLA 99"),
            "EXTREME chapter_banner must omit 'KAPITOLA 99 — ': {extreme_banner:?}"
        );
        let _ = std::fs::remove_dir_all(&root);

        // 3. Verify single top banner & case-insensitive duplicate status_toast suppression.
        let (w, h) = (1280u32, 720u32);
        let mission_only = LiveHudTelemetry {
            mission_banner: Some("ODEMČEN PROTOTYP: Crazy Horse!".into()),
            ..LiveHudTelemetry::default()
        };
        let mut stacked_dup = mission_only.clone();
        stacked_dup.chapter_banner = Some("Extrémní jízda".into());
        stacked_dup.status_toast = Some("odemčen prototyp: crazy horse!".into());

        let mut rgba_mission_only = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_stacked_dup = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_mission_only, w, h, &mission_only);
        composite_hud_rgba8(&mut rgba_stacked_dup, w, h, &stacked_dup);
        assert_eq!(
            rgba_mission_only, rgba_stacked_dup,
            "chapter_banner and duplicate status_toast must be suppressed when mission_banner is active"
        );

        // Also verify duplicate toast matching chapter_banner (when mission_banner is None) is suppressed.
        let chapter_only = LiveHudTelemetry {
            chapter_banner: Some("Extrémní jízda".into()),
            ..LiveHudTelemetry::default()
        };
        let mut chapter_dup_toast = chapter_only.clone();
        chapter_dup_toast.status_toast = Some("EXTRÉMNÍ JÍZDA".into());
        let mut rgba_chapter_only = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_chapter_dup = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_chapter_only, w, h, &chapter_only);
        composite_hud_rgba8(&mut rgba_chapter_dup, w, h, &chapter_dup_toast);
        assert_eq!(
            rgba_chapter_only, rgba_chapter_dup,
            "status_toast duplicating chapter_banner (case-insensitive) must be suppressed"
        );
    }

    #[test]
    fn milestone43_police_ticket_arrest_busted_and_championship_hud_overlays() {
        let (w, h) = (1280u32, 720u32);
        let assets = synthetic_hud_assets();

        // 1. Tier 1 Ticket prompt pill renders cleanly below top-center police badge.
        let mut base = LiveHudTelemetry {
            police_alert: PoliceAlertKind::Speeding,
            police_progress: 0.4,
            police_tier: 1,
            fps_or_tick: 24,
            ..LiveHudTelemetry::default()
        };
        let mut rgba_no_prompt = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_no_prompt, w, h, &base);

        base.police_prompt = Some("POLICIE — ZASTAVTE A ZAPLAŤTE POKUTU ($20)".into());
        let mut rgba_ticket = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_ticket, w, h, &base);
        assert_ne!(
            rgba_no_prompt, rgba_ticket,
            "Tier 1 ticket prompt pill must paint visible pixels below the police badge"
        );
        assert!(
            count_nonzero_alpha(&rgba_ticket, w, 340, 50, 940, 115) > 1_000,
            "ticket prompt pill region must contain rendered pixels"
        );

        // 2. Tier 2 Arrest progress bar ("ZATČENÍ...") grows visibly with arrest_progress.
        let mut arrest_low = LiveHudTelemetry {
            police_alert: PoliceAlertKind::Wanted,
            police_progress: 0.65,
            police_tier: 2,
            police_prompt: Some("ZATČENÍ...".into()),
            arrest_progress: 0.25,
            fps_or_tick: 40,
            ..LiveHudTelemetry::default()
        };
        let mut rgba_arrest_low = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_arrest_low, w, h, &arrest_low);

        arrest_low.arrest_progress = 0.85;
        let mut rgba_arrest_high = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_arrest_high, w, h, &arrest_low);
        assert_ne!(
            rgba_arrest_low, rgba_arrest_high,
            "increasing arrest_progress must advance the ZATČENÍ progress bar"
        );

        // 3. Busted banner ("ZATČEN") renders distinct pixels from standard "KONEC HRY".
        let dead_tel = LiveHudTelemetry {
            game_over: true,
            busted: false,
            ..LiveHudTelemetry::default()
        };
        let busted_tel = LiveHudTelemetry {
            game_over: true,
            busted: true,
            police_tier: 2,
            arrest_progress: 1.0,
            ..LiveHudTelemetry::default()
        };
        let mut rgba_dead = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_busted = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_dead, w, h, &dead_tel);
        composite_hud_rgba8(&mut rgba_busted, w, h, &busted_tel);
        assert_ne!(
            rgba_dead, rgba_busted,
            "ZATČEN busted banner must differ visually from KONEC HRY"
        );
        assert!(count_nonzero_alpha(&rgba_busted, w, 400, 290, 880, 430) > 20_000);

        // 4. Racing Championship racing strip + Standings/Podium parchment modal.
        let standings = vec![
            ("Tommy Angelo".to_string(), 30, "01:12.40".to_string()),
            ("Martin Lichtenberg".to_string(), 24, "01:13.85".to_string()),
            ("Mark Greenway".to_string(), 19, "01:15.10".to_string()),
            ("David Vincent".to_string(), 15, "01:16.90".to_string()),
        ];
        let racing_strip_tel = LiveHudTelemetry {
            in_car: true,
            speed_kmh: 142.0,
            championship_hud: Some(ChampionshipHudOverlay {
                progress: None,
                phase_label: "KOLO 2/3  |  POZICE 1/4".into(),
                round_label: "ZÁVOD 1/3: Autodrom — Klasický okruh (3 KOL)".into(),
                difficulty_label: "Střední (1.00x)".into(),
                car_label: "Brubaker 4WD".into(),
                best_lap_label: "01:12.40".into(),
                trophy_banner: None,
                standings: standings.clone(),
                show_modal: false,
                footer_hint: "Velká cena Lost Heaven".into(),
            }),
            ..LiveHudTelemetry::default()
        };
        let mut rgba_strip = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba_strip, w, h, &racing_strip_tel, Some(&assets));
        assert!(count_nonzero_alpha(&rgba_strip, w, 420, 10, 860, 75) > 5_000);

        let podium_modal_tel = LiveHudTelemetry {
            championship_hud: Some(ChampionshipHudOverlay {
                progress: None,
                phase_label: "KONEČNÉ POŘADÍ — STUPNĚ VÍTĚZŮ".into(),
                round_label: "ZÁVOD 3/3: Velká cena Lost Heaven (Finále) (5 KOL)".into(),
                difficulty_label: "Těžká (1.18x)".into(),
                car_label: "Caesar 8C Mostro".into(),
                best_lap_label: "01:08.15".into(),
                trophy_banner: Some("ZLATÝ POHÁR — ŠAMPION VELKÉ CENY LOST HEAVEN!".into()),
                standings,
                show_modal: true,
                footer_hint: "[Enter] Nový šampionát   [Esc] Menu".into(),
            }),
            ..LiveHudTelemetry::default()
        };
        let mut rgba_modal = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba_modal, w, h, &podium_modal_tel, Some(&assets));
        assert!(count_nonzero_alpha(&rgba_modal, w, 300, 140, 980, 580) > 100_000);

        let mut save_error = podium_modal_tel.clone();
        save_error.status_toast = Some("Chyba uložení".into());
        let mut with_error = vec![0; rgba_modal.len()];
        composite_hud_rgba8_with_assets(&mut with_error, w, h, &save_error, Some(&assets));
        let header_start = (w * (h * 15 / 100) * 4) as usize;
        assert_ne!(&with_error[..header_start], &rgba_modal[..header_start]);
        assert_eq!(&with_error[header_start..], &rgba_modal[header_start..]);

        // 5. Tiny/degenerate viewports + NaN/Inf arrest_progress must never panic.
        let mut edge_tel = arrest_low;
        edge_tel.arrest_progress = f32::NAN;
        for tel in [
            &base,
            &edge_tel,
            &busted_tel,
            &racing_strip_tel,
            &podium_modal_tel,
            &save_error,
        ] {
            for (vw, vh) in [(0u32, 0u32), (1, 1), (8, 8), (32, 24), (64, 64), (320, 200)] {
                let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
                composite_hud_rgba8_with_assets(&mut buf, vw, vh, tel, Some(&assets));
                composite_hud_rgba8(&mut buf, vw, vh, tel);
            }
        }

        // 6. B6: Banners offset cleanly below police pursuit overlay and championship strip,
        //    and status_toast duplicating police_prompt is suppressed.
        let layout = HudLayout::for_viewport(w, h);
        let mut stacked_police = LiveHudTelemetry {
            police_alert: PoliceAlertKind::Wanted,
            police_progress: 0.8,
            police_tier: 3,
            police_prompt: Some("POLICIE — STŘELBA A ZÁTARASY!".into()),
            mission_banner: Some("ZÁTĚŽOVÁ ZKOUŠKA".into()),
            ..LiveHudTelemetry::default()
        };
        let top_bottom = top_center_status_bottom(w, h, &layout, &stacked_police)
            .expect("top_center_status_bottom should be Some during Tier 3 police prompt");
        let banner_geom = mission_banner_geometry(w, h, &layout, &stacked_police)
            .expect("mission_banner_geometry expected");
        assert!(
            banner_geom.y >= top_bottom,
            "mission_banner ({}) must stack cleanly below police pursuit overlay ({top_bottom})",
            banner_geom.y
        );

        let mut rgba_no_dup = vec![0u8; (w as usize) * (h as usize) * 4];
        stacked_police.mission_banner = None;
        composite_hud_rgba8(&mut rgba_no_dup, w, h, &stacked_police);
        stacked_police.status_toast = Some("POLICIE: STŘELBA — ZÁTARASY AKTIVNÍ!".into());
        let mut rgba_with_dup = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_with_dup, w, h, &stacked_police);
        assert_eq!(
            rgba_no_dup, rgba_with_dup,
            "status_toast duplicating active police_prompt must be suppressed"
        );

        let mut champ_banner_tel = racing_strip_tel.clone();
        champ_banner_tel.mission_banner = Some("KOLO 2 / 3".into());
        let strip_bottom = top_center_status_bottom(w, h, &layout, &champ_banner_tel)
            .expect("top_center_status_bottom should account for championship strip");
        let champ_banner_geom = mission_banner_geometry(w, h, &layout, &champ_banner_tel)
            .expect("championship mission banner expected");
        assert!(
            champ_banner_geom.y >= strip_bottom,
            "mission_banner ({}) must stack below championship racing strip ({strip_bottom})",
            champ_banner_geom.y
        );
    }

    #[test]
    fn m48_responsive_widescreen_hidpi_scaling_and_ultrawide_safe_inset() {
        // 1. Proportional HiDPI scale factors across 720p, 1080p, 1440p, 4K.
        let cases = [
            (1280u32, 720u32, 1.0_f32, 2_i32),
            (1920, 1080, 1.5, 3),
            (2560, 1440, 2.0, 4),
            (3840, 2160, 3.0, 6),
        ];
        for (w, h, expected_scale, expected_bmp_scale) in cases {
            let layout = HudLayout::for_viewport(w, h);
            assert!(
                (layout.scale - expected_scale).abs() < 1e-4,
                "{w}x{h}: expected scale {expected_scale}, got {}",
                layout.scale
            );
            assert!(
                layout.safe_x.abs() < 1e-4,
                "{w}x{h} (16:9): expected safe_x == 0.0, got {}",
                layout.safe_x
            );
            assert_eq!(
                hud_bitmap_text_scale(w, layout.scale),
                expected_bmp_scale,
                "{w}x{h}: unexpected hud_bitmap_text_scale"
            );
            let carcyc = carcyclopedia_plate_geometry(w, h);
            assert!(
                (carcyc.scale - expected_scale).abs() < 1e-4,
                "{w}x{h}: carcyclopedia scale expected {expected_scale}, got {}",
                carcyc.scale
            );
        }

        // Low-res / 4:3 preserves exact legacy behavior and bitmap text scale.
        assert_eq!(hud_bitmap_text_scale(640, 1.0), 1);
        let l1024 = HudLayout::for_viewport(1024, 768);
        assert!((l1024.scale - 1.0).abs() < 1e-4);
        assert!(l1024.safe_x.abs() < 1e-4);

        // 2. Ultrawide 2560x1080 applies symmetric positive safe_x inset with zero overlap.
        let uw_w = 2560u32;
        let uw_h = 1080u32;
        let uw = HudLayout::for_viewport(uw_w, uw_h);
        assert!((uw.scale - 1.5).abs() < 1e-4);
        assert!(
            uw.safe_x > 250.0,
            "2560x1080 should have positive ultrawide safe_x inset, got {}",
            uw.safe_x
        );
        let left_edge = uw.radar_cx - uw.radar_outer_r;
        let right_edge = uw_w as f32 - (uw.speedo_cx + uw.speedo_outer_r);
        assert!(
            left_edge > uw.safe_x && right_edge > uw.safe_x,
            "radar ({left_edge}) and speedo ({right_edge}) must sit inside safe_x ({})",
            uw.safe_x
        );

        let tel = LiveHudTelemetry {
            in_car: true,
            objective_text: Some("Dojeď do Salieriho baru v Little Italy".into()),
            mission_banner: Some("MISE SPLNĚNA".into()),
            chapter_banner: Some("KAPITOLA 8 — KNĚZ".into()),
            status_toast: Some("Hra uložena".into()),
            ..LiveHudTelemetry::default()
        };

        let rect_overlaps = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| -> bool {
            a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
        };

        for (w, h) in [
            (1024u32, 768u32),
            (1280, 720),
            (1920, 1080),
            (2560, 1440),
            (3840, 2160),
            (2560, 1080),
        ] {
            let layout = HudLayout::for_viewport(w, h);
            let obj = objective_card_geometry(w, h, &layout, &tel, None)
                .expect("objective card geometry expected");
            let mb = mission_banner_geometry(w, h, &layout, &tel)
                .expect("mission banner geometry expected");
            let cb = chapter_banner_geometry(w, h, &layout, &tel)
                .expect("chapter banner geometry expected");
            let radar_rect = (
                layout.radar_cx - layout.radar_outer_r,
                layout.radar_cy - layout.radar_outer_r,
                layout.radar_outer_r * 2.0,
                layout.radar_outer_r * 2.0,
            );
            let obj_rect = (obj.x, obj.y, obj.w, obj.h);
            let mb_rect = (mb.x, mb.y, mb.w, mb.h);
            let cb_rect = (cb.x, cb.y, cb.w, cb.h);

            assert!(
                !rect_overlaps(radar_rect, obj_rect),
                "{w}x{h}: radar overlaps objective card"
            );
            assert!(
                !rect_overlaps(mb_rect, obj_rect),
                "{w}x{h}: mission banner {mb_rect:?} overlaps objective card {obj_rect:?}"
            );
            assert!(
                !rect_overlaps(cb_rect, obj_rect),
                "{w}x{h}: chapter banner {cb_rect:?} overlaps objective card {obj_rect:?}"
            );
            assert!(
                !rect_overlaps(radar_rect, mb_rect),
                "{w}x{h}: radar overlaps mission banner"
            );
        }
    }

    #[test]
    fn m47_sniper_scope_overlay_darkens_corners_preserves_aperture_and_draws_reticle() {
        let w = 640u32;
        let h = 360u32;
        // Start with a bright neutral-ivory scene background so darkening vs preservation is unambiguous.
        let mut rgba = vec![200u8; (w as usize) * (h as usize) * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        draw_sniper_scope_overlay(&mut rgba, w, h);

        let luma = |x: u32, y: u32| -> u8 {
            let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
            ((rgba[i] as u32 * 299 + rgba[i + 1] as u32 * 587 + rgba[i + 2] as u32 * 114) / 1000)
                as u8
        };

        // 1. All four corners must be darkened opaque matte (< 20 luminance).
        for (cx, cy) in [(4, 4), (w - 5, 4), (4, h - 5), (w - 5, h - 5)] {
            assert!(
                luma(cx, cy) < 20,
                "corner ({cx},{cy}) should be darkened (< 20 luma), got {}",
                luma(cx, cy)
            );
        }

        // 2. Center aiming intersection is darkened by the black crosshair hairlines.
        assert!(
            luma(w / 2, h / 2) < 40,
            "center intersection should show dark crosshair hairline, got {}",
            luma(w / 2, h / 2)
        );
        // Horizontal and vertical hairlines inside the aperture are drawn cleanly.
        assert!(
            luma(w / 2 + 40, h / 2) < 40,
            "horizontal hairline should be drawn"
        );
        assert!(
            luma(w / 2, h / 2 - 40) < 40,
            "vertical hairline should be drawn"
        );

        // 3. Clear center optical aperture off the hairlines preserves the bright scene.
        for (ax, ay) in [
            (w / 2 + 28, h / 2 - 28),
            (w / 2 - 28, h / 2 - 28),
            (w / 2 + 28, h / 2 + 28),
            (w / 2 - 28, h / 2 + 28),
        ] {
            assert!(
                luma(ax, ay) > 180,
                "clear aperture pixel ({ax},{ay}) should remain bright (> 180), got {}",
                luma(ax, ay)
            );
        }

        // 4. Composite integration: suppresses hip-fire crosshair when sniper_scope_active,
        //    and respects pause_menu / full_map_open.
        let mut tel = LiveHudTelemetry {
            weapon_label: Some("SPRINGFIELD".into()),
            weapon_ammo: Some((5, 20)),
            weapon_holstered: false,
            sniper_scope_active: true,
            ..LiveHudTelemetry::default()
        };
        let mut scoped_buf = vec![180u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut scoped_buf, w, h, &tel);
        assert!(
            scoped_buf[0] < 20 && scoped_buf[1] < 20 && scoped_buf[2] < 20,
            "composite_hud_rgba8 should draw sniper scope matte at top-left corner"
        );

        // When pause_menu is open, scope overlay must NOT run.
        tel.pause_menu = Some(PauseMenuOverlay::czech_default(0));
        let mut paused_buf = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut paused_buf, w, h, &tel);

        // Tiny/degenerate viewports must never panic.
        for (vw, vh) in [(0u32, 0u32), (1, 1), (8, 8), (32, 24)] {
            let mut buf = vec![128u8; (vw as usize) * (vh as usize) * 4];
            draw_sniper_scope_overlay(&mut buf, vw, vh);
        }
    }

    #[test]
    fn m47_city_service_prompt_renders_cleanly_solo_and_stacked_above_interaction_prompt() {
        let w = 1280u32;
        let h = 720u32;
        let layout = HudLayout::for_viewport(w, h);

        let prompts = [
            "[E] Natankovat plnou nádrž ($25)",
            "[G] Salieriho garáž",
            "[B] Zbrojnice Yellow Pete",
        ];

        for prompt in prompts {
            let tel = LiveHudTelemetry {
                city_service_prompt: Some(prompt.into()),
                ..LiveHudTelemetry::default()
            };
            let geom = city_service_prompt_geometry(w, h, &layout, &tel, None)
                .expect("city_service_prompt_geometry expected");
            assert!(geom.w > 80.0 && geom.h >= 18.0);

            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            composite_hud_rgba8(&mut rgba, w, h, &tel);
            let x0 = geom.x.floor().max(0.0) as u32;
            let y0 = geom.y.floor().max(0.0) as u32;
            let x1 = (geom.x + geom.w).ceil().min(w as f32) as u32;
            let y1 = (geom.y + geom.h).ceil().min(h as f32) as u32;
            assert!(
                count_nonzero_alpha(&rgba, w, x0, y0, x1, y1) > 1000,
                "city_service_prompt '{prompt}' should render visible pixels"
            );
        }

        // When both interaction_prompt and city_service_prompt are set, city_service_prompt
        // stacks cleanly above interaction_prompt with zero overlap.
        let stacked = LiveHudTelemetry {
            interaction_prompt: Some("[E] Nastoupit do auta".into()),
            city_service_prompt: Some("[E] Natankovat plnou nádrž ($25)".into()),
            subtitle_text: Some("Zajeď na pumpu v Little Italy.".into()),
            ..LiveHudTelemetry::default()
        };
        let interact_g = interaction_prompt_geometry(w, h, &layout, &stacked, None)
            .expect("interaction_prompt_geometry expected");
        let service_g = city_service_prompt_geometry(w, h, &layout, &stacked, None)
            .expect("city_service_prompt_geometry expected");
        assert!(
            service_g.y + service_g.h <= interact_g.y,
            "city_service_prompt bottom ({}) must sit above interaction_prompt top ({})",
            service_g.y + service_g.h,
            interact_g.y
        );

        // Safe across tiny and ultrawide viewports.
        for (vw, vh) in [(0u32, 0u32), (1, 1), (32, 24), (2560, 1080)] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8(&mut buf, vw, vh, &stacked);
        }
    }

    #[test]
    fn m51b_city_service_radar_blips_render_on_mini_radar_full_map_and_city_telemetry() {
        let w = 1280u32;
        let h = 720u32;

        // 1. Place all 3 new city service blip kinds close to the player so they
        //    appear inside the circular mini-radar and on the full city map.
        let mut tel = LiveHudTelemetry {
            player_pos: [0.0, 0.0, 0.0],
            player_yaw_rad: 0.0,
            traffic_blips: vec![
                RadarBlip {
                    world_xz: [30.0, 0.0],
                    kind: RadarBlipKind::GasStation,
                },
                RadarBlip {
                    world_xz: [-30.0, 0.0],
                    kind: RadarBlipKind::Garage,
                },
                RadarBlip {
                    world_xz: [0.0, 30.0],
                    kind: RadarBlipKind::Gunshop,
                },
            ],
            ..LiveHudTelemetry::default()
        };

        // Mini-radar GPU quads include the 3 service blips (baseline vs with blips).
        let base_tel = LiveHudTelemetry::default();
        let base_quads = build_hud_overlay_vertices(&base_tel, [w, h]);
        let svc_quads = build_hud_overlay_vertices(&tel, [w, h]);
        assert!(
            svc_quads.len() >= base_quads.len() + 7,
            "GPU overlay should emit quads for GasStation (2), Garage (2), Gunshop (3)"
        );

        // Mini-radar software compositor renders distinct emerald-green, steel-blue, and crimson pixels.
        let mut mini_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut mini_rgba, w, h, &tel);
        let has_color = |buf: &[u8], target: [u8; 3], tol: i32| -> bool {
            buf.as_chunks::<4>().0.iter().any(|px| {
                px[3] > 200
                    && (px[0] as i32 - target[0] as i32).abs() <= tol
                    && (px[1] as i32 - target[1] as i32).abs() <= tol
                    && (px[2] as i32 - target[2] as i32).abs() <= tol
            })
        };
        assert!(
            has_color(&mini_rgba, [46, 204, 113], 24),
            "mini-radar should render emerald-green GasStation blip"
        );
        assert!(
            has_color(&mini_rgba, [52, 152, 219], 24),
            "mini-radar should render steel-blue Garage blip"
        );
        assert!(
            has_color(&mini_rgba, [231, 76, 60], 24),
            "mini-radar should render crimson Gunshop blip"
        );

        // Full Lost Heaven city map renders all 3 city service blips distinctly as well
        // (use authentic city-scale spacing so markers don't sit underneath Tommy's chevron).
        tel.full_map_open = true;
        tel.player_pos = [600.0, 0.0, 600.0];
        tel.traffic_blips = vec![
            RadarBlip {
                world_xz: [-1200.0, -400.0],
                kind: RadarBlipKind::GasStation,
            },
            RadarBlip {
                world_xz: [-1768.0, 26.0],
                kind: RadarBlipKind::Garage,
            },
            RadarBlip {
                world_xz: [-158.0, -45.0],
                kind: RadarBlipKind::Gunshop,
            },
        ];
        let mut map_rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut map_rgba, w, h, &tel);
        assert!(
            has_color(&map_rgba, [46, 204, 113], 24),
            "full city map should render emerald-green GasStation blip"
        );
        assert!(
            has_color(&map_rgba, [52, 152, 219], 24),
            "full city map should render steel-blue Garage blip"
        );
        assert!(
            has_color(&map_rgba, [231, 76, 60], 24),
            "full city map should render crimson Gunshop blip"
        );

        // 2. telemetry_from_session_with_text appends all 5 retail city service blips
        //    on open city maps (e.g. FREERIDE, EXTREME) and omits them on non-city maps.
        let root = std::env::temp_dir().join(format!(
            "lhr-hud-m51b-city-services-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let installation = lhr_assets::Installation::open(&root).unwrap();
        let session = MissionLoadSession::new(
            installation,
            crate::native_precision::Pc24PrecisionState::new(false),
        )
        .unwrap();
        let freeride_hud = telemetry_from_session_with_text(
            &session,
            None,
            false,
            0.0,
            0,
            0.0,
            [0.0, 0.0, 0.0],
            0.0,
            "FREERIDE",
            "CHASE",
            1,
        );
        let gas_count = freeride_hud
            .traffic_blips
            .iter()
            .filter(|b| b.kind == RadarBlipKind::GasStation)
            .count();
        let garage_count = freeride_hud
            .traffic_blips
            .iter()
            .filter(|b| b.kind == RadarBlipKind::Garage)
            .count();
        let gunshop_count = freeride_hud
            .traffic_blips
            .iter()
            .filter(|b| b.kind == RadarBlipKind::Gunshop)
            .count();
        assert_eq!(gas_count, crate::city_services::RETAIL_GAS_STATIONS.len());
        assert_eq!(garage_count, 1);
        assert_eq!(gunshop_count, 1);

        let tutorial_hud = telemetry_from_session_with_text(
            &session,
            None,
            false,
            0.0,
            0,
            0.0,
            [0.0, 0.0, 0.0],
            0.0,
            "TUTORIAL",
            "CHASE",
            1,
        );
        assert!(!tutorial_hud.traffic_blips.iter().any(|b| matches!(
            b.kind,
            RadarBlipKind::GasStation | RadarBlipKind::Garage | RadarBlipKind::Gunshop
        )));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m51b_fast_sniper_scope_overlay_preserves_bezel_vignette_and_reticle_without_sqrt() {
        let w = 800u32;
        let h = 450u32;
        let mut rgba = vec![220u8; (w as usize) * (h as usize) * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        draw_sniper_scope_overlay(&mut rgba, w, h);

        let pixel = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y as usize) * (w as usize) + (x as usize)) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };

        let min_dim = (w as f32).min(h as f32);
        let r_aperture = 0.42 * min_dim;
        let bezel_w = (min_dim * 0.012).clamp(1.5, 10.0);
        let cy = h / 2;

        // 1. Outside bezel -> opaque matte [6, 6, 8, 255].
        assert_eq!(pixel(10, 10), [6, 6, 8, 255]);

        // 2. Mid-bezel along +X (off horizontal hairline via +Y offset on 45° diagonal) -> brass [132, 108, 66, 255].
        let diag = std::f32::consts::FRAC_1_SQRT_2;
        let r_brass_mid = r_aperture + bezel_w * 0.50;
        let bx = ((w as f32) * 0.5 + r_brass_mid * diag) as u32;
        let by = ((h as f32) * 0.5 - r_brass_mid * diag) as u32;
        assert_eq!(
            pixel(bx, by),
            [132, 108, 66, 255],
            "brass bezel ring should be rendered accurately using dist_sq"
        );

        // 3. Subtle optical vignette inside aperture rim is darker than clear center (220)
        //    yet brighter than outer matte (6).
        let r_vig_mid = r_aperture * 0.94;
        let vx = ((w as f32) * 0.5 + r_vig_mid * diag) as u32;
        let vy = ((h as f32) * 0.5 - r_vig_mid * diag) as u32;
        let vig_r = pixel(vx, vy)[0];
        assert!(
            vig_r > 80 && vig_r < 215,
            "vignette pixel should smoothly darken 220 -> (80..215), got {vig_r}"
        );

        // 4. Clear center aperture off hairlines stays untouched at 220.
        let cx_off = (w / 2) + 35;
        let cy_off = cy - 35;
        assert_eq!(pixel(cx_off, cy_off), [220, 220, 220, 255]);
    }

    #[test]
    fn m56a_retail_64x256_1int_slices_health_and_weapon_without_full_height_stretch() {
        // Verify exact UV-derived sub-rects on retail 64x256, synthetic 256x256, and small placeholder.
        let sentinel = [10, 240, 245, 255]; // Bright cyan outside valid health/ammo sub-rects.
        let mut retail = make_solid_texture(64, 256, sentinel);
        // Ammo plate: [0, 1, 63, 23] -> warm bronze.
        for y in 1..24 {
            for x in 0..63 {
                let idx = (y * 64 + x) * 4;
                retail.rgba[idx..idx + 4].copy_from_slice(&[192, 138, 62, 255]);
            }
        }
        // Tommy health plate: [0, 73, 51, 23] -> olive-gold.
        for y in 73..96 {
            for x in 0..51 {
                let idx = (y * 64 + x) * 4;
                retail.rgba[idx..idx + 4].copy_from_slice(&[132, 168, 86, 255]);
            }
        }

        let health_rect = int_hud_health_src_rect(&retail);
        let ammo_rect = int_hud_ammo_src_rect(&retail);
        assert_eq!(health_rect, [0, 73, 51, 23]);
        assert_eq!(ammo_rect, [0, 1, 63, 23]);
        assert_ne!(
            health_rect[3], 256,
            "health slice must NOT stretch full 256 height"
        );
        assert_ne!(
            ammo_rect[3], 256,
            "ammo slice must NOT stretch full 256 height"
        );

        let synth_256 = make_solid_texture(256, 256, [120, 120, 120, 255]);
        assert_eq!(int_hud_health_src_rect(&synth_256), [0, 73, 204, 23]);
        assert_eq!(int_hud_ammo_src_rect(&synth_256), [0, 1, 252, 23]);

        let tiny = make_solid_texture(16, 16, [120, 120, 120, 255]);
        assert_eq!(int_hud_health_src_rect(&tiny), [0, 0, 16, 16]);
        assert_eq!(int_hud_ammo_src_rect(&tiny), [0, 0, 16, 16]);

        let mut assets = synthetic_hud_assets();
        assets.int_hud = Some(retail);
        let mut hud = sample_telemetry(false);
        hud.health = 80;
        hud.weapon_label = Some("COLT 1911".into());
        hud.weapon_ammo = Some((7, 21));
        hud.weapon_holstered = false;

        let (w, h) = (1280u32, 720u32);
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8_with_assets(&mut rgba, w, h, &hud, Some(&assets));

        let mut sentinel_leaks = 0usize;
        let mut health_plate_px = 0usize;
        let mut ammo_plate_px = 0usize;
        for py in (h - 120)..(h - 12) {
            for px in 16..245 {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                let [r, g, b, a] = [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]];
                if a > 120 && r < 40 && g > 200 && b > 200 {
                    sentinel_leaks += 1;
                }
                if py >= h - 60 && a > 200 && g > 140 && r > 100 && b < 110 {
                    health_plate_px += 1;
                }
                if py < h - 60 && a > 200 && r > 160 && g > 110 && b < 90 {
                    ammo_plate_px += 1;
                }
            }
        }
        assert_eq!(
            sentinel_leaks, 0,
            "retail 64x256 1int.tga must not bleed pixels outside health/ammo sub-rects"
        );
        assert!(
            health_plate_px >= 400,
            "expected olive-gold Tommy health plate pixels, got {health_plate_px}"
        );
        assert!(
            ammo_plate_px >= 400,
            "expected bronze ammo plate pixels, got {ammo_plate_px}"
        );
    }

    #[test]
    fn m56a_0textura_police_icons_slice_ticket_handcuffs_and_gun_per_tier() {
        let sentinel = [20, 245, 30, 255]; // Bright green outside the 3 icon rects.
        let mut tex = make_solid_texture(128, 256, sentinel);
        // Symbol 2 (Handcuffs / Wanted): [0, 0, 117, 59] -> cyan-silver.
        for y in 0..59 {
            for x in 0..117 {
                let idx = (y * 128 + x) * 4;
                tex.rgba[idx..idx + 4].copy_from_slice(&[120, 220, 245, 255]);
            }
        }
        // Symbol 3 (Gun / Shootout): [0, 61, 64, 71] -> orange-copper.
        for y in 61..132 {
            for x in 0..64 {
                let idx = (y * 128 + x) * 4;
                tex.rgba[idx..idx + 4].copy_from_slice(&[240, 120, 30, 255]);
            }
        }
        // Symbol 1 (Ticket / Speeding): [24, 149, 79, 70] -> yellow-gold.
        for y in 149..219 {
            for x in 24..103 {
                let idx = (y * 128 + x) * 4;
                tex.rgba[idx..idx + 4].copy_from_slice(&[240, 210, 40, 255]);
            }
        }

        assert_eq!(
            police_icon_src_rect(&tex, PoliceAlertKind::Speeding, 1),
            [24, 149, 79, 70]
        );
        assert_eq!(
            police_icon_src_rect(&tex, PoliceAlertKind::Wanted, 2),
            [0, 0, 117, 59]
        );
        assert_eq!(
            police_icon_src_rect(&tex, PoliceAlertKind::Wanted, 3),
            [0, 61, 64, 71]
        );
        let small = make_solid_texture(16, 16, [255, 255, 255, 255]);
        assert_eq!(
            police_icon_src_rect(&small, PoliceAlertKind::Wanted, 2),
            [0, 0, 16, 16]
        );

        let mut assets = synthetic_hud_assets();
        assets.police_icons = Some(tex);
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        let render_tier = |alert: PoliceAlertKind, tier: u8| {
            let mut tel = sample_telemetry(true);
            tel.police_alert = alert;
            tel.police_tier = tier;
            tel.police_progress = 0.6;
            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            let mut canvas = Canvas {
                rgba: &mut rgba,
                width: w as i32,
                height: h as i32,
            };
            draw_police_alert_badge(&mut canvas, &layout, &tel, Some(&assets));
            rgba
        };

        let ticket_buf = render_tier(PoliceAlertKind::Speeding, 1);
        let cuffs_buf = render_tier(PoliceAlertKind::Wanted, 2);
        let gun_buf = render_tier(PoliceAlertKind::Wanted, 3);

        for (label, buf) in [
            ("ticket", &ticket_buf),
            ("cuffs", &cuffs_buf),
            ("gun", &gun_buf),
        ] {
            let green_leaks = buf
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 120 && p[1] > 210 && p[0] < 60 && p[2] < 60)
                .count();
            assert_eq!(
                green_leaks, 0,
                "0textura.tga {label} icon leaked pixels from outside its sub-rect"
            );
        }

        // Verify each tier rendered its own unique icon color in the top-center icon area.
        let count_matching = |buf: &[u8], pred: fn(&[u8; 4]) -> bool| -> usize {
            buf.as_chunks::<4>().0.iter().filter(|p| pred(p)).count()
        };
        assert!(
            count_matching(&ticket_buf, |p| p[3] > 200
                && p[0] > 210
                && p[1] > 180
                && p[2] < 70)
                > 150,
            "Speeding tier must render yellow ticket icon"
        );
        assert!(
            count_matching(&cuffs_buf, |p| p[3] > 200
                && p[0] < 150
                && p[1] > 190
                && p[2] > 210)
                > 250,
            "Wanted tier must render cyan handcuffs icon"
        );
        assert!(
            count_matching(&gun_buf, |p| p[3] > 200
                && p[0] > 210
                && p[1] > 90
                && p[1] < 150
                && p[2] < 60)
                > 150,
            "Shootout tier must render orange gun icon"
        );
    }

    #[test]
    fn m56a_speedometer_mph_textures_analog_rpm_fuel_low_fuel_and_limiter_lamp() {
        let make_dial_atlas = |face_rgb: [u8; 3]| {
            let mut tex = lhr_assets::Texture {
                width: 256,
                height: 256,
                rgba: [0, 0, 0, 0].repeat(256 * 256),
            };
            for y in 2..162 {
                for x in 95..255 {
                    let i = (y * 256 + x) * 4;
                    tex.rgba[i..i + 4].copy_from_slice(&[face_rgb[0], face_rgb[1], face_rgb[2], 0]);
                }
            }
            tex
        };

        let mut assets = MafiaHudAssets {
            tachometer_day: Some(make_dial_atlas([205, 195, 175])),
            tachometer_night: Some(make_dial_atlas([40, 75, 55])),
            tachometer_day_mph: Some(make_dial_atlas([165, 185, 225])),
            tachometer_night_mph: Some(make_dial_atlas([55, 65, 120])),
            fuel_warning: Some(make_solid_texture(16, 16, [245, 20, 180, 0])),
            ..Default::default()
        };

        // 1. Texture selection respects speedometer_mph + night mode with clean fallback.
        let (_, is_mph_day) = select_speedometer_dial(Some(&assets), false, true).unwrap();
        let (_, is_mph_night) = select_speedometer_dial(Some(&assets), true, true).unwrap();
        let (_, is_kmh_day) = select_speedometer_dial(Some(&assets), false, false).unwrap();
        assert!(is_mph_day && is_mph_night && !is_kmh_day);

        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        // 2. MPH dial face & 80 MPH (128.75 km/h) needle sweeps straight up to noon!
        let mut tel_mph = sample_telemetry(true);
        tel_mph.speedometer_mph = true;
        tel_mph.is_night_mission = false;
        tel_mph.speed_kmh = 80.0 / 0.621_371_2; // 80 MPH -> noon on 0..160 MPH dial
        tel_mph.car_rpm_norm = 0.10;
        tel_mph.car_fuel = 0.90;
        tel_mph.speed_limiter_on = false;

        let mut tel_kmh = tel_mph.clone();
        tel_kmh.speedometer_mph = false;

        let render = |tel: &LiveHudTelemetry, a: &MafiaHudAssets| {
            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            let mut canvas = Canvas {
                rgba: &mut rgba,
                width: w as i32,
                height: h as i32,
            };
            draw_speedometer_dial(&mut canvas, &layout, tel, Some(a));
            rgba
        };

        let buf_mph = render(&tel_mph, &assets);
        let buf_kmh = render(&tel_kmh, &assets);
        assert_ne!(buf_mph, buf_kmh);

        // Noon pixel above speedo center must hit the day needle color on 2intmph.tga at 80 MPH!
        let noon_idx = ((layout.speedo_cy.round() as usize - 40) * (w as usize)
            + layout.speedo_cx.round() as usize)
            * 4;
        assert_eq!(&buf_mph[noon_idx..noon_idx + 4], &[116, 19, 13, 255]);

        // MPH dial background pixel uses blue-tinted 2intmph.tga instead of cream 2int.tga.
        let face_idx = ((layout.speedo_cy.round() as usize - 16) * (w as usize)
            + (layout.speedo_cx.round() as usize + 20))
            * 4;
        assert!(
            buf_mph[face_idx + 2] > buf_kmh[face_idx + 2] + 30,
            "expected 2intmph.tga blue-tinted face vs 2int.tga cream face"
        );

        // 3. RPM needle responds to car_rpm_norm inside the docked RPM sub-dial.
        let mut tel_high_rpm = tel_mph.clone();
        tel_high_rpm.car_rpm_norm = 0.90;
        let buf_high_rpm = render(&tel_high_rpm, &assets);
        assert_ne!(
            buf_mph, buf_high_rpm,
            "RPM sub-dial needle must move with car_rpm_norm"
        );

        // 4. Fuel needle responds to car_fuel, and low-fuel <= 0.15 lights `2intbenal.tga`.
        let mut tel_low_fuel = tel_mph.clone();
        tel_low_fuel.car_fuel = 0.10;
        let buf_low_fuel = render(&tel_low_fuel, &assets);
        let warn_px_high = buf_mph
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 200 && p[0] > 210 && p[1] < 50 && p[2] > 150)
            .count();
        let warn_px_low = buf_low_fuel
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 200 && p[0] > 210 && p[1] < 50 && p[2] > 150)
            .count();
        assert_eq!(warn_px_high, 0, "low-fuel lamp must stay off at 90% fuel");
        assert!(
            warn_px_low >= 25,
            "low-fuel 2intbenal.tga lamp must illuminate at 10% fuel (got {warn_px_low} px)"
        );

        // Fallback glowing red low-fuel lamp when 2intbenal.tga is absent.
        assets.fuel_warning = None;
        let buf_low_fuel_fallback = render(&tel_low_fuel, &assets);
        assert_ne!(
            buf_mph, buf_low_fuel_fallback,
            "fallback low-fuel warning lamp must still render when 2intbenal.tga is absent"
        );

        // 5. Speed-limiter diamond lamp appears above-right of dial only when speed_limiter_on.
        let mut tel_limiter = tel_mph.clone();
        tel_limiter.speed_limiter_on = true;
        let buf_limiter = render(&tel_limiter, &assets);
        let lim_y0 = (layout.speedo_cy - layout.speedo_outer_r - 40.0).max(0.0) as u32;
        let lim_y1 = (layout.speedo_cy - layout.speedo_outer_r).max(0.0) as u32;
        let lim_x0 = (layout.speedo_cx + layout.speedo_outer_r * 0.25) as u32;
        let lim_x1 = (layout.speedo_cx + layout.speedo_outer_r).min(w as f32) as u32;
        assert_eq!(
            count_nonzero_alpha(&buf_mph, w, lim_x0, lim_y0, lim_x1, lim_y1),
            0,
            "speed-limiter lamp area should be empty when limiter is off"
        );
        assert!(
            count_nonzero_alpha(&buf_limiter, w, lim_x0, lim_y0, lim_x1, lim_y1) >= 200,
            "speed-limiter lamp must render above-right of speedometer when enabled"
        );

        // 6. Zero panics across degenerate, tiny, 4:3, 16:9, 21:9, and 4K viewports.
        for (vw, vh) in [
            (0u32, 0u32),
            (1, 1),
            (32, 24),
            (64, 64),
            (320, 200),
            (640, 480),
            (800, 600),
            (1280, 720),
            (1920, 1080),
            (2560, 1080),
            (3840, 2160),
        ] {
            let mut buf = vec![0u8; (vw as usize) * (vh as usize) * 4];
            composite_hud_rgba8_with_assets(&mut buf, vw, vh, &tel_limiter, Some(&assets));
        }
    }

    #[test]
    fn m56a_car_damage_bar_preserves_aspect_on_16_9_and_hud_layout_scales_uniformly() {
        // 1. draw_car_damage_bar preserves authentic ~63:23 (~2.74) aspect ratio on 16:9
        //    instead of stretching horizontally by 1.33x (~3.65).
        let expected_aspect = 63.0_f32 / 23.0_f32;
        for (w, h) in [(800u32, 600u32), (1280, 720), (1920, 1080)] {
            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            let mut canvas = Canvas {
                rgba: &mut rgba,
                width: w as i32,
                height: h as i32,
            };
            draw_car_damage_bar(&mut canvas, 1.0, None);
            let mut min_x = w;
            let mut max_x = 0u32;
            let mut min_y = h;
            let mut max_y = 0u32;
            for y in 0..h {
                for x in 0..w {
                    let a = rgba[((y as usize) * (w as usize) + (x as usize)) * 4 + 3];
                    if a > 0 {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                }
            }
            assert!(
                max_x > min_x && max_y > min_y,
                "{w}x{h}: car damage bar missing"
            );
            let rendered_w = (max_x - min_x + 1) as f32;
            let rendered_h = (max_y - min_y + 1) as f32;
            let aspect = rendered_w / rendered_h;
            assert!(
                (aspect - expected_aspect).abs() < 0.25,
                "{w}x{h}: car damage bar aspect {aspect:.2} drifted from uniform {expected_aspect:.2}"
            );
            let center_x = (min_x as f32 + max_x as f32) * 0.5;
            assert!(
                (center_x - w as f32 * 0.5).abs() <= 4.0,
                "{w}x{h}: car damage bar center {center_x} should be anchored near horizontal center"
            );
        }

        // 2. HudLayout::for_viewport scales uniformly below 640x360 and above 1280x720.
        assert!((HudLayout::for_viewport(320, 200).scale - 0.50).abs() < 1e-4);
        assert!((HudLayout::for_viewport(480, 270).scale - 0.75).abs() < 1e-4);
        assert!((HudLayout::for_viewport(640, 360).scale - 1.0).abs() < 1e-4);
        assert!((HudLayout::for_viewport(800, 600).scale - 1.0).abs() < 1e-4);
        assert!((HudLayout::for_viewport(1024, 768).scale - 1.0).abs() < 1e-4);
        assert!((HudLayout::for_viewport(1280, 720).scale - 1.0).abs() < 1e-4);
        assert!((HudLayout::for_viewport(1920, 1080).scale - 1.5).abs() < 1e-4);
        assert!((HudLayout::for_viewport(3840, 2160).scale - 3.0).abs() < 1e-4);
    }

    #[test]
    fn hud_overlay_fingerprint_detects_state_changes_and_skips_unchanged_frames() {
        let base = LiveHudTelemetry {
            health: 100,
            max_health: 100,
            in_car: true,
            speed_kmh: 48.0,
            speedometer_mph: false,
            car_gear: 2,
            car_rpm_norm: 0.45,
            player_pos: [12.0, 0.5, -34.0],
            player_yaw_rad: 0.25,
            mission_label: "FREERIDE".into(),
            camera_mode_label: "FOLLOW",
            weapon_label: Some("COLT 1911".into()),
            weapon_ammo: Some((7, 28)),
            weapon_holstered: false,
            fps_or_tick: 100,
            particle_tick: 100,
            suppress_2d_world_fx: true,
            ..LiveHudTelemetry::default()
        };
        let vp = [1280, 720];
        let base_fp = hud_overlay_fingerprint(vp, &base, false);

        // Unchanged HUD state with advancing idle tick counters must keep the
        // exact same fingerprint so CPU rasterization & GPU upload are skipped.
        let mut idle_next = base.clone();
        idle_next.fps_or_tick = 101;
        idle_next.particle_tick = 101;
        assert_eq!(
            hud_overlay_fingerprint(vp, &idle_next, false),
            base_fp,
            "idle tick progression without active animations must skip HUD rasterization"
        );

        // Health change.
        let mut changed = base.clone();
        changed.health = 85;
        assert_ne!(hud_overlay_fingerprint(vp, &changed, false), base_fp);

        // Speed change.
        let mut changed = base.clone();
        changed.speed_kmh = 52.5;
        assert_ne!(hud_overlay_fingerprint(vp, &changed, false), base_fp);

        // Pause menu open & selection change (also covers garage/gunshop modals).
        let mut paused = base.clone();
        paused.pause_menu = Some(PauseMenuOverlay::czech_default(0));
        let paused_fp = hud_overlay_fingerprint(vp, &paused, false);
        assert_ne!(paused_fp, base_fp);
        let mut paused_sel = paused.clone();
        paused_sel.pause_menu = Some(PauseMenuOverlay::czech_default(2));
        assert_ne!(hud_overlay_fingerprint(vp, &paused_sel, false), paused_fp);

        // Full city map open.
        let mut map = base.clone();
        map.full_map_open = true;
        assert_ne!(hud_overlay_fingerprint(vp, &map, false), base_fp);

        // Subtitle text change.
        let mut sub = base.clone();
        sub.subtitle_text = Some("Tady to máš, Tommy.".into());
        assert_ne!(hud_overlay_fingerprint(vp, &sub, false), base_fp);

        // Ammo change.
        let mut ammo = base.clone();
        ammo.weapon_ammo = Some((6, 28));
        assert_ne!(hud_overlay_fingerprint(vp, &ammo, false), base_fp);

        // Options menu open.
        let mut opts = base.clone();
        opts.options_menu = Some(PauseMenuOverlay {
            title: "NASTAVENÍ".into(),
            items: vec!["Hudba: 80%".into(), "Zpět".into()],
            selected_index: 0,
            footer_hint: "ESC".into(),
        });
        assert_ne!(hud_overlay_fingerprint(vp, &opts, false), base_fp);

        // Viewport and asset-presence changes.
        assert_ne!(hud_overlay_fingerprint([1920, 1080], &base, false), base_fp);
        assert_ne!(hud_overlay_fingerprint(vp, &base, true), base_fp);

        // Active animation phase (police siren flip / rain particle_tick) updates fingerprint.
        let mut wanted = base.clone();
        wanted.police_alert = PoliceAlertKind::Wanted;
        wanted.fps_or_tick = 0;
        let wanted_a = hud_overlay_fingerprint(vp, &wanted, false);
        wanted.fps_or_tick = 12;
        let wanted_b = hud_overlay_fingerprint(vp, &wanted, false);
        assert_ne!(
            wanted_a, wanted_b,
            "active police siren flip must invalidate HUD"
        );

        let mut rainy = base.clone();
        rainy.rain_intensity = 0.6;
        rainy.particle_tick = 10;
        let rain_a = hud_overlay_fingerprint(vp, &rainy, false);
        rainy.particle_tick = 11;
        let rain_b = hud_overlay_fingerprint(vp, &rainy, false);
        assert_ne!(
            rain_a, rain_b,
            "active rain streak tick must invalidate HUD"
        );
    }

    #[test]
    fn build_hud_overlay_texture_with_assets_into_reuses_capacity_without_reallocating() {
        let mut scratch = Vec::new();
        let mut first_tel = LiveHudTelemetry {
            health: 100,
            in_car: true,
            speed_kmh: 40.0,
            subtitle_text: Some("První věta".into()),
            ..LiveHudTelemetry::default()
        };

        let dims_1 =
            build_hud_overlay_texture_with_assets_into(320, 180, &first_tel, None, &mut scratch);
        assert_eq!(dims_1, [320, 180]);
        assert_eq!(scratch.len(), 320 * 180 * 4);
        let initial_ptr = scratch.as_ptr();
        let initial_cap = scratch.capacity();
        let expected_1 = build_hud_overlay_texture_with_assets(320, 180, &first_tel, None);
        assert_eq!(scratch, expected_1.rgba);

        // Second call with different HUD state (subtitle removed, health lowered)
        // must reuse the exact same allocation AND fully clear previous pixels.
        first_tel.health = 50;
        first_tel.subtitle_text = None;
        let dims_2 =
            build_hud_overlay_texture_with_assets_into(320, 180, &first_tel, None, &mut scratch);
        assert_eq!(dims_2, [320, 180]);
        assert_eq!(scratch.as_ptr(), initial_ptr);
        assert_eq!(scratch.capacity(), initial_cap);
        let expected_2 = build_hud_overlay_texture_with_assets(320, 180, &first_tel, None);
        assert_eq!(scratch, expected_2.rgba);
        assert_ne!(expected_1.rgba, expected_2.rgba);

        // Smaller viewport also reuses existing capacity with zero reallocation.
        let dims_3 =
            build_hud_overlay_texture_with_assets_into(160, 120, &first_tel, None, &mut scratch);
        assert_eq!(dims_3, [160, 120]);
        assert_eq!(scratch.len(), 160 * 120 * 4);
        assert_eq!(scratch.as_ptr(), initial_ptr);
        assert_eq!(scratch.capacity(), initial_cap);
    }

    #[test]
    fn cutscene_textured_overlay_renders_translucent_and_opaque_and_updates_fingerprint() {
        let solid_tex = |rgba: [u8; 4]| {
            Arc::new(lhr_assets::Texture {
                width: 4,
                height: 4,
                rgba: rgba.into_iter().cycle().take(4 * 4 * 4).collect(),
            })
        };
        let crimson = solid_tex([200, 40, 20, 255]);
        let cobalt = solid_tex([30, 80, 220, 255]);
        let vp = [64, 48];
        let center_px = |buf: &[u8]| {
            let idx = ((24 * 64 + 32) * 4) as usize;
            [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
        };

        // 1. Fingerprint sensitivity to presence, pixel content, and opaque mode.
        let base = LiveHudTelemetry {
            cutscene_letterbox: true,
            cutscene_fade_alpha: 0.5,
            ..LiveHudTelemetry::default()
        };
        let fp_none = hud_overlay_fingerprint(vp, &base, false);

        let mut translucent = base.clone();
        translucent.cutscene_overlay_texture = Some(crimson.clone());
        translucent.cutscene_overlay_opaque = false;
        let fp_crimson_trans = hud_overlay_fingerprint(vp, &translucent, false);
        assert_ne!(
            fp_none, fp_crimson_trans,
            "binding an overlay texture must change hud_overlay_fingerprint"
        );

        let mut cobalt_trans = translucent.clone();
        cobalt_trans.cutscene_overlay_texture = Some(cobalt.clone());
        let fp_cobalt_trans = hud_overlay_fingerprint(vp, &cobalt_trans, false);
        assert_ne!(
            fp_crimson_trans, fp_cobalt_trans,
            "different overlay texture pixels with identical dimensions must change fingerprint"
        );

        let mut opaque = translucent.clone();
        opaque.cutscene_overlay_opaque = true;
        let fp_crimson_opaque = hud_overlay_fingerprint(vp, &opaque, false);
        assert_ne!(
            fp_crimson_trans, fp_crimson_opaque,
            "toggling cutscene_overlay_opaque must change fingerprint"
        );

        // Structural PartialEq compares overlay texture pixels cleanly.
        let crimson_copy = solid_tex([200, 40, 20, 255]);
        let mut translucent_copy = translucent.clone();
        translucent_copy.cutscene_overlay_texture = Some(crimson_copy);
        assert_eq!(translucent, translucent_copy);
        assert_ne!(translucent, cobalt_trans);

        // 2. Translucent mode: alpha == 0 leaves middle transparent; alpha == 0.5 modulates alpha.
        let mut trans_zero = translucent.clone();
        trans_zero.cutscene_fade_alpha = 0.0;
        let tex_zero = build_hud_overlay_texture(64, 48, &trans_zero);
        assert_eq!(center_px(&tex_zero.rgba), [0, 0, 0, 0]);

        let tex_half = build_hud_overlay_texture(64, 48, &translucent);
        let px_half = center_px(&tex_half.rgba);
        assert_eq!(px_half[0], 200);
        assert_eq!(px_half[1], 40);
        assert_eq!(px_half[2], 20);
        assert!(
            (px_half[3] as i32 - 128).abs() <= 2,
            "expected ~50% modulated alpha in translucent mode, got {:?}",
            px_half
        );

        // 3. Opaque mode: alpha == 0 blits texture at full opacity; fade > 0 tints over it.
        let mut opaque_clear = opaque.clone();
        opaque_clear.cutscene_fade_alpha = 0.0;
        let tex_opaque_clear = build_hud_overlay_texture(64, 48, &opaque_clear);
        assert_eq!(center_px(&tex_opaque_clear.rgba), [200, 40, 20, 255]);

        let mut opaque_dim = opaque.clone();
        opaque_dim.cutscene_fade_alpha = 0.5;
        opaque_dim.cutscene_fade_color = 0x0000_0000;
        let tex_opaque_dim = build_hud_overlay_texture(64, 48, &opaque_dim);
        let px_dim = center_px(&tex_opaque_dim.rgba);
        assert!(
            (px_dim[0] as i32 - 100).abs() <= 2
                && (px_dim[1] as i32 - 20).abs() <= 2
                && (px_dim[2] as i32 - 10).abs() <= 2
                && px_dim[3] == 255,
            "expected 50% black fade tint over opaque crimson texture, got {:?}",
            px_dim
        );
    }

    #[test]
    fn m62b_compass_dial_renders_2int_slice_and_rotates_needle_with_player_yaw() {
        let (w, h) = (1280u32, 720u32);
        let layout = HudLayout::for_viewport(w, h);

        // 1. Without an active objective blip, compass geometry is None and the box stays empty.
        let mut base = sample_telemetry(false);
        base.traffic_blips.clear();
        base.cash_usd = None;
        assert!(compass_dial_geometry(w, h, &layout, &base).is_none());

        // 2. Activate a due-North objective waypoint (`dx = 0, dz = +200`).
        let mut with_obj = base.clone();
        with_obj.player_pos = [0.0, 0.0, 0.0];
        with_obj.player_yaw_rad = 0.0;
        with_obj.traffic_blips.push(RadarBlip {
            world_xz: [0.0, 200.0],
            kind: RadarBlipKind::Objective,
        });
        let geom = compass_dial_geometry(w, h, &layout, &with_obj)
            .expect("compass dial geometry should be active when objective is set");
        assert!((geom.size - 50.0).abs() < 1e-4);
        assert!(
            geom.y >= layout.radar_cy + layout.radar_outer_r + 6.0,
            "compass dial must sit cleanly below top-left radar without overlap"
        );

        let x0 = geom.x.floor() as u32;
        let y0 = geom.y.floor() as u32;
        let x1 = (geom.x + geom.size).ceil() as u32;
        let y1 = (geom.y + geom.size).ceil() as u32;

        let mut rgba_none = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_north = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_none, w, h, &base);
        composite_hud_rgba8(&mut rgba_north, w, h, &with_obj);
        assert_eq!(count_nonzero_alpha(&rgba_none, w, x0, y0, x1, y1), 0);
        let dial_px = count_nonzero_alpha(&rgba_north, w, x0, y0, x1, y1);
        assert!(
            dial_px >= 1200,
            "expected rich compass dial pixels inside 50x50 box, got {dial_px}"
        );

        // 3. Rotating player_yaw_rad rotates the crimson needle cleanly across quadrants:
        //    yaw = 0 (facing North)     -> objective North is UP    (12 o'clock)
        //    yaw = +PI/2 (facing East)  -> objective North is LEFT  (9 o'clock)
        //    yaw = -PI/2 (facing West)  -> objective North is RIGHT (3 o'clock)
        let mut yaw_east = with_obj.clone();
        yaw_east.player_yaw_rad = FRAC_PI_2;
        let mut yaw_west = with_obj.clone();
        yaw_west.player_yaw_rad = -FRAC_PI_2;
        let mut rgba_east = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_west = vec![0u8; (w as usize) * (h as usize) * 4];
        composite_hud_rgba8(&mut rgba_east, w, h, &yaw_east);
        composite_hud_rgba8(&mut rgba_west, w, h, &yaw_west);
        assert_ne!(rgba_north, rgba_east);
        assert_ne!(rgba_east, rgba_west);

        let count_crimson_in = |buf: &[u8], rx0: u32, ry0: u32, rx1: u32, ry1: u32| -> usize {
            let mut hits = 0usize;
            for py in ry0..ry1 {
                for px in rx0..rx1 {
                    let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                    if buf[idx + 3] > 200
                        && buf[idx] >= 200
                        && buf[idx + 1] <= 80
                        && buf[idx + 2] <= 65
                    {
                        hits += 1;
                    }
                }
            }
            hits
        };
        let cx = geom.cx.round() as u32;
        let cy = geom.cy.round() as u32;
        // North needle -> crimson along upper vertical ray (`cy - 18 .. cy - 5`).
        assert!(
            count_crimson_in(&rgba_north, cx - 3, cy - 19, cx + 4, cy - 5) >= 8,
            "expected crimson compass needle pointing UP at yaw=0"
        );
        // Facing East -> North objective is LEFT (`cx - 19 .. cx - 5`).
        assert!(
            count_crimson_in(&rgba_east, cx - 19, cy - 3, cx - 5, cy + 4) >= 8,
            "expected crimson compass needle pointing LEFT at yaw=+PI/2"
        );
        // Facing West -> North objective is RIGHT (`cx + 5 .. cx + 19`).
        assert!(
            count_crimson_in(&rgba_west, cx + 5, cy - 3, cx + 19, cy + 4) >= 8,
            "expected crimson compass needle pointing RIGHT at yaw=-PI/2"
        );

        // 4. Asset-backed `2int.tga` slices strictly `[187..255, 172..241]` with zero bleed.
        let mut atlas_day = lhr_assets::Texture {
            width: 256,
            height: 256,
            rgba: [20, 240, 30, 255].repeat(256 * 256),
        };
        for py in 172..241 {
            for px in 187..255 {
                let i = (py * 256 + px) * 4;
                atlas_day.rgba[i..i + 4].copy_from_slice(&[188, 152, 92, 255]);
            }
        }
        let mut atlas_night = atlas_day.clone();
        for py in 172..241 {
            for px in 187..255 {
                let i = (py * 256 + px) * 4;
                atlas_night.rgba[i..i + 4].copy_from_slice(&[52, 118, 86, 255]);
            }
        }
        let assets = MafiaHudAssets {
            tachometer_day: Some(atlas_day),
            tachometer_night: Some(atlas_night),
            ..Default::default()
        };
        let mut rgba_day_asset = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut rgba_night_asset = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut night_obj = with_obj.clone();
        night_obj.is_night_mission = true;
        composite_hud_rgba8_with_assets(&mut rgba_day_asset, w, h, &with_obj, Some(&assets));
        composite_hud_rgba8_with_assets(&mut rgba_night_asset, w, h, &night_obj, Some(&assets));
        assert_ne!(rgba_day_asset, rgba_night_asset);
        // Verify zero bright-green sentinel bleed inside compass box.
        for py in y0..y1 {
            for px in x0..x1 {
                let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                assert!(
                    !(rgba_day_asset[idx + 3] > 100
                        && rgba_day_asset[idx + 1] > 210
                        && rgba_day_asset[idx] < 60),
                    "2int.tga compass slice bled outside [187..255, 172..241] at ({px},{py})"
                );
            }
        }

        // 5. With `$cash` badge active, compass shifts cleanly below cash with zero overlap.
        let mut with_cash = with_obj.clone();
        with_cash.cash_usd = Some(500);
        let geom_cash = compass_dial_geometry(w, h, &layout, &with_cash)
            .expect("compass dial should remain active alongside cash badge");
        let cash_bottom = layout.radar_cy + layout.radar_outer_r + 7.0 + 22.0;
        assert!(
            geom_cash.y >= cash_bottom + 6.0,
            "compass y={} must sit cleanly below cash badge bottom={cash_bottom}",
            geom_cash.y
        );
    }
}
