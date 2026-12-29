//! Bounded rotation branch of original LS3DF evaluator RVA 0x1d320.
//!
//! LS3DF SHA256 e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6.
//! Descriptive sampling adapters below cover one enabled rotation contribution,
//! before boundary handling, with no pose override. They normalize the result as
//! the original destination application does. They do not apply frame flags,
//! blend controller slots, dispatch notes, or reconstruct the whole evaluator.
//! Arithmetic assumes Game's x87 PC24, round-to-nearest control word 0x003f.

use lhr_assets::animation::RotationTrack;
use lhr_math_native::native_transform::SQuat;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RotationUnavailable {
    InvalidTrack,
    TimeOutsideVerifiedDomain,
    NumericDomain,
    /// Spherical branch is disabled, or its angle exceeds the verified 1.5 rad bound.
    SphericalInterpolation,
    /// A retained x87 result cannot be proved to round to one f32 value.
    RoundingUncertain,
}

// x87 PC24 has a wider exponent range than f32. Check EVERY intermediate,
// including ones which could subsequently return to the ordinary f32 range.
fn ordinary(value: f64) -> Result<f32, RotationUnavailable> {
    let rounded = value as f32;
    if !rounded.is_finite()
        || (rounded != 0. && !rounded.is_normal())
        || (rounded == 0. && value != 0.)
    {
        Err(RotationUnavailable::NumericDomain)
    } else {
        Ok(rounded)
    }
}
fn input(value: f32) -> Result<f32, RotationUnavailable> {
    ordinary(value as f64)
}
fn add(a: f32, b: f32) -> Result<f32, RotationUnavailable> {
    ordinary(a as f64 + b as f64)
}
fn sub(a: f32, b: f32) -> Result<f32, RotationUnavailable> {
    ordinary(a as f64 - b as f64)
}
fn mul(a: f32, b: f32) -> Result<f32, RotationUnavailable> {
    ordinary(a as f64 * b as f64)
}
fn div(a: f32, b: f32) -> Result<f32, RotationUnavailable> {
    ordinary(a as f64 / b as f64)
}

/// Original exported `S_quat::Slerp`, RVA 0x2fee0, restricted to its linear
/// branch and t in [0,1]. WXYZ inputs need not be unit quaternions. A negative
/// dot negates the second quaternion; no normalization occurs in this leaf.
/// The original unused boolean argument has no effect on this branch.
/// Wider angles return an availability error, never a substitute interpolation.
pub fn try_slerp_linear(
    first: SQuat,
    second: SQuat,
    fraction: f32,
) -> Result<SQuat, RotationUnavailable> {
    slerp(first, second, fraction, false)
}

/// Original exported `S_quat::Slerp`, RVA0x2fee0, including its spherical
/// branch for angles through 1.5 radians. The spherical weights preserve the
/// original FPATAN/FSIN and PC24 rounding sequence using outward enclosures.
/// Ambiguous rounding or wider angles return an availability error. Inputs
/// need not be unit length; the dot and every arithmetic intermediate must
/// remain ordinary f32 or zero. No normalization occurs in this leaf.
pub fn try_slerp(first: SQuat, second: SQuat, fraction: f32) -> Result<SQuat, RotationUnavailable> {
    slerp(first, second, fraction, true)
}

fn slerp(
    first: SQuat,
    second: SQuat,
    fraction: f32,
    spherical: bool,
) -> Result<SQuat, RotationUnavailable> {
    for value in first.wxyz.into_iter().chain(second.wxyz).chain([fraction]) {
        input(value)?;
    }
    if !(0. ..=1.).contains(&fraction) {
        return Err(RotationUnavailable::NumericDomain);
    }
    let a = first.wxyz;
    let mut b = second.wxyz;
    // Assembly starts with components2 and1, then0, then3.
    let dot = add(
        add(add(mul(b[2], a[2])?, mul(b[1], a[1])?)?, mul(b[0], a[0])?)?,
        mul(a[3], b[3])?,
    )?;
    if dot < 0. {
        b = b.map(|value| -value);
    }
    // FSUB is PC24; the comparison constant is the original DOUBLE 0.0001.
    let (complement, weight) = if sub(1., dot.abs())? as f64 > 0.0001_f64 {
        if !spherical {
            return Err(RotationUnavailable::SphericalInterpolation);
        }
        lhr_math_native::native_transform::native_trig::slerp_weights(dot.abs(), fraction).map_err(
            |error| match error {
                lhr_math_native::native_transform::MakeUnavailable::UnrecoveredAxisAngle => {
                    RotationUnavailable::SphericalInterpolation
                }
                lhr_math_native::native_transform::MakeUnavailable::RoundingUncertain => {
                    RotationUnavailable::RoundingUncertain
                }
                _ => RotationUnavailable::NumericDomain,
            },
        )?
    } else {
        (sub(1., fraction)?, fraction)
    };
    let mut result = [0.; 4];
    // Component3 and0 use the reverse addition order (signed-zero behavior).
    for component in [1, 2, 3, 0] {
        let left = mul(a[component], complement)?;
        let right = mul(b[component], weight)?;
        result[component] = if component < 3 && component != 0 {
            add(right, left)?
        } else {
            add(left, right)?
        };
    }
    Ok(SQuat { wxyz: result })
}

