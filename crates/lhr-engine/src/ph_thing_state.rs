//! `C_PhThing` (the physical things, 0x38c bytes; mafia-re c894500
//! game/actors/C_PhThings.h:123-222 names the members) as typed state, with
//! the arithmetic of its constructor, `Init`, `InitBox` and `InitWheel`.
//! The sequenced bodies over the actor world, the arena and the collision
//! owner are in `actor_world` (`ph_thing_game_init.rs`).
//!
//! Game.exe 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! - `C_PhThing::C_PhThing` GAME 0x459e90 (mafia-re c894500
//!   game/actors/C_PhThings.cpp:20-37, 100%; read with llvm-objdump: the base constructor, `coll` (+0xb8, 0x12 dwords)
//!   zeroed, `surr_acts` empty, then the defaults below);
//! - `C_PhThing::Init` GAME 0x459fd0 (mafia-re c894500
//!   game/actors/C_PhThings.cpp:44-63, 100%);
//! - `C_PhThing::InitWheel` GAME 0x45ed30 (mafia-re c894500
//!   game/actors/C_PhThings.cpp:787-805, 100%);
//! - `C_PhThing::InitBox` GAME 0x45ee90 (mafia-re c894500
//!   game/actors/C_PhThings.cpp:807-879, 96.08%;
//!   read on the binary, REA
//!   ev_6079ee90f34c2549a77aa805dad492cfa45a43ac8faf80bc6614e7e93e5c6ddb and
//!   llvm-objdump).
//!
//! InitBox on the binary differs from mafia-re's source in its arithmetic:
//! the box ratios are `a * (1/b)`, a true `a / c`, and `c * (1/b)` (one
//! reciprocal of `b` kept), and every division by three is a product with
//! the binary32 third at 0x62359c (0x3eaaaaab). Precision policy: every
//! x87 operation rounds to binary32 (the game's PC24 mode) through
//! [`native_precision`]; the extended exponent range is not modeled.
//! Comparisons are ordered: an unordered (NaN) ratio is neither above 2 nor
//! below .5, so any NaN edge takes the cubic arm, as the `fnstsw` masks
//! select.
//!
//! The state is built from the actor's untouched allocation bytes (the
//! storage adapter below reads the members this module models at their PC
//! offsets, once), then the constructor's stores. The live actor world
//! resolves the scoped references in each body's surrounding actors.
#![forbid(unsafe_code)]

use crate::game_collision::{DynamicCollisionKey, DynamicCollisionObject};
use crate::native_precision::{add, div, mul, sqrt, sub};
use crate::native_transform::SMatrix;
use crate::script_scheduler::FrameReferenceId;

/// `C_PhThing::thing_type` of a wheel and of a box (mafia-re c894500
/// game/actors/C_PhThings.h:29-30; the names are mafia-re's).
pub const PHTHING_WHEEL: u32 = 1;
pub const PHTHING_BOX: u32 = 2;
/// `PHTHING_BOX_POINTS`: eight corners and six face centres.
pub const PHTHING_BOX_POINTS: usize = 14;

/// GAME 0x62359c, the binary32 InitBox multiplies by in place of `/ 3`.
const THIRD: f32 = f32::from_bits(0x3eaa_aaab);

/// The hit sound's frame (`sound`, +0x338).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhThingSound {
    /// No ported function has written the word since the allocation, which
    /// held this nonzero value.
    Unwritten(u32),
    /// NULL.
    Null,
    /// A sound frame this thing created and holds a reference to.
    Frame(FrameReferenceId),
}

/// `S_THING_BOX` (mafia-re c894500 game/actors/C_PhThings.h:9-14).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThingBox {
    pub weight: f32,
    pub velocity: [f32; 3],
    pub friction: f32,
}

/// `S_THING_WHEEL` (mafia-re c894500 game/actors/C_PhThings.h:18-26).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThingWheel {
    pub radius: f32,
    pub width: f32,
    pub weight: f32,
    pub velocity: [f32; 3],
    pub friction: f32,
    pub rolling_friction: f32,
}

/// Which arm of InitBox's inertia ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BoxInertiaArm {
    /// No ratio of the padded edges above 2 or below .5: one value.
    Cubic,
    /// The longest padded edge is `a` (x), `b` (y) or `c` (z).
    LongestX,
    LongestY,
    LongestZ,
}

