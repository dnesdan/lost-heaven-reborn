// Exercise the real VM, mission model cache, particle clock and recording
// lifecycle with a small synthetic effects.tbl and a material-backed .4ds.
use super::*;
use crate::frame_transform::FrameKey;
use crate::mission_load_session::game_tick::tests::{four_ds_with_material, mesh_frame_bytes};
use crate::mission_options::{OPTION_LOW, OPTION_MEDIUM};
use crate::original_program::RuntimeFields;
use crate::session_world_fx::{build_session_world_fx, GameplayTickSummary};
use lhr_render::{WorldFxBlend, WorldFxKind};

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn effect(model: &[u8], frame: &[u8], rate: f32, burst: i32) -> Vec<u8> {
    let mut phase = [0; 18];
    phase[9] = 32; // ms
    phase[11] = 1.0f32.to_bits();
    phase[17] = 1;
    let mut params = [0; 20];
    params[8] = 1.0f32.to_bits(); // initial scale
    params[10] = 1.0f32.to_bits(); // initial opacity
    params[12] = rate.to_bits();
    params[17] = 1; // alpha blend
    params[18] = 7.0f32.to_bits(); // variant ignored by script variant zero
    params[19] = 1; // billboard
    let mut part = chunk(0x69, frame);
    part.extend(chunk(0x6a, &words(&params)));
    part.extend(chunk(0x6d, &burst.to_le_bytes()));
    part.extend(chunk(0x66, &chunk(0x6a, &words(&phase))));
    let mut effect = chunk(0x68, model);
    effect.extend(chunk(0x6e, &[0, 1])); // world direction, local position
    effect.extend(chunk(0x65, &part));
    chunk(0x64, &effect)
}

fn fixture(tag: &str) -> ScriptTestFixture {
    let fixture = ScriptTestFixture::new(tag);
    let mesh = mesh_frame_bytes(
        0,
        [0.; 3],
        b"Puff",
        &[[-1., -0.5, 0.], [1., -0.5, 0.], [0., 0.5, 0.]],
        &[[0, 1, 2]],
        None,
    );
    fixture.write(
        "Models/fx.4ds",
        &four_ds_with_material(&[mesh, dummy_frame(b"other")]),
    );
    let mut table = chunk(0x64, &[]);
    table.extend(effect(b"fx.i3d\0", b"puff\0", 62.5, 1));
    table.extend(effect(b"fx.i3d\0", b"other\0", 0.0, 1));
    table.extend(effect(b"fx.i3d\0", b"puff\0", 0.0, 1));
    table.extend(effect(b"bad.4ds\0", b"puff\0", 0.0, 1));
    table.extend(effect(b"fx.i3d\0", b"puff\0", 15.0, 0));
    for _ in 6..90 {
        table.extend(chunk(0x64, &[]));
    }
    table.extend(effect(b"fx.i3d\0", b"puff\0", 62.5, 1));
    fixture.write("tables/effects.tbl", &table);
    fixture
}

fn fields(session: &MissionLoadSession) -> &RuntimeFields {
    let world = &session.loader().unwrap().content.actors.world;
    let detector = world
        .owned_actor_references()
        .find_map(|actor| world.detector(actor).ok())
        .unwrap();
    &detector.program().unwrap().runtime().unwrap().fields
}

fn tick(session: &mut MissionLoadSession) {
    session.tick_cutscene_scene_frame(16).unwrap();
    let scripts = &session.gameplay_tick.mission_scripts;
    assert!(scripts.frontiers.is_empty(), "{:?}", scripts.frontiers);
    assert_eq!(scripts.global_init_frontier, None);
}

#[test]
fn actor_and_global_share_guids_and_stop_reads_the_live_float_in_the_same_block() {
    let fixture = fixture("particle-registers");
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_frm 2\nfindframe 1,\"prop\"\ndim_flt 4\n\
          emitparticle 1,1,2\nstopparticle 2\nemitparticle 1,1,3\n\
          stopparticle 2\nlet flt[1] = 0.875\nstopparticle 1\n\
          stopparticle -1\nstopparticle 4\ncommandblock 0\nwait 3000",
        &[(
            b"GameInitStart",
            b"commandblock 1\ndim_frm 1\nfindframe 0,\"trigger\"\nemitparticle 0,1\ncommandblock 0",
        )],
    );
    tick(&mut session);
    let floats = fields(&session).floats.as_deref().unwrap();
    assert_eq!(&floats[1..], &[0.875, 1.0, 2.0]);
    assert_eq!(session.effects.last_guid(), 2);
    assert_eq!(session.effects.active_particle_guids(), [2]);
    assert_eq!(session.effects.particle_visuals().count(), 1);
    assert_eq!(session.driver.next_emitor_id(), 3);
    close(session);
}

