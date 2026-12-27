//! Exercise the real session grid and the inventory throw separately from
//! blast occlusion. A blocked throw must already be on the near side when
//! its event is handed to the damage pass.
#![forbid(unsafe_code)]

use super::*;
use crate::game_collision::DynamicCollisionGrid;
use crate::grenade_explosions::{ExplosionEvent, PROJECTILE_RADIUS_M};
use crate::human_actor::{create_dyn_colls, erase_dyn_colls};
use crate::mission_load_session::collision_response::{ceiling_at, low_wall, wall_at_five};

const HAND: [f32; 3] = [0.25, 1.45, 0.0];
const FORWARD: [f32; 3] = [0.0, 0.0, 1.0];

#[test]
fn inventory_throws_hit_the_wall_before_the_live_entity_behind_it() {
    for (key, id, kind) in [
        (5, 5, ThrowableKind::Molotov),
        (6, 15, ThrowableKind::FragGrenade),
    ] {
        with_player(|s| {
            s.collision = wall_at_five();
            let victim = spawn_victim(s);
            *inventory(s).pocket_mut(0).unwrap() = GameItem::new(id, 0, 0);
            tick(s, 16, select(key));
            assert_drawn(s, key, id);
            tick(
                s,
                16,
                GameplayInputState {
                    fire_weapon: true,
                    ..Default::default()
                },
            );
            assert_eq!(s.gameplay_tick.grenade_explosions.projectiles[0].kind, kind);
            advance(s, 484);
            let fx = &s.gameplay_tick.grenade_explosions;
            match kind {
                ThrowableKind::Molotov => {
                    assert!(fx.projectiles.is_empty());
                    let pool = fx
                        .fire_zones
                        .iter()
                        .find(|zone| !zone.is_small_fire)
                        .unwrap();
                    assert!((4.87..4.89).contains(&pool.pos[2]), "{pool:?}");
                    assert!((1.85..2.05).contains(&pool.pos[1]));
                    advance(s, 1000);
                }
                ThrowableKind::FragGrenade => {
                    let grenade = fx.projectiles[0];
                    assert_eq!((grenade.bounces, grenade.fuse_remaining_ms), (1, 4500));
                    assert!(grenade.pos[2] < 4.8 && grenade.vel[2] < 0.0);
                    assert!(fx.explosions.is_empty());
                    advance(s, 4499);
                    let fx = &s.gameplay_tick.grenade_explosions;
                    assert_eq!(fx.projectiles[0].fuse_remaining_ms, 1);
                    assert!(fx.projectiles[0].pos[2] < 5.0);
                    assert!(fx.explosions.is_empty());
                    tick(s, 1, Default::default());
                    let fx = &s.gameplay_tick.grenade_explosions;
                    assert!(fx.projectiles.is_empty());
                    assert_eq!(fx.explosions.len(), 1);
                    assert!(fx.explosions[0].pos[2] < 5.0);
                }
            }
            check_victim(s, victim, false);
        });
    }
}

fn launch(s: &mut MissionLoadSession, kind: ThrowableKind, velocity: [f32; 3]) {
    let fx = &mut s.gameplay_tick.grenade_explosions;
    assert!(fx.throw_projectile(kind, HAND, FORWARD, 0.0));
    fx.projectiles.last_mut().unwrap().vel = velocity;
}

fn bottle_event(s: &mut MissionLoadSession) -> ExplosionEvent {
    let events = s.tick_throwables(83, 0.0).unwrap();
    assert_eq!(events.len(), 1);
    assert!(events[0].is_fire);
    events[0]
}

fn install_grid(s: &mut MissionLoadSession) {
    s.collision
        .install_dynamic_grid_for_test(DynamicCollisionGrid {
            min_x: -10.0,
            min_z: -10.0,
            cell_size_x: 5.0,
            cell_size_z: 5.0,
            width: 4,
            height: 4,
        });
}

fn thin_box(s: &mut MissionLoadSession, z: f32) {
    let scene = s.scene().unwrap().unwrap();
    let sector = s.arena.scene_primary_sector(scene).unwrap().frame();
    let root = s.arena.create_dummy_frame().unwrap();
    let child = s.arena.create_dummy_frame().unwrap();
    s.arena.set_frame_position(root, [0.25, 1.45, z]).unwrap();
    s.arena.link_frame(root, Some(sector), 0).unwrap();
    s.arena.scene_add_frame(scene, root).unwrap();
    s.arena.link_frame(child, Some(root), 0).unwrap();
    s.arena.scene_add_frame(scene, child).unwrap();
    s.arena
        .set_hr_bounds_for_test(child, [[-0.5, -0.5, -0.01], [0.5, 0.5, 0.01]]);
    s.arena.release(child).unwrap();
    s.arena.release(root).unwrap();
    s.place_dropped_box(s.arena.lookup_reference(root), 7)
        .unwrap();
}

