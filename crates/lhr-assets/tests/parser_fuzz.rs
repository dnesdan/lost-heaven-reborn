#![forbid(unsafe_code)]

//! Deterministic binary parser fuzz-style stress suite for `lhr-assets` (M62-C).
//!
//! Uses a deterministic `xorshift64` PRNG to feed mutated, truncated, random,
//! bit-flipped, and adversarial huge-count-header inputs into every public
//! binary parser in `lhr_assets`, verifying zero panics, zero OOM/hangs, and
//! graceful `Err(...)` handling.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use lhr_assets::{
    Installation, animation, decode_bmp, decode_bmp_original, decode_tga, klz, parse_city_cache,
    parse_font_metrics, parse_four_ds, parse_four_ds_animated_model, parse_four_ds_hierarchy,
    parse_four_ds_hierarchy_permissive, parse_four_ds_position_animation, parse_four_ds_scene,
    parse_four_ds_scene_billboards, parse_four_ds_scene_billboards_permissive,
    parse_four_ds_scene_morphs, parse_four_ds_singlemorph, parse_four_ds_skin,
    parse_language_font_map, parse_menu_definition, parse_raw_text_db,
    parse_scene_model_permissive, parse_scene2, parse_text_db, scene_actor_stream, script,
    script_vm, texture_source,
};

// ============================================================================
// Deterministic PRNG & Mutation Helpers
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

    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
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
        let strategy = self.next_usize(6);
        match strategy {
            // 1..=6 single-bit flips
            0 if !buf.is_empty() => {
                let flips = 1 + self.next_usize(6);
                for _ in 0..flips {
                    let idx = self.next_usize(buf.len());
                    let bit = 1u8 << self.next_usize(8);
                    buf[idx] ^= bit;
                }
            }
            // Overwrite 1..=4 random positions with boundary/interesting bytes
            1 if !buf.is_empty() => {
                const INTERESTING: [u8; 9] = [0x00, 0x01, 0x7e, 0x7f, 0x80, 0x81, 0xfe, 0xff, 0x20];
                let edits = 1 + self.next_usize(4);
                for _ in 0..edits {
                    let idx = self.next_usize(buf.len());
                    buf[idx] = INTERESTING[self.next_usize(INTERESTING.len())];
                }
            }
            // Inject extreme u32 count/length/float bits at a random offset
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
            // Truncate to a random prefix
            3 if !buf.is_empty() => {
                let cut = self.next_usize(buf.len());
                buf.truncate(cut);
            }
            // Append random trailing bytes
            4 => {
                let extra = 1 + self.next_usize(48);
                for _ in 0..extra {
                    buf.push(self.next_byte());
                }
            }
            // Splice or delete a slice in the middle
            _ => {
                if buf.len() >= 2 {
                    let start = self.next_usize(buf.len());
                    let max_span = (buf.len() - start).min(24);
                    let span = 1 + self.next_usize(max_span.max(1));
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

// ============================================================================
// Valid Synthetic Seed Fixtures
// ============================================================================

fn put_u32(buf: &mut [u8], at: usize, value: u32) {
    buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, value: f32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn push_str_u8(buf: &mut Vec<u8>, s: &str) {
    buf.push(s.len() as u8);
    buf.extend_from_slice(s.as_bytes());
}

/// Minimal valid 4DS v29 static mesh with 1 material and 1 root frame (1 triangle).
fn valid_4ds_static() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"4DS\0");
    b.extend_from_slice(&29u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 8]); // timestamp
    // 1 material
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes()); // flags
    for v in [0.5f32, 0.5, 0.5, 0.8, 0.8, 0.8, 0.0, 0.0, 0.0, 1.0] {
        push_f32(&mut b, v);
    }
    push_str_u8(&mut b, "tex.bmp");
    // 1 frame (kind=1 visual=0 standard mesh)
    b.extend_from_slice(&1u16.to_le_bytes());
    b.push(1); // kind: visual
    b.push(0); // visual: standard mesh
    b.push(0); // render_flags
    b.push(0); // logic_flags
    b.extend_from_slice(&0u16.to_le_bytes()); // parent = 0 (none)
    for v in [0.0f32, 0.0, 0.0] {
        push_f32(&mut b, v); // position
    }
    for v in [1.0f32, 1.0, 1.0] {
        push_f32(&mut b, v); // scale
    }
    for v in [1.0f32, 0.0, 0.0, 0.0] {
        push_f32(&mut b, v); // rotation_wxyz
    }
    b.push(0); // culling
    push_str_u8(&mut b, "Root");
    b.push(0); // property length
    b.extend_from_slice(&0u16.to_le_bytes()); // instance = 0
    b.push(1); // 1 LOD
    push_f32(&mut b, 0.0); // lod distance
    b.extend_from_slice(&3u16.to_le_bytes()); // 3 vertices
    for (x, y) in [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0)] {
        for v in [x, y, 0.0, 0.0, 0.0, 1.0, x, y] {
            push_f32(&mut b, v);
        }
    }
    b.push(1); // 1 face group
    b.extend_from_slice(&1u16.to_le_bytes()); // 1 triangle
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // 1-based material id
    b.push(0); // load_animation_count = 0
    b
}

