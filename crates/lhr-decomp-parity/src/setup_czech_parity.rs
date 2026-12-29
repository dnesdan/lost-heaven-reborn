#![forbid(unsafe_code)]
//! Final 9 Setup.exe Czech non-CRT functions ported from `mafia-re`.
//!
//! Target binary: `Setup.exe (supplied configuration)` (`SETUPCZ`, `SETUP_DATE == 20020823`).
//! Covered functions:
//! - `0x1000` `SetText` (`setup/main.cpp`)
//! - `0x1050` `SetDialogText` (`setup/main.cpp`)
//! - `0x1210` `ToggleFields` (`setup/main.cpp`)
//! - `0x1410` `ToggleExpertSettings` (`setup/main.cpp`)
//! - `0x2bf0` `Error` (`setup/main.cpp`)
//! - `0x2ea0` `LoadAdapterRefreshRates` (`setup/hw.cpp`)
//! - `0x3100` `LoadAdapterModes` (`setup/hw.cpp`)
//! - `0x3ac0` `LoadD3D8` (`setup/hw.cpp`)
//! - `0x3c40` `FreeD3D8` (`setup/hw.cpp`)

use std::collections::BTreeMap;
use std::fmt::Write as _;

// ---------------------------------------------------------------------------
// Direct3D 8.0 / Win32 / Settings / Resource constants
// ---------------------------------------------------------------------------

/// DirectX 8.0 SDK version passed to `Direct3DCreate8` by `SETUPCZ`.
pub const D3D_SDK_VERSION_DX80: u32 = 120;
/// `D3DPRESENT_RATE_DEFAULT` (0 Hz sentinel meaning driver default).
pub const D3DPRESENT_RATE_DEFAULT: u32 = 0;

/// `D3DDEVTYPE_HAL`.
pub const D3DDEVTYPE_HAL: u32 = 1;

/// `D3DMULTISAMPLE_NONE`.
pub const D3DMULTISAMPLE_NONE: u32 = 0;
/// `D3DMULTISAMPLE_2_SAMPLES`.
pub const D3DMULTISAMPLE_2_SAMPLES: u32 = 2;
/// `D3DMULTISAMPLE_4_SAMPLES`.
pub const D3DMULTISAMPLE_4_SAMPLES: u32 = 4;

/// `D3DFMT_A8R8G8B8`.
pub const D3DFMT_A8R8G8B8: u32 = 21;
/// `D3DFMT_X8R8G8B8`.
pub const D3DFMT_X8R8G8B8: u32 = 22;
/// `D3DFMT_R5G6B5`.
pub const D3DFMT_R5G6B5: u32 = 23;
/// `D3DFMT_X1R5G5B5`.
pub const D3DFMT_X1R5G5B5: u32 = 24;

/// `SETTINGS_MAGIC` (`0x14`).
pub const SETTINGS_MAGIC: i8 = 0x14;

/// Sound type indices (`SOUND_TYPE_*`).
pub const SOUND_TYPE_HEADPHONES: i8 = 0;
pub const SOUND_TYPE_STEREO: i8 = 1;
pub const SOUND_TYPE_QUAD: i8 = 2;
pub const SOUND_TYPE_SURROUND: i8 = 3;

/// Language identifiers (`LANGUAGE_*`).
pub const LANGUAGE_ENGLISH: i32 = 0;
pub const LANGUAGE_CZECH: i32 = 1;
pub const LANGUAGE_GERMAN: i32 = 2;

/// Game option levels (`OPTION_*`).
pub const OPTION_LOW: i32 = 0;
pub const OPTION_MEDIUM: i32 = 1;
pub const OPTION_HIGH: i32 = 2;

/// Default shadow level (`SHADOWS_HIGH`).
pub const SHADOWS_HIGH: i32 = 3;

/// `S_adapter_mode::flags` bits from `setup/hw.h`.
pub const BIT_DEPTH_16: u32 = 0x1;
pub const BIT_DEPTH_32: u32 = 0x2;
pub const MULTISAMPLE_2X_WINDOWED: u32 = 0x4;
pub const MULTISAMPLE_4X_WINDOWED: u32 = 0x8;
pub const MULTISAMPLE_2X_FULLSCREEN: u32 = 0x10;
pub const MULTISAMPLE_4X_FULLSCREEN: u32 = 0x20;
pub const MULTISAMPLE_WINDOWED: u32 = MULTISAMPLE_2X_WINDOWED | MULTISAMPLE_4X_WINDOWED;
pub const MULTISAMPLE_FULLSCREEN: u32 = MULTISAMPLE_2X_FULLSCREEN | MULTISAMPLE_4X_FULLSCREEN;
pub const MULTISAMPLE_MASK: u32 = MULTISAMPLE_WINDOWED | MULTISAMPLE_FULLSCREEN;

/// Maximum cached adapter modes (`MAX_ADAPTER_MODES` in `setup/hw.h`).
pub const MAX_ADAPTER_MODES: usize = 256;
/// Defensive upper bound on enumerated D3D8 adapters.
pub const MAX_ADAPTERS: usize = 64;
/// Defensive upper bound on enumerated D3D8 display modes per adapter.
pub const MAX_ENUM_MODES: usize = 4096;

/// Max payload bytes for 1024-byte `LoadStringA` buffers (excluding NUL).
pub const TEXT_BUFFER_MAX_BYTES: usize = 1023;
/// Max payload bytes for 128-byte `LoadStringA` buffers (excluding NUL).
pub const SMALL_BUFFER_MAX_BYTES: usize = 127;
/// Max payload bytes for 256-byte `message_buffer` / `LoadStringA` buffers (excluding NUL).
pub const MESSAGE_BUFFER_MAX_BYTES: usize = 255;

/// Expert settings pane vertical delta in pixels (`expert_height` in `ToggleExpertSettings`).
pub const EXPERT_SETTINGS_HEIGHT: i32 = 75;

/// Win32 `MB_OK`.
pub const MB_OK: u32 = 0x0000_0000;
/// Win32 `SWP_SHOWWINDOW`.
pub const SWP_SHOWWINDOW: u32 = 0x0040;
/// Win32 `HWND_TOP`.
pub const HWND_TOP: WindowHandle = WindowHandle(0);

// Dialog control IDs (`setup/res/resource.h`).
pub const IDC_BUTTON_SAVE: i32 = 1;
pub const IDC_BUTTON_EXIT: i32 = 2;
pub const IDC_COMBO_LANGUAGE: i32 = 1000;
pub const IDC_COMBO_SOUND: i32 = 1001;
pub const IDC_COMBO_RESOLUTION: i32 = 1002;
pub const IDC_COMBO_REFRESHRATE: i32 = 1003;
pub const IDC_CHECK_FULLSCREEN: i32 = 1004;
pub const IDC_CHECK_TRIPLEBUFFERING: i32 = 1005;
pub const IDC_CHECK_SOUND: i32 = 1006;
pub const IDC_CHECK_TEXTURELOWDETAIL: i32 = 1007;
pub const IDC_CHECK_VSYNC: i32 = 1008;
pub const IDC_COMBO_BITDEPTH: i32 = 1009;
pub const IDC_CHECK_TEXTURETRUECOLOR: i32 = 1010;
pub const IDC_CHECK_LIGHTMAPTRUECOLOR: i32 = 1011;
pub const IDC_CHECK_TEXTURECOMPRESSED: i32 = 1012;
pub const IDC_CHECK_SUSPENDWHENINACTIVE: i32 = 1013;
pub const IDC_CHECK_HARDWARETRANSFORM: i32 = 1014;
pub const IDC_COMBO_DISPLAY: i32 = 1015;
pub const IDC_DRIVERVERSION: i32 = 1016;
pub const IDC_CHECK_DISABLEEAX: i32 = 1017;
pub const IDC_VRAMSIZE: i32 = 1019;
pub const IDC_CHECK_SOFTWAREMIXINGONLY: i32 = 1022;
pub const IDC_BUTTON_AUTODETECT: i32 = 1026;
pub const IDC_BUTTON_EXPERTSETTINGS: i32 = 1027;
pub const IDC_CHECK_CLIPALWAYS: i32 = 1028;
pub const IDC_CHECK_MULTIPASSRENDERING: i32 = 1029;
pub const IDC_COMBO_ANTIALIASING: i32 = 1030;
pub const IDC_CHECK_WBUFFER: i32 = 1031;

// String table resource IDs (`setup/res/resource.h`).
pub const IDS_DISPLAY: u32 = 1;
pub const IDS_DRIVERVERSION: u32 = 2;
pub const IDS_RESOLUTION: u32 = 3;
pub const IDS_ANTIALIASING: u32 = 4;
pub const IDS_AUTODETECT: u32 = 5;
pub const IDS_EXIT: u32 = 6;
pub const IDS_SAVE: u32 = 7;
pub const IDS_EXPERTSETTINGS: u32 = 8;
pub const IDS_OPENEXPERTSETTINGS: u32 = 27;
pub const IDS_CLOSEEXPERTSETTINGS: u32 = 28;
pub const IDS_DEFAULT: u32 = 29;
pub const IDS_OFF: u32 = 34;
pub const IDS_SETUPERROR: u32 = 35;
pub const IDS_DIRECTXENUMERROR: u32 = 36;
pub const IDS_WARNING: u32 = 38;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// Opaque safe Win32 window handle (`HWND`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct WindowHandle(pub u32);

