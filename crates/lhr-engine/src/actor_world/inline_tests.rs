use super::*;
use crate::frame_lookup::{FrameLifetime, FrameLookupError, FrameView};
use crate::script_lookup;
use crate::script_scheduler::ControlState;

fn control() -> ControlState {
    use crate::named_script::ResetState;
    use crate::script_scheduler::{
        Program, ProgramBackend, SchedulerBackend, ScriptEffects, StartupCommand,
    };
    struct NoEffects;
    impl ScriptEffects for NoEffects {
        type Error = std::convert::Infallible;
        fn execute(
            &mut self,
            _: StartupCommand,
            _: &mut ControlState,
            _: &mut ResetState,
            _: i32,
        ) -> Result<(), Self::Error> {
            panic!("declaration must not execute effects")
        }
    }
    let mut control = ControlState::new(0, 0x3f).unwrap();
    let program = Program::from_source("dim_act 1").unwrap();
    let mut state = ResetState {
        program_counter: 0,
        short_stack_begin: 0,
        short_stack_end: 0,
        field_44: 0,
        continuation: 1,
    };
    ProgramBackend {
        program: &program,
        control: &mut control,
        effects: &mut NoEffects,
    }
    .dispatch(&mut state, 0)
    .unwrap();
    control
}
fn seed() -> BaseActorSeed {
    BaseActorSeed {
        word_0e: 0xabcd,
        actor_id: 0x12345678,
        state_1c: 0x87654321,
        bytes_21_5f: [0x21; 63],
        bytes_64_65: [0x65; 2],
        byte_67: 0x67,
        release_frame: 0x6c,
        bytes_6d_6f: [0x6f; 3],
    }
}
fn backing(capacity: usize) -> SourceBacking {
    SourceBacking {
        storage: (capacity != 0).then_some(ActorStorageId(10)),
        capacity,
    }
}
fn world() -> ActorWorld {
    ActorWorld::new(0, 0, backing(8), backing(8), backing(8)).unwrap()
}
#[derive(Debug, PartialEq, Eq)]
enum Event {
    Allocate(ActorSource, u32, usize, u32),
    Free(ActorSource, Option<ActorStorageId>, usize),
    AllocateActor(u32),
    Data(FrameReferenceId),
    Clear(FrameReferenceId, Option<FrameReferenceId>),
    Find(FrameReferenceId, Vec<u8>, u32, u32, u32),
    Enable(FrameReferenceId, u32, u32),
    ReleaseFrame(FrameReferenceId, u32, usize),
    FreeActor(u32, u32, usize),
}
#[derive(Default)]
struct Effects {
    events: Vec<Event>,
    fail: Option<&'static str>,
    fail_source: Option<ActorSource>,
    actor: Option<ActorReferenceId>,
    userdata: Option<FrameActorData>,
    child: Option<FrameReferenceId>,
    replace_after_e: Option<Option<FrameReferenceId>>,
    allocated: u32,
}
impl ActorCollectionBackend for Effects {
    fn allocate_collection(
        &mut self,
        world: &ActorWorld,
        source: ActorSource,
        bytes: u32,
    ) -> Result<ActorStorageId, String> {
        self.events.push(Event::Allocate(
            source,
            bytes,
            world.source(ActorSource::Primary).len(),
            world.actor_count,
        ));
        if self.fail == Some("allocate") && self.fail_source.is_none_or(|s| s == source) {
            return Err("unavailable".into());
        }
        self.allocated += 1;
        Ok(ActorStorageId(100 + self.allocated))
    }
    fn free_collection(
        &mut self,
        world: &ActorWorld,
        source: ActorSource,
        old: Option<ActorStorageId>,
    ) -> Result<(), String> {
        self.events.push(Event::Free(
            source,
            old,
            world.source(ActorSource::Primary).len(),
        ));
        if self.fail == Some("free_collection") {
            return Err("unavailable".into());
        }
        Ok(())
    }
}
impl ActorAllocationBackend for Effects {
    fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
        self.events.push(Event::AllocateActor(bytes));
        if self.fail == Some("allocate_actor") {
            return Err("unavailable".into());
        }
        if self.fail == Some("null_actor") {
            return Ok(None);
        }
        Ok(Some((42, seed())))
    }
}
impl ActorFrameBackend for Effects {
    fn actor_data(
        &mut self,
        _: &mut ActorWorld,
        frame: FrameReferenceId,
    ) -> Result<FrameActorData, String> {
        self.events.push(Event::Data(frame));
        Ok(self.userdata.unwrap_or(FrameActorData::Null))
    }
    fn clear_actor_data(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
    ) -> Result<(), String> {
        self.events.push(Event::Clear(
            frame,
            world.state(self.actor.unwrap()).unwrap().frame,
        ));
        self.userdata = Some(FrameActorData::Null);
        Ok(())
    }
    fn find_child(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
        name: &[u8],
        flags: u32,
    ) -> Result<Option<FrameReferenceId>, String> {
        let actor = self.actor.unwrap();
        self.events.push(Event::Find(
            frame,
            name.to_vec(),
            flags,
            world.state(actor).unwrap().state_1c,
            world.state(actor).unwrap().actor_id,
        ));
        if name == b"targetE" {
            if let Some(replacement) = self.replace_after_e {
                *world.actor_frame_mut(actor).unwrap() = replacement;
            }
        }
        if self.fail == Some("find") {
            return Err("unavailable".into());
        }
        Ok(self.child)
    }
    fn set_child_enabled(
        &mut self,
        world: &mut ActorWorld,
        child: FrameReferenceId,
        enabled: u32,
    ) -> Result<(), String> {
        self.events.push(Event::Enable(
            child,
            enabled,
            world.state(self.actor.unwrap()).unwrap().state_1c,
        ));
        if self.fail == Some("enable") {
            return Err("unavailable".into());
        }
        Ok(())
    }
    fn release_frame(
        &mut self,
        world: &mut ActorWorld,
        frame: FrameReferenceId,
    ) -> Result<(), String> {
        self.events.push(Event::ReleaseFrame(
            frame,
            world.actor_count,
            world.source(ActorSource::Static).len(),
        ));
        if self.fail == Some("release") {
            return Err("unavailable".into());
        }
        Ok(())
    }
}
impl ActorDeallocationBackend for Effects {
    fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String> {
        self.events.push(Event::FreeActor(
            identity,
            world.actor_count,
            world.source(ActorSource::Static).len(),
        ));
        if self.fail == Some("free_actor") {
            return Err("unavailable".into());
        }
        Ok(())
    }
}
fn actor(world: &mut ActorWorld, effects: &mut Effects, id: u32) -> ActorReferenceId {
    world.construct_base(id, seed(), effects).unwrap()
}
#[test]
fn constructor_preserves_every_unwritten_seed_field_and_wraps_count() {
    let mut w = world();
    let mut e = Effects::default();
    w.actor_count = u32::MAX;
    let a = actor(&mut w, &mut e, 1);
    let s = w.state(a).unwrap();
    assert_eq!(s.vtable, ActorVtable::Base);
    assert_eq!(
        (
            s.flags,
            s.user_data.clone(),
            s.references,
            s.word_10,
            s.word_14
        ),
        (0, ActorUserData::Null, 1, 1, 1)
    );
    assert_eq!((s.byte_20, s.word_60, s.byte_66, s.frame), (0, 0, 0, None));
    assert_eq!(
        BaseActorSeed {
            word_0e: s.word_0e,
            actor_id: s.actor_id,
            state_1c: s.state_1c,
            bytes_21_5f: s.bytes_21_5f,
            bytes_64_65: s.bytes_64_65,
            byte_67: s.byte_67,
            release_frame: s.release_frame,
            bytes_6d_6f: s.bytes_6d_6f
        },
        seed()
    );
    assert_eq!(w.actor_count, 0);
    assert_eq!(w.source(ActorSource::Static), &[Some(a)]);
}
#[test]
fn base_accessors_rva_7af20_7afb0_7aff0_47220_91d0_round_trip() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    // GAME 0x47af20 C_actor::GetSubtype reads the 0x14 word.
    assert_eq!(w.state(a).unwrap().subtype(), 1);
    // GAME 0x47afb0 C_actor::GetFrame reads the 0x68 link, None here.
    assert_eq!(w.state(a).unwrap().frame_id(), None);
    // GAME 0x47aff0 C_actor::SetUnknown65 stores the 0x65 byte.
    w.state_mut(a).unwrap().set_unknown65(true);
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65, 1]);
    w.state_mut(a).unwrap().set_unknown65(false);
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65, 0]);
    // GAME 0x547220 C_actor::SetFromMission marks the mission-file byte.
    assert_eq!(w.state(a).unwrap().byte_66, 0);
    w.state_mut(a).unwrap().set_from_mission();
    assert_eq!(w.state(a).unwrap().byte_66, 1);
    // GAME 0x4091d0 C_actor::Release decrements with 16-bit wrap and
    // returns the post-decrement count (delete-this stays with release).
    w.state_mut(a).unwrap().references = 3;
    assert_eq!(w.state_mut(a).unwrap().release_one(), 2);
    assert_eq!(w.state_mut(a).unwrap().release_one(), 1);
    assert_eq!(w.state_mut(a).unwrap().release_one(), 0);
    w.state_mut(a).unwrap().references = 0;
    assert_eq!(w.state_mut(a).unwrap().release_one(), u16::MAX);
}
#[test]
fn base_liveness_latches_rva_7afd0_4a9990_start_clear_and_round_trip() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    // GAME 0x47afd0 C_actor::GetAlive / GAME 0x4a9990 C_actor::GetRendered.
    assert!(!w.state(a).unwrap().alive());
    assert!(!w.state(a).unwrap().rendered());
    w.state_mut(a).unwrap().set_alive(true);
    w.state_mut(a).unwrap().set_rendered(true);
    assert!(w.state(a).unwrap().alive());
    assert!(w.state(a).unwrap().rendered());
    w.state_mut(a).unwrap().set_alive(false);
    w.state_mut(a).unwrap().set_rendered(false);
    assert!(!w.state(a).unwrap().alive());
    assert!(!w.state(a).unwrap().rendered());
}
#[test]
fn global_actor_count_rva_7b000_tracks_static_membership() {
    let mut w = world();
    let mut e = Effects::default();
    // GAME 0x47b000 C_actor::GetGlobalActors count projection.
    assert_eq!(w.global_actor_count(), 0);
    let a = actor(&mut w, &mut e, 1);
    assert_eq!(w.global_actor_count(), 1);
    // Null and duplicate registrations are no-ops like the native guards.
    w.add_actor_to_global(None, &mut e).unwrap();
    w.add_actor_to_global(Some(a), &mut e).unwrap();
    assert_eq!(w.global_actor_count(), 1);
    w.del_actor_from_global(Some(a));
    assert_eq!(w.global_actor_count(), 0);
    w.del_actor_from_global(None);
    assert_eq!(w.global_actor_count(), 0);
}
#[test]
fn growth_effects_observe_old_headers_and_primary_commits_before_active() {
    let mut w = ActorWorld::new(0, 0, backing(0), backing(0), backing(0)).unwrap();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    assert_eq!(
        e.events,
        [
            Event::Allocate(ActorSource::Static, 4, 0, 1),
            Event::Free(ActorSource::Static, None, 0)
        ]
    );
    e.events.clear();
    w.add_actor(Some(a), true, &mut e).unwrap();
    assert_eq!(
        e.events,
        [
            Event::Allocate(ActorSource::Primary, 4, 0, 1),
            Event::Free(ActorSource::Primary, None, 0),
            Event::Allocate(ActorSource::Active, 4, 1, 1),
            Event::Free(ActorSource::Active, None, 1)
        ]
    );
    assert_eq!(w.backing(ActorSource::Active).capacity, 1);
    let b = actor(&mut w, &mut e, 2);
    let c = actor(&mut w, &mut e, 3);
    assert_eq!(w.backing(ActorSource::Static).capacity, 4);
    assert_ne!(b, c);
}
#[test]
fn active_allocation_failure_preserves_committed_primary() {
    let mut w = ActorWorld::new(0, 0, backing(1), backing(1), backing(0)).unwrap();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    e.fail = Some("allocate");
    e.fail_source = Some(ActorSource::Active);
    assert!(w.add_actor(Some(a), true, &mut e).is_err());
    assert_eq!(w.source(ActorSource::Primary), &[Some(a)]);
    assert!(w.source(ActorSource::Active).is_empty());
    e.fail = None;
    w.add_actor(Some(a), true, &mut e).unwrap();
    assert!(w.source(ActorSource::Active).is_empty());
}
#[test]
fn failed_free_retains_uncommitted_backing_and_interrupted_constructor() {
    let mut w = ActorWorld::new(0, 0, backing(0), backing(0), backing(0)).unwrap();
    let mut e = Effects {
        fail: Some("free_collection"),
        ..Effects::default()
    };
    let error = w.construct_base(1, seed(), &mut e).unwrap_err();
    let a = error.actor.unwrap();
    assert_eq!(w.phase(a), Ok(ActorPhase::Constructing));
    assert_eq!(w.actor_count, 1);
    assert!(w.source(ActorSource::Static).is_empty());
    assert_eq!(w.backing(ActorSource::Static), backing(0));
    assert_eq!(w.pending_backing(ActorSource::Static).unwrap().capacity, 1);
    assert_eq!(
        w.add_actor_to_global(Some(a), &mut e),
        Err(ActorWorldError::IncompleteGrowth(ActorSource::Static))
    );
    assert!(matches!(
        w.destroy_base(a, &mut e),
        Err(ActorWorldError::Busy(_))
    ));
}
#[test]
fn duplicate_primary_does_not_promote_active_and_sources_erase_differently() {
    let mut w = world();
    let mut e = Effects::default();
    let aa: Vec<_> = (1..=4).map(|id| actor(&mut w, &mut e, id)).collect();
    for a in &aa {
        w.add_actor(Some(*a), false, &mut e).unwrap();
    }
    w.add_actor(Some(aa[0]), true, &mut e).unwrap();
    assert!(w.source(ActorSource::Active).is_empty());
    w.del_actor_from_global(Some(aa[1]));
    assert!(w.unload_actor(Some(aa[1])));
    assert_eq!(
        w.source(ActorSource::Static),
        &[Some(aa[0]), Some(aa[3]), Some(aa[2])]
    );
    assert_eq!(
        w.source(ActorSource::Primary),
        &[Some(aa[0]), Some(aa[2]), Some(aa[3])]
    );
}
#[test]
fn null_static_add_is_skipped_and_active_only_unload_returns_false() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    w.add_actor_to_global(None, &mut e).unwrap();
    w.active.values.extend([Some(a), None, Some(a)]);
    assert!(!w.unload_actor(Some(a)));
    assert_eq!(w.source(ActorSource::Active), &[Some(a), None]);
    w.add_actor(None, false, &mut e).unwrap();
    assert_eq!(w.source(ActorSource::Primary), &[None]);
    assert!(w.unload_actor(None));
    assert_eq!(w.source(ActorSource::Active), &[Some(a)]);
}
#[test]
fn init_rejects_null_or_conflicting_owner_without_state_changes() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let b = actor(&mut w, &mut e, 2);
    e.actor = Some(a);
    let frame = FrameLifetime::for_existing(1);
    let old = w.state(a).unwrap().clone();
    assert_eq!(w.init(a, None, &mut e), Ok(false));
    assert!(e.events.is_empty());
    e.userdata = Some(FrameActorData::Present(Some(b)));
    assert_eq!(w.init(a, Some(frame.reference()), &mut e), Ok(false));
    assert_eq!(w.state(a).unwrap(), &old);
    assert_eq!(w.attachment_counter, 0);
}
#[test]
fn init_accepts_present_null_owner_and_reloads_frame_between_child_callbacks() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let f = FrameLifetime::for_existing(1);
    let replacement = FrameLifetime::for_existing(2);
    let child = FrameLifetime::for_existing(3);
    e.actor = Some(a);
    e.userdata = Some(FrameActorData::Present(None));
    e.child = Some(child.reference());
    e.replace_after_e = Some(Some(replacement.reference()));
    w.attachment_counter = u32::MAX;
    assert_eq!(w.init(a, Some(f.reference()), &mut e), Ok(true));
    assert_eq!(
        e.events,
        [
            Event::Data(f.reference()),
            Event::Clear(f.reference(), Some(f.reference())),
            Event::Find(f.reference(), b"targetE".to_vec(), 0x40, seed().state_1c, 0),
            Event::Enable(child.reference(), 0, seed().state_1c),
            Event::Find(
                replacement.reference(),
                b"targetN".to_vec(),
                0x40,
                seed().state_1c,
                0
            ),
            Event::Enable(child.reference(), 0, seed().state_1c)
        ]
    );
    let s = w.state(a).unwrap();
    assert_eq!((s.actor_id, s.state_1c, s.release_frame), (0, 0, 0));
    assert_eq!(s.frame, Some(replacement.reference()));
}
#[test]
fn callback_failure_preserves_attachment_prefix_and_no_completed_lifecycle() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let f = FrameLifetime::for_existing(1);
    e.actor = Some(a);
    e.child = Some(f.reference());
    e.fail = Some("enable");
    assert!(w.init(a, Some(f.reference()), &mut e).is_err());
    let s = w.state(a).unwrap();
    assert_eq!(
        (s.frame, s.actor_id, s.release_frame, s.state_1c),
        (Some(f.reference()), 1, 0, seed().state_1c)
    );
    assert_eq!(w.phase(a), Ok(ActorPhase::InitializationInterrupted));
    assert_eq!(e.events.len(), 4);
}
#[test]
fn null_frame_after_first_callback_is_explicit_error_before_second_native_call() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let f = FrameLifetime::for_existing(1);
    e.actor = Some(a);
    e.replace_after_e = Some(None);
    assert_eq!(
        w.init(a, Some(f.reference()), &mut e),
        Err(ActorWorldError::MissingAttachedFrame)
    );
    assert_eq!(w.state(a).unwrap().state_1c, seed().state_1c);
    assert_eq!(w.phase(a), Ok(ActorPhase::InitializationInterrupted));
}
#[test]
fn destructor_removes_first_manager_matches_in_order_and_keeps_other_sources() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let b = actor(&mut w, &mut e, 2);
    w.add_actor(Some(a), true, &mut e).unwrap();
    w.players[0] = Some(a);
    w.state_mut(a).unwrap().flags = 0x35;
    w.manager.first = vec![b, a, b];
    w.manager.second = vec![a, b];
    w.manager.associations = vec![
        ActorAssociation::OpaqueLegacy {
            prefix: [1; 80],
            actor: Some(b),
            tail: 1,
        },
        ActorAssociation::OpaqueLegacy {
            prefix: [2; 80],
            actor: Some(a),
            tail: 2,
        },
        ActorAssociation::OpaqueLegacy {
            prefix: [3; 80],
            actor: Some(a),
            tail: 3,
        },
    ];
    w.destroy_base(a, &mut e).unwrap();
    assert_eq!(w.manager.first, [b, b]);
    assert_eq!(w.manager.second, [a, b]);
    assert_eq!(
        w.manager
            .associations
            .iter()
            .map(|r| match r {
                ActorAssociation::OpaqueLegacy { tail, .. } => *tail,
                _ => panic!("opaque fixture"),
            })
            .collect::<Vec<_>>(),
        [1, 3]
    );
    assert!(
        matches!(&w.manager.associations[1], ActorAssociation::OpaqueLegacy { prefix, .. } if *prefix == [3; 80])
    );
    assert_eq!(w.source(ActorSource::Primary), &[Some(a)]);
    assert_eq!(w.players[0], Some(a));
    assert_eq!(w.source(ActorSource::Static), &[Some(b)]);
    assert!(w.state(a).is_err());
    assert!(e.events.is_empty());
    assert_eq!(
        w.manager.remove_association(b, true),
        Err(ActorWorldError::UnsupportedManagerFlag)
    );
}
#[test]
fn failed_frame_release_preserves_destruction_prefix_and_prevents_double_decrement() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let f = FrameLifetime::for_existing(1);
    w.state_mut(a).unwrap().frame = Some(f.reference());
    w.state_mut(a).unwrap().flags = 0x31;
    w.state_mut(a).unwrap().vtable = ActorVtable::Opaque(8);
    assert_eq!(
        w.destroy_base(a, &mut e),
        Err(ActorWorldError::UnsupportedVtable)
    );
    w.manager.first.push(a);
    w.actor_count = 0;
    e.fail = Some("release");
    assert!(w.destroy_base_inner(a, &mut e).is_err());
    assert_eq!(e.events, [Event::ReleaseFrame(f.reference(), u32::MAX, 1)]);
    assert_eq!(w.state(a).unwrap().flags, 0x21);
    assert_eq!(w.state(a).unwrap().vtable, ActorVtable::Base);
    assert_eq!(w.phase(a), Ok(ActorPhase::DestructionInterrupted));
    assert!(w.manager.first.is_empty());
    assert_eq!(w.source(ActorSource::Static), &[Some(a)]);
    assert_eq!(w.destroy_base(a, &mut e), Err(ActorWorldError::Busy(a)));
    assert_eq!(w.actor_count, u32::MAX);
}
#[test]
fn base_attachment_clears_conditional_release_and_deleting_wrapper_uses_bit_zero() {
    for flag in [0, 1, 2, 3] {
        let mut w = world();
        let mut e = Effects::default();
        let a = actor(&mut w, &mut e, 1);
        let f = FrameLifetime::for_existing(1);
        e.actor = Some(a);
        w.init(a, Some(f.reference()), &mut e).unwrap();
        e.events.clear();
        w.delete_base(a, flag, &mut e).unwrap();
        assert_eq!(
            e.events,
            if flag & 1 != 0 {
                vec![Event::FreeActor(1, 0, 0)]
            } else {
                vec![]
            }
        );
    }
}
#[test]
fn release_word_wraps_and_free_failure_does_not_revive_destroyed_actor() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    w.state_mut(a).unwrap().references = 0;
    w.release(a, &mut e).unwrap();
    assert_eq!(w.state(a).unwrap().references, u16::MAX);
    assert_eq!(w.actor_count, 1);
    w.state_mut(a).unwrap().references = 1;
    e.fail = Some("free_actor");
    assert!(w.release(a, &mut e).is_err());
    assert!(w.state(a).is_err());
    assert_eq!(w.actor_count, 0);
    assert!(w.source(ActorSource::Static).is_empty());
}
struct Frames(Vec<(FrameLifetime, Vec<u8>)>);
impl FrameLookupBackend for Frames {
    fn default_c_locale(&self) -> bool {
        true
    }
    fn frame(&self, f: FrameReferenceId) -> Result<FrameView<'_>, FrameLookupError> {
        let (_, name) = self
            .0
            .iter()
            .find(|(lease, _)| lease.reference() == f)
            .ok_or(FrameLookupError::StaleFrame(f))?;
        Ok(FrameView {
            name: Some(name),
            child: None,
            next: None,
        })
    }
}
#[derive(Default)]
struct Diagnostic {
    replacement: Option<ActorReferenceId>,
    remove: Option<ActorReferenceId>,
    fail: bool,
    calls: usize,
}
impl ActorWorldDiagnosticBackend for Diagnostic {
    fn message_beep(
        &mut self,
        w: &mut ActorWorld,
        owner: &mut Option<ActorReferenceId>,
        arg: i32,
    ) -> Result<(), LookupError> {
        assert_eq!(arg, -1);
        self.calls += 1;
        *owner = self.replacement;
        if let Some(a) = self.remove {
            w.unload_actor(Some(a));
        }
        if self.fail {
            return Err(LookupError::Backend("beep unavailable".into()));
        }
        Ok(())
    }
}
fn lookup<'a>(
    w: &'a mut ActorWorld,
    frames: &'a Frames,
    d: &'a mut Diagnostic,
) -> ActorWorldLookup<'a> {
    ActorWorldLookup {
        world: w,
        owner: None,
        frames,
        scene: None,
        diagnostic: d,
        diagnostic_default_c_locale: true,
    }
}
#[test]
fn source_membership_preserves_identity_and_actual_death_rejects_reused_raw_identity() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 7);
    w.add_actor(Some(a), true, &mut e).unwrap();
    w.players[1] = Some(a);
    w.unload_actor(Some(a));
    let frames = Frames(vec![]);
    let mut d = Diagnostic::default();
    assert_eq!(lookup(&mut w, &frames, &mut d).actor_frame(a), Ok(None));
    w.destroy_base(a, &mut e).unwrap();
    let replacement = actor(&mut w, &mut e, 7);
    assert_ne!(a, replacement);
    let l = lookup(&mut w, &frames, &mut d);
    assert_eq!(l.actor_frame(a), Err(LookupError::StaleActor(a)));
    assert_eq!(l.actor_frame(replacement), Ok(None));
    assert_eq!(l.players().unwrap()[1], Some(a));
}
#[test]
fn owned_lookup_observes_diagnostic_owner_and_collection_mutations() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let b = actor(&mut w, &mut e, 2);
    let frames = Frames(vec![(
        FrameLifetime::for_existing(1),
        b"chcipnuti chlapka".to_vec(),
    )]);
    w.state_mut(a).unwrap().frame = Some(frames.0[0].0.reference());
    w.add_actor(Some(a), true, &mut e).unwrap();
    let mut d = Diagnostic {
        replacement: Some(b),
        remove: Some(a),
        ..Diagnostic::default()
    };
    let mut c = control();
    c.set_actor_reference(0, Some(a)).unwrap();
    {
        let mut l = lookup(&mut w, &frames, &mut d);
        l.owner = Some(a);
        script_lookup::find_actor(&mut c, &mut l, 0, b"").unwrap();
    }
    assert_eq!(c.actor_references()[0], Some(b));
    assert_eq!(d.calls, 1);
    assert!(w.source(ActorSource::Primary).is_empty());
}
#[test]
fn diagnostic_failure_keeps_callback_mutations_but_preserves_script_slot() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let b = actor(&mut w, &mut e, 2);
    let frames = Frames(vec![(
        FrameLifetime::for_existing(1),
        b"CHCIPNUTI CHLAPKA".to_vec(),
    )]);
    w.state_mut(a).unwrap().frame = Some(frames.0[0].0.reference());
    w.add_actor(Some(a), true, &mut e).unwrap();
    let mut d = Diagnostic {
        replacement: Some(b),
        remove: Some(a),
        fail: true,
        calls: 0,
    };
    let mut c = control();
    c.set_actor_reference(0, Some(a)).unwrap();
    {
        let mut l = lookup(&mut w, &frames, &mut d);
        l.owner = Some(a);
        assert!(script_lookup::find_actor(&mut c, &mut l, 0, b"").is_err());
        assert_eq!(l.owner, Some(b));
    }
    assert_eq!(c.actor_references()[0], Some(a));
    assert!(w.source(ActorSource::Primary).is_empty());
}
#[test]
fn incomplete_actor_cannot_be_presented_as_live_lookup_result() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let f = FrameLifetime::for_existing(1);
    w.state_mut(a).unwrap().frame = Some(f.reference());
    e.fail = Some("release");
    assert!(w.destroy_base(a, &mut e).is_err());
    let mut d = Diagnostic::default();
    let frames = Frames(vec![]);
    assert!(matches!(
        lookup(&mut w, &frames, &mut d).actor_frame(a),
        Err(LookupError::Backend(_))
    ));
}
#[test]
fn factory_kind_one_uses_real_base_constructor_and_rejects_unsupported_kinds() {
    let mut w = world();
    let mut e = Effects::default();
    let a = w.create_actor(1, &mut e).unwrap().unwrap();
    assert_eq!(a.identity(), 42);
    assert_eq!(e.events, [Event::AllocateActor(0x70)]);
    assert_eq!(w.state(a).unwrap().vtable, ActorVtable::Base);
    assert_eq!(w.state(a).unwrap().frame, None);
    assert!(w.source(ActorSource::Primary).is_empty());

    // Kind 9 is now a real derived `C_dyn_object` class.
    let mut w2 = world();
    let mut e2 = Effects::default();
    let dyn_actor = w2.create_actor(9, &mut e2).unwrap().unwrap();
    assert_eq!(w2.state(dyn_actor).unwrap().vtable, ActorVtable::DynObject);
    assert_eq!(w2.state(dyn_actor).unwrap().actor_type(), 9);
    assert!(w2.dyn_object(dyn_actor).is_ok());
}
#[test]
fn factory_native_null_results_are_distinct_from_unsupported_kind_and_host_error() {
    let mut w = world();
    let mut e = Effects::default();
    for kind in [0, 39, u32::MAX] {
        assert_eq!(w.create_actor(kind, &mut e), Ok(None));
    }
    assert!(e.events.is_empty());
    e.fail = Some("null_actor");
    assert_eq!(w.create_actor(1, &mut e), Ok(None));
    assert_eq!(w.actor_count, 0);
    assert!(w.source(ActorSource::Static).is_empty());
    e.fail = Some("allocate_actor");
    assert!(w.create_actor(1, &mut e).is_err());
    assert_eq!(w.actor_count, 0);
}
#[test]
fn factory_classifies_every_switch_value_and_default_without_default_effects() {
    let named = [
        1, 2, 4, 5, 6, 8, 9, 10, 12, 18, 20, 21, 22, 23, 24, 25, 27, 28, 29, 30, 31, 32, 33, 34,
        35, 36, 38,
    ];
    for kind in (0..=39).chain([0x8000_0000, u32::MAX]) {
        let mut w = world();
        let mut effects = Effects::default();
        let result = w.create_actor(kind, &mut effects);
        if !named.contains(&kind) {
            assert_eq!(result, Ok(None), "default kind {kind}");
            assert!(effects.events.is_empty());
            assert_eq!(w.actor_count, 0);
            for source in [
                ActorSource::Static,
                ActorSource::Primary,
                ActorSource::Active,
            ] {
                assert!(w.source(source).is_empty());
            }
        } else {
            // Every named switch case is now constructed (either via base-backed
            // allocation or its explicit derived allocator boundary).
            assert_ne!(result, Ok(None), "named kind {kind}");
        }
    }
}
#[test]
fn permissive_original_data_admits_all_ten_remaining_actor_kinds_with_zero_leaks() {
    struct DerivedBackend {
        next_id: u32,
        allocated_sizes: Vec<u32>,
        freed_ids: Vec<u32>,
        model_frame: bool,
    }
    impl DerivedBackend {
        fn alloc(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.allocated_sizes.push(bytes);
            self.next_id += 1;
            Ok(Some((self.next_id, seed())))
        }
    }
    impl ActorAllocationBackend for DerivedBackend {
        fn allocate_actor(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_dyn_object(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_bottle(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_dog(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_airplane(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_seagull(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_turnout(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_scatter(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_wagon(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_irenka(&mut self, bytes: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
        fn allocate_public_physics(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed)>, String> {
            self.alloc(bytes)
        }
    }
    impl ActorCollectionBackend for DerivedBackend {
        fn allocate_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: u32,
        ) -> Result<ActorStorageId, String> {
            panic!("source preallocated")
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            _: Option<ActorStorageId>,
        ) -> Result<(), String> {
            panic!("source preallocated")
        }
    }
    impl ActorFrameBackend for DerivedBackend {
        fn frame_is_model(
            &mut self,
            _: &mut ActorWorld,
            _: FrameReferenceId,
        ) -> Result<bool, String> {
            Ok(self.model_frame)
        }
        fn actor_data(
            &mut self,
            _: &mut ActorWorld,
            _: FrameReferenceId,
        ) -> Result<FrameActorData, String> {
            Ok(FrameActorData::Null)
        }
        fn clear_actor_data(
            &mut self,
            _: &mut ActorWorld,
            _: FrameReferenceId,
        ) -> Result<(), String> {
            Ok(())
        }
        fn find_child(
            &mut self,
            _: &mut ActorWorld,
            _: FrameReferenceId,
            _: &[u8],
            _: u32,
        ) -> Result<Option<FrameReferenceId>, String> {
            Ok(None)
        }
        fn set_child_enabled(
            &mut self,
            _: &mut ActorWorld,
            _: FrameReferenceId,
            _: u32,
        ) -> Result<(), String> {
            Ok(())
        }
        fn release_frame(&mut self, _: &mut ActorWorld, _: FrameReferenceId) -> Result<(), String> {
            Ok(())
        }
    }
    impl ActorDeallocationBackend for DerivedBackend {
        fn free_actor(&mut self, _: &ActorWorld, identity: u32) -> Result<(), String> {
            self.freed_ids.push(identity);
            Ok(())
        }
    }

    // Strict mode now constructs all 10 graduated classes with real derived vtables & exact native sizes.
    let mut w = ActorWorld::new(0, 0, backing(16), backing(16), backing(16)).unwrap();
    assert!(!w.permissive_original_data());

    let mut backend = DerivedBackend {
        next_id: 100,
        allocated_sizes: Vec::new(),
        freed_ids: Vec::new(),
        model_frame: true,
    };
    let expected = [
        (9, ActorVtable::DynObject, DYN_OBJECT_NATIVE_SIZE),
        (10, ActorVtable::Bottle, BOTTLE_NATIVE_SIZE),
        (21, ActorVtable::Dog, DOG_NATIVE_SIZE),
        (22, ActorVtable::Airplane, AIRPLANE_NATIVE_SIZE),
        (23, ActorVtable::Seagull, SEAGULL_NATIVE_SIZE),
        (24, ActorVtable::Turnout, TURNOUT_NATIVE_SIZE),
        (29, ActorVtable::Scatter, SCATTER_NATIVE_SIZE),
        (30, ActorVtable::Wagon, WAGON_NATIVE_SIZE),
        (31, ActorVtable::Irenka, IRENKA_NATIVE_SIZE),
        (32, ActorVtable::PublicPhysics, PUBLIC_PHYSICS_NATIVE_SIZE),
    ];
    let mut created = Vec::new();
    for (idx, &(kind, vtable, _)) in expected.iter().enumerate() {
        let actor = w.create_actor(kind, &mut backend).unwrap().unwrap();
        let state = w.state(actor).unwrap();
        assert_eq!(state.vtable, vtable);
        assert_eq!(state.actor_type(), kind);
        let frame_life = FrameLifetime::for_existing(500 + idx as u32);
        let frame = frame_life.reference();
        assert!(w.init(actor, Some(frame), &mut backend).unwrap());
        w.mark_scene_loaded(actor).unwrap();
        w.add_actor(Some(actor), false, &mut backend).unwrap();
        assert_eq!(w.state(actor).unwrap().frame, Some(frame));
        assert_eq!(w.state(actor).unwrap().byte_66, 1);
        created.push((kind, actor, frame_life));
    }

    // Kinds 9 (`C_dyn_object`) and 29 (`C_scatter`) must reject non-Model frames.
    backend.model_frame = false;
    let bad_frame = FrameLifetime::for_existing(999);
    for reject_kind in [9u32, 29u32] {
        let rejected = w.create_actor(reject_kind, &mut backend).unwrap().unwrap();
        assert!(!w
            .init(rejected, Some(bad_frame.reference()), &mut backend)
            .unwrap());
        if reject_kind == 9 {
            let mut f = DerivedBackend {
                next_id: 0,
                allocated_sizes: Vec::new(),
                freed_ids: Vec::new(),
                model_frame: false,
            };
            assert_eq!(
                w.release_dyn_object(rejected, &mut f, &mut backend)
                    .unwrap(),
                0
            );
        } else {
            let mut f = DerivedBackend {
                next_id: 0,
                allocated_sizes: Vec::new(),
                freed_ids: Vec::new(),
                model_frame: false,
            };
            assert_eq!(
                w.release_scatter(rejected, &mut f, &mut backend).unwrap(),
                0
            );
        }
    }
    backend.model_frame = true;

    assert_eq!(
        &backend.allocated_sizes[..10],
        expected.map(|(_, _, sz)| sz).as_slice()
    );
    assert_eq!(w.actor_count, 10);
    assert_eq!(w.source(ActorSource::Primary).len(), 10);
    assert_eq!(w.source(ActorSource::Static).len(), 10);

    let mut frame_sink = DerivedBackend {
        next_id: 0,
        allocated_sizes: Vec::new(),
        freed_ids: Vec::new(),
        model_frame: true,
    };
    for (kind, actor, _frame_life) in created.into_iter().rev() {
        w.unload_actor(Some(actor));
        let remaining = match kind {
            9 => w
                .release_dyn_object(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            10 => w
                .release_bottle(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            21 => w.release_dog(actor, &mut frame_sink, &mut backend).unwrap(),
            22 => w
                .release_airplane(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            23 => w
                .release_seagull(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            24 => w
                .release_turnout(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            29 => w
                .release_scatter(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            30 => w
                .release_wagon(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            31 => w
                .release_irenka(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            32 => w
                .release_public_physics_actor(actor, &mut frame_sink, &mut backend)
                .unwrap(),
            _ => unreachable!(),
        };
        assert_eq!(remaining, 0);
        assert_eq!(w.inspect(actor).unwrap().0, ActorPhase::Dead);
    }

    assert_eq!(w.actor_count, 0);
    assert!(w.source(ActorSource::Static).is_empty());
    assert!(w.source(ActorSource::Primary).is_empty());
    assert!(w.source(ActorSource::Active).is_empty());
    assert!(w.owned_actor_references().next().is_none());
    assert_eq!(backend.freed_ids.len(), 12);
}
fn detector_seed() -> DetectorSeed {
    DetectorSeed {
        program: ProgramSeed {
            address_high_byte: 0xff,
            padding_0d: [1; 3],
            words_1c_2c: [2; 5],
            padding_31: [3; 3],
            word_40: 4,
            bytes_64: [5; 4],
        },
        bytes_d8_ef: [0xa5; 24],
        word_f4: 0x12345678,
        bytes_105_107: [0x63; 3],
        bytes_118_127: [0x72; 16],
    }
}
#[derive(Default)]
struct ProgramEffects {
    next: u64,
    frees: Vec<(crate::original_program::ProgramBuffer, Option<u64>)>,
    actor_frees: Vec<u32>,
    fail_free: bool,
}
impl ProgramBackend for ProgramEffects {
    fn allocate(
        &mut self,
        _: &CProgram,
        _: crate::original_program::ProgramBuffer,
        _: u32,
    ) -> Result<crate::original_program::ProgramAllocation, String> {
        self.next += 1;
        Ok(crate::original_program::ProgramAllocation(self.next))
    }
    fn free(
        &mut self,
        _: &CProgram,
        b: crate::original_program::ProgramBuffer,
        a: Option<crate::original_program::ProgramAllocation>,
    ) -> Result<(), String> {
        self.frees.push((b, a.map(|a| a.0)));
        if self.fail_free {
            Err("unavailable free".into())
        } else {
            Ok(())
        }
    }
}
impl ActorDeallocationBackend for ProgramEffects {
    fn free_actor(&mut self, world: &ActorWorld, identity: u32) -> Result<(), String> {
        assert_eq!(world.actor_count, 0);
        self.actor_frees.push(identity);
        Ok(())
    }
}
fn detector_payload(source: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xff, 0x12, 0x34, 0x56, 0x78, 0xfe];
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&(source.len() as u32).to_le_bytes());
    bytes.extend_from_slice(source);
    bytes
}
#[test]
fn detector_owns_real_frame_init_payload_replacement_and_release() {
    use crate::actor_frames::{FrameUserData, ModelActorFrames};
    use crate::frame_lookup::ModelFrameLookup;
    use crate::model_loading::{tests::frame, MaterializedModel};
    use crate::original_program::{ProgramPhase, ProgramSliceReader};
    let mut source = frame(6, None, [0.; 3]);
    source.name_bytes = b"actual.full.frame".to_vec();
    let mut model = MaterializedModel::from_parsed(std::sync::Arc::new(lhr_assets::Model {
        materials: vec![],
        frames: vec![source],
    }))
    .unwrap();
    let key = model.source_frame_keys()[0];
    let frame_ref = ModelFrameLookup::borrow(model.arena(), true)
        .reference(key)
        .unwrap();
    let record = model.arena_mut().create_actor_data_record(None).unwrap();
    model
        .arena_mut()
        .set_user_data(key, FrameUserData::ActorRecord(record))
        .unwrap();
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(0x12ffffc0, seed(), detector_seed(), &mut e)
        .unwrap();
    let d = w.detector(a).unwrap();
    assert_eq!(d.program().unwrap().seed().address_high_byte, 0x13);
    assert_eq!(d.bytes_d8_ef, [0xa5; 24]);
    assert_eq!(
        (d.word_f0, d.words_f8_100, d.byte_104, d.words_108_114),
        (0, [0; 3], 0, [0; 4])
    );
    assert_eq!(d.program().unwrap().owner(), None);
    assert!(w
        .init(
            a,
            Some(frame_ref),
            &mut ModelActorFrames::borrow(model.arena_mut(), true)
        )
        .unwrap());
    assert_eq!(w.detector(a).unwrap().program().unwrap().owner(), Some(a));
    assert_eq!(w.detector(a).unwrap().data_d8(), 0);
    assert_eq!(model.arena().user_data(key), Ok(FrameUserData::Null));
    let mut p = ProgramEffects::default();
    let replacement = ProgramReplacement {
        mission: Some(b"mission".to_vec()),
        name: None,
        frame: Some(b"ACTUAL.FULL.FRAME".to_vec()),
        source: Some(b"replacement\0ignored".to_vec()),
    };
    w.load_detector_data(
        a,
        &mut ProgramSliceReader::new(&detector_payload(b"uncompiled source")),
        &[replacement],
        Some(b"real\\mission"),
        &ModelFrameLookup::borrow(model.arena(), true),
        &mut p,
    )
    .unwrap();
    let d = w.detector(a).unwrap();
    assert_eq!(d.data_d8(), 0x78563412);
    assert_eq!(
        d.program().unwrap().source().unwrap().c_bytes(),
        Some(&b"replacement"[..])
    );
    assert_eq!(d.program().unwrap().phase(), ProgramPhase::Source);
    assert_eq!(model.arena().actor_data_record(record), Ok(None));
    assert_eq!(
        w.release_detector(
            a,
            &mut ModelActorFrames::borrow(model.arena_mut(), true),
            &mut p
        ),
        Ok(0)
    );
    assert_eq!(w.inspect(a).unwrap().0, ActorPhase::Dead);
    assert_eq!(
        w.inspect_detector(a).unwrap().program().unwrap().phase(),
        ProgramPhase::Dead
    );
    assert_eq!(p.actor_frees, [a.identity()]);
    assert!(w.source(ActorSource::Static).is_empty());
    assert!(model.arena().frame(key).is_ok());
}
#[test]
fn detector_base_bypass_and_failed_source_free_cannot_retire_actor() {
    use crate::original_program::ProgramSliceReader;
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    assert_eq!(w.state_mut(a), Err(ActorWorldError::UnsupportedVtable));
    // Even a corrupted tag cannot change the actual storage owner.
    let i = w.index(a).unwrap();
    w.actors[i].state.vtable = ActorVtable::Base;
    assert_eq!(
        w.destroy_base(a, &mut e),
        Err(ActorWorldError::UnsupportedVtable)
    );
    assert_eq!(
        w.release(a, &mut e),
        Err(ActorWorldError::UnsupportedVtable)
    );
    assert_eq!(w.state(a).unwrap().references, 1);
    let mut p = ProgramEffects::default();
    w.load_detector_data(
        a,
        &mut ProgramSliceReader::new(&detector_payload(b"source")),
        &[],
        None,
        &Frames(vec![]),
        &mut p,
    )
    .unwrap();
    p.fail_free = true;
    assert!(w.destroy_detector(a, &mut e, &mut p).is_err());
    assert_eq!(w.phase(a), Ok(ActorPhase::DestructionInterrupted));
    assert_eq!(w.actor_count, 1);
    assert_eq!(w.source(ActorSource::Static), &[Some(a)]);
    assert!(matches!(
        w.destroy_detector(a, &mut e, &mut p),
        Err(ActorWorldError::Busy(_))
    ));
    assert_eq!(p.frees.len(), 1);
}
#[test]
fn interrupted_detector_load_keeps_rawfield_and_can_dispose_owned_prefix() {
    use crate::original_program::ProgramSliceReader;
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    let mut p = ProgramEffects::default();
    let bytes = detector_payload(b"code");
    assert!(w
        .load_detector_data(
            a,
            &mut ProgramSliceReader::new(&bytes[..bytes.len() - 1]),
            &[],
            None,
            &Frames(vec![]),
            &mut p
        )
        .is_err());
    assert_eq!(w.phase(a), Ok(ActorPhase::LoadingInterrupted));
    assert_eq!(w.detector(a).unwrap().data_d8(), 0x78563412);
    assert!(
        !w.detector(a)
            .unwrap()
            .program()
            .unwrap()
            .source()
            .unwrap()
            .complete
    );
    w.destroy_detector(a, &mut e, &mut p).unwrap();
    assert_eq!(w.actor_count, 0);
}
#[test]
fn detector_factory_registers_base_before_derived_construction() {
    struct Factory;
    impl ActorAllocationBackend for Factory {
        fn allocate_actor(&mut self, _: u32) -> Result<Option<(u32, BaseActorSeed)>, String> {
            panic!("kind5")
        }
        fn allocate_detector(
            &mut self,
            bytes: u32,
        ) -> Result<Option<(u32, BaseActorSeed, DetectorSeed)>, String> {
            assert_eq!(bytes, 0x128);
            Ok(Some((0x10203040, seed(), detector_seed())))
        }
    }
    impl ActorCollectionBackend for Factory {
        fn allocate_collection(
            &mut self,
            world: &ActorWorld,
            source: ActorSource,
            bytes: u32,
        ) -> Result<ActorStorageId, String> {
            assert_eq!(
                (source, bytes, world.actor_count),
                (ActorSource::Static, 4, 1)
            );
            let actor = &world.actors[0];
            assert_eq!(actor.phase, ActorPhase::Constructing);
            assert_eq!(actor.state.vtable, ActorVtable::Base);
            assert_eq!(actor.state.word_10, 1);
            assert!(actor.detector.is_none());
            Ok(ActorStorageId(33))
        }
        fn free_collection(
            &mut self,
            _: &ActorWorld,
            _: ActorSource,
            old: Option<ActorStorageId>,
        ) -> Result<(), String> {
            assert_eq!(old, None);
            Ok(())
        }
    }
    let mut w = ActorWorld::new(0, 0, backing(0), backing(0), backing(0)).unwrap();
    let a = w.create_actor(5, &mut Factory).unwrap().unwrap();
    assert_eq!(w.state(a).unwrap().vtable, ActorVtable::Detector);
    assert_eq!(w.state(a).unwrap().word_10, 5);
    assert_eq!(w.detector(a).unwrap().program().unwrap().owner(), None);
}
#[test]
fn detector_signal_starts_as_its_seed_byte_and_round_trips_with_actor_byte_clear() {
    // Hand-derived vectors from the evidenced bodies via mafia-re
    // game/actors/C_detector.h:60-71: GetSignal (GAME 0x47b750) returns the
    // +0xdc bit; SetSignal (GAME 0x47b760) clears C_actor+0x65, then stores
    // the +0xdc bit. The seed presets both +0x64/+0x65 to 0x65 and
    // +0xdc to 0xa5, which the ctor (GAME 0x432880) leaves.
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    assert!(w.detector(a).unwrap().signal);
    assert!(w.detector(a).unwrap().get_signal());
    assert_eq!(w.detector_signal(a), Ok(true));
    w.set_detector_signal(a, false).unwrap();
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65, 0]);
    w.base_state_mut_for_test(a).bytes_64_65 = [0x65; 2];
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65; 2]);
    w.set_detector_signal(a, true).unwrap();
    assert!(w.detector(a).unwrap().signal);
    assert!(w.detector(a).unwrap().get_signal());
    assert_eq!(w.detector_signal(a), Ok(true));
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65, 0]);
    w.set_detector_signal(a, false).unwrap();
    assert!(!w.detector(a).unwrap().signal);
    assert!(!w.detector(a).unwrap().get_signal());
    assert_eq!(w.detector_signal(a), Ok(false));
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65, 0]);
}
#[test]
fn detector_init_zeroes_human_types_mask() {
    // GAME 0x432990 C_detector::Init (C_detector.cpp:24-30): the
    // human_types mask (+0xd8) to zero. The C_actor::Init gate and
    // the actor=self assignment stay with the base owner.
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    assert_eq!(w.detector_human_types(a), Ok(0xa5a5a5a5));
    w.init_detector(a).unwrap();
    assert_eq!(w.detector_human_types(a), Ok(0));
}
#[test]
fn detector_signal_rejects_non_detector_owner() {
    let mut w = world();
    let mut e = Effects::default();
    let a = w.construct_base(7, seed(), &mut e).unwrap();
    assert_eq!(w.detector_signal(a), Err(ActorWorldError::NotDetector));
    assert_eq!(
        w.set_detector_signal(a, true),
        Err(ActorWorldError::NotDetector)
    );
    // The rejected store must not touch base bytes.
    assert_eq!(w.state(a).unwrap().bytes_64_65, [0x65; 2]);
}
#[test]
fn detector_savegame_size_rva_32c10_sums_actor_program_and_record() {
    // GAME 0x432c10 (RVA 0x32c10), mafia-re game/actors/C_detector.cpp:106-110.
    assert_eq!(DETECTOR_SAVE_GAME_GET_SIZE_ENTRY, 0x432c10);
    assert_eq!(DETECTOR_SAVEGAME_RECORD_SIZE, 12);
    assert_eq!(detector_savegame_size(0, 0), Some(12));
    assert_eq!(detector_savegame_size(13, 39), Some(64));
    assert_eq!(detector_savegame_size(-1, 10), None);
    assert_eq!(detector_savegame_size(10, -1), None);
    assert_eq!(detector_savegame_size(i32::MAX, 0), None);
    assert_eq!(detector_savegame_size(i32::MAX - 11, 0), None);
    assert_eq!(detector_savegame_size(i32::MAX - 12, 0), Some(i32::MAX));
    assert_eq!(detector_savegame_size(i32::MAX - 20, 9), None);
}
#[test]
fn detector_savegame_save_rva_32c30_and_load_rva_32ca0_round_trip_and_order() {
    // GAME 0x432c30 (SaveGameSave) and 0x432ca0 (SaveGameLoad),
    // mafia-re game/actors/C_detector.cpp:113-159.
    assert_eq!(DETECTOR_SAVE_GAME_SAVE_ENTRY, 0x432c30);
    assert_eq!(DETECTOR_SAVE_GAME_LOAD_ENTRY, 0x432ca0);
    struct SaveMock {
        actor_ok: bool,
        program_ok: bool,
        events: Vec<&'static str>,
    }
    impl DetectorSaveGameSaveBackend for SaveMock {
        fn actor_save_game_save(&mut self, out: &mut Vec<u8>) -> bool {
            self.events.push("actor_save");
            out.extend_from_slice(&[0xaa, 0xbb]);
            self.actor_ok
        }
        fn program_save_game_save(&mut self, out: &mut Vec<u8>) -> bool {
            self.events.push("program_save");
            out.extend_from_slice(&[0xcc, 0xdd, 0xee]);
            self.program_ok
        }
    }
    struct LoadMock {
        actor_ok: bool,
        program_ok: bool,
        events: Vec<String>,
    }
    impl DetectorSaveGameLoadBackend for LoadMock {
        fn del_using_object(&mut self) {
            self.events.push("del_uo".into());
        }
        fn erase_colls(&mut self) {
            self.events.push("erase_colls".into());
        }
        fn actor_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool {
            self.events.push("actor_load".into());
            if !self.actor_ok || *cursor + 2 > buf.len() {
                return false;
            }
            *cursor += 2;
            true
        }
        fn program_save_game_load(&mut self, buf: &[u8], cursor: &mut usize) -> bool {
            self.events.push("program_load".into());
            if !self.program_ok || *cursor + 3 > buf.len() {
                return false;
            }
            *cursor += 3;
            true
        }
        fn clear_actor_not_saved(&mut self) {
            self.events.push("clear_not_saved".into());
        }
        fn create_colls(&mut self, dynamic: bool) {
            self.events.push(format!("create_colls({dynamic})"));
        }
        fn set_act_state(&mut self, state: u32) {
            self.events.push(format!("set_act_state({state})"));
        }
        fn create_uo(&mut self, action: i32, in_sector: bool) {
            self.events.push(format!("create_uo({action},{in_sector})"));
        }
    }

    let record = DetectorSaveRecord {
        human_types: 0x1234_5678,
        signal: true,
        wait_for_use: true,
        wait_for_hit: true,
        action: 2014,
    };
    let mut buf = vec![0x99];
    let mut save_mock = SaveMock {
        actor_ok: true,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(detector_savegame_save(&record, &mut buf, &mut save_mock));
    assert_eq!(save_mock.events, vec!["actor_save", "program_save"]);
    // 1 prefix + 2 actor + 3 program + 12 detector = 18 bytes.
    assert_eq!(buf.len(), 1 + 2 + 3 + DETECTOR_SAVEGAME_RECORD_SIZE);
    assert_eq!(buf[0], 0x99);
    assert_eq!(buf[6], DETECTOR_SAVEGAME_VERSION);
    assert_eq!(&buf[7..11], &0x1234_5678i32.to_le_bytes());
    assert_eq!(buf[11], 1);
    assert_eq!(buf[12], 1);
    assert_eq!(buf[13], 1);
    assert_eq!(&buf[14..18], &2014i32.to_le_bytes());

    // Round-trip load starting after prefix byte.
    let mut loaded = DetectorSaveRecord::default();
    let mut cursor = 1usize;
    let mut load_mock = LoadMock {
        actor_ok: true,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(detector_savegame_load(
        &mut loaded,
        &buf,
        &mut cursor,
        &mut load_mock
    ));
    assert_eq!(loaded, record);
    assert_eq!(cursor, buf.len());
    assert_eq!(
        load_mock.events,
        vec![
            "del_uo",
            "erase_colls",
            "actor_load",
            "program_load",
            "clear_not_saved",
            "create_colls(false)",
            "set_act_state(1)",
            "create_uo(2014,true)",
        ]
    );

    // When signal/wait_for_hit/wait_for_use are all false, no post-load
    // hooks fire.
    let quiet = DetectorSaveRecord {
        human_types: -7,
        signal: false,
        wait_for_use: false,
        wait_for_hit: false,
        action: 0,
    };
    let mut quiet_buf = Vec::new();
    let mut quiet_save = SaveMock {
        actor_ok: true,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(detector_savegame_save(
        &quiet,
        &mut quiet_buf,
        &mut quiet_save
    ));
    let mut quiet_loaded = record;
    let mut quiet_cursor = 0usize;
    let mut quiet_load = LoadMock {
        actor_ok: true,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(detector_savegame_load(
        &mut quiet_loaded,
        &quiet_buf,
        &mut quiet_cursor,
        &mut quiet_load
    ));
    assert_eq!(quiet_loaded, quiet);
    assert_eq!(
        quiet_load.events,
        vec!["del_uo", "erase_colls", "actor_load", "program_load"]
    );

    // Save short-circuits & rolls back out on actor or program failure.
    let mut rollback = vec![0x55];
    let mut fail_actor = SaveMock {
        actor_ok: false,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(!detector_savegame_save(
        &record,
        &mut rollback,
        &mut fail_actor
    ));
    assert_eq!(rollback, vec![0x55]);
    assert_eq!(fail_actor.events, vec!["actor_save"]);
    let mut fail_program = SaveMock {
        actor_ok: true,
        program_ok: false,
        events: Vec::new(),
    };
    assert!(!detector_savegame_save(
        &record,
        &mut rollback,
        &mut fail_program
    ));
    assert_eq!(rollback, vec![0x55]);
    assert_eq!(fail_program.events, vec!["actor_save", "program_save"]);

    // Load rejects bad version, truncation, cursor overflow, and base
    // failures — always running del_uo + erase_colls first.
    let mut bad_ver = buf.clone();
    bad_ver[6] = 2;
    let mut bad_cursor = 1usize;
    let mut bad_loaded = quiet;
    let mut bad_mock = LoadMock {
        actor_ok: true,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(!detector_savegame_load(
        &mut bad_loaded,
        &bad_ver,
        &mut bad_cursor,
        &mut bad_mock
    ));
    assert_eq!(bad_loaded, quiet);
    assert_eq!(bad_cursor, 6);
    assert_eq!(
        bad_mock.events,
        vec!["del_uo", "erase_colls", "actor_load", "program_load"]
    );

    let mut trunc_cursor = 1usize;
    let mut trunc_mock = LoadMock {
        actor_ok: true,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(!detector_savegame_load(
        &mut bad_loaded,
        &buf[..buf.len() - 1],
        &mut trunc_cursor,
        &mut trunc_mock
    ));
    assert_eq!(trunc_cursor, 6);

    let mut ovf_cursor = usize::MAX;
    let mut ovf_mock = LoadMock {
        actor_ok: false,
        program_ok: true,
        events: Vec::new(),
    };
    assert!(!detector_savegame_load(
        &mut bad_loaded,
        &buf,
        &mut ovf_cursor,
        &mut ovf_mock
    ));
    assert_eq!(ovf_mock.events, vec!["del_uo", "erase_colls", "actor_load"]);

    // DetectorState save_record / apply_save_record live storage check.
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(11, seed(), detector_seed(), &mut e)
        .unwrap();
    let i = w.index(a).unwrap();
    w.actors[i]
        .detector
        .as_mut()
        .unwrap()
        .apply_save_record(&record);
    assert_eq!(w.detector(a).unwrap().save_record(), record);
    assert_eq!(w.detector(a).unwrap().words_108_114[1], 2014);
}
#[test]
fn use_detector_rva_33c60_clears_wait_reactivates_and_advances_script() {
    // GAME 0x433c60 (RVA 0x33c60), mafia-re game/actors/C_detector.cpp:380-389.
    assert_eq!(DETECTOR_USE_ENTRY, 0x433c60);
    assert_eq!(CMD_DETECTOR_WAITFORUSE, 32);
    struct UseMock {
        opcode: Option<u32>,
        events: Vec<String>,
    }
    impl DetectorUseBackend for UseMock {
        fn set_act_state(&mut self, state: u32) {
            self.events.push(format!("set_act_state({state})"));
        }
        fn del_using_object(&mut self) {
            self.events.push("del_uo".into());
        }
        fn current_command_opcode(&self) -> Option<u32> {
            self.opcode
        }
        fn next_command(&mut self) {
            self.events.push("next_command".into());
        }
    }

    // Not waiting -> early return with zero side effects.
    let mut waiting = false;
    let mut idle_mock = UseMock {
        opcode: Some(CMD_DETECTOR_WAITFORUSE),
        events: Vec::new(),
    };
    assert!(!use_detector(&mut waiting, &mut idle_mock));
    assert!(!waiting);
    assert!(idle_mock.events.is_empty());

    // Waiting on CMD_DETECTOR_WAITFORUSE -> clears latch, ACTSTATE_ACTIVE,
    // DelObject, NextCommand.
    let mut waiting = true;
    let mut wait_mock = UseMock {
        opcode: Some(CMD_DETECTOR_WAITFORUSE),
        events: Vec::new(),
    };
    assert!(use_detector(&mut waiting, &mut wait_mock));
    assert!(!waiting);
    assert_eq!(
        wait_mock.events,
        vec!["set_act_state(0)", "del_uo", "next_command"]
    );

    // Waiting on a different opcode or past script end -> no NextCommand.
    for opcode in [Some(10), None] {
        let mut waiting = true;
        let mut other_mock = UseMock {
            opcode,
            events: Vec::new(),
        };
        assert!(use_detector(&mut waiting, &mut other_mock));
        assert!(!waiting);
        assert_eq!(other_mock.events, vec!["set_act_state(0)", "del_uo"]);
    }
}
#[test]
fn detector_process_owners_default_clear_and_round_trip() {
    use crate::script_lookup::DetectorCollisionFlags;
    // Hand-derived vectors from mafia-re game/actors/C_detector.h:73-84:
    // +0xd8 carries the LoadData human-type mask, +0xde/+0xdf the
    // collision-arm latches. The fixture seed presets bytes_d8_ef to 0xa5;
    // the ctor leaves the latches, so they start set.
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    assert_eq!(w.detector_human_types(a), Ok(0xa5a5a5a5));
    assert!(w.detector(a).unwrap().wait_for_hit);
    assert!(w.detector(a).unwrap().dyn_colls);
    assert_eq!(
        w.detector_collision_flags(a),
        Ok(DetectorCollisionFlags {
            wait_for_hit: true,
            dyn_colls: true,
        })
    );
    w.set_detector_collision_flags(
        a,
        DetectorCollisionFlags {
            wait_for_hit: false,
            dyn_colls: false,
        },
    )
    .unwrap();
    assert!(!w.detector(a).unwrap().wait_for_hit);
    w.set_detector_collision_flags(
        a,
        DetectorCollisionFlags {
            wait_for_hit: true,
            dyn_colls: true,
        },
    )
    .unwrap();
    assert!(w.detector(a).unwrap().wait_for_hit);
    assert!(w.detector(a).unwrap().dyn_colls);
    // The rejected stores must not touch base bytes.
    let b = w.construct_base(7, seed(), &mut e).unwrap();
    assert_eq!(w.detector_human_types(b), Err(ActorWorldError::NotDetector));
    assert_eq!(
        w.detector_collision_flags(b),
        Err(ActorWorldError::NotDetector)
    );
    assert_eq!(
        w.set_detector_collision_flags(
            b,
            DetectorCollisionFlags {
                wait_for_hit: true,
                dyn_colls: false,
            }
        ),
        Err(ActorWorldError::NotDetector)
    );
    assert_eq!(w.state(b).unwrap().bytes_64_65, [0x65; 2]);
}
#[test]
fn detector_inrange_candidate_gates_non_entity_owners() {
    // The native scan only counts ACTOR_ENTITY/ACTOR_PLAYER with a human
    // record (C_detector.cpp:216-217). Base and detector owners carry no
    // human record here, so both gate to None; stale owners propagate.
    let mut w = world();
    let mut e = Effects::default();
    let base = w.construct_base(7, seed(), &mut e).unwrap();
    assert_eq!(w.detector_inrange_candidate(base), Ok(None));
    let detector = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    assert_eq!(w.detector_inrange_candidate(detector), Ok(None));
    assert_eq!(
        w.detector_inrange_candidate(crate::script_scheduler::ActorReferenceId::from_existing(
            0xdead
        )),
        Err(ActorWorldError::StaleActor(
            crate::script_scheduler::ActorReferenceId::from_existing(0xdead)
        ))
    );
}
#[test]
fn detector_program_transport_round_trips_through_the_authoritative_owner() {
    // Take/return mirror the entity transport for the C_detector::GameInit
    // C_program::Init prefix; only the program moves, never the actor.
    let mut w = world();
    let mut e = Effects::default();
    let detector = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    let program = w.take_detector_program(detector).unwrap();
    assert!(program.is_some());
    assert!(w.detector(detector).unwrap().program().is_none());
    assert!(w.take_detector_program(detector).unwrap().is_none());
    w.return_detector_program(detector, program).unwrap();
    assert!(w.detector(detector).unwrap().program().is_some());
    // A resolved non-detector reports the type gate on both directions.
    // (matches!, not assert_eq!: the taken program payload has no
    // equality impl, like the stale-actor gates below.)
    let base = w.construct_base(7, seed(), &mut e).unwrap();
    assert!(matches!(
        w.take_detector_program(base),
        Err(ActorWorldError::NotDetector)
    ));
    assert_eq!(
        w.return_detector_program(base, None),
        Err(ActorWorldError::NotDetector)
    );
    // Stale actors propagate on both directions.
    let stale = ActorReferenceId::from_existing(999);
    assert!(matches!(
        w.take_detector_program(stale),
        Err(ActorWorldError::StaleActor(_))
    ));
    assert!(matches!(
        w.return_detector_program(stale, None),
        Err(ActorWorldError::StaleActor(_))
    ));
    // A consumed (None) return is a valid empty store on the same owner.
    w.return_detector_program(detector, None).unwrap();
    assert!(w.detector(detector).unwrap().program().is_none());
}
#[test]
fn detector_init_keeps_derived_identity_while_base_callbacks_change_attachment() {
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    let first = FrameLifetime::for_existing(21);
    let second = FrameLifetime::for_existing(22);
    e.actor = Some(a);
    e.replace_after_e = Some(Some(second.reference()));
    assert_eq!(w.init(a, Some(first.reference()), &mut e), Ok(true));
    assert_eq!(w.state(a).unwrap().vtable, ActorVtable::Detector);
    assert_eq!(w.state(a).unwrap().word_10, 5);
    assert_eq!(w.state(a).unwrap().frame, Some(second.reference()));
    assert!(e.events.iter().any(|event| matches!(event, Event::Find(frame, name, ..) if *frame == second.reference() && name == b"targetN")));
    assert_eq!(w.detector(a).unwrap().program().unwrap().owner(), Some(a));
    let b = w
        .construct_detector(10, seed(), detector_seed(), &mut e)
        .unwrap();
    e.actor = Some(b);
    e.replace_after_e = Some(None);
    assert_eq!(
        w.init(b, Some(first.reference()), &mut e),
        Err(ActorWorldError::MissingAttachedFrame)
    );
    assert_eq!(w.phase(b), Ok(ActorPhase::InitializationInterrupted));
    assert_eq!(w.detector(b).unwrap().program().unwrap().owner(), None);
    assert_eq!(w.detector(b).unwrap().data_d8(), 0xa5a5a5a5);
}
#[test]
fn detector_load_uncertain_disposal_is_never_replayed_by_teardown() {
    use crate::original_program::{ProgramPhase, ProgramSliceReader};
    let mut w = world();
    let mut e = Effects::default();
    let a = w
        .construct_detector(9, seed(), detector_seed(), &mut e)
        .unwrap();
    let mut p = ProgramEffects::default();
    w.load_detector_data(
        a,
        &mut ProgramSliceReader::new(&detector_payload(b"old")),
        &[],
        None,
        &Frames(vec![]),
        &mut p,
    )
    .unwrap();
    p.fail_free = true;
    assert!(w
        .load_detector_data(
            a,
            &mut ProgramSliceReader::new(&detector_payload(b"new")),
            &[],
            None,
            &Frames(vec![]),
            &mut p
        )
        .is_err());
    assert_eq!(
        w.detector(a).unwrap().program().unwrap().phase(),
        ProgramPhase::Poisoned
    );
    assert_eq!(w.phase(a), Ok(ActorPhase::LoadingInterrupted));
    assert_eq!(p.frees.len(), 1);
    assert_eq!(
        w.destroy_detector(a, &mut e, &mut p),
        Err(ActorWorldError::Program(ProgramError::Unavailable))
    );
    assert_eq!(w.phase(a), Ok(ActorPhase::DestructionInterrupted));
    assert_eq!(p.frees.len(), 1);
    assert_eq!(w.actor_count, 1);
    assert_eq!(w.source(ActorSource::Static), &[Some(a)]);
    assert!(p.actor_frees.is_empty());
}
#[test]
// GAME 0x47af30/0x47af50 (RVA 0x7af30/0x7af50) C_actor::GetPos/SetPos
// (mafia-re 113b5b6 game/actors/C_actor.h:323-327, :399-403): the stored
// triplet reads back exactly and the dir window is untouched.
fn pos_rva_7af30_7af50_round_trip_keeps_dir_window() {
    let mut state = BaseActorState::construct(seed());
    let dir_before = state.dir();
    state.set_pos([1.0, -2.5, 3.25]);
    assert_eq!(state.pos(), [1.0, -2.5, 3.25]);
    assert_eq!(state.dir(), dir_before);
}
#[test]
// GAME 0x47af70/0x47af90 (RVA 0x7af70/0x7af90) C_actor::GetDir/SetDir
// (mafia-re 113b5b6 game/actors/C_actor.h:329-332, :405-408): the stored
// triplet reads back exactly and the pos window is untouched.
fn dir_rva_7af70_7af90_round_trip_keeps_pos_window() {
    let mut state = BaseActorState::construct(seed());
    let pos_before = state.pos();
    state.set_dir([0.0, 0.0, 1.0]);
    assert_eq!(state.dir(), [0.0, 0.0, 1.0]);
    assert_eq!(state.pos(), pos_before);
}
#[test]
// GAME 0x47afe0 (RVA 0x7afe0) C_actor::SetOwnFrame (mafia-re 113b5b6
// game/actors/C_actor.h:431-435): the 0x6c latch follows the writer; the
// working-name reader reports it (the original has no getter).
fn own_frame_rva_7afe0_latch_follows_writer() {
    let mut state = BaseActorState::construct(seed());
    assert!(state.own_frame());
    state.set_own_frame(false);
    assert!(!state.own_frame());
    state.set_own_frame(true);
    assert!(state.own_frame());
}
#[test]
// GAME 0x406dd0 (RVA 0x6dd0) C_actor::Rebirth (mafia-re 113b5b6
// game/actors/C_actor.cpp:1366-1375): only ACTSTATE_NONE returns to
// ACTSTATE_ACTIVE with the game-notify edge; other states are untouched.
fn rebirth_rva_6dd0_only_none_returns_to_active() {
    let mut state = BaseActorState::construct(seed());
    assert!(!state.rebirth());
    assert_eq!(state.act_state(), seed().state_1c);
    state.state_1c = ACTSTATE_ACTIVE;
    assert!(!state.rebirth());
    assert_eq!(state.act_state(), ACTSTATE_ACTIVE);
    state.state_1c = ACTSTATE_NONE;
    assert!(state.rebirth());
    assert_eq!(state.act_state(), ACTSTATE_ACTIVE);
    assert!(!state.rebirth());
}
#[test]
// GAME 0x408040 (RVA 0x8040) C_actor::GetWorldDir (mafia-re 113b5b6
// game/actors/C_actor.cpp:1691-1697): a staged frame direction wins,
// otherwise the staged 0x30 direction is returned.
fn world_dir_rva_8040_frame_wins_over_staged_dir() {
    let mut state = BaseActorState::construct(seed());
    state.set_dir([0.0, 0.0, 1.0]);
    assert_eq!(state.world_dir(None), [0.0, 0.0, 1.0]);
    assert_eq!(state.world_dir(Some([1.0, 0.0, 0.0])), [1.0, 0.0, 0.0]);
}
#[test]
// GAME 0x407fb0 (RVA 0x7fb0) C_actor::IsGlobalActor (mafia-re 113b5b6
// game/actors/C_actor.cpp:1667-1679): null misses; construction
// registers (like the native constructor), erasure (GAME 0x407f50)
// removes and registration (GAME 0x407d50) re-admits without duplicates.
fn is_global_actor_rva_7fb0_matches_registration() {
    let mut w = world();
    let mut e = Effects::default();
    let a = actor(&mut w, &mut e, 1);
    let b = actor(&mut w, &mut e, 2);
    assert!(!w.is_global_actor(None));
    assert!(w.is_global_actor(Some(a)));
    assert!(w.is_global_actor(Some(b)));
    w.del_actor_from_global(Some(a));
    assert!(!w.is_global_actor(Some(a)));
    assert!(w.is_global_actor(Some(b)));
    w.add_actor_to_global(Some(a), &mut e).unwrap();
    assert!(w.is_global_actor(Some(a)));
}
#[test]
// GAME 0x406590 (RVA 0x6590) C_actor::Actor_SaveGameGetSize (mafia-re
// 113b5b6 game/actors/C_actor.cpp:1146-1155): two words without a name,
// two words plus the NUL-terminated name otherwise.
fn savegame_size_rva_6590_counts_name_plus_nul() {
    assert_eq!(actor_savegame_size(None), 8);
    assert_eq!(actor_savegame_size(Some("")), 8);
    assert_eq!(actor_savegame_size(Some("a")), 10);
    assert_eq!(actor_savegame_size(Some("frame01")), 16);
}
#[test]
// GAME 0x405e60 (RVA 0x5e60) C_actor::InternalPlacementReset (mafia-re
// 113b5b6 game/actors/C_actor.cpp:960-968): without a frame nothing is
// kept; a staged frame's pos/rot/parent words pass through as saved.
fn placement_snapshot_rva_5e60_none_keeps_nothing() {
    assert_eq!(snapshot_placement_for_reset(None), None);
    let frame = LiveFramePlacement {
        pos: [1.0, 2.0, 3.0],
        rot: [0.0, 0.0, 0.0, 1.0],
        parent: Some(FrameReferenceId::from_existing(4)),
    };
    assert_eq!(snapshot_placement_for_reset(Some(frame)), Some(frame));
    let parentless = LiveFramePlacement {
        pos: [-0.5, 0.25, 8.0],
        rot: [0.5, -0.5, 0.5, 0.5],
        parent: None,
    };
    assert_eq!(
        snapshot_placement_for_reset(Some(parentless)),
        Some(parentless)
    );
}
#[test]
// GAME 0x405ee0 (RVA 0x5ee0) C_actor::ResetPlacement flag core (mafia-re
// 113b5b6 game/actors/C_actor.cpp:971-986 with LS3DF/I3D/I3D.h:259-267):
// the four validity bits clear while UPDATE and QUAT_VALID set; other
// bits (incl. ON) survive.
fn restored_flags_rva_5ee0_surgery_keeps_unrelated_bits() {
    assert_eq!(restored_placement_flags(0), 0x4000_0000 | 0x8);
    assert_eq!(
        restored_placement_flags(0xffff_ffff),
        0xffff_ffff & !(0x100 | 0x20 | 0x10 | 0x4) | (0x4000_0000 | 0x8)
    );
    assert_eq!(
        restored_placement_flags(0x1 | 0x4 | 0x10 | 0x20 | 0x100),
        0x1 | 0x4000_0000 | 0x8
    );
    assert_eq!(
        restored_placement_flags(0x4000_0000 | 0x8),
        0x4000_0000 | 0x8
    );
}
#[test]
// GAME 0x406d80 (RVA 0x6d80) C_actor::SaveGameLoadGuid (mafia-re 113b5b6
// game/actors/C_actor.cpp:1343-1349, ACTOR_SAVEGAME_VERSION 3 per
// game/actors/C_actor.h:138-153): only version 3 takes the number.
fn load_guid_rva_6d80_only_version_3_takes_number() {
    assert_eq!(load_guid_number_for_version(3, 41), Some(41));
    assert_eq!(load_guid_number_for_version(3, -7), Some(-7));
    assert_eq!(load_guid_number_for_version(2, 41), None);
    assert_eq!(load_guid_number_for_version(4, 41), None);
    assert_eq!(load_guid_number_for_version(0, 0), None);
}
