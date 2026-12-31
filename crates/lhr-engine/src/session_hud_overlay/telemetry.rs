//! Live HUD telemetry data structures, session extraction, world-FX projection, and frame fingerprinting.
#![forbid(unsafe_code)]

use super::bitmap_font::clean_hud_localized_text;
use super::race;
use super::software_widgets::{sanitize_finite, sanitize_non_negative, sanitize_unit};
use crate::actor_world::{ActorSource, ActorVtable};
use crate::frame_lookup::ModelFrameLookup;
use crate::frame_transform::{frm_wmat_valid, FrameKey};
use crate::game_housekeeping::StagedSubtitle;
use crate::mission_load_session::MissionLoadSession;
use std::f32::consts::TAU;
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

pub(super) fn format_championship_lap_ms(ms: Option<u32>) -> String {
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
    /// `true` when manual transmission mode is active (left half of `2intauto*.tga`),
    /// `false` for automatic transmission (right half).
    pub manual_transmission: bool,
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
            manual_transmission,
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
            && *manual_transmission == other.manual_transmission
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
            manual_transmission: false,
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

/// Default vertical field of view (radians) used for 3D->2D world FX HUD projection (~50°).
pub(super) const HUD_PROJECTION_VFOV_RAD: f32 = 50.0_f32 * std::f32::consts::PI / 180.0;

/// Default aspect ratio used for 3D->2D world FX HUD projection (16:9).
pub(super) const HUD_PROJECTION_ASPECT: f32 = 16.0 / 9.0;

/// Minimum camera-forward depth (in meters) required to project a 3D world point onto the HUD.
const HUD_PROJECTION_NEAR_Z: f32 = 0.2;

/// Orthonormal left-handed PC world camera basis used to project 3D throwables,
/// Molotov fire pools, and `NewExplosion` fireballs into normalized `[0, 1]` screen coords.
#[derive(Clone, Copy, Debug)]
pub(super) struct CameraProjectionBasis {
    pub(super) pos: [f32; 3],
    pub(super) right: [f32; 3],
    pub(super) up: [f32; 3],
    pub(super) fwd: [f32; 3],
    pub(super) tan_half_x: f32,
    pub(super) tan_half_y: f32,
}

impl CameraProjectionBasis {
    pub(super) fn from_look_at(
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

    pub(super) fn project_point(&self, world_pos: [f32; 3]) -> Option<(f32, f32, f32)> {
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

/// Resolve a live actor's `[x, z]` position from its frame transform if bound
/// and finite.
fn resolve_frame_xz(
    frame_ref: Option<crate::script_scheduler::FrameReferenceId>,
    arena: &crate::model_loading::ModelArena,
    lookup: &ModelFrameLookup<'_>,
) -> Option<[f32; 2]> {
    let frame_ref = frame_ref?;
    let key = FrameKey(frame_ref.identity());
    let live_ref = lookup.reference(key).ok()?;
    if live_ref != frame_ref {
        return None;
    }
    let frame_state = arena.state(key).ok()?;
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
    (pos[0].is_finite() && pos[1].is_finite()).then_some(pos)
}

/// Populate vehicle instruments, vehicle health/fuel/damage state, and live
/// vehicle/traffic/tram radar contacts from `session`.
#[allow(clippy::too_many_arguments)]
fn fill_vehicle_telemetry(
    session: &MissionLoadSession,
    in_car: bool,
    speed_kmh: f32,
    gear: i32,
    rpm_norm: f32,
    telemetry: &mut LiveHudTelemetry,
) {
    let indicators = session.indicators();
    let tick_state = session.gameplay_tick_state();
    let combat = &tick_state.combat;

    telemetry.in_car = in_car;
    telemetry.passenger = in_car && session.player_driven_car().is_none();
    telemetry.speed_kmh = sanitize_non_negative(speed_kmh);
    telemetry.speedometer_mph = if let Some(settings) = session.load_save_progress().settings {
        settings.speedometer_mph
    } else if let Some(ind) = indicators {
        match ind.dial_asset() {
            Some(asset) => asset.contains("mph"),
            None => true,
        }
    } else {
        true
    };
    telemetry.car_gear = gear.clamp(-1, 5);
    telemetry.manual_transmission =
        indicators.is_some_and(crate::indicators::IndicatorsState::gearing_mode);
    telemetry.car_rpm_norm = sanitize_unit(rpm_norm);
    telemetry.headlights_on = session.headlights_active();
    telemetry.car_health = combat.car_health;
    telemetry.car_damage_bar = indicators
        .filter(|hud| hud.is_shown(crate::indicators::INDF_CAR_DAMAGE))
        .map(|hud| hud.car_damage());
    telemetry.car_fuel = combat.car_fuel;
    telemetry.in_tram = tick_state.is_in_tram();
    telemetry.vehicle_fire_warning_ms = tick_state.vehicle_fire_warning_ms();

    if let Some(ind) = indicators {
        if let Some(loader) = session.loader() {
            let world = &loader.content.actors.world;
            let arena = session.arena();
            let lookup = ModelFrameLookup::borrow(arena, true);
            for entry in ind.radar_cars() {
                if !session.city_traffic_visible()
                    && tick_state
                        .city_tick
                        .traffic_cars
                        .iter()
                        .any(|active| active.car_actor == Some(entry.car))
                {
                    continue;
                }
                if let Ok(base) = world.state(entry.car) {
                    let fallback = base.pos();
                    let chosen = resolve_frame_xz(base.frame_id(), arena, &lookup)
                        .unwrap_or([fallback[0], fallback[2]]);
                    if chosen[0].is_finite() && chosen[1].is_finite() {
                        if session.is_player_pursuer(entry.car) {
                            telemetry.traffic_blips.push(RadarBlip {
                                world_xz: chosen,
                                kind: RadarBlipKind::Pursuer,
                            });
                        } else {
                            telemetry.radar_cars.push(chosen);
                        }
                    }
                }
            }
        }
    }

    for car in session.visible_traffic_cars() {
        let xz = [car.pos[0], car.pos[2]];
        if xz[0].is_finite() && xz[1].is_finite() {
            telemetry.traffic_blips.push(RadarBlip {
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
                if base.vtable != ActorVtable::Railway || !seen_railways.insert(actor) {
                    continue;
                }
                let chosen = resolve_frame_xz(base.frame_id(), arena, &lookup)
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
                    telemetry.traffic_blips.push(RadarBlip {
                        world_xz: chosen,
                        kind: RadarBlipKind::RailwayTram,
                    });
                }
            }
        }
    }
}

/// Populate player health, active weapon/ammo, combat FX, hostile/medkit radar
/// markers, stealth/lockpick state, police pursuit state, and game-over state.
fn fill_combat_telemetry(
    session: &MissionLoadSession,
    text_db: Option<&dyn HudTextLookup>,
    telemetry: &mut LiveHudTelemetry,
) {
    let tick_state = session.gameplay_tick_state();
    let combat = &tick_state.combat;
    let active_weapon = tick_state.weapons.active();

    let max_health = combat.player_max_health.max(1);
    telemetry.max_health = max_health;
    telemetry.health = combat.player_health.clamp(0, max_health);

    telemetry.blood_splash_alpha = (combat.blood_splash_ms as f32 / 360.0)
        .clamp(0.0, 1.0)
        .max(tick_state.hostile_ai.blood_splash_alpha());

    if tick_state.campaign_chapter.active {
        for xz in tick_state.campaign_chapter.enemy_blips() {
            if xz[0].is_finite() && xz[1].is_finite() {
                telemetry.hostile_blips.push(xz);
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
        let duplicate = telemetry.hostile_blips.iter().any(|existing| {
            let dx = existing[0] - xz[0];
            let dz = existing[1] - xz[1];
            dx * dx + dz * dz <= 0.04
        });
        if !duplicate {
            telemetry.hostile_blips.push(xz);
        }
    }

    telemetry.medkit_blip = tick_state
        .campaign_chapter
        .medkit_blip()
        .filter(|xz| xz[0].is_finite() && xz[1].is_finite());

    telemetry.lockpick_progress = tick_state
        .lockpick_progress()
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(0.0, 1.0));
    telemetry.crouching = tick_state.is_crouching();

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
    telemetry.weapon_label = weapon_label;
    telemetry.weapon_ammo = weapon_ammo;
    telemetry.weapon_holstered = tick_state.weapons.holstered;

    telemetry.muzzle_flash_alpha = combat.muzzle_flash_alpha();
    telemetry.damage_flash_alpha = combat.damage_flash_alpha();
    telemetry.reloading = combat.is_reloading();
    telemetry.ballistics_fx = tick_state.ballistics_fx.clone();
    telemetry.sniper_scope_active = tick_state.sniper_scope_active;

    telemetry.police_alert = tick_state.police_alert;
    telemetry.police_progress = sanitize_unit(tick_state.police_progress);
    telemetry.police_tier = tick_state.police_tier();
    telemetry.police_prompt = tick_state.police_prompt().map(str::to_string);
    telemetry.arrest_progress = sanitize_unit(tick_state.police_arrest_progress());
    telemetry.busted = tick_state.is_busted();

    telemetry.game_over =
        combat.game_over || telemetry.busted || session.mission_failure().is_some();
    telemetry.campaign_failed = session.campaign_failed();
    telemetry.mission_failure_text = session
        .mission_failure()
        .and_then(|id| u32::try_from(id).ok())
        .and_then(|id| text_db?.lookup_hud_text(id));
}

/// Build the racing championship HUD overlay and replace circuit radar blips
/// when a championship session is active.
fn build_championship_hud_overlay(
    tick_state: &crate::mission_load_session::GameplaySessionState,
    telemetry: &mut LiveHudTelemetry,
) -> Option<ChampionshipHudOverlay> {
    if !tick_state.championship.active {
        return None;
    }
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
    telemetry.objective_text = None;
    telemetry.objective_distance_m = (!show_modal).then_some(champ.distance_to_checkpoint_m);
    telemetry.mission_banner = champ.active_banner().map(str::to_string);
    telemetry.traffic_blips.clear();
    if let Some(cp) = champ.next_checkpoint_xz() {
        if cp[0].is_finite() && cp[1].is_finite() {
            telemetry.traffic_blips.push(RadarBlip {
                world_xz: cp,
                kind: RadarBlipKind::Objective,
            });
        }
    }
    for &rival in champ.rival_positions_xz() {
        if rival[0].is_finite() && rival[1].is_finite() {
            telemetry.traffic_blips.push(RadarBlip {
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
}

/// Populate mission objectives, subtitles, cutscenes, campaign/race/economy
/// banners & waypoints, prompts, championship overlay, and city-service blips.
fn fill_mission_telemetry(
    session: &MissionLoadSession,
    text_db: Option<&dyn HudTextLookup>,
    player_pos: [f32; 3],
    mission_label: &str,
    telemetry: &mut LiveHudTelemetry,
) {
    let indicators = session.indicators();
    let game_state = session.game_state();
    let tick_state = session.gameplay_tick_state();
    let cutscene_host = &tick_state.cutscene_host;
    let combat = &tick_state.combat;
    let economy = &tick_state.freeride_economy;

    telemetry.subtitle_text = cutscene_host
        .active_subtitle_id
        .and_then(|id| text_db.and_then(|db| db.lookup_hud_text(id)))
        .or_else(|| resolve_staged_subtitle(game_state.subtitles(), text_db));
    telemetry.objective_text = resolve_staged_objective(game_state.objectives(), text_db);
    telemetry.objective_distance_m = None;
    telemetry.mission_banner = None;

    telemetry.cutscene_letterbox = cutscene_host.is_playing() || cutscene_host.dialog_active;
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
    telemetry.cutscene_fade_alpha = cutscene_fade_alpha;
    telemetry.cutscene_fade_color = cutscene_fade_color;
    telemetry.cutscene_overlay_opaque = cutscene_host.overlay_is_opaque();
    telemetry.rain_intensity = sanitize_unit(tick_state.weather_particles.rain_intensity);
    telemetry.race_route = tick_state.race_route();
    telemetry.city_service_prompt = tick_state.city_service_prompt.clone();

    telemetry.cash_usd = if economy.active || economy.fines_paid > 0 {
        Some(economy.cash_usd)
    } else {
        None
    };
    telemetry.status_toast = combat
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
        if telemetry.objective_text.is_none() {
            telemetry.objective_text = economy.objective_text().map(str::to_string);
        }
        if telemetry.objective_distance_m.is_none() {
            telemetry.objective_distance_m = Some(economy.distance_to_waypoint_m);
        }
        if let Some(world_xz) = economy.objective_waypoint_xz() {
            if world_xz[0].is_finite() && world_xz[1].is_finite() {
                telemetry.traffic_blips.push(RadarBlip {
                    world_xz,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
    }

    if tick_state.autodrom_race.active && !tick_state.championship.active {
        let race = &tick_state.autodrom_race;
        if let Some(obj) = race::race_objective(tick_state) {
            telemetry.objective_text = Some(obj);
        }
        telemetry.objective_distance_m = (!race.finished).then_some(race.distance_to_checkpoint_m);
        if telemetry.subtitle_text.is_none()
            && (race.current_lap < 3 || race.current_lap == tick_state.race_total_laps())
        {
            telemetry.subtitle_text = race.subtitle_text().map(str::to_string);
        }
        if telemetry.mission_banner.is_none() {
            telemetry.mission_banner = race.active_banner().map(str::to_string);
        }
        if let Some(cp) = race.next_checkpoint_xz() {
            if cp[0].is_finite() && cp[1].is_finite() {
                telemetry.traffic_blips.push(RadarBlip {
                    world_xz: cp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
        for rival in tick_state.race_rival_positions() {
            if rival[0].is_finite() && rival[1].is_finite() {
                telemetry.traffic_blips.push(RadarBlip {
                    world_xz: rival,
                    kind: RadarBlipKind::Pursuer,
                });
            }
        }
    } else if tick_state.mise14_parnik.active {
        let parnik = &tick_state.mise14_parnik;
        telemetry.objective_text = telemetry
            .objective_text
            .take()
            .or_else(|| parnik.objective_text());
        telemetry.objective_distance_m = (parnik.phase
            != crate::campaign_missions::ParnikPhase::MissionComplete)
            .then_some(parnik.distance_to_target_m);
        if telemetry.subtitle_text.is_none() {
            telemetry.subtitle_text = parnik.subtitle_text().map(str::to_string);
        }
        if telemetry.mission_banner.is_none() {
            telemetry.mission_banner = parnik.mission_banner().map(str::to_string);
        }
        if telemetry.status_toast.is_none() {
            telemetry.status_toast = parnik.active_toast().map(str::to_string);
        }
        if let Some(wp) = parnik.active_waypoint_xz() {
            if wp[0].is_finite() && wp[1].is_finite() {
                telemetry.traffic_blips.push(RadarBlip {
                    world_xz: wp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
    } else if !tick_state.mise01.active && tick_state.campaign_chapter.active {
        let chapter = &tick_state.campaign_chapter;
        telemetry.objective_text = telemetry
            .objective_text
            .take()
            .or_else(|| chapter.objective_text());
        telemetry.objective_distance_m = (chapter.phase
            != crate::campaign_missions::ChapterPhase::Complete)
            .then_some(chapter.distance_to_target_m);
        if telemetry.subtitle_text.is_none() {
            telemetry.subtitle_text = chapter.subtitle_text().map(str::to_string);
        }
        if telemetry.mission_banner.is_none() {
            telemetry.mission_banner = chapter.mission_banner().map(str::to_string);
        }
        if telemetry.status_toast.is_none() {
            telemetry.status_toast = chapter.active_toast().map(str::to_string);
        }
        if let Some(wp) = chapter.target_blip() {
            if wp[0].is_finite() && wp[1].is_finite() {
                telemetry.traffic_blips.push(RadarBlip {
                    world_xz: wp,
                    kind: RadarBlipKind::Objective,
                });
            }
        }
    }

    // SETCOMPASS can move with a frame. Show only the current destination,
    // never a second host waypoint projected from the scene's starting pose.
    if !tick_state.autodrom_race.active && !tick_state.championship.active {
        if let Some(world_xz) = tick_state.script_waypoint {
            telemetry
                .traffic_blips
                .retain(|b| b.kind != RadarBlipKind::Objective);
            telemetry.traffic_blips.push(RadarBlip {
                world_xz,
                kind: RadarBlipKind::Objective,
            });
            let distance = (world_xz[0] - player_pos[0]).hypot(world_xz[1] - player_pos[2]);
            telemetry.objective_distance_m = distance.is_finite().then_some(distance);
        }
    }

    if let Some(roadblock_pos) = tick_state.police_roadblock_pos() {
        if roadblock_pos[0].is_finite() && roadblock_pos[2].is_finite() {
            telemetry.traffic_blips.push(RadarBlip {
                world_xz: [roadblock_pos[0], roadblock_pos[2]],
                kind: RadarBlipKind::Pursuer,
            });
        }
    }

    let next_transition_target = session.manual_campaign_transition_target();
    let script_scene =
        crate::campaign_missions::script_owns_chapter(&tick_state.active_mission_name);
    telemetry.chapter_banner = if tick_state.championship.active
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

    telemetry.interaction_prompt = if let Some(next_scene) = next_transition_target {
        Some(format!("[Enter] Další kapitola -> {next_scene}"))
    } else if let Some(medkit_xz) = telemetry.medkit_blip {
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

    telemetry.championship_hud = build_championship_hud_overlay(tick_state, telemetry);
    if telemetry.championship_hud.is_some() {
        telemetry.weapon_label = None;
        telemetry.weapon_ammo = None;
    }

    if tick_state.race_retry_available()
        && !combat.game_over
        && tick_state.vehicle_fire_warning_ms().is_none()
        && telemetry.mission_banner.is_none()
    {
        telemetry.mission_banner = Some(
            if tick_state.autodrom_race.finished {
                "K POSTUPU MUSÍŠ VYHRÁT — [R] OPAKOVAT ZÁVOD"
            } else {
                "POŠKOZENÝ VŮZ — [R] OPAKOVAT ZÁVOD"
            }
            .into(),
        );
    }

    if !telemetry.cutscene_letterbox && telemetry.championship_hud.is_none() {
        if let Some(clock) = indicators.filter(|hud| hud.is_shown(crate::indicators::INDF_TIMER)) {
            // The host objective card displays the authoritative countdown.
            // Keep the last partial second visible until the event fires.
            let seconds = clock.timer_interval_ms().div_ceil(1000);
            let remaining = format!("{:02}:{:02}", seconds / 60, seconds % 60);
            telemetry.objective_text = Some(match telemetry.objective_text.take() {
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
            telemetry.traffic_blips.push(RadarBlip {
                world_xz: [station.pos[0], station.pos[2]],
                kind: RadarBlipKind::GasStation,
            });
        }
        telemetry.traffic_blips.push(RadarBlip {
            world_xz: [
                crate::city_services::SALIERI_GARAGE_ANCHOR[0],
                crate::city_services::SALIERI_GARAGE_ANCHOR[2],
            ],
            kind: RadarBlipKind::Garage,
        });
        telemetry.traffic_blips.push(RadarBlip {
            world_xz: [
                crate::city_services::YELLOW_PETE_ANCHOR[0],
                crate::city_services::YELLOW_PETE_ANCHOR[2],
            ],
            kind: RadarBlipKind::Gunshop,
        });
    }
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
    let mut telemetry = LiveHudTelemetry {
        player_pos: [
            sanitize_finite(player_pos[0]),
            sanitize_finite(player_pos[1]),
            sanitize_finite(player_pos[2]),
        ],
        player_yaw_rad: sanitize_finite(player_yaw_rad),
        mission_label: mission_label.to_string(),
        camera_mode_label,
        fps_or_tick: tick,
        ..Default::default()
    };

    fill_vehicle_telemetry(session, in_car, speed_kmh, gear, rpm_norm, &mut telemetry);
    fill_combat_telemetry(session, text_db, &mut telemetry);
    fill_mission_telemetry(session, text_db, player_pos, mission_label, &mut telemetry);

    let tick_state = session.gameplay_tick_state();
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
    h.write_bool(telemetry.manual_transmission);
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
