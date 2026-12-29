use super::*;
pub(crate) fn frame(kind: u8, parent: Option<usize>, position: [f32; 3]) -> lhr_assets::Frame {
    lhr_assets::Frame {
        kind,
        visual: (kind == 1).then_some(0),
        render_flags: 0x40,
        logic_flags: 0x21,
        culling: 0x11,
        name: "fixture".into(),
        name_bytes: b"fixture".to_vec(),
        properties: vec![0xff, 0, 0x80],
        dummy_bounds: (kind == 6).then_some([[0.; 3], [1.; 3]]),
        light: None,
        joint: None,
        skin: None,
        morph: None,
        lensflare: None,
        mirror: None,
        target: None,
        occluder: None,
        sector: None,
        parent,
        position,
        scale: [1.; 3],
        rotation_wxyz: [1., 0., 0., 0.],
        instance: None,
        lods: Vec::new(),
    }
}
#[test]
fn frame_progress_reborrows_live_links_and_keeps_untransferred_stop_prefix() {
    crate::native_precision::Pc24PrecisionState::default().run(|| {
        let source = Arc::new(Model {
            materials: vec![],
            frames: vec![
                frame(6, None, [1.0, 0.0, 0.0]),
                frame(6, Some(0), [2.0, 0.0, 0.0]),
                frame(6, Some(1), [3.0, 0.0, 0.0]),
            ],
        });
        let mut arena = ModelArena::default();
        let model = arena.create_model().unwrap();
        let identity = arena.lookup_reference(model.root());
        let mut reports = Vec::new();
        let mut marker = None;
        let mut reached = Vec::new();
        let failure = arena
            .load_parsed_into_model_for_root_reporting(
                model,
                source.clone(),
                None,
                &[],
                &mut |arena, index| {
                    assert_eq!(arena.lookup_reference(model.root()), identity);
                    reached = arena
                        .frames
                        .iter()
                        .filter(|loaded| {
                            loaded.alive
                                && loaded
                                    .source
                                    .as_ref()
                                    .is_some_and(|owner| Arc::ptr_eq(owner, &source))
                        })
                        .map(|loaded| loaded.key)
                        .collect();
                    assert_eq!(reached.len(), index);
                    assert!(arena.model(model).unwrap().frames.is_empty());
                    assert_eq!(arena.links(model.root()).unwrap().child, None);
                    for &key in &reached {
                        assert_eq!(arena.frame(key).unwrap().references, 1);
                        assert_eq!(arena.frame(key).unwrap().owner, None);
                    }
                    reports.push(index);
                    match index {
                        0 => {
                            let key = arena.create_dummy_frame().unwrap();
                            arena.set_frame_property(key, Some(b"frame-zero")).unwrap();
                            marker = Some(key);
                        }
                        1 => {
                            let key = marker.unwrap();
                            assert_eq!(arena.frame_property_or_empty(key).unwrap(), b"frame-zero");
                            arena.set_frame_property(key, Some(b"frame-one")).unwrap();
                            assert_eq!(
                                arena.frame_world_position(reached[0]).unwrap(),
                                [1.0, 0.0, 0.0]
                            );
                            arena
                                .set_frame_position(reached[0], [7.0, 0.0, 0.0])
                                .unwrap();
                        }
                        2 => {
                            assert_eq!(
                                arena.frame_property_or_empty(marker.unwrap()).unwrap(),
                                b"frame-one"
                            );
                            assert_eq!(arena.links(reached[0]).unwrap().child, Some(reached[1]));
                            assert_eq!(arena.links(reached[1]).unwrap().parent, Some(reached[0]));
                            assert_eq!(
                                arena.frame_world_position(reached[1]).unwrap(),
                                [9.0, 0.0, 0.0]
                            );
                            arena
                                .set_frame_property(reached[1], Some(b"stopped"))
                                .unwrap();
                            return Err(ModelError::LoadCallback("frame-stop".into()));
                        }
                        other => panic!("unexpected frame callback: {other}"),
                    }
                    Ok(())
                },
            )
            .unwrap_err();
        assert_eq!(failure.error, ModelError::LoadCallback("frame-stop".into()));
        assert_eq!(reports, [0, 1, 2]);
        assert_eq!(failure.partial.model(), model);
        assert_eq!(failure.partial.frames(), reached);
        assert_eq!(failure.partial.transferred_frames(), 0);
        assert!(arena.model(model).unwrap().frames.is_empty());
        assert_eq!(arena.links(model.root()).unwrap().child, None);
        assert_eq!(
            arena.frame_world_position(reached[1]).unwrap(),
            [9.0, 0.0, 0.0]
        );
        assert_eq!(
            arena.frame_property_or_empty(reached[1]).unwrap(),
            b"stopped"
        );
        assert_eq!(
            arena.frame_property_or_empty(marker.unwrap()).unwrap(),
            b"frame-one"
        );
        assert_eq!(arena.live_frame_count(), 4);
        for (index, &key) in reached.iter().enumerate() {
            let loaded = arena.frame(key).unwrap();
            assert_eq!(loaded.source_index, Some(index));
            assert_eq!(loaded.references, 1);
            assert_eq!(loaded.owner, None);
            assert!(Arc::ptr_eq(loaded.source.as_ref().unwrap(), &source));
        }
        for key in reached.into_iter().rev() {
            arena.release(key).unwrap();
        }
        arena.release(marker.unwrap()).unwrap();
        arena.release(model.root()).unwrap();
        assert_eq!(arena.live_frame_count(), 0);
    });
}
#[test]
fn rva_0x1be40_link_sector_moves_scene_ring() {
    // LS3DF RVA 0x1be40 (VA 0x1001be40): LinkTo sector EnumProc over the
    // owned sector scene ring; other kinds are missing sector records.
    let mut arena = ModelArena::default();
    let scene = arena.construct_scene_owner_prefix().unwrap();
    let sector = arena.create_sector_frame().unwrap();
    arena
        .link_sector_scene_ring(sector.frame(), Some(scene))
        .unwrap();
    assert_eq!(arena.sector(sector).unwrap().scene, Some(scene));
    arena.link_sector_scene_ring(sector.frame(), None).unwrap();
    assert_eq!(arena.sector(sector).unwrap().scene, None);
    let dummy = arena.create_dummy_frame().unwrap();
    assert!(arena.link_sector_scene_ring(dummy, Some(scene)).is_err());
}
#[test]
fn rva_0x1be60_link_occluder_moves_scene_ring() {
    // LS3DF RVA 0x1be60 (VA 0x1001be60): LinkTo occluder EnumProc over
    // the owned occluder scene ring; unregistered frames stay errors.
    let mut arena = ModelArena::default();
    let scene = arena.construct_scene_owner_prefix().unwrap();
    let occluder = arena.create_occluder().unwrap();
    arena
        .link_occluder_scene_ring(occluder.frame(), Some(scene))
        .unwrap();
    assert_eq!(arena.occluder(occluder).unwrap().scene, Some(scene));
    arena
        .link_occluder_scene_ring(occluder.frame(), None)
        .unwrap();
    assert_eq!(arena.occluder(occluder).unwrap().scene, None);
    let sector = arena.create_sector_frame().unwrap();
    assert!(arena
        .link_occluder_scene_ring(sector.frame(), Some(scene))
        .is_err());
}
#[test]
fn rva_0x1be80_link_area_moves_scene_ring() {
    // LS3DF RVA 0x1be80 (VA 0x1001be80): LinkTo area EnumProc over the
    // owned area scene ring; unregistered frames stay errors.
    let mut arena = ModelArena::default();
    let scene = arena.construct_scene_owner_prefix().unwrap();
    let area = arena.create_area().unwrap();
    arena
        .link_area_scene_ring(area.frame(), Some(scene))
        .unwrap();
    assert_eq!(arena.area(area).unwrap().scene, Some(scene));
    arena.link_area_scene_ring(area.frame(), None).unwrap();
    assert_eq!(arena.area(area).unwrap().scene, None);
    let dummy = arena.create_dummy_frame().unwrap();
    assert!(arena.link_area_scene_ring(dummy, Some(scene)).is_err());
}
#[test]
fn frame_name_collapses_null_to_empty() {
    // Working name for inlined I3D_frame::GetName (I3D.h:583-587): no
    // LS3DF FUNCTION address exists (only Game.exe 0x47ad00, unclaimed).
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let root = model.root();
    assert_eq!(arena.frame_name_or_empty(root).unwrap(), b"");
    arena.set_frame_name(root, Some(b"m")).unwrap();
    assert_eq!(arena.frame_name_or_empty(root).unwrap(), b"m");
}
#[test]
fn frame_orig_name_collapses_missing_to_empty() {
    // Working name for inlined I3D_frame::GetOrigName (I3D.h:589-592):
    // no LS3DF FUNCTION address is recorded at all.
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let root = model.root();
    assert_eq!(arena.frame_orig_name_or_empty(root).unwrap(), b"");
    arena.set_frame_name(root, Some(b"m")).unwrap();
    assert_eq!(arena.frame_orig_name_or_empty(root).unwrap(), b"m");
}
#[test]
fn mirror_visual_loads_state_and_releases_cleanly_on_close() {
    let mut mirror_frame = frame(1, None, [1., 2., 3.]);
    mirror_frame.visual = Some(8);
    mirror_frame.render_flags = 0x10;
    mirror_frame.logic_flags = 0x00;
    mirror_frame.mirror = Some(lhr_assets::MirrorRecord {
        bbox_min: [-1.0, -2.0, -3.0],
        bbox_max: [1.0, 2.0, 3.0],
        bsphere_pos: [0.0, 0.5, 0.0],
        bsphere_radius: 3.75,
        view_box: [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ],
        color: [0.25, 0.5, 0.75],
        range: 100.0,
        vertices: vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
        faces: vec![[0, 1, 2]],
    });
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![mirror_frame],
    });
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let key = arena
        .load_parsed_into_model(model, source)
        .unwrap()
        .frames()[0];
    let state = arena.mirror_state(key).unwrap();
    assert_eq!(state.verts.len(), 3);
    assert_eq!(state.faces.len(), 1);
    assert_eq!(state.color, [0.25, 0.5, 0.75]);
    assert_eq!(state.range, 100.0);
    assert!(state.has_view_box());
    assert!(!state.is_prepared());
    assert_eq!(
        arena.state(key).unwrap().visual_flags & crate::frame_mirror::VISF_BOUND_VALID,
        crate::frame_mirror::VISF_BOUND_VALID
    );
    let bytes_while_live = arena.storage_bytes().unwrap();
    arena.close(model).unwrap();
    assert!(arena.frame(key).is_err());
    let bytes_after_close = arena.storage_bytes().unwrap();
    assert!(bytes_after_close < bytes_while_live);
}
#[test]
fn frame_property_reads_first_nul_terminated_prefix() {
    // Working name for inlined I3D_frame::GetProperty (I3D.h:625-630,
    // game-build branch): no LS3DF FUNCTION address and no Game.exe copy
    // exist; only the setter has one (RVA 0x1c700).
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let root = model.root();
    assert_eq!(arena.frame_property_or_empty(root).unwrap(), b"");
    arena.set_frame_property(root, Some(b"prop\0tail")).unwrap();
    assert_eq!(arena.frame_property_or_empty(root).unwrap(), b"prop");
    arena.set_frame_property(root, Some(b"")).unwrap();
    assert_eq!(arena.frame_property_or_empty(root).unwrap(), b"");
    assert!(arena.frame_property_or_empty(FrameKey(u32::MAX)).is_err());
}
#[test]
fn frame_user_data_word_reports_raw_word_or_unsupported() {
    // Working name for inlined I3D_frame::GetData (I3D.h:595-600): no
    // LS3DF FUNCTION address and no Game.exe copy exist.
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let root = model.root();
    assert_eq!(arena.frame_user_data_word(root).unwrap(), Some(0));
    arena
        .set_user_data(
            root,
            crate::actor_frames::FrameUserData::ExternalRecord(0x1234),
        )
        .unwrap();
    assert_eq!(arena.frame_user_data_word(root).unwrap(), Some(0x1234));
    arena
        .set_user_data(root, crate::actor_frames::FrameUserData::Opaque)
        .unwrap();
    assert_eq!(arena.frame_user_data_word(root).unwrap(), None);
    assert!(arena.frame_user_data_word(FrameKey(u32::MAX)).is_err());
}
#[test]
fn model_file_name_collapses_absent_to_empty() {
    // Working name for inlined I3D_model::GetFileName (I3D.h:5078-5082):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47adc0).
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    assert_eq!(arena.model_file_name_or_empty(model).unwrap(), b"");
    assert!(arena
        .model_file_name_or_empty(ModelKey(FrameKey(u32::MAX)))
        .is_err());
}
#[test]
fn lensflare_owns_live_source_and_material_associations_until_close() {
    let mut glow = frame(1, None, [1., 2., 3.]);
    glow.visual = Some(6);
    glow.render_flags = 0;
    glow.lensflare = Some(lhr_assets::LensflareRecord {
        glows: vec![lhr_assets::LensflareGlowRecord {
            position: 0.25,
            material: 0,
        }],
    });
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![glow],
    });
    let mut arena = ModelArena::default();
    let first = arena.create_model().unwrap();
    let second = arena.create_model().unwrap();
    let first_frame = arena
        .load_parsed_into_model(first, source.clone())
        .unwrap()
        .frames()[0];
    let second_frame = arena
        .load_parsed_into_model(second, source.clone())
        .unwrap()
        .frames()[0];
    assert_eq!(arena.state(first_frame).unwrap().kind, FrameKind::Lensflare);
    assert_eq!(
        arena.lensflare_source(first_frame).unwrap().0.glows[0].position,
        0.25
    );
    assert_eq!(
        arena.frames[arena.frame_index(first_frame).unwrap()]
            .visual_bounds
            .unwrap()
            .radius,
        0.01
    );
    assert!(Arc::ptr_eq(
        arena.frame(first_frame).unwrap().source.as_ref().unwrap(),
        &source
    ));
    arena.close(first).unwrap();
    assert_eq!(
        arena.lensflare_source(second_frame).unwrap().0.glows[0].material,
        0
    );
}
#[test]
fn lensflare_interrupted_material_load_blocks_replay_and_releases_prefix() {
    let directory = std::env::temp_dir().join(format!("lhr-lens-prefix-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let material = |texture: &str| lhr_assets::Material {
        flags: 0,
        ambient: [1.; 3],
        diffuse: [1.; 3],
        texture: texture.into(),
        emission: [0.; 3],
        opacity: 1.,
        alpha_texture: None,
        reflection: None,
        environment_texture: None,
        animation: None,
    };
    let mut flare = frame(1, None, [0.; 3]);
    flare.visual = Some(6);
    flare.render_flags = 0;
    flare.lensflare = Some(lhr_assets::LensflareRecord {
        glows: [0, 1]
            .map(|material| lhr_assets::LensflareGlowRecord {
                position: 0.,
                material,
            })
            .to_vec(),
    });
    let source = Arc::new(Model {
        materials: vec![material(""), material("missing.bmp")],
        frames: vec![flare],
    });
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let key = arena
        .load_parsed_into_model(model, source.clone())
        .unwrap()
        .frames()[0];
    assert!(matches!(
        arena.load_plain_visual_resources(model, &installation),
        Err(ModelError::LoadedVisual(
            crate::loaded_visual_resources::LoadedVisualError::Asset(_)
        ))
    ));
    assert!(arena
        .loaded_visual_resources()
        .unwrap()
        .has_incomplete_admission());
    assert_eq!(
        arena
            .frame(key)
            .unwrap()
            .lensflare_materials
            .as_ref()
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        arena.load_plain_visual_resources(model, &installation),
        Err(ModelError::LoadedVisual(
            crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission
        ))
    ));
    arena.close(model).unwrap();
    assert_eq!(
        arena
            .loaded_visual_resources()
            .unwrap()
            .lensflare_material_references(&source, 0),
        None
    );
    drop(installation);
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn lensflare_forward_destructor_cursor_resumes_after_released_prefix() {
    let directory =
        std::env::temp_dir().join(format!("lhr-lens-destructor-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let material = lhr_assets::Material {
        flags: 0,
        ambient: [1.; 3],
        diffuse: [1.; 3],
        texture: String::new(),
        emission: [0.; 3],
        opacity: 1.,
        alpha_texture: None,
        reflection: None,
        environment_texture: None,
        animation: None,
    };
    let mut flare = frame(1, None, [0.; 3]);
    flare.visual = Some(6);
    flare.render_flags = 0;
    flare.lensflare = Some(lhr_assets::LensflareRecord {
        glows: [0, 1]
            .map(|material| lhr_assets::LensflareGlowRecord {
                position: 0.,
                material,
            })
            .to_vec(),
    });
    let source = Arc::new(Model {
        materials: vec![material.clone(), material],
        frames: vec![flare],
    });
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let key = arena
        .load_parsed_into_model(model, source.clone())
        .unwrap()
        .frames()[0];
    arena
        .load_plain_visual_resources(model, &installation)
        .unwrap();
    let index = arena.frame_index(key).unwrap();
    let first = arena.frames[index].lensflare_materials.as_ref().unwrap()[0];
    arena
        .loaded_visual_resources_mut()
        .unwrap()
        .release_lensflare_glow_material(&source, 0, first)
        .unwrap();
    arena.frames[index].lensflare_release_cursor = 1;
    arena.close(model).unwrap();
    let owner = arena.loaded_visual_resources().unwrap();
    assert_eq!(owner.lensflare_material_references(&source, 0), None);
    assert_eq!(owner.lensflare_material_references(&source, 1), None);
    drop(installation);
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn singlemesh_pose_failure_retains_object_but_cannot_replay_as_success() {
    let directory =
        std::env::temp_dir().join(format!("lhr-singlemesh-pose-prefix-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let mut visual = frame(1, None, [0.; 3]);
    visual.visual = Some(2);
    visual.render_flags = 0;
    visual.lods = vec![lhr_assets::Lod {
        distance: 0.,
        uv_only: None,
        vertices: [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]
            .map(|position| lhr_assets::Vertex {
                position,
                normal: [0., 0., 1.],
                uv: [0.; 2],
            })
            .to_vec(),
        groups: vec![lhr_assets::FaceGroup {
            material: lhr_assets::UNASSIGNED_MATERIAL,
            indices: vec![0, 1, 2],
        }],
    }];
    visual.skin = Some(lhr_assets::SkinRecord {
        lods: vec![lhr_assets::SkinLodRecord { definition: None }],
    });
    let source = Arc::new(Model {
        frames: vec![visual],
        materials: vec![],
    });
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let key = arena
        .load_parsed_into_model(model, source)
        .unwrap()
        .frames()[0];
    assert_eq!(
        arena.load_plain_visual_resources(model, &installation),
        Err(ModelError::SkinPose(SkinPoseError::Source(
            "first skin definition unavailable"
        )))
    );
    assert!(arena.frame_object_resources(key).unwrap().is_some());
    assert!(arena
        .loaded_visual_resources()
        .unwrap()
        .has_incomplete_admission());
    assert_eq!(
        arena.load_plain_visual_resources(model, &installation),
        Err(ModelError::LoadedVisual(
            crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission
        ))
    );
    arena.close(model).unwrap();
    arena.reclaim_unused_visual_buffers().unwrap();
    assert_eq!(
        arena
            .loaded_visual_resources()
            .unwrap()
            .backend()
            .live_graphics(),
        0
    );
    drop(installation);
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn shared_arena_load_close_keeps_external_survivors_and_other_models() {
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(6, None, [1., 2., 3.])],
    });
    let mut arena = ModelArena::default();
    let scene = arena.construct_scene_owner_prefix().unwrap();
    let first = arena.create_model().unwrap();
    let second = arena.create_model().unwrap();
    arena.scene_add_frame(scene, first.root()).unwrap();
    arena.scene_add_frame(scene, second.root()).unwrap();
    let first_content = arena.load_parsed_into_model(first, source.clone()).unwrap();
    let second_content = arena
        .load_parsed_into_model(second, source.clone())
        .unwrap();
    let survivor = first_content.frames()[0];
    arena.retain(survivor).unwrap();
    arena.close(first).unwrap();
    assert_eq!(arena.frame(survivor).unwrap().owner, None);
    assert_eq!(arena.links(survivor).unwrap().parent, Some(first.root()));
    assert!(Arc::ptr_eq(
        arena.frame(survivor).unwrap().source.as_ref().unwrap(),
        &source
    ));
    assert_eq!(arena.model(second).unwrap().frames, second_content.frames());
    let reloaded = arena.load_parsed_into_model(first, source).unwrap();
    assert_ne!(reloaded.frames()[0], survivor);
    arena.release(survivor).unwrap();
    assert!(arena.frame(survivor).is_err());
    arena.close(first).unwrap();
    arena.close(second).unwrap();
    assert_eq!(
        arena.scene(scene).unwrap().frames(),
        &[first.root(), second.root()]
    );
}
#[test]
fn shared_intake_failure_transfers_prefix_and_rejects_stale_or_foreign_resume() {
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(6, None, [0.; 3]), frame(99, None, [0.; 3])],
    });
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let mut failure = arena.load_parsed_into_model(model, source).unwrap_err();
    assert!(matches!(
        failure.error,
        ModelError::UnsupportedFrame { index: 1, .. }
    ));
    assert_eq!(failure.partial.transferred_frames(), 1);
    assert_eq!(
        arena.frame(failure.partial.frames()[0]).unwrap().references,
        1
    );
    let mut other = ModelArena::default();
    other.create_model().unwrap();
    assert_eq!(
        other.transfer_shared_model_content(&mut failure.partial),
        Err(ModelError::ForeignArena)
    );
    arena.close(model).unwrap();
    assert_eq!(
        arena.transfer_shared_model_content(&mut failure.partial),
        Err(ModelError::StaleParsedContent(model))
    );
}
#[test]
fn model_prefix_uses_original_names_across_repeated_rename_and_reset() {
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let content = arena
        .load_parsed_into_model(
            model,
            Arc::new(Model {
                materials: vec![],
                frames: vec![frame(6, None, [0.; 3])],
            }),
        )
        .unwrap();
    let key = content.frames()[0];
    arena.set_fast_find_enabled(true);
    arena.set_frame_name(model.root(), Some(b"taxi")).unwrap();
    arena.propagate_model_name(model).unwrap();
    assert_eq!(arena.frame(key).unwrap().name_bytes, b"taxi.fixture");
    assert_eq!(
        arena.original_name_pointer(key).unwrap(),
        crate::frame_fast_lookup::OriginalFrameName::Offset(5)
    );
    arena.set_frame_name(model.root(), Some(b"other")).unwrap();
    arena.propagate_model_name(model).unwrap();
    assert_eq!(arena.frame(key).unwrap().name_bytes, b"other.fixture");
    arena.set_frame_name(model.root(), None).unwrap();
    arena.propagate_model_name(model).unwrap();
    assert_eq!(arena.frame(key).unwrap().name_bytes, b"fixture");
    assert_eq!(
        arena.original_name_pointer(key).unwrap(),
        crate::frame_fast_lookup::OriginalFrameName::Offset(0)
    );
    arena.close(model).unwrap();
    assert_eq!(arena.fast_tree_root(), None);
}
#[test]
fn filename_allocations_are_fresh_sharing_explicit_and_close_releases_last() {
    let mut arena = ModelArena::default();
    let a = arena.create_model().unwrap();
    let b = arena.create_model().unwrap();
    let c = arena.create_model().unwrap();
    arena.allocate_model_filename(a, b"models/car.4ds").unwrap();
    arena.allocate_model_filename(b, b"models/car.4ds").unwrap();
    let a_name = arena.model_filename(a).unwrap().unwrap();
    let b_name = arena.model_filename(b).unwrap().unwrap();
    assert_ne!(a_name, b_name);
    arena.copy_model_filename_reference(c, a).unwrap();
    assert_eq!(arena.filename(a_name).unwrap().references(), 2);
    arena.close(a).unwrap();
    assert_eq!(arena.filename(a_name).unwrap().references(), 1);
    arena.close(c).unwrap();
    assert!(arena.filename(a_name).is_err());
    assert_eq!(arena.filename(b_name).unwrap().references(), 1);
    let other = ModelArena::default();
    assert_eq!(
        other.filename(b_name).unwrap_err(),
        ModelError::ForeignArena
    );
}
#[test]
fn vehicle_projection_reads_live_filename_ownership_and_rejects_stale_or_oversize() {
    use crate::vehicle_frame_backend::{
        VehicleFrameBackend, VehicleFrameError, VehicleFrameMemory,
    };
    use crate::vehicle_init::VehicleInitBackend;
    let mut arena = ModelArena::default();
    let a = arena.create_model().unwrap();
    let b = arena.create_model().unwrap();
    let c = arena.create_model().unwrap();
    let oversized = arena.create_model().unwrap();
    let raw_name = b"models\\car.i3d";
    arena.allocate_model_filename(a, raw_name).unwrap();
    arena.allocate_model_filename(b, raw_name).unwrap();
    arena.copy_model_filename_reference(c, a).unwrap();
    arena
        .allocate_model_filename(oversized, &vec![b'x'; 0x10000])
        .unwrap();
    let mut heap = VehicleFrameMemory::default();
    let mut backend = VehicleFrameBackend::new(&mut arena, &mut heap);
    let a_frame = backend.frame_address(a.root()).unwrap();
    let b_frame = backend.frame_address(b.root()).unwrap();
    let c_frame = backend.frame_address(c.root()).unwrap();
    let oversized_frame = backend.frame_address(oversized.root()).unwrap();
    let pointer = backend.read_word(a_frame + 0x154).unwrap();
    assert_ne!(pointer, backend.read_word(b_frame + 0x154).unwrap());
    assert_eq!(pointer, backend.read_word(c_frame + 0x154).unwrap());
    assert_eq!(backend.read_word(pointer - 4).unwrap(), 2);
    for (offset, expected) in raw_name.iter().copied().chain([0]).enumerate() {
        assert_eq!(
            backend.read_byte(pointer + offset as u32).unwrap(),
            expected
        );
    }
    let beyond = pointer + raw_name.len() as u32 + 1;
    assert_eq!(
        backend.read_byte(beyond),
        Err(VehicleFrameError::Address(beyond))
    );
    assert_eq!(
        backend.write_byte(pointer, b'X'),
        Err(VehicleFrameError::Address(pointer))
    );
    assert_eq!(
        backend.free(pointer),
        Err(VehicleFrameError::Address(pointer))
    );
    assert!(matches!(
        backend.read_word(oversized_frame + 0x154),
        Err(VehicleFrameError::Address(_))
    ));
    backend.arena_mut().close(a).unwrap();
    assert_eq!(backend.read_word(a_frame + 0x154).unwrap(), 0);
    assert_eq!(backend.read_word(pointer - 4).unwrap(), 1);
    backend.arena_mut().close(c).unwrap();
    assert!(matches!(
        backend.read_byte(pointer),
        Err(VehicleFrameError::Arena(ModelError::UnknownFilename(_)))
    ));
    backend
        .arena_mut()
        .allocate_model_filename(a, raw_name)
        .unwrap();
    assert_ne!(pointer, backend.read_word(a_frame + 0x154).unwrap());
    assert!(matches!(
        backend.read_byte(pointer),
        Err(VehicleFrameError::Arena(ModelError::UnknownFilename(_)))
    ));
}
#[test]
fn original_static_path_rewrites_and_preserves_the_native_extension_rejection() {
    assert_eq!(
        original_static_geometry_path(b"models/example.i3d").unwrap(),
        "models/example.4ds"
    );
    assert_eq!(
        original_static_geometry_path(b"ab.other").unwrap(),
        "ab.4ds"
    );
    for name in [
        b"a.i3d".as_slice(),
        b".i3d",
        b"ab.4ds",
        b"ab.4DS",
        b"no_extension",
        b"",
    ] {
        assert_eq!(
            original_static_geometry_path(name),
            Err(ModelError::NativeModelOpenResult(0x80000007))
        );
    }
    let mut name = b"ab.".to_vec();
    name.extend(std::iter::repeat_n(b'x', 300));
    assert_eq!(original_static_geometry_path(&name).unwrap(), "ab.4ds");
    let mut name = vec![b'x'; 267];
    name.extend_from_slice(b".z");
    assert!(matches!(
        original_static_geometry_path(&name),
        Err(ModelError::OriginalModelOpenUnavailable(_))
    ));
}
#[test]
fn installation_reopen_reads_real_file_closes_before_lookup_and_retains_root() {
    let path = std::env::temp_dir().join(format!(
        "lhr-shared-model-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir(&path).unwrap();
    let mut bytes = b"4DS\0".to_vec();
    bytes.extend(29u16.to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend([0; 5]);
    std::fs::write(path.join("fixture.4ds"), &bytes).unwrap();
    std::fs::create_dir(path.join("models")).unwrap();
    std::fs::write(path.join("models/fixture.4ds"), &bytes).unwrap();
    let installation = lhr_assets::Installation::open(&path).unwrap();
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    arena
        .reopen_model_asset(model, &installation, "fixture.4ds")
        .unwrap();
    let filename = arena.model_filename(model).unwrap().unwrap();
    assert_eq!(arena.filename(filename).unwrap().bytes(), b"fixture.4ds");
    arena.set_frame_name(model.root(), Some(b"placed")).unwrap();
    arena.set_fast_find_enabled(true);
    arena
        .open_original_static_model(model, &installation, "fixture.i3d")
        .unwrap();
    assert!(arena.fast_tree.enabled);
    assert!(arena.filename(filename).is_err());
    let original_filename = arena.model_filename(model).unwrap().unwrap();
    assert_eq!(
        arena.filename(original_filename).unwrap().bytes(),
        b"fixture.i3d"
    );
    arena
        .open_original_static_model(model, &installation, "models\\fixture.i3d")
        .unwrap();
    assert!(arena.filename(original_filename).is_err());
    let original_filename = arena.model_filename(model).unwrap().unwrap();
    assert_eq!(
        arena.filename(original_filename).unwrap().bytes(),
        b"models\\fixture.i3d"
    );
    let rejected = arena
        .open_original_static_model(model, &installation, "fixture.4ds")
        .unwrap_err();
    assert_eq!(
        rejected.error,
        ModelError::NativeModelOpenResult(0x80000007)
    );
    assert!(arena.filename(original_filename).is_err());
    assert!(arena.fast_tree.enabled);

    let failure = arena
        .reopen_model_asset(model, &installation, "missing.4ds")
        .unwrap_err();
    assert!(matches!(failure.error, ModelError::Asset(_)));
    assert_eq!(arena.model_filename(model).unwrap(), None);
    assert!(arena.filename(filename).is_err());
    assert_eq!(arena.model(model).unwrap().key, model);
    std::fs::remove_dir_all(path).unwrap();
}
#[test]
fn materializes_owned_hierarchy_and_original_bytes() {
    let mut parent = frame(6, None, [10., 0., 0.]);
    parent.scale = [2.; 3];
    parent.dummy_bounds.as_mut().unwrap()[0][0] = f32::from_bits(0x7fc01234);
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![parent, frame(1, Some(0), [1., 2., 3.])],
    });
    let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
    assert!(Arc::ptr_eq(&source, loaded.source()));
    assert!(loaded.is_complete());
    let keys = loaded.source_frame_keys().to_vec();
    let matrices = loaded.world_matrices().unwrap();
    assert_eq!(&matrices[1].elements[12..15], &[12., 4., 6.]);
    assert_eq!(
        loaded.arena.graph.links(keys[0]).unwrap().parent,
        Some(loaded.root())
    );
    assert_eq!(
        loaded.arena.graph.links(keys[1]).unwrap().parent,
        Some(keys[0])
    );
    for &key in &keys {
        let f = loaded.arena.frame(key).unwrap();
        assert_eq!(f.references, 1);
        assert_eq!(f.owner, Some(loaded.root.into()));
        assert_eq!(f.properties, [0xff, 0, 0x80]);
    }
    assert_eq!(
        loaded.arena.frame(keys[0]).unwrap().dummy_bounds.unwrap()[0][0].to_bits(),
        0x7fc01234
    );
    assert!(loaded.storage_bytes().unwrap() > 0);
}
#[test]
fn model_ctor_rva_0x33410_sets_null_filename_null_controller_model_kind() {
    // PC RVA 0x33410 (VA 0x10033410; REA formed Ghidra body FUN_10033410,
    // ev_2f374fe7...; mafia-re I3d_model.cpp:14-21): the three derived
    // words are file_name NULL, ipol_set NULL and m_Type FRAME_MODEL on
    // top of the base-frame projection.
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let mi = arena.model_index(model).unwrap();
    assert!(arena.models[mi].filename.is_none());
    assert!(arena.models[mi].original_ipol_set.is_none());
    assert_eq!(
        arena.state(model.root()).unwrap().kind,
        crate::frame_transform::FrameKind::Model
    );
    // Base projection words ride along: identity matrices, unit scale,
    // identity rotation, ctor flags and empty name stores.
    let state = arena.state(model.root()).unwrap();
    assert_eq!(state.scale, [1., 1., 1.]);
    assert_eq!(state.flags, 0x4000003d);
    arena.release(model.root()).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn model_add_delete_frame_rvas_0x33680_0x33720_order_and_residue() {
    // PC RVAs 0x33680/0x33720 (VAs 0x10033680/0x10033720; REA formed
    // Ghidra bodies FUN_10033680/FUN_10033720; mafia-re
    // I3d_model.cpp:80-104): AddFrame retains first, then deletes from
    // the previous owner, pushes and stores the owner; DeleteFrame
    // swap-removes, nulls the owner and releases on a positive count.
    // A miss maps to FrameNotOwned (native OBJECTNOTFOUND, disclosed).
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let member = arena.create_dummy_frame().unwrap();
    assert_eq!(arena.frame(member).unwrap().references, 1);
    arena.add_frame(model, member).unwrap();
    assert_eq!(arena.frame(member).unwrap().references, 2);
    assert_eq!(arena.frame_owner_of(member).unwrap(), Some(model.into()));
    arena.delete_frame(model, member).unwrap();
    assert_eq!(arena.frame(member).unwrap().references, 1);
    assert_eq!(arena.frame_owner_of(member).unwrap(), None);
    assert!(matches!(
        arena.delete_frame(model, member),
        Err(ModelError::FrameNotOwned { .. })
    ));
    arena.release(member).unwrap();
    arena.release(model.root()).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn working_name_owner_fastfind_lastdestroyed_readers() {
    // Working names, no LS3DF FUNCTION addresses: m_pOwner at +0x10c
    // (delete path only, RVA 0x1ab00), renderState[RS_FAST_FIND] (name
    // verbs only) and the lastDestroyedFrame global (dtor/Enum guards).
    let mut arena = ModelArena::default();
    assert!(!arena.fast_find_enabled());
    arena.set_fast_find_enabled(true);
    assert!(arena.fast_find_enabled());
    assert_eq!(arena.last_destroyed_frame(), None);
    let model = arena.create_model().unwrap();
    let member = arena.create_dummy_frame().unwrap();
    assert_eq!(arena.frame_owner_of(member).unwrap(), None);
    arena.add_frame(model, member).unwrap();
    assert_eq!(arena.frame_owner_of(member).unwrap(), Some(model.into()));
    assert!(arena
        .frame_owner_of(crate::frame_transform::FrameKey(u32::MAX))
        .is_err());
    let temp = arena.create_dummy_frame().unwrap();
    arena.release(temp).unwrap();
    assert_eq!(arena.last_destroyed_frame(), Some(temp));
    arena.release(member).unwrap();
    arena.release(model.root()).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn materializes_joint_hierarchy_without_inventing_binding_or_cache_values() {
    let mut first = frame(10, None, [10., 0., 0.]);
    first.scale = [2.; 3];
    let mut bone_matrix = SMatrix::identity().elements;
    bone_matrix[2] = f32::from_bits(0x7fc01234);
    bone_matrix[12] = -0.;
    first.joint = Some(lhr_assets::JointRecord {
        bone_matrix,
        index: u32::MAX,
    });
    let mut second = frame(10, Some(0), [1., 2., 3.]);
    second.joint = first.joint.clone();
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![first, second, frame(1, Some(1), [1., 0., 0.])],
    });
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    assert!(loaded.is_complete());
    let keys = loaded.source_frame_keys().to_vec();
    let matrices = loaded.world_matrices().unwrap();
    assert_eq!(&matrices[1].elements[12..15], &[12., 4., 6.]);
    assert_eq!(&matrices[2].elements[12..15], &[14., 4., 6.]);
    for &key in &keys[..2] {
        let joint = loaded.arena.joint_state(key).unwrap();
        assert_eq!(joint.bone_matrix.elements[2].to_bits(), 0x7fc01234);
        assert_eq!(joint.bone_matrix.elements[12].to_bits(), 0x80000000);
        assert_eq!(joint.matrix_184.elements[0].to_bits(), 0x3c23d70a);
        assert_eq!(joint.index, u32::MAX);
        assert_eq!(joint.flags, 1);
        assert_eq!(joint.joint_matrix, None);
        assert_eq!(joint.singlemesh, None);
        assert_eq!(loaded.arena.frame(key).unwrap().references, 1);
        assert_eq!(
            loaded.arena.frame(key).unwrap().owner,
            Some(loaded.root.into())
        );
    }
}

#[test]
fn materializes_light_raw_load_image_without_running_setters() {
    let mut source_light = frame(2, Some(0), [4., 5., 6.]);
    source_light.light = Some(lhr_assets::LightRecord {
        mode: 0x87654321,
        light_type: 1,
        power: -0.,
        diffuse: [0.25, 0.5, f32::from_bits(0x7fc01234)],
        range: [12., 45.],
        cone: [0.2, 0.8],
    });
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(6, None, [1., 2., 3.]), source_light],
    });
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    let keys = loaded.source_frame_keys().to_vec();
    let key = keys[1];
    assert_eq!(loaded.arena.links(key).unwrap().parent, Some(keys[0]));
    assert_eq!(loaded.arena.frame(key).unwrap().source_index, Some(1));
    assert_eq!(loaded.arena.frame(key).unwrap().properties, [0xff, 0, 0x80]);
    let light = loaded.arena.light(key).unwrap();
    assert_eq!(light.mode, 0x87654321);
    assert_eq!(light.light_type, 1);
    assert_eq!(light.intensity.to_bits(), 0x80000000);
    assert_eq!(light.color[2].to_bits(), 0x7fc01234);
    assert_eq!(light.range, [12., 45.]);
    assert_eq!(light.cone, [0.2, 0.8]);
    // Native LoadImage leaves the constructor's derived caches intact.
    assert_eq!(light.scaled_color, [1.; 3]);
    // Ownership transfer links the model and performs the normal Update.
    assert_eq!((light.near_scaled, light.far_scaled), (12., 45.));
    assert_eq!(loaded.arena.light_random_state().state(), 2745024);
    loaded.close().unwrap();
    assert!(loaded.arena.light(key).is_err());
}
#[test]
fn missing_light_record_does_not_materialize_an_invented_light() {
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(2, None, [0.; 3])],
    });
    let failure = MaterializedModel::from_parsed(source).unwrap_err();
    assert!(matches!(failure.error, ModelError::MissingLightRecord(0)));
}
#[test]
fn missing_joint_payload_preserves_prefix_and_never_claims_complete() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [0.; 3]), frame(10, Some(0), [0.; 3])],
    });
    let failure = MaterializedModel::from_parsed(source).unwrap_err();
    assert_eq!(failure.error, ModelError::MissingJointRecord(1));
    assert!(!failure.partial.is_complete());
    assert_eq!(failure.partial.source_frame_keys().len(), 1);
    let key = failure.partial.source_frame_keys()[0];
    assert_eq!(
        failure.partial.arena.frame(key).unwrap().owner,
        Some(failure.partial.root.into())
    );
    assert_eq!(failure.partial.arena.frame(key).unwrap().references, 1);
}

