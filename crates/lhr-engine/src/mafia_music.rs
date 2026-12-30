//! Authentic Mafia 1 OGG soundtrack routing, pure-Rust `lewton` Ogg Vorbis
//! decoding (with `ffmpeg` fallback), non-blocking async track loading, and
//! 16-bit stereo WAV export for live playback and MP4 audio muxing.
#![forbid(unsafe_code)]

use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;

use crate::mise01_mission::Mise01Phase;

/// Decoded interleaved stereo `f32` PCM at [`MUSIC_SAMPLE_RATE`] (`44_100` Hz),
/// matching [`load_mission_music_pcm`] and `GameplayAudioBridge::set_music_pcm`.
pub type LoadedMusicTrack = Vec<f32>;

/// Maximum bounded in-memory soundtrack length in seconds (5 minutes).
///
/// At 44,100 Hz stereo `f32`, 300 seconds uses at most `300 * 44_100 * 2 * 4` ≈ 105.8 MiB,
/// allowing full retail Mafia 1 soundtrack tracks to play without mid-track truncation.
pub const MAX_MUSIC_SECONDS: f32 = 300.0;

/// Minimum decode window accepted by [`decode_ogg_to_stereo_f32`].
const MIN_MUSIC_SECONDS: f32 = 0.1;

/// Canonical decoded stereo sample rate in Hz (matches live CPAL output).
pub const MUSIC_SAMPLE_RATE: u32 = 44_100;

/// Authentic Czech `MISE01` voice-over dialogue WAV paths from `a0.dta`.
pub const MISE01_VOICE_TRACKS: [&str; 3] = [
    "sounds/00010010.wav",
    "sounds/00010020.wav",
    "sounds/00010030.wav",
];

/// Maximum number of Czech voice-over dialogue WAV tracks discovered per chapter.
pub const MAX_CHAPTER_VOICE_TRACKS: usize = 6;

/// Complete verified catalog of all 37 retail `AB.dta` `sounds/music/*.ogg` tracks.
pub const ALL_RETAIL_MUSIC_TRACKS: [&str; 37] = [
    "sounds/music/01 - main theme.ogg",
    "sounds/music/02 - main theme (short version).ogg",
    "sounds/music/03 - fate.ogg",
    "sounds/music/04 - sorrow and church.ogg",
    "sounds/music/05 - calm.ogg",
    "sounds/music/06 - briefing - bad.ogg",
    "sounds/music/07 - briefing - conspiracy.ogg",
    "sounds/music/08 - briefing - good.ogg",
    "sounds/music/09 - fighting theme 1.ogg",
    "sounds/music/10 - fighting theme 2.ogg",
    "sounds/music/11 - night psycho.ogg",
    "sounds/music/12 - quiet before storm.ogg",
    "sounds/music/12_scene music.ogg",
    "sounds/music/13 - game over.ogg",
    "sounds/music/14 - success.ogg",
    "sounds/music/15 - surprise 1.ogg",
    "sounds/music/16 - surprise 2.ogg",
    "sounds/music/17 - saras theme.ogg",
    "sounds/music/18 - escalation.ogg",
    "sounds/music/19 - carchase 1.ogg",
    "sounds/music/20 - carchase 2.ogg",
    "sounds/music/city_music_01.ogg",
    "sounds/music/city_music_02.ogg",
    "sounds/music/city_music_03.ogg",
    "sounds/music/city_music_04.ogg",
    "sounds/music/city_music_05.ogg",
    "sounds/music/city_music_06.ogg",
    "sounds/music/city_music_07.ogg",
    "sounds/music/city_music_08.ogg",
    "sounds/music/city_music_09.ogg",
    "sounds/music/city_music_10.ogg",
    "sounds/music/city_music_11.ogg",
    "sounds/music/city_music_12.ogg",
    "sounds/music/city_music_13.ogg",
    "sounds/music/city_music_15.ogg",
    "sounds/music/lake of fire.ogg",
    "sounds/music/mise02-ulicka.ogg",
];

/// All 14 retail Lost Heaven city jazz/swing radio tracks (`AB.dta`) mapped to
/// clean Czech 1930s display titles for in-car / Freeride radio switching.
pub const CITY_RADIO_TRACKS: [(&str, &str); 14] = [
    (
        "sounds/music/city_music_01.ogg",
        "Rádio Lost Heaven — Skladba 1 (Little Italy)",
    ),
    (
        "sounds/music/city_music_02.ogg",
        "Rádio Lost Heaven — Skladba 2 (Central Island)",
    ),
    (
        "sounds/music/city_music_03.ogg",
        "Rádio Lost Heaven — Skladba 3 (Downtown)",
    ),
    (
        "sounds/music/city_music_04.ogg",
        "Rádio Lost Heaven — Skladba 4 (New Ark)",
    ),
    (
        "sounds/music/city_music_05.ogg",
        "Rádio Lost Heaven — Skladba 5 (Noční město)",
    ),
    (
        "sounds/music/city_music_06.ogg",
        "Rádio Lost Heaven — Skladba 6 (Chinatown)",
    ),
    (
        "sounds/music/city_music_07.ogg",
        "Rádio Lost Heaven — Skladba 7 (Works Quarter)",
    ),
    (
        "sounds/music/city_music_08.ogg",
        "Rádio Lost Heaven — Skladba 8 (Oakwood)",
    ),
    (
        "sounds/music/city_music_09.ogg",
        "Rádio Lost Heaven — Skladba 9 (Oak Hill)",
    ),
    (
        "sounds/music/city_music_10.ogg",
        "Rádio Lost Heaven — Skladba 10 (Přístav)",
    ),
    (
        "sounds/music/city_music_11.ogg",
        "Rádio Lost Heaven — Skladba 11 (Hoboken)",
    ),
    (
        "sounds/music/city_music_12.ogg",
        "Rádio Lost Heaven — Skladba 12 (Swing Club)",
    ),
    (
        "sounds/music/city_music_13.ogg",
        "Rádio Lost Heaven — Skladba 13 (Velký orchestr)",
    ),
    (
        "sounds/music/city_music_15.ogg",
        "Rádio Lost Heaven — Skladba 14 (Noční jazz)",
    ),
];

/// Cycle through [`CITY_RADIO_TRACKS`] by `delta` (e.g. `+1` for next track `N`,
/// `-1` for previous track `B`), wrapping cleanly modulo 14.
///
/// When `current_path` is `None` or not in [`CITY_RADIO_TRACKS`], stepping
/// forward (`delta >= 0`) starts from track 1 (`city_music_01.ogg`), and
/// stepping backward (`delta < 0`) wraps from the end (`city_music_15.ogg`).
pub fn cycle_city_radio_track(
    current_path: Option<&str>,
    delta: isize,
) -> (&'static str, &'static str) {
    let len = CITY_RADIO_TRACKS.len() as i128;
    let delta_i128 = delta as i128;
    let current_idx = current_path.and_then(|raw| {
        let normalized = raw.trim().replace('\\', "/").to_ascii_lowercase();
        CITY_RADIO_TRACKS
            .iter()
            .position(|(path, _)| *path == normalized)
    });

    let next_idx = match current_idx {
        Some(idx) => (idx as i128 + delta_i128).rem_euclid(len) as usize,
        None => {
            if delta_i128 >= 0 {
                if delta_i128 == 0 {
                    0
                } else {
                    (delta_i128 - 1).rem_euclid(len) as usize
                }
            } else {
                delta_i128.rem_euclid(len) as usize
            }
        }
    };

    CITY_RADIO_TRACKS[next_idx]
}

/// Resolve the authentic Mafia 1 `SOUNDS\MUSIC\*.ogg` soundtrack path (from `AB.dta`)
/// for any campaign chapter, Salieri briefing, intermezzo, cutscene, showroom,
/// Freeride Extreme, or Freeride district scene.
pub fn music_track_for_mission(mission: &str, mise01_phase: Option<Mise01Phase>) -> &'static str {
    let normalized = mission.trim().to_ascii_lowercase();
    match normalized.as_str() {
        // Menus, intro, ending FMV, showroom & intermezzos
        "00menu" | "intro" | "fmv konec" => "sounds/music/01 - main theme.ogg",
        "autosalon" | "intermezzo1" => "sounds/music/02 - main theme (short version).ogg",
        "intermezzo2" | "intermezzo3" => "sounds/music/03 - fate.ogg",
        "intermezzo4" => "sounds/music/04 - sorrow and church.ogg",

        // Tutorial
        "tutorial" => "sounds/music/05 - calm.ogg",

        // Chapter 1: An Offer You Can't Refuse
        "mise01" => match mise01_phase {
            Some(Mise01Phase::BoardTaxi) | None => "sounds/music/11 - night psycho.ogg",
            Some(Mise01Phase::EscapeMorello | Mise01Phase::ReachSalieriBar) => {
                "sounds/music/19 - carchase 1.ogg"
            }
            Some(Mise01Phase::MissionComplete) => "sounds/music/14 - success.ogg",
        },

        // Chapter 2: Running Man
        "mise02" | "mise02a-taxi" => "sounds/music/city_music_02.ogg",
        "mise02-ulicka" => "sounds/music/mise02-ulicka.ogg",
        "mise02-saliery" => "sounds/music/08 - briefing - good.ogg",

        // Chapter 3: Molotov Party
        "mise03-saliery" | "mise03-salierykonec" => "sounds/music/08 - briefing - good.ogg",
        "mise03-morello" => "sounds/music/11 - night psycho.ogg",

        // Chapter 4: Ordinary Routine
        "mise04-saliery" => "sounds/music/08 - briefing - good.ogg",
        "mise04-mesto" => "sounds/music/city_music_03.ogg",
        "mise04-krajina" => "sounds/music/05 - calm.ogg",
        "mise04-motorest" => "sounds/music/09 - fighting theme 1.ogg",

        // Chapter 5: Fairplay — Sabotage
        "mise05-saliery" => "sounds/music/07 - briefing - conspiracy.ogg",
        "mise05-mesto" => "sounds/music/20 - carchase 2.ogg",

        // Chapter 6: Fairplay — Race
        "mise06-saliery" => "sounds/music/08 - briefing - good.ogg",
        "mise06-mesto" => "sounds/music/20 - carchase 2.ogg",
        "mise06-autodrom" => "sounds/music/19 - carchase 1.ogg",
        "mise06-oslava" => "sounds/music/05 - calm.ogg",

        // Chapter 7: Sarah & Better Get Used to It
        "mise07-saliery" => "sounds/music/08 - briefing - good.ogg",
        "mise07-sara" => "sounds/music/17 - saras theme.ogg",
        "mise07b-saliery" => "sounds/music/06 - briefing - bad.ogg",
        "mise07b-chuligani" => "sounds/music/09 - fighting theme 1.ogg",

        // Chapter 8: The Whore / The Priest
        "mise08-mesto" => "sounds/music/city_music_04.ogg",
        "mise08-hotel" => "sounds/music/12 - quiet before storm.ogg",
        "mise08-kostel" => "sounds/music/04 - sorrow and church.ogg",

        // Chapter 9: A Trip to the Country
        "mise09-saliery" => "sounds/music/08 - briefing - good.ogg",
        "mise09-mesto" => "sounds/music/city_music_06.ogg",
        "mise09-krajina" => "sounds/music/11 - night psycho.ogg",
        "mise09-prejimka" => "sounds/music/12_scene music.ogg",

        // Chapter 10: Omerta
        "mise10-saliery" => "sounds/music/03 - fate.ogg",
        "mise10-mesto" => "sounds/music/city_music_07.ogg",
        "mise10-letiste" => "sounds/music/10 - fighting theme 2.ogg",

        // Chapter 11: Visiting Rich People
        "mise11-saliery" => "sounds/music/06 - briefing - bad.ogg",
        "mise11-mesto" => "sounds/music/city_music_08.ogg",
        "mise11-vila" => "sounds/music/11 - night psycho.ogg",

        // Chapter 12: A Great Deal
        "mise12-saliery" => "sounds/music/07 - briefing - conspiracy.ogg",
        "mise12-mesto" => "sounds/music/city_music_09.ogg",
        "mise12-garage" => "sounds/music/09 - fighting theme 1.ogg",

        // Chapter 13: Bon Appétit
        "mise13-mesto" => "sounds/music/city_music_10.ogg",
        "mise13-restaurace" => "sounds/music/15 - surprise 1.ogg",
        "mise13-mesto2" => "sounds/music/16 - surprise 2.ogg",
        "mise13-zradce" => "sounds/music/09 - fighting theme 1.ogg",

        // Chapter 14: Happy Birthday
        "mise14-saliery" => "sounds/music/07 - briefing - conspiracy.ogg",
        "mise14-mesto" => "sounds/music/city_music_11.ogg",
        "mise14-parnik" => "sounds/music/12 - quiet before storm.ogg",

        // Chapter 15: You Lucky Bastard
        "mise15-saliery" => "sounds/music/06 - briefing - bad.ogg",
        "mise15-mesto" => "sounds/music/19 - carchase 1.ogg",
        "mise15-pristav" => "sounds/music/10 - fighting theme 2.ogg",

        // Chapter 16: Crème de la Crème
        "mise16-saliery" => "sounds/music/06 - briefing - bad.ogg",
        "mise16-mesto" => "sounds/music/20 - carchase 2.ogg",
        "mise16-krajina" => "sounds/music/18 - escalation.ogg",
        "mise16-letiste" => "sounds/music/10 - fighting theme 2.ogg",

        // Chapter 17: Election Campaign
        "mise17-saliery" => "sounds/music/06 - briefing - bad.ogg",
        "mise17-mesto" => "sounds/music/city_music_12.ogg",
        "mise17-vezeni" => "sounds/music/11 - night psycho.ogg",

        // Chapter 18: Just for Relaxation
        "mise18-saliery" => "sounds/music/07 - briefing - conspiracy.ogg",
        "mise18-mesto" => "sounds/music/city_music_13.ogg",
        "mise18-pristav" | "mise18-banka" => "sounds/music/10 - fighting theme 2.ogg",

        // Chapter 19: Moonlighting
        "mise19-pauli" => "sounds/music/07 - briefing - conspiracy.ogg",
        "mise19-mesto" => "sounds/music/city_music_15.ogg",
        "mise19-banka" => "sounds/music/10 - fighting theme 2.ogg",

        // Chapter 20: The Death of Art
        "mise20-pauli" => "sounds/music/03 - fate.ogg",
        "mise20-mesto" => "sounds/music/12 - quiet before storm.ogg",
        "mise20-galery" => "sounds/music/10 - fighting theme 2.ogg",

        // Freeride Extreme
        "extreme" | "freeride_extreme" | "freextreme" => "sounds/music/lake of fire.ogg",

        // Freeride day, night, countryside & districts
        "freeride" | "freeitaly" => "sounds/music/city_music_01.ogg",
        "freeridenoc" => "sounds/music/city_music_05.ogg",
        "freekrajina" | "freekrajinanoc" => "sounds/music/05 - calm.ogg",
        "freechina" => "sounds/music/city_music_06.ogg",
        "freeworks" => "sounds/music/city_music_07.ogg",
        "freeoakwood" => "sounds/music/city_music_08.ogg",
        "freenewark" => "sounds/music/city_music_09.ogg",
        "freecentral" => "sounds/music/city_music_10.ogg",
        "freehoboken" => "sounds/music/city_music_11.ogg",

        other => {
            if other.starts_with("intermezzo") {
                "sounds/music/02 - main theme (short version).ogg"
            } else if other.starts_with("fmv") {
                "sounds/music/01 - main theme.ogg"
            } else if other.contains("saliery") {
                "sounds/music/08 - briefing - good.ogg"
            } else if other.contains("extreme") {
                "sounds/music/lake of fire.ogg"
            } else if other.starts_with("freeride") || other.starts_with("free") {
                if other.contains("krajina") {
                    "sounds/music/05 - calm.ogg"
                } else if other.contains("noc") {
                    "sounds/music/city_music_05.ogg"
                } else {
                    "sounds/music/city_music_01.ogg"
                }
            } else {
                "sounds/music/city_music_02.ogg"
            }
        }
    }
}

