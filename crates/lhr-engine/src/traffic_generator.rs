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

/// Game-global city-traffic visibility latch (`SETCITYTRAFFICVISIBLE`).
/// Kept for lightweight state inspection; the full `C_game::SetTrafficVisible`
/// (`Game.exe` VA `0x5a8470`, RVA `0x1a8470`) implementation is
/// [`game_set_traffic_visible`].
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

/// `C_game::SetTrafficVisible` entry (`Game.exe` VA `0x5a8470`, RVA `0x1a8470`,
/// `mafia-re/game/mission/game.cpp:2731-2737`).
pub const GAME_SET_TRAFFIC_VISIBLE_ENTRY: u32 = 0x5a8470;

/// Outcome of [`game_set_traffic_visible`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameSetTrafficVisibleOutcome {
    pub pedestrians_changed: bool,
    pub updated_cars: usize,
    pub salina_v_kine: bool,
}

/// `C_game::SetTrafficVisible(bool visible)` (`Game.exe` VA `0x5a8470`, RVA
/// `0x1a8470`, `mafia-re/game/mission/game.cpp:2731-2737`):
/// shows or hides pedestrian traffic via `C_traffic_generator::SetVisible`,
/// then flips `visible = !visible` to hide/show car traffic via
/// `C_traffic_car::Scipni(!visible)` and updates `C_railway::salina_v_kine`.
pub fn game_set_traffic_visible<
    P: TrafficElementBackend,
    C: crate::traffic_car_actor::TrafficScipniBackend,
>(
    visible: bool,
    ped_tick: &mut TrafficTickState,
    ped_elements: &[TrafficElementMarker],
    ped_backend: &mut P,
    car_statics: &mut crate::traffic_car_actor::TrafficCarStatics,
    car_backend: &mut C,
    railway_globals: &mut crate::railway_actor::RailwayGlobalState,
) -> Result<GameSetTrafficVisibleOutcome, String> {
    let pedestrians_changed = ped_tick.set_visible(visible, ped_elements, ped_backend)?;
    let hidden = !visible;
    let updated_cars = crate::traffic_car_actor::scipni(car_statics, hidden, car_backend);
    railway_globals.set_salina_v_kine(hidden);
    Ok(GameSetTrafficVisibleOutcome {
        pedestrians_changed,
        updated_cars,
        salina_v_kine: railway_globals.salina_v_kine,
    })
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

    /// Convenience alias for [`Self::set_global_valid_scream`] (`CMD_NPC_SHUTUP` 379).
    pub fn set_valid_scream(&mut self, valid: bool) {
        self.set_global_valid_scream(valid);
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
/// `WEBF_PEDESTRIAN` (`mafia-re/game/ai/pathweb.h:49`).
pub const TRAFFIC_WEBF_PEDESTRIAN: u16 = 0x1;
/// `WEBF_WALK_AREA` (`mafia-re/game/ai/pathweb.h:52`).
pub const TRAFFIC_WEBF_WALK_AREA: u16 = 0x2;
/// `POLICEACT_KILL_CAR` (`mafia-re/game/ai/jp_ai_prislusnici.h:51`).
pub const TRAFFIC_POLICEACT_KILL_CAR: u32 = 0;
/// Console text ID emitted when a pedestrian reports the player to police
/// (`mafia-re/game/ai/C_person_traffic.cpp:1685`).
pub const TRAFFIC_CONSOLE_POLICE_CALLED_TEXT_ID: u32 = 0x836;
/// Console text color emitted alongside [`TRAFFIC_CONSOLE_POLICE_CALLED_TEXT_ID`]
/// (`mafia-re/game/ai/C_person_traffic.cpp:1685`).
pub const TRAFFIC_CONSOLE_POLICE_CALLED_COLOR: u32 = 0xffff_0000;
/// `VOICE_CALL_POLICE` (`mafia-re/game/actors/C_human.h:127`).
pub const TRAFFIC_VOICE_CALL_POLICE: i32 = 0xb0;
/// `HUMAN_VOICE_POLICE` (`mafia-re/game/actors/C_human.h:97`).
pub const TRAFFIC_HUMAN_VOICE_POLICE: u8 = 10;
/// `HUMAN_VOICE_TRAFFIC_MALE` (`mafia-re/game/actors/C_human.h:98`).
pub const TRAFFIC_HUMAN_VOICE_TRAFFIC_MALE: u8 = 0x1a;
/// `HUMAN_VOICE_TRAFFIC_FEMALE` (`mafia-re/game/actors/C_human.h:99`).
pub const TRAFFIC_HUMAN_VOICE_TRAFFIC_FEMALE: u8 = 0x1d;
/// `SHADOW_TYPE_HUMAN` (`mafia-re/game/mission/game.h:54`).
pub const TRAFFIC_SHADOW_TYPE_HUMAN: u32 = 0;
/// `SHADOW_MODEL_MAN` (`mafia-re/game/ai/C_person_traffic.cpp:45`).
pub const TRAFFIC_SHADOW_MODEL_MAN: u32 = 2;
/// `SHADOW_MODEL_WOMAN` (`mafia-re/game/ai/C_person_traffic.cpp:46`).
pub const TRAFFIC_SHADOW_MODEL_WOMAN: u32 = 3;
/// Blend speed passed to `machine->DelExtendedAnim(4.0f)` in
/// `C_traffic_element::EndMavaniNaTaxi` (`mafia-re/game/ai/C_person_traffic.cpp:1946`).
pub const TRAFFIC_WAVE_STOP_BLEND_SPEED: f32 = 4.0;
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
    if !sq.is_finite() {
        return [0.0, 0.0, 1.0];
    }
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
    if !denom.is_finite() || denom < TRAFFIC_MRG_ZERO {
        return 0.0;
    }
    let ratio = vec3_dot(a, b) / denom;
    if !ratio.is_finite() {
        return 0.0;
    }
    ratio.clamp(-1.0, 1.0).acos()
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
    pub machine: Option<u32>,
    pub dog_head: Option<TrafficFrameId>,
    pub umbrella: Option<TrafficFrameId>,
    pub keep_alive: i32,
    pub invisible_time: i32,
    pub node: i32,
    pub node_width: f32,
    pub fall_speed: f32,
    pub no_ground_count: i32,
    pub prev_node: i32,
    pub alpha_dir: i32,
    pub coll_wait: i32,
    pub in_coll: bool,
    pub anim_next: i32,
    pub anim_after: i32,
    pub anim_once: bool,
    pub anim_after_once: bool,
    pub ground_timer: i32,
    pub has_neck_pose: bool,
    pub neck_reset: bool,
    pub wait_time: i32,
    pub line_walk: bool,
    pub running: bool,
    pub turning: bool,
    pub made_human: bool,
    pub hit_car: Option<TrafficCarId>,
    pub hit_wait: bool,
    pub walk: i32,
    pub target_human: Option<TrafficActorId>,
    pub web_flags: u16,
    pub voice: u8,
    pub greet_timer: i32,
    pub may_greet: bool,
    pub greeted: bool,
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
            machine: None,
            dog_head: None,
            umbrella: None,
            keep_alive: 0,
            invisible_time: 0,
            node: -1,
            node_width: 0.0,
            fall_speed: -1.0,
            no_ground_count: 0,
            prev_node: -1,
            alpha_dir: 0,
            coll_wait: 0,
            in_coll: false,
            anim_next: 0,
            anim_after: 0,
            anim_once: false,
            anim_after_once: false,
            ground_timer: 0,
            has_neck_pose: false,
            neck_reset: false,
            wait_time: 0,
            line_walk: false,
            running: false,
            turning: false,
            made_human: false,
            hit_car: None,
            hit_wait: false,
            walk: 0,
            target_human: None,
            web_flags: TRAFFIC_WEBF_PEDESTRIAN,
            voice: 0,
            greet_timer: 0,
            may_greet: false,
            greeted: false,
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
/// `C_traffic_element::ActivateFree` entry (`Game.exe` VA `0x456fa0`, RVA
/// `0x56fa0`, `mafia-re/game/ai/C_person_traffic.cpp:3135-3256`): activates a
/// free pedestrian from its current model placement.
pub const ACTIVATE_FREE_ENTRY: u32 = 0x456fa0;
/// `C_traffic_element::SetNewNode` entry (`Game.exe` VA `0x451860`, RVA
/// `0x51860`, `mafia-re/game/ai/C_person_traffic.cpp:1671-1802`): advances a
/// pedestrian along its `way` queue or picks the next walking-web node.
pub const SET_NEW_NODE_ENTRY: u32 = 0x451860;
/// `C_traffic_element::EndMavaniNaTaxi` entry (`Game.exe` VA `0x452ca0`, RVA
/// `0x52ca0`, `mafia-re/game/ai/C_person_traffic.cpp:1943-1948`): stops the
/// taxi-waving extended animation and clears `waving`.
pub const END_MAVANI_NA_TAXI_ENTRY: u32 = 0x452ca0;
/// `C_traffic_element::Deactivate` entry (`Game.exe` VA `0x4587c0`, RVA
/// `0x587c0`, `mafia-re/game/ai/C_person_traffic.cpp:3509-3547`): removes the
/// pedestrian from the active scene, collision grid, shadows, and look-ats.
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
    let mut hits = Vec::new();
    for index in (0..elements.len()).rev() {
        let e = &elements[index];
        if !e.active {
            continue;
        }
        if let Some(hit) = traffic_explosion_hit(index, e.pos, pos, range, power, backend, |b| {
            e.child_world_positions
                .iter()
                .any(|&wp| !b.test_line_h_static(pos, vec3_sub(wp, pos)))
        }) {
            hits.push(hit);
        }
    }
    hits
}

// Shared by the slice traversal and the live city. Only consult a model's
// children when the root is in range and the first line is obstructed.
pub(crate) fn traffic_explosion_hit<B: TrafficExplosionBackend + ?Sized>(
    index: usize,
    target: [f32; 3],
    pos: [f32; 3],
    range: f32,
    power: f32,
    backend: &mut B,
    visible_child: impl FnOnce(&mut B) -> bool,
) -> Option<TrafficExplosionHit> {
    let dir = vec3_sub(target, pos);
    if vec3_square(dir) > range * range
        || (backend.test_line_h_static(pos, dir) && !visible_child(backend))
    {
        return None;
    }
    let mut k = 1.0 - vec3_magnitude(dir) / range;
    if k < 0.0 {
        k = 0.0;
    }
    let direction = vec3_normalize(dir);
    let damage = k * power;
    backend.hit_element(
        index,
        TRAFFIC_HIT_EXPLOSION,
        direction,
        TRAFFIC_HIT_PART_BODY,
        None,
        damage,
    );
    Some(TrafficExplosionHit {
        element_index: index,
        direction,
        damage,
    })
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

/// One directed edge in the pedestrian walking web (`C_web_connection`,
/// `mafia-re/game/ai/pathweb.h:69-111`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficWebConnection {
    pub node: u16,
    pub flags: u16,
}

/// One node in the pedestrian walking web (`C_web_node`,
/// `mafia-re/game/ai/pathweb.h:113-160`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficWebNode {
    pub pos: [f32; 3],
    pub flags: u16,
    /// Width in centimetres in the low 16 bits (`(width & 0xffff) / 100.0`).
    pub width: u32,
    pub conns: Vec<TrafficWebConnection>,
}