/// Minimal valid 4DS v29 scene with dummy, light, joint, occluder, and sector frames.
fn valid_4ds_scene() -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"4DS\0");
    b.extend_from_slice(&29u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 8]);
    b.extend_from_slice(&0u16.to_le_bytes()); // 0 materials
    b.extend_from_slice(&4u16.to_le_bytes()); // 4 frames

    let push_common = |out: &mut Vec<u8>, kind: u8, name: &str| {
        out.push(kind);
        out.extend_from_slice(&0u16.to_le_bytes()); // parent
        for v in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            push_f32(out, v);
        }
        out.push(0); // culling
        push_str_u8(out, name);
        out.push(0); // properties
    };

    // Frame 0: dummy (kind=6)
    push_common(&mut b, 6, "Dummy0");
    b.extend_from_slice(&[0u8; 24]);

    // Frame 1: light (kind=2)
    push_common(&mut b, 2, "Light0");
    b.extend_from_slice(&[0u8; 40]);

    // Frame 2: joint (kind=10)
    push_common(&mut b, 10, "Joint0");
    b.extend_from_slice(&[0u8; 68]);

    // Frame 3: sector (kind=5) with 3 verts, 1 face, 1 portal (3 pts)
    push_common(&mut b, 5, "Sector0");
    b.extend_from_slice(&1u32.to_le_bytes()); // flags
    b.extend_from_slice(&0u32.to_le_bytes()); // group
    b.extend_from_slice(&3u32.to_le_bytes()); // vertices
    b.extend_from_slice(&1u32.to_le_bytes()); // faces
    b.extend_from_slice(&[0u8; 3 * 12]);
    b.extend_from_slice(&[0u8; 6]);
    b.extend_from_slice(&[0u8; 24]); // bounds
    b.push(1); // 1 portal
    b.push(3); // 3 points
    b.extend_from_slice(&[0u8; 28]); // prefix
    b.extend_from_slice(&[0u8; 3 * 12]);

    b.push(0); // load_animation_count
    b
}

/// Minimal valid 5DS v20 animation (flags: 2=position, 4=rotation, 8=scale).
fn valid_5ds(flags: u16) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&1u16.to_le_bytes()); // 1 track
    payload.extend_from_slice(&10u16.to_le_bytes()); // end_frame
    payload.extend_from_slice(&12u32.to_le_bytes()); // name_offset
    payload.extend_from_slice(&17u32.to_le_bytes()); // track_offset
    payload.extend_from_slice(b"Root\0");
    payload.extend_from_slice(&flags.to_le_bytes());
    payload.extend_from_slice(&0u16.to_le_bytes());
    if flags & 4 != 0 {
        payload.extend_from_slice(&2u16.to_le_bytes()); // even key count -> padding
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.extend_from_slice(&10u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes()); // alignment padding
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
            push_f32(&mut payload, v);
        }
    }
    if flags & 2 != 0 {
        payload.extend_from_slice(&2u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        payload.extend_from_slice(&10u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        for v in [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0] {
            push_f32(&mut payload, v);
        }
    }
    if flags & 8 != 0 {
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes());
        for v in [1.0f32, 1.0, 1.0] {
            push_f32(&mut payload, v);
        }
    }
    let mut out = Vec::with_capacity(18 + payload.len());
    out.extend_from_slice(b"5DS\0");
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 8]);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

/// Minimal valid GifC v5 KLZ collision file covering all 6 primitive arrays.
fn valid_klz() -> Vec<u8> {
    let mut b = vec![0u8; 40 + 104];
    b[..4].copy_from_slice(b"GifC");
    put_u32(&mut b, 4, 5);
    put_u32(&mut b, 8, 40);
    put_u32(&mut b, 12, 2);
    put_u32(&mut b, 24, 32);
    put_u32(&mut b, 28, 32);
    put_u32(&mut b, 32, 1);
    b[36] = b'f';
    for (i, n) in [0.0f32, 0.0, 10.0, 10.0, 10.0, 10.0]
        .into_iter()
        .enumerate()
    {
        put_u32(&mut b, 40 + i * 4, n.to_bits());
    }
    put_u32(&mut b, 40 + 24, 1); // width
    put_u32(&mut b, 40 + 28, 1); // length
    for (offset, count) in [
        (0x30usize, 2u32), // Triangle
        (0x40, 1),         // Aabb
        (0x38, 1),         // XtObb
        (0x58, 1),         // Cylinder
        (0x50, 1),         // Obb
        (0x48, 1),         // Sphere
    ] {
        put_u32(&mut b, 40 + offset, count);
    }
    put_u32(&mut b, 40 + 0x60, 3); // 3 world vertices
    for n in [0.0f32, 10.0, 0.0, 10.0] {
        push_f32(&mut b, n);
    }
    b.extend_from_slice(&[1, 2, 3, 4]); // separator
    for kind in klz::PrimitiveKind::ALL {
        let count = if kind == klz::PrimitiveKind::Triangle {
            2
        } else {
            1
        };
        for index in 0..count {
            let start = b.len();
            b.resize(start + kind.stride(), 0);
            b[start] = if kind == klz::PrimitiveKind::Triangle {
                3
            } else {
                kind.tag()
            };
            if kind == klz::PrimitiveKind::Triangle {
                for i in 0..3 {
                    let link = if i == 0 && index == 0 { 0x7fff } else { 0 };
                    put_u32(&mut b, start + 4 + i * 4, (link << 16) | i as u32);
                }
            }
        }
    }
    for n in 0..9 {
        push_f32(&mut b, n as f32);
    }
    b.extend_from_slice(&[5, 6, 7, 8]); // cell separator
    let start = b.len();
    b.resize(start + 16, 0);
    put_u32(&mut b, start, 2); // 2 refs
    for packed in [0u32, 0x8100_0000] {
        b.extend_from_slice(&packed.to_le_bytes());
    }
    b.extend_from_slice(&[1, 2, 0, 0]); // flags + alignment padding
    b
}

