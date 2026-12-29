use super::*;

struct Rig {
    init_ok: bool,
    open: Option<i32>,
    close_ok: bool,
    close_stream_ok: bool,
    play_ok: bool,
    stop_ok: bool,
    pause_ok: bool,
    resume_ok: bool,
    volume_ok: bool,
    pan_ok: bool,
    calls: Vec<String>,
    opened_name: Option<String>,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            init_ok: true,
            open: Some(7),
            close_ok: true,
            close_stream_ok: true,
            play_ok: true,
            stop_ok: true,
            pause_ok: true,
            resume_ok: true,
            volume_ok: true,
            pan_ok: true,
            calls: Vec::new(),
            opened_name: None,
        }
    }
}

impl IshowStreamBackend for Rig {
    fn stream_init(&mut self, unknown: i32) -> bool {
        self.calls.push(format!("init:{unknown}"));
        self.init_ok
    }
    fn stream_open(&mut self, unknown: i32, name: &str, unknown1: i32) -> Option<i32> {
        self.calls.push(format!("open:{unknown}:{name}:{unknown1}"));
        self.opened_name = Some(name.to_string());
        self.open
    }
    fn stream_close(&mut self, unknown: i32) -> bool {
        self.calls.push(format!("close:{unknown}"));
        self.close_ok
    }
    fn stream_close_stream(&mut self, stream: i32) -> bool {
        self.calls.push(format!("close_stream:{stream}"));
        self.close_stream_ok
    }
    fn stream_play(&mut self, stream: i32, looping: bool) -> bool {
        self.calls.push(format!("play:{stream}:{looping}"));
        self.play_ok
    }
    fn stream_stop(&mut self, stream: i32) -> bool {
        self.calls.push(format!("stop:{stream}"));
        self.stop_ok
    }
    fn stream_pause(&mut self, stream: i32) -> bool {
        self.calls.push(format!("pause:{stream}"));
        self.pause_ok
    }
    fn stream_resume(&mut self, stream: i32) -> bool {
        self.calls.push(format!("resume:{stream}"));
        self.resume_ok
    }
    fn stream_set_volume(&mut self, stream: i32, unknown: i32, volume: i32) -> bool {
        self.calls
            .push(format!("volume:{stream}:{unknown}:{volume}"));
        self.volume_ok
    }
    fn stream_set_pan(&mut self, stream: i32, unknown: i32, pan: i32) -> bool {
        self.calls.push(format!("pan:{stream}:{unknown}:{pan}"));
        self.pan_ok
    }
}

fn live_stream() -> IshowStream {
    IshowStream {
        stream: 7,
        stream_init: true,
        stream_paused: false,
        stream_done: false,
    }
}

#[test]
fn ishow_open_stream_inits_opens_and_grows_once() {
    let mut rig = Rig::default();
    let mut state = IshowStream {
        stream: -1,
        stream_init: false,
        stream_paused: true,
        stream_done: true,
    };
    let mut bank = IshowStreamBank::default();
    assert_eq!(
        ishow_open_stream(&mut state, 11, &mut bank, "music", 0, &mut rig),
        0
    );
    assert!(state.stream_init);
    assert_eq!(state.stream, 7);
    assert_eq!(bank.shows, vec![11]);
    assert_eq!(rig.opened_name.as_deref(), Some("music"));
    assert_eq!(
        ishow_open_stream(&mut state, 11, &mut bank, "music", 0, &mut rig),
        0
    );
    assert_eq!(bank.shows, vec![11]);
}

#[test]
fn ishow_open_clears_prefix_flags_and_done_is_backend_marked() {
    // Open starts with the CloseStream prefix (paused/done clear) and
    // end-of-stream stays backend-marked (no callback carrier in Open).
    let mut rig = Rig::default();
    let mut state = IshowStream {
        stream: -1,
        stream_init: false,
        stream_paused: true,
        stream_done: true,
    };
    let mut bank = IshowStreamBank::default();
    assert_eq!(
        ishow_open_stream(&mut state, 11, &mut bank, "music", 0, &mut rig),
        0
    );
    assert!(!state.stream_paused);
    assert!(!state.stream_done);
    ishow_stream_mark_done(&mut state);
    assert!(state.stream_done);
}

#[test]
fn ishow_open_stream_maps_init_and_open_errors() {
    let mut bank = IshowStreamBank::default();
    let mut state = IshowStream {
        stream: -1,
        stream_init: false,
        stream_paused: false,
        stream_done: false,
    };
    let mut failing = Rig {
        init_ok: false,
        ..Rig::default()
    };
    assert_eq!(
        ishow_open_stream(&mut state, 11, &mut bank, "music", 0, &mut failing),
        ISOUND_UNSUPPORTED
    );
    assert!(!state.stream_init);
    let mut missing = Rig {
        open: None,
        ..Rig::default()
    };
    assert_eq!(
        ishow_open_stream(&mut state, 11, &mut bank, "music", 0, &mut missing),
        ISOUND_NOFILE
    );
    assert!(state.stream_init);
}

