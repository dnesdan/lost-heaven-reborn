//! Source-intake ownership for C_traffic_generator, not traffic spawning/AI.
//! Game SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27:
//! ctor RVA0x4d410, Init0x393a0, LoadData0x4d820, dtor0x4d4a0.
//! PS2 class naming and PC vtable623fa0 corroborate the class; member names
//! below are descriptive. Scalars retain source bits; no floating arithmetic.
#![forbid(unsafe_code)]
use crate::native_transform::SMatrix;
use crate::script_scheduler::ActorReferenceId;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Game-wide pedestrian density words, independent of generator instances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficGeneratorRatios {
    pub all_bits: u32,
    pub police_bits: u32,
}

impl Default for TrafficGeneratorRatios {
    fn default() -> Self {
        Self {
            all_bits: 1.0_f32.to_bits(),
            police_bits: 1.0_f32.to_bits(),
        }
    }
}

/// Explicit allocation seed for constructor-untouched scalar storage. No Default
/// is supplied: a host policy is not an observation of the original heap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficGeneratorSeed {
    pub bytes_71_73: [u8; 3],
    pub word_78: u32,
    pub words_80_84: [u32; 2],
    pub word_a4: u32,
    pub words_ac_b4: [u32; 3],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficBackingKind {
    RecordPointers,
    Record,
    Weights,
}
/// Owner/generation scoped native allocation lease, never a host pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficAllocationId {
    domain: u64,
    serial: u64,
    actor: ActorReferenceId,
    kind: TrafficBackingKind,
    bytes: u32,
}
impl TrafficAllocationId {
    pub fn actor(self) -> ActorReferenceId {
        self.actor
    }
    pub(crate) fn matches(
        self,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        bytes: u32,
    ) -> bool {
        self.actor == actor && self.kind == kind && self.bytes == bytes
    }
}
/// Heap boundary owns allocation leases; typed contents live only in the actor.
/// No anonymous byte-object or second copy of record/weight contents lives here.
pub struct TrafficHeap {
    domain: u64,
    next: u64,
    leases: BTreeMap<u64, (ActorReferenceId, TrafficBackingKind, u32)>,
}
impl Default for TrafficHeap {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let domain = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .expect("traffic heap identity exhausted");
        Self {
            domain,
            next: 0,
            leases: BTreeMap::new(),
        }
    }
}
impl TrafficHeap {
    pub fn allocate(
        &mut self,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        bytes: u32,
    ) -> Result<TrafficAllocationId, String> {
        let serial = self.next.checked_add(1).ok_or("traffic heap exhausted")?;
        self.next = serial;
        self.leases.insert(serial, (actor, kind, bytes));
        Ok(TrafficAllocationId {
            domain: self.domain,
            serial,
            actor,
            kind,
            bytes,
        })
    }
    pub fn free(
        &mut self,
        actor: ActorReferenceId,
        kind: TrafficBackingKind,
        allocation: Option<TrafficAllocationId>,
    ) -> Result<(), String> {
        let Some(id) = allocation else { return Ok(()) };
        if id.domain != self.domain
            || id.actor != actor
            || !self
                .leases
                .get(&id.serial)
                .is_some_and(|&(a, k, _)| a == actor && k == kind)
        {
            return Err("foreign or stale traffic allocation".into());
        }
        self.leases.remove(&id.serial);
        Ok(())
    }
    /// Terminal host cleanup removes only this actual heap's still-live leases.
    /// It calls no original free callback and cannot replay an uncertain free.
    pub fn discard_actor_host(&mut self, actor: ActorReferenceId) {
        self.leases.retain(|_, (owner, _, _)| *owner != actor);
    }
    pub fn live_allocations(&self) -> usize {
        self.leases.len()
    }
}
/// Each byte's initialization is explicit. Unknown malloc suffixes are not zero
/// and do not become typed numeric values until a reached read defines them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrafficWord([Option<u8>; 4]);
impl TrafficWord {
    pub(crate) fn unknown() -> Self {
        Self([None; 4])
    }
    pub fn bits(&self) -> Option<u32> {
        Some(u32::from_le_bytes([
            self.0[0]?, self.0[1]?, self.0[2]?, self.0[3]?,
        ]))
    }
    pub(crate) fn known(value: u32) -> Self {
        Self(value.to_le_bytes().map(Some))
    }
    pub(crate) fn destination(&mut self) -> &mut [Option<u8>] {
        &mut self.0
    }
}
#[derive(Debug)]
pub struct TrafficRecord {
    pub(crate) allocation: TrafficAllocationId,
    pub(crate) bytes: [Option<u8>; 17],
}
impl TrafficRecord {
    pub fn bytes(&self) -> &[Option<u8>; 17] {
        &self.bytes
    }
}
#[derive(Debug)]
pub enum TrafficRecordSlot {
    /// malloc pointer slot has not yet been written.
    Unknown,
    /// Native allocation returned NULL and that NULL was published.
    Null,
    Owned(TrafficRecord),
    /// Successful free removes ownership, not the native observed pointer bits.
    Released(TrafficAllocationId),
}
#[derive(Debug)]
pub struct TrafficPointerArray {
    pub(crate) allocation: TrafficAllocationId,
    pub(crate) records: Vec<TrafficRecordSlot>,
}
impl TrafficPointerArray {
    pub fn records(&self) -> &[TrafficRecordSlot] {
        &self.records
    }
}
#[derive(Debug)]
pub struct TrafficWeights {
    pub(crate) allocation: TrafficAllocationId,
    /// Serialized source words, not an ordinary object mirror.
    pub(crate) bytes: Vec<Option<u8>>,
}
impl TrafficWeights {
    pub fn bytes(&self) -> &[Option<u8>] {
        &self.bytes
    }
    pub fn word(&self, index: usize) -> Option<u32> {
        let bytes = self
            .bytes
            .get(index.checked_mul(4)?..index.checked_mul(4)?.checked_add(4)?)?;
        Some(u32::from_le_bytes([
            bytes[0]?, bytes[1]?, bytes[2]?, bytes[3]?,
        ]))
    }
}
#[derive(Debug)]
pub struct TrafficGeneratorState {
    pub(crate) enabled: [Option<u8>; 1],
    pub(crate) scalar_bits: [TrafficWord; 5],
    pub(crate) count: TrafficWord,
    pub(crate) total: TrafficWord,
    pub(crate) records: Option<TrafficPointerArray>,
    pub(crate) weights: Option<TrafficWeights>,
    /// Allocation completed before a failed pointer-slot publication.
    pub(crate) pending_record: Option<TrafficRecord>,
    pub(crate) base_destruction_entered: bool,
    heap_domain: Option<u64>,
    untouched: TrafficGeneratorSeed,
    /// The constructor's NULL `elements` (+0x7c); `elements` below holds
    /// the array GameInit allocates in its place.
    constructor_zero: u32,
    /// `elements` (+0x7c) once `GameInit` allocated it.
    pub(crate) elements: Option<Vec<crate::actor_world::TrafficElement>>,
    /// The members `GameInit` stored.
    pub(crate) game_init: crate::actor_world::TrafficGeneratorGameInit,
}
impl TrafficGeneratorState {
    pub(crate) fn construct(untouched: TrafficGeneratorSeed) -> Self {
        Self {
            enabled: [Some(1)],
            scalar_bits: [0x42c80000, 0x42c80000, 0x42480000, 0x42b40000, 0x42480000]
                .map(TrafficWord::known),
            count: TrafficWord::known(0),
            total: TrafficWord::known(10),
            records: None,
            weights: None,
            pending_record: None,
            base_destruction_entered: false,
            heap_domain: None,
            untouched,
            constructor_zero: 0,
            elements: None,
            game_init: Default::default(),
        }
    }
    pub fn enabled_byte(&self) -> Option<u8> {
        self.enabled[0]
    }
    pub fn scalar_bits(&self) -> &[TrafficWord; 5] {
        &self.scalar_bits
    }
    /// `max_dist` (+0x88, mafia-re c894500 game/ai/C_person_traffic.h:661),
    /// the second scalar: its pedestrians' `max_dist`.
    pub fn max_dist_bits(&self) -> Option<u32> {
        self.scalar_bits[1].bits()
    }
    pub fn count_bits(&self) -> Option<u32> {
        self.count.bits()
    }
    pub fn total_bits(&self) -> Option<u32> {
        self.total.bits()
    }
    pub fn records(&self) -> Option<&TrafficPointerArray> {
        self.records.as_ref()
    }
    pub fn weights(&self) -> Option<&TrafficWeights> {
        self.weights.as_ref()
    }
    pub fn untouched_seed(&self) -> &TrafficGeneratorSeed {
        &self.untouched
    }
    pub fn constructor_zero(&self) -> u32 {
        self.constructor_zero
    }
    /// The GameInit element array, when allocated.
    pub fn elements(&self) -> Option<&[crate::actor_world::TrafficElement]> {
        self.elements.as_deref()
    }
    pub fn game_init(&self) -> &crate::actor_world::TrafficGeneratorGameInit {
        &self.game_init
    }
    /// Bind to the actual heap and reject an alias of another live owned lease.
    pub(crate) fn admit_allocation(&mut self, id: TrafficAllocationId) -> bool {
        if self.heap_domain.is_some_and(|domain| domain != id.domain)
            || self.records.as_ref().is_some_and(|p| {
                p.allocation == id
                    || p.records.iter().any(
                        |slot| matches!(slot, TrafficRecordSlot::Owned(r) if r.allocation == id),
                    )
            })
            || self.weights.as_ref().is_some_and(|p| p.allocation == id)
            || self
                .pending_record
                .as_ref()
                .is_some_and(|p| p.allocation == id)
        {
            return false;
        }
        self.heap_domain = Some(id.domain);
        true
    }
}

/// Exclusively borrows the actual destination storage. A partial read must
/// write the reached prefix even if it returns Err or unwinds afterwards.
/// No reader callback reenters actor/world mutation while that borrow exists.
pub trait TrafficDataReader {
    fn read_bounded(&mut self, destination: &mut [Option<u8>]) -> Result<bool, String>;
    fn read_null_bounded(&mut self, _bytes: usize) -> Result<bool, String> {
        Err("traffic read reached a null allocation".into())
    }
}
/// Narrow C_chunk read boundary: declared chunk end and physical bytes are
/// distinct. Whole-field bound skips do not advance; physical short reads do.
pub struct TrafficChunkReader<'a> {
    bytes: &'a [u8],
    declared_end: usize,
    position: usize,
    readable: bool,
}
impl<'a> TrafficChunkReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self::with_declared_end(bytes, bytes.len())
    }
    pub fn with_declared_end(bytes: &'a [u8], declared_end: usize) -> Self {
        Self {
            bytes,
            declared_end,
            position: 0,
            readable: true,
        }
    }
    pub fn set_readable(&mut self, readable: bool) {
        self.readable = readable;
    }
    pub fn position(&self) -> usize {
        self.position
    }
    #[cfg(test)]
    pub(crate) fn set_position_for_test(&mut self, position: usize) {
        self.position = position;
    }
    fn admits_read(&self, wanted: usize) -> Result<bool, String> {
        if !self.readable {
            return Ok(false);
        }
        let end = u32::try_from(self.declared_end)
            .map_err(|_| "traffic chunk end outside PC32 domain")?;
        let position = u32::try_from(self.position)
            .map_err(|_| "traffic chunk position outside PC32 domain")?;
        let wanted = i32::try_from(wanted)
            .map_err(|_| "traffic chunk read size outside admitted positive PC32 domain")?;
        // SUB lastEnd, Tell; JS chooses zero, then signed CMP/JG at404dc9..d9.
        // Offsets may have the high bit; it is their wrapped difference which
        // supplies the signed remaining length, not host usize subtraction.
        let remaining = (end.wrapping_sub(position) as i32).max(0);
        Ok(wanted <= remaining)
    }
}
impl TrafficDataReader for TrafficChunkReader<'_> {
    fn read_null_bounded(&mut self, bytes: usize) -> Result<bool, String> {
        if !self.admits_read(bytes)? {
            Ok(false)
        } else {
            Err("traffic read reached a null allocation".into())
        }
    }
    fn read_bounded(&mut self, destination: &mut [Option<u8>]) -> Result<bool, String> {
        if !self.admits_read(destination.len())? {
            return Ok(false);
        }
        let available = self
            .bytes
            .len()
            .saturating_sub(self.position)
            .min(destination.len());
        for (dst, src) in destination
            .iter_mut()
            .zip(&self.bytes[self.position.min(self.bytes.len())..][..available])
        {
            *dst = Some(*src);
        }
        self.position += available;
        // C_chunk returns the actual dtaRead result as bool; LoadData ignores it.
        Ok(available == destination.len())
    }
}

/// Game-global traffic flags written by `C_game::Init` (mafia-re
/// game/ai/C_person_traffic.h: `enable_taxi_driver`, `player_in_taxi`,
/// `global_valid_scream`). Native statics start cleared; `Init` stores
/// false/false/true with two conditional edges: disabling an enabled taxi
/// driver first clears all wavers (`ZrusVsechnyMavajici` 0x44fd10,
/// unported), and a non-null car is model-checked before it counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficGameFlags {
    taxi_driver_enabled: bool,
    player_in_taxi: bool,
    valid_scream: bool,
}

