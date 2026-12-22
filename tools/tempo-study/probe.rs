//! Standalone feasibility experiment. See docs/architecture/tempo-preparation.md.
#![forbid(unsafe_code)]
#[cfg(feature = "production")]
mod meter;
#[cfg(feature = "production")]
mod production;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::{alloc::System, hint::black_box, time::Instant};
#[global_allocator]
static ALLOC: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;
const LIMIT: i64 = 1 << 40;
const MAX: usize = 10_001;
const U: u128 = 1 << 96;
const MASK: u128 = U - 1;

#[derive(Clone, Copy)]
enum Source {
    Hundredths(u32),
    Micros(u32),
    Binary(f64),
}
#[derive(Clone, Copy)]
struct Event {
    tick: i64,
    source: Source,
}
#[derive(Debug, PartialEq)]
enum Error {
    Rate,
    Tempo,
    Order,
    Range,
    Count,
    Storage,
}
type Res<T> = Result<T, Error>;
fn ratio(hz: u32, src: Source) -> Res<(u128, u64)> {
    let (num, den) = match src {
        Source::Hundredths(h) => (h as u128, 100),
        Source::Micros(us) => (60_000_000, us as u128),
        Source::Binary(b) if (5.0..=1000.0).contains(&b) => {
            let bits = b.to_bits();
            (((bits & ((1 << 52) - 1)) | (1 << 52)) as u128, 1u128 << (1075 - (bits >> 52)))
        }
        _ => return Err(Error::Tempo),
    };
    if den == 0 || num < 5 * den || num > 1000 * den {
        return Err(Error::Tempo);
    }
    let p = hz as u128 * den;
    let q = 16 * num;
    let (mut a, mut b) = (p, q);
    while b != 0 {
        (a, b) = (b, a % b)
    }
    Ok((p / a, (q / a) as u64))
}
#[derive(Debug, PartialEq)]
struct Row {
    p: i128,
    intercept: i128,
    q: i64,
    tick: i64,
    due: i64,
}
#[derive(Debug, PartialEq, Clone, Copy)]
struct Projection {
    floor: i64,
    ceil: i64,
    nearest: i64,
}
fn project(n: i128, d: i128, bound: i64) -> Res<Projection> {
    if n.abs() > d * bound as i128 {
        return Err(Error::Range);
    }
    let lo = n.div_euclid(d) as i64;
    let rem = n.rem_euclid(d);
    Ok(Projection { floor: lo, ceil: lo + i64::from(rem != 0), nearest: lo + i64::from(2 * rem > d || (2 * rem == d && n >= 0)) })
}
impl Row {
    fn frame(&self, t: i64) -> Res<Projection> {
        if t.unsigned_abs() > 2 * LIMIT as u64 {
            return Err(Error::Range);
        }
        project(4 * self.p * t as i128 + self.intercept, 4 * self.q as i128, LIMIT)
    }
    fn tick(&self, f: i64) -> Res<Projection> {
        if f.unsigned_abs() > LIMIT as u64 {
            return Err(Error::Range);
        }
        project(4 * self.q as i128 * f as i128 - self.intercept, 4 * self.p, 2 * LIMIT)
    }
}
fn at_tick(rows: &[Row], t: i64) -> &Row {
    &rows[rows.partition_point(|s| s.tick <= t).saturating_sub(1)]
}
fn at_frame(rows: &[Row], f: i64) -> &Row {
    &rows[rows.partition_point(|s| s.due <= f).saturating_sub(1)]
}

