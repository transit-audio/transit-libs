//! Test-only reference. All fixtures use valid origins and sorted rows.
//! Integer BPM fixtures use a common exact frame subdivision. Keep the
//! LCM of the selected tempos below 10^12 so all products fit in i128.
use std::collections::BTreeSet;

const MAX_TICK: i64 = 1 << 41;
type Meter = (i64, i64, i64);
type Position = (i64, i64, i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Answer {
    signature: (i64, i64),
    start: i64,
    position: Position,
}

// Reflect negative ticks about the gap between -1 and 0. This lets the
// reference count only nonnegative complete bars and offsets.
fn locate(rows: &[Meter], tick: i64) -> Answer {
    let mut number = 1;
    let mut active = rows[0];
    for &next in &rows[1..] {
        if next.0 > tick {
            break;
        }
        number += (next.0 - active.0) / ((3840 / active.2) * active.1);
        active = next;
    }
    let (anchor, n, d) = active;
    let beat = 3840 / d;
    let width = beat * n;
    let distance = tick - anchor;
    let (bar, offset) = if distance < 0 {
        let reflected = -1 - distance;
        (number - 1 - reflected / width, width - 1 - reflected % width)
    } else {
        (number + distance / width, distance % width)
    };
    Answer { signature: (n, d), start: tick - offset, position: (bar, offset / beat + 1, offset % beat) }
}

fn recover(rows: &[Meter], (bar, beat, sub): Position) -> Option<i64> {
    // Walk the requested number of complete bars, spending a whole
    // signature run at a time. Widen before subtracting even at i64::MIN.
    let mut remaining = i128::from(bar) - 1;
    for (i, &(start, n, d)) in rows.iter().enumerate() {
        let unit = 3840 / d;
        let size = n * unit;
        if let Some(next) = rows.get(i + 1) {
            let count = i128::from((next.0 - start) / size);
            if remaining >= count {
                remaining -= count;
                continue;
            }
        }
        if !(1..=n).contains(&beat) || !(0..unit).contains(&sub) {
            return None;
        }
        let tick = i128::from(start + (beat - 1) * unit + sub) + remaining * i128::from(size);
        return (tick.abs() <= i128::from(MAX_TICK)).then_some(tick as i64);
    }
    None
}

fn misaligned(rows: &[Meter]) -> Option<(usize, i64, i64)> {
    for i in 1..rows.len() {
        let requested = rows[i].0;
        let start = locate(&rows[..i], requested).start;
        if start != requested {
            return Some((i, requested, start));
        }
    }
    None
}

struct Timeline {
    scale: i128,
    // Start tick and subdivisions per tick.
    slopes: Vec<(i64, i128)>,
}

type Indices = (usize, usize);
#[derive(Debug, PartialEq, Eq)]
struct Walk {
    seed: Indices,
    changes: Vec<(i64, Indices)>,
}

impl Timeline {
    fn new(hz: i64, tempos: &[(i64, i64)]) -> Self {
        let mut common = 1_i128;
        for &(_, bpm) in tempos {
            let (mut a, mut b) = (common, i128::from(bpm));
            while b != 0 {
                (a, b) = (b, a % b);
            }
            common = common / a * i128::from(bpm);
            assert!(common <= 1_000_000_000_000);
        }
        let slopes = tempos.iter().map(|&(t, bpm)| (t, common / i128::from(bpm) * i128::from(hz))).collect();
        Self { scale: common * 16, slopes }
    }

    // Evaluate the integrated step function by summing slope changes.
    // Input units are half ticks and output units are half subdivisions.
    fn integral(&self, halves: i64) -> i128 {
        let mut sum = i128::from(halves) * self.slopes[0].1;
        for pair in self.slopes.windows(2) {
            let elapsed = (halves - 2 * pair[1].0).max(0);
            sum += i128::from(elapsed) * (pair[1].1 - pair[0].1);
        }
        sum
    }

    // (floor, nearest, ceiling) for an in-range projection.
    fn project(&self, tick: i64) -> (i64, i64, i64) {
        let value = self.integral(tick * 2);
        let divisor = self.scale * 2;
        let floor = value.div_euclid(divisor);
        let ceil = -(-value).div_euclid(divisor);
        let nearest = (value.abs() + self.scale) / divisor * value.signum();
        (floor as i64, nearest as i64, ceil as i64)
    }

    // Find the last whole tick reached, then compare against its next
    // half tick. No division by a segment slope or cached frame origins.
    fn inverse(&self, frame: i64) -> (i64, i64) {
        let target = i128::from(frame) * self.scale * 2;
        let (mut lo, mut hi) = (-MAX_TICK, MAX_TICK + 1);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.integral(2 * mid) <= target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let half = self.integral(2 * lo + 1);
        let up = target > half || (target == half && frame > 0);
        (lo, lo + i64::from(up))
    }

    fn walk(&self, meters: &[Meter], start: i64, end: i64) -> Walk {
        let active = |frame| {
            let tick = self.inverse(frame).0;
            (self.slopes[1..].iter().filter(|row| row.0 <= tick).count(), meters[1..].iter().filter(|row| row.0 <= tick).count())
        };
        let candidates: BTreeSet<_> = self.slopes[1..]
            .iter()
            .map(|row| row.0)
            .chain(meters[1..].iter().map(|row| row.0))
            .map(|t| self.project(t).2)
            .filter(|&f| start < f && f < end)
            .collect();
        Walk { seed: active(start), changes: candidates.into_iter().map(|f| (f, active(f))).collect() }
    }
}

#[test]
fn reference_meter_examples() {
    let standard = [(0, 3, 4), (2880, 4, 4)];
    let one = [(0, 1, 4), (960, 4, 4)];
    let time = Timeline::new(44101, &[(0, 180)]);
    assert_eq!(locate(&standard, 2879).position, (1, 3, 959));
    assert_eq!(locate(&standard, 2879).start, 0);
    assert_eq!(locate(&standard, 2880).position, (2, 1, 0));
    assert_eq!(locate(&standard, 2880).start, 2880);
    assert_eq!(time.project(2880), (44101, 44101, 44101));
    for frame in [44100, 44101, 44102, 44101, 44100] {
        let (floor, nearest) = time.inverse(frame);
        assert_eq!(floor, if frame < 44101 { 2879 } else { 2880 });
        assert_eq!(nearest, 2880);
        assert_eq!(locate(&standard, floor).position.0, if frame < 44101 { 1 } else { 2 });
        assert_eq!(locate(&standard, nearest).position.0, 2);
    }
    assert_eq!(time.integral(1920) * 3, 44101 * time.scale * 2);
    assert_eq!(time.project(960), (14700, 14700, 14701));
    assert_eq!(time.inverse(14700), (959, 960));
    assert_eq!(locate(&one, time.inverse(14700).1).position, (2, 1, 0));
    for (frame, tick, position) in [
        (14700, 959, (1, 1, 959)),
        (14701, 960, (2, 1, 0)),
        (-14701, -961, (-1, 1, 959)),
        (-14700, -960, (0, 1, 0)),
        (-1, -1, (0, 1, 959)),
        (0, 0, (1, 1, 0)),
    ] {
        assert_eq!(time.inverse(frame).0, tick);
        assert_eq!(locate(&one, tick).position, position);
    }
    assert!(time.walk(&one, -1, 1).changes.is_empty());
    for (tick, expected) in [(480, (1, 2, 0)), (1440, (1, 4, 0)), (2879, (1, 6, 479)), (2880, (2, 1, 0))] {
        assert_eq!(locate(&[(0, 6, 8)], tick).position, expected);
    }
    for (tick, prior) in [(1920, 0), (4800, 3840)] {
        assert_eq!(misaligned(&[(0, 4, 4), (tick, 3, 4)]), Some((1, tick, prior)));
    }
    assert_eq!(misaligned(&[(0, 4, 4), (3840, 3, 4), (7680, 5, 4)]), Some((2, 7680, 6720)));
}

#[test]
fn reference_placement_examples() {
    let change = Timeline::new(48000, &[(0, 120), (960, 60)]);
    assert_eq!(recover(&[(0, 4, 4)], (2, 1, 0)), Some(3840));
    assert_eq!(change.project(3840), (168000, 168000, 168000));
    let halves = Timeline::new(48000, &[(0, 125)]);
    assert_eq!(halves.inverse(-12).1, -1);
    assert_eq!(halves.inverse(12).1, 1);
    let identity = Timeline::new(16000, &[(0, 1000)]);
    for tick in -100000..=100000 {
        assert_eq!(identity.project(tick).1, tick);
        assert_eq!(identity.inverse(tick), (tick, tick));
    }
    let equal = Timeline::new(16000, &[(0, 800), (2, 1000)]);
    assert_eq!(equal.project(3).1, 4);
    assert_eq!(equal.inverse(4).1, 4);
    let fast = Timeline::new(8000, &[(0, 1000), (59, 1000), (60, 1000)]);
    assert_eq!(fast.project(959).1, 480);
    assert_eq!(fast.project(960).1, 480);
    assert_eq!(fast.inverse(480).1, 960);
    let meters = [(0, 1, 64), (60, 2, 64)];
    let full = fast.walk(&meters, 29, 31);
    assert_eq!(full.seed, (0, 0));
    assert_eq!(full.changes, [(30, (2, 1))]);
    for (start, seed) in [(29, (0, 0)), (30, (2, 1))] {
        let piece = fast.walk(&meters, start, start + 1);
        assert_eq!(piece.seed, seed);
        assert!(piece.changes.is_empty());
    }
}

fn samples() -> impl Iterator<Item = i64> {
    let mut state = 17_u64;
    std::iter::from_fn(move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        Some((state >> 22) as i64 - MAX_TICK)
    })
}

