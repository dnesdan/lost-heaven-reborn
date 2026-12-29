use super::*;
use std::collections::HashMap;

struct Rig {
    eax: Vec<String>,
    refresh_to: Option<IsoundListener>,
    refreshed: bool,
    primary: Option<IsoundPcmFormat>,
    primary_ok: bool,
    dsound_ok: bool,
    init_seen: Vec<String>,
    close_log: Vec<String>,
    unreleased: Vec<String>,
    dtor: bool,
    create: Option<u32>,
    created_desc: Option<IsoundBufferDesc>,
    created_format: Option<IsoundWaveFormat>,
    submit_ok: bool,
    released: Vec<u32>,
    clock: u32,
    playing: HashMap<u32, bool>,
    positions: HashMap<u32, u32>,
    set_positions: Vec<(u32, u32)>,
    stopped: Vec<u32>,
    play_calls: Vec<String>,
    play_ok: (bool, bool),
    resumed: Vec<(u32, bool)>,
    volumes_set: Vec<(u32, i32)>,
    pans_set: Vec<(u32, i32)>,
    freqs_set: Vec<(u32, u32)>,
    volumes: HashMap<u64, f32>,
    play_times: HashMap<u64, u32>,
    freq_mults: HashMap<u64, f32>,
    bpms: HashMap<u64, f32>,
    aligns: HashMap<u64, u16>,
    duplicate: std::result::Result<u32, IsoundDsError>,
    traces: Vec<&'static str>,
    ok3d: bool,
    calls3d: Vec<String>,
    query3d: Option<u32>,
    released3d: Vec<u32>,
    params_ok: bool,
    param_calls: Vec<String>,
    lock_area: Option<(u32, u32)>,
    unlock_ok: bool,
    unlocked: Vec<(u32, u32, u32)>,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            eax: Vec::new(),
            refresh_to: None,
            refreshed: false,
            primary: None,
            primary_ok: true,
            dsound_ok: true,
            init_seen: Vec::new(),
            close_log: Vec::new(),
            unreleased: Vec::new(),
            dtor: false,
            create: Some(7),
            created_desc: None,
            created_format: None,
            submit_ok: true,
            released: Vec::new(),
            clock: 0,
            playing: HashMap::new(),
            positions: HashMap::new(),
            set_positions: Vec::new(),
            stopped: Vec::new(),
            play_calls: Vec::new(),
            play_ok: (true, true),
            resumed: Vec::new(),
            volumes_set: Vec::new(),
            pans_set: Vec::new(),
            freqs_set: Vec::new(),
            volumes: HashMap::new(),
            play_times: HashMap::new(),
            freq_mults: HashMap::new(),
            bpms: HashMap::new(),
            aligns: HashMap::new(),
            duplicate: Err(IsoundDsError::Generic),
            traces: Vec::new(),
            ok3d: true,
            calls3d: Vec::new(),
            query3d: Some(9),
            released3d: Vec::new(),
            params_ok: true,
            param_calls: Vec::new(),
            lock_area: Some((0x5000, 128)),
            unlock_ok: true,
            unlocked: Vec::new(),
        }
    }
}

impl IsoundEaxListenerBackend for Rig {
    fn set_eax_int(&mut self, property: u32, value: u32) {
        self.eax.push(format!("int:{property}:{value}"));
    }
    fn set_eax_float(&mut self, property: u32, value_bits: u32) {
        self.eax.push(format!("float:{property}:{value_bits}"));
    }
    fn set_eax_vector(&mut self, property: u32, address: u32) {
        self.eax.push(format!("vec:{property}:{address}"));
    }
    fn set_eax_raw(&mut self, property: u32, data: u32, size: u32) {
        self.eax.push(format!("raw:{property}:{data}:{size}"));
    }
    fn get_eax_raw(&mut self, property: u32, data: u32, size: u32, returned: u32) {
        self.eax
            .push(format!("get:{property}:{data}:{size}:{returned}"));
    }
}

impl IsoundListenerCreateBackend for Rig {
    fn copy_device_listener(&mut self, out: &mut IsoundListener) -> bool {
        self.refreshed = true;
        if let Some(params) = self.refresh_to.clone() {
            *out = params;
            true
        } else {
            false
        }
    }
}

impl IsoundPrimaryBufferBackend for Rig {
    fn set_primary_format(&mut self, format: &IsoundPcmFormat) -> bool {
        self.primary = Some(*format);
        self.primary_ok
    }
}

impl IsoundDriverInitBackend for Rig {
    fn init_dsound(
        &mut self,
        hwnd: u32,
        mix_frequency: i32,
        num_channels: i32,
        bits_per_second: i32,
        flags: u32,
    ) -> bool {
        self.init_seen.push(format!(
            "{hwnd}:{mix_frequency}:{num_channels}:{bits_per_second}:{flags}"
        ));
        self.dsound_ok
    }
}

impl IsoundDriverCloseBackend for Rig {
    fn note_unreleased_source(&mut self, name: &str) {
        self.unreleased.push(name.to_string());
    }
    fn drop_stream_table(&mut self) {
        self.close_log.push("streams".to_string());
    }
    fn free_stream_module(&mut self) {
        self.close_log.push("module".to_string());
    }
    fn release_device_listener(&mut self) {
        self.close_log.push("listener".to_string());
    }
    fn release_eax_property_set(&mut self) {
        self.close_log.push("eax".to_string());
    }
    fn release_eax_probe_buffer(&mut self) {
        self.close_log.push("probe".to_string());
    }
    fn release_primary_buffer(&mut self) {
        self.close_log.push("primary".to_string());
    }
    fn release_direct_sound(&mut self) {
        self.close_log.push("dsound".to_string());
    }
}

impl IsoundDriverDtorBackend for Rig {
    fn note_destroy_while_initialized(&mut self) {
        self.dtor = true;
    }
}

impl IsoundSourceOpenBackend for Rig {
    fn create_source_buffer(
        &mut self,
        desc: &IsoundBufferDesc,
        format: &IsoundWaveFormat,
    ) -> Option<u32> {
        self.created_desc = Some(*desc);
        self.created_format = Some(*format);
        self.create
    }
    fn submit_source_bytes(&mut self, _buffer: u32, _size: u32) -> bool {
        self.submit_ok
    }
    fn release_source_buffer(&mut self, buffer: u32) {
        self.released.push(buffer);
    }
    fn lock_source_buffer(&mut self, _buffer: u32) -> Option<(u32, u32)> {
        self.lock_area
    }
    fn unlock_source_buffer(&mut self, buffer: u32, ptr: u32, size: u32) -> bool {
        self.unlocked.push((buffer, ptr, size));
        self.unlock_ok
    }
}

impl IsoundListenerParamBackend for Rig {
    fn submit_listener_parameters(&mut self, _listener: &IsoundListener) -> bool {
        self.param_calls.push("params".to_string());
        self.params_ok
    }
    fn commit_deferred_settings(&mut self) -> bool {
        self.param_calls.push("commit".to_string());
        self.params_ok
    }
}

impl IsoundSoundQuery for Rig {
    fn sound_volume(&mut self, sound: u64) -> f32 {
        self.volumes.get(&sound).copied().unwrap_or(1.0)
    }
    fn sound_play_time_ms(&mut self, sound: u64) -> u32 {
        self.play_times.get(&sound).copied().unwrap_or(0)
    }
    fn sound_freq_mult(&mut self, sound: u64) -> f32 {
        self.freq_mults.get(&sound).copied().unwrap_or(1.0)
    }
    fn sound_bytes_per_ms(&mut self, sound: u64) -> f32 {
        self.bpms.get(&sound).copied().unwrap_or(1.0)
    }
    fn sound_block_align(&mut self, sound: u64) -> u16 {
        self.aligns.get(&sound).copied().unwrap_or(4)
    }
}

impl IsoundVoiceBackend for Rig {
    fn clock_ms(&mut self) -> u32 {
        self.clock
    }
    fn buffer_playing(&mut self, buffer: u32) -> bool {
        self.playing.get(&buffer).copied().unwrap_or(false)
    }
    fn buffer_position(&mut self, buffer: u32) -> u32 {
        self.positions.get(&buffer).copied().unwrap_or(0)
    }
    fn set_buffer_position(&mut self, buffer: u32, position: u32) {
        self.set_positions.push((buffer, position));
    }
    fn stop_buffer(&mut self, buffer: u32) {
        self.stopped.push(buffer);
    }
    fn try_play_buffer(
        &mut self,
        buffer: u32,
        priority: u32,
        looping: bool,
        software: bool,
    ) -> bool {
        let attempt = self.play_calls.len();
        self.play_calls
            .push(format!("{buffer}:{priority}:{looping}:{software}"));
        if attempt == 0 {
            self.play_ok.0
        } else {
            self.play_ok.1
        }
    }
    fn resume_buffer(&mut self, buffer: u32, looping: bool) {
        self.resumed.push((buffer, looping));
    }
    fn set_buffer_volume(&mut self, buffer: u32, db: i32) {
        self.volumes_set.push((buffer, db));
    }
    fn set_buffer_pan(&mut self, buffer: u32, pan: i32) {
        self.pans_set.push((buffer, pan));
    }
    fn set_buffer_frequency(&mut self, buffer: u32, freq: u32) {
        self.freqs_set.push((buffer, freq));
    }
    fn duplicate_buffer(&mut self, _source_buffer: u32) -> std::result::Result<u32, IsoundDsError> {
        self.duplicate
    }
    fn release_buffer(&mut self, buffer: u32) {
        self.released.push(buffer);
    }
    fn trace_ds_error(&mut self, message: &'static str) {
        self.traces.push(message);
    }
}

