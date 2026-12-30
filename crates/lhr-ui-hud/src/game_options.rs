#![forbid(unsafe_code)]

//! Persistent user-configurable game options and Czech options menu helpers.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const OPTIONS_HEADER_V1: &str = "LHR_OPTIONS_V1";
const OPTIONS_HEADER_V2: &str = "LHR_OPTIONS_V2";
const OPTIONS_FILENAME: &str = "options.lhropt";

const DEFAULT_MUSIC_VOLUME: f32 = 0.75;
const DEFAULT_SFX_VOLUME: f32 = 0.85;
const DEFAULT_MOUSE_SENSITIVITY: f32 = 1.0;
const VOLUME_STEP: f32 = 0.1;
const ANISOTROPY_STEPS: [u16; 3] = [1, 4, 16];
const DRAW_DISTANCE_STEPS: [f32; 3] = [0.75, 1.0, 1.5];
const MOUSE_SENSITIVITY_STEPS: [f32; 5] = [0.5, 0.75, 1.0, 1.5, 2.0];
const FALLBACK_SWAP_TOKENS: [&str; 19] = [
    "KeyJ",
    "KeyU",
    "KeyY",
    "KeyI",
    "BracketLeft",
    "BracketRight",
    "Semicolon",
    "Quote",
    "Slash",
    "Backslash",
    "Minus",
    "Equal",
    "F8",
    "F9",
    "F10",
    "Numpad0",
    "Numpad1",
    "Numpad2",
    "Numpad3",
];

/// Row count returned by [`GameOptions::menu_items`] (legacy 20-row layout).
pub const OPTIONS_MENU_ITEM_COUNT: usize = 20;
/// Row index for `"Nastavení kláves..."` in [`GameOptions::menu_items_extended`].
pub const OPTIONS_ROW_CONTROLS_SUBMENU: usize = 19;
/// Row index for `"Zpět"` in [`GameOptions::menu_items_extended`].
pub const OPTIONS_ROW_BACK: usize = 20;
/// Row count returned by [`GameOptions::menu_items_extended`] (21-row layout).
pub const OPTIONS_MENU_EXTENDED_ITEM_COUNT: usize = 21;

/// Window / display presentation mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Windowed,
    Borderless,
    Fullscreen,
}

impl DisplayMode {
    /// All display modes in cycle order.
    pub const ALL: [Self; 3] = [Self::Windowed, Self::Borderless, Self::Fullscreen];

    /// Localized Czech label shown in the options menu.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Windowed => "V okně",
            Self::Borderless => "Bezrámečkové",
            Self::Fullscreen => "Celá obrazovka",
        }
    }

    /// Deterministic serialization token for `options.lhropt`.
    #[must_use]
    pub const fn as_token(self) -> &'static str {
        match self {
            Self::Windowed => "windowed",
            Self::Borderless => "borderless",
            Self::Fullscreen => "fullscreen",
        }
    }

    /// Parses a serialized display mode token (case-insensitive).
    pub fn parse_token(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "windowed" => Ok(Self::Windowed),
            "borderless" => Ok(Self::Borderless),
            "fullscreen" => Ok(Self::Fullscreen),
            _ => Err(format!(
                "unsupported display_mode '{raw}': expected windowed, borderless, or fullscreen"
            )),
        }
    }

    /// Advances to the next display mode, wrapping around.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Windowed => Self::Borderless,
            Self::Borderless => Self::Fullscreen,
            Self::Fullscreen => Self::Windowed,
        }
    }

    /// Steps to the previous display mode, wrapping around.
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Windowed => Self::Fullscreen,
            Self::Borderless => Self::Windowed,
            Self::Fullscreen => Self::Borderless,
        }
    }

    /// Cycles display mode according to menu adjustment `delta`.
    #[must_use]
    pub const fn cycle(self, delta: i32) -> Self {
        if delta < 0 {
            self.prev()
        } else {
            self.next()
        }
    }
}

/// Supported classic 4:3 and widescreen 16:9 display resolution presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResolutionPreset {
    R800x600,
    R1024x768,
    R1280x1024,
    #[default]
    R1280x720,
    R1600x900,
    R1920x1080,
    R2560x1440,
    R3840x2160,
}

impl ResolutionPreset {
    /// All resolution presets in cycle order (classic 4:3 presets followed by 16:9 presets).
    pub const ALL: [Self; 8] = [
        Self::R800x600,
        Self::R1024x768,
        Self::R1280x1024,
        Self::R1280x720,
        Self::R1600x900,
        Self::R1920x1080,
        Self::R2560x1440,
        Self::R3840x2160,
    ];

    /// Pixel `[width, height]` dimensions for this preset.
    #[must_use]
    pub const fn dimensions(&self) -> [u32; 2] {
        match self {
            Self::R800x600 => [800, 600],
            Self::R1024x768 => [1024, 768],
            Self::R1280x1024 => [1280, 1024],
            Self::R1280x720 => [1280, 720],
            Self::R1600x900 => [1600, 900],
            Self::R1920x1080 => [1920, 1080],
            Self::R2560x1440 => [2560, 1440],
            Self::R3840x2160 => [3840, 2160],
        }
    }

    /// Display label and serialization token (e.g. `"1920x1080"`).
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::R800x600 => "800x600",
            Self::R1024x768 => "1024x768",
            Self::R1280x1024 => "1280x1024",
            Self::R1280x720 => "1280x720",
            Self::R1600x900 => "1600x900",
            Self::R1920x1080 => "1920x1080",
            Self::R2560x1440 => "2560x1440",
            Self::R3840x2160 => "3840x2160",
        }
    }

    /// Parses a serialized resolution preset token (e.g. `"1920x1080"` or `"R1920x1080"`).
    pub fn parse_token(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "800x600" | "r800x600" => Ok(Self::R800x600),
            "1024x768" | "r1024x768" => Ok(Self::R1024x768),
            "1280x1024" | "r1280x1024" => Ok(Self::R1280x1024),
            "1280x720" | "r1280x720" => Ok(Self::R1280x720),
            "1600x900" | "r1600x900" => Ok(Self::R1600x900),
            "1920x1080" | "r1920x1080" => Ok(Self::R1920x1080),
            "2560x1440" | "r2560x1440" => Ok(Self::R2560x1440),
            "3840x2160" | "r3840x2160" => Ok(Self::R3840x2160),
            _ => Err(format!(
                "unsupported resolution_preset '{raw}': expected 800x600, 1024x768, 1280x1024, 1280x720, 1600x900, 1920x1080, 2560x1440, or 3840x2160"
            )),
        }
    }

    /// Advances to the next resolution preset, wrapping around.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::R800x600 => Self::R1024x768,
            Self::R1024x768 => Self::R1280x1024,
            Self::R1280x1024 => Self::R1280x720,
            Self::R1280x720 => Self::R1600x900,
            Self::R1600x900 => Self::R1920x1080,
            Self::R1920x1080 => Self::R2560x1440,
            Self::R2560x1440 => Self::R3840x2160,
            Self::R3840x2160 => Self::R800x600,
        }
    }

    /// Steps to the previous resolution preset, wrapping around.
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::R800x600 => Self::R3840x2160,
            Self::R1024x768 => Self::R800x600,
            Self::R1280x1024 => Self::R1024x768,
            Self::R1280x720 => Self::R1280x1024,
            Self::R1600x900 => Self::R1280x720,
            Self::R1920x1080 => Self::R1600x900,
            Self::R2560x1440 => Self::R1920x1080,
            Self::R3840x2160 => Self::R2560x1440,
        }
    }

    /// Cycles resolution preset according to menu adjustment `delta`.
    #[must_use]
    pub const fn cycle(self, delta: i32) -> Self {
        if delta < 0 {
            self.prev()
        } else {
            self.next()
        }
    }
}

/// Context domain used to determine whether two [`BindableAction`]s sharing a
/// key/mouse token actually conflict in live gameplay.
///
/// Cross-context intentional defaults (such as `MeleeBlock = KeyB` on foot vs.
/// `RadioPrev = KeyB` inside a vehicle) do not conflict because `OnFoot` and
/// `Vehicle` contexts are mutually exclusive, whereas `Shared` conflicts with
/// every context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BindingContext {
    OnFoot,
    Vehicle,
    Shared,
}

impl BindingContext {
    /// Returns `true` when bindings in `self` and `other` can be active at the
    /// same time and therefore conflict if bound to the same input token.
    #[must_use]
    pub const fn conflicts_with(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Shared, _)
                | (_, Self::Shared)
                | (Self::OnFoot, Self::OnFoot)
                | (Self::Vehicle, Self::Vehicle)
        )
    }

    /// Localized Czech category label for the controls submenu.
    #[must_use]
    pub const fn czech_label(self) -> &'static str {
        match self {
            Self::OnFoot => "Pěšky",
            Self::Vehicle => "Vozidlo",
            Self::Shared => "Společné",
        }
    }
}

/// Gameplay actions that support keyboard and mouse remapping in [`KeyBindings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BindableAction {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    Fire,
    Aim,
    Interact,
    Reload,
    SniperScope,
    HandbrakeJump,
    Crouch,
    PoliceSiren,
    MeleeBlock,
    ShiftUp,
    ShiftDown,
    RadioNext,
    RadioPrev,
    Garage,
    Gunshop,
}

impl BindableAction {
    /// All 19 remappable gameplay actions in deterministic serialization and UI order.
    pub const ALL: [Self; 19] = [
        Self::MoveForward,
        Self::MoveBackward,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Fire,
        Self::Aim,
        Self::Interact,
        Self::Reload,
        Self::SniperScope,
        Self::HandbrakeJump,
        Self::Crouch,
        Self::PoliceSiren,
        Self::MeleeBlock,
        Self::ShiftUp,
        Self::ShiftDown,
        Self::RadioNext,
        Self::RadioPrev,
        Self::Garage,
        Self::Gunshop,
    ];

