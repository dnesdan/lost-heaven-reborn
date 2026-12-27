use super::*;
use crate::buffer_managers::{
    BufferBackend, BufferKind, CreateResult, GraphicsBuffer, GraphicsRequest, Pool,
};
use crate::loaded_visual_resources::CpuVisualStorage;

fn graphics(storage: &mut CpuVisualStorage, kind: BufferKind) -> GraphicsBuffer {
    let request = GraphicsRequest {
        kind,
        bytes: 4,
        usage: 0,
        pool: Pool::Default,
        fvf: (kind == BufferKind::Vertex).then_some(0x002),
    };
    let CreateResult::Created(buffer) = storage.create_graphics(request).unwrap() else {
        panic!("CPU graphics creation failed")
    };
    buffer
}

// Exercise the real shared identity source without resetting it or keeping
// a million allocations alive. A single tiny buffer suffices for all locks.
fn retire_earlier_storage() {
    let mut storage = CpuVisualStorage::default();
    let earlier = graphics(&mut storage, BufferKind::Index);
    for _ in 0..(1 << 20) {
        storage.lock(earlier, 0).unwrap();
        storage.unlock(earlier).unwrap();
    }
    storage.release_graphics(earlier).unwrap();
    for kind in [BufferKind::Index, BufferKind::Vertex] {
        let allocation = storage.allocate_buffer(kind).unwrap();
        let block = storage.allocate_block(kind, 0, 1).unwrap();
        let graphics = graphics(&mut storage, kind);
        let id = match graphics {
            GraphicsBuffer::Index(key) => key.0,
            GraphicsBuffer::Vertex(key) => key.0,
        };
        let lock = storage.lock(graphics, 0).unwrap();
        assert!(allocation.0 > 1 << 20);
        assert!(allocation.0 < block.0 && block.0 < id && id < lock.0);
        storage.unlock(graphics).unwrap();
        storage.release_graphics(graphics).unwrap();
        storage.free_block(block).unwrap();
        storage.free_buffer(allocation).unwrap();
    }
    assert_eq!(storage.live_allocations(), 0);
    assert_eq!(storage.live_graphics(), 0);
}

