//! Reuse experiments, positive bases and bounded log ramps only.
use super::*;
struct Prepared(f32);
impl Prepared {
    fn new(x: f32) -> Option<Self> {
        admissible::<POW>(&[x], &[0.]).then(|| Self(fast_log(x)))
    }
    fn eval(&self, y: f32) -> Option<f32> {
        (y.abs() <= 4.).then(|| fast_exp(self.0 * y))
    }
}
// End inclusive. Restart from the authoritative start every block.
#[inline(never)]
fn ramp<const DOUBLE: bool>(start: f32, end: f32, out: &mut [f32]) {
    let n = out.len() - 1;
    let ratio = wide_exp((f64::from(end) - f64::from(start)) / n as f64);
    let mut v = f64::from(wide_exp(start.into()));
    for z in &mut out[..n] {
        *z = v as f32;
        v *= f64::from(ratio);
        if !DOUBLE {
            v = f64::from(v as f32);
        }
    }
    out[n] = wide_exp(end.into());
}
#[inline(never)]
fn select() -> bool {
    lanes::available()
}
#[inline(never)]
fn control() -> bool {
    true
}
pub fn run(arg: &str) {
    if arg == "trace" {
        for i in 400..8192 {
            let (x, y) = edges::<POW>(i);
            assert_eq!(Prepared::new(x).unwrap().eval(y).unwrap().to_bits(), scalar::<POW, FAST>(x, y).to_bits());
        }
        for n in [16, 64, 512] {
            for (a, b) in [(-12., 12.), (12., -12.), (-1., -0.99999), (0., 0.), (-60., 60.), (60., -60.)] {
                let mut o = vec![0.; n];
                for (t, f) in [ramp::<false>, ramp::<true>].into_iter().enumerate() {
                    f(a, b, &mut o);
                    for (i, x) in o.iter().enumerate() {
                        println!("11 {t} {i} {a} {b} {n} {:08x}", x.to_bits());
                    }
                }
            }
        }
    }
    if arg != "bench" {
        return;
    }
    for n in [1, 16, 64, 512] {
        let mut out = [0.; N];
        let ys: [f32; N] = std::array::from_fn(|i| fixture::<POW>(i).1);
        let mut rows = [[0.; 11]; 8];
        for r in 0..13 {
            for j in 0..8 {
                let k = (j + r) % 8;
                if n == 1 && k >= 6 {
                    continue;
                }
                let start = Instant::now();
                for _ in 0..65536 / n {
                    let x = bb(1.75);
                    let dst = bb(&mut out[..n]);
                    let y = bb(&ys[..n]);
                    match k {
                        0 => {
                            bb(bb(control as fn() -> bool)());
                        }
                        1 => {
                            bb(bb(select as fn() -> bool)());
                        }
                        2 => {
                            let c = Prepared::new(x).unwrap();
                            for (z, &e) in dst.iter_mut().zip(y) {
                                *z = c.eval(e).unwrap();
                            }
                        }
                        3 => {
                            for (z, &e) in dst.iter_mut().zip(y) {
                                *z = one::<POW, FAST>(x, e);
                            }
                        }
                        4 => {
                            for (z, &e) in dst.iter_mut().zip(y) {
                                *z = one::<POW, PORT>(x, e);
                            }
                        }
                        5 => {
                            for (i, z) in dst.iter_mut().enumerate() {
                                *z = wide_exp(f64::from(x) + i as f64 * 2. / (n.max(2) - 1) as f64);
                            }
                        }
                        6 => ramp::<false>(x, x + 2., dst),
                        _ => ramp::<true>(x, x + 2., dst),
                    }
                    bb(dst);
                }
                if r >= 2 {
                    rows[k][r - 2] = start.elapsed().as_secs_f64() * 1e9 / 65536.;
                }
            }
        }
        for (k, mut v) in rows.into_iter().enumerate() {
            if n == 1 && k >= 6 {
                continue;
            }
            let m = med(&mut v);
            let d = med(&mut v.map(|a| (a - m).abs()));
            println!("reuse {k} {n} {:.4} {m:.4} {d:.4}", v[0]);
        }
    }
}