/// Guarded adapter to the already reconstructed `S_quat::Normalize` RVA30140.
/// Degenerate quaternions retain the native X, Z, Y axis-selection behavior.
fn normalize(mut quaternion: SQuat) -> Result<SQuat, RotationUnavailable> {
    let [w, x, y, z] = quaternion.wxyz;
    for value in quaternion.wxyz {
        input(value)?;
    }
    let squared = add(add(add(mul(w, w)?, mul(x, x)?)?, mul(y, y)?)?, mul(z, z)?)?;
    if squared <= 1e-8 {
        quaternion.wxyz[0] = 0.;
        let axis = if x != 0. {
            1
        } else if z != 0. {
            3
        } else {
            2
        };
        quaternion.wxyz[axis] = if quaternion.wxyz[axis] < 0. { -1. } else { 1. };
    } else if sub(squared, 1.)?.abs() as f64 >= 1e-8_f32 as f64 {
        let length = ordinary((squared as f64).sqrt())?;
        let reciprocal = div(1., length)?;
        for axis in [1, 2, 3, 0] {
            quaternion.wxyz[axis] = mul(quaternion.wxyz[axis], reciprocal)?;
        }
    }
    Ok(quaternion)
}

/// Sample one actual 5DS rotation channel and normalize the destination value.
pub fn sample_rotation_channel(
    track: &RotationTrack,
    current_ms: u32,
) -> Result<SQuat, RotationUnavailable> {
    sample_rotation_keys(track.key_times(), track.key_values(), current_ms)
}

/// Slice adapter for caller-owned records, in original WXYZ order. Nondecreasing
/// key times and nonnegative samples through frame 65535 are admitted.
/// Selection uses integer time/40; the interpolation fraction separately uses
/// the original f32 0.025 constant. Thus an exact key time can still execute
/// Slerp, and times before/after the track clamp without looping.
pub fn sample_rotation_keys(
    times: &[u16],
    values: &[[f32; 4]],
    current_ms: u32,
) -> Result<SQuat, RotationUnavailable> {
    if times.is_empty()
        || times.len() != values.len()
        || times.len() > u16::MAX as usize
        || !times.is_sorted()
    {
        return Err(RotationUnavailable::InvalidTrack);
    }
    if current_ms > u16::MAX as u32 * 40 + 39 {
        return Err(RotationUnavailable::TimeOutsideVerifiedDomain);
    }
    let frame = (current_ms / 40) as u16;
    let last = times.len() - 1;
    let sampled = if frame < times[0] {
        SQuat { wxyz: values[0] }
    } else if frame >= times[last] {
        SQuat { wxyz: values[last] }
    } else {
        // mafia-re 2a0d9f5 ls3df/I3D/anim/I3d_interpolator.cpp:143-166
        // The first strictly later key ends this interval. A run of equal
        // times is approached through its first value and left from its last.
        // Thus times[left] <= frame < times[right] even at a repeated key.
        let right = times.partition_point(|&time| time <= frame);
        let left = right - 1;
        let frame_time = mul(current_ms as f32, f32::from_bits(0x3ccc_cccd))?;
        let numerator = sub(frame_time, f32::from(times[left]))?;
        let fraction = div(numerator, f32::from(times[right] - times[left]))?;
        try_slerp(
            SQuat { wxyz: values[left] },
            SQuat {
                wxyz: values[right],
            },
            fraction,
        )?
    };
    normalize(sampled)
}

#[cfg(test)]
mod tests {
    use super::*;
    type SlerpCase = ([u32; 4], [u32; 4], u32, [u32; 4]);

