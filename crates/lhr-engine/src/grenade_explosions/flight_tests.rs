use super::*;
use crate::grenade_explosions::{ExplosionEvent, GrenadeExplosionsState, ThrowableKind};

fn launch(state: &mut GrenadeExplosionsState, kind: ThrowableKind) {
    assert!(state.throw_projectile(kind, [0.25, 1.45, 0.0], [0.0, 0.0, 1.0], 0.0));
}

fn wall(segment: FlightSegment) -> Result<Option<FlightContact>, String> {
    let (from, ray) = segment.line();
    let hit = if ray[2] > 0.0 && from[2] < 5.0 && from[2] + ray[2] >= 5.0 {
        Some(segment.hit((5.0 - from[2]) / ray[2], [0.0, 0.0, -1.0])?)
    } else {
        None
    };
    Ok(segment.with_floor(0.0, hit))
}

fn throw_until_fuse(frame: u32) -> (ExplosionEvent, ThrownProjectile, ExplosionEvent) {
    let mut fx = GrenadeExplosionsState::new();
    launch(&mut fx, ThrowableKind::Molotov);
    launch(&mut fx, ThrowableKind::FragGrenade);
    let mut events = Vec::new();
    let mut elapsed = 0;
    for stop in [500, 4999] {
        while elapsed < stop {
            let step = frame.min(stop - elapsed);
            fx.tick_contacts_into(step, wall, &mut events).unwrap();
            elapsed += step;
            assert!(fx.projectiles.iter().all(|p| p.pos[2] < 5.0));
        }
        assert_eq!(events.len(), 1);
        assert!(events[0].is_fire);
        assert_eq!(fx.projectiles.len(), 1);
        if stop == 500 {
            let grenade = fx.projectiles[0];
            assert_eq!(grenade.bounces, 1);
            assert!(grenade.vel[2] < 0.0 && grenade.pos[2] < 4.0);
        }
    }
    let resting = fx.projectiles[0];
    assert!(resting.at_rest);
    assert_eq!(resting.fuse_remaining_ms, 1);
    fx.tick_contacts_into(1, wall, &mut events).unwrap();
    assert!(fx.projectiles.is_empty());
    assert_eq!(events.len(), 2);
    assert!(!events[1].is_fire);
    assert_eq!(events[1].pos, resting.pos);
    (events[0], resting, events[1])
}

#[test]
fn contact_and_bounce_consume_the_same_flight_time_across_frame_lengths() {
    let (fire, grenade, blast) = throw_until_fuse(1);
    for frame in [16, 50, 83, 5000] {
        let (other_fire, other_grenade, other_blast) = throw_until_fuse(frame);
        assert_eq!(other_grenade.bounces, grenade.bounces);
        for (one, other) in [(fire, other_fire), (blast, other_blast)] {
            let error = Vec3::from_array(one.pos).distance(Vec3::from_array(other.pos));
            assert!(error < 0.01, "{frame} ms: {one:?} vs {other:?}");
        }
    }
}

#[test]
fn a_fuse_inside_the_frame_limits_travel_before_an_obstruction() {
    let mut fx = GrenadeExplosionsState::new();
    launch(&mut fx, ThrowableKind::FragGrenade);
    fx.projectiles[0].vel = [0.0, 0.0, 400.0];
    fx.projectiles[0].fuse_remaining_ms = 5;
    let mut events = Vec::new();
    fx.tick_contacts_into(83, wall, &mut events).unwrap();
    assert_eq!(events.len(), 1);
    assert!((events[0].pos[2] - 2.0).abs() < 0.0001);
    assert!(fx.projectiles.is_empty());
}

#[test]
fn floor_and_body_contact_are_ordered_by_distance_not_query_order() {
    let segment = FlightSegment {
        start: Vec3::Y,
        step: Vec3::NEG_Y * 2.0,
        length: 2.0,
    };
    let below = segment.hit(0.8, [0.0, 1.0, 0.0]).unwrap();
    let above = segment.hit(0.2, [0.0, 1.0, 0.0]).unwrap();
    assert_eq!(
        segment.with_floor(0.0, Some(below)).unwrap().position.y,
        PROJECTILE_RADIUS_M
    );
    assert_eq!(
        segment.with_floor(0.0, Some(above)).unwrap().position,
        above.position
    );
    assert!(segment.hit(f32::NAN, [0.0, 1.0, 0.0]).is_err());
    assert!(segment.hit(0.25, [0.0; 3]).is_err());
}
