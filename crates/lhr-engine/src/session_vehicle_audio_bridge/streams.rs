//! The registry owns transport and gain. This cache holds only bounded decoder
//! windows and a single block consumed by the ordinary bridge music mixer.
#![forbid(unsafe_code)]

use super::{mafia_music, GameplayAudioBridge};
use crate::game_housekeeping::{GameStreamEntry, GameStreamRegistry};
use lhr_assets::Installation;

const RATE: u64 = mafia_music::MUSIC_SAMPLE_RATE as u64;
const WINDOW_FRAMES: usize = mafia_music::MAX_MUSIC_SECONDS as usize * RATE as usize;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct StreamAudio {
    windows: Vec<StreamWindow>,
    pub(super) block: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
struct StreamWindow {
    token: u32,
    name: Vec<u8>,
    encoded: Vec<u8>,
    format: &'static str,
    first_frame: u64,
    pcm: Vec<f32>,
}

impl StreamWindow {
    fn open(data: &Installation, show: &GameStreamEntry) -> Result<Self, String> {
        let name = show.name.as_deref().ok_or("stream has no filename")?;
        let path = lhr_assets::decode_windows1250(name).map_err(|error| error.to_string())?;
        let read = |path: &str| {
            data.read_optional_original_path(path)
                .map_err(|e| e.to_string())
        };
        // mafia-re 2a0d9f5 game/mission/game.cpp:6011-6048. Only a file
        // miss permits the original lowercase .ogg -> .mp3 retry.
        let (path, encoded) = match read(&path)? {
            Some(bytes) => (path, bytes),
            None if path.contains(".ogg") => {
                let alternate = path.replacen(".ogg", ".mp3", 1);
                let bytes =
                    read(&alternate)?.ok_or_else(|| format!("missing {path} and {alternate}"))?;
                (alternate, bytes)
            }
            None => return Err(format!("missing {path}")),
        };
        let format = match path
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "ogg" => "ogg",
            "wav" => "wav",
            "mp3" => "mp3",
            _ => return Err(format!("unsupported IShow audio format {path:?}")),
        };
        Ok(Self {
            token: show.show,
            name: name.to_vec(),
            encoded,
            format,
            first_frame: 0,
            pcm: Vec::new(),
        })
    }

    fn matches(&self, show: &GameStreamEntry) -> bool {
        self.token == show.show && Some(self.name.as_slice()) == show.name.as_deref()
    }

    fn mix(&mut self, show: &mut GameStreamEntry, block: &mut [f32]) -> Result<(), String> {
        // Frame positions are integer counts. Keep the fractional millisecond
        // in the actual transport, not in the lifetime of a decoder window.
        let mut cursor = u64::from(show.position_ms) * RATE / 1000 + u64::from(show.sub_ms_frames);
        let mut output = block;
        let gain = show.device_volume();
        show.vorbis = self.format == "ogg";
        while !output.is_empty() {
            if self.pcm.is_empty()
                || cursor < self.first_frame
                || cursor >= self.first_frame + (self.pcm.len() / 2) as u64
            {
                let at_end = !self.pcm.is_empty()
                    && self.pcm.len() < WINDOW_FRAMES * 2
                    && cursor >= self.first_frame + (self.pcm.len() / 2) as u64;
                if !at_end {
                    self.pcm =
                        mafia_music::decode_stream_window(&self.encoded, self.format, cursor)?;
                    self.first_frame = cursor;
                }
                if at_end || self.pcm.is_empty() {
                    if !show.is_looping() {
                        show.playing = false;
                        break;
                    }
                    cursor = 0;
                    continue;
                }
            }
            let start = (cursor - self.first_frame) as usize * 2;
            let count = output.len().min(self.pcm.len() - start);
            for (dest, sample) in output[..count]
                .iter_mut()
                .zip(&self.pcm[start..start + count])
            {
                *dest += sample * gain;
            }
            cursor += (count / 2) as u64;
            output = &mut output[count..];
            // GAME 0x5a6610..0x5a6643 restarts only a looping show on end.
            if start + count == self.pcm.len() && self.pcm.len() < WINDOW_FRAMES * 2 {
                if !show.is_looping() {
                    show.playing = false;
                    break;
                }
                cursor = 0;
            }
        }
        let ms = cursor * 1000 / RATE;
        show.position_ms = ms as u32;
        show.sub_ms_frames = (cursor - ms * RATE / 1000) as u32;
        Ok(())
    }
}