/// The arm `GameInit`'s sphere radius took.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SphereRadiusArm {
    /// `IsMrgZeroLess`: the bits below 0x322bcc77 (signed).
    Zero,
    /// Within 1e-8 (double) of one.
    Unit,
    Sqrt,
}

/// A live contact in C_PhThing::surr_acts, shared by scene and temporary
/// boxes (mafia-re 2a0d9f5 game/actors/C_PhThings.h:222).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SurroundingActor {
    pub(crate) actor: crate::script_scheduler::ActorReferenceId,
    pub(crate) position: [f32; 3],
    pub(crate) remaining_ms: i32,
}

/// The physical thing's members (mafia-re c894500
/// game/actors/C_PhThings.h:123-222 names and offsets).
#[derive(Clone, Debug, PartialEq)]
pub struct PhThingState {
    /// +0x70, `PHTHING_*`; 0 from the constructor.
    pub thing_type: u32,
    /// +0x74 and +0x75.
    pub test_all_points: u8,
    pub wake_resets_rest: u8,
    /// +0x76 and +0x78.
    pub has_center_offset: u8,
    pub center_offset: [f32; 3],
    /// +0x84, +0x90, +0x9c.
    pub center: [f32; 3],
    pub rest_pos: [f32; 3],
    pub still_time: u32,
    /// +0xa0, +0xac: the world matrix's first two rows.
    pub dir_x: [f32; 3],
    pub dir_y: [f32; 3],
    /// +0xb8.
    pub coll: DynamicCollisionObject,
    /// +0x100.
    pub contact_normal: [f32; 3],
    /// +0x10c, +0x14c, +0x18c, +0x1cc.
    pub matrix: SMatrix,
    pub inv_matrix: SMatrix,
    pub rot_matrix: SMatrix,
    pub inv_rot_matrix: SMatrix,
    /// +0x20c .. +0x264.
    pub max_step: f32,
    pub weight: f32,
    pub inv_inertia: [f32; 3],
    pub velocity: [f32; 3],
    pub rot_velocity: [f32; 3],
    pub friction: f32,
    pub bounce: f32,
    pub contact_reach: f32,
    pub stiffness: f32,
    pub gravity_force: [f32; 3],
    pub gravity: f32,
    pub unknown_258: f32,
    pub width: f32,
    pub radius: f32,
    pub rolling_friction: f32,
    /// +0x268.
    pub box_points: [[f32; 3]; PHTHING_BOX_POINTS],
    /// +0x310, +0x314, +0x318, +0x324.
    pub contact_mask: u16,
    pub spring_force: f32,
    pub contact_pos: [f32; 3],
    pub contact_dist: f32,
    /// +0x32c .. +0x338.
    pub rest_time: f32,
    pub rest_limit: f32,
    pub time_scale: f32,
    pub sound: PhThingSound,
    /// +0x33c.
    pub hit_point: [f32; 3],
    /// +0x348, +0x34c: indices, -1 for none.
    pub hit_sound: i32,
    pub material: i32,
    /// +0x350 .. +0x378.
    pub contact_materials: [u16; PHTHING_BOX_POINTS],
    pub hit_index: u16,
    pub hit_impulse: f32,
    pub hit_sound_time: u32,
    pub hit_sound_restart: u8,
    pub(crate) surrounding: Vec<SurroundingActor>,
}

/// Reads of the untouched allocation (the storage adapter).
struct Allocation<'a>(&'a [u8]);
impl Allocation<'_> {
    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    fn float(&self, at: usize) -> f32 {
        f32::from_bits(self.word(at))
    }
    fn vector(&self, at: usize) -> [f32; 3] {
        [self.float(at), self.float(at + 4), self.float(at + 8)]
    }
    fn matrix(&self, at: usize) -> SMatrix {
        SMatrix {
            elements: std::array::from_fn(|i| self.float(at + 4 * i)),
        }
    }
    fn half(&self, at: usize) -> u16 {
        u16::from_le_bytes(self.0[at..at + 2].try_into().unwrap())
    }
}