#[test]
fn reference_signed_recovery() {
    for n in 1..=64 {
        for d in [1, 2, 4, 8, 16, 32, 64] {
            let span = n * (3840 / d);
            let rows = [(0, n, d), (3 * span, 7, 8), (3 * span + 3360, 1, 64)];
            assert_eq!(misaligned(&rows), None);
            for tick in
                samples().take(128).chain([-MAX_TICK, -span - 1, -span, -1, 0, 3 * span - 1, 3 * span, 3 * span + 3359, 3 * span + 3360, MAX_TICK])
            {
                let answer = locate(&rows, tick);
                let (bar, beat, sub) = answer.position;
                let (count, denom) = answer.signature;
                assert_eq!(recover(&rows, answer.position), Some(tick));
                assert_eq!(tick - answer.start, (beat - 1) * (3840 / denom) + sub);
                assert_eq!(recover(&rows, (bar, 0, sub)), None);
                assert_eq!(recover(&rows, (bar, count + 1, sub)), None);
                assert_eq!(recover(&rows, (bar, beat, 3840 / denom)), None);
            }
            for bar in [i64::MIN, i64::MAX] {
                assert_eq!(recover(&rows, (bar, 1, 0)), None);
            }
        }
    }
}

#[test]
fn reference_partitions() {
    let time = Timeline::new(8000, &[(0, 1000), (59, 1000), (60, 800), (100, 120), (180, 60), (182, 60)]);
    let meters = [(0, 1, 64), (60, 2, 64), (180, 2, 64), (300, 3, 4)];
    let mut points = samples().map(|x| x.rem_euclid(1600) - 100);
    for _ in 0..512 {
        let mut cuts = [(); 3].map(|_| points.next().unwrap());
        cuts.sort_unstable();
        let [a, b, c] = cuts;
        let whole = time.walk(&meters, a, c);
        let mut left = time.walk(&meters, a, b);
        let right = time.walk(&meters, b, c);
        let last = left.changes.last().map_or(left.seed, |entry| entry.1);
        if a < b && b < c && last != right.seed {
            left.changes.push((b, right.seed));
        }
        left.changes.extend(right.changes);
        assert_eq!(left, whole);
    }
}