fn lamp_installation() -> (std::path::PathBuf, lhr_assets::Installation) {
    let root = std::env::temp_dir().join(format!(
        "lhr-vehicle-texture-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir_all(root.join("maps")).unwrap();
    let mut image = [0u8; 21];
    image[2] = 2;
    image[12] = 1;
    image[14] = 1;
    image[16] = 24;
    image[17] = 0x20;
    image[18..].copy_from_slice(&[3, 5, 7]);
    std::fs::write(root.join("maps/lamp.tga"), image).unwrap();
    let installation = lhr_assets::Installation::open(&root).unwrap();
    (root, installation)
}

#[test]
fn vehicle_textures_survive_prior_storage_and_expire_only_on_last_release() {
    retire_earlier_storage();
    let (root, installation) = lamp_installation();
    let mut foreign = ModelArena::default();
    let other = foreign.load_cpu_texture(&installation, "lamp.tga").unwrap();
    let mut arena = ModelArena::default();
    let mut memory = VehicleFrameMemory::default();
    let (projector, address, key) = {
        let mut b = VehicleFrameBackend::with_installation(&mut arena, &mut memory, &installation);
        let (status, address) = b.vehicle_light_texture_cache(b"lamp.tga").unwrap();
        assert_eq!(status, 0);
        let key = b.texture_key(address).unwrap();
        assert!(key.0 > 1 << 20);
        assert_ne!(other, key);
        assert!(b.texture_address(other).is_err());
        assert_eq!(b.arena.vehicle_texture_keys, [key]);
        let projector = b.create_vehicle_light_visual(0x4a4f5250).unwrap();
        b.vehicle_light_virtual(projector, 0x70, &[address])
            .unwrap();
        assert_eq!(b.vehicle_light_virtual(address, 0, &[]), Ok(1));
        (projector, address, key)
    };
    let mut b = VehicleFrameBackend::with_installation(&mut arena, &mut memory, &installation);
    let frame = b.frame_key(projector).unwrap();
    assert_eq!(b.arena.projector(frame).unwrap().texture(), Some(key));
    assert_eq!(b.vehicle_light_texture_cache(b"lamp.tga"), Ok((0, address)));
    assert_eq!(b.game_virtual(address, 0, &[]), Ok(1));
    assert_eq!(b.texture_key(address), Ok(key));
    b.release_vehicle_object(projector).unwrap();
    assert!(b.texture_key(address).is_err());
    let (_, replacement) = b.vehicle_light_texture_cache(b"lamp.tga").unwrap();
    assert_ne!(replacement, address);
    assert_ne!(b.texture_key(replacement).unwrap(), key);
    assert!(b.release_vehicle_object(address).is_err());
    // The glass cache uses a color/alpha pair in the same address domain.
    let mut scratch = VehicleComponentTailScratch {
        address: 0x500000,
        bytes: [0; VEHICLE_INIT_STACK_BYTES],
    };
    scratch.bytes[..9].copy_from_slice(b"lamp.tga\0");
    let name = scratch.address;
    let mut output = [0; 4];
    let caller = VehicleComponentTailMemory::synthetic_caller(0x300000, &mut output, &mut scratch);
    assert_eq!(
        b.vehicle_resource_effect(
            caller,
            VehicleResourceEffect::TextureOpen {
                manager: 1,
                name,
                extension: name,
                flags: 4,
                output: 0x300000,
            }
        ),
        Ok(0)
    );
    let glass = u32::from_le_bytes(output);
    assert_ne!(glass, replacement);
    assert!(b.texture_key(glass).unwrap().0 > 1 << 20);
    assert_eq!(b.game_virtual(glass, 0, &[]), Ok(0));
    assert!(b.texture_key(glass).is_err());
    b.release_vehicle_object(replacement).unwrap();
    assert_eq!(b.resource_owner().unwrap().backend().live_textures(), 0);
    assert_eq!(b.arena.live_frame_count(), 0);
    foreign.release_cpu_texture(other).unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn interrupted_shared_projector_releases_only_unpublished_references() {
    use crate::frame_transform::I3dFrameState;
    use crate::loaded_visual_resources::LoadedVisualError;

    let (root, installation) = lamp_installation();
    let mut arena = ModelArena::default();
    let shared = arena.load_cpu_texture(&installation, "lamp.tga").unwrap();
    let [good, interrupted] = [
        b"[lamp.tga,lamp.tga,lamp.tga]".as_slice(),
        b"[lamp.tga,lamp.tga,missing.tga]".as_slice(),
    ]
    .map(|properties| {
        arena
            .insert(
                I3dFrameState::dummy(),
                Some(0),
                b"PROJECTOR".to_vec(),
                properties.to_vec(),
                Some([[-1.; 3], [1.; 3]]),
            )
            .unwrap()
    });
    let mut leases = VehicleInitLeases::default();
    let mut memory = VehicleFrameMemory::default();
    let vehicle = 0x300000;
    let stack = 0x500000;
    // Empty vehicle vectors, shared collision list, and a valid light direction.
    memory.map_bytes(vehicle, &[0; 0x2100]).unwrap();
    memory.map_bytes(stack, &[0; 0x200]).unwrap();
    memory.map_bytes(0x63d890, &[0; 16]).unwrap();
    memory.write_word(vehicle + 0xc44, 1f32.to_bits()).unwrap();
    let references = |arena: &ModelArena| {
        arena
            .loaded_visual_resources()
            .unwrap()
            .backend()
            .texture_references(shared)
    };
    {
        let mut b = VehicleFrameBackend::with_installation(&mut arena, &mut memory, &installation)
            .with_init_collections(&mut leases);
        let good = b.frame_address(good).unwrap();
        let interrupted = b.frame_address(interrupted).unwrap();
        let output = stack + 0x100;
        let published =
            vehicle_create_shared_projector(&mut b, vehicle, good, output, stack).unwrap();
        assert_ne!(published, 0);
        assert_eq!(references(b.arena()), Some(4));
        assert!(matches!(
            vehicle_create_shared_projector(&mut b, vehicle, interrupted, output, stack),
            Err(VehicleLightInitUnavailable::Effect(
                VehicleFrameError::Arena(ModelError::LoadedVisual(LoadedVisualError::Asset(_)))
            ))
        ));
        assert_eq!(references(b.arena()), Some(6));
        vehicle_destruct(&mut b, vehicle).unwrap();
        assert_eq!(references(b.arena()), Some(3));
        assert!(b.frame_key(published).is_err());
    }
    assert_eq!(memory.allocations().count(), 0);
    assert_eq!(arena.live_frame_count(), 3);
    leases.discard_unpublished_lights(&mut arena).unwrap();
    assert_eq!(references(&arena), Some(1));
    assert_eq!(arena.live_frame_count(), 2);
    arena.release_cpu_texture(shared).unwrap();
    arena.release(good).unwrap();
    arena.release(interrupted).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn projection_distinguishes_all_key_bits_and_rejects_non_slots() {
    let mut keys = Vec::new();
    for key in [
        TextureKey(7),
        TextureKey((1_u64 << 48) | 7),
        TextureKey(u64::MAX),
    ] {
        let address = project_texture::<()>(&mut keys, key).unwrap();
        assert_eq!(project_texture::<()>(&mut keys, key), Ok(address));
        assert_eq!(projected_texture(&keys, address), Some(key));
        assert_eq!(projected_texture(&keys, address + 1), None);
    }
    assert_eq!(keys.len(), 3);
    for address in [
        0,
        RESOURCE_BASE,
        RESOURCE_BASE + 4 * TEXTURE_SLOT,
        TEXTURE_END,
        u32::MAX,
    ] {
        assert_eq!(projected_texture(&keys, address), None);
    }
}
