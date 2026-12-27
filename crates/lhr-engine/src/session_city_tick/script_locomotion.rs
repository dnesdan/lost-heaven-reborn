//! Host presentation for the script controller's on-foot motions. The
//! entity owns the action and the human owns its speed, posture and weapon.
//! The city tick already excludes explicit script playback, hit reactions,
//! seats and player or hostile models managed elsewhere before calling us.
#![forbid(unsafe_code)]

use super::{
    load_pedestrian_anim_set, ActiveMissionHumanState, AnimationSetKey, MissionLoadSession,
    ANIM_HUMAN_IDLE_PRIMARY,
};
use crate::human_actor::{
    ANIM_RUN1, ANIM_WALK1, WEAPON_KIND_PISTOL, WEAPON_KIND_RIFLE, WEAPON_KIND_SMG,
};
use crate::human_anim_blender::{
    catalog_codes_for, stride_synced_delta_ms, HumanAnimKey, HumanAnimSetCache,
    HumanLocomotionKind, HumanWeaponStance,
};
use crate::original_program::ScriptEntityAction;

pub(super) fn select(
    session: &mut MissionLoadSession,
    cache: &mut HumanAnimSetCache,
    person: &ActiveMissionHumanState,
    idle: Option<AnimationSetKey>,
    dt_ms: u32,
) -> Result<Option<(AnimationSetKey, i32)>, String> {
    let motion = motion(session, person, dt_ms);
    let code = motion.map_or(ANIM_HUMAN_IDLE_PRIMARY, |(key, _)| catalog_codes_for(key).0);
    let changed = session.changed_human_clip(person.actor, person.frame, code, Some(cache))?;
    let clip = changed.or_catalog(|| match motion {
        Some((key, _)) => cache
            .resolve_with(key, |code| load_pedestrian_anim_set(session, code))
            .or(idle),
        None => idle,
    });
    Ok(clip.map(|set| (set, motion.map_or(dt_ms as i32, |(_, delta)| delta))))
}

fn motion(
    session: &MissionLoadSession,
    person: &ActiveMissionHumanState,
    dt_ms: u32,
) -> Option<(HumanAnimKey, i32)> {
    if person.is_player || session.host_message_pump.mode().is_none() {
        return None;
    }
    let world = &session.loader.as_ref()?.content.actors.world;
    if world.state(person.actor).ok()?.frame_id()? != session.arena.lookup_reference(person.frame) {
        return None;
    }
    let init = world.entity(person.actor).ok()?.game_init_state();
    let job = init.action_manager.script_job?;
    let human = world.human(person.actor).ok()?;
    if !human.alive() || human.car().is_some() {
        return None;
    }
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:2774-2794. An unaimed
    // pistol keeps the ordinary walk. Carried objects use the base bank.
    let stance = match human.weapon_kind() {
        _ if human.carrying_box() || human.carrying_dead_body() => HumanWeaponStance::Unarmed,
        WEAPON_KIND_PISTOL if human.aimed() => HumanWeaponStance::Pistol,
        WEAPON_KIND_RIFLE | WEAPON_KIND_SMG => HumanWeaponStance::Smg,
        _ => HumanWeaponStance::Unarmed,
    };
    let motion = if init.script_walking != 0 {
        match human.next_anim_id() {
            ANIM_WALK1 => HumanLocomotionKind::Walk,
            ANIM_RUN1 => HumanLocomotionKind::Run,
            _ => return None,
        }
    } else if human.crouching() {
        HumanLocomotionKind::Idle
    } else if matches!(job.action, ScriptEntityAction::Fire { .. })
        && stance == HumanWeaponStance::Pistol
        && human.aimed()
    {
        // The shared aiming loop is a pistol pose. Do not select it for
        // long guns, nor synthesize a fire animation callback from a shot.
        HumanLocomotionKind::AlertAim
    } else {
        return None;
    };
    let [x, _, z] = human.velocity();
    let delta = stride_synced_delta_ms(dt_ms, (x * x + z * z).sqrt(), motion);
    let key = HumanAnimKey::new_crouched(stance, motion, human.crouching());
    Some((key, delta))
}
