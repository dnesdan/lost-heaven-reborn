use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Retain(TextureKey),
    Release(TextureKey),
    Flags(TextureKey),
    Index(FaceGroupKey, CompleteIndexBuffer),
    Vertex(MeshLevelKey, CompleteVertexBuffer),
    Raw(MeshLevelKey, RawVertexBytesKey),
}
#[derive(Default)]
struct Backend {
    textures: BTreeMap<u64, (u32, u32)>,
    indices: BTreeSet<(u64, u32)>,
    vertices: BTreeSet<(u64, u32)>,
    raw: BTreeMap<u64, Vec<u8>>,
    events: Vec<Event>,
    fail_before: Option<usize>,
    fail_after_release: bool,
}
impl Backend {
    fn texture(&mut self, key: u64, flags: u32) -> TextureKey {
        assert!(self.textures.insert(key, (1, flags)).is_none());
        TextureKey(key)
    }
    fn event(&mut self, event: Event) -> Result<(), &'static str> {
        self.events.push(event);
        if self.fail_before == Some(self.events.len()) {
            Err("unavailable")
        } else {
            Ok(())
        }
    }
}
impl VisualResourceBackend for Backend {
    type Error = &'static str;
    fn retain_texture(&mut self, texture: TextureKey) -> Result<(), Self::Error> {
        self.event(Event::Retain(texture))?;
        self.textures
            .get_mut(&texture.0)
            .ok_or("unknown texture")?
            .0 += 1;
        Ok(())
    }
    fn release_texture(&mut self, texture: TextureKey) -> Result<(), Self::Error> {
        self.event(Event::Release(texture))?;
        let count = &mut self
            .textures
            .get_mut(&texture.0)
            .ok_or("unknown texture")?
            .0;
        *count -= 1;
        if *count == 0 {
            self.textures.remove(&texture.0);
        }
        if self.fail_after_release {
            Err("interrupted after effect")
        } else {
            Ok(())
        }
    }
    fn texture_flags(&mut self, texture: TextureKey) -> Result<u32, Self::Error> {
        self.event(Event::Flags(texture))?;
        self.textures
            .get(&texture.0)
            .map(|v| v.1)
            .ok_or("unknown texture")
    }
    fn free_index_block(
        &mut self,
        owner: FaceGroupKey,
        block: CompleteIndexBuffer,
    ) -> Result<(), Self::Error> {
        self.event(Event::Index(owner, block))?;
        if let Some(buffer) = block.buffer {
            assert!(self.indices.remove(&(buffer.0, block.base)));
        }
        Ok(())
    }
    fn free_vertex_block(
        &mut self,
        owner: MeshLevelKey,
        block: CompleteVertexBuffer,
    ) -> Result<(), Self::Error> {
        self.event(Event::Vertex(owner, block))?;
        if let Some(VertexBufferPointer::Managed(buffer)) = block.buffer {
            assert!(self.vertices.remove(&(buffer.0, block.base)));
        }
        Ok(())
    }
    fn free_raw_vertices(
        &mut self,
        owner: MeshLevelKey,
        bytes: RawVertexBytesKey,
    ) -> Result<(), Self::Error> {
        self.event(Event::Raw(owner, bytes))?;
        assert!(self.raw.remove(&bytes.0).is_some());
        Ok(())
    }
}

fn animated_source() -> lhr_assets::Material {
    lhr_assets::Material {
        flags: 0x0400_0001,
        ambient: [1.; 3],
        diffuse: [1.; 3],
        texture: "fx0000.tga".into(),
        emission: [0.; 3],
        opacity: 1.,
        alpha_texture: None,
        reflection: None,
        environment_texture: None,
        animation: Some(lhr_assets::TextureAnimation {
            num_frames: 3,
            env_num_frames: 0,
            loop_frame: 1,
            frame_delay: 60,
            env_loop_frame: 0,
            env_frame_delay: 0,
        }),
    }
}

fn playback_fixture(
    resources: &mut VisualResources,
    backend: &mut Backend,
    time: i32,
    color_delay: i32,
    color_loop: i32,
    env_delay: i32,
    env_loop: i32,
) -> MaterialKey {
    resources.set_material_driver_time(time).unwrap();
    let material = resources.create_animated_material().unwrap();
    let mut source = animated_source();
    source.environment_texture = Some("env00.tga".into());
    let timing = source.animation.as_mut().unwrap();
    timing.frame_delay = color_delay;
    timing.loop_frame = color_loop;
    timing.env_frame_delay = env_delay;
    timing.env_loop_frame = env_loop;
    resources
        .configure_loaded_animated_material(material, &source)
        .unwrap();
    for (environment, base) in [(false, 100), (true, 200)] {
        for index in 0..3 {
            let key = backend.texture(base + index, 0);
            resources
                .append_loaded_animated_frame(material, Some(key), environment, backend)
                .unwrap();
            backend.release_texture(key).unwrap();
        }
    }
    resources.finish_loaded_animated_material(material).unwrap();
    material
}
#[test]
fn material_inspection_observes_lazy_state_without_advancing_or_retaining() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let removed = resources.create_material().unwrap();
    resources.release_material(removed, &mut backend).unwrap();
    let key = playback_fixture(&mut resources, &mut backend, 100, 10, -1, 15, -1);
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    resources.set_material_driver_time(125).unwrap();
    let before = resources.material(key).unwrap().animation.clone();
    let events = backend.events.len();
    for _ in 0..3 {
        let observed: Vec<_> = resources.materials().collect();
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].0, key);
        assert!(std::ptr::eq(
            observed[0].1,
            resources.material(key).unwrap()
        ));
        assert_eq!(observed[0].1.animation, before);
        assert_eq!(observed[0].1.texture, Some(TextureKey(100)));
    }
    assert_eq!(backend.events.len(), events);
    assert_eq!(random.state(), 1);
    // A real draw getter still consumes exactly the next shared random
    // sample, even after repeated UI inspection at a later driver time.
    resources.get_material_texture(key, &mut random).unwrap();
    let advanced = random.state();
    assert_ne!(advanced, 1);
    assert_eq!(
        resources
            .material(key)
            .unwrap()
            .animation
            .as_ref()
            .unwrap()
            .env_last_time,
        100
    );
    assert_eq!(resources.materials().count(), 1);
    assert_eq!(random.state(), advanced);
    resources.release_material(key, &mut backend).unwrap();
    assert_eq!(resources.materials().count(), 0);
}
#[test]
fn lazy_channels_have_independent_clocks_and_playback_never_retains_aliases() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 100, 10, 0, 15, 0);
    let event_count = backend.events.len();
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    resources.set_material_driver_time(125).unwrap();
    assert_eq!(
        resources.material(key).unwrap().texture,
        Some(TextureKey(100))
    );
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(102)))
    );
    let state = resources.material(key).unwrap().animation.as_ref().unwrap();
    assert_eq!(
        (
            state.elapsed,
            state.last_time,
            state.env_elapsed,
            state.env_last_time
        ),
        (5, 125, 0, 100)
    );
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(102)))
    );
    assert_eq!(
        resources.get_material_env_texture(key, &mut random),
        Ok(Some(TextureKey(201)))
    );
    resources.set_material_driver_time(130).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(100)))
    );
    assert_eq!(backend.events.len(), event_count);
    assert_eq!(random.state(), 1);
    resources.release_material(key, &mut backend).unwrap();
    assert!(backend.textures.is_empty());
    assert_eq!(
        &backend.events[event_count..],
        &[
            Event::Release(TextureKey(102)),
            Event::Release(TextureKey(101)),
            Event::Release(TextureKey(100)),
            Event::Release(TextureKey(202)),
            Event::Release(TextureKey(201)),
            Event::Release(TextureKey(200)),
        ]
    );
}
#[test]
fn source_nonzero_loop_formula_and_large_delta_preserve_exact_remainder() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 1, 10, 1, 10, 0);
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    // Three frames and loop1 restart at 1 + 3 % 2 == 2, not frame1.
    for time in [31, 41, i32::MAX] {
        resources.set_material_driver_time(time).unwrap();
        assert_eq!(
            resources.get_material_texture(key, &mut random),
            Ok(Some(TextureKey(102)))
        );
    }
    let state = resources.material(key).unwrap().animation.as_ref().unwrap();
    assert_eq!((state.elapsed, state.last_time), (6, i32::MAX));
    resources.release_material(key, &mut backend).unwrap();
}
#[test]
fn random_access_is_one_shared_crt_draw_after_full_interval_not_per_missed_frame() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let a = playback_fixture(&mut resources, &mut backend, 100, 10, -1, 10, -1);
    // Duplicate shares texture references, but its timing starts at now.
    let b = resources.create_animated_material().unwrap();
    resources.copy_material(b, Some(a), &mut backend).unwrap();
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    resources.set_material_driver_time(109).unwrap();
    resources.get_material_texture(a, &mut random).unwrap();
    assert_eq!(random.state(), 1);
    assert_eq!(
        resources
            .material(a)
            .unwrap()
            .animation
            .as_ref()
            .unwrap()
            .last_time,
        100
    );
    resources.set_material_driver_time(110).unwrap();
    assert_eq!(
        resources.get_material_texture(b, &mut random),
        Ok(Some(TextureKey(102)))
    ); // rand41
    assert_eq!(
        resources.get_material_env_texture(a, &mut random),
        Ok(Some(TextureKey(202)))
    ); // rand18467
    assert_eq!(
        resources.get_material_texture(a, &mut random),
        Ok(Some(TextureKey(101)))
    ); // rand6334
    let state = random.state();
    resources.get_material_texture(a, &mut random).unwrap();
    assert_eq!(random.state(), state);
    resources.set_material_driver_time(1000).unwrap();
    resources.get_material_texture(a, &mut random).unwrap(); // rand26500 once
    assert_eq!(random.state(), 3884216597);
    resources.release_material(a, &mut backend).unwrap();
    resources.release_material(b, &mut backend).unwrap();
}
#[test]
fn frame_selection_zero_time_restart_and_env_equal_length_are_explicit() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 100, 10, 0, 10, 0);
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    assert_eq!(
        resources.set_material_current_frame(key, 7, false),
        Ok(true)
    );
    assert_eq!(
        resources.material(key).unwrap().texture,
        Some(TextureKey(101))
    );
    resources.set_material_driver_time(500).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(101)))
    );
    assert_eq!(
        resources
            .material(key)
            .unwrap()
            .animation
            .as_ref()
            .unwrap()
            .last_time,
        500
    );
    resources
        .set_material_current_frame(key, -1, false)
        .unwrap();
    resources.set_material_driver_time(510).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(101)))
    );
    assert_eq!(
        resources.set_material_current_frame(key, 4, true),
        Ok(false)
    );
    assert_eq!(
        resources.set_material_current_frame(key, 3, true),
        Err(VisualResourceError::UnsupportedMaterialAnimation(
            "environment frame equals array length"
        ))
    );
    let state = resources.material(key).unwrap();
    assert_eq!(state.env_texture, Some(TextureKey(200)));
    assert_eq!(
        (
            state.animation.as_ref().unwrap().env_frame,
            state.animation.as_ref().unwrap().env_last_time
        ),
        (3, 0)
    );
    resources.set_material_current_frame(key, -1, true).unwrap();
    resources.release_material(key, &mut backend).unwrap();
}
#[test]
fn zero_tick_sentinel_duplicate_reset_and_wrapping_driver_clock_follow_source() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 0, 10, 0, 10, 0);
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    resources.get_material_texture(key, &mut random).unwrap();
    resources.set_material_driver_time(100).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(100)))
    );
    resources.set_material_driver_time(120).unwrap();
    resources.get_material_texture(key, &mut random).unwrap();
    let copy = resources.create_animated_material().unwrap();
    resources
        .copy_material(copy, Some(key), &mut backend)
        .unwrap();
    let state = resources
        .material(copy)
        .unwrap()
        .animation
        .as_ref()
        .unwrap();
    assert_eq!(
        (
            state.frame,
            state.elapsed,
            state.last_time,
            state.env_last_time
        ),
        (0, 0, 120, 120)
    );
    resources.set_material_driver_time(i32::MAX - 4).unwrap();
    resources
        .set_material_current_frame(copy, -1, false)
        .unwrap();
    resources.set_material_driver_time(i32::MIN + 5).unwrap();
    assert_eq!(
        resources.get_material_texture(copy, &mut random),
        Ok(Some(TextureKey(101)))
    );
    resources.release_material(key, &mut backend).unwrap();
    resources.release_material(copy, &mut backend).unwrap();
}
#[test]
fn invalid_sequential_domains_guard_only_when_the_source_boundary_is_reached() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 100, 10, 3, 10, 0);
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    resources.set_material_driver_time(120).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Ok(Some(TextureKey(102)))
    );
    resources.set_material_driver_time(130).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Err(VisualResourceError::UnsupportedMaterialAnimation(
            "sequential loop frame at wrap"
        ))
    );
    let state = resources.material(key).unwrap().animation.as_ref().unwrap();
    assert_eq!((state.frame, state.elapsed, state.last_time), (3, 0, 120));
    resources.release_material(key, &mut backend).unwrap();
    let key = playback_fixture(&mut resources, &mut backend, 100, -10, 0, 10, 0);
    // Same tick does not enter the negative-delay while-loop.
    resources.get_material_texture(key, &mut random).unwrap();
    resources.set_material_driver_time(101).unwrap();
    assert_eq!(
        resources.get_material_texture(key, &mut random),
        Err(VisualResourceError::UnsupportedMaterialAnimation(
            "negative sequential frame delay"
        ))
    );
    resources.release_material(key, &mut backend).unwrap();
}