fn chunk_u16_u32(kind: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + payload.len());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&((payload.len() + 6) as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn valid_city_cache() -> Vec<u8> {
    let mut obj = Vec::new();
    let name = b"prop.i3d";
    obj.extend_from_slice(&(name.len() as u32).to_le_bytes());
    obj.extend_from_slice(name);
    for v in [1.0f32, 2.0, 3.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0] {
        push_f32(&mut obj, v);
    }
    obj.extend_from_slice(&0u32.to_le_bytes());
    for v in [1.0f32, 1.0, 1.0] {
        push_f32(&mut obj, v);
    }
    let mut part = Vec::new();
    let part_name = b"district";
    part.extend_from_slice(&(part_name.len() as u32).to_le_bytes());
    part.extend_from_slice(part_name);
    part.extend_from_slice(&[0u8; 19 * 4]);
    part.extend_from_slice(&chunk_u16_u32(2000, &obj));
    let mut root = 1u32.to_le_bytes().to_vec();
    root.extend_from_slice(&chunk_u16_u32(1000, &part));
    chunk_u16_u32(500, &root)
}

fn valid_scene2() -> Vec<u8> {
    let mut pos = Vec::new();
    for v in [1.0f32, 2.0, 3.0] {
        push_f32(&mut pos, v);
    }
    let fields = [
        chunk_u16_u32(0x10, b"synthetic\0"),
        chunk_u16_u32(0x2012, b"prop.i3d\0"),
        chunk_u16_u32(0x20, &pos),
        chunk_u16_u32(0x4020, &chunk_u16_u32(0x10, b"Primary\0")),
    ]
    .concat();
    let mut program = vec![0u8];
    program.extend_from_slice(&4u32.to_le_bytes());
    program.extend_from_slice(b"init");
    program.extend_from_slice(&4u32.to_le_bytes());
    program.extend_from_slice(b"end\n");
    let body = [
        chunk_u16_u32(0x4000, &chunk_u16_u32(0x4010, &fields)),
        chunk_u16_u32(0xae50, &chunk_u16_u32(0xae51, &program)),
    ]
    .concat();
    chunk_u16_u32(0x4c53, &body)
}

fn valid_menu_def() -> Vec<u8> {
    let mut b = b"Menu".to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&99u32.to_le_bytes());
    b.extend_from_slice(b"ttub");
    for f in [10.0f32, 20.0, 200.0, 30.0] {
        push_f32(&mut b, f);
    }
    b.extend_from_slice(&102u32.to_le_bytes());
    b.extend_from_slice(&0x00ff_00b1u32.to_le_bytes());
    b
}

fn valid_textdb() -> Vec<u8> {
    let mut b = vec![0u8; 24];
    put_u32(&mut b, 0, 2);
    put_u32(&mut b, 4, 0x1234_5678);
    put_u32(&mut b, 8, 101);
    put_u32(&mut b, 12, 24);
    put_u32(&mut b, 16, 102);
    put_u32(&mut b, 20, 29);
    b.extend_from_slice(b"Test\0Ahoj\0");
    b
}

fn valid_gfnt() -> Vec<u8> {
    let mut b = vec![0u8; 28 + 256 * 16];
    b[..4].copy_from_slice(b"GFnt");
    for (idx, val) in [1.0f32, 1.0, 0.2, 0.1, 0.25].into_iter().enumerate() {
        put_u32(&mut b, 8 + idx * 4, val.to_bits());
    }
    b
}

fn valid_lang_map() -> Vec<u8> {
    let mut b = vec![0u8; 56 + 256 * 2];
    b[..6].copy_from_slice(b"Langcz");
    b[8..14].copy_from_slice(b"Czech\0");
    b[40..45].copy_from_slice(b"_lat\0");
    for i in 0u16..256 {
        let p = 56 + (i as usize) * 2;
        b[p..p + 2].copy_from_slice(&i.to_le_bytes());
    }
    b
}