/// Backend boundary for `C_traffic_element::ActivateFree`
/// (`Game.exe` VA `0x456fa0`, RVA `0x56fa0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:3135-3256`).
pub trait TrafficActivateFreeBackend {
    fn frame_get_pos(&mut self, frame: TrafficFrameId) -> [f32; 3];
    fn frame_get_dir(&mut self, frame: TrafficFrameId) -> [f32; 3];
    fn get_near_node(&mut self, pos: [f32; 3], radius: f32, flags: u16) -> i32;
    fn set_frame_on(&mut self, frame: TrafficFrameId, on: bool);
    fn frame_set_pos(&mut self, frame: TrafficFrameId, pos: [f32; 3]);
    fn frame_set_dir(&mut self, frame: TrafficFrameId, dir: [f32; 3], roll: f32);
    fn frame_update(&mut self, frame: TrafficFrameId);
    fn frame_get_world_pos(&mut self, frame: TrafficFrameId) -> [f32; 3];
    fn set_frame_sector_pos(&mut self, frame: TrafficFrameId, world_pos: [f32; 3]);
    fn frame_tick(&mut self, frame: TrafficFrameId, time_ms: u32);
    fn add_element(&mut self) -> Option<u32>;
    fn init_machine(&mut self, machine: u32);
    fn set_alpha(&mut self, alpha: f32);
    fn rnd(&mut self, limit: u32) -> u32;
    fn neck_set_dir(&mut self, dir: [f32; 3], roll: f32);
    fn dyn_insert_coll(&mut self);
    fn add_frame_for_shadow(&mut self, frame: TrafficFrameId, shadow_type: u32, shadow_model: u32);
    fn add_using_object(&mut self);
    fn find_child_frame(&mut self, frame: TrafficFrameId, name: &str) -> Option<TrafficFrameId>;
    fn frame_set_scale(&mut self, frame: TrafficFrameId, scale: [f32; 3]);
}

/// `C_traffic_element::ActivateFree(bool both_nets, bool look_ahead)`
/// (`Game.exe` VA `0x456fa0`, RVA `0x56fa0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:3135-3256`):
/// activates a free pedestrian from its current model placement, finding the
/// nearest walking-web node (5 m ahead when `look_ahead` is true), picking
/// `prev_node` as the connected neighbor minimizing the angle to `pos - node`,
/// positioning/updating the frame and scene sector, attaching the animation
/// machine, initializing walk/energy/voice/collision/shadow/using-object
/// state, incrementing `generator->num_active` if owned by a generator, and
/// resetting the `"neck"` child frame scale to `(1, 1, 1)`.
pub fn activate_free_traffic_element<B: TrafficActivateFreeBackend + ?Sized>(
    element: &mut TrafficPedestrian,
    both_nets: bool,
    look_ahead: bool,
    web_nodes: &[TrafficWebNode],
    generator_num_active: Option<&mut i32>,
    backend: &mut B,
) -> bool {
    let Some(frame) = element.frame else {
        return false;
    };
    if both_nets {
        element.web_flags = TRAFFIC_WEBF_PEDESTRIAN | TRAFFIC_WEBF_WALK_AREA;
    }
    element.pos = backend.frame_get_pos(frame);
    let mut dir = backend.frame_get_dir(frame);
    dir[1] = 0.0;
    element.dir = vec3_normalize(dir);

    let query_pos = if look_ahead {
        vec3_add(element.pos, vec3_scale(element.dir, 5.0))
    } else {
        element.pos
    };
    let near = backend.get_near_node(query_pos, -1.0, element.web_flags);
    element.node = near;
    if near < 0 {
        return false;
    }
    let Some(node) = web_nodes.get(near as usize) else {
        return false;
    };
    if node.conns.is_empty() {
        return false;
    }

    element.dog_head = None;
    element.umbrella = None;
    element.waving = false;
    element.prev_node = -1;

    let mut best = 10.0_f32;
    let from = node.pos;
    let me = vec3_sub(element.pos, from);
    for conn in node.conns.iter().rev() {
        let Some(other) = web_nodes.get(usize::from(conn.node)) else {
            continue;
        };
        let to = vec3_sub(other.pos, from);
        let angle = vec3_angle_to(to, me);
        if angle < best {
            best = angle;
            element.prev_node = i32::from(conn.node);
        }
    }
    if element.prev_node == -1 {
        element.prev_node = i32::from(node.conns[0].node);
    }

    element.node_width = f32::from((node.width & 0xffff) as u16) / 100.0;
    element.target = node.pos;
    element.active = true;
    element.keep_alive = 2;

    backend.set_frame_on(frame, true);
    backend.frame_set_pos(frame, element.pos);
    backend.frame_set_dir(frame, element.dir, 0.0);
    backend.frame_update(frame);
    let world_pos = backend.frame_get_world_pos(frame);
    element.frame_world_pos = world_pos;
    backend.set_frame_sector_pos(frame, world_pos);
    backend.frame_tick(frame, 1);

    element.machine = backend.add_element();
    if let Some(machine) = element.machine {
        backend.init_machine(machine);
    }

    element.ground_timer = 0;
    element.running = false;
    element.anim_next = TRAFFIC_ANIM_WALK1;
    element.anim = 0;
    element.anim_after = 0;
    element.anim_once = false;
    element.anim_after_once = true;
    element.num_way = -1;
    element.detour = false;
    element.fall_speed = -1.0;
    element.no_ground_count = 0;
    element.alpha = 1.0;
    backend.set_alpha(1.0);
    element.alpha_dir = 0;
    element.energy = backend.rnd(20).saturating_add(60) as f32;
    element.dead = false;
    element.look_at = None;
    element.neck_reset = false;
    if element.has_neck_pose {
        backend.neck_set_dir([0.0, 0.0, 1.0], 0.0);
    }
    element.wait_time = 0;
    element.line_walk = false;
    element.turning = false;
    element.fleeing = false;
    element.car = None;
    element.target_human = None;
    element.invisible_time = 0;
    element.made_human = false;
    let walk_limit = if is_police_kind(element.model_type[2]) {
        2
    } else {
        5
    };
    element.walk = backend.rnd(walk_limit) as i32;
    backend.dyn_insert_coll();
    element.in_coll = true;
    element.coll_wait = 0;
    element.hit_car = None;
    element.hit_wait = false;

    if !is_police_kind(element.model_type[2]) {
        let base_voice = if element.model_type[0] == 1 {
            TRAFFIC_HUMAN_VOICE_TRAFFIC_FEMALE
        } else {
            TRAFFIC_HUMAN_VOICE_TRAFFIC_MALE
        };
        element.voice = (backend.rnd(3) as u8).wrapping_add(base_voice);
        element.may_greet = true;
    } else {
        element.voice = (backend.rnd(2) as u8).wrapping_add(TRAFFIC_HUMAN_VOICE_POLICE);
        element.may_greet = false;
    }
    element.greet_timer = 0;
    element.greeted = false;

    let shadow_model = if element.model_type[0] == 1 {
        TRAFFIC_SHADOW_MODEL_WOMAN
    } else {
        TRAFFIC_SHADOW_MODEL_MAN
    };
    backend.add_frame_for_shadow(frame, TRAFFIC_SHADOW_TYPE_HUMAN, shadow_model);
    backend.add_using_object();

    if element.has_generator {
        if let Some(num_active) = generator_num_active {
            *num_active = num_active.wrapping_add(1);
        }
    }

    if let Some(neck_frame) = backend.find_child_frame(frame, "neck") {
        backend.frame_set_scale(neck_frame, [1.0, 1.0, 1.0]);
        backend.frame_update(neck_frame);
    }
    true
}

