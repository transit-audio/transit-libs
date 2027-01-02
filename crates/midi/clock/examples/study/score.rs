use std::{
    io::{self, BufRead, Read},
    println,
    vec::Vec,
};

#[derive(Clone, Copy)]
struct Pulse {
    serial: u64,
    stamp: u64,
    now: u64,
    loss: bool,
    ideal_ns: u64,
    bpm_micro: u64,
    slot: usize,
}

#[derive(Default)]
struct Stats {
    n: usize,
    missing: usize,
    longest: usize,
    errors: usize,
    severe: usize,
    new: usize,
    first: usize,
    changed: usize,
    accurate: usize,
    never: usize,
    short: usize,
    ties: usize,
    exceptions: usize,
    stalls: usize,
    stall_at: usize,
    half: usize,
    settle: usize,
    beat: u64,
    windows: usize,
    lag: u64,
    ppm: u64,
    count: i64,
    degraded: usize,
}

fn evaluate(inputs: &[Pulse], stats: &mut [Stats; 7], step: i64, slope: i64) {
    let trigger = Trigger { residual_ns: 3_000_000, fraction: 16384, growth: 16384, consistency: 16384 };
    let line = Settings::new(12, 1_250_000, None).unwrap();
    let arm = Settings::new(12, 1_250_000, Some(trigger)).unwrap();
    let mut baseline_first = 0;
    let mut severe = [false; 768];
    for (k, s) in stats.iter_mut().enumerate() {
        let mode = [Mode::Frozen, Mode::Keep, Mode::Remove, Mode::Frozen, Mode::Keep, Mode::Remove, Mode::Third][k];
        let mut trial = Trial::new(if k < 3 { line } else { arm }, mode);
        let (mut first, mut accurate, mut streak, mut good, mut valid) = (0, 0, 0, 0, 0);
        let mut periods = [0u64; 24];
        let mut sum = 0;
        for (j, &p) in inputs.iter().enumerate() {
            let (reading, stall) = trial.step(p, 3 + 2 * j as u64);
            if stall {
                s.stalls += 1;
                if s.stall_at == 0 {
                    s.stall_at = j + 1;
                }
            }
            s.n += 1;
            let old = severe[j];
            if mode == Mode::Frozen {
                severe[j] = false;
            }
            let Some(rate) = reading else {
                streak += 1;
                s.longest = s.longest.max(streak);
                s.missing += 1;
                valid = 0;
                good = 0;
                continue;
            };
            if first == 0 {
                first = j + 1;
            }
            streak = 0;
            let num = 2_500_000_000_000_000 * u128::from(rate.q);
            let den = rate.p * u128::from(p.bpm_micro);
            let error = num.abs_diff(den);
            if error * 100 > den {
                s.errors += 1;
                good = 0;
            } else {
                good += 1;
                if good == 4 && accurate == 0 {
                    accurate = j - 2;
                }
            }
            if error * 20 > den {
                s.severe += 1;
                if mode == Mode::Frozen {
                    severe[j] = true;
                } else if !old {
                    s.new += 1;
                }
            }
            if p.slot > 96 && step != 0 {
                let mid = 120_000_000 + 600_000 * step;
                let clock = p.slot - 96;
                let target = rate.p * mid as u128;
                if s.half == 0 && (if step > 0 { num >= target } else { num <= target }) {
                    s.half = clock;
                }
                if s.settle == 0 && clock >= 4 && good >= 4 {
                    s.settle = clock - 3;
                }
            }
            if slope != 0
                && p.slot > 96
                && p.slot
                    <= 96
                        + if slope.abs() == 1 {
                            if slope > 0 { 500 } else { 460 }
                        } else if slope > 0 {
                            104
                        } else {
                            88
                        }
            {
                // Absolute BPM error in micro-BPM.
                s.ppm = s.ppm.max(((error * 1_000_000 + den / 2) / den) as u64);
                s.lag = s.lag.max(((error + rate.p / 2) / rate.p) as u64);
            }
            let d = u128::from(rate.q);
            let ns = ((rate.p + d / 2) / d) as u64;
            sum = sum + ns - periods[j % 24];
            periods[j % 24] = ns;
            valid += 1;
            if valid >= 24 && j >= 24 && p.slot == inputs[j - 24].slot + 24 {
                s.beat = s.beat.max(sum.abs_diff(p.ideal_ns - inputs[j - 24].ideal_ns));
                s.windows += 1;
            }
        }
        let end = inputs.last().unwrap();
        let count = trial.s.active().unwrap();
        assert_eq!(count.last, end.serial);
        s.count = end.serial as i64 - end.slot as i64 - 1;
        s.short += trial.short;
        s.ties += trial.ties;
        s.exceptions += trial.exceptions;
        s.degraded += usize::from(trial.ties >= 2 && trial.s.cadence().period(end.now).is_none());
        s.first += first;
        s.accurate += accurate;
        s.never += usize::from(accurate == 0);
        if mode == Mode::Frozen {
            baseline_first = first;
        } else {
            s.changed += usize::from(first != baseline_first);
        }
    }
}