fn two_lod_skinned_source(bad_second_partition: bool) -> Arc<Model> {
    let mut source = (*skinned_source()).clone();
    let visual = &mut source.frames[0];
    let mut second = visual.lods[0].clone();
    second.vertices[0].position = [2., 4., 6.];
    second.vertices.push(lhr_assets::Vertex {
        position: [12., 13., 14.],
        normal: [0., 0., 1.],
        uv: [0., 0.],
    });
    visual.lods.push(second);
    let mut definition = visual.skin.as_ref().unwrap().lods[0]
        .definition
        .as_ref()
        .unwrap()
        .clone();
    definition.root_vertex_count = if bad_second_partition { 0 } else { 2 };
    visual
        .skin
        .as_mut()
        .unwrap()
        .lods
        .push(lhr_assets::SkinLodRecord {
            definition: Some(definition),
        });
    Arc::new(source)
}

#[test]
fn selected_singlemesh_lod_uses_its_own_definition_and_joint_invalidation() {
    let directory = std::env::temp_dir().join(format!(
        "lhr-selected-skin-lod-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    arena
        .load_parsed_into_model(model, two_lod_skinned_source(false))
        .unwrap();
    arena
        .load_plain_visual_resources(model, &installation)
        .unwrap();
    let visual = arena.model(model).unwrap().frames[0];
    let joint = arena.model(model).unwrap().frames[1];
    arena
        .prepare_owned_selected_singlemesh_lod(visual, 1)
        .unwrap();
    assert_eq!(
        arena
            .owned_singlemesh_selected_vertices(visual, 0)
            .unwrap()
            .len(),
        2
    );
    let before = arena.owned_singlemesh_selected_vertices(visual, 1).unwrap();
    assert_eq!(before.len(), 3);
    let before = before[0].position;
    assert_eq!(
        arena
            .owned_singlemesh_selected_vertices(visual, 0)
            .unwrap()
            .len(),
        2
    );
    arena.graph.assign_position(joint, [9., 0., 0.]).unwrap();
    arena.update_frame(model.root()).unwrap();
    arena
        .prepare_owned_selected_singlemesh_lod(visual, 1)
        .unwrap();
    let after = arena.owned_singlemesh_selected_vertices(visual, 1).unwrap();
    assert_eq!(after.len(), 3);
    assert_ne!(before, after[0].position);
    assert_eq!(
        arena
            .owned_singlemesh_selected_vertices(visual, 0)
            .unwrap()
            .len(),
        2
    );
    arena.close(model).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn selected_singlemesh_lod_error_keeps_owned_prefix_and_terminal_retry() {
    let directory = std::env::temp_dir().join(format!(
        "lhr-selected-skin-error-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    arena
        .load_parsed_into_model(model, two_lod_skinned_source(true))
        .unwrap();
    arena
        .load_plain_visual_resources(model, &installation)
        .unwrap();
    let visual = arena.model(model).unwrap().frames[0];
    let expected = ModelError::SkinPose(SkinPoseError::Deformation(
        crate::singlemesh_deformation::DeformationUnavailable::VertexCount,
    ));
    assert_eq!(
        arena.prepare_owned_selected_singlemesh_lod(visual, 1),
        Err(expected.clone())
    );
    assert!(arena.frame_object_resources(visual).unwrap().is_some());
    assert_eq!(
        arena.prepare_owned_selected_singlemesh_lod(visual, 1),
        Err(expected.clone())
    );
    assert_eq!(
        arena.owned_singlemesh_selected_vertices(visual, 0),
        Err(expected)
    );
    arena.close(model).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

pub(crate) fn skinned_source() -> Arc<Model> {
    let mut mesh = frame(1, None, [0.; 3]);
    mesh.visual = Some(2);
    mesh.render_flags = 0;
    mesh.lods.push(lhr_assets::Lod {
        distance: 0.,
        uv_only: None,
        vertices: vec![
            lhr_assets::Vertex {
                position: [1., 2., 3.],
                normal: [0., 1., 0.],
                uv: [0.25, 0.75],
            },
            lhr_assets::Vertex {
                position: [9.; 3],
                normal: [-0., 0., 1.],
                uv: [1.; 2],
            },
        ],
        groups: vec![],
    });
    let bone = lhr_assets::SkinBoneRecord {
        matrix: SMatrix::identity().elements,
        rigid_vertex_count: 0,
        weighted_vertex_count: 1,
        blend_joint_index: 2,
        bounds: [-1., -1., -1., 1., 1., 1.],
        weights: vec![0.25],
    };
    let mut unused = bone.clone();
    unused.weighted_vertex_count = 0;
    unused.weights.clear();
    mesh.skin = Some(lhr_assets::SkinRecord {
        lods: vec![lhr_assets::SkinLodRecord {
            definition: Some(lhr_assets::SkinLodDefinition {
                root_vertex_count: 1,
                bounds: [-1., -1., -1., 1., 1., 1.],
                bones: vec![bone, unused],
            }),
        }],
    });
    let mut a = frame(10, Some(0), [4., 0., 0.]);
    a.joint = Some(lhr_assets::JointRecord {
        bone_matrix: SMatrix::identity().elements,
        index: 0,
    });
    let mut b = frame(10, Some(0), [0., 8., 0.]);
    b.joint = Some(lhr_assets::JointRecord {
        bone_matrix: SMatrix::identity().elements,
        index: 1,
    });
    Arc::new(Model {
        materials: vec![],
        frames: vec![mesh, a, b],
    })
}

fn synthetic_joint_animation() -> Arc<lhr_assets::animation::AnimationSet> {
    let mut payload = vec![1, 0, 10, 0];
    payload.extend(12u32.to_le_bytes());
    payload.extend(17u32.to_le_bytes());
    payload.extend(b"bone\0");
    payload.extend(6u16.to_le_bytes());
    payload.extend(0u16.to_le_bytes());
    for values in [
        vec![1., 0., 0., 0., 1., 0.001, 0., 0.],
        vec![4., 0., 0., 8., 2., 0.],
    ] {
        payload.extend(2u16.to_le_bytes());
        payload.extend(0u16.to_le_bytes());
        payload.extend(10u16.to_le_bytes());
        payload.extend(0u16.to_le_bytes());
        for value in values {
            payload.extend(f32::to_le_bytes(value));
        }
    }
    let mut bytes = b"5DS\0".to_vec();
    bytes.extend(20u16.to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend((payload.len() as u32).to_le_bytes());
    bytes.extend(payload);
    Arc::new(lhr_assets::animation::parse_5ds(&bytes).unwrap())
}

#[test]
fn successful_owned_animation_tick_preserves_prior_terminal_skin_error() {
    use crate::animation_controller::LiveAnimationResource;
    use crate::model_animation_runtime::{
        ModelAnimationDestination, ModelControllerAllocation, ModelControllerAllocationFailure,
        ModelControllerFactory,
    };
    struct Factory;
    impl ModelControllerFactory for Factory {
        type Error = std::convert::Infallible;
        fn allocate(
            &mut self,
            owner: ModelAnimationDestination,
        ) -> Result<Option<ModelControllerAllocation>, Self::Error> {
            Ok(Some(ModelControllerAllocation::new(owner, false)))
        }
        fn allocation_failed(
            &mut self,
            _: ModelControllerAllocationFailure,
        ) -> Result<(), Self::Error> {
            unreachable!("allocated fixture")
        }
    }
    let directory = std::env::temp_dir().join(format!(
        "lhr-owned-tick-prior-error-{}-{}",
        std::process::id(),
        crate::frame_lookup::incarnation()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let mut source = skinned_source();
    let joint = &mut Arc::make_mut(&mut source).frames[1];
    joint.name = "bone".into();
    joint.name_bytes = b"bone".to_vec();
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let content = arena.load_parsed_into_model(model, source).unwrap();
    arena
        .load_plain_visual_resources(model, &installation)
        .unwrap();
    let mi = arena.model_index(model).unwrap();
    let prior = SkinPoseError::Source("prior interrupted lazy pose");
    arena.models[mi].skin_pose_error = Some(prior.clone());
    let resource = LiveAnimationResource::new(synthetic_joint_animation(), 2).unwrap();
    arena
        .set_original_model_animation(model, Some(&resource), 0, 1., 0, &mut Factory)
        .unwrap();
    assert!(arena.tick_original_model_animation(model, 0).unwrap());
    assert!(arena.tick_original_model_animation(model, 40).unwrap());
    assert_eq!(arena.models[mi].skin_pose_error, Some(prior.clone()));
    assert_eq!(
        arena.owned_singlemesh_lod0_vertices(content.frames()[0], 0),
        Err(ModelError::SkinPose(prior))
    );
    arena.publish_runtime_buffers().unwrap();
    arena.close(model).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn skeletal_sample_updates_owned_joint_and_invalidates_old_skin_pose() {
    let mut source = skinned_source();
    let joint = &mut Arc::make_mut(&mut source).frames[1];
    joint.name = "bone".into();
    joint.name_bytes = b"bone".to_vec();
    let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
    loaded.prepare_skin_pose().unwrap();
    let old_position = loaded.skin_pose().unwrap().vertices(0).unwrap()[0].position;
    let animation = crate::skeletal_animation::SkeletalAnimation::new(
        &source,
        synthetic_joint_animation(),
        loaded.source_frame_keys(),
    )
    .unwrap();
    let sampled = animation.sample(200).unwrap();
    loaded.evaluate_skeletal_animation(&animation, 200).unwrap();
    assert!(loaded.skin_pose().is_none());
    let joint = loaded.arena.state(loaded.source_frame_keys()[1]).unwrap();
    assert_eq!(joint.local.elements[12..15], sampled[0].position.unwrap());
    assert_eq!(
        joint.rotation.wxyz.map(f32::to_bits),
        sampled[0].rotation.unwrap().wxyz.map(f32::to_bits)
    );
    loaded.prepare_skin_pose().unwrap();
    assert_ne!(
        loaded.skin_pose().unwrap().vertices(0).unwrap()[0].position,
        old_position
    );
    let before = *loaded.arena.state(loaded.source_frame_keys()[1]).unwrap();
    assert!(loaded.evaluate_skeletal_animation(&animation, 401).is_err());
    assert_eq!(
        *loaded.arena.state(loaded.source_frame_keys()[1]).unwrap(),
        before
    );
    assert!(loaded.skin_pose().is_some());
    let other_source = Arc::new(source.as_ref().clone());
    let other = crate::skeletal_animation::SkeletalAnimation::new(
        &other_source,
        synthetic_joint_animation(),
        loaded.source_frame_keys(),
    )
    .unwrap();
    assert_eq!(
        loaded.evaluate_skeletal_animation(&other, 200),
        Err(ModelError::AnimationIdentity)
    );
}

#[test]
fn parsed_target_references_keep_membership_and_reject_missing_payload() {
    let mut target = frame(7, None, [1., 0., 0.]);
    target.target = Some(lhr_assets::TargetRecord {
        flags: 0,
        frame_indices: vec![0, 1, 1],
    });
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(6, None, [0.; 3]), target],
    });
    let loaded = MaterializedModel::from_parsed(source).unwrap();
    let keys = loaded.source_frame_keys();
    assert_eq!(
        loaded.arena.graph.target_state(keys[1]).unwrap().frames(),
        &[keys[0], keys[0]]
    );
    assert_ne!(loaded.arena.state(keys[0]).unwrap().flags & 0x4000, 0);
    let missing = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(7, None, [0.; 3])],
    });
    assert_eq!(
        MaterializedModel::from_parsed(missing).unwrap_err().error,
        ModelError::MissingTargetRecord(0)
    );
}

#[test]
fn skin_pose_binds_original_indices_blends_and_preserves_source_and_suffix() {
    let source = skinned_source();
    let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
    assert!(loaded.skin_pose().is_none());
    loaded.prepare_skin_pose().unwrap();
    let pose = loaded.skin_pose().unwrap().vertices(0).unwrap();
    assert_eq!(pose[0].position, [2., 8., 3.]);
    assert_eq!(pose[0].normal, [0., 1., 0.]);
    assert_eq!(pose[1].position, [9.; 3]);
    assert_eq!(pose[1].normal[0].to_bits(), (-0.0_f32).to_bits());
    assert_eq!(source.frames[0].lods[0].vertices[0].position, [1., 2., 3.]);
    assert_eq!(source.frames[0].lods[0].vertices[0].uv, [0.25, 0.75]);
    let target = loaded.source_frame_keys()[0];
    let bounds = loaded.arena.singlemesh_bound_volume(target).unwrap();
    assert_eq!(bounds.bbox.min, [-1.; 3]);
    assert_eq!(bounds.bbox.max, [5., 9., 1.]);
    assert_eq!(bounds.center, [2., 4., 0.]);
    assert_eq!(bounds.radius.to_bits(), 35_f32.sqrt().to_bits());
    assert_eq!(
        loaded
            .arena
            .joint_state(loaded.source_frame_keys()[1])
            .unwrap()
            .singlemesh,
        Some(target)
    );
    assert!(loaded.skin_pose().unwrap().vertices(1).is_none());
    loaded.prepare_skin_pose().unwrap();
    assert_eq!(
        loaded.skin_pose().unwrap().vertices(0).unwrap()[0].position,
        [2., 8., 3.]
    );
    assert_eq!(
        loaded.arena.singlemesh_bound_volume(target).unwrap(),
        bounds
    );
}

#[test]
fn skin_pose_never_publishes_missing_joint_or_malformed_partition_fallback() {
    let mut source = skinned_source();
    Arc::make_mut(&mut source).frames[2]
        .joint
        .as_mut()
        .unwrap()
        .index = 2;
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    assert!(loaded.prepare_skin_pose().is_err());
    assert!(loaded.skin_pose().is_none());
    let mut source = skinned_source();
    Arc::make_mut(&mut source).frames[0]
        .skin
        .as_mut()
        .unwrap()
        .lods[0]
        .definition
        .as_mut()
        .unwrap()
        .root_vertex_count = 0;
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    assert!(loaded.prepare_skin_pose().is_err());
    assert!(loaded.skin_pose().is_none());
}
#[test]
fn unsupported_frame_preserves_loaded_prefix_ownership() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [0.; 3]), frame(0xfe, None, [0.; 3])],
    });
    let failure = MaterializedModel::from_parsed(source).unwrap_err();
    assert_eq!(
        failure.error,
        ModelError::UnsupportedFrame {
            index: 1,
            kind: 0xfe,
            visual: None
        }
    );
    let partial = failure.partial;
    assert!(!partial.is_complete());
    assert_eq!(partial.source_frame_keys().len(), 1);
    let key = partial.source_frame_keys()[0];
    assert_eq!(
        partial.arena.frame(key).unwrap().owner,
        Some(partial.root.into())
    );
    assert_eq!(partial.arena.frame(key).unwrap().references, 1);
    assert_eq!(
        partial.arena.graph.links(key).unwrap().parent,
        Some(partial.root())
    );
    assert_eq!(partial.arena.state(partial.root()).unwrap().update_count, 0);
}
#[test]
fn transfers_last_owner_then_destroys_supported_unreferenced_frame() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [0.; 3]), frame(1, None, [0.; 3])],
    });
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    let key = loaded.source_frame_keys()[0];
    let next = loaded.arena.create_model().unwrap();
    loaded.arena.add_frame(next, key).unwrap();
    assert_eq!(
        loaded.arena.model(loaded.root).unwrap().frames,
        [loaded.source_frame_keys()[1]]
    );
    assert_eq!(loaded.arena.frame(key).unwrap().owner, Some(next.into()));
    assert_eq!(loaded.arena.frame(key).unwrap().references, 1);
    loaded.arena.close(next).unwrap();
    assert!(matches!(loaded.arena.frame(key), Err(ModelError::UnknownFrame(dead)) if dead == key));
    assert!(matches!(loaded.arena.state(key), Err(ModelError::UnknownFrame(dead)) if dead == key));
}
#[test]
fn persistent_root_reopens_with_new_keys_and_preserves_external_source_backing() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [3., 0., 0.])],
    });
    let old_source = Arc::downgrade(&source);
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    let root = loaded.root();
    let old_identity = Arc::clone(loaded.identity());
    let old = loaded.source_frame_keys()[0];
    loaded.arena.retain(old).unwrap();
    loaded.close().unwrap();
    assert!(!loaded.is_complete());
    assert!(!Arc::ptr_eq(&old_identity, loaded.identity()));
    assert_eq!(loaded.arena.frame(old).unwrap().references, 1);
    assert_eq!(loaded.arena.frame(old).unwrap().owner, None);
    assert_eq!(loaded.arena.links(old).unwrap().parent, Some(root));
    let replacement = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [7., 0., 0.])],
    });
    loaded.reopen_from_parsed(replacement).unwrap();
    assert!(loaded.is_complete());
    assert_eq!(loaded.root(), root);
    assert!(loaded.source_frame_keys()[0].0 > old.0);
    assert_eq!(loaded.arena.links(root).unwrap().child_count, 2);
    assert!(old_source.upgrade().is_some());
    loaded.arena.release(old).unwrap();
    assert!(old_source.upgrade().is_none());
    assert!(matches!(
        loaded.arena.retain(old),
        Err(ModelError::UnknownFrame(_))
    ));
    loaded.close().unwrap();
    loaded.close().unwrap();
    assert_eq!(loaded.arena.links(root).unwrap().child_count, 0);
}

