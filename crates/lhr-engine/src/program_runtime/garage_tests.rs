//! Synthetic coverage of the typed VM boundary. Real session effects are
//! covered by mission_script_tick::tests::garage_tests.
use super::*;

#[test]
fn garage_index_payload_owns_three_words_with_the_original_defaults() {
    for (source, expected) in [
        ("garage_addcaridx 7", [7, 0, 0]),
        ("garage_addcaridx 8,3", [8, 3, 0]),
        ("garage_addcaridx -1,2,-3", [-1, 2, -3]),
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (1, 0), "{source}");
        let runtime = p.runtime().unwrap();
        assert!(runtime.working_source.is_none());
        let instruction = &runtime.instructions.active()[0];
        let parameter = instruction.parameter.as_ref().unwrap();
        assert_eq!(
            parameter.remaining_parameter().unwrap().values(),
            &expected.map(Some)
        );
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn garage_rejects_malformed_operands_at_compile_time() {
    for source in [
        "garage_addcar",
        "garage_addcar 1,2",
        "garage_addcaridx",
        "garage_addcaridx 1,2,3,4",
        "garage_delcar",
        "garage_enablesteal a,b",
        "garage_cansteal 1",
        "garage_cansteal 1,2,3",
        "garage_nezahazuj",
    ] {
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let result = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((result.accepted, result.errors), (0, 1), "{source}");
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn garage_guarded_skips_need_no_owner_but_reached_effects_stop_on_their_pc() {
    for command in [
        "garage_show",
        "garage_addlaststolen",
        "garage_addcaridx 1",
        "garage_enablesteal a",
        "garage_carmanager",
    ] {
        // Memory has a live empty player slot. An out-of-range register
        // therefore follows the same guarded exit as an empty actor slot.
        let source = format!(
            "commandblock 1\ndim_act 1\ngarage_addcar 0\ngarage_delcar 0\n\
            garage_addcar -1\ngarage_delcar 2\n\
            garage_nezahazuj -1\ngarage_cansteal 0,0\ngarage_generatecars\ngarage_releasecars\n\
            {command}\ncommandblock 0"
        );
        let mut memory = Memory::default();
        let mut p = program(source.as_bytes(), &mut memory);
        let progress = p.init_fresh_runtime(&mut memory).unwrap();
        assert_eq!((progress.accepted, progress.errors), (12, 0));
        let error = p
            .call_owned_process(5, &mut DispatchBudget::new(32).unwrap(), &mut memory)
            .unwrap_err();
        let message = format!("{error:?}");
        assert!(
            message.contains("garage script owner unavailable"),
            "{command} {message}"
        );
        let runtime = p.runtime().unwrap();
        assert_eq!(runtime.stage, RuntimeStage::ProcessInterrupted);
        assert_eq!(runtime.fields.program_counter(), 10, "{command}");
        assert_eq!(runtime.fields.last_pc, 9);
        p.discard_runtime_host().unwrap();
    }
}

#[test]
fn garage_index_publishes_zeroes_before_color_conversion_failure() {
    use super::super::remaining_parameters::{
        RemainingDecodeError, RemainingParameter, RemainingParameterBackend, RemainingParameterSlot,
    };
    struct Interrupt;
    impl RemainingParameterBackend for Interrupt {
        type Error = ();
        fn allocate_remaining(
            &mut self,
            count: usize,
        ) -> Result<Option<Box<RemainingParameter>>, ()> {
            assert_eq!(count, 3);
            Ok(Some(Box::new(RemainingParameter {
                values: vec![None; count],
            })))
        }
        fn convert_remaining(
            &mut self,
            index: usize,
            _: &[u8],
            published: &RemainingParameter,
        ) -> Result<i32, ()> {
            if index == 0 {
                assert_eq!(published.values(), &[None; 3]);
                Ok(7)
            } else {
                assert_eq!(index, 1);
                assert_eq!(published.values(), &[Some(7), Some(0), Some(0)]);
                Err(())
            }
        }
    }
    let mut slot = RemainingParameterSlot::default();
    let mut source = *b"7,2,3\0";
    assert_eq!(
        slot.decode(90, &mut source, &mut Interrupt),
        Err(RemainingDecodeError::Conversion {
            index: 1,
            error: ()
        })
    );
    assert_eq!(
        slot.parameter().unwrap().values(),
        &[Some(7), Some(0), Some(0)]
    );
}
