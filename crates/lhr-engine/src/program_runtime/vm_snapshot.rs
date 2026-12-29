//! Full and basic `CProgram` VM state snapshot capture and restore.
#![forbid(unsafe_code)]

use super::{
    ActorReferenceId, CProgram, FrameReferenceId, RuntimeReferenceSlot, RuntimeStage,
    BLOCK_MODE_DOWN, BLOCK_MODE_NONE, BLOCK_MODE_UP, MAX_GOSUB_DEPTH,
};

const FULL_VM_MAX_GOSUB_DEPTH: usize = 64;
const FULL_VM_MAX_FLOATS: usize = 1024;
pub(super) const FULL_VM_MAX_REG_REFS: usize = 64;

/// Full live `C_program` VM execution snapshot (`VMS2`), storing execution
/// cursors, timers, block/priority flags, `gosub_stack`, float registers, and
/// stably-named actor/frame registers that survive scene reloads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FullVmProgramSnapshot {
    pub pc: u32,
    pub elapsed: u32,
    pub command_time: u32,
    pub event_time: u32,
    pub event_command_time: u32,
    pub continuation: bool,
    pub in_block: bool,
    pub block_mode: u8,
    pub ai_priority: u8,
    pub gosub_stack: Vec<u32>,
    pub floats: Vec<f32>,
    pub actor_reg_names: Vec<Option<String>>,
    pub frame_reg_names: Vec<Option<String>>,
}

impl CProgram {
    pub(crate) fn restore_vm_state(
        &mut self,
        program_counter: u32,
        elapsed: u32,
        command_time: u32,
        continuation: bool,
        floats: &[f32],
    ) -> bool {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if rt.stage != RuntimeStage::Ready {
            return false;
        }
        let count = rt.instructions.active().len();
        if count == 0 {
            return false;
        }
        let clamped_pc = program_counter.min((count - 1) as u32);
        rt.fields.scheduler.program_counter = clamped_pc;
        rt.fields.last_pc = clamped_pc;
        rt.fields.elapsed = elapsed;
        rt.fields.command_time = command_time;
        rt.fields.scheduler.continuation = u8::from(continuation);
        rt.fields.gosub_stack.clear();
        rt.fields.flags.entity_command_state = None;
        rt.fields.event_command_time = 0;
        rt.fields.event_time = 0;
        if let Some(bank) = rt.fields.floats.as_mut() {
            bank.fill(0.0);
            for (dst, &src) in bank.iter_mut().zip(floats.iter()) {
                if src.is_finite() {
                    *dst = src;
                }
            }
        }
        true
    }

