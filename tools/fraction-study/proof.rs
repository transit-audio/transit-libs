use super::*;

fn event(t: i64, b: f64) -> Change {
    Change { tick: Tick(t), tempo: Tempo::Binary64(b) }
}

fn emit(id: usize, op: &str, x: i128, y: Value) {
    println!("{id} {op} {x} {} {}", y.code(), y.nearest());
}

fn pair(id: usize, hz: u32, events: &[Change], new: &[Change]) {
    let a = Map::prepare(hz, events).unwrap();
    let revised = Map::prepare(hz, new).unwrap();
    let pair = read_pair(id);

    let integer = PreparedMap::prepare(hz, events).unwrap();
    for (tag, map) in [("old", &a), ("new", &revised)] {
        for row in &map.rows {
            println!("{id} {tag} {} {} {}", row.tick, row.p, row.q);
        }
    }
    let mut ticks: Vec<_> = (-2048..=2048).map(|i| i * G).collect();
    let mut frames = ticks.clone();
    for r in &a.rows {
        for j in [-G, -G / 2, -1, 0, 1, G / 2, G] {
            ticks.push(i128::from(r.tick) * G + j);
            frames.push(r.due + j);
        }
    }
    for j in 0..1000i128 {
        ticks.push((j * 7937 % 8191 - 4096) * G + j * G / 1001);
        frames.push((j * 2539 % 8191 - 4096) * G + j * G / 1001);
    }
    for r in &pair {
        for j in [-1, 0, 1] {
            frames.push(r.from + j);
        }
    }
    if id == 8 {
        for sign in [-1, 1] {
            for j in [0, 1, G / 3, G] {
                frames.push(sign * (F - j));
                ticks.push(sign * (T - j));
            }
        }
    }
    ticks.sort_unstable();
    frames.sort_unstable();
    let mut prev = i128::MIN;
    for t in ticks {
        let y = a.at(t).unwrap();
        if t % G == 0 {
            let v = integer.frame_at(Tick((t / G) as i64)).unwrap();
            assert_eq!(y.nearest(), i128::from(v.nearest.0));
            assert_eq!(y.code().div_euclid(2 * G), i128::from(v.at_or_before.0));
            assert_eq!(-(-y.code()).div_euclid(2 * G), i128::from(v.at_or_after.0));
        }
        assert!(prev <= y.code());
        prev = y.code();
        // Re-entry from an open cell uses the grid endpoint away from zero.
        let back = a.inverse((y.code() + y.code().signum()) / 2).unwrap();
        assert!((back.code() - 2 * t).abs() <= 5);
        if id == 5 {
            assert_eq!(revised.at(t).unwrap().code(), y.code());
        }
        emit(id, "f", t, y);
        println!("{id} view {t} {} {}", y.code(), y.bits());
    }
    prev = i128::MIN;
    for f in frames {
        let y = a.inverse(f).unwrap();
        if f % G == 0 {
            let v = integer.tick_at(Frame((f / G) as i64)).unwrap();
            assert_eq!(y.nearest(), i128::from(v.nearest.0));
            assert_eq!(y.code().div_euclid(2 * G), i128::from(v.at_or_before.0));
            assert_eq!(-(-y.code()).div_euclid(2 * G), i128::from(v.at_or_after.0));
        }
        assert!(prev <= y.code());
        prev = y.code();
        let back = a.at((y.code() + y.code().signum()) / 2).unwrap();
        assert!((back.code() - 2 * f).abs() <= 19_201);
        if id == 5 {
            assert_eq!(revised.inverse(f).unwrap().code(), y.code());
        }
        emit(id, "i", f, y);
        emit(id, "x", f, transfer(&pair, f).unwrap());
        let live = a.reanchor(&revised, f).unwrap();
        println!("{id} live {f} {} {}", live.code(), live.bits());
    }
}
fn capacity() {
    let small: Vec<_> = (0..128).map(|i| event(960 * i, 100. + i as f64 / 73.)).collect();
    let region = Region::new(ALLOC);
    let ordinary = Map::prepare(48_000, &small).unwrap();
    let m = region.change();
    assert_eq!(m.bytes_allocated - m.bytes_deallocated, 8192);
    assert_eq!(ordinary.rows.len(), 128);
    let mut polls = 0;
    let rejected = Map::until(48_000, &small, || {
        polls += 1;
        polls == 10
    });
    assert_eq!(rejected.unwrap_err(), Error::Storage);
    assert_eq!(polls, 10);
    let now = Instant::now();
    for _ in 0..1000 {
        black_box(Map::prepare(48_000, black_box(&small)).unwrap());
    }
    eprintln!("128 changes: retained=8192 avg_ns={}", now.elapsed().as_nanos() / 1000);
    let lead = 1_i64 << 34;
    let mut changes = vec![event(0, 93.75)];
    for i in 0..MAX - 1 {
        changes.push(event(lead + i as i64, if i % 2 == 0 { 144. } else { 120. }));
    }
    let start = Region::new(ALLOC);
    let witness = Map::prepare(48_000, &changes[..96_001]).unwrap();
    let mem = start.change();
    assert_eq!(mem.reallocations, 0);
    assert_eq!(witness.work, 0);
    let end = (i128::from(lead) + 96_000) * G;
    let target = ((1_i128 << 39) + 2_200_000) * G;
    assert_eq!(witness.at(end).unwrap().code(), 2 * target);
    assert_eq!(witness.inverse(target).unwrap().code(), 2 * end);
    for i in 0..=96_000i128 {
        let t = i128::from(lead) + i;
        let y = witness.at(t * G).unwrap();
        let n = 6 * (1_i128 << 39) + (i / 2) * 275 + (i % 2) * 125;
        assert_eq!(y.code(), 2 * (n * G / 6) + i128::from(n * G % 6 != 0));
        emit(9, "w", i, y);
    }
    eprintln!("witness rows=96001 retained={} peak={} endpoint={}", mem.bytes_allocated - mem.bytes_deallocated, mem.bytes_allocated, target / G);
    let mut second = changes.clone();
    for (j, e) in second.iter_mut().enumerate().skip(1) {
        e.tempo = Tempo::Binary64(if j % 2 == 0 { 120.1 } else { 144.1 });
    }
    let a = Map::prepare(48_000, &changes).unwrap();
    let b = Map::prepare(48_000, &second).unwrap();
    assert_eq!(size_of::<Row>(), 64);
    changes.push(event(lead + MAX as i64, 120.));
    assert_eq!(Map::prepare(48_000, &changes).unwrap_err(), Error::Count);
    changes.pop();
    let mut prep = vec![];
    for _ in 0..9 {
        let s = Instant::now();
        black_box(Map::prepare(48_000, black_box(&changes)).unwrap());
        prep.push(s.elapsed().as_nanos());
    }
    prep.sort();
    eprintln!("cap={} bytes={} prep_ns min/median/max={}/{}/{}", MAX, MAX * size_of::<Row>(), prep[0], prep[4], prep[8]);
    // Largest possible union, with a near-unit stress ratio exercising the long multiply.
    let stress: Vec<_> =
        (0..2 * MAX - 1).map(|k| Segment { from: k as i128 * G, to: k as i128 * G, p: (1 << 122) - 1, q: (1 << 122) + 1, phase: 0 }).collect();
    for (op, left) in [("forward", &a), ("inverse", &b), ("live", &b), ("pair_stress", &b)] {
        let mut batches = [0u128; 101];
        let mut worst = 0;
        let region = Region::new(ALLOC);
        for (j, time) in batches.iter_mut().enumerate() {
            let before = Instant::now();
            for i in 0..1024 {
                let k = 1 + ((i + j * 1024) * 7919) % (MAX - 1);
                let r = &left.rows[k];
                let f = r.due + G / 7;
                let start = Instant::now();
                let out = match op {
                    "forward" => left.at(black_box(i128::from(r.tick) * G + G / 3)),
                    "live" => left.reanchor(&a, black_box(f)),
                    "inverse" => left.inverse(black_box(f)),
                    _ => transfer(&stress, black_box(2 * k as i128 * G + G / 7)),
                }
                .unwrap();
                if op == "live" {
                    black_box(out.bits());
                } else {
                    black_box((out.code(), out.nearest()));
                }
                worst = worst.max(start.elapsed().as_nanos());
            }
            *time = before.elapsed().as_nanos() / 1024;
        }
        for x in [i128::MAX, i128::MIN] {
            assert!(left.at(x).is_err() && left.inverse(x).is_err() && transfer(&stress, x).is_err() && left.reanchor(&a, x).is_err());
        }
        let m = region.change();
        assert_eq!((m.allocations, m.deallocations, m.reallocations), (0, 0, 0));
        batches.sort();
        eprintln!("{op} ns min/median/max={}/{}/{} max_single={worst}", batches[0], batches[50], batches[100]);
    }
}
fn replay() {
    for count in [4999, 49_151] {
        let mut v = vec![];
        let mut t = 0;
        for pass in 0..2 {
            for i in 0..count {
                let q = 4_194_305 + 2 * i;
                v.push(event(t, 3000. * q as f64 / 16_777_216.));
                t += if pass == 0 { 1 } else { q - 1 };
            }
        }
        v.push(event(t, 120.));
        let start = Instant::now();
        let region = Region::new(ALLOC);
        let result = Map::prepare(48_000, &v);
        let mem = region.change();
        eprintln!(
            "replay rows={} peak={} elapsed_ms={} work={:?}",
            v.len(),
            mem.bytes_allocated,
            start.elapsed().as_millis(),
            result.as_ref().map(|m| m.work)
        );
        if count == 4999 {
            // More polls than starts proves we can interrupt exact replay.
            let mut polls = 0;
            let cancelled = Map::until(48_000, &v, || {
                polls += 1;
                polls > v.len()
            });
            assert_eq!(cancelled.unwrap_err(), Error::Storage);
            assert_eq!(polls, v.len() + 1);
            let m = result.unwrap();
            assert!(m.work > 0);
            assert_eq!(m.at(i128::from(t) * G).unwrap().code(), 2 * i128::from(count) * 16_777_216 * G);
        } else {
            assert_eq!(result.unwrap_err(), Error::Storage);
        }
    }
}