// ============================================================================
// Synthetic ISD0 (.dta) Archive Builder (key for A2.DTA)
// ============================================================================

const A2_DTA_KEY: (u32, u32) = (0x82a1_c97b, 0x2d50_85d4);

fn dta_xor(bytes: &mut [u8], key: (u32, u32)) {
    let key_bytes = ((u64::from(key.0) << 32) | u64::from(key.1)).to_le_bytes();
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte ^= key_bytes[i % 8];
    }
}

fn build_synthetic_dta(entries: &[(&[u8], &[u8], u32)], key: (u32, u32)) -> Vec<u8> {
    let mut out = vec![0u8; 20];
    out[..4].copy_from_slice(b"ISD0");
    let mut rows = Vec::new();
    for &(name, block_payload, uncompressed_size) in entries {
        let start = out.len() as u32;
        let data = start + 32 + name.len() as u32 + 1;
        let encoded_size = 4 + block_payload.len();
        let mut header = [0u8; 32];
        put_u32(&mut header, 0, data - start + encoded_size as u32);
        put_u32(&mut header, 4, 32);
        put_u32(&mut header, 16, uncompressed_size);
        put_u32(&mut header, 20, 1); // 1 block
        put_u32(&mut header, 24, 0x8000 | (name.len() as u32 + 1));
        dta_xor(&mut header, key);
        out.extend_from_slice(&header);

        let mut name_buf = name.to_vec();
        name_buf.push(0);
        dta_xor(&mut name_buf, key);
        out.extend_from_slice(&name_buf);

        out.extend_from_slice(&(block_payload.len() as u32).to_le_bytes());
        let mut block = block_payload.to_vec();
        dta_xor(&mut block, key);
        out.extend_from_slice(&block);

        let upper = name.to_ascii_uppercase();
        let hash = ((upper.len() as u32) << 16)
            | u32::from(
                upper
                    .iter()
                    .fold(0u16, |a, &b| a.wrapping_add(u16::from(b))),
            );
        let mut row = [0u8; 28];
        put_u32(&mut row, 0, hash);
        put_u32(&mut row, 4, start);
        put_u32(&mut row, 8, data);
        let suffix = &upper[upper.len().saturating_sub(16)..];
        row[12..12 + suffix.len()].copy_from_slice(suffix);
        rows.push(row);
    }
    rows.sort_by_key(|row| u32::from_le_bytes(row[..4].try_into().unwrap()));
    let table_offset = out.len() as u32;
    let mut index: Vec<u8> = rows.into_iter().flatten().collect();
    dta_xor(&mut index, key);
    out.extend_from_slice(&index);

    let mut hdr = Vec::with_capacity(16);
    for value in [
        entries.len() as u32,
        table_offset,
        (entries.len() * 28) as u32,
        0,
    ] {
        hdr.extend_from_slice(&value.to_le_bytes());
    }
    dta_xor(&mut hdr, key);
    out[4..20].copy_from_slice(&hdr);
    out
}

static TMP_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lhr-assets-fuzz-{tag}-{}-{seq}",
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

// ============================================================================
// 1. .4ds Static, Scene, Hierarchy, Skin, Morph & Permissive Parsers
// ============================================================================

