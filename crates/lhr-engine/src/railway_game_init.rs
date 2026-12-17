//! Owned runtime state, globals, seat/passenger/door/window/entry containers,
//! path/placement algorithms, and dummy enumeration for `C_railway` (kind 8).
//!
//! Verified against pinned PC `Game.exe`
//! (`08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27`, base
//! `0x400000`) and ported from `mafia-re` (`c894500`,
//! `game/vehicles/C_railway.h`, `game/vehicles/C_railway.cpp`).
//!
//! Covered entries:
//! - `S_RailSeats`: `FindFreeSeat` (`0x4826c0`), `NumFreeSeats` (`0x482810`),
//!   `GetSeatPos` (`0x482850`), `GetSeatDir` (`0x482a70`), `EmptySeat`
//!   (`0x482ae0`), `ReserveSeat` (`0x482b70`), `FullSeat` (`0x482bf0`),
//!   `AddRow` (`0x482ce0`), `Duplicate` (`0x482d60`), `Init` (`0x482e20`),
//!   `Destroy` (`0x483290`);
//! - `S_rail_human`: `S_rail_human` (`0x4832e0`), `SetAnim` (`0x4841a0`),
//!   `Done` (`0x484500`), `IsWoman` (`0x4862b0`), `ranims[27]` (`0x6345c0`);
//! - `rail_entries`: `AddEntry` (`0x494cd0`), `Destroy` (`0x494d40`),
//!   `C_railway::DestroyEntries` (`0x494d50`), `C_railway::GenEntries`
//!   (`0x494d80`), `AddOuterEntries` (`0x495100`), `AddInnerEntries`
//!   (`0x495160`), `RemoveOuterEntries` (`0x4951c0`), `RemoveInnerEntries`
//!   (`0x495220`);
//! - `rail_doors`: `Open` (`0x496800`), `Close` (`0x496810`), `Tick`
//!   (`0x496900`), `AddFrame` (`0x496970`), `Init` (`0x496a40`), `Destroy`
//!   (`0x496a90`);
//! - `rail_glass` & `rail_window`: `GameInit` (`0x496ac0`), `GameDone`
//!   (`0x496b40`), `AddWindow` (`0x496ba0`), `rail_window::Restore`
//!   (`0x496c40`);
//! - Path & placement: `CreateBackVector` (`0x486c30`), `CreateForwardVector`
//!   (`0x486db0`), `IsStopPoint` (`0x4f28c0`), `IsSemaPoint` (`0x487120`),
//!   `FindBackPos` (`0x4877a0`), `SpringProcess` (`0x487d30`), `Place`
//!   (`0x48f860`), `SetRLWState` (`0x497c90`);
//! - Dummy parser & enumeration: `cbEnumDummies` (`0x493a00`),
//!   `cbEnumDummiesVagons` (`0x494590`), `Enumerate` (`0x492e00`, preserving
//!   the exact PC `RDUMMY_ENTRY` side 0 quirk at `0x49331c..0x4933d3`).

#![forbid(unsafe_code)]

use crate::animation_blending::AnimationMachine;
use crate::frame_lookup::find_child_frame;
use crate::frame_sound::SoundKey;
use crate::frame_transform::{FrameKey, FrameKind};
use crate::game_collision::{
    DynamicCollisionError, DynamicCollisionKey, DynamicCollisionMatrix, DynamicCollisionObject,
    GameCollision, DYNCOLL_OBB,
};
use crate::mesh_bounds::MeshBoundVolume;
use crate::mission_components::WebPathView;
use crate::mission_session_navigation::{WEBF_ONEWAY, WEBF_SEMAPHORE, WEBF_STOP};
use crate::model_loading::ModelArena;
use crate::native_transform::{vector_length, SMatrix, SQuat};
use crate::script_scheduler::{ActorReferenceId, FrameReferenceId};
use crate::using_object::{
    GameItem, UsingObjectEntry, UsingObjectId, UsingObjectMatrix, UsingObjectRecord, UsingObjects,
    GAMEITEM_SPECIAL_ACTION, USING_ACTION_BOARD_TRAIN, USING_ACTION_BOARD_TROLLEY,
    USING_ACTION_EXIT_TRAIN, USING_ACTION_EXIT_TROLLEY,
};

const MRG_ZERO: f32 = 1.0e-8_f32;
const PI: f32 = core::f32::consts::PI;
const ENUMF_ALL: u32 = 0xffff;
const FIND_CHILD_VISITS: usize = crate::frame_lookup::MAX_LOOKUP_VISITS;

// ---------------------------------------------------------------------------
// Constants verified from mafia-re/game/vehicles/C_railway.h & Game.exe
// ---------------------------------------------------------------------------

/// `rail_seat_row::state` values (`C_railway.h:39-42`).
pub const RSEAT_FREE: u32 = 0;
pub const RSEAT_RESERVED: u32 = 1;
pub const RSEAT_TAKEN: u32 = 2;
pub const RSEAT_NONE: u32 = 0xffff;

/// `S_rail_human::state` values (`C_railway.h:72-95`).
pub const RH_CHOOSE_ENTRY: i32 = 0;
pub const RH_TO_ENTRY: i32 = 1;
pub const RH_TURN_TO_DOOR: i32 = 2;
pub const RH_BOARD_ANIM: i32 = 3;
pub const RH_WALK_IN: i32 = 4;
pub const RH_LINK: i32 = 5;
pub const RH_FIND_SEAT: i32 = 6;
pub const RH_TO_SEAT: i32 = 7;
pub const RH_SIT_DOWN: i32 = 8;
pub const RH_SITTING: i32 = 9;
pub const RH_STAND_UP: i32 = 10;
pub const RH_TO_EXIT: i32 = 11;
pub const RH_TURN_TO_EXIT: i32 = 12;
pub const RH_ALIGHT_ANIM: i32 = 13;
pub const RH_WALK_OUT: i32 = 14;
pub const RH_UNLINK: i32 = 15;
pub const RH_WALK_AWAY: i32 = 16;
pub const RH_DYING: i32 = 17;
pub const RH_DEAD: i32 = 18;
pub const RH_DRIVER: i32 = 19;
pub const RH_DRIVER_DEAD: i32 = 20;
pub const RH_SCARED_SITTING: i32 = 21;
pub const RH_PANIC: i32 = 22;

/// `ranims` indices (`C_railway.h:99-112`, `Game.exe 0x6345c0`).
pub const RANIM_BREATH: i32 = 0;
pub const RANIM_WALK: i32 = 1;
pub const RANIM_SALINA_NASTUP: i32 = 2;
pub const RANIM_SALINA_VYSTUP: i32 = 3;
pub const RANIM_SED: i32 = 4;
pub const RANIM_RIGHT: i32 = 5;
pub const RANIM_LEFT: i32 = 6;
pub const RANIM_SMRT_STOJ: i32 = 7;
pub const RANIM_SMRT_ZIDLE: i32 = 12;
pub const RANIM_SALINDRIVER: i32 = 14;
pub const RANIM_SED_PANIKA: i32 = 15;
pub const RANIM_PANIKA_STOJ: i32 = 17;
pub const RANIM_STROJ_TRAM_SMRT: i32 = 23;
pub const RANIM_ZEN_SALSEZ: i32 = 25;

/// `S_rail_human::flags` bits (`C_railway.h:128-130`).
pub const RAILHF_POOLED: i32 = 0x1;
pub const RAILHF_FREE: i32 = 0x2;

/// `C_animations_machine_de_luxe::Tick` end flag (`C_animations.h:18`).
pub const ANIMTICK_END: u32 = 1;

/// `rail_doors::state` values (`C_railway.h:200-203`).
pub const RDOORS_CLOSED: i32 = 0;
pub const RDOORS_OPEN: i32 = 1;
pub const RDOORS_CLOSING: i32 = 2;
pub const RDOORS_OPENING: i32 = 3;

/// `rail_window::state` values (`C_railway.h:232-234`).
pub const RWINDOW_BROKEN: i32 = 0;
pub const RWINDOW_WHOLE: i32 = 1;
pub const RWINDOW_CRACKED: i32 = 2;

/// `raildummy::type` values (`C_railway.h:270-274`).
pub const RDUMMY_ENTRY: i32 = 0;
pub const RDUMMY_ROW: i32 = 1;
pub const RDUMMY_COLL: i32 = 2;
pub const RDUMMY_DOOR: i32 = 3;
pub const RDUMMY_GLASS: i32 = 4;

/// `C_railway::rlw_state` values (`C_railway.h:327-339`).
pub const RLW_DRIVE: u32 = 0;
pub const RLW_STOPPED: u32 = 1;
pub const RLW_LEAVING: u32 = 2;
pub const RLW_ENTERING: u32 = 3;
pub const RLW_DOORS_OPEN: u32 = 4;
pub const RLW_SCHEDULE: u32 = 5;
pub const RLW_DEPART: u32 = 6;
pub const RLW_OBSTACLE: u32 = 7;
pub const RLW_UNUSED: u32 = 8;
pub const RLW_STOP_SLOW: u32 = 9;
pub const RLW_SIGNAL_SLOW: u32 = 10;
pub const RLW_NO_DRIVER: u32 = 11;
pub const RLW_FOLLOW: u32 = 12;

/// `C_railway::visibility` values (`C_railway.h:343-346`).
pub const RAILVIS_SHOWN: i32 = 0;
pub const RAILVIS_TO_HIDE: i32 = 1;
pub const RAILVIS_TO_SHOW: i32 = 2;
pub const RAILVIS_HIDDEN: i32 = 3;

/// `C_railway::sounds` slot indices (`C_railway.h:349-351`).
pub const RAILSND_ENGINE: usize = 0;
pub const RAILSND_HORN: usize = 1;
pub const RAILSND_BROUSICKA: usize = 2;

/// `C_railway::rlw_flags` bits (`C_railway.h:355-357`).
pub const RLWF_NODE: u32 = 1;
pub const RLWF_STOP_POINT: u32 = 2;
pub const RLWF_SEMA_POINT: u32 = 4;

/// Semaphore light bits (`game/mission/game.h:48-50`) and the 10-phase table
/// verified at `Game.exe 0x624a3c`.
pub const SEMAPHORE_RED: u32 = 1;
pub const SEMAPHORE_ORANGE: u32 = 2;
pub const SEMAPHORE_GREEN: u32 = 4;
pub const RAIL_SEMAPHORE_COLORS: [u32; 10] = [
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_RED,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_GREEN,
    SEMAPHORE_ORANGE,
];

/// Cracked glass textures requested by `rail_glass::GameInit` (`Game.exe`
/// `0x634944`, `0x634950`, flags `4`).
pub const RAIL_GLASS_CRACKED_DIFFUSE: &str = "2ft19r.bmp";
pub const RAIL_GLASS_CRACKED_ALPHA: &str = "2ft19r+.bmp";
pub const RAIL_GLASS_TEXTURE_FLAGS: u32 = 4;

/// One entry of `ranims[27]` (`S_rail_anim`, `Game.exe 0x6345c0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailAnimDef {
    pub index: i32,
    pub file: &'static str,
    pub use_track: bool,
    pub once: bool,
}

/// Exact `ranims[27]` table verified byte-for-byte from `Game.exe 0x6345c0`.
pub const RAIL_ANIMS: [RailAnimDef; 27] = [
    RailAnimDef {
        index: 0,
        file: "breath1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 1,
        file: "walk1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 2,
        file: "salina nastup.i3d",
        use_track: true,
        once: true,
    },
    RailAnimDef {
        index: 3,
        file: "salina vystup.i3d",
        use_track: true,
        once: true,
    },
    RailAnimDef {
        index: 4,
        file: "x sed1.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 5,
        file: "right1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 6,
        file: "left1.i3d",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 7,
        file: "smrt stoj zada A.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 8,
        file: "smrt stoj bricho A.i3d",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 9,
        file: "smrt stoj hlava otocka.i3d",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 10,
        file: "smrt stoj bricho C.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 11,
        file: "smrt stoj zada B.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 12,
        file: "x smrt zidle01.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 13,
        file: "x smrt zidle02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 14,
        file: "salindriver.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 15,
        file: "x sed panika01.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 16,
        file: "x sed panika02.I3D",
        use_track: false,
        once: false,
    },
    RailAnimDef {
        index: 17,
        file: "panika stoj stativ01a.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 18,
        file: "panika stoj stativ01b.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 19,
        file: "panika stoj stativ01c.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 20,
        file: "panika stoj stativ02a.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 21,
        file: "panika stoj stativ02b.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 22,
        file: "panika stoj stativ02c.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 23,
        file: "StrojTramSmrt.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 24,
        file: "StrojTramSmrt02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 25,
        file: "ZenSalsez02.I3D",
        use_track: false,
        once: true,
    },
    RailAnimDef {
        index: 26,
        file: "ZenSalsez01.I3D",
        use_track: false,
        once: true,
    },
];

// ---------------------------------------------------------------------------
// Vector math helpers matching LS3DF S_vector operations
// ---------------------------------------------------------------------------

#[inline]
fn vec_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn vec_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn vec_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline]
fn vec_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn vec_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn vec_magnitude(v: [f32; 3]) -> f32 {
    vector_length(v)
}

#[inline]
fn vec_normalize(v: [f32; 3]) -> [f32; 3] {
    let len = vec_magnitude(v);
    if len > 0.0 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0; 3]
    }
}

#[inline]
fn vec_is_null(v: [f32; 3]) -> bool {
    vec_dot(v, v) < MRG_ZERO
}

#[inline]
fn vec_angle_to(a: [f32; 3], b: [f32; 3]) -> f32 {
    let denom = vec_magnitude(a) * vec_magnitude(b);
    if denom <= MRG_ZERO {
        return 0.0;
    }
    (vec_dot(a, b) / denom).clamp(-1.0, 1.0).acos()
}

#[inline]
fn vec_rotate_by_matrix(v: [f32; 3], m: &SMatrix) -> [f32; 3] {
    let e = &m.elements;
    [
        v[0] * e[0] + v[1] * e[4] + v[2] * e[8],
        v[0] * e[1] + v[1] * e[5] + v[2] * e[9],
        v[0] * e[2] + v[1] * e[6] + v[2] * e[10],
    ]
}

