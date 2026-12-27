//! PC `G_IndicatorsClass` HUD state (PS2 name) and startup asset adapter.
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27,
//! base 0x400000; addresses below are GAME RVAs. Reference: mafia-re 113b5b6
//! `game/ui/g_indicators.h:165` (class), `:199` (`show_flags` member offset
//! 0x40a4), `:31` (`INDF_*` bits), `:509` (`mafiaIndicators`); bodies at
//! `game/ui/g_indicators.cpp:118` (ctor, GAME 0x5f6b70), `:140` (`ResetValues`,
//! GAME 0x5f6cf0), `:256` (`Create`, GAME 0x5f70e0), `:298` (`Destroy`, GAME
//! 0x5f7250), `:355` (`GameInit`, GAME 0x5f73c0), `:391` (`GameDone`, GAME
//! 0x5f74a0), `:1432` (`DrawAll`, GAME 0x5fb060).
//!
//! Owned here: `show_flags` 0x40a4 + `show_flags_stack` 0x40a8 with the
//! `Set/Add/Remove/IsShown/Push/PopFlags` inline semantics (GAME
//! 0x47a070-0x47a2a0, `g_indicators.h:456-491`), `SetSymbol`/`SetProgress`
//! (GAME 0x47a300/0x47a340), the lifecycle state (`constructed`, `game_init`
//! texture-plan, `game_done`, represented `reset_values`), the typed state
//! setters below, `TimerSetTime` (GAME 0x5f7500) / `TimerSetInterval` (GAME
//! 0x5f7540) / `TimerGetInterval` (GAME 0x5f7620), the pure layout math of
//! `ResolutionChanged` (GAME 0x601520, `g_indicators.cpp:3512`) over staged
//! screen dimensions, `SetRectVertices` (GAME 0x6025f0) /
//! `SetDiamondVertices` (GAME 0x6026d0) over the host vertex type, and the
//! needle math of `_SpocitejRafiku2` (GAME 0x5f7680,
//! `g_indicators.cpp:437`). `GetLanguage` (GAME 0x5f70d0,
//! `g_indicators.cpp:249`) is the stored primary-language code; the
//! `tables\menu\<name>_<lang>.mnu` file lookup lives in
//! `crate::original_language` (`GM_Menu::CreateCompsByDef`, GAME 0x5ea370).
//!
//! Startup CPU texture/font intake borrows the canonical `MenuDrawResources`.
//! Deferred: `DrawAll`, live-device presentation, the unrepresented suffix
//! of `ResetValues`, `GameInit` texture replacement, `SetOverlayTexture` loads,
//! viewport/scene work in
//! `ParheliaSetCenter`, widescreen/fade vertex and timing state machines,
//! blood/crew quads, radar road-edge and car-object payloads, console/
//! subtitle/mission-help/race text content and its text-database lookups).
//! Host float note: needle/layout math uses host `f32` `sin`/`cos`; last-ulp
//! differences against the original x87 path are possible and tests compare
//! with an epsilon. Integer/float conversions follow the native order for
//! finite in-range values; out-of-range host saturation is documented at
//! each site and never exercised by tests.

#![forbid(unsafe_code)]

use crate::game_init_order::{InitOperations, InitStep};
use crate::game_loadsave_lifecycle::LoadSaveEffects;
use crate::itexture::{ITC_ALPHA, ITC_COLORKEY, ITC_TRUECOLOR, ITC_USE_ALPHA};
use crate::menu_draw_resources::{MenuDrawResources, MenuFontMetricsSource};
use crate::menu_text_drawing::{
    MenuFont, MenuTextLayout, MenuTextPrecision, MenuTextResult, OUTTEXT_CENTER, OUTTEXT_RIGHT,
};

// INDF_* flag bits (`g_indicators.h:33-65`; the names are mafia-re working
// guesses, the values are evidenced).
pub const INDF_MENU: u32 = 1;
pub const INDF_TACHOMETR: u32 = 2;
pub const INDF_PLAYER: u32 = 4;
pub const INDF_TIMER: u32 = 8;
pub const INDF_PROGRESS: u32 = 0x10;
pub const INDF_CROSSHAIR: u32 = 0x20;
pub const INDF_SUBTITLES: u32 = 0x40;
pub const INDF_COMPASS: u32 = 0x80;
pub const INDF_SPEED_LIMITER: u32 = 0x100;
pub const INDF_ACTION: u32 = 0x200;
pub const INDF_CUTSCENE: u32 = 0x800;
pub const INDF_THIEF: u32 = 0x1000;
pub const INDF_MAP: u32 = 0x2000;
pub const INDF_WIDESCREEN: u32 = 0x4000;
pub const INDF_FADE: u32 = 0x8000;
pub const INDF_CAR_DAMAGE: u32 = 0x10000;
pub const INDF_SNIPER: u32 = 0x20000;
pub const INDF_REFULLING: u32 = 0x40000;
pub const INDF_RADAR: u32 = 0x80000;
pub const INDF_RACE: u32 = 0x100000;
pub const INDF_RACE_START: u32 = 0x200000;
pub const INDF_RACE_FLASH: u32 = 0x400000;
pub const INDF_RACE_WRONG: u32 = 0x800000;
pub const INDF_MISSION_HELP: u32 = 0x1000000;
pub const INDF_CREW: u32 = 0x2000000;
pub const INDF_SYMBOL: u32 = 0x4000000;
pub const INDF_AMMO: u32 = 0x8000000;
pub const INDF_WINGMAN1: u32 = 0x10000000;
pub const INDF_WINGMAN2: u32 = 0x20000000;
pub const INDF_WINGMAN3: u32 = 0x40000000;
pub const INDF_WINGMAN4: u32 = 0x80000000;

/// Shared atlas crop for the DrawAll command list and the live HUD.
/// The script value itself remains unclamped in the indicator owner.
pub(crate) fn car_damage_bar_fraction(damage: f32) -> f32 {
    if damage.is_finite() {
        (f64::from(damage) * 0.95 + 0.03) as f32
    } else {
        0.03
    }
}

/// HUD font count (`g_indicators.h:20`).
pub const NUM_FONTS: usize = 4;
/// `BonusSetCount` count that shows no bonus (`g_indicators.h:23`).
pub const BONUS_NONE: i32 = 0x7fffffff;
/// Wingmen count for `PlayerSetWingmanName/Lives` (`g_indicators.h:21`).
pub const MAX_WINGMEN: usize = 4;
/// HUD console ring length (`g_indicators.h:76`).
pub const CONSOLE_LINES: usize = 5;
/// Per-line fixed buffer length in `console_texts[CONSOLE_LINES][0x40]` (`g_indicators.h:276`).
pub const CONSOLE_LINE_MAX_LEN: usize = 0x40;
/// Maximum simultaneous blood splash quads over the screen (`g_indicators.h:79`).
pub const MAX_CREW_QUADS: usize = 10;
/// Vertices of the two widescreen letterbox quads (`g_indicators.cpp:97`).
pub const WIDESCREEN_VERTS: usize = 12;
/// Subtitle duration sentinel for an indefinite subtitle (`g_indicators.h:143`).
pub const SUBTITLE_FOREVER: u32 = 0x7fff_ffff;
/// `RaceSetStartFlag` hiding values (`g_indicators.h:83-84`).
pub const RACE_START_DONE: u32 = 4;
pub const RACE_START_NONE: u32 = 0xffffffff;
/// `race_start_flag` / `race_start_flag_last` hidden sentinel (`g_indicators.cpp:43`).
pub const RACE_START_HIDDEN: u32 = 0xff;
/// `OutText` unused flag bit passed by `DrawAll` for `INDF_RACE_FLASH` (`g_indicators.h:92`).
pub const OUTTEXT_UNKNOWN_20: u32 = 0x20;
/// Profile cursor styles (`g_loadsave.h:89-91`).
pub const CURSOR_CROSSHAIR: u32 = 0;
pub const CURSOR_CENTER_POINT: u32 = 1;
pub const CURSOR_BOTH: u32 = 2;
/// Text database IDs used by `G_IndicatorsClass` (`g_indicators.cpp:30-36`).
pub const TEXT_OUT_OF_CITY: u32 = 0x5f;
pub const TEXT_BONUS: u32 = 0xb3;
pub const TEXT_RACE_TIME: u32 = 0x2c8;
pub const TEXT_RACE_BEST_TIME: u32 = 0x2c9;
pub const TEXT_RACE_POSITION: u32 = 0x2ca;
pub const TEXT_RACE_LAPS: u32 = 0x2cb;
pub const TEXT_RACE_LAP_TIME: u32 = 0x2d0;
/// Maximum length of fixed `race_time` / `race_lap_time` / `race_best_time` /
/// `race_position` / `race_laps` buffers (`char[0x40]`, NUL-terminated).
pub const RACE_TEXT_MAX_LEN: usize = 0x3f;
/// Maximum length of `race_flash_text[0x80]` (NUL-terminated).
pub const RACE_FLASH_TEXT_MAX_LEN: usize = 0x7f;
/// Anti-OOM upper bound on wrapped subtitle / intro-subtitle lines per call.
pub const MAX_SUBTITLE_LINES: usize = 1024;
/// Anti-OOM upper bound on staged radar road-edge points.
pub const MAX_RADAR_EDGE_NODES: usize = 65_536;
/// `DXS_ZFUNC` constants (`g_indicators.cpp:39-40`).
pub const ZFUNC_ALWAYS: u32 = 0;
pub const ZFUNC_LESS_EQUAL: u32 = 1;
/// Quad vertex array type alias for `DrawCursor` (`g_indicators.cpp:4798`).
pub type CursorQuadVerts = [TlVertex; 4];

/// Staged wall-clock read for `ResetValues`/`create`. Native calls
/// `GetLocalTime` inside `ResetValues` (`g_indicators.cpp:162-164`); the host
/// stages the read and this owner applies it, preserving the call order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimerClock {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Host transformed vertex mirroring the `TLVERTEX` fields written by
/// `SetRectVertices`/`SetDiamondVertices`/`_SpocitejRafiku2`. Only the
/// written fields are modeled; the device buffer itself is deferred.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TlVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rhw: f32,
    pub color: u32,
    pub u: f32,
    pub v: f32,
}

impl TlVertex {
    fn colored_point(x: f32, y: f32, color: u32, u: f32, v: f32) -> Self {
        Self {
            x,
            y,
            z: 0.0,
            rhw: 1.0,
            color,
            u,
            v,
        }
    }
}

/// A dial needle definition (`G_RafickaDef`, `g_indicators.h:109-119`; the
/// member names are mafia-re working guesses, the layout is evidenced).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeedleDef {
    pub angle: f32,
    pub angle_range: f32,
    pub min: f32,
    pub range: f32,
    pub x: f32,
    pub y: f32,
    pub tip: f32,
    pub tail: f32,
    pub tip_width: f32,
    pub tail_width: f32,
    pub color: u32,
}

const fn degrees(value: f32) -> f32 {
    value * core::f32::consts::PI / 180.0
}

/// Native dial constants (`g_indicators.cpp:36-46`; `DEGREES` evaluated here
/// in host `f32`, see the module float note).
pub const TACHOMETER_DEF_SPEED: NeedleDef = NeedleDef {
    angle: degrees(207.0),
    angle_range: degrees(306.0),
    min: 0.0,
    range: 240.0,
    x: 90.5,
    y: 91.5,
    tip: 80.0,
    tail: -10.0,
    tip_width: 0.9,
    tail_width: 1.8,
    color: 0xff74130d,
};
pub const TACHOMETER_DEF_REVS: NeedleDef = NeedleDef {
    angle: degrees(200.0),
    angle_range: degrees(320.0),
    min: 0.0,
    range: 1.0,
    x: 37.5,
    y: 37.5,
    tip: 27.0,
    tail: -8.0,
    tip_width: 0.9,
    tail_width: 1.8,
    color: 0xff74130d,
};
pub const TACHOMETER_DEF_FUEL: NeedleDef = NeedleDef {
    angle: degrees(-45.0),
    angle_range: degrees(90.0),
    min: 0.0,
    range: 1.0,
    x: 90.5,
    y: 163.5,
    tip: 20.0,
    tail: -2.0,
    tip_width: 1.0,
    tail_width: 2.0,
    color: 0xff74130d,
};
pub const TIMER_DEF_MINUTES: NeedleDef = NeedleDef {
    angle: 0.0,
    angle_range: degrees(360.0),
    min: 0.0,
    range: 60.0,
    x: 42.0,
    y: 62.0,
    tip: 32.0,
    tail: -2.0,
    tip_width: 1.2,
    tail_width: 1.8,
    color: 0xff000000,
};
pub const TIMER_DEF_HOURS: NeedleDef = NeedleDef {
    angle: 0.0,
    angle_range: degrees(720.0),
    min: 0.0,
    range: 24.0,
    x: 42.0,
    y: 62.0,
    tip: 23.0,
    tail: -2.0,
    tip_width: 1.3,
    tail_width: 2.0,
    color: 0xff000000,
};
pub const TIMER_DEF_SECONDS: NeedleDef = NeedleDef {
    angle: 0.0,
    angle_range: degrees(360.0),
    min: 0.0,
    range: 60.0,
    x: 42.0,
    y: 80.5,
    tip: 10.0,
    tail: -5.0,
    tip_width: 0.9,
    tail_width: 1.4,
    color: 0xff000000,
};

/// Needle corners computed by `_SpocitejRafiku2` (`G_RafickaValue`
/// 0x4/0xc/0x14/0x1c, `g_indicators.h:123-130`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeedleCorners {
    pub tail_left: [f32; 2],
    pub tip_left: [f32; 2],
    pub tail_right: [f32; 2],
    pub tip_right: [f32; 2],
}

/// `_SpocitejRafiku2` corner math (GAME 0x5f7680, `g_indicators.cpp:437-485`)
/// without the device vertex write; see `fill_needle_vertices` for that half.
/// `value` clamps to `[min, min + range]` exactly as the native `t` clamp.
pub fn compute_needle_corners(
    def: &NeedleDef,
    value: f32,
    pos: [f32; 2],
    hud_scale: [f32; 2],
) -> NeedleCorners {
    // All native defs have nonzero range; a zero range would divide by zero
    // exactly as the original does, so the caller stages evidenced defs.
    // `f32::clamp` with constant bounds runs the same `<`/`>` tests (NaN and
    // -0.0 pass through unchanged).
    let t = ((value - def.min) / def.range).clamp(0.0, 1.0);
    let angle = t * def.angle_range + def.angle;
    let (s, c) = angle.sin_cos();
    // Up at 0, clockwise on the screen (`g_indicators.cpp:448`).
    let dir = [s, -c];
    let side = [c, s];
    let corner = |along: f32, across: f32| {
        [
            (def.x + side[0] * across + dir[0] * along) * hud_scale[0] + pos[0],
            (def.y + side[1] * across + dir[1] * along) * hud_scale[1] + pos[1],
        ]
    };
    NeedleCorners {
        tip_right: corner(def.tip, def.tip_width),
        tail_right: corner(def.tail, def.tail_width),
        tip_left: corner(def.tip, -def.tip_width),
        tail_left: corner(def.tail, -def.tail_width),
    }
}

/// Device half of `_SpocitejRafiku2` (`g_indicators.cpp:455-484`): corner
/// order tail-left, tip-left, tail-right, tip-right with the (0,0)/(1,0)/
/// (0,1)/(1,1) texture coordinates, then `verts[4] = verts[2]` and
/// `verts[5] = verts[1]`.
pub fn fill_needle_vertices(corners: &NeedleCorners, color: u32) -> [TlVertex; 6] {
    let verts = [
        TlVertex::colored_point(corners.tail_left[0], corners.tail_left[1], color, 0.0, 0.0),
        TlVertex::colored_point(corners.tip_left[0], corners.tip_left[1], color, 1.0, 0.0),
        TlVertex::colored_point(
            corners.tail_right[0],
            corners.tail_right[1],
            color,
            0.0,
            1.0,
        ),
        TlVertex::colored_point(corners.tip_right[0], corners.tip_right[1], color, 1.0, 1.0),
    ];
    [verts[0], verts[1], verts[2], verts[3], verts[2], verts[1]]
}

/// `SetRectVertices` (GAME 0x6025f0, `g_indicators.cpp:3599-3632`).
pub fn set_rect_vertices(
    pos: [f32; 2],
    size: [f32; 2],
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    color: u32,
    verts: &mut [TlVertex; 6],
) {
    verts[0] = TlVertex::colored_point(pos[0], pos[1], color, u0, v0);
    verts[1] = TlVertex::colored_point(pos[0] + size[0], pos[1], color, u1, v0);
    verts[2] = TlVertex::colored_point(pos[0], pos[1] + size[1], color, u0, v1);
    verts[3] = TlVertex::colored_point(pos[0] + size[0], pos[1] + size[1], color, u1, v1);
    verts[4] = verts[2];
    verts[5] = verts[1];
}

/// `SetDiamondVertices` (GAME 0x6026d0, `g_indicators.cpp:3635-3668`).
pub fn set_diamond_vertices(
    pos: [f32; 2],
    size: [f32; 2],
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    color: u32,
    verts: &mut [TlVertex; 6],
) {
    verts[0] = TlVertex::colored_point(pos[0] - size[0], pos[1], color, u0, v0);
    verts[1] = TlVertex::colored_point(pos[0], pos[1] - size[1], color, u1, v0);
    verts[2] = TlVertex::colored_point(pos[0], pos[1] + size[1], color, u0, v1);
    verts[3] = TlVertex::colored_point(pos[0] + size[0], pos[1], color, u1, v1);
    verts[4] = verts[2];
    verts[5] = verts[1];
}

/// `PARHELIA_*` layout (`g_indicators.h:28-30`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParheliaLayout {
    None,
    Dual,
    Triple,
}

impl ParheliaLayout {
    pub fn index(self) -> i32 {
        match self {
            ParheliaLayout::None => 0,
            ParheliaLayout::Dual => 1,
            ParheliaLayout::Triple => 2,
        }
    }
}

/// Pure `GameInit` decision (GAME 0x5f73c0, `g_indicators.cpp:355-387`): the
/// dial/icon asset names selected from the night-mission flag and the
/// profile speedometer unit. The `igraph->CreateITexture` loads stay with
/// the device owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameInitTexturePlan {
    pub dial_asset: &'static str,
    pub icons_asset: &'static str,
}

/// One radar car row (`G_RadarCar`, 8 bytes: `C_car *car`, `uint color`).
/// The car is a nonowning reference into the mission's actor world; the car
/// itself stays with its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadarCar {
    pub car: crate::script_scheduler::ActorReferenceId,
    pub color: u32,
}

/// One radar object row (`G_RadarItem`, 8 bytes: `tDynamicCollObject *object`,
/// `uint color`; `g_indicators.h:158-162`). The object is keyed by its
/// [`crate::game_collision::DynamicCollisionKey`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadarItem {
    pub object: crate::game_collision::DynamicCollisionKey,
    pub color: u32,
}

/// Which radar road edge is staged (`RadarSetLeftEdge` GAME 0x5fa9f0,
/// `RadarSetRightEdge` GAME 0x5fabf0; both deferred, vertex work included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadarEdgeSide {
    Left,
    Right,
}

/// One line of the HUD console ring (`console_texts`/`console_colors`/`console_times`,
/// `g_indicators.h:276-278`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsoleLine {
    pub text: String,
    pub color: u32,
    pub time: f32,
}

/// One queued intro subtitle waiting for its delay (`G_MIIntroSubtitlesWaiting`,
/// `g_indicators.h:169-173`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntroSubtitleWaiting {
    pub id: u32,
    pub time: u32,
}

/// One active intro subtitle entry (`G_MIIntroSubtitles`, `g_indicators.h:157-165`).
#[derive(Clone, Debug, PartialEq)]
pub struct IntroSubtitle {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub text: String,
    pub alpha_in: f32,
    pub alpha_out: f32,
}

/// One wrapped mission-help subtitle line (`G_MISubtitleStruct`, `g_indicators.h:147-153`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionHelpLine {
    pub text: String,
    pub hidden: u32,
    pub alpha: u32,
}

/// Cutscene subtitle key (`S_cutscene_subtitle`, `C_recorder.h:436-441`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutsceneSubtitle {
    pub time: u32,
    pub duration: u32,
    pub text_id: u32,
}

/// Result of `G_IndicatorsClass::LoadFont` (GAME RVA `0x1f6f30`, `g_indicators.cpp:217-236`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadFontResult {
    pub font: u32,
    pub credits: bool,
    pub texture_name: String,
    pub gmf_path: String,
    pub replaced_previous: bool,
    pub metrics_loaded: bool,
}

/// Result of `G_IndicatorsClass::LanguageSelect` (GAME RVA `0x1f7000`, `g_indicators.cpp:239-266`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageSelectResult {
    pub primary_path: String,
    pub primary_loaded: bool,
    pub credits_loaded: bool,
}

/// One texture load descriptor recorded by `G_IndicatorsClass::Create`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndicatorTextureSpec {
    pub name: &'static str,
    pub alpha_name: Option<&'static str>,
    pub flags: u32,
}

/// Outcome of `G_IndicatorsClass::Create` (GAME RVA `0x1f70e0`, `g_indicators.cpp:276-314`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateIndicatorsResult {
    pub textures: Vec<IndicatorTextureSpec>,
    pub fonts: Vec<LoadFontResult>,
}

/// Bookkeeping of the 13 HUD texture slots owned by `G_IndicatorsClass`
/// (`g_indicators.h:199-211,593-596`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndicatorTextureSlots {
    pub texture_int: Option<String>,
    pub texture_int2: Option<String>,
    pub texture_numbers: Option<String>,
    pub texture_textura: Option<String>,
    pub texture_map: Option<String>,
    pub texture_logo: Option<String>,
    pub texture_sight: Option<String>,
    pub texture_race_start: Option<String>,
    pub texture_race_wrong: Option<String>,
    pub texture_crew: Option<String>,
    pub texture_radar_clip: Option<String>,
    pub texture_icons: Option<String>,
    pub texture_benzin: Option<String>,
}

/// Side-effect summary returned by `G_IndicatorsClass::Tick` (GAME RVA `0x2027b0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickOutcome {
    pub map_texture_requested: bool,
    pub timer_timed_out: bool,
    pub intro_subtitles_activated: usize,
}

/// Draw command returned by `G_IndicatorsClass::DrawCursor` (GAME RVA `0x204770`).
#[derive(Clone, Debug, PartialEq)]
pub struct CursorDrawCmd {
    pub texture: Option<String>,
    pub verts: CursorQuadVerts,
}

/// Viewport descriptor mirroring `LS3D_VIEWPORT` for radar sub-viewport clipping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudViewport {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub min_z: f32,
    pub max_z: f32,
}

impl Default for HudViewport {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
            min_z: 0.0,
            max_z: 1.0,
        }
    }
}

/// Primitive topology submitted by `G_IndicatorsClass::DrawAll`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudPrimitiveType {
    TriangleList,
    TriangleStrip,
    TriangleFan,
    LineList,
    LineStrip,
}

/// One typed draw operation emitted by `G_IndicatorsClass::DrawAll` (GAME RVA `0x1fb060`).
#[derive(Clone, Debug, PartialEq)]
pub enum HudDrawOp {
    SetAlphaBlend,
    SetUseZBuffer(bool),
    SetZFunc(u32),
    SetCullNone(bool),
    SetViewport(HudViewport),
    SetTexture(Option<String>),
    DrawPrimitive {
        primitive: HudPrimitiveType,
        primitive_count: u32,
        verts: Vec<TlVertex>,
    },
    DrawIndexedPrimitive {
        primitive: HudPrimitiveType,
        vertex_count: u32,
        primitive_count: u32,
        verts: Vec<TlVertex>,
    },
    DrawText {
        text: String,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        flags: u32,
        font: u32,
        multi_line: bool,
    },
}

/// Ordered HUD draw list produced by `G_IndicatorsClass::DrawAll`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudDrawList {
    pub ops: Vec<HudDrawOp>,
}

/// Per-car 3D bounding-box snapshot passed into `DrawAll` for `INDF_RADAR`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadarCarDrawBox {
    pub car: crate::script_scheduler::ActorReferenceId,
    pub frame_is_on: bool,
    pub local_matrix: [[f32; 4]; 4],
    pub pivot: [f32; 3],
    pub size: [f32; 3],
}

/// Per-object 3D bounding-box snapshot passed into `DrawAll` for `INDF_RADAR`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadarItemDrawBox {
    pub object: crate::game_collision::DynamicCollisionKey,
    pub matrix: [[f32; 4]; 4],
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
}

/// External scene/profile inputs read by `G_IndicatorsClass::DrawAll`.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawAllContext {
    pub camera_hides_crosshair: bool,
    pub cursor_mode: u32,
    pub subtitles_enabled: bool,
    pub camera_pos: [f32; 3],
    pub camera_dir: [f32; 3],
    pub player_car_pos: Option<[f32; 3]>,
    pub player_car_dir: Option<[f32; 3]>,
    pub compass_dest_pos: Option<[f32; 3]>,
    pub radar_car_boxes: Vec<RadarCarDrawBox>,
    pub radar_item_boxes: Vec<RadarItemDrawBox>,
    pub viewport: HudViewport,
}

impl Default for DrawAllContext {
    fn default() -> Self {
        Self {
            camera_hides_crosshair: false,
            cursor_mode: CURSOR_CROSSHAIR,
            subtitles_enabled: true,
            camera_pos: [0.0, 0.0, 0.0],
            camera_dir: [0.0, 0.0, 1.0],
            player_car_pos: None,
            player_car_dir: None,
            compass_dest_pos: None,
            radar_car_boxes: Vec::new(),
            radar_item_boxes: Vec::new(),
            viewport: HudViewport::default(),
        }
    }
}

/// Safe C-style `sprintf` subset for two integer arguments (`%d`, `%u`, `%i`,
/// `%02d`, `%2d`, `%%`, etc.) used by `RaceSetTime` / `RaceSetLapTime` /
/// `RaceSetBestTime` / `RaceSetPosition` / `RaceSetLaps`.
fn format_two_u32_printf(fmt: &str, first: u32, second: u32, max_len: usize) -> String {
    let mut out = String::new();
    let mut chars = fmt.chars().peekable();
    let mut arg_idx = 0usize;
    let args = [first, second];
    while let Some(ch) = chars.next() {
        if out.len() >= max_len {
            break;
        }
        if ch != '%' {
            if out.len() + ch.len_utf8() > max_len {
                break;
            }
            out.push(ch);
            continue;
        }
        let Some(&next) = chars.peek() else {
            if out.len() < max_len {
                out.push('%');
            }
            break;
        };
        if next == '%' {
            chars.next();
            if out.len() < max_len {
                out.push('%');
            }
            continue;
        }
        let mut zero_pad = false;
        let mut left_align = false;
        while let Some(&flag) = chars.peek() {
            if matches!(flag, '0' | '-' | '+' | ' ') {
                if flag == '0' {
                    zero_pad = true;
                } else if flag == '-' {
                    left_align = true;
                }
                chars.next();
            } else {
                break;
            }
        }
        let mut width: usize = 0;
        while let Some(&digit) = chars.peek() {
            if digit.is_ascii_digit() {
                width = width
                    .saturating_mul(10)
                    .saturating_add((digit as u8 - b'0') as usize)
                    .min(max_len);
                chars.next();
            } else {
                break;
            }
        }
        if matches!(chars.peek(), Some('.')) {
            chars.next();
            while matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
                chars.next();
            }
        }
        if matches!(chars.peek(), Some('l' | 'h')) {
            chars.next();
        }
        let Some(spec) = chars.next() else {
            break;
        };
        let val = args.get(arg_idx).copied().unwrap_or(0);
        arg_idx += 1;
        let formatted = match spec {
            'd' | 'i' => {
                let signed = val as i32;
                if width > 0 {
                    if left_align {
                        format!("{signed:<width$}")
                    } else if zero_pad {
                        format!("{signed:0width$}")
                    } else {
                        format!("{signed:>width$}")
                    }
                } else {
                    format!("{signed}")
                }
            }
            'u' => {
                if width > 0 {
                    if left_align {
                        format!("{val:<width$}")
                    } else if zero_pad {
                        format!("{val:0width$}")
                    } else {
                        format!("{val:>width$}")
                    }
                } else {
                    format!("{val}")
                }
            }
            'x' => {
                if width > 0 && zero_pad {
                    format!("{val:0width$x}")
                } else {
                    format!("{val:x}")
                }
            }
            'X' => {
                if width > 0 && zero_pad {
                    format!("{val:0width$X}")
                } else {
                    format!("{val:X}")
                }
            }
            other => {
                let mut literal = String::from("%");
                literal.push(other);
                literal
            }
        };
        for out_ch in formatted.chars() {
            if out.len() + out_ch.len_utf8() > max_len {
                break;
            }
            out.push(out_ch);
        }
    }
    out
}

/// Clamped float-to-alpha byte helper (`0..=255`), guarding NaN/Inf/negatives.
fn clamped_alpha_u32(unit: f32) -> u32 {
    if !unit.is_finite() || unit <= 0.0 {
        return 0;
    }
    let scaled = unit * 255.0;
    if scaled >= 255.0 {
        0xff
    } else {
        scaled as u32
    }
}

/// Safe `S_vector::Normalize` for ground/3D vectors; returns zero vector when degenerate.
fn normalize_vec3(v: [f32; 3]) -> [f32; 3] {
    let sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !sq.is_finite() || sq < 1e-12 {
        return [0.0, 0.0, 0.0];
    }
    let inv = 1.0 / sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// Safe `S_vector::AngleTo` (`I3d_math.cpp`), with `acos` argument clamped to `[-1, 1]`.
fn angle_between_vec3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let sq_a = a[0] * a[0] + a[1] * a[1] + a[2] * a[2];
    let sq_b = b[0] * b[0] + b[1] * b[1] + b[2] * b[2];
    let prod = sq_a * sq_b;
    if !prod.is_finite() || prod <= 1e-12 {
        return 0.0;
    }
    let denom = prod.sqrt();
    if denom < 1e-6 || !denom.is_finite() {
        return 0.0;
    }
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cos_val = (dot / denom).clamp(-1.0, 1.0);
    cos_val.acos()
}

/// Identity 4x4 row-major affine matrix (`I3d_math.cpp`).
fn identity_mat4() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// `S_matrix::SetDir(dir)` (`I3d_math.cpp:631-649`) with zero-div guards.
fn mat4_set_dir(dir: [f32; 3]) -> [[f32; 4]; 4] {
    let mut m = identity_mat4();
    let z_axis = normalize_vec3(dir);
    if z_axis == [0.0, 0.0, 0.0] {
        return m;
    }
    m[2] = [z_axis[0], z_axis[1], z_axis[2], 0.0];
    let sq = dir[2] * dir[2] + dir[0] * dir[0];
    if sq.is_finite() && sq > 1e-6 {
        let inv = 1.0 / sq.sqrt();
        m[0][0] = dir[2] * inv;
        m[0][1] = 0.0;
        m[0][2] = -(dir[0] * inv);
    }
    // row 1 = -(row 0 x dir)
    let r0 = [m[0][0], m[0][1], m[0][2]];
    let cross = [
        r0[1] * dir[2] - r0[2] * dir[1],
        r0[2] * dir[0] - r0[0] * dir[2],
        r0[0] * dir[1] - r0[1] * dir[0],
    ];
    let y_axis = normalize_vec3([-cross[0], -cross[1], -cross[2]]);
    if y_axis != [0.0, 0.0, 0.0] {
        m[1] = [y_axis[0], y_axis[1], y_axis[2], 0.0];
    }
    m
}

/// `S_matrix::Inverse` (`I3d_math.cpp:221-249`) for affine matrices; returns identity when singular.
fn mat4_inverse_affine(mat: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let c00 = mat[1][1] * mat[2][2] - mat[2][1] * mat[1][2];
    let c10 = mat[2][2] * mat[1][0] - mat[2][0] * mat[1][2];
    let c20 = mat[2][1] * mat[1][0] - mat[1][1] * mat[2][0];
    let det = mat[0][0] * c00 - c10 * mat[0][1] + c20 * mat[0][2];
    if !det.is_finite() || det.abs() < 1e-6 {
        return identity_mat4();
    }
    let inv_det = 1.0 / det;
    let mut out = identity_mat4();
    out[0][0] = inv_det * c00;
    out[0][1] = -(mat[2][2] * mat[0][1] - mat[2][1] * mat[0][2]) * inv_det;
    out[0][2] = (mat[1][2] * mat[0][1] - mat[0][2] * mat[1][1]) * inv_det;
    out[1][0] = -inv_det * c10;
    out[1][1] = (mat[0][0] * mat[2][2] - mat[0][2] * mat[2][0]) * inv_det;
    out[1][2] = -(mat[0][0] * mat[1][2] - mat[0][2] * mat[1][0]) * inv_det;
    out[2][0] = inv_det * c20;
    out[2][1] = -(mat[2][1] * mat[0][0] - mat[2][0] * mat[0][1]) * inv_det;
    out[2][2] = (mat[1][1] * mat[0][0] - mat[1][0] * mat[0][1]) * inv_det;
    out[3][0] = -(mat[3][0] * out[0][0] + mat[3][1] * out[1][0] + mat[3][2] * out[2][0]);
    out[3][1] = -(mat[3][0] * out[0][1] + mat[3][1] * out[1][1] + mat[3][2] * out[2][1]);
    out[3][2] = -(mat[3][0] * out[0][2] + mat[3][1] * out[1][2] + mat[3][2] * out[2][2]);
    out
}

/// Row-vector affine matrix product `a * b` (`I3d_math.cpp:254-377`).
fn mat4_mul_affine(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = identity_mat4();
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    for c in 0..3 {
        out[3][c] = a[3][0] * b[0][c] + a[3][1] * b[1][c] + a[3][2] * b[2][c] + b[3][c];
    }
    out
}

/// Row-vector * affine matrix transform `v * m`.
fn vec3_mul_mat4(v: [f32; 3], m: &[[f32; 4]; 4]) -> [f32; 3] {
    [
        v[0] * m[0][0] + v[1] * m[1][0] + v[2] * m[2][0] + m[3][0],
        v[0] * m[0][1] + v[1] * m[1][1] + v[2] * m[2][1] + m[3][1],
        v[0] * m[0][2] + v[1] * m[1][2] + v[2] * m[2][2] + m[3][2],
    ]
}

/// `SetIntervalVertices` (`g_indicators.cpp:4131-4179`): builds up to 15 fan
/// vertices around `center` for the timer sweep.
fn build_interval_vertices(
    center: [f32; 2],
    radius: [f32; 2],
    end_fraction: f32,
    value_sixtieths: f32,
    out: &mut [TlVertex; 15],
) -> u32 {
    if !end_fraction.is_finite() || !value_sixtieths.is_finite() {
        return 0;
    }
    let start_frac = value_sixtieths / 60.0;
    let mut end_frac = end_fraction;
    if end_frac < start_frac {
        end_frac += 1.0;
    }
    let tau = 2.0 * core::f32::consts::PI;
    let start = start_frac * tau;
    let mut end = end_frac * tau;
    out[0] = TlVertex::colored_point(center[0], center[1], 0x4fff_0000, 0.0, 0.0);
    let mut color: u32 = 0x8fff_0000;
    let mut n: usize = 1;
    let step = degrees(30.0);
    while end > start {
        let (s, c) = end.sin_cos();
        let px = center[0] + s * radius[0];
        let py = center[1] - c * radius[1];
        out[n] = TlVertex::colored_point(px, py, color, 0.0, 0.0);
        if n > 13 {
            break;
        }
        if color > 0x2a00_0000 {
            color -= 0x2a00_0000;
        } else {
            color = 0x00ff_0000;
        }
        end -= step;
        n += 1;
    }
    let (s, c) = start.sin_cos();
    let px = center[0] + s * radius[0];
    let py = center[1] - c * radius[1];
    out[n] = TlVertex::colored_point(px, py, color, 0.0, 0.0);
    (n + 1) as u32
}

/// C `atoi`-equivalent prefix decimal parser: skips ASCII whitespace, reads an
/// optional `+`/`-` sign and base-10 digits, stopping at the first non-digit
/// (e.g. `,` or `~` in intro subtitle records).
fn c_atoi(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut negative = false;
    if i < bytes.len() {
        match bytes[i] {
            b'-' => {
                negative = true;
                i += 1;
            }
            b'+' => {
                i += 1;
            }
            _ => {}
        }
    }
    let mut acc: u32 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        acc = acc.wrapping_mul(10).wrapping_add((bytes[i] - b'0') as u32);
        i += 1;
    }
    if negative {
        acc.wrapping_neg() as i32
    } else {
        acc as i32
    }
}

