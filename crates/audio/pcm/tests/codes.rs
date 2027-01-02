use transit_audio_pcm::{CodeError, SignedWidth};

const WIDTH: SignedWidth = SignedWidth::new(19).unwrap();
const DESCRIPTION: (u8, usize, bool, bool) = (WIDTH.bits(), WIDTH.bytes(), WIDTH.contains(-262_144), WIDTH.contains(262_144));

#[test]
fn width_contract() {
    fn traits<T: Copy + Clone + std::fmt::Debug + Eq + PartialEq>() {}
    traits::<SignedWidth>();
    traits::<CodeError>();
    assert_eq!(DESCRIPTION, (19, 3, true, false));
    for bits in 0..=u8::MAX {
        if !(4..=32).contains(&bits) {
            assert_eq!(SignedWidth::new(bits), None);
            continue;
        }
        let width = SignedWidth::new(bits).unwrap();
        assert_eq!(width.bits(), bits);
        assert_eq!(width.bytes(), usize::from(bits).div_ceil(8));
        let scale = 1_i64 << (bits - 1);
        for code in [-scale - 1, -scale, -1, 0, 1, scale - 1, scale] {
            if let Ok(value) = i32::try_from(code) {
                assert_eq!(width.contains(value), (-scale..scale).contains(&code));
            }
        }
    }
}

fn samples(bits: u8) -> Vec<i32> {
    let scale = 1_i64 << (bits - 1);
    let mut codes = Vec::new();
    let mut add = |n| {
        if (-scale..scale).contains(&n) {
            codes.push(i32::try_from(n).unwrap());
        }
    };
    for n in -512..=512 {
        add(n);
    }
    for exponent in 0..bits {
        let base = 1_i64 << exponent;
        for offset in -3..=3 {
            add(base + offset);
            add(-base + offset);
        }
        // Consecutive midpoints exercise both even and odd lower significands.
        if exponent >= 24 {
            let half = 1_i64 << (exponent - 24);
            for midpoint in [base + half, base + 3 * half, 2 * base - half] {
                for n in midpoint - 1..=midpoint + 1 {
                    add(n);
                    add(-n);
                }
            }
        }
    }
    codes
}

#[test]
fn normalize_matches_exact_binary64_ratio() {
    for bits in 4..=32 {
        let width = SignedWidth::new(bits).unwrap();
        let codes = samples(bits);
        let mut amplitudes = vec![f32::NAN; codes.len()];
        width.normalize(&codes, &mut amplitudes).unwrap();
        // Both operands and their quotient are exact in binary64.
        let scale = f64::from(1_u32 << (bits - 1));
        for (&code, actual) in codes.iter().zip(amplitudes) {
            let expected = (f64::from(code) / scale) as f32;
            assert_eq!(actual.to_bits(), expected.to_bits(), "{bits} bits, {code}");
        }
    }
}

#[test]
fn packed_chunks_match_base_256_digits() {
    for bits in 4..=32 {
        let width = SignedWidth::new(bits).unwrap();
        let left = samples(bits);
        let right: Vec<_> = left.iter().copied().rev().collect();
        let mut center = vec![0; left.len() + 1];
        center[..left.len()].fill(-1);
        let planes: [&[i32]; 3] = [&left, &center, &right];
        let mut expected = Vec::new();
        for frame in 0..left.len() {
            for plane in planes {
                let mut value = i64::from(plane[frame]);
                for _ in 0..width.bytes() {
                    expected.push(value.rem_euclid(256) as u8);
                    value = value.div_euclid(256);
                }
            }
        }
        for frames in [1, 17, left.len()] {
            let stride = planes.len() * width.bytes();
            let mut scratch = vec![0xa5; frames * stride + 2];
            for (chunk, bytes) in expected.chunks(frames * stride).enumerate() {
                scratch.fill(0xa5);
                width.pack_le(&planes, chunk * frames, &mut scratch[1..=bytes.len()]).unwrap();
                assert_eq!(&scratch[1..=bytes.len()], bytes, "{bits} bits, chunk {chunk}");
                assert_eq!(scratch[0], 0xa5);
                assert_eq!(scratch[bytes.len() + 1], 0xa5);
            }
        }
    }
}

fn reject(width: SignedWidth, planes: &[&[i32]], first: usize, len: usize, error: CodeError) {
    let mut output = vec![0xa5; len];
    assert_eq!(width.pack_le(planes, first, &mut output), Err(error));
    assert_eq!(output, vec![0xa5; len]);
}

#[test]
fn shape_before_bounds_and_empty_ranges() {
    for bits in 4..=32 {
        let width = SignedWidth::new(bits).unwrap();
        let planes: [&[i32]; 2] = [&[1, 2], &[3]];
        let stride = 2 * width.bytes();
        reject(width, &[], usize::MAX, 1, CodeError::NoChannels);
        reject(width, &[], 0, 0, CodeError::NoChannels);
        reject(width, &planes, 2, stride + 1, CodeError::Shape);
        reject(width, &planes, usize::MAX, stride, CodeError::Shape);
        reject(width, &planes, usize::MAX, 0, CodeError::Bounds);
        reject(width, &planes, 2, 0, CodeError::Bounds);
        reject(width, &planes, 0, 2 * stride, CodeError::Bounds);
        width.pack_le(&planes, 1, &mut []).unwrap();
        width.pack_le(&[&[]], 0, &mut []).unwrap();
        width.normalize(&[], &mut []).unwrap();
        for len in [1, 3] {
            let mut output = vec![-0.0_f32; len];
            assert_eq!(width.normalize(&[i32::MAX, 1], &mut output), Err(CodeError::Shape));
            assert!(output.iter().all(|v| v.to_bits() == (-0.0_f32).to_bits()));
        }
    }
}

#[test]
fn range_checks_are_ordered_atomic_and_local() {
    for bits in 4..32 {
        let width = SignedWidth::new(bits).unwrap();
        let scale = 1_i32 << (bits - 1);
        for bad in [-scale - 1, scale] {
            let a = [bad, 1, 2, bad];
            let b = [bad, 0, bad, 0, bad];
            let stride = 3 * width.bytes();
            reject(width, &[&a, &b, &b[..3]], 1, 3 * stride, CodeError::Bounds);
            reject(width, &[&a, &b, &b], 1, 3 * stride, CodeError::OutOfRange { frame: 2, channel: 1 });
            reject(width, &[&a, &a, &b], 1, 2 * stride, CodeError::OutOfRange { frame: 2, channel: 2 });
            let mut output = vec![0xa5; stride];
            width.pack_le(&[&a, &b, &b], 1, &mut output).unwrap();
            assert_eq!(output[0], 1);
            assert!(output[1..].iter().all(|&v| v == 0));
            let mut amplitudes = [5.0; 3];
            assert_eq!(width.normalize(&[0, 1, bad], &mut amplitudes), Err(CodeError::OutOfRange { frame: 2, channel: 0 }));
            assert_eq!(amplitudes, [5.0; 3]);
        }
    }
}
