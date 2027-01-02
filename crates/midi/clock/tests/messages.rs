use transit_midi_clock::{Settings, source::*, wire::*};

fn source() -> Source {
    Source::new(1, Settings::new(4, 1_250_000, None).unwrap())
}
fn ctrl(message: Message, w: u64) -> Input {
    Input::Control { message, watermark: Some(w) }
}
fn clock(serial: u64, stamp_ns: u64) -> Input {
    Input::Clock { serial, stamp_ns }
}

#[test]
fn every_wire_value_and_unrelated_status() {
    for p in 0u16..16384 {
        let pos = SongPosition::new(p).unwrap();
        let wire = [0xf2, (p % 128) as u8, (p / 128) as u8];
        let m = Message::Position(pos);
        assert_eq!(m.encode().bytes(), wire);
        assert_eq!(Message::decode(&wire), Ok(m));
        assert_eq!(SongPosition::from_ticks(u32::from(p) * 240), Some(pos));
        assert_eq!(SongPosition::from_pulses(u32::from(p) * 6), Some(pos));
        assert_eq!(SongPosition::from_ticks(pos.ticks() + 1), None);
        assert_eq!(SongPosition::from_pulses(pos.pulses() + 1), None);
    }
    assert_eq!(SongPosition::new(16384), None);
    assert_eq!(SongPosition::from_ticks(16384 * 240), None);
    assert_eq!(Message::decode(&[]), Err(DecodeError::Empty));
    for status in 0u8..=255 {
        let result = Message::decode(&[status]);
        match status {
            0..=127 => assert_eq!(result, Err(DecodeError::DataAsStatus)),
            0xf2 => assert_eq!(result, Err(DecodeError::Length)),
            0xf8 | 0xfa | 0xfb | 0xfc => {
                assert_eq!(result.unwrap().encode().bytes(), [status]);
                assert_eq!(Message::decode(&[status, 0]), Err(DecodeError::Length));
            }
            _ => assert_eq!(result, Err(DecodeError::Unrelated(status))),
        }
        if status >= 128 {
            assert_eq!(Message::decode(&[0xf2, status, status]), Err(DecodeError::InvalidData(1)));
            assert_eq!(Message::decode(&[0xf2, 0, status]), Err(DecodeError::InvalidData(2)));
        }
    }
}

#[test]
fn intent_boundary_orders() {
    use Message::*;
    let f = Position(SongPosition::new(42).unwrap());
    for (list, intent, location, kind) in [
        (vec![Stop, f, Continue], 3, 2, Kind::Continue),
        (vec![f, Start], 2, 1, Kind::Start),
        (vec![Start, f], 1, 2, Kind::Start),
        (vec![Continue, f], 1, 2, Kind::Continue),
        (vec![Start, f, Continue], 1, 2, Kind::Start),
    ] {
        let mut s = source();
        for (i, m) in list.into_iter().enumerate() {
            s.ingest(1, i as u64 + 1, 0, ctrl(m, 0)).unwrap();
        }
        let opened = s.ingest(1, 4, 1, clock(3, 1)).unwrap();
        let Action::Opened { count, position: Some(pos) } = opened.action else { panic!() };
        assert_eq!((count.intent.ordinal, count.intent.kind, pos.ordinal), (intent, kind, location));
        assert_eq!(count.offset(), Some(2));
        assert_eq!(opened.gap, 2);
        let Action::Position(pos) = s.ingest(1, 5, 2, ctrl(f, 3)).unwrap().action else { panic!() };
        assert_eq!(pos.active, Some(4));
        if kind == Kind::Continue {
            let change = s.ingest(1, 6, 3, ctrl(Stop, 5)).unwrap();
            assert_eq!(change.retired.unwrap().total(), Some(5));
        } else {
            s.ingest(1, 6, 3, clock(4, 3)).unwrap();
            assert_eq!(s.active().unwrap().identity, 4);
        }
    }
}