fn report(label: &str, stats: &[Stats; 7]) {
    for (k, s) in stats.iter().enumerate() {
        let profile = if k < 3 { "line" } else { "trigger" };
        let variant = ["base", "keep", "remove", "base", "keep", "remove", "third"][k];
        println!(
            "{label},{profile},{variant},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            s.n,
            s.missing,
            s.longest,
            s.errors,
            s.severe,
            s.new,
            s.first,
            s.changed,
            s.accurate,
            s.never,
            s.short,
            s.ties,
            s.exceptions,
            s.stalls,
            s.stall_at,
            s.half,
            s.settle,
            s.windows,
            s.beat,
            s.lag,
            s.ppm,
            s.count,
            s.degraded
        );
    }
}

pub fn study() {
    println!(
        "case,bpm,amount,profile,variant,n,missing,longest,bad1,bad5,new5,first_sum,first_changes,accurate_sum,never_accurate,short,ties,exceptions,stalls,first_stall,half,settle,beats,beat_ns,lag_micro_bpm,lag_ppm,count_delta,degraded"
    );
    let mut input = io::stdin().lock();
    if std::env::args().len() == 1 {
        for line in input.lines() {
            let text = line.unwrap();
            let mut fields = text.split_ascii_whitespace();
            let name = fields.next().unwrap();
            let step = fields.next().unwrap().parse().unwrap();
            let slope = fields.next().unwrap().parse().unwrap();
            let data: Vec<u64> = fields.map(|v| v.parse().unwrap()).collect();
            let pulses: Vec<_> = data
                .chunks(7)
                .map(|r| Pulse { serial: r[0], stamp: r[1], now: r[2], loss: r[3] != 0, ideal_ns: r[4], bpm_micro: r[5], slot: r[6] as usize })
                .collect();
            let mut stats = Default::default();
            evaluate(&pulses, &mut stats, step, slope);
            report(name, &stats);
        }
        return;
    }
    for dist in ["uniform", "gaussian"] {
        let mut raw = std::vec![0;768*8*500];
        input.read_exact(&mut raw).unwrap();
        for bpm in [30, 60, 120, 174, 300] {
            for us in [100, 500, 1000, 2000, 5000] {
                for single in [false, true] {
                    let mut stats = Default::default();
                    for bytes in raw.chunks_exact(768 * 8) {
                        let mut prev = 0;
                        let pulses: Vec<_> = bytes
                            .chunks_exact(8)
                            .enumerate()
                            .map(|(slot, b)| {
                                let draw = i64::from_le_bytes(b.try_into().unwrap());
                                prev = crate::grid::time(slot, draw, bpm, us, prev, single);
                                Pulse {
                                    serial: slot as u64 + 1,
                                    stamp: prev,
                                    now: prev,
                                    loss: false,
                                    ideal_ns: (slot as u64 * 2_500_000_000 + bpm / 2) / bpm,
                                    bpm_micro: bpm * 1_000_000,
                                    slot,
                                }
                            })
                            .collect();
                        evaluate(&pulses, &mut stats, 0, 0);
                    }
                    let prefix = if single { "delivery-" } else { "" };
                    report(&std::format!("{prefix}{dist},{bpm},{us}"), &stats);
                }
            }
        }
    }
}
