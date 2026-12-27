use super::super::script_actions::tests::add_player;
use super::super::tests::{open_gameplay_test_session, spawn_dummy_actor, TestFixture};
use super::super::GameplayInputState;
use super::*;
use crate::actor_world::ACTSTATE_INACTIVE;
use crate::combat_gameplay::{CombatTarget, COLT_DAMAGE};
use crate::frame_transform::FrameKey;
use crate::human_actor::{
    ACTOR_ENTITY, HUMAN_PROPERTY_ENERGY, HUMAN_PROPERTY_ENERGY_LEG_R, HUMAN_PROPERTY_STRENGTH,
};
use crate::mission_load_session::{collision_response::wall_at_five, MissionOwnedCounts};
use crate::scene_ownership::SceneKey;

const FORWARD: [f32; 3] = [0.0, 0.0, 1.0];

struct Range {
    session: MissionLoadSession,
    scene: SceneKey,
    _fixture: TestFixture,
}

fn living(session: &mut MissionLoadSession, actor: ActorReferenceId) {
    let world = &mut session.loader.as_mut().unwrap().content.actors.world;
    world.state_mut_inner(actor).unwrap().set_alive(true);
    let human = world.human_mut(actor).unwrap();
    human.set_alive(true);
    human.set_wingman(-1, 0);
    human.runtime.car_action_time = -1;
    for property in HUMAN_PROPERTY_ENERGY..=HUMAN_PROPERTY_ENERGY_LEG_R {
        human
            .properties
            .set_component_bits(property, 100f32.to_bits());
        human
            .current_properties
            .set_component_bits(property, 100f32.to_bits());
    }
    human
        .current_properties
        .set_component_bits(HUMAN_PROPERTY_STRENGTH, 1f32.to_bits());
}

impl Range {
    fn open(tag: &str) -> Self {
        let fixture = TestFixture::new(tag);
        let (mut session, scene, _) = open_gameplay_test_session(&fixture);
        let player = add_player(&mut session, scene, [0.0; 3]);
        living(&mut session, player);
        session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        Self {
            session,
            scene,
            _fixture: fixture,
        }
    }

    fn target(&mut self, pos: [f32; 3]) -> (ActorReferenceId, FrameKey) {
        let (actor, frame) =
            spawn_dummy_actor(&mut self.session, self.scene, ACTOR_ENTITY, pos, FORWARD);
        living(&mut self.session, actor);
        (actor, frame)
    }

    fn energy(&self, actor: ActorReferenceId) -> f32 {
        self.session
            .loader
            .as_ref()
            .unwrap()
            .content
            .actors
            .world
            .human_property(actor, HUMAN_PROPERTY_ENERGY)
            .unwrap()
            .unwrap()
            .current
    }

    fn fire(&mut self, slot: Option<u8>) {
        self.session
            .tick_gameplay(
                16,
                &GameplayInputState {
                    select_weapon_slot: slot,
                    fire_weapon: true,
                    ..Default::default()
                },
            )
            .unwrap();
    }

    fn close(mut self) {
        self.session.release_gameplay_tick_host().unwrap();
        self.session.discard_terminal().unwrap();
        assert_eq!(
            self.session.owned_counts().unwrap(),
            MissionOwnedCounts::default()
        );
    }
}

#[test]
fn firearm_only_charges_the_first_live_actor_and_respects_cooldown() {
    let mut r = Range::open("player-target-order");
    let (far, _) = r.target([0.0, 0.0, 9.0]);
    let (near, _) = r.target([0.0, 0.0, 3.0]);
    let (hidden, _) = r.target([0.0, 0.0, 1.0]);
    r.session
        .loader
        .as_mut()
        .unwrap()
        .content
        .actors
        .world
        .set_actor_act_state(hidden, ACTSTATE_INACTIVE, Some(&mut false))
        .unwrap();
    let (above, _) = r.target([0.0, 3.0, 1.5]);
    let (behind, _) = r.target([0.0, 0.0, -1.0]);
    r.session.gameplay_tick.combat_targets.push(CombatTarget {
        id: 21,
        pos_xz: [0.0, 5.0],
        radius_m: 0.4,
        health: 100,
    });
    let ammo = r.session.gameplay_tick.weapons.active().loaded;
    r.fire(Some(1));
    r.fire(None);
    assert_eq!(r.energy(near), 100.0 - COLT_DAMAGE as f32);
    for other in [far, hidden, above, behind] {
        assert_eq!(r.energy(other), 100.0);
    }
    let gt = &r.session.gameplay_tick;
    assert_eq!(
        gt.combat_targets
            .iter()
            .find(|t| t.id == 21)
            .unwrap()
            .health,
        100
    );
    assert_eq!(gt.combat.hits_landed, 1);
    assert_eq!(gt.combat.shots_fired, 1);
    assert_eq!(gt.weapons.active().loaded, ammo - 1);
    assert!(gt.crosshair_hit_flash_ms > 0);
    assert_eq!(
        gt.ballistics_fx.tracers.last().unwrap().world_end,
        Some([0.0, 1.35, 3.0])
    );
    r.close();
}

