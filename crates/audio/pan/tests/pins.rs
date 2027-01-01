use Speaker::*;
use transit_audio_pan::{Layout, Matrix, PendingSurround, Speaker, balance, constant_power};

const H: f32 = f32::from_bits(0x3f3504f3);
const FOLD: Matrix = match Matrix::new(Layout::FiveOne, Layout::Stereo) {
    Ok(m) => m,
    Err(_) => panic!("missing fold"),
};

#[test]
fn input_contract() {
    for (law, center) in [(balance as fn(f32) -> (f32, f32), 1.0), (constant_power, H)] {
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
        let m = Matrix::new(FiveOne, dst).unwrap();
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
    let mut pending = 0;
    for (index, src) in Layout::ALL.into_iter().enumerate() {
        let a = src.speakers();
        assert!(!Layout::ALL[..index].iter().any(|l| l.speakers() == a));
        assert_eq!(src.lfe_index(), a.iter().position(|s| s.is_lfe()));
        for (i, &role) in a.iter().enumerate() {
            assert!(!a[..i].contains(&role));
            assert!(a.contains(&mirror(role)));
            mix(role as u32);
        }
        for dst in Layout::ALL {
            let b = dst.speakers();
            mix(a.len() as u32);
            mix(b.len() as u32);
            let result = Matrix::new(src, dst);
            if (a.contains(&Ls) && b.contains(&Lrs)) || (a.contains(&Lrs) && b.contains(&Ls)) {
                assert_eq!(result, Err(PendingSurround));
                mix(u32::MAX);
                pending += 1;
                continue;
            }
            let m = result.unwrap();
            assert_eq!((m.source_count(), m.destination_count()), (a.len(), b.len()));
            assert_eq!(m.row(b.len()), None);
            assert_eq!(m.coefficient(0, a.len()), None);
            let mut copy = [[f32::NAN; 16]; 16];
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
    assert_eq!(pending, 264);
    assert_eq!(hash, 0x6a3c_8322_3abb_e0e4);
}