impl Isound3dBufferBackend for Rig {
    fn set_3d_position(&mut self, buffer: u32, pos: [f32; 3]) -> bool {
        self.calls3d.push(format!("pos:{buffer}:{pos:?}"));
        self.ok3d
    }
    fn set_3d_orientation(&mut self, buffer: u32, dir: [f32; 3]) -> bool {
        self.calls3d.push(format!("dir:{buffer}:{dir:?}"));
        self.ok3d
    }
    fn set_3d_velocity(&mut self, buffer: u32, velocity: [f32; 3]) -> bool {
        self.calls3d.push(format!("vel:{buffer}:{velocity:?}"));
        self.ok3d
    }
    fn set_3d_min_distance(&mut self, buffer: u32, min: f32) -> bool {
        self.calls3d.push(format!("min:{buffer}:{min}"));
        self.ok3d
    }
    fn set_3d_max_distance(&mut self, buffer: u32, max: f32) -> bool {
        self.calls3d.push(format!("max:{buffer}:{max}"));
        self.ok3d
    }
    fn set_3d_cone_angles(&mut self, buffer: u32, inside: u32, outside: u32) -> bool {
        self.calls3d
            .push(format!("cone:{buffer}:{inside}:{outside}"));
        self.ok3d
    }
    fn set_3d_outside_volume(&mut self, buffer: u32, millibels: i32) -> bool {
        self.calls3d.push(format!("out:{buffer}:{millibels}"));
        self.ok3d
    }
    fn query_3d_buffer(&mut self, _buffer: u32) -> Option<u32> {
        self.query3d
    }
    fn release_3d_buffer(&mut self, buffer: u32) {
        self.released3d.push(buffer);
    }
}

fn test_wav(channels: u16, rate: u32, bits: u16, payload: &[u8]) -> Vec<u8> {
    let align = u32::from(channels) * u32::from(bits) / 8;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + payload.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * align).to_le_bytes());
    bytes.extend((align as u16).to_le_bytes());
    bytes.extend(bits.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((payload.len() as u32).to_le_bytes());
    bytes.extend(payload);
    bytes
}

#[test]
fn isound_listener_new_defaults() {
    let listener = isound_listener_new();
    assert_eq!(listener.ref_count, 1);
    assert_eq!(listener.position, [0.0; 3]);
    assert_eq!(listener.velocity, [0.0; 3]);
    assert_eq!(listener.orient_front, [0.0; 3]);
    assert_eq!(listener.orient_top, [0.0; 3]);
    assert_eq!(listener.distance_factor, 1.0);
    assert_eq!(listener.doppler_factor, 1.0);
    assert_eq!(listener.rolloff_factor, 1.0);
    assert_eq!(listener.native_size, 64);
}

#[test]
fn isound_listener_add_ref_increments() {
    let mut listener = isound_listener_new();
    assert_eq!(isound_listener_add_ref(&mut listener), 2);
    assert_eq!(listener.ref_count, 2);
}

#[test]
fn isound_listener_release_drop_and_warn_paths() {
    let mut listener = isound_listener_new();
    isound_listener_add_ref(&mut listener);
    assert_eq!(isound_listener_release(&mut listener), 1);
    assert_eq!(isound_listener_release(&mut listener), 0);
    assert_eq!(listener.ref_count, 0);
    let mut fresh = isound_listener_new();
    fresh.ref_count = 0;
    assert_eq!(isound_listener_release(&mut fresh), 0);
    assert_eq!(fresh.ref_count, -1);
}

#[test]
fn isound_listener_set_pos_stores() {
    let mut listener = isound_listener_new();
    assert_eq!(isound_listener_set_pos(&mut listener, [1.0, 2.0, 3.0]), 0);
    assert_eq!(listener.position, [1.0, 2.0, 3.0]);
}