/// Waver-clear boundary for disabling an enabled taxi driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficFlagsError {
    WaverClearUnsupported,
}

impl TrafficGameFlags {
    pub fn taxi_driver_enabled(self) -> bool {
        self.taxi_driver_enabled
    }

    pub fn player_in_taxi(self) -> bool {
        self.player_in_taxi
    }

    pub fn valid_scream(self) -> bool {
        self.valid_scream
    }

    /// Original `C_game::Init` stores: taxi driver off, no player taxi,
    /// screams valid. With the boot-cleared state the disable edge never
    /// fires; an enabled driver reports its waver-clear boundary instead
    /// of silently dropping it.
    pub fn apply_game_init(&mut self) -> Result<(), TrafficFlagsError> {
        self.set_taxi_driver_enabled(false)?;
        self.player_in_taxi = false;
        self.valid_scream = true;
        Ok(())
    }

    fn set_taxi_driver_enabled(&mut self, enabled: bool) -> Result<(), TrafficFlagsError> {
        if !enabled && self.taxi_driver_enabled {
            return Err(TrafficFlagsError::WaverClearUnsupported);
        }
        self.taxi_driver_enabled = enabled;
        Ok(())
    }

    /// Original `PlayerInTaxi(NULL)` call from `Init`: clears without any
    /// model check. A non-null car needs the taxi-model check first and
    /// stays an explicit boundary at the call site.
    pub fn clear_player_in_taxi(&mut self) {
        self.player_in_taxi = false;
    }
}

/// Game-global city-traffic visibility for SETCITYTRAFFICVISIBLE (mafia-re
/// 113b5b6 game/mission/C_program.cpp:5677, C_game::SetTrafficVisible GAME
/// 0x5a8470 STUB). The Rust flag records `p[0] != 0` for the future traffic
/// tick. Starts visible; the Init default is unevidenced and stays open. No
/// overlay entry; rides Process 0x6d3b0.
///
/// Known duplication: mafia-re c894500 game/mission/game.cpp:2731-2737
/// gives `SetTrafficVisible` a body that calls
/// `C_traffic_generator::SetVisible(visible)` (the `all_visible` that
/// [`TrafficGeneratorStatics`] owns and `C_game::Init` sets), then
/// `C_traffic_car::Scipni(!visible)` and `C_railway::salina_v_kine`. This
/// flag is a second model of that visibility, disconnected from the
/// session's statics; routing the script command to them (and to the
/// traffic-car and railway owners) is still open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CityTrafficVisibleState {
    visible: bool,
}
impl Default for CityTrafficVisibleState {
    fn default() -> Self {
        Self { visible: true }
    }
}
impl CityTrafficVisibleState {
    pub fn visible(self) -> bool {
        self.visible
    }
    /// Original `SetTrafficVisible(p[0] != 0)` store.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }
}

/// Pedestrian-generator runtime slice as a marker-only contract.
/// GAME RVAs 0x44e960/0x44ef70/0x44f090/0x44f740/0x44fcf0/0x44fd10/0x44fd50/0x450860
/// (mafia-re game/ai/C_person_traffic.cpp:77-138,246-320,
/// game/ai/C_person_traffic.h:67-150).
/// Only visibility, timer, predicate and lifecycle ordering are reconstructed.
/// `TryGoToAssHole` 0x44f0e0 stays unported: it needs the parking, navigation,
/// ground-collision and node owners, and is reported through
/// [`TrafficTickOutcome::needs_try_go_to_ass_hole`] instead.
/// `GeneratePassengerForTaxi` 0x44f7d0 (STUB) is likewise reported, never run.
pub type TrafficCarId = u64;

/// Live-view marker for one `C_traffic_element`. It borrows no heap object:
/// the authoritative pedestrian owner stays outside this contract.
/// `has_frame` mirrors the native `frame` null check
/// (mafia-re game/ai/C_person_traffic.cpp:84); `car` mirrors the `C_car *car`
/// identity compared by `IsCarHasOcas` (cpp:132-134).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficElementMarker {
    pub active: bool,
    pub dead: bool,
    pub fleeing: bool,
    pub waving: bool,
    pub has_frame: bool,
    pub car: Option<TrafficCarId>,
    pub pos_x: f32,
    pub pos_z: f32,
    pub dist: f32,
}

/// Marker for one `C_animations_machine_de_luxe` slot. The animation machine
/// owner is deferred, so this carries no behavior; it only counts slots for
/// [`clear_elements`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficAnimMarker;

/// Frame/pedestrian effects the generator reaches through backend owners.
/// Every method is a reached effect prefix: an `Err` stops the loop and keeps
/// the already-applied stores, exactly like the other actor backends.
/// Unimplemented owners keep the default, which reports the boundary.
pub trait TrafficElementBackend {
    fn set_frame_on(&mut self, _index: usize, _visible: bool) -> Result<(), String> {
        Err("traffic frame SetOn owner unavailable".into())
    }
    fn tick_element(&mut self, _index: usize, _time: u32) -> Result<(), String> {
        Err("traffic element Tick owner unavailable".into())
    }
    fn end_waving_on_taxi(&mut self, _index: usize) -> Result<(), String> {
        Err("traffic EndMavaniNaTaxi owner unavailable".into())
    }
    fn deactivate_element(&mut self, _index: usize) -> Result<(), String> {
        Err("traffic element Deactivate owner unavailable".into())
    }
}

/// Shared generator tick state: native zero-initialized statics
/// (mafia-re c894500 game/ai/C_person_traffic.cpp:65-72: `all_visible`,
/// `t_horn`, `try_do_rici`, `taxi_timer` start cleared; :73-76: `t_scream`
/// at GAME 0x63d73c and `first_frame` at 0x63d74c, also zero-initialized).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficTickState {
    all_visible: bool,
    t_horn: i32,
    try_do_rici: i32,
    taxi_timer: i32,
    t_scream: i32,
    first_frame: bool,
}

impl TrafficTickState {
    pub fn all_visible(self) -> bool {
        self.all_visible
    }
    pub fn t_horn(self) -> i32 {
        self.t_horn
    }
    pub fn try_do_rici(self) -> i32 {
        self.try_do_rici
    }
    pub fn taxi_timer(self) -> i32 {
        self.taxi_timer
    }
    pub fn t_scream(self) -> i32 {
        self.t_scream
    }
    pub fn first_frame(self) -> bool {
        self.first_frame
    }

    /// `C_traffic_generator::SetVisible`, GAME RVA 0x44e960
    /// (mafia-re game/ai/C_person_traffic.cpp:77-87).
    /// Equal input returns `Ok(false)` with no backend call; otherwise stores
    /// first, then visits elements last-to-first and applies `SetOn(visible)`
    /// to each active element with a frame.
    pub fn set_visible(
        &mut self,
        visible: bool,
        elements: &[TrafficElementMarker],
        backend: &mut impl TrafficElementBackend,
    ) -> Result<bool, String> {
        if self.all_visible == visible {
            return Ok(false);
        }
        self.all_visible = visible;
        for index in (0..elements.len()).rev() {
            if elements[index].active && elements[index].has_frame {
                backend.set_frame_on(index, visible)?;
            }
        }
        Ok(true)
    }

    /// `C_traffic_generator::TickElements` prefix skeleton, GAME RVA 0x44ef70
    /// (mafia-re game/ai/C_person_traffic.cpp:92-127).
    /// Hidden state returns early with timers and distances untouched. The
    /// visible path runs the `t_horn` countdown, the per-element horizontal
    /// distance plus `Tick` callback (last-to-first), the `try_do_rici`
    /// countdown, and the taxi branch. Parking/navigation/collision work
    /// (`TryGoToAssHole`) and passenger spawning (`GeneratePassengerForTaxi`)
    /// are deferred and reported through the returned outcome.
    /// Distance policy: `d.y` is zeroed before `Square` (cpp:109-110), so the
    /// sum is `dx*dx + dz*dz` in IEEE-754 binary32 evaluation order with no
    /// fused operation; any x87 extended-precision divergence stays open
    /// until original-runtime validation.
    pub fn tick_elements_prefix(
        &mut self,
        time: u32,
        cam_x: f32,
        cam_z: f32,
        elements: &mut [TrafficElementMarker],
        enable_taxi_driver: bool,
        player_in_taxi: bool,
        backend: &mut impl TrafficElementBackend,
    ) -> Result<TrafficTickOutcome, String> {
        if !self.all_visible {
            return Ok(TrafficTickOutcome::none());
        }
        if self.t_horn > 0 {
            if u64::from(time) > self.t_horn as u64 {
                self.t_horn = 0;
            } else {
                self.t_horn -= time as i32;
            }
        }
        for index in (0..elements.len()).rev() {
            if elements[index].active {
                let dx = cam_x - elements[index].pos_x;
                let dz = cam_z - elements[index].pos_z;
                elements[index].dist = dx * dx + dz * dz;
                backend.tick_element(index, time)?;
            }
        }
        // Native 32-bit SUB wraps; `time as i32` keeps the low 32 bits.
        self.try_do_rici = self.try_do_rici.wrapping_sub(time as i32);
        let mut outcome = TrafficTickOutcome::none();
        if self.try_do_rici < 0 {
            self.try_do_rici = 2123;
            outcome.needs_try_go_to_ass_hole = true;
        }
        if enable_taxi_driver && player_in_taxi {
            if self.taxi_timer < 0 {
                outcome.needs_taxi_passenger = true;
            } else {
                self.taxi_timer = self.taxi_timer.wrapping_sub(time as i32);
            }
        }
        Ok(outcome)
    }
}

/// The pedestrian generator's process statics `C_game::Init` reaches
/// (mafia-re c894500 game/ai/C_person_traffic.cpp:47-76 and
/// C_person_traffic.h:685-689): `all_visible` with the other tick statics,
/// the pedestrian `array` and the animation `anims`. `GameInit` (ported)
/// fills each generator's own `elements` and never adds to `array`, and no
/// ported body adds to either vector, so a fresh session holds both empty,
/// as a fresh process does.
#[derive(Debug, Default)]
pub struct TrafficGeneratorStatics {
    tick: TrafficTickState,
    elements: Vec<TrafficElementMarker>,
    anims: Vec<TrafficAnimMarker>,
}

/// Pedestrian effects without an owner in this tree: every reached effect
/// reports its boundary (the trait's defaults).
pub struct UnownedTrafficElementEffects;
impl TrafficElementBackend for UnownedTrafficElementEffects {}

impl TrafficGeneratorStatics {
    pub fn tick(&self) -> TrafficTickState {
        self.tick
    }
    pub fn element_count(&self) -> usize {
        self.elements.len()
    }
    pub fn anim_count(&self) -> usize {
        self.anims.len()
    }

    /// `C_traffic_generator::GameInit`'s first store (GAME 0x44e51f):
    /// `taxi_timer = 0`.
    pub(crate) fn store_game_init_taxi_timer(&mut self) {
        self.tick.taxi_timer = 0;
    }

    /// GameInit's `t_horn = 0` (GAME 0x44e587).
    pub(crate) fn store_game_init_t_horn(&mut self) {
        self.tick.t_horn = 0;
    }

    /// GameInit's last stores (GAME 0x44e7c0-0x44e7d8): `t_scream = 0`,
    /// `first_frame = true`, `try_do_rici = 2123`, `all_visible = true`.
    pub(crate) fn store_game_init_end(&mut self) {
        self.tick.t_scream = 0;
        self.tick.first_frame = true;
        self.tick.try_do_rici = crate::actor_world::TRY_DO_RICI_GAME_INIT;
        self.tick.all_visible = true;
    }

    /// `C_traffic_generator::SetVisible` over the statics; a pedestrian
    /// whose frame would be switched has no frame owner here and stops.
    pub fn set_visible(&mut self, visible: bool) -> Result<bool, String> {
        self.tick
            .set_visible(visible, &self.elements, &mut UnownedTrafficElementEffects)
    }

    /// `C_traffic_generator::ClearElements` over the statics. Forgetting
    /// the pedestrians is the native effect; deleting an animation machine
    /// needs its owner, which does not exist here, so a listed machine
    /// refuses before anything is cleared.
    pub fn clear_elements(&mut self) -> Result<TrafficClearOutcome, String> {
        if !self.anims.is_empty() {
            return Err(format!(
                "C_traffic_generator::ClearElements (GAME 0x44fd50): {} pedestrian animation machines have no owner to delete them",
                self.anims.len()
            ));
        }
        Ok(clear_elements(&mut self.elements, &mut self.anims))
    }

    /// Test staging of listed animation machines.
    #[cfg(test)]
    pub(crate) fn stage_anims_for_test(&mut self, count: usize) {
        self.anims = vec![TrafficAnimMarker; count];
    }
}

/// Deferred-work markers produced by [`TrafficTickState::tick_elements_prefix`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficTickOutcome {
    /// `TryGoToAssHole` 0x44f0e0 reached: needs parking/navigation/
    /// ground-collision/node owners, so the caller handles it explicitly.
    pub needs_try_go_to_ass_hole: bool,
    /// `GeneratePassengerForTaxi` 0x44f7d0 (STUB) reached: needs the taxi
    /// passenger-spawn owner, so the caller handles it explicitly.
    pub needs_taxi_passenger: bool,
}

impl TrafficTickOutcome {
    pub fn none() -> Self {
        Self::default()
    }
}

