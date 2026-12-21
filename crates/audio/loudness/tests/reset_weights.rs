//! Black-box transition checks. Only the subject receives reset requests.
use transit_audio_loudness::Integrated;

fn same<const N: usize>(subject: &Integrated<N>, control: &Integrated<N>) {
    assert_eq!(subject.gated_blocks(), control.gated_blocks());
    assert_eq!(subject.integrated_lufs().map(f32::to_bits), control.integrated_lufs().map(f32::to_bits));
}

fn advance<const N: usize>(subject: &mut Integrated<N>, control: &mut Integrated<N>, frame: [f32; N], frames: usize) {
    same(subject, control);
    for i in 1..=frames {
        let before = control.gated_blocks();
        subject.push(&frame);
        control.push(&frame);
        assert_eq!(subject.gated_blocks(), control.gated_blocks(), "frame {i}");
        if before != control.gated_blocks() || i == frames {
            same(subject, control);
        }
    }
}

#[test]
fn stereo_to_surround_and_back_with_partial_steps() {
    // A half-frame tie rounds the step to 101 frames. Keep all 16 lanes
    // driven so muted channels, including LFE, affect the result if leaked.
    let mut stereo = [0.; 16];
    stereo[..2].fill(1.);
    let mut surround = stereo;
    surround[2..6].copy_from_slice(&[1., 0., 1.41, 1.41]);
    let mut subject = Integrated::new(1_005, [0.; 16]).unwrap();
    for weights in [stereo, surround, stereo] {
        let mut fresh = Integrated::new(1_005, weights).unwrap();
        assert!(subject.reset_with_weights(weights));
        let frame = std::array::from_fn(|i| (i + 1) as f32 / 16.);
        advance(&mut subject, &mut fresh, frame, 403);
        assert_eq!(subject.gated_blocks(), 0);
        advance(&mut subject, &mut fresh, frame, 1);
        assert_eq!(subject.gated_blocks(), 1);
        advance(&mut subject, &mut fresh, [-0.125; 16], 239);
        assert_eq!(subject.gated_blocks(), 3);
        assert!(subject.integrated_lufs().is_some());
    }
    subject.reset();
    let mut fresh = Integrated::new(1_005, stereo).unwrap();
    advance(&mut subject, &mut fresh, [1.; 16], 404);
}

#[test]
fn identical_weights_clear_partial_gated_and_above_range_history() {
    for (level, frames, blocks, readable) in [(1., 399, 0, false), (0., 425, 0, false), (1., 499, 1, true), (35., 499, 1, false)] {
        let mut subject = Integrated::new(1_000, [1.]).unwrap();
        for _ in 0..frames {
            subject.push(&[level]);
        }
        assert_eq!(subject.gated_blocks(), blocks);
        assert_eq!(subject.integrated_lufs().is_some(), readable);
        assert!(subject.reset_with_weights([1.]));
        let mut fresh = Integrated::new(1_000, [1.]).unwrap();
        // Adjacent samples straddling the strict absolute gate from pins.rs.
        advance(&mut subject, &mut fresh, [f32::from_bits(0x39b385e3)], 400);
        assert_eq!(subject.gated_blocks(), 0);
        advance(&mut subject, &mut fresh, [f32::from_bits(0x39b385e4)], 400);
        assert!(subject.integrated_lufs().is_some());
    }
}

#[test]
fn rejected_lane_preserves_history_phase_partial_energy_and_weights() {
    for bad in [-f32::from_bits(1), -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for lane in 0..64 {
            let weights = [1.; 64];
            let mut subject = Integrated::new(1_000, weights).unwrap();
            let mut control = Integrated::new(1_000, weights).unwrap();
            advance(&mut subject, &mut control, [0.125; 64], 400);
            advance(&mut subject, &mut control, [0.25; 64], 237);
            let mut proposed = [0.; 64];
            proposed[lane] = bad;
            assert!(!subject.reset_with_weights(proposed), "lane {lane}, weight {bad}");
            advance(&mut subject, &mut control, [0.; 64], 63);
            advance(&mut subject, &mut control, [0.0625; 64], 500);
        }
    }
}

#[test]
fn rejection_before_the_first_window_preserves_the_pending_gate_decision() {
    let mut subject = Integrated::new(1_000, [1.]).unwrap();
    let mut control = Integrated::new(1_000, [1.]).unwrap();
    advance(&mut subject, &mut control, [0.], 300);
    advance(&mut subject, &mut control, [1.], 99);
    assert!(!subject.reset_with_weights([-1.]));
    advance(&mut subject, &mut control, [0.], 1);
    assert_eq!(subject.gated_blocks(), 1);
}

#[test]
fn rejection_preserves_unreadable_history_until_the_relative_gate_recovers() {
    let mut subject = Integrated::new(1_000, [1.]).unwrap();
    let mut control = Integrated::new(1_000, [1.]).unwrap();
    advance(&mut subject, &mut control, [35.], 400);
    assert_eq!(subject.gated_blocks(), 1);
    assert_eq!(subject.integrated_lufs(), None);
    assert!(!subject.reset_with_weights([f32::NAN]));
    advance(&mut subject, &mut control, [0.], 400);
    assert_eq!(subject.gated_blocks(), 4);
    assert!(subject.integrated_lufs().is_some());
}

#[test]
fn valid_extremes_reweight_the_last_lane_at_capacity() {
    let mut subject = Integrated::new(1_000, [1.; 64]).unwrap();
    // Scale the two positive extremes by 2^74 and 2^-64 respectively
    // to bring their weighted sample energies inside the readable range.
    let large = f32::from_bits((127 + 74) << 23);
    let small = f32::from_bits((127 - 64) << 23);
    for (weight, sample) in [(0., f32::MAX), (-0., f32::MIN), (f32::from_bits(1), large), (f32::MAX, small)] {
        let mut weights = [0.; 64];
        weights[63] = weight;
        let mut frame = [f32::MAX; 64];
        frame[63] = sample;
        let mut fresh = Integrated::new(1_000, weights).unwrap();
        assert!(subject.reset_with_weights(weights));
        advance(&mut subject, &mut fresh, frame, 400);
        assert_eq!(subject.integrated_lufs().is_some(), weight > 0.);
    }
}
