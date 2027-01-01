use Speaker::*;
use transit_audio_pan::{Attenuation::*, Layout, MAX_CHANNELS, Matrix, Speaker, balance, constant_power, exact_center};

const H: f32 = f32::from_bits(0x3f3504f3);
const FOLD: Matrix = Matrix::new(Layout::FiveOne, Layout::Stereo);

#[test]
fn input_contract() {
    for (law, center) in [
        (balance as fn(f32) -> (f32, f32), 1.0),
        (constant_power, H),
        (|p| exact_center(p, Db3), f32::from_bits(0x3f353bef)),
        (|p| exact_center(p, Db4_5), f32::from_bits(0x3f187d50)),
        (|p| exact_center(p, Db6), f32::from_bits(0x3f004dce)),
    ] {
        for p in [0., -0., f32::NAN, f32::from_bits(0xff800001)] {
            assert_eq!(law(p), (center, center));
        }
        for p in [1., 1.5, f32::MAX, f32::INFINITY] {
            assert_eq!(law(p).0.to_bits(), 0);
            assert_eq!(law(-p).1.to_bits(), 0);
            assert_eq!(law(-p).0, 1.);
            assert_eq!(law(p).1, 1.);
        }
    }
    assert_eq!(balance(-0.5), (1., 0.5));
    assert_eq!(constant_power(f32::from_bits(0x3f7fffff)).0.to_bits(), 0x33490fdb);
}

#[test]
fn interior_stereo_words() {
    // Directly rounded components from the decimal reference, not host libm.
    for (bits, far, near) in [
        (0x3e05_1eb8, 0x3f21_a056, 0x3f46_86e4),
        (0x3e80_0000, 0x3f0e_39da, 0x3f54_db31),
        (0x3ea8_f5c3, 0x3f00_9479, 0x3f5d_5ddc),
        (0x3f14_7ae1, 0x3ea5_d881, 0x3f72_32a6),
        (0x3f4c_cccd, 0x3e20_305b, 0x3f7c_d925),
        (0x3f5e_b852, 0x3dd0_bdc4, 0x3f7e_aab3),
        (0x3f7a_e148, 0x3c80_ac9a, 0x3f7f_f7ea),
    ] {
        let p = f32::from_bits(bits);
        for (pos, expected) in [(p, [far, near]), (-p, [near, far])] {
            let (l, r) = constant_power(pos);
            assert_eq!([l.to_bits(), r.to_bits()], expected);
        }
    }
    for i in 1..4096 {
        let p = i as f32 / 4096.0;
        let far = (4096 - i) as f32 / 4096.0;
        assert_eq!(balance(p), (far, 1.0));
        assert_eq!(balance(-p), (1.0, far));
    }
}

#[test]
fn near_midpoint_accuracy() {
    // Independent 90-digit words. Do not require a particular rounding miss.
    for (position, law, expected) in [
        (0x3293_015c, Some(Db3), 0x3f35_3bef),
        (0x31a1_09a0, Some(Db4_5), 0x3f18_7d51),
        (0x368c_49c3, Some(Db4_5), 0x3f18_7d81),
        (0x34f7_97a9, None, 0x3f35_04f7),
    ] {
        let eval = |p| match law {
            Some(a) => exact_center(p, a),
            None => constant_power(p),
        };
        let p = f32::from_bits(position);
        let near = eval(p).1.to_bits();
        assert!(near.abs_diff(expected) <= 1);
        assert_eq!(eval(-p).0.to_bits(), near);
    }
}

#[test]
fn reference_folds() {
    assert_eq!(FOLD.row(0).unwrap(), &[1., 0., H, 0., H, 0.]);
    assert_eq!(FOLD.row(1).unwrap(), &[0., 1., H, 0., 0., H]);
    use Layout::*;
    for (dst, rows) in [
        (Mono, vec![[H, H, 1., 0., 0.5, 0.5]]),
        (Lcr, vec![[1., 0., 0., 0., H, 0.], [0., 1., 0., 0., 0., H], [0., 0., 1., 0., 0., 0.]]),
        (Lcrs, vec![[1., 0., 0., 0., 0., 0.], [0., 1., 0., 0., 0., 0.], [0., 0., 1., 0., 0., 0.], [0., 0., 0., 0., H, H]]),
        (Quad, vec![[1., 0., H, 0., 0., 0.], [0., 1., H, 0., 0., 0.], [0., 0., 0., 0., 1., 0.], [0., 0., 0., 0., 0., 1.]]),
    ] {
        let m = Matrix::new(FiveOne, dst);
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(m.row(i).unwrap(), r);
        }
    }
}

