#![forbid(unsafe_code)]
//! Cached render-state setters (`render.h` helpers).
//!
//! LS3DF.dll SHA-256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6.
//! RVAs 0xab40 (`SetBlendState`), 0xae50 (`SetVertexFormat`), 0x29f30
//! (`SetColorOp1`, working name; mafia-re guess, NOT original), 0x29ef0
//! (`SetCullState`, working name; mafia-re guess, NOT original), 0x333d0
//! (`SetClipping`, working name; mafia-re guess, NOT original), 0x659f0
//! (`SetZBias`, working name; mafia-re guess, NOT original), 0x4e390
//! (`SetFog`, working name; mafia-re guess, NOT original), 0xaa30
//! (`SetAlphaState`, working name; mafia-re guess, NOT original), 0xac30
//! (`SetColorOp`, working name; mafia-re guess, NOT original), 0xac60
//! (`SetAlphaOp`, working name; mafia-re guess, NOT original). Pinned mafia-re
//! ab67b13 `ls3df/I3D/render/render.h:13-209` and `ls3df/I3D/I3D.h:4464-4514`.
//!
//! Contract tier this wave: reviewed upstream source plus Rust tests, no
//! Ghidra body claimed. Every setter follows the same shape: cache guard,
//! store-before-switch, then device effects behind a backend trait (the
//! `buffer_managers::BufferBackend` pattern). Unknown selector values store
//! the cache with no device call, mirroring the missing `default` arms.
//! Fog epsilon uses the integer bit comparison `bits < 0x322bcc77` on the
//! absolute difference, not a float `< 1e-8`. Float bits for fog states use
//! plain `to_bits`, matching `I3DFloatAsInt`.

/// Blend selectors (ls3df.h:370-374).
pub const BLENDSTATE_ALPHA: u32 = 0;
/// Blend selectors (ls3df.h:370-374).
pub const BLENDSTATE_ADD_ALPHA: u32 = 1;
/// Blend selectors (ls3df.h:370-374).
pub const BLENDSTATE_ADD: u32 = 2;
/// Blend selectors (ls3df.h:370-374).
pub const BLENDSTATE_MODULATE: u32 = 3;
/// Blend selectors (ls3df.h:370-374).
pub const BLENDSTATE_MODULATE2X: u32 = 4;

/// Alpha selectors (original names, ls3df.h:363-366).
pub const ALPHASTATE_NONE: u32 = 0;
/// Alpha selectors (original names, ls3df.h:363-366).
pub const ALPHASTATE_BLEND: u32 = 1;
/// Alpha selectors (original names, ls3df.h:363-366).
pub const ALPHASTATE_BLEND_ALL: u32 = 2;
/// Alpha selectors (original names, ls3df.h:363-366).
pub const ALPHASTATE_TEST: u32 = 3;

/// `D3DBLEND` factors used by the blend mapping.
pub const D3DBLEND_ZERO: u32 = 1;
/// `D3DBLEND` factors used by the blend mapping.
pub const D3DBLEND_ONE: u32 = 2;
/// `D3DBLEND` factors used by the blend mapping.
pub const D3DBLEND_SRCCOLOR: u32 = 3;
/// `D3DBLEND` factors used by the blend mapping.
pub const D3DBLEND_SRCALPHA: u32 = 5;
/// `D3DBLEND` factors used by the blend mapping.
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
/// `D3DBLEND` factors used by the blend mapping.
pub const D3DBLEND_DESTCOLOR: u32 = 9;

/// Vertex-format selectors (ls3df.h:379-383; 2 and 3 have no names).
pub const VF_LVERTEX: u32 = 0;
/// Vertex-format selectors (ls3df.h:379-383).
pub const VF_LVERTEX2: u32 = 1;
/// Vertex-format selectors (ls3df.h:381-382).
pub const VF_TLVERTEX: u32 = 4;
/// Vertex-format selectors (ls3df.h:381-382).
pub const VF_TLVERTEX2: u32 = 5;
/// Vertex-format selectors (ls3df.h:379-383).
pub const VF_VERTEX: u32 = 6;

/// `D3DCULL` values.
pub const D3DCULL_NONE: u32 = 1;
/// `D3DCULL` values.
pub const D3DCULL_CW: u32 = 2;
/// `D3DCULL` values; aliases `m_CullMode` in `SetCullState`.
pub const D3DCULL_CCW: u32 = 3;

/// Fog-type selectors (render.h:149-151; working names, NOT original).
/// D3D8 fog-mode words programmed by SetFog (NONE=0, EXP=1, EXP2=2,
/// LINEAR=3): the FOGTYPE_* selector words (0,1,2) must be mapped, NOT
/// forwarded raw — forwarding LINEAR (0) would program D3DFOG_NONE (off).
pub const D3DFOG_NONE: u32 = 0;
pub const D3DFOG_EXP: u32 = 1;
pub const D3DFOG_EXP2: u32 = 2;
pub const D3DFOG_LINEAR: u32 = 3;
pub const FOGTYPE_LINEAR: u32 = 0;
/// Fog-type selectors (render.h:149-151; working names, NOT original).
pub const FOGTYPE_EXP: u32 = 1;
/// Fog-type selectors (render.h:149-151; working names, NOT original).
pub const FOGTYPE_EXP2: u32 = 2;

/// Hardware capability selecting table fog (ls3df.h:353).
pub const HWCAPS_TABLEFOG: u32 = 0x4;
/// Marginal-zero bit mask (ls3df.h:49).
pub const MRG_ZERO_BITS: u32 = 0x322bcc77;

/// Typed cache for all seven setters plus the driver profile they read.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderState {
    /// `m_CurrBlendState`.
    pub curr_blend: u32,
    /// `m_CurrAlphaState` (working-name cache, NOT an original symbol).
    pub curr_alpha_state: u32,
    /// `m_CurrColorOp` (working-name cache, NOT an original symbol).
    pub curr_color_op: u32,
    /// `m_CurrAlphaOp` (working-name cache, NOT an original symbol).
    pub curr_alpha_op: u32,
    /// `m_AlphaRef` live value read by the TEST arm.
    pub alpha_ref: u32,
    /// `m_CurrVertexFormat`.
    pub curr_vertex_format: u32,
    /// `m_CurrColorOp1` (working-name cache, NOT an original symbol).
    pub curr_color_op1: u32,
    /// `m_CurrCullState` (working-name cache, NOT an original symbol).
    pub curr_cull: u32,
    /// Driver `m_CullMode` used when `cull == D3DCULL_CCW`.
    pub cull_mode: u32,
    /// `m_CurrClipState` (working-name cache, NOT an original symbol).
    pub curr_clip: u32,
    /// `m_CurrZBias` bits (working-name cache, NOT an original symbol).
    pub curr_zbias: u32,
    /// `m_CurrFogState` (working-name cache, NOT an original symbol).
    pub curr_fog_state: u32,
    /// `m_CurrFogType` (working-name cache, NOT an original symbol).
    pub curr_fog_type: u32,
    /// `m_CurrFogStart`.
    pub curr_fog_start: f32,
    /// `m_CurrFogEnd`.
    pub curr_fog_end: f32,
    /// `m_CurrFogColor`.
    pub curr_fog_color: u32,
    /// `m_HardwareCaps`.
    pub hardware_caps: u32,
}

impl Default for RenderState {
    fn default() -> Self {
        Self {
            curr_blend: 0,
            curr_alpha_state: 0,
            curr_color_op: 0,
            curr_alpha_op: 0,
            // LS3DF render-state default, borrowed from the IGraph global:
            // `uint m_AlphaRef = 0x20` (IGraph.cpp:403; reset at :534).
            alpha_ref: 0x20,
            curr_vertex_format: 0,
            curr_color_op1: 0,
            curr_cull: 0,
            cull_mode: D3DCULL_CCW,
            curr_clip: 0,
            curr_zbias: 0,
            curr_fog_state: 0,
            curr_fog_type: 0,
            curr_fog_start: 0.0,
            curr_fog_end: 0.0,
            curr_fog_color: 0,
            hardware_caps: 0,
        }
    }
}

/// Device effects for `SetBlendState` behind a backend trait.
pub trait BlendBackend {
    /// `SetRenderState(D3DRS_SRCBLEND, mode)`.
    fn set_src_blend(&mut self, mode: u32);
    /// `SetRenderState(D3DRS_DESTBLEND, mode)`.
    fn set_dest_blend(&mut self, mode: u32);
}

/// Device effects for `SetAlphaState` behind a backend trait.
pub trait AlphaStateBackend {
    /// `SetRenderState(D3DRS_ALPHABLENDENABLE, enable)`.
    fn set_alpha_blend_enable(&mut self, enable: bool);
    /// `SetRenderState(D3DRS_ALPHATESTENABLE, enable)`.
    fn set_alpha_test_enable(&mut self, enable: bool);
    /// `SetRenderState(D3DRS_ALPHAREF, value)`.
    fn set_alpha_ref(&mut self, value: u32);
}

/// Device effects for `SetColorOp` behind a backend trait.
pub trait ColorOpBackend {
    /// `SetTextureStageState(0, D3DTSS_COLOROP, op)`.
    fn set_color_op(&mut self, op: u32);
}

/// Device effects for `SetAlphaOp` behind a backend trait.
pub trait AlphaOpBackend {
    /// `SetTextureStageState(0, D3DTSS_ALPHAOP, op)`.
    fn set_alpha_op(&mut self, op: u32);
}

/// Typed vertex-shader selection for `SetVertexFormat`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VertexShader {
    LVertex,
    LVertex2,
    Diffuse,
    DiffuseTex1,
    TlVertex,
    TlVertex2,
    Vertex,
}

/// Device effects for `SetVertexFormat` behind a backend trait.
pub trait VertexFormatBackend {
    /// `SetVertexShader(...)` selection.
    fn set_vertex_shader(&mut self, shader: VertexShader);
}

/// Device effects for `SetColorOp1` behind a backend trait.
pub trait ColorOp1Backend {
    /// `SetTextureStageState(1, D3DTSS_COLOROP, op)`.
    fn set_color_op1(&mut self, op: u32);
}

/// Device effects for `SetCullState` behind a backend trait.
pub trait CullBackend {
    /// `SetRenderState(D3DRS_CULLMODE, mode)`.
    fn set_cull_mode(&mut self, mode: u32);
}

/// Device effects for `SetClipping` behind a backend trait.
pub trait ClippingBackend {
    /// `SetRenderState(D3DRS_CLIPPING, TRUE/FALSE)`.
    fn set_clipping(&mut self, enable: bool);
}

/// Device effects for `SetZBias` behind a backend trait.
pub trait ZBiasBackend {
    /// `SetRenderState(D3DRS_ZBIAS, bias)`.
    fn set_zbias(&mut self, bias: i32);
}

/// Device effects for `SetFog` behind a backend trait.
pub trait FogBackend {
    /// `SetRenderState(D3DRS_FOGENABLE, ...)`.
    fn set_fog_enable(&mut self, enable: bool);
    /// Fog mode select; `table` mirrors `HWCAPS_TABLEFOG`.
    fn set_fog_mode(&mut self, table: bool, mode: u32);
    /// `SetRenderState(D3DRS_FOGEND, bits)`.
    fn set_fog_end(&mut self, bits: u32);
    /// `SetRenderState(D3DRS_FOGSTART, bits)`.
    fn set_fog_start(&mut self, bits: u32);
    /// `SetRenderState(D3DRS_FOGDENSITY, bits)`.
    fn set_fog_density(&mut self, bits: u32);
    /// `SetRenderState(D3DRS_FOGCOLOR, color)`.
    fn set_fog_color(&mut self, color: u32);
}

/// `IsAbsMrgZero` (ls3df.h:57-70) as integer bits: `|v| < 1e-8` via
/// `abs().to_bits() < MRG_ZERO_BITS`. NaN is never marginal zero.
fn is_abs_mrg_zero(value: f32) -> bool {
    value.abs().to_bits() < MRG_ZERO_BITS
}

/// LS3DF RVA 0xab40 `SetBlendState` (mafia-re
/// `ls3df/I3D/render/render.h:13-44`). Cache guard, store-before-switch,
/// then the SRC/DEST pair. Unknown selectors store with no device call
/// (the `default: assert(0)` arm).
pub fn set_blend_state(state: &mut RenderState, value: u32, backend: &mut impl BlendBackend) {
    if state.curr_blend == value {
        return;
    }
    state.curr_blend = value;
    match value {
        BLENDSTATE_ALPHA => {
            backend.set_src_blend(D3DBLEND_SRCALPHA);
            backend.set_dest_blend(D3DBLEND_INVSRCALPHA);
        }
        BLENDSTATE_ADD_ALPHA => {
            backend.set_src_blend(D3DBLEND_SRCALPHA);
            backend.set_dest_blend(D3DBLEND_ONE);
        }
        BLENDSTATE_ADD => {
            backend.set_src_blend(D3DBLEND_ONE);
            backend.set_dest_blend(D3DBLEND_ONE);
        }
        BLENDSTATE_MODULATE => {
            backend.set_src_blend(D3DBLEND_DESTCOLOR);
            backend.set_dest_blend(D3DBLEND_ZERO);
        }
        BLENDSTATE_MODULATE2X => {
            backend.set_src_blend(D3DBLEND_DESTCOLOR);
            backend.set_dest_blend(D3DBLEND_SRCCOLOR);
        }
        _ => {}
    }
}

