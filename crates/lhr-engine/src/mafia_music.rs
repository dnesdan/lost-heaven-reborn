//! Authentic Mafia 1 OGG soundtrack routing, bounded `ffmpeg` decoding, and
//! 16-bit stereo WAV export for live playback and MP4 audio muxing.
#![forbid(unsafe_code)]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::mise01_mission::Mise01Phase;

/// Maximum bounded in-memory soundtrack length in seconds.
///
/// At 44,100 Hz stereo `f32`, 45 seconds uses at most `45 * 44_100 * 2 * 4` ≈ 15.8 MiB.
pub const MAX_MUSIC_SECONDS: f32 = 45.0;

/// Minimum decode window accepted by [`decode_ogg_to_stereo_f32`].
const MIN_MUSIC_SECONDS: f32 = 0.1;

/// Canonical decoded stereo sample rate in Hz (matches live CPAL output).
pub const MUSIC_SAMPLE_RATE: u32 = 44_100;

/// Resolve the Mafia 1 `SOUNDS\MUSIC\*.ogg` soundtrack path for a mission and
/// optional `MISE01` phase.
pub fn music_track_for_mission(mission: &str, mise01_phase: Option<Mise01Phase>) -> &'static str {
    let normalized = mission.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "00menu" | "intro" | "fmv konec" => "sounds/music/01 - main theme.ogg",
        "mise01" => match mise01_phase {
            Some(Mise01Phase::BoardTaxi) | None => "sounds/music/11 - night psycho.ogg",
            Some(Mise01Phase::EscapeMorello | Mise01Phase::ReachSalieriBar) => {
                "sounds/music/19 - carchase 1.ogg"
            }
            Some(Mise01Phase::MissionComplete) => "sounds/music/14 - success.ogg",
        },
        "freeride" | "freeitaly" => "sounds/music/city_music_01.ogg",
        "freeridenoc" => "sounds/music/city_music_05.ogg",
        "freekrajina" | "freekrajinanoc" => "sounds/music/05 - calm.ogg",
        _ => "sounds/music/city_music_02.ogg",
    }
}

/// Clamp `max_seconds` to the bounded `0.1..=MAX_MUSIC_SECONDS` window.
fn clamp_music_seconds(max_seconds: f32) -> f32 {
    if max_seconds.is_finite() {
        max_seconds.clamp(MIN_MUSIC_SECONDS, MAX_MUSIC_SECONDS)
    } else {
        MAX_MUSIC_SECONDS
    }
}

/// Decode Mafia 1 OGG Vorbis bytes to interleaved stereo `f32` PCM at 44,100 Hz
/// via `ffmpeg`, bounded to `0.1..=MAX_MUSIC_SECONDS`.
///
/// Uses a dedicated writer thread for `stdin` while `wait_with_output` drains
/// `stdout`/`stderr` concurrently so large OGG inputs never deadlock OS pipes.
pub fn decode_ogg_to_stereo_f32(ogg_bytes: &[u8], max_seconds: f32) -> Result<Vec<f32>, String> {
    if ogg_bytes.is_empty() {
        return Err("cannot decode empty OGG music buffer".into());
    }

    let clamped_seconds = clamp_music_seconds(max_seconds);
    let duration_arg = format!("{clamped_seconds:.3}");
    let sample_rate_arg = MUSIC_SAMPLE_RATE.to_string();

    let mut child = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "ogg",
            "-i",
            "pipe:0",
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
        .map_err(|error| format!("failed to spawn ffmpeg for OGG decode: {error}"))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg child stdin pipe unavailable".to_string())?;
    let input_owned = ogg_bytes.to_vec();
    let writer = std::thread::spawn(move || -> Result<(), String> {
        // Ignore BrokenPipe: `-t <duration>` may cause ffmpeg to close stdin
        // early once enough Vorbis packets have been decoded.
        if let Err(error) = stdin.write_all(&input_owned) {
            if error.kind() != std::io::ErrorKind::BrokenPipe {
                return Err(format!("writing OGG bytes to ffmpeg stdin: {error}"));
            }
        }
        let _ = stdin.flush();
        Ok(())
    });

    let output = child
        .wait_with_output()
        .map_err(|error| format!("waiting for ffmpeg OGG decode: {error}"))?;
    let writer_result = writer
        .join()
        .map_err(|_| "ffmpeg stdin writer thread panicked".to_string())?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("ffmpeg OGG decode failed with status {}", output.status)
        } else {
            format!("ffmpeg OGG decode failed: {stderr}")
        });
    }
    writer_result?;

    let max_samples =
        ((clamped_seconds * MUSIC_SAMPLE_RATE as f32).ceil() as usize).saturating_mul(2);
    let raw_sample_count = (output.stdout.len() / 4) & !1;
    let sample_count = raw_sample_count.min(max_samples);
    if sample_count == 0 {
        return Err("ffmpeg produced 0 stereo PCM samples from OGG input".into());
    }

    let mut pcm = Vec::with_capacity(sample_count);
    for &chunk in output.stdout[..sample_count * 4].as_chunks::<4>().0 {
        let sample = f32::from_le_bytes(chunk);
        pcm.push(if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        });
    }
    Ok(pcm)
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
}
