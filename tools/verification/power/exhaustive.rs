//! Exhaust all words in the study domains. No timing or correct rounding claim.
#![forbid(unsafe_code)]
#[allow(dead_code)]
mod kernel;
use kernel::*;
#[derive(Default)]
struct Stats {
    rel: f64,
    abs: f64,
    units: f64,
    steps: u32,
    x: [u32; 4],
    below: u64,
    above: u64,
    back: u64,
    prev: f32,
}
impl Stats {
    #[inline(always)]
    fn observe(&mut self, x: f32, r: f64, z: f32, units: f64) {
        let a = z as f64;
        if z < self.prev {
            self.back += 1;
        }
        self.prev = z;
        if r.abs() > f32::MAX as f64 {
            self.above += 1;
            return;
        }
        if r.abs() < f32::MIN_POSITIVE as f64 && r != 0. {
            self.below += 1;
            return;
        }
        let abs = (a - r).abs();
        let rel = if r == 0. {
            assert_eq!(z, 0.);
            0.
        } else {
            abs / r.abs()
        };
        let steps = z.to_bits().abs_diff((r as f32).to_bits());
        if rel > self.rel {
            self.rel = rel;
            self.x[0] = x.to_bits();
        }
        if abs > self.abs {
            self.abs = abs;
            self.x[1] = x.to_bits();
        }
        if steps > self.steps {
            self.steps = steps;
            self.x[2] = x.to_bits();
        }
        if units > self.units {
            self.units = units;
            self.x[3] = x.to_bits();
        }
    }
}
fn ordered(x: f32) -> u32 {
    if x.is_sign_negative() { !x.to_bits() } else { x.to_bits() ^ 0x80000000 }
}
fn scan<const K: u8>(lo: f32, hi: f32) {
    let mut stats: [Stats; 2] = Default::default();
    for s in &mut stats {
        s.prev = f32::NEG_INFINITY;
    }
    let begin = ordered(lo);
    let end = ordered(hi);
    for word in begin..=end {
        let x = f32::from_bits(if word < 0x80000000 { !word } else { word ^ 0x80000000 });
        let a = x as f64;
        let r = match K {
            EXP => a.exp2(),
            LOG => a.log2(),
            DB => 10f64.powf(a / 20.),
            PITCH => (a / 12.).exp2(),
            FIX => a.powf(0.7f32 as f64),
            SQUARE => a * a,
            CUBE => a * a * a,
            ROOT => a.sqrt(),
            QUARTER => a.sqrt().sqrt(),
            THREE_HALVES => a * a.sqrt(),
            _ => unreachable!(),
        };
        let z = scalar::<K, FAST>(x, 0.);
        let w = if K >= QUARTER { z } else { scalar::<K, WIDE>(x, 0.) };
        for (t, v) in [z, w].into_iter().enumerate() {
            let units = match K {
                DB => (20. * (v as f64).log10() - a).abs(),
                PITCH => (1200. * (v as f64).log2() - 100. * a).abs(),
                _ => 0.,
            };
            stats[t].observe(x, r, v, units);
        }
    }
    for (tier, s) in stats.iter().enumerate() {
        println!(
            "{K} {tier} {lo:e} {hi:e} {} {:.9e} {:.9e} {} {:.9e} {} {} {} {:08x?}",
            end - begin + 1,
            s.rel,
            s.abs,
            s.steps,
            s.units,
            s.below,
            s.above,
            s.back,
            s.x
        );
    }
}
fn main() {
    let m = f32::MIN_POSITIVE;
    let h = f32::MAX;
    match std::env::args().nth(1).as_deref() {
        Some("0") => scan::<EXP>(-126., 127.),
        Some("1") => scan::<LOG>(m, h),
        Some("2") => scan::<DB>(-720., 720.),
        Some("3") => scan::<PITCH>(-1440., 1440.),
        Some("5") => scan::<FIX>(1. / 1073741824., 1073741824.),
        Some("6") => scan::<QUARTER>(m, h),
        Some("7") => scan::<SQUARE>(m, h),
        Some("8") => scan::<ROOT>(m, h),
        Some("9") => scan::<THREE_HALVES>(m, h),
        Some("10") => scan::<CUBE>(m, h),
        Some("11") => scan::<DB>(-80., 0.),
        Some("12") => scan::<PITCH>(-96., 96.),
        _ => panic!("pass one study id"),
    }
}