#[test]
fn low_skips_the_output_except_for_smoke_bomb_and_empty_or_invalid_frames_never_store() {
    let fixture = fixture("particle-options");
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_frm 2\nfindframe 0,\"prop\"\ndim_flt 3\n\
          let flt[0] = 31\nlet flt[1] = 41\nlet flt[2] = 51\n\
          emitparticle 0,1,0\nemitparticle 1,90,1\nemitparticle -1,90,1\n\
          emitparticle 2,90,1\nemitparticle 0,90,2\ncommandblock 0\n\
          commandblock 1\nemitparticle 0,1,0\nemitparticle 0,1,3\ncommandblock 0\nwait 3000",
        &[],
    );
    session.mission_options.set_particles(OPTION_LOW);
    tick(&mut session);
    assert_eq!(
        fields(&session).floats.as_deref().unwrap(),
        &[31.0, 41.0, 0.0]
    );
    assert_eq!(session.effects.active_particle_guids(), [0]);
    assert_eq!(
        session
            .gameplay_tick
            .mission_scripts
            .emitted_particles
            .len(),
        1
    );
    session.mission_options.set_particles(OPTION_MEDIUM);
    tick(&mut session);
    assert_eq!(
        fields(&session).floats.as_deref().unwrap(),
        &[1.0, 41.0, 0.0]
    );
    assert_eq!(session.effects.active_particle_guids(), [0, 1, 2]);
    close(session);
}

#[test]
fn rejected_effects_store_minus_one_without_spending_a_guid_or_reusing_a_nonvisual() {
    let fixture = fixture("particle-failures");
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"prop\"\ndim_flt 6\n\
          emitparticle 0,-1,0\nemitparticle 0,91,1\nemitparticle 0,0,2\n\
          emitparticle 0,2,3\nemitparticle 0,4,4\nemitparticle 0,1,5\n\
          stopparticle 3\ncommandblock 0\nwait 3000",
        &[],
    );
    tick(&mut session);
    assert_eq!(
        fields(&session).floats.as_deref().unwrap(),
        &[-1., -1., -1., -1., -1., 0.]
    );
    assert_eq!(session.effects.active_particle_guids(), [0]);
    // The nonvisual case reached emitter Init, the failed Open did not.
    assert_eq!(session.driver.next_emitor_id(), 2);
    close(session);
}

#[test]
fn rate_only_smoke_waits_for_the_first_interval_and_uses_the_current_source_position() {
    let fixture = fixture("particle-rate");
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"prop\"\nemitparticle 0,5\ncommandblock 0\nwait 3000",
        &[],
    );
    for _ in 0..4 {
        tick(&mut session);
        assert_eq!(session.effects.active_particle_guids(), [0]);
        assert_eq!(session.effects.particle_visuals().count(), 0);
    }
    let frame = FrameKey(fields(&session).get_frame_reg(0).unwrap().identity());
    session
        .arena
        .set_frame_position(frame, [5., 3., 7.])
        .unwrap();
    tick(&mut session);
    let positions: Vec<_> = session
        .effects
        .particle_visuals()
        .map(|(v, _)| [v.pos.x, v.pos.y, v.pos.z])
        .collect();
    assert_eq!(positions, [[5., 3., 7.]]);
    close(session);
}

#[test]
fn recycled_visual_duplicates_the_new_template_and_rejoins_the_scene() {
    use crate::game_mission_misc::{
        MsvcRng, Particle, ParticleFrame, ParticleSubpart, ParticleType, Quat, Vec3,
    };
    use std::{cell::RefCell, rc::Rc};

    let mut rng = MsvcRng::new(1);
    let mut particle = Particle::new();
    let mut kind = ParticleType::default();
    kind.subparts.push(ParticleSubpart::new());
    let mut first = ParticleFrame::new(1);
    first.has_animated_material = true;
    kind.frame = Some(Rc::new(RefCell::new(first)));
    assert!(particle.init(7, Vec3::ZERO, Vec3::ZERO, &kind, 0, &mut rng));
    assert!(particle.visual.as_ref().unwrap().material_detached);
    particle.reset();
    assert!(!particle.visual.as_ref().unwrap().linked);

    let mut next = ParticleFrame::new(2);
    let rotation = Quat::new(0.0, 0.0, 0.0, 1.0);
    next.rotation = rotation;
    kind.frame = Some(Rc::new(RefCell::new(next)));
    assert!(particle.init(8, Vec3::ZERO, Vec3::ZERO, &kind, 0, &mut rng));
    let visual = particle.visual.as_ref().unwrap();
    assert_eq!(visual.sort_group, 8);
    assert_eq!(visual.duplicated_from_frame, Some(2));
    assert_eq!(visual.rot, rotation);
    assert!(visual.linked);
    assert!(!visual.mesh_detached && !visual.material_detached);
    assert_eq!(visual.anim_current_frame, -1);
}

