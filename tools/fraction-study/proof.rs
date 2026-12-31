use crate::{
    Limit::{AtMost, Unlimited},
    Limits, Stop,
};
const UNLIMITED: Limits = Limits { bytes: Unlimited, visits: Unlimited };
extern crate std;
use self::std::{alloc::System, eprintln, format, hint::black_box, println, time::Instant, vec, vec::Vec};
use super::*;
use crate::{Change, Row, Tempo};
const MAX: usize = 98_304;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
#[global_allocator]
static ALLOC: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn build(hz: u32, v: &[Change]) -> Checked<PreparedMap> {
    PreparedMap::prepare(hz, v, UNLIMITED, Stop::Never).result
}

fn grid_cost(m: &PreparedMap, origin: i128) {
    let mut depth = 0;
    let start = Region::new(ALLOC);
    for k in 0..=m.rows.len() {
        let mut probes = 0;
        let index = m.governing(|r| {
            probes += 1;
            k > 0 && r.tick <= m.rows[k - 1].tick
        });
        assert_eq!(index, k.saturating_sub(1));
        depth = depth.max(probes);
    }
    assert!(depth <= 17);
    for row in &m.rows {
        // Both affine remainders are strictly below their divisor.
        assert!(row.p.checked_mul(i128::from(row.q)).unwrap() < 1 << 120);
        let sample = Frame((row.due / G) as i64);
        let t = m.sample_threshold(sample).unwrap();
        assert_eq!(m.frame_at_code(t.code).unwrap().at_or_before, sample);
        assert!(m.frame_at_code(t.code - 1).unwrap().at_or_before < sample);
    }
    let stats = start.change();
    assert_eq!((stats.allocations, stats.reallocations, stats.deallocations), (0, 0, 0));
    eprintln!("grid rows={} max_probes={depth} fallback_possible=0", m.rows.len());
    // Isolate lookup cost from trajectory generation. Step across adjacent
    // changes or jump through the map with a fixed, repeatable stride.
    for (path, stride) in [("cross", 1), ("jump", 7919)] {
        let inputs: Vec<_> = (0..4096)
            .map(|i| {
                let row = &m.rows[(i * stride) % m.rows.len()];
                (i128::from(row.tick) * G, Frame((row.due / G) as i64))
            })
            .collect();
        for inverse in [false, true] {
            let mut times = [0; 9];
            for elapsed in &mut times {
                let now = Instant::now();
                if inverse {
                    for &(_, frame) in &inputs {
                        black_box(m.sample_threshold(black_box(frame)).unwrap());
                    }
                } else {
                    for &(code, _) in &inputs {
                        black_box(m.frame_at_code(black_box(code)).unwrap());
                    }
                }
                *elapsed = now.elapsed().as_nanos() / inputs.len() as u128;
            }
            times.sort();
            eprintln!("grid path={path} inverse={inverse} ns/query min/median/max={}/{}/{}", times[0], times[4], times[8]);
        }
    }
    for frames in [64usize, 256, 1024] {
        for readers in [1usize, 100] {
            let mut times = [0; 9];
            let repeats = 1 + 32768 / (frames * readers);
            for elapsed in &mut times {
                let now = Instant::now();
                for _ in 0..repeats {
                    for i in 0..frames {
                        let x = origin + (i as i128 * G) / 25;
                        for _ in 0..readers {
                            black_box(m.frame_at_code(black_box(x)).unwrap());
                        }
                    }
                }
                *elapsed = now.elapsed().as_nanos() / repeats as u128;
            }
            times.sort();
            eprintln!("grid frames={frames} independent_projections={readers} block_ns min/median/max={}/{}/{}", times[0], times[4], times[8]);
        }
    }
}

// Independent joint coefficients prepared by the Python oracle.
fn transfer(pair: &[Segment], f: i128) -> Res<Value> {
    if !(-F..=F).contains(&f) {
        return Err(Error::Range);
    }
    pair[pair.partition_point(|r| r.from <= f).saturating_sub(1)].project(f, F)
}

fn event(t: i64, b: f64) -> Change {
    Change { tick: Tick(t), tempo: Tempo::Binary64(b) }
}

fn emit(id: usize, op: &str, x: i128, y: Value) {
    println!("{id} {op} {x} {} {}", y.code(), y.nearest());
}