#[test]
fn animated_material_owns_each_frame_and_last_group_releases_reverse_order() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let keys = [
        backend.texture(11, 0),
        backend.texture(12, 0),
        backend.texture(13, 0),
    ];
    let material = resources.create_animated_material().unwrap();
    let source = animated_source();
    resources
        .install_loaded_material_scalars(material, &source, source.flags)
        .unwrap();
    resources
        .configure_loaded_animated_material(material, &source)
        .unwrap();
    for key in keys {
        resources
            .append_loaded_animated_frame(material, Some(key), false, &mut backend)
            .unwrap();
        backend.release_texture(key).unwrap();
    }
    resources.finish_loaded_animated_material(material).unwrap();
    let state = resources.material(material).unwrap();
    assert_eq!(state.texture, Some(keys[0]));
    assert_eq!(state.animation.as_ref().unwrap().textures, keys.map(Some));
    assert_eq!(state.animation.as_ref().unwrap().frame_delay, 60);
    assert_eq!(state.animation.as_ref().unwrap().loop_frame, 1);
    let group = resources.create_face_group().unwrap();
    resources
        .set_material(group, Some(material), &mut backend)
        .unwrap();
    resources.release_material(material, &mut backend).unwrap();
    assert_eq!(backend.textures.len(), 3);
    let start = backend.events.len();
    resources.destroy_face_group(group, &mut backend).unwrap();
    assert_eq!(
        &backend.events[start..start + 3],
        &[
            Event::Release(keys[2]),
            Event::Release(keys[1]),
            Event::Release(keys[0]),
        ]
    );
    assert_eq!(backend.events.len(), start + 4);
    assert!(backend.textures.is_empty());
}
#[test]
fn face_group_material_matches_set_member() {
    // Working name for the direct `material` member read on
    // I3D_face_group (I3D.h): the original reads the public member with
    // no accessor, so no LS3DF FUNCTION address exists and none is claimed.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let group = resources.create_face_group().unwrap();
    assert_eq!(resources.face_group_material(group).unwrap(), None);
    let material = resources.create_material().unwrap();
    resources
        .set_material(group, Some(material), &mut backend)
        .unwrap();
    assert_eq!(
        resources.face_group_material(group).unwrap(),
        Some(material)
    );
    resources.set_material(group, None, &mut backend).unwrap();
    assert_eq!(resources.face_group_material(group).unwrap(), None);
}
#[test]
fn face_group_num_faces_and_next_report_stored_members() {
    // Working names for the direct `num_faces`/`next` member reads on
    // I3D_face_group (mafia-re ls3df/I3D/I3D.h:4047-4055, the game's
    // inline NumFaces/GetNext): header inlines with no LS3DF FUNCTION
    // addresses, so none are claimed.
    let mut resources = VisualResources::new().unwrap();
    let first = resources.create_face_group().unwrap();
    let second = resources.create_face_group().unwrap();
    assert_eq!(resources.face_group_num_faces(first).unwrap(), 0);
    assert_eq!(resources.face_group_next(first).unwrap(), None);
    resources.face_group_mut(first).unwrap().num_faces = 7;
    resources.face_group_mut(first).unwrap().next = Some(second);
    assert_eq!(resources.face_group_num_faces(first).unwrap(), 7);
    assert_eq!(resources.face_group_next(first).unwrap(), Some(second));
    assert_eq!(resources.face_group_next(second).unwrap(), None);
    let mut foreign = VisualResources::new().unwrap();
    let bad = foreign.create_face_group().unwrap();
    assert!(resources.face_group_num_faces(bad).is_err());
    assert!(resources.face_group_next(bad).is_err());
}
#[test]
fn mesh_level_flags_group_count_and_object_lod_count_report_stores() {
    // Working names for GetFlags (mafia-re ls3df/I3D/I3D.h:4120-4123),
    // NumFGroups (I3D.h:5055-5058) and NumLODs (I3D.h:5061-5064):
    // header inlines with no LS3DF FUNCTION addresses, so none are
    // claimed. Constructor words are zero; stores read back verbatim.
    let mut resources = VisualResources::new().unwrap();
    let level = resources.create_mesh_level().unwrap();
    let mesh = resources.create_mesh_object().unwrap();
    assert_eq!(resources.mesh_level_flags_of(level).unwrap(), 0);
    assert_eq!(resources.mesh_level_group_count(level).unwrap(), 0);
    assert_eq!(resources.mesh_object_lod_count(mesh).unwrap(), 0);
    resources.mesh_level_mut(level).unwrap().mesh_flags = 0x18;
    resources.mesh_level_mut(level).unwrap().num_fgroups = 3;
    resources.mesh_object_mut(mesh).unwrap().num_lods = 2;
    assert_eq!(resources.mesh_level_flags_of(level).unwrap(), 0x18);
    assert_eq!(resources.mesh_level_group_count(level).unwrap(), 3);
    assert_eq!(resources.mesh_object_lod_count(mesh).unwrap(), 2);
    let mut foreign = VisualResources::new().unwrap();
    let bad_level = foreign.create_mesh_level().unwrap();
    let bad_mesh = foreign.create_mesh_object().unwrap();
    assert!(resources.mesh_level_flags_of(bad_level).is_err());
    assert!(resources.mesh_level_group_count(bad_level).is_err());
    assert!(resources.mesh_object_lod_count(bad_mesh).is_err());
}
#[test]
fn animated_destructor_clears_color_alias_before_interrupted_env_release() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let color = backend.texture(41, 0);
    let environment = backend.texture(42, 0);
    let mut source = animated_source();
    source.environment_texture = Some("env00.tga".into());
    let material = resources.create_animated_material().unwrap();
    resources
        .configure_loaded_animated_material(material, &source)
        .unwrap();
    resources
        .append_loaded_animated_frame(material, Some(environment), true, &mut backend)
        .unwrap();
    backend.release_texture(environment).unwrap();
    resources
        .append_loaded_animated_frame(material, Some(color), false, &mut backend)
        .unwrap();
    backend.release_texture(color).unwrap();
    resources.finish_loaded_animated_material(material).unwrap();
    backend.fail_before = Some(backend.events.len() + 2);
    assert!(matches!(
        resources.release_material(material, &mut backend),
        Err(VisualResourceOperationError::Backend("unavailable"))
    ));
    let retained = resources.material(material).unwrap();
    assert_eq!(retained.texture, None);
    assert!(retained.animation.as_ref().unwrap().textures.is_empty());
    assert_eq!(retained.env_texture, Some(environment));
    assert_eq!(
        retained.animation.as_ref().unwrap().env_textures,
        vec![Some(environment)]
    );
    assert!(!backend.textures.contains_key(&color.0));
    assert!(backend.textures.contains_key(&environment.0));
}
#[test]
fn animated_duplicate_clears_old_color_before_interrupted_env_release() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let color = backend.texture(51, 0);
    let environment = backend.texture(52, 0);
    let mut source_record = animated_source();
    source_record.environment_texture = Some("env00.tga".into());
    let destination = resources.create_animated_material().unwrap();
    resources
        .configure_loaded_animated_material(destination, &source_record)
        .unwrap();
    resources
        .append_loaded_animated_frame(destination, Some(environment), true, &mut backend)
        .unwrap();
    backend.release_texture(environment).unwrap();
    resources
        .append_loaded_animated_frame(destination, Some(color), false, &mut backend)
        .unwrap();
    backend.release_texture(color).unwrap();
    resources
        .finish_loaded_animated_material(destination)
        .unwrap();
    let source = resources.create_animated_material().unwrap();
    backend.fail_before = Some(backend.events.len() + 2);
    assert!(matches!(
        resources.copy_material(destination, Some(source), &mut backend),
        Err(VisualResourceOperationError::Backend("unavailable"))
    ));
    let retained = resources.material(destination).unwrap();
    assert_eq!(retained.texture, None);
    assert!(retained.animation.as_ref().unwrap().textures.is_empty());
    assert_eq!(retained.env_texture, Some(environment));
    assert_eq!(
        retained.animation.as_ref().unwrap().env_textures,
        vec![Some(environment)]
    );
    assert!(!backend.textures.contains_key(&color.0));
    assert!(backend.textures.contains_key(&environment.0));
}

#[test]
fn animated_duplicate_retains_live_frames_and_first_alias() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let first = backend.texture(21, 0);
    let second = backend.texture(22, 0);
    let source = resources.create_animated_material().unwrap();
    let spec = animated_source();
    resources
        .install_loaded_material_scalars(source, &spec, spec.flags)
        .unwrap();
    resources
        .configure_loaded_animated_material(source, &spec)
        .unwrap();
    for key in [first, second] {
        resources
            .append_loaded_animated_frame(source, Some(key), false, &mut backend)
            .unwrap();
        backend.release_texture(key).unwrap();
    }
    resources.finish_loaded_animated_material(source).unwrap();
    let destination = resources.create_animated_material().unwrap();
    assert_eq!(
        resources.copy_material(destination, Some(source), &mut backend),
        Ok(0)
    );
    let copy = resources.material(destination).unwrap();
    assert_eq!(copy.texture, Some(first));
    assert_eq!(
        copy.animation.as_ref().unwrap().textures,
        vec![Some(first), Some(second)]
    );
    assert_eq!(
        (backend.textures[&first.0].0, backend.textures[&second.0].0),
        (2, 2)
    );
    resources.release_material(source, &mut backend).unwrap();
    assert_eq!(
        (backend.textures[&first.0].0, backend.textures[&second.0].0),
        (1, 1)
    );
    resources
        .release_material(destination, &mut backend)
        .unwrap();
    assert!(backend.textures.is_empty());
}

#[test]
fn animated_frame_retain_failure_keeps_exact_prefix_and_poisoned_retry() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let first = backend.texture(31, 0);
    let second = backend.texture(32, 0);
    let material = resources.create_animated_material().unwrap();
    resources
        .configure_loaded_animated_material(material, &animated_source())
        .unwrap();
    resources
        .append_loaded_animated_frame(material, Some(first), false, &mut backend)
        .unwrap();
    backend.release_texture(first).unwrap();
    backend.fail_before = Some(backend.events.len() + 1);
    assert!(resources
        .append_loaded_animated_frame(material, Some(second), false, &mut backend)
        .is_err());
    let frames = &resources
        .material(material)
        .unwrap()
        .animation
        .as_ref()
        .unwrap()
        .textures;
    assert_eq!(frames, &[Some(first)]);
    assert_eq!(
        (backend.textures[&first.0].0, backend.textures[&second.0].0),
        (1, 1)
    );
    assert_eq!(
        resources.append_loaded_animated_frame(material, Some(second), false, &mut backend),
        Err(VisualResourceError::Poisoned.into())
    );
}

#[test]
fn shared_material_chain_releases_real_dependencies_in_native_order() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let texture = backend.texture(1, 0x108);
    let a = resources.create_material().unwrap();
    let b = resources.create_material().unwrap();
    resources
        .set_texture(a, Some(texture), &mut backend)
        .unwrap();
    resources
        .set_env_texture(a, Some(texture), &mut backend)
        .unwrap();
    backend.release_texture(texture).unwrap();
    let groups = [
        resources.create_face_group().unwrap(),
        resources.create_face_group().unwrap(),
        resources.create_face_group().unwrap(),
    ];
    for (group, material) in [(groups[0], a), (groups[1], b), (groups[2], a)] {
        resources
            .set_material(group, Some(material), &mut backend)
            .unwrap();
    }
    resources.release_material(a, &mut backend).unwrap();
    resources.release_material(b, &mut backend).unwrap();
    let first = CompleteIndexBuffer {
        buffer: Some(IndexBufferKey(5)),
        base: 0,
        graphics: Some(IndexBufferHandle(9)),
    };
    let third = CompleteIndexBuffer {
        buffer: Some(IndexBufferKey(5)),
        base: 30,
        graphics: Some(IndexBufferHandle(9)),
    };
    backend.indices.extend([(5, 0), (5, 30)]);
    // Face count zero does not suppress ownership of an actual index block.
    resources.install_index_block(groups[0], 0, first).unwrap();
    resources.install_index_block(groups[2], 10, third).unwrap();
    resources.link_next(groups[1], groups[2]).unwrap();
    resources.link_next(groups[0], groups[1]).unwrap();
    let level = resources.create_mesh_level().unwrap();
    backend.raw.insert(7, vec![1, 2, 3]);
    resources
        .install_mesh_level_storage(
            level,
            0,
            CompleteVertexBuffer {
                buffer: Some(VertexBufferPointer::RawBytes(RawVertexBytesKey(7))),
                ..Default::default()
            },
            Some(groups[0]),
        )
        .unwrap();
    resources.mesh_level_mut(level).unwrap().num_fgroups = 0;
    resources.retain_mesh_level(level).unwrap();
    backend.events.clear();
    assert_eq!(resources.release_mesh_level(level, &mut backend), Ok(1));
    assert!(backend.events.is_empty());
    assert_eq!(resources.release_mesh_level(level, &mut backend), Ok(0));
    assert_eq!(
        backend.events,
        [
            Event::Index(groups[0], first),
            Event::Index(groups[1], CompleteIndexBuffer::default()),
            Event::Release(texture),
            Event::Release(texture),
            Event::Index(groups[2], third),
            Event::Raw(level, RawVertexBytesKey(7))
        ]
    );
    assert!(backend.textures.is_empty() && backend.indices.is_empty() && backend.raw.is_empty());
    assert!(matches!(
        resources.material(a),
        Err(VisualResourceError::UnknownMaterial(_))
    ));
    assert!(matches!(
        resources.material(b),
        Err(VisualResourceError::UnknownMaterial(_))
    ));
    for group in groups {
        assert!(resources.face_group(group).is_err());
    }
    assert!(resources.mesh_level(level).is_err());
}

#[test]
fn same_material_with_sole_owned_reference_is_noop_and_replacement_releases_old_first() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let old = resources.create_material().unwrap();
    let new = resources.create_material().unwrap();
    let texture = backend.texture(1, 0);
    resources
        .set_texture(old, Some(texture), &mut backend)
        .unwrap();
    backend.release_texture(texture).unwrap();
    let group = resources.create_face_group().unwrap();
    resources
        .set_material(group, Some(old), &mut backend)
        .unwrap();
    resources.release_material(old, &mut backend).unwrap();
    backend.events.clear();
    resources
        .set_material(group, Some(old), &mut backend)
        .unwrap();
    assert_eq!(resources.material(old).unwrap().references, 1);
    assert!(backend.events.is_empty());
    assert_eq!(
        resources.release_material(old, &mut backend),
        Err(VisualResourceError::MaterialReferenceOwned(old).into())
    );
    resources
        .set_material(group, Some(new), &mut backend)
        .unwrap();
    assert_eq!(backend.events, [Event::Release(texture)]);
    assert!(resources.material(old).is_err());
    assert_eq!(resources.material(new).unwrap().references, 2);
    assert_eq!(resources.face_group(group).unwrap().material, Some(new));
    resources.release_material(new, &mut backend).unwrap();
    resources.set_material(group, None, &mut backend).unwrap();
    assert!(resources.material(new).is_err());
    resources.destroy_face_group(group, &mut backend).unwrap();
}