/// Scream parameters forwarded to `C_traffic_generator::ElementNewScream`
/// (`mafia-re/game/ai/C_person_traffic.cpp:1686-1687`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficScreamCall {
    pub voice_type: u8,
    pub voice_id: i32,
    pub pos: [f32; 3],
    pub near_range: f32,
    pub far_range: f32,
    pub mid: f32,
    pub mid_vol: f32,
}

/// Backend boundary for `C_traffic_element::SetNewNode`
/// (`Game.exe` VA `0x451860`, RVA `0x51860`,
/// `mafia-re/game/ai/C_person_traffic.cpp:1671-1802`).
pub trait TrafficSetNewNodeBackend {
    fn dalsi_chalpi_do_partie(
        &mut self,
        target_human: TrafficActorId,
        action: u32,
        range: f32,
    ) -> bool;
    fn is_player(&mut self, actor: TrafficActorId) -> bool;
    fn console_add_text_by_id(&mut self, text_id: u32, color: u32);
    fn element_new_scream(&mut self, call: TrafficScreamCall);
    fn create_model_frame(&mut self) -> TrafficFrameId;
    fn set_alpha(&mut self, alpha: f32);
    fn del_frame_for_shadow(&mut self, frame: TrafficFrameId, shadow_type: u32);
    fn duplicate_frame(&mut self, dst: TrafficFrameId, src: TrafficFrameId);
    fn add_frame_for_shadow(&mut self, frame: TrafficFrameId, shadow_type: u32, shadow_model: u32);
    fn link_frame_to_parent_of(&mut self, model: TrafficFrameId, src_frame: TrafficFrameId);
    fn chod_do_rici(&mut self, model: TrafficFrameId, car: TrafficCarId);
    fn deactivate(&mut self);
    fn get_near_node(&mut self, pos: [f32; 3], radius: f32, flags: u16) -> i32;
    fn rnd(&mut self, limit: u32) -> u32;
    /// Uniform random float in `[0.0, 1.0]` matching Mafia's 0-arg `rnd()`.
    fn rnd_unit(&mut self) -> f32;
}

/// `C_traffic_element::SetNewNode()` (`Game.exe` VA `0x451860`, RVA `0x51860`,
/// `mafia-re/game/ai/C_person_traffic.cpp:1671-1802`):
/// advances along `way` while `num_way > -1` (handling completion for
/// `target_human` police reporting, `car` boarding via `C_traffic_car::ChodDoRici`,
/// `detour` return to `node`, or nearest web node re-attachment), otherwise
/// chooses the next walking-web node (turning most away from `last_panic` when
/// `fleeing`, or picking a random non-backtracking eligible connection, falling
/// back to reversing `prev_node`/`node`), applies the random lateral offset
/// `side * rnd() * node_width * 0.9`, and narrows `web_flags` to
/// `WEBF_PEDESTRIAN` upon entering a pedestrian-net node.
pub fn set_new_node_traffic_element<B: TrafficSetNewNodeBackend + ?Sized>(
    element: &mut TrafficPedestrian,
    last_panic: [f32; 3],
    web_nodes: &[TrafficWebNode],
    backend: &mut B,
) -> bool {
    if element.num_way > -1 {
        element.num_way -= 1;
        if element.num_way < 0 {
            if let Some(target_human) = element.target_human {
                element.running = false;
                element.wait_time = 3000;
                if backend.dalsi_chalpi_do_partie(target_human, TRAFFIC_POLICEACT_KILL_CAR, 200.0) {
                    if backend.is_player(target_human) {
                        backend.console_add_text_by_id(
                            TRAFFIC_CONSOLE_POLICE_CALLED_TEXT_ID,
                            TRAFFIC_CONSOLE_POLICE_CALLED_COLOR,
                        );
                    }
                    let voice_id = (backend.rnd(3) as i32).wrapping_add(TRAFFIC_VOICE_CALL_POLICE);
                    backend.element_new_scream(TrafficScreamCall {
                        voice_type: element.voice,
                        voice_id,
                        pos: element.pos,
                        near_range: 1.0,
                        far_range: 30.0,
                        mid: 0.4,
                        mid_vol: 0.5,
                    });
                }
                element.target_human = None;
                return true;
            }
            if let Some(car) = element.car {
                let model = backend.create_model_frame();
                backend.set_alpha(1.0);
                if let Some(frame) = element.frame {
                    backend.del_frame_for_shadow(frame, TRAFFIC_SHADOW_TYPE_HUMAN);
                    backend.duplicate_frame(model, frame);
                    let shadow_model = if element.model_type[0] == 1 {
                        TRAFFIC_SHADOW_MODEL_WOMAN
                    } else {
                        TRAFFIC_SHADOW_MODEL_MAN
                    };
                    backend.add_frame_for_shadow(frame, TRAFFIC_SHADOW_TYPE_HUMAN, shadow_model);
                    backend.link_frame_to_parent_of(model, frame);
                }
                backend.chod_do_rici(model, car);
                element.car = None;
                backend.deactivate();
                return true;
            }
            if element.detour {
                if let Ok(node_idx) = usize::try_from(element.node) {
                    if let Some(node) = web_nodes.get(node_idx) {
                        element.target = node.pos;
                        element.node_width = f32::from((node.width & 0xffff) as u16) / 100.0;
                    }
                }
                return true;
            }
            let near = backend.get_near_node(element.pos, -1.0, element.web_flags);
            if near != -1 {
                if let Ok(node_idx) = usize::try_from(near) {
                    if let Some(node) = web_nodes.get(node_idx) {
                        element.node = near;
                        element.target = node.pos;
                        element.node_width = f32::from((node.width & 0xffff) as u16) / 100.0;
                        return true;
                    }
                }
            }
        } else if let Some(&way_point) = element.way.get(element.num_way as usize) {
            element.target = way_point;
        }
        return true;
    }

    let Ok(cur_idx) = usize::try_from(element.node) else {
        return false;
    };
    let Some(cur_node) = web_nodes.get(cur_idx) else {
        return false;
    };

    if element.fleeing {
        let away = vec3_sub(element.pos, last_panic);
        let mut best = 10.0_f32;
        for conn in cur_node.conns.iter().rev() {
            if (element.web_flags & conn.flags) != 0 {
                let Some(dest) = web_nodes.get(usize::from(conn.node)) else {
                    continue;
                };
                let angle = vec3_angle_to(vec3_sub(dest.pos, element.pos), away);
                if angle < best {
                    best = angle;
                    element.prev_node = element.node;
                    element.node = i32::from(conn.node);
                    element.target = dest.pos;
                }
            }
        }
        if best > 5.0 {
            std::mem::swap(&mut element.prev_node, &mut element.node);
            let Ok(back_idx) = usize::try_from(element.node) else {
                return false;
            };
            let Some(back_node) = web_nodes.get(back_idx) else {
                return false;
            };
            element.target = back_node.pos;
        }
    } else {
        let mut cnt = 0usize;
        for conn in cur_node.conns.iter().rev() {
            if (element.web_flags & conn.flags) != 0
                && i32::from(conn.node) != element.prev_node
                && usize::from(conn.node) < web_nodes.len()
            {
                cnt += 1;
            }
        }
        if cnt > 0 {
            let mut r = (backend.rnd(cnt as u32) as usize) % cnt;
            for conn in cur_node.conns.iter().rev() {
                if (element.web_flags & conn.flags) != 0
                    && i32::from(conn.node) != element.prev_node
                    && usize::from(conn.node) < web_nodes.len()
                {
                    if r == 0 {
                        element.prev_node = element.node;
                        element.node = i32::from(conn.node);
                        element.target = web_nodes[usize::from(conn.node)].pos;
                        break;
                    }
                    r -= 1;
                }
            }
        } else {
            std::mem::swap(&mut element.prev_node, &mut element.node);
            let Ok(back_idx) = usize::try_from(element.node) else {
                return false;
            };
            let Some(back_node) = web_nodes.get(back_idx) else {
                return false;
            };
            element.target = back_node.pos;
        }
    }

    let Some(dest_node) = usize::try_from(element.node)
        .ok()
        .and_then(|idx| web_nodes.get(idx))
    else {
        return false;
    };
    let Some(prev_node) = usize::try_from(element.prev_node)
        .ok()
        .and_then(|idx| web_nodes.get(idx))
    else {
        return false;
    };
    let d = vec3_sub(dest_node.pos, prev_node.pos);
    let side = vec3_normalize([-d[2], 0.0, d[0]]);
    element.node_width = f32::from((dest_node.width & 0xffff) as u16) / 100.0;
    let unit = backend.rnd_unit();
    let lateral = if unit.is_finite() {
        unit * element.node_width * 0.9
    } else {
        0.0
    };
    element.target = vec3_add(element.target, vec3_scale(side, lateral));
    if (dest_node.flags & TRAFFIC_WEBF_PEDESTRIAN) != 0 {
        element.web_flags = TRAFFIC_WEBF_PEDESTRIAN;
    }
    true
}