impl GameplayAudioBridge {
    pub(crate) fn stage_script_streams(
        &mut self,
        data: &Installation,
        registry: &mut GameStreamRegistry,
        frames: usize,
    ) -> Result<(), String> {
        let any_script_playing = registry.shows.iter().any(|show| show.playing);
        if any_script_playing {
            self.radio_override_active = false;
        }
        if (!self.radio_override_active || any_script_playing)
            && (!self.music_pcm.is_empty() || self.music_track.is_some())
        {
            let existing_windows = std::mem::take(&mut self.streams.windows);
            self.clear_music();
            self.streams.windows = existing_windows;
        }
        let audio = &mut self.streams;
        audio.block.clear();
        audio.windows.retain(|window| {
            registry
                .shows
                .iter()
                .any(|show| (show.playing || show.paused) && window.matches(show))
        });
        for show in registry.shows.iter_mut().filter(|show| show.playing) {
            let result = (|| {
                let window = match audio.windows.iter().position(|window| window.matches(show)) {
                    Some(index) => &mut audio.windows[index],
                    None => {
                        audio.windows.push(StreamWindow::open(data, show)?);
                        audio.windows.last_mut().expect("just inserted")
                    }
                };
                audio.block.resize(frames * 2, 0.0);
                window.mix(show, &mut audio.block)
            })();
            if let Err(error) = result {
                audio.block.clear();
                let source = show.play_source.as_deref().unwrap_or("STREAM_PLAY");
                let name = String::from_utf8_lossy(show.name.as_deref().unwrap_or_default());
                return Err(format!("{source}: IShow {} {name:?}: {error}", show.id));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_housekeeping::GameInlineState;

    fn add(
        game: &mut GameInlineState,
        bridge: &mut GameplayAudioBridge,
        name: &[u8],
        pcm: Vec<f32>,
    ) -> i32 {
        let id = game.create_ishow(0, false, 1.);
        assert!(game.open_ishow(name, id));
        assert_eq!(game.stream_play(id, 1.), Ok(true));
        bridge.streams.windows.push(StreamWindow {
            token: game.stream_shows.find(id).unwrap().show,
            name: name.to_vec(),
            encoded: Vec::new(),
            format: "wav",
            first_frame: 0,
            pcm,
        });
        id
    }

    fn mix(
        game: &mut GameInlineState,
        bridge: &mut GameplayAudioBridge,
        frames: usize,
    ) -> Vec<f32> {
        // Decoder windows above contain synthetic stereo samples only.
        let data = Installation::open(env!("CARGO_MANIFEST_DIR")).unwrap();
        bridge
            .stage_script_streams(&data, &mut game.stream_shows, frames)
            .unwrap();
        let mut block = vec![0.0; frames * 2];
        bridge.mix_music_into(&mut block);
        block
    }

    #[test]
    fn script_music_retains_sample_phase_while_muted_pauses_seeks_and_stops() {
        let mut game = GameInlineState::default();
        let mut bridge = GameplayAudioBridge::default();
        let pcm: Vec<_> = (0..4096)
            .flat_map(|i| {
                let value = i as f32 / 4096.;
                [value, -value]
            })
            .collect();
        let id = add(&mut game, &mut bridge, b"one.wav", pcm.clone());
        bridge.set_volume_levels(0., 1.);
        assert_eq!(mix(&mut game, &mut bridge, 705), vec![0.; 1410]);
        bridge.set_volume_levels(1., 1.);
        assert_eq!(mix(&mut game, &mut bridge, 706), pcm[1410..2822]);
        assert!(game.stream_pause(id));
        assert_eq!(mix(&mut game, &mut bridge, 128), vec![0.; 256]);
        assert_eq!(game.stream_play(id, 1.), Ok(true));
        assert_eq!(mix(&mut game, &mut bridge, 1), pcm[2822..2824]);
        game.stream_shows.shows[0].seek_ms(10);
        assert_eq!(mix(&mut game, &mut bridge, 2), pcm[882..886]);
        assert!(game.stream_stop(id));
        assert_eq!(game.stream_shows.find(id).unwrap().position_ms, 0);
        assert_eq!(mix(&mut game, &mut bridge, 8), vec![0.; 16]);
        assert!(bridge.streams.windows.is_empty());
    }

    #[test]
    fn vorbis_replays_from_zero_after_eof_and_fade_but_respects_an_explicit_seek() {
        let mut game = GameInlineState::default();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1., 1.);
        let mut pcm = [0.25, 0.].repeat(500);
        pcm[882..884].copy_from_slice(&[0., 0.75]);
        let id = add(&mut game, &mut bridge, b"one.ogg", pcm);
        bridge.streams.windows[0].format = "ogg";
        let _ = mix(&mut game, &mut bridge, 500);
        let show = game.stream_shows.find(id).unwrap();
        assert!(!show.playing && !show.paused && show.position_ms == 11);
        assert_eq!(game.stream_play(id, 1.), Ok(true));
        assert_eq!(mix(&mut game, &mut bridge, 1), [0.25, 0.]);
        assert!(game.stream_pause(id));
        game.stream_shows.shows[0].seek_ms(10);
        assert_eq!(game.stream_play(id, 1.), Ok(true));
        assert_eq!(mix(&mut game, &mut bridge, 1), [0., 0.75]);
        assert!(game.ishow_fade(id, 1., 0., 8, 1.));
        game.stream_shows.tick_script_fades(8);
        let show = game.stream_shows.find(id).unwrap();
        assert!(!show.playing && !show.paused && show.position_ms == 10);
        assert_eq!(game.stream_play(id, 1.), Ok(true));
        assert_eq!(game.stream_shows.find(id).unwrap().position_ms, 0);
        assert_eq!(mix(&mut game, &mut bridge, 1), [0.25, 0.]);
        assert!(game.stream_stop(id));
        game.stream_shows.shows[0].seek_ms(10);
        assert_eq!(game.stream_play(id, 1.), Ok(true));
        assert_eq!(mix(&mut game, &mut bridge, 1), [0., 0.75]);
    }

    #[test]
    fn script_music_mixes_live_shows_and_retires_fades_without_replaying_pcm() {
        let mut game = GameInlineState::default();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(0.5, 1.);
        let first = add(&mut game, &mut bridge, b"left.wav", [0.5, 0.].repeat(4));
        let other = add(&mut game, &mut bridge, b"right.wav", [0., 0.5].repeat(2));
        game.ishow_loop(other, true);
        assert!(game.ishow_fade(first, 0., 1., 20, 1.));
        assert_eq!(mix(&mut game, &mut bridge, 1), [0., 0.25]);
        game.stream_shows.tick_script_fades(10);
        assert_eq!(mix(&mut game, &mut bridge, 2), [0.125, 0.25, 0.125, 0.25]);
        game.stream_shows.tick_script_fades(10);
        assert_eq!(game.stream_shows.find(first).unwrap().own_volume(), 1.);
        assert_eq!(mix(&mut game, &mut bridge, 2), [0.25, 0.25, 0., 0.25]);
        assert!(!game.stream_shows.find(first).unwrap().playing);
        assert!(game.ishow_fade(other, 1., 0., 25, 1.));
        game.stream_shows.tick_script_fades(25);
        assert!(game.stream_shows.fades.is_empty());
        assert!(!game.stream_shows.find(other).unwrap().playing);
        assert_eq!(mix(&mut game, &mut bridge, 1), [0., 0.]);
        assert!(bridge.streams.windows.is_empty());
    }

    #[test]
    fn script_music_replacement_and_scene_reload_cannot_inherit_an_old_decoder() {
        let mut game = GameInlineState::default();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1., 1.);
        let first = add(&mut game, &mut bridge, b"same.wav", [0.5, 0.].repeat(3));
        assert_eq!(mix(&mut game, &mut bridge, 1), [0.5, 0.]);
        let second = add(&mut game, &mut bridge, b"SAME.wav", [0., 0.75].repeat(3));
        assert!(game.stream_shows.find(first).is_none());
        assert_eq!(mix(&mut game, &mut bridge, 1), [0., 0.75]);
        assert_eq!(bridge.streams.windows.len(), 1);
        assert!(game.destroy_ishow(second));
        assert_eq!(mix(&mut game, &mut bridge, 1), [0., 0.]);

        let mut fresh = GameInlineState::default();
        let reused = add(&mut fresh, &mut bridge, b"same.wav", [0.25, 0.].repeat(2));
        assert_eq!(reused, first);
        bridge.clear_music();
        assert!(bridge.streams.windows.is_empty());
        assert!(bridge.streams.block.is_empty());
        assert_eq!(bridge.mix_music_into(&mut [0.; 2]), 0);
    }

    #[test]
    fn missing_stream_reports_the_invocation_without_switching_music() {
        let data = Installation::open(env!("CARGO_MANIFEST_DIR")).unwrap();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_music_pcm(vec![1., 1.], 1.);
        let mut game = GameInlineState::default();
        let id = game.create_ishow(0, false, 1.);
        assert!(game.open_ishow(b"sounds/missing-fixture.ogg", id));
        let source = "program MusicCue STREAM_PLAY (pc=4)";
        game.play_script_stream(id, source.to_string()).unwrap();
        let error = bridge
            .stage_script_streams(&data, &mut game.stream_shows, 4)
            .unwrap_err();
        assert!(
            error.contains(source) && error.contains("missing-fixture.ogg"),
            "{error}"
        );
        assert!(!bridge.has_music());
        assert_eq!(bridge.mix_music_into(&mut [0.; 8]), 0);
    }

    #[test]
    fn radio_override_survives_idle_script_streams_and_yields_to_active_script_stream() {
        let mut game = GameInlineState::default();
        let mut bridge = GameplayAudioBridge::default();
        bridge.set_volume_levels(1.0, 1.0);
        bridge.set_music_pcm(vec![0.4, -0.4, 0.4, -0.4], 1.0);
        bridge.radio_override_active = true;

        // While no script IShow stream is playing, stage_script_streams preserves radio music.
        let idle_mixed = mix(&mut game, &mut bridge, 2);
        assert!(bridge.radio_override_active);
        assert!(bridge.has_music());
        assert_eq!(idle_mixed, vec![0.4, -0.4, 0.4, -0.4]);

        // Once a real script IShow stream starts playing, radio_override_active clears and script takes over.
        let _id = add(
            &mut game,
            &mut bridge,
            b"script.wav",
            vec![0.0, 0.75, 0.0, 0.75],
        );
        let script_mixed = mix(&mut game, &mut bridge, 2);
        assert!(!bridge.radio_override_active);
        assert!(!bridge.has_music());
        assert_eq!(script_mixed, vec![0.0, 0.75, 0.0, 0.75]);
    }
}