/// LS3DF RVA 0xaa30 `SetAlphaState` (mafia-re `ls3df/I3D/I3D.h:4464`;
/// working name, mafia-re guess, NOT an original symbol; LS3DF11 RVA
/// 0xa6c0). Cache guard, store-before-switch, then the 4-arm blend/test/ref
/// switch. Unknown selectors store with no device call (the missing
/// `default` arm). The TEST arm rereads the live `alpha_ref` at effect
/// time, matching the native `m_AlphaRef` read. No floating-point work.
pub fn set_alpha_state(state: &mut RenderState, value: u32, backend: &mut impl AlphaStateBackend) {
    if state.curr_alpha_state == value {
        return;
    }
    state.curr_alpha_state = value;
    match value {
        ALPHASTATE_NONE => {
            backend.set_alpha_blend_enable(false);
            backend.set_alpha_test_enable(false);
        }
        ALPHASTATE_BLEND => {
            backend.set_alpha_blend_enable(true);
            backend.set_alpha_test_enable(true);
            backend.set_alpha_ref(1);
        }
        ALPHASTATE_TEST => {
            backend.set_alpha_blend_enable(false);
            backend.set_alpha_test_enable(true);
            backend.set_alpha_ref(state.alpha_ref);
        }
        ALPHASTATE_BLEND_ALL => {
            backend.set_alpha_blend_enable(true);
            backend.set_alpha_test_enable(true);
            backend.set_alpha_ref(0);
        }
        _ => {}
    }
}

/// LS3DF RVA 0xac30 `SetColorOp` (mafia-re `ls3df/I3D/I3D.h:4495`;
/// working name, mafia-re guess, NOT an original symbol; LS3DF11 RVA
/// 0xa8c0). Cache guard, store, then the stage-0 color op. Distinct from
/// stage-1 `set_color_op1` at 0x29f30. No floating-point work.
pub fn set_color_op(state: &mut RenderState, op: u32, backend: &mut impl ColorOpBackend) {
    if state.curr_color_op == op {
        return;
    }
    state.curr_color_op = op;
    backend.set_color_op(op);
}

/// LS3DF RVA 0xac60 `SetAlphaOp` (mafia-re `ls3df/I3D/I3D.h:4506`;
/// working name, mafia-re guess, NOT an original symbol; LS3DF11 RVA
/// 0xa8f0). Cache guard, store, then the stage-0 alpha op. No
/// floating-point work.
pub fn set_alpha_op(state: &mut RenderState, op: u32, backend: &mut impl AlphaOpBackend) {
    if state.curr_alpha_op == op {
        return;
    }
    state.curr_alpha_op = op;
    backend.set_alpha_op(op);
}

/// LS3DF RVA 0xae50 `SetVertexFormat` (mafia-re
/// `ls3df/I3D/render/render.h:46-77`). Cache guard, store-before-switch,
/// then the shader select. Unknown formats store with no device call.
pub fn set_vertex_format(
    state: &mut RenderState,
    format: u32,
    backend: &mut impl VertexFormatBackend,
) {
    if state.curr_vertex_format == format {
        return;
    }
    state.curr_vertex_format = format;
    match format {
        VF_LVERTEX => backend.set_vertex_shader(VertexShader::LVertex),
        VF_LVERTEX2 => backend.set_vertex_shader(VertexShader::LVertex2),
        2 => backend.set_vertex_shader(VertexShader::Diffuse),
        3 => backend.set_vertex_shader(VertexShader::DiffuseTex1),
        VF_TLVERTEX => backend.set_vertex_shader(VertexShader::TlVertex),
        VF_TLVERTEX2 => backend.set_vertex_shader(VertexShader::TlVertex2),
        VF_VERTEX => backend.set_vertex_shader(VertexShader::Vertex),
        _ => {}
    }
}

/// LS3DF RVA 0x29f30 `SetColorOp1` (mafia-re
/// `ls3df/I3D/render/render.h:79-90`; working name, mafia-re guess, NOT an
/// original symbol). Cache guard, store, then stage-1 color op.
pub fn set_color_op1(state: &mut RenderState, op: u32, backend: &mut impl ColorOp1Backend) {
    if state.curr_color_op1 == op {
        return;
    }
    state.curr_color_op1 = op;
    backend.set_color_op1(op);
}

/// LS3DF RVA 0x29ef0 `SetCullState` (mafia-re
/// `ls3df/I3D/render/render.h:92-106`; working name, mafia-re guess, NOT an
/// original symbol). Cache guard, store, then `m_CullMode` aliasing for
/// `D3DCULL_CCW`.
pub fn set_cull_state(state: &mut RenderState, cull: u32, backend: &mut impl CullBackend) {
    if state.curr_cull == cull {
        return;
    }
    state.curr_cull = cull;
    if cull == D3DCULL_CCW {
        backend.set_cull_mode(state.cull_mode);
    } else {
        backend.set_cull_mode(cull);
    }
}

/// LS3DF RVA 0x333d0 `SetClipping` (mafia-re
/// `ls3df/I3D/render/render.h:108-122`; working name, mafia-re guess, NOT an
/// original symbol). Cache guard, store, then `TRUE` only for exactly 1.
pub fn set_clipping(state: &mut RenderState, clip: u32, backend: &mut impl ClippingBackend) {
    if state.curr_clip == clip {
        return;
    }
    state.curr_clip = clip;
    backend.set_clipping(clip == 1);
}

/// LS3DF RVA 0x659f0 `SetZBias` (mafia-re
/// `ls3df/I3D/render/render.h:127-140`; working name, mafia-re guess, NOT an
/// original symbol). The cache is `uint`; the comparison casts the `int`
/// bias, preserving negative bit patterns.
pub fn set_zbias(state: &mut RenderState, bias: i32, backend: &mut impl ZBiasBackend) {
    if state.curr_zbias == bias as u32 {
        return;
    }
    state.curr_zbias = bias as u32;
    backend.set_zbias(bias);
}

