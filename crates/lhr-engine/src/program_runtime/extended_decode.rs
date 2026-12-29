//! Extended parameter payloads and compile-time decoders for `program_runtime`.
#![forbid(unsafe_code)]

use super::{
    ascii_float_prefix, ascii_integer_prefix, c_length, extrude_params, extrude_string,
    flow_parameters, presentation, ExtrudedParams, FlowOperand, ProgramVtable, RuntimeError,
};

/// Decoded parameter payloads for base opcodes whose original `DecodeParams`
/// arms have exact typed layouts (mafia-re `fe7e746`
/// `game/mission/C_program.cpp`):
/// - `MODEL_PLAYANIM` (124) / `STREAM_CREATE` (181): `S_name_params { int reg; char name[64]; }` (:1081-1097)
/// - `SOUNDFADE` (36) / `STREAM_FADEVOL` (187): `S_fade_params { int value1, value2; float value3, value4; }` (:1372-1383)
/// - `COMPAREOWNERWITHEX` (101): `S_compareowner_params { int value1, value2; char name1[16], name2[16]; }` (:1581-1592)
/// - `POLICEMANAGER_ON` (135): `int[2]` with 0..=2 args defaulting to `(TEXT_ARRESTED=980000, 0)` (:788-803)
/// - `EXPLOSION` (49) / `POLICEMANAGER_SETSPEED` (138): `float[2]`
///   (mafia-re 2a0d9f5 game/mission/C_program.cpp:1384-1393)
/// - `GET_PM_STATE` (175): `int[3]` with third word `1 << clamp(atoi(p[2]), 0, 12)` (:934-950)
/// - `COMPAREACTORS` (308) / `COMPAREFRAMES` (310): `int[3]` (:1311-1321)
/// - `CAMERA_SETFOV` (358), `FREERIDE_SCORESET` (365), `FREERIDE_SCOREADD` (367)
///   and `POLICE_SPEED_FACTOR` (377) share `S_operand` with `SETMISSIONNUMBER` (85).
#[derive(Clone, Debug, PartialEq)]
pub enum ExtendedParameter {
    VectorSet {
        start: i32,
        value: [f32; 3],
    },
    CollisionLine {
        result: i32,
        origin: i32,
        delta: i32,
        point: i32,
        normal: i32,
    },
    PlaySound {
        name: Box<[u8]>,
        frame_reg: i32,
        range: f32,
        volume: f32,
        result_reg: i32,
        fade: f32,
    },
    PlaySoundStop {
        number_reg: i32,
        fade: f32,
    },
    SoundSetVolume {
        frame_reg: i32,
        // FLT[-1] selects the literal slot without initializing it.
        volume: Option<FlowOperand>,
    },
    SetAiPriority(f32),
    EnemyChangeAnim {
        primary: Box<[u8]>,
        secondary: Box<[u8]>,
    },
    HumanChangeAnim {
        actor_reg: i32,
        primary: Box<[u8]>,
        secondary: Box<[u8]>,
    },
    PersonPlayAnim {
        actor_reg: i32,
        name: Box<[u8]>,
        result_reg: i32,
        simple: bool,
        load_track: bool,
    },
    CarPermissionLetter(u8),
    DoorSetOpenPose {
        actor_reg: i32,
        percent: f32,
    },
    CarSetSpeed {
        actor_reg: i32,
        speed_kmh: f32,
    },
    CreatePhysicalObject {
        frame_reg: i32,
        impulse: i32,
        vertical_speed: f32,
        weight: f32,
    },
    CarSetActLevel {
        actor_reg: i32,
        level: FlowOperand,
    },
    StreamCreate {
        register: i32,
        name: [u8; 64],
        name_len: u8,
    },
    ModelPlayAnim {
        register: i32,
        name: [u8; 64],
        name_len: u8,
    },
    HumanChangeModel {
        register: i32,
        name: [u8; 64],
        name_len: u8,
    },
    Fade {
        value1: i32,
        value2: i32,
        value3: f32,
        value4: f32,
    },
    CompareOwner {
        value1: i32,
        value2: i32,
        name1: Box<[u8]>,
        name2: Box<[u8]>,
    },
    PoliceManagerOn {
        arrest_text: i32,
        unknown2: i32,
    },
    FloatPair(f32, f32),
    GetPmState {
        actor_reg: i32,
        float_reg: i32,
        mask: u32,
    },
    TripleInt(i32, i32, i32),
    Operand(FlowOperand),
    DebugText {
        text: [u8; 64],
        len: u8,
    },
    WeatherSetParam {
        param: i32,
        is_float: bool,
        value_reg: i32,
        int_value: i32,
        float_value: f32,
    },
    /// `CMD_CAMERA_SETSWING` (`53`, `C_program.cpp:1452-1462`):
    /// `S_float_int_params { value1 = on, value = swing, value2 = frame_reg }`.
    CameraSetSwing {
        on: i32,
        swing: f32,
        frame_reg: i32,
    },
    /// `CMD_AIRPLANE_START` (`54`) and `CMD_CAR_SETDOOROPEN` (`141`)
    /// (`C_program.cpp:1463-1472`):
    /// `S_float_int_params { value1, value2, value }`.
    IntIntFloat {
        value1: i32,
        value2: i32,
        value: f32,
    },
    /// `CMD_SETNPCKILLEVENT` (`342`, `C_program.cpp:1214-1231`):
    /// `S_event_params { value1 = actor_reg, value2 = event_id, name }`
    /// with raw third token `<= 31` bytes and quoted string extraction.
    SetNpcKillEvent {
        actor_reg: i32,
        event_id: i32,
        name: [u8; 32],
        name_len: u8,
    },
    /// `CMD_VECT_MUL_SCL` (`263`, `C_program.cpp:1695-1709`):
    /// `S_reg_operand_params { reg = start, value_reg/value = scalar }`.
    VectorMulScalar {
        start: i32,
        scalar: FlowOperand,
    },
    /// `CMD_HUMAN_THROWGRENADE` (`345`, `C_program.cpp:1723-1735`):
    /// `S_grenade_params { reg = actor_reg, value1 = angle_deg, value2 = speed }`.
    HumanThrowGrenade {
        actor_reg: i32,
        angle_deg: f32,
        speed: f32,
    },
}