/// `G_IndicatorsClass::TextSize` (`g_indicators.cpp:4487-4507`, GAME `0x6036d0`)
/// width measurement over a borrowed font 0; returns `0.0` when no font metrics
/// are loaded (matching zeroed `G_Font`).
fn measure_font_text_width(
    font: Option<crate::menu_text_drawing::MenuFont<'_>>,
    text: &[u8],
    size: f32,
    stop: Option<usize>,
) -> f32 {
    let Some(font) = font else {
        return 0.0;
    };
    let spacing = size * font.metrics.tracking;
    let char_size = size * font.metrics.width_scale;
    let mut width = 0.0_f32;
    for (offset, byte) in text.iter().copied().enumerate() {
        if byte == 0 || stop.is_some_and(|limit| offset >= limit) {
            break;
        }
        let glyph_idx = (font.translation[usize::from(byte)] & 0xff) as usize;
        let glyph_w = font
            .metrics
            .glyphs
            .get(glyph_idx)
            .map_or(0.0, |glyph| glyph.width);
        if (glyph_w as f64) < 0.001 {
            width += char_size * 0.3;
        } else {
            width += char_size * glyph_w - spacing;
        }
    }
    width + spacing
}

/// `G_IndicatorsClass::HledejZlom` (`g_indicators.cpp:4511-4544`, GAME `0x603780`)
/// line-break search with an optional exclusive byte-offset `stop`.
fn find_line_break_with_stop(
    font: Option<crate::menu_text_drawing::MenuFont<'_>>,
    text: &[u8],
    sx: f32,
    size: f32,
    stop: Option<usize>,
) -> usize {
    let mut space: Option<usize> = None;
    let spacing = font.map_or(0.0, |f| size * f.metrics.tracking);
    let char_size = font.map_or(0.0, |f| size * f.metrics.width_scale);
    let limit = sx - spacing;
    let mut width = 0.0_f32;
    for (offset, byte) in text.iter().copied().enumerate() {
        if byte == 0 {
            return offset;
        }
        if let Some(stop_offset) = stop {
            if offset >= stop_offset {
                return stop_offset;
            }
        }
        if byte == b' ' {
            space = Some(offset);
        } else if byte == b'~' {
            return offset;
        }
        if let Some(font) = font {
            let glyph_idx = (font.translation[usize::from(byte)] & 0xff) as usize;
            let glyph_w = font
                .metrics
                .glyphs
                .get(glyph_idx)
                .map_or(0.0, |glyph| glyph.width);
            if (glyph_w as f64) < 0.001 {
                width += char_size * 0.3;
            } else {
                width += char_size * glyph_w - spacing;
            }
            if width > limit {
                return space.unwrap_or(offset);
            }
        }
    }
    text.len()
}

/// `G_IndicatorsClass::HledejZlom` (`g_indicators.cpp:4511-4544`, GAME `0x603780`)
/// line-break search returning the byte offset within `text` where the current
/// line ends (at `'~'`, the last `' '` before exceeding `sx`, the overflowing
/// byte if there was no space, or `text.len()` at NUL/end).
fn find_line_break(
    font: Option<crate::menu_text_drawing::MenuFont<'_>>,
    text: &[u8],
    sx: f32,
    size: f32,
) -> usize {
    find_line_break_with_stop(font, text, sx, size, None)
}

/// Owned HUD state. This is a typed owner, not a mirrored `0x4e38`-byte
/// layout: only the evidenced offsets named in the docs (`show_flags`
/// 0x40a4, `show_flags_stack` 0x40a8) keep their addresses as provenance.
#[derive(Clone, Debug, PartialEq)]
pub struct IndicatorsState {
    show_flags: u32,
    show_flags_stack: Vec<u32>,
    language: u32,
    language_primary: Option<lhr_assets::LanguageFontMap>,
    language_credits: Option<lhr_assets::LanguageFontMap>,
    fonts: [Option<lhr_assets::FontMetrics>; NUM_FONTS],
    font_trans_tables: [[u16; 256]; NUM_FONTS],
    font_textures: [Option<String>; NUM_FONTS],
    hud_textures: IndicatorTextureSlots,
    dial_asset: Option<&'static str>,
    icons_asset: Option<&'static str>,
    map_texture_present: bool,
    fade_texture_present: bool,
    timer_hour: u32,
    timer_minute: u32,
    timer_second: u32,
    timer_millisecond: u32,
    timer_interval_ms: u32,
    timer_interval_minute: f32,
    timer_interval_second: f32,
    timer_hands_invalid: bool,
    timer_hours_value: f32,
    timer_minutes_value: f32,
    timer_seconds_value: f32,
    timer_hand_corners: [NeedleCorners; 3],
    timer_cifernik_verts: [TlVertex; 24],
    timer_interval_verts: [TlVertex; 15],
    timer_interval_num_verts: u32,
    tach_speed_value: f32,
    tach_revs_value: f32,
    tach_fuel_value: f32,
    tach_speed_corners: NeedleCorners,
    tach_revs_corners: NeedleCorners,
    tach_fuel_corners: NeedleCorners,
    tachometr_ciselnik_verts: [TlVertex; 54],
    tachometr_rafiky_verts: [TlVertex; 18],
    player_verts: [TlVertex; 18],
    display_column: f32,
    gear_column: f32,
    gearing_mode: bool,
    fuel_low: bool,
    fuel_light_phase: f32,
    car_damage: f32,
    lives: u32,
    lives_text: String,
    ammo: u32,
    ammo_spare: u32,
    ammo_text: String,
    accuracy: f32,
    panel_icon_alpha: u32,
    wingman_names: [u32; 4],
    wingman_lives: [u32; 4],
    compass_destination_present: bool,
    console_lines: [ConsoleLine; CONSOLE_LINES],
    console_first: u32,
    console_count: u32,
    subtitles: Vec<MissionHelpLine>,
    mission_help: Vec<MissionHelpLine>,
    intro_subtitles: Vec<IntroSubtitle>,
    intro_subtitles_waiting: Vec<IntroSubtitleWaiting>,
    crew_times: [f32; MAX_CREW_QUADS],
    crew_verts: [TlVertex; MAX_CREW_QUADS * 6],
    thief_indicator: f32,
    refulling_indicator: f32,
    widescreen_time: u32,
    widescreen_length: u32,
    widescreen_color: u32,
    widescreen_on: bool,
    widescreen_verts: [TlVertex; WIDESCREEN_VERTS],
    fade_color: u32,
    fade_length: u32,
    fade_time: u32,
    fade_in: bool,
    overlay_fade: f32,
    overlay_color: u32,
    overlay_name: Option<Vec<u8>>,
    overlay_texture_requested: bool,
    overlay_opaque: bool,
    radar_cars: Vec<RadarCar>,
    radar_player_car: Option<crate::script_scheduler::ActorReferenceId>,
    radar_items: Vec<RadarItem>,
    radar_unknown_44bc: u32,
    radar_scale: f32,
    radar_left_edge: Vec<[f32; 3]>,
    radar_right_edge: Vec<[f32; 3]>,
    race_start_flag_last: u32,
    race_start_flag: u32,
    race_start_last_time: f32,
    race_start_time: f32,
    race_time: String,
    race_lap_time: String,
    race_best_time: String,
    race_position: String,
    race_laps: String,
    race_flash_text: String,
    race_flash_alpha: f32,
    bonus_count: i32,
    bonus_text: Option<String>,
    play_time: u32,
    symbol_index: u32,
    symbol_color: i32,
    progress: f32,
    map_enabled: bool,
    text_out_of_city: String,
    parhelia_center: bool,
    parhelia_layout: ParheliaLayout,
    screen_size: [f32; 2],
    screen_scale: [f32; 2],
    hud_size: [f32; 2],
    hud_scale: [f32; 2],
    screen_edges: [[f32; 2]; 2],
    tachometer_pos: [f32; 2],
    revs_pos: [f32; 2],
    timer_pos: [f32; 2],
    screen_center: [f32; 2],
    widescreen_ratio: f32,
    crew_quads: u32,
}

fn zero_corners() -> NeedleCorners {
    NeedleCorners {
        tail_left: [0.0; 2],
        tip_left: [0.0; 2],
        tail_right: [0.0; 2],
        tip_right: [0.0; 2],
    }
}

fn zero_vertex() -> TlVertex {
    TlVertex::colored_point(0.0, 0.0, 0, 0.0, 0.0)
}

impl IndicatorsState {
    /// Constructor (GAME 0x5f6b70, `g_indicators.cpp:118-136`): the `__idx`
    /// index-buffer loop is device vertex setup and stays deferred; the
    /// language tables zero, the font texture words NULL and `ResetValues`
    /// below are owned here with the staged clock.
    pub fn constructed(clock: TimerClock) -> Self {
        let mut state = Self {
            show_flags: 0,
            show_flags_stack: Vec::new(),
            language: 0,
            language_primary: None,
            language_credits: None,
            fonts: [None, None, None, None],
            font_trans_tables: [[0; 256]; NUM_FONTS],
            font_textures: [None, None, None, None],
            hud_textures: IndicatorTextureSlots::default(),
            dial_asset: None,
            icons_asset: None,
            map_texture_present: false,
            fade_texture_present: false,
            timer_hour: 0,
            timer_minute: 0,
            timer_second: 0,
            timer_millisecond: 0,
            timer_interval_ms: 0,
            timer_interval_minute: 0.0,
            timer_interval_second: 0.0,
            timer_hands_invalid: true,
            timer_hours_value: -1.0,
            timer_minutes_value: -1.0,
            timer_seconds_value: -1.0,
            timer_hand_corners: [zero_corners(), zero_corners(), zero_corners()],
            timer_cifernik_verts: [zero_vertex(); 24],
            timer_interval_verts: [zero_vertex(); 15],
            timer_interval_num_verts: 0,
            tach_speed_value: 0.0,
            tach_revs_value: 0.0,
            tach_fuel_value: 0.0,
            tach_speed_corners: zero_corners(),
            tach_revs_corners: zero_corners(),
            tach_fuel_corners: zero_corners(),
            tachometr_ciselnik_verts: [zero_vertex(); 54],
            tachometr_rafiky_verts: [zero_vertex(); 18],
            player_verts: [zero_vertex(); 18],
            display_column: 0.0,
            gear_column: 0.0,
            gearing_mode: false,
            fuel_low: false,
            fuel_light_phase: 0.0,
            car_damage: 0.0,
            lives: 0,
            lives_text: String::new(),
            ammo: 0,
            ammo_spare: 0,
            ammo_text: String::new(),
            accuracy: 0.0,
            panel_icon_alpha: 0,
            wingman_names: [0; 4],
            wingman_lives: [0; 4],
            compass_destination_present: false,
            console_lines: Default::default(),
            console_first: 0,
            console_count: 0,
            subtitles: Vec::new(),
            mission_help: Vec::new(),
            intro_subtitles: Vec::new(),
            intro_subtitles_waiting: Vec::new(),
            crew_times: [0.0; MAX_CREW_QUADS],
            crew_verts: [zero_vertex(); MAX_CREW_QUADS * 6],
            thief_indicator: 0.0,
            refulling_indicator: 0.0,
            widescreen_time: 0,
            widescreen_length: 0,
            widescreen_color: 0,
            widescreen_on: false,
            widescreen_verts: [zero_vertex(); WIDESCREEN_VERTS],
            fade_color: 0,
            fade_length: 0,
            fade_time: 0,
            fade_in: false,
            overlay_fade: 0.0,
            overlay_color: 0,
            overlay_name: None,
            overlay_texture_requested: false,
            overlay_opaque: false,
            radar_cars: Vec::new(),
            radar_player_car: None,
            radar_items: Vec::new(),
            radar_unknown_44bc: 0,
            radar_scale: 0.0,
            radar_left_edge: Vec::new(),
            radar_right_edge: Vec::new(),
            race_start_flag_last: 0,
            race_start_flag: RACE_START_NONE,
            race_start_last_time: 0.0,
            race_start_time: 0.0,
            race_time: String::new(),
            race_lap_time: String::new(),
            race_best_time: String::new(),
            race_position: String::new(),
            race_laps: String::new(),
            race_flash_text: String::new(),
            race_flash_alpha: 0.0,
            bonus_count: BONUS_NONE,
            bonus_text: None,
            play_time: 0,
            symbol_index: 0,
            symbol_color: 0,
            progress: 0.0,
            map_enabled: false,
            text_out_of_city: " ".to_string(),
            parhelia_center: false,
            parhelia_layout: ParheliaLayout::None,
            screen_size: [0.0; 2],
            screen_scale: [0.0; 2],
            hud_size: [0.0; 2],
            hud_scale: [0.0; 2],
            screen_edges: [[0.0; 2]; 2],
            tachometer_pos: [0.0; 2],
            revs_pos: [0.0; 2],
            timer_pos: [0.0; 2],
            screen_center: [0.0; 2],
            widescreen_ratio: 0.0,
            crew_quads: 0,
        };
        state.reset_values(clock);
        state
    }

    /// `ResetValues` (GAME 0x5f6cf0, `g_indicators.cpp:140-193`) in native
    /// order. Uninitialized-native fields (`car_damage`, `display_column`,
    /// `refulling_indicator`, `progress`, `panel_icon_alpha`, `crew_quads`,
    /// `overlay_color`) stay at the host zero from construction; the vertex
    /// `memset`s and `textDatabase.GetText(0x5f)` refresh are deferred to
    /// the device/text owners.
    pub fn reset_values(&mut self, clock: TimerClock) {
        self.show_flags = 0;
        self.show_flags_stack.clear();
        self.tachometr_set_gear(0, false);
        // Native passes 0 fuel with 0 revs, so `fuel_low` ends true and the
        // light phase stays 0; the odometer only feeds deferred digits.
        self.tachometr_set_values(0.0, 0.0, 0.0, 0.0);
        self.fuel_light_phase = 0.0;
        self.player_set_lives(100);
        self.player_set_ammo(16, 30);
        self.player_set_accuracy(1.0);
        for wingman in 0..MAX_WINGMEN {
            self.player_set_wingman_name(wingman as u32, 0);
            self.player_set_wingman_lives(wingman as u32, 100);
        }
        self.set_compass_destination(false);
        self.thief_indicator = 0.5;
        self.console_first = 0;
        self.console_count = 0;
        self.timer_millisecond = 0;
        self.timer_set_time(clock.hour, clock.minute, clock.second);
        self.timer_set_interval(130);
        self.set_widescreen_ratio(0.5);
        self.timer_cifernik_verts = [zero_vertex(); 24];
        self.timer_interval_verts = [zero_vertex(); 15];
        self.timer_interval_num_verts = 0;
        self.radar_player_car = None;
        self.radar_cars.clear();
        self.radar_unknown_44bc = 0;
        self.radar_items.clear();
        self.radar_scale = 0.9;
        self.race_start_last_time = 0.0;
        self.race_start_time = 0.0;
        self.race_time.clear();
        self.race_lap_time.clear();
        self.race_best_time.clear();
        self.race_position.clear();
        self.race_laps.clear();
        self.play_time = 0;
        self.overlay_fade = 0.0;
        self.overlay_texture_requested = false;
        self.overlay_name = None;
        self.overlay_opaque = false;
        self.map_texture_present = false;
        self.hud_textures.texture_map = None;
        self.fade_texture_present = false;
        self.symbol_index = 0;
        // Native stores -1 (`symbol_color = -1`, `g_indicators.cpp:187`).
        self.symbol_color = -1;
        self.map_enabled = false;
        self.parhelia_center = false;
        self.clear_intro_subtitle_slots();
        self.bonus_set_count(BONUS_NONE);
    }

    /// `G_IndicatorsClass::~G_IndicatorsClass` (GAME RVA `0x1f6a80`, VA
    /// `0x5f6a80`; mafia-re `g_indicators.h:177-179,631-633`): implicit
    /// destructor destroying all member vectors in reverse member declaration
    /// order (`radar_items`, `radar_cars`, `intro_subtitles_waiting`,
    /// `intro_subtitles`, `mission_help`, `subtitles`, `show_flags_stack`) and
    /// releasing staged edge/overlay allocations. Returns total entries freed.
    pub fn destruct(&mut self) -> usize {
        let mut freed = 0usize;
        freed = freed.saturating_add(self.radar_items.len());
        self.radar_items.clear();
        self.radar_items.shrink_to_fit();
        freed = freed.saturating_add(self.radar_cars.len());
        self.radar_cars.clear();
        self.radar_cars.shrink_to_fit();
        freed = freed.saturating_add(self.intro_subtitles_waiting.len());
        self.intro_subtitles_waiting.clear();
        self.intro_subtitles_waiting.shrink_to_fit();
        freed = freed.saturating_add(self.intro_subtitles.len());
        self.intro_subtitles.clear();
        self.intro_subtitles.shrink_to_fit();
        freed = freed.saturating_add(self.mission_help.len());
        self.mission_help.clear();
        self.mission_help.shrink_to_fit();
        freed = freed.saturating_add(self.subtitles.len());
        self.subtitles.clear();
        self.subtitles.shrink_to_fit();
        freed = freed.saturating_add(self.show_flags_stack.len());
        self.show_flags_stack.clear();
        self.show_flags_stack.shrink_to_fit();
        self.radar_left_edge.clear();
        self.radar_left_edge.shrink_to_fit();
        self.radar_right_edge.clear();
        self.radar_right_edge.shrink_to_fit();
        self.overlay_name = None;
        freed
    }

    /// `G_IndicatorsClass::LoadFont` (GAME RVA `0x1f6f30`, VA `0x5f6f30`;
    /// mafia-re `g_indicators.cpp:217-236`): selects `language_credits` or
    /// `language_primary`, releases any previous `font_textures[font]`, creates
    /// `font<font><suffix>.tga` (`ITC_ALPHA`), reads `tables\font<font><suffix>.gmf`
    /// into `fonts[font]` if present, and binds `fontTranstable[font]` to the
    /// selected language's 256-entry glyph map.
    pub fn load_font(
        &mut self,
        credits: bool,
        font: u32,
        gmf_source: &mut dyn MenuFontMetricsSource,
    ) -> Result<LoadFontResult, String> {
        let idx = font as usize;
        if idx >= NUM_FONTS {
            return Err(format!("LoadFont index {font} out of range 0..{NUM_FONTS}"));
        }
        let (suffix, glyph_map) = {
            let lang = if credits {
                self.language_credits.as_ref()
            } else {
                self.language_primary.as_ref()
            };
            match lang {
                Some(map) => (map.font_suffix.clone(), map.glyph_map),
                None => (String::new(), [0u16; 256]),
            }
        };
        let replaced_previous = self.font_textures[idx].take().is_some();
        let texture_name = format!("font{font}{suffix}.tga");
        self.font_textures[idx] = Some(texture_name.clone());
        let gmf_path = format!("tables\\font{font}{suffix}.gmf");
        let metrics_bytes = gmf_source.read_font_metrics(gmf_path.as_bytes())?;
        let metrics_loaded = if let Some(bytes) = metrics_bytes {
            let parsed = lhr_assets::parse_font_metrics(&bytes)
                .map_err(|err| format!("LoadFont parse {gmf_path}: {err}"))?;
            self.fonts[idx] = Some(parsed);
            true
        } else {
            false
        };
        self.font_trans_tables[idx] = glyph_map;
        Ok(LoadFontResult {
            font,
            credits,
            texture_name,
            gmf_path,
            replaced_previous,
            metrics_loaded,
        })
    }

    /// `G_IndicatorsClass::LanguageSelect` (GAME RVA `0x1f7000`, VA `0x5f7000`;
    /// mafia-re `g_indicators.cpp:239-266`): builds `tables\lang_<xx>.def`
    /// (`"en"` when `language == 0`, else high byte then low byte of `language`),
    /// loads `language_primary`, then loads `tables\lang_cz.def` into
    /// `language_credits`.
    pub fn language_select<F>(
        &mut self,
        language: u32,
        mut read_table: F,
    ) -> Result<LanguageSelectResult, String>
    where
        F: FnMut(&[u8]) -> Result<Option<Vec<u8>>, String>,
    {
        let mut name_bytes = *b"tables\\lang_en.def";
        if language != 0 {
            let hi = ((language >> 8) & 0xff) as u8;
            let lo = (language & 0xff) as u8;
            if matches!(hi, 0 | b'/' | b'\\') || matches!(lo, 0 | b'/' | b'\\') {
                return Err(format!("LanguageSelect invalid code 0x{language:04x}"));
            }
            name_bytes[12] = hi;
            name_bytes[13] = lo;
        }
        let primary_path = String::from_utf8_lossy(&name_bytes).into_owned();
        let primary_loaded = if let Some(bytes) = read_table(&name_bytes)? {
            let map = lhr_assets::parse_language_font_map(&bytes)
                .map_err(|err| format!("LanguageSelect parse {primary_path}: {err}"))?;
            self.language = u32::from_le_bytes([
                map.raw_header[4],
                map.raw_header[5],
                map.raw_header[6],
                map.raw_header[7],
            ]);
            self.language_primary = Some(map);
            true
        } else {
            false
        };
        let credits_loaded = if let Some(bytes) = read_table(b"tables\\lang_cz.def")? {
            let map = lhr_assets::parse_language_font_map(&bytes)
                .map_err(|err| format!("LanguageSelect parse tables\\lang_cz.def: {err}"))?;
            self.language_credits = Some(map);
            true
        } else {
            false
        };
        Ok(LanguageSelectResult {
            primary_path,
            primary_loaded,
            credits_loaded,
        })
    }

    /// `G_IndicatorsClass::Create` (GAME RVA `0x1f70e0`, VA `0x5f70e0`;
    /// mafia-re `g_indicators.cpp:276-314`): clears deferred slots (`texture_map`,
    /// `texture_int2`, `textureIcons`), stages the 10 startup HUD textures in
    /// exact native order, loads fonts 0..4 for the primary language, and calls
    /// `ResetValues`.
    pub fn create(
        &mut self,
        clock: TimerClock,
        gmf_source: &mut dyn MenuFontMetricsSource,
    ) -> Result<CreateIndicatorsResult, String> {
        let specs = [
            IndicatorTextureSpec {
                name: "logoplay.bmp",
                alpha_name: None,
                flags: 0,
            },
            IndicatorTextureSpec {
                name: "2sight.bmp",
                alpha_name: Some("2sight+.bmp"),
                flags: ITC_TRUECOLOR | ITC_USE_ALPHA,
            },
            IndicatorTextureSpec {
                name: "racestart.bmp",
                alpha_name: None,
                flags: ITC_ALPHA,
            },
            IndicatorTextureSpec {
                name: "racewrong.bmp",
                alpha_name: None,
                flags: 0,
            },
            IndicatorTextureSpec {
                name: "2blood.bmp",
                alpha_name: Some("2blood+.bmp"),
                flags: ITC_USE_ALPHA,
            },
            IndicatorTextureSpec {
                name: "1int.tga",
                alpha_name: None,
                flags: ITC_COLORKEY,
            },
            IndicatorTextureSpec {
                name: "1numbers.tga",
                alpha_name: None,
                flags: ITC_ALPHA,
            },
            IndicatorTextureSpec {
                name: "0textura.tga",
                alpha_name: None,
                flags: ITC_ALPHA,
            },
            IndicatorTextureSpec {
                name: "radarclp.bmp",
                alpha_name: None,
                flags: ITC_COLORKEY,
            },
            IndicatorTextureSpec {
                name: "2intbenal.tga",
                alpha_name: None,
                flags: ITC_COLORKEY,
            },
        ];
        self.hud_textures.texture_map = None;
        self.map_texture_present = false;
        self.hud_textures.texture_logo = Some(specs[0].name.to_string());
        self.hud_textures.texture_sight = Some(specs[1].name.to_string());
        self.hud_textures.texture_race_start = Some(specs[2].name.to_string());
        self.hud_textures.texture_race_wrong = Some(specs[3].name.to_string());
        self.hud_textures.texture_crew = Some(specs[4].name.to_string());
        self.hud_textures.texture_int = Some(specs[5].name.to_string());
        self.hud_textures.texture_int2 = None;
        self.dial_asset = None;
        self.hud_textures.texture_numbers = Some(specs[6].name.to_string());
        self.hud_textures.texture_textura = Some(specs[7].name.to_string());
        self.hud_textures.texture_radar_clip = Some(specs[8].name.to_string());
        self.hud_textures.texture_icons = None;
        self.icons_asset = None;
        self.hud_textures.texture_benzin = Some(specs[9].name.to_string());
        let mut fonts = Vec::with_capacity(NUM_FONTS);
        for font in 0..NUM_FONTS as u32 {
            fonts.push(self.load_font(false, font, gmf_source)?);
        }
        self.reset_values(clock);
        Ok(CreateIndicatorsResult {
            textures: specs.to_vec(),
            fonts,
        })
    }

    /// `G_IndicatorsClass::Destroy` (GAME RVA `0x1f7250`, VA `0x5f7250`;
    /// mafia-re `g_indicators.cpp:318-371`): releases the 4 font textures and
    /// 13 HUD textures in exact native release order, nulling every slot.
    /// Returns the released texture names in native release order.
    pub fn destroy(&mut self) -> Vec<String> {
        let mut released = Vec::new();
        for slot in &mut self.font_textures {
            if let Some(name) = slot.take() {
                released.push(name);
            }
        }
        let ordered = [
            &mut self.hud_textures.texture_int,
            &mut self.hud_textures.texture_int2,
            &mut self.hud_textures.texture_numbers,
            &mut self.hud_textures.texture_textura,
            &mut self.hud_textures.texture_radar_clip,
            &mut self.hud_textures.texture_icons,
            &mut self.hud_textures.texture_benzin,
            &mut self.hud_textures.texture_map,
            &mut self.hud_textures.texture_logo,
            &mut self.hud_textures.texture_sight,
            &mut self.hud_textures.texture_race_start,
            &mut self.hud_textures.texture_race_wrong,
            &mut self.hud_textures.texture_crew,
        ];
        for slot in ordered {
            if let Some(name) = slot.take() {
                released.push(name);
            }
        }
        self.dial_asset = None;
        self.icons_asset = None;
        self.map_texture_present = false;
        released
    }

    /// Pure `GameInit` branch (GAME 0x5f73c0, `g_indicators.cpp:355-387`):
    /// night mission picks the `noc` dial/icon variants, the profile
    /// speedometer unit picks the `mph` dial variant.
    pub fn game_init_texture_plan(
        night_mission: bool,
        speedometer_mph: bool,
    ) -> GameInitTexturePlan {
        let dial_asset = match (night_mission, speedometer_mph) {
            (true, true) => "2intnocmph.tga",
            (true, false) => "2intnoc.tga",
            (false, true) => "2intmph.tga",
            (false, false) => "2int.tga",
        };
        let icons_asset = if night_mission {
            "2intauton.tga"
        } else {
            "2intauto.tga"
        };
        GameInitTexturePlan {
            dial_asset,
            icons_asset,
        }
    }

    /// Applies the `GameInit` plan; the texture release/load pair stays with
    /// the device owner.
    pub fn apply_game_init_texture_plan(&mut self, plan: GameInitTexturePlan) {
        self.dial_asset = Some(plan.dial_asset);
        self.icons_asset = Some(plan.icons_asset);
        self.hud_textures.texture_int2 = Some(plan.dial_asset.to_string());
        self.hud_textures.texture_icons = Some(plan.icons_asset.to_string());
    }