// Independent column oracle. Reflect right-hand inputs onto the left,
// then select target names from the destination's speaker list.
fn mirror(s: Speaker) -> Speaker {
    match s {
        L => R,
        R => L,
        Ls => Rs,
        Rs => Ls,
        Lss => Rss,
        Rss => Lss,
        Lrs => Rrs,
        Rrs => Lrs,
        Lc => Rc,
        Rc => Lc,
        Lw => Rw,
        Rw => Lw,
        Ltm => Rtm,
        Rtm => Ltm,
        Ltr => Rtr,
        Rtr => Ltr,
        Ltf => Rtf,
        Rtf => Ltf,
        C | Cs | Lfe => s,
        _ => panic!("unknown speaker {s:?}"),
    }
}

fn column(s: Speaker, dst: &[Speaker]) -> Vec<(Speaker, f32)> {
    if dst.contains(&s) {
        return vec![(s, 1.)];
    }
    if matches!(s, R | Rs | Rss | Rrs | Rc | Rw | Rtm | Rtr | Rtf) {
        return column(mirror(s), dst).into_iter().map(|(r, v)| (mirror(r), v)).collect();
    }
    let first = |opts: &[Speaker]| *opts.iter().find(|r| dst.contains(r)).unwrap();
    match s {
        Lfe => vec![],
        C => vec![(L, H), (R, H)],
        Cs if dst == [C] => vec![(C, H)],
        Cs => {
            let a = first(&[Lrs, Ls, L]);
            let v = if a == L { 0.5 } else { H };
            vec![(a, v), (mirror(a), v)]
        }
        L | Lw | Lc if dst == [C] => vec![(C, H)],
        Lw | Lc => vec![(L, 1.)],
        _ if dst == [C] => vec![(C, 0.5)],
        Ls if dst.contains(&Lss) => vec![(Lss, 1.)],
        Lrs | Lss if dst.contains(&Ls) => vec![(Ls, 1.)],
        Ls | Lrs | Lss => vec![(first(&[Cs, L]), H)],
        Ltf => vec![(first(&[Ltm, L]), H)],
        Ltr => vec![(first(&[Ltm, Lrs, Ls, L]), H)],
        Ltm if dst.contains(&Ltf) => vec![(Ltf, H), (Ltr, H)],
        Ltm => vec![(first(&[Lss, Ls, L]), H)],
        _ => panic!("unexpected role {s:?}"),
    }
}

#[test]
fn every_layout_pair() {
    let mut hash = 0xcbf29ce484222325u64;
    let mut mix = |n: u32| hash = (hash ^ u64::from(n)).wrapping_mul(0x100000001b3);
    for (index, src) in Layout::ALL.iter().copied().enumerate() {
        assert_eq!(src as usize, index);
        let a = src.speakers();
        assert!(a.len() <= MAX_CHANNELS);
        assert!(!Layout::ALL[..index].iter().any(|l| l.speakers() == a));
        assert_eq!(src.lfe_index(), a.iter().position(|s| s.is_lfe()));
        for (i, &role) in a.iter().enumerate() {
            assert!(!a[..i].contains(&role));
            assert!(a.contains(&mirror(role)));
            mix(role as u32);
        }
        for &dst in Layout::ALL {
            let b = dst.speakers();
            mix(a.len() as u32);
            mix(b.len() as u32);
            let m = Matrix::new(src, dst);
            assert_eq!((m.source_count(), m.destination_count()), (a.len(), b.len()));
            assert_eq!(m.row(b.len()), None);
            assert_eq!(m.coefficient(0, a.len()), None);
            let mut copy = [[f32::NAN; MAX_CHANNELS]; MAX_CHANNELS];
            m.copy_to(&mut copy);
            for (i, row) in copy.iter().enumerate() {
                if i < b.len() {
                    assert_eq!(m.row(i).unwrap(), &row[..a.len()]);
                }
                for (j, &v) in row.iter().enumerate() {
                    mix(v.to_bits());
                    if i >= b.len() || j >= a.len() {
                        assert_eq!(v.to_bits(), 0);
                    }
                }
            }
            for (j, &s) in a.iter().enumerate() {
                let wanted = column(s, b);
                for (i, &d) in b.iter().enumerate() {
                    let v = m.coefficient(i, j).unwrap();
                    let expected = wanted.iter().find(|(r, _)| *r == d).map_or(0., |x| x.1);
                    assert_eq!(v.to_bits(), expected.to_bits(), "{src:?} {dst:?} {s:?} {d:?}");
                    let mi = b.iter().position(|&r| r == mirror(d)).unwrap();
                    let mj = a.iter().position(|&r| r == mirror(s)).unwrap();
                    assert_eq!(v.to_bits(), copy[mi][mj].to_bits());
                }
                if dst == Layout::Stereo {
                    assert_eq!((copy[0][j], copy[1][j]), s.stereo_fold());
                }
            }
        }
    }
    assert_eq!(hash, 0x002b_c4fa_b92a_694e);
}