#[test]
fn presentation_consumes_effective_set_texture_flags_instead_of_raw_alpha_bits() {
    use lhr_render::{AlphaMode, FrontFace, MaterialQueue, RenderMaterial};
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = resources.create_material().unwrap();
    resources.material_mut(material).unwrap().flags = 0xe0000001;
    let opaque = backend.texture(1, 0);
    resources
        .set_texture(material, Some(opaque), &mut backend)
        .unwrap();
    let RenderMaterial::Original(state) = crate::presentation_material::live_material(
        resources.material(material).unwrap(),
        true,
        [0.; 3],
        FrontFace::CounterClockwise,
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(
        (state.alpha, state.queue),
        (AlphaMode::Opaque, MaterialQueue::Opaque)
    );
    let keyed_mipmaps = backend.texture(2, 0x108);
    resources
        .set_texture(material, Some(keyed_mipmaps), &mut backend)
        .unwrap();
    let RenderMaterial::Original(state) = crate::presentation_material::live_material(
        resources.material(material).unwrap(),
        true,
        [0.; 3],
        FrontFace::CounterClockwise,
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(
        (state.alpha, state.queue),
        (AlphaMode::Blend, MaterialQueue::Transparent)
    );
}

#[test]
fn texture_flags_alias_slots_and_equality_match_material_contract() {
    for (flags, expected) in [
        (0, 0x40001),
        (2, 0x40040001),
        (4, 0x40040001),
        (8, 0x20040001),
        (0x108, 0x60040001),
        (0x106, 0x40040001),
    ] {
        let mut resources = VisualResources::new().unwrap();
        let mut backend = Backend::default();
        let material = resources.create_material().unwrap();
        let texture = backend.texture(1, flags);
        resources
            .set_texture(material, Some(texture), &mut backend)
            .unwrap();
        assert_eq!(resources.material(material).unwrap().flags, expected);
        resources
            .set_env_texture(material, Some(texture), &mut backend)
            .unwrap();
        assert_eq!(
            resources.material(material).unwrap().flags,
            expected | 0x80000
        );
        assert_eq!(backend.textures[&1].0, 3);
        // Same-pointer paths preserve even inconsistent already-stored bits.
        resources.material_mut(material).unwrap().flags = 0x12345678;
        backend.events.clear();
        resources
            .set_texture(material, Some(texture), &mut backend)
            .unwrap();
        resources
            .set_env_texture(material, Some(texture), &mut backend)
            .unwrap();
        assert!(backend.events.is_empty());
        assert_eq!(resources.material(material).unwrap().flags, 0x12345678);
        resources.set_texture(material, None, &mut backend).unwrap();
        assert_eq!(
            resources.material(material).unwrap().flags,
            0x12345678 & 0x1bfbffff
        );
        resources
            .set_env_texture(material, None, &mut backend)
            .unwrap();
        assert_eq!(backend.textures[&1].0, 1);
        assert_eq!(
            resources.material(material).unwrap().flags,
            0x12345678 & 0x1bfbffff & !0x80000
        );
        resources.release_material(material, &mut backend).unwrap();
        backend.release_texture(texture).unwrap();
    }
}

#[test]
fn failed_second_dependency_preserves_prefix_and_cannot_replay() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = resources.create_material().unwrap();
    let a = backend.texture(1, 0);
    let b = backend.texture(2, 0);
    resources
        .set_texture(material, Some(a), &mut backend)
        .unwrap();
    resources
        .set_env_texture(material, Some(b), &mut backend)
        .unwrap();
    backend.release_texture(a).unwrap();
    backend.release_texture(b).unwrap();
    backend.events.clear();
    backend.fail_before = Some(2);
    assert_eq!(
        resources.release_material(material, &mut backend),
        Err(VisualResourceOperationError::Backend("unavailable"))
    );
    assert!(resources.is_poisoned());
    assert!(!backend.textures.contains_key(&1));
    assert_eq!(backend.textures[&2].0, 1);
    let interrupted = resources.material(material).unwrap();
    assert_eq!(interrupted.references, 0);
    assert_eq!(
        (interrupted.texture, interrupted.env_texture),
        (Some(a), Some(b))
    );
    assert_eq!(
        resources.release_material(material, &mut backend),
        Err(VisualResourceError::Poisoned.into())
    );
    assert_eq!(backend.events, [Event::Release(a), Event::Release(b)]);
}

#[test]
fn failed_release_with_effect_does_not_publish_or_retain_replacement() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = resources.create_material().unwrap();
    let old = backend.texture(1, 0x108);
    let new = backend.texture(2, 0);
    resources
        .set_texture(material, Some(old), &mut backend)
        .unwrap();
    backend.release_texture(old).unwrap();
    let before_flags = resources.material(material).unwrap().flags;
    backend.events.clear();
    backend.fail_after_release = true;
    assert_eq!(
        resources.set_texture(material, Some(new), &mut backend),
        Err(VisualResourceOperationError::Backend(
            "interrupted after effect"
        ))
    );
    assert!(!backend.textures.contains_key(&1));
    assert_eq!(backend.textures[&2].0, 1);
    assert_eq!(resources.material(material).unwrap().texture, Some(old));
    assert_eq!(resources.material(material).unwrap().flags, before_flags);
    assert_eq!(
        resources.set_env_texture(material, Some(new), &mut backend),
        Err(VisualResourceError::Poisoned.into())
    );
    assert_eq!(backend.events, [Event::Release(old)]);
}

#[test]
fn foreign_dead_and_owned_keys_reject_before_effects_and_slots_never_reuse() {
    let mut a = VisualResources::new().unwrap();
    let mut b = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = a.create_material().unwrap();
    let foreign = b.create_material().unwrap();
    assert_eq!(material.slot(), foreign.slot());
    let head = a.create_face_group().unwrap();
    let tail = a.create_face_group().unwrap();
    assert_eq!(
        a.set_material(head, Some(foreign), &mut backend),
        Err(VisualResourceError::ForeignArena.into())
    );
    a.link_next(head, tail).unwrap();
    assert_eq!(
        a.destroy_face_group(tail, &mut backend),
        Err(VisualResourceError::FaceGroupOwned(tail).into())
    );
    assert!(a.link_next(tail, head).is_err());
    assert!(a.link_next(head, head).is_err());
    assert!(backend.events.is_empty());
    a.release_material(material, &mut backend).unwrap();
    assert_eq!(
        a.set_material(head, Some(material), &mut backend),
        Err(VisualResourceError::UnknownMaterial(material).into())
    );
    let replacement = a.create_material().unwrap();
    assert!(replacement.slot() > material.slot());
    a.destroy_face_group(head, &mut backend).unwrap();
    assert!(a.destroy_face_group(head, &mut backend).is_err());
}

#[test]
fn block_ownership_tracks_manager_base_instead_of_shared_graphics_handle() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let a = resources.create_face_group().unwrap();
    let b = resources.create_face_group().unwrap();
    let first = CompleteIndexBuffer {
        buffer: Some(IndexBufferKey(1)),
        base: 0,
        graphics: Some(IndexBufferHandle(2)),
    };
    resources.install_index_block(a, 1, first).unwrap();
    assert_eq!(
        resources.install_index_block(b, 1, first),
        Err(VisualResourceError::BufferBlockAlreadyOwned)
    );
    resources
        .install_index_block(b, 1, CompleteIndexBuffer { base: 3, ..first })
        .unwrap();
    let level_a = resources.create_mesh_level().unwrap();
    let level_b = resources.create_mesh_level().unwrap();
    let vertices = CompleteVertexBuffer {
        buffer: Some(VertexBufferPointer::Managed(VertexBufferKey(3))),
        base: 0,
        graphics: Some(VertexBufferHandle(4)),
    };
    resources
        .install_mesh_level_storage(level_a, 3, vertices, Some(a))
        .unwrap();
    assert_eq!(
        resources.install_mesh_level_storage(level_b, 3, vertices, Some(b)),
        Err(VisualResourceError::BufferBlockAlreadyOwned)
    );
    assert_eq!(resources.face_group(b).unwrap().owner, None);
    resources
        .install_mesh_level_storage(
            level_b,
            3,
            CompleteVertexBuffer {
                base: 3,
                ..vertices
            },
            Some(b),
        )
        .unwrap();
    assert_eq!(
        resources.destroy_face_group(a, &mut backend),
        Err(VisualResourceError::FaceGroupOwned(a).into())
    );
    backend.indices.extend([(1, 0), (1, 3)]);
    backend.vertices.extend([(3, 0), (3, 3)]);
    resources.release_mesh_level(level_a, &mut backend).unwrap();
    resources.release_mesh_level(level_b, &mut backend).unwrap();
    assert!(backend.indices.is_empty() && backend.vertices.is_empty());
    assert_eq!(
        backend.events.last(),
        Some(&Event::Vertex(
            level_b,
            CompleteVertexBuffer {
                base: 3,
                ..vertices
            }
        ))
    );
}

#[test]
fn null_managed_cleanup_and_invalid_raw_branch_are_explicit() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let level = resources.create_mesh_level().unwrap();
    let raw = CompleteVertexBuffer {
        buffer: Some(VertexBufferPointer::RawBytes(RawVertexBytesKey(1))),
        ..Default::default()
    };
    assert_eq!(
        resources.install_mesh_level_storage(level, 1, raw, None),
        Err(VisualResourceError::InvalidVertexStorage)
    );
    assert_eq!(resources.release_mesh_level(level, &mut backend), Ok(0));
    assert_eq!(
        backend.events,
        [Event::Vertex(level, CompleteVertexBuffer::default())]
    );
}

#[test]
fn signed_positive_domain_is_checked_before_replacing_old_ownership() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let old = resources.create_material().unwrap();
    let new = resources.create_material().unwrap();
    let group = resources.create_face_group().unwrap();
    resources
        .set_material(group, Some(old), &mut backend)
        .unwrap();
    resources.release_material(old, &mut backend).unwrap();
    resources.material_mut(new).unwrap().references = i32::MAX as u32;
    assert_eq!(
        resources.set_material(group, Some(new), &mut backend),
        Err(VisualResourceError::ReferenceOverflow(ResourceKey::Material(new)).into())
    );
    assert_eq!(resources.face_group(group).unwrap().material, Some(old));
    assert_eq!(resources.material(old).unwrap().references, 1);
    assert!(backend.events.is_empty());
    let level = resources.create_mesh_level().unwrap();
    resources.mesh_level_mut(level).unwrap().references = i32::MAX as u32;
    assert_eq!(
        resources.retain_mesh_level(level),
        Err(VisualResourceError::ReferenceOverflow(
            ResourceKey::MeshLevel(level)
        ))
    );
}

#[test]
fn deep_owned_chain_teardown_uses_no_recursive_host_stack() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let tail = resources.create_face_group().unwrap();
    let mut head = tail;
    for _ in 0..1024 {
        let new = resources.create_face_group().unwrap();
        resources.link_next(new, head).unwrap();
        head = new;
    }
    resources.destroy_face_group(head, &mut backend).unwrap();
    assert_eq!(backend.events.len(), 1025);
    assert!(resources.face_group(tail).is_err());
}
#[test]
fn mesh_objects_share_duplicate_level_slots_without_consuming_external_ownership() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let level = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_bbox(level, [[-1., -2., -3.], [1., 2., 3.]])
        .unwrap();
    let first = resources.create_mesh_object().unwrap();
    let second = resources.create_mesh_object().unwrap();
    resources
        .set_lod(first, Some(level), 0, &mut backend)
        .unwrap();
    resources
        .set_lod(first, Some(level), 2, &mut backend)
        .unwrap();
    resources
        .set_lod(second, Some(level), 1, &mut backend)
        .unwrap();
    assert_eq!(resources.mesh_level(level).unwrap().references, 4);
    resources.release_mesh_level(level, &mut backend).unwrap();
    assert_eq!(
        resources.mesh_level(level).unwrap().external_references(),
        0
    );
    assert_eq!(
        resources.release_mesh_level(level, &mut backend),
        Err(VisualResourceError::MeshLevelReferenceOwned(level).into())
    );
    assert_eq!(resources.release_mesh_object(first, &mut backend), Ok(0));
    assert_eq!(resources.mesh_level(level).unwrap().references, 1);
    assert!(backend.events.is_empty());
    assert_eq!(resources.release_mesh_object(second, &mut backend), Ok(0));
    assert_eq!(
        backend.events,
        [Event::Vertex(level, CompleteVertexBuffer::default())]
    );
    assert!(resources.mesh_level(level).is_err());
    assert!(resources.mesh_object(first).is_err());
    let replacement = resources.create_mesh_object().unwrap();
    assert!(replacement.slot() > second.slot());
}

