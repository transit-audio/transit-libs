//! Independent consumer checks derived solely from timecode ADR 0001.
//! All reference data is generated here using exact integer inequalities
//! and chronological enumeration of label fields.

use Rate::*;
use transit_time_timecode::{Error, Label, Rate};

const RATES: [Rate; 15] =
    [Fps24, Fps25, Fps30, Fps48, Fps50, Fps60, Fps100, Fps120, Fps23_976, Fps29_97, Fps47_952, Fps59_94, Fps119_88, Fps29_97Drop, Fps59_94Drop];

fn cadence(rate: Rate) -> (u32, u32) {
    match rate {
        Fps24 => (24, 1),
        Fps25 => (25, 1),
        Fps30 => (30, 1),
        Fps48 => (48, 1),
        Fps50 => (50, 1),
        Fps60 => (60, 1),
        Fps100 => (100, 1),
        Fps120 => (120, 1),
        Fps23_976 => (24_000, 1001),
        Fps29_97 | Fps29_97Drop => (30_000, 1001),
        Fps47_952 => (48_000, 1001),
        Fps59_94 | Fps59_94Drop => (60_000, 1001),
        Fps119_88 => (120_000, 1001),
    }
}

fn base(rate: Rate) -> u8 {
    let (n, d) = cadence(rate);
    n.div_ceil(d) as u8
}

#[test]
fn public_contract() {
    fn traits<T: Copy + std::fmt::Debug + Eq>() {}
    traits::<Rate>();
    traits::<Error>();
    traits::<Label>();
    for (i, rate) in RATES.into_iter().enumerate() {
        assert!(!RATES[..i].contains(&rate));
        assert_eq!(rate.ratio(), cadence(rate), "{rate:?}");
    }
    assert_eq!(Fps29_97.first_sample(2, 48_000), Ok(3204));
    assert_eq!(Fps29_97.frame_at(3203, 48_000), Ok(1));
    assert_eq!(Fps24.first_sample(-1, 48_000), Ok(-2000));
}

fn check_boundary(rate: Rate, hz: u32, frame: i64) {
    let (n, d) = cadence(rate);
    let step = i128::from(n);
    let start = i128::from(frame) * i128::from(hz) * i128::from(d);
    let actual = rate.first_sample(frame, hz);
    if start <= (i128::from(i64::MIN) - 1) * step || start > i128::from(i64::MAX) * step {
        assert_eq!(actual, Err(Error::Overflow), "{rate:?} {hz} {frame}");
        return;
    }
    let s = actual.unwrap();
    let tick = i128::from(s) * step;
    assert!(tick - step < start && start <= tick, "{rate:?} {hz} {frame}");
    assert_eq!(rate.frame_at(s, hz), Ok(frame));
    if let Some(before) = s.checked_sub(1) {
        assert_eq!(rate.frame_at(before, hz), Ok(frame - 1));
    }
    if let Some(after) = s.checked_add(1) {
        assert_eq!(rate.frame_at(after, hz), Ok(frame));
    }
}

#[test]
fn sample_intervals_and_representable_limits() {
    for rate in RATES {
        let (n, d) = cadence(rate);
        for hz in [8000, 8001, 44_100, 48_000, 96_000, 767_999, 768_000] {
            let length = i128::from(hz) * i128::from(d);
            for sample in [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX] {
                let tick = i128::from(sample) * i128::from(n);
                let frame = rate.frame_at(sample, hz).unwrap();
                let start = i128::from(frame) * length;
                assert!((start..start + length).contains(&tick), "{rate:?} {hz} {sample}");
                for adjacent in frame - 1..=frame + 1 {
                    check_boundary(rate, hz, adjacent);
                }
            }
            for frame in (-121..=121).chain([i64::MIN, -1_000_000_001, 1_000_000_001, i64::MAX]) {
                check_boundary(rate, hz, frame);
            }
        }
        for hz in [0, 7999, 768_001, u32::MAX] {
            for value in [i64::MIN, 0, i64::MAX] {
                assert_eq!(rate.frame_at(value, hz), Err(Error::InvalidSampleRate));
                assert_eq!(rate.first_sample(value, hz), Err(Error::InvalidSampleRate));
            }
        }
    }
}