/// Returns `Some(stem)` if `path` is a canonical 8-digit voice-over WAV under
/// `sounds/` (e.g. `"sounds/02010010.wav"` -> `Some("02010010")`).
fn voice_wav_eight_digit_stem(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("sounds/")?;
    if rest.contains('/') {
        return None;
    }
    let stem = rest.strip_suffix(".wav")?;
    if stem.len() == 8 && stem.bytes().all(|b| b.is_ascii_digit()) {
        Some(stem)
    } else {
        None
    }
}

/// Extract a chapter number `2..=20` from normalized mission names like
/// `"mise02a-taxi"`, `"mise06-autodrom"`, `"mise20-galery"`, etc.
fn parse_campaign_chapter_number(normalized: &str) -> Option<u8> {
    let rest = normalized.strip_prefix("mise")?;
    let bytes = rest.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_digit() || !bytes[1].is_ascii_digit() {
        return None;
    }
    let tens = bytes[0] - b'0';
    let ones = bytes[1] - b'0';
    let num = tens * 10 + ones;
    if (2..=20).contains(&num) {
        Some(num)
    } else {
        None
    }
}

/// Discover deterministic, alphabetically sorted Czech voice-over dialogue WAV
/// paths (`A0.dta`) for `mission` from `installation`:
/// - `MISE01`: returns the 3 iconic [`MISE01_VOICE_TRACKS`] (`00010010`,
///   `00010020`, `00010030`) first when present, followed by additional sorted
///   `sounds/0001xxxx.wav` entries (up to [`MAX_CHAPTER_VOICE_TRACKS`]).
/// - Chapters 2..=20 (`mise02*`..`mise20*`): derives 2-digit prefix `MM` and
///   collects up to 6 sorted `sounds/{MM}01xxxx.wav` / `sounds/{MM}99xxxx.wav`
///   entries present in `installation`.
/// - `TUTORIAL`: discovers `sounds/0000xxxx.wav` or `sounds/0101xxxx.wav`.
/// - `EXTREME`: discovers `sounds/21xxxxxx.wav` or `sounds/25xxxxxx.wav`.
/// - Returns an empty `Vec` gracefully on synthetic installations without `A0.dta`.
pub fn chapter_voice_tracks_for_mission(
    mission: &str,
    installation: &lhr_assets::Installation,
) -> Vec<String> {
    let Ok(all_sounds) = installation.asset_paths("sounds") else {
        return Vec::new();
    };
    if all_sounds.is_empty() {
        return Vec::new();
    }

    let normalized = mission.trim().to_ascii_lowercase();
    let mut voice_wavs: Vec<&String> = all_sounds
        .iter()
        .filter(|path| voice_wav_eight_digit_stem(path).is_some())
        .collect();
    voice_wavs.sort_unstable();

    let mut result = Vec::new();
    let push_matching = |prefix: &str, out: &mut Vec<String>| {
        for path in &voice_wavs {
            if out.len() >= MAX_CHAPTER_VOICE_TRACKS {
                break;
            }
            if let Some(stem) = voice_wav_eight_digit_stem(path) {
                if stem.starts_with(prefix) && !out.iter().any(|existing| existing == *path) {
                    out.push((*path).clone());
                }
            }
        }
    };

    if normalized == "mise01"
        || (normalized.starts_with("mise01")
            && !normalized.as_bytes().get(6).is_some_and(u8::is_ascii_digit))
    {
        for &iconic in &MISE01_VOICE_TRACKS {
            if voice_wavs.iter().any(|p| p.as_str() == iconic) {
                result.push(iconic.to_string());
            }
        }
        push_matching("0001", &mut result);
    } else if normalized == "tutorial" {
        push_matching("0000", &mut result);
        if result.len() < MAX_CHAPTER_VOICE_TRACKS {
            push_matching("0101", &mut result);
        }
    } else if normalized == "extreme" || normalized.contains("extreme") {
        push_matching("21", &mut result);
        if result.is_empty() {
            push_matching("25", &mut result);
        }
    } else if let Some(chapter) = parse_campaign_chapter_number(&normalized) {
        let primary_prefix = format!("{chapter:02}01");
        let secondary_prefix = format!("{chapter:02}99");
        push_matching(&primary_prefix, &mut result);
        if result.len() < MAX_CHAPTER_VOICE_TRACKS {
            push_matching(&secondary_prefix, &mut result);
        }
    }

    result
}

/// Clamp `max_seconds` to the bounded `0.1..=MAX_MUSIC_SECONDS` window.
fn clamp_music_seconds(max_seconds: f32) -> f32 {
    if max_seconds.is_finite() {
        max_seconds.clamp(MIN_MUSIC_SECONDS, MAX_MUSIC_SECONDS)
    } else {
        MAX_MUSIC_SECONDS
    }
}

/// Convert an `i16` PCM sample to normalized `f32` in `[-1.0, 1.0]`.
#[inline]
fn i16_sample_to_f32(sample: i16) -> f32 {
    (f32::from(sample) / 32_768.0).clamp(-1.0, 1.0)
}

#[inline]
fn sanitize_pcm_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Append interleaved `i16` samples (`1`, `2`, or `>2` channels) into `dst` as
/// interleaved stereo `f32` (`L, R`), stopping once `dst` reaches
/// `max_total_frames` stereo frames.
fn append_interleaved_i16_as_stereo_f32(
    dst: &mut Vec<f32>,
    samples: &[i16],
    channels: usize,
    max_total_frames: usize,
) {
    if channels == 0 || samples.is_empty() {
        return;
    }
    let current_frames = dst.len() / 2;
    let remaining_frames = max_total_frames.saturating_sub(current_frames);
    if remaining_frames == 0 {
        return;
    }

    match channels {
        1 => {
            let take = samples.len().min(remaining_frames);
            dst.reserve(take.saturating_mul(2));
            for &sample in &samples[..take] {
                let s = i16_sample_to_f32(sample);
                dst.push(s);
                dst.push(s);
            }
        }
        2 => {
            let frames = (samples.len() / 2).min(remaining_frames);
            dst.reserve(frames.saturating_mul(2));
            for &frame in samples[..frames * 2].as_chunks::<2>().0 {
                dst.push(i16_sample_to_f32(frame[0]));
                dst.push(i16_sample_to_f32(frame[1]));
            }
        }
        ch => {
            let frames = (samples.len() / ch).min(remaining_frames);
            dst.reserve(frames.saturating_mul(2));
            for frame in samples[..frames * ch].chunks_exact(ch) {
                dst.push(i16_sample_to_f32(frame[0]));
                dst.push(i16_sample_to_f32(frame[1]));
            }
        }
    }
}

/// Resample interleaved stereo `f32` PCM from `src_rate` Hz to `dst_rate` Hz
/// using linear interpolation, capping output length at `max_dst_frames`
/// stereo frames.
#[must_use]
pub fn resample_stereo_pcm(
    stereo_pcm: &[f32],
    src_rate: u32,
    dst_rate: u32,
    max_dst_frames: usize,
) -> Vec<f32> {
    let src_frames = stereo_pcm.len() / 2;
    if src_frames == 0 || src_rate == 0 || dst_rate == 0 || max_dst_frames == 0 {
        return Vec::new();
    }

    if src_rate == dst_rate {
        let take_frames = src_frames.min(max_dst_frames);
        return stereo_pcm[..take_frames * 2]
            .iter()
            .copied()
            .map(sanitize_pcm_sample)
            .collect();
    }

    let exact_out =
        ((src_frames as f64) * f64::from(dst_rate) / f64::from(src_rate)).round() as usize;
    let out_frames = exact_out.max(1).min(max_dst_frames);
    let step = f64::from(src_rate) / f64::from(dst_rate);
    let last_idx = src_frames - 1;

    let mut out = Vec::with_capacity(out_frames.saturating_mul(2));
    for i in 0..out_frames {
        let pos = (i as f64) * step;
        let idx0 = (pos.floor() as usize).min(last_idx);
        let idx1 = (idx0 + 1).min(last_idx);
        let frac = (pos - idx0 as f64).clamp(0.0, 1.0) as f32;

        let l0 = sanitize_pcm_sample(stereo_pcm[idx0 * 2]);
        let r0 = sanitize_pcm_sample(stereo_pcm[idx0 * 2 + 1]);
        let l1 = sanitize_pcm_sample(stereo_pcm[idx1 * 2]);
        let r1 = sanitize_pcm_sample(stereo_pcm[idx1 * 2 + 1]);

        out.push((l0 + (l1 - l0) * frac).clamp(-1.0, 1.0));
        out.push((r0 + (r1 - r0) * frac).clamp(-1.0, 1.0));
    }
    out
}

const OGG_RESAMPLE_OVERLAP_FRAMES: u64 = 16;

fn flush_ogg_segment(
    segment_stereo: &mut Vec<f32>,
    seg_src_frames_seen: &mut u64,
    seg_src_base: &mut u64,
    segment_rate: u32,
    out_pcm: &mut Vec<f32>,
    produced_out_frames: &mut u64,
    first_frame: u64,
    total_needed_out_frames: u64,
) {
    let total_src_frames = *seg_src_frames_seen;
    let src_base = *seg_src_base;
    *seg_src_frames_seen = 0;
    *seg_src_base = 0;

    if total_src_frames == 0 {
        segment_stereo.clear();
        return;
    }
    let remaining_out = total_needed_out_frames.saturating_sub(*produced_out_frames);
    if remaining_out == 0 {
        segment_stereo.clear();
        return;
    }

    let seg_out_frames = if segment_rate == MUSIC_SAMPLE_RATE {
        total_src_frames.min(remaining_out)
    } else {
        let exact_out = ((total_src_frames as f64) * f64::from(MUSIC_SAMPLE_RATE)
            / f64::from(segment_rate))
        .round();
        let exact_u64 =
            if exact_out.is_finite() && exact_out >= 0.0 && exact_out < (u64::MAX as f64) {
                exact_out as u64
            } else {
                u64::MAX
            };
        exact_u64.max(1).min(remaining_out)
    };

    let seg_start = *produced_out_frames;
    let seg_end = seg_start.saturating_add(seg_out_frames);
    *produced_out_frames = seg_end;

    let keep_start = first_frame.max(seg_start);
    let keep_end = total_needed_out_frames.min(seg_end);
    if keep_start < keep_end && !segment_stereo.is_empty() {
        let local_start = keep_start - seg_start;
        let local_end = keep_end - seg_start;
        let buf_frames = segment_stereo.len() / 2;

        if segment_rate == MUSIC_SAMPLE_RATE {
            let buf_start = usize::try_from(local_start.saturating_sub(src_base))
                .unwrap_or(buf_frames)
                .min(buf_frames);
            let buf_end = usize::try_from(local_end.saturating_sub(src_base))
                .unwrap_or(buf_frames)
                .min(buf_frames);
            if buf_start < buf_end {
                if out_pcm.is_empty() && buf_start == 0 {
                    let mut raw = std::mem::take(segment_stereo);
                    raw.truncate(buf_end.saturating_mul(2));
                    *out_pcm = raw;
                } else {
                    out_pcm.extend_from_slice(
                        &segment_stereo[buf_start.saturating_mul(2)..buf_end.saturating_mul(2)],
                    );
                }
            }
        } else if buf_frames > 0 {
            let step = f64::from(segment_rate) / f64::from(MUSIC_SAMPLE_RATE);
            let last_src_idx = total_src_frames - 1;
            let last_buf_idx = buf_frames - 1;
            let out_count = usize::try_from(local_end - local_start).unwrap_or(0);
            out_pcm.reserve(out_count.saturating_mul(2));
            for i in local_start..local_end {
                let pos = (i as f64) * step;
                let src_idx0 = (pos.floor() as u64).min(last_src_idx);
                let src_idx1 = (src_idx0 + 1).min(last_src_idx);
                let frac = (pos - src_idx0 as f64).clamp(0.0, 1.0) as f32;

                let b0 = usize::try_from(src_idx0.saturating_sub(src_base))
                    .unwrap_or(last_buf_idx)
                    .min(last_buf_idx);
                let b1 = usize::try_from(src_idx1.saturating_sub(src_base))
                    .unwrap_or(last_buf_idx)
                    .min(last_buf_idx);

                let l0 = sanitize_pcm_sample(segment_stereo[b0 * 2]);
                let r0 = sanitize_pcm_sample(segment_stereo[b0 * 2 + 1]);
                let l1 = sanitize_pcm_sample(segment_stereo[b1 * 2]);
                let r1 = sanitize_pcm_sample(segment_stereo[b1 * 2 + 1]);

                out_pcm.push((l0 + (l1 - l0) * frac).clamp(-1.0, 1.0));
                out_pcm.push((r0 + (r1 - r0) * frac).clamp(-1.0, 1.0));
            }
        }
    }
    segment_stereo.clear();
}

