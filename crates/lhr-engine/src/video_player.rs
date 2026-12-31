#![forbid(unsafe_code)]
//! Real video playback (`PlayLogo` `GAME 0x55d460` / `IShow`).
//!
//! Provides:
//! - Startup logo & intro video definitions matching `game/Main.cpp:1199-1203`.
//! - Exact `PlayLogo` letterbox & multi-monitor rectangle calculation (`game/tools.cpp:85-100`).
//! - Case-insensitive video path resolution (`.avi` -> `.bik` -> `.mp4`) with traversal rejection.
//! - Pure-Rust uncompressed RIFF/AVI (`BI_RGB` 24-bit / 32-bit + PCM `01wb` audio) decoding and
//!   streaming via [`NativeAviBackend`], with [`FfmpegCliBackend`] (`ffprobe`/`ffmpeg`) fallback
//!   for `.bik`, compressed `.avi`, `.mp4`, etc.
//! - Letterboxed RGBA8 blitting onto an opaque black canvas for DX12 upload or PNG capture.
//! - Frame-timed playback state with pause, finish, and user skip support.

use std::cell::RefCell;
use std::fmt;
use std::fs;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

use crate::runtime_audio::DeviceAudioOutput;
use crate::session_vehicle_audio_bridge::mafia_music::resample_stereo_pcm;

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

/// Maximum RIFF/AVI `hdrl` header list size read into memory when probing or streaming (4 MiB).
const MAX_AVI_HDRL_BYTES: u64 = 4 * 1024 * 1024;

/// Maximum nesting depth of RIFF/AVI `LIST 'rec '` containers inside `movi`.
const MAX_AVI_REC_DEPTH: usize = 16;

/// Maximum raw DIB payload accepted for a single native AVI frame (16 MiB).
const MAX_NATIVE_AVI_FRAME_CHUNK_BYTES: usize = 16 * 1024 * 1024;

/// Maximum decoded stereo `f32` PCM buffer budget for native AVI audio (64 MiB).
const MAX_NATIVE_AVI_AUDIO_DECODE_BYTES: usize = 64 * 1024 * 1024;

/// Maximum stereo `f32` frames fitting within [`MAX_NATIVE_AVI_AUDIO_DECODE_BYTES`].
const MAX_NATIVE_AVI_AUDIO_FRAMES: usize =
    MAX_NATIVE_AVI_AUDIO_DECODE_BYTES / (VIDEO_AUDIO_CHANNELS * std::mem::size_of::<f32>());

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

thread_local! {
    static LAST_MISSING_EXTERNAL_TOOL_HINT: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn record_missing_external_tool_hint(err: &VideoDecodeError) {
    if let VideoDecodeError::ExternalToolMissing { .. } = err {
        let hint = err.to_string();
        LAST_MISSING_EXTERNAL_TOOL_HINT.with(|cell| {
            *cell.borrow_mut() = Some(hint);
        });
    }
}

/// Returns the most recent user-facing hint recorded on the current thread when optional
/// `ffprobe`/`ffmpeg` was missing on `PATH` while opening a cinematic.
#[must_use]
pub fn last_missing_external_tool_hint() -> Option<String> {
    LAST_MISSING_EXTERNAL_TOOL_HINT.with(|cell| cell.borrow().clone())
}

/// Returns and clears the most recent user-facing hint recorded on the current thread when
/// optional `ffprobe`/`ffmpeg` was missing on `PATH` while opening a cinematic.
#[must_use]
pub fn take_last_missing_external_tool_hint() -> Option<String> {
    LAST_MISSING_EXTERNAL_TOOL_HINT.with(|cell| cell.borrow_mut().take())
}

/// Clears any recorded missing external tool hint on the current thread.
pub fn clear_missing_external_tool_hint() {
    LAST_MISSING_EXTERNAL_TOOL_HINT.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// Formats a 4-byte media FourCC into a human-readable ASCII code (e.g. `"IV50"`, `"BIKi"`,
/// `"MJPG"`) or hex representation when non-printable.
#[must_use]
pub fn format_fourcc(fourcc: [u8; 4]) -> String {
    if fourcc == [0, 0, 0, 0] {
        return "BI_RGB".to_string();
    }
    if fourcc.iter().all(|&b| (0x20..=0x7E).contains(&b)) && fourcc.iter().any(u8::is_ascii_graphic)
    {
        return String::from_utf8_lossy(&fourcc).into_owned();
    }
    format!("0x{:08X}", u32::from_le_bytes(fourcc))
}

/// Structured error type for video probing, buffered decoding, and streaming backends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoDecodeError {
    /// Target video file does not exist or is not a regular file.
    FileNotFound { path: PathBuf },
    /// Caller supplied an invalid decode parameter (e.g. `max_frames == 0`).
    InvalidArgument { detail: String },
    /// Container or video stream uses a codec not supported by the selected backend.
    UnsupportedCodec { codec: String, path: PathBuf },
    /// Optional external CLI decoder (`ffprobe`/`ffmpeg`) was not found on `PATH`.
    ExternalToolMissing {
        tool: &'static str,
        path: PathBuf,
        detail: String,
    },
    /// Container framing, headers, dimensions, or frame payload are malformed or unsupported.
    ContainerError { detail: String },
    /// Filesystem or process-spawning I/O error.
    Io {
        context: &'static str,
        detail: String,
    },
    /// External CLI tool exited with a non-zero status.
    ProcessFailed {
        tool: &'static str,
        status: String,
        stderr: String,
    },
}

impl VideoDecodeError {
    /// Returns `true` when this error indicates a missing optional `ffmpeg`/`ffprobe` binary.
    #[must_use]
    pub const fn is_external_tool_missing(&self) -> bool {
        matches!(self, Self::ExternalToolMissing { .. })
    }

    /// Returns a user-facing hint string when this error is [`Self::ExternalToolMissing`].
    #[must_use]
    pub fn missing_external_tool_hint(&self) -> Option<String> {
        self.is_external_tool_missing().then(|| self.to_string())
    }
}

impl fmt::Display for VideoDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FileNotFound { path } => {
                write!(f, "video file does not exist: {}", path.display())
            }
            Self::InvalidArgument { detail } => f.write_str(detail),
            Self::UnsupportedCodec { codec, path } => {
                write!(f, "unsupported video codec '{codec}' in {}", path.display())
            }
            Self::ExternalToolMissing { tool, path, detail } => write!(
                f,
                "optional external tool '{tool}' not found on PATH while opening {} \
                 (install ffmpeg/ffprobe on PATH to decode retail .bik/.avi cinematics): {detail}",
                path.display()
            ),
            Self::ContainerError { detail } => f.write_str(detail),
            Self::Io { context, detail } => write!(f, "{context}: {detail}"),
            Self::ProcessFailed {
                tool,
                status,
                stderr,
            } => {
                let trimmed = stderr.trim();
                if trimmed.is_empty() {
                    write!(f, "{tool} exited with {status}")
                } else {
                    write!(f, "{tool} exited with {status}: {trimmed}")
                }
            }
        }
    }
}

impl std::error::Error for VideoDecodeError {}

impl From<VideoDecodeError> for String {
    fn from(err: VideoDecodeError) -> Self {
        err.to_string()
    }
}

/// Probed container/stream metadata reported by a [`VideoDecoderBackend`].
#[derive(Clone, Debug, PartialEq)]
pub struct VideoStreamInfo {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec_fourcc: Option<[u8; 4]>,
    pub has_audio: bool,
}

/// Pluggable video decoder backend capable of probing, buffered RGBA8 decoding, and on-demand
/// RGBA8 streaming.
pub trait VideoDecoderBackend: Send + Sync {
    /// Stable short backend identifier (e.g. `"native-avi"`, `"ffmpeg-cli"`).
    fn name(&self) -> &'static str;

    /// Probes stream dimensions, frame rate, codec FourCC, and audio presence without decoding
    /// all video frames.
    fn probe(&self, path: &Path) -> Result<VideoStreamInfo, VideoDecodeError>;

    /// Decodes up to `max_frames` RGBA8 frames (plus any decodable audio track) into memory.
    fn decode_buffered(
        &self,
        path: &Path,
        max_frames: usize,
    ) -> Result<DecodedVideo, VideoDecodeError>;

    /// Opens an incremental RGBA8 [`StreamingVideoPlayer`] over `path`.
    fn open_streaming(&self, path: &Path) -> Result<StreamingVideoPlayer, VideoDecodeError>;
}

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

static EXTRACTED_VIDEO_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
enum ResolvedVideoSource {
    Loose(PathBuf),
    ExtractedTemp(PathBuf),
}

/// Resolved video file ready for playback.
///
/// Holds either a loose file path on disk (zero temp-file overhead) or a
/// temporary file extracted from a Mafia `A*.dta` archive that is automatically
/// removed when this handle is dropped.
#[derive(Debug)]
pub struct ResolvedVideoFile {
    source: ResolvedVideoSource,
}

impl ResolvedVideoFile {
    /// Wraps a loose video file path on disk.
    #[must_use]
    pub fn loose(path: PathBuf) -> Self {
        Self {
            source: ResolvedVideoSource::Loose(path),
        }
    }

    /// Wraps a temporary video file extracted from a DTA archive.
    /// The temporary file is removed automatically when this handle is dropped.
    #[must_use]
    pub fn extracted(temp_path: PathBuf) -> Self {
        Self {
            source: ResolvedVideoSource::ExtractedTemp(temp_path),
        }
    }

    /// Returns the path to the resolved video file.
    #[must_use]
    pub fn path(&self) -> &Path {
        match &self.source {
            ResolvedVideoSource::Loose(path) | ResolvedVideoSource::ExtractedTemp(path) => {
                path.as_path()
            }
        }
    }

    /// Returns `true` when this video was extracted from a DTA archive into a
    /// temporary file, or `false` when it references a loose file on disk.
    #[must_use]
    pub fn is_extracted_from_dta(&self) -> bool {
        matches!(self.source, ResolvedVideoSource::ExtractedTemp(_))
    }
}

impl AsRef<Path> for ResolvedVideoFile {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}

impl Drop for ResolvedVideoFile {
    fn drop(&mut self) {
        if let ResolvedVideoSource::ExtractedTemp(ref path) = self.source {
            let _ = fs::remove_file(path);
        }
    }
}