#[test]
fn failed_close_retains_prefix_and_can_resume_without_double_release() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [0.; 3]), frame(1, None, [0.; 3])],
    });
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    let keys = loaded.source_frame_keys().to_vec();
    assert_eq!(
        loaded.close(),
        Err(ModelError::Frame(FrameError::UnsupportedDestruction(
            keys[1]
        )))
    );
    assert!(!loaded.is_complete());
    assert!(matches!(
        loaded.arena.frame(keys[0]),
        Err(ModelError::UnknownFrame(_))
    ));
    assert_eq!(loaded.arena.frame(keys[1]).unwrap().references, 1);
    assert_eq!(
        loaded.arena.frame(keys[1]).unwrap().owner,
        Some(loaded.root.into())
    );
    assert_eq!(
        loaded.close(),
        Err(ModelError::Frame(FrameError::UnsupportedDestruction(
            keys[1]
        )))
    );
    let other = loaded.arena.create_model().unwrap();
    assert_eq!(
        loaded.arena.add_frame(other, keys[1]),
        Err(ModelError::CloseIncomplete(loaded.root))
    );
    loaded.arena.retain(keys[1]).unwrap();
    loaded.close().unwrap();
    assert_eq!(loaded.arena.frame(keys[1]).unwrap().references, 1);
    assert_eq!(loaded.arena.frame(keys[1]).unwrap().owner, None);
    assert!(loaded.source_frame_keys().is_empty());
}
#[test]
fn interrupted_visual_load_closes_only_its_entered_empty_constructor() {
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(1, None, [0.; 3])],
    });
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    let visual = loaded.source_frame_keys()[0];
    assert_eq!(
        loaded.close(),
        Err(ModelError::Frame(FrameError::UnsupportedDestruction(
            visual
        )))
    );
    let fi = loaded.arena.frame_index(visual).unwrap();
    loaded.arena.frames[fi].visual_admission_attempted = true;
    assert!(loaded.arena.frames[fi].object_resources.is_none());
    loaded.close().unwrap();
    assert!(loaded.arena.frame(visual).is_err());
}
#[test]
fn post_constructor_visual_failure_keeps_real_object_until_ordered_close() {
    let directory = std::env::temp_dir().join(format!(
        "lhr-visual-post-constructor-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let installation = lhr_assets::Installation::open(&directory).unwrap();
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(1, None, [0.; 3])],
    });
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let visual = arena
        .load_parsed_into_model(model, source)
        .unwrap()
        .frames()[0];
    arena.loaded_visual_resources =
        Some(crate::loaded_visual_resources::LoadedVisualResources::new().unwrap());
    arena
        .loaded_visual_resources
        .as_mut()
        .unwrap()
        .inject_failure_after_object_constructor();
    assert!(matches!(
        arena.load_plain_visual_resources(model, &installation),
        Err(ModelError::LoadedVisual(
            crate::loaded_visual_resources::LoadedVisualError::Backend(
                "injected post-constructor visual failure"
            )
        ))
    ));
    let partial = arena.frame_object_resources(visual).unwrap().unwrap();
    assert!(arena
        .loaded_visual_resources()
        .unwrap()
        .object_mesh(partial)
        .is_ok());
    assert!(matches!(
        arena.load_plain_visual_resources(model, &installation),
        Err(ModelError::LoadedVisual(
            crate::loaded_visual_resources::LoadedVisualError::IncompleteAdmission
        ))
    ));
    arena.close(model).unwrap();
    assert!(arena.frame(visual).is_err());
    assert!(arena
        .loaded_visual_resources()
        .unwrap()
        .object_mesh(partial)
        .is_err());
    drop(installation);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn low_level_close_invalidates_content_epoch_and_failed_target_intake_is_owned() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(6, None, [0.; 3])],
    });
    let mut loaded = MaterializedModel::from_parsed(source).unwrap();
    let epoch = loaded.lifecycle_epoch().unwrap();
    loaded.arena.close(loaded.root).unwrap();
    assert!(!loaded.is_complete());
    assert!(loaded.lifecycle_epoch().unwrap() > epoch);
    let mut target = frame(7, None, [0.; 3]);
    target.target = Some(lhr_assets::TargetRecord {
        flags: 0,
        frame_indices: vec![2],
    });
    let failure = MaterializedModel::from_parsed(Arc::new(Model {
        materials: Vec::new(),
        frames: vec![target],
    }))
    .unwrap_err();
    let mut partial = *failure.partial;
    let key = partial.source_frame_keys()[0];
    assert_eq!(
        partial.arena.frame(key).unwrap().owner,
        Some(partial.root.into())
    );
    // Constructor registration remains empty after failed reference intake.
    // Its successfully constructed record is owned and can be closed.
    partial.close().unwrap();
    assert!(partial.source_frame_keys().is_empty());
    assert!(matches!(
        partial.arena.frame(key),
        Err(ModelError::UnknownFrame(_))
    ));
}

