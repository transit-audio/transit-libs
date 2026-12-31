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