/// Backend boundary for `C_traffic_element::EndMavaniNaTaxi`
/// (`Game.exe` VA `0x452ca0`, RVA `0x52ca0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:1943-1948`).
pub trait TrafficEndWavingBackend {
    fn get_ext_id(&mut self, machine: u32) -> Option<u32>;
    fn del_extended_anim(&mut self, machine: u32, blend_speed: f32);
}

/// `C_traffic_element::EndMavaniNaTaxi()` (`Game.exe` VA `0x452ca0`, RVA
/// `0x52ca0`, `mafia-re/game/ai/C_person_traffic.cpp:1943-1948`):
/// if the pedestrian's animation machine currently plays `WAVE_ANIM_ID`
/// (`0xdca9`), removes the extended animation with blend speed `4.0`, and
/// unconditionally clears `waving`. Returns `true` when the extended animation
/// was removed.
pub fn end_mavani_na_taxi_element<B: TrafficEndWavingBackend + ?Sized>(
    element: &mut TrafficPedestrian,
    backend: &mut B,
) -> bool {
    let mut removed = false;
    if let Some(machine) = element.machine {
        if backend.get_ext_id(machine) == Some(TRAFFIC_WAVE_ANIM_ID) {
            backend.del_extended_anim(machine, TRAFFIC_WAVE_STOP_BLEND_SPEED);
            removed = true;
        }
    }
    element.waving = false;
    removed
}

/// Backend boundary for `C_traffic_element::Deactivate`
/// (`Game.exe` VA `0x4587c0`, RVA `0x587c0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:3509-3547`).
pub trait TrafficDeactivateBackend {
    fn stop_animation(&mut self, frame: TrafficFrameId, stage: u32);
    fn set_frame_on(&mut self, frame: TrafficFrameId, on: bool);
    fn stop_anims(&mut self, machine: u32);
    fn del_frame_for_shadow(&mut self, frame: TrafficFrameId, shadow_type: u32);
    fn del_element(&mut self, element_index: usize);
    fn dyn_erase_coll(&mut self, element_index: usize);
    fn del_using_object(&mut self, element_index: usize);
    fn find_child_frame(&mut self, frame: TrafficFrameId, name: &str) -> Option<TrafficFrameId>;
    fn release_frame(&mut self, frame: TrafficFrameId);
    fn destroy_model(&mut self, element_index: usize, frame: Option<TrafficFrameId>);
    fn delete_free_element(&mut self, element_index: usize);
}

/// Outcome of [`deactivate_traffic_element`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrafficDeactivateOutcome {
    pub stopped_machine: bool,
    pub cleared_look_ats: usize,
    pub released_dog_head: bool,
    pub released_umbrella: bool,
    pub decremented_generator: bool,
    pub destroyed_free_element: bool,
}