/// LS3DF RVA 0x4e390 `SetFog` (mafia-re `ls3df/I3D/render/render.h:153-209`;
/// working name, mafia-re guess, NOT an original symbol). Fog-enable flip
/// stores first and returns after disabling. The mode and start/end/density
/// updates use integer marginal-zero compares; the second switch reads the
/// cached type. Color updates last.
#[allow(clippy::too_many_arguments)]
pub fn set_fog(
    state: &mut RenderState,
    fog_state: u32,
    fog_type: u32,
    start: f32,
    end: f32,
    color: u32,
    backend: &mut impl FogBackend,
) {
    if state.curr_fog_state != fog_state {
        state.curr_fog_state = fog_state;
        if fog_state == 1 {
            backend.set_fog_enable(true);
        } else {
            backend.set_fog_enable(false);
            return;
        }
    } else if fog_state == 0 {
        return;
    }
    if state.curr_fog_type != fog_type {
        state.curr_fog_type = fog_type;
        let table = (state.hardware_caps & HWCAPS_TABLEFOG) != 0;
        match fog_type {
            FOGTYPE_LINEAR => backend.set_fog_mode(table, D3DFOG_LINEAR),
            FOGTYPE_EXP => backend.set_fog_mode(table, D3DFOG_EXP),
            FOGTYPE_EXP2 => backend.set_fog_mode(table, D3DFOG_EXP2),
            _ => {}
        }
    }
    match state.curr_fog_type {
        FOGTYPE_LINEAR => {
            if !is_abs_mrg_zero(state.curr_fog_end - end) {
                state.curr_fog_end = end;
                backend.set_fog_end(end.to_bits());
            }
            if !is_abs_mrg_zero(state.curr_fog_start - start) {
                state.curr_fog_start = start;
                backend.set_fog_start(start.to_bits());
            }
        }
        FOGTYPE_EXP | FOGTYPE_EXP2 if !is_abs_mrg_zero(state.curr_fog_start - start) => {
            state.curr_fog_start = start;
            backend.set_fog_density(start.to_bits());
        }
        _ => {}
    }
    if state.curr_fog_color != color {
        state.curr_fog_color = color;
        backend.set_fog_color(color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BlendLog {
        pairs: Vec<(u32, u32)>,
    }
    impl BlendBackend for BlendLog {
        fn set_src_blend(&mut self, mode: u32) {
            if let Some(last) = self.pairs.last_mut() {
                last.0 = mode;
            } else {
                self.pairs.push((mode, 0));
            }
        }
        fn set_dest_blend(&mut self, mode: u32) {
            if let Some(last) = self.pairs.last_mut() {
                if last.1 == 0 && last.0 != 0 {
                    last.1 = mode;
                } else {
                    self.pairs.push((0, mode));
                }
            } else {
                self.pairs.push((0, mode));
            }
        }
    }

    #[test]
    fn blend_caches_and_maps_all_modes_with_store_before_switch() {
        let mut state = RenderState {
            curr_blend: 99,
            ..Default::default()
        };
        let mut backend = BlendLog { pairs: Vec::new() };
        // Cache hit issues no device call.
        state.curr_blend = BLENDSTATE_ALPHA;
        set_blend_state(&mut state, BLENDSTATE_ALPHA, &mut backend);
        assert!(backend.pairs.is_empty());
        // Each mode maps to its documented pair.
        for (mode, src, dst) in [
            (BLENDSTATE_ALPHA, D3DBLEND_SRCALPHA, D3DBLEND_INVSRCALPHA),
            (BLENDSTATE_ADD_ALPHA, D3DBLEND_SRCALPHA, D3DBLEND_ONE),
            (BLENDSTATE_ADD, D3DBLEND_ONE, D3DBLEND_ONE),
            (BLENDSTATE_MODULATE, D3DBLEND_DESTCOLOR, D3DBLEND_ZERO),
            (BLENDSTATE_MODULATE2X, D3DBLEND_DESTCOLOR, D3DBLEND_SRCCOLOR),
        ] {
            state.curr_blend = 99;
            backend.pairs.clear();
            set_blend_state(&mut state, mode, &mut backend);
            assert_eq!(state.curr_blend, mode);
            assert_eq!(backend.pairs, vec![(src, dst)], "mode {mode}");
        }
        // Unknown stores with no device call.
        state.curr_blend = 0;
        backend.pairs.clear();
        set_blend_state(&mut state, 91, &mut backend);
        assert_eq!(state.curr_blend, 91);
        assert!(backend.pairs.is_empty());
    }

    struct ShaderLog {
        shaders: Vec<VertexShader>,
    }
    impl VertexFormatBackend for ShaderLog {
        fn set_vertex_shader(&mut self, shader: VertexShader) {
            self.shaders.push(shader);
        }
    }

    #[test]
    fn vertex_format_caches_and_selects_each_shader() {
        let mut state = RenderState::default();
        let mut backend = ShaderLog {
            shaders: Vec::new(),
        };
        state.curr_vertex_format = VF_LVERTEX;
        set_vertex_format(&mut state, VF_LVERTEX, &mut backend);
        assert!(backend.shaders.is_empty());
        for (format, shader) in [
            (VF_LVERTEX, VertexShader::LVertex),
            (VF_LVERTEX2, VertexShader::LVertex2),
            (2, VertexShader::Diffuse),
            (3, VertexShader::DiffuseTex1),
            (VF_TLVERTEX, VertexShader::TlVertex),
            (VF_TLVERTEX2, VertexShader::TlVertex2),
            (VF_VERTEX, VertexShader::Vertex),
        ] {
            state.curr_vertex_format = 99;
            backend.shaders.clear();
            set_vertex_format(&mut state, format, &mut backend);
            assert_eq!(state.curr_vertex_format, format);
            assert_eq!(backend.shaders, vec![shader]);
        }
        state.curr_vertex_format = 0;
        backend.shaders.clear();
        set_vertex_format(&mut state, 77, &mut backend);
        assert_eq!(state.curr_vertex_format, 77);
        assert!(backend.shaders.is_empty());
    }

    struct OpLog {
        ops: Vec<u32>,
    }
    impl ColorOp1Backend for OpLog {
        fn set_color_op1(&mut self, op: u32) {
            self.ops.push(op);
        }
    }

    #[test]
    fn color_op1_caches_then_forwards_every_op() {
        let mut state = RenderState {
            curr_color_op1: 4,
            ..Default::default()
        };
        let mut backend = OpLog { ops: Vec::new() };
        set_color_op1(&mut state, 4, &mut backend);
        assert!(backend.ops.is_empty());
        set_color_op1(&mut state, 7, &mut backend);
        assert_eq!(state.curr_color_op1, 7);
        assert_eq!(backend.ops, vec![7]);
    }

    struct CullLog {
        modes: Vec<u32>,
    }
    impl CullBackend for CullLog {
        fn set_cull_mode(&mut self, mode: u32) {
            self.modes.push(mode);
        }
    }

    #[test]
    fn cull_aliases_ccw_through_driver_mode() {
        let mut state = RenderState {
            cull_mode: D3DCULL_CW,
            curr_cull: D3DCULL_NONE,
            ..Default::default()
        };
        let mut backend = CullLog { modes: Vec::new() };
        set_cull_state(&mut state, D3DCULL_NONE, &mut backend);
        assert!(backend.modes.is_empty());
        set_cull_state(&mut state, D3DCULL_CCW, &mut backend);
        assert_eq!(state.curr_cull, D3DCULL_CCW);
        assert_eq!(backend.modes, vec![D3DCULL_CW]);
        backend.modes.clear();
        set_cull_state(&mut state, D3DCULL_NONE, &mut backend);
        assert_eq!(backend.modes, vec![D3DCULL_NONE]);
    }

    struct ClipLog {
        enables: Vec<bool>,
    }
    impl ClippingBackend for ClipLog {
        fn set_clipping(&mut self, enable: bool) {
            self.enables.push(enable);
        }
    }

    #[test]
    fn clipping_caches_and_maps_only_one_to_true() {
        let mut state = RenderState {
            curr_clip: 1,
            ..Default::default()
        };
        let mut backend = ClipLog {
            enables: Vec::new(),
        };
        set_clipping(&mut state, 1, &mut backend);
        assert!(backend.enables.is_empty());
        set_clipping(&mut state, 0, &mut backend);
        assert_eq!(backend.enables, vec![false]);
        backend.enables.clear();
        state.curr_clip = 0;
        set_clipping(&mut state, 2, &mut backend);
        assert_eq!(state.curr_clip, 2);
        assert_eq!(backend.enables, vec![false]);
    }

    struct ZLog {
        biases: Vec<i32>,
    }
    impl ZBiasBackend for ZLog {
        fn set_zbias(&mut self, bias: i32) {
            self.biases.push(bias);
        }
    }

    #[test]
    fn zbias_compares_as_unsigned_bits() {
        let mut state = RenderState::default();
        let mut backend = ZLog { biases: Vec::new() };
        set_zbias(&mut state, 2, &mut backend);
        assert_eq!(state.curr_zbias, 2);
        assert_eq!(backend.biases, vec![2]);
        backend.biases.clear();
        set_zbias(&mut state, 2, &mut backend);
        assert!(backend.biases.is_empty());
        // -1 stores 0xFFFF_FFFF and forwards the signed bias.
        set_zbias(&mut state, -1, &mut backend);
        assert_eq!(state.curr_zbias, 0xffff_ffff);
        assert_eq!(backend.biases, vec![-1]);
    }

    struct FogLog {
        events: Vec<String>,
    }
    impl FogBackend for FogLog {
        fn set_fog_enable(&mut self, enable: bool) {
            self.events.push(format!("enable:{enable}"));
        }
        fn set_fog_mode(&mut self, table: bool, mode: u32) {
            self.events.push(format!("mode:{table}:{mode}"));
        }
        fn set_fog_end(&mut self, bits: u32) {
            self.events.push(format!("end:{bits:#x}"));
        }
        fn set_fog_start(&mut self, bits: u32) {
            self.events.push(format!("start:{bits:#x}"));
        }
        fn set_fog_density(&mut self, bits: u32) {
            self.events.push(format!("density:{bits:#x}"));
        }
        fn set_fog_color(&mut self, color: u32) {
            self.events.push(format!("color:{color:#x}"));
        }
    }

    #[test]
    fn fog_enable_flip_disables_and_returns_without_further_effects() {
        let mut state = RenderState {
            curr_fog_state: 1,
            curr_fog_type: FOGTYPE_LINEAR,
            curr_fog_start: 1.0,
            curr_fog_end: 9.0,
            curr_fog_color: 0x1234,
            ..Default::default()
        };
        let mut backend = FogLog { events: Vec::new() };
        set_fog(
            &mut state,
            0,
            FOGTYPE_LINEAR,
            5.0,
            6.0,
            0x5678,
            &mut backend,
        );
        assert_eq!(state.curr_fog_state, 0);
        assert_eq!(backend.events, vec!["enable:false"]);
        assert_eq!(state.curr_fog_start, 1.0);
        assert_eq!(state.curr_fog_color, 0x1234);
        // Disabled steady state is quiet.
        backend.events.clear();
        set_fog(
            &mut state,
            0,
            FOGTYPE_LINEAR,
            5.0,
            6.0,
            0x5678,
            &mut backend,
        );
        assert!(backend.events.is_empty());
    }

    #[test]
    fn fog_linear_updates_end_start_color_with_marginal_zero_gate() {
        let mut state = RenderState {
            curr_fog_state: 1,
            curr_fog_type: FOGTYPE_LINEAR,
            curr_fog_start: 0.0,
            curr_fog_end: 9.0,
            curr_fog_color: 0,
            ..Default::default()
        };
        let mut backend = FogLog { events: Vec::new() };
        // Marginal difference (5e-9) is below the bit gate: no start/end call.
        let tiny: f32 = 5e-9;
        assert!(tiny.abs().to_bits() < MRG_ZERO_BITS);
        set_fog(
            &mut state,
            1,
            FOGTYPE_LINEAR,
            tiny,
            9.0,
            0xff00,
            &mut backend,
        );
        assert_eq!(state.curr_fog_start, 0.0);
        assert_eq!(backend.events, vec!["color:0xff00"]);
        // Real change updates both float-bit states then color.
        backend.events.clear();
        state.curr_fog_color = 0;
        set_fog(&mut state, 1, FOGTYPE_LINEAR, 2.0, 10.0, 0x11, &mut backend);
        assert_eq!(state.curr_fog_end, 10.0);
        assert_eq!(state.curr_fog_start, 2.0);
        assert_eq!(
            backend.events,
            vec![
                format!("end:{:#x}", 10.0f32.to_bits()),
                format!("start:{:#x}", 2.0f32.to_bits()),
                "color:0x11".to_string(),
            ]
        );
    }

    #[test]
    fn fog_exp_uses_density_and_table_select() {
        let mut state = RenderState {
            hardware_caps: HWCAPS_TABLEFOG,
            curr_fog_state: 0,
            ..Default::default()
        };
        let mut backend = FogLog { events: Vec::new() };
        set_fog(&mut state, 1, FOGTYPE_EXP, 0.5, 0.0, 0x0, &mut backend);
        assert_eq!(state.curr_fog_type, FOGTYPE_EXP);
        assert!(backend.events.contains(&"enable:true".to_string()));
        assert!(backend.events.contains(&"mode:true:1".to_string()));
        assert!(backend
            .events
            .contains(&format!("density:{:#x}", 0.5f32.to_bits())));
    }

    #[test]
    fn fog_linear_maps_to_d3d_word_not_selector() {
        // FOGTYPE_LINEAR (0) must program D3DFOG_LINEAR (3): forwarding the
        // selector raw would program D3DFOG_NONE (fog off).
        let mut state = RenderState {
            hardware_caps: HWCAPS_TABLEFOG,
            curr_fog_state: 0,
            curr_fog_type: FOGTYPE_EXP, // force a type transition below
            ..Default::default()
        };
        let mut backend = FogLog { events: Vec::new() };
        set_fog(&mut state, 1, FOGTYPE_LINEAR, 1.0, 9.0, 0x0, &mut backend);
        assert!(backend.events.contains(&"mode:true:3".to_string()));
        let mut state = RenderState {
            curr_fog_state: 0,
            curr_fog_type: FOGTYPE_EXP,
            ..Default::default()
        };
        let mut backend = FogLog { events: Vec::new() };
        set_fog(&mut state, 1, FOGTYPE_LINEAR, 1.0, 9.0, 0x0, &mut backend);
        assert!(backend.events.contains(&"mode:false:3".to_string()));
    }

    struct AlphaLog {
        events: Vec<String>,
    }
    impl AlphaStateBackend for AlphaLog {
        fn set_alpha_blend_enable(&mut self, enable: bool) {
            self.events.push(format!("blend:{enable}"));
        }
        fn set_alpha_test_enable(&mut self, enable: bool) {
            self.events.push(format!("test:{enable}"));
        }
        fn set_alpha_ref(&mut self, value: u32) {
            self.events.push(format!("ref:{value}"));
        }
    }

    #[test]
    fn alpha_caches_and_maps_all_modes_with_store_before_switch() {
        let mut state = RenderState::default();
        let mut backend = AlphaLog { events: Vec::new() };
        state.curr_alpha_state = ALPHASTATE_NONE;
        set_alpha_state(&mut state, ALPHASTATE_NONE, &mut backend);
        assert!(backend.events.is_empty());
        state.curr_alpha_state = 99;
        backend.events.clear();
        set_alpha_state(&mut state, ALPHASTATE_NONE, &mut backend);
        assert_eq!(state.curr_alpha_state, ALPHASTATE_NONE);
        assert_eq!(backend.events, vec!["blend:false", "test:false"]);
        state.curr_alpha_state = 99;
        backend.events.clear();
        set_alpha_state(&mut state, ALPHASTATE_BLEND, &mut backend);
        assert_eq!(backend.events, vec!["blend:true", "test:true", "ref:1"]);
        state.curr_alpha_state = 99;
        state.alpha_ref = 0x20;
        backend.events.clear();
        set_alpha_state(&mut state, ALPHASTATE_TEST, &mut backend);
        assert_eq!(backend.events, vec!["blend:false", "test:true", "ref:32"]);
        state.curr_alpha_state = 99;
        backend.events.clear();
        set_alpha_state(&mut state, ALPHASTATE_BLEND_ALL, &mut backend);
        assert_eq!(backend.events, vec!["blend:true", "test:true", "ref:0"]);
        state.curr_alpha_state = 0;
        backend.events.clear();
        set_alpha_state(&mut state, 91, &mut backend);
        assert_eq!(state.curr_alpha_state, 91);
        assert!(backend.events.is_empty());
    }

    struct Stage0Log {
        ops: Vec<u32>,
    }
    impl ColorOpBackend for Stage0Log {
        fn set_color_op(&mut self, op: u32) {
            self.ops.push(op);
        }
    }
    impl AlphaOpBackend for Stage0Log {
        fn set_alpha_op(&mut self, op: u32) {
            self.ops.push(op);
        }
    }
    impl ColorOp1Backend for Stage0Log {
        fn set_color_op1(&mut self, op: u32) {
            self.ops.push(op);
        }
    }

    #[test]
    fn stage0_color_op_caches_then_forwards_every_op() {
        let mut state = RenderState {
            curr_color_op: 4,
            ..Default::default()
        };
        let mut backend = Stage0Log { ops: Vec::new() };
        set_color_op(&mut state, 4, &mut backend);
        assert!(backend.ops.is_empty());
        set_color_op(&mut state, 7, &mut backend);
        assert_eq!(state.curr_color_op, 7);
        assert_eq!(backend.ops, vec![7]);
        // Stage caches are independent: stage 1 holds its own word.
        set_color_op1(&mut state, 7, &mut backend);
        assert_eq!(state.curr_color_op1, 7);
        assert_eq!(state.curr_color_op, 7);
    }

    #[test]
    fn stage0_alpha_op_caches_then_forwards_every_op() {
        let mut state = RenderState {
            curr_alpha_op: 4,
            ..Default::default()
        };
        let mut backend = Stage0Log { ops: Vec::new() };
        set_alpha_op(&mut state, 4, &mut backend);
        assert!(backend.ops.is_empty());
        set_alpha_op(&mut state, 9, &mut backend);
        assert_eq!(state.curr_alpha_op, 9);
        assert_eq!(backend.ops, vec![9]);
    }
}

/// `D3DTOP_MODULATE` texture-stage operator (Direct3D 8).
pub const D3DTOP_MODULATE: u32 = 4;
/// `D3DFILL_WIREFRAME` fill mode (Direct3D 8).
pub const D3DFILL_WIREFRAME: u32 = 2;
/// `D3DFILL_SOLID` fill mode (Direct3D 8).
pub const D3DFILL_SOLID: u32 = 3;
/// `D3DTEXF_POINT` texture filter (Direct3D 8).
pub const D3DTEXF_POINT: u32 = 1;
/// `D3DTEXF_LINEAR` texture filter (Direct3D 8).
pub const D3DTEXF_LINEAR: u32 = 2;

/// `I3DDRAW_TRANPARENCY_MASK` low byte (`render_state.h:153`).
pub const I3DDRAW_TRANSPARENCY_MASK: u32 = 0xff;
/// `I3DDRAW_TRANSFORMED` flag (`render_state.h:154`): vertices are `TLVERTEX`.
pub const I3DDRAW_TRANSFORMED: u32 = 0x100;
/// `I3DDRAW_NOCULL` flag (`render_state.h:155`).
pub const I3DDRAW_NOCULL: u32 = 0x200;
/// `I3DDRAW_CULL_CW` flag (`render_state.h:156`).
pub const I3DDRAW_CULL_CW: u32 = 0x400;

/// LS3DF RVA 0x166c0 (`VA 0x100166c0`).
pub const DRAW_POINT_ENTRY: u32 = 0x166c0;
/// LS3DF RVA 0x168f0 (`VA 0x100168f0`).
pub const DRAW_POINT_2D_ENTRY: u32 = 0x168f0;
/// LS3DF RVA 0x16b20 (`VA 0x10016b20`).
pub const DRAW_LINE_ENTRY: u32 = 0x16b20;
/// LS3DF RVA 0x16d70 (`VA 0x10016d70`).
pub const DRAW_LINES_ENTRY: u32 = 0x16d70;
/// LS3DF RVA 0x16ff0 (`VA 0x10016ff0`).
pub const DRAW_TRIANGLES_ENTRY: u32 = 0x16ff0;
/// LS3DF RVA 0x17580 (`VA 0x10017580`).
pub const DRAW_CIRCLE_2D_ENTRY: u32 = 0x17580;
/// LS3DF RVA 0x17890 (`VA 0x10017890`).
pub const DRAW_TEXT_ENTRY: u32 = 0x17890;
/// LS3DF RVA 0x17d40 (`VA 0x10017d40`).
pub const DRAW_TEXT_2D_ENTRY: u32 = 0x17d40;
/// LS3DF RVA 0x182f0 (`VA 0x100182f0`).
pub const DRAW_SPRITE_ENTRY: u32 = 0x182f0;
/// LS3DF RVA 0x186a0 (`VA 0x100186a0`).
pub const DRAW_BOX_ENTRY: u32 = 0x186a0;
/// LS3DF RVA 0x18cc0 (`VA 0x10018cc0`).
pub const DRAW_SPHERE_ENTRY: u32 = 0x18cc0;

/// `I3D_driver::DrawBox` 12-edge line index table (`I3d_driver.cpp:1253`).
pub const BOX_LINE_INDICES: [u16; 24] = [
    0, 1, 0, 2, 0, 4, 1, 3, 1, 5, 2, 3, 2, 6, 3, 7, 4, 5, 4, 6, 5, 7, 6, 7,
];

/// `I3D_driver::DrawBox` 12-triangle fill index table (`I3d_driver.cpp:1254-1257`).
pub const BOX_FILL_INDICES: [u16; 36] = [
    0, 1, 2, 2, 1, 3, 4, 6, 5, 5, 6, 7, 0, 2, 4, 2, 6, 4, 1, 5, 3, 5, 7, 3, 0, 4, 1, 1, 4, 5, 2, 3,
    6, 3, 7, 6,
];

/// `VolumeBall` (`LS3DF 0x100af930`, `I3d_driver.cpp:1271-1287`): 48 vertices
/// forming three orthogonal 16-segment unit circles (XY, XZ, YZ).
pub const VOLUME_BALL_VERTICES: [[f32; 3]; 48] = [
    [1.0, 0.0, 0.0],
    [0.92, 0.39, 0.0],
    [0.71, 0.71, 0.0],
    [0.39, 0.92, 0.0],
    [0.0, 1.0, 0.0],
    [-0.39, 0.92, 0.0],
    [-0.71, 0.71, 0.0],
    [-0.92, 0.39, 0.0],
    [-1.0, 0.0, 0.0],
    [-0.92, -0.39, 0.0],
    [-0.71, -0.71, 0.0],
    [-0.39, -0.92, 0.0],
    [0.0, -1.0, 0.0],
    [0.39, -0.92, 0.0],
    [0.71, -0.71, 0.0],
    [0.92, -0.39, 0.0],
    [1.0, 0.0, 0.0],
    [0.92, 0.0, 0.39],
    [0.71, 0.0, 0.71],
    [0.39, 0.0, 0.92],
    [0.0, 0.0, 1.0],
    [-0.39, 0.0, 0.92],
    [-0.71, 0.0, 0.71],
    [-0.92, 0.0, 0.39],
    [-1.0, 0.0, 0.0],
    [-0.92, 0.0, -0.39],
    [-0.71, 0.0, -0.71],
    [-0.39, 0.0, -0.92],
    [0.0, 0.0, -1.0],
    [0.39, 0.0, -0.92],
    [0.71, 0.0, -0.71],
    [0.92, 0.0, -0.39],
    [0.0, 0.0, 1.0],
    [0.0, 0.39, 0.92],
    [0.0, 0.71, 0.71],
    [0.0, 0.92, 0.39],
    [0.0, 1.0, 0.0],
    [0.0, 0.92, -0.39],
    [0.0, 0.71, -0.71],
    [0.0, 0.39, -0.92],
    [0.0, 0.0, -1.0],
    [0.0, -0.39, -0.92],
    [0.0, -0.71, -0.71],
    [0.0, -0.92, -0.39],
    [0.0, -1.0, 0.0],
    [0.0, -0.92, 0.39],
    [0.0, -0.71, 0.71],
    [0.0, -0.39, 0.92],
];

/// `VolumeBallIndx` (`LS3DF 0x100a6a00`, `I3d_driver.cpp:52-59`): 96 indices
/// for 48 line segments around the three circles of `VOLUME_BALL_VERTICES`.
pub const VOLUME_BALL_INDICES: [u16; 96] = [
    0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14,
    14, 15, 15, 0, 16, 17, 17, 18, 18, 19, 19, 20, 20, 21, 21, 22, 22, 23, 23, 24, 24, 25, 25, 26,
    26, 27, 27, 28, 28, 29, 29, 30, 30, 31, 31, 16, 32, 33, 33, 34, 34, 35, 35, 36, 36, 37, 37, 38,
    38, 39, 39, 40, 40, 41, 41, 42, 42, 43, 43, 44, 44, 45, 45, 46, 46, 47, 47, 32,
];

/// Maximum circle segments admitted by [`driver_draw_circle_2d`] to prevent
/// untrusted OOM allocations.
const MAX_CIRCLE_SEGMENTS: i32 = 65_536;
/// Maximum byte length admitted by [`driver_draw_text`] and
/// [`driver_draw_text_2d`] to prevent untrusted OOM / `u32` primitive overflow.
const MAX_DEBUG_TEXT_BYTES: usize = 65_536;

/// Domain and geometry errors returned by the `I3D_driver::Draw*` immediate
/// debug-draw functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugDrawError {
    NonFiniteInput,
    InvalidIndexCount,
    InvalidIndex { index: u16, num_verts: usize },
    InvalidVertexLayout,
    InvalidTexCoordCount,
    InvalidSegmentCount,
    InvalidFontDimensions,
    ColorPackFailed,
    TextTooLong,
    AllocationFailed,
}

/// Untransformed lit vertex (`LVERTEX`) emitted by 3D debug-draw calls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugLVertex {
    pub pos: [f32; 3],
    pub color: u32,
    pub uv: [f32; 2],
}

