#![forbid(unsafe_code)]
//! Real video playback (`PlayLogo` `GAME 0x55d460` / `IShow`).
//!
//! Provides:
//! - Startup logo & intro video definitions matching `game/Main.cpp:1199-1203`.
//! - Exact `PlayLogo` letterbox & multi-monitor rectangle calculation (`game/tools.cpp:85-100`).
//! - Case-insensitive video path resolution (`.avi` -> `.bik` -> `.mp4`) with traversal rejection.
//! - Pure-Rust uncompressed RIFF/AVI (`BI_RGB` 24-bit / 32-bit) decoding with `ffprobe`/`ffmpeg`
//!   fallback for `.bik`, compressed `.avi`, `.mp4`, etc.
//! - Letterboxed RGBA8 blitting onto an opaque black canvas for DX12 upload or PNG capture.
//! - Frame-timed playback state with pause, finish, and user skip support.

use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

use crate::runtime_audio::DeviceAudioOutput;

/// Startup logo sequence from `game/Main.cpp:1199-1203`.
pub const STARTUP_LOGO_VIDEOS: [(&str, f32, f32); 3] = [
    ("logo1", 800.0, 600.0),
    ("logo3", 800.0, 600.0),
    ("logo2", 704.0, 400.0),
];

/// Intro video dimensions.
pub const INTRO_VIDEO: (&str, f32, f32) = ("intro", 800.0, 440.0);

/// Maximum supported decoded video width.
pub const MAX_VIDEO_WIDTH: u32 = 1920;

/// Maximum supported decoded video height.
pub const MAX_VIDEO_HEIGHT: u32 = 1080;

/// Default hard upper bound on in-memory decoded frames.
pub const MAX_DECODED_FRAMES: usize = 600;

/// Maximum total RGBA8 decoded frame buffer budget in bytes (256 MiB).
pub const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;

/// Maximum file size read into memory for the pure-Rust uncompressed AVI path (128 MiB).
pub const MAX_AVI_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Canonical decoded video audio sample rate in Hz (44.1 kHz stereo interleaved `f32`).
pub const VIDEO_AUDIO_SAMPLE_RATE: u32 = 44_100;

/// Canonical decoded video audio channel count (stereo).
pub const VIDEO_AUDIO_CHANNELS: usize = 2;

/// Maximum decoded audio track length in interleaved `f32` samples (10 minutes @ 44.1 kHz stereo).
pub const MAX_VIDEO_AUDIO_SAMPLES: usize =
    VIDEO_AUDIO_SAMPLE_RATE as usize * VIDEO_AUDIO_CHANNELS * 600;

const VIDEO_AUDIO_CHUNK_FRAMES: usize = 4_410;
const VIDEO_AUDIO_TARGET_QUEUED_FRAMES: usize = 22_050;
/// Bounded channel capacity for background FMV audio streaming:
/// 30 chunks × 0.1 s = ~3.0 seconds (~1.06 MiB peak RAM instead of 423 MiB).
const VIDEO_AUDIO_STREAM_CHANNEL_CHUNKS: usize = 30;
const MAX_VIDEO_ADVANCE_DT_MS: u32 = 250;
const MAX_VIDEO_SKIPPED_FRAMES_PER_TICK: usize = 8;
/// Deadband in milliseconds where tiny audio-callback jitter does not nudge video pacing.
const AV_SYNC_DEADBAND_MS: f64 = 15.0;
/// Maximum single-tick audio-clock correction in milliseconds for gentle A/V locking.
const AV_SYNC_MAX_CORRECTION_MS: f64 = 80.0;

/// Video presentation rectangle matching Mafia's `IShow::SetRect` (`IShow.cpp:784-785`,
/// `tools.cpp:85-100`).
///
/// Note: in `IShow`, `left` and `top` are the destination origin `(x, y)` in screen pixels,
/// while `right` and `bottom` store the destination `width` and `height` in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VideoRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl VideoRect {
    /// Destination width in pixels (`right` in `IShow::SetRect`).
    #[must_use]
    pub const fn width(self) -> i32 {
        self.right
    }

    /// Destination height in pixels (`bottom` in `IShow::SetRect`).
    #[must_use]
    pub const fn height(self) -> i32 {
        self.bottom
    }

    /// Returns `true` if the rectangle has zero or negative area.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.right <= 0 || self.bottom <= 0
    }
}

/// Computes the `PlayLogo` (`GAME 0x55d460`, `tools.cpp:85-100`) letterbox and multi-monitor
/// presentation rectangle, clamped safely to screen bounds for rendering.
///
/// Reference (`tools.cpp:85-100`):
/// ```cpp
/// int band = (int)(scrn_sy * (1.0f - sy / sx * (4.0f / 3.0f)));
/// rc.left = 0; rc.right = scrn_sx; rc.top = band / 2; rc.bottom = scrn_sy - band;
/// if (scrn_sx > scrn_sy * 6 / 3) { rc.left = 0; rc.right = scrn_sx / 2; }
/// if (scrn_sx > scrn_sy * 9 / 3) { rc.left = scrn_sx / 3; rc.right = scrn_sx / 3; }
/// ```
#[must_use]
pub fn compute_play_logo_rect(scrn_sx: u32, scrn_sy: u32, sx: f32, sy: f32) -> VideoRect {
    if scrn_sx == 0 || scrn_sy == 0 {
        return VideoRect::default();
    }

    let scrn_w = scrn_sx.min(i32::MAX as u32) as i32;
    let scrn_h = scrn_sy.min(i32::MAX as u32) as i32;

    let band = if sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0 {
        let ratio = (sy / sx) * (4.0_f32 / 3.0_f32);
        let factor = 1.0_f32 - ratio;
        let raw_band = ((scrn_h as f32) * factor).trunc();
        if raw_band.is_finite() {
            (raw_band as i64).clamp(0, i64::from(scrn_h)) as i32
        } else {
            0
        }
    } else {
        0
    };

    let mut left = 0_i32;
    let mut right = scrn_w;
    let top = (band / 2).clamp(0, scrn_h);
    let bottom = (scrn_h - band).clamp(0, scrn_h - top);

    let sx64 = i64::from(scrn_w);
    let sy64 = i64::from(scrn_h);

    if sx64 > (sy64 * 6) / 3 {
        left = 0;
        right = scrn_w / 2;
    }
    if sx64 > (sy64 * 9) / 3 {
        left = scrn_w / 3;
        right = scrn_w / 3;
    }

    VideoRect {
        left: left.clamp(0, scrn_w),
        top,
        right: right.clamp(0, scrn_w - left.clamp(0, scrn_w)),
        bottom,
    }
}

fn contains_path_traversal(name: &str) -> bool {
    if name.contains('\0') {
        return true;
    }
    if name.split(['/', '\\']).any(|seg| seg == "..") {
        return true;
    }
    Path::new(name)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
}

fn has_root_or_prefix(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::RootDir | Component::Prefix(_)))
}

fn find_entry_ci(dir: &Path, target_name: &str, want_dir: bool) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut matches: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        if name_str.eq_ignore_ascii_case(target_name) {
            let path = entry.path();
            if (want_dir && path.is_dir()) || (!want_dir && path.is_file()) {
                matches.push(path);
            }
        }
    }
    matches.sort();
    matches.into_iter().next()
}

/// Resolves a video path under `root`.
///
/// - Rejects empty names, null bytes, and path traversal (`..`).
/// - If `name` already has a file extension, checks the direct path (both as-is if absolute and
///   relative to `root`, plus case-insensitive lookup in `root`, `root/videos`, `root/movies` for
///   bare filenames).
/// - Otherwise searches `root`, `root/videos`, and `root/movies` case-insensitively for
///   `<name>.avi` first, then `<name>.bik`, then `<name>.mp4`.
#[must_use]
pub fn resolve_video_path(root: &Path, name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty() || contains_path_traversal(trimmed) {
        return None;
    }

    let name_path = Path::new(trimmed);
    if name_path.extension().is_some() {
        if name_path.is_absolute() {
            return name_path.is_file().then(|| name_path.to_path_buf());
        }
        if has_root_or_prefix(name_path) {
            return None;
        }
        let joined = root.join(name_path);
        if joined.is_file() {
            return Some(joined);
        }
        // For bare filenames with an extension, also try case-insensitive search in standard dirs.
        if !trimmed.contains(['/', '\\']) {
            for dir in candidate_video_dirs(root) {
                if let Some(found) = find_entry_ci(&dir, trimmed, false) {
                    return Some(found);
                }
            }
        }
        return None;
    }

    if has_root_or_prefix(name_path) {
        return None;
    }

    let stem = trimmed.strip_suffix('.').unwrap_or(trimmed);
    if stem.is_empty() {
        return None;
    }

    let dirs = candidate_video_dirs(root);
    // Preserve PlayLogo preference: .avi before .bik (then .mp4 host convenience).
    for ext in ["avi", "bik", "mp4"] {
        let candidate_name = format!("{stem}.{ext}");
        if stem.contains(['/', '\\']) {
            let rel = root.join(&candidate_name);
            if rel.is_file() {
                return Some(rel);
            }
            if let (Some(parent), Some(file_name)) = (rel.parent(), rel.file_name()) {
                if let Some(file_str) = file_name.to_str() {
                    if let Some(found) = find_entry_ci(parent, file_str, false) {
                        return Some(found);
                    }
                }
            }
        } else {
            for dir in &dirs {
                if let Some(found) = find_entry_ci(dir, &candidate_name, false) {
                    return Some(found);
                }
            }
        }
    }

    None
}

fn candidate_video_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(3);
    if root.is_dir() {
        dirs.push(root.to_path_buf());
    }
    for sub in ["videos", "movies"] {
        let exact = root.join(sub);
        if exact.is_dir() {
            dirs.push(exact);
        } else if let Some(ci_dir) = find_entry_ci(root, sub, true) {
            dirs.push(ci_dir);
        }
    }
    dirs
}

/// Decoded in-memory video frames in tightly packed RGBA8 format (`width * height * 4` bytes each)
/// plus an optional interleaved 44.1 kHz stereo `f32` audio track.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedVideo {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub frames_rgba: Vec<Vec<u8>>,
    /// Interleaved 44.1 kHz stereo `f32` PCM samples, empty when no audio track or `ffmpeg` absent.
    pub audio_pcm: Vec<f32>,
}

