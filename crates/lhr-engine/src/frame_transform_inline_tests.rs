use super::*;

#[test]
fn frame_is_on_reports_flag_bit_zero() {
    // Working name for inlined I3D_frame::IsOn (I3D.h:543-549): no
    // LS3DF FUNCTION address exists (only Game.exe 0x47acf0, unclaimed).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert!(graph.frame_is_on(key).unwrap());
    graph.set_on(key, 0x100).unwrap();
    assert!(!graph.frame_is_on(key).unwrap());
    graph.set_on(key, 1).unwrap();
    assert!(graph.frame_is_on(key).unwrap());
    assert_eq!(
        graph.frame_is_on(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_hierarchy_and_clip_flag_readers_report_only_their_bits() {
    // Working names for inlined FRMFLAGS reads (I3D.h:271-281): no LS3DF
    // FUNCTION addresses exist for standalone readers.
    assert!(frame_hr_areas_set(0x40000));
    assert!(frame_hr_sectors_set(0x80000));
    assert!(frame_hr_occluders_set(0x100000));
    assert!(frame_is_clipped(0x200000));
    assert!(frame_in_view(0x10000));
    assert!(!frame_hr_areas_set(0));
    assert!(!frame_hr_sectors_set(0x40000));
    assert!(!frame_hr_occluders_set(0x80000));
    assert!(!frame_is_clipped(0));
    assert!(!frame_in_view(0x200000));
    assert!(frame_in_view(u32::MAX));
    assert!(!frame_hr_areas_set(u32::MAX & !0x40000));
}
#[test]
fn rot_valid_reports_only_bit_two() {
    assert!(frm_rot_valid(0x04));
    assert!(frm_rot_valid(u32::MAX));
    assert!(!frm_rot_valid(0));
    assert!(!frm_rot_valid(0x08));
    assert!(!frm_rot_valid(u32::MAX & !0x04));
}
#[test]
fn quat_valid_reports_only_bit_three() {
    assert!(frm_quat_valid(0x08));
    assert!(frm_quat_valid(u32::MAX));
    assert!(!frm_quat_valid(0));
    assert!(!frm_quat_valid(0x04));
    assert!(!frm_quat_valid(u32::MAX & !0x08));
}
#[test]
fn mat_valid_reports_only_bit_four() {
    assert!(frm_mat_valid(0x10));
    assert!(frm_mat_valid(u32::MAX));
    assert!(!frm_mat_valid(0));
    assert!(!frm_mat_valid(0x20));
    assert!(!frm_mat_valid(u32::MAX & !0x10));
}
#[test]
fn wmat_valid_reports_only_bit_five() {
    assert!(frm_wmat_valid(0x20));
    assert!(frm_wmat_valid(u32::MAX));
    assert!(!frm_wmat_valid(0));
    assert!(!frm_wmat_valid(0x10));
    assert!(!frm_wmat_valid(u32::MAX & !0x20));
}
#[test]
fn hr_bound_valid_reports_only_bit_six() {
    assert!(frm_hr_bound_valid(0x40));
    assert!(frm_hr_bound_valid(u32::MAX));
    assert!(!frm_hr_bound_valid(0));
    assert!(!frm_hr_bound_valid(0x100));
    assert!(!frm_hr_bound_valid(u32::MAX & !0x40));
}
#[test]
fn hr_bound_w_valid_reports_only_bit_eight() {
    assert!(frm_hr_bound_w_valid(0x100));
    assert!(frm_hr_bound_w_valid(u32::MAX));
    assert!(!frm_hr_bound_w_valid(0));
    assert!(!frm_hr_bound_w_valid(0x40));
    assert!(!frm_hr_bound_w_valid(u32::MAX & !0x100));
}
#[test]
fn interpolator_reader_reports_only_bit_twenty_eight() {
    assert!(frm_has_interpolator(0x1000_0000));
    assert!(frm_has_interpolator(u32::MAX));
    assert!(!frm_has_interpolator(0));
    assert!(!frm_has_interpolator(0x4000));
    assert!(!frm_has_interpolator(u32::MAX & !0x1000_0000));
}
#[test]
fn callback_bits_keep_only_the_mask() {
    assert_eq!(frm_callback_bits(0x1e00), 0x1e00);
    assert_eq!(frm_callback_bits(u32::MAX), 0x1e00);
    assert_eq!(frm_callback_bits(0), 0);
    assert_eq!(frm_callback_bits(0x100), 0);
    assert_eq!(frm_callback_bits(0x1e01), 0x1e00);
    assert_eq!(frm_callback_bits(0x2000), 0);
}
#[test]
fn set_frame_local_matrix_stores_matrix_and_scale() {
    // Working name for inlined I3D_frame::SetLocalMatrix (I3D.h:495-503):
    // no LS3DF FUNCTION address and no Game.exe copy exist.
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    let mut matrix = SMatrix::identity();
    matrix.elements[0] = 2.0;
    matrix.elements[5] = 3.0;
    matrix.elements[10] = 4.0;
    matrix.elements[12] = 5.0;
    matrix.elements[13] = 6.0;
    matrix.elements[14] = 7.0;
    graph.set_frame_local_matrix(key, matrix).unwrap();
    assert_eq!(graph.local_matrix(key).unwrap(), matrix);
    assert_eq!(graph.frame_scale(key).unwrap(), [2.0, 3.0, 4.0]);
    assert_eq!(graph.frame_local_position(key).unwrap(), [5.0, 6.0, 7.0]);
    let flags = graph.state(key).unwrap().flags;
    assert_eq!(flags & 0x40000014, 0x40000014);
    assert_eq!(flags & 0x28, 0);
    assert_eq!(
        graph.set_frame_local_matrix(FrameKey(u32::MAX), matrix),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn set_frame_position_xyz_matches_vector_store_and_lock() {
    // Working name for inlined I3D_frame::SetPos xyz overload
    // (I3D.h:5024-5032): no LS3DF FUNCTION address exists (only Game.exe
    // 0x47a6d0, unclaimed here).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    graph.set_frame_position_xyz(key, 1.0, -2.0, 3.5).unwrap();
    assert_eq!(graph.frame_local_position(key).unwrap(), [1.0, -2.0, 3.5]);
    graph.node_mut(key).unwrap().state.flags |= 0x80;
    graph.set_frame_position_xyz(key, 9.0, 9.0, 9.0).unwrap();
    assert_eq!(graph.frame_local_position(key).unwrap(), [1.0, -2.0, 3.5]);
    graph.node_mut(key).unwrap().state.flags &= !0x80;
    graph
        .set_frame_position_xyz(key, f32::from_bits(0x80000000), 0.0, 0.0)
        .unwrap();
    let pos = graph.frame_local_position(key).unwrap();
    assert_eq!(pos[0].to_bits(), 0x80000000);
    assert_eq!(pos[1].to_bits(), 0.0f32.to_bits());
    assert_eq!(pos[2].to_bits(), 0.0f32.to_bits());
}
#[test]
fn set_frame_dir1_builds_setdir3_basis_and_flag_word() {
    // Working name for inlined I3D_frame::SetDir1 (I3D.h:467-475): no
    // LS3DF FUNCTION address exists (only Game.exe 0x4609c0, unclaimed
    // here). Y-up unit inputs rebuild the identity basis; the flag word
    // keeps the SetDir3 shape (UPDATE|MAT_VALID, rotation validity gone).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    graph
        .set_frame_dir1(key, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0])
        .unwrap();
    let local = graph.state(key).unwrap().local;
    assert_eq!(
        [
            local.elements[0],
            local.elements[1],
            local.elements[2],
            local.elements[4],
            local.elements[5],
            local.elements[6],
            local.elements[8],
            local.elements[9],
            local.elements[10],
        ],
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    );
    assert_eq!(graph.state(key).unwrap().flags, 0x4000_0011);
    // X-forward against Y-up keeps the right-handed permutation basis.
    graph
        .set_frame_dir1(key, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
        .unwrap();
    let local = graph.state(key).unwrap().local;
    assert_eq!(
        [
            local.elements[0],
            local.elements[1],
            local.elements[2],
            local.elements[4],
            local.elements[5],
            local.elements[6],
            local.elements[8],
            local.elements[9],
            local.elements[10],
        ],
        [0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0]
    );
    // A parallel up vector is a host DegenerateUp: the flag word is
    // untouched and the unavailable dependency is reported.
    let before = graph.state(key).unwrap().flags;
    assert_eq!(
        graph.set_frame_dir1(key, [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]),
        Err(FrameError::DirectionFromVectorsUnavailable)
    );
    assert_eq!(graph.state(key).unwrap().flags, before);
    assert_eq!(
        graph.set_frame_dir1(FrameKey(u32::MAX), [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn assign_rotation_ls3df_stores_verbatim_without_normalize() {
    // Working name for the LS3DF_EXPORTS branch of inlined
    // I3D_frame::SetRot (I3D.h:420-427): no LS3DF FUNCTION address
    // exists (only Game.exe 0x43bce0, unclaimed here). The store skips
    // the Game branch normalization that `assign_rotation` performs.
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    let rotation = SQuat {
        wxyz: [0.5, 0.5, 0.5, 0.5],
    };
    graph.assign_rotation_ls3df(key, rotation).unwrap();
    assert_eq!(graph.state(key).unwrap().rotation, rotation);
    assert_eq!(graph.state(key).unwrap().flags, 0x4000_0009);
    // Non-finite components pass through exactly as the native store;
    // the checked Game-branch entry would refuse them.
    let wild = SQuat {
        wxyz: [f32::INFINITY, 0.0, 0.0, f32::NAN],
    };
    graph.assign_rotation_ls3df(key, wild).unwrap();
    assert_eq!(
        graph.state(key).unwrap().rotation.wxyz[0].to_bits(),
        f32::INFINITY.to_bits()
    );
    assert!(graph.state(key).unwrap().rotation.wxyz[3].is_nan());
    assert_eq!(
        graph.assign_rotation_ls3df(FrameKey(u32::MAX), rotation),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn visual_inv_matrix_returns_identity_in_world_space() {
    // Working name for inlined I3D_visual::GetInvMatrix (I3D.h:2780-2790):
    // no LS3DF FUNCTION address and no Game.exe copy exist.
    let mut graph = I3dFrameGraph::default();
    let world_space = graph.insert(I3dFrameState::model()).unwrap();
    graph.node_mut(world_space).unwrap().state.visual_flags |= 0x40;
    assert_eq!(
        graph.visual_inv_matrix(world_space).unwrap(),
        SMatrix::identity()
    );
    let local = graph.insert(I3dFrameState::model()).unwrap();
    graph.assign_position(local, [1.0, 2.0, 3.0]).unwrap();
    let inv = graph.visual_inv_matrix(local).unwrap();
    let world = graph.world_matrix(local).unwrap();
    let round_trip = inv.try_mul_affine(&world).unwrap();
    for (got, want) in round_trip
        .elements
        .iter()
        .zip(SMatrix::identity().elements.iter())
    {
        assert!((got - want).abs() < 1e-5, "{got:?} vs {want:?}");
    }
    assert_eq!(
        graph.visual_inv_matrix(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_parent_key_follows_live_hierarchy_links() {
    // Working name for inlined I3D_frame::GetParent (I3D.h:5042-5046):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47ad10).
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::dummy()).unwrap();
    assert_eq!(graph.frame_parent_key(child).unwrap(), None);
    graph.add_child(parent, child).unwrap();
    assert_eq!(graph.frame_parent_key(child).unwrap(), Some(parent));
    graph.remove_child(parent, child).unwrap();
    assert_eq!(graph.frame_parent_key(child).unwrap(), None);
}
#[test]
fn frame_child_count_tracks_prepend_links() {
    // Working name for inlined I3D_frame::NumChildren (I3D.h:602-611):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47ad20).
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_child_count(parent).unwrap(), 0);
    let first = graph.insert(I3dFrameState::dummy()).unwrap();
    let second = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.add_child(parent, first).unwrap();
    assert_eq!(graph.frame_child_count(parent).unwrap(), 1);
    graph.add_child(parent, second).unwrap();
    assert_eq!(graph.frame_child_count(parent).unwrap(), 2);
}
#[test]
fn remove_child_rva_0x1bf20_unlinks_all_arms_and_clears_parent_bits() {
    // PC RVA 0x1bf20 (VA 0x1001bf20; REA formed Ghidra body FUN_1001bf20,
    // ev_57935d4f...; mafia-re I3d_frame.cpp:579-606): non-children
    // return untouched; otherwise numChildren--, the three unlink arms,
    // child link nulling and the parent 0xfffffebf clear.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let first = graph.insert(I3dFrameState::dummy()).unwrap();
    let second = graph.insert(I3dFrameState::dummy()).unwrap();
    let third = graph.insert(I3dFrameState::dummy()).unwrap();
    // Prepend order: linking first, second, third leaves [third, second,
    // first].
    graph.add_child(parent, first).unwrap();
    graph.add_child(parent, second).unwrap();
    graph.add_child(parent, third).unwrap();
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), Some(third));
    // A non-child returns the frame untouched: no count or link moves.
    graph.remove_child(parent, parent).unwrap();
    assert_eq!(graph.frame_child_count(parent).unwrap(), 3);
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), Some(third));
    // Middle splice: second drops out, neighbors relink.
    graph.remove_child(parent, second).unwrap();
    assert_eq!(graph.frame_child_count(parent).unwrap(), 2);
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), Some(third));
    assert_eq!(graph.frame_next_key(third).unwrap(), Some(first));
    assert_eq!(graph.frame_prev_key(first).unwrap(), Some(third));
    assert_eq!(graph.frame_parent_key(second).unwrap(), None);
    assert_eq!(graph.frame_prev_key(second).unwrap(), None);
    assert_eq!(graph.frame_next_key(second).unwrap(), None);
    // First-child advance.
    graph.remove_child(parent, third).unwrap();
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), Some(first));
    assert_eq!(graph.frame_child_count(parent).unwrap(), 1);
    // Last-child clear resets the count to zero, not wrapping.
    graph.remove_child(parent, first).unwrap();
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), None);
    assert_eq!(graph.frame_child_count(parent).unwrap(), 0);
    // Parent validity bits clear on every removal path: preset the
    // 0x140 word, remove again via a fresh link, and check the clear.
    graph.add_child(parent, first).unwrap();
    graph.change_flags(parent, 0, 0x140).unwrap();
    assert_eq!(graph.state(parent).unwrap().flags & 0x140, 0x140);
    graph.remove_child(parent, first).unwrap();
    assert_eq!(graph.state(parent).unwrap().flags & 0x140, 0);
}
#[test]
fn frame_first_child_key_reports_prepend_head() {
    // Working name for the m_pChild read at +0x124 (I3D.h:678): no
    // LS3DF FUNCTION address exists for a standalone reader.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), None);
    let first = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.add_child(parent, first).unwrap();
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), Some(first));
    let second = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.add_child(parent, second).unwrap();
    assert_eq!(graph.frame_first_child_key(parent).unwrap(), Some(second));
    assert_eq!(
        graph.frame_first_child_key(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_kind_reports_live_kind() {
    // Working name for inlined I3D_frame::GetType (I3D.h:602-616,
    // LS3DF_EXPORTS by-value branch): no LS3DF FUNCTION address exists
    // (only Game.exe 0x47a6c0, unclaimed here).
    let mut graph = I3dFrameGraph::default();
    let model = graph.insert(I3dFrameState::model()).unwrap();
    let dummy = graph.insert(I3dFrameState::dummy()).unwrap();
    assert_eq!(graph.frame_kind(model).unwrap(), FrameKind::Model);
    assert_eq!(graph.frame_kind(dummy).unwrap(), FrameKind::Dummy);
    assert_eq!(
        graph.frame_kind(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_scale_reads_live_scale() {
    // Working name for inlined I3D_frame::GetScale (I3D.h:477-481): no
    // LS3DF FUNCTION address exists (only Game.exe 0x47aec0).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_scale(key).unwrap(), [1., 1., 1.]);
    graph.assign_scale(key, [2., 3., 4.]).unwrap();
    assert_eq!(graph.frame_scale(key).unwrap(), [2., 3., 4.]);
    assert_eq!(
        graph.frame_scale(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_local_position_reads_local_row() {
    // Working name for inlined I3D_frame::GetPos (I3D.h:460-465): no
    // LS3DF FUNCTION address exists (only Game.exe 0x47a720).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_local_position(key).unwrap(), [0., 0., 0.]);
    graph.assign_position(key, [1., 2., 3.]).unwrap();
    assert_eq!(graph.frame_local_position(key).unwrap(), [1., 2., 3.]);
}
#[test]
fn frame_world_position_uses_parent_cache() {
    // Working name for inlined I3D_frame::GetWorldPos (I3D.h:551-556):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47a730).
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::model()).unwrap();
    graph.assign_position(parent, [1., 2., 3.]).unwrap();
    graph.assign_position(child, [4., 5., 6.]).unwrap();
    graph.add_child(parent, child).unwrap();
    assert_eq!(graph.frame_world_position(child).unwrap(), [5., 7., 9.]);
    assert_eq!(graph.frame_world_position(parent).unwrap(), [1., 2., 3.]);
}
#[test]
fn frame_world_scale_falls_back_to_local_without_parent() {
    // Working name for inlined I3D_frame::GetWorldScale (I3D.h:519-528):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47a7b0).
    let mut graph = I3dFrameGraph::default();
    let solo = graph.insert(I3dFrameState::model()).unwrap();
    graph.assign_scale(solo, [2., 3., 4.]).unwrap();
    assert_eq!(graph.frame_world_scale(solo).unwrap(), [2., 3., 4.]);
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::model()).unwrap();
    graph.assign_scale(parent, [2., 3., 4.]).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    assert_eq!(graph.frame_world_scale(child).unwrap(), [2., 3., 4.]);
}
#[test]
fn store_frame_rotation_skips_normalize_and_sets_quat_flags() {
    // LS3DF SetRot (I3D.h:420-427): the engine build stores without the
    // Normalize the game copy performs (assign_rotation covers that).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    graph
        .store_frame_rotation(
            key,
            SQuat {
                wxyz: [2., 0., 0., 0.],
            },
        )
        .unwrap();
    assert_eq!(graph.state(key).unwrap().rotation.wxyz, [2., 0., 0., 0.]);
    assert_eq!(graph.state(key).unwrap().flags & 0x40000008, 0x40000008);
    assert_eq!(graph.state(key).unwrap().flags & 0x134, 0);
    graph
        .assign_rotation(
            key,
            SQuat {
                wxyz: [2., 0., 0., 0.],
            },
        )
        .unwrap();
    assert_eq!(graph.state(key).unwrap().rotation.wxyz, [1., 0., 0., 0.]);
}
#[test]
fn set_direction_from_up_writes_dir3_rows_and_mat_flags() {
    // Working name for inlined I3D_frame::SetDir1 (I3D.h:467-475): no
    // LS3DF FUNCTION address exists (only Game.exe 0x4609c0).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    graph
        .set_direction_from_up(key, [0., 0., 1.], [0., 1., 0.])
        .unwrap();
    let local = graph.state(key).unwrap().local;
    assert_eq!(
        [local.elements[8], local.elements[9], local.elements[10]],
        [0., 0., 1.]
    );
    assert_eq!(graph.state(key).unwrap().flags & 0x40000010, 0x40000010);
    assert_eq!(graph.state(key).unwrap().flags & 0x12c, 0);
    assert_eq!(
        graph.set_direction_from_up(key, [0., 0., 1.], [0., 0., 2.]),
        Err(FrameError::DirectionFromVectorsUnavailable)
    );
}
#[test]
fn frame_local_direction_rebuilds_row_when_matrix_stale() {
    // Working name for inlined I3D_frame::GetDir (I3D.h:558-572): no
    // LS3DF FUNCTION address exists (only Game.exe 0x47a890).
    let mut graph = I3dFrameGraph::default();
    let stale = graph
        .insert(I3dFrameState::source_mesh(
            [0., 0., 0.],
            [1., 1., 1.],
            SQuat {
                wxyz: [1., 0., 0., 0.],
            },
        ))
        .unwrap();
    assert_eq!(graph.state(stale).unwrap().flags & 0x10, 0);
    assert_eq!(graph.frame_local_direction(stale).unwrap(), [0., 0., 1.]);
    assert_eq!(graph.state(stale).unwrap().flags & 0x10, 0x10);
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_local_direction(key).unwrap(), [0., 0., 1.]);
}
#[test]
fn frame_local_direction_normalizes_a_valid_row_in_the_binary_order() {
    // GetDir with MAT_VALID set (Game.exe 0x47a8e0-0x47a9e4, and its
    // inline copy in C_game::Init 0x5a188d-0x5a19bb): row 2 of the
    // local matrix normalized with the squares summed as
    // (y*y + z*z) + x*x. The source order (x*x + y*y) + z*z gives
    // [1052004605, 3207876860, 1058916061] for this scaled, non-axis
    // row. A rotated parent leaves GetDir local.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    graph.set_direction(parent, [1., 0., 1.], 0.).unwrap();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    graph.link_to(key, Some(parent)).unwrap();
    graph.set_direction(key, [0.5, -1., 0.875], 0.).unwrap();
    graph.assign_scale(key, [2.5; 3]).unwrap();
    graph.world_matrix(key).unwrap();
    let state = graph.state(key).unwrap();
    assert_eq!(state.flags & 0x10, 0x10);
    let local = state.local;
    assert_eq!(
        [local.elements[8], local.elements[9], local.elements[10]].map(f32::to_bits),
        [1063347515, 3219219770, 1069889683]
    );
    let flags = state.flags;
    let dir = graph.frame_local_direction(key).unwrap();
    assert_eq!(dir.map(f32::to_bits), [1052004604, 3207876859, 1058916060]);
    assert_eq!(graph.state(key).unwrap().flags, flags);
    assert_eq!(graph.state(key).unwrap().local, local);
    let world = graph.frame_world_direction(key).unwrap();
    assert!((world[0] - dir[0]).abs() > 0.1, "{world:?} {dir:?}");
}
#[test]
fn frame_world_direction_normalizes_world_row() {
    // Working name for inlined I3D_frame::GetWorldDir (I3D.h:573-581):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47aa40).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_world_direction(key).unwrap(), [0., 0., 1.]);
    graph.set_direction(key, [1., 0., 0.], 0.).unwrap();
    let got = graph.frame_world_direction(key).unwrap();
    for (lane, want) in got.iter().zip([1., 0., 0.]) {
        assert!((lane - want).abs() < 1e-6, "{got:?}");
    }
}
#[test]
fn frame_rotation_generates_quat_once_then_reuses_cache() {
    // Working name for inlined I3D_frame::GetRot (I3D.h:5002-5009): the
    // reference notes LS3DF keeps no out-of-line copy (only Game.exe
    // 0x47a810, unclaimed here).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    graph.node_mut(key).unwrap().state.flags &= !8;
    let first = graph.frame_rotation(key).unwrap();
    assert_eq!(graph.state(key).unwrap().flags & 8, 8);
    assert_eq!(graph.state(key).unwrap().rotation.wxyz, first.wxyz);
    let second = graph.frame_rotation(key).unwrap();
    assert_eq!(second.wxyz, first.wxyz);
}
#[test]
fn frame_world_rotation_derives_quat_without_storing_flags() {
    // Working name for inlined I3D_frame::GetWorldRot (I3D.h:5034-5040):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47a840).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    let before = graph.state(key).unwrap().flags;
    let rotation = graph.frame_world_rotation(key).unwrap();
    assert_eq!(rotation.wxyz, [1., 0., 0., 0.]);
    assert_eq!(graph.state(key).unwrap().flags, before);
    assert_eq!(graph.state(key).unwrap().rotation.wxyz, [1., 0., 0., 0.]);
}
#[test]
fn visual_void_counts_are_constant_zero() {
    // Working names for I3D_void_interface::NumLevels/NumRegions
    // (I3d_visual.cpp:145-153): plain definitions with no recorded
    // LS3DF FUNCTION address, so no RVA is claimed. Next to the
    // existing SetWeight/GetWeight pair (RVAs 0x5a760/0x5a770).
    assert_eq!(visual_void_num_levels(), 0);
    assert_eq!(visual_void_num_regions(), 0);
    assert_eq!(visual_void_num_levels(), visual_void_num_regions());
}
#[test]
fn joint_destruction_clears_the_indexed_slot_joint_and_preserves_other_slots() {
    let mut graph = I3dFrameGraph::default();
    let mesh = graph
        .insert_singlemesh_binding(
            I3dFrameState::mesh(),
            SinglemeshInvalidationState { joints_changed: 7 },
            true,
        )
        .unwrap();
    let joint = graph.insert(I3dFrameState::joint()).unwrap();
    let other = graph.insert(I3dFrameState::joint()).unwrap();
    graph.node_mut(joint).unwrap().joint.as_mut().unwrap().index = 1;
    graph
        .assign_joint_singlemesh_target(joint, Some(mesh))
        .unwrap();
    graph
        .assign_joint_singlemesh_target(other, Some(mesh))
        .unwrap();
    graph
        .node_mut(mesh)
        .unwrap()
        .binding
        .as_mut()
        .unwrap()
        .joints = vec![None, Some(other)];
    graph.destroy(joint).unwrap();
    assert_eq!(graph.state(joint), Err(FrameError::UnknownFrame(joint)));
    assert_eq!(graph.joint_state(other).unwrap().singlemesh, None);
    assert_eq!(
        graph.singlemesh_binding(mesh).unwrap().joints(),
        &[None, None]
    );
    assert_eq!(
        graph
            .singlemesh_invalidation_state(mesh)
            .unwrap()
            .joints_changed,
        7
    );
    assert_eq!(
        graph.destroy(mesh),
        Err(FrameError::UnsupportedDestruction(mesh))
    );
}

#[test]
fn singlemesh_teardown_clears_both_sides_of_surviving_joint_links() {
    let mut graph = I3dFrameGraph::default();
    let mut state = I3dFrameState::mesh();
    state.kind = FrameKind::Singlemesh;
    let mesh = graph
        .insert_singlemesh_binding(
            state,
            SinglemeshInvalidationState { joints_changed: 0 },
            true,
        )
        .unwrap();
    let joint = graph.insert(I3dFrameState::joint()).unwrap();
    graph
        .assign_joint_singlemesh_target(joint, Some(mesh))
        .unwrap();
    graph
        .node_mut(mesh)
        .unwrap()
        .binding
        .as_mut()
        .unwrap()
        .joints = vec![Some(joint)];
    graph.check_destruction_with_owned_visual(mesh).unwrap();
    graph.destroy_derived(mesh).unwrap();
    assert_eq!(graph.joint_state(joint).unwrap().singlemesh, None);
    assert_eq!(graph.singlemesh_binding(mesh).unwrap().joints(), &[None]);
    graph.destroy_base(mesh).unwrap();
    graph.destroy(joint).unwrap();
}

#[test]
fn destruction_checks_incoming_targets_even_after_membership_is_cleared() {
    let mut graph = I3dFrameGraph::default();
    let child = graph.insert(I3dFrameState::dummy()).unwrap();
    let first = graph.insert(I3dFrameState::target()).unwrap();
    let second = graph.insert(I3dFrameState::target()).unwrap();
    graph.link_to(child, Some(second)).unwrap();
    for owner in [second, first] {
        graph
            .register_target(
                owner,
                I3dTargetState::from_parsed_fields(0, &[1], &[child]).unwrap(),
            )
            .unwrap();
    }
    let rejected = Err(FrameError::UnsupportedDestruction(child));
    assert_eq!(graph.destroy_frame(child), rejected);
    graph.destroy_frame(first).unwrap();
    assert_eq!(graph.state(child).unwrap().flags & 0x4000, 0);
    let before = *graph.state(child).unwrap();
    assert_eq!(graph.destroy_frame(child), rejected);
    assert_eq!(*graph.state(child).unwrap(), before);
    assert_eq!(graph.links(child).unwrap().parent, Some(second));
    assert_eq!(graph.target_state(second).unwrap().frames(), &[child]);
    graph.change_flags(child, 0, 0x4000).unwrap();
    graph.destroy_frame(child).unwrap();
    assert!(graph.target_state(second).unwrap().frames().is_empty());
    graph.destroy_frame(second).unwrap();
}

#[test]
fn destruction_checks_joint_slots_before_the_outgoing_binding() {
    let mut graph = I3dFrameGraph::default();
    let invalidation = SinglemeshInvalidationState { joints_changed: 0 };
    let unbound = graph
        .insert_singlemesh_invalidation_target(I3dFrameState::mesh(), invalidation)
        .unwrap();
    let joint = graph.insert(I3dFrameState::joint()).unwrap();
    graph
        .assign_joint_singlemesh_target(joint, Some(unbound))
        .unwrap();
    let missing = Err(FrameError::SinglemeshBindingUnavailable(unbound));
    assert_eq!(graph.destroy_frame(joint), missing);

    let owner = graph
        .insert_singlemesh_binding(I3dFrameState::mesh(), invalidation, true)
        .unwrap();
    graph.link_to(joint, Some(owner)).unwrap();
    graph.d_build_binding(owner).unwrap();
    let bytes = graph.storage_bytes().unwrap();
    graph
        .assign_joint_singlemesh_target(joint, Some(unbound))
        .unwrap();
    assert_eq!(
        graph.destroy_frame(joint),
        Err(FrameError::UnsupportedDestruction(joint))
    );
    assert_eq!(
        graph.singlemesh_binding(owner).unwrap().joints(),
        &[Some(joint)]
    );
    assert_eq!(graph.links(joint).unwrap().parent, Some(owner));
    graph.destroy_derived(owner).unwrap();
    assert_eq!(graph.destroy_frame(joint), missing);
    graph.destroy_base(owner).unwrap();
    assert_eq!(graph.destroy_frame(joint), missing);
    graph.assign_joint_singlemesh_target(joint, None).unwrap();
    graph.destroy_frame(joint).unwrap();
    assert_eq!(graph.storage_bytes().unwrap(), bytes);
}

#[test]
fn target_destruction_guards_pending_queue_and_dangling_duplicate_links() {
    let mut graph = I3dFrameGraph::default();
    let linked = graph.insert(I3dFrameState::dummy()).unwrap();
    let target = graph.insert(I3dFrameState::target()).unwrap();
    graph
        .register_target(
            target,
            I3dTargetState::from_parsed_fields(0, &[1, 1], &[linked]).unwrap(),
        )
        .unwrap();
    assert_eq!(
        graph.destroy(linked),
        Err(FrameError::UnsupportedDestruction(linked))
    );
    graph.destroy(target).unwrap();
    assert_eq!(graph.state(linked).unwrap().flags & 0x4000, 0);
    graph.destroy(linked).unwrap();
    let target = graph.insert(I3dFrameState::target()).unwrap();
    graph
        .register_target(target, I3dTargetState::default())
        .unwrap();
    graph.update_v(target).unwrap();
    assert_eq!(
        graph.destroy(target),
        Err(FrameError::UnsupportedDestruction(target))
    );
    assert_eq!(graph.target_updates.pending(), &[target]);
    assert!(graph.target_state(target).is_ok());
}

#[test]
fn unimplemented_registration_cleanup_rejects_before_any_graph_mutation() {
    for flag in [0x20000000, 0x8000, 0x400000, 0x80000000] {
        let mut graph = I3dFrameGraph::default();
        let parent = graph.insert(I3dFrameState::model()).unwrap();
        let child = graph.insert(I3dFrameState::dummy()).unwrap();
        graph.link_to(child, Some(parent)).unwrap();
        graph.node_mut(child).unwrap().state.flags |= flag;
        let links = graph.links(parent).unwrap();
        assert_eq!(
            graph.destroy(child),
            Err(FrameError::UnsupportedDestructionRegistrations(child, flag))
        );
        assert_eq!(graph.links(parent).unwrap(), links);
        assert_eq!(graph.links(child).unwrap().parent, Some(parent));
    }
}

#[test]
fn target_registration_retains_links_sets_membership_and_charges_storage() {
    let mut graph = I3dFrameGraph::default();
    let target = graph.insert(I3dFrameState::target()).unwrap();
    let linked = graph.insert(I3dFrameState::dummy()).unwrap();
    let before = graph.storage_bytes().unwrap();
    let state = I3dTargetState::from_parsed_fields(0, &[1, 1], &[linked]).unwrap();
    graph.register_target(target, state).unwrap();
    assert_eq!(
        graph.target_state(target).unwrap().frames(),
        [linked, linked]
    );
    assert_ne!(graph.state(linked).unwrap().flags & 0x4000, 0);
    assert!(graph.storage_bytes().unwrap() > before);
    assert_eq!(
        graph.register_target(linked, I3dTargetState::default()),
        Err(FrameError::NotTarget(linked))
    );
}

#[test]
fn target_zero_flags_flushes_world_after_root_dirty_clear_and_retains_storage() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let target = graph.insert(I3dFrameState::target()).unwrap();
    let linked = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.link_to(target, Some(root)).unwrap();
    graph.assign_position(target, [2., 3., 4.]).unwrap();
    graph
        .register_target(
            target,
            I3dTargetState::from_parsed_fields(0, &[1], &[linked]).unwrap(),
        )
        .unwrap();
    let before = graph.storage_bytes().unwrap();
    graph.update(root).unwrap();
    assert_eq!(graph.state(root).unwrap().flags & DIRTY, 0);
    assert_eq!(graph.state(target).unwrap().flags & DIRTY, 0);
    assert_ne!(graph.state(target).unwrap().flags & 0x20, 0);
    assert_eq!(
        graph.state(target).unwrap().world.elements[12..15],
        [2., 3., 4.]
    );
    assert!(graph.target_updates.pending().is_empty());
    assert!(!graph.target_updates.is_flushing());
    assert_eq!(graph.storage_bytes().unwrap(), before);
}

#[test]
fn deferred_target_failure_preserves_forward_prefix_and_poisoned_queue() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let linked = graph.insert(I3dFrameState::dummy()).unwrap();
    let mut targets = Vec::new();
    for flags in [0, 2, 0] {
        let target = graph.insert(I3dFrameState::target()).unwrap();
        graph.assign_position(target, [1., 2., 3.]).unwrap();
        graph
            .register_target(
                target,
                I3dTargetState::from_parsed_fields(flags, &[1], &[linked]).unwrap(),
            )
            .unwrap();
        graph.update_v(target).unwrap();
        targets.push(target);
    }
    let error = FrameError::UnsupportedTargetFlags(targets[1], 2);
    assert_eq!(graph.update(root), Err(error));
    assert_eq!(graph.state(root).unwrap().flags & DIRTY, 0);
    assert_ne!(graph.state(targets[0]).unwrap().flags & 0x20, 0);
    assert_ne!(graph.state(targets[1]).unwrap().flags & 0x20, 0);
    assert_eq!(graph.state(targets[2]).unwrap().flags & 0x20, 0);
    assert!(graph.target_updates.is_flushing());
    assert_eq!(graph.target_updates.pending(), targets);
    let root_state = *graph.state(root).unwrap();
    assert_eq!(graph.update(root), Err(error));
    assert_eq!(graph.update_v(targets[2]), Err(error));
    assert_eq!(*graph.state(root).unwrap(), root_state);
    assert_eq!(graph.target_updates.pending(), targets);
}

#[test]
fn target_update_v_checks_active_and_dirty_only_and_retains_duplicates() {
    let mut graph = I3dFrameGraph::default();
    let target = graph.insert(I3dFrameState::target()).unwrap();
    graph
        .register_target(target, I3dTargetState::default())
        .unwrap();
    graph.node_mut(target).unwrap().state.flags = 0x40000000;
    graph.update_v(target).unwrap();
    assert!(graph.target_updates.pending().is_empty());
    graph.node_mut(target).unwrap().state.flags = 1;
    graph.update_v(target).unwrap();
    assert!(graph.target_updates.pending().is_empty());
    graph.node_mut(target).unwrap().state.flags = 0x2001;
    graph.update_v(target).unwrap();
    graph.update_v(target).unwrap();
    assert_eq!(graph.target_updates.pending(), [target, target]);
}

#[test]
fn target_look_at_reentrant_update_drops_appended_queue_after_snapshot() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let linked = graph.insert(I3dFrameState::dummy()).unwrap();
    let target = graph.insert(I3dFrameState::target()).unwrap();
    graph.link_to(linked, Some(root)).unwrap();
    graph.link_to(target, Some(linked)).unwrap();
    graph.assign_position(target, [1., 0., 0.]).unwrap();
    graph
        .register_target(
            target,
            I3dTargetState::from_parsed_fields(1, &[1], &[linked]).unwrap(),
        )
        .unwrap();
    graph.update(root).unwrap();
    assert_eq!(
        graph.state(linked).unwrap().local.elements[8..11],
        [1., 0., 0.]
    );
    // Ordinary traversal and the Target callback both update this frame.
    // Its Target child appends while the deferred queue is already busy.
    assert_eq!(graph.state(linked).unwrap().update_count, 2);
    assert!(graph.target_updates.pending().is_empty());
    assert!(!graph.target_updates.is_flushing());
    assert!(graph.deferred_error.is_none());
}

#[test]
fn direction_world_uses_parent_inverse_and_reports_unavailable_backends() {
    let mut graph = I3dFrameGraph::default();
    let mut parent_state = I3dFrameState::model();
    parent_state.world.elements[0] = 2.;
    parent_state.world.elements[5] = 0.5;
    let parent = graph.insert(parent_state).unwrap();
    let child = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    graph.set_direction_world(child, [1., 0., 1.], 0.).unwrap();
    let state = graph.state(child).unwrap();
    assert_eq!(state.flags & 0x4000003c, 0x40000010);
    assert!(state.local.elements[8] < state.local.elements[10]);
    let isolated = graph.insert(I3dFrameState::dummy()).unwrap();
    let error = FrameError::TargetDirectionUnavailable(isolated);
    assert_eq!(
        graph.set_direction_world(isolated, [1., 0., 0.], 0.),
        Err(error)
    );
    assert_eq!(graph.world_matrix(isolated), Err(error));
    let roll_error = FrameError::TargetDirectionUnavailable(child);
    assert_eq!(
        graph.set_direction_world(child, [1., 0., 1.], 1.),
        Err(roll_error)
    );
    assert_eq!(graph.state(child).unwrap().flags & 0x4000003c, 0x40000010);
}

#[test]
fn assigned_tiny_rotation_reaches_local_matrix_without_clamping() {
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::dummy()).unwrap();
    let rotation = SQuat {
        wxyz: [0.5, 1e-16, 0.5, -1e-16],
    };
    graph.assign_rotation(key, rotation).unwrap();
    let assigned = graph.state(key).unwrap().rotation;
    assert!(assigned.wxyz[1] > 0. && assigned.wxyz[1] < 1e-12);
    assert!(assigned.wxyz[3] < 0. && assigned.wxyz[3] > -1e-12);
    graph.local_matrix(key).unwrap();
    let before = *graph.state(key).unwrap();
    assert_eq!(
        graph.assign_rotation(
            key,
            SQuat {
                wxyz: [1., 1e-20, 0., 0.]
            }
        ),
        Err(FrameError::NumericDomain("Normalize"))
    );
    assert_eq!(*graph.state(key).unwrap(), before);
}

#[test]
fn evaluated_rotation_preserves_sample_bits_without_second_normalization() {
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::dummy()).unwrap();
    let rotation = SQuat {
        wxyz: [0.5, -0.25, 0.125, -0.],
    };
    graph.node_mut(key).unwrap().state.flags = 0x1234ffff;
    graph.apply_evaluated_rotation(key, rotation).unwrap();
    assert_eq!(
        graph.state(key).unwrap().rotation.wxyz.map(f32::to_bits),
        rotation.wxyz.map(f32::to_bits)
    );
    assert_eq!(
        graph.state(key).unwrap().flags,
        (0x1234ffff & 0xfffffecb) | 0x40000008
    );
    let before = *graph.state(key).unwrap();
    assert_eq!(
        graph.apply_evaluated_rotation(
            key,
            SQuat {
                wxyz: [f32::NAN, 0., 0., 0.]
            }
        ),
        Err(FrameError::NumericDomain("evaluated rotation"))
    );
    assert_eq!(*graph.state(key).unwrap(), before);
}

#[test]
fn joint_matrix_stops_at_visual_and_reuses_cached_parent() {
    let mut graph = I3dFrameGraph::default();
    let visual = graph.insert(mesh([100., 0., 0.])).unwrap();
    let mut dummy_state = I3dFrameState::dummy();
    dummy_state.local.elements[12] = 10.;
    let dummy = graph.insert(dummy_state).unwrap();
    let parent = graph.insert(I3dFrameState::joint()).unwrap();
    let child = graph.insert(I3dFrameState::joint()).unwrap();
    graph.assign_position(parent, [2., 0., 0.]).unwrap();
    graph.assign_position(child, [3., 0., 0.]).unwrap();
    graph.link_to(dummy, Some(visual)).unwrap();
    graph.link_to(parent, Some(dummy)).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    assert_eq!(graph.get_joint_matrix(parent).unwrap().elements[12], 12.);
    graph.assign_position(dummy, [20., 0., 0.]).unwrap();
    // Native cached joint bypasses the modified ancestor and own local work.
    assert_eq!(graph.get_joint_matrix(child).unwrap().elements[12], 15.);
    assert_eq!(graph.state(visual).unwrap().flags & 0x14, 0);
    graph.update(parent).unwrap();
    assert_eq!(graph.get_joint_matrix(child).unwrap().elements[12], 25.);
    assert_eq!(graph.joint_state(parent).unwrap().flags & 0x10, 0);
}

#[test]
fn joint_matrix_early_valid_flag_cannot_hide_failed_computation() {
    let mut graph = I3dFrameGraph::default();
    let mut state = I3dFrameState::joint();
    state.flags = 0;
    state.rotation.wxyz[0] = f32::NAN;
    let joint = graph.insert(state).unwrap();
    let error = FrameError::NumericDomain("SetRot3");
    assert_eq!(graph.get_joint_matrix(joint), Err(error));
    assert_eq!(graph.joint_state(joint).unwrap().flags, 0x10);
    assert_eq!(graph.state(joint).unwrap().flags, 0x14);
    assert_eq!(graph.get_joint_matrix(joint), Err(error));
    graph
        .assign_rotation(
            joint,
            SQuat {
                wxyz: [1., 0., 0., 0.],
            },
        )
        .unwrap();
    assert_eq!(graph.get_joint_matrix(joint), Err(error));
    graph.update_v(joint).unwrap();
    assert_eq!(graph.get_joint_matrix(joint), Ok(SMatrix::identity()));

    let mut state = I3dFrameState::dummy();
    state.flags = 0x14;
    state.local.elements[0] = f32::MAX;
    let dummy = graph.insert(state).unwrap();
    graph.link_to(joint, Some(dummy)).unwrap();
    graph.assign_scale(joint, [2., 1., 1.]).unwrap();
    graph.update_v(joint).unwrap();
    let error = FrameError::NumericDomain("GetJointMatrix multiply");
    assert_eq!(graph.get_joint_matrix(joint), Err(error));
    assert_eq!(
        graph
            .joint_state(joint)
            .unwrap()
            .joint_matrix
            .unwrap()
            .elements[0],
        2.
    );
    assert_eq!(graph.get_joint_matrix(joint), Err(error));
}

#[test]
fn joint_hot_cache_copies_raw_bits_and_missing_storage_is_unavailable() {
    let mut graph = I3dFrameGraph::default();
    let mut cache = SMatrix::identity();
    cache.elements[0] = f32::from_bits(0x7fc01234);
    cache.elements[12] = -0.;
    let state = I3dJointState {
        flags: 0x10,
        joint_matrix: Some(cache),
        ..Default::default()
    };
    let joint = graph
        .insert_joint_state(I3dFrameState::joint(), state)
        .unwrap();
    let before = *graph.state(joint).unwrap();
    assert_eq!(
        graph
            .get_joint_matrix(joint)
            .unwrap()
            .elements
            .map(f32::to_bits),
        cache.elements.map(f32::to_bits)
    );
    assert_eq!(*graph.state(joint).unwrap(), before);
    let missing = graph
        .insert_joint_state(
            I3dFrameState::joint(),
            I3dJointState {
                flags: 0x10,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        graph.get_joint_matrix(missing),
        Err(FrameError::JointMatrixUnavailable(missing))
    );
}

#[test]
fn binding_uses_preorder_first_match_and_keeps_bounds_pending() {
    let mut graph = I3dFrameGraph::default();
    let target = graph
        .insert_singlemesh_binding(
            I3dFrameState::mesh(),
            SinglemeshInvalidationState { joints_changed: 7 },
            true,
        )
        .unwrap();
    let first = graph.insert(I3dFrameState::joint()).unwrap();
    let nested = graph.insert(mesh([0.; 3])).unwrap();
    let second = graph.insert(I3dFrameState::joint()).unwrap();
    graph
        .apply_joint_load_image_fields(second, SMatrix::identity(), 1)
        .unwrap();
    graph.link_to(nested, Some(target)).unwrap();
    graph.link_to(first, Some(target)).unwrap();
    graph.link_to(second, Some(nested)).unwrap();
    assert_eq!(graph.find_joint(target).unwrap(), vec![first, second]);
    let before = *graph.state(target).unwrap();
    assert_eq!(
        graph.d_build_binding(target),
        Ok(DBuildBindingOutcome::BoundVolumeUpdateRequired)
    );
    assert_eq!(
        graph.singlemesh_binding(target).unwrap().joints(),
        &[Some(first), Some(second)]
    );
    assert_eq!(*graph.state(target).unwrap(), before);
    assert_eq!(graph.joint_state(first).unwrap().singlemesh, Some(target));
    graph.remove_child(nested, second).unwrap();
    graph.d_build_binding(target).unwrap();
    assert_eq!(graph.joint_state(second).unwrap().singlemesh, None);

    let duplicate = graph.insert(I3dFrameState::joint()).unwrap();
    graph.link_to(duplicate, Some(target)).unwrap();
    graph.d_build_binding(target).unwrap();
    assert_eq!(
        graph.singlemesh_binding(target).unwrap().joints(),
        &[Some(duplicate), None]
    );
    assert_eq!(graph.joint_state(first).unwrap().singlemesh, None);
    assert_eq!(
        graph.d_build_binding(target),
        Err(FrameError::SinglemeshBindingUnavailable(target))
    );
    graph.update(target).unwrap();
}

#[test]
fn binding_empty_paths_and_search_limit_are_explicit() {
    let mut graph = I3dFrameGraph::default();
    for (present, expected) in [
        (false, DBuildBindingOutcome::NoMesh),
        (true, DBuildBindingOutcome::NoJoints),
    ] {
        let key = graph
            .insert_singlemesh_binding(
                I3dFrameState::mesh(),
                SinglemeshInvalidationState { joints_changed: 0 },
                present,
            )
            .unwrap();
        assert_eq!(graph.d_build_binding(key), Ok(expected));
    }
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let mut expected = Vec::new();
    for _ in 0..80 {
        let joint = graph.insert(I3dFrameState::joint()).unwrap();
        graph.link_to(joint, Some(root)).unwrap();
        expected.insert(0, joint);
    }
    expected.truncate(64);
    assert_eq!(graph.find_joint(root).unwrap(), expected);
    let bytes = graph.storage_bytes().unwrap();
    graph.find_joint(root).unwrap();
    assert_eq!(graph.storage_bytes().unwrap(), bytes);
}

#[test]
fn loaded_d_build_eagerly_caches_bounds_before_palette_work() {
    let mut graph = I3dFrameGraph::default();
    let target = graph
        .insert_singlemesh_binding(
            I3dFrameState::mesh(),
            SinglemeshInvalidationState { joints_changed: 23 },
            true,
        )
        .unwrap();
    assert_eq!(
        graph
            .singlemesh_binding(target)
            .unwrap()
            .bvol_joints_changed(),
        (-400_i32) as u32
    );
    let parent = graph.insert(I3dFrameState::joint()).unwrap();
    let child = graph.insert(I3dFrameState::joint()).unwrap();
    graph
        .apply_joint_load_image_fields(child, SMatrix::identity(), 1)
        .unwrap();
    graph.assign_position(parent, [2., 0., 0.]).unwrap();
    graph.assign_position(child, [3., 0., 0.]).unwrap();
    graph.link_to(parent, Some(target)).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    let bbox = SinglemeshBoundingBox {
        min: [-1.; 3],
        max: [1.; 3],
    };
    assert!(graph
        .d_build_loaded_singlemesh(target, SinglemeshBoundingBox::EMPTY, &[bbox; 2])
        .unwrap());
    assert_eq!(graph.joint_state(parent).unwrap().flags & 0x10, 0x10);
    assert_eq!(graph.joint_state(child).unwrap().flags & 0x10, 0x10);
    let volume = graph.singlemesh_bound_volume(target).unwrap();
    assert_eq!(volume.bbox.min, [1., -1., -1.]);
    assert_eq!(volume.bbox.max, [6., 1., 1.]);
    assert_eq!(
        graph
            .singlemesh_binding(target)
            .unwrap()
            .bvol_joints_changed(),
        23
    );
    assert_eq!(graph.state(target).unwrap().visual_flags & 0x60000, 0x20000);
    // The cached wrapper does not read a skin definition or rebuild links.
    graph
        .update_singlemesh_loaded_bounds_cached(target, bbox, &[])
        .unwrap();
    assert_eq!(graph.singlemesh_bound_volume(target).unwrap(), volume);
    graph.update_v(child).unwrap();
    assert_eq!(
        graph.singlemesh_bound_volume(target),
        Err(FrameError::SinglemeshBoundsUnavailable(target))
    );
    assert_eq!(
        graph
            .singlemesh_binding(target)
            .unwrap()
            .bvol_joints_changed(),
        23
    );
    assert_eq!(
        graph
            .singlemesh_invalidation_state(target)
            .unwrap()
            .joints_changed,
        24
    );
    // Counter copy and prior cache effects persist if the next definition
    // cannot provide every record. A stale volume is no longer exposed.
    assert_eq!(
        graph.update_singlemesh_loaded_bounds_cached(target, bbox, &[]),
        Err(FrameError::SinglemeshBoundsDefinitionTooShort(target))
    );
    assert_eq!(
        graph
            .singlemesh_binding(target)
            .unwrap()
            .bvol_joints_changed(),
        24
    );
    assert_eq!(
        graph.singlemesh_bound_volume(target),
        Err(FrameError::SinglemeshBoundsDefinitionTooShort(target))
    );
    // The native counter write preceded failure. Host admission must not
    // turn that equal counter into a successfully published stale volume.
    assert_eq!(
        graph.update_singlemesh_loaded_bounds_cached(target, bbox, &[bbox; 2]),
        Err(FrameError::SinglemeshBoundsDefinitionTooShort(target))
    );
    graph
        .update_singlemesh_loaded_bounds(target, SinglemeshBoundingBox::EMPTY, &[bbox; 2])
        .unwrap();
    assert_eq!(graph.singlemesh_bound_volume(target).unwrap(), volume);
}
#[test]
fn joint_update_invalidates_linked_singlemesh_and_only_cached_ancestors() {
    let mut graph = I3dFrameGraph::default();
    let far = graph.insert(I3dFrameState::model()).unwrap();
    let stop = graph.insert(I3dFrameState::dummy()).unwrap();
    let near = graph.insert(I3dFrameState::dummy()).unwrap();
    let target = graph
        .insert_singlemesh_invalidation_target(
            I3dFrameState::mesh(),
            SinglemeshInvalidationState {
                joints_changed: u32::MAX,
            },
        )
        .unwrap();
    graph.link_to(stop, Some(far)).unwrap();
    graph.link_to(near, Some(stop)).unwrap();
    graph.link_to(target, Some(near)).unwrap();
    for key in [far, near, target] {
        graph.node_mut(key).unwrap().state.flags = 0x175;
    }
    graph.node_mut(stop).unwrap().state.flags = 0x135;
    graph.node_mut(target).unwrap().state.visual_flags = 0xffffffff;
    let joint = graph.insert(I3dFrameState::joint()).unwrap();
    graph
        .assign_joint_singlemesh_target(joint, Some(target))
        .unwrap();
    graph.node_mut(joint).unwrap().joint.as_mut().unwrap().flags = u32::MAX;
    let own_frame_flags = graph.state(joint).unwrap().flags;
    graph.update_v(joint).unwrap();
    assert_eq!(graph.joint_state(joint).unwrap().flags, 0xffffffe3);
    assert_eq!(graph.state(joint).unwrap().flags, own_frame_flags);
    assert_eq!(
        graph
            .singlemesh_invalidation_state(target)
            .unwrap()
            .joints_changed,
        0
    );
    assert_eq!(graph.state(target).unwrap().visual_flags, 0xfff9ffff);
    assert_eq!(graph.state(target).unwrap().flags, 0x40000035);
    assert_eq!(graph.state(near).unwrap().flags, 0x35);
    assert_eq!(graph.state(stop).unwrap().flags, 0x135);
    assert_eq!(graph.state(far).unwrap().flags, 0x175);
    assert_eq!(
        graph.update_v(target),
        Err(FrameError::UnsupportedSinglemeshUpdate(target))
    );
    assert_eq!(
        graph.update(target),
        Err(FrameError::UnsupportedSinglemeshUpdate(target))
    );
}

#[test]
fn inherited_joint_change_does_not_invalidate_singlemesh_vertices() {
    let mut graph = I3dFrameGraph::default();
    let target = graph
        .insert_singlemesh_invalidation_target(
            I3dFrameState::mesh(),
            SinglemeshInvalidationState { joints_changed: 7 },
        )
        .unwrap();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let joint = graph.insert(I3dFrameState::joint()).unwrap();
    graph.link_to(joint, Some(parent)).unwrap();
    graph
        .assign_joint_singlemesh_target(joint, Some(target))
        .unwrap();
    graph.node_mut(joint).unwrap().state.flags = 0x3d;
    graph.node_mut(joint).unwrap().joint.as_mut().unwrap().flags = 0x1f;
    let target_before = *graph.state(target).unwrap();
    graph.update(parent).unwrap();
    assert_eq!(graph.joint_state(joint).unwrap().flags, 3);
    assert_eq!(graph.state(joint).unwrap().flags & DIRTY, 0);
    assert_eq!(
        graph
            .singlemesh_invalidation_state(target)
            .unwrap()
            .joints_changed,
        7
    );
    assert_eq!(*graph.state(target).unwrap(), target_before);
    assert_eq!(
        graph.assign_joint_singlemesh_target(joint, Some(parent)),
        Err(FrameError::InvalidSinglemeshTarget(parent))
    );
    assert_eq!(graph.joint_state(joint).unwrap().singlemesh, Some(target));
}

fn mesh(position: [f32; 3]) -> I3dFrameState {
    I3dFrameState::source_mesh(
        position,
        [1.; 3],
        SQuat {
            wxyz: [1., 0., 0., 0.],
        },
    )
}
#[test]
fn row_scaling_retains_earlier_stores_before_an_unavailable_product() {
    let mut graph = I3dFrameGraph::default();
    let mut state = mesh([0.; 3]);
    state.flags = 0x18;
    state.local.elements[0] = 2.;
    state.local.elements[1] = f32::MIN_POSITIVE;
    state.scale = [0.5, 1., 1.];
    let key = graph.insert(state).unwrap();
    assert_eq!(
        graph.local_matrix(key),
        Err(FrameError::NumericDomain("local row scaling"))
    );
    assert_eq!(graph.state(key).unwrap().local.elements[0], 1.);
    assert_eq!(
        graph.state(key).unwrap().local.elements[1],
        f32::MIN_POSITIVE
    );
    assert_eq!(graph.state(key).unwrap().flags, 0x1c);
    assert_eq!(
        graph.world_matrix(key),
        Err(FrameError::NumericDomain("local row scaling"))
    );
    assert_eq!(graph.state(key).unwrap().local.elements[0], 1.);
}
#[test]
fn small_srt_and_quaternion_spills_are_available_but_overflow_is_guarded() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let mut state = mesh([1e-20, 0., 0.]);
    state.scale = [1e-20; 3];
    let child = graph.insert(state).unwrap();
    graph.link_to(child, Some(root)).unwrap();
    let world = graph.world_matrix(child).unwrap();
    assert_eq!(world.elements[0], 1e-20);
    assert_eq!(world.elements[12], 1e-20);
    let mut state = mesh([0.; 3]);
    state.rotation.wxyz = [0.5, 1e-23, 0., 0.];
    let tiny = graph.insert(state).unwrap();
    let matrix = graph.local_matrix(tiny).unwrap();
    assert_eq!(matrix.elements[6], -1e-23);
    assert_eq!(matrix.elements[9], 1e-23);
    state.rotation.wxyz = [0.5, f32::MAX, 0., 0.];
    let key = graph.insert(state).unwrap();
    assert_eq!(
        graph.local_matrix(key),
        Err(FrameError::NumericDomain("SetRot3"))
    );
    assert_eq!(graph.state(key).unwrap().local, state.local);
    assert_eq!(graph.state(key).unwrap().flags, state.flags | 0x14);
    assert_eq!(
        graph.world_matrix(key),
        Err(FrameError::NumericDomain("SetRot3"))
    );
}
#[test]
fn common_image_fields_are_raw_stores_after_linking() {
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::mesh()).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    graph.node_mut(child).unwrap().state.flags |= 0x20000080;
    let position = [f32::from_bits(0x80000000), f32::from_bits(0x7fc01234), 7.];
    let rotation = SQuat {
        wxyz: [2., -3., 4., -0.],
    };
    graph
        .apply_common_load_image_fields(child, position, [-2., 0., 3.], rotation, 0x80)
        .unwrap();
    let state = graph.state(child).unwrap();
    assert_eq!(
        state.local.elements[12..15]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        position.map(f32::to_bits)
    );
    assert_eq!(state.scale, [-2., 0., 3.]);
    assert_eq!(
        state.rotation.wxyz.map(f32::to_bits),
        rotation.wxyz.map(f32::to_bits)
    );
    assert_eq!(state.flags, 0x60000088);
    assert_eq!(graph.links(child).unwrap().parent, Some(parent));
    assert_eq!(state.world, SMatrix::identity());
}
#[test]
fn dummy_virtual_update_has_its_own_flags_and_clean_update_discards_bounds() {
    let mut graph = I3dFrameGraph::default();
    let mut state = I3dFrameState::dummy();
    state.flags = 0x140;
    state.dummy_flags = 0x31;
    state.visual_flags = u32::MAX;
    let key = graph.insert(state).unwrap();
    graph.update_v(key).unwrap();
    assert_eq!(graph.state(key).unwrap().dummy_flags, 0x31);
    graph.update(key).unwrap();
    assert_eq!(graph.state(key).unwrap().flags, 0);
    assert_eq!(graph.state(key).unwrap().update_count, 0);
    graph.mark_loaded_root(key).unwrap();
    assert_eq!(graph.state(key).unwrap().dummy_flags, 0x21);
    assert_eq!(graph.state(key).unwrap().visual_flags, u32::MAX);
    assert_eq!(graph.state(key).unwrap().update_count, 1);
    assert_eq!(graph.state(key).unwrap().flags, 0);
}
#[test]
fn bound_invalidation_stops_at_first_clean_ancestor() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let middle = graph.insert(I3dFrameState::dummy()).unwrap();
    let leaf = graph.insert(I3dFrameState::mesh()).unwrap();
    graph.link_to(middle, Some(root)).unwrap();
    graph.link_to(leaf, Some(middle)).unwrap();
    graph.node_mut(root).unwrap().state.flags = 0x140;
    graph.node_mut(middle).unwrap().state.flags = 0x100;
    graph.node_mut(leaf).unwrap().state.flags = 0x140;
    graph.discard_hr_bound_vol(leaf).unwrap();
    assert_eq!(graph.state(leaf).unwrap().flags, 0);
    assert_eq!(graph.state(middle).unwrap().flags, 0x100);
    assert_eq!(graph.state(root).unwrap().flags, 0x140);
    graph.node_mut(middle).unwrap().state.flags |= 0x40;
    graph.discard_hr_bound_vol(leaf).unwrap();
    assert_eq!(graph.state(middle).unwrap().flags, 0);
    assert_eq!(graph.state(root).unwrap().flags, 0);
}
#[test]
fn world_preserving_reparent_detach_and_locked_position_follow_native_rules() {
    for locked in [false, true] {
        let mut graph = I3dFrameGraph::default();
        let a = graph.insert(mesh([10., 0., 0.])).unwrap();
        let b = graph.insert(mesh([20., 0., 0.])).unwrap();
        let mut state = mesh([3., 0., 0.]);
        if locked {
            state.flags |= 0x80;
        }
        let child = graph.insert(state).unwrap();
        graph.link_to(child, Some(a)).unwrap();
        assert_eq!(graph.world_matrix(child).unwrap().elements[12], 13.);
        assert_eq!(graph.link_to_with_flags(child, Some(b), 1), Ok(0));
        assert_eq!(graph.links(child).unwrap().parent, Some(b));
        assert_eq!(
            graph.state(child).unwrap().local.elements[12],
            if locked { 3. } else { -7. }
        );
        assert_eq!(
            graph.world_matrix(child).unwrap().elements[12],
            if locked { 23. } else { 13. }
        );
        graph.link_to_with_flags(child, None, 1).unwrap();
        assert_eq!(
            graph.world_matrix(child).unwrap().elements[12],
            if locked { 3. } else { 13. }
        );
    }
}
#[test]
fn relink_errors_preserve_native_prefix_writes_and_mark_caches_unavailable() {
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(mesh([10., 0., 0.])).unwrap();
    let mut state = mesh([3., 0., 0.]);
    state.flags = 0x30;
    state.world.elements[12] = 7.;
    state.local.elements[1] = f32::NAN;
    let child = graph.insert(state).unwrap();
    assert_eq!(
        graph.link_to_with_flags(child, Some(parent), 2),
        Err(FrameError::UnsupportedLinkFlags(2))
    );
    assert_eq!(graph.links(child).unwrap().parent, None);
    assert_eq!(
        graph.link_to_with_flags(child, Some(parent), 1),
        Err(FrameError::QuaternionFromMatrixUnavailable)
    );
    assert_eq!(graph.links(child).unwrap().parent, Some(parent));
    assert_eq!(graph.state(child).unwrap().local.elements[12], -3.);
    assert_eq!(graph.state(child).unwrap().scale, [1.; 3]);
    assert_eq!(graph.state(child).unwrap().flags, 0x40000010);
    assert_eq!(
        graph.world_matrix(child),
        Err(FrameError::QuaternionFromMatrixUnavailable)
    );
}
#[test]
fn singular_parent_uses_native_inverse_identity_fallback() {
    let mut graph = I3dFrameGraph::default();
    let mut state = mesh([10., 0., 0.]);
    state.flags = 0x1c;
    for i in [0, 5, 10] {
        state.local.elements[i] = 0.;
    }
    let parent = graph.insert(state).unwrap();
    let child = graph.insert(mesh([3., 0., 0.])).unwrap();
    assert_eq!(graph.link_to_with_flags(child, Some(parent), 1), Ok(0));
    assert_eq!(graph.state(child).unwrap().local.elements[12], 3.);
    assert_eq!(graph.world_matrix(child).unwrap().elements[12], 10.);
}
#[test]
fn parent_changes_stay_cached_until_update_then_repeated_reads_are_clean() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(mesh([1., 0., 0.])).unwrap();
    graph.link_to(child, Some(root)).unwrap();
    graph.update(root).unwrap();
    assert_eq!(graph.world_matrix(child).unwrap().elements[12], 1.);
    graph.assign_position(root, [10., 0., 0.]).unwrap();
    assert_eq!(graph.world_matrix(child).unwrap().elements[12], 1.);
    graph.update(root).unwrap();
    assert_eq!(graph.world_matrix(child).unwrap().elements[12], 11.);
    assert_eq!(
        (
            graph.state(root).unwrap().update_count,
            graph.state(child).unwrap().update_count
        ),
        (2, 2)
    );
    let state = *graph.state(child).unwrap();
    graph.world_matrix(child).unwrap();
    assert_eq!(*graph.state(child).unwrap(), state);
}
#[test]
fn native_head_order_and_remove_child_do_not_invent_matrix_invalidation() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let a = graph.insert(mesh([1., 0., 0.])).unwrap();
    let b = graph.insert(mesh([2., 0., 0.])).unwrap();
    graph.link_to(a, Some(root)).unwrap();
    graph.link_to(b, Some(root)).unwrap();
    assert_eq!(graph.links(root).unwrap().child, Some(b));
    assert_eq!(graph.links(b).unwrap().next, Some(a));
    assert_eq!(graph.links(a).unwrap().previous, Some(b));
    graph.assign_position(root, [10., 0., 0.]).unwrap();
    graph.update(root).unwrap();
    assert_eq!(graph.world_matrix(a).unwrap().elements[12], 11.);
    graph.remove_child(root, a).unwrap();
    assert_eq!(graph.links(a).unwrap().parent, None);
    assert_eq!(graph.world_matrix(a).unwrap().elements[12], 11.);
    graph.update_w_matrix_proc(a).unwrap();
    assert_eq!(graph.world_matrix(a).unwrap().elements[12], 1.);
    graph.link_to(a, Some(root)).unwrap();
    assert_eq!(graph.world_matrix(a).unwrap().elements[12], 11.);
    let root_links = graph.links(root).unwrap();
    assert_eq!(graph.link_to(root, Some(a)), Err(FrameError::Cycle));
    assert_eq!(graph.links(root).unwrap(), root_links);
}
#[test]
fn equal_and_signed_zero_position_writes_invalidate_but_lock_suppresses() {
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(mesh([0.; 3])).unwrap();
    graph.world_matrix(key).unwrap();
    graph.assign_position(key, [-0., 0., -0.]).unwrap();
    assert_eq!(
        graph.state(key).unwrap().local.elements[12].to_bits(),
        0x80000000
    );
    assert_eq!(graph.state(key).unwrap().flags & 0x20, 0);
    assert_ne!(graph.state(key).unwrap().flags & 0x40000000, 0);
    let mut state = mesh([1., 2., 3.]);
    state.flags |= 0x80;
    let locked = graph.insert(state).unwrap();
    graph.assign_position(locked, [9.; 3]).unwrap();
    assert_eq!(*graph.state(locked).unwrap(), state);
}
#[test]
fn admitted_matrix_rotation_is_stored_before_cache_flags_and_scaling() {
    for setter in [false, true] {
        let mut graph = I3dFrameGraph::default();
        let mut state = mesh([10., 20., 30.]);
        state.flags = 0x10;
        state.local.elements[0] = 2.;
        state.local.elements[5] = 0.5;
        state.local.elements[10] = -4.;
        state.rotation.wxyz = [0., 1., 0., 0.];
        state.scale = [3., 4., 5.];
        let key = graph.insert(state).unwrap();
        if setter {
            graph.assign_scale(key, [3., 4., 5.]).unwrap();
            assert_eq!(graph.state(key).unwrap().flags, 0x40000008);
            assert_eq!(graph.state(key).unwrap().local, state.local);
        }
        graph.update_matrix(key).unwrap();
        let got = *graph.state(key).unwrap();
        assert_eq!(
            got.rotation.wxyz.map(f32::to_bits),
            [1.0f32.to_bits(), 0, 0, 0]
        );
        let expected_diagonal = if setter { [3., 4., 5.] } else { [6., 2., -20.] };
        assert_eq!(
            [
                got.local.elements[0],
                got.local.elements[5],
                got.local.elements[10]
            ],
            expected_diagonal
        );
        assert_eq!(&got.local.elements[12..15], &[10., 20., 30.]);
        assert_eq!(got.flags, if setter { 0x4000001c } else { 0x1c });
        graph.update_matrix(key).unwrap();
        assert_eq!(*graph.state(key).unwrap(), got);
    }
}