pub(super) fn supports_extended_opcode(opcode: u32) -> bool {
    matches!(
        opcode,
        5 | 21
            | 22
            | 36
            | 49
            | 53
            | 54
            | 56
            | 72
            | 76
            | 77
            | 85
            | 96
            | 101
            | 111
            | 124
            | 128
            | 135
            | 138
            | 141
            | 144
            | 148
            | 171
            | 175
            | 181
            | 187
            | 199
            | 205
            | 208
            | 218
            | 236
            | 261
            | 263
            | 295
            | 308
            | 310
            | 326
            | 342
            | 345
            | 358
            | 363
            | 365
            | 367
            | 377
            | 380
    )
}

/// One writable argument list. Conversion reads only the counted token, and
/// quoted strings and register operands retain their in-place terminator writes.
pub(super) struct ExtendedTokens<'a> {
    source: &'a mut [u8],
    params: ExtrudedParams,
}

impl ExtendedTokens<'_> {
    pub(super) fn offset(&self, index: usize) -> usize {
        self.params.offsets[index].expect("counted parameter")
    }

    pub(super) fn token(&self, index: usize) -> Result<&[u8], RuntimeError> {
        let token = &self.source[self.offset(index)..];
        let len = c_length(token).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
        Ok(&token[..len])
    }

    pub(super) fn integer(&self, index: usize) -> Result<i32, RuntimeError> {
        ascii_integer_prefix(self.token(index)?)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }

    pub(super) fn float(&self, index: usize) -> Result<f32, RuntimeError> {
        ascii_float_prefix(self.token(index)?)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }

    pub(super) fn operand(&mut self, index: usize) -> Result<Option<FlowOperand>, RuntimeError> {
        let start = self.offset(index);
        flow_parameters::decode_flow_operand(&mut self.source[start..])
            .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))
    }

    pub(super) fn quoted_name(
        &mut self,
        opcode: u32,
        index: usize,
    ) -> Result<Option<&[u8]>, RuntimeError> {
        let start = self.offset(index);
        let token = &mut self.source[start..];
        let Some(range) =
            extrude_string(token).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
        else {
            return Ok(None);
        };
        // mafia-re 2a0d9f5 game/mission/C_program.h:515-529,541-549,602-613.
        // The fixed 64-byte fields must also hold the terminating NUL.
        if range.len() >= 64 {
            return Err(RuntimeError::Parameter(format!(
                "opcode {opcode} name length {} exceeds 63 bytes",
                range.len()
            )));
        }
        Ok(Some(&token[range]))
    }
}