// ---------------------------------------------------------------------------
// S_timer (8 bytes, game/tools.h:17-41)
// ---------------------------------------------------------------------------

/// `S_timer` (`C_railway::horn_timer` +0x158, `S_rail_human::fear` +0x3c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailTimer {
    pub time: u32,
    pub period: u32,
}

impl Default for RailTimer {
    fn default() -> Self {
        Self {
            time: 0,
            period: 200,
        }
    }
}

impl RailTimer {
    pub fn reset(&mut self, period: u32) {
        self.time = 0;
        self.period = period;
    }

    pub fn tick(&mut self, dt: u32) -> bool {
        self.time = self.time.wrapping_add(dt);
        if self.time <= self.period {
            return false;
        }
        self.time = self.time.wrapping_sub(self.period);
        true
    }
}

// ---------------------------------------------------------------------------
// S_RailSeats (`0x4826c0`..`0x483290`)
// ---------------------------------------------------------------------------

/// Typed occupant identity for `rail_seat_row::who` (natively `void *`:
/// `GameInit` reserves with `S_rail_human *`, `trafficAI` with `I3D_frame *`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatOccupant {
    Passenger(usize),
    Frame(FrameKey),
    Opaque(u32),
}

/// One row of seats (`rail_seat_row`, 0x38 bytes, `C_railway.h:26-36`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RailSeatRow {
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub dir: [f32; 3],
    pub first_seat: u32,
    pub num_seats: u32,
    pub wagon: u32,
    pub state: Vec<u32>,
    pub who: Vec<Option<SeatOccupant>>,
}

/// `S_RailSeats` (`C_railway::seats`, +0x248, `C_railway.h:46-65`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RailSeats {
    pub rows: Vec<RailSeatRow>,
}

impl RailSeats {
    /// GAME `0x4826c0` `S_RailSeats::FindFreeSeat` (`C_railway.cpp:42-64`):
    /// searches rows starting at `counter`, then seats within each row starting
    /// at `counter`, for a free seat in `wagon`. When `pos` is `Some(p)`, the
    /// seat must lie on the same side of `z = dist` as `p[2]`. Increments
    /// `counter` on hit and returns the global seat index, or `RSEAT_NONE`
    /// (`0xffff`) for none.
    pub fn find_free_seat(
        &self,
        counter: &mut u32,
        wagon: u32,
        pos: Option<[f32; 3]>,
        dist: f32,
    ) -> u32 {
        let num_rows = self.rows.len() as u32;
        if num_rows == 0 {
            return RSEAT_NONE;
        }
        for i in 0..num_rows {
            let r = (counter.wrapping_add(i) % num_rows) as usize;
            let num_seats = self.rows[r].num_seats;
            if num_seats == 0 {
                continue;
            }
            for j in 0..num_seats {
                let s = counter.wrapping_add(j) % num_seats;
                let s_idx = s as usize;
                if self.rows[r].state[s_idx] == RSEAT_FREE && self.rows[r].wagon == wagon {
                    let seat = self.rows[r].first_seat + s;
                    let side_ok = match pos {
                        None => true,
                        Some(p) => {
                            let seat_z = self.get_seat_pos(seat)[2];
                            (p[2] < dist && seat_z < dist) || (p[2] > dist && seat_z > dist)
                        }
                    };
                    if side_ok {
                        *counter = counter.wrapping_add(1);
                        return seat;
                    }
                }
            }
        }
        RSEAT_NONE
    }

    /// GAME `0x482810` `S_RailSeats::NumFreeSeats` (`C_railway.cpp:68-80`):
    /// counts free seats in `wagon`, or across all wagons when `wagon == -1`.
    pub fn num_free_seats(&self, wagon: i32) -> i32 {
        let mut n = 0i32;
        for row in &self.rows {
            if wagon == -1 || wagon as u32 == row.wagon {
                for &st in &row.state {
                    if st == RSEAT_FREE {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// GAME `0x482850` `S_RailSeats::GetSeatPos` (`C_railway.cpp:84-100`):
    /// `start + normalize(end - start) * (seat - first_seat)`, or `[0, 0, 0]`.
    pub fn get_seat_pos(&self, seat: u32) -> [f32; 3] {
        for row in &self.rows {
            if seat >= row.first_seat && seat < row.first_seat + row.num_seats {
                let s = (seat - row.first_seat) as f32;
                let dir = vec_normalize(vec_sub(row.end, row.start));
                return vec_add(vec_scale(dir, s), row.start);
            }
        }
        [0.0; 3]
    }

    /// GAME `0x482a70` `S_RailSeats::GetSeatDir` (`C_railway.cpp:104-112`).
    pub fn get_seat_dir(&self, seat: u32) -> [f32; 3] {
        for row in &self.rows {
            if seat >= row.first_seat && seat < row.first_seat + row.num_seats {
                return row.dir;
            }
        }
        [0.0; 3]
    }

    /// GAME `0x482ae0` `S_RailSeats::EmptySeat` (`C_railway.cpp:116-132`).
    pub fn empty_seat(&mut self, seat: u32, who: SeatOccupant) -> bool {
        for row in &mut self.rows {
            if seat >= row.first_seat && seat < row.first_seat + row.num_seats {
                let s = (seat - row.first_seat) as usize;
                if row.who[s] == Some(who) {
                    row.state[s] = RSEAT_FREE;
                    row.who[s] = None;
                    return true;
                }
            }
        }
        false
    }

    /// GAME `0x482b70` `S_RailSeats::ReserveSeat` (`C_railway.cpp:136-152`).
    pub fn reserve_seat(&mut self, seat: u32, who: SeatOccupant) -> bool {
        for row in &mut self.rows {
            if seat >= row.first_seat && seat < row.first_seat + row.num_seats {
                let s = (seat - row.first_seat) as usize;
                if row.state[s] == RSEAT_FREE {
                    row.state[s] = RSEAT_RESERVED;
                    row.who[s] = Some(who);
                    return true;
                }
            }
        }
        false
    }

    /// GAME `0x482bf0` `S_RailSeats::FullSeat` (`C_railway.cpp:156-183`).
    pub fn full_seat(&mut self, seat: u32, who: SeatOccupant) -> bool {
        for row in &mut self.rows {
            if seat >= row.first_seat && seat < row.first_seat + row.num_seats {
                let s = (seat - row.first_seat) as usize;
                if row.who[s] == Some(who) {
                    match row.state[s] {
                        RSEAT_FREE => {
                            row.who[s] = Some(who);
                            row.state[s] = RSEAT_TAKEN;
                            return true;
                        }
                        RSEAT_RESERVED => {
                            row.state[s] = RSEAT_TAKEN;
                            return true;
                        }
                        RSEAT_TAKEN => {
                            return true;
                        }
                        _ => {}
                    }
                }
            }
        }
        false
    }

    /// GAME `0x482ce0` `S_RailSeats::AddRow` (`C_railway.cpp:187-196`).
    pub fn add_row(&mut self, row: RailSeatRow) {
        self.rows.push(row);
    }

    /// GAME `0x482d60` `S_RailSeats::Duplicate` (`C_railway.cpp:200-218`):
    /// repeats the existing row list `wagons` times in wagon order.
    pub fn duplicate(&mut self, wagons: u32) {
        if self.rows.is_empty() {
            return;
        }
        let template = self.rows.clone();
        let mut new_rows = Vec::with_capacity(template.len() * wagons as usize);
        for _ in 0..wagons {
            for row in &template {
                new_rows.push(row.clone());
            }
        }
        self.rows = new_rows;
    }

    /// GAME `0x482e20` `S_RailSeats::Init` (`C_railway.cpp:223-257`):
    /// duplicates the vehicle's rows across `num_wagons + 1` cars, computes
    /// each row's facing direction (toward the origin's side of the row's
    /// plane), seat count (`max(1, len as u32)`), and initializes every seat
    /// to `RSEAT_FREE`.
    pub fn init(&mut self, num_wagons: u32) {
        let rows_per_wagon = self.rows.len();
        if rows_per_wagon == 0 {
            return;
        }
        self.duplicate(num_wagons + 1);
        let mut seat = 0u32;
        for (i, row) in self.rows.iter_mut().enumerate() {
            let d = vec_sub(row.end, row.start);
            let len = vec_magnitude(d);
            let n = vec_normalize(d);
            let wagon = (i / rows_per_wagon) as u32;
            let mut across = vec_normalize(vec_cross(n, [0.0, 1.0, 0.0]));
            let side = -vec_dot(across, row.start);
            if side < 0.0 {
                across = vec_scale(across, -1.0);
            }
            row.wagon = wagon;
            row.dir = across;
            row.first_seat = seat;
            let num_seats = (len as u32).max(1);
            row.num_seats = num_seats;
            row.state = vec![RSEAT_FREE; num_seats as usize];
            row.who = vec![None; num_seats as usize];
            seat += num_seats;
        }
    }

    /// GAME `0x483290` `S_RailSeats::Destroy` (`C_railway.cpp:261-269`).
    pub fn destroy(&mut self) {
        for row in &mut self.rows {
            row.state.clear();
            row.who.clear();
        }
        self.rows.clear();
    }
}

// ---------------------------------------------------------------------------
// S_rail_human (`0x4832e0`, `0x4841a0`, `0x484500`, `0x4862b0`)
// ---------------------------------------------------------------------------

/// Backend hook for `S_rail_human::SetAnim` (`0x4841a0`), decoupling the
/// passenger state machine from the full animation-set loader and frame ticker.
pub trait RailHumanAnimBackend {
    type Error;
    /// Equivalent of `anim_container->SetAnim(file, false, false, once, 4.0f,
    /// 0.0f, use_track, use_track, NULL, true, -1)`.
    fn set_anim(
        &mut self,
        machine: &mut AnimationMachine,
        def: &RailAnimDef,
    ) -> Result<(), Self::Error>;
    /// Equivalent of `anim_container->IsActive() ? anim_container->Tick(time) : 0`.
    fn tick_anim(&mut self, machine: &mut AnimationMachine, time: u32) -> Result<u32, Self::Error>;
    /// Equivalent of `frame_model->Tick(time); frame_model->Update();`.
    fn tick_and_update_frame(&mut self, frame: FrameKey, time: u32) -> Result<(), Self::Error>;
}

/// `S_rail_human` (`C_railway.h:134-178`, 0x94 bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct RailHuman {
    pub state: i32,
    pub frame_model: Option<FrameKey>,
    pub anim_container: Option<AnimationMachine>,
    pub should_keep_sitting: i32,
    pub animation_number: i32,
    pub new_animation_number: i32,
    pub wagon_index: u32,
    pub seat_index: i32,
    pub anim_running: bool,
    pub target_position: [f32; 3],
    pub look_target: [f32; 3],
    pub fear: RailTimer,
    pub old_state: i32,
    pub old_animation_number: i32,
    pub inverse_global_matrix: SMatrix,
    pub flags: i32,
    pub collision_data: Option<DynamicCollisionObject>,
}

impl Default for RailHuman {
    fn default() -> Self {
        Self::new()
    }
}

impl RailHuman {
    /// GAME `0x4832e0` `S_rail_human::S_rail_human` (`C_railway.cpp:272-277`):
    /// resets `fear` to period 0, sets `old_state = RH_DEAD` (18), and nulls
    /// `collision_data`.
    pub fn new() -> Self {
        let mut fear = RailTimer::default();
        fear.reset(0);
        Self {
            state: RH_CHOOSE_ENTRY,
            frame_model: None,
            anim_container: None,
            should_keep_sitting: 0,
            animation_number: -1,
            new_animation_number: RANIM_BREATH,
            wagon_index: 0,
            seat_index: -1,
            anim_running: false,
            target_position: [0.0; 3],
            look_target: [0.0; 3],
            fear,
            old_state: RH_DEAD,
            old_animation_number: -1,
            inverse_global_matrix: SMatrix::identity(),
            flags: 0,
            collision_data: None,
        }
    }

    /// GAME `0x4841a0` `S_rail_human::SetAnim` (`C_railway.cpp:471-482`):
    /// starts `RAIL_ANIMS[new_animation_number]` when the animation changed,
    /// ticks the animation container (clearing `anim_running` on
    /// `ANIMTICK_END`), ticks/updates `frame_model`, and latches
    /// `animation_number = new_animation_number`.
    pub fn set_anim<B: RailHumanAnimBackend>(
        &mut self,
        time: u32,
        backend: &mut B,
    ) -> Result<(), B::Error> {
        if self.new_animation_number != self.animation_number {
            if let Some(machine) = self.anim_container.as_mut() {
                if let Some(def) = usize::try_from(self.new_animation_number)
                    .ok()
                    .and_then(|idx| RAIL_ANIMS.get(idx))
                {
                    backend.set_anim(machine, def)?;
                }
            }
        }
        if let Some(machine) = self.anim_container.as_mut() {
            let flags = backend.tick_anim(machine, time)?;
            if flags & ANIMTICK_END != 0 {
                self.anim_running = false;
            }
        }
        if let Some(frame) = self.frame_model {
            backend.tick_and_update_frame(frame, time)?;
        }
        self.animation_number = self.new_animation_number;
        Ok(())
    }

    /// GAME `0x484500` `S_rail_human::Done` (`C_railway.cpp:567-579`):
    /// drops `anim_container` and erases `collision_data` from `gifCollision`.
    pub fn done(&mut self, collision: &mut GameCollision) -> Result<(), DynamicCollisionError> {
        self.anim_container = None;
        if let Some(mut coll) = self.collision_data.take() {
            collision.dyn_erase(&mut coll)?;
        }
        Ok(())
    }

    /// GAME `0x4862b0` `S_rail_human::IsWoman` (`C_railway.cpp:929-945`):
    /// looks up child frame `"back1"` in `arena` and checks whether its
    /// property string has `strlen > 3` and first character `'B'` / `'b'`.
    pub fn is_woman(&self, arena: &ModelArena) -> Result<bool, String> {
        let Some(root) = self.frame_model else {
            return Ok(false);
        };
        let back = find_child_frame(arena, root, Some(b"back1"), ENUMF_ALL, FIND_CHILD_VISITS)
            .map_err(|error| format!("S_rail_human::IsWoman FindChildFrame(back1): {error:?}"))?;
        let Some(back) = back else {
            return Ok(false);
        };
        let prop = arena
            .frame_property_or_empty(back)
            .map_err(|error| format!("S_rail_human::IsWoman GetProperty: {error:?}"))?;
        Ok(is_woman_property(prop))
    }
}

/// Pure property predicate of `S_rail_human::IsWoman` (`Game.exe 0x4862b0`):
/// trims at NUL, requires `len > 3`, uppercases `prop[0]`, and returns true iff
/// `(prop[0] - 'A') == 1` (`'B'` / `'b'`).
pub fn is_woman_property(prop: &[u8]) -> bool {
    let trimmed = match prop.iter().position(|&b| b == 0) {
        Some(nul) => &prop[..nul],
        None => prop,
    };
    if trimmed.len() > 3 {
        let upper = trimmed[0].to_ascii_uppercase();
        return upper.wrapping_sub(b'A') == 1;
    }
    false
}

/// Pure passenger-model filter from `C_railway::GameInit` (`C_railway.cpp:2362-2376`):
/// skips pedestrian models whose `"back1"` property has `strlen > 3` and
/// uppercased `prop[2]` in `{'B', 'D', 'E'}` (police / gangsters / special).
pub fn should_skip_passenger_model_property(prop: &[u8]) -> bool {
    let trimmed = match prop.iter().position(|&b| b == 0) {
        Some(nul) => &prop[..nul],
        None => prop,
    };
    if trimmed.len() > 3 {
        let c = trimmed[2].to_ascii_uppercase();
        return c == b'B' || c == b'D' || c == b'E';
    }
    false
}

// ---------------------------------------------------------------------------
// rail_entries (`0x494cd0`, `0x494d40`) & GenEntries / DestroyEntries (`0x494d80`, `0x494d50`)
// ---------------------------------------------------------------------------

/// `rentry` (`C_railway.h:17-23`), exported to `C_traffic_generator::RailwayInStation`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct REntry {
    pub wagon: u32,
    pub entry: u32,
    pub pos: [f32; 3],
    pub dir: [f32; 3],
}

/// `rail_entry` (`C_railway.h:182-186`, 0x18 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RailEntry {
    pub inner_pos: [f32; 3],
    pub outer_pos: [f32; 3],
}

/// `rail_entries` (`C_railway.h:189-197`, 8 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RailEntries {
    pub entries: Vec<RailEntry>,
}

impl RailEntries {
    /// GAME `0x494cd0` `rail_entries::AddEntry` (`C_railway.cpp:3920-3931`).
    pub fn add_entry(&mut self, entry: RailEntry) {
        self.entries.push(entry);
    }