    /// `GameInit` (GAME 0x5f73c0, `g_indicators.cpp:355-387`) over the live
    /// owners, each read where the original reads it: first
    /// `act_mission->game->night_mission` (`mov eax, [0x63788c]; mov edx,
    /// [eax+0x24]; mov al, [edx+0x2d44]` at 0x5f73c0-0x5f73cf, the C_game
    /// byte [`GameInlineState`] owns), then after the dial's `Release`
    /// `mafiaLoadSave.settings.speedometer_mph` (`mov al, [0x6d4b44]` at
    /// 0x5f73e4 by night, 0x5f7441 by day). The selected dial and icon
    /// textures replace the previous ones; the `ITexture::Release` and
    /// `igraph->CreateITexture` (`ITC_COLORKEY`, vtable +0x4) device calls
    /// are not composed by this state adapter.
    /// Settings that the profile intake never set stop before any store.
    ///
    /// [`GameInlineState`]: crate::game_housekeeping::GameInlineState
    pub fn game_init(
        &mut self,
        game: &crate::game_housekeeping::GameInlineState,
        load_save: &crate::game_loadsave_lifecycle::LoadSaveProgress,
    ) -> Result<(), &'static str> {
        let night_mission = game.night_mission();
        let settings = load_save.settings.as_ref().ok_or(
            "mafiaLoadSave.settings.speedometer_mph (GAME 0x6d4b44) was never set by G_LoadSaveClass::Init's profile intake (AllDefault 0x6051e0 / ProfileLoad 0x6057f0)",
        )?;
        let plan = Self::game_init_texture_plan(night_mission, settings.speedometer_mph);
        self.apply_game_init_texture_plan(plan);
        Ok(())
    }

    /// `GameDone` (GAME 0x5f74a0, `g_indicators.cpp:391-402`): map released,
    /// radar edges freed, bonus/intermission/race-start cleared,
    /// `TimerSetInterval(0)` re-applied from the current clock.
    pub fn game_done(&mut self) {
        self.map_texture_present = false;
        self.hud_textures.texture_map = None;
        self.radar_left_edge.clear();
        self.radar_right_edge.clear();
        self.bonus_set_count(BONUS_NONE);
        self.clear_intro_subtitle_slots();
        self.race_set_start_flag(RACE_START_NONE);
        self.timer_set_interval(0);
    }

    /// `G_LoadSaveClass::Init` slot clear (GAME 0x604ee0,
    /// `g_loadsave.cpp:120`): a direct `show_flags = 0` store after
    /// `ResolutionChanged`, not a flag removal.
    pub fn clear_flags_slot(&mut self) {
        self.show_flags = 0;
    }

    /// `SetFlags` (GAME 0x47a070, `g_indicators.h:458`).
    pub fn set_flags(&mut self, flags: u32) {
        self.show_flags = flags;
    }

    /// `AddFlags` (GAME 0x47a080, `g_indicators.h:462`).
    pub fn add_flags(&mut self, flags: u32) {
        self.show_flags |= flags;
    }

    /// `RemoveFlags` (GAME 0x47a0a0, `g_indicators.h:466`).
    pub fn remove_flags(&mut self, flags: u32) {
        self.show_flags &= !flags;
    }

    /// `IsShown` (GAME 0x47a0c0, `g_indicators.h:470`).
    pub fn is_shown(&self, flags: u32) -> bool {
        self.show_flags & flags != 0
    }

    /// `PushFlags` (GAME 0x47a0e0, `g_indicators.h:477-481`): pushes the
    /// current flags (member 0x40a8) as `GM_Menu::ExecuteMenu` does while a
    /// menu runs, and returns them.
    pub fn push_flags(&mut self) -> u32 {
        self.show_flags_stack.push(self.show_flags);
        self.show_flags
    }

    /// `PopFlags` (GAME 0x47a2a0, `g_indicators.h:484-491`).
    pub fn pop_flags(&mut self) -> u32 {
        if let Some(flags) = self.show_flags_stack.pop() {
            self.show_flags = flags;
        }
        self.show_flags
    }

    /// `SetSymbol` (GAME 0x47a300, `g_indicators.h:494-501`): `alpha` is
    /// 0..=1; out-of-range host saturation is documented in the module note
    /// (native x86 conversion differs there, inside no tested domain).
    pub fn set_symbol(&mut self, symbol: u32, alpha: f32) {
        self.symbol_index = symbol;
        let mut a = (alpha * 255.0) as u32;
        if a > 0xff {
            a = 0xff;
        }
        self.symbol_color = (a << 24 | 0xffffff) as i32;
    }

    /// `SetProgress` (GAME 0x47a340, `g_indicators.h:503-506`).
    pub fn set_progress(&mut self, value: f32) {
        self.progress = value;
    }

    /// `GetLanguage` (GAME 0x5f70d0, `g_indicators.cpp:249-252`): the two
    /// primary-language letters with the first in the low byte. Staged via
    /// `set_language_from_table`; 0 selects the non-localized menu fallback.
    pub fn get_language(&self) -> u32 {
        self.language
    }

    pub fn set_language_from_table(&mut self, letters: [u8; 4]) {
        self.language = u32::from_le_bytes(letters);
    }

    /// `TimerSetTime` (GAME 0x5f7500, `g_indicators.cpp:405-413`): stores the
    /// time and invalidates the hands (`-1`, which no time has) so they are
    /// computed again by the deferred draw.
    pub fn timer_set_time(&mut self, hour: u32, minute: u32, second: u32) {
        self.timer_hour = hour;
        self.timer_minute = minute;
        self.timer_second = second;
        self.timer_minutes_value = -1.0;
        self.timer_hours_value = -1.0;
        self.timer_seconds_value = -1.0;
        self.timer_hands_invalid = true;
    }

    /// `TimerSetInterval` (GAME 0x5f7540, `g_indicators.cpp:417-427`):
    /// `interval` seconds from the current clock; the minute hand wraps past
    /// a whole turn. Integer division order matches the native body.
    pub fn timer_set_interval(&mut self, interval: u32) {
        self.timer_interval_ms = interval.wrapping_mul(1000);
        self.timer_interval_minute =
            (self.timer_minute.wrapping_add(interval / 60)) as f32 * (1.0 / 60.0);
        if self.timer_interval_minute > 1.0 {
            self.timer_interval_minute -= 1.0;
        }
        self.timer_interval_second =
            (self.timer_second.wrapping_add(interval % 60)) as f32 * (1.0 / 60.0);
        self.timer_minutes_value = -1.0;
        self.timer_hours_value = -1.0;
        self.timer_seconds_value = -1.0;
        self.timer_hands_invalid = true;
    }

    /// `TimerGetInterval` (GAME 0x5f7620, `g_indicators.cpp:430-433`).
    pub fn timer_get_interval(&self) -> u32 {
        self.timer_interval_ms / 1000
    }

    /// `TimerGetTime` (GAME RVA 0x1f75f0, VA 0x5f75f0; reference mafia-re
    /// pin fe7e746 `game/ui/g_indicators.cpp:429-435`, cited only): writes the
    /// stored hour, minute and second into the three out-words, in that order.
    /// The caller stages the words; no device or text owner is involved.
    pub fn timer_get_time(&self, hour: &mut u32, minute: &mut u32, second: &mut u32) {
        *hour = self.timer_hour;
        *minute = self.timer_minute;
        *second = self.timer_second;
    }

    /// `G_IndicatorsClass::_PridejWingPodklad` (GAME RVA `0x1f7990`, VA
    /// `0x5f7990`; mafia-re `g_indicators.cpp:520-557`): appends the 4-vertex
    /// background quad for player (`index = 0`) or wingman (`index = 1..=4`)
    /// row with portrait `name` from `1int.tga`, advancing `*count` by 2
    /// triangles. Returns `false` if `verts` lacks space.
    pub fn pridej_wing_podklad(
        &self,
        verts: &mut [TlVertex],
        count: &mut u32,
        index: u32,
        name: u32,
    ) -> bool {
        let Some(base) = (*count as usize).checked_mul(2) else {
            return false;
        };
        let Some(end) = base.checked_add(4) else {
            return false;
        };
        if end > verts.len() {
            return false;
        }
        let row = name.wrapping_mul(23) as f32;
        let x = self.screen_scale[0] * 7.0 + self.screen_edges[0][0];
        let y = 568u32.wrapping_sub(index.wrapping_mul(26)) as f32 * self.screen_scale[1];
        let sx = self.screen_scale[0] * 51.0;
        let sy = self.screen_scale[1] * 23.0;
        let v0 = (row + 73.0) / 256.0;
        let v1 = (row + 96.0) / 256.0;
        let u1 = 204.0 / 256.0;
        verts[base] = TlVertex::colored_point(x, y, 0xffff_ffff, 0.0, v0);
        verts[base + 1] = TlVertex::colored_point(x + sx, y, 0xffff_ffff, u1, v0);
        verts[base + 2] = TlVertex::colored_point(x, y + sy, 0xffff_ffff, 0.0, v1);
        verts[base + 3] = TlVertex::colored_point(x + sx, y + sy, 0xffff_ffff, u1, v1);
        *count = count.wrapping_add(2);
        true
    }

    /// `G_IndicatorsClass::_PridejAmmoPodklad` (GAME RVA `0x1f7ad0`, VA
    /// `0x5f7ad0`; mafia-re `g_indicators.cpp:560-596`): appends the 4-vertex
    /// ammo background quad from `1int.tga` and advances `*count` by 2.
    pub fn pridej_ammo_podklad(&self, verts: &mut [TlVertex], count: &mut u32) -> bool {
        let Some(base) = (*count as usize).checked_mul(2) else {
            return false;
        };
        let Some(end) = base.checked_add(4) else {
            return false;
        };
        if end > verts.len() {
            return false;
        }
        let x = self.screen_scale[0] * 62.0 + self.screen_edges[0][0];
        let y = self.screen_scale[1] * 568.0;
        let sx = self.screen_scale[0] * 65.0;
        let sy = self.screen_scale[1] * 23.0;
        let u1 = 252.0 / 256.0;
        let v0 = 1.0 / 256.0;
        let v1 = 24.0 / 256.0;
        verts[base] = TlVertex::colored_point(x, y, 0xffff_ffff, 0.0, v0);
        verts[base + 1] = TlVertex::colored_point(x + sx, y, 0xffff_ffff, u1, v0);
        verts[base + 2] = TlVertex::colored_point(x, y + sy, 0xffff_ffff, 0.0, v1);
        verts[base + 3] = TlVertex::colored_point(x + sx, y + sy, 0xffff_ffff, u1, v1);
        *count = count.wrapping_add(2);
        true
    }

    /// `G_IndicatorsClass::_PridejWingLives` (GAME RVA `0x1f7bc0`, VA
    /// `0x5f7bc0`; mafia-re `g_indicators.cpp:601-713`): writes 1 to 3 right-to-left
    /// health digit quads from `1numbers.tga` at row `index`, kerning `0.5 * sx`
    /// after digit `'1'` and `0.9 * sx` otherwise. Advances `*count` by 2 per digit.
    pub fn pridej_wing_lives(
        &self,
        verts: &mut [TlVertex],
        count: &mut u32,
        index: u32,
        lives: u32,
    ) -> bool {
        let mut x = self.screen_scale[0] * 42.0 + self.screen_edges[0][0];
        let y = 572u32.wrapping_sub(index.wrapping_mul(26)) as f32 * self.screen_scale[1];
        let sx = self.screen_scale[0] * 11.0;
        let sy = self.screen_scale[1] * 16.0;
        let v1 = 254.0 / 256.0;

        let mut push_digit = |digit: u32, x_pos: f32, cnt: &mut u32| -> bool {
            let Some(base) = (*cnt as usize).checked_mul(2) else {
                return false;
            };
            let Some(end) = base.checked_add(4) else {
                return false;
            };
            if end > verts.len() {
                return false;
            }
            let u = digit.wrapping_mul(11) as f32;
            let u0 = u / 128.0;
            let u1 = (u + 11.0) / 128.0;
            verts[base] = TlVertex::colored_point(x_pos, y, 0xffff_ffff, u0, 0.0);
            verts[base + 1] = TlVertex::colored_point(x_pos + sx, y, 0xffff_ffff, u1, 0.0);
            verts[base + 2] = TlVertex::colored_point(x_pos, y + sy, 0xffff_ffff, u0, v1);
            verts[base + 3] = TlVertex::colored_point(x_pos + sx, y + sy, 0xffff_ffff, u1, v1);
            *cnt = cnt.wrapping_add(2);
            true
        };

        let d0 = lives % 10;
        if !push_digit(d0, x, count) {
            return false;
        }
        x -= if d0 == 1 { sx * 0.5 } else { sx * 0.9 };
        if lives < 10 {
            return true;
        }

        let d1 = (lives / 10) % 10;
        if !push_digit(d1, x, count) {
            return false;
        }
        x -= if d1 == 1 { sx * 0.5 } else { sx * 0.9 };
        if lives < 100 {
            return true;
        }

        let d2 = lives / 100;
        push_digit(d2, x, count)
    }

    /// `G_IndicatorsClass::_PridejAmmo` (GAME RVA `0x1f7f90`, VA `0x5f7f90`;
    /// mafia-re `g_indicators.cpp:718-975`): writes `<ammo>/<spare>` right-to-left
    /// as quads from `1numbers.tga` (1..3 spare digits, slash, 1..3 ammo digits),
    /// kerning `0.45 * sx` after `'1'` and `0.8 * sx` otherwise.
    pub fn pridej_ammo(
        &self,
        verts: &mut [TlVertex],
        count: &mut u32,
        ammo: u32,
        spare: u32,
    ) -> bool {
        let mut x = self.screen_scale[0] * 112.0 + self.screen_edges[0][0];
        let y = self.screen_scale[1] * 571.0;
        let sx = self.screen_scale[0] * 11.0;
        let sy = self.screen_scale[1] * 16.0;
        let v1 = 254.0 / 256.0;

        let mut push_quad = |x_pos: f32, u0: f32, u1: f32, cnt: &mut u32| -> bool {
            let Some(base) = (*cnt as usize).checked_mul(2) else {
                return false;
            };
            let Some(end) = base.checked_add(4) else {
                return false;
            };
            if end > verts.len() {
                return false;
            }
            verts[base] = TlVertex::colored_point(x_pos, y, 0xffff_ffff, u0, 0.0);
            verts[base + 1] = TlVertex::colored_point(x_pos + sx, y, 0xffff_ffff, u1, 0.0);
            verts[base + 2] = TlVertex::colored_point(x_pos, y + sy, 0xffff_ffff, u0, v1);
            verts[base + 3] = TlVertex::colored_point(x_pos + sx, y + sy, 0xffff_ffff, u1, v1);
            *cnt = cnt.wrapping_add(2);
            true
        };

        let s0 = spare % 10;
        let u = s0.wrapping_mul(11) as f32;
        if !push_quad(x, u / 128.0, (u + 11.0) / 128.0, count) {
            return false;
        }
        x -= if s0 == 1 { sx * 0.45 } else { sx * 0.8 };
        if spare >= 10 {
            let s1 = (spare / 10) % 10;
            let u = s1.wrapping_mul(11) as f32;
            if !push_quad(x, u / 128.0, (u + 11.0) / 128.0, count) {
                return false;
            }
            x -= if s1 == 1 { sx * 0.45 } else { sx * 0.8 };
            if spare >= 100 {
                let s2 = (spare / 100) % 10;
                let u = s2.wrapping_mul(11) as f32;
                if !push_quad(x, u / 128.0, (u + 11.0) / 128.0, count) {
                    return false;
                }
                x -= if s2 == 1 { sx * 0.45 } else { sx * 0.8 };
            }
        }
        // Slash glyph (`u: 220/256 .. 242/256`).
        if !push_quad(x, 220.0 / 256.0, 242.0 / 256.0, count) {
            return false;
        }
        x -= sx * 0.8;

        let a0 = ammo % 10;
        let u = a0.wrapping_mul(11) as f32;
        if !push_quad(x, u / 128.0, (u + 11.0) / 128.0, count) {
            return false;
        }
        x -= if a0 == 1 { sx * 0.45 } else { sx * 0.8 };
        if ammo < 10 {
            return true;
        }
        let a1 = (ammo / 10) % 10;
        let u = a1.wrapping_mul(11) as f32;
        if !push_quad(x, u / 128.0, (u + 11.0) / 128.0, count) {
            return false;
        }
        x -= if a1 == 1 { sx * 0.45 } else { sx * 0.8 };
        if ammo < 100 {
            return true;
        }
        let a2 = ammo / 100;
        let u = a2.wrapping_mul(11) as f32;
        push_quad(x, u / 128.0, (u + 11.0) / 128.0, count)
    }

    /// `TachometrSetGear` (GAME 0x5f8690, `g_indicators.cpp:951-955`): the
    /// gear's column is 11 texels apart; the flag picks the manual/automatic
    /// icon half (`C_Vehicle::auto_gearing`, `CTRL_GEARING`).
    pub fn tachometr_set_gear(&mut self, gear: i32, gearing_mode: bool) {
        self.gear_column = gear as f32 * 11.0;
        self.gearing_mode = gearing_mode;
    }

    /// `TachometrSetValues` (GAME 0x5f86b0, `g_indicators.cpp:964-1023`):
    /// speed arrives in m/s and shows in km/h; needles recompute only while
    /// their value changes. Also updates `_VtxTachometrRafiky` and the five
    /// rolling odometer digit quads in `_VtxTachometrCiselnik[12..42]`.
    pub fn tachometr_set_values(&mut self, speed_mps: f32, revs: f32, fuel: f32, odometer_m: f32) {
        let speed = speed_mps * 3.6;
        if speed != self.tach_speed_value {
            self.tach_speed_value = speed;
            self.tach_speed_corners = compute_needle_corners(
                &TACHOMETER_DEF_SPEED,
                speed,
                self.tachometer_pos,
                self.hud_scale,
            );
            let verts = fill_needle_vertices(&self.tach_speed_corners, TACHOMETER_DEF_SPEED.color);
            self.tachometr_rafiky_verts[0..6].copy_from_slice(&verts);
        }
        if revs != self.tach_revs_value {
            self.tach_revs_value = revs;
            self.tach_revs_corners =
                compute_needle_corners(&TACHOMETER_DEF_REVS, revs, self.revs_pos, self.hud_scale);
            let verts = fill_needle_vertices(&self.tach_revs_corners, TACHOMETER_DEF_REVS.color);
            self.tachometr_rafiky_verts[6..12].copy_from_slice(&verts);
        }
        if fuel != self.tach_fuel_value {
            self.tach_fuel_value = fuel;
            self.tach_fuel_corners = compute_needle_corners(
                &TACHOMETER_DEF_FUEL,
                fuel,
                self.tachometer_pos,
                self.hud_scale,
            );
            let verts = fill_needle_vertices(&self.tach_fuel_corners, TACHOMETER_DEF_FUEL.color);
            self.tachometr_rafiky_verts[12..18].copy_from_slice(&verts);
        }
        let mut n: u32 = if !odometer_m.is_finite() {
            0
        } else if odometer_m < 0.0 {
            (odometer_m * 0.1 + 999_999.0).max(0.0) as u32
        } else {
            (odometer_m * 0.1) as u32
        };
        let mut roll = (n % 10) as f32;
        n /= 10;
        for i in 0..5 {
            let d = n % 10;
            n /= 10;
            let digit = d as f32;
            let u = 130.0 - (digit * 13.0 + roll * 1.3);
            let u1 = (u + 125.0 - 1.0) / 256.0;
            let u0 = (u + 113.0) / 256.0;
            let base = 12 + i * 6;
            let v = &mut self.tachometr_ciselnik_verts[base..base + 6];
            v[0].u = u1;
            v[0].v = 243.0 / 256.0;
            v[0].color = 0x70ff_ffff;
            v[1].u = u1;
            v[1].v = 255.0 / 256.0;
            v[1].color = 0x70ff_ffff;
            v[2].u = u0;
            v[2].v = 243.0 / 256.0;
            v[2].color = 0x70ff_ffff;
            v[3].u = u0;
            v[3].v = 255.0 / 256.0;
            v[3].color = 0x70ff_ffff;
            v[4].u = u0;
            v[4].v = 243.0 / 256.0;
            v[4].color = 0x70ff_ffff;
            v[5].u = u1;
            v[5].v = 255.0 / 256.0;
            v[5].color = 0x70ff_ffff;
            if digit < 9.0 {
                roll = 0.0;
            }
        }
        self.fuel_low = false;
        if fuel < 0.02 {
            self.fuel_low = true;
            if revs < 0.01 {
                self.fuel_light_phase = 0.0;
            }
        }
    }

    /// `PlayerSetLives` (GAME 0x5f88e0, `g_indicators.cpp:1026-1031`):
    /// `"%d"` formats the stored word as signed, matching the native call.
    pub fn player_set_lives(&mut self, lives: u32) {
        self.lives = lives;
        self.lives_text = format!("{}", lives as i32);
    }

    /// `PlayerSetAmmo` (GAME 0x5f8910, `g_indicators.cpp:1034-1040`).
    pub fn player_set_ammo(&mut self, ammo: u32, spare: u32) {
        self.ammo = ammo;
        self.ammo_spare = spare;
        self.ammo_text = format!("{}/{}", ammo as i32, spare as i32);
    }

    /// `PlayerSetAccuracy` (GAME 0x5f8940, `g_indicators.cpp:1043-1046`).
    pub fn player_set_accuracy(&mut self, accuracy: f32) {
        self.accuracy = accuracy;
    }

    /// `PlayerSetWingmanName` (GAME 0x5f8950, `g_indicators.cpp:1049-1053`):
    /// wingman above `MAX_WINGMEN - 1` is ignored, the name masked with 7.
    pub fn player_set_wingman_name(&mut self, wingman: u32, name: u32) {
        if (wingman as usize) < MAX_WINGMEN {
            self.wingman_names[wingman as usize] = name & 7;
        }
    }

    /// `PlayerSetWingmanLives` (GAME 0x5f8970, `g_indicators.cpp:1056-1060`).
    pub fn player_set_wingman_lives(&mut self, wingman: u32, lives: u32) {
        if (wingman as usize) < MAX_WINGMEN {
            self.wingman_lives[wingman as usize] = lives;
        }
    }

    /// `C_game::Init` player-HUD step (`game/mission/game.cpp:937-947`,
    /// `C_game::Init` PC 0x5a0810): flags set to exactly `INDF_PLAYER`, lives
    /// from the clamped energy fraction, accuracy reset. The energy
    /// clamp-against-max lives with the human owner; the caller stages the
    /// already-clamped-above fraction, `None` when there is no player. The
    /// `(int)` truncation is exact for finite in-range values (see the module
    /// float note); `UpdateControls`/racing/garage work stays deferred.
    pub fn apply_player_hud(&mut self, energy_fraction: Option<f32>) {
        self.set_flags(INDF_PLAYER);
        match energy_fraction {
            Some(fraction) => {
                let clamped = if fraction > 1.0 { 1.0 } else { fraction };
                self.player_set_lives((clamped * 100.0) as i32 as u32);
            }
            None => self.player_set_lives(100),
        }
        self.player_set_accuracy(1.0);
    }

    /// `SubtitlesClear` (GAME 0x5f8990, `g_indicators.cpp:1063-1066`).
    pub fn clear_subtitles(&mut self) {
        self.subtitles.clear();
    }

    /// `G_IndicatorsClass::SubtitlesAdd` (GAME RVA `0x1f89e0`, VA `0x5f89e0`;
    /// mafia-re `g_indicators.cpp:1099-1133`): looks up `GetTextOrNULL(id)`,
    /// ignores missing or `< 2`-byte texts, optionally clears previous lines,
    /// computes `time` (`len * 40 + 2000` if `0`, clamped to `>= 2000`), wraps
    /// lines at `hud_size.x * 0.9` with font 0 at `(screen_sy / 600.0) * 22.0`,
    /// appends them to `subtitles`, and sets `INDF_SUBTITLES`.
    pub fn subtitles_add(
        &mut self,
        id: u32,
        time: u32,
        clear: bool,
        text_db: &crate::text_database::TextDatabase,
        font0: Option<MenuFont<'_>>,
    ) {
        let scale = self.screen_size[1] / 600.0;
        let Some(full_text) = text_db.get_text_or_null(id) else {
            return;
        };
        let bytes = full_text.as_bytes();
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        if len < 2 {
            return;
        }
        if clear {
            self.subtitles.clear();
        }
        let duration = if time == 0 {
            (len as u32).saturating_mul(40).saturating_add(2000)
        } else if time < 2000 {
            2000
        } else {
            time
        };
        let alpha = if duration != 0 {
            duration
        } else {
            SUBTITLE_FOREVER
        };
        let size = scale * 22.0;
        let max_width = self.hud_size[0] * 0.9;
        let font = font0.or_else(|| {
            self.fonts[0].as_ref().map(|metrics| MenuFont {
                index: 0,
                metrics,
                translation: &self.font_trans_tables[0],
            })
        });
        let mut lines_added = 0usize;
        let mut start = 0usize;
        loop {
            if lines_added >= MAX_SUBTITLE_LINES {
                break;
            }
            let tail = &bytes[start..len];
            let end = find_line_break(font, tail, max_width, size);
            if end < tail.len() && tail[end] != 0 {
                self.subtitles.push(MissionHelpLine {
                    text: String::from_utf8_lossy(&tail[..end]).into_owned(),
                    hidden: 0,
                    alpha,
                });
                lines_added += 1;
                start += end + 1;
            } else {
                self.subtitles.push(MissionHelpLine {
                    text: String::from_utf8_lossy(tail).into_owned(),
                    hidden: 0,
                    alpha,
                });
                break;
            }
        }
        self.show_flags |= INDF_SUBTITLES;
    }

    /// `G_IndicatorsClass::SubtitlesAddCutscene` (GAME RVA `0x1f8d30`, VA
    /// `0x5f8d30`; mafia-re `g_indicators.cpp:1138-1166`): clears `subtitles`
    /// when `item.text_id == 0`, otherwise looks up `GetText(item.text_id)`,
    /// wraps at `hud_size.x * 0.9` with font 0 at `(screen_sy / 600.0) * 22.0`,
    /// stores `duration` (or `SUBTITLE_FOREVER` when `0`), and sets `INDF_SUBTITLES`.
    pub fn subtitles_add_cutscene(
        &mut self,
        item: &CutsceneSubtitle,
        text_db: &crate::text_database::TextDatabase,
        font0: Option<MenuFont<'_>>,
    ) {
        if item.text_id == 0 {
            self.subtitles.clear();
            return;
        }
        let scale = self.screen_size[1] / 600.0;
        let full_text = text_db.get_text(item.text_id);
        let bytes = full_text.as_bytes();
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let alpha = if item.duration != 0 {
            item.duration
        } else {
            SUBTITLE_FOREVER
        };
        let size = scale * 22.0;
        let max_width = self.hud_size[0] * 0.9;
        let font = font0.or_else(|| {
            self.fonts[0].as_ref().map(|metrics| MenuFont {
                index: 0,
                metrics,
                translation: &self.font_trans_tables[0],
            })
        });
        let mut lines_added = 0usize;
        let mut start = 0usize;
        loop {
            if lines_added >= MAX_SUBTITLE_LINES {
                break;
            }
            let tail = &bytes[start..len];
            let end = find_line_break(font, tail, max_width, size);
            if end < tail.len() && tail[end] != 0 {
                self.subtitles.push(MissionHelpLine {
                    text: String::from_utf8_lossy(&tail[..end]).into_owned(),
                    hidden: 0,
                    alpha,
                });
                lines_added += 1;
                start += end + 1;
            } else {
                self.subtitles.push(MissionHelpLine {
                    text: String::from_utf8_lossy(tail).into_owned(),
                    hidden: 0,
                    alpha,
                });
                break;
            }
        }
        self.show_flags |= INDF_SUBTITLES;
    }

    /// `G_IndicatorsClass::IntroSubtitlesAddIntern` (GAME RVA `0x1f9040`, VA
    /// `0x5f9040`; mafia-re `g_indicators.cpp:1173-1244`): parses an intro
    /// subtitle header `<delay>,<duration>,<x%>,<y%>,<align>~line1~^line2...`
    /// and appends each `~`-delimited line (`^` prefix -> 40px, else 27px)
    /// aligned by `'L'`/`'C'`/`'R'` with `alpha_out = time / 1000.0` and
    /// `alpha_in = (duration - time) / 1000.0`.
    pub fn intro_subtitles_add_intern(
        &mut self,
        id: u32,
        time: f32,
        text_db: &crate::text_database::TextDatabase,
        font0: Option<MenuFont<'_>>,
    ) {
        let Some(text) = text_db.get_text_or_null(id) else {
            return;
        };
        let bytes = text.as_bytes();
        let nul_end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let bytes = &bytes[..nul_end];
        let Some(first_tilde) = bytes.iter().position(|&b| b == b'~') else {
            return;
        };
        let mut px: u32 = 0;
        let mut py: u32 = 0;
        let mut align: u8 = 0;
        let mut duration: f32 = 0.0;
        let header = &bytes[..first_tilde];
        if let Some(c1) = header.iter().position(|&b| b == b',') {
            let after1 = &header[c1 + 1..];
            duration = c_atoi(&String::from_utf8_lossy(after1)) as f32;
            if let Some(c2) = after1.iter().position(|&b| b == b',') {
                let after2 = &after1[c2 + 1..];
                px = c_atoi(&String::from_utf8_lossy(after2)) as u32;
                if let Some(c3) = after2.iter().position(|&b| b == b',') {
                    let after3 = &after2[c3 + 1..];
                    py = c_atoi(&String::from_utf8_lossy(after3)) as u32;
                    if let Some(c4) = after3.iter().position(|&b| b == b',') {
                        if let Some(&align_byte) = after3.get(c4 + 1) {
                            align = align_byte;
                        }
                    }
                }
            }
        }
        let safe_time = if time.is_finite() { time } else { 0.0 };
        if duration < safe_time {
            duration = (f64::from(safe_time) + 0.01) as f32;
        }
        let x = (px as f32 / 100.0) * 800.0;
        let mut y = (py as f32 / 100.0) * 600.0;
        let font = font0.or_else(|| {
            self.fonts[0].as_ref().map(|metrics| MenuFont {
                index: 0,
                metrics,
                translation: &self.font_trans_tables[0],
            })
        });
        let mut pos = Some(first_tilde);
        let mut lines_added = 0usize;
        while let Some(tilde_pos) = pos {
            if lines_added >= MAX_SUBTITLE_LINES {
                break;
            }
            let mut line_start = tilde_pos + 1;
            let next_tilde = bytes[line_start..]
                .iter()
                .position(|&b| b == b'~')
                .map(|rel| line_start + rel);
            let line_end = next_tilde.unwrap_or(bytes.len());
            let size = if line_start < line_end && bytes[line_start] == b'^' {
                line_start += 1;
                40.0_f32
            } else {
                27.0_f32
            };
            let segment = &bytes[line_start..line_end];
            let measured = measure_font_text_width(font, segment, size, None);
            let sx = match align {
                b'R' | b'r' => x - measured,
                b'C' | b'c' => x - measured * 0.5,
                _ => x,
            };
            self.intro_subtitles.push(IntroSubtitle {
                x: sx,
                y,
                size,
                text: String::from_utf8_lossy(segment).into_owned(),
                alpha_out: safe_time / 1000.0,
                alpha_in: (duration - safe_time) / 1000.0,
            });
            y += size;
            pos = next_tilde;
            lines_added += 1;
        }
    }

    /// `IntroSubtitlesClear` (GAME 0x5f9940, `g_indicators.cpp:1285-1289`).
    pub fn clear_intro_subtitle_slots(&mut self) {
        self.intro_subtitles.clear();
        self.intro_subtitles_waiting.clear();
    }

    /// `IntroSubtitlesAdd` (GAME RVA 0x1f9480, VA 0x5f9480; mafia-re
    /// `game/ui/g_indicators.cpp:1249-1262`): queues each text database entry
    /// in `first..=last` that exists (`GetTextOrNULL`) into
    /// `intro_subtitles_waiting` with its leading decimal delay (`atoi(text)`).
    pub fn intro_subtitles_add(
        &mut self,
        first: u32,
        last: u32,
        text_db: &crate::text_database::TextDatabase,
    ) {
        for id in first..=last {
            if let Some(text) = text_db.get_text_or_null(id) {
                self.intro_subtitles_waiting.push(IntroSubtitleWaiting {
                    id,
                    time: c_atoi(text) as u32,
                });
            }
        }
    }

    /// `IntroSubtitlesAddSimple` (GAME RVA 0x1f9690, VA 0x5f9690; mafia-re
    /// `game/ui/g_indicators.cpp:1267-1282`): appends a centered 25px intro
    /// subtitle shown immediately for 4 seconds (`alpha_out = 0.0`,
    /// `alpha_in = 4.0`) when `id` exists in `textDatabase`.
    pub fn intro_subtitles_add_simple(
        &mut self,
        id: u32,
        text_db: &crate::text_database::TextDatabase,
        font0: Option<crate::menu_text_drawing::MenuFont<'_>>,
    ) {
        if let Some(text) = text_db.get_text_or_null(id) {
            let size = 25.0_f32;
            let text_width = measure_font_text_width(font0, text.as_bytes(), size, None);
            self.intro_subtitles.push(IntroSubtitle {
                x: 400.0 - text_width * 0.5,
                y: 300.0 - size * 0.5,
                size,
                text: text.to_string(),
                alpha_in: 4.0,
                alpha_out: 0.0,
            });
        }
    }

    /// `MissionHelpClear` (GAME RVA 0x1f99b0, VA 0x5f99b0; mafia-re
    /// `game/ui/g_indicators.cpp:1292-1295`): empties `mission_help`.
    pub fn mission_help_clear(&mut self) {
        self.mission_help.clear();
    }

    /// `MissionHelpAdd` (GAME RVA 0x1f9a00, VA 0x5f9a00; mafia-re
    /// `game/ui/g_indicators.cpp:1300-1325`): looks up `textDatabase.GetText(id)`,
    /// computes `time = strlen(text) * 40 + 2500`, wraps into lines at
    /// `hud_size.x * 0.9` using font 0 at `(screen_sy / 600.0) * 22.0`, pushes
    /// each `MissionHelpLine` with `hidden = 0` and `alpha = time`, sets
    /// `INDF_MISSION_HELP`, and returns `time`.
    pub fn mission_help_add(
        &mut self,
        id: u32,
        text_db: &crate::text_database::TextDatabase,
        font0: Option<crate::menu_text_drawing::MenuFont<'_>>,
    ) -> u32 {
        let scale = self.screen_size[1] / 600.0;
        let full_text = text_db.get_text(id);
        let time = (full_text.len() as u32).wrapping_mul(40).wrapping_add(2500);
        let size = scale * 22.0;
        let max_width = self.hud_size[0] * 0.9;
        let bytes = full_text.as_bytes();
        let mut start = 0usize;
        loop {
            let tail = &bytes[start..];
            let end = find_line_break(font0, tail, max_width, size);
            if end < tail.len() && tail[end] != 0 {
                self.mission_help.push(MissionHelpLine {
                    text: String::from_utf8_lossy(&tail[..end]).into_owned(),
                    hidden: 0,
                    alpha: time,
                });
                start += end + 1;
            } else {
                let tail_end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
                self.mission_help.push(MissionHelpLine {
                    text: String::from_utf8_lossy(&tail[..tail_end]).into_owned(),
                    hidden: 0,
                    alpha: time,
                });
                break;
            }
        }
        self.show_flags |= INDF_MISSION_HELP;
        time
    }

    /// `MissionHelpSetTime` (GAME RVA 0x1f9ce0, VA 0x5f9ce0; mafia-re
    /// `game/ui/g_indicators.cpp:1328-1332`): sets `alpha = time` on every
    /// currently staged `mission_help` line.
    pub fn mission_help_set_time(&mut self, time: u32) {
        for line in &mut self.mission_help {
            line.alpha = time;
        }
    }

    /// `MapEnable` (GAME 0x5f9d10, `g_indicators.cpp:1335-1339`): the
    /// `textDatabase.GetText(0x5f)` refresh stays with the text owner.
    pub fn map_enable(&mut self, enable: bool) {
        self.map_enabled = enable;
    }

    /// `ThiefIndicatorSetValue` (GAME RVA 0x1fa030, VA 0x5fa030; mafia-re
    /// `game/ui/g_indicators.cpp:1452-1455`): stores `thief_indicator` (+0x4458).
    pub fn thief_indicator_set_value(&mut self, value: f32) {
        self.thief_indicator = value;
    }

    /// `RefullingIndicatorSetValue` (GAME RVA `0x1fa040`, VA `0x5fa040`;
    /// mafia-re `game/ui/g_indicators.cpp:1458-1461`): stores
    /// `refulling_indicator` (+0x445c).
    pub fn refulling_indicator_set_value(&mut self, value: f32) {
        self.refulling_indicator = value;
    }

    /// `AddBloodSplash` (GAME RVA 0x1f9e10, VA 0x5f9e10; mafia-re
    /// `game/ui/g_indicators.cpp:1382-1443`): when `blood_level >= 0.9` and
    /// `crew_quads < MAX_CREW_QUADS`, places a rotated 6-vertex quad of
    /// `2blood.bmp` centered at `(x, y)` (800x600 space scaled by
    /// `screen_scale`), sets its lifetime to 5.0 seconds, sets `INDF_CREW`,
    /// and increments `crew_quads`. Returns whether a splash was added.
    pub fn add_blood_splash(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        blood_level: f32,
        rand_sample: u16,
    ) -> bool {
        if blood_level < 0.9 {
            return false;
        }
        if (self.crew_quads as usize) >= MAX_CREW_QUADS {
            return false;
        }
        let mut cx = x * self.screen_scale[0];
        let mut cy = y * self.screen_scale[1];
        let scaled_size = size * self.screen_scale[0];
        let angle = (rand_sample as f32) * (2.0 * core::f32::consts::PI / 32767.0);
        let slot = self.crew_quads as usize;
        self.crew_times[slot] = 5.0;
        let (sin_a, cos_a) = angle.sin_cos();
        let bx = sin_a * scaled_size;
        let by = cos_a * scaled_size;
        let ax = cos_a * scaled_size;
        let ay = -sin_a * scaled_size;
        cx -= (ax + bx) * 0.5;
        cy -= (ay + by) * 0.5;
        let v0 = TlVertex::colored_point(cx, cy, 0xffff_ffff, 0.0, 0.0);
        let v1 = TlVertex::colored_point(cx + ax, cy + ay, 0xffff_ffff, 1.0, 0.0);
        let v2 = TlVertex::colored_point(cx + bx, cy + by, 0xffff_ffff, 0.0, 1.0);
        let v3 = TlVertex::colored_point(cx + (ax + bx), cy + (ay + by), 0xffff_ffff, 1.0, 1.0);
        let base = slot * 6;
        self.crew_verts[base] = v0;
        self.crew_verts[base + 1] = v1;
        self.crew_verts[base + 2] = v2;
        self.crew_verts[base + 3] = v3;
        self.crew_verts[base + 4] = v2;
        self.crew_verts[base + 5] = v1;
        self.show_flags |= INDF_CREW;
        self.crew_quads += 1;
        true
    }

    /// `ConsoleClear` (GAME 0x5f9d40, `g_indicators.cpp:1343-1346`): only the
    /// count clears; retained ring entries stay.
    pub fn console_clear(&mut self) {
        self.console_count = 0;
    }

    /// `ConsoleAddTextByID` (GAME RVA 0x1f9de0, VA 0x5f9de0; mafia-re
    /// `game/ui/g_indicators.cpp:1371-1376`): looks up `GetTextOrNULL(id)` and
    /// forwards non-null text to `ConsoleAddText(text, color)`.
    pub fn console_add_text_by_id(
        &mut self,
        id: u32,
        color: u32,
        text_db: &crate::text_database::TextDatabase,
    ) {
        if let Some(text) = text_db.get_text_or_null(id) {
            self.console_add_text(Some(text.as_bytes()), color);
        }
    }

    /// `ConsoleAddText` (GAME RVA 0x1f9d50, VA 0x5f9d50; mafia-re
    /// `game/ui/g_indicators.cpp:1350-1368`): ignores `None`, inserts into the
    /// `CONSOLE_LINES`-slot ring (overwriting the oldest line and advancing
    /// `console_first` once full), masks `color & 0xffffff`, truncates to
    /// `CONSOLE_LINE_MAX_LEN` bytes (stopping at NUL), and sets `time = 5.0`.
    pub fn console_add_text(&mut self, text: Option<&[u8]>, color: u32) {
        let Some(text) = text else {
            return;
        };
        let line = if (self.console_count as usize) >= CONSOLE_LINES {
            let slot = (self.console_first as usize) % CONSOLE_LINES;
            self.console_first = (self.console_first + 1) % (CONSOLE_LINES as u32);
            slot
        } else {
            let slot = ((self.console_first + self.console_count) as usize) % CONSOLE_LINES;
            self.console_count += 1;
            slot
        };
        let nul_end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let capped = &text[..nul_end.min(CONSOLE_LINE_MAX_LEN)];
        self.console_lines[line] = ConsoleLine {
            text: String::from_utf8_lossy(capped).into_owned(),
            color: color & 0x00ff_ffff,
            time: 5.0,
        };
    }

    /// `CompassSetDestination` (GAME 0x5fa020, `g_indicators.cpp:1446-1449`):
    /// the `I3D_frame *` stays with the scene owner; only presence stages.
    pub fn set_compass_destination(&mut self, present: bool) {
        self.compass_destination_present = present;
    }

    /// `WideScreenSetRatio` (GAME 0x5fa050, `g_indicators.cpp:1467-1535`):
    /// stages the ratio and builds the two `_VtxWideScreen` letterbox quads
    /// (color `0xaf0000ff`).
    pub fn set_widescreen_ratio(&mut self, ratio: f32) {
        self.widescreen_ratio = ratio;
        let x = self.screen_edges[0][0];
        let width = self.screen_scale[0] * 801.0;
        let height = self.screen_scale[1] * 601.0;
        let pic_h = ratio * width;
        let top = (height - pic_h) * 0.5;
        let bottom = pic_h + top;
        let left = x - 2.0;
        let right = width + x + 3.0;
        let color = 0xaf00_00ff;
        self.widescreen_verts[0] = TlVertex::colored_point(left, -2.0, color, 0.0, 0.0);
        self.widescreen_verts[1] = TlVertex::colored_point(right, -2.0, color, 1.0, 0.0);
        self.widescreen_verts[2] = TlVertex::colored_point(left, top, color, 0.0, 1.0);
        self.widescreen_verts[3] = TlVertex::colored_point(right, top, color, 1.0, 1.0);
        self.widescreen_verts[4] = self.widescreen_verts[2];
        self.widescreen_verts[5] = self.widescreen_verts[1];
        self.widescreen_verts[6] = TlVertex::colored_point(left, bottom, color, 0.0, 0.0);
        self.widescreen_verts[7] = TlVertex::colored_point(right, bottom, color, 1.0, 0.0);
        self.widescreen_verts[8] = TlVertex::colored_point(left, height + 3.0, color, 0.0, 1.0);
        self.widescreen_verts[9] = TlVertex::colored_point(right, height + 3.0, color, 1.0, 1.0);
        self.widescreen_verts[10] = self.widescreen_verts[8];
        self.widescreen_verts[11] = self.widescreen_verts[7];
    }

    /// `WideScreenSetOn` (GAME RVA 0x1fa300, VA 0x5fa300; mafia-re
    /// `game/ui/g_indicators.cpp:1539-1557`): sets widescreen timing and target
    /// state, turns on `INDF_WIDESCREEN`, and for immediate `time == 0` either
    /// paints all 12 `_VtxWideScreen` vertices opaque black (`0xff000000`) when
    /// `on` is true or clears `INDF_WIDESCREEN` when `on` is false.
    pub fn widescreen_set_on(&mut self, on: bool, time: u32) {
        self.widescreen_length = time;
        self.widescreen_time = time;
        self.widescreen_on = on;
        self.widescreen_color = 0;
        self.show_flags |= INDF_WIDESCREEN;
        if self.widescreen_length == 0 {
            if on {
                self.widescreen_color = 0xff00_0000;
                for vert in &mut self.widescreen_verts {
                    vert.color = self.widescreen_color;
                }
            } else {
                self.show_flags &= !INDF_WIDESCREEN;
            }
        }
    }

    /// Widescreen animation step from `G_IndicatorsClass::Tick` (mafia-re
    /// `game/ui/g_indicators.cpp:4378-4404`; no RVA claimed).
    pub fn tick_widescreen(&mut self, time: u32) {
        if self.widescreen_time == 0 {
            return;
        }
        if self.widescreen_time > time {
            self.widescreen_time -= time;
            let mut share = if self.widescreen_length != 0 {
                self.widescreen_time as f32 / self.widescreen_length as f32
            } else {
                1.0
            };
            if self.widescreen_on {
                share = 1.0 - share;
            }
            self.widescreen_color =
                (self.widescreen_color & 0x00ff_ffff) | (((share * 255.0) as u32) << 24);
            for vert in &mut self.widescreen_verts {
                vert.color = self.widescreen_color;
            }
        } else {
            self.widescreen_time = 0;
            if self.widescreen_on {
                self.widescreen_color = (self.widescreen_color & 0x00ff_ffff) | 0xff00_0000;
                for vert in &mut self.widescreen_verts {
                    vert.color = self.widescreen_color;
                }
            } else {
                self.show_flags &= !INDF_WIDESCREEN;
            }
        }
    }

    /// `FadeInOutIsDark` (GAME 0x5fa400, `g_indicators.cpp:1225-1228`).
    pub fn fade_in_out_is_dark(&self) -> bool {
        self.is_shown(INDF_FADE)
    }

    /// `FadeInOut` (GAME RVA 0x1fa370, VA 0x5fa370; mafia-re c894500
    /// `game/ui/g_indicators.cpp:1561-1576`): start a fade towards dark
    /// (`fade_in`) or back to the scene over `time` ms in `color`, showing
    /// INDF_FADE. With no time a fade to dark is opaque at once and a fade
    /// back removes INDF_FADE at once. `tick_fade` advances it; its caller,
    /// the frame loop's `mafiaIndicators.Tick` (Main.cpp GameLoopSingle), is
    /// not composed yet, so a timed fade holds its start state until then.
    pub fn fade_in_out(&mut self, fade_in: bool, time: u32, color: u32) {
        self.fade_length = time;
        self.fade_time = time;
        self.fade_in = fade_in;
        self.fade_color = color;
        self.show_flags |= INDF_FADE;
        if self.fade_length == 0 {
            if fade_in {
                self.fade_color |= 0xff00_0000;
            } else {
                self.show_flags &= !INDF_FADE;
            }
        }
    }

    /// `FadeInOutGetState` (GAME RVA 0x1fa3e0, VA 0x5fa3e0; mafia-re
    /// c894500 `game/ui/g_indicators.cpp:1578-1584`): false while a fade is
    /// still running, else true.
    pub fn fade_in_out_get_state(&self) -> bool {
        !(self.fade_time != 0 && self.show_flags & INDF_FADE != 0)
    }

    /// The fade step of `G_IndicatorsClass::Tick` (mafia-re c894500
    /// `game/ui/g_indicators.cpp:4405-4426`; the rest of Tick is not ported,
    /// so no RVA is claimed): count the remaining time down and set the
    /// colour's alpha to the elapsed share (dark) or the remaining share
    /// (back to the scene). At the end a fade to dark stays opaque and a fade
    /// back removes INDF_FADE.
    pub fn tick_fade(&mut self, time: u32) {
        if self.show_flags & INDF_FADE == 0 {
            return;
        }
        if self.fade_time > time {
            self.fade_time -= time;
            let mut share = if self.fade_time != 0 && self.fade_length != 0 {
                self.fade_time as f32 / self.fade_length as f32
            } else {
                1.0
            };
            if self.fade_in {
                share = 1.0 - share;
            }
            self.fade_color = (self.fade_color & 0x00ff_ffff) | (((share * 255.0) as u32) << 24);
        } else {
            self.fade_time = 0;
            if self.fade_in {
                self.fade_color = (self.fade_color & 0x00ff_ffff) | 0xff00_0000;
            } else {
                self.show_flags &= !INDF_FADE;
            }
        }
    }

    /// The fade colour the full-screen quad is drawn in while INDF_FADE shows.
    pub fn fade_color(&self) -> u32 {
        self.fade_color
    }

    /// `SetOverlayFade` (GAME 0x5fa410, `g_indicators.cpp:1231-1235`).
    pub fn set_overlay_fade(&mut self, fade: f32, color: u32) {
        self.overlay_fade = fade;
        self.overlay_color = color;
    }

    /// `SetOverlayTexture` pure subset (GAME 0x5fa430,
    /// `g_indicators.cpp:1238-1251`): pointer-identity early-out (host
    /// compares staged bytes), release tracking, opaque flag. The
    /// `igraph->CreateITexture` load stays with the device owner. Cutscene
    /// `Close` passes `NULL` (`C_recorder.cpp:552`).
    pub fn set_overlay_texture(&mut self, name: Option<&[u8]>, opaque: bool, reload: bool) {
        let same = match (&self.overlay_name, name) {
            (None, None) => true,
            (Some(current), Some(next)) => current.as_slice() == next,
            _ => false,
        };
        if same && !reload {
            return;
        }
        self.overlay_texture_requested = false;
        self.overlay_name = name.map(|bytes| bytes.to_vec());
        self.overlay_opaque = opaque;
        if let Some(_staged) = &self.overlay_name {
            self.overlay_texture_requested = true;
        } else {
            self.overlay_opaque = false;
        }
    }

    /// `RadarClear` (GAME 0x5fa4a0, `g_indicators.cpp:1254-1258`). Road edges
    /// are untouched (native clears them only in `GameDone`).
    pub fn radar_clear(&mut self) {
        self.radar_cars.clear();
        self.radar_items.clear();
    }

    /// `RadarRemoveCar` (GAME 0x5fa720, mafia-re c894500
    /// game/ui/g_indicators.cpp:1648-1658):
    /// removes the first matching row.
    pub fn radar_remove_car(&mut self, car: crate::script_scheduler::ActorReferenceId) -> bool {
        if let Some(index) = self.radar_cars.iter().position(|row| row.car == car) {
            self.radar_cars.remove(index);
            return true;
        }
        false
    }

    /// `RadarAddCar` (GAME RVA 0x1fa510, VA 0x5fa510; mafia-re c894500
    /// game/ui/g_indicators.cpp:1628-1645): a NULL car does nothing; else
    /// the colour gets an opaque alpha (`color | 0xff000000`) and either
    /// recolours the first row already holding the car (its place kept) or
    /// is appended as a new row.
    pub fn radar_add_car(
        &mut self,
        car: Option<crate::script_scheduler::ActorReferenceId>,
        color: u32,
    ) {
        let Some(car) = car else {
            return;
        };
        let color = color | 0xff00_0000;
        if let Some(row) = self.radar_cars.iter_mut().find(|row| row.car == car) {
            row.color = color;
            return;
        }
        self.radar_cars.push(RadarCar { car, color });
    }

    /// `RadarAddObject` (GAME RVA 0x1fa780, VA 0x5fa780; mafia-re c894500
    /// `game/ui/g_indicators.cpp:1661-1678`; verified against `Game.exe`
    /// `0x5fa780..0x5fa820`): a NULL object does nothing; else the colour gets
    /// an opaque alpha (`color | 0xff00_0000`) and either recolours the first
    /// row already holding `object` (preserving its index) or appends a new
    /// row.
    pub fn radar_add_object(
        &mut self,
        object: Option<crate::game_collision::DynamicCollisionKey>,
        color: u32,
    ) {
        let Some(object) = object else {
            return;
        };
        let color = color | 0xff00_0000;
        if let Some(row) = self.radar_items.iter_mut().find(|row| row.object == object) {
            row.color = color;
            return;
        }
        self.radar_items.push(RadarItem { object, color });
    }

    /// `RadarRemoveObject` (GAME RVA 0x1fa990, VA 0x5fa990; mafia-re c894500
    /// `game/ui/g_indicators.cpp:1680-1691`; verified against `Game.exe`
    /// `0x5fa990..0x5fa9e4`): removes the first matching row (preserving the
    /// order of remaining entries, matching `std::vector::erase`). Returns
    /// whether a row was removed.
    pub fn radar_remove_object(
        &mut self,
        object: crate::game_collision::DynamicCollisionKey,
    ) -> bool {
        if let Some(index) = self.radar_items.iter().position(|row| row.object == object) {
            self.radar_items.remove(index);
            return true;
        }
        false
    }

    /// `RadarSetPlayerCar` (GAME RVA 0x1fa500, VA 0x5fa500; mafia-re
    /// c894500 game/ui/g_indicators.cpp:1622-1625, scoring 100%): the car
    /// pointer, NULL included, stored as is in `radar_player_car` (+0x44a8;
    /// `mov [ecx+0x44a8], eax; ret 4` on the Game.exe body). No composed
    /// caller reaches it yet.
    pub fn radar_set_player_car(&mut self, car: Option<crate::script_scheduler::ActorReferenceId>) {
        self.radar_player_car = car;
    }

    /// Stages one radar road edge for the future web owner
    /// (`RadarSetLeftEdge` GAME 0x5fa9f0 / `RadarSetRightEdge` GAME 0x5fabf0,
    /// `g_indicators.cpp:1283/1329`). Native keeps `edge->size() + 1` points
    /// and drops edges below two nodes; capped at `MAX_RADAR_EDGE_NODES` for
    /// anti-OOM safety.
    pub fn stage_radar_edge(&mut self, side: RadarEdgeSide, mut points: Vec<[f32; 3]>) {
        if points.len() > MAX_RADAR_EDGE_NODES {
            points.truncate(MAX_RADAR_EDGE_NODES);
        }
        let kept = if points.len() >= 2 {
            points
        } else {
            Vec::new()
        };
        match side {
            RadarEdgeSide::Left => self.radar_left_edge = kept,
            RadarEdgeSide::Right => self.radar_right_edge = kept,
        }
    }

    /// `RaceSetStartFlag` (GAME 0x5fadf0, `g_indicators.cpp:1376-1402`).
    /// `RACE_START_DONE`/`RACE_START_NONE` hide the lights; other values
    /// rotate the flag history.
    pub fn race_set_start_flag(&mut self, flag: u32) {
        match flag {
            0 => {
                self.show_flags |= INDF_RACE_START;
                self.race_start_flag_last = 0xff;
                self.race_start_flag = 0;
                self.race_start_last_time = 1.0;
                self.race_start_time = 1.0;
            }
            RACE_START_DONE | RACE_START_NONE => {
                self.show_flags &= !INDF_RACE_START;
                self.race_start_flag_last = 0xff;
                self.race_start_last_time = 1.0;
                self.race_start_flag = 0xff;
                self.race_start_time = 1.0;
            }
            _ => {
                self.show_flags |= INDF_RACE_START;
                self.race_start_flag_last = self.race_start_flag;
                self.race_start_last_time = self.race_start_time;
                self.race_start_flag = flag;
                self.race_start_time = 1.0;
            }
        }
    }

    /// `G_IndicatorsClass::RaceSetTime` (GAME RVA `0x1faea0`, VA `0x5faea0`;
    /// mafia-re `g_indicators.cpp:1820-1824`): converts `time` ms to seconds
    /// and formats `(seconds / 60, seconds % 60)` using `TEXT_RACE_TIME` (`0x2c8`).
    pub fn race_set_time(&mut self, time: u32, text_db: &crate::text_database::TextDatabase) {
        let seconds = time / 1000;
        let fmt = text_db.get_text(TEXT_RACE_TIME);
        self.race_time = format_two_u32_printf(fmt, seconds / 60, seconds % 60, RACE_TEXT_MAX_LEN);
    }

    /// `G_IndicatorsClass::RaceSetLapTime` (GAME RVA `0x1faee0`, VA `0x5faee0`;
    /// mafia-re `g_indicators.cpp:1827-1831`): converts `time` ms to seconds
    /// and formats `(seconds / 60, seconds % 60)` using `TEXT_RACE_LAP_TIME` (`0x2d0`).
    pub fn race_set_lap_time(&mut self, time: u32, text_db: &crate::text_database::TextDatabase) {
        let seconds = time / 1000;
        let fmt = text_db.get_text(TEXT_RACE_LAP_TIME);
        self.race_lap_time =
            format_two_u32_printf(fmt, seconds / 60, seconds % 60, RACE_TEXT_MAX_LEN);
    }

    /// `G_IndicatorsClass::RaceSetBestTime` (GAME RVA `0x1faf20`, VA `0x5faf20`;
    /// mafia-re `g_indicators.cpp:1834-1838`): converts `time` ms to seconds
    /// and formats `(seconds / 60, seconds % 60)` using `TEXT_RACE_BEST_TIME` (`0x2c9`).
    pub fn race_set_best_time(&mut self, time: u32, text_db: &crate::text_database::TextDatabase) {
        let seconds = time / 1000;
        let fmt = text_db.get_text(TEXT_RACE_BEST_TIME);
        self.race_best_time =
            format_two_u32_printf(fmt, seconds / 60, seconds % 60, RACE_TEXT_MAX_LEN);
    }

    /// `G_IndicatorsClass::RaceSetPosition` (GAME RVA `0x1faf60`, VA `0x5faf60`;
    /// mafia-re `g_indicators.cpp:1842-1845`): formats `(position, count)` using
    /// `TEXT_RACE_POSITION` (`0x2ca`).
    pub fn race_set_position(
        &mut self,
        position: u32,
        count: u32,
        text_db: &crate::text_database::TextDatabase,
    ) {
        let fmt = text_db.get_text(TEXT_RACE_POSITION);
        self.race_position = format_two_u32_printf(fmt, position, count, RACE_TEXT_MAX_LEN);
    }

    /// `G_IndicatorsClass::RaceSetLaps` (GAME RVA `0x1faf90`, VA `0x5faf90`;
    /// mafia-re `g_indicators.cpp:1848-1851`): formats `(lap, laps)` using
    /// `TEXT_RACE_LAPS` (`0x2cb`).
    pub fn race_set_laps(
        &mut self,
        lap: u32,
        laps: u32,
        text_db: &crate::text_database::TextDatabase,
    ) {
        let fmt = text_db.get_text(TEXT_RACE_LAPS);
        self.race_laps = format_two_u32_printf(fmt, lap, laps, RACE_TEXT_MAX_LEN);
    }

    /// `G_IndicatorsClass::RaceFlashText` (GAME RVA `0x1fafc0`, VA `0x5fafc0`;
    /// mafia-re `g_indicators.cpp:1855-1861`): sets `INDF_RACE_FLASH`, stores
    /// `alpha`, and copies up to 127 bytes (`race_flash_text[0x80]`, NUL-capped).
    pub fn race_flash_text(&mut self, text: &[u8], alpha: f32) {
        self.show_flags |= INDF_RACE_FLASH;
        self.race_flash_alpha = alpha;
        let nul_end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let capped = &text[..nul_end.min(RACE_FLASH_TEXT_MAX_LEN)];
        self.race_flash_text = String::from_utf8_lossy(capped).into_owned();
    }

    /// `BonusSetCount` pure subset (GAME 0x5fb010, `g_indicators.cpp:1405-1412`):
    /// the count stores; the `textDatabase.GetText(0xb3)` formatting stays
    /// with the text owner and stages via `stage_bonus_text`.
    pub fn bonus_set_count(&mut self, count: i32) {
        self.bonus_count = count;
        self.bonus_text = None;
    }

    pub fn stage_bonus_text(&mut self, formatted: &str) {
        self.bonus_text = Some(formatted.to_string());
    }

    /// `G_Camera::Begin` CP_SNIPER arm (`game/camera/g_camera.cpp:1213-1215`):
    /// the HUD swaps crosshair for the sniper scope. Wired from
    /// `crate::game_camera_begin::BeginLink::Sniper`.
    pub fn apply_camera_begin_sniper(&mut self) {
        self.show_flags &= !INDF_CROSSHAIR;
        self.show_flags |= INDF_SNIPER;
    }

    /// `G_Camera::End` CP_SNIPER arm (`game/camera/g_camera.cpp:1238-1240`):
    /// restores the crosshair. Wired from
    /// `crate::game_camera_begin::EndApplied::sniper_hud_restore`.
    pub fn apply_camera_end_sniper(&mut self) {
        self.show_flags &= !INDF_SNIPER;
        self.show_flags |= INDF_CROSSHAIR;
    }

    /// `C_recorder::Close` HUD subset (GAME 0x59c6a0,
    /// `game/mission/C_recorder.cpp:552-553,588-590`): overlay fade/color and
    /// texture cleared, viewport-center flag cleared, subtitles cleared,
    /// `INDF_CUTSCENE` removed. Texture `Release` calls, `SetWBuffer`, the
    /// actor/placement restore and `DabingReset` stay with their owners.
    pub fn apply_recorder_close(&mut self) {
        self.set_overlay_texture(None, false, false);
        self.set_overlay_fade(0.0, 0);
        self.parhelia_center = false;
        self.clear_subtitles();
        self.show_flags &= !INDF_CUTSCENE;
    }

    /// `ParheliaSetCenter` flag half (GAME 0x604a80,
    /// `g_indicators.cpp:4064-4108`): the clears/presents/viewport/camera
    /// work stays with the scene/device owners.
    pub fn set_parhelia_center(&mut self, center: bool) {
        self.parhelia_center = center;
    }

    /// `ResolutionChanged` pure layout (GAME 0x601520,
    /// `g_indicators.cpp:3512-3596`) over staged screen dimensions: Parhelia
    /// detection, edges, scales, dial/clock positions, screen center, the six
    /// needle-corner recomputes, and the dial/player vertex buffers.
    pub fn resolution_changed(&mut self, screen_sx: u32, screen_sy: u32) {
        let sx = screen_sx as f32;
        let sy = screen_sy as f32;
        let mut layout = ParheliaLayout::None;
        if sx > sy * 2.0 {
            layout = ParheliaLayout::Dual;
        }
        if sx > sy * 3.0 {
            layout = ParheliaLayout::Triple;
        }
        self.parhelia_layout = layout;
        let (left, right) = match layout {
            ParheliaLayout::Triple => {
                let third = screen_sx / 3;
                let two_thirds = screen_sx.wrapping_mul(2) / 3;
                ([third as f32, 0.0], [two_thirds as f32, sy])
            }
            _ => ([0.0, 0.0], [sx, sy]),
        };
        self.screen_edges = [left, right];
        self.screen_size = [sx, sy];
        self.hud_size = [sx, sy];
        let scale = match layout {
            ParheliaLayout::Dual => [sx * (1.0 / 1600.0), sy * (1.0 / 600.0)],
            ParheliaLayout::Triple => [sx * (1.0 / 2400.0), sy * (1.0 / 600.0)],
            ParheliaLayout::None => [sx * (1.0 / 800.0), sy * (1.0 / 600.0)],
        };
        self.screen_scale = scale;
        self.hud_scale = scale;
        if layout == ParheliaLayout::Dual {
            self.hud_size[0] *= 0.5;
        } else if layout == ParheliaLayout::Triple {
            self.hud_size[0] *= 1.0 / 3.0;
        }
        self.tachometer_pos = [right[0] - scale[0] * 189.0, right[1] - scale[1] * 189.0];
        self.revs_pos = [
            right[0] - 259.0 * scale[0] + scale[0] * 11.0,
            right[1] - 84.0 * scale[1],
        ];
        self.timer_pos = [-106.0 * scale[0] + right[0], 20.0 * scale[1]];
        self.screen_center = [sx / 2.0, sy / 2.0];

        // Populate `_VtxTachometrCiselnik` quads (`g_indicators.cpp:4010-4033`).
        let mut q = [zero_vertex(); 6];
        set_rect_vertices(
            self.tachometer_pos,
            [scale[0] * 180.0, scale[1] * 180.0],
            95.0 / 256.0,
            2.0 / 256.0,
            255.0 / 256.0,
            162.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.tachometr_ciselnik_verts[0..6].copy_from_slice(&q);
        set_rect_vertices(
            self.revs_pos,
            [scale[0] * 76.0, scale[1] * 76.0],
            109.0 / 256.0,
            165.0 / 256.0,
            185.0 / 256.0,
            241.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.tachometr_ciselnik_verts[6..12].copy_from_slice(&q);
        let disp_pos = [
            self.tachometer_pos[0] + 78.0 * scale[0],
            self.tachometer_pos[1] + 63.0 * scale[1],
        ];
        let disp_size = [
            self.tachometer_pos[0] + 103.0 * scale[0] - disp_pos[0],
            self.tachometer_pos[1] + 77.0 * scale[1] - disp_pos[1],
        ];
        set_rect_vertices(
            disp_pos,
            disp_size,
            (self.display_column + 22.0) / 256.0,
            199.0 / 256.0,
            (self.display_column + 41.0) / 256.0,
            210.0 / 256.0,
            0x70ff_ffff,
            &mut q,
        );
        self.tachometr_ciselnik_verts[48..54].copy_from_slice(&q);
        let digit_slots = [
            (36usize, 62.0_f32, 104.0_f32),
            (30, 73.0, 104.0),
            (24, 84.0, 104.0),
            (18, 95.0, 105.0),
            (12, 106.0, 105.0),
        ];
        for (slot, dx, dy) in digit_slots {
            set_rect_vertices(
                [
                    self.tachometer_pos[0] + dx * scale[0],
                    self.tachometer_pos[1] + dy * scale[1],
                ],
                [scale[0] * 12.0, scale[1] * 12.0],
                1.0 / 256.0,
                1.0 / 256.0,
                180.0 / 256.0,
                180.0 / 256.0,
                0x70ff_ffff,
                &mut q,
            );
            self.tachometr_ciselnik_verts[slot..slot + 6].copy_from_slice(&q);
        }
        set_diamond_vertices(
            [right[0] - 40.0 * scale[0], right[1] - 220.0 * scale[1]],
            [20.0 * scale[0], 20.0 * scale[1]],
            35.0 / 256.0,
            116.0 / 256.0,
            63.0 / 256.0,
            144.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.tachometr_ciselnik_verts[42..48].copy_from_slice(&q);

        // Native recomputes every needle here (`g_indicators.cpp:4034-4044`).
        self.tach_speed_corners = compute_needle_corners(
            &TACHOMETER_DEF_SPEED,
            self.tach_speed_value,
            self.tachometer_pos,
            scale,
        );
        self.tachometr_rafiky_verts[0..6].copy_from_slice(&fill_needle_vertices(
            &self.tach_speed_corners,
            TACHOMETER_DEF_SPEED.color,
        ));
        self.tach_revs_corners = compute_needle_corners(
            &TACHOMETER_DEF_REVS,
            self.tach_revs_value,
            self.revs_pos,
            scale,
        );
        self.tachometr_rafiky_verts[6..12].copy_from_slice(&fill_needle_vertices(
            &self.tach_revs_corners,
            TACHOMETER_DEF_REVS.color,
        ));
        self.tach_fuel_corners = compute_needle_corners(
            &TACHOMETER_DEF_FUEL,
            self.tach_fuel_value,
            self.tachometer_pos,
            scale,
        );
        self.tachometr_rafiky_verts[12..18].copy_from_slice(&fill_needle_vertices(
            &self.tach_fuel_corners,
            TACHOMETER_DEF_FUEL.color,
        ));

        set_rect_vertices(
            self.timer_pos,
            [86.0 * scale[0], 105.0 * scale[1]],
            1.0 / 256.0,
            1.0 / 256.0,
            90.0 / 256.0,
            112.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.timer_cifernik_verts[0..6].copy_from_slice(&q);

        // Timer hands recompute from the invalid value; the per-hand defs
        // match the native call order (hours, minutes, seconds).
        let h_corners = compute_needle_corners(
            &TIMER_DEF_HOURS,
            self.timer_hours_value,
            self.timer_pos,
            scale,
        );
        let m_corners = compute_needle_corners(
            &TIMER_DEF_MINUTES,
            self.timer_minutes_value,
            self.timer_pos,
            scale,
        );
        let s_corners = compute_needle_corners(
            &TIMER_DEF_SECONDS,
            self.timer_seconds_value,
            self.timer_pos,
            scale,
        );
        self.timer_hand_corners = [h_corners, m_corners, s_corners];
        self.timer_cifernik_verts[6..12]
            .copy_from_slice(&fill_needle_vertices(&h_corners, TIMER_DEF_HOURS.color));
        self.timer_cifernik_verts[12..18]
            .copy_from_slice(&fill_needle_vertices(&m_corners, TIMER_DEF_MINUTES.color));
        self.timer_cifernik_verts[18..24]
            .copy_from_slice(&fill_needle_vertices(&s_corners, TIMER_DEF_SECONDS.color));

        set_rect_vertices(
            [145.0 * scale[0], 569.0 * scale[1]],
            [10.0 * scale[0], 24.0 * scale[1]],
            212.0 / 256.0,
            79.0 / 256.0,
            223.0 / 256.0,
            104.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.player_verts[0..6].copy_from_slice(&q);
        set_rect_vertices(
            [55.0 * scale[0], 567.0 * scale[1]],
            [16.0 * scale[0], 25.0 * scale[1]],
            226.0 / 256.0,
            79.0 / 256.0,
            242.0 / 256.0,
            104.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.player_verts[6..12].copy_from_slice(&q);
        set_rect_vertices(
            [15.0 * scale[0], 500.0 * scale[1]],
            [30.0 * scale[0], 30.0 * scale[1]],
            181.0 / 256.0,
            113.0 / 256.0,
            212.0 / 256.0,
            144.0 / 256.0,
            0xffff_ffff,
            &mut q,
        );
        self.player_verts[12..18].copy_from_slice(&q);
    }

    /// Borrow a loaded HUD font as a [`MenuFont`] for measurement or drawing.
    pub fn menu_font(&self, font: u32) -> Option<MenuFont<'_>> {
        let idx = font as usize;
        if idx >= NUM_FONTS {
            return None;
        }
        let metrics = self.fonts[idx].as_ref()?;
        Some(MenuFont {
            index: font,
            metrics,
            translation: &self.font_trans_tables[idx],
        })
    }

    /// `G_IndicatorsClass::TextSize` (GAME RVA `0x2036d0`, VA `0x6036d0`;
    /// mafia-re `g_indicators.cpp:4487-4507`): measures width of `text` up to
    /// `stop` (or NUL) in loaded `font` at height `size`. Returns `0.0` when
    /// `text` is `None` or `font` is out of range / unloaded.
    pub fn text_size(&self, text: Option<&[u8]>, size: f32, font: u32, stop: Option<usize>) -> f32 {
        let Some(text) = text else {
            return 0.0;
        };
        if !size.is_finite() {
            return 0.0;
        }
        measure_font_text_width(self.menu_font(font), text, size, stop)
    }

    /// `G_IndicatorsClass::HledejZlom` (GAME RVA `0x203780`, VA `0x603780`;
    /// mafia-re `g_indicators.cpp:4511-4544`): finds the byte offset in `text`
    /// where a line of max width `sx` at height `size` in `font` breaks (at
    /// `stop`, `'~'`, last `' '` before overflow, overflowing char, or NUL/end).
    /// Returns `None` when `text` is `None`.
    pub fn hledej_zlom(
        &self,
        text: Option<&[u8]>,
        sx: f32,
        size: f32,
        font: u32,
        stop: Option<usize>,
    ) -> Option<usize> {
        let text = text?;
        if !sx.is_finite() || !size.is_finite() {
            return Some(0);
        }
        Some(find_line_break_with_stop(
            self.menu_font(font),
            text,
            sx,
            size,
            stop,
        ))
    }

    /// `G_IndicatorsClass::OutTextMultiLine` (GAME RVA `0x204700`, VA
    /// `0x604700`; mafia-re `g_indicators.cpp:4780-4793`): renders `~`-delimited
    /// lines stacked vertically by `sy` using `OutText` in loaded `font`.
    #[allow(clippy::too_many_arguments)]
    pub fn out_text_multi_line(
        &self,
        text: Option<&[u8]>,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        flags: u32,
        font: u32,
    ) -> MenuTextResult<()> {
        crate::menu_text_drawing::out_text_multi_line(
            self.menu_font(font),
            text,
            MenuTextLayout {
                x,
                y,
                sx,
                sy,
                color,
                flags,
            },
            MenuTextPrecision::Pc24Nearest,
        )
    }

    /// `G_IndicatorsClass::OutTextScaled` (GAME RVA `0x20e5c0`, VA `0x60e5c0`;
    /// mafia-re `g_indicators.h:604-609`): scales `(x, y, sx, sy)` from 800x600
    /// HUD space (`x * screen_scale.x + levyOkraj.x`, etc.) and delegates to
    /// `OutText` in loaded `font`.
    #[allow(clippy::too_many_arguments)]
    pub fn out_text_scaled(
        &self,
        text: Option<&[u8]>,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        color: u32,
        flags: u32,
        font: u32,
        stop: Option<usize>,
    ) -> MenuTextResult<f32> {
        let layout = MenuTextLayout {
            x: x * self.screen_scale[0] + self.screen_edges[0][0],
            y: y * self.screen_scale[1],
            sx: sx * self.screen_scale[0],
            sy: sy * self.screen_scale[1],
            color,
            flags,
        };
        crate::menu_text_drawing::out_text(
            self.menu_font(font),
            text,
            layout,
            stop,
            MenuTextPrecision::Pc24Nearest,
        )
    }

    /// `G_IndicatorsClass::DrawCursor` (GAME RVA `0x204770`, VA `0x604770`;
    /// mafia-re `g_indicators.cpp:4796-4829`): builds the 15x15px mouse cursor
    /// triangle-strip quad from `1int.tga` (`u: 20/256..88/256`, `v: 233/256..250/256`).
    pub fn draw_cursor(&self, x: f32, y: f32) -> CursorDrawCmd {
        let verts: CursorQuadVerts = [
            TlVertex::colored_point(x, y, 0xffff_ffff, 20.0 / 256.0, 233.0 / 256.0),
            TlVertex::colored_point(x + 15.0, y, 0xffff_ffff, 88.0 / 256.0, 233.0 / 256.0),
            TlVertex::colored_point(x, y + 15.0, 0xffff_ffff, 20.0 / 256.0, 250.0 / 256.0),
            TlVertex::colored_point(x + 15.0, y + 15.0, 0xffff_ffff, 88.0 / 256.0, 250.0 / 256.0),
        ];
        CursorDrawCmd {
            texture: self.hud_textures.texture_int.clone(),
            verts,
        }
    }

    /// `G_IndicatorsClass::Tick` (GAME RVA `0x2027b0`, VA `0x6027b0`;
    /// mafia-re `g_indicators.cpp:4191-4482`): advances all HUD timers and
    /// animations by `time` ms in exact native order: `play_time`, lazy map
    /// texture request (`0mapar.bmp`), fuel blink phase, clock/interval
    /// countdown + hands + sweep fan, gear display slide, `INDF_ACTION` icon
    /// fade, console decay, subtitles & mission help decay, blood splash decay,
    /// widescreen, fade, race start lights, race flash text, waiting & active
    /// intro subtitles.
    pub fn tick(
        &mut self,
        time: u32,
        text_db: Option<&crate::text_database::TextDatabase>,
    ) -> TickOutcome {
        let mut outcome = TickOutcome::default();
        self.play_time = self.play_time.wrapping_add(time);
        let dt = time as f32 * 0.001;

        // 1. Lazy city map texture load when map is enabled.
        if self.map_enabled && !self.map_texture_present {
            self.map_texture_present = true;
            self.hud_textures.texture_map = Some("0mapar.bmp".to_string());
            outcome.map_texture_requested = true;
        }

        // 2. Fuel low indicator blink (period 0.5s).
        if (self.show_flags & INDF_TACHOMETR) != 0 && self.fuel_low {
            self.fuel_light_phase += dt;
            if self.fuel_light_phase > 0.5 {
                self.fuel_light_phase -= 0.5;
            }
        }

        // 3. Clock countdown, hand updates, and interval sweep fan.
        if (self.show_flags & INDF_TIMER) != 0 {
            if self.timer_interval_ms > time {
                self.timer_interval_ms -= time;
                self.timer_millisecond = self.timer_millisecond.wrapping_add(time);
            } else {
                if self.timer_interval_ms != 0 {
                    outcome.timer_timed_out = true;
                }
                self.timer_millisecond =
                    self.timer_millisecond.wrapping_add(self.timer_interval_ms);
                self.timer_interval_ms = 0;
            }
            self.timer_second = self
                .timer_second
                .wrapping_add(self.timer_millisecond / 1000);
            self.timer_millisecond %= 1000;
            self.timer_minute = self.timer_minute.wrapping_add(self.timer_second / 60);
            self.timer_second %= 60;
            self.timer_hour = self.timer_hour.wrapping_add(self.timer_minute / 60);
            self.timer_minute %= 60;

            let minute_f = self.timer_minute as f32;
            if minute_f != self.timer_minutes_value {
                self.timer_minutes_value = minute_f;
                let corners = compute_needle_corners(
                    &TIMER_DEF_MINUTES,
                    minute_f,
                    self.timer_pos,
                    self.hud_scale,
                );
                self.timer_hand_corners[1] = corners;
                self.timer_cifernik_verts[12..18]
                    .copy_from_slice(&fill_needle_vertices(&corners, TIMER_DEF_MINUTES.color));
                self.timer_hands_invalid = false;
                if self.timer_interval_ms > 60_000 {
                    let center = [
                        TIMER_DEF_MINUTES.x * self.hud_scale[0] + self.timer_pos[0],
                        TIMER_DEF_MINUTES.y * self.hud_scale[1] + self.timer_pos[1],
                    ];
                    let radius = [self.hud_scale[0] * 34.0, self.hud_scale[1] * 34.0];
                    self.timer_interval_num_verts = build_interval_vertices(
                        center,
                        radius,
                        self.timer_interval_minute,
                        self.timer_minutes_value,
                        &mut self.timer_interval_verts,
                    );
                }
            }
            let hours = self.timer_minute as f32 / 60.0 + self.timer_hour as f32;
            if hours != self.timer_hours_value {
                self.timer_hours_value = hours;
                let corners =
                    compute_needle_corners(&TIMER_DEF_HOURS, hours, self.timer_pos, self.hud_scale);
                self.timer_hand_corners[0] = corners;
                self.timer_cifernik_verts[6..12]
                    .copy_from_slice(&fill_needle_vertices(&corners, TIMER_DEF_HOURS.color));
                self.timer_hands_invalid = false;
            }
            let second_f = self.timer_second as f32;
            if second_f != self.timer_seconds_value {
                self.timer_seconds_value = second_f;
                let corners = compute_needle_corners(
                    &TIMER_DEF_SECONDS,
                    second_f,
                    self.timer_pos,
                    self.hud_scale,
                );
                self.timer_hand_corners[2] = corners;
                self.timer_cifernik_verts[18..24]
                    .copy_from_slice(&fill_needle_vertices(&corners, TIMER_DEF_SECONDS.color));
                self.timer_hands_invalid = false;
                if self.timer_interval_ms <= 60_000 {
                    let center = [
                        TIMER_DEF_SECONDS.x * self.hud_scale[0] + self.timer_pos[0],
                        TIMER_DEF_SECONDS.y * self.hud_scale[1] + self.timer_pos[1],
                    ];
                    let radius = [self.hud_scale[0] * 10.0, self.hud_scale[1] * 10.0];
                    self.timer_interval_num_verts = build_interval_vertices(
                        center,
                        radius,
                        self.timer_interval_second,
                        self.timer_seconds_value,
                        &mut self.timer_interval_verts,
                    );
                }
            }
        }

        // 4. Tachometer gear display slide.
        if self.gear_column != self.display_column {
            let delta = time as f32 * 0.02;
            if self.gear_column > self.display_column {
                self.display_column += delta;
                if self.display_column > self.gear_column {
                    self.display_column = self.gear_column;
                }
            } else {
                self.display_column -= delta;
                if self.display_column < self.gear_column {
                    self.display_column = self.gear_column;
                }
            }
            let v1 = (self.display_column + 112.0) / 256.0;
            let v0 = (self.display_column + 91.0) / 256.0;
            let v = &mut self.tachometr_ciselnik_verts[48..54];
            v[0].v = v0;
            v[0].u = 252.0 / 256.0;
            v[0].color = 0x70ff_ffff;
            v[1].v = v1;
            v[1].u = 252.0 / 256.0;
            v[1].color = 0x70ff_ffff;
            v[2].v = v0;
            v[2].u = 208.0 / 256.0;
            v[2].color = 0x70ff_ffff;
            v[3].v = v1;
            v[3].u = 208.0 / 256.0;
            v[3].color = 0x70ff_ffff;
            v[4].v = v0;
            v[4].u = 208.0 / 256.0;
            v[4].color = 0x70ff_ffff;
            v[5].v = v1;
            v[5].u = 252.0 / 256.0;
            v[5].color = 0x70ff_ffff;
        }

        // 5. Action icon alpha ramp.
        let step_alpha = time.saturating_mul(2);
        if (self.show_flags & INDF_ACTION) != 0 {
            self.panel_icon_alpha = self.panel_icon_alpha.saturating_add(step_alpha).min(0xff);
        } else if self.panel_icon_alpha != 0 {
            self.panel_icon_alpha = self.panel_icon_alpha.saturating_sub(step_alpha);
        }

        // 6. Console ring decay (oldest popped once <= 0.001s).
        if self.console_count != 0 {
            let count = (self.console_count as usize).min(CONSOLE_LINES);
            for i in 0..count {
                let slot = (self.console_first as usize + i) % CONSOLE_LINES;
                let next = (self.console_lines[slot].time - dt).max(0.0);
                self.console_lines[slot].time = next;
            }
            let oldest = (self.console_first as usize) % CONSOLE_LINES;
            if f64::from(self.console_lines[oldest].time) <= 0.001 {
                self.console_count -= 1;
                self.console_first = (self.console_first + 1) % (CONSOLE_LINES as u32);
            }
        }

        // 7. Subtitles decay.
        if (self.show_flags & INDF_SUBTITLES) != 0 && !self.subtitles.is_empty() {
            self.subtitles.retain_mut(|line| {
                line.hidden = line.hidden.saturating_sub(time);
                if line.alpha < time {
                    false
                } else {
                    line.alpha -= time;
                    true
                }
            });
        }

        // 8. Mission help decay.
        if (self.show_flags & INDF_MISSION_HELP) != 0 && !self.mission_help.is_empty() {
            self.mission_help.retain_mut(|line| {
                line.hidden = line.hidden.saturating_sub(time);
                if line.alpha < time {
                    false
                } else {
                    line.alpha -= time;
                    true
                }
            });
        }

        // 9. Blood splashes decay + last-second fade.
        if (self.show_flags & INDF_CREW) != 0 {
            let mut i = 0usize;
            let mut active = (self.crew_quads as usize).min(MAX_CREW_QUADS);
            while i < active {
                self.crew_times[i] -= dt;
                if self.crew_times[i] < 0.0 {
                    for k in i..(MAX_CREW_QUADS - 1) {
                        self.crew_times[k] = self.crew_times[k + 1];
                    }
                    let dst = i * 6;
                    let src = (i + 1) * 6;
                    let tail_len = (MAX_CREW_QUADS - 1 - i) * 6;
                    for j in 0..tail_len {
                        self.crew_verts[dst + j] = self.crew_verts[src + j];
                    }
                    active -= 1;
                } else {
                    i += 1;
                }
            }
            self.crew_quads = active as u32;
            for slot in 0..active {
                let alpha = clamped_alpha_u32(self.crew_times[slot]);
                if alpha < 0xff {
                    let color = (alpha << 24) | 0x00ff_ffff;
                    let base = slot * 6;
                    for j in 0..6 {
                        self.crew_verts[base + j].color = color;
                    }
                }
            }
            if self.crew_quads == 0 {
                self.show_flags &= !INDF_CREW;
            }
        }

        // 10. Widescreen bars.
        self.tick_widescreen(time);

        // 11. Screen fade.
        self.tick_fade(time);

        // 12. Race start lights decay.
        if (self.show_flags & INDF_RACE_START) != 0 {
            if self.race_start_time > 0.0 {
                self.race_start_time -= dt * 0.6;
                if self.race_start_time < 0.0 {
                    self.race_start_time = 0.0;
                    self.race_start_flag = RACE_START_HIDDEN;
                }
            }
            if self.race_start_last_time > 0.0 {
                self.race_start_last_time -= dt * 0.6;
                if self.race_start_last_time < 0.0 {
                    self.race_start_last_time = 0.0;
                    self.race_start_flag_last = RACE_START_HIDDEN;
                }
            }
        }

        // 13. Race flash text fade.
        if (self.show_flags & INDF_RACE_FLASH) != 0 {
            self.race_flash_alpha -= dt;
            if self.race_flash_alpha < 0.0 {
                self.show_flags &= !INDF_RACE_FLASH;
            }
        }

        // 14. Waiting intro subtitles countdown and promotion.
        if !self.intro_subtitles_waiting.is_empty() {
            let mut due: Vec<(u32, f32)> = Vec::new();
            self.intro_subtitles_waiting.retain_mut(|w| {
                if w.time > time {
                    w.time -= time;
                    true
                } else {
                    due.push((w.id, (time - w.time) as f32));
                    false
                }
            });
            if let Some(db) = text_db {
                for (id, overdue) in due {
                    self.intro_subtitles_add_intern(id, overdue, db, None);
                    outcome.intro_subtitles_activated += 1;
                }
            }
        }

        // 15. Active intro subtitles fade in/out and expiry.
        if !self.intro_subtitles.is_empty() {
            self.intro_subtitles.retain_mut(|sub| {
                sub.alpha_out += dt;
                sub.alpha_in -= dt;
                sub.alpha_in >= 0.0
            });
        }

        outcome
    }

    /// `G_IndicatorsClass::DrawAll` (GAME RVA `0x1fb060`, VA `0x5fb060`;
    /// mafia-re `g_indicators.cpp:1886-3956`): builds the complete HUD draw
    /// command list in exact native flag order, including the `INDF_MISSION_HELP`
    /// flag clear when `mission_help` is empty.
    pub fn draw_all(&mut self, ctx: &DrawAllContext) -> HudDrawList {
        let mut ops: Vec<HudDrawOp> = Vec::new();
        ops.push(HudDrawOp::SetAlphaBlend);
        ops.push(HudDrawOp::SetUseZBuffer(false));

        let left_x = self.screen_edges[0][0];
        let right_x = self.screen_edges[1][0];
        let right_y = self.screen_edges[1][1];
        let sx = self.screen_scale[0];
        let sy = self.screen_scale[1];

        // 1. Cutscene overlay fade / texture.
        if self.overlay_fade > 0.0 || self.overlay_opaque {
            let overlay_tex = self
                .overlay_name
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).into_owned());
            let make_overlay_quad = |color: u32| -> Vec<TlVertex> {
                vec![
                    TlVertex::colored_point(left_x - 2.0, -2.0, color, 0.0, 0.0),
                    TlVertex::colored_point(left_x + self.hud_size[0] + 3.0, -2.0, color, 1.0, 0.0),
                    TlVertex::colored_point(left_x - 2.0, self.hud_size[1] + 3.0, color, 0.0, 1.0),
                    TlVertex::colored_point(
                        left_x + self.hud_size[0] + 3.0,
                        self.hud_size[1] + 3.0,
                        color,
                        1.0,
                        1.0,
                    ),
                ]
            };
            let fade_color =
                (clamped_alpha_u32(self.overlay_fade) << 24) | (self.overlay_color & 0x00ff_ffff);
            if self.overlay_opaque {
                ops.push(HudDrawOp::SetTexture(overlay_tex));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: make_overlay_quad(0xffff_ffff),
                });
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: make_overlay_quad(fade_color),
                });
            } else {
                ops.push(HudDrawOp::SetTexture(overlay_tex));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: make_overlay_quad(fade_color),
                });
            }
        }

        // 2. Widescreen letterbox bars.
        if (self.show_flags & INDF_WIDESCREEN) != 0 {
            ops.push(HudDrawOp::SetTexture(None));
            ops.push(HudDrawOp::DrawPrimitive {
                primitive: HudPrimitiveType::TriangleList,
                primitive_count: 4,
                verts: self.widescreen_verts.to_vec(),
            });
        }

        // 3. Blood splashes (`INDF_CREW`).
        if (self.show_flags & INDF_CREW) != 0 && self.crew_quads != 0 {
            let quads = (self.crew_quads as usize).min(MAX_CREW_QUADS);
            ops.push(HudDrawOp::SetTexture(
                self.hud_textures.texture_crew.clone(),
            ));
            ops.push(HudDrawOp::DrawPrimitive {
                primitive: HudPrimitiveType::TriangleList,
                primitive_count: (quads * 2) as u32,
                verts: self.crew_verts[..quads * 6].to_vec(),
            });
        }

        // 4. Sniper scope (`INDF_SNIPER`).
        if (self.show_flags & INDF_SNIPER) != 0 {
            let scope_verts = vec![
                TlVertex::colored_point(-2.0, -2.0, 0xffff_ffff, 0.0, 32.0 / 256.0),
                TlVertex::colored_point(
                    self.screen_size[0] + 3.0,
                    0.0,
                    0xffff_ffff,
                    1.0,
                    32.0 / 256.0,
                ),
                TlVertex::colored_point(
                    -2.0,
                    self.screen_size[1] + 3.0,
                    0xffff_ffff,
                    0.0,
                    224.0 / 256.0,
                ),
                TlVertex::colored_point(
                    self.screen_size[0] + 3.0,
                    self.screen_size[1] + 3.0,
                    0xffff_ffff,
                    1.0,
                    224.0 / 256.0,
                ),
            ];
            ops.push(HudDrawOp::SetTexture(
                self.hud_textures.texture_sight.clone(),
            ));
            if self.hud_textures.texture_sight.is_some() {
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: scope_verts,
                });
            }
            let w = sy * 1.5;
            let cy = self.screen_size[1] * 0.5;
            let x = self.screen_size[0] * 0.3;
            let cx = self.screen_size[0] * 0.5;
            let mut hair = [zero_vertex(); 18];
            let mk = |vx, vy, u, v| TlVertex::colored_point(vx, vy, 0xff00_0000, u, v);
            // Left bar.
            hair[0] = mk(1.0, cy - w, 1.0, 0.0);
            hair[1] = mk(x, cy - w, 1.0, 1.0);
            hair[2] = mk(1.0, cy + w, 0.0, 0.0);
            hair[3] = mk(x, cy + w, 0.0, 1.0);
            hair[4] = hair[2];
            hair[5] = hair[1];
            // Right bar.
            hair[6] = mk(self.screen_size[0] - x, cy - w, 1.0, 0.0);
            hair[7] = mk(self.screen_size[0] - 2.0, cy - w, 1.0, 1.0);
            hair[8] = mk(self.screen_size[0] - x, cy + w, 0.0, 0.0);
            hair[9] = mk(self.screen_size[0] - 2.0, cy + w, 0.0, 1.0);
            hair[10] = hair[8];
            hair[11] = hair[7];
            // Bottom vertical bar.
            hair[12] = mk(cx - w, cy, 1.0, 0.0);
            hair[13] = mk(cx + w, cy, 1.0, 1.0);
            hair[14] = mk(cx - w, self.screen_size[1] - 2.0, 0.0, 0.0);
            hair[15] = mk(cx + w, self.screen_size[1] - 2.0, 0.0, 1.0);
            hair[16] = hair[14];
            hair[17] = hair[13];
            ops.push(HudDrawOp::SetTexture(None));
            ops.push(HudDrawOp::DrawPrimitive {
                primitive: HudPrimitiveType::TriangleList,
                primitive_count: 6,
                verts: hair.to_vec(),
            });
        }

        // 5. Gameplay HUD block 1 (hidden during menu or cutscene).
        let in_gameplay = (self.show_flags & (INDF_MENU | INDF_CUTSCENE)) == 0;
        if in_gameplay {
            // 5a. Symbol & progress bar (`INDF_SYMBOL`, `INDF_PROGRESS`).
            if (self.show_flags & INDF_SYMBOL) != 0 {
                let color = self.symbol_color as u32;
                let sym_spec: Option<(f32, f32, f32, f32, f32, f32)> = match self.symbol_index {
                    1 => Some((
                        79.0,
                        70.0,
                        48.0 / 256.0,
                        149.0 / 256.0,
                        206.0 / 256.0,
                        219.0 / 256.0,
                    )),
                    2 => Some((117.0, 59.0, 0.0, 0.0, 234.0 / 256.0, 59.0 / 256.0)),
                    3 => Some((64.0, 71.0, 0.0, 61.0 / 256.0, 128.0 / 256.0, 132.0 / 256.0)),
                    4 => Some((
                        58.0,
                        77.0,
                        130.0 / 256.0,
                        62.0 / 256.0,
                        246.0 / 256.0,
                        139.0 / 256.0,
                    )),
                    _ => None,
                };
                let sym_verts = if let Some((bw, bh, u0, v0, u1, v1)) = sym_spec {
                    let w = sx * bw;
                    let h = sx * bh;
                    let y = self.screen_size[1] * 0.02;
                    let x = (self.screen_size[0] - w) * 0.5;
                    vec![
                        TlVertex::colored_point(x, y, color, u0, v0),
                        TlVertex::colored_point(x + w, y, color, u1, v0),
                        TlVertex::colored_point(x, y + h, color, u0, v1),
                        TlVertex::colored_point(x + w, y + h, color, u1, v1),
                    ]
                } else {
                    vec![zero_vertex(); 4]
                };
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_textura.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: sym_verts,
                });
                if (self.show_flags & INDF_PROGRESS) != 0 {
                    let px = sx * 336.0;
                    let py = sy * 92.0;
                    let pw = sx * 128.0;
                    let ph = sy * 16.0;
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            TlVertex::colored_point(px, py, 0xffff_ffff, 0.0, 239.0 / 256.0),
                            TlVertex::colored_point(
                                px + pw,
                                py,
                                0xffff_ffff,
                                254.0 / 256.0,
                                239.0 / 256.0,
                            ),
                            TlVertex::colored_point(px, py + ph, 0xffff_ffff, 0.0, 255.0 / 256.0),
                            TlVertex::colored_point(
                                px + pw,
                                py + ph,
                                0xffff_ffff,
                                254.0 / 256.0,
                                255.0 / 256.0,
                            ),
                        ],
                    });
                    let frac = if self.progress.is_finite() {
                        (f64::from(self.progress) * 0.95 + 0.03) as f32
                    } else {
                        0.03
                    };
                    let fill_w = frac * sx * 128.0;
                    let fill_u = frac * 127.0 / 128.0;
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            TlVertex::colored_point(px, py, 0xffff_ffff, 0.0, 222.0 / 256.0),
                            TlVertex::colored_point(
                                px + fill_w,
                                py,
                                0xffff_ffff,
                                fill_u,
                                222.0 / 256.0,
                            ),
                            TlVertex::colored_point(px, py + ph, 0xffff_ffff, 0.0, 238.0 / 256.0),
                            TlVertex::colored_point(
                                px + fill_w,
                                py + ph,
                                0xffff_ffff,
                                fill_u,
                                238.0 / 256.0,
                            ),
                        ],
                    });
                }
            }

            // 5b. Crosshair (`INDF_CROSSHAIR`).
            if (self.show_flags & INDF_CROSSHAIR) != 0 && !ctx.camera_hides_crosshair {
                let size = sx * 10.0;
                let spread = self.accuracy * 4.0 * sx;
                let cx = self.screen_center[0];
                let cy = self.screen_center[1];
                let pt = |x, y| TlVertex::colored_point(x, y, 0xffff_ffff, 0.0, 0.0);
                let cross = [
                    pt(cx + spread, cy),
                    pt(cx + size + spread, cy),
                    pt(cx - spread, cy),
                    pt(cx - spread - size, cy),
                    pt(cx, cy - spread),
                    pt(cx, cy - spread - size),
                    pt(cx, cy + spread),
                    pt(cx, cy + size + spread),
                ];
                let center_dot = [pt(cx, cy), pt(cx + 1.0, cy + 1.0)];
                let (prim_count, verts) = match ctx.cursor_mode {
                    CURSOR_CROSSHAIR => (4u32, cross.to_vec()),
                    CURSOR_CENTER_POINT => (1u32, center_dot.to_vec()),
                    _ => {
                        let mut v = cross.to_vec();
                        v.extend_from_slice(&center_dot);
                        (5u32, v)
                    }
                };
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::LineList,
                    primitive_count: prim_count,
                    verts,
                });
            }

            // 5c. Clock (`INDF_TIMER`).
            if (self.show_flags & INDF_TIMER) != 0 {
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_int2.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    primitive_count: 2,
                    verts: self.timer_cifernik_verts[0..6].to_vec(),
                });
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    primitive_count: 6,
                    verts: self.timer_cifernik_verts[6..24].to_vec(),
                });
                if self.timer_interval_num_verts >= 3 && self.timer_interval_ms != 0 {
                    let count = (self.timer_interval_num_verts as usize).min(15);
                    ops.push(HudDrawOp::SetCullNone(true));
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleFan,
                        primitive_count: (count - 2) as u32,
                        verts: self.timer_interval_verts[..count].to_vec(),
                    });
                    ops.push(HudDrawOp::SetCullNone(false));
                }
            }

            // 5d. Tachometer (`INDF_TACHOMETR`).
            if (self.show_flags & INDF_TACHOMETR) != 0 {
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_int2.clone(),
                ));
                let dial_tris = if (self.show_flags & INDF_SPEED_LIMITER) != 0 {
                    16u32
                } else {
                    14u32
                };
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    primitive_count: dial_tris,
                    verts: self.tachometr_ciselnik_verts[..(dial_tris as usize) * 3].to_vec(),
                });
                ops.push(HudDrawOp::SetTexture(self.hud_textures.texture_int.clone()));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    primitive_count: 2,
                    verts: self.tachometr_ciselnik_verts[48..54].to_vec(),
                });
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    primitive_count: 6,
                    verts: self.tachometr_rafiky_verts.to_vec(),
                });
                let gx = right_x - sx * 42.0;
                let gy = right_y - sy * 42.0;
                let gw = sx * 32.0;
                let gh = sy * 32.0;
                let (u0, u1) = if self.gearing_mode {
                    (0.0, 0.5)
                } else {
                    (0.5, 1.0)
                };
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_icons.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(gx, gy, 0xffff_ffff, u0, 0.0),
                        TlVertex::colored_point(gx + gw, gy, 0xffff_ffff, u1, 0.0),
                        TlVertex::colored_point(gx, gy + gh, 0xffff_ffff, u0, 1.0),
                        TlVertex::colored_point(gx + gw, gy + gh, 0xffff_ffff, u1, 1.0),
                    ],
                });
                if self.fuel_low && self.fuel_light_phase < 0.25 {
                    let fx = right_x - sx * 132.0;
                    let fy = right_y - sy * 41.0;
                    let fw = sx * 16.0;
                    let fh = sy * 16.0;
                    ops.push(HudDrawOp::SetTexture(
                        self.hud_textures.texture_benzin.clone(),
                    ));
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            TlVertex::colored_point(fx, fy, 0xffff_ffff, 0.0, 0.0),
                            TlVertex::colored_point(fx + fw, fy, 0xffff_ffff, 1.0, 0.0),
                            TlVertex::colored_point(fx, fy + fh, 0xffff_ffff, 0.0, 1.0),
                            TlVertex::colored_point(fx + fw, fy + fh, 0xffff_ffff, 1.0, 1.0),
                        ],
                    });
                }
            }

            // 5e. Car damage bar (`INDF_CAR_DAMAGE`).
            if (self.show_flags & INDF_CAR_DAMAGE) != 0 {
                let dx = (left_x + right_x) * 0.5 - sx * 32.0;
                let dy = right_y - sy * 32.0;
                let dw = sx * 63.0;
                let dh = sy * 23.0;
                ops.push(HudDrawOp::SetTexture(self.hud_textures.texture_int.clone()));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(dx, dy, 0xffff_ffff, 0.0, 48.0 / 256.0),
                        TlVertex::colored_point(
                            dx + dw,
                            dy,
                            0xffff_ffff,
                            252.0 / 256.0,
                            48.0 / 256.0,
                        ),
                        TlVertex::colored_point(dx, dy + dh, 0xffff_ffff, 0.0, 72.0 / 256.0),
                        TlVertex::colored_point(
                            dx + dw,
                            dy + dh,
                            0xffff_ffff,
                            252.0 / 256.0,
                            72.0 / 256.0,
                        ),
                    ],
                });
                let frac = car_damage_bar_fraction(self.car_damage);
                let fill_w = frac * sx * 63.0;
                let fill_u = frac * 63.0 / 64.0;
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(dx, dy, 0xffff_ffff, 0.0, 24.0 / 256.0),
                        TlVertex::colored_point(dx + fill_w, dy, 0xffff_ffff, fill_u, 24.0 / 256.0),
                        TlVertex::colored_point(dx, dy + dh, 0xffff_ffff, 0.0, 48.0 / 256.0),
                        TlVertex::colored_point(
                            dx + fill_w,
                            dy + dh,
                            0xffff_ffff,
                            fill_u,
                            48.0 / 256.0,
                        ),
                    ],
                });
            }

            // 5f. Bonus text.
            if self.bonus_count != BONUS_NONE {
                let text = self.bonus_text.clone().unwrap_or_default();
                ops.push(HudDrawOp::DrawText {
                    text,
                    x: left_x + sx * 760.0,
                    y: sy * 20.0,
                    sx: sx * 20.0,
                    sy: sy * 40.0,
                    color: 0xffff_ffff,
                    flags: OUTTEXT_RIGHT,
                    font: 1,
                    multi_line: false,
                });
            }

            // 5g. Player & wingmen panel (`INDF_PLAYER`).
            let mut rows = 0u32;
            if (self.show_flags & INDF_PLAYER) != 0 {
                let mut panel_verts = [zero_vertex(); 96];
                let mut count = 0u32;
                self.pridej_wing_podklad(&mut panel_verts, &mut count, rows, 0);
                if (self.show_flags & INDF_AMMO) != 0 {
                    self.pridej_ammo_podklad(&mut panel_verts, &mut count);
                }
                rows += 1;
                let wing_flags = [INDF_WINGMAN1, INDF_WINGMAN2, INDF_WINGMAN3, INDF_WINGMAN4];
                for (w_idx, &flag) in wing_flags.iter().enumerate() {
                    if (self.show_flags & flag) != 0 {
                        self.pridej_wing_podklad(
                            &mut panel_verts,
                            &mut count,
                            rows,
                            self.wingman_names[w_idx],
                        );
                        rows += 1;
                    }
                }
                let bg_verts = ((count as usize) * 2).min(panel_verts.len());
                ops.push(HudDrawOp::SetTexture(self.hud_textures.texture_int.clone()));
                ops.push(HudDrawOp::DrawIndexedPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    vertex_count: count.saturating_mul(3),
                    primitive_count: count,
                    verts: panel_verts[..bg_verts].to_vec(),
                });

                count = 0;
                rows = 0;
                self.pridej_wing_lives(&mut panel_verts, &mut count, rows, self.lives);
                if (self.show_flags & INDF_AMMO) != 0 {
                    self.pridej_ammo(&mut panel_verts, &mut count, self.ammo, self.ammo_spare);
                }
                rows += 1;
                for (w_idx, &flag) in wing_flags.iter().enumerate() {
                    if (self.show_flags & flag) != 0 {
                        self.pridej_wing_lives(
                            &mut panel_verts,
                            &mut count,
                            rows,
                            self.wingman_lives[w_idx],
                        );
                        rows += 1;
                    }
                }
                let num_verts = ((count as usize) * 2).min(panel_verts.len());
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_numbers.clone(),
                ));
                ops.push(HudDrawOp::DrawIndexedPrimitive {
                    primitive: HudPrimitiveType::TriangleList,
                    vertex_count: count.saturating_mul(3),
                    primitive_count: count,
                    verts: panel_verts[..num_verts].to_vec(),
                });
            }

            // 5h. Action panel icon above player panel.
            if (self.show_flags & INDF_MENU) == 0 && self.panel_icon_alpha != 0 {
                let color = (self.panel_icon_alpha << 24) | 0x00ff_ffff;
                let ix = sx * 9.0 + left_x;
                let iy = 552u32.wrapping_sub(rows.wrapping_mul(26)) as f32 * sy;
                let iw = sx * 33.0;
                let ih = sy * 33.0;
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_int2.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(ix, iy, color, 1.0 / 256.0, 113.0 / 256.0),
                        TlVertex::colored_point(ix + iw, iy, color, 34.0 / 256.0, 113.0 / 256.0),
                        TlVertex::colored_point(ix, iy + ih, color, 1.0 / 256.0, 146.0 / 256.0),
                        TlVertex::colored_point(
                            ix + iw,
                            iy + ih,
                            color,
                            34.0 / 256.0,
                            146.0 / 256.0,
                        ),
                    ],
                });
            }

            // 5i. Console ring lines.
            if self.console_count != 0 && (self.show_flags & INDF_MENU) == 0 {
                let count = (self.console_count as usize).min(CONSOLE_LINES);
                let mut y = (547.0 - (rows * 26) as f32 - (count as f32) * 16.0) * sy;
                for i in 0..count {
                    let slot = (self.console_first as usize + i) % CONSOLE_LINES;
                    let line = &self.console_lines[slot];
                    let alpha = clamped_alpha_u32(line.time);
                    ops.push(HudDrawOp::DrawText {
                        text: line.text.clone(),
                        x: sx * 9.0 + left_x,
                        y,
                        sx: 10.0,
                        sy: sy * 20.0,
                        color: (line.color & 0x00ff_ffff) | (alpha << 24),
                        flags: 0,
                        font: 3,
                        multi_line: false,
                    });
                    y += sy * 16.0;
                }
            }

            // 5j. Thief indicator bar (`INDF_THIEF`).
            if (self.show_flags & INDF_THIEF) != 0 {
                let px = left_x + 250.0 * sx;
                let py = 500.0 * sy;
                let sw = 300.0 * sx;
                let sh = 10.0 * sy;
                let pt = |x, y| TlVertex::colored_point(x, y, 0xffff_ffff, 0.0, 0.0);
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::LineStrip,
                    primitive_count: 4,
                    verts: vec![
                        pt(px - 2.0, py - 2.0),
                        pt(px + sw + 1.0, py - 2.0),
                        pt(px + sw + 1.0, py + sh + 1.0),
                        pt(px - 2.0, py + sh + 1.0),
                        pt(px - 2.0, py - 2.0),
                    ],
                });
                let val = if self.thief_indicator.is_finite() {
                    self.thief_indicator
                } else {
                    0.0
                };
                let fill_w = sw * val;
                let red = (clamped_alpha_u32(val) & 0xff) << 16;
                let right_col = 0xdf00_0000 | red;
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(px, py, 0xdf3f_0000, 0.0, 0.0),
                        TlVertex::colored_point(px + fill_w, py, right_col, 1.0, 0.0),
                        TlVertex::colored_point(px, py + sh, 0xdf3f_0000, 0.0, 1.0),
                        TlVertex::colored_point(px + fill_w, py + sh, right_col, 1.0, 1.0),
                    ],
                });
            }

            // 5k. Refulling indicator bar (`INDF_REFULLING`).
            if (self.show_flags & INDF_REFULLING) != 0 {
                let px = left_x + 350.0 * sx;
                let py = 20.0 * sy;
                let sw = 100.0 * sx;
                let sh = 8.0 * sy;
                let pt = |x, y| TlVertex::colored_point(x, y, 0xffff_ffff, 0.0, 0.0);
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::LineStrip,
                    primitive_count: 4,
                    verts: vec![
                        pt(px - 2.0, py - 2.0),
                        pt(px + sw + 1.0, py - 2.0),
                        pt(px + sw + 1.0, py + sh + 1.0),
                        pt(px - 2.0, py + sh + 1.0),
                        pt(px - 2.0, py - 2.0),
                    ],
                });
                let val = if self.refulling_indicator.is_finite() {
                    self.refulling_indicator
                } else {
                    0.0
                };
                let fill_w = sw * val;
                let red = (clamped_alpha_u32(val) & 0xff) << 16;
                let right_col = 0xdf00_0000 | red;
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(px, py, 0xdf3f_0000, 0.0, 0.0),
                        TlVertex::colored_point(px + fill_w, py, right_col, 1.0, 0.0),
                        TlVertex::colored_point(px, py + sh, 0xdf3f_0000, 0.0, 1.0),
                        TlVertex::colored_point(px + fill_w, py + sh, right_col, 1.0, 1.0),
                    ],
                });
            }
        }

        // 6. Mission help texts (clears `INDF_MISSION_HELP` when empty).
        if (self.show_flags & INDF_MENU) == 0 && (self.show_flags & INDF_MISSION_HELP) != 0 {
            if !self.mission_help.is_empty() {
                let cx = if self.parhelia_layout == ParheliaLayout::Dual {
                    self.hud_size[0] * 0.5
                } else {
                    self.screen_size[0] * 0.5
                };
                let h = sy * 22.0;
                let mut y = sy * 190.0 + (self.mission_help.len() as f32) * h * 0.5;
                for line in self.mission_help.iter().rev() {
                    let color = if line.alpha > 0xff {
                        0xffff_ffff
                    } else {
                        (line.alpha << 24) | 0x00ff_ffff
                    };
                    if line.hidden == 0 {
                        ops.push(HudDrawOp::DrawText {
                            text: line.text.clone(),
                            x: cx - 10.0,
                            y,
                            sx: 20.0,
                            sy: h,
                            color,
                            flags: OUTTEXT_CENTER,
                            font: 0,
                            multi_line: false,
                        });
                        y -= h;
                    }
                }
            } else {
                self.show_flags &= !INDF_MISSION_HELP;
            }
        }

        // 7. Gameplay HUD block 2 (radar, compass, city map, race HUD).
        if in_gameplay {
            // 7a. Radar (`INDF_RADAR`).
            if (self.show_flags & INDF_RADAR) != 0 {
                ops.push(HudDrawOp::SetUseZBuffer(true));
                ops.push(HudDrawOp::SetZFunc(ZFUNC_ALWAYS));
                let pos = [left_x + sx * 29.0, self.screen_edges[0][1] + sy * 29.0];
                let size = [sx * 144.0, sy * 144.0];
                let r_vert = |x, y, z, rhw, color, u, v| TlVertex {
                    x,
                    y,
                    z,
                    rhw,
                    color,
                    u,
                    v,
                };
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_int2.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        r_vert(
                            pos[0],
                            pos[1],
                            0.5,
                            0.2,
                            0xbfff_ffff,
                            1.0 / 256.0,
                            148.0 / 256.0,
                        ),
                        r_vert(
                            pos[0] + size[0],
                            pos[1],
                            0.5,
                            0.2,
                            0xbfff_ffff,
                            109.0 / 256.0,
                            148.0 / 256.0,
                        ),
                        r_vert(
                            pos[0],
                            pos[1] + size[1],
                            0.5,
                            0.2,
                            0xbfff_ffff,
                            1.0 / 256.0,
                            255.0 / 256.0,
                        ),
                        r_vert(
                            pos[0] + size[0],
                            pos[1] + size[1],
                            0.5,
                            0.2,
                            0xbfff_ffff,
                            109.0 / 256.0,
                            255.0 / 256.0,
                        ),
                    ],
                });
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_radar_clip.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        r_vert(pos[0], pos[1], 0.0, 1.0, 0x0100_0000, 0.0, 0.0),
                        r_vert(pos[0] + size[0], pos[1], 0.0, 1.0, 0x0100_0000, 1.0, 0.0),
                        r_vert(pos[0], pos[1] + size[1], 0.0, 1.0, 0x0100_0000, 0.0, 1.0),
                        r_vert(
                            pos[0] + size[0],
                            pos[1] + size[1],
                            0.0,
                            1.0,
                            0x0100_0000,
                            1.0,
                            1.0,
                        ),
                    ],
                });
                let radar_vp = HudViewport {
                    x: (pos[0] + 2.0) as i32,
                    y: (pos[1] + 2.0) as i32,
                    width: (size[0] - 4.0) as i32,
                    height: (size[1] - 4.0) as i32,
                    min_z: 0.0,
                    max_z: 1.0,
                };
                ops.push(HudDrawOp::SetViewport(radar_vp));
                let cam_flat_dir = [ctx.camera_dir[0], 0.0, ctx.camera_dir[2]];
                let mut m = mat4_set_dir(cam_flat_dir);
                if self.radar_player_car.is_some() {
                    if let Some(p) = ctx.player_car_pos {
                        m[3][0] = p[0];
                        m[3][1] = p[1];
                        m[3][2] = p[2];
                    }
                }
                let inv_m = mat4_inverse_affine(&m);
                let center = [pos[0] + size[0] * 0.5, 0.0, pos[1] + size[1] * 0.5];
                let scale_r = self.radar_scale;
                let project_radar = |pt: [f32; 3]| -> [f32; 2] {
                    [center[0] + pt[0] * scale_r, center[2] - pt[2] * scale_r]
                };

                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::SetZFunc(ZFUNC_LESS_EQUAL));

                // Cars on radar.
                for rc in &self.radar_cars {
                    let Some(box_info) = ctx.radar_car_boxes.iter().find(|b| b.car == rc.car)
                    else {
                        continue;
                    };
                    if self.radar_player_car != Some(rc.car) && !box_info.frame_is_on {
                        continue;
                    }
                    let mat = mat4_mul_affine(&box_info.local_matrix, &inv_m);
                    let bmin = [-box_info.pivot[0], -box_info.pivot[1], -box_info.pivot[2]];
                    let bmax = [
                        box_info.size[0] - box_info.pivot[0],
                        box_info.size[1] - box_info.pivot[1],
                        box_info.size[2] - box_info.pivot[2],
                    ];
                    let corners = [
                        project_radar(vec3_mul_mat4([bmax[0], bmax[1], bmin[2]], &mat)),
                        project_radar(vec3_mul_mat4([bmax[0], bmax[1], bmax[2]], &mat)),
                        project_radar(vec3_mul_mat4([bmin[0], bmax[1], bmin[2]], &mat)),
                        project_radar(vec3_mul_mat4([bmin[0], bmax[1], bmax[2]], &mat)),
                    ];
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            r_vert(corners[0][0], corners[0][1], 0.2, 0.5, rc.color, 0.0, 0.0),
                            r_vert(corners[2][0], corners[2][1], 0.2, 0.5, rc.color, 1.0, 1.0),
                            r_vert(corners[1][0], corners[1][1], 0.2, 0.5, rc.color, 1.0, 0.0),
                            r_vert(corners[3][0], corners[3][1], 0.2, 0.5, rc.color, 0.0, 1.0),
                        ],
                    });
                }

                // Dynamic collision items on radar.
                for ri in &self.radar_items {
                    let Some(item_box) =
                        ctx.radar_item_boxes.iter().find(|b| b.object == ri.object)
                    else {
                        continue;
                    };
                    let mat = mat4_mul_affine(&item_box.matrix, &inv_m);
                    let bmin = item_box.bbox_min;
                    let bmax = item_box.bbox_max;
                    let corners = [
                        project_radar(vec3_mul_mat4([bmax[0], bmax[1], bmin[2]], &mat)),
                        project_radar(vec3_mul_mat4([bmax[0], bmax[1], bmax[2]], &mat)),
                        project_radar(vec3_mul_mat4([bmin[0], bmax[1], bmin[2]], &mat)),
                        project_radar(vec3_mul_mat4([bmin[0], bmax[1], bmax[2]], &mat)),
                    ];
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            r_vert(corners[0][0], corners[0][1], 0.2, 0.5, ri.color, 0.0, 0.0),
                            r_vert(corners[2][0], corners[2][1], 0.2, 0.5, ri.color, 1.0, 1.0),
                            r_vert(corners[1][0], corners[1][1], 0.2, 0.5, ri.color, 1.0, 0.0),
                            r_vert(corners[3][0], corners[3][1], 0.2, 0.5, ri.color, 0.0, 1.0),
                        ],
                    });
                }

                // Compass destination red cross on radar.
                if (self.show_flags & INDF_COMPASS) != 0 && self.compass_destination_present {
                    if let Some(dest_pos) = ctx.compass_dest_pos {
                        let p = project_radar(vec3_mul_mat4(dest_pos, &inv_m));
                        let arm = sx * 5.0;
                        ops.push(HudDrawOp::DrawPrimitive {
                            primitive: HudPrimitiveType::LineList,
                            primitive_count: 2,
                            verts: vec![
                                r_vert(p[0] - arm, p[1], 0.2, 0.5, 0xffff_0000, 0.0, 0.0),
                                r_vert(p[0] + arm + 1.0, p[1], 0.2, 0.5, 0xffff_0000, 1.0, 0.0),
                                r_vert(p[0], p[1] - arm, 0.2, 0.5, 0xffff_0000, 1.0, 1.0),
                                r_vert(p[0], p[1] + arm + 1.0, 0.2, 0.5, 0xffff_0000, 0.0, 1.0),
                            ],
                        });
                    }
                }

                // Road edges on radar (both required, closed loop).
                if self.radar_left_edge.len() >= 2 && self.radar_right_edge.len() >= 2 {
                    for edge in [&self.radar_left_edge, &self.radar_right_edge] {
                        let mut line_verts = Vec::with_capacity(edge.len() + 1);
                        for &node in edge.iter().chain(core::iter::once(&edge[0])) {
                            let p = project_radar(vec3_mul_mat4(node, &inv_m));
                            line_verts.push(r_vert(p[0], p[1], 0.2, 0.5, 0x7fff_ff7f, 0.0, 0.0));
                        }
                        ops.push(HudDrawOp::DrawPrimitive {
                            primitive: HudPrimitiveType::LineStrip,
                            primitive_count: (line_verts.len() - 1) as u32,
                            verts: line_verts,
                        });
                    }
                }

                ops.push(HudDrawOp::SetViewport(ctx.viewport));
                ops.push(HudDrawOp::SetUseZBuffer(false));
            }

            // 7b. Compass (`INDF_COMPASS`).
            if (self.show_flags & INDF_COMPASS) != 0 && self.compass_destination_present {
                if let Some(dest_pos) = ctx.compass_dest_pos {
                    let dir = [
                        dest_pos[0] - ctx.camera_pos[0],
                        0.0,
                        dest_pos[2] - ctx.camera_pos[2],
                    ];
                    let cam_dir = [ctx.camera_dir[0], 0.0, ctx.camera_dir[2]];
                    let mut angle = angle_between_vec3(dir, cam_dir);
                    let side_dot = cam_dir[0] * dir[2] - cam_dir[2] * dir[0];
                    if side_dot > 0.0 {
                        angle = -angle;
                    }
                    let pos = [left_x, self.screen_edges[0][1]];
                    let size = [sx * 50.0, sy * 50.0];
                    ops.push(HudDrawOp::SetTexture(
                        self.hud_textures.texture_int2.clone(),
                    ));
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            TlVertex::colored_point(
                                pos[0],
                                pos[1],
                                0xffff_ffff,
                                187.0 / 256.0,
                                172.0 / 256.0,
                            ),
                            TlVertex::colored_point(
                                pos[0] + size[0],
                                pos[1],
                                0xffff_ffff,
                                255.0 / 256.0,
                                172.0 / 256.0,
                            ),
                            TlVertex::colored_point(
                                pos[0],
                                pos[1] + size[1],
                                0xffff_ffff,
                                187.0 / 256.0,
                                241.0 / 256.0,
                            ),
                            TlVertex::colored_point(
                                pos[0] + size[0],
                                pos[1] + size[1],
                                0xffff_ffff,
                                255.0 / 256.0,
                                241.0 / 256.0,
                            ),
                        ],
                    });
                    let center = [pos[0] + size[0] * 0.5, pos[1] + size[1] * 0.5];
                    let (s, c) = angle.sin_cos();
                    let along = [s * sx, -c * sx];
                    let across = [c * sx, s * sx];
                    let p0 = [
                        center[0] - along[0] * 20.0 + across[0] * 5.0,
                        center[1] - along[1] * 20.0 + across[1] * 5.0,
                    ];
                    let p1 = [
                        center[0] - along[0] * 20.0 - across[0] * 5.0,
                        center[1] - along[1] * 20.0 - across[1] * 5.0,
                    ];
                    let p2 = [
                        center[0] + along[0] * 20.0 + across[0] * 5.0,
                        center[1] + along[1] * 20.0 + across[1] * 5.0,
                    ];
                    let p3 = [
                        center[0] + along[0] * 20.0 - across[0] * 5.0,
                        center[1] + along[1] * 20.0 - across[1] * 5.0,
                    ];
                    ops.push(HudDrawOp::SetTexture(self.hud_textures.texture_int.clone()));
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleStrip,
                        primitive_count: 2,
                        verts: vec![
                            TlVertex::colored_point(
                                p0[0],
                                p0[1],
                                0xffff_ffff,
                                12.0 / 256.0,
                                212.0 / 256.0,
                            ),
                            TlVertex::colored_point(
                                p1[0],
                                p1[1],
                                0xffff_ffff,
                                12.0 / 256.0,
                                228.0 / 256.0,
                            ),
                            TlVertex::colored_point(
                                p2[0],
                                p2[1],
                                0xffff_ffff,
                                252.0 / 256.0,
                                212.0 / 256.0,
                            ),
                            TlVertex::colored_point(
                                p3[0],
                                p3[1],
                                0xffff_ffff,
                                252.0 / 256.0,
                                228.0 / 256.0,
                            ),
                        ],
                    });
                }
            }

            // 7c. City map (`INDF_MAP && map_enabled`).
            if (self.show_flags & INDF_MAP) != 0 && self.map_enabled {
                let (raw_dir, raw_pos) = match (ctx.player_car_dir, ctx.player_car_pos) {
                    (Some(d), Some(p)) => (d, p),
                    _ => (ctx.camera_dir, ctx.camera_pos),
                };
                let world_to_map = |p: [f32; 3]| -> [f32; 2] {
                    [p[0] * 0.00022986 + 0.7346424, p[2] * -0.00050728 + 0.470246]
                };
                let player_map_raw = world_to_map(raw_pos);
                let dir = normalize_vec3([raw_dir[0], 0.0, raw_dir[2]]);
                let mut map_pos = player_map_raw;
                let mut inside = true;
                if map_pos[0] < 0.0 {
                    map_pos[0] = 0.0;
                    inside = false;
                }
                if map_pos[1] < 0.0 {
                    map_pos[1] = 0.0;
                    inside = false;
                }
                if map_pos[0] > 1.0 {
                    map_pos[0] = 1.0;
                    inside = false;
                }
                if map_pos[1] > 1.0 {
                    map_pos[1] = 1.0;
                    inside = false;
                }
                let mut corner = [map_pos[0] - 0.2, map_pos[1] - 0.275];
                if corner[0] < 0.0 {
                    corner[0] = 0.0;
                }
                if corner[1] < 0.0 {
                    corner[1] = 0.0;
                }
                if corner[0] + 0.4 > 1.0 {
                    corner[0] = 1.0 - 0.4;
                }
                if corner[1] + 0.55 > 1.0 {
                    corner[1] = 1.0 - 0.55;
                }
                let size = [right_x - left_x, right_y - self.screen_edges[0][1]];
                let tl = [
                    left_x + size[0] * 0.1,
                    self.screen_edges[0][1] + size[1] * 0.13,
                ];
                let br = [
                    left_x + size[0] * 0.9,
                    self.screen_edges[0][1] + size[1] * 0.87,
                ];
                ops.push(HudDrawOp::SetTexture(self.hud_textures.texture_map.clone()));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(tl[0], tl[1], 0x7fff_ffff, corner[0], corner[1]),
                        TlVertex::colored_point(
                            br[0],
                            tl[1],
                            0x7fff_ffff,
                            corner[0] + 0.4,
                            corner[1],
                        ),
                        TlVertex::colored_point(
                            tl[0],
                            br[1],
                            0x7fff_ffff,
                            corner[0],
                            corner[1] + 0.55,
                        ),
                        TlVertex::colored_point(
                            br[0],
                            br[1],
                            0x7fff_ffff,
                            corner[0] + 0.4,
                            corner[1] + 0.55,
                        ),
                    ],
                });
                let bk = |x, y, u, v| TlVertex::colored_point(x, y, 0xff00_0000, u, v);
                ops.push(HudDrawOp::SetTexture(None));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::LineStrip,
                    primitive_count: 9,
                    verts: vec![
                        bk(tl[0] - 1.0, tl[1] - 1.0, 0.0, 0.0),
                        bk(tl[0] - 1.0, br[1], 0.0, 1.0),
                        bk(br[0], br[1], 1.0, 1.0),
                        bk(br[0], tl[1] - 1.0, 1.0, 0.0),
                        bk(tl[0] - 1.0, tl[1] - 1.0, 0.0, 0.0),
                        bk(tl[0] - 2.0, tl[1] - 2.0, 0.0, 0.0),
                        bk(tl[0] - 2.0, br[1] + 1.0, 0.0, 1.0),
                        bk(br[0] + 1.0, br[1] + 1.0, 1.0, 1.0),
                        bk(br[0] + 1.0, tl[1] - 2.0, 1.0, 0.0),
                        bk(tl[0] - 2.0, tl[1] - 2.0, 0.0, 0.0),
                    ],
                });
                if inside {
                    let a = [dir[0] * (sy * 8.0), -dir[2] * (sy * 8.0)];
                    let b = [dir[2] * (sy * 5.0), dir[0] * (sy * 5.0)];
                    let c = [
                        left_x
                            + size[0] * 0.5
                            + (map_pos[0] - corner[0] - 0.2) * size[0] * (0.8 / 0.4),
                        self.screen_edges[0][1]
                            + size[1] * 0.5
                            + (map_pos[1] - corner[1] - 0.275) * size[1] * (0.74 / 0.55),
                    ];
                    let p0 = [c[0] + b[0] - a[0], c[1] + b[1] - a[1]];
                    let p1 = [c[0] - b[0] - a[0], c[1] - b[1] - a[1]];
                    let p2 = [c[0] + a[0] * 2.0, c[1] + a[1] * 2.0];
                    ops.push(HudDrawOp::SetTexture(None));
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::TriangleList,
                        primitive_count: 1,
                        verts: vec![
                            TlVertex::colored_point(p0[0], p0[1], 0xffff_ff3f, 0.0, 0.0),
                            TlVertex::colored_point(p1[0], p1[1], 0xffff_ff3f, 0.0, 1.0),
                            TlVertex::colored_point(p2[0], p2[1], 0xffff_ff3f, 1.0, 0.0),
                        ],
                    });
                    ops.push(HudDrawOp::SetTexture(None));
                    ops.push(HudDrawOp::DrawPrimitive {
                        primitive: HudPrimitiveType::LineStrip,
                        primitive_count: 3,
                        verts: vec![
                            TlVertex::colored_point(p0[0], p0[1], 0x7f00_0000, 0.0, 0.0),
                            TlVertex::colored_point(p1[0], p1[1], 0x7f00_0000, 0.0, 1.0),
                            TlVertex::colored_point(p2[0], p2[1], 0x7f00_0000, 1.0, 0.0),
                            TlVertex::colored_point(p0[0], p0[1], 0x7f00_0000, 0.0, 0.0),
                        ],
                    });
                } else {
                    ops.push(HudDrawOp::DrawText {
                        text: self.text_out_of_city.clone(),
                        x: left_x + sx * 350.0,
                        y: sy * 290.0,
                        sx: sx * 100.0,
                        sy: sy * 40.0,
                        color: 0xffff_0000,
                        flags: OUTTEXT_CENTER,
                        font: 1,
                        multi_line: false,
                    });
                }
                if (self.show_flags & INDF_COMPASS) != 0 && self.compass_destination_present {
                    if let Some(dest_world) = ctx.compass_dest_pos {
                        let dest = world_to_map(dest_world);
                        let mut clipped = false;
                        let mut e = [
                            (dest[0] - corner[0] - 0.2) * (1.0 / 0.4),
                            (dest[1] - corner[1] - 0.275) * (1.0 / 0.55),
                        ];
                        if e[0].is_finite() && e[1].is_finite() {
                            if e[0] < -0.5 {
                                e[1] *= -0.5 / e[0];
                                e[0] = -0.5;
                                clipped = true;
                            }
                            if e[1] < -0.5 {
                                e[0] *= -0.5 / e[1];
                                e[1] = -0.5;
                                clipped = true;
                            }
                            if e[0] > 0.5 {
                                e[1] *= 0.5 / e[0];
                                e[0] = 0.5;
                                clipped = true;
                            }
                            if e[1] > 0.5 {
                                e[0] *= 0.5 / e[1];
                                e[1] = 0.5;
                                clipped = true;
                            }
                        }
                        let m = [
                            left_x + size[0] * 0.5 + e[0] * size[0] * 0.8,
                            self.screen_edges[0][1] + size[1] * 0.5 + e[1] * size[1] * 0.74,
                        ];
                        if !clipped {
                            let r = sy * 10.0;
                            ops.push(HudDrawOp::SetTexture(
                                self.hud_textures.texture_int2.clone(),
                            ));
                            ops.push(HudDrawOp::DrawPrimitive {
                                primitive: HudPrimitiveType::TriangleStrip,
                                primitive_count: 2,
                                verts: vec![
                                    TlVertex::colored_point(
                                        m[0] - r,
                                        m[1] - r,
                                        0xbfff_ffff,
                                        64.0 / 256.0,
                                        116.0 / 256.0,
                                    ),
                                    TlVertex::colored_point(
                                        m[0] + r,
                                        m[1] - r,
                                        0xbfff_ffff,
                                        91.0 / 256.0,
                                        116.0 / 256.0,
                                    ),
                                    TlVertex::colored_point(
                                        m[0] - r,
                                        m[1] + r,
                                        0xbfff_ffff,
                                        64.0 / 256.0,
                                        143.0 / 256.0,
                                    ),
                                    TlVertex::colored_point(
                                        m[0] + r,
                                        m[1] + r,
                                        0xbfff_ffff,
                                        91.0 / 256.0,
                                        143.0 / 256.0,
                                    ),
                                ],
                            });
                        } else {
                            let arrow_dir = normalize_vec3([
                                dest[0] - player_map_raw[0],
                                0.0,
                                dest[1] - player_map_raw[1],
                            ]);
                            let a = [arrow_dir[0] * (sy * 8.0), arrow_dir[2] * (sy * 8.0)];
                            let b = [arrow_dir[2] * (sy * 5.0), -arrow_dir[0] * (sy * 5.0)];
                            let q0 = [m[0] - b[0] - a[0], m[1] - b[1] - a[1]];
                            let q1 = [m[0] + b[0] - a[0], m[1] + b[1] - a[1]];
                            let q2 = [m[0] + a[0] * 2.0, m[1] + a[1] * 2.0];
                            ops.push(HudDrawOp::SetTexture(None));
                            ops.push(HudDrawOp::DrawPrimitive {
                                primitive: HudPrimitiveType::TriangleList,
                                primitive_count: 1,
                                verts: vec![
                                    TlVertex::colored_point(q0[0], q0[1], 0xff40_aef9, 0.0, 0.0),
                                    TlVertex::colored_point(q1[0], q1[1], 0xff40_aef9, 0.0, 1.0),
                                    TlVertex::colored_point(q2[0], q2[1], 0xff40_aef9, 1.0, 0.0),
                                ],
                            });
                            ops.push(HudDrawOp::SetTexture(None));
                            ops.push(HudDrawOp::DrawPrimitive {
                                primitive: HudPrimitiveType::LineStrip,
                                primitive_count: 3,
                                verts: vec![
                                    TlVertex::colored_point(q0[0], q0[1], 0x7f00_0000, 0.0, 0.0),
                                    TlVertex::colored_point(q1[0], q1[1], 0x7f00_0000, 0.0, 1.0),
                                    TlVertex::colored_point(q2[0], q2[1], 0x7f00_0000, 1.0, 0.0),
                                    TlVertex::colored_point(q0[0], q0[1], 0x7f00_0000, 0.0, 0.0),
                                ],
                            });
                        }
                    }
                }
            }

            // 7d. Race start lights (`INDF_RACE_START`).
            if (self.show_flags & INDF_RACE_START) != 0 {
                for &(flag, time_val) in &[
                    (self.race_start_flag, self.race_start_time),
                    (self.race_start_flag_last, self.race_start_last_time),
                ] {
                    if flag < 10 {
                        let color = (clamped_alpha_u32(time_val) << 24) | 0x00ff_ffff;
                        let sw = 256.0 * sx * time_val;
                        let sh = 256.0 * sy * time_val;
                        let px = left_x + 400.0 * sx - sw * 0.5;
                        let py = self.screen_edges[0][1] + 20.0 * sy;
                        let u = if (flag & 1) != 0 { 0.5 } else { 0.0 };
                        let v = if (flag & 2) != 0 { 0.5 } else { 0.0 };
                        ops.push(HudDrawOp::SetTexture(
                            self.hud_textures.texture_race_start.clone(),
                        ));
                        ops.push(HudDrawOp::DrawPrimitive {
                            primitive: HudPrimitiveType::TriangleStrip,
                            primitive_count: 2,
                            verts: vec![
                                TlVertex::colored_point(px, py, color, u, v),
                                TlVertex::colored_point(px + sw, py, color, u + 0.5, v),
                                TlVertex::colored_point(px, py + sh, color, u, v + 0.5),
                                TlVertex::colored_point(px + sw, py + sh, color, u + 0.5, v + 0.5),
                            ],
                        });
                    }
                }
            }

            // 7e. Race telemetry texts (`INDF_RACE`).
            if (self.show_flags & INDF_RACE) != 0 {
                let x = left_x + sx * 780.0;
                let h = sy * 30.0;
                for (row_idx, text) in [
                    &self.race_time,
                    &self.race_lap_time,
                    &self.race_best_time,
                    &self.race_position,
                    &self.race_laps,
                ]
                .iter()
                .enumerate()
                {
                    ops.push(HudDrawOp::DrawText {
                        text: (*text).clone(),
                        x,
                        y: h * (row_idx + 1) as f32,
                        sx: 10.0,
                        sy: h,
                        color: 0xffff_ffff,
                        flags: OUTTEXT_RIGHT,
                        font: 1,
                        multi_line: false,
                    });
                }
            }

            // 7f. Race flash text (`INDF_RACE_FLASH`).
            if (self.show_flags & INDF_RACE_FLASH) != 0 {
                let px = left_x + 390.0 * sx;
                let py = self.screen_edges[0][1] + 150.0 * sy;
                let alpha = clamped_alpha_u32(self.race_flash_alpha);
                ops.push(HudDrawOp::DrawText {
                    text: self.race_flash_text.clone(),
                    x: px,
                    y: py,
                    sx: 20.0,
                    sy: sy * 30.0,
                    color: (alpha << 24) | 0x00ff_ffff,
                    flags: OUTTEXT_CENTER | OUTTEXT_UNKNOWN_20,
                    font: 0,
                    multi_line: true,
                });
            }

            // 7g. Race wrong-way icon (`INDF_RACE_WRONG`).
            if (self.show_flags & INDF_RACE_WRONG) != 0 {
                let px = left_x + 272.0 * sx;
                let py = self.screen_edges[0][1] + 100.0 * sy;
                let sw = 256.0 * sx;
                let sh = 128.0 * sy;
                ops.push(HudDrawOp::SetTexture(
                    self.hud_textures.texture_race_wrong.clone(),
                ));
                ops.push(HudDrawOp::DrawPrimitive {
                    primitive: HudPrimitiveType::TriangleStrip,
                    primitive_count: 2,
                    verts: vec![
                        TlVertex::colored_point(px, py, 0x7fff_ffff, 0.0, 0.0),
                        TlVertex::colored_point(px + sw, py, 0x7fff_ffff, 1.0, 0.0),
                        TlVertex::colored_point(px, py + sh, 0x7fff_ffff, 0.0, 1.0),
                        TlVertex::colored_point(px + sw, py + sh, 0x7fff_ffff, 1.0, 1.0),
                    ],
                });
            }
        }

        // 8. Top-right logo (when any non-menu flag is set and logo texture exists).
        if (self.show_flags & !INDF_MENU) != 0 && self.hud_textures.texture_logo.is_some() {
            let px = 687.0 * sx;
            let py = 20.0 * sy;
            let sw = 93.0 * sx;
            let sh = 128.0 * sy;
            ops.push(HudDrawOp::SetTexture(
                self.hud_textures.texture_logo.clone(),
            ));
            ops.push(HudDrawOp::DrawPrimitive {
                primitive: HudPrimitiveType::TriangleStrip,
                primitive_count: 2,
                verts: vec![
                    TlVertex::colored_point(px, py, 0xffff_ffff, 0.0, 0.0),
                    TlVertex::colored_point(px + sw, py, 0xffff_ffff, 1.0, 0.0),
                    TlVertex::colored_point(px, py + sh, 0xffff_ffff, 0.0, 1.0),
                    TlVertex::colored_point(px + sw, py + sh, 0xffff_ffff, 1.0, 1.0),
                ],
            });
        }

        // 9. Fullscreen fade quad (`INDF_FADE`).
        if (self.show_flags & INDF_FADE) != 0 {
            let color = self.fade_color;
            ops.push(HudDrawOp::SetTexture(if self.fade_texture_present {
                Some("fade_texture".to_string())
            } else {
                None
            }));
            ops.push(HudDrawOp::DrawPrimitive {
                primitive: HudPrimitiveType::TriangleStrip,
                primitive_count: 2,
                verts: vec![
                    TlVertex::colored_point(0.0, 0.0, color, 0.0, 0.0),
                    TlVertex::colored_point(self.screen_size[0] + 1.0, 0.0, color, 1.0, 0.0),
                    TlVertex::colored_point(0.0, self.screen_size[1] + 1.0, color, 0.0, 1.0),
                    TlVertex::colored_point(
                        self.screen_size[0] + 1.0,
                        self.screen_size[1] + 1.0,
                        color,
                        1.0,
                        1.0,
                    ),
                ],
            });
        }

        // 10. Bottom-centered subtitles.
        if (self.show_flags & INDF_MENU) == 0 && !self.subtitles.is_empty() && ctx.subtitles_enabled
        {
            let x = if self.parhelia_layout == ParheliaLayout::Dual {
                self.hud_size[0] * 0.5
            } else {
                self.screen_size[0] * 0.5
            };
            let mut y = sy * 550.0;
            let h = sy * 22.0;
            for line in self.subtitles.iter().rev() {
                if line.hidden == 0 {
                    ops.push(HudDrawOp::DrawText {
                        text: line.text.clone(),
                        x: x - 10.0,
                        y,
                        sx: 20.0,
                        sy: h,
                        color: 0xffff_ffff,
                        flags: OUTTEXT_CENTER,
                        font: 0,
                        multi_line: false,
                    });
                    y -= h;
                }
            }
        }

        // 11. Intro subtitles.
        for sub in &self.intro_subtitles {
            let alpha = clamped_alpha_u32(sub.alpha_out.min(sub.alpha_in));
            ops.push(HudDrawOp::DrawText {
                text: sub.text.clone(),
                x: sub.x * sx + left_x,
                y: sub.y * sy,
                sx: 0.0,
                sy: sub.size * sy,
                color: (alpha << 24) | 0x00ff_ffff,
                flags: 0,
                font: 0,
                multi_line: false,
            });
        }

        ops.push(HudDrawOp::SetUseZBuffer(true));
        HudDrawList { ops }
    }

    // Typed accessors for the wired surface.
    pub fn show_flags(&self) -> u32 {
        self.show_flags
    }
    pub fn show_flags_stack_depth(&self) -> usize {
        self.show_flags_stack.len()
    }
    pub fn dial_asset(&self) -> Option<&'static str> {
        self.dial_asset
    }
    pub fn icons_asset(&self) -> Option<&'static str> {
        self.icons_asset
    }
    pub fn map_texture_present(&self) -> bool {
        self.map_texture_present
    }
    pub fn timer_hms(&self) -> (u32, u32, u32) {
        (self.timer_hour, self.timer_minute, self.timer_second)
    }
    pub fn timer_interval_ms(&self) -> u32 {
        self.timer_interval_ms
    }
    pub fn timer_interval_fractions(&self) -> (f32, f32) {
        (self.timer_interval_minute, self.timer_interval_second)
    }
    pub fn timer_hands_invalid(&self) -> bool {
        self.timer_hands_invalid
    }
    pub fn tachometer_values(&self) -> (f32, f32, f32) {
        (
            self.tach_speed_value,
            self.tach_revs_value,
            self.tach_fuel_value,
        )
    }
    pub fn gear_column(&self) -> f32 {
        self.gear_column
    }
    pub fn gearing_mode(&self) -> bool {
        self.gearing_mode
    }
    pub fn fuel_low(&self) -> bool {
        self.fuel_low
    }
    pub fn fuel_light_phase(&self) -> f32 {
        self.fuel_light_phase
    }
    pub fn lives(&self) -> u32 {
        self.lives
    }
    pub fn lives_text(&self) -> &str {
        &self.lives_text
    }
    pub fn ammo(&self) -> (u32, u32) {
        (self.ammo, self.ammo_spare)
    }
    pub fn ammo_text(&self) -> &str {
        &self.ammo_text
    }
    pub fn accuracy(&self) -> f32 {
        self.accuracy
    }
    pub fn wingman_name(&self, wingman: usize) -> Option<u32> {
        self.wingman_names.get(wingman).copied()
    }
    pub fn wingman_lives(&self, wingman: usize) -> Option<u32> {
        self.wingman_lives.get(wingman).copied()
    }
    pub fn compass_destination_present(&self) -> bool {
        self.compass_destination_present
    }
    pub fn console_count(&self) -> u32 {
        self.console_count
    }
    pub fn console_first(&self) -> u32 {
        self.console_first
    }
    pub fn thief_indicator(&self) -> f32 {
        self.thief_indicator
    }
    pub fn overlay(&self) -> (f32, u32, Option<&[u8]>, bool, bool) {
        (
            self.overlay_fade,
            self.overlay_color,
            self.overlay_name.as_deref(),
            self.overlay_texture_requested,
            self.overlay_opaque,
        )
    }
    /// Test staging of one radar car row without the colour's alpha.
    #[cfg(test)]
    pub(crate) fn stage_radar_car(
        &mut self,
        car: crate::script_scheduler::ActorReferenceId,
        color: u32,
    ) {
        self.radar_cars.push(RadarCar { car, color });
    }

    /// The radar car rows in order.
    pub fn radar_cars(&self) -> &[RadarCar] {
        &self.radar_cars
    }

    pub fn radar_car_count(&self) -> usize {
        self.radar_cars.len()
    }
    /// The radar object rows in order.
    pub fn radar_items(&self) -> &[RadarItem] {
        &self.radar_items
    }
    pub fn radar_item_count(&self) -> usize {
        self.radar_items.len()
    }
    pub fn radar_player_car(&self) -> Option<crate::script_scheduler::ActorReferenceId> {
        self.radar_player_car
    }
    pub fn radar_scale(&self) -> f32 {
        self.radar_scale
    }
    pub fn radar_edges(&self) -> (&[[f32; 3]], &[[f32; 3]]) {
        (&self.radar_left_edge, &self.radar_right_edge)
    }
    pub fn race_start(&self) -> (u32, u32, f32, f32) {
        (
            self.race_start_flag_last,
            self.race_start_flag,
            self.race_start_last_time,
            self.race_start_time,
        )
    }
    pub fn bonus_count(&self) -> i32 {
        self.bonus_count
    }
    pub fn bonus_text(&self) -> Option<&str> {
        self.bonus_text.as_deref()
    }
    pub fn symbol(&self) -> (u32, i32) {
        (self.symbol_index, self.symbol_color)
    }
    pub fn progress(&self) -> f32 {
        self.progress
    }
    pub fn map_enabled(&self) -> bool {
        self.map_enabled
    }
    pub fn parhelia_center(&self) -> bool {
        self.parhelia_center
    }
    pub fn parhelia_layout(&self) -> ParheliaLayout {
        self.parhelia_layout
    }
    pub fn layout(&self) -> ([f32; 2], [f32; 2], [f32; 2], [f32; 2]) {
        (
            self.screen_size,
            self.screen_scale,
            self.hud_size,
            self.hud_scale,
        )
    }
    pub fn screen_edges(&self) -> [[f32; 2]; 2] {
        self.screen_edges
    }
    pub fn dial_positions(&self) -> ([f32; 2], [f32; 2], [f32; 2], [f32; 2]) {
        (
            self.tachometer_pos,
            self.revs_pos,
            self.timer_pos,
            self.screen_center,
        )
    }
    pub fn widescreen_ratio(&self) -> f32 {
        self.widescreen_ratio
    }
    pub fn widescreen_state(&self) -> (bool, u32, u32, u32) {
        (
            self.widescreen_on,
            self.widescreen_time,
            self.widescreen_length,
            self.widescreen_color,
        )
    }
    pub fn widescreen_verts(&self) -> &[TlVertex; WIDESCREEN_VERTS] {
        &self.widescreen_verts
    }
    pub fn intro_subtitles(&self) -> &[IntroSubtitle] {
        &self.intro_subtitles
    }
    pub fn intro_subtitles_waiting(&self) -> &[IntroSubtitleWaiting] {
        &self.intro_subtitles_waiting
    }
    pub fn mission_help(&self) -> &[MissionHelpLine] {
        &self.mission_help
    }
    pub fn console_lines(&self) -> &[ConsoleLine; CONSOLE_LINES] {
        &self.console_lines
    }
    pub fn crew_quads(&self) -> u32 {
        self.crew_quads
    }
    pub fn crew_times(&self) -> &[f32; MAX_CREW_QUADS] {
        &self.crew_times
    }
    pub fn crew_verts(&self) -> &[TlVertex; MAX_CREW_QUADS * 6] {
        &self.crew_verts
    }
    pub fn refulling_indicator(&self) -> f32 {
        self.refulling_indicator
    }
    pub fn subtitles(&self) -> &[MissionHelpLine] {
        &self.subtitles
    }
    pub fn race_time(&self) -> &str {
        &self.race_time
    }
    pub fn race_lap_time(&self) -> &str {
        &self.race_lap_time
    }
    pub fn race_best_time(&self) -> &str {
        &self.race_best_time
    }
    pub fn race_position(&self) -> &str {
        &self.race_position
    }
    pub fn race_laps(&self) -> &str {
        &self.race_laps
    }
    pub fn race_flash_text_value(&self) -> &str {
        &self.race_flash_text
    }
    pub fn race_flash_alpha(&self) -> f32 {
        self.race_flash_alpha
    }
    pub fn play_time(&self) -> u32 {
        self.play_time
    }
    pub fn panel_icon_alpha(&self) -> u32 {
        self.panel_icon_alpha
    }
    pub fn display_column(&self) -> f32 {
        self.display_column
    }
    pub fn car_damage(&self) -> f32 {
        self.car_damage
    }
    pub fn set_car_damage(&mut self, value: f32) {
        self.car_damage = value;
    }
    pub fn set_text_out_of_city(&mut self, text: &str) {
        self.text_out_of_city = text.to_string();
    }
    pub fn hud_textures(&self) -> &IndicatorTextureSlots {
        &self.hud_textures
    }
    pub fn font_texture_name(&self, font: usize) -> Option<&str> {
        self.font_textures.get(font).and_then(|s| s.as_deref())
    }
    pub fn timer_interval_num_verts(&self) -> u32 {
        self.timer_interval_num_verts
    }
}