#[test]
fn destroyed_parent_detaches_surviving_child_without_releasing_or_invalidating_cache() {
    let mut loaded = MaterializedModel::from_parsed(Arc::new(Model {
        materials: Vec::new(),
        frames: vec![
            frame(6, None, [10., 0., 0.]),
            frame(6, Some(0), [2., 0., 0.]),
        ],
    }))
    .unwrap();
    let keys = loaded.source_frame_keys().to_vec();
    assert_eq!(
        loaded.arena.world_matrix(keys[1]).unwrap().elements[12],
        12.
    );
    loaded.arena.retain(keys[1]).unwrap();
    loaded.close().unwrap();
    assert_eq!(loaded.arena.links(keys[1]).unwrap().parent, None);
    assert_eq!(loaded.arena.frame(keys[1]).unwrap().references, 1);
    assert_eq!(
        loaded.arena.world_matrix(keys[1]).unwrap().elements[12],
        12.
    );
    loaded.arena.release(keys[1]).unwrap();
    assert!(matches!(
        loaded.arena.frame(keys[1]),
        Err(ModelError::UnknownFrame(_))
    ));
}

#[test]
fn retired_later_frame_invalidates_skin_and_rejects_legacy_sampling_before_writes() {
    let mut source = skinned_source();
    let joint = &mut Arc::make_mut(&mut source).frames[1];
    joint.name_bytes = b"bone".to_vec();
    let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
    loaded.prepare_skin_pose().unwrap();
    let keys = loaded.source_frame_keys().to_vec();
    let animation = crate::skeletal_animation::SkeletalAnimation::new(
        &source,
        synthetic_joint_animation(),
        &keys,
    )
    .unwrap();
    let before = *loaded.arena.state(keys[1]).unwrap();
    loaded.arena.release(keys[2]).unwrap();
    assert!(!loaded.is_complete());
    assert!(loaded.skin_pose().is_none());
    assert_eq!(
        loaded.evaluate_skeletal_animation(&animation, 200),
        Err(ModelError::AnimationIdentity)
    );
    assert_eq!(*loaded.arena.state(keys[1]).unwrap(), before);
    assert_eq!(loaded.world_matrices(), Err(ModelError::IncompleteModel));
}