/// Pre-transformed screen-space vertex (`TLVERTEX`) emitted by 2D and
/// `I3DDRAW_TRANSFORMED` debug-draw calls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugTlVertex {
    pub pos: [f32; 3],
    pub rhw: f32,
    pub color: u32,
    pub specular: u32,
    pub uv: [f32; 2],
}

/// D3D8 primitive topology emitted by `I3D_driver::Draw*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugPrimitiveType {
    PointList,
    LineList,
    LineStrip,
    TriangleList,
    TriangleStrip,
}

/// Typed vertex payload for an emitted debug-draw command.
#[derive(Clone, Debug, PartialEq)]
pub enum DebugVertexBuffer {
    LVertex(Vec<DebugLVertex>),
    TlVertex(Vec<DebugTlVertex>),
}

/// Typed vertex input for [`driver_draw_triangles`].
#[derive(Clone, Copy, Debug)]
pub enum DebugTriangleVertices<'a> {
    /// Untransformed 3D positions (`flags & I3DDRAW_TRANSFORMED == 0`).
    Untransformed(&'a [[f32; 3]]),
    /// Pre-transformed `(x, y, z, rhw)` (`flags & I3DDRAW_TRANSFORMED != 0`).
    Transformed(&'a [[f32; 4]]),
}

/// Font atlas material read by [`driver_draw_text`] and [`driver_draw_text_2d`]
/// (`pFontMat`, `I3d_driver.cpp:1024-1044`, `1099-1120`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugFontMaterial {
    pub diffuse: [f32; 3],
    pub texture_id: Option<u32>,
    pub texture_width: u32,
    pub texture_height: u32,
}

/// The only `I3D_material` members `I3D_driver::DrawSprite` reads (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:1192-1254`): `diffuse` feeds `MakeColor` with the
/// alpha byte; `flags` selects the alpha/blend pair (`MATF_ADD_MODE`
/// `0x80000000` → blend/add-alpha, `MATF_TXT_ALPHA` `0x40000000` → blend plus
/// add-alpha iff `emissive_nonzero` else plain alpha, `MATF_CKEY_ALPHA`
/// `0x20000000` → test/alpha, else none; words in `render_clip.rs`);
/// `has_texture` picks the material texture behind stage 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugSpriteMaterial {
    pub diffuse: [f32; 3],
    pub flags: u32,
    pub emissive_nonzero: bool,
    pub has_texture: bool,
}

/// A recorded immediate debug-draw command with the active render-state
/// snapshot captured at submission time.
#[derive(Clone, Debug, PartialEq)]
pub struct DebugDrawCommand {
    pub primitive: DebugPrimitiveType,
    pub primitive_count: u32,
    pub vertices: DebugVertexBuffer,
    pub indices: Option<Vec<u16>>,
    pub world_matrix: [[f32; 4]; 4],
    pub texture_stage0: Option<u32>,
    pub vertex_format: u32,
    pub alpha_state: u32,
    pub blend_state: u32,
    pub cull_state: u32,
    pub fill_mode: u32,
    pub z_enable: bool,
    pub min_filter: u32,
    pub mag_filter: u32,
}

/// Device-side state mutations recorded by [`DebugDrawSink`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DebugStateEvent {
    FogEnable(bool),
    FogMode { table: bool, mode: u32 },
    FogStart(u32),
    FogEnd(u32),
    FogDensity(u32),
    FogColor(u32),
    Clipping(bool),
    ColorOp(u32),
    AlphaOp(u32),
    AlphaBlendEnable(bool),
    AlphaTestEnable(bool),
    AlphaRef(u32),
    SrcBlend(u32),
    DestBlend(u32),
    CullMode(u32),
    VertexShader(VertexShader),
    TextureStage0(Option<u32>),
    WorldMatrix([[f32; 4]; 4]),
    FillMode(u32),
    ZEnable(bool),
    MinFilter(u32),
    MagFilter(u32),
}

/// Identity 4x4 row-major matrix.
const IDENTITY_MAT4: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Device sink owned by [`DebugDrawContext`]; implements all cached
/// render-state backend traits and collects submitted debug primitives.
#[derive(Clone, Debug, PartialEq)]
pub struct DebugDrawSink {
    pub world_matrix: [[f32; 4]; 4],
    pub texture_stage0: Option<u32>,
    pub fill_mode: u32,
    pub z_enable: bool,
    pub min_filter: u32,
    pub mag_filter: u32,
    pub commands: Vec<DebugDrawCommand>,
    pub events: Vec<DebugStateEvent>,
}

impl Default for DebugDrawSink {
    fn default() -> Self {
        Self {
            world_matrix: IDENTITY_MAT4,
            texture_stage0: None,
            fill_mode: D3DFILL_SOLID,
            z_enable: true,
            min_filter: D3DTEXF_LINEAR,
            mag_filter: D3DTEXF_LINEAR,
            commands: Vec::new(),
            events: Vec::new(),
        }
    }
}

impl DebugDrawSink {
    fn set_texture(&mut self, texture: Option<u32>) {
        self.texture_stage0 = texture;
        self.events.push(DebugStateEvent::TextureStage0(texture));
    }

    fn set_world_matrix(&mut self, matrix: [[f32; 4]; 4]) {
        self.world_matrix = matrix;
        self.events.push(DebugStateEvent::WorldMatrix(matrix));
    }

    fn set_fill_mode(&mut self, mode: u32) {
        self.fill_mode = mode;
        self.events.push(DebugStateEvent::FillMode(mode));
    }

    fn set_z_enable(&mut self, enable: bool) {
        self.z_enable = enable;
        self.events.push(DebugStateEvent::ZEnable(enable));
    }

    fn set_min_filter(&mut self, filter: u32) {
        self.min_filter = filter;
        self.events.push(DebugStateEvent::MinFilter(filter));
    }

    fn set_mag_filter(&mut self, filter: u32) {
        self.mag_filter = filter;
        self.events.push(DebugStateEvent::MagFilter(filter));
    }
}

impl FogBackend for DebugDrawSink {
    fn set_fog_enable(&mut self, enable: bool) {
        self.events.push(DebugStateEvent::FogEnable(enable));
    }
    fn set_fog_mode(&mut self, table: bool, mode: u32) {
        self.events.push(DebugStateEvent::FogMode { table, mode });
    }
    fn set_fog_end(&mut self, bits: u32) {
        self.events.push(DebugStateEvent::FogEnd(bits));
    }
    fn set_fog_start(&mut self, bits: u32) {
        self.events.push(DebugStateEvent::FogStart(bits));
    }
    fn set_fog_density(&mut self, bits: u32) {
        self.events.push(DebugStateEvent::FogDensity(bits));
    }
    fn set_fog_color(&mut self, color: u32) {
        self.events.push(DebugStateEvent::FogColor(color));
    }
}

impl ClippingBackend for DebugDrawSink {
    fn set_clipping(&mut self, enable: bool) {
        self.events.push(DebugStateEvent::Clipping(enable));
    }
}

impl ColorOpBackend for DebugDrawSink {
    fn set_color_op(&mut self, op: u32) {
        self.events.push(DebugStateEvent::ColorOp(op));
    }
}

impl AlphaOpBackend for DebugDrawSink {
    fn set_alpha_op(&mut self, op: u32) {
        self.events.push(DebugStateEvent::AlphaOp(op));
    }
}