    /// GAME `0x494d40` `rail_entries::Destroy` (`C_railway.cpp:3935-3939`).
    pub fn destroy(&mut self) {
        self.entries.clear();
    }
}

// ---------------------------------------------------------------------------
// rail_doors (`0x496800`..`0x496a90`)
// ---------------------------------------------------------------------------

/// `rail_doors` (`C_railway.h:207-229`, 0x4c bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct RailDoors {
    pub leaves_right: Vec<FrameKey>,
    pub leaves_left: Vec<FrameKey>,
    pub state: i32,
    pub axis: [f32; 3],
    pub rot_right: SQuat,
    pub rot_left: SQuat,
    pub angle: f32,
    pub speed: f32,
    pub max_angle: f32,
}

impl Default for RailDoors {
    fn default() -> Self {
        let mut doors = Self {
            leaves_right: Vec::new(),
            leaves_left: Vec::new(),
            state: RDOORS_CLOSED,
            axis: [0.0, 1.0, 0.0],
            rot_right: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            rot_left: SQuat {
                wxyz: [1.0, 0.0, 0.0, 0.0],
            },
            angle: 0.0,
            speed: 1.0,
            max_angle: PI * 0.5,
        };
        doors.init();
        doors
    }
}

impl RailDoors {
    /// GAME `0x496800` `rail_doors::Open` (`C_railway.cpp:4318-4322`).
    pub fn open(&mut self) {
        if self.state != RDOORS_OPEN {
            self.state = RDOORS_OPENING;
        }
    }

    /// GAME `0x496810` `rail_doors::Close` (`C_railway.cpp:4326-4330`).
    pub fn close(&mut self) {
        if self.state != RDOORS_CLOSED {
            self.state = RDOORS_CLOSING;
        }
    }

    /// GAME `0x496900` `rail_doors::Tick` (`C_railway.cpp:4347-4368`).
    pub fn tick(&mut self, time: i32) {
        let dt = (time as f32) * 0.001_f32;
        match self.state {
            RDOORS_OPENING => {
                self.angle += self.speed * dt;
                if self.angle >= PI * 0.5 {
                    self.angle = PI * 0.5;
                    self.state = RDOORS_OPEN;
                }
            }
            RDOORS_CLOSING => {
                self.angle -= self.speed * dt;
                if self.angle <= 0.0 {
                    self.angle = 0.0;
                    self.state = RDOORS_CLOSED;
                }
            }
            _ => {}
        }
    }

    /// GAME `0x496970` `rail_doors::AddFrame` (`C_railway.cpp:4372-4396`):
    /// `first == true` appends to `leaves_right` (`RAIL_DOOR_*_R`), `false` to
    /// `leaves_left` (`RAIL_DOOR_*_L`).
    pub fn add_frame(&mut self, frame: FrameKey, first: bool) {
        if first {
            self.leaves_right.push(frame);
        } else {
            self.leaves_left.push(frame);
        }
    }

    /// GAME `0x496a40` `rail_doors::Init` (`C_railway.cpp:4400-4409`):
    /// closed, no leaves, axis `(0, 1, 0)`, `max_angle = PI/2`, `speed = 1.0`.
    pub fn init(&mut self) {
        self.leaves_left.clear();
        self.leaves_right.clear();
        self.angle = 0.0;
        self.max_angle = PI * 0.5;
        self.speed = 1.0;
        self.axis = [0.0, 1.0, 0.0];
        self.state = RDOORS_CLOSED;
    }

    /// GAME `0x496a90` `rail_doors::Destroy` (`C_railway.cpp:4413-4419`).
    pub fn destroy(&mut self) {
        self.leaves_right.clear();
        self.leaves_left.clear();
    }
}

// ---------------------------------------------------------------------------
// rail_glass & rail_window (`0x496ac0`, `0x496b40`, `0x496ba0`, `0x496c40`)
// ---------------------------------------------------------------------------

/// Opaque resource identities for window materials/meshes owned by the graphics
/// backend (`I3D_material *` / `I3D_mesh_object *`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RailMaterialId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RailMeshId(pub u32);

/// Graphics/frame backend for `rail_glass::GameInit` / `GameDone` and
/// `rail_window::Restore`.
pub trait RailGlassBackend {
    type Error;
    /// Reads `((I3D_object *)frame)->GetMesh()->GetLOD(0)->GetFGroup(0)->GetMaterial()`.
    fn first_window_material(
        &mut self,
        frame: FrameKey,
    ) -> Result<Option<RailMaterialId>, Self::Error>;
    /// Allocates a duplicate material with the cracked-glass textures
    /// (`RAIL_GLASS_CRACKED_DIFFUSE`, `RAIL_GLASS_CRACKED_ALPHA`, flags `4`).
    fn create_cracked_glass_material(
        &mut self,
        orig: RailMaterialId,
    ) -> Result<Option<RailMaterialId>, Self::Error>;
    /// Releases a material (`I3D_material::Release`).
    fn release_material(&mut self, mat: RailMaterialId) -> Result<(), Self::Error>;
    /// Restores a window's mesh (`SetMesh(own_mesh, false)`), puts `mat` back
    /// on `cracked_mesh`'s LOD0 fgroup 0, and releases `mat` and `cracked_mesh`.
    fn restore_window_mesh(
        &mut self,
        frame: FrameKey,
        own_mesh: Option<RailMeshId>,
        cracked_mesh: RailMeshId,
        orig_material: Option<RailMaterialId>,
    ) -> Result<(), Self::Error>;
    /// `frame->SetOn(on)`.
    fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), Self::Error>;
}

/// `rail_window` (`C_railway.h:237-249`, 0x14 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailWindow {
    pub state: i32,
    pub frame: Option<FrameKey>,
    pub wagon_num: i32,
    pub cracked_mesh: Option<RailMeshId>,
    pub own_mesh: Option<RailMeshId>,
}

impl Default for RailWindow {
    fn default() -> Self {
        Self {
            state: RWINDOW_WHOLE,
            frame: None,
            wagon_num: -1,
            cracked_mesh: None,
            own_mesh: None,
        }
    }
}

impl RailWindow {
    /// GAME `0x496c40` `rail_window::Restore` (`C_railway.cpp:4474-4487`):
    /// resets `state = RWINDOW_WHOLE`, restores `own_mesh` and releases
    /// `cracked_mesh` when cracked, and turns `frame` back on (`SetOn(true)`).
    pub fn restore<B: RailGlassBackend>(
        &mut self,
        orig_material: Option<RailMaterialId>,
        backend: &mut B,
    ) -> Result<(), B::Error> {
        self.state = RWINDOW_WHOLE;
        if let Some(cracked) = self.cracked_mesh.take() {
            let own = self.own_mesh.take();
            if let Some(frame) = self.frame {
                backend.restore_window_mesh(frame, own, cracked, orig_material)?;
            }
        }
        if let Some(frame) = self.frame {
            backend.set_frame_on(frame, true)?;
        }
        Ok(())
    }
}

/// `rail_glass` (`C_railway.h:252-266`, 0x14 bytes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RailGlass {
    pub windows: Vec<RailWindow>,
    pub orig_material: Option<RailMaterialId>,
    pub glass_material: Option<RailMaterialId>,
}

impl RailGlass {
    /// GAME `0x496ac0` `rail_glass::GameInit` (`C_railway.cpp:4423-4441`):
    /// when at least one window was enumerated, takes the first window's
    /// material and creates a cracked-glass duplicate with `"2ft19r.bmp"` /
    /// `"2ft19r+.bmp"` (flags `4`).
    pub fn game_init<B: RailGlassBackend>(&mut self, backend: &mut B) -> Result<(), B::Error> {
        if let Some(first) = self.windows.first() {
            if let Some(frame) = first.frame {
                let orig = backend.first_window_material(frame)?;
                self.orig_material = orig;
                if let Some(orig_mat) = orig {
                    self.glass_material = backend.create_cracked_glass_material(orig_mat)?;
                }
            }
        }
        Ok(())
    }

    /// GAME `0x496b40` `rail_glass::GameDone` (`C_railway.cpp:4445-4455`):
    /// restores every window with `orig_material`, empties `windows`, and
    /// releases `glass_material`.
    pub fn game_done<B: RailGlassBackend>(&mut self, backend: &mut B) -> Result<(), B::Error> {
        let orig = self.orig_material;
        for window in &mut self.windows {
            window.restore(orig, backend)?;
        }
        self.windows.clear();
        if let Some(glass_mat) = self.glass_material.take() {
            backend.release_material(glass_mat)?;
        }
        Ok(())
    }

    /// GAME `0x496ba0` `rail_glass::AddWindow` (`C_railway.cpp:4459-4470`).
    pub fn add_window(&mut self, window: RailWindow) {
        self.windows.push(window);
    }
}

// ---------------------------------------------------------------------------
// Dummy property parser & Enumerate (`0x493a00`, `0x494590`, `0x492e00`)
// ---------------------------------------------------------------------------

/// `raildummy` (`C_railway.h:278-284`, 0x10 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailDummy {
    pub kind: i32,
    pub num: i32,
    pub side: i32,
    pub frame: FrameKey,
}

/// Faithful MSVC CRT `atoi` subset used by `cbEnumDummies` (`0x493a00`):
/// skips leading ASCII whitespace, accepts optional `+`/`-`, accumulates
/// decimal digits into wrapping `i32`, stops at the first non-digit.
fn c_atoi(bytes: &[u8]) -> i32 {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let mut neg = false;
    if i < bytes.len() {
        if bytes[i] == b'-' {
            neg = true;
            i += 1;
        } else if bytes[i] == b'+' {
            i += 1;
        }
    }
    let mut val = 0i32;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        val = val.wrapping_mul(10).wrapping_add((bytes[i] - b'0') as i32);
        i += 1;
    }
    if neg {
        val.wrapping_neg()
    } else {
        val
    }
}

fn trim_c_str(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(nul) => &bytes[..nul],
        None => bytes,
    }
}

fn parse_prefixed_dummy(
    name: &[u8],
    prefix: &[u8],
    kind: i32,
    side0: u8,
    side1: u8,
    frame: FrameKey,
) -> Option<RailDummy> {
    if name.len() < prefix.len() || &name[..prefix.len()] != prefix {
        return None;
    }
    let i = prefix.len();
    let len = name.len();
    // Exact Game.exe 0x493b50/0x493c5e/0x494110 scan: j starts at i + 1 and
    // checks `name[j] != '_'`, failing if `j == len` before finding '_'.
    let mut j = i + 1;
    loop {
        if j >= len {
            return None;
        }
        if name[j] == b'_' {
            break;
        }
        j += 1;
    }
    let num = c_atoi(&name[i..j]);
    let k = j + 1;
    if k < len {
        let c = name[k];
        if c == side0 {
            return Some(RailDummy {
                kind,
                num,
                side: 0,
                frame,
            });
        }
        if c == side1 {
            return Some(RailDummy {
                kind,
                num,
                side: 1,
                frame,
            });
        }
    }
    None
}

/// GAME `0x493a00` `cbEnumDummies` (`C_railway.cpp:3686-3829`; verified
/// against `Game.exe 0x493a00..0x494200`): classifies one frame's property
/// string into `RDUMMY_COLL`, `RDUMMY_GLASS`, `RDUMMY_ENTRY`, `RDUMMY_ROW`, or
/// `RDUMMY_DOOR`.
pub fn parse_rail_dummy_property(property: &[u8], frame: FrameKey) -> Option<RailDummy> {
    let name = trim_c_str(property);
    if name == b"RAIL_COLL" {
        return Some(RailDummy {
            kind: RDUMMY_COLL,
            num: 0,
            side: 0,
            frame,
        });
    }
    if name == b"[DEFORM GLASS]" {
        return Some(RailDummy {
            kind: RDUMMY_GLASS,
            num: 0,
            side: 0,
            frame,
        });
    }
    if let Some(rd) = parse_prefixed_dummy(name, b"RAIL_ENTRY", RDUMMY_ENTRY, b'S', b'E', frame) {
        return Some(rd);
    }
    if let Some(rd) = parse_prefixed_dummy(name, b"RAIL_ROW", RDUMMY_ROW, b'S', b'E', frame) {
        return Some(rd);
    }
    if let Some(rd) = parse_prefixed_dummy(name, b"RAIL_DOOR", RDUMMY_DOOR, b'R', b'L', frame) {
        return Some(rd);
    }
    None
}