#[test]
fn fuzz_four_ds_all_public_parsers() {
    let static_seed = valid_4ds_static();
    let scene_seed = valid_4ds_scene();
    let anim_seed = valid_5ds(2);
    assert!(parse_four_ds(&static_seed).is_ok());
    assert!(parse_four_ds_scene(&scene_seed).is_ok());
    assert!(parse_scene_model_permissive(&scene_seed).is_ok());

    let run_all = |data: &[u8], anim: &[u8]| {
        let _ = parse_four_ds(data);
        let _ = parse_four_ds_scene(data);
        let _ = parse_scene_model_permissive(data);
        let _ = parse_four_ds_scene_billboards(data);
        let _ = parse_four_ds_scene_billboards_permissive(data);
        let _ = parse_four_ds_scene_morphs(data);
        let _ = parse_four_ds_hierarchy(data);
        let _ = parse_four_ds_hierarchy_permissive(data);
        let _ = parse_four_ds_skin(data);
        let _ = parse_four_ds_singlemorph(data);
        let _ = parse_four_ds_animated_model(data);
        let _ = parse_four_ds_position_animation(data, anim);
    };

    // Every truncated prefix of static & scene seeds must return Err cleanly.
    for cut in 0..static_seed.len() {
        assert!(parse_four_ds(&static_seed[..cut]).is_err());
        assert!(parse_four_ds_scene(&static_seed[..cut]).is_err());
        assert!(parse_scene_model_permissive(&static_seed[..cut]).is_err());
    }
    for cut in 0..scene_seed.len() {
        assert!(parse_four_ds_scene(&scene_seed[..cut]).is_err());
        assert!(parse_four_ds_hierarchy_permissive(&scene_seed[..cut]).is_err());
    }

    // Adversarial huge-count headers (huge material count, huge frame count,
    // huge vertex/face/sector/occluder/mirror/morph counts) -> zero OOM, all Err.
    let mut huge_materials = b"4DS\0".to_vec();
    huge_materials.extend_from_slice(&29u16.to_le_bytes());
    huge_materials.extend_from_slice(&[0u8; 8]);
    huge_materials.extend_from_slice(&u16::MAX.to_le_bytes());
    assert!(parse_four_ds(&huge_materials).is_err());
    assert!(parse_scene_model_permissive(&huge_materials).is_err());

    let mut huge_frames = b"4DS\0".to_vec();
    huge_frames.extend_from_slice(&29u16.to_le_bytes());
    huge_frames.extend_from_slice(&[0u8; 8]);
    huge_frames.extend_from_slice(&0u16.to_le_bytes());
    huge_frames.extend_from_slice(&u16::MAX.to_le_bytes());
    assert!(parse_four_ds(&huge_frames).is_err());
    assert!(parse_four_ds_hierarchy_permissive(&huge_frames).is_err());

    // Huge sector vertex/face counts inside a scene frame.
    let mut huge_sector = b"4DS\0".to_vec();
    huge_sector.extend_from_slice(&29u16.to_le_bytes());
    huge_sector.extend_from_slice(&[0u8; 8]);
    huge_sector.extend_from_slice(&0u16.to_le_bytes());
    huge_sector.extend_from_slice(&1u16.to_le_bytes());
    huge_sector.push(5); // sector
    huge_sector.extend_from_slice(&0u16.to_le_bytes());
    for v in [0.0f32, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
        push_f32(&mut huge_sector, v);
    }
    huge_sector.push(0);
    push_str_u8(&mut huge_sector, "S");
    huge_sector.push(0);
    huge_sector.extend_from_slice(&0u32.to_le_bytes());
    huge_sector.extend_from_slice(&0u32.to_le_bytes());
    huge_sector.extend_from_slice(&u32::MAX.to_le_bytes()); // huge verts
    huge_sector.extend_from_slice(&u32::MAX.to_le_bytes()); // huge faces
    assert!(parse_four_ds_scene(&huge_sector).is_err());
    assert!(parse_scene_model_permissive(&huge_sector).is_err());

    // 450 deterministic PRNG mutations + random payloads.
    let mut rng = XorShift64::new(0x4d53_3444_5300_0001);
    for i in 0..450 {
        let candidate = match i % 3 {
            0 => rng.mutate(&static_seed),
            1 => rng.mutate(&scene_seed),
            _ => rng.random_bytes(512),
        };
        let anim_mut = if i % 4 == 0 {
            rng.mutate(&anim_seed)
        } else {
            anim_seed.clone()
        };
        run_all(&candidate, &anim_mut);
    }
}

// ============================================================================
// 2. .5ds Animation Parser & Channel Samplers
// ============================================================================

#[test]
fn fuzz_five_ds_animation_parsers() {
    let seed_pos = valid_5ds(2);
    let seed_all = valid_5ds(2 | 4 | 8);
    assert!(animation::parse_5ds(&seed_pos).is_ok());
    assert!(animation::parse_5ds(&seed_all).is_ok());
    assert!(animation::read_5ds_track(&seed_all, 0).is_ok());

    for cut in 0..seed_all.len() {
        assert!(animation::parse_5ds(&seed_all[..cut]).is_err());
        assert!(animation::read_5ds_track(&seed_all[..cut], 0).is_err());
    }

    // Adversarial huge track count & huge payload length headers -> Err without OOM.
    for (payload_len, track_count) in [(u32::MAX, 1u16), (12u32, u16::MAX), (0x7fff_ffff, u16::MAX)]
    {
        let mut bad = b"5DS\0".to_vec();
        bad.extend_from_slice(&20u16.to_le_bytes());
        bad.extend_from_slice(&[0u8; 8]);
        bad.extend_from_slice(&payload_len.to_le_bytes());
        bad.extend_from_slice(&track_count.to_le_bytes());
        bad.extend_from_slice(&10u16.to_le_bytes());
        bad.extend_from_slice(&[0u8; 8]);
        assert!(animation::parse_5ds(&bad).is_err());
        assert!(animation::read_5ds_track(&bad, 0).is_err());
    }

    let mut rng = XorShift64::new(0x4d53_3544_5300_0002);
    for i in 0..500 {
        let candidate = match i % 3 {
            0 => rng.mutate(&seed_pos),
            1 => rng.mutate(&seed_all),
            _ => rng.random_bytes(512),
        };
        if let Ok(set) = animation::parse_5ds(&candidate) {
            for track in &set.tracks {
                if let Some(ref pos) = track.position {
                    let _ = pos.storage_bytes();
                    let _ = pos.sample_position_channel(0);
                    let _ = pos.sample_position_channel(set.duration_ms());
                    let _ = pos.sample_position_channel(u32::MAX);
                }
                if let Some(ref scale) = track.scale {
                    let _ = scale.storage_bytes();
                    let _ = scale.sample_scale_channel(0);
                    let _ = scale.sample_scale_channel(u32::MAX);
                }
                if let Some(ref rot) = track.rotation {
                    let _ = rot.storage_bytes();
                    let _ = rot.key_value_bits().count();
                }
            }
        }
        let _ = animation::read_5ds_track(&candidate, 0);
        let _ = animation::read_5ds_track(&candidate, 1);
        let _ = animation::read_5ds_track(&candidate, usize::MAX);
    }

    // Fuzz direct key samplers with random/unsorted/nonfinite keys.
    for _ in 0..100 {
        let len = rng.next_usize(12);
        let times: Vec<u16> = (0..len).map(|_| rng.next_u32() as u16).collect();
        let vals: Vec<[f32; 3]> = (0..len)
            .map(|_| {
                [
                    f32::from_bits(rng.next_u32()),
                    f32::from_bits(rng.next_u32()),
                    f32::from_bits(rng.next_u32()),
                ]
            })
            .collect();
        let t = rng.next_u32();
        let _ = animation::sample_position_keys(&times, &vals, t);
        let _ = animation::sample_scale_keys(&times, &vals, t);
    }
}