fn write_extracted_video_temp_file(bytes: &[u8], ext: &str) -> Option<PathBuf> {
    let sanitized_ext: String = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let suffix = if sanitized_ext.is_empty() {
        "bin"
    } else {
        sanitized_ext.as_str()
    };
    let temp_dir = std::env::temp_dir();
    let pid = std::process::id();

    for _ in 0..64 {
        let seq = EXTRACTED_VIDEO_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = temp_dir.join(format!("lhr-fmv-{pid}-{seq}.{suffix}"));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temp_path) {
            Ok(mut file) => {
                if file.write_all(bytes).is_err() {
                    drop(file);
                    let _ = fs::remove_file(&temp_path);
                    return None;
                }
                return Some(temp_path);
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// Resolves a video from loose files under `root` first, falling back to
/// Mafia `A*.dta` archives via `installation`.
///
/// - Rejects empty names, null bytes, and path traversal (`..`).
/// - First calls [`resolve_video_path`] — if a loose file exists on disk,
///   returns [`ResolvedVideoFile::loose`] immediately with zero temp-file
///   overhead.
/// - Otherwise probes `installation.read_optional(&candidate)` across standard
///   Mafia video paths (`videos/<stem>.avi`, `videos/<stem>.bik`,
///   `videos/<stem>.mp4`, `movies/<stem>.avi`, `movies/<stem>.bik`,
///   `movies/<stem>.mp4`, `<stem>.avi`, `<stem>.bik`, `<stem>.mp4` — or
///   `<name>` directly if it already has an extension).
/// - If found in a DTA archive, writes the bytes to a unique private temporary
///   file preserving the original extension and returns
///   [`ResolvedVideoFile::extracted`], which deletes the temp file on [`Drop`].
#[must_use]
pub fn resolve_video_from_installation(
    installation: &lhr_assets::Installation,
    root: &Path,
    name: &str,
) -> Option<ResolvedVideoFile> {
    let trimmed = name.trim();
    if trimmed.is_empty() || contains_path_traversal(trimmed) {
        return None;
    }

    if let Some(loose) = resolve_video_path(root, trimmed) {
        return Some(ResolvedVideoFile::loose(loose));
    }

    let name_path = Path::new(trimmed);
    if has_root_or_prefix(name_path) {
        return None;
    }

    let normalized = trimmed.replace('\\', "/");
    let mut candidates: Vec<(String, String)> = Vec::new();
    if let Some(ext_os) = Path::new(&normalized).extension() {
        let ext = ext_os.to_str().unwrap_or("bin").to_string();
        if normalized.contains('/') {
            candidates.push((normalized, ext));
        } else {
            candidates.push((format!("videos/{normalized}"), ext.clone()));
            candidates.push((format!("movies/{normalized}"), ext.clone()));
            candidates.push((normalized, ext));
        }
    } else {
        let stem = normalized.strip_suffix('.').unwrap_or(&normalized);
        if stem.is_empty() {
            return None;
        }
        if stem.contains('/') {
            for ext in ["avi", "bik", "mp4"] {
                candidates.push((format!("{stem}.{ext}"), ext.to_string()));
            }
        } else {
            for prefix in ["videos/", "movies/", ""] {
                for ext in ["avi", "bik", "mp4"] {
                    candidates.push((format!("{prefix}{stem}.{ext}"), ext.to_string()));
                }
            }
        }
    }

    for (candidate, ext) in candidates {
        if let Ok(Some(bytes)) = installation.read_optional(&candidate) {
            let temp_path = write_extracted_video_temp_file(&bytes, &ext)?;
            return Some(ResolvedVideoFile::extracted(temp_path));
        }
    }

    None
}

/// Decoded in-memory video frames in tightly packed RGBA8 format (`width * height * 4` bytes each)
/// plus an optional interleaved 44.1 kHz stereo `f32` audio track.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedVideo {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub frames_rgba: Vec<Vec<u8>>,
    /// Interleaved 44.1 kHz stereo `f32` PCM samples, empty when no decodable audio track is present.
    pub audio_pcm: Vec<f32>,
}

fn combine_backend_errors(
    avi_err: VideoDecodeError,
    ffmpeg_err: VideoDecodeError,
) -> VideoDecodeError {
    match ffmpeg_err {
        VideoDecodeError::ExternalToolMissing { tool, path, detail } => {
            let enriched_detail = match avi_err {
                VideoDecodeError::UnsupportedCodec { codec, .. } => {
                    format!("codec '{codec}' is not natively supported ({detail})")
                }
                _ => detail,
            };
            let combined = VideoDecodeError::ExternalToolMissing {
                tool,
                path,
                detail: enriched_detail,
            };
            record_missing_external_tool_hint(&combined);
            combined
        }
        other => other,
    }
}

/// Probes a video file's dimensions, frame rate, codec FourCC, and audio presence using
/// [`NativeAviBackend`] first and falling back to [`FfmpegCliBackend`].
pub fn probe_video_file_typed(path: &Path) -> Result<VideoStreamInfo, VideoDecodeError> {
    clear_missing_external_tool_hint();
    if !path.is_file() {
        return Err(VideoDecodeError::FileNotFound {
            path: path.to_path_buf(),
        });
    }
    match NativeAviBackend.probe(path) {
        Ok(info) => Ok(info),
        Err(avi_err) => FfmpegCliBackend::new()
            .probe(path)
            .map_err(|ffmpeg_err| combine_backend_errors(avi_err, ffmpeg_err)),
    }
}

/// Typed variant of [`decode_video_file`] returning structured [`VideoDecodeError`] diagnostics.
///
/// Strategy:
/// 1. Tries [`NativeAviBackend`] (pure-Rust uncompressed RIFF/AVI `BI_RGB` video + `01wb` PCM
///    audio) first with zero external dependencies.
/// 2. Falls back to [`FfmpegCliBackend`] (`ffprobe` + `ffmpeg` on `PATH`) for `.bik`, compressed
///    `.avi`, `.mp4`, etc.
pub fn decode_video_file_typed(
    path: &Path,
    max_frames: usize,
) -> Result<DecodedVideo, VideoDecodeError> {
    clear_missing_external_tool_hint();
    let effective_max_frames = max_frames.min(MAX_DECODED_FRAMES);
    if effective_max_frames == 0 {
        return Err(VideoDecodeError::InvalidArgument {
            detail: "max_frames must be greater than 0".to_string(),
        });
    }
    if !path.is_file() {
        return Err(VideoDecodeError::FileNotFound {
            path: path.to_path_buf(),
        });
    }

    match NativeAviBackend.decode_buffered(path, effective_max_frames) {
        Ok(decoded) => Ok(decoded),
        Err(avi_err) => FfmpegCliBackend::new()
            .decode_buffered(path, effective_max_frames)
            .map_err(|ffmpeg_err| combine_backend_errors(avi_err, ffmpeg_err)),
    }
}

/// Decodes a video file into RGBA8 frames, bounded by `max_frames` (clamped to
/// [`MAX_DECODED_FRAMES`]) and [`MAX_VIDEO_WIDTH`] x [`MAX_VIDEO_HEIGHT`].
///
/// Strategy:
/// 1. Tries the built-in pure-Rust uncompressed RIFF/AVI (`BI_RGB` 24-bit/32-bit `00db`/`00dc`
///    and PCM `01wb` audio) decoder first so uncompressed `.avi` files work with zero external
///    dependencies.
/// 2. Falls back to `ffprobe` + `ffmpeg` on `PATH` for `.bik`, compressed `.avi`, `.mp4`, etc.
pub fn decode_video_file(path: &Path, max_frames: usize) -> Result<DecodedVideo, String> {
    decode_video_file_typed(path, max_frames).map_err(String::from)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AviAudioFormat {
    stream_index: u32,
    format_tag: u16,
    channels: u16,
    sample_rate: u32,
    block_align: u16,
    bits_per_sample: u16,
}

impl AviAudioFormat {
    fn is_native_pcm(self) -> bool {
        if self.format_tag != 1
            || !(self.channels == 1 || self.channels == 2)
            || !(self.bits_per_sample == 8 || self.bits_per_sample == 16)
            || !(1..=384_000).contains(&self.sample_rate)
        {
            return false;
        }
        let expected_align = self.channels * (self.bits_per_sample / 8);
        self.block_align == 0 || self.block_align == expected_align
    }

    fn frame_stride(self) -> usize {
        usize::from(self.channels) * usize::from(self.bits_per_sample / 8)
    }
}

#[derive(Debug, Default, Clone)]
struct AviHeaderInfo {
    width: u32,
    height: u32,
    top_down: bool,
    bit_count: u16,
    compression: u32,
    video_handler_fourcc: Option<[u8; 4]>,
    has_video_format: bool,
    video_stream_index: Option<u32>,
    fps: Option<f64>,
    avih_fps: Option<f64>,
    audio_stream_index: Option<u32>,
    audio_format: Option<AviAudioFormat>,
}

impl AviHeaderInfo {
    fn effective_fps(&self) -> f64 {
        self.fps.or(self.avih_fps).unwrap_or(30.0)
    }

    fn codec_fourcc(&self) -> Option<[u8; 4]> {
        if self.compression != 0 {
            Some(self.compression.to_le_bytes())
        } else {
            self.video_handler_fourcc
                .filter(|&f| f != [0, 0, 0, 0])
                .or(Some([0, 0, 0, 0]))
        }
    }

    fn to_stream_info(&self) -> VideoStreamInfo {
        VideoStreamInfo {
            width: self.width,
            height: self.height,
            fps: self.effective_fps(),
            codec_fourcc: self.codec_fourcc(),
            has_audio: self.audio_stream_index.is_some() || self.audio_format.is_some(),
        }
    }

    fn validate_dimensions(&self) -> Result<(), VideoDecodeError> {
        if !self.has_video_format {
            return Err(VideoDecodeError::ContainerError {
                detail: "AVI missing video stream format (strf)".to_string(),
            });
        }
        if self.width == 0 || self.height == 0 {
            return Err(VideoDecodeError::ContainerError {
                detail: "AVI has zero dimensions".to_string(),
            });
        }
        if self.width > MAX_VIDEO_WIDTH || self.height > MAX_VIDEO_HEIGHT {
            return Err(VideoDecodeError::ContainerError {
                detail: format!(
                    "AVI dimensions {}x{} exceed maximum {}x{}",
                    self.width, self.height, MAX_VIDEO_WIDTH, MAX_VIDEO_HEIGHT
                ),
            });
        }
        Ok(())
    }

    fn validate_native_video(&self, path: &Path) -> Result<(), VideoDecodeError> {
        self.validate_dimensions()?;
        if self.compression != 0 {
            return Err(VideoDecodeError::UnsupportedCodec {
                codec: format_fourcc(self.compression.to_le_bytes()),
                path: path.to_path_buf(),
            });
        }
        if self.bit_count != 24 && self.bit_count != 32 {
            return Err(VideoDecodeError::ContainerError {
                detail: format!(
                    "AVI bit depth {} unsupported natively (expected 24 or 32)",
                    self.bit_count
                ),
            });
        }
        Ok(())
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AviStreamKind {
    Unknown,
    Video,
    Audio,
}

fn parse_strl_chunks(data: &[u8], stream_index: u32, info: &mut AviHeaderInfo) {
    let mut pos = 0_usize;
    let mut stream_kind = AviStreamKind::Unknown;

    while pos + 8 <= data.len() {
        let fourcc = &data[pos..pos + 4];
        let size = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(data.len());
        let payload = &data[pos..end];

        if fourcc == b"strh" && payload.len() >= 28 {
            match &payload[0..4] {
                b"vids" => {
                    stream_kind = AviStreamKind::Video;
                    if info.video_stream_index.is_none() {
                        info.video_stream_index = Some(stream_index);
                        info.video_handler_fourcc =
                            Some([payload[4], payload[5], payload[6], payload[7]]);
                        let scale = read_u32_le(payload, 20).unwrap_or(0);
                        let rate = read_u32_le(payload, 24).unwrap_or(0);
                        if scale > 0 && rate > 0 {
                            let fps = f64::from(rate) / f64::from(scale);
                            if fps.is_finite() && fps > 0.0 {
                                info.fps = Some(fps);
                            }
                        }
                    }
                }
                b"auds" => {
                    stream_kind = AviStreamKind::Audio;
                    if info.audio_stream_index.is_none() {
                        info.audio_stream_index = Some(stream_index);
                    }
                }
                _ => {
                    stream_kind = AviStreamKind::Unknown;
                }
            }
        } else if fourcc == b"strf" {
            match stream_kind {
                AviStreamKind::Video
                    if info.video_stream_index == Some(stream_index) && payload.len() >= 40 =>
                {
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
                AviStreamKind::Audio
                    if info.audio_stream_index == Some(stream_index)
                        && info.audio_format.is_none()
                        && payload.len() >= 16 =>
                {
                    let format_tag = read_u16_le(payload, 0).unwrap_or(0);
                    let channels = read_u16_le(payload, 2).unwrap_or(0);
                    let sample_rate = read_u32_le(payload, 4).unwrap_or(0);
                    let block_align = read_u16_le(payload, 12).unwrap_or(0);
                    let bits_per_sample = read_u16_le(payload, 14).unwrap_or(0);
                    info.audio_format = Some(AviAudioFormat {
                        stream_index,
                        format_tag,
                        channels,
                        sample_rate,
                        block_align,
                        bits_per_sample,
                    });
                }
                _ => {}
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
                let fps = 1_000_000.0_f64 / f64::from(microsec_per_frame);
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

fn is_matching_audio_chunk(fourcc: &[u8], expected_stream: u32) -> bool {
    if fourcc.len() != 4 || &fourcc[2..4] != b"wb" {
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

fn max_avi_pcm_out_frames() -> usize {
    (MAX_VIDEO_AUDIO_SAMPLES / VIDEO_AUDIO_CHANNELS).min(MAX_NATIVE_AVI_AUDIO_FRAMES)
}

fn max_avi_pcm_src_frames(fmt: AviAudioFormat) -> usize {
    if !fmt.is_native_pcm() {
        return 0;
    }
    let max_out_frames = max_avi_pcm_out_frames();
    if fmt.sample_rate == VIDEO_AUDIO_SAMPLE_RATE {
        return max_out_frames;
    }
    let scaled = (((max_out_frames as f64) * f64::from(fmt.sample_rate)
        / f64::from(VIDEO_AUDIO_SAMPLE_RATE))
    .ceil() as usize)
        .saturating_add(4);
    scaled.min(MAX_NATIVE_AVI_AUDIO_FRAMES)
}

fn max_raw_avi_audio_bytes(fmt: AviAudioFormat) -> usize {
    if !fmt.is_native_pcm() {
        return 0;
    }
    max_avi_pcm_src_frames(fmt)
        .saturating_mul(fmt.frame_stride())
        .min(MAX_AVI_FILE_BYTES as usize)
}

fn decode_avi_pcm_audio(raw_audio: &[u8], fmt: AviAudioFormat) -> Vec<f32> {
    if !fmt.is_native_pcm() || raw_audio.is_empty() {
        return Vec::new();
    }
    let frame_stride = fmt.frame_stride();
    if frame_stride == 0 {
        return Vec::new();
    }
    let src_frames = raw_audio.len() / frame_stride;
    if src_frames == 0 {
        return Vec::new();
    }
    let max_out_frames = max_avi_pcm_out_frames();
    let max_src_frames = max_avi_pcm_src_frames(fmt);
    let take_frames = src_frames.min(max_src_frames);
    let slice = &raw_audio[..take_frames * frame_stride];

    let mut stereo = Vec::with_capacity(take_frames.saturating_mul(VIDEO_AUDIO_CHANNELS));
    match (fmt.bits_per_sample, fmt.channels) {
        (8, 1) => {
            for &b in slice {
                let s = ((f32::from(b) - 128.0) / 128.0).clamp(-1.0, 1.0);
                stereo.push(s);
                stereo.push(s);
            }
        }
        (8, 2) => {
            for &pair in slice.as_chunks::<2>().0 {
                stereo.push(((f32::from(pair[0]) - 128.0) / 128.0).clamp(-1.0, 1.0));
                stereo.push(((f32::from(pair[1]) - 128.0) / 128.0).clamp(-1.0, 1.0));
            }
        }
        (16, 1) => {
            for &sample in slice.as_chunks::<2>().0 {
                let s = (f32::from(i16::from_le_bytes(sample)) / 32_768.0).clamp(-1.0, 1.0);
                stereo.push(s);
                stereo.push(s);
            }
        }
        (16, 2) => {
            for &frame in slice.as_chunks::<4>().0 {
                let l = (f32::from(i16::from_le_bytes([frame[0], frame[1]])) / 32_768.0)
                    .clamp(-1.0, 1.0);
                let r = (f32::from(i16::from_le_bytes([frame[2], frame[3]])) / 32_768.0)
                    .clamp(-1.0, 1.0);
                stereo.push(l);
                stereo.push(r);
            }
        }
        _ => return Vec::new(),
    }

    if fmt.sample_rate == VIDEO_AUDIO_SAMPLE_RATE {
        return stereo;
    }

    resample_stereo_pcm(
        &stereo,
        fmt.sample_rate,
        VIDEO_AUDIO_SAMPLE_RATE,
        max_out_frames,
    )
}

fn avi_dib_required_bytes(
    width: u32,
    height: u32,
    bit_count: u16,
) -> Result<usize, VideoDecodeError> {
    let w = width as usize;
    let h = height as usize;
    let stride = match bit_count {
        24 => {
            let row_bytes = w
                .checked_mul(3)
                .ok_or_else(|| VideoDecodeError::ContainerError {
                    detail: "row stride overflow".to_string(),
                })?;
            row_bytes.checked_add(3).map(|v| v & !3).ok_or_else(|| {
                VideoDecodeError::ContainerError {
                    detail: "row stride overflow".to_string(),
                }
            })?
        }
        32 => w
            .checked_mul(4)
            .ok_or_else(|| VideoDecodeError::ContainerError {
                detail: "row stride overflow".to_string(),
            })?,
        other => {
            return Err(VideoDecodeError::ContainerError {
                detail: format!("unsupported AVI BI_RGB bit depth: {other}"),
            });
        }
    };
    let needed = stride
        .checked_mul(h)
        .ok_or_else(|| VideoDecodeError::ContainerError {
            detail: "frame buffer overflow".to_string(),
        })?;
    if needed > MAX_NATIVE_AVI_FRAME_CHUNK_BYTES {
        return Err(VideoDecodeError::ContainerError {
            detail: format!(
                "AVI DIB frame size {needed} exceeds cap {MAX_NATIVE_AVI_FRAME_CHUNK_BYTES}"
            ),
        });
    }
    Ok(needed)
}

fn decode_avi_dib_frame_into(
    payload: &[u8],
    width: u32,
    height: u32,
    bit_count: u16,
    top_down: bool,
    rgba: &mut Vec<u8>,
) -> Result<(), VideoDecodeError> {
    let w = width as usize;
    let h = height as usize;
    let rgba_len = w
        .checked_mul(h)
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| VideoDecodeError::ContainerError {
            detail: "frame size overflow".to_string(),
        })?;
    rgba.resize(rgba_len, 0);

    match bit_count {
        24 => {
            let row_bytes = w
                .checked_mul(3)
                .ok_or_else(|| VideoDecodeError::ContainerError {
                    detail: "row stride overflow".to_string(),
                })?;
            let stride = row_bytes.div_ceil(4) * 4;
            let needed = stride
                .checked_mul(h)
                .ok_or_else(|| VideoDecodeError::ContainerError {
                    detail: "frame buffer overflow".to_string(),
                })?;
            if payload.len() < needed {
                return Err(VideoDecodeError::ContainerError {
                    detail: format!(
                        "truncated 24-bit AVI frame: got {} bytes, need {}",
                        payload.len(),
                        needed
                    ),
                });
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
            Ok(())
        }
        32 => {
            let stride = w
                .checked_mul(4)
                .ok_or_else(|| VideoDecodeError::ContainerError {
                    detail: "row stride overflow".to_string(),
                })?;
            let needed = stride
                .checked_mul(h)
                .ok_or_else(|| VideoDecodeError::ContainerError {
                    detail: "frame buffer overflow".to_string(),
                })?;
            if payload.len() < needed {
                return Err(VideoDecodeError::ContainerError {
                    detail: format!(
                        "truncated 32-bit AVI frame: got {} bytes, need {}",
                        payload.len(),
                        needed
                    ),
                });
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
            Ok(())
        }
        other => Err(VideoDecodeError::ContainerError {
            detail: format!("unsupported AVI BI_RGB bit depth: {other}"),
        }),
    }
}

fn decode_avi_dib_frame(
    payload: &[u8],
    width: u32,
    height: u32,
    bit_count: u16,
    top_down: bool,
) -> Result<Vec<u8>, VideoDecodeError> {
    let mut rgba = Vec::new();
    decode_avi_dib_frame_into(payload, width, height, bit_count, top_down, &mut rgba)?;
    Ok(rgba)
}

fn collect_movi_chunks(
    data: &[u8],
    info: &AviHeaderInfo,
    expected_video_stream: u32,
    max_frames: usize,
    audio_stream: Option<(u32, usize)>,
    frames: &mut Vec<Vec<u8>>,
    raw_audio: &mut Vec<u8>,
) -> Result<(), VideoDecodeError> {
    let mut stack: Vec<(usize, usize)> = Vec::with_capacity(2);
    stack.push((data.len(), data.len()));
    let mut pos = 0_usize;

    while let Some(&(active_end, pop_next)) = stack.last() {
        let audio_done = audio_stream.is_none_or(|(_, cap)| raw_audio.len() >= cap);
        if frames.len() >= max_frames && audio_done {
            break;
        }
        if pos.saturating_add(8) > active_end {
            stack.pop();
            pos = if let Some(&(parent_end, _)) = stack.last() {
                pop_next.min(parent_end)
            } else {
                pop_next
            };
            continue;
        }

        let fourcc = &data[pos..pos + 4];
        let size = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(size).min(active_end);
        let next_pos = payload_end.saturating_add(size & 1);
        let payload = &data[payload_start..payload_end];

        if fourcc == b"LIST" && payload.len() >= 4 && &payload[0..4] == b"rec " {
            if stack.len() >= MAX_AVI_REC_DEPTH {
                return Err(VideoDecodeError::ContainerError {
                    detail: format!(
                        "AVI movi LIST 'rec ' nesting exceeds maximum depth {MAX_AVI_REC_DEPTH}"
                    ),
                });
            }
            stack.push((payload_end, next_pos));
            pos = payload_start + 4;
            continue;
        }

        if frames.len() < max_frames
            && is_matching_video_chunk(fourcc, expected_video_stream)
            && !payload.is_empty()
        {
            let frame = decode_avi_dib_frame(
                payload,
                info.width,
                info.height,
                info.bit_count,
                info.top_down,
            )?;
            frames.push(frame);
        } else if let Some((expected_audio_stream, max_audio_bytes)) = audio_stream {
            if raw_audio.len() < max_audio_bytes
                && is_matching_audio_chunk(fourcc, expected_audio_stream)
                && !payload.is_empty()
            {
                let take = payload.len().min(max_audio_bytes - raw_audio.len());
                raw_audio.extend_from_slice(&payload[..take]);
            }
        }

        pos = next_pos;
    }
    Ok(())
}

fn classify_non_avi_header(header: &[u8; 12], path: &Path) -> VideoDecodeError {
    if &header[0..3] == b"BIK" || &header[0..3] == b"KB2" {
        return VideoDecodeError::UnsupportedCodec {
            codec: format_fourcc([header[0], header[1], header[2], header[3]]),
            path: path.to_path_buf(),
        };
    }
    if &header[4..8] == b"ftyp" {
        return VideoDecodeError::UnsupportedCodec {
            codec: format_fourcc([header[8], header[9], header[10], header[11]]),
            path: path.to_path_buf(),
        };
    }
    VideoDecodeError::ContainerError {
        detail: "not a RIFF AVI file".to_string(),
    }
}

fn parse_avi_file_layout(
    reader: &mut BufReader<fs::File>,
    file_len: u64,
    path: &Path,
) -> Result<(AviHeaderInfo, Vec<(u64, u64)>), VideoDecodeError> {
    let mut header = [0_u8; 12];
    if file_len < 12 {
        return Err(VideoDecodeError::ContainerError {
            detail: "not a RIFF AVI file".to_string(),
        });
    }
    reader
        .read_exact(&mut header)
        .map_err(|err| VideoDecodeError::Io {
            context: "failed to read video header",
            detail: err.to_string(),
        })?;
    if &header[0..4] != b"RIFF" || &header[8..12] != b"AVI " {
        return Err(classify_non_avi_header(&header, path));
    }

    let riff_size = u64::from(u32::from_le_bytes([
        header[4], header[5], header[6], header[7],
    ]));
    let riff_end = riff_size.saturating_add(8).min(file_len);

    let mut info = AviHeaderInfo::default();
    let mut movi_ranges: Vec<(u64, u64)> = Vec::new();
    let mut pos = 12_u64;

    while pos + 8 <= riff_end {
        reader
            .seek(SeekFrom::Start(pos))
            .map_err(|err| VideoDecodeError::Io {
                context: "failed to seek AVI container",
                detail: err.to_string(),
            })?;
        let mut chunk_hdr = [0_u8; 8];
        reader
            .read_exact(&mut chunk_hdr)
            .map_err(|err| VideoDecodeError::Io {
                context: "failed to read AVI chunk header",
                detail: err.to_string(),
            })?;
        let size = u64::from(u32::from_le_bytes([
            chunk_hdr[4],
            chunk_hdr[5],
            chunk_hdr[6],
            chunk_hdr[7],
        ]));
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(size).min(riff_end);
        let next_pos = payload_end.saturating_add(size & 1);

        if &chunk_hdr[0..4] == b"LIST" && payload_end >= payload_start + 4 {
            let mut list_type = [0_u8; 4];
            reader
                .read_exact(&mut list_type)
                .map_err(|err| VideoDecodeError::Io {
                    context: "failed to read AVI LIST type",
                    detail: err.to_string(),
                })?;
            match &list_type {
                b"hdrl" => {
                    let hdrl_len = payload_end - (payload_start + 4);
                    if hdrl_len > MAX_AVI_HDRL_BYTES {
                        return Err(VideoDecodeError::ContainerError {
                            detail: format!(
                                "AVI hdrl list size {hdrl_len} exceeds cap {MAX_AVI_HDRL_BYTES}"
                            ),
                        });
                    }
                    let mut hdrl_buf = vec![0_u8; hdrl_len as usize];
                    reader
                        .read_exact(&mut hdrl_buf)
                        .map_err(|err| VideoDecodeError::Io {
                            context: "failed to read AVI hdrl list",
                            detail: err.to_string(),
                        })?;
                    parse_hdrl_chunks(&hdrl_buf, &mut info);
                }
                b"movi" => {
                    movi_ranges.push((payload_start + 4, payload_end));
                }
                _ => {}
            }
        }

        pos = next_pos;
    }

    Ok((info, movi_ranges))
}

fn collect_movi_audio_from_reader(
    reader: &mut BufReader<fs::File>,
    movi_ranges: &[(u64, u64)],
    audio_fmt: AviAudioFormat,
) -> Result<Vec<f32>, VideoDecodeError> {
    let max_bytes = max_raw_avi_audio_bytes(audio_fmt);
    if max_bytes == 0 || movi_ranges.is_empty() {
        return Ok(Vec::new());
    }

    let mut raw_audio = Vec::new();
    for &(movi_start, movi_end) in movi_ranges {
        if raw_audio.len() >= max_bytes {
            break;
        }
        let mut stack: Vec<(u64, u64)> = vec![(movi_end, movi_end)];
        let mut pos = movi_start;

        while let Some(&(active_end, pop_next)) = stack.last() {
            if raw_audio.len() >= max_bytes {
                break;
            }
            if pos.saturating_add(8) > active_end {
                stack.pop();
                pos = if let Some(&(parent_end, _)) = stack.last() {
                    pop_next.min(parent_end)
                } else {
                    pop_next
                };
                continue;
            }
            reader
                .seek(SeekFrom::Start(pos))
                .map_err(|err| VideoDecodeError::Io {
                    context: "failed to seek AVI movi audio",
                    detail: err.to_string(),
                })?;
            let mut chunk_hdr = [0_u8; 8];
            reader
                .read_exact(&mut chunk_hdr)
                .map_err(|err| VideoDecodeError::Io {
                    context: "failed to read AVI movi chunk header",
                    detail: err.to_string(),
                })?;
            let size = u64::from(u32::from_le_bytes([
                chunk_hdr[4],
                chunk_hdr[5],
                chunk_hdr[6],
                chunk_hdr[7],
            ]));
            let payload_start = pos + 8;
            let payload_end = payload_start.saturating_add(size).min(active_end);
            let next_pos = payload_end.saturating_add(size & 1);

            if &chunk_hdr[0..4] == b"LIST" && payload_end >= payload_start + 4 {
                let mut list_type = [0_u8; 4];
                reader
                    .read_exact(&mut list_type)
                    .map_err(|err| VideoDecodeError::Io {
                        context: "failed to read AVI rec list type",
                        detail: err.to_string(),
                    })?;
                if &list_type == b"rec " {
                    if stack.len() >= MAX_AVI_REC_DEPTH {
                        return Err(VideoDecodeError::ContainerError {
                            detail: format!(
                                "AVI movi LIST 'rec ' nesting exceeds maximum depth {MAX_AVI_REC_DEPTH}"
                            ),
                        });
                    }
                    stack.push((payload_end, next_pos));
                    pos = payload_start + 4;
                    continue;
                }
            } else if is_matching_audio_chunk(&chunk_hdr[0..4], audio_fmt.stream_index)
                && payload_end > payload_start
            {
                let chunk_len = (payload_end - payload_start) as usize;
                let take = chunk_len.min(max_bytes - raw_audio.len());
                if take > 0 {
                    let prev_len = raw_audio.len();
                    raw_audio.resize(prev_len + take, 0);
                    reader
                        .read_exact(&mut raw_audio[prev_len..prev_len + take])
                        .map_err(|err| VideoDecodeError::Io {
                            context: "failed to read AVI PCM audio chunk",
                            detail: err.to_string(),
                        })?;
                }
            }

            pos = next_pos;
        }
    }

    Ok(decode_avi_pcm_audio(&raw_audio, audio_fmt))
}

fn decode_uncompressed_avi_typed(
    path: &Path,
    bytes: &[u8],
    max_frames: usize,
) -> Result<DecodedVideo, VideoDecodeError> {
    let Some(header) = bytes.first_chunk::<12>() else {
        return Err(VideoDecodeError::ContainerError {
            detail: "not a RIFF AVI file".to_string(),
        });
    };
    if &header[0..4] != b"RIFF" || &header[8..12] != b"AVI " {
        return Err(classify_non_avi_header(header, path));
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

    info.validate_native_video(path)?;

    let frame_bytes = (info.width as usize)
        .checked_mul(info.height as usize)
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| VideoDecodeError::ContainerError {
            detail: "AVI frame byte size overflow".to_string(),
        })?;
    let budget_frames = MAX_DECODED_BYTES / frame_bytes;
    if budget_frames == 0 {
        return Err(VideoDecodeError::ContainerError {
            detail: format!(
                "AVI single frame ({frame_bytes} bytes) exceeds decoded budget {MAX_DECODED_BYTES}"
            ),
        });
    }
    let capped_frames = max_frames.min(budget_frames);

    let expected_video_stream = info.video_stream_index.unwrap_or(0);
    let native_audio = info.audio_format.filter(|fmt| fmt.is_native_pcm());
    let audio_collect_spec =
        native_audio.map(|fmt| (fmt.stream_index, max_raw_avi_audio_bytes(fmt)));

    let mut frames_rgba = Vec::new();
    let mut raw_audio = Vec::new();
    for movi in movi_slices {
        collect_movi_chunks(
            movi,
            &info,
            expected_video_stream,
            capped_frames,
            audio_collect_spec,
            &mut frames_rgba,
            &mut raw_audio,
        )?;
        let audio_done = audio_collect_spec.is_none_or(|(_, cap)| raw_audio.len() >= cap);
        if frames_rgba.len() >= capped_frames && audio_done {
            break;
        }
    }

    if frames_rgba.is_empty() {
        return Err(VideoDecodeError::ContainerError {
            detail: "AVI contains no decodable video frames".to_string(),
        });
    }

    let audio_pcm = match native_audio {
        Some(fmt) => decode_avi_pcm_audio(&raw_audio, fmt),
        None => Vec::new(),
    };

    Ok(DecodedVideo {
        width: info.width,
        height: info.height,
        fps: info.effective_fps() as f32,
        frames_rgba,
        audio_pcm,
    })
}

/// Pure-Rust streaming frame reader for uncompressed RIFF/AVI (`BI_RGB` 24-bit/32-bit) files.
///
/// Streams video frames sequentially from disk using [`BufReader`] + [`Seek`] without buffering
/// the whole movie in memory and with zero `ffprobe`/`ffmpeg` subprocesses. When an uncompressed
/// PCM `auds` (`WAVEFORMATEX` 8-bit/16-bit mono/stereo) track is present, its `01wb` audio chunks
/// are extracted into 44.1 kHz stereo `f32` PCM natively.
pub struct NativeAviStream {
    reader: BufReader<fs::File>,
    info: AviHeaderInfo,
    expected_video_stream: u32,
    frame_bytes: usize,
    required_dib_bytes: usize,
    movi_ranges: Vec<(u64, u64)>,
    movi_index: usize,
    list_stack: Vec<(u64, u64)>,
    current_pos: u64,
    raw_frame_scratch: Vec<u8>,
    audio_pcm: Vec<f32>,
    eof: bool,
}

impl NativeAviStream {
    /// Opens an uncompressed RIFF/AVI file for pure-Rust incremental RGBA8 frame streaming.
    pub fn open(path: &Path) -> Result<Self, VideoDecodeError> {
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }
        let file = fs::File::open(path).map_err(|err| VideoDecodeError::Io {
            context: "failed to open AVI file",
            detail: err.to_string(),
        })?;
        let file_len = file
            .metadata()
            .map_err(|err| VideoDecodeError::Io {
                context: "failed to stat AVI file",
                detail: err.to_string(),
            })?
            .len();
        let mut reader = BufReader::new(file);
        let (info, movi_ranges) = parse_avi_file_layout(&mut reader, file_len, path)?;
        info.validate_native_video(path)?;
        if movi_ranges.is_empty() {
            return Err(VideoDecodeError::ContainerError {
                detail: "AVI missing movi chunk".to_string(),
            });
        }
        let frame_bytes = (info.width as usize)
            .checked_mul(info.height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| VideoDecodeError::ContainerError {
                detail: "AVI streaming frame byte size overflow".to_string(),
            })?;
        let required_dib_bytes = avi_dib_required_bytes(info.width, info.height, info.bit_count)?;

        let audio_pcm = match info.audio_format.filter(|fmt| fmt.is_native_pcm()) {
            Some(fmt) => collect_movi_audio_from_reader(&mut reader, &movi_ranges, fmt)?,
            None => Vec::new(),
        };

        let expected_video_stream = info.video_stream_index.unwrap_or(0);
        Ok(Self {
            reader,
            info,
            expected_video_stream,
            frame_bytes,
            required_dib_bytes,
            movi_ranges,
            movi_index: 0,
            list_stack: Vec::with_capacity(2),
            current_pos: 0,
            raw_frame_scratch: Vec::new(),
            audio_pcm,
            eof: false,
        })
    }

    /// Returns probed stream metadata for this AVI.
    #[must_use]
    pub fn stream_info(&self) -> VideoStreamInfo {
        self.info.to_stream_info()
    }

    /// Video frame width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.info.width
    }

    /// Video frame height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.info.height
    }

    /// Video frame rate in frames per second.
    #[must_use]
    pub fn fps(&self) -> f32 {
        self.info.effective_fps() as f32
    }

    /// Pure-Rust extracted 44.1 kHz stereo `f32` PCM audio track (empty if no PCM audio stream).
    #[must_use]
    pub fn audio_pcm(&self) -> &[f32] {
        &self.audio_pcm
    }

    fn take_audio_pcm(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.audio_pcm)
    }

    /// Reads and decodes the next RGBA8 frame into `buf`, reusing `buf`'s existing allocation.
    ///
    /// Returns `Ok(true)` when a frame was written, `Ok(false)` at clean end-of-stream, or `Err`
    /// on malformed/truncated frame data or I/O failure.
    pub fn next_frame_into(&mut self, buf: &mut Vec<u8>) -> Result<bool, VideoDecodeError> {
        if self.eof {
            buf.clear();
            return Ok(false);
        }

        loop {
            if self.list_stack.is_empty() {
                if self.movi_index >= self.movi_ranges.len() {
                    self.eof = true;
                    buf.clear();
                    return Ok(false);
                }
                let (movi_start, movi_end) = self.movi_ranges[self.movi_index];
                self.movi_index += 1;
                self.list_stack.push((movi_end, movi_end));
                self.current_pos = movi_start;
                self.reader
                    .seek(SeekFrom::Start(movi_start))
                    .map_err(|err| VideoDecodeError::Io {
                        context: "failed to seek AVI movi list",
                        detail: err.to_string(),
                    })?;
            }

            let Some(&(active_end, pop_next)) = self.list_stack.last() else {
                continue;
            };
            if self.current_pos.saturating_add(8) > active_end {
                self.list_stack.pop();
                self.current_pos = if let Some(&(parent_end, _)) = self.list_stack.last() {
                    pop_next.min(parent_end)
                } else {
                    pop_next
                };
                if !self.list_stack.is_empty() {
                    self.reader
                        .seek(SeekFrom::Start(self.current_pos))
                        .map_err(|err| VideoDecodeError::Io {
                            context: "failed to seek after AVI rec list",
                            detail: err.to_string(),
                        })?;
                }
                continue;
            }

            let mut chunk_hdr = [0_u8; 8];
            self.reader
                .read_exact(&mut chunk_hdr)
                .map_err(|err| VideoDecodeError::Io {
                    context: "failed to read AVI frame chunk header",
                    detail: err.to_string(),
                })?;
            let size = u64::from(u32::from_le_bytes([
                chunk_hdr[4],
                chunk_hdr[5],
                chunk_hdr[6],
                chunk_hdr[7],
            ]));
            let payload_start = self.current_pos + 8;
            let payload_end = payload_start.saturating_add(size).min(active_end);
            let next_pos = payload_end.saturating_add(size & 1);

            if &chunk_hdr[0..4] == b"LIST" && payload_end >= payload_start + 4 {
                let mut list_type = [0_u8; 4];
                self.reader
                    .read_exact(&mut list_type)
                    .map_err(|err| VideoDecodeError::Io {
                        context: "failed to read AVI rec list type",
                        detail: err.to_string(),
                    })?;
                if &list_type == b"rec " {
                    if self.list_stack.len() >= MAX_AVI_REC_DEPTH {
                        return Err(VideoDecodeError::ContainerError {
                            detail: format!(
                                "AVI movi LIST 'rec ' nesting exceeds maximum depth {MAX_AVI_REC_DEPTH}"
                            ),
                        });
                    }
                    self.list_stack.push((payload_end, next_pos));
                    self.current_pos = payload_start + 4;
                    continue;
                }
                self.reader.seek(SeekFrom::Start(next_pos)).map_err(|err| {
                    VideoDecodeError::Io {
                        context: "failed to skip AVI nested list",
                        detail: err.to_string(),
                    }
                })?;
                self.current_pos = next_pos;
                continue;
            }

            if is_matching_video_chunk(&chunk_hdr[0..4], self.expected_video_stream)
                && payload_end > payload_start
            {
                if size > self.required_dib_bytes as u64 {
                    return Err(VideoDecodeError::ContainerError {
                        detail: format!(
                            "AVI frame chunk size {size} exceeds required DIB size {} (cap {MAX_NATIVE_AVI_FRAME_CHUNK_BYTES})",
                            self.required_dib_bytes
                        ),
                    });
                }
                let payload_len = (payload_end - payload_start) as usize;
                self.raw_frame_scratch.resize(payload_len, 0);
                self.reader
                    .read_exact(&mut self.raw_frame_scratch)
                    .map_err(|err| VideoDecodeError::Io {
                        context: "failed to read AVI frame payload",
                        detail: err.to_string(),
                    })?;
                if next_pos > payload_end {
                    self.reader.seek(SeekFrom::Start(next_pos)).map_err(|err| {
                        VideoDecodeError::Io {
                            context: "failed to skip AVI chunk padding byte",
                            detail: err.to_string(),
                        }
                    })?;
                }
                self.current_pos = next_pos;
                decode_avi_dib_frame_into(
                    &self.raw_frame_scratch,
                    self.info.width,
                    self.info.height,
                    self.info.bit_count,
                    self.info.top_down,
                    buf,
                )?;
                return Ok(true);
            }

            self.reader
                .seek(SeekFrom::Start(next_pos))
                .map_err(|err| VideoDecodeError::Io {
                    context: "failed to skip non-video AVI chunk",
                    detail: err.to_string(),
                })?;
            self.current_pos = next_pos;
        }
    }

    /// Reads the next tightly packed RGBA8 frame (`width * height * 4` bytes), returning `Ok(None)`
    /// cleanly at end-of-stream.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, VideoDecodeError> {
        let mut buf = Vec::with_capacity(self.frame_bytes);
        if self.next_frame_into(&mut buf)? {
            Ok(Some(buf))
        } else {
            Ok(None)
        }
    }
}

/// Pure-Rust [`VideoDecoderBackend`] for uncompressed RIFF/AVI (`BI_RGB` 24-bit/32-bit) video
/// with optional uncompressed PCM (`WAVEFORMATEX` 8-bit/16-bit mono/stereo) `01wb` audio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeAviBackend;

impl VideoDecoderBackend for NativeAviBackend {
    fn name(&self) -> &'static str {
        "native-avi"
    }

    fn probe(&self, path: &Path) -> Result<VideoStreamInfo, VideoDecodeError> {
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }
        let file = fs::File::open(path).map_err(|err| VideoDecodeError::Io {
            context: "failed to open video file",
            detail: err.to_string(),
        })?;
        let file_len = file
            .metadata()
            .map_err(|err| VideoDecodeError::Io {
                context: "failed to stat video file",
                detail: err.to_string(),
            })?
            .len();
        let mut reader = BufReader::new(file);
        let (info, _) = parse_avi_file_layout(&mut reader, file_len, path)?;
        info.validate_dimensions()?;
        Ok(info.to_stream_info())
    }

    fn decode_buffered(
        &self,
        path: &Path,
        max_frames: usize,
    ) -> Result<DecodedVideo, VideoDecodeError> {
        let effective_max_frames = max_frames.min(MAX_DECODED_FRAMES);
        if effective_max_frames == 0 {
            return Err(VideoDecodeError::InvalidArgument {
                detail: "max_frames must be greater than 0".to_string(),
            });
        }
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }

        let mut header = [0_u8; 12];
        let mut file = fs::File::open(path).map_err(|err| VideoDecodeError::Io {
            context: "failed to open video file",
            detail: err.to_string(),
        })?;
        let file_len = file
            .metadata()
            .map_err(|err| VideoDecodeError::Io {
                context: "failed to stat video file",
                detail: err.to_string(),
            })?
            .len();
        if file_len < 12 {
            return Err(VideoDecodeError::ContainerError {
                detail: "not a RIFF AVI file".to_string(),
            });
        }
        file.read_exact(&mut header)
            .map_err(|err| VideoDecodeError::Io {
                context: "failed to read video header",
                detail: err.to_string(),
            })?;
        drop(file);
        if &header[0..4] != b"RIFF" || &header[8..12] != b"AVI " {
            return Err(classify_non_avi_header(&header, path));
        }
        if file_len > MAX_AVI_FILE_BYTES {
            return Err(VideoDecodeError::ContainerError {
                detail: format!(
                    "AVI file size {file_len} exceeds native in-memory cap {MAX_AVI_FILE_BYTES}"
                ),
            });
        }

        let bytes = fs::read(path).map_err(|err| VideoDecodeError::Io {
            context: "failed to read AVI file",
            detail: err.to_string(),
        })?;
        decode_uncompressed_avi_typed(path, &bytes, effective_max_frames)
    }

    fn open_streaming(&self, path: &Path) -> Result<StreamingVideoPlayer, VideoDecodeError> {
        let mut stream = NativeAviStream::open(path)?;
        let width = stream.width();
        let height = stream.height();
        let fps = stream.fps();
        let frame_bytes = stream.frame_bytes;
        let audio_pcm = stream.take_audio_pcm();
        Ok(StreamingVideoPlayer {
            width,
            height,
            fps,
            frame_bytes,
            backend_name: self.name(),
            reader: StreamingFrameReader::NativeAvi(stream),
            audio_pcm,
            audio_stream: None,
            eof: false,
        })
    }
}

fn parse_ffprobe_rate(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f64 = num_s.trim().parse().ok()?;
        let den: f64 = den_s.trim().parse().ok()?;
        if den > 0.0 && num > 0.0 {
            let rate = num / den;
            if rate.is_finite() && rate > 0.0 {
                return Some(rate);
            }
        }
        None
    } else {
        let rate: f64 = trimmed.parse().ok()?;
        if rate.is_finite() && rate > 0.0 {
            Some(rate)
        } else {
            None
        }
    }
}

fn map_tool_spawn_error(tool: &'static str, path: &Path, err: std::io::Error) -> VideoDecodeError {
    if err.kind() == ErrorKind::NotFound {
        let missing = VideoDecodeError::ExternalToolMissing {
            tool,
            path: path.to_path_buf(),
            detail: err.to_string(),
        };
        record_missing_external_tool_hint(&missing);
        missing
    } else {
        VideoDecodeError::Io {
            context: if tool == "ffprobe" {
                "failed to spawn ffprobe"
            } else {
                "failed to spawn ffmpeg"
            },
            detail: err.to_string(),
        }
    }
}

/// Decodes a video file's audio track via `ffmpeg` into interleaved 44.1 kHz stereo `f32` PCM,
/// safely capped at [`MAX_VIDEO_AUDIO_SAMPLES`] (10 minutes).
///
/// Returns an empty vector if `ffmpeg` is absent, the container has no audio stream, or decoding
/// fails.
fn decode_audio_track_via_ffmpeg(ffmpeg_bin: &str, path: &Path) -> Vec<f32> {
    let mut child = match Command::new(ffmpeg_bin)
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

/// Optional external CLI [`VideoDecoderBackend`] delegating `.bik`, compressed `.avi`, and `.mp4`
/// decoding to `ffprobe` and `ffmpeg` on `PATH`.
///
/// Detects missing `ffprobe`/`ffmpeg` executables (`std::io::ErrorKind::NotFound`) and returns
/// [`VideoDecodeError::ExternalToolMissing`] with an explicit user-facing message explaining that
/// optional `ffmpeg`/`ffprobe` is needed for retail `.bik`/`.avi` cinematics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FfmpegCliBackend {
    ffprobe_bin: String,
    ffmpeg_bin: String,
}

impl Default for FfmpegCliBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FfmpegCliBackend {
    /// Creates an [`FfmpegCliBackend`] resolving `"ffprobe"` and `"ffmpeg"` from `PATH`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            ffprobe_bin: "ffprobe".to_string(),
            ffmpeg_bin: "ffmpeg".to_string(),
        }
    }

    /// Creates an [`FfmpegCliBackend`] with explicit `ffprobe` and `ffmpeg` executable paths.
    #[must_use]
    pub fn with_tool_paths(ffprobe_bin: impl Into<String>, ffmpeg_bin: impl Into<String>) -> Self {
        Self {
            ffprobe_bin: ffprobe_bin.into(),
            ffmpeg_bin: ffmpeg_bin.into(),
        }
    }
}

fn read_bounded_reader<R: Read>(
    reader: R,
    max_bytes: usize,
) -> std::io::Result<Result<Vec<u8>, usize>> {
    let mut buf = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    reader.take(limit).read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        Ok(Err(buf.len()))
    } else {
        Ok(Ok(buf))
    }
}

impl VideoDecoderBackend for FfmpegCliBackend {
    fn name(&self) -> &'static str {
        "ffmpeg-cli"
    }

    fn probe(&self, path: &Path) -> Result<VideoStreamInfo, VideoDecodeError> {
        clear_missing_external_tool_hint();
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }
        let output = Command::new(&self.ffprobe_bin)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_tag_string,width,height,avg_frame_rate,r_frame_rate",
                "-of",
                "default=noprint_wrappers=0:nokey=0",
            ])
            .arg(path)
            .output()
            .map_err(|err| map_tool_spawn_error("ffprobe", path, err))?;

        if !output.status.success() {
            return Err(VideoDecodeError::ProcessFailed {
                tool: "ffprobe",
                status: output.status.to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut width: Option<u32> = None;
        let mut height: Option<u32> = None;
        let mut avg_fps: Option<f64> = None;
        let mut r_fps: Option<f64> = None;
        let mut codec_fourcc: Option<[u8; 4]> = None;
        let mut has_audio = false;

        let mut stream_type: Option<String> = None;
        let mut cur_width: Option<u32> = None;
        let mut cur_height: Option<u32> = None;
        let mut cur_avg_fps: Option<f64> = None;
        let mut cur_r_fps: Option<f64> = None;
        let mut cur_tag: Option<[u8; 4]> = None;

        let mut flush_stream = |st: &mut Option<String>,
                                cw: &mut Option<u32>,
                                ch: &mut Option<u32>,
                                caf: &mut Option<f64>,
                                crf: &mut Option<f64>,
                                ctag: &mut Option<[u8; 4]>| {
            match st.as_deref() {
                Some("audio") => {
                    has_audio = true;
                }
                Some("video") | None if width.is_none() && cw.is_some() && ch.is_some() => {
                    width = *cw;
                    height = *ch;
                    avg_fps = *caf;
                    r_fps = *crf;
                    codec_fourcc = *ctag;
                }
                _ => {}
            }
            *st = None;
            *cw = None;
            *ch = None;
            *caf = None;
            *crf = None;
            *ctag = None;
        };

        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed == "[STREAM]" || trimmed == "[/STREAM]" {
                flush_stream(
                    &mut stream_type,
                    &mut cur_width,
                    &mut cur_height,
                    &mut cur_avg_fps,
                    &mut cur_r_fps,
                    &mut cur_tag,
                );
                continue;
            }
            if let Some((key, val)) = trimmed.split_once('=') {
                let v = val.trim();
                match key.trim() {
                    "codec_type" => stream_type = Some(v.to_string()),
                    "codec_tag_string" => {
                        if v.len() == 4 && v.is_ascii() {
                            let b = v.as_bytes();
                            cur_tag = Some([b[0], b[1], b[2], b[3]]);
                        }
                    }
                    "width" => cur_width = v.parse::<u32>().ok(),
                    "height" => cur_height = v.parse::<u32>().ok(),
                    "avg_frame_rate" => cur_avg_fps = parse_ffprobe_rate(v),
                    "r_frame_rate" => cur_r_fps = parse_ffprobe_rate(v),
                    _ => {}
                }
            }
        }
        flush_stream(
            &mut stream_type,
            &mut cur_width,
            &mut cur_height,
            &mut cur_avg_fps,
            &mut cur_r_fps,
            &mut cur_tag,
        );

        let w = width.ok_or_else(|| VideoDecodeError::ContainerError {
            detail: "ffprobe did not report video width".to_string(),
        })?;
        let h = height.ok_or_else(|| VideoDecodeError::ContainerError {
            detail: "ffprobe did not report video height".to_string(),
        })?;
        if w == 0 || h == 0 {
            return Err(VideoDecodeError::ContainerError {
                detail: "ffprobe reported zero video dimensions".to_string(),
            });
        }
        if w > MAX_VIDEO_WIDTH || h > MAX_VIDEO_HEIGHT {
            return Err(VideoDecodeError::ContainerError {
                detail: format!(
                    "video dimensions {w}x{h} exceed maximum {MAX_VIDEO_WIDTH}x{MAX_VIDEO_HEIGHT}"
                ),
            });
        }
        let fps = avg_fps.or(r_fps).unwrap_or(30.0);
        Ok(VideoStreamInfo {
            width: w,
            height: h,
            fps,
            codec_fourcc,
            has_audio,
        })
    }

    fn decode_buffered(
        &self,
        path: &Path,
        max_frames: usize,
    ) -> Result<DecodedVideo, VideoDecodeError> {
        clear_missing_external_tool_hint();
        let effective_max_frames = max_frames.min(MAX_DECODED_FRAMES);
        if effective_max_frames == 0 {
            return Err(VideoDecodeError::InvalidArgument {
                detail: "max_frames must be greater than 0".to_string(),
            });
        }
        let info = self.probe(path)?;
        let frame_bytes = (info.width as usize)
            .checked_mul(info.height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| VideoDecodeError::ContainerError {
                detail: "frame byte size overflow".to_string(),
            })?;
        let budget_frames = MAX_DECODED_BYTES / frame_bytes;
        if budget_frames == 0 {
            return Err(VideoDecodeError::ContainerError {
                detail: format!(
                    "single frame ({frame_bytes} bytes) exceeds decoded budget {MAX_DECODED_BYTES}"
                ),
            });
        }
        let capped_frames = effective_max_frames.min(budget_frames);
        let max_bytes = capped_frames
            .checked_mul(frame_bytes)
            .ok_or_else(|| VideoDecodeError::ContainerError {
                detail: "decoded frame buffer byte size overflow".to_string(),
            })?
            .min(MAX_DECODED_BYTES);
        let frame_count_arg = capped_frames.to_string();

        let mut child = Command::new(&self.ffmpeg_bin)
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
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| map_tool_spawn_error("ffmpeg", path, err))?;

        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(VideoDecodeError::Io {
                context: "failed to capture ffmpeg stdout pipe",
                detail: "stdout pipe unavailable".to_string(),
            });
        };

        let buf = match read_bounded_reader(stdout, max_bytes) {
            Ok(Ok(buf)) => buf,
            Ok(Err(_)) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(VideoDecodeError::ContainerError {
                    detail: format!(
                        "ffmpeg decoded output exceeded bounded buffer size ({max_bytes} bytes)"
                    ),
                });
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(VideoDecodeError::Io {
                    context: "failed to read ffmpeg decoded video stdout",
                    detail: err.to_string(),
                });
            }
        };

        let status = child.wait().map_err(|err| VideoDecodeError::Io {
            context: "failed to wait for ffmpeg process",
            detail: err.to_string(),
        })?;

        if !status.success() {
            return Err(VideoDecodeError::ProcessFailed {
                tool: "ffmpeg",
                status: status.to_string(),
                stderr: String::new(),
            });
        }

        let frames_rgba: Vec<Vec<u8>> = buf
            .chunks_exact(frame_bytes)
            .take(capped_frames)
            .map(|chunk| chunk.to_vec())
            .collect();

        if frames_rgba.is_empty() {
            return Err(VideoDecodeError::ContainerError {
                detail: "ffmpeg produced no complete RGBA frames".to_string(),
            });
        }

        let audio_pcm = if info.has_audio {
            decode_audio_track_via_ffmpeg(&self.ffmpeg_bin, path)
        } else {
            Vec::new()
        };

        Ok(DecodedVideo {
            width: info.width,
            height: info.height,
            fps: info.fps as f32,
            frames_rgba,
            audio_pcm,
        })
    }

    fn open_streaming(&self, path: &Path) -> Result<StreamingVideoPlayer, VideoDecodeError> {
        clear_missing_external_tool_hint();
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }

        let info = self.probe(path)?;
        let frame_bytes = (info.width as usize)
            .checked_mul(info.height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| VideoDecodeError::ContainerError {
                detail: "streaming video frame byte size overflow".to_string(),
            })?;

        let mut child = Command::new(&self.ffmpeg_bin)
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-an", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| map_tool_spawn_error("ffmpeg", path, err))?;

        let stdout = child.stdout.take().ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            VideoDecodeError::Io {
                context: "failed to capture ffmpeg stdout pipe",
                detail: "stdout pipe unavailable".to_string(),
            }
        })?;

        let audio_stream = info.has_audio.then(|| {
            StreamingAudioTrack::spawn_with_bin(self.ffmpeg_bin.clone(), path.to_path_buf(), 0)
        });

        Ok(StreamingVideoPlayer {
            width: info.width,
            height: info.height,
            fps: info.fps as f32,
            frame_bytes,
            backend_name: self.name(),
            reader: StreamingFrameReader::RawRgbaPipe {
                child: Some(child),
                stdout: Some(Box::new(stdout)),
            },
            audio_pcm: Vec::new(),
            audio_stream,
            eof: false,
        })
    }
}