#[test]
fn truncation_retains_hidden_references_and_final_release_preserves_native_orphans() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let shared = resources.create_mesh_level().unwrap();
    let middle = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_bbox(shared, [[-1.; 3], [1.; 3]])
        .unwrap();
    resources
        .install_mesh_level_bbox(middle, [[-2.; 3], [2.; 3]])
        .unwrap();
    resources
        .set_lod(mesh, Some(shared), 0, &mut backend)
        .unwrap();
    resources
        .set_lod(mesh, Some(middle), 1, &mut backend)
        .unwrap();
    resources
        .set_lod(mesh, Some(shared), 3, &mut backend)
        .unwrap();
    resources.release_mesh_level(shared, &mut backend).unwrap();
    resources.release_mesh_level(middle, &mut backend).unwrap();
    resources.set_lod(mesh, None, 1, &mut backend).unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 1);
    assert_eq!(resources.mesh_object(mesh).unwrap().levels[3], Some(shared));
    assert_eq!(resources.mesh_level(shared).unwrap().references, 2);
    // A same nonnull hidden pointer does not extend num_lods.
    resources
        .set_lod(mesh, Some(shared), 3, &mut backend)
        .unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 1);
    backend.events.clear();
    resources.release_mesh_object(mesh, &mut backend).unwrap();
    assert!(backend.events.is_empty());
    let leaked = resources.mesh_level(shared).unwrap();
    assert_eq!(
        (
            leaked.references,
            leaked.external_references(),
            leaked.orphaned_references()
        ),
        (1, 0, 1)
    );
    assert_eq!(
        resources.release_mesh_level(shared, &mut backend),
        Err(VisualResourceError::MeshLevelReferenceOwned(shared).into())
    );
    assert_eq!(
        resources.install_mesh_level_storage(shared, 0, CompleteVertexBuffer::default(), None),
        Err(VisualResourceError::StorageAlreadyInstalled)
    );
    resources.retain_mesh_level(shared).unwrap();
    assert_eq!(resources.release_mesh_level(shared, &mut backend), Ok(1));
    assert_eq!(
        resources.mesh_level(shared).unwrap().orphaned_references(),
        1
    );
}

#[test]
fn hidden_slot_overwrite_and_reexpansion_preserve_each_owned_reference() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let a = resources.create_mesh_level().unwrap();
    let b = resources.create_mesh_level().unwrap();
    let c = resources.create_mesh_level().unwrap();
    for (index, level) in [(0, a), (1, b), (3, c)] {
        resources
            .install_mesh_level_bbox(level, [[-(index as f32 + 1.); 3], [index as f32 + 1.; 3]])
            .unwrap();
        resources
            .set_lod(mesh, Some(level), index, &mut backend)
            .unwrap();
    }
    resources.set_lod(mesh, None, 0, &mut backend).unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 0);
    assert_eq!(resources.mesh_object(mesh).unwrap().levels[1], Some(b));
    resources.set_lod(mesh, Some(a), 4, &mut backend).unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 5);
    assert_eq!(
        resources.mesh_object(mesh).unwrap().bounds.bbox,
        [[-4.; 3], [4.; 3]]
    );
    resources.set_lod(mesh, None, 1, &mut backend).unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 1);
    // Clearing a hidden nonnull pointer releases it without extending count.
    resources.set_lod(mesh, None, 3, &mut backend).unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 1);
    assert_eq!(resources.mesh_level(c).unwrap().references, 1);
    resources.set_lod(mesh, None, 4, &mut backend).unwrap();
    for level in [a, b, c] {
        assert_eq!(resources.release_mesh_level(level, &mut backend), Ok(0));
    }
    resources.release_mesh_object(mesh, &mut backend).unwrap();
}

#[test]
fn set_lod_same_null_skips_bounds_but_same_nonnull_refreshes_without_retain() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let level = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_bbox(level, [[-1.; 3], [1.; 3]])
        .unwrap();
    resources
        .set_lod(mesh, Some(level), 3, &mut backend)
        .unwrap();
    resources.release_mesh_level(level, &mut backend).unwrap();
    let old = resources.mesh_object(mesh).unwrap().bounds;
    resources
        .install_mesh_level_bbox(level, [[-5.; 3], [5.; 3]])
        .unwrap();
    resources.set_lod(mesh, None, 0, &mut backend).unwrap();
    assert_eq!(resources.mesh_object(mesh).unwrap().num_lods, 4);
    assert_eq!(resources.mesh_object(mesh).unwrap().bounds, old);
    resources
        .set_lod(mesh, Some(level), 3, &mut backend)
        .unwrap();
    assert_eq!(
        resources.mesh_object(mesh).unwrap().bounds.bbox,
        [[-5.; 3], [5.; 3]]
    );
    assert_eq!(resources.mesh_level(level).unwrap().references, 1);
    assert!(backend.events.is_empty());
    resources.release_mesh_object(mesh, &mut backend).unwrap();
}

#[test]
fn lod_replacement_bounds_rejection_retains_new_ownership_and_unavailable_volume_prefix() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let old = resources.create_mesh_level().unwrap();
    let new = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_bbox(old, [[0.; 3], [2.; 3]])
        .unwrap();
    resources
        .install_mesh_level_bbox(new, [[-1e20; 3], [1e20; 3]])
        .unwrap();
    resources.set_lod(mesh, Some(old), 0, &mut backend).unwrap();
    resources.release_mesh_level(old, &mut backend).unwrap();
    let radius = resources.mesh_object(mesh).unwrap().bounds.radius;
    assert_eq!(
        resources.set_lod(mesh, Some(new), 0, &mut backend),
        Err(VisualResourceError::MeshBounds(MeshBoundsError::NumericDomain("radius")).into())
    );
    assert!(resources.is_poisoned());
    assert!(resources.mesh_level(old).is_err());
    assert_eq!(resources.mesh_level(new).unwrap().references, 2);
    let object = resources.mesh_object(mesh).unwrap();
    assert_eq!(object.levels[0], Some(new));
    assert_eq!(object.num_lods, 1);
    assert_eq!(object.bounds.bbox, [[-1e20; 3], [1e20; 3]]);
    assert_eq!(object.bounds.center, [0.; 3]);
    assert_eq!(object.bounds.radius, radius);
    assert!(object.bound_volume().is_none());
    assert_eq!(
        resources.release_mesh_object(mesh, &mut backend),
        Err(VisualResourceError::Poisoned.into())
    );
    assert_eq!(
        backend.events,
        [Event::Vertex(old, CompleteVertexBuffer::default())]
    );
}

#[test]
fn object_release_backend_failure_preserves_completed_prefix_and_never_replays() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let a = resources.create_mesh_level().unwrap();
    let b = resources.create_mesh_level().unwrap();
    resources.set_lod(mesh, Some(a), 0, &mut backend).unwrap();
    resources.set_lod(mesh, Some(b), 1, &mut backend).unwrap();
    resources.release_mesh_level(a, &mut backend).unwrap();
    resources.release_mesh_level(b, &mut backend).unwrap();
    backend.fail_before = Some(2);
    assert_eq!(
        resources.release_mesh_object(mesh, &mut backend),
        Err(VisualResourceOperationError::Backend("unavailable"))
    );
    assert!(resources.is_poisoned());
    assert!(resources.mesh_level(a).is_err());
    assert_eq!(resources.mesh_level(b).unwrap().references, 0);
    let object = resources.mesh_object(mesh).unwrap();
    assert_eq!(object.references, 0);
    assert!(object.bound_volume().is_none());
    assert_eq!(object.levels[..2], [Some(a), Some(b)]);
    assert_eq!(
        resources.release_mesh_object(mesh, &mut backend),
        Err(VisualResourceError::Poisoned.into())
    );
    assert_eq!(
        backend.events,
        [
            Event::Vertex(a, CompleteVertexBuffer::default()),
            Event::Vertex(b, CompleteVertexBuffer::default())
        ]
    );
}

#[test]
fn set_lod_backend_failure_does_not_publish_or_retain_replacement() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let old = resources.create_mesh_level().unwrap();
    let new = resources.create_mesh_level().unwrap();
    resources.set_lod(mesh, Some(old), 0, &mut backend).unwrap();
    resources.release_mesh_level(old, &mut backend).unwrap();
    backend.fail_before = Some(1);
    assert_eq!(
        resources.set_lod(mesh, Some(new), 0, &mut backend),
        Err(VisualResourceOperationError::Backend("unavailable"))
    );
    assert_eq!(resources.mesh_level(old).unwrap().references, 0);
    assert_eq!(resources.mesh_level(new).unwrap().references, 1);
    assert_eq!(resources.mesh_object(mesh).unwrap().levels[0], Some(old));
    assert!(resources
        .mesh_object(mesh)
        .unwrap()
        .bound_volume()
        .is_none());
    assert!(resources.is_poisoned());
}

#[test]
fn mesh_lod_indices_foreign_keys_and_overflow_reject_before_native_order_effects() {
    let mut resources = VisualResources::new().unwrap();
    let mut foreign = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let mesh = resources.create_mesh_object().unwrap();
    let old = resources.create_mesh_level().unwrap();
    resources.set_lod(mesh, Some(old), 0, &mut backend).unwrap();
    resources.release_mesh_level(old, &mut backend).unwrap();
    assert_eq!(
        resources.install_mesh_level_storage(old, 0, CompleteVertexBuffer::default(), None),
        Err(VisualResourceError::StorageAlreadyInstalled)
    );
    assert_eq!(
        resources.set_lod(mesh, None, 10, &mut backend),
        Err(VisualResourceError::InvalidLodIndex(10).into())
    );
    assert_eq!(
        resources.set_lod(mesh, None, u32::MAX, &mut backend),
        Err(VisualResourceError::UnsupportedLodIndex(u32::MAX).into())
    );
    let foreign_level = foreign.create_mesh_level().unwrap();
    assert_eq!(
        resources.set_lod(mesh, Some(foreign_level), 0, &mut backend),
        Err(VisualResourceError::ForeignArena.into())
    );
    let full = resources.create_mesh_level().unwrap();
    resources.mesh_level_mut(full).unwrap().references = i32::MAX as u32;
    assert_eq!(
        resources.set_lod(mesh, Some(full), 0, &mut backend),
        Err(VisualResourceError::ReferenceOverflow(ResourceKey::MeshLevel(full)).into())
    );
    assert_eq!(resources.mesh_object(mesh).unwrap().levels[0], Some(old));
    assert_eq!(resources.mesh_level(old).unwrap().references, 1);
    assert!(backend.events.is_empty());
    resources.mesh_object_mut(mesh).unwrap().references = i32::MAX as u32;
    assert_eq!(
        resources.retain_mesh_object(mesh),
        Err(VisualResourceError::ReferenceOverflow(
            ResourceKey::MeshObject(mesh)
        ))
    );
}

