#![forbid(unsafe_code)]

//! Engine parser fuzz-style stress tests, headless 120-tick frame-time & HUD
//! dirty-skip benchmark, and golden-pixel 640x360 HUD regression suite (M62-C).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use lhr_assets::Texture;
use lhr_engine::binary_savegame::{
    decode_binary_savegame_bytes, save_binary_slot, BinaryCarState, BinaryDetectorState,
    BinaryDoorState, BinaryEnemyState, BinaryEntityActorState, BinaryPlayerState,
    BinarySaveExtensions, BinarySaveSnapshot, BinaryStandaloneHostileState, BinaryVehicleDamage,
    BinaryVehicleDent, BinaryVehicleSlot, BinaryVmProgramFullState, BinaryVmProgramState,
    BinaryWorldActorState,
};
use lhr_engine::combat_gameplay::{
    HostileAiTracker, HostileCombatant, VehicleCondition, DEFAULT_UNLOCKED_WEAPONS_MASK,
    GAMEITEM_COLT_1911, GAMEITEM_THOMPSON_1928,
};
use lhr_engine::game_options::GameOptions;
use lhr_engine::load_save_ui::{GStream, SAVEGAME_MAGIC, STREAM_HEAD_BYTES};
use lhr_engine::mafia_hud_assets::MafiaHudAssets;
use lhr_engine::original_program::{
    cprogram_save_game_load, cprogram_save_game_save, CProgram, OwnerFrameName,
    ProgramActorSaveRef, ProgramAllocation, ProgramBackend, ProgramBuffer, ProgramContext,
    ProgramSaveGameLoadBackend, ProgramSaveGameResolveBackend, ProgramSaveGameState, ProgramSeed,
    ProgramSliceReader, RuntimeBackend, RuntimeEffect, RuntimeView,
};
use lhr_engine::program_compiler::{compile, CompileBackend, CompileDiagnostic};
use lhr_engine::program_instructions::InstructionDecoder;
use lhr_engine::program_parameters::{ascii_float_prefix, ascii_integer_prefix, ScalarParameter};
use lhr_engine::program_parser::{
    decode_operand_int, extrude_params, extrude_string, IntegerOperand, ParserLocale,
};
use lhr_engine::script_scheduler::{ActorReferenceId, FrameReferenceId};
use lhr_engine::session_hud_overlay::{
    build_hud_overlay_texture_with_assets_into, hud_overlay_fingerprint, LiveHudTelemetry,
    PoliceAlertKind, RadarBlip, RadarBlipKind,
};
use lhr_engine::session_vehicle_audio_bridge::{
    step_vehicle_drive_6dof, VehicleDrive6DofInput, VehicleDriveInput, VehicleDriveParams,
    VehicleDriveState, SURFACE_GRIP_ASPHALT,
};
use lhr_engine::weapon_models::{
    normalize_model_asset_path, parse_predmety_def, resolve_weapon_model_candidates,
    ITEM_DEF_RECORD_BYTES,
};

// ============================================================================
// Deterministic PRNG & Temp Directory Helpers
// ============================================================================

struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_usize(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    fn next_byte(&mut self) -> u8 {
        self.next_u64() as u8
    }

    fn random_bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = self.next_usize(max_len + 1);
        let mut out = vec![0u8; len];
        for chunk in out.chunks_mut(8) {
            let word = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
        out
    }

    fn mutate(&mut self, seed: &[u8]) -> Vec<u8> {
        let mut buf = seed.to_vec();
        match self.next_usize(6) {
            0 if !buf.is_empty() => {
                let flips = 1 + self.next_usize(8);
                for _ in 0..flips {
                    let idx = self.next_usize(buf.len());
                    let bit = 1u8 << self.next_usize(8);
                    buf[idx] ^= bit;
                }
            }
            1 if !buf.is_empty() => {
                const INTERESTING: [u8; 8] = [0x00, 0x01, 0x02, 0x7f, 0x80, 0xfe, 0xff, b' '];
                let edits = 1 + self.next_usize(6);
                for _ in 0..edits {
                    let idx = self.next_usize(buf.len());
                    buf[idx] = INTERESTING[self.next_usize(INTERESTING.len())];
                }
            }
            2 if buf.len() >= 4 => {
                const WORDS: [u32; 8] = [
                    0,
                    1,
                    0x0000_ffff,
                    0x7fff_ffff,
                    0x8000_0000,
                    0xffff_ffff,
                    f32::NAN.to_bits(),
                    f32::INFINITY.to_bits(),
                ];
                let idx = self.next_usize(buf.len() - 3);
                let word = WORDS[self.next_usize(WORDS.len())].to_le_bytes();
                buf[idx..idx + 4].copy_from_slice(&word);
            }
            3 if !buf.is_empty() => {
                let cut = self.next_usize(buf.len());
                buf.truncate(cut);
            }
            4 => {
                let extra = 1 + self.next_usize(32);
                for _ in 0..extra {
                    buf.push(self.next_byte());
                }
            }
            _ => {
                if buf.len() >= 2 {
                    let start = self.next_usize(buf.len());
                    let span = 1 + self.next_usize((buf.len() - start).clamp(1, 24));
                    let end = (start + span).min(buf.len());
                    if self.next_u64() & 1 == 0 {
                        buf.drain(start..end);
                    } else {
                        for b in &mut buf[start..end] {
                            *b = self.next_byte();
                        }
                    }
                }
            }
        }
        buf
    }
}

