//! `C_turnout` actor ports for the original PC lifecycle (kind 40).
//!
//! Game.exe SHA-256 08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27;
//! constructor VA 0x4bc360, vtable VA 0x624d58, 0x1a0 bytes (PS2's 0x1d0).
//! Reference: mafia-re c894500 `game/vehicles/C_turnout.h` and
//! `game/vehicles/C_turnout.cpp`:
//! - `C_turnout::~C_turnout` (GAME RVA 0xbc490 / VA 0x4bc490, `C_turnout.cpp:40-42`)
//! - `C_turnout::Start` (GAME RVA 0xbd210 / VA 0x4bd210, `C_turnout.cpp:276-294`)
//! - `C_turnout::SaveGameGetSize` (GAME RVA 0xbd420 / VA 0x4bd420, `C_turnout.cpp:332-335`)
//! - `C_turnout::SaveGameSave` (GAME RVA 0xbd430 / VA 0x4bd430, `C_turnout.cpp:339-348`)

#![forbid(unsafe_code)]

/// Turnout state: resting at rail 1 (+max_angle, `C_turnout.h:9`).
pub const TURNOUT_RAIL1: i32 = 0;
/// Turnout state: resting at rail 2 (-max_angle, `C_turnout.h:10`).
pub const TURNOUT_RAIL2: i32 = 1;
/// Turnout state: swinging toward rail 1 (`C_turnout.h:11`).
pub const TURNOUT_TO_RAIL1: i32 = 2;
/// Turnout state: swinging toward rail 2 (`C_turnout.h:12`).
pub const TURNOUT_TO_RAIL2: i32 = 3;

/// Version byte written at offset 0 of `S_turnout_savegame` (`C_turnout.h:22`).
pub const TURNOUT_SAVEGAME_VERSION: u8 = 2;

/// Extra save-game bytes written by `C_turnout` past the base `C_actor`
/// payload (`sizeof(S_turnout_savegame)` = 0x10 bytes, `C_turnout.h:15-21`).
pub const TURNOUT_SAVE_GAME_EXTRA: i32 = 16;

/// `C_turnout::~C_turnout` entry, GAME RVA 0xbc490 (VA 0x4bc490).
pub const TURNOUT_DESTROY_ENTRY: u32 = 0x4bc490;
/// `C_turnout::Start` entry, GAME RVA 0xbd210 (VA 0x4bd210).
pub const TURNOUT_START_ENTRY: u32 = 0x4bd210;
/// `C_turnout::SaveGameGetSize` entry, GAME RVA 0xbd420 (VA 0x4bd420).
pub const TURNOUT_SAVE_GAME_GET_SIZE_ENTRY: u32 = 0x4bd420;
/// `C_turnout::SaveGameSave` entry, GAME RVA 0xbd430 (VA 0x4bd430).
pub const TURNOUT_SAVE_GAME_SAVE_ENTRY: u32 = 0x4bd430;

/// Typed runtime state for `C_turnout` members touched by `Start` and
/// `SaveGameSave` (mafia-re c894500 `game/vehicles/C_turnout.h:76-81`:
/// `angle` +0x144, `state` +0x190, `sound` +0x194).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnoutState {
    /// Current turnout state (`TURNOUT_RAIL1`, `TURNOUT_RAIL2`,
    /// `TURNOUT_TO_RAIL1`, or `TURNOUT_TO_RAIL2`; native +0x190).
    pub state: i32,
    /// Current swing angle in radians (native +0x144).
    pub angle: f32,
    /// Whether the turnout's `I3D_sound *sound` (+0x194) is constructed.
    pub has_sound: bool,
}

impl TurnoutState {
    /// Construct a turnout state at `TURNOUT_RAIL1` with angle `0.5` rad and
    /// no sound attached.
    pub const fn new(state: i32, angle: f32, has_sound: bool) -> Self {
        Self {
            state,
            angle,
            has_sound,
        }
    }
}

impl Default for TurnoutState {
    fn default() -> Self {
        Self {
            state: TURNOUT_RAIL1,
            angle: 0.5,
            has_sound: false,
        }
    }
}

/// Sound playback boundary for `C_turnout::Start` (`sound->SetCurrTime(0)`
/// followed by `sound->SetOn(true)`, `C_turnout.cpp:289-293`).
pub trait TurnoutSoundBackend {
    /// Native `sound->SetCurrTime(time_ms)`.
    fn set_curr_time(&mut self, time_ms: u32);
    /// Native `sound->SetOn(on)`.
    fn set_on(&mut self, on: bool);
}

