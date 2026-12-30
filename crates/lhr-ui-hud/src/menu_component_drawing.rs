//! Native component ownership and the two component passes of GM_Menu::Draw.
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! constructor RVA 0x1e9be0, SetTextID 0x1ea1c0, CreateCompsByDef 0x1ea370,
//! BaseAfterMove 0x1e9da0, BaseDraw 0x1e9d60, picture SetString 0x1daa70
//! and destructor 0x1daaf0. Retained REA ev_db4a0df9e0a7833c486d1853927be420c359b5a0127ef829e8f70356126bdadd,
//! ev_ede8a90a795a20e5cc343f67e0754368c83e584413a163c350f7167f2648c5a6,
//! ev_74a2e158cdf22cc9ea0a9e6b763cb0738180e8fa2d8690e38b66897d5979e26a;
//! source correspondence mafia-re fe7e7464 game/ui/g_menu.cpp and g_m_comps.h.
//!
//! The explicitly selected Pc24Nearest policy uses separate binary32
//! round-to-nearest-even operations at each multiply/add, without fused
//! operations, clamping or half-pixel adjustment. That policy is conditional:
//! the loading caller's incoming
//! x87 control word and exception behavior are not established here. Nonfinite
//! geometry and overflow are explicit unsupported domains, not default values.
//! This is not the global driver/viewport/cursor/menu-parent Draw lifecycle.

#![forbid(unsafe_code)]

use super::{MenuComponent, MenuStack};
use crate::main_menu;
use crate::menu_draw_resources::MenuComponentResources;
use lhr_assets::MenuDefinition;
use lhr_ls3df::itexture::TextureKey;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

