const CONFIG: [(&str, f64, u32); 6] = [
    ("decimal3", 3.0 / 3.0103, 0x3f353bef),
    ("decimal4.5", 4.5 / 3.0103, 0x3f187d51),
    ("decimal6", 6.0 / 3.0103, 0x3f004dcf),
    ("exact3", 0.9965784284662087, 0x3f353bef),
    ("exact4.5", 1.494867642699313, 0x3f187d50),
    ("exact6", 1.9931568569324174, 0x3f004dce),
];

fn references() {
    let mut misses = [0usize; 7];
    let mut max = [0u32; 7];
    let rows = include_str!("words.txt");
    assert_eq!(rows.lines().count(), 711);
    for (row, line) in rows.lines().enumerate() {
        let input: Vec<u32> = line.split_ascii_whitespace().map(|v| u32::from_str_radix(v, 16).unwrap()).collect();
        assert_eq!(input.len(), 15);
        let p = f32::from_bits(input[0]);
        for (law, expected) in input[1..].chunks_exact(2).enumerate() {
            let pair = if law == 0 {
                constant_power(p)
            } else {
                let (_, e, center) = CONFIG[law - 1];
                let probe = calibrated(p, e, center);
                if law >= 4 {
                    let public = exact_center(p, [Db3, Db4_5, Db6][law - 4]);
                    assert_eq!(words(public), words(probe));
                    public
                } else {
                    probe
                }
            };
            for (word, &reference) in words(pair).into_iter().zip(expected) {
                let error = word.abs_diff(reference);
                assert!(error <= u32::from(row >= 199), "row {row} law {law} p={p} {word:x} vs {reference:x}");
                max[law] = max[law].max(error);
                misses[law] += usize::from(error != 0);
            }
        }
    }
    println!("pan reference words=1422 per law mismatches={misses:?} max_ulp={max:?}");
}