    /// Capture full live VM execution state (`VMS2`) for a `Ready` program,
    /// translating volatile `ActorReferenceId` / `FrameReferenceId` registers
    /// into stable names via caller-provided resolvers so saves survive reloads.
    pub fn capture_full_vm_state<FA, FF>(
        &self,
        mut resolve_actor_name: FA,
        mut resolve_frame_name: FF,
    ) -> Option<FullVmProgramSnapshot>
    where
        FA: FnMut(ActorReferenceId) -> Option<String>,
        FF: FnMut(FrameReferenceId) -> Option<String>,
    {
        let rt = self.runtime.as_ref()?;
        if rt.stage != RuntimeStage::Ready {
            return None;
        }
        let budget = f32::from_bits(rt.fields.command_budget_bits);
        let ai_priority = if budget.is_finite() {
            ((1.0 - budget.clamp(0.0, 1.0)) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8
        } else {
            50
        };
        let block_mode = match rt.fields.flags.block_mode {
            BLOCK_MODE_UP => BLOCK_MODE_UP,
            BLOCK_MODE_DOWN => BLOCK_MODE_DOWN,
            _ => BLOCK_MODE_NONE,
        };
        let gosub_stack = rt
            .fields
            .gosub_stack
            .iter()
            .copied()
            .take(FULL_VM_MAX_GOSUB_DEPTH)
            .collect();
        let floats = rt
            .fields
            .floats
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .take(FULL_VM_MAX_FLOATS)
            .map(|&v| if v.is_finite() { v } else { 0.0 })
            .collect();
        let actor_reg_names = rt
            .fields
            .actors
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .take(FULL_VM_MAX_REG_REFS)
            .map(|slot| match slot {
                RuntimeReferenceSlot::Reference(id) => resolve_actor_name(*id),
                RuntimeReferenceSlot::Empty | RuntimeReferenceSlot::Uninitialized => None,
            })
            .collect();
        let frame_reg_names = rt
            .fields
            .frames
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .take(FULL_VM_MAX_REG_REFS)
            .map(|slot| match slot {
                RuntimeReferenceSlot::Reference(id) => resolve_frame_name(*id),
                RuntimeReferenceSlot::Empty | RuntimeReferenceSlot::Uninitialized => None,
            })
            .collect();
        Some(FullVmProgramSnapshot {
            pc: rt.fields.program_counter(),
            elapsed: rt.fields.elapsed,
            command_time: rt.fields.command_time,
            event_time: rt.fields.event_time,
            event_command_time: rt.fields.event_command_time,
            continuation: rt.fields.continuation(),
            in_block: rt.fields.flags.in_block,
            block_mode,
            ai_priority,
            gosub_stack,
            floats,
            actor_reg_names,
            frame_reg_names,
        })
    }

    /// Restore full live VM execution state (`VMS2`) onto a `Ready` program,
    /// clamping instruction indices to valid bounds, validating and zero-padding
    /// float banks, and re-resolving stable actor/frame names to live IDs.
    pub fn restore_full_vm_state<FA, FF>(
        &mut self,
        snapshot: &FullVmProgramSnapshot,
        mut resolve_actor_by_name: FA,
        mut resolve_frame_by_name: FF,
    ) -> bool
    where
        FA: FnMut(&str) -> Option<ActorReferenceId>,
        FF: FnMut(&str) -> Option<FrameReferenceId>,
    {
        let Some(rt) = self.runtime.as_mut() else {
            return false;
        };
        if rt.stage != RuntimeStage::Ready {
            return false;
        }
        let count = rt.instructions.active().len();
        if count == 0 {
            return false;
        }
        // Allow `pc == count` so finished scripts at end-of-stream are never
        // rewound onto their last instruction (`count - 1`).
        let max_pc = count as u32;
        let clamped_pc = snapshot.pc.min(max_pc);
        rt.fields.scheduler.program_counter = clamped_pc;
        rt.fields.last_pc = clamped_pc;
        rt.fields.elapsed = snapshot.elapsed;
        rt.fields.command_time = snapshot.command_time;
        rt.fields.event_time = snapshot.event_time;
        rt.fields.event_command_time = snapshot.event_command_time;
        rt.fields.scheduler.continuation = u8::from(snapshot.continuation);
        rt.fields.flags.in_block = snapshot.in_block;
        rt.fields.flags.block_mode = match snapshot.block_mode {
            BLOCK_MODE_UP => BLOCK_MODE_UP,
            BLOCK_MODE_DOWN => BLOCK_MODE_DOWN,
            _ => BLOCK_MODE_NONE,
        };
        rt.fields.flags.stop_at_return = false;
        rt.fields.flags.entity_command_state = None;
        let clamped_priority = snapshot.ai_priority.min(100);
        let budget = (100.0 - f32::from(clamped_priority)) * 0.01;
        rt.fields.command_budget_bits = budget.to_bits();

        rt.fields.gosub_stack.clear();
        for &ret_pc in snapshot
            .gosub_stack
            .iter()
            .take(FULL_VM_MAX_GOSUB_DEPTH.min(MAX_GOSUB_DEPTH))
        {
            rt.fields.gosub_stack.push(ret_pc.min(max_pc));
        }

        let bounded_floats_len = snapshot.floats.len().min(FULL_VM_MAX_FLOATS);
        if let Some(bank) = rt.fields.floats.as_mut() {
            if bounded_floats_len <= bank.len() {
                let clear_end = bank.len().min(FULL_VM_MAX_FLOATS);
                bank[..clear_end].fill(0.0);
                for (dst, &src) in bank[..bounded_floats_len]
                    .iter_mut()
                    .zip(snapshot.floats.iter().take(bounded_floats_len))
                {
                    if src.is_finite() {
                        *dst = src;
                    }
                }
            } else {
                let mut resized = vec![0.0f32; bounded_floats_len].into_boxed_slice();
                for (dst, &src) in resized
                    .iter_mut()
                    .zip(snapshot.floats.iter().take(bounded_floats_len))
                {
                    if src.is_finite() {
                        *dst = src;
                    }
                }
                rt.fields.float_count = resized.len() as u32;
                rt.fields.floats = Some(resized);
            }
        } else if bounded_floats_len > 0 {
            let mut allocated = vec![0.0f32; bounded_floats_len].into_boxed_slice();
            for (dst, &src) in allocated
                .iter_mut()
                .zip(snapshot.floats.iter().take(bounded_floats_len))
            {
                if src.is_finite() {
                    *dst = src;
                }
            }
            rt.fields.float_count = allocated.len() as u32;
            rt.fields.floats = Some(allocated);
        }

        let bounded_actors_len = snapshot.actor_reg_names.len().min(FULL_VM_MAX_REG_REFS);
        if let Some(bank) = rt.fields.actors.as_mut() {
            if bounded_actors_len <= bank.len() {
                // Overwrite only the snapshot prefix so trailing slots beyond
                // `snapshot.actor_reg_names.len()` (e.g. > `FULL_VM_MAX_REG_REFS`)
                // are preserved instead of wiped.
                for (dst, opt_name) in bank[..bounded_actors_len]
                    .iter_mut()
                    .zip(snapshot.actor_reg_names.iter().take(bounded_actors_len))
                {
                    *dst = match opt_name.as_deref().and_then(&mut resolve_actor_by_name) {
                        Some(id) => RuntimeReferenceSlot::Reference(id),
                        None => RuntimeReferenceSlot::Empty,
                    };
                }
            } else {
                let mut resized =
                    vec![RuntimeReferenceSlot::Empty; bounded_actors_len].into_boxed_slice();
                for (dst, opt_name) in resized
                    .iter_mut()
                    .zip(snapshot.actor_reg_names.iter().take(bounded_actors_len))
                {
                    if let Some(name) = opt_name.as_deref() {
                        if let Some(id) = resolve_actor_by_name(name) {
                            *dst = RuntimeReferenceSlot::Reference(id);
                        }
                    }
                }
                rt.fields.actor_count = resized.len() as u32;
                rt.fields.actors = Some(resized);
            }
        } else if bounded_actors_len > 0 {
            let mut allocated =
                vec![RuntimeReferenceSlot::Empty; bounded_actors_len].into_boxed_slice();
            for (dst, opt_name) in allocated
                .iter_mut()
                .zip(snapshot.actor_reg_names.iter().take(bounded_actors_len))
            {
                if let Some(name) = opt_name.as_deref() {
                    if let Some(id) = resolve_actor_by_name(name) {
                        *dst = RuntimeReferenceSlot::Reference(id);
                    }
                }
            }
            rt.fields.actor_count = allocated.len() as u32;
            rt.fields.actors = Some(allocated);
        }

        let bounded_frames_len = snapshot.frame_reg_names.len().min(FULL_VM_MAX_REG_REFS);
        if let Some(bank) = rt.fields.frames.as_mut() {
            if bounded_frames_len <= bank.len() {
                // Overwrite only the snapshot prefix so trailing slots beyond
                // `snapshot.frame_reg_names.len()` (e.g. > `FULL_VM_MAX_REG_REFS`)
                // are preserved instead of wiped.
                for (dst, opt_name) in bank[..bounded_frames_len]
                    .iter_mut()
                    .zip(snapshot.frame_reg_names.iter().take(bounded_frames_len))
                {
                    *dst = match opt_name.as_deref().and_then(&mut resolve_frame_by_name) {
                        Some(id) => RuntimeReferenceSlot::Reference(id),
                        None => RuntimeReferenceSlot::Empty,
                    };
                }
            } else {
                let mut resized =
                    vec![RuntimeReferenceSlot::Empty; bounded_frames_len].into_boxed_slice();
                for (dst, opt_name) in resized
                    .iter_mut()
                    .zip(snapshot.frame_reg_names.iter().take(bounded_frames_len))
                {
                    if let Some(name) = opt_name.as_deref() {
                        if let Some(id) = resolve_frame_by_name(name) {
                            *dst = RuntimeReferenceSlot::Reference(id);
                        }
                    }
                }
                rt.fields.frame_count = resized.len() as u32;
                rt.fields.frames = Some(resized);
            }
        } else if bounded_frames_len > 0 {
            let mut allocated =
                vec![RuntimeReferenceSlot::Empty; bounded_frames_len].into_boxed_slice();
            for (dst, opt_name) in allocated
                .iter_mut()
                .zip(snapshot.frame_reg_names.iter().take(bounded_frames_len))
            {
                if let Some(name) = opt_name.as_deref() {
                    if let Some(id) = resolve_frame_by_name(name) {
                        *dst = RuntimeReferenceSlot::Reference(id);
                    }
                }
            }
            rt.fields.frame_count = allocated.len() as u32;
            rt.fields.frames = Some(allocated);
        }

        true
    }
}