#[test]
fn nested_unavailable_close_locks_even_an_empty_completed_prefix() {
    let mut arena = ModelArena::default();
    let outer = arena.create_model().unwrap();
    let inner = arena.create_model().unwrap();
    let other = arena.create_model().unwrap();
    let mesh = arena
        .insert(I3dFrameState::mesh(), None, Vec::new(), Vec::new(), None)
        .unwrap();
    arena.add_frame(inner, mesh).unwrap();
    arena.release(mesh).unwrap();
    arena.add_frame(outer, inner.root()).unwrap();
    arena.release(inner.root()).unwrap();
    assert_eq!(
        arena.close(outer),
        Err(ModelError::Frame(FrameError::UnsupportedDestruction(mesh)))
    );
    assert_eq!(arena.frame(inner.root()).unwrap().owner, Some(outer.into()));
    assert_eq!(
        arena.add_frame(other, inner.root()),
        Err(ModelError::CloseIncomplete(outer))
    );
    assert_eq!(
        arena.delete_frame(outer, inner.root()),
        Err(ModelError::CloseIncomplete(outer))
    );
    arena.retain(mesh).unwrap();
    arena.close(outer).unwrap();
    assert!(matches!(
        arena.frame(inner.root()),
        Err(ModelError::UnknownFrame(_))
    ));
    assert_eq!(arena.frame(mesh).unwrap().references, 1);
    assert_eq!(arena.frame(mesh).unwrap().owner, None);
}

