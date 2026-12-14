//! C_box_new (kind 35), a physical thing: typed state for the original PC
//! actor lifecycle.
//!
//! Game.exe SHA25608398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA0x5674f0, Init0x567540, GameInit0x567650, LoadData0x567730,
//! vtable VA0x6254f0, 0x3a8 bytes (PS2's 0x660). Actual PS2 SLUS_206.71
//! SHA256 adf4944c5cdac23fcc4e9af9ef3ec1ba6234497e57cec2af2ff1a7a15c62a46f
//! corroborates the class name only, not the PC member layout. The class
//! derives from `C_PhThing` (0x38c bytes, [`crate::ph_thing_state`]); its own members
//! follow at +0x38c (mafia-re c894500 game/actors/C_box_new.h:29-37 names
//! them). The constructor (0x5674f0, 100%; mafia-re c894500
//! game/actors/C_box_new.cpp:8-12) runs `C_PhThing::C_PhThing`, then stores
//! its vtable and `type = ACTOR_BOX_NEW` (0x23 at +0x10, the base owner's
//! word, see `ActorWorld::construct_box_new`): the box members keep their
//! allocation bytes until Init.

use crate::game_collision::DynamicCollisionKey;
use crate::ph_thing_state::{PhThingState, ThingBox, ThingWheel};
use crate::script_scheduler::ActorReferenceId;

/// Actual untouched allocation bytes of one 0x3a8-byte box object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxNewSeed {
    pub bytes_00_3a7: [u8; 0x3a8],
}

/// One box after construction, Init, LoadData and GameInit effects.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxNewState {
    /// The `C_PhThing` base.
    pub thing: PhThingState,
    /// +0x38c: nonzero selects InitBox, zero InitWheel.
    pub is_box: u8,
    /// +0x390 .. +0x3a0: the wheel's radius and width, the weight (density
    /// times volume at Init), the friction and the rolling friction.
    pub radius: f32,
    pub width: f32,
    pub weight: f32,
    pub friction: f32,
    pub rolling_friction: f32,
    /// +0x3a4.
    pub hit: u8,
    /// Host diagnostic, not a native member: the LoadData variant the
    /// payload selected, `None` before LoadData or without a flag byte.
    pub loaded: Option<BoxLoadFlag>,
}

impl BoxNewState {
    /// GAME 0x5674f0: `C_PhThing::C_PhThing` over the allocation; the box
    /// members keep their allocation bytes. `actor` keys the thing's
    /// dynamic collision object.
    pub(crate) fn construct(seed: &BoxNewSeed, actor: ActorReferenceId) -> Self {
        let bytes = &seed.bytes_00_3a7;
        let float = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        Self {
            thing: PhThingState::construct(bytes, DynamicCollisionKey::Actor { actor, slot: 0 }),
            is_box: bytes[0x38c],
            radius: float(0x390),
            width: float(0x394),
            weight: float(0x398),
            friction: float(0x39c),
            rolling_friction: float(0x3a0),
            hit: bytes[0x3a4],
            loaded: None,
        }
    }

    /// Original C_box_new::Init tail after `C_PhThing::Init`: the defaults, then
    /// the weight from the frame hierarchy volume. The UpdateHRBoundVol /
    /// UpdateWMatrix / GetScale refreshes feed no stored member, so the
    /// caller supplies the already-refreshed volume: volumes strictly inside
    /// (0.01, 1000.0) give `volume * 50`, everything else (NaN included)
    /// keeps 10.0, as the ordered x87 compares select.
    pub(crate) fn complete_init(&mut self, volume: f32) {
        self.is_box = 1;
        self.radius = 1.0;
        self.width = 1.0;
        self.weight = 10.0;
        self.friction = 0.5;
        self.rolling_friction = f32::from_bits(0x3c23_d70a);
        if volume > 0.01 && volume < 1000.0 {
            self.weight = crate::native_precision::mul(volume, 50.0);
        }
    }

    /// Trailing LoadData clamp of the weight: above 100000.0 pins to
    /// 100000.0, below 0.01 pins to 0.01. NaN passes both comparisons
    /// through untouched, like the native float compares.
    pub(crate) fn clamp_weight(&mut self) {
        let weight = self.weight;
        if weight > 100000.0 {
            self.weight = 100000.0;
        }
        if weight < 0.01 {
            self.weight = f32::from_bits(0x3c23_d70a);
        }
    }

    /// The InitBox argument GameInit builds (velocity zero).
    pub fn thing_box(&self) -> ThingBox {
        ThingBox {
            weight: self.weight,
            velocity: [0.0; 3],
            friction: self.friction,
        }
    }

    /// The InitWheel argument GameInit builds (velocity zero).
    pub fn thing_wheel(&self) -> ThingWheel {
        ThingWheel {
            radius: self.radius,
            width: self.width,
            weight: self.weight,
            velocity: [0.0; 3],
            friction: self.friction,
            rolling_friction: self.rolling_friction,
        }
    }
}