impl AlphaStateBackend for DebugDrawSink {
    fn set_alpha_blend_enable(&mut self, enable: bool) {
        self.events.push(DebugStateEvent::AlphaBlendEnable(enable));
    }
    fn set_alpha_test_enable(&mut self, enable: bool) {
        self.events.push(DebugStateEvent::AlphaTestEnable(enable));
    }
    fn set_alpha_ref(&mut self, value: u32) {
        self.events.push(DebugStateEvent::AlphaRef(value));
    }
}

impl BlendBackend for DebugDrawSink {
    fn set_src_blend(&mut self, mode: u32) {
        self.events.push(DebugStateEvent::SrcBlend(mode));
    }
    fn set_dest_blend(&mut self, mode: u32) {
        self.events.push(DebugStateEvent::DestBlend(mode));
    }
}

impl CullBackend for DebugDrawSink {
    fn set_cull_mode(&mut self, mode: u32) {
        self.events.push(DebugStateEvent::CullMode(mode));
    }
}

impl VertexFormatBackend for DebugDrawSink {
    fn set_vertex_shader(&mut self, shader: VertexShader) {
        self.events.push(DebugStateEvent::VertexShader(shader));
    }
}

/// Immediate debug-draw runtime context for `I3D_driver::Draw*` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:728-1302`). Pairs the cached [`RenderState`]
/// with the active camera matrix, font material, driver toggles
/// (`RS_WIREFRAME`, `RS_LINEARFILTER`, `ZBufferEnable`), and the emitted draw
/// list in [`DebugDrawSink`].
#[derive(Clone, Debug, PartialEq)]
pub struct DebugDrawContext {
    pub render_state: RenderState,
    pub camera_matrix: Option<[[f32; 4]; 4]>,
    pub font_material: Option<DebugFontMaterial>,
    pub wireframe: bool,
    pub linear_filter: bool,
    pub z_buffer_enable: bool,
    pub sprite_texture_id: u32,
    pub sink: DebugDrawSink,
}

impl Default for DebugDrawContext {
    fn default() -> Self {
        Self {
            render_state: RenderState::default(),
            camera_matrix: None,
            font_material: None,
            wireframe: false,
            linear_filter: true,
            z_buffer_enable: true,
            sprite_texture_id: 1,
            sink: DebugDrawSink::default(),
        }
    }
}

impl DebugDrawContext {
    /// Emitted draw commands in submission order.
    pub fn commands(&self) -> &[DebugDrawCommand] {
        &self.sink.commands
    }

    /// Clears recorded commands and state events while preserving cached
    /// render state.
    pub fn clear_batch(&mut self) {
        self.sink.commands.clear();
        self.sink.events.clear();
    }

    fn emit(
        &mut self,
        primitive: DebugPrimitiveType,
        primitive_count: u32,
        vertices: DebugVertexBuffer,
        indices: Option<Vec<u16>>,
    ) {
        let cmd = DebugDrawCommand {
            primitive,
            primitive_count,
            vertices,
            indices,
            world_matrix: self.sink.world_matrix,
            texture_stage0: self.sink.texture_stage0,
            vertex_format: self.render_state.curr_vertex_format,
            alpha_state: self.render_state.curr_alpha_state,
            blend_state: self.render_state.curr_blend,
            cull_state: self.render_state.curr_cull,
            fill_mode: self.sink.fill_mode,
            z_enable: self.sink.z_enable,
            min_filter: self.sink.min_filter,
            mag_filter: self.sink.mag_filter,
        };
        self.sink.commands.push(cmd);
    }
}

fn check_finite_slice(values: &[f32]) -> Result<(), DebugDrawError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(DebugDrawError::NonFiniteInput)
    }
}

fn check_finite_mat4(m: &[[f32; 4]; 4]) -> Result<(), DebugDrawError> {
    for row in m {
        check_finite_slice(row)?;
    }
    Ok(())
}

fn debug_transparency_alpha(alpha: u32) -> f32 {
    let opaque_byte = 255u32.wrapping_sub(alpha & I3DDRAW_TRANSPARENCY_MASK);
    opaque_byte as f32 / 255.0
}

fn debug_pack_color(alpha: u32, color: [f32; 3]) -> Result<(f32, u32), DebugDrawError> {
    check_finite_slice(&color)?;
    let a = debug_transparency_alpha(alpha);
    let packed = crate::presentation_material::pack_debug_draw_color(alpha, color)
        .map_err(|_| DebugDrawError::ColorPackFailed)?;
    Ok((a, packed))
}

fn apply_fog_and_clip(ctx: &mut DebugDrawContext) {
    set_fog(
        &mut ctx.render_state,
        0,
        FOGTYPE_LINEAR,
        0.0,
        0.0,
        0,
        &mut ctx.sink,
    );
    set_clipping(&mut ctx.render_state, 1, &mut ctx.sink);
}

fn apply_modulate_alpha_blend(ctx: &mut DebugDrawContext, a: f32) {
    set_color_op(&mut ctx.render_state, D3DTOP_MODULATE, &mut ctx.sink);
    set_alpha_op(&mut ctx.render_state, D3DTOP_MODULATE, &mut ctx.sink);
    if is_abs_mrg_zero(a - 1.0) {
        set_alpha_state(&mut ctx.render_state, ALPHASTATE_NONE, &mut ctx.sink);
    } else {
        set_alpha_state(&mut ctx.render_state, ALPHASTATE_BLEND, &mut ctx.sink);
    }
    set_blend_state(&mut ctx.render_state, BLENDSTATE_ALPHA, &mut ctx.sink);
}

fn mul_mat4(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for (out_row, a_row) in out.iter_mut().zip(a.iter()) {
        for (j, slot) in out_row.iter_mut().enumerate() {
            *slot =
                a_row[0] * b[0][j] + a_row[1] * b[1][j] + a_row[2] * b[2][j] + a_row[3] * b[3][j];
        }
    }
    out
}

/// Exact `BBoxVertices` corner order (`IGraph/Globals.cpp:269-286`).
fn bbox_vertices(min: [f32; 3], max: [f32; 3]) -> [[f32; 3]; 8] {
    [
        [max[0], max[1], min[2]],
        [max[0], max[1], max[2]],
        [max[0], min[1], min[2]],
        [max[0], min[1], max[2]],
        [min[0], max[1], min[2]],
        [min[0], max[1], max[2]],
        [min[0], min[1], min[2]],
        [min[0], min[1], max[2]],
    ]
}

/// LS3DF RVA 0x166c0 (`VA 0x100166c0`) `I3D_driver::DrawPoint` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:729-753`): disables fog, enables clipping, packs
/// `MakeColor`, sets `D3DTOP_MODULATE` color/alpha ops, alpha state
/// (`ALPHASTATE_NONE` when opaque else `ALPHASTATE_BLEND`), `BLENDSTATE_ALPHA`,
/// unbinds texture stage 0, selects `VF_LVERTEX`, and emits 1 `LVERTEX` as
/// `D3DPT_POINTLIST`.
pub fn driver_draw_point(
    ctx: &mut DebugDrawContext,
    pos: [f32; 3],
    color: [f32; 3],
    alpha: u32,
) -> Result<(), DebugDrawError> {
    check_finite_slice(&pos)?;
    let (a, c) = debug_pack_color(alpha, color)?;
    apply_fog_and_clip(ctx);
    apply_modulate_alpha_blend(ctx, a);
    ctx.sink.set_texture(None);
    set_vertex_format(&mut ctx.render_state, VF_LVERTEX, &mut ctx.sink);
    let v = DebugLVertex {
        pos,
        color: c,
        uv: [0.0, 0.0],
    };
    ctx.emit(
        DebugPrimitiveType::PointList,
        1,
        DebugVertexBuffer::LVertex(vec![v]),
        None,
    );
    Ok(())
}

/// LS3DF RVA 0x168f0 (`VA 0x100168f0`) `I3D_driver::DrawPoint2D` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:757-783`): shared preamble, unbinds stage-0
/// texture, selects `VF_TLVERTEX`, and emits 1 `TLVERTEX` at `(x, y, 0)` with
/// `rhw = 1.0`, packed color, and `specular = 0` as `D3DPT_POINTLIST`.
pub fn driver_draw_point_2d(
    ctx: &mut DebugDrawContext,
    x: i32,
    y: i32,
    color: [f32; 3],
    alpha: u32,
) -> Result<(), DebugDrawError> {
    let (a, c) = debug_pack_color(alpha, color)?;
    apply_fog_and_clip(ctx);
    apply_modulate_alpha_blend(ctx, a);
    ctx.sink.set_texture(None);
    set_vertex_format(&mut ctx.render_state, VF_TLVERTEX, &mut ctx.sink);
    let v = DebugTlVertex {
        pos: [x as f32, y as f32, 0.0],
        rhw: 1.0,
        color: c,
        specular: 0,
        uv: [0.0, 0.0],
    };
    ctx.emit(
        DebugPrimitiveType::PointList,
        1,
        DebugVertexBuffer::TlVertex(vec![v]),
        None,
    );
    Ok(())
}

/// LS3DF RVA 0x16b20 (`VA 0x10016b20`) `I3D_driver::DrawLine` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:787-815`): shared preamble, unbinds stage-0
/// texture, selects `VF_LVERTEX`, and emits 2 `LVERTEX` endpoints at
/// `from`/`to` as `D3DPT_LINELIST` (1 primitive).
pub fn driver_draw_line(
    ctx: &mut DebugDrawContext,
    from: [f32; 3],
    to: [f32; 3],
    color: [f32; 3],
    alpha: u32,
) -> Result<(), DebugDrawError> {
    check_finite_slice(&from)?;
    check_finite_slice(&to)?;
    let (a, c) = debug_pack_color(alpha, color)?;
    apply_fog_and_clip(ctx);
    apply_modulate_alpha_blend(ctx, a);
    ctx.sink.set_texture(None);
    set_vertex_format(&mut ctx.render_state, VF_LVERTEX, &mut ctx.sink);
    let verts = vec![
        DebugLVertex {
            pos: from,
            color: c,
            uv: [0.0, 0.0],
        },
        DebugLVertex {
            pos: to,
            color: c,
            uv: [0.0, 0.0],
        },
    ];
    ctx.emit(
        DebugPrimitiveType::LineList,
        1,
        DebugVertexBuffer::LVertex(verts),
        None,
    );
    Ok(())
}

/// LS3DF RVA 0x16d70 (`VA 0x10016d70`) `I3D_driver::DrawLines` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:819-850`): shared preamble, unbinds stage-0
/// texture, selects `VF_LVERTEX`, expands `verts` into `LVERTEX` with the
/// packed color, and emits an indexed `D3DPT_LINELIST` of `indices.len() / 2`.
pub fn driver_draw_lines(
    ctx: &mut DebugDrawContext,
    verts: &[[f32; 3]],
    indices: &[u16],
    color: [f32; 3],
    alpha: u32,
) -> Result<(), DebugDrawError> {
    if !indices.len().is_multiple_of(2) {
        return Err(DebugDrawError::InvalidIndexCount);
    }
    for v in verts {
        check_finite_slice(v)?;
    }
    for &idx in indices {
        if usize::from(idx) >= verts.len() {
            return Err(DebugDrawError::InvalidIndex {
                index: idx,
                num_verts: verts.len(),
            });
        }
    }
    let (a, c) = debug_pack_color(alpha, color)?;
    apply_fog_and_clip(ctx);
    apply_modulate_alpha_blend(ctx, a);
    ctx.sink.set_texture(None);
    set_vertex_format(&mut ctx.render_state, VF_LVERTEX, &mut ctx.sink);
    if indices.is_empty() {
        return Ok(());
    }
    let lverts = verts
        .iter()
        .map(|&pos| DebugLVertex {
            pos,
            color: c,
            uv: [0.0, 0.0],
        })
        .collect();
    ctx.emit(
        DebugPrimitiveType::LineList,
        (indices.len() / 2) as u32,
        DebugVertexBuffer::LVertex(lverts),
        Some(indices.to_vec()),
    );
    Ok(())
}