/// Decodes a video file into RGBA8 frames, bounded by `max_frames` (clamped to
/// [`MAX_DECODED_FRAMES`]) and [`MAX_VIDEO_WIDTH`] x [`MAX_VIDEO_HEIGHT`].
///
/// Strategy:
/// 1. Tries the built-in pure-Rust uncompressed RIFF/AVI (`BI_RGB` 24-bit/32-bit `00db`/`00dc`)
///    decoder first so uncompressed `.avi` files work with zero external dependencies.
/// 2. Falls back to `ffprobe` + `ffmpeg` on `PATH` for `.bik`, compressed `.avi`, `.mp4`, etc.
pub fn decode_video_file(path: &Path, max_frames: usize) -> Result<DecodedVideo, String> {
    let effective_max_frames = max_frames.min(MAX_DECODED_FRAMES);
    if effective_max_frames == 0 {
        return Err("max_frames must be greater than 0".to_string());
    }
    if !path.is_file() {
        return Err(format!("video file does not exist: {}", path.display()));
    }

    let mut header = [0_u8; 12];
    let is_avi_riff = fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok()
        && &header[0..4] == b"RIFF"
        && &header[8..12] == b"AVI ";

    let avi_err = if is_avi_riff {
        let file_len = fs::metadata(path).map(|m| m.len()).unwrap_or(u64::MAX);
        if file_len <= MAX_AVI_FILE_BYTES {
            let bytes = fs::read(path)
                .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
            let result = decode_uncompressed_avi(&bytes, effective_max_frames);
            drop(bytes);
            match result {
                Ok(decoded) => return Ok(decoded),
                Err(err) => Some(err),
            }
        } else {
            Some(format!(
                "AVI file size {file_len} exceeds native in-memory cap {MAX_AVI_FILE_BYTES}"
            ))
        }
    } else {
        None
    };

    decode_via_ffmpeg(path, effective_max_frames).map_err(|ffmpeg_err| match avi_err {
        Some(err) => format!("AVI decode failed ({err}); ffmpeg fallback failed ({ffmpeg_err})"),
        None => ffmpeg_err,
    })
}

#[derive(Debug, Default)]
struct AviHeaderInfo {
    width: u32,
    height: u32,
    top_down: bool,
    bit_count: u16,
    compression: u32,
    has_video_format: bool,
    video_stream_index: Option<u32>,
    fps: Option<f32>,
    avih_fps: Option<f32>,
}

fn read_u16_le(data: &[u8], offset: usize) -> Option<u16> {
    let slice = data.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let slice = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32_le(data: &[u8], offset: usize) -> Option<i32> {
    let slice = data.get(offset..offset + 4)?;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn parse_strl_chunks(data: &[u8], stream_index: u32, info: &mut AviHeaderInfo) {
    let mut pos = 0_usize;
    let mut is_video_stream = false;

    while pos + 8 <= data.len() {
        let fourcc = &data[pos..pos + 4];
        let size = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(data.len());
        let payload = &data[pos..end];

        if fourcc == b"strh" && payload.len() >= 28 {
            if &payload[0..4] == b"vids" {
                is_video_stream = true;
                if info.video_stream_index.is_none() {
                    info.video_stream_index = Some(stream_index);
                }
                let scale = read_u32_le(payload, 20).unwrap_or(0);
                let rate = read_u32_le(payload, 24).unwrap_or(0);
                if scale > 0 && rate > 0 {
                    let fps = (rate as f32) / (scale as f32);
                    if fps.is_finite() && fps > 0.0 {
                        info.fps = Some(fps);
                    }
                }
            }
        } else if fourcc == b"strf" && is_video_stream && payload.len() >= 40 {
            let bi_width = read_i32_le(payload, 4).unwrap_or(0);
            let bi_height = read_i32_le(payload, 8).unwrap_or(0);
            let bi_bit_count = read_u16_le(payload, 14).unwrap_or(0);
            let bi_compression = read_u32_le(payload, 16).unwrap_or(u32::MAX);
            if bi_width > 0 && bi_height != 0 {
                info.width = bi_width as u32;
                info.top_down = bi_height < 0;
                info.height = bi_height.unsigned_abs();
                info.bit_count = bi_bit_count;
                info.compression = bi_compression;
                info.has_video_format = true;
            }
        }

        pos = end.saturating_add(size & 1);
    }
}

fn parse_hdrl_chunks(data: &[u8], info: &mut AviHeaderInfo) {
    let mut pos = 0_usize;
    let mut stream_index = 0_u32;

    while pos + 8 <= data.len() {
        let fourcc = &data[pos..pos + 4];
        let size = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(data.len());
        let payload = &data[pos..end];

        if fourcc == b"avih" && payload.len() >= 40 {
            let microsec_per_frame = read_u32_le(payload, 0).unwrap_or(0);
            if microsec_per_frame > 0 {
                let fps = 1_000_000.0_f32 / (microsec_per_frame as f32);
                if fps.is_finite() && fps > 0.0 {
                    info.avih_fps = Some(fps);
                }
            }
            if !info.has_video_format {
                info.width = read_u32_le(payload, 32).unwrap_or(0);
                info.height = read_u32_le(payload, 36).unwrap_or(0);
            }
        } else if fourcc == b"LIST" && payload.len() >= 4 && &payload[0..4] == b"strl" {
            parse_strl_chunks(&payload[4..], stream_index, info);
            stream_index = stream_index.saturating_add(1);
        }

        pos = end.saturating_add(size & 1);
    }
}

fn is_matching_video_chunk(fourcc: &[u8], expected_stream: u32) -> bool {
    if fourcc.len() != 4 {
        return false;
    }
    let kind = &fourcc[2..4];
    if kind != b"db" && kind != b"dc" {
        return false;
    }
    let d0 = fourcc[0];
    let d1 = fourcc[1];
    if !d0.is_ascii_digit() || !d1.is_ascii_digit() {
        return false;
    }
    let stream_idx = u32::from(d0 - b'0') * 10 + u32::from(d1 - b'0');
    stream_idx == expected_stream
}

fn decode_avi_dib_frame(
    payload: &[u8],
    width: u32,
    height: u32,
    bit_count: u16,
    top_down: bool,
) -> Result<Vec<u8>, String> {
    let w = width as usize;
    let h = height as usize;
    let mut rgba = vec![
        0_u8;
        w.checked_mul(h)
            .and_then(|v| v.checked_mul(4))
            .ok_or("frame size overflow")?
    ];

    match bit_count {
        24 => {
            let row_bytes = w.checked_mul(3).ok_or("row stride overflow")?;
            let stride = row_bytes.div_ceil(4) * 4;
            let needed = stride.checked_mul(h).ok_or("frame buffer overflow")?;
            if payload.len() < needed {
                return Err(format!(
                    "truncated 24-bit AVI frame: got {} bytes, need {}",
                    payload.len(),
                    needed
                ));
            }
            for y in 0..h {
                let src_y = if top_down { y } else { h - 1 - y };
                let src_row = &payload[src_y * stride..src_y * stride + row_bytes];
                let dst_row = &mut rgba[y * w * 4..(y + 1) * w * 4];
                for x in 0..w {
                    let s = x * 3;
                    let d = x * 4;
                    dst_row[d] = src_row[s + 2];
                    dst_row[d + 1] = src_row[s + 1];
                    dst_row[d + 2] = src_row[s];
                    dst_row[d + 3] = 255;
                }
            }
            Ok(rgba)
        }
        32 => {
            let stride = w.checked_mul(4).ok_or("row stride overflow")?;
            let needed = stride.checked_mul(h).ok_or("frame buffer overflow")?;
            if payload.len() < needed {
                return Err(format!(
                    "truncated 32-bit AVI frame: got {} bytes, need {}",
                    payload.len(),
                    needed
                ));
            }
            // In 32-bit BI_RGB DIBs, the 4th byte is often reserved (0 = BGRX).
            let has_nonzero_alpha = payload[..needed]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[3] != 0);
            for y in 0..h {
                let src_y = if top_down { y } else { h - 1 - y };
                let src_row = &payload[src_y * stride..(src_y + 1) * stride];
                let dst_row = &mut rgba[y * w * 4..(y + 1) * w * 4];
                for x in 0..w {
                    let s = x * 4;
                    dst_row[s] = src_row[s + 2];
                    dst_row[s + 1] = src_row[s + 1];
                    dst_row[s + 2] = src_row[s];
                    dst_row[s + 3] = if has_nonzero_alpha {
                        src_row[s + 3]
                    } else {
                        255
                    };
                }
            }
            Ok(rgba)
        }
        other => Err(format!("unsupported AVI BI_RGB bit depth: {other}")),
    }
}

fn collect_movi_frames(
    data: &[u8],
    info: &AviHeaderInfo,
    expected_stream: u32,
    max_frames: usize,
    frames: &mut Vec<Vec<u8>>,
) -> Result<(), String> {
    let mut pos = 0_usize;
    while pos + 8 <= data.len() && frames.len() < max_frames {
        let fourcc = &data[pos..pos + 4];
        let size = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(data.len());
        let payload = &data[pos..end];

        if fourcc == b"LIST" && payload.len() >= 4 && &payload[0..4] == b"rec " {
            collect_movi_frames(&payload[4..], info, expected_stream, max_frames, frames)?;
        } else if is_matching_video_chunk(fourcc, expected_stream) && !payload.is_empty() {
            let frame = decode_avi_dib_frame(
                payload,
                info.width,
                info.height,
                info.bit_count,
                info.top_down,
            )?;
            frames.push(frame);
        }

        pos = end.saturating_add(size & 1);
    }
    Ok(())
}

fn decode_uncompressed_avi(bytes: &[u8], max_frames: usize) -> Result<DecodedVideo, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"AVI " {
        return Err("not a RIFF AVI file".to_string());
    }

    let riff_size = read_u32_le(bytes, 4).unwrap_or(0) as usize;
    let riff_end = riff_size.saturating_add(8).min(bytes.len());

    let mut info = AviHeaderInfo::default();
    let mut movi_slices: Vec<&[u8]> = Vec::new();

    let mut pos = 12_usize;
    while pos + 8 <= riff_end {
        let fourcc = &bytes[pos..pos + 4];
        let size = read_u32_le(bytes, pos + 4).unwrap_or(0) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(riff_end);
        let payload = &bytes[pos..end];

        if fourcc == b"LIST" && payload.len() >= 4 {
            match &payload[0..4] {
                b"hdrl" => parse_hdrl_chunks(&payload[4..], &mut info),
                b"movi" => movi_slices.push(&payload[4..]),
                _ => {}
            }
        }

        pos = end.saturating_add(size & 1);
    }

    if !info.has_video_format {
        return Err("AVI missing video stream format (strf)".to_string());
    }
    if info.compression != 0 {
        return Err(format!(
            "AVI uses compressed FourCC 0x{:08x}; only BI_RGB (0) is supported natively",
            info.compression
        ));
    }
    if info.bit_count != 24 && info.bit_count != 32 {
        return Err(format!(
            "AVI bit depth {} unsupported natively (expected 24 or 32)",
            info.bit_count
        ));
    }
    if info.width == 0 || info.height == 0 {
        return Err("AVI has zero dimensions".to_string());
    }
    if info.width > MAX_VIDEO_WIDTH || info.height > MAX_VIDEO_HEIGHT {
        return Err(format!(
            "AVI dimensions {}x{} exceed maximum {}x{}",
            info.width, info.height, MAX_VIDEO_WIDTH, MAX_VIDEO_HEIGHT
        ));
    }

    let frame_bytes = (info.width as usize)
        .checked_mul(info.height as usize)
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| "AVI frame byte size overflow".to_string())?;
    let budget_frames = MAX_DECODED_BYTES / frame_bytes;
    if budget_frames == 0 {
        return Err(format!(
            "AVI single frame ({frame_bytes} bytes) exceeds decoded budget {MAX_DECODED_BYTES}"
        ));
    }
    let capped_frames = max_frames.min(budget_frames);

    let expected_stream = info.video_stream_index.unwrap_or(0);
    let mut frames_rgba = Vec::new();
    for movi in movi_slices {
        collect_movi_frames(
            movi,
            &info,
            expected_stream,
            capped_frames,
            &mut frames_rgba,
        )?;
        if frames_rgba.len() >= capped_frames {
            break;
        }
    }

    if frames_rgba.is_empty() {
        return Err("AVI contains no decodable video frames".to_string());
    }

    let fps = info.fps.or(info.avih_fps).unwrap_or(30.0);

    Ok(DecodedVideo {
        width: info.width,
        height: info.height,
        fps,
        frames_rgba,
        audio_pcm: Vec::new(),
    })
}