/// Non-HUD capability requested from the indicator-scoped load/save adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndicatorsEffectError {
    Unavailable(&'static str),
    Assets(String),
}

impl std::fmt::Display for IndicatorsEffectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IndicatorsEffectError::Unavailable(what) => {
                write!(f, "indicators load/save adapter cannot provide {what}")
            }
            IndicatorsEffectError::Assets(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for IndicatorsEffectError {}

/// Partial `LoadSaveEffects` adapter. Create can reach the asset prefix, but
/// cannot complete ResetValues. Destroy releases the represented startup slots.
/// Other uncomposed capabilities report unavailable rather than succeeding.
pub struct IndicatorsLoadSave<'a> {
    state: &'a mut IndicatorsState,
    display: Option<(u32, u32)>,
    assets: Option<(&'a mut MenuDrawResources, &'a mut dyn MenuFontMetricsSource)>,
}

impl<'a> IndicatorsLoadSave<'a> {
    pub fn new(state: &'a mut IndicatorsState) -> Self {
        Self {
            state,
            display: None,
            assets: None,
        }
    }

    pub fn with_assets(
        mut self,
        resources: &'a mut MenuDrawResources,
        metrics: &'a mut dyn MenuFontMetricsSource,
    ) -> Self {
        self.assets = Some((resources, metrics));
        self
    }