/// `C_traffic_generator::IsCarHasOcas`, GAME RVA 0x44f090
/// (mafia-re game/ai/C_person_traffic.cpp:130-138).
/// Pure predicate: reverse scan for an active, live, non-fleeing element
/// walking to `car`.
pub fn is_car_has_ocas(elements: &[TrafficElementMarker], car: TrafficCarId) -> bool {
    for index in (0..elements.len()).rev() {
        let element = &elements[index];
        if element.active && !element.dead && !element.fleeing && element.car == Some(car) {
            return true;
        }
    }
    false
}

/// The PC's nine taxi model names, GAME RVA 0x44f740 string table
/// (mafia-re game/ai/C_person_traffic.cpp:251-270).
pub const TRAFFIC_TAXI_MODELS: [&str; 9] = [
    "taxi",
    "hotrodp4",
    "hotrodp5",
    "tbirdold",
    "fordhot",
    "phantomtaxi",
    "hotrodp2",
    "fordapicktaxi",
    "blackdragon",
];

impl TrafficGameFlags {
    /// `C_traffic_generator::PlayerInTaxi`, GAME RVA 0x44f740
    /// (mafia-re game/ai/C_person_traffic.cpp:246-280).
    /// Always clears first; a non-null model sets the flag only on a
    /// case-insensitive match against the nine PC taxi names.
    /// The `None` path is the original `PlayerInTaxi(NULL)` call from `Init`.
    pub fn apply_player_in_taxi(&mut self, model: Option<&str>) {
        self.player_in_taxi = false;
        let Some(model) = model else { return };
        for index in (0..TRAFFIC_TAXI_MODELS.len()).rev() {
            if model.eq_ignore_ascii_case(TRAFFIC_TAXI_MODELS[index]) {
                self.player_in_taxi = true;
                return;
            }
        }
    }

    /// `C_traffic_generator::SetGlobalValidScream`, GAME VA 0x47b780 (RVA
    /// 0x7b780; mafia-re game/ai/C_person_traffic.h:116-121 at pin 113b5b6):
    /// unconditional store of the pedestrians-may-scream flag. The
    /// `NPC_SHUTUP` nonzero-parameter edge is caller-owned.
    pub fn set_global_valid_scream(&mut self, valid: bool) {
        self.valid_scream = valid;
    }

    /// `C_traffic_generator::EnableTaxiDriver`, GAME RVA 0x44fcf0
    /// (mafia-re game/ai/C_person_traffic.cpp:282-288).
    /// Disabling an enabled driver first ends every waver through the backend
    /// (`ZrusVsechnyMavajici` edge), then stores unconditionally.
    pub fn enable_taxi_driver(
        &mut self,
        enable: bool,
        elements: &[TrafficElementMarker],
        backend: &mut impl TrafficElementBackend,
    ) -> Result<(), String> {
        if !enable && self.taxi_driver_enabled {
            zrus_vsechny_mavajici(elements, backend)?;
        }
        self.taxi_driver_enabled = enable;
        Ok(())
    }
}

/// `C_traffic_generator::ZrusVsechnyMavajici`, GAME RVA 0x44fd10
/// (mafia-re game/ai/C_person_traffic.cpp:291-299).
/// Ends the waving at a taxi of every waving pedestrian, last-to-first,
/// through the `EndMavaniNaTaxi` backend.
pub fn zrus_vsechny_mavajici(
    elements: &[TrafficElementMarker],
    backend: &mut impl TrafficElementBackend,
) -> Result<(), String> {
    for index in (0..elements.len()).rev() {
        if elements[index].waving {
            backend.end_waving_on_taxi(index)?;
        }
    }
    Ok(())
}

/// Dropped-slot counts for [`clear_elements`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficClearOutcome {
    pub dropped_elements: usize,
    pub dropped_anims: usize,
}

/// `C_traffic_generator::ClearElements`, GAME RVA 0x44fd50
/// (mafia-re game/ai/C_person_traffic.cpp:301-309).
/// Forgets the pedestrians, then frees the animations last-to-first through
/// their owner. This marker contract drops both vectors and reports the
/// counts so the host animation owner can free its machines in native order.
pub fn clear_elements(
    elements: &mut Vec<TrafficElementMarker>,
    anims: &mut Vec<TrafficAnimMarker>,
) -> TrafficClearOutcome {
    let outcome = TrafficClearOutcome {
        dropped_elements: elements.len(),
        dropped_anims: anims.len(),
    };
    elements.clear();
    anims.clear();
    outcome
}

/// `C_traffic_generator::FreeDynCollElements`, GAME RVA 0x450860
/// (mafia-re game/ai/C_person_traffic.cpp:311-320).
/// Takes every active pedestrian out of the game, last-to-first, through the
/// `Deactivate` backend.
pub fn free_dyn_coll_elements(
    elements: &[TrafficElementMarker],
    backend: &mut impl TrafficElementBackend,
) -> Result<(), String> {
    for index in (0..elements.len()).rev() {
        if elements[index].active {
            backend.deactivate_element(index)?;
        }
    }
    Ok(())
}

/// Still-unimplemented traffic-element calls. Entries name the original PC
/// addresses; the remaining `C_traffic_element` owners stay outside this
/// contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrafficGeneratorError {
    Unsupported { entry: u32 },
}

/// Opaque frame identity for `I3D_frame*` / `I3D_model*` lookups.
pub type TrafficFrameId = u32;
/// Opaque model identity passed to `C_traffic_generator::AddFreePerson`.
pub type TrafficModelId = u32;
/// Opaque actor identity passed to hit/police callbacks.
pub type TrafficActorId = u32;

/// `MRG_ZERO` threshold (`mafia-re/ls3df/ls3df.h:48`).
pub const TRAFFIC_MRG_ZERO: f32 = 1e-8;
/// `C_traffic_element::model_type[2]` police kind `'B' - 'A'`
/// (`mafia-re/game/ai/C_person_traffic.h:17`).
pub const TRAFFIC_KIND_POLICE_B: u8 = 1;
/// `C_traffic_element::model_type[2]` police kind `'D' - 'A'`
/// (`mafia-re/game/ai/C_person_traffic.h:18`).
pub const TRAFFIC_KIND_POLICE_D: u8 = 3;
/// `C_traffic_element::model_type[2]` mafioso kind `'E' - 'A'`
/// (`mafia-re/game/ai/C_person_traffic.h:19`).
pub const TRAFFIC_KIND_MAFIOSO: u8 = 4;
/// `ANIM_WALK1` (`mafia-re/game/actors/C_actor.h:593`).
pub const TRAFFIC_ANIM_WALK1: i32 = 0x6;
/// `WAVE_ANIM_ID` (`mafia-re/game/actors/C_animations.h:168`).
pub const TRAFFIC_WAVE_ANIM_ID: u32 = 0xdca9;
/// Taxi-waving animation set names (`mafia-re/game/ai/C_person_traffic.cpp:1139-1147`).
pub const TRAFFIC_WAVE_ANIM_NAMES: [&str; 3] =
    ["Mavani01 HPT.i3d", "Mavani02 HPT.i3d", "Mavani03 HPT.i3d"];
/// `HIT_STROKE` (`mafia-re/game/actors/C_actor.h:77`).
pub const TRAFFIC_HIT_STROKE: i32 = 1;
/// `HIT_EXPLOSION` (`mafia-re/game/actors/C_actor.h:78`).
pub const TRAFFIC_HIT_EXPLOSION: i32 = 2;
/// `HIT_PART_BODY` (`mafia-re/game/actors/C_human.h:33`).
pub const TRAFFIC_HIT_PART_BODY: u32 = 5;
/// `ACTOR_PLAYER` (`mafia-re/game/actors/C_actor.h:19`).
pub const TRAFFIC_ACTOR_PLAYER: u32 = 2;
/// `ACTOR_CAR` (`mafia-re/game/actors/C_actor.h:21`).
pub const TRAFFIC_ACTOR_CAR: u32 = 4;
/// `ACTOR_ENTITY` (`mafia-re/game/actors/C_actor.h:46`).
pub const TRAFFIC_ACTOR_ENTITY: u32 = 0x1b;
/// `GAMEITEM_KNIFE` (`mafia-re/game/g_material.h:145`).
pub const TRAFFIC_GAMEITEM_KNIFE: u32 = 3;
/// `GAMEITEM_BASEBALL_BAT` (`mafia-re/game/g_material.h:146`).
pub const TRAFFIC_GAMEITEM_BASEBALL_BAT: u32 = 4;
/// `OPTION_MEDIUM` (`mafia-re/common/settings.h:23`).
pub const TRAFFIC_OPTION_MEDIUM: u32 = 1;
/// `SHOTPARTICLE_BODY` (`mafia-re/game/mission/game.h:115`).
pub const TRAFFIC_SHOTPARTICLE_BODY: u32 = 0;
/// `C_don_ocas::GetBoundPoints2D` diamond half-extent (`0.7f`,
/// `mafia-re/game/ai/C_person_traffic.cpp:269-272`).
pub const DON_OCAS_BOUND_HALF_EXTENT: f32 = 0.7;
/// `C_traffic_generator::PlayerHoMaVytaseneho` squared distance threshold
/// (`25.0^2 = 625.0`, `mafia-re/game/ai/C_person_traffic.cpp:691`).
pub const PLAYER_WEAPON_LOOK_AT_RADIUS_SQ: f32 = 625.0;

/// `IS_POLICE_KIND(k)` (`mafia-re/game/ai/C_person_traffic.h:20`).
pub fn is_police_kind(kind: u8) -> bool {
    kind == TRAFFIC_KIND_POLICE_B || kind == TRAFFIC_KIND_POLICE_D
}

/// `C_traffic_generator::PlayerHoMaVytaseneho` (GAME VA 0x44e890, RVA
/// 0x4e890).
pub const PLAYER_HO_MA_VYTASENEHO_ENTRY: u32 = 0x44e890;
/// `C_traffic_generator::TryGoToAssHole` (GAME VA 0x44f0e0, RVA 0x4f0e0).
pub const TRY_GO_TO_ASS_HOLE_ENTRY: u32 = 0x44f0e0;
/// `C_traffic_generator::GeneratePassengerForTaxi` (GAME VA 0x44f7d0, RVA
/// 0x4f7d0).
pub const GENERATE_PASSENGER_FOR_TAXI_ENTRY: u32 = 0x44f7d0;
/// `C_traffic_generator::AddFreePerson` (GAME VA 0x450f00, RVA 0x50f00).
pub const ADD_FREE_PERSON_ENTRY: u32 = 0x450f00;
/// `C_traffic_generator::VyfunOdTeMasiny` (GAME VA 0x4512a0, RVA 0x512a0).
pub const VYFUN_OD_TE_MASINY_ENTRY: u32 = 0x4512a0;

fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn vec3_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_square(v: [f32; 3]) -> f32 {
    vec3_dot(v, v)
}

fn vec3_magnitude(v: [f32; 3]) -> f32 {
    vec3_square(v).sqrt()
}

/// `S_vector::Normalize` (`mafia-re/ls3df/I3D/I3d_math.h:239-256`).
fn vec3_normalize(mut v: [f32; 3]) -> [f32; 3] {
    let sq = vec3_square(v);
    if (sq - 1.0).abs() < TRAFFIC_MRG_ZERO {
        return v;
    }
    if sq < TRAFFIC_MRG_ZERO {
        if v[0] != 0.0 {
            v[0] = if v[0] < 0.0 { -1.0 } else { 1.0 };
        } else if v[2] != 0.0 {
            v[2] = if v[2] < 0.0 { -1.0 } else { 1.0 };
        } else {
            v[1] = if v[1] < 0.0 { -1.0 } else { 1.0 };
        }
        return v;
    }
    let inv = 1.0 / sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

/// `S_vector::AngleTo` (`mafia-re/ls3df/I3D/I3d_math.cpp:802-809`).
fn vec3_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = vec3_magnitude(a) * vec3_magnitude(b);
    if denom < TRAFFIC_MRG_ZERO {
        return 0.0;
    }
    (vec3_dot(a, b) / denom).clamp(-1.0, 1.0).acos()
}

/// `DistToLine` (`mafia-re/game/ai/C_person_traffic.cpp:940-946`): distance of
/// `point` from the line through `orig` along `dir`, or `-1e16` for a null `dir`.
fn dist_to_line(orig: [f32; 3], dir: [f32; 3], point: [f32; 3]) -> f32 {
    let sq = vec3_dot(dir, dir);
    if sq < TRAFFIC_MRG_ZERO {
        return -1e16_f32;
    }
    let t = vec3_dot(dir, vec3_sub(point, orig)) / sq;
    let proj = vec3_add(orig, vec3_scale(dir, t));
    vec3_magnitude(vec3_sub(proj, point))
}