pub(super) fn run() {
    let counter = Region::new(ALLOC);
    drop(black_box(vec![0u8; black_box(16)]));
    assert_eq!(counter.change().allocations, 1);
    let old = [event(0, 144.), event(1, 120.)];
    let new = [event(0, 144.), event(1, 30.)];
    pair(0, 48_000, &old, &new);
    pair(1, 48_000, &[event(0, 120.)], &[event(0, 144.)]);
    pair(2, 8000, &[event(0, 1000.), event(3, 5.), event(9, 67.2)], &old);
    pair(3, 768_000, &[event(0, 5.), event(5, 1000.), event(12, 120.1)], &new);
    pair(
        4,
        44_100,
        &[event(0, 120.1), Change { tick: Tick(33), tempo: Tempo::Micros(500_001) }, Change { tick: Tick(456), tempo: Tempo::Hundredths(6711) }],
        &old,
    );
    pair(5, 48_000, &[event(0, 144.)], &[event(0, 144.), event(2, 144.)]);
    pair(6, 48_000, &[event(0, 120.1)], &[event(0, 134.7)]);
    pair(7, 48_000, &[event(0, 72.), event(1, 120.)], &[event(0, 72.), event(1, 48.)]);
    pair(8, 8000, &[event(0, 1000.)], &[event(0, 1000.)]);
    pair(9, 767_999, &[event(0, 5.000000000000001), event(1, 999.9999999999999)], &[event(0, 999.9999999999999), event(2, 5.000000000000001)]);
    let pulses = Map::prepare(48_000, &[event(0, 135.)]).unwrap();
    for x in [9.0_f64 / 128., -9. / 128., 0.1, -0.1, f64::from_bits(1), -0., (9.0_f64 / 128.).next_down(), (9.0_f64 / 128.).next_up()] {
        let v = input(x.to_bits(), true).unwrap();
        emit(7, "p", i128::from(x.to_bits()), pulses.at(v).unwrap());
    }
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
        assert!(input(x.to_bits(), false).is_err());
    }
    let m = Map::prepare(8000, &[event(0, 1000.)]).unwrap();
    for sign in [-1, 1] {
        assert_eq!(m.at(sign * T).unwrap().code(), sign * 2 * F);
        assert_eq!(m.inverse(sign * F).unwrap().code(), sign * 2 * T);
        assert_eq!(input((sign as f64 * 2_f64.powi(41)).to_bits(), false), Ok(sign * T));
        assert!(m.at(sign * (T + 1)).is_err() && m.inverse(sign * (F + 1)).is_err());
    }

    emit(1, "x", 4875 * G, transfer(&read_pair(1), 4875 * G).unwrap());
    // Direct evaluation of an integer product would overflow here.
    let extreme = Map::prepare(767_999, &[event(0, 5.000000000000001)]).unwrap();
    for sign in [-1, 1] {
        assert_eq!(extreme.at(sign * T).unwrap_err(), Error::Range);
        if sign > 0 {
            assert_eq!(transfer(&read_pair(9), F).unwrap_err(), Error::Range);
        } else {
            assert!(transfer(&read_pair(9), -F).is_ok());
        }
        let edge = extreme.inverse(sign * F).unwrap();
        emit(10, "e", sign * F, edge);
    }
    let mut long = vec![event(0, 120.1)];
    for j in 1..=4096 {
        long.push(event(j, 120.1));
    }
    let split = Map::prepare(48_000, &long).unwrap();
    let original = Map::prepare(48_000, &long[..1]).unwrap();
    for i in 1..=4096 {
        for delta in [-1, 0, 1] {
            let t = i * G + delta;
            assert_eq!(split.at(t).unwrap().code(), original.at(t).unwrap().code());
            let f = split.rows[i as usize].due + delta;
            assert_eq!(split.inverse(f).unwrap().code(), original.inverse(f).unwrap().code());
        }
    }
    for side in [1, -1] {
        let data = std::fs::read_to_string(format!("near{side}")).unwrap();
        let mut words = data.split_whitespace().map(|s| s.parse::<i64>().unwrap());
        let f = words.next().unwrap();
        let mut t = 0;
        let mut events = Vec::new();
        while let Some(b) = words.next() {
            events.push(event(t, b as f64));
            t += words.next().unwrap();
        }
        events.push(event(t, 120.));
        let map = Map::prepare(48_000, &events).unwrap();
        let integer = PreparedMap::prepare(48_000, &events).unwrap();
        let due = i128::from(f) * G + i128::from(side > 0);
        assert_eq!(map.rows.last().unwrap().due, due);
        assert_eq!(map.at(i128::from(t) * G).unwrap().code(), 2 * i128::from(f) * G + side);
        assert_eq!(map.inverse(i128::from(f) * G).unwrap().code(), 2 * i128::from(t) * G - side);
        assert_eq!(integer.frame_at(Tick(t)).unwrap().at_or_after, Frame(f + i64::from(side > 0)));
        assert_eq!(integer.active_change(Frame(f)).unwrap(), events.len() - 1 - usize::from(side > 0));
        println!("11 near {side} {t} {f}");
    }
    for sign in [-1, 1] {
        let tiny = input((sign as f64 * 0.125).to_bits(), false).unwrap();
        let split = sign * F - tiny;
        let live = m.reanchor(&m, split).unwrap();
        assert_eq!(live.code(), 2 * split);
        assert_eq!(live.bits(), (sign as f64 * ((1_u64 << 40) as f64 - 0.125)).to_bits());
    }
    capacity();
    replay();
}

fn read_pair(id: usize) -> Vec<Segment> {
    std::fs::read_to_string(format!("pair{id}"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut fields = line.split_whitespace().map(|s| s.parse::<i128>().unwrap());
            Segment {
                from: fields.next().unwrap(),
                to: fields.next().unwrap(),
                p: fields.next().unwrap(),
                q: fields.next().unwrap(),
                phase: fields.next().unwrap(),
            }
        })
        .collect()
}
