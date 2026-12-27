use super::*;

#[derive(Default)]
struct RecordingBackend {
    allocations: Vec<usize>,
    conversions: Vec<(usize, Vec<Option<i32>>)>,
    fail_at: Option<usize>,
    fail_allocation: bool,
    null_allocation: bool,
}

impl RemainingParameterBackend for RecordingBackend {
    type Error = &'static str;

    fn allocate_remaining(
        &mut self,
        count: usize,
    ) -> Result<Option<Box<RemainingParameter>>, Self::Error> {
        self.allocations.push(count);
        if self.fail_allocation {
            return Err("allocation failure");
        }
        if self.null_allocation {
            return Ok(None);
        }
        Ok(Some(Box::new(RemainingParameter {
            values: vec![None; count],
        })))
    }

    fn convert_remaining(
        &mut self,
        index: usize,
        token: &[u8],
        published: &RemainingParameter,
    ) -> Result<i32, Self::Error> {
        self.conversions.push((index, published.values.clone()));
        if self.fail_at == Some(index) {
            return Err("conversion failure");
        }
        ascii_integer_prefix(token).map_err(|_| "integer conversion")
    }
}

#[test]
fn force_arrest_only_defaults_an_omitted_alert_after_both_required_words() {
    for (input, expected) in [
        (b"3,-256\0".as_slice(), [3, -256, 0]),
        (b"-1,0,65536\0", [-1, 0, 65536]),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(139, &mut input.to_vec(), &mut backend),
            Ok(true)
        );
        assert_eq!(backend.allocations, [3]);
        assert_eq!(slot.parameter().unwrap().values(), &expected.map(Some));
        assert_eq!(
            backend.conversions.len(),
            if expected[2] == 0 { 2 } else { 3 }
        );
    }
    for input in [b"\0".as_slice(), b"4\0", b"4,1,1,0\0"] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(139, &mut input.to_vec(), &mut backend),
            Ok(false)
        );
        assert!(backend.allocations.is_empty());
    }
    for (index, expected) in [(1, [Some(4), None, None]), (2, [Some(4), Some(-1), None])] {
        let mut backend = RecordingBackend {
            fail_at: Some(index),
            ..Default::default()
        };
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(139, &mut b"4,-1,1\0".to_vec(), &mut backend),
            Err(RemainingDecodeError::Conversion {
                index,
                error: "conversion failure"
            })
        );
        assert_eq!(slot.parameter().unwrap().values(), &expected);
    }
}

#[test]
fn hand_keywords_are_positional_and_item_defaults_precede_optional_conversions() {
    for (input, expected) in [
        (b"3,4\0".as_slice(), [3, 4, 0, 0]),
        (b"3,4,LeFt\0", [3, 4, 1, 0]),
        (b"3,4,right,dont_MOVE\0", [3, 4, 0, 1]),
        (b"3,4,LEFT,DONT_MOVE\0", [3, 4, 1, 1]),
        (b"3,4,1,1\0", [3, 4, 0, 0]),
        (b"3,4,DONT_MOVE,LEFT\0", [3, 4, 0, 0]),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(slot.decode(86, &mut input.to_vec(), &mut backend), Ok(true));
        assert_eq!(backend.allocations, [4]);
        assert_eq!(backend.conversions.len(), 2);
        assert_eq!(backend.conversions[1].1, [Some(3), None, None, None]);
        assert_eq!(slot.parameter().unwrap().values(), &expected.map(Some));
    }
    for (input, expected) in [
        (b"0,1\0".as_slice(), [0, 1, 0, 0, 0]),
        (b"0,1,-1\0", [0, 1, -1, 0, 0]),
        (b"0,1,0,23\0", [0, 1, 0, 23, 0]),
        (b"0,1,65545,-4,52\0", [0, 1, 65545, -4, 52]),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(slot.decode(87, &mut input.to_vec(), &mut backend), Ok(true));
        assert_eq!(backend.allocations, [5]);
        assert_eq!(backend.conversions[1].1, [Some(0), None, None, None, None]);
        assert_eq!(slot.parameter().unwrap().values(), &expected.map(Some));
    }
    for (opcode, input) in [
        (86, b"0\0".as_slice()),
        (86, b"0,1,left,dont_move,3\0"),
        (87, b"0\0"),
        (87, b"0,1,2,3,4,5\0"),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(opcode, &mut input.to_vec(), &mut backend),
            Ok(false)
        );
        assert!(backend.allocations.is_empty());
    }
    for (index, expected) in [
        (2, [0, 1, 0, 0, 0]),
        (3, [0, 1, 9, 0, 0]),
        (4, [0, 1, 9, 5, 0]),
    ] {
        let mut backend = RecordingBackend {
            fail_at: Some(index),
            ..Default::default()
        };
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(87, &mut b"0,1,9,5,7\0".to_vec(), &mut backend),
            Err(RemainingDecodeError::Conversion {
                index,
                error: "conversion failure"
            })
        );
        assert_eq!(slot.parameter().unwrap().values(), &expected.map(Some));
    }
}