    /// Authentic PC Mafia 1 default keycode/mouse token for this action.
    #[must_use]
    pub const fn default_key(self) -> &'static str {
        match self {
            Self::MoveForward => "KeyW",
            Self::MoveBackward => "KeyS",
            Self::MoveLeft => "KeyA",
            Self::MoveRight => "KeyD",
            Self::Fire => "MouseLeft",
            Self::Aim => "MouseRight",
            Self::Interact => "KeyE",
            Self::Reload => "KeyR",
            Self::SniperScope => "KeyZ",
            Self::HandbrakeJump => "Space",
            Self::Crouch => "ControlLeft",
            Self::PoliceSiren => "KeyK",
            Self::MeleeBlock => "KeyB",
            Self::ShiftUp => "KeyX",
            Self::ShiftDown => "KeyV",
            Self::RadioNext => "KeyN",
            Self::RadioPrev => "KeyB",
            Self::Garage => "F6",
            Self::Gunshop => "F7",
        }
    }

    /// Deterministic key name used in `options.lhropt`.
    #[must_use]
    pub const fn config_key(self) -> &'static str {
        match self {
            Self::MoveForward => "key_move_forward",
            Self::MoveBackward => "key_move_backward",
            Self::MoveLeft => "key_move_left",
            Self::MoveRight => "key_move_right",
            Self::Fire => "key_fire",
            Self::Aim => "key_aim",
            Self::Interact => "key_interact",
            Self::Reload => "key_reload",
            Self::SniperScope => "key_sniper_scope",
            Self::HandbrakeJump => "key_handbrake_jump",
            Self::Crouch => "key_crouch",
            Self::PoliceSiren => "key_police_siren",
            Self::MeleeBlock => "key_melee_block",
            Self::ShiftUp => "key_shift_up",
            Self::ShiftDown => "key_shift_down",
            Self::RadioNext => "key_radio_next",
            Self::RadioPrev => "key_radio_prev",
            Self::Garage => "key_garage",
            Self::Gunshop => "key_gunshop",
        }
    }

    /// Resolves a serialized `options.lhropt` key name back into a [`BindableAction`].
    #[must_use]
    pub fn from_config_key(key: &str) -> Option<Self> {
        match key {
            "key_move_forward" => Some(Self::MoveForward),
            "key_move_backward" => Some(Self::MoveBackward),
            "key_move_left" => Some(Self::MoveLeft),
            "key_move_right" => Some(Self::MoveRight),
            "key_fire" => Some(Self::Fire),
            "key_aim" => Some(Self::Aim),
            "key_interact" => Some(Self::Interact),
            "key_reload" => Some(Self::Reload),
            "key_sniper_scope" => Some(Self::SniperScope),
            "key_handbrake_jump" => Some(Self::HandbrakeJump),
            "key_crouch" => Some(Self::Crouch),
            "key_police_siren" => Some(Self::PoliceSiren),
            "key_melee_block" => Some(Self::MeleeBlock),
            "key_shift_up" => Some(Self::ShiftUp),
            "key_shift_down" => Some(Self::ShiftDown),
            "key_radio_next" => Some(Self::RadioNext),
            "key_radio_prev" => Some(Self::RadioPrev),
            "key_garage" => Some(Self::Garage),
            "key_gunshop" => Some(Self::Gunshop),
            _ => None,
        }
    }

    /// Localized Czech action description.
    #[must_use]
    pub const fn czech_label(self) -> &'static str {
        match self {
            Self::MoveForward => "Pohyb dopředu / Plyn",
            Self::MoveBackward => "Pohyb dozadu / Brzda",
            Self::MoveLeft => "Vlevo / Zatáčet vlevo",
            Self::MoveRight => "Vpravo / Zatáčet vpravo",
            Self::Fire => "Střelba / Útok",
            Self::Aim => "Míření / Rozhlížení",
            Self::Interact => "Akce / Nasednout",
            Self::Reload => "Přebít zbraň",
            Self::SniperScope => "Puškohled",
            Self::HandbrakeJump => "Ruční brzda / Skok",
            Self::Crouch => "Krčení",
            Self::PoliceSiren => "Siréna / Maják",
            Self::MeleeBlock => "Kryt v boji",
            Self::ShiftUp => "Řadit nahoru",
            Self::ShiftDown => "Řadit dolů",
            Self::RadioNext => "Další rádio",
            Self::RadioPrev => "Předchozí rádio",
            Self::Garage => "Garáž",
            Self::Gunshop => "Zbrojnice",
        }
    }

    /// Gameplay context group used for conflict detection during rebinding.
    #[must_use]
    pub const fn context_group(self) -> BindingContext {
        match self {
            Self::MoveForward
            | Self::MoveBackward
            | Self::MoveLeft
            | Self::MoveRight
            | Self::Interact
            | Self::HandbrakeJump
            | Self::Garage
            | Self::Gunshop => BindingContext::Shared,
            Self::Fire
            | Self::Aim
            | Self::Reload
            | Self::SniperScope
            | Self::Crouch
            | Self::MeleeBlock => BindingContext::OnFoot,
            Self::PoliceSiren
            | Self::ShiftUp
            | Self::ShiftDown
            | Self::RadioNext
            | Self::RadioPrev => BindingContext::Vehicle,
        }
    }
}

/// Converts a serialized key/mouse binding token (e.g. `"MouseLeft"`,
/// `"Space"`, `"ControlLeft"`, `"ArrowUp"`, `"KeyW"`, `"Digit5"`) into a
/// human-readable localized Czech label for display in the Controls menu.
#[must_use]
pub fn display_key_token(token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return "Nepřiřazeno".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "mouseleft" => return "Levé tl. myši".to_string(),
        "mouseright" => return "Pravé tl. myši".to_string(),
        "mousemiddle" => return "Prostřední tl. myši".to_string(),
        "mouseback" => return "Zpět (myš)".to_string(),
        "mouseforward" => return "Vpřed (myš)".to_string(),
        "space" => return "Mezerník".to_string(),
        "controlleft" => return "Levý Ctrl".to_string(),
        "controlright" => return "Pravý Ctrl".to_string(),
        "shiftleft" => return "Levý Shift".to_string(),
        "shiftright" => return "Pravý Shift".to_string(),
        "altleft" => return "Levý Alt".to_string(),
        "altright" => return "Pravý Alt".to_string(),
        "arrowup" => return "Šipka nahoru".to_string(),
        "arrowdown" => return "Šipka dolů".to_string(),
        "arrowleft" => return "Šipka vlevo".to_string(),
        "arrowright" => return "Šipka vpravo".to_string(),
        "enter" => return "Enter".to_string(),
        "numpadenter" => return "Num Enter".to_string(),
        "backspace" => return "Backspace".to_string(),
        "tab" => return "Tab".to_string(),
        "escape" => return "Esc".to_string(),
        "insert" => return "Insert".to_string(),
        "delete" => return "Delete".to_string(),
        "home" => return "Home".to_string(),
        "end" => return "End".to_string(),
        "pageup" => return "Page Up".to_string(),
        "pagedown" => return "Page Down".to_string(),
        "capslock" => return "Caps Lock".to_string(),
        "slash" => return "/".to_string(),
        "backslash" => return "\\".to_string(),
        "semicolon" => return ";".to_string(),
        "quote" => return "'".to_string(),
        "comma" => return ",".to_string(),
        "period" => return ".".to_string(),
        "minus" => return "-".to_string(),
        "equal" => return "=".to_string(),
        "bracketleft" => return "[".to_string(),
        "bracketright" => return "]".to_string(),
        "backquote" => return "`".to_string(),
        "numpadadd" => return "Num +".to_string(),
        "numpadsubtract" => return "Num -".to_string(),
        "numpadmultiply" => return "Num *".to_string(),
        "numpaddivide" => return "Num /".to_string(),
        "numpaddecimal" => return "Num .".to_string(),
        _ => {}
    }
    if let Some(rest) = lower
        .strip_prefix("key")
        .filter(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphabetic())
    {
        return rest.to_ascii_uppercase();
    }
    if let Some(rest) = lower
        .strip_prefix("digit")
        .filter(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
    {
        return rest.to_string();
    }
    if let Some(rest) = lower
        .strip_prefix("numpad")
        .filter(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
    {
        return format!("Num {rest}");
    }
    if let Some(rest) = lower.strip_prefix('f').filter(|rest| {
        !rest.is_empty() && rest.len() <= 2 && rest.bytes().all(|b| b.is_ascii_digit())
    }) {
        return format!("F{rest}");
    }
    trimmed.to_string()
}

fn is_valid_key_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 32
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Remappable keyboard and mouse bindings stored as `winit::keyboard::KeyCode`-style
/// or mouse-button tokens (e.g. `"KeyW"`, `"MouseLeft"`, `"MouseRight"`, `"Space"`,
/// `"ControlLeft"`, `"F6"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyBindings {
    pub move_forward: String,
    pub move_backward: String,
    pub move_left: String,
    pub move_right: String,
    pub fire: String,
    pub aim: String,
    pub interact: String,
    pub reload: String,
    pub sniper_scope: String,
    pub handbrake_jump: String,
    pub crouch: String,
    pub police_siren: String,
    pub melee_block: String,
    pub shift_up: String,
    pub shift_down: String,
    pub radio_next: String,
    pub radio_prev: String,
    pub garage: String,
    pub gunshop: String,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self::classic_wasd()
    }
}

impl KeyBindings {
    /// Standard authentic PC Mafia 1 (`"Klasické (WASD)"`) key and mouse bindings.
    #[must_use]
    pub fn classic_wasd() -> Self {
        Self {
            move_forward: BindableAction::MoveForward.default_key().to_string(),
            move_backward: BindableAction::MoveBackward.default_key().to_string(),
            move_left: BindableAction::MoveLeft.default_key().to_string(),
            move_right: BindableAction::MoveRight.default_key().to_string(),
            fire: BindableAction::Fire.default_key().to_string(),
            aim: BindableAction::Aim.default_key().to_string(),
            interact: BindableAction::Interact.default_key().to_string(),
            reload: BindableAction::Reload.default_key().to_string(),
            sniper_scope: BindableAction::SniperScope.default_key().to_string(),
            handbrake_jump: BindableAction::HandbrakeJump.default_key().to_string(),
            crouch: BindableAction::Crouch.default_key().to_string(),
            police_siren: BindableAction::PoliceSiren.default_key().to_string(),
            melee_block: BindableAction::MeleeBlock.default_key().to_string(),
            shift_up: BindableAction::ShiftUp.default_key().to_string(),
            shift_down: BindableAction::ShiftDown.default_key().to_string(),
            radio_next: BindableAction::RadioNext.default_key().to_string(),
            radio_prev: BindableAction::RadioPrev.default_key().to_string(),
            garage: BindableAction::Garage.default_key().to_string(),
            gunshop: BindableAction::Gunshop.default_key().to_string(),
        }
    }

    /// Arrow-key / left-handed (`"Šipky / Levák"`) layout preset.
    #[must_use]
    pub fn arrows_left_handed() -> Self {
        Self {
            move_forward: "ArrowUp".to_string(),
            move_backward: "ArrowDown".to_string(),
            move_left: "ArrowLeft".to_string(),
            move_right: "ArrowRight".to_string(),
            fire: "MouseLeft".to_string(),
            aim: "MouseRight".to_string(),
            interact: "Numpad0".to_string(),
            reload: "Backspace".to_string(),
            sniper_scope: "Slash".to_string(),
            handbrake_jump: "ShiftRight".to_string(),
            crouch: "ControlRight".to_string(),
            police_siren: "KeyH".to_string(),
            melee_block: "Semicolon".to_string(),
            shift_up: "PageUp".to_string(),
            shift_down: "PageDown".to_string(),
            radio_next: "Quote".to_string(),
            radio_prev: "Semicolon".to_string(),
            garage: "F6".to_string(),
            gunshop: "F7".to_string(),
        }
    }

    /// Convenience alias for [`Self::arrows_left_handed`].
    #[must_use]
    pub fn left_handed() -> Self {
        Self::arrows_left_handed()
    }

    /// Returns the currently bound keycode/mouse token for `action`.
    #[must_use]
    pub fn key_for(&self, action: BindableAction) -> &str {
        match action {
            BindableAction::MoveForward => &self.move_forward,
            BindableAction::MoveBackward => &self.move_backward,
            BindableAction::MoveLeft => &self.move_left,
            BindableAction::MoveRight => &self.move_right,
            BindableAction::Fire => &self.fire,
            BindableAction::Aim => &self.aim,
            BindableAction::Interact => &self.interact,
            BindableAction::Reload => &self.reload,
            BindableAction::SniperScope => &self.sniper_scope,
            BindableAction::HandbrakeJump => &self.handbrake_jump,
            BindableAction::Crouch => &self.crouch,
            BindableAction::PoliceSiren => &self.police_siren,
            BindableAction::MeleeBlock => &self.melee_block,
            BindableAction::ShiftUp => &self.shift_up,
            BindableAction::ShiftDown => &self.shift_down,
            BindableAction::RadioNext => &self.radio_next,
            BindableAction::RadioPrev => &self.radio_prev,
            BindableAction::Garage => &self.garage,
            BindableAction::Gunshop => &self.gunshop,
        }
    }

    /// Rebinds `action` to `token` if `token` is a valid ASCII key/mouse token.
    ///
    /// Returns `true` when accepted, or `false` without mutating on empty or
    /// malformed tokens.
    pub fn rebind(&mut self, action: BindableAction, token: impl AsRef<str>) -> bool {
        let trimmed = token.as_ref().trim();
        if !is_valid_key_token(trimmed) {
            return false;
        }
        let slot = match action {
            BindableAction::MoveForward => &mut self.move_forward,
            BindableAction::MoveBackward => &mut self.move_backward,
            BindableAction::MoveLeft => &mut self.move_left,
            BindableAction::MoveRight => &mut self.move_right,
            BindableAction::Fire => &mut self.fire,
            BindableAction::Aim => &mut self.aim,
            BindableAction::Interact => &mut self.interact,
            BindableAction::Reload => &mut self.reload,
            BindableAction::SniperScope => &mut self.sniper_scope,
            BindableAction::HandbrakeJump => &mut self.handbrake_jump,
            BindableAction::Crouch => &mut self.crouch,
            BindableAction::PoliceSiren => &mut self.police_siren,
            BindableAction::MeleeBlock => &mut self.melee_block,
            BindableAction::ShiftUp => &mut self.shift_up,
            BindableAction::ShiftDown => &mut self.shift_down,
            BindableAction::RadioNext => &mut self.radio_next,
            BindableAction::RadioPrev => &mut self.radio_prev,
            BindableAction::Garage => &mut self.garage,
            BindableAction::Gunshop => &mut self.gunshop,
        };
        slot.clear();
        slot.push_str(trimmed);
        true
    }