fn pair(id: usize, hz: u32, events: &[Change], new: &[Change]) {
    let a = build(hz, events).unwrap();
    let revised = build(hz, new).unwrap();
    let pair = read_pair(id);
    let batch = crate::Retime::prepare(&a, &revised, UNLIMITED, Stop::Never).result.unwrap();

    let integer = PreparedMap::prepare(hz, events, UNLIMITED, Stop::Never).result.unwrap();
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
            let public = a.fractional_frame((t / G) as f64).unwrap();
            assert_eq!(public.as_f64().to_bits(), y.bits());
            assert_eq!(public.nearest().0 as i128, y.nearest());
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
            let public = a.fractional_tick((f / G) as f64).unwrap();
            assert_eq!(public.as_f64().to_bits(), y.bits());
            assert_eq!(public.nearest().0 as i128, y.nearest());
            println!("{id} clock {f} {} {}", y.code(), public.as_pulses().to_bits());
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
        let joint = transfer(&pair, f).unwrap();
        if f % G == 0 {
            let stored = Frame((f / G) as i64);
            let live = a.reanchor(&revised, stored, 0.).unwrap();
            assert_eq!(live.as_f64().to_bits(), a.estimate(&revised, f).unwrap().bits());
            assert_eq!(batch.place(stored), Ok(Frame(joint.nearest() as i64)), "map {id}, input {stored:?}");
            assert_eq!(a.place_in(&revised, stored, UNLIMITED, Stop::Never).result, Ok(Frame(joint.nearest() as i64)));
        }
        emit(id, "x", f, joint);
        let live = a.estimate(&revised, f).unwrap();
        println!("{id} live {f} {} {}", live.code(), live.bits());
    }
}
fn capacity() {
    let small: Vec<_> = (0..128).map(|i| event(960 * i, 100. + i as f64 / 73.)).collect();
    let region = Region::new(ALLOC);
    let ordinary = build(48_000, &small).unwrap();
    let m = region.change();
    assert_eq!(m.bytes_allocated - m.bytes_deallocated, 8192);
    assert_eq!(ordinary.rows.len(), 128);
    let mut polls = 0;
    let rejected = PreparedMap::prepare(
        48_000,
        &small,
        UNLIMITED,
        Stop::Poll(&mut || {
            polls += 1;
            polls == 10
        }),
    )
    .result;
    assert_eq!(rejected.unwrap_err(), Failure::Cancelled);
    assert_eq!(polls, 10);
    let now = Instant::now();
    for _ in 0..1000 {
        black_box(build(48_000, black_box(&small)).unwrap());
    }
    eprintln!("128 changes: retained=8192 avg_ns={}", now.elapsed().as_nanos() / 1000);
    let lead = 1_i64 << 34;
    let mut changes = vec![event(0, 93.75)];
    for i in 0..MAX - 1 {
        changes.push(event(lead + i as i64, if i % 2 == 0 { 144. } else { 120. }));
    }
    let start = Region::new(ALLOC);
    let witness = build(48_000, &changes[..96_001]).unwrap();
    let mem = start.change();
    assert_eq!(mem.reallocations, 0);
    assert_eq!(mem.allocations, 1);
    let end = (i128::from(lead) + 96_000) * G;
    grid_cost(&build(48_000, &small).unwrap(), 0);
    grid_cost(&witness, i128::from(lead) * G);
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
    let a = build(48_000, &changes).unwrap();
    let b = build(48_000, &second).unwrap();
    assert_eq!(size_of::<Row>(), 64);
    changes.push(event(lead + MAX as i64, 120.));
    assert!(build(48_000, &changes).is_ok());
    changes.pop();
    let mut prep = vec![];
    for _ in 0..9 {
        let s = Instant::now();
        black_box(build(48_000, black_box(&changes)).unwrap());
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
                    "live" => left.reanchor(&a, Frame(black_box((f / G) as i64)), 0.125).map(|v| v.0).map_err(|_| Error::Range),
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
            assert!(left.at(x).is_err() && left.inverse(x).is_err() && transfer(&stress, x).is_err() && left.estimate(&a, x).is_err());
        }
        let m = region.change();
        assert_eq!((m.allocations, m.deallocations, m.reallocations), (0, 0, 0));
        batches.sort();
        eprintln!("{op} ns min/median/max={}/{}/{} max_single={worst}", batches[0], batches[50], batches[100]);
    }
}
// Wall-clock observations only. Include entry, terminal cleanup and
// scheduling delays. Do not turn noisy timings into acceptance thresholds.
fn gaps<T>(label: &str, call: impl FnOnce(Stop<'_>) -> crate::Report<T>) -> crate::Report<T> {
    let mut polls = 0;
    let mut first = 0;
    let mut longest = 0;
    let start = Instant::now();
    let mut previous = start;
    let report = call(Stop::Poll(&mut || {
        let now = Instant::now();
        let gap = now.duration_since(previous).as_nanos();
        if polls == 0 {
            first = gap
        } else {
            longest = longest.max(gap)
        }
        previous = now;
        polls += 1;
        false
    }));
    let exit = previous.elapsed().as_nanos();
    eprintln!("poll {label} calls={polls} entry_ns={first} between_max_ns={longest} exit_ns={exit}");
    report
}

fn poll_cases() {
    let mut events: Vec<_> =
        (0..260_000).map(|i| Change { tick: Tick(i * 240), tempo: Tempo::Micros(400_000 + (i * 97 % 200_001) as u32) }).collect();
    for label in ["midi", "mixed"] {
        if label == "mixed" {
            events[259_998].tempo = Tempo::Hundredths(11_111);
            events[259_999].tempo = Tempo::Binary64(120.3);
        }
        let pre = gaps(&format!("preflight-{label}"), |stop| crate::Estimate::map(&events, UNLIMITED, stop));
        assert!(pre.result.is_ok());
        let m = gaps(label, |stop| PreparedMap::prepare(48_000, &events, UNLIMITED, stop));
        assert!(m.result.is_ok());
        assert_eq!(m.usage.retained_bytes, pre.result.unwrap().rows);
    }
    let limited = Limits { visits: AtMost(8192), ..UNLIMITED };
    assert_eq!(gaps("refusal", |stop| PreparedMap::prepare(48_000, &events, limited, stop)).result.unwrap_err(), Failure::WorkLimit);
    let mut remaining = 8192;
    let cancelled = gaps("cancel", |mut stop| {
        PreparedMap::prepare(
            48_000,
            &events,
            UNLIMITED,
            Stop::Poll(&mut || {
                remaining -= 1;
                stop.poll().is_err() || remaining == 0
            }),
        )
    });
    assert_eq!(cancelled.result.unwrap_err(), Failure::Cancelled);
    assert_eq!(cancelled.usage.retained_bytes, 0);
}

fn replay() {
    poll_cases();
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
        let report = PreparedMap::prepare(48_000, &v, Limits { visits: AtMost(331_380_000), ..UNLIMITED }, Stop::Never);
        let result = report.result;
        let mem = region.change();
        eprintln!(
            "replay rows={} peak={} elapsed_ms={} failure={:?}",
            v.len(),
            mem.bytes_allocated,
            start.elapsed().as_millis(),
            result.as_ref().err()
        );
        assert_eq!(report.usage.peak_bytes, mem.bytes_allocated);
        assert_eq!(report.usage.retained_bytes, mem.bytes_allocated - mem.bytes_deallocated);
        if count == 4999 {
            let again = gaps("map-replay", |stop| PreparedMap::prepare(48_000, &v, UNLIMITED, stop));
            assert_eq!(again.usage, report.usage);
            // More polls than starts proves we can interrupt exact replay.
            let mut polls = 0;
            let cancelled = PreparedMap::prepare(
                48_000,
                &v,
                UNLIMITED,
                Stop::Poll(&mut || {
                    polls += 1;
                    polls > v.len() + 1
                }),
            )
            .result;
            assert_eq!(cancelled.unwrap_err(), Failure::Cancelled);
            assert_eq!(polls, v.len() + 2);
            let m = result.unwrap();
            assert_eq!(mem.allocations, 2);
            assert_eq!(m.at(i128::from(t) * G).unwrap().code(), 2 * i128::from(count) * 16_777_216 * G);
        } else {
            assert_eq!(result.unwrap_err(), Failure::WorkLimit);
        }
    }
}