static NEXT_MENU_OWNER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuComponentPrecision {
    Unestablished,
    Pc24Nearest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuComponentCreateContext {
    pub screen_scale: [f32; 2],
    pub left_margin_x: f32,
    pub precision: MenuComponentPrecision,
}

/// Stable only within its originating, non-reused native stack lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuComponentKey {
    owner: u64,
    index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuComponentChild {
    Uncomposed(u32),
    Native(MenuComponentKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuComponentKind {
    WindowClean,
    Rectangle,
    RectangleTexture,
    StaticText,
    ProgressBar,
}

impl MenuComponentKind {
    fn from_file_tag(tag: [u8; 4]) -> Result<Self, String> {
        match &tag {
            b"cniw" => Ok(Self::WindowClean),
            b"tcer" => Ok(Self::Rectangle),
            b"ttcr" => Ok(Self::RectangleTexture),
            b"txts" => Ok(Self::StaticText),
            b"rabp" => Ok(Self::ProgressBar),
            _ => Err(format!(
                "unsupported native menu component file tag {tag:?}"
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuComponentGeometry {
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub relative_position: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuComponentPrimitiveTopology {
    LineStrip,
    TriangleStrip,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuComponentDrawVertex {
    pub position: [f32; 4],
    pub uv: [f32; 2],
    pub argb: u32,
}

pub struct MenuComponentPrimitive<'a> {
    pub component: MenuComponentKey,
    pub component_id: u32,
    pub draw_flags: u32,
    pub topology: MenuComponentPrimitiveTopology,
    pub vertices: &'a [MenuComponentDrawVertex],
    pub texture: Option<&'a TextureKey>,
}

pub struct MenuComponentText<'a> {
    pub component: MenuComponentKey,
    pub component_id: u32,
    pub draw_flags: u32,
    pub bytes: &'a [u8],
    pub rect: [f32; 4],
    pub argb: u32,
    pub text_flags: u32,
    pub font: u32,
}

/// Ordered, borrowed commands; a failed sink preserves its already reached prefix.
pub trait MenuComponentDrawSink {
    fn primitive(&mut self, primitive: MenuComponentPrimitive<'_>) -> Result<(), String>;
    fn progress_primitive(&mut self, primitive: MenuComponentPrimitive<'_>) -> Result<(), String> {
        self.primitive(primitive)
    }
    fn text(&mut self, text: MenuComponentText<'_>) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeDrawPhase {
    Active,
    Pending,
    Dispatching,
    Dispatched,
    Finished,
    Stopped,
}

#[derive(Clone, Copy, Debug)]
enum NativeDrawStage {
    Enter(u32),
    ProgressRed(u32),
    Children { draw_flags: u32, next_child: usize },
}

#[derive(Clone, Copy, Debug)]
struct NativeDrawFrame {
    key: MenuComponentKey,
    stage: NativeDrawStage,
}

#[derive(Debug)]
pub struct MenuComponentDrawCursor {
    owner: u64,
    owner_liveness: Weak<()>,
    traversal: Vec<NativeDrawFrame>,
    phase: Rc<Cell<NativeDrawPhase>>,
}

impl MenuComponentDrawCursor {
    pub fn complete_call(&mut self, result: Result<(), String>) -> Result<(), String> {
        match result {
            Err(error) => {
                self.phase.set(NativeDrawPhase::Stopped);
                Err(error)
            }
            Ok(()) if self.phase.get() == NativeDrawPhase::Dispatched => {
                self.phase.set(NativeDrawPhase::Active);
                Ok(())
            }
            Ok(()) => {
                self.phase.set(NativeDrawPhase::Stopped);
                Err("native component draw has no completed pending call".to_owned())
            }
        }
    }
}

impl Drop for MenuComponentDrawCursor {
    fn drop(&mut self) {
        self.phase.set(NativeDrawPhase::Stopped);
    }
}

#[derive(Debug)]
enum NativeDrawTexture {
    Fixed(Option<TextureKey>),
    Progress(Option<TextureKey>),
}

#[derive(Debug)]
enum NativeDrawArguments {
    Primitive {
        topology: MenuComponentPrimitiveTopology,
        vertices: Vec<MenuComponentDrawVertex>,
        texture: NativeDrawTexture,
    },
    Text {
        bytes: Arc<[u8]>,
        rect: [f32; 4],
        argb: u32,
        text_flags: u32,
        font: u32,
    },
}

#[derive(Debug)]
pub struct MenuComponentDrawCall {
    component: MenuComponentKey,
    component_id: u32,
    draw_flags: u32,
    arguments: NativeDrawArguments,
    owner_liveness: Weak<()>,
    phase: Rc<Cell<NativeDrawPhase>>,
}

impl MenuComponentDrawCall {
    pub fn dispatch(self, sink: &mut dyn MenuComponentDrawSink) -> Result<(), String> {
        self.dispatch_with_progress_texture(sink, Ok)
    }

    pub(crate) fn dispatch_with_progress_texture(
        self,
        sink: &mut dyn MenuComponentDrawSink,
        resolve_progress_texture: impl FnOnce(Option<TextureKey>) -> Result<Option<TextureKey>, String>,
    ) -> Result<(), String> {
        if self.phase.get() != NativeDrawPhase::Pending {
            self.phase.set(NativeDrawPhase::Stopped);
            return Err("native component draw call is no longer dispatchable".to_owned());
        }
        if self.owner_liveness.upgrade().is_none() {
            self.phase.set(NativeDrawPhase::Stopped);
            return Err("native component draw call has a stale menu owner".to_owned());
        }
        self.phase.set(NativeDrawPhase::Dispatching);
        let result = match self.arguments {
            NativeDrawArguments::Primitive {
                topology,
                vertices,
                texture,
            } => (|| {
                let is_progress = matches!(texture, NativeDrawTexture::Progress(_));
                let texture = match texture {
                    NativeDrawTexture::Fixed(texture) => texture,
                    NativeDrawTexture::Progress(texture) => {
                        let texture = resolve_progress_texture(texture)?;
                        if self.owner_liveness.upgrade().is_none() {
                            return Err(
                                "native component draw call has a stale menu owner".to_owned()
                            );
                        }
                        if self.phase.get() != NativeDrawPhase::Dispatching {
                            return Err(
                                "native component draw interrupted during callback".to_owned()
                            );
                        }
                        texture
                    }
                };
                let primitive = MenuComponentPrimitive {
                    component: self.component,
                    component_id: self.component_id,
                    draw_flags: self.draw_flags,
                    topology,
                    vertices: &vertices,
                    texture: texture.as_ref(),
                };
                if is_progress {
                    sink.progress_primitive(primitive)
                } else {
                    sink.primitive(primitive)
                }
            })(),
            NativeDrawArguments::Text {
                bytes,
                rect,
                argb,
                text_flags,
                font,
            } => sink.text(MenuComponentText {
                component: self.component,
                component_id: self.component_id,
                draw_flags: self.draw_flags,
                bytes: &bytes,
                rect,
                argb,
                text_flags,
                font,
            }),
        };
        match result {
            Err(error) => {
                self.phase.set(NativeDrawPhase::Stopped);
                Err(error)
            }
            Ok(()) if self.phase.get() == NativeDrawPhase::Dispatching => {
                self.phase.set(NativeDrawPhase::Dispatched);
                Ok(())
            }
            Ok(()) => {
                self.phase.set(NativeDrawPhase::Stopped);
                Err("native component draw interrupted during callback".to_owned())
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum NativeTextureSlot {
    Empty,
    Live(TextureKey),
    InterruptedRelease(TextureKey),
}

impl NativeTextureSlot {
    fn release(&mut self, resources: &mut dyn MenuComponentResources) -> Result<(), String> {
        match self {
            Self::Empty => Ok(()),
            Self::InterruptedRelease(_) => Err(
                "native texture Release is interrupted; backend reconciliation is required, not replay"
                    .to_owned(),
            ),
            Self::Live(key) => {
                let key = *key;
                *self = Self::InterruptedRelease(key);
                resources.release_texture(key)?;
                *self = Self::Empty;
                Ok(())
            }
        }
    }

    fn drawable(&self) -> Result<Option<&TextureKey>, String> {
        match self {
            Self::Empty => Ok(None),
            Self::Live(key) => Ok(Some(key)),
            Self::InterruptedRelease(_) => {
                Err("interrupted native texture ownership cannot be drawn".to_owned())
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum NativeComponentPayload {
    WindowClean,
    Rectangle,
    RectangleTexture(NativeTextureSlot),
    StaticText,
    ProgressBar { value: f32 },
}

impl NativeComponentPayload {
    fn new(kind: MenuComponentKind) -> Self {
        match kind {
            MenuComponentKind::WindowClean => Self::WindowClean,
            MenuComponentKind::Rectangle => Self::Rectangle,
            MenuComponentKind::RectangleTexture => Self::RectangleTexture(NativeTextureSlot::Empty),
            MenuComponentKind::StaticText => Self::StaticText,
            MenuComponentKind::ProgressBar => Self::ProgressBar { value: 0.0 },
        }
    }

    fn kind(&self) -> MenuComponentKind {
        match self {
            Self::WindowClean => MenuComponentKind::WindowClean,
            Self::Rectangle => MenuComponentKind::Rectangle,
            Self::RectangleTexture(_) => MenuComponentKind::RectangleTexture,
            Self::StaticText => MenuComponentKind::StaticText,
            Self::ProgressBar { .. } => MenuComponentKind::ProgressBar,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeComponentPhase {
    Constructing,
    Live,
    Destroyed,
}

#[derive(Debug, PartialEq)]
pub(super) struct NativeMenuComponent {
    key: MenuComponentKey,
    parent: Option<MenuComponentKey>,
    geometry: MenuComponentGeometry,
    precision: MenuComponentPrecision,
    pub(super) text: Option<Arc<[u8]>>,
    payload: NativeComponentPayload,
    phase: NativeComponentPhase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeMenuPhase {
    Creating,
    Ready,
    Destroying,
}

#[derive(Debug, PartialEq)]
pub(super) struct NativeMenuState {
    owner: u64,
    root: Option<MenuComponentKey>,
    phase: NativeMenuPhase,
    next_destroy: usize,
    draw_liveness: Option<Arc<()>>,
}

impl MenuComponent {
    pub fn native_key(&self) -> Option<MenuComponentKey> {
        self.native.as_ref().map(|native| native.key)
    }

    pub fn native_kind(&self) -> Option<MenuComponentKind> {
        self.native.as_ref().map(|native| native.payload.kind())
    }

    pub fn native_geometry(&self) -> Option<MenuComponentGeometry> {
        self.native.as_ref().map(|native| native.geometry)
    }

    pub fn native_parent(&self) -> Option<MenuComponentKey> {
        self.native.as_ref().and_then(|native| native.parent)
    }

    /// A borrowed live texture, never an interrupted Release record.
    pub fn texture_key(&self) -> Result<Option<&TextureKey>, String> {
        match self.native.as_ref().map(|native| &native.payload) {
            Some(NativeComponentPayload::RectangleTexture(texture)) => texture.drawable(),
            _ => Ok(None),
        }
    }

    /// Inspection only: this key is neither drawable nor retryable.
    pub fn interrupted_texture_key(&self) -> Option<&TextureKey> {
        match self.native.as_ref().map(|native| &native.payload) {
            Some(NativeComponentPayload::RectangleTexture(
                NativeTextureSlot::InterruptedRelease(key),
            )) => Some(key),
            _ => None,
        }
    }

    pub(super) fn is_native_destroyed(&self) -> bool {
        self.native
            .as_ref()
            .is_some_and(|native| native.phase == NativeComponentPhase::Destroyed)
    }

    pub(super) fn set_native_float(&mut self, value: f32) -> Result<bool, String> {
        let Some(native) = &mut self.native else {
            return Ok(false);
        };
        if native.phase != NativeComponentPhase::Live {
            return Err("native scalar setter requires a live component".to_owned());
        }
        if let NativeComponentPayload::ProgressBar { value: current } = &mut native.payload {
            *current = value;
        }
        Ok(true)
    }
}

impl MenuStack {
    pub(super) fn assert_uncomposed(&self, message: &str) {
        assert!(self.native.is_none(), "{message}");
    }

    pub fn has_native_lifecycle(&self) -> bool {
        self.native.is_some()
    }

    pub fn native_root_key(&self) -> Result<Option<MenuComponentKey>, String> {
        match &self.native {
            Some(state) => Ok(state.root),
            None if self.components.is_empty() => Ok(None),
            None => Err("uncomposed menu has no native component root".to_owned()),
        }
    }

    fn native_state(&self) -> Result<&NativeMenuState, String> {
        self.native
            .as_ref()
            .ok_or_else(|| "uncomposed menu has no native component lifecycle".to_owned())
    }

    fn native_state_mut(&mut self) -> Result<&mut NativeMenuState, String> {
        self.native
            .as_mut()
            .ok_or_else(|| "uncomposed menu has no native component lifecycle".to_owned())
    }

    pub(super) fn require_native_ready(&self) -> Result<(), String> {
        if self.native_state()?.phase != NativeMenuPhase::Ready {
            return Err("native menu component construction/destruction is incomplete".to_owned());
        }
        Ok(())
    }

    fn native_component(&self, key: MenuComponentKey) -> Result<&NativeMenuComponent, String> {
        let state = self.native_state()?;
        let component = self
            .components
            .get(key.index)
            .and_then(|component| component.native.as_ref())
            .ok_or_else(|| "native component link has no owning allocation".to_owned())?;
        if state.owner != key.owner
            || component.key != key
            || component.phase != NativeComponentPhase::Live
        {
            return Err("foreign, stale or incomplete native component link".to_owned());
        }
        Ok(component)
    }

    fn begin_native_creation(&mut self) -> Result<u64, String> {
        if self.native.is_some() || !self.components.is_empty() {
            return Err(
                "native creation requires an empty stack after explicit destruction".to_owned(),
            );
        }
        let owner = NEXT_MENU_OWNER
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |owner| {
                owner.checked_add(1)
            })
            .map_err(|_| "native menu owner identity exhausted".to_owned())?;
        self.native = Some(NativeMenuState {
            owner,
            root: None,
            phase: NativeMenuPhase::Creating,
            next_destroy: 0,
            draw_liveness: Some(Arc::new(())),
        });
        Ok(owner)
    }

    pub fn create_empty_native(&mut self) -> Result<(), String> {
        self.begin_native_creation()?;
        self.native_state_mut()?.phase = NativeMenuPhase::Ready;
        Ok(())
    }

    pub fn prepare_empty_loading_recreate(&mut self) -> Result<(), String> {
        if !self.components.is_empty() {
            return Err("loading-menu Create would detach live components".into());
        }
        if let Some(native) = &self.native {
            if native.phase != NativeMenuPhase::Ready {
                return Err("loading-menu Create cannot replace an interrupted lifecycle".into());
            }
            self.native = None;
        }
        Ok(())
    }

    /// Mutating native constructor phase; every reached allocation stays owned on Err.
    /// A failed construction must be destroyed, not implicitly replayed or replaced.
    pub fn create_components_native(
        &mut self,
        definition: &MenuDefinition,
        context: MenuComponentCreateContext,
        resources: &mut dyn MenuComponentResources,
    ) -> Result<(), String> {
        let owner = self.begin_native_creation()?;
        let mut parent = None;
        for (row, item) in definition.items.iter().enumerate() {
            if item.is_upup() {
                while let Some(key) = parent {
                    let Some(ancestor) = self.native_component(key)?.parent else {
                        break;
                    };
                    parent = Some(ancestor);
                }
                continue;
            }
            let kind = MenuComponentKind::from_file_tag(item.kind)
                .map_err(|error| format!("menu row {row}: {error}"))?;
            let position = [
                multiply(context.precision, item.rect[0], context.screen_scale[0])?,
                multiply(context.precision, item.rect[1], context.screen_scale[1])?,
            ];
            let size = [
                multiply(context.precision, item.rect[2], context.screen_scale[0])?,
                multiply(context.precision, item.rect[3], context.screen_scale[1])?,
            ];
            let key = MenuComponentKey {
                owner,
                index: self.components.len(),
            };
            self.components.push(MenuComponent {
                id: item.id,
                flags: item.style,
                text_id: item.text_id,
                children: Vec::new(),
                native: Some(NativeMenuComponent {
                    key,
                    parent: None,
                    geometry: MenuComponentGeometry {
                        position,
                        size,
                        relative_position: position,
                    },
                    precision: context.precision,
                    text: None,
                    payload: NativeComponentPayload::new(kind),
                    phase: NativeComponentPhase::Constructing,
                }),
            });
            let text = if item.text_id == 0 {
                None
            } else {
                resources.text(item.text_id)?
            };
            let Some(native) = self.components[key.index].native.as_mut() else {
                return Err("uncomposed allocation in native menu".to_owned());
            };
            native.text = text;
            native.parent = parent;
            native.phase = NativeComponentPhase::Live;
            if let Some(parent_key) = parent {
                self.native_component(parent_key)?;
                self.components[parent_key.index]
                    .children
                    .push(MenuComponentChild::Native(key));
            }
            if self.native_state()?.root.is_none() {
                self.native_state_mut()?.root = Some(key);
                parent = Some(key);
                let Some(native) = self.components[key.index].native.as_mut() else {
                    return Err("uncomposed allocation in native menu".to_owned());
                };
                native.geometry.relative_position[0] = add(
                    native.precision,
                    native.geometry.relative_position[0],
                    context.left_margin_x,
                )?;
            }
            if kind == MenuComponentKind::WindowClean {
                parent = Some(key);
            }
        }
        self.native_state_mut()?.phase = NativeMenuPhase::Ready;
        Ok(())
    }

    /// SetTextID latches the id before the fallible database lookup; Err retains old text.
    pub fn set_text_id_native(
        &mut self,
        id: u32,
        text_id: u32,
        resources: &mut dyn MenuComponentResources,
    ) -> Result<(), String> {
        self.require_native_ready()?;
        let Some(component) = self.find_component_by_id_mut(id) else {
            return Ok(());
        };
        component.text_id = text_id;
        let text = if text_id == 0 {
            None
        } else {
            resources.text(text_id)?
        };
        let Some(native) = component.native.as_mut() else {
            return Err("uncomposed allocation in native menu".to_owned());
        };
        native.text = text;
        Ok(())
    }

    /// Picture replacement releases the old texture before calling the filename factory.
    /// Native NULL creation is unsupported by the non-null resource factory contract.
    pub fn set_string_native(
        &mut self,
        id: u32,
        string: Option<&[u8]>,
        resources: &mut dyn MenuComponentResources,
    ) -> Result<(), String> {
        self.require_native_ready()?;
        let Some(component) = self.find_component_by_id_mut(id) else {
            return Ok(());
        };
        let Some(native) = component.native.as_mut() else {
            return Err("uncomposed allocation in native menu".to_owned());
        };
        let NativeComponentPayload::RectangleTexture(texture) = &mut native.payload else {
            return Ok(());
        };
        texture.release(resources)?;
        let name = string.ok_or_else(|| {
            "unsupported native CreateITexture NULL primary name; not an empty filename".to_owned()
        })?;
        if let Some(key) = resources.create_alpha_texture(name)? {
            *texture = NativeTextureSlot::Live(key);
        }
        Ok(())
    }

    /// Destroys allocations in creation order. An interrupted Release keeps its key
    /// and completed deletion prefix; a later call cannot repeat that Release.
    pub fn destroy_native(
        &mut self,
        resources: &mut dyn MenuComponentResources,
    ) -> Result<(), String> {
        {
            let state = self.native_state_mut()?;
            state.draw_liveness = None;
            state.phase = NativeMenuPhase::Destroying;
        }
        while self.native_state()?.next_destroy < self.components.len() {
            let index = self.native_state()?.next_destroy;
            let component = &mut self.components[index];
            let native = component
                .native
                .as_mut()
                .ok_or_else(|| "uncomposed allocation in native menu".to_owned())?;
            if let NativeComponentPayload::RectangleTexture(texture) = &mut native.payload {
                texture.release(resources)?;
            }
            native.text = None;
            native.phase = NativeComponentPhase::Destroyed;
            component.children.clear();
            self.native_state_mut()?.next_destroy += 1;
        }
        *self = Self::new();
        Ok(())
    }

    /// Host inspection of the actual ProgressBar value, not native GetFloat.
    pub fn progress_value(&self, id: u32) -> Option<f32> {
        match &self.find_component_by_id(id)?.native.as_ref()?.payload {
            NativeComponentPayload::ProgressBar { value } => Some(*value),
            _ => None,
        }
    }

    /// The complete BaseAfterMove pass precedes the visible-subtree BaseDraw
    /// pass. This component phase has no cursor, viewport, blink clock, menu
    /// parent or global driver state; those branches require their real owners.
    pub fn draw_components_native(
        &mut self,
        draw_flags: u32,
        progress_texture: Option<&TextureKey>,
        sink: &mut dyn MenuComponentDrawSink,
    ) -> Result<(), String> {
        let mut cursor = self.begin_components_draw_native(draw_flags)?;
        while let Some(call) = self.next_component_draw_native(&mut cursor, progress_texture)? {
            cursor.complete_call(call.dispatch(sink))?;
        }
        Ok(())
    }

    pub fn begin_components_draw_native(
        &mut self,
        draw_flags: u32,
    ) -> Result<MenuComponentDrawCursor, String> {
        self.require_native_ready()?;
        let state = self.native_state()?;
        let owner = state.owner;
        let Some(draw_liveness) = state.draw_liveness.as_ref() else {
            return Err("native menu component draw liveness is unavailable".to_owned());
        };
        let owner_liveness = Arc::downgrade(draw_liveness);
        let root = state.root;
        if let Some(root) = root {
            self.after_move_component_native(root)?;
            let mut traversal = vec![(root, 0)];
            while let Some((parent, next_child)) = traversal.last_mut() {
                if let Some(child) = self.native_child(*parent, *next_child)? {
                    *next_child += 1;
                    self.after_move_component_native(child)?;
                    traversal.push((child, 0));
                } else {
                    traversal.pop();
                }
            }
        }
        Ok(MenuComponentDrawCursor {
            owner,
            owner_liveness,
            traversal: root
                .map(|key| NativeDrawFrame {
                    key,
                    stage: NativeDrawStage::Enter(draw_flags),
                })
                .into_iter()
                .collect(),
            phase: Rc::new(Cell::new(NativeDrawPhase::Active)),
        })
    }

    pub fn next_component_draw_native(
        &mut self,
        cursor: &mut MenuComponentDrawCursor,
        progress_texture: Option<&TextureKey>,
    ) -> Result<Option<MenuComponentDrawCall>, String> {
        match cursor.phase.get() {
            NativeDrawPhase::Finished => return Ok(None),
            NativeDrawPhase::Stopped => {
                return Err("native component draw traversal is stopped".to_owned());
            }
            NativeDrawPhase::Pending
            | NativeDrawPhase::Dispatching
            | NativeDrawPhase::Dispatched => {
                cursor.phase.set(NativeDrawPhase::Stopped);
                return Err("native component draw call is still pending".to_owned());
            }
            NativeDrawPhase::Active => {}
        }
        let result = self.prepare_component_draw_native(cursor, progress_texture);
        cursor.phase.set(match &result {
            Ok(Some(_)) => NativeDrawPhase::Pending,
            Ok(None) => NativeDrawPhase::Finished,
            Err(_) => NativeDrawPhase::Stopped,
        });
        result
    }

    fn prepare_component_draw_native(
        &self,
        cursor: &mut MenuComponentDrawCursor,
        progress_texture: Option<&TextureKey>,
    ) -> Result<Option<MenuComponentDrawCall>, String> {
        loop {
            let Some(frame) = cursor.traversal.last().copied() else {
                return Ok(None);
            };
            if self.native_state()?.owner != cursor.owner {
                return Err("native component draw traversal has a stale menu owner".to_owned());
            }
            self.require_native_ready()?;
            let (filtered, arguments) = match frame.stage {
                NativeDrawStage::Enter(draw_flags) => {
                    let native = self.native_component(frame.key)?;
                    let component = &self.components[frame.key.index];
                    if component.flags & main_menu::COMPONENT_VISIBLE == 0 {
                        cursor.traversal.pop();
                        continue;
                    }
                    let filtered = draw_flags & (component.flags | 0xff00_0000);
                    if let Some(top) = cursor.traversal.last_mut() {
                        top.stage =
                            if matches!(&native.payload, NativeComponentPayload::ProgressBar { .. })
                            {
                                NativeDrawStage::ProgressRed(filtered)
                            } else {
                                NativeDrawStage::Children {
                                    draw_flags: filtered,
                                    next_child: 0,
                                }
                            };
                    }
                    (
                        filtered,
                        self.component_draw_arguments_native(frame.key, progress_texture)?,
                    )
                }
                NativeDrawStage::ProgressRed(filtered) => {
                    let native = self.native_component(frame.key)?;
                    let NativeComponentPayload::ProgressBar { value } = &native.payload else {
                        return Err(
                            "native progress draw lost its owning progress component".to_owned()
                        );
                    };
                    let vertices = filled_vertices(
                        native.precision,
                        native.geometry,
                        0xffff_0000,
                        Some(*value),
                    )?;
                    if let Some(top) = cursor.traversal.last_mut() {
                        top.stage = NativeDrawStage::Children {
                            draw_flags: filtered,
                            next_child: 0,
                        };
                    }
                    (
                        filtered,
                        Some(NativeDrawArguments::Primitive {
                            topology: MenuComponentPrimitiveTopology::TriangleStrip,
                            vertices: vertices.to_vec(),
                            texture: NativeDrawTexture::Progress(progress_texture.copied()),
                        }),
                    )
                }
                NativeDrawStage::Children {
                    draw_flags,
                    next_child,
                } => {
                    if let Some(child) = self.native_child(frame.key, next_child)? {
                        if let Some(top) = cursor.traversal.last_mut() {
                            top.stage = NativeDrawStage::Children {
                                draw_flags,
                                next_child: next_child + 1,
                            };
                        }
                        cursor.traversal.push(NativeDrawFrame {
                            key: child,
                            stage: NativeDrawStage::Enter(draw_flags),
                        });
                    } else {
                        cursor.traversal.pop();
                    }
                    continue;
                }
            };
            if let Some(arguments) = arguments {
                return Ok(Some(MenuComponentDrawCall {
                    component: frame.key,
                    component_id: self.components[frame.key.index].id,
                    draw_flags: filtered,
                    arguments,
                    owner_liveness: Weak::clone(&cursor.owner_liveness),
                    phase: Rc::clone(&cursor.phase),
                }));
            }
        }
    }

    fn native_child(
        &self,
        parent: MenuComponentKey,
        index: usize,
    ) -> Result<Option<MenuComponentKey>, String> {
        self.native_component(parent)?;
        match self.components[parent.index].children.get(index) {
            None => Ok(None),
            Some(MenuComponentChild::Uncomposed(_)) => {
                Err("uncomposed child link in native menu".to_owned())
            }
            Some(MenuComponentChild::Native(key)) => {
                if self.native_component(*key)?.parent != Some(parent) {
                    return Err("native child link does not match its actual parent".to_owned());
                }
                Ok(Some(*key))
            }
        }
    }

    fn after_move_component_native(&mut self, key: MenuComponentKey) -> Result<(), String> {
        let native = self.native_component(key)?;
        let relative = native.geometry.relative_position;
        let parent = native.parent;
        let precision = native.precision;
        if let Some(parent) = parent {
            let origin = self.native_component(parent)?.geometry.position;
            let Some(native) = self.components[key.index].native.as_mut() else {
                return Err("uncomposed allocation in native menu".to_owned());
            };
            let geometry = &mut native.geometry;
            geometry.position = origin;
            geometry.position[0] = add(precision, geometry.position[0], relative[0])?;
            geometry.position[1] = add(precision, geometry.position[1], relative[1])?;
        } else {
            let Some(native) = self.components[key.index].native.as_mut() else {
                return Err("uncomposed allocation in native menu".to_owned());
            };
            native.geometry.position = relative;
        }
        Ok(())
    }

    fn component_draw_arguments_native(
        &self,
        key: MenuComponentKey,
        progress_texture: Option<&TextureKey>,
    ) -> Result<Option<NativeDrawArguments>, String> {
        let native = self.native_component(key)?;
        let component = &self.components[key.index];
        let alternate_color = component.flags & 0x100 != 0;
        let alternate_style = component.flags & 0x200 != 0;
        match &native.payload {
            NativeComponentPayload::WindowClean => Ok(None),
            NativeComponentPayload::Rectangle => {
                let color = match (alternate_style, alternate_color) {
                    (true, true) => 0xffff_ffff,
                    (true, false) => 0xff00_0000,
                    (false, true) => 0x7f00_0000,
                    (false, false) => 0xff00_0000,
                };
                if alternate_style || alternate_color {
                    let vertices = filled_vertices(native.precision, native.geometry, color, None)?;
                    Ok(Some(NativeDrawArguments::Primitive {
                        topology: MenuComponentPrimitiveTopology::TriangleStrip,
                        vertices: vertices.to_vec(),
                        texture: NativeDrawTexture::Fixed(None),
                    }))
                } else {
                    let vertices = outline_vertices(native.precision, native.geometry, color)?;
                    Ok(Some(NativeDrawArguments::Primitive {
                        topology: MenuComponentPrimitiveTopology::LineStrip,
                        vertices: vertices.to_vec(),
                        texture: NativeDrawTexture::Fixed(None),
                    }))
                }
            }
            NativeComponentPayload::RectangleTexture(texture) => {
                if let Some(texture) = texture.drawable()? {
                    let vertices =
                        filled_vertices(native.precision, native.geometry, 0xffff_ffff, None)?;
                    Ok(Some(NativeDrawArguments::Primitive {
                        topology: MenuComponentPrimitiveTopology::TriangleStrip,
                        vertices: vertices.to_vec(),
                        texture: NativeDrawTexture::Fixed(Some(*texture)),
                    }))
                } else {
                    Ok(None)
                }
            }
            NativeComponentPayload::StaticText => {
                if let Some(bytes) = &native.text {
                    let color = match (alternate_style, alternate_color) {
                        (true, true) => 0xff00_0000,
                        (true, false) => 0xffff_ff00,
                        (false, true) => 0xffff_ffff,
                        (false, false) => 0xff7f_7f7f,
                    };
                    let text_flags = if component.flags & 0x80 != 0 {
                        0x2
                    } else if component.flags & 0x40 != 0 {
                        0x4
                    } else {
                        0
                    };
                    Ok(Some(NativeDrawArguments::Text {
                        bytes: Arc::clone(bytes),
                        rect: [
                            native.geometry.position[0],
                            native.geometry.position[1],
                            native.geometry.size[0],
                            native.geometry.size[1],
                        ],
                        argb: color,
                        text_flags,
                        font: component.flags & 0xf,
                    }))
                } else {
                    Ok(None)
                }
            }
            NativeComponentPayload::ProgressBar { .. } => {
                let vertices =
                    filled_vertices(native.precision, native.geometry, 0x5f7f_7f7f, Some(1.0))?;
                Ok(Some(NativeDrawArguments::Primitive {
                    topology: MenuComponentPrimitiveTopology::TriangleStrip,
                    vertices: vertices.to_vec(),
                    texture: NativeDrawTexture::Progress(progress_texture.copied()),
                }))
            }
        }
    }
}

fn vertex(x: f32, y: f32, uv: [f32; 2], argb: u32) -> MenuComponentDrawVertex {
    MenuComponentDrawVertex {
        position: [x, y, 0.0, 1.0],
        uv,
        argb,
    }
}

fn outline_vertices(
    precision: MenuComponentPrecision,
    geometry: MenuComponentGeometry,
    color: u32,
) -> Result<[MenuComponentDrawVertex; 5], String> {
    let [left, top] = geometry.position;
    let right = add(precision, left, geometry.size[0])?;
    let bottom = add(precision, top, geometry.size[1])?;
    Ok([
        vertex(left, top, [0.0, 0.0], color),
        vertex(right, top, [0.0, 0.0], color),
        vertex(right, bottom, [0.0, 0.0], color),
        vertex(left, bottom, [0.0, 0.0], color),
        vertex(left, top, [0.0, 0.0], color),
    ])
}

fn filled_vertices(
    precision: MenuComponentPrecision,
    geometry: MenuComponentGeometry,
    color: u32,
    part: Option<f32>,
) -> Result<[MenuComponentDrawVertex; 4], String> {
    let [left, top] = geometry.position;
    let (width, right_u) = match part {
        Some(part) => (multiply(precision, geometry.size[0], part)?, part),
        None => (geometry.size[0], 1.0),
    };
    let right = add(precision, left, width)?;
    let bottom = add(precision, top, geometry.size[1])?;
    Ok([
        vertex(left, top, [0.0, 0.0], color),
        vertex(right, top, [right_u, 0.0], color),
        vertex(left, bottom, [0.0, 1.0], color),
        vertex(right, bottom, [right_u, 1.0], color),
    ])
}

fn multiply(precision: MenuComponentPrecision, left: f32, right: f32) -> Result<f32, String> {
    match precision {
        MenuComponentPrecision::Unestablished => {
            Err("unsupported unestablished native component precision at multiply".to_owned())
        }
        MenuComponentPrecision::Pc24Nearest => {
            let result = lhr_math_native::native_precision::mul(left, right);
            finite_arithmetic(left, right, result)
        }
    }
}

fn add(precision: MenuComponentPrecision, left: f32, right: f32) -> Result<f32, String> {
    match precision {
        MenuComponentPrecision::Unestablished => {
            Err("unsupported unestablished native component precision at add".to_owned())
        }
        MenuComponentPrecision::Pc24Nearest => {
            let result = lhr_math_native::native_precision::add(left, right);
            finite_arithmetic(left, right, result)
        }
    }
}

fn finite_arithmetic(left: f32, right: f32, result: f32) -> Result<f32, String> {
    if left.is_finite() && right.is_finite() && result.is_finite() {
        Ok(result)
    } else {
        Err("unsupported nonfinite/overflow native component geometry under the portable PC24 policy".to_owned())
    }
}

#[cfg(test)]
#[path = "menu_component_drawing_inline_tests.rs"]
mod tests;