use transit_time_musical::{
    Change, Failure, Frame, Limit, Limits, PreparedMap, Projection, Stop, Tempo, Tick,
    meter::{Grid, MeterChange, MeterError, MeterReport, Signature},
};

const MAX_FRAME: i64 = 1 << 40;
const OPEN: Limits = Limits { bytes: Limit::Unlimited, visits: Limit::Unlimited };

fn prepared(hz: u32, tempos: &[(i64, i64)]) -> PreparedMap {
    let rows: Vec<_> = tempos.iter().map(|&(start, bpm)| Change { tick: Tick(start), tempo: Tempo::Hundredths(bpm as u32 * 100) }).collect();
    PreparedMap::prepare(hz, &rows, OPEN, Stop::Never).result.unwrap()
}

fn rows(meters: &[Meter]) -> Vec<MeterChange> {
    meters.iter().map(|&(start, n, d)| MeterChange { tick: Tick(start), signature: Signature { numerator: n as u8, denominator: d as u8 } }).collect()
}

fn grid(hz: u32, tempos: &[(i64, i64)], meters: &[Meter]) -> Grid {
    Grid::prepare(prepared(hz, tempos), &rows(meters), OPEN, Stop::Never).result.unwrap()
}

fn compare(actual: transit_time_musical::meter::Position, answer: Answer) {
    assert_eq!((actual.bar, i64::from(actual.beat), i64::from(actual.tick)), answer.position);
    assert_eq!(actual.bar_start, Tick(answer.start));
    assert_eq!((i64::from(actual.signature.numerator), i64::from(actual.signature.denominator)), answer.signature);
}

