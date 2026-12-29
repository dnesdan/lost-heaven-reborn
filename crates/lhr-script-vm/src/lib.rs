//! Pure-std script VM frontend: parser, parameter decoders, instruction table,
//! compiler, and named script registry.
// Tests build exact native flag words as all-ones masks (`u32::MAX & !FLAG`)
// so each cleared bit stays visible; production code keeps the lint.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::identity_op))]

pub mod named_script;
pub mod program_compiler;
pub mod program_entity_parameters;
pub mod program_instructions;
pub mod program_parameters;
pub mod program_parser;
pub mod program_zero_parameters;
