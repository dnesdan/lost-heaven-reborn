//! Shared UI overlays, window display synchronization, and live gameplay
//! `WindowEvent`/`DeviceEvent` forwarding used by both `MainShellApp` and
//! `InteractiveGameplayApp`.
#![forbid(unsafe_code)]

use super::{LiveGameplaySessionController, PauseMenuAction};
use crate::loading_surface::LoadingSwapchain;
use lhr_engine::{
    game_options::{DisplayMode, GameOptions},
    session_hud_overlay::PauseMenuOverlay,
};
use winit::{
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
    window::Window,
};

/// Build the unified Czech `"NASTAVENÍ"` options overlay shown in both the
/// main menu shell and in-game live gameplay sessions.
#[must_use]
pub fn build_options_menu_overlay(
    options: &GameOptions,
    selected_index: usize,
) -> PauseMenuOverlay {
    let items = options.menu_items();
    PauseMenuOverlay {
        title: "NASTAVENÍ".to_string(),
        selected_index: selected_index.min(items.len().saturating_sub(1)),
        items,
        footer_hint: "Šipky / WASD: Výběr / Změnit  |  Enter: Potvrdit  |  Esc: Zpět".to_string(),
    }
}

/// Outcome of feeding a key press into the Main Menu Options modal (`6` / `O` / Nastavení).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OptionsMenuKeyOutcome {
    /// Key was not handled by the options menu.
    Ignored,
    /// Options overlay opened, closed, navigated, or modified a setting.
    RefreshOverlay { save: bool },
}