#[test]
fn isound_listener_set_dir_stores() {
    let mut listener = isound_listener_new();
    assert_eq!(
        isound_listener_set_dir(&mut listener, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        0
    );
    assert_eq!(listener.orient_front, [0.0, 0.0, 1.0]);
    assert_eq!(listener.orient_top, [0.0, 1.0, 0.0]);
}

#[test]
fn isound_listener_set_velocity_stores() {
    let mut listener = isound_listener_new();
    assert_eq!(
        isound_listener_set_velocity(&mut listener, [4.0, 5.0, 6.0]),
        0
    );
    assert_eq!(listener.velocity, [4.0, 5.0, 6.0]);
}

#[test]
fn isound_listener_set_distance_factor_stores() {
    let mut listener = isound_listener_new();
    assert_eq!(isound_listener_set_distance_factor(&mut listener, 2.5), 0);
    assert_eq!(listener.distance_factor, 2.5);
}

#[test]
fn isound_listener_set_doppler_factor_stores() {
    let mut listener = isound_listener_new();
    assert_eq!(isound_listener_set_doppler_factor(&mut listener, 0.5), 0);
    assert_eq!(listener.doppler_factor, 0.5);
}

#[test]
fn isound_listener_set_rolloff_factor_stores() {
    let mut listener = isound_listener_new();
    assert_eq!(isound_listener_set_rolloff_factor(&mut listener, 3.0), 0);
    assert_eq!(listener.rolloff_factor, 3.0);
}

#[test]
fn isound_listener_set_eax_property_classes() {
    let mut rig = Rig::default();
    assert_eq!(
        isound_listener_set_eax_property(false, ISNDINIT_EAX30, EAX_LISTENER_ROOM, 1, &mut rig),
        ISOUND_UNSUPPORTED
    );
    assert!(rig.eax.is_empty());
    assert_eq!(
        isound_listener_set_eax_property(true, 0, EAX_LISTENER_ROOM, 1, &mut rig),
        ISOUND_UNSUPPORTED
    );
    assert!(rig.eax.is_empty());
    let flags = ISNDINIT_EAX30;
    assert_eq!(
        isound_listener_set_eax_property(true, flags, EAX_LISTENER_ROOM, 7, &mut rig),
        0
    );
    assert_eq!(
        isound_listener_set_eax_property(
            true,
            flags,
            EAX_LISTENER_DECAYTIME,
            0x3f80_0000,
            &mut rig
        ),
        0
    );
    assert_eq!(
        isound_listener_set_eax_property(true, flags, EAX_LISTENER_REVERBPAN, 0x2000, &mut rig),
        0
    );
    assert_eq!(
        isound_listener_set_eax_property(true, flags, EAX_LISTENER_ALLPARAMETERS, 0x3000, &mut rig),
        0
    );
    assert_eq!(
        rig.eax,
        vec![
            "int:5:7".to_string(),
            "float:8:1065353216".to_string(),
            "vec:16:8192".to_string(),
        ]
    );
}

#[test]
fn isound_listener_set_eax3_property_passthrough() {
    let mut rig = Rig::default();
    assert_eq!(
        isound_listener_set_eax3_property(true, 0, 4, 0x100, 8, &mut rig),
        ISOUND_UNSUPPORTED
    );
    assert_eq!(
        isound_listener_set_eax3_property(true, ISNDINIT_EAX30, 4, 0x100, 8, &mut rig),
        0
    );
    assert_eq!(rig.eax, vec!["raw:4:256:8".to_string()]);
}

#[test]
fn isound_listener_get_eax3_property_passthrough() {
    let mut rig = Rig::default();
    assert_eq!(
        isound_listener_get_eax3_property(false, ISNDINIT_EAX30, 4, 0x100, 8, 0x200, &mut rig),
        ISOUND_UNSUPPORTED
    );
    assert_eq!(
        isound_listener_get_eax3_property(true, ISNDINIT_EAX30, 4, 0x100, 8, 0x200, &mut rig),
        0
    );
    assert_eq!(rig.eax, vec!["get:4:256:8:512".to_string()]);
}

#[test]
fn isound_3dsound_new_words() {
    let sound = isound_3dsound_new();
    assert!(!sound.is_3d_init);
    assert_eq!(sound.buffer_3d, None);
    assert_eq!(sound.base.ref_count, 1);
    assert_eq!(sound.base.freq_mult, 1.0);
    assert_eq!(sound.base.volume, 1.0);
}

#[test]
fn isound_3dsound_destroy_runs_close() {
    let mut rig = Rig::default();
    let mut sound = isound_3dsound_new();
    sound.base.buffer = Some(11);
    sound.base.source = Some(5);
    sound.buffer_3d = Some(12);
    sound.is_3d_init = true;
    let mut attached = isound_source_new();
    attached.ref_count = 4;
    let mut bank = IsoundChannelBank::default();
    assert_eq!(
        isound_3dsound_destroy(
            &mut sound,
            7,
            Some(&mut attached),
            &mut bank,
            0,
            0,
            &mut rig
        ),
        0
    );
    assert!(!sound.is_3d_init);
    assert_eq!(sound.base.buffer, None);
    assert_eq!(sound.base.source, None);
    assert_eq!(attached.ref_count, 3);
    assert_eq!(rig.released3d, vec![12]);
    assert_eq!(rig.stopped, vec![11]);
    assert_eq!(rig.released, vec![11]);
}

#[test]
fn isound_3dsound_is_3d_init_copies() {
    let mut sound = isound_3dsound_new();
    assert!(!isound_3dsound_is_3d_init(&sound));
    sound.is_3d_init = true;
    assert!(isound_3dsound_is_3d_init(&sound));
}

#[test]
fn isound_3dsound_set_pos_null_and_fail() {
    let mut rig = Rig::default();
    let sound = isound_3dsound_new();
    assert_eq!(isound_3dsound_set_pos(&sound, [1.0, 0.0, 0.0], &mut rig), 0);
    assert!(rig.calls3d.is_empty());
    let mut live = isound_3dsound_new();
    live.buffer_3d = Some(9);
    assert_eq!(isound_3dsound_set_pos(&live, [1.0, 0.0, 0.0], &mut rig), 0);
    assert_eq!(rig.calls3d.len(), 1);
    rig.ok3d = false;
    assert_eq!(
        isound_3dsound_set_pos(&live, [1.0, 0.0, 0.0], &mut rig),
        ISOUND_GENERIC
    );
}

#[test]
fn isound_3dsound_set_dir_submit() {
    let mut rig = Rig::default();
    let mut live = isound_3dsound_new();
    live.buffer_3d = Some(9);
    assert_eq!(isound_3dsound_set_dir(&live, [0.0, 0.0, 1.0], &mut rig), 0);
    assert_eq!(rig.calls3d.len(), 1);
}

#[test]
fn isound_3dsound_set_velocity_submit() {
    let mut rig = Rig::default();
    let mut live = isound_3dsound_new();
    live.buffer_3d = Some(9);
    assert_eq!(
        isound_3dsound_set_velocity(&live, [1.0, 2.0, 3.0], &mut rig),
        0
    );
    assert_eq!(rig.calls3d.len(), 1);
}

#[test]
fn isound_3dsound_set_distances_min_first() {
    let mut rig = Rig::default();
    let mut live = isound_3dsound_new();
    live.buffer_3d = Some(9);
    assert_eq!(isound_3dsound_set_distances(&live, 2.0, 20.0, &mut rig), 0);
    assert_eq!(
        rig.calls3d,
        vec!["min:9:2".to_string(), "max:9:20".to_string()]
    );
    rig.calls3d.clear();
    rig.ok3d = false;
    assert_eq!(
        isound_3dsound_set_distances(&live, 2.0, 20.0, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(rig.calls3d, vec!["min:9:2".to_string()]);
}

#[test]
fn isound_3dsound_set_cone_degrees() {
    assert_eq!(isound_cone_radians_to_dword(0.0), 0);
    assert_eq!(isound_cone_radians_to_dword(1.0), 57);
    assert_eq!(isound_cone_radians_to_dword(2.0), 114);
    assert_eq!(isound_cone_radians_to_dword(-1.0), 0);
    let mut rig = Rig::default();
    let sound = isound_3dsound_new();
    assert_eq!(isound_3dsound_set_cone(&sound, 1.0, 2.0, &mut rig), 0);
    assert!(rig.calls3d.is_empty());
    let mut live = isound_3dsound_new();
    live.buffer_3d = Some(9);
    assert_eq!(isound_3dsound_set_cone(&live, 1.0, 2.0, &mut rig), 0);
    assert_eq!(rig.calls3d, vec!["cone:9:57:114".to_string()]);
}

#[test]
fn isound_3dsound_set_out_volume_words() {
    let mut rig = Rig::default();
    let sound = isound_3dsound_new();
    assert_eq!(isound_3dsound_set_out_volume(&sound, 0.25, &mut rig), 0);
    assert!(rig.calls3d.is_empty());
    let mut live = isound_3dsound_new();
    live.buffer_3d = Some(9);
    assert_eq!(isound_3dsound_set_out_volume(&live, 0.25, &mut rig), 0);
    assert_eq!(isound_3dsound_set_out_volume(&live, 0.0, &mut rig), 0);
    assert_eq!(isound_3dsound_set_out_volume(&live, 1.0, &mut rig), 0);
    assert_eq!(
        rig.calls3d,
        vec![
            "out:9:-7500".to_string(),
            "out:9:-10000".to_string(),
            "out:9:0".to_string(),
        ]
    );
}

#[test]
fn isound_3dsound_open_branches() {
    let mut rig = Rig {
        duplicate: Ok(21),
        ..Default::default()
    };
    let mut bank = IsoundChannelBank::default();
    let mut sound = isound_3dsound_new();
    let mut fresh = isound_source_new();
    assert_eq!(
        isound_3dsound_open(
            &mut sound,
            7,
            None,
            &mut fresh,
            3,
            ISND_3DBUFFER,
            &mut bank,
            0,
            0,
            &mut rig,
        ),
        ISOUND_GENERIC
    );
    fresh.buffer = Some(20);
    assert_eq!(
        isound_3dsound_open(
            &mut sound,
            7,
            None,
            &mut fresh,
            3,
            ISND_3DBUFFER,
            &mut bank,
            0,
            0,
            &mut rig,
        ),
        0
    );
    assert!(sound.is_3d_init);
    assert_eq!(sound.buffer_3d, Some(9));
    assert_eq!(sound.base.buffer, Some(21));
    rig.query3d = None;
    let mut second = isound_3dsound_new();
    let mut other = isound_source_new();
    other.buffer = Some(20);
    assert_eq!(
        isound_3dsound_open(
            &mut second,
            8,
            None,
            &mut other,
            4,
            ISND_3DBUFFER,
            &mut bank,
            0,
            0,
            &mut rig,
        ),
        ISOUND_GENERIC
    );
    assert!(!second.is_3d_init);
    assert_eq!(second.base.buffer, Some(21));
    let mut plain = isound_3dsound_new();
    let mut third = isound_source_new();
    third.buffer = Some(20);
    assert_eq!(
        isound_3dsound_open(&mut plain, 9, None, &mut third, 5, 0, &mut bank, 0, 0, &mut rig,),
        0
    );
    assert!(plain.is_3d_init);
    assert_eq!(plain.buffer_3d, None);
}

#[test]
fn isound_3dsound_close_clears() {
    let mut rig = Rig::default();
    let mut sound = isound_3dsound_new();
    sound.is_3d_init = true;
    sound.buffer_3d = Some(12);
    sound.base.buffer = Some(11);
    let mut bank = IsoundChannelBank::default();
    assert_eq!(
        isound_3dsound_close(&mut sound, 7, None, &mut bank, 0, 0, &mut rig),
        0
    );
    assert!(!sound.is_3d_init);
    assert_eq!(sound.buffer_3d, None);
    assert_eq!(sound.base.buffer, None);
    assert_eq!(rig.released3d, vec![12]);
    assert_eq!(rig.released, vec![11]);
}

#[test]
fn isound_sound_get_source_copies() {
    let mut sound = isound_sound_new();
    assert_eq!(isound_sound_get_source(&sound), None);
    sound.source = Some(42);
    assert_eq!(isound_sound_get_source(&sound), Some(42));
}

#[test]
fn isound_driver_new_words() {
    let driver = isound_driver_new();
    assert_eq!(driver.ref_count, 1);
    assert_eq!(driver.hwnd, 0);
    assert!(!driver.has_direct_sound);
    assert_eq!(driver.volume, 0.0);
    assert_eq!(driver.create_flags, 0);
    assert!(driver.open_source_names.is_empty());
}

#[test]
fn isound_globals_new_cleared() {
    let globals = isound_globals_new();
    assert!(!globals.is_init);
    assert_eq!(globals.max_hw_channels, 0);
}

#[test]
fn isound_driver_destroy_warns_only_when_init() {
    let mut rig = Rig::default();
    let idle = isound_globals_new();
    isound_driver_destroy(&idle, &mut rig);
    assert!(!rig.dtor);
    let live = IsoundGlobals {
        is_init: true,
        max_hw_channels: 4,
    };
    isound_driver_destroy(&live, &mut rig);
    assert!(rig.dtor);
}

#[test]
fn isound_driver_is_init_copies() {
    assert!(!isound_driver_is_init(&isound_globals_new()));
    assert!(isound_driver_is_init(&IsoundGlobals {
        is_init: true,
        max_hw_channels: 0
    }));
}

#[test]
fn isound_driver_close_order() {
    let mut rig = Rig::default();
    let mut driver = isound_driver_new();
    driver.open_source_names = vec!["a.wav".to_string(), "b.wav".to_string()];
    driver.has_direct_sound = true;
    driver.has_stream_table = true;
    driver.has_stream_module = true;
    driver.has_device_listener = true;
    driver.has_eax_property_set = true;
    driver.has_eax_probe_buffer = true;
    driver.has_primary_buffer = true;
    let mut globals = IsoundGlobals {
        is_init: true,
        max_hw_channels: 8,
    };
    isound_driver_close(&mut driver, &mut globals, &mut rig);
    assert_eq!(
        rig.unreleased,
        vec!["a.wav".to_string(), "b.wav".to_string()]
    );
    assert_eq!(
        rig.close_log,
        vec![
            "streams".to_string(),
            "module".to_string(),
            "listener".to_string(),
            "eax".to_string(),
            "probe".to_string(),
            "primary".to_string(),
            "dsound".to_string(),
        ]
    );
    assert!(!globals.is_init);
    assert!(!driver.has_direct_sound);
    let mut bare = isound_driver_new();
    let mut idle = isound_globals_new();
    idle.is_init = true;
    isound_driver_close(&mut bare, &mut idle, &mut rig);
    assert!(!idle.is_init);
}

#[test]
fn isound_driver_init_buffer_words() {
    let mut rig = Rig::default();
    assert_eq!(isound_driver_init_buffer(22050, 2, 16, &mut rig), 0);
    assert_eq!(
        rig.primary,
        Some(IsoundPcmFormat {
            bits_per_sample: 16,
            channels: 2,
            samples_per_sec: 22050,
            format_tag: 1,
            block_align: 4,
            avg_bytes_per_sec: 88200,
        })
    );
    assert_eq!(isound_driver_init_buffer(22050, 1, 12, &mut rig), 0);
    assert_eq!(rig.primary.unwrap().block_align, 1);
    rig.primary_ok = false;
    assert_eq!(
        isound_driver_init_buffer(22050, 1, 8, &mut rig),
        ISOUND_INVALIDPARAMS
    );
}

#[test]
fn isound_driver_set_volume_guard_and_mark() {
    let mut driver = isound_driver_new();
    driver.volume = 1.0;
    let idle = isound_globals_new();
    let mut sounds = vec![
        IsoundVolumeMark {
            playing_logical: true,
            snd_flags: 0,
        },
        IsoundVolumeMark {
            playing_logical: false,
            snd_flags: 0,
        },
    ];
    assert_eq!(
        isound_driver_set_volume(&mut driver, &idle, &mut sounds, 0.5),
        0
    );
    assert_eq!(driver.volume, 1.0);
    assert_eq!(sounds[0].snd_flags, 0);
    let live = IsoundGlobals {
        is_init: true,
        max_hw_channels: 0,
    };
    assert_eq!(
        isound_driver_set_volume(&mut driver, &live, &mut sounds, 0.5),
        0
    );
    assert_eq!(driver.volume, 0.5);
    // Playing sounds are marked SOUNDF_VOLUME (8); idle sounds are not.
    assert_eq!(sounds[0].snd_flags, 8);
    assert_eq!(sounds[1].snd_flags, 0);
    assert_eq!(
        isound_driver_set_volume(&mut driver, &live, &mut sounds, 0.5),
        0
    );
    assert_eq!(sounds[0].snd_flags, 8);
    assert_eq!(
        isound_driver_set_volume(&mut driver, &live, &mut sounds, 0.25),
        0
    );
    assert_eq!(driver.volume, 0.25);
    assert_eq!(sounds[0].snd_flags, SOUNDF_VOLUME);
    assert_eq!(sounds[1].snd_flags, 0);
    assert_eq!(
        isound_driver_set_volume(&mut driver, &live, &mut sounds, 5.0),
        0
    );
    assert_eq!(driver.volume, 1.0);
    assert_eq!(
        isound_driver_set_volume(&mut driver, &live, &mut sounds, f32::NAN),
        0
    );
    assert_eq!(driver.volume, 1.0);
}

#[test]
fn isound_driver_get_caps_ok() {
    assert_eq!(isound_driver_get_caps(), 0);
}

#[test]
fn isound_driver_create_source_words() {
    let source = isound_driver_create_source();
    assert_eq!(source.ref_count, 1);
    assert_eq!(source.buffer, None);
}

#[test]
fn isound_driver_create_source_out_null_and_ok() {
    assert_eq!(isound_driver_create_source_out(None), ISOUND_INVALIDPARAMS);
    let mut slot = isound_source_new();
    slot.ref_count = 9;
    assert_eq!(isound_driver_create_source_out(Some(&mut slot)), 0);
    assert_eq!(slot.ref_count, 1);
}

#[test]
fn isound_driver_create_sound_words() {
    let sound = isound_driver_create_sound();
    assert_eq!(sound.ref_count, 1);
    assert_eq!(sound.freq_mult, 1.0);
}

#[test]
fn isound_driver_create_sound_out_null_and_ok() {
    assert_eq!(isound_driver_create_sound_out(None), ISOUND_INVALIDPARAMS);
    let mut slot = isound_sound_new();
    slot.volume = 9.0;
    assert_eq!(isound_driver_create_sound_out(Some(&mut slot)), 0);
    assert_eq!(slot.volume, 1.0);
}

#[test]
fn isound_driver_create_3dsound_words() {
    let sound = isound_driver_create_3dsound();
    assert!(!sound.is_3d_init);
    assert_eq!(sound.buffer_3d, None);
}

#[test]
fn isound_driver_create_3dsound_out_null_and_ok() {
    assert_eq!(isound_driver_create_3dsound_out(None), ISOUND_INVALIDPARAMS);
    let mut slot = isound_3dsound_new();
    slot.is_3d_init = true;
    assert_eq!(isound_driver_create_3dsound_out(Some(&mut slot)), 0);
    assert!(!slot.is_3d_init);
}

#[test]
fn isound_driver_create_listener_refresh_and_default() {
    let mut rig = Rig::default();
    let listener = isound_driver_create_listener(&mut rig);
    assert!(rig.refreshed);
    assert_eq!(listener.distance_factor, 1.0);
    let mut with_device = Rig::default();
    let mut params = isound_listener_new();
    params.position = [7.0, 8.0, 9.0];
    with_device.refresh_to = Some(params);
    let refreshed = isound_driver_create_listener(&mut with_device);
    assert_eq!(refreshed.position, [7.0, 8.0, 9.0]);
}

#[test]
fn isound_driver_create_listener_out_null_and_ok() {
    let mut rig = Rig::default();
    assert_eq!(
        isound_driver_create_listener_out(None, &mut rig),
        ISOUND_INVALIDPARAMS
    );
    let mut slot = isound_listener_new();
    slot.distance_factor = 9.0;
    assert_eq!(
        isound_driver_create_listener_out(Some(&mut slot), &mut rig),
        0
    );
    assert_eq!(slot.distance_factor, 1.0);
}

#[test]
fn isound_driver_repair_freq_bounds_vectors() {
    // Narrow-helper credit exception (overlay 0x7be20): this phase owns
    // its entry (sibling phases like speaker_config take none).
    assert_eq!(isound_driver_repair_freq_bounds(8000, 48000), (8000, 48000));
    assert_eq!(
        isound_driver_repair_freq_bounds(44100, 44100),
        (10000, 44100)
    );
    assert_eq!(isound_driver_repair_freq_bounds(0, 0), (10000, 44000));
    assert_eq!(
        isound_driver_repair_freq_bounds(11025, 48000),
        (10000, 48000)
    );
    assert_eq!(isound_driver_repair_freq_bounds(4000, 96000), (8000, 96000));
    // max<40000 fires the warn arm too: min resets to 10000.
    assert_eq!(
        isound_driver_repair_freq_bounds(8000, 32000),
        (10000, 44000)
    );
}

#[test]
fn isound_driver_speaker_config_priority() {
    assert_eq!(
        isound_driver_speaker_config(ISNDINIT_HEADPHONES | ISNDINIT_STEREO),
        Some(IsoundSpeakerConfig::Headphone)
    );
    assert_eq!(
        isound_driver_speaker_config(ISNDINIT_QUAD | ISNDINIT_SURROUND),
        Some(IsoundSpeakerConfig::Quad)
    );
    assert_eq!(
        isound_driver_speaker_config(ISNDINIT_SURROUND),
        Some(IsoundSpeakerConfig::Surround51)
    );
    assert_eq!(
        isound_driver_speaker_config(ISNDINIT_STEREO),
        Some(IsoundSpeakerConfig::Stereo)
    );
    assert_eq!(isound_driver_speaker_config(0), None);
    assert_eq!(IsoundSpeakerConfig::Surround51.code(), DSSPEAKER_5POINT1);
    assert_eq!(IsoundSpeakerConfig::Headphone.code(), DSSPEAKER_HEADPHONE);
}

#[test]
fn isound_driver_init_mark_fail_keeps_state() {
    let mut rig = Rig {
        dsound_ok: false,
        ..Default::default()
    };
    let mut driver = isound_driver_new();
    let mut globals = isound_globals_new();
    assert_eq!(
        isound_driver_init_mark(&mut driver, &mut globals, 3, 22050, 2, 16, 0, &mut rig),
        ISOUND_GENERIC
    );
    assert!(!globals.is_init);
    assert_eq!(driver.hwnd, 0);
    assert_eq!(rig.init_seen.len(), 1);
    rig.dsound_ok = true;
    assert_eq!(
        isound_driver_init_mark(&mut driver, &mut globals, 3, 22050, 2, 16, 0, &mut rig),
        0
    );
    assert!(globals.is_init);
    assert_eq!(driver.hwnd, 3);
    assert_eq!(driver.volume, 1.0);
}

#[test]
fn isound_driver_init_from_record_null_and_delegate() {
    let mut rig = Rig::default();
    let mut driver = isound_driver_new();
    let mut globals = isound_globals_new();
    assert_eq!(
        isound_driver_init_from_record(&mut driver, &mut globals, None, &mut rig),
        ISOUND_INVALIDPARAMS
    );
    assert!(rig.init_seen.is_empty());
    let record = IsoundInitRecord {
        hwnd: 5,
        mix_frequency: 44100,
        num_channels: 1,
        bits_per_second: 8,
        flags: ISNDINIT_STEREO,
    };
    assert_eq!(
        isound_driver_init_from_record(&mut driver, &mut globals, Some(&record), &mut rig),
        0
    );
    assert_eq!(rig.init_seen, vec!["5:44100:1:8:2048".to_string()]);
    assert!(globals.is_init);
}

#[test]
fn isound_pick_best_priority_then_volume() {
    let mut get = |sound: u64| match sound {
        1 => 0.9,
        2 => 0.2,
        3 => 0.9,
        _ => 0.0,
    };
    assert_eq!(isound_pick_best_terminated(&[], &mut get), None);
    let entry = |sound: u64, priority: u32| IsoundTerminatedEntry {
        sound,
        buffer: 0,
        priority,
        position: 0,
        stop_time: 0,
        is_loop: false,
    };
    assert_eq!(
        isound_pick_best_terminated(&[entry(1, 3)], &mut get),
        Some(0)
    );
    assert_eq!(
        isound_pick_best_terminated(&[entry(1, 3), entry(2, 5)], &mut get),
        Some(1)
    );
    assert_eq!(
        isound_pick_best_terminated(&[entry(2, 5), entry(3, 5)], &mut get),
        Some(1)
    );
    assert_eq!(
        isound_pick_best_terminated(&[entry(1, 5), entry(2, 5)], &mut get),
        Some(0)
    );
}

#[test]
fn isound_update_all_terminated_buffs_scenario() {
    let mut rig = Rig {
        clock: 1000,
        ..Default::default()
    };
    rig.playing.insert(10, false);
    rig.play_times.insert(2, 500);
    rig.play_times.insert(3, 2000);
    rig.freq_mults.insert(2, 1.0);
    rig.freq_mults.insert(3, 1.0);
    rig.volumes.insert(2, 0.2);
    rig.volumes.insert(3, 0.9);
    rig.bpms.insert(3, 1.0);
    rig.aligns.insert(3, 4);
    let mut bank = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 1,
            buffer: 10,
            priority: 1,
            is_loop: false,
            start_time: 0,
        }],
        terminated: vec![
            IsoundTerminatedEntry {
                sound: 2,
                buffer: 20,
                priority: 5,
                position: 100,
                stop_time: 50,
                is_loop: false,
            },
            IsoundTerminatedEntry {
                sound: 3,
                buffer: 30,
                priority: 5,
                position: 0,
                stop_time: 0,
                is_loop: false,
            },
        ],
    };
    isound_update_all_terminated_buffs(&mut bank, 4, true, &mut rig);
    assert_eq!(
        bank.active,
        vec![IsoundChannelEntry {
            sound: 3,
            buffer: 30,
            priority: 5,
            is_loop: false,
            start_time: 0,
        }]
    );
    assert!(bank.terminated.is_empty());
    assert_eq!(rig.set_positions, vec![(30, 996)]);
    assert_eq!(rig.resumed, vec![(30, false)]);
    let mut gated = bank.clone();
    isound_update_all_terminated_buffs(&mut gated, 0, true, &mut rig);
    assert_eq!(gated, bank);
    isound_update_all_terminated_buffs(&mut gated, 4, false, &mut rig);
    assert_eq!(gated, bank);
}
#[test]
fn isound_update_active_expiry_ignores_frequency() {
    // Native active branch compares raw DWORDs (`time - start >=
    // GetPlayTime`) with no frequency division (division applies only
    // to the terminated-forget/resume paths). play_time 1000, freq 2:
    // elapsed 600 keeps the voice (divided comparison would expire it).
    let mut rig = Rig {
        clock: 600,
        ..Default::default()
    };
    rig.playing.insert(10, true);
    rig.play_times.insert(1, 1000);
    rig.freq_mults.insert(1, 2.0);
    let mut bank = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 1,
            buffer: 10,
            priority: 1,
            is_loop: false,
            start_time: 0,
        }],
        terminated: vec![],
    };
    isound_update_all_terminated_buffs(&mut bank, 4, true, &mut rig);
    assert_eq!(bank.active.len(), 1);
    assert!(rig.stopped.is_empty());
}