#[test]
fn create_weapon_from_frame_publishes_zero_ammo_after_the_id_and_rejects_bad_arity() {
    for (input, expected) in [
        (b"3,9\0".as_slice(), [3, 9, 0, 0]),
        (b"3,9,-2\0".as_slice(), [3, 9, -2, 0]),
        (b"3,65545,7,-10\0".as_slice(), [3, 65545, 7, -10]),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(slot.decode(88, &mut input.to_vec(), &mut backend), Ok(true));
        assert_eq!(backend.allocations, [4]);
        assert_eq!(slot.parameter().unwrap().values(), &expected.map(Some));
        assert_eq!(backend.conversions[1].1, [Some(3), None, None, None]);
    }
    for input in [b"\0".as_slice(), b"1\0", b"1,2,3,4,5\0"] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(88, &mut input.to_vec(), &mut backend),
            Ok(false)
        );
        assert!(backend.allocations.is_empty());
        assert!(slot.parameter().is_none());
    }
    for index in 2..4 {
        let mut backend = RecordingBackend {
            fail_at: Some(index),
            ..Default::default()
        };
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(88, &mut b"0,9,7,5\0".to_vec(), &mut backend),
            Err(RemainingDecodeError::Conversion {
                index,
                error: "conversion failure"
            })
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[0, 9, if index == 2 { 0 } else { 7 }, 0].map(Some)
        );
    }
}

#[test]
fn wait_for_use_allocates_a_pair_and_converts_only_supplied_arguments() {
    for (source, expected, conversions) in [
        (b"\0".as_slice(), [0, 0], 0),
        (b"7\0".as_slice(), [7, 0], 1),
        (b"7,\0".as_slice(), [7, 0], 1),
        (b",1\0".as_slice(), [0, 1], 2),
        (b"-7,2\0".as_slice(), [-7, 2], 2),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(32, &mut source.to_vec(), &mut backend),
            Ok(true)
        );
        assert_eq!(backend.allocations, [2]);
        assert_eq!(backend.conversions.len(), conversions);
        assert_eq!(slot.parameter().unwrap().values(), &expected.map(Some));
    }

    let mut backend = RecordingBackend::default();
    let mut slot = RemainingParameterSlot::default();
    assert_eq!(
        slot.decode(32, &mut b"1,2,3\0".to_vec(), &mut backend),
        Ok(false)
    );
    assert!(backend.allocations.is_empty());
    assert!(backend.conversions.is_empty());
    assert!(slot.parameter().is_none());
}