    #[test]
    fn synthetic_inputs_match_original_slerp_component_bits() {
        // Private original-PC oracle, CW003f; seeded synthetic inputs only.
        let cases: [SlerpCase; 3] = [
            (
                [0x3ee4b720, 0xbbf0f444, 0xbeb8fce9, 0x3f5185be],
                [0x3ee58180, 0xbbeed766, 0xbeb9e04f, 0x3f511c0a],
                0x3e800000,
                [0x3ee4e9b8, 0xbbf06d0c, 0xbeb935c3, 0x3f516b50],
            ),
            (
                [0xbe2a6fb6, 0xbf69c08e, 0xbe2fc436, 0xbea91c17],
                [0xbe28a284, 0xbf69dc9a, 0xbe2f7b04, 0xbea9078f],
                0x3f000000,
                [0xbe29891d, 0xbf69ce94, 0xbe2f9f9d, 0xbea911d3],
            ),
            (
                [0xbe9d0fdc, 0xbd31f97c, 0xbf2bf6f1, 0xbf2c426d],
                [0x3e9ca205, 0x3d393f3e, 0x3f2c1f8a, 0x3f2c2b35],
                0x3f7fbe77,
                [0xbe9ca221, 0xbd393d62, 0xbf2c1f80, 0xbf2c2b3b],
            ),
        ];
        for (a, b, fraction, expected) in cases {
            let actual = try_slerp_linear(
                SQuat {
                    wxyz: a.map(f32::from_bits),
                },
                SQuat {
                    wxyz: b.map(f32::from_bits),
                },
                f32::from_bits(fraction),
            )
            .unwrap();
            assert_eq!(actual.wxyz.map(f32::to_bits), expected);
        }
    }

    #[test]
    fn synthetic_spherical_inputs_match_original_including_endpoint_rounding() {
        // Original PC, CW003f, seeded synthetic inputs. The first case has t=0:
        // original FSIN/reciprocal arithmetic still changes all four components.
        let cases: [SlerpCase; 3] = [
            (
                [0x3c8c085e, 0x3e99a5a9, 0xbeb97d9a, 0xbf61dc7a],
                [0x3ea67398, 0xbf2be46d, 0x3ed181b1, 0xbf067f0e],
                0x00000000,
                [0x3c8c085d, 0x3e99a5a8, 0xbeb97d99, 0xbf61dc79],
            ),
            (
                [0x3df62b80, 0x3f3b7354, 0xbec0f4ef, 0x3f0ded65],
                [0xbe335a99, 0x3ebe18ec, 0x3eae95f2, 0x3f587f64],
                0x3f000000,
                [0xbcfc5724, 0x3f1e5c25, 0xbca4c580, 0x3f48ebe6],
            ),
            (
                [0xbf4c13e6, 0xbb334af9, 0x3eb69d6b, 0xbef967bb],
                [0x3f2541a8, 0xbf2cc1c7, 0x3eae136e, 0x3de3157b],
                0x3e800000,
                [0xbf5b0318, 0x3e50f6d0, 0x3e43167a, 0xbedf4400],
            ),
        ];
        for (a, b, fraction, expected) in cases {
            let first = SQuat {
                wxyz: a.map(f32::from_bits),
            };
            let second = SQuat {
                wxyz: b.map(f32::from_bits),
            };
            let fraction = f32::from_bits(fraction);
            assert_eq!(
                try_slerp_linear(first, second, fraction),
                Err(RotationUnavailable::SphericalInterpolation)
            );
            assert_eq!(
                try_slerp(first, second, fraction)
                    .unwrap()
                    .wxyz
                    .map(f32::to_bits),
                expected
            );
        }
    }

    #[test]
    fn spherical_adapter_and_reduced_argument_rejection() {
        let a = SQuat {
            wxyz: [1., 0., 0., 0.],
        };
        let b = SQuat {
            wxyz: [0.5, 0.75, 0., 0.],
        };
        // Original Slerp followed by original Normalize, on the physical PC.
        assert_eq!(
            sample_rotation_keys(&[0, 10], &[a.wxyz, b.wxyz], 100)
                .unwrap()
                .wxyz
                .map(f32::to_bits),
            [0x3f795fbb, 0x3e67783e, 0, 0]
        );
        assert_eq!(
            try_slerp(
                a,
                SQuat {
                    wxyz: [0., 1., 0., 0.]
                },
                0.5
            ),
            Err(RotationUnavailable::SphericalInterpolation)
        );
        assert_eq!(
            try_slerp(a, b, -0.25),
            Err(RotationUnavailable::NumericDomain)
        );
    }

    #[test]
    fn antipodal_linear_branch_is_not_normalized_by_the_leaf() {
        let a = SQuat {
            wxyz: [2., 0., -0., 0.],
        };
        let b = SQuat {
            wxyz: [-2., -0., 0., -0.],
        };
        assert_eq!(try_slerp_linear(a, b, 0.25).unwrap().wxyz[0], 2.);
        assert_eq!(
            sample_rotation_keys(&[0, 10], &[a.wxyz, b.wxyz], 100)
                .unwrap()
                .wxyz[0],
            1.
        );
    }

    #[test]
    fn endpoints_normalize_and_degenerate_axis_selection_is_native() {
        let keys = [[0., 0., 0., 0.], [2., 0., 0., 0.]];
        assert_eq!(
            sample_rotation_keys(&[2, 3], &keys, 0).unwrap().wxyz,
            [0., 0., 1., 0.]
        );
        assert_eq!(
            sample_rotation_keys(&[2, 3], &keys, 200).unwrap().wxyz,
            [1., 0., 0., 0.]
        );
    }