static TMP_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lhr-engine-fuzz-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create fuzz temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn decrypt_gstream(raw: &[u8]) -> Vec<u8> {
    assert!(raw.len() >= STREAM_HEAD_BYTES);
    let mut stream = GStream::new();
    stream.set_params(SAVEGAME_MAGIC, true, false);
    let mut plaintext = raw[STREAM_HEAD_BYTES..].to_vec();
    stream.decrypt_in_place(&mut plaintext);
    plaintext
}

fn encrypt_gstream(plaintext: &[u8]) -> Vec<u8> {
    let mut padded = plaintext.to_vec();
    let rem = padded.len() % 4;
    if rem != 0 {
        padded.resize(padded.len() + (4 - rem), 0);
    }
    let mut stream = GStream::new();
    stream.set_params(SAVEGAME_MAGIC, true, false);
    let _ = stream.open_write();
    stream.crypt_in_place(&mut padded);
    let head = [SAVEGAME_MAGIC, 0u32, 1u32, 0u32, 0u32, 0u32];
    let mut out = Vec::with_capacity(STREAM_HEAD_BYTES + padded.len());
    for word in head {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&padded);
    out
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

// ============================================================================
// 1. Binary Savegame Fuzzing (VMS2, WRL1, GAR1, ARS1, AMO1, VEH1 + Outer Codec)
// ============================================================================

fn rich_save_snapshot_with_all_extensions() -> BinarySaveSnapshot {
    let mut item_ammo = [None; 15];
    item_ammo[0] = Some((7, 28));
    item_ammo[1] = Some((50, 150));

    let mut extensions = BinarySaveExtensions::default();
    extensions.vehicles = vec![BinaryVehicleDamage {
        slot: BinaryVehicleSlot::Primary(0),
        frame_name: b"taxi_01".to_vec(),
        model_name: b"bolt_ace.4ds".to_vec(),
        tracked: true,
        unlocked: true,
        pos: [12.5, 0.5, -44.0],
        yaw: 0.75,
        health: 92.0,
        fuel: 0.78,
        condition: VehicleCondition::Running,
        punctured: [false, true, false, false],
        missing_parts: vec![b"bumper_f".to_vec()],
        dents: vec![BinaryVehicleDent {
            local_point: [0.4, 0.5, 1.8],
            local_inward: [0.0, 0.0, -1.0],
            intensity: 0.35,
            seed: 42,
        }],
    }];
    extensions.garage_cars = vec!["bolt_ace".to_string(), "schubert_six".to_string()];
    extensions.unlocked_weapons_mask = DEFAULT_UNLOCKED_WEAPONS_MASK;
    extensions.slot_weapon_ids = [GAMEITEM_COLT_1911, GAMEITEM_THOMPSON_1928, 0, 0, 0, 0];
    extensions.item_ammo = item_ammo;
    extensions.medkit_used = true;
    extensions.parnik_phase = 2;
    extensions.vm_programs = vec![BinaryVmProgramState {
        kind: 2,
        owner_id: 0,
        program_counter: 12,
        elapsed: 500,
        command_time: 100,
        continuation: 1,
        floats: vec![1.0, 2.5],
    }];
    extensions.vm_programs_full = vec![BinaryVmProgramFullState {
        kind: 0,
        owner_name: "tommy_script".to_string(),
        owner_id: 1,
        pc: 24,
        elapsed: 1200,
        command_time: 40,
        event_time: 300,
        event_command_time: 10,
        continuation: true,
        in_block: true,
        block_mode: 1,
        ai_priority: 50,
        gosub_stack: vec![4, 11],
        floats: vec![0.5, -3.25],
        actor_reg_names: vec![Some("paulie".to_string()), None],
        frame_reg_names: vec![Some("door_bar".to_string())],
    }];
    extensions.world_state = Some(BinaryWorldActorState {
        doors: vec![BinaryDoorState {
            frame_name: "door_bar".to_string(),
            open: true,
            locked: false,
            usable: true,
            angle: 1.25,
        }],
        entities: vec![BinaryEntityActorState {
            frame_name: "paulie".to_string(),
            pos: [18.0, 0.0, -40.0],
            yaw: 1.5,
            health: 100.0,
            ai_state: 1,
            ai_substate: 2,
            active_weapon_id: u32::from(GAMEITEM_COLT_1911),
            dead: false,
            in_car_name: Some("taxi_01".to_string()),
        }],
        detectors: vec![BinaryDetectorState {
            frame_name: "det_salieri".to_string(),
            signal: 3,
            wait_for_use: true,
            wait_for_hit: false,
        }],
        broken_world_glass: vec!["win_bar_01".to_string()],
        mission_objectives: vec![101, 102],
        active_timer_ms: Some(30_000),
        unbreakable_cars: vec!["taxi_01".to_string()],
    });

    BinarySaveSnapshot {
        mission_name: "MISE01".to_string(),
        elapsed_ms: 95_400,
        chapter_phase: 1,
        cash_usd: 450,
        fares_completed: 3,
        fines_paid: 1,
        extreme_current_index: 0,
        extreme_completed_mask: 0b0011,
        extreme_challenge_accepted: false,
        police_tier: 2,
        police_progress: 0.5,
        championship_active: false,
        championship_round: 0,
        championship_points: [0; 4],
        completed_missions: vec!["MISE00".to_string()],
        player: BinaryPlayerState {
            pos: [12.5, 1.0, -44.0],
            yaw: 0.75,
            health: 85,
            max_health: 100,
            active_slot: 0,
            holstered: false,
            in_car: true,
            weapon_slots: [(7, 28), (50, 150), (8, 24), (0, 0), (2, 0), (1, 0)],
        },
        car: Some(BinaryCarState {
            pos: [12.5, 0.5, -44.0],
            yaw: 0.75,
            car_health: 92.0,
            car_fuel: 0.78,
            speed_mps: 17.2,
            headlights_on: true,
            speed_limiter_on: false,
        }),
        enemies: vec![BinaryEnemyState {
            index: 0,
            anchor_xz: [30.0, -20.0],
            pos_xz: [31.5, -19.0],
            hp: 75.0,
            max_hp: 100.0,
            alive: true,
        }],
        standalone_hostiles: vec![BinaryStandaloneHostileState {
            hostile_id: 7,
            pos: [45.0, 0.5, -12.0],
            health: 60.0,
        }],
        extensions,
    }
}

#[test]
fn fuzz_binary_savegame_and_extension_chunks() {
    let dir = TempDir::new("binary-save");
    let snap = rich_save_snapshot_with_all_extensions();
    let slot_path =
        save_binary_slot(&dir.0, 0, "Tommy", 0, &snap).expect("encode valid binary save");
    let valid_raw = fs::read(&slot_path).expect("read saved slot");
    assert_eq!(
        decode_binary_savegame_bytes(&valid_raw).expect("roundtrip valid save"),
        snap
    );

    let valid_plain = decrypt_gstream(&valid_raw);

    // Confirm all 6 target extension chunks are present in plaintext and fuzz
    // each extension's length header & inner payload bytes explicitly.
    let mut rng = XorShift64::new(0x4d36_3243_5341_5645);
    for tag in [b"VMS2", b"WRL1", b"GAR1", b"ARS1", b"AMO1", b"VEH1"] {
        let tag_pos = find_subslice(&valid_plain, tag)
            .unwrap_or_else(|| panic!("extension {:?} missing from fixture", tag));
        let len_pos = tag_pos + 4;
        let payload_pos = tag_pos + 8;
        let orig_len = u32::from_le_bytes(
            valid_plain[len_pos..len_pos + 4]
                .try_into()
                .expect("ext len bytes"),
        ) as usize;
        assert!(orig_len > 0 && payload_pos + orig_len <= valid_plain.len());

        // Adversarial huge / zero / out-of-bounds extension lengths must fail cleanly.
        for bad_len in [0u32, u32::MAX, 0x7fff_ffff, (orig_len as u32) + 4096] {
            let mut mutated = valid_plain.clone();
            mutated[len_pos..len_pos + 4].copy_from_slice(&bad_len.to_le_bytes());
            let encoded = encrypt_gstream(&mutated);
            assert!(
                decode_binary_savegame_bytes(&encoded).is_err(),
                "corrupted {tag:?} length {bad_len} must return Err"
            );
        }

        // Targeted payload corruptions inside each extension (huge counts, NaN, bit-flips).
        for round in 0..32 {
            let mut mutated = valid_plain.clone();
            match round % 4 {
                0 => {
                    // Inject huge u32 count at start of extension payload.
                    let span = orig_len.min(4);
                    mutated[payload_pos..payload_pos + span].fill(0xff);
                }
                1 => {
                    // Flip random bits inside extension payload.
                    let flips = 1 + rng.next_usize(6);
                    for _ in 0..flips {
                        let off = payload_pos + rng.next_usize(orig_len);
                        mutated[off] ^= 1u8 << rng.next_usize(8);
                    }
                }
                2 if orig_len >= 4 => {
                    // Inject NaN / Inf / 0x8000_0000 inside extension payload.
                    let off = payload_pos + rng.next_usize(orig_len - 3);
                    let word = if round % 8 == 2 {
                        f32::NAN.to_bits()
                    } else {
                        0x7fff_ffff
                    };
                    mutated[off..off + 4].copy_from_slice(&word.to_le_bytes());
                }
                _ => {
                    // Overwrite extension payload bytes with random noise.
                    for b in &mut mutated[payload_pos..payload_pos + orig_len] {
                        *b = rng.next_byte();
                    }
                }
            }
            let encoded = encrypt_gstream(&mutated);
            let _ = decode_binary_savegame_bytes(&encoded);
        }
    }

    // Truncated raw savegame prefixes must always return Err cleanly.
    for cut in (0..valid_raw.len()).step_by(7) {
        assert!(decode_binary_savegame_bytes(&valid_raw[..cut]).is_err());
    }

    // 320 deterministic mutations across raw ciphertext, re-encrypted plaintext, and random inputs.
    for i in 0..320 {
        let candidate = match i % 3 {
            0 => rng.mutate(&valid_raw),
            1 => {
                let mutated_plain = rng.mutate(&valid_plain);
                encrypt_gstream(&mutated_plain)
            }
            _ => rng.random_bytes(1024),
        };
        let _ = decode_binary_savegame_bytes(&candidate);
    }

    // Also fuzz C_program::SaveGameLoad (`cprogram_save_game_load`) directly.
    struct EmptySaveBackend;
    impl ProgramSaveGameResolveBackend for EmptySaveBackend {
        fn resolve_actor(&self, _: ActorReferenceId) -> Option<ProgramActorSaveRef<'_>> {
            None
        }
        fn resolve_frame_name(&self, _: FrameReferenceId) -> Option<&[u8]> {
            None
        }
    }
    impl ProgramSaveGameLoadBackend for EmptySaveBackend {
        fn find_actor_by_frame_and_type(&mut self, _: &[u8], _: i32) -> Option<ActorReferenceId> {
            None
        }
        fn find_frame_by_name(&mut self, _: &[u8]) -> Option<FrameReferenceId> {
            None
        }
    }

    let mut prog_seed = Vec::new();
    let prog_state = ProgramSaveGameState {
        cur_command: 5,
        gosub_stack: vec![1, 2],
        float_regs: vec![1.0, 2.0],
        ..ProgramSaveGameState::default()
    };
    assert!(cprogram_save_game_save(
        &prog_state,
        &mut prog_seed,
        &EmptySaveBackend
    ));

    let mut load_backend = EmptySaveBackend;
    for i in 0..250 {
        let candidate = if i % 3 == 0 {
            rng.random_bytes(256)
        } else {
            rng.mutate(&prog_seed)
        };
        let mut target = ProgramSaveGameState::default();
        let mut cursor = 0;
        let _ = cprogram_save_game_load(&mut target, &candidate, &mut cursor, &mut load_backend);
    }
}