/// Background streaming FMV audio reader backed by a spawned `ffmpeg` `f32le`
/// stdout pipe feeding a bounded [`mpsc::sync_channel`] (~3 s of PCM chunks).
///
/// Dropping or stopping cleanly kills and reaps the `ffmpeg` child process and
/// joins the background reader thread with zero zombie processes.
struct StreamingAudioTrack {
    ffmpeg_bin: String,
    path: PathBuf,
    rx: Option<mpsc::Receiver<Vec<f32>>>,
    stop_flag: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Option<JoinHandle<()>>,
}

impl StreamingAudioTrack {
    fn spawn(path: PathBuf, start_ms: u64) -> Self {
        Self::spawn_with_bin("ffmpeg".to_string(), path, start_ms)
    }

    fn spawn_with_bin(ffmpeg_bin: String, path: PathBuf, start_ms: u64) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(VIDEO_AUDIO_STREAM_CHANNEL_CHUNKS);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        let worker_bin = ffmpeg_bin.clone();
        let worker_path = path.clone();
        let worker_stop = Arc::clone(&stop_flag);
        let worker_child = Arc::clone(&child_slot);

        let worker = std::thread::Builder::new()
            .name("lhr-video-audio-stream".to_string())
            .spawn(move || {
                if worker_stop.load(Ordering::Acquire) {
                    return;
                }
                let mut cmd = Command::new(&worker_bin);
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
                let orphan_child = match worker_child.lock() {
                    Ok(mut guard) => {
                        if worker_stop.load(Ordering::Acquire) {
                            Some(child)
                        } else {
                            *guard = Some(child);
                            None
                        }
                    }
                    Err(_) => Some(child),
                };
                if let Some(mut child) = orphan_child {
                    drop(stdout);
                    let _ = child.kill();
                    let _ = child.wait();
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
            ffmpeg_bin,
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

enum StreamingFrameReader {
    NativeAvi(NativeAviStream),
    RawRgbaPipe {
        child: Option<Child>,
        stdout: Option<Box<dyn Read + Send>>,
    },
}

/// On-demand streaming RGBA8 video decoder backed either by pure-Rust [`NativeAviStream`] (for
/// uncompressed RIFF/AVI files with zero `ffmpeg` dependency) or by a spawned `ffmpeg` stdout
/// pipe (for `.bik`, compressed `.avi`, `.mp4`, etc.).
///
/// Unlike [`DecodedVideo`], which buffers frames in RAM up to [`MAX_DECODED_FRAMES`], this
/// streams video frames incrementally so multi-minute FMVs open quickly and play end-to-end with
/// bounded RAM. Dropping the player kills and waits on child processes cleanly so skipping or
/// closing never leaves zombie processes.
pub struct StreamingVideoPlayer {
    width: u32,
    height: u32,
    fps: f32,
    frame_bytes: usize,
    backend_name: &'static str,
    reader: StreamingFrameReader,
    audio_pcm: Vec<f32>,
    audio_stream: Option<StreamingAudioTrack>,
    eof: bool,
}

impl StreamingVideoPlayer {
    /// Typed variant of [`Self::open`] returning structured [`VideoDecodeError`] diagnostics.
    ///
    /// Tries pure-Rust [`NativeAviBackend`] first so uncompressed `.avi` files (with optional
    /// PCM `01wb` audio) stream directly without requiring `ffprobe`/`ffmpeg`, falling back to
    /// [`FfmpegCliBackend`] for `.bik`, compressed `.avi`, `.mp4`, etc.
    pub fn open_typed(path: &Path) -> Result<Self, VideoDecodeError> {
        clear_missing_external_tool_hint();
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }

        match NativeAviBackend.open_streaming(path) {
            Ok(player) => Ok(player),
            Err(avi_err) => FfmpegCliBackend::new()
                .open_streaming(path)
                .map_err(|ffmpeg_err| combine_backend_errors(avi_err, ffmpeg_err)),
        }
    }

    /// Opens a video file for on-demand RGBA8 streaming via [`NativeAviBackend`] (pure Rust) or
    /// [`FfmpegCliBackend`] (`ffprobe` + `ffmpeg`).
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_typed(path).map_err(String::from)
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
            backend_name: "test-reader",
            reader: StreamingFrameReader::RawRgbaPipe {
                child: None,
                stdout: Some(reader),
            },
            audio_pcm: Vec::new(),
            audio_stream: None,
            eof: false,
        }
    }

    /// Identifier of the active streaming backend (e.g. `"native-avi"` or `"ffmpeg-cli"`).
    #[must_use]
    pub const fn backend_name(&self) -> &'static str {
        self.backend_name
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

    /// Pre-buffered 44.1 kHz stereo `f32` audio track (populated for pure-Rust AVI streams with
    /// PCM audio; empty for `ffmpeg`-backed streaming playback, which decodes FMV audio
    /// incrementally on a background thread).
    #[must_use]
    pub fn audio_pcm(&self) -> &[f32] {
        &self.audio_pcm
    }

    fn take_audio_pcm(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.audio_pcm)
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

        let mut had_read_error = false;
        let outcome = match &mut self.reader {
            StreamingFrameReader::NativeAvi(stream) => match stream.next_frame_into(buf) {
                Ok(true) => Some(true),
                Ok(false) => {
                    self.eof = true;
                    buf.clear();
                    Some(false)
                }
                Err(_) => {
                    self.eof = true;
                    buf.clear();
                    None
                }
            },
            StreamingFrameReader::RawRgbaPipe { child, stdout } => {
                if stdout.is_none() {
                    self.eof = true;
                    return Some(false);
                }

                buf.resize(self.frame_bytes, 0);
                let mut total_read = 0_usize;
                let mut result = Some(true);
                while total_read < self.frame_bytes {
                    let read_res = stdout
                        .as_mut()
                        .expect("stdout presence verified above")
                        .read(&mut buf[total_read..]);
                    match read_res {
                        Ok(0) => {
                            self.eof = true;
                            stdout.take();
                            if let Some(mut c) = child.take() {
                                let _ = c.wait();
                            }
                            buf.clear();
                            result = Some(false);
                            break;
                        }
                        Ok(n) => {
                            total_read += n;
                        }
                        Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => {
                            self.eof = true;
                            had_read_error = true;
                            buf.clear();
                            result = None;
                            break;
                        }
                    }
                }
                result
            }
        };

        if had_read_error {
            self.stop_child();
        }
        outcome
    }

