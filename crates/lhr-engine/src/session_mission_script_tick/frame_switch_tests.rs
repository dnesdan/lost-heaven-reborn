use super::*;
use crate::actor_world::set_frame_actor;
use crate::game_camera_begin::{CAMERA_C_CHASE, CAMERA_C_OVER};
use crate::game_housekeeping::ShadowTemplateEntry;
use crate::game_track_resources::{TrackFrameHandle, TrackProjectorSlot};
use crate::human_actor::ACTOR_CAR;

fn bind(m: &mut TestMission, actor: ActorReferenceId, frame: FrameKey, name: &[u8]) {
    let arena = &mut m.session.arena;
    arena.set_frame_name(frame, Some(name)).unwrap();
    let slot = arena.create_actor_data_record(Some(actor)).unwrap();
    set_frame_actor(arena, frame, Some(slot)).unwrap();
}

fn spawn(m: &mut TestMission, kind: u32, name: &[u8]) -> (ActorReferenceId, FrameKey) {
    let (actor, frame) =
        spawn_dummy_actor(&mut m.session, m.scene, kind, [1., 0., 0.], [0., 0., 1.]);
    bind(m, actor, frame, name);
    (actor, frame)
}

fn visible(m: &TestMission, frame: FrameKey) -> bool {
    m.session.arena.graph.frame_is_on(frame).unwrap()
}

fn projector(m: &mut TestMission, slot: usize, target: FrameKey) -> FrameKey {
    let arena = &mut m.session.arena;
    let frame = arena.create_dummy_frame().unwrap();
    let parent = arena.scene_primary_sector(m.scene).unwrap().frame();
    arena.link_frame(frame, Some(parent), 0).unwrap();
    arena.set_frame_on(frame, 1).unwrap();
    arena.scene_add_frame(m.scene, frame).unwrap();
    arena.release(frame).unwrap();
    m.session.track_resources.track_projectors[slot] = TrackProjectorSlot {
        hit_frame: Some(TrackFrameHandle(target.0)),
        frame: Some(TrackFrameHandle(frame.0)),
        ..Default::default()
    };
    frame
}

#[test]
fn frm_seton_hides_only_the_target_human_its_shadow_and_matching_projectors() {
    let mut m = TestMission::open(
        "targeted-human-switch",
        b"commandblock 1\ndim_frm 2\nfindframe 0,\"driver\"\nfindframe 1,\"extra\"\n\
          frm_seton 0,1\nfrm_seton 1,1\ncommandblock 0\n\
          frm_seton 1,0\nfrm_seton 1,1\nfrm_seton 1,1",
    );
    let (player, player_frame) = (m.player, m.player_frame);
    bind(&mut m, player, player_frame, b"driver");
    let (extra, extra_frame) = spawn(&mut m, ACTOR_ENTITY, b"extra");
    let (car, _) = spawn(&mut m, ACTOR_CAR, b"parked");
    let own = projector(&mut m, 0, extra_frame);
    let other = projector(&mut m, 1, player_frame);
    let another = projector(&mut m, 2, extra_frame);
    m.session.arena.set_frame_on(m.frame, 1).unwrap();
    let model = m
        .session
        .driver
        .create_shadow_frame(&mut m.session.arena, &m.session.resources, m.scene)
        .unwrap();
    m.session
        .game_lists
        .shadow_temp
        .push(ShadowTemplateEntry { model, name: None });

    m.script_tick();
    let shadow = |m: &TestMission, id| m.world().human(id).unwrap().runtime.shadow_frame;
    let player_shadow = shadow(&m, player).unwrap();
    let extra_shadow = shadow(&m, extra).unwrap();
    assert_ne!(player_shadow, extra_shadow);
    assert_eq!(m.session.game_lists.live_shadow_items.len(), 2);
    assert!(visible(&m, player_frame) && visible(&m, extra_frame));
    m.script_tick();
    assert!(!visible(&m, extra_frame));
    assert!(visible(&m, player_frame) && visible(&m, m.frame));
    assert_eq!(shadow(&m, extra), None);
    assert_eq!(shadow(&m, player), Some(player_shadow));
    assert!(m.session.arena.frame(extra_shadow).is_err());
    assert!(m.session.arena.frame(player_shadow).is_ok());
    assert_eq!(m.session.game_lists.live_shadow_items.len(), 1);
    assert!(!visible(&m, own) && !visible(&m, another));
    assert!(visible(&m, other));
    assert!(m.session.game_lists.frame_placements.is_empty());

    m.world_mut().human_mut(extra).unwrap().set_car(Some(car));
    m.script_tick();
    assert!(visible(&m, extra_frame));
    assert_eq!(shadow(&m, extra), None);
    m.world_mut().human_mut(extra).unwrap().set_car(None);
    m.script_tick();
    assert!(shadow(&m, extra).is_some());
    assert_eq!(shadow(&m, player), Some(player_shadow));
    // The test projectors are borrowed from the scene, as opposed to
    // objects created by TrackResources::intern_load.
    m.session.track_resources.track_projectors[..3].fill(TrackProjectorSlot::default());
    m.finish();
}

#[test]
fn frm_seton_chase_camera_protects_only_the_players_car_and_only_when_switching_on() {
    let mut m = TestMission::open(
        "chase-frame-switch",
        b"commandblock 1\ndim_frm 2\nfindframe 0,\"driven\"\nfindframe 1,\"unused\"\n\
          frm_seton 0,1\nfrm_seton 1,1\ncommandblock 0\nfrm_seton 0,1\nfrm_seton 0,0",
    );
    let (driven, first) = spawn(&mut m, ACTOR_CAR, b"driven");
    let (_, second) = spawn(&mut m, ACTOR_CAR, b"unused");
    let player = m.player;
    m.world_mut()
        .human_mut(player)
        .unwrap()
        .set_car(Some(driven));
    m.session.arena.set_frame_on(first, 0).unwrap();
    m.session.arena.set_frame_on(second, 0).unwrap();
    let mode = |m: &mut TestMission, requested| {
        m.session
            .camera_runtime
            .set_mode(&mut m.session.arena, requested, false)
            .unwrap();
    };
    mode(&mut m, CAMERA_C_CHASE);
    m.script_tick();
    assert!(!visible(&m, first) && visible(&m, second));
    mode(&mut m, CAMERA_C_OVER);
    m.script_tick();
    assert!(visible(&m, first));
    mode(&mut m, CAMERA_C_CHASE);
    m.script_tick();
    assert!(!visible(&m, first) && visible(&m, second));
    assert!(m.session.game_lists.frame_placements.is_empty());
    m.world_mut().human_mut(player).unwrap().set_car(None);
    m.finish();
}