fn poll_order_and_silence() -> Source {
    let mut s = source();
    s.ingest(1, 1, 0, clock(1, 0)).unwrap();
    s.ingest(1, 2, 20_000_000, clock(2, 20_000_000)).unwrap();
    s.ingest(1, 3, 600_000_000, ctrl(Message::Start, 2)).unwrap();
    let c = s.ingest(1, 4, 600_000_000, clock(3, 600_000_000)).unwrap();
    assert!(matches!(c.action, Action::Opened { .. }));
    s.ingest(1, 5, 620_000_000, clock(4, 620_000_000)).unwrap();
    assert_eq!(s.poll(1, 1_100_000_000), Ok(None));
    s
}
#[test]
fn pending_survives_expiry() {
    for message in [Message::Start, Message::Continue] {
        let mut s = source();
        s.ingest(1, 1, 0, clock(1, 0)).unwrap();
        s.ingest(1, 2, 1, ctrl(message, 1)).unwrap();
        assert_eq!(s.poll(1, 12_000_000_001), Ok(None));
        let change = s.ingest(1, 3, 12_000_000_002, clock(2, 0)).unwrap();
        assert!(matches!(change.action, Action::Opened { .. }));
    }
    let mut s = source();
    s.ingest(1, 1, 0, clock(1, 0)).unwrap();
    s.ingest(1, 2, 20_000_000, clock(2, 20_000_000)).unwrap();
    s.ingest(1, 3, 21_000_000, ctrl(Message::Start, 2)).unwrap();
    let c = s.ingest(1, 4, 600_000_000, clock(3, 600_000_000)).unwrap();
    assert!(matches!(c.action, Action::Opened { .. }));
    assert_eq!(c.prior_stall, None);
}
#[test]
fn expiry_uses_clock_receipts_even_when_stamps_regress() {
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
    s.ingest(1, 2, 0, clock(1, 3_600_000_000_000)).unwrap();
    assert_eq!(s.poll(1, 12_000_000_001), Ok(Some(Stall { identity: 2, instant_ns: 12_000_000_001 })));
    for i in 2..=101 {
        let step = s.ingest(1, i + 1, i * 500_000_000 + 12_000_000_000, clock(i, 102 - i)).unwrap();
        assert_eq!(step.prior_stall, None);
        assert!(matches!(step.action, Action::Advanced { resumed, .. } if resumed == (i==2)));
    }
    assert!(s.poll(1, 74_500_000_001).unwrap().is_some());
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Continue, 0)).unwrap();
    for i in 1..=10 {
        let t = i * 20_000_000;
        let step = s.ingest(1, i + 1, t + 13_000_000_000, clock(i, t)).unwrap();
        assert_eq!(step.prior_stall, None);
    }
    let mut s = source();
    s.ingest(1, 1, 21_000_000, clock(1, 21_000_000)).unwrap();
    s.ingest(1, 2, 22_000_000, ctrl(Message::Start, 1)).unwrap();
    s.ingest(1, 3, 61_000_000, clock(2, 1)).unwrap();
    let step = s.ingest(1, 4, 12_061_000_001, ctrl(Message::Continue, 2)).unwrap();
    assert_eq!(step.prior_stall.unwrap().instant_ns, 12_061_000_001);
}
#[test]
fn distinguish_lost_pulses_from_missing_transport() {
    for kind in [Loss::PulsesOnly, Loss::PossibleTransport] {
        let mut s = source();
        s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
        s.ingest(1, 2, 0, clock(1, 0)).unwrap();
        s.ingest(1, 3, 1, ctrl(Message::Start, 1)).unwrap();
        let loss = s.ingest(1, 4, 2, Input::UnknownLoss(kind)).unwrap();
        assert_eq!(s.cadence().points(), 0);
        let flags = s.words()[18];
        let next = s.ingest(1, 5, 3, clock(2, 3)).unwrap();
        match kind {
            Loss::PossibleTransport => {
                let end = loss.retired.unwrap();
                assert!(end.end_unplaced);
                assert_eq!(end.total(), None);
                assert_eq!(next.action, Action::IdlePulse);
                assert_eq!(flags, 7);
            }
            Loss::PulsesOnly => {
                assert!(loss.retired.is_none());
                assert_eq!(flags, 7 | 8 | 64 | 128 | 256 | 2048);
                assert_eq!(next.retired.unwrap().offset(), None);
                let a = s.active().unwrap();
                assert_eq!((a.intent.ordinal, a.offset(), a.discontinuity), (3, None, true));
            }
        }
    }
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Continue, 0)).unwrap();
    s.ingest(1, 2, 0, clock(1, 0)).unwrap();
    let step = s.ingest(1, 3, 12_000_000_001, Input::UnknownLoss(Loss::PulsesOnly)).unwrap();
    assert!(step.prior_stall.is_some());
    assert!(s.active().unwrap().suspended);
    let next = s.ingest(1, 4, 12_000_000_002, clock(2, 2)).unwrap();
    assert!(
        matches!(next.action,Action::Advanced { resumed:true, count } if count.identity==2 && count.offset().is_none() && count.intent.kind==Kind::Continue)
    );
}