#[test]
fn optional_second_defaults_use_two_owned_words() {
    for opcode in [129, 130, 234] {
        for (source, second) in [
            (&b"7\0"[..], 500),
            (&b"7,0\0"[..], 0),
            (&b"7,-9\0"[..], -9),
            (&b"7,123\0"[..], 123),
            (&b"7,500\0"[..], 500),
        ] {
            let count = if source.contains(&b',') { 2 } else { 1 };
            let mut backend = RecordingBackend::default();
            let mut slot = RemainingParameterSlot::default();
            let mut source = source.to_vec();
            assert_eq!(slot.decode(opcode, &mut source, &mut backend), Ok(true));
            assert_eq!(backend.allocations, vec![2]);
            assert_eq!(slot.parameter().unwrap().values(), &[Some(7), Some(second)]);
            assert_eq!(backend.conversions[0], (0, vec![None, None]));
            assert_eq!(backend.conversions.len(), count);
            if count == 2 {
                assert_eq!(backend.conversions[1], (1, vec![Some(7), None]));
            }
        }
    }
}

#[test]
fn optional_second_rejects_wrong_arity_before_allocation() {
    for opcode in [129, 130, 234] {
        for source in [&b"\0"[..], &b"1,2,3\0"[..], &b"1,2,3,4\0"[..]] {
            let mut backend = RecordingBackend::default();
            let mut slot = RemainingParameterSlot::default();
            let mut source = source.to_vec();
            assert_eq!(slot.decode(opcode, &mut source, &mut backend), Ok(false));
            assert!(slot.parameter().is_none());
            assert!(backend.allocations.is_empty());
            assert!(backend.conversions.is_empty());
        }
    }
}

#[test]
fn optional_second_conversion_failure_retains_only_reached_writes() {
    for opcode in [129, 130, 234] {
        for (source, index) in [(&b"7\0"[..], 0), (&b"7,9\0"[..], 1)] {
            let mut backend = RecordingBackend {
                fail_at: Some(index),
                ..Default::default()
            };
            let mut slot = RemainingParameterSlot::default();
            let mut source = source.to_vec();
            assert_eq!(
                slot.decode(opcode, &mut source, &mut backend),
                Err(RemainingDecodeError::Conversion {
                    index,
                    error: "conversion failure",
                })
            );
            let expected = if index == 0 { None } else { Some(7) };
            assert_eq!(slot.parameter().unwrap().values(), &[expected, None]);
            let calls = backend.conversions.len();
            assert_eq!(
                slot.decode(opcode, &mut source, &mut backend),
                Err(RemainingDecodeError::AlreadyEntered)
            );
            assert_eq!(backend.conversions.len(), calls);
            assert_eq!(backend.allocations, vec![2]);
        }
    }
}

#[test]
fn optional_second_allocation_failure_never_converts() {
    for opcode in [129, 130, 234] {
        for null_allocation in [false, true] {
            let mut backend = RecordingBackend {
                fail_allocation: !null_allocation,
                null_allocation,
                ..Default::default()
            };
            let mut slot = RemainingParameterSlot::default();
            let mut source = b"7\0".to_vec();
            let expected = if null_allocation {
                RemainingDecodeError::NullAllocation
            } else {
                RemainingDecodeError::Allocation("allocation failure")
            };
            assert_eq!(
                slot.decode(opcode, &mut source, &mut backend),
                Err(expected)
            );
            assert!(slot.parameter().is_none());
            assert_eq!(backend.allocations, vec![2]);
            assert!(backend.conversions.is_empty());
        }
    }
}

#[test]
fn firetarget_defaults_to_no_target_and_preserves_explicit_values() {
    for (source, target) in [
        (&b"7\0"[..], -1),
        (&b"7,0\0"[..], 0),
        (&b"7,42\0"[..], 42),
        (&b"7,-1\0"[..], -1),
    ] {
        let count = if source.contains(&b',') { 2 } else { 1 };
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(142, &mut source.to_vec(), &mut backend),
            Ok(true)
        );
        assert_eq!(slot.parameter().unwrap().values(), &[Some(7), Some(target)]);
        assert_eq!(backend.allocations, vec![2]);
        assert_eq!(backend.conversions.len(), count);
        if count == 2 {
            assert_eq!(backend.conversions[1], (1, vec![Some(7), None]));
        }
    }
}