/// GAME `0x494590` `cbEnumDummiesVagons` (`C_railway.cpp:3833-3844`):
/// classifies a wagon frame's property string, accepting only `"[DEFORM GLASS]"`.
pub fn parse_rail_wagon_dummy_property(property: &[u8], frame: FrameKey) -> Option<RailDummy> {
    let name = trim_c_str(property);
    if name == b"[DEFORM GLASS]" {
        Some(RailDummy {
            kind: RDUMMY_GLASS,
            num: 0,
            side: 0,
            frame,
        })
    } else {
        None
    }
}

fn is_visual_or_dummy(kind: FrameKind) -> bool {
    matches!(
        kind,
        FrameKind::Mesh
            | FrameKind::Lensflare
            | FrameKind::Projector
            | FrameKind::Singlemesh
            | FrameKind::Dummy
    )
}

// ---------------------------------------------------------------------------
// Lights, Semaphores, Schedule, Globals (`C_railway` statics)
// ---------------------------------------------------------------------------

/// `S_rail_light` (`C_railway.h:288-294`, 0x24 bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailLight {
    pub pos: [f32; 3],
    pub rot: SQuat,
    pub frame: FrameKey,
    pub parent: FrameKey,
}

/// `S_rail_semaphore` (`C_railway.h:305-311`, 8 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RailSemaphore {
    pub crossing_index: usize,
    pub node_index: usize,
}

/// `S_shedule_item` (`C_railway.h:315-321`, 8 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduleItem {
    pub node_index: usize,
    pub time_ms: u32,
}

/// Which global semaphore phase axis `C_railway::semaphore_phase` (+0x1dc)
/// currently points at (`C_game::semaphore_phase_x` or `_z`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemaphoreAxis {
    X,
    Z,
}

/// Owned `C_railway` class-level statics (`Game.exe 0x63d79c..0x63d7e8`):
/// `salina_v_kine` (`0x63d7ac`), `shedule_table` (`0x63d7c8`), `semaphores`
/// (`0x63d7b4`), `rlws` (`0x63d79c`), `rain_dummy` (`0x63d7b0`), and
/// `S_RailSeats::FindFreeSeat`'s static `counter` (`0x63d7e8`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RailwayGlobalState {
    pub salina_v_kine: bool,
    pub shedule_table: Vec<ScheduleItem>,
    pub semaphores: Vec<RailSemaphore>,
    pub rlws: Vec<ActorReferenceId>,
    pub rain_dummy: Option<FrameKey>,
    /// `S_RailSeats::FindFreeSeat` static counter (`Game.exe 0x63d7e8`).
    pub seat_counter: u32,
}

impl RailwayGlobalState {
    pub fn new() -> Self {
        Self::default()
    }

    /// `C_railway::SetSalinaVKine` (`GAME 0x51ad70`).
    pub fn set_salina_v_kine(&mut self, visible: bool) {
        self.salina_v_kine = visible;
    }

    /// Clears mission-scoped statics (`shedule_table`, `rlws`, `semaphores`,
    /// `rain_dummy`), as `C_railway::GameDone` (`0x48cfa0`) empties them.
    pub fn clear_mission_statics(&mut self) {
        self.shedule_table.clear();
        self.rlws.clear();
        self.semaphores.clear();
        self.rain_dummy = None;
    }
}

// ---------------------------------------------------------------------------
// Owned RailwayRuntimeState (`C_railway` instance runtime fields)
// ---------------------------------------------------------------------------

/// Owned `RAIL_COLL` dummy dynamic collision with its heap-allocated matrices
/// (`C_railway::dummy_colls`, +0xec).
#[derive(Clone, Debug, PartialEq)]
pub struct RailDummyCollision {
    pub coll: DynamicCollisionObject,
    pub matrix: SMatrix,
    pub inv_matrix: SMatrix,
}

/// Owned runtime state of one `C_railway` actor (`C_railway.h:483-580`),
/// populated during `GameInit` / `Enumerate` / `Place` and released in
/// `GameDone`.
#[derive(Clone, Debug, PartialEq)]
pub struct RailwayRuntimeState {
    /// `+0x70`: direction to `back_nodes[0]` when the node was taken.
    pub node_dir: [f32; 3],
    /// `+0x7c`: rail web node indices behind the vehicle (`[0]` = current target node).
    pub back_nodes: Vec<u32>,
    /// `+0x8c`: `(num_wagons + 1) * wagon_length + 30.0`.
    pub back_dist: f32,
    /// `+0x90`, `+0x9c`: vehicle front/back positions along the rail.
    pub front_pos: [f32; 3],
    pub back_pos: [f32; 3],
    /// `+0xa8`: rail web node indices ahead of `back_nodes[0]`.
    pub forward_nodes: Vec<u32>,
    /// `+0xb8`: spring oscillation angles, length `num_wagons + 1`.
    pub wagon_angles: Vec<f32>,
    /// `+0xbc`, `+0xc0`, `+0xc4`: per-wagon position, direction, and frame (`len == num_wagons`).
    pub wagon_pos: Vec<[f32; 3]>,
    pub wagon_dirs: Vec<[f32; 3]>,
    pub wagon_frames: Vec<Option<FrameKey>>,
    /// `+0xc8`, `+0xcc`: per-car deltas (`len == num_wagons + 1`).
    pub pos_deltas: Vec<[f32; 3]>,
    pub dir_deltas: Vec<[f32; 3]>,
    /// `+0xd0`, `+0xd4`, `+0xd8`, `+0xdc`, `+0xe0`, `+0xe4`.
    pub safe_speed: f32,
    pub drive_speed: f32,
    pub state_time: u32,
    pub rlw_state: u32,
    pub saved_rlw_state: u32,
    pub rlw_flags: u32,
    /// `+0xe8`: main vehicle collision `[0]` followed by one per wagon (`len == num_wagons + 1`).
    pub colls: Vec<DynamicCollisionObject>,
    /// `+0xec`: `RAIL_COLL` dummy collisions and their owned matrices.
    pub dummy_colls: Vec<RailDummyCollision>,
    /// `+0xfc`: per-car internal collision key lists (`len == num_wagons + 1`).
    pub dyn_colls: Vec<Vec<DynamicCollisionKey>>,
    /// `+0x100`: boarding/alighting passenger sphere collisions.
    pub person_colls: Vec<DynamicCollisionObject>,
    /// `+0x110`: inverse world matrices for main car + each wagon (`len == num_wagons + 1`).
    pub inv_matrices: Vec<SMatrix>,
    /// `+0x158`: horn timer.
    pub horn_timer: RailTimer,
    /// `+0x160`: railway actor ahead on the same rail loop (`None` before first search).
    pub ahead: Option<ActorReferenceId>,
    /// `+0x164`, `+0x168`: optional `"DUMMY_COL"` child frame and its unscaled matrix.
    pub coll_frame: Option<FrameKey>,
    pub coll_matrix: SMatrix,
    /// `+0x1a8`..`+0x1c8`: vehicle parameters & derived kinematics.
    pub num_wagons: i32,
    pub vehicle_length: f32,
    pub wagon_length: f32,
    pub max_speed: f32,
    pub acceleration: f32,
    pub vehicle_mass: f32,
    pub inv_mass: f32,
    pub brake_dist: f32,
    pub inv_inertia: f32,
    pub move_velocity: [f32; 3],
    /// `+0x1d8`, `+0x1d9`.
    pub metro: bool,
    pub collided: bool,
    /// `+0x1dc`: selected semaphore phase axis (`semaphore_phase_x` or `_z`).
    pub semaphore_axis: Option<SemaphoreAxis>,
    /// `+0x1e0`, `+0x1e8`, `+0x234`, `+0x248`.
    pub entries: RailEntries,
    pub doors: RailDoors,
    pub glass: RailGlass,
    pub seats: RailSeats,
    /// `+0x250`: passengers (excluding `driver` stored separately below;
    /// `driver_in_persons` tracks whether `&driver` was pushed into `persons`).
    pub persons: Vec<RailHuman>,
    pub driver_in_persons: bool,
    /// `+0x270`, `+0x274`: inner (exit) and outer (boarding) `S_using_object` arrays.
    pub inner_entries: Vec<UsingObjectRecord>,
    pub outer_entries: Vec<UsingObjectRecord>,
    /// `+0x278`: night projector lights.
    pub lights: Vec<RailLight>,
    /// `+0x288`: boarding/alighting lock counter.
    pub lock_count: u32,
    /// `+0x28c`, `+0x298`, `+0x29c`: engine, horn, brousicka sounds & IDs.
    pub sounds: [Option<SoundKey>; 3],
    pub extra_sound: Option<FrameKey>,
    pub sound_ids: [i32; 3],
    /// `+0x2a8`, `+0x2ac`.
    pub visibility: i32,
    pub material: i32,
    /// `+0x2b0`: driver (`"ridic"`).
    pub driver: RailHuman,
    /// `+0x344`, `+0x348`.
    pub center_z: f32,
    pub bound: MeshBoundVolume,
    /// Current vehicle world position and direction (`C_actor::pos`/`dir` mirror
    /// updated by `Place`).
    pub pos: [f32; 3],
    pub dir: [f32; 3],
}

impl Default for RailwayRuntimeState {
    fn default() -> Self {
        Self::new()
    }
}

impl RailwayRuntimeState {
    /// Constructor defaults matching `C_railway::C_railway` (`Game.exe 0x4865b0`).
    pub fn new() -> Self {
        Self {
            node_dir: [0.0; 3],
            back_nodes: Vec::new(),
            back_dist: 0.0,
            front_pos: [0.0; 3],
            back_pos: [0.0; 3],
            forward_nodes: Vec::new(),
            wagon_angles: Vec::new(),
            wagon_pos: Vec::new(),
            wagon_dirs: Vec::new(),
            wagon_frames: Vec::new(),
            pos_deltas: Vec::new(),
            dir_deltas: Vec::new(),
            safe_speed: 12.5,
            drive_speed: 0.0,
            state_time: 10_000,
            rlw_state: RLW_DRIVE,
            saved_rlw_state: RLW_DRIVE,
            rlw_flags: 0,
            colls: Vec::new(),
            dummy_colls: Vec::new(),
            dyn_colls: Vec::new(),
            person_colls: Vec::new(),
            inv_matrices: Vec::new(),
            horn_timer: RailTimer::default(),
            ahead: None,
            coll_frame: None,
            coll_matrix: SMatrix::identity(),
            num_wagons: 1,
            vehicle_length: 8.0,
            wagon_length: 17.0,
            max_speed: 12.5,
            acceleration: 3.0,
            vehicle_mass: 10_000.0,
            inv_mass: 1.0 / 10_000.0,
            brake_dist: 0.0,
            inv_inertia: 0.0,
            move_velocity: [0.0; 3],
            metro: false,
            collided: false,
            semaphore_axis: None,
            entries: RailEntries::default(),
            doors: RailDoors::default(),
            glass: RailGlass::default(),
            seats: RailSeats::default(),
            persons: Vec::new(),
            driver_in_persons: false,
            inner_entries: Vec::new(),
            outer_entries: Vec::new(),
            lights: Vec::new(),
            lock_count: 0,
            sounds: [None; 3],
            extra_sound: None,
            sound_ids: [0; 3],
            visibility: RAILVIS_SHOWN,
            material: 0,
            driver: RailHuman::new(),
            center_z: 0.0,
            bound: MeshBoundVolume::CONSTRUCTOR,
            pos: [0.0; 3],
            dir: [0.0, 0.0, 1.0],
        }
    }

    /// GAME `0x497980` `C_railway::Lock`.
    pub fn lock(&mut self) {
        self.lock_count = self.lock_count.wrapping_add(1);
    }

    /// GAME `0x497990` `C_railway::Unlock`.
    pub fn unlock(&mut self) {
        if self.lock_count > 0 {
            self.lock_count -= 1;
        }
    }

    /// GAME `0x497c90` `C_railway::SetRLWState` (`C_railway.cpp:4742-4747`):
    /// sets `rlw_state = state`; if `state == RLW_DRIVE` and
    /// `sounds[RAILSND_ENGINE]` is present, invokes `on_engine_sound` with that
    /// `SoundKey` (equivalent to `sounds[RAILSND_ENGINE]->SetOn(true)`).
    pub fn set_rlw_state<F>(&mut self, state: u32, mut on_engine_sound: F)
    where
        F: FnMut(SoundKey),
    {
        if state == RLW_DRIVE {
            if let Some(sound) = self.sounds[RAILSND_ENGINE] {
                on_engine_sound(sound);
            }
        }
        self.rlw_state = state;
    }

    // -----------------------------------------------------------------------
    // Entries: GenEntries (`0x494d80`), DestroyEntries (`0x494d50`),
    // Add/Remove Outer/Inner Entries (`0x495100`..`0x495220`)
    // -----------------------------------------------------------------------