#[test]
fn stop_clears_interrupted_pending_intent() {
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
    s.ingest(1, 2, 1, Input::UnknownLoss(Loss::PulsesOnly)).unwrap();
    assert_ne!(s.words()[18] & (1 << 11), 0);
    s.ingest(1, 3, 2, ctrl(Message::Stop, 0)).unwrap();
    assert_eq!(s.words()[18], 1);
    s.ingest(1, 4, 3, ctrl(Message::Start, 0)).unwrap();
    s.ingest(1, 5, 4, clock(1, 4)).unwrap();
    let count = s.active().unwrap();
    assert_eq!((count.intent.ordinal, count.offset(), count.discontinuity), (4, Some(0), false));
}

#[test]
fn pulse_mark_does_not_leak_to_a_later_intent() {
    for kind in [Loss::PulsesOnly, Loss::PossibleTransport] {
        let mut s = source();
        s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
        s.ingest(1, 2, 1, clock(1, 1)).unwrap();
        s.ingest(1, 3, 2, Input::UnknownLoss(kind)).unwrap();
        s.ingest(1, 4, 3, ctrl(Message::Stop, 1)).unwrap();
        s.ingest(1, 5, 4, ctrl(Message::Start, 1)).unwrap();
        assert_eq!(s.words()[18] & 2 != 0, kind == Loss::PossibleTransport);
        s.ingest(1, 6, 5, clock(2, 5)).unwrap();
        let a = s.active().unwrap();
        assert_eq!(a.offset(), Some(0));
        assert_eq!(a.discontinuity, kind == Loss::PossibleTransport);
    }
}

#[test]
fn reopen_orders_stall_before_unplaced_retirement() {
    let mut s = source();
    s.ingest(1, 1, 1, ctrl(Message::Start, 0)).unwrap();
    s.ingest(1, 2, 1, clock(1, 0)).unwrap();
    let before = s.words();
    assert_eq!(s.reopen(2, 0), Err(Reject::ReceiptOrder));
    assert_eq!(s.words(), before);
    let c = s.reopen(2, 12_000_000_002).unwrap();
    assert_eq!(c.prior_stall, Some(Stall { identity: 2, instant_ns: 12_000_000_002 }));
    let a = c.retired.unwrap();
    assert!(a.suspended && a.end_unplaced);
    assert_eq!(a.total(), None);
    assert_eq!(s.poll(2, 0), Ok(None));
}

#[test]
fn ordered_expiry() {
    let mut a = poll_order_and_silence();
    let mut b = poll_order_and_silence();
    let now = 1_100_000_001;
    let edge = a.poll(1, now).unwrap();
    assert_eq!(edge, Some(Stall { instant_ns: now, identity: 4 }));
    assert_eq!(a.poll(1, now), Ok(None));
    let event = a.ingest(1, 6, now, clock(5, now)).unwrap();
    let late = b.ingest(1, 6, now, clock(5, now)).unwrap();
    assert_eq!(edge, late.prior_stall);
    assert_eq!(event.action, late.action);
    assert!(matches!(event.action, Action::Advanced { resumed: true, .. }));
    assert_eq!(a.words(), b.words());
}