fn skipped(rate: Rate, minute: u8) -> u8 {
    match (rate, minute % 10) {
        (_, 0) => 0,
        (Fps29_97Drop, _) => 2,
        (Fps59_94Drop, _) => 4,
        _ => 0,
    }
}

fn hour(rate: Rate, hours: u64) -> impl Iterator<Item = Label> {
    let fps = base(rate);
    (0..60).flat_map(move |minutes| {
        (0..60).flat_map(move |seconds| {
            let first = if seconds == 0 { skipped(rate, minutes) } else { 0 };
            (first..fps).map(move |frames| Label { negative: false, hours, minutes, seconds, frames })
        })
    })
}

fn check_label(rate: Rate, frame: i64, expected: Label) {
    assert_eq!(rate.label(frame), expected, "{rate:?} {frame}");
    assert_eq!(rate.frame_number(expected), Ok(frame), "{rate:?} {expected:?}");
}

#[test]
fn elapsed_labels_and_signed_limits() {
    for rate in RATES {
        let count = match rate {
            Fps29_97Drop => 107_892,
            Fps59_94Drop => 215_784,
            _ => 3600 * u64::from(base(rate)),
        };
        let mut next = 0;
        for label in hour(rate, 0) {
            check_label(rate, next, label);
            if next != 0 {
                check_label(rate, -next, Label { negative: true, ..label });
            } else {
                assert_eq!(rate.frame_number(Label { negative: true, ..label }), Ok(0));
            }
            next += 1;
        }
        assert_eq!(next as u64, count);
        for hours in [1, 24, 100] {
            let start = (hours * count) as i64;
            for (offset, label) in hour(rate, hours).take(2).enumerate() {
                let frame = start + offset as i64;
                check_label(rate, frame, label);
                check_label(rate, -frame, Label { negative: true, ..label });
            }
        }
        for frame in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
            let magnitude = frame.unsigned_abs();
            let mut labels = hour(rate, magnitude / count);
            let label = labels.nth((magnitude % count) as usize).unwrap();
            check_label(rate, frame, Label { negative: frame < 0, ..label });
            if frame == i64::MIN {
                assert_eq!(rate.frame_number(label), Err(Error::Overflow));
                let beyond = labels.next().unwrap_or_else(|| hour(rate, label.hours + 1).next().unwrap());
                assert_eq!(rate.frame_number(Label { negative: true, ..beyond }), Err(Error::Overflow));
            }
        }
    }
}

#[test]
fn field_checks_precede_skips_and_overflow() {
    for rate in RATES {
        for negative in [false, true] {
            for hours in [0, u64::MAX] {
                let label = Label { negative, hours, minutes: 1, seconds: 0, frames: 0 };
                for invalid in [
                    Label { minutes: 60, ..label },
                    Label { minutes: 61, ..label },
                    Label { seconds: 60, ..label },
                    Label { frames: base(rate), ..label },
                    Label { frames: u8::MAX, ..label },
                ] {
                    assert_eq!(rate.frame_number(invalid), Err(Error::InvalidField));
                }
                for minutes in 0..60 {
                    for frames in 0..skipped(rate, minutes) {
                        assert_eq!(rate.frame_number(Label { minutes, frames, ..label }), Err(Error::SkippedLabel));
                    }
                }
                if hours == u64::MAX {
                    assert_eq!(rate.frame_number(Label { minutes: 0, ..label }), Err(Error::Overflow));
                }
            }
        }
    }
}

#[test]
fn signed_divisor_transitions() {
    for rate in RATES {
        let (n, d) = cadence(rate);
        for hz in [8_000, 44_101, 768_000] {
            let length = i64::from(hz) * i64::from(d);
            for q in [-1_000_001, -1, 0, 1, 1_000_001] {
                for offset in -1..=1 {
                    let sample = q * length + offset;
                    let frame = rate.frame_at(sample, hz).unwrap();
                    let tick = i128::from(sample) * i128::from(n);
                    let start = i128::from(frame) * i128::from(length);
                    assert!((start..start + i128::from(length)).contains(&tick), "{rate:?} {hz} {sample}");
                    check_boundary(rate, hz, q * i64::from(n) + offset);
                }
            }
        }
    }
}