#[test]
fn game_init_transfers_model_ownership_but_only_switching_it_off_hides_the_target() {
    use crate::game_collision::DynamicCollisionGrid;
    use crate::mission_load_session::human_player_game_init::tests::attach_human_rig;

    let mut r = Range::open("player-target-owner");
    let (actor, _) = r.target([0.0, 0.0, 3.0]);
    let model = attach_human_rig(&mut r.session, r.scene, actor);
    let root = model.root();
    r.session
        .arena
        .set_frame_position(root, [0., 0., 3.])
        .unwrap();
    r.session.arena.update_frame(root).unwrap();
    r.session
        .collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -100.,
            min_z: -100.,
            cell_size_x: 10.,
            cell_size_z: 10.,
            width: 20,
            height: 20,
        });
    r.session
        .human_game_init_in_session(r.scene, actor, false)
        .unwrap();
    let world = &r.session.loader.as_ref().unwrap().content.actors.world;
    assert!(world.human(actor).unwrap().runtime.scene_detached);
    let aim = |s: &mut MissionLoadSession| {
        s.aimed_mission_human([0., 1.35, 0.], FORWARD, 10., Attack::Bullet)
            .map(|hit| hit.actor)
    };
    assert_eq!(aim(&mut r.session), Some(actor));
    r.session.arena.set_frame_on(root, 0).unwrap();
    assert_eq!(aim(&mut r.session), None);
    r.session.arena.set_frame_on(root, 1).unwrap();
    r.fire(Some(1));
    assert_eq!(r.energy(actor), 100.0 - COLT_DAMAGE as f32);
    assert_eq!(r.session.gameplay_tick.combat.hits_landed, 1);
    r.session.human_game_done_in_session(actor).unwrap();
    r.close();
}

#[test]
fn the_displayed_chase_camera_centres_live_targets_at_three_distances() {
    for z in [3.0, 10.0, 40.0] {
        let mut r = Range::open("centred-third-person");
        let (target, _) = r.target([0.0, 0.1, z]);
        let (behind, _) = r.target([0.0, 0.1, -2.0]);
        for tick in 0..75 {
            let input = GameplayInputState {
                look_pitch_delta: if tick == 0 {
                    -(0.4f32 / 3.6).asin()
                } else {
                    0.0
                },
                ..Default::default()
            };
            r.session.tick_gameplay(16, &input).unwrap();
        }
        let (eye, ray) = r.session.gameplay_tick.camera_ray().unwrap();
        let delta = Vec3::new(0.0, 1.45, z) - Vec3::from_array(eye);
        assert!(
            delta.cross(Vec3::from_array(ray)).length() < 0.001,
            "z={z} {eye:?} {ray:?}"
        );
        r.fire(Some(1));
        assert_eq!(r.energy(target), 100.0 - COLT_DAMAGE as f32, "z={z}");
        assert_eq!(r.energy(behind), 100.0);
        r.close();
    }
}