fn check_tick(g: &Grid, meters: &[Meter], t: i64) {
    let expected = locate(meters, t);
    let p = g.position(Tick(t)).unwrap();
    compare(p, expected);
    assert_eq!(g.tick(p.bar, p.beat, p.tick), Ok(Tick(t)));
    assert_eq!(recover(meters, expected.position), Some(t));
}

fn check_frame(g: &Grid, time: &Timeline, meters: &[Meter], f: i64) {
    let (floor, nearest) = time.inverse(f);
    compare(g.containing(Frame(f)).unwrap(), locate(meters, floor));
    compare(g.nearest(Frame(f)).unwrap(), locate(meters, nearest));
}

fn check_bar(g: &Grid, time: &Timeline, meters: &[Meter], t: i64) {
    let answer = locate(meters, t);
    let (floor, nearest, ceil) = time.project(answer.start);
    assert_eq!(g.bar_frames(answer.position.0), Ok(Projection { at_or_before: Frame(floor), nearest: Frame(nearest), at_or_after: Frame(ceil) }));
    for f in [ceil - 1, ceil, ceil + 1] {
        check_frame(g, time, meters, f);
    }
}

fn observe(g: &Grid, a: i64, b: i64) -> Walk {
    let (seed, mut iter) = g.changes(Frame(a), Frame(b)).unwrap();
    let mut prior = seed;
    let mut changes = Vec::new();
    for event in &mut iter {
        assert_eq!(event.tempo, event.active.tempo != prior.tempo);
        assert_eq!(event.meter, event.active.meter != prior.meter);
        prior = event.active;
        changes.push((event.frame.0, (prior.tempo, prior.meter)));
    }
    assert!(iter.next().is_none());
    Walk { seed: (seed.tempo, seed.meter), changes }
}

#[test]
fn musical_coordinates_and_eligibility() {
    let tempos = [(0, 180)];
    let time = Timeline::new(44101, &tempos);
    let meters = [(0, 3, 4), (2880, 4, 4)];
    let g = grid(44101, &tempos, &meters);
    for t in [2879, 2880] {
        check_tick(&g, &meters, t);
        check_bar(&g, &time, &meters, t);
    }
    assert_eq!(g.tempo().tick_at(Frame(44101)).unwrap().nearest, Tick(2880));
    for f in [44100, 44101, 44102, 44101, 44100] {
        check_frame(&g, &time, &meters, f);
    }
    let short = [(0, 1, 4), (960, 4, 4)];
    let g = grid(44101, &tempos, &short);
    check_bar(&g, &time, &short, 960);
    for f in [14700, 14701, 14700, -14701, -14700, -1, 0] {
        check_frame(&g, &time, &short, f);
    }
    assert_eq!(observe(&g, -1, 14702), time.walk(&short, -1, 14702));
    let compound = [(0, 6, 8)];
    let g = grid(44101, &tempos, &compound);
    for t in [480, 1440, 2879, 2880] {
        check_tick(&g, &compound, t);
    }
    let tempos = [(0, 120), (960, 60)];
    let common = [(0, 4, 4)];
    let g = grid(48000, &tempos, &common);
    check_bar(&g, &Timeline::new(48000, &tempos), &common, 3840);
    let halves = grid(48000, &[(0, 125)], &common);
    for sign in [-1, 1] {
        compare(halves.nearest(Frame(sign * 12)).unwrap(), locate(&common, sign));
    }
}

