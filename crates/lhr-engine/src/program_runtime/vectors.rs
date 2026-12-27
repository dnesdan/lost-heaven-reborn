//! VM vector register operations. Each vector occupies three consecutive
//! float slots. The line direction is a delta, not the segment end point.
#![forbid(unsafe_code)]

use super::{
    ExtendedParameter, InstructionParameter, Process, ResetState, RuntimeBackend, RuntimeError,
};
use crate::actor_world::{ActorCollisionResolver, ActorWorld};
use crate::collision_query::{CollisionLineOutputs, CollisionLineRequest, CollisionTraversalState};
use crate::game_collision::{GameCollision, DYNCOLLF_UPPER};
use crate::model_loading::ModelArena;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptLineHit {
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

pub(super) fn test_line(
    collision: &GameCollision,
    world: &ActorWorld,
    arena: &mut ModelArena,
    origin: [f32; 3],
    delta: [f32; 3],
) -> Result<Option<ScriptLineHit>, RuntimeError> {
    let request = CollisionLineRequest {
        origin,
        delta,
        selector: DYNCOLLF_UPPER as i32,
        reject_mask: 0,
    };
    let mut outputs = CollisionLineOutputs {
        point: Some([0.; 3]),
        normal: Some([0.; 3]),
    };
    let hit = collision
        .test_line_v(
            &request,
            &mut outputs,
            &mut CollisionTraversalState::default(),
            &mut ActorCollisionResolver { world, arena },
        )
        .map_err(|error| RuntimeError::Effect(format!("COLL_TESTLINE: {error:?}")))?;
    let Some(_) = hit else { return Ok(None) };
    let (Some(point), Some(normal)) = (outputs.point, outputs.normal) else {
        return Err(RuntimeError::Domain("COLL_TESTLINE missing hit outputs"));
    };
    Ok(Some(ScriptLineHit { point, normal }))
}

impl<B: RuntimeBackend> Process<'_, B> {
    // mafia-re 2a0d9f5 game/mission/C_program.cpp:6919-6930,6973-7010.
    // Invalid ranges skip the whole operation, including the collision query.
    // The PC register count is bounded by the bank, so check the span without
    // adding two to an untrusted signed script value.
    pub(super) fn dispatch_vector(
        &mut self,
        state: &ResetState,
        opcode: u32,
    ) -> Result<(), RuntimeError> {
        let parameter = self.instructions.active()[state.program_counter as usize]
            .parameter
            .as_ref()
            .and_then(InstructionParameter::extended_parameter);
        let count = *self.float_count as usize;
        let vector = |reg: i32| {
            let start = usize::try_from(reg).ok()?;
            (start.checked_add(3)? <= count).then_some(start)
        };
        let bank = self.floats.as_deref_mut().unwrap_or_default();
        match (opcode, parameter) {
            (261, Some(&ExtendedParameter::VectorSet { start, value })) => {
                let Some(i) = vector(start) else {
                    return Ok(());
                };
                bank.get_mut(i..i + 3)
                    .ok_or(RuntimeError::Domain("VECT_SET incomplete register bank"))?
                    .copy_from_slice(&value);
            }
            (
                295,
                Some(&ExtendedParameter::CollisionLine {
                    result,
                    origin,
                    delta,
                    point,
                    normal,
                }),
            ) => {
                let (Ok(result), Some(from), Some(dir), Some(pos), Some(n)) = (
                    usize::try_from(result),
                    vector(origin),
                    vector(delta),
                    vector(point),
                    vector(normal),
                ) else {
                    return Ok(());
                };
                if result >= count {
                    return Ok(());
                }
                if bank.len() < count {
                    return Err(RuntimeError::Domain(
                        "COLL_TESTLINE incomplete register bank",
                    ));
                }
                // Inputs and outputs can alias. Both inputs are read before
                // the test and the result, point and normal commit in order.
                let at = |i: usize| [bank[i], bank[i + 1], bank[i + 2]];
                if let Some(hit) = self.backend.script_test_line(at(from), at(dir))? {
                    bank[result] = 1.;
                    bank[pos..pos + 3].copy_from_slice(&hit.point);
                    bank[n..n + 3].copy_from_slice(&hit.normal);
                } else {
                    bank[result] = 0.;
                }
            }
            _ => {
                return Err(RuntimeError::Domain(
                    "vector command parameters unavailable",
                ))
            }
        }
        Ok(())
    }
}