#[test]
fn live_model_tints_and_sizes_the_batch_and_only_new_particles_follow_a_moved_source() {
    let fixture = fixture("particle-render");
    let mut session = open(&fixture,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"prop\"\nemitparticle 0,1\ncommandblock 0\nwait 3000",
        &[]);
    let seed = session.game_inline.random_state();
    tick(&mut session);
    assert_ne!(session.game_inline.random_state(), seed);
    let frame = FrameKey(fields(&session).get_frame_reg(0).unwrap().identity());
    let summary = GameplayTickSummary {
        camera_target: [0., 0., 1.],
        ..Default::default()
    };
    let smoke = |session: &MissionLoadSession| {
        build_session_world_fx(session, &summary, 0.0)
            .quads
            .into_iter()
            .filter(|q| q.kind == WorldFxKind::Smoke)
            .collect::<Vec<_>>()
    };
    let first = smoke(&session);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].blend, WorldFxBlend::Alpha);
    assert_eq!(first[0].color, [1.; 4]);
    assert_eq!(first[0].corners[0], [-1., -0.5, 0.]);
    session
        .arena
        .set_frame_position(frame, [5., 3., 7.])
        .unwrap();
    tick(&mut session);
    let next = smoke(&session);
    assert_eq!(next.len(), 2);
    assert_eq!(next[0].corners, first[0].corners);
    assert!((next[0].color[3] - 0.5).abs() < 0.00001);
    assert_eq!(next[1].corners[0], [4., 2.5, -7.]);
    tick(&mut session);
    let last = smoke(&session);
    assert_eq!(last.len(), 2);
    assert!(last.iter().all(|q| q.corners[0] == [4., 2.5, -7.]));
    close(session);
}

#[test]
fn adjacent_bursts_expire_together_and_release_leaves_no_script_pool_or_visual() {
    let fixture = fixture("particle-expiry");
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"prop\"\nemitparticle 0,3\n\
          emitparticle 0,3\nemitparticle 0,1\ncommandblock 0\nwait 3000",
        &[],
    );
    tick(&mut session);
    assert_eq!(session.effects.active_particle_guids(), [0, 1, 2]);
    tick(&mut session);
    assert_eq!(session.effects.active_particle_guids(), [0, 1, 2]);
    tick(&mut session);
    assert_eq!(session.effects.active_particle_guids(), [2]);
    assert!(session.effects.live_mission_entries() > 1);
    session.release_script_presentation().unwrap();
    assert_eq!(session.effects.live_mission_entries(), 0);
    assert_eq!(session.effects.particle_visuals().count(), 0);
    close(session);
}

fn playing(fixture: &ScriptTestFixture) -> MissionLoadSession {
    fixture.write("records/show.rep", &recording(&[(0, b"Cue")]));
    let cue = program_record(
        b"Cue",
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"prop\"\nemitparticle 0,1\ncommandblock 0",
    );
    fixture.write(
        "diff/start.chg",
        &chunk(CT_DIFF, &chunk(CT_DIFF_PROGRAMS, &cue[6..])),
    );
    let mut session = open(
        fixture,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"trigger\"\nemitparticle 0,1\n\
          loaddifferences \"start.chg\"\nrecloadfull \"show\"\nrecwaitforend\n\
          commandblock 0\nwait 3000",
        &[],
    );
    tick(&mut session);
    assert!(session.gameplay_tick.cutscene_host.is_playing());
    assert_eq!(session.effects.active_particle_guids(), [0, 1]);
    tick(&mut session);
    assert!(session
        .effects
        .particle_visuals()
        .any(|(visual, _)| visual.sort_group == 1));
    session
}

#[test]
fn difference_cue_is_retired_at_recording_end_skip_and_full_replacement_only() {
    for ending in ["end", "skip", "replace"] {
        let fixture = fixture("particle-recording");
        let mut session = playing(&fixture);
        match ending {
            "end" => {
                for _ in 0..200 {
                    if !session.gameplay_tick.cutscene_host.is_playing() {
                        break;
                    }
                    tick(&mut session);
                }
                assert!(!session.gameplay_tick.cutscene_host.is_playing());
            }
            "skip" => session.skip_active_cutscene(),
            _ => {
                fixture.write("records/new.rep", &recording(&[]));
                assert!(session.try_start_rep_cutscene("new"));
                assert!(session.gameplay_tick.cutscene_host.is_playing());
            }
        }
        assert_eq!(session.effects.active_particle_guids(), [0], "{ending}");
        assert!(session
            .effects
            .particle_visuals()
            .all(|(visual, _)| visual.sort_group == 0));
        close(session);
    }
}

#[test]
fn recunload_in_a_recording_callback_destroys_only_its_guids_before_the_next_emit() {
    let fixture = fixture("particle-unload");
    fixture.write("records/show.rep", &recording(&[(0, b"Cue")]));
    let mut session = open(
        &fixture,
        b"commandblock 1\ndim_frm 1\nfindframe 0,\"trigger\"\nemitparticle 0,1\n\
          recloadfull \"show\"\nrecwaitforend\ncommandblock 0\nwait 3000",
        &[(
            b"Cue",
            b"commandblock 1\ndim_frm 1\ndim_flt 1\nfindframe 0,\"prop\"\n\
          emitparticle 0,1,0\nstopparticle 0\nemitparticle 0,1\nemitparticle 0,2\n\
          recunload\nemitparticle 0,1\ncommandblock 0",
        )],
    );
    tick(&mut session);
    assert!(!session.gameplay_tick.cutscene_host.is_playing());
    assert_eq!(session.effects.active_particle_guids(), [0, 3]);
    tick(&mut session);
    assert!(session
        .effects
        .particle_visuals()
        .any(|(visual, _)| visual.sort_group == 4));
    close(session);
}
