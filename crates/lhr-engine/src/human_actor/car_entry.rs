//! Car theft uses the same action state and timer as the other human actions.
#![forbid(unsafe_code)]

use super::{ActorReferenceId, HumanState, HUMAN_ACTION_STAND, HUMAN_ACTION_STEAL};

impl HumanState {
    // mafia-re 2a0d9f5 game/actors/C_player.cpp:1693-1714.
    pub(crate) fn begin_car_theft(&mut self, car: ActorReferenceId, duration_ms: i32) {
        self.action_state = HUMAN_ACTION_STEAL;
        self.runtime.action_time = duration_ms;
        self.runtime.stealing_car = Some(car);
        self.pose_null_rotate();
        self.aimed = false;
        self.crouching = false;
        self.velocity = [0.0; 3];
        self.runtime.velocity_ramp = 0.0;
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:4905-4912,4926-4929.
    // The host can also interrupt the action, for example by forcing a seat.
    // Do not undo a later action or another vehicle's claim.
    pub(crate) fn end_car_theft(&mut self, car: ActorReferenceId) {
        if self.runtime.stealing_car == Some(car) {
            if self.action_state == HUMAN_ACTION_STEAL {
                self.action_state = HUMAN_ACTION_STAND;
            }
            self.runtime.stealing_car = None;
        }
    }
}
