//! A model tick can occur inside SetAnim while its playback machine is
//! borrowed. Split only the fields read or written by the note callback.
#![forbid(unsafe_code)]

use super::{
    HumanAnimationPlayback, HumanGameInitRuntime, HumanInventory, HumanProperties, HumanState,
};
use crate::native_precision::{add, div, mul, sqrt, sub};
use crate::script_scheduler::ActorReferenceId;

pub(crate) struct HumanNoteFields<'a> {
    pub runtime: &'a mut HumanGameInitRuntime,
    pub inventory: &'a HumanInventory,
    pub anim_id: &'a i32,
    pub reload_effects: &'a bool,
    pub track_steps: &'a mut i16,
    pub car: &'a Option<ActorReferenceId>,
    pub using_car: &'a Option<ActorReferenceId>,
    fire_held: &'a mut bool,
    note_fire: &'a mut bool,
    properties: &'a HumanProperties,
    velocity: &'a [f32; 3],
}

impl HumanState {
    pub(crate) fn animation_note_parts(
        &mut self,
    ) -> (Option<&mut HumanAnimationPlayback>, HumanNoteFields<'_>) {
        (
            self.animation_machine.playback_mut(),
            HumanNoteFields {
                runtime: &mut self.runtime,
                inventory: &self.inventory,
                anim_id: &self.anim_id,
                reload_effects: &self.reload_effects,
                track_steps: &mut self.track_steps,
                car: &self.car,
                using_car: &self.using_car,
                fire_held: &mut self.fire_held,
                note_fire: &mut self.note_fire,
                properties: &self.current_properties,
                velocity: &self.velocity,
            },
        )
    }
}

impl HumanNoteFields<'_> {
    // mafia-re 2a0d9f5 game/actors/C_human.cpp:809-821, verified against
    // Game.exe 0x56d19b..0x56d27d (REA ev_50efd7e68fdb and LLVM).
    // SUB/JBE is unsigned, with a second GetGameTime on the accepted path.
    // Use PC24 operation order, including the stored 1/2.4f multiplier.
    pub(crate) fn begin_step(&mut self, clock: impl Fn() -> u32) -> Option<f32> {
        if clock().wrapping_sub(self.runtime.step_time) <= 300 {
            return None;
        }
        self.runtime.step_time = clock();
        let [x, y, z] = *self.velocity;
        let square = add(add(mul(x, x), mul(y, y)), mul(z, z));
        let magnitude = if square < 1e-8 {
            0.0
        } else if sub(square, 1.0).abs() < 1e-8 {
            1.0
        } else {
            sqrt(square)
        };
        let volume = mul(
            div(magnitude, self.properties.speed_factor()),
            f32::from_bits(0x3ed5_5555),
        );
        Some(volume.clamp(0.5, 1.0))
    }

    // mafia-re 2a0d9f5 game/actors/C_human.cpp:900-907.
    pub(crate) fn fire(&mut self, held: bool) {
        *self.fire_held = held;
        *self.note_fire = held;
    }
}