pub(super) fn decode_extended_parameter(
    opcode: u32,
    source: &mut [u8],
) -> Result<Option<ExtendedParameter>, RuntimeError> {
    if matches!(opcode, 5 | 56 | 171 | 236) {
        let raw_len =
            c_length(source).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
        let mut slice = &source[..raw_len];
        while slice.first().is_some_and(|b| *b == b' ' || *b == b'\t') {
            slice = &slice[1..];
        }
        while slice.last().is_some_and(|b| *b == b' ' || *b == b'\t') {
            slice = &slice[..slice.len() - 1];
        }
        if slice.len() >= 2 && slice[0] == b'"' && slice[slice.len() - 1] == b'"' {
            slice = &slice[1..slice.len() - 1];
        }
        let mut text = [0u8; 64];
        let copy_len = slice.len().min(64);
        text[..copy_len].copy_from_slice(&slice[..copy_len]);
        return Ok(Some(ExtendedParameter::DebugText {
            text,
            len: copy_len as u8,
        }));
    }
    let params =
        extrude_params(source).map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
    let count = params.count;
    let mut args = ExtendedTokens { source, params };
    let parameter = match (opcode, count) {
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:836-847,1710-1722.
        (199 | 261, 4) => ExtendedParameter::VectorSet {
            start: args.integer(0)?,
            value: [args.float(1)?, args.float(2)?, args.float(3)?],
        },
        // mafia-re game/mission/C_program.cpp:1695-1709 (VECT_MUL_SCL).
        (263, 2) => {
            let start = args.integer(0)?;
            let Some(scalar) = args.operand(1)? else {
                return Ok(None);
            };
            ExtendedParameter::VectorMulScalar { start, scalar }
        }
        // mafia-re game/mission/C_program.cpp:1723-1735 (HUMAN_THROWGRENADE).
        (345, 3) => ExtendedParameter::HumanThrowGrenade {
            actor_reg: args.integer(0)?,
            angle_deg: args.float(1)?,
            speed: args.float(2)?,
        },
        (295, 5) => ExtendedParameter::CollisionLine {
            result: args.integer(0)?,
            origin: args.integer(1)?,
            delta: args.integer(2)?,
            point: args.integer(3)?,
            normal: args.integer(4)?,
        },
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1131-1161. Fade
        // is stored as a float before the optional reciprocal conversion.
        (21, 4..=6) => {
            let Some(name) = args.quoted_name(opcode, 0)? else {
                return Ok(None);
            };
            let name = Box::from(name);
            let frame_reg = args.integer(1)?;
            let range = args.float(2)?;
            let volume = args.float(3)?;
            let result_reg = if count >= 5 { args.integer(4)? } else { 0 };
            let fade = if count == 6 { args.float(5)? } else { 0.0 };
            ExtendedParameter::PlaySound {
                name,
                frame_reg,
                range,
                volume,
                result_reg,
                fade: presentation::fade_rate(fade),
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1323-1338.
        // This duration uses atoi, then a binary32 spill before division.
        (22, 1 | 2) => {
            let number_reg = args.integer(0)?;
            let duration = if count == 2 { args.integer(1)? } else { 0 };
            let single = duration as f32;
            crate::native_precision::record_precision(f64::from(single) != f64::from(duration));
            ExtendedParameter::PlaySoundStop {
                number_reg,
                fade: presentation::fade_rate(single),
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1372-1383,6040-6056.
        (36 | 187, 4) => ExtendedParameter::Fade {
            value1: args.integer(0)?,
            value2: args.integer(1)?,
            value3: args.float(2)?,
            value4: args.float(3)?,
        },
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1339-1350.
        (144 | 148, 2) => {
            let actor_reg = args.integer(0)?;
            let raw = args.integer(1)?;
            let single = raw as f32;
            crate::native_precision::record_precision(f64::from(single) != f64::from(raw));
            if opcode == 144 {
                ExtendedParameter::DoorSetOpenPose {
                    actor_reg,
                    percent: single,
                }
            } else {
                ExtendedParameter::CarSetSpeed {
                    actor_reg,
                    speed_kmh: single,
                }
            }
        }
        (205, 4) => ExtendedParameter::CreatePhysicalObject {
            frame_reg: args.integer(0)?,
            impulse: args.integer(1)?,
            vertical_speed: args.float(2)?,
            weight: args.float(3)?,
        },
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1474-1482,4077-4086.
        // Clamping and priority inversion belong to Process.
        (72, 1) => ExtendedParameter::SetAiPriority(args.float(0)?),
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1483-1527. HUMAN
        // reads a signed register before the same pair of names as ENEMY.
        // A missing or unquoted second name leaves the field empty.
        (76, 1 | 2) | (77, 2 | 3) => {
            let actor_reg = (opcode == 77).then(|| args.integer(0)).transpose()?;
            let first = usize::from(actor_reg.is_some());
            let Some(primary) = args.quoted_name(opcode, first)? else {
                return Ok(None);
            };
            let primary = Box::from(primary);
            let secondary = if count == first + 2 {
                args.quoted_name(opcode, first + 1)?
                    .unwrap_or_default()
                    .into()
            } else {
                Box::default()
            };
            match actor_reg {
                Some(actor_reg) => ExtendedParameter::HumanChangeAnim {
                    actor_reg,
                    primary,
                    secondary,
                },
                None => ExtendedParameter::EnemyChangeAnim { primary, secondary },
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:878-888,1695-1709.
        // Resolve register operands only when the command executes.
        (85 | 358 | 365 | 367 | 377, 1) => {
            return Ok(args.operand(0)?.map(ExtendedParameter::Operand));
        }
        (326, 2) => return presentation::decode_sound_volume(&mut args),
        (363, 2) => {
            let actor_reg = args.integer(0)?;
            let Some(level) = args.operand(1)? else {
                return Ok(None);
            };
            ExtendedParameter::CarSetActLevel { actor_reg, level }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1055-1080.
        (96, 2..=5) => {
            let actor_reg = args.integer(0)?;
            let Some(name) = args.quoted_name(opcode, 1)? else {
                return Ok(None);
            };
            ExtendedParameter::PersonPlayAnim {
                actor_reg,
                name: name.into(),
                result_reg: if count >= 3 { args.integer(2)? } else { -1 },
                simple: count >= 4 && args.token(3)?.eq_ignore_ascii_case(b"SIMPLE"),
                load_track: count < 5 || args.integer(4)? != 0,
            }
        }
        (101, 4) => {
            let label1 = args.token(2)?;
            let label2 = args.token(3)?;
            if label1.len() > 15 || label2.len() > 15 {
                return Ok(None);
            }
            ExtendedParameter::CompareOwner {
                value1: args.integer(0)?,
                value2: args.integer(1)?,
                name1: label1.into(),
                name2: label2.into(),
            }
        }
        // mafia-re 2a0d9f5 game/mission/C_program.cpp:1684-1694. Uppercase
        // the whole token in the working source, store just the first byte.
        (111 | 380, 1) => {
            let start = args.offset(0);
            let end = start + args.token(0)?.len();
            args.source[start..end].make_ascii_uppercase();
            ExtendedParameter::CarPermissionLetter(args.source[start])
        }
        (124 | 128 | 181, 2) => {
            let register = args.integer(0)?;
            let Some(bytes) = args.quoted_name(opcode, 1)? else {
                return Ok(None);
            };
            let mut name = [0u8; 64];
            name[..bytes.len()].copy_from_slice(bytes);
            let name_len = bytes.len() as u8;
            match opcode {
                124 => ExtendedParameter::ModelPlayAnim {
                    register,
                    name,
                    name_len,
                },
                128 => ExtendedParameter::HumanChangeModel {
                    register,
                    name,
                    name_len,
                },
                _ => ExtendedParameter::StreamCreate {
                    register,
                    name,
                    name_len,
                },
            }
        }
        (135, 0..=2) => ExtendedParameter::PoliceManagerOn {
            arrest_text: if count >= 1 {
                args.integer(0)?
            } else {
                980_000
            },
            unknown2: if count == 2 { args.integer(1)? } else { 0 },
        },
        (49 | 138 | 218, 2) => ExtendedParameter::FloatPair(args.float(0)?, args.float(1)?),
        (175, 3) => ExtendedParameter::GetPmState {
            actor_reg: args.integer(0)?,
            float_reg: args.integer(1)?,
            mask: 1u32 << args.integer(2)?.clamp(0, 12),
        },
        (308 | 310, 3) => {
            ExtendedParameter::TripleInt(args.integer(0)?, args.integer(1)?, args.integer(2)?)
        }
        (208, 2) => {
            // mafia-re 2a0d9f5 game/mission/C_program.cpp:1640-1690.
            const WEATHER_PROPS: [&[u8]; 15] = [
                b"ON",
                b"SECTORS",
                b"DUMMIES",
                b"COLORH",
                b"COLORL",
                b"SPEED",
                b"LEN",
                b"WIDTH",
                b"MAX_DIST",
                b"MAX_HEIGHT",
                b"MAX_CNT",
                b"DIR_X",
                b"DIR_Y",
                b"DIR_Z",
                b"MODE",
            ];
            let prop_token = args.token(0)?;
            let Some(param) = WEATHER_PROPS
                .iter()
                .rposition(|name| prop_token.eq_ignore_ascii_case(name))
                .map(|idx| idx as i32)
            else {
                return Ok(None);
            };
            let is_float = matches!(param, 5 | 6 | 7 | 8 | 9 | 11 | 12 | 13);
            let raw_int = ascii_integer_prefix(args.token(1)?).unwrap_or(0);
            let Some(operand) = args.operand(1)? else {
                return Ok(None);
            };
            ExtendedParameter::WeatherSetParam {
                param,
                is_float,
                value_reg: operand.register,
                int_value: raw_int,
                float_value: operand.value,
            }
        }
        // mafia-re game/mission/C_program.cpp:1452-1462.
        (53, 3) => ExtendedParameter::CameraSetSwing {
            on: args.integer(0)?,
            swing: args.float(1)?,
            frame_reg: args.integer(2)?,
        },
        // mafia-re game/mission/C_program.cpp:1463-1472.
        (54 | 141, 3) => ExtendedParameter::IntIntFloat {
            value1: args.integer(0)?,
            value2: args.integer(1)?,
            value: args.float(2)?,
        },
        // mafia-re game/mission/C_program.cpp:1214-1231.
        // Raw third token must be <= 31 bytes (including quotes) and quoted.
        (342, 3) => {
            if args.token(2)?.len() > 31 {
                return Ok(None);
            }
            let actor_reg = args.integer(0)?;
            let event_id = args.integer(1)?;
            let Some(bytes) = args.quoted_name(opcode, 2)? else {
                return Ok(None);
            };
            let mut name = [0u8; 32];
            name[..bytes.len()].copy_from_slice(bytes);
            ExtendedParameter::SetNpcKillEvent {
                actor_reg,
                event_id,
                name,
                name_len: bytes.len() as u8,
            }
        }
        _ if supports_extended_opcode(opcode) => return Ok(None),
        _ => return Err(RuntimeError::UnsupportedParameters(opcode)),
    };
    Ok(Some(parameter))
}

/// Returns `true` iff `opcode` is dispatched by the live `C_program` /
/// `C_detector` / `C_entity` VM without returning
/// [`RuntimeError::UnsupportedCommand`] under a live session backend.
pub fn is_runtime_opcode_supported(opcode: u32, vtable: ProgramVtable) -> bool {
    match opcode {
        // Detector overrides (`C_detector::Process`).
        29 | 32 | 33 | 38 | 346 | 347 if vtable == ProgramVtable::Detector => true,
        // Entity-only control & officer arrest overrides (`C_entity::Process`).
        0x1024 | 0x1028 | 0x102d if vtable == ProgramVtable::Entity => true,
        // Entity-domain commands (`0x1000..=0x103f`).
        0x1000..=0x1009
        | 0x100b..=0x100e
        | 0x1012..=0x1023
        | 0x1025
        | 0x1026
        | 0x102a..=0x102c
        | 0x102e..=0x1031
        | 0x1034..=0x1038
        | 0x103a..=0x103f => true,
        // Base `C_program::Process` commands.
        0..=14
        | 16..=18
        | 20..=23
        | 26..=31
        | 34..=37
        | 39..=47
        | 49..=66
        | 68..=125
        | 128..=141
        | 143..=162
        | 164..=181
        | 183..=218
        | 219..=222
        | 224..=236
        | 238..=246
        | 249..=250
        | 256
        | 261..=263
        | 268
        | 271
        | 295..=300
        | 302..=304
        | 306..=326
        | 328
        | 330..=343
        | 345
        | 348..=355
        | 357..=358
        | 360
        | 363..=368
        | 370..=371
        | 376..=377
        | 379..=394 => true,
        _ => false,
    }
}
