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
    let mut s = source();
    s.ingest(1, 1, 0, clock(1, 0)).unwrap();
    s.ingest(1, 2, 20_000_000, clock(2, 20_000_000)).unwrap();
    s.ingest(1, 3, 21_000_000, ctrl(Message::Start, 2)).unwrap();
    let c = s.ingest(1, 4, 600_000_000, clock(3, 600_000_000)).unwrap();
    assert!(matches!(c.action, Action::Opened { .. }));
    assert_eq!(c.prior_stall, None);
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
    s.ingest(1, 4, 5, Input::UnknownLoss).unwrap();
    assert_eq!(s.phase_point(), None);
    assert!(s.active().is_none());
    s.reopen(2).unwrap();
    assert_eq!(s.cadence().generation(), 2);
    assert_eq!(s.phase_point(), None);
}