#[test]
fn emitter_default_precedes_optional_third_conversion() {
    for (source, third, count) in [
        (&b"7,9\0"[..], -1, 2),
        (&b"7,9,0\0"[..], 0, 3),
        (&b"7,9,42\0"[..], 42, 3),
        (&b"7,9,-1\0"[..], -1, 3),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(113, &mut source.to_vec(), &mut backend),
            Ok(true)
        );
        assert_eq!(
            slot.parameter().unwrap().values(),
            &[Some(7), Some(9), Some(third)]
        );
        assert_eq!(backend.allocations, vec![3]);
        assert_eq!(backend.conversions.len(), count);
        assert_eq!(backend.conversions[0], (0, vec![None, None, None]));
        assert_eq!(backend.conversions[1], (1, vec![Some(7), None, None]));
        if count == 3 {
            assert_eq!(
                backend.conversions[2],
                (2, vec![Some(7), Some(9), Some(-1)])
            );
        }
    }
}

#[test]
fn actor_optional_parameters_reject_wrong_arity_without_effects() {
    for (opcode, source) in [
        (142, &b"\0"[..]),
        (142, &b"1,2,3\0"[..]),
        (142, &b"1,2,3,4\0"[..]),
        (113, &b"\0"[..]),
        (113, &b"1\0"[..]),
        (113, &b"1,2,3,4\0"[..]),
    ] {
        let mut backend = RecordingBackend::default();
        let mut slot = RemainingParameterSlot::default();
        assert_eq!(
            slot.decode(opcode, &mut source.to_vec(), &mut backend),
            Ok(false)
        );
        assert!(slot.parameter().is_none());
        assert!(backend.allocations.is_empty());
        assert!(backend.conversions.is_empty());
    }
}

#[test]
fn actor_optional_parameters_retain_failed_conversion_prefixes() {
    type FallbackCase<'a> = (u32, &'a [u8], usize, &'a [Option<i32>]);
    let cases: &[FallbackCase<'_>] = &[
        (32, b"7\0", 0, &[None, None]),
        (32, b"7,9\0", 1, &[Some(7), None]),
        (142, b"7\0", 0, &[None, None]),
        (142, b"7,9\0", 1, &[Some(7), None]),
        (113, b"7,9\0", 0, &[None, None, None]),
        (113, b"7,9\0", 1, &[Some(7), None, None]),
        (113, b"7,9,42\0", 2, &[Some(7), Some(9), Some(-1)]),
    ];
    for &(opcode, source, index, expected) in cases {
        let mut backend = RecordingBackend {
            fail_at: Some(index),
            ..Default::default()
        };
        let mut slot = RemainingParameterSlot::default();
        let mut source = source.to_vec();
        assert_eq!(
            slot.decode(opcode, &mut source, &mut backend),
            Err(RemainingDecodeError::Conversion {
                index,
                error: "conversion failure",
            })
        );
        assert_eq!(slot.parameter().unwrap().values(), expected);
        let calls = backend.conversions.len();
        assert_eq!(
            slot.decode(opcode, &mut source, &mut backend),
            Err(RemainingDecodeError::AlreadyEntered)
        );
        assert_eq!(backend.conversions.len(), calls);
        assert_eq!(backend.allocations, vec![expected.len()]);
    }
}

#[test]
fn actor_optional_allocation_failures_never_convert() {
    for (opcode, words) in [(142, 2), (113, 3)] {
        for null_allocation in [false, true] {
            let mut backend = RecordingBackend {
                fail_allocation: !null_allocation,
                null_allocation,
                ..Default::default()
            };
            let mut slot = RemainingParameterSlot::default();
            let expected = if null_allocation {
                RemainingDecodeError::NullAllocation
            } else {
                RemainingDecodeError::Allocation("allocation failure")
            };
            assert_eq!(
                slot.decode(opcode, &mut b"7,9\0".to_vec(), &mut backend),
                Err(expected)
            );
            assert!(slot.parameter().is_none());
            assert_eq!(backend.allocations, vec![words]);
            assert!(backend.conversions.is_empty());
        }
    }
}
