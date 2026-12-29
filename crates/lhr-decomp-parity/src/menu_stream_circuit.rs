#![forbid(unsafe_code)]
//! Port of `GM_Menu` (12 methods), `G_Stream` (13 methods), and `C_circuit` (11 methods)
//! from `mafia-re` (`Game.exe`, 36 functions total).
//!
//! Reference sources:
//! - `game/ui/g_menu.cpp`, `game/ui/g_menu.h`, `game/ui/g_m_comps.h`
//! - `game/ui/g_loadsave.cpp`, `game/ui/g_loadsave.h`
//! - `game/ui/racing.cpp`, `game/ui/racing.h`, `game/ai/pathweb.h`

use std::f32::consts::TAU;
use std::fs::File;
use std::io::{Cursor, Read, Seek, Write};
use std::ops::{Add, Sub};
use std::path::Path;

// ============================================================================
// Constants (exact Game.exe / mafia-re values)
// ============================================================================

// GM_Menu::flags (`g_menu.h`)
pub const MENUF_DRAW_PARENT: u32 = 0x10000;
pub const MENUF_UNKNOWN_80000: u32 = 0x80000;
pub const MENUF_INVENTORY_CLOSES: u32 = 0x100000;

// GM_Menu::Draw flags (`g_menu.h`)
pub const MENUDRAW_ALL: u32 = 0xffff_ffff;
pub const MENUDRAW_PASSED: u32 = 0xff00_0000;
pub const MENUDRAW_CURSOR: u32 = 0x1000_0000;
pub const MENUDRAW_ACTIVE_MENU: u32 = 0x4000_0000;

// GM_Component::flags (`g_m_comps.h`)
pub const COMPF_FONT: u32 = 0x0f;
pub const COMPF_VISIBLE: u32 = 0x10;
pub const COMPF_ENABLED: u32 = 0x20;
pub const COMPF_TEXT_RIGHT: u32 = 0x40;
pub const COMPF_TEXT_CENTER: u32 = 0x80;
pub const COMPF_ALTERNATE_COLOR: u32 = 0x100;
pub const COMPF_ALTERNATE_STYLE: u32 = 0x200;
pub const COMPF_TEXT_RED: u32 = 0x400;
pub const COMPF_X_BOX: u32 = 0x800;
pub const COMPF_AI: u32 = 0x1000;
pub const COMPF_MOUSE_CAPTURE: u32 = 0x4000;
pub const COMPF_ACTIVATABLE: u32 = 0x8000;
pub const COMPF_PRESSED: u32 = 0x1000_0000;
pub const COMPF_ACTIVE: u32 = 0x8000_0000;

// Component types (`g_m_comps.h`)
pub const COMP_TYPE_BASE: u32 = u32::from_be_bytes(*b"comp");
pub const COMP_TYPE_WINDOW: u32 = u32::from_be_bytes(*b"wind");
pub const COMP_TYPE_NAHRADA: u32 = u32::from_be_bytes(*b"xxxx");
pub const WINDOW_TITLE_HEIGHT: f32 = 40.0;

// Menu resource creation constants (`g_menu.cpp`)
pub const ITC_ALPHA: u32 = 0x1;
pub const I3DSOUND_AMBIENT: u32 = 1;
pub const MENU_TEX_TOP: &str = "papir5a.tga";
pub const MENU_TEX_BOTTOM: &str = "papir3.tga";
pub const MENU_TEX_SPONKA: &str = "sponka.tga";
pub const MENU_TEX_PROGRESS: &str = "kulicky.tga";
pub const MENU_SOUND_OPEN: &str = "sounds\\menuopen.wav";
pub const MENU_SOUND_CLOSE: &str = "sounds\\menuclose.wav";
pub const MENU_SOUND_CHANGE: &str = "sounds\\menuchange.wav";
pub const MENU_BLINK_HIDE_THRESHOLD_MS: u32 = 700;

// G_Stream constants (`g_loadsave.h`)
pub const STREAM_KEY1: u32 = 0x2310_1976;
pub const STREAM_KEY2: u32 = 0x1007_2002;
pub const STREAM_HEAD_WORDS: usize = 6;
pub const STREAM_HEAD_BYTES: usize = STREAM_HEAD_WORDS * 4;
pub const MAX_STREAM_ALLOC: usize = 64 * 1024 * 1024;
pub const PROFILE_MAGIC: u32 = u32::from_be_bytes(*b"Prof");
pub const SAVEGAME_MAGIC: u32 = u32::from_be_bytes(*b"SavG");

// C_circuit & pathweb constants (`racing.h`, `racing.cpp`, `pathweb.h`)
pub const CIRCUIT_FIRST_GATE_NODE: u16 = 0x27c;
pub const CIRCUIT_PATH_A_NODE: u16 = 2;
pub const CIRCUIT_PATH_B_NODE: u16 = 3;
pub const CIRCUIT_BEST_TIMES: usize = 12;
pub const ER_LOCK_PASSED: i32 = 0;
pub const ER_LOCK_OPEN: i32 = 1;
pub const ER_LOCK_LOCKED: i32 = 2;
pub const WEBF_STOP: u16 = 0x8;
pub const WEBF_ONEWAY: u16 = 0x80;
pub const CIRCUIT_NAME_LEN: usize = 0x20;
pub const BEST_TIME_NAME_LEN: usize = 0x20;
pub const BEST_TIME_RECORD_BYTES: usize = 0x28;
pub const MAX_BEST_TIMES_LOAD: usize = 4096;
pub const DEFAULT_BEST_TIME_DRIVER: &str = "mafia test driver";
pub const DEFAULT_BEST_TIME_MS: u32 = 100;

/// Type alias for `G_Stream::head[6]`.
pub type StreamHead = [u32; STREAM_HEAD_WORDS];
/// Type alias for 32-byte fixed ASCII name fields in `C_circuit` / `C_best_time`.
pub type NameBuffer32 = [u8; CIRCUIT_NAME_LEN];
/// Type alias for `C_circuit::fast_times` / `slow_times` (8 entries).
pub type CircuitTimeTable = [u32; 8];

// ============================================================================
// Shared Math & Defensive Helpers
// ============================================================================

#[inline]
fn sanitize_f32(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn copy_cstr_bytes(dst: &mut [u8], src: &str) {
    dst.fill(0);
    let bytes = src.as_bytes();
    let len = bytes.len().min(dst.len());
    dst[..len].copy_from_slice(&bytes[..len]);
}

fn decode_cstr_lossy(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// 2D vector (`S_vector2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Default for Vec2 {
    fn default() -> Self {
        Self { x: 1.0, y: 1.0 }
    }
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// 3D vector (`S_vector`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub const fn zero() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    pub fn sanitized(self) -> Self {
        Self {
            x: sanitize_f32(self.x),
            y: sanitize_f32(self.y),
            z: sanitize_f32(self.z),
        }
    }

    pub fn scale(self, s: f32) -> Self {
        let a = self.sanitized();
        let f = sanitize_f32(s);
        Self {
            x: sanitize_f32(a.x * f),
            y: sanitize_f32(a.y * f),
            z: sanitize_f32(a.z * f),
        }
    }

    pub fn magnitude(self) -> f32 {
        let a = self.sanitized();
        let sq = a.x * a.x + a.y * a.y + a.z * a.z;
        if sq.is_finite() && sq > 0.0 {
            let root = sq.sqrt();
            if root.is_finite() {
                root
            } else {
                0.0
            }
        } else {
            0.0
        }
    }

    pub fn normalized_or(self, fallback: Self) -> Self {
        let len = self.magnitude();
        if len > 1e-6 {
            self.scale(1.0 / len)
        } else {
            fallback.sanitized()
        }
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        let a = self.sanitized();
        let b = rhs.sanitized();
        Self {
            x: sanitize_f32(a.x + b.x),
            y: sanitize_f32(a.y + b.y),
            z: sanitize_f32(a.z + b.z),
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        let a = self.sanitized();
        let b = rhs.sanitized();
        Self {
            x: sanitize_f32(a.x - b.x),
            y: sanitize_f32(a.y - b.y),
            z: sanitize_f32(a.z - b.z),
        }
    }
}

// ============================================================================
// Part 1: GM_Menu (12 functions from game/ui/g_menu.cpp)
// ============================================================================

/// Texture handle loaded by `GM_Menu::LoadResources`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuTexture {
    pub name: String,
    pub flags: u32,
}

/// Ambient menu sound loaded by `GM_Menu::LoadResources`.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuSound {
    pub path: String,
    pub sound_type: u32,
    pub out_vol: f32,
    pub volume: f32,
    pub updated: bool,
    pub is_on: bool,
}

/// Shared menu textures and sounds (`GM_Menu` static resource fields).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuResources {
    pub texture_menu_top: Option<MenuTexture>,
    pub texture_menu_bottom: Option<MenuTexture>,
    pub texture_sponka: Option<MenuTexture>,
    pub texture_progress: Option<MenuTexture>,
    pub menu_sound_open: Option<MenuSound>,
    pub menu_sound_close: Option<MenuSound>,
    pub menu_sound_change: Option<MenuSound>,
    pub released_log: Vec<String>,
}

/// A component in a `GM_Menu` tree (`GM_Component`).
#[derive(Debug, Clone, PartialEq)]
pub struct MenuComponent {
    pub id: u32,
    pub comp_type: u32,
    pub flags: u32,
    pub text_id: u32,
    pub text: Option<String>,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub rel_x: f32,
    pub rel_y: f32,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub duplicable: bool,
}

impl MenuComponent {
    pub fn new(id: u32, comp_type: u32, flags: u32, sx: f32, sy: f32) -> Self {
        Self {
            id,
            comp_type,
            flags,
            text_id: 0,
            text: None,
            x: 0.0,
            y: 0.0,
            sx: sanitize_f32(sx),
            sy: sanitize_f32(sy),
            rel_x: 0.0,
            rel_y: 0.0,
            parent: None,
            children: Vec::new(),
            duplicable: true,
        }
    }

    pub fn is_activatable(&self) -> bool {
        (self.flags & COMPF_ENABLED != 0)
            && (self.flags & COMPF_VISIBLE != 0)
            && (self.flags & COMPF_ACTIVATABLE != 0)
    }
}

/// Layout adjustment targets for `GM_Menu::PridejComponent` and `GM_Menu::PridejComponentPod`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComponentShiftTargets {
    pub grow_id: u32,
    pub move_id1: u32,
    pub move_id2: u32,
    pub move_id3: u32,
}

/// Recorded rendering operations emitted by `GM_Menu::Draw`.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuDrawCommand {
    SetZBuffer(bool),
    SetViewport {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    DrawComponent {
        menu_id: u32,
        component_id: u32,
        comp_type: u32,
        x: f32,
        y: f32,
        sx: f32,
        sy: f32,
        draw_flags: u32,
    },
    DrawCursor {
        x: f32,
        y: f32,
    },
}

/// Render state and command log passed into `GM_Menu::Draw`.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuDrawContext {
    pub screen_sx: i32,
    pub screen_sy: i32,
    pub menu_screen_scale: Vec2,
    pub blink_time: u32,
    pub active_menu_id: Option<u32>,
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub zbuffer_enabled: bool,
    pub commands: Vec<MenuDrawCommand>,
}

impl Default for MenuDrawContext {
    fn default() -> Self {
        Self {
            screen_sx: 800,
            screen_sy: 600,
            menu_screen_scale: Vec2::new(1.0, 1.0),
            blink_time: 0,
            active_menu_id: None,
            cursor_x: 0,
            cursor_y: 0,
            zbuffer_enabled: true,
            commands: Vec::new(),
        }
    }
}