#[test]
fn missing_axis_quaternion_reaches_frame_scale_and_world_cache_consumers() {
    for setter in [false, true] {
        let mut graph = I3dFrameGraph::default();
        let mut state = mesh([10., 20., 30.]);
        state.flags = 0x10;
        state.local.elements[0] = 0.;
        state.rotation.wxyz = [0., 1., 0., 0.];
        state.scale = [2., 3., 4.];
        let key = graph.insert(state).unwrap();
        if setter {
            graph.assign_scale(key, [2., 3., 4.]).unwrap();
            assert_eq!(graph.state(key).unwrap().flags, 0x40000008);
        }
        let local = graph.local_matrix(key).unwrap();
        assert_eq!(
            graph.state(key).unwrap().rotation.wxyz.map(f32::to_bits),
            [1f32.to_bits(), 0, 0, 0]
        );
        assert_eq!(
            [local.elements[0], local.elements[5], local.elements[10]],
            if setter { [2., 3., 4.] } else { [0., 3., 4.] }
        );
        assert_eq!(&local.elements[12..15], &[10., 20., 30.]);
        assert_eq!(graph.world_matrix(key).unwrap(), local);
        let stable = *graph.state(key).unwrap();
        assert_eq!(graph.world_matrix(key).unwrap(), local);
        assert_eq!(*graph.state(key).unwrap(), stable);
    }
}