#[test]
fn unplaced_and_rollback() {
    let mut s = source();
    s.ingest(1, 1, 1, Input::Control { message: Message::Start, watermark: None }).unwrap();
    s.ingest(1, 2, 3, clock(3, 3)).unwrap();
    assert_eq!(s.active().unwrap().offset(), None);
    s.ingest(1, 3, 4, clock(4, 2)).unwrap();
    assert_eq!(s.phase_point(), None);
    let before = s.words();
    assert_eq!(s.ingest(1, 4, u64::MAX, clock(4, 5)), Err(Reject::SerialOrder));
    assert_eq!(s.words(), before);
    s.ingest(1, 4, 5, Input::UnknownLoss(Loss::PossibleTransport)).unwrap();
    assert_eq!(s.phase_point(), None);
    assert!(s.active().is_none());
    s.reopen(2, 5).unwrap();
    assert_eq!(s.cadence().generation(), 2);
    assert_eq!(s.phase_point(), None);
}

const EDGE: u64 = 12_000_000_001;
const LATER: u64 = 13_000_000_000;

fn running() -> Source {
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
    s.ingest(1, 2, 0, clock(1, 0)).unwrap();
    s
}

#[test]
fn loss_order_ignores_empty_polls() {
    for scope in [Loss::PulsesOnly, Loss::PossibleTransport] {
        let mut early = running();
        let mut delayed = running();
        let first = early.ingest_untimed_loss(1, 3, 0, scope).unwrap();
        assert_eq!(first.0, 0);
        assert_eq!(first.1.prior_stall, None);
        assert_eq!(first.1.action, Action::Loss(scope));
        assert_eq!(first.1.retired.is_some(), scope == Loss::PossibleTransport);
        for at in [0, 1, EDGE - 1] {
            assert_eq!(delayed.poll(1, at), Ok(None));
        }
        assert_eq!(delayed.ingest_untimed_loss(1, 3, 0, scope), Ok(first));
        assert_eq!(early.words(), delayed.words());
        assert_eq!(delayed.poll(1, 1), Err(Reject::ReceiptOrder));
        assert_eq!(delayed.ingest(1, 4, 1, Input::UnknownLoss(scope)), Err(Reject::ReceiptOrder));
        let start = ctrl(Message::Start, 1);
        let next = early.ingest(1, 4, LATER, start).unwrap();
        assert_eq!(next.prior_stall.is_some(), scope == Loss::PulsesOnly);
        assert_eq!(delayed.ingest(1, 4, LATER, start), Ok(next));
        assert_eq!(early.words(), delayed.words());
    }
}

#[test]
fn emitted_stall_is_a_floor_and_not_replayed() {
    let mut s = running();
    let edge = Stall { instant_ns: EDGE, identity: 2 };
    assert_eq!(s.poll(1, LATER), Ok(Some(edge)));
    assert_eq!(s.poll(1, LATER + 1), Ok(None));
    let (at, loss) = s.ingest_untimed_loss(1, 3, 0, Loss::PulsesOnly).unwrap();
    assert_eq!((at, loss.prior_stall), (EDGE, None));
    let (at, loss) = s.ingest_untimed_loss(1, 4, 0, Loss::PossibleTransport).unwrap();
    assert_eq!((at, loss.prior_stall), (EDGE, None));
    assert!(loss.retired.unwrap().suspended);
    assert_eq!(s.poll(1, LATER), Err(Reject::ReceiptOrder));
    s.reopen(2, LATER + 1).unwrap();
    assert_eq!(s.ingest_untimed_loss(2, 1, 0, Loss::PossibleTransport).unwrap().0, 0);
}