// ============================================================================
// 2. weapon_models::parse_predmety_def Fuzzing
// ============================================================================

#[test]
fn fuzz_predmety_def_parser() {
    let mut seed = vec![0u8; ITEM_DEF_RECORD_BYTES * 4];
    seed[0..9].copy_from_slice(b"Colt 1911");
    seed[0x24..0x30].copy_from_slice(b"colt1911.i3d");
    seed[0x74..0x78].copy_from_slice(&120.0f32.to_le_bytes());
    seed[0x78..0x7c].copy_from_slice(&40.0f32.to_le_bytes());
    assert_eq!(parse_predmety_def(&seed).len(), 4);

    let mut rng = XorShift64::new(0x4d36_3243_5052_4544);
    for i in 0..400 {
        let candidate = match i % 4 {
            0 => rng.mutate(&seed),
            1 => rng.random_bytes(ITEM_DEF_RECORD_BYTES * 6 + 37),
            2 => {
                // Adversarial NaN / +/-Inf / non-UTF8 / unterminated strings.
                let mut rec = vec![0xffu8; ITEM_DEF_RECORD_BYTES * 2];
                rec[0x74..0x78].copy_from_slice(&f32::NAN.to_bits().to_le_bytes());
                rec[0x78..0x7c].copy_from_slice(&f32::INFINITY.to_bits().to_le_bytes());
                rec[ITEM_DEF_RECORD_BYTES + 0x74..ITEM_DEF_RECORD_BYTES + 0x78]
                    .copy_from_slice(&f32::NEG_INFINITY.to_bits().to_le_bytes());
                rec
            }
            _ => rng.random_bytes(ITEM_DEF_RECORD_BYTES - 1),
        };
        let items = parse_predmety_def(&candidate);
        assert_eq!(items.len(), candidate.len() / ITEM_DEF_RECORD_BYTES);
        for item in &items {
            assert!(item.range.is_finite());
            assert!(item.power.is_finite());
            let _ = normalize_model_asset_path(&item.model_name);
        }
        let slot = rng.next_usize(10);
        let candidates = resolve_weapon_model_candidates(&items, slot);
        assert!(!candidates.is_empty());
    }
}