#[test]
fn a_turn_and_recoil_use_the_smoothed_projection_until_the_next_frame() {
    let mut r = Range::open("centred-while-turning");
    r.session.gameplay_tick.combat.recoil_pitch_rad = 0.11;
    let report = r
        .session
        .tick_gameplay(
            16,
            &GameplayInputState {
                look_yaw_delta: 0.23,
                ..Default::default()
            },
        )
        .unwrap();
    let eye = Vec3::from_array(report.camera_pos);
    let direction = (Vec3::from_array(report.camera_target) - eye).normalize();
    let centre = eye + direction * 13.0;
    assert!((centre.x - centre.z * 0.23f32.tan()).abs() > 0.6);
    let (target, _) = r.target((centre - Vec3::Y * 1.35).to_array());
    r.session
        .tick_gameplay(
            16,
            &GameplayInputState {
                select_weapon_slot: Some(1),
                fire_weapon: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(r.energy(target), 100.0 - COLT_DAMAGE as f32);
    r.close();
}

#[test]
fn a_visible_target_above_cover_cannot_be_shot_through_the_barrel() {
    use crate::mission_load_session::collision_response::low_wall;
    for z in [0.2, 1.0] {
        let mut r = Range::open("barrel-cover");
        r.session.gameplay_tick.camera_distance_mode = 2;
        r.session.collision = low_wall(z, 1.55);
        let (target, _) = r.target([0.0, 0.30, 8.0]);
        let view = r
            .session
            .tick_gameplay(16, &GameplayInputState::default())
            .unwrap();
        assert!(view.camera_pos[1] > 1.6 && view.camera_target[1] > 1.6);
        r.fire(Some(1));
        assert_eq!(r.energy(target), 100.0, "wall at {z}");
        let gt = &r.session.gameplay_tick;
        assert_eq!((gt.combat.shots_fired, gt.combat.hits_landed), (1, 0));
        let end = gt.ballistics_fx.tracers.last().unwrap().world_end.unwrap();
        assert!((end[2] - z).abs() < 0.001, "wall at {z}, end={end:?}");
        r.close();
    }
}

#[test]
fn wall_intercepts_a_shot_before_it_can_charge_the_live_bank() {
    let mut r = Range::open("player-target-cover");
    let (target, _) = r.target([0.0, 0.0, 7.0]);
    r.session.collision = wall_at_five();
    r.fire(Some(1));
    assert_eq!(r.energy(target), 100.0);
    let gt = &r.session.gameplay_tick;
    assert_eq!(gt.combat.hits_landed, 0);
    assert_eq!(gt.combat.shots_fired, 1);
    assert_eq!(gt.crosshair_hit_flash_ms, 0);
    assert!((gt.ballistics_fx.tracers.last().unwrap().world_end.unwrap()[2] - 5.0).abs() < 1e-4);
    r.close();
}

#[test]
fn bat_and_unarmed_input_hit_the_live_human_once_without_a_firearm_round() {
    for (tag, slot, damage) in [("strike-bat", Some(4), 10.0), ("strike-fist", None, 4.0)] {
        let mut r = Range::open(tag);
        let (target, _) = r.target([0.0, 0.0, 1.0]);
        r.fire(slot);
        r.fire(None);
        assert_eq!(r.energy(target), 100.0 - damage);
        assert_eq!(r.session.gameplay_tick.combat.hits_landed, 1);
        assert_eq!(r.session.gameplay_tick.combat.shots_fired, 0);
        r.close();
    }
}

#[test]
fn moving_joint_frames_set_the_hit_part_and_the_unbiased_contact_depth() {
    let mut r = Range::open("player-target-bones");
    let (actor, root) = r.target([0.0, 0.0, 5.0]);
    let mut frames = Vec::new();
    for y in [1.0, 1.4, 1.55] {
        let arena = &mut r.session.arena;
        let key = arena.create_dummy_frame().unwrap();
        arena.link_frame(key, Some(root), 0).unwrap();
        arena.set_frame_position(key, [0.0, y, 0.0]).unwrap();
        arena.update_frame(key).unwrap();
        arena.scene_add_frame(r.scene, key).unwrap();
        arena.release(key).unwrap();
        assert_eq!(arena.frame_world_position(key).unwrap(), [0., y, 5.]);
        frames.push(key);
    }
    let world = &mut r.session.loader.as_mut().unwrap().content.actors.world;
    let skel = &mut world.human_mut(actor).unwrap().runtime.shot_skeleton;
    assert_eq!(
        skel.init(|name| match name {
            "back1" => Some(frames[0]),
            "back3" => Some(frames[1]),
            "neck" => Some(frames[2]),
            _ => None,
        }),
        3
    );
    let aim = |s: &mut MissionLoadSession, y| {
        s.aimed_mission_human([0.0, y, 0.0], FORWARD, 10.0, Attack::Bullet)
    };
    let head = aim(&mut r.session, 1.7).unwrap();
    assert_eq!(head.part, ShotHitPart::Head);
    assert!((head.point[2] - 5.0).abs() < 1e-4);
    assert_eq!(aim(&mut r.session, 1.15).unwrap().part, ShotHitPart::Body);
    assert!(aim(&mut r.session, 2.4).is_none());
    r.session
        .arena
        .set_frame_position(frames[2], [0.0, 1.41, 0.0])
        .unwrap();
    r.session.arena.update_frame(frames[2]).unwrap();
    assert!(aim(&mut r.session, 1.7).is_none());
    r.close();
}