fn decode_ogg_lewton_window_cancellable<F>(
    ogg_bytes: &[u8],
    max_seconds: f32,
    first_frame: u64,
    should_cancel: F,
) -> Result<Vec<f32>, String>
where
    F: Fn() -> bool,
{
    if ogg_bytes.is_empty() {
        return Err("cannot decode empty OGG audio buffer".to_string());
    }

    let clamped_seconds = clamp_music_seconds(max_seconds);
    let max_out_frames = (clamped_seconds * MUSIC_SAMPLE_RATE as f32).ceil() as usize;
    let total_needed_out_frames = first_frame.saturating_add(max_out_frames as u64);

    let mut reader = lewton::inside_ogg::OggStreamReader::new(Cursor::new(ogg_bytes))
        .map_err(|err| format!("lewton OGG header decode failed: {err}"))?;

    let mut segment_rate = reader.ident_hdr.audio_sample_rate;
    let initial_channels = usize::from(reader.ident_hdr.audio_channels);
    if segment_rate == 0 || initial_channels == 0 {
        return Err(format!(
            "lewton OGG stream has invalid parameters (rate={segment_rate}, channels={initial_channels})"
        ));
    }

    let mut segment_stereo: Vec<f32> = Vec::new();
    let mut seg_src_frames_seen: u64 = 0;
    let mut seg_src_base: u64 = 0;
    let mut out_pcm: Vec<f32> = Vec::new();
    let mut produced_out_frames: u64 = 0;

    let calc_seg_cap_frames = |rate: u32, rem_out: u64| -> u64 {
        if rate == MUSIC_SAMPLE_RATE {
            rem_out
        } else {
            let scaled = ((rem_out as f64) * f64::from(rate) / f64::from(MUSIC_SAMPLE_RATE)).ceil();
            if scaled.is_finite() && scaled >= 0.0 && scaled < (u64::MAX as f64) {
                (scaled as u64).saturating_add(2)
            } else {
                u64::MAX
            }
        }
    };

    let calc_keep_from_src = |rate: u32, skip_out: u64| -> u64 {
        if skip_out == 0 {
            0
        } else if rate == MUSIC_SAMPLE_RATE {
            skip_out
        } else {
            let scaled =
                ((skip_out as f64) * f64::from(rate) / f64::from(MUSIC_SAMPLE_RATE)).floor();
            if scaled.is_finite() && scaled >= 0.0 && scaled < (u64::MAX as f64) {
                (scaled as u64).saturating_sub(OGG_RESAMPLE_OVERLAP_FRAMES)
            } else {
                u64::MAX
            }
        }
    };

    let mut seg_cap_frames = calc_seg_cap_frames(segment_rate, total_needed_out_frames);
    let mut keep_from_src = calc_keep_from_src(segment_rate, first_frame);

    loop {
        if should_cancel() {
            return Err("OGG decode cancelled".to_string());
        }
        let packet = match reader.read_dec_packet_itl() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(err) => {
                return Err(format!("lewton OGG packet decode failed: {err}"));
            }
        };

        let pkt_rate = reader.ident_hdr.audio_sample_rate;
        let pkt_channels = usize::from(reader.ident_hdr.audio_channels);
        if pkt_rate == 0 || pkt_channels == 0 {
            return Err(format!(
                "lewton OGG packet has invalid parameters (rate={pkt_rate}, channels={pkt_channels})"
            ));
        }

        if pkt_rate != segment_rate {
            flush_ogg_segment(
                &mut segment_stereo,
                &mut seg_src_frames_seen,
                &mut seg_src_base,
                segment_rate,
                &mut out_pcm,
                &mut produced_out_frames,
                first_frame,
                total_needed_out_frames,
            );
            if produced_out_frames >= total_needed_out_frames {
                break;
            }
            segment_rate = pkt_rate;
            seg_cap_frames = calc_seg_cap_frames(
                segment_rate,
                total_needed_out_frames.saturating_sub(produced_out_frames),
            );
            keep_from_src = calc_keep_from_src(
                segment_rate,
                first_frame.saturating_sub(produced_out_frames),
            );
        }

        let pkt_frames = packet.len() / pkt_channels;
        let rem_seg_src = seg_cap_frames.saturating_sub(seg_src_frames_seen);
        let usable_pkt_frames = (pkt_frames as u64).min(rem_seg_src) as usize;
        if usable_pkt_frames > 0 {
            let skip_frames = if seg_src_frames_seen < keep_from_src {
                (keep_from_src - seg_src_frames_seen).min(usable_pkt_frames as u64) as usize
            } else {
                0
            };
            if skip_frames > 0 {
                seg_src_frames_seen = seg_src_frames_seen.saturating_add(skip_frames as u64);
                seg_src_base = seg_src_base.saturating_add(skip_frames as u64);
            }
            let append_frames = usable_pkt_frames - skip_frames;
            if append_frames > 0 {
                let start_sample = skip_frames.saturating_mul(pkt_channels);
                let end_sample = usable_pkt_frames.saturating_mul(pkt_channels);
                let max_buf_frames = (segment_stereo.len() / 2).saturating_add(append_frames);
                append_interleaved_i16_as_stereo_f32(
                    &mut segment_stereo,
                    &packet[start_sample..end_sample],
                    pkt_channels,
                    max_buf_frames,
                );
                seg_src_frames_seen = seg_src_frames_seen.saturating_add(append_frames as u64);
            }
        }

        if seg_src_frames_seen >= seg_cap_frames {
            break;
        }
    }

    flush_ogg_segment(
        &mut segment_stereo,
        &mut seg_src_frames_seen,
        &mut seg_src_base,
        segment_rate,
        &mut out_pcm,
        &mut produced_out_frames,
        first_frame,
        total_needed_out_frames,
    );

    if out_pcm.is_empty() && first_frame == 0 {
        return Err("lewton produced 0 stereo PCM samples from OGG input".to_string());
    }

    Ok(out_pcm)
}

/// Pure-Rust Ogg Vorbis decoder powered by `lewton::inside_ogg::OggStreamReader`
/// (zero external `ffmpeg` dependency). Decodes mono, stereo, or multi-channel
/// Vorbis streams into interleaved `44,100` Hz stereo `f32` PCM bounded by
/// `0.1..=MAX_MUSIC_SECONDS`.
pub fn decode_ogg_bytes_pure_rust(ogg_bytes: &[u8], max_seconds: f32) -> Result<Vec<f32>, String> {
    decode_ogg_lewton_window_cancellable(ogg_bytes, max_seconds, 0, || false)
}

/// Decode Mafia 1 Ogg Vorbis bytes to interleaved stereo `f32` PCM at `44,100` Hz
/// (bounded to `0.1..=MAX_MUSIC_SECONDS`).
///
/// Uses pure-Rust `lewton::inside_ogg::OggStreamReader` first and falls back to
/// `ffmpeg` ONLY if `lewton` returns an error.
pub fn decode_ogg_bytes_to_stereo_pcm(
    ogg_bytes: &[u8],
    max_seconds: f32,
) -> Result<Vec<f32>, String> {
    if ogg_bytes.is_empty() {
        return Err("cannot decode empty OGG audio buffer".to_string());
    }
    match decode_ogg_bytes_pure_rust(ogg_bytes, max_seconds) {
        Ok(pcm) => Ok(pcm),
        Err(lewton_err) => {
            decode_audio_window(ogg_bytes, "ogg", max_seconds, None).map_err(|ffmpeg_err| {
                format!("OGG decode failed (lewton: {lewton_err}; ffmpeg fallback: {ffmpeg_err})")
            })
        }
    }
}

struct PcmWavHeader<'a> {
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data: &'a [u8],
}

impl PcmWavHeader<'_> {
    fn frames(&self) -> usize {
        let align = usize::from(self.channels) * usize::from(self.bits_per_sample / 8);
        self.data.len().checked_div(align).unwrap_or(0)
    }
}

fn parse_pcm_wav_header(wav_bytes: &[u8]) -> Result<PcmWavHeader<'_>, String> {
    let invalid = || "invalid or unsupported PCM WAV".to_string();
    if wav_bytes.get(..4) != Some(b"RIFF") || wav_bytes.get(8..12) != Some(b"WAVE") {
        return Err(invalid());
    }
    let riff_size =
        u32::from_le_bytes([wav_bytes[4], wav_bytes[5], wav_bytes[6], wav_bytes[7]]) as usize;
    let end = riff_size.checked_add(8).ok_or_else(invalid)?;
    if end > wav_bytes.len() || end < 12 {
        return Err(invalid());
    }
    let mut format = None;
    let mut payload = None;
    let mut offset = 12usize;
    while offset < end {
        let start = offset.checked_add(8).ok_or_else(invalid)?;
        let header = wav_bytes.get(offset..start).ok_or_else(invalid)?;
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let stop = start.checked_add(length).ok_or_else(invalid)?;
        let chunk = wav_bytes
            .get(start..stop)
            .filter(|_| stop <= end)
            .ok_or_else(invalid)?;
        match &header[..4] {
            b"fmt " if format.is_none() && length >= 16 => {
                let u16_at = |i: usize| u16::from_le_bytes([chunk[i], chunk[i + 1]]);
                let u32_at = |i: usize| {
                    u32::from_le_bytes([chunk[i], chunk[i + 1], chunk[i + 2], chunk[i + 3]])
                };
                format = Some((
                    u16_at(0),
                    u16_at(2),
                    u32_at(4),
                    u32_at(8),
                    u16_at(12),
                    u16_at(14),
                ));
            }
            b"data" if payload.is_none() => {
                payload = Some(chunk);
            }
            _ => {}
        }
        offset = if stop == end {
            end
        } else {
            stop.checked_add(length & 1).ok_or_else(invalid)?
        };
    }
    if offset != end {
        return Err(invalid());
    }
    let (encoding, channels, sample_rate, byte_rate, block_align, bits_per_sample) =
        format.ok_or_else(invalid)?;
    let data = payload.ok_or_else(invalid)?;
    if encoding != 1
        || !(channels == 1 || channels == 2)
        || !(bits_per_sample == 8 || bits_per_sample == 16)
        || !(1..=384_000).contains(&sample_rate)
        || block_align != channels * (bits_per_sample / 8)
        || byte_rate != sample_rate * u32::from(block_align)
        || data.is_empty()
        || !data.len().is_multiple_of(usize::from(block_align))
    {
        return Err(invalid());
    }
    Ok(PcmWavHeader {
        channels,
        sample_rate,
        bits_per_sample,
        data,
    })
}

fn decode_pcm_wav_frames_as_stereo_f32(
    data: &[u8],
    start_frame: usize,
    frame_count: usize,
    channels: usize,
    bits_per_sample: u16,
) -> Vec<f32> {
    let bytes_per_sample = usize::from(bits_per_sample / 8);
    let align = channels.saturating_mul(bytes_per_sample);
    if align == 0 || frame_count == 0 {
        return Vec::new();
    }
    let byte_start = start_frame.saturating_mul(align);
    let byte_end = byte_start
        .saturating_add(frame_count.saturating_mul(align))
        .min(data.len());
    if byte_start >= byte_end {
        return Vec::new();
    }
    let slice = &data[byte_start..byte_end];
    let mut stereo = Vec::with_capacity(frame_count.saturating_mul(2));
    match (bits_per_sample, channels) {
        (16, 1) => {
            for &sample in slice.as_chunks::<2>().0 {
                let s = i16_sample_to_f32(i16::from_le_bytes(sample));
                stereo.push(s);
                stereo.push(s);
            }
        }
        (16, 2) => {
            for &frame in slice.as_chunks::<4>().0 {
                stereo.push(i16_sample_to_f32(i16::from_le_bytes([frame[0], frame[1]])));
                stereo.push(i16_sample_to_f32(i16::from_le_bytes([frame[2], frame[3]])));
            }
        }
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
        _ => {}
    }
    stereo
}

fn decode_wav_pcm_window_pure_rust(
    wav_bytes: &[u8],
    max_seconds: f32,
    first_frame: u64,
) -> Result<Vec<f32>, String> {
    if wav_bytes.is_empty() {
        return Err("cannot decode empty WAV audio buffer".to_string());
    }
    let header = parse_pcm_wav_header(wav_bytes)?;
    let channels = usize::from(header.channels);
    let sample_rate = header.sample_rate;
    let bits_per_sample = header.bits_per_sample;
    let data = header.data;
    let src_frames = header.frames();
    if src_frames == 0 || sample_rate == 0 {
        return Err("WAV contains 0 PCM frames".to_string());
    }

    let clamped_seconds = clamp_music_seconds(max_seconds);
    let max_out_frames = (clamped_seconds * MUSIC_SAMPLE_RATE as f32).ceil() as usize;
    if max_out_frames == 0 {
        return Ok(Vec::new());
    }

    if first_frame == 0 {
        let take_src = if sample_rate == MUSIC_SAMPLE_RATE {
            src_frames.min(max_out_frames)
        } else {
            let needed = ((max_out_frames as f64) * f64::from(sample_rate)
                / f64::from(MUSIC_SAMPLE_RATE))
            .ceil() as usize;
            src_frames.min(needed.saturating_add(2))
        };
        let stereo_src =
            decode_pcm_wav_frames_as_stereo_f32(data, 0, take_src, channels, bits_per_sample);
        return Ok(resample_stereo_pcm(
            &stereo_src,
            sample_rate,
            MUSIC_SAMPLE_RATE,
            max_out_frames,
        ));
    }

    let total_out_frames = if sample_rate == MUSIC_SAMPLE_RATE {
        src_frames as u64
    } else {
        (((src_frames as f64) * f64::from(MUSIC_SAMPLE_RATE) / f64::from(sample_rate)).round()
            as u64)
            .max(1)
    };
    if first_frame >= total_out_frames {
        return Ok(Vec::new());
    }
    let out_frames = usize::try_from((total_out_frames - first_frame).min(max_out_frames as u64))
        .unwrap_or(max_out_frames);

    if sample_rate == MUSIC_SAMPLE_RATE {
        let start_src = usize::try_from(first_frame)
            .unwrap_or(src_frames)
            .min(src_frames);
        let take_src = (src_frames - start_src).min(out_frames);
        return Ok(decode_pcm_wav_frames_as_stereo_f32(
            data,
            start_src,
            take_src,
            channels,
            bits_per_sample,
        ));
    }

    let step = f64::from(sample_rate) / f64::from(MUSIC_SAMPLE_RATE);
    let last_idx = src_frames - 1;
    let min_src = (((first_frame as f64) * step).floor() as usize).min(last_idx);
    let end_out = first_frame.saturating_add(out_frames as u64);
    let max_src = (((end_out.saturating_sub(1) as f64) * step).floor() as usize + 1).min(last_idx);
    let window_src = decode_pcm_wav_frames_as_stereo_f32(
        data,
        min_src,
        max_src - min_src + 1,
        channels,
        bits_per_sample,
    );
    let local_last = (window_src.len() / 2).saturating_sub(1);
    let mut out = Vec::with_capacity(out_frames.saturating_mul(2));
    for i in first_frame..end_out {
        let pos = (i as f64) * step;
        let idx0 = (pos.floor() as usize).min(last_idx);
        let idx1 = (idx0 + 1).min(last_idx);
        let frac = (pos - idx0 as f64).clamp(0.0, 1.0) as f32;

        let b0 = idx0.saturating_sub(min_src).min(local_last);
        let b1 = idx1.saturating_sub(min_src).min(local_last);
        let l0 = sanitize_pcm_sample(window_src[b0 * 2]);
        let r0 = sanitize_pcm_sample(window_src[b0 * 2 + 1]);
        let l1 = sanitize_pcm_sample(window_src[b1 * 2]);
        let r1 = sanitize_pcm_sample(window_src[b1 * 2 + 1]);

        out.push((l0 + (l1 - l0) * frac).clamp(-1.0, 1.0));
        out.push((r0 + (r1 - r0) * frac).clamp(-1.0, 1.0));
    }
    Ok(out)
}