    pub fn with_display(mut self, screen_sx: u32, screen_sy: u32) -> Self {
        self.display = Some((screen_sx, screen_sy));
        self
    }
}

impl LoadSaveEffects for IndicatorsLoadSave<'_> {
    type Error = IndicatorsEffectError;

    fn all_default(
        &mut self,
        _profile: &mut super::game_loadsave_lifecycle::ProfileState,
        _settings: &mut Option<super::game_loadsave_lifecycle::ProfileSettings>,
    ) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("profile defaults"))
    }

    fn create_indicators(&mut self) -> Result<(), Self::Error> {
        let (resources, metrics) =
            self.assets
                .as_mut()
                .ok_or(IndicatorsEffectError::Unavailable(
                    "canonical indicator texture/font owner",
                ))?;
        resources
            .create_indicator_assets(*metrics)
            .map_err(IndicatorsEffectError::Assets)?;
        Err(IndicatorsEffectError::Unavailable(
            "complete Indicators::ResetValues",
        ))
    }

    fn resolution_changed(&mut self) -> Result<(), Self::Error> {
        match self.display {
            Some((sx, sy)) => {
                self.state.resolution_changed(sx, sy);
                Ok(())
            }
            None => Err(IndicatorsEffectError::Unavailable("display dimensions")),
        }
    }

    fn clear_indicator_slot_40a4(&mut self) -> Result<(), Self::Error> {
        self.state.clear_flags_slot();
        Ok(())
    }

    fn enumerate_profiles(
        &mut self,
        _profile: &mut super::game_loadsave_lifecycle::ProfileState,
    ) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("profile enumeration"))
    }

    fn null_timer(&mut self) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("timer nulling"))
    }

    fn open_menu_mission(&mut self) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("menu mission"))
    }

    fn execute_profile_select(&mut self) -> Result<i32, Self::Error> {
        Err(IndicatorsEffectError::Unavailable("profile selection"))
    }

    fn profile_load(
        &mut self,
        _profile: &mut super::game_loadsave_lifecycle::ProfileState,
        _settings: &mut Option<super::game_loadsave_lifecycle::ProfileSettings>,
    ) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("profile load"))
    }

    fn profile_save(
        &mut self,
        _profile: &super::game_loadsave_lifecycle::ProfileState,
    ) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("profile save"))
    }

    fn destroy_indicators(&mut self) -> Result<(), Self::Error> {
        let (resources, _) = self
            .assets
            .as_mut()
            .ok_or(IndicatorsEffectError::Unavailable(
                "canonical indicator texture/font owner",
            ))?;
        resources
            .destroy_indicator_assets()
            .map_err(IndicatorsEffectError::Assets)
    }

    fn unload_text(&mut self) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("text unload"))
    }

    fn close_car_database(&mut self) -> Result<(), Self::Error> {
        Err(IndicatorsEffectError::Unavailable("car database"))
    }
}