#[test]
fn deep_model_ownership_is_guarded_and_failed_close_can_resume() {
    let mut arena = ModelArena::default();
    let root = arena.create_model().unwrap();
    let mut last = root;
    for _ in 0..80 {
        let child = arena.create_model().unwrap();
        arena.add_frame(last, child.root()).unwrap();
        arena.release(child.root()).unwrap();
        last = child;
    }
    let blocked = match arena.close(root) {
        Err(ModelError::NestedDestructionUnavailable(key)) => key,
        other => panic!("unexpected nested close result: {other:?}"),
    };
    arena.retain(blocked).unwrap();
    arena.close(root).unwrap();
    assert!(arena.frame(blocked).is_ok());
    arena.release(blocked).unwrap();
    assert!(matches!(
        arena.frame(last.root()),
        Err(ModelError::UnknownFrame(_))
    ));
}

#[test]
fn reference_growth_stays_within_the_native_signed_positive_domain() {
    let mut arena = ModelArena::default();
    let root = arena.create_model().unwrap();
    let index = arena.frame_index(root.root()).unwrap();
    arena.frames[index].references = i32::MAX as u32;
    assert_eq!(
        arena.retain(root.root()),
        Err(ModelError::ReferenceOverflow(root.root()))
    );
    assert_eq!(
        arena.frame(root.root()).unwrap().references,
        i32::MAX as u32
    );
    arena.release(root.root()).unwrap();
    assert_eq!(
        arena.frame(root.root()).unwrap().references,
        i32::MAX as u32 - 1
    );
}

#[test]
fn validates_parent_without_returning_empty_success() {
    let source = Arc::new(Model {
        materials: Vec::new(),
        frames: vec![frame(1, Some(1), [0.; 3])],
    });
    let failure = MaterializedModel::from_parsed(source).unwrap_err();
    assert_eq!(
        failure.error,
        ModelError::InvalidParent {
            index: 0,
            parent: 1
        }
    );
    assert!(failure.partial.source_frame_keys().is_empty());
    assert!(!failure.partial.is_complete());
}

#[test]
fn lookup_borrows_owned_link_order_and_rejects_deleted_or_foreign_frames() {
    use crate::frame_lookup::{
        self, FrameLookupBackend, FrameLookupError, ModelFrameLookup, SCRIPT_FIND_FLAGS,
    };
    let source = Arc::new(Model {
        materials: vec![],
        frames: vec![frame(6, None, [0.; 3]), frame(6, None, [0.; 3])],
    });
    let mut loaded = MaterializedModel::from_parsed(source.clone()).unwrap();
    let keys = loaded.source_frame_keys().to_vec();
    let root = loaded.root();
    let (root_ref, child_ref) = {
        let lookup = ModelFrameLookup::borrow(loaded.arena(), true);
        let root_ref = lookup.reference(root).unwrap();
        let first = lookup.reference(keys[0]).unwrap();
        let last = lookup.reference(keys[1]).unwrap();
        // LinkTo prepends: actual child order differs from source file order.
        assert_eq!(lookup.frame(root_ref).unwrap().child, Some(last));
        assert_eq!(
            frame_lookup::get_child_frame(&lookup, root_ref, b"FIXTURE", SCRIPT_FIND_FLAGS, 3),
            Ok(Some(last))
        );
        assert_eq!(
            frame_lookup::get_child_frame(&lookup, first, b"fixture", SCRIPT_FIND_FLAGS, 1),
            Ok(Some(first))
        );
        assert_eq!(
            frame_lookup::get_child_frame(&lookup, root_ref, b"", SCRIPT_FIND_FLAGS, 3),
            Err(FrameLookupError::UnsupportedName)
        );
        assert_eq!(loaded.arena().frame(keys[1]).unwrap().references, 1);
        (root_ref, last)
    };
    let other = MaterializedModel::from_parsed(source).unwrap();
    let foreign = ModelFrameLookup::borrow(other.arena(), true);
    assert_eq!(
        foreign.frame(child_ref).unwrap_err(),
        FrameLookupError::StaleFrame(child_ref)
    );
    loaded.close().unwrap();
    let lookup = ModelFrameLookup::borrow(loaded.arena(), true);
    assert_eq!(
        lookup.frame(child_ref).unwrap_err(),
        FrameLookupError::StaleFrame(child_ref)
    );
    assert_eq!(
        frame_lookup::get_child_frame(&lookup, root_ref, b"fixture", SCRIPT_FIND_FLAGS, 3),
        Ok(None)
    );
    assert_eq!(
        lookup.reference(keys[1]),
        Err(FrameLookupError::StaleFrame(child_ref))
    );
    assert_eq!(loaded.arena().frame(root).unwrap().references, 1);
}

#[test]
fn actor_child_search_reads_local_original_name_and_preserves_script_full_name_search() {
    use crate::actor_frames::{ModelActorFrames, ACTOR_FIND_FLAGS};
    use crate::frame_lookup::{get_child_frame, ModelFrameLookup, SCRIPT_FIND_FLAGS};
    let mut target = frame(7, None, [0.; 3]);
    target.name_bytes = b"targetE".to_vec();
    target.target = Some(lhr_assets::TargetRecord {
        flags: 0,
        frame_indices: vec![],
    });
    let mut loaded = MaterializedModel::from_parsed(Arc::new(Model {
        materials: vec![],
        frames: vec![target],
    }))
    .unwrap();
    let key = loaded.source_frame_keys()[0];
    // Import the two distinct native fields as a test state. This does not
    // implement SetModelName's allocation or registration side effects.
    let index = loaded.arena.frame_index(key).unwrap();
    loaded.arena.frames[index].name_bytes = b"prefix.targetE".to_vec();
    let lookup = ModelFrameLookup::borrow(loaded.arena(), true);
    let root = lookup.reference(loaded.root()).unwrap();
    let target = lookup.reference(key).unwrap();
    assert_eq!(
        get_child_frame(&lookup, root, b"prefix.targetE", SCRIPT_FIND_FLAGS, 2),
        Ok(Some(target))
    );
    assert_eq!(
        get_child_frame(&lookup, root, b"targetE", SCRIPT_FIND_FLAGS, 2),
        Ok(None)
    );
    let backend = ModelActorFrames::borrow(loaded.arena_mut(), true);
    assert_eq!(
        backend.find_child_frame(root, b"targetE", ACTOR_FIND_FLAGS, 1),
        Ok(Some(target))
    );
    assert_eq!(
        backend.find_child_frame(root, b"prefix.targetE", ACTOR_FIND_FLAGS, 1),
        Ok(None)
    );
}