impl WindowHandle {
    /// Returns `true` when the handle is non-null.
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Win32 `RECT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Dialog child window handles mirrored from `S_state::windows`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DialogWindows {
    pub main: Option<WindowHandle>,
    pub display: Option<WindowHandle>,
    pub resolution: Option<WindowHandle>,
    pub bit_depth: Option<WindowHandle>,
    pub antialiasing: Option<WindowHandle>,
    pub driver_version: Option<WindowHandle>,
    pub vram_size: Option<WindowHandle>,
    pub refresh_rate: Option<WindowHandle>,
}

/// Dialog runtime state mirrored from `S_state` (`setup/main.h`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogState {
    pub hinst: u32,
    pub windows: DialogWindows,
    /// Video memory in megabytes, populated by `GetTotalVRAM`.
    pub vram_size: i32,
}

impl DialogState {
    /// Constructs a zeroed `DialogState`, matching `S_state::S_state()`.
    pub fn new() -> Self {
        Self {
            hinst: 0,
            windows: DialogWindows::default(),
            vram_size: 0,
        }
    }
}

impl Default for DialogState {
    fn default() -> Self {
        Self::new()
    }
}

/// Setup settings mirrored from `S_settings` (`common/settings.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct SetupSettings {
    pub magic: i8,
    pub adapter: i8,
    pub width: i32,
    pub height: i32,
    pub bit_depth: i32,
    pub refresh_rate: i32,
    pub antialiasing: i8,
    pub multipass_rendering: bool,
    pub clip_always: bool,
    pub fullscreen: bool,
    pub hardware_transform: bool,
    pub vsync: bool,
    pub texture_low_detail: bool,
    pub triple_buffering: bool,
    pub lightmap_true_color: bool,
    pub texture_compressed: bool,
    pub texture_true_color: bool,
    pub disable_sound: bool,
    pub disable_eax: bool,
    pub suspend_when_inactive: bool,
    pub software_mixing_only: bool,
    pub sound_type: i8,
    pub language: i32,
    pub w_buffer: bool,
    pub level_of_detail: f32,
    pub draw_distance: f32,
    pub game_effects: i32,
    pub game_sounds: i32,
    pub shadows: i32,
    pub particles: i32,
}

impl SetupSettings {
    /// Constructs default settings, matching `S_settings::S_settings()`.
    pub fn new() -> Self {
        Self {
            magic: SETTINGS_MAGIC,
            adapter: 0,
            width: 800,
            height: 600,
            bit_depth: 32,
            refresh_rate: 0,
            antialiasing: 0,
            multipass_rendering: false,
            clip_always: false,
            fullscreen: false,
            hardware_transform: true,
            vsync: false,
            texture_low_detail: false,
            triple_buffering: false,
            lightmap_true_color: true,
            texture_compressed: true,
            texture_true_color: false,
            disable_sound: false,
            disable_eax: true,
            suspend_when_inactive: true,
            software_mixing_only: false,
            sound_type: SOUND_TYPE_STEREO,
            language: LANGUAGE_ENGLISH,
            w_buffer: true,
            level_of_detail: 1.0,
            draw_distance: 1.0,
            game_effects: OPTION_HIGH,
            game_sounds: OPTION_HIGH,
            shadows: SHADOWS_HIGH,
            particles: OPTION_HIGH,
        }
    }
}

impl Default for SetupSettings {
    fn default() -> Self {
        Self::new()
    }
}

/// Cached adapter resolution and capability flags (`S_adapter_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdapterMode {
    pub width: u32,
    pub height: u32,
    pub flags: u32,
}

/// Direct3D 8 display mode (`D3DDISPLAYMODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct D3dDisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: u32,
    pub format: u32,
}

/// Four 16-bit components of a Direct3D 8 `LARGE_INTEGER` driver version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DriverVersionParts {
    pub product: u16,
    pub version: u16,
    pub sub_version: u16,
    pub build: u16,
}

impl DriverVersionParts {
    /// Unpacks a 64-bit `DriverVersion` (`HighPart`, `LowPart`) into `HIWORD`/`LOWORD` pairs.
    pub fn from_u64(raw: u64) -> Self {
        let high = (raw >> 32) as u32;
        let low = raw as u32;
        Self {
            product: ((high >> 16) & 0xFFFF) as u16,
            version: (high & 0xFFFF) as u16,
            sub_version: ((low >> 16) & 0xFFFF) as u16,
            build: (low & 0xFFFF) as u16,
        }
    }

    /// Packs four 16-bit components into a 64-bit `DriverVersion`.
    pub fn to_u64(self) -> u64 {
        let high = ((self.product as u32) << 16) | (self.version as u32);
        let low = ((self.sub_version as u32) << 16) | (self.build as u32);
        ((high as u64) << 32) | (low as u64)
    }
}

/// Direct3D 8 adapter identifier subset used by `Setup.exe` (`D3DADAPTER_IDENTIFIER8`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct D3dAdapterIdentifier {
    pub description: String,
    pub driver_version: u64,
}

/// Opaque safe handle representing a live `IDirect3D8` interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct D3d8Handle(pub u32);

// ---------------------------------------------------------------------------
// Host trait abstractions (Win32 dialog + Direct3D 8 / DirectDraw 7)
// ---------------------------------------------------------------------------

/// Abstraction over Win32 dialog, string table, and combobox APIs.
pub trait SetupDialogHost {
    /// Loads string resource `uid` bounded to `max_bytes` UTF-8 bytes (`LoadStringA`).
    fn load_string(&self, uid: u32, max_bytes: usize) -> Option<String>;
    /// Sets the caption/text of `window` (`SetWindowTextA`).
    fn set_window_text(&mut self, window: WindowHandle, text: &str);
    /// Looks up child control `control_id` inside `parent` (`GetDlgItem`).
    fn get_dlg_item(&self, parent: WindowHandle, control_id: i32) -> Option<WindowHandle>;
    /// Enables or disables `window` (`EnableWindow`).
    fn enable_window(&mut self, window: WindowHandle, enable: bool);
    /// Queries screen rectangle of `window` (`GetWindowRect`).
    fn get_window_rect(&self, window: WindowHandle) -> Option<WindowRect>;
    /// Moves/resizes `window` (`SetWindowPos`).
    #[allow(clippy::too_many_arguments)]
    fn set_window_pos(
        &mut self,
        window: WindowHandle,
        insert_after: WindowHandle,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    );
    /// Displays a modal message box (`MessageBoxA`).
    fn message_box(
        &mut self,
        parent: Option<WindowHandle>,
        text: &str,
        caption: &str,
        flags: u32,
    ) -> i32;
    /// Closes the modal dialog with exit code `result` (`EndDialog`).
    fn end_dialog(&mut self, window: Option<WindowHandle>, result: i32);

    /// `CB_RESETCONTENT`.
    fn combo_reset_content(&mut self, combo: WindowHandle);
    /// `CB_ADDSTRING` (respects `CBS_SORT` if set on the combobox).
    fn combo_add_string(&mut self, combo: WindowHandle, text: &str) -> Option<usize>;
    /// `CB_INSERTSTRING` (`index < 0` appends at end without sorting).
    fn combo_insert_string(
        &mut self,
        combo: WindowHandle,
        index: isize,
        text: &str,
    ) -> Option<usize>;
    /// `CB_SETITEMDATA`.
    fn combo_set_item_data(&mut self, combo: WindowHandle, index: usize, data: usize);
    /// `CB_SETCURSEL`.
    fn combo_set_cur_sel(&mut self, combo: WindowHandle, index: usize);
    /// `CB_GETCOUNT`.
    fn combo_get_count(&self, combo: WindowHandle) -> usize;
}