#[test]
fn isound_trace_ds_error_messages() {
    assert_eq!(
        isound_trace_ds_error(IsoundDsError::PrioLevelNeeded),
        "TraceDSErrors() - DSERR_PRIORLEVELNEEDED"
    );
    assert_eq!(
        isound_trace_ds_error(IsoundDsError::BufferLost),
        "TraceDSErrors() - DSERR_BUFFERLOST"
    );
    assert_eq!(
        isound_trace_ds_error(IsoundDsError::Unsupported),
        "TraceDSErrors() - DSERR_UNSUPPORTED"
    );
}

#[test]
fn isound_sound_new_words() {
    let sound = isound_sound_new();
    assert_eq!(sound.ref_count, 1);
    assert_eq!(sound.buffer, None);
    assert_eq!(sound.source, None);
    assert_eq!(sound.flags, 0);
    assert_eq!(sound.freq_mult, 1.0);
    assert_eq!(sound.volume, 1.0);
}

#[test]
fn isound_sound_destroy_runs_close() {
    let mut rig = Rig::default();
    let mut sound = isound_sound_new();
    sound.buffer = Some(11);
    sound.source = Some(5);
    let mut attached = isound_source_new();
    attached.ref_count = 2;
    let mut bank = IsoundChannelBank::default();
    assert_eq!(
        isound_sound_destroy(
            &mut sound,
            7,
            Some(&mut attached),
            &mut bank,
            0,
            0,
            &mut rig
        ),
        0
    );
    assert_eq!(sound.buffer, None);
    assert_eq!(attached.ref_count, 1);
    assert_eq!(rig.stopped, vec![11]);
    assert_eq!(rig.released, vec![11]);
}

