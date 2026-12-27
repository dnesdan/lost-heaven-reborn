use super::*;
use crate::actor_world::set_frame_actor;
use crate::game_housekeeping::FRAME_TYPE_MODEL;
use crate::mission_load_session::game_tick::tests::{four_ds_with_material, mesh_frame_bytes};
use crate::model_loading::ModelKey;

fn aimed_mesh() -> Vec<u8> {
    let mesh = mesh_frame_bytes(
        0,
        [0.; 3],
        b"pointer",
        &[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        &[[0, 1, 2]],
        None,
    );
    let mut aim = frame_prefix(7, 0, b"aim");
    aim[3..7].copy_from_slice(&2f32.to_le_bytes()); // non-axial position
    aim[11..15].copy_from_slice(&3f32.to_le_bytes());
    aim[43] = 0x11; // enabled
    aim.extend(1u16.to_le_bytes()); // TARGETF_LOOKAT
    aim.push(1);
    aim.extend(1u16.to_le_bytes()); // first frame, one-based
    four_ds_with_material(&[mesh, aim])
}

fn members(session: &MissionLoadSession, model: ModelKey) -> (FrameKey, FrameKey) {
    let arena = &session.arena;
    let member = |index| {
        arena
            .model(model)
            .unwrap()
            .frames
            .iter()
            .copied()
            .find(|&key| arena.frame(key).unwrap().source_index == Some(index))
            .unwrap()
    };
    let (mesh, target) = (member(0), member(1));
    assert_eq!(arena.target_state(target).unwrap().frames(), &[mesh]);
    (mesh, target)
}

#[test]
fn load_differences_cache_hit_remaps_a_lookat_mesh_without_touching_the_player() {
    let fixture = ScriptTestFixture::new("difference-aimed-mesh");
    fixture.write("Models/aimed.4ds", &aimed_mesh());
    let mut model = frame_record(FRAME_TYPE_MODEL, b"extra", b"holder");
    model.extend(name(b"aimed.i3d"));
    fixture.write(
        "diff/extra.chg",
        &chunk(CT_DIFF, &chunk(CT_DIFF_FRAME, &model)),
    );
    let (mut session, scene, mut scripts) = open(
        &fixture,
        b"loaddifferences \"extra.chg\"\ncleardifferences\nwait 3000",
    );
    let first = session
        .driver
        .create_model_frame(&mut session.arena, &session.resources, scene)
        .unwrap();
    session
        .arena
        .rename_original_model(first, Some(b"resident"))
        .unwrap();
    let primary = session.arena.scene_primary_sector(scene).unwrap().frame();
    session
        .arena
        .link_frame(first.root(), Some(primary), 0)
        .unwrap();
    assert_eq!(
        session
            .caches
            .open_static_model(
                &mut session.arena,
                &session.installation,
                first,
                b"aimed.i3d",
                &mut session.cache_memory,
            )
            .unwrap(),
        0
    );
    session.arena.scene_add_frame(scene, first.root()).unwrap();
    session.arena.release(first.root()).unwrap();
    let reference = session.arena.lookup_reference(first.root());
    let content = &mut session.loader.as_mut().unwrap().content;
    let player = content.create_mission_actor_for_test(crate::human_actor::ACTOR_PLAYER);
    content.actors.world.base_state_mut_for_test(player).frame = Some(reference);
    session.game_inline.set_player(Some(player));
    let slot = session
        .arena
        .create_actor_data_record(Some(player))
        .unwrap();
    set_frame_actor(&mut session.arena, first.root(), Some(slot)).unwrap();
    let cached = session
        .caches
        .model_open_progress()
        .unwrap()
        .cached_source
        .unwrap();
    let (original_mesh, _) = members(&session, first);
    let (cached_mesh, cached_target) = members(&session, cached);
    let original = session
        .arena
        .frame(cached_mesh)
        .unwrap()
        .source
        .as_ref()
        .unwrap();
    assert_ne!(
        session.arena.state(cached_mesh).unwrap().rotation.wxyz,
        original.frames[0].rotation_wxyz,
        "the first cache copy must have evaluated its own target",
    );
    session.arena.set_frame_on(original_mesh, 0).unwrap();
    step(&mut session, &mut scripts);
    let progress = session.caches.model_open_progress().unwrap();
    assert_eq!(progress.cached_source, Some(cached));
    assert!(progress.path.is_none());
    let extra = ModelKey(find(&session, scene, b"extra").unwrap());
    assert_eq!(progress.target, extra);
    let (copy, copy_target) = members(&session, extra);
    assert_ne!(copy_target, cached_target);
    let arena = &session.arena;
    assert_ne!(
        arena.frame_object_resources(copy).unwrap(),
        arena.frame_object_resources(cached_mesh).unwrap()
    );
    assert!(arena.graph.frame_is_on(copy).unwrap());
    assert!(!arena.graph.frame_is_on(original_mesh).unwrap());
    assert_eq!(get_frame_actor(arena, extra.root()).unwrap(), None);
    step(&mut session, &mut scripts);
    assert!(session.arena.frame(copy).is_err());
    assert_eq!(members(&session, cached), (cached_mesh, cached_target));
    assert_eq!(
        get_frame_actor(&session.arena, first.root()).unwrap(),
        Some(slot)
    );
    assert_eq!(session.arena.actor_data_record(slot).unwrap(), Some(player));
    assert_eq!(session.game_state().get_player(), Some(player));
    assert_eq!(members(&session, first).0, original_mesh);
    finish(session, scripts);
}