/// `(x*x + y*y) + z*z` (`velocity.Square()` as InitBox, InitWheel and
/// GameInit compute it).
pub fn velocity_square(v: [f32; 3]) -> f32 {
    add(add(mul(v[0], v[0]), mul(v[1], v[1])), mul(v[2], v[2]))
}

/// `(y*y + z*z) + x*x` (`S_vector::Square` of a bound box corner as
/// GameInit computes it, 0x45a266-0x45a29c).
fn corner_square(v: [f32; 3]) -> f32 {
    add(add(mul(v[1], v[1]), mul(v[2], v[2])), mul(v[0], v[0]))
}

/// GameInit's sphere radius around the frame's box: the larger square of
/// the two corners (`max > min ? max : min`), then zero, one or its root.
pub fn bound_sphere_radius(bbox: [[f32; 3]; 2]) -> (f32, SphereRadiusArm) {
    let low = corner_square(bbox[0]);
    let high = corner_square(bbox[1]);
    let square = if high > low { high } else { low };
    if (square.to_bits() as i32) < 0x322b_cc77 {
        (0.0, SphereRadiusArm::Zero)
    } else if f64::from(sub(square, 1.0).abs()) < 1e-8 {
        (1.0, SphereRadiusArm::Unit)
    } else {
        (sqrt(square), SphereRadiusArm::Sqrt)
    }
}

/// InitBox's padded edges `a`, `b`, `c`: the box's size per axis
/// (`max - min`) plus .05 (GAME 0x6234e0), each binary32.
pub fn box_padded_edges(bbox: [[f32; 3]; 2]) -> [f32; 3] {
    let pad = f32::from_bits(0x3d4c_cccd);
    std::array::from_fn(|axis| add(sub(bbox[1][axis], bbox[0][axis]), pad))
}

/// The inverse inertia InitBox derives from the padded edges `a`, `b`, `c`
/// (x, y, z, each `+ .05`) and the weight, in binary order (see the module
/// docs).
pub fn box_inverse_inertia(a: f32, b: f32, c: f32, weight: f32) -> ([f32; 3], BoxInertiaArm) {
    let outside = |ratio: f32| ratio > 2.0 || ratio < 0.5;
    let inv_b = div(1.0, b);
    let cubic = !outside(mul(inv_b, a)) && !outside(div(a, c)) && !outside(mul(inv_b, c));
    if cubic {
        let average = mul(add(add(c, b), a), THIRD);
        let k = div(1.0, mul(mul(mul(average, average), weight), THIRD));
        return ([k; 3], BoxInertiaArm::Cubic);
    }
    let longest = |edge: f32| {
        let square = mul(edge, edge);
        (square, div(1.0, mul(mul(square, weight), THIRD)))
    };
    // `(square / other²) * k`: fdiv, then fmul by k.
    let along = |square: f32, k: f32, other: f32| mul(div(square, mul(other, other)), k);
    let longest_z = || {
        let (cc, k) = longest(c);
        let other = if b > a { b } else { a };
        ([k, k, along(cc, k, other)], BoxInertiaArm::LongestZ)
    };
    if a > b {
        if a > c {
            let (aa, k) = longest(a);
            let other = if b > c { b } else { c };
            ([along(aa, k, other), k, k], BoxInertiaArm::LongestX)
        } else {
            longest_z()
        }
    } else if b > c {
        let (bb, k) = longest(b);
        let other = if a > c { a } else { c };
        ([k, along(bb, k, other), k], BoxInertiaArm::LongestY)
    } else {
        longest_z()
    }
}

/// `S_vector(0, -1, 0) * weight * gravity`: `((0 * w) * g, (-1 * w) * g,
/// (0 * w) * g)`, the zero product kept with its sign.
fn weight_force(weight: f32, gravity: f32) -> [f32; 3] {
    let zero = mul(weight, 0.0);
    [
        mul(zero, gravity),
        mul(mul(weight, -1.0), gravity),
        mul(zero, gravity),
    ]
}