#[test]
fn exact_grid() {
    let mut h = 0xcbf29ce484222325u64;
    let rows = include_str!("exact.txt");
    let mut canonical = String::new();
    assert_eq!(rows.lines().count(), 597);
    for (i, row) in rows.lines().enumerate() {
        let fields: Vec<_> = row.split_ascii_whitespace().collect();
        let word = |j: usize| u32::from_str_radix(fields[j], 16).unwrap();
        let p = (i as i32 % 199 - 99) as f32 / 100.;
        assert_eq!(p.to_bits(), word(3));
        let (l, r) = exact_center(p, [Db3, Db4_5, Db6][i / 199]);
        use std::fmt::Write;
        let level = ["-3.0", "-4.5", "-6.0"][i / 199];
        let k = i as i32 % 199 - 99;
        writeln!(canonical, "{level} {k} {p:.2} {:08x} {:08x} {:08x}", p.to_bits(), l.to_bits(), r.to_bits()).unwrap();
        assert_eq!([l.to_bits(), r.to_bits()], [word(4), word(5)], "row {i}");
        for b in [l, r].iter().flat_map(|v| v.to_le_bytes()) {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(h, 0xff01792cd00a38e5);
    // Also cover labels, whitespace, position spelling and line endings.
    assert_eq!(canonical, rows);
}

#[test]
fn coherent_inputs_and_uncorrelated_power() {
    for &src in Layout::ALL {
        for &dst in Layout::ALL {
            let m = Matrix::new(src, dst);
            assert_eq!(m.headroom(m.destination_count()), None);
            let units = [1.0f64; MAX_CHANNELS];
            for (i, &role) in dst.speakers().iter().enumerate() {
                let mut sum = 0.;
                let mut power = 0.;
                for &input in src.speakers() {
                    for (target, k) in column(input, dst.speakers()) {
                        if target == role {
                            let g = f64::from(k);
                            sum += g;
                            power += g * g;
                        }
                    }
                }
                let mixed: f64 = m.row(i).unwrap().iter().zip(units).map(|(&v, x)| x * f64::from(v)).sum();
                assert_eq!(mixed.to_bits(), sum.to_bits(), "{src:?}->{dst:?} {role:?}");
                let gain = m.headroom(i).unwrap();
                assert_eq!(gain.coherent.to_bits(), sum.to_bits());
                assert_eq!(gain.incoherent_rms.to_bits(), power.sqrt().to_bits());
            }
        }
    }
    use Layout::*;
    let h = f64::from(H);
    for (src, dst, role, gain) in [
        (SevenOne, FiveOne, Ls, 2.0),
        (SevenOne, Lcrs, Cs, 4. * h),
        (SevenOneSix, SevenOne, Lrs, 1. + h),
        (SevenOneFour, SevenOneTwo, Ltm, 2. * h),
        (FiveOne, Mono, C, 2. + 2. * h),
        (NineOneSix, Stereo, L, 2. + 6. * h),
        (NineOneSix, Mono, C, 6. + 4. * h),
    ] {
        let i = dst.speakers().iter().position(|&r| r == role).unwrap();
        assert_eq!(Matrix::new(src, dst).headroom(i).unwrap().coherent, gain);
    }
}

#[test]
fn surround_chains_preserve_bed_and_direct_fold() {
    use Layout::*;
    for (first, via, last) in [
        (FiveOne, SevenOne, FiveOne),
        (FiveOne, SevenOne, Stereo),
        (SevenOne, FiveOne, Stereo),
        (FiveZero, SevenZero, FiveZero),
        (FiveZero, SevenZero, Stereo),
        (SevenZero, FiveZero, Stereo),
    ] {
        let a = Matrix::new(first, via);
        let b = Matrix::new(via, last);
        let direct = Matrix::new(first, last);
        for i in 0..direct.destination_count() {
            for j in 0..direct.source_count() {
                let chained: f64 =
                    (0..a.destination_count()).map(|k| f64::from(a.coefficient(k, j).unwrap()) * f64::from(b.coefficient(i, k).unwrap())).sum();
                assert_eq!(chained, f64::from(direct.coefficient(i, j).unwrap()));
            }
        }
    }
}