    /// Finds every other [`BindableAction`] in a conflicting [`BindingContext`]
    /// currently bound to `token` (case-insensitive), in [`BindableAction::ALL`]
    /// order.
    #[must_use]
    pub fn find_all_conflicts(&self, action: BindableAction, token: &str) -> Vec<BindableAction> {
        let trimmed = token.trim();
        if !is_valid_key_token(trimmed) {
            return Vec::new();
        }
        let ctx = action.context_group();
        BindableAction::ALL
            .into_iter()
            .filter(|&other| {
                other != action
                    && ctx.conflicts_with(other.context_group())
                    && self.matches_token(other, trimmed)
            })
            .collect()
    }

    /// Finds another [`BindableAction`] in a conflicting [`BindingContext`]
    /// currently bound to `token` (case-insensitive).
    #[must_use]
    pub fn find_conflict(&self, action: BindableAction, token: &str) -> Option<BindableAction> {
        self.find_all_conflicts(action, token).into_iter().next()
    }

    /// Rebinds `action` to `new_token`, resolving every conflicting action in
    /// the same or shared [`BindingContext`] so zero live conflicts remain.
    ///
    /// - If `new_token` is empty or malformed, leaves bindings unchanged and
    ///   returns an empty vector.
    /// - When `action` is [`BindingContext::Shared`] and `new_token` is shared
    ///   by cross-context `OnFoot` + `Vehicle` actions (such as default
    ///   `MeleeBlock` + `RadioPrev` on `"KeyB"` or `"Semicolon"`), `action`
    ///   receives `new_token` and **all** conflicting actions receive
    ///   `action`'s previous token.
    /// - When giving `action`'s previous token to a displaced action `other`
    ///   would conflict with a third action (for example rebinding `OnFoot`
    ///   `MeleeBlock` from `"KeyB"` — shared with `Vehicle` `RadioPrev` — onto
    ///   `Shared` `Interact`'s `"KeyE"`), `other` receives the first
    ///   deterministic conflict-free fallback token instead, keeping the third
    ///   action untouched.
    ///
    /// Returns every displaced action that was reassigned, in
    /// [`BindableAction::ALL`] order.
    pub fn rebind_with_swap_all(
        &mut self,
        action: BindableAction,
        new_token: &str,
    ) -> Vec<BindableAction> {
        let trimmed = new_token.trim();
        if !is_valid_key_token(trimmed) {
            return Vec::new();
        }
        let conflicts = self.find_all_conflicts(action, trimmed);
        let previous = self.key_for(action).to_string();
        let _ = self.rebind(action, trimmed);

        for &other in &conflicts {
            let can_use_previous = is_valid_key_token(&previous)
                && !previous.eq_ignore_ascii_case(trimmed)
                && self.find_all_conflicts(other, &previous).is_empty();
            if can_use_previous {
                let _ = self.rebind(other, &previous);
            } else if let Some(fallback) = FALLBACK_SWAP_TOKENS
                .into_iter()
                .find(|&candidate| self.find_all_conflicts(other, candidate).is_empty())
            {
                let _ = self.rebind(other, fallback);
            }
        }

        conflicts
    }

    /// Rebinds `action` to `token`, resolving every conflicting action via
    /// [`Self::rebind_with_swap_all`] so zero live conflicts remain.
    ///
    /// Returns `Ok(Some(first_swapped_action))` when one or more conflicts were
    /// resolved, `Ok(None)` when rebound cleanly without conflict, or `Err(...)`
    /// without mutating state if `token` is empty or malformed.
    pub fn rebind_with_swap(
        &mut self,
        action: BindableAction,
        token: &str,
    ) -> Result<Option<BindableAction>, &'static str> {
        let trimmed = token.trim();
        if !is_valid_key_token(trimmed) {
            return Err("Neplatný token klávesy nebo tlačítka myši");
        }
        Ok(self
            .rebind_with_swap_all(action, trimmed)
            .into_iter()
            .next())
    }

    /// Restores all bindings to [`Self::classic_wasd`].
    pub fn reset_defaults(&mut self) {
        *self = Self::classic_wasd();
    }

    /// Returns `true` when `token` matches the binding for `action` (case-insensitive).
    #[must_use]
    pub fn matches_token(&self, action: BindableAction, token: &str) -> bool {
        self.key_for(action).eq_ignore_ascii_case(token.trim())
    }

    /// Returns `true` when the `"Šipky / Levák"` (arrow-key / left-handed) preset is active.
    #[must_use]
    pub fn is_left_handed_preset(&self) -> bool {
        *self == Self::arrows_left_handed()
    }

    /// Localized Czech preset name for the options menu row.
    #[must_use]
    pub fn preset_label(&self) -> &'static str {
        if *self == Self::classic_wasd() {
            "Klasické (WASD)"
        } else if self.is_left_handed_preset() {
            "Šipky / Levák"
        } else {
            "Vlastní"
        }
    }

    /// Cycles between `"Klasické (WASD)"` and `"Šipky / Levák"` presets.
    pub fn cycle_preset(&mut self, delta: i32) {
        if *self == Self::classic_wasd() {
            *self = Self::arrows_left_handed();
        } else if *self == Self::arrows_left_handed() {
            *self = Self::classic_wasd();
        } else if delta < 0 {
            *self = Self::arrows_left_handed();
        } else {
            *self = Self::classic_wasd();
        }
    }
}

/// Outcome returned by [`GameOptions::adjust_item_extended`] for the extended
/// 21-row [`GameOptions::menu_items_extended`] layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedOptionsAction {
    /// A setting row (`0..19`) was adjusted, or a non-confirm / out-of-range
    /// input required no screen transition.
    Stay,
    /// Row [`OPTIONS_ROW_CONTROLS_SUBMENU`] (`19`, `"Nastavení kláves..."`)
    /// was confirmed with `delta == 0`.
    OpenControlsSubmenu,
    /// Row [`OPTIONS_ROW_BACK`] (`20`, `"Zpět"`) was confirmed with
    /// `delta == 0`.
    Back,
}

/// Persistent player preferences for audio, HUD units, driving assists, effects, graphics, display, and controls.
#[derive(Clone, Debug, PartialEq)]
pub struct GameOptions {
    pub audio_enabled: bool,
    pub suspend_when_inactive: bool,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub speedometer_mph: bool,
    pub speed_limiter_default: bool,
    pub rain_effects_enabled: bool,
    pub freeride_preset_index: usize,
    pub msaa_samples: u32,
    pub anisotropy: u16,
    pub draw_distance_multiplier: f32,
    pub mouse_sensitivity: f32,
    pub invert_mouse_y: bool,
    pub manual_transmission: bool,
    pub sun_shadows: bool,
    pub planar_reflections: bool,
    pub display_mode: DisplayMode,
    pub resolution_preset: ResolutionPreset,
    pub vsync: bool,
    pub key_bindings: KeyBindings,
}

impl Default for GameOptions {
    fn default() -> Self {
        Self {
            audio_enabled: true,
            suspend_when_inactive: true,
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            speedometer_mph: false,
            speed_limiter_default: false,
            rain_effects_enabled: true,
            freeride_preset_index: 0,
            msaa_samples: 1,
            anisotropy: 1,
            draw_distance_multiplier: 1.0,
            mouse_sensitivity: DEFAULT_MOUSE_SENSITIVITY,
            invert_mouse_y: false,
            manual_transmission: false,
            sun_shadows: true,
            planar_reflections: true,
            display_mode: DisplayMode::Windowed,
            resolution_preset: ResolutionPreset::R1280x720,
            vsync: true,
            key_bindings: KeyBindings::default(),
        }
    }
}

fn sanitize_msaa(samples: u32) -> u32 {
    if samples == 4 {
        4
    } else {
        1
    }
}

fn sanitize_anisotropy(clamp: u16) -> u16 {
    match clamp {
        16 => 16,
        4 => 4,
        _ => 1,
    }
}

fn sanitize_draw_distance(mult: f32) -> f32 {
    if !mult.is_finite() {
        return 1.0;
    }
    if mult < 0.875 {
        0.75
    } else if mult > 1.25 {
        1.5
    } else {
        1.0
    }
}

/// Sanitizes mouse sensitivity to one of the allowed discrete steps
/// `[0.5, 0.75, 1.0, 1.5, 2.0]`, falling back to `1.0` for non-finite values.
#[must_use]
pub fn sanitize_mouse_sensitivity(value: f32) -> f32 {
    if !value.is_finite() {
        return DEFAULT_MOUSE_SENSITIVITY;
    }
    let mut best = MOUSE_SENSITIVITY_STEPS[0];
    let mut best_dist = (value - best).abs();
    for &step in &MOUSE_SENSITIVITY_STEPS[1..] {
        let dist = (value - step).abs();
        if dist < best_dist {
            best = step;
            best_dist = dist;
        }
    }
    best
}

fn cycle_index(current: usize, len: usize, delta: i32) -> usize {
    let step = if delta < 0 { -1 } else { 1 };
    (current as isize + step).rem_euclid(len as isize) as usize
}