/// Typed runtime pedestrian view mirroring the `C_traffic_element` fields read
/// and mutated by `C_traffic_generator` and `C_don_ocas`
/// (`mafia-re/game/ai/C_person_traffic.h:96-185`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficPedestrian {
    pub active: bool,
    pub dead: bool,
    pub fleeing: bool,
    pub waving: bool,
    pub on_sidewalk: bool,
    pub has_generator: bool,
    pub frame: Option<TrafficFrameId>,
    pub frame_file_name: String,
    pub pos: [f32; 3],
    pub frame_world_pos: [f32; 3],
    pub dir: [f32; 3],
    pub frame_world_dir: [f32; 3],
    pub target: [f32; 3],
    pub way: [[f32; 3]; 3],
    pub way_dir: [f32; 3],
    pub num_way: i32,
    pub detour: bool,
    pub car: Option<TrafficCarId>,
    pub look_at: Option<TrafficFrameId>,
    pub model_type: [u8; 3],
    pub energy: f32,
    pub anim: i32,
    pub alpha: f32,
    /// Child frame world positions used by `C_traffic_generator::Explosion`
    /// fallback line-of-sight tests.
    pub child_world_positions: Vec<[f32; 3]>,
}

impl Default for TrafficPedestrian {
    fn default() -> Self {
        Self {
            active: false,
            dead: false,
            fleeing: false,
            waving: false,
            on_sidewalk: false,
            has_generator: true,
            frame: None,
            frame_file_name: String::new(),
            pos: [0.0; 3],
            frame_world_pos: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
            frame_world_dir: [0.0, 0.0, 1.0],
            target: [0.0; 3],
            way: [[0.0; 3]; 3],
            way_dir: [0.0; 3],
            num_way: -1,
            detour: false,
            car: None,
            look_at: None,
            model_type: [0; 3],
            energy: 60.0,
            anim: TRAFFIC_ANIM_WALK1,
            alpha: 1.0,
            child_world_positions: Vec::new(),
        }
    }
}

/// Reverse lookup matching `C_traffic_generator::GetElemFromFrame`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1352-1360`).
fn find_element_index_by_frame(
    elements: &[TrafficPedestrian],
    frame: TrafficFrameId,
) -> Option<usize> {
    (0..elements.len())
        .rev()
        .find(|&index| elements[index].frame == Some(frame))
}

/// Reverse predicate matching `C_traffic_generator::IsCarHasOcas` over typed
/// pedestrians (`mafia-re/game/ai/C_person_traffic.cpp:928-936`).
fn pedestrians_have_car_ocas(elements: &[TrafficPedestrian], car: TrafficCarId) -> bool {
    for index in (0..elements.len()).rev() {
        let e = &elements[index];
        if e.active && !e.dead && !e.fleeing && e.car == Some(car) {
            return true;
        }
    }
    false
}

/// Player snapshot read by `C_traffic_generator::PlayerHoMaVytaseneho`
/// (`mafia-re/game/ai/C_person_traffic.cpp:680-695`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficPlayerWeaponView {
    pub world_pos: [f32; 3],
    pub neck_frame: Option<TrafficFrameId>,
}

/// `C_traffic_generator::PlayerHoMaVytaseneho` (`Game.exe` VA `0x44e890`, RVA
/// `0x4e890`, `mafia-re/game/ai/C_person_traffic.cpp:680-695`):
/// when the player has a weapon drawn, every active pedestrian with a frame
/// and no existing `look_at` within 25 m (`dist^2 < 625.0`) sets its `look_at`
/// to the player's `"neck"` child frame. Returns the matched element indices
/// in reverse scan order.
pub fn player_ho_ma_vytaseneho(
    player: Option<TrafficPlayerWeaponView>,
    elements: &mut [TrafficPedestrian],
) -> Vec<usize> {
    let Some(player) = player else {
        return Vec::new();
    };
    let mut matched = Vec::new();
    for index in (0..elements.len()).rev() {
        let element = &mut elements[index];
        if element.active && element.frame.is_some() && element.look_at.is_none() {
            let d = vec3_sub(element.pos, player.world_pos);
            if vec3_square(d) < PLAYER_WEAPON_LOOK_AT_RADIUS_SQ {
                element.look_at = player.neck_frame;
                matched.push(index);
            }
        }
    }
    matched
}

/// Parked car candidate read by `C_traffic_generator::TryGoToAssHole`
/// (`mafia-re/game/ai/C_person_traffic.cpp:957-1029`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficParkedCarView {
    pub car: TrafficCarId,
    pub model_name: String,
    pub frame_world_pos: [f32; 3],
    pub frame_matrix: SMatrix,
    pub time_parking_ms: u32,
    pub is_being_stolen: bool,
}

/// Output of `C_car::GetPlacementFromTCK1(0, way[0], way_dir, true)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficCarPlacement {
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

/// Output of `C_car::GetNavigationPoints(0.5f, p1, p2, p3, p4)` in car local
/// space prior to transforming by `car->frame->GetMatrix()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficCarNavPoints {
    pub p1: [f32; 3],
    pub p2: [f32; 3],
    pub p3: [f32; 3],
    pub p4: [f32; 3],
}

/// Backend boundary for `C_traffic_generator::TryGoToAssHole`
/// (`mafia-re/game/ai/C_person_traffic.cpp:957-1029`).
pub trait TrafficParkingBackend {
    fn civil_mask_by_model(&mut self, car_model: &str) -> u32;
    fn player_civil_mask_by_model(&mut self, ped_model_basename: &str) -> u32;
    fn get_placement_from_tck1(
        &mut self,
        car: TrafficCarId,
        seat: i32,
        flag: bool,
    ) -> Option<TrafficCarPlacement>;
    fn get_navigation_points(&mut self, car: TrafficCarId, margin: f32) -> TrafficCarNavPoints;
    fn test_line_v(&mut self, start: [f32; 3], delta: [f32; 3]) -> Option<[f32; 3]>;
    fn set_new_node(&mut self, element_index: usize);
}

/// Pedestrian-to-parked-car assignment made by [`try_go_to_ass_hole`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficAssHoleAssignment {
    pub element_index: usize,
    pub car: TrafficCarId,
}

/// `C_traffic_generator::TryGoToAssHole` (`Game.exe` VA `0x44f0e0`, RVA
/// `0x4f0e0`, `mafia-re/game/ai/C_person_traffic.cpp:957-1029`):
/// scans free generator pedestrians in reverse and sends at most one to the
/// nearest eligible parked car (matching civil masks, parked > 15 000 ms, not
/// being stolen, no other pedestrian walking to it, within 20 m and ahead of
/// the pedestrian, within 5 m of its walk line). Computes the 3-point route
/// (`way[0..3]`), snaps each point to ground via `TestLineV`, and arms the
/// next node via `SetNewNode`.
pub fn try_go_to_ass_hole<B: TrafficParkingBackend + ?Sized>(
    all_visible: bool,
    elements: &mut [TrafficPedestrian],
    parked_cars: &[TrafficParkedCarView],
    backend: &mut B,
) -> Option<TrafficAssHoleAssignment> {
    if !all_visible {
        return None;
    }
    for i in (0..elements.len()).rev() {
        let eligible = {
            let e = &elements[i];
            e.active && !e.dead && !e.fleeing && e.has_generator && e.car.is_none()
        };
        if !eligible {
            continue;
        }
        let ped_frame_pos = elements[i].frame_world_pos;
        let ped_dir = elements[i].dir;
        let ped_basename = elements[i]
            .frame_file_name
            .rsplit_once('\\')
            .map_or(elements[i].frame_file_name.as_str(), |(_, tail)| tail)
            .to_owned();

        let mut best = f32::MAX;
        let mut best_j: Option<usize> = None;
        for j in (0..parked_cars.len()).rev() {
            let parked = &parked_cars[j];
            let mask = backend.civil_mask_by_model(&parked.model_name);
            let player_mask = backend.player_civil_mask_by_model(&ped_basename);
            if (mask & player_mask) != 0
                && parked.time_parking_ms > 15_000
                && !parked.is_being_stolen
                && !pedestrians_have_car_ocas(elements, parked.car)
            {
                let d = vec3_sub(parked.frame_world_pos, ped_frame_pos);
                let dist = vec3_square(d);
                if dist < best
                    && dist < 400.0
                    && vec3_angle_to(d, ped_dir) < core::f32::consts::FRAC_PI_2
                {
                    best_j = Some(j);
                    best = dist;
                }
            }
        }

        if let Some(j) = best_j {
            let parked = &parked_cars[j];
            let p2 = parked.frame_world_pos;
            let ped_target = elements[i].target;
            let line_dir = vec3_sub(ped_target, ped_frame_pos);
            if dist_to_line(ped_target, line_dir, p2) < 5.0 {
                if let Some(placement) = backend.get_placement_from_tck1(parked.car, 0, true) {
                    let nav = backend.get_navigation_points(parked.car, 0.5);
                    let p1 = parked.frame_matrix.transform_point(nav.p1);
                    let p2_world = parked.frame_matrix.transform_point(nav.p2);
                    let p3 = parked.frame_matrix.transform_point(nav.p3);
                    let p4 = parked.frame_matrix.transform_point(nav.p4);

                    let element = &mut elements[i];
                    element.way[0] = placement.position;
                    element.way_dir = placement.direction;
                    element.car = Some(parked.car);

                    if vec3_square(vec3_sub(p1, element.pos))
                        < vec3_square(vec3_sub(p3, element.pos))
                    {
                        element.way[2] = p2_world;
                        element.way[1] = p1;
                    } else {
                        element.way[2] = p4;
                        element.way[1] = p3;
                    }
                    element.num_way = 3;
                    element.detour = false;

                    for way_point in &mut element.way {
                        let start = [way_point[0], way_point[1] + 1.0, way_point[2]];
                        if let Some(hit) = backend.test_line_v(start, [0.0, -3.0, 0.0]) {
                            *way_point = [hit[0], hit[1] + 0.01, hit[2]];
                        }
                    }

                    backend.set_new_node(i);
                    return Some(TrafficAssHoleAssignment {
                        element_index: i,
                        car: parked.car,
                    });
                }
            }
        }
    }
    None
}

/// Game/player/taxi context read by `C_traffic_generator::GeneratePassengerForTaxi`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1072-1158`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficTaxiContext {
    pub has_player: bool,
    pub player_car_type: Option<u32>,
    pub timer_indicator_shown: bool,
    pub player_seat: i32,
    pub car_speed: f32,
    pub taxi_point_count: usize,
    pub police_active: bool,
    pub police_angry_at_player: u32,
    /// Seat occupancy (`0` = driver, `1..` = passenger seats).
    pub car_seat_occupied: Vec<bool>,
    pub car_world_pos: [f32; 3],
    pub car_world_dir: [f32; 3],
}

/// Backend boundary for `C_traffic_generator::GeneratePassengerForTaxi`.
pub trait TrafficTaxiBackend {
    /// Uniform random integer in `0..limit` matching Mafia's `rnd(limit)`.
    fn rnd(&mut self, limit: u32) -> u32;
    /// Loads `anim_name` and applies `SetExtendedAnim(set, blend, start_time,
    /// looped)` + `SetExtId(ext_id)` on `element_index`; returns `true` when
    /// the animation set existed and was applied.
    fn apply_wave_animation(
        &mut self,
        element_index: usize,
        anim_name: &'static str,
        blend: f32,
        start_time: f32,
        looped: bool,
        ext_id: u32,
    ) -> bool;
}

/// Taxi passenger wave spawn reported by [`generate_passenger_for_taxi`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficTaxiPassengerSpawn {
    pub element_index: usize,
    pub anim_name: &'static str,
    pub anim_applied: bool,
}

/// `C_traffic_generator::GeneratePassengerForTaxi` (`Game.exe` VA `0x44f7d0`,
/// RVA `0x4f7d0`, `mafia-re/game/ai/C_person_traffic.cpp:1072-1158`):
/// always resets `taxi_timer = rnd(4) * 524 + 500`, validates player/taxi/
/// police/seat/waving preconditions, then picks the first eligible sidewalk
/// pedestrian (reverse scan, non-police/non-mafioso, `ANIM_WALK1`,
/// `alpha >= 1.0`, distance in `(20 m, 90 m)`, within `PI / 5` ahead of car),
/// marks it waving, adds `4000` to `taxi_timer`, and triggers one of the three
/// `Mavani01..03 HPT.i3d` extended animations (`WAVE_ANIM_ID = 0xdca9`).
pub fn generate_passenger_for_taxi<B: TrafficTaxiBackend + ?Sized>(
    taxi_timer: &mut i32,
    context: &TrafficTaxiContext,
    elements: &mut [TrafficPedestrian],
    backend: &mut B,
) -> Option<TrafficTaxiPassengerSpawn> {
    *taxi_timer = (backend.rnd(4) as i32).wrapping_mul(524).wrapping_add(500);
    if !context.has_player {
        return None;
    }
    if context.player_car_type != Some(TRAFFIC_ACTOR_CAR) {
        return None;
    }
    if context.timer_indicator_shown {
        return None;
    }
    if context.player_seat != 0 {
        return None;
    }
    if context.car_speed > 20.0 {
        return None;
    }
    if context.taxi_point_count < 1 {
        return None;
    }
    if context.police_active && context.police_angry_at_player > 0 {
        return None;
    }
    if context.car_seat_occupied.iter().skip(1).any(|&occ| occ) {
        return None;
    }

    let mut waving_count = 0usize;
    for index in (0..elements.len()).rev() {
        if elements[index].waving {
            waving_count += 1;
        }
    }
    if waving_count > 1 {
        *taxi_timer = taxi_timer.wrapping_add(4000);
        return None;
    }

    let mut found: Option<usize> = None;
    for index in (0..elements.len()).rev() {
        let e = &elements[index];
        let kind = e.model_type[2];
        if !is_police_kind(kind)
            && kind != TRAFFIC_KIND_MAFIOSO
            && e.active
            && !e.dead
            && !e.fleeing
            && e.has_generator
            && e.car.is_none()
            && !e.waving
            && e.anim == TRAFFIC_ANIM_WALK1
            && e.alpha >= 1.0
            && e.on_sidewalk
        {
            let d = vec3_sub(e.frame_world_pos, context.car_world_pos);
            let dist = vec3_square(d);
            if dist > 400.0
                && dist < 8100.0
                && vec3_angle_to(context.car_world_dir, d) < core::f32::consts::PI / 5.0
            {
                found = Some(index);
                break;
            }
        }
    }

    let found_index = found?;
    elements[found_index].waving = true;
    *taxi_timer = taxi_timer.wrapping_add(4000);
    let anim_name = match backend.rnd(3) {
        0 => TRAFFIC_WAVE_ANIM_NAMES[0],
        1 => TRAFFIC_WAVE_ANIM_NAMES[1],
        _ => TRAFFIC_WAVE_ANIM_NAMES[2],
    };
    let anim_applied = backend.apply_wave_animation(
        found_index,
        anim_name,
        0.9,
        0.0,
        false,
        TRAFFIC_WAVE_ANIM_ID,
    );
    Some(TrafficTaxiPassengerSpawn {
        element_index: found_index,
        anim_name,
        anim_applied,
    })
}