    /// GAME `0x494d80` `C_railway::GenEntries` (`C_railway.cpp:3954-4012`;
    /// verified against `Game.exe 0x494e80..0x4950f0`): builds
    /// `(num_wagons + 1) * entries.len()` outer (boarding) and inner (exit)
    /// `S_using_object` records.
    ///
    /// Preserves the exact PC distinction: car 0 uses `USING_ACTION_BOARD_TRAIN`
    /// / `EXIT_TRAIN` when `self.metro` else `BOARD_TROLLEY` / `EXIT_TROLLEY`,
    /// whereas wagons `1..=num_wagons` unconditionally store
    /// `USING_ACTION_BOARD_TRAIN` (`2007`) and `USING_ACTION_EXIT_TRAIN` (`2008`).
    pub fn gen_entries(
        &mut self,
        actor: ActorReferenceId,
        main_frame: FrameReferenceId,
        wagon_frame_refs: &[FrameReferenceId],
    ) {
        let num_entries = self.entries.entries.len();
        let num_wagons = self.num_wagons.max(0) as usize;
        let total = (num_wagons + 1) * num_entries;
        self.inner_entries.clear();
        self.outer_entries.clear();
        self.inner_entries.reserve(total);
        self.outer_entries.reserve(total);

        let main_board = if self.metro {
            USING_ACTION_BOARD_TRAIN
        } else {
            USING_ACTION_BOARD_TROLLEY
        };
        let main_exit = if self.metro {
            USING_ACTION_EXIT_TRAIN
        } else {
            USING_ACTION_EXIT_TROLLEY
        };

        for (i, entry) in self.entries.entries.iter().enumerate() {
            let mut outer_pos = entry.outer_pos;
            outer_pos[1] += 1.0_f32;
            let mut inner_pos = entry.inner_pos;
            inner_pos[1] += 1.0_f32;

            self.outer_entries.push(UsingObjectRecord {
                pos: outer_pos,
                radius_sq: 0.8_f32,
                matrix: Some(UsingObjectMatrix::FrameWorld(main_frame)),
                flags: 0,
                frame: None,
                actor: Some(actor),
                sector: None,
                scripted: false,
                item: GameItem {
                    id: GAMEITEM_SPECIAL_ACTION,
                    clip_out: 0,
                    ammo_loaded: main_board,
                    ammo_spare: 0,
                    using_object: Some(UsingObjectId::RailwayOuter { actor, index: i }),
                },
            });
            self.inner_entries.push(UsingObjectRecord {
                pos: inner_pos,
                radius_sq: 0.8_f32,
                matrix: Some(UsingObjectMatrix::FrameWorld(main_frame)),
                flags: 0,
                frame: None,
                actor: Some(actor),
                sector: None,
                scripted: false,
                item: GameItem {
                    id: GAMEITEM_SPECIAL_ACTION,
                    clip_out: 0,
                    ammo_loaded: main_exit,
                    ammo_spare: 0,
                    using_object: Some(UsingObjectId::RailwayInner { actor, index: i }),
                },
            });
        }

        for w in 0..num_wagons {
            let wagon_ref = wagon_frame_refs.get(w).copied();
            for (i, entry) in self.entries.entries.iter().enumerate() {
                let idx = (w + 1) * num_entries + i;
                let mut outer_pos = entry.outer_pos;
                outer_pos[1] += 1.0_f32;
                let mut inner_pos = entry.inner_pos;
                inner_pos[1] += 1.0_f32;

                self.outer_entries.push(UsingObjectRecord {
                    pos: outer_pos,
                    radius_sq: 0.8_f32,
                    matrix: wagon_ref.map(UsingObjectMatrix::FrameWorld),
                    flags: 0,
                    frame: None,
                    actor: Some(actor),
                    sector: None,
                    scripted: false,
                    item: GameItem {
                        id: GAMEITEM_SPECIAL_ACTION,
                        clip_out: 0,
                        ammo_loaded: USING_ACTION_BOARD_TRAIN,
                        ammo_spare: 0,
                        using_object: Some(UsingObjectId::RailwayOuter { actor, index: idx }),
                    },
                });
                self.inner_entries.push(UsingObjectRecord {
                    pos: inner_pos,
                    radius_sq: 0.8_f32,
                    matrix: wagon_ref.map(UsingObjectMatrix::FrameWorld),
                    flags: 0,
                    frame: None,
                    actor: Some(actor),
                    sector: None,
                    scripted: false,
                    item: GameItem {
                        id: GAMEITEM_SPECIAL_ACTION,
                        clip_out: 0,
                        ammo_loaded: USING_ACTION_EXIT_TRAIN,
                        ammo_spare: 0,
                        using_object: Some(UsingObjectId::RailwayInner { actor, index: idx }),
                    },
                });
            }
        }
    }

    /// GAME `0x494d50` `C_railway::DestroyEntries` (`C_railway.cpp:3943-3949`).
    pub fn destroy_entries(&mut self) {
        self.inner_entries.clear();
        self.outer_entries.clear();
    }

    /// GAME `0x495100` `C_railway::AddOuterEntries` (`C_railway.cpp:4016-4020`).
    pub fn add_outer_entries(&self, actor: ActorReferenceId, using_objects: &mut UsingObjects) {
        for (index, record) in self.outer_entries.iter().enumerate() {
            using_objects.add_object(UsingObjectEntry {
                object: UsingObjectId::RailwayOuter { actor, index },
                flags: record.flags,
                frame: record.frame,
            });
        }
    }

    /// GAME `0x495160` `C_railway::AddInnerEntries` (`C_railway.cpp:4024-4028`).
    pub fn add_inner_entries(&self, actor: ActorReferenceId, using_objects: &mut UsingObjects) {
        for (index, record) in self.inner_entries.iter().enumerate() {
            using_objects.add_object(UsingObjectEntry {
                object: UsingObjectId::RailwayInner { actor, index },
                flags: record.flags,
                frame: record.frame,
            });
        }
    }

    /// GAME `0x4951c0` `C_railway::RemoveOuterEntries` (`C_railway.cpp:4032-4036`).
    pub fn remove_outer_entries(
        &self,
        actor: ActorReferenceId,
        using_objects: &mut UsingObjects,
    ) -> Result<(), String> {
        for index in 0..self.outer_entries.len() {
            using_objects.del_object(UsingObjectId::RailwayOuter { actor, index })?;
        }
        Ok(())
    }