// Divide a positive duration into whole frames, 96 fractional bits and
// a remainder in units of 2^-96 / q. No 200-bit product.
fn duration(row: &Row, end: i64) -> (u128, u128, u64) {
    let n = (end - row.tick) as u128 * row.p as u128;
    let q = row.q as u128;
    let a = (n % q) << 48;
    let b = (a % q) << 48;
    (n / q, ((a / q) << 48) + (b / q), (b % q) as u64)
}
fn reserved<T>(n: usize) -> Res<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::Storage)?;
    Ok(v)
}
// Exact sum A/D of the omitted residuals. Replay only through the
// latest ambiguous start, at most once per duration. Limb order is low first.
#[derive(Default)]
struct Residual {
    limbs: Vec<(u32, u32)>,
    through: usize,
    work: u64,
}
impl Residual {
    fn advance(&mut self, rows: &[Row], end: i64, count: usize) -> Res<()> {
        if self.limbs.is_empty() {
            self.limbs = reserved((53 * count + 128).div_ceil(32))?;
            self.limbs.push((0, 1));
        }
        for i in self.through..rows.len() {
            let row = &rows[i];
            let next = rows.get(i + 1).map_or(end, |r| r.tick);
            let (_, _, r) = duration(row, next);
            if r == 0 {
                continue;
            }
            let (mut a, mut d) = (0u128, 0u128);
            self.work += self.limbs.len() as u64;
            for (x, y) in &mut self.limbs {
                a += *x as u128 * row.q as u128 + *y as u128 * r as u128;
                d += *y as u128 * row.q as u128;
                (*x, *y) = (a as u32, d as u32);
                a >>= 32;
                d >>= 32;
            }
            while a != 0 || d != 0 {
                self.limbs.push((a as u32, d as u32));
                a >>= 32;
                d >>= 32;
            }
        }
        self.through = rows.len();
        Ok(())
    }
    // Compare m*A with gap*D using signed carries, without temporary vectors.
    fn compare(&self, m: u128, gap: u128) -> i128 {
        let mut carry = 0i128;
        let mut nonzero = false;
        for &(a, d) in &self.limbs {
            carry += a as i128 * m as i128 - d as i128 * gap as i128;
            nonzero |= carry as u32 != 0;
            carry >>= 32;
        }
        if carry < 0 {
            -1
        } else if carry > 0 || nonzero {
            1
        } else {
            0
        }
    }
}
struct Study {
    rows: Vec<Row>,
    ambiguous: usize,
    limbs: usize,
    work: u64,
}
// Hold the omitted fractional units over a small common denominator.
// The sum is below 10,001 and the multiplier below 2^54.
fn extend((num, den): (u128, u128), r: u64, q: u64) -> Option<(u128, u128)> {
    if r == 0 {
        return Some((num, den));
    }
    let (mut a, mut b) = (den as u64, q);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let factor = (q / a) as u128;
    let next = den * factor;
    if next >= 1 << 58 { None } else { Some((num * factor + r as u128 * (den / a as u128), next)) }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Hybrid,
    Replay,
    Force,
}
fn prepare(hz: u32, events: &[Event], mode: Mode) -> Res<Study> {
    if !(8000..=768_000).contains(&hz) {
        return Err(Error::Rate);
    }
    if events.is_empty() || events.len() > MAX {
        return Err(Error::Count);
    }
    let mut rows: Vec<Row> = reserved(events.len())?;
    let (mut whole, mut frac, mut width) = (0u128, 0u128, 0u128);
    let mut exact = Residual::default();
    let mut small = (mode == Mode::Hybrid).then_some((0, 1));
    let mut ambiguous = 0;
    for ev in events {
        let t = ev.tick;
        if !(0..=2 * LIMIT).contains(&t) {
            return Err(Error::Range);
        }
        if let Some(prev) = rows.last() {
            if t <= prev.tick {
                return Err(Error::Order);
            }
            let (w, f, r) = duration(prev, t);
            frac += f;
            whole += w + (frac >> 96);
            frac &= MASK;
            width += u128::from(r != 0);
            small = small.and_then(|v| extend(v, r, prev.q as u64));
        } else if t != 0 {
            return Err(Error::Order);
        }
        if whole > LIMIT as u128 || (whole == LIMIT as u128 && (frac != 0 || width != 0)) {
            return Err(Error::Range);
        }
        let (p, q) = ratio(hz, ev.source)?;
        let m = 2 * q as u128;
        let product = ((((frac >> 64) * m) & 0xffff_ffff) << 64) + (frac as u64 as u128) * m;
        let cell = whole * m + (((frac >> 64) * m) >> 32) + (product >> 96);
        let residue = product & MASK;
        let gap = U - residue;
        let uncertain = width > 0 && gap < width * m;
        if mode == Mode::Force || (uncertain && small.is_none()) {
            exact.advance(&rows, t, events.len())?;
        }
        let code = if uncertain {
            ambiguous += 1;
            let side = if let Some((a, d)) = small { (a * m).cmp(&(d * gap)) as i128 } else { exact.compare(m, gap) };
            2 * (cell as i128 + 1) + side
        } else {
            2 * cell as i128 + i128::from(residue != 0 || width != 0)
        };
        let due = project(code, 4 * q as i128, LIMIT)?.ceil;
        rows.push(Row { p: p as i128, intercept: code - 4 * p as i128 * t as i128, q: q as i64, tick: t, due });
    }
    Ok(Study { rows, ambiguous, limbs: exact.limbs.len(), work: exact.work })
}
fn events(name: &str) -> Vec<Event> {
    use Source::*;
    let mut v = vec![];
    let mut tick = 0;
    let mut push = |source, length| {
        v.push(Event { tick, source });
        tick += length;
    };
    match name {
        "single" => push(Binary(120.), 1),
        "mixed" => {
            for i in 0..128 {
                push(
                    match i % 3 {
                        0 => Hundredths(10_001 + i),
                        1 => Micros(500_001 + i),
                        _ => Binary(100. + i as f64 / 73.),
                    },
                    960,
                )
            }
        }
        "ramp" => {
            for i in 0..10_000 {
                push(Binary(90. + 60. * (i as f64 / 10_000.)), 480)
            }
        }
        "alternating" => {
            for _ in 0..5000 {
                push(Binary(144.), 1);
                push(Binary(120.), 1);
            }
        }
        "complement" => {
            for pass in 0..2 {
                for i in 0..4999 {
                    let q = 4_194_305 + 2 * i;
                    push(Binary(3000. * q as f64 / 134_217_728.), if pass == 0 { 1 } else { q - 1 });
                }
            }
            push(Binary(120.), 1);
        }
        "decimal" => {
            for i in 0..10_000 {
                push(Hundredths(6001 + i), 480)
            }
        }
        "midi" => {
            for i in 0..10_000 {
                push(Micros(400_000 + i), 480)
            }
        }
        "dense" => {
            for _ in 0..MAX {
                push(Binary(1000.), 1)
            }
        }
        "edge" => {
            push(Binary(93.75), 1 << 34);
            for _ in 0..5000 {
                push(Binary(144.), 1);
                push(Binary(120.), 1);
            }
        }
        _ => unreachable!(),
    }
    v
}
fn verify() {
    use Source::*;
    let counter = Region::new(ALLOC);
    drop(black_box(vec![0u8; black_box(32)]));
    let sample = counter.change();
    assert_eq!((sample.allocations, sample.deallocations), (1, 1));
    let m = |t, source| Event { tick: t, source };
    let bad = |hz, e: &[Event], why| assert_eq!(prepare(hz, e, Mode::Hybrid).err(), Some(why));
    bad(7999, &[m(0, Binary(120.))], Error::Rate);
    bad(768_001, &[], Error::Rate);
    bad(48000, &[], Error::Count);
    bad(48000, &vec![m(0, Binary(90.)); MAX + 1], Error::Count);
    for s in [
        Binary(f64::NAN),
        Binary(f64::INFINITY),
        Binary(-0.),
        Binary(4.99),
        Binary(1000.01),
        Micros(0),
        Micros(59_999),
        Micros(12_000_001),
        Hundredths(499),
        Hundredths(100_001),
    ] {
        bad(48000, &[m(0, s)], Error::Tempo);
    }
    for t in [0, 1] {
        bad(48000, &[m(t, Binary(5.)), m(0, Binary(5.))], Error::Order);
    }
    bad(768000, &[m(0, Binary(5.)), m(2 * LIMIT, Binary(120.))], Error::Range);
    let fast = prepare(8000, &[m(0, Binary(1000.)), m(2 * LIMIT, Micros(60_000))], Mode::Hybrid).unwrap();
    let a = &fast.rows[0];
    for t in [-2 * LIMIT, 2 * LIMIT] {
        assert_eq!(a.frame(t).unwrap().nearest, t / 2);
        assert_eq!(a.tick(t / 2).unwrap().nearest, t);
    }
    for x in [i64::MIN, i64::MAX] {
        assert_eq!(a.frame(x), Err(Error::Range));
        assert_eq!(a.tick(x), Err(Error::Range));
    }
    for s in [Hundredths(12_000), Binary(120.), Micros(500_000)] {
        assert_eq!(ratio(48_000, s), Ok((25, 1)));
    }
    for hz in [8000, 44_100, 48_000, 767_999, 768_000] {
        for b in [5., 5f64.next_up(), 1000f64.next_down(), 1000.] {
            let slow = prepare(hz, &[m(0, Binary(b))], Mode::Hybrid).unwrap();
            let r = &slow.rows[0];
            assert!(r.p < 1 << 66 && r.q < 1 << 53);
            for sign in [-1, 1] {
                let edge = sign * LIMIT;
                let x = r.tick(edge).unwrap();
                let inner = if sign > 0 { x.floor } else { x.ceil };
                assert!(r.frame(inner).is_ok());
                assert_eq!(r.frame(inner + sign), Err(Error::Range));
            }
        }
    }
    let placed = |source| prepare(48_000, &[m(0, source)], Mode::Hybrid).unwrap().rows[0].frame(7).unwrap().nearest;
    assert_eq!((placed(Hundredths(6720)), placed(Binary(67.2))), (313, 312));
    for (b, t, n) in [(159., 53, 1000), (165., 11, 200), (90., 960, 32000), (114., 19, 500)] {
        let study = prepare(48000, &[m(0, Binary(b)), m(t, Binary(120.))], Mode::Hybrid).unwrap();
        assert_eq!(study.rows[1].due, n);
        assert_eq!(at_frame(&study.rows, n - 1).tick, 0);
        assert_eq!(at_frame(&study.rows, n).tick, t);
        assert_eq!(study.rows[0].tick(n).unwrap().ceil, t);
    }
    for (s, t, n) in [(Hundredths(12010), 1201, 30000), (Binary(120.1), 1201, 30001)] {
        let study = prepare(48_000, &[m(0, s), m(t, Binary(120.))], Mode::Hybrid).unwrap();
        assert_eq!(study.rows[1].due, n);
    }
    let a = prepare(48_000, &[m(0, Binary(144.))], Mode::Hybrid).unwrap();
    for t in [-195i64, 195] {
        assert_eq!(a.rows[0].frame(t).unwrap().nearest, t.signum() * 4063);
    }
    let mut residual = Residual::default();
    residual.limbs.push((2, 3));
    assert_eq!([2, 3, 4].map(|n| residual.compare(9, n * 2)), [1, 0, -1]);
}
const NAMES: [&str; 9] = ["single", "mixed", "ramp", "decimal", "midi", "alternating", "dense", "edge", "complement"];
fn rate(name: &str) -> u32 {
    if name == "dense" { 8000 } else { 48000 }
}
fn dump() {
    for name in NAMES {
        let data = events(name);
        let study = prepare(rate(name), &data, Mode::Hybrid).unwrap();
        let rows = &study.rows;
        assert_eq!(rows, &prepare(rate(name), &data, Mode::Replay).unwrap().rows);
        #[cfg(feature = "production")]
        production::check(name, &data, rows);
        for row in rows {
            print!("{name} {} {} {} {} {}", row.tick, row.p, row.q, row.intercept, row.due);
            for offset in -1..=1 {
                let t = row.tick + offset;
                let n = row.due + offset;
                for x in [at_tick(rows, t).frame(t).unwrap(), at_frame(rows, n).tick(n).unwrap()] {
                    print!(" {} {} {}", x.floor, x.ceil, x.nearest);
                }
            }
            println!();
        }
    }
}
fn query(rows: &[Row], i: usize) -> i64 {
    let r = &rows[(i * 7919) % rows.len()];
    let t = r.tick + (i % 5) as i64 - 2;
    let n = r.due + (i % 5) as i64 - 2;
    let a = at_tick(rows, t).frame(t).unwrap();
    let b = at_frame(rows, n).tick(n).unwrap();
    black_box((a, b));
    a.nearest ^ b.ceil
}
fn stats(mut values: Vec<f64>) -> String {
    values.sort_by(f64::total_cmp);
    let med = values[values.len() / 2];
    let min = values[0];
    let max = values[values.len() - 1];
    for v in &mut values {
        *v = (*v - med).abs();
    }
    values.sort_by(f64::total_cmp);
    format!("{min:.3}/{med:.3}/{:.3}/{max:.3}", values[values.len() / 2])
}
fn bench(name: &str, mode: Mode) {
    let data = events(name);
    let start = Region::new(ALLOC);
    let study = prepare(rate(name), &data, mode).unwrap();
    let mem = start.change();
    assert_eq!(mem.reallocations, 0);
    assert_eq!(mem.allocations, 1 + usize::from(study.limbs != 0));
    let live = mem.bytes_allocated - mem.bytes_deallocated;
    assert_eq!(live, study.rows.capacity() * size_of::<Row>());
    let rows = study.rows.as_slice();
    let qstart = Region::new(ALLOC);
    for i in 0..100_000 {
        black_box(query(rows, i));
    }
    for invalid in [i64::MAX, i64::MIN] {
        assert!(at_frame(rows, invalid).tick(invalid).is_err());
        assert!(at_tick(rows, invalid).frame(invalid).is_err());
    }
    let memq = qstart.change();
    assert_eq!((memq.allocations, memq.deallocations, memq.reallocations), (0, 0, 0));
    let mut qtimes = vec![];
    let mut ptimes = vec![];
    let reps = match name {
        "single" => 10000,
        "mixed" => 100,
        _ => 1,
    };
    for _ in 0..9 {
        let t = Instant::now();
        for _ in 0..reps {
            black_box(prepare(rate(name), black_box(&data), mode).unwrap());
        }
        ptimes.push(t.elapsed().as_secs_f64() * 1e6 / reps as f64);
        let t = Instant::now();
        for i in 0..100_000 {
            black_box(query(black_box(rows), i));
        }
        qtimes.push(t.elapsed().as_secs_f64() * 1e9 / 100_000.);
    }
    println!(
        "{name} mode={mode:?} n={} live={live} peak={} allocs={} ambiguous={} limbs={} work={} prep_us={} pair_ns={}",
        rows.len(),
        mem.bytes_allocated,
        mem.allocations,
        study.ambiguous,
        study.limbs,
        study.work,
        stats(ptimes),
        stats(qtimes)
    );
}
fn main() {
    verify();
    if std::env::args().nth(1).as_deref() == Some("dump") {
        dump();
        return;
    }
    println!("event={} row={}", size_of::<Event>(), size_of::<Row>());
    #[cfg(feature = "production")]
    meter::check();
    for name in NAMES {
        bench(name, Mode::Hybrid);
        #[cfg(feature = "production")]
        production::bench(name);
    }
    bench("ramp", Mode::Force);
    bench("midi", Mode::Replay);
    bench("alternating", Mode::Replay);
}