/// Shared key navigation and option adjustment when the Czech `"NASTAVENÍ"`
/// modal is already open.
pub fn handle_open_options_menu_key(
    open: &mut bool,
    selected_index: &mut usize,
    options: &mut GameOptions,
    code: KeyCode,
    allow_digit6_close: bool,
    repeat: bool,
) -> OptionsMenuKeyOutcome {
    let item_count = options.menu_items().len().max(1);
    match code {
        KeyCode::ArrowUp | KeyCode::KeyW => {
            *selected_index = (*selected_index + item_count - 1) % item_count;
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        }
        KeyCode::ArrowDown | KeyCode::KeyS => {
            *selected_index = (*selected_index + 1) % item_count;
            OptionsMenuKeyOutcome::RefreshOverlay { save: false }
        }
        KeyCode::ArrowLeft | KeyCode::KeyA => {
            let _ = options.adjust_item(*selected_index, -1);
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::ArrowRight | KeyCode::KeyD => {
            let _ = options.adjust_item(*selected_index, 1);
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
            if options.adjust_item(*selected_index, 0) {
                *open = false;
            }
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::Escape | KeyCode::KeyO if !repeat => {
            *open = false;
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        KeyCode::Digit6 if allow_digit6_close && !repeat => {
            *open = false;
            OptionsMenuKeyOutcome::RefreshOverlay { save: true }
        }
        _ => OptionsMenuKeyOutcome::RefreshOverlay { save: false },
    }
}

/// Handle a key press for the Main Menu Options modal (`O` / `6` / Nastavení).
pub fn handle_options_menu_key(
    open: &mut bool,
    selected_index: &mut usize,
    options: &mut GameOptions,
    code: KeyCode,
) -> OptionsMenuKeyOutcome {
    let item_count = options.menu_items().len().max(1);
    if !*open {
        if matches!(code, KeyCode::KeyO | KeyCode::Digit6) {
            *open = true;
            *selected_index = (*selected_index).min(item_count - 1);
            return OptionsMenuKeyOutcome::RefreshOverlay { save: false };
        }
        return OptionsMenuKeyOutcome::Ignored;
    }
    handle_open_options_menu_key(open, selected_index, options, code, true, false)
}

/// Shared display-mode / resolution / VSync synchronization helper used across
/// `MainShellApp` and `InteractiveGameplayApp`.
pub struct WindowDisplaySync;

impl WindowDisplaySync {
    /// Map the persisted `vsync` preference onto a safe `wgpu::PresentMode`.
    #[must_use]
    pub fn present_mode_for_vsync(vsync: bool) -> wgpu::PresentMode {
        if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        }
    }

    /// Apply `DisplayMode` and `ResolutionPreset` from `options` to an active `Window`.
    pub fn apply_window_display_options(window: &Window, options: &GameOptions) {
        match options.display_mode {
            DisplayMode::Windowed => {
                window.set_fullscreen(None);
                let [w, h] = options.resolution_preset.dimensions();
                let _ = window.request_inner_size(PhysicalSize::new(w, h));
            }
            DisplayMode::Borderless => {
                window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            }
            DisplayMode::Fullscreen => {
                let [target_w, target_h] = options.resolution_preset.dimensions();
                let monitor = window.current_monitor();
                let matching_mode = monitor.as_ref().and_then(|m| {
                    m.video_modes()
                        .filter(|mode| {
                            let size = mode.size();
                            size.width == target_w && size.height == target_h
                        })
                        .max_by_key(|mode| (mode.bit_depth(), mode.refresh_rate_millihertz()))
                });
                let fullscreen = match matching_mode {
                    Some(mode) => winit::window::Fullscreen::Exclusive(mode),
                    None => winit::window::Fullscreen::Borderless(monitor),
                };
                window.set_fullscreen(Some(fullscreen));
            }
        }
    }

    /// Re-apply controller display options to `window`, `swapchain`, and the
    /// host's cached `SurfaceConfiguration` (keeping `present_mode` in sync).
    pub fn sync_display_options(
        controller: &mut LiveGameplaySessionController,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
        surface_config: Option<&mut wgpu::SurfaceConfiguration>,
    ) -> Result<(), String> {
        controller.sync_display_options(window, swapchain)?;
        if let Some(surface) = surface_config {
            surface.present_mode = Self::present_mode_for_vsync(controller.options().vsync);
        }
        Ok(())
    }
}

/// Map the persisted `vsync` preference onto a safe `wgpu::PresentMode`.
#[must_use]
pub(crate) fn present_mode_for_vsync(vsync: bool) -> wgpu::PresentMode {
    WindowDisplaySync::present_mode_for_vsync(vsync)
}

/// Apply `DisplayMode` and `ResolutionPreset` from `options` to an active `Window`.
pub(crate) fn apply_window_display_options(window: &Window, options: &GameOptions) {
    WindowDisplaySync::apply_window_display_options(window, options);
}

/// Result of forwarding a single `WindowEvent` to an active
/// [`LiveGameplaySessionController`] through [`LiveControllerEventBridge`].
#[derive(Debug)]
pub enum BridgedWindowEventOutcome {
    /// Event was handled and requires no host lifecycle transition.
    Handled,
    /// Event was not a live-gameplay input/lifecycle event.
    Unhandled,
    /// Host window close was requested.
    CloseRequested,
    /// A key event produced a pending [`PauseMenuAction`].
    PauseAction(PauseMenuAction),
    /// A rendered frame queued a mission transition to the named scene.
    MissionChange(String),
    /// A rendered frame reached campaign completion.
    CampaignFinished,
}

/// Unified window focus, raw-mouse guard, and `WindowEvent`/`DeviceEvent`
/// forwarder shared by `MainShellApp` and `InteractiveGameplayApp`.
///
/// Guarantees that `CursorMoved` is suppressed once relative raw mouse motion
/// (`DeviceEvent::MouseMotion`) has been observed, preventing double-counted
/// mouse-look deltas in both host runners.
#[derive(Clone, Copy, Debug)]
pub struct LiveControllerEventBridge {
    window_focused: bool,
    raw_mouse_motion_seen: bool,
}

impl Default for LiveControllerEventBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveControllerEventBridge {
    #[must_use]
    pub fn new() -> Self {
        Self {
            window_focused: true,
            raw_mouse_motion_seen: false,
        }
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.window_focused = focused;
    }

    #[must_use]
    pub fn should_forward_cursor_moved(&self) -> bool {
        self.window_focused && !self.raw_mouse_motion_seen
    }

    /// Record relative raw mouse motion and forward it to the active controller
    /// when the host window is focused.
    pub fn forward_device_event(
        &mut self,
        controller: Option<&mut LiveGameplaySessionController>,
        event: DeviceEvent,
    ) {
        if !self.window_focused {
            return;
        }
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            self.raw_mouse_motion_seen = true;
            if let Some(controller) = controller {
                controller.handle_raw_mouse_motion(dx, dy);
            }
        }
    }

    /// Forward one physical keyboard event, synchronize any changed display
    /// options, and return any emitted [`PauseMenuAction`].
    #[allow(clippy::too_many_arguments)]
    pub fn forward_key_event(
        &mut self,
        controller: &mut LiveGameplaySessionController,
        window: Option<&Window>,
        swapchain: Option<&LoadingSwapchain<'static>>,
        surface_config: Option<&mut wgpu::SurfaceConfiguration>,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
        is_synthetic: bool,
    ) -> Result<Option<PauseMenuAction>, String> {
        let _ = controller.handle_key(code, state, repeat, is_synthetic);
        if let (Some(window), Some(swapchain)) = (window, swapchain) {
            WindowDisplaySync::sync_display_options(controller, window, swapchain, surface_config)?;
        }
        Ok(controller.take_pause_action())
    }

    /// Forward one `WindowEvent` to an active [`LiveGameplaySessionController`],
    /// handling focus, mouse buttons/wheel, raw-guarded cursor motion, keyboard
    /// input + display sync + pause action polling, resize, and frame redraw.
    pub fn forward_window_event(
        &mut self,
        controller: &mut LiveGameplaySessionController,
        window: &Window,
        swapchain: &LoadingSwapchain<'static>,
        surface_config: Option<&mut wgpu::SurfaceConfiguration>,
        event: WindowEvent,
    ) -> Result<BridgedWindowEventOutcome, String> {
        match event {
            WindowEvent::CloseRequested => Ok(BridgedWindowEventOutcome::CloseRequested),
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                if !focused {
                    controller.on_focus_lost();
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                controller.handle_mouse_button(button, state);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::MouseWheel { delta, .. } => {
                controller.handle_mouse_wheel(delta);
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.should_forward_cursor_moved() {
                    controller.handle_cursor_moved(position.x, position.y);
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return Ok(BridgedWindowEventOutcome::Handled);
                };
                match self.forward_key_event(
                    controller,
                    Some(window),
                    Some(swapchain),
                    surface_config,
                    code,
                    event.state,
                    event.repeat,
                    is_synthetic,
                )? {
                    Some(action) => Ok(BridgedWindowEventOutcome::PauseAction(action)),
                    None => Ok(BridgedWindowEventOutcome::Handled),
                }
            }
            WindowEvent::Resized(size) => {
                controller.on_resized(swapchain, size.width, size.height)?;
                Ok(BridgedWindowEventOutcome::Handled)
            }
            WindowEvent::RedrawRequested => {
                controller.step_and_render(window, swapchain)?;
                if let Some(change) = controller.pending_mission_change() {
                    return Ok(BridgedWindowEventOutcome::MissionChange(
                        change.target().to_owned(),
                    ));
                }
                if controller.campaign_finished() {
                    return Ok(BridgedWindowEventOutcome::CampaignFinished);
                }
                Ok(BridgedWindowEventOutcome::Handled)
            }
            _ => Ok(BridgedWindowEventOutcome::Unhandled),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_bridge_guards_cursor_moved_once_raw_mouse_motion_seen() {
        let mut bridge = LiveControllerEventBridge::new();
        assert!(bridge.should_forward_cursor_moved());

        bridge.set_focused(false);
        assert!(!bridge.should_forward_cursor_moved());

        // Raw motion while unfocused must not latch the raw-mouse guard.
        bridge.forward_device_event(None, DeviceEvent::MouseMotion { delta: (5.0, -2.0) });
        bridge.set_focused(true);
        assert!(bridge.should_forward_cursor_moved());

        // Raw motion while focused suppresses subsequent CursorMoved forwarding.
        bridge.forward_device_event(None, DeviceEvent::MouseMotion { delta: (3.0, 1.0) });
        assert!(!bridge.should_forward_cursor_moved());
    }

    #[test]
    fn shared_options_overlay_has_czech_title_and_clamps_index() {
        let options = GameOptions::default();
        let overlay = build_options_menu_overlay(&options, 999);
        assert_eq!(overlay.title, "NASTAVENÍ");
        assert_eq!(overlay.selected_index, overlay.items.len() - 1);
    }

    #[test]
    fn window_display_sync_maps_vsync_present_modes() {
        assert_eq!(
            WindowDisplaySync::present_mode_for_vsync(true),
            wgpu::PresentMode::AutoVsync
        );
        assert_eq!(
            WindowDisplaySync::present_mode_for_vsync(false),
            wgpu::PresentMode::AutoNoVsync
        );
    }
}