// ============================================================================
// 3. original_program / CProgram Script Source Compiler Fuzzing
// ============================================================================

#[derive(Default)]
struct FuzzProgramBackend {
    next_alloc: u64,
}

impl ProgramBackend for FuzzProgramBackend {
    fn allocate(
        &mut self,
        _program: &CProgram,
        _buffer: ProgramBuffer,
        _bytes: u32,
    ) -> Result<ProgramAllocation, String> {
        self.next_alloc += 1;
        Ok(ProgramAllocation(self.next_alloc))
    }

    fn free(
        &mut self,
        _program: &CProgram,
        _buffer: ProgramBuffer,
        _allocation: Option<ProgramAllocation>,
    ) -> Result<(), String> {
        Ok(())
    }
}

struct FuzzProgramContext;

impl ProgramContext for FuzzProgramContext {
    fn default_c_locale(&self) -> bool {
        true
    }
    fn mission_path(&mut self) -> Result<Option<&[u8]>, String> {
        Ok(Some(b"missions\\fuzz"))
    }
    fn owner_frame_name(
        &mut self,
        _owner: Option<ActorReferenceId>,
    ) -> Result<OwnerFrameName<'_>, String> {
        Ok(OwnerFrameName::NoFrame)
    }
}

struct FuzzRuntimeBackend;

impl RuntimeBackend for FuzzRuntimeBackend {
    fn effect(
        &mut self,
        _fields: RuntimeView<'_>,
        _effect: RuntimeEffect,
        _published: Option<&ScalarParameter>,
    ) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
struct FuzzCompileBackend {
    decoded_calls: usize,
}

impl CompileBackend for FuzzCompileBackend {
    type Error = ();

    fn clear_instructions(&mut self) -> Result<(), Self::Error> {
        self.decoded_calls = 0;
        Ok(())
    }