/// Abstraction over Direct3D 8 and DirectDraw 7 adapter enumeration APIs.
pub trait SetupD3d8Host {
    /// `Direct3DCreate8(sdk_version)`.
    fn create_d3d8(&mut self, sdk_version: u32) -> Option<D3d8Handle>;
    /// `IDirect3D8::Release()`.
    fn release_d3d8(&mut self, handle: D3d8Handle);
    /// `IDirect3D8::GetAdapterCount()`.
    fn get_adapter_count(&self, handle: D3d8Handle) -> usize;
    /// `IDirect3D8::GetAdapterIdentifier(adapter, flags, &out)`.
    fn get_adapter_identifier(
        &self,
        handle: D3d8Handle,
        adapter: u32,
        flags: u32,
    ) -> Option<D3dAdapterIdentifier>;
    /// `IDirect3D8::GetAdapterModeCount(adapter)`.
    fn get_adapter_mode_count(&self, handle: D3d8Handle, adapter: u32) -> usize;
    /// `IDirect3D8::EnumAdapterModes(adapter, mode_index, &out)`.
    fn enum_adapter_modes(
        &self,
        handle: D3d8Handle,
        adapter: u32,
        mode_index: u32,
    ) -> Option<D3dDisplayMode>;
    /// `SUCCEEDED(IDirect3D8::CheckDeviceMultiSampleType(...))`.
    fn check_device_multisample_type(
        &self,
        handle: D3d8Handle,
        adapter: u32,
        device_type: u32,
        surface_format: u32,
        windowed: bool,
        multisample_type: u32,
    ) -> bool;
    /// `GetTotalVRAM(NULL)` in megabytes.
    fn get_total_vram_mb(&self) -> i32;
}

// ---------------------------------------------------------------------------
// Safe string / printf helpers
// ---------------------------------------------------------------------------

/// Truncates `input` to at most `max_bytes` bytes on a valid UTF-8 boundary.
pub fn truncate_utf8_bytes(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

/// Safely formats a printf-style driver version template such as
/// `"Driver version: %d.%02d.%02d.%04d"` with four 16-bit version fields.
pub fn format_driver_version(template: &str, parts: DriverVersionParts) -> String {
    let args = [parts.product, parts.version, parts.sub_version, parts.build];
    let mut arg_idx = 0usize;
    let mut out = String::new();
    let bytes = template.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = template[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if i + 1 >= bytes.len() {
            out.push('%');
            break;
        }
        if bytes[i + 1] == b'%' {
            out.push('%');
            i += 2;
            continue;
        }

        // Parse optional '0' flag, optional decimal width (capped), and integer specifier.
        let mut cursor = i + 1;
        let mut zero_pad = false;
        if cursor < bytes.len() && bytes[cursor] == b'0' {
            zero_pad = true;
            cursor += 1;
        }
        let mut width: usize = 0;
        let width_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            width = width
                .saturating_mul(10)
                .saturating_add((bytes[cursor] - b'0') as usize)
                .min(16);
            cursor += 1;
        }
        let has_width = cursor > width_start;

        if cursor < bytes.len() && matches!(bytes[cursor], b'd' | b'i' | b'u') {
            if let Some(&val) = args.get(arg_idx) {
                arg_idx += 1;
                if has_width && zero_pad {
                    let _ = write!(&mut out, "{val:0width$}");
                } else if has_width {
                    let _ = write!(&mut out, "{val:width$}");
                } else {
                    let _ = write!(&mut out, "{val}");
                }
                i = cursor + 1;
                continue;
            }
        }

        // Unrecognized or excess specifier: emit '%' literally and advance by 1.
        out.push('%');
        i += 1;
    }

    truncate_utf8_bytes(&out, MESSAGE_BUFFER_MAX_BYTES).to_string()
}

// ---------------------------------------------------------------------------
// Ported Setup.exe (Czech) Context & 9 Functions
// ---------------------------------------------------------------------------

/// Self-contained runtime state for the 9 ported `Setup.exe (supplied configuration)` functions.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupCzechContext {
    pub dialog_state: DialogState,
    pub settings: SetupSettings,
    pub direct3d8: Option<D3d8Handle>,
    pub adapter_modes: Vec<AdapterMode>,
    pub message_buffer: String,
    /// Mirrors `ToggleExpertSettings`'s static `expert_settings_enabled` (initialized to `true`).
    pub expert_settings_enabled: bool,
}

impl SetupCzechContext {
    /// Creates a fresh context matching `Setup.exe` startup state.
    pub fn new() -> Self {
        Self {
            dialog_state: DialogState::new(),
            settings: SetupSettings::new(),
            direct3d8: None,
            adapter_modes: Vec::new(),
            message_buffer: String::new(),
            expert_settings_enabled: true,
        }
    }

    /// Helper mirroring inline `EnableItem(uint id, BOOL enable)` (`setup/main.cpp:128`).
    fn enable_item<D: SetupDialogHost>(&self, dialog: &mut D, id: i32, enable: bool) {
        if let Some(main_window) = self.dialog_state.windows.main {
            if let Some(child) = dialog.get_dlg_item(main_window, id) {
                dialog.enable_window(child, enable);
            }
        }
    }

    /// `0x1000` - `SetText(HWND window, uint uid)` (`setup/main.cpp:75`).
    ///
    /// Loads string resource `uid` into a 1024-byte buffer and sets `window`'s text.
    /// Returns `true` if the resource existed and was non-empty.
    pub fn set_text<D: SetupDialogHost>(dialog: &mut D, window: WindowHandle, uid: u32) -> bool {
        if let Some(text) = dialog.load_string(uid, TEXT_BUFFER_MAX_BYTES) {
            let bounded = truncate_utf8_bytes(&text, TEXT_BUFFER_MAX_BYTES);
            if !bounded.is_empty() {
                dialog.set_window_text(window, bounded);
                return true;
            }
        }
        false
    }

    /// `0x1050` - `SetDialogText(HWND main_window, int dlg, uint uid)` (`setup/main.cpp:90`).
    ///
    /// Loads string resource `uid` into a 1024-byte buffer and sets child control `dlg`'s text.
    /// Returns `true` if the resource existed and was non-empty.
    pub fn set_dialog_text<D: SetupDialogHost>(
        dialog: &mut D,
        main_window: WindowHandle,
        dlg: i32,
        uid: u32,
    ) -> bool {
        if let Some(text) = dialog.load_string(uid, TEXT_BUFFER_MAX_BYTES) {
            let bounded = truncate_utf8_bytes(&text, TEXT_BUFFER_MAX_BYTES);
            if !bounded.is_empty() {
                if let Some(child) = dialog.get_dlg_item(main_window, dlg) {
                    dialog.set_window_text(child, bounded);
                }
                return true;
            }
        }
        false
    }

    /// `0x1210` - `ToggleFields()` (`setup/main.cpp:154`).
    ///
    /// Enables or disables fullscreen-only video controls and sound controls according to
    /// `settings.fullscreen` and `settings.disable_sound`.
    pub fn toggle_fields<D: SetupDialogHost>(&self, dialog: &mut D) {
        if self.settings.fullscreen {
            self.enable_item(dialog, IDC_CHECK_VSYNC, true);
            self.enable_item(dialog, IDC_COMBO_REFRESHRATE, true);
            self.enable_item(dialog, IDC_COMBO_BITDEPTH, true);
        } else {
            self.enable_item(dialog, IDC_CHECK_VSYNC, false);
            self.enable_item(dialog, IDC_COMBO_REFRESHRATE, false);
            self.enable_item(dialog, IDC_COMBO_BITDEPTH, false);
        }

        if !self.settings.disable_sound {
            self.enable_item(dialog, IDC_COMBO_SOUND, true);
            self.enable_item(dialog, IDC_CHECK_SOFTWAREMIXINGONLY, true);
            self.enable_item(dialog, IDC_CHECK_DISABLEEAX, true);
        } else {
            self.enable_item(dialog, IDC_COMBO_SOUND, false);
            self.enable_item(dialog, IDC_CHECK_SOFTWAREMIXINGONLY, false);
            self.enable_item(dialog, IDC_CHECK_DISABLEEAX, false);
        }
    }

    /// `0x1410` - `ToggleExpertSettings()` (`setup/main.cpp:188`).
    ///
    /// Collapses or expands the main dialog window by 75 pixels (`expert_height`)
    /// and updates the expert settings toggle button text via `SetText`.
    pub fn toggle_expert_settings<D: SetupDialogHost>(&mut self, dialog: &mut D) {
        let Some(main_window) = self.dialog_state.windows.main else {
            return;
        };
        let rect = dialog.get_window_rect(main_window).unwrap_or_default();
        let width = rect.right.saturating_sub(rect.left);
        let height = rect.bottom.saturating_sub(rect.top);

        if self.expert_settings_enabled {
            dialog.set_window_pos(
                main_window,
                HWND_TOP,
                rect.left,
                rect.top,
                width,
                height.saturating_sub(EXPERT_SETTINGS_HEIGHT),
                SWP_SHOWWINDOW,
            );
            self.expert_settings_enabled = false;
            if let Some(button) = dialog.get_dlg_item(main_window, IDC_BUTTON_EXPERTSETTINGS) {
                let _ = Self::set_text(dialog, button, IDS_OPENEXPERTSETTINGS);
            }
        } else {
            dialog.set_window_pos(
                main_window,
                HWND_TOP,
                rect.left,
                rect.top,
                width,
                height.saturating_add(EXPERT_SETTINGS_HEIGHT),
                SWP_SHOWWINDOW,
            );
            self.expert_settings_enabled = true;
            if let Some(button) = dialog.get_dlg_item(main_window, IDC_BUTTON_EXPERTSETTINGS) {
                let _ = Self::set_text(dialog, button, IDS_CLOSEEXPERTSETTINGS);
            }
        }
    }