fn parse_ffprobe_rate(value: &str) -> Option<f32> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f32 = num_s.trim().parse().ok()?;
        let den: f32 = den_s.trim().parse().ok()?;
        if den > 0.0 && num > 0.0 {
            let rate = num / den;
            if rate.is_finite() && rate > 0.0 {
                return Some(rate);
            }
        }
        None
    } else {
        let rate: f32 = trimmed.parse().ok()?;
        if rate.is_finite() && rate > 0.0 {
            Some(rate)
        } else {
            None
        }
    }
}

fn probe_video_via_ffprobe(path: &Path) -> Result<(u32, u32, f32), String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,r_frame_rate",
            "-of",
            "default=noprint_wrappers=1:nokey=0",
        ])
        .arg(path)
        .output()
        .map_err(|err| format!("failed to spawn ffprobe: {err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "ffprobe exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut avg_fps: Option<f32> = None;
    let mut r_fps: Option<f32> = None;

    for line in stdout.lines() {
        if let Some((key, val)) = line.split_once('=') {
            match key.trim() {
                "width" => width = val.trim().parse::<u32>().ok(),
                "height" => height = val.trim().parse::<u32>().ok(),
                "avg_frame_rate" => avg_fps = parse_ffprobe_rate(val),
                "r_frame_rate" => r_fps = parse_ffprobe_rate(val),
                _ => {}
            }
        }
    }

    let w = width.ok_or_else(|| "ffprobe did not report video width".to_string())?;
    let h = height.ok_or_else(|| "ffprobe did not report video height".to_string())?;
    if w == 0 || h == 0 {
        return Err("ffprobe reported zero video dimensions".to_string());
    }
    if w > MAX_VIDEO_WIDTH || h > MAX_VIDEO_HEIGHT {
        return Err(format!(
            "video dimensions {w}x{h} exceed maximum {MAX_VIDEO_WIDTH}x{MAX_VIDEO_HEIGHT}"
        ));
    }
    let fps = avg_fps.or(r_fps).unwrap_or(30.0);
    Ok((w, h, fps))
}

/// Decodes a video file's audio track via `ffmpeg` into interleaved 44.1 kHz stereo `f32` PCM,
/// safely capped at [`MAX_VIDEO_AUDIO_SAMPLES`] (10 minutes).
///
/// Returns an empty vector if `ffmpeg` is absent, the container has no audio stream, or decoding
/// fails.
fn decode_audio_track_via_ffmpeg(path: &Path) -> Vec<f32> {
    let mut child = match Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vn",
            "-acodec",
            "pcm_f32le",
            "-f",
            "f32le",
            "-ac",
            "2",
            "-ar",
            "44100",
            "-t",
            "600",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return Vec::new(),
    };

    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Vec::new();
    };

    let max_bytes = MAX_VIDEO_AUDIO_SAMPLES.saturating_mul(4);
    let mut raw = Vec::new();
    let read_ok = (&mut stdout)
        .take(max_bytes as u64)
        .read_to_end(&mut raw)
        .is_ok();
    drop(stdout);

    // Ensure the child process is reaped cleanly even if we hit the cap early.
    let status = match child.try_wait() {
        Ok(Some(status)) => Some(status),
        _ => {
            if raw.len() >= max_bytes {
                let _ = child.kill();
            }
            child.wait().ok()
        }
    };

    if !read_ok || raw.len() < 8 {
        return Vec::new();
    }
    if raw.len() < max_bytes && !status.is_some_and(|s| s.success()) {
        return Vec::new();
    }

    let sample_count = (raw.len() / 4).min(MAX_VIDEO_AUDIO_SAMPLES) & !1;
    let mut pcm = Vec::with_capacity(sample_count);
    for &chunk in raw[..sample_count * 4].as_chunks::<4>().0 {
        let sample = f32::from_le_bytes(chunk);
        pcm.push(if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        });
    }
    pcm
}

fn decode_via_ffmpeg(path: &Path, max_frames: usize) -> Result<DecodedVideo, String> {
    let (width, height, fps) = probe_video_via_ffprobe(path)?;
    let frame_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| "frame byte size overflow".to_string())?;
    let budget_frames = MAX_DECODED_BYTES / frame_bytes;
    if budget_frames == 0 {
        return Err(format!(
            "single frame ({frame_bytes} bytes) exceeds decoded budget {MAX_DECODED_BYTES}"
        ));
    }
    let capped_frames = max_frames.min(budget_frames);
    let frame_count_arg = capped_frames.to_string();

    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-frames:v",
            &frame_count_arg,
            "-",
        ])
        .output()
        .map_err(|err| format!("failed to spawn ffmpeg: {err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "ffmpeg exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    let frames_rgba: Vec<Vec<u8>> = output
        .stdout
        .chunks_exact(frame_bytes)
        .take(capped_frames)
        .map(|chunk| chunk.to_vec())
        .collect();

    if frames_rgba.is_empty() {
        return Err("ffmpeg produced no complete RGBA frames".to_string());
    }

    let audio_pcm = decode_audio_track_via_ffmpeg(path);

    Ok(DecodedVideo {
        width,
        height,
        fps,
        frames_rgba,
        audio_pcm,
    })
}

/// Background streaming FMV audio reader backed by a spawned `ffmpeg` `f32le`
/// stdout pipe feeding a bounded [`mpsc::sync_channel`] (~3 s of PCM chunks).
///
/// Dropping or stopping cleanly kills and reaps the `ffmpeg` child process and
/// joins the background reader thread with zero zombie processes.
struct StreamingAudioTrack {
    path: PathBuf,
    rx: Option<mpsc::Receiver<Vec<f32>>>,
    stop_flag: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Option<JoinHandle<()>>,
}

impl StreamingAudioTrack {
    fn spawn(path: PathBuf, start_ms: u64) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(VIDEO_AUDIO_STREAM_CHANNEL_CHUNKS);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        let worker_path = path.clone();
        let worker_stop = Arc::clone(&stop_flag);
        let worker_child = Arc::clone(&child_slot);

        let worker = std::thread::Builder::new()
            .name("lhr-video-audio-stream".to_string())
            .spawn(move || {
                if worker_stop.load(Ordering::Acquire) {
                    return;
                }
                let mut cmd = Command::new("ffmpeg");
                cmd.args(["-v", "error"]);
                if start_ms > 0 {
                    let ss = format!("{:.3}", start_ms as f64 / 1000.0);
                    cmd.args(["-ss", &ss]);
                }
                let mut child = match cmd
                    .args(["-i"])
                    .arg(&worker_path)
                    .args([
                        "-vn",
                        "-acodec",
                        "pcm_f32le",
                        "-f",
                        "f32le",
                        "-ac",
                        "2",
                        "-ar",
                        "44100",
                        "-",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(child) => child,
                    Err(_) => return,
                };

                let Some(mut stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                };

                // Publish child handle under lock and re-check stop_flag so stop() cannot miss it.
                let cancelled_early = {
                    if let Ok(mut guard) = worker_child.lock() {
                        if worker_stop.load(Ordering::Acquire) {
                            true
                        } else {
                            *guard = Some(child);
                            false
                        }
                    } else {
                        true
                    }
                };
                if cancelled_early {
                    drop(stdout);
                    if let Ok(mut guard) = worker_child.lock() {
                        if let Some(mut c) = guard.take() {
                            let _ = c.kill();
                            let _ = c.wait();
                        }
                    }
                    return;
                }

                let chunk_bytes = VIDEO_AUDIO_CHUNK_FRAMES * VIDEO_AUDIO_CHANNELS * 4;
                let mut raw_buf = vec![0_u8; chunk_bytes];
                let mut carry = [0_u8; 8];
                let mut carry_len = 0_usize;
                let mut eof_clean = false;

                while !worker_stop.load(Ordering::Acquire) {
                    let mut filled = 0_usize;
                    if carry_len > 0 {
                        raw_buf[..carry_len].copy_from_slice(&carry[..carry_len]);
                        filled = carry_len;
                        carry_len = 0;
                    }

                    while filled < chunk_bytes && !worker_stop.load(Ordering::Acquire) {
                        match stdout.read(&mut raw_buf[filled..chunk_bytes]) {
                            Ok(0) => {
                                eof_clean = true;
                                break;
                            }
                            Ok(n) => {
                                filled += n;
                            }
                            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                            Err(_) => {
                                eof_clean = true;
                                break;
                            }
                        }
                    }

                    if worker_stop.load(Ordering::Acquire) {
                        break;
                    }

                    // Keep whole stereo frames (8 bytes = 2 × f32); carry any trailing partial frame.
                    let aligned_bytes = filled & !7;
                    let trailing = filled - aligned_bytes;
                    if trailing > 0 && !eof_clean {
                        carry[..trailing].copy_from_slice(&raw_buf[aligned_bytes..filled]);
                        carry_len = trailing;
                    }

                    if aligned_bytes >= 8 {
                        let sample_count = aligned_bytes / 4;
                        let mut pcm = Vec::with_capacity(sample_count);
                        for &bytes4 in raw_buf[..aligned_bytes].as_chunks::<4>().0 {
                            let sample = f32::from_le_bytes(bytes4);
                            pcm.push(if sample.is_finite() {
                                sample.clamp(-1.0, 1.0)
                            } else {
                                0.0
                            });
                        }
                        if tx.send(pcm).is_err() {
                            break;
                        }
                    }

                    if eof_clean {
                        break;
                    }
                }

                drop(stdout);
                let taken_child = worker_child.lock().ok().and_then(|mut g| g.take());
                if let Some(mut c) = taken_child {
                    if !eof_clean || worker_stop.load(Ordering::Acquire) {
                        let _ = c.kill();
                    }
                    let _ = c.wait();
                }
            })
            .ok();

        Self {
            path,
            rx: Some(rx),
            stop_flag,
            child: child_slot,
            worker,
        }
    }

    fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        // Dropping rx unblocks any bounded tx.send() immediately.
        self.rx.take();
        // Killing the child closes stdout immediately so a blocked stdout.read() wakes up.
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
            }
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

impl Drop for StreamingAudioTrack {
    fn drop(&mut self) {
        self.stop();
    }
}

/// On-demand streaming RGBA8 video decoder backed by a spawned `ffmpeg` stdout pipe.
///
/// Unlike [`DecodedVideo`], which buffers frames in RAM up to [`MAX_DECODED_FRAMES`], this
/// streams video frames incrementally and streams audio chunks on a bounded background thread so
/// multi-minute retail FMVs (`.bik`, Indeo `.avi`, `.mp4`) open instantly and play end-to-end
/// with bounded RAM. Dropping the player kills and waits on child processes cleanly so skipping
/// or closing never leaves zombie processes.
pub struct StreamingVideoPlayer {
    width: u32,
    height: u32,
    fps: f32,
    frame_bytes: usize,
    child: Option<Child>,
    stdout: Option<Box<dyn Read + Send>>,
    audio_pcm: Vec<f32>,
    audio_stream: Option<StreamingAudioTrack>,
    eof: bool,
}

impl StreamingVideoPlayer {
    /// Opens a video file for on-demand RGBA8 streaming via `ffprobe` + `ffmpeg`, spawning a
    /// non-blocking background audio stream reader over a bounded channel instead of pre-decoding
    /// the entire audio track into RAM.
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Err(format!("video file does not exist: {}", path.display()));
        }

        let (width, height, fps) = probe_video_via_ffprobe(path)?;
        let frame_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| "streaming video frame byte size overflow".to_string())?;

        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-an", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| format!("failed to spawn ffmpeg streaming decoder: {err}"))?;

        let stdout = child.stdout.take().ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            "failed to capture ffmpeg stdout pipe".to_string()
        })?;

        let audio_stream = Some(StreamingAudioTrack::spawn(path.to_path_buf(), 0));

        Ok(Self {
            width,
            height,
            fps,
            frame_bytes,
            child: Some(child),
            stdout: Some(Box::new(stdout)),
            audio_pcm: Vec::new(),
            audio_stream,
            eof: false,
        })
    }

    #[cfg(test)]
    fn from_reader_for_test(
        width: u32,
        height: u32,
        fps: f32,
        reader: Box<dyn Read + Send>,
    ) -> Self {
        let frame_bytes = (width as usize) * (height as usize) * 4;
        Self {
            width,
            height,
            fps,
            frame_bytes,
            child: None,
            stdout: Some(reader),
            audio_pcm: Vec::new(),
            audio_stream: None,
            eof: false,
        }
    }

    /// Video frame width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Video frame height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Video frame rate in frames per second.
    #[must_use]
    pub const fn fps(&self) -> f32 {
        self.fps
    }

    /// Pre-buffered 44.1 kHz stereo `f32` audio track (always empty for streaming playback, which
    /// decodes FMV audio incrementally on a background thread).
    #[must_use]
    pub fn audio_pcm(&self) -> &[f32] {
        &self.audio_pcm
    }

    fn take_audio_stream(&mut self) -> Option<StreamingAudioTrack> {
        self.audio_stream.take()
    }

    /// Reads the next tightly packed RGBA8 frame (`width * height * 4` bytes) in place into
    /// `buf`, reusing `buf`'s existing allocation across frames without reallocating.
    ///
    /// Returns:
    /// - `Some(true)` when a complete frame was written into `buf` (`buf.len() == width * height * 4`),
    /// - `Some(false)` at clean end-of-stream,
    /// - `None` if an I/O error occurred while reading from the video stream.
    pub fn next_frame_into(&mut self, buf: &mut Vec<u8>) -> Option<bool> {
        if self.eof {
            return Some(false);
        }
        let Some(stdout) = self.stdout.as_mut() else {
            self.eof = true;
            return Some(false);
        };

        buf.resize(self.frame_bytes, 0);
        let mut total_read = 0_usize;
        while total_read < self.frame_bytes {
            match stdout.read(&mut buf[total_read..]) {
                Ok(0) => {
                    self.eof = true;
                    self.stdout.take();
                    if let Some(mut child) = self.child.take() {
                        let _ = child.wait();
                    }
                    buf.clear();
                    return Some(false);
                }
                Ok(n) => {
                    total_read += n;
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.eof = true;
                    self.stop_child();
                    buf.clear();
                    return None;
                }
            }
        }

        Some(true)
    }

    /// Reads the next tightly packed RGBA8 frame (`width * height * 4` bytes) from the `ffmpeg`
    /// pipe, returning `Ok(None)` cleanly at end-of-stream.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut buf = Vec::with_capacity(self.frame_bytes);
        match self.next_frame_into(&mut buf) {
            Some(true) => Ok(Some(buf)),
            Some(false) => Ok(None),
            None => Err("failed to read streaming video frame".to_string()),
        }
    }

    fn stop_child(&mut self) {
        self.stdout.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(mut stream) = self.audio_stream.take() {
            stream.stop();
        }
    }
}