/// LS3DF RVA 0x16ff0 (`VA 0x10016ff0`) `I3D_driver::DrawTriangles` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:860-962`): shared preamble using the low byte of
/// `flags` (`I3DDRAW_TRANSPARENCY_MASK`), cull selection (`I3DDRAW_NOCULL` ->
/// none, else `I3DDRAW_CULL_CW` -> CW, else CCW), untransformed `LVERTEX` or
/// `I3DDRAW_TRANSFORMED` `TLVERTEX` batching with optional parallel UVs
/// (unbinding stage-0 texture only when `texcoords` is `None`), indexed
/// `D3DPT_TRIANGLELIST` of `indices.len() / 3`, and CCW cull restore when
/// overridden.
pub fn driver_draw_triangles(
    ctx: &mut DebugDrawContext,
    vertices: DebugTriangleVertices<'_>,
    indices: &[u16],
    color: [f32; 3],
    flags: u32,
    texcoords: Option<&[[f32; 2]]>,
) -> Result<(), DebugDrawError> {
    if !indices.len().is_multiple_of(3) {
        return Err(DebugDrawError::InvalidIndexCount);
    }
    let transformed = (flags & I3DDRAW_TRANSFORMED) != 0;
    let num_verts = match (transformed, vertices) {
        (false, DebugTriangleVertices::Untransformed(vs)) => {
            for v in vs {
                check_finite_slice(v)?;
            }
            vs.len()
        }
        (true, DebugTriangleVertices::Transformed(vs)) => {
            for v in vs {
                check_finite_slice(v)?;
            }
            vs.len()
        }
        _ => return Err(DebugDrawError::InvalidVertexLayout),
    };
    if let Some(tx) = texcoords {
        if tx.len() < num_verts {
            return Err(DebugDrawError::InvalidTexCoordCount);
        }
        for uv in &tx[..num_verts] {
            check_finite_slice(uv)?;
        }
    }
    for &idx in indices {
        if usize::from(idx) >= num_verts {
            return Err(DebugDrawError::InvalidIndex {
                index: idx,
                num_verts,
            });
        }
    }
    let (a, c) = debug_pack_color(flags & I3DDRAW_TRANSPARENCY_MASK, color)?;
    apply_fog_and_clip(ctx);
    apply_modulate_alpha_blend(ctx, a);

    let no_cull = (flags & I3DDRAW_NOCULL) != 0;
    let cull_cw = (flags & I3DDRAW_CULL_CW) != 0;
    if no_cull {
        set_cull_state(&mut ctx.render_state, D3DCULL_NONE, &mut ctx.sink);
    } else if cull_cw {
        set_cull_state(&mut ctx.render_state, D3DCULL_CW, &mut ctx.sink);
    } else {
        set_cull_state(&mut ctx.render_state, D3DCULL_CCW, &mut ctx.sink);
    }

    match vertices {
        DebugTriangleVertices::Untransformed(vs) => {
            let lverts: Vec<DebugLVertex> = match texcoords {
                Some(tx) => vs
                    .iter()
                    .zip(tx.iter())
                    .map(|(&pos, &uv)| DebugLVertex { pos, color: c, uv })
                    .collect(),
                None => {
                    ctx.sink.set_texture(None);
                    vs.iter()
                        .map(|&pos| DebugLVertex {
                            pos,
                            color: c,
                            uv: [0.0, 0.0],
                        })
                        .collect()
                }
            };
            set_vertex_format(&mut ctx.render_state, VF_LVERTEX, &mut ctx.sink);
            if !indices.is_empty() {
                ctx.emit(
                    DebugPrimitiveType::TriangleList,
                    (indices.len() / 3) as u32,
                    DebugVertexBuffer::LVertex(lverts),
                    Some(indices.to_vec()),
                );
            }
        }
        DebugTriangleVertices::Transformed(vs) => {
            let tlverts: Vec<DebugTlVertex> = match texcoords {
                Some(tx) => vs
                    .iter()
                    .zip(tx.iter())
                    .map(|(&v, &uv)| DebugTlVertex {
                        pos: [v[0], v[1], v[2]],
                        rhw: v[3],
                        color: c,
                        specular: 0,
                        uv,
                    })
                    .collect(),
                None => {
                    ctx.sink.set_texture(None);
                    vs.iter()
                        .map(|&v| DebugTlVertex {
                            pos: [v[0], v[1], v[2]],
                            rhw: v[3],
                            color: c,
                            specular: 0,
                            uv: [0.0, 0.0],
                        })
                        .collect()
                }
            };
            set_vertex_format(&mut ctx.render_state, VF_TLVERTEX, &mut ctx.sink);
            if !indices.is_empty() {
                ctx.emit(
                    DebugPrimitiveType::TriangleList,
                    (indices.len() / 3) as u32,
                    DebugVertexBuffer::TlVertex(tlverts),
                    Some(indices.to_vec()),
                );
            }
        }
    }

    if no_cull || cull_cw {
        set_cull_state(&mut ctx.render_state, D3DCULL_CCW, &mut ctx.sink);
    }
    Ok(())
}

/// LS3DF RVA 0x17580 (`VA 0x10017580`) `I3D_driver::DrawCircle2D` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:966-1001`): shared preamble, steps the
/// `(0, -radius)` vector around `center` by `RotateZMatrix(2 * PI / segments)`
/// (`I3d_math.cpp:62-73, 870`), closes the final vertex identically onto the
/// first, unbinds stage-0 texture, selects `VF_TLVERTEX`, and emits a
/// `D3DPT_LINESTRIP` of `segments` primitives (`segments + 1` vertices).
pub fn driver_draw_circle_2d(
    ctx: &mut DebugDrawContext,
    center: [f32; 2],
    radius: f32,
    color: [f32; 3],
    segments: i32,
    alpha: u32,
) -> Result<(), DebugDrawError> {
    if segments <= 0 || segments > MAX_CIRCLE_SEGMENTS {
        return Err(DebugDrawError::InvalidSegmentCount);
    }
    check_finite_slice(&center)?;
    if !radius.is_finite() {
        return Err(DebugDrawError::NonFiniteInput);
    }
    let (a, c) = debug_pack_color(alpha, color)?;
    let seg_count = segments as usize;
    let mut verts = Vec::new();
    verts
        .try_reserve_exact(seg_count + 1)
        .map_err(|_| DebugDrawError::AllocationFailed)?;
    apply_fog_and_clip(ctx);
    apply_modulate_alpha_blend(ctx, a);

    let angle = std::f32::consts::TAU / (segments as f32);
    let cos_a = angle.cos();
    let sin_a = angle.sin();
    let mut dir = [0.0f32, -radius];
    for _ in 0..=seg_count {
        verts.push(DebugTlVertex {
            pos: [dir[0] + center[0], dir[1] + center[1], 0.0],
            rhw: 1.0,
            color: c,
            specular: 0,
            uv: [0.0, 0.0],
        });
        // Row-vector RotateByMatrix with RotateZMatrix(angle):
        // m[0][0] = cos_a, m[0][1] = sin_a, m[1][0] = -sin_a, m[1][1] = cos_a.
        let nx = dir[0] * cos_a - dir[1] * sin_a;
        let ny = dir[0] * sin_a + dir[1] * cos_a;
        dir = [nx, ny];
    }
    verts[seg_count] = verts[0];

    ctx.sink.set_texture(None);
    set_vertex_format(&mut ctx.render_state, VF_TLVERTEX, &mut ctx.sink);
    ctx.emit(
        DebugPrimitiveType::LineStrip,
        segments as u32,
        DebugVertexBuffer::TlVertex(verts),
        None,
    );
    Ok(())
}

/// LS3DF RVA 0x17890 (`VA 0x10017890`) `I3D_driver::DrawText` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:1010-1084`): fog off, clip on, `D3DCULL_NONE`,
/// early-out without camera or font material, places camera-oriented world
/// matrix at `pos`, packs color from `alpha` and font diffuse, emits 6-vertex
/// `LVERTEX` glyph quads (`w = h = size * 16`, 16×16 atlas UV cells) as
/// `D3DPT_TRIANGLELIST` under solid fill with wireframe restore.
pub fn driver_draw_text(
    ctx: &mut DebugDrawContext,
    pos: [f32; 3],
    text: &str,
    alpha: u8,
    size: f32,
) -> Result<(), DebugDrawError> {
    check_finite_slice(&pos)?;
    if !size.is_finite() {
        return Err(DebugDrawError::NonFiniteInput);
    }
    let bytes = text.as_bytes();
    if bytes.len() > MAX_DEBUG_TEXT_BYTES {
        return Err(DebugDrawError::TextTooLong);
    }
    if let Some(cam) = ctx.camera_matrix {
        check_finite_mat4(&cam)?;
        if let Some(font) = ctx.font_material {
            if font.texture_width == 0 || font.texture_height == 0 {
                return Err(DebugDrawError::InvalidFontDimensions);
            }
            let _ = debug_pack_color(u32::from(alpha), font.diffuse)?;
        }
    }
    let vert_cap = bytes
        .len()
        .checked_mul(6)
        .ok_or(DebugDrawError::TextTooLong)?;
    let mut verts = Vec::new();
    verts
        .try_reserve_exact(vert_cap)
        .map_err(|_| DebugDrawError::AllocationFailed)?;

    apply_fog_and_clip(ctx);
    set_cull_state(&mut ctx.render_state, D3DCULL_NONE, &mut ctx.sink);
    let cam = match ctx.camera_matrix {
        Some(m) => m,
        None => return Ok(()),
    };
    let font = match ctx.font_material {
        Some(f) => f,
        None => return Ok(()),
    };
    let (a, c) = debug_pack_color(u32::from(alpha), font.diffuse)?;

    let mut world = cam;
    world[3][0] = pos[0];
    world[3][1] = pos[1];
    world[3][2] = pos[2];
    ctx.sink.set_world_matrix(world);

    apply_modulate_alpha_blend(ctx, a);
    ctx.sink.set_texture(font.texture_id);
    set_vertex_format(&mut ctx.render_state, VF_LVERTEX, &mut ctx.sink);

    let w = size * 16.0;
    let h = size * 16.0;
    let du = 16.0 / (font.texture_width as f32);
    let dv = 16.0 / (font.texture_height as f32);
    for (i, &ch) in bytes.iter().enumerate() {
        let u = f32::from(ch % 16) * du;
        let t = f32::from(ch / 16) * dv;
        let x0 = (i as f32) * w;
        let x1 = (i as f32 + 1.0) * w;
        let v0 = DebugLVertex {
            pos: [x0, 0.0, 0.0],
            color: c,
            uv: [u, t + dv],
        };
        let v1 = DebugLVertex {
            pos: [x1, h, 0.0],
            color: c,
            uv: [u + du, t],
        };
        let v2 = DebugLVertex {
            pos: [x0, h, 0.0],
            color: c,
            uv: [u, t],
        };
        let v3 = DebugLVertex {
            pos: [x1, 0.0, 0.0],
            color: c,
            uv: [u + du, t + dv],
        };
        verts.extend_from_slice(&[v0, v1, v2, v3, v1, v0]);
    }

    ctx.sink.set_fill_mode(D3DFILL_SOLID);
    if !bytes.is_empty() {
        ctx.emit(
            DebugPrimitiveType::TriangleList,
            (bytes.len() * 2) as u32,
            DebugVertexBuffer::LVertex(verts),
            None,
        );
    }
    if ctx.wireframe {
        ctx.sink.set_fill_mode(D3DFILL_WIREFRAME);
    }
    Ok(())
}

/// LS3DF RVA 0x17d40 (`VA 0x10017d40`) `I3D_driver::DrawText2D` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:1091-1177`): fog off, clip on, `D3DCULL_NONE`,
/// early-out without font material, packs color from `alpha` and font diffuse,
/// emits 6-vertex `TLVERTEX` glyph quads at `(x, y, z = 1, rhw = 1)`
/// (triangles `0 1 2` and `3 2 1`) under linear filtering, solid fill, and
/// Z-test off, then restores filter, fill mode, and Z-enable state.
pub fn driver_draw_text_2d(
    ctx: &mut DebugDrawContext,
    x: i32,
    y: i32,
    text: &str,
    alpha: u8,
    size: f32,
) -> Result<(), DebugDrawError> {
    if !size.is_finite() {
        return Err(DebugDrawError::NonFiniteInput);
    }
    let bytes = text.as_bytes();
    if bytes.len() > MAX_DEBUG_TEXT_BYTES {
        return Err(DebugDrawError::TextTooLong);
    }
    if let Some(font) = ctx.font_material {
        if font.texture_width == 0 || font.texture_height == 0 {
            return Err(DebugDrawError::InvalidFontDimensions);
        }
        let _ = debug_pack_color(u32::from(alpha), font.diffuse)?;
    }
    let vert_cap = bytes
        .len()
        .checked_mul(6)
        .ok_or(DebugDrawError::TextTooLong)?;
    let mut verts = Vec::new();
    verts
        .try_reserve_exact(vert_cap)
        .map_err(|_| DebugDrawError::AllocationFailed)?;

    apply_fog_and_clip(ctx);
    set_cull_state(&mut ctx.render_state, D3DCULL_NONE, &mut ctx.sink);
    let font = match ctx.font_material {
        Some(f) => f,
        None => return Ok(()),
    };
    let (a, c) = debug_pack_color(u32::from(alpha), font.diffuse)?;

    apply_modulate_alpha_blend(ctx, a);
    ctx.sink.set_texture(font.texture_id);
    set_vertex_format(&mut ctx.render_state, VF_TLVERTEX, &mut ctx.sink);

    let w = size * 16.0;
    let h = size * 16.0;
    let du = 16.0 / (font.texture_width as f32);
    let dv = 16.0 / (font.texture_height as f32);
    let xf = x as f32;
    let yf = y as f32;
    for (i, &ch) in bytes.iter().enumerate() {
        let u = f32::from(ch % 16) * du;
        let t = f32::from(ch / 16) * dv;
        let x0 = (i as f32) * w + xf;
        let x1 = (i as f32 + 1.0) * w + xf;
        let v0 = DebugTlVertex {
            pos: [x0, yf, 1.0],
            rhw: 1.0,
            color: c,
            specular: 0,
            uv: [u, t],
        };
        let v1 = DebugTlVertex {
            pos: [x1, yf, 1.0],
            rhw: 1.0,
            color: c,
            specular: 0,
            uv: [u + du, t],
        };
        let v2 = DebugTlVertex {
            pos: [x0, yf + h, 1.0],
            rhw: 1.0,
            color: c,
            specular: 0,
            uv: [u, t + dv],
        };
        let v3 = DebugTlVertex {
            pos: [x1, yf + h, 1.0],
            rhw: 1.0,
            color: c,
            specular: 0,
            uv: [u + du, t + dv],
        };
        verts.extend_from_slice(&[v0, v1, v2, v3, v2, v1]);
    }

    ctx.sink.set_min_filter(D3DTEXF_LINEAR);
    ctx.sink.set_mag_filter(D3DTEXF_LINEAR);
    ctx.sink.set_fill_mode(D3DFILL_SOLID);
    ctx.sink.set_z_enable(false);
    if !bytes.is_empty() {
        ctx.emit(
            DebugPrimitiveType::TriangleList,
            (bytes.len() * 2) as u32,
            DebugVertexBuffer::TlVertex(verts),
            None,
        );
    }
    if !ctx.linear_filter {
        ctx.sink.set_min_filter(D3DTEXF_POINT);
        ctx.sink.set_mag_filter(D3DTEXF_POINT);
    }
    if ctx.wireframe {
        ctx.sink.set_fill_mode(D3DFILL_WIREFRAME);
    }
    let restore_z = ctx.z_buffer_enable;
    ctx.sink.set_z_enable(restore_z);
    Ok(())
}