#[test]
fn numeric_matrix_quaternion_failure_keeps_prior_scale_store_and_flag_order() {
    let mut graph = I3dFrameGraph::default();
    let mut state = mesh([0.; 3]);
    state.flags = 0x10;
    state.local.elements[0] = f32::from_bits(1);
    let key = graph.insert(state).unwrap();
    assert_eq!(
        graph.assign_scale(key, [2., 3., 4.]),
        Err(FrameError::QuaternionFromMatrixUnavailable)
    );
    assert_eq!(graph.state(key).unwrap().scale, [2., 3., 4.]);
    assert_eq!(graph.state(key).unwrap().flags, 0x10);
    assert_eq!(
        graph.update_matrix(key),
        Err(FrameError::QuaternionFromMatrixUnavailable)
    );
    assert_eq!(graph.state(key).unwrap().flags, 0x10);
    for flags in [0x30, 0x34] {
        let mut cached = mesh([0.; 3]);
        cached.flags = flags;
        cached.local.elements[0] = f32::from_bits(1);
        let key = graph.insert(cached).unwrap();
        assert!(graph.world_matrix(key).is_ok());
        assert_eq!(
            graph.assign_scale(key, [2., 3., 4.]),
            Err(FrameError::QuaternionFromMatrixUnavailable)
        );
        assert_eq!(graph.state(key).unwrap().flags, flags);
        assert_eq!(graph.state(key).unwrap().scale, [2., 3., 4.]);
        assert_eq!(
            graph.world_matrix(key),
            Err(FrameError::QuaternionFromMatrixUnavailable)
        );
        assert_eq!(
            graph.local_matrix(key),
            Err(FrameError::QuaternionFromMatrixUnavailable)
        );
        graph
            .assign_rotation(
                key,
                SQuat {
                    wxyz: [1., 0., 0., 0.],
                },
            )
            .unwrap();
        assert!(graph.world_matrix(key).is_ok());
    }
    let mut bad = mesh([0.; 3]);
    bad.rotation.wxyz[0] = f32::NAN;
    let key = graph.insert(bad).unwrap();
    assert_eq!(
        graph.update_matrix(key),
        Err(FrameError::NumericDomain("SetRot3"))
    );
    assert_eq!(graph.state(key).unwrap().flags & 0x14, 0x14);
    assert_eq!(
        graph.local_matrix(key),
        Err(FrameError::NumericDomain("SetRot3"))
    );
    graph
        .assign_rotation(
            key,
            SQuat {
                wxyz: [1., 0., 0., 0.],
            },
        )
        .unwrap();
    assert!(graph.local_matrix(key).is_ok());
    let mut state = I3dFrameState::model();
    state.scale = [f32::MAX; 3];
    let huge = graph.insert(state).unwrap();
    assert!(graph.update_w_matrix_proc(huge).is_err());
    assert!(graph.world_matrix(huge).is_err());
    graph.assign_scale(huge, [1.; 3]).unwrap();
    assert!(graph.world_matrix(huge).is_ok());
}
#[test]
fn nonunit_source_quaternion_and_world_scale_follow_native_order() {
    let mut graph = I3dFrameGraph::default();
    let mut state = mesh([1., 2., 3.]);
    state.rotation.wxyz = [1.25, 2., 3., 4.];
    state.scale = [100_000_000., -100_000_000., 1.];
    state.local.elements[3] = 7.;
    let key = graph.insert(state).unwrap();
    graph.update_w_matrix_proc(key).unwrap();
    let got = graph.state(key).unwrap();
    assert_eq!(got.local.elements[0], 100_000_000.);
    assert_eq!(got.local.elements[5], -100_000_000.);
    assert_eq!(got.local.elements[10], 1.);
    assert_eq!(got.local.elements[3], 7.);
    assert_eq!(got.world.elements[12..15], [1., 2., 3.]);
    assert_eq!(got.world_scale.to_bits(), 0);
}
#[test]
fn deep_valid_tree_uses_precharged_traversal_storage_without_recursion_budget() {
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    let mut last = root;
    for _ in 0..512 {
        let key = graph.insert(mesh([1., 0., 0.])).unwrap();
        graph.link_to(key, Some(last)).unwrap();
        last = key;
    }
    let bytes = graph.storage_bytes().unwrap();
    graph.update(root).unwrap();
    assert_eq!(graph.world_matrix(last).unwrap().elements[12], 512.);
    assert_eq!(graph.storage_bytes().unwrap(), bytes);
}
#[test]
fn ctor_word_matches_1a7f0() {
    // RVA 0x1a7f0: UPDATE|WMAT|MAT|QUAT|ROT|ON + identity pose + count 0.
    assert_eq!(I3dFrameState::ctor_flags(), 0x4000_003d);
    for s in [
        I3dFrameState::model(),
        I3dFrameState::dummy(),
        I3dFrameState::joint(),
        I3dFrameState::target(),
    ] {
        assert_eq!(s.flags, 0x4000_003d);
        assert_eq!(s.scale, [1.0, 1.0, 1.0]);
        assert_eq!(s.world_scale, 1.0);
        assert_eq!(s.update_count, 0);
        assert_eq!(s.render_number, u32::MAX);
        assert_eq!(s.local, SMatrix::identity());
        assert_eq!(s.world, SMatrix::identity());
    }
}
#[test]
fn ctor_residue_is_poison_free() {
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.links(key).unwrap(), FrameLinks::default());
    assert!(graph.local_matrix(key).is_ok());
    assert!(graph.world_matrix(key).is_ok());
}
#[test]
fn add_child_prepends_and_clears_parent_valid_bits() {
    // RVA 0x1bea0: 0x140 cleared first, empty stores 1, prepend + count++.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let first = graph.insert(I3dFrameState::dummy()).unwrap();
    let second = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.node_mut(parent).unwrap().state.flags |= 0x140;
    assert_eq!(graph.add_child(parent, first).unwrap(), first);
    assert_eq!(graph.links(parent).unwrap().child, Some(first));
    assert_eq!(graph.links(parent).unwrap().child_count, 1);
    assert_eq!(graph.add_child(parent, second).unwrap(), second);
    // Prepend: second is head, first follows.
    assert_eq!(graph.links(parent).unwrap().child, Some(second));
    assert_eq!(graph.links(second).unwrap().next, Some(first));
    assert_eq!(graph.links(first).unwrap().previous, Some(second));
    assert_eq!(graph.links(first).unwrap().next, None);
    assert_eq!(graph.links(parent).unwrap().child_count, 2);
    assert_eq!(graph.state(parent).unwrap().flags & 0x140, 0);
    // Child flags untouched; return identity.
    assert_eq!(graph.state(second).unwrap().flags, 0x4000_003d);
    assert!(graph.add_child(parent, FrameKey(999)).is_err());
    // Rejected intake leaves prior links intact.
    assert_eq!(graph.links(parent).unwrap().child_count, 2);
}
#[test]
fn child_at_signed_bounds_and_head_order() {
    // RVA 0x1bfd0: signed index, 0 = head; negative/over-range -> None.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let a = graph.insert(I3dFrameState::dummy()).unwrap();
    let b = graph.insert(I3dFrameState::dummy()).unwrap();
    let c = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.add_child(parent, a).unwrap();
    graph.add_child(parent, b).unwrap();
    graph.add_child(parent, c).unwrap();
    assert_eq!(graph.child_at(parent, 0).unwrap(), Some(c));
    assert_eq!(graph.child_at(parent, 1).unwrap(), Some(b));
    assert_eq!(graph.child_at(parent, 2).unwrap(), Some(a));
    assert_eq!(graph.child_at(parent, 3).unwrap(), None);
    assert_eq!(graph.child_at(parent, -1).unwrap(), None);
    assert_eq!(graph.child_at(parent, i32::MAX).unwrap(), None);
    // `jge` is signed: a count of 2^31 or more reads as negative, so
    // even index 0 takes the NULL path although the list has a head.
    graph.node_mut(parent).unwrap().links.child_count = 0x8000_0001;
    assert_eq!(graph.child_at(parent, 0).unwrap(), None);
    assert_eq!(graph.child_at(parent, -1).unwrap(), None);
}
#[test]
fn enum_frames_preorder_cancel_skip_and_order() {
    // RVA 0x1c2a0: child-subtree preorder, self never visited, CANCEL wins.
    let mut graph = I3dFrameGraph::default();
    let root = graph.insert(I3dFrameState::model()).unwrap();
    // Empty root: OK with zero visits.
    let mut visits = Vec::new();
    assert_eq!(
        graph
            .enum_frames(root, |k| {
                visits.push(k);
                Ok(0)
            })
            .unwrap(),
        0
    );
    assert!(visits.is_empty());
    // Tree: root -> [c2(head), c1]; c1 -> [g0].
    let c0 = graph.insert(I3dFrameState::dummy()).unwrap();
    let c1 = graph.insert(I3dFrameState::dummy()).unwrap();
    let c2 = graph.insert(I3dFrameState::dummy()).unwrap();
    let g0 = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.add_child(root, c0).unwrap();
    graph.add_child(root, c1).unwrap();
    graph.add_child(root, c2).unwrap();
    graph.add_child(c1, g0).unwrap();
    let mut visits = Vec::new();
    assert_eq!(
        graph
            .enum_frames(root, |k| {
                visits.push(k);
                Ok(0)
            })
            .unwrap(),
        0
    );
    assert_eq!(visits, vec![c2, c1, g0, c0]);
    // CANCEL at c1 stops the walk with the CANCELED word.
    let mut visits = Vec::new();
    assert_eq!(
        graph
            .enum_frames(root, |k| {
                visits.push(k);
                if k == c1 {
                    return Ok(0x8000_000d);
                }
                Ok(0)
            })
            .unwrap(),
        0x8000_000d
    );
    assert_eq!(visits, vec![c2, c1]);
    // SKIPCHILDREN skips descendants but continues siblings.
    let mut visits = Vec::new();
    assert_eq!(
        graph
            .enum_frames(root, |k| {
                visits.push(k);
                if k == c1 {
                    return Ok(1);
                }
                Ok(0)
            })
            .unwrap(),
        0
    );
    assert_eq!(visits, vec![c2, c1, c0]);
    // Delete-during-visit is structural, not exercised: the children Vec
    // is collected before visiting and dead keys are skipped by liveness
    // check, but the FnMut(FrameKey) visitor cannot mutate the graph, so
    // the liveness skip is a defensive projection of the native
    // destroyed-guard, not an executed path here.
    let mut visits = Vec::new();
    assert_eq!(
        graph
            .enum_frames(root, |k| {
                visits.push(k);
                Ok(0)
            })
            .unwrap(),
        0
    );
    assert_eq!(visits.len(), 4);
    // Traversal leaves caches usable.
    assert!(graph.local_matrix(root).is_ok());
}
#[test]
fn set_direction_stores_bit_exact_product_with_set_rot_flags() {
    // RVA 0x1ab50: engine-SetRot store, no second normalization.
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.set_direction(key, [1., 0., 0.], 0.).unwrap();
    assert_eq!(
        graph.state(key).unwrap().rotation.wxyz.map(f32::to_bits),
        [0x3f3504f4, 0, 0xbf3504f4, 0]
    );
    assert_eq!(graph.state(key).unwrap().flags & 0x4000003c, 0x40000008);
    // Unavailable construction retains old stores and poisons both caches.
    let before = *graph.state(key).unwrap();
    let error = FrameError::NumericDomain("frame SetDir");
    assert_eq!(graph.set_direction(key, [f32::NAN, 0., 0.], 0.), Err(error));
    assert_eq!(graph.state(key).unwrap().rotation, before.rotation);
    assert_eq!(graph.state(key).unwrap().flags, before.flags);
    // Errors persist on the node until a successful recompute heals them.
    assert_eq!(graph.node(key).unwrap().local_error, Some(error));
    assert_eq!(graph.node(key).unwrap().world_error, Some(error));
}
#[test]
fn set_world_position_splits_parent_inverse_and_honors_lock() {
    // RVA 0x1b160: parentless direct, parented inverse-point, lock 0x80.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.assign_position(parent, [10., 0., 0.]).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    graph.set_world_position(child, [14., 1., 2.]).unwrap();
    assert_eq!(
        graph.state(child).unwrap().local.elements[12..15],
        [4., 1., 2.]
    );
    assert_eq!(graph.state(child).unwrap().flags & 0x40000120, 0x40000000);
    // Position lock suppresses the store but still succeeds.
    graph.node_mut(child).unwrap().state.flags |= 0x80;
    graph.set_world_position(child, [0., 0., 0.]).unwrap();
    assert_eq!(
        graph.state(child).unwrap().local.elements[12..15],
        [4., 1., 2.]
    );
    // Parentless frames copy through SetPos, preserving signed zero.
    let solo = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.set_world_position(solo, [-0., 1., 2.]).unwrap();
    let t = &graph.state(solo).unwrap().local.elements[12..15];
    assert_eq!(
        [t[0].to_bits(), t[1].to_bits(), t[2].to_bits()],
        [-0_f32, 1., 2.].map(f32::to_bits)
    );
    // A singular parent uses the identity fallback: local equals world.
    let singular = graph.insert(I3dFrameState::model()).unwrap();
    let leaf = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.assign_scale(singular, [0., 0., 0.]).unwrap();
    graph.link_to(leaf, Some(singular)).unwrap();
    graph.set_world_position(leaf, [5., 6., 7.]).unwrap();
    assert_eq!(
        graph.state(leaf).unwrap().local.elements[12..15],
        [5., 6., 7.]
    );
    // A rejected transform retains stores and poisons both caches.
    let error = FrameError::NumericDomain("SetWorldPos transform");
    assert_eq!(
        graph.set_world_position(leaf, [f32::NAN, 0., 0.]),
        Err(error)
    );
    assert_eq!(
        graph.state(leaf).unwrap().local.elements[12..15],
        [5., 6., 7.]
    );
    assert_eq!(graph.node(leaf).unwrap().local_error, Some(error));
    assert_eq!(graph.node(leaf).unwrap().world_error, Some(error));
}
#[test]
fn set_world_position_direction_ignores_caller_position_under_parent() {
    // RVA 0x1b230: caller position dead under a parent (original bug).
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let first = graph.insert(I3dFrameState::dummy()).unwrap();
    let second = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.link_to(first, Some(parent)).unwrap();
    graph.link_to(second, Some(parent)).unwrap();
    graph.set_direction_world(first, [1., 0., 1.], 0.).unwrap();
    graph
        .set_world_position_direction(second, [9., 9., 9.], [1., 0., 1.], 0.)
        .unwrap();
    assert_eq!(
        graph.state(second).unwrap().local.elements,
        graph.state(first).unwrap().local.elements
    );
    assert_eq!(graph.state(second).unwrap().flags & 0x4000003c, 0x40000010);
    // Translated parent: caller position stays dead.
    graph.assign_position(parent, [10., 0., 0.]).unwrap();
    let moved = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.link_to(moved, Some(parent)).unwrap();
    graph
        .set_world_position_direction(moved, [9., 9., 9.], [0., 0., 1.], 0.)
        .unwrap();
    assert_eq!(
        graph.state(moved).unwrap().local.elements[12..15],
        [-10., 0., 0.]
    );
    assert_eq!(graph.state(moved).unwrap().local.elements[10], 1.);
    assert_eq!(graph.state(moved).unwrap().local.elements[5], 1.);
    // Above-threshold roll is unavailable and poisons both caches.
    let error = FrameError::TargetDirectionUnavailable(moved);
    assert_eq!(
        graph.set_world_position_direction(moved, [0., 0., 0.], [0., 0., 1.], 1.),
        Err(error)
    );
    assert_eq!(graph.node(moved).unwrap().local_error, Some(error));
    assert_eq!(graph.node(moved).unwrap().world_error, Some(error));
    // Parentless order is SetDir then SetPos, both effective.
    let solo = graph.insert(I3dFrameState::dummy()).unwrap();
    graph
        .set_world_position_direction(solo, [1., 2., 3.], [1., 0., 0.], 0.)
        .unwrap();
    assert_eq!(
        graph.state(solo).unwrap().rotation.wxyz.map(f32::to_bits),
        [0x3f3504f4, 0, 0xbf3504f4, 0]
    );
    assert_eq!(
        graph.state(solo).unwrap().local.elements[12..15],
        [1., 2., 3.]
    );
    assert_eq!(graph.state(solo).unwrap().flags & 0x4000003c, 0x40000008);
    // Parentless direction failure skips SetPos and poisons both caches.
    let bad = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.assign_position(bad, [7., 8., 9.]).unwrap();
    let dir_error = FrameError::NumericDomain("frame SetDir");
    assert_eq!(
        graph.set_world_position_direction(bad, [1., 2., 3.], [f32::NAN, 0., 0.], 0.),
        Err(dir_error)
    );
    assert_eq!(
        graph.state(bad).unwrap().local.elements[12..15],
        [7., 8., 9.]
    );
    assert_eq!(graph.node(bad).unwrap().local_error, Some(dir_error));
    assert_eq!(graph.node(bad).unwrap().world_error, Some(dir_error));
}