/// Backend boundary for `C_traffic_generator::AddFreePerson`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1502-1507`).
pub trait TrafficFreePersonBackend {
    /// Allocates a freshly constructed `C_traffic_element` (`generator = NULL`,
    /// `active = false`, `frame = NULL`, `machine = NULL`) and returns its slot.
    fn allocate_element(&mut self) -> usize;
    /// `C_traffic_element::SetModel(model)`.
    fn set_model(&mut self, element: usize, model: TrafficModelId) -> bool;
    /// `C_traffic_element::ActivateFree(both_nets, look_ahead)`.
    fn activate_free(&mut self, element: usize, both_nets: bool, look_ahead: bool) -> bool;
}

/// Outcome of [`add_free_person`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficFreePersonOutcome {
    pub element: usize,
    pub model_bound: bool,
    pub activated: bool,
}

/// `C_traffic_generator::AddFreePerson` (`Game.exe` VA `0x450f00`, RVA
/// `0x50f00`, `mafia-re/game/ai/C_person_traffic.cpp:1502-1507`):
/// allocates a free `C_traffic_element`, binds `model` via `SetModel`, and on
/// success activates it via `ActivateFree(true, look_ahead)`. As documented in
/// `C_person_traffic.h:635`, `actor` is accepted for call-site parity and never
/// read.
pub fn add_free_person<B: TrafficFreePersonBackend + ?Sized>(
    model: TrafficModelId,
    actor: Option<TrafficActorId>,
    look_ahead: bool,
    backend: &mut B,
) -> TrafficFreePersonOutcome {
    let _ = actor;
    let element = backend.allocate_element();
    let model_bound = backend.set_model(element, model);
    let activated = if model_bound {
        backend.activate_free(element, true, look_ahead)
    } else {
        false
    };
    TrafficFreePersonOutcome {
        element,
        model_bound,
        activated,
    }
}

/// Backend boundary for `C_traffic_generator::VyfunOdTeMasiny`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1569-1595`).
pub trait TrafficCarDismissBackend {
    fn set_new_node(&mut self, element_index: usize);
}

/// `C_traffic_generator::VyfunOdTeMasiny` (`Game.exe` VA `0x4512a0`, RVA
/// `0x512a0`, `mafia-re/game/ai/C_person_traffic.cpp:1569-1595`):
/// dismisses every active, living pedestrian walking toward `car` (reverse
/// scan), rewriting its remaining waypoint count (`0 => way[0]=way[2], num=2`;
/// `1 => way[0]=way[2], num=1`; `_ => num=0`), clearing `car`, and calling
/// `SetNewNode`. Returns dismissed element indices in reverse scan order.
pub fn vyfun_od_te_masiny<B: TrafficCarDismissBackend + ?Sized>(
    car: Option<TrafficCarId>,
    elements: &mut [TrafficPedestrian],
    backend: &mut B,
) -> Vec<usize> {
    let Some(car) = car else {
        return Vec::new();
    };
    let mut dismissed = Vec::new();
    for index in (0..elements.len()).rev() {
        let e = &mut elements[index];
        if e.active && !e.dead && e.car == Some(car) {
            match e.num_way {
                0 => {
                    e.way[0] = e.way[2];
                    e.num_way = 2;
                }
                1 => {
                    e.way[0] = e.way[2];
                    e.num_way = 1;
                }
                _ => {
                    e.num_way = 0;
                }
            }
            e.car = None;
            backend.set_new_node(index);
            dismissed.push(index);
        }
    }
    dismissed
}

/// `C_traffic_generator::Explosion` entry, GAME RVA 0x50450 (VA 0x450450;
/// `mafia-re/game/ai/C_person_traffic.cpp:1293-1331`): hits the pedestrians in
/// range of an explosion at `pos`.
pub const EXPLOSION_ENTRY: u32 = 0x450450;
/// `C_traffic_generator::NewPanic` entry, GAME RVA 0x509d0 (VA 0x4509d0;
/// `mafia-re/game/ai/C_person_traffic.cpp:1420-1429`): panics the pedestrians
/// at a shot or an explosion at `pos`.
pub const NEW_PANIC_ENTRY: u32 = 0x4509d0;
/// `C_traffic_generator::PlayerPromluvilNaTehoChuja` entry, GAME RVA 0x4e870
/// (VA 0x44e870; `mafia-re/game/ai/C_person_traffic.cpp:670-675`): the player
/// talks to the pedestrian of `frame`.
pub const PLAYER_PROMLUVIL_NA_TEHO_CHUJA_ENTRY: u32 = 0x44e870;
/// `C_traffic_element::ActivateFree` entry, GAME RVA 0x56fa0 (VA 0x456fa0;
/// mafia-re game/ai/C_person_traffic.cpp:488-492 at pin fe7e746; `STUB: GAME`
/// code in Game.exe, not a data offset and not another binary): activates the
/// pedestrian a human was made of.
pub const ACTIVATE_FREE_ENTRY: u32 = 0x456fa0;
/// `C_traffic_element::SetNewNode` entry, GAME RVA 0x51860 (VA 0x451860;
/// mafia-re game/ai/C_person_traffic.cpp:340-344 at pin fe7e746; `STUB: GAME`
/// code in Game.exe, not a data offset and not another binary): arms the next
/// walk node once `TryGoToAssHole` has set the way.
pub const SET_NEW_NODE_ENTRY: u32 = 0x451860;
/// `C_traffic_element::EndMavaniNaTaxi` entry, GAME RVA 0x52ca0 (VA 0x452ca0;
/// mafia-re game/ai/C_person_traffic.cpp:346-350 at pin fe7e746; `STUB: GAME`
/// code in Game.exe, not a data offset and not another binary): ends the
/// waving at a taxi.
pub const END_MAVANI_NA_TAXI_ENTRY: u32 = 0x452ca0;
/// `C_traffic_element::Deactivate` entry, GAME RVA 0x587c0 (VA 0x4587c0;
/// mafia-re game/ai/C_person_traffic.cpp:358-362 at pin fe7e746; `STUB: GAME`
/// code in Game.exe, not a data offset and not another binary): takes the
/// pedestrian out of the game.
pub const DEACTIVATE_TRAFFIC_ELEMENT_ENTRY: u32 = 0x4587c0;

/// Backend boundary for `C_traffic_generator::Explosion`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1293-1331`).
pub trait TrafficExplosionBackend {
    /// `gifCollision.TestLineHStatic(origin, delta, ...)`: returns `true` when
    /// static world geometry obstructs the ray.
    fn test_line_h_static(&mut self, origin: [f32; 3], delta: [f32; 3]) -> bool;
    /// `C_traffic_element::Hit(type, dir, part, act, damage)`.
    fn hit_element(
        &mut self,
        element_index: usize,
        hit_type: i32,
        hit_dir: [f32; 3],
        part: u32,
        attacker: Option<TrafficActorId>,
        damage: f32,
    );
}

/// Recorded pedestrian hit produced by [`traffic_explosion`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficExplosionHit {
    pub element_index: usize,
    pub direction: [f32; 3],
    pub damage: f32,
}

/// `C_traffic_generator::Explosion` (`Game.exe` VA `0x450450`, RVA `0x50450`,
/// `mafia-re/game/ai/C_person_traffic.cpp:1293-1331`):
/// when `all_visible` is true, scans active pedestrians in reverse within
/// `range`, verifies line-of-sight against static geometry (falling back to
/// child frame world positions if the root ray is obstructed), and hits each
/// visible pedestrian with `HIT_EXPLOSION`, normalized direction,
/// `HIT_PART_BODY`, and linear falloff `max(0, 1 - dist / range) * power`.
pub fn traffic_explosion<B: TrafficExplosionBackend + ?Sized>(
    all_visible: bool,
    pos: [f32; 3],
    range: f32,
    power: f32,
    elements: &[TrafficPedestrian],
    backend: &mut B,
) -> Vec<TrafficExplosionHit> {
    if !all_visible {
        return Vec::new();
    }
    let range_sq = range * range;
    let mut hits = Vec::new();
    for index in (0..elements.len()).rev() {
        let e = &elements[index];
        if !e.active {
            continue;
        }
        let dir = vec3_sub(e.pos, pos);
        if vec3_square(dir) > range_sq {
            continue;
        }
        if backend.test_line_h_static(pos, dir) {
            let mut visible = false;
            for &wp in &e.child_world_positions {
                let to_part = vec3_sub(wp, pos);
                if !backend.test_line_h_static(pos, to_part) {
                    visible = true;
                    break;
                }
            }
            if !visible {
                continue;
            }
        }
        let mut k = 1.0 - vec3_magnitude(dir) / range;
        if k < 0.0 {
            k = 0.0;
        }
        let norm_dir = vec3_normalize(dir);
        let damage = k * power;
        backend.hit_element(
            index,
            TRAFFIC_HIT_EXPLOSION,
            norm_dir,
            TRAFFIC_HIT_PART_BODY,
            None,
            damage,
        );
        hits.push(TrafficExplosionHit {
            element_index: index,
            direction: norm_dir,
            damage,
        });
    }
    hits
}

/// Backend boundary for `C_traffic_generator::NewPanic`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1420-1429`).
pub trait TrafficPanicBackend {
    fn end_mavani_na_taxi(&mut self, element_index: usize);
    fn set_panic(&mut self, element_index: usize);
}

/// Outcome of [`traffic_new_panic`].
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficPanicOutcome {
    pub last_panic: [f32; 3],
    pub ended_waving_count: usize,
    pub panicked_indices: Vec<usize>,
}

/// `C_traffic_generator::NewPanic(S_vector &pos)` (`Game.exe` VA `0x4509d0`,
/// RVA `0x509d0`, `mafia-re/game/ai/C_person_traffic.cpp:1420-1429`):
/// stores `last_panic = pos`, then reverse-scans every pedestrian, invoking
/// `EndMavaniNaTaxi` unconditionally on every slot and `SetPanic` on every
/// active, living slot.
pub fn traffic_new_panic<B: TrafficPanicBackend + ?Sized>(
    last_panic: &mut [f32; 3],
    pos: [f32; 3],
    elements: &mut [TrafficPedestrian],
    backend: &mut B,
) -> TrafficPanicOutcome {
    *last_panic = pos;
    let mut panicked_indices = Vec::new();
    for index in (0..elements.len()).rev() {
        elements[index].waving = false;
        backend.end_mavani_na_taxi(index);
        if elements[index].active && !elements[index].dead {
            backend.set_panic(index);
            panicked_indices.push(index);
        }
    }
    TrafficPanicOutcome {
        last_panic: pos,
        ended_waving_count: elements.len(),
        panicked_indices,
    }
}

/// Backend boundary for `C_traffic_generator::PlayerPromluvilNaTehoChuja`
/// (`mafia-re/game/ai/C_person_traffic.cpp:670-675`).
pub trait TrafficTalkBackend {
    fn player_na_mne_mluvi(&mut self, element_index: usize);
}

/// `C_traffic_generator::PlayerPromluvilNaTehoChuja` (`Game.exe` VA
/// `0x44e870`, RVA `0x4e870`, `mafia-re/game/ai/C_person_traffic.cpp:670-675`):
/// looks up the pedestrian owning `frame` via reverse scan (`GetElemFromFrame`)
/// and invokes `PlayerNaMneMluvi` on it. Returns `Some(index)` when matched.
pub fn player_promluvil_na_teho_chuja<B: TrafficTalkBackend + ?Sized>(
    frame: TrafficFrameId,
    elements: &[TrafficPedestrian],
    backend: &mut B,
) -> Option<usize> {
    let index = find_element_index_by_frame(elements, frame)?;
    backend.player_na_mne_mluvi(index);
    Some(index)
}

/// Original `C_traffic_element::ActivateFree` stub (mafia-re
/// game/ai/C_person_traffic.cpp:488-492 at pin fe7e746; `STUB: GAME` VA
/// 0x456fa0, RVA 0x56fa0): the original only logs. The human/pedestrian
/// owners stay outside this contract, so the boundary is explicit.
pub fn activate_free_traffic_element(
    _first: bool,
    _second: bool,
) -> Result<(), TrafficGeneratorError> {
    Err(TrafficGeneratorError::Unsupported {
        entry: ACTIVATE_FREE_ENTRY,
    })
}