impl PhThingState {
    /// GAME 0x459e90 `C_PhThing::C_PhThing` over the untouched allocation
    /// (at least 0x38c bytes): the members it does not store keep the bytes
    /// they had.
    pub fn construct(allocation: &[u8], key: DynamicCollisionKey) -> Self {
        assert!(allocation.len() >= 0x38c, "C_PhThing allocation");
        let a = Allocation(allocation);
        let sound = match a.word(0x338) {
            0 => PhThingSound::Null,
            word => PhThingSound::Unwritten(word),
        };
        Self {
            thing_type: 0,
            test_all_points: allocation[0x74],
            wake_resets_rest: allocation[0x75],
            has_center_offset: 0,
            center_offset: [0.0; 3],
            center: a.vector(0x84),
            rest_pos: a.vector(0x90),
            still_time: a.word(0x9c),
            dir_x: a.vector(0xa0),
            dir_y: a.vector(0xac),
            coll: DynamicCollisionObject::zeroed(key),
            contact_normal: [0.0, 1.0, 0.0],
            matrix: a.matrix(0x10c),
            inv_matrix: a.matrix(0x14c),
            rot_matrix: a.matrix(0x18c),
            inv_rot_matrix: a.matrix(0x1cc),
            max_step: f32::from_bits(0x3ce5_6042),
            weight: a.float(0x210),
            inv_inertia: a.vector(0x214),
            velocity: [0.0; 3],
            rot_velocity: [0.0; 3],
            friction: a.float(0x238),
            bounce: a.float(0x23c),
            contact_reach: a.float(0x240),
            stiffness: a.float(0x244),
            gravity_force: a.vector(0x248),
            gravity: 10.0,
            unknown_258: a.float(0x258),
            width: 0.0,
            radius: 0.0,
            rolling_friction: a.float(0x264),
            box_points: std::array::from_fn(|i| a.vector(0x268 + 12 * i)),
            contact_mask: a.half(0x310),
            spring_force: a.float(0x314),
            contact_pos: a.vector(0x318),
            contact_dist: a.float(0x324),
            rest_time: a.float(0x32c),
            rest_limit: a.float(0x330),
            time_scale: a.float(0x334),
            sound,
            hit_point: a.vector(0x33c),
            hit_sound: -1,
            material: -1,
            contact_materials: std::array::from_fn(|i| a.half(0x350 + 2 * i)),
            hit_index: a.half(0x36c),
            hit_impulse: a.float(0x370),
            hit_sound_time: a.word(0x374),
            hit_sound_restart: 1,
            surrounding: Vec::new(),
        }
    }

    /// The matrices `Init` and `GameInit` take from the frame's world
    /// matrix: `matrix`, its `Invert`ed copy (`S_matrix::Inverse`, LS3DF
    /// 0x2d0b0, the identity for a singular matrix), both again without the
    /// translation row, and the first two rows as `dir_x`, `dir_y`. Returns
    /// the third row (the actor's `dir`). A matrix outside the inverse's
    /// host domain refuses before any store.
    pub fn take_world_matrix(&mut self, world: SMatrix) -> Result<[f32; 3], String> {
        self.refresh_box_matrices(world)?;
        let row = |i: usize| -> [f32; 3] { world.elements[4 * i..4 * i + 3].try_into().unwrap() };
        self.dir_x = row(0);
        self.dir_y = row(1);
        Ok(row(2))
    }

    pub(crate) fn refresh_box_matrices(&mut self, world: SMatrix) -> Result<(), String> {
        let (inverse, _) = world
            .inverse()
            .map_err(|_| "C_PhThing matrix Invert outside the host numeric domain".to_string())?;
        self.matrix = world;
        self.inv_matrix = inverse;
        self.rot_matrix = world;
        self.rot_matrix.elements[12..15].fill(0.0);
        self.inv_rot_matrix = inverse;
        self.inv_rot_matrix.elements[12..15].fill(0.0);
        Ok(())
    }

