//! Host route selection over the live mission web. The heap and choice of
//! ingress are host policy, not ai_wayfind::FindWaySHORTEST or ai_path.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, MissionLoadSession, MAX_FOOT_STEP_HEIGHT_M};
use crate::entity_actor::game_init::ScriptWalkRoute;
use crate::mission_components::{WebPathNodeView, WebPathView, WEBF_BLOCKED, WEBF_ONEWAY};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

// mafia-re 2a0d9f5 game/ai/jp_ai_entity.h:142, game/ai/pathweb.h:26-57.
// MOVE passes the walk, pedestrian and passage mask at Game.exe RVA 0x11fef5.
const WALK_MASK: u16 = 0x13;

fn node<'a>(web: &WebPathView<'a>, index: usize) -> Result<WebPathNodeView<'a>, String> {
    web.node(index)
        .ok_or_else(|| format!("script walk: web node {index} is not live"))
}

pub(super) fn point(web: &WebPathView<'_>, index: usize) -> Result<[f32; 3], String> {
    let pos = node(web, index)?.pos();
    if !pos.into_iter().all(f32::is_finite) {
        return Err(format!("non-finite script point at web node {index}"));
    }
    Ok(pos)
}

// A terminal node on a directed path also has zero outgoing edges. Even
// a forbidden incoming edge makes it part of the authored graph.
fn has_incoming_edge(web: &WebPathView<'_>, end: usize) -> Result<bool, String> {
    for index in 0..web.node_count() as usize {
        let current = node(web, index)?;
        for slot in 0..usize::from(current.connection_count()) {
            let edge = current
                .connection(slot)
                .ok_or_else(|| format!("missing script walk edge {index}/{slot}"))?;
            if usize::from(edge.node_index) == end {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn live_web(session: &MissionLoadSession) -> Result<WebPathView<'_>, String> {
    session
        .navigation
        .web_path()
        .ok_or_else(|| "lost the mission web during MOVE".into())
}

pub(super) fn clear_leg(
    session: &mut MissionLoadSession,
    from: [f32; 3],
    to: [f32; 3],
    retrying: Option<ActorReferenceId>,
) -> Result<bool, String> {
    // The host's step limit is relative to the last patch of ground, not
    // the height at the start of the entire leg. Use a 50 ms running stride
    // for nearby points. Bound work for distant candidates in a large web.
    // These are passive probes. Actual steps still open doors and repeat
    // the collision checks at the human's current speed and posture.
    const STRIDE: f32 = 0.25;
    const MAX_SAMPLES: usize = 64;
    let length = super::separation(from, to)?.0;
    let count = if session.collision.level().is_some() {
        ((length / STRIDE).ceil() as usize).clamp(1, MAX_SAMPLES)
    } else {
        1
    };
    let mut feet = from;
    for i in 1..=count {
        let next = if i == count {
            to
        } else {
            let t = i as f32 / count as f32;
            [
                from[0] + (to[0] - from[0]) * t,
                feet[1],
                from[2] + (to[2] - from[2]) * t,
            ]
        };
        let motion = session.resolve_session_npc_move(feet, next);
        if motion.hit_wall || motion.hit_step {
            return Ok(false);
        }
        if let Some(actor) = retrying {
            if session
                .on_foot_dynamic_hit(actor, feet, motion.pos)?
                .is_some()
            {
                return Ok(false);
            }
        }
        feet = motion.pos;
    }
    Ok((feet[1] - to[1]).abs() <= MAX_FOOT_STEP_HEIGHT_M)
}

// Game.exe RVAs 0x101b3e-0x101b59 and 0x1028ee-0x102942, REA
// ev_9c6dd5e2a8fe and ev_bc439cadbb08. mafia-re 2a0d9f5
// game/ai/jp_ai_checkpoints.cpp:2186-2202,2383-2397. A corner has a
// strict three-dimensional reach. The last point never gets this shortcut.
// The host applies this rule to obstructed intermediate door approaches.
pub(super) fn doorway_exit(
    session: &MissionLoadSession,
    from: [f32; 3],
    route: &[usize],
) -> Result<Option<[f32; 3]>, String> {
    let [.., next, current] = route else {
        return Ok(None);
    };
    let web = live_web(session)?;
    let width = node(&web, *current)?.width_meters();
    let next_node = node(&web, *next)?;
    if super::separation(from, point(&web, *current)?)?.1 >= width * width
        || next_node.flags() & WEBF_BLOCKED != 0
        || session
            .gameplay_tick
            .mission_scripts
            .blocked_web_nodes
            .contains(&next_node.id())
    {
        return Ok(None);
    }
    Ok(Some(point(&web, *next)?))
}

// A host steering choice, never a change to the graph or collision mask.
// Only start a sidestep if both a short lateral sweep and the way out are
// clear. Walk at the human's actual speed and recheck contacts every tick.
pub(super) fn passage_time(
    session: &mut MissionLoadSession,
    actor: ActorReferenceId,
    from: [f32; 3],
    [vx, vz]: [f32; 2],
    exit: [f32; 3],
) -> Result<Option<f32>, String> {
    let speed = (vx * vx + vz * vz).sqrt();
    if !speed.is_finite() || speed == 0.0 {
        return Ok(None);
    }
    let radius = crate::human_move_coll::TEST_MOVE_COLL_RADII[0];
    for distance in [radius * 0.5, radius, radius * 1.5, radius * 2.0] {
        let seconds = distance / speed;
        let side = [from[0] + vx * seconds, from[1], from[2] + vz * seconds];
        if !clear_leg(session, from, side, Some(actor))? {
            break;
        }
        if clear_leg(session, side, exit, Some(actor))? {
            return Ok(Some(seconds));
        }
    }
    Ok(None)
}

/// Keep GetNearNode's choice (including ties) when it is reachable. If a
/// wall separates the actor from that node, try other entries by distance.
/// A clear entry with no legal graph path must still respect one-way links.
fn reachable_entry(
    session: &mut MissionLoadSession,
    from: [f32; 3],
    retrying: Option<ActorReferenceId>,
    blocked_web_nodes: &BTreeSet<u16>,
) -> Result<Option<usize>, String> {
    // mafia-re 2a0d9f5 game/ai/jp_ai_checkpoints.cpp:550-600. Game.exe
    // RVA 0xfb38a tests 16 before GetNearNode. A failed line check marks
    // one candidate at 0xfb474 and increments the count at 0xfb48b.
    // The host retains its body sweep and dynamic door retry for each leg.
    const ATTEMPTS: usize = crate::ai_sensors_wayfind::CHECKPOINT_TRIES as usize;
    let mut blocked = [0; ATTEMPTS];
    for attempt in 0..ATTEMPTS {
        let web = live_web(session)?;
        let candidate = web.get_near_node_excluding(from, -1.0, WALK_MASK, &blocked[..attempt])?;
        let Ok(index) = usize::try_from(candidate) else {
            break;
        };
        if blocked_web_nodes.contains(&node(&web, index)?.id()) {
            blocked[attempt] = index;
            continue;
        }
        let pos = point(&web, index)?;
        if clear_leg(session, from, pos, retrying)? {
            return Ok(Some(index));
        }
        blocked[attempt] = index;
    }
    Ok(None)
}

// mafia-re 2a0d9f5 game/ai/jp_ai_entity.cpp:11786-11803,16997-17018.
// Keep the context of each failed connection. Reprobe the actual endpoints
// on every retry instead of assigning the native AI's expiry times to the
// host. A different predecessor can still reach the same destination.
fn blocked_legs(
    session: &mut MissionLoadSession,
    actor: ActorReferenceId,
) -> Result<Vec<(usize, usize)>, String> {
    let path = &session
        .action_world()?
        .entity(actor)
        .map_err(super::actor_error)?
        .game_init_state()
        .action_manager
        .script_route;
    let mut candidates = path.blocked.clone();
    if let Some(leg) = path.previous.zip(path.next()) {
        if !candidates.contains(&leg) {
            candidates.push(leg);
        }
    }
    let mut blocked = Vec::new();
    for (a, b) in candidates {
        let web = live_web(session)?;
        let from = point(&web, a)?;
        let to = point(&web, b)?;
        if !clear_leg(session, from, to, Some(actor))? {
            blocked.push((a, b));
        }
    }
    Ok(blocked)
}

// Keep the host's half-metre cap. Only shorten a corner strictly inside
// its authored reach and with a clear path to the following point.
// mafia-re 2a0d9f5 game/ai/jp_ai_checkpoints.cpp:2186-2202 and
// game/ai/jp_ai_entity.cpp:11740-11752. A walker already at the marker
// uses the same ground tolerance as walk_web_point.
fn reached_entry(
    session: &mut MissionLoadSession,
    actor: ActorReferenceId,
    from: [f32; 3],
    start: usize,
    next: usize,
) -> Result<bool, String> {
    let web = live_web(session)?;
    let entry = point(&web, start)?;
    let (horizontal, squared, _) = super::separation(from, entry)?;
    if horizontal <= super::super::ARRIVAL_EPSILON
        && (entry[1] - from[1]).abs() <= MAX_FOOT_STEP_HEIGHT_M
    {
        return Ok(true);
    }
    let reach = node(&web, start)?.width_meters().min(0.5);
    if squared >= reach * reach {
        return Ok(false);
    }
    let exit = point(&web, next)?;
    clear_leg(session, from, exit, Some(actor))
}

pub(super) enum Destination {
    Node(usize),
    Door([f32; 3]),
}

/// A point authored without any links is one direct, collision-tested leg.
/// Keep the current route when a retry finds no alternative. In particular,
/// do not turn an obstructed final point into a successful arrival.
pub(super) fn plan(
    session: &mut MissionLoadSession,
    actor: ActorReferenceId,
    from: [f32; 3],
    target: Destination,
    retrying: bool,
    blocked_web_nodes: &BTreeSet<u16>,
) -> Result<Option<ScriptWalkRoute>, String> {
    let web = live_web(session)?;
    let end = match target {
        Destination::Node(index) => {
            let goal = node(&web, index)?;
            if goal.flags() & WEBF_BLOCKED != 0
                || goal.flags() & WALK_MASK == 0
                || blocked_web_nodes.contains(&goal.id())
            {
                return Ok(None);
            }
            if goal.connection_count() == 0 && !has_incoming_edge(&web, index)? {
                // There cannot be a web detour for an isolated marker.
                return Ok((!retrying).then(|| ScriptWalkRoute {
                    nodes: vec![index],
                    ..Default::default()
                }));
            }
            index
        }
        Destination::Door(door) => {
            let Ok(index) = usize::try_from(web.get_near_node(door, -1.0, WALK_MASK)?) else {
                return Ok(None);
            };
            if blocked_web_nodes.contains(&node(&web, index)?.id()) {
                return Ok(None);
            }
            index
        }
    };
    let Some(start) = reachable_entry(session, from, retrying.then_some(actor), blocked_web_nodes)?
    else {
        return Ok(None);
    };
    if let Destination::Door(door) = target {
        // Only use the web when it connects two nearby access points.
        // The last real step is always to the moving door.
        let web = live_web(session)?;
        let span = super::separation(from, door)?.1;
        if start == end
            || super::separation(from, point(&web, start)?)?.1 >= span
            || super::separation(door, point(&web, end)?)?.1 >= span
        {
            return Ok(None);
        }
    }
    if start == end {
        return Ok(Some(ScriptWalkRoute {
            nodes: vec![end],
            ..Default::default()
        }));
    }

    let blocked = if retrying {
        blocked_legs(session, actor)?
    } else {
        Vec::new()
    };
    let mut nodes = connected_steps(&live_web(session)?, start, end, &blocked, blocked_web_nodes)?;
    let Some(&next) = nodes.last() else {
        return Ok(None);
    };
    let previous = if reached_entry(session, actor, from, start, next)? {
        Some(start)
    } else {
        nodes.push(start);
        None
    };
    Ok(Some(ScriptWalkRoute {
        nodes,
        previous,
        blocked,
        no_detour: false,
    }))
}

fn connected_steps(
    web: &WebPathView<'_>,
    start: usize,
    end: usize,
    blocked: &[(usize, usize)],
    blocked_web_nodes: &BTreeSet<u16>,
) -> Result<Vec<usize>, String> {
    // Dijkstra over authored distances. Nonnegative finite binary32 costs
    // have the same ordering as their unsigned bits. Node index breaks ties.
    let mut best = vec![(f32::INFINITY, usize::MAX); web.node_count() as usize];
    best[start] = (0.0, start);
    let mut pending = BinaryHeap::from([Reverse((0u32, start))]);
    while let Some(Reverse((bits, current))) = pending.pop() {
        let cost = f32::from_bits(bits);
        if cost > best[current].0 {
            continue;
        }
        if current == end {
            let mut steps = vec![end];
            let mut previous = best[end].1;
            while previous != start {
                steps.push(previous);
                previous = best[previous].1;
            }
            return Ok(steps);
        }
        let here = node(web, current)?;
        for slot in 0..usize::from(here.connection_count()) {
            let edge = here
                .connection(slot)
                .ok_or_else(|| format!("missing script walk edge {current}/{slot}"))?;
            if edge.flags() & WALK_MASK == 0 || edge.flags() & (WEBF_BLOCKED | WEBF_ONEWAY) != 0 {
                continue;
            }
            let next = usize::from(edge.node_index);
            if blocked.contains(&(current, next)) {
                continue;
            }
            let next_node = node(web, next)?;
            let flags = next_node.flags();
            if flags & WEBF_BLOCKED != 0
                || flags & WALK_MASK == 0
                || blocked_web_nodes.contains(&next_node.id())
            {
                continue;
            }
            let distance = edge.distance();
            let candidate = cost + distance;
            if distance < 0.0 || !candidate.is_finite() {
                return Err(format!("invalid script walk distance {current}/{slot}"));
            }
            if candidate < best[next].0 {
                best[next] = (candidate, current);
                pending.push(Reverse((candidate.to_bits(), next)));
            }
        }
    }
    Ok(Vec::new())
}