/// Original `C_traffic_element::SetNewNode` stub (mafia-re
/// game/ai/C_person_traffic.cpp:340-344 at pin fe7e746; `STUB: GAME` VA
/// 0x451860, RVA 0x51860): the original only logs. The navigation and
/// ground-collision owners stay outside this contract, so the boundary is
/// explicit.
pub fn set_new_node_traffic_element() -> Result<(), TrafficGeneratorError> {
    Err(TrafficGeneratorError::Unsupported {
        entry: SET_NEW_NODE_ENTRY,
    })
}

/// Original `C_traffic_element::EndMavaniNaTaxi` stub (mafia-re
/// game/ai/C_person_traffic.cpp:346-350 at pin fe7e746; `STUB: GAME` VA
/// 0x452ca0, RVA 0x52ca0): the original only logs. The animation owner stays
/// outside this contract, so the boundary is explicit.
pub fn end_mavani_na_taxi_element() -> Result<(), TrafficGeneratorError> {
    Err(TrafficGeneratorError::Unsupported {
        entry: END_MAVANI_NA_TAXI_ENTRY,
    })
}

/// Original `C_traffic_element::Deactivate` stub (mafia-re
/// game/ai/C_person_traffic.cpp:358-362 at pin fe7e746; `STUB: GAME` VA
/// 0x4587c0, RVA 0x587c0): the original only logs. The game/world owners stay
/// outside this contract, so the boundary is explicit.
pub fn deactivate_traffic_element() -> Result<(), TrafficGeneratorError> {
    Err(TrafficGeneratorError::Unsupported {
        entry: DEACTIVATE_TRAFFIC_ELEMENT_ENTRY,
    })
}

/// `C_don_ocas::Hit` entry, GAME RVA 0x4ccf0 (VA 0x44ccf0;
/// `mafia-re/game/ai/C_person_traffic.cpp:222-262`): dispatches pedestrian
/// melee strokes (with stealth bat/knife backstab kill) and shot-skeleton hits.
pub const DON_OCAS_HIT_ENTRY: u32 = 0x44ccf0;
/// `C_don_ocas::GetBoundPoints2D` entry, GAME RVA 0x4d1c0 (VA 0x44d1c0;
/// `mafia-re/game/ai/C_person_traffic.cpp:266-274`): appends the four diamond
/// bounding points `±0.7` around the frame's world `(x, z)`.
pub const DON_OCAS_GET_BOUND_POINTS_2D_ENTRY: u32 = 0x44d1c0;

/// Attacker snapshot inspected by `C_don_ocas::Hit` on `HIT_STROKE`
/// (`mafia-re/game/ai/C_person_traffic.cpp:231-244`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DonOcasAttackerView {
    pub actor_id: TrafficActorId,
    pub actor_type: u32,
    pub strike_index: i32,
    pub right_hand_item_id: u32,
    pub world_pos: [f32; 3],
    pub world_dir: [f32; 3],
}

/// Call parameters for `C_don_ocas::Hit`
/// (`mafia-re/game/ai/C_person_traffic.cpp:222-262`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DonOcasHitParams {
    pub hit_type: i32,
    pub v1: [f32; 3],
    pub v2: [f32; 3],
    pub v3: [f32; 3],
    pub damage: f32,
    pub attacker: Option<DonOcasAttackerView>,
    pub flags: u32,
    pub frame: TrafficFrameId,
    /// `act_mission->GetOptions().particles` (`OPTION_LOW=0`, `OPTION_MEDIUM=1`,
    /// `OPTION_HIGH=2`).
    pub particles_option: u32,
}

/// Backend boundary for `C_don_ocas::Hit`
/// (`mafia-re/game/ai/C_person_traffic.cpp:222-262`).
pub trait DonOcasHitBackend {
    fn end_mavani_na_taxi(&mut self, element_index: usize);
    fn hit_element(
        &mut self,
        element_index: usize,
        hit_type: i32,
        hit_dir: [f32; 3],
        part: u32,
        attacker: Option<TrafficActorId>,
        damage: f32,
    );
    fn create_particle(&mut self, particle_id: u32, pos: [f32; 3], normal: [f32; 3], flags: u32);
    fn police_assault_reported(&mut self, attacker: Option<TrafficActorId>);
    /// `C_ShotSkeleton::Init(frame); skeleton.TestCollision(origin, dir, max_dist)`:
    /// returns hit body part (`HIT_PART_*`), or `0` on miss.
    fn test_shot_skeleton(
        &mut self,
        frame: TrafficFrameId,
        origin: [f32; 3],
        dir: [f32; 3],
        max_dist: f32,
    ) -> u32;
}

/// `C_don_ocas::Hit` (`Game.exe` VA `0x44ccf0`, RVA `0x4ccf0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:222-262`):
/// resolves the pedestrian for `params.frame`, cancels any taxi waving, then:
/// - for `HIT_STROKE`: checks the bat/knife behind-the-back stealth kill
///   (`angle < PI * 0.4 && angle_to < PI * 0.3 => damage = energy + 1.0`),
///   applies `HIT_STROKE` on `HIT_PART_BODY`, spawns `SHOTPARTICLE_BODY` when
///   `particles_option >= OPTION_MEDIUM`, reports police assault if the
///   pedestrian is a policeman, and returns `true`;
/// - for all other hit types: runs `C_ShotSkeleton::TestCollision(v2, v1,
///   FLT_MAX)` and forwards non-zero part hits to `e->Hit`, returning `true`
///   only when a skeleton part was hit.
pub fn don_ocas_hit<B: DonOcasHitBackend + ?Sized>(
    params: &DonOcasHitParams,
    elements: &mut [TrafficPedestrian],
    backend: &mut B,
) -> bool {
    let _ = params.flags;
    let Some(index) = find_element_index_by_frame(elements, params.frame) else {
        return false;
    };
    elements[index].waving = false;
    backend.end_mavani_na_taxi(index);
    let attacker_id = params.attacker.map(|a| a.actor_id);

    if params.hit_type == TRAFFIC_HIT_STROKE {
        let mut damage = params.damage;
        if let Some(att) = params.attacker {
            let is_human_attacker =
                att.actor_type == TRAFFIC_ACTOR_PLAYER || att.actor_type == TRAFFIC_ACTOR_ENTITY;
            let is_stealth_weapon = att.right_hand_item_id == TRAFFIC_GAMEITEM_BASEBALL_BAT
                || att.right_hand_item_id == TRAFFIC_GAMEITEM_KNIFE;
            if is_human_attacker && att.strike_index == -1 && is_stealth_weapon {
                let dir = elements[index].frame_world_dir;
                let angle = vec3_angle_to(dir, att.world_dir);
                let diff = vec3_sub(elements[index].frame_world_pos, att.world_pos);
                let angle_to = vec3_angle_to(dir, diff);
                if angle < core::f32::consts::PI * 0.4 && angle_to < core::f32::consts::PI * 0.3 {
                    damage = elements[index].energy + 1.0;
                }
            }
        }
        backend.hit_element(
            index,
            TRAFFIC_HIT_STROKE,
            params.v1,
            TRAFFIC_HIT_PART_BODY,
            attacker_id,
            damage,
        );
        if params.particles_option >= TRAFFIC_OPTION_MEDIUM {
            backend.create_particle(TRAFFIC_SHOTPARTICLE_BODY, params.v2, params.v3, 0);
        }
        if is_police_kind(elements[index].model_type[2]) {
            backend.police_assault_reported(attacker_id);
        }
        return true;
    }

    let part = backend.test_shot_skeleton(params.frame, params.v2, params.v1, f32::MAX);
    if part != 0 {
        backend.hit_element(
            index,
            params.hit_type,
            params.v1,
            part,
            attacker_id,
            params.damage,
        );
        return true;
    }
    false
}

/// `C_don_ocas::GetBoundPoints2D` (`Game.exe` VA `0x44d1c0`, RVA `0x4d1c0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:266-274`):
/// appends the four diamond bounding points `±0.7` around `frame_world_pos`'s
/// horizontal `(x, z)` coordinates and returns `true`.
pub fn don_ocas_get_bound_points_2d(points: &mut Vec<[f32; 2]>, frame_world_pos: [f32; 3]) -> bool {
    let x = frame_world_pos[0];
    let z = frame_world_pos[2];
    points.push([x + DON_OCAS_BOUND_HALF_EXTENT, z]);
    points.push([x - DON_OCAS_BOUND_HALF_EXTENT, z]);
    points.push([x, z + DON_OCAS_BOUND_HALF_EXTENT]);
    points.push([x, z - DON_OCAS_BOUND_HALF_EXTENT]);
    true
}

/// `C_don_ocas` actor-kind marker, GAME RVA 0x44c640
/// (mafia-re game/ai/C_person_traffic.cpp:50-54,
/// game/actors/C_actor.h:33).
/// The constructor only stores `type = ACTOR_DON_OCAS` (0x13); the `C_actor`
/// base owner stays outside this contract, so the kind is carried as a plain
/// value with no heap state.
///
/// No `Drop` impl is filed for `C_don_ocas::~C_don_ocas` (GAME 0x44c680,
/// cpp:56-60): the native body is empty (it only restores the vtable), holds
/// no state and performs no effect, so a no-op function would claim credit
/// for an unobservable helper. It stays documented here instead of ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DonOcasKind {
    pub actor_type: u32,
}

impl DonOcasKind {
    /// Actor-type tag stored by the constructor (`ACTOR_DON_OCAS`,
    /// game/actors/C_actor.h:33).
    pub const ACTOR_TYPE: u32 = 0x13;

    /// `C_don_ocas::C_don_ocas`, GAME RVA 0x44c640
    /// (mafia-re game/ai/C_person_traffic.cpp:50-54): stores the kind tag.
    pub fn new() -> Self {
        Self {
            actor_type: Self::ACTOR_TYPE,
        }
    }
}

impl Default for DonOcasKind {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_init_stores_false_false_true() {
        let mut flags = TrafficGameFlags::default();
        flags.apply_game_init().unwrap();
        assert!(!flags.taxi_driver_enabled());
        assert!(!flags.player_in_taxi());
        assert!(flags.valid_scream());
        // Repeating init over boot state stays a pure no-op success.
        flags.apply_game_init().unwrap();
    }

    #[test]
    fn disabling_enabled_driver_reports_waver_boundary() {
        let mut flags = TrafficGameFlags {
            taxi_driver_enabled: true,
            player_in_taxi: false,
            valid_scream: false,
        };
        assert_eq!(
            flags.apply_game_init(),
            Err(TrafficFlagsError::WaverClearUnsupported)
        );
        // The refused transition leaves prior state untouched.
        assert!(flags.taxi_driver_enabled());
    }

    #[test]
    fn clearing_taxi_needs_no_model_check() {
        let mut flags = TrafficGameFlags {
            taxi_driver_enabled: false,
            player_in_taxi: true,
            valid_scream: true,
        };
        flags.clear_player_in_taxi();
        assert!(!flags.player_in_taxi());
    }

    #[test]
    fn city_traffic_visible_starts_visible_and_stores_bool() {
        // Hand-derived: default visible, SetTrafficVisible(p[0] != 0).
        let mut state = CityTrafficVisibleState::default();
        assert!(state.visible());
        state.set_visible(false);
        assert!(!state.visible());
        state.set_visible(true);
        assert!(state.visible());
    }

