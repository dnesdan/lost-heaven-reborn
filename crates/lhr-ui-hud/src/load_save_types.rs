//! Pure load/save UI data types shared between `lhr-ui-hud` and `lhr-engine`.

/// mafia-re 2a0d9f5 game/ui/g_loadsave.cpp:3683-3693,3712-3720.
/// The campaign and Free Ride use separate words but the same fallback bit.
pub fn car_permission_bit(letter: u8) -> u32 {
    let index = match letter.to_ascii_uppercase() {
        c @ b'A'..=b'Z' => c - b'A',
        _ => 0,
    };
    1 << index
}

/// The `freeride` global (`S_freeride`, PS2 name; GAME 0x6d4540, mafia-re
/// `game/ui/g_loadsave.cpp:96-97`). Field spellings are upstream working
/// names. This is one semantic owner, not a native memory-layout mirror.
/// Its native process-global lifetime is not composed: the session currently
/// owns an instance, and production menu/profile borrowing remains unavailable.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreerideState {
    pub car: u32,
    pub flags: u32,
    pub location: u32,
    pub traffic_density: f32,
    pub pedestrian_density: f32,
    pub police_density: f32,
    /// +0x18: a free ride is on (mafia-re's guessed name).
    pub active: bool,
}

impl FreerideState {
    /// FreerideStoreA, GAME RVA 0x20e920: preserve location and active.
    pub fn store_a(&mut self, car: u32, flags: u32, traffic: f32, pedestrians: f32, police: f32) {
        self.car = car;
        self.flags = flags;
        self.traffic_density = traffic;
        self.pedestrian_density = pedestrians;
        self.police_density = police;
    }

    /// FreerideStoreB, GAME RVA 0x20e960: one complete unsigned word store.
    /// REA ev_319f9fb5a16ae0a88154ba940daf0c65e1825fde4172b0eeb5998fe54ece6e63,
    /// same GAME hash as SaveGameNewGame below. StoreA's REA body is
    /// ev_0c5d349fdc3e562637469f885db6f855a2271a939e6f5133d413f9cf800eff2b.
    pub fn store_b(&mut self, location: u32) {
        self.location = location;
    }
}