#[test]
fn nearest_live_obb_or_klz_surface_wins_even_inside_one_fast_step() {
    with_player(|s| {
        s.collision = wall_at_five();
        install_grid(s);
        thin_box(s, 6.0);
        thin_box(s, 2.25);
        assert_eq!(s.collision.dynamic_entry_count(), 2);
        // One 10 ms chord crosses both 2 cm boxes and the wall.
        let fast = [0.0, 0.0, 800.0];
        launch(s, ThrowableKind::Molotov, fast);
        launch(s, ThrowableKind::FragGrenade, fast);
        let fire = bottle_event(s);
        assert!((fire.pos[2] - (2.24 - PROJECTILE_RADIUS_M)).abs() < 0.001);
        let grenade = s.gameplay_tick.grenade_explosions.projectiles[0];
        assert_eq!((grenade.bounces, grenade.fuse_remaining_ms), (1, 4917));
        assert!(grenade.vel[2] < 0.0 && grenade.pos[2] < 0.0);
        s.release_placed_boxes().unwrap();
        thin_box(s, 6.0);
        launch(s, ThrowableKind::Molotov, fast);
        assert!((bottle_event(s).pos[2] - (5.0 - PROJECTILE_RADIUS_M)).abs() < 0.001);
        s.release_placed_boxes().unwrap();
        assert_eq!(s.collision.dynamic_entry_count(), 0);
    });
}

#[test]
fn dynamic_only_grid_obeys_the_upper_exclusion_and_rejects_a_missing_owner() {
    with_player(|s| {
        install_grid(s);
        let scene = s.scene().unwrap().unwrap();
        let (actor, root) =
            spawn_dummy_actor(s, scene, human::ACTOR_ENTITY, [0.25, 1.45, 2.0], FORWARD);
        let base = s.arena.create_dummy_frame().unwrap();
        s.arena.set_frame_position(base, [0.0, 0.0, -1.0]).unwrap();
        s.arena.link_frame(base, Some(root), 0).unwrap();
        s.arena.scene_add_frame(scene, base).unwrap();
        s.arena.release(base).unwrap();
        let frame = s.arena.lookup_reference(root);
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        let npc = world.human_mut(actor).unwrap();
        assert!(create_dyn_colls(
            npc,
            actor,
            root,
            Some(frame),
            Some(base),
            &mut s.collision,
            |key| s.arena.frame_world_position(key).unwrap(),
        )
        .unwrap());
        let lower = npc.runtime.coll_objects[0].take().unwrap();
        let near_z = lower.sphere_pos[2] - lower.sphere_radius - PROJECTILE_RADIUS_M;
        assert_eq!(s.collision.dynamic_entry_count(), 2);
        detonate_next_tick(s, [0.0; 3]);
        launch(s, ThrowableKind::Molotov, [0.0, 0.0, 120.0]);
        let before = s.gameplay_tick.grenade_explosions.clone();
        assert!(s
            .tick_throwables(83, 0.0)
            .unwrap_err()
            .contains("MissingDynamicObject"));
        assert_eq!(s.gameplay_tick.grenade_explosions, before);
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        world.human_mut(actor).unwrap().runtime.coll_objects[0] = Some(lower);
        let events = s.tick_throwables(83, 0.0).unwrap();
        assert_eq!(events.len(), 2);
        assert!(!events[0].is_fire && events[1].is_fire);
        assert!((events[1].pos[2] - near_z).abs() < 0.001, "{events:?}");
        let world = &mut s.loader.as_mut().unwrap().content.actors.world;
        assert_eq!(
            erase_dyn_colls(world.human_mut(actor).unwrap(), &mut s.collision).unwrap(),
            2
        );
    });
}

#[test]
fn a_clear_arc_crosses_low_cover_but_an_upward_throw_hits_the_ceiling() {
    with_player(|s| {
        s.collision = low_wall(5.0, 1.2);
        launch(s, ThrowableKind::Molotov, [0.0, 3.0, 14.0]);
        assert!(s.tick_throwables(500, 0.0).unwrap().is_empty());
        let clear = s.gameplay_tick.grenade_explosions.projectiles[0];
        assert!(clear.pos[2] > 6.9 && clear.pos[1] > 1.7);
        assert_eq!(clear.bounces, 0);
        s.gameplay_tick.grenade_explosions.clear();
        s.collision = ceiling_at(2.0);
        launch(s, ThrowableKind::Molotov, [0.0, 30.0, 0.0]);
        launch(s, ThrowableKind::FragGrenade, [0.0, 30.0, 0.0]);
        assert!((bottle_event(s).pos[1] - (2.0 - PROJECTILE_RADIUS_M)).abs() < 0.001);
        let grenade = s.gameplay_tick.grenade_explosions.projectiles[0];
        assert_eq!(grenade.bounces, 1);
        assert!(grenade.vel[1] < 0.0 && !grenade.at_rest);
    });
}