#[test]
fn isound_sound_release_paths() {
    let mut sound = isound_sound_new();
    assert_eq!(isound_sound_release(&mut sound), 0);
    assert_eq!(sound.ref_count, 0);
    let mut live = isound_sound_new();
    live.ref_count = 3;
    assert_eq!(isound_sound_release(&mut live), 2);
    live.ref_count = 0;
    assert_eq!(isound_sound_release(&mut live), 0);
    assert_eq!(live.ref_count, -1);
}

#[test]
fn isound_sound_open_branches() {
    let mut rig = Rig::default();
    let mut bank = IsoundChannelBank::default();
    let mut sound = isound_sound_new();
    let mut fresh = isound_source_new();
    assert_eq!(
        isound_sound_open(&mut sound, 7, None, &mut fresh, 3, 0, &mut bank, 0, 0, &mut rig,),
        ISOUND_GENERIC
    );
    assert_eq!(sound.buffer, None);
    rig.duplicate = Err(IsoundDsError::BufferLost);
    fresh.buffer = Some(20);
    assert_eq!(
        isound_sound_open(&mut sound, 7, None, &mut fresh, 3, 0, &mut bank, 0, 0, &mut rig,),
        ISOUND_GENERIC
    );
    assert_eq!(rig.traces, vec!["TraceDSErrors() - DSERR_BUFFERLOST"]);
    assert_eq!(fresh.ref_count, 1);
    rig.duplicate = Ok(21);
    assert_eq!(
        isound_sound_open(
            &mut sound, 7, None, &mut fresh, 3, ISND_LOOP, &mut bank, 0, 0, &mut rig,
        ),
        0
    );
    assert_eq!(sound.buffer, Some(21));
    assert_eq!(sound.source, Some(3));
    assert_eq!(sound.flags, ISND_LOOP);
    assert_eq!(fresh.ref_count, 2);
}