#[test]
fn ishow_close_stream_flags_swap_remove_and_guards() {
    let mut rig = Rig::default();
    let mut state = live_stream();
    state.stream_paused = true;
    state.stream_done = true;
    let mut bank = IshowStreamBank {
        shows: vec![11, 22, 33],
    };
    ishow_close_stream(&mut state, 22, &mut bank, &mut rig);
    assert!(!state.stream_paused);
    assert!(!state.stream_done);
    // swap-remove moves the last element into the hole (C_list::erase
    // semantics), not an order-preserving erase: [11, 22, 33] -> [11, 33].
    assert_eq!(bank.shows, vec![11, 33]);
    assert_eq!(state.stream, -1);
    assert!(!state.stream_init);
    assert!(rig.calls.iter().any(|c| c == "stop:7"));
}

#[test]
fn ishow_close_stream_keeps_handle_on_close_failure() {
    let mut rig = Rig {
        close_stream_ok: false,
        ..Rig::default()
    };
    let mut state = live_stream();
    let mut bank = IshowStreamBank { shows: vec![11] };
    ishow_close_stream(&mut state, 11, &mut bank, &mut rig);
    assert!(bank.shows.is_empty());
    assert_eq!(state.stream, 7);
    assert!(state.stream_init);
}

#[test]
fn ishow_play_stream_paused_branch() {
    let mut rig = Rig::default();
    let mut paused = live_stream();
    paused.stream_paused = true;
    assert_eq!(ishow_play_stream(&mut paused, true, &mut rig), 0);
    assert!(!paused.stream_paused);
    assert!(rig.calls.iter().any(|c| c == "resume:7"));
    let mut fresh = live_stream();
    assert_eq!(ishow_play_stream(&mut fresh, true, &mut rig), 0);
    assert!(rig.calls.iter().any(|c| c == "play:7:true"));
    rig.resume_ok = false;
    let mut failing = live_stream();
    failing.stream_paused = true;
    assert_eq!(
        ishow_play_stream(&mut failing, false, &mut rig),
        ISOUND_GENERIC
    );
    assert!(!failing.stream_paused);
}

#[test]
fn ishow_stop_pause_volume_pan_forwards() {
    let mut rig = Rig::default();
    let state = live_stream();
    assert_eq!(ishow_stop_stream(&state, &mut rig), 0);
    let mut pausable = live_stream();
    assert_eq!(ishow_pause_stream(&mut pausable, &mut rig), 0);
    assert!(pausable.stream_paused);
    assert_eq!(ishow_set_stream_volume(&state, -1000, &mut rig), 0);
    assert_eq!(ishow_set_stream_pan(&state, 1000, &mut rig), 0);
    rig.stop_ok = false;
    assert_eq!(ishow_stop_stream(&state, &mut rig), ISOUND_GENERIC);
    rig.pause_ok = false;
    let mut failing = live_stream();
    assert_eq!(ishow_pause_stream(&mut failing, &mut rig), ISOUND_GENERIC);
    assert!(!failing.stream_paused);
}

#[test]
fn ishow_volume_db_hand_vectors() {
    // 1.0 -> 0 hundredths of a dB; 0.0 and sub-MRG_ZERO -> DSBVOLUME_MIN;
    // 0.5 -> (int)(ln(0.5)*866.0) = (int)(-600.265...) = -600.
    assert_eq!(ishow_volume_db(1.0), 0);
    assert_eq!(ishow_volume_db(0.0), DSBVOLUME_MIN);
    assert_eq!(ishow_volume_db(5e-9f32), DSBVOLUME_MIN);
    assert_eq!(ishow_volume_db(-1.0), DSBVOLUME_MIN);
    assert_eq!(ishow_volume_db(0.5), -600);
    // No high clamp (unlike ISND SetVolume): positive dB passes through.
    assert_eq!(ishow_volume_db(2.0), 600);
    // Strict less-than edge: exactly MRG_ZERO takes the ln arm, whose
    // cast still lands on the low clamp.
    assert_eq!(ishow_volume_db(1e-8f32), DSBVOLUME_MIN);
    assert_eq!(ishow_volume_db(1e-7f32), DSBVOLUME_MIN);
    // NaN takes the ln arm (comparison false); saturating cast gives 0
    // where native __ftol is UB (disclosed).
    assert_eq!(ishow_volume_db(f32::NAN), 0);
}

#[test]
fn ishow_is_stream_playing_negates_done() {
    let mut playing = live_stream();
    playing.stream_done = false;
    assert!(ishow_is_stream_playing(&playing));
    playing.stream_done = true;
    assert!(!ishow_is_stream_playing(&playing));
}