// ============================================================================
// 3. .klz Collision Parser
// ============================================================================

#[test]
fn fuzz_klz_collision_parser() {
    let seed = valid_klz();
    assert!(klz::parse_klz(&seed).is_ok());

    for cut in 0..seed.len() {
        assert!(klz::parse_klz(&seed[..cut]).is_err());
    }

    // Huge link_count / grid width*length / primitive counts -> Err without OOM.
    let mut huge_links = seed.clone();
    put_u32(&mut huge_links, 12, u32::MAX);
    assert!(klz::parse_klz(&huge_links).is_err());

    let mut huge_grid = seed.clone();
    put_u32(&mut huge_grid, 40 + 24, 0x0010_0000);
    put_u32(&mut huge_grid, 40 + 28, 0x0010_0000);
    assert!(klz::parse_klz(&huge_grid).is_err());

    let mut huge_tris = seed.clone();
    put_u32(&mut huge_tris, 40 + 0x30, u32::MAX);
    assert!(klz::parse_klz(&huge_tris).is_err());

    let mut rng = XorShift64::new(0x4d53_4b4c_5a00_0003);
    for i in 0..500 {
        let candidate = if i % 4 == 0 {
            rng.random_bytes(1024)
        } else {
            rng.mutate(&seed)
        };
        if let Ok(parsed) = klz::parse_klz(&candidate) {
            for kind in klz::PrimitiveKind::ALL {
                for rec in parsed.array(kind).iter().take(16) {
                    let _ = rec.properties();
                    let _ = rec.data();
                }
            }
            let _ = parsed.world_vertices.get(0);
            for cell in parsed.cells.iter().take(16) {
                for r in cell.references().take(16) {
                    let _ = parsed.record(r.primitive);
                }
            }
        }
    }
}

// ============================================================================
// 4. cache.bin & scene2.bin Parsers
// ============================================================================

#[test]
fn fuzz_city_cache_and_scene2_parsers() {
    let cache_seed = valid_city_cache();
    let scene2_seed = valid_scene2();
    assert!(parse_city_cache(&cache_seed).is_ok());
    assert!(parse_scene2(&scene2_seed).is_ok());
    assert!(scene_actor_stream::scene2_root(&scene2_seed).is_ok());

    for cut in 0..cache_seed.len() {
        assert!(parse_city_cache(&cache_seed[..cut]).is_err());
    }
    for cut in 0..scene2_seed.len() {
        assert!(parse_scene2(&scene2_seed[..cut]).is_err());
    }

    // Adversarial huge chunk lengths & deep nesting -> Err without OOM or stack overflow.
    let mut bad_cache = cache_seed.clone();
    put_u32(&mut bad_cache, 2, u32::MAX);
    assert!(parse_city_cache(&bad_cache).is_err());

    let mut deep_scene = chunk_u16_u32(0x4010, &chunk_u16_u32(0x10, b"x\0"));
    for _ in 0..64 {
        deep_scene = chunk_u16_u32(0x4000, &deep_scene);
    }
    assert!(parse_scene2(&chunk_u16_u32(0x4c53, &deep_scene)).is_err());

    let mut rng = XorShift64::new(0x4d53_4341_4348_0004);
    for i in 0..500 {
        let c_buf = if i % 4 == 0 {
            rng.random_bytes(512)
        } else {
            rng.mutate(&cache_seed)
        };
        let _ = parse_city_cache(&c_buf);

        let s_buf = if i % 4 == 0 {
            rng.random_bytes(512)
        } else {
            rng.mutate(&scene2_seed)
        };
        let _ = parse_scene2(&s_buf);
        if let Ok(root) = scene_actor_stream::scene2_root(&s_buf) {
            for chunk in root.children().take(32).flatten() {
                for nested in chunk.children().take(32) {
                    let _ = nested;
                }
            }
        }
    }
}

