//! Transit bb7ccf56. See the package decision for the capture procedure.
use transit_audio_resample::{Interleaved, MAX_POSITION, Planar, SincTable, TABLE_LEN, read, read_frame, taps};

#[test]
fn prepared_storage_and_reads_match_the_captured_reader() {
    let mut values = [f32::NAN; TABLE_LEN];
    let mut deltas = [f32::NAN; TABLE_LEN];
    let table = SincTable::prepare(&mut values, &mut deltas);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for x in table.values().iter().chain(table.deltas()) {
        for byte in x.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    assert_eq!(hash, 0xf6b6_3835_f120_fa56);
    let data: Vec<_> = (0..2048).map(|i| ((i * 37 % 127) - 63) as f32 / 64.).collect();
    for (x, q, bits) in [
        (-0.25, 0.5, 0xbf58_45a5),
        (0.125, 1., 0xbf7e_f845),
        (16.125, 0.91875, 0x3edb_a711),
        (1023.12345, 1., 0xbf6d_d02a),
        (1023.12345, 1.000001, 0xbf6d_d029),
        (1023.125, 1.5, 0xbf3f_0548),
        (1022.25, 32., 0xbc42_9665),
        (2047.875, 2., 0xbe57_d096),
    ] {
        assert_eq!(read(&table, &data, x, q).to_bits(), bits, "x={x} q={q}");
    }
}

#[test]
fn layouts_zero_extension_and_refused_inputs() {
    let mut values = [0.; TABLE_LEN];
    let mut deltas = [0.; TABLE_LEN];
    let table = SincTable::prepare(&mut values, &mut deltas);
    let stereo = Interleaved::new(&[1., -1., 0.5, 0., 9.], 2);
    let planar = Planar(&[&[1., 0.5], &[-1.]]);
    let mut a = [f32::NAN; 3];
    let mut b = a;
    for x in [-MAX_POSITION, -0.25, 0., 0.5, 1., MAX_POSITION] {
        read_frame(&table, &stereo, x, 0.75, &mut a);
        read_frame(&table, &planar, x, 0.75, &mut b);
        assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
        assert_eq!(a[2].to_bits(), 0);
    }
    for (x, q) in [(f64::NAN, 1.), (MAX_POSITION + 1., 1.), (0., f64::INFINITY), (0., 0.), (0., -1.), (0., 32.01), (0., f64::NAN)] {
        a.fill(f32::NAN);
        read_frame(&table, &stereo, x, q, &mut a);
        assert!(taps(x, q).is_empty());
        assert_eq!(a.map(f32::to_bits), [0; 3]);
    }
}