    /// Reads the next tightly packed RGBA8 frame (`width * height * 4` bytes) from the active
    /// video stream, returning `Ok(None)` cleanly at end-of-stream.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut buf = Vec::with_capacity(self.frame_bytes);
        match self.next_frame_into(&mut buf) {
            Some(true) => Ok(Some(buf)),
            Some(false) => Ok(None),
            None => Err("failed to read streaming video frame".to_string()),
        }
    }

    fn stop_child(&mut self) {
        if let StreamingFrameReader::RawRgbaPipe { child, stdout } = &mut self.reader {
            stdout.take();
            if let Some(mut c) = child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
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
        ffmpeg_bin: String,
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

fn open_video_audio_device() -> Option<DeviceAudioOutput> {
    if cfg!(test) {
        return None;
    }
    DeviceAudioOutput::open_default(VIDEO_AUDIO_SAMPLE_RATE).ok()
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
            if let Some(output) = open_video_audio_device() {
                player.output = Some(output);
                player.pump();
            } else {
                player.device_unavailable = true;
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
        let ffmpeg_bin = stream.ffmpeg_bin.clone();
        let path = stream.path.clone();
        let mut player = Self {
            source: VideoAudioSource::Streaming {
                ffmpeg_bin,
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

                    if let Some(output) = open_video_audio_device() {
                        self.output = Some(output);
                    } else {
                        self.device_unavailable = true;
                        if let Some(mut stream) = stream_opt.take() {
                            stream.stop();
                        }
                        remainder.clear();
                        *remainder_cursor = 0;
                        return;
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
                    if let Some(output) = open_video_audio_device() {
                        self.output = Some(output);
                        self.pump();
                    }
                }
            }
            VideoAudioSource::Streaming {
                ffmpeg_bin,
                path,
                stream,
                eof,
                ..
            } => {
                let start_ms = if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
                    elapsed_ms.round() as u64
                } else {
                    0
                };
                *eof = false;
                *stream = Some(StreamingAudioTrack::spawn_with_bin(
                    ffmpeg_bin.clone(),
                    path.clone(),
                    start_ms,
                ));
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
        player: Box<StreamingVideoPlayer>,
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
    /// Typed variant of [`Self::open`] returning structured [`VideoDecodeError`] diagnostics.
    ///
    /// Opens `path` using [`StreamingVideoPlayer`] (pure-Rust [`NativeAviBackend`] first, then
    /// [`FfmpegCliBackend`]), falling back to buffered [`decode_video_file_typed`] only when
    /// needed. Audio playback is deferred until the first [`InteractiveVideoPlayback::advance`]
    /// tick so CPAL output does not start before window/GPU initialization finishes.
    pub fn open_typed(path: &Path) -> Result<Self, VideoDecodeError> {
        clear_missing_external_tool_hint();
        if !path.is_file() {
            return Err(VideoDecodeError::FileNotFound {
                path: path.to_path_buf(),
            });
        }

        match StreamingVideoPlayer::open_typed(path) {
            Ok(mut player) => {
                let mut frame_scratch = Vec::with_capacity(player.frame_bytes);
                if player.next_frame_into(&mut frame_scratch) == Some(true) {
                    let pending_audio = if let Some(stream) = player.take_audio_stream() {
                        Some(PendingVideoAudio::Streaming(stream))
                    } else {
                        let pcm = player.take_audio_pcm();
                        (!pcm.is_empty()).then_some(PendingVideoAudio::Buffered(pcm))
                    };
                    return Ok(Self {
                        source: InteractiveVideoSource::Streaming {
                            player: Box::new(player),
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
            Err(
                err @ (VideoDecodeError::FileNotFound { .. }
                | VideoDecodeError::ExternalToolMissing { .. }),
            ) => {
                return Err(err);
            }
            Err(_) => {}
        }

        let mut decoded = decode_video_file_typed(path, MAX_DECODED_FRAMES)?;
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

    /// Opens `path` using [`StreamingVideoPlayer`] when available, falling back to
    /// [`decode_video_file`] for buffered playback.
    ///
    /// Audio playback is deferred until the first [`InteractiveVideoPlayback::advance`] tick so
    /// CPAL output does not start before window/GPU initialization finishes.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_typed(path).map_err(String::from)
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
                player: Box::new(player),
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

    /// Builds a valid uncompressed 24-bit BI_RGB RIFF/AVI file with an interleaved `auds`
    /// (`WAVEFORMATEX` PCM) `01wb` audio track.
    fn build_uncompressed_avi_24_with_pcm_audio(
        width: u32,
        height: u32,
        fps: u32,
        frame_rgb: &[[u8; 3]],
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        audio_chunks: &[&[u8]],
        wrap_in_rec_list: bool,
    ) -> Vec<u8> {
        let row_bytes = (width as usize) * 3;
        let stride = row_bytes.div_ceil(4) * 4;
        let frame_size = stride * (height as usize);
        let microsec_per_frame = 1_000_000 / fps.max(1);
        let block_align = channels * (bits_per_sample / 8);
        let avg_bytes_per_sec = sample_rate * u32::from(block_align);

        // avih (56 bytes) with 2 streams (vids + auds)
        let mut avih = vec![0_u8; 56];
        avih[0..4].copy_from_slice(&microsec_per_frame.to_le_bytes());
        avih[16..20].copy_from_slice(&(frame_rgb.len() as u32).to_le_bytes());
        avih[24..28].copy_from_slice(&2_u32.to_le_bytes()); // dwStreams
        avih[28..32].copy_from_slice(&(frame_size as u32).to_le_bytes());
        avih[32..36].copy_from_slice(&width.to_le_bytes());
        avih[36..40].copy_from_slice(&height.to_le_bytes());

        // Stream 0: vids strh + BITMAPINFOHEADER strf
        let mut vids_strh = vec![0_u8; 56];
        vids_strh[0..4].copy_from_slice(b"vids");
        vids_strh[4..8].copy_from_slice(b"DIB ");
        vids_strh[20..24].copy_from_slice(&1_u32.to_le_bytes());
        vids_strh[24..28].copy_from_slice(&fps.max(1).to_le_bytes());
        vids_strh[32..36].copy_from_slice(&(frame_rgb.len() as u32).to_le_bytes());

        let mut vids_strf = vec![0_u8; 40];
        vids_strf[0..4].copy_from_slice(&40_u32.to_le_bytes());
        vids_strf[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        vids_strf[8..12].copy_from_slice(&(height as i32).to_le_bytes());
        vids_strf[12..14].copy_from_slice(&1_u16.to_le_bytes());
        vids_strf[14..16].copy_from_slice(&24_u16.to_le_bytes());
        vids_strf[16..20].copy_from_slice(&0_u32.to_le_bytes()); // BI_RGB
        vids_strf[20..24].copy_from_slice(&(frame_size as u32).to_le_bytes());

        let mut vids_strl = Vec::new();
        write_chunk(&mut vids_strl, b"strh", &vids_strh);
        write_chunk(&mut vids_strl, b"strf", &vids_strf);

        // Stream 1: auds strh + WAVEFORMATEX strf (18 bytes)
        let mut auds_strh = vec![0_u8; 56];
        auds_strh[0..4].copy_from_slice(b"auds");
        auds_strh[20..24].copy_from_slice(&u32::from(block_align).to_le_bytes());
        auds_strh[24..28].copy_from_slice(&avg_bytes_per_sec.to_le_bytes());
        auds_strh[44..48].copy_from_slice(&u32::from(block_align).to_le_bytes());

        let mut auds_strf = vec![0_u8; 18];
        auds_strf[0..2].copy_from_slice(&1_u16.to_le_bytes()); // WAVE_FORMAT_PCM
        auds_strf[2..4].copy_from_slice(&channels.to_le_bytes());
        auds_strf[4..8].copy_from_slice(&sample_rate.to_le_bytes());
        auds_strf[8..12].copy_from_slice(&avg_bytes_per_sec.to_le_bytes());
        auds_strf[12..14].copy_from_slice(&block_align.to_le_bytes());
        auds_strf[14..16].copy_from_slice(&bits_per_sample.to_le_bytes());

        let mut auds_strl = Vec::new();
        write_chunk(&mut auds_strl, b"strh", &auds_strh);
        write_chunk(&mut auds_strl, b"strf", &auds_strf);

        let mut hdrl_body = Vec::new();
        write_chunk(&mut hdrl_body, b"avih", &avih);
        write_list(&mut hdrl_body, b"strl", &vids_strl);
        write_list(&mut hdrl_body, b"strl", &auds_strl);

        let mut movi_body = Vec::new();
        let total_slots = frame_rgb.len().max(audio_chunks.len());
        for idx in 0..total_slots {
            let mut target = Vec::new();
            let dst = if wrap_in_rec_list {
                &mut target
            } else {
                &mut movi_body
            };
            if let Some(&[r, g, b]) = frame_rgb.get(idx) {
                let mut dib = vec![0_u8; frame_size];
                for y in 0..(height as usize) {
                    let row = &mut dib[y * stride..y * stride + row_bytes];
                    for x in 0..(width as usize) {
                        row[x * 3] = b;
                        row[x * 3 + 1] = g;
                        row[x * 3 + 2] = r;
                    }
                }
                write_chunk(dst, b"00db", &dib);
            }
            if let Some(&audio) = audio_chunks.get(idx) {
                write_chunk(dst, b"01wb", audio);
            }
            if wrap_in_rec_list {
                write_list(&mut movi_body, b"rec ", &target);
            }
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

    fn build_compressed_avi_fourcc(width: u32, height: u32, fps: u32, fourcc: [u8; 4]) -> Vec<u8> {
        let mut bytes = build_uncompressed_avi_24(width, height, fps, &[[10, 20, 30]]);
        // Patch strh fccHandler ("DIB ") and strf biCompression (0) to `fourcc`.
        if let Some(pos) = bytes.windows(4).position(|w| w == b"DIB ") {
            bytes[pos..pos + 4].copy_from_slice(&fourcc);
        }
        if let Some(strf_pos) = bytes.windows(4).position(|w| w == b"strf") {
            let bi_comp_off = strf_pos + 8 + 16;
            bytes[bi_comp_off..bi_comp_off + 4].copy_from_slice(&fourcc);
        }
        bytes
    }

    #[test]
    fn native_avi_decodes_video_and_pcm_01wb_audio_16bit_stereo_and_8bit_mono() {
        let root = unique_temp_dir("avi_audio");

        // 1. 16-bit stereo PCM @ 22,050 Hz split across two 01wb chunks (L = +0.5, R = -0.5).
        let mut chunk_a = Vec::new();
        let mut chunk_b = Vec::new();
        for _ in 0..100 {
            chunk_a.extend_from_slice(&16_384_i16.to_le_bytes());
            chunk_a.extend_from_slice(&(-16_384_i16).to_le_bytes());
            chunk_b.extend_from_slice(&16_384_i16.to_le_bytes());
            chunk_b.extend_from_slice(&(-16_384_i16).to_le_bytes());
        }
        let stereo_path = root.join("stereo_16bit.avi");
        let stereo_avi = build_uncompressed_avi_24_with_pcm_audio(
            16,
            12,
            10,
            &[[210, 30, 40], [40, 200, 60]],
            2,
            22_050,
            16,
            &[&chunk_a, &chunk_b],
            false,
        );
        fs::write(&stereo_path, &stereo_avi).expect("write stereo pcm avi");

        let info = NativeAviBackend
            .probe(&stereo_path)
            .expect("probe native AVI");
        assert_eq!(info.width, 16);
        assert_eq!(info.height, 12);
        assert!((info.fps - 10.0).abs() < 0.01);
        assert_eq!(info.codec_fourcc, Some(*b"DIB "));
        assert!(info.has_audio);

        let decoded = NativeAviBackend
            .decode_buffered(&stereo_path, 2)
            .expect("decode native AVI with 16-bit stereo 01wb PCM");
        assert_eq!(decoded.frames_rgba.len(), 2);
        assert_eq!(&decoded.frames_rgba[0][0..4], &[210, 30, 40, 255]);
        assert_eq!(&decoded.frames_rgba[1][0..4], &[40, 200, 60, 255]);
        // 200 frames @ 22,050 Hz -> 400 stereo frames @ 44,100 Hz = 800 f32 samples.
        assert_eq!(decoded.audio_pcm.len(), 800);
        for &pair in decoded.audio_pcm.as_chunks::<2>().0 {
            assert!((pair[0] - 0.5).abs() < 1e-4, "left={}", pair[0]);
            assert!((pair[1] - (-0.5)).abs() < 1e-4, "right={}", pair[1]);
        }

        // Top-level decode_video_file_typed uses NativeAviBackend directly without ffmpeg.
        let via_facade = decode_video_file_typed(&stereo_path, 2).expect("decode_video_file_typed");
        assert_eq!(via_facade, decoded);

        // 2. 8-bit mono PCM @ 22,050 Hz inside LIST rec chunks (192u8 => +0.5 duplicated L/R).
        let mono_chunk = vec![192_u8; 50];
        let mono_path = root.join("mono_8bit_rec.avi");
        let mono_avi = build_uncompressed_avi_24_with_pcm_audio(
            8,
            8,
            15,
            &[[10, 20, 230]],
            1,
            22_050,
            8,
            &[&mono_chunk],
            true,
        );
        fs::write(&mono_path, &mono_avi).expect("write mono 8-bit avi");

        let mono_decoded = NativeAviBackend
            .decode_buffered(&mono_path, 4)
            .expect("decode 8-bit mono PCM AVI");
        assert_eq!(mono_decoded.frames_rgba.len(), 1);
        assert_eq!(&mono_decoded.frames_rgba[0][0..4], &[10, 20, 230, 255]);
        // 50 mono frames @ 22,050 Hz -> 100 stereo frames @ 44,100 Hz = 200 f32 samples.
        assert_eq!(mono_decoded.audio_pcm.len(), 200);
        for &pair in mono_decoded.audio_pcm.as_chunks::<2>().0 {
            assert!((pair[0] - 0.5).abs() < 1e-4);
            assert!((pair[1] - 0.5).abs() < 1e-4);
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn native_avi_backend_streams_frames_and_audio_without_ffmpeg() {
        let root = unique_temp_dir("avi_native_stream");
        let avi_path = root.join("stream_rec.avi");

        let mut audio_a = Vec::new();
        for _ in 0..64 {
            audio_a.extend_from_slice(&8_192_i16.to_le_bytes()); // +0.25
            audio_a.extend_from_slice(&(-8_192_i16).to_le_bytes()); // -0.25
        }
        let avi_bytes = build_uncompressed_avi_24_with_pcm_audio(
            12,
            8,
            10,
            &[[255, 0, 0], [0, 255, 0], [0, 0, 255]],
            2,
            44_100,
            16,
            &[&audio_a],
            true,
        );
        fs::write(&avi_path, &avi_bytes).expect("write streaming avi");

        // Exercise NativeAviBackend::open_streaming directly (zero ffmpeg).
        let mut player = NativeAviBackend
            .open_streaming(&avi_path)
            .expect("open native AVI streaming player");
        assert_eq!(player.backend_name(), "native-avi");
        assert_eq!(player.width(), 12);
        assert_eq!(player.height(), 8);
        assert!((player.fps() - 10.0).abs() < 0.01);
        assert_eq!(player.audio_pcm().len(), 128);
        assert!((player.audio_pcm()[0] - 0.25).abs() < 1e-4);
        assert!((player.audio_pcm()[1] - (-0.25)).abs() < 1e-4);

        let frame_bytes = 12 * 8 * 4;
        let mut scratch = Vec::with_capacity(frame_bytes);
        let ptr = scratch.as_ptr();
        let cap = scratch.capacity();

        assert_eq!(player.next_frame_into(&mut scratch), Some(true));
        assert_eq!(&scratch[0..4], &[255, 0, 0, 255]);
        assert_eq!(scratch.as_ptr(), ptr);
        assert_eq!(scratch.capacity(), cap);

        assert_eq!(player.next_frame_into(&mut scratch), Some(true));
        assert_eq!(&scratch[0..4], &[0, 255, 0, 255]);
        assert_eq!(scratch.as_ptr(), ptr);

        assert_eq!(player.next_frame_into(&mut scratch), Some(true));
        assert_eq!(&scratch[0..4], &[0, 0, 255, 255]);
        assert_eq!(scratch.as_ptr(), ptr);

        assert_eq!(player.next_frame_into(&mut scratch), Some(false));
        assert!(scratch.is_empty());

        // Top-level StreamingVideoPlayer::open_typed and InteractiveVideoPlayback::open_typed
        // also select the pure-Rust native-avi streaming backend directly.
        let top_stream =
            StreamingVideoPlayer::open_typed(&avi_path).expect("StreamingVideoPlayer::open_typed");
        assert_eq!(top_stream.backend_name(), "native-avi");
        assert_eq!(top_stream.audio_pcm().len(), 128);
        drop(top_stream);

        let mut interactive = InteractiveVideoPlayback::open_typed(&avi_path)
            .expect("InteractiveVideoPlayback::open_typed");
        assert!(interactive.is_streaming());
        assert!(interactive.pending_audio.is_some());
        assert_eq!(
            &interactive.current_frame().unwrap()[0..4],
            &[255, 0, 0, 255]
        );
        assert_eq!(&interactive.advance(110).unwrap()[0..4], &[0, 255, 0, 255]);
        assert_eq!(&interactive.advance(100).unwrap()[0..4], &[0, 0, 255, 255]);
        assert!(interactive.advance(100).is_none());
        assert!(interactive.finished);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fourcc_formatting_and_unsupported_codec_errors() {
        assert_eq!(format_fourcc(*b"IV50"), "IV50");
        assert_eq!(format_fourcc(*b"BIKi"), "BIKi");
        assert_eq!(format_fourcc(*b"MJPG"), "MJPG");
        assert_eq!(format_fourcc([0, 0, 0, 0]), "BI_RGB");
        assert_eq!(format_fourcc([1, 0, 0, 0]), "0x00000001");

        let root = unique_temp_dir("fourcc_errors");

        // Compressed Indeo 5 (IV50) AVI: probe succeeds with FourCC, decode/stream reject cleanly.
        let iv50_path = root.join("indeo.avi");
        let iv50_bytes = build_compressed_avi_fourcc(320, 240, 25, *b"IV50");
        fs::write(&iv50_path, &iv50_bytes).expect("write iv50 avi");

        let probed = NativeAviBackend.probe(&iv50_path).expect("probe IV50 AVI");
        assert_eq!(probed.width, 320);
        assert_eq!(probed.height, 240);
        assert_eq!(probed.codec_fourcc, Some(*b"IV50"));

        let err_buf = NativeAviBackend
            .decode_buffered(&iv50_path, 4)
            .expect_err("IV50 decode must return UnsupportedCodec");
        assert_eq!(
            err_buf,
            VideoDecodeError::UnsupportedCodec {
                codec: "IV50".to_string(),
                path: iv50_path.clone(),
            }
        );
        assert!(err_buf.to_string().contains("IV50"));

        let err_stream = NativeAviBackend
            .open_streaming(&iv50_path)
            .err()
            .expect("IV50 streaming must return UnsupportedCodec");
        assert_eq!(err_stream, err_buf);

        // Bink (.bik) file starting with BIKi returns UnsupportedCodec("BIKi").
        let bik_path = root.join("logo1.bik");
        fs::write(&bik_path, b"BIKi\x00\x00\x00\x00\x00\x00\x00\x00").expect("write bik");
        let bik_err = NativeAviBackend
            .decode_buffered(&bik_path, 4)
            .expect_err("BIKi must return UnsupportedCodec");
        assert_eq!(
            bik_err,
            VideoDecodeError::UnsupportedCodec {
                codec: "BIKi".to_string(),
                path: bik_path.clone(),
            }
        );
        assert!(bik_err.to_string().contains("BIKi"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ffmpeg_cli_backend_reports_external_tool_missing_with_clear_hint() {
        let root = unique_temp_dir("ffmpeg_missing");
        let bik_path = root.join("logo1.bik");
        fs::write(&bik_path, b"BIKi\x00\x00\x00\x00\x00\x00\x00\x00").expect("write bik");

        clear_missing_external_tool_hint();
        assert!(last_missing_external_tool_hint().is_none());

        let backend = FfmpegCliBackend::with_tool_paths(
            "lhr_nonexistent_ffprobe_tool_for_unit_test",
            "lhr_nonexistent_ffmpeg_tool_for_unit_test",
        );
        assert_eq!(backend.name(), "ffmpeg-cli");

        let probe_err = backend
            .probe(&bik_path)
            .expect_err("missing ffprobe should return ExternalToolMissing");
        assert!(probe_err.is_external_tool_missing());
        assert!(matches!(
            probe_err,
            VideoDecodeError::ExternalToolMissing {
                tool: "ffprobe",
                ref path,
                ..
            } if path == &bik_path
        ));

        let display = probe_err.to_string();
        assert!(display.contains("ffprobe"), "missing tool name: {display}");
        assert!(
            display.contains("ffmpeg"),
            "missing ffmpeg guidance: {display}"
        );
        assert!(display.contains(".bik"), "missing .bik mention: {display}");
        assert!(display.contains(".avi"), "missing .avi mention: {display}");
        assert_eq!(String::from(probe_err.clone()), display);
        assert_eq!(
            probe_err.missing_external_tool_hint().as_deref(),
            Some(display.as_str())
        );
        assert_eq!(
            last_missing_external_tool_hint().as_deref(),
            Some(display.as_str())
        );

        // Verify decode_buffered and open_streaming also surface ExternalToolMissing cleanly.
        let decode_err = backend
            .decode_buffered(&bik_path, 4)
            .expect_err("decode_buffered should return ExternalToolMissing");
        assert!(decode_err.is_external_tool_missing());

        let stream_err = backend
            .open_streaming(&bik_path)
            .err()
            .expect("open_streaming should return ExternalToolMissing");
        assert!(stream_err.is_external_tool_missing());

        // Verify std::error::Error impl compiles cleanly and hint clears cleanly.
        let as_std_err: &dyn std::error::Error = &probe_err;
        assert_eq!(as_std_err.to_string(), display);
        clear_missing_external_tool_hint();
        assert!(last_missing_external_tool_hint().is_none());

        let _ = fs::remove_dir_all(&root);
    }

    fn build_avi_with_custom_movi(
        width: u32,
        height: u32,
        fps: u32,
        with_audio_stream: bool,
        movi_body: &[u8],
    ) -> Vec<u8> {
        let row_bytes = (width as usize) * 3;
        let stride = row_bytes.div_ceil(4) * 4;
        let frame_size = stride * (height as usize);
        let microsec_per_frame = 1_000_000 / fps.max(1);

        let mut avih = vec![0_u8; 56];
        avih[0..4].copy_from_slice(&microsec_per_frame.to_le_bytes());
        avih[16..20].copy_from_slice(&1_u32.to_le_bytes());
        avih[24..28]
            .copy_from_slice(&(if with_audio_stream { 2_u32 } else { 1_u32 }).to_le_bytes());
        avih[28..32].copy_from_slice(&(frame_size as u32).to_le_bytes());
        avih[32..36].copy_from_slice(&width.to_le_bytes());
        avih[36..40].copy_from_slice(&height.to_le_bytes());

        let mut vids_strh = vec![0_u8; 56];
        vids_strh[0..4].copy_from_slice(b"vids");
        vids_strh[4..8].copy_from_slice(b"DIB ");
        vids_strh[20..24].copy_from_slice(&1_u32.to_le_bytes());
        vids_strh[24..28].copy_from_slice(&fps.max(1).to_le_bytes());
        vids_strh[32..36].copy_from_slice(&1_u32.to_le_bytes());

        let mut vids_strf = vec![0_u8; 40];
        vids_strf[0..4].copy_from_slice(&40_u32.to_le_bytes());
        vids_strf[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        vids_strf[8..12].copy_from_slice(&(height as i32).to_le_bytes());
        vids_strf[12..14].copy_from_slice(&1_u16.to_le_bytes());
        vids_strf[14..16].copy_from_slice(&24_u16.to_le_bytes());
        vids_strf[16..20].copy_from_slice(&0_u32.to_le_bytes());
        vids_strf[20..24].copy_from_slice(&(frame_size as u32).to_le_bytes());

        let mut vids_strl = Vec::new();
        write_chunk(&mut vids_strl, b"strh", &vids_strh);
        write_chunk(&mut vids_strl, b"strf", &vids_strf);

        let mut hdrl_body = Vec::new();
        write_chunk(&mut hdrl_body, b"avih", &avih);
        write_list(&mut hdrl_body, b"strl", &vids_strl);

        if with_audio_stream {
            let mut auds_strh = vec![0_u8; 56];
            auds_strh[0..4].copy_from_slice(b"auds");
            auds_strh[20..24].copy_from_slice(&1_u32.to_le_bytes());
            auds_strh[24..28].copy_from_slice(&22_050_u32.to_le_bytes());
            auds_strh[44..48].copy_from_slice(&1_u32.to_le_bytes());

            let mut auds_strf = vec![0_u8; 18];
            auds_strf[0..2].copy_from_slice(&1_u16.to_le_bytes());
            auds_strf[2..4].copy_from_slice(&1_u16.to_le_bytes());
            auds_strf[4..8].copy_from_slice(&22_050_u32.to_le_bytes());
            auds_strf[8..12].copy_from_slice(&22_050_u32.to_le_bytes());
            auds_strf[12..14].copy_from_slice(&1_u16.to_le_bytes());
            auds_strf[14..16].copy_from_slice(&8_u16.to_le_bytes());

            let mut auds_strl = Vec::new();
            write_chunk(&mut auds_strl, b"strh", &auds_strh);
            write_chunk(&mut auds_strl, b"strf", &auds_strf);
            write_list(&mut hdrl_body, b"strl", &auds_strl);
        }

        let mut avi_body = Vec::new();
        avi_body.extend_from_slice(b"AVI ");
        write_list(&mut avi_body, b"hdrl", &hdrl_body);
        write_list(&mut avi_body, b"movi", movi_body);

        let mut riff = Vec::with_capacity(8 + avi_body.len());
        riff.extend_from_slice(b"RIFF");
        riff.extend_from_slice(&(avi_body.len() as u32).to_le_bytes());
        riff.extend_from_slice(&avi_body);
        riff
    }

    #[test]
    fn native_avi_rejects_deeply_nested_rec_lists_without_stack_overflow() {
        let root = unique_temp_dir("avi_rec_depth");
        let width = 8_u32;
        let height = 8_u32;
        let dib = vec![0x40_u8; (width as usize) * 3 * (height as usize)];

        let mut inner = Vec::new();
        write_chunk(&mut inner, b"00db", &dib);
        write_chunk(&mut inner, b"01wb", &[192_u8; 32]);

        let wrap_nested = |payload: &[u8], depth: usize| -> Vec<u8> {
            let mut cur = payload.to_vec();
            for _ in 0..depth {
                let mut wrapped = Vec::with_capacity(cur.len() + 12);
                write_list(&mut wrapped, b"rec ", &cur);
                cur = wrapped;
            }
            cur
        };

        // 64 levels of nested LIST 'rec ' must fail cleanly on depth cap without stack overflow.
        let deep_movi = wrap_nested(&inner, 64);

        // 1. With audio stream: both buffered decode (collect_movi_chunks) and streaming open
        //    (collect_movi_audio_from_reader) reject the excessive nesting cleanly.
        let deep_audio_path = root.join("deep_rec_audio.avi");
        let deep_audio_avi = build_avi_with_custom_movi(width, height, 10, true, &deep_movi);
        fs::write(&deep_audio_path, &deep_audio_avi).expect("write deep audio avi");

        let buf_err = NativeAviBackend
            .decode_buffered(&deep_audio_path, 4)
            .expect_err("64-deep rec list must be rejected in buffered decode");
        assert!(
            matches!(buf_err, VideoDecodeError::ContainerError { ref detail } if detail.contains("nesting")),
            "unexpected buffered error: {buf_err:?}"
        );

        let stream_audio_err = NativeAviStream::open(&deep_audio_path)
            .err()
            .expect("64-deep rec list must be rejected while scanning movi audio");
        assert!(
            matches!(stream_audio_err, VideoDecodeError::ContainerError { ref detail } if detail.contains("nesting")),
            "unexpected streaming audio error: {stream_audio_err:?}"
        );

        // 2. Video-only stream: NativeAviStream::next_frame_into enforces the exact same cap.
        let deep_video_path = root.join("deep_rec_video.avi");
        let deep_video_avi = build_avi_with_custom_movi(width, height, 10, false, &deep_movi);
        fs::write(&deep_video_path, &deep_video_avi).expect("write deep video avi");

        let mut stream = NativeAviStream::open(&deep_video_path).expect("open video-only avi");
        let mut scratch = Vec::new();
        let next_err = stream
            .next_frame_into(&mut scratch)
            .expect_err("64-deep rec list must be rejected in next_frame_into");
        assert!(
            matches!(next_err, VideoDecodeError::ContainerError { ref detail } if detail.contains("nesting")),
            "unexpected next_frame_into error: {next_err:?}"
        );

        // 3. Shallow valid nesting (depth 2 < MAX_AVI_REC_DEPTH) still decodes and streams cleanly.
        let shallow_movi = wrap_nested(&inner, 2);
        let shallow_path = root.join("shallow_rec.avi");
        let shallow_avi = build_avi_with_custom_movi(width, height, 10, true, &shallow_movi);
        fs::write(&shallow_path, &shallow_avi).expect("write shallow avi");

        let decoded = NativeAviBackend
            .decode_buffered(&shallow_path, 4)
            .expect("shallow rec nesting decodes cleanly");
        assert_eq!(decoded.frames_rgba.len(), 1);
        assert!(!decoded.audio_pcm.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn native_avi_bounds_oversized_frame_chunk_and_pcm_audio_amplification() {
        let root = unique_temp_dir("avi_bounds");
        let width = 16_u32;
        let height = 12_u32;
        // 16x12 24-bit DIB requires exactly 48 * 12 = 576 bytes.
        let required_bytes = avi_dib_required_bytes(width, height, 24).expect("required dib bytes");
        assert_eq!(required_bytes, 576);

        // 1. Oversized actual 00db payload (64 KiB >> 576 bytes) is rejected before resizing scratch.
        let mut oversized_movi = Vec::new();
        let huge_payload = vec![0x55_u8; 64 * 1024];
        write_chunk(&mut oversized_movi, b"00db", &huge_payload);
        let oversized_path = root.join("oversized_00db.avi");
        let oversized_avi = build_avi_with_custom_movi(width, height, 10, false, &oversized_movi);
        fs::write(&oversized_path, &oversized_avi).expect("write oversized 00db avi");

        let mut stream = NativeAviStream::open(&oversized_path).expect("open oversized avi");
        let mut rgba = Vec::new();
        let err = stream
            .next_frame_into(&mut rgba)
            .expect_err("oversized 00db chunk must be rejected");
        assert!(
            matches!(err, VideoDecodeError::ContainerError { ref detail } if detail.contains("exceeds required DIB size")),
            "unexpected oversized chunk error: {err:?}"
        );
        assert_eq!(
            stream.raw_frame_scratch.capacity(),
            0,
            "raw_frame_scratch must not allocate before size bound check"
        );

        // 2. Forged 256 MiB 00db chunk header inside a tiny file is rejected with zero allocation.
        let mut forged_movi = Vec::new();
        forged_movi.extend_from_slice(b"00db");
        forged_movi.extend_from_slice(&(256_u32 * 1024 * 1024).to_le_bytes());
        forged_movi.extend_from_slice(&[0_u8; 64]);
        let forged_path = root.join("forged_256m_00db.avi");
        let forged_avi = build_avi_with_custom_movi(width, height, 10, false, &forged_movi);
        fs::write(&forged_path, &forged_avi).expect("write forged 256m avi");

        let mut forged_stream = NativeAviStream::open(&forged_path).expect("open forged avi");
        let forged_err = forged_stream
            .next_frame_into(&mut rgba)
            .expect_err("forged 256 MiB 00db chunk must be rejected");
        assert!(
            matches!(forged_err, VideoDecodeError::ContainerError { ref detail } if detail.contains("exceeds required DIB size")),
            "unexpected forged chunk error: {forged_err:?}"
        );
        assert_eq!(forged_stream.raw_frame_scratch.capacity(), 0);

        // 3. Adversarial 8-bit mono @ 384 kHz audio cannot amplify raw bytes into a 1 GiB Vec<f32>.
        let mono_384k = AviAudioFormat {
            stream_index: 1,
            format_tag: 1,
            channels: 1,
            sample_rate: 384_000,
            block_align: 1,
            bits_per_sample: 8,
        };
        let max_src = max_avi_pcm_src_frames(mono_384k);
        let decoded_stereo_bytes = max_src * VIDEO_AUDIO_CHANNELS * std::mem::size_of::<f32>();
        assert!(
            decoded_stereo_bytes <= MAX_NATIVE_AVI_AUDIO_DECODE_BYTES,
            "8-bit mono intermediate stereo buffer {decoded_stereo_bytes} exceeded cap {MAX_NATIVE_AVI_AUDIO_DECODE_BYTES}"
        );
        assert!(
            max_raw_avi_audio_bytes(mono_384k) <= MAX_NATIVE_AVI_AUDIO_FRAMES,
            "raw 8-bit mono cap should stay bounded to <= 8 MiB"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn take_last_missing_external_tool_hint_and_ffmpeg_cli_entry_clears_stale_tls() {
        let root = unique_temp_dir("ffmpeg_tls_clear");
        let bik_path = root.join("intro.bik");
        fs::write(&bik_path, b"BIKi\x00\x00\x00\x00\x00\x00\x00\x00").expect("write bik");
        let missing_file = root.join("nonexistent.bik");

        clear_missing_external_tool_hint();
        let backend = FfmpegCliBackend::with_tool_paths(
            "lhr_nonexistent_ffprobe_tls_test",
            "lhr_nonexistent_ffmpeg_tls_test",
        );

        // Missing tool sets TLS hint; take_last_missing_external_tool_hint() returns & clears it.
        assert!(backend
            .probe(&bik_path)
            .expect_err("missing ffprobe")
            .is_external_tool_missing());
        let taken = take_last_missing_external_tool_hint()
            .expect("take_last_missing_external_tool_hint should return recorded hint");
        assert!(taken.contains("ffprobe"));
        assert!(take_last_missing_external_tool_hint().is_none());
        assert!(last_missing_external_tool_hint().is_none());

        // Direct FfmpegCliBackend::{probe, decode_buffered, open_streaming} clear any stale hint at entry.
        assert!(backend
            .probe(&bik_path)
            .expect_err("missing ffprobe")
            .is_external_tool_missing());
        assert!(last_missing_external_tool_hint().is_some());
        assert!(matches!(
            backend.probe(&missing_file),
            Err(VideoDecodeError::FileNotFound { .. })
        ));
        assert!(last_missing_external_tool_hint().is_none());

        assert!(backend
            .probe(&bik_path)
            .expect_err("missing ffprobe")
            .is_external_tool_missing());
        assert!(last_missing_external_tool_hint().is_some());
        assert!(matches!(
            backend.decode_buffered(&bik_path, 0),
            Err(VideoDecodeError::InvalidArgument { .. })
        ));
        assert!(last_missing_external_tool_hint().is_none());

        assert!(backend
            .probe(&bik_path)
            .expect_err("missing ffprobe")
            .is_external_tool_missing());
        assert!(last_missing_external_tool_hint().is_some());
        assert!(matches!(
            backend.open_streaming(&missing_file),
            Err(VideoDecodeError::FileNotFound { .. })
        ));
        assert!(last_missing_external_tool_hint().is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn read_bounded_reader_enforces_byte_cap_without_oom() {
        let exact = read_bounded_reader(std::io::Cursor::new(vec![0x5A_u8; 128]), 128)
            .expect("read exact")
            .expect("within cap");
        assert_eq!(exact.len(), 128);
        assert!(exact.iter().all(|&b| b == 0x5A));

        let exceeded = read_bounded_reader(std::io::repeat(0xAA), 128)
            .expect("bounded read of infinite stream should succeed")
            .expect_err("infinite stream must trigger bounded-size error");
        assert_eq!(exceeded, 129);
    }

    fn build_synthetic_a1_dta(entry_name: &[u8], content: &[u8]) -> Vec<u8> {
        let k1: u32 = 0x3d98_766c;
        let k2: u32 = 0xde70_09cd;
        let mut key = [0_u8; 8];
        key[..4].copy_from_slice(&k2.to_le_bytes());
        key[4..].copy_from_slice(&k1.to_le_bytes());
        let xor_key = |buf: &mut [u8]| {
            for (i, byte) in buf.iter_mut().enumerate() {
                *byte ^= key[i % 8];
            }
        };

        let mut name = entry_name.to_vec();
        if !name.ends_with(&[0]) {
            name.push(0);
        }
        let data_offset = 20 + 32 + name.len();
        let payload_length = content.len() + 1;
        let mut bytes = vec![0_u8; 20];
        bytes[..4].copy_from_slice(b"ISD0");

        let mut record = vec![0_u8; 32];
        for (offset, word) in [
            (0, (32 + name.len() + 4 + payload_length) as u32),
            (4, 32),
            (16, content.len() as u32),
            (20, 1),
        ] {
            record[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        record[24..26].copy_from_slice(&(name.len() as u16 | 0x8000).to_le_bytes());
        xor_key(&mut record);
        bytes.extend(record);

        let mut encoded_name = name.clone();
        xor_key(&mut encoded_name);
        bytes.extend(encoded_name);

        bytes.extend((payload_length as u32).to_le_bytes());
        let mut payload = vec![0_u8];
        payload.extend_from_slice(content);
        xor_key(&mut payload);
        bytes.extend(payload);

        let table_offset = bytes.len();
        let mut row = vec![0_u8; 28];
        let upper = name[..name.len() - 1].to_ascii_uppercase();
        let hash =
            ((upper.len() as u32) << 16) | upper.iter().map(|&v| u32::from(v)).sum::<u32>();
        row[..4].copy_from_slice(&hash.to_le_bytes());
        row[4..8].copy_from_slice(&20_u32.to_le_bytes());
        row[8..12].copy_from_slice(&(data_offset as u32).to_le_bytes());
        let suffix = &upper[upper.len().saturating_sub(16)..];
        row[12..12 + suffix.len()].copy_from_slice(suffix);
        xor_key(&mut row);
        bytes.extend(row);

        let mut header = Vec::new();
        for word in [1_u32, table_offset as u32, 28, 0] {
            header.extend(word.to_le_bytes());
        }
        xor_key(&mut header);
        bytes[4..20].copy_from_slice(&header);
        bytes
    }

    #[test]
    fn resolved_video_file_cleans_up_extracted_temp_and_prefers_loose_files() {
        let root = unique_temp_dir("resolved_video_dta");
        let videos_dir = root.join("videos");
        fs::create_dir_all(&videos_dir).expect("create videos dir");

        // 1. Loose file on disk is preferred directly without creating a temp file or deleting on Drop.
        let loose_path = videos_dir.join("logo1.avi");
        fs::write(&loose_path, b"LOOSE_AVI").expect("write loose logo1.avi");

        // 2. DTA-only video lives inside A1.dta (no loose file on disk).
        let dta_payload = b"BIKi_SYNTHETIC_DTA_VIDEO_PAYLOAD";
        let dta_bytes = build_synthetic_a1_dta(b"videos\\intro.bik", dta_payload);
        fs::write(root.join("A1.dta"), &dta_bytes).expect("write synthetic A1.dta");

        let installation = lhr_assets::Installation::open(&root).expect("open installation");

        // Traversal / empty / NUL names are rejected.
        assert!(resolve_video_from_installation(&installation, &root, "").is_none());
        assert!(resolve_video_from_installation(&installation, &root, "   ").is_none());
        assert!(resolve_video_from_installation(&installation, &root, "../intro").is_none());
        assert!(resolve_video_from_installation(&installation, &root, "intro\0.bik").is_none());

        // Loose file resolves directly with is_extracted_from_dta() == false and survives Drop.
        {
            let resolved_loose = resolve_video_from_installation(&installation, &root, "logo1")
                .expect("resolve loose logo1");
            assert!(!resolved_loose.is_extracted_from_dta());
            assert_eq!(resolved_loose.path(), loose_path.as_path());
        }
        assert!(
            loose_path.is_file(),
            "loose video file must not be deleted on ResolvedVideoFile::drop"
        );

        // DTA-only video extracts to a unique temp file preserving .bik extension and cleans up on Drop.
        let extracted_path = {
            let resolved_dta = resolve_video_from_installation(&installation, &root, "intro")
                .expect("resolve DTA-backed intro");
            assert!(resolved_dta.is_extracted_from_dta());
            let path = resolved_dta.path().to_path_buf();
            assert_eq!(path.extension().and_then(|e| e.to_str()), Some("bik"));
            assert!(path.is_file(), "extracted temp file must exist while handle is alive");
            assert_eq!(
                fs::read(&path).expect("read extracted temp file"),
                dta_payload
            );
            path
        };
        assert!(
            !extracted_path.exists(),
            "extracted temp file must be removed automatically on ResolvedVideoFile::drop"
        );

        // Direct explicit-extension DTA lookup also works and cleans up on Drop.
        let explicit_path = {
            let resolved_explicit =
                resolve_video_from_installation(&installation, &root, "intro.bik")
                    .expect("resolve explicit DTA-backed intro.bik");
            assert!(resolved_explicit.is_extracted_from_dta());
            let path = resolved_explicit.path().to_path_buf();
            assert!(path.is_file());
            path
        };
        assert!(!explicit_path.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