// ============================================================================
// 5. menu / textdb / gfnt / language_font_map Parsers
// ============================================================================

#[test]
fn fuzz_menu_textdb_gfnt_and_langmap_parsers() {
    let menu_seed = valid_menu_def();
    let textdb_seed = valid_textdb();
    let gfnt_seed = valid_gfnt();
    let lang_seed = valid_lang_map();

    assert!(parse_menu_definition(&menu_seed).is_ok());
    assert!(parse_text_db(&textdb_seed).is_ok());
    assert!(parse_raw_text_db(&textdb_seed).is_ok());
    assert!(parse_font_metrics(&gfnt_seed).is_ok());
    assert!(parse_language_font_map(&lang_seed).is_ok());

    for cut in 0..menu_seed.len() {
        assert!(parse_menu_definition(&menu_seed[..cut]).is_err());
    }
    for cut in 0..textdb_seed.len() {
        assert!(parse_text_db(&textdb_seed[..cut]).is_err());
        assert!(parse_raw_text_db(&textdb_seed[..cut]).is_err());
    }
    assert!(parse_font_metrics(&gfnt_seed[..gfnt_seed.len() - 1]).is_err());
    assert!(parse_language_font_map(&lang_seed[..lang_seed.len() - 1]).is_err());

    // Adversarial huge counts -> Err without OOM.
    let mut huge_menu = menu_seed.clone();
    put_u32(&mut huge_menu, 8, u32::MAX);
    assert!(parse_menu_definition(&huge_menu).is_err());

    let mut huge_textdb = textdb_seed.clone();
    put_u32(&mut huge_textdb, 0, u32::MAX);
    assert!(parse_text_db(&huge_textdb).is_err());
    assert!(parse_raw_text_db(&huge_textdb).is_err());

    let mut rng = XorShift64::new(0x4d53_4d45_4e55_0005);
    for i in 0..450 {
        let m_buf = if i % 4 == 0 {
            rng.random_bytes(512)
        } else {
            rng.mutate(&menu_seed)
        };
        let _ = parse_menu_definition(&m_buf);

        let t_buf = if i % 4 == 0 {
            rng.random_bytes(512)
        } else {
            rng.mutate(&textdb_seed)
        };
        let _ = parse_text_db(&t_buf);
        let _ = parse_raw_text_db(&t_buf);

        let g_buf = if i % 4 == 0 {
            rng.random_bytes(28 + 256 * 16 + 16)
        } else {
            rng.mutate(&gfnt_seed)
        };
        let _ = parse_font_metrics(&g_buf);

        let l_buf = if i % 4 == 0 {
            rng.random_bytes(56 + 256 * 2 + 16)
        } else {
            rng.mutate(&lang_seed)
        };
        let _ = parse_language_font_map(&l_buf);
    }
}

// ============================================================================
// 6. .dta Container Parser (ISD0 Header, Index Table, Entry Headers, LZ)
// ============================================================================