impl Drop for StreamingVideoPlayer {
    fn drop(&mut self) {
        self.stop_child();
    }
}

enum VideoAudioSource {
    Buffered {
        pcm: Vec<f32>,
        cursor: usize,
    },
    Streaming {
        path: PathBuf,
        stream: Option<StreamingAudioTrack>,
        remainder: Vec<f32>,
        remainder_cursor: usize,
        eof: bool,
    },
}

/// Lightweight CPAL audio player for video audio tracks (`44.1 kHz` interleaved stereo `f32`),
/// supporting both in-memory PCM buffers and bounded on-demand background `ffmpeg` streaming.
///
/// Gracefully stays silent when no audio track or native audio output device is present.
pub struct VideoAudioPlayer {
    source: VideoAudioSource,
    base_frames: u64,
    device_unavailable: bool,
    output: Option<DeviceAudioOutput>,
}

impl VideoAudioPlayer {
    /// Starts playing an in-memory `audio_pcm` track on the default native audio device if
    /// available.
    #[must_use]
    pub fn start(audio_pcm: Vec<f32>) -> Self {
        let has_samples = audio_pcm.len() >= 2;
        let mut player = Self {
            source: VideoAudioSource::Buffered {
                pcm: audio_pcm,
                cursor: 0,
            },
            base_frames: 0,
            device_unavailable: false,
            output: None,
        };
        if has_samples {
            match DeviceAudioOutput::open_default(VIDEO_AUDIO_SAMPLE_RATE) {
                Ok(output) => {
                    player.output = Some(output);
                    player.pump();
                }
                Err(_) => {
                    player.device_unavailable = true;
                }
            }
        }
        player
    }

    /// Starts playing a video file's audio track via a bounded background `ffmpeg` stream.
    #[must_use]
    pub fn start_streaming_file(path: &Path) -> Self {
        Self::start_streaming(StreamingAudioTrack::spawn(path.to_path_buf(), 0))
    }

    fn start_streaming(stream: StreamingAudioTrack) -> Self {
        let path = stream.path.clone();
        let mut player = Self {
            source: VideoAudioSource::Streaming {
                path,
                stream: Some(stream),
                remainder: Vec::new(),
                remainder_cursor: 0,
                eof: false,
            },
            base_frames: 0,
            device_unavailable: false,
            output: None,
        };
        player.pump();
        player
    }

    /// Returns `true` when an active native audio device is attached.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.output.is_some()
    }

    fn is_source_exhausted(&self) -> bool {
        match &self.source {
            VideoAudioSource::Buffered { pcm, cursor } => *cursor + 2 > pcm.len(),
            VideoAudioSource::Streaming {
                eof,
                remainder,
                remainder_cursor,
                ..
            } => *eof && *remainder_cursor + 2 > remainder.len(),
        }
    }

    /// Returns actual audio playback elapsed time in milliseconds based on stereo frames consumed
    /// by CPAL, or `None` when muted, headless, unavailable, not yet playing, or exhausted.
    #[must_use]
    pub fn audio_elapsed_ms(&self) -> Option<u64> {
        let output = self.output.as_ref()?;
        let status = output.status().ok()?;
        if status.stream_error.is_some() || status.played_frames == 0 {
            return None;
        }
        if self.is_source_exhausted() && status.queued_frames == 0 {
            return None;
        }
        let total_frames = self.base_frames.saturating_add(status.played_frames);
        Some(frames_to_elapsed_ms(total_frames))
    }

    /// Feeds additional stereo PCM chunks into the native audio device queue without blocking.
    pub fn pump(&mut self) {
        if self.device_unavailable {
            return;
        }
        let chunk_samples = VIDEO_AUDIO_CHUNK_FRAMES * VIDEO_AUDIO_CHANNELS;

        match &mut self.source {
            VideoAudioSource::Buffered { pcm, cursor } => {
                let Some(output) = self.output.as_mut() else {
                    return;
                };
                let mut queued = output.status().map(|st| st.queued_frames).unwrap_or(0);
                while queued < VIDEO_AUDIO_TARGET_QUEUED_FRAMES && *cursor + 2 <= pcm.len() {
                    let end = (*cursor + chunk_samples).min(pcm.len() & !1);
                    let slice = &pcm[*cursor..end];
                    if slice.is_empty() {
                        break;
                    }
                    if output.push(slice).is_err() {
                        let _ = output.clear_queue();
                        self.output = None;
                        break;
                    }
                    *cursor = end;
                    queued = queued.saturating_add(slice.len() / VIDEO_AUDIO_CHANNELS);
                }
            }
            VideoAudioSource::Streaming {
                stream: stream_opt,
                remainder,
                remainder_cursor,
                eof,
                ..
            } => {
                // Lazily open CPAL only once at least one non-empty PCM chunk arrives from the
                // background decoder so silent videos never open an unused audio stream.
                if self.output.is_none() {
                    if *remainder_cursor + 2 > remainder.len() {
                        let Some(stream) = stream_opt.as_mut() else {
                            *eof = true;
                            return;
                        };
                        let Some(rx) = stream.rx.as_ref() else {
                            *eof = true;
                            stream_opt.take();
                            return;
                        };
                        loop {
                            match rx.try_recv() {
                                Ok(chunk) if chunk.len() >= 2 => {
                                    *remainder = chunk;
                                    *remainder_cursor = 0;
                                    break;
                                }
                                Ok(_) => continue,
                                Err(mpsc::TryRecvError::Empty) => return,
                                Err(mpsc::TryRecvError::Disconnected) => {
                                    *eof = true;
                                    stream_opt.take();
                                    return;
                                }
                            }
                        }
                    }

                    match DeviceAudioOutput::open_default(VIDEO_AUDIO_SAMPLE_RATE) {
                        Ok(output) => {
                            self.output = Some(output);
                        }
                        Err(_) => {
                            self.device_unavailable = true;
                            if let Some(mut stream) = stream_opt.take() {
                                stream.stop();
                            }
                            remainder.clear();
                            *remainder_cursor = 0;
                            return;
                        }
                    }
                }

                let Some(output) = self.output.as_mut() else {
                    return;
                };
                let mut queued = output.status().map(|st| st.queued_frames).unwrap_or(0);
                while queued < VIDEO_AUDIO_TARGET_QUEUED_FRAMES {
                    if *remainder_cursor + 2 <= remainder.len() {
                        let end = (*remainder_cursor + chunk_samples).min(remainder.len() & !1);
                        let slice = &remainder[*remainder_cursor..end];
                        if slice.is_empty() {
                            remainder.clear();
                            *remainder_cursor = 0;
                            continue;
                        }
                        if output.push(slice).is_err() {
                            let _ = output.clear_queue();
                            self.output = None;
                            if let Some(mut stream) = stream_opt.take() {
                                stream.stop();
                            }
                            remainder.clear();
                            *remainder_cursor = 0;
                            break;
                        }
                        *remainder_cursor = end;
                        queued = queued.saturating_add(slice.len() / VIDEO_AUDIO_CHANNELS);
                        if *remainder_cursor + 2 > remainder.len() {
                            remainder.clear();
                            *remainder_cursor = 0;
                        }
                    } else if let Some(stream) = stream_opt.as_mut() {
                        let Some(rx) = stream.rx.as_ref() else {
                            *eof = true;
                            stream_opt.take();
                            break;
                        };
                        match rx.try_recv() {
                            Ok(chunk) => {
                                if chunk.len() >= 2 {
                                    *remainder = chunk;
                                    *remainder_cursor = 0;
                                }
                            }
                            Err(mpsc::TryRecvError::Empty) => break,
                            Err(mpsc::TryRecvError::Disconnected) => {
                                *eof = true;
                                stream_opt.take();
                                break;
                            }
                        }
                    } else {
                        break;
                    }
                }
            }
        }
    }

    /// Stops playback immediately, releases the native audio device, and kills/reaps any active
    /// background streaming audio decoder.
    pub fn stop(&mut self) {
        if let Some(mut output) = self.output.take() {
            let _ = output.clear_queue();
            drop(output);
        }
        if let VideoAudioSource::Streaming {
            stream,
            remainder,
            remainder_cursor,
            ..
        } = &mut self.source
        {
            if let Some(mut s) = stream.take() {
                s.stop();
            }
            remainder.clear();
            *remainder_cursor = 0;
        }
    }

    /// Rewinds the PCM sample cursor (or resets the streaming decoder anchor) to match
    /// `elapsed_ms` (44.1 kHz stereo).
    pub fn rewind_to_ms(&mut self, elapsed_ms: f64) {
        let clamped_ms = if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
            elapsed_ms
        } else {
            0.0
        };
        let frames = ((clamped_ms / 1000.0) * f64::from(VIDEO_AUDIO_SAMPLE_RATE)).round() as u64;
        self.base_frames = frames;
        match &mut self.source {
            VideoAudioSource::Buffered { pcm, cursor } => {
                let max_even = pcm.len() & !1;
                *cursor = (frames as usize)
                    .saturating_mul(VIDEO_AUDIO_CHANNELS)
                    .min(max_even);
            }
            VideoAudioSource::Streaming {
                stream,
                remainder,
                remainder_cursor,
                eof,
                ..
            } => {
                if let Some(mut s) = stream.take() {
                    s.stop();
                }
                remainder.clear();
                *remainder_cursor = 0;
                *eof = false;
            }
        }
    }

    /// Rewinds to `elapsed_ms` and resumes native audio playback if samples remain.
    pub fn resume_at_ms(&mut self, elapsed_ms: f64) {
        self.rewind_to_ms(elapsed_ms);
        if self.device_unavailable || self.output.is_some() {
            return;
        }
        match &mut self.source {
            VideoAudioSource::Buffered { pcm, cursor } => {
                if *cursor + 2 <= pcm.len() {
                    if let Ok(output) = DeviceAudioOutput::open_default(VIDEO_AUDIO_SAMPLE_RATE) {
                        self.output = Some(output);
                        self.pump();
                    }
                }
            }
            VideoAudioSource::Streaming {
                path, stream, eof, ..
            } => {
                let start_ms = if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
                    elapsed_ms.round() as u64
                } else {
                    0
                };
                *eof = false;
                *stream = Some(StreamingAudioTrack::spawn(path.clone(), start_ms));
                self.pump();
            }
        }
    }
}