    /// GAME `0x495220` `C_railway::RemoveInnerEntries` (`C_railway.cpp:4040-4044`).
    pub fn remove_inner_entries(
        &self,
        actor: ActorReferenceId,
        using_objects: &mut UsingObjects,
    ) -> Result<(), String> {
        for index in 0..self.inner_entries.len() {
            using_objects.del_object(UsingObjectId::RailwayInner { actor, index })?;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Path & placement algorithms (`0x486c30`, `0x486db0`, `0x4f28c0`,
    // `0x487120`, `0x4877a0`, `0x487d30`, `0x48f860`)
    // -----------------------------------------------------------------------

    /// GAME `0x486c30` `C_railway::CreateBackVector` (`C_railway.cpp:1093-1115`):
    /// extends `back_nodes` backward along `WEBF_ONEWAY` connections (scanning
    /// each node's connections in reverse order) until `back_nodes.len() == 100`
    /// or more than 2 nodes (`count > 2`, i.e. 3 nodes) lie farther from `pos`
    /// than `self.back_dist`.
    pub fn create_back_vector(
        &mut self,
        web: &WebPathView<'_>,
        pos: [f32; 3],
    ) -> Result<(), String> {
        if self.back_nodes.is_empty() {
            return Ok(());
        }
        let mut count = 0u32;
        while self.back_nodes.len() < 100 {
            let last_idx = *self.back_nodes.last().unwrap() as usize;
            let node = web
                .node(last_idx)
                .ok_or_else(|| format!("CreateBackVector: web node {last_idx} not live"))?;
            let mut pushed = false;
            for i in (0..usize::from(node.connection_count())).rev() {
                if let Some(conn) = node.connection(i) {
                    if conn.flags() & WEBF_ONEWAY != 0 {
                        self.back_nodes.push(u32::from(conn.node_index));
                        pushed = true;
                        break;
                    }
                }
            }
            if !pushed {
                break;
            }
            let tail_idx = *self.back_nodes.last().unwrap() as usize;
            let tail_pos = web
                .node(tail_idx)
                .ok_or_else(|| format!("CreateBackVector: web node {tail_idx} not live"))?
                .pos();
            let dist = vec_magnitude(vec_sub(tail_pos, pos));
            if dist > self.back_dist {
                count += 1;
            }
            if count > 2 {
                break;
            }
        }
        Ok(())
    }

    /// GAME `0x486db0` `C_railway::CreateForwardVector` (`C_railway.cpp:1121-1159`):
    /// extends `forward_nodes` from its tail (or `index` if empty) along open
    /// (`!(flags & WEBF_ONEWAY)`) connections (reverse scan per node) until its
    /// accumulated length exceeds `dist` or `forward_nodes.len() == 100`.
    pub fn create_forward_vector(
        &mut self,
        web: &WebPathView<'_>,
        index: u32,
        dist: f32,
    ) -> Result<(), String> {
        let mut total = 0.0_f32;
        let n = self.forward_nodes.len();
        if n > 0 {
            let first = self.forward_nodes[0] as usize;
            let mut prev = web
                .node(first)
                .ok_or_else(|| format!("CreateForwardVector: web node {first} not live"))?
                .pos();
            for i in 1..n {
                let idx = self.forward_nodes[i] as usize;
                let cur = web
                    .node(idx)
                    .ok_or_else(|| format!("CreateForwardVector: web node {idx} not live"))?
                    .pos();
                total += vec_magnitude(vec_sub(prev, cur));
                prev = cur;
            }
        }
        if total > dist {
            return Ok(());
        }
        let mut cur_idx = if n > 0 {
            self.forward_nodes[n - 1] as usize
        } else {
            index as usize
        };
        while self.forward_nodes.len() < 100 && (total.is_nan() || total <= dist) {
            let node = web
                .node(cur_idx)
                .ok_or_else(|| format!("CreateForwardVector: web node {cur_idx} not live"))?;
            let prev = node.pos();
            let mut advanced = false;
            for i in (0..usize::from(node.connection_count())).rev() {
                if let Some(conn) = node.connection(i) {
                    if conn.flags() & WEBF_ONEWAY == 0 {
                        let next = u32::from(conn.node_index);
                        self.forward_nodes.push(next);
                        cur_idx = next as usize;
                        advanced = true;
                        break;
                    }
                }
            }
            if !advanced {
                break;
            }
            let cur = web
                .node(cur_idx)
                .ok_or_else(|| format!("CreateForwardVector: web node {cur_idx} not live"))?
                .pos();
            total += vec_magnitude(vec_sub(prev, cur));
        }
        Ok(())
    }

    /// GAME `0x4f28c0` (FOLDED) `C_railway::IsStopPoint` (`C_railway.cpp:1171-1174`).
    pub fn is_stop_point(web: &WebPathView<'_>, index: u32) -> Result<bool, String> {
        let node = web
            .node(index as usize)
            .ok_or_else(|| format!("IsStopPoint: web node {index} not live"))?;
        Ok(node.flags() & WEBF_STOP != 0)
    }

    /// GAME `0x487120` `C_railway::IsSemaPoint` (`C_railway.cpp:1179-1200`):
    /// checks whether `index` has `WEBF_SEMAPHORE` and is registered in
    /// `globals.semaphores`; selects `semaphore_axis` (`X` when
    /// `|frame_dir.x| > |frame_dir.z|`, else `Z`) and returns true when the
    /// active phase's color has `SEMAPHORE_RED`.
    pub fn is_sema_point(
        &mut self,
        web: &WebPathView<'_>,
        globals: &RailwayGlobalState,
        index: u32,
        frame_dir: [f32; 3],
        semaphore_phase_x: usize,
        semaphore_phase_z: usize,
    ) -> Result<bool, String> {
        let node = web
            .node(index as usize)
            .ok_or_else(|| format!("IsSemaPoint: web node {index} not live"))?;
        if node.flags() & WEBF_SEMAPHORE != 0 {
            for sema in &globals.semaphores {
                if sema.node_index == index as usize {
                    let axis = if frame_dir[0].abs() > frame_dir[2].abs() {
                        SemaphoreAxis::X
                    } else {
                        SemaphoreAxis::Z
                    };
                    self.semaphore_axis = Some(axis);
                    let phase = match axis {
                        SemaphoreAxis::X => semaphore_phase_x,
                        SemaphoreAxis::Z => semaphore_phase_z,
                    };
                    if let Some(&color) = RAIL_SEMAPHORE_COLORS.get(phase) {
                        if color & SEMAPHORE_RED != 0 {
                            return Ok(true);
                        }
                    }
                }
            }
        }
        Ok(false)
    }

    /// GAME `0x4877a0` `C_railway::FindBackPos` (`C_railway.cpp:1249-1289`):
    /// finds the point `dist` behind `pos` along `back_nodes` starting from
    /// `*index`, updating `*index` when advancing to a later segment.
    pub fn find_back_pos(
        &self,
        web: &WebPathView<'_>,
        pos: [f32; 3],
        dist: f32,
        index: &mut i32,
    ) -> Result<[f32; 3], String> {
        let size = self.back_nodes.len();
        if size == 0 {
            return Err("FindBackPos: back_nodes is empty".into());
        }
        let start = (*index).max(0) as usize;
        let mut i = start;
        let mut d = [0.0_f32; 3];
        while i < size {
            let n_idx = self.back_nodes[i] as usize;
            let n_pos = web
                .node(n_idx)
                .ok_or_else(|| format!("FindBackPos: web node {n_idx} not live"))?
                .pos();
            d = vec_sub(n_pos, pos);
            if vec_magnitude(d) > dist + 0.001_f32 {
                break;
            }
            i += 1;
        }
        if i == size {
            i -= 1;
        }
        if i == start {
            let dir = vec_normalize(d);
            Ok(vec_add(pos, vec_scale(dir, dist)))
        } else {
            let prev_idx = self.back_nodes[i - 1] as usize;
            let cur_idx = self.back_nodes[i] as usize;
            let prev_pos = web
                .node(prev_idx)
                .ok_or_else(|| format!("FindBackPos: web node {prev_idx} not live"))?
                .pos();
            let cur_pos = web
                .node(cur_idx)
                .ok_or_else(|| format!("FindBackPos: web node {cur_idx} not live"))?
                .pos();
            let a = vec_sub(prev_pos, pos);
            let b = vec_sub(cur_pos, pos);
            let c = vec_sub(cur_pos, prev_pos);
            let len_a = vec_magnitude(a);
            let len_b = vec_magnitude(b);
            let delta = len_b - len_a;
            if delta < MRG_ZERO {
                Ok(cur_pos)
            } else {
                let t = (dist - len_a) / delta;
                *index = i as i32;
                Ok(vec_add(prev_pos, vec_scale(c, t)))
            }
        }
    }

    /// GAME `0x487d30` `C_railway::SpringProcess` (`C_railway.cpp:1294-1315`):
    /// advances `wagon_angles[index]` and rocks `front`/`back` sideways along
    /// the frame's local X axis (`±0.03 * k * sin(angle + PI/2)`), writing the
    /// midpoint into `out` and normalized `front - back` into `dir`.
    /// When `drive_speed < MRG_ZERO`, returns immediately without touching
    /// `out` or `dir`.
    pub fn spring_process(
        &mut self,
        time: u32,
        index: usize,
        frame_world_matrix: &SMatrix,
        out: &mut [f32; 3],
        dir: &mut [f32; 3],
        mut front: [f32; 3],
        mut back: [f32; 3],
    ) {
        if self.drive_speed < MRG_ZERO {
            return;
        }
        let mut m = *frame_world_matrix;
        m.elements[12] = 0.0;
        m.elements[13] = 0.0;
        m.elements[14] = 0.0;
        let k = self.drive_speed / self.max_speed;
        let angle = &mut self.wagon_angles[index];
        *angle += (time as f32) / (1000.0_f32 / (12.0_f32 * k));
        if *angle > PI * 2.0_f32 {
            *angle -= PI * 2.0_f32;
        }
        let v = vec_rotate_by_matrix([1.0, 0.0, 0.0], &m);
        let s = (*angle + PI * 0.5_f32).sin();
        let sway = vec_scale(v, s * 0.03_f32 * k);
        front = vec_add(front, sway);
        back = vec_sub(back, sway);
        let diff = vec_sub(front, back);
        *out = vec_add(back, vec_scale(diff, 0.5_f32));
        *dir = vec_normalize(diff);
    }

    /// GAME `0x48f860` `C_railway::Place` (`C_railway.cpp:2964-3040`):
    /// advances the rail vehicle along its web path by `time` milliseconds,
    /// refreshes `forward_nodes` and `back_nodes`, updates `front_pos`,
    /// `back_pos`, `pos`, `dir`, `wagon_pos`, `wagon_dirs`, `pos_deltas`, and
    /// `dir_deltas`.
    ///
    /// `car_matrices` provides the current world matrices for index `0` (main
    /// vehicle frame) and `1..=num_wagons` (each wagon frame).
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &mut self,
        time: i32,
        web: &WebPathView<'_>,
        globals: &RailwayGlobalState,
        car_matrices: &[SMatrix],
        frame_dir: [f32; 3],
        semaphore_phase_x: usize,
        semaphore_phase_z: usize,
    ) -> Result<(), String> {
        self.rlw_flags = 0;
        self.brake_dist = (self.drive_speed * self.drive_speed) / (2.0_f32 * self.acceleration);
        if self.back_nodes.is_empty() {
            return Ok(());
        }
        let head0 = self.back_nodes[0] as usize;
        let mut d = vec_sub(
            web.node(head0)
                .ok_or_else(|| format!("Place: web node {head0} not live"))?
                .pos(),
            self.front_pos,
        );
        if vec_is_null(self.node_dir) {
            self.node_dir = d;
        }
        if vec_angle_to(d, self.node_dir) >= PI * 0.5_f32 || vec_magnitude(d) < 0.1_f32 {
            self.rlw_flags |= RLWF_NODE;
            let cur_node = self.back_nodes[0];
            if Self::is_stop_point(web, cur_node)? {
                self.rlw_flags |= RLWF_STOP_POINT;
            }
            if self.is_sema_point(
                web,
                globals,
                cur_node,
                frame_dir,
                semaphore_phase_x,
                semaphore_phase_z,
            )? {
                self.rlw_flags |= RLWF_SEMA_POINT;
            }
            if !self.forward_nodes.is_empty() {
                let next = self.forward_nodes.remove(0);
                self.back_nodes.insert(0, next);
            } else {
                let node = web
                    .node(cur_node as usize)
                    .ok_or_else(|| format!("Place: web node {cur_node} not live"))?;
                for i in (0..usize::from(node.connection_count())).rev() {
                    if let Some(conn) = node.connection(i) {
                        if conn.flags() & WEBF_ONEWAY == 0 {
                            self.back_nodes.insert(0, u32::from(conn.node_index));
                            break;
                        }
                    }
                }
            }
            while self.back_nodes.len() > 2 {
                let tail_idx = *self.back_nodes.last().unwrap() as usize;
                let tail_pos = web
                    .node(tail_idx)
                    .ok_or_else(|| format!("Place: web node {tail_idx} not live"))?
                    .pos();
                let back = vec_sub(self.front_pos, tail_pos);
                let back_len = vec_magnitude(back);
                if back_len.is_nan() || back_len <= self.back_dist {
                    break;
                }
                self.back_nodes.pop();
            }
            let new_head = self.back_nodes[0] as usize;
            d = vec_sub(
                web.node(new_head)
                    .ok_or_else(|| format!("Place: web node {new_head} not live"))?
                    .pos(),
                self.front_pos,
            );
            self.node_dir = d;
        }
        let head = self.back_nodes[0];
        self.create_forward_vector(web, head, self.brake_dist + 5.0_f32)?;
        self.back_nodes.clear();
        self.back_nodes.push(head);
        let front_snapshot = self.front_pos;
        self.create_back_vector(web, front_snapshot)?;

        let ndir = vec_normalize(d);
        let step = (time as f32) * self.drive_speed * 0.001_f32;
        self.front_pos = vec_add(self.front_pos, vec_scale(ndir, step));
        let mut index = 1i32;
        self.back_pos = self.find_back_pos(web, self.front_pos, self.vehicle_length, &mut index)?;

        let old_pos = self.pos;
        let old_dir = self.dir;
        let mut new_pos = self.pos;
        let mut new_dir = self.dir;
        let mat0 = car_matrices
            .first()
            .copied()
            .unwrap_or_else(SMatrix::identity);
        let front = self.front_pos;
        let back_pos = self.back_pos;
        self.spring_process(
            time as u32,
            0,
            &mat0,
            &mut new_pos,
            &mut new_dir,
            front,
            back_pos,
        );
        self.pos = new_pos;
        self.dir = new_dir;
        if !self.pos_deltas.is_empty() {
            self.pos_deltas[0] = vec_sub(self.pos, old_pos);
        }
        if !self.dir_deltas.is_empty() {
            self.dir_deltas[0] = vec_sub(self.dir, old_dir);
        }

        let mut back = self.back_pos;
        let num_wagons = self.num_wagons.max(0) as usize;
        for i in 0..num_wagons {
            let gap = (self.wagon_length - self.vehicle_length) * 0.5_f32;
            let a = self.find_back_pos(web, back, gap, &mut index)?;
            let b = self.find_back_pos(web, a, self.vehicle_length, &mut index)?;
            let old_wpos = self.wagon_pos[i];
            let old_wdir = self.wagon_dirs[i];
            let mut new_wpos = old_wpos;
            let mut new_wdir = old_wdir;
            let mat = car_matrices
                .get(i + 1)
                .copied()
                .unwrap_or_else(SMatrix::identity);
            self.spring_process(time as u32, i + 1, &mat, &mut new_wpos, &mut new_wdir, a, b);
            self.wagon_pos[i] = new_wpos;
            self.wagon_dirs[i] = new_wdir;
            if i + 1 < self.pos_deltas.len() {
                self.pos_deltas[i + 1] = vec_sub(new_wpos, old_wpos);
            }
            if i + 1 < self.dir_deltas.len() {
                self.dir_deltas[i + 1] = vec_sub(new_wdir, old_wdir);
            }
            back = b;
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Enumerate (`0x492e00`, preserving PC RDUMMY_ENTRY side 0 quirk)
    // -----------------------------------------------------------------------

    /// GAME `0x492e00` `C_railway::Enumerate` (`C_railway.cpp:3508-3682`;
    /// verified against `Game.exe 0x492e00..0x4939ff`):
    ///
    /// Resets `entries`, `seats`, `doors`, `glass`, and `dummy_colls`,
    /// enumerates visual/dummy children of `main_frame` with `cbEnumDummies`
    /// (`0x493a00`), builds `RAIL_COLL` OBB collisions (inserting each into
    /// every `dyn_colls[0..=num_wagons]` via `DynGetIn`), pairs `RDUMMY_ENTRY`
    /// and `RDUMMY_ROW`, collects `RDUMMY_DOOR` leaves (including matching
    /// wagon children after the first `'.'`), and registers `RDUMMY_GLASS`
    /// windows for car 0 and then for each wagon via `cbEnumDummiesVagons`
    /// (`0x494590`).
    ///
    /// **PC Quirk Preserved (`Game.exe 0x49331c..0x4933d3`):** when a paired
    /// `RDUMMY_ENTRY` has `dummies[0].side == 0` (`'S'` first), PC `Game.exe`
    /// populates `entry.outer_pos` / `entry.inner_pos` and then calls
    /// `seats.AddRow(&row)` with the last `rail_seat_row` local variable (zero-
    /// initialized on first use) instead of `entries.AddEntry(&entry)`. Only
    /// `dummies[0].side == 1` (`'E'` first) calls `entries.AddEntry(&entry)`.
    pub fn enumerate(
        &mut self,
        actor: ActorReferenceId,
        main_frame: FrameKey,
        arena: &mut ModelArena,
        collision: &mut GameCollision,
    ) -> Result<(), String> {
        self.entries.destroy();
        self.seats.destroy();
        self.doors.destroy();
        self.doors.init();
        self.glass = RailGlass::default();
        self.dummy_colls.clear();

        let num_wagons = self.num_wagons.max(0) as usize;
        if self.dyn_colls.len() < num_wagons + 1 {
            self.dyn_colls.resize_with(num_wagons + 1, Vec::new);
        }

        // Collect all descendants of `main_frame` in native preorder, then filter
        // to visual/dummy frames (`ENUMF_VISUAL | ENUMF_DUMMY`).
        let mut main_candidates = Vec::new();
        arena
            .graph
            .enum_frames(main_frame, |child| {
                main_candidates.push(child);
                Ok(0)
            })
            .map_err(|error| format!("Enumerate main enum_frames: {error:?}"))?;

        let mut dummies: Vec<RailDummy> = Vec::new();
        for child in main_candidates {
            let kind = arena
                .state(child)
                .map_err(|error| format!("Enumerate state: {error:?}"))?
                .kind;
            if !is_visual_or_dummy(kind) {
                continue;
            }
            let prop = arena
                .frame_property_or_empty(child)
                .map_err(|error| format!("Enumerate GetProperty: {error:?}"))?;
            if let Some(rd) = parse_rail_dummy_property(prop, child) {
                dummies.push(rd);
            }
        }

        // Persistent stack locals matching `C_railway::Enumerate` (`0x492e00`):
        // `row` is reused across loop iterations and read by the PC side-0
        // `RDUMMY_ENTRY` quirk at `0x493354..0x493375`.
        let mut last_row = RailSeatRow::default();
        let mut next_dummy_slot: u32 = 1000;

        while !dummies.is_empty() {
            let first = dummies[0];
            match first.kind {
                RDUMMY_COLL => {
                    let frm = first.frame;
                    let bbox = arena
                        .dummy_bound_box(frm)
                        .map_err(|error| format!("Enumerate RAIL_COLL bbox: {error:?}"))?;
                    let world_scale = arena
                        .graph
                        .frame_world_scale(frm)
                        .map_err(|error| format!("Enumerate RAIL_COLL GetWorldScale: {error:?}"))?;
                    let orig_scale = arena
                        .state(frm)
                        .map_err(|error| format!("Enumerate RAIL_COLL GetScale: {error:?}"))?
                        .scale;
                    let pos = {
                        let st = arena
                            .state(frm)
                            .map_err(|error| format!("Enumerate RAIL_COLL GetPos: {error:?}"))?;
                        [
                            st.local.elements[12],
                            st.local.elements[13],
                            st.local.elements[14],
                        ]
                    };
                    let scaled_bbox = [
                        [
                            bbox[0][0] * world_scale[0],
                            bbox[0][1] * world_scale[1],
                            bbox[0][2] * world_scale[2],
                        ],
                        [
                            bbox[1][0] * world_scale[0],
                            bbox[1][1] * world_scale[1],
                            bbox[1][2] * world_scale[2],
                        ],
                    ];
                    let radius = world_scale[0].max(world_scale[1].max(world_scale[2]));

                    // Temporarily set scale to (1,1,1) to read unscaled local matrix.
                    arena
                        .graph
                        .assign_scale(frm, [1.0, 1.0, 1.0])
                        .map_err(|error| format!("Enumerate RAIL_COLL SetScale(1): {error:?}"))?;
                    let matrix = arena.graph.local_matrix(frm).map_err(|error| {
                        format!("Enumerate RAIL_COLL GetLocalMatrix: {error:?}")
                    })?;
                    arena.graph.assign_scale(frm, orig_scale).map_err(|error| {
                        format!("Enumerate RAIL_COLL restore SetScale: {error:?}")
                    })?;
                    let (inv_matrix, _) = matrix
                        .inverse()
                        .map_err(|error| format!("Enumerate RAIL_COLL matrix.Invert: {error:?}"))?;

                    let dummy_index = self.dummy_colls.len();
                    let key = DynamicCollisionKey::Actor {
                        actor,
                        slot: next_dummy_slot,
                    };
                    next_dummy_slot += 1;
                    let mut coll = DynamicCollisionObject::zeroed(key);
                    coll.kind = DYNCOLL_OBB;
                    coll.frame = Some(arena.lookup_reference(frm));
                    coll.owner = Some(actor);
                    coll.bbox = scaled_bbox;
                    coll.sphere_pos = pos;
                    coll.sphere_radius = radius;
                    coll.flags = 0;
                    coll.matrix = Some(DynamicCollisionMatrix::RailwayDummyMatrix {
                        actor,
                        index: dummy_index,
                    });
                    coll.inv_matrix = Some(DynamicCollisionMatrix::RailwayDummyInvMatrix {
                        actor,
                        index: dummy_index,
                    });

                    for w in 0..=num_wagons {
                        collision
                            .dyn_get_in(&mut coll, &mut self.dyn_colls[w])
                            .map_err(|error| format!("Enumerate DynGetIn: {error:?}"))?;
                    }
                    self.dummy_colls.push(RailDummyCollision {
                        coll,
                        matrix,
                        inv_matrix,
                    });
                    dummies.remove(0);
                }
                RDUMMY_ENTRY => {
                    let pair = (1..dummies.len())
                        .find(|&j| dummies[j].kind == RDUMMY_ENTRY && dummies[j].num == first.num);
                    if let Some(j) = pair {
                        let second = dummies[j];
                        let pos0 = frame_local_pos(arena, first.frame)?;
                        let posj = frame_local_pos(arena, second.frame)?;
                        let mut entry = RailEntry::default();
                        if first.side == 0 {
                            entry.outer_pos = pos0;
                            entry.inner_pos = posj;
                            // Exact PC quirk (Game.exe 0x493354..0x493375):
                            // calls seats.AddRow(&row) instead of entries.AddEntry(&entry)!
                            self.seats.add_row(last_row.clone());
                        }
                        if first.side == 1 {
                            entry.inner_pos = pos0;
                            entry.outer_pos = posj;
                            self.entries.add_entry(entry);
                        }
                        dummies.remove(j);
                        dummies.remove(0);
                    } else {
                        dummies.remove(0);
                    }
                }
                RDUMMY_ROW => {
                    let pair = (1..dummies.len())
                        .find(|&j| dummies[j].kind == RDUMMY_ROW && dummies[j].num == first.num);
                    if let Some(j) = pair {
                        let second = dummies[j];
                        let pos0 = frame_local_pos(arena, first.frame)?;
                        let posj = frame_local_pos(arena, second.frame)?;
                        last_row = RailSeatRow::default();
                        if first.side == 0 {
                            last_row.start = pos0;
                            last_row.end = posj;
                            self.seats.add_row(last_row.clone());
                        }
                        if first.side == 1 {
                            last_row.end = pos0;
                            last_row.start = posj;
                            self.seats.add_row(last_row.clone());
                        }
                        dummies.remove(j);
                        dummies.remove(0);
                    } else {
                        dummies.remove(0);
                    }
                }
                RDUMMY_DOOR => {
                    if first.side == 0 || first.side == 1 {
                        let is_right = first.side == 0;
                        self.doors.add_frame(first.frame, is_right);
                        let raw_name = arena
                            .frame_name_or_empty(first.frame)
                            .map_err(|error| format!("Enumerate door GetName: {error:?}"))?
                            .to_vec();
                        let trimmed = trim_c_str(&raw_name);
                        let suffix = match trimmed.iter().position(|&b| b == b'.') {
                            Some(dot) => &trimmed[dot + 1..],
                            None => trimmed,
                        };
                        for w in 0..num_wagons {
                            if let Some(wagon_root) = self.wagon_frames.get(w).copied().flatten() {
                                if let Some(leaf) = find_child_frame(
                                    arena,
                                    wagon_root,
                                    Some(suffix),
                                    ENUMF_ALL,
                                    FIND_CHILD_VISITS,
                                )
                                .map_err(|error| {
                                    format!("Enumerate wagon door FindChildFrame: {error:?}")
                                })? {
                                    self.doors.add_frame(leaf, is_right);
                                }
                            }
                        }
                    }
                    dummies.remove(0);
                }
                RDUMMY_GLASS => {
                    self.glass.add_window(RailWindow {
                        state: RWINDOW_WHOLE,
                        frame: Some(first.frame),
                        wagon_num: 0,
                        cracked_mesh: None,
                        own_mesh: None,
                    });
                    dummies.remove(0);
                }
                _ => {
                    dummies.remove(0);
                }
            }
        }

        // Wagon glass enumeration (`cbEnumDummiesVagons`, `Game.exe 0x494590`).
        for w in 0..num_wagons {
            let Some(wagon_root) = self.wagon_frames.get(w).copied().flatten() else {
                continue;
            };
            let mut wagon_candidates = Vec::new();
            arena
                .graph
                .enum_frames(wagon_root, |child| {
                    wagon_candidates.push(child);
                    Ok(0)
                })
                .map_err(|error| format!("Enumerate wagon {w} enum_frames: {error:?}"))?;
            for child in wagon_candidates {
                let kind = arena
                    .state(child)
                    .map_err(|error| format!("Enumerate wagon {w} state: {error:?}"))?
                    .kind;
                if !is_visual_or_dummy(kind) {
                    continue;
                }
                let prop = arena
                    .frame_property_or_empty(child)
                    .map_err(|error| format!("Enumerate wagon {w} GetProperty: {error:?}"))?;
                if let Some(rd) = parse_rail_wagon_dummy_property(prop, child) {
                    if rd.kind == RDUMMY_GLASS {
                        self.glass.add_window(RailWindow {
                            state: RWINDOW_WHOLE,
                            frame: Some(rd.frame),
                            wagon_num: (w + 1) as i32,
                            cracked_mesh: None,
                            own_mesh: None,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

fn frame_local_pos(arena: &ModelArena, frame: FrameKey) -> Result<[f32; 3], String> {
    let st = arena
        .state(frame)
        .map_err(|error| format!("frame_local_pos: {error:?}"))?;
    Ok([
        st.local.elements[12],
        st.local.elements[13],
        st.local.elements[14],
    ])
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission_components::{
        MissionAllocation, MissionAllocator, MissionComponent, MissionComponentKind,
        MissionMemoryDomain, MissionMemoryDomainId, WebArrayKind, WebPathAllocator, WebPathChunk,
    };
    use crate::mission_session_navigation::WEBF_RAIL;

    struct TestNavAlloc {
        domain: MissionMemoryDomainId,
        next: u32,
    }
    impl TestNavAlloc {
        fn new() -> Self {
            Self {
                domain: MissionMemoryDomainId::fresh(),
                next: 0x30000,
            }
        }
        fn alloc(&mut self, len: usize) -> MissionAllocation {
            let id = self.next;
            self.next += (len as u32 + 16).max(32);
            MissionAllocation {
                domain: self.domain,
                identity: id,
                bytes: vec![0u8; len],
            }
        }
    }
    impl MissionMemoryDomain for TestNavAlloc {
        fn mission_memory_domain(&self) -> MissionMemoryDomainId {
            self.domain
        }
    }
    impl MissionAllocator for TestNavAlloc {
        type Error = ();
        fn allocate(
            &mut self,
            kind: MissionComponentKind,
        ) -> Result<Option<MissionAllocation>, ()> {
            Ok(Some(self.alloc(kind.allocation_size())))
        }
        fn free(&mut self, _identity: u32) -> Result<(), ()> {
            Ok(())
        }
        fn open_effects_table(&mut self) -> Result<bool, ()> {
            Ok(false)
        }
    }
    impl WebPathAllocator for TestNavAlloc {
        fn allocate_web_array(
            &mut self,
            _kind: WebArrayKind,
            _elements: u32,
            byte_length: u32,
        ) -> Result<Option<MissionAllocation>, ()> {
            Ok(Some(self.alloc(byte_length as usize)))
        }
    }
    struct SliceChunk<'a> {
        bytes: &'a [u8],
        pos: usize,
    }
    impl<'a> WebPathChunk for SliceChunk<'a> {
        type Error = ();
        type Bound = i32;
        fn is_open(&self) -> bool {
            true
        }
        fn is_writing(&self) -> bool {
            false
        }
        fn active_bound(&self) -> Option<i32> {
            Some(self.bytes.len() as i32)
        }
        fn seek_current(&mut self) -> Result<i32, ()> {
            Ok(self.pos as i32)
        }
        fn read_bound(&self, bound: i32) -> Result<i32, ()> {
            Ok(bound)
        }
        fn read_data(&mut self, dst: &mut [u8]) -> Result<usize, ()> {
            let n = (self.bytes.len() - self.pos).min(dst.len());
            dst[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    /// Build a circular rail loop of `n` nodes spaced along +Z (and looping back),
    /// each with an open forward connection `(i + 1) % n` and a `WEBF_ONEWAY`
    /// backward connection `(i + n - 1) % n`.
    fn build_rail_web(nodes: &[([f32; 3], u16)]) -> MissionComponent {
        let n = nodes.len();
        let mut payload = 0x01ab_cedfu32.to_le_bytes().to_vec();
        payload.extend_from_slice(&(n as u32).to_le_bytes());
        for (idx, &(pos, flags)) in nodes.iter().enumerate() {
            let mut b = [0u8; 30];
            b[0..4].copy_from_slice(&pos[0].to_le_bytes());
            b[4..8].copy_from_slice(&pos[1].to_le_bytes());
            b[8..12].copy_from_slice(&pos[2].to_le_bytes());
            b[12..14].copy_from_slice(&flags.to_le_bytes());
            b[14..16].copy_from_slice(&(idx as u16).to_le_bytes());
            b[29] = 2; // 2 connections: forward (open) + backward (WEBF_ONEWAY)
            payload.extend_from_slice(&b);
        }
        for idx in 0..n {
            let next = ((idx + 1) % n) as u16;
            let prev = ((idx + n - 1) % n) as u16;
            let mut c_fwd = [0u8; 8];
            c_fwd[0..2].copy_from_slice(&next.to_le_bytes());
            c_fwd[2..4].copy_from_slice(&WEBF_RAIL.to_le_bytes());
            payload.extend_from_slice(&c_fwd);
            let mut c_back = [0u8; 8];
            c_back[0..2].copy_from_slice(&prev.to_le_bytes());
            c_back[2..4].copy_from_slice(&(WEBF_RAIL | WEBF_ONEWAY).to_le_bytes());
            payload.extend_from_slice(&c_back);
        }
        let mut alloc = TestNavAlloc::new();
        let comp_alloc = alloc
            .allocate(MissionComponentKind::WebPath)
            .unwrap()
            .unwrap();
        let mut comp =
            MissionComponent::construct(MissionComponentKind::WebPath, comp_alloc).unwrap();
        let mut chunk = SliceChunk {
            bytes: &payload,
            pos: 0,
        };
        comp.load_web_nodes(&mut alloc, &mut chunk).unwrap();
        comp
    }

    #[test]
    fn rail_seats_init_duplicate_reserve_full_empty_and_counter_spread() {
        let mut seats = RailSeats::default();
        // Row on right side (+X) running from z=0 to z=3 (3 seats), facing -X (toward origin).
        seats.add_row(RailSeatRow {
            start: [1.0, 0.0, 0.0],
            end: [1.0, 0.0, 3.0],
            ..Default::default()
        });
        // Row on left side (-X) running from z=-3 to z=-1 (2 seats), facing +X (toward origin).
        seats.add_row(RailSeatRow {
            start: [-1.0, 0.0, -3.0],
            end: [-1.0, 0.0, -1.0],
            ..Default::default()
        });
        seats.init(1); // car 0 + wagon 1 => 4 rows, 10 seats total (5 per car)
        assert_eq!(seats.rows.len(), 4);
        assert_eq!(seats.num_free_seats(-1), 10);
        assert_eq!(seats.num_free_seats(0), 5);
        assert_eq!(seats.num_free_seats(1), 5);
        // Facing directions point toward origin.
        assert!((seats.get_seat_dir(0)[0] - (-1.0)).abs() < 1e-5);
        assert!((seats.get_seat_dir(3)[0] - 1.0).abs() < 1e-5);
        // Seat positions advance 1 unit along the row from start.
        assert_eq!(seats.get_seat_pos(0), [1.0, 0.0, 0.0]);
        assert_eq!(seats.get_seat_pos(2), [1.0, 0.0, 2.0]);

        let mut counter = 0u32;
        // Filter by z > 0.0 side picks from the +Z row in wagon 0.
        let s0 = seats.find_free_seat(&mut counter, 0, Some([0.0, 0.0, 1.0]), 0.0);
        assert_eq!(s0, 1); // z=0 is not > 0.0; seat 1 at z=1.0 is first match!
        assert_eq!(counter, 1);
        assert!(seats.reserve_seat(s0, SeatOccupant::Passenger(0)));
        assert!(!seats.reserve_seat(s0, SeatOccupant::Passenger(1)));
        assert!(seats.full_seat(s0, SeatOccupant::Passenger(0)));
        assert_eq!(seats.num_free_seats(0), 4);
        assert!(seats.empty_seat(s0, SeatOccupant::Passenger(0)));
        assert_eq!(seats.num_free_seats(0), 5);

        seats.destroy();
        assert!(seats.rows.is_empty());
    }

    #[test]
    fn rail_human_ctor_set_anim_done_and_is_woman() {
        let mut human = RailHuman::new();
        assert_eq!(human.old_state, RH_DEAD);
        assert_eq!(human.fear.period, 0);
        assert!(human.collision_data.is_none());

        assert!(is_woman_property(b"B001"));
        assert!(is_woman_property(b"babc\0ignored"));
        assert!(!is_woman_property(b"A001"));
        assert!(!is_woman_property(b"B01")); // strlen <= 3

        assert!(should_skip_passenger_model_property(b"AAB0"));
        assert!(should_skip_passenger_model_property(b"aaD0"));
        assert!(should_skip_passenger_model_property(b"aaE0"));
        assert!(!should_skip_passenger_model_property(b"AAA0"));

        struct MockAnim {
            started: Vec<&'static str>,
            ticks: Vec<u32>,
            end_next: bool,
        }
        impl RailHumanAnimBackend for MockAnim {
            type Error = ();
            fn set_anim(&mut self, _m: &mut AnimationMachine, def: &RailAnimDef) -> Result<(), ()> {
                self.started.push(def.file);
                Ok(())
            }
            fn tick_anim(&mut self, _m: &mut AnimationMachine, time: u32) -> Result<u32, ()> {
                self.ticks.push(time);
                Ok(if self.end_next { ANIMTICK_END } else { 0 })
            }
            fn tick_and_update_frame(&mut self, _f: FrameKey, _t: u32) -> Result<(), ()> {
                Ok(())
            }
        }
        human.anim_container = Some(crate::animation_blending::init_model_machine(None));
        human.new_animation_number = RANIM_SALINA_NASTUP;
        human.anim_running = true;
        let mut mock = MockAnim {
            started: Vec::new(),
            ticks: Vec::new(),
            end_next: true,
        };
        human.set_anim(16, &mut mock).unwrap();
        assert_eq!(mock.started, vec!["salina nastup.i3d"]);
        assert_eq!(human.animation_number, RANIM_SALINA_NASTUP);
        assert!(!human.anim_running);

        let mut coll_owner = GameCollision::default();
        human.done(&mut coll_owner).unwrap();
        assert!(human.anim_container.is_none());
    }

    #[test]
    fn rail_entries_gen_entries_preserves_trolley_vs_wagon_train_actions() {
        let mut rlw = RailwayRuntimeState::new();
        rlw.metro = false;
        rlw.num_wagons = 1;
        rlw.entries.add_entry(RailEntry {
            inner_pos: [0.5, 0.2, 1.0],
            outer_pos: [1.5, 0.0, 1.0],
        });
        let actor = ActorReferenceId::from_existing(7);
        let main_ref = FrameReferenceId::from_existing(100);
        let wagon_ref = FrameReferenceId::from_existing(101);
        rlw.gen_entries(actor, main_ref, &[wagon_ref]);
        assert_eq!(rlw.outer_entries.len(), 2);
        assert_eq!(rlw.inner_entries.len(), 2);
        // Car 0 (non-metro) gets TROLLEY actions; y shifted by +1.0; radius_sq 0.8.
        assert_eq!(rlw.outer_entries[0].pos, [1.5, 1.0, 1.0]);
        assert_eq!(rlw.outer_entries[0].radius_sq, 0.8);
        assert_eq!(
            rlw.outer_entries[0].item.ammo_loaded,
            USING_ACTION_BOARD_TROLLEY
        );
        assert_eq!(
            rlw.inner_entries[0].item.ammo_loaded,
            USING_ACTION_EXIT_TROLLEY
        );
        // Wagon 1 ALWAYS gets TRAIN actions even when metro == false!
        assert_eq!(
            rlw.outer_entries[1].item.ammo_loaded,
            USING_ACTION_BOARD_TRAIN
        );
        assert_eq!(
            rlw.inner_entries[1].item.ammo_loaded,
            USING_ACTION_EXIT_TRAIN
        );

        let mut using_objects = UsingObjects::default();
        rlw.add_outer_entries(actor, &mut using_objects);
        assert_eq!(using_objects.objects().len(), 2);
        rlw.remove_outer_entries(actor, &mut using_objects).unwrap();
        assert!(using_objects.objects().is_empty());

        rlw.destroy_entries();
        assert!(rlw.outer_entries.is_empty());
        rlw.entries.destroy();
        assert!(rlw.entries.entries.is_empty());
    }

    #[test]
    fn rail_doors_and_glass_lifecycle() {
        let mut doors = RailDoors::default();
        doors.add_frame(FrameKey(1), true);
        doors.add_frame(FrameKey(2), false);
        assert_eq!(doors.leaves_right, vec![FrameKey(1)]);
        assert_eq!(doors.leaves_left, vec![FrameKey(2)]);
        doors.open();
        assert_eq!(doors.state, RDOORS_OPENING);
        doors.tick(2000);
        assert_eq!(doors.state, RDOORS_OPEN);
        assert!((doors.angle - PI * 0.5).abs() < 1e-5);
        doors.close();
        doors.tick(2000);
        assert_eq!(doors.state, RDOORS_CLOSED);
        assert_eq!(doors.angle, 0.0);
        doors.destroy();
        assert!(doors.leaves_right.is_empty());

        struct MockGlass {
            restored: usize,
            released_mats: Vec<RailMaterialId>,
            turned_on: Vec<FrameKey>,
        }
        impl RailGlassBackend for MockGlass {
            type Error = ();
            fn first_window_material(
                &mut self,
                _f: FrameKey,
            ) -> Result<Option<RailMaterialId>, ()> {
                Ok(Some(RailMaterialId(10)))
            }
            fn create_cracked_glass_material(
                &mut self,
                _orig: RailMaterialId,
            ) -> Result<Option<RailMaterialId>, ()> {
                Ok(Some(RailMaterialId(20)))
            }
            fn release_material(&mut self, mat: RailMaterialId) -> Result<(), ()> {
                self.released_mats.push(mat);
                Ok(())
            }
            fn restore_window_mesh(
                &mut self,
                _f: FrameKey,
                _own: Option<RailMeshId>,
                _cracked: RailMeshId,
                _orig: Option<RailMaterialId>,
            ) -> Result<(), ()> {
                self.restored += 1;
                Ok(())
            }
            fn set_frame_on(&mut self, frame: FrameKey, on: bool) -> Result<(), ()> {
                if on {
                    self.turned_on.push(frame);
                }
                Ok(())
            }
        }
        let mut glass = RailGlass::default();
        glass.add_window(RailWindow {
            state: RWINDOW_CRACKED,
            frame: Some(FrameKey(50)),
            wagon_num: 0,
            cracked_mesh: Some(RailMeshId(7)),
            own_mesh: Some(RailMeshId(3)),
        });
        let mut mock = MockGlass {
            restored: 0,
            released_mats: Vec::new(),
            turned_on: Vec::new(),
        };
        glass.game_init(&mut mock).unwrap();
        assert_eq!(glass.orig_material, Some(RailMaterialId(10)));
        assert_eq!(glass.glass_material, Some(RailMaterialId(20)));
        glass.game_done(&mut mock).unwrap();
        assert_eq!(mock.restored, 1);
        assert_eq!(mock.released_mats, vec![RailMaterialId(20)]);
        assert_eq!(mock.turned_on, vec![FrameKey(50)]);
        assert!(glass.windows.is_empty());
    }

    #[test]
    fn dummy_property_parser_and_enumerate_preserve_pc_side_zero_entry_quirk() {
        let f = FrameKey(1);
        assert_eq!(
            parse_rail_dummy_property(b"RAIL_COLL", f),
            Some(RailDummy {
                kind: RDUMMY_COLL,
                num: 0,
                side: 0,
                frame: f
            })
        );
        assert_eq!(
            parse_rail_dummy_property(b"[DEFORM GLASS]", f),
            Some(RailDummy {
                kind: RDUMMY_GLASS,
                num: 0,
                side: 0,
                frame: f
            })
        );
        assert_eq!(
            parse_rail_dummy_property(b"RAIL_ENTRY2_S", f),
            Some(RailDummy {
                kind: RDUMMY_ENTRY,
                num: 2,
                side: 0,
                frame: f
            })
        );
        assert_eq!(
            parse_rail_dummy_property(b"RAIL_ENTRY2_E", f),
            Some(RailDummy {
                kind: RDUMMY_ENTRY,
                num: 2,
                side: 1,
                frame: f
            })
        );
        assert_eq!(
            parse_rail_dummy_property(b"RAIL_ROW1_S", f),
            Some(RailDummy {
                kind: RDUMMY_ROW,
                num: 1,
                side: 0,
                frame: f
            })
        );
        assert_eq!(
            parse_rail_dummy_property(b"RAIL_DOOR0_R", f),
            Some(RailDummy {
                kind: RDUMMY_DOOR,
                num: 0,
                side: 0,
                frame: f
            })
        );
        assert_eq!(
            parse_rail_dummy_property(b"RAIL_DOOR0_L", f),
            Some(RailDummy {
                kind: RDUMMY_DOOR,
                num: 0,
                side: 1,
                frame: f
            })
        );
        assert_eq!(parse_rail_wagon_dummy_property(b"RAIL_COLL", f), None);
        assert_eq!(
            parse_rail_wagon_dummy_property(b"[DEFORM GLASS]", f),
            Some(RailDummy {
                kind: RDUMMY_GLASS,
                num: 0,
                side: 0,
                frame: f
            })
        );

        // Build a model arena with:
        // - RAIL_ROW0_S / RAIL_ROW0_E (1 real row)
        // - RAIL_ENTRY0_S followed by RAIL_ENTRY0_E (side 0 first -> PC quirk adds duplicate row, NOT an entry!)
        // - RAIL_ENTRY1_E followed by RAIL_ENTRY1_S (side 1 first -> adds a real entry!)
        let mut arena = ModelArena::default();
        let root = arena.create_dummy_frame().unwrap();
        let make_child = |arena: &mut ModelArena, pos: [f32; 3], prop: &[u8]| {
            let k = arena.create_dummy_frame().unwrap();
            arena.graph.link_to(k, Some(root)).unwrap();
            arena.graph.assign_position(k, pos).unwrap();
            arena.set_frame_property(k, Some(prop)).unwrap();
            k
        };
        // `link_to` prepends to the child list (LIFO), so create in reverse
        // order so `enum_frames` visits r0s -> r0e -> e0s -> e0e -> e1e -> e1s.
        let _e1s = make_child(&mut arena, [2.0, 0.0, 3.0], b"RAIL_ENTRY1_S");
        let _e1e = make_child(&mut arena, [0.5, 0.0, 3.0], b"RAIL_ENTRY1_E");
        let _e0e = make_child(&mut arena, [0.5, 0.0, 1.0], b"RAIL_ENTRY0_E");
        let _e0s = make_child(&mut arena, [2.0, 0.0, 1.0], b"RAIL_ENTRY0_S");
        let _r0e = make_child(&mut arena, [1.0, 0.0, 2.0], b"RAIL_ROW0_E");
        let _r0s = make_child(&mut arena, [1.0, 0.0, 0.0], b"RAIL_ROW0_S");

        let mut rlw = RailwayRuntimeState::new();
        rlw.num_wagons = 0;
        let mut coll = GameCollision::default();
        let actor = ActorReferenceId::from_existing(9);
        rlw.enumerate(actor, root, &mut arena, &mut coll).unwrap();

        // PC quirk: RAIL_ENTRY0 (side 0 first) called seats.AddRow(&last_row),
        // giving 2 seat rows (both equal to row 0) and only 1 entry (from RAIL_ENTRY1)!
        assert_eq!(rlw.seats.rows.len(), 2);
        assert_eq!(rlw.seats.rows[1].start, [1.0, 0.0, 0.0]);
        assert_eq!(rlw.seats.rows[1].end, [1.0, 0.0, 2.0]);
        assert_eq!(rlw.entries.entries.len(), 1);
        assert_eq!(rlw.entries.entries[0].inner_pos, [0.5, 0.0, 3.0]);
        assert_eq!(rlw.entries.entries[0].outer_pos, [2.0, 0.0, 3.0]);
    }

    #[test]
    fn path_vectors_stop_sema_find_back_pos_spring_and_place() {
        let comp = build_rail_web(&[
            ([0.0, 0.0, 0.0], WEBF_RAIL),
            ([0.0, 0.0, 10.0], WEBF_RAIL),
            ([0.0, 0.0, 20.0], WEBF_RAIL | WEBF_STOP),
            ([0.0, 0.0, 30.0], WEBF_RAIL | WEBF_SEMAPHORE),
            ([0.0, 0.0, 40.0], WEBF_RAIL),
            ([0.0, 0.0, 50.0], WEBF_RAIL),
        ]);
        let web = comp.web_path().unwrap();
        let mut globals = RailwayGlobalState::new();
        globals.semaphores.push(RailSemaphore {
            crossing_index: 0,
            node_index: 3,
        });

        let mut rlw = RailwayRuntimeState::new();
        rlw.num_wagons = 1;
        rlw.vehicle_length = 8.0;
        rlw.wagon_length = 12.0;
        rlw.back_dist = 20.0;
        rlw.drive_speed = 10.0;
        rlw.max_speed = 12.5;
        rlw.acceleration = 3.0;
        rlw.wagon_angles = vec![0.0, 0.0];
        rlw.wagon_pos = vec![[0.0; 3]];
        rlw.wagon_dirs = vec![[0.0, 0.0, 1.0]];
        rlw.pos_deltas = vec![[0.0; 3]; 2];
        rlw.dir_deltas = vec![[0.0; 3]; 2];
        rlw.front_pos = [0.0, 0.0, 20.0];
        rlw.back_nodes.push(2);

        // IsStopPoint & IsSemaPoint
        assert!(RailwayRuntimeState::is_stop_point(&web, 2).unwrap());
        assert!(!RailwayRuntimeState::is_stop_point(&web, 1).unwrap());
        // Phase 0 is SEMAPHORE_RED, phase 5 is SEMAPHORE_GREEN.
        assert!(rlw
            .is_sema_point(&web, &globals, 3, [0.0, 0.0, 1.0], 5, 0)
            .unwrap());
        assert_eq!(rlw.semaphore_axis, Some(SemaphoreAxis::Z));
        assert!(!rlw
            .is_sema_point(&web, &globals, 3, [0.0, 0.0, 1.0], 0, 5)
            .unwrap());

        // SetRLWState triggers engine sound on RLW_DRIVE.
        let engine_key = SoundKey::for_test(
            FrameKey(77),
            crate::script_scheduler::FrameReferenceId::from_existing(77),
        );
        rlw.sounds[RAILSND_ENGINE] = Some(engine_key);
        let mut engine_started = None;
        rlw.set_rlw_state(RLW_STOPPED, |k| engine_started = Some(k));
        assert_eq!(rlw.rlw_state, RLW_STOPPED);
        assert_eq!(engine_started, None);
        rlw.set_rlw_state(RLW_DRIVE, |k| engine_started = Some(k));
        assert_eq!(rlw.rlw_state, RLW_DRIVE);
        assert_eq!(engine_started, Some(engine_key));

        // Place at node 2 (a stop point): detects arrival (d == 0 < 0.1), sets RLWF_NODE | RLWF_STOP_POINT,
        // advances target node to 3, steps front_pos forward by 10.0 * 0.1 = 1.0m, places car 0 and wagon 1.
        let mats = [SMatrix::identity(), SMatrix::identity()];
        rlw.place(100, &web, &globals, &mats, [0.0, 0.0, 1.0], 5, 5)
            .unwrap();
        assert_eq!(rlw.rlw_flags, RLWF_NODE | RLWF_STOP_POINT);
        assert_eq!(rlw.back_nodes[0], 3);
        assert!((rlw.front_pos[2] - 21.0).abs() < 1e-4);
        assert!((rlw.back_pos[2] - 13.0).abs() < 1e-4);
        assert!((rlw.pos[2] - 17.0).abs() < 1e-4);
        // Wagon 1: gap = (12-8)*0.5 = 2m behind back_pos (z=11) to 8m behind that (z=3) -> midpoint z=7.
        assert!((rlw.wagon_pos[0][2] - 7.0).abs() < 1e-4);
    }
}