/// LS3DF RVA 0x182f0 (`VA 0x100182f0`) `I3D_driver::DrawSprite` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:1185-1247`): fog off, clip on, early-out without
/// camera, builds camera-aligned world matrix at `pos`, emits centered
/// 4-corner `LVERTEX` quad (`±size / 2`, `.001`/`.999` UVs) with
/// material-driven alpha/blend selection as `D3DPT_TRIANGLESTRIP` (2
/// triangles).
pub fn driver_draw_sprite(
    ctx: &mut DebugDrawContext,
    pos: [f32; 3],
    material: &DebugSpriteMaterial,
    alpha: u8,
    size: f32,
) -> Result<(), DebugDrawError> {
    check_finite_slice(&pos)?;
    if !size.is_finite() {
        return Err(DebugDrawError::NonFiniteInput);
    }
    let (_, c) = debug_pack_color(u32::from(alpha), material.diffuse)?;
    apply_fog_and_clip(ctx);
    let cam = match ctx.camera_matrix {
        Some(m) => m,
        None => return Ok(()),
    };
    check_finite_mat4(&cam)?;

    let mut world = cam;
    world[3][0] = pos[0];
    world[3][1] = pos[1];
    world[3][2] = pos[2];
    ctx.sink.set_world_matrix(world);

    set_color_op(&mut ctx.render_state, D3DTOP_MODULATE, &mut ctx.sink);
    set_alpha_op(&mut ctx.render_state, D3DTOP_MODULATE, &mut ctx.sink);

    let half = size * 0.5;
    let verts = vec![
        DebugLVertex {
            pos: [-half, -half, 0.0],
            color: c,
            uv: [0.001, 0.999],
        },
        DebugLVertex {
            pos: [-half, half, 0.0],
            color: c,
            uv: [0.001, 0.001],
        },
        DebugLVertex {
            pos: [half, -half, 0.0],
            color: c,
            uv: [0.999, 0.999],
        },
        DebugLVertex {
            pos: [half, half, 0.0],
            color: c,
            uv: [0.999, 0.001],
        },
    ];

    if (material.flags & crate::render_clip::MATF_ADD_MODE) != 0 {
        set_alpha_state(&mut ctx.render_state, ALPHASTATE_BLEND, &mut ctx.sink);
        set_blend_state(&mut ctx.render_state, BLENDSTATE_ADD_ALPHA, &mut ctx.sink);
    } else if (material.flags & crate::render_clip::MATF_TXT_ALPHA) != 0 {
        set_alpha_state(&mut ctx.render_state, ALPHASTATE_BLEND, &mut ctx.sink);
        if material.emissive_nonzero {
            set_blend_state(&mut ctx.render_state, BLENDSTATE_ADD_ALPHA, &mut ctx.sink);
        } else {
            set_blend_state(&mut ctx.render_state, BLENDSTATE_ALPHA, &mut ctx.sink);
        }
    } else if (material.flags & crate::render_clip::MATF_CKEY_ALPHA) != 0 {
        set_alpha_state(&mut ctx.render_state, ALPHASTATE_TEST, &mut ctx.sink);
        set_blend_state(&mut ctx.render_state, BLENDSTATE_ALPHA, &mut ctx.sink);
    } else {
        set_alpha_state(&mut ctx.render_state, ALPHASTATE_NONE, &mut ctx.sink);
    }

    let tex = if material.has_texture {
        Some(ctx.sprite_texture_id)
    } else {
        None
    };
    ctx.sink.set_texture(tex);
    set_vertex_format(&mut ctx.render_state, VF_LVERTEX, &mut ctx.sink);
    ctx.emit(
        DebugPrimitiveType::TriangleStrip,
        2,
        DebugVertexBuffer::LVertex(verts),
        None,
    );
    Ok(())
}

/// LS3DF RVA 0x186a0 (`VA 0x100186a0`) `I3D_driver::DrawBox` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:1251-1266`): no-op unless `min[0] <= max[0]`;
/// otherwise unbinds texture stage 0, builds the 8 `BBoxVertices` corners,
/// draws the filled faces via [`driver_draw_triangles`] with `BOX_FILL_INDICES`
/// and `alpha`, and draws the 12 wireframe edges via [`driver_draw_lines`]
/// with `BOX_LINE_INDICES` and `alpha >> 8`.
pub fn driver_draw_box(
    ctx: &mut DebugDrawContext,
    min: [f32; 3],
    max: [f32; 3],
    line_color: Option<[f32; 3]>,
    fill_color: Option<[f32; 3]>,
    alpha: u16,
) -> Result<(), DebugDrawError> {
    check_finite_slice(&min)?;
    check_finite_slice(&max)?;
    if let Some(fc) = fill_color {
        check_finite_slice(&fc)?;
    }
    if let Some(lc) = line_color {
        check_finite_slice(&lc)?;
    }
    if min[0] > max[0] {
        return Ok(());
    }
    ctx.sink.set_texture(None);
    let verts = bbox_vertices(min, max);
    if let Some(fc) = fill_color {
        driver_draw_triangles(
            ctx,
            DebugTriangleVertices::Untransformed(&verts),
            &BOX_FILL_INDICES,
            fc,
            u32::from(alpha),
            None,
        )?;
    }
    if let Some(lc) = line_color {
        driver_draw_lines(ctx, &verts, &BOX_LINE_INDICES, lc, u32::from(alpha >> 8))?;
    }
    Ok(())
}

/// LS3DF RVA 0x18cc0 (`VA 0x10018cc0`) `I3D_driver::DrawSphere` (mafia-re
/// `ls3df/I3D/I3d_driver.cpp:1291-1302`): no-op for `radius <= 0.0`; otherwise
/// scales by `radius`, translates to `center`, post-multiplies by `world` into
/// the active world matrix, and delegates the 48-vertex / 96-index
/// `VOLUME_BALL_*` 3-circle wireframe to [`driver_draw_lines`] with
/// `alpha >> 8`.
pub fn driver_draw_sphere(
    ctx: &mut DebugDrawContext,
    world: [[f32; 4]; 4],
    center: [f32; 3],
    radius: f32,
    color: [f32; 3],
    alpha: u16,
) -> Result<(), DebugDrawError> {
    check_finite_mat4(&world)?;
    check_finite_slice(&center)?;
    if !radius.is_finite() {
        return Err(DebugDrawError::NonFiniteInput);
    }
    check_finite_slice(&color)?;
    if radius <= 0.0 {
        return Ok(());
    }
    let local = [
        [radius, 0.0, 0.0, 0.0],
        [0.0, radius, 0.0, 0.0],
        [0.0, 0.0, radius, 0.0],
        [center[0], center[1], center[2], 1.0],
    ];
    let combined = mul_mat4(&local, &world);
    ctx.sink.set_world_matrix(combined);
    driver_draw_lines(
        ctx,
        &VOLUME_BALL_VERTICES,
        &VOLUME_BALL_INDICES,
        color,
        u32::from(alpha >> 8),
    )
}

#[cfg(test)]
mod debug_draw_tests {
    use super::*;

    fn sample_camera() -> [[f32; 4]; 4] {
        [
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [10.0, 20.0, 30.0, 1.0],
        ]
    }

    fn sample_font() -> DebugFontMaterial {
        DebugFontMaterial {
            diffuse: [1.0, 0.5, 0.25],
            texture_id: Some(42),
            texture_width: 256,
            texture_height: 256,
        }
    }

    #[test]
    fn draw_point_0x166c0_emits_lvertex_and_runs_shared_preamble() {
        let mut ctx = DebugDrawContext::default();
        ctx.render_state.curr_fog_state = 1;
        ctx.render_state.curr_alpha_state = ALPHASTATE_TEST;
        ctx.sink.texture_stage0 = Some(9);

        driver_draw_point(&mut ctx, [1.0, 2.0, 3.0], [1.0, 0.0, 0.0], 0).unwrap();

        assert_eq!(ctx.render_state.curr_fog_state, 0);
        assert_eq!(ctx.render_state.curr_clip, 1);
        assert_eq!(ctx.render_state.curr_color_op, D3DTOP_MODULATE);
        assert_eq!(ctx.render_state.curr_alpha_op, D3DTOP_MODULATE);
        assert_eq!(ctx.render_state.curr_alpha_state, ALPHASTATE_NONE);
        assert_eq!(ctx.render_state.curr_blend, BLENDSTATE_ALPHA);
        assert_eq!(ctx.sink.texture_stage0, None);
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::PointList);
        assert_eq!(cmd.primitive_count, 1);
        assert_eq!(cmd.vertex_format, VF_LVERTEX);
        assert_eq!(
            cmd.vertices,
            DebugVertexBuffer::LVertex(vec![DebugLVertex {
                pos: [1.0, 2.0, 3.0],
                color: 0xffff_0000,
                uv: [0.0, 0.0],
            }])
        );