impl Drop for VideoAudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[inline]
const fn frames_to_elapsed_ms(frames: u64) -> u64 {
    frames.saturating_mul(1_000) / (VIDEO_AUDIO_SAMPLE_RATE as u64)
}

/// Computes the next video playback timestamp in milliseconds, gently locking progression toward
/// `audio_clock_ms` when audio is actively playing while falling back cleanly to wall-clock
/// `dt_ms` when `audio_clock_ms` is `None`.
///
/// Guarantees monotonic forward progression (never rewinds video) and clamps single-tick advance
/// to [`MAX_VIDEO_ADVANCE_DT_MS`].
fn sync_video_elapsed_ms(prev_elapsed_ms: f64, dt_ms: u32, audio_clock_ms: Option<u64>) -> f64 {
    let clamped_dt = f64::from(dt_ms.min(MAX_VIDEO_ADVANCE_DT_MS));
    let wall_next = prev_elapsed_ms + clamped_dt;
    let Some(audio_ms_u64) = audio_clock_ms else {
        return wall_next;
    };
    let audio_ms = audio_ms_u64 as f64;
    let drift = audio_ms - wall_next;
    if drift.abs() <= AV_SYNC_DEADBAND_MS {
        return wall_next;
    }
    let correction = (drift * 0.5).clamp(-AV_SYNC_MAX_CORRECTION_MS, AV_SYNC_MAX_CORRECTION_MS);
    let synced = wall_next + correction;
    let max_next = prev_elapsed_ms + f64::from(MAX_VIDEO_ADVANCE_DT_MS);
    synced.clamp(prev_elapsed_ms, max_next)
}

enum InteractiveVideoSource {
    Streaming {
        player: StreamingVideoPlayer,
        has_frame: bool,
    },
    Buffered(DecodedVideo),
}

enum PendingVideoAudio {
    Buffered(Vec<f32>),
    Streaming(StreamingAudioTrack),
}

/// Interactive video + audio playback controller that prefers [`StreamingVideoPlayer`] (for
/// unbounded multi-minute `.bik`/`.avi`/`.mp4` FMVs) and falls back to [`DecodedVideo`] for
/// pure-Rust uncompressed RIFF/AVI files, reusing a single scratch frame buffer and synchronizing
/// playback against [`VideoAudioPlayer`].
pub struct InteractiveVideoPlayback {
    source: InteractiveVideoSource,
    frame_scratch: Vec<u8>,
    pending_audio: Option<PendingVideoAudio>,
    audio: Option<VideoAudioPlayer>,
    current_frame_index: usize,
    elapsed_ms: f64,
    pub paused: bool,
    pub finished: bool,
    pub skipped: bool,
}

impl InteractiveVideoPlayback {
    /// Opens `path` using [`StreamingVideoPlayer`] when available, falling back to
    /// [`decode_video_file`] for pure-Rust uncompressed RIFF/AVI playback.
    ///
    /// Audio playback is deferred until the first [`InteractiveVideoPlayback::advance`] tick so
    /// CPAL output does not start before window/GPU initialization finishes.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Ok(mut player) = StreamingVideoPlayer::open(path) {
            let mut frame_scratch = Vec::with_capacity(player.frame_bytes);
            if player.next_frame_into(&mut frame_scratch) == Some(true) {
                let pending_audio = player.take_audio_stream().map(PendingVideoAudio::Streaming);
                return Ok(Self {
                    source: InteractiveVideoSource::Streaming {
                        player,
                        has_frame: true,
                    },
                    frame_scratch,
                    pending_audio,
                    audio: None,
                    current_frame_index: 0,
                    elapsed_ms: 0.0,
                    paused: false,
                    finished: false,
                    skipped: false,
                });
            }
        }

        let mut decoded = decode_video_file(path, MAX_DECODED_FRAMES)?;
        let finished = decoded.frames_rgba.is_empty();
        let audio_pcm = std::mem::take(&mut decoded.audio_pcm);
        let pending_audio =
            (!finished && !audio_pcm.is_empty()).then_some(PendingVideoAudio::Buffered(audio_pcm));
        Ok(Self {
            source: InteractiveVideoSource::Buffered(decoded),
            frame_scratch: Vec::new(),
            pending_audio,
            audio: None,
            current_frame_index: 0,
            elapsed_ms: 0.0,
            paused: false,
            finished,
            skipped: false,
        })
    }

    /// Returns `true` when backed by [`StreamingVideoPlayer`].
    #[must_use]
    pub const fn is_streaming(&self) -> bool {
        matches!(self.source, InteractiveVideoSource::Streaming { .. })
    }

    /// Video frame width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        match &self.source {
            InteractiveVideoSource::Streaming { player, .. } => player.width(),
            InteractiveVideoSource::Buffered(video) => video.width,
        }
    }

    /// Video frame height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        match &self.source {
            InteractiveVideoSource::Streaming { player, .. } => player.height(),
            InteractiveVideoSource::Buffered(video) => video.height,
        }
    }

    /// Video frame rate in frames per second.
    #[must_use]
    pub fn fps(&self) -> f32 {
        match &self.source {
            InteractiveVideoSource::Streaming { player, .. } => player.fps(),
            InteractiveVideoSource::Buffered(video) => video.fps,
        }
    }

    /// Returns the current frame index.
    #[must_use]
    pub const fn current_frame_index(&self) -> usize {
        self.current_frame_index
    }

    /// Returns actual CPAL audio playback elapsed time in milliseconds when audio is actively
    /// playing, or `None` when silent/headless/not yet started.
    #[must_use]
    pub fn audio_elapsed_ms(&self) -> Option<u64> {
        self.audio
            .as_ref()
            .and_then(VideoAudioPlayer::audio_elapsed_ms)
    }

    /// Returns the current RGBA8 frame if playback is active.
    #[must_use]
    pub fn current_frame(&self) -> Option<&[u8]> {
        if self.finished || self.skipped {
            return None;
        }
        match &self.source {
            InteractiveVideoSource::Streaming {
                has_frame: true, ..
            } => Some(self.frame_scratch.as_slice()),
            InteractiveVideoSource::Streaming {
                has_frame: false, ..
            } => None,
            InteractiveVideoSource::Buffered(video) => video
                .frames_rgba
                .get(self.current_frame_index)
                .map(Vec::as_slice),
        }
    }

    /// Marks playback as skipped and stops audio immediately.
    pub fn skip(&mut self) {
        self.skipped = true;
        self.finished = true;
        self.pending_audio = None;
        if let Some(audio) = self.audio.as_mut() {
            audio.stop();
        }
        if let InteractiveVideoSource::Streaming { player, has_frame } = &mut self.source {
            player.stop_child();
            *has_frame = false;
        }
        self.frame_scratch.clear();
    }

    /// Pauses playback and stops queued native audio output.
    pub fn pause(&mut self) {
        self.paused = true;
        if let Some(audio) = self.audio.as_mut() {
            audio.stop();
        }
    }

    /// Resumes playback, rewinding audio to match the current video timestamp.
    pub fn resume(&mut self) {
        if !self.paused {
            return;
        }
        self.paused = false;
        if self.finished || self.skipped {
            return;
        }
        if let Some(audio) = self.audio.as_mut() {
            audio.resume_at_ms(self.elapsed_ms);
        }
    }

    /// Advances playback by `dt_ms` milliseconds (clamped to [`MAX_VIDEO_ADVANCE_DT_MS`] and
    /// bounded to [`MAX_VIDEO_SKIPPED_FRAMES_PER_TICK`] decoded frames per tick), starts/pumps
    /// audio output, gently locks progression to [`VideoAudioPlayer::audio_elapsed_ms`] when
    /// active, and returns the active RGBA8 frame or `None` once finished/skipped.
    pub fn advance(&mut self, dt_ms: u32) -> Option<&[u8]> {
        if self.finished || self.skipped {
            return None;
        }
        if self.paused {
            return self.current_frame();
        }

        if let Some(audio) = self.audio.as_mut() {
            audio.pump();
        } else if let Some(pending) = self.pending_audio.take() {
            let mut audio = match pending {
                PendingVideoAudio::Buffered(pcm) => VideoAudioPlayer::start(pcm),
                PendingVideoAudio::Streaming(stream) => VideoAudioPlayer::start_streaming(stream),
            };
            if self.elapsed_ms > 0.0 {
                audio.stop();
                audio.resume_at_ms(self.elapsed_ms);
            }
            self.audio = Some(audio);
        }

        let audio_clock_ms = self
            .audio
            .as_ref()
            .and_then(VideoAudioPlayer::audio_elapsed_ms);
        self.elapsed_ms = sync_video_elapsed_ms(self.elapsed_ms, dt_ms, audio_clock_ms);

        let raw_fps = self.fps();
        let fps = if raw_fps.is_finite() && raw_fps > 0.0 {
            f64::from(raw_fps)
        } else {
            30.0
        };
        let raw_target_frame = (self.elapsed_ms / (1000.0 / fps)).floor() as usize;
        let target_frame = raw_target_frame.min(
            self.current_frame_index
                .saturating_add(MAX_VIDEO_SKIPPED_FRAMES_PER_TICK),
        );

        match &mut self.source {
            InteractiveVideoSource::Streaming { player, has_frame } => {
                while self.current_frame_index < target_frame {
                    match player.next_frame_into(&mut self.frame_scratch) {
                        Some(true) => {
                            *has_frame = true;
                            self.current_frame_index += 1;
                        }
                        Some(false) | None => {
                            self.finished = true;
                            *has_frame = false;
                            self.frame_scratch.clear();
                            self.pending_audio = None;
                            if let Some(audio) = self.audio.as_mut() {
                                audio.stop();
                            }
                            return None;
                        }
                    }
                }
                has_frame.then_some(self.frame_scratch.as_slice())
            }
            InteractiveVideoSource::Buffered(video) => {
                if video.frames_rgba.is_empty() || target_frame >= video.frames_rgba.len() {
                    self.finished = true;
                    if !video.frames_rgba.is_empty() {
                        self.current_frame_index = video.frames_rgba.len() - 1;
                    }
                    self.pending_audio = None;
                    if let Some(audio) = self.audio.as_mut() {
                        audio.stop();
                    }
                    return None;
                }
                self.current_frame_index = target_frame;
                Some(video.frames_rgba[self.current_frame_index].as_slice())
            }
        }
    }
}