fn sanitize_volume(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

fn step_volume(current: f32, fallback: f32, delta: i32) -> f32 {
    let base = sanitize_volume(current, fallback);
    let next = (base + VOLUME_STEP * delta as f32).clamp(0.0, 1.0);
    (next * 100.0).round() / 100.0
}

impl GameOptions {
    /// Returns effective `(music_volume, sfx_volume)` honoring the master
    /// `audio_enabled` toggle. Returns `(0.0, 0.0)` when `audio_enabled` is `false`.
    #[must_use]
    pub fn effective_volume_levels(&self) -> (f32, f32) {
        if !self.audio_enabled {
            return (0.0, 0.0);
        }
        (
            sanitize_volume(self.music_volume, DEFAULT_MUSIC_VOLUME),
            sanitize_volume(self.sfx_volume, DEFAULT_SFX_VOLUME),
        )
    }

    /// Returns the 20 Czech options menu rows in display order.
    pub fn menu_items(&self) -> Vec<String> {
        let music = sanitize_volume(self.music_volume, DEFAULT_MUSIC_VOLUME);
        let sfx = sanitize_volume(self.sfx_volume, DEFAULT_SFX_VOLUME);
        let msaa = sanitize_msaa(self.msaa_samples);
        let aniso = sanitize_anisotropy(self.anisotropy);
        let draw_dist = sanitize_draw_distance(self.draw_distance_multiplier);
        let mouse_sens = sanitize_mouse_sensitivity(self.mouse_sensitivity);
        vec![
            format!("Hlasitost hudby: {} %", (music * 100.0).round() as u32),
            format!("Hlasitost zvuků: {} %", (sfx * 100.0).round() as u32),
            format!(
                "Jednotky rychlosti: {}",
                if self.speedometer_mph { "MPH" } else { "KM/H" }
            ),
            format!(
                "Omezovač rychlosti (F5): {}",
                if self.speed_limiter_default {
                    "ZAPNUTO"
                } else {
                    "VYPNUTO"
                }
            ),
            format!(
                "Efekty počasí a částic: {}",
                if self.rain_effects_enabled {
                    "ZAPNUTO"
                } else {
                    "VYPNUTO"
                }
            ),
            format!(
                "Vyhlazování (MSAA): {}",
                if msaa == 4 { "4x" } else { "VYPNUTO" }
            ),
            format!(
                "Anizotropní filtrování: {}",
                match aniso {
                    16 => "16x",
                    4 => "4x",
                    _ => "VYPNUTO",
                }
            ),
            format!("Dohlednost: {} %", (draw_dist * 100.0).round() as u32),
            format!("Citlivost myši: {} %", (mouse_sens * 100.0).round() as u32),
            format!(
                "Invertovat osu Y: {}",
                if self.invert_mouse_y {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            format!(
                "Převodovka: {}",
                if self.manual_transmission {
                    "Manuální"
                } else {
                    "Automatická"
                }
            ),
            format!(
                "Sluneční stíny: {}",
                if self.sun_shadows {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            format!(
                "Odrazy vody/zrcadel: {}",
                if self.planar_reflections {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            format!("Režim zobrazení: {}", self.display_mode.label()),
            format!("Rozlišení: {}", self.resolution_preset.label()),
            format!("VSync: {}", if self.vsync { "Zapnuto" } else { "Vypnuto" }),
            format!("Rozložení kláves: {}", self.key_bindings.preset_label()),
            format!(
                "Zvuk: {}",
                if self.audio_enabled {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            format!(
                "Pozastavit na pozadí: {}",
                if self.suspend_when_inactive {
                    "Zapnuto"
                } else {
                    "Vypnuto"
                }
            ),
            "Zpět".to_string(),
        ]
    }

    /// Returns the extended 21-row Czech options menu inserting
    /// `"Nastavení kláves..."` at [`OPTIONS_ROW_CONTROLS_SUBMENU`] (19) and
    /// `"Zpět"` at [`OPTIONS_ROW_BACK`] (20).
    pub fn menu_items_extended(&self) -> Vec<String> {
        let mut items = self.menu_items();
        if let Some(back) = items.pop() {
            items.push("Nastavení kláves...".to_string());
            items.push(back);
        }
        items
    }

    /// Adjusts the selected options row for the **legacy 20-row**
    /// [`Self::menu_items`] layout ([`OPTIONS_MENU_ITEM_COUNT`] = `20`).
    ///
    /// - Rows `0..=18`: adjust the corresponding option in place and return
    ///   `false`.
    /// - Row `19`: legacy `"Zpět"` row — returns `true` when confirmed with
    ///   `delta == 0`.
    ///
    /// # Row-19 split with [`Self::menu_items_extended`]
    ///
    /// [`Self::menu_items_extended`] ([`OPTIONS_MENU_EXTENDED_ITEM_COUNT`] =
    /// `21`) inserts `"Nastavení kláves..."` at [`OPTIONS_ROW_CONTROLS_SUBMENU`]
    /// (`19`) and shifts `"Zpět"` to [`OPTIONS_ROW_BACK`] (`20`). Callers
    /// rendering the 21-row layout must use [`Self::adjust_item_extended`] (or
    /// intercept rows `19` and `20` before delegating rows `0..19`), because
    /// `adjust_item(19, 0)` treats row `19` as the legacy `"Zpět"` row rather
    /// than `"Nastavení kláves..."`.
    pub fn adjust_item(&mut self, index: usize, delta: i32) -> bool {
        match index {
            0 => {
                self.music_volume = step_volume(self.music_volume, DEFAULT_MUSIC_VOLUME, delta);
                false
            }
            1 => {
                self.sfx_volume = step_volume(self.sfx_volume, DEFAULT_SFX_VOLUME, delta);
                false
            }
            2 => {
                self.speedometer_mph = !self.speedometer_mph;
                false
            }
            3 => {
                self.speed_limiter_default = !self.speed_limiter_default;
                false
            }
            4 => {
                self.rain_effects_enabled = !self.rain_effects_enabled;
                false
            }
            5 => {
                self.msaa_samples = if sanitize_msaa(self.msaa_samples) == 4 {
                    1
                } else {
                    4
                };
                false
            }
            6 => {
                let current = ANISOTROPY_STEPS
                    .iter()
                    .position(|&v| v == sanitize_anisotropy(self.anisotropy))
                    .unwrap_or(0);
                self.anisotropy =
                    ANISOTROPY_STEPS[cycle_index(current, ANISOTROPY_STEPS.len(), delta)];
                false
            }
            7 => {
                let snapped = sanitize_draw_distance(self.draw_distance_multiplier);
                let current = DRAW_DISTANCE_STEPS
                    .iter()
                    .position(|&v| (v - snapped).abs() < 1e-4)
                    .unwrap_or(1);
                self.draw_distance_multiplier =
                    DRAW_DISTANCE_STEPS[cycle_index(current, DRAW_DISTANCE_STEPS.len(), delta)];
                false
            }
            8 => {
                let snapped = sanitize_mouse_sensitivity(self.mouse_sensitivity);
                let current = MOUSE_SENSITIVITY_STEPS
                    .iter()
                    .position(|&v| (v - snapped).abs() < 1e-4)
                    .unwrap_or(2);
                self.mouse_sensitivity = MOUSE_SENSITIVITY_STEPS
                    [cycle_index(current, MOUSE_SENSITIVITY_STEPS.len(), delta)];
                false
            }
            9 => {
                self.invert_mouse_y = !self.invert_mouse_y;
                false
            }
            10 => {
                self.manual_transmission = !self.manual_transmission;
                false
            }
            11 => {
                self.sun_shadows = !self.sun_shadows;
                false
            }
            12 => {
                self.planar_reflections = !self.planar_reflections;
                false
            }
            13 => {
                self.display_mode = self.display_mode.cycle(delta);
                false
            }
            14 => {
                self.resolution_preset = self.resolution_preset.cycle(delta);
                false
            }
            15 => {
                self.vsync = !self.vsync;
                false
            }
            16 => {
                self.key_bindings.cycle_preset(delta);
                false
            }
            17 => {
                self.audio_enabled = !self.audio_enabled;
                false
            }
            18 => {
                self.suspend_when_inactive = !self.suspend_when_inactive;
                false
            }
            19 => delta == 0,
            _ => false,
        }
    }

    /// Adjusts the selected options row for the **extended 21-row**
    /// [`Self::menu_items_extended`] layout ([`OPTIONS_MENU_EXTENDED_ITEM_COUNT`]
    /// = `21`).
    ///
    /// - Rows `0..19`: delegates to [`Self::adjust_item`] and returns
    ///   [`ExtendedOptionsAction::Stay`].
    /// - Row [`OPTIONS_ROW_CONTROLS_SUBMENU`] (`19`, `"Nastavení kláves..."`):
    ///   returns [`ExtendedOptionsAction::OpenControlsSubmenu`] when
    ///   `delta == 0`, otherwise [`ExtendedOptionsAction::Stay`].
    /// - Row [`OPTIONS_ROW_BACK`] (`20`, `"Zpět"`): returns
    ///   [`ExtendedOptionsAction::Back`] when `delta == 0`, otherwise
    ///   [`ExtendedOptionsAction::Stay`].
    #[must_use]
    pub fn adjust_item_extended(&mut self, index: usize, delta: i32) -> ExtendedOptionsAction {
        match index {
            OPTIONS_ROW_CONTROLS_SUBMENU => {
                if delta == 0 {
                    ExtendedOptionsAction::OpenControlsSubmenu
                } else {
                    ExtendedOptionsAction::Stay
                }
            }
            OPTIONS_ROW_BACK => {
                if delta == 0 {
                    ExtendedOptionsAction::Back
                } else {
                    ExtendedOptionsAction::Stay
                }
            }
            idx if idx < OPTIONS_ROW_CONTROLS_SUBMENU => {
                let _ = self.adjust_item(idx, delta);
                ExtendedOptionsAction::Stay
            }
            _ => ExtendedOptionsAction::Stay,
        }
    }

    /// Serializes options into the deterministic `LHR_OPTIONS_V2` key=value format.
    pub fn serialize(&self) -> String {
        let music = sanitize_volume(self.music_volume, DEFAULT_MUSIC_VOLUME);
        let sfx = sanitize_volume(self.sfx_volume, DEFAULT_SFX_VOLUME);
        let msaa = sanitize_msaa(self.msaa_samples);
        let aniso = sanitize_anisotropy(self.anisotropy);
        let draw_dist = sanitize_draw_distance(self.draw_distance_multiplier);
        let mouse_sens = sanitize_mouse_sensitivity(self.mouse_sensitivity);
        let mut out = String::with_capacity(768);
        let _ = writeln!(out, "{OPTIONS_HEADER_V2}");
        let _ = writeln!(out, "audio_enabled={}", self.audio_enabled);
        let _ = writeln!(out, "suspend_when_inactive={}", self.suspend_when_inactive);
        let _ = writeln!(out, "music_volume={music:.4}");
        let _ = writeln!(out, "sfx_volume={sfx:.4}");
        let _ = writeln!(out, "speedometer_mph={}", self.speedometer_mph);
        let _ = writeln!(out, "speed_limiter_default={}", self.speed_limiter_default);
        let _ = writeln!(out, "rain_effects_enabled={}", self.rain_effects_enabled);
        let _ = writeln!(out, "freeride_preset_index={}", self.freeride_preset_index);
        let _ = writeln!(out, "msaa_samples={msaa}");
        let _ = writeln!(out, "anisotropy={aniso}");
        let _ = writeln!(out, "draw_distance_multiplier={draw_dist:.2}");
        let _ = writeln!(out, "mouse_sensitivity={mouse_sens:.2}");
        let _ = writeln!(out, "invert_mouse_y={}", self.invert_mouse_y);
        let _ = writeln!(out, "manual_transmission={}", self.manual_transmission);
        let _ = writeln!(out, "sun_shadows={}", self.sun_shadows);
        let _ = writeln!(out, "planar_reflections={}", self.planar_reflections);
        let _ = writeln!(out, "display_mode={}", self.display_mode.as_token());
        let _ = writeln!(out, "resolution_preset={}", self.resolution_preset.label());
        let _ = writeln!(out, "vsync={}", self.vsync);
        for action in BindableAction::ALL {
            let raw = self.key_bindings.key_for(action).trim();
            let token = if is_valid_key_token(raw) {
                raw
            } else {
                action.default_key()
            };
            let _ = writeln!(out, "{}={token}", action.config_key());
        }
        out
    }

    /// Parses options from `LHR_OPTIONS_V1` (defaulting new graphics fields) or
    /// `LHR_OPTIONS_V2` key=value format with finite/clamped validation.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut lines = raw
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));

        let header = lines
            .next()
            .ok_or_else(|| "options file is empty".to_string())?;
        if header != OPTIONS_HEADER_V1 && header != OPTIONS_HEADER_V2 {
            return Err(format!(
                "invalid options header '{header}': expected '{OPTIONS_HEADER_V1}' or '{OPTIONS_HEADER_V2}'"
            ));
        }

        let mut options = Self::default();
        for line in lines {
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!(
                    "malformed options line '{line}': expected key=value"
                ));
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "audio_enabled" => {
                    options.audio_enabled = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid audio_enabled '{value}': {e}"))?;
                }
                "suspend_when_inactive" => {
                    options.suspend_when_inactive = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid suspend_when_inactive '{value}': {e}"))?;
                }
                "music_volume" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid music_volume '{value}': {e}"))?;
                    if !parsed.is_finite() {
                        return Err(format!("non-finite music_volume '{value}'"));
                    }
                    options.music_volume = parsed.clamp(0.0, 1.0);
                }
                "sfx_volume" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid sfx_volume '{value}': {e}"))?;
                    if !parsed.is_finite() {
                        return Err(format!("non-finite sfx_volume '{value}'"));
                    }
                    options.sfx_volume = parsed.clamp(0.0, 1.0);
                }
                "speedometer_mph" => {
                    options.speedometer_mph = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid speedometer_mph '{value}': {e}"))?;
                }
                "speed_limiter_default" => {
                    options.speed_limiter_default = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid speed_limiter_default '{value}': {e}"))?;
                }
                "rain_effects_enabled" => {
                    options.rain_effects_enabled = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid rain_effects_enabled '{value}': {e}"))?;
                }
                "freeride_preset_index" => {
                    options.freeride_preset_index = value
                        .parse::<usize>()
                        .map_err(|e| format!("invalid freeride_preset_index '{value}': {e}"))?;
                }
                "msaa_samples" => {
                    let parsed = value
                        .parse::<u32>()
                        .map_err(|e| format!("invalid msaa_samples '{value}': {e}"))?;
                    if !matches!(parsed, 1 | 4) {
                        return Err(format!(
                            "unsupported msaa_samples '{value}': expected 1 or 4"
                        ));
                    }
                    options.msaa_samples = parsed;
                }
                "anisotropy" => {
                    let parsed = value
                        .parse::<u16>()
                        .map_err(|e| format!("invalid anisotropy '{value}': {e}"))?;
                    if !matches!(parsed, 1 | 4 | 16) {
                        return Err(format!(
                            "unsupported anisotropy '{value}': expected 1, 4, or 16"
                        ));
                    }
                    options.anisotropy = parsed;
                }
                "draw_distance_multiplier" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid draw_distance_multiplier '{value}': {e}"))?;
                    if !parsed.is_finite() || parsed <= 0.0 {
                        return Err(format!("invalid draw_distance_multiplier '{value}'"));
                    }
                    options.draw_distance_multiplier = sanitize_draw_distance(parsed);
                }
                "mouse_sensitivity" => {
                    let parsed = value
                        .parse::<f32>()
                        .map_err(|e| format!("invalid mouse_sensitivity '{value}': {e}"))?;
                    options.mouse_sensitivity = sanitize_mouse_sensitivity(parsed);
                }
                "invert_mouse_y" => {
                    options.invert_mouse_y = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid invert_mouse_y '{value}': {e}"))?;
                }
                "manual_transmission" => {
                    options.manual_transmission = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid manual_transmission '{value}': {e}"))?;
                }
                "sun_shadows" => {
                    options.sun_shadows = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid sun_shadows '{value}': {e}"))?;
                }
                "planar_reflections" => {
                    options.planar_reflections = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid planar_reflections '{value}': {e}"))?;
                }
                "display_mode" => {
                    options.display_mode = DisplayMode::parse_token(value)?;
                }
                "resolution_preset" => {
                    options.resolution_preset = ResolutionPreset::parse_token(value)?;
                }
                "vsync" => {
                    options.vsync = value
                        .parse::<bool>()
                        .map_err(|e| format!("invalid vsync '{value}': {e}"))?;
                }
                other => {
                    if let Some(action) = BindableAction::from_config_key(other) {
                        if !options.key_bindings.rebind(action, value) {
                            return Err(format!("invalid {other} key token '{value}'"));
                        }
                    }
                }
            }
        }

        Ok(options)
    }

    /// Writes `options.lhropt` into `dir`, creating `dir` if needed.
    pub fn save_to_dir(&self, dir: &Path) -> Result<PathBuf, String> {
        fs::create_dir_all(dir)
            .map_err(|e| format!("failed to create options dir '{}': {e}", dir.display()))?;
        let path = dir.join(OPTIONS_FILENAME);
        fs::write(&path, self.serialize())
            .map_err(|e| format!("failed to write options file '{}': {e}", path.display()))?;
        Ok(path)
    }

    /// Reads `options.lhropt` from `dir`, falling back to [`Self::default`] if absent or invalid.
    pub fn load_from_dir(dir: &Path) -> Self {
        let path = dir.join(OPTIONS_FILENAME);
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse(&raw).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "lhr_game_options_{tag}_{}_{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_and_menu_items_match_spec() {
        let opts = GameOptions::default();
        assert!(opts.audio_enabled);
        assert!(opts.suspend_when_inactive);
        assert_eq!(opts.music_volume, 0.75);
        assert_eq!(opts.sfx_volume, 0.85);
        assert!(!opts.speedometer_mph);
        assert!(!opts.speed_limiter_default);
        assert!(opts.rain_effects_enabled);
        assert_eq!(opts.freeride_preset_index, 0);
        assert_eq!(opts.msaa_samples, 1);
        assert_eq!(opts.anisotropy, 1);
        assert_eq!(opts.draw_distance_multiplier, 1.0);
        assert_eq!(opts.mouse_sensitivity, 1.0);
        assert!(!opts.invert_mouse_y);
        assert!(!opts.manual_transmission);
        assert!(opts.sun_shadows);
        assert!(opts.planar_reflections);
        assert_eq!(opts.display_mode, DisplayMode::Windowed);
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1280x720);
        assert_eq!(opts.resolution_preset.dimensions(), [1280, 720]);
        assert!(opts.vsync);
        assert_eq!(opts.key_bindings, KeyBindings::classic_wasd());

        let items = opts.menu_items();
        assert_eq!(items.len(), 20);
        assert_eq!(
            items,
            vec![
                "Hlasitost hudby: 75 %",
                "Hlasitost zvuků: 85 %",
                "Jednotky rychlosti: KM/H",
                "Omezovač rychlosti (F5): VYPNUTO",
                "Efekty počasí a částic: ZAPNUTO",
                "Vyhlazování (MSAA): VYPNUTO",
                "Anizotropní filtrování: VYPNUTO",
                "Dohlednost: 100 %",
                "Citlivost myši: 100 %",
                "Invertovat osu Y: Vypnuto",
                "Převodovka: Automatická",
                "Sluneční stíny: Zapnuto",
                "Odrazy vody/zrcadel: Zapnuto",
                "Režim zobrazení: V okně",
                "Rozlišení: 1280x720",
                "VSync: Zapnuto",
                "Rozložení kláves: Klasické (WASD)",
                "Zvuk: Zapnuto",
                "Pozastavit na pozadí: Zapnuto",
                "Zpět",
            ]
        );
    }

    #[test]
    fn adjust_item_updates_volumes_toggles_graphics_controls_and_back_action() {
        let mut opts = GameOptions::default();

        assert!(!opts.adjust_item(0, 1));
        assert!((opts.music_volume - 0.85).abs() < 1e-6);
        assert!(!opts.adjust_item(0, 5));
        assert_eq!(opts.music_volume, 1.0);
        assert!(!opts.adjust_item(0, -12));
        assert_eq!(opts.music_volume, 0.0);

        assert!(!opts.adjust_item(1, -2));
        assert!((opts.sfx_volume - 0.65).abs() < 1e-6);

        assert!(!opts.adjust_item(2, 0));
        assert!(opts.speedometer_mph);
        assert!(!opts.adjust_item(3, 1));
        assert!(opts.speed_limiter_default);
        assert!(!opts.adjust_item(4, -1));
        assert!(!opts.rain_effects_enabled);

        // MSAA toggle 1 <-> 4
        assert!(!opts.adjust_item(5, 1));
        assert_eq!(opts.msaa_samples, 4);
        assert!(!opts.adjust_item(5, 0));
        assert_eq!(opts.msaa_samples, 1);
        assert!(!opts.adjust_item(5, -1));
        assert_eq!(opts.msaa_samples, 4);

        // Anisotropy cycle 1 -> 4 -> 16 -> 1
        assert!(!opts.adjust_item(6, 1));
        assert_eq!(opts.anisotropy, 4);
        assert!(!opts.adjust_item(6, 1));
        assert_eq!(opts.anisotropy, 16);
        assert!(!opts.adjust_item(6, -1));
        assert_eq!(opts.anisotropy, 4);

        // Draw distance cycle 1.0 -> 1.5 -> 0.75 -> 1.0
        assert!(!opts.adjust_item(7, 1));
        assert_eq!(opts.draw_distance_multiplier, 1.5);
        assert!(!opts.adjust_item(7, 1));
        assert_eq!(opts.draw_distance_multiplier, 0.75);
        assert!(!opts.adjust_item(7, -1));
        assert_eq!(opts.draw_distance_multiplier, 1.5);

        // Mouse sensitivity cycle 1.0 -> 1.5 -> 2.0 -> 0.5 -> 0.75 -> 1.0
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 1.5);
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 2.0);
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 0.5);
        assert!(!opts.adjust_item(8, 1));
        assert_eq!(opts.mouse_sensitivity, 0.75);
        assert!(!opts.adjust_item(8, -1));
        assert_eq!(opts.mouse_sensitivity, 0.5);

        // Invert mouse Y toggle
        assert!(!opts.adjust_item(9, 1));
        assert!(opts.invert_mouse_y);
        assert!(!opts.adjust_item(9, 0));
        assert!(!opts.invert_mouse_y);
        assert!(!opts.adjust_item(9, -1));
        assert!(opts.invert_mouse_y);

        // Transmission toggle
        assert!(!opts.adjust_item(10, 1));
        assert!(opts.manual_transmission);
        assert!(!opts.adjust_item(10, 0));
        assert!(!opts.manual_transmission);
        assert!(!opts.adjust_item(10, -1));
        assert!(opts.manual_transmission);

        // Sun shadows toggle (index 11)
        assert!(!opts.adjust_item(11, 1));
        assert!(!opts.sun_shadows);
        assert!(!opts.adjust_item(11, 0));
        assert!(opts.sun_shadows);
        assert!(!opts.adjust_item(11, -1));
        assert!(!opts.sun_shadows);

        // Planar reflections toggle (index 12)
        assert!(!opts.adjust_item(12, 1));
        assert!(!opts.planar_reflections);
        assert!(!opts.adjust_item(12, 0));
        assert!(opts.planar_reflections);
        assert!(!opts.adjust_item(12, -1));
        assert!(!opts.planar_reflections);

        // Display mode cycle (index 13): Windowed -> Borderless -> Fullscreen -> Windowed
        assert!(!opts.adjust_item(13, 1));
        assert_eq!(opts.display_mode, DisplayMode::Borderless);
        assert!(!opts.adjust_item(13, 1));
        assert_eq!(opts.display_mode, DisplayMode::Fullscreen);
        assert!(!opts.adjust_item(13, -1));
        assert_eq!(opts.display_mode, DisplayMode::Borderless);

        // Resolution preset cycle (index 14): 720p -> 900p -> 1080p -> 900p -> 720p -> 1280x1024 -> 1024x768 -> 800x600 -> 2160p
        assert!(!opts.adjust_item(14, 1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1600x900);
        assert!(!opts.adjust_item(14, 1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1920x1080);
        assert!(!opts.adjust_item(14, -1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1600x900);
        assert!(!opts.adjust_item(14, -1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1280x720);
        assert!(!opts.adjust_item(14, -1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1280x1024);
        assert!(!opts.adjust_item(14, -1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R1024x768);
        assert!(!opts.adjust_item(14, -1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R800x600);
        assert!(!opts.adjust_item(14, -1));
        assert_eq!(opts.resolution_preset, ResolutionPreset::R3840x2160);

        // VSync toggle (index 15)
        assert!(!opts.adjust_item(15, 1));
        assert!(!opts.vsync);
        assert!(!opts.adjust_item(15, 0));
        assert!(opts.vsync);
        assert!(!opts.adjust_item(15, -1));
        assert!(!opts.vsync);

        // Key bindings preset cycle (index 16)
        assert!(!opts.adjust_item(16, 1));
        assert_eq!(opts.key_bindings, KeyBindings::arrows_left_handed());
        assert!(!opts.adjust_item(16, -1));
        assert_eq!(opts.key_bindings, KeyBindings::classic_wasd());
        assert!(!opts.adjust_item(16, 0));
        assert_eq!(opts.key_bindings, KeyBindings::arrows_left_handed());

        // Audio enabled toggle (index 17)
        assert!(!opts.adjust_item(17, 1));
        assert!(!opts.audio_enabled);
        assert!(!opts.adjust_item(17, 0));
        assert!(opts.audio_enabled);
        assert!(!opts.adjust_item(17, -1));
        assert!(!opts.audio_enabled);

        // Suspend when inactive toggle (index 18)
        assert!(!opts.adjust_item(18, 1));
        assert!(!opts.suspend_when_inactive);
        assert!(!opts.adjust_item(18, 0));
        assert!(opts.suspend_when_inactive);
        assert!(!opts.adjust_item(18, -1));
        assert!(!opts.suspend_when_inactive);

        // Back row at index 19
        assert!(!opts.adjust_item(19, 1));
        assert!(!opts.adjust_item(19, -1));
        assert!(opts.adjust_item(19, 0));
        assert!(!opts.adjust_item(99, 0));

        let items = opts.menu_items();
        assert_eq!(items.len(), 20);
        assert_eq!(items[2], "Jednotky rychlosti: MPH");
        assert_eq!(items[3], "Omezovač rychlosti (F5): ZAPNUTO");
        assert_eq!(items[4], "Efekty počasí a částic: VYPNUTO");
        assert_eq!(items[5], "Vyhlazování (MSAA): 4x");
        assert_eq!(items[6], "Anizotropní filtrování: 4x");
        assert_eq!(items[7], "Dohlednost: 150 %");
        assert_eq!(items[8], "Citlivost myši: 50 %");
        assert_eq!(items[9], "Invertovat osu Y: Zapnuto");
        assert_eq!(items[10], "Převodovka: Manuální");
        assert_eq!(items[11], "Sluneční stíny: Vypnuto");
        assert_eq!(items[12], "Odrazy vody/zrcadel: Vypnuto");
        assert_eq!(items[13], "Režim zobrazení: Bezrámečkové");
        assert_eq!(items[14], "Rozlišení: 3840x2160");
        assert_eq!(items[15], "VSync: Vypnuto");
        assert_eq!(items[16], "Rozložení kláves: Šipky / Levák");
        assert_eq!(items[17], "Zvuk: Vypnuto");
        assert_eq!(items[18], "Pozastavit na pozadí: Vypnuto");
        assert_eq!(items[19], "Zpět");
    }

    #[test]
    fn serialize_and_parse_v1_v2_roundtrip_and_validation() {
        let mut custom_keys = KeyBindings::classic_wasd();
        assert!(custom_keys.rebind(BindableAction::Interact, "KeyF"));
        assert!(custom_keys.rebind(BindableAction::SniperScope, "KeyT"));
        assert!(custom_keys.rebind(BindableAction::Garage, "F8"));

        let opts = GameOptions {
            audio_enabled: false,
            suspend_when_inactive: false,
            music_volume: 0.4,
            sfx_volume: 0.9,
            speedometer_mph: true,
            speed_limiter_default: true,
            rain_effects_enabled: false,
            freeride_preset_index: 3,
            msaa_samples: 4,
            anisotropy: 16,
            draw_distance_multiplier: 1.5,
            mouse_sensitivity: 1.5,
            invert_mouse_y: true,
            manual_transmission: true,
            sun_shadows: false,
            planar_reflections: false,
            display_mode: DisplayMode::Fullscreen,
            resolution_preset: ResolutionPreset::R2560x1440,
            vsync: false,
            key_bindings: custom_keys,
        };
        let raw = opts.serialize();
        assert!(raw.starts_with("LHR_OPTIONS_V2\n"));
        assert!(raw.contains("sun_shadows=false\n"));
        assert!(raw.contains("planar_reflections=false\n"));
        assert!(raw.contains("display_mode=fullscreen\n"));
        assert!(raw.contains("resolution_preset=2560x1440\n"));
        assert!(raw.contains("vsync=false\n"));
        assert!(raw.contains("key_interact=KeyF\n"));
        assert!(raw.contains("key_sniper_scope=KeyT\n"));
        assert!(raw.contains("key_garage=F8\n"));
        let parsed = GameOptions::parse(&raw).expect("valid V2 options should parse");
        assert_eq!(parsed, opts);

        // V1 backward compatibility: missing graphics/control/display/keybind fields default cleanly.
        let v1_raw = "LHR_OPTIONS_V1\nmusic_volume=0.5\nspeedometer_mph=true\n";
        let v1_parsed = GameOptions::parse(v1_raw).expect("V1 options should remain readable");
        assert_eq!(v1_parsed.music_volume, 0.5);
        assert!(v1_parsed.speedometer_mph);
        assert_eq!(v1_parsed.msaa_samples, 1);
        assert_eq!(v1_parsed.anisotropy, 1);
        assert_eq!(v1_parsed.draw_distance_multiplier, 1.0);
        assert_eq!(v1_parsed.mouse_sensitivity, 1.0);
        assert!(!v1_parsed.invert_mouse_y);
        assert!(!v1_parsed.manual_transmission);
        assert!(v1_parsed.sun_shadows);
        assert!(v1_parsed.planar_reflections);
        assert_eq!(v1_parsed.display_mode, DisplayMode::Windowed);
        assert_eq!(v1_parsed.resolution_preset, ResolutionPreset::R1280x720);
        assert!(v1_parsed.vsync);
        assert_eq!(v1_parsed.key_bindings, KeyBindings::classic_wasd());

        // Earlier V2 files without the newer display/vsync/keybind keys default cleanly.
        let old_v2_raw =
            "LHR_OPTIONS_V2\nmsaa_samples=4\nanisotropy=16\ndraw_distance_multiplier=1.50\nmanual_transmission=true\n";
        let old_v2_parsed =
            GameOptions::parse(old_v2_raw).expect("legacy V2 options should remain readable");
        assert_eq!(old_v2_parsed.msaa_samples, 4);
        assert_eq!(old_v2_parsed.anisotropy, 16);
        assert_eq!(old_v2_parsed.draw_distance_multiplier, 1.5);
        assert_eq!(old_v2_parsed.mouse_sensitivity, 1.0);
        assert!(!old_v2_parsed.invert_mouse_y);
        assert!(old_v2_parsed.manual_transmission);
        assert!(old_v2_parsed.sun_shadows);
        assert!(old_v2_parsed.planar_reflections);
        assert_eq!(old_v2_parsed.display_mode, DisplayMode::Windowed);
        assert_eq!(old_v2_parsed.resolution_preset, ResolutionPreset::R1280x720);
        assert!(old_v2_parsed.vsync);
        assert_eq!(old_v2_parsed.key_bindings, KeyBindings::classic_wasd());

        // NaN and out-of-range mouse_sensitivity sanitize cleanly to valid steps.
        assert_eq!(sanitize_mouse_sensitivity(f32::NAN), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(f32::INFINITY), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(f32::NEG_INFINITY), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(-5.0), 0.5);
        assert_eq!(sanitize_mouse_sensitivity(0.0), 0.5);
        assert_eq!(sanitize_mouse_sensitivity(0.6), 0.5);
        assert_eq!(sanitize_mouse_sensitivity(0.8), 0.75);
        assert_eq!(sanitize_mouse_sensitivity(1.1), 1.0);
        assert_eq!(sanitize_mouse_sensitivity(1.6), 1.5);
        assert_eq!(sanitize_mouse_sensitivity(99.0), 2.0);

        let sanitized_parse = GameOptions::parse("LHR_OPTIONS_V2\nmouse_sensitivity=NaN\n")
            .expect("NaN mouse_sensitivity should sanitize to default");
        assert_eq!(sanitized_parse.mouse_sensitivity, 1.0);
        let high_parse = GameOptions::parse("LHR_OPTIONS_V2\nmouse_sensitivity=10.0\n")
            .expect("out-of-range high mouse_sensitivity should sanitize to 2.0");
        assert_eq!(high_parse.mouse_sensitivity, 2.0);
        let low_parse = GameOptions::parse("LHR_OPTIONS_V2\nmouse_sensitivity=-2.0\n")
            .expect("out-of-range low mouse_sensitivity should sanitize to 0.5");
        assert_eq!(low_parse.mouse_sensitivity, 0.5);

        // Out-of-range finite volumes clamp to 0.0..=1.0.
        let clamped = GameOptions::parse("LHR_OPTIONS_V1\nmusic_volume=2.5\nsfx_volume=-0.5\n")
            .expect("finite volumes should clamp");
        assert_eq!(clamped.music_volume, 1.0);
        assert_eq!(clamped.sfx_volume, 0.0);

        // Non-finite volumes, invalid graphics/display/keybind values, and bad headers are rejected.
        assert!(GameOptions::parse("LHR_OPTIONS_V1\nmusic_volume=NaN\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V1\nsfx_volume=inf\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nmsaa_samples=8\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nanisotropy=2\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\ndraw_distance_multiplier=NaN\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\ndraw_distance_multiplier=-1.0\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nsun_shadows=maybe\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nplanar_reflections=2\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\ndisplay_mode=ultrawide\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nresolution_preset=640x480\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nvsync=maybe\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\naudio_enabled=maybe\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nsuspend_when_inactive=2\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nkey_interact=\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V2\nkey_reload=bad token\n").is_err());
        assert!(GameOptions::parse("WRONG_HEADER\nmusic_volume=0.5\n").is_err());
        assert!(GameOptions::parse("LHR_OPTIONS_V1\nmalformed_line\n").is_err());
    }

    #[test]
    fn display_mode_and_resolution_preset_cycling_and_dimensions() {
        assert_eq!(DisplayMode::Windowed.label(), "V okně");
        assert_eq!(DisplayMode::Borderless.label(), "Bezrámečkové");
        assert_eq!(DisplayMode::Fullscreen.label(), "Celá obrazovka");
        assert_eq!(DisplayMode::Windowed.next(), DisplayMode::Borderless);
        assert_eq!(DisplayMode::Borderless.next(), DisplayMode::Fullscreen);
        assert_eq!(DisplayMode::Fullscreen.next(), DisplayMode::Windowed);
        assert_eq!(DisplayMode::Windowed.prev(), DisplayMode::Fullscreen);
        assert_eq!(DisplayMode::Fullscreen.prev(), DisplayMode::Borderless);
        assert_eq!(DisplayMode::Borderless.prev(), DisplayMode::Windowed);

        let expected_res = [
            (ResolutionPreset::R800x600, [800, 600], "800x600"),
            (ResolutionPreset::R1024x768, [1024, 768], "1024x768"),
            (ResolutionPreset::R1280x1024, [1280, 1024], "1280x1024"),
            (ResolutionPreset::R1280x720, [1280, 720], "1280x720"),
            (ResolutionPreset::R1600x900, [1600, 900], "1600x900"),
            (ResolutionPreset::R1920x1080, [1920, 1080], "1920x1080"),
            (ResolutionPreset::R2560x1440, [2560, 1440], "2560x1440"),
            (ResolutionPreset::R3840x2160, [3840, 2160], "3840x2160"),
        ];
        for (idx, &(preset, dims, label)) in expected_res.iter().enumerate() {
            assert_eq!(preset.dimensions(), dims);
            assert_eq!(preset.label(), label);
            let next_expected = expected_res[(idx + 1) % expected_res.len()].0;
            let prev_expected = expected_res[(idx + expected_res.len() - 1) % expected_res.len()].0;
            assert_eq!(preset.next(), next_expected);
            assert_eq!(preset.prev(), prev_expected);
            assert_eq!(ResolutionPreset::parse_token(label), Ok(preset));
        }
    }

    #[test]
    fn key_bindings_defaults_rebind_presets_and_reset() {
        let mut kb = KeyBindings::default();
        assert_eq!(kb.preset_label(), "Klasické (WASD)");
        assert!(!kb.is_left_handed_preset());
        assert_eq!(kb.key_for(BindableAction::Interact), "KeyE");
        assert_eq!(kb.key_for(BindableAction::Reload), "KeyR");
        assert_eq!(kb.key_for(BindableAction::SniperScope), "KeyZ");
        assert_eq!(kb.key_for(BindableAction::HandbrakeJump), "Space");
        assert_eq!(kb.key_for(BindableAction::Crouch), "ControlLeft");
        assert_eq!(kb.key_for(BindableAction::PoliceSiren), "KeyK");
        assert_eq!(kb.key_for(BindableAction::MeleeBlock), "KeyB");
        assert_eq!(kb.key_for(BindableAction::ShiftUp), "KeyX");
        assert_eq!(kb.key_for(BindableAction::ShiftDown), "KeyV");
        assert_eq!(kb.key_for(BindableAction::RadioNext), "KeyN");
        assert_eq!(kb.key_for(BindableAction::RadioPrev), "KeyB");
        assert_eq!(kb.key_for(BindableAction::Garage), "F6");
        assert_eq!(kb.key_for(BindableAction::Gunshop), "F7");
        assert!(kb.matches_token(BindableAction::Interact, "keye"));

        // Rebind updates action and switches preset label to "Vlastní".
        assert!(kb.rebind(BindableAction::Interact, "KeyF"));
        assert_eq!(kb.key_for(BindableAction::Interact), "KeyF");
        assert_eq!(kb.preset_label(), "Vlastní");
        assert!(!kb.is_left_handed_preset());

        // Invalid tokens are rejected without mutating.
        assert!(!kb.rebind(BindableAction::Interact, ""));
        assert!(!kb.rebind(BindableAction::Interact, "   "));
        assert!(!kb.rebind(BindableAction::Interact, "Key F"));
        assert!(!kb.rebind(BindableAction::Interact, "KeyF=bad"));
        assert_eq!(kb.key_for(BindableAction::Interact), "KeyF");

        // Reset restores authentic Mafia defaults.
        kb.reset_defaults();
        assert_eq!(kb, KeyBindings::classic_wasd());
        assert_eq!(kb.preset_label(), "Klasické (WASD)");

        // Preset cycling alternates Klasické (WASD) <-> Šipky / Levák.
        kb.cycle_preset(1);
        assert_eq!(kb, KeyBindings::arrows_left_handed());
        assert!(kb.is_left_handed_preset());
        assert_eq!(kb.preset_label(), "Šipky / Levák");
        assert_eq!(kb.key_for(BindableAction::Crouch), "ControlRight");
        assert_eq!(kb.key_for(BindableAction::ShiftUp), "PageUp");
        assert_eq!(kb.key_for(BindableAction::ShiftDown), "PageDown");
        kb.cycle_preset(1);
        assert_eq!(kb, KeyBindings::classic_wasd());
        assert!(!kb.is_left_handed_preset());
    }

    #[test]
    fn save_and_load_from_dir_with_default_fallback() {
        let dir = unique_temp_dir("roundtrip");
        // Missing directory/file falls back to defaults.
        assert_eq!(GameOptions::load_from_dir(&dir), GameOptions::default());

        let mut custom_keys = KeyBindings::arrows_left_handed();
        assert!(custom_keys.rebind(BindableAction::Reload, "KeyU"));
        let expected = GameOptions {
            audio_enabled: false,
            suspend_when_inactive: false,
            music_volume: 0.35,
            sfx_volume: 0.6,
            speedometer_mph: true,
            speed_limiter_default: false,
            rain_effects_enabled: false,
            freeride_preset_index: 2,
            msaa_samples: 4,
            anisotropy: 4,
            draw_distance_multiplier: 0.75,
            mouse_sensitivity: 2.0,
            invert_mouse_y: true,
            manual_transmission: true,
            sun_shadows: false,
            planar_reflections: true,
            display_mode: DisplayMode::Borderless,
            resolution_preset: ResolutionPreset::R1920x1080,
            vsync: false,
            key_bindings: custom_keys,
        };
        let path = expected.save_to_dir(&dir).expect("save should succeed");
        assert_eq!(path, dir.join("options.lhropt"));
        assert_eq!(GameOptions::load_from_dir(&dir), expected);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_19_bindable_actions_metadata_presets_and_mouse_tokens() {
        assert_eq!(BindableAction::ALL.len(), 19);

        let mut seen_keys = std::collections::HashSet::new();
        for action in BindableAction::ALL {
            assert!(
                seen_keys.insert(action.config_key()),
                "duplicate config key {}",
                action.config_key()
            );
            assert_eq!(
                BindableAction::from_config_key(action.config_key()),
                Some(action)
            );
            assert!(!action.czech_label().is_empty());
            assert!(is_valid_key_token(action.default_key()));
        }

        // Verify the 6 newly added movement + combat actions in both presets.
        let classic = KeyBindings::classic_wasd();
        assert_eq!(classic.key_for(BindableAction::MoveForward), "KeyW");
        assert_eq!(classic.key_for(BindableAction::MoveBackward), "KeyS");
        assert_eq!(classic.key_for(BindableAction::MoveLeft), "KeyA");
        assert_eq!(classic.key_for(BindableAction::MoveRight), "KeyD");
        assert_eq!(classic.key_for(BindableAction::Fire), "MouseLeft");
        assert_eq!(classic.key_for(BindableAction::Aim), "MouseRight");
        assert_eq!(
            BindableAction::MoveForward.czech_label(),
            "Pohyb dopředu / Plyn"
        );
        assert_eq!(
            BindableAction::MoveBackward.czech_label(),
            "Pohyb dozadu / Brzda"
        );
        assert_eq!(
            BindableAction::MoveLeft.czech_label(),
            "Vlevo / Zatáčet vlevo"
        );
        assert_eq!(
            BindableAction::MoveRight.czech_label(),
            "Vpravo / Zatáčet vpravo"
        );
        assert_eq!(BindableAction::Fire.czech_label(), "Střelba / Útok");
        assert_eq!(BindableAction::Aim.czech_label(), "Míření / Rozhlížení");

        let left = KeyBindings::left_handed();
        assert_eq!(left, KeyBindings::arrows_left_handed());
        assert_eq!(left.key_for(BindableAction::MoveForward), "ArrowUp");
        assert_eq!(left.key_for(BindableAction::MoveBackward), "ArrowDown");
        assert_eq!(left.key_for(BindableAction::MoveLeft), "ArrowLeft");
        assert_eq!(left.key_for(BindableAction::MoveRight), "ArrowRight");
        assert_eq!(left.key_for(BindableAction::Fire), "MouseLeft");
        assert_eq!(left.key_for(BindableAction::Aim), "MouseRight");

        // Neither default preset should contain any intra-context conflicts.
        for preset in [&classic, &left] {
            for action in BindableAction::ALL {
                assert_eq!(
                    preset.find_conflict(action, preset.key_for(action)),
                    None,
                    "unexpected conflict for {action:?} in preset {}",
                    preset.preset_label()
                );
            }
        }

        // Mouse button tokens serialize & parse cleanly.
        let mut opts = GameOptions::default();
        assert!(opts
            .key_bindings
            .rebind(BindableAction::Fire, "MouseMiddle"));
        assert!(opts.key_bindings.rebind(BindableAction::Aim, "MouseBack"));
        assert!(opts
            .key_bindings
            .rebind(BindableAction::Reload, "MouseForward"));
        let raw = opts.serialize();
        assert!(raw.contains("key_move_forward=KeyW\n"));
        assert!(raw.contains("key_fire=MouseMiddle\n"));
        assert!(raw.contains("key_aim=MouseBack\n"));
        assert!(raw.contains("key_reload=MouseForward\n"));
        let parsed = GameOptions::parse(&raw).expect("mouse tokens must round-trip");
        assert_eq!(parsed.key_bindings, opts.key_bindings);
    }

    #[test]
    fn display_key_token_formats_czech_mouse_and_keyboard_labels() {
        assert_eq!(display_key_token("MouseLeft"), "Levé tl. myši");
        assert_eq!(display_key_token("MouseRight"), "Pravé tl. myši");
        assert_eq!(display_key_token("MouseMiddle"), "Prostřední tl. myši");
        assert_eq!(display_key_token("MouseBack"), "Zpět (myš)");
        assert_eq!(display_key_token("MouseForward"), "Vpřed (myš)");
        assert_eq!(display_key_token("mouseleft"), "Levé tl. myši");
        assert_eq!(display_key_token("Space"), "Mezerník");
        assert_eq!(display_key_token("ControlLeft"), "Levý Ctrl");
        assert_eq!(display_key_token("ControlRight"), "Pravý Ctrl");
        assert_eq!(display_key_token("ShiftLeft"), "Levý Shift");
        assert_eq!(display_key_token("ShiftRight"), "Pravý Shift");
        assert_eq!(display_key_token("ArrowUp"), "Šipka nahoru");
        assert_eq!(display_key_token("ArrowDown"), "Šipka dolů");
        assert_eq!(display_key_token("ArrowLeft"), "Šipka vlevo");
        assert_eq!(display_key_token("ArrowRight"), "Šipka vpravo");
        assert_eq!(display_key_token("KeyW"), "W");
        assert_eq!(display_key_token("keyz"), "Z");
        assert_eq!(display_key_token("Digit5"), "5");
        assert_eq!(display_key_token("Numpad0"), "Num 0");
        assert_eq!(display_key_token("F6"), "F6");
        assert_eq!(display_key_token(""), "Nepřiřazeno");
    }

    #[test]
    fn conflict_detection_and_rebind_with_swap_respect_binding_contexts() {
        assert_eq!(
            BindableAction::MeleeBlock.context_group(),
            BindingContext::OnFoot
        );
        assert_eq!(
            BindableAction::RadioPrev.context_group(),
            BindingContext::Vehicle
        );
        assert_eq!(
            BindableAction::Interact.context_group(),
            BindingContext::Shared
        );
        assert!(!BindingContext::OnFoot.conflicts_with(BindingContext::Vehicle));
        assert!(BindingContext::Shared.conflicts_with(BindingContext::OnFoot));
        assert!(BindingContext::Shared.conflicts_with(BindingContext::Vehicle));
        assert!(BindingContext::OnFoot.conflicts_with(BindingContext::OnFoot));
        assert!(BindingContext::Vehicle.conflicts_with(BindingContext::Vehicle));

        let mut kb = KeyBindings::classic_wasd();

        // Cross-context reuse (OnFoot MeleeBlock -> Vehicle PoliceSiren's KeyK) is allowed.
        assert_eq!(kb.find_conflict(BindableAction::MeleeBlock, "KeyK"), None);
        assert_eq!(
            kb.rebind_with_swap(BindableAction::MeleeBlock, "KeyK"),
            Ok(None)
        );
        assert_eq!(kb.key_for(BindableAction::MeleeBlock), "KeyK");
        assert_eq!(kb.key_for(BindableAction::PoliceSiren), "KeyK");

        // Same-context conflict (OnFoot Reload -> OnFoot Aim's MouseRight) swaps both.
        assert_eq!(
            kb.find_conflict(BindableAction::Reload, "MouseRight"),
            Some(BindableAction::Aim)
        );
        assert_eq!(
            kb.rebind_with_swap(BindableAction::Reload, "MouseRight"),
            Ok(Some(BindableAction::Aim))
        );
        assert_eq!(kb.key_for(BindableAction::Reload), "MouseRight");
        assert_eq!(kb.key_for(BindableAction::Aim), "KeyR");

        // Shared vs OnFoot conflict (Shared Interact -> OnFoot Fire's MouseLeft) swaps both.
        assert_eq!(
            kb.find_conflict(BindableAction::Interact, "mouseleft"),
            Some(BindableAction::Fire)
        );
        assert_eq!(
            kb.rebind_with_swap(BindableAction::Interact, "MouseLeft"),
            Ok(Some(BindableAction::Fire))
        );
        assert_eq!(kb.key_for(BindableAction::Interact), "MouseLeft");
        assert_eq!(kb.key_for(BindableAction::Fire), "KeyE");

        // Invalid token returns Err without mutating bindings.
        let snapshot = kb.clone();
        assert!(kb
            .rebind_with_swap(BindableAction::MoveForward, "bad key")
            .is_err());
        assert!(kb
            .rebind_with_swap(BindableAction::MoveForward, "")
            .is_err());
        assert_eq!(kb, snapshot);
    }

    #[test]
    fn old_13_action_v2_options_parse_defaults_new_movement_and_mouse_bindings() {
        let legacy_13_v2 = "\
LHR_OPTIONS_V2
music_volume=0.6000
key_interact=KeyF
key_reload=KeyT
key_sniper_scope=KeyY
key_handbrake_jump=Space
key_crouch=KeyC
key_police_siren=KeyP
key_melee_block=KeyM
key_shift_up=KeyU
key_shift_down=KeyI
key_radio_next=Digit8
key_radio_prev=Digit7
key_garage=F9
key_gunshop=F10
";
        let parsed = GameOptions::parse(legacy_13_v2).expect("legacy 13-key V2 should parse");
        // Preserved legacy bindings:
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::Interact),
            "KeyF"
        );
        assert_eq!(parsed.key_bindings.key_for(BindableAction::Reload), "KeyT");
        assert_eq!(parsed.key_bindings.key_for(BindableAction::Gunshop), "F10");
        // Clean defaults for the 6 new bindings:
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::MoveForward),
            "KeyW"
        );
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::MoveBackward),
            "KeyS"
        );
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::MoveLeft),
            "KeyA"
        );
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::MoveRight),
            "KeyD"
        );
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::Fire),
            "MouseLeft"
        );
        assert_eq!(
            parsed.key_bindings.key_for(BindableAction::Aim),
            "MouseRight"
        );

        // Legacy 20-row menu_items() stays intact alongside 21-row menu_items_extended().
        assert_eq!(parsed.menu_items().len(), OPTIONS_MENU_ITEM_COUNT);
        let extended = parsed.menu_items_extended();
        assert_eq!(extended.len(), OPTIONS_MENU_EXTENDED_ITEM_COUNT);
        assert_eq!(
            extended[OPTIONS_ROW_CONTROLS_SUBMENU],
            "Nastavení kláves..."
        );
        assert_eq!(extended[OPTIONS_ROW_BACK], "Zpět");
    }

    fn assert_zero_key_conflicts(kb: &KeyBindings) {
        for action in BindableAction::ALL {
            let token = kb.key_for(action);
            let conflicts = kb.find_all_conflicts(action, token);
            assert!(
                conflicts.is_empty(),
                "live conflict for {action:?} ({token}): {conflicts:?}"
            );
        }
    }

    #[test]
    fn rebind_with_swap_all_case_a_shared_onto_cross_context_pair_leaves_zero_conflicts() {
        // Classic WASD: MeleeBlock (OnFoot) + RadioPrev (Vehicle) both default to KeyB.
        let mut kb = KeyBindings::classic_wasd();
        assert_eq!(
            kb.find_all_conflicts(BindableAction::Interact, "KeyB"),
            vec![BindableAction::MeleeBlock, BindableAction::RadioPrev]
        );
        let swapped = kb.rebind_with_swap_all(BindableAction::Interact, "KeyB");
        assert_eq!(
            swapped,
            vec![BindableAction::MeleeBlock, BindableAction::RadioPrev]
        );
        assert_eq!(kb.key_for(BindableAction::Interact), "KeyB");
        assert_eq!(kb.key_for(BindableAction::MeleeBlock), "KeyE");
        assert_eq!(kb.key_for(BindableAction::RadioPrev), "KeyE");
        assert_zero_key_conflicts(&kb);

        // Left-handed preset: MeleeBlock + RadioPrev both default to Semicolon.
        let mut left = KeyBindings::arrows_left_handed();
        let left_swapped = left.rebind_with_swap_all(BindableAction::Interact, "Semicolon");
        assert_eq!(
            left_swapped,
            vec![BindableAction::MeleeBlock, BindableAction::RadioPrev]
        );
        assert_eq!(left.key_for(BindableAction::Interact), "Semicolon");
        assert_eq!(left.key_for(BindableAction::MeleeBlock), "Numpad0");
        assert_eq!(left.key_for(BindableAction::RadioPrev), "Numpad0");
        assert_zero_key_conflicts(&left);

        // Legacy single-action wrapper also resolves both cross-context conflicts.
        let mut compat = KeyBindings::classic_wasd();
        assert_eq!(
            compat.rebind_with_swap(BindableAction::Interact, "KeyB"),
            Ok(Some(BindableAction::MeleeBlock))
        );
        assert_eq!(compat.key_for(BindableAction::Interact), "KeyB");
        assert_eq!(compat.key_for(BindableAction::MeleeBlock), "KeyE");
        assert_eq!(compat.key_for(BindableAction::RadioPrev), "KeyE");
        assert_zero_key_conflicts(&compat);
    }

    #[test]
    fn rebind_with_swap_all_case_b_onfoot_pair_onto_shared_uses_fallback_and_leaves_zero_conflicts()
    {
        // Classic WASD: MeleeBlock (OnFoot, KeyB shared with Vehicle RadioPrev) -> KeyE (Shared Interact).
        let mut kb = KeyBindings::classic_wasd();
        assert_eq!(
            kb.find_all_conflicts(BindableAction::MeleeBlock, "KeyE"),
            vec![BindableAction::Interact]
        );
        let swapped = kb.rebind_with_swap_all(BindableAction::MeleeBlock, "KeyE");
        assert_eq!(swapped, vec![BindableAction::Interact]);
        assert_eq!(kb.key_for(BindableAction::MeleeBlock), "KeyE");
        assert_eq!(kb.key_for(BindableAction::RadioPrev), "KeyB");
        assert_ne!(kb.key_for(BindableAction::Interact), "KeyB");
        assert_eq!(kb.key_for(BindableAction::Interact), "KeyJ");
        assert_zero_key_conflicts(&kb);

        // Symmetric Vehicle half: RadioPrev (Vehicle, KeyB shared with MeleeBlock) -> KeyE (Shared Interact).
        let mut veh = KeyBindings::classic_wasd();
        let veh_swapped = veh.rebind_with_swap_all(BindableAction::RadioPrev, "KeyE");
        assert_eq!(veh_swapped, vec![BindableAction::Interact]);
        assert_eq!(veh.key_for(BindableAction::RadioPrev), "KeyE");
        assert_eq!(veh.key_for(BindableAction::MeleeBlock), "KeyB");
        assert_eq!(veh.key_for(BindableAction::Interact), "KeyJ");
        assert_zero_key_conflicts(&veh);

        // Left-handed preset: MeleeBlock (Semicolon shared with RadioPrev) -> Numpad0 (Shared Interact).
        let mut left = KeyBindings::arrows_left_handed();
        let left_swapped = left.rebind_with_swap_all(BindableAction::MeleeBlock, "Numpad0");
        assert_eq!(left_swapped, vec![BindableAction::Interact]);
        assert_eq!(left.key_for(BindableAction::MeleeBlock), "Numpad0");
        assert_eq!(left.key_for(BindableAction::RadioPrev), "Semicolon");
        assert_eq!(left.key_for(BindableAction::Interact), "KeyJ");
        assert_zero_key_conflicts(&left);

        // Invalid tokens are ignored without mutating bindings.
        let snapshot = kb.clone();
        assert!(kb
            .rebind_with_swap_all(BindableAction::Interact, "bad key")
            .is_empty());
        assert!(kb
            .rebind_with_swap_all(BindableAction::Interact, "")
            .is_empty());
        assert_eq!(kb, snapshot);
    }

    #[test]
    fn adjust_item_extended_handles_row_17_controls_and_row_18_back() {
        let mut opts = GameOptions::default();

        assert_eq!(opts.adjust_item_extended(0, 1), ExtendedOptionsAction::Stay);
        assert!((opts.music_volume - 0.85).abs() < 1e-6);

        assert_eq!(
            opts.adjust_item_extended(16, 1),
            ExtendedOptionsAction::Stay
        );
        assert_eq!(opts.key_bindings, KeyBindings::arrows_left_handed());

        assert_eq!(
            opts.adjust_item_extended(17, 1),
            ExtendedOptionsAction::Stay
        );
        assert!(!opts.audio_enabled);

        assert_eq!(
            opts.adjust_item_extended(18, 0),
            ExtendedOptionsAction::Stay
        );
        assert!(!opts.suspend_when_inactive);

        assert_eq!(
            opts.adjust_item_extended(OPTIONS_ROW_CONTROLS_SUBMENU, -1),
            ExtendedOptionsAction::Stay
        );
        assert_eq!(
            opts.adjust_item_extended(OPTIONS_ROW_CONTROLS_SUBMENU, 1),
            ExtendedOptionsAction::Stay
        );
        assert_eq!(
            opts.adjust_item_extended(OPTIONS_ROW_CONTROLS_SUBMENU, 0),
            ExtendedOptionsAction::OpenControlsSubmenu
        );

        assert_eq!(
            opts.adjust_item_extended(OPTIONS_ROW_BACK, -1),
            ExtendedOptionsAction::Stay
        );
        assert_eq!(
            opts.adjust_item_extended(OPTIONS_ROW_BACK, 1),
            ExtendedOptionsAction::Stay
        );
        assert_eq!(
            opts.adjust_item_extended(OPTIONS_ROW_BACK, 0),
            ExtendedOptionsAction::Back
        );

        assert_eq!(
            opts.adjust_item_extended(OPTIONS_MENU_EXTENDED_ITEM_COUNT, 0),
            ExtendedOptionsAction::Stay
        );
    }

    #[test]
    fn classic_4_3_resolutions_parse_cycle_and_preserve_default() {
        assert_eq!(ResolutionPreset::default(), ResolutionPreset::R1280x720);
        assert_eq!(ResolutionPreset::ALL.len(), 8);

        // Classic 4:3 tokens parse case-insensitively with or without leading 'R'.
        assert_eq!(
            ResolutionPreset::parse_token("800x600"),
            Ok(ResolutionPreset::R800x600)
        );
        assert_eq!(
            ResolutionPreset::parse_token("R800x600"),
            Ok(ResolutionPreset::R800x600)
        );
        assert_eq!(
            ResolutionPreset::parse_token("1024x768"),
            Ok(ResolutionPreset::R1024x768)
        );
        assert_eq!(
            ResolutionPreset::parse_token("r1024x768"),
            Ok(ResolutionPreset::R1024x768)
        );
        assert_eq!(
            ResolutionPreset::parse_token("1280x1024"),
            Ok(ResolutionPreset::R1280x1024)
        );
        assert_eq!(
            ResolutionPreset::parse_token("R1280X1024"),
            Ok(ResolutionPreset::R1280x1024)
        );

        // Forward and reverse wrap-around across the 4:3 / 16:9 boundary.
        assert_eq!(ResolutionPreset::R3840x2160.next(), ResolutionPreset::R800x600);
        assert_eq!(ResolutionPreset::R800x600.prev(), ResolutionPreset::R3840x2160);
        assert_eq!(ResolutionPreset::R800x600.next(), ResolutionPreset::R1024x768);
        assert_eq!(
            ResolutionPreset::R1024x768.next(),
            ResolutionPreset::R1280x1024
        );
        assert_eq!(
            ResolutionPreset::R1280x1024.next(),
            ResolutionPreset::R1280x720
        );
        assert_eq!(
            ResolutionPreset::R1280x720.prev(),
            ResolutionPreset::R1280x1024
        );

        // Full LHR_OPTIONS_V2 round-trip for every 4:3 preset.
        for preset in [
            ResolutionPreset::R800x600,
            ResolutionPreset::R1024x768,
            ResolutionPreset::R1280x1024,
        ] {
            let opts = GameOptions {
                resolution_preset: preset,
                ..GameOptions::default()
            };
            let raw = opts.serialize();
            assert!(raw.contains(&format!("resolution_preset={}\n", preset.label())));
            let parsed = GameOptions::parse(&raw).expect("4:3 resolution should round-trip");
            assert_eq!(parsed.resolution_preset, preset);
        }
    }

    #[test]
    fn audio_enabled_and_suspend_when_inactive_roundtrip_and_defaults() {
        // Default values are both true and effective_volume_levels honors audio_enabled.
        let mut opts = GameOptions::default();
        assert!(opts.audio_enabled);
        assert!(opts.suspend_when_inactive);
        assert_eq!(opts.effective_volume_levels(), (0.75, 0.85));

        opts.audio_enabled = false;
        assert_eq!(opts.effective_volume_levels(), (0.0, 0.0));

        opts.suspend_when_inactive = false;
        let raw = opts.serialize();
        assert!(raw.contains("audio_enabled=false\n"));
        assert!(raw.contains("suspend_when_inactive=false\n"));
        let parsed = GameOptions::parse(&raw).expect("V2 with audio_enabled/suspend should parse");
        assert!(!parsed.audio_enabled);
        assert!(!parsed.suspend_when_inactive);
        assert_eq!(parsed.effective_volume_levels(), (0.0, 0.0));

        // Legacy V1 and earlier V2 files without these keys default both to true.
        let legacy_v1 = GameOptions::parse("LHR_OPTIONS_V1\nmusic_volume=0.5\n")
            .expect("legacy V1 should default audio_enabled and suspend_when_inactive to true");
        assert!(legacy_v1.audio_enabled);
        assert!(legacy_v1.suspend_when_inactive);

        let legacy_v2 = GameOptions::parse("LHR_OPTIONS_V2\nresolution_preset=1280x720\n")
            .expect("legacy V2 should default audio_enabled and suspend_when_inactive to true");
        assert!(legacy_v2.audio_enabled);
        assert!(legacy_v2.suspend_when_inactive);
    }
}