    /// GAME 0x45ed30 `C_PhThing::InitWheel`, in binary order: weight,
    /// radius, width; the inverse inertia `1 / (((r*r) * w) * .5)` on every
    /// axis; the velocity, and `set_inactive` (SetActState(INACTIVE)) when
    /// its square is below 1e-5; the friction, the weight's force, the
    /// rolling friction, `contact_reach` .03, `bounce` 1.05, `thing_type`
    /// wheel, `stiffness` `(g * w) * 37.03704`. A refused `set_inactive`
    /// keeps the stores before it.
    pub fn init_wheel(
        &mut self,
        wheel: ThingWheel,
        set_inactive: &mut dyn FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        self.weight = wheel.weight;
        self.radius = wheel.radius;
        self.width = wheel.width;
        let k = div(
            1.0,
            mul(mul(mul(self.radius, self.radius), self.weight), 0.5),
        );
        self.inv_inertia = [k; 3];
        self.velocity = wheel.velocity;
        if velocity_square(self.velocity) < f32::from_bits(0x3727_c5ac) {
            set_inactive()?;
        }
        self.friction = wheel.friction;
        self.gravity_force = weight_force(self.weight, self.gravity);
        self.rolling_friction = wheel.rolling_friction;
        self.contact_reach = f32::from_bits(0x3cf5_c28f);
        self.bounce = f32::from_bits(0x3f86_6666);
        self.thing_type = PHTHING_WHEEL;
        self.stiffness = mul(mul(self.gravity, self.weight), f32::from_bits(0x4214_25ee));
        Ok(())
    }

    /// GAME 0x45ee90 `C_PhThing::InitBox`, in binary order: weight,
    /// friction, velocity, `set_inactive` when the velocity's square is below
    /// 1e-5; then the frame's hierarchy bound box (`bbox`, after the
    /// SetActState), the centre offset, the inverse inertia (see
    /// [`box_inverse_inertia`]), the fourteen box points, the weight's force,
    /// `bounce` 1.01, `contact_reach` .04, `thing_type` box, `stiffness`
    /// `(g * w) * 12.5` and `unknown_258` `w * 4`. A refusal keeps the
    /// stores before it. Returns the inertia arm.
    pub fn init_box(
        &mut self,
        thing: ThingBox,
        set_inactive: &mut dyn FnMut() -> Result<(), String>,
        bbox: &mut dyn FnMut() -> Result<[[f32; 3]; 2], String>,
    ) -> Result<BoxInertiaArm, String> {
        self.weight = thing.weight;
        self.friction = thing.friction;
        self.velocity = thing.velocity;
        if velocity_square(self.velocity) < f32::from_bits(0x3727_c5ac) {
            set_inactive()?;
        }
        let [min, max] = bbox()?;
        let size = [
            sub(max[0], min[0]),
            sub(max[1], min[1]),
            sub(max[2], min[2]),
        ];
        let middle = |axis: usize| add(mul(size[axis], 0.5), min[axis]);
        self.has_center_offset = 1;
        self.center_offset = [middle(0), middle(1), middle(2)];
        let [a, b, c] = box_padded_edges([min, max]);
        let (inertia, arm) = box_inverse_inertia(a, b, c, self.weight);
        self.inv_inertia = inertia;
        let (mx, my, mz) = (middle(0), middle(1), middle(2));
        self.box_points = [
            min,
            [min[0], min[1], max[2]],
            [max[0], min[1], max[2]],
            [max[0], min[1], min[2]],
            max,
            [min[0], max[1], min[2]],
            [min[0], max[1], max[2]],
            [max[0], max[1], min[2]],
            [mx, my, min[2]],
            [mx, my, max[2]],
            [mx, min[1], mz],
            [mx, max[1], mz],
            [min[0], my, mz],
            [max[0], my, mz],
        ];
        self.gravity_force = weight_force(self.weight, self.gravity);
        self.bounce = f32::from_bits(0x3f81_47ae);
        self.contact_reach = f32::from_bits(0x3d23_d70a);
        self.thing_type = PHTHING_BOX;
        self.stiffness = mul(mul(self.gravity, self.weight), 12.5);
        self.unknown_258 = mul(self.weight, 4.0);
        Ok(arm)
    }