        // Non-zero transparency selects ALPHASTATE_BLEND.
        driver_draw_point(&mut ctx, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 128).unwrap();
        assert_eq!(ctx.render_state.curr_alpha_state, ALPHASTATE_BLEND);
        assert_eq!(
            driver_draw_point(&mut ctx, [f32::NAN, 0.0, 0.0], [1.0; 3], 0),
            Err(DebugDrawError::NonFiniteInput)
        );
    }

    #[test]
    fn draw_point_2d_0x168f0_emits_tlvertex_with_rhw_one_and_zero_specular() {
        let mut ctx = DebugDrawContext::default();
        driver_draw_point_2d(&mut ctx, 12, 34, [0.0, 1.0, 0.0], 0).unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::PointList);
        assert_eq!(cmd.vertex_format, VF_TLVERTEX);
        assert_eq!(
            cmd.vertices,
            DebugVertexBuffer::TlVertex(vec![DebugTlVertex {
                pos: [12.0, 34.0, 0.0],
                rhw: 1.0,
                color: 0xff00_ff00,
                specular: 0,
                uv: [0.0, 0.0],
            }])
        );
    }

    #[test]
    fn draw_line_0x16b20_emits_two_lvertices_as_linelist() {
        let mut ctx = DebugDrawContext::default();
        driver_draw_line(
            &mut ctx,
            [0.0, 1.0, 2.0],
            [3.0, 4.0, 5.0],
            [0.0, 0.0, 1.0],
            0,
        )
        .unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::LineList);
        assert_eq!(cmd.primitive_count, 1);
        assert_eq!(
            cmd.vertices,
            DebugVertexBuffer::LVertex(vec![
                DebugLVertex {
                    pos: [0.0, 1.0, 2.0],
                    color: 0xff00_00ff,
                    uv: [0.0, 0.0],
                },
                DebugLVertex {
                    pos: [3.0, 4.0, 5.0],
                    color: 0xff00_00ff,
                    uv: [0.0, 0.0],
                },
            ])
        );
    }

    #[test]
    fn draw_lines_0x16d70_emits_indexed_linelist_and_validates_indices() {
        let mut ctx = DebugDrawContext::default();
        let verts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
        let indices = [0u16, 1, 1, 2];
        driver_draw_lines(&mut ctx, &verts, &indices, [1.0, 1.0, 1.0], 0).unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::LineList);
        assert_eq!(cmd.primitive_count, 2);
        assert_eq!(cmd.indices.as_deref(), Some(indices.as_slice()));

        assert_eq!(
            driver_draw_lines(&mut ctx, &verts, &[0, 1, 2], [1.0; 3], 0),
            Err(DebugDrawError::InvalidIndexCount)
        );
        assert_eq!(
            driver_draw_lines(&mut ctx, &verts, &[0, 9], [1.0; 3], 0),
            Err(DebugDrawError::InvalidIndex {
                index: 9,
                num_verts: 3,
            })
        );
    }

    #[test]
    fn draw_triangles_0x16ff0_handles_untransformed_transformed_uvs_and_cull_restore() {
        let mut ctx = DebugDrawContext::default();
        ctx.sink.texture_stage0 = Some(77);
        let verts3 = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let idx = [0u16, 1, 2];

        // Untransformed + textured + NOCULL + transparency byte 64.
        driver_draw_triangles(
            &mut ctx,
            DebugTriangleVertices::Untransformed(&verts3),
            &idx,
            [1.0, 1.0, 1.0],
            I3DDRAW_NOCULL | 64,
            Some(&uvs),
        )
        .unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let c0 = &ctx.commands()[0];
        assert_eq!(c0.primitive, DebugPrimitiveType::TriangleList);
        assert_eq!(c0.primitive_count, 1);
        assert_eq!(c0.cull_state, D3DCULL_NONE);
        assert_eq!(c0.alpha_state, ALPHASTATE_BLEND);
        // Textured path preserves bound texture stage 0.
        assert_eq!(c0.texture_stage0, Some(77));
        // Cull is restored to CCW after the draw.
        assert_eq!(ctx.render_state.curr_cull, D3DCULL_CCW);

        // Transformed + untextured + CULL_CW unbinds texture and emits TLVERTEX.
        let verts4 = [
            [0.0, 0.0, 0.5, 1.0],
            [10.0, 0.0, 0.5, 1.0],
            [0.0, 10.0, 0.5, 1.0],
        ];
        driver_draw_triangles(
            &mut ctx,
            DebugTriangleVertices::Transformed(&verts4),
            &idx,
            [0.0, 1.0, 1.0],
            I3DDRAW_TRANSFORMED | I3DDRAW_CULL_CW,
            None,
        )
        .unwrap();
        let c1 = &ctx.commands()[1];
        assert_eq!(c1.vertex_format, VF_TLVERTEX);
        assert_eq!(c1.cull_state, D3DCULL_CW);
        assert_eq!(c1.texture_stage0, None);
        assert_eq!(ctx.render_state.curr_cull, D3DCULL_CCW);

        // Layout mismatch rejected without mutating state.
        assert_eq!(
            driver_draw_triangles(
                &mut ctx,
                DebugTriangleVertices::Untransformed(&verts3),
                &idx,
                [1.0; 3],
                I3DDRAW_TRANSFORMED,
                None,
            ),
            Err(DebugDrawError::InvalidVertexLayout)
        );
    }

    #[test]
    fn draw_circle_2d_0x17580_tessellates_closed_linestrip_around_center() {
        let mut ctx = DebugDrawContext::default();
        driver_draw_circle_2d(&mut ctx, [100.0, 200.0], 10.0, [1.0, 0.0, 1.0], 16, 0).unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::LineStrip);
        assert_eq!(cmd.primitive_count, 16);
        assert_eq!(cmd.vertex_format, VF_TLVERTEX);
        if let DebugVertexBuffer::TlVertex(ref vs) = cmd.vertices {
            assert_eq!(vs.len(), 17);
            // Starts at (center.x, center.y - radius) and closes identically.
            assert!((vs[0].pos[0] - 100.0).abs() < 1e-5);
            assert!((vs[0].pos[1] - 190.0).abs() < 1e-5);
            assert_eq!(vs[16], vs[0]);
            // Quarter-turn (index 4 of 16): (0, -10) rotated +90 deg via RotateZMatrix -> (10, 0).
            assert!((vs[4].pos[0] - 110.0).abs() < 1e-4);
            assert!((vs[4].pos[1] - 200.0).abs() < 1e-4);
            // Half-turn (index 8 of 16): (0, +10).
            assert!((vs[8].pos[0] - 100.0).abs() < 1e-4);
            assert!((vs[8].pos[1] - 210.0).abs() < 1e-4);
        } else {
            panic!("expected TlVertex buffer");
        }
        assert_eq!(
            driver_draw_circle_2d(&mut ctx, [0.0, 0.0], 5.0, [1.0; 3], 0, 0),
            Err(DebugDrawError::InvalidSegmentCount)
        );
    }

    #[test]
    fn draw_text_0x17890_emits_3d_glyph_quads_and_restores_wireframe() {
        let mut ctx = DebugDrawContext::default();
        // No camera -> no-op.
        driver_draw_text(&mut ctx, [1.0, 2.0, 3.0], "AB", 0, 1.0).unwrap();
        assert!(ctx.commands().is_empty());

        ctx.camera_matrix = Some(sample_camera());
        ctx.font_material = Some(sample_font());
        ctx.wireframe = true;
        driver_draw_text(&mut ctx, [4.0, 5.0, 6.0], "A", 0, 2.0).unwrap();

        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::TriangleList);
        assert_eq!(cmd.primitive_count, 2);
        assert_eq!(cmd.cull_state, D3DCULL_NONE);
        assert_eq!(cmd.fill_mode, D3DFILL_SOLID);
        assert_eq!(cmd.texture_stage0, Some(42));
        assert_eq!(cmd.world_matrix[3], [4.0, 5.0, 6.0, 1.0]);
        assert_eq!(ctx.sink.fill_mode, D3DFILL_WIREFRAME);
        if let DebugVertexBuffer::LVertex(ref vs) = cmd.vertices {
            assert_eq!(vs.len(), 6);
            // 'A' = 65 = row 4, col 1; du = dv = 16/256 = 0.0625.
            assert!((vs[2].uv[0] - 0.0625).abs() < 1e-6);
            assert!((vs[2].uv[1] - 0.25).abs() < 1e-6);
            assert_eq!(vs[4], vs[1]);
            assert_eq!(vs[5], vs[0]);
        } else {
            panic!("expected LVertex buffer");
        }
    }

    #[test]
    fn draw_text_2d_0x17d40_emits_screen_quads_and_restores_filter_fill_and_z() {
        let mut ctx = DebugDrawContext::default();
        // No font -> no-op.
        driver_draw_text_2d(&mut ctx, 10, 20, "HI", 0, 1.0).unwrap();
        assert!(ctx.commands().is_empty());

        ctx.font_material = Some(sample_font());
        ctx.linear_filter = false;
        ctx.wireframe = true;
        ctx.z_buffer_enable = true;

        driver_draw_text_2d(&mut ctx, 10, 20, "HI", 64, 1.0).unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::TriangleList);
        assert_eq!(cmd.primitive_count, 4);
        assert_eq!(cmd.vertex_format, VF_TLVERTEX);
        assert_eq!(cmd.min_filter, D3DTEXF_LINEAR);
        assert_eq!(cmd.mag_filter, D3DTEXF_LINEAR);
        assert_eq!(cmd.fill_mode, D3DFILL_SOLID);
        assert!(!cmd.z_enable);
        // Restores applied after draw.
        assert_eq!(ctx.sink.min_filter, D3DTEXF_POINT);
        assert_eq!(ctx.sink.mag_filter, D3DTEXF_POINT);
        assert_eq!(ctx.sink.fill_mode, D3DFILL_WIREFRAME);
        assert!(ctx.sink.z_enable);
        if let DebugVertexBuffer::TlVertex(ref vs) = cmd.vertices {
            assert_eq!(vs.len(), 12);
            assert_eq!(vs[0].pos, [10.0, 20.0, 1.0]);
            assert_eq!(vs[1].pos, [26.0, 20.0, 1.0]);
            assert_eq!(vs[2].pos, [10.0, 36.0, 1.0]);
            assert_eq!(vs[3].pos, [26.0, 36.0, 1.0]);
            assert_eq!(vs[4], vs[2]);
            assert_eq!(vs[5], vs[1]);
        } else {
            panic!("expected TlVertex buffer");
        }
    }

    #[test]
    fn draw_sprite_0x182f0_selects_material_alpha_blend_modes_and_emits_strip() {
        let mut ctx = DebugDrawContext::default();
        let mat_add = DebugSpriteMaterial {
            diffuse: [1.0, 1.0, 1.0],
            flags: crate::render_clip::MATF_ADD_MODE,
            emissive_nonzero: false,
            has_texture: true,
        };
        // No camera -> no-op.
        driver_draw_sprite(&mut ctx, [0.0; 3], &mat_add, 0, 2.0).unwrap();
        assert!(ctx.commands().is_empty());

        ctx.camera_matrix = Some(sample_camera());
        ctx.sprite_texture_id = 99;
        driver_draw_sprite(&mut ctx, [1.0, 2.0, 3.0], &mat_add, 0, 2.0).unwrap();
        let c0 = &ctx.commands()[0];
        assert_eq!(c0.primitive, DebugPrimitiveType::TriangleStrip);
        assert_eq!(c0.primitive_count, 2);
        assert_eq!(c0.alpha_state, ALPHASTATE_BLEND);
        assert_eq!(c0.blend_state, BLENDSTATE_ADD_ALPHA);
        assert_eq!(c0.texture_stage0, Some(99));
        if let DebugVertexBuffer::LVertex(ref vs) = c0.vertices {
            assert_eq!(vs.len(), 4);
            assert_eq!(vs[0].pos, [-1.0, -1.0, 0.0]);
            assert_eq!(vs[0].uv, [0.001, 0.999]);
            assert_eq!(vs[3].pos, [1.0, 1.0, 0.0]);
            assert_eq!(vs[3].uv, [0.999, 0.001]);
        } else {
            panic!("expected LVertex buffer");
        }

        // TXT_ALPHA without emissive -> BLEND + ALPHA; with emissive -> BLEND + ADD_ALPHA.
        let mat_txt = DebugSpriteMaterial {
            diffuse: [1.0; 3],
            flags: crate::render_clip::MATF_TXT_ALPHA,
            emissive_nonzero: false,
            has_texture: false,
        };
        driver_draw_sprite(&mut ctx, [0.0; 3], &mat_txt, 0, 4.0).unwrap();
        assert_eq!(ctx.commands()[1].blend_state, BLENDSTATE_ALPHA);
        assert_eq!(ctx.commands()[1].texture_stage0, None);

        let mat_txt_emissive = DebugSpriteMaterial {
            diffuse: [1.0; 3],
            flags: crate::render_clip::MATF_TXT_ALPHA,
            emissive_nonzero: true,
            has_texture: false,
        };
        driver_draw_sprite(&mut ctx, [0.0; 3], &mat_txt_emissive, 0, 4.0).unwrap();
        assert_eq!(ctx.commands()[2].blend_state, BLENDSTATE_ADD_ALPHA);

        let mat_ckey = DebugSpriteMaterial {
            diffuse: [1.0; 3],
            flags: crate::render_clip::MATF_CKEY_ALPHA,
            emissive_nonzero: false,
            has_texture: false,
        };
        driver_draw_sprite(&mut ctx, [0.0; 3], &mat_ckey, 0, 4.0).unwrap();
        assert_eq!(ctx.commands()[3].alpha_state, ALPHASTATE_TEST);
    }

    #[test]
    fn draw_box_0x186a0_skips_invalid_bbox_and_delegates_fill_and_wireframe() {
        let mut ctx = DebugDrawContext::default();
        // Invalid bbox (min.x > max.x) is a silent no-op.
        driver_draw_box(
            &mut ctx,
            [2.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            Some([1.0, 0.0, 0.0]),
            Some([0.0, 1.0, 0.0]),
            0x8040,
        )
        .unwrap();
        assert!(ctx.commands().is_empty());

        driver_draw_box(
            &mut ctx,
            [0.0, 0.0, 0.0],
            [1.0, 2.0, 3.0],
            Some([1.0, 0.0, 0.0]),
            Some([0.0, 1.0, 0.0]),
            0x4080,
        )
        .unwrap();
        assert_eq!(ctx.commands().len(), 2);
        // Fill first (36 indices = 12 triangles), transparency byte = 0x80.
        assert_eq!(
            ctx.commands()[0].primitive,
            DebugPrimitiveType::TriangleList
        );
        assert_eq!(ctx.commands()[0].primitive_count, 12);
        assert_eq!(
            ctx.commands()[0].indices.as_deref(),
            Some(BOX_FILL_INDICES.as_slice())
        );
        // Wireframe second (24 indices = 12 edges), transparency byte = 0x40 (alpha >> 8).
        assert_eq!(ctx.commands()[1].primitive, DebugPrimitiveType::LineList);
        assert_eq!(ctx.commands()[1].primitive_count, 12);
        assert_eq!(
            ctx.commands()[1].indices.as_deref(),
            Some(BOX_LINE_INDICES.as_slice())
        );
    }

    #[test]
    fn draw_sphere_0x18cc0_scales_translates_postmultiplies_world_and_emits_48_lines() {
        let mut ctx = DebugDrawContext::default();
        let world = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [10.0, 20.0, 30.0, 1.0],
        ];
        // radius <= 0 is a no-op.
        driver_draw_sphere(&mut ctx, world, [1.0, 2.0, 3.0], 0.0, [1.0; 3], 0).unwrap();
        assert!(ctx.commands().is_empty());

        driver_draw_sphere(
            &mut ctx,
            world,
            [1.0, 2.0, 3.0],
            2.5,
            [0.5, 0.5, 1.0],
            0x2000,
        )
        .unwrap();
        assert_eq!(ctx.commands().len(), 1);
        let cmd = &ctx.commands()[0];
        assert_eq!(cmd.primitive, DebugPrimitiveType::LineList);
        assert_eq!(cmd.primitive_count, 48);
        assert_eq!(cmd.indices.as_deref(), Some(VOLUME_BALL_INDICES.as_slice()));
        // Combined world matrix has diagonal 2.5 and translation (11, 22, 33).
        assert_eq!(cmd.world_matrix[0][0], 2.5);
        assert_eq!(cmd.world_matrix[1][1], 2.5);
        assert_eq!(cmd.world_matrix[2][2], 2.5);
        assert_eq!(cmd.world_matrix[3], [11.0, 22.0, 33.0, 1.0]);
    }
}