#[test]
fn tied_loss_expires_first_and_rejections_are_atomic() {
    let mut s = running();
    let unknown = Loss::PossibleTransport;
    assert_eq!(s.ingest_untimed_loss(2, 3, LATER, unknown), Err(Reject::Foreign));
    assert_eq!(s.ingest_untimed_loss(1, 2, LATER, unknown), Err(Reject::InputOrder));
    assert_eq!(s.poll(1, 0), Ok(None));
    let (at, loss) = s.ingest_untimed_loss(1, 3, EDGE, unknown).unwrap();
    assert_eq!(at, EDGE);
    assert_eq!(loss.prior_stall, Some(Stall { instant_ns: EDGE, identity: 2 }));
    assert!(loss.retired.unwrap().suspended);
    assert_eq!(s.poll(1, EDGE - 1), Err(Reject::ReceiptOrder));
    s.ingest(1, 4, LATER, ctrl(Message::Start, 1)).unwrap();
    assert_eq!(s.ingest_untimed_loss(1, u64::MAX, 0, unknown).unwrap().0, LATER);
    assert_eq!(s.ingest_untimed_loss(1, u64::MAX, LATER, unknown), Err(Reject::Exhausted));
}

#[test]
fn omissions_straddle_controls_without_inventing_a_fit() {
    let mut s = running();
    s.ingest(1, 3, 60_000_000, clock(4, 60_000_000)).unwrap();
    let fit = s.cadence();
    assert!(fit.last_admission().is_some());
    let stop = s.ingest(1, 4, 100_000_000, ctrl(Message::Stop, 6)).unwrap();
    assert_eq!(stop.retired.unwrap().total(), Some(6));
    assert_eq!(s.ingest(1, 5, LATER, ctrl(Message::Start, 5)), Err(Reject::Watermark));
    assert_eq!(s.cadence(), fit);
    // Omissions through serial six preceded Stop. Start at that same
    // watermark still cuts the line, preserving phase and admission.
    s.ingest(1, 5, 100_000_000, ctrl(Message::Start, 6)).unwrap();
    assert_eq!(s.cadence().points(), 0);
    assert_eq!(s.cadence().last_admission(), fit.last_admission());
    assert_eq!(s.phase_point(), Some((4, 60_000_000)));
    assert_eq!(s.ingest(1, 6, LATER, clock(6, LATER)), Err(Reject::Watermark));
    let next = s.ingest(1, 6, 140_000_000, clock(8, 140_000_000)).unwrap();
    assert_eq!(next.gap, 3);
    assert_eq!(s.active().unwrap().offset(), Some(1));
    assert_eq!(s.cadence().period(140_000_000), None);
    s.ingest(1, 7, 160_000_000, clock(9, 160_000_000)).unwrap();
    assert_eq!(s.cadence().bpm(160_000_000), Some(125.0));
    s.ingest(1, 8, LATER, ctrl(Message::Stop, u64::MAX)).unwrap();
    assert_eq!(s.ingest(1, 9, LATER, clock(u64::MAX, LATER)), Err(Reject::Exhausted));
}

#[test]
fn advancing_start_watermark_proves_activity_after_stop() {
    let mut s = running();
    s.ingest(1, 3, 60_000_000, clock(4, 60_000_000)).unwrap();
    let fit = s.cadence();
    s.ingest(1, 4, 100_000_000, ctrl(Message::Stop, 6)).unwrap();
    s.ingest(1, 5, 120_000_000, ctrl(Message::Start, 7)).unwrap();
    assert_eq!(s.cadence(), fit);
    let next = s.ingest(1, 6, 140_000_000, clock(8, 140_000_000)).unwrap();
    assert_eq!(next.gap, 3);
    assert_eq!(s.active().unwrap().offset(), Some(0));
    assert_eq!(s.cadence().bpm(140_000_000), Some(125.0));
}