    fn decode_and_append(
        &mut self,
        _opcode: i32,
        parameters: &mut [u8],
    ) -> Result<bool, Self::Error> {
        self.decoded_calls += 1;
        // Exercise parameter parser helpers safely on copies of the live parameter slice.
        let mut copy1 = parameters.to_vec();
        let _ = extrude_params(&mut copy1);
        let mut copy2 = parameters.to_vec();
        let _ = extrude_string(&mut copy2);
        let mut copy3 = parameters.to_vec();
        let mut out_int = IntegerOperand {
            register_index: -1,
            literal: 0,
        };
        let _ = decode_operand_int(&mut copy3, &mut out_int, ParserLocale::AsciiC);
        let c_len = parameters
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(parameters.len());
        let _ = ascii_integer_prefix(&parameters[..c_len]);
        let _ = ascii_float_prefix(&parameters[..c_len]);
        Ok(true)
    }
}

fn program_seed() -> ProgramSeed {
    ProgramSeed {
        address_high_byte: 0x42,
        padding_0d: [0; 3],
        words_1c_2c: [0; 5],
        padding_31: [0; 3],
        word_40: 0,
        bytes_64: [0; 4],
    }
}

fn build_fuzzed_script_source(rng: &mut XorShift64, variant: usize) -> Vec<u8> {
    const TOKENS: &[&[u8]] = &[
        b"dim_flt",
        b"dim_act",
        b"dim_frm",
        b"findactor",
        b"findframe",
        b"label",
        b"goto",
        b"gosub",
        b"return",
        b"wait",
        b"if",
        b"let",
        b"end",
        b"event",
        b"enemy_attack",
        b"human_talk",
        b"flt[",
        b"]",
        b"{",
        b"}",
        b"\"",
        b",",
        b" ",
        b"\t",
        b"\r\n",
        b"\n",
        b"//",
        b"-1",
        b"0",
        b"99999999999",
        b"1e38",
        b"NaN",
        b"=",
        b">",
        b"<",
        b"+",
        b"*",
        b"\x01",
        b"\x0b",
        b"\x1f",
    ];
    let mut buf = Vec::new();
    match variant % 3 {
        0 => {
            // Token-soup scripts combining real Mafia keywords, brackets, quotes, control chars.
            let count = 1 + rng.next_usize(36);
            for _ in 0..count {
                let tok = TOKENS[rng.next_usize(TOKENS.len())];
                buf.extend_from_slice(tok);
                if rng.next_u64() & 1 == 0 {
                    buf.push(b' ');
                }
            }
        }
        1 => {
            // Random printable + control ASCII bytes.
            let len = rng.next_usize(256);
            for _ in 0..len {
                buf.push(rng.next_byte() & 0x7f);
            }
        }
        _ => {
            // Completely arbitrary bytes (including non-ASCII > 0x7f and interior NULs).
            buf = rng.random_bytes(256);
        }
    }
    if !variant.is_multiple_of(7) {
        buf.push(0);
    }
    buf
}

#[test]
fn fuzz_original_program_and_cprogram_compiler() {
    let mut rng = XorShift64::new(0x4d36_3243_5052_4f47);

    // 1. Fuzz standalone `program_compiler::compile` (Base & Entity decoders).
    for i in 0..400 {
        let mut src = build_fuzzed_script_source(&mut rng, i);
        let decoder = if i.is_multiple_of(2) {
            InstructionDecoder::Base
        } else {
            InstructionDecoder::Entity
        };
        let stop_on_error = i.is_multiple_of(3);
        let mut diag = CompileDiagnostic {
            position: 0,
            length: 0,
        };
        let mut backend = FuzzCompileBackend::default();
        let _ = compile(
            Some(&mut src),
            stop_on_error,
            Some(&mut diag),
            ParserLocale::AsciiC,
            decoder,
            &mut backend,
        );
    }

    // 2. Fuzz full `CProgram::construct -> set_source_code -> init_fresh_runtime`
    //    (drives the real Mafia instruction + parameter compiler in `program_runtime`).
    for i in 0..260 {
        let src = build_fuzzed_script_source(&mut rng, i);
        let mut program = CProgram::construct(program_seed());
        let mut mem_backend = FuzzProgramBackend::default();
        let _ = program.set_source_code(Some(&src), &mut mem_backend);
        let mut rt_backend = FuzzRuntimeBackend;
        let _ = program.init_fresh_runtime(&mut rt_backend);
        let _ = program.discard_runtime_host();
    }

    // 3. Fuzz `CProgram::load_source_code` with truncated and huge-advertised-length chunks.
    for huge_len in [u32::MAX, 0x8000_0000, 0x0200_0000] {
        let mut chunk = vec![0x01u8];
        chunk.extend_from_slice(&huge_len.to_le_bytes());
        let mut reader = ProgramSliceReader::new(&chunk);
        let mut program = CProgram::construct(program_seed());
        let mut mem_backend = FuzzProgramBackend::default();
        let mut ctx = FuzzProgramContext;
        assert!(program
            .load_source_code(&mut reader, &[], &mut ctx, &mut mem_backend)
            .is_err());
    }
    for _ in 0..120 {
        let chunk = rng.random_bytes(128);
        let mut reader = ProgramSliceReader::new(&chunk);
        let mut program = CProgram::construct(program_seed());
        let mut mem_backend = FuzzProgramBackend::default();
        let mut ctx = FuzzProgramContext;
        let _ = program.load_source_code(&mut reader, &[], &mut ctx, &mut mem_backend);
    }
}

// ============================================================================
// 4. game_options::GameOptions::parse Fuzzing
// ============================================================================

#[test]
fn fuzz_game_options_parser() {
    let valid_v2 = GameOptions::default().serialize();
    assert_eq!(GameOptions::parse(&valid_v2), Ok(GameOptions::default()));

    const KEYS: &[&str] = &[
        "music_volume",
        "sfx_volume",
        "speedometer_mph",
        "speed_limiter_default",
        "rain_effects_enabled",
        "freeride_preset_index",
        "msaa_samples",
        "anisotropy",
        "draw_distance_multiplier",
        "mouse_sensitivity",
        "invert_mouse_y",
        "manual_transmission",
        "sun_shadows",
        "planar_reflections",
        "unknown_future_key",
    ];
    const VALUES: &[&str] = &[
        "0",
        "1",
        "4",
        "8",
        "16",
        "-1",
        "0.5",
        "1.5",
        "999999999999999999999",
        "1e308",
        "-1e308",
        "NaN",
        "inf",
        "-inf",
        "true",
        "false",
        "TRUE",
        "maybe",
        "",
        "   ",
        "0.75\0junk",
    ];

    let mut rng = XorShift64::new(0x4d36_3243_4f50_5453);
    for i in 0..450 {
        let text = match i % 3 {
            0 => {
                // Valid V1/V2 header with fuzzed key=value rows.
                let mut out = String::from(if i % 6 == 0 {
                    "LHR_OPTIONS_V1\n"
                } else {
                    "LHR_OPTIONS_V2\n"
                });
                let lines = rng.next_usize(18);
                for _ in 0..lines {
                    if rng.next_usize(7) == 0 {
                        out.push_str("# comment line\n");
                        continue;
                    }
                    let k = KEYS[rng.next_usize(KEYS.len())];
                    let v = VALUES[rng.next_usize(VALUES.len())];
                    out.push_str(k);
                    if rng.next_usize(8) != 0 {
                        out.push('=');
                    }
                    out.push_str(v);
                    out.push('\n');
                }
                out
            }
            1 => {
                // Mutated serialized V2 config.
                let bytes = rng.mutate(valid_v2.as_bytes());
                String::from_utf8_lossy(&bytes).into_owned()
            }
            _ => {
                // Arbitrary ASCII / control / punctuation noise.
                let bytes = rng.random_bytes(256);
                bytes.into_iter().map(|b| char::from(b & 0x7f)).collect()
            }
        };

        if let Ok(parsed) = GameOptions::parse(&text) {
            assert!(parsed.music_volume.is_finite() && (0.0..=1.0).contains(&parsed.music_volume));
            assert!(parsed.sfx_volume.is_finite() && (0.0..=1.0).contains(&parsed.sfx_volume));
            assert!(matches!(parsed.msaa_samples, 1 | 4));
            assert!(matches!(parsed.anisotropy, 1 | 4 | 16));
            assert!(
                parsed.draw_distance_multiplier.is_finite()
                    && (0.75..=1.5).contains(&parsed.draw_distance_multiplier)
            );
            assert!(
                parsed.mouse_sensitivity.is_finite()
                    && (0.5..=2.0).contains(&parsed.mouse_sensitivity)
            );
            // Any accepted config must round-trip cleanly through serialize -> parse.
            let roundtrip = GameOptions::parse(&parsed.serialize())
                .expect("serialized parsed options must re-parse");
            assert_eq!(roundtrip, parsed);
        }
    }
}

// ============================================================================
// Synthetic Retail-Sized HUD Textures (1int.tga, 0textura.tga, 2int.tga)
// ============================================================================

fn build_synthetic_hud_assets() -> MafiaHudAssets {
    // 64x256 `1int.tga`: distinct non-colorkey antique brass/ivory tones in
    // ammo/weapon band (y=1..24) and health plate band (y=73..96).
    let mut int_rgba = vec![0u8; 64 * 256 * 4];
    for y in 0u32..256 {
        for x in 0u32..64 {
            let idx = ((y * 64 + x) as usize) * 4;
            let px = if (1..24).contains(&y) {
                [196, 152, 72, 255]
            } else if (73..96).contains(&y) {
                [188, 72, 54, 255]
            } else {
                [36, 32, 28, 255]
            };
            int_rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }

    // 128x256 `0textura.tga`: distinct visible icons for Tier 2 handcuffs (y=0..59),
    // Tier 3 gun (y=61..132), and Tier 1 ticket (y=149..219).
    let mut police_rgba = vec![0u8; 128 * 256 * 4];
    for y in 0u32..256 {
        for x in 0u32..128 {
            let idx = ((y * 128 + x) as usize) * 4;
            let px = if y < 59 && x < 117 {
                [230, 196, 84, 255]
            } else if (61..132).contains(&y) {
                [220, 68, 52, 255]
            } else if (149..219).contains(&y) && (24..103).contains(&x) {
                [120, 170, 235, 255]
            } else {
                [0, 0, 0, 0]
            };
            police_rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }

    // 256x256 `2int.tga`: cream/ivory analog speedometer dial face in [95..255, 2..162].
    let mut speedo_rgba = vec![0u8; 256 * 256 * 4];
    for y in 0u32..256 {
        for x in 0u32..256 {
            let idx = ((y * 256 + x) as usize) * 4;
            let dx = x as f32 - 175.0;
            let dy = y as f32 - 82.0;
            let px = if dx * dx + dy * dy <= 76.0 * 76.0 {
                [234, 220, 186, 255]
            } else {
                [0, 0, 0, 0]
            };
            speedo_rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }

    MafiaHudAssets {
        int_hud: Some(Texture {
            width: 64,
            height: 256,
            rgba: int_rgba,
        }),
        police_icons: Some(Texture {
            width: 128,
            height: 256,
            rgba: police_rgba,
        }),
        tachometer_day: Some(Texture {
            width: 256,
            height: 256,
            rgba: speedo_rgba,
        }),
        ..MafiaHudAssets::default()
    }
}

// ============================================================================
// 5. Headless 120-Tick Frame-Time, Buffer Reuse & HUD Dirty-Skip Benchmark
// ============================================================================

#[test]
fn benchmark_headless_120_ticks_drive_ai_and_hud_dirty_skip() {
    let assets = build_synthetic_hud_assets();
    let params = VehicleDriveParams::bolt_taxi_defaults();
    let mut drive_state = VehicleDriveState::new(&params);

    let mut ai = HostileAiTracker::new();
    for id in 1..=6u32 {
        let angle = id as f32 * 0.9;
        let pos = [angle.cos() * 18.0, 0.0, angle.sin() * 18.0];
        assert!(ai.register_shooter(HostileCombatant::new(id, pos, 100)));
    }

    let mut telemetry = LiveHudTelemetry {
        health: 95,
        max_health: 100,
        in_car: true,
        passenger: false,
        speed_kmh: 0.0,
        speedometer_mph: false,
        car_gear: 1,
        car_rpm_norm: 0.2,
        player_pos: [0.0, 0.0, 0.0],
        player_yaw_rad: 0.0,
        radar_cars: vec![[32.0, -18.0], [-25.0, 40.0]],
        traffic_blips: vec![RadarBlip {
            world_xz: [15.0, 22.0],
            kind: RadarBlipKind::TrafficCar,
        }],
        objective_text: Some("Dojed do pristavu".to_string()),
        mission_label: "FREERIDE".to_string(),
        camera_mode_label: "CHASE",
        weapon_label: Some("COLT 1911".to_string()),
        weapon_ammo: Some((7, 28)),
        weapon_holstered: false,
        suppress_2d_world_fx: true,
        ..LiveHudTelemetry::default()
    };

    // Prime scratch buffer on frame 0 and record heap pointer + capacity to verify zero reallocations.
    let mut rgba_scratch = Vec::new();
    let dims = build_hud_overlay_texture_with_assets_into(
        640,
        360,
        &telemetry,
        Some(&assets),
        &mut rgba_scratch,
    );
    assert_eq!(dims, [640, 360]);
    assert_eq!(rgba_scratch.len(), 640 * 360 * 4);
    let initial_cap = rgba_scratch.capacity();
    let initial_ptr = rgba_scratch.as_ptr();

    let mut last_fp = hud_overlay_fingerprint([640, 360], &telemetry, true);
    let mut hud_redraws = 0usize;
    let mut dirty_skips = 0usize;
    let mut total_hostile_shots = 0usize;
    let mut player_yaw = 0.0f32;
    let mut player_pos = [0.0f32; 3];

    let start = Instant::now();
    for tick in 0..120u64 {
        let dt_s = 1.0 / 60.0;
        let dt_ms = 16u32;

        // First 40 ticks: stationary idle phase with identical HUD state (verifies dirty-skip stability).
        // Remaining 80 ticks: live driving + combat updates (verifies invalidation & buffer reuse).
        if tick < 40 {
            telemetry.fps_or_tick = tick + 1;
            telemetry.particle_tick = tick + 1;

            let step = step_vehicle_drive_6dof(
                &mut drive_state,
                &params,
                VehicleDriveInput::default(),
                VehicleDrive6DofInput {
                    ground_y: Some(0.0),
                    surface_grip: SURFACE_GRIP_ASPHALT,
                    ..VehicleDrive6DofInput::default()
                },
                dt_s,
            );
            assert!(step.speed_mps.is_finite() && step.rpm.is_finite());

            let events = ai.step_hostiles_tactical(dt_ms, player_pos, false, |_, _| false);
            assert!(events.is_empty());

            let fp = hud_overlay_fingerprint([640, 360], &telemetry, true);
            assert_eq!(
                fp, last_fp,
                "idle tick {tick} with identical HUD state must produce identical fingerprint"
            );
            dirty_skips += 1;
        } else {
            let driving_tick = tick - 40;
            let steer = if driving_tick < 30 {
                0.35
            } else if driving_tick < 60 {
                -0.25
            } else {
                0.0
            };
            let step = step_vehicle_drive_6dof(
                &mut drive_state,
                &params,
                VehicleDriveInput {
                    throttle: 0.9,
                    brake: 0.0,
                    handbrake: false,
                    steer,
                    manual_transmission: false,
                    manual_shift_delta: 0,
                    fuel_empty: false,
                },
                VehicleDrive6DofInput {
                    slope_sin: 0.03,
                    surface_grip: SURFACE_GRIP_ASPHALT,
                    ground_y: Some(0.0),
                    heading_yaw_rad: player_yaw,
                    ..VehicleDrive6DofInput::default()
                },
                dt_s,
            );
            assert!(step.speed_kmh.is_finite() && step.rpm_norm.is_finite());
            player_yaw += step.yaw_rate_rad_s * dt_s;
            let vel_xz = drive_state.world_velocity_xz(player_yaw);
            player_pos[0] += vel_xz[0] * dt_s;
            player_pos[2] += vel_xz[1] * dt_s;

            let events =
                ai.step_hostiles_tactical(dt_ms * 4, player_pos, driving_tick % 10 < 5, |_, _| {
                    true
                });
            total_hostile_shots += events.len();

            telemetry.fps_or_tick = tick + 1;
            telemetry.particle_tick = tick + 1;
            telemetry.speed_kmh = step.speed_kmh;
            telemetry.car_gear = step.gear;
            telemetry.car_rpm_norm = step.rpm_norm;
            telemetry.player_pos = player_pos;
            telemetry.player_yaw_rad = player_yaw;

            let fp = hud_overlay_fingerprint([640, 360], &telemetry, true);
            if fp != last_fp {
                let out_dims = build_hud_overlay_texture_with_assets_into(
                    640,
                    360,
                    &telemetry,
                    Some(&assets),
                    &mut rgba_scratch,
                );
                assert_eq!(out_dims, [640, 360]);
                assert_eq!(
                    rgba_scratch.capacity(),
                    initial_cap,
                    "HUD scratch buffer capacity must stay constant (zero reallocs)"
                );
                assert_eq!(
                    rgba_scratch.as_ptr(),
                    initial_ptr,
                    "HUD scratch buffer allocation must be reused in place"
                );
                last_fp = fp;
                hud_redraws += 1;
            } else {
                dirty_skips += 1;
            }
        }
    }
    let elapsed = start.elapsed();

    assert_eq!(
        dirty_skips, 40,
        "all 40 identical idle frames must skip redraw"
    );
    assert!(
        hud_redraws >= 60,
        "accelerating vehicle must trigger HUD redraws (got {hud_redraws})"
    );
    assert!(
        drive_state.speed_mps > 5.0,
        "vehicle must accelerate during 80 driving ticks (got {} m/s)",
        drive_state.speed_mps
    );
    assert!(
        total_hostile_shots > 0,
        "tactical hostiles with clear LOS must emit return-fire events"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "120-tick headless physics + AI + HUD loop exceeded CI-safe 5s budget: {:?}",
        elapsed
    );
}

// ============================================================================
// 6. Golden-Pixel 640x360 HUD Regression Test (All 4 Quadrants + Determinism)
// ============================================================================

fn count_opaque_pixels(rgba: &[u8], width: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * width + x) as usize) * 4;
            if rgba[idx + 3] > 0 {
                count += 1;
            }
        }
    }
    count
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
fn golden_pixel_hud_640x360_quadrant_coverage_and_determinism() {
    let assets = build_synthetic_hud_assets();
    let telemetry = LiveHudTelemetry {
        health: 85,
        max_health: 100,
        in_car: true,
        passenger: false,
        speed_kmh: 62.0,
        speedometer_mph: false,
        car_gear: 3,
        car_rpm_norm: 0.58,
        player_pos: [100.0, 2.0, -50.0],
        player_yaw_rad: 0.5,
        radar_cars: vec![[125.0, -30.0]],
        traffic_blips: vec![
            RadarBlip {
                world_xz: [110.0, -25.0],
                kind: RadarBlipKind::Objective,
            },
            RadarBlip {
                world_xz: [82.0, -64.0],
                kind: RadarBlipKind::Pursuer,
            },
        ],
        objective_text: Some("Dojed do Salieriho baru".to_string()),
        objective_distance_m: Some(140.0),
        mission_label: "MISE01".to_string(),
        camera_mode_label: "CHASE",
        fps_or_tick: 120,
        police_alert: PoliceAlertKind::Wanted,
        police_tier: 2,
        police_progress: 0.65,
        weapon_label: Some("COLT 1911".to_string()),
        weapon_ammo: Some((7, 28)),
        weapon_holstered: false,
        car_health: 92.0,
        car_fuel: 0.75,
        suppress_2d_world_fx: true,
        ..LiveHudTelemetry::default()
    };

    let mut frame_a = Vec::new();
    let dims_a = build_hud_overlay_texture_with_assets_into(
        640,
        360,
        &telemetry,
        Some(&assets),
        &mut frame_a,
    );
    assert_eq!(dims_a, [640, 360]);
    assert_eq!(frame_a.len(), 640 * 360 * 4);

    let mut frame_b = Vec::new();
    let dims_b = build_hud_overlay_texture_with_assets_into(
        640,
        360,
        &telemetry,
        Some(&assets),
        &mut frame_b,
    );
    assert_eq!(dims_b, [640, 360]);

    // 1. Exact byte-for-byte deterministic reproducibility across consecutive renders.
    assert_eq!(
        frame_a, frame_b,
        "consecutive 640x360 HUD renders with identical inputs must be byte-for-byte identical"
    );
    assert_eq!(fnv1a_64(&frame_a), fnv1a_64(&frame_b));

    // 2. Non-zero rendered pixel coverage in all 4 HUD regions/quadrants:
    //    - Top-left radar ([0..160, 0..160])
    let radar_px = count_opaque_pixels(&frame_a, 640, 0, 0, 160, 160);
    assert!(
        radar_px >= 2_500,
        "top-left radar quadrant must have substantial rendered coverage (got {radar_px} px)"
    );

    //    - Top-center police icon + INDF_PROGRESS bar ([160..460, 0..100])
    let police_px = count_opaque_pixels(&frame_a, 640, 160, 0, 460, 100);
    assert!(
        police_px >= 900,
        "top-center police Tier 2 icon + progress bar must have substantial coverage (got {police_px} px)"
    );

    //    - Bottom-left authentic Mafia 1 side-by-side 51x23 health + 65x23 weapon plates ([0..260, 298..360])
    let health_plate_px = count_opaque_pixels(&frame_a, 640, 0, 298, 48, 360);
    let weapon_plate_px = count_opaque_pixels(&frame_a, 640, 48, 298, 260, 360);
    assert!(
        health_plate_px >= 350,
        "bottom-left 51x23 health plate must have substantial coverage (got {health_plate_px} px)"
    );
    assert!(
        weapon_plate_px >= 350,
        "bottom-left side-by-side 65x23 Colt 1911 weapon plate must have substantial coverage (got {weapon_plate_px} px)"
    );

    //    - Bottom-right speedometer dial ([460..640, 190..360])
    let speedo_px = count_opaque_pixels(&frame_a, 640, 460, 190, 640, 360);
    assert!(
        speedo_px >= 5_000,
        "bottom-right 2int.tga speedometer dial must have substantial coverage (got {speedo_px} px)"
    );

    // 3. Verify telemetry mutations visibly update the rendered HUD buffer.
    let mut changed = telemetry;
    changed.health = 30;
    changed.speed_kmh = 135.0;
    changed.police_tier = 3;
    let mut frame_changed = Vec::new();
    build_hud_overlay_texture_with_assets_into(
        640,
        360,
        &changed,
        Some(&assets),
        &mut frame_changed,
    );
    assert_ne!(
        frame_a, frame_changed,
        "mutated telemetry (health/speed/police tier) must visibly change rendered HUD pixels"
    );
}