/// `C_box_new::Init`'s volume of the frame's hierarchy box: the size
/// `max - min` per axis, then `(size.z * size.y) * size.x`, the binary's
/// order (GAME 0x5675cf-0x5675d1; mafia-re c894500
/// game/actors/C_box_new.cpp:35 spells it x * y * z, which rounds
/// differently), each operation binary32.
pub fn box_init_volume(bbox: [[f32; 3]; 2]) -> f32 {
    use crate::native_precision::{mul, sub};
    let size = |axis: usize| sub(bbox[1][axis], bbox[0][axis]);
    mul(mul(size(2), size(1)), size(0))
}

/// Payload flag selecting the C_box_new::LoadData field set: every variant
/// 0..2 reads `is_box` and the five floats; variant 1 then the hit sound,
/// variant 2 the hit sound, the restart byte and the material. Any other
/// flag consumes only itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BoxLoadFlag {
    V0,
    V1,
    V2,
    Other,
}

impl BoxLoadFlag {
    pub fn decode(flag: u8) -> Self {
        match flag {
            0 => Self::V0,
            1 => Self::V1,
            2 => Self::V2,
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ph_thing_state::PhThingSound;

    fn constructed() -> BoxNewState {
        BoxNewState::construct(
            &BoxNewSeed {
                bytes_00_3a7: [0xaa; 0x3a8],
            },
            ActorReferenceId::from_existing(7),
        )
    }

    #[test]
    fn constructor_runs_the_phthing_defaults_and_keeps_box_members() {
        let state = constructed();
        assert_eq!(state.thing.gravity, 10.0);
        assert_eq!((state.thing.hit_sound, state.thing.material), (-1, -1));
        assert_eq!(state.thing.sound, PhThingSound::Unwritten(0xaaaa_aaaa));
        assert_eq!(state.is_box, 0xaa);
        assert_eq!(state.weight.to_bits(), 0xaaaa_aaaa);
        assert_eq!(state.hit, 0xaa);
        assert_eq!(state.loaded, None);
    }

    #[test]
    fn init_tail_selects_weight_by_volume() {
        let mut state = constructed();
        state.complete_init(0.005);
        assert_eq!(state.weight, 10.0);
        assert_eq!(state.is_box, 1);
        assert_eq!((state.radius, state.width), (1.0, 1.0));
        assert_eq!(state.friction, 0.5);
        assert_eq!(state.rolling_friction.to_bits(), 0x3c23_d70a);
        for (volume, weight) in [
            (0.01, 10.0),
            (40.0, 2000.0),
            (999.0, 49950.0),
            (1000.0, 10.0),
            (f32::NAN, 10.0),
        ] {
            let mut state = constructed();
            state.complete_init(volume);
            assert_eq!(state.weight, weight);
        }
    }

    #[test]
    fn init_volume_multiplies_z_then_y_then_x() {
        // Bits from an independent float32 script: (z * y) * x gives
        // 0x416c98c1 here, (x * y) * z 0x416c98c0.
        let bbox = [
            [0xbfc3_14c0, 0xbf69_5ac9, 0xbfa1_4a9e].map(f32::from_bits),
            [0x3fec_f9a1, 0x3ff5_1140, 0x3e94_7f4c].map(f32::from_bits),
        ];
        let volume = box_init_volume(bbox);
        assert_eq!(volume.to_bits(), 0x416c_98c1);
        let mut state = constructed();
        state.complete_init(volume);
        assert_eq!(state.weight.to_bits(), 0x4438_d757);
    }

    #[test]
    fn weight_clamp_pins_both_sides_and_passes_nan() {
        let mut state = constructed();
        state.weight = f32::from_bits(0x47c3_5000 | 1);
        state.clamp_weight();
        assert_eq!(state.weight, 100000.0);
        state.weight = f32::from_bits(0x3c23_d709);
        state.clamp_weight();
        assert_eq!(state.weight, 0.01);
        state.weight = 40.0;
        state.clamp_weight();
        assert_eq!(state.weight, 40.0);
        state.weight = f32::NAN;
        state.clamp_weight();
        assert!(state.weight.is_nan());
    }

    #[test]
    fn load_flag_decodes_known_and_other_values() {
        assert_eq!(BoxLoadFlag::decode(0), BoxLoadFlag::V0);
        assert_eq!(BoxLoadFlag::decode(1), BoxLoadFlag::V1);
        assert_eq!(BoxLoadFlag::decode(2), BoxLoadFlag::V2);
        assert_eq!(BoxLoadFlag::decode(3), BoxLoadFlag::Other);
        assert_eq!(BoxLoadFlag::decode(255), BoxLoadFlag::Other);
    }
}