    /// `0x2bf0` - `Error(const char *msg)` (`setup/main.cpp:51`).
    ///
    /// Loads the error dialog caption from `IDS_SETUPERROR` (falling back to `"Setup error"`),
    /// shows an `MB_OK` message box with `msg`, and terminates the dialog with code `0`.
    pub fn error<D: SetupDialogHost>(&self, dialog: &mut D, msg: &str) {
        let caption = dialog
            .load_string(IDS_SETUPERROR, SMALL_BUFFER_MAX_BYTES)
            .map(|s| truncate_utf8_bytes(&s, SMALL_BUFFER_MAX_BYTES).to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Setup error".to_string());

        let _ = dialog.message_box(self.dialog_state.windows.main, msg, &caption, MB_OK);
        dialog.end_dialog(self.dialog_state.windows.main, 0);
    }

    /// `0x2ea0` - `LoadAdapterRefreshRates()` (`setup/hw.cpp:100`).
    ///
    /// Resets the refresh-rate combobox, inserts the `"Default"` (`IDS_DEFAULT`) entry,
    /// enumerates matching D3D8 display modes for the current resolution and bit depth,
    /// selects the active refresh rate (or falls back to `D3DPRESENT_RATE_DEFAULT`).
    pub fn load_adapter_refresh_rates<D: SetupDialogHost, G: SetupD3d8Host>(
        &mut self,
        dialog: &mut D,
        d3d_host: &G,
    ) -> bool {
        if let Some(refresh_combo) = self.dialog_state.windows.refresh_rate {
            let default_label = dialog
                .load_string(IDS_DEFAULT, SMALL_BUFFER_MAX_BYTES)
                .map(|s| truncate_utf8_bytes(&s, SMALL_BUFFER_MAX_BYTES).to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Default".to_string());

            dialog.combo_reset_content(refresh_combo);
            if let Some(item) = dialog.combo_insert_string(refresh_combo, -1, &default_label) {
                dialog.combo_set_item_data(refresh_combo, item, D3DPRESENT_RATE_DEFAULT as usize);
            }
        }

        let Some(d3d) = self.direct3d8 else {
            return false;
        };

        let Some(refresh_combo) = self.dialog_state.windows.refresh_rate else {
            return true;
        };

        let mut selected: usize = 0;
        if let Ok(adapter_idx) = u32::try_from(self.settings.adapter) {
            let number_of_modes = d3d_host
                .get_adapter_mode_count(d3d, adapter_idx)
                .min(MAX_ENUM_MODES);

            for i in 0..number_of_modes {
                let Some(display_mode) = d3d_host.enum_adapter_modes(d3d, adapter_idx, i as u32)
                else {
                    continue;
                };

                match display_mode.format {
                    D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 => {
                        if self.settings.bit_depth != 16 {
                            continue;
                        }
                    }
                    D3DFMT_A8R8G8B8 | D3DFMT_X8R8G8B8 => {
                        if self.settings.bit_depth != 32 {
                            continue;
                        }
                    }
                    _ => continue,
                }

                if u32::try_from(self.settings.width) != Ok(display_mode.width) {
                    continue;
                }
                if u32::try_from(self.settings.height) != Ok(display_mode.height) {
                    continue;
                }
                if display_mode.refresh_rate == D3DPRESENT_RATE_DEFAULT {
                    continue;
                }

                let formatted = format!("{} Hz", display_mode.refresh_rate);
                self.message_buffer =
                    truncate_utf8_bytes(&formatted, MESSAGE_BUFFER_MAX_BYTES).to_string();

                if let Some(pos) =
                    dialog.combo_insert_string(refresh_combo, -1, &self.message_buffer)
                {
                    dialog.combo_set_item_data(
                        refresh_combo,
                        pos,
                        display_mode.refresh_rate as usize,
                    );
                    if u32::try_from(self.settings.refresh_rate) == Ok(display_mode.refresh_rate) {
                        selected = pos;
                    }
                }
            }
        }

        dialog.combo_set_cur_sel(refresh_combo, selected);
        if selected == 0 {
            self.settings.refresh_rate = D3DPRESENT_RATE_DEFAULT as i32;
        }
        true
    }

    /// `0x3100` - `LoadAdapterModes()` (`setup/hw.cpp:203`).
    ///
    /// Queries adapter driver version and VRAM size, updates the corresponding labels,
    /// deduplicates supported 16/32-bit resolutions up to `MAX_ADAPTER_MODES` with
    /// Czech-build multisample checks (`SETUP_DATE == SETUP_DATE_CZECH < SETUP_DATE_1_2`),
    /// populates the resolution combobox, and refreshes available refresh rates.
    pub fn load_adapter_modes<D: SetupDialogHost, G: SetupD3d8Host>(
        &mut self,
        dialog: &mut D,
        d3d_host: &G,
    ) -> bool {
        if let Some(res_combo) = self.dialog_state.windows.resolution {
            dialog.combo_reset_content(res_combo);
        }

        let Some(d3d) = self.direct3d8 else {
            return false;
        };

        let adapter_opt = u32::try_from(self.settings.adapter).ok();
        let adapter_info = adapter_opt
            .and_then(|adapter_idx| d3d_host.get_adapter_identifier(d3d, adapter_idx, 0));

        // Original calls GetTotalVRAM(NULL) in both D3D_OK and error branches.
        self.dialog_state.vram_size = d3d_host.get_total_vram_mb();

        if let Some(driver_window) = self.dialog_state.windows.driver_version {
            if let Some(info) = adapter_info {
                let template = dialog
                    .load_string(IDS_DRIVERVERSION, MESSAGE_BUFFER_MAX_BYTES)
                    .map(|s| truncate_utf8_bytes(&s, MESSAGE_BUFFER_MAX_BYTES).to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Driver version: %d.%02d.%02d.%04d".to_string());
                let parts = DriverVersionParts::from_u64(info.driver_version);
                self.message_buffer = format_driver_version(&template, parts);
            } else {
                self.message_buffer.clear();
            }
            dialog.set_window_text(driver_window, &self.message_buffer);
        }

        if let Some(vram_window) = self.dialog_state.windows.vram_size {
            let formatted = format!("VRAM: {}MB", self.dialog_state.vram_size);
            self.message_buffer =
                truncate_utf8_bytes(&formatted, MESSAGE_BUFFER_MAX_BYTES).to_string();
            dialog.set_window_text(vram_window, &self.message_buffer);
        }

        let Some(res_combo) = self.dialog_state.windows.resolution else {
            return true;
        };

        self.adapter_modes.clear();

        if let Some(adapter_idx) = adapter_opt {
            let number_of_modes = d3d_host
                .get_adapter_mode_count(d3d, adapter_idx)
                .min(MAX_ENUM_MODES);

            for index in 0..number_of_modes {
                let Some(display_mode) =
                    d3d_host.enum_adapter_modes(d3d, adapter_idx, index as u32)
                else {
                    continue;
                };

                let bit_depth_flags = match display_mode.format {
                    D3DFMT_R5G6B5 | D3DFMT_X1R5G5B5 => BIT_DEPTH_16,
                    D3DFMT_A8R8G8B8 | D3DFMT_X8R8G8B8 => BIT_DEPTH_32,
                    _ => continue,
                };

                if let Some(existing) = self
                    .adapter_modes
                    .iter_mut()
                    .find(|m| m.width == display_mode.width && m.height == display_mode.height)
                {
                    if (existing.flags & bit_depth_flags) == 0 {
                        existing.flags |= bit_depth_flags;
                    }
                    continue;
                }

                // SETUPCZ (SETUP_DATE_CZECH < SETUP_DATE_1_2) probes multisample types for
                // each newly discovered resolution entry.
                let mut flags = bit_depth_flags;
                if d3d_host.check_device_multisample_type(
                    d3d,
                    adapter_idx,
                    D3DDEVTYPE_HAL,
                    display_mode.format,
                    true,
                    D3DMULTISAMPLE_2_SAMPLES,
                ) {
                    flags |= MULTISAMPLE_2X_WINDOWED;
                }
                if d3d_host.check_device_multisample_type(
                    d3d,
                    adapter_idx,
                    D3DDEVTYPE_HAL,
                    display_mode.format,
                    true,
                    D3DMULTISAMPLE_4_SAMPLES,
                ) {
                    flags |= MULTISAMPLE_4X_WINDOWED;
                }
                if d3d_host.check_device_multisample_type(
                    d3d,
                    adapter_idx,
                    D3DDEVTYPE_HAL,
                    display_mode.format,
                    false,
                    D3DMULTISAMPLE_2_SAMPLES,
                ) {
                    flags |= MULTISAMPLE_2X_FULLSCREEN;
                }
                if d3d_host.check_device_multisample_type(
                    d3d,
                    adapter_idx,
                    D3DDEVTYPE_HAL,
                    display_mode.format,
                    false,
                    D3DMULTISAMPLE_4_SAMPLES,
                ) {
                    flags |= MULTISAMPLE_4X_FULLSCREEN;
                }

                self.adapter_modes.push(AdapterMode {
                    width: display_mode.width,
                    height: display_mode.height,
                    flags,
                });

                if self.adapter_modes.len() >= MAX_ADAPTER_MODES {
                    break;
                }
            }
        }

        let target_width = u32::try_from(self.settings.width).ok();
        let target_height = u32::try_from(self.settings.height).ok();

        for (index, entry) in self.adapter_modes.iter().enumerate() {
            let formatted = format!("{:4} x {:4}", entry.width, entry.height);
            self.message_buffer =
                truncate_utf8_bytes(&formatted, MESSAGE_BUFFER_MAX_BYTES).to_string();
            if let Some(pos) = dialog.combo_add_string(res_combo, &self.message_buffer) {
                dialog.combo_set_item_data(res_combo, pos, index);
                if target_width == Some(entry.width) && target_height == Some(entry.height) {
                    dialog.combo_set_cur_sel(res_combo, pos);
                }
            }
        }

        let _ = self.load_adapter_refresh_rates(dialog, d3d_host);
        true
    }

    /// `0x3ac0` - `LoadD3D8()` (`setup/hw.cpp:562`).
    ///
    /// Creates a Direct3D 8 interface (`D3D_SDK_VERSION_DX80`), enumerates display adapters
    /// into the display combobox, clamps out-of-range `settings.adapter` to `0`, selects the
    /// active adapter, and populates its modes via `LoadAdapterModes`.
    pub fn load_d3d8<D: SetupDialogHost, G: SetupD3d8Host>(
        &mut self,
        dialog: &mut D,
        d3d_host: &mut G,
    ) -> bool {
        // Release any previously acquired D3D8 handle before creating a new one.
        if self.direct3d8.is_some() {
            self.free_d3d8(d3d_host);
        }

        let Some(display_combo) = self.dialog_state.windows.display else {
            self.direct3d8 = d3d_host.create_d3d8(D3D_SDK_VERSION_DX80);
            return self.direct3d8.is_some();
        };

        dialog.combo_reset_content(display_combo);
        let Some(d3d) = d3d_host.create_d3d8(D3D_SDK_VERSION_DX80) else {
            return false;
        };
        self.direct3d8 = Some(d3d);

        let adapters = d3d_host.get_adapter_count(d3d).min(MAX_ADAPTERS);
        if self.settings.adapter < 0
            || usize::try_from(self.settings.adapter).map_or(true, |idx| idx >= adapters)
        {
            self.settings.adapter = 0;
        }

        let mut current_adapter: usize = 0;
        for i in 0..adapters {
            let Some(identifier) = d3d_host.get_adapter_identifier(d3d, i as u32, 0) else {
                continue;
            };
            let desc = truncate_utf8_bytes(&identifier.description, MESSAGE_BUFFER_MAX_BYTES);
            if let Some(index) = dialog.combo_insert_string(display_combo, -1, desc) {
                dialog.combo_set_item_data(display_combo, index, i);
                if usize::try_from(self.settings.adapter) == Ok(i) {
                    current_adapter = dialog.combo_get_count(display_combo).saturating_sub(1);
                }
            }
        }

        dialog.combo_set_cur_sel(display_combo, current_adapter);
        let _ = self.load_adapter_modes(dialog, d3d_host);
        true
    }

    /// `0x3c40` - `FreeD3D8()` (`setup/hw.cpp:634`).
    ///
    /// Atomically clears `self.direct3d8` and releases the handle if present.
    pub fn free_d3d8<G: SetupD3d8Host>(&mut self, d3d_host: &mut G) {
        if let Some(handle) = self.direct3d8.take() {
            d3d_host.release_d3d8(handle);
        }
    }
}

impl Default for SetupCzechContext {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Concrete in-memory / mock hosts for deterministic testing & host embedding
// ---------------------------------------------------------------------------

/// One item stored in a `MockComboBox`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockComboItem {
    pub text: String,
    pub item_data: usize,
}

/// In-memory combobox state supporting `CBS_SORT` (`CB_ADDSTRING`) and positional insert.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MockComboBox {
    pub sorted: bool,
    pub items: Vec<MockComboItem>,
    pub selected: Option<usize>,
}

/// Recorded `MessageBoxA` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockMessageBoxCall {
    pub parent: Option<WindowHandle>,
    pub text: String,
    pub caption: String,
    pub flags: u32,
}

/// Recorded `SetWindowPos` invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockWindowPosCall {
    pub window: WindowHandle,
    pub insert_after: WindowHandle,
    pub x: i32,
    pub y: i32,
    pub cx: i32,
    pub cy: i32,
    pub flags: u32,
}

