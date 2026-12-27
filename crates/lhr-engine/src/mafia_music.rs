//! Authentic Mafia 1 OGG soundtrack routing, bounded `ffmpeg` decoding, and
//! 16-bit stereo WAV export for live playback and MP4 audio muxing.
#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::mise01_mission::Mise01Phase;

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

/// Decode Mafia 1 audio bytes (`"ogg"` or `"wav"`) to interleaved stereo `f32`
/// PCM at 44,100 Hz via `ffmpeg`, bounded to `0.1..=MAX_MUSIC_SECONDS`.
///
/// Uses a dedicated writer thread for `stdin` while `wait_with_output` drains
/// `stdout`/`stderr` concurrently so large inputs never deadlock OS pipes.
pub fn decode_audio_bytes_to_stereo_f32(
    audio_bytes: &[u8],
    input_format: &str,
    max_seconds: f32,
) -> Result<Vec<f32>, String> {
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
/// via `ffmpeg`, bounded to `0.1..=MAX_MUSIC_SECONDS`.
pub fn decode_ogg_to_stereo_f32(ogg_bytes: &[u8], max_seconds: f32) -> Result<Vec<f32>, String> {
    decode_audio_bytes_to_stereo_f32(ogg_bytes, "ogg", max_seconds)
}

/// Read a WAV asset at `path` from `installation` and decode it to interleaved
/// stereo `f32` PCM at 44,100 Hz (bounded by `max_seconds`).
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
}