#[test]
fn fuzz_dta_container_parser_via_installation() {
    let dir = TempDir::new("dta");
    let a2_path = dir.0.join("a2.dta");

    // Seed 1: raw block (codec 0)
    let raw_seed = build_synthetic_dta(
        &[(b"models\\test.4ds", &[0, b'a', b'b', b'c'], 3)],
        A2_DTA_KEY,
    );
    // Seed 2: LZ-compressed block (codec 1: literal 'a', back-ref distance=1 len=3 -> "aaaa")
    let lz_seed = build_synthetic_dta(
        &[(b"models\\lz.bin", &[1, 0x40, 0x00, b'a', 0x00, 0x10], 4)],
        A2_DTA_KEY,
    );

    // Sanity-check both valid archives open and decode cleanly.
    fs::write(&a2_path, &raw_seed).expect("write raw dta");
    {
        let inst = Installation::open(&dir.0).expect("open valid raw a2.dta");
        assert_eq!(
            inst.read("models/test.4ds").expect("read raw entry"),
            b"abc"
        );
    }
    fs::write(&a2_path, &lz_seed).expect("write lz dta");
    {
        let inst = Installation::open(&dir.0).expect("open valid lz a2.dta");
        assert_eq!(inst.read("models/lz.bin").expect("read lz entry"), b"aaaa");
    }

    // Truncated prefixes of the raw DTA archive must fail cleanly.
    for cut in [0, 1, 4, 19, 20, 32, 52, raw_seed.len() - 1] {
        fs::write(&a2_path, &raw_seed[..cut]).expect("write truncated dta");
        assert!(
            Installation::open(&dir.0).is_err(),
            "truncated DTA ({cut} bytes) must be rejected"
        );
    }

    // Adversarial huge-count DTA headers (count = u32::MAX, table_size = u32::MAX, huge offset).
    for (count, offset, table_size) in [
        (u32::MAX, 20u32, u32::MAX),
        (100_001, 20, 100_001 * 28),
        (1, u32::MAX, 28),
        (1, 0, 28),
    ] {
        let mut bad = vec![0u8; 64];
        bad[..4].copy_from_slice(b"ISD0");
        let mut hdr = Vec::with_capacity(16);
        for v in [count, offset, table_size, 0] {
            hdr.extend_from_slice(&v.to_le_bytes());
        }
        dta_xor(&mut hdr, A2_DTA_KEY);
        bad[4..20].copy_from_slice(&hdr);
        fs::write(&a2_path, &bad).expect("write adversarial dta");
        assert!(
            Installation::open(&dir.0).is_err(),
            "adversarial DTA header ({count}, {offset}, {table_size}) must be rejected"
        );
    }

    // 200 deterministic mutated / random / LZ-corrupted DTA containers.
    let mut rng = XorShift64::new(0x4d53_4454_4100_0006);
    for i in 0..200 {
        let candidate = match i % 4 {
            0 => rng.mutate(&raw_seed),
            1 => rng.mutate(&lz_seed),
            2 => {
                // Valid outer container with fuzzed LZ payload bytes (tests LZ decoder bounds).
                let payload = rng.random_bytes(64);
                let mut lz_block = Vec::with_capacity(1 + payload.len());
                lz_block.push(1);
                lz_block.extend_from_slice(&payload);
                let declared_size = rng.next_u32() % 4096;
                build_synthetic_dta(
                    &[(b"models\\fuzz.bin", &lz_block, declared_size)],
                    A2_DTA_KEY,
                )
            }
            _ => rng.random_bytes(256),
        };
        fs::write(&a2_path, &candidate).expect("write fuzzed dta");
        if let Ok(inst) = Installation::open(&dir.0) {
            let _ = inst.read("models/test.4ds");
            let _ = inst.read("models/lz.bin");
            let _ = inst.read("models/fuzz.bin");
            let _ = inst.read_optional("models/nonexistent.4ds");
            let _ = inst.asset_paths("models");
        }
    }
}

// ============================================================================
// 7. Image (TGA/BMP) & Script Text/VM Parsers
// ============================================================================

#[test]
fn fuzz_tga_bmp_and_script_parsers() {
    let mut tga_seed = vec![0u8; 18];
    tga_seed[2] = 2;
    tga_seed[12..14].copy_from_slice(&2u16.to_le_bytes());
    tga_seed[14..16].copy_from_slice(&2u16.to_le_bytes());
    tga_seed[16] = 32;
    tga_seed[17] = 0x20;
    tga_seed.extend_from_slice(&[0xff; 16]);
    assert!(decode_tga(&tga_seed).is_ok());

    let mut bmp_seed = vec![0u8; 54 + 16];
    bmp_seed[..2].copy_from_slice(b"BM");
    put_u32(&mut bmp_seed, 2, 70);
    put_u32(&mut bmp_seed, 10, 54);
    put_u32(&mut bmp_seed, 14, 40);
    put_u32(&mut bmp_seed, 18, 2);
    put_u32(&mut bmp_seed, 22, 2);
    bmp_seed[26..28].copy_from_slice(&1u16.to_le_bytes());
    bmp_seed[28..30].copy_from_slice(&24u16.to_le_bytes());
    assert!(decode_bmp(&bmp_seed).is_ok());
    assert!(decode_bmp_original(&bmp_seed).is_ok());

    // Huge dimensions in TGA & BMP headers -> Err without OOM.
    let mut huge_tga = tga_seed.clone();
    huge_tga[12..14].copy_from_slice(&u16::MAX.to_le_bytes());
    huge_tga[14..16].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(decode_tga(&huge_tga).is_err());
    assert!(texture_source::decode_texture_image(&huge_tga).is_err());

    let mut huge_bmp = bmp_seed.clone();
    put_u32(&mut huge_bmp, 18, 0x0fff_ffff);
    put_u32(&mut huge_bmp, 22, 0x0fff_ffff);
    assert!(decode_bmp(&huge_bmp).is_err());
    assert!(decode_bmp_original(&huge_bmp).is_err());
    assert!(texture_source::decode_texture_image(&huge_bmp).is_err());

    let mut rng = XorShift64::new(0x4d53_494d_4700_0007);
    for i in 0..350 {
        let img = match i % 3 {
            0 => rng.mutate(&tga_seed),
            1 => rng.mutate(&bmp_seed),
            _ => rng.random_bytes(256),
        };
        let _ = decode_tga(&img);
        let _ = decode_bmp(&img);
        let _ = decode_bmp_original(&img);
        let _ = texture_source::inspect_texture_image(&img);
        let _ = texture_source::decode_texture_image(&img);

        let raw_script = rng.random_bytes(256);
        let text: String = raw_script.iter().map(|&b| char::from(b & 0x7f)).collect();
        let _ = script::parse_script(&text);
        if let Ok(mut vm) = script_vm::ControlVm::new(&text) {
            let _ = vm.tick(100, 64);
        }
    }
}