#[test]
fn visual_base_word_is_2200_not_2a00() {
    assert_eq!(I3dFrameGraph::visual_base_state().visual_flags, 0x2200);
    assert_eq!(I3dFrameState::mesh().visual_flags, 0x2a00);
    assert_eq!(I3dFrameState::lensflare().visual_flags, 0x2a00);
}
#[test]
fn shadow_projector_mode_roundtrips() {
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    for mode in [0, 1, 2] {
        assert!(graph.set_visual_shadow_mode(key, mode).unwrap());
        assert_eq!(
            graph.visual_shadow_mode(key).unwrap(),
            ShadowMode::from_i32(mode).unwrap()
        );
        assert!(graph.set_visual_projector_mode(key, mode).unwrap());
        assert_eq!(
            graph.visual_projector_mode(key).unwrap(),
            ShadowMode::from_i32(mode).unwrap()
        );
    }
    // Out-of-range modes are ignored with no flag effects (residue).
    let before = graph.state(key).unwrap().visual_flags;
    for mode in [3, -1, i32::MAX, i32::MIN] {
        assert!(!graph.set_visual_shadow_mode(key, mode).unwrap());
        assert!(!graph.set_visual_projector_mode(key, mode).unwrap());
    }
    assert_eq!(graph.state(key).unwrap().visual_flags, before);
    // Mask isolation: shadow writes never touch projector bits and back.
    graph.set_visual_shadow_mode(key, 2).unwrap();
    graph.set_visual_projector_mode(key, 0).unwrap();
    assert_eq!(graph.state(key).unwrap().visual_flags & 0x600, 0x600);
    assert_eq!(graph.state(key).unwrap().visual_flags & 0x6000, 0);
}
struct SpaceLog {
    calls: Vec<String>,
}
impl VisualSpaceBackend for SpaceLog {
    type Error = FrameError;
    fn visual_type_label(&mut self, visual_type: u32) -> Result<String, Self::Error> {
        self.calls.push(format!("type:{visual_type:#x}"));
        Ok(format!("vt{visual_type:#x}"))
    }
    fn frame_name(&mut self) -> Result<Option<String>, Self::Error> {
        self.calls.push("name".to_string());
        Ok(Some("frame".to_string()))
    }
    fn debug_print_unsupported_set_space(
        &mut self,
        type_label: &str,
        frame_name: Option<&str>,
    ) -> Result<(), Self::Error> {
        self.calls
            .push(format!("print:{type_label}:{}", frame_name.unwrap_or("?")));
        Ok(())
    }
}
#[test]
fn set_visual_space_no_change_has_no_backend_effects() {
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    let mut log = SpaceLog { calls: Vec::new() };
    // Local space already: both no-change arms are backend-silent.
    assert!(!graph
        .set_visual_space(key, false, 0x5f4a424f, &mut log)
        .unwrap());
    assert!(log.calls.is_empty());
    graph.node_mut(key).unwrap().state.visual_flags |= 0x40;
    assert!(!graph
        .set_visual_space(key, true, 0x5f4a424f, &mut log)
        .unwrap());
    assert!(log.calls.is_empty());
    // Change arm calls type -> name -> print in order, flags untouched.
    let before = graph.state(key).unwrap().visual_flags;
    assert!(graph
        .set_visual_space(key, false, 0x5f4a424f, &mut log)
        .unwrap());
    assert_eq!(
        log.calls,
        ["type:0x5f4a424f", "name", "print:vt0x5f4a424f:frame"]
    );
    assert_eq!(graph.state(key).unwrap().visual_flags, before);
}
#[test]
fn void_weight_words() {
    for (region, level) in [(0, 0), (1, 2), (-1, -1), (i32::MAX, i32::MIN)] {
        assert_eq!(
            visual_void_set_weight(region, level, 0.5),
            0x8000_0005u32 as i32
        );
        assert_eq!(
            visual_void_set_weight(region, level, f32::NAN),
            0x8000_0005u32 as i32
        );
        assert_eq!(visual_void_get_weight(region, level).to_bits(), 0x0000_0000);
    }
}
#[test]
fn base_set_on_uses_only_low_byte_and_preserves_caches() {
    // PC RVA 0x1b400 (mafia-re I3d_frame.cpp:238): low byte gates bit0.
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::dummy()).unwrap();
    let before = *graph.state(key).unwrap();
    for on in [0u32, 0x100, 0x101, 0xffff_ff00, 0x80] {
        graph.set_on(key, on).unwrap();
        let mut expected = before;
        expected.flags = (expected.flags & !1) | u32::from(on as u8 != 0);
        assert_eq!(*graph.state(key).unwrap(), expected);
    }
    // Unknown frames fail without side effects on survivors.
    assert_eq!(
        graph.set_on(FrameKey(u32::MAX), 1),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
    assert_eq!(*graph.state(key).unwrap(), before);
}
#[test]
fn base_destructor_retires_clean_frames_and_rejects_registrations() {
    // PC RVA 0x1a9a0 (mafia-re I3d_frame.cpp:67): represented tail.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.link_to(child, Some(parent)).unwrap();
    graph.destroy_frame(child).unwrap();
    assert_eq!(graph.state(child), Err(FrameError::UnknownFrame(child)));
    assert_eq!(graph.links(parent).unwrap().child, None);
    // Weather registration stays rejected until the derived step clears it.
    let weather = graph.insert(I3dFrameState::dummy()).unwrap();
    graph.change_flags(weather, 0, 0x8000_0000).unwrap();
    assert_eq!(
        graph.destroy_frame(weather),
        Err(FrameError::UnsupportedDestructionRegistrations(
            weather,
            0x8000_0000
        ))
    );
    graph.change_flags(weather, 0x8000_0000, 0).unwrap();
    graph.destroy_frame(weather).unwrap();
    assert_eq!(graph.state(weather), Err(FrameError::UnknownFrame(weather)));
    // Joint slot clears with the retiring joint.
    let mesh = graph
        .insert_singlemesh_binding(
            I3dFrameState::mesh(),
            SinglemeshInvalidationState { joints_changed: 0 },
            true,
        )
        .unwrap();
    let joint = graph.insert(I3dFrameState::joint()).unwrap();
    graph
        .assign_joint_singlemesh_target(joint, Some(mesh))
        .unwrap();
    graph
        .node_mut(mesh)
        .unwrap()
        .binding
        .as_mut()
        .unwrap()
        .joints = vec![Some(joint)];
    graph.destroy_frame(joint).unwrap();
    assert_eq!(graph.state(joint), Err(FrameError::UnknownFrame(joint)));
    assert_eq!(graph.singlemesh_binding(mesh).unwrap().joints(), &[None]);
    graph.destroy_frame(mesh).unwrap_err();
}
#[test]
fn visual_render_matrix_selects_identity_or_gated_world() {
    // PC RVA 0x2ad00 (mafia-re ls3df/I3D/I3D.h:2796, working name per the
    // header comment): vis_flags&0x40 returns identity, else the 0x20-gated
    // world cache. Float policy: identity arm has no arithmetic; local arm
    // inherits the guarded PC24/RN world_matrix policy.
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::mesh()).unwrap();
    graph.assign_position(key, [3., 4., 5.]).unwrap();
    let world = graph.world_matrix(key).unwrap();
    assert_eq!(graph.visual_render_matrix(key).unwrap(), world);
    assert_eq!(
        graph.visual_render_matrix(key).unwrap().elements[12..15],
        [3., 4., 5.]
    );
    graph.assign_position(key, [7., 0., 0.]).unwrap();
    assert_eq!(graph.state(key).unwrap().flags & 0x20, 0);
    assert_eq!(graph.visual_render_matrix(key).unwrap().elements[12], 7.);
    graph.node_mut(key).unwrap().state.visual_flags |= 0x40;
    graph.assign_position(key, [9., 9., 9.]).unwrap();
    let before = *graph.state(key).unwrap();
    assert_eq!(
        graph.visual_render_matrix(key).unwrap(),
        SMatrix::identity()
    );
    assert_eq!(*graph.state(key).unwrap(), before);
    assert_eq!(
        graph.visual_render_matrix(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
    // Poisoned world errors propagate instead of returning a matrix.
    graph.node_mut(key).unwrap().state.visual_flags &= !0x40;
    graph.assign_scale(key, [f32::NAN, 1., 1.]).unwrap();
    assert!(matches!(
        graph.visual_render_matrix(key),
        Err(FrameError::NumericDomain(_))
    ));
}
#[test]
fn frame_state_words_report_live_ctor_values() {
    // Working names for m_FrmFlags/m_UpdateCount/m_RenderNumber reads
    // (I3D.h:666,675,683): no LS3DF FUNCTION addresses exist.
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_flags_word(key).unwrap(), 0x4000003d);
    assert_eq!(graph.frame_update_count(key).unwrap(), 0);
    assert_eq!(graph.frame_render_number(key).unwrap(), u32::MAX);
    assert_eq!(
        graph.frame_flags_word(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
    assert_eq!(
        graph.frame_update_count(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
    assert_eq!(
        graph.frame_render_number(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_visual_flags_word_reports_live_word() {
    // Working name for the visual-flags whole-word read: no LS3DF
    // FUNCTION address exists (only masked mode readers).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::mesh()).unwrap();
    assert_eq!(graph.frame_visual_flags_word(key).unwrap(), 0x2a00);
    graph.set_visual_shadow_mode(key, 2).unwrap();
    assert_ne!(graph.frame_visual_flags_word(key).unwrap(), 0x2a00);
    assert_eq!(
        graph.frame_visual_flags_word(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_sibling_keys_follow_live_links() {
    // Working names for m_pPrev/m_pNext reads (I3D.h:679): no LS3DF
    // FUNCTION addresses exist.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let first = graph.insert(I3dFrameState::dummy()).unwrap();
    let second = graph.insert(I3dFrameState::dummy()).unwrap();
    assert_eq!(graph.frame_prev_key(first).unwrap(), None);
    assert_eq!(graph.frame_next_key(first).unwrap(), None);
    graph.add_child(parent, first).unwrap();
    graph.add_child(parent, second).unwrap();
    assert_eq!(graph.frame_next_key(second).unwrap(), Some(first));
    assert_eq!(graph.frame_prev_key(first).unwrap(), Some(second));
    assert_eq!(graph.frame_prev_key(second).unwrap(), None);
    assert_eq!(
        graph.frame_prev_key(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
    assert_eq!(
        graph.frame_next_key(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_world_scale_scalar_reports_stored_average() {
    // Working name for scalar m_WorldScale (I3D.h:674): no LS3DF
    // FUNCTION address exists (only the GetWorldScale vector).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    assert_eq!(graph.frame_world_scale_scalar(key).unwrap(), 1.0);
    graph.node_mut(key).unwrap().state.world_scale = 2.5;
    assert_eq!(graph.frame_world_scale_scalar(key).unwrap(), 2.5);
    assert_eq!(
        graph.frame_world_scale_scalar(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_flags_after_set_rot_clears_caches_and_sets_quat_update() {
    assert_eq!(frame_flags_after_set_rot(0), 0x4000_0000 | 0x08);
    assert_eq!(
        frame_flags_after_set_rot(0xffff_ffff),
        (0xffff_ffff & !(0x100 | 0x20 | 0x10 | 0x04)) | 0x4000_0000 | 0x08
    );
    assert_eq!(
        frame_flags_after_set_rot(0x100 | 0x20 | 0x10 | 0x04),
        0x4000_0000 | 0x08
    );
}
#[test]
fn frame_flags_after_set_pos_locks_and_clears_world_caches() {
    assert_eq!(frame_flags_after_set_pos(0x80), None);
    assert_eq!(frame_flags_after_set_pos(0x80 | 0x1234), None);
    assert_eq!(frame_flags_after_set_pos(0), Some(0x4000_0000));
    assert_eq!(
        frame_flags_after_set_pos(0x100 | 0x20 | 0x5555),
        Some((0x5555 & !(0x100 | 0x20)) | 0x4000_0000)
    );
}
#[test]
fn frame_flags_after_set_local_matrix_sets_matched_caches() {
    assert_eq!(frame_flags_after_set_local_matrix(0), 0x4000_0014);
    assert_eq!(
        frame_flags_after_set_local_matrix(0x20 | 0x08 | 0x7777),
        (0x7777 & !(0x20 | 0x08)) | 0x4000_0000 | 0x10 | 0x04
    );
}
#[test]
fn link_keep_world_first_and_old_chain_projection() {
    // Working names for the LinkTo keep-world first store
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:491-492) and the
    // old-chain hierarchy clearing (505-528): the body lives at the
    // occupied PC RVA 0x1b9d0, so no RVA is claimed here.
    assert_eq!(frame_flags_after_link_keep_world_first(0), 0x4000_0008);
    assert_eq!(
        frame_flags_after_link_keep_world_first(0x134 | 0x51),
        0x4000_0049
    );
    assert_eq!(
        frame_flags_after_link_keep_world_first(0xffff_ffff),
        (0xffff_ffff & !0x134) | 0x4000_0000 | 0x08
    );
    assert_eq!(link_old_parent_kept_hr_bits(true, false, false), 0x8_0000);
    assert_eq!(link_old_parent_kept_hr_bits(false, true, false), 0x10_0000);
    assert_eq!(link_old_parent_kept_hr_bits(false, false, true), 0x4_0000);
    assert_eq!(link_old_parent_kept_hr_bits(false, false, false), 0);
    // Mixed inputs are outside the native domain (one frame has one
    // type); the chain reports sector first, host-defined.
    assert_eq!(link_old_parent_kept_hr_bits(true, true, true), 0x8_0000);
    assert_eq!(link_old_parent_kept_hr_bits(false, true, true), 0x10_0000);
}
#[test]
fn update_gates_clear_only_local_space_visual_bound() {
    // Working names for the Update (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:907-915) and UpdateChildren
    // (893-897) VISF_WBOUND_VALID gates: occupied bodies 0x1ca60 and
    // 0x1c9a0, so no RVA is claimed here.
    assert!(frame_update_clears_visual_bound(true, false, 0x4000_0000));
    assert!(frame_update_clears_visual_bound(true, false, 0x2000));
    assert!(!frame_update_clears_visual_bound(true, true, 0x4000_0000));
    assert!(!frame_update_clears_visual_bound(false, false, 0x4000_0000));
    assert!(!frame_update_clears_visual_bound(true, false, 0));
    assert!(!frame_update_clears_visual_bound(true, false, 0x1));
    assert!(frame_update_children_clears_visual_bound(
        true,
        false,
        0x4000_0000
    ));
    assert!(frame_update_children_clears_visual_bound(
        true, false, 0x2000
    ));
    assert!(!frame_update_children_clears_visual_bound(
        true,
        true,
        0x4000_0000
    ));
    assert!(!frame_update_children_clears_visual_bound(
        false,
        false,
        0x4000_0000
    ));
    assert!(!frame_update_children_clears_visual_bound(true, false, 0));
}
#[test]
fn rot_and_dir_refresh_gates_follow_valid_bits() {
    // Working names for the inlined GetRot (mafia-re ls3df/I3D/I3D.h:5002-5009)
    // and GetDir (558-572) refresh branches: no LS3DF FUNCTION entries
    // exist (only Game.exe 0x47a810/0x47a890), so no RVA is claimed here.
    assert!(frame_rot_needs_make(0));
    assert!(!frame_rot_needs_make(0x08));
    assert!(frame_rot_needs_make(0xffff_ffff & !0x08));
    assert!(frame_dir_rebuilds_matrix(0));
    assert!(!frame_dir_rebuilds_matrix(0x10));
    assert!(frame_dir_rebuilds_matrix(0xffff_ffff & !0x10));
}
#[test]
fn hr_bound_sector_and_refresh_gates() {
    // Working names for the UpdateHRBoundVol sector arm (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:954-957), the UpdateHRBoundVolW
    // gate (1010-1011) and the DiscardHRBoundVol sector early-out
    // (932-934): occupied bodies 0x1cc50/0x1cf90/0x1cc00, unclaimed.
    assert_eq!(frame_flags_after_update_hr_bound_vol_sector(0), 0x40);
    assert_eq!(frame_flags_after_update_hr_bound_vol_sector(0x1100), 0x1140);
    assert_eq!(
        frame_flags_after_update_hr_bound_vol_sector(0xffff_ffff),
        0xffff_ffff
    );
    assert!(frame_hr_bound_w_needs_local_refresh(0));
    assert!(!frame_hr_bound_w_needs_local_refresh(0x40));
    assert!(frame_hr_bound_w_needs_local_refresh(0xffff_ffff & !0x40));
    assert!(frame_discard_bound_skips_sector(true));
    assert!(!frame_discard_bound_skips_sector(false));
}
#[test]
fn frame_live_position_scale_parent_and_child_count_readers() {
    // Working names for the inlined GetPos (mafia-re ls3df/I3D/I3D.h:460-465),
    // GetWorldPos (552-556), GetScale (477-481), GetParent (5043-5046)
    // and NumChildren (619-623) member reads: no LS3DF FUNCTION entries
    // exist (only Game.exe 0x47a720/0x47a730/0x47aec0/0x47ad10/0x47ad20),
    // so no RVA is claimed here.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::model()).unwrap();
    graph.node_mut(parent).unwrap().state.local.elements[12..15].copy_from_slice(&[1., 2., 3.]);
    graph.node_mut(parent).unwrap().state.scale = [2., 3., 4.];
    assert_eq!(graph.frame_local_pos_of(parent).unwrap(), [1., 2., 3.]);
    assert_eq!(graph.frame_world_pos_of(parent).unwrap(), [0., 0., 0.]);
    assert_eq!(graph.frame_scale_of(parent).unwrap(), [2., 3., 4.]);
    assert_eq!(graph.frame_parent_of(child).unwrap(), None);
    assert_eq!(graph.frame_num_children_of(parent).unwrap(), 0);
    graph.add_child(parent, child).unwrap();
    assert_eq!(graph.frame_parent_of(child).unwrap(), Some(parent));
    assert_eq!(graph.frame_num_children_of(parent).unwrap(), 1);
    // The world reader follows the refreshed world cache, not the local row.
    graph.node_mut(child).unwrap().state.world.elements[12..15].copy_from_slice(&[7., 8., 9.]);
    assert_eq!(graph.frame_world_pos_of(child).unwrap(), [7., 8., 9.]);
    assert_eq!(
        graph.frame_local_pos_of(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
    assert_eq!(
        graph.frame_num_children_of(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_flags_after_set_dir1_clears_rotation_caches() {
    assert_eq!(frame_flags_after_set_dir1(0), 0x4000_0000 | 0x10);
    assert_eq!(
        frame_flags_after_set_dir1(0x100 | 0x20 | 0x08 | 0x04 | 0x3333),
        (0x3333 & !(0x100 | 0x20 | 0x08 | 0x04)) | 0x4000_0000 | 0x10
    );
}
#[test]
fn frame_flags_after_set_scale_clears_matrix_caches() {
    // Working name for inlined I3D_frame::SetScale (I3D.h:483-493):
    // no LS3DF FUNCTION address exists (only Game.exe 0x47a750).
    assert_eq!(frame_flags_after_set_scale(0), 0x4000_0000 | 0x08);
    assert_eq!(
        frame_flags_after_set_scale(0x100 | 0x20 | 0x10 | 0x04 | 0x3333),
        (0x3333 & !(0x100 | 0x20 | 0x10 | 0x04)) | 0x4000_0000 | 0x08
    );
}
#[test]
fn store_frame_local_matrix_remakes_scale_and_matched_caches() {
    // Working name for inlined I3D_frame::SetLocalMatrix (I3D.h:495-503):
    // no LS3DF FUNCTION address exists in either binary.
    use crate::native_transform::SMatrix;
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    let matrix = SMatrix {
        elements: [
            2., 0., 0., 0., //
            0., 3., 0., 0., //
            0., 0., 4., 0., //
            5., 6., 7., 1.,
        ],
    };
    graph.store_frame_local_matrix(key, matrix).unwrap();
    assert_eq!(graph.state(key).unwrap().scale, [2., 3., 4.]);
    assert_eq!(
        graph.state(key).unwrap().local.elements[12..15],
        [5., 6., 7.]
    );
    assert_eq!(graph.state(key).unwrap().flags, 0x4000_0015);
    assert!(graph
        .store_frame_local_matrix(FrameKey(u32::MAX), matrix)
        .is_err());
    let bad = SMatrix {
        elements: [
            f32::NAN,
            0.,
            0.,
            0., //
            0.,
            1.,
            0.,
            0., //
            0.,
            0.,
            1.,
            0., //
            0.,
            0.,
            0.,
            1.,
        ],
    };
    assert!(graph.store_frame_local_matrix(key, bad).is_err());
    assert_eq!(graph.state(key).unwrap().scale, [2., 3., 4.]);
    assert_eq!(graph.state(key).unwrap().flags, 0x4000_0015);
}
#[test]
fn frame_flags_after_update_matrix_picks_the_stale_branch() {
    assert_eq!(frame_flags_after_update_matrix(0), 0x10 | 0x04);
    assert_eq!(frame_flags_after_update_matrix(0x10), 0x10 | 0x04 | 0x08);
    assert_eq!(frame_flags_after_update_matrix(0x10 | 0x04), 0x10 | 0x04);
    assert_eq!(
        frame_flags_after_update_matrix(0x10 | 0x04 | 0x08 | 0x4000_0000),
        0x10 | 0x04 | 0x08 | 0x4000_0000
    );
}
#[test]
fn frame_locked_bit_matches_setpos_gate() {
    assert!(frame_is_locked(0x80));
    assert!(frame_is_locked(0xffff_ffff));
    assert!(!frame_is_locked(0));
    assert!(!frame_is_locked(0x7f));
    assert_eq!(frame_flags_after_set_pos(0x80), None);
}
#[test]
fn frame_tick_bit_marks_scene_tick_list() {
    assert!(frame_is_in_tick_list(0x40_0000));
    assert!(frame_is_in_tick_list(0xffff_ffff));
    assert!(!frame_is_in_tick_list(0));
    assert!(!frame_is_in_tick_list(0x80));
}
#[test]
fn frame_update_bit_marks_pending_update() {
    assert!(frame_update_is_pending(0x4000_0000));
    assert!(frame_update_is_pending(0xffff_ffff));
    assert!(!frame_update_is_pending(0));
    assert!(!frame_update_is_pending(0x40_0000));
}
#[test]
fn frame_no_cull_bit_skips_portal_culling() {
    assert!(frame_is_no_cull(0x0800_0000));
    assert!(frame_is_no_cull(0xffff_ffff));
    assert!(!frame_is_no_cull(0));
    assert!(!frame_is_no_cull(0x80));
}
#[test]
fn frame_duplicate_flags_keep_only_the_copied_bits() {
    assert_eq!(frame_duplicate_flags(0), 0);
    assert_eq!(frame_duplicate_flags(0xffff_ffff), 0x0fa7_3e9f);
    assert_eq!(frame_duplicate_flags(1), 1);
    assert_eq!(frame_duplicate_flags(0x4000_0000), 0);
    assert_eq!(frame_duplicate_flags(0x0fa7_3e9f), 0x0fa7_3e9f);
}
#[test]
fn frame_list_membership_bits_report_dtor_gates() {
    assert!(frame_in_fast_find_tree(0x2000_0000));
    assert!(frame_in_fast_find_tree(0xffff_ffff));
    assert!(!frame_in_fast_find_tree(0));
    assert!(!frame_in_fast_find_tree(0x80));
    assert!(frame_is_target_frame(0x4000));
    assert!(frame_is_target_frame(0xffff_ffff));
    assert!(!frame_is_target_frame(0));
    assert!(!frame_is_target_frame(0x8000));
    assert!(frame_is_shadow_frame(0x8000));
    assert!(frame_is_shadow_frame(0xffff_ffff));
    assert!(!frame_is_shadow_frame(0));
    assert!(!frame_is_shadow_frame(0x4000));
}
#[test]
fn frame_weather_and_changed_bits_report_state_flags() {
    assert!(frame_is_weather_dummy(0x8000_0000));
    assert!(frame_is_weather_dummy(0xffff_ffff));
    assert!(!frame_is_weather_dummy(0));
    assert!(!frame_is_weather_dummy(0x2000_0000));
    assert!(frame_has_changed(0x2000));
    assert!(frame_has_changed(0xffff_ffff));
    assert!(!frame_has_changed(0));
    assert!(!frame_has_changed(0x4000_0000));
}
#[test]
fn link_flag_words_match_native_linkto_bits() {
    // Working names for the I3DLINK_* words (mafia-re ls3df/I3D/I3D.h:306-311):
    // the reference records no LS3DF FUNCTION addresses (defines, not functions).
    assert_eq!(I3DLINK_UPDMATRIX, 0x1);
    assert_eq!(I3DLINK_DISCARD_BOUND, 0x2);
    assert_eq!(I3DLINK_UPDATE, 0x4);
    assert!(link_keeps_world_matrix(I3DLINK_UPDMATRIX));
    assert!(link_keeps_world_matrix(
        I3DLINK_UPDMATRIX | I3DLINK_DISCARD_BOUND
    ));
    assert!(!link_keeps_world_matrix(0));
    assert!(!link_keeps_world_matrix(
        I3DLINK_DISCARD_BOUND | I3DLINK_UPDATE
    ));
    assert!(!link_keeps_world_matrix(u32::MAX & !I3DLINK_UPDMATRIX));
    assert!(link_discards_bounds(I3DLINK_DISCARD_BOUND));
    assert!(!link_discards_bounds(0));
    assert!(!link_discards_bounds(I3DLINK_UPDMATRIX));
    assert!(link_updates_at_once(I3DLINK_UPDATE));
    assert!(!link_updates_at_once(0));
    assert!(!link_updates_at_once(I3DLINK_UPDMATRIX));
}
#[test]
fn update_w_matrix_refreshes_only_a_stale_world_cache() {
    // Working name for inlined I3D_frame::UpdateWMatrix (I3D.h:505-510): no
    // LS3DF FUNCTION address exists (header inline, no Game.exe copy either).
    let mut graph = I3dFrameGraph::default();
    let key = graph.insert(I3dFrameState::model()).unwrap();
    // Fresh constructor frames carry WMAT_VALID: the gate is a no-op.
    assert!(frm_wmat_valid(graph.state(key).unwrap().flags));
    graph.update_w_matrix(key).unwrap();
    assert!(frm_wmat_valid(graph.state(key).unwrap().flags));
    // Clearing the bit forces the UpdateWMatrixProc path and restores it;
    // a parentless world cache matches the local matrix.
    graph.change_flags(key, 0x20, 0).unwrap();
    assert!(!frm_wmat_valid(graph.state(key).unwrap().flags));
    graph.update_w_matrix(key).unwrap();
    assert!(frm_wmat_valid(graph.state(key).unwrap().flags));
    assert_eq!(
        graph.world_matrix(key).unwrap(),
        graph.local_matrix(key).unwrap()
    );
    // Unknown frames fail before any cache move.
    assert_eq!(
        graph.update_w_matrix(FrameKey(u32::MAX)),
        Err(FrameError::UnknownFrame(FrameKey(u32::MAX)))
    );
}
#[test]
fn frame_callback_message_bits_report_only_their_bits() {
    // Working names for the inlined LS3D_CALLBACK_* gates (I3D.h:299-303):
    // no LS3DF FUNCTION addresses exist for standalone readers.
    assert!(frame_callback_wants_note(0x200));
    assert!(frame_callback_wants_lod(0x400));
    assert!(frame_callback_wants_anim_end(0x800));
    assert!(frame_callback_wants_note_string(0x1000));
    assert!(frame_callback_wants_note(0x1e00));
    assert!(frame_callback_wants_lod(0x1e00));
    assert!(frame_callback_wants_anim_end(0x1e00));
    assert!(frame_callback_wants_note_string(0x1e00));
    assert!(!frame_callback_wants_note(0));
    assert!(!frame_callback_wants_lod(0x200));
    assert!(!frame_callback_wants_anim_end(0x400));
    assert!(!frame_callback_wants_note_string(0x800));
    assert!(!frame_callback_wants_note(u32::MAX & !0x200));
    assert!(!frame_callback_wants_lod(u32::MAX & !0x400));
    assert!(!frame_callback_wants_anim_end(u32::MAX & !0x800));
    assert!(!frame_callback_wants_note_string(u32::MAX & !0x1000));
    assert!(frame_callback_wants_note(u32::MAX));
    assert!(frame_callback_wants_lod(u32::MAX));
    assert!(frame_callback_wants_anim_end(u32::MAX));
    assert!(frame_callback_wants_note_string(u32::MAX));
}
#[test]
fn frame_callback_enables_only_documented_message_bits() {
    // Working name for the generic LS3D_CALLBACK_* dispatcher (I3D.h:299-303):
    // no LS3DF FUNCTION address exists for a standalone dispatcher.
    for bit in [0x200u32, 0x400, 0x800, 0x1000] {
        assert!(frame_callback_enables(bit, bit));
        assert!(frame_callback_enables(0x1e00, bit));
        assert!(frame_callback_enables(u32::MAX, bit));
        assert!(!frame_callback_enables(0, bit));
        assert!(!frame_callback_enables(u32::MAX & !bit, bit));
    }
    // Loader message words and undocumented bits never dispatch.
    for bit in [0x8u32, 0x10, 0x20, 0x100, 0x2000, 0] {
        assert!(!frame_callback_enables(0x1e00, bit));
        assert!(!frame_callback_enables(u32::MAX, bit));
    }
}
#[test]
fn frame_update_gates_report_either_pending_bit() {
    // Working names for the UPDATE|CHANGED gates (I3d_frame.cpp:887,
    // I3d_target.cpp:117): no standalone LS3DF FUNCTION entries.
    assert!(!frame_needs_update(0));
    assert!(frame_needs_update(0x4000_0000));
    assert!(frame_needs_update(0x2000));
    assert!(frame_needs_update(0x4000_2000));
    assert!(frame_needs_update(u32::MAX));
    assert!(!frame_needs_update(u32::MAX & !(0x4000_0000 | 0x2000)));
    // Target queuing additionally requires ON.
    assert!(!frame_queues_target_update(0x4000_0000));
    assert!(!frame_queues_target_update(0x2000));
    assert!(frame_queues_target_update(0x1 | 0x4000_0000));
    assert!(frame_queues_target_update(0x1 | 0x2000));
    assert!(frame_queues_target_update(u32::MAX));
    assert!(!frame_queues_target_update(u32::MAX & !0x1));
}
#[test]
fn frame_set_callback_masks_and_branches_on_presence() {
    // Working name for SetCallback (I3d_frame.cpp:225-234): PC RVA
    // 0x1b3c0 already occupied, not claimed here.
    assert_eq!(frame_flags_after_set_callback(0, true, 0x1e00), 0x1e00);
    assert_eq!(frame_flags_after_set_callback(0xffff, true, 0x200), 0xffff);
    assert_eq!(
        frame_flags_after_set_callback(0xffff, false, 0x200),
        0xffff & !0x200
    );
    assert_eq!(frame_flags_after_set_callback(0x1e00, false, 0x1e00), 0);
    // Bits outside 0x1e00 never pass the mask.
    assert_eq!(frame_flags_after_set_callback(0, true, 0x8), 0);
    assert_eq!(frame_flags_after_set_callback(0xffff, false, 0x8), 0xffff);
    assert_eq!(frame_flags_after_set_callback(0, true, u32::MAX), 0x1e00);
}
#[test]
fn frame_set_on_stores_bit_zero_and_empty_bases_move_nothing() {
    // Working names for SetOn (I3d_frame.cpp:238-244, RVA 0x1b400):
    // the RVA is occupied and not claimed. The empty base SaveImage
    // (I3D.h:367) has no LS3DF address; the empty base Tick is pinned
    // to LS3DF RVA 0x5240 at `frame_tick_noop` above.
    assert_eq!(frame_flags_after_set_on(0, true), 1);
    assert_eq!(frame_flags_after_set_on(0xfffffffe, true), u32::MAX);
    assert_eq!(frame_flags_after_set_on(1, true), 1);
    assert_eq!(frame_flags_after_set_on(1, false), 0);
    assert_eq!(frame_flags_after_set_on(u32::MAX, false), u32::MAX & !1);
    assert_eq!(frame_flags_after_set_on(0x4000_0000, false), 0x4000_0000);
    frame_tick_noop(0);
    frame_tick_noop(-1);
    frame_tick_noop(i32::MAX);
    frame_save_image_noop();
}
#[test]
fn frame_tick_noop_pins_rva_0x5240_empty_body() {
    // LS3DF RVA 0x5240 (VA 0x10005240) is the 3-byte `RET 0x8` empty
    // shared by the frame vtable Tick slot and the scene vtable SetOn
    // slot: every `int` time value is accepted and no state moves.
    // i32::MIN exercises the full argument domain like the sibling
    // coverage above.
    frame_tick_noop(0);
    frame_tick_noop(-1);
    frame_tick_noop(1);
    frame_tick_noop(i32::MIN);
    frame_tick_noop(i32::MAX);
}
#[test]
fn frame_duplicate_and_hierarchy_bits_match_native_words() {
    // Working names for Duplicate (I3d_frame.cpp:807-809, RVA 0x1c5b0)
    // and LinkTo hr_flags (I3d_frame.cpp:503, RVA 0x1b9d0): both
    // occupied, neither claimed here.
    assert_eq!(frame_duplicate_preserved_bits(0), 0);
    assert_eq!(
        frame_duplicate_preserved_bits(0x40_0000 | 0x8000 | 0x4000),
        0x40_0000 | 0x8000 | 0x4000
    );
    assert_eq!(
        frame_duplicate_preserved_bits(u32::MAX),
        0x40_0000 | 0x8000 | 0x4000
    );
    assert_eq!(frame_hr_hierarchy_bits(0), 0);
    assert_eq!(
        frame_hr_hierarchy_bits(0x8_0000 | 0x10_0000 | 0x4_0000),
        0x8_0000 | 0x10_0000 | 0x4_0000
    );
    assert_eq!(
        frame_hr_hierarchy_bits(u32::MAX),
        0x8_0000 | 0x10_0000 | 0x4_0000
    );
    assert_eq!(frame_hr_hierarchy_bits(0x1e00), 0);
}
#[test]
fn frame_child_list_and_link_words_clear_only_their_bits() {
    // Working names for AddChild/RemoveChild (RVAs 0x1bea0/0x1bf20) and
    // LinkTo no-keep path (RVA 0x1b9d0): all occupied, none claimed.
    assert_eq!(frame_flags_after_child_list_change(0x100 | 0x40), 0);
    assert_eq!(
        frame_flags_after_child_list_change(u32::MAX),
        u32::MAX & !(0x100 | 0x40)
    );
    assert_eq!(
        frame_flags_after_child_list_change(0x4000_0000),
        0x4000_0000
    );
    assert_eq!(frame_flags_after_link_no_keep(0x20), 0x4000_0000);
    assert_eq!(frame_flags_after_link_no_keep(0), 0x4000_0000);
    assert_eq!(
        frame_flags_after_link_no_keep(u32::MAX),
        (u32::MAX & !0x20) | 0x4000_0000
    );
}
#[test]
fn frame_bound_update_and_propagation_words_match_native_stores() {
    // Working names for SetBoundVolume (RVA 0x1ce80), Update (RVA
    // 0x1ca60) and UpdateChildren (RVA 0x1c9a0): all occupied.
    assert_eq!(frame_flags_after_set_bound_volume(0x100), 0x40);
    assert_eq!(frame_flags_after_set_bound_volume(0), 0x40);
    assert_eq!(
        frame_flags_after_set_bound_volume(u32::MAX),
        (u32::MAX & !0x100) | 0x40
    );
    assert_eq!(frame_flags_after_update(0x4000_0000 | 0x2000), 0);
    assert_eq!(
        frame_flags_after_update(u32::MAX),
        u32::MAX & !(0x4000_0000 | 0x2000)
    );
    assert_eq!(frame_child_flags_after_parent_change(0x100 | 0x20), 0x2000);
    assert_eq!(frame_child_flags_after_parent_change(0), 0x2000);
    assert_eq!(
        frame_flags_after_update_children_parent(0x100 | 0x40),
        0x2000
    );
    assert_eq!(frame_flags_after_update_children_parent(0), 0x2000);
}
#[test]
fn frame_world_dir_and_world_space_words_match_native_stores() {
    // Working names for SetWorldDir/SetWorldPosDir
    // (I3d_frame.cpp:183-184/:217-218; RVAs 0x1b040/0x1b230 occupied or
    // projected) and VISF_WORLD_SPACE (I3d_visual.cpp:32/:40; RVAs
    // 0x5a390/0x5a3c0 occupied or ported): none claimed here.
    assert_eq!(
        frame_flags_after_set_world_dir(0x100 | 0x20 | 0x08 | 0x04),
        0x4000_0000 | 0x10
    );
    assert_eq!(frame_flags_after_set_world_dir(0), 0x4000_0000 | 0x10);
    assert_eq!(
        frame_flags_after_set_world_dir(u32::MAX),
        (u32::MAX & !(0x100 | 0x20 | 0x08 | 0x04)) | (0x4000_0000 | 0x10)
    );
    assert!(frame_visual_in_world_space(0x40));
    assert!(frame_visual_in_world_space(u32::MAX));
    assert!(!frame_visual_in_world_space(0));
    assert!(!frame_visual_in_world_space(0xffffffbf));
}
#[test]
fn on_flag_reader_reports_only_bit_zero() {
    // Working name for the FRMFLAGS_ON bit (I3D.h:259): no LS3DF
    // FUNCTION address exists for a standalone reader (only Game.exe
    // 0x47acf0, unclaimed). The arena frame_is_on method covers stateful
    // reads; this pins the pure word test.
    assert!(frame_is_on_flag(0x1));
    assert!(frame_is_on_flag(u32::MAX));
    assert!(!frame_is_on_flag(0));
    assert!(!frame_is_on_flag(0x80));
    assert!(!frame_is_on_flag(u32::MAX & !0x1));
}
#[test]
fn data_word_returns_stored_user_word() {
    // Working name for the inlined I3D_frame::GetData (I3D.h:595-600,
    // m_UserData at +0x08): no LS3DF FUNCTION address exists for a
    // standalone reader.
    assert_eq!(frame_data_word(0), 0);
    assert_eq!(frame_data_word(1), 1);
    assert_eq!(frame_data_word(0x1234_5678), 0x1234_5678);
    assert_eq!(frame_data_word(u32::MAX), u32::MAX);
}

#[test]
fn duplicate_rejects_only_the_null_source() {
    // Working name for the I3D_frame::Duplicate null limb
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:799-804): the occupied
    // body at PC RVA 0x1c5b0 is not claimed here.
    assert!(frame_duplicate_rejects_null_source(true));
    assert!(!frame_duplicate_rejects_null_source(false));
}

#[test]
fn duplicate_null_name_clears_both_name_words() {
    // Working name for the null-name arm of I3D_frame::Duplicate
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:813-816): a sourceless
    // name clears both the copied name and the rebased original-name
    // pointer; the occupied body at PC RVA 0x1c5b0 is not claimed here.
    assert!(frame_duplicate_clears_name_words(true));
    assert!(!frame_duplicate_clears_name_words(false));
}

#[test]
fn duplicate_merges_masked_source_kept_lists_and_update() {
    // Working name for the merged flag word of I3D_frame::Duplicate
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:807-809): source masked
    // with FRMFLAGS_DUPLICATE_MASK, destination list bits kept, UPDATE
    // always set.
    assert_eq!(frame_duplicate_merged_flags(0, 0), 0x4000_0000);
    assert_eq!(
        frame_duplicate_merged_flags(u32::MAX, u32::MAX),
        0x0fa7_3e9f | 0x0040_c000 | 0x4000_0000
    );
    assert_eq!(
        frame_duplicate_merged_flags(0, 0x4000),
        0x4000_0000 | 0x4000
    );
    assert_eq!(
        frame_duplicate_merged_flags(0x10, 0x20 | 0x100),
        0x4000_0000 | 0x10
    );
}

#[test]
fn duplicate_rejoins_fast_find_only_with_name_and_flag() {
    // Working name for the RS_FAST_FIND re-registration gate of
    // I3D_frame::Duplicate (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:824-827): the occupied body is not
    // claimed here.
    assert!(frame_duplicate_rejoins_fast_find(true, true));
    assert!(!frame_duplicate_rejoins_fast_find(true, false));
    assert!(!frame_duplicate_rejoins_fast_find(false, true));
    assert!(!frame_duplicate_rejoins_fast_find(false, false));
}

#[test]
fn duplicate_orig_name_offset_rebases_pointer_difference() {
    // Working name for the original-name rebase of I3D_frame::Duplicate
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:827:
    // `m_pOrigName = frame->m_pOrigName - frame->m_pName + m_pName`).
    // Wrapping offsets stand in for the native interior pointers.
    assert_eq!(duplicate_orig_name_offset(100, 104, 200), 204);
    assert_eq!(duplicate_orig_name_offset(100, 100, 200), 200);
    assert_eq!(duplicate_orig_name_offset(0, 0, 0), 0);
    assert_eq!(
        duplicate_orig_name_offset(0, usize::MAX, 1),
        usize::MAX.wrapping_add(1)
    );
    assert_eq!(
        duplicate_orig_name_offset(8, 3, 100),
        3usize.wrapping_sub(8).wrapping_add(100)
    );
}

#[test]
fn changed_word_keeps_only_update_and_changed() {
    // Working name for the `changed` word of UpdateChildren (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:887): UPDATE 0x40000000 and
    // CHANGED 0x2000; the occupied body is not claimed here.
    assert_eq!(frame_changed_word(0x4000_2000), 0x4000_2000);
    assert_eq!(frame_changed_word(u32::MAX), 0x4000_2000);
    assert_eq!(frame_changed_word(0), 0);
    assert_eq!(frame_changed_word(0x4000_0000), 0x4000_0000);
    assert_eq!(frame_changed_word(0x2000), 0x2000);
    assert_eq!(frame_changed_word(0x0fa7_3e9f), 0x2000);
}

#[test]
fn target_list_drains_only_with_pending_targets_outside_flush() {
    // Working name for the drain gate of I3D_frame::Update (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:916-926): pending list and no
    // reentrant flush; the occupied body is not claimed here.
    assert!(update_drains_target_list(1, false));
    assert!(update_drains_target_list(usize::MAX, false));
    assert!(!update_drains_target_list(0, false));
    assert!(!update_drains_target_list(1, true));
    assert!(!update_drains_target_list(0, true));
}

#[test]
fn sector_pos_ancestor_keep_needs_backdrop_or_omni_sector() {
    // Working name for the sector-ancestor early-out of
    // I3D_scene::SetFrameSectorPos (mafia-re
    // ls3df/I3D/I3d_scene.cpp:517-533): the occupied body at PC RVA
    // 0x4a280 is not claimed here.
    assert!(set_frame_sector_pos_ancestor_keeps(true, true, false));
    assert!(set_frame_sector_pos_ancestor_keeps(true, false, true));
    assert!(set_frame_sector_pos_ancestor_keeps(true, true, true));
    assert!(!set_frame_sector_pos_ancestor_keeps(true, false, false));
    assert!(!set_frame_sector_pos_ancestor_keeps(false, true, true));
    assert!(!set_frame_sector_pos_ancestor_keeps(false, false, false));
}

#[test]
fn sector_pos_skips_only_the_same_sector() {
    // Working name for the same-sector no-op of
    // I3D_scene::SetFrameSectorPos (mafia-re
    // ls3df/I3D/I3d_scene.cpp:529-532): the occupied body is not
    // claimed here.
    assert!(set_frame_sector_pos_skips_same_sector(true));
    assert!(!set_frame_sector_pos_skips_same_sector(false));
}

#[test]
fn world_dir_roll_gate_matches_mrg_zero() {
    // Working name for the roll gate of SetWorldDir/SetWorldPosDir
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:178 and :213):
    // `fabs(roll) > MRG_ZERO` with MRG_ZERO 1e-8 per ls3df/ls3df.h:48.
    // NaN stays unordered (false), matching the native comparison.
    assert!(world_dir_applies_roll(1e-7));
    assert!(world_dir_applies_roll(-1.0));
    assert!(!world_dir_applies_roll(0.0));
    assert!(!world_dir_applies_roll(-0.0));
    assert!(!world_dir_applies_roll(1e-8));
    assert!(!world_dir_applies_roll(5e-9));
    assert!(!world_dir_applies_roll(f32::NAN));
}

#[test]
fn set_world_pos_parentless_gate_stores_direct() {
    // Working name for the parentless gate of I3D_frame::SetWorldPos
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:189-198): the occupied
    // body at PC RVA 0x1b160 is not claimed here.
    assert!(frame_set_world_pos_direct_without_parent(false));
    assert!(!frame_set_world_pos_direct_without_parent(true));
}

#[test]
fn release_deletes_only_the_last_reference() {
    // Working name for the last-reference limb of I3D_frame::Release
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:98-104): the occupied
    // body at PC RVA 0x1aae0 is not claimed here. The argument is the
    // pre-decrement count; only one deletes.
    assert!(frame_release_deletes_last(1));
    assert!(!frame_release_deletes_last(0));
    assert!(!frame_release_deletes_last(2));
    assert!(!frame_release_deletes_last(u32::MAX));
}

#[test]
fn release_return_word_matches_unsigned_decrement() {
    // Working name for the exact return word of I3D_frame::Release
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:98-104): the occupied
    // body at PC RVA 0x1aae0 is not claimed here. The pre-decrement
    // count above one returns one less; one returns zero after the
    // delete; zero wraps to u32::MAX like the native word op.
    assert_eq!(frame_release_return_word(3), 2);
    assert_eq!(frame_release_return_word(2), 1);
    assert_eq!(frame_release_return_word(1), 0);
    assert_eq!(frame_release_return_word(0), u32::MAX);
    assert_eq!(frame_release_return_word(u32::MAX), u32::MAX - 1);
}

#[test]
fn set_property_stores_null_for_null_and_empty() {
    // Working name for the null/empty limbs of I3D_frame::SetProperty
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:834-845): both store
    // NULL and return I3D_OK; the occupied body at PC RVA 0x1c700 is
    // not claimed here.
    assert!(frame_set_property_stores_null(None));
    assert!(frame_set_property_stores_null(Some(0)));
    assert!(!frame_set_property_stores_null(Some(1)));
    assert!(!frame_set_property_stores_null(Some(usize::MAX)));
}

#[test]
fn link_to_same_parent_is_a_noop() {
    // Working name for the same-parent early-out of I3D_frame::LinkTo
    // (mafia-re ls3df/I3D/frames/I3d_frame.cpp:465-466): returns
    // I3D_OK with no store; the occupied body at PC RVA 0x1b9d0 is not
    // claimed here.
    assert!(link_to_same_parent_noop(true));
    assert!(!link_to_same_parent_noop(false));
}

#[test]
fn base_empty_load_image_does_not_move_state() {
    // Working name for the in-class empty base LoadImage
    // (mafia-re ls3df/I3D/I3D.h:368): no LS3DF FUNCTION address exists.
    frame_load_image_noop();
}

#[test]
fn base_empty_update_v_does_not_move_state() {
    // Working name for the in-class empty base UpdateV
    // (mafia-re ls3df/I3D/I3D.h:366): the out-of-line empties are shared
    // with the renderer base, not LS3DF frame code, so no RVA is claimed.
    frame_update_v_noop();
}

#[test]
fn name_length_stops_at_first_nul() {
    // Working name for the NUL-terminated length behind GetName/GetOrigName/
    // GetProperty (mafia-re ls3df/I3D/I3D.h:583-593,625-630): no LS3DF
    // FUNCTION address exists (only Game.exe 0x47ad00 for GetName).
    assert_eq!(frame_name_len_until_nul(b""), 0);
    assert_eq!(frame_name_len_until_nul(b"abc"), 3);
    assert_eq!(frame_name_len_until_nul(b"a\0bc"), 1);
    assert_eq!(frame_name_len_until_nul(b"\0abc"), 0);
    assert_eq!(frame_name_len_until_nul(b"ab\0"), 2);
}

#[test]
fn property_allocation_adds_nul_or_reports_overflow() {
    // Working name for the SetProperty len+1 limb (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:834-845): the occupied body at PC
    // RVA 0x1c700 is not claimed here.
    assert_eq!(frame_property_alloc_len(0), Some(1));
    assert_eq!(frame_property_alloc_len(3), Some(4));
    assert_eq!(frame_property_alloc_len(usize::MAX), None);
}

#[test]
fn link_mask_covers_the_three_admitted_bits() {
    // Working name for the I3DLINK_* mask (mafia-re ls3df/I3D/I3D.h:307-311):
    // defines, not functions, so no LS3DF FUNCTION address exists.
    assert_eq!(link_supported_flags_mask(), 0x7);
    assert_eq!(
        link_supported_flags_mask(),
        super::I3DLINK_UPDMATRIX | super::I3DLINK_DISCARD_BOUND | super::I3DLINK_UPDATE
    );
}

#[test]
fn set_name_content_compare_uses_c_string_semantics() {
    // Working name for the SetName content-equal early-out (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:350-377): the occupied body at PC
    // RVA 0x1b6f0 is not claimed here.
    assert!(frame_set_name_is_content_equal(None, None));
    assert!(frame_set_name_is_content_equal(Some(b"a"), Some(b"a")));
    assert!(frame_set_name_is_content_equal(
        Some(b"a\0extra"),
        Some(b"a")
    ));
    assert!(!frame_set_name_is_content_equal(Some(b"a"), Some(b"b")));
    assert!(!frame_set_name_is_content_equal(None, Some(b"a")));
    assert!(!frame_set_name_is_content_equal(Some(b"a"), None));
    assert!(!frame_set_name_is_content_equal(Some(b""), Some(b"a")));
}

#[test]
fn get_child_gate_accepts_only_in_range_indices() {
    // Working name for the GetChild index gate (mafia-re
    // ls3df/I3D/frames/I3d_frame.cpp:610-620): the occupied body at PC
    // RVA 0x1bfd0 is not claimed here.
    assert!(frame_get_child_index_in_range(0, 1));
    assert!(frame_get_child_index_in_range(2, 3));
    assert!(!frame_get_child_index_in_range(3, 3));
    assert!(!frame_get_child_index_in_range(-1, 3));
    assert!(!frame_get_child_index_in_range(0, 0));
    assert!(!frame_get_child_index_in_range(i32::MIN, 5));
    assert!(!frame_get_child_index_in_range(i32::MAX, u32::MAX));
}

#[test]
fn frame_name_byte_empties_match_null_pointer_fallback() {
    // Working names for the GetName/GetOrigName/GetProperty `? : ""`
    // fallbacks (mafia-re ls3df/I3D/I3D.h:583-593,625-630): no LS3DF
    // FUNCTION addresses exist for standalone readers (only Game.exe
    // 0x47ad00 for GetName, unclaimed). Pure byte rules, no owner.
    assert_eq!(frame_name_bytes_or_empty(None), b"");
    assert_eq!(frame_name_bytes_or_empty(Some(b"a")), b"a");
    assert_eq!(frame_name_bytes_or_empty(Some(b"")), b"");
    assert_eq!(frame_orig_name_bytes_or_empty(None), b"");
    assert_eq!(frame_orig_name_bytes_or_empty(Some(b"m.f")), b"m.f");
    assert_eq!(frame_property_bytes_or_empty(None), b"");
    assert_eq!(frame_property_bytes_or_empty(Some(b"p")), b"p");
    assert_eq!(frame_property_bytes_or_empty(Some(b"")), b"");
}

#[test]
fn frame_type_word_discriminants_match_frame_enum_values() {
    // Working names for the FRAME_* discriminants behind GetType
    // (mafia-re ls3df/I3D/I3D.h:61-74): no LS3DF FUNCTION addresses
    // exist for standalone readers.
    assert!(frame_type_word_is_user(8));
    assert!(frame_type_word_is_volume(11));
    assert!(frame_type_word_is_dummy(6));
    assert!(frame_type_word_is_joint(10));
    assert!(frame_type_word_is_target(7));
    assert!(frame_type_word_is_model(9));
    assert!(!frame_type_word_is_user(0));
    assert!(!frame_type_word_is_user(11));
    assert!(!frame_type_word_is_volume(8));
    assert!(!frame_type_word_is_dummy(7));
    assert!(!frame_type_word_is_joint(9));
    assert!(!frame_type_word_is_target(0x4000));
    assert!(!frame_type_word_is_model(u32::MAX));
    assert!(!frame_type_word_is_user(u32::MAX));
}

#[test]
fn frame_type_word_remaining_discriminants_match_frame_enum_values() {
    // Working names for the remaining FRAME_* discriminants behind GetType
    // (mafia-re ls3df/I3D/I3D.h:61-80): no LS3DF FUNCTION addresses
    // exist for standalone readers; values are the enum order.
    assert!(frame_type_word_is_null(0));
    assert!(frame_type_word_is_visual(1));
    assert!(frame_type_word_is_light(2));
    assert!(frame_type_word_is_camera(3));
    assert!(frame_type_word_is_sound(4));
    assert!(frame_type_word_is_sector(5));
    assert!(frame_type_word_is_occluder(12));
    assert!(frame_type_word_is_scene(13));
    assert!(frame_type_word_is_area(14));
    assert!(frame_type_word_is_shadow(15));
    assert!(frame_type_word_is_landscape(16));
    assert!(frame_type_word_is_emitor(17));
    assert!(!frame_type_word_is_null(1));
    assert!(!frame_type_word_is_visual(0));
    assert!(!frame_type_word_is_light(1));
    assert!(!frame_type_word_is_camera(2));
    assert!(!frame_type_word_is_sound(5));
    assert!(!frame_type_word_is_sector(4));
    assert!(!frame_type_word_is_occluder(13));
    assert!(!frame_type_word_is_scene(14));
    assert!(!frame_type_word_is_area(13));
    assert!(!frame_type_word_is_shadow(14));
    assert!(!frame_type_word_is_landscape(17));
    assert!(!frame_type_word_is_emitor(16));
    assert!(!frame_type_word_is_visual(u32::MAX));
    assert!(!frame_type_word_is_scene(u32::MAX));
}

#[test]
fn frame_type_bound_helpers_match_last_sentinel() {
    // Working names for the FRAME_LAST bound (mafia-re ls3df/I3D/I3D.h:81:
    // 18 is the count; the 4ds loader refuses a type from here on): no
    // LS3DF FUNCTION address exists for a standalone reader.
    assert!(frame_type_word_is_last(18));
    assert!(!frame_type_word_is_last(17));
    assert!(!frame_type_word_is_last(0));
    assert!(!frame_type_word_is_last(u32::MAX));
    assert!(frame_type_in_valid_range(0));
    assert!(frame_type_in_valid_range(17));
    assert!(!frame_type_in_valid_range(18));
    assert!(!frame_type_in_valid_range(u32::MAX));
    assert!(frame_type_loader_refuses(18));
    assert!(frame_type_loader_refuses(u32::MAX));
    assert!(!frame_type_loader_refuses(0));
    assert!(!frame_type_loader_refuses(17));
    assert_eq!(
        frame_type_in_valid_range(17),
        !frame_type_loader_refuses(17)
    );
    assert_eq!(
        frame_type_in_valid_range(18),
        !frame_type_loader_refuses(18)
    );
}
#[test]
fn link_old_chain_clear_mask_drops_other_two_kinds() {
    // Working name for the LinkTo old-chain clearing (I3d_frame.cpp:508-528):
    // no LS3DF FUNCTION address exists for a standalone reader (ledger
    // RVA 0x1b9d0 is occupied, not claimed here).
    assert_eq!(
        link_to_old_chain_clear_mask(FrameKind::Sector),
        0x40000 | 0x100000
    );
    assert_eq!(
        link_to_old_chain_clear_mask(FrameKind::Occluder),
        0x40000 | 0x80000
    );
    assert_eq!(
        link_to_old_chain_clear_mask(FrameKind::Area),
        0x80000 | 0x100000
    );
    assert_eq!(
        link_to_old_chain_clear_mask(FrameKind::Model),
        0x40000 | 0x80000 | 0x100000
    );
    assert_eq!(
        link_to_old_chain_clear_mask(FrameKind::Dummy),
        0x40000 | 0x80000 | 0x100000
    );
}
#[test]
fn link_follow_up_prefers_update_over_discard() {
    // Working name for the LinkTo follow-up dispatch (I3d_frame.cpp:498-501):
    // no LS3DF FUNCTION address exists for a standalone reader (ledger
    // RVA 0x1b9d0 is occupied, not claimed here).
    assert_eq!(link_to_follow_up(0), LinkToFollowUp::None);
    assert_eq!(link_to_follow_up(I3DLINK_UPDMATRIX), LinkToFollowUp::None);
    assert_eq!(
        link_to_follow_up(I3DLINK_DISCARD_BOUND),
        LinkToFollowUp::DiscardBoundVolume
    );
    assert_eq!(link_to_follow_up(I3DLINK_UPDATE), LinkToFollowUp::Update);
    assert_eq!(
        link_to_follow_up(I3DLINK_UPDATE | I3DLINK_DISCARD_BOUND),
        LinkToFollowUp::Update
    );
    assert_eq!(link_to_follow_up(u32::MAX), LinkToFollowUp::Update);
}
#[test]
fn remove_child_case_covers_all_sibling_shapes() {
    // Working name for the RemoveChild structural cases
    // (I3d_frame.cpp:586-600): no LS3DF FUNCTION address exists for a
    // standalone reader (ledger RVA 0x1bf20 is occupied, not claimed here).
    assert_eq!(frame_remove_child_case(true, true), RemoveChildCase::Middle);
    assert_eq!(
        frame_remove_child_case(true, false),
        RemoveChildCase::Middle
    );
    assert_eq!(frame_remove_child_case(false, true), RemoveChildCase::First);
    assert_eq!(frame_remove_child_case(false, false), RemoveChildCase::Only);
}
#[test]
fn set_name_null_gate_clears_stored_name() {
    // Working name for the SetName null gate (I3d_frame.cpp:361-364):
    // occupied body (ledger 0x1b6f0), no RVA claimed here.
    assert!(frame_set_name_null_clears(None));
    assert!(!frame_set_name_null_clears(Some(b"model.frame")));
    assert!(!frame_set_name_null_clears(Some(b"")));
}
#[test]
fn set_name_pointer_identity_is_a_noop() {
    // Working name for the pointer-identity early-out of
    // I3D_frame::SetName (I3d_frame.cpp:352-356): occupied body
    // (ledger 0x1b6f0), no RVA claimed here. Identity reports noop
    // before any byte compare.
    assert!(frame_set_name_pointer_identity_noop(true));
    assert!(!frame_set_name_pointer_identity_noop(false));
}
#[test]
fn set_name_alloc_len_counts_terminator() {
    // Working name for the SetName buffer size (I3d_frame.cpp:366):
    // `strlen + 1`; occupied body (ledger 0x1b6f0), no RVA claimed
    // here. Overflow reports None instead of the native fatal path.
    assert_eq!(frame_set_name_alloc_len(0), Some(1));
    assert_eq!(frame_set_name_alloc_len(11), Some(12));
    assert_eq!(frame_set_name_alloc_len(usize::MAX), None);
}
#[test]
fn reset_model_name_collapse_is_noop() {
    // Working name for the ResetModelName collapse
    // (I3d_frame.cpp:407-408): occupied body (overlay 0x1b8f0), no RVA
    // claimed here.
    assert!(frame_reset_model_name_is_noop(true));
    assert!(!frame_reset_model_name_is_noop(false));
}
#[test]
fn set_model_name_layout_counts_dot_and_terminator() {
    // Working name for the SetModelName buffer layout
    // (I3d_frame.cpp:385,397): occupied body (overlay 0x1b800), no RVA
    // claimed here.
    assert_eq!(frame_set_model_name_layout(5, 4), Some((11, 6)));
    assert_eq!(frame_set_model_name_layout(0, 0), Some((2, 1)));
    assert_eq!(frame_set_model_name_layout(usize::MAX, 1), None);
}
#[test]
fn add_child_count_limb_sets_one_or_increments() {
    // Working name for the count limb of I3D_frame::AddChild
    // (I3d_frame.cpp:559-577): occupied body (overlay 0x1bea0), no RVA
    // claimed here. An empty child list stores one; otherwise the
    // stored count increments with native two's-complement wrap.
    assert_eq!(frame_add_child_result_count(true, 0), 1);
    assert_eq!(frame_add_child_result_count(true, 41), 1);
    assert_eq!(frame_add_child_result_count(false, 0), 1);
    assert_eq!(frame_add_child_result_count(false, 1), 2);
    assert_eq!(frame_add_child_result_count(false, 7), 8);
    assert_eq!(frame_add_child_result_count(false, u32::MAX), 0);
}
#[test]
fn update_children_bump_gate_needs_changed_word() {
    // Working name for the UpdateChildren count gate
    // (I3d_frame.cpp:887-892, ledger 0x1ca60): occupied body, no RVA
    // claimed here.
    assert!(frame_update_children_bumps_count(0x4000_0000));
    assert!(frame_update_children_bumps_count(0x2000));
    assert!(frame_update_children_bumps_count(u32::MAX));
    assert!(!frame_update_children_bumps_count(0));
    assert!(!frame_update_children_bumps_count(0x40));
}
#[test]
fn discard_hr_bound_vol_ancestor_step_stops_cleanly() {
    // Working name for one DiscardHRBoundVol ancestor step
    // (I3d_frame.cpp:936-942, ledger 0x1cc00): occupied body, no RVA
    // claimed here.
    assert_eq!(
        frame_discard_hr_bound_vol_ancestor_step(0x40, false),
        HrBoundAncestorStep::Clear
    );
    assert_eq!(
        frame_discard_hr_bound_vol_ancestor_step(0, false),
        HrBoundAncestorStep::Stop
    );
    assert_eq!(
        frame_discard_hr_bound_vol_ancestor_step(0x40, true),
        HrBoundAncestorStep::Stop
    );
    assert_eq!(
        frame_discard_hr_bound_vol_ancestor_step(u32::MAX, true),
        HrBoundAncestorStep::Stop
    );
}
#[test]
fn update_hr_bound_vol_source_dispatch_covers_kinds() {
    // Working name for the UpdateHRBoundVol source dispatch
    // (I3d_frame.cpp:954-964, overlay 0x1cc50): occupied body, no RVA
    // claimed here.
    assert_eq!(
        frame_update_hr_bound_vol_source_kind(true, false),
        HrBoundSource::MarkValidOnly
    );
    assert_eq!(
        frame_update_hr_bound_vol_source_kind(true, true),
        HrBoundSource::MarkValidOnly
    );
    assert_eq!(
        frame_update_hr_bound_vol_source_kind(false, true),
        HrBoundSource::CopyVisualBound
    );
    assert_eq!(
        frame_update_hr_bound_vol_source_kind(false, false),
        HrBoundSource::InvalidateBox
    );
}
#[test]
fn hr_bound_refresh_gates_report_cleared_bits_only() {
    // Working names for the GetHRBoundVolume/GetHRBoundVolumeW refresh
    // gates (I3D.h:5011-5016/536-541): no LS3DF FUNCTION entries exist
    // for standalone readers; occupied bodies 0x1cc50/0x1cf90 unclaimed.
    assert!(frame_hr_bound_needs_update(0));
    assert!(!frame_hr_bound_needs_update(0x40));
    assert!(frame_hr_bound_needs_update(u32::MAX & !0x40));
    assert!(!frame_hr_bound_needs_update(u32::MAX));
    assert!(frame_hr_bound_w_needs_update(0));
    assert!(!frame_hr_bound_w_needs_update(0x100));
    assert!(frame_hr_bound_w_needs_update(u32::MAX & !0x100));
    assert!(!frame_hr_bound_w_needs_update(u32::MAX));
}
#[test]
fn render_number_initial_and_child_empty_report_ctor_words() {
    // Working names for the m_RenderNumber -1 word (I3d_frame.cpp:62)
    // and the m_numChildren empty check (+0x11c): no LS3DF FUNCTION
    // entries exist for standalone readers.
    assert!(frame_render_number_is_initial(u32::MAX));
    assert!(!frame_render_number_is_initial(0));
    assert!(!frame_render_number_is_initial(41));
    assert!(frame_child_list_is_empty(0));
    assert!(!frame_child_list_is_empty(1));
    assert!(!frame_child_list_is_empty(u32::MAX));
}
#[test]
fn hierarchy_presence_readers_follow_live_links() {
    // Working names for GetParent/first-child/sibling presence
    // (I3D.h:5042-5046/678-679): only Game.exe copies exist
    // (0x47ad10 etc.), unclaimed here.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let child = graph.insert(I3dFrameState::model()).unwrap();
    assert!(!graph.frame_has_parent(parent).unwrap());
    assert!(!graph.frame_has_child(parent).unwrap());
    assert!(!graph.frame_has_next_sibling(child).unwrap());
    assert!(!graph.frame_has_prev_sibling(child).unwrap());
    graph.add_child(parent, child).unwrap();
    assert!(graph.frame_has_child(parent).unwrap());
    assert!(graph.frame_has_parent(child).unwrap());
    assert_eq!(
        graph.frame_has_next_sibling(parent),
        graph.frame_has_prev_sibling(parent)
    );
    assert_eq!(
        graph.frame_has_parent(FrameKey(u32::MAX)).unwrap_err(),
        FrameError::UnknownFrame(FrameKey(u32::MAX))
    );
}
#[test]
fn sibling_presence_distinguishes_next_and_prev() {
    // Same inline-only hierarchy links as above: prepend order puts the
    // second child first, so next/prev are not symmetric.
    let mut graph = I3dFrameGraph::default();
    let parent = graph.insert(I3dFrameState::model()).unwrap();
    let first = graph.insert(I3dFrameState::model()).unwrap();
    let second = graph.insert(I3dFrameState::model()).unwrap();
    graph.add_child(parent, first).unwrap();
    graph.add_child(parent, second).unwrap();
    let head = graph.frame_first_child_key(parent).unwrap().unwrap();
    assert_eq!(head, second);
    assert!(graph.frame_has_next_sibling(head).unwrap());
    assert!(!graph.frame_has_prev_sibling(head).unwrap());
    let tail = graph.frame_next_key(head).unwrap().unwrap();
    assert_eq!(tail, first);
    assert!(!graph.frame_has_next_sibling(tail).unwrap());
    assert!(graph.frame_has_prev_sibling(tail).unwrap());
}
#[test]
fn frame_name_empty_reports_missing_pointer() {
    // Working name for the GetName presence gate (I3D.h:583-587): no
    // LS3DF FUNCTION entry exists; only Game.exe 0x47ad00, unclaimed.
    assert!(frame_name_is_empty(false));
    assert!(!frame_name_is_empty(true));
}
#[test]
fn frame_orig_name_empty_reports_missing_pointer() {
    // Working name for the GetOrigName presence gate (I3D.h:589-593): no
    // LS3DF FUNCTION entry and no Game.exe copy exist.
    assert!(frame_orig_name_is_empty(false));
    assert!(!frame_orig_name_is_empty(true));
}
#[test]
fn frame_property_empty_reports_missing_pointer() {
    // Working name for the GetProperty presence gate (I3D.h:625-630,
    // game-only branch): no LS3DF FUNCTION entry exists.
    assert!(frame_property_is_empty(false));
    assert!(!frame_property_is_empty(true));
}
#[test]
fn frame_data_zero_reports_construction_word() {
    // Working name for the GetData word (I3D.h:595-600, +0x08): the
    // reference records no LS3DF FUNCTION entry for a standalone reader.
    assert!(frame_data_is_zero(0));
    assert!(!frame_data_is_zero(1));
    assert!(!frame_data_is_zero(u32::MAX));
}
#[test]
fn frame_scale_unit_reports_ctor_vector() {
    // Working name for the ctor scale (I3d_frame.cpp:42): GetScale
    // (I3D.h:478-481) has no LS3DF FUNCTION entry.
    assert!(frame_scale_is_unit([1.0, 1.0, 1.0]));
    assert!(!frame_scale_is_unit([0.0, 1.0, 1.0]));
    assert!(!frame_scale_is_unit([1.0, 1.0, 0.0]));
    assert!(!frame_scale_is_unit([f32::NAN, 1.0, 1.0]));
}
#[test]
fn frame_world_scale_initial_reports_ctor_word() {
    // Working name for the ctor world scale (I3d_frame.cpp:44): GetWorldScale
    // (I3D.h:519-528) exists only as Game.exe 0x47a7b0, unclaimed here.
    assert!(frame_world_scale_is_initial(1.0));
    assert!(!frame_world_scale_is_initial(0.0));
    assert!(!frame_world_scale_is_initial(2.0));
    assert!(!frame_world_scale_is_initial(f32::NAN));
}
#[test]
fn frame_update_count_initial_reports_zero_only() {
    // Working name for the ctor update count (I3d_frame.cpp:41): bumped only
    // inside occupied UpdateChildren 0x1c9a0, no standalone FUNCTION.
    assert!(frame_update_count_is_initial(0));
    assert!(!frame_update_count_is_initial(1));
    assert!(!frame_update_count_is_initial(u32::MAX));
}
#[test]
fn permissive_original_data_handles_link_to_and_assign_rotation_edge_cases() {
    // 1. assign_rotation rejects subnormal/non-finite in strict mode, succeeds in permissive.
    let mut strict = I3dFrameGraph::default();
    assert!(!strict.permissive_original_data());
    let sf = strict.insert(I3dFrameState::model()).unwrap();
    let bad_q = SQuat {
        wxyz: [f32::NAN, f32::from_bits(1), 0.0, 0.0],
    };
    assert_eq!(
        strict.assign_rotation(sf, bad_q),
        Err(FrameError::NumericDomain("Normalize"))
    );

    let mut perm = I3dFrameGraph::default();
    perm.set_permissive_original_data(true);
    assert!(perm.permissive_original_data());
    let pf = perm.insert(I3dFrameState::model()).unwrap();
    perm.assign_rotation(pf, bad_q).unwrap();
    assert_eq!(perm.state(pf).unwrap().rotation.wxyz, [1.0, 0.0, 0.0, 0.0]);

    // 2. LinkTo I3DLINK_UPDMATRIX with tiny unverified entry (`LinkTo multiply`).
    let mut strict = I3dFrameGraph::default();
    let sp = strict.insert(I3dFrameState::model()).unwrap();
    let sc = strict.insert(I3dFrameState::model()).unwrap();
    strict.projected_state_mut(sc).unwrap().world.elements[12] = 1e-15;
    assert_eq!(
        strict.link_to_with_flags(sc, Some(sp), I3DLINK_UPDMATRIX),
        Err(FrameError::NumericDomain("LinkTo multiply"))
    );

    let mut perm = I3dFrameGraph::default();
    perm.set_permissive_original_data(true);
    let pp = perm.insert(I3dFrameState::model()).unwrap();
    let pc = perm.insert(I3dFrameState::model()).unwrap();
    perm.projected_state_mut(pc).unwrap().world.elements[12] = 1e-15;
    perm.link_to_with_flags(pc, Some(pp), I3DLINK_UPDMATRIX)
        .unwrap();
    assert_eq!(perm.links(pc).unwrap().parent, Some(pp));

    // 3. LinkTo I3DLINK_UPDMATRIX with collinear forward/up (`DirectionFromVectorsUnavailable`).
    let mut strict = I3dFrameGraph::default();
    let sp = strict.insert(I3dFrameState::model()).unwrap();
    let sc = strict.insert(I3dFrameState::model()).unwrap();
    {
        let w = &mut strict.projected_state_mut(sc).unwrap().world.elements;
        w[4..7].copy_from_slice(&[0.0, 0.0, 1.0]);
        w[8..11].copy_from_slice(&[0.0, 0.0, 1.0]);
    }
    assert_eq!(
        strict.link_to_with_flags(sc, Some(sp), I3DLINK_UPDMATRIX),
        Err(FrameError::DirectionFromVectorsUnavailable)
    );

    let mut perm = I3dFrameGraph::default();
    perm.set_permissive_original_data(true);
    let pp = perm.insert(I3dFrameState::model()).unwrap();
    let pc = perm.insert(I3dFrameState::model()).unwrap();
    {
        let w = &mut perm.projected_state_mut(pc).unwrap().world.elements;
        w[4..7].copy_from_slice(&[0.0, 0.0, 1.0]);
        w[8..11].copy_from_slice(&[0.0, 0.0, 1.0]);
    }
    perm.link_to_with_flags(pc, Some(pp), I3DLINK_UPDMATRIX)
        .unwrap();
    let local = perm.state(pc).unwrap().local.elements;
    assert_eq!(&local[0..3], &[1.0, 0.0, 0.0]);
    assert_eq!(&local[4..7], &[0.0, 1.0, 0.0]);
    assert_eq!(&local[8..11], &[0.0, 0.0, 1.0]);
}

#[test]
fn assign_lensflare_parameter_respects_permissive_original_data() {
    // Non-lensflare owner: strict rejects, permissive ignores cleanly.
    let mut strict = I3dFrameGraph::default();
    let sm = strict.insert(I3dFrameState::model()).unwrap();
    assert_eq!(
        strict.assign_lensflare_parameter(sm, LensflareParameter::Size, 1.0),
        Err(FrameError::NumericDomain("lensflare owner"))
    );

    let mut perm = I3dFrameGraph::default();
    perm.set_permissive_original_data(true);
    let pm = perm.insert(I3dFrameState::model()).unwrap();
    perm.assign_lensflare_parameter(pm, LensflareParameter::Size, 1.0)
        .unwrap();

    // Lensflare owner with subnormal/NaN input: strict rejects, permissive flushes to 0.0.
    let sl = strict.insert(I3dFrameState::lensflare()).unwrap();
    assert!(matches!(
        strict.assign_lensflare_parameter(sl, LensflareParameter::Size, f32::from_bits(1)),
        Err(FrameError::LensflareParameterUnavailable(_))
    ));

    let pl = perm.insert(I3dFrameState::lensflare()).unwrap();
    perm.assign_lensflare_parameter(pl, LensflareParameter::Size, f32::from_bits(1))
        .unwrap();
    perm.assign_lensflare_parameter(pl, LensflareParameter::Intensity, f32::NAN)
        .unwrap();
    let params = perm.state(pl).unwrap().lensflare_parameters.unwrap();
    assert_eq!(params.size, 0.0);
    assert_eq!(params.intensity, 0.0);
}
