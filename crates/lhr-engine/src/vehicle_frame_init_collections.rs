//! Host provenance for automatic frame vectors below the shared Init stack.
//! A later car can reuse that stack, so its bytes cannot prove ownership at
//! terminal disposal. Observe only actual collector allocations and frees,
//! and the creator references acquired by the two light helpers.
#![forbid(unsafe_code)]

use super::{VehicleFrameBackend, VehicleFrameMemory, VehicleInitBackend};
use crate::car_actor::{CarInitTemporaryDiagnostic, CarInitTemporaryKind};
use crate::model_loading::ModelArena;
use crate::script_scheduler::FrameReferenceId;
use crate::visual_resources::TextureKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InitLight {
    Frame(FrameReferenceId),
    Texture(TextureKey),
}

#[derive(Debug, Default)]
pub(crate) struct VehicleInitLeases {
    pub(crate) allocations: Vec<CarInitTemporaryDiagnostic>,
    lights: Vec<InitLight>,
}

impl VehicleInitLeases {
    pub(crate) fn vehicle_initialized(&mut self) {
        // All completed records now belong to the vehicle destructor.
        self.lights = Vec::new();
        if self.allocations.is_empty() {
            self.allocations = Vec::new();
        }
    }

    // Called only after successful native destruction has accounted for
    // all published records. No failed release can be replayed here.
    pub(crate) fn discard_unpublished_lights(
        &mut self,
        arena: &mut ModelArena,
    ) -> Result<(), String> {
        while let Some(lease) = self.lights.last().copied() {
            match lease {
                InitLight::Frame(reference) => {
                    let frame = crate::actor_world::live_frame_key(arena, reference)?;
                    arena.release(frame)
                }
                InitLight::Texture(key) => arena.release_cpu_texture(key),
            }
            .map_err(|error| format!("unpublished vehicle light {lease:?}: {error:?}"))?;
            self.lights.pop();
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct InitCollections<'a> {
    active: Option<CarInitTemporaryKind>,
    leases: Option<&'a mut VehicleInitLeases>,
}

impl InitCollections<'_> {
    pub(super) fn allocated(&mut self, identity: u32, bytes: u32) {
        let (Some(kind), Some(leases)) = (self.active, self.leases.as_deref_mut()) else {
            return;
        };
        if identity != 0 {
            leases.allocations.push(CarInitTemporaryDiagnostic {
                kind,
                allocation_identity: identity,
                allocation_bytes: bytes.max(1),
            });
        }
    }

    pub(super) fn freed(&mut self, identity: u32) {
        if let Some(leases) = self.leases.as_deref_mut() {
            leases
                .allocations
                .retain(|lease| lease.allocation_identity != identity);
        }
    }

    pub(super) fn acquired(&mut self, reference: InitLight) {
        if let Some(leases) = self.leases.as_deref_mut() {
            leases.lights.push(reference);
        }
    }

    pub(super) fn released(&mut self, reference: InitLight) {
        if let Some(leases) = self.leases.as_deref_mut() {
            // A shared projector can open the same texture more than once.
            if let Some(index) = leases.lights.iter().rposition(|&item| item == reference) {
                leases.lights.remove(index);
            }
        }
    }
}

impl<'a> VehicleFrameBackend<'a, VehicleFrameMemory> {
    pub(crate) fn with_init_collections(mut self, leases: &'a mut VehicleInitLeases) -> Self {
        self.init_collections.leases = Some(leases);
        self
    }
}

impl<B: VehicleInitBackend> VehicleFrameBackend<'_, B> {
    pub(super) fn collect_init_frame<T>(
        &mut self,
        kind: CarInitTemporaryKind,
        visit: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = self.init_collections.active.replace(kind);
        let result = visit(self);
        self.init_collections.active = previous;
        result
    }
}

#[test]
fn projected_growth_tracks_the_new_block_even_if_copy_fails_before_publication() {
    use super::{VehicleFrameError, VehicleMemoryError};
    use crate::vehicle_init::{
        VehicleComponentTailMemory, VehicleComponentTailScratch, VehicleInitUnavailable,
        VEHICLE_INIT_STACK_BYTES,
    };

    let mut arena = ModelArena::default();
    let mut heap = VehicleFrameMemory::default();
    let mut leases = VehicleInitLeases::default();
    let header = 0x500000;
    let mut scratch = VehicleComponentTailScratch {
        address: header,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    let mut vehicle = [0; 16];
    let mut caller =
        VehicleComponentTailMemory::synthetic_caller(0x300000, &mut vehicle, &mut scratch);
    let mut b = VehicleFrameBackend::new(&mut arena, &mut heap).with_init_collections(&mut leases);
    for frame in [1, 2] {
        b.collect_init_frame(CarInitTemporaryKind::SetupFrames, |b| {
            b.collect_frame_projected(caller.reborrow(), header, frame)
        })
        .unwrap();
    }
    let setup = caller.read_word_with_backend(&mut b, header + 4).unwrap();
    b.free_projected(&mut caller, setup).unwrap();

    // Borrowed, uninitialized data interrupts the next collector after
    // allocation and before the caller can observe its new header.
    let borrowed = b.allocate(4).unwrap();
    let children = header + 0x10;
    for (offset, value) in [(4, borrowed), (8, borrowed + 4), (12, borrowed + 4)] {
        caller
            .write_word_with_backend(&mut b, children + offset, value)
            .unwrap();
    }
    assert_eq!(
        b.collect_init_frame(CarInitTemporaryKind::ProjectorChildren, |b| {
            b.collect_frame_projected(caller.reborrow(), children, 3)
        }),
        Err(VehicleInitUnavailable::Effect(VehicleFrameError::Host(
            VehicleMemoryError::Uninitialized(borrowed)
        )))
    );
    assert_eq!(
        caller.read_word_with_backend(&mut b, children + 4),
        Ok(borrowed)
    );
    let unrelated = b.allocate(8).unwrap();
    let [pending] = leases.allocations.as_slice() else {
        panic!("only the interrupted child collector should own an allocation")
    };
    assert_eq!(pending.kind, CarInitTemporaryKind::ProjectorChildren);
    assert_eq!(pending.allocation_bytes, 8);
    assert_ne!(pending.allocation_identity, unrelated);
    heap.discard_host_allocation(pending.allocation_identity, pending.allocation_bytes)
        .unwrap();
    heap.free(unrelated).unwrap();
    heap.free(borrowed).unwrap();
    assert_eq!(heap.allocations().count(), 0);
}