#[test]
fn placement_limits_and_joint_events() {
    let meters = [(0, 1, 64), (60, 2, 64)];
    let unit = grid(16000, &[(0, 1000)], &meters);
    for t in -100000..=100000 {
        let frame = unit.tempo().frame_at(Tick(t)).unwrap().nearest;
        assert_eq!(frame, Frame(t));
        compare(unit.nearest(frame).unwrap(), locate(&meters, t));
    }
    let equal = grid(16000, &[(0, 800), (2, 1000)], &meters);
    assert_eq!(equal.tempo().frame_at(Tick(3)).unwrap().nearest, Frame(4));
    compare(equal.nearest(Frame(4)).unwrap(), locate(&meters, 4));
    let tempos = [(0, 1000), (59, 1000), (60, 1000)];
    let g = grid(8000, &tempos, &meters);
    for t in [959, 960] {
        let frame = g.tempo().frame_at(Tick(t)).unwrap().nearest;
        assert_eq!(frame, Frame(480));
        compare(g.nearest(frame).unwrap(), locate(&meters, 960));
    }
    let time = Timeline::new(8000, &tempos);
    for (a, b) in [(29, 31), (29, 30), (30, 31), (30, 30)] {
        assert_eq!(observe(&g, a, b), time.walk(&meters, a, b));
    }
}

#[test]
fn signed_queries_across_signatures() {
    for d in [1, 2, 4, 8, 16, 32, 64] {
        let width = 64 * (3840 / d);
        let meters = [(0, 64, d), (width, 1, 64), (width + 60, 5, 8)];
        let g = grid(8000, &[(0, 1000)], &meters);
        for t in samples().take(1024).chain([-MAX_TICK, -width - 1, -width, -1, 0, width - 1, width, width + 59, width + 60, MAX_TICK]) {
            check_tick(&g, &meters, t);
            let (bar, _, _) = locate(&meters, t).position;
            assert_eq!(g.tick(bar, 0, 0), Err(MeterError::Component));
            assert_eq!(g.tick(bar, 65, 0), Err(MeterError::Component));
            assert_eq!(g.tick(bar, 1, (3840 / locate(&meters, t).signature.1) as u16), Err(MeterError::Component));
        }
    }
}

#[test]
fn independent_revision_walks() {
    let tempos = [(0, 1000), (59, 1000), (60, 800), (100, 120), (180, 60), (182, 60)];
    let meters = [(0, 1, 64), (60, 2, 64), (180, 2, 64), (300, 3, 4)];
    let time = Timeline::new(8000, &tempos);
    let old = grid(8000, &tempos, &meters);
    let (_, ongoing) = old.changes(Frame(-1), Frame(2000)).unwrap();
    let new = grid(8000, &[(0, 500)], &[(0, 4, 4)]);
    assert_ne!(old.containing(Frame(30)), new.containing(Frame(30)));
    assert!(observe(&new, -1, 2000).changes.is_empty());
    assert_eq!(ongoing.map(|e| (e.frame.0, (e.active.tempo, e.active.meter))).collect::<Vec<_>>(), time.walk(&meters, -1, 2000).changes);
    let mut points = samples().map(|x| x.rem_euclid(1600) - 100);
    for _ in 0..512 {
        let mut cuts = [(); 3].map(|_| points.next().unwrap());
        cuts.sort_unstable();
        let [a, b, c] = cuts;
        for (start, end) in [(a, c), (a, b), (b, c)] {
            assert_eq!(observe(&old, start, end), time.walk(&meters, start, end));
        }
        check_frame(&old, &time, &meters, b);
        check_bar(&old, &time, &meters, b);
    }
}

fn attempt(input: &[Meter], limits: Limits, stop: Stop<'_>) -> MeterReport {
    Grid::prepare(prepared(44101, &[(0, 180)]), &rows(input), limits, stop)
}