#[test]
fn period_choice_uses_only_admitted_history() {
    use transit_midi_clock::PeriodChoice::{Current, Held};
    let mut s = running();
    assert_eq!(s.cadence().period_choice(0), None);
    let t = 20_000_000;
    s.ingest(1, 3, t, clock(2, t)).unwrap();
    let p = s.cadence().period(t).unwrap();
    let held = Some(Held { period: p, admitted_ns: t });
    assert_eq!(s.cadence().period_choice(t * 25), Some(Current(p)));
    assert_eq!(s.cadence().period_choice(t * 25 + 1), held);
    s.ingest(1, 4, t, clock(3, t - 1)).unwrap();
    assert!(s.cadence().events().rollback);
    assert_eq!(s.cadence().period_choice(t), Some(Current(p)));
    s.ingest(1, 5, t, ctrl(Message::Stop, 3)).unwrap();
    s.ingest(1, 6, t, ctrl(Message::Continue, 3)).unwrap();
    assert_eq!(s.cadence().period_choice(t), held);
    s.ingest(1, 7, t, clock(4, t)).unwrap();
    assert!(s.cadence().quarantine_count().is_some());
    for i in 1..=24 {
        let now = (i + 1) * t;
        assert_eq!(s.cadence().period_choice(now), held);
        s.ingest(1, 7 + i, now, clock(4 + i, now)).unwrap();
    }
    let v = s.cadence();
    assert_eq!(v.period_choice(25 * t), Some(Current(v.period(25 * t).unwrap())));
    s.reopen(2, 25 * t).unwrap();
    assert_eq!(s.cadence().period_choice(0), None);
}

#[test]
fn accepted_changes_set_the_loss_floor() {
    let mut s = source();
    s.ingest(1, 1, 9, clock(1, 3)).unwrap();
    let lost = Loss::PulsesOnly;
    assert_eq!(s.ingest_untimed_loss(1, 2, 0, lost).unwrap().0, 9);
    assert_eq!(s.ingest_untimed_loss(1, 3, 14, lost).unwrap().0, 14);
    assert_eq!(s.ingest_untimed_loss(1, 4, 9, lost).unwrap().0, 14);

    let mut s = running();
    let change = s.ingest(1, 3, LATER, ctrl(Message::Stop, 1)).unwrap();
    assert_eq!(change.prior_stall.unwrap().instant_ns, EDGE);
    assert_eq!(s.ingest_untimed_loss(1, 4, 0, lost).unwrap().0, LATER);
}

#[test]
fn period_choice_distinguishes_diagnostics_loss_and_recovery() {
    use transit_midi_clock::PeriodChoice::{Current, Held};
    let mut s = running();
    let t = 2_500_000;
    s.ingest(1, 3, t, clock(2, t)).unwrap();
    let period = s.cadence().period(t).unwrap();
    let held = Some(Held { period, admitted_ns: t });
    assert_eq!(s.cadence().period_choice(0), None);
    assert_eq!(s.cadence().period_choice(t), Some(Current(period)));

    // The 1.5 ms interval passes the delivery floor, but the fit is out of range.
    s.ingest(1, 4, 4_000_000, clock(3, 4_000_000)).unwrap();
    let v = s.cadence();
    assert!(v.events().out_of_range);
    assert_ne!(v.diagnostic_fit().unwrap(), period);
    assert_eq!(v.period_choice(4_000_000), held);
    assert_eq!(v.period_choice(3_999_999), None);

    let late = 4_000_000 + 24 * t + 1;
    s.ingest(1, 5, late, clock(4, late)).unwrap();
    let v = s.cadence();
    assert!(v.lost(late) && v.recovering());
    assert_eq!(v.period_choice(late), held);

    let mut s = running();
    s.ingest(1, 3, t, clock(2, t)).unwrap();
    s.ingest_untimed_loss(1, 4, t, Loss::PulsesOnly).unwrap();
    let v = s.cadence();
    assert!(!v.lost(t) && v.recovering());
    assert_eq!(v.period_choice(t), held);
}