/// Blits an RGBA8 video frame (`src_w x src_h`) into an opaque black RGBA8 canvas of
/// `dst_w x dst_h` within `rect` using bilinear filtering.
///
/// The returned buffer has length `dst_w * dst_h * 4` and is ready for DX12 upload or PNG capture.
#[must_use]
pub fn blit_video_frame_letterboxed(
    frame_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    rect: VideoRect,
) -> Vec<u8> {
    if dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }

    let dst_w_usize = dst_w as usize;
    let dst_h_usize = dst_h as usize;
    let Some(dst_len) = dst_w_usize
        .checked_mul(dst_h_usize)
        .and_then(|v| v.checked_mul(4))
    else {
        return Vec::new();
    };

    // Initialize opaque black RGBA8 canvas [0, 0, 0, 255].
    let mut canvas = vec![0_u8; dst_len];
    for px in canvas.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }

    if src_w == 0 || src_h == 0 || rect.is_empty() {
        return canvas;
    }

    let src_w_usize = src_w as usize;
    let src_h_usize = src_h as usize;
    let Some(src_len) = src_w_usize
        .checked_mul(src_h_usize)
        .and_then(|v| v.checked_mul(4))
    else {
        return canvas;
    };
    if frame_rgba.len() < src_len {
        return canvas;
    }

    let dst_w_i32 = dst_w.min(i32::MAX as u32) as i32;
    let dst_h_i32 = dst_h.min(i32::MAX as u32) as i32;

    let x_start = rect.left.clamp(0, dst_w_i32);
    let x_end = rect.left.saturating_add(rect.right).clamp(0, dst_w_i32);
    let y_start = rect.top.clamp(0, dst_h_i32);
    let y_end = rect.top.saturating_add(rect.bottom).clamp(0, dst_h_i32);

    if x_start >= x_end || y_start >= y_end {
        return canvas;
    }

    let rect_w_f = rect.right as f32;
    let rect_h_f = rect.bottom as f32;
    let src_w_f = src_w as f32;
    let src_h_f = src_h as f32;
    let max_sx = (src_w - 1) as f32;
    let max_sy = (src_h - 1) as f32;

    for dy in y_start..y_end {
        let v = ((((dy - rect.top) as f32 + 0.5) * src_h_f / rect_h_f) - 0.5).clamp(0.0, max_sy);
        let y0 = v.floor() as usize;
        let y1 = (y0 + 1).min(src_h_usize - 1);
        let wy = v - (y0 as f32);
        let inv_wy = 1.0 - wy;

        let dst_row_offset = (dy as usize) * dst_w_usize * 4;
        for dx in x_start..x_end {
            let u =
                ((((dx - rect.left) as f32 + 0.5) * src_w_f / rect_w_f) - 0.5).clamp(0.0, max_sx);
            let x0 = u.floor() as usize;
            let x1 = (x0 + 1).min(src_w_usize - 1);
            let wx = u - (x0 as f32);
            let inv_wx = 1.0 - wx;

            let i00 = (y0 * src_w_usize + x0) * 4;
            let i10 = (y0 * src_w_usize + x1) * 4;
            let i01 = (y1 * src_w_usize + x0) * 4;
            let i11 = (y1 * src_w_usize + x1) * 4;

            let w00 = inv_wx * inv_wy;
            let w10 = wx * inv_wy;
            let w01 = inv_wx * wy;
            let w11 = wx * wy;

            let dst_idx = dst_row_offset + (dx as usize) * 4;
            for c in 0..4 {
                let sample = f32::from(frame_rgba[i00 + c]) * w00
                    + f32::from(frame_rgba[i10 + c]) * w10
                    + f32::from(frame_rgba[i01 + c]) * w01
                    + f32::from(frame_rgba[i11 + c]) * w11;
                canvas[dst_idx + c] = sample.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    canvas
}

/// Frame-timed video playback state with pause, end-of-stream, and user-skip (`Esc`/`Space`/click)
/// handling.
#[derive(Debug, Clone)]
pub struct VideoPlaybackState {
    video: DecodedVideo,
    current_frame: usize,
    elapsed_ms: f64,
    pub paused: bool,
    pub finished: bool,
    pub skipped: bool,
}

impl VideoPlaybackState {
    /// Creates a new playback state starting at frame 0.
    #[must_use]
    pub fn new(video: DecodedVideo) -> Self {
        let finished = video.frames_rgba.is_empty();
        Self {
            video,
            current_frame: 0,
            elapsed_ms: 0.0,
            paused: false,
            finished,
            skipped: false,
        }
    }

    /// Returns the underlying decoded video.
    #[must_use]
    pub fn video(&self) -> &DecodedVideo {
        &self.video
    }

    /// Returns the current frame index.
    #[must_use]
    pub const fn current_frame_index(&self) -> usize {
        self.current_frame
    }

    /// Returns elapsed playback time in milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> f64 {
        self.elapsed_ms
    }

    /// Returns the current RGBA8 frame slice if playback is not finished or skipped.
    #[must_use]
    pub fn current_frame(&self) -> Option<&[u8]> {
        if self.finished || self.skipped {
            return None;
        }
        self.video
            .frames_rgba
            .get(self.current_frame)
            .map(Vec::as_slice)
    }

    /// Marks playback as skipped (e.g. on `Esc`, `Space`, or mouse click).
    pub fn skip(&mut self) {
        self.skipped = true;
        self.finished = true;
    }

    /// Pauses playback.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    /// Resumes playback.
    pub fn resume(&mut self) {
        self.paused = false;
    }

    /// Advances playback by `dt_ms` milliseconds and returns the active RGBA8 frame, or `None`
    /// once playback has finished or been skipped.
    pub fn advance(&mut self, dt_ms: u32) -> Option<&[u8]> {
        if self.finished || self.skipped || self.video.frames_rgba.is_empty() {
            self.finished = true;
            return None;
        }

        if self.paused {
            return self
                .video
                .frames_rgba
                .get(self.current_frame)
                .map(Vec::as_slice);
        }

        self.elapsed_ms += f64::from(dt_ms);
        let fps = if self.video.fps.is_finite() && self.video.fps > 0.0 {
            f64::from(self.video.fps)
        } else {
            30.0
        };
        let frame_duration_ms = 1000.0 / fps;
        let next_frame = (self.elapsed_ms / frame_duration_ms).floor() as usize;

        if next_frame >= self.video.frames_rgba.len() {
            self.finished = true;
            self.current_frame = self.video.frames_rgba.len() - 1;
            return None;
        }

        self.current_frame = next_frame;
        Some(self.video.frames_rgba[self.current_frame].as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "lhr_video_player_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_chunk(buf: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]) {
        buf.extend_from_slice(fourcc);
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload);
        if payload.len() & 1 == 1 {
            buf.push(0);
        }
    }

    fn write_list(buf: &mut Vec<u8>, list_type: &[u8; 4], content: &[u8]) {
        let mut payload = Vec::with_capacity(4 + content.len());
        payload.extend_from_slice(list_type);
        payload.extend_from_slice(content);
        write_chunk(buf, b"LIST", &payload);
    }

    /// Builds a valid uncompressed 24-bit BI_RGB RIFF/AVI file with solid-color RGB frames.
    fn build_uncompressed_avi_24(
        width: u32,
        height: u32,
        fps: u32,
        frame_rgb: &[[u8; 3]],
    ) -> Vec<u8> {
        let row_bytes = (width as usize) * 3;
        let stride = row_bytes.div_ceil(4) * 4;
        let frame_size = stride * (height as usize);
        let microsec_per_frame = 1_000_000 / fps.max(1);

        // avih (56 bytes)
        let mut avih = vec![0_u8; 56];
        avih[0..4].copy_from_slice(&microsec_per_frame.to_le_bytes());
        avih[16..20].copy_from_slice(&(frame_rgb.len() as u32).to_le_bytes());
        avih[24..28].copy_from_slice(&1_u32.to_le_bytes()); // dwStreams
        avih[28..32].copy_from_slice(&(frame_size as u32).to_le_bytes());
        avih[32..36].copy_from_slice(&width.to_le_bytes());
        avih[36..40].copy_from_slice(&height.to_le_bytes());

        // strh (56 bytes)
        let mut strh = vec![0_u8; 56];
        strh[0..4].copy_from_slice(b"vids");
        strh[4..8].copy_from_slice(b"DIB ");
        strh[20..24].copy_from_slice(&1_u32.to_le_bytes()); // dwScale
        strh[24..28].copy_from_slice(&fps.max(1).to_le_bytes()); // dwRate
        strh[32..36].copy_from_slice(&(frame_rgb.len() as u32).to_le_bytes()); // dwLength

        // strf (BITMAPINFOHEADER, 40 bytes)
        let mut strf = vec![0_u8; 40];
        strf[0..4].copy_from_slice(&40_u32.to_le_bytes());
        strf[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        strf[8..12].copy_from_slice(&(height as i32).to_le_bytes()); // bottom-up
        strf[12..14].copy_from_slice(&1_u16.to_le_bytes()); // planes
        strf[14..16].copy_from_slice(&24_u16.to_le_bytes()); // 24-bit
        strf[16..20].copy_from_slice(&0_u32.to_le_bytes()); // BI_RGB
        strf[20..24].copy_from_slice(&(frame_size as u32).to_le_bytes());

        let mut strl_body = Vec::new();
        write_chunk(&mut strl_body, b"strh", &strh);
        write_chunk(&mut strl_body, b"strf", &strf);

        let mut hdrl_body = Vec::new();
        write_chunk(&mut hdrl_body, b"avih", &avih);
        write_list(&mut hdrl_body, b"strl", &strl_body);

        let mut movi_body = Vec::new();
        for &[r, g, b] in frame_rgb {
            let mut dib = vec![0_u8; frame_size];
            for y in 0..(height as usize) {
                let row = &mut dib[y * stride..y * stride + row_bytes];
                for x in 0..(width as usize) {
                    row[x * 3] = b;
                    row[x * 3 + 1] = g;
                    row[x * 3 + 2] = r;
                }
            }
            write_chunk(&mut movi_body, b"00db", &dib);
        }

        let mut avi_body = Vec::new();
        avi_body.extend_from_slice(b"AVI ");
        write_list(&mut avi_body, b"hdrl", &hdrl_body);
        write_list(&mut avi_body, b"movi", &movi_body);

        let mut riff = Vec::with_capacity(8 + avi_body.len());
        riff.extend_from_slice(b"RIFF");
        riff.extend_from_slice(&(avi_body.len() as u32).to_le_bytes());
        riff.extend_from_slice(&avi_body);
        riff
    }

    #[test]
    fn play_logo_rect_800x600_and_1280x720() {
        // 4:3 logo1 on 800x600 -> full screen, zero letterbox band.
        assert_eq!(
            compute_play_logo_rect(800, 600, 800.0, 600.0),
            VideoRect {
                left: 0,
                top: 0,
                right: 800,
                bottom: 600,
            }
        );

        // 4:3 logo1 on 1280x720 (16:9 < 2:1) -> full screen width/height.
        assert_eq!(
            compute_play_logo_rect(1280, 720, 800.0, 600.0),
            VideoRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            }
        );
    }

    #[test]
    fn play_logo_rect_logo2_letterbox() {
        // logo2 (704x400) on 800x600:
        // band = trunc(600 * (1 - 400/704 * 4/3)) = 145
        // top = 72, bottom = 600 - 145 = 455
        let rc = compute_play_logo_rect(800, 600, 704.0, 400.0);
        assert_eq!(rc.left, 0);
        assert_eq!(rc.right, 800);
        assert_eq!(rc.top, 72);
        assert_eq!(rc.bottom, 455);

        // logo2 (704x400) on 1280x720:
        // band = trunc(720 * (1 - 400/704 * 4/3)) = 174
        // top = 87, bottom = 720 - 174 = 546
        let rc_hd = compute_play_logo_rect(1280, 720, 704.0, 400.0);
        assert_eq!(rc_hd.left, 0);
        assert_eq!(rc_hd.right, 1280);
        assert_eq!(rc_hd.top, 87);
        assert_eq!(rc_hd.bottom, 546);
    }

    #[test]
    fn play_logo_rect_ultrawide_multi_monitor() {
        // > 2:1 (e.g. 2560x1080): left half (left = 0, width = 1280).
        let rc_2x = compute_play_logo_rect(2560, 1080, 800.0, 600.0);
        assert_eq!(
            rc_2x,
            VideoRect {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 1080,
            }
        );

        // > 3:1 (e.g. 3840x1080): middle third (left = 1280, width = 1280).
        let rc_3x = compute_play_logo_rect(3840, 1080, 800.0, 600.0);
        assert_eq!(
            rc_3x,
            VideoRect {
                left: 1280,
                top: 0,
                right: 1280,
                bottom: 1080,
            }
        );
    }

    #[test]
    fn resolve_video_path_prefers_avi_over_bik_and_rejects_traversal() {
        let root = unique_temp_dir("resolve");
        let videos_dir = root.join("videos");
        fs::create_dir_all(&videos_dir).expect("create videos dir");

        let bik_path = root.join("LOGO1.BIK");
        let avi_path = videos_dir.join("LoGo1.AvI");
        let only_bik_path = root.join("logo2.bik");

        fs::write(&bik_path, b"BIK").expect("write bik");
        fs::write(&avi_path, b"AVI").expect("write avi");
        fs::write(&only_bik_path, b"BIK2").expect("write bik2");

        // Prefers .avi (even inside videos/) over .bik in root, case-insensitively.
        let resolved_logo1 = resolve_video_path(&root, "logo1").expect("resolve logo1");
        assert_eq!(resolved_logo1, avi_path);

        // Falls back to .bik when no .avi exists.
        let resolved_logo2 = resolve_video_path(&root, "LOGO2").expect("resolve logo2");
        assert_eq!(resolved_logo2, only_bik_path);

        // Direct path with extension works.
        let direct = resolve_video_path(&root, "logo2.bik").expect("resolve direct");
        assert_eq!(direct, only_bik_path);

        // Rejects path traversal.
        assert!(resolve_video_path(&root, "../logo1").is_none());
        assert!(resolve_video_path(&root, "..\\logo1.avi").is_none());
        assert!(resolve_video_path(&root, "videos/../../secret.avi").is_none());
        assert!(resolve_video_path(&root, "").is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn decode_uncompressed_avi_blit_and_playback_state() {
        let root = unique_temp_dir("avi_decode");
        let avi_path = root.join("test_logo.avi");

        // 16x12 2-frame uncompressed RIFF/AVI at 10 fps: frame 0 = red, frame 1 = green.
        let avi_bytes = build_uncompressed_avi_24(16, 12, 10, &[[220, 20, 40], [30, 210, 50]]);
        fs::write(&avi_path, &avi_bytes).expect("write test avi");

        let decoded = decode_video_file(&avi_path, 10).expect("decode uncompressed AVI");
        assert_eq!(decoded.width, 16);
        assert_eq!(decoded.height, 12);
        assert!((decoded.fps - 10.0).abs() < 0.01);
        assert_eq!(decoded.frames_rgba.len(), 2);
        assert!(decoded.audio_pcm.is_empty());
        assert_eq!(decoded.frames_rgba[0].len(), 16 * 12 * 4);
        assert_eq!(&decoded.frames_rgba[0][0..4], &[220, 20, 40, 255]);
        assert_eq!(&decoded.frames_rgba[1][0..4], &[30, 210, 50, 255]);

        // Blit frame 0 onto 64x48 with letterbox bands (top=8, height=32).
        let rect = VideoRect {
            left: 0,
            top: 8,
            right: 64,
            bottom: 32,
        };
        let canvas = blit_video_frame_letterboxed(
            &decoded.frames_rgba[0],
            decoded.width,
            decoded.height,
            64,
            48,
            rect,
        );
        assert_eq!(canvas.len(), 64 * 48 * 4);

        // Top letterbox bar (y=0, x=0) must be opaque black.
        assert_eq!(&canvas[0..4], &[0, 0, 0, 255]);
        // Center pixel inside video rect (y=24, x=32) must be red.
        let center_idx = (24 * 64 + 32) * 4;
        assert_eq!(&canvas[center_idx..center_idx + 4], &[220, 20, 40, 255]);
        // Bottom letterbox bar (y=47, x=63) must be opaque black.
        let bottom_idx = (47 * 64 + 63) * 4;
        assert_eq!(&canvas[bottom_idx..bottom_idx + 4], &[0, 0, 0, 255]);

        // Step VideoPlaybackState: 10 fps -> 100 ms per frame.
        let mut state = VideoPlaybackState::new(decoded.clone());
        assert!(!state.finished);
        assert!(!state.skipped);
        assert!(!state.paused);

        let f0 = state.advance(0).expect("frame 0 at t=0");
        assert_eq!(&f0[0..4], &[220, 20, 40, 255]);
        assert_eq!(state.current_frame_index(), 0);

        let f0_mid = state.advance(50).expect("still frame 0 at t=50ms");
        assert_eq!(&f0_mid[0..4], &[220, 20, 40, 255]);

        let f1 = state.advance(60).expect("frame 1 at t=110ms");
        assert_eq!(&f1[0..4], &[30, 210, 50, 255]);
        assert_eq!(state.current_frame_index(), 1);

        // Pausing holds current frame regardless of dt_ms.
        state.pause();
        let f1_paused = state.advance(500).expect("paused holds frame 1");
        assert_eq!(&f1_paused[0..4], &[30, 210, 50, 255]);
        assert!(!state.finished);

        // Resuming and advancing past end finishes playback.
        state.resume();
        assert!(state.advance(100).is_none());
        assert!(state.finished);
        assert!(!state.skipped);

        // Verify skip() immediately ends playback.
        let mut skippable = VideoPlaybackState::new(decoded);
        assert!(skippable.advance(10).is_some());
        skippable.skip();
        assert!(skippable.skipped);
        assert!(skippable.finished);
        assert!(skippable.advance(10).is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn streaming_video_player_missing_file_error_and_clean_drop() {
        let root = unique_temp_dir("streaming_missing");
        let missing = root.join("does_not_exist.bik");
        let err = StreamingVideoPlayer::open(&missing)
            .err()
            .expect("missing video should return Err");
        assert!(err.contains("does not exist"), "unexpected error: {err}");

        // Verify empty audio player stays gracefully silent and drops cleanly.
        let mut silent_audio = VideoAudioPlayer::start(Vec::new());
        assert!(!silent_audio.is_active());
        silent_audio.pump();
        silent_audio.stop();

        // Verify InteractiveVideoPlayback works on synthetic uncompressed AVI (either via
        // StreamingVideoPlayer if ffmpeg is on PATH or pure-Rust AVI fallback) and drops cleanly.
        let avi_path = root.join("synthetic_stream.avi");
        let avi_bytes = build_uncompressed_avi_24(16, 12, 10, &[[200, 40, 60], [50, 190, 70]]);
        fs::write(&avi_path, &avi_bytes).expect("write synthetic avi");

        let mut playback =
            InteractiveVideoPlayback::open(&avi_path).expect("open interactive video playback");
        assert_eq!(playback.width(), 16);
        assert_eq!(playback.height(), 12);
        assert!((playback.fps() - 10.0).abs() < 0.01);
        assert!(playback.current_frame().is_some());
        assert!(playback.advance(110).is_some());
        assert_eq!(playback.current_frame_index(), 1);
        playback.skip();
        assert!(playback.skipped);
        assert!(playback.finished);
        assert!(playback.current_frame().is_none());

        // If ffmpeg/ffprobe is installed on the host, also exercise StreamingVideoPlayer directly
        // including early drop after 1 frame to verify clean process teardown.
        if let Ok(mut streamer) = StreamingVideoPlayer::open(&avi_path) {
            assert_eq!(streamer.width(), 16);
            assert_eq!(streamer.height(), 12);
            assert!(streamer.audio_pcm().is_empty());
            let f0 = streamer
                .next_frame()
                .expect("read frame 0")
                .expect("frame 0 present");
            assert_eq!(f0.len(), 16 * 12 * 4);
            drop(streamer);
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn interactive_video_defers_audio_clamps_hitches_and_syncs_pause_resume() {
        let frames: Vec<Vec<u8>> = (0..30).map(|i| vec![i as u8, 0, 0, 255]).collect();
        let pcm = vec![0.25_f32; VIDEO_AUDIO_SAMPLE_RATE as usize * VIDEO_AUDIO_CHANNELS * 2];
        let decoded = DecodedVideo {
            width: 1,
            height: 1,
            fps: 60.0,
            frames_rgba: frames,
            audio_pcm: pcm,
        };
        let mut playback = InteractiveVideoPlayback {
            source: InteractiveVideoSource::Buffered(decoded),
            frame_scratch: Vec::new(),
            pending_audio: None,
            audio: None,
            current_frame_index: 0,
            elapsed_ms: 0.0,
            paused: false,
            finished: false,
            skipped: false,
        };
        if let InteractiveVideoSource::Buffered(ref mut v) = playback.source {
            let taken = std::mem::take(&mut v.audio_pcm);
            playback.pending_audio = Some(PendingVideoAudio::Buffered(taken));
            assert!(
                v.audio_pcm.is_empty(),
                "audio_pcm ownership should be moved"
            );
        }

        // Before first advance(), CPAL audio is deferred.
        assert!(playback.audio.is_none());
        assert!(playback.pending_audio.is_some());

        // A huge hitch (5000ms) is clamped to 250ms and capped to 8 frames per tick.
        assert!(playback.advance(5_000).is_some());
        assert!(playback.pending_audio.is_none());
        assert!(playback.audio.is_some());
        assert_eq!(playback.elapsed_ms, f64::from(MAX_VIDEO_ADVANCE_DT_MS));
        assert_eq!(
            playback.current_frame_index(),
            MAX_VIDEO_SKIPPED_FRAMES_PER_TICK
        );

        // Pause stops audio output; resume rewinds cursor to elapsed_ms (250ms = 11025 frames = 22050 samples).
        playback.pause();
        assert!(!playback.audio.as_ref().unwrap().is_active());
        if let Some(audio) = playback.audio.as_mut() {
            if let VideoAudioSource::Buffered { cursor, .. } = &mut audio.source {
                *cursor = 88_200;
            }
        }
        playback.resume();
        let expected_samples = ((250.0 / 1000.0) * f64::from(VIDEO_AUDIO_SAMPLE_RATE)).round()
            as usize
            * VIDEO_AUDIO_CHANNELS;
        let audio = playback.audio.as_ref().unwrap();
        let actual_cursor = match &audio.source {
            VideoAudioSource::Buffered { cursor, .. } => *cursor,
            VideoAudioSource::Streaming { .. } => unreachable!(),
        };
        // If no native audio device is attached, cursor equals expected_samples; if one is attached,
        // pump() advances cursor from expected_samples forward.
        assert!(actual_cursor >= expected_samples);
        if !audio.is_active() {
            assert_eq!(actual_cursor, expected_samples);
        }
        playback.skip();
        assert!(!playback.audio.as_ref().unwrap().is_active());
    }

    #[test]
    fn next_frame_into_reuses_buffer_capacity_without_reallocating() {
        let width = 8_u32;
        let height = 4_u32;
        let frame_bytes = (width * height * 4) as usize;
        let mut raw_stream = Vec::with_capacity(frame_bytes * 3);
        raw_stream.extend(std::iter::repeat_n(0x11_u8, frame_bytes));
        raw_stream.extend(std::iter::repeat_n(0x22_u8, frame_bytes));
        raw_stream.extend(std::iter::repeat_n(0x33_u8, frame_bytes));

        let mut player = StreamingVideoPlayer::from_reader_for_test(
            width,
            height,
            30.0,
            Box::new(std::io::Cursor::new(raw_stream)),
        );

        let mut buf = Vec::with_capacity(frame_bytes);
        let initial_ptr = buf.as_ptr();
        let initial_cap = buf.capacity();

        assert_eq!(player.next_frame_into(&mut buf), Some(true));
        assert_eq!(buf.len(), frame_bytes);
        assert!(buf.iter().all(|&b| b == 0x11));
        assert_eq!(buf.as_ptr(), initial_ptr);
        assert_eq!(buf.capacity(), initial_cap);

        assert_eq!(player.next_frame_into(&mut buf), Some(true));
        assert_eq!(buf.len(), frame_bytes);
        assert!(buf.iter().all(|&b| b == 0x22));
        assert_eq!(buf.as_ptr(), initial_ptr);
        assert_eq!(buf.capacity(), initial_cap);

        assert_eq!(player.next_frame_into(&mut buf), Some(true));
        assert_eq!(buf.len(), frame_bytes);
        assert!(buf.iter().all(|&b| b == 0x33));
        assert_eq!(buf.as_ptr(), initial_ptr);
        assert_eq!(buf.capacity(), initial_cap);

        // Clean EOF returns Some(false) and preserves buffer capacity.
        assert_eq!(player.next_frame_into(&mut buf), Some(false));
        assert!(buf.is_empty());
        assert_eq!(buf.capacity(), initial_cap);
        assert_eq!(player.next_frame_into(&mut buf), Some(false));

        // I/O error returns None cleanly.
        struct FailingReader;
        impl Read for FailingReader {
            fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(
                    ErrorKind::BrokenPipe,
                    "synthetic read error",
                ))
            }
        }
        let mut failing = StreamingVideoPlayer::from_reader_for_test(
            width,
            height,
            30.0,
            Box::new(FailingReader),
        );
        assert_eq!(failing.next_frame_into(&mut buf), None);
        assert!(buf.is_empty());
        assert_eq!(buf.capacity(), initial_cap);
    }

    #[test]
    fn interactive_streaming_reuses_frame_scratch_across_advances() {
        let width = 4_u32;
        let height = 4_u32;
        let frame_bytes = (width * height * 4) as usize;
        let mut raw_stream = Vec::with_capacity(frame_bytes * 3);
        raw_stream.extend(std::iter::repeat_n(10_u8, frame_bytes));
        raw_stream.extend(std::iter::repeat_n(20_u8, frame_bytes));
        raw_stream.extend(std::iter::repeat_n(30_u8, frame_bytes));

        let mut player = StreamingVideoPlayer::from_reader_for_test(
            width,
            height,
            10.0,
            Box::new(std::io::Cursor::new(raw_stream)),
        );
        let mut frame_scratch = Vec::with_capacity(frame_bytes);
        assert_eq!(player.next_frame_into(&mut frame_scratch), Some(true));
        let scratch_ptr = frame_scratch.as_ptr();
        let scratch_cap = frame_scratch.capacity();

        let mut playback = InteractiveVideoPlayback {
            source: InteractiveVideoSource::Streaming {
                player,
                has_frame: true,
            },
            frame_scratch,
            pending_audio: None,
            audio: None,
            current_frame_index: 0,
            elapsed_ms: 0.0,
            paused: false,
            finished: false,
            skipped: false,
        };

        assert_eq!(playback.current_frame().unwrap()[0], 10);
        assert_eq!(playback.advance(110).unwrap()[0], 20);
        assert_eq!(playback.frame_scratch.as_ptr(), scratch_ptr);
        assert_eq!(playback.frame_scratch.capacity(), scratch_cap);

        assert_eq!(playback.advance(100).unwrap()[0], 30);
        assert_eq!(playback.frame_scratch.as_ptr(), scratch_ptr);
        assert_eq!(playback.frame_scratch.capacity(), scratch_cap);

        // Advancing past final frame finishes cleanly.
        assert!(playback.advance(100).is_none());
        assert!(playback.finished);
    }

    #[test]
    fn audio_clock_sync_clamps_cleanly_and_falls_back_to_wall_clock() {
        // Without an active audio clock (headless/muted), falls back to clamped wall-clock dt_ms.
        assert_eq!(sync_video_elapsed_ms(100.0, 16, None), 116.0);
        assert_eq!(
            sync_video_elapsed_ms(100.0, 5_000, None),
            100.0 + f64::from(MAX_VIDEO_ADVANCE_DT_MS)
        );

        // Small jitter within deadband (±15 ms) leaves wall-clock pacing untouched.
        assert_eq!(sync_video_elapsed_ms(100.0, 16, Some(125)), 116.0);
        assert_eq!(sync_video_elapsed_ms(100.0, 16, Some(105)), 116.0);

        // Audio ahead by 60 ms gently steers forward by half drift (+30 ms).
        assert_eq!(sync_video_elapsed_ms(100.0, 16, Some(176)), 146.0);

        // Audio far ahead is clamped to AV_SYNC_MAX_CORRECTION_MS and MAX_VIDEO_ADVANCE_DT_MS.
        assert_eq!(
            sync_video_elapsed_ms(100.0, 16, Some(10_000)),
            116.0 + AV_SYNC_MAX_CORRECTION_MS
        );
        assert_eq!(
            sync_video_elapsed_ms(100.0, 250, Some(10_000)),
            100.0 + f64::from(MAX_VIDEO_ADVANCE_DT_MS)
        );

        // Audio lagging behind gently slows down and NEVER rewinds below prev_elapsed_ms.
        assert_eq!(sync_video_elapsed_ms(100.0, 16, Some(80)), 100.0);
        assert_eq!(sync_video_elapsed_ms(500.0, 16, Some(10)), 500.0);

        // Silent/inactive VideoAudioPlayer reports None for audio_elapsed_ms.
        let silent = VideoAudioPlayer::start(Vec::new());
        assert_eq!(silent.audio_elapsed_ms(), None);

        // Sample-to-ms math matches 44.1 kHz exactly.
        assert_eq!(frames_to_elapsed_ms(0), 0);
        assert_eq!(frames_to_elapsed_ms(44_100), 1_000);
        assert_eq!(frames_to_elapsed_ms(22_050), 500);
    }
}