pub fn run() {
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
    let pulses = build(48_000, &[event(0, 135.)]).unwrap();
    for x in [9.0_f64 / 128., -9. / 128., 0.1, -0.1, f64::from_bits(1), -0., (9.0_f64 / 128.).next_down(), (9.0_f64 / 128.).next_up()] {
        let v = input(x.to_bits(), true).unwrap();
        assert_eq!(pulses.frame_at_pulse(x).unwrap().as_f64().to_bits(), pulses.at(v).unwrap().bits());
        emit(7, "p", i128::from(x.to_bits()), pulses.at(v).unwrap());
    }
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
        assert!(input(x.to_bits(), false).is_err());
    }
    let m = build(8000, &[event(0, 1000.)]).unwrap();
    for sign in [-1, 1] {
        assert_eq!(m.at(sign * T).unwrap().code(), sign * 2 * F);
        assert_eq!(m.inverse(sign * F).unwrap().code(), sign * 2 * T);
        assert_eq!(input((sign as f64 * 2_f64.powi(41)).to_bits(), false), Ok(sign * T));
        assert!(m.at(sign * (T + 1)).is_err() && m.inverse(sign * (F + 1)).is_err());
    }

    emit(1, "x", 4875 * G, transfer(&read_pair(1), 4875 * G).unwrap());
    // Direct evaluation of an integer product would overflow here.
    let extreme = build(767_999, &[event(0, 5.000000000000001)]).unwrap();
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
    let split = build(48_000, &long).unwrap();
    let original = build(48_000, &long[..1]).unwrap();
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
        let map = build(48_000, &events).unwrap();
        let integer = PreparedMap::prepare(48_000, &events, UNLIMITED, Stop::Never).result.unwrap();
        let due = i128::from(f) * G + i128::from(side > 0);
        assert_eq!(map.rows.last().unwrap().due, due);
        assert_eq!(map.at(i128::from(t) * G).unwrap().code(), 2 * i128::from(f) * G + side);
        assert_eq!(map.inverse(i128::from(f) * G).unwrap().code(), 2 * i128::from(t) * G - side);
        assert_eq!(integer.frame_at(Tick(t)).unwrap().at_or_after, Frame(f + i64::from(side > 0)));
        assert_eq!(integer.active_change(Frame(f)).unwrap(), events.len() - 1 - usize::from(side > 0));
        // Exact placement on each side of a half and the positive limit.
        let one = build(48_000, &[event(0, 120.)]).unwrap();
        let threshold = Frame((1 << 40) - f + 25 * t);
        if threshold.0 <= 1 << 40 {
            let want = if side > 0 { Err(Error::Range) } else { Ok(Frame(1 << 40)) };
            assert_eq!(crate::Retime::prepare(&one, &map, UNLIMITED, Stop::Never).result.unwrap().place(threshold), want);
            assert_eq!(one.place_in(&map, threshold, UNLIMITED, Stop::Never).result, want.map_err(Failure::Map));
        }
        events.pop();
        events.push(event(t, 240.));
        events.push(event(t + 1, 120.));
        let edited = build(48_000, &events).unwrap();
        let stored = Frame(25 * (t + 12));
        let placed = Frame(f + 287 + i64::from(side > 0));
        assert_eq!(one.place_in(&edited, stored, UNLIMITED, Stop::Never).result, Ok(placed));
        assert_eq!(crate::Retime::prepare(&one, &edited, UNLIMITED, Stop::Never).result.unwrap().place(stored), Ok(placed));
        println!("11 near {side} {t} {f}");
    }
    for sign in [-1, 1] {
        let tiny = input((sign as f64 * 0.125).to_bits(), false).unwrap();
        let split = sign * F - tiny;
        let live = m.estimate(&m, split).unwrap();
        assert_eq!(live.code(), 2 * split);
        assert_eq!(live.bits(), (sign as f64 * ((1_u64 << 40) as f64 - 0.125)).to_bits());
    }
    assert_eq!(crate::reserved::<u64>(usize::MAX).unwrap_err(), Error::Storage);
    native_edits();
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