/// Pure-Rust PCM WAV decoder powered by zero-allocation RIFF/WAVE header parsing
/// and [`resample_stereo_pcm`] (zero external `ffmpeg` dependency).
///
/// Decodes standard 8-bit/16-bit mono/stereo PCM RIFF/WAVE inputs into interleaved
/// `44,100` Hz stereo `f32` PCM bounded by `0.1..=MAX_MUSIC_SECONDS`. Non-PCM WAV
/// codecs (e.g. IMA-ADPCM) return `Err` so callers may fall back to `ffmpeg`.
pub fn decode_wav_bytes_pure_rust(wav_bytes: &[u8], max_seconds: f32) -> Result<Vec<f32>, String> {
    decode_wav_pcm_window_pure_rust(wav_bytes, max_seconds, 0)
}

/// Decode Mafia 1 audio bytes (`"ogg"` or `"wav"`) to interleaved stereo `f32`
/// PCM at 44,100 Hz, bounded to `0.1..=MAX_MUSIC_SECONDS`.
///
/// `"ogg"` inputs decode via pure-Rust `lewton` first (falling back to `ffmpeg`
/// only on error). `"wav"` inputs decode standard 8-bit/16-bit mono/stereo PCM
/// natively via pure-Rust WAV header slicing + [`resample_stereo_pcm`],
/// falling back to `ffmpeg` ONLY for non-PCM codecs (e.g. IMA-ADPCM).
pub fn decode_audio_bytes_to_stereo_f32(
    audio_bytes: &[u8],
    input_format: &str,
    max_seconds: f32,
) -> Result<Vec<f32>, String> {
    if input_format == "ogg" {
        return decode_ogg_bytes_to_stereo_pcm(audio_bytes, max_seconds);
    }
    if input_format == "wav" {
        if audio_bytes.is_empty() {
            return Err("cannot decode empty WAV audio buffer".to_string());
        }
        if let Ok(pcm) = decode_wav_bytes_pure_rust(audio_bytes, max_seconds) {
            return Ok(pcm);
        }
    }
    decode_audio_window(audio_bytes, input_format, max_seconds, None)
}

/// Read another bounded region of an existing IShow source. Sample trimming
/// follows conversion to the mix rate, so even a seek on a non-44.1kHz input
/// and a refill halfway through a block use the same frame coordinates.
pub(super) fn decode_stream_window(
    audio_bytes: &[u8],
    format: &str,
    first_frame: u64,
) -> Result<Vec<f32>, String> {
    if format == "ogg" {
        if audio_bytes.is_empty() {
            return Err("cannot decode empty OGG audio buffer".to_string());
        }
        if let Ok(pcm) = decode_ogg_lewton_window_cancellable(
            audio_bytes,
            MAX_MUSIC_SECONDS,
            first_frame,
            || false,
        ) {
            return Ok(pcm);
        }
    } else if format == "wav" {
        if audio_bytes.is_empty() {
            return Err("cannot decode empty WAV audio buffer".to_string());
        }
        if let Ok(pcm) =
            decode_wav_pcm_window_pure_rust(audio_bytes, MAX_MUSIC_SECONDS, first_frame)
        {
            return Ok(pcm);
        }
    }
    decode_audio_window(audio_bytes, format, MAX_MUSIC_SECONDS, Some(first_frame))
}

fn decode_audio_window(
    audio_bytes: &[u8],
    input_format: &str,
    max_seconds: f32,
    first_frame: Option<u64>,
) -> Result<Vec<f32>, String> {
    let format = match input_format {
        "ogg" => "ogg",
        "wav" => "wav",
        "mp3" if first_frame.is_some() => "mp3",
        other => {
            return Err(format!(
                "unsupported audio input format {other:?} (expected \"ogg\" or \"wav\")"
            ));
        }
    };
    if audio_bytes.is_empty() {
        return Err(format!(
            "cannot decode empty {} audio buffer",
            format.to_ascii_uppercase()
        ));
    }

    let clamped_seconds = clamp_music_seconds(max_seconds);
    let duration_arg = format!("{clamped_seconds:.3}");
    let sample_rate_arg = MUSIC_SAMPLE_RATE.to_string();
    let format_label = format.to_ascii_uppercase();

    let mut decoder = Command::new("ffmpeg");
    decoder.args(["-v", "error", "-f", format, "-i", "pipe:0"]);
    if let Some(frame) = first_frame {
        let filter =
            format!("aresample={sample_rate_arg},atrim=start_sample={frame},asetpts=PTS-STARTPTS");
        decoder.args(["-af", &filter]);
    }
    let mut child = decoder
        .args([
            "-f",
            "f32le",
            "-ac",
            "2",
            "-ar",
            &sample_rate_arg,
            "-t",
            &duration_arg,
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("failed to spawn ffmpeg for {format_label} decode: {error}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg child stdin pipe unavailable".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg child stdout pipe unavailable".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "ffmpeg child stderr pipe unavailable".to_string())?;

    let input_owned = audio_bytes.to_vec();
    let writer_label = format_label.clone();
    let writer = std::thread::spawn(move || -> Result<(), String> {
        // Ignore BrokenPipe: `-t <duration>` or stdout cap kill may cause
        // ffmpeg to close stdin early once enough audio packets are decoded.
        if let Err(error) = stdin.write_all(&input_owned) {
            if error.kind() != std::io::ErrorKind::BrokenPipe {
                return Err(format!(
                    "writing {writer_label} bytes to ffmpeg stdin: {error}"
                ));
            }
        }
        let _ = stdin.flush();
        Ok(())
    });

    let stderr_reader = std::thread::spawn(move || -> Vec<u8> {
        let mut buf = Vec::new();
        let _ = stderr.take(64 * 1024).read_to_end(&mut buf);
        buf
    });

    let max_samples =
        ((clamped_seconds * MUSIC_SAMPLE_RATE as f32).ceil() as usize).saturating_mul(2);
    let max_bytes = (max_samples.saturating_mul(4)) as u64;
    let mut raw_stdout = Vec::new();
    let mut limited_stdout = stdout.take(max_bytes);
    limited_stdout
        .read_to_end(&mut raw_stdout)
        .map_err(|error| format!("reading ffmpeg {format_label} stdout: {error}"))?;
    let hit_cap = (raw_stdout.len() as u64) >= max_bytes;
    drop(limited_stdout);
    if hit_cap {
        let _ = child.kill();
    }

    let status = child
        .wait()
        .map_err(|error| format!("waiting for ffmpeg {format_label} decode: {error}"))?;
    let writer_result = writer
        .join()
        .map_err(|_| "ffmpeg stdin writer thread panicked".to_string())?;
    let stderr_bytes = stderr_reader.join().unwrap_or_default();

    if !hit_cap && !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("ffmpeg {format_label} decode failed with status {}", status)
        } else {
            format!("ffmpeg {format_label} decode failed: {stderr}")
        });
    }
    if !hit_cap {
        writer_result?;
    }

    let raw_sample_count = (raw_stdout.len() / 4) & !1;
    let sample_count = raw_sample_count.min(max_samples);
    if sample_count == 0 && first_frame.unwrap_or(0) == 0 {
        return Err(format!(
            "ffmpeg produced 0 stereo PCM samples from {format_label} input"
        ));
    }

    let mut pcm = Vec::with_capacity(sample_count);
    for &chunk in raw_stdout[..sample_count * 4].as_chunks::<4>().0 {
        let sample = f32::from_le_bytes(chunk);
        pcm.push(if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        });
    }
    Ok(pcm)
}

/// Decode Mafia 1 OGG Vorbis bytes to interleaved stereo `f32` PCM at 44,100 Hz
/// via pure-Rust `lewton` (falling back to `ffmpeg` only on error), bounded to
/// `0.1..=MAX_MUSIC_SECONDS`.
pub fn decode_ogg_to_stereo_f32(ogg_bytes: &[u8], max_seconds: f32) -> Result<Vec<f32>, String> {
    decode_ogg_bytes_to_stereo_pcm(ogg_bytes, max_seconds)
}

/// Read a WAV asset at `path` from `installation` and decode it to interleaved
/// stereo `f32` PCM at 44,100 Hz (bounded by `max_seconds`).
///
/// Standard 8-bit/16-bit mono/stereo PCM WAVs decode natively in pure Rust via
/// [`decode_wav_bytes_pure_rust`]; non-PCM codecs (e.g. IMA-ADPCM) fall back
/// to `ffmpeg`.
pub fn load_wav_as_stereo_f32(
    installation: &lhr_assets::Installation,
    path: &str,
    max_seconds: f32,
) -> Result<Vec<f32>, String> {
    let normalized = path.replace('\\', "/");
    let bytes = installation
        .read_optional(&normalized)
        .map_err(|error| format!("reading WAV audio {path}: {error:?}"))?
        .ok_or_else(|| format!("WAV audio not found in installation: {path}"))?;
    decode_audio_bytes_to_stereo_f32(&bytes, "wav", max_seconds)
}

/// Overlay interleaved stereo `src` voice PCM onto `dst` starting at
/// `start_frame` (1 frame = 2 stereo samples), ducking `dst` by
/// `music_duck.clamp(0.0, 1.0)` over the active voice span and adding
/// `src * voice_gain.clamp(0.0, 2.0)`, clamping each output sample to `[-1.0, 1.0]`.
pub fn overlay_stereo_pcm(
    dst: &mut [f32],
    src: &[f32],
    start_frame: usize,
    voice_gain: f32,
    music_duck: f32,
) {
    let dst_frames = dst.len() / 2;
    let src_frames = src.len() / 2;
    if start_frame >= dst_frames || src_frames == 0 {
        return;
    }

    let gain = if voice_gain.is_finite() {
        voice_gain.clamp(0.0, 2.0)
    } else {
        0.0
    };
    let duck = if music_duck.is_finite() {
        music_duck.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let frames_to_mix = src_frames.min(dst_frames - start_frame);

    for frame in 0..frames_to_mix {
        let di = (start_frame + frame) * 2;
        let si = frame * 2;
        let dl = if dst[di].is_finite() { dst[di] } else { 0.0 };
        let dr = if dst[di + 1].is_finite() {
            dst[di + 1]
        } else {
            0.0
        };
        let sl = if src[si].is_finite() { src[si] } else { 0.0 };
        let sr = if src[si + 1].is_finite() {
            src[si + 1]
        } else {
            0.0
        };
        dst[di] = (dl * duck + sl * gain).clamp(-1.0, 1.0);
        dst[di + 1] = (dr * duck + sr * gain).clamp(-1.0, 1.0);
    }
}

/// Read `track_path` from `installation` and decode it to interleaved stereo
/// `f32` PCM at 44,100 Hz (bounded by `max_seconds`).
pub fn load_mission_music_pcm(
    installation: &lhr_assets::Installation,
    track_path: &str,
    max_seconds: f32,
) -> Result<Vec<f32>, String> {
    let normalized = track_path.replace('\\', "/");
    let bytes = installation
        .read_optional(&normalized)
        .map_err(|error| format!("reading music track {track_path}: {error:?}"))?
        .ok_or_else(|| format!("music track not found in installation: {track_path}"))?;
    decode_ogg_to_stereo_f32(&bytes, max_seconds)
}

/// Encode interleaved stereo `f32` PCM into a standard 16-bit PCM RIFF/WAVE byte buffer.
pub fn encode_stereo_wav_i16(stereo_f32: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
    if sample_rate == 0 {
        return Err("WAV sample_rate must be non-zero".into());
    }
    if !stereo_f32.len().is_multiple_of(2) {
        return Err("stereo_f32 buffer must contain an even number of samples".into());
    }

    let data_bytes = stereo_f32
        .len()
        .checked_mul(2)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "stereo WAV payload exceeds 4 GiB RIFF limit".to_string())?;
    let riff_size = data_bytes
        .checked_add(36)
        .ok_or_else(|| "stereo WAV RIFF header size overflow".to_string())?;
    let byte_rate = sample_rate
        .checked_mul(4)
        .ok_or_else(|| "WAV byte_rate overflow".to_string())?;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format tag
    wav.extend_from_slice(&2u16.to_le_bytes()); // stereo channels
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes()); // block align (2 ch * 2 B)
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for &sample in stereo_f32 {
        let clamped = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let quantized = (clamped * 32_767.0).round() as i16;
        wav.extend_from_slice(&quantized.to_le_bytes());
    }
    Ok(wav)
}

/// Write a clean 16-bit PCM stereo `.wav` file to `path` (e.g., for muxing
/// real Mafia music + SFX into recorded H.264 MP4 gameplay videos).
pub fn write_stereo_wav_i16(
    path: &Path,
    stereo_f32: &[f32],
    sample_rate: u32,
) -> Result<(), String> {
    let wav = encode_stereo_wav_i16(stereo_f32, sample_rate)?;
    std::fs::write(path, &wav)
        .map_err(|error| format!("writing stereo WAV {}: {error}", path.display()))
}

struct MusicLoadRequest {
    generation: u64,
    installation: Arc<lhr_assets::Installation>,
    track_name: String,
}

struct MusicLoadResult {
    generation: u64,
    track_name: String,
    outcome: Result<LoadedMusicTrack, String>,
}

struct LoaderQueueState {
    pending: Option<MusicLoadRequest>,
    shutdown: bool,
}

/// Non-blocking background music track loader that decodes OGG soundtrack files
/// on a dedicated worker thread using a monotonically increasing generation
/// counter so rapid `N`/`B` radio switches discard stale tracks cleanly without
/// blocking the render loop.
pub struct AsyncMusicTrackLoader {
    generation: u64,
    latest_generation: Arc<AtomicU64>,
    loading: bool,
    queue: Arc<(Mutex<LoaderQueueState>, Condvar)>,
    result_tx: Option<mpsc::Sender<MusicLoadResult>>,
    result_rx: mpsc::Receiver<MusicLoadResult>,
    worker: Option<JoinHandle<()>>,
}

impl Default for AsyncMusicTrackLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl AsyncMusicTrackLoader {
    /// Creates an idle [`AsyncMusicTrackLoader`] without spawning a worker
    /// thread until the first [`Self::request_track`] call.
    #[must_use]
    pub fn new() -> Self {
        let (result_tx, result_rx) = mpsc::channel();
        Self {
            generation: 0,
            latest_generation: Arc::new(AtomicU64::new(0)),
            loading: false,
            queue: Arc::new((
                Mutex::new(LoaderQueueState {
                    pending: None,
                    shutdown: false,
                }),
                Condvar::new(),
            )),
            result_tx: Some(result_tx),
            result_rx,
            worker: None,
        }
    }