    /// `center`: `center_offset * matrix` (`S_vector::operator*(S_matrix)`,
    /// LS3DF 0x2e980) with an offset, else `pos`.
    pub fn place_center(&mut self, pos: [f32; 3]) {
        self.center = if self.has_center_offset != 0 {
            self.matrix.transform_point(self.center_offset)
        } else {
            pos
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_scheduler::ActorReferenceId;

    fn key() -> DynamicCollisionKey {
        DynamicCollisionKey::Actor {
            actor: ActorReferenceId::from_existing(0x40),
            slot: 0,
        }
    }

    fn constructed(fill: u8) -> PhThingState {
        PhThingState::construct(&[fill; 0x38c], key())
    }

    #[test]
    fn constructor_stores_its_defaults_and_keeps_the_rest_of_the_allocation() {
        let state = constructed(0xa5);
        assert_eq!(state.thing_type, 0);
        assert_eq!((state.width, state.radius), (0.0, 0.0));
        assert_eq!(state.gravity, 10.0);
        assert_eq!(state.max_step.to_bits(), 0x3ce5_6042);
        assert_eq!(state.velocity, [0.0; 3]);
        assert_eq!(state.rot_velocity, [0.0; 3]);
        assert_eq!(state.contact_normal, [0.0, 1.0, 0.0]);
        assert_eq!(state.has_center_offset, 0);
        assert_eq!(state.center_offset, [0.0; 3]);
        assert_eq!((state.hit_sound, state.material), (-1, -1));
        assert_eq!(state.hit_sound_restart, 1);
        assert_eq!(state.coll, DynamicCollisionObject::zeroed(key()));
        // Not stored by the constructor: the allocation's bytes.
        assert_eq!(state.weight.to_bits(), 0xa5a5_a5a5);
        assert_eq!(state.wake_resets_rest, 0xa5);
        assert_eq!(state.sound, PhThingSound::Unwritten(0xa5a5_a5a5));
        assert_eq!(constructed(0).sound, PhThingSound::Null);
    }

    // Expected bits from an independent float32 script (every operation
    // rounded to binary32), not from this code. Each input is one where the
    // binary's spelling (`a * (1/b)`, `* third`) and a true division by `b`
    // or by three give different bits or a different arm.
    #[test]
    fn box_inertia_follows_the_binary_reciprocal_and_third_products() {
        let bits = |(k, arm): ([f32; 3], BoxInertiaArm)| (k.map(f32::to_bits), arm);
        // A true `/ 3` would give 0x3d3fe263.
        assert_eq!(
            bits(box_inverse_inertia(2.85, 2.05, 2.73, 9.9)),
            ([0x3d3f_e262; 3], BoxInertiaArm::Cubic)
        );
        // A true `/ 3` would give [0x3e04fa8e, 0x3ced549a, 0x3ced549a].
        assert_eq!(
            bits(box_inverse_inertia(2.71, 1.11, 1.28, 14.1)),
            (
                [0x3e04_fa8d, 0x3ced_5499, 0x3ced_5499],
                BoxInertiaArm::LongestX
            )
        );
        // `c * (1/b)` falls below .5 where `c / b` is .5: not cubic.
        assert_eq!(
            bits(box_inverse_inertia(1.15, 1.82, 0.91, 54.0)),
            (
                [0x3c89_656c, 0x3d2c_1090, 0x3c89_656c],
                BoxInertiaArm::LongestY
            )
        );
        assert_eq!(
            bits(box_inverse_inertia(1.11, 2.71, 1.28, 14.1)),
            (
                [0x3ced_5499, 0x3e04_fa8d, 0x3ced_5499],
                BoxInertiaArm::LongestY
            )
        );
        assert_eq!(
            bits(box_inverse_inertia(1.28, 1.11, 2.71, 14.1)),
            (
                [0x3ced_5499, 0x3ced_5499, 0x3e04_fa8d],
                BoxInertiaArm::LongestZ
            )
        );
        // The x arm takes b when b > c, the z arm b when b > a: 3 / (b² w)
        // either way (c or a there would give another value).
        assert_eq!(
            bits(box_inverse_inertia(3.05, 1.28, 1.11, 14.1)),
            (
                [0x3e04_fa8d, 0x3cbb_5ddf, 0x3cbb_5ddf],
                BoxInertiaArm::LongestX
            )
        );
        assert_eq!(
            bits(box_inverse_inertia(1.11, 1.28, 2.71, 14.1)),
            (
                [0x3ced_5499, 0x3ced_5499, 0x3e04_fa8d],
                BoxInertiaArm::LongestZ
            )
        );
        // a > b but not a > c: the z arm.
        assert_eq!(
            box_inverse_inertia(3.05, 0.65, 3.05, 12.0).1,
            BoxInertiaArm::LongestZ
        );
        // An unordered ratio takes the cubic arm.
        assert_eq!(
            box_inverse_inertia(f32::NAN, 1.0, 1.0, 1.0).1,
            BoxInertiaArm::Cubic
        );
    }

    #[test]
    fn world_matrix_rows_and_inverse_fill_the_four_matrices() {
        // Rows: x axis (0, 0, -2), y axis (0, 1, 0), z axis (1, 0, 0),
        // translation (3, 4, 5). Its inverse by hand: the rows (0, 0, 1),
        // (0, 1, 0), (-0.5, 0, 0) and the translation -(t * A^-1) =
        // (2.5, -4, -3), all exact in binary32.
        let world = SMatrix {
            elements: [
                0.0, 0.0, -2.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                1.0, 0.0, 0.0, 0.0, //
                3.0, 4.0, 5.0, 1.0,
            ],
        };
        let inverse = [
            0.0, 0.0, 1.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            -0.5, 0.0, 0.0, 0.0, //
            2.5, -4.0, -3.0, 1.0,
        ];
        let mut state = constructed(0xa5);
        let dir = state.take_world_matrix(world).unwrap();
        assert_eq!(dir, [1.0, 0.0, 0.0]);
        assert_eq!(state.dir_x, [0.0, 0.0, -2.0]);
        assert_eq!(state.dir_y, [0.0, 1.0, 0.0]);
        assert_eq!(
            state.matrix.elements.map(f32::to_bits),
            world.elements.map(f32::to_bits)
        );
        // Values compare (a zero's sign is the inverse's own).
        assert_eq!(state.inv_matrix.elements, inverse);
        let mut rot = world.elements;
        rot[12..15].fill(0.0);
        assert_eq!(
            state.rot_matrix.elements.map(f32::to_bits),
            rot.map(f32::to_bits)
        );
        let mut inv_rot = inverse;
        inv_rot[12..15].fill(0.0);
        assert_eq!(state.inv_rot_matrix.elements, inv_rot);
        // A singular matrix inverts to the identity (S_matrix::Inverse's
        // fallback); the other three still take the matrix.
        let mut singular = world;
        singular.elements[0..3].fill(0.0);
        state.take_world_matrix(singular).unwrap();
        assert_eq!(state.inv_matrix.elements, SMatrix::identity().elements);
        assert_eq!(state.dir_x, [0.0; 3]);
        // The centre goes through the matrix only with an offset.
        state.matrix = world;
        state.has_center_offset = 1;
        state.center_offset = [0.5, 0.25, 2.0];
        state.place_center([9.0; 3]);
        assert_eq!(state.center, [5.0, 4.25, 4.0]);
        state.has_center_offset = 0;
        state.place_center([9.0; 3]);
        assert_eq!(state.center, [9.0; 3]);
    }

    #[test]
    fn sphere_radius_takes_the_larger_corner_and_its_three_arms() {
        let (r, arm) = bound_sphere_radius([[-1.0, -2.0, -2.0], [0.5, 0.5, 0.5]]);
        assert_eq!((r, arm), (3.0, SphereRadiusArm::Sqrt));
        let (r, arm) = bound_sphere_radius([[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        assert_eq!((r, arm), (1.0, SphereRadiusArm::Unit));
        let (r, arm) = bound_sphere_radius([[0.0; 3], [1e-5, 0.0, 0.0]]);
        assert_eq!((r, arm), (0.0, SphereRadiusArm::Zero));
        // NaN in the max corner: `high > low` is false, the min corner's.
        let (r, _) = bound_sphere_radius([[0.0, 2.0, 0.0], [f32::NAN, 0.0, 0.0]]);
        assert_eq!(r, 2.0);
    }

    #[test]
    fn init_wheel_stores_in_binary_order_and_sets_inactive_when_still() {
        let mut state = constructed(0);
        let mut calls = 0;
        state
            .init_wheel(
                ThingWheel {
                    radius: 0.4,
                    width: 0.2,
                    weight: 15.0,
                    velocity: [0.0; 3],
                    friction: 0.5,
                    rolling_friction: 0.01,
                },
                &mut || {
                    calls += 1;
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(state.thing_type, PHTHING_WHEEL);
        assert_eq!(state.inv_inertia.map(f32::to_bits), [WHEEL_INERTIA_BITS; 3]);
        assert_eq!(state.gravity_force, [0.0, -150.0, 0.0]);
        assert_eq!(state.stiffness.to_bits(), WHEEL_STIFFNESS_BITS);
        assert_eq!(state.contact_reach.to_bits(), 0x3cf5_c28f);
        assert_eq!(state.bounce.to_bits(), 0x3f86_6666);
        // A moving wheel does not call it; a refusal keeps earlier stores.
        let mut moving = constructed(0);
        moving
            .init_wheel(
                ThingWheel {
                    radius: 1.0,
                    width: 1.0,
                    weight: 1.0,
                    velocity: [0.01, 0.0, 0.0],
                    friction: 0.5,
                    rolling_friction: 0.01,
                },
                &mut || Err("called".into()),
            )
            .unwrap();
        let mut refused = constructed(0);
        assert!(refused
            .init_wheel(
                ThingWheel {
                    radius: 1.0,
                    width: 2.0,
                    weight: 3.0,
                    velocity: [0.0; 3],
                    friction: 0.5,
                    rolling_friction: 0.01,
                },
                &mut || Err("refused".into()),
            )
            .is_err());
        assert_eq!((refused.weight, refused.width), (3.0, 2.0));
        assert_eq!(refused.thing_type, 0);
    }

    const WHEEL_INERTIA_BITS: u32 = 0x3f55_5555;
    const WHEEL_STIFFNESS_BITS: u32 = 0x45ad_9c73;

    #[test]
    fn init_box_sets_inactive_before_reading_the_bound_box() {
        let mut state = constructed(0);
        let mut order = Vec::new();
        let order_cell = std::cell::RefCell::new(&mut order);
        let error = state
            .init_box(
                ThingBox {
                    weight: 20.0,
                    velocity: [0.0; 3],
                    friction: 0.5,
                },
                &mut || {
                    order_cell.borrow_mut().push("SetActState");
                    Ok(())
                },
                &mut || {
                    order_cell.borrow_mut().push("GetHRBoundVolume");
                    Err("bounds refused".into())
                },
            )
            .unwrap_err();
        assert_eq!(error, "bounds refused");
        assert_eq!(order, vec!["SetActState", "GetHRBoundVolume"]);
        // The stores before the bound box stay; none after it ran.
        assert_eq!((state.weight, state.friction), (20.0, 0.5));
        assert_eq!(state.has_center_offset, 0);
        assert_eq!(state.thing_type, 0);
    }

    #[test]
    fn init_box_builds_points_centre_and_constants() {
        let mut state = constructed(0);
        let arm = state
            .init_box(
                ThingBox {
                    weight: 20.0,
                    velocity: [0.0; 3],
                    friction: 0.5,
                },
                &mut || Ok(()),
                &mut || Ok([[-0.5, 0.0, -0.25], [0.5, 0.8, 0.25]]),
            )
            .unwrap();
        assert_eq!(arm, BoxInertiaArm::Cubic);
        assert_eq!(state.inv_inertia.map(f32::to_bits), [BOX_INERTIA_BITS; 3]);
        assert_eq!(state.has_center_offset, 1);
        assert_eq!(state.center_offset.map(f32::to_bits), [0, 0x3ecc_cccd, 0]);
        assert_eq!(state.box_points[0], [-0.5, 0.0, -0.25]);
        assert_eq!(state.box_points[4], [0.5, 0.8, 0.25]);
        assert_eq!(state.box_points[7], [0.5, 0.8, -0.25]);
        assert_eq!(state.box_points[10].map(f32::to_bits), [0; 3]);
        assert_eq!(
            state.box_points[13].map(f32::to_bits),
            [0x3f00_0000, 0x3ecc_cccd, 0]
        );
        assert_eq!(state.thing_type, PHTHING_BOX);
        assert_eq!(state.gravity_force, [0.0, -200.0, 0.0]);
        assert_eq!(state.stiffness, 2500.0);
        assert_eq!(state.unknown_258, 80.0);
        assert_eq!(state.bounce.to_bits(), 0x3f81_47ae);
        assert_eq!(state.contact_reach.to_bits(), 0x3d23_d70a);
    }

    const BOX_INERTIA_BITS: u32 = 0x3e66_4dd3;
}