#[test]
fn isound_sound_close_effects() {
    let mut rig = Rig::default();
    let mut bank = IsoundChannelBank::default();
    let mut sound = isound_sound_new();
    sound.buffer = Some(11);
    sound.source = Some(5);
    sound.flags = ISND_LOOP;
    let mut attached = isound_source_new();
    attached.ref_count = 2;
    assert_eq!(
        isound_sound_close(
            &mut sound,
            7,
            Some(&mut attached),
            &mut bank,
            0,
            0,
            &mut rig,
        ),
        0
    );
    assert_eq!(sound.buffer, None);
    assert_eq!(sound.source, None);
    assert_eq!(attached.ref_count, 1);
    assert_eq!(rig.stopped, vec![11]);
    assert_eq!(rig.released, vec![11]);
    let mut bare = isound_sound_new();
    assert_eq!(
        isound_sound_close(&mut bare, 8, None, &mut bank, 0, 0, &mut rig),
        0
    );
    assert!(rig.stopped.len() == 1 && rig.released.len() == 1);
}
#[test]
fn isound_sound_close_erases_channels_like_stop() {
    // Native Close() calls Stop() first: under the EAX gate the closing
    // voice's active + terminated entries vanish before the release.
    let mut rig = Rig::default();
    let mut bank = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 7,
            buffer: 11,
            priority: 1,
            is_loop: false,
            start_time: 0,
        }],
        terminated: vec![IsoundTerminatedEntry {
            sound: 7,
            buffer: 12,
            priority: 1,
            position: 0,
            stop_time: 0,
            is_loop: false,
        }],
    };
    let mut sound = isound_sound_new();
    sound.buffer = Some(11);
    sound.flags = 0;
    let mut attached = isound_source_new();
    assert_eq!(
        isound_sound_close(
            &mut sound,
            7,
            Some(&mut attached),
            &mut bank,
            4,
            ISNDINIT_EAX,
            &mut rig,
        ),
        0
    );
    assert!(bank.active.is_empty());
    assert!(bank.terminated.is_empty());
    assert_eq!(rig.stopped, vec![11]);
}

#[test]
fn isound_sound_play_with_source_chains() {
    let mut rig = Rig::default();
    let mut sound = isound_sound_new();
    let mut fresh = isound_source_new();
    let mut bank = IsoundChannelBank::default();
    assert_eq!(
        isound_sound_play_with_source(
            &mut sound,
            None,
            &mut fresh,
            3,
            7,
            0,
            &mut bank,
            0,
            ISNDINIT_EAX,
            &mut rig
        ),
        ISOUND_GENERIC
    );
    fresh.buffer = Some(20);
    rig.duplicate = Ok(21);
    assert_eq!(
        isound_sound_play_with_source(
            &mut sound,
            None,
            &mut fresh,
            3,
            7,
            0,
            &mut bank,
            0,
            ISNDINIT_EAX,
            &mut rig
        ),
        0
    );
    assert_eq!(rig.play_calls, vec!["21:0:false:false".to_string()]);
}

#[test]
fn isound_sound_play_channel_paths() {
    let mut rig = Rig {
        clock: 700,
        ..Default::default()
    };
    rig.positions.insert(11, 40);
    rig.playing.insert(90, true);
    rig.volumes.insert(9, 0.1);
    let mut sound = isound_sound_new();
    assert_eq!(
        isound_sound_play(
            &mut sound,
            &mut IsoundChannelBank::default(),
            1,
            0,
            0,
            4,
            0,
            &mut rig
        ),
        ISOUND_GENERIC
    );
    sound.buffer = Some(11);
    let mut bank = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 9,
            buffer: 90,
            priority: 1,
            is_loop: false,
            start_time: 0,
        }],
        terminated: Vec::new(),
    };
    assert_eq!(
        isound_sound_play(&mut sound, &mut bank, 1, 0, 5, 1, 0, &mut rig),
        0
    );
    assert_eq!(
        bank.active,
        vec![IsoundChannelEntry {
            sound: 1,
            buffer: 11,
            priority: 5,
            is_loop: false,
            start_time: 700,
        }]
    );
    assert_eq!(bank.terminated.len(), 1);
    assert_eq!(bank.terminated[0].sound, 9);
    // Native quirk pinned: the incoming cursor (buffer 11 -> 40),
    // not the displaced voice's, is filed for the terminated entry.
    assert_eq!(bank.terminated[0].position, 40);
    assert_eq!(rig.stopped, vec![90]);
    assert_eq!(rig.set_positions, vec![(11, 0)]);
    assert_eq!(rig.play_calls.last().unwrap(), "11:5:false:false");
    let mut waiting = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 9,
            buffer: 90,
            priority: 9,
            is_loop: false,
            start_time: 0,
        }],
        terminated: Vec::new(),
    };
    rig.play_calls.clear();
    assert_eq!(
        isound_sound_play(&mut sound, &mut waiting, 1, 0, 1, 1, 0, &mut rig),
        0
    );
    assert!(rig.play_calls.is_empty());
    assert_eq!(waiting.terminated.len(), 1);
    assert_eq!(waiting.terminated[0].sound, 1);
    let mut relisted = isound_sound_new();
    relisted.buffer = Some(11);
    let mut listed = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 1,
            buffer: 11,
            priority: 2,
            is_loop: false,
            start_time: 10,
        }],
        terminated: Vec::new(),
    };
    rig.clock = 800;
    assert_eq!(
        isound_sound_play(&mut relisted, &mut listed, 1, ISND_LOOP, 7, 4, 0, &mut rig),
        0
    );
    assert_eq!(listed.active[0].priority, 7);
    assert!(listed.active[0].is_loop);
    assert_eq!(listed.active[0].start_time, 800);
    assert_eq!(rig.play_calls.last().unwrap(), "11:7:true:false");
}

#[test]
fn isound_sound_stop_gate() {
    let mut rig = Rig::default();
    let bare = isound_sound_new();
    assert_eq!(
        isound_sound_stop(
            &bare,
            1,
            &mut IsoundChannelBank::default(),
            4,
            ISNDINIT_EAX,
            &mut rig
        ),
        ISOUND_GENERIC
    );
    let mut sound = isound_sound_new();
    sound.buffer = Some(11);
    let mut bank = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 1,
            buffer: 11,
            priority: 3,
            is_loop: false,
            start_time: 0,
        }],
        terminated: vec![IsoundTerminatedEntry {
            sound: 1,
            buffer: 11,
            priority: 3,
            position: 5,
            stop_time: 6,
            is_loop: false,
        }],
    };
    assert_eq!(
        isound_sound_stop(&sound, 1, &mut bank, 4, ISNDINIT_EAX, &mut rig),
        0
    );
    assert_eq!(rig.stopped, vec![11]);
    assert!(bank.active.is_empty() && bank.terminated.is_empty());
    bank.active.push(IsoundChannelEntry {
        sound: 1,
        buffer: 11,
        priority: 3,
        is_loop: false,
        start_time: 0,
    });
    assert_eq!(isound_sound_stop(&sound, 1, &mut bank, 4, 0, &mut rig), 0);
    assert_eq!(bank.active.len(), 1);
}

#[test]
fn isound_sound_get_curr_time_vectors() {
    let mut rig = Rig::default();
    assert_eq!(isound_sound_get_curr_time(None, 1.0, &mut rig), 0);
    assert_eq!(isound_sound_get_curr_time(Some(9), 0.0, &mut rig), 0);
    rig.positions.insert(9, 250);
    assert_eq!(isound_sound_get_curr_time(Some(9), 1.0, &mut rig), 250);
}

#[test]
fn isound_sound_set_curr_time_vectors() {
    let mut rig = Rig {
        clock: 900,
        ..Default::default()
    };
    let sound = isound_sound_new();
    assert_eq!(
        isound_sound_set_curr_time(
            &sound,
            1,
            100,
            1.0,
            4,
            &mut IsoundChannelBank::default(),
            4,
            ISNDINIT_EAX,
            &mut rig
        ),
        ISOUND_GENERIC
    );
    let mut live = isound_sound_new();
    live.buffer = Some(11);
    let mut bank = IsoundChannelBank {
        active: vec![IsoundChannelEntry {
            sound: 1,
            buffer: 11,
            priority: 3,
            is_loop: false,
            start_time: 0,
        }],
        terminated: Vec::new(),
    };
    assert_eq!(
        isound_sound_set_curr_time(&live, 1, 100, 1.0, 4, &mut bank, 4, ISNDINIT_EAX, &mut rig),
        0
    );
    assert_eq!(rig.set_positions, vec![(11, 96)]);
    assert_eq!(bank.active[0].start_time, 800);
    assert_eq!(
        isound_sound_set_curr_time(&live, 1, 0, 1.0, 4, &mut bank, 4, ISNDINIT_EAX, &mut rig),
        0
    );
    assert_eq!(rig.set_positions[1], (11, 0));
}