    #[test]
    fn traffic_slice_backends_and_markers_cover_setvisible_tick_predicate_taxi_and_lifecycle() {
        #[derive(Debug, PartialEq)]
        enum Call {
            SetOn(usize, bool),
            Tick(usize, u32),
            EndWaving(usize),
            Deactivate(usize),
        }
        #[derive(Default)]
        struct Log {
            calls: Vec<Call>,
            fail_at: Option<usize>,
        }
        impl TrafficElementBackend for Log {
            fn set_frame_on(&mut self, index: usize, visible: bool) -> Result<(), String> {
                if self.fail_at == Some(self.calls.len()) {
                    return Err("frame SetOn unavailable".into());
                }
                self.calls.push(Call::SetOn(index, visible));
                Ok(())
            }
            fn tick_element(&mut self, index: usize, time: u32) -> Result<(), String> {
                if self.fail_at == Some(self.calls.len()) {
                    return Err("element Tick unavailable".into());
                }
                self.calls.push(Call::Tick(index, time));
                Ok(())
            }
            fn end_waving_on_taxi(&mut self, index: usize) -> Result<(), String> {
                if self.fail_at == Some(self.calls.len()) {
                    return Err("EndMavaniNaTaxi unavailable".into());
                }
                self.calls.push(Call::EndWaving(index));
                Ok(())
            }
            fn deactivate_element(&mut self, index: usize) -> Result<(), String> {
                if self.fail_at == Some(self.calls.len()) {
                    return Err("Deactivate unavailable".into());
                }
                self.calls.push(Call::Deactivate(index));
                Ok(())
            }
        }
        fn element(
            active: bool,
            dead: bool,
            fleeing: bool,
            waving: bool,
            has_frame: bool,
            car: Option<TrafficCarId>,
            x: f32,
            z: f32,
        ) -> TrafficElementMarker {
            TrafficElementMarker {
                active,
                dead,
                fleeing,
                waving,
                has_frame,
                car,
                pos_x: x,
                pos_z: z,
                dist: -1.0,
            }
        }

        // SetVisible 0x44e960: equal input is a no-op with no backend call.
        let mut state = TrafficTickState::default();
        assert!(!state.all_visible());
        let elements = [element(true, false, false, false, true, None, 0.0, 0.0)];
        let mut log = Log::default();
        assert_eq!(state.set_visible(false, &elements, &mut log), Ok(false));
        assert!(log.calls.is_empty());

        // Only active elements with a frame are visited, last-to-first.
        let elements = [
            element(true, false, false, false, true, None, 0.0, 0.0),
            element(true, false, false, false, false, None, 0.0, 0.0),
            element(false, false, false, false, true, None, 0.0, 0.0),
            element(true, false, false, false, true, None, 0.0, 0.0),
        ];
        assert_eq!(state.set_visible(true, &elements, &mut log), Ok(true));
        assert!(state.all_visible());
        assert_eq!(log.calls, [Call::SetOn(3, true), Call::SetOn(0, true)]);
        // A failed SetOn keeps the store and the already-applied prefix.
        log.calls.clear();
        log.fail_at = Some(0);
        assert!(state.set_visible(false, &elements, &mut log).is_err());
        assert!(!state.all_visible());
        assert!(log.calls.is_empty());

        // TickElements 0x44ef70: hidden state returns early, timers/dist untouched.
        let mut hidden = TrafficTickState {
            t_horn: 500,
            try_do_rici: 7,
            ..TrafficTickState::default()
        };
        let mut elems = [element(true, false, false, false, true, None, 1.0, 2.0)];
        let mut log = Log::default();
        let outcome = hidden
            .tick_elements_prefix(100, 0.0, 0.0, &mut elems, false, false, &mut log)
            .unwrap();
        assert_eq!(outcome, TrafficTickOutcome::none());
        assert_eq!(hidden.t_horn(), 500);
        assert_eq!(hidden.try_do_rici(), 7);
        assert_eq!(elems[0].dist, -1.0);
        assert!(log.calls.is_empty());

        // Visible prefix: t_horn clamp arm, dist write before Tick, try_do_rici
        // wrap to 2123 with the TryGoToAssHole marker, taxi countdown arm.
        let mut ticking = TrafficTickState {
            all_visible: true,
            t_horn: 50,
            try_do_rici: 30,
            taxi_timer: 400,
            ..TrafficTickState::default()
        };
        let mut elems = [
            element(true, false, false, false, true, None, 1.0, 0.0),
            element(false, false, false, false, true, None, 9.0, 9.0),
        ];
        let mut log = Log::default();
        let outcome = ticking
            .tick_elements_prefix(100, 4.0, 0.0, &mut elems, true, true, &mut log)
            .unwrap();
        assert_eq!(ticking.t_horn(), 0);
        assert_eq!(elems[0].dist, 9.0); // (4-1)^2 + 0^2, y zeroed per cpp:109-110.
        assert_eq!(elems[1].dist, -1.0); // inactive elements keep their distance.
        assert_eq!(log.calls, [Call::Tick(0, 100)]);
        assert_eq!(ticking.try_do_rici(), 2123);
        assert!(outcome.needs_try_go_to_ass_hole);
        assert!(!outcome.needs_taxi_passenger);
        assert_eq!(ticking.taxi_timer(), 300);
        // Taxi branch: negative timer reports the deferred passenger spawn.
        ticking.taxi_timer = -1;
        let outcome = ticking
            .tick_elements_prefix(10, 4.0, 0.0, &mut elems, true, true, &mut log)
            .unwrap();
        assert!(outcome.needs_taxi_passenger);
        assert_eq!(ticking.taxi_timer(), -1);
        // A failed Tick keeps the already-written distance.
        log.fail_at = Some(log.calls.len());
        let before = ticking.t_horn();
        assert!(ticking
            .tick_elements_prefix(10, 4.0, 0.0, &mut elems, false, false, &mut log)
            .is_err());
        assert_eq!(elems[0].dist, 9.0);
        assert_eq!(ticking.t_horn(), before);

        // IsCarHasOcas 0x44f090: active && !dead && !fleeing && car match.
        let walkers = [
            element(true, false, false, false, true, Some(7), 0.0, 0.0),
            element(true, true, false, false, true, Some(7), 0.0, 0.0),
            element(true, false, true, false, true, Some(7), 0.0, 0.0),
            element(false, false, false, false, true, Some(7), 0.0, 0.0),
            element(true, false, false, false, true, Some(9), 0.0, 0.0),
        ];
        assert!(is_car_has_ocas(&walkers, 7));
        assert!(is_car_has_ocas(&walkers, 9));
        assert!(!is_car_has_ocas(&walkers, 11));
        assert!(!is_car_has_ocas(&[], 7));

        // PlayerInTaxi 0x44f740: None clears; all nine PC names match
        // case-insensitively; other models clear.
        let mut flags = TrafficGameFlags::default();
        for model in TRAFFIC_TAXI_MODELS {
            flags.apply_player_in_taxi(Some(&model.to_ascii_uppercase()));
            assert!(flags.player_in_taxi(), "{model}");
        }
        flags.apply_player_in_taxi(Some("sedan"));
        assert!(!flags.player_in_taxi());
        flags.apply_player_in_taxi(Some("Taxi"));
        assert!(flags.player_in_taxi());
        flags.apply_player_in_taxi(None);
        assert!(!flags.player_in_taxi());

        // EnableTaxiDriver 0x44fcf0: enabling stores without waver calls.
        let wavers = [
            element(true, false, false, true, true, None, 0.0, 0.0),
            element(true, false, false, false, true, None, 0.0, 0.0),
            element(true, false, false, true, true, None, 0.0, 0.0),
        ];
        let mut log = Log::default();
        flags.enable_taxi_driver(true, &wavers, &mut log).unwrap();
        assert!(flags.taxi_driver_enabled());
        assert!(log.calls.is_empty());
        // Disabling an enabled driver ends wavers last-to-first, then stores.
        flags.enable_taxi_driver(false, &wavers, &mut log).unwrap();
        assert!(!flags.taxi_driver_enabled());
        assert_eq!(log.calls, [Call::EndWaving(2), Call::EndWaving(0)]);
        // Disabling an already-disabled driver stores without backend calls.
        log.calls.clear();
        flags.enable_taxi_driver(false, &wavers, &mut log).unwrap();
        assert!(log.calls.is_empty());
        // A failed waver-clear keeps the driver enabled.
        flags.enable_taxi_driver(true, &wavers, &mut log).unwrap();
        log.fail_at = Some(0);
        assert!(flags.enable_taxi_driver(false, &wavers, &mut log).is_err());
        assert!(flags.taxi_driver_enabled());

        // ZrusVsechnyMavajici 0x44fd10 standalone: wavers only, reversed.
        let mut log = Log::default();
        zrus_vsechny_mavajici(&wavers, &mut log).unwrap();
        assert_eq!(log.calls, [Call::EndWaving(2), Call::EndWaving(0)]);

        // ClearElements 0x44fd50: drops both vectors and reports counts.
        let mut elems = vec![element(true, false, false, false, true, None, 0.0, 0.0)];
        let mut anims = vec![TrafficAnimMarker, TrafficAnimMarker, TrafficAnimMarker];
        let outcome = clear_elements(&mut elems, &mut anims);
        assert_eq!(
            outcome,
            TrafficClearOutcome {
                dropped_elements: 1,
                dropped_anims: 3
            }
        );
        assert!(elems.is_empty() && anims.is_empty());

        // FreeDynCollElements 0x450860: active elements only, last-to-first.
        let mixed = [
            element(true, false, false, false, true, None, 0.0, 0.0),
            element(false, false, false, false, true, None, 0.0, 0.0),
            element(true, false, false, false, true, None, 0.0, 0.0),
        ];
        let mut log = Log::default();
        free_dyn_coll_elements(&mixed, &mut log).unwrap();
        assert_eq!(log.calls, [Call::Deactivate(2), Call::Deactivate(0)]);
    }

    #[test]
    fn statics_clear_elements_refuses_unowned_animation_machines() {
        let mut statics = TrafficGeneratorStatics {
            anims: vec![TrafficAnimMarker],
            ..Default::default()
        };
        assert!(statics.clear_elements().is_err());
        assert_eq!(statics.anim_count(), 1);
        statics.anims.clear();
        let element = TrafficElementMarker {
            active: false,
            dead: false,
            fleeing: false,
            waving: false,
            has_frame: true,
            car: None,
            pos_x: 0.0,
            pos_z: 0.0,
            dist: 0.0,
        };
        statics.elements.push(element);
        assert_eq!(statics.clear_elements().unwrap().dropped_elements, 1);
        assert_eq!(statics.element_count(), 0);
        // SetVisible stores first; an active pedestrian with a frame has no
        // frame owner and stops after the store.
        statics.elements.push(TrafficElementMarker {
            active: true,
            ..element
        });
        assert!(statics.set_visible(true).is_err());
        assert!(statics.tick().all_visible());
        assert_eq!(statics.set_visible(true), Ok(false));
    }

    #[test]
    fn don_ocas_ctor_stores_don_ocas_type() {
        // C_don_ocas::C_don_ocas 0x44c640 stores ACTOR_DON_OCAS (0x13).
        assert_eq!(DonOcasKind::new().actor_type, DonOcasKind::ACTOR_TYPE);
        assert_eq!(DonOcasKind::ACTOR_TYPE, 0x13);
        assert_eq!(DonOcasKind::default().actor_type, 0x13);
    }

    #[test]
    fn rva_7b780_set_global_valid_scream_stores_flag() {
        // C_traffic_generator::SetGlobalValidScream GAME VA 0x47b780 (RVA
        // 0x7b780).
        let mut flags = TrafficGameFlags::default();
        assert!(!flags.valid_scream());
        flags.set_global_valid_scream(true);
        assert!(flags.valid_scream());
        flags.set_global_valid_scream(false);
        assert!(!flags.valid_scream());
        // Repeating the store is idempotent.
        flags.set_global_valid_scream(false);
        assert!(!flags.valid_scream());
    }

    #[test]
    fn rva_4e890_player_ho_ma_vytaseneho_sets_look_at_within_radius() {
        assert_eq!(PLAYER_HO_MA_VYTASENEHO_ENTRY, 0x44e890);
        let mut peds = [
            TrafficPedestrian {
                active: true,
                frame: Some(10),
                pos: [24.0, 0.0, 0.0],
                ..TrafficPedestrian::default()
            },
            TrafficPedestrian {
                active: true,
                frame: Some(11),
                pos: [25.0, 0.0, 0.0], // exact 625.0 boundary: excluded (< 625.0)
                ..TrafficPedestrian::default()
            },
        ];
        let matched = player_ho_ma_vytaseneho(
            Some(TrafficPlayerWeaponView {
                world_pos: [0.0, 0.0, 0.0],
                neck_frame: Some(99),
            }),
            &mut peds,
        );
        assert_eq!(matched, vec![0]);
        assert_eq!(peds[0].look_at, Some(99));
        assert_eq!(peds[1].look_at, None);
    }