impl MenuDrawContext {
    fn set_zbuffer(&mut self, enabled: bool) {
        self.zbuffer_enabled = enabled;
        self.commands.push(MenuDrawCommand::SetZBuffer(enabled));
    }

    fn set_viewport(&mut self, x: i32, y: i32, sx: i32, sy: i32) {
        let vx = x.max(0);
        let vy = y.max(0);
        let screen_w = self.screen_sx.max(0);
        let screen_h = self.screen_sy.max(0);
        let mut width = sx.max(0);
        let mut height = sy.max(0);
        if vx.saturating_add(width) > screen_w {
            width = screen_w.saturating_sub(vx).max(0);
        }
        if vy.saturating_add(height) > screen_h {
            height = screen_h.saturating_sub(vy).max(0);
        }
        self.commands.push(MenuDrawCommand::SetViewport {
            x: vx,
            y: vy,
            width,
            height,
        });
    }
}

/// Scene camera frame updated by `GM_Menu::TickCamera`.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuCameraFrame {
    pub pos: Vec3,
    pub dir: Vec3,
    pub roll: f32,
    pub update_count: u32,
}

impl Default for MenuCameraFrame {
    fn default() -> Self {
        Self {
            pos: Vec3::new(0.0, 0.0, 1.0),
            dir: Vec3::new(0.0, 0.0, -1.0),
            roll: 0.0,
            update_count: 0,
        }
    }
}

impl MenuCameraFrame {
    pub fn set_dir(&mut self, dir: Vec3, roll: f32) {
        self.dir = dir.normalized_or(self.dir);
        self.roll = sanitize_f32(roll);
    }
}

/// Static camera transition & circling state of `GM_Menu` (`g_menu.cpp`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuCameraState {
    pub last_kamera_target_id: u32,
    pub tc_frame: Option<MenuCameraFrame>,
    pub tc_act_camera: Vec3,
    pub tc_act_target: Vec3,
    pub tc_dest_camera: Vec3,
    pub tc_dest_target: Vec3,
    pub tc_speed_camera: Vec3,
    pub tc_speed_target: Vec3,
    pub circle_pos: Vec3,
    pub circle_time: f32,
    pub circle_scale: f32,
}