#[test]
fn isound_sound_set_volume_db_pins() {
    let mut rig = Rig::default();
    let mut guarded = isound_sound_new();
    guarded.flags = ISND_NOVOLUME;
    guarded.buffer = Some(11);
    assert_eq!(
        isound_sound_set_volume(&mut guarded, 1.0, 0.5, &mut rig),
        ISOUND_GENERIC
    );
    // Guard-before-store like the source: NOVOLUME leaves volume alone.
    assert_eq!(guarded.volume, 1.0);
    let mut live = isound_sound_new();
    live.buffer = Some(11);
    assert_eq!(isound_sound_set_volume(&mut live, 1.0, 1.0, &mut rig), 0);
    assert_eq!(isound_sound_set_volume(&mut live, 1.0, 0.0, &mut rig), 0);
    assert_eq!(isound_sound_set_volume(&mut live, 1.0, -0.5, &mut rig), 0);
    assert_eq!(isound_sound_set_volume(&mut live, 1.0, 0.5, &mut rig), 0);
    assert_eq!(
        rig.volumes_set,
        vec![(11, 0), (11, -10000), (11, -10000), (11, -600)]
    );
    assert_eq!(
        isound_sound_set_volume(&mut live, 1.0, f32::NAN, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(rig.volumes_set.len(), 4);
}

#[test]
fn isound_sound_set_volume_log_stores_first() {
    let mut rig = Rig::default();
    let mut guarded = isound_sound_new();
    guarded.flags = ISND_NOVOLUME;
    assert_eq!(
        isound_sound_set_volume_log(&mut guarded, 1.0, 0.25, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(guarded.volume, 0.25);
    assert!(rig.volumes_set.is_empty());
    let mut live = isound_sound_new();
    live.buffer = Some(11);
    assert_eq!(
        isound_sound_set_volume_log(&mut live, 1.0, 0.25, &mut rig),
        0
    );
    assert_eq!(rig.volumes_set, vec![(11, -7500)]);
}

#[test]
fn isound_sound_set_volume_log_db_pins() {
    let mut rig = Rig::default();
    let mut live = isound_sound_new();
    live.buffer = Some(11);
    assert_eq!(
        isound_sound_set_volume_log_db(&live, 1.0, -5000, &mut rig),
        0
    );
    assert_eq!(isound_sound_set_volume_log_db(&live, 0.5, 0, &mut rig), 0);
    assert_eq!(isound_sound_set_volume_log_db(&live, 1.0, 100, &mut rig), 0);
    assert_eq!(
        isound_sound_set_volume_log_db(&live, 1.0, -20000, &mut rig),
        0
    );
    assert_eq!(
        rig.volumes_set,
        vec![(11, -5000), (11, -600), (11, 0), (11, -10000)]
    );
    let guarded = isound_sound_new();
    assert_eq!(
        isound_sound_set_volume_log_db(&guarded, 1.0, 0, &mut rig),
        ISOUND_GENERIC
    );
}

#[test]
fn isound_sound_set_frequency_pins() {
    let mut rig = Rig::default();
    let mut plain = isound_sound_new();
    plain.buffer = Some(11);
    assert_eq!(
        isound_sound_set_frequency(&mut plain, 22050, 8000, 44000, 2.0, &mut rig),
        ISOUND_GENERIC
    );
    let mut live = isound_sound_new();
    live.buffer = Some(11);
    live.flags = ISND_FREQUENCY;
    assert_eq!(
        isound_sound_set_frequency(&mut live, 22050, 8000, 44000, 2.0, &mut rig),
        0
    );
    assert_eq!(rig.freqs_set, vec![(11, 44000)]);
    assert_eq!(live.freq_mult, 44000.0f32 / 22050.0f32);
    assert_eq!(
        isound_sound_set_frequency(&mut live, 22050, 8000, 44000, 0.1, &mut rig),
        0
    );
    assert_eq!(rig.freqs_set[1], (11, 8000));
    assert_eq!(live.freq_mult, 8000.0f32 / 22050.0f32);
    assert_eq!(
        isound_sound_set_frequency(&mut live, 0, 8000, 44000, 1.0, &mut rig),
        ISOUND_GENERIC
    );
}

#[test]
fn isound_sound_set_panning_pins() {
    let mut rig = Rig::default();
    let bare = isound_sound_new();
    assert_eq!(
        isound_sound_set_panning(&bare, 0.5, &mut rig),
        ISOUND_GENERIC
    );
    let mut live = isound_sound_new();
    live.buffer = Some(11);
    assert_eq!(isound_sound_set_panning(&live, 0.0, &mut rig), 0);
    assert_eq!(isound_sound_set_panning(&live, 0.5, &mut rig), 0);
    assert_eq!(isound_sound_set_panning(&live, 2.0, &mut rig), 0);
    assert_eq!(isound_sound_set_panning(&live, 1e10, &mut rig), 0);
    assert_eq!(
        rig.pans_set,
        vec![(11, 0), (11, -600), (11, 600), (11, 10000)]
    );
    assert_eq!(
        isound_sound_set_panning(&live, -1.0, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(
        isound_sound_set_panning(&live, f32::NAN, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(rig.pans_set.len(), 4);
    let mut nopan = isound_sound_new();
    nopan.buffer = Some(11);
    nopan.flags = ISND_NOPANNING;
    assert_eq!(
        isound_sound_set_panning(&nopan, 0.5, &mut rig),
        ISOUND_GENERIC
    );
}

#[test]
fn isound_sound_is_playing_cpu_null_guard() {
    let mut rig = Rig::default();
    assert!(!isound_sound_is_playing_cpu(None, &mut rig));
    rig.playing.insert(11, true);
    assert!(isound_sound_is_playing_cpu(Some(11), &mut rig));
    rig.playing.insert(11, false);
    assert!(!isound_sound_is_playing_cpu(Some(11), &mut rig));
}

#[test]
fn isound_source_file_name_fallback() {
    let mut source = isound_source_new();
    assert_eq!(isound_source_file_name(&source), "");
    source.filename = Some("Sounds/a.wav".to_string());
    assert_eq!(isound_source_file_name(&source), "Sounds/a.wav");
}

#[test]
fn isound_source_new_zeroed() {
    let source = isound_source_new();
    assert_eq!(source.ref_count, 1);
    assert_eq!(source.filename, None);
    assert_eq!(source.data_bytes, 0);
    assert_eq!(source.bytes_per_ms, 0.0);
    assert_eq!(source.buffer, None);
}

#[test]
fn isound_source_destroy_closes() {
    let mut rig = Rig::default();
    let mut source = isound_source_new();
    source.buffer = Some(7);
    source.data_bytes = 4;
    source.bytes_per_ms = 1.0;
    isound_source_destroy(&mut source, &mut rig);
    assert_eq!(source.buffer, None);
    assert_eq!(source.data_bytes, 0);
    assert_eq!(source.bytes_per_ms, 0.0);
    assert_eq!(rig.released, vec![7]);
}

#[test]
fn isound_source_release_paths() {
    let mut source = isound_source_new();
    assert_eq!(isound_source_release(&mut source), 0);
    let mut live = isound_source_new();
    live.ref_count = 4;
    assert_eq!(isound_source_release(&mut live), 3);
    live.ref_count = 0;
    assert_eq!(isound_source_release(&mut live), 0);
    assert_eq!(live.ref_count, -1);
}

#[test]
fn isound_source_open_vectors() {
    let mut rig = Rig::default();
    let mut source = isound_source_new();
    assert_eq!(
        isound_source_open(
            &mut source,
            "a.wav",
            0,
            Some(&test_wav(1, 1000, 8, &[200; 4])),
            false,
            false,
            &mut rig
        ),
        ISOUND_NOTINITIALIZED
    );
    assert_eq!(
        isound_source_open(&mut source, "a.wav", ISND_LOOP, None, true, false, &mut rig),
        ISOUND_NOFILE
    );
    assert_eq!(source.open_flags, ISND_LOOP);
    assert_eq!(
        isound_source_open(
            &mut source,
            "a.wav",
            0,
            Some(&b"BAD!"[..]),
            true,
            false,
            &mut rig
        ),
        ISOUND_GENERIC
    );
    assert_eq!(source.channels, 0);
    let wav = test_wav(1, 1000, 8, &[200, 201, 202, 203]);
    assert_eq!(
        isound_source_open(
            &mut source,
            "a.wav",
            ISND_3DBUFFER,
            Some(&wav),
            true,
            false,
            &mut rig
        ),
        0
    );
    assert_eq!(source.channels, 1);
    assert_eq!(source.samples_per_sec, 1000);
    assert_eq!(source.data_bytes, 4);
    assert_eq!(source.bytes_per_ms, 1.0);
    assert_eq!(source.open_flags & ISND_3DBUFFER, ISND_3DBUFFER);
    assert_eq!(source.buffer, Some(7));
    assert_eq!(source.filename.as_deref(), Some("a.wav"));
    assert!(isound_source_is_open(&source));
    assert_eq!(
        rig.created_desc,
        Some(IsoundBufferDesc {
            control_3d: true,
            defer_location: true,
            software_location: false,
            buffer_bytes: 4,
            no_virtualization: true,
        })
    );
    assert_eq!(
        rig.created_format,
        Some(IsoundWaveFormat {
            format_tag: 1,
            channels: 1,
            samples_per_sec: 1000,
            avg_bytes_per_sec: 1000,
            block_align: 1,
            bits_per_sample: 8,
        })
    );
    let stereo = test_wav(2, 1000, 8, &[128; 4]);
    let mut second = isound_source_new();
    assert_eq!(
        isound_source_open(
            &mut second,
            "b.wav",
            ISND_3DBUFFER,
            Some(&stereo),
            true,
            false,
            &mut rig
        ),
        0
    );
    assert_eq!(second.open_flags & ISND_3DBUFFER, 0);
    assert!(!rig.created_desc.unwrap().control_3d);
    let mut sysmem = isound_source_new();
    assert_eq!(
        isound_source_open(
            &mut sysmem,
            "a.wav",
            0,
            Some(&wav),
            true,
            false,
            &mut Rig::default()
        ),
        0
    );
    rig.create = None;
    let mut failed = isound_source_new();
    assert_eq!(
        isound_source_open(&mut failed, "a.wav", 0, Some(&wav), true, false, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(failed.buffer, None);
    assert_eq!(failed.channels, 1);
    rig.create = Some(8);
    rig.submit_ok = false;
    let mut short = isound_source_new();
    assert_eq!(
        isound_source_open(&mut short, "a.wav", 0, Some(&wav), true, false, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(short.buffer, Some(8));
}

#[test]
fn isound_source_close_retains_name_and_flags() {
    let mut rig = Rig::default();
    let mut source = isound_source_new();
    source.buffer = Some(7);
    source.filename = Some("a.wav".to_string());
    source.open_flags = ISND_3DBUFFER;
    source.data_bytes = 4;
    isound_source_close(&mut source, &mut rig);
    assert_eq!(source.buffer, None);
    assert_eq!(source.data_bytes, 0);
    assert_eq!(source.filename.as_deref(), Some("a.wav"));
    assert_eq!(source.open_flags, ISND_3DBUFFER);
    assert_eq!(rig.released, vec![7]);
}

#[test]
fn isound_source_is_open_words() {
    let mut source = isound_source_new();
    assert!(!isound_source_is_open(&source));
    source.data_bytes = 4;
    assert!(isound_source_is_open(&source));
}

#[test]
fn isound_source_get_play_time_vectors() {
    let mut source = isound_source_new();
    assert_eq!(isound_source_get_play_time(&source), 0);
    source.data_bytes = 4;
    source.bytes_per_ms = 1.0;
    assert_eq!(isound_source_get_play_time(&source), 4);
    source.bytes_per_ms = 0.0;
    assert_eq!(isound_source_get_play_time(&source), 0);
}

#[test]
fn isound_source_get_format_copies() {
    let mut source = isound_source_new();
    source.channels = 1;
    source.bits_per_sample = 16;
    source.samples_per_sec = 22050;
    source.data_bytes = 44100;
    let mut out = IsoundSourceFormat {
        num_channels: 0,
        bytes_per_sample: 0,
        samples_per_sec: 0,
        size: 0,
    };
    assert_eq!(isound_source_get_format(&source, &mut out), 0);
    assert_eq!(
        out,
        IsoundSourceFormat {
            num_channels: 1,
            bytes_per_sample: 2,
            samples_per_sec: 22050,
            size: 44100,
        }
    );
}

#[test]
fn isound_listener_update_0x7b1b0_ok_and_generic() {
    let mut rig = Rig::default();
    let listener = isound_listener_new();
    assert_eq!(isound_listener_update(&listener, &mut rig), ISOUND_OK);
    assert_eq!(rig.param_calls, vec!["params".to_string()]);
    rig.params_ok = false;
    assert_eq!(isound_listener_update(&listener, &mut rig), ISOUND_GENERIC);
}

#[test]
fn isound_listener_commit_deferred_0x7b320_ok_and_generic() {
    let mut rig = Rig::default();
    assert_eq!(
        isound_listener_commit_deferred_settings(&mut rig),
        ISOUND_OK
    );
    assert_eq!(rig.param_calls, vec!["commit".to_string()]);
    rig.params_ok = false;
    assert_eq!(
        isound_listener_commit_deferred_settings(&mut rig),
        ISOUND_GENERIC
    );
}

#[test]
fn isound_source_lock_0x7d940_stores_first_area() {
    let mut rig = Rig::default();
    let mut source = isound_source_new();
    // Bufferless: GENERIC, out and save words untouched.
    let mut data = 0xdead;
    assert_eq!(
        isound_source_lock(&mut source, &mut data, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(data, 0xdead);
    assert_eq!((source.lock_ptr, source.lock_size), (None, 0));
    source.buffer = Some(7);
    assert_eq!(
        isound_source_lock(&mut source, &mut data, &mut rig),
        ISOUND_OK
    );
    assert_eq!(data, 0x5000);
    assert_eq!((source.lock_ptr, source.lock_size), (Some(0x5000), 128));
    // Failed submit: GENERIC, prior staging retained.
    rig.lock_area = None;
    let mut retry = 0xdead;
    assert_eq!(
        isound_source_lock(&mut source, &mut retry, &mut rig),
        ISOUND_GENERIC
    );
    assert_eq!(retry, 0xdead);
    assert_eq!((source.lock_ptr, source.lock_size), (Some(0x5000), 128));
}

#[test]
fn isound_source_unlock_0x7d980_submits_staged_area() {
    let mut rig = Rig::default();
    let plain = isound_source_new();
    // Bufferless and unstaged: GENERIC with no submit.
    assert_eq!(isound_source_unlock(&plain, &mut rig), ISOUND_GENERIC);
    let mut staged = isound_source_new();
    staged.buffer = Some(7);
    assert_eq!(isound_source_unlock(&staged, &mut rig), ISOUND_GENERIC);
    assert!(rig.unlocked.is_empty());
    let mut data = 0;
    assert_eq!(
        isound_source_lock(&mut staged, &mut data, &mut rig),
        ISOUND_OK
    );
    assert_eq!(isound_source_unlock(&staged, &mut rig), ISOUND_OK);
    assert_eq!(rig.unlocked, vec![(7, 0x5000, 128)]);
    rig.unlock_ok = false;
    assert_eq!(isound_source_unlock(&staged, &mut rig), ISOUND_GENERIC);
}

#[test]
fn isound_source_add_ref_pre_increments() {
    let mut source = isound_source_new();
    assert_eq!(isound_source_add_ref(&mut source), 2);
    assert_eq!(source.ref_count, 2);
}

#[test]
fn isound_sound_inline_getters_copy_words() {
    let mut sound = isound_sound_new();
    sound.volume = 0.25;
    sound.freq_mult = 2.0;
    assert_eq!(isound_sound_get_volume(&sound), 0.25);
    assert_eq!(isound_sound_get_frequency(&sound), 2.0);
}

#[test]
fn isound_init_hw_channels_gate_and_clamp() {
    assert_eq!(isound_init_hw_channels(20, 0), Some(20));
    assert_eq!(isound_init_hw_channels(35, 0), Some(35));
    assert_eq!(isound_init_hw_channels(36, 0), Some(30));
    assert_eq!(isound_init_hw_channels(90, 0), Some(30));
    assert_eq!(isound_init_hw_channels(20, ISNDINIT_NOHWCHANNELS), None);
}

#[test]
fn isound_unlink_source_removes_first_match() {
    let mut bank = vec![3, 5, 5, 7];
    isound_unlink_source(&mut bank, 5);
    assert_eq!(bank.len(), 3);
    assert!(bank.contains(&5));
    isound_unlink_source(&mut bank, 9);
    assert_eq!(bank.len(), 3);
    isound_unlink_source(&mut bank, 5);
    assert!(!bank.contains(&5));
}

#[test]
fn isound_source_buffer_desc_words_arms() {
    let hw_3d = isound_source_buffer_desc_words(true, true, 1024);
    assert!(hw_3d.control_3d && hw_3d.defer_location && !hw_3d.software_location);
    assert!(hw_3d.no_virtualization);
    assert_eq!(hw_3d.buffer_bytes, 1024);
    let sw = isound_source_buffer_desc_words(false, false, 512);
    assert!(!sw.control_3d && !sw.defer_location && sw.software_location);
    assert!(!sw.no_virtualization);
    assert_eq!(sw.buffer_bytes, 512);
}

#[test]
fn isound_eax_property_width_arms() {
    assert_eq!(isound_eax_property_width(EAX_LISTENER_ROOM), Some(4));
    assert_eq!(isound_eax_property_width(EAX_LISTENER_DECAYTIME), Some(4));
    assert_eq!(
        isound_eax_property_width(EAX_LISTENER_REVERBPAN),
        Some(EAX_VECTOR_BYTES)
    );
    assert_eq!(isound_eax_property_width(EAX_LISTENER_ALLPARAMETERS), None);
    assert_eq!(isound_eax_property_width(0xffff), None);
    assert_eq!(EAX_VECTOR_BYTES, 12);
}

#[test]
fn isound_source_open_flags_for_channels_stereo_rule() {
    assert_eq!(
        isound_source_open_flags_for_channels(ISND_3DBUFFER | ISND_FREQUENCY, 1),
        ISND_3DBUFFER | ISND_FREQUENCY
    );
    assert_eq!(
        isound_source_open_flags_for_channels(ISND_3DBUFFER | ISND_FREQUENCY, 2),
        ISND_FREQUENCY
    );
    assert_eq!(isound_source_open_flags_for_channels(0, 6), 0);
}

#[test]
fn isound_hw_voice_managed_gate() {
    assert!(isound_hw_voice_managed(0, 0));
    assert!(!isound_hw_voice_managed(ISNDINIT_NOHWCHANNELS, 0));
    assert!(!isound_hw_voice_managed(0, ISND_SYSMEM));
    assert!(!isound_hw_voice_managed(ISNDINIT_NOHWCHANNELS, ISND_SYSMEM));
    assert!(isound_hw_voice_managed(ISNDINIT_EAX, ISND_LOOP));
}