#[test]
fn rejected_timing_preserves_gap_and_floor_across_transfers() {
    use transit_midi_clock::Snapshot;
    let mut s = source();
    s.ingest(1, 1, 10, clock(1, 10)).unwrap();
    let gap = s.ingest(1, 2, 15, clock(3, u64::MAX)).unwrap();
    assert_eq!(gap.gap, 1);
    let v = s.cadence();
    assert!(v.future_stamp() && v.events().known_gap);
    assert_eq!(v.last_arrival(), Some(10));
    assert_eq!(s.ingest(1, 3, 16, clock(3, 16)), Err(Reject::SerialOrder));
    assert_eq!(s.cadence(), v);
    s.ingest(1, 3, 17, clock(4, 9)).unwrap();
    assert!(s.cadence().events().rollback);
    assert!(!s.cadence().future_stamp());
    assert_eq!(s.phase_point(), None);
    s.ingest(1, 4, 18, clock(5, 18)).unwrap();
    assert!(s.cadence().events().short);

    let mut fresh = source();
    fresh.ingest(1, 1, 0, clock(1, 1)).unwrap();
    let mut invalid = fresh.cadence().words();
    invalid[1] = 0;
    assert_eq!(Snapshot::from_words(invalid), None);
    let mut invalid = fresh.cadence().words();
    invalid[11] &= !(1 << 49);
    assert_eq!(Snapshot::from_words(invalid), None);
    fresh.ingest_untimed_loss(1, 2, 0, Loss::PulsesOnly).unwrap();
    assert_eq!(Snapshot::from_words(fresh.cadence().words()), Some(fresh.cadence()));
}

#[test]
fn future_clock_counts_without_admitting_timing() {
    use transit_midi_clock::{PeriodChoice, Snapshot};
    const P: u64 = 20_000_000;
    for lead in [1, 1_000_000, 100_000_000, 3_600_000_000_000] {
        for bad in [1, 8] {
            for silence in [false, true] {
                let mut s = source();
                s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
                for i in 1..bad {
                    s.ingest(1, i + 1, i * P, clock(i, i * P)).unwrap();
                }
                let prior = s.cadence().last_admission();
                let at = bad * P;
                let change = s.ingest(1, bad + 1, at, clock(bad, at + lead)).unwrap();
                assert_eq!(change.gap, 0);
                assert_eq!(s.active().unwrap().last, bad);
                assert_eq!(s.phase_point(), None);
                let v = s.cadence();
                assert!(v.future_stamp() && !v.events().unknown_loss && v.recovering());
                assert!(!v.lost(at) && !v.events().rollback);
                assert_eq!(v.rollback_count(), 0);
                assert_eq!(v.serial(), Some(bad));
                assert_eq!(v.last_arrival(), (bad > 1).then_some(at - P));
                assert_eq!(v.last_admission(), prior);
                assert_eq!(v.diagnostic_fit(), None);
                assert_eq!(v.points(), 0);
                assert_eq!(v.words()[11] >> 49, 1);
                assert_eq!(Snapshot::from_words(v.words()), Some(v));
                let held = prior.map(|(period, admitted_ns)| PeriodChoice::Held { period, admitted_ns });
                for now in [at, at + lead, u64::MAX] {
                    assert_eq!(v.period_choice(now), held);
                    assert_eq!(v.current_support(now), None);
                }
                if silence {
                    let edge = at + if bad == 1 { 12_000_000_000 } else { 24 * P };
                    assert_eq!(s.poll(1, edge).unwrap(), None);
                    assert_eq!(s.poll(1, edge + 1).unwrap().unwrap().instant_ns, edge + 1);
                    assert!(s.cadence().future_stamp());
                    s.reopen(2, edge + 1).unwrap();
                    assert!(!s.cadence().future_stamp());
                    continue;
                }
                for i in [bad + 1, bad + 2] {
                    let t = i * P;
                    assert_eq!(s.ingest(1, i + 1, t, clock(i, t)).unwrap().gap, 0);
                    let v = s.cadence();
                    assert!(!v.future_stamp());
                    assert_eq!(s.phase_point(), Some((i, t)));
                    assert_eq!(v.bpm(t), (i == bad + 2).then_some(125.0));
                    assert_eq!(v.age(t - 1), Some((0, true)));
                    assert_eq!(v.period_choice(t - 1), None);
                    assert_eq!(v.current_support(t - 1), None);
                    assert_eq!(v.period(t - 1), None);
                    assert_eq!(v.bpm(t - 1), None);
                    assert_eq!(v.advance(t - 1, 1, 20_000_000_000), None);
                }
            }
        }
    }
}