/// `C_game::Init` HUD-step failure over the indicator adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndicatorsInitError {
    pub step: InitStep,
    pub detail: &'static str,
}

impl std::fmt::Display for IndicatorsInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.step, self.detail)
    }
}

impl std::error::Error for IndicatorsInitError {}

/// `InitOperations` over the live HUD owner for exactly the two
/// indicator-owned steps: `IndicatorsGameInit` runs the `GameInit` texture
/// plan (`game/mission/game.cpp:334`), `PlayerHud` runs the clamp/accuracy
/// body (`game/mission/game.cpp:937-947`). All other steps report the step
/// they refuse, preserving native stop-at-first-unowned-step order.
pub struct IndicatorsInit<'a> {
    pub state: &'a mut IndicatorsState,
    pub night_mission: bool,
    pub speedometer_mph: bool,
    pub player_energy_fraction: Option<f32>,
}

impl InitOperations for IndicatorsInit<'_> {
    type Error = IndicatorsInitError;

    fn execute(&mut self, step: InitStep) -> Result<(), Self::Error> {
        match step {
            InitStep::IndicatorsGameInit => {
                let plan = IndicatorsState::game_init_texture_plan(
                    self.night_mission,
                    self.speedometer_mph,
                );
                self.state.apply_game_init_texture_plan(plan);
                Ok(())
            }
            InitStep::PlayerHud => {
                self.state.apply_player_hud(self.player_energy_fraction);
                Ok(())
            }
            _ => Err(IndicatorsInitError {
                step,
                detail: "not an indicator-owned init step",
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn staged_clock() -> TimerClock {
        TimerClock {
            hour: 13,
            minute: 30,
            second: 45,
        }
    }

    fn approx(left: f32, right: f32) -> bool {
        (left - right).abs() <= 1e-3
    }

    #[test]
    fn flag_inline_semantics_match_header() {
        let mut state = IndicatorsState::constructed(staged_clock());
        assert_eq!(state.show_flags(), 0);
        state.set_flags(INDF_PLAYER | INDF_TIMER);
        assert!(state.is_shown(INDF_PLAYER));
        assert!(!state.is_shown(INDF_CROSSHAIR));
        state.add_flags(INDF_CROSSHAIR);
        assert!(state.is_shown(INDF_CROSSHAIR));
        state.remove_flags(INDF_TIMER);
        assert!(!state.is_shown(INDF_TIMER));
        // Push/pop nest exactly like the vector at 0x40a8.
        assert_eq!(state.push_flags(), INDF_PLAYER | INDF_CROSSHAIR);
        state.set_flags(INDF_MENU);
        assert_eq!(state.pop_flags(), INDF_PLAYER | INDF_CROSSHAIR);
        assert_eq!(state.show_flags_stack_depth(), 0);
        // Empty pop keeps the flags (native size check).
        assert_eq!(state.pop_flags(), INDF_PLAYER | INDF_CROSSHAIR);
        // Load/save slot clear is a direct zero store.
        state.add_flags(INDF_FADE);
        state.clear_flags_slot();
        assert_eq!(state.show_flags(), 0);
    }

    #[test]
    fn reset_values_matches_native_order_and_defaults() {
        let state = IndicatorsState::constructed(staged_clock());
        assert_eq!(state.show_flags(), 0);
        assert_eq!(state.show_flags_stack_depth(), 0);
        assert_eq!(state.timer_hms(), (13, 30, 45));
        assert!(state.timer_hands_invalid());
        assert_eq!(state.timer_interval_ms(), 130_000);
        assert_eq!(state.timer_get_interval(), 130);
        let (minute, second) = state.timer_interval_fractions();
        assert!(approx(minute, 32.0 / 60.0));
        assert!(approx(second, 55.0 / 60.0));
        assert_eq!(state.gear_column(), 0.0);
        assert!(!state.gearing_mode());
        assert_eq!(state.tachometer_values(), (0.0, 0.0, 0.0));
        // Native fuel 0 with revs 0 ends low with phase 0.
        assert!(state.fuel_low());
        assert_eq!(state.fuel_light_phase(), 0.0);
        assert_eq!(state.lives(), 100);
        assert_eq!(state.lives_text(), "100");
        assert_eq!(state.ammo(), (16, 30));
        assert_eq!(state.ammo_text(), "16/30");
        assert_eq!(state.accuracy(), 1.0);
        for wingman in 0..MAX_WINGMEN {
            assert_eq!(state.wingman_name(wingman), Some(0));
            assert_eq!(state.wingman_lives(wingman), Some(100));
        }
        assert!(!state.compass_destination_present());
        assert_eq!(state.thief_indicator(), 0.5);
        assert_eq!((state.console_first(), state.console_count()), (0, 0));
        assert_eq!(state.radar_player_car(), None);
        assert_eq!(state.radar_car_count(), 0);
        assert_eq!(state.radar_item_count(), 0);
        assert_eq!(state.radar_scale(), 0.9);
        assert_eq!(state.symbol(), (0, -1));
        assert!(!state.map_enabled());
        assert!(!state.parhelia_center());
        assert_eq!(state.bonus_count(), BONUS_NONE);
        assert_eq!(state.bonus_text(), None);
        let (fade, color, name, requested, opaque) = state.overlay();
        assert_eq!((fade, color, requested, opaque), (0.0, 0, false, false));
        assert_eq!(name, None);
        // Top bits of the flag word stay clear.
        assert_eq!(state.show_flags() & 0xffff_0000, 0);
    }

    #[test]
    fn game_init_plan_selects_native_asset_names() {
        assert_eq!(
            IndicatorsState::game_init_texture_plan(false, false),
            GameInitTexturePlan {
                dial_asset: "2int.tga",
                icons_asset: "2intauto.tga",
            }
        );
        assert_eq!(
            IndicatorsState::game_init_texture_plan(false, true).dial_asset,
            "2intmph.tga"
        );
        assert_eq!(
            IndicatorsState::game_init_texture_plan(true, false),
            GameInitTexturePlan {
                dial_asset: "2intnoc.tga",
                icons_asset: "2intauton.tga",
            }
        );
        assert_eq!(
            IndicatorsState::game_init_texture_plan(true, true).dial_asset,
            "2intnocmph.tga"
        );
        let mut state = IndicatorsState::constructed(staged_clock());
        let plan = IndicatorsState::game_init_texture_plan(true, true);
        state.apply_game_init_texture_plan(plan);
        assert_eq!(state.dial_asset(), Some("2intnocmph.tga"));
        assert_eq!(state.icons_asset(), Some("2intauton.tga"));
    }

    #[test]
    fn game_init_reads_the_live_night_flag_and_profile_speedometer() {
        use crate::game_housekeeping::GameInlineState;
        use crate::game_loadsave_lifecycle::{LoadSaveProgress, ProfileSettings};
        let mut game = GameInlineState::default();
        let mut load_save = LoadSaveProgress::default();
        let mut state = IndicatorsState::constructed(staged_clock());
        // The constructor-zero options were never set by the profile
        // intake: nothing is stored.
        assert!(state.game_init(&game, &load_save).is_err());
        assert_eq!((state.dial_asset(), state.icons_asset()), (None, None));
        for (night, mph, dial, icons) in [
            (false, false, "2int.tga", "2intauto.tga"),
            (false, true, "2intmph.tga", "2intauto.tga"),
            (true, false, "2intnoc.tga", "2intauton.tga"),
            (true, true, "2intnocmph.tga", "2intauton.tga"),
        ] {
            game.set_night_mission(night);
            load_save.settings = Some(ProfileSettings {
                speedometer_mph: mph,
            });
            state.game_init(&game, &load_save).unwrap();
            assert_eq!(
                (state.dial_asset(), state.icons_asset()),
                (Some(dial), Some(icons))
            );
        }
        // A later GameInit replaces the textures from the live reads.
        game.set_night_mission(false);
        state.game_init(&game, &load_save).unwrap();
        assert_eq!(state.dial_asset(), Some("2intmph.tga"));
        // Unset options stop before the store: the previous dial stays.
        load_save.settings = None;
        game.set_night_mission(true);
        assert!(state.game_init(&game, &load_save).is_err());
        assert_eq!(state.dial_asset(), Some("2intmph.tga"));
        assert_eq!(state.icons_asset(), Some("2intauto.tga"));
    }

    #[test]
    fn game_done_clears_map_edges_bonus_and_interval() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.map_texture_present = true;
        state.stage_radar_edge(RadarEdgeSide::Left, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        state.stage_bonus_text("staged");
        state.game_done();
        assert!(!state.map_texture_present());
        assert!(state.radar_edges().0.is_empty() && state.radar_edges().1.is_empty());
        assert_eq!(state.bonus_count(), BONUS_NONE);
        assert_eq!(state.bonus_text(), None);
        assert_eq!(state.timer_get_interval(), 0);
        // The hiding case stores 0xff, not the passed flag
        // (g_indicators.cpp:1387-1394: RACE_START_DONE/NONE arm assigns
        // race_start_flag = 0xff).
        assert_eq!(state.race_start().1, 0xff);
        assert!(!state.is_shown(INDF_RACE_START));
        // Dial textures survive GameDone on the PC path.
        state.apply_game_init_texture_plan(IndicatorsState::game_init_texture_plan(false, false));
        state.game_done();
        assert_eq!(state.dial_asset(), Some("2int.tga"));
    }

    #[test]
    fn player_hud_matches_game_cpp_clamp_body() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_TIMER | INDF_RADAR);
        state.apply_player_hud(Some(0.755));
        // SetFlags(4): exact store, not a union.
        assert_eq!(state.show_flags(), INDF_PLAYER);
        // (int)(0.755 * 100) truncates to 75.
        assert_eq!(state.lives(), 75);
        assert_eq!(state.lives_text(), "75");
        assert_eq!(state.accuracy(), 1.0);
        // Above-max clamps to 100 like the native property clamp.
        state.apply_player_hud(Some(1.2));
        assert_eq!(state.lives(), 100);
        // No player stages exactly 100.
        state.apply_player_hud(None);
        assert_eq!(state.lives(), 100);
        assert_eq!(state.show_flags(), INDF_PLAYER);
    }

    #[test]
    fn tachometer_values_convert_and_flag_fuel() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(800, 600);
        // 10 m/s shows 36 km/h up to host f32 rounding of the 3.6 factor.
        state.tachometr_set_values(10.0, 0.5, 0.5, 1234.0);
        let (speed, revs, fuel) = state.tachometer_values();
        assert!(approx(speed, 36.0));
        assert_eq!((revs, fuel), (0.5, 0.5));
        assert!(!state.fuel_low());
        state.tachometr_set_gear(3, true);
        assert_eq!(state.gear_column(), 33.0);
        assert!(state.gearing_mode());
        // Below 2% fuel with stopped revs zeroes the light phase.
        state.tachometr_set_values(0.0, 0.005, 0.015, 0.0);
        assert!(state.fuel_low());
        assert_eq!(state.fuel_light_phase(), 0.0);
    }

    #[test]
    fn map_enable_stores_flag() {
        // GAME 0x5f9d10 C_indicators::MapEnable: plain flag store.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.map_enable(true);
        assert!(state.map_enabled());
        state.map_enable(false);
        assert!(!state.map_enabled());
    }

    #[test]
    fn wingman_guards_reject_out_of_range() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.player_set_wingman_name(2, 0xf);
        state.player_set_wingman_lives(3, 42);
        assert_eq!(state.wingman_name(2), Some(0x7));
        assert_eq!(state.wingman_lives(3), Some(42));
        state.player_set_wingman_name(4, 1);
        state.player_set_wingman_lives(9, 1);
        assert_eq!(state.wingman_name(4), None);
        assert_eq!(state.wingman_lives(9), None);
        assert_eq!(state.wingman_name(0), Some(0));
    }

    #[test]
    fn lives_ammo_text_uses_signed_format() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.player_set_lives(7);
        state.player_set_ammo(3, 12);
        assert_eq!(state.lives_text(), "7");
        assert_eq!(state.ammo_text(), "3/12");
    }

    #[test]
    fn race_start_flag_rotates_history() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.race_set_start_flag(0);
        assert!(state.is_shown(INDF_RACE_START));
        assert_eq!(state.race_start(), (0xff, 0, 1.0, 1.0));
        state.race_set_start_flag(2);
        assert_eq!(state.race_start(), (0, 2, 1.0, 1.0));
        state.race_set_start_flag(RACE_START_NONE);
        assert!(!state.is_shown(INDF_RACE_START));
        assert_eq!(state.race_start().1, 0xff);
        state.race_set_start_flag(RACE_START_DONE);
        assert!(!state.is_shown(INDF_RACE_START));
    }

    #[test]
    fn sniper_swap_matches_camera_arms() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_CROSSHAIR | INDF_PLAYER);
        state.apply_camera_begin_sniper();
        assert!(!state.is_shown(INDF_CROSSHAIR));
        assert!(state.is_shown(INDF_SNIPER));
        assert!(state.is_shown(INDF_PLAYER));
        state.apply_camera_end_sniper();
        assert!(state.is_shown(INDF_CROSSHAIR));
        assert!(!state.is_shown(INDF_SNIPER));
    }

    #[test]
    fn recorder_close_clears_hud_subset() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_CUTSCENE | INDF_PLAYER);
        state.set_overlay_fade(0.5, 0x112233);
        state.set_overlay_texture(Some(b"shot.tga"), true, false);
        state.set_parhelia_center(true);
        state.apply_recorder_close();
        let (fade, color, name, requested, opaque) = state.overlay();
        assert_eq!((fade, color, requested, opaque), (0.0, 0, false, false));
        assert_eq!(name, None);
        assert!(!state.parhelia_center());
        assert!(!state.is_shown(INDF_CUTSCENE));
        assert!(state.is_shown(INDF_PLAYER));
    }

    #[test]
    fn overlay_texture_identity_matches_pointer_semantics() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_overlay_texture(Some(b"shot.tga"), true, false);
        assert!(state.overlay().3);
        // Same pointer without reload keeps the texture (native early-out).
        state.set_overlay_texture(Some(b"shot.tga"), false, false);
        assert!(state.overlay().3);
        assert!(state.overlay().4);
        // Reload forces the release path.
        state.set_overlay_texture(Some(b"shot.tga"), false, true);
        assert!(state.overlay().3);
        assert!(!state.overlay().4);
        // NULL clears and forces opaque off.
        state.set_overlay_texture(None, true, false);
        assert_eq!(state.overlay(), (0.0, 0, None, false, false));
    }

    #[test]
    fn symbol_alpha_follows_native_conversion() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_symbol(2, 0.5);
        // (uint)(0.5 * 255) truncates to 127.
        assert_eq!(state.symbol(), (2, 0x7fffffffu32 as i32));
        state.set_symbol(1, 2.0);
        assert_eq!(state.symbol().1, 0xffffffffu32 as i32);
        state.set_symbol(3, 0.0);
        assert_eq!(state.symbol(), (3, 0x00ffffff));
        state.set_progress(0.25);
        assert_eq!(state.progress(), 0.25);
    }

    #[test]
    fn fade_dark_reads_flag_word() {
        let mut state = IndicatorsState::constructed(staged_clock());
        assert!(!state.fade_in_out_is_dark());
        state.add_flags(INDF_FADE);
        assert!(state.fade_in_out_is_dark());
    }

    #[test]
    fn radar_remove_matches_first_row_only() {
        let mut state = IndicatorsState::constructed(staged_clock());
        let car = crate::script_scheduler::ActorReferenceId::from_existing(7);
        let other = crate::script_scheduler::ActorReferenceId::from_existing(9);
        state.radar_cars.push(RadarCar { car, color: 1 });
        state.radar_cars.push(RadarCar { car, color: 2 });
        assert!(state.radar_remove_car(car));
        assert_eq!(state.radar_car_count(), 1);
        assert!(!state.radar_remove_car(other));
        // RadarClear keeps staged road edges (native only clears cars/items).
        state.stage_radar_edge(RadarEdgeSide::Right, vec![[0.0; 3], [1.0; 3]]);
        state.radar_clear();
        assert_eq!(state.radar_car_count(), 0);
        assert_eq!(state.radar_edges().1.len(), 2);
        // Below two nodes stages nothing, like the native count check.
        state.stage_radar_edge(RadarEdgeSide::Left, vec![[0.0; 3]]);
        assert!(state.radar_edges().0.is_empty());
    }

    #[test]
    fn resolution_changed_layout_matches_native_branches() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(800, 600);
        assert_eq!(state.parhelia_layout(), ParheliaLayout::None);
        let (size, scale, hud, _) = state.layout();
        for (got, want) in [size, scale, hud]
            .iter()
            .zip([[800.0, 600.0], [1.0, 1.0], [800.0, 600.0]].iter())
        {
            assert!(approx(got[0], want[0]) && approx(got[1], want[1]));
        }
        let (tacho, revs, timer, center) = state.dial_positions();
        for (got, want) in [tacho, revs, timer, center].iter().zip(
            [
                [611.0, 411.0],
                [552.0, 516.0],
                [694.0, 20.0],
                [400.0, 300.0],
            ]
            .iter(),
        ) {
            assert!(approx(got[0], want[0]) && approx(got[1], want[1]));
        }
        // Dual: wider than 2:1, HUD on the halved screen.
        state.resolution_changed(1700, 600);
        assert_eq!(state.parhelia_layout(), ParheliaLayout::Dual);
        let (_, scale, hud, _) = state.layout();
        assert!(approx(scale[0], 1700.0 / 1600.0) && approx(scale[1], 1.0));
        assert!(approx(hud[0], 850.0));
        // Triple: wider than 3:1, integer-division middle-screen edges.
        state.resolution_changed(2500, 600);
        assert_eq!(state.parhelia_layout(), ParheliaLayout::Triple);
        assert_eq!(state.screen_edges(), [[833.0, 0.0], [1666.0, 600.0]]);
        let (_, scale, hud, _) = state.layout();
        assert!(approx(scale[0], 2500.0 / 2400.0));
        assert!(approx(hud[0], 2500.0 / 3.0));
    }

    #[test]
    fn needle_corners_match_f64_reference_and_clamp() {
        // 60 km/h on the 240 scale: t = 0.25, angle = 283.5 degrees.
        let got = compute_needle_corners(&TACHOMETER_DEF_SPEED, 60.0, [0.0, 0.0], [1.0, 1.0]);
        let angle = (283.5f64).to_radians();
        let (s, c) = angle.sin_cos();
        let expect = |along: f64, across: f64| {
            [
                (90.5 + c * across + s * along) as f32,
                (91.5 + s * across - c * along) as f32,
            ]
        };
        for (got, want) in [
            (got.tip_right, expect(80.0, 0.9)),
            (got.tail_right, expect(-10.0, 1.8)),
            (got.tip_left, expect(80.0, -0.9)),
            (got.tail_left, expect(-10.0, -1.8)),
        ] {
            assert!(approx(got[0], want[0]) && approx(got[1], want[1]));
        }
        // Out-of-scale values clamp to the scale ends.
        let hi = compute_needle_corners(&TACHOMETER_DEF_SPEED, 999.0, [0.0, 0.0], [1.0, 1.0]);
        let full = compute_needle_corners(&TACHOMETER_DEF_SPEED, 240.0, [0.0, 0.0], [1.0, 1.0]);
        assert_eq!(hi, full);
        let lo = compute_needle_corners(&TACHOMETER_DEF_SPEED, -5.0, [0.0, 0.0], [1.0, 1.0]);
        let zero = compute_needle_corners(&TACHOMETER_DEF_SPEED, 0.0, [0.0, 0.0], [1.0, 1.0]);
        assert_eq!(lo, zero);
        // Vertex order and texture coordinates match the native writes.
        let verts = fill_needle_vertices(&got, 0xff74130d);
        assert_eq!((verts[4], verts[5]), (verts[2], verts[1]));
        assert_eq!(
            (verts[0].u, verts[0].v, verts[1].u, verts[2].v, verts[3].u),
            (0.0, 0.0, 1.0, 1.0, 1.0)
        );
        assert!(verts
            .iter()
            .all(|v| v.z == 0.0 && v.rhw == 1.0 && v.color == 0xff74130d));
    }

    #[test]
    fn rect_and_diamond_vertices_match_native_writes() {
        let mut rect = [TlVertex::colored_point(0.0, 0.0, 0, 0.0, 0.0); 6];
        set_rect_vertices([10.0, 20.0], [30.0, 40.0], 0.1, 0.2, 0.3, 0.4, 7, &mut rect);
        assert_eq!((rect[0].x, rect[0].y), (10.0, 20.0));
        assert_eq!((rect[1].x, rect[3].x, rect[3].y), (40.0, 40.0, 60.0));
        assert_eq!((rect[4], rect[5]), (rect[2], rect[1]));
        let mut diamond = [TlVertex::colored_point(0.0, 0.0, 0, 0.0, 0.0); 6];
        set_diamond_vertices(
            [10.0, 20.0],
            [3.0, 4.0],
            0.1,
            0.2,
            0.3,
            0.4,
            9,
            &mut diamond,
        );
        assert_eq!((diamond[0].x, diamond[0].y), (7.0, 20.0));
        assert_eq!((diamond[1].x, diamond[1].y), (10.0, 16.0));
        assert_eq!((diamond[2].x, diamond[2].y), (10.0, 24.0));
        assert_eq!((diamond[3].x, diamond[3].y), (13.0, 20.0));
        assert_eq!((diamond[4], diamond[5]), (diamond[2], diamond[1]));
    }

    #[test]
    fn language_stages_get_language_convention() {
        let mut state = IndicatorsState::constructed(staged_clock());
        assert_eq!(state.get_language(), 0);
        state.set_language_from_table(*b"en\0\0");
        assert_eq!(state.get_language(), 0x6e65);
    }

    #[test]
    fn loadsave_adapter_drives_hud_calls_and_refuses_others() {
        use crate::game_controls::ControlBinding;
        use crate::game_loadsave_controls::ProfileBindings;
        use crate::game_loadsave_lifecycle::{FreerideProfile, LoadSaveEffects, ProfileState};
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER);
        let empty = ControlBinding {
            half: 0,
            device: 0,
            code: 0,
            joystick_index: 0,
        };
        let mut profile = ProfileState {
            init_flag: false,
            freeride_profile: FreerideProfile {
                freeride_enabled: 0,
                race_cars: 0,
                freeride_cars: 0,
            },
            unknown_9c: 0,
            camera_setting: 0,
            bindings: ProfileBindings::from_rows(
                [empty; crate::game_loadsave_controls::PROFILE_CONTROL_COUNT],
            ),
            profiles: Vec::new(),
        };
        let mut adapter = IndicatorsLoadSave::new(&mut state).with_display(800, 600);
        assert_eq!(
            adapter.create_indicators(),
            Err(IndicatorsEffectError::Unavailable(
                "canonical indicator texture/font owner"
            ))
        );
        adapter.resolution_changed().unwrap();
        assert_eq!(adapter.state.show_flags(), INDF_PLAYER);
        adapter.clear_indicator_slot_40a4().unwrap();
        assert_eq!(adapter.state.show_flags(), 0);
        let mut settings = None;
        assert!(adapter.all_default(&mut profile, &mut settings).is_err());
        assert_eq!(settings, None);
        assert!(adapter.null_timer().is_err());
        assert!(adapter.profile_save(&profile).is_err());
        assert_eq!(
            adapter.destroy_indicators(),
            Err(IndicatorsEffectError::Unavailable(
                "canonical indicator texture/font owner"
            ))
        );
        // Without staged dimensions the resolution step refuses.
        let mut bare = IndicatorsLoadSave::new(adapter.state);
        assert!(bare.resolution_changed().is_err());
    }

    #[test]
    fn init_adapter_runs_hud_steps_in_native_order() {
        let mut state = IndicatorsState::constructed(staged_clock());
        let mut ops = IndicatorsInit {
            state: &mut state,
            night_mission: true,
            speedometer_mph: false,
            player_energy_fraction: Some(0.5),
        };
        ops.execute(InitStep::IndicatorsGameInit).unwrap();
        assert_eq!(ops.state.dial_asset(), Some("2intnoc.tga"));
        ops.execute(InitStep::PlayerHud).unwrap();
        assert_eq!(ops.state.show_flags(), INDF_PLAYER);
        assert_eq!(ops.state.lives(), 50);
        let error = ops.execute(InitStep::PoliceBeginShift).unwrap_err();
        assert_eq!(error.step, InitStep::PoliceBeginShift);
    }

    #[test]
    fn timer_interval_zero_wraps_from_current_clock() {
        let mut state = IndicatorsState::constructed(staged_clock());
        // GameDone calls TimerSetInterval(0): fractions derive from 13:30:45.
        state.game_done();
        let (minute, second) = state.timer_interval_fractions();
        assert!(approx(minute, 30.0 / 60.0));
        assert!(approx(second, 45.0 / 60.0));
        // Past a whole turn the minute hand wraps once.
        state.timer_set_time(0, 59, 0);
        state.timer_set_interval(120);
        let (minute, _) = state.timer_interval_fractions();
        assert!(approx(minute, 1.0 / 60.0));
    }

    #[test]
    fn compass_map_and_parhelia_stage_presence_only() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_compass_destination(true);
        state.map_enable(true);
        state.set_parhelia_center(true);
        assert!(state.compass_destination_present());
        assert!(state.map_enabled());
        assert!(state.parhelia_center());
        state.set_compass_destination(false);
        assert!(!state.compass_destination_present());
    }
    #[test]
    fn pin_set_flags_is_plain_store_at_40a4() {
        // GAME 0x47a070: MOV [ECX+0x40a4],EAX — exact store, not a union.
        // REA ev subagent-batch-1.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER);
        state.set_flags(INDF_TIMER);
        assert_eq!(state.show_flags(), INDF_TIMER);
        assert!(!state.is_shown(INDF_PLAYER));
    }
    #[test]
    fn pin_add_flags_unions_bits() {
        // GAME 0x47a080: OR over [ECX+0x40a4].
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER);
        state.add_flags(INDF_TIMER | INDF_CROSSHAIR);
        assert_eq!(
            state.show_flags(),
            INDF_PLAYER | INDF_TIMER | INDF_CROSSHAIR
        );
        state.add_flags(0);
        assert_eq!(
            state.show_flags(),
            INDF_PLAYER | INDF_TIMER | INDF_CROSSHAIR
        );
    }
    #[test]
    fn pin_remove_flags_clears_only_masked_bits() {
        // GAME 0x47a0a0: NOT then AND over [ECX+0x40a4].
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER | INDF_TIMER | INDF_CROSSHAIR);
        state.remove_flags(INDF_TIMER);
        assert_eq!(state.show_flags(), INDF_PLAYER | INDF_CROSSHAIR);
        state.remove_flags(0);
        assert_eq!(state.show_flags(), INDF_PLAYER | INDF_CROSSHAIR);
        state.remove_flags(0xffff_ffff);
        assert_eq!(state.show_flags(), 0);
    }
    #[test]
    fn pin_is_shown_tests_nonzero_intersection() {
        // GAME 0x47a0c0: TEST + SETNZ — any shared bit suffices.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER);
        assert!(state.is_shown(INDF_PLAYER | INDF_TIMER));
        assert!(!state.is_shown(INDF_TIMER | INDF_CROSSHAIR));
        assert!(!state.is_shown(0));
    }
    #[test]
    fn pin_push_flags_stacks_and_returns_current() {
        // GAME 0x47a0e0: vector push at [ECX+0x40a8], returns show_flags.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER | INDF_TIMER);
        assert_eq!(state.push_flags(), INDF_PLAYER | INDF_TIMER);
        state.set_flags(INDF_MENU);
        assert_eq!(state.push_flags(), INDF_MENU);
        assert_eq!(state.show_flags_stack_depth(), 2);
    }
    #[test]
    fn pin_pop_flags_restores_or_keeps_on_empty() {
        // GAME 0x47a2a0: guarded pop; empty stack returns show_flags unchanged.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_flags(INDF_PLAYER);
        state.push_flags();
        state.set_flags(INDF_MENU);
        assert_eq!(state.pop_flags(), INDF_PLAYER);
        assert_eq!(state.show_flags_stack_depth(), 0);
        state.set_flags(INDF_TIMER);
        assert_eq!(state.pop_flags(), INDF_TIMER);
    }
    #[test]
    fn pin_set_symbol_alpha_truncates_and_clamps() {
        // GAME 0x47a300: FMUL 255.0, __ftol, CMP 0xff clamp, SHL 24, OR 0xffffff.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_symbol(2, 0.5);
        assert_eq!(state.symbol(), (2, 0x7fffffff));
        state.set_symbol(1, 1.0);
        assert_eq!(state.symbol(), (1, 0xffffffffu32 as i32));
        state.set_symbol(3, 2.0);
        assert_eq!(state.symbol().1, 0xffffffffu32 as i32);
        state.set_symbol(4, 0.0);
        assert_eq!(state.symbol(), (4, 0x00ffffff));
    }
    #[test]
    fn pin_set_progress_stores_value_verbatim() {
        // GAME 0x47a340: MOV [ECX+0x46e8],EAX — no scaling or clamp.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.set_progress(0.25);
        assert_eq!(state.progress(), 0.25);
        state.set_progress(1.5);
        assert_eq!(state.progress(), 1.5);
    }

    #[test]
    fn rva_1f75f0_timer_get_time_writes_stored_hms() {
        // GAME VA 0x5f75f0 (RVA 0x1f75f0): three plain member stores, in
        // hour/minute/second order.
        let state = IndicatorsState::constructed(staged_clock());
        let (mut hour, mut minute, mut second) = (0, 0, 0);
        state.timer_get_time(&mut hour, &mut minute, &mut second);
        assert_eq!((hour, minute, second), (13, 30, 45));
        assert_eq!((hour, minute, second), state.timer_hms());
    }

    fn make_text_db(entries: &[(u32, &str)]) -> crate::text_database::TextDatabase {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        let mut offset = 8 + entries.len() * 8;
        for &(id, text) in entries {
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&(offset as u32).to_le_bytes());
            offset += text.len() + 1;
        }
        for &(_, text) in entries {
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
        }
        let mut db = crate::text_database::TextDatabase::new();
        assert!(db.load_from_bytes(&bytes));
        db
    }

    fn make_uniform_font_metrics(char_width: f32, tracking: f32) -> lhr_assets::FontMetrics {
        let glyphs = (0..256)
            .map(|i| lhr_assets::FontGlyph {
                u_left: 0.0,
                v_top: 0.0,
                u_right: 0.1,
                width: if i == b' ' as usize { 0.0 } else { char_width },
            })
            .collect();
        lhr_assets::FontMetrics {
            raw_header: [0; 28],
            height_scale: 1.0,
            width_scale: 1.0,
            uv_height: 0.1,
            tracking,
            baseline: 0.0,
            glyphs,
        }
    }

    fn identity_translation() -> [u16; 256] {
        let mut table = [0u16; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = i as u16;
        }
        table
    }

    #[test]
    fn rva_1f9480_intro_subtitles_add_queues_present_ids_with_atoi_times() {
        // GAME VA 0x5f9480 (RVA 0x1f9480): queues waiting entries for present
        // ids in [first..=last], parsing leading decimal delay via atoi.
        let db = make_text_db(&[
            (10, "1500,3000,50,80,C~Opening"),
            (12, "  4200,2000,10,20,L~Next"),
            (13, "nonnumeric~ZeroDelay"),
        ]);
        let mut state = IndicatorsState::constructed(staged_clock());
        state.intro_subtitles_add(10, 14, &db);
        assert_eq!(
            state.intro_subtitles_waiting(),
            &[
                IntroSubtitleWaiting { id: 10, time: 1500 },
                IntroSubtitleWaiting { id: 12, time: 4200 },
                IntroSubtitleWaiting { id: 13, time: 0 },
            ]
        );
        // Empty range (first > last) leaves queue unchanged.
        state.intro_subtitles_add(20, 15, &db);
        assert_eq!(state.intro_subtitles_waiting().len(), 3);
        // IntroSubtitlesClear empties both waiting and active vectors.
        state.clear_intro_subtitle_slots();
        assert!(state.intro_subtitles_waiting().is_empty());
    }

    #[test]
    fn rva_1f9690_intro_subtitles_add_simple_centers_text_for_four_seconds() {
        // GAME VA 0x5f9690 (RVA 0x1f9690): 25px centered at (400, 300),
        // alpha_out = 0.0, alpha_in = 4.0; missing id is a no-op.
        let db = make_text_db(&[(7, "ABCD")]);
        let metrics = make_uniform_font_metrics(0.5, 0.0);
        let trans = identity_translation();
        let font0 = crate::menu_text_drawing::MenuFont {
            index: 0,
            metrics: &metrics,
            translation: &trans,
        };
        let mut state = IndicatorsState::constructed(staged_clock());
        state.intro_subtitles_add_simple(999, &db, Some(font0));
        assert!(state.intro_subtitles().is_empty());
        state.intro_subtitles_add_simple(7, &db, Some(font0));
        // 4 chars * (25.0 * 0.5) = 50.0 width -> x = 400.0 - 25.0 = 375.0, y = 300.0 - 12.5 = 287.5.
        assert_eq!(state.intro_subtitles().len(), 1);
        let sub = &state.intro_subtitles()[0];
        assert!(approx(sub.x, 375.0));
        assert!(approx(sub.y, 287.5));
        assert_eq!(sub.size, 25.0);
        assert_eq!(sub.text, "ABCD");
        assert_eq!((sub.alpha_in, sub.alpha_out), (4.0, 0.0));
    }

    #[test]
    fn rva_1f99b0_1f9a00_1f9ce0_mission_help_add_set_time_and_clear() {
        // GAME VA 0x5f9a00 (MissionHelpAdd), 0x5f9ce0 (MissionHelpSetTime),
        // 0x5f99b0 (MissionHelpClear).
        let db = make_text_db(&[(3, "Alpha beta~Gamma delta epsilon")]);
        let metrics = make_uniform_font_metrics(1.0, 0.0);
        let trans = identity_translation();
        let font0 = crate::menu_text_drawing::MenuFont {
            index: 0,
            metrics: &metrics,
            translation: &trans,
        };
        let mut state = IndicatorsState::constructed(staged_clock());
        // Small width forces word-wrap after '~' and spaces:
        // screen_sy = 600 -> scale = 1.0 -> size = 22.0; hud_size.x = 300 -> max_width = 270.0 (~12 chars).
        state.resolution_changed(300, 600);
        let returned_time = state.mission_help_add(3, &db, Some(font0));
        // strlen("Alpha beta~Gamma delta epsilon") = 30 -> 30 * 40 + 2500 = 3700 ms.
        assert_eq!(returned_time, 3700);
        assert!(state.is_shown(INDF_MISSION_HELP));
        assert_eq!(
            state.mission_help(),
            &[
                MissionHelpLine {
                    text: "Alpha beta".to_string(),
                    hidden: 0,
                    alpha: 3700,
                },
                MissionHelpLine {
                    text: "Gamma delta".to_string(),
                    hidden: 0,
                    alpha: 3700,
                },
                MissionHelpLine {
                    text: "epsilon".to_string(),
                    hidden: 0,
                    alpha: 3700,
                },
            ]
        );
        // MissionHelpSetTime updates every line's alpha.
        state.mission_help_set_time(5000);
        assert!(state.mission_help().iter().all(|l| l.alpha == 5000));
        // MissionHelpClear empties the list.
        state.mission_help_clear();
        assert!(state.mission_help().is_empty());
    }

    #[test]
    fn rva_1f9de0_console_add_text_by_id_forwards_present_text_only() {
        // GAME VA 0x5f9de0 (RVA 0x1f9de0): GetTextOrNULL -> ConsoleAddText.
        let db = make_text_db(&[(5, "Game saved")]);
        let mut state = IndicatorsState::constructed(staged_clock());
        state.console_add_text_by_id(99, 0x1234_5678, &db);
        assert_eq!(state.console_count(), 0);
        state.console_add_text_by_id(5, 0xff11_2233, &db);
        assert_eq!(state.console_count(), 1);
        assert_eq!(state.console_first(), 0);
        assert_eq!(
            state.console_lines()[0],
            ConsoleLine {
                text: "Game saved".to_string(),
                color: 0x0011_2233,
                time: 5.0,
            }
        );
    }

    #[test]
    fn rva_1fa300_widescreen_set_on_immediate_and_timed_transitions() {
        // GAME VA 0x5fa300 (RVA 0x1fa300): immediate on paints 12 black verts,
        // immediate off clears INDF_WIDESCREEN, timed starts transition.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(800, 600);
        state.set_widescreen_ratio(0.5);
        assert!(state
            .widescreen_verts()
            .iter()
            .all(|v| v.color == 0xaf00_00ff));

        // Immediate ON: opaque black across all 12 vertices + INDF_WIDESCREEN.
        state.widescreen_set_on(true, 0);
        assert!(state.is_shown(INDF_WIDESCREEN));
        assert_eq!(state.widescreen_state(), (true, 0, 0, 0xff00_0000));
        assert!(state
            .widescreen_verts()
            .iter()
            .all(|v| v.color == 0xff00_0000));

        // Immediate OFF: clears INDF_WIDESCREEN.
        state.widescreen_set_on(false, 0);
        assert!(!state.is_shown(INDF_WIDESCREEN));
        assert_eq!(state.widescreen_state(), (false, 0, 0, 0));

        // Timed ON: sets INDF_WIDESCREEN and ticks alpha up to 0xff.
        state.widescreen_set_on(true, 1000);
        assert!(state.is_shown(INDF_WIDESCREEN));
        assert_eq!(state.widescreen_state(), (true, 1000, 1000, 0));
        state.tick_widescreen(500);
        assert_eq!(state.widescreen_state(), (true, 500, 1000, 0x7f00_0000));
        assert!(state
            .widescreen_verts()
            .iter()
            .all(|v| v.color == 0x7f00_0000));
        state.tick_widescreen(500);
        assert_eq!(state.widescreen_state(), (true, 0, 1000, 0xff00_0000));
        assert!(state.is_shown(INDF_WIDESCREEN));

        // Timed OFF: fades down and clears INDF_WIDESCREEN on completion.
        state.widescreen_set_on(false, 400);
        state.tick_widescreen(100);
        assert_eq!(state.widescreen_state().3 >> 24, 191);
        state.tick_widescreen(300);
        assert!(!state.is_shown(INDF_WIDESCREEN));
    }

    #[test]
    fn rva_1fa370_fade_to_dark_runs_over_its_time_and_stays_opaque() {
        let mut state = IndicatorsState::constructed(staged_clock());
        assert!(state.fade_in_out_get_state());
        state.fade_in_out(true, 1000, 0x0012_3456);
        assert!(state.fade_in_out_is_dark());
        assert!(!state.fade_in_out_get_state());
        // A quarter elapsed: 750 ms left of 1000, alpha (1 - 0.75) * 255.
        state.tick_fade(250);
        assert_eq!(state.fade_color(), 0x3f12_3456);
        state.tick_fade(750);
        assert_eq!(state.fade_color(), 0xff12_3456);
        assert!(state.fade_in_out_is_dark());
        assert!(state.fade_in_out_get_state());
    }

    #[test]
    fn rva_1fa3e0_fade_back_ends_by_removing_the_flag() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.fade_in_out(false, 400, 0);
        state.tick_fade(100);
        // 300 of 400 left: alpha 0.75 * 255.
        assert_eq!(state.fade_color() >> 24, 191);
        assert!(!state.fade_in_out_get_state());
        state.tick_fade(400);
        assert!(!state.fade_in_out_is_dark());
        assert!(state.fade_in_out_get_state());
        // Without time: dark is opaque at once, back clears at once.
        state.fade_in_out(true, 0, 0x10);
        assert_eq!(state.fade_color(), 0xff00_0010);
        assert!(state.fade_in_out_is_dark());
        state.fade_in_out(false, 0, 0);
        assert!(!state.fade_in_out_is_dark());
    }

    #[test]
    fn rva_1f9d50_console_add_text_rings_wraps_and_truncates() {
        // GAME VA 0x5f9d50 (RVA 0x1f9d50): NULL ignored, ring buffer of 5,
        // color masked to 0xffffff, capped at 0x40 bytes, lifetime 5.0s.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.console_add_text(None, 0xffaa_bbcc);
        assert_eq!(state.console_count(), 0);
        for i in 0..CONSOLE_LINES {
            let msg = format!("line-{i}");
            state.console_add_text(Some(msg.as_bytes()), 0xaa00_0000 | (i as u32));
        }
        assert_eq!((state.console_first(), state.console_count()), (0, 5));
        assert_eq!(state.console_lines()[0].text, "line-0");
        assert_eq!(state.console_lines()[0].color, 0x0000_0000);
        assert_eq!(state.console_lines()[4].color, 0x0000_0004);
        assert_eq!(state.console_lines()[4].time, 5.0);

        // 6th line overwrites slot 0 and advances console_first to 1.
        let long = [b'X'; 80];
        state.console_add_text(Some(&long), 0xffff_1234);
        assert_eq!((state.console_first(), state.console_count()), (1, 5));
        assert_eq!(state.console_lines()[0].text.len(), CONSOLE_LINE_MAX_LEN);
        assert_eq!(state.console_lines()[0].color, 0x00ff_1234);
    }

    #[test]
    fn rva_1fa510_radar_add_car_appends_or_recolours() {
        // GAME VA 0x5fa510 (RVA 0x1fa510), G_IndicatorsClass::RadarAddCar.
        use crate::script_scheduler::ActorReferenceId;
        let mut state = IndicatorsState::constructed(staged_clock());
        let a = ActorReferenceId::from_existing(7);
        let b = ActorReferenceId::from_existing(8);
        state.radar_add_car(None, 0x123456);
        assert_eq!(state.radar_car_count(), 0);
        state.radar_add_car(Some(a), 0x123456);
        state.radar_add_car(Some(b), 0xffff_ffff);
        assert_eq!(
            state.radar_cars(),
            &[
                RadarCar {
                    car: a,
                    color: 0xff12_3456
                },
                RadarCar {
                    car: b,
                    color: 0xffff_ffff
                }
            ]
        );
        // A car already listed keeps its row and takes the new colour.
        state.radar_add_car(Some(a), 0x00c0_c0c0);
        assert_eq!(state.radar_car_count(), 2);
        assert_eq!(state.radar_cars()[0].car, a);
        assert_eq!(state.radar_cars()[0].color, 0xffc0_c0c0);
        assert_eq!(state.radar_cars()[1].car, b);
    }

    #[test]
    fn rva_1fa500_radar_set_player_car_stores_the_car_as_is() {
        // GAME VA 0x5fa500 (RVA 0x1fa500): a plain store, NULL included;
        // the radar rows are not touched.
        let mut state = IndicatorsState::constructed(staged_clock());
        let car = crate::script_scheduler::ActorReferenceId::from_existing(7);
        state.radar_add_car(Some(car), 0x12_3456);
        state.radar_set_player_car(Some(car));
        assert_eq!(state.radar_player_car(), Some(car));
        assert_eq!(state.radar_car_count(), 1);
        state.radar_set_player_car(None);
        assert_eq!(state.radar_player_car(), None);
        assert_eq!(state.radar_car_count(), 1);
    }

    #[test]
    fn rva_1fa030_thief_indicator_set_value_stores_value() {
        // GAME VA 0x5fa030 (RVA 0x1fa030): stores thief_indicator (+0x4458).
        let mut state = IndicatorsState::constructed(staged_clock());
        assert_eq!(state.thief_indicator(), 0.5);
        state.thief_indicator_set_value(0.9);
        assert_eq!(state.thief_indicator(), 0.9);
        state.thief_indicator_set_value(0.0);
        assert_eq!(state.thief_indicator(), 0.0);
    }

    #[test]
    fn rva_1f9e10_add_blood_splash_gates_level_builds_quad_and_caps_at_ten() {
        // GAME VA 0x5f9e10 (RVA 0x1f9e10): requires blood_level >= 0.9,
        // caps at MAX_CREW_QUADS (10), writes 6-vertex rotated quad + 5.0s time.
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(800, 600);
        // Below 0.9 blood level does nothing.
        assert!(!state.add_blood_splash(100.0, 200.0, 40.0, 0.89, 0));
        assert_eq!(state.crew_quads(), 0);
        assert!(!state.is_shown(INDF_CREW));

        // angle = 0 -> sin = 0, cos = 1 -> ax = 40, ay = 0, bx = 0, by = 40
        // center (100, 200) -> top-left (80, 180), bottom-right (120, 220).
        assert!(state.add_blood_splash(100.0, 200.0, 40.0, 0.9, 0));
        assert_eq!(state.crew_quads(), 1);
        assert!(state.is_shown(INDF_CREW));
        assert_eq!(state.crew_times()[0], 5.0);
        let q = &state.crew_verts()[0..6];
        assert!(approx(q[0].x, 80.0) && approx(q[0].y, 180.0));
        assert!(approx(q[1].x, 120.0) && approx(q[1].y, 180.0));
        assert!(approx(q[2].x, 80.0) && approx(q[2].y, 220.0));
        assert!(approx(q[3].x, 120.0) && approx(q[3].y, 220.0));
        assert_eq!((q[4], q[5]), (q[2], q[1]));
        assert!(q.iter().all(|v| v.color == 0xffff_ffff));

        // Fill remaining 9 slots; 11th splash is rejected.
        for i in 1..MAX_CREW_QUADS {
            assert!(state.add_blood_splash(10.0, 20.0, 10.0, 1.0, (i * 1000) as u16));
        }
        assert_eq!(state.crew_quads(), MAX_CREW_QUADS as u32);
        assert!(!state.add_blood_splash(10.0, 20.0, 10.0, 1.0, 0));
        assert_eq!(state.crew_quads(), MAX_CREW_QUADS as u32);
    }

    #[test]
    fn rva_1fa780_and_1fa990_radar_add_and_remove_object() {
        // GAME VA 0x5fa780 (RadarAddObject) and 0x5fa990 (RadarRemoveObject).
        use crate::game_collision::DynamicCollisionKey;
        use crate::script_scheduler::ActorReferenceId;
        let mut state = IndicatorsState::constructed(staged_clock());
        let actor = ActorReferenceId::from_existing(42);
        let k0 = DynamicCollisionKey::Actor { actor, slot: 0 };
        let k1 = DynamicCollisionKey::Actor { actor, slot: 1 };
        let k2 = DynamicCollisionKey::Actor { actor, slot: 2 };
        // NULL object is a no-op.
        state.radar_add_object(None, 0x00ff_ff00);
        assert_eq!(state.radar_item_count(), 0);
        // Appends with opaque alpha (color | 0xff00_0000).
        state.radar_add_object(Some(k0), 0x00ff_ff00);
        state.radar_add_object(Some(k1), 0x0011_2233);
        state.radar_add_object(Some(k2), 0xffff_ff00);
        assert_eq!(
            state.radar_items(),
            &[
                RadarItem {
                    object: k0,
                    color: 0xffff_ff00,
                },
                RadarItem {
                    object: k1,
                    color: 0xff11_2233,
                },
                RadarItem {
                    object: k2,
                    color: 0xffff_ff00,
                },
            ]
        );
        // Existing object recolours in place without duplicating.
        state.radar_add_object(Some(k1), 0x00ab_cdef);
        assert_eq!(state.radar_item_count(), 3);
        assert_eq!(state.radar_items()[1].color, 0xffab_cdef);
        // Remove preserves order of remaining entries.
        assert!(state.radar_remove_object(k1));
        assert!(!state.radar_remove_object(k1));
        assert_eq!(
            state.radar_items(),
            &[
                RadarItem {
                    object: k0,
                    color: 0xffff_ff00,
                },
                RadarItem {
                    object: k2,
                    color: 0xffff_ff00,
                },
            ]
        );
        // RadarClear empties radar_items too.
        state.radar_clear();
        assert_eq!(state.radar_item_count(), 0);
    }

    fn make_gmf_bytes(char_width: f32, tracking: f32) -> Vec<u8> {
        let mut out = vec![0u8; 28 + 256 * 16];
        out[0..4].copy_from_slice(b"GFnt");
        out[8..12].copy_from_slice(&1.0f32.to_le_bytes()); // height_scale
        out[12..16].copy_from_slice(&1.0f32.to_le_bytes()); // width_scale
        out[16..20].copy_from_slice(&0.1f32.to_le_bytes()); // uv_height
        out[20..24].copy_from_slice(&tracking.to_le_bytes()); // tracking
        out[24..28].copy_from_slice(&0.0f32.to_le_bytes()); // baseline
        for i in 0..256usize {
            let base = 28 + i * 16;
            out[base..base + 4].copy_from_slice(&0.0f32.to_le_bytes());
            out[base + 4..base + 8].copy_from_slice(&0.0f32.to_le_bytes());
            out[base + 8..base + 12].copy_from_slice(&0.1f32.to_le_bytes());
            let w = if i == b' ' as usize {
                0.0f32
            } else {
                char_width
            };
            out[base + 12..base + 16].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    fn make_lang_def_bytes(code: [u8; 2], suffix: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 56 + 256 * 2];
        out[0..4].copy_from_slice(b"Lang");
        out[4] = code[0];
        out[5] = code[1];
        out[8..15].copy_from_slice(b"English");
        let slen = suffix.len().min(8);
        out[40..40 + slen].copy_from_slice(&suffix[..slen]);
        out[48..52].copy_from_slice(&256u32.to_le_bytes());
        for i in 0..256usize {
            let base = 56 + i * 2;
            out[base..base + 2].copy_from_slice(&(i as u16).to_le_bytes());
        }
        out
    }

    struct MapGmfSource {
        files: Vec<(Vec<u8>, Vec<u8>)>,
        requested: Vec<String>,
    }

    impl MenuFontMetricsSource for MapGmfSource {
        fn read_font_metrics(&mut self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
            self.requested
                .push(String::from_utf8_lossy(path).into_owned());
            for (k, v) in &self.files {
                if k.as_slice() == path {
                    return Ok(Some(v.clone()));
                }
            }
            Ok(None)
        }
    }

    #[test]
    fn rva_1f6a80_destruct_clears_all_member_vectors() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.push_flags();
        state.radar_add_car(
            Some(crate::script_scheduler::ActorReferenceId::from_existing(1)),
            0x112233,
        );
        state.radar_add_object(
            Some(crate::game_collision::DynamicCollisionKey::Actor {
                actor: crate::script_scheduler::ActorReferenceId::from_existing(2),
                slot: 0,
            }),
            0x445566,
        );
        let db = make_text_db(&[(1, "100,2000,50,50,C~Line")]);
        state.intro_subtitles_add(1, 1, &db);
        state.intro_subtitles_add_simple(1, &db, None);
        state.mission_help_add(1, &db, None);
        state.subtitles_add(1, 3000, false, &db, None);
        state.stage_radar_edge(RadarEdgeSide::Left, vec![[0.0; 3], [1.0; 3]]);
        let freed = state.destruct();
        // 1 flag + 1 radar_car + 1 radar_item + 1 waiting + 1 intro + 2 mission_help (~split) + 2 subtitles (~split) = 9.
        assert_eq!(freed, 9);
        assert_eq!(state.show_flags_stack_depth(), 0);
        assert_eq!(state.radar_car_count(), 0);
        assert_eq!(state.radar_item_count(), 0);
        assert!(state.subtitles().is_empty());
        assert!(state.mission_help().is_empty());
        assert!(state.intro_subtitles().is_empty());
        assert!(state.intro_subtitles_waiting().is_empty());
        assert!(state.radar_edges().0.is_empty());
    }

    #[test]
    fn rva_1f6f30_1f7000_1f70e0_1f7250_language_fonts_create_and_destroy() {
        let mut state = IndicatorsState::constructed(staged_clock());
        let en = make_lang_def_bytes(*b"en", b"_lat");
        let cz = make_lang_def_bytes(*b"cz", b"_cz");
        let mut requested_langs = Vec::new();
        let lang_res = state
            .language_select(0, |path| {
                requested_langs.push(String::from_utf8_lossy(path).into_owned());
                if path == b"tables\\lang_en.def" {
                    Ok(Some(en.clone()))
                } else if path == b"tables\\lang_cz.def" {
                    Ok(Some(cz.clone()))
                } else {
                    Ok(None)
                }
            })
            .unwrap();
        assert_eq!(
            requested_langs,
            vec!["tables\\lang_en.def", "tables\\lang_cz.def"]
        );
        assert!(lang_res.primary_loaded && lang_res.credits_loaded);
        assert_eq!(state.get_language(), u32::from_le_bytes(*b"en\0\0"));

        // Non-zero language code swaps bytes 12..14 (hi then lo).
        let de_res = state
            .language_select(((b'd' as u32) << 8) | (b'e' as u32), |path| {
                assert!(path == b"tables\\lang_de.def" || path == b"tables\\lang_cz.def");
                Ok(None)
            })
            .unwrap();
        assert_eq!(de_res.primary_path, "tables\\lang_de.def");
        assert!(!de_res.primary_loaded);
        // Reject path-traversal bytes in language code.
        assert!(state
            .language_select(((b'/' as u32) << 8) | (b'a' as u32), |_| Ok(None))
            .is_err());

        // Create loads 10 textures + 4 primary fonts + ResetValues.
        let gmf = make_gmf_bytes(0.5, 0.0);
        let mut src = MapGmfSource {
            files: (0..4)
                .map(|i| (format!("tables\\font{i}_lat.gmf").into_bytes(), gmf.clone()))
                .collect(),
            requested: Vec::new(),
        };
        let created = state.create(staged_clock(), &mut src).unwrap();
        assert_eq!(created.textures.len(), 10);
        assert_eq!(created.textures[0].name, "logoplay.bmp");
        assert_eq!(created.textures[1].alpha_name, Some("2sight+.bmp"));
        assert_eq!(created.textures[9].name, "2intbenal.tga");
        assert_eq!(created.fonts.len(), 4);
        assert_eq!(created.fonts[0].texture_name, "font0_lat.tga");
        assert!(created.fonts.iter().all(|f| f.metrics_loaded));
        assert_eq!(state.font_texture_name(0), Some("font0_lat.tga"));

        // LoadFont with credits=true uses Czech suffix and reports replaced_previous.
        let mut cz_src = MapGmfSource {
            files: vec![(b"tables\\font2_cz.gmf".to_vec(), gmf.clone())],
            requested: Vec::new(),
        };
        let credits_load = state.load_font(true, 2, &mut cz_src).unwrap();
        assert!(credits_load.replaced_previous);
        assert_eq!(credits_load.texture_name, "font2_cz.tga");
        assert_eq!(credits_load.gmf_path, "tables\\font2_cz.gmf");
        assert!(credits_load.metrics_loaded);
        // Out-of-range font index fails safely.
        assert!(state.load_font(false, 4, &mut cz_src).is_err());

        // Stage GameInit dial/icons and map texture, then verify Destroy order.
        state.apply_game_init_texture_plan(IndicatorsState::game_init_texture_plan(false, false));
        state.map_enable(true);
        state.tick(16, None);
        let released = state.destroy();
        assert_eq!(
            released,
            vec![
                "font0_lat.tga",
                "font1_lat.tga",
                "font2_cz.tga",
                "font3_lat.tga",
                "1int.tga",
                "2int.tga",
                "1numbers.tga",
                "0textura.tga",
                "radarclp.bmp",
                "2intauto.tga",
                "2intbenal.tga",
                "0mapar.bmp",
                "logoplay.bmp",
                "2sight.bmp",
                "racestart.bmp",
                "racewrong.bmp",
                "2blood.bmp",
            ]
        );
        assert!(state.destroy().is_empty());
    }

    #[test]
    fn rva_1f7990_1f7ad0_1f7bc0_1f7f90_player_panel_quad_helpers() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(800, 600);
        let mut verts = [zero_vertex(); 64];
        let mut count = 0u32;

        // _PridejWingPodklad for row 1, portrait 2 -> y = 568 - 26 = 542, row = 46.
        assert!(state.pridej_wing_podklad(&mut verts, &mut count, 1, 2));
        assert_eq!(count, 2);
        assert!(approx(verts[0].x, 7.0) && approx(verts[0].y, 542.0));
        assert!(approx(verts[3].x, 58.0) && approx(verts[3].y, 565.0));
        assert!(approx(verts[0].v, (46.0 + 73.0) / 256.0));
        assert!(approx(verts[2].v, (46.0 + 96.0) / 256.0));

        // _PridejAmmoPodklad -> x = 62, y = 568, size 65x23.
        assert!(state.pridej_ammo_podklad(&mut verts, &mut count));
        assert_eq!(count, 4);
        assert!(approx(verts[4].x, 62.0) && approx(verts[4].y, 568.0));
        assert!(approx(verts[7].x, 127.0) && approx(verts[7].y, 591.0));

        // _PridejWingLives for 101 -> 3 digits: '1' (narrow 0.5), '0' (0.9), '1'.
        count = 0;
        assert!(state.pridej_wing_lives(&mut verts, &mut count, 0, 101));
        assert_eq!(count, 6);
        assert!(approx(verts[0].x, 42.0) && approx(verts[0].u, 11.0 / 128.0));
        assert!(approx(verts[4].x, 42.0 - 5.5) && approx(verts[4].u, 0.0));
        assert!(approx(verts[8].x, 42.0 - 5.5 - 9.9) && approx(verts[8].u, 11.0 / 128.0));

        // Single-digit lives writes 1 quad.
        count = 0;
        assert!(state.pridej_wing_lives(&mut verts, &mut count, 2, 7));
        assert_eq!(count, 2);
        assert!(approx(verts[0].y, 572.0 - 52.0));

        // _PridejAmmo for 12/105 -> 3 spare digits + slash + 2 ammo digits = 6 quads (12 tris).
        count = 0;
        assert!(state.pridej_ammo(&mut verts, &mut count, 12, 105));
        assert_eq!(count, 12);
        // 4th quad (index 12) is the slash: u0 = 220/256, u1 = 242/256.
        assert!(approx(verts[12].u, 220.0 / 256.0));
        assert!(approx(verts[13].u, 242.0 / 256.0));

        // Buffer too small returns false cleanly without panic.
        let mut tiny = [zero_vertex(); 2];
        let mut c = 0;
        assert!(!state.pridej_wing_podklad(&mut tiny, &mut c, 0, 0));
        assert!(!state.pridej_ammo_podklad(&mut tiny, &mut c));
        assert!(!state.pridej_wing_lives(&mut tiny, &mut c, 0, 100));
        assert!(!state.pridej_ammo(&mut tiny, &mut c, 10, 20));
    }

    #[test]
    fn rva_1f89e0_1f8d30_1f9040_subtitles_cutscene_and_intro_intern() {
        let db = make_text_db(&[
            (1, "X"),
            (2, "Hello world~Second line"),
            (3, "Cutscene line one~Cutscene line two"),
            (4, "500,3000,50,25,C~^Title~Body"),
            (5, "0,1000,80,10,R~Right"),
        ]);
        let metrics = make_uniform_font_metrics(1.0, 0.0);
        let trans = identity_translation();
        let font0 = MenuFont {
            index: 0,
            metrics: &metrics,
            translation: &trans,
        };
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(800, 600);

        // SubtitlesAdd: missing or <2 bytes ignored.
        state.subtitles_add(99, 0, false, &db, Some(font0));
        state.subtitles_add(1, 0, false, &db, Some(font0));
        assert!(state.subtitles().is_empty());
        assert!(!state.is_shown(INDF_SUBTITLES));

        // SubtitlesAdd: time == 0 -> len*40 + 2000; time < 2000 clamped to 2000.
        state.subtitles_add(2, 0, false, &db, Some(font0));
        assert!(state.is_shown(INDF_SUBTITLES));
        assert_eq!(state.subtitles().len(), 2);
        assert_eq!(state.subtitles()[0].text, "Hello world");
        assert_eq!(state.subtitles()[1].text, "Second line");
        assert_eq!(state.subtitles()[0].alpha, 23 * 40 + 2000);

        state.subtitles_add(2, 500, true, &db, Some(font0));
        assert_eq!(state.subtitles().len(), 2);
        assert_eq!(state.subtitles()[0].alpha, 2000);

        // SubtitlesAddCutscene: duration 0 -> SUBTITLE_FOREVER; text_id 0 clears.
        state.subtitles_add_cutscene(
            &CutsceneSubtitle {
                time: 0,
                duration: 0,
                text_id: 3,
            },
            &db,
            Some(font0),
        );
        assert_eq!(state.subtitles().len(), 4);
        assert_eq!(state.subtitles()[2].text, "Cutscene line one");
        assert_eq!(state.subtitles()[2].alpha, SUBTITLE_FOREVER);
        state.subtitles_add_cutscene(
            &CutsceneSubtitle {
                time: 0,
                duration: 1000,
                text_id: 0,
            },
            &db,
            Some(font0),
        );
        assert!(state.subtitles().is_empty());

        // IntroSubtitlesAddIntern: parses duration, px%, py%, align, '^' 40px vs 27px.
        state.intro_subtitles_add_intern(4, 200.0, &db, Some(font0));
        assert_eq!(state.intro_subtitles().len(), 2);
        let l0 = &state.intro_subtitles()[0];
        let l1 = &state.intro_subtitles()[1];
        assert_eq!(l0.text, "Title");
        assert_eq!(l0.size, 40.0);
        // x = 50% of 800 = 400, centered with 5 chars * 40 = 200 -> 300.0
        assert!(approx(l0.x, 300.0));
        assert!(approx(l0.y, 150.0));
        assert!(approx(l0.alpha_out, 0.2));
        assert!(approx(l0.alpha_in, 2.8));
        assert_eq!(l1.text, "Body");
        assert_eq!(l1.size, 27.0);
        assert!(approx(l1.y, 190.0));

        // Right-aligned intro subtitle & overdue > duration clamp (`duration = time + 0.01`).
        state.intro_subtitles_add_intern(5, 2000.0, &db, Some(font0));
        let l2 = &state.intro_subtitles()[2];
        // x = 80% of 800 = 640, width = 5 * 27 = 135 -> 505.0
        assert!(approx(l2.x, 505.0));
        assert!(l2.alpha_in > 0.0);
    }

    #[test]
    fn rva_1f9d40_1fa040_console_clear_and_refulling_indicator() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.console_add_text(Some(b"hello"), 0x112233);
        state.console_add_text(Some(b"world"), 0x445566);
        assert_eq!(state.console_count(), 2);
        state.console_clear();
        assert_eq!(state.console_count(), 0);
        // Native ConsoleClear leaves ring contents untouched.
        assert_eq!(state.console_lines()[0].text, "hello");

        state.refulling_indicator_set_value(0.75);
        assert_eq!(state.refulling_indicator(), 0.75);
        state.refulling_indicator_set_value(0.0);
        assert_eq!(state.refulling_indicator(), 0.0);
    }

    #[test]
    fn rva_1faea0_through_1fafc0_race_text_and_flash_setters() {
        let db = make_text_db(&[
            (TEXT_RACE_TIME, "Time %d:%02d"),
            (TEXT_RACE_BEST_TIME, "Best %02d:%02d"),
            (TEXT_RACE_POSITION, "Pos %d/%d"),
            (TEXT_RACE_LAPS, "Lap %d/%d"),
            (TEXT_RACE_LAP_TIME, "LapTime %d:%02d"),
        ]);
        let mut state = IndicatorsState::constructed(staged_clock());
        state.race_set_time(125_999, &db); // 125s = 2:05
        assert_eq!(state.race_time(), "Time 2:05");
        state.race_set_lap_time(63_000, &db); // 63s = 1:03
        assert_eq!(state.race_lap_time(), "LapTime 1:03");
        state.race_set_best_time(59_500, &db); // 59s = 00:59
        assert_eq!(state.race_best_time(), "Best 00:59");
        state.race_set_position(2, 16, &db);
        assert_eq!(state.race_position(), "Pos 2/16");
        state.race_set_laps(3, 5, &db);
        assert_eq!(state.race_laps(), "Lap 3/5");

        let long_msg = [b'A'; 200];
        state.race_flash_text(&long_msg, 1.5);
        assert!(state.is_shown(INDF_RACE_FLASH));
        assert_eq!(state.race_flash_alpha(), 1.5);
        assert_eq!(state.race_flash_text_value().len(), RACE_FLASH_TEXT_MAX_LEN);
    }

    #[test]
    fn rva_2036d0_203780_204700_204770_20e5c0_text_and_cursor() {
        let mut state = IndicatorsState::constructed(staged_clock());
        state.resolution_changed(1600, 1200); // scale (2.0, 2.0)
        let en = make_lang_def_bytes(*b"en", b"_lat");
        let cz = make_lang_def_bytes(*b"cz", b"_cz");
        state
            .language_select(0, |p| {
                if p == b"tables\\lang_en.def" {
                    Ok(Some(en.clone()))
                } else {
                    Ok(Some(cz.clone()))
                }
            })
            .unwrap();
        let gmf = make_gmf_bytes(0.5, 0.0);
        let mut src = MapGmfSource {
            files: (0..4)
                .map(|i| (format!("tables\\font{i}_lat.gmf").into_bytes(), gmf.clone()))
                .collect(),
            requested: Vec::new(),
        };
        state.create(staged_clock(), &mut src).unwrap();
        state.resolution_changed(1600, 1200);

        // TextSize: 4 chars * (20 * 0.5) = 40.0; stop at 2 -> 20.0; None -> 0.0.
        assert!(approx(state.text_size(Some(b"ABCD"), 20.0, 0, None), 40.0));
        assert!(approx(
            state.text_size(Some(b"ABCD"), 20.0, 0, Some(2)),
            20.0
        ));
        assert_eq!(state.text_size(None, 20.0, 0, None), 0.0);
        assert_eq!(state.text_size(Some(b"ABCD"), 20.0, 99, None), 0.0);

        // HledejZlom: breaks at space, '~', stop, or None for NULL.
        assert_eq!(state.hledej_zlom(None, 100.0, 20.0, 0, None), None);
        assert_eq!(
            state.hledej_zlom(Some(b"AA~BB"), 100.0, 20.0, 0, None),
            Some(2)
        );
        assert_eq!(
            state.hledej_zlom(Some(b"AAA BBB CCC"), 55.0, 20.0, 0, None),
            Some(3)
        );
        assert_eq!(
            state.hledej_zlom(Some(b"ABCDEF"), 100.0, 20.0, 0, Some(4)),
            Some(4)
        );

        // OutTextMultiLine: splits at '~' and advances y by sy.
        let ml =
            state.out_text_multi_line(Some(b"AB~CD"), 10.0, 20.0, 100.0, 15.0, 0xffff_ffff, 0, 0);
        assert!(ml.result.is_ok());
        let bind_ops = ml
            .operations
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    crate::menu_text_drawing::MenuTextDrawOp::BindFont { .. }
                )
            })
            .count();
        assert_eq!(bind_ops, 2);

        // OutTextScaled: scales x/y/sx/sy by screen_scale (2.0, 2.0) + levyOkraj.x (0.0).
        let scaled =
            state.out_text_scaled(Some(b"AB"), 10.0, 20.0, 50.0, 12.0, 0xffff_ffff, 0, 0, None);
        let end_x = scaled.result.unwrap();
        // start_x = 10*2 = 20; char_width = (12*2)*0.5 = 12; 2 chars -> end_x = 44.0.
        assert!(approx(end_x, 44.0));

        // DrawCursor: 15x15 quad from 1int.tga with exact native UVs.
        let cursor = state.draw_cursor(100.0, 200.0);
        assert_eq!(cursor.texture.as_deref(), Some("1int.tga"));
        assert_eq!((cursor.verts[0].x, cursor.verts[0].y), (100.0, 200.0));
        assert_eq!((cursor.verts[3].x, cursor.verts[3].y), (115.0, 215.0));
        assert!(approx(cursor.verts[0].u, 20.0 / 256.0));
        assert!(approx(cursor.verts[0].v, 233.0 / 256.0));
        assert!(approx(cursor.verts[3].u, 88.0 / 256.0));
        assert!(approx(cursor.verts[3].v, 250.0 / 256.0));
    }

    #[test]
    fn rva_2027b0_tick_advances_all_hud_subsystems() {
        let db = make_text_db(&[
            (1, "Hello subtitle"),
            (2, "Help message"),
            (10, "500,2000,50,50,C~Intro"),
        ]);
        let mut state = IndicatorsState::constructed(TimerClock {
            hour: 1,
            minute: 59,
            second: 58,
        });
        state.resolution_changed(800, 600);
        state.map_enable(true);
        state.tachometr_set_values(0.0, 0.5, 0.01, 0.0); // fuel_low = true
        state.tachometr_set_gear(2, false); // gear_column = 22.0
        state.timer_set_interval(2); // 2000ms
        state.console_add_text(Some(b"msg"), 0xffffff);
        state.subtitles_add(1, 2000, false, &db, None);
        state.mission_help_add(2, &db, None);
        state.add_blood_splash(100.0, 100.0, 20.0, 1.0, 0);
        state.race_set_start_flag(0);
        state.race_flash_text(b"GO!", 0.4);
        state.intro_subtitles_add(10, 10, &db);
        state.add_flags(INDF_TACHOMETR | INDF_TIMER | INDF_ACTION);

        // First tick: 600ms -> map texture requested, fuel phase wraps > 0.5,
        // action alpha ramps to 255, gear slides by 12.0, intro subtitle activates,
        // race flash expires (0.4 - 0.6 < 0).
        let o1 = state.tick(600, Some(&db));
        assert!(o1.map_texture_requested);
        assert!(!o1.timer_timed_out);
        assert_eq!(o1.intro_subtitles_activated, 1);
        assert_eq!(state.play_time(), 600);
        assert!(approx(state.fuel_light_phase(), 0.1));
        assert!(approx(state.display_column(), 12.0));
        assert_eq!(state.panel_icon_alpha(), 0xff);
        assert!(!state.is_shown(INDF_RACE_FLASH));
        assert_eq!(state.intro_subtitles().len(), 1);
        assert!(state.timer_interval_num_verts() >= 3);

        // Second tick: 2000ms -> timer times out and carries 1:59:58 + 2s -> 2:00:00,
        // gear reaches 22.0, INDF_ACTION removed so icon fades, blood splash fades.
        state.remove_flags(INDF_ACTION);
        let o2 = state.tick(2000, Some(&db));
        assert!(!o2.map_texture_requested);
        assert!(o2.timer_timed_out);
        assert_eq!(state.timer_hms(), (2, 0, 0));
        assert_eq!(state.timer_interval_ms(), 0);
        assert!(approx(state.display_column(), 22.0));
        assert_eq!(state.panel_icon_alpha(), 0);
        assert!(state.subtitles().is_empty());

        // Third tick: 3000ms -> console line and blood splash expire, INDF_CREW cleared.
        state.tick(3000, Some(&db));
        assert_eq!(state.console_count(), 0);
        assert_eq!(state.crew_quads(), 0);
        assert!(!state.is_shown(INDF_CREW));
    }

    #[test]
    fn rva_1fb060_draw_all_emits_ordered_ops_and_clears_empty_mission_help() {
        let mut state = IndicatorsState::constructed(staged_clock());
        let gmf = make_gmf_bytes(0.5, 0.0);
        let mut src = MapGmfSource {
            files: (0..4)
                .map(|i| (format!("tables\\font{i}.gmf").into_bytes(), gmf.clone()))
                .collect(),
            requested: Vec::new(),
        };
        state.create(staged_clock(), &mut src).unwrap();
        state.resolution_changed(800, 600);
        state.apply_game_init_texture_plan(IndicatorsState::game_init_texture_plan(false, false));

        let db = make_text_db(&[
            (1, "Active subtitle"),
            (TEXT_RACE_TIME, "%d:%02d"),
            (TEXT_RACE_BEST_TIME, "%d:%02d"),
            (TEXT_RACE_POSITION, "%d/%d"),
            (TEXT_RACE_LAPS, "%d/%d"),
            (TEXT_RACE_LAP_TIME, "%d:%02d"),
        ]);
        let car_id = crate::script_scheduler::ActorReferenceId::from_existing(1);
        let item_key = crate::game_collision::DynamicCollisionKey::Actor {
            actor: car_id,
            slot: 0,
        };
        state.radar_set_player_car(Some(car_id));
        state.radar_add_car(Some(car_id), 0x00ff00);
        state.radar_add_object(Some(item_key), 0x0000ff);
        state.stage_radar_edge(RadarEdgeSide::Left, vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
        state.stage_radar_edge(
            RadarEdgeSide::Right,
            vec![[0.0, 0.0, 5.0], [10.0, 0.0, 5.0]],
        );
        state.set_overlay_texture(Some(b"ov.tga"), true, false);
        state.set_overlay_fade(0.5, 0x112233);
        state.widescreen_set_on(true, 0);
        state.add_blood_splash(400.0, 300.0, 30.0, 1.0, 0);
        state.set_symbol(2, 1.0);
        state.set_progress(0.5);
        state.set_car_damage(0.4);
        state.bonus_set_count(500);
        state.stage_bonus_text("$500");
        state.console_add_text(Some(b"Console msg"), 0x00ff00);
        state.refulling_indicator_set_value(0.6);
        state.set_compass_destination(true);
        state.map_enable(true);
        state.race_set_start_flag(1);
        state.race_set_time(65_000, &db);
        state.race_set_lap_time(30_000, &db);
        state.race_set_best_time(29_000, &db);
        state.race_set_position(1, 8, &db);
        state.race_set_laps(2, 5, &db);
        state.race_flash_text(b"FINAL LAP", 1.0);
        state.fade_in_out(true, 0, 0x000000);
        state.subtitles_add(1, 3000, false, &db, None);
        state.add_flags(
            INDF_SNIPER
                | INDF_SYMBOL
                | INDF_PROGRESS
                | INDF_CROSSHAIR
                | INDF_TIMER
                | INDF_TACHOMETR
                | INDF_SPEED_LIMITER
                | INDF_CAR_DAMAGE
                | INDF_PLAYER
                | INDF_AMMO
                | INDF_WINGMAN1
                | INDF_THIEF
                | INDF_REFULLING
                | INDF_MISSION_HELP
                | INDF_RADAR
                | INDF_COMPASS
                | INDF_MAP
                | INDF_RACE
                | INDF_RACE_WRONG,
        );

        let ctx = DrawAllContext {
            camera_hides_crosshair: false,
            cursor_mode: CURSOR_BOTH,
            subtitles_enabled: true,
            camera_pos: [0.0, 0.0, 0.0],
            camera_dir: [0.0, 0.0, 1.0],
            player_car_pos: Some([0.0, 0.0, 0.0]),
            player_car_dir: Some([0.0, 0.0, 1.0]),
            compass_dest_pos: Some([100.0, 0.0, 50.0]),
            radar_car_boxes: vec![RadarCarDrawBox {
                car: car_id,
                frame_is_on: true,
                local_matrix: identity_mat4(),
                pivot: [1.0, 0.5, 2.0],
                size: [2.0, 1.5, 4.0],
            }],
            radar_item_boxes: vec![RadarItemDrawBox {
                object: item_key,
                matrix: identity_mat4(),
                bbox_min: [-1.0, -1.0, -1.0],
                bbox_max: [1.0, 1.0, 1.0],
            }],
            viewport: HudViewport::default(),
        };
        let list = state.draw_all(&ctx);
        assert_eq!(list.ops.first(), Some(&HudDrawOp::SetAlphaBlend));
        assert_eq!(list.ops.last(), Some(&HudDrawOp::SetUseZBuffer(true)));
        // Empty mission_help clears INDF_MISSION_HELP during DrawAll.
        assert!(!state.is_shown(INDF_MISSION_HELP));
        // Contains radar viewport switch, indexed player panel draws, race texts, subtitle text.
        assert!(list
            .ops
            .iter()
            .any(|op| matches!(op, HudDrawOp::DrawIndexedPrimitive { .. })));
        assert!(list.ops.iter().any(|op| matches!(
            op,
            HudDrawOp::DrawText { text, .. } if text == "Active subtitle"
        )));
        assert!(list.ops.iter().any(|op| matches!(
            op,
            HudDrawOp::DrawText { text, multi_line: true, .. } if text == "FINAL LAP"
        )));
        assert!(list.ops.iter().any(|op| matches!(
            op,
            HudDrawOp::SetViewport(vp) if vp.width == 140 && vp.height == 140
        )));

        // Out-of-city map position + clipped far compass destination exercises edge-arrow + text_out_of_city.
        state.set_text_out_of_city("Out of City Limits");
        let far_ctx = DrawAllContext {
            player_car_pos: Some([100_000.0, 0.0, 100_000.0]),
            compass_dest_pos: Some([-100_000.0, 0.0, -100_000.0]),
            ..ctx
        };
        let far_list = state.draw_all(&far_ctx);
        assert!(far_list.ops.iter().any(|op| matches!(
            op,
            HudDrawOp::DrawText { text, color: 0xffff_0000, .. } if text == "Out of City Limits"
        )));
    }
}