#[test]
fn invalid_tables_and_prefix_repair() {
    for (input, expected) in [
        (vec![], MeterError::Empty),
        (vec![(1, 4, 4)], MeterError::Origin),
        (vec![(0, 4, 4), (0, 3, 4)], MeterError::Order),
        (vec![(0, 4, 4), (3840, 3, 4), (0, 4, 4)], MeterError::Order),
        (vec![(0, 0, 4)], MeterError::Signature),
        (vec![(0, 65, 4)], MeterError::Signature),
        (vec![(0, 4, 0)], MeterError::Signature),
        (vec![(0, 4, 3)], MeterError::Signature),
        (vec![(0, 4, 128)], MeterError::Signature),
        (vec![(0, 1, 64), (MAX_TICK / 60 * 60, 4, 4)], MeterError::Range),
        (vec![(0, 1, 64), (MAX_TICK / 60 * 60 + 60, 4, 4)], MeterError::Range),
    ] {
        let report = attempt(&input, OPEN, Stop::Never);
        assert_eq!(report.result.unwrap_err(), expected);
        assert_eq!(report.usage.retained_bytes, 0);
    }
    for input in [vec![(0, 4, 4), (1920, 3, 4)], vec![(0, 4, 4), (4800, 3, 4)], vec![(0, 4, 4), (3840, 3, 4), (7680, 5, 4)]] {
        let (row, requested, preceding) = misaligned(&input).unwrap();
        assert_eq!(
            attempt(&input, OPEN, Stop::Never).result.unwrap_err(),
            MeterError::OffBar { row, requested: Tick(requested), preceding: Tick(preceding) }
        );
    }
    let corrected = [(0, 4, 4), (3840, 3, 4), (6720, 5, 4)];
    check_tick(&attempt(&corrected, OPEN, Stop::Never).result.unwrap(), &corrected, 6720);
}

#[test]
fn exact_limits_and_early_exit() {
    let input = [(0, 4, 4), (3840, 3, 4), (6720, 5, 4)];
    let report = attempt(&input, OPEN, Stop::Never);
    report.result.unwrap();
    let usage = report.usage;
    assert_eq!(usage.rows, 3);
    assert_eq!(usage.limbs, 0);
    assert!(usage.retained_bytes > 0 && usage.retained_bytes <= usage.peak_bytes);
    let exact = Limits { bytes: Limit::AtMost(usage.peak_bytes), visits: Limit::AtMost(3) };
    attempt(&input, exact, Stop::Never).result.unwrap();
    let short = Limits { bytes: Limit::AtMost(usage.peak_bytes - 1), ..exact };
    let report = attempt(&input, short, Stop::Never);
    assert_eq!(report.result.unwrap_err(), MeterError::Preparation(Failure::ByteLimit));
    assert_eq!(report.usage.retained_bytes, 0);
    for completed in 0..3 {
        let limited = Limits { visits: Limit::AtMost(completed), ..exact };
        let report = attempt(&input, limited, Stop::Never);
        assert_eq!(report.result.unwrap_err(), MeterError::Preparation(Failure::WorkLimit));
        assert_eq!(report.usage.rows, completed);
        assert_eq!(report.usage.retained_bytes, 0);
    }
    let mut polls = 0;
    let mut keep_going = || {
        polls += 1;
        false
    };
    attempt(&input, OPEN, Stop::Poll(&mut keep_going)).result.unwrap();
    assert!(polls >= input.len());
    for cancel_at in 1..=polls {
        let mut seen = 0;
        let mut cancel = || {
            seen += 1;
            seen == cancel_at
        };
        let report = attempt(&input, OPEN, Stop::Poll(&mut cancel));
        assert_eq!(report.result.unwrap_err(), MeterError::Preparation(Failure::Cancelled));
        assert_eq!(report.usage.retained_bytes, 0);
        assert!(report.usage.rows <= 3);
        if cancel_at == 1 {
            assert_eq!(report.usage.peak_bytes, 0);
            assert_eq!(report.usage.rows, 0);
        }
    }
}

#[test]
fn endpoint_errors_and_independent_anchors() {
    let meters = [(0, 4, 4)];
    let g = grid(8000, &[(0, 1000)], &meters);
    for sign in [-1, 1] {
        let boundary = sign * MAX_FRAME;
        check_frame(&g, &Timeline::new(8000, &[(0, 1000)]), &meters, boundary);
        assert!(observe(&g, boundary, boundary).changes.is_empty());
        let outside = Frame(boundary + sign);
        assert_eq!(g.nearest(outside), Err(MeterError::Range));
        assert_eq!(g.containing(outside), Err(MeterError::Range));
        assert!(matches!(g.changes(outside, outside), Err(MeterError::Range)));
        assert_eq!(g.position(Tick(sign * (MAX_TICK + 1))), Err(MeterError::Range));
    }
    for bar in [i64::MIN, i64::MAX] {
        assert_eq!(g.tick(bar, 1, 0), Err(MeterError::Range));
        assert_eq!(g.bar_frames(bar), Err(MeterError::Range));
    }
    assert!(matches!(g.changes(Frame(1), Frame(0)), Err(MeterError::Reversed)));
    let first = g.position(Tick(-MAX_TICK)).unwrap();
    assert!(first.bar_start.0 < -MAX_TICK);
    assert_eq!(g.tick(first.bar, 1, 0), Err(MeterError::Range));
    assert_eq!(g.bar_frames(first.bar), Err(MeterError::Range));
    let slow = grid(768000, &[(0, 5)], &meters);
    check_tick(&slow, &meters, MAX_TICK);
    assert_eq!(slow.bar_frames(locate(&meters, MAX_TICK).position.0), Err(MeterError::Range));
}