#[test]
fn original_name_null_state_follows_constructor_and_zero_length_load_image() {
    let mut empty = frame(6, None, [0.; 3]);
    empty.name_bytes.clear();
    let loaded = MaterializedModel::from_parsed(Arc::new(Model {
        materials: vec![],
        frames: vec![empty, frame(6, None, [0.; 3])],
    }))
    .unwrap();
    assert_eq!(
        loaded
            .arena()
            .frame(loaded.root())
            .unwrap()
            .original_name_bytes,
        None
    );
    let keys = loaded.source_frame_keys();
    assert_eq!(
        loaded.arena().frame(keys[0]).unwrap().original_name_bytes,
        None
    );
    assert_eq!(
        loaded
            .arena()
            .frame(keys[1])
            .unwrap()
            .original_name_bytes
            .as_deref(),
        Some(b"fixture".as_slice())
    );
}
#[test]
fn scene_resource_stage_rejects_unbound_and_unimplemented_effects() {
    use crate::scene_ownership::{SceneCloseEffect, SceneOwnerError};
    let mut arena = ModelArena::default();
    let scene = arena.construct_scene_owner_prefix().unwrap();
    for effect in [
        SceneCloseEffect::FreeUnusedVertexBuffers,
        SceneCloseEffect::FreeUnusedIndexBuffers,
    ] {
        assert!(
            matches!(arena.apply_scene_loaded_resource_effect(scene, effect),
            Err(ModelError::Scene(SceneOwnerError::BackendUnavailable(actual))) if actual == effect)
        );
    }
    assert!(arena.loaded_visual_resources().is_none());
    arena.visual_resource_owner_mut().unwrap();
    let owner = arena.loaded_visual_resources().unwrap() as *const _;
    assert!(matches!(
        arena.apply_scene_loaded_resource_effect(scene, SceneCloseEffect::UnloadManagedTextures),
        Err(ModelError::Scene(SceneOwnerError::BackendUnavailable(
            SceneCloseEffect::UnloadManagedTextures
        )))
    ));
    arena
        .apply_scene_loaded_resource_effect(scene, SceneCloseEffect::FreeUnusedVertexBuffers)
        .unwrap();
    arena
        .apply_scene_loaded_resource_effect(scene, SceneCloseEffect::FreeUnusedIndexBuffers)
        .unwrap();
    assert_eq!(arena.loaded_visual_resources().unwrap() as *const _, owner);
    assert_eq!(
        arena.scene(scene).unwrap().close_phase(),
        crate::scene_ownership::ClosePhase::Idle
    );
}
fn bare_frame(arena: &mut ModelArena) -> FrameKey {
    arena
        .insert(I3dFrameState::model(), None, Vec::new(), Vec::new(), None)
        .unwrap()
}
#[test]
fn release_1aae0_refcount_transitions() {
    // RVA 0x1aae0: pre-decrement; >0 returns it; else destroy + 0.
    // Dummy kind: the refcount prefix is kind-independent and the dummy
    // destroy tail needs no model record (Model-kind frames destroy
    // through their owning LoadedModel instead).
    let mut arena = ModelArena::default();
    let key = arena
        .insert(I3dFrameState::dummy(), None, Vec::new(), Vec::new(), None)
        .unwrap();
    let index = arena.frame_index(key).unwrap();
    arena.frames[index].references = 2;
    // Destroy-tail slot hygiene: the registry entry dies with the frame.
    arena
        .set_frame_callback(
            key,
            Some(crate::frame_callback::FrameCallbackToken(5)),
            0x1e00,
        )
        .unwrap();
    assert!(arena.callbacks.has_slot(key));
    arena.release(key).unwrap();
    assert!(arena.frame(key).is_ok());
    assert_eq!(arena.frames[arena.frame_index(key).unwrap()].references, 1);
    assert!(arena.callbacks.has_slot(key));
    arena.release(key).unwrap();
    assert!(arena.frame(key).is_err());
    assert!(!arena.callbacks.has_slot(key));
    assert_eq!(arena.last_destroyed_frame, Some(key));
    // Dead stable keys never identify a later allocation.
    assert!(arena.release(key).is_err());
}
#[test]
fn detach_from_owner_removes_membership_only() {
    // RVA 0x1ab00: ownerless no-op; MODEL removal keeps hierarchy links.
    let mut arena = ModelArena::default();
    let lone = bare_frame(&mut arena);
    assert_eq!(arena.detach_from_owner(lone), Ok(()));
    let model = arena.create_model().unwrap();
    let member = bare_frame(&mut arena);
    // Native-faithful membership: retain + capacity growth + cycle check.
    arena.add_frame(model, member).unwrap();
    // Graph hierarchy links are untouched by owner-detach: link the
    // member under a real parent, then prove the links survive.
    let parent = bare_frame(&mut arena);
    arena.graph.add_child(parent, member).unwrap();
    assert_eq!(arena.detach_from_owner(member), Ok(()));
    assert!(arena.frames[arena.frame_index(member).unwrap()]
        .owner
        .is_none());
    assert_eq!(arena.graph.links(member).unwrap().parent, Some(parent));
    assert_eq!(arena.graph.links(parent).unwrap().child, Some(member));
    assert!(!arena.models[arena.model_index(model).unwrap()]
        .frames
        .contains(&member));
    // Double-detach is a clean no-op; unknown frames error.
    assert_eq!(arena.detach_from_owner(member), Ok(()));
    assert_eq!(
        arena.detach_from_owner(FrameKey(7777)),
        Err(ModelError::UnknownFrame(FrameKey(7777)))
    );
}
#[test]
fn duplicate_frame_copies_words_names_and_callback() {
    // RVA 0x1c5b0: masked flags + UPDATE, count+1, property, names, callback.
    let mut arena = ModelArena::default();
    // Name with a model prefix, built entirely through admitted setters:
    // insert admits orig "fixture" (Offset(0)), SetModelName derives
    // name "taxi.fixture" with pointer Offset(5).
    let src = arena
        .insert(
            I3dFrameState::model(),
            Some(0),
            b"fixture".to_vec(),
            Vec::new(),
            None,
        )
        .unwrap();
    arena.set_frame_model_name(src, b"taxi").unwrap();
    assert_eq!(
        arena.frames[arena.frame_index(src).unwrap()].name_bytes,
        b"taxi.fixture"
    );
    let dst = bare_frame(&mut arena);
    let before = arena.graph.state(dst).unwrap().update_count;
    arena.set_frame_property(src, Some(b"color=red")).unwrap();
    arena
        .set_frame_callback(
            src,
            Some(crate::frame_callback::FrameCallbackToken(11)),
            0x1e00,
        )
        .unwrap();
    arena.duplicate_frame(dst, src).unwrap();
    // Common words: local/scale/rotation verbatim, masked flags + UPDATE.
    assert_eq!(
        arena.graph.state(dst).unwrap().local,
        arena.graph.state(src).unwrap().local
    );
    assert_eq!(
        arena.graph.state(dst).unwrap().flags & 0x4000_0000,
        0x4000_0000
    );
    assert_eq!(
        arena.graph.state(dst).unwrap().update_count,
        before.wrapping_add(1)
    );
    // Property + callback + names copied.
    assert_eq!(
        arena.frames[arena.frame_index(dst).unwrap()].properties,
        b"color=red"
    );
    assert_eq!(
        arena.frame_callback(dst).unwrap(),
        Some(crate::frame_callback::FrameCallbackToken(11))
    );
    assert_eq!(
        arena.frames[arena.frame_index(dst).unwrap()].name_bytes,
        b"taxi.fixture"
    );
    assert_eq!(
        arena.frames[arena.frame_index(dst).unwrap()].original_name_bytes,
        Some(b"fixture".to_vec())
    );
    // Admitted-offset path: pointer mirrors the source word.
    assert_eq!(
        arena.frames[arena.frame_index(dst).unwrap()].name_pointer,
        crate::frame_fast_lookup::OriginalFrameName::Offset(5)
    );
    // copy_slot branches: pre-set dst token + token-less source evicts;
    // dst token + src token overwrites with the source token.
    let plain_src = bare_frame(&mut arena);
    let plain_dst = bare_frame(&mut arena);
    arena
        .set_frame_callback(
            plain_dst,
            Some(crate::frame_callback::FrameCallbackToken(99)),
            0x1e00,
        )
        .unwrap();
    arena.duplicate_frame(plain_dst, plain_src).unwrap();
    assert_eq!(arena.frame_callback(plain_dst).unwrap(), None);
    arena
        .set_frame_callback(
            plain_dst,
            Some(crate::frame_callback::FrameCallbackToken(98)),
            0x1e00,
        )
        .unwrap();
    arena.duplicate_frame(plain_dst, src).unwrap();
    assert_eq!(
        arena.frame_callback(plain_dst).unwrap(),
        Some(crate::frame_callback::FrameCallbackToken(11))
    );
    // Unknown source maps the 0x80000007 word; source untouched.
    assert_eq!(
        arena.duplicate_frame(dst, FrameKey(7777)),
        Err(ModelError::UnknownFrame(FrameKey(7777)))
    );
    // Empty-named source clears both names and skips registration.
    let empty_src = bare_frame(&mut arena);
    let empty_dst = bare_frame(&mut arena);
    arena.duplicate_frame(empty_dst, empty_src).unwrap();
    assert!(arena.frames[arena.frame_index(empty_dst).unwrap()]
        .name_bytes
        .is_empty());
    assert!(arena.frames[arena.frame_index(empty_dst).unwrap()]
        .original_name_bytes
        .is_none());
    // Empty names skip registration with Null admission fields.
    assert!(arena.frames[arena.frame_index(empty_dst).unwrap()].name_is_null);
    assert_eq!(
        arena.frames[arena.frame_index(empty_dst).unwrap()].name_pointer,
        crate::frame_fast_lookup::OriginalFrameName::Null
    );
    assert_eq!(
        arena.graph.state(empty_dst).unwrap().flags
            & crate::frame_fast_lookup::FAST_FRAME_TREE_FLAG,
        0
    );
}
#[test]
fn set_frame_callback_masks_flags_and_orders_store_before_or() {
    // RVA 0x1b3c0: mask first; null clears only; non-null stores then ORs.
    let mut arena = ModelArena::default();
    let key = bare_frame(&mut arena);
    arena
        .set_frame_callback(
            key,
            Some(crate::frame_callback::FrameCallbackToken(7)),
            0xFFFF,
        )
        .unwrap();
    assert_eq!(arena.graph.state(key).unwrap().flags & 0x1e00, 0x1e00);
    assert_eq!(
        arena.frame_callback(key).unwrap(),
        Some(crate::frame_callback::FrameCallbackToken(7))
    );
    // Unmasked high bits untouched: UPDATE bit from the ctor stays.
    assert_ne!(arena.graph.state(key).unwrap().flags & 0x40000000, 0);
    arena.set_frame_callback(key, None, 0x0e00).unwrap();
    assert_eq!(arena.graph.state(key).unwrap().flags & 0x1e00, 0x1000);
    arena
        .set_frame_callback(key, None, crate::frame_callback::CALLBACK_MASK)
        .unwrap();
    assert_eq!(arena.graph.state(key).unwrap().flags & 0x1e00, 0);
    assert_eq!(arena.frame_callback(key).unwrap(), None);
    // Null never stores.
    let other = bare_frame(&mut arena);
    arena.set_frame_callback(other, None, 0x1e00).unwrap();
    assert_eq!(arena.frame_callback(other).unwrap(), None);
}
#[test]
fn set_frame_property_delete_first_empty_is_null() {
    // RVA 0x1c700: delete-first; null/empty publish empty; exact bytes.
    let mut arena = ModelArena::default();
    let key = bare_frame(&mut arena);
    arena.set_frame_property(key, Some(b"ab")).unwrap();
    assert_eq!(
        arena.frames[arena.frame_index(key).unwrap()].properties,
        b"ab"
    );
    arena.set_frame_property(key, None).unwrap();
    assert!(arena.frames[arena.frame_index(key).unwrap()]
        .properties
        .is_empty());
    arena.set_frame_property(key, Some(b"")).unwrap();
    assert!(arena.frames[arena.frame_index(key).unwrap()]
        .properties
        .is_empty());
    // strlen truncation at first NUL.
    arena.set_frame_property(key, Some(b"x suffix")).unwrap();
    assert_eq!(
        arena.frames[arena.frame_index(key).unwrap()].properties,
        b"x"
    );
    // Replacement leaves no tail residue.
    arena.set_frame_property(key, Some(b"longpayload")).unwrap();
    arena.set_frame_property(key, Some(b"a")).unwrap();
    assert_eq!(
        arena.frames[arena.frame_index(key).unwrap()].properties,
        b"a"
    );
}
#[test]
fn open_tail_publishes_filename_and_propagates_conditionally() {
    // RVA 0x335a0 tail: fresh descriptor (ref 1) + conditional SetName().
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    // Empty root name: filename published, no propagate, word 0.
    assert_eq!(
        arena.finish_original_model_open(model, b"car.4ds").unwrap(),
        0
    );
    let key = arena.model_filename(model).unwrap().unwrap();
    assert_eq!(arena.filename(key).unwrap().bytes(), b"car.4ds");
    // Second publish without close: host ordering error (native always
    // Closes first, so no HRESULT exists for this path).
    assert_eq!(
        arena.finish_original_model_open(model, b"x"),
        Err(ModelError::FilenameAlreadyOwned(model))
    );
    arena.close(model).unwrap();
    arena.release(model.root()).unwrap();
    // Named root propagates the prefix to owned members.
    let model = arena.create_model().unwrap();
    arena.set_frame_name(model.root(), Some(b"car")).unwrap();
    let member = arena
        .insert(
            I3dFrameState::dummy(),
            Some(0),
            b"w".to_vec(),
            Vec::new(),
            None,
        )
        .unwrap();
    arena.add_frame(model, member).unwrap();
    assert_eq!(
        arena.finish_original_model_open(model, b"car.4ds").unwrap(),
        0
    );
    assert_eq!(arena.frame(member).unwrap().name_bytes, b"car.w");
    arena.close(model).unwrap();
    arena.release(model.root()).unwrap();
    // add_frame retained the member (+1): release the held reference too.
    arena.release(member).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn rename_frame_first_propagate_second_and_residue() {
    // RVA 0x33b30: frame rename first, propagate second; the root rename
    // is retained when propagation runs (and on its failure paths).
    let mut arena = ModelArena::default();
    let model = arena.create_model().unwrap();
    let member = arena
        .insert(
            I3dFrameState::dummy(),
            Some(0),
            b"w".to_vec(),
            Vec::new(),
            None,
        )
        .unwrap();
    arena.add_frame(model, member).unwrap();
    arena.rename_original_model(model, Some(b"car")).unwrap();
    assert_eq!(arena.frame(model.root()).unwrap().name_bytes, b"car");
    assert_eq!(arena.frame(member).unwrap().name_bytes, b"car.w");
    // Empty rename takes the ResetModelName path on members.
    arena.rename_original_model(model, None).unwrap();
    assert_eq!(arena.frame(member).unwrap().name_bytes, b"w");
    // Null root + member keeps local names, no error (B-4 pin).
    let model2 = arena.create_model().unwrap();
    let member2 = arena
        .insert(
            I3dFrameState::dummy(),
            Some(0),
            b"local".to_vec(),
            Vec::new(),
            None,
        )
        .unwrap();
    arena.add_frame(model2, member2).unwrap();
    arena.rename_original_model(model2, None).unwrap();
    assert_eq!(arena.frame(member2).unwrap().name_bytes, b"local");
    arena.close(model2).unwrap();
    arena.release(model2.root()).unwrap();
    arena.release(member2).unwrap();
    arena.close(model).unwrap();
    arena.release(model.root()).unwrap();
    arena.release(member).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn offd_counts_sum_and_alphabetical_orders_with_duplicates() {
    // RVAs 0x1b600/0x1b680/0x1b6b0: seed-1 in-order count + publish.
    let mut arena = ModelArena::default();
    let root = bare_frame(&mut arena);
    // Single node counts 1; empty publish lists just itself.
    assert_eq!(arena.offd_count_frames(root).unwrap(), 1);
    let mut out = Vec::new();
    arena.offd_alphabetical_list(root, &mut out).unwrap();
    assert_eq!(out, vec![root]);
    // Chain via ff edges: root -> left a, right z (insertion order kept).
    let a = bare_frame(&mut arena);
    let z = bare_frame(&mut arena);
    let ri = arena.frame_index(root).unwrap();
    arena.frames[ri].ff_left = Some(a);
    arena.frames[ri].ff_right = Some(z);
    assert_eq!(arena.offd_count_frames(root).unwrap(), 3);
    let mut out = Vec::new();
    arena.offd_alphabetical_list(root, &mut out).unwrap();
    assert_eq!(out, vec![a, root, z]);
}
fn parsed_model(frames: Vec<lhr_assets::Frame>) -> std::sync::Arc<lhr_assets::Model> {
    std::sync::Arc::new(lhr_assets::Model {
        frames,
        materials: vec![],
    })
}
#[test]
fn duplicate_frame_field_copy_masks_and_keeps() {
    // RVA 0x1c5b0 field step in isolation (no link/HR/registration
    // steps): masked source bits + KEEP from the destination record +
    // UPDATE. Ctor word 0x4000003d masked by 0x0fa73e9f keeps 0x1d
    // (bit 22 is masked out); staged KEEP bits 0x408000 survive; plus
    // UPDATE gives exactly 0x4040801d.
    let mut arena = ModelArena::default();
    let src = bare_frame(&mut arena);
    let dst = bare_frame(&mut arena);
    arena.graph.projected_state_mut(src).unwrap().flags |= 0x8000;
    arena.graph.projected_state_mut(dst).unwrap().flags |= 0x400000 | 0x8000;
    arena.duplicate_frame(dst, src).unwrap();
    assert_eq!(arena.graph.state(dst).unwrap().flags, 0x4040_801d);
    assert_eq!(
        arena.graph.state(dst).unwrap().update_count,
        arena.graph.state(src).unwrap().update_count.wrapping_add(1)
    );
}
#[test]
fn live_children_memberless_flagged_child_queues_against_own_dup() {
    // B-3: native queues GetTarget(frm) unconditionally; with no live
    // owner the relink resolves the dup by its copied orig name
    // (self-target), instead of erroring. Dummy kind keeps the frame
    // releasable at test tail (model-kind ownerless frames are not).
    let mut arena = ModelArena::default();
    let src = arena.create_model().unwrap();
    let dst = arena.create_model().unwrap();
    let lone = arena
        .insert(I3dFrameState::dummy(), None, Vec::new(), Vec::new(), None)
        .unwrap();
    arena.graph.projected_state_mut(lone).unwrap().flags |= 0x4000;
    arena.graph.add_child(src.root(), lone).unwrap();
    let queues = arena
        .duplicate_live_children(dst, dst.root(), src.root())
        .unwrap();
    assert_eq!(queues.targets.len(), 1);
    let members = arena.model(dst).unwrap().frames.clone();
    assert_eq!(members.len(), 1);
    let dup = members[0];
    assert_eq!(queues.targets[0], (dup, dup));
    for model in [src, dst] {
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
    }
    // The dup died with dst members; lone was never a model member.
    arena.release(lone).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn live_hierarchy_skips_relink_for_non_target_queue_entries() {
    // B-follow-up: a memberless flagged dummy queues (dup, dup), but the
    // hierarchy relink skips it (no registered target state) instead of
    // failing. Real Target-kind entries still relink (close-first test).
    let mut arena = ModelArena::default();
    let src = arena.create_model().unwrap();
    let dst = arena.create_model().unwrap();
    let lone = arena
        .insert(
            I3dFrameState::dummy(),
            Some(0),
            b"flagged".to_vec(),
            Vec::new(),
            None,
        )
        .unwrap();
    arena.graph.projected_state_mut(lone).unwrap().flags |= 0x4000;
    arena.add_frame(src, lone).unwrap();
    arena.graph.add_child(src.root(), lone).unwrap();
    arena.duplicate_live_hierarchy(dst, src).unwrap();
    let members = arena.model(dst).unwrap().frames.clone();
    assert_eq!(members.len(), 1);
    // Relink skipped (no target state) but the dup is fully admitted.
    assert_eq!(arena.frame(members[0]).unwrap().name_bytes, b"flagged");
    for model in [src, dst] {
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
    }
    arena.release(lone).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn live_children_self_copy_is_rejected() {
    // B-2: copying a hierarchy onto itself would walk live links into
    // its own dups (native hangs/OOMs on the live re-read).
    let mut arena = ModelArena::default();
    let src = arena.create_model().unwrap();
    assert!(matches!(
        arena.duplicate_live_children(src, src.root(), src.root()),
        Err(ModelError::OriginalModelOpenUnavailable(_))
    ));
    arena.close(src).unwrap();
    arena.release(src.root()).unwrap();
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn live_children_singlemesh_without_visuals_skips_dbuild() {
    let mut single = frame(1, None, [0.; 3]);
    single.visual = Some(2);
    single.lods = vec![lhr_assets::Lod {
        distance: 0.,
        uv_only: None,
        vertices: [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]
            .map(|position| lhr_assets::Vertex {
                position,
                normal: [0., 0., 1.],
                uv: [0.; 2],
            })
            .to_vec(),
        groups: vec![lhr_assets::FaceGroup {
            material: lhr_assets::UNASSIGNED_MATERIAL,
            indices: vec![0, 1, 2],
        }],
    }];
    single.skin = Some(lhr_assets::SkinRecord {
        lods: vec![lhr_assets::SkinLodRecord { definition: None }],
    });
    single.name = "single".into();
    single.name_bytes = b"single".to_vec();
    let mut arena = ModelArena::default();
    let src = arena.create_model().unwrap();
    arena
        .load_parsed_into_model(src, parsed_model(vec![single]))
        .unwrap();
    let dst = arena.create_model().unwrap();
    let queues = arena
        .duplicate_live_children(dst, dst.root(), src.root())
        .unwrap();
    assert!(queues.targets.is_empty());
    let members = arena.model(dst).unwrap().frames.clone();
    assert_eq!(members.len(), 1);
    assert_eq!(
        arena.state(members[0]).unwrap().kind,
        crate::frame_transform::FrameKind::Singlemesh
    );
    assert_eq!(arena.frame(members[0]).unwrap().name_bytes, b"single");
    // No close/release tail: bufferless singlemesh frames carry the
    // UnsupportedDestruction guard (visual teardown needs admitted
    // object_resources); the test-local arena drops instead. The
    // duplication itself is fully asserted above.
    assert_eq!(arena.live_frame_count(), 4);
}
#[test]
fn live_children_copy_names_transforms_properties_in_sibling_order() {
    // RVA 0x33bf0: snapshot walk, per-frame Duplicate, AddChild/AddFrame/
    // Release order, recursion; MODEL subtrees skipped (separate test).
    let mut one = frame(6, None, [1., 2., 3.]);
    one.name = "one".into();
    one.name_bytes = b"one".to_vec();
    let mut nested = frame(6, Some(0), [4., 5., 6.]);
    nested.name = "nested".into();
    nested.name_bytes = b"nested".to_vec();
    let mut two = frame(6, None, [7., 8., 9.]);
    two.name = "two".into();
    two.name_bytes = b"two".to_vec();
    let mut joint = frame(10, Some(2), [0.; 3]);
    joint.name = "joint".into();
    joint.name_bytes = b"joint".to_vec();
    joint.joint = Some(lhr_assets::JointRecord {
        bone_matrix: SMatrix::identity().elements,
        index: 0,
    });
    let mut arena = ModelArena::default();
    let src = arena.create_model().unwrap();
    arena
        .load_parsed_into_model(src, parsed_model(vec![one, nested, two, joint]))
        .unwrap();
    let dst = arena.create_model().unwrap();
    let queues = arena
        .duplicate_live_children(dst, dst.root(), src.root())
        .unwrap();
    assert!(queues.targets.is_empty());
    let members = arena.model(dst).unwrap().frames.clone();
    assert_eq!(members.len(), 4);
    // DFS pre-order with sibling order. Child links prepend (native
    // AddChild shape), so the chain under the root reads [two, one]
    // with nested under one and joint under two.
    let names: Vec<_> = members
        .iter()
        .map(|&k| arena.frame(k).unwrap().name_bytes.clone())
        .collect();
    assert_eq!(
        names,
        vec![
            b"two".to_vec(),
            b"joint".to_vec(),
            b"one".to_vec(),
            b"nested".to_vec()
        ]
    );
    // Per-name field equality (member order follows links, not load).
    let by_name = |model: ModelKey, name: &[u8]| {
        arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .find_map(|&k| (arena.frame(k).unwrap().name_bytes.as_slice() == name).then_some(k))
    };
    for name in [
        b"one".as_slice(),
        b"nested".as_slice(),
        b"two".as_slice(),
        b"joint".as_slice(),
    ] {
        let (from, to) = (by_name(src, name).unwrap(), by_name(dst, name).unwrap());
        let (s, d) = (arena.state(from).unwrap(), arena.state(to).unwrap());
        assert_eq!(d.kind, s.kind);
        assert_eq!(d.local.elements, s.local.elements);
        // Flag discipline: UPDATE set by the copy; masked source bits
        // preserved. (KEEP/registration bits belong to later hierarchy
        // steps — link HR walks own 0x400000 — and are pinned by the
        // direct field-copy test below.)
        assert_ne!(d.flags & 0x4000_0000, 0);
        assert_eq!(d.flags & 0x0fa7_3e9f, s.flags & 0x0fa7_3e9f);
        assert_eq!(
            arena.frame(to).unwrap().original_name_bytes,
            arena.frame(from).unwrap().original_name_bytes
        );
        assert_eq!(arena.frame(to).unwrap().references, 1);
        assert_eq!(
            arena.frame(to).unwrap().owner,
            Some(crate::scene_ownership::FrameOwner::Model(dst))
        );
    }
    // Hierarchy links mirror the source under the destination root.
    let (two, joint, one, nested) = (
        by_name(dst, b"two").unwrap(),
        by_name(dst, b"joint").unwrap(),
        by_name(dst, b"one").unwrap(),
        by_name(dst, b"nested").unwrap(),
    );
    // Links prepend per child (native AddChild shape), so the last
    // duplicated top-level child heads the chain.
    assert_eq!(arena.links(two).unwrap().parent, Some(dst.root()));
    assert_eq!(arena.links(joint).unwrap().parent, Some(two));
    assert_eq!(arena.links(nested).unwrap().parent, Some(one));
    assert_eq!(arena.links(dst.root()).unwrap().child, Some(one));
    assert_eq!(arena.links(one).unwrap().next, Some(two));
    assert_eq!(arena.links(two).unwrap().next, None);
    for model in [src, dst] {
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
    }
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn live_children_model_subtree_skip_and_exotic_kind_prefix() {
    // MODEL children: whole-subtree silent skip. Exotic kinds: failure
    // prefix with committed siblings retained (no rollback).
    let mut keep = frame(6, None, [0.; 3]);
    keep.name = "keep".into();
    keep.name_bytes = b"keep".to_vec();
    let mut arena = ModelArena::default();
    let src = arena.create_model().unwrap();
    arena
        .load_parsed_into_model(src, parsed_model(vec![keep]))
        .unwrap();
    // A MODEL-kind child is skipped with its whole subtree (native
    // continue): flip the member kind through the admitted projection.
    // (link_frame rejects model roots, so the flip is the honest path.)
    let dst = arena.create_model().unwrap();
    let snapshot = arena.model(src).unwrap().frames.clone();
    arena.graph.projected_state_mut(snapshot[0]).unwrap().kind =
        crate::frame_transform::FrameKind::Model;
    let queues = arena
        .duplicate_live_children(dst, dst.root(), src.root())
        .unwrap();
    assert!(queues.targets.is_empty());
    assert!(arena.model(dst).unwrap().frames.is_empty());
    arena.graph.projected_state_mut(snapshot[0]).unwrap().kind =
        crate::frame_transform::FrameKind::Dummy;
    // Flip the member kind to one without a live constructor: the
    // failure prefix keeps already-committed siblings (here none yet —
    // the exotic child is first, so nothing committed and the fresh
    // frame was never created for it).
    let src_members = arena.model(src).unwrap().frames.clone();
    arena
        .graph
        .projected_state_mut(src_members[0])
        .unwrap()
        .kind = crate::frame_transform::FrameKind::Camera;
    let dst2 = arena.create_model().unwrap();
    assert!(matches!(
        arena.duplicate_live_children(dst2, dst2.root(), src.root()),
        Err(ModelError::OriginalModelOpenUnavailable(_))
    ));
    assert!(arena.model(dst2).unwrap().frames.is_empty());
    // Restore the flipped kind: close() would run camera teardown.
    arena
        .graph
        .projected_state_mut(src_members[0])
        .unwrap()
        .kind = crate::frame_transform::FrameKind::Dummy;
    for model in [src, dst, dst2] {
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
    }
    assert_eq!(arena.live_frame_count(), 0);
}
#[test]
fn model_frame_duplicate_copies_common_then_dispatches_by_source_kind() {
    // RVA 0x33fd0: frame Duplicate first; Model-kind tails to hierarchy.
    let mut arena = ModelArena::default();
    let dst_model = arena.create_model().unwrap();
    // Non-model source: common copy only, no hierarchy walk.
    // Dummy kind: releasable without a model record at test tail.
    let plain = arena
        .insert(I3dFrameState::dummy(), None, Vec::new(), Vec::new(), None)
        .unwrap();
    arena.set_frame_property(plain, Some(b"tag")).unwrap();
    arena.duplicate_model_frame(dst_model, plain).unwrap();
    // Model source: members replaced with the source hierarchy.
    let src_model = arena.create_model().unwrap();
    let mut named = frame(6, None, [0.; 3]);
    named.name = "m".into();
    named.name_bytes = b"m".to_vec();
    arena
        .load_parsed_into_model(src_model, parsed_model(vec![named]))
        .unwrap();
    arena
        .duplicate_model_frame(dst_model, src_model.root())
        .unwrap();
    let members = arena.model(dst_model).unwrap().frames.clone();
    assert_eq!(members.len(), 1);
    assert_eq!(arena.frame(members[0]).unwrap().name_bytes, b"m");
    // Unowned model-kind root: dispatch misses the model lookup.
    let stray = arena
        .insert(I3dFrameState::model(), None, Vec::new(), Vec::new(), None)
        .unwrap();
    assert!(matches!(
        arena.duplicate_model_frame(dst_model, stray),
        Err(ModelError::OriginalModelOpenUnavailable(_))
    ));
    for model in [src_model, dst_model] {
        arena.close(model).unwrap();
        arena.release(model.root()).unwrap();
    }
    arena.release(plain).unwrap();
    // The stray model-kind root has no owning model to release through;
    // it stays resident (arena drops at test end).
    assert_eq!(arena.live_frame_count(), 1);
}