fn material_bits(material: &I3dMaterial) -> ([u32; 3], [u32; 3], [u32; 3]) {
    (
        material.ambient.map(f32::to_bits),
        material.diffuse.map(f32::to_bits),
        material.emissive.map(f32::to_bits),
    )
}
#[test]
fn material_color_setters_copy_exact_words_and_leave_remaining_state() {
    // RVAs 0x2af20/0x2af40/0x2af60: three 32-bit MOV stores each, bit-exact like the native
    // sequence (NaN payloads and signed zeros survive); flags, references and textures kept.
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    resources
        .set_material_ambient(key, [2.0, f32::NAN, -0.0])
        .unwrap();
    resources
        .set_material_diffuse(key, [3.0, 0.5, -1.5])
        .unwrap();
    resources
        .set_material_emissive(key, [0.25, f32::NAN, 4.0])
        .unwrap();
    let material = resources.material(key).unwrap();
    assert_eq!(
        material_bits(material),
        (
            [2.0f32.to_bits(), f32::NAN.to_bits(), (-0.0f32).to_bits()],
            [3.0f32.to_bits(), 0.5f32.to_bits(), (-1.5f32).to_bits()],
            [0.25f32.to_bits(), f32::NAN.to_bits(), 4.0f32.to_bits()],
        )
    );
    assert_eq!(
        (
            material.flags,
            material.references,
            material.texture,
            material.env_texture
        ),
        (1, 1, None, None)
    );
    assert_eq!(material.env_alpha.to_bits(), 1.0f32.to_bits());
}
#[test]
fn material_alpha_setter_stores_exact_f32_bits() {
    // RVA 0x2af80: native FLD/FSTP is an exact 32-bit store, so a host f32 assignment
    // preserves the payload; nothing else on the record moves.
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    resources.set_material_alpha(key, 0.75).unwrap();
    assert_eq!(
        resources.material(key).unwrap().alpha.to_bits(),
        0.75f32.to_bits()
    );
    resources.set_material_alpha(key, f32::NAN).unwrap();
    let material = resources.material(key).unwrap();
    assert_eq!(material.alpha.to_bits(), f32::NAN.to_bits());
    assert_eq!(material.flags, 1);
    assert_eq!(material.ambient, [1.; 3]);
}
#[test]
fn material_scalar_setters_reject_unknown_records() {
    // The originals have no failure path; the host adapter guards identity only.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    resources.release_material(key, &mut backend).unwrap();
    assert_eq!(
        resources.set_material_ambient(key, [0.; 3]),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_diffuse(key, [0.; 3]),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_emissive(key, [0.; 3]),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_alpha(key, 0.5),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_two_sided(key),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_env_type(key, 1),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_env_mode(key, 1),
        Err(VisualResourceError::UnknownMaterial(key))
    );
    assert_eq!(
        resources.set_material_env_scale(key, 1),
        Err(VisualResourceError::UnknownMaterial(key))
    );
}
#[test]
fn material_two_sided_sets_bit_28_and_preserves_remaining_flags() {
    // RVA 0x2b120: OR dword ptr [flags],0x10000000 — idempotent, other bits untouched.
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    resources.set_material_two_sided(key).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x10000001);
    resources.set_material_two_sided(key).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x10000001);
    resources.material_mut(key).unwrap().flags = 0x00080001;
    resources.set_material_two_sided(key).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x10080001);
}
#[test]
fn material_env_field_setters_match_native_mask_shift_and_unmasked_input() {
    // RVAs 0x2b130/0x2b150/0x2b170: (flags & !MASK) | (arg << SHIFT) with no input mask;
    // SetEnvScale ORs the full word with no shift. High input bits survive, as natively.
    let mut resources = VisualResources::new().unwrap();
    let key = resources.create_material().unwrap();
    resources.set_material_env_type(key, 5).unwrap();
    // Fresh records carry flags=1, preserved through the merge.
    assert_eq!(resources.material(key).unwrap().flags, 0x501);
    resources.material_mut(key).unwrap().flags = 0xffff_ffff;
    resources.set_material_env_type(key, 0).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0xffff_f8ff);
    resources.material_mut(key).unwrap().flags = 0;
    resources.set_material_env_type(key, 0x1ff).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x1_ff00);
    resources.material_mut(key).unwrap().flags = 0;
    resources.set_material_env_mode(key, 3).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x3000);
    resources.material_mut(key).unwrap().flags = 0xffff_ffff;
    resources.set_material_env_mode(key, 0).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0xffff_8fff);
    resources.material_mut(key).unwrap().flags = 0;
    resources.set_material_env_mode(key, 0x1f).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x1_f000);
    resources.material_mut(key).unwrap().flags = 0x1234_5600;
    resources.set_material_env_scale(key, 0xab).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x1234_56ab);
    resources.material_mut(key).unwrap().flags = 0;
    resources.set_material_env_scale(key, 0x1234_5678).unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x1234_5678);
}
#[test]
fn material_destructor_releases_texture_before_env_texture() {
    // RVA 0x2aec0: vtable store (no host counterpart), then texture Release, then env
    // Release. Effect order is observed on the backend event log.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    let color = backend.texture(7, 0);
    let env = backend.texture(9, 0);
    resources
        .set_texture(key, Some(color), &mut backend)
        .unwrap();
    resources
        .set_env_texture(key, Some(env), &mut backend)
        .unwrap();
    backend.events.clear();
    assert_eq!(resources.release_material(key, &mut backend).unwrap(), 0);
    assert_eq!(backend.events, [Event::Release(color), Event::Release(env)]);
    assert!(resources.material(key).is_err());
}
#[test]
fn material_release_returns_native_refcount_words() {
    // RVA 0x2aef0: --ref; nonzero returns ref, zero destroys and returns 0. A live
    // reference produces no backend effects; destruction with no textures needs none.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    resources.retain_material(key).unwrap();
    assert_eq!(resources.release_material(key, &mut backend).unwrap(), 1);
    assert!(resources.material(key).is_ok());
    assert!(backend.events.is_empty());
    assert_eq!(resources.release_material(key, &mut backend).unwrap(), 0);
    assert!(resources.material(key).is_err());
    assert!(backend.events.is_empty());
}
#[test]
fn set_env_texture_ex_merges_blend_mode_and_stores_alpha() {
    // RVA 0x2b040: inequality swap, unconditional env_alpha, merged flags.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    let first = backend.texture(11, 0);
    resources
        .set_env_texture_ex(key, Some(first), 1, 0, 0.5, &mut backend)
        .unwrap();
    let material = resources.material(key).unwrap();
    assert_eq!(material.env_texture, Some(first));
    assert_eq!(material.env_alpha, 0.5);
    assert_eq!(material.flags, 0x80101);
    // Same texture with new blend/mode: no retain/release, flags recomputed.
    let events = backend.events.len();
    resources
        .set_env_texture_ex(key, Some(first), 2, 1, 0.25, &mut backend)
        .unwrap();
    assert_eq!(backend.events.len(), events);
    let material = resources.material(key).unwrap();
    assert_eq!(material.flags, 0x81201);
    assert_eq!(material.env_alpha, 0.25);
    // Null clears ENVMAP but still stores alpha; old released exactly once.
    resources
        .set_env_texture_ex(key, None, 0, 0, 1.0, &mut backend)
        .unwrap();
    let material = resources.material(key).unwrap();
    assert_eq!(material.env_texture, None);
    assert_eq!(material.flags & 0x80000, 0);
    assert_eq!(material.env_alpha, 1.0);
    assert_eq!(backend.events[events..], [Event::Release(first)]);
}
#[test]
fn set_env_texture_ex_keeps_unmasked_shift_spill() {
    // blend bit 3 spills into bit 11 (the unmasked gap between the BLEND
    // and MODE fields): ((0x80)<<4|8)<<8 = 0x80800.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    let tex = backend.texture(12, 0);
    resources
        .set_env_texture_ex(key, Some(tex), 8, 0, 1.0, &mut backend)
        .unwrap();
    assert_eq!(resources.material(key).unwrap().flags, 0x80801);
}
#[test]
fn set_env_texture_ex_release_failure_retains_effects_and_poisons() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    let old = backend.texture(13, 0);
    resources
        .set_env_texture(key, Some(old), &mut backend)
        .unwrap();
    let next = backend.texture(14, 0);
    backend.fail_before = Some(backend.events.len() + 1);
    let result = resources.set_env_texture_ex(key, Some(next), 1, 0, 0.5, &mut backend);
    assert!(result.is_err());
    assert!(resources.is_poisoned());
    // Release ran (effect retained); swap never happened; alpha never stored.
    assert!(backend.events.contains(&Event::Release(old)));
    assert_eq!(resources.material(key).unwrap().env_texture, Some(old));
    assert_eq!(resources.material(key).unwrap().env_alpha, 1.0);
}
#[test]
fn set_env_texture_ex_retain_failure_stores_alias_without_count_and_poisons() {
    // Mirror of the release-failure prefix: release + store applied, then
    // the retain fails. The alias is stored but unretained, alpha/flags
    // withheld, poison set.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = resources.create_material().unwrap();
    let old = backend.texture(15, 0);
    resources
        .set_env_texture(key, Some(old), &mut backend)
        .unwrap();
    let next = backend.texture(16, 0);
    backend.events.clear();
    // Backend event() pushes first, then fails: Release lands at len 1,
    // so the retain fails at len 2 with both effects recorded.
    backend.fail_before = Some(2); // fail the retain of next
    let result = resources.set_env_texture_ex(key, Some(next), 1, 0, 0.5, &mut backend);
    assert!(result.is_err());
    assert!(resources.is_poisoned());
    assert_eq!(backend.events, [Event::Release(old), Event::Retain(next)]);
    assert_eq!(resources.material(key).unwrap().env_texture, Some(next));
    assert_eq!(resources.material(key).unwrap().env_alpha, 1.0);
}
#[test]
fn duplicate_plain_copies_scalars_and_shares_handles_in_order() {
    // RVA 0x2b0b0: flags masked of ANIMATED, scalars copied bit-exact,
    // handles shared with Release(old)->Retain(new) per channel.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let src = resources.create_material().unwrap();
    let dst = resources.create_material().unwrap();
    let tex = backend.texture(21, 0x6);
    let env = backend.texture(22, 0);
    resources.set_texture(src, Some(tex), &mut backend).unwrap();
    resources
        .set_env_texture(src, Some(env), &mut backend)
        .unwrap();
    {
        let material = resources.material_mut(src).unwrap();
        material.flags |= 0x1000_0000 | 0x0400_0000; // ANIMATED must be masked out
        material.alpha = f32::from_bits(0x7fc0_0001); // quiet NaN with nonzero payload
        material.ambient = [2.0, 0.5, -0.0];
        material.env_alpha = f32::from_bits(0x8000_0000); // negative zero
    }
    let old_tex = backend.texture(23, 0);
    let old_env = backend.texture(24, 0);
    resources
        .set_texture(dst, Some(old_tex), &mut backend)
        .unwrap();
    resources
        .set_env_texture(dst, Some(old_env), &mut backend)
        .unwrap();
    backend.events.clear();
    let result = resources
        .copy_material(dst, Some(src), &mut backend)
        .unwrap();
    assert_eq!(result, 0);
    let (s, d) = (
        resources.material(src).unwrap(),
        resources.material(dst).unwrap(),
    );
    assert_eq!(d.flags, s.flags & 0xfbff_ffff);
    assert_eq!(d.flags & 0x0400_0000, 0);
    assert_eq!(d.alpha.to_bits(), s.alpha.to_bits());
    assert_eq!(d.ambient, s.ambient);
    assert_eq!(d.diffuse, s.diffuse);
    assert_eq!(d.emissive, s.emissive);
    assert_eq!(d.env_alpha.to_bits(), s.env_alpha.to_bits());
    // Share, not clone: identical handles on both records.
    assert_eq!(d.texture, Some(tex));
    assert_eq!(d.env_texture, Some(env));
    assert_eq!(s.texture, Some(tex));
    // Native setter order per channel: release old, retain new (color
    // before env); the texture-flags read follows the color retain.
    assert_eq!(
        backend.events,
        [
            Event::Release(old_tex),
            Event::Retain(tex),
            Event::Flags(tex),
            Event::Release(old_env),
            Event::Retain(env),
        ]
    );
}
#[test]
fn duplicate_plain_null_source_returns_invalidparams_without_effects() {
    // RVA 0x2b0b0 null path: 0x80000007, no stores, no poison.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let dst = resources.create_material().unwrap();
    let before = backend.events.len();
    let result = resources.copy_material(dst, None, &mut backend).unwrap();
    assert_eq!(result, 0x80000007u32 as i32);
    assert_eq!(backend.events.len(), before);
    assert!(!resources.is_poisoned());
    let material = resources.material(dst).unwrap();
    assert_eq!(
        (material.flags, material.texture, material.env_texture),
        (1, None, None)
    );
}
#[test]
fn animated_constructor_matches_native_initial_state() {
    // RVA 0x2b190: base fields inline, two single-null frame arrays,
    // ANIMATED bit, clocks from driver time.
    let mut resources = VisualResources::new().unwrap();
    resources.set_material_driver_time(777).unwrap();
    let key = resources.create_animated_material().unwrap();
    let material = resources.material(key).unwrap();
    assert_eq!(material.flags, 1 | 0x0400_0000);
    assert_eq!((material.texture, material.env_texture), (None, None));
    let frames = material.animation.as_ref().unwrap();
    assert_eq!(frames.textures, vec![None]);
    assert_eq!(frames.env_textures, vec![None]);
    assert_eq!(
        (
            frames.frame,
            frames.env_frame,
            frames.elapsed,
            frames.env_elapsed
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(
        (
            frames.loop_frame,
            frames.frame_delay,
            frames.env_loop_frame,
            frames.env_frame_delay
        ),
        (0, 0, 0, 0)
    );
    assert_eq!((frames.last_time, frames.env_last_time), (777, 777));
}
#[test]
fn animated_destructor_releases_both_arrays_back_to_front() {
    // RVA 0x2b450: reverse release per channel, color before env.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 100, 10, 0, 15, 0);
    backend.events.clear();
    resources.release_material(key, &mut backend).unwrap();
    assert_eq!(
        backend.events,
        [
            Event::Release(TextureKey(102)),
            Event::Release(TextureKey(101)),
            Event::Release(TextureKey(100)),
            Event::Release(TextureKey(202)),
            Event::Release(TextureKey(201)),
            Event::Release(TextureKey(200)),
        ]
    );
    assert!(resources.material(key).is_err());
}
#[test]
fn animated_destructor_skips_null_frames_without_effects() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    resources.set_material_driver_time(50).unwrap();
    let key = resources.create_animated_material().unwrap(); // [None]/[None]
    backend.events.clear();
    resources.release_material(key, &mut backend).unwrap();
    assert!(backend.events.is_empty());
}
#[test]
fn duplicate_animated_copies_frames_with_handle_identity() {
    // RVA 0x2b830: frame arrays copied per-slot, clocks/frames reset,
    // current aliases point at frame 0.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let src = playback_fixture(&mut resources, &mut backend, 100, 60, 1, 30, 2);
    let dst = resources.create_animated_material().unwrap();
    // Advance src playback so the copy must still reset clocks/frames.
    let mut random = lhr_math_native::light_crt_random::LightCrtRandom::default();
    resources.set_material_driver_time(500).unwrap();
    resources.get_material_texture(src, &mut random).unwrap();
    backend.events.clear();
    let result = resources
        .duplicate_animated_material(dst, src, &mut backend)
        .unwrap();
    assert_eq!(result, 0);
    let (s, d) = (
        resources.material(src).unwrap(),
        resources.material(dst).unwrap(),
    );
    let (sf, df) = (s.animation.as_ref().unwrap(), d.animation.as_ref().unwrap());
    assert_eq!(df.textures, sf.textures); // per-slot handle identity
    assert_eq!(df.env_textures, sf.env_textures);
    assert_eq!(
        (
            df.loop_frame,
            df.frame_delay,
            df.env_loop_frame,
            df.env_frame_delay
        ),
        (1, 60, 2, 30)
    );
    assert_eq!(
        (df.frame, df.env_frame, df.elapsed, df.env_elapsed),
        (0, 0, 0, 0)
    );
    assert_eq!((df.last_time, df.env_last_time), (500, 500));
    assert_eq!(d.texture, df.textures[0]);
    assert_eq!(d.env_texture, df.env_textures[0]);
    assert_eq!(d.env_alpha.to_bits(), s.env_alpha.to_bits());
    // Old dst null frames: no releases. Base-copy temps (current-frame
    // refs) are retained then released, then 3+3 forward retains follow
    // in array order — matching the native reset/copy/release sequence.
    assert_eq!(
        backend.events,
        [
            Event::Retain(TextureKey(102)),
            Event::Flags(TextureKey(102)),
            Event::Retain(TextureKey(200)),
            Event::Release(TextureKey(102)),
            Event::Release(TextureKey(200)),
            Event::Retain(TextureKey(100)),
            Event::Retain(TextureKey(101)),
            Event::Retain(TextureKey(102)),
            Event::Retain(TextureKey(200)),
            Event::Retain(TextureKey(201)),
            Event::Retain(TextureKey(202)),
        ]
    );
}
#[test]
fn duplicate_animated_from_plain_source_makes_single_frames() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let src = resources.create_material().unwrap();
    let tex = backend.texture(31, 0);
    resources.set_texture(src, Some(tex), &mut backend).unwrap();
    resources.set_material_driver_time(900).unwrap();
    let dst = resources.create_animated_material().unwrap();
    backend.events.clear();
    resources
        .duplicate_animated_material(dst, src, &mut backend)
        .unwrap();
    let frames = resources.material(dst).unwrap().animation.as_ref().unwrap();
    assert_eq!(frames.textures, vec![Some(tex)]);
    assert_eq!(frames.env_textures, vec![None]);
    assert_eq!(
        (
            frames.loop_frame,
            frames.frame_delay,
            frames.env_loop_frame,
            frames.env_frame_delay
        ),
        (0, 0, 0, 0)
    );
    assert!(resources.material(dst).unwrap().flags & 0x0400_0000 == 0);
}
#[test]
fn duplicate_animated_retain_failure_poisons_with_prefix_retained() {
    // Fail the second frame retain (event 7): base-copy temps (Retain 100,
    // Flags 100, Retain 200) plus their releases already ran, then frame
    // retain 100 publishes and 101 is refused (logged but neither counted
    // nor pushed, per the harness's push-then-fail semantics); 102 is
    // never attempted. Prefix retained, rest withheld, poison set, record inspectable.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let src = playback_fixture(&mut resources, &mut backend, 100, 10, 0, 15, 0);
    let dst = resources.create_animated_material().unwrap();
    backend.events.clear();
    backend.fail_before = Some(7); // fail Retain(102), the 3rd frame retain
    let result = resources.duplicate_animated_material(dst, src, &mut backend);
    assert!(result.is_err());
    assert!(resources.is_poisoned());
    assert_eq!(
        backend.events,
        [
            Event::Retain(TextureKey(100)),
            Event::Flags(TextureKey(100)),
            Event::Retain(TextureKey(200)),
            Event::Release(TextureKey(100)),
            Event::Release(TextureKey(200)),
            Event::Retain(TextureKey(100)),
            Event::Retain(TextureKey(101)),
        ]
    );
    assert!(resources.material(dst).is_ok()); // read-only inspection survives
}
#[test]
fn duplicate_material_self_copy_is_rejected_without_effects_or_poison() {
    // Native Duplicate(this, this) releases the destination arrays before
    // reading the aliased source arrays (use-after-release); the host
    // rejects self-duplication cleanly instead.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let key = playback_fixture(&mut resources, &mut backend, 100, 10, 0, 15, 0);
    backend.events.clear();
    let result = resources.duplicate_animated_material(key, key, &mut backend);
    assert!(result.is_err());
    assert!(!resources.is_poisoned());
    assert!(backend.events.is_empty());
    let frames = resources.material(key).unwrap().animation.as_ref().unwrap();
    assert_eq!(frames.textures.len(), 3);
    assert_eq!(frames.env_textures.len(), 3);
}
#[test]
fn duplicate_animated_null_source_returns_word_without_effects() {
    // Animated destination with a null source takes the same 0x80000007
    // early return as the plain path (native would fault on mat->flags).
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let dst = resources.create_animated_material().unwrap();
    let before = backend.events.len();
    let result = resources.copy_material(dst, None, &mut backend).unwrap();
    assert_eq!(result, 0x80000007u32 as i32);
    assert_eq!(backend.events.len(), before);
    assert!(!resources.is_poisoned());
    assert!(resources.material(dst).unwrap().animation.is_some());
}
fn triface_vectors() -> Vec<I3dTriface> {
    vec![[1, 2, 3], [4, 5, 0xFFFF], [0, 0, 7]]
}
#[test]
fn set_faces_copies_triface_bytes_with_lock_pairing() {
    // RVA 0x305b0: null clears, else alloc + 6-bytes/face copy + counted
    // store; GetFaces serves the live array with the lock flag.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let group = resources.create_face_group().unwrap();
    // GetFaces on an empty group is the native NULL (not an error).
    assert_eq!(resources.get_faces(group).unwrap(), None);
    resources
        .set_faces(group, Some(&triface_vectors()), &mut backend)
        .unwrap();
    assert_eq!(resources.face_group(group).unwrap().num_faces, 3);
    let locked = resources.get_faces(group).unwrap().unwrap().to_vec();
    assert_eq!(locked, triface_vectors());
    assert!(resources.face_group(group).unwrap().faces_locked);
    resources.unlock_faces(group).unwrap();
    assert!(!resources.face_group(group).unwrap().faces_locked);
    // Unlock without a held lock is the native unconditional Unlock (no-op here).
    resources.unlock_faces(group).unwrap();
    // Byte stride: 3 faces x 3 u16 = 18 bytes total, 6 per face.
    assert_eq!(resources.face_group(group).unwrap().faces.len(), 3);
}
#[test]
fn set_faces_none_clears_and_reports_free_effect() {
    // RVA 0x305b0 null branch: free + zero + num 0, no allocation.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let group = resources.create_face_group().unwrap();
    resources
        .set_faces(group, Some(&triface_vectors()), &mut backend)
        .unwrap();
    backend.events.clear();
    resources.set_faces(group, None, &mut backend).unwrap();
    assert_eq!(resources.face_group(group).unwrap().num_faces, 0);
    assert_eq!(resources.get_faces(group).unwrap(), None);
    assert!(resources.face_group(group).unwrap().faces.is_empty());
    assert_eq!(
        backend.events,
        vec![Event::Index(group, CompleteIndexBuffer::default())]
    );
}
#[test]
fn create_faces_zeroes_and_rejects_wrapped_counts() {
    // RVA 0x30610: free-first, zeroed store, num store; wrapped counts
    // rejected before effects (existing arena admission).
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let group = resources.create_face_group().unwrap();
    resources.create_faces(group, 2, &mut backend).unwrap();
    assert_eq!(
        resources.get_faces(group).unwrap().unwrap(),
        &[[0, 0, 0], [0, 0, 0]]
    );
    resources.unlock_faces(group).unwrap();
    let before = resources.face_group(group).unwrap().clone();
    assert_eq!(
        resources.create_faces(group, i32::MAX as u32 + 1, &mut backend),
        Err(VisualResourceOperationError::Resource(
            VisualResourceError::InvalidExternalIdentity
        ))
    );
    // Pre-count rejection: no effects, no poison.
    assert!(!resources.is_poisoned());
    assert_eq!(resources.face_group(group).unwrap(), &before);
}
#[test]
fn create_faces_backend_failure_poisons_with_residue() {
    // Free-first ordering: the free failed, so the old array is intact.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let group = resources.create_face_group().unwrap();
    resources
        .set_faces(group, Some(&triface_vectors()), &mut backend)
        .unwrap();
    backend.fail_before = Some(backend.events.len() + 1);
    assert!(resources.create_faces(group, 5, &mut backend).is_err());
    assert!(resources.is_poisoned());
    assert_eq!(resources.face_group(group).unwrap().num_faces, 3);
    assert_eq!(
        resources.face_group(group).unwrap().faces,
        triface_vectors()
    );
    // Read-only inspection of the interrupted prefix still works.
    assert!(resources.face_group(group).is_ok());
    assert_eq!(
        resources.create_faces(group, 1, &mut backend),
        Err(VisualResourceOperationError::Resource(
            VisualResourceError::Poisoned
        ))
    );
}
#[test]
fn duplicate_copies_bytes_and_shares_material() {
    // RVA 0x30800: CreateFaces(src num), memcpy num*6, num re-store,
    // SetMaterial(src material); always I3D_OK.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = resources.create_material().unwrap();
    let source = resources.create_face_group().unwrap();
    let destination = resources.create_face_group().unwrap();
    resources
        .set_material(source, Some(material), &mut backend)
        .unwrap();
    resources
        .set_faces(source, Some(&triface_vectors()), &mut backend)
        .unwrap();
    resources.release_material(material, &mut backend).unwrap();
    assert_eq!(
        resources
            .duplicate_face_group(destination, source, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(
        resources.face_group(destination).unwrap().faces,
        triface_vectors()
    );
    assert_eq!(resources.face_group(destination).unwrap().num_faces, 3);
    assert_eq!(
        resources.face_group(destination).unwrap().material,
        Some(material)
    );
    assert_eq!(resources.material(material).unwrap().references, 2);
    // Self-duplicate copies from the pre-prefix snapshot (host policy,
    // not native mirroring): bytes, count and material all survive.
    assert_eq!(
        resources
            .duplicate_face_group(source, source, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(
        resources.face_group(source).unwrap().faces,
        triface_vectors()
    );
    assert_eq!(resources.face_group(source).unwrap().num_faces, 3);
}
#[test]
fn duplicate_unknown_keys_have_no_effects() {
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let live = resources.create_face_group().unwrap();
    resources
        .set_faces(live, Some(&triface_vectors()), &mut backend)
        .unwrap();
    let foreign = FaceGroupKey {
        arena: live.arena() + 1,
        slot: live.slot(),
    };
    assert!(resources
        .duplicate_face_group(live, foreign, &mut backend)
        .is_err());
    assert!(resources
        .duplicate_face_group(foreign, live, &mut backend)
        .is_err());
    assert!(!resources.is_poisoned());
    assert_eq!(resources.face_group(live).unwrap().faces, triface_vectors());
}
#[test]
fn duplicate_manager_intake_group_projects_count_with_empty_bytes() {
    // RVA 0x30800 over manager-intake storage (install_index_block, no CPU
    // bytes): the count is duplicated, the bytes stay backend-owned.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let source = resources.create_face_group().unwrap();
    let destination = resources.create_face_group().unwrap();
    resources
        .install_index_block(source, 4, CompleteIndexBuffer::default())
        .unwrap();
    assert_eq!(
        resources
            .duplicate_face_group(destination, source, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(resources.face_group(destination).unwrap().num_faces, 4);
    assert!(resources.face_group(destination).unwrap().faces.is_empty());
    assert_eq!(
        resources.get_faces(destination).unwrap().unwrap(),
        &[] as &[I3dTriface]
    );
    resources.unlock_faces(destination).unwrap();
    assert!(!resources.is_poisoned());
}
#[test]
fn detach_material_fast_paths_share_words() {
    // RVA 0x30860: null or ref < 2 returns I3D_OK with no effects.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let bare = resources.create_face_group().unwrap();
    assert_eq!(
        resources
            .detach_face_group_material(bare, &mut backend)
            .unwrap(),
        0
    );
    // Single owner (references == 1): no-op, same key.
    let material = resources.create_material().unwrap();
    let single = resources.create_face_group().unwrap();
    resources
        .set_material(single, Some(material), &mut backend)
        .unwrap();
    resources.release_material(material, &mut backend).unwrap();
    assert_eq!(resources.material(material).unwrap().references, 1);
    assert_eq!(
        resources
            .detach_face_group_material(single, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(
        resources.face_group(single).unwrap().material,
        Some(material)
    );
}
#[test]
fn detach_shared_material_duplicates_scalars_with_release_order() {
    // RVA 0x30860 shared path: create + Duplicate + release-old + raw store.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = resources.create_material().unwrap();
    resources
        .set_material_ambient(material, [0.1, 0.2, 0.3])
        .unwrap();
    resources.set_material_alpha(material, 0.5).unwrap();
    let first = resources.create_face_group().unwrap();
    let second = resources.create_face_group().unwrap();
    resources
        .set_material(first, Some(material), &mut backend)
        .unwrap();
    resources
        .set_material(second, Some(material), &mut backend)
        .unwrap();
    resources.release_material(material, &mut backend).unwrap();
    assert_eq!(resources.material(material).unwrap().references, 2);
    assert_eq!(
        resources
            .detach_face_group_material(first, &mut backend)
            .unwrap(),
        0
    );
    let fresh = resources.face_group(first).unwrap().material.unwrap();
    assert_ne!(fresh, material);
    assert_eq!(
        resources.face_group(second).unwrap().material,
        Some(material)
    );
    // Old shared reference released once; new record keeps its creator reference.
    assert_eq!(resources.material(material).unwrap().references, 1);
    assert_eq!(resources.material(fresh).unwrap().references, 1);
    assert_eq!(resources.material(fresh).unwrap().ambient, [0.1, 0.2, 0.3]);
    assert_eq!(resources.material(fresh).unwrap().alpha, 0.5);
    assert!(!resources.is_poisoned());
}
#[test]
fn detach_shared_animated_material_derives_frames() {
    // MATF_ANIMATED selects the animated constructor for the duplicate.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let material = resources.create_animated_material().unwrap();
    let first = resources.create_face_group().unwrap();
    let second = resources.create_face_group().unwrap();
    resources
        .set_material(first, Some(material), &mut backend)
        .unwrap();
    resources
        .set_material(second, Some(material), &mut backend)
        .unwrap();
    resources.release_material(material, &mut backend).unwrap();
    assert_eq!(
        resources
            .detach_face_group_material(first, &mut backend)
            .unwrap(),
        0
    );
    let fresh = resources.face_group(first).unwrap().material.unwrap();
    assert_ne!(fresh, material);
    assert!(resources.material(fresh).unwrap().animation.is_some());
    assert_eq!(
        resources.material(fresh).unwrap().flags & 0x0400_0000,
        0x0400_0000
    );
}
#[test]
fn detach_copy_failure_releases_new_and_poisons_with_prefix() {
    // Duplicate failure: release the partial duplicate, propagate the word.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let texture = backend.texture(7, 0);
    let material = resources.create_material().unwrap();
    resources
        .set_texture(material, Some(texture), &mut backend)
        .unwrap();
    let first = resources.create_face_group().unwrap();
    let second = resources.create_face_group().unwrap();
    resources
        .set_material(first, Some(material), &mut backend)
        .unwrap();
    resources
        .set_material(second, Some(material), &mut backend)
        .unwrap();
    resources.release_material(material, &mut backend).unwrap();
    // Fail the retain inside the duplicate copy (next backend event).
    backend.fail_before = Some(backend.events.len() + 1);
    assert!(resources
        .detach_face_group_material(first, &mut backend)
        .is_err());
    assert!(resources.is_poisoned());
    // Old shared record intact; the partial duplicate record is gone.
    assert_eq!(
        resources.face_group(first).unwrap().material,
        Some(material)
    );
    assert_eq!(resources.material(material).unwrap().references, 2);
    assert_eq!(resources.material(material).unwrap().texture, Some(texture));
    let live_materials: Vec<_> = resources.materials().map(|(key, _)| key).collect();
    assert_eq!(live_materials, vec![material]);
}
fn mesh_with_levels(
    resources: &mut VisualResources,
    backend: &mut Backend,
    boxes: &[[[f32; 3]; 2]],
) -> (MeshObjectKey, Vec<MeshLevelKey>) {
    let mesh = resources.create_mesh_object().unwrap();
    let mut levels = Vec::new();
    for (i, bbox) in boxes.iter().enumerate() {
        let level = resources.create_mesh_level().unwrap();
        resources.mesh_level_mut(level).unwrap().num_vertices = (i as u32 + 1) * 4;
        resources.install_mesh_level_bbox(level, *bbox).unwrap();
        resources
            .set_lod(mesh, Some(level), i as u32, backend)
            .unwrap();
        resources.release_mesh_level(level, backend).unwrap();
        levels.push(level);
    }
    (mesh, levels)
}
#[test]
fn get_lod_returns_verbatim_slots_and_guards_indices() {
    // RVA 0x313f0: single indexed load, no clamp; host guards mirror set_lod.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let (mesh, levels) = mesh_with_levels(&mut resources, &mut backend, &[([[0.; 3], [1.; 3]])]);
    assert_eq!(resources.get_lod(mesh, 0).unwrap(), Some(levels[0]));
    assert_eq!(resources.get_lod(mesh, 1).unwrap(), None);
    // Above-num_lods residue reads back verbatim (native has no clamp).
    resources.mesh_object_mut(mesh).unwrap().levels[5] = Some(levels[0]);
    assert_eq!(resources.get_lod(mesh, 5).unwrap(), Some(levels[0]));
    assert_eq!(
        resources.get_lod(mesh, 10).unwrap_err(),
        VisualResourceError::InvalidLodIndex(10)
    );
    assert_eq!(
        resources.get_lod(mesh, i32::MAX as u32 + 1).unwrap_err(),
        VisualResourceError::UnsupportedLodIndex(i32::MAX as u32 + 1)
    );
    // Read-only on poisoned arenas (poisoned via backend failure, not field writes).
    let scratch = resources.create_material().unwrap();
    let tex = backend.texture(41, 0);
    resources
        .set_texture(scratch, Some(tex), &mut backend)
        .unwrap();
    backend.fail_after_release = true;
    let _ = resources.release_material(scratch, &mut backend);
    assert!(resources.is_poisoned());
    assert_eq!(resources.get_lod(mesh, 0).unwrap(), Some(levels[0]));
}
#[test]
fn is_mesh_compatible_matrix_and_float_robustness() {
    // RVA 0x31750: num_lods + full ten-slot null/vertex-count predicate.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let (a, _) = mesh_with_levels(
        &mut resources,
        &mut backend,
        &[([[0.; 3], [1.; 3]]), ([[0.; 3], [2.; 3]])],
    );
    let (b, bl) = mesh_with_levels(
        &mut resources,
        &mut backend,
        &[([[9.; 3], [9.; 3]]), ([[9.; 3], [9.; 3]])],
    );
    // Same vertex counts (4, 8) despite different boxes → compatible.
    assert!(resources.is_mesh_compatible(a, b).unwrap());
    // NaN / signed-zero / lod_dist / flag differences never participate.
    resources
        .install_mesh_level_bbox(bl[0], [[f32::NAN; 3], [f32::NAN; 3]])
        .unwrap();
    resources.mesh_level_mut(bl[0]).unwrap().lod_dist = f32::NAN;
    resources.mesh_level_mut(bl[1]).unwrap().mesh_flags = u32::MAX;
    resources.mesh_level_mut(bl[1]).unwrap().env_scale = -0.0;
    assert!(resources.is_mesh_compatible(a, b).unwrap());
    assert!(resources.is_mesh_compatible(b, a).unwrap());
    // Vertex-count divergence at slot 1.
    resources.mesh_level_mut(bl[1]).unwrap().num_vertices = 7;
    assert!(!resources.is_mesh_compatible(a, b).unwrap());
    resources.mesh_level_mut(bl[1]).unwrap().num_vertices = 8;
    // num_lods divergence via truncation.
    resources.set_lod(b, None, 1, &mut backend).unwrap();
    assert!(!resources.is_mesh_compatible(a, b).unwrap());
    let (c, cl) = mesh_with_levels(&mut resources, &mut backend, &[([[0.; 3], [1.; 3]])]);
    resources.set_lod(c, Some(cl[0]), 9, &mut backend).unwrap();
    let (d, dl) = mesh_with_levels(&mut resources, &mut backend, &[([[0.; 3], [1.; 3]])]);
    resources.set_lod(d, Some(dl[0]), 9, &mut backend).unwrap();
    assert!(resources.is_mesh_compatible(c, d).unwrap());
    // Synthetic null probe with num_lods held at 10: genuine slot-9 asymmetry.
    resources.mesh_object_mut(d).unwrap().levels[9] = None;
    assert_eq!(resources.mesh_object(d).unwrap().num_lods, 10);
    assert!(!resources.is_mesh_compatible(c, d).unwrap());
    assert!(!resources.is_mesh_compatible(d, c).unwrap());
    // Empty pair compatible.
    let e = resources.create_mesh_object().unwrap();
    let f = resources.create_mesh_object().unwrap();
    assert!(resources.is_mesh_compatible(e, f).unwrap());
}
#[test]
fn mesh_object_stats_prefix_sums_and_scaling() {
    // RVA 0x317a0: size 0x6c, num_lods-prefix sums, verts<<5, faces*6.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let empty = resources.create_mesh_object().unwrap();
    assert_eq!(
        resources.mesh_object_stats(empty).unwrap(),
        I3dMeshStats {
            size: 0x6c,
            num_vertices: 0,
            vertex_bytes: 0,
            num_faces: 0,
            face_bytes: 0,
        }
    );
    let g0 = resources.create_face_group().unwrap();
    let g1 = resources.create_face_group().unwrap();
    resources.link_next(g0, g1).unwrap();
    let level = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_storage(level, 4, CompleteVertexBuffer::default(), Some(g0))
        .unwrap();
    resources.face_group_mut(g0).unwrap().num_faces = 2;
    resources.face_group_mut(g1).unwrap().num_faces = 3;
    resources
        .install_mesh_level_bbox(level, [[0.; 3], [1.; 3]])
        .unwrap();
    let mesh = resources.create_mesh_object().unwrap();
    resources
        .set_lod(mesh, Some(level), 0, &mut backend)
        .unwrap();
    resources
        .set_lod(mesh, Some(level), 2, &mut backend)
        .unwrap();
    resources.release_mesh_level(level, &mut backend).unwrap();
    // Prefix covers slots 0..3 (slot 1 None skipped by host admission).
    let stats = resources.mesh_object_stats(mesh).unwrap();
    assert_eq!(stats.size, 0x6c);
    assert_eq!((stats.num_vertices, stats.num_faces), (8, 10));
    assert_eq!((stats.vertex_bytes, stats.face_bytes), (8 * 32, 10 * 6));
    // Slot above num_lods is excluded (differs from IsCompatible/Detach).
    // Hidden alias uses a separately owned level so release accounting stays
    // exact (aliasing the same level would double-release one record).
    let hidden = resources.create_mesh_level().unwrap();
    resources.mesh_object_mut(mesh).unwrap().levels[7] = Some(hidden);
    assert_eq!(resources.mesh_object_stats(mesh).unwrap(), stats);
    resources.mesh_object_mut(mesh).unwrap().levels[7] = None;
    resources.release_mesh_level(hidden, &mut backend).unwrap();
    assert_eq!(resources.release_mesh_object(mesh, &mut backend), Ok(0));
}
#[test]
fn detach_mesh_materials_order_and_sharing_predicate() {
    // RVA 0x31700: full ten-slot loop, head→tail per group, first negative aborts.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let shared = resources.create_material().unwrap();
    let lone = resources.create_material().unwrap();
    let tex = backend.texture(7, 0);
    resources
        .set_texture(shared, Some(tex), &mut backend)
        .unwrap();
    let a = resources.create_face_group().unwrap();
    let b = resources.create_face_group().unwrap();
    resources.link_next(a, b).unwrap();
    resources
        .set_material(a, Some(shared), &mut backend)
        .unwrap();
    resources
        .set_material(b, Some(shared), &mut backend)
        .unwrap();
    let c = resources.create_face_group().unwrap();
    resources.set_material(c, Some(lone), &mut backend).unwrap();
    // Group-held lone drops to refs 1 (external released after install) → skip.
    resources.release_material(lone, &mut backend).unwrap();
    let l0 = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_storage(l0, 1, CompleteVertexBuffer::default(), Some(a))
        .unwrap();
    resources
        .install_mesh_level_bbox(l0, [[0.; 3], [1.; 3]])
        .unwrap();
    let l1 = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_storage(l1, 1, CompleteVertexBuffer::default(), Some(c))
        .unwrap();
    resources
        .install_mesh_level_bbox(l1, [[0.; 3], [1.; 3]])
        .unwrap();
    let mesh = resources.create_mesh_object().unwrap();
    resources.set_lod(mesh, Some(l0), 0, &mut backend).unwrap();
    resources.set_lod(mesh, Some(l1), 1, &mut backend).unwrap();
    for level in [l0, l1] {
        resources.release_mesh_level(level, &mut backend).unwrap();
    }
    backend.events.clear();
    assert_eq!(resources.detach_mesh_materials(mesh, &mut backend), Ok(0));
    // Shared head and tail now name distinct deep copies; lone untouched.
    let ma = resources.face_group(a).unwrap().material.unwrap();
    let mb = resources.face_group(b).unwrap().material.unwrap();
    assert_ne!(ma, mb);
    assert_ne!(ma, shared);
    assert_ne!(mb, shared);
    assert_eq!(resources.face_group(c).unwrap().material, Some(lone));
    assert_eq!(resources.material(ma).unwrap().texture, Some(tex));
    assert_eq!(resources.material(mb).unwrap().texture, Some(tex));
    // Both detached groups released the shared record (refs 3 -> 1);
    // the creator external reference keeps it alive.
    assert_eq!(resources.material(shared).unwrap().references, 1);
    assert!(backend.events.contains(&Event::Retain(tex)));
    // Residue: poisoned arena rejects further detaches, state stays inspectable.
    // fail_after_release fires inside release_texture, so the scratch
    // record needs a texture for the poison injection to take effect.
    let scratch = resources.create_material().unwrap();
    let scratch_tex = backend.texture(43, 0);
    resources
        .set_texture(scratch, Some(scratch_tex), &mut backend)
        .unwrap();
    backend.fail_after_release = true;
    let _ = resources.release_material(scratch, &mut backend);
    assert!(resources.is_poisoned());
    assert_eq!(
        resources.detach_mesh_materials(mesh, &mut backend),
        Err(VisualResourceError::Poisoned.into())
    );
    assert!(resources.face_group(a).is_ok());
}
#[test]
fn duplicate_mesh_object_clear_self_null_and_full_content() {
    // RVA 0x315e0: self no-op, 10-slot clear, null-source reset; non-null
    // path duplicates every slot via duplicate_mesh_level (scalars, vertex
    // count/bbox, per-group deep copy).
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let (src, slevels) = mesh_with_levels(&mut resources, &mut backend, &[([[0.; 3], [1.; 3]])]);
    // Self-copy is an exact no-op.
    assert_eq!(
        resources.duplicate_mesh_object(src, Some(src), &mut backend),
        Ok(0)
    );
    assert_eq!(resources.mesh_object(src).unwrap().num_lods, 1);
    // Null source clears all ten slots and resets bounds + u/v ofs.
    let dst = resources.create_mesh_object().unwrap();
    let filler = resources.create_mesh_level().unwrap();
    resources
        .set_lod(dst, Some(filler), 4, &mut backend)
        .unwrap();
    assert_eq!(
        resources.duplicate_mesh_object(dst, None, &mut backend),
        Ok(0)
    );
    let record = resources.mesh_object(dst).unwrap();
    assert_eq!(record.num_lods, 0);
    assert!(record.levels.iter().all(Option::is_none));
    assert_eq!(record.bounds, MeshBoundVolume::CONSTRUCTOR);
    assert_eq!((record.u_ofs, record.v_ofs), (0., 0.));
    assert!(record.bound_volume().is_some());
    // Non-null path: clear-phase effects retained, full content installed.
    let dst2 = resources.create_mesh_object().unwrap();
    let stale = resources.create_mesh_level().unwrap();
    resources
        .set_lod(dst2, Some(stale), 0, &mut backend)
        .unwrap();
    resources.release_mesh_level(stale, &mut backend).unwrap();
    assert_eq!(
        resources.duplicate_mesh_object(dst2, Some(src), &mut backend),
        Ok(0)
    );
    assert!(!resources.is_poisoned());
    let record = resources.mesh_object(dst2).unwrap();
    assert_eq!(record.num_lods, 1);
    let dup = record.levels[0].unwrap();
    assert_ne!(dup, slevels[0]);
    assert_eq!(
        resources.mesh_level(dup).unwrap().num_vertices,
        resources.mesh_level(slevels[0]).unwrap().num_vertices
    );
    assert_eq!(
        resources.mesh_level(dup).unwrap().bbox,
        resources.mesh_level(slevels[0]).unwrap().bbox
    );
    // Stale slot was released by the clear phase; source untouched.

    assert!(resources.mesh_level(stale).is_err());
    assert_eq!(resources.mesh_level(slevels[0]).unwrap().references, 1);
    assert_eq!(resources.mesh_object(src).unwrap().num_lods, 1);
}
fn vertex_bytes(positions: &[[f32; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(positions.len() * 32);
    for p in positions {
        for c in p.iter() {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&[0u8; 20]);
    }
    out
}
#[test]
fn update_bbox_from_bytes_covers_empty_seed_and_nan_policy() {
    // RVA 0x30a50: empty -> Invalidate words; seed copies v0 (NaN
    // propagates); later NaNs ignored while numbers still absorb.
    let mut resources = VisualResources::new().unwrap();
    let level = resources.create_mesh_level().unwrap();
    resources
        .update_mesh_level_bbox_from_bytes(level, &[], 32)
        .unwrap();
    assert_eq!(
        resources.mesh_level(level).unwrap().bbox,
        VisualResources::INVALID_MESH_BOUNDS
    );
    let bytes = vertex_bytes(&[[1.0, 2.0, 3.0]]);
    resources
        .update_mesh_level_bbox_from_bytes(level, &bytes, 32)
        .unwrap();
    assert_eq!(
        resources.mesh_level(level).unwrap().bbox,
        [[1.0, 2.0, 3.0], [1.0, 2.0, 3.0]]
    );
    // Admission guards: stride < 12 and ragged length reject.
    assert_eq!(
        resources.update_mesh_level_bbox_from_bytes(level, &[0u8; 32], 8),
        Err(VisualResourceError::InvalidVertexStorage)
    );
    assert_eq!(
        resources.update_mesh_level_bbox_from_bytes(level, &[0u8; 33], 32),
        Err(VisualResourceError::InvalidVertexStorage)
    );
    // Only the bbox store mutates: num_vertices untouched.
    assert_eq!(resources.mesh_level(level).unwrap().num_vertices, 0);
}
#[test]
fn update_bbox_nan_seed_propagates_and_later_nans_ignored() {
    let mut resources = VisualResources::new().unwrap();
    let level = resources.create_mesh_level().unwrap();
    let bytes = vertex_bytes(&[[f32::NAN, 0.0, 0.0], [1.0, -1.0, 5.0]]);
    resources
        .update_mesh_level_bbox_from_bytes(level, &bytes, 32)
        .unwrap();
    let bbox = resources.mesh_level(level).unwrap().bbox;
    assert!(bbox[0][0].is_nan() && bbox[1][0].is_nan());
    assert_eq!((bbox[0][1], bbox[1][1]), (-1.0, 0.0));
    assert_eq!((bbox[0][2], bbox[1][2]), (0.0, 5.0));
}
#[test]
fn set_vertex_mesh_null_clears_and_bytes_store_with_bbox() {
    // RVA 0x30b40: null -> num 0 + Invalidate + Ok(0); bytes -> num +
    // bbox tail + Ok(0); byte-count mismatch rejects before effects.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let level = resources.create_mesh_level().unwrap();
    assert_eq!(
        resources
            .set_mesh_level_vertices(level, None, 0, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(resources.mesh_level(level).unwrap().num_vertices, 0);
    assert_eq!(
        resources.mesh_level(level).unwrap().bbox,
        VisualResources::INVALID_MESH_BOUNDS
    );
    let bytes = vertex_bytes(&[[0.0, 0.0, 0.0], [2.0, -1.0, 4.0]]);
    assert_eq!(
        resources
            .set_mesh_level_vertices(level, Some(&bytes), 2, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(resources.mesh_level(level).unwrap().num_vertices, 2);
    assert_eq!(
        resources.mesh_level(level).unwrap().bbox,
        [[0.0, -1.0, 0.0], [2.0, 0.0, 4.0]]
    );
    let before = (
        resources.mesh_level(level).unwrap().num_vertices,
        resources.mesh_level(level).unwrap().bbox,
    );
    assert_eq!(
        resources.set_mesh_level_vertices(level, Some(&bytes), 3, &mut backend),
        Err(VisualResourceOperationError::Resource(
            VisualResourceError::InvalidVertexStorage
        ))
    );
    assert!(!resources.is_poisoned());
    assert_eq!(
        (
            resources.mesh_level(level).unwrap().num_vertices,
            resources.mesh_level(level).unwrap().bbox
        ),
        before
    );
    assert!(resources
        .set_mesh_level_vertices(level, Some(&bytes), i32::MAX as u32 + 1, &mut backend)
        .is_err());
}
#[test]
fn create_vertex_mesh_zero_unlocks_and_nonzero_locks() {
    // RVA 0x30d00: num==0 -> Invalidate + false; else num store + true
    // (pointer-to-bool projection); bbox untouched (no UpdateBBox).
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let level = resources.create_mesh_level().unwrap();
    resources
        .update_mesh_level_bbox_from_bytes(level, &vertex_bytes(&[[9.0, 9.0, 9.0]]), 32)
        .unwrap();
    let bbox = resources.mesh_level(level).unwrap().bbox;
    assert!(!resources
        .create_mesh_level_vertices(level, 0, &mut backend)
        .unwrap());
    assert_eq!(
        resources.mesh_level(level).unwrap().bbox,
        VisualResources::INVALID_MESH_BOUNDS
    );
    assert!(resources
        .create_mesh_level_vertices(level, 5, &mut backend)
        .unwrap());
    assert_eq!(resources.mesh_level(level).unwrap().num_vertices, 5);
    // Num store does not touch the (invalidated) bbox.
    assert_eq!(
        resources.mesh_level(level).unwrap().bbox,
        VisualResources::INVALID_MESH_BOUNDS
    );
    let _ = bbox;
}
#[test]
fn lock_flags_quirk_models_stale_slot_or_0x10() {
    // RVA 0x30e80: flags&1 -> stale slot bits | 0x10, else 0.
    assert_eq!(VisualResources::mesh_level_lock_flags(0x1234, 0), 0);
    assert_eq!(
        VisualResources::mesh_level_lock_flags(0x1234, 1),
        0x1234 | 0x10
    );
    assert_eq!(VisualResources::mesh_level_lock_flags(7, 3), 7 | 0x10);
}
#[test]
fn face_group_at_negative_huge_and_mid_chain() {
    // RVA 0x31180: negatives/huge -> None; mid-chain exact key.
    let mut resources = VisualResources::new().unwrap();
    let a = resources.create_face_group().unwrap();
    let b = resources.create_face_group().unwrap();
    let c = resources.create_face_group().unwrap();
    resources.link_next(b, c).unwrap();
    resources.link_next(a, b).unwrap();
    let level = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_storage(level, 0, CompleteVertexBuffer::default(), Some(a))
        .unwrap();
    resources.mesh_level_mut(level).unwrap().num_fgroups = 3;
    assert_eq!(resources.face_group_at(level, -1).unwrap(), None);
    assert_eq!(resources.face_group_at(level, 3).unwrap(), None);
    assert_eq!(resources.face_group_at(level, 1).unwrap(), Some(b));
    assert_eq!(resources.face_group_at(level, 0).unwrap(), Some(a));
}
#[test]
fn count_faces_sums_and_stats_scale() {
    // RVAs 0x311c0/0x311e0: chain sums; size 0x44; verts<<5; faces*6.
    let mut resources = VisualResources::new().unwrap();
    let g0 = resources.create_face_group().unwrap();
    let g1 = resources.create_face_group().unwrap();
    resources.link_next(g0, g1).unwrap();
    let level = resources.create_mesh_level().unwrap();
    resources
        .install_mesh_level_storage(level, 3, CompleteVertexBuffer::default(), Some(g0))
        .unwrap();
    resources.face_group_mut(g0).unwrap().num_faces = 4;
    resources.face_group_mut(g1).unwrap().num_faces = 1;
    assert_eq!(resources.count_mesh_level_faces(level).unwrap(), 5);
    let stats = resources.mesh_level_stats(level).unwrap();
    assert_eq!(
        stats,
        I3dMeshStats {
            size: 0x44,
            num_vertices: 3,
            vertex_bytes: 3 * 32,
            num_faces: 5,
            face_bytes: 5 * 6,
        }
    );
    let empty = resources.create_mesh_level().unwrap();
    assert_eq!(resources.count_mesh_level_faces(empty).unwrap(), 0);
    // Native 32-bit wrap policy: MAX + 2 wraps to 1 (same at both layers).
    resources.face_group_mut(g0).unwrap().num_faces = u32::MAX;
    resources.face_group_mut(g1).unwrap().num_faces = 2;
    assert_eq!(resources.count_mesh_level_faces(level).unwrap(), 1);
    let stats = resources.mesh_level_stats(level).unwrap();
    assert_eq!(stats.num_faces, 1);
    assert_eq!(stats.face_bytes, 6);
}
#[test]
fn add_group_append_prepend_and_nan_alpha_policy() {
    // RVA 0x31220: last=true appends; opaque prepends; NaN alpha prepends
    // unless last.
    let mut resources = VisualResources::new().unwrap();
    let level = resources.create_mesh_level().unwrap();
    let g0 = resources.create_face_group().unwrap();
    resources.add_mesh_level_group(level, g0, false).unwrap();
    let g1 = resources.create_face_group().unwrap();
    resources.add_mesh_level_group(level, g1, false).unwrap();
    // Opaque prepend: g1 is now head.
    assert_eq!(resources.face_group_at(level, 0).unwrap(), Some(g1));
    assert_eq!(resources.face_group_at(level, 1).unwrap(), Some(g0));
    let g2 = resources.create_face_group().unwrap();
    resources.add_mesh_level_group(level, g2, true).unwrap();
    assert_eq!(resources.face_group_at(level, 2).unwrap(), Some(g2));
    // Translucent material appends even with last=false.
    let m = resources.create_material().unwrap();
    resources.set_material_alpha(m, 0.5).unwrap();
    let g3 = resources.create_face_group().unwrap();
    let mut backend = Backend::default();
    resources.set_material(g3, Some(m), &mut backend).unwrap();
    resources.add_mesh_level_group(level, g3, false).unwrap();
    assert_eq!(resources.face_group_at(level, 3).unwrap(), Some(g3));
    // NaN alpha is unordered: prepends unless last (FCOMP policy).
    let mn = resources.create_material().unwrap();
    resources.set_material_alpha(mn, f32::NAN).unwrap();
    let g4 = resources.create_face_group().unwrap();
    resources.set_material(g4, Some(mn), &mut backend).unwrap();
    resources.add_mesh_level_group(level, g4, false).unwrap();
    assert_eq!(resources.face_group_at(level, 0).unwrap(), Some(g4));
    let g5 = resources.create_face_group().unwrap();
    resources.set_material(g5, Some(mn), &mut backend).unwrap();
    resources.add_mesh_level_group(level, g5, true).unwrap();
    assert_eq!(resources.face_group_at(level, 5).unwrap(), Some(g5));
    // Flags-translucent range gate appends even with last=false.
    let mf = resources.create_material().unwrap();
    resources.material_mut(mf).unwrap().flags = 0x1000_0001;
    let g6 = resources.create_face_group().unwrap();
    resources.set_material(g6, Some(mf), &mut backend).unwrap();
    resources.add_mesh_level_group(level, g6, false).unwrap();
    assert_eq!(resources.face_group_at(level, 6).unwrap(), Some(g6));
    // MATF prologue stores: 0x40000/0x8000000 set mesh flag bits.
    let mp = resources.create_material().unwrap();
    resources.material_mut(mp).unwrap().flags = 0x40000 | 0x8000000;
    let g7 = resources.create_face_group().unwrap();
    resources.set_material(g7, Some(mp), &mut backend).unwrap();
    resources.add_mesh_level_group(level, g7, true).unwrap();
    assert_eq!(resources.mesh_level(level).unwrap().mesh_flags & 0x30, 0x30);
    // 0x80000 prologue: mode trick + env_scale from low byte.
    let ms = resources.create_material().unwrap();
    resources.material_mut(ms).unwrap().flags = 0x80000 | 0x01;
    let g8 = resources.create_face_group().unwrap();
    resources.set_material(g8, Some(ms), &mut backend).unwrap();
    resources.add_mesh_level_group(level, g8, true).unwrap();
    assert_eq!(
        resources.mesh_level(level).unwrap().env_scale.to_bits(),
        f32::from_bits(0x403504f3).to_bits()
    );
    assert_eq!(resources.mesh_level(level).unwrap().mesh_flags & 8, 8);
    // Low byte zero divides by zero: NumericDomain poison, group unattached.
    // Prologue stores are retained (observable on a fresh level).
    let level2 = resources.create_mesh_level().unwrap();
    let mz = resources.create_material().unwrap();
    resources.material_mut(mz).unwrap().flags = 0xC0000;
    let gz = resources.create_face_group().unwrap();
    resources.set_material(gz, Some(mz), &mut backend).unwrap();
    assert!(resources.add_mesh_level_group(level2, gz, true).is_err());
    assert!(resources.is_poisoned());
    assert_eq!(resources.mesh_level(level2).unwrap().num_fgroups, 0);
    assert!(resources.face_group(gz).unwrap().owner.is_none());
    assert_eq!(
        resources.mesh_level(level2).unwrap().mesh_flags & 0x18,
        0x18
    );
}
#[test]
fn duplicate_level_self_null_and_deep_group_copy() {
    // RVA 0x31000: self no-op; null src resets; else scalars + num/bbox
    // + per-group deep copy with AddFGroup-last append.
    let mut resources = VisualResources::new().unwrap();
    let mut backend = Backend::default();
    let src = resources.create_mesh_level().unwrap();
    let bytes = vertex_bytes(&[[1.0, 1.0, 1.0], [2.0, 2.0, 2.0]]);
    resources
        .set_mesh_level_vertices(src, Some(&bytes), 2, &mut backend)
        .unwrap();
    let g0 = resources.create_face_group().unwrap();
    resources
        .set_faces(g0, Some(&[[1, 2, 3]]), &mut backend)
        .unwrap();
    resources.add_mesh_level_group(src, g0, true).unwrap();
    let dst = resources.create_mesh_level().unwrap();
    assert_eq!(
        resources
            .duplicate_mesh_level(dst, Some(src), &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(resources.mesh_level(dst).unwrap().num_vertices, 2);
    assert_eq!(
        resources.mesh_level(dst).unwrap().bbox,
        resources.mesh_level(src).unwrap().bbox
    );
    assert_eq!(resources.mesh_level(dst).unwrap().num_fgroups, 1);
    let head = resources.mesh_level(dst).unwrap().fgroups.unwrap();
    assert_eq!(resources.face_group(head).unwrap().num_faces, 1);
    assert_ne!(head, g0);
    // Self-duplicate is a no-op; null source resets the record.
    assert_eq!(
        resources
            .duplicate_mesh_level(src, Some(src), &mut backend)
            .unwrap(),
        0
    );
    let dst2 = resources.create_mesh_level().unwrap();
    assert_eq!(
        resources
            .duplicate_mesh_level(dst2, None, &mut backend)
            .unwrap(),
        0
    );
    assert_eq!(resources.mesh_level(dst2).unwrap().num_vertices, 0);
    assert_eq!(
        resources.mesh_level(dst2).unwrap().bbox,
        VisualResources::INVALID_MESH_BOUNDS
    );
    assert!(!resources.is_poisoned());
}