/// Original `C_turnout::SaveGameGetSize`, GAME RVA 0xbd420 (VA 0x4bd420;
/// mafia-re c894500 `game/vehicles/C_turnout.cpp:332-335`): returns
/// `C_actor::SaveGameGetSize() + sizeof(S_turnout_savegame)` (`base_size + 16`).
/// 32-bit wrapping matches the native `int` addition.
pub fn turnout_save_game_size(base_size: i32) -> i32 {
    base_size.wrapping_add(TURNOUT_SAVE_GAME_EXTRA)
}

/// Original `C_turnout::~C_turnout`, GAME RVA 0xbc490 (VA 0x4bc490;
/// mafia-re c894500 `game/vehicles/C_turnout.cpp:40-42`): the declared
/// destructor body is empty (the compiler emits only the vtable reset before
/// `C_actor::~C_actor()` runs in the destruction chain).
pub fn turnout_destroy() {}

/// Original `C_turnout::Start`, GAME RVA 0xbd210 (VA 0x4bd210;
/// mafia-re c894500 `game/vehicles/C_turnout.cpp:276-294`):
/// - `TURNOUT_RAIL1` transitions to `TURNOUT_TO_RAIL2`.
/// - `TURNOUT_RAIL2` transitions to `TURNOUT_TO_RAIL1`.
/// - Any other state (including mid-swing `TURNOUT_TO_RAIL1` /
///   `TURNOUT_TO_RAIL2`) returns immediately without playing sound.
/// - When a transition occurs and `turnout.has_sound` is true, rewinds the
///   switch sound (`set_curr_time(0)`) and turns it on (`set_on(true)`).
pub fn turnout_start(turnout: &mut TurnoutState, sound: &mut impl TurnoutSoundBackend) {
    match turnout.state {
        TURNOUT_RAIL1 => turnout.state = TURNOUT_TO_RAIL2,
        TURNOUT_RAIL2 => turnout.state = TURNOUT_TO_RAIL1,
        _ => return,
    }
    if turnout.has_sound {
        sound.set_curr_time(0);
        sound.set_on(true);
    }
}