/// Concrete in-memory Win32 dialog host implementing `SetupDialogHost`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockDialogHost {
    pub strings: BTreeMap<u32, String>,
    pub dlg_items: BTreeMap<(WindowHandle, i32), WindowHandle>,
    pub texts: BTreeMap<WindowHandle, String>,
    pub enabled: BTreeMap<WindowHandle, bool>,
    pub rects: BTreeMap<WindowHandle, WindowRect>,
    pub combos: BTreeMap<WindowHandle, MockComboBox>,
    pub window_pos_calls: Vec<MockWindowPosCall>,
    pub message_boxes: Vec<MockMessageBoxCall>,
    pub end_dialog_calls: Vec<(Option<WindowHandle>, i32)>,
    pub message_box_result: i32,
}

impl MockDialogHost {
    /// Creates an empty in-memory dialog host.
    pub fn new() -> Self {
        Self {
            strings: BTreeMap::new(),
            dlg_items: BTreeMap::new(),
            texts: BTreeMap::new(),
            enabled: BTreeMap::new(),
            rects: BTreeMap::new(),
            combos: BTreeMap::new(),
            window_pos_calls: Vec::new(),
            message_boxes: Vec::new(),
            end_dialog_calls: Vec::new(),
            message_box_result: 1,
        }
    }

    /// Registers a child control handle under `parent`.
    pub fn register_child(&mut self, parent: WindowHandle, control_id: i32, child: WindowHandle) {
        self.dlg_items.insert((parent, control_id), child);
    }

    /// Registers a combobox control (`sorted = true` models `CBS_SORT`).
    pub fn register_combo(&mut self, handle: WindowHandle, sorted: bool) {
        self.combos.insert(
            handle,
            MockComboBox {
                sorted,
                items: Vec::new(),
                selected: None,
            },
        );
    }
}

impl Default for MockDialogHost {
    fn default() -> Self {
        Self::new()
    }
}

impl SetupDialogHost for MockDialogHost {
    fn load_string(&self, uid: u32, max_bytes: usize) -> Option<String> {
        self.strings
            .get(&uid)
            .map(|s| truncate_utf8_bytes(s, max_bytes).to_string())
            .filter(|s| !s.is_empty())
    }

    fn set_window_text(&mut self, window: WindowHandle, text: &str) {
        self.texts.insert(window, text.to_string());
    }

    fn get_dlg_item(&self, parent: WindowHandle, control_id: i32) -> Option<WindowHandle> {
        self.dlg_items.get(&(parent, control_id)).copied()
    }

    fn enable_window(&mut self, window: WindowHandle, enable: bool) {
        self.enabled.insert(window, enable);
    }

    fn get_window_rect(&self, window: WindowHandle) -> Option<WindowRect> {
        self.rects.get(&window).copied()
    }

    fn set_window_pos(
        &mut self,
        window: WindowHandle,
        insert_after: WindowHandle,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) {
        self.rects.insert(
            window,
            WindowRect {
                left: x,
                top: y,
                right: x.saturating_add(cx),
                bottom: y.saturating_add(cy),
            },
        );
        self.window_pos_calls.push(MockWindowPosCall {
            window,
            insert_after,
            x,
            y,
            cx,
            cy,
            flags,
        });
    }

    fn message_box(
        &mut self,
        parent: Option<WindowHandle>,
        text: &str,
        caption: &str,
        flags: u32,
    ) -> i32 {
        self.message_boxes.push(MockMessageBoxCall {
            parent,
            text: text.to_string(),
            caption: caption.to_string(),
            flags,
        });
        self.message_box_result
    }

    fn end_dialog(&mut self, window: Option<WindowHandle>, result: i32) {
        self.end_dialog_calls.push((window, result));
    }

    fn combo_reset_content(&mut self, combo: WindowHandle) {
        let entry = self.combos.entry(combo).or_default();
        entry.items.clear();
        entry.selected = None;
    }

