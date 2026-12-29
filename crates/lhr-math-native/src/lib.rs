//! Native PC24/x87 math, matrix/transform arithmetic, C strings, CPU info,
//! and CRT light RNG primitives.
// Tests build exact native flag words as all-ones masks (`u32::MAX & !FLAG`)
// so each cleared bit stays visible; production code keeps the lint.
#![cfg_attr(test, allow(clippy::identity_op))]

pub mod c_str;
pub mod cpu_info;
pub mod light_crt_random;
pub mod native_matrix;
pub mod native_precision;
pub mod native_transform;