    #[test]
    fn adjacent_repeated_frames_keep_distinct_incoming_and_outgoing_rotations() {
        let times = [0, 0, 1, 1, 1, 2, 2];
        // Non-unit inputs keep both intervals linear. Each midpoint has
        // components 3 and 4 before normalization. The middle NaN is never read.
        let keys = [
            [0., 0., 0., 1.],
            [3., 0., 0., 0.],
            [3., 8., 0., 0.],
            [f32::NAN; 4],
            [0., 0., 3., 0.],
            [0., 0., 3., 8.],
            [0., 2., 0., 0.],
        ];
        for (ms, expected) in [
            (0, [1., 0., 0., 0.]),
            (20, [0.6, 0.8, 0., 0.]),
            (40, [0., 0., 1., 0.]),
            (60, [0., 0., 0.6, 0.8]),
            (80, [0., 1., 0., 0.]),
            (81, [0., 1., 0., 0.]),
        ] {
            let sample = sample_rotation_keys(&times, &keys, ms).unwrap();
            assert_eq!(
                sample.wxyz.map(f32::to_bits),
                expected.map(f32::to_bits),
                "{ms} ms"
            );
        }
    }

    #[test]
    fn coincident_endpoints_clamp_to_opposite_keys_at_the_last_frame() {
        let times = [u16::MAX; 2];
        let keys = [[2., 0., 0., 0.], [0., 0., -2., 0.]];
        let start = u32::from(u16::MAX) * 40;
        let sample = |ms| sample_rotation_keys(&times, &keys, ms).map(|q| q.wxyz);
        assert_eq!(sample(start - 1), Ok([1., 0., 0., 0.]));
        assert_eq!(sample(start), Ok([0., 0., -1., 0.]));
        assert_eq!(sample(start + 39), Ok([0., 0., -1., 0.]));
        assert_eq!(
            sample(start + 40),
            Err(RotationUnavailable::TimeOutsideVerifiedDomain)
        );
    }

    #[test]
    fn exact_repeated_key_still_runs_slerp_on_the_outgoing_pair() {
        let a = [1., 0., 0., 0.];
        let b = [0., 1., 0., 0.];
        let keys = [a, [f32::NAN; 4], b, a];
        let sample = |ms| sample_rotation_keys(&[0, 1, 1, 2], &keys, ms);
        assert_eq!(sample(39), Err(RotationUnavailable::NumericDomain));
        // At fraction zero, the orthogonal pair still exceeds the angle bound.
        for ms in [40, 41] {
            assert_eq!(sample(ms), Err(RotationUnavailable::SphericalInterpolation));
        }
        assert_eq!(sample(80), Ok(SQuat { wxyz: a }));
    }

    #[test]
    fn repeated_times_preserve_track_shape_and_count_guards() {
        let max = usize::from(u16::MAX);
        let times = vec![0; max + 1];
        let keys = vec![[1., 0., 0., 0.]; max + 1];
        let invalid = Err(RotationUnavailable::InvalidTrack);
        assert_eq!(sample_rotation_keys(&[], &[], 0), invalid);
        assert_eq!(sample_rotation_keys(&[0, 0], &keys[..1], 0), invalid);
        assert_eq!(sample_rotation_keys(&[0, 2, 2, 1], &keys[..4], 0), invalid);
        assert_eq!(sample_rotation_keys(&times, &keys, 0), invalid);
        assert_eq!(
            sample_rotation_keys(&times[..max], &keys[..max], 0),
            Ok(SQuat {
                wxyz: keys[max - 1]
            })
        );
    }

    #[test]
    fn unavailable_paths_and_extended_exponent_edges_fail_explicitly() {
        let a = SQuat {
            wxyz: [1., 0., 0., 0.],
        };
        let b = SQuat {
            wxyz: [0., 1., 0., 0.],
        };
        assert_eq!(
            try_slerp_linear(a, b, 0.5),
            Err(RotationUnavailable::SphericalInterpolation)
        );
        assert_eq!(
            sample_rotation_keys(&[2, 1], &[a.wxyz; 2], 0),
            Err(RotationUnavailable::InvalidTrack)
        );
        assert_eq!(
            sample_rotation_keys(&[0], &[a.wxyz], 2_621_440),
            Err(RotationUnavailable::TimeOutsideVerifiedDomain)
        );
        assert_eq!(
            mul(f32::MIN_POSITIVE, 0.5),
            Err(RotationUnavailable::NumericDomain)
        );
        assert_eq!(mul(f32::MAX, 2.), Err(RotationUnavailable::NumericDomain));
        assert!(try_slerp_linear(
            SQuat {
                wxyz: [f32::NAN; 4]
            },
            a,
            0.
        )
        .is_err());
    }
}