/// `C_traffic_element::Deactivate()` (`Game.exe` VA `0x4587c0`, RVA `0x587c0`,
/// `mafia-re/game/ai/C_person_traffic.cpp:3509-3547`):
/// marks `elements[element_index]` inactive, stops frame animation and turns
/// the frame off, stops and detaches `machine`, removes shadow, generator list
/// membership, dynamic collision, and using-object registration, clears any
/// other pedestrian's `look_at` referencing this element's `"neck"` child
/// frame (reverse scan), releases `dog_head` and `umbrella`, and either
/// decrements `generator->num_active` or destroys and deletes a free element.
pub fn deactivate_traffic_element<B: TrafficDeactivateBackend + ?Sized>(
    element_index: usize,
    elements: &mut [TrafficPedestrian],
    generator_num_active: Option<&mut i32>,
    backend: &mut B,
) -> Option<TrafficDeactivateOutcome> {
    if element_index >= elements.len() {
        return None;
    }

    let mut outcome = TrafficDeactivateOutcome::default();
    let frame = elements[element_index].frame;
    elements[element_index].active = false;
    if let Some(frame) = frame {
        backend.stop_animation(frame, 0);
        backend.set_frame_on(frame, false);
    }
    if let Some(machine) = elements[element_index].machine.take() {
        backend.stop_anims(machine);
        outcome.stopped_machine = true;
    }
    if let Some(frame) = frame {
        backend.del_frame_for_shadow(frame, TRAFFIC_SHADOW_TYPE_HUMAN);
    }
    backend.del_element(element_index);
    backend.dyn_erase_coll(element_index);
    elements[element_index].in_coll = false;
    backend.del_using_object(element_index);

    let neck_frame = frame.and_then(|f| backend.find_child_frame(f, "neck"));
    if let Some(neck) = neck_frame {
        for idx in (0..elements.len()).rev() {
            if idx != element_index && elements[idx].look_at == Some(neck) {
                elements[idx].look_at = None;
                outcome.cleared_look_ats += 1;
            }
        }
    }

    if let Some(dog_head) = elements[element_index].dog_head.take() {
        backend.release_frame(dog_head);
        outcome.released_dog_head = true;
    }
    if let Some(umbrella) = elements[element_index].umbrella.take() {
        backend.release_frame(umbrella);
        outcome.released_umbrella = true;
    }

    if elements[element_index].has_generator {
        if let Some(num_active) = generator_num_active {
            *num_active = num_active.wrapping_sub(1);
            outcome.decremented_generator = true;
        }
    } else {
        backend.destroy_model(element_index, elements[element_index].frame);
        elements[element_index].frame = None;
        backend.delete_free_element(element_index);
        outcome.destroyed_free_element = true;
    }

    Some(outcome)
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
        flags.set_valid_scream(true);
        assert!(flags.valid_scream());
        flags.set_valid_scream(false);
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
    fn rva_1a8470_game_set_traffic_visible_updates_peds_cars_and_railway() {
        use crate::railway_actor::RailwayGlobalState;
        use crate::traffic_car_actor::{TrafficCarStatics, TrafficListSlot, TrafficScipniBackend};

        assert_eq!(GAME_SET_TRAFFIC_VISIBLE_ENTRY, 0x5a8470);

        #[derive(Default)]
        struct PedLog {
            set_on: Vec<(usize, bool)>,
            fail: bool,
        }
        impl TrafficElementBackend for PedLog {
            fn set_frame_on(&mut self, index: usize, visible: bool) -> Result<(), String> {
                if self.fail {
                    return Err("ped frame failed".into());
                }
                self.set_on.push((index, visible));
                Ok(())
            }
        }

        #[derive(Default)]
        struct CarLog {
            night: bool,
            lights: Vec<(u32, bool)>,
            colls: Vec<(u32, bool, bool)>,
            frames: Vec<(u32, bool)>,
            updates: Vec<(u32, u32)>,
        }
        impl TrafficScipniBackend for CarLog {
            fn is_night_mission(&self) -> bool {
                self.night
            }
            fn get_upper_coll_on(&self, _car: u32) -> bool {
                true
            }
            fn set_main_lights(&mut self, car: u32, on: bool) {
                self.lights.push((car, on));
            }
            fn set_dynamic_colls_on(&mut self, car: u32, lower: bool, upper: bool) {
                self.colls.push((car, lower, upper));
            }
            fn set_frame_on(&mut self, frame: u32, on: bool) {
                self.frames.push((frame, on));
            }
            fn update_frame(&mut self, _frame: u32) {}
            fn update_car(&mut self, car: u32, time_ms: u32) {
                self.updates.push((car, time_ms));
            }
        }

        let mut ped_tick = TrafficTickState::default();
        let ped_elems = [
            TrafficElementMarker {
                active: true,
                dead: false,
                fleeing: false,
                waving: false,
                has_frame: true,
                car: None,
                pos_x: 0.0,
                pos_z: 0.0,
                dist: 0.0,
            },
            TrafficElementMarker {
                active: false,
                dead: false,
                fleeing: false,
                waving: false,
                has_frame: true,
                car: None,
                pos_x: 0.0,
                pos_z: 0.0,
                dist: 0.0,
            },
        ];
        let mut ped_log = PedLog::default();
        let mut car_statics = TrafficCarStatics::default();
        car_statics
            .v_elems
            .push(TrafficListSlot { frame: 10, car: 1 });
        car_statics
            .v_elems
            .push(TrafficListSlot { frame: 20, car: 2 });
        let mut car_log = CarLog {
            night: true,
            ..Default::default()
        };
        let mut railway = RailwayGlobalState::new();
        railway.salina_v_kine = true;

        // visible = true -> pedestrians on, scipni(false) shows cars, salina_v_kine = false.
        let outcome = game_set_traffic_visible(
            true,
            &mut ped_tick,
            &ped_elems,
            &mut ped_log,
            &mut car_statics,
            &mut car_log,
            &mut railway,
        )
        .unwrap();
        assert_eq!(
            outcome,
            GameSetTrafficVisibleOutcome {
                pedestrians_changed: true,
                updated_cars: 2,
                salina_v_kine: false,
            }
        );
        assert!(ped_tick.all_visible());
        assert!(!car_statics.scipni_vcil);
        assert!(!railway.salina_v_kine);
        assert_eq!(ped_log.set_on, vec![(0, true)]);
        assert_eq!(car_log.lights, vec![(2, true), (1, true)]);
        assert_eq!(car_log.frames, vec![(20, true), (10, true)]);

        // Calling visible = true again: SetVisible is a no-op, but Scipni and salina_v_kine still run.
        ped_log.set_on.clear();
        car_log.frames.clear();
        let repeat = game_set_traffic_visible(
            true,
            &mut ped_tick,
            &ped_elems,
            &mut ped_log,
            &mut car_statics,
            &mut car_log,
            &mut railway,
        )
        .unwrap();
        assert!(!repeat.pedestrians_changed);
        assert_eq!(repeat.updated_cars, 2);
        assert!(!repeat.salina_v_kine);
        assert!(ped_log.set_on.is_empty());
        assert_eq!(car_log.frames, vec![(20, true), (10, true)]);

        // visible = false -> pedestrians off, scipni(true) hides cars (night turns lights off), salina_v_kine = true.
        ped_log.set_on.clear();
        car_log.lights.clear();
        car_log.frames.clear();
        let hidden = game_set_traffic_visible(
            false,
            &mut ped_tick,
            &ped_elems,
            &mut ped_log,
            &mut car_statics,
            &mut car_log,
            &mut railway,
        )
        .unwrap();
        assert_eq!(
            hidden,
            GameSetTrafficVisibleOutcome {
                pedestrians_changed: true,
                updated_cars: 2,
                salina_v_kine: true,
            }
        );
        assert!(!ped_tick.all_visible());
        assert!(car_statics.scipni_vcil);
        assert!(railway.salina_v_kine);
        assert_eq!(ped_log.set_on, vec![(0, false)]);
        assert_eq!(car_log.lights, vec![(2, false), (1, false)]);
        assert_eq!(car_log.frames, vec![(20, false), (10, false)]);

        // Backend error during SetVisible propagates before Scipni or railway store.
        ped_log.fail = true;
        car_log.frames.clear();
        assert!(game_set_traffic_visible(
            true,
            &mut ped_tick,
            &ped_elems,
            &mut ped_log,
            &mut car_statics,
            &mut car_log,
            &mut railway,
        )
        .is_err());
        assert!(car_log.frames.is_empty());
        assert!(railway.salina_v_kine);
    }

    #[test]
    fn rva_56fa0_activate_free_places_pedestrian_and_handles_guards() {
        assert_eq!(ACTIVATE_FREE_ENTRY, 0x456fa0);

        struct ActivateStub {
            pos: [f32; 3],
            dir: [f32; 3],
            world_pos: [f32; 3],
            near_node: i32,
            near_queries: Vec<([f32; 3], f32, u16)>,
            machine: Option<u32>,
            neck_frame: Option<TrafficFrameId>,
            rolls: std::collections::VecDeque<u32>,
            events: Vec<String>,
        }
        impl ActivateStub {
            fn new() -> Self {
                Self {
                    pos: [10.0, 2.0, 0.0],
                    dir: [0.0, 5.0, 2.0],
                    world_pos: [10.0, 2.0, 0.0],
                    near_node: 0,
                    near_queries: Vec::new(),
                    machine: Some(77),
                    neck_frame: Some(501),
                    rolls: [7, 3, 2].into_iter().collect(),
                    events: Vec::new(),
                }
            }
        }
        impl TrafficActivateFreeBackend for ActivateStub {
            fn frame_get_pos(&mut self, _: TrafficFrameId) -> [f32; 3] {
                self.pos
            }
            fn frame_get_dir(&mut self, _: TrafficFrameId) -> [f32; 3] {
                self.dir
            }
            fn get_near_node(&mut self, pos: [f32; 3], radius: f32, flags: u16) -> i32 {
                self.near_queries.push((pos, radius, flags));
                self.near_node
            }
            fn set_frame_on(&mut self, frame: TrafficFrameId, on: bool) {
                self.events.push(format!("set_on:{frame}:{on}"));
            }
            fn frame_set_pos(&mut self, frame: TrafficFrameId, _: [f32; 3]) {
                self.events.push(format!("set_pos:{frame}"));
            }
            fn frame_set_dir(&mut self, frame: TrafficFrameId, _: [f32; 3], roll: f32) {
                assert_eq!(roll, 0.0);
                self.events.push(format!("set_dir:{frame}"));
            }
            fn frame_update(&mut self, frame: TrafficFrameId) {
                self.events.push(format!("update:{frame}"));
            }
            fn frame_get_world_pos(&mut self, _: TrafficFrameId) -> [f32; 3] {
                self.world_pos
            }
            fn set_frame_sector_pos(&mut self, frame: TrafficFrameId, _: [f32; 3]) {
                self.events.push(format!("sector:{frame}"));
            }
            fn frame_tick(&mut self, frame: TrafficFrameId, time_ms: u32) {
                self.events.push(format!("tick:{frame}:{time_ms}"));
            }
            fn add_element(&mut self) -> Option<u32> {
                self.events.push("add_element".into());
                self.machine
            }
            fn init_machine(&mut self, machine: u32) {
                self.events.push(format!("init_machine:{machine}"));
            }
            fn set_alpha(&mut self, alpha: f32) {
                self.events.push(format!("alpha:{alpha}"));
            }
            fn rnd(&mut self, limit: u32) -> u32 {
                self.events.push(format!("rnd:{limit}"));
                self.rolls.pop_front().unwrap_or(0)
            }
            fn neck_set_dir(&mut self, dir: [f32; 3], roll: f32) {
                assert_eq!(dir, [0.0, 0.0, 1.0]);
                assert_eq!(roll, 0.0);
                self.events.push("neck_dir".into());
            }
            fn dyn_insert_coll(&mut self) {
                self.events.push("dyn_insert".into());
            }
            fn add_frame_for_shadow(
                &mut self,
                frame: TrafficFrameId,
                shadow_type: u32,
                shadow_model: u32,
            ) {
                self.events
                    .push(format!("shadow:{frame}:{shadow_type}:{shadow_model}"));
            }
            fn add_using_object(&mut self) {
                self.events.push("using_add".into());
            }
            fn find_child_frame(
                &mut self,
                _: TrafficFrameId,
                name: &str,
            ) -> Option<TrafficFrameId> {
                assert_eq!(name, "neck");
                self.neck_frame
            }
            fn frame_set_scale(&mut self, frame: TrafficFrameId, scale: [f32; 3]) {
                assert_eq!(scale, [1.0, 1.0, 1.0]);
                self.events.push(format!("scale:{frame}"));
            }
        }

        let nodes = vec![
            TrafficWebNode {
                pos: [10.0, 2.0, 5.0],
                flags: TRAFFIC_WEBF_PEDESTRIAN,
                width: 0x0002_0096, // low 16 bits = 150 cm = 1.5 m
                conns: vec![
                    TrafficWebConnection {
                        node: 1,
                        flags: TRAFFIC_WEBF_PEDESTRIAN,
                    },
                    TrafficWebConnection {
                        node: 2,
                        flags: TRAFFIC_WEBF_PEDESTRIAN,
                    },
                ],
            },
            TrafficWebNode {
                pos: [10.0, 2.0, 0.0], // exact direction of me = pos - node[0] = (0,0,-5)
                flags: TRAFFIC_WEBF_PEDESTRIAN,
                width: 100,
                conns: vec![],
            },
            TrafficWebNode {
                pos: [10.0, 2.0, 10.0], // opposite direction
                flags: TRAFFIC_WEBF_PEDESTRIAN,
                width: 100,
                conns: vec![],
            },
        ];

        // 1. No frame -> false immediately.
        let mut ped = TrafficPedestrian::default();
        let mut stub = ActivateStub::new();
        assert!(!activate_free_traffic_element(
            &mut ped, true, true, &nodes, None, &mut stub
        ));
        assert!(stub.events.is_empty());

        // 2. GetNearNode returns -1 -> false.
        ped.frame = Some(42);
        stub.near_node = -1;
        assert!(!activate_free_traffic_element(
            &mut ped, true, true, &nodes, None, &mut stub
        ));
        assert_eq!(
            ped.web_flags,
            TRAFFIC_WEBF_PEDESTRIAN | TRAFFIC_WEBF_WALK_AREA
        );
        assert_eq!(stub.near_queries.len(), 1);
        assert_eq!(stub.near_queries[0].0, [10.0, 2.0, 5.0]); // pos + dir*5
        assert_eq!(stub.near_queries[0].1, -1.0);

        // 3. Node with 0 connections -> false.
        stub.near_node = 1;
        assert!(!activate_free_traffic_element(
            &mut ped, false, false, &nodes, None, &mut stub
        ));

        // 4. Full civilian woman activation with generator and neck pose + neck child.
        let mut ped = TrafficPedestrian {
            frame: Some(42),
            has_generator: true,
            has_neck_pose: true,
            model_type: [1, 0, 0], // woman civilian
            dog_head: Some(99),
            umbrella: Some(88),
            waving: true,
            dead: true,
            fleeing: true,
            car: Some(12),
            target_human: Some(33),
            hit_car: Some(44),
            hit_wait: true,
            ..TrafficPedestrian::default()
        };
        let mut stub = ActivateStub::new();
        let mut gen_active = 4;
        assert!(activate_free_traffic_element(
            &mut ped,
            true,
            true,
            &nodes,
            Some(&mut gen_active),
            &mut stub
        ));
        assert!(ped.active);
        assert_eq!(ped.keep_alive, 2);
        assert_eq!(ped.dir, [0.0, 0.0, 1.0]);
        assert_eq!(ped.node, 0);
        assert_eq!(ped.prev_node, 1);
        assert!((ped.node_width - 1.5).abs() < 1e-6);
        assert_eq!(ped.target, [10.0, 2.0, 5.0]);
        assert_eq!(ped.dog_head, None);
        assert_eq!(ped.umbrella, None);
        assert!(!ped.waving);
        assert_eq!(ped.machine, Some(77));
        assert_eq!(ped.anim_next, TRAFFIC_ANIM_WALK1);
        assert_eq!(ped.anim, 0);
        assert_eq!(ped.anim_after, 0);
        assert!(!ped.anim_once);
        assert!(ped.anim_after_once);
        assert_eq!(ped.num_way, -1);
        assert!(!ped.detour);
        assert_eq!(ped.fall_speed, -1.0);
        assert_eq!(ped.alpha, 1.0);
        assert_eq!(ped.energy, 67.0); // 7 + 60
        assert!(!ped.dead);
        assert!(!ped.fleeing);
        assert_eq!(ped.car, None);
        assert_eq!(ped.target_human, None);
        assert_eq!(ped.walk, 3);
        assert!(ped.in_coll);
        assert_eq!(ped.hit_car, None);
        assert!(!ped.hit_wait);
        assert_eq!(ped.voice, TRAFFIC_HUMAN_VOICE_TRAFFIC_FEMALE + 2);
        assert!(ped.may_greet);
        assert!(!ped.greeted);
        assert_eq!(gen_active, 5);
        assert!(stub.events.contains(&"shadow:42:0:3".to_string())); // WOMAN
        assert!(stub.events.contains(&"neck_dir".to_string()));
        assert!(stub.events.contains(&"scale:501".to_string()));
        assert!(stub.events.contains(&"update:501".to_string()));

        // 5. Police kind uses walk limit 2, police voice, may_greet = false, man shadow, no neck pose.
        let mut police = TrafficPedestrian {
            frame: Some(55),
            has_generator: false,
            has_neck_pose: false,
            model_type: [0, 0, TRAFFIC_KIND_POLICE_B],
            web_flags: TRAFFIC_WEBF_PEDESTRIAN,
            ..TrafficPedestrian::default()
        };
        let mut stub = ActivateStub::new();
        stub.rolls = [0, 1, 1].into_iter().collect();
        stub.neck_frame = None;
        let mut gen_active = 10;
        assert!(activate_free_traffic_element(
            &mut police,
            false,
            false,
            &nodes,
            Some(&mut gen_active),
            &mut stub
        ));
        assert_eq!(police.web_flags, TRAFFIC_WEBF_PEDESTRIAN);
        assert_eq!(police.walk, 1);
        assert_eq!(police.voice, TRAFFIC_HUMAN_VOICE_POLICE + 1);
        assert!(!police.may_greet);
        assert_eq!(gen_active, 10); // not incremented when !has_generator
        assert!(stub.events.contains(&"rnd:2".to_string()));
        assert!(stub.events.contains(&"shadow:55:0:2".to_string())); // MAN
        assert!(!stub.events.contains(&"neck_dir".to_string()));
    }

    #[test]
    fn rva_51860_set_new_node_covers_way_queue_fleeing_random_and_backtrack() {
        assert_eq!(SET_NEW_NODE_ENTRY, 0x451860);

        #[derive(Default)]
        struct NodeStub {
            dalsi_accept: bool,
            player_id: Option<TrafficActorId>,
            near_node: i32,
            rolls: std::collections::VecDeque<u32>,
            unit_roll: f32,
            next_model_frame: TrafficFrameId,
            console_texts: Vec<(u32, u32)>,
            screams: Vec<TrafficScreamCall>,
            car_boards: Vec<(TrafficFrameId, TrafficCarId)>,
            deactivated: usize,
            events: Vec<String>,
        }
        impl TrafficSetNewNodeBackend for NodeStub {
            fn dalsi_chalpi_do_partie(
                &mut self,
                target_human: TrafficActorId,
                action: u32,
                range: f32,
            ) -> bool {
                assert_eq!(action, TRAFFIC_POLICEACT_KILL_CAR);
                assert_eq!(range, 200.0);
                self.events.push(format!("dalsi:{target_human}"));
                self.dalsi_accept
            }
            fn is_player(&mut self, actor: TrafficActorId) -> bool {
                self.player_id == Some(actor)
            }
            fn console_add_text_by_id(&mut self, text_id: u32, color: u32) {
                self.console_texts.push((text_id, color));
            }
            fn element_new_scream(&mut self, call: TrafficScreamCall) {
                self.screams.push(call);
            }
            fn create_model_frame(&mut self) -> TrafficFrameId {
                self.next_model_frame += 1;
                self.events
                    .push(format!("create_model:{}", self.next_model_frame));
                self.next_model_frame
            }
            fn set_alpha(&mut self, alpha: f32) {
                self.events.push(format!("set_alpha:{alpha}"));
            }
            fn del_frame_for_shadow(&mut self, frame: TrafficFrameId, shadow_type: u32) {
                self.events
                    .push(format!("del_shadow:{frame}:{shadow_type}"));
            }
            fn duplicate_frame(&mut self, dst: TrafficFrameId, src: TrafficFrameId) {
                self.events.push(format!("dup:{dst}:{src}"));
            }
            fn add_frame_for_shadow(
                &mut self,
                frame: TrafficFrameId,
                shadow_type: u32,
                shadow_model: u32,
            ) {
                self.events
                    .push(format!("add_shadow:{frame}:{shadow_type}:{shadow_model}"));
            }
            fn link_frame_to_parent_of(&mut self, model: TrafficFrameId, src: TrafficFrameId) {
                self.events.push(format!("link:{model}:{src}"));
            }
            fn chod_do_rici(&mut self, model: TrafficFrameId, car: TrafficCarId) {
                self.car_boards.push((model, car));
            }
            fn deactivate(&mut self) {
                self.deactivated += 1;
            }
            fn get_near_node(&mut self, _: [f32; 3], radius: f32, _: u16) -> i32 {
                assert_eq!(radius, -1.0);
                self.near_node
            }
            fn rnd(&mut self, _: u32) -> u32 {
                self.rolls.pop_front().unwrap_or(0)
            }
            fn rnd_unit(&mut self) -> f32 {
                self.unit_roll
            }
        }

        let nodes = vec![
            TrafficWebNode {
                pos: [0.0, 0.0, 0.0],
                flags: TRAFFIC_WEBF_WALK_AREA,
                width: 200, // 2.0 m
                conns: vec![
                    TrafficWebConnection {
                        node: 1,
                        flags: TRAFFIC_WEBF_PEDESTRIAN | TRAFFIC_WEBF_WALK_AREA,
                    },
                    TrafficWebConnection {
                        node: 2,
                        flags: TRAFFIC_WEBF_PEDESTRIAN | TRAFFIC_WEBF_WALK_AREA,
                    },
                ],
            },
            TrafficWebNode {
                pos: [10.0, 0.0, 0.0],
                flags: TRAFFIC_WEBF_PEDESTRIAN,
                width: 100, // 1.0 m
                conns: vec![TrafficWebConnection {
                    node: 0,
                    flags: TRAFFIC_WEBF_PEDESTRIAN,
                }],
            },
            TrafficWebNode {
                pos: [-10.0, 0.0, 0.0],
                flags: TRAFFIC_WEBF_WALK_AREA,
                width: 300, // 3.0 m
                conns: vec![TrafficWebConnection {
                    node: 0,
                    flags: TRAFFIC_WEBF_WALK_AREA,
                }],
            },
        ];

        // 1. Waypoint step while num_way > 0.
        let mut ped = TrafficPedestrian {
            num_way: 2,
            way: [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]],
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub::default();
        assert!(set_new_node_traffic_element(
            &mut ped, [0.0; 3], &nodes, &mut stub
        ));
        assert_eq!(ped.num_way, 1);
        assert_eq!(ped.target, [2.0, 0.0, 0.0]);

        // 2. Waypoint completion with target_human == player -> police call, console text, scream.
        let mut ped = TrafficPedestrian {
            num_way: 0,
            running: true,
            target_human: Some(9),
            voice: 0x1a,
            pos: [5.0, 0.0, 6.0],
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub {
            dalsi_accept: true,
            player_id: Some(9),
            rolls: [2].into_iter().collect(),
            ..Default::default()
        };
        assert!(set_new_node_traffic_element(
            &mut ped, [0.0; 3], &nodes, &mut stub
        ));
        assert_eq!(ped.num_way, -1);
        assert!(!ped.running);
        assert_eq!(ped.wait_time, 3000);
        assert_eq!(ped.target_human, None);
        assert_eq!(
            stub.console_texts,
            vec![(
                TRAFFIC_CONSOLE_POLICE_CALLED_TEXT_ID,
                TRAFFIC_CONSOLE_POLICE_CALLED_COLOR
            )]
        );
        assert_eq!(stub.screams.len(), 1);
        assert_eq!(stub.screams[0].voice_type, 0x1a);
        assert_eq!(stub.screams[0].voice_id, TRAFFIC_VOICE_CALL_POLICE + 2);
        assert_eq!(stub.screams[0].far_range, 30.0);

        // 3. Waypoint completion with car -> duplicate model, ChodDoRici, clear car, Deactivate.
        let mut ped = TrafficPedestrian {
            num_way: 0,
            frame: Some(15),
            model_type: [1, 0, 0], // woman shadow
            car: Some(88),
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub::default();
        assert!(set_new_node_traffic_element(
            &mut ped, [0.0; 3], &nodes, &mut stub
        ));
        assert_eq!(ped.car, None);
        assert_eq!(stub.car_boards, vec![(1, 88)]);
        assert_eq!(stub.deactivated, 1);
        assert_eq!(
            stub.events,
            vec![
                "create_model:1",
                "set_alpha:1",
                "del_shadow:15:0",
                "dup:1:15",
                "add_shadow:15:0:3",
                "link:1:15",
            ]
        );

        // 4. Waypoint completion with detour returns to current node.
        let mut ped = TrafficPedestrian {
            num_way: 0,
            detour: true,
            node: 2,
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub::default();
        assert!(set_new_node_traffic_element(
            &mut ped, [0.0; 3], &nodes, &mut stub
        ));
        assert_eq!(ped.target, [-10.0, 0.0, 0.0]);
        assert!((ped.node_width - 3.0).abs() < 1e-6);

        // 5. Waypoint completion without target_human/car/detour snaps to GetNearNode.
        let mut ped = TrafficPedestrian {
            num_way: 0,
            detour: false,
            node: 0,
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub {
            near_node: 1,
            ..Default::default()
        };
        assert!(set_new_node_traffic_element(
            &mut ped, [0.0; 3], &nodes, &mut stub
        ));
        assert_eq!(ped.node, 1);
        assert_eq!(ped.target, [10.0, 0.0, 0.0]);
        assert!((ped.node_width - 1.0).abs() < 1e-6);

        // 6. Web walk (fleeing): picks node most away from last_panic, adds lateral offset, narrows web_flags.
        let mut ped = TrafficPedestrian {
            num_way: -1,
            fleeing: true,
            node: 0,
            prev_node: 2,
            pos: [0.0, 0.0, 0.0],
            web_flags: TRAFFIC_WEBF_PEDESTRIAN | TRAFFIC_WEBF_WALK_AREA,
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub {
            unit_roll: 0.5,
            ..Default::default()
        };
        // Panic at (-5, 0, 0) -> away = (+5, 0, 0) -> node 1 (+10, 0, 0) wins over node 2 (-10, 0, 0).
        // Note C++ loop runs in reverse: conn[1] (node 2, angle=PI) matches first (prev=0, node=2),
        // then conn[0] (node 1, angle=0) beats it (prev=2, node=1)!
        assert!(set_new_node_traffic_element(
            &mut ped,
            [-5.0, 0.0, 0.0],
            &nodes,
            &mut stub
        ));
        assert_eq!(ped.node, 1);
        assert_eq!(ped.prev_node, 2);
        // d = node[1] - node[2] = (+20, 0, 0), side = normalize(0, 0, 20) = (0, 0, 1).
        // lateral = 0.5 * 1.0 * 0.9 = 0.45 -> target = (10.0, 0.0, 0.45).
        assert!((ped.target[0] - 10.0).abs() < 1e-5);
        assert!((ped.target[2] - 0.45).abs() < 1e-5);
        assert_eq!(ped.web_flags, TRAFFIC_WEBF_PEDESTRIAN);

        // 7. Web walk (normal non-fleeing): skips prev_node, falls back to swap at dead-end.
        let mut ped = TrafficPedestrian {
            num_way: -1,
            fleeing: false,
            node: 1,
            prev_node: 0,
            web_flags: TRAFFIC_WEBF_PEDESTRIAN,
            ..TrafficPedestrian::default()
        };
        let mut stub = NodeStub {
            unit_roll: 0.0,
            ..Default::default()
        };
        assert!(set_new_node_traffic_element(
            &mut ped, [0.0; 3], &nodes, &mut stub
        ));
        assert_eq!(ped.node, 0);
        assert_eq!(ped.prev_node, 1);
        assert_eq!(ped.target, [0.0, 0.0, 0.0]);

        // 8. Invalid node index returns false cleanly without panicking.
        let mut bad = TrafficPedestrian {
            num_way: -1,
            node: 99,
            ..TrafficPedestrian::default()
        };
        assert!(!set_new_node_traffic_element(
            &mut bad, [0.0; 3], &nodes, &mut stub
        ));
    }

    #[test]
    fn rva_52ca0_end_mavani_na_taxi_stops_wave_anim_and_clears_flag() {
        assert_eq!(END_MAVANI_NA_TAXI_ENTRY, 0x452ca0);

        struct WaveStub {
            ext_id: Option<u32>,
            deleted: Vec<(u32, f32)>,
        }
        impl TrafficEndWavingBackend for WaveStub {
            fn get_ext_id(&mut self, _: u32) -> Option<u32> {
                self.ext_id
            }
            fn del_extended_anim(&mut self, machine: u32, blend_speed: f32) {
                self.deleted.push((machine, blend_speed));
            }
        }

        // Matching WAVE_ANIM_ID removes extended anim with blend 4.0 and clears waving.
        let mut ped = TrafficPedestrian {
            machine: Some(11),
            waving: true,
            ..TrafficPedestrian::default()
        };
        let mut stub = WaveStub {
            ext_id: Some(TRAFFIC_WAVE_ANIM_ID),
            deleted: Vec::new(),
        };
        assert!(end_mavani_na_taxi_element(&mut ped, &mut stub));
        assert!(!ped.waving);
        assert_eq!(stub.deleted, vec![(11, 4.0)]);

        // Different extended anim ID leaves extended anim alone but still clears waving.
        ped.waving = true;
        stub.ext_id = Some(0x000c);
        stub.deleted.clear();
        assert!(!end_mavani_na_taxi_element(&mut ped, &mut stub));
        assert!(!ped.waving);
        assert!(stub.deleted.is_empty());

        // Missing animation machine safely clears waving without calling backend.
        ped.machine = None;
        ped.waving = true;
        assert!(!end_mavani_na_taxi_element(&mut ped, &mut stub));
        assert!(!ped.waving);
    }

    #[test]
    fn rva_587c0_deactivate_element_handles_generator_and_free_pedestrians() {
        assert_eq!(DEACTIVATE_TRAFFIC_ELEMENT_ENTRY, 0x4587c0);

        #[derive(Default)]
        struct DeactStub {
            neck_frame: Option<TrafficFrameId>,
            events: Vec<String>,
        }
        impl TrafficDeactivateBackend for DeactStub {
            fn stop_animation(&mut self, frame: TrafficFrameId, stage: u32) {
                self.events.push(format!("stop_anim:{frame}:{stage}"));
            }
            fn set_frame_on(&mut self, frame: TrafficFrameId, on: bool) {
                self.events.push(format!("set_on:{frame}:{on}"));
            }
            fn stop_anims(&mut self, machine: u32) {
                self.events.push(format!("stop_machine:{machine}"));
            }
            fn del_frame_for_shadow(&mut self, frame: TrafficFrameId, shadow_type: u32) {
                self.events
                    .push(format!("del_shadow:{frame}:{shadow_type}"));
            }
            fn del_element(&mut self, index: usize) {
                self.events.push(format!("del_elem:{index}"));
            }
            fn dyn_erase_coll(&mut self, index: usize) {
                self.events.push(format!("dyn_erase:{index}"));
            }
            fn del_using_object(&mut self, index: usize) {
                self.events.push(format!("del_using:{index}"));
            }
            fn find_child_frame(
                &mut self,
                _: TrafficFrameId,
                name: &str,
            ) -> Option<TrafficFrameId> {
                assert_eq!(name, "neck");
                self.neck_frame
            }
            fn release_frame(&mut self, frame: TrafficFrameId) {
                self.events.push(format!("release:{frame}"));
            }
            fn destroy_model(&mut self, index: usize, frame: Option<TrafficFrameId>) {
                self.events.push(format!("destroy_model:{index}:{frame:?}"));
            }
            fn delete_free_element(&mut self, index: usize) {
                self.events.push(format!("delete_free:{index}"));
            }
        }

        // 1. Generator-owned pedestrian with machine, dog_head, umbrella, and look_at peers.
        let mut peds = [
            TrafficPedestrian {
                active: true,
                has_generator: true,
                frame: Some(100),
                machine: Some(5),
                in_coll: true,
                dog_head: Some(200),
                umbrella: Some(300),
                look_at: Some(999),
                ..TrafficPedestrian::default()
            },
            TrafficPedestrian {
                active: true,
                look_at: Some(777), // points at ped 0's neck
                ..TrafficPedestrian::default()
            },
            TrafficPedestrian {
                active: true,
                look_at: Some(888), // points elsewhere
                ..TrafficPedestrian::default()
            },
        ];
        let mut gen_active = 3;
        let mut stub = DeactStub {
            neck_frame: Some(777),
            events: Vec::new(),
        };
        let outcome =
            deactivate_traffic_element(0, &mut peds, Some(&mut gen_active), &mut stub).unwrap();
        assert_eq!(
            outcome,
            TrafficDeactivateOutcome {
                stopped_machine: true,
                cleared_look_ats: 1,
                released_dog_head: true,
                released_umbrella: true,
                decremented_generator: true,
                destroyed_free_element: false,
            }
        );
        assert!(!peds[0].active);
        assert_eq!(peds[0].machine, None);
        assert!(!peds[0].in_coll);
        assert_eq!(peds[0].dog_head, None);
        assert_eq!(peds[0].umbrella, None);
        assert_eq!(peds[0].frame, Some(100)); // generator keeps model
        assert_eq!(peds[1].look_at, None);
        assert_eq!(peds[2].look_at, Some(888));
        assert_eq!(gen_active, 2);
        assert_eq!(
            stub.events,
            vec![
                "stop_anim:100:0",
                "set_on:100:false",
                "stop_machine:5",
                "del_shadow:100:0",
                "del_elem:0",
                "dyn_erase:0",
                "del_using:0",
                "release:200",
                "release:300",
            ]
        );

        // 2. Free pedestrian (has_generator == false) calls DestroyModel + delete this.
        let mut free_peds = [TrafficPedestrian {
            active: true,
            has_generator: false,
            frame: Some(404),
            in_coll: true,
            ..TrafficPedestrian::default()
        }];
        let mut stub = DeactStub::default();
        let outcome = deactivate_traffic_element(0, &mut free_peds, None, &mut stub).unwrap();
        assert!(outcome.destroyed_free_element);
        assert!(!outcome.decremented_generator);
        assert_eq!(free_peds[0].frame, None);
        assert!(stub
            .events
            .contains(&"destroy_model:0:Some(404)".to_string()));
        assert!(stub.events.contains(&"delete_free:0".to_string()));

        // 3. Out-of-bounds index returns None safely.
        assert_eq!(
            deactivate_traffic_element(5, &mut free_peds, None, &mut stub),
            None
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