/// Original `C_turnout::SaveGameSave`, GAME RVA 0xbd430 (VA 0x4bd430;
/// mafia-re c894500 `game/vehicles/C_turnout.cpp:339-348`,
/// `S_turnout_savegame` at `C_turnout.h:15-22`):
///
/// 1. Runs `base_save(buf, offset)` (standing in for `C_actor::SaveGameSave(buf)`).
///    If it returns `false`, stops immediately and returns `false`.
/// 2. Checks that the 16-byte `S_turnout_savegame` record fits at `*offset`
///    without overflow or out-of-bounds access.
/// 3. Writes `version = 2` at `+0x0`, `state` (LE `i32`) at `+0x4`, and
///    `angle` (LE `f32`) at `+0xc`, leaving padding `+0x1..+0x4` and unwritten
///    `unknown_8` (`+0x8..+0xc`) intact exactly as native `Game.exe` does.
///    Matches native behavior by not advancing `*offset` past the turnout
///    struct (only the base `C_actor::SaveGameSave` steps `*buf`).
pub fn turnout_save_game_save<F>(
    turnout: &TurnoutState,
    buf: &mut [u8],
    offset: &mut usize,
    base_save: F,
) -> bool
where
    F: FnOnce(&mut [u8], &mut usize) -> bool,
{
    if !base_save(buf, offset) {
        return false;
    }
    let start = *offset;
    let end = match start.checked_add(TURNOUT_SAVE_GAME_EXTRA as usize) {
        Some(end) if end <= buf.len() => end,
        _ => return false,
    };
    let slot = &mut buf[start..end];
    slot[0] = TURNOUT_SAVEGAME_VERSION;
    slot[4..8].copy_from_slice(&turnout.state.to_le_bytes());
    slot[12..16].copy_from_slice(&turnout.angle.to_bits().to_le_bytes());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct SoundLog {
        events: Vec<(&'static str, u32)>,
    }

    impl TurnoutSoundBackend for SoundLog {
        fn set_curr_time(&mut self, time_ms: u32) {
            self.events.push(("set_curr_time", time_ms));
        }

        fn set_on(&mut self, on: bool) {
            self.events.push(("set_on", u32::from(on)));
        }
    }

    #[test]
    fn rva_bd420_save_game_size_adds_sixteen() {
        // C_turnout::SaveGameGetSize GAME RVA 0xbd420 (VA 0x4bd420).
        assert_eq!(TURNOUT_SAVE_GAME_GET_SIZE_ENTRY, 0x4bd420);
        assert_eq!(TURNOUT_SAVE_GAME_EXTRA, 16);
        assert_eq!(turnout_save_game_size(0), 16);
        assert_eq!(turnout_save_game_size(64), 80);
        assert_eq!(turnout_save_game_size(i32::MAX), i32::MIN.wrapping_add(15));
    }

    #[test]
    fn rva_bc490_destroy_is_empty() {
        // C_turnout::~C_turnout GAME RVA 0xbc490 (VA 0x4bc490).
        assert_eq!(TURNOUT_DESTROY_ENTRY, 0x4bc490);
        turnout_destroy();
    }

    #[test]
    fn rva_bd210_start_transitions_resting_states_and_plays_sound() {
        // C_turnout::Start GAME RVA 0xbd210 (VA 0x4bd210), mafia-re c894500
        // game/vehicles/C_turnout.cpp:276-294.
        assert_eq!(TURNOUT_START_ENTRY, 0x4bd210);

        // RAIL1 -> TO_RAIL2 with sound attached.
        let mut turnout = TurnoutState::new(TURNOUT_RAIL1, 0.5, true);
        let mut sound = SoundLog::default();
        turnout_start(&mut turnout, &mut sound);
        assert_eq!(turnout.state, TURNOUT_TO_RAIL2);
        assert_eq!(sound.events, vec![("set_curr_time", 0), ("set_on", 1)]);

        // Calling again while already swinging is a no-op with no sound.
        sound.events.clear();
        turnout_start(&mut turnout, &mut sound);
        assert_eq!(turnout.state, TURNOUT_TO_RAIL2);
        assert!(sound.events.is_empty());

        // RAIL2 -> TO_RAIL1 with sound attached.
        turnout.state = TURNOUT_RAIL2;
        turnout_start(&mut turnout, &mut sound);
        assert_eq!(turnout.state, TURNOUT_TO_RAIL1);
        assert_eq!(sound.events, vec![("set_curr_time", 0), ("set_on", 1)]);

        // Already swinging toward RAIL1 or unknown state does nothing.
        sound.events.clear();
        turnout_start(&mut turnout, &mut sound);
        assert_eq!(turnout.state, TURNOUT_TO_RAIL1);
        assert!(sound.events.is_empty());
        turnout.state = 99;
        turnout_start(&mut turnout, &mut sound);
        assert_eq!(turnout.state, 99);
        assert!(sound.events.is_empty());

        // Without sound attached, state still transitions and no sound calls occur.
        let mut silent = TurnoutState::new(TURNOUT_RAIL1, 0.5, false);
        turnout_start(&mut silent, &mut sound);
        assert_eq!(silent.state, TURNOUT_TO_RAIL2);
        assert!(sound.events.is_empty());
    }

    #[test]
    fn rva_bd430_save_game_save_writes_exact_16_byte_record() {
        // C_turnout::SaveGameSave GAME RVA 0xbd430 (VA 0x4bd430), mafia-re c894500
        // game/vehicles/C_turnout.cpp:339-348.
        assert_eq!(TURNOUT_SAVE_GAME_SAVE_ENTRY, 0x4bd430);
        let turnout = TurnoutState::new(TURNOUT_TO_RAIL2, -0.375, true);

        // Base failure aborts without touching buffer.
        let mut buf = [0xaa_u8; 24];
        let mut offset = 0usize;
        assert!(!turnout_save_game_save(
            &turnout,
            &mut buf,
            &mut offset,
            |_, _| false
        ));
        assert_eq!(buf, [0xaa_u8; 24]);

        // Base writes 4 bytes and advances offset to 4; turnout writes at [4..20].
        let mut offset = 0usize;
        let ok = turnout_save_game_save(&turnout, &mut buf, &mut offset, |b, off| {
            b[*off..*off + 4].copy_from_slice(&0x1122_3344_u32.to_le_bytes());
            *off += 4;
            true
        });
        assert!(ok);
        // Native C_turnout::SaveGameSave does not step *buf past S_turnout_savegame.
        assert_eq!(offset, 4);
        assert_eq!(&buf[0..4], &0x1122_3344_u32.to_le_bytes());
        assert_eq!(buf[4], TURNOUT_SAVEGAME_VERSION);
        assert_eq!(&buf[5..8], &[0xaa; 3]); // compiler padding untouched
        assert_eq!(&buf[8..12], &TURNOUT_TO_RAIL2.to_le_bytes());
        assert_eq!(&buf[12..16], &[0xaa; 4]); // unknown_8 untouched
        assert_eq!(&buf[16..20], &(-0.375_f32).to_bits().to_le_bytes());
        assert_eq!(&buf[20..24], &[0xaa; 4]);

        // Bounds/overflow check rejects short buffer cleanly.
        let mut small = [0u8; 15];
        let mut off = 0usize;
        assert!(!turnout_save_game_save(
            &turnout,
            &mut small,
            &mut off,
            |_, _| true
        ));
        let mut overflow_off = usize::MAX - 4;
        assert!(!turnout_save_game_save(
            &turnout,
            &mut buf,
            &mut overflow_off,
            |_, _| true
        ));
    }
}
