//! Door operations shared by script use and the game actor pass.
#![forbid(unsafe_code)]

use super::*;
use crate::script_scheduler::FrameReferenceId;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DoorSound {
    Open,
    Close,
    Locked,
}

pub(crate) trait DoorMotionHost {
    fn scene(&mut self) -> (&mut ModelArena, SceneKey);
    fn act_state_changed(&mut self) -> &mut bool;
    fn sound(
        &mut self,
        frame: Option<FrameReferenceId>,
        name: &[u8],
        lock_time: Option<&mut u32>,
    ) -> Result<(), String>;
}

impl DoorMotionHost for DoorGameInitOwners<'_> {
    fn scene(&mut self) -> (&mut ModelArena, SceneKey) {
        (self.arena, self.scene)
    }

    fn act_state_changed(&mut self) -> &mut bool {
        self.act_state_changed
    }

    fn sound(
        &mut self,
        _: Option<FrameReferenceId>,
        _: &[u8],
        _: Option<&mut u32>,
    ) -> Result<(), String> {
        if self.initialized {
            return Err(
                "C_door::SetState: a door sound would play (game initialized); the game_sounds option, game time and Play3DSound have no owner"
                    .into(),
            );
        }
        Ok(())
    }
}

impl ActorWorld {
    /// Gather keys in actor storage order without a linear actor lookup
    /// for each stationary actor in the level.
    pub(crate) fn moving_doors(&self) -> Vec<ActorReferenceId> {
        self.actors
            .iter()
            .filter(|entry| {
                entry.phase == ActorPhase::Ready
                    && entry.state.act_state() == ACTSTATE_ACTIVE
                    && entry.door.as_ref().is_some_and(|door| {
                        matches!(
                            door.motion_state(),
                            Some(DoorMotionState::Opening | DoorMotionState::Closing)
                        )
                    })
            })
            .map(|entry| entry.lifetime.reference())
            .collect()
    }

    // mafia-re 2a0d9f5 game/actors/C_door.cpp:98-130. Lock throttling must
    // store its timestamp before the cache and mixer are called.
    pub(super) fn door_play_sound(
        &mut self,
        owners: &mut impl DoorMotionHost,
        actor: ActorReferenceId,
        sound: DoorSound,
    ) -> Result<(), String> {
        let frame = self
            .state(actor)
            .map_err(|e| arena_error("door frame", e))?
            .frame;
        let door = self.door_mut(actor)?;
        if door.flags & DOORF_SILENT != 0 {
            return Ok(());
        }
        let buffer = match sound {
            DoorSound::Open => &door.open_sound,
            DoorSound::Close => &door.close_sound,
            DoorSound::Locked => &door.lock_sound,
        };
        let name = buffer.split(|&byte| byte == 0).next().unwrap_or_default();
        if !name.is_empty() {
            let lock_time = (sound == DoorSound::Locked).then_some(&mut door.lock_sound_time);
            owners.sound(frame, name, lock_time)?;
        }
        Ok(())
    }

    // mafia-re 2a0d9f5 game/actors/C_door.cpp:405-422. NO_USE is a
    // permanent property of passive/linked leaves. USING tracks membership.
    pub(crate) fn door_enable_using(
        &mut self,
        actor: ActorReferenceId,
        enabled: bool,
        using: &mut UsingObjects,
    ) -> Result<(), String> {
        let door = self.door_mut(actor)?;
        if door.flags & DOORF_NO_USE != 0 || (door.flags & DOORF_USING != 0) == enabled {
            return Ok(());
        }
        let object = UsingObjectId::Door(actor);
        if enabled {
            using.add_object(UsingObjectEntry {
                object,
                flags: door.using_object.flags,
                frame: door.using_object.frame,
            });
            door.flags |= DOORF_USING;
        } else {
            using.del_object(object)?;
            door.flags &= !DOORF_USING;
        }
        door.using_listed = enabled;
        Ok(())
    }

    // mafia-re 2a0d9f5 game/mission/C_program.cpp:5393-5408 and
    // game/actors/C_door.cpp:581-586. The immediate pose always says OPEN,
    // even at zero. It does not notify the linked door or change act state.
    pub(crate) fn door_set_open_pose(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
        percent: f32,
    ) -> Result<(), String> {
        let door = self.door_mut(actor)?;
        let open = mul(percent, 0.01).clamp(0.0, 1.0);
        door.angle = mul(open, door.max_angle);
        door.state = DoorMotionState::Open as u32;
        let frame = self.door_frame_key(arena, actor)?;
        self.door_turn_frame(arena, collision, actor, frame)
    }

    // mafia-re 2a0d9f5 game/actors/C_door.cpp:152-180. Round the elapsed
    // time and each arithmetic operation to PC binary32. Endpoint stores and
    // the opposite use action precede TurnFrame, including on its error path.
    pub(crate) fn tick_door_motion(
        &mut self,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
        actor: ActorReferenceId,
        dt_ms: u32,
        changed: &mut bool,
    ) -> Result<(), String> {
        let door = self.door_mut(actor)?;
        let time = dt_ms as f32;
        crate::native_precision::record_precision(f64::from(time) != f64::from(dt_ms));
        let endpoint = match door.motion_state() {
            Some(DoorMotionState::Opening) => {
                door.angle = add(door.angle, mul(time, door.open_speed));
                (door.angle >= door.max_angle).then_some((
                    door.max_angle,
                    DoorMotionState::Open,
                    USING_ACTION_CLOSE_DOOR,
                ))
            }
            Some(DoorMotionState::Closing) => {
                door.angle = sub(door.angle, mul(time, door.close_speed));
                (door.angle <= 0.0).then_some((
                    0.0,
                    DoorMotionState::Closed,
                    USING_ACTION_OPEN_DOOR,
                ))
            }
            _ => return Ok(()),
        };
        if let Some((angle, state, action)) = endpoint {
            door.angle = angle;
            door.state = state as u32;
            self.set_actor_act_state(actor, ACTSTATE_INACTIVE, Some(changed))
                .map_err(|error| arena_error("door SetActState", error))?;
            let door = self.door_mut(actor)?;
            if door.flags & DOORF_NO_USE == 0 {
                door.using_object.item.ammo_loaded = action;
            }
        }
        let frame = self.door_frame_key(arena, actor)?;
        self.door_turn_frame(arena, collision, actor, frame)
    }
}