#[test]
fn exact_inverse_and_adjacent_frames() {
    let meters = [(0, 3, 4), (2880, 4, 4)];
    let g = grid(44101, &[(0, 180)], &meters);
    for (frame, floor, nearest, ceil) in [(44100, 2879, 2880, 2880), (44101, 2880, 2880, 2880), (44102, 2880, 2880, 2881)] {
        assert_eq!(g.tempo().tick_at(Frame(frame)), Ok(Projection { at_or_before: Tick(floor), nearest: Tick(nearest), at_or_after: Tick(ceil) }));
        compare(g.containing(Frame(frame)).unwrap(), locate(&meters, floor));
        compare(g.nearest(Frame(frame)).unwrap(), locate(&meters, nearest));
    }
}

#[test]
fn fractional_tempo_start_without_meter_change() {
    let g = grid(8000, &[(0, 1000), (59, 1000)], &[(0, 4, 4)]);
    assert_eq!(g.tempo().frame_at(Tick(59)), Ok(Projection { at_or_before: Frame(29), nearest: Frame(30), at_or_after: Frame(30) }));
    let (seed, mut events) = g.changes(Frame(29), Frame(31)).unwrap();
    assert_eq!((seed.tempo, seed.meter), (0, 0));
    let event = events.next().unwrap();
    assert_eq!(event.frame, Frame(30));
    assert!(event.tempo);
    assert!(!event.meter);
    assert_eq!((event.active.tempo, event.active.meter), (1, 0));
    assert!(events.next().is_none());
    for (frame, tempo) in [(29, 0), (30, 1)] {
        let part = observe(&g, frame, frame + 1);
        assert_eq!(part.seed, (tempo, 0));
        assert!(part.changes.is_empty());
    }
}

#[test]
fn interrupted_prefix_accounting() {
    let input = [(0, 4, 4), (3840, 3, 4), (6720, 5, 4), (11520, 1, 64)];
    let mut calls = 0;
    let mut count = || {
        calls += 1;
        false
    };
    let success = attempt(&input, OPEN, Stop::Poll(&mut count));
    success.result.unwrap();
    let total = input.len() as u128;
    assert_eq!(success.usage.rows, total);
    assert!(calls >= input.len());

    // Additional polls are allowed. Observe progress across successive
    // interruption points without deriving a row number from a poll number.
    let mut previous = 0;
    for at in 1..=calls {
        let mut seen = 0;
        let mut stop = || {
            seen += 1;
            seen >= at
        };
        let report = attempt(&input, OPEN, Stop::Poll(&mut stop));
        assert_eq!(report.result.unwrap_err(), MeterError::Preparation(Failure::Cancelled));
        let usage = report.usage;
        assert_eq!(usage.retained_bytes, 0);
        assert_eq!(usage.limbs, 0);
        assert!((previous..=total).contains(&usage.rows));
        if at == 1 {
            assert_eq!((usage.rows, usage.peak_bytes), (0, 0));
        }
        previous = usage.rows;
    }
    // There must be a poll between the penultimate and final rows.
    assert!(previous >= total - 1);

    for allowed in 0..total {
        let limits = Limits { visits: Limit::AtMost(allowed), ..OPEN };
        let report = attempt(&input, limits, Stop::Never);
        assert_eq!(report.result.unwrap_err(), MeterError::Preparation(Failure::WorkLimit));
        assert_eq!(report.usage.rows, allowed);
        assert_eq!(report.usage.limbs, 0);
        assert_eq!(report.usage.retained_bytes, 0);
    }
}