    fn combo_add_string(&mut self, combo: WindowHandle, text: &str) -> Option<usize> {
        let entry = self.combos.entry(combo).or_default();
        let item = MockComboItem {
            text: text.to_string(),
            item_data: 0,
        };
        let pos = if entry.sorted {
            let insert_pos = entry
                .items
                .iter()
                .position(|existing| existing.text.as_str() > text)
                .unwrap_or(entry.items.len());
            entry.items.insert(insert_pos, item);
            insert_pos
        } else {
            let insert_pos = entry.items.len();
            entry.items.push(item);
            insert_pos
        };
        if let Some(sel) = entry.selected.as_mut() {
            if pos <= *sel {
                *sel += 1;
            }
        }
        Some(pos)
    }

    fn combo_insert_string(
        &mut self,
        combo: WindowHandle,
        index: isize,
        text: &str,
    ) -> Option<usize> {
        let entry = self.combos.entry(combo).or_default();
        let item = MockComboItem {
            text: text.to_string(),
            item_data: 0,
        };
        let pos = if index < 0 {
            entry.items.len()
        } else {
            (index as usize).min(entry.items.len())
        };
        entry.items.insert(pos, item);
        if let Some(sel) = entry.selected.as_mut() {
            if pos <= *sel {
                *sel += 1;
            }
        }
        Some(pos)
    }

    fn combo_set_item_data(&mut self, combo: WindowHandle, index: usize, data: usize) {
        if let Some(entry) = self.combos.get_mut(&combo) {
            if let Some(item) = entry.items.get_mut(index) {
                item.item_data = data;
            }
        }
    }

    fn combo_set_cur_sel(&mut self, combo: WindowHandle, index: usize) {
        let entry = self.combos.entry(combo).or_default();
        if index < entry.items.len() {
            entry.selected = Some(index);
        } else {
            entry.selected = None;
        }
    }

    fn combo_get_count(&self, combo: WindowHandle) -> usize {
        self.combos.get(&combo).map_or(0, |c| c.items.len())
    }
}

/// Adapter specification for `MockD3d8Host`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MockAdapterSpec {
    pub identifier: Option<D3dAdapterIdentifier>,
    pub modes: Vec<D3dDisplayMode>,
    /// Supported `(surface_format, windowed, multisample_type)` tuples.
    pub multisample_support: Vec<(u32, bool, u32)>,
}

/// Concrete in-memory Direct3D 8 host implementing `SetupD3d8Host`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockD3d8Host {
    pub fail_create: bool,
    pub vram_mb: i32,
    pub adapters: Vec<MockAdapterSpec>,
    pub next_handle: u32,
    pub active_handles: Vec<D3d8Handle>,
    pub create_count: usize,
    pub release_count: usize,
    pub last_sdk_version: Option<u32>,
}

impl MockD3d8Host {
    /// Creates an empty in-memory D3D8 host.
    pub fn new() -> Self {
        Self {
            fail_create: false,
            vram_mb: 64,
            adapters: Vec::new(),
            next_handle: 1,
            active_handles: Vec::new(),
            create_count: 0,
            release_count: 0,
            last_sdk_version: None,
        }
    }

    fn is_live(&self, handle: D3d8Handle) -> bool {
        self.active_handles.contains(&handle)
    }
}

impl Default for MockD3d8Host {
    fn default() -> Self {
        Self::new()
    }
}

impl SetupD3d8Host for MockD3d8Host {
    fn create_d3d8(&mut self, sdk_version: u32) -> Option<D3d8Handle> {
        self.last_sdk_version = Some(sdk_version);
        if self.fail_create {
            return None;
        }
        let handle = D3d8Handle(self.next_handle);
        self.next_handle = self.next_handle.saturating_add(1).max(1);
        self.active_handles.push(handle);
        self.create_count += 1;
        Some(handle)
    }

    fn release_d3d8(&mut self, handle: D3d8Handle) {
        if let Some(pos) = self.active_handles.iter().position(|&h| h == handle) {
            self.active_handles.remove(pos);
            self.release_count += 1;
        }
    }

    fn get_adapter_count(&self, handle: D3d8Handle) -> usize {
        if !self.is_live(handle) {
            return 0;
        }
        self.adapters.len()
    }

    fn get_adapter_identifier(
        &self,
        handle: D3d8Handle,
        adapter: u32,
        _flags: u32,
    ) -> Option<D3dAdapterIdentifier> {
        if !self.is_live(handle) {
            return None;
        }
        self.adapters
            .get(adapter as usize)
            .and_then(|spec| spec.identifier.clone())
    }

    fn get_adapter_mode_count(&self, handle: D3d8Handle, adapter: u32) -> usize {
        if !self.is_live(handle) {
            return 0;
        }
        self.adapters
            .get(adapter as usize)
            .map_or(0, |spec| spec.modes.len())
    }

    fn enum_adapter_modes(
        &self,
        handle: D3d8Handle,
        adapter: u32,
        mode_index: u32,
    ) -> Option<D3dDisplayMode> {
        if !self.is_live(handle) {
            return None;
        }
        self.adapters
            .get(adapter as usize)
            .and_then(|spec| spec.modes.get(mode_index as usize))
            .copied()
    }

    fn check_device_multisample_type(
        &self,
        handle: D3d8Handle,
        adapter: u32,
        device_type: u32,
        surface_format: u32,
        windowed: bool,
        multisample_type: u32,
    ) -> bool {
        if !self.is_live(handle) || device_type != D3DDEVTYPE_HAL {
            return false;
        }
        self.adapters.get(adapter as usize).is_some_and(|spec| {
            spec.multisample_support
                .contains(&(surface_format, windowed, multisample_type))
        })
    }