fn native_edits() {
    use crate::Retime;
    for n in [128, 512, 10_000, 98_302] {
        let mut a: Vec<_> = (0..n).map(|i| event(i, 100.1 + i as f64 / 100_000.)).collect();
        let mut b: Vec<_> = (0..n).map(|i| event(i, 100.1 + (n - 1 - i) as f64 / 100_000.)).collect();
        a.push(event(n, 120.));
        b.push(event(n, 240.));
        if n < 98_303 {
            b.push(event(n + 1, 120.));
        }
        let left = build(48_000, &a).unwrap();
        let right = build(48_000, &b).unwrap();
        let x = Frame(40 * n);
        let start = Instant::now();
        let mem = Region::new(ALLOC);
        let report = left.place_in(&right, x, Limits { visits: AtMost(1 << 20), ..UNLIMITED }, Stop::Never);
        let result = report.result;
        let usage = mem.change();
        eprintln!("placement n={n} elapsed_us={} peak={} result={result:?}", start.elapsed().as_micros(), usage.bytes_allocated);
        assert_eq!(report.usage.peak_bytes, usage.bytes_allocated);
        assert_eq!(report.usage.retained_bytes, 0);
        if n == 512 {
            assert_eq!(gaps("isolated-replay", |stop| left.place_in(&right, x, UNLIMITED, stop)).result, result);
            let bulk = gaps("bulk-replay", |stop| {
                let region = Region::new(ALLOC);
                let report = Retime::prepare(&left, &right, UNLIMITED, stop);
                let mem = region.change();
                assert_eq!(mem.reallocations, 0);
                assert_eq!(report.usage.peak_bytes, mem.bytes_allocated);
                assert_eq!(report.usage.retained_bytes, mem.bytes_allocated - mem.bytes_deallocated);
                assert!(report.usage.peak_bytes > report.usage.retained_bytes);
                report
            });
            assert_eq!(bulk.result.unwrap().place(x).map_err(Failure::Map), result);
        }
        assert_eq!(usage.bytes_allocated, usage.bytes_deallocated);
        assert_eq!(usage.reallocations, 0);
        if n >= 10_000 {
            assert_eq!(result, Err(Failure::WorkLimit));
            let begin = Instant::now();
            let region = Region::new(ALLOC);
            assert_eq!(
                Retime::prepare(&left, &right, Limits { visits: AtMost(1 << 24), ..UNLIMITED }, Stop::Never).result.unwrap_err(),
                Failure::WorkLimit
            );
            let mem = region.change();
            assert_eq!(mem.bytes_allocated, mem.bytes_deallocated);
            eprintln!("bulk work limit n={n} elapsed_us={} peak={}", begin.elapsed().as_micros(), mem.bytes_allocated);
            assert_eq!(left.place_in(&left, Frame(1 << 40), UNLIMITED, Stop::Never).result, Ok(Frame(1 << 40)));
            assert_eq!(Retime::prepare(&left, &left, UNLIMITED, Stop::Never).result.unwrap().place(Frame(1 << 40)), Ok(Frame(1 << 40)));
            assert_eq!(left.frame_at(Tick(0)).unwrap().nearest, Frame(0));
        } else {
            assert_eq!(result, Ok(Frame(x.0 - 12)));
        }
    }

    for count in [128, 98_304] {
        let first: Vec<_> = (0..count).map(|i| event(i * 2, 100.1 + i as f64 / 100_000.)).collect();
        let second: Vec<_> = (0..count).map(|i| event((i * 2 - 1).max(0), 111.1 + i as f64 / 100_000.)).collect();
        let a = build(48_000, &first).unwrap();
        let b = build(48_000, &second).unwrap();
        let before = Instant::now();
        let region = Region::new(ALLOC);
        let report = Retime::prepare(&a, &b, UNLIMITED, Stop::Never);
        let batch = report.result.unwrap();
        let mem = region.change();
        assert_eq!(report.usage.peak_bytes, mem.bytes_allocated);
        assert_eq!(report.usage.retained_bytes, mem.bytes_allocated - mem.bytes_deallocated);
        eprintln!(
            "bulk n={count} prep_us={} retained={} peak={}",
            before.elapsed().as_micros(),
            mem.bytes_allocated - mem.bytes_deallocated,
            mem.bytes_allocated
        );
        let mut batches = [0u128; 9];
        let region = Region::new(ALLOC);
        for time in &mut batches {
            let mut prev = Frame(i64::MIN);
            let begin = Instant::now();
            for i in 0..100_000 {
                let frame = Frame(i * count * 58 / 100_000);
                let output = batch.place(black_box(frame)).unwrap();
                assert!(output >= prev);
                prev = output;
                if i % 1000 == 0 {
                    assert_eq!(a.place_in(&b, frame, UNLIMITED, Stop::Never).result, Ok(output));
                }
            }
            *time = begin.elapsed().as_nanos() / 100_000;
        }
        let calls = region.change();
        assert_eq!((calls.allocations, calls.reallocations, calls.deallocations), (0, 0, 0));
        batches.sort();
        eprintln!("bulk n={count} min/median/max ns={}/{}/{}", batches[0], batches[4], batches[8]);
        let start = Instant::now();
        let region = Region::new(ALLOC);
        for i in 0..10_000 {
            black_box(a.place_in(&b, Frame(black_box(i * count * 57 / 10_000)), UNLIMITED, Stop::Never).result.unwrap());
        }
        let single = region.change();
        eprintln!("individual n={count} avg_ns={} allocations={}", start.elapsed().as_nanos() / 10_000, single.allocations);
    }
}