    #[test]
    fn rva_4f0e0_try_go_to_ass_hole_assigns_route_on_ground() {
        assert_eq!(TRY_GO_TO_ASS_HOLE_ENTRY, 0x44f0e0);
        #[derive(Default)]
        struct ParkingBackend {
            set_nodes: Vec<usize>,
        }
        impl TrafficParkingBackend for ParkingBackend {
            fn civil_mask_by_model(&mut self, _: &str) -> u32 {
                0x1
            }
            fn player_civil_mask_by_model(&mut self, ped_model_basename: &str) -> u32 {
                assert_eq!(ped_model_basename, "civ01.i3d");
                0x1
            }
            fn get_placement_from_tck1(
                &mut self,
                _: TrafficCarId,
                seat: i32,
                flag: bool,
            ) -> Option<TrafficCarPlacement> {
                assert_eq!(seat, 0);
                assert!(flag);
                Some(TrafficCarPlacement {
                    position: [10.0, 0.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                })
            }
            fn get_navigation_points(
                &mut self,
                _: TrafficCarId,
                margin: f32,
            ) -> TrafficCarNavPoints {
                assert_eq!(margin, 0.5);
                TrafficCarNavPoints {
                    p1: [1.0, 0.0, 0.0],
                    p2: [2.0, 0.0, 0.0],
                    p3: [20.0, 0.0, 0.0],
                    p4: [21.0, 0.0, 0.0],
                }
            }
            fn test_line_v(&mut self, start: [f32; 3], delta: [f32; 3]) -> Option<[f32; 3]> {
                assert_eq!(delta, [0.0, -3.0, 0.0]);
                Some([start[0], 0.5, start[2]])
            }
            fn set_new_node(&mut self, element_index: usize) {
                self.set_nodes.push(element_index);
            }
        }
        let mut peds = [TrafficPedestrian {
            active: true,
            frame: Some(1),
            frame_file_name: r"models\civ01.i3d".into(),
            pos: [0.0, 0.0, 0.0],
            frame_world_pos: [0.0, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
            target: [15.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        }];
        let cars = [TrafficParkedCarView {
            car: 42,
            model_name: "bolt_ace".into(),
            frame_world_pos: [10.0, 0.0, 1.0],
            frame_matrix: SMatrix::identity(),
            time_parking_ms: 15_001,
            is_being_stolen: false,
        }];
        let mut backend = ParkingBackend::default();
        let assigned = try_go_to_ass_hole(true, &mut peds, &cars, &mut backend);
        assert_eq!(
            assigned,
            Some(TrafficAssHoleAssignment {
                element_index: 0,
                car: 42
            })
        );
        assert_eq!(peds[0].car, Some(42));
        assert_eq!(peds[0].num_way, 3);
        assert!(!peds[0].detour);
        assert_eq!(peds[0].way[0], [10.0, 0.51, 0.0]);
        assert_eq!(peds[0].way[1], [1.0, 0.51, 0.0]);
        assert_eq!(peds[0].way[2], [2.0, 0.51, 0.0]);
        assert_eq!(backend.set_nodes, vec![0]);
    }

    #[test]
    fn rva_4f7d0_generate_passenger_for_taxi_picks_sidewalk_waver() {
        assert_eq!(GENERATE_PASSENGER_FOR_TAXI_ENTRY, 0x44f7d0);
        struct TaxiStub {
            rolls: std::collections::VecDeque<u32>,
        }
        impl TrafficTaxiBackend for TaxiStub {
            fn rnd(&mut self, _: u32) -> u32 {
                self.rolls.pop_front().unwrap_or(0)
            }
            fn apply_wave_animation(
                &mut self,
                _: usize,
                _: &'static str,
                blend: f32,
                start: f32,
                looped: bool,
                ext_id: u32,
            ) -> bool {
                assert_eq!(blend, 0.9);
                assert_eq!(start, 0.0);
                assert!(!looped);
                assert_eq!(ext_id, TRAFFIC_WAVE_ANIM_ID);
                true
            }
        }
        let mut timer = -1;
        let ctx = TrafficTaxiContext {
            has_player: true,
            player_car_type: Some(TRAFFIC_ACTOR_CAR),
            timer_indicator_shown: false,
            player_seat: 0,
            car_speed: 10.0,
            taxi_point_count: 1,
            police_active: false,
            police_angry_at_player: 0,
            car_seat_occupied: vec![true, false],
            car_world_pos: [0.0, 0.0, 0.0],
            car_world_dir: [0.0, 0.0, 1.0],
        };
        let mut peds = [TrafficPedestrian {
            active: true,
            on_sidewalk: true,
            frame_world_pos: [0.0, 0.0, 30.0],
            ..TrafficPedestrian::default()
        }];
        let mut backend = TaxiStub {
            rolls: [2, 1].into_iter().collect(),
        };
        let spawned = generate_passenger_for_taxi(&mut timer, &ctx, &mut peds, &mut backend);
        assert_eq!(
            spawned,
            Some(TrafficTaxiPassengerSpawn {
                element_index: 0,
                anim_name: "Mavani02 HPT.i3d",
                anim_applied: true,
            })
        );
        assert!(peds[0].waving);
        assert_eq!(timer, 2 * 524 + 500 + 4000);
    }

    #[test]
    fn rva_50f00_add_free_person_binds_and_activates() {
        assert_eq!(ADD_FREE_PERSON_ENTRY, 0x450f00);
        #[derive(Default)]
        struct FreeStub {
            next: usize,
            calls: Vec<(usize, bool, bool)>,
        }
        impl TrafficFreePersonBackend for FreeStub {
            fn allocate_element(&mut self) -> usize {
                let id = self.next;
                self.next += 1;
                id
            }
            fn set_model(&mut self, _: usize, model: TrafficModelId) -> bool {
                model != 0
            }
            fn activate_free(&mut self, element: usize, both_nets: bool, look_ahead: bool) -> bool {
                self.calls.push((element, both_nets, look_ahead));
                true
            }
        }
        let mut backend = FreeStub::default();
        assert_eq!(
            add_free_person(7, Some(2), true, &mut backend),
            TrafficFreePersonOutcome {
                element: 0,
                model_bound: true,
                activated: true,
            }
        );
        assert_eq!(backend.calls, vec![(0, true, true)]);
    }

    #[test]
    fn rva_512a0_vyfun_od_te_masiny_dismisses_car_walkers() {
        assert_eq!(VYFUN_OD_TE_MASINY_ENTRY, 0x4512a0);
        #[derive(Default)]
        struct DismissStub(Vec<usize>);
        impl TrafficCarDismissBackend for DismissStub {
            fn set_new_node(&mut self, element_index: usize) {
                self.0.push(element_index);
            }
        }
        let mut peds = [TrafficPedestrian {
            active: true,
            car: Some(7),
            num_way: 0,
            way: [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 4.0, 5.0]],
            ..TrafficPedestrian::default()
        }];
        let mut backend = DismissStub::default();
        assert_eq!(
            vyfun_od_te_masiny(Some(7), &mut peds, &mut backend),
            vec![0]
        );
        assert_eq!(peds[0].car, None);
        assert_eq!(peds[0].way[0], [3.0, 4.0, 5.0]);
        assert_eq!(peds[0].num_way, 2);
        assert_eq!(backend.0, vec![0]);
    }

    #[test]
    fn rva_50450_explosion_applies_falloff_hit() {
        assert_eq!(EXPLOSION_ENTRY, 0x450450);
        #[derive(Default)]
        struct ExpStub(Vec<(usize, i32, u32, f32)>);
        impl TrafficExplosionBackend for ExpStub {
            fn test_line_h_static(&mut self, _: [f32; 3], _: [f32; 3]) -> bool {
                false
            }
            fn hit_element(
                &mut self,
                element_index: usize,
                hit_type: i32,
                _: [f32; 3],
                part: u32,
                attacker: Option<TrafficActorId>,
                damage: f32,
            ) {
                assert_eq!(attacker, None);
                self.0.push((element_index, hit_type, part, damage));
            }
        }
        let peds = [TrafficPedestrian {
            active: true,
            pos: [5.0, 0.0, 0.0],
            ..TrafficPedestrian::default()
        }];
        let mut backend = ExpStub::default();
        let hits = traffic_explosion(true, [0.0, 0.0, 0.0], 10.0, 100.0, &peds, &mut backend);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].direction, [1.0, 0.0, 0.0]);
        assert!((hits[0].damage - 50.0).abs() < 1e-5);
        assert_eq!(
            backend.0,
            vec![(0, TRAFFIC_HIT_EXPLOSION, TRAFFIC_HIT_PART_BODY, 50.0)]
        );
    }

    #[test]
    fn rva_509d0_new_panic_stores_pos_and_panics_living_active() {
        assert_eq!(NEW_PANIC_ENTRY, 0x4509d0);
        #[derive(Default)]
        struct PanicStub {
            ended: Vec<usize>,
            panicked: Vec<usize>,
        }
        impl TrafficPanicBackend for PanicStub {
            fn end_mavani_na_taxi(&mut self, element_index: usize) {
                self.ended.push(element_index);
            }
            fn set_panic(&mut self, element_index: usize) {
                self.panicked.push(element_index);
            }
        }
        let mut last_panic = [0.0; 3];
        let mut peds = [
            TrafficPedestrian {
                active: true,
                waving: true,
                ..TrafficPedestrian::default()
            },
            TrafficPedestrian {
                active: true,
                dead: true,
                waving: true,
                ..TrafficPedestrian::default()
            },
        ];
        let mut backend = PanicStub::default();
        let outcome = traffic_new_panic(&mut last_panic, [4.0, 5.0, 6.0], &mut peds, &mut backend);
        assert_eq!(last_panic, [4.0, 5.0, 6.0]);
        assert_eq!(outcome.ended_waving_count, 2);
        assert_eq!(outcome.panicked_indices, vec![0]);
        assert_eq!(backend.ended, vec![1, 0]);
        assert_eq!(backend.panicked, vec![0]);
    }

    #[test]
    fn rva_4e870_player_promluvil_dispatches_to_matching_frame() {
        assert_eq!(PLAYER_PROMLUVIL_NA_TEHO_CHUJA_ENTRY, 0x44e870);
        #[derive(Default)]
        struct TalkStub(Vec<usize>);
        impl TrafficTalkBackend for TalkStub {
            fn player_na_mne_mluvi(&mut self, element_index: usize) {
                self.0.push(element_index);
            }
        }
        let peds = [TrafficPedestrian {
            frame: Some(0x1234),
            ..TrafficPedestrian::default()
        }];
        let mut backend = TalkStub::default();
        assert_eq!(
            player_promluvil_na_teho_chuja(0x1234, &peds, &mut backend),
            Some(0)
        );
        assert_eq!(backend.0, vec![0]);
    }

    #[test]
    fn rva_56fa0_activate_free_reports_unsupported() {
        // C_traffic_element::ActivateFree GAME RVA 0x56fa0 (VA 0x456fa0).
        assert_eq!(ACTIVATE_FREE_ENTRY, 0x456fa0);
        assert_eq!(
            activate_free_traffic_element(true, false),
            Err(TrafficGeneratorError::Unsupported { entry: 0x456fa0 })
        );
        assert_eq!(
            activate_free_traffic_element(false, false),
            Err(TrafficGeneratorError::Unsupported { entry: 0x456fa0 })
        );
    }

    #[test]
    fn rva_51860_set_new_node_reports_unsupported() {
        // C_traffic_element::SetNewNode GAME RVA 0x51860 (VA 0x451860).
        assert_eq!(SET_NEW_NODE_ENTRY, 0x451860);
        assert_eq!(
            set_new_node_traffic_element(),
            Err(TrafficGeneratorError::Unsupported { entry: 0x451860 })
        );
    }

    #[test]
    fn rva_52ca0_end_mavani_reports_unsupported() {
        // C_traffic_element::EndMavaniNaTaxi GAME RVA 0x52ca0 (VA 0x452ca0).
        assert_eq!(END_MAVANI_NA_TAXI_ENTRY, 0x452ca0);
        assert_eq!(
            end_mavani_na_taxi_element(),
            Err(TrafficGeneratorError::Unsupported { entry: 0x452ca0 })
        );
    }

    #[test]
    fn rva_587c0_deactivate_element_reports_unsupported() {
        // C_traffic_element::Deactivate GAME RVA 0x587c0 (VA 0x4587c0).
        assert_eq!(DEACTIVATE_TRAFFIC_ELEMENT_ENTRY, 0x4587c0);
        assert_eq!(
            deactivate_traffic_element(),
            Err(TrafficGeneratorError::Unsupported { entry: 0x4587c0 })
        );
    }

    #[test]
    fn rva_4ccf0_don_ocas_hit_dispatches_stroke_and_skeleton() {
        assert_eq!(DON_OCAS_HIT_ENTRY, 0x44ccf0);
        #[derive(Default)]
        struct HitStub {
            hits: Vec<(usize, i32, u32, f32)>,
            particles: usize,
            police_reports: usize,
        }
        impl DonOcasHitBackend for HitStub {
            fn end_mavani_na_taxi(&mut self, _: usize) {}
            fn hit_element(
                &mut self,
                element_index: usize,
                hit_type: i32,
                _: [f32; 3],
                part: u32,
                _: Option<TrafficActorId>,
                damage: f32,
            ) {
                self.hits.push((element_index, hit_type, part, damage));
            }
            fn create_particle(&mut self, _: u32, _: [f32; 3], _: [f32; 3], _: u32) {
                self.particles += 1;
            }
            fn police_assault_reported(&mut self, _: Option<TrafficActorId>) {
                self.police_reports += 1;
            }
            fn test_shot_skeleton(
                &mut self,
                _: TrafficFrameId,
                _: [f32; 3],
                _: [f32; 3],
                _: f32,
            ) -> u32 {
                6
            }
        }
        let mut peds = [TrafficPedestrian {
            frame: Some(9),
            waving: true,
            energy: 75.0,
            model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
            ..TrafficPedestrian::default()
        }];
        let mut backend = HitStub::default();
        let params = DonOcasHitParams {
            hit_type: TRAFFIC_HIT_STROKE,
            v1: [0.0, 0.0, 1.0],
            v2: [1.0, 0.0, 0.0],
            v3: [0.0, 1.0, 0.0],
            damage: 5.0,
            attacker: None,
            flags: 0,
            frame: 9,
            particles_option: TRAFFIC_OPTION_MEDIUM,
        };
        assert!(don_ocas_hit(&params, &mut peds, &mut backend));
        assert!(!peds[0].waving);
        assert_eq!(
            backend.hits,
            vec![(0, TRAFFIC_HIT_STROKE, TRAFFIC_HIT_PART_BODY, 5.0)]
        );
        assert_eq!(backend.particles, 1);
        assert_eq!(backend.police_reports, 1);
    }

    #[test]
    fn rva_4d1c0_don_ocas_get_bound_points_appends_diamond() {
        assert_eq!(DON_OCAS_GET_BOUND_POINTS_2D_ENTRY, 0x44d1c0);
        let mut pts = Vec::new();
        assert!(don_ocas_get_bound_points_2d(&mut pts, [3.0, 99.0, -2.0]));
        assert_eq!(
            pts,
            vec![[3.7, -2.0], [2.3, -2.0], [3.0, -1.3], [3.0, -2.7]]
        );
    }
}