/// Safe Rust representation of `GM_Menu` (`g_menu.h` / `g_menu.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub menu_id: u32,
    pub parent: Option<Box<Menu>>,
    pub root: Option<usize>,
    pub active: Option<usize>,
    pub nodes: Vec<MenuComponent>,
    pub components: Vec<usize>,
    pub closing: bool,
    pub close_code: i32,
    pub open_id: u32,
    pub flags: u32,
    pub screen_scale: Vec2,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Menu {
    pub fn new(menu_id: u32) -> Self {
        Self {
            menu_id,
            parent: None,
            root: None,
            active: None,
            nodes: Vec::new(),
            components: Vec::new(),
            closing: false,
            close_code: 0,
            open_id: 0,
            flags: MENUF_DRAW_PARENT,
            screen_scale: Vec2::new(1.0, 1.0),
        }
    }

    /// Inserts a new component into the menu, linking it to an optional parent handle.
    pub fn add_component(&mut self, mut comp: MenuComponent, parent: Option<usize>) -> usize {
        let valid_parent = parent.filter(|&p| p < self.nodes.len());
        comp.parent = valid_parent;
        let handle = self.nodes.len();
        self.nodes.push(comp);
        if let Some(p) = valid_parent {
            self.nodes[p].children.push(handle);
        }
        self.components.push(handle);
        if self.root.is_none() {
            self.root = Some(handle);
        }
        handle
    }

    /// Returns the arena handle of the first active component matching `id` (`FindComponentByID`).
    pub fn find_component_by_id(&self, id: u32) -> Option<usize> {
        for &handle in &self.components {
            if let Some(comp) = self.nodes.get(handle) {
                if comp.id == id {
                    return Some(handle);
                }
            }
        }
        None
    }

    /// Finds the activatable component with the highest id below `id`, wrapping around to the
    /// highest id overall (`GM_Menu::FindComponentByIDPrev`, 0x005eb320).
    pub fn find_component_by_id_prev(&self, id: u32) -> Option<usize> {
        let mut found: Option<usize> = None;
        let mut found_id: u32 = 0;
        for &handle in &self.components {
            if let Some(comp) = self.nodes.get(handle) {
                if comp.id < id && comp.is_activatable() && comp.id > found_id {
                    found_id = comp.id;
                    found = Some(handle);
                }
            }
        }
        if found.is_some() {
            return found;
        }
        for &handle in &self.components {
            if let Some(comp) = self.nodes.get(handle) {
                if comp.is_activatable() && comp.id > found_id {
                    found_id = comp.id;
                    found = Some(handle);
                }
            }
        }
        found
    }

    pub fn component(&self, handle: usize) -> Option<&MenuComponent> {
        self.nodes.get(handle)
    }

    pub fn component_by_id(&self, id: u32) -> Option<&MenuComponent> {
        self.find_component_by_id(id)
            .and_then(|h| self.nodes.get(h))
    }

    fn client_origin(&self, handle: usize, scale: Vec2, depth: usize) -> (f32, f32) {
        if depth > self.nodes.len() {
            return (0.0, 0.0);
        }
        let Some(comp) = self.nodes.get(handle) else {
            return (0.0, 0.0);
        };
        match comp.comp_type {
            COMP_TYPE_WINDOW => (comp.x, sanitize_f32(scale.y) * WINDOW_TITLE_HEIGHT + comp.y),
            COMP_TYPE_NAHRADA => {
                if let Some(parent_h) = comp.parent {
                    self.client_origin(parent_h, scale, depth + 1)
                } else {
                    (comp.x, comp.y)
                }
            }
            _ => (comp.x, comp.y),
        }
    }

    fn after_move_single(&mut self, handle: usize, scale: Vec2) {
        let Some(parent_opt) = self.nodes.get(handle).map(|c| c.parent) else {
            return;
        };
        let (ox, oy) = match parent_opt {
            Some(p) => self.client_origin(p, scale, 0),
            None => (0.0, 0.0),
        };
        if let Some(comp) = self.nodes.get_mut(handle) {
            comp.x = sanitize_f32(ox + comp.rel_x);
            comp.y = sanitize_f32(oy + comp.rel_y);
        }
    }

    fn base_after_move(&mut self, handle: usize, scale: Vec2, visited: &mut [bool]) {
        if handle >= self.nodes.len() || handle >= visited.len() || visited[handle] {
            return;
        }
        visited[handle] = true;
        self.after_move_single(handle, scale);
        let children = self.nodes[handle].children.clone();
        for child in children {
            self.base_after_move(child, scale, visited);
        }
    }

    fn base_draw(
        &self,
        handle: usize,
        draw_flags: u32,
        ctx: &mut MenuDrawContext,
        visited: &mut [bool],
    ) {
        if handle >= self.nodes.len() || handle >= visited.len() || visited[handle] {
            return;
        }
        visited[handle] = true;
        let comp = &self.nodes[handle];
        if comp.flags & COMPF_VISIBLE != 0 {
            let effective_flags = draw_flags & (comp.flags | MENUDRAW_PASSED);
            ctx.commands.push(MenuDrawCommand::DrawComponent {
                menu_id: self.menu_id,
                component_id: comp.id,
                comp_type: comp.comp_type,
                x: comp.x,
                y: comp.y,
                sx: comp.sx,
                sy: comp.sy,
                draw_flags: effective_flags,
            });
            for &child in &comp.children {
                self.base_draw(child, effective_flags, ctx, visited);
            }
        }
    }

    fn duplicate_component(&mut self, src_handle: usize) -> Option<usize> {
        let src = self.nodes.get(src_handle)?.clone();
        if !src.duplicable {
            return None;
        }
        let dup = MenuComponent {
            id: src.id.wrapping_add(1),
            comp_type: src.comp_type,
            flags: src.flags & !COMPF_ACTIVE,
            text_id: src.text_id,
            text: src.text.clone(),
            x: src.x,
            y: src.y,
            sx: src.sx,
            sy: src.sy,
            rel_x: src.rel_x,
            rel_y: src.rel_y,
            parent: src.parent,
            children: Vec::new(),
            duplicable: src.duplicable,
        };
        let dup_handle = self.nodes.len();
        self.nodes.push(dup);
        if let Some(parent_h) = src.parent {
            if let Some(parent) = self.nodes.get_mut(parent_h) {
                if let Some(pos) = parent.children.iter().position(|&h| h == src_handle) {
                    parent.children.insert(pos + 1, dup_handle);
                } else {
                    parent.children.push(dup_handle);
                }
            }
        }
        Some(dup_handle)
    }

    fn apply_shift_targets(&mut self, dup_sy: f32, targets: ComponentShiftTargets) {
        let delta = sanitize_f32(dup_sy);
        if targets.grow_id != 0 {
            if let Some(window_h) = self.find_component_by_id(targets.grow_id) {
                if let Some(window) = self.nodes.get_mut(window_h) {
                    window.sy = sanitize_f32(window.sy + delta);
                }
            }
        }
        for move_id in [targets.move_id1, targets.move_id2, targets.move_id3] {
            if move_id != 0 {
                if let Some(comp_h) = self.find_component_by_id(move_id) {
                    if let Some(comp) = self.nodes.get_mut(comp_h) {
                        comp.rel_y = sanitize_f32(comp.rel_y + delta);
                    }
                }
            }
        }
    }

    fn delete_component_inner(&mut self, id: u32, visited: &mut Vec<usize>) {
        let Some(handle) = self.find_component_by_id(id) else {
            return;
        };
        if visited.contains(&handle) {
            return;
        }
        visited.push(handle);

        let child_ids: Vec<u32> = self.nodes[handle]
            .children
            .iter()
            .filter_map(|&ch| self.nodes.get(ch).map(|c| c.id))
            .collect();
        for child_id in child_ids {
            self.delete_component_inner(child_id, visited);
        }

        if let Some(parent_h) = self.nodes[handle].parent.take() {
            if let Some(parent) = self.nodes.get_mut(parent_h) {
                parent.children.retain(|&ch| ch != handle);
            }
        }
        self.nodes[handle].children.clear();
        if self.root == Some(handle) {
            self.root = None;
        }
        if self.active == Some(handle) {
            self.active = None;
        }
        self.components.retain(|&ch| ch != handle);
    }

    // ------------------------------------------------------------------------
    // 1. GM_Menu::LoadResources (Game.exe 0x005e9960 / RVA 0x1e9960)
    // ------------------------------------------------------------------------
    pub fn load_resources(resources: &mut MenuResources) {
        if resources.texture_menu_top.is_none() {
            resources.texture_menu_top = Some(MenuTexture {
                name: MENU_TEX_TOP.to_string(),
                flags: ITC_ALPHA,
            });
        }
        if resources.texture_menu_bottom.is_none() {
            resources.texture_menu_bottom = Some(MenuTexture {
                name: MENU_TEX_BOTTOM.to_string(),
                flags: ITC_ALPHA,
            });
        }
        if resources.texture_sponka.is_none() {
            resources.texture_sponka = Some(MenuTexture {
                name: MENU_TEX_SPONKA.to_string(),
                flags: ITC_ALPHA,
            });
        }
        if resources.texture_progress.is_none() {
            resources.texture_progress = Some(MenuTexture {
                name: MENU_TEX_PROGRESS.to_string(),
                flags: ITC_ALPHA,
            });
        }
        if resources.menu_sound_open.is_none() {
            resources.menu_sound_open = Some(MenuSound {
                path: MENU_SOUND_OPEN.to_string(),
                sound_type: I3DSOUND_AMBIENT,
                out_vol: 1.0,
                volume: 1.0,
                updated: true,
                is_on: false,
            });
        }
        if resources.menu_sound_close.is_none() {
            resources.menu_sound_close = Some(MenuSound {
                path: MENU_SOUND_CLOSE.to_string(),
                sound_type: I3DSOUND_AMBIENT,
                out_vol: 1.0,
                volume: 1.0,
                updated: true,
                is_on: false,
            });
        }
        if resources.menu_sound_change.is_none() {
            resources.menu_sound_change = Some(MenuSound {
                path: MENU_SOUND_CHANGE.to_string(),
                sound_type: I3DSOUND_AMBIENT,
                out_vol: 1.0,
                volume: 1.0,
                updated: true,
                is_on: false,
            });
        }
    }

    // ------------------------------------------------------------------------
    // 2. GM_Menu::UnloadResources (Game.exe 0x005e9b40 / RVA 0x1e9b40)
    // ------------------------------------------------------------------------
    pub fn unload_resources(resources: &mut MenuResources) {
        if let Some(tex) = resources.texture_menu_top.take() {
            resources.released_log.push(tex.name);
        }
        if let Some(tex) = resources.texture_menu_bottom.take() {
            resources.released_log.push(tex.name);
        }
        if let Some(tex) = resources.texture_sponka.take() {
            resources.released_log.push(tex.name);
        }
        if let Some(tex) = resources.texture_progress.take() {
            resources.released_log.push(tex.name);
        }
        if let Some(snd) = resources.menu_sound_open.take() {
            resources.released_log.push(snd.path);
        }
        if let Some(snd) = resources.menu_sound_close.take() {
            resources.released_log.push(snd.path);
        }
        if let Some(snd) = resources.menu_sound_change.take() {
            resources.released_log.push(snd.path);
        }
    }

    // ------------------------------------------------------------------------
    // 3. GM_Menu::DeleteComponent (Game.exe 0x005ea700 / RVA 0x1ea700)
    // ------------------------------------------------------------------------
    pub fn delete_component(&mut self, id: u32) {
        let mut visited = Vec::new();
        self.delete_component_inner(id, &mut visited);
    }

    // ------------------------------------------------------------------------
    // 4. GM_Menu::Draw (Game.exe 0x005ea7e0 / RVA 0x1ea7e0)
    // ------------------------------------------------------------------------
    pub fn draw(&mut self, mut draw_flags: u32, ctx: &mut MenuDrawContext) {
        ctx.set_zbuffer(false);
        if ctx.blink_time > MENU_BLINK_HIDE_THRESHOLD_MS {
            draw_flags &= !MENUDRAW_CURSOR;
        }
        if self.flags & MENUF_DRAW_PARENT != 0 {
            if let Some(parent) = self.parent.as_deref_mut() {
                parent.draw(draw_flags & !MENUDRAW_ACTIVE_MENU, ctx);
            }
        }
        if let Some(root_handle) = self.root {
            ctx.set_viewport(0, 0, ctx.screen_sx, ctx.screen_sy);
            let scale = ctx.menu_screen_scale;
            let mut move_visited = vec![false; self.nodes.len()];
            self.base_after_move(root_handle, scale, &mut move_visited);
            let mut draw_visited = vec![false; self.nodes.len()];
            self.base_draw(root_handle, draw_flags, ctx, &mut draw_visited);
        }
        if ctx.active_menu_id == Some(self.menu_id) {
            ctx.set_viewport(0, 0, ctx.screen_sx, ctx.screen_sy);
            ctx.commands.push(MenuDrawCommand::DrawCursor {
                x: ctx.cursor_x as f32,
                y: ctx.cursor_y as f32,
            });
        }
        ctx.set_zbuffer(true);
    }

    // ------------------------------------------------------------------------
    // 5. GM_Menu::UtilCenterV (Game.exe 0x005eae80 / RVA 0x1eae80)
    // ------------------------------------------------------------------------
    pub fn util_center_v(&mut self, id: u32, screen_sy: i32) {
        let Some(handle) = self.find_component_by_id(id) else {
            return;
        };
        let parent_sy = self.nodes[handle]
            .parent
            .and_then(|p| self.nodes.get(p))
            .map(|p| sanitize_f32(p.sy));
        let comp_sy = sanitize_f32(self.nodes[handle].sy);
        let container_sy = parent_sy.unwrap_or(screen_sy.max(0) as f32);
        self.nodes[handle].rel_y = sanitize_f32((container_sy - comp_sy) * 0.5);
    }

    // ------------------------------------------------------------------------
    // 6. GM_Menu::GetDisabled (Game.exe 0x005eaf00 / RVA 0x1eaf00)
    // ------------------------------------------------------------------------
    /// Returns whether the component has `COMPF_ENABLED` set (matching the
    /// original `GM_Menu::GetDisabled` inversion where enabled => `true`).
    pub fn get_disabled(&self, id: u32) -> bool {
        self.find_component_by_id(id)
            .and_then(|h| self.nodes.get(h))
            .is_some_and(|c| c.flags & COMPF_ENABLED != 0)
    }

    // ------------------------------------------------------------------------
    // 7. GM_Menu::SetAlternateStyle (Game.exe 0x005eaf50 / RVA 0x1eaf50)
    // ------------------------------------------------------------------------
    pub fn set_alternate_style(&mut self, id: u32, style: bool) {
        if let Some(handle) = self.find_component_by_id(id) {
            if let Some(comp) = self.nodes.get_mut(handle) {
                if style {
                    comp.flags |= COMPF_ALTERNATE_STYLE;
                } else {
                    comp.flags &= !COMPF_ALTERNATE_STYLE;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // 8. GM_Menu::SetAlternateColor (Game.exe 0x005eaf90 / RVA 0x1eaf90)
    // ------------------------------------------------------------------------
    pub fn set_alternate_color(&mut self, id: u32, color: bool) {
        if let Some(handle) = self.find_component_by_id(id) {
            if let Some(comp) = self.nodes.get_mut(handle) {
                if color {
                    comp.flags |= COMPF_ALTERNATE_COLOR;
                } else {
                    comp.flags &= !COMPF_ALTERNATE_COLOR;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // 9. GM_Menu::ActivateByIDOrPrev (Game.exe 0x005eb280 / RVA 0x1eb280)
    // ------------------------------------------------------------------------
    pub fn activate_by_id_or_prev(&mut self, id: u32) {
        if let Some(prev_active) = self.active {
            if let Some(comp) = self.nodes.get_mut(prev_active) {
                comp.flags &= !COMPF_ACTIVE;
            }
        }
        self.active = self.find_component_by_id(id);
        if let Some(handle) = self.active {
            if let Some(comp) = self.nodes.get_mut(handle) {
                if comp.is_activatable() {
                    comp.flags |= COMPF_ACTIVE;
                } else {
                    self.active = None;
                }
            } else {
                self.active = None;
            }
        }
        if self.active.is_none() {
            self.active = self.find_component_by_id_prev(id);
        }
        if let Some(handle) = self.active {
            if let Some(comp) = self.nodes.get_mut(handle) {
                comp.flags |= COMPF_ACTIVE;
            }
        }
    }

    // ------------------------------------------------------------------------
    // 10. GM_Menu::PridejComponent (Game.exe 0x005eb550 / RVA 0x1eb550)
    // ------------------------------------------------------------------------
    pub fn pridej_component(
        &mut self,
        y: f32,
        id: u32,
        new_id: u32,
        targets: ComponentShiftTargets,
    ) -> f32 {
        let safe_y = sanitize_f32(y);
        let Some(src_handle) = self.find_component_by_id(id) else {
            return safe_y;
        };
        let Some(dup_handle) = self.duplicate_component(src_handle) else {
            return safe_y;
        };
        self.components.push(dup_handle);
        let dup_sy = {
            let dup = &mut self.nodes[dup_handle];
            dup.rel_y = safe_y;
            dup.id = new_id;
            dup.sy
        };
        let scale = self.screen_scale;
        self.after_move_single(dup_handle, scale);
        self.apply_shift_targets(dup_sy, targets);
        sanitize_f32(self.nodes[dup_handle].rel_y + dup_sy)
    }

    // ------------------------------------------------------------------------
    // 11. GM_Menu::PridejComponentPod (Game.exe 0x005eb7d0 / RVA 0x1eb7d0)
    // ------------------------------------------------------------------------
    pub fn pridej_component_pod(&mut self, id: u32, new_id: u32, targets: ComponentShiftTargets) {
        let Some(src_handle) = self.find_component_by_id(id) else {
            return;
        };
        let src_bottom = sanitize_f32(self.nodes[src_handle].rel_y + self.nodes[src_handle].sy);
        let Some(dup_handle) = self.duplicate_component(src_handle) else {
            return;
        };
        self.components.push(dup_handle);
        let dup_sy = {
            let dup = &mut self.nodes[dup_handle];
            dup.rel_y = src_bottom;
            dup.id = new_id;
            dup.sy
        };
        let scale = self.screen_scale;
        self.after_move_single(dup_handle, scale);
        self.apply_shift_targets(dup_sy, targets);
    }

    // ------------------------------------------------------------------------
    // 12. GM_Menu::TickCamera (Game.exe 0x005ec8a0 / RVA 0x1ec8a0)
    // ------------------------------------------------------------------------
    pub fn tick_camera(state: &mut MenuCameraState, time_ms: u32) {
        let base_scale = sanitize_f32(state.circle_scale);
        state.circle_scale = (base_scale + (time_ms as f32) / 10000.0).min(1.0);

        let raw_time = sanitize_f32(state.circle_time) + (time_ms as f32) / 5000.0;
        state.circle_time = if !raw_time.is_finite() {
            0.0
        } else if raw_time > TAU {
            raw_time.rem_euclid(TAU)
        } else {
            raw_time
        };

        if let Some(frame) = state.tc_frame.as_ref() {
            let dir = frame.dir.sanitized();
            let sin_t = state.circle_time.sin();
            let cos_t = state.circle_time.cos();
            let right_term = Vec3::new(dir.z, 0.0, -dir.x).scale(sin_t * 0.1);
            let up_term = Vec3::new(0.0, 1.0, 0.0).scale(cos_t * 0.05);
            state.circle_pos = right_term.add(up_term).scale(state.circle_scale);
        }

        let t = (time_ms as f32) * 0.001;
        state.tc_act_target = state
            .tc_act_target
            .add(state.tc_speed_target.scale(t * 0.3));
        state.tc_act_camera = state
            .tc_act_camera
            .add(state.tc_speed_camera.scale(t * 0.3));

        if let Some(frame) = state.tc_frame.as_mut() {
            frame.pos = state.tc_act_camera.add(state.circle_pos);
            frame.set_dir(state.tc_act_target.sub(state.tc_act_camera), 0.0);
            frame.update_count = frame.update_count.saturating_add(1);
        }

        let camera = state.tc_dest_camera.sub(state.tc_act_camera);
        let target = state.tc_dest_target.sub(state.tc_act_target);
        state.tc_speed_camera = state.tc_speed_camera.scale(0.98).add(camera.scale(0.02));
        state.tc_speed_target = state.tc_speed_target.scale(0.98).add(target.scale(0.02));
    }
}

// ============================================================================
// Part 2: G_Stream (13 functions from game/ui/g_loadsave.cpp)
// ============================================================================

#[derive(Debug)]
enum StreamBackend {
    File(File),
    Memory(Cursor<Vec<u8>>),
}

impl StreamBackend {
    fn read_fully(&mut self, buf: &mut [u8]) -> usize {
        let mut total = 0;
        while total < buf.len() {
            let res = match self {
                Self::File(file) => file.read(&mut buf[total..]),
                Self::Memory(cursor) => cursor.read(&mut buf[total..]),
            };
            match res {
                Ok(0) | Err(_) => break,
                Ok(n) => total += n,
            }
        }
        total
    }

    fn write_fully(&mut self, buf: &[u8]) -> usize {
        let mut total = 0;
        while total < buf.len() {
            let res = match self {
                Self::File(file) => file.write(&buf[total..]),
                Self::Memory(cursor) => cursor.write(&buf[total..]),
            };
            match res {
                Ok(0) | Err(_) => break,
                Ok(n) => total += n,
            }
        }
        total
    }

    fn remaining_bytes(&mut self) -> usize {
        match self {
            Self::File(file) => {
                let pos = file.stream_position().unwrap_or(0);
                let len = file.metadata().map(|m| m.len()).unwrap_or(0);
                usize::try_from(len.saturating_sub(pos)).unwrap_or(usize::MAX)
            }
            Self::Memory(cursor) => {
                let pos = usize::try_from(cursor.position()).unwrap_or(usize::MAX);
                cursor.get_ref().len().saturating_sub(pos)
            }
        }
    }

    fn flush(&mut self) {
        let _ = match self {
            Self::File(file) => file.flush(),
            Self::Memory(cursor) => cursor.flush(),
        };
    }
}

/// Encrypted savegame/profile file stream (`G_Stream`, `game/ui/g_loadsave.cpp`).
#[derive(Debug)]
pub struct SaveStream {
    pub crypt_enabled: bool,
    pub unknown_1: bool,
    pub key1: u32,
    pub key2: u32,
    pub magic: u32,
    pub head: StreamHead,
    backend: Option<StreamBackend>,
    pub unknown_2c: bool,
    pub unknown_2d: bool,
    pub size: u32,
    pub pos: u32,
    buffer: Option<Vec<u8>>,
}

impl Default for SaveStream {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SaveStream {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

impl SaveStream {
    // ------------------------------------------------------------------------
    // 13. G_Stream::G_Stream (Game.exe 0x0060b050 / RVA 0x20b050)
    // ------------------------------------------------------------------------
    pub fn new() -> Self {
        Self {
            crypt_enabled: false,
            unknown_1: false,
            key1: STREAM_KEY1,
            key2: STREAM_KEY2,
            magic: 0,
            head: [0; STREAM_HEAD_WORDS],
            backend: None,
            unknown_2c: false,
            unknown_2d: false,
            size: 0,
            pos: 0,
            buffer: None,
        }
    }

    // ------------------------------------------------------------------------
    // 14. G_Stream::~G_Stream (Game.exe 0x0060b080 / RVA 0x20b080)
    // ------------------------------------------------------------------------
    pub fn destroy(&mut self) -> bool {
        self.close()
    }

    // ------------------------------------------------------------------------
    // 15. G_Stream::SetParams (Game.exe 0x0060b090 / RVA 0x20b090)
    // ------------------------------------------------------------------------
    pub fn set_params(&mut self, magic: u32, crypt: bool, unknown: bool) {
        self.magic = magic;
        self.crypt_enabled = crypt;
        self.unknown_1 = unknown;
    }

    /// Opens an in-memory buffer for reading using the same header/key reset
    /// behavior as `open_read`.
    pub fn open_read_memory(&mut self, data: Vec<u8>) -> bool {
        self.key1 = STREAM_KEY1;
        self.key2 = STREAM_KEY2;
        self.backend = None;
        let mut backend = StreamBackend::Memory(Cursor::new(data));
        let mut raw_head = [0u8; STREAM_HEAD_BYTES];
        let _ = backend.read_fully(&mut raw_head);
        for (i, slot) in self.head.iter_mut().enumerate() {
            let off = i * 4;
            *slot = u32::from_le_bytes([
                raw_head[off],
                raw_head[off + 1],
                raw_head[off + 2],
                raw_head[off + 3],
            ]);
        }
        self.backend = Some(backend);
        true
    }

    /// Opens an in-memory buffer for writing using the same header/key reset
    /// behavior as `open_write`.
    pub fn open_write_memory(&mut self) -> bool {
        self.key1 = STREAM_KEY1;
        self.key2 = STREAM_KEY2;
        self.head = [0; STREAM_HEAD_WORDS];
        self.head[0] = self.magic;
        self.head[2] = 1;
        self.backend = None;
        let mut backend = StreamBackend::Memory(Cursor::new(Vec::new()));
        let mut raw_head = [0u8; STREAM_HEAD_BYTES];
        for (i, &word) in self.head.iter().enumerate() {
            raw_head[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
        }
        let _ = backend.write_fully(&raw_head);
        self.backend = Some(backend);
        true
    }

    /// Extracts the underlying byte buffer if opened in memory mode.
    pub fn take_memory_bytes(&mut self) -> Option<Vec<u8>> {
        match self.backend.take() {
            Some(StreamBackend::Memory(cursor)) => Some(cursor.into_inner()),
            other => {
                self.backend = other;
                None
            }
        }
    }

    // ------------------------------------------------------------------------
    // 16. G_Stream::OpenRead (Game.exe 0x0060b0b0 / RVA 0x20b0b0)
    // ------------------------------------------------------------------------
    pub fn open_read<P: AsRef<Path>>(&mut self, path: P) -> bool {
        self.key1 = STREAM_KEY1;
        self.key2 = STREAM_KEY2;
        self.backend = None;
        let Ok(file) = File::open(path) else {
            return false;
        };
        let mut backend = StreamBackend::File(file);
        let mut raw_head = [0u8; STREAM_HEAD_BYTES];
        let _ = backend.read_fully(&mut raw_head);
        for (i, slot) in self.head.iter_mut().enumerate() {
            let off = i * 4;
            *slot = u32::from_le_bytes([
                raw_head[off],
                raw_head[off + 1],
                raw_head[off + 2],
                raw_head[off + 3],
            ]);
        }
        self.backend = Some(backend);
        true
    }

    // ------------------------------------------------------------------------
    // 17. G_Stream::OpenWrite (Game.exe 0x0060b100 / RVA 0x20b100)
    // ------------------------------------------------------------------------
    pub fn open_write<P: AsRef<Path>>(&mut self, path: P) -> bool {
        self.key1 = STREAM_KEY1;
        self.key2 = STREAM_KEY2;
        self.head = [0; STREAM_HEAD_WORDS];
        self.head[0] = self.magic;
        self.head[2] = 1;
        self.backend = None;
        let Ok(file) = File::create(path) else {
            return false;
        };
        let mut backend = StreamBackend::File(file);
        let mut raw_head = [0u8; STREAM_HEAD_BYTES];
        for (i, &word) in self.head.iter().enumerate() {
            raw_head[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
        }
        let _ = backend.write_fully(&raw_head);
        self.backend = Some(backend);
        true
    }

    // ------------------------------------------------------------------------
    // 18. G_Stream::Close (Game.exe 0x0060b170 / RVA 0x20b170)
    // ------------------------------------------------------------------------
    pub fn close(&mut self) -> bool {
        if let Some(mut backend) = self.backend.take() {
            backend.flush();
        }
        self.unknown_2d || self.unknown_2c
    }

    pub fn is_open(&self) -> bool {
        self.backend.is_some()
    }

    // ------------------------------------------------------------------------
    // 19. G_Stream::WantWrite (Game.exe 0x0060b1a0 / RVA 0x20b1a0)
    // ------------------------------------------------------------------------
    pub fn want_write(&mut self, size: u32) -> Option<&mut [u8]> {
        let len = size as usize;
        if len == 0 || len > MAX_STREAM_ALLOC {
            return None;
        }
        let buf = vec![0u8; len];
        self.buffer = Some(buf);
        self.size = size;
        self.buffer.as_deref_mut()
    }

    // ------------------------------------------------------------------------
    // 20. G_Stream::Write (Game.exe 0x0060b1d0 / RVA 0x20b1d0)
    // ------------------------------------------------------------------------
    pub fn write(&mut self) {
        if let Some(mut buf) = self.buffer.take() {
            let len = (self.size as usize).min(buf.len());
            if self.crypt_enabled {
                self.crypt(&mut buf[..len]);
            }
            if let Some(backend) = self.backend.as_mut() {
                let _ = backend.write_fully(&buf[..len]);
            }
            self.size = 0;
        }
    }

    // ------------------------------------------------------------------------
    // 21. G_Stream::Read (Game.exe 0x0060b210 / RVA 0x20b210)
    // ------------------------------------------------------------------------
    pub fn read(&mut self, size: u32) -> Option<Vec<u8>> {
        let req_len = size as usize;
        if req_len == 0 || req_len > MAX_STREAM_ALLOC {
            return None;
        }
        let backend = self.backend.as_mut()?;
        let remaining = backend.remaining_bytes();
        let alloc_len = req_len.min(remaining).min(MAX_STREAM_ALLOC);
        let mut buf = vec![0u8; alloc_len];
        let actual = backend.read_fully(&mut buf);
        buf.truncate(actual);
        if self.crypt_enabled {
            self.decrypt(&mut buf);
        }
        Some(buf)
    }

    // ------------------------------------------------------------------------
    // 22. G_Stream::Crypt (Game.exe 0x0060b260 / RVA 0x20b260)
    // ------------------------------------------------------------------------
    pub fn crypt(&mut self, data: &mut [u8]) {
        let count = data.len() / 4;
        for i in 0..count {
            let off = i * 4;
            let plain =
                u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
            self.key2 = self.key2.wrapping_add(plain);
            let cipher = plain ^ self.key1;
            self.key1 = self.key1.wrapping_add(self.key2);
            data[off..off + 4].copy_from_slice(&cipher.to_le_bytes());
        }
    }

    // ------------------------------------------------------------------------
    // 23. G_Stream::Decrypt (Game.exe 0x0060b2b0 / RVA 0x20b2b0)
    // ------------------------------------------------------------------------
    pub fn decrypt(&mut self, data: &mut [u8]) {
        let count = data.len() / 4;
        for i in 0..count {
            let off = i * 4;
            let cipher =
                u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
            let plain = cipher ^ self.key1;
            self.key2 = self.key2.wrapping_add(plain);
            self.key1 = self.key1.wrapping_add(self.key2);
            data[off..off + 4].copy_from_slice(&plain.to_le_bytes());
        }
    }

    // ------------------------------------------------------------------------
    // 24. G_Stream::WriteAdr (Game.exe 0x0060b2f0 / RVA 0x20b2f0)
    // ------------------------------------------------------------------------
    pub fn write_adr(&mut self, data: &[u8]) -> usize {
        if data.is_empty() || data.len() > MAX_STREAM_ALLOC {
            return 0;
        }
        if !self.crypt_enabled {
            return match self.backend.as_mut() {
                Some(backend) => backend.write_fully(data),
                None => 0,
            };
        }
        if self.backend.is_none() {
            return 0;
        }
        let mut staged = Vec::with_capacity(data.len());
        staged.extend_from_slice(data);
        self.crypt(&mut staged);
        match self.backend.as_mut() {
            Some(backend) => backend.write_fully(&staged),
            None => 0,
        }
    }

    // ------------------------------------------------------------------------
    // 25. G_Stream::ReadAdr (Game.exe 0x0060b380 / RVA 0x20b380)
    // ------------------------------------------------------------------------
    pub fn read_adr(&mut self, out: &mut [u8]) -> usize {
        if out.is_empty() || out.len() > MAX_STREAM_ALLOC {
            return 0;
        }
        let Some(backend) = self.backend.as_mut() else {
            return 0;
        };
        if !self.crypt_enabled {
            return backend.read_fully(out);
        }
        let read_count = backend.read_fully(out);
        if read_count < out.len() {
            out[read_count..].fill(0);
        }
        self.decrypt(out);
        read_count
    }
}

// ============================================================================
// Part 3: C_circuit (11 functions from game/ui/racing.cpp)
// ============================================================================

/// Connection between two pathweb nodes (`C_web_connection`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WebConnection {
    pub node: u16,
    pub flags: u16,
    pub distance: f32,
}

/// Node in a mission pathweb (`C_web_node`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WebNode {
    pub pos: Vec3,
    pub flags: u16,
    pub id: u16,
    pub conns: Vec<WebConnection>,
}

impl WebNode {
    pub fn new(id: u16, pos: Vec3, flags: u16) -> Self {
        Self {
            pos: pos.sanitized(),
            flags,
            id,
            conns: Vec::new(),
        }
    }

    pub fn num_conns(&self) -> usize {
        self.conns.len()
    }

    pub fn get_conn(&self, index: usize) -> Option<&WebConnection> {
        self.conns.get(index)
    }
}

/// Pathweb graph (`C_web_path`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WebPath {
    pub nodes: Vec<WebNode>,
}

impl WebPath {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    pub fn add_node(&mut self, node: WebNode) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(node);
        idx
    }

    pub fn connect(&mut self, from: usize, to: usize, flags: u16) {
        if from >= self.nodes.len() || to >= self.nodes.len() {
            return;
        }
        if let Ok(to_u16) = u16::try_from(to) {
            let dist = self.nodes[to].pos.sub(self.nodes[from].pos).magnitude();
            self.nodes[from].conns.push(WebConnection {
                node: to_u16,
                flags,
                distance: dist,
            });
        }
    }

    pub fn find_node_id(&self, id: u16) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    pub fn get_node(&self, index: usize) -> Option<&WebNode> {
        self.nodes.get(index)
    }
}

/// A gate along a racing circuit (`C_racing_gate`).
#[derive(Debug, Clone, PartialEq)]
pub struct RacingGate {
    pub node_idx: usize,
    pub side_node_idx: Option<usize>,
    pub pos: Vec3,
    pub next: Option<usize>,
    pub prev: Option<usize>,
    pub number: u32,
    pub timed: bool,
    pub pass_time: u32,
    pub distance: f32,
}

/// A trackside racing camera linked to two nearest gates (`S_circuit_race_cam`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CircuitRaceCam {
    pub node_idx: usize,
    pub gate_from: Option<usize>,
    pub gate_to: Option<usize>,
}

/// A saved best lap/race time (`C_best_time`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BestTime {
    pub name: NameBuffer32,
    pub time: u32,
    pub name_index: u32,
}

impl Default for BestTime {
    fn default() -> Self {
        let mut name = [0u8; BEST_TIME_NAME_LEN];
        copy_cstr_bytes(&mut name, DEFAULT_BEST_TIME_DRIVER);
        Self {
            name,
            time: DEFAULT_BEST_TIME_MS,
            name_index: 0,
        }
    }
}

impl BestTime {
    pub fn with_values(driver_name: &str, driver_time: u32, index: u32) -> Self {
        let mut name = [0u8; BEST_TIME_NAME_LEN];
        copy_cstr_bytes(&mut name, driver_name);
        Self {
            name,
            time: driver_time,
            name_index: index,
        }
    }

    pub fn name_str(&self) -> String {
        decode_cstr_lossy(&self.name)
    }
}

/// Which side waypoint vector `C_circuit::LoadPaths` populates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircuitPathSide {
    Left,
    Right,
}

/// Racing circuit definition and scene-derived track data (`C_circuit`, `racing.cpp`).
#[derive(Debug, Clone, PartialEq)]
pub struct Circuit {
    pub name: NameBuffer32,
    pub mission_name: NameBuffer32,
    pub gates: Vec<RacingGate>,
    pub lock_state: i32,
    pub best_times: Vec<BestTime>,
    pub racer_count: i32,
    pub fast_times: CircuitTimeTable,
    pub slow_times: CircuitTimeTable,
    pub left_path: Vec<usize>,
    pub right_path: Vec<usize>,
    pub race_cams: Vec<CircuitRaceCam>,
}

impl Drop for Circuit {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl Circuit {
    // ------------------------------------------------------------------------
    // 26. C_circuit::C_circuit (Game.exe 0x0054d350 / RVA 0x14d350)
    // ------------------------------------------------------------------------
    pub fn new(circuit_name: &str, mission: &str, fast: &[u32], slow: &[u32]) -> Self {
        let mut name = [0u8; CIRCUIT_NAME_LEN];
        let mut mission_name = [0u8; CIRCUIT_NAME_LEN];
        copy_cstr_bytes(&mut name, circuit_name);
        copy_cstr_bytes(&mut mission_name, mission);
        let mut fast_times = [0u32; 8];
        let mut slow_times = [0u32; 8];
        for i in 0..7 {
            if let Some(&v) = fast.get(i) {
                fast_times[i] = v;
            }
            if let Some(&v) = slow.get(i) {
                slow_times[i] = v;
            }
        }
        Self {
            name,
            mission_name,
            gates: Vec::new(),
            lock_state: ER_LOCK_LOCKED,
            best_times: Vec::new(),
            racer_count: 0,
            fast_times,
            slow_times,
            left_path: Vec::new(),
            right_path: Vec::new(),
            race_cams: Vec::new(),
        }
    }

    pub fn name_str(&self) -> String {
        decode_cstr_lossy(&self.name)
    }

    pub fn mission_name_str(&self) -> String {
        decode_cstr_lossy(&self.mission_name)
    }

    // ------------------------------------------------------------------------
    // 27. C_circuit::~C_circuit (Game.exe 0x0054d430 / RVA 0x14d430)
    // ------------------------------------------------------------------------
    pub fn destroy(&mut self) {
        self.gates.clear();
        self.best_times.clear();
    }

    // ------------------------------------------------------------------------
    // 28. C_circuit::LoadGatesFromScene (Game.exe 0x0054d5b0 / RVA 0x14d5b0)
    // ------------------------------------------------------------------------
    pub fn load_gates_from_scene(&mut self, web_path: &WebPath) {
        self.clear_gates();
        let Some(start_idx) = web_path.find_node_id(CIRCUIT_FIRST_GATE_NODE) else {
            return;
        };
        let mut visited = vec![false; web_path.nodes.len()];
        let mut prev_gate: Option<usize> = None;
        let mut prev_node: Option<usize> = None;
        let mut current_opt: Option<usize> = Some(start_idx);

        while let Some(node_idx) = current_opt {
            if node_idx >= web_path.nodes.len() || visited[node_idx] {
                break;
            }
            visited[node_idx] = true;
            let node = &web_path.nodes[node_idx];

            let mut side_node: Option<usize> = None;
            let mut next_node: Option<usize> = None;

            for conn in &node.conns {
                let conn_idx = conn.node as usize;
                if conn_idx >= web_path.nodes.len() || Some(conn_idx) == prev_node {
                    continue;
                }
                let conn_node = &web_path.nodes[conn_idx];
                if conn_node.flags & WEBF_STOP != 0 {
                    let already_present = self.race_cams.iter().any(|c| c.node_idx == conn_idx);
                    if !already_present {
                        self.race_cams.push(CircuitRaceCam {
                            node_idx: conn_idx,
                            gate_from: None,
                            gate_to: None,
                        });
                    }
                } else if conn_node.num_conns() == 1 {
                    side_node = Some(conn_idx);
                } else {
                    next_node = Some(conn_idx);
                }
            }

            let timed = side_node
                .and_then(|s_idx| web_path.nodes[s_idx].get_conn(0))
                .is_some_and(|c| c.flags & WEBF_ONEWAY != 0);

            let pos = match side_node {
                Some(s_idx) => {
                    let delta = web_path.nodes[s_idx].pos.sub(node.pos);
                    node.pos.add(delta.scale(0.5))
                }
                None => node.pos.sanitized(),
            };

            let gate_idx = self.gates.len();
            let gate = RacingGate {
                node_idx,
                side_node_idx: side_node,
                pos,
                next: None,
                prev: prev_gate,
                number: gate_idx as u32,
                timed,
                pass_time: 0,
                distance: 0.0,
            };
            if let Some(p_idx) = prev_gate {
                self.gates[p_idx].next = Some(gate_idx);
            }
            self.gates.push(gate);
            prev_gate = Some(gate_idx);
            prev_node = Some(node_idx);
            current_opt = next_node;
        }

        if let Some(last_idx) = prev_gate {
            self.gates[last_idx].next = Some(0);
            self.gates[0].prev = Some(last_idx);
        }

        let gate_count = self.gates.len();
        for k in 0..gate_count {
            if let Some(next_idx) = self.gates[k].next {
                if next_idx < gate_count {
                    let dist = self.gates[next_idx].pos.sub(self.gates[k].pos).magnitude();
                    self.gates[k].distance = dist;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // 29. C_circuit::GetFirstGate (Game.exe 0x0054d950 / RVA 0x14d950)
    // ------------------------------------------------------------------------
    pub fn get_first_gate(&self) -> Option<&RacingGate> {
        self.gates.first()
    }

    // ------------------------------------------------------------------------
    // 30. C_circuit::ClearGates (Game.exe 0x0054d970 / RVA 0x14d970)
    // ------------------------------------------------------------------------
    pub fn clear_gates(&mut self) {
        self.gates.clear();
    }

    // ------------------------------------------------------------------------
    // 31. C_circuit::ClearPaths (Game.exe 0x0054d9c0 / RVA 0x14d9c0)
    // ------------------------------------------------------------------------
    pub fn clear_paths(&mut self) {
        self.left_path.clear();
        self.right_path.clear();
    }

    // ------------------------------------------------------------------------
    // 32. C_circuit::ClearRaceCams (Game.exe 0x0054da20 / RVA 0x14da20)
    // ------------------------------------------------------------------------
    pub fn clear_race_cams(&mut self) {
        self.race_cams.clear();
    }

    /// Helper that walks a path chain from `node_id` into any target `Vec<usize>`.
    pub fn load_paths_into(node_id: u16, web_path: &WebPath, paths: &mut Vec<usize>) {
        let Some(start_idx) = web_path.find_node_id(node_id) else {
            return;
        };
        let mut visited = vec![false; web_path.nodes.len()];
        let mut prev: Option<usize> = None;
        let mut current_opt: Option<usize> = Some(start_idx);

        while let Some(current) = current_opt {
            if current >= web_path.nodes.len() || visited[current] {
                break;
            }
            visited[current] = true;
            paths.push(current);

            let mut next_node: Option<usize> = None;
            for conn in &web_path.nodes[current].conns {
                let target_idx = conn.node as usize;
                if target_idx < web_path.nodes.len() && Some(target_idx) != prev {
                    prev = Some(current);
                    next_node = Some(target_idx);
                    break;
                }
            }
            current_opt = next_node;
        }
    }

    // ------------------------------------------------------------------------
    // 33. C_circuit::LoadPaths (Game.exe 0x0054da80 / RVA 0x14da80)
    // ------------------------------------------------------------------------
    pub fn load_paths(&mut self, node_id: u16, web_path: &WebPath, side: CircuitPathSide) {
        let target = match side {
            CircuitPathSide::Left => &mut self.left_path,
            CircuitPathSide::Right => &mut self.right_path,
        };
        Self::load_paths_into(node_id, web_path, target);
    }

    // ------------------------------------------------------------------------
    // 34. C_circuit::DetermineRaceCams (Game.exe 0x0054db60 / RVA 0x14db60)
    // ------------------------------------------------------------------------
    pub fn determine_race_cams(&mut self, web_path: &WebPath) {
        for cam in &mut self.race_cams {
            let Some(node) = web_path.get_node(cam.node_idx) else {
                continue;
            };
            if node.num_conns() != 2 {
                continue;
            }
            let first_idx = node.conns[0].node as usize;
            let second_idx = node.conns[1].node as usize;
            let mut gate_a: Option<usize> = None;
            let mut gate_b: Option<usize> = None;
            for (j, gate) in self.gates.iter().enumerate() {
                if gate.node_idx == first_idx {
                    gate_a = Some(j);
                }
                if gate.node_idx == second_idx {
                    gate_b = Some(j);
                }
            }
            if let (Some(mut a), Some(mut b)) = (gate_a, gate_b) {
                if self.gates[a].number > self.gates[b].number {
                    std::mem::swap(&mut a, &mut b);
                }
                cam.gate_from = Some(a);
                cam.gate_to = Some(b);
            }
        }
    }

    // ------------------------------------------------------------------------
    // 35. C_circuit::SaveBestTimes (Game.exe 0x0054dc50 / RVA 0x14dc50)
    // ------------------------------------------------------------------------
    pub fn save_best_times<W: Write>(&self, writer: &mut W) -> bool {
        let Ok(count) = u32::try_from(self.best_times.len()) else {
            return false;
        };
        if writer.write_all(&count.to_le_bytes()).is_err() {
            return false;
        }
        for best_time in &self.best_times {
            if writer.write_all(&best_time.name).is_err() {
                return false;
            }
            if writer
                .write_all(&best_time.name_index.to_le_bytes())
                .is_err()
            {
                return false;
            }
            if writer.write_all(&best_time.time.to_le_bytes()).is_err() {
                return false;
            }
        }
        true
    }

    // ------------------------------------------------------------------------
    // 36. C_circuit::LoadBestTimes (Game.exe 0x0054dce0 / RVA 0x14dce0)
    // ------------------------------------------------------------------------
    pub fn load_best_times<R: Read>(&mut self, reader: &mut R) -> bool {
        let mut count_bytes = [0u8; 4];
        if reader.read_exact(&mut count_bytes).is_err() {
            return false;
        }
        let count = u32::from_le_bytes(count_bytes) as usize;
        if count > MAX_BEST_TIMES_LOAD {
            return false;
        }
        let mut staged = Vec::with_capacity(count.min(64));
        for _ in 0..count {
            let mut name = [0u8; BEST_TIME_NAME_LEN];
            if reader.read_exact(&mut name).is_err() {
                return false;
            }
            let mut idx_bytes = [0u8; 4];
            if reader.read_exact(&mut idx_bytes).is_err() {
                return false;
            }
            let mut time_bytes = [0u8; 4];
            if reader.read_exact(&mut time_bytes).is_err() {
                return false;
            }
            staged.push(BestTime {
                name,
                name_index: u32::from_le_bytes(idx_bytes),
                time: u32::from_le_bytes(time_bytes),
            });
        }
        self.best_times.extend(staged);
        true
    }

    /// Loads best times from a byte slice with explicit remaining-bytes pre-check
    /// before staging.
    pub fn load_best_times_from_slice(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() < 4 {
            return false;
        }
        let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        if count > MAX_BEST_TIMES_LOAD {
            return false;
        }
        let Some(required) = count
            .checked_mul(BEST_TIME_RECORD_BYTES)
            .and_then(|n| n.checked_add(4))
        else {
            return false;
        };
        if bytes.len() < required {
            return false;
        }
        let mut cursor = Cursor::new(bytes);
        self.load_best_times(&mut cursor)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_near(a: f32, b: f32, eps: f32) {
        assert!(
            (a - b).abs() <= eps,
            "expected {a} to be within {eps} of {b}"
        );
    }

    // ------------------------------------------------------------------------
    // GM_Menu Tests
    // ------------------------------------------------------------------------

    #[test]
    fn menu_load_and_unload_resources() {
        let mut res = MenuResources::default();
        Menu::load_resources(&mut res);

        assert_eq!(res.texture_menu_top.as_ref().unwrap().name, MENU_TEX_TOP);
        assert_eq!(res.texture_menu_top.as_ref().unwrap().flags, ITC_ALPHA);
        assert_eq!(
            res.texture_menu_bottom.as_ref().unwrap().name,
            MENU_TEX_BOTTOM
        );
        assert_eq!(res.texture_sponka.as_ref().unwrap().name, MENU_TEX_SPONKA);
        assert_eq!(
            res.texture_progress.as_ref().unwrap().name,
            MENU_TEX_PROGRESS
        );
        let open = res.menu_sound_open.as_ref().unwrap();
        assert_eq!(open.path, MENU_SOUND_OPEN);
        assert_eq!(open.sound_type, I3DSOUND_AMBIENT);
        assert_near(open.out_vol, 1.0, 1e-6);
        assert_near(open.volume, 1.0, 1e-6);
        assert!(open.updated);
        assert!(!open.is_on);
        assert_eq!(
            res.menu_sound_close.as_ref().unwrap().path,
            MENU_SOUND_CLOSE
        );
        assert_eq!(
            res.menu_sound_change.as_ref().unwrap().path,
            MENU_SOUND_CHANGE
        );

        // Calling LoadResources again is idempotent.
        res.menu_sound_open.as_mut().unwrap().volume = 0.5;
        Menu::load_resources(&mut res);
        assert_near(res.menu_sound_open.as_ref().unwrap().volume, 0.5, 1e-6);

        Menu::unload_resources(&mut res);
        assert!(res.texture_menu_top.is_none());
        assert!(res.texture_menu_bottom.is_none());
        assert!(res.texture_sponka.is_none());
        assert!(res.texture_progress.is_none());
        assert!(res.menu_sound_open.is_none());
        assert!(res.menu_sound_close.is_none());
        assert!(res.menu_sound_change.is_none());
        assert_eq!(res.released_log.len(), 7);
    }

    #[test]
    fn menu_delete_component_recursively_detaches_children() {
        let mut menu = Menu::new(1);
        let root = menu.add_component(
            MenuComponent::new(1, COMP_TYPE_WINDOW, COMPF_VISIBLE, 400.0, 300.0),
            None,
        );
        let panel = menu.add_component(
            MenuComponent::new(10, COMP_TYPE_BASE, COMPF_VISIBLE, 200.0, 100.0),
            Some(root),
        );
        let _child_a = menu.add_component(
            MenuComponent::new(11, COMP_TYPE_BASE, COMPF_VISIBLE, 50.0, 20.0),
            Some(panel),
        );
        let _child_b = menu.add_component(
            MenuComponent::new(12, COMP_TYPE_BASE, COMPF_VISIBLE, 50.0, 20.0),
            Some(panel),
        );
        let sibling = menu.add_component(
            MenuComponent::new(20, COMP_TYPE_BASE, COMPF_VISIBLE, 50.0, 20.0),
            Some(root),
        );

        menu.delete_component(10);
        assert!(menu.find_component_by_id(10).is_none());
        assert!(menu.find_component_by_id(11).is_none());
        assert!(menu.find_component_by_id(12).is_none());
        assert_eq!(menu.find_component_by_id(1), Some(root));
        assert_eq!(menu.find_component_by_id(20), Some(sibling));
        assert_eq!(menu.component(root).unwrap().children, vec![sibling]);

        // Deleting a missing ID is a no-op.
        menu.delete_component(999);
        assert_eq!(menu.components.len(), 2);
    }

    #[test]
    fn menu_draw_parent_blink_and_cursor() {
        let mut parent = Menu::new(1);
        let mut p_root = MenuComponent::new(
            1,
            COMP_TYPE_WINDOW,
            COMPF_VISIBLE | COMPF_ENABLED,
            200.0,
            100.0,
        );
        p_root.rel_x = 10.0;
        p_root.rel_y = 20.0;
        parent.add_component(p_root, None);

        let mut child = Menu::new(2);
        child.parent = Some(Box::new(parent));
        let mut c_root = MenuComponent::new(
            100,
            COMP_TYPE_WINDOW,
            COMPF_VISIBLE | COMPF_ENABLED,
            300.0,
            150.0,
        );
        c_root.rel_x = 50.0;
        c_root.rel_y = 60.0;
        let c_root_h = child.add_component(c_root, None);
        let mut btn = MenuComponent::new(
            101,
            COMP_TYPE_BASE,
            COMPF_VISIBLE | COMPF_ENABLED,
            80.0,
            20.0,
        );
        btn.rel_x = 5.0;
        btn.rel_y = 10.0;
        child.add_component(btn, Some(c_root_h));

        let mut ctx = MenuDrawContext {
            screen_sx: 800,
            screen_sy: 600,
            menu_screen_scale: Vec2::new(1.0, 1.0),
            blink_time: 750,
            active_menu_id: Some(2),
            cursor_x: 120,
            cursor_y: 240,
            zbuffer_enabled: true,
            commands: Vec::new(),
        };

        child.draw(MENUDRAW_ALL, &mut ctx);
        assert!(ctx.zbuffer_enabled);

        let draws: Vec<_> = ctx
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                MenuDrawCommand::DrawComponent {
                    menu_id,
                    component_id,
                    x,
                    y,
                    draw_flags,
                    ..
                } => Some((*menu_id, *component_id, *x, *y, *draw_flags)),
                _ => None,
            })
            .collect();
        assert_eq!(draws.len(), 3);
        // Parent drawn first without MENUDRAW_ACTIVE_MENU and without MENUDRAW_CURSOR (blink > 700).
        assert_eq!(draws[0].0, 1);
        assert_eq!(draws[0].1, 1);
        assert_eq!(draws[0].4 & MENUDRAW_ACTIVE_MENU, 0);
        assert_eq!(draws[0].4 & MENUDRAW_CURSOR, 0);
        // Child window and its child button (placed below WINDOW_TITLE_HEIGHT = 40).
        assert_eq!(draws[1].0, 2);
        assert_eq!(draws[1].1, 100);
        assert_ne!(draws[1].4 & MENUDRAW_ACTIVE_MENU, 0);
        assert_eq!(draws[1].4 & MENUDRAW_CURSOR, 0);
        assert_eq!(draws[2].1, 101);
        assert_near(draws[2].2, 55.0, 1e-5);
        assert_near(draws[2].3, 110.0, 1e-5);

        assert!(ctx
            .commands
            .contains(&MenuDrawCommand::DrawCursor { x: 120.0, y: 240.0 }));
    }

    #[test]
    fn menu_util_center_v_and_flag_accessors() {
        let mut menu = Menu::new(1);
        let root_h = menu.add_component(
            MenuComponent::new(
                1,
                COMP_TYPE_WINDOW,
                COMPF_VISIBLE | COMPF_ENABLED,
                400.0,
                200.0,
            ),
            None,
        );
        let child_h = menu.add_component(
            MenuComponent::new(2, COMP_TYPE_BASE, COMPF_VISIBLE, 100.0, 40.0),
            Some(root_h),
        );

        menu.util_center_v(1, 600);
        assert_near(menu.component(root_h).unwrap().rel_y, 200.0, 1e-5);

        menu.util_center_v(2, 600);
        assert_near(menu.component(child_h).unwrap().rel_y, 80.0, 1e-5);

        // GetDisabled returns true when COMPF_ENABLED is set, false otherwise.
        assert!(menu.get_disabled(1));
        assert!(!menu.get_disabled(2));
        assert!(!menu.get_disabled(999));

        menu.set_alternate_style(2, true);
        assert_ne!(
            menu.component(child_h).unwrap().flags & COMPF_ALTERNATE_STYLE,
            0
        );
        menu.set_alternate_style(2, false);
        assert_eq!(
            menu.component(child_h).unwrap().flags & COMPF_ALTERNATE_STYLE,
            0
        );

        menu.set_alternate_color(2, true);
        assert_ne!(
            menu.component(child_h).unwrap().flags & COMPF_ALTERNATE_COLOR,
            0
        );
        menu.set_alternate_color(2, false);
        assert_eq!(
            menu.component(child_h).unwrap().flags & COMPF_ALTERNATE_COLOR,
            0
        );
    }

    #[test]
    fn menu_activate_by_id_or_prev_behavior() {
        let mut menu = Menu::new(1);
        let act_flags = COMPF_ENABLED | COMPF_VISIBLE | COMPF_ACTIVATABLE;
        let h1 = menu.add_component(
            MenuComponent::new(10, COMP_TYPE_BASE, act_flags, 50.0, 20.0),
            None,
        );
        let h2 = menu.add_component(
            MenuComponent::new(20, COMP_TYPE_BASE, COMPF_VISIBLE, 50.0, 20.0),
            None,
        );
        let h3 = menu.add_component(
            MenuComponent::new(30, COMP_TYPE_BASE, act_flags, 50.0, 20.0),
            None,
        );

        // Direct activation of activatable component 30.
        menu.activate_by_id_or_prev(30);
        assert_eq!(menu.active, Some(h3));
        assert_ne!(menu.component(h3).unwrap().flags & COMPF_ACTIVE, 0);

        // Non-activatable component 20 falls back to highest activatable below 20 -> 10.
        menu.activate_by_id_or_prev(20);
        assert_eq!(menu.active, Some(h1));
        assert_eq!(menu.component(h3).unwrap().flags & COMPF_ACTIVE, 0);
        assert_ne!(menu.component(h1).unwrap().flags & COMPF_ACTIVE, 0);
        assert_eq!(menu.component(h2).unwrap().flags & COMPF_ACTIVE, 0);

        // Below lowest (5) wraps around to highest activatable -> 30.
        menu.activate_by_id_or_prev(5);
        assert_eq!(menu.active, Some(h3));
        assert_ne!(menu.component(h3).unwrap().flags & COMPF_ACTIVE, 0);
    }

    #[test]
    fn menu_pridej_component_and_pridej_component_pod() {
        let mut menu = Menu::new(1);
        let win_h = menu.add_component(
            MenuComponent::new(
                1,
                COMP_TYPE_WINDOW,
                COMPF_VISIBLE | COMPF_ENABLED,
                300.0,
                100.0,
            ),
            None,
        );
        let mut item = MenuComponent::new(
            10,
            COMP_TYPE_BASE,
            COMPF_VISIBLE | COMPF_ENABLED | COMPF_ACTIVE,
            200.0,
            25.0,
        );
        item.rel_y = 15.0;
        let item_h = menu.add_component(item, Some(win_h));

        let mut footer1 = MenuComponent::new(50, COMP_TYPE_BASE, COMPF_VISIBLE, 100.0, 20.0);
        footer1.rel_y = 70.0;
        let f1_h = menu.add_component(footer1, Some(win_h));

        let mut footer2 = MenuComponent::new(51, COMP_TYPE_BASE, COMPF_VISIBLE, 100.0, 20.0);
        footer2.rel_y = 95.0;
        let f2_h = menu.add_component(footer2, Some(win_h));

        let targets = ComponentShiftTargets {
            grow_id: 1,
            move_id1: 50,
            move_id2: 51,
            move_id3: 999,
        };
        let next_y = menu.pridej_component(40.0, 10, 11, targets);
        assert_near(next_y, 65.0, 1e-5);
        let dup1 = menu.component_by_id(11).unwrap();
        assert_near(dup1.rel_y, 40.0, 1e-5);
        assert_eq!(dup1.flags & COMPF_ACTIVE, 0);
        assert_near(menu.component(win_h).unwrap().sy, 125.0, 1e-5);
        assert_near(menu.component(f1_h).unwrap().rel_y, 95.0, 1e-5);
        assert_near(menu.component(f2_h).unwrap().rel_y, 120.0, 1e-5);

        // PridejComponentPod places copy directly below source (15 + 25 = 40).
        menu.pridej_component_pod(10, 12, targets);
        let dup2 = menu.component_by_id(12).unwrap();
        assert_near(dup2.rel_y, 40.0, 1e-5);
        assert_near(menu.component(win_h).unwrap().sy, 150.0, 1e-5);
        assert_near(menu.component(f1_h).unwrap().rel_y, 120.0, 1e-5);
        assert_eq!(menu.component(win_h).unwrap().children[0], item_h);

        // Missing source returns y unchanged.
        assert_near(menu.pridej_component(77.0, 404, 405, targets), 77.0, 1e-5);
    }

    #[test]
    fn menu_tick_camera_advances_and_handles_large_time() {
        let mut cam = MenuCameraState {
            last_kamera_target_id: 990103,
            tc_frame: Some(MenuCameraFrame {
                pos: Vec3::new(0.0, 0.0, 0.0),
                dir: Vec3::new(0.0, 0.0, 1.0),
                roll: 0.0,
                update_count: 0,
            }),
            tc_act_camera: Vec3::new(0.0, 0.0, 0.0),
            tc_act_target: Vec3::new(0.0, 0.0, 1.0),
            tc_dest_camera: Vec3::new(10.0, 0.0, 0.0),
            tc_dest_target: Vec3::new(10.0, 0.0, 1.0),
            tc_speed_camera: Vec3::zero(),
            tc_speed_target: Vec3::zero(),
            circle_pos: Vec3::zero(),
            circle_time: 0.0,
            circle_scale: 0.0,
        };

        Menu::tick_camera(&mut cam, 1000);
        assert_near(cam.circle_scale, 0.1, 1e-5);
        assert_near(cam.circle_time, 0.2, 1e-5);
        assert_near(cam.tc_speed_camera.x, 0.2, 1e-5);
        assert_eq!(cam.tc_frame.as_ref().unwrap().update_count, 1);

        // Second tick moves camera along speed.
        Menu::tick_camera(&mut cam, 1000);
        assert!(cam.tc_act_camera.x > 0.0);
        assert_eq!(cam.tc_frame.as_ref().unwrap().update_count, 2);

        // Large time wraps circle_time without hanging and clamps circle_scale to 1.0.
        Menu::tick_camera(&mut cam, 1_000_000);
        assert_near(cam.circle_scale, 1.0, 1e-5);
        assert!(cam.circle_time >= 0.0 && cam.circle_time <= TAU);

        // NaN inputs are sanitized cleanly.
        cam.circle_time = f32::NAN;
        cam.circle_scale = f32::INFINITY;
        Menu::tick_camera(&mut cam, 500);
        assert!(cam.circle_time.is_finite());
        assert!(cam.circle_scale.is_finite());
    }

    // ------------------------------------------------------------------------
    // G_Stream Tests
    // ------------------------------------------------------------------------

    #[test]
    fn stream_crypt_decrypt_roundtrip_and_key_progression() {
        let original = [
            0x11u8, 0x22, 0x33, 0x44, 0xaa, 0xbb, 0xcc, 0xdd, 0x01, 0x02, 0x03, 0x04, 0x77, 0x88,
        ];
        let mut buf = original;

        let mut enc = SaveStream::new();
        enc.crypt(&mut buf);
        // First 12 bytes (3 dwords) encrypted, trailing 2 bytes untouched.
        assert_ne!(&buf[..12], &original[..12]);
        assert_eq!(&buf[12..], &original[12..]);

        // Verify exact first-dword math against G_Stream::Crypt.
        let p0 = u32::from_le_bytes([0x11, 0x22, 0x33, 0x44]);
        let expected_c0 = p0 ^ STREAM_KEY1;
        assert_eq!(&buf[..4], &expected_c0.to_le_bytes());

        let mut dec = SaveStream::new();
        dec.decrypt(&mut buf);
        assert_eq!(buf, original);
        assert_eq!(dec.key1, enc.key1);
        assert_eq!(dec.key2, enc.key2);
    }

    #[test]
    fn stream_memory_open_write_read_want_write_and_adr() {
        let mut writer = SaveStream::new();
        writer.set_params(PROFILE_MAGIC, true, false);
        assert!(writer.open_write_memory());
        assert_eq!(writer.head[0], PROFILE_MAGIC);
        assert_eq!(writer.head[2], 1);

        let payload_a = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let buf = writer.want_write(8).unwrap();
        buf.copy_from_slice(&payload_a);
        writer.write();
        assert_eq!(writer.size, 0);

        let payload_b = [0xdeu8, 0xad, 0xbe, 0xef, 0xca, 0xfe, 0xba, 0xbe];
        assert_eq!(writer.write_adr(&payload_b), 8);

        let raw = writer.take_memory_bytes().unwrap();
        assert_eq!(raw.len(), STREAM_HEAD_BYTES + 16);
        assert!(!writer.close());

        let mut reader = SaveStream::new();
        reader.set_params(PROFILE_MAGIC, true, false);
        assert!(reader.open_read_memory(raw));
        assert_eq!(reader.head[0], PROFILE_MAGIC);
        assert_eq!(reader.head[2], 1);

        let got_a = reader.read(8).unwrap();
        assert_eq!(got_a, payload_a);

        let mut got_b = [0u8; 8];
        assert_eq!(reader.read_adr(&mut got_b), 8);
        assert_eq!(got_b, payload_b);
        assert!(!reader.destroy());
        assert!(!reader.is_open());
    }

    #[test]
    fn stream_file_roundtrip_and_guards() {
        let temp_path = std::env::temp_dir().join("lhr_menu_stream_circuit_test.sav");
        {
            let mut s = SaveStream::new();
            s.set_params(SAVEGAME_MAGIC, true, true);
            assert!(s.open_write(&temp_path));
            assert_eq!(s.write_adr(b"LostHeaven1930!!"), 16);
            assert!(!s.close());
        }
        {
            let mut s = SaveStream::new();
            s.set_params(SAVEGAME_MAGIC, true, false);
            assert!(s.open_read(&temp_path));
            assert_eq!(s.head[0], SAVEGAME_MAGIC);
            let mut out = [0u8; 16];
            assert_eq!(s.read_adr(&mut out), 16);
            assert_eq!(&out, b"LostHeaven1930!!");
            // Defensive bounds: zero or > MAX_STREAM_ALLOC rejected safely.
            assert!(s.want_write(0).is_none());
            assert!(s.want_write((MAX_STREAM_ALLOC as u32) + 1).is_none());
            assert!(s.read(0).is_none());
            assert!(s.read((MAX_STREAM_ALLOC as u32) + 1).is_none());
            s.unknown_2c = true;
            assert!(s.close());
        }
        let _ = std::fs::remove_file(&temp_path);
    }

    // ------------------------------------------------------------------------
    // C_circuit Tests
    // ------------------------------------------------------------------------

    #[test]
    fn circuit_ctor_and_destroy() {
        let fast = [100, 110, 120, 130, 140, 150, 160];
        let slow = [200, 210, 220, 230, 240, 250, 260];
        let mut c = Circuit::new("Autodrom", "mise06", &fast, &slow);
        assert_eq!(c.lock_state, ER_LOCK_LOCKED);
        assert_eq!(c.name_str(), "Autodrom");
        assert_eq!(c.mission_name_str(), "mise06");
        assert_eq!(&c.fast_times[..7], &fast);
        assert_eq!(c.fast_times[7], 0);
        assert_eq!(&c.slow_times[..7], &slow);
        assert_eq!(c.slow_times[7], 0);
        assert!(c.get_first_gate().is_none());

        c.best_times.push(BestTime::default());
        c.destroy();
        assert!(c.gates.is_empty());
        assert!(c.best_times.is_empty());
    }

    #[test]
    fn circuit_load_gates_race_cams_and_paths() {
        let mut web = WebPath::new();
        // Gate 0 node (id 0x27c) at (0,0,0) with side0 at (0,0,10) (timed).
        let g0 = web.add_node(WebNode::new(
            CIRCUIT_FIRST_GATE_NODE,
            Vec3::new(0.0, 0.0, 0.0),
            0,
        ));
        let s0 = web.add_node(WebNode::new(100, Vec3::new(0.0, 0.0, 10.0), 0));
        // Gate 1 node at (10,0,0) with side1 at (10,0,10) (not timed).
        let g1 = web.add_node(WebNode::new(101, Vec3::new(10.0, 0.0, 0.0), 0));
        let s1 = web.add_node(WebNode::new(102, Vec3::new(10.0, 0.0, 10.0), 0));
        // Gate 2 node at (10,0,20) with side2 at (20,0,20) (not timed).
        let g2 = web.add_node(WebNode::new(103, Vec3::new(10.0, 0.0, 20.0), 0));
        let s2 = web.add_node(WebNode::new(104, Vec3::new(20.0, 0.0, 20.0), 0));
        // Race cam node with WEBF_STOP connected to g2 and g0 (reverse order to test swap).
        let cam = web.add_node(WebNode::new(200, Vec3::new(5.0, 5.0, 5.0), WEBF_STOP));

        web.connect(g0, s0, 0);
        web.connect(s0, g0, WEBF_ONEWAY);
        web.connect(g0, g1, 0);
        web.connect(g0, cam, 0);

        web.connect(g1, g0, 0);
        web.connect(g1, s1, 0);
        web.connect(s1, g1, 0);
        web.connect(g1, g2, 0);

        web.connect(g2, g1, 0);
        web.connect(g2, s2, 0);
        web.connect(s2, g2, 0);
        web.connect(g2, cam, 0);

        // Cam connects to g2 first, then g0 -> determine_race_cams must sort gate_from < gate_to.
        web.connect(cam, g2, 0);
        web.connect(cam, g0, 0);

        // Left path chain starting at node id 2, right path starting at node id 3.
        let lp0 = web.add_node(WebNode::new(
            CIRCUIT_PATH_A_NODE,
            Vec3::new(0.0, 0.0, 0.0),
            0,
        ));
        let lp1 = web.add_node(WebNode::new(301, Vec3::new(5.0, 0.0, 0.0), 0));
        let lp2 = web.add_node(WebNode::new(302, Vec3::new(10.0, 0.0, 0.0), 0));
        web.connect(lp0, lp1, 0);
        web.connect(lp1, lp0, 0);
        web.connect(lp1, lp2, 0);
        web.connect(lp2, lp1, 0);

        let rp0 = web.add_node(WebNode::new(
            CIRCUIT_PATH_B_NODE,
            Vec3::new(0.0, 0.0, 8.0),
            0,
        ));
        let rp1 = web.add_node(WebNode::new(401, Vec3::new(5.0, 0.0, 8.0), 0));
        web.connect(rp0, rp1, 0);
        web.connect(rp1, rp0, 0);

        let mut c = Circuit::new("CircuitA", "mise06", &[], &[]);
        c.load_gates_from_scene(&web);

        assert_eq!(c.gates.len(), 3);
        let first = c.get_first_gate().unwrap();
        assert_eq!(first.number, 0);
        assert!(first.timed);
        assert_near(first.pos.x, 0.0, 1e-5);
        assert_near(first.pos.z, 5.0, 1e-5);
        assert_eq!(first.next, Some(1));
        assert_eq!(first.prev, Some(2));
        // Gate 1 pos = (10, 0, 5), so distance from gate 0 to gate 1 = 10.0.
        assert_near(first.distance, 10.0, 1e-5);
        assert!(!c.gates[1].timed);
        assert_eq!(c.gates[2].next, Some(0));

        // Race cam deduplicated even though both g0 and g2 connect to it.
        assert_eq!(c.race_cams.len(), 1);
        assert_eq!(c.race_cams[0].node_idx, cam);
        c.determine_race_cams(&web);
        assert_eq!(c.race_cams[0].gate_from, Some(0));
        assert_eq!(c.race_cams[0].gate_to, Some(2));

        // Load left and right paths.
        c.load_paths(CIRCUIT_PATH_A_NODE, &web, CircuitPathSide::Left);
        c.load_paths(CIRCUIT_PATH_B_NODE, &web, CircuitPathSide::Right);
        assert_eq!(c.left_path, vec![lp0, lp1, lp2]);
        assert_eq!(c.right_path, vec![rp0, rp1]);

        c.clear_paths();
        assert!(c.left_path.is_empty());
        assert!(c.right_path.is_empty());

        c.clear_race_cams();
        assert!(c.race_cams.is_empty());

        c.clear_gates();
        assert!(c.gates.is_empty());
        assert!(c.get_first_gate().is_none());
    }

    #[test]
    fn circuit_save_and_load_best_times_atomic_staging() {
        let mut c = Circuit::new("Test", "mise06", &[], &[]);
        c.best_times.push(BestTime::with_values("Tommy", 62340, 1));
        c.best_times.push(BestTime::with_values("Paulie", 65100, 2));

        let mut encoded = Vec::new();
        assert!(c.save_best_times(&mut encoded));
        // 4-byte count + 2 * (32 name + 4 name_index + 4 time) = 84 bytes.
        assert_eq!(encoded.len(), 4 + 2 * BEST_TIME_RECORD_BYTES);

        // Verify wire order: name_index precedes time.
        let first_idx = u32::from_le_bytes([encoded[36], encoded[37], encoded[38], encoded[39]]);
        let first_time = u32::from_le_bytes([encoded[40], encoded[41], encoded[42], encoded[43]]);
        assert_eq!(first_idx, 1);
        assert_eq!(first_time, 62340);

        let mut loaded = Circuit::new("Test", "mise06", &[], &[]);
        let mut cursor = Cursor::new(&encoded);
        assert!(loaded.load_best_times(&mut cursor));
        assert_eq!(loaded.best_times.len(), 2);
        assert_eq!(loaded.best_times[0].name_str(), "Tommy");
        assert_eq!(loaded.best_times[0].name_index, 1);
        assert_eq!(loaded.best_times[0].time, 62340);
        assert_eq!(loaded.best_times[1].name_str(), "Paulie");
        assert_eq!(loaded.best_times[1].name_index, 2);
        assert_eq!(loaded.best_times[1].time, 65100);

        // Truncated stream must fail atomically without polluting best_times.
        let truncated = &encoded[..50];
        let mut cur_trunc = Cursor::new(truncated);
        assert!(!loaded.load_best_times(&mut cur_trunc));
        assert_eq!(loaded.best_times.len(), 2);

        // Excessive count rejected before allocation.
        let mut huge = Vec::new();
        huge.extend_from_slice(&((MAX_BEST_TIMES_LOAD as u32) + 1).to_le_bytes());
        assert!(!loaded.load_best_times_from_slice(&huge));
        assert_eq!(loaded.best_times.len(), 2);
    }

    #[test]
    fn menu_delete_component_clears_root_active_and_children() {
        let mut menu = Menu::new(1);
        let root = menu.add_component(
            MenuComponent::new(1, COMP_TYPE_WINDOW, COMPF_VISIBLE, 400.0, 300.0),
            None,
        );
        let child = menu.add_component(
            MenuComponent::new(10, COMP_TYPE_BASE, COMPF_VISIBLE, 100.0, 40.0),
            Some(root),
        );
        menu.active = Some(child);

        menu.delete_component(1);
        assert_eq!(menu.root, None);
        assert_eq!(menu.active, None);
        assert!(menu.components.is_empty());
        assert!(menu.nodes[root].children.is_empty());
        assert!(menu.nodes[child].children.is_empty());
    }

    #[test]
    fn menu_draw_context_set_viewport_clamps_negative_sizes() {
        let mut ctx = MenuDrawContext {
            screen_sx: 800,
            screen_sy: 600,
            ..MenuDrawContext::default()
        };
        ctx.set_viewport(10, 20, -50, -10);
        ctx.set_viewport(900, 700, 100, 100);
        assert_eq!(
            ctx.commands,
            vec![
                MenuDrawCommand::SetViewport {
                    x: 10,
                    y: 20,
                    width: 0,
                    height: 0,
                },
                MenuDrawCommand::SetViewport {
                    x: 900,
                    y: 700,
                    width: 0,
                    height: 0,
                },
            ]
        );
    }

    #[test]
    fn circuit_load_gates_from_scene_clears_existing_gates_ring() {
        let mut web = WebPath::default();
        let g0 = web.add_node(WebNode::new(
            CIRCUIT_FIRST_GATE_NODE,
            Vec3::new(0.0, 0.0, 0.0),
            0,
        ));
        let g1 = web.add_node(WebNode::new(100, Vec3::new(10.0, 0.0, 0.0), 0));
        let g2 = web.add_node(WebNode::new(101, Vec3::new(10.0, 0.0, 10.0), 0));
        web.connect(g0, g1, 0);
        web.connect(g1, g0, 0);
        web.connect(g1, g2, 0);
        web.connect(g2, g1, 0);
        web.connect(g2, g0, 0);
        web.connect(g0, g2, 0);

        let mut c = Circuit::new("CircuitB", "mise06", &[], &[]);
        c.load_gates_from_scene(&web);
        // Calling a second time on non-empty gates must reset cleanly without corrupting ring.
        c.load_gates_from_scene(&web);
        assert_eq!(c.gates.len(), 3);
        assert_eq!(c.gates[0].number, 0);
        assert_eq!(c.gates[0].prev, Some(2));
        assert_eq!(c.gates[0].next, Some(1));
        assert_eq!(c.gates[1].number, 1);
        assert_eq!(c.gates[1].prev, Some(0));
        assert_eq!(c.gates[1].next, Some(2));
        assert_eq!(c.gates[2].number, 2);
        assert_eq!(c.gates[2].prev, Some(1));
        assert_eq!(c.gates[2].next, Some(0));
    }
}