    fn get_total_vram_mb(&self) -> i32 {
        self.vram_mb
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_standard_dialog() -> (SetupCzechContext, MockDialogHost) {
        let mut ctx = SetupCzechContext::new();
        let mut dialog = MockDialogHost::new();

        let main = WindowHandle(100);
        let display = WindowHandle(101);
        let resolution = WindowHandle(102);
        let bit_depth = WindowHandle(103);
        let antialiasing = WindowHandle(104);
        let driver_version = WindowHandle(105);
        let vram_size = WindowHandle(106);
        let refresh_rate = WindowHandle(107);
        let vsync = WindowHandle(108);
        let sound = WindowHandle(109);
        let sw_mix = WindowHandle(110);
        let disable_eax = WindowHandle(111);
        let expert_btn = WindowHandle(112);

        ctx.dialog_state.windows = DialogWindows {
            main: Some(main),
            display: Some(display),
            resolution: Some(resolution),
            bit_depth: Some(bit_depth),
            antialiasing: Some(antialiasing),
            driver_version: Some(driver_version),
            vram_size: Some(vram_size),
            refresh_rate: Some(refresh_rate),
        };

        dialog.register_child(main, IDC_COMBO_DISPLAY, display);
        dialog.register_child(main, IDC_COMBO_RESOLUTION, resolution);
        dialog.register_child(main, IDC_COMBO_BITDEPTH, bit_depth);
        dialog.register_child(main, IDC_COMBO_ANTIALIASING, antialiasing);
        dialog.register_child(main, IDC_DRIVERVERSION, driver_version);
        dialog.register_child(main, IDC_VRAMSIZE, vram_size);
        dialog.register_child(main, IDC_COMBO_REFRESHRATE, refresh_rate);
        dialog.register_child(main, IDC_CHECK_VSYNC, vsync);
        dialog.register_child(main, IDC_COMBO_SOUND, sound);
        dialog.register_child(main, IDC_CHECK_SOFTWAREMIXINGONLY, sw_mix);
        dialog.register_child(main, IDC_CHECK_DISABLEEAX, disable_eax);
        dialog.register_child(main, IDC_BUTTON_EXPERTSETTINGS, expert_btn);

        dialog.register_combo(display, false);
        dialog.register_combo(resolution, true); // CBS_SORT in setup.rc
        dialog.register_combo(refresh_rate, false);
        dialog.register_combo(bit_depth, false);
        dialog.register_combo(antialiasing, false);

        dialog.rects.insert(
            main,
            WindowRect {
                left: 100,
                top: 50,
                right: 478,
                bottom: 268,
            },
        );

        (ctx, dialog)
    }

    fn make_sample_d3d8() -> MockD3d8Host {
        let mut d3d = MockD3d8Host::new();
        d3d.vram_mb = 64;
        d3d.adapters.push(MockAdapterSpec {
            identifier: Some(D3dAdapterIdentifier {
                description: "NVIDIA GeForce4 Ti 4200".to_string(),
                driver_version: DriverVersionParts {
                    product: 6,
                    version: 14,
                    sub_version: 1,
                    build: 4523,
                }
                .to_u64(),
            }),
            modes: vec![
                D3dDisplayMode {
                    width: 800,
                    height: 600,
                    refresh_rate: 60,
                    format: D3DFMT_X8R8G8B8,
                },
                D3dDisplayMode {
                    width: 800,
                    height: 600,
                    refresh_rate: 75,
                    format: D3DFMT_X8R8G8B8,
                },
                D3dDisplayMode {
                    width: 800,
                    height: 600,
                    refresh_rate: 60,
                    format: D3DFMT_R5G6B5,
                },
                D3dDisplayMode {
                    width: 1024,
                    height: 768,
                    refresh_rate: 85,
                    format: D3DFMT_X8R8G8B8,
                },
                D3dDisplayMode {
                    width: 640,
                    height: 480,
                    refresh_rate: 0, // D3DPRESENT_RATE_DEFAULT -> skipped in refresh rate box
                    format: D3DFMT_R5G6B5,
                },
                D3dDisplayMode {
                    width: 1600,
                    height: 1200,
                    refresh_rate: 60,
                    format: 999, // unsupported format -> skipped
                },
            ],
            multisample_support: vec![
                (D3DFMT_X8R8G8B8, true, D3DMULTISAMPLE_2_SAMPLES),
                (D3DFMT_X8R8G8B8, false, D3DMULTISAMPLE_2_SAMPLES),
                (D3DFMT_X8R8G8B8, false, D3DMULTISAMPLE_4_SAMPLES),
            ],
        });
        d3d
    }

    #[test]
    fn defaults_match_new_for_all_types() {
        assert_eq!(DialogState::default(), DialogState::new());
        assert_eq!(SetupSettings::default(), SetupSettings::new());
        assert_eq!(SetupCzechContext::default(), SetupCzechContext::new());
        assert_eq!(MockDialogHost::default(), MockDialogHost::new());
        assert_eq!(MockD3d8Host::default(), MockD3d8Host::new());

        let s = SetupSettings::new();
        assert_eq!(s.magic, SETTINGS_MAGIC);
        assert_eq!(s.width, 800);
        assert_eq!(s.height, 600);
        assert_eq!(s.bit_depth, 32);
        assert_eq!(s.sound_type, SOUND_TYPE_STEREO);
        assert_eq!(s.language, LANGUAGE_ENGLISH);
        assert!(s.hardware_transform);
        assert!(s.disable_eax);
        assert!(s.suspend_when_inactive);
        assert!(s.w_buffer);
        assert!(SetupCzechContext::new().expert_settings_enabled);
    }

    #[test]
    fn set_text_loads_sets_and_handles_missing_and_truncation() {
        let mut dialog = MockDialogHost::new();
        let wnd = WindowHandle(10);
        dialog.strings.insert(IDS_SAVE, "Save and exit".to_string());

        assert!(SetupCzechContext::set_text(&mut dialog, wnd, IDS_SAVE));
        assert_eq!(
            dialog.texts.get(&wnd).map(String::as_str),
            Some("Save and exit")
        );

        assert!(!SetupCzechContext::set_text(&mut dialog, wnd, 9999));
        assert_eq!(
            dialog.texts.get(&wnd).map(String::as_str),
            Some("Save and exit")
        );

        // Overlong text truncated safely at 1023 bytes.
        let long_text = "A".repeat(1500);
        dialog.strings.insert(500, long_text);
        assert!(SetupCzechContext::set_text(&mut dialog, wnd, 500));
        assert_eq!(dialog.texts.get(&wnd).map(String::len), Some(1023));
    }

    #[test]
    fn set_dialog_text_resolves_child_and_returns_false_when_missing() {
        let (ctx, mut dialog) = make_standard_dialog();
        let main = ctx.dialog_state.windows.main.unwrap();
        let save_btn = WindowHandle(200);
        dialog.register_child(main, IDC_BUTTON_SAVE, save_btn);
        dialog.strings.insert(IDS_SAVE, "Ulozit".to_string());

        assert!(SetupCzechContext::set_dialog_text(
            &mut dialog,
            main,
            IDC_BUTTON_SAVE,
            IDS_SAVE
        ));
        assert_eq!(
            dialog.texts.get(&save_btn).map(String::as_str),
            Some("Ulozit")
        );

        assert!(!SetupCzechContext::set_dialog_text(
            &mut dialog,
            main,
            IDC_BUTTON_SAVE,
            12345
        ));
    }

    #[test]
    fn toggle_fields_updates_video_and_sound_controls() {
        let (mut ctx, mut dialog) = make_standard_dialog();
        let main = ctx.dialog_state.windows.main.unwrap();

        // Default: fullscreen = false, disable_sound = false.
        ctx.toggle_fields(&mut dialog);
        for id in [IDC_CHECK_VSYNC, IDC_COMBO_REFRESHRATE, IDC_COMBO_BITDEPTH] {
            let child = dialog.get_dlg_item(main, id).unwrap();
            assert_eq!(dialog.enabled.get(&child), Some(&false));
        }
        for id in [
            IDC_COMBO_SOUND,
            IDC_CHECK_SOFTWAREMIXINGONLY,
            IDC_CHECK_DISABLEEAX,
        ] {
            let child = dialog.get_dlg_item(main, id).unwrap();
            assert_eq!(dialog.enabled.get(&child), Some(&true));
        }

        // Flip both: fullscreen = true, disable_sound = true.
        ctx.settings.fullscreen = true;
        ctx.settings.disable_sound = true;
        ctx.toggle_fields(&mut dialog);
        for id in [IDC_CHECK_VSYNC, IDC_COMBO_REFRESHRATE, IDC_COMBO_BITDEPTH] {
            let child = dialog.get_dlg_item(main, id).unwrap();
            assert_eq!(dialog.enabled.get(&child), Some(&true));
        }
        for id in [
            IDC_COMBO_SOUND,
            IDC_CHECK_SOFTWAREMIXINGONLY,
            IDC_CHECK_DISABLEEAX,
        ] {
            let child = dialog.get_dlg_item(main, id).unwrap();
            assert_eq!(dialog.enabled.get(&child), Some(&false));
        }
    }

    #[test]
    fn toggle_expert_settings_collapses_and_expands_with_button_text() {
        let (mut ctx, mut dialog) = make_standard_dialog();
        let main = ctx.dialog_state.windows.main.unwrap();
        let btn = dialog
            .get_dlg_item(main, IDC_BUTTON_EXPERTSETTINGS)
            .unwrap();
        dialog.strings.insert(
            IDS_OPENEXPERTSETTINGS,
            "Open expert settings...".to_string(),
        );
        dialog.strings.insert(
            IDS_CLOSEEXPERTSETTINGS,
            "Close expert settings...".to_string(),
        );

        // Initial height: 268 - 50 = 218. First call collapses by 75 -> 143.
        ctx.toggle_expert_settings(&mut dialog);
        assert!(!ctx.expert_settings_enabled);
        let first = dialog.window_pos_calls[0];
        assert_eq!(first.cx, 378);
        assert_eq!(first.cy, 218 - EXPERT_SETTINGS_HEIGHT);
        assert_eq!(first.flags, SWP_SHOWWINDOW);
        assert_eq!(
            dialog.texts.get(&btn).map(String::as_str),
            Some("Open expert settings...")
        );

        // Second call expands back by 75 -> 218.
        ctx.toggle_expert_settings(&mut dialog);
        assert!(ctx.expert_settings_enabled);
        let second = dialog.window_pos_calls[1];
        assert_eq!(second.cx, 378);
        assert_eq!(second.cy, 218);
        assert_eq!(
            dialog.texts.get(&btn).map(String::as_str),
            Some("Close expert settings...")
        );
    }

    #[test]
    fn error_uses_localized_caption_or_fallback_and_ends_dialog() {
        let (ctx, mut dialog) = make_standard_dialog();

        // Fallback caption when IDS_SETUPERROR is absent.
        ctx.error(&mut dialog, "DirectX failed");
        assert_eq!(dialog.message_boxes.len(), 1);
        assert_eq!(dialog.message_boxes[0].caption, "Setup error");
        assert_eq!(dialog.message_boxes[0].text, "DirectX failed");
        assert_eq!(dialog.message_boxes[0].flags, MB_OK);
        assert_eq!(
            dialog.end_dialog_calls,
            vec![(ctx.dialog_state.windows.main, 0)]
        );

        // Localized caption when IDS_SETUPERROR is present.
        dialog
            .strings
            .insert(IDS_SETUPERROR, "Chyba nastaveni".to_string());
        ctx.error(&mut dialog, "Nelze inicializovat");
        assert_eq!(dialog.message_boxes.len(), 2);
        assert_eq!(dialog.message_boxes[1].caption, "Chyba nastaveni");
        assert_eq!(dialog.message_boxes[1].text, "Nelze inicializovat");
    }

    #[test]
    fn load_d3d8_populates_adapters_modes_refresh_rates_and_frees_cleanly() {
        let (mut ctx, mut dialog) = make_standard_dialog();
        let mut d3d = make_sample_d3d8();
        // Second adapter to verify multi-adapter selection & clamping.
        d3d.adapters.push(MockAdapterSpec {
            identifier: Some(D3dAdapterIdentifier {
                description: "Secondary Display".to_string(),
                driver_version: DriverVersionParts {
                    product: 5,
                    version: 1,
                    sub_version: 2,
                    build: 3,
                }
                .to_u64(),
            }),
            modes: vec![D3dDisplayMode {
                width: 800,
                height: 600,
                refresh_rate: 72,
                format: D3DFMT_A8R8G8B8,
            }],
            multisample_support: vec![],
        });

        ctx.settings.adapter = 99; // Out of bounds -> clamped to 0.
        ctx.settings.width = 800;
        ctx.settings.height = 600;
        ctx.settings.bit_depth = 32;
        ctx.settings.refresh_rate = 75;

        assert!(ctx.load_d3d8(&mut dialog, &mut d3d));
        assert_eq!(d3d.last_sdk_version, Some(D3D_SDK_VERSION_DX80));
        assert_eq!(ctx.settings.adapter, 0);
        assert_eq!(ctx.dialog_state.vram_size, 64);

        // Display combobox has both adapters, adapter 0 selected.
        let display_box = dialog
            .combos
            .get(&ctx.dialog_state.windows.display.unwrap())
            .unwrap();
        assert_eq!(display_box.items.len(), 2);
        assert_eq!(display_box.items[0].text, "NVIDIA GeForce4 Ti 4200");
        assert_eq!(display_box.items[0].item_data, 0);
        assert_eq!(display_box.items[1].text, "Secondary Display");
        assert_eq!(display_box.items[1].item_data, 1);
        assert_eq!(display_box.selected, Some(0));

        // Driver version and VRAM labels.
        assert_eq!(
            dialog
                .texts
                .get(&ctx.dialog_state.windows.driver_version.unwrap())
                .map(String::as_str),
            Some("Driver version: 6.14.01.4523")
        );
        assert_eq!(
            dialog
                .texts
                .get(&ctx.dialog_state.windows.vram_size.unwrap())
                .map(String::as_str),
            Some("VRAM: 64MB")
        );

        // Cached modes deduplicated: (800x600 has 16+32 + MS), (1024x768 has 32 + MS), (640x480 has 16).
        assert_eq!(ctx.adapter_modes.len(), 3);
        assert_eq!(
            ctx.adapter_modes[0],
            AdapterMode {
                width: 800,
                height: 600,
                flags: BIT_DEPTH_32
                    | BIT_DEPTH_16
                    | MULTISAMPLE_2X_WINDOWED
                    | MULTISAMPLE_2X_FULLSCREEN
                    | MULTISAMPLE_4X_FULLSCREEN,
            }
        );

        // Resolution combobox is sorted via CBS_SORT: 640x480, 800x600 (selected), 1024x768.
        let res_box = dialog
            .combos
            .get(&ctx.dialog_state.windows.resolution.unwrap())
            .unwrap();
        assert_eq!(res_box.items.len(), 3);
        assert_eq!(res_box.items[0].text, " 640 x  480");
        assert_eq!(res_box.items[1].text, " 800 x  600");
        assert_eq!(res_box.items[2].text, "1024 x  768");
        assert_eq!(res_box.selected, Some(1));

        // Refresh rate combobox has Default, 60 Hz, 75 Hz with 75 Hz selected.
        let rr_box = dialog
            .combos
            .get(&ctx.dialog_state.windows.refresh_rate.unwrap())
            .unwrap();
        assert_eq!(rr_box.items.len(), 3);
        assert_eq!(rr_box.items[0].text, "Default");
        assert_eq!(rr_box.items[0].item_data, 0);
        assert_eq!(rr_box.items[1].text, "60 Hz");
        assert_eq!(rr_box.items[1].item_data, 60);
        assert_eq!(rr_box.items[2].text, "75 Hz");
        assert_eq!(rr_box.items[2].item_data, 75);
        assert_eq!(rr_box.selected, Some(2));
        assert_eq!(ctx.settings.refresh_rate, 75);

        // Atomic FreeD3D8 and idempotency.
        ctx.free_d3d8(&mut d3d);
        assert!(ctx.direct3d8.is_none());
        assert_eq!(d3d.release_count, 1);
        assert!(d3d.active_handles.is_empty());

        ctx.free_d3d8(&mut d3d);
        assert_eq!(d3d.release_count, 1);
    }

    #[test]
    fn load_d3d8_failure_and_reinit_no_leak() {
        let (mut ctx, mut dialog) = make_standard_dialog();
        let mut d3d = make_sample_d3d8();
        d3d.fail_create = true;

        assert!(!ctx.load_d3d8(&mut dialog, &mut d3d));
        assert!(ctx.direct3d8.is_none());

        // Refresh rates / modes return false when D3D8 is absent, yet reset UI controls first.
        assert!(!ctx.load_adapter_refresh_rates(&mut dialog, &d3d));
        let rr_box = dialog
            .combos
            .get(&ctx.dialog_state.windows.refresh_rate.unwrap())
            .unwrap();
        assert_eq!(rr_box.items.len(), 1);
        assert_eq!(rr_box.items[0].text, "Default");
        assert!(!ctx.load_adapter_modes(&mut dialog, &d3d));

        // Succeed twice in a row: first handle must be released cleanly before second create.
        d3d.fail_create = false;
        assert!(ctx.load_d3d8(&mut dialog, &mut d3d));
        assert!(ctx.load_d3d8(&mut dialog, &mut d3d));
        assert_eq!(d3d.create_count, 2);
        assert_eq!(d3d.release_count, 1);
        assert_eq!(d3d.active_handles.len(), 1);

        ctx.free_d3d8(&mut d3d);
        assert_eq!(d3d.release_count, 2);
        assert!(d3d.active_handles.is_empty());
    }

    #[test]
    fn load_adapter_refresh_rates_resets_unmatched_rate_to_default() {
        let (mut ctx, mut dialog) = make_standard_dialog();
        let mut d3d = make_sample_d3d8();
        dialog.strings.insert(IDS_DEFAULT, "Vychozi".to_string());
        ctx.settings.refresh_rate = 144; // Not offered by adapter.

        assert!(ctx.load_d3d8(&mut dialog, &mut d3d));
        let rr_box = dialog
            .combos
            .get(&ctx.dialog_state.windows.refresh_rate.unwrap())
            .unwrap();
        assert_eq!(rr_box.items[0].text, "Vychozi");
        assert_eq!(rr_box.selected, Some(0));
        assert_eq!(ctx.settings.refresh_rate, D3DPRESENT_RATE_DEFAULT as i32);
    }

    #[test]
    fn load_adapter_modes_caps_at_max_adapter_modes_and_handles_negative_adapter() {
        let (mut ctx, mut dialog) = make_standard_dialog();
        let mut d3d = MockD3d8Host::new();
        let mut modes = Vec::new();
        for i in 0..300u32 {
            modes.push(D3dDisplayMode {
                width: 640 + i,
                height: 480 + i,
                refresh_rate: 60,
                format: D3DFMT_X8R8G8B8,
            });
        }
        d3d.adapters.push(MockAdapterSpec {
            identifier: None, // Forces empty driver version label path.
            modes,
            multisample_support: vec![],
        });

        // Direct D3D8 handle without display combo: verifies headless LoadD3D8 branch.
        ctx.dialog_state.windows.display = None;
        assert!(ctx.load_d3d8(&mut dialog, &mut d3d));
        assert!(ctx.direct3d8.is_some());

        assert!(ctx.load_adapter_modes(&mut dialog, &d3d));
        assert_eq!(ctx.adapter_modes.len(), MAX_ADAPTER_MODES);
        assert_eq!(
            dialog
                .texts
                .get(&ctx.dialog_state.windows.driver_version.unwrap())
                .map(String::as_str),
            Some("")
        );

        // Negative adapter index handled without panicking or wraparound.
        ctx.settings.adapter = -1;
        assert!(ctx.load_adapter_modes(&mut dialog, &d3d));
        assert!(ctx.adapter_modes.is_empty());
    }

    #[test]
    fn format_driver_version_handles_localized_and_malformed_templates() {
        let parts = DriverVersionParts {
            product: 4,
            version: 1,
            sub_version: 2,
            build: 3,
        };
        assert_eq!(
            format_driver_version("Verze ovladace: %d.%02d.%02d.%04d", parts),
            "Verze ovladace: 4.01.02.0003"
        );
        assert_eq!(
            format_driver_version("100%% %d/%d/%d/%d/%d %z %", parts),
            "100% 4/1/2/3/%d %z %"
        );
        // UTF-8 safe truncation on multi-byte character boundary.
        let s = "abc\u{00E9}def"; // 3 + 2 + 3 = 8 bytes
        assert_eq!(truncate_utf8_bytes(s, 4), "abc");
        assert_eq!(truncate_utf8_bytes(s, 5), "abc\u{00E9}");
    }
}