#[test]
fn leading_first_clock_has_no_previous_observation_and_controls_keep_the_flag() {
    for message in [Message::Start, Message::Stop, Message::Continue, Message::Position(SongPosition::new(1).unwrap())] {
        let mut s = source();
        let change = s.ingest(1, 1, 0, clock(3, 1)).unwrap();
        assert_eq!(change.gap, 2);
        assert!(!s.cadence().events().known_gap);
        s.ingest(1, 2, 0, ctrl(message, 3)).unwrap();
        assert!(s.cadence().future_stamp());
        s.ingest(1, 3, 20_000_000, clock(4, 20_000_000)).unwrap();
        assert!(!s.cadence().future_stamp());
    }
}

#[test]
fn flagged_snapshot_cannot_carry_fit_state() {
    use transit_midi_clock::Snapshot;
    let mut s = source();
    s.ingest(1, 1, 0, clock(1, 0)).unwrap();
    s.ingest(1, 2, 20_000_000, clock(2, 20_000_001)).unwrap();
    // A future stamp forces recovery even with no remaining fit state.
    let snapshot = s.cadence();
    let mut words = snapshot.words();
    assert_eq!(Snapshot::from_words(words), Some(snapshot));
    assert!(snapshot.future_stamp() && snapshot.recovering());
    words[11] &= !(1 << 34);
    assert_eq!(Snapshot::from_words(words), None);
    // Change only the point count, pending flag or raw period.
    for bit in [18, 36, 25] {
        let mut words = s.cadence().words();
        words[11] |= 1 << bit;
        if bit == 25 {
            words[3] = 20_000_000;
            words[5] = 1;
        }
        assert_eq!(Snapshot::from_words(words), None);
    }
}

#[test]
fn leading_clock_rearms_the_stall_after_silence() {
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
    s.ingest(1, 2, 0, clock(1, 0)).unwrap();
    s.ingest(1, 3, 20_000_000, clock(2, 20_000_000)).unwrap();
    let check_stall = |s: &mut Source, edge| {
        assert!(!s.active().unwrap().suspended);
        assert_eq!(s.poll(1, edge).unwrap(), None);
        assert_eq!(s.poll(1, edge + 1).unwrap().unwrap().instant_ns, edge + 1);
        assert!(s.active().unwrap().suspended);
    };
    check_stall(&mut s, 500_000_000);
    s.ingest(1, 4, 600_000_000, clock(3, 600_000_001)).unwrap();
    check_stall(&mut s, 1_080_000_000);
}

#[test]
fn continuous_leads_expire_timing_without_stalling_transport() {
    const P: u64 = 20_000_000;
    let mut s = source();
    s.ingest(1, 1, 0, ctrl(Message::Start, 0)).unwrap();
    for i in 1..=27 {
        let now = i * P;
        let stamp = now + u64::from(i > 2);
        let change = s.ingest(1, i + 1, now, clock(i, stamp)).unwrap();
        assert_eq!(change.prior_stall, None);
        assert!(!s.active().unwrap().suspended);
        assert_eq!(s.cadence().lost(now), i > 26);
    }
}

#[test]
fn leading_clock_restarts_but_does_not_lift_quarantine() {
    const P: u64 = 20_000_000;
    let mut s = source();
    for i in 1..=12 {
        s.ingest(1, i, i * P, clock(i, i * P)).unwrap();
    }
    s.ingest(1, 13, 13 * P, clock(13, 12 * P)).unwrap();
    for i in 14..=23 {
        s.ingest(1, i, i * P, clock(i, i * P)).unwrap();
    }
    assert_eq!(s.cadence().quarantine_count(), Some(10));
    s.ingest(1, 24, 24 * P, clock(24, 24 * P + 1)).unwrap();
    assert_eq!(s.cadence().quarantine_count(), Some(0));
    for i in 25..=49 {
        s.ingest(1, i, i * P, clock(i, i * P)).unwrap();
        assert_eq!(s.cadence().bpm(i * P), (i == 49).then_some(125.0));
    }
}