    /// Returns the monotonically increasing request generation counter.
    #[must_use]
    pub const fn current_generation(&self) -> u64 {
        self.generation
    }

    /// Returns `true` while the most recently requested track has not yet been
    /// delivered or resolved via [`Self::poll_ready`].
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        self.loading
    }

    /// Enqueues an asynchronous load and pure-Rust OGG Vorbis decode of
    /// `track_name` from `installation`, superseding any previously requested
    /// generation so stale results are discarded cleanly.
    pub fn request_track(
        &mut self,
        installation: Arc<lhr_assets::Installation>,
        track_name: String,
    ) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.latest_generation.store(generation, Ordering::Release);
        self.loading = true;

        self.ensure_worker_started();
        if self.worker.is_none() {
            self.loading = false;
            return;
        }

        let (lock, cvar) = &*self.queue;
        if let Ok(mut state) = lock.lock() {
            state.pending = Some(MusicLoadRequest {
                generation,
                installation,
                track_name,
            });
            cvar.notify_one();
        }
    }

    /// Non-blocking poll returning `Some((track_name, LoadedMusicTrack))` when
    /// the latest requested generation finishes decoding. Any results from
    /// superseded generations are silently discarded.
    pub fn poll_ready(&mut self) -> Option<(String, LoadedMusicTrack)> {
        let mut ready = None;
        loop {
            match self.result_rx.try_recv() {
                Ok(result) => {
                    if result.generation != self.generation {
                        continue;
                    }
                    self.loading = false;
                    if let Ok(track) = result.outcome {
                        ready = Some((result.track_name, track));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
                        self.loading = false;
                        if let Some(worker) = self.worker.take() {
                            let _ = worker.join();
                        }
                    }
                    break;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = false;
                    if let Some(worker) = self.worker.take() {
                        let _ = worker.join();
                    }
                    break;
                }
            }
        }
        ready
    }

    fn ensure_worker_started(&mut self) {
        if let Some(worker) = self.worker.as_ref() {
            if !worker.is_finished() {
                return;
            }
            if let Some(finished) = self.worker.take() {
                let _ = finished.join();
            }
        }
        let Some(result_tx) = self.result_tx.take() else {
            return;
        };
        let queue = Arc::clone(&self.queue);
        let latest_generation = Arc::clone(&self.latest_generation);

        let handle = std::thread::Builder::new()
            .name("lhr-music-loader".to_string())
            .spawn(move || {
                let (lock, cvar) = &*queue;
                loop {
                    let request = {
                        let Ok(mut state) = lock.lock() else {
                            return;
                        };
                        while state.pending.is_none() && !state.shutdown {
                            let Ok(next_state) = cvar.wait(state) else {
                                return;
                            };
                            state = next_state;
                        }
                        if state.shutdown {
                            return;
                        }
                        state.pending.take()
                    };

                    let Some(req) = request else {
                        continue;
                    };

                    if latest_generation.load(Ordering::Acquire) != req.generation {
                        continue;
                    }

                    let normalized = req.track_name.replace('\\', "/");
                    let bytes_result = req
                        .installation
                        .read_optional(&normalized)
                        .map_err(|error| format!("reading music track {}: {error:?}", req.track_name))
                        .and_then(|opt| {
                            opt.ok_or_else(|| {
                                format!("music track not found in installation: {}", req.track_name)
                            })
                        });

                    if latest_generation.load(Ordering::Acquire) != req.generation {
                        continue;
                    }

                    let outcome = bytes_result.and_then(|bytes| {
                        let req_generation = req.generation;
                        let latest = &latest_generation;
                        match decode_ogg_lewton_window_cancellable(
                            &bytes,
                            MAX_MUSIC_SECONDS,
                            0,
                            || latest.load(Ordering::Acquire) != req_generation,
                        ) {
                            Ok(pcm) => Ok(pcm),
                            Err(_) if latest.load(Ordering::Acquire) != req_generation => {
                                Err("OGG decode cancelled".to_string())
                            }
                            Err(lewton_err) => {
                                decode_audio_window(&bytes, "ogg", MAX_MUSIC_SECONDS, None).map_err(
                                    |ffmpeg_err| {
                                        format!(
                                            "OGG decode failed (lewton: {lewton_err}; ffmpeg fallback: {ffmpeg_err})"
                                        )
                                    },
                                )
                            }
                        }
                    });

                    if latest_generation.load(Ordering::Acquire) != req.generation {
                        continue;
                    }

                    if result_tx
                        .send(MusicLoadResult {
                            generation: req.generation,
                            track_name: req.track_name,
                            outcome,
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            })
            .ok();

        self.worker = handle;
    }
}

impl Drop for AsyncMusicTrackLoader {
    fn drop(&mut self) {
        self.latest_generation
            .store(self.generation.wrapping_add(1), Ordering::Release);
        {
            let (lock, cvar) = &*self.queue;
            if let Ok(mut state) = lock.lock() {
                state.shutdown = true;
                state.pending = None;
                cvar.notify_all();
            }
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_audio::PcmSource;

    #[test]
    fn music_track_routing_covers_menu_mise01_phases_freeride_and_default() {
        assert_eq!(
            music_track_for_mission("00menu", None),
            "sounds/music/01 - main theme.ogg"
        );
        assert_eq!(
            music_track_for_mission("INTRO", None),
            "sounds/music/01 - main theme.ogg"
        );
        assert_eq!(
            music_track_for_mission("fmv konec", None),
            "sounds/music/01 - main theme.ogg"
        );
        assert_eq!(
            music_track_for_mission("MISE01", Some(Mise01Phase::BoardTaxi)),
            "sounds/music/11 - night psycho.ogg"
        );
        assert_eq!(
            music_track_for_mission("mise01", Some(Mise01Phase::EscapeMorello)),
            "sounds/music/19 - carchase 1.ogg"
        );
        assert_eq!(
            music_track_for_mission("mise01", Some(Mise01Phase::ReachSalieriBar)),
            "sounds/music/19 - carchase 1.ogg"
        );
        assert_eq!(
            music_track_for_mission("mise01", Some(Mise01Phase::MissionComplete)),
            "sounds/music/14 - success.ogg"
        );
        assert_eq!(
            music_track_for_mission("freeride", None),
            "sounds/music/city_music_01.ogg"
        );
        assert_eq!(
            music_track_for_mission("freeitaly", None),
            "sounds/music/city_music_01.ogg"
        );
        assert_eq!(
            music_track_for_mission("freeridenoc", None),
            "sounds/music/city_music_05.ogg"
        );
        assert_eq!(
            music_track_for_mission("freekrajina", None),
            "sounds/music/05 - calm.ogg"
        );
        assert_eq!(
            music_track_for_mission("freekrajinanoc", None),
            "sounds/music/05 - calm.ogg"
        );
        assert_eq!(
            music_track_for_mission("mise02", None),
            "sounds/music/city_music_02.ogg"
        );
    }

    #[test]
    fn write_stereo_wav_i16_writes_valid_riff_header_and_sample_round_trip() {
        let samples = vec![
            0.0_f32,
            0.5,
            -0.5,
            1.0,
            -1.0,
            1.5, // 1.5 clamps to 1.0
            f32::NAN,
            -2.0, // NaN -> 0.0, -2.0 clamps to -1.0
        ];
        let tmp_path = std::env::temp_dir().join(format!(
            "lhr-mafia-music-wav-test-{}.wav",
            std::process::id()
        ));
        write_stereo_wav_i16(&tmp_path, &samples, MUSIC_SAMPLE_RATE).unwrap();
        let bytes = std::fs::read(&tmp_path).unwrap();
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1); // PCM
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2); // stereo
        assert_eq!(
            u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
            MUSIC_SAMPLE_RATE
        );
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16); // 16-bit
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]) as usize,
            samples.len() * 2
        );

        let decoded = PcmSource::from_wav("roundtrip.wav", &bytes).unwrap();
        assert_eq!(decoded.sample_rate, MUSIC_SAMPLE_RATE);
        assert_eq!(decoded.channels, 2);

        // Verify quantized i16 payloads directly.
        let i16_at = |idx: usize| -> i16 {
            let off = 44 + idx * 2;
            i16::from_le_bytes([bytes[off], bytes[off + 1]])
        };
        assert_eq!(i16_at(0), 0);
        assert_eq!(i16_at(1), 16_384);
        assert_eq!(i16_at(2), -16_384);
        assert_eq!(i16_at(3), 32_767);
        assert_eq!(i16_at(4), -32_767);
        assert_eq!(i16_at(5), 32_767);
        assert_eq!(i16_at(6), 0);
        assert_eq!(i16_at(7), -32_767);
    }

    #[test]
    fn decode_ogg_to_stereo_f32_rejects_empty_and_odd_wav_fails() {
        assert!(decode_ogg_to_stereo_f32(&[], 5.0).is_err());
        assert!(encode_stereo_wav_i16(&[0.1, 0.2, 0.3], MUSIC_SAMPLE_RATE).is_err());
        assert!(encode_stereo_wav_i16(&[0.1, 0.2], 0).is_err());
    }

    #[test]
    fn decode_audio_bytes_validates_format_and_empty_buffers() {
        assert_eq!(
            MISE01_VOICE_TRACKS,
            [
                "sounds/00010010.wav",
                "sounds/00010020.wav",
                "sounds/00010030.wav",
            ]
        );
        let err_mp3 = decode_audio_bytes_to_stereo_f32(&[1, 2, 3, 4], "mp3", 5.0).unwrap_err();
        assert!(err_mp3.contains("unsupported audio input format"));
        let err_empty_fmt = decode_audio_bytes_to_stereo_f32(&[1, 2, 3, 4], "", 5.0).unwrap_err();
        assert!(err_empty_fmt.contains("unsupported audio input format"));
        let err_empty_wav = decode_audio_bytes_to_stereo_f32(&[], "wav", 5.0).unwrap_err();
        assert!(err_empty_wav.contains("empty WAV"));
        let err_empty_ogg = decode_audio_bytes_to_stereo_f32(&[], "ogg", 5.0).unwrap_err();
        assert!(err_empty_ogg.contains("empty OGG"));
    }

    #[test]
    fn overlay_stereo_pcm_ducks_music_adds_voice_and_clamps_cleanly() {
        // 4 stereo frames of steady background music: (0.8, -0.8)
        let mut dst = vec![0.8, -0.8, 0.8, -0.8, 0.8, -0.8, 0.8, -0.8];
        // 2 stereo frames of voice overlaid at start_frame = 1
        let src = vec![0.2, -0.1, 0.9, -0.9];

        overlay_stereo_pcm(&mut dst, &src, 1, 1.0, 0.5);

        // Frame 0: untouched before start_frame
        assert!((dst[0] - 0.8).abs() < 1e-6);
        assert!((dst[1] - (-0.8)).abs() < 1e-6);
        // Frame 1: 0.8 * 0.5 + 0.2 * 1.0 = 0.6, -0.8 * 0.5 + (-0.1) * 1.0 = -0.5
        assert!((dst[2] - 0.6).abs() < 1e-6);
        assert!((dst[3] - (-0.5)).abs() < 1e-6);
        // Frame 2: 0.8 * 0.5 + 0.9 * 1.0 = 1.3 -> clamped to 1.0; -0.8 * 0.5 - 0.9 = -1.3 -> -1.0
        assert!((dst[4] - 1.0).abs() < 1e-6);
        assert!((dst[5] - (-1.0)).abs() < 1e-6);
        // Frame 3: untouched after active voice span
        assert!((dst[6] - 0.8).abs() < 1e-6);
        assert!((dst[7] - (-0.8)).abs() < 1e-6);

        // Gain > 2.0 and duck < 0.0 clamp safely; start_frame past end is a no-op.
        let mut dst2 = vec![0.5, -0.5];
        overlay_stereo_pcm(&mut dst2, &[0.4, -0.4], 0, 5.0, -0.5);
        // duck clamps to 0.0, gain clamps to 2.0 -> 0.4 * 2.0 = 0.8
        assert!((dst2[0] - 0.8).abs() < 1e-6);
        assert!((dst2[1] - (-0.8)).abs() < 1e-6);

        overlay_stereo_pcm(&mut dst2, &[1.0, 1.0], 5, 1.0, 0.0);
        assert!((dst2[0] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn music_track_routing_covers_all_20_chapters_briefings_and_modes() {
        assert_eq!(ALL_RETAIL_MUSIC_TRACKS.len(), 37);

        let expected_cases = [
            ("TUTORIAL", "sounds/music/05 - calm.ogg"),
            ("mise02a-taxi", "sounds/music/city_music_02.ogg"),
            ("mise02-ulicka", "sounds/music/mise02-ulicka.ogg"),
            ("MISE02-SALIERY", "sounds/music/08 - briefing - good.ogg"),
            ("mise03-morello", "sounds/music/11 - night psycho.ogg"),
            ("MISE04-MOTOREST", "sounds/music/09 - fighting theme 1.ogg"),
            (
                "mise05-saliery",
                "sounds/music/07 - briefing - conspiracy.ogg",
            ),
            ("mise06-autodrom", "sounds/music/19 - carchase 1.ogg"),
            ("MISE07-SARA", "sounds/music/17 - saras theme.ogg"),
            ("mise08-hotel", "sounds/music/12 - quiet before storm.ogg"),
            ("mise08-kostel", "sounds/music/04 - sorrow and church.ogg"),
            ("mise09-krajina", "sounds/music/11 - night psycho.ogg"),
            ("mise09-prejimka", "sounds/music/12_scene music.ogg"),
            ("mise10-letiste", "sounds/music/10 - fighting theme 2.ogg"),
            ("MISE11-VILA", "sounds/music/11 - night psycho.ogg"),
            ("mise12-garage", "sounds/music/09 - fighting theme 1.ogg"),
            ("mise13-restaurace", "sounds/music/15 - surprise 1.ogg"),
            ("mise14-parnik", "sounds/music/12 - quiet before storm.ogg"),
            ("MISE15-PRISTAV", "sounds/music/10 - fighting theme 2.ogg"),
            ("MISE16-LETISTE", "sounds/music/10 - fighting theme 2.ogg"),
            ("mise17-vezeni", "sounds/music/11 - night psycho.ogg"),
            ("mise18-banka", "sounds/music/10 - fighting theme 2.ogg"),
            ("mise19-banka", "sounds/music/10 - fighting theme 2.ogg"),
            ("MISE20-GALERY", "sounds/music/10 - fighting theme 2.ogg"),
            ("EXTREME", "sounds/music/lake of fire.ogg"),
            (
                "autosalon",
                "sounds/music/02 - main theme (short version).ogg",
            ),
            (
                "intermezzo1",
                "sounds/music/02 - main theme (short version).ogg",
            ),
            ("intermezzo2", "sounds/music/03 - fate.ogg"),
            ("intermezzo4", "sounds/music/04 - sorrow and church.ogg"),
            ("fmv konec", "sounds/music/01 - main theme.ogg"),
            ("freeride", "sounds/music/city_music_01.ogg"),
            ("freeridenoc", "sounds/music/city_music_05.ogg"),
        ];

        for (mission, expected) in expected_cases {
            let track = music_track_for_mission(mission, None);
            assert_eq!(track, expected, "unexpected music track for {mission}");
            assert!(
                ALL_RETAIL_MUSIC_TRACKS.contains(&track),
                "track {track} for {mission} is not in ALL_RETAIL_MUSIC_TRACKS"
            );
        }

        // Every single campaign chapter descriptor must route to a verified retail AB.dta track.
        for desc in crate::campaign_missions::CAMPAIGN_CHAPTERS {
            let track = music_track_for_mission(desc.scene_id, None);
            assert!(
                ALL_RETAIL_MUSIC_TRACKS.contains(&track),
                "campaign scene {} routed to unverified track {track}",
                desc.scene_id
            );
        }
    }

    #[test]
    fn chapter_voice_tracks_discovery_is_deterministic_and_handles_empty_installations() {
        let base =
            std::env::temp_dir().join(format!("lhr-mafia-music-voice-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let empty_root = base.join("empty");
        let full_root = base.join("full");
        let extreme25_root = base.join("extreme25");
        std::fs::create_dir_all(&empty_root).unwrap();
        std::fs::create_dir_all(full_root.join("Sounds")).unwrap();
        std::fs::create_dir_all(extreme25_root.join("Sounds")).unwrap();

        let write_dummy = |root: &Path, name: &str| {
            std::fs::write(root.join("Sounds").join(name), b"RIFF").unwrap();
        };

        // MISE01: 3 iconic tracks + 4 extra 0001xxxx tracks (must keep iconic 3 first, cap at 6).
        for f in [
            "00010005.wav",
            "00010010.wav",
            "00010020.wav",
            "00010030.wav",
            "00010040.wav",
            "00010050.wav",
            "00010060.wav",
        ] {
            write_dummy(&full_root, f);
        }
        // TUTORIAL: both 0000xxxx and 0101xxxx.
        write_dummy(&full_root, "00000010.wav");
        write_dummy(&full_root, "01010010.wav");
        write_dummy(&full_root, "01010020.wav");
        // Chapter 2: 0201xxxx (2) + 0299xxxx (2) -> sorted 0201 first, then 0299.
        write_dummy(&full_root, "02010020.wav");
        write_dummy(&full_root, "02010010.wav");
        write_dummy(&full_root, "02990021.wav");
        write_dummy(&full_root, "02990011.wav");
        // Chapter 20: 8 tracks -> capped at 6 sorted.
        for i in 1..=8 {
            write_dummy(&full_root, &format!("200100{i}0.wav"));
        }
        // EXTREME: 21xxxxxx on full_root, 25xxxxxx on extreme25_root.
        write_dummy(&full_root, "21990002.wav");
        write_dummy(&full_root, "21990001.wav");
        write_dummy(&extreme25_root, "25940016.wav");
        write_dummy(&extreme25_root, "25940017.wav");
        // Non-voice SFX that must be ignored.
        write_dummy(&full_root, "fordt_0.wav");

        let empty_inst = lhr_assets::Installation::open(&empty_root).unwrap();
        assert!(chapter_voice_tracks_for_mission("MISE01", &empty_inst).is_empty());
        assert!(chapter_voice_tracks_for_mission("mise06-autodrom", &empty_inst).is_empty());
        assert!(chapter_voice_tracks_for_mission("TUTORIAL", &empty_inst).is_empty());
        assert!(chapter_voice_tracks_for_mission("EXTREME", &empty_inst).is_empty());

        let full_inst = lhr_assets::Installation::open(&full_root).unwrap();
        assert_eq!(
            chapter_voice_tracks_for_mission("MISE01", &full_inst),
            vec![
                "sounds/00010010.wav",
                "sounds/00010020.wav",
                "sounds/00010030.wav",
                "sounds/00010005.wav",
                "sounds/00010040.wav",
                "sounds/00010050.wav",
            ]
        );
        assert_eq!(
            chapter_voice_tracks_for_mission("TUTORIAL", &full_inst),
            vec![
                "sounds/00000010.wav",
                "sounds/01010010.wav",
                "sounds/01010020.wav",
            ]
        );
        assert_eq!(
            chapter_voice_tracks_for_mission("mise02a-taxi", &full_inst),
            vec![
                "sounds/02010010.wav",
                "sounds/02010020.wav",
                "sounds/02990011.wav",
                "sounds/02990021.wav",
            ]
        );
        let ch20 = chapter_voice_tracks_for_mission("MISE20-GALERY", &full_inst);
        assert_eq!(ch20.len(), MAX_CHAPTER_VOICE_TRACKS);
        assert_eq!(ch20[0], "sounds/20010010.wav");
        assert_eq!(ch20[5], "sounds/20010060.wav");

        assert_eq!(
            chapter_voice_tracks_for_mission("EXTREME", &full_inst),
            vec!["sounds/21990001.wav", "sounds/21990002.wav"]
        );

        let extreme25_inst = lhr_assets::Installation::open(&extreme25_root).unwrap();
        assert_eq!(
            chapter_voice_tracks_for_mission("EXTREME", &extreme25_inst),
            vec!["sounds/25940016.wav", "sounds/25940017.wav"]
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn city_radio_track_catalog_and_cycling_wrap_around_and_unknown_start() {
        assert_eq!(CITY_RADIO_TRACKS.len(), 14);
        for (path, title) in CITY_RADIO_TRACKS {
            assert!(
                ALL_RETAIL_MUSIC_TRACKS.contains(&path),
                "radio track {path} missing from ALL_RETAIL_MUSIC_TRACKS"
            );
            assert!(!title.is_empty());
        }

        // Unknown / None start.
        assert_eq!(cycle_city_radio_track(None, 0), CITY_RADIO_TRACKS[0]);
        assert_eq!(cycle_city_radio_track(None, 1), CITY_RADIO_TRACKS[0]);
        assert_eq!(cycle_city_radio_track(None, -1), CITY_RADIO_TRACKS[13]);
        assert_eq!(
            cycle_city_radio_track(Some("sounds/music/01 - main theme.ogg"), 1),
            CITY_RADIO_TRACKS[0]
        );
        assert_eq!(
            cycle_city_radio_track(Some("sounds/music/01 - main theme.ogg"), -1),
            CITY_RADIO_TRACKS[13]
        );

        // Forward wrap-around across all 14 tracks (13 -> 0).
        let mut cur = CITY_RADIO_TRACKS[0].0;
        for step in 1..=14 {
            let (next_path, next_title) = cycle_city_radio_track(Some(cur), 1);
            assert_eq!(
                (next_path, next_title),
                CITY_RADIO_TRACKS[step % CITY_RADIO_TRACKS.len()]
            );
            cur = next_path;
        }
        assert_eq!(cur, CITY_RADIO_TRACKS[0].0);

        // Backward wrap-around (0 -> 13 -> 12).
        let (prev, _) = cycle_city_radio_track(Some(CITY_RADIO_TRACKS[0].0), -1);
        assert_eq!(prev, "sounds/music/city_music_15.ogg");
        let (prev2, _) = cycle_city_radio_track(Some(prev), -1);
        assert_eq!(prev2, "sounds/music/city_music_13.ogg");

        // Case-insensitive & backslash path normalization.
        let (norm_next, _) = cycle_city_radio_track(Some("SOUNDS\\MUSIC\\CITY_MUSIC_15.OGG"), 1);
        assert_eq!(norm_next, "sounds/music/city_music_01.ogg");

        // Extreme delta values never panic or overflow.
        let _ = cycle_city_radio_track(Some(CITY_RADIO_TRACKS[0].0), isize::MIN);
        let _ = cycle_city_radio_track(None, isize::MAX);
    }

    #[test]
    fn max_music_seconds_allows_full_length_five_minute_tracks() {
        const _: () = assert!(MAX_MUSIC_SECONDS >= 300.0);
        assert_eq!(clamp_music_seconds(300.0), 300.0);
        assert_eq!(clamp_music_seconds(600.0), MAX_MUSIC_SECONDS);
        assert_eq!(clamp_music_seconds(f32::NAN), MAX_MUSIC_SECONDS);
        assert_eq!(clamp_music_seconds(0.01), MIN_MUSIC_SECONDS);
    }

    // Minimal valid 22,050 Hz mono 440 Hz sine wave Ogg Vorbis stream (~50 ms, 3,614 bytes).
    const TEST_VORBIS_22050_MONO_B64: &str = concat!(
        "T2dnUwACAAAAAAAAAACH5OD1AAAAANCpifkBHgF2b3JiaXMAAAAAASJWAAAAAAAAHp0AAAAAAACpAU9nZ1MA",
        "AAAAAAAAAAAAh+Tg9QEAAABsWl5HDj7////////////////FA3ZvcmJpcwwAAABMYXZmNjMuMS4xMDIBAAAA",
        "HgAAAGVuY29kZXI9TGF2YzYzLjEuMTAyIGxpYnZvcmJpcwEFdm9yYmlzIkJDVgEAQAAAGEIQKgWtY446yBUh",
        "jBmioELKKccdQtAhoyRDiDrGNccYY0e5ZIpCyYHQkFUAAEAAAKQcV1BySS3nnHOjGFfMcegg55xz5SBnzHEJ",
        "Jeecc44555JyjjHnnHOjGFcOcikt55xzgRRHinGnGOecc6QcR4pxqBjnnHNtMbeScs4555xz5iCHUnKuNeec",
        "c6QYZw5yCyXnnHPGIGfMcesg55xzjDW31HLOOeecc84555xzzjnnnHOMMeecc84555xzbjHnFnOuOeecc845",
        "5xxzzjnnnHMgNGQVAJAAAKChKIriKA4QGrIKAMgAABBAcRRHkRRLsRzL0SQNCA1ZBQAAAQAIAACgSIakSIql",
        "WI5maZ4meqIomqIqq7JpyrIsy7Lrui4QGrIKAEgAAFBRFMVwFAcIDVkFAGQAAAhgKIqjOI7kWJKlWZ4HhIas",
        "AgCAAAAEAABQDEexFE3xJM/yPM/zPM/zPM/zPM/zPM/zPM/zPA0IDVkFACAAAACCKGQYA0JDVgEAQAAACCEa",
        "GUOdUhJcChZCHBFDHULOQ6mlg+AphSVj0lOsQQghfO89995774HQkFUAABAAAGEUOIiBxyQIIYRiFCdEcaYg",
        "CCGE5SRYynnoJAjdgxBCuJx7y7n33nsgNGQVAAAIAMAghBBCCCGEEEIIKaSUUkgppphiiinHHHPMMccggwwy",
        "6KCTTjrJpJJOOsoko45Saym1FFNMseUWY6211pxzr0EpY4wxxhhjjDHGGGOMMcYYIwgNWQUAgAAAEAYZZJBB",
        "CCGEFFJIKaaYcswxxxwDQkNWAQCAAAACAAAAHEVSJEdyJEeSJMmSLEmTPMuzPMuzPE3URE0VVdVVbdf2bV/2",
        "bd/VZd/2ZdvVZV2WZd21bV3WXV3XdV3XdV3XdV3XdV3XdV3XgdCQVQCABACAjuQ4juQ4juRIjqRIChAasgoA",
        "kAEAEACAoziK40iO5FiOJVmSJmmWZ3mWp3maqIkeEBqyCgAABAAQAAAAAACAoiiKoziOJFmWpmmep3qiKJqq",
        "qoqmqaqqapqmaZqmaZqmaZqmaZqmaZqmaZqmaZqmaZqmaZqmaZqmaQKhIasAAAkAAB3HcRxHcRzHcSRHkiQg",
        "NGQVACADACAAAENRHEVyLMeSNEuzPMvTRM/0XFE2dVNXbSA0ZBUAAAgAIAAAAAAAAMdzPMdzPMmTPMtzPMeT",
        "PEnTNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE3TNE0DQkNWAgBkAAAQk5BKTrFXRinG",
        "JLReKqQUk9R7qJhiTDrtqUIGKQe5h0ohpaDT3jKlkFIMe6eYQsgY6qGDkDGFsNfac8+99x4IDVkRAEQBAADG",
        "IMYQY8gxJiWDEjHHJGRSIueclE5KJqWkVlrMpISYSouRc05KJyWTUloLqWWSSmslpgIAAAIcAAACLIRCQ1YE",
        "AFEAAIgxSCmkFFJKMaeYQ0opx5RjSCnlnHJOOceYdBAq5xh0DkqklHKOOaeccxIyB5VzDkImnQAAgAAHAIAAC",
        "6HQkBUBQJwAAICQc4oxCBFjEEIJKYVQUqqck9JBSamDklJJqcWSUoyVc1I6CSl1ElIqKcVYUootpFRjaS3X0",
        "lKNLcacW4y9hpRiLanVWlqrucVYc4s198g5Sp2U1jopraXWak2t1dpJaS2k1mJpLcbWYs0pxpwzKa2FlmIrq",
        "cXYYss1tZhzaS3XFGPPKcaea6y5x5yDMK3VnFrLOcWYe8yx55hzD5JzlDoprXVSWkut1ZpaqzWT0lpprcaQW",
        "ostxpxbizFnUlosqcVYWooxxZhziy3X0FquKcacU4s5x1qDkrH2XlqrOcWYe4qt55hzMDbHnjtKuZbWei6t9",
        "V5zLkLW3ItoLefUag8qxp5zzsHY3IMQreWcauw9xdh77jkY23PwrdbgW81FyJyD0Ln4pnswRtXag8y1CJlzE",
        "DroInTwyXiUai6t5Vxa6z3WGnzNOQjRWu4pxt5Ti73XnpuwvQchWss9xdiDijH4mnMwOudiVK3Bx5yDkLUWo",
        "XsvSucglKq1B5lrUDLXInTwxeigiy8AAGDAAQAgwIQyUGjIigAgTgCAQcg5pRiESikIoYSUQigpVYxJyJiDk",
        "jEnpZRSWggltYoxCJljUjLHpIQSWioltBJKaamU0loopbWWWowptRZDKamFUlorpbSWWqoxtVZjxJiUzDkpm",
        "WNSSimtlVJaqxyTkjEoqYOQSikpxVJSi5VzUjLoqHQQSiqpxFRSaa2k0lIppcWSUmwpxVRbi7WGUlosqcRWU",
        "moxtVRbizHXiDEpGXNSMueklFJSK6W0ljknpYOOSuagpJJSa6WkFDPmpHQOSsogo1JSii2lElMopbWSUmylp",
        "NZajLWm1FotJbVWUmqxlBJbizHXFktNnZTWSioxhlJaazHmmlqLMZQSWykpxpJKbK3FmltsOYZSWiypxFZKa",
        "rHVlmNrsebUUo0ptZpbbLnGlFOPtfacWqs1tVRja7HmWFtvtdacOymthVJaKyXFmFqLscVYcygltpJSbKWkG",
        "FtsubYWYw+htFhKarGkEmNrMeYYW46ptVpbbLmm1GKttfYcW249pRZri7Hm0lKNNdfeY005FQAAMOAAABBgQ",
        "hkoNGQlABAFAAAYwxhjEBqlnHNOSoOUc85JyZyDEEJKmXMQQkgpc05CSi1lzkFIqbVQSkqtxRZKSam1FgsAA",
        "ChwAAAIsEFTYnGAQkNWAgBRAACIMUoxBqExRinnIDTGKMUYhEopxpyTUCnFmHNQMsecg1BK5pxzEEoJIZRSS",
        "kohhFJKSakAAIACBwCAABs0JRYHKDRkRQAQBQAAGGOcM84hCp2lzlIkqaPWUWsopRpLjJ3GVnvrudMae225N",
        "5RKjanWjmvLudXeaU09txwLAAA7cAAAO7AQCg1ZCQDkAQAQxijFmHPOGYUYc8455wxSjDnnnHOKMeecgxBCx",
        "ZhzzkEIIXPOOQihhJI55xyEEEronINQSimldM5BCKGUUjrnIIRSSimdcxBKKaWUAgCAChwAAAJsFNmcYCSo0",
        "JCVAEAeAABgDELOSWmtYcw5CC3V2DDGHJSUYoucg5BSi7lGzEFIKcagOygptRhs8J2ElFqLOQeTUos1596DS",
        "Km1moPOPdVWc8+995xirDXn3nMvAAB3wQEA7MBGkc0JRoIKDVkJAOQBABAIKcWYc84ZpRhzzDnnjFKMMeacc",
        "4oxxpxzzkHFGGPOOQchY8w55yCEkDHmnHMQQuiccw5CCCF0zjkHIYQQOueggxBCCJ1zEEIIIYQCAIAKHAAAA",
        "mwU2ZxgJKjQkJUAQDgAAAAhhBBCCCGEEEIIIYQQQgghhBBCCCGEEEIIIYQQQgghhBBCCCGEEEIIIYQQQgghh",
        "BBCCCGEEEIIIYQQQgghhBBCCCGEEEIIIYQQQgghhBBCCCGEEEIIIYQQQgghhBBCCCGEEEIIIYQQQgghhBBCC",
        "CGEEEIIIYQQQuicc84555xzzjnnnHPOOeecc845JwDIt8IBwP/BxhlWks4KR4MLDVkJAIQDAAAKQSilYhBKK",
        "SWSTjopnZNQSimRg1JK6aSUUkoJpZRSSgillFJKCB2UUkIppZRSSimllFJKKaWUUjoppZRSSimllMo5KaWTU",
        "koppUTOSSkhlFJKKaWEUkoppZRSSimllFJKKaWUUkoppYQQQgghhBBCCCGEEEIIIYQQQgghhBBCCCGEEEIII",
        "YQQQgghhAIAuBscACASbJxhJemscDS40JCVAEBIAACgFHOOSggplJBSqJiijkIpKaRSSgoRY85J6hyFUFIoq",
        "YPKOQilpJRCKiF1zkEHJYWQUgkhlY466CiUUFIqJZTSOSilhBRKSimVkEJIqXSUUigllZRCKiGVUkpIJZUQS",
        "gqdpFRKCqmkVFIInXSQQiclpJJKCqmTlFIqJaWUSkoldFJCKimlEEJKqZQQSkgppU5SSamkFEIoIYWUUkolp",
        "ZJKSiGVVEIJpaSUUiihpFRSSimlklIpAADgwAEAIMAIOsmosggbTbjwABQashIAIAMAQJR01mmnSSIIMUWZJ",
        "w0pxiC1pCzDEFOSifEUY4w5KEZDDjHklBgXSgihg2I8JpVDylBRubfUOQXFFmN877EXAQAACAIABIQEABggK",
        "JgBAAYHCCMHAh0BBA5tAICBCJkJDAqhwUEmADxAREgFAIkJitKFLgghgnQRZPHAhRM3nrjhhA5tEAAAAAAAE",
        "ADwAQCQUAAREdHMVVhcYGRobHB0eHyAhAQAAAAAAAgAfAAAJCJAREQ0cxUWFxgZGhscHR4fICEBAAAAAAAAA",
        "ABAQEAAAAAAACAAAABAQE9nZ1MABE8EAAAAAAAAh+Tg9QIAAABxM2aLBCkbHEU8p60SdMHRXwYAggEg1IWjF",
        "b2lpaXlPYDOcDi0bdu2bdu2bdvYbGOoA/qJajshAFDCrgIAAAAAANQUEQBZuPuOJusUAt55KjeCBnihwi4B/",
        "PtjAAAAAOYIop8Tu//KHQA+2dmcVbUAEpDoAewv37MPtu0oAABzXfe5vcQ0ruvKtw/j/Hwp4/z0YZxvH8axf",
        "JjxesFMXi+YpdYLzVJ40aYU7gDQLAI="
    );

    fn decode_test_base64(input: &str) -> Vec<u8> {
        let val = |b: u8| -> Option<u8> {
            match b {
                b'A'..=b'Z' => Some(b - b'A'),
                b'a'..=b'z' => Some(b - b'a' + 26),
                b'0'..=b'9' => Some(b - b'0' + 52),
                b'+' => Some(62),
                b'/' => Some(63),
                _ => None,
            }
        };
        let mut out = Vec::with_capacity(input.len() * 3 / 4);
        let bytes = input.as_bytes();
        let mut i = 0;
        while i + 3 < bytes.len() {
            let a = val(bytes[i]).unwrap();
            let b = val(bytes[i + 1]).unwrap();
            out.push((a << 2) | (b >> 4));
            if bytes[i + 2] != b'=' {
                let c = val(bytes[i + 2]).unwrap();
                out.push((b << 4) | (c >> 2));
                if bytes[i + 3] != b'=' {
                    let d = val(bytes[i + 3]).unwrap();
                    out.push((c << 6) | d);
                }
            }
            i += 4;
        }
        out
    }

    #[test]
    fn lewton_decodes_valid_ogg_and_rejects_invalid_or_truncated() {
        let valid_ogg = decode_test_base64(TEST_VORBIS_22050_MONO_B64);
        assert_eq!(&valid_ogg[..4], b"OggS");

        // Pure-Rust lewton decode (zero ffmpeg dependency) + 22050 -> 44100 Hz resampling + mono->stereo.
        let pcm =
            decode_ogg_bytes_pure_rust(&valid_ogg, 5.0).expect("valid OGG decodes via lewton");
        assert!(pcm.len().is_multiple_of(2));
        let frames = pcm.len() / 2;
        // ~50 ms at 44,100 Hz = ~2,205 stereo frames.
        assert!(
            (1_500..=3_000).contains(&frames),
            "unexpected resampled frame count: {frames}"
        );
        let mut peak = 0.0_f32;
        for &frame in pcm.as_chunks::<2>().0 {
            assert!(frame[0].is_finite() && (-1.0..=1.0).contains(&frame[0]));
            assert!(frame[1].is_finite() && (-1.0..=1.0).contains(&frame[1]));
            // Mono input duplicated identically to L/R.
            assert!((frame[0] - frame[1]).abs() < 1e-6);
            peak = peak.max(frame[0].abs());
        }
        assert!(peak > 0.1, "expected audible sine wave, peak={peak}");

        // Top-level OGG API uses pure-Rust lewton directly and produces identical output.
        let pcm_top = decode_ogg_bytes_to_stereo_pcm(&valid_ogg, 5.0).unwrap();
        assert_eq!(pcm_top, pcm);

        // Rejects empty, garbage, and truncated OGG buffers cleanly.
        assert!(decode_ogg_bytes_pure_rust(&[], 5.0).is_err());
        assert!(decode_ogg_bytes_pure_rust(b"not an ogg vorbis stream", 5.0).is_err());
        assert!(decode_ogg_bytes_pure_rust(&valid_ogg[..16], 5.0).is_err());
        assert!(decode_ogg_bytes_pure_rust(&valid_ogg[..200], 5.0).is_err());
    }

    #[test]
    fn append_interleaved_i16_handles_mono_stereo_and_multichannel() {
        let mut mono = Vec::new();
        append_interleaved_i16_as_stereo_f32(&mut mono, &[i16::MIN, 16_384, i16::MAX], 1, 10);
        assert_eq!(mono.len(), 6);
        assert!((mono[0] - (-1.0)).abs() < 1e-6);
        assert!((mono[1] - (-1.0)).abs() < 1e-6);
        assert!((mono[2] - 0.5).abs() < 1e-6);
        assert!((mono[3] - 0.5).abs() < 1e-6);
        assert!(mono[4] > 0.999 && mono[4] <= 1.0);
        assert_eq!(mono[4], mono[5]);

        let mut stereo = Vec::new();
        append_interleaved_i16_as_stereo_f32(&mut stereo, &[16_384, -16_384, 8_192, -8_192], 2, 1);
        // Capped to 1 frame = 2 stereo samples.
        assert_eq!(stereo.len(), 2);
        assert!((stereo[0] - 0.5).abs() < 1e-6);
        assert!((stereo[1] - (-0.5)).abs() < 1e-6);

        // 4-channel input takes the first 2 channels cleanly.
        let mut quad = Vec::new();
        append_interleaved_i16_as_stereo_f32(
            &mut quad,
            &[16_384, -16_384, 32_767, -32_768, 8_192, 0, 100, 200],
            4,
            10,
        );
        assert_eq!(quad.len(), 4);
        assert!((quad[0] - 0.5).abs() < 1e-6);
        assert!((quad[1] - (-0.5)).abs() < 1e-6);
        assert!((quad[2] - 0.25).abs() < 1e-6);
        assert!((quad[3] - 0.0).abs() < 1e-6);
    }

    #[test]
    fn resample_stereo_pcm_handles_22050_44100_48000_and_caps_cleanly() {
        // 44,100 Hz -> 44,100 Hz pass-through (with finite & clamp sanitization).
        let src_44k = vec![0.25, -0.25, 1.5, f32::NAN, -0.5, 0.5];
        let out_44k = resample_stereo_pcm(&src_44k, 44_100, 44_100, 2);
        assert_eq!(out_44k, vec![0.25, -0.25, 1.0, 0.0]);

        // 22,050 Hz -> 44,100 Hz (exact 2x upsample + midpoint linear interpolation).
        let src_22k = vec![0.0, 1.0, 1.0, 0.0];
        let out_22k = resample_stereo_pcm(&src_22k, 22_050, 44_100, 100);
        assert_eq!(out_22k.len(), 8); // 4 stereo frames
        assert!((out_22k[0] - 0.0).abs() < 1e-6);
        assert!((out_22k[1] - 1.0).abs() < 1e-6);
        assert!((out_22k[2] - 0.5).abs() < 1e-6);
        assert!((out_22k[3] - 0.5).abs() < 1e-6);
        assert!((out_22k[4] - 1.0).abs() < 1e-6);
        assert!((out_22k[5] - 0.0).abs() < 1e-6);

        // 48,000 Hz -> 44,100 Hz (1.0 s -> 1.0 s = 44,100 frames, smooth sine preserved).
        let mut src_48k = Vec::with_capacity(48_000 * 2);
        for i in 0..48_000 {
            let t = i as f32 / 48_000.0;
            let v = (t * std::f32::consts::TAU * 440.0).sin() * 0.75;
            src_48k.push(v);
            src_48k.push(-v);
        }
        let out_48k = resample_stereo_pcm(&src_48k, 48_000, 44_100, 100_000);
        assert_eq!(out_48k.len(), 44_100 * 2);
        // Verify sample at t = 0.25 s matches sine(440 Hz * 0.25 s) closely.
        let quarter = 44_100 / 4;
        let expected = ((quarter as f32 / 44_100.0) * std::f32::consts::TAU * 440.0).sin() * 0.75;
        assert!((out_48k[quarter * 2] - expected).abs() < 0.02);
        assert!((out_48k[quarter * 2 + 1] + expected).abs() < 0.02);

        // Max output frame cap enforced cleanly.
        let capped = resample_stereo_pcm(&src_48k, 48_000, 44_100, 128);
        assert_eq!(capped.len(), 256);

        // Degenerate inputs return empty.
        assert!(resample_stereo_pcm(&[], 44_100, 44_100, 10).is_empty());
        assert!(resample_stereo_pcm(&src_22k, 0, 44_100, 10).is_empty());
        assert!(resample_stereo_pcm(&src_22k, 22_050, 0, 10).is_empty());
        assert!(resample_stereo_pcm(&src_22k, 22_050, 44_100, 0).is_empty());
    }

    #[test]
    fn async_music_track_loader_supersedes_generations_and_polls_non_blocking() {
        let mut loader = AsyncMusicTrackLoader::new();
        assert!(!loader.is_loading());
        assert_eq!(loader.current_generation(), 0);
        assert!(loader.poll_ready().is_none());

        let base = std::env::temp_dir().join(format!(
            "lhr-async-music-loader-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let music_dir = base.join("Sounds").join("Music");
        std::fs::create_dir_all(&music_dir).unwrap();

        let valid_ogg = decode_test_base64(TEST_VORBIS_22050_MONO_B64);
        std::fs::write(music_dir.join("track_a.ogg"), &valid_ogg).unwrap();
        std::fs::write(music_dir.join("track_b.ogg"), &valid_ogg).unwrap();

        let installation = Arc::new(lhr_assets::Installation::open(&base).unwrap());

        // Rapid N/B presses: track_a is superseded immediately by track_b.
        loader.request_track(
            Arc::clone(&installation),
            "sounds/music/track_a.ogg".to_string(),
        );
        assert_eq!(loader.current_generation(), 1);
        assert!(loader.is_loading());

        loader.request_track(
            Arc::clone(&installation),
            "sounds/music/track_b.ogg".to_string(),
        );
        assert_eq!(loader.current_generation(), 2);
        assert!(loader.is_loading());

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let ready = loop {
            if let Some(item) = loader.poll_ready() {
                break item;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for async music track_b"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!(ready.0, "sounds/music/track_b.ogg");
        let pcm: LoadedMusicTrack = ready.1;
        assert!(pcm.len() >= 2 && pcm.len().is_multiple_of(2));
        assert!(!loader.is_loading());
        assert!(loader.poll_ready().is_none());

        // Even if track_a finishes into the channel before track_b is requested,
        // poll_ready must discard stale generation results and only return track_b.
        loader.request_track(
            Arc::clone(&installation),
            "sounds/music/track_a.ogg".to_string(),
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
        loader.request_track(
            Arc::clone(&installation),
            "sounds/music/track_b.ogg".to_string(),
        );
        assert_eq!(loader.current_generation(), 4);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let second = loop {
            if let Some(item) = loader.poll_ready() {
                break item;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for superseding track_b"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!(second.0, "sounds/music/track_b.ogg");
        assert!(!loader.is_loading());

        // Missing track clears is_loading cleanly without blocking.
        loader.request_track(
            Arc::clone(&installation),
            "sounds/music/does_not_exist.ogg".to_string(),
        );
        assert!(loader.is_loading());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while loader.is_loading() {
            assert!(loader.poll_ready().is_none());
            assert!(
                std::time::Instant::now() < deadline,
                "missing track left loader stuck in loading state"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        drop(loader);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn retail_ab_dta_ogg_decodes_in_pure_rust_when_installed() {
        let retail_root = Path::new(r"F:\LH-Fresh-Start\game-data\hra");
        if !retail_root.is_dir() {
            return;
        }
        let installation = lhr_assets::Installation::open(retail_root)
            .expect("open retail installation at F:\\LH-Fresh-Start\\game-data\\hra");
        let track = "sounds/music/01 - main theme.ogg";
        let ogg_bytes = installation
            .read_optional(track)
            .expect("read retail OGG track")
            .expect("01 - main theme.ogg present in retail AB.dta");
        let pcm = decode_ogg_bytes_pure_rust(&ogg_bytes, 5.0)
            .expect("pure-Rust lewton decode of retail AB.dta OGG succeeded without ffmpeg");
        assert!(pcm.len().is_multiple_of(2));
        assert!(
            pcm.len() >= MUSIC_SAMPLE_RATE as usize * 2 * 4,
            "expected >=4s of decoded stereo PCM, got {} samples",
            pcm.len()
        );
        let peak = pcm.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()));
        assert!(peak > 0.05, "expected audible retail music, peak={peak}");
    }

    #[test]
    fn incremental_ogg_window_seek_matches_full_decode_slice() {
        let valid_ogg = decode_test_base64(TEST_VORBIS_22050_MONO_B64);
        let full = decode_ogg_lewton_window_cancellable(&valid_ogg, 2.0, 0, || false)
            .expect("full decode");
        let full_frames = full.len() / 2;
        assert!(
            full_frames > 256,
            "expected >256 output frames, got {full_frames}"
        );

        let first_frame = (full_frames / 3) as u64;
        let window_seconds = 0.01_f32;
        let windowed =
            decode_ogg_lewton_window_cancellable(&valid_ogg, window_seconds, first_frame, || false)
                .expect("windowed decode");
        assert!(!windowed.is_empty());
        let start = (first_frame as usize) * 2;
        let end = (start + windowed.len()).min(full.len());
        assert_eq!(windowed.len(), end - start);
        for (idx, (&got, &expected)) in windowed.iter().zip(&full[start..end]).enumerate() {
            assert!(
                (got - expected).abs() <= 1e-6,
                "sample {idx} mismatch at first_frame={first_frame}: got {got}, expected {expected}"
            );
        }

        // Seeking past EOF returns empty cleanly without error.
        let past_eof = decode_ogg_lewton_window_cancellable(
            &valid_ogg,
            0.5,
            (full_frames as u64) + 10_000,
            || false,
        )
        .expect("past EOF");
        assert!(past_eof.is_empty());
    }

    #[test]
    fn async_music_track_loader_resets_loading_and_worker_when_worker_exits() {
        let mut loader = AsyncMusicTrackLoader::new();
        loader.loading = true;
        let tx = loader.result_tx.take().expect("initial sender");
        loader.worker = Some(std::thread::spawn(move || {
            drop(tx);
        }));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while loader.is_loading() || loader.worker.is_some() {
            assert!(loader.poll_ready().is_none());
            assert!(
                std::time::Instant::now() < deadline,
                "exited worker left loader stuck in loading state"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!loader.is_loading());
        assert!(loader.worker.is_none());
    }

    fn build_synthetic_wav(
        format_tag: u16,
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        data: &[u8],
    ) -> Vec<u8> {
        let block_align = channels * (bits_per_sample / 8).max(1);
        let byte_rate = sample_rate * u32::from(block_align);
        let data_len = data.len() as u32;
        let pad = data.len() & 1;
        let riff_size = 4 + (8 + 16) + (8 + data_len + pad as u32);
        let mut wav = Vec::with_capacity(8 + riff_size as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_size.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&format_tag.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&bits_per_sample.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.extend_from_slice(data);
        if pad == 1 {
            wav.push(0);
        }
        wav
    }

    #[test]
    fn pure_rust_wav_decodes_16bit_stereo_and_8bit_mono_without_ffmpeg() {
        // 1. 16-bit stereo PCM WAV @ 44,100 Hz (4 stereo frames).
        let stereo_samples = [0.0_f32, 0.5, -0.5, 0.25, 0.75, -0.75, -0.25, 0.5];
        let stereo16_wav = encode_stereo_wav_i16(&stereo_samples, MUSIC_SAMPLE_RATE).unwrap();

        let pure_stereo = decode_wav_bytes_pure_rust(&stereo16_wav, 5.0).unwrap();
        let top_stereo = decode_audio_bytes_to_stereo_f32(&stereo16_wav, "wav", 5.0).unwrap();
        assert_eq!(top_stereo, pure_stereo);
        assert_eq!(pure_stereo.len(), stereo_samples.len());
        for (idx, (&got, &expected)) in pure_stereo.iter().zip(&stereo_samples).enumerate() {
            assert!(
                (got - expected).abs() < 1e-3,
                "stereo16 sample {idx}: got {got}, expected {expected}"
            );
        }

        // 2. 8-bit mono PCM WAV @ 22,050 Hz (4 mono frames -> 8 stereo frames @ 44,100 Hz).
        // 128 => 0.0, 192 => +0.5, 64 => -0.5, 192 => +0.5.
        let mono8_data = [128_u8, 192, 64, 192];
        let mono8_wav = build_synthetic_wav(1, 1, 22_050, 8, &mono8_data);

        let pure_mono = decode_wav_bytes_pure_rust(&mono8_wav, 5.0).unwrap();
        let top_mono = decode_audio_bytes_to_stereo_f32(&mono8_wav, "wav", 5.0).unwrap();
        assert_eq!(top_mono, pure_mono);
        // 4 frames @ 22,050 Hz -> 8 stereo frames @ 44,100 Hz = 16 f32 samples via linear resample.
        assert_eq!(pure_mono.len(), 16);
        // Frame 0 (src 0.0): 0.0; Frame 1 (src 0.5): midpoint(0.0, 0.5) = 0.25;
        // Frame 2 (src 1.0): 0.5; Frame 3 (src 1.5): midpoint(0.5, -0.5) = 0.0.
        assert!((pure_mono[0] - 0.0).abs() < 1e-6);
        assert!((pure_mono[1] - 0.0).abs() < 1e-6);
        assert!((pure_mono[2] - 0.25).abs() < 1e-6);
        assert!((pure_mono[3] - 0.25).abs() < 1e-6);
        assert!((pure_mono[4] - 0.5).abs() < 1e-6);
        assert!((pure_mono[5] - 0.5).abs() < 1e-6);
        assert!((pure_mono[6] - 0.0).abs() < 1e-6);
        assert!((pure_mono[7] - 0.0).abs() < 1e-6);
        for &pair in pure_mono.as_chunks::<2>().0 {
            assert!((pair[0] - pair[1]).abs() < 1e-6, "mono must duplicate L/R");
        }

        // 3. load_wav_as_stereo_f32 loads both synthetic WAVs from an Installation natively.
        let base = std::env::temp_dir().join(format!(
            "lhr-mafia-music-pure-wav-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let sounds_dir = base.join("Sounds");
        std::fs::create_dir_all(&sounds_dir).unwrap();
        std::fs::write(sounds_dir.join("stereo16.wav"), &stereo16_wav).unwrap();
        std::fs::write(sounds_dir.join("mono8.wav"), &mono8_wav).unwrap();

        let installation = lhr_assets::Installation::open(&base).unwrap();
        let loaded_stereo =
            load_wav_as_stereo_f32(&installation, "sounds/stereo16.wav", 5.0).unwrap();
        assert_eq!(loaded_stereo, pure_stereo);
        let loaded_mono = load_wav_as_stereo_f32(&installation, "sounds/mono8.wav", 5.0).unwrap();
        assert_eq!(loaded_mono, pure_mono);

        // 4. Incremental stream window on PCM WAV matches exact slice and handles past-EOF.
        let windowed = decode_stream_window(&mono8_wav, "wav", 2).unwrap();
        assert_eq!(windowed, pure_mono[4..]);
        assert!(decode_stream_window(&mono8_wav, "wav", 100)
            .unwrap()
            .is_empty());

        // 5. Non-PCM WAV (IMA-ADPCM format tag 0x0011) is rejected by pure-Rust path so callers
        //    fall back to ffmpeg only for non-PCM codecs.
        let ima_adpcm_wav = build_synthetic_wav(0x0011, 1, 22_050, 4, &[0u8; 32]);
        assert!(decode_wav_bytes_pure_rust(&ima_adpcm_wav, 5.0).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn windowed_pure_rust_wav_decode_matches_full_decode_across_rates_and_odd_chunks() {
        // 1. 44,100 Hz 16-bit stereo WAV spanning multiple 0.1s (4,410-frame) windows.
        let total_frames_44k = 6_000usize;
        let mut stereo_44k_samples = Vec::with_capacity(total_frames_44k * 2);
        for i in 0..total_frames_44k {
            let phase = (i as f32) / (total_frames_44k as f32);
            stereo_44k_samples.push((phase * 1.6 - 0.8).clamp(-1.0, 1.0));
            stereo_44k_samples.push((0.8 - phase * 1.6).clamp(-1.0, 1.0));
        }
        let wav_44k = encode_stereo_wav_i16(&stereo_44k_samples, MUSIC_SAMPLE_RATE).unwrap();
        let full_44k = decode_wav_bytes_pure_rust(&wav_44k, 5.0).unwrap();
        assert_eq!(full_44k.len(), total_frames_44k * 2);

        let win0_44k = decode_wav_pcm_window_pure_rust(&wav_44k, 0.1, 0).unwrap();
        let win1_44k = decode_wav_pcm_window_pure_rust(&wav_44k, 0.1, 4_410).unwrap();
        assert_eq!(win0_44k.len(), 4_410 * 2);
        assert_eq!(win1_44k.len(), (total_frames_44k - 4_410) * 2);
        let mut stitched_44k = win0_44k;
        stitched_44k.extend_from_slice(&win1_44k);
        assert_eq!(stitched_44k, full_44k);

        // 2. 22,050 Hz 8-bit mono WAV with ODD data length (3,001 bytes) and riff_size omitting
        //    the optional trailing pad byte.
        let mono_data: Vec<u8> = (0..3_001usize).map(|i| ((i * 7) % 256) as u8).collect();
        let data_len = mono_data.len() as u32;
        let riff_size_no_pad = 4 + (8 + 16) + (8 + data_len);
        let mut odd_wav = Vec::with_capacity(8 + riff_size_no_pad as usize);
        odd_wav.extend_from_slice(b"RIFF");
        odd_wav.extend_from_slice(&riff_size_no_pad.to_le_bytes());
        odd_wav.extend_from_slice(b"WAVE");
        odd_wav.extend_from_slice(b"fmt ");
        odd_wav.extend_from_slice(&16u32.to_le_bytes());
        odd_wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        odd_wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        odd_wav.extend_from_slice(&22_050u32.to_le_bytes());
        odd_wav.extend_from_slice(&22_050u32.to_le_bytes());
        odd_wav.extend_from_slice(&1u16.to_le_bytes());
        odd_wav.extend_from_slice(&8u16.to_le_bytes());
        odd_wav.extend_from_slice(b"data");
        odd_wav.extend_from_slice(&data_len.to_le_bytes());
        odd_wav.extend_from_slice(&mono_data);

        let parsed = parse_pcm_wav_header(&odd_wav).expect("odd final chunk without pad parses");
        assert_eq!(parsed.channels, 1);
        assert_eq!(parsed.sample_rate, 22_050);
        assert_eq!(parsed.bits_per_sample, 8);
        assert_eq!(parsed.data.len(), 3_001);

        let full_22k = decode_wav_bytes_pure_rust(&odd_wav, 5.0).unwrap();
        assert_eq!(full_22k.len(), 3_001 * 2 * 2); // 6,002 stereo frames @ 44.1 kHz
        let win0_22k = decode_wav_pcm_window_pure_rust(&odd_wav, 0.1, 0).unwrap();
        let win1_22k = decode_wav_pcm_window_pure_rust(&odd_wav, 0.1, 4_410).unwrap();
        assert_eq!(win0_22k.len(), 4_410 * 2);
        assert_eq!(win1_22k.len(), (6_002 - 4_410) * 2);
        let mut stitched_22k = win0_22k;
        stitched_22k.extend_from_slice(&win1_22k);
        assert_eq!(stitched_22k.len(), full_22k.len());
        for (idx, (&got, &expected)) in stitched_22k.iter().zip(&full_22k).enumerate() {
            assert!(
                (got - expected).abs() <= 1e-6,
                "22kHz windowed sample {idx} mismatch: got {got}, expected {expected}"
            );
        }

        // 3. 48,000 Hz 16-bit stereo WAV: windowed decode at non-zero first_frame matches full decode.
        let mut stereo_48k = Vec::with_capacity(480 * 2);
        for i in 0..480 {
            let t = i as f32 / 48_000.0;
            let s = (t * std::f32::consts::TAU * 440.0).sin() * 0.7;
            stereo_48k.push(s);
            stereo_48k.push(-s);
        }
        let wav_48k = encode_stereo_wav_i16(&stereo_48k, 48_000).unwrap();
        let full_48k = decode_wav_bytes_pure_rust(&wav_48k, 5.0).unwrap();
        let start_frame = 120u64;
        let win_48k = decode_stream_window(&wav_48k, "wav", start_frame).unwrap();
        let expected_slice = &full_48k[(start_frame as usize) * 2..];
        assert_eq!(win_48k.len(), expected_slice.len());
        for (idx, (&got, &expected)) in win_48k.iter().zip(expected_slice).enumerate() {
            assert!(
                (got - expected).abs() <= 1e-6,
                "48kHz windowed sample {idx} mismatch: got {got}, expected {expected}"
            );
        }
        assert!(decode_stream_window(&wav_48k, "wav", 10_000)
            .unwrap()
            .is_empty());
    }
}
