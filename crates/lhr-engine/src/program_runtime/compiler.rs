//! Compile-time parameter decoder boundaries and `CompileBackend` for `program_runtime`.
#![forbid(unsafe_code)]

use super::*;

struct ParameterBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> ScalarParameterBackend for ParameterBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_scalar(&mut self) -> Result<Option<Box<ScalarParameter>>, RuntimeError> {
        self.backend
            .effect(self.fields.view(), RuntimeEffect::AllocateScalar, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(ScalarParameter::default())))
    }
    fn convert_integer(
        &mut self,
        token: &[u8],
        published: &ScalarParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .effect(
                self.fields.view(),
                RuntimeEffect::ConvertScalar,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct PairBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> PairParameterBackend for PairBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_pair(&mut self) -> Result<Option<Box<PairParameter>>, RuntimeError> {
        self.backend
            .pair_parameter_effect(self.fields.view(), RuntimeEffect::AllocatePair, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(PairParameter::default())))
    }
    fn convert_integer(
        &mut self,
        index: usize,
        token: &[u8],
        published: &PairParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .pair_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertPair(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct QuadBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> QuadParameterBackend for QuadBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_quad(&mut self) -> Result<Option<Box<QuadParameter>>, RuntimeError> {
        self.backend
            .quad_parameter_effect(self.fields.view(), RuntimeEffect::AllocateQuad, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(QuadParameter::default())))
    }
    fn convert_integer(
        &mut self,
        index: usize,
        token: &[u8],
        published: &QuadParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .quad_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertQuad(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct EventBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> EventParameterBackend for EventBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_event(&mut self) -> Result<Option<Box<EventParameter>>, RuntimeError> {
        self.backend
            .event_parameter_effect(self.fields.view(), RuntimeEffect::AllocateEvent, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(EventParameter::default())))
    }
    fn convert_event_id(
        &mut self,
        token: &[u8],
        published: &EventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertEventId,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        decode_event_id(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
    fn convert_event_extra(
        &mut self,
        token: &[u8],
        published: &EventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertEventExtra,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct SetEventBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> SetEventParameterBackend for SetEventBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_set_event(&mut self) -> Result<Option<Box<SetEventParameter>>, RuntimeError> {
        self.backend
            .set_event_parameter_effect(self.fields.view(), RuntimeEffect::AllocateSetEvent, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(SetEventParameter::default())))
    }
    fn convert_set_event_register(
        &mut self,
        token: &[u8],
        published: &SetEventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .set_event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertSetEventRegister,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
    fn convert_set_event_id(
        &mut self,
        token: &[u8],
        published: &SetEventParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .set_event_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertSetEventId,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct DetectorSignalBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> DetectorSignalParameterBackend for DetectorSignalBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_detector_signal(
        &mut self,
    ) -> Result<Option<Box<DetectorSignalParameter>>, RuntimeError> {
        self.backend
            .detector_signal_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateDetectorSignal,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(DetectorSignalParameter::default())))
    }
    fn convert_detector_signal_register(
        &mut self,
        token: &[u8],
        published: &DetectorSignalParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .detector_signal_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertDetectorSignalRegister,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct GetActorsDistBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> GetActorsDistParameterBackend for GetActorsDistBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_getactorsdist(
        &mut self,
    ) -> Result<Option<Box<GetActorsDistParameter>>, RuntimeError> {
        self.backend
            .getactorsdist_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateGetActorsDist,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(GetActorsDistParameter::default())))
    }
    fn convert_integer(
        &mut self,
        index: usize,
        token: &[u8],
        published: &GetActorsDistParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .getactorsdist_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertGetActorsDist(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct HumanPropertyBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> HumanPropertyParameterBackend for HumanPropertyBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_human_property(&mut self) -> Result<(), RuntimeError> {
        self.backend
            .human_property_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateHumanProperty,
                None,
            )
            .map_err(RuntimeError::Effect)
    }
    fn convert_human_property(&mut self, index: usize) -> Result<(), RuntimeError> {
        self.backend
            .human_property_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertHumanProperty(index),
                None,
            )
            .map_err(RuntimeError::Effect)
    }
}
struct EndOfMissionBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> EndOfMissionBackend for EndOfMissionBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_end_of_mission(
        &mut self,
    ) -> Result<Option<Box<EndOfMissionParameter>>, RuntimeError> {
        self.backend
            .mission_end_of_mission_effect(
                self.fields.view(),
                RuntimeEffect::AllocateEndOfMission,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(EndOfMissionParameter::default())))
    }
    fn convert_int(
        &mut self,
        index: usize,
        token: &[u8],
        published: &EndOfMissionParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .mission_end_of_mission_effect(
                self.fields.view(),
                RuntimeEffect::ConvertEndOfMission(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_integer_prefix(token)
            .map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct RemainingBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> RemainingParameterBackend for RemainingBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_remaining(
        &mut self,
        count: usize,
    ) -> Result<Option<Box<RemainingParameter>>, RuntimeError> {
        self.backend
            .remaining_parameter_effect(
                self.fields.view(),
                RuntimeEffect::AllocateRemaining(count),
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(RemainingParameter {
            values: vec![None; count],
        })))
    }
    fn convert_remaining(
        &mut self,
        index: usize,
        token: &[u8],
        published: &RemainingParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .remaining_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertRemaining(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_integer_prefix(token)
            .map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct ChangeMissionBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> ChangeMissionBackend for ChangeMissionBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_change_mission(
        &mut self,
    ) -> Result<Option<Box<ChangeMissionParameter>>, RuntimeError> {
        self.backend
            .mission_change_mission_effect(
                self.fields.view(),
                RuntimeEffect::AllocateChangeMission,
                None,
            )
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(ChangeMissionParameter::default())))
    }
}
struct HumanTalkBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> HumanTalkParameterBackend for HumanTalkBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_human_talk(&mut self) -> Result<Option<Box<HumanTalkParameter>>, RuntimeError> {
        self.backend
            .human_talk_parameter_effect(self.fields.view(), RuntimeEffect::AllocateHumanTalk, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(HumanTalkParameter::default())))
    }
    fn convert_human_talk(
        &mut self,
        index: usize,
        token: &[u8],
        published: &HumanTalkParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .human_talk_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertHumanTalk(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|e| RuntimeError::Parameter(e.to_string()))
    }
}
struct ActStateBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> ActStateParameterBackend for ActStateBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_act_state(&mut self) -> Result<Option<Box<ActStateParameter>>, RuntimeError> {
        self.backend
            .act_state_parameter_effect(self.fields.view(), RuntimeEffect::AllocateActState, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(ActStateParameter::default())))
    }
    fn convert_actor(
        &mut self,
        token: &[u8],
        published: &ActStateParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .act_state_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertActStateActor,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn convert_state(
        &mut self,
        token: &[u8],
        published: &ActStateParameter,
    ) -> Result<ActState, RuntimeError> {
        self.backend
            .act_state_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertActState,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        if token.eq_ignore_ascii_case(b"ACTIVE") {
            Ok(ActState::Active)
        } else if token.eq_ignore_ascii_case(b"INACTIVE") {
            Ok(ActState::Inactive)
        } else {
            Ok(ActState::None)
        }
    }
}
struct BlockBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> BlockParameterBackend for BlockBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_block(&mut self) -> Result<Option<Box<BlockParameter>>, RuntimeError> {
        self.backend
            .block_parameter_effect(self.fields.view(), RuntimeEffect::AllocateBlock, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(BlockParameter::default())))
    }
}
struct IfFltBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> IfFltParameterBackend for IfFltBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_ifflt(&mut self) -> Result<Option<Box<IfFltParameter>>, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(self.fields.view(), RuntimeEffect::AllocateIfFlt, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(IfFltParameter::default())))
    }
    fn convert_ifflt_register(
        &mut self,
        token: &[u8],
        published: &IfFltParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertIfFlt(0),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn convert_ifflt_min(
        &mut self,
        token: &[u8],
        published: &IfFltParameter,
    ) -> Result<f32, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertIfFlt(1),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_float_prefix(token)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn convert_ifflt_max(
        &mut self,
        token: &[u8],
        published: &IfFltParameter,
    ) -> Result<f32, RuntimeError> {
        self.backend
            .ifflt_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertIfFlt(2),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        crate::program_parameters::ascii_float_prefix(token)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct FlowBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
}
impl<B: RuntimeBackend> FlowParameterBackend for FlowBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_flow(&mut self) -> Result<bool, RuntimeError> {
        self.backend
            .flow_parameter_effect(self.fields.view(), RuntimeEffect::AllocateFlow, None)
            .map_err(RuntimeError::Effect)?;
        Ok(true)
    }
    fn convert_operand(
        &mut self,
        index: usize,
        token: &mut [u8],
        published: &FlowParameter,
    ) -> Result<Option<FlowOperand>, RuntimeError> {
        self.backend
            .flow_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertFlowOperand(index),
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        flow_parameters::decode_flow_operand(token)
            .map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
}
struct NameBoundary<'a, B> {
    fields: &'a mut RuntimeFields,
    backend: &'a mut B,
    opcode: u32,
}
impl<B: RuntimeBackend> NameParameterBackend for NameBoundary<'_, B> {
    type Error = RuntimeError;
    fn allocate_name(&mut self) -> Result<Option<Box<NameParameter>>, RuntimeError> {
        self.backend
            .name_parameter_effect(self.fields.view(), RuntimeEffect::AllocateName, None)
            .map_err(RuntimeError::Effect)?;
        Ok(Some(Box::new(NameParameter::default())))
    }
    fn convert_register(
        &mut self,
        token: &[u8],
        published: &NameParameter,
    ) -> Result<i32, RuntimeError> {
        self.backend
            .name_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ConvertNameRegister,
                Some(published),
            )
            .map_err(RuntimeError::Effect)?;
        ascii_integer_prefix(token).map_err(|error| RuntimeError::Parameter(error.to_string()))
    }
    fn release_rejected_name(&mut self, published: &NameParameter) -> Result<(), RuntimeError> {
        self.backend
            .name_parameter_effect(
                self.fields.view(),
                RuntimeEffect::ReleaseName(self.opcode),
                Some(published),
            )
            .map_err(|detail| RuntimeError::DestructiveEffect {
                effect: RuntimeEffect::ReleaseName(self.opcode),
                detail,
            })
    }
}
pub(super) struct Compiler<'a, B> {
    pub(super) fields: &'a mut RuntimeFields,
    pub(super) instructions: &'a mut InstructionStorage,
    pub(super) pending: &'a mut Option<OwnedInstruction>,
    pub(super) backend: &'a mut B,
}
impl<B: RuntimeBackend> CompileBackend for Compiler<'_, B> {
    type Error = RuntimeError;
    fn clear_instructions(&mut self) -> Result<(), RuntimeError> {
        // Initial fresh domain: no payloads may be silently dropped.
        if !self.instructions.records.is_empty() {
            return Err(RuntimeError::Domain("nonempty compile reset unavailable"));
        }
        self.instructions.logical_end = 0;
        Ok(())
    }
    fn decode_and_append(
        &mut self,
        opcode: i32,
        parameters: &mut [u8],
    ) -> Result<bool, RuntimeError> {
        let opcode = opcode as u32;
        let zero_payload = crate::program_zero_parameters::supports_zero_parameter_opcode(opcode);
        *self.pending = Some(OwnedInstruction {
            opcode,
            parameter: if zero_payload {
                None
            } else if supports_name_opcode(opcode) {
                Some(InstructionParameter::Name(NameParameterSlot::default()))
            } else if supports_pair_opcode(opcode) {
                Some(InstructionParameter::Pair(PairParameterSlot::default()))
            } else if supports_flow_opcode(opcode) {
                Some(InstructionParameter::Flow(FlowParameterSlot::default()))
            } else if supports_event_opcode(opcode) {
                Some(InstructionParameter::Event(EventParameterSlot::default()))
            } else if supports_set_event_opcode(opcode) {
                Some(InstructionParameter::SetEvent(
                    SetEventParameterSlot::default(),
                ))
            } else if supports_detector_signal_opcode(opcode) {
                Some(InstructionParameter::DetectorSignal(
                    DetectorSignalParameterSlot::default(),
                ))
            } else if supports_getactorsdist_opcode(opcode) {
                Some(InstructionParameter::GetActorsDist(
                    GetActorsDistParameterSlot::default(),
                ))
            } else if supports_human_property_opcode(opcode) {
                Some(InstructionParameter::HumanProperty(
                    HumanPropertyParameterSlot::default(),
                ))
            } else if supports_human_talk_opcode(opcode) {
                Some(InstructionParameter::HumanTalk(
                    HumanTalkParameterSlot::default(),
                ))
            } else if supports_end_of_mission_opcode(opcode) {
                Some(InstructionParameter::EndOfMission(
                    EndOfMissionParameterSlot::default(),
                ))
            } else if supports_change_mission_opcode(opcode) {
                Some(InstructionParameter::ChangeMission(
                    ChangeMissionParameterSlot::default(),
                ))
            } else if supports_extended_opcode(opcode) {
                Some(InstructionParameter::Extended(None))
            } else if supports_remaining_opcode(opcode) {
                Some(InstructionParameter::Remaining(
                    RemainingParameterSlot::default(),
                ))
            } else if supports_quad_opcode(opcode) {
                Some(InstructionParameter::Quad(QuadParameterSlot::default()))
            } else if supports_act_state_opcode(opcode) {
                Some(InstructionParameter::ActState(
                    ActStateParameterSlot::default(),
                ))
            } else if supports_block_opcode(opcode) {
                Some(InstructionParameter::Block(BlockParameterSlot::default()))
            } else if supports_ifflt_opcode(opcode) {
                Some(InstructionParameter::IfFlt(IfFltParameterSlot::default()))
            } else if supports_entity_opcode(opcode) {
                Some(InstructionParameter::Entity(EntityParameterSlot::default()))
            } else {
                Some(InstructionParameter::Scalar(ScalarParameterSlot::default()))
            },
        });
        let pending = self.pending.as_mut().unwrap();
        if zero_payload {
            crate::program_zero_parameters::decode_zero_parameters(opcode, parameters)
                .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?;
        } else {
            let accepted = match pending.parameter.as_mut().unwrap() {
                InstructionParameter::Scalar(slot) => {
                    let mut boundary = ParameterBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| match error {
                            ScalarDecodeError::UnsupportedOpcode(id) => {
                                RuntimeError::UnsupportedParameters(id)
                            }
                            other => RuntimeError::Parameter(format!("{other:?}")),
                        })?
                }
                InstructionParameter::Name(slot) => {
                    let mut boundary = NameBoundary {
                        fields: self.fields,
                        backend: self.backend,
                        opcode,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Pair(slot) => {
                    let mut boundary = PairBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Flow(slot) => {
                    let mut boundary = FlowBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Entity(slot) => {
                    slot.decode(opcode, parameters)
                        .map_err(|error| match error {
                            EntityParameterError::UnsupportedOpcode(id) => {
                                RuntimeError::UnsupportedParameters(id)
                            }
                            other => RuntimeError::Parameter(format!("{other:?}")),
                        })?;
                    true
                }
                InstructionParameter::Event(slot) => {
                    let mut boundary = EventBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::SetEvent(slot) => {
                    let mut boundary = SetEventBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::DetectorSignal(slot) => {
                    let mut boundary = DetectorSignalBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::GetActorsDist(slot) => {
                    let mut boundary = GetActorsDistBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::HumanProperty(slot) => {
                    let mut boundary = HumanPropertyBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::HumanTalk(slot) => {
                    let mut boundary = HumanTalkBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::EndOfMission(slot) => {
                    let mut boundary = EndOfMissionBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::ChangeMission(slot) => {
                    let mut boundary = ChangeMissionBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Remaining(slot) => {
                    let mut boundary = RemainingBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Quad(slot) => {
                    let mut boundary = QuadBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::ActState(slot) => {
                    let mut boundary = ActStateBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Block(slot) => {
                    let mut boundary = BlockBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::IfFlt(slot) => {
                    let mut boundary = IfFltBoundary {
                        fields: self.fields,
                        backend: self.backend,
                    };
                    slot.decode(opcode, parameters, &mut boundary)
                        .map_err(|error| RuntimeError::Parameter(format!("{error:?}")))?
                }
                InstructionParameter::Extended(slot) => {
                    *slot = decode_extended_parameter(opcode, parameters)?;
                    slot.is_some()
                }
            };
            if !accepted {
                *self.pending = None;
                return Ok(false);
            }
        }
        let storage = &mut self.instructions;
        if storage.logical_end == storage.native_capacity {
            let growth = storage.logical_end.max(1);
            let capacity = storage
                .logical_end
                .checked_add(growth)
                .ok_or(RuntimeError::Allocation)?;
            self.backend
                .effect(
                    self.fields.view(),
                    RuntimeEffect::AllocateRecords(capacity),
                    None,
                )
                .map_err(RuntimeError::Effect)?;
            storage
                .records
                .try_reserve_exact(capacity.saturating_sub(storage.records.len()))
                .map_err(|_| RuntimeError::Allocation)?;
            // Original copies records, then erases old8byte elements, frees old backing,
            // then publishes replacement. Rust Vec storage is actual typed ownership;
            // reserve relocation is not claimed native allocator failure-prefix parity.
            self.backend
                .effect(
                    self.fields.view(),
                    RuntimeEffect::ReleaseOldRecordBacking,
                    None,
                )
                .map_err(RuntimeError::Effect)?;
            storage.native_capacity = capacity;
        }
        storage.records.push(self.pending.take().unwrap());
        storage.logical_end += 1;
        Ok(true)
    }
}
